//! Preparing candidates: what the marks of one step of a session become.
//!
//! The session marked what is to be remembered, with whose it is and the user's words. The
//! program checks those words against what the user said in the session, and the note a mark
//! names against the notes. No model is called and nothing is looked for in the conversation:
//! what the session did not mark is not offered. How a mark that names no note stands to the
//! notes is found when the user's approval is written (see `integrate`).

use std::collections::BTreeMap;
use std::path::Path;

use chrono::Local;

use crate::candidate::{Found, Quote, Relation, RelationKind, Scope, Speaker};
use crate::mark::{Change, Marked, Target};
use crate::notes::title_of;
use crate::proposal::body_digest;
use crate::session::{local_stamp, Session};
use crate::transcript::{Origin, Turn};

/// A quotation shorter than this must be the whole turn. A few characters lifted out of a long
/// turn are in it, but they show nothing of what was said.
pub(crate) const QUOTE_MIN: usize = 10;

/// The words a quotation takes from a turn, as they are kept. Line ends are compared as written
/// on any system, since a turn pasted on Windows carries its own.
fn quoted(turn: &Turn, quote: &str) -> Option<String> {
    let said = turn.text.replace("\r\n", "\n");
    let words = quote.replace("\r\n", "\n").trim().to_string();
    let whole = said.trim() == words;
    (!words.is_empty() && said.contains(&words) && (whole || words.chars().count() >= QUOTE_MIN)).then_some(words)
}

/// What a mark rests on, as the user is shown it and the note's sources list it. A mark of the
/// agent carries its own sentence as the agent's words. Of the user's words the session copied,
/// only what the user said before the mark is kept: words the program cannot find in a turn of
/// the user are not shown as the user's.
fn evidence(marked: &Marked, turns: &[Turn]) -> Vec<Quote> {
    let mut evidence = Vec::new();
    if marked.mark.by == Speaker::Agent {
        evidence.push(Quote { reference: format!("L{}", marked.line), quote: marked.mark.text.clone(), speaker: Speaker::Agent, at: local_stamp(&marked.at, &Local) });
    }
    for words in &marked.mark.said {
        let found = turns.iter().rev().filter(|turn| turn.line < marked.line && turn.role == "user" && turn.origin == Origin::User).find_map(|turn| quoted(turn, words).map(|quote| (turn, quote)));
        let Some((turn, quote)) = found else { continue };
        if evidence.iter().any(|known: &Quote| known.reference == turn.reference && known.quote == quote) {
            continue;
        }
        evidence.push(Quote { reference: turn.reference.clone(), quote, speaker: Speaker::User, at: local_stamp(&turn.timestamp, &Local) });
    }
    evidence
}

fn folder_scope(note: &str) -> Scope {
    if note.starts_with("common/") {
        Scope::Common
    } else {
        Scope::Project
    }
}

/// The path, relative to the memory folder, of a note a session named. It may name it as qmd
/// lists it (`project-<project>/…`, also as a `qmd://` link), with backslashes, or by its full path.
fn note_path(given: &str, memory: &Path) -> String {
    let mut path = given.trim().trim_start_matches("qmd://").replace('\\', "/");
    let root = memory.to_string_lossy().replace('\\', "/");
    let root = root.trim_end_matches('/');
    let inside = path.get(..root.len()).is_some_and(|start| start.eq_ignore_ascii_case(root)) && path[root.len()..].starts_with('/');
    if inside {
        path = path[root.len() + 1..].to_string();
    }
    let path = path.trim_start_matches("./");
    match path.strip_prefix("project-") {
        Some(rest) => format!("projects/{rest}"),
        None => path.to_string(),
    }
}

/// How a mark stands to the note the session named, when that note is one of the notes this
/// project may change and every passage the session copied is in it word for word. Otherwise the
/// session's choice is not used: the mark is offered as new content, and the notes it changes
/// are found when it is written.
fn named(target: &Target, notes: &BTreeMap<String, String>, memory: &Path) -> Option<Relation> {
    let path = note_path(&target.path, memory);
    let note = notes.get(&path)?;
    let text = note.replace("\r\n", "\n");
    let quotes: Vec<String> = target.quotes.iter().map(|quote| quote.replace("\r\n", "\n").trim().to_string()).filter(|quote| !quote.is_empty()).collect();
    if quotes.is_empty() || quotes.iter().any(|quote| !text.contains(quote.as_str())) {
        return None;
    }
    let kind = match target.change {
        Change::Updates => RelationKind::Differs,
        Change::Retires => RelationKind::Obsolete,
    };
    Some(Relation::to(kind, &path, &title_of(note), quotes, body_digest(note)))
}

/// The candidates one step of a session offers, one for every mark, in order. Nothing is stored here.
///
/// `notes` are the notes of `common/` and of the project, as the memory folder at `memory` holds
/// them now: a note a mark names is checked against them.
pub fn prepare(session: &Session, notes: &BTreeMap<String, String>, memory: &Path) -> Vec<Found> {
    session
        .marks
        .marks
        .iter()
        .map(|marked| {
            let relation = marked.mark.note.as_ref().and_then(|target| named(target, notes, memory)).unwrap_or_default();
            let scope = if relation.kind == RelationKind::New { marked.mark.scope } else { folder_scope(&relation.note) };
            Found { kind: marked.mark.kind, text: marked.mark.text.clone(), mark: marked.mark.id.clone(), scope, evidence: evidence(marked, &session.parsed.turns), relation }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::candidate::Kind;
    use crate::mark::{Mark, Resolved};
    use crate::transcript::{Parsed, Provider};
    use std::path::PathBuf;

    fn turn(line: usize, role: &str, origin: Origin, text: &str) -> Turn {
        Turn { reference: format!("L{line}"), line, role: role.into(), origin, timestamp: "2026-11-17T01:00:00Z".into(), text: text.into() }
    }

    fn mark(id: &str, kind: Kind, text: &str, by: Speaker, said: &[&str]) -> Mark {
        Mark { id: id.into(), kind, text: text.into(), by, said: said.iter().map(|words| words.to_string()).collect(), scope: Scope::Project, replaces: None, note: None }
    }

    fn naming(change: Change, path: &str, quotes: &[&str], mark: Mark) -> Mark {
        Mark { note: Some(Target { change, path: path.into(), quotes: quotes.iter().map(|quote| quote.to_string()).collect() }), ..mark }
    }

    fn session(marks: Vec<(usize, Mark)>) -> Session {
        let turns = vec![
            turn(2, "user", Origin::User, "Finished jobs get no desktop alert. They distract me during long runs."),
            turn(3, "assistant", Origin::Assistant, "Shall I page through the rows instead of loading them at once?"),
            turn(4, "user", Origin::User, "알겠어"),
            turn(6, "user", Origin::Agent, "Worker report: paging fixed the timeout."),
            turn(9, "user", Origin::User, "Later words of the user."),
        ];
        Session {
            transcript: PathBuf::from("/tmp/session.jsonl"),
            provider: Provider::Claude,
            parsed: Parsed { turns, ..Parsed::default() },
            project: "demo".into(),
            end_line: 9,
            end_hash: "h".into(),
            marks: Resolved { marks: marks.into_iter().map(|(line, mark)| Marked { line, at: "2026-11-17T01:05:00Z".into(), mark }).collect(), withdrawn: Vec::new() },
        }
    }

    fn run(session: &Session, notes: &BTreeMap<String, String>) -> Vec<Found> {
        prepare(session, notes, Path::new("D:/memory"))
    }

    fn notes() -> BTreeMap<String, String> {
        BTreeMap::from([
            ("projects/demo/alerts.md".to_string(), "# Alerts\n\nEvery finished job raises a desktop alert.\n\n## Sources\n- 2026-10-02, agent: \"raise alerts\"\n".to_string()),
            ("common/style.md".to_string(), "# Style\n\nAnswer in short sentences.\n".to_string()),
        ])
    }

    const ALERT: &str = "Finished background jobs raise no desktop alert, because alerts distract the user during long runs.";
    const PAGING: &str = "The export pages through rows instead of loading them at once.";

    #[test]
    fn a_mark_becomes_a_candidate_with_whose_it_is_and_the_users_words_found_in_the_session() {
        let marks = vec![
            (5, mark("a1", Kind::Decision, ALERT, Speaker::User, &["Finished jobs get no desktop alert.", "Later words of the user.", "not said by anyone"])),
            (7, mark("b2", Kind::Decision, PAGING, Speaker::Agent, &["알겠어", "Worker report: paging fixed the timeout."])),
        ];
        let offered = run(&session(marks), &BTreeMap::new());
        let (alert, paging) = (&offered[0], &offered[1]);
        assert_eq!((alert.text.as_str(), alert.mark.as_str(), alert.relation.kind), (ALERT, "a1", RelationKind::New));
        // Only what the user said before the mark is the user's: not later words, not words found nowhere.
        assert_eq!(alert.evidence.iter().map(|quote| (quote.reference.as_str(), quote.speaker, quote.quote.as_str())).collect::<Vec<_>>(), vec![("L2", Speaker::User, "Finished jobs get no desktop alert.")]);
        assert_eq!(alert.evidence[0].at, local_stamp("2026-11-17T01:00:00Z", &Local));
        // The agent's proposal is the agent's words; a short approval counts as the whole turn; another agent's report is not the user.
        assert_eq!(paging.evidence.iter().map(|quote| (quote.reference.as_str(), quote.speaker, quote.quote.as_str())).collect::<Vec<_>>(), vec![("L7", Speaker::Agent, PAGING), ("L4", Speaker::User, "알겠어")]);
        assert_eq!(paging.evidence[0].at, local_stamp("2026-11-17T01:05:00Z", &Local));
    }

    #[test]
    fn every_mark_is_offered_even_when_a_note_already_says_it() {
        let marks = vec![(5, mark("a1", Kind::Correction, "Answer in short sentences.", Speaker::User, &["Finished jobs get no desktop alert."])), (5, Mark { scope: Scope::Common, ..mark("b2", Kind::Lesson, PAGING, Speaker::Agent, &[]) })];
        let offered = run(&session(marks), &notes());
        assert_eq!(offered.iter().map(|found| (found.mark.as_str(), found.relation.kind, found.scope)).collect::<Vec<_>>(), vec![("a1", RelationKind::New, Scope::Project), ("b2", RelationKind::New, Scope::Common)]);
        assert!(run(&session(Vec::new()), &notes()).is_empty());
    }

    #[test]
    fn a_note_the_session_names_is_taken_once_the_program_finds_the_words_in_it_and_decides_the_folder() {
        let changes = naming(Change::Updates, "project-demo/alerts.md", &["Every finished job raises a desktop alert."], mark("a1", Kind::Decision, ALERT, Speaker::User, &["Finished jobs get no desktop alert."]));
        let ends = naming(Change::Retires, "D:\\memory\\common\\style.md", &["Answer in short sentences."], Mark { scope: Scope::Project, ..mark("b2", Kind::Correction, "Answers may be long.", Speaker::User, &["They distract me"]) });
        let offered = run(&session(vec![(5, changes), (5, ends)]), &notes());
        let shown: Vec<(RelationKind, &str, &str, Scope)> = offered.iter().map(|found| (found.relation.kind, found.relation.note.as_str(), found.relation.title.as_str(), found.scope)).collect();
        assert_eq!(shown, vec![(RelationKind::Differs, "projects/demo/alerts.md", "Alerts", Scope::Project), (RelationKind::Obsolete, "common/style.md", "Style", Scope::Common)]);
        assert_eq!(offered[0].relation.quotes, vec!["Every finished job raises a desktop alert.".to_string()]);
        assert_eq!(offered[0].relation.digest, body_digest(&notes()["projects/demo/alerts.md"]));
        assert_eq!(note_path("qmd://project-demo/alerts.md", Path::new("D:/memory")), "projects/demo/alerts.md");
        assert_eq!(note_path("d:/MEMORY/projects/demo/alerts.md", Path::new("D:/memory")), "projects/demo/alerts.md");
    }

    #[test]
    fn a_named_note_that_is_not_there_or_lacks_the_words_leaves_the_mark_new_content() {
        let marks = vec![
            (5, naming(Change::Updates, "projects/demo/alerts.md", &["Jobs raise alerts."], mark("a1", Kind::Decision, ALERT, Speaker::User, &["Finished jobs"]))),
            (5, naming(Change::Updates, "projects/other/alerts.md", &["Every finished job raises a desktop alert."], mark("b2", Kind::Decision, PAGING, Speaker::User, &["Finished jobs"]))),
            (5, naming(Change::Retires, "projects/demo/style.md", &["x"], mark("c3", Kind::Lesson, "Pages time out.", Speaker::Agent, &[]))),
            (5, naming(Change::Updates, "projects/demo/alerts.md", &[" "], mark("d4", Kind::Decision, "No alerts at all.", Speaker::User, &["Finished jobs"]))),
        ];
        let offered = run(&session(marks), &notes());
        assert!(offered.iter().all(|found| found.relation == Relation::new() && found.scope == Scope::Project), "{offered:?}");
        assert_eq!(offered.len(), 4);
    }
}
