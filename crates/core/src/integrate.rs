//! Applying approved candidates: one model call turns them into note changes, and the program
//! writes those changes only if each rests on what the user approved.
//!
//! The model finds the notes each statement belongs to and the notes it contradicts or ends. It
//! may change what a note says only where an approved candidate named that note. A change to any
//! other note is not made: it waits for the user as a new candidate, bound to that note.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use chrono::{Local, TimeZone};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::candidate::{ApplyResult, Candidate, Followup, Kind, NoteAction, NoteResult, Relation, RelationKind, Scope, Speaker};
use crate::error::{Error, Result};
use crate::mark;
use crate::notes::{self, title_of};
use crate::proposal::{authority_of, body_digest, check_path, check_snapshot, render_note, validate_edit, Change, Edit};
use crate::qmd::search_collections;
use crate::recorder::edits_schema;

pub const PROMPT: &str = include_str!("integrate-prompt.md");

/// Send a prompt and a JSON schema to the recording model; get its JSON answer. The model may
/// read the memory folder that the prompt names but change nothing.
pub type Ask<'a> = &'a mut dyn FnMut(&str, &Value, &Path) -> Result<Value>;

/// Edits that add to a note and keep everything it says.
const ADDING: [&str; 2] = ["append", "add_section"];

/// The notes an apply batch writes, and what the user is told about them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Plan {
    pub project: String,
    /// The notes this plan changes or removes, as they were when the plan was made. A note the
    /// plan creates is not among them.
    pub base: BTreeMap<String, String>,
    pub rendered: BTreeMap<String, String>,
    pub removed: BTreeSet<String>,
    pub result: ApplyResult,
    /// The note changes that wait for the user once the notes are written.
    #[serde(default)]
    pub followups: Vec<Followup>,
}

impl Plan {
    /// Every note this plan writes or deletes.
    pub fn touched(&self) -> Vec<String> {
        self.rendered.keys().chain(self.removed.iter()).cloned().collect()
    }
}

fn basis_schema() -> Value {
    json!({"type": "array", "description": "The ids of the approved statements this rests on. At least one.", "items": {"type": "integer"}})
}

pub fn schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "summary": {"type": "string", "description": "One sentence for the app's list of what was recorded."},
            "changes": {"type": "array", "description": "One entry per note to create or edit.", "items": {
                "type": "object",
                "properties": {
                    "path": {"type": "string", "description": "projects/<project>/<english-topic>.md or common/<english-topic>.md."},
                    "title": {"type": "string", "description": "New note: the topic and, when there is one, its conclusion. Existing note: empty to keep the title."},
                    "body": {"type": "string", "description": "New note: the complete Markdown body, without the title line. Existing note: empty."},
                    "edits": edits_schema(),
                    "basis": basis_schema()
                },
                "required": ["path", "title", "body", "edits", "basis"],
                "additionalProperties": false
            }},
            "removals": {"type": "array", "description": "Notes that an approved statement ends. Usually empty.", "items": {
                "type": "object",
                "properties": {
                    "path": {"type": "string", "description": "The note an `obsolete` relation names."},
                    "reason": {"type": "string", "description": "One sentence: why a future agent no longer needs this note."},
                    "basis": basis_schema()
                },
                "required": ["path", "reason", "basis"],
                "additionalProperties": false
            }},
            "followups": {"type": "array", "description": "Notes that no relation names whose words an approved statement changes or ends. They are not changed now. Usually empty.", "items": {
                "type": "object",
                "properties": {
                    "path": {"type": "string", "description": "The note, relative to the memory folder."},
                    "change": {"type": "string", "enum": ["updates", "retires"], "description": "updates: the statement changes what the note says. retires: the statement ends what the note is about."},
                    "quotes": {"type": "array", "description": "One to three passages of the note that the statement changes or ends, copied exactly.", "items": {"type": "string"}},
                    "basis": basis_schema()
                },
                "required": ["path", "change", "quotes", "basis"],
                "additionalProperties": false
            }},
            "stated": {"type": "array", "description": "Notes that already state an approved statement, so nothing is written for it. Usually empty.", "items": {
                "type": "object",
                "properties": {
                    "path": {"type": "string", "description": "The note, relative to the memory folder."},
                    "quotes": {"type": "array", "description": "One to three passages of the note that state it, copied exactly.", "items": {"type": "string"}},
                    "basis": basis_schema()
                },
                "required": ["path", "quotes", "basis"],
                "additionalProperties": false
            }}
        },
        "required": ["summary", "changes", "removals", "followups", "stated"],
        "additionalProperties": false
    })
}

#[derive(Deserialize)]
struct Changed {
    path: String,
    title: String,
    body: String,
    edits: Vec<Edit>,
    basis: Vec<i64>,
}

#[derive(Deserialize)]
struct Removed {
    path: String,
    reason: String,
    basis: Vec<i64>,
}

#[derive(Deserialize)]
struct Held {
    path: String,
    change: mark::Change,
    quotes: Vec<String>,
    basis: Vec<i64>,
}

#[derive(Deserialize)]
struct Stated {
    path: String,
    quotes: Vec<String>,
    basis: Vec<i64>,
}

#[derive(Deserialize)]
struct Answer {
    summary: String,
    changes: Vec<Changed>,
    removals: Vec<Removed>,
    #[serde(default)]
    followups: Vec<Held>,
    #[serde(default)]
    stated: Vec<Stated>,
}

/// The note a candidate changes or ends, while that note still exists. A note that was renamed
/// or removed since the candidate was prepared no longer binds it: the candidate is new content.
fn bound_note<'a>(candidate: &'a Candidate, notes: &BTreeMap<String, String>) -> Option<&'a str> {
    let bound = matches!(candidate.relation.kind, RelationKind::Differs | RelationKind::Obsolete) && notes.contains_key(&candidate.relation.note);
    bound.then_some(candidate.relation.note.as_str())
}

/// The note a candidate ends still reads as it did when the user was shown it.
fn seen_as_it_is(candidate: &Candidate, notes: &BTreeMap<String, String>) -> bool {
    notes.get(&candidate.relation.note).is_some_and(|text| !candidate.relation.digest.is_empty() && body_digest(text) == candidate.relation.digest)
}

fn folder_scope(path: &str) -> Scope {
    if path.starts_with("common/") {
        Scope::Common
    } else {
        Scope::Project
    }
}

/// Whose statement a candidate is. One that carries the agent's words is the agent's proposal or
/// finding, even when the user's approval is quoted with it.
fn said_by(candidate: &Candidate) -> Speaker {
    if candidate.evidence.iter().any(|quote| quote.speaker == Speaker::Agent) {
        Speaker::Agent
    } else {
        Speaker::User
    }
}

fn user_quoted(candidate: &Candidate) -> bool {
    candidate.evidence.iter().any(|quote| quote.speaker == Speaker::User)
}

fn date_of(stamp: &str) -> Option<&str> {
    let date = stamp.get(..10)?;
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
    let mut parts = date.split('-');
    let well_formed = parts.next().is_some_and(|year| year.len() == 4 && digits(year)) && parts.next().is_some_and(digits) && parts.next().is_some_and(digits) && parts.next().is_none();
    well_formed.then_some(date)
}

fn found_on(candidate: &Candidate) -> String {
    Local.timestamp_opt(candidate.created_at, 0).single().map(|time| time.format("%Y-%m-%d").to_string()).unwrap_or_default()
}

/// The day a candidate was said: that of its first quotation, or the day it was found.
fn said_on(candidate: &Candidate) -> String {
    candidate.evidence.iter().find_map(|quote| date_of(&quote.at)).map(str::to_string).unwrap_or_else(|| found_on(candidate))
}

/// The lines a note's source list gets for the candidates it took in: what was said, by whom, and when.
fn source_lines(members: &[&Candidate]) -> Vec<String> {
    let mut lines = Vec::new();
    for candidate in members {
        for quote in &candidate.evidence {
            let date = date_of(&quote.at).map(str::to_string).unwrap_or_else(|| found_on(candidate));
            let words = quote.quote.split_whitespace().collect::<Vec<_>>().join(" ");
            lines.push(format!("- {date}, {}: \"{words}\"", quote.speaker.as_str()));
        }
    }
    lines
}

/// What the note rests on after taking in `members`: the user's own statements, findings of the
/// agent that the user did not confirm, or both.
fn authority(members: &[&Candidate], old: Option<&str>) -> String {
    let of = |candidate: &&Candidate| match said_by(candidate) {
        Speaker::User => "user_decision",
        Speaker::Agent if user_quoted(candidate) => "mixed_evidence",
        Speaker::Agent => "assistant_report",
    };
    let kinds: BTreeSet<&str> = members.iter().map(of).collect();
    let new = if kinds.len() == 1 { kinds.into_iter().next().unwrap_or("mixed_evidence") } else { "mixed_evidence" };
    match old.and_then(authority_of) {
        Some(previous) if previous != new => "mixed_evidence".to_string(),
        _ => new.to_string(),
    }
}

fn kind(members: &[&Candidate]) -> &'static str {
    if members.iter().all(|candidate| candidate.kind == Kind::Lesson) {
        "lesson"
    } else {
        "decision"
    }
}

/// The passages of `note` an answer quotes. Each must be in the note word for word.
fn passages(quotes: &[String], note: &str, path: &str) -> Result<Vec<String>> {
    let quotes: Vec<String> = quotes.iter().map(|quote| quote.replace("\r\n", "\n").trim().to_string()).filter(|quote| !quote.is_empty()).collect();
    if quotes.is_empty() {
        return Err(Error::rejected(format!("Quote at least one passage of {path}.")));
    }
    let text = note.replace("\r\n", "\n");
    if let Some(missing) = quotes.iter().find(|quote| !text.contains(quote.as_str())) {
        return Err(Error::rejected(format!("A quoted passage is not in {path} word for word: \"{}\"", missing.chars().take(80).collect::<String>())));
    }
    Ok(quotes)
}

fn members<'a>(basis: &[i64], candidates: &'a [Candidate], what: &str) -> Result<Vec<&'a Candidate>> {
    if basis.is_empty() {
        return Err(Error::rejected(format!("{what} names no approved statement in its basis.")));
    }
    basis
        .iter()
        .map(|id| usize::try_from(*id - 1).ok().and_then(|index| candidates.get(index)).ok_or_else(|| Error::rejected(format!("{what} names a statement that was not approved: {id}"))))
        .collect()
}

/// Turn approved candidates into the notes to write. Nothing is written here.
///
/// `notes` are the notes of `common/` and of the project as the memory folder holds them now.
/// The model reads them from `memory` itself; the answer is checked against them.
pub fn plan(project: &str, candidates: &[Candidate], notes: &BTreeMap<String, String>, memory: &Path, previous_failure: Option<&str>, artifacts: &Path, ask: Ask) -> Result<Plan> {
    let approved: Vec<Value> = candidates
        .iter()
        .enumerate()
        .map(|(index, candidate)| {
            let relation = match bound_note(candidate, notes) {
                Some(note) if candidate.relation.kind == RelationKind::Obsolete => json!({"type": candidate.relation.kind, "note": note, "note_changed": !seen_as_it_is(candidate, notes)}),
                Some(note) => json!({"type": candidate.relation.kind, "note": note}),
                None => json!({"type": RelationKind::New, "note": ""}),
            };
            let mut entry = json!({"id": index + 1, "kind": candidate.kind, "text": candidate.text, "said_by": said_by(candidate), "date": said_on(candidate), "scope": candidate.scope, "relation": relation});
            if said_by(candidate) == Speaker::Agent {
                entry["user_approved"] = json!(user_quoted(candidate));
            }
            entry
        })
        .collect();
    let mut payload = json!({
        "project": project,
        "memory_folder": memory.to_string_lossy().replace('\\', "/"),
        "note_folders": ["common/", format!("projects/{project}/")],
        "search_collections": search_collections(project),
        "approved": approved,
    });
    if let Some(reason) = previous_failure {
        payload["previous_failure"] = json!(reason);
    }
    let prompt = PROMPT.replacen("{{data}}", &payload.to_string(), 1);
    let answer: Answer = serde_json::from_value(ask(&prompt, &schema(), artifacts)?).map_err(|error| Error::rejected(format!("Invalid model response format: {error}")))?;

    let folders = vec!["common/".to_string(), format!("projects/{project}/")];
    let mut claimed = BTreeSet::new();
    let mut claim = |path: &str| match claimed.insert(path.to_ascii_lowercase()) {
        true => Ok(()),
        false => Err(Error::rejected(format!("A note cannot be changed twice in one answer: {path}"))),
    };
    let mut used: BTreeSet<i64> = BTreeSet::new();
    // Which statements each note was changed or removed for.
    let mut served: BTreeMap<&str, BTreeSet<i64>> = BTreeMap::new();
    let mut result = Plan { project: project.to_string(), base: BTreeMap::new(), rendered: BTreeMap::new(), removed: BTreeSet::new(), result: ApplyResult::default(), followups: Vec::new() };

    for removal in &answer.removals {
        check_path(&removal.path, &folders)?;
        claim(&removal.path)?;
        let basis = members(&removal.basis, candidates, &format!("The removal of {}", removal.path))?;
        if !notes.contains_key(&removal.path) {
            return Err(Error::rejected(format!("The note to remove does not exist: {}", removal.path)));
        }
        if removal.reason.trim().is_empty() {
            return Err(Error::rejected(format!("Removing a note requires a reason: {}", removal.path)));
        }
        let ending: Vec<&&Candidate> = basis.iter().filter(|candidate| candidate.relation.kind == RelationKind::Obsolete && bound_note(candidate, notes) == Some(removal.path.as_str())).collect();
        if ending.is_empty() {
            return Err(Error::rejected(format!("Only a note that an approved statement ends (relation obsolete) can be removed. Edit this note instead: {}", removal.path)));
        }
        // The user approved the end of the note they were shown. What was added to it since, they have not seen.
        if !ending.iter().any(|candidate| seen_as_it_is(candidate, notes)) {
            return Err(Error::rejected(format!("{} was changed after the user was shown it (note_changed), so it cannot be removed whole. Edit it instead: take out what the statement ends and keep the rest.", removal.path)));
        }
        used.extend(removal.basis.iter().copied());
        served.entry(removal.path.as_str()).or_default().extend(removal.basis.iter().copied());
        result.removed.insert(removal.path.clone());
        result.result.notes.push(NoteResult { path: removal.path.clone(), action: NoteAction::Removed, items: basis.iter().map(|candidate| candidate.text.clone()).collect() });
    }

    for change in &answer.changes {
        check_path(&change.path, &folders)?;
        claim(&change.path)?;
        let basis = members(&change.basis, candidates, &format!("The change to {}", change.path))?;
        // A statement goes only into the folder its scope names. A statement about one project
        // in a shared note would reach every project, and one the user wants everywhere would
        // stay in one project.
        if let Some(stray) = basis.iter().position(|candidate| candidate.scope != folder_scope(&change.path)) {
            let id = change.basis[stray];
            return Err(Error::rejected(match folder_scope(&change.path) {
                Scope::Common => format!("Statement {id} has scope project, so it cannot go into {}, which every project reads. Put it into a note under projects/{project}/.", change.path),
                Scope::Project => format!("Statement {id} has scope common, so it goes into a note under common/, not into {}.", change.path),
            }));
        }
        let existing = notes.keys().find(|known| known.eq_ignore_ascii_case(&change.path));
        match existing {
            Some(known) => {
                if *known != change.path {
                    return Err(Error::rejected(format!("The path differs from an existing note only by letter case: {}", change.path)));
                }
                if !change.body.trim().is_empty() || change.edits.is_empty() {
                    return Err(Error::rejected(format!("Existing notes must use targeted edits rather than a full replacement: {}", change.path)));
                }
                for edit in &change.edits {
                    validate_edit(edit, &change.path)?;
                }
                // The user approved changing what a note says only for the note they were shown.
                let named = basis.iter().any(|candidate| bound_note(candidate, notes) == Some(known.as_str()));
                if !named && (!change.title.trim().is_empty() || change.edits.iter().any(|edit| !ADDING.contains(&edit.op.as_str()))) {
                    return Err(Error::rejected(format!(
                        "No approved statement in the basis names {}, so the change may only add to it (append, add_section) and must keep its title. When a statement changes or ends what the note says, list the note in `followups` instead.",
                        change.path
                    )));
                }
            }
            None => {
                if change.title.trim().is_empty() || change.body.trim().is_empty() || !change.edits.is_empty() {
                    return Err(Error::rejected(format!("New notes require a title and complete body: {}", change.path)));
                }
            }
        }
        let old = notes.get(&change.path).map(String::as_str);
        let note = Change {
            path: change.path.clone(),
            title: change.title.clone(),
            kind: kind(&basis).to_string(),
            authority: authority(&basis, old),
            body: change.body.clone(),
            edits: change.edits.clone(),
            sources_from: Vec::new(),
        };
        result.rendered.insert(change.path.clone(), render_note(&note, project, old, &source_lines(&basis))?);
        used.extend(change.basis.iter().copied());
        served.entry(change.path.as_str()).or_default().extend(change.basis.iter().copied());
        let action = if existing.is_some() { NoteAction::Edited } else { NoteAction::Created };
        result.result.notes.push(NoteResult { path: change.path.clone(), action, items: basis.iter().map(|candidate| candidate.text.clone()).collect() });
    }

    for held in &answer.followups {
        check_path(&held.path, &folders)?;
        claim(&held.path)?;
        let basis = members(&held.basis, candidates, &format!("The followup for {}", held.path))?;
        let Some(note) = notes.get(&held.path) else {
            return Err(Error::rejected(format!("A followup names a note that does not exist: {}", held.path)));
        };
        if let Some(stray) = basis.iter().position(|candidate| candidate.scope != folder_scope(&held.path)) {
            return Err(Error::rejected(format!("Statement {} does not have the scope of {}'s folder, so it cannot change that note.", held.basis[stray], held.path)));
        }
        if basis.iter().any(|candidate| bound_note(candidate, notes) == Some(held.path.as_str())) {
            return Err(Error::rejected(format!("An approved statement names {}, so edit or remove that note instead of listing it in `followups`.", held.path)));
        }
        let kind = match held.change {
            mark::Change::Updates => RelationKind::Differs,
            mark::Change::Retires => RelationKind::Obsolete,
        };
        let relation = Relation::to(kind, &held.path, &title_of(note), passages(&held.quotes, note, &held.path)?, body_digest(note));
        let of: BTreeSet<i64> = basis.iter().map(|candidate| candidate.id).collect();
        result.followups.extend(of.into_iter().map(|of| Followup { of, relation: relation.clone() }));
        used.extend(held.basis.iter().copied());
        result.result.notes.push(NoteResult { path: held.path.clone(), action: NoteAction::Proposed, items: basis.iter().map(|candidate| candidate.text.clone()).collect() });
    }

    for stated in &answer.stated {
        check_path(&stated.path, &folders)?;
        let basis = members(&stated.basis, candidates, &format!("The entry of `stated` for {}", stated.path))?;
        let Some(note) = notes.get(&stated.path) else {
            return Err(Error::rejected(format!("An entry of `stated` names a note that does not exist: {}", stated.path)));
        };
        // A note of this project is not read by the other projects.
        if let Some(stray) = basis.iter().position(|candidate| candidate.scope == Scope::Common && folder_scope(&stated.path) == Scope::Project) {
            return Err(Error::rejected(format!("Statement {} has scope common, and only this project reads {}. Write it into a note under common/.", stated.basis[stray], stated.path)));
        }
        passages(&stated.quotes, note, &stated.path)?;
        used.extend(stated.basis.iter().copied());
        result.result.notes.push(NoteResult { path: stated.path.clone(), action: NoteAction::Unchanged, items: basis.iter().map(|candidate| candidate.text.clone()).collect() });
    }

    let missing: Vec<String> = (1..=candidates.len() as i64).filter(|id| !used.contains(id)).map(|id| id.to_string()).collect();
    if !missing.is_empty() {
        return Err(Error::rejected(format!("Every approved statement must be in the basis of a change, a removal, a followup or an entry of `stated`. Left out: {}", missing.join(", "))));
    }
    for (index, candidate) in candidates.iter().enumerate() {
        let id = index as i64 + 1;
        if let Some(note) = bound_note(candidate, notes) {
            if !served.get(note).is_some_and(|ids| ids.contains(&id)) {
                return Err(Error::rejected(format!("Statement {id} changes what {note} says, so that note must be edited (or removed, when the statement ends it) with {id} in its basis.")));
            }
        }
    }
    result.result.summary = answer.summary.replace(['\r', '\n'], " ").trim().to_string();
    result.base = notes.iter().filter(|(path, _)| result.rendered.contains_key(*path) || result.removed.contains(*path)).map(|(path, text)| (path.clone(), text.clone())).collect();
    Ok(result)
}

/// The notes a plan touches, as they are in the folder now.
fn in_folder(knowledge_root: &Path, plan: &Plan) -> Result<BTreeMap<String, String>> {
    let mut current = BTreeMap::new();
    for note in plan.rendered.keys().chain(plan.removed.iter()) {
        match std::fs::read_to_string(knowledge_root.join(note)) {
            Ok(text) => {
                current.insert(note.clone(), text);
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
    }
    Ok(current)
}

/// Write a plan's notes, unless one of them changed since the plan was made. Notes the plan
/// does not touch are not looked at: a change to them does not make the plan wrong.
pub fn apply(knowledge_root: &Path, plan: &Plan) -> Result<()> {
    check_snapshot(&in_folder(knowledge_root, plan)?, &plan.base, &plan.rendered, &plan.removed)?;
    notes::write_notes(knowledge_root, &plan.rendered, &plan.removed)
}

/// Take back what a plan wrote before it was given up: a note that reads as the plan left it
/// goes back to what it said before, a note the plan created goes away, and a note the plan
/// removed comes back. A note someone has changed since is left as it is. Returns how many
/// notes were put back.
pub fn undo(knowledge_root: &Path, plan: &Plan) -> Result<usize> {
    let current = in_folder(knowledge_root, plan)?;
    let mut restored = BTreeMap::new();
    let mut deleted = BTreeSet::new();
    for (note, text) in &plan.rendered {
        if current.get(note) != Some(text) {
            continue;
        }
        match plan.base.get(note) {
            Some(before) if before != text => {
                restored.insert(note.clone(), before.clone());
            }
            Some(_) => {}
            None => {
                deleted.insert(note.clone());
            }
        }
    }
    for note in &plan.removed {
        if let (None, Some(before)) = (current.get(note), plan.base.get(note)) {
            restored.insert(note.clone(), before.clone());
        }
    }
    notes::write_notes(knowledge_root, &restored, &deleted)?;
    Ok(restored.len() + deleted.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::candidate::{Quote, Relation, State};
    use crate::transcript::Provider;
    use std::cell::RefCell;

    fn quote(speaker: Speaker, words: &str) -> Quote {
        Quote { reference: "L5".into(), quote: words.into(), speaker, at: "2026-11-17 10:12:00 +09:00".into() }
    }

    fn approved(text: &str) -> Candidate {
        Candidate {
            id: 40,
            job_id: "job".into(),
            session_id: "s".into(),
            provider: Provider::Claude,
            project: "demo".into(),
            kind: Kind::Decision,
            text: text.into(),
            mark: "3fa9c2".into(),
            scope: Scope::Project,
            evidence: vec![quote(Speaker::User, "no alerts\nfor finished jobs")],
            relation: Relation::new(),
            state: State::Approved,
            edited: false,
            created_at: 1_794_000_000,
            waiting_since: 1_794_000_000,
            apply_id: Some(1),
        }
    }

    /// A statement that changes or ends `note`, which the user was shown as it reads in `notes()`.
    fn bound(text: &str, kind: RelationKind, note: &str) -> Candidate {
        let digest = notes().get(note).map(|text| body_digest(text)).unwrap_or_default();
        Candidate { scope: folder_scope(note), relation: Relation::to(kind, note, "T", vec!["x".into()], digest), ..approved(text) }
    }

    fn notes() -> BTreeMap<String, String> {
        BTreeMap::from([
            ("projects/demo/alerts.md".to_string(), "---\nqmd:\n  metadata:\n    project: \"demo\"\n    kind: \"decision\"\n    authority: \"assistant_report\"\n---\n\n# Alerts\n\nEvery finished job raises a desktop alert.\n\n## Sources\n- 2026-10-02, agent: \"raise alerts\"\n".to_string()),
            ("projects/demo/export.md".to_string(), "# CSV export\n\nThe export pages through rows.\n".to_string()),
            ("common/style.md".to_string(), "# Style\n\nAnswer in short sentences.\n".to_string()),
        ])
    }


    fn run(candidates: &[Candidate], answer: Value) -> Result<Plan> {
        let prompts = RefCell::new(Vec::new());
        let mut ask = |prompt: &str, _: &Value, _: &Path| {
            prompts.borrow_mut().push(prompt.to_string());
            Ok(answer.clone())
        };
        plan("demo", candidates, &notes(), Path::new("D:/memory"), None, Path::new("/tmp/artifacts"), &mut ask)
    }

    fn edit(find: &str, text: &str) -> Value {
        json!({"op": "replace", "find": find, "section": "", "heading": "", "text": text})
    }

    /// An edit that adds a section at the end of a note and changes nothing it says.
    fn add(heading: &str, text: &str) -> Value {
        json!({"op": "add_section", "find": "", "section": "", "heading": heading, "text": text})
    }

    const NO_ALERT: &str = "Finished jobs raise no desktop alert.";

    #[test]
    fn an_approved_statement_changes_the_note_it_differs_from_and_adds_what_was_said() {
        let candidates = [bound(NO_ALERT, RelationKind::Differs, "projects/demo/alerts.md")];
        let answer = json!({"summary": "Alerts are off\nfor finished jobs.", "removals": [], "changes": [
            {"path": "projects/demo/alerts.md", "title": "", "body": "", "basis": [1], "edits": [edit("Every finished job raises a desktop alert.", "Finished jobs raise no desktop alert (user decision, 2026-11-17).")]},
        ]});
        let plan = run(&candidates, answer).unwrap();
        let note = &plan.rendered["projects/demo/alerts.md"];
        assert!(note.contains("Finished jobs raise no desktop alert (user decision, 2026-11-17)."));
        // The earlier source line stays and the user's words join it, on one line.
        assert!(note.ends_with("## Sources\n- 2026-10-02, agent: \"raise alerts\"\n- 2026-11-17, user: \"no alerts for finished jobs\"\n"));
        // The note rested on the assistant and now also on the user.
        assert!(note.contains("authority: \"mixed_evidence\"") && note.contains("kind: \"decision\""));
        assert_eq!(plan.result.summary, "Alerts are off for finished jobs.");
        assert_eq!(plan.result.notes, vec![NoteResult { path: "projects/demo/alerts.md".into(), action: NoteAction::Edited, items: vec![NO_ALERT.into()] }]);
        // The plan keeps what the notes it touches said before, and no other note.
        assert!(plan.removed.is_empty());
        assert_eq!(plan.base, BTreeMap::from([("projects/demo/alerts.md".to_string(), notes()["projects/demo/alerts.md"].clone())]));
    }

    #[test]
    fn new_content_becomes_a_note_in_the_folder_of_its_scope() {
        let lesson = Candidate { kind: Kind::Lesson, evidence: vec![quote(Speaker::Agent, "paging fixed it")], scope: Scope::Common, ..approved("Loading every row at once times out.") };
        let answer = |path: &str| json!({"summary": "Recorded.", "removals": [], "changes": [{"path": path, "title": "Load rows in pages", "body": "Loading every row at once times out.", "edits": [], "basis": [1]}]});
        let plan = run(std::slice::from_ref(&lesson), answer("common/paging.md")).unwrap();
        let note = &plan.rendered["common/paging.md"];
        assert!(note.starts_with("---\nqmd:\n  metadata:\n    project: \"common\"\n    kind: \"lesson\"\n    authority: \"assistant_report\"\n---\n\n# Load rows in pages\n"));
        assert!(note.ends_with("## Sources\n- 2026-11-17, agent: \"paging fixed it\"\n"));
        assert_eq!(plan.result.notes[0].action, NoteAction::Created);
        // A statement for all projects does not become a note of one project, nor the reverse.
        assert!(run(std::slice::from_ref(&lesson), answer("projects/demo/paging.md")).unwrap_err().message.contains("has scope common"));
        assert!(run(&[approved(NO_ALERT)], answer("common/paging.md")).unwrap_err().message.contains("has scope project"));
        assert!(run(&[approved(NO_ALERT)], answer("projects/other/paging.md")).unwrap_err().message.contains("Invalid memory path"));
    }

    #[test]
    fn a_statement_goes_only_into_notes_of_the_folder_its_scope_names() {
        // Added to an existing shared note, a statement about this project would reach every project.
        let into_shared = json!({"summary": "s", "removals": [], "changes": [{"path": "common/style.md", "title": "", "body": "", "basis": [1], "edits": [edit("short sentences.", "short sentences. Finished jobs raise no desktop alert.")]}]});
        let error = run(&[approved(NO_ALERT)], into_shared).unwrap_err();
        assert!(error.failure == crate::error::Failure::Rejected && error.message.contains("Statement 1 has scope project") && error.message.contains("projects/demo/"), "{}", error.message);
        // One note cannot take a statement for this project together with one for all projects.
        let shared = Candidate { scope: Scope::Common, ..approved("Answer in brief sentences.") };
        let mixed = json!({"summary": "s", "removals": [], "changes": [{"path": "projects/demo/alerts.md", "title": "", "body": "", "basis": [1, 2], "edits": [edit("Every finished job raises a desktop alert.", NO_ALERT)]}]});
        assert!(run(&[approved(NO_ALERT), shared.clone()], mixed).unwrap_err().message.contains("Statement 2 has scope common"));
        let apart = json!({"summary": "s", "removals": [], "changes": [
            {"path": "projects/demo/alerts.md", "title": "", "body": "", "basis": [1], "edits": [add("Failed jobs", NO_ALERT)]},
            {"path": "common/brief-answers.md", "title": "Brief answers", "body": "Answer in brief sentences.", "edits": [], "basis": [2]},
        ]});
        let plan = run(&[approved(NO_ALERT), shared], apart).unwrap();
        assert_eq!(plan.rendered.keys().collect::<Vec<_>>(), vec!["common/brief-answers.md", "projects/demo/alerts.md"]);
    }

    #[test]
    fn only_a_note_that_an_approved_statement_ends_is_removed() {
        let gone = bound("The CSV export was removed.", RelationKind::Obsolete, "projects/demo/export.md");
        let removal = |path: &str| json!({"summary": "Removed.", "changes": [], "removals": [{"path": path, "reason": "The export is gone.", "basis": [1]}]});
        let plan = run(std::slice::from_ref(&gone), removal("projects/demo/export.md")).unwrap();
        assert_eq!(plan.removed.iter().collect::<Vec<_>>(), vec!["projects/demo/export.md"]);
        assert_eq!(plan.result.notes[0].action, NoteAction::Removed);
        assert!(run(std::slice::from_ref(&gone), removal("projects/demo/alerts.md")).unwrap_err().message.contains("can be removed"));
        let differs = bound(NO_ALERT, RelationKind::Differs, "projects/demo/alerts.md");
        assert!(run(&[differs], removal("projects/demo/alerts.md")).unwrap_err().message.contains("can be removed"));

        // The note was added to after the user was shown it: what they approved the end of is
        // not what is there now, so it is edited, not removed.
        let stale = Candidate { relation: Relation { digest: body_digest("# CSV export\n\nThe export writes a BOM.\n"), ..gone.relation.clone() }, ..gone.clone() };
        let error = run(std::slice::from_ref(&stale), removal("projects/demo/export.md")).unwrap_err();
        assert!(error.failure == crate::error::Failure::Rejected && error.message.contains("changed after the user was shown it"), "{}", error.message);
        let trimmed = json!({"summary": "s", "removals": [], "changes": [{"path": "projects/demo/export.md", "title": "", "body": "", "basis": [1], "edits": [edit("The export pages through rows.", "The CSV export was removed.")]}]});
        assert!(run(std::slice::from_ref(&stale), trimmed).is_ok());
        // A source list that grew is not a change to what the note says.
        let sourced = Candidate { relation: Relation { digest: body_digest("# CSV export\n\nThe export pages through rows.\n\n## Sources\n- 2026-11-01, user: \"page it\"\n"), ..gone.relation.clone() }, ..gone };
        assert!(run(&[sourced], removal("projects/demo/export.md")).is_ok());
    }

    #[test]
    fn every_statement_is_used_and_a_bound_note_is_the_one_changed() {
        let two = [approved(NO_ALERT), approved("Use short sentences.")];
        let one_used = json!({"summary": "s", "removals": [], "changes": [{"path": "projects/demo/alerts.md", "title": "", "body": "", "basis": [1], "edits": [add("Quiet jobs", NO_ALERT)]}]});
        assert!(run(&two, one_used).unwrap_err().message.contains("Left out: 2"));
        let unknown = json!({"summary": "s", "removals": [], "changes": [{"path": "projects/demo/alerts.md", "title": "", "body": "", "basis": [7], "edits": [edit("alert", "x")]}]});
        assert!(run(&two, unknown).unwrap_err().message.contains("not approved"));
        let none = json!({"summary": "s", "removals": [], "changes": [{"path": "projects/demo/alerts.md", "title": "", "body": "", "basis": [], "edits": [edit("alert", "x")]}]});
        assert!(run(&two, none).unwrap_err().message.contains("names no approved statement"));
        // The statement differs from alerts.md, so writing it somewhere else leaves the contradiction in place.
        let elsewhere = json!({"summary": "s", "removals": [], "changes": [{"path": "projects/demo/quiet.md", "title": "Quiet", "body": NO_ALERT, "edits": [], "basis": [1]}]});
        assert!(run(&[bound(NO_ALERT, RelationKind::Differs, "projects/demo/alerts.md")], elsewhere.clone()).unwrap_err().message.contains("must be edited"));
        // A note that no longer exists binds nothing.
        assert!(run(&[bound(NO_ALERT, RelationKind::Differs, "projects/demo/renamed.md")], elsewhere).is_ok());
    }

    #[test]
    fn existing_notes_take_targeted_edits_and_a_note_no_statement_names_is_only_added_to() {
        let candidates = [approved(NO_ALERT)];
        let whole = json!({"summary": "s", "removals": [], "changes": [{"path": "projects/demo/alerts.md", "title": "", "body": "Rewritten.", "edits": [], "basis": [1]}]});
        assert!(run(&candidates, whole).unwrap_err().message.contains("targeted edits"));
        // The user did not approve a change to what this note says: it is added to, or the change waits for them.
        let shared = Candidate { scope: Scope::Common, ..approved("Answer in brief sentences.") };
        let change = |edits: Value, title: &str| json!({"summary": "s", "removals": [], "changes": [{"path": "common/style.md", "title": title, "body": "", "basis": [1], "edits": edits}]});
        for (edits, title) in [(json!([edit("short", "brief")]), ""), (json!([{"op": "replace_section", "find": "", "section": "Style", "heading": "", "text": "x"}]), ""), (json!([add("Brief", "x")]), "Brief style")] {
            let error = run(std::slice::from_ref(&shared), change(edits, title)).unwrap_err();
            assert!(error.failure == crate::error::Failure::Rejected && error.message.contains("may only add to it") && error.message.contains("`followups`"), "{}", error.message);
        }
        let added = run(std::slice::from_ref(&shared), change(json!([add("Brief answers", "Answer in brief sentences.")]), "")).unwrap();
        assert!(added.rendered["common/style.md"].contains("Answer in short sentences.") && added.rendered["common/style.md"].contains("## Brief answers\n\nAnswer in brief sentences."));
        // The note a statement names may be rewritten where the statement requires it.
        let named = bound("Answer in brief sentences.", RelationKind::Differs, "common/style.md");
        assert!(run(std::slice::from_ref(&named), change(json!([edit("short", "brief")]), "")).unwrap().rendered["common/style.md"].contains("Answer in brief sentences."));
        let twice = json!({"summary": "s", "removals": [], "changes": [
            {"path": "projects/demo/alerts.md", "title": "", "body": "", "basis": [1], "edits": [add("Quiet", "No")]},
            {"path": "projects/demo/Alerts.md", "title": "", "body": "", "basis": [1], "edits": [add("Quiet", "No")]},
        ]});
        assert!(run(&candidates, twice).unwrap_err().message.contains("twice"));
        let absent = json!({"summary": "s", "removals": [], "changes": [{"path": "common/style.md", "title": "", "body": "", "basis": [1], "edits": [edit("not in the note", "x")]}]});
        assert!(run(&[named], absent).unwrap_err().message.contains("was not found"));
    }

    const ALERT_NOTE: &str = "projects/demo/alerts.md";
    const ALERT_WORDS: &str = "Every finished job raises a desktop alert.";

    fn followup(path: &str, change: &str, quotes: &[&str], basis: &[i64]) -> Value {
        json!({"path": path, "change": change, "quotes": quotes, "basis": basis})
    }

    #[test]
    fn a_note_no_statement_names_is_left_as_it_is_and_what_would_change_in_it_waits_for_the_user() {
        let candidates = [approved(NO_ALERT), Candidate { id: 41, ..approved("The CSV export was removed.") }];
        let answer = json!({"summary": "s", "removals": [], "stated": [],
            "changes": [{"path": "projects/demo/quiet.md", "title": "Quiet jobs", "body": NO_ALERT, "edits": [], "basis": [1]}],
            "followups": [followup(ALERT_NOTE, "updates", &[ALERT_WORDS], &[1]), followup("projects/demo/export.md", "retires", &["The export pages through rows."], &[2, 2])]});
        let plan = run(&candidates, answer).unwrap();
        // Only the new note is written. The notes the statements change are not touched.
        assert_eq!(plan.rendered.keys().collect::<Vec<_>>(), vec!["projects/demo/quiet.md"]);
        assert!(plan.base.is_empty() && plan.removed.is_empty());
        let note = &notes()[ALERT_NOTE];
        let export = &notes()["projects/demo/export.md"];
        assert_eq!(
            plan.followups,
            vec![
                Followup { of: 40, relation: Relation::to(RelationKind::Differs, ALERT_NOTE, "Alerts", vec![ALERT_WORDS.into()], body_digest(note)) },
                Followup { of: 41, relation: Relation::to(RelationKind::Obsolete, "projects/demo/export.md", "CSV export", vec!["The export pages through rows.".into()], body_digest(export)) },
            ]
        );
        let shown: Vec<(&str, NoteAction, Vec<String>)> = plan.result.notes.iter().map(|note| (note.path.as_str(), note.action, note.items.clone())).collect();
        assert_eq!(
            shown,
            vec![
                ("projects/demo/quiet.md", NoteAction::Created, vec![NO_ALERT.to_string()]),
                (ALERT_NOTE, NoteAction::Proposed, vec![NO_ALERT.to_string()]),
                ("projects/demo/export.md", NoteAction::Proposed, vec!["The CSV export was removed.".to_string(), "The CSV export was removed.".to_string()]),
            ]
        );
        // A statement whose only effect is on a note it did not name waits as a whole.
        let alone = json!({"summary": "s", "removals": [], "changes": [], "stated": [], "followups": [followup(ALERT_NOTE, "updates", &[ALERT_WORDS], &[1])]});
        let plan = run(&[approved(NO_ALERT)], alone).unwrap();
        assert!(plan.rendered.is_empty() && plan.followups.len() == 1);
    }

    #[test]
    fn a_followup_quotes_a_note_of_the_statements_folder_word_for_word_and_is_the_only_change_to_it() {
        let rejected = |candidates: &[Candidate], held: Value, changes: Value| {
            run(candidates, json!({"summary": "s", "removals": [], "stated": [], "changes": changes, "followups": [held]})).unwrap_err().message
        };
        let one = [approved(NO_ALERT)];
        assert!(rejected(&one, followup(ALERT_NOTE, "updates", &["Jobs raise alerts."], &[1]), json!([])).contains("word for word"));
        assert!(rejected(&one, followup(ALERT_NOTE, "updates", &[" "], &[1]), json!([])).contains("Quote at least one passage"));
        assert!(rejected(&one, followup("projects/demo/gone.md", "updates", &["x"], &[1]), json!([])).contains("does not exist"));
        assert!(rejected(&one, followup("projects/other/alerts.md", "updates", &["x"], &[1]), json!([])).contains("Invalid memory path"));
        assert!(rejected(&one, followup("common/style.md", "updates", &["Answer in short sentences."], &[1]), json!([])).contains("does not have the scope"));
        assert!(rejected(&one, followup(ALERT_NOTE, "updates", &[ALERT_WORDS], &[3]), json!([])).contains("not approved"));
        let also_added = json!([{"path": ALERT_NOTE, "title": "", "body": "", "basis": [1], "edits": [add("Quiet", NO_ALERT)]}]);
        assert!(rejected(&one, followup(ALERT_NOTE, "updates", &[ALERT_WORDS], &[1]), also_added).contains("twice"));
        let named = [bound(NO_ALERT, RelationKind::Differs, ALERT_NOTE)];
        assert!(rejected(&named, followup(ALERT_NOTE, "updates", &[ALERT_WORDS], &[1]), json!([])).contains("edit or remove that note instead"));
    }

    #[test]
    fn a_note_that_already_states_a_statement_is_listed_and_left_as_it_is() {
        let stated = |path: &str, quotes: &[&str]| json!({"summary": "s", "removals": [], "changes": [], "followups": [], "stated": [{"path": path, "quotes": quotes, "basis": [1]}]});
        let plan = run(&[approved("Every finished job raises a desktop alert.")], stated(ALERT_NOTE, &[ALERT_WORDS])).unwrap();
        assert!(plan.rendered.is_empty() && plan.removed.is_empty() && plan.followups.is_empty());
        assert_eq!(plan.result.notes, vec![NoteResult { path: ALERT_NOTE.into(), action: NoteAction::Unchanged, items: vec!["Every finished job raises a desktop alert.".into()] }]);
        // What a shared note says holds for this project as well; a note of this project does not reach the others.
        assert!(run(&[approved("Answer in short sentences.")], stated("common/style.md", &["Answer in short sentences."])).is_ok());
        let shared = Candidate { scope: Scope::Common, ..approved("Every finished job raises a desktop alert.") };
        assert!(run(&[shared], stated(ALERT_NOTE, &[ALERT_WORDS])).unwrap_err().message.contains("Write it into a note under common/"));
        assert!(run(&[approved(NO_ALERT)], stated(ALERT_NOTE, &["No job raises an alert."])).unwrap_err().message.contains("word for word"));
        // A statement that changes a note it names is not done by saying another note states it.
        let named = bound(NO_ALERT, RelationKind::Differs, ALERT_NOTE);
        assert!(run(&[named], stated("projects/demo/export.md", &["The export pages through rows."])).unwrap_err().message.contains("must be edited"));
    }

    #[test]
    fn the_model_is_given_the_statements_and_where_the_notes_are_rather_than_the_notes() {
        let candidates = [bound(NO_ALERT, RelationKind::Differs, "common/style.md")];
        let prompts = RefCell::new(Vec::new());
        let mut ask = |prompt: &str, _: &Value, _: &Path| {
            prompts.borrow_mut().push(prompt.to_string());
            Err::<Value, _>(Error::transient("stop here"))
        };
        let _ = plan("demo", &candidates, &notes(), Path::new("D:/memory"), Some("the last answer left a statement out"), Path::new("/tmp/a"), &mut ask);
        let prompt = prompts.borrow()[0].clone();
        assert!(prompt.contains(r#""approved":[{"id":1,"kind":"decision","text":"Finished jobs raise no desktop alert.","said_by":"user","date":"2026-11-17","scope":"common","relation":{"type":"differs","note":"common/style.md"}}]"#));
        assert!(prompt.contains(r#""memory_folder":"D:/memory""#) && prompt.contains(r#""note_folders":["common/","projects/demo/"]"#));
        assert!(prompt.contains(r#""search_collections":{"common":"common/","project-demo":"projects/demo/"}"#));
        assert!(!prompt.contains("Answer in short sentences.") && !prompt.contains("Every finished job raises a desktop alert."));
        assert!(prompt.contains("the last answer left a statement out"));
        assert!(prompt.find("\"approved\"").unwrap() < prompt.find("# Your task").unwrap());
        assert!(!PROMPT.chars().any(|c| ('\u{AC00}'..='\u{D7A3}').contains(&c)));

        // For a note a statement ends, the model is told whether it still reads as the user saw it.
        let gone = bound("The CSV export was removed.", RelationKind::Obsolete, "projects/demo/export.md");
        let stale = Candidate { relation: Relation { digest: "other".into(), ..gone.relation.clone() }, ..gone.clone() };
        for (candidate, changed) in [(gone, false), (stale, true)] {
            let _ = plan("demo", &[candidate], &notes(), Path::new("D:/memory"), None, Path::new("/tmp/a"), &mut ask);
            let prompt = prompts.borrow().last().unwrap().clone();
            assert!(prompt.contains(&format!(r#""relation":{{"type":"obsolete","note":"projects/demo/export.md","note_changed":{changed}}}"#)), "{prompt}");
        }
        for word in ["`note_changed`", "`scope`", "`basis`", "`previous_failure`", "`user_approved`", "`followups`", "`stated`", "`append`", "`add_section`"] {
            assert!(PROMPT.contains(word), "{word}");
        }
    }

    #[test]
    fn a_proposal_of_the_agent_that_the_user_approved_is_the_agents_and_the_user_approval_is_kept_with_it() {
        let proposal = "Leave the cleanup as it is for now.";
        let approved_proposal = Candidate { evidence: vec![quote(Speaker::Agent, proposal), quote(Speaker::User, "알겠어 일단 놔두자.")], ..approved(proposal) };
        let finding = Candidate { kind: Kind::Lesson, evidence: vec![quote(Speaker::Agent, "Paging fixes the timeout.")], ..approved("Paging fixes the timeout.") };
        let prompts = RefCell::new(Vec::new());
        let mut ask = |prompt: &str, _: &Value, _: &Path| {
            prompts.borrow_mut().push(prompt.to_string());
            Err::<Value, _>(Error::transient("stop here"))
        };
        let _ = plan("demo", &[approved_proposal.clone(), finding.clone(), approved(NO_ALERT)], &notes(), Path::new("D:/memory"), None, Path::new("/tmp/a"), &mut ask);
        let prompt = prompts.borrow()[0].clone();
        assert!(prompt.contains(r#""said_by":"agent","date":"2026-11-17","scope":"project","relation":{"type":"new","note":""},"user_approved":true}"#), "{prompt}");
        assert!(prompt.contains(r#""said_by":"agent","date":"2026-11-17","scope":"project","relation":{"type":"new","note":""},"user_approved":false}"#), "{prompt}");
        assert!(prompt.contains(r#""said_by":"user","date":"2026-11-17","scope":"project","relation":{"type":"new","note":""}}"#), "{prompt}");

        let created = |candidate: &Candidate| {
            let answer = json!({"summary": "Recorded.", "removals": [], "changes": [{"path": "projects/demo/cleanup.md", "title": "Cleanup", "body": candidate.text, "edits": [], "basis": [1]}]});
            run(std::slice::from_ref(candidate), answer).unwrap().rendered["projects/demo/cleanup.md"].clone()
        };
        let note = created(&approved_proposal);
        assert!(note.contains("authority: \"mixed_evidence\""), "{note}");
        assert!(note.ends_with(&format!("## Sources\n- 2026-11-17, agent: \"{proposal}\"\n- 2026-11-17, user: \"알겠어 일단 놔두자.\"\n")), "{note}");
        assert!(created(&finding).contains("authority: \"assistant_report\""));
        assert!(created(&approved(NO_ALERT)).contains("authority: \"user_decision\""));
    }

    #[test]
    fn a_plan_is_written_only_while_the_notes_are_as_it_saw_them() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("projects").join("demo");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("alerts.md"), "# Alerts\n\nold\n").unwrap();
        std::fs::write(folder.join("export.md"), "# Export\n\nold\n").unwrap();
        let base = notes::load_scope(dir.path(), "demo").unwrap();
        let plan = Plan {
            project: "demo".into(),
            base,
            rendered: BTreeMap::from([("projects/demo/alerts.md".to_string(), "# Alerts\n\nnew\n".to_string())]),
            removed: BTreeSet::from(["projects/demo/export.md".to_string()]),
            result: ApplyResult::default(),
            followups: Vec::new(),
        };
        apply(dir.path(), &plan).unwrap();
        assert_eq!(std::fs::read_to_string(folder.join("alerts.md")).unwrap(), "# Alerts\n\nnew\n");
        assert!(!folder.join("export.md").exists());
        // Applying again after an interruption is not an outside edit.
        apply(dir.path(), &plan).unwrap();
        // Neither is a change to a note the plan does not touch, such as one a sync brought in.
        std::fs::write(folder.join("unrelated.md"), "# Unrelated\n\nfrom another PC\n").unwrap();
        apply(dir.path(), &plan).unwrap();
        std::fs::write(folder.join("alerts.md"), "# Alerts\n\nedited by hand\n").unwrap();
        assert!(apply(dir.path(), &plan).unwrap_err().message.contains("changed after"));
    }

    #[test]
    fn a_plan_that_is_given_up_takes_back_what_it_wrote() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("projects").join("demo");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("alerts.md"), "# Alerts\n\nold\n").unwrap();
        std::fs::write(folder.join("export.md"), "# Export\n\nold\n").unwrap();
        std::fs::write(folder.join("style.md"), "# Style\n\nold\n").unwrap();
        let base = BTreeMap::from([
            ("projects/demo/alerts.md".to_string(), "# Alerts\n\nold\n".to_string()),
            ("projects/demo/export.md".to_string(), "# Export\n\nold\n".to_string()),
            ("projects/demo/style.md".to_string(), "# Style\n\nold\n".to_string()),
        ]);
        let plan = Plan {
            project: "demo".into(),
            base,
            rendered: BTreeMap::from([
                ("projects/demo/alerts.md".to_string(), "# Alerts\n\nnew\n".to_string()),
                ("projects/demo/paging.md".to_string(), "# Paging\n\nnew\n".to_string()),
                ("projects/demo/style.md".to_string(), "# Style\n\nnew\n".to_string()),
            ]),
            removed: BTreeSet::from(["projects/demo/export.md".to_string()]),
            result: ApplyResult::default(),
            followups: Vec::new(),
        };
        // Nothing was written yet: there is nothing to take back.
        assert_eq!(undo(dir.path(), &plan).unwrap(), 0);
        apply(dir.path(), &plan).unwrap();
        // Someone changed one of the written notes before the plan was given up.
        std::fs::write(folder.join("style.md"), "# Style\n\nedited by hand\n").unwrap();
        assert_eq!(undo(dir.path(), &plan).unwrap(), 3);
        assert_eq!(std::fs::read_to_string(folder.join("alerts.md")).unwrap(), "# Alerts\n\nold\n");
        assert_eq!(std::fs::read_to_string(folder.join("export.md")).unwrap(), "# Export\n\nold\n");
        assert!(!folder.join("paging.md").exists());
        assert_eq!(std::fs::read_to_string(folder.join("style.md")).unwrap(), "# Style\n\nedited by hand\n");
        assert_eq!(undo(dir.path(), &plan).unwrap(), 0);
    }
}
