//! Marks: what a session, while it works, says is to be remembered.
//!
//! A hook tells the session to run `lore-cli mark`. The command writes nothing: it prints one
//! line, and that line lands in the session file as the result of a tool call. The app reads the
//! marks from there when the session is prepared, so marking works inside a sandbox and needs no
//! path into the app's data. Only what a session marks becomes a candidate: nothing is looked for
//! in the conversation afterwards. The session knows who said what, so a mark says it.

use std::hash::{BuildHasher, Hasher};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::candidate::{Kind, Scope, Speaker};
use crate::error::{Error, Result};

pub const PREFIX: &str = "LORE-MARK ";
/// A mark is a sentence or three. A longer one is a report, which the user cannot check at a glance.
pub const TEXT_LIMIT: usize = 600;
/// Output wrapped as JSON inside JSON is unwrapped this many times at most.
const DEPTH: usize = 3;

const USAGE: &str = "Use lore-cli mark <fact|practice|rule> \"<sentences>\" --by <user|agent> [options], lore-cli mark <remove|share> \"<why>\" --from <note> --by <user|agent> [options], or lore-cli mark cancel <id>. All options: lore-cli mark --help";
const OPTIONS: [&str; 8] = ["--by", "--said", "--common", "--updates", "--retires", "--from", "--quote", "--replaces"];
const BY: &str = "--by agent for what you found or proposed; --by user for what the user said in this session.";

/// The syntax lives here; what is kept is in the Lore section of the agent's instructions.
pub fn help() -> String {
    format!(
        "lore-cli mark - mark a fact, practice or rule, or a change to the notes, for the user's review

Usage:
  lore-cli mark <fact|practice|rule> \"<sentences>\" --by <user|agent> [options]
  lore-cli mark <remove|share> \"<why>\" --from <note> --by <user|agent> [options]
  lore-cli mark cancel <id>

Kinds (the Lore section of your instructions says what is kept):
  fact       How a tool, platform, machine, server, external system or the domain behaves.
  practice   How the user wants you to work with them and on their machine.
  rule       What all work (code, screens, docs, commits, PRs, releases) must follow,
             not one feature only.

Changes to the notes, which add nothing to remember (the sentence says why):
  remove     Take a note, or the passages given with --quote, out of the notes: it is wrong
             and nothing replaces it, or it is not something Lore keeps.
  share      Move a project note, or the passages given with --quote, into the notes every
             project reads, with the sources they rest on.

Sentences: one to three, at most {TEXT_LIMIT} characters, readable without this conversation:
what holds, the reason if one was given, and where it applies.

Options:
  --by <user|agent>    Whose it is: user for what the user said in this session, agent for
                       what you found or proposed. Another agent's messages are not the user's.
  --said \"<words>\"     The user's words it rests on, copied exactly from one message; repeatable.
                       Required with --by user. Under {quote_min} characters it must be the
                       user's whole message. Words Lore cannot find in the user's messages are
                       not shown as the user's.
  --common             It applies to every project, not only this one.
  --updates <note>     It changes what this note says (path as qmd lists it).
  --retires <note>     What this note says no longer applies.
  --from <note>        The note a remove or share acts on (path as qmd lists it). Required with
                       remove and share, and only with them.
  --quote \"<words>\"    The note's words it changes or ends, copied exactly. Required with
                       --updates or --retires; a mark names one note. With --from, the passages
                       to remove or share, each found once in the note; without, the whole note.
  --replaces <id>      It takes the place of an earlier mark of this session.

Output: one line, LORE-MARK {{...}}, with the mark's id. Nothing is written now.
Exit status: 0 the mark was printed; 2 the mark was refused, with the reason on stderr.

Examples:
  lore-cli mark fact \"The build server has no internet access, so a build there fails unless its dependencies are already in the local cache.\" --by agent
  lore-cli mark practice \"Ask before deleting files you did not create in this session, even when they look unused.\" --by user --said \"Ask me before deleting files you didn't make\" --common
  lore-cli mark remove \"The proxy, not the firewall, blocked the build; the code shows it.\" --from project-demo/build-server.md --quote \"The firewall blocks it.\" --by agent
  lore-cli mark share \"Answering with the status first holds in every project.\" --from project-demo/reporting.md --by user --said \"apply this to all projects\"
  lore-cli mark cancel 3fa9c2",
        quote_min = crate::prepare::QUOTE_MIN
    )
}

pub fn asks_help(args: &[String]) -> bool {
    args.iter().any(|arg| matches!(arg.as_str(), "--help" | "-h"))
}

fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, left) in a.chars().enumerate() {
        let mut previous = row[0];
        row[0] = i + 1;
        for (j, right) in b.iter().enumerate() {
            let above = row[j + 1];
            row[j + 1] = (above + 1).min(row[j] + 1).min(previous + usize::from(left != *right));
            previous = above;
        }
    }
    row[b.len()]
}

/// An option a mistyped one was probably meant to be. A short one only counts when one letter is off,
/// since two letters turn `--why` into `--by`.
fn meant(flag: &str) -> Option<&'static str> {
    let near = if flag.chars().count() >= 6 { 2 } else { 1 };
    OPTIONS.into_iter().map(|option| (distance(flag, option), option)).filter(|(apart, _)| *apart <= near).min().map(|(_, option)| option)
}

fn unknown_option(flag: &str) -> Error {
    let guess = meant(flag).map(|option| format!(" Did you mean {option}?")).unwrap_or_default();
    Error::permanent(format!("Unknown option {flag}.{guess} Options: {} (lore-cli mark --help).", OPTIONS.join(", ")))
}

fn missing_value(flag: &str) -> Error {
    Error::permanent(format!("Missing value after {flag}. All options: lore-cli mark --help"))
}

/// What a mark does to a note that already exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Change {
    /// The note says something that the mark changes.
    Updates,
    /// What the note says no longer applies.
    Retires,
    /// The note a `remove` or `share` mark acts on: the quoted passages, or all of it.
    From,
}

/// A note path names a note of the shared folder: `common/<file>`, as qmd lists it or under the
/// memory folder.
fn names_shared_note(path: &str) -> bool {
    let path = path.trim().trim_start_matches("qmd://").replace('\\', "/");
    let parts: Vec<&str> = path.split('/').filter(|part| !part.is_empty()).collect();
    match parts.as_slice() {
        [.., parent, folder, _] => *folder == "common" && *parent != "projects",
        [folder, _] => *folder == "common",
        _ => false,
    }
}

/// A note of the memory folder that the session read and names, with the words of it that the mark changes or ends.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Target {
    pub change: Change,
    /// As the session gave it: relative to the memory folder, or as qmd lists it.
    pub path: String,
    pub quotes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mark {
    /// Printed with the mark, so that the session can replace or withdraw it later.
    pub id: String,
    pub kind: Kind,
    pub text: String,
    /// Whose it is: the user said it, or the agent proposed or found it.
    pub by: Speaker,
    /// The user's words it rests on, as the session copied them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub said: Vec<String>,
    #[serde(default)]
    pub scope: Scope,
    /// The id of an earlier mark that this one takes the place of.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replaces: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<Target>,
}

impl Mark {
    /// Why the mark cannot be kept as it is, if it cannot.
    pub fn problem(&self) -> Option<String> {
        let length = self.text.chars().count();
        if length == 0 {
            return Some("The mark has no sentence: lore-cli mark <kind> \"<one to three sentences>\" --by <user|agent>.".into());
        }
        if length > TEXT_LIMIT {
            return Some(format!("A mark is one to three sentences, at most {TEXT_LIMIT} characters; this one has {length}. Keep what holds, the reason and where it applies; leave out how the session got there."));
        }
        // A refusal is followed to the letter, so it says when the mark should not be made at all
        // rather than how to make it pass.
        if self.by == Speaker::User && self.said.is_empty() {
            return Some("A mark --by user rests on the user's words: add --said \"<words copied from one of the user's messages>\". If the user did not say it, it is not --by user.".into());
        }
        None
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Entry {
    Mark(Mark),
    /// The id of an earlier mark that the session withdraws.
    Cancel(String),
}

/// What the session printed and the line of the session file it was read from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placed {
    pub line: usize,
    /// When it was printed, as the session file has it. Empty when the file has no time.
    pub at: String,
    pub entry: Entry,
}

/// A mark that is still in force after what the session withdrew and replaced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Marked {
    pub line: usize,
    pub at: String,
    pub mark: Mark,
}

/// The marks of one step of a session, once the replacements and withdrawals in it are applied.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Resolved {
    pub marks: Vec<Marked>,
    /// Marks of earlier steps that this step withdrew or replaced.
    pub withdrawn: Vec<String>,
}

fn take_back(id: &str, marks: &mut Vec<Marked>, withdrawn: &mut Vec<String>) {
    let before = marks.len();
    marks.retain(|marked| marked.mark.id != id);
    if marks.len() == before && !withdrawn.iter().any(|earlier| earlier == id) {
        withdrawn.push(id.to_string());
    }
}

/// Apply, in the order they were printed, what a step's marks replace and withdraw. What they
/// name and this step does not hold was marked in an earlier step.
pub fn resolve(placed: &[Placed]) -> Resolved {
    let mut resolved = Resolved::default();
    for item in placed {
        match &item.entry {
            Entry::Mark(mark) => {
                if resolved.marks.iter().any(|marked| marked.mark.id == mark.id) {
                    continue;
                }
                if let Some(earlier) = &mark.replaces {
                    take_back(earlier, &mut resolved.marks, &mut resolved.withdrawn);
                }
                resolved.marks.push(Marked { line: item.line, at: item.at.clone(), mark: mark.clone() });
            }
            Entry::Cancel(id) => take_back(id, &mut resolved.marks, &mut resolved.withdrawn),
        }
    }
    resolved
}

/// A short id for a new mark. A session sees it in the command's output and names it to replace
/// or withdraw the mark; it only has to differ from the other marks of that session.
pub fn new_id() -> String {
    let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
    hasher.write_u128(SystemTime::now().duration_since(UNIX_EPOCH).map(|elapsed| elapsed.as_nanos()).unwrap_or(0));
    hasher.write_u32(std::process::id());
    format!("{:06x}", hasher.finish() & 0xff_ffff)
}

/// What `lore-cli mark` was given, after `mark`. `id` is the id a new mark gets.
pub fn from_args(args: &[String], id: String) -> Result<Entry> {
    let usage = || Error::permanent(USAGE);
    if args.first().map(String::as_str) == Some("cancel") {
        let target = args.get(1).map(|value| value.trim()).filter(|value| !value.is_empty()).ok_or_else(usage)?;
        if args.len() > 2 {
            return Err(usage());
        }
        return Ok(Entry::Cancel(target.to_string()));
    }
    let first = args.first().ok_or_else(usage)?;
    let kind = Kind::parse(first).ok_or_else(|| Error::permanent(format!("Unknown kind \"{first}\". A mark is fact, practice or rule, or remove or share for a change to the notes; lore-cli mark --help says what each holds.")))?;
    let (mut words, mut by, mut said, mut scope, mut replaces) = (Vec::new(), None, Vec::new(), Scope::Project, None);
    let (mut targets, mut quotes): (Vec<(Change, String)>, Vec<String>) = (Vec::new(), Vec::new());
    let mut rest = args[1..].iter();
    while let Some(arg) = rest.next() {
        let mut value = || rest.next().map(|value| value.trim().to_string()).ok_or_else(|| missing_value(arg));
        match arg.as_str() {
            flag @ ("--updates" | "--retires" | "--from") => {
                let change = match flag {
                    "--updates" => Change::Updates,
                    "--retires" => Change::Retires,
                    _ => Change::From,
                };
                let path = value()?;
                if path.is_empty() {
                    return Err(missing_value(flag));
                }
                targets.push((change, path));
            }
            "--quote" => quotes.push(value()?),
            "--by" => {
                by = Some(match value()?.as_str() {
                    "user" => Speaker::User,
                    "agent" => Speaker::Agent,
                    other => return Err(Error::permanent(format!("--by \"{other}\" is not user or agent. {BY}"))),
                })
            }
            "--said" => said.push(value()?),
            "--common" => scope = Scope::Common,
            "--replaces" => {
                let id = value()?;
                if id.is_empty() {
                    return Err(missing_value(arg));
                }
                replaces = Some(id);
            }
            flag if flag.starts_with("--") => return Err(unknown_option(flag)),
            word => words.push(word),
        }
    }
    said.retain(|words| !words.is_empty());
    quotes.retain(|words| !words.is_empty());
    let by = by.ok_or_else(|| Error::permanent(format!("Missing --by. {BY}")))?;
    if targets.len() > 1 {
        return Err(Error::permanent("A mark names one note, with --updates, --retires or --from once. Mark another note's change separately."));
    }
    let note = if kind.is_statement() {
        match (targets.pop(), quotes.is_empty()) {
            (Some((Change::From, _)), _) => {
                return Err(Error::permanent(format!(
                    "--from names the note a remove or share mark acts on. A {} that changes or ends a note names it with --updates or --retires.",
                    kind.as_str()
                )))
            }
            (None, true) => None,
            (None, false) => return Err(Error::permanent("--quote gives the words of the note named by --updates or --retires; name the note.")),
            (Some(_), true) => return Err(Error::permanent("Add --quote \"<the words of the note that this changes or ends, copied exactly>\".")),
            (Some((change, path)), false) => Some(Target { change, path, quotes }),
        }
    } else {
        let action = kind.as_str();
        match targets.pop() {
            Some((Change::From, path)) => {
                if scope == Scope::Common {
                    return Err(Error::permanent(format!("--common is for a statement. A {action} mark acts on the note --from names, in the folder it is in.")));
                }
                if kind == Kind::Share && names_shared_note(&path) {
                    return Err(Error::permanent(format!("share moves a project note into the shared notes, and {path} is already one of them.")));
                }
                Some(Target { change: Change::From, path, quotes })
            }
            Some((other, _)) => {
                let flag = if other == Change::Updates { "--updates" } else { "--retires" };
                return Err(Error::permanent(format!("A {action} mark names its note with --from, not {flag}.")));
            }
            None => return Err(Error::permanent(format!("Add --from <note>: the note this {action} acts on, with --quote for each passage, or no --quote for the whole note."))),
        }
    };
    let mark = Mark { id, kind, text: words.join(" ").trim().to_string(), by, said, scope, replaces, note };
    match mark.problem() {
        Some(problem) => Err(Error::permanent(problem)),
        None => Ok(Entry::Mark(mark)),
    }
}

/// The line `lore-cli mark` prints.
pub fn line(entry: &Entry) -> String {
    format!("{PREFIX}{}", serde_json::to_string(entry).unwrap_or_default())
}

fn readable(entry: &Entry) -> bool {
    match entry {
        Entry::Mark(mark) => !mark.id.trim().is_empty() && !mark.text.trim().is_empty(),
        Entry::Cancel(id) => !id.trim().is_empty(),
    }
}

fn collect(value: &Value, depth: usize, found: &mut Vec<Entry>) {
    match value {
        Value::String(text) => {
            let before = found.len();
            for line in text.lines() {
                let Some(rest) = line.trim().strip_prefix(PREFIX) else { continue };
                if let Ok(entry) = serde_json::from_str::<Entry>(rest.trim()) {
                    if readable(&entry) && !found.contains(&entry) {
                        found.push(entry);
                    }
                }
            }
            // Codex stores a command's output as a JSON text inside the record.
            if found.len() == before && depth < DEPTH && text.trim_start().starts_with(['{', '[']) {
                if let Ok(inner) = serde_json::from_str::<Value>(text) {
                    collect(&inner, depth + 1, found);
                }
            }
        }
        Value::Array(items) => items.iter().for_each(|item| collect(item, depth, found)),
        Value::Object(map) => map.values().for_each(|item| collect(item, depth, found)),
        _ => {}
    }
}

/// What the output of a tool call marked, in the order it was printed.
pub fn entries_in(output: &Value) -> Vec<Entry> {
    let mut found = Vec::new();
    collect(output, 0, &mut found);
    found
}

/// What the hook adds to each prompt. It goes into every prompt of every session, so it states
/// only that memory is on and points to where what is kept is explained. `cli` is the command that
/// runs `lore-cli`, quoted for a shell.
pub fn instruction(cli: &str) -> String {
    format!(
        "Lore memory is on in this session. Earlier notes for this work are searchable with the lore-memory skill, \
         and `{cli} mark` keeps only what the Lore section of your instructions lists."
    )
}

/// The path of an executable as a shell command: quoted when it needs to be, with forward slashes.
pub fn shell_command(path: &str) -> String {
    let path = path.replace('\\', "/");
    if path.chars().all(|c| c.is_ascii_alphanumeric() || "/._-:".contains(c)) {
        path
    } else {
        format!("\"{}\"", path.replace('"', "\\\""))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn args(words: &[&str]) -> Vec<String> {
        words.iter().map(|word| word.to_string()).collect()
    }

    fn mark(id: &str, kind: Kind, text: &str) -> Mark {
        Mark { id: id.into(), kind, text: text.into(), by: Speaker::User, said: vec!["no alerts".into()], scope: Scope::Project, replaces: None, note: None }
    }

    fn placed(line: usize, entry: Entry) -> Placed {
        Placed { line, at: String::new(), entry }
    }

    #[test]
    fn a_printed_mark_is_read_back_from_plain_and_from_wrapped_output() {
        let first = Entry::Mark(Mark { by: Speaker::Agent, said: vec!["알겠어 일단 놔두자.".into()], replaces: Some("0a1b2c".into()), ..mark("3fa9c2", Kind::Rule, "No desktop alerts for finished jobs; \"quiet\" was the user's word.") });
        let second = Entry::Cancel("0a1b2c".into());
        let printed = format!("{}\nother output\n  {}\n", line(&first), line(&second));
        assert_eq!(entries_in(&json!(printed)), vec![first.clone(), second.clone()]);
        // Claude Code: a list of text blocks. Codex: the output as a JSON text.
        assert_eq!(entries_in(&json!([{"type": "text", "text": printed}])), vec![first.clone(), second.clone()]);
        let wrapped = json!({"output": printed, "metadata": {"exit_code": 0}}).to_string();
        assert_eq!(entries_in(&json!(wrapped)), vec![first, second]);
    }

    #[test]
    fn text_that_only_mentions_the_prefix_is_not_a_mark() {
        assert!(entries_in(&json!("Run LORE-MARK later")).is_empty());
        assert!(entries_in(&json!("LORE-MARK not json")).is_empty());
        assert!(entries_in(&json!("LORE-MARK {\"mark\":{\"id\":\"a\",\"kind\":\"rumour\",\"text\":\"x\",\"by\":\"user\"}}")).is_empty());
        assert!(entries_in(&json!("LORE-MARK {\"mark\":{\"id\":\"a\",\"kind\":\"fact\",\"text\":\"  \",\"by\":\"user\"}}")).is_empty());
        assert!(entries_in(&json!("LORE-MARK {\"cancel\":\" \"}")).is_empty());
        // A mark without an id or without whose it is cannot be replaced or attributed.
        assert!(entries_in(&json!("LORE-MARK {\"kind\":\"fact\",\"text\":\"Pages time out.\"}")).is_empty());
        assert!(entries_in(&json!("LORE-MARK {\"mark\":{\"id\":\"a\",\"kind\":\"fact\",\"text\":\"Pages time out.\"}}")).is_empty());
        // Marks of an earlier version, made under other criteria, are not read.
        for old in ["decision", "correction", "lesson"] {
            assert!(entries_in(&json!(format!("LORE-MARK {{\"mark\":{{\"id\":\"a\",\"kind\":\"{old}\",\"text\":\"No alerts.\",\"by\":\"user\",\"said\":[\"no alerts\"]}}}}"))).is_empty(), "{old}");
        }
        let once = line(&Entry::Mark(mark("a", Kind::Practice, "Ask before deleting.")));
        assert_eq!(entries_in(&json!(format!("{once}\n{once}"))).len(), 1);
    }

    #[test]
    fn the_command_line_becomes_a_mark_with_whose_it_is_and_the_users_words() {
        let entry = from_args(&args(&["rule", "Finished jobs raise no desktop alert.", "--by", "agent", "--said", " 알겠어 일단 놔두자. ", "--said", "", "--common", "--replaces", "0a1b2c"]), "3fa9c2".into()).unwrap();
        let expected = Mark { by: Speaker::Agent, said: vec!["알겠어 일단 놔두자.".into()], scope: Scope::Common, replaces: Some("0a1b2c".into()), ..mark("3fa9c2", Kind::Rule, "Finished jobs raise no desktop alert.") };
        assert_eq!(entry, Entry::Mark(expected));
        // A sentence given as several words is joined; what the agent found needs none of the user's words.
        let fact = from_args(&args(&["fact", "Paging", "fixes", "the", "timeout.", "--by", "agent"]), "b".into()).unwrap();
        assert_eq!(fact, Entry::Mark(Mark { by: Speaker::Agent, said: Vec::new(), ..mark("b", Kind::Fact, "Paging fixes the timeout.") }));
        assert_eq!(from_args(&args(&["cancel", " 3fa9c2 "]), "c".into()).unwrap(), Entry::Cancel("3fa9c2".into()));
    }

    #[test]
    fn a_mark_names_the_note_it_changes_or_ends_with_the_words_of_it() {
        let updates = from_args(&args(&["rule", "No alerts.", "--by", "user", "--said", "no alerts", "--updates", "project-demo/alerts.md", "--quote", " Every job alerts. ", "--quote", "Alerts are on."]), "a".into()).unwrap();
        let target = Target { change: Change::Updates, path: "project-demo/alerts.md".into(), quotes: vec!["Every job alerts.".into(), "Alerts are on.".into()] };
        assert_eq!(updates, Entry::Mark(Mark { note: Some(target.clone()), ..mark("a", Kind::Rule, "No alerts.") }));
        let retires = from_args(&args(&["rule", "The export is gone.", "--by", "user", "--said", "no alerts", "--retires", "projects/demo/export.md", "--quote", "The export pages."]), "b".into()).unwrap();
        let Entry::Mark(retired) = &retires else { panic!("expected a mark") };
        assert_eq!(retired.note.as_ref().map(|note| note.change), Some(Change::Retires));
        // The printed line carries the note, and is read back as it was printed.
        assert_eq!(entries_in(&json!(line(&updates))), vec![updates]);
        let refused = |words: &[&str]| from_args(&args(words), "a".into()).unwrap_err().message;
        assert!(refused(&["rule", "x", "--by", "user", "--said", "no alerts", "--updates", "a.md"]).contains("--quote"));
        assert!(refused(&["rule", "x", "--by", "user", "--said", "no alerts", "--quote", "y"]).contains("name the note"));
        assert!(refused(&["rule", "x", "--by", "user", "--said", "no alerts", "--updates", "a.md", "--retires", "b.md", "--quote", "y"]).contains("one note"));
    }

    #[test]
    fn a_mark_that_cannot_be_kept_as_given_is_refused_with_what_was_given_and_what_to_change() {
        let refused = |words: &[&str]| from_args(&args(words), "a".into()).unwrap_err().message;
        assert!(refused(&["rule", "No alerts.", "--said", "no alerts"]).starts_with("Missing --by."));
        assert!(refused(&["rule", "No alerts.", "--by", "assistant", "--said", "x"]).starts_with("--by \"assistant\" is not user or agent."));
        assert!(refused(&["rule", "No alerts.", "--by"]).starts_with("Missing value after --by."));
        assert!(refused(&["fact", "Pages.", "--by", "agent", "--said"]).starts_with("Missing value after --said."));
        assert!(refused(&["fact", "Pages.", "--by", "agent", "--replaces", " "]).starts_with("Missing value after --replaces."));
        assert!(refused(&["fact", "Pages.", "--by", "agent", "--updates", ""]).starts_with("Missing value after --updates."));
        assert!(refused(&["fact", &"word ".repeat(200), "--by", "agent"]).contains("at most 600 characters; this one has 999."));
        assert!(refused(&["fact", "--by", "agent"]).contains("no sentence"));
        assert!(refused(&["note", "x", "--by", "user"]).starts_with("Unknown kind \"note\"."));
        // A session that still has the guidance of an earlier version is told the kinds there are now.
        let old = refused(&["decision", "No alerts.", "--by", "user", "--said", "no alerts"]);
        assert!(old.starts_with("Unknown kind \"decision\".") && old.contains("fact, practice or rule"), "{old}");
        for words in [&[][..], &["cancel"][..], &["cancel", "a", "b"][..]] {
            assert!(refused(words).contains("lore-cli mark cancel <id>"), "{words:?}");
        }
    }

    #[test]
    fn a_mark_of_the_user_needs_their_words_whatever_its_kind() {
        let given = |words: &[&str]| from_args(&args(words), "a".into());
        for kind in Kind::STATEMENTS {
            let refused = given(&[kind.as_str(), "Ask first.", "--by", "user"]).unwrap_err().message;
            assert!(refused.contains("add --said") && refused.contains("If the user did not say it, it is not --by user."), "{refused}");
            assert!(given(&[kind.as_str(), "Ask first.", "--by", "agent"]).is_ok(), "{}", kind.as_str());
        }
        for kind in Kind::CHANGES {
            let refused = given(&[kind.as_str(), "It is wrong.", "--from", "project-demo/a.md", "--by", "user"]).unwrap_err().message;
            assert!(refused.contains("add --said"), "{refused}");
            assert!(given(&[kind.as_str(), "It is wrong.", "--from", "project-demo/a.md", "--by", "agent"]).is_ok(), "{}", kind.as_str());
        }
        // What the agent proposed may carry the user's approval.
        assert!(given(&["practice", "Ask first.", "--by", "agent", "--said", "ask me"]).is_ok());
    }

    #[test]
    fn a_remove_or_share_names_the_note_with_from_and_takes_passages_or_the_whole_note() {
        let given = |words: &[&str]| from_args(&args(words), "a".into());
        let passages = given(&["remove", "The firewall was never the cause.", "--from", "project-demo/build.md", "--quote", " The firewall blocks it. ", "--by", "agent"]).unwrap();
        let target = Target { change: Change::From, path: "project-demo/build.md".into(), quotes: vec!["The firewall blocks it.".into()] };
        assert_eq!(passages, Entry::Mark(Mark { by: Speaker::Agent, said: Vec::new(), note: Some(target), ..mark("a", Kind::Remove, "The firewall was never the cause.") }));
        // Without --quote the whole note is meant; the printed line is read back as it was printed.
        let whole = given(&["share", "Holds in every project.", "--from", "projects/demo/reporting.md", "--by", "user", "--said", "no alerts"]).unwrap();
        let Entry::Mark(shared) = &whole else { panic!("expected a mark") };
        assert_eq!(shared.note, Some(Target { change: Change::From, path: "projects/demo/reporting.md".into(), quotes: Vec::new() }));
        assert_eq!(entries_in(&json!(line(&whole))), vec![whole.clone()]);
        let refused = |words: &[&str]| given(words).unwrap_err().message;
        assert!(refused(&["remove", "Wrong.", "--by", "agent"]).starts_with("Add --from <note>"));
        assert!(refused(&["remove", "Wrong.", "--retires", "project-demo/a.md", "--quote", "x", "--by", "agent"]).contains("with --from, not --retires"));
        assert!(refused(&["share", "Everywhere.", "--from", "project-demo/a.md", "--common", "--by", "agent"]).starts_with("--common is for a statement."));
        assert!(refused(&["fact", "Pages.", "--from", "project-demo/a.md", "--quote", "x", "--by", "agent"]).contains("--updates or --retires"));
        assert!(refused(&["remove", "Wrong.", "--from", "a.md", "--from", "b.md", "--by", "agent"]).contains("one note"));
        // A shared note cannot be shared again, however it is named.
        for shared in ["common/style.md", "qmd://common/style.md", "/home/me/lore-memory/common/style.md", "C:\\memory\\common\\style.md"] {
            assert!(refused(&["share", "Everywhere.", "--from", shared, "--by", "agent"]).contains("already one of them"), "{shared}");
        }
        // A project that happens to be called "common" is still a project.
        assert!(given(&["share", "Everywhere.", "--from", "projects/common/style.md", "--by", "agent"]).is_ok());
        assert!(given(&["remove", "Not kept.", "--from", "common/style.md", "--by", "agent"]).is_ok());
    }

    #[test]
    fn an_unknown_option_lists_the_options_and_names_the_one_a_typo_was_meant_to_be() {
        let refused = |words: &[&str]| from_args(&args(words), "a".into()).unwrap_err().message;
        let listed = "Options: --by, --said, --common, --updates, --retires, --from, --quote, --replaces (lore-cli mark --help).";
        assert_eq!(refused(&["fact", "Pages.", "--by", "agent", "--why", "x"]), format!("Unknown option --why. {listed}"));
        assert_eq!(refused(&["fact", "Pages.", "--by", "agent", "--sayd", "x"]), format!("Unknown option --sayd. Did you mean --said? {listed}"));
        assert_eq!(refused(&["fact", "Pages.", "--by", "agent", "--update", "a.md"]), format!("Unknown option --update. Did you mean --updates? {listed}"));
        assert_eq!(refused(&["fact", "Pages.", "--by", "agent", "--qoute", "x"]), format!("Unknown option --qoute. Did you mean --quote? {listed}"));
        assert_eq!(refused(&["fact", "Pages.", "--by", "agent", "--help-me"]), format!("Unknown option --help-me. {listed}"));
    }

    #[test]
    fn the_help_names_every_kind_and_option_the_command_takes_and_the_limits_it_checks() {
        let text = help();
        for kind in Kind::STATEMENTS.into_iter().chain(Kind::CHANGES) {
            assert!(text.contains(&format!("  {}", kind.as_str())), "{}", kind.as_str());
        }
        for option in OPTIONS {
            assert!(text.contains(&format!("  {option} ")), "{option}");
        }
        assert!(text.contains("lore-cli mark cancel <id>"));
        assert!(text.contains(&format!("at most {TEXT_LIMIT} characters")));
        assert!(text.contains(&format!("Under {} characters", crate::prepare::QUOTE_MIN)));
        assert!(!text.chars().any(|c| ('\u{AC00}'..='\u{D7A3}').contains(&c)));
        assert!(asks_help(&args(&["--help"])) && asks_help(&args(&["rule", "x", "-h"])));
        assert!(!asks_help(&args(&["fact", "Run with --help first.", "--by", "agent"])));
    }

    #[test]
    fn replacements_and_withdrawals_apply_in_order_and_what_an_earlier_step_holds_is_withdrawn() {
        let entry = |id: &str, replaces: Option<&str>| Entry::Mark(Mark { replaces: replaces.map(str::to_string), ..mark(id, Kind::Rule, id) });
        let resolved = resolve(&[
            placed(3, entry("a", None)),
            placed(4, entry("b", Some("a"))),
            placed(5, entry("c", None)),
            placed(6, Entry::Cancel("c".into())),
            placed(7, entry("d", Some("old1"))),
            placed(8, Entry::Cancel("old2".into())),
            placed(9, Entry::Cancel("old2".into())),
            placed(10, entry("b", None)),
        ]);
        assert_eq!(resolved.marks.iter().map(|marked| (marked.line, marked.mark.id.as_str())).collect::<Vec<_>>(), vec![(4, "b"), (7, "d")]);
        assert_eq!(resolved.withdrawn, vec!["old1".to_string(), "old2".to_string()]);
    }

    #[test]
    fn a_new_id_is_six_hex_digits() {
        let id = new_id();
        assert_eq!(id.len(), 6);
        assert!(id.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()), "{id}");
    }

    #[test]
    fn the_instruction_points_to_reading_to_the_command_and_to_what_is_kept() {
        let text = instruction(&shell_command("C:\\Users\\A B\\Lore\\lore-cli.exe"));
        assert!(text.contains("lore-memory skill"));
        assert!(text.contains("`\"C:/Users/A B/Lore/lore-cli.exe\" mark`"));
        assert!(text.contains("the Lore section of your instructions"));
        for option in OPTIONS {
            assert!(!text.contains(option), "{option}");
        }
        assert_eq!(shell_command("/Applications/Lore.app/Contents/MacOS/lore-cli"), "/Applications/Lore.app/Contents/MacOS/lore-cli");
        assert!(!text.chars().any(|c| ('\u{AC00}'..='\u{D7A3}').contains(&c)));
    }
}
