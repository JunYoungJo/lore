//! The project folders of the memory folder and the repositories they belong to.
//!
//! A project's notes live in `projects/<project ID>/`, and the ID comes from the repository a
//! session works in: its `.lore.json`, or else its folder name. When that repository is deleted,
//! or renamed so that its ID changes, nothing in the notes says so. This PC remembers each
//! checkout a session worked in, so it can tell a folder whose repository is gone, and which
//! project a renamed repository has become. Moving and deleting a folder here is done by the
//! program, without a model: notes are moved as they are.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use rusqlite::{params, OptionalExtension};
use serde::Serialize;

use crate::error::{Error, Result};
use crate::notes;
use crate::project;
use crate::proposal::moved_note;
use crate::queue::Queue;
use crate::review;

pub(crate) const TABLE: &str = "
    CREATE TABLE IF NOT EXISTS repositories (
        project TEXT NOT NULL,
        root TEXT NOT NULL,
        origin TEXT NOT NULL DEFAULT '',
        seen_at INTEGER NOT NULL,
        PRIMARY KEY (project, root)
    );";

const MOVED: &str = "Move memory notes (";
const DELETED: &str = "Delete memory notes (";

/// A checkout of a project's repository that a session on this PC worked in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Checkout {
    pub root: String,
    /// The first commit of its history, which every checkout and later name of it shares.
    #[serde(skip)]
    pub origin: String,
    pub seen_at: i64,
    /// The folder is still there and its sessions still belong to this project.
    pub present: bool,
}

/// Where a project folder's repository is on this PC.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Standing {
    /// The checkouts a session worked in on this PC, newest first. Empty when no session of the
    /// project was read here, as for a project worked on only on another PC.
    pub checkouts: Vec<Checkout>,
    /// Every checkout seen here is gone, or its sessions belong to another project now.
    pub gone: bool,
    /// The project that a gone checkout's sessions belong to now, when that is known: the same
    /// folder under another ID, or a checkout on this PC that shares its history.
    pub renamed_to: Option<String>,
}

impl Queue {
    /// Remember that a session of `project` worked in the repository at `root`.
    pub fn saw_repository(&self, project: &str, root: &Path, origin: &str, now: i64) -> Result<()> {
        self.connection.execute(
            "INSERT INTO repositories (project, root, origin, seen_at) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(project, root) DO UPDATE SET origin = CASE WHEN ?3 = '' THEN repositories.origin ELSE ?3 END, seen_at = ?4",
            params![project, root.to_string_lossy(), origin, now],
        )?;
        Ok(())
    }

    /// The first commit remembered for a checkout, when one is. Finding it walks the history, so
    /// it is looked up once per checkout.
    pub fn known_origin(&self, project: &str, root: &Path) -> Result<Option<String>> {
        let found: Option<String> = self
            .connection
            .query_row("SELECT origin FROM repositories WHERE project = ?1 AND root = ?2", params![project, root.to_string_lossy()], |row| row.get(0))
            .optional()?;
        Ok(found.filter(|origin| !origin.is_empty()))
    }

    /// Every checkout remembered on this PC, by project, newest first.
    pub fn checkouts(&self) -> Result<BTreeMap<String, Vec<Checkout>>> {
        let mut statement = self.connection.prepare("SELECT project, root, origin, seen_at FROM repositories ORDER BY seen_at DESC, root")?;
        let rows = statement.query_map([], |row| Ok((row.get::<_, String>(0)?, Checkout { root: row.get(1)?, origin: row.get(2)?, seen_at: row.get(3)?, present: false })))?;
        let mut found: BTreeMap<String, Vec<Checkout>> = BTreeMap::new();
        for row in rows {
            let (project, checkout) = row?;
            found.entry(project).or_default().push(checkout);
        }
        Ok(found)
    }

    /// Forget the checkouts of `project` that are gone, so that its folder no longer asks for
    /// attention. A checkout that is still there is kept.
    pub fn forget_gone_checkouts(&self, project: &str) -> Result<usize> {
        let gone: Vec<String> = self.checkouts()?.remove(project).unwrap_or_default().into_iter().filter(|checkout| !is_present(project, &checkout.root)).map(|checkout| checkout.root).collect();
        for root in &gone {
            self.connection.execute("DELETE FROM repositories WHERE project = ?1 AND root = ?2", params![project, root])?;
        }
        Ok(gone.len())
    }

    /// The notes of `from` moved to `to`: what still waits to be decided or written follows them,
    /// so that approving it later writes into `to` and binds the note where it is now.
    pub fn move_project(&self, from: &str, to: &str, moved: &BTreeMap<String, String>) -> Result<()> {
        let transaction = self.connection.unchecked_transaction()?;
        let mut statement = transaction.prepare("SELECT id, relation FROM candidates WHERE project = ?1 AND state IN ('waiting', 'approved')")?;
        let rows: Vec<(i64, String)> = statement.query_map(params![from], |row| Ok((row.get(0)?, row.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
        drop(statement);
        for (id, relation) in rows {
            let mut relation: crate::candidate::Relation = serde_json::from_str(&relation).unwrap_or_default();
            if let Some(to_path) = moved.get(&relation.note) {
                relation.note = to_path.clone();
            }
            transaction.execute("UPDATE candidates SET project = ?2, relation = ?3 WHERE id = ?1", params![id, to, serde_json::to_string(&relation)?])?;
        }
        transaction.execute("UPDATE applies SET project = ?2 WHERE project = ?1 AND status IN ('pending', 'failed')", params![from, to])?;
        transaction.commit()?;
        Ok(())
    }
}

/// A checkout's folder is there, is still a repository of its own, and its sessions still belong
/// to `project`.
fn is_present(project: &str, root: &str) -> bool {
    let path = Path::new(root);
    path.is_dir() && project::resolve(path).is_some_and(|repository| repository.name == project && repository.root == path)
}

/// Where each project's repository is on this PC, for the projects whose sessions were read here.
pub fn standings(queue: &Queue) -> Result<BTreeMap<String, Standing>> {
    let mut all = queue.checkouts()?;
    for (project, checkouts) in all.iter_mut() {
        for checkout in checkouts.iter_mut() {
            checkout.present = is_present(project, &checkout.root);
        }
    }
    // Which project each history belongs to on this PC now, from the checkouts that are there.
    let mut living: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for (project, checkouts) in &all {
        for checkout in checkouts.iter().filter(|checkout| checkout.present && !checkout.origin.is_empty()) {
            living.entry(checkout.origin.as_str()).or_default().insert(project.as_str());
        }
    }
    let mut standings = BTreeMap::new();
    for (project, checkouts) in &all {
        let gone = !checkouts.is_empty() && checkouts.iter().all(|checkout| !checkout.present);
        let renamed_to = if gone {
            // The same folder may now be another project, through its `.lore.json`. A folder that
            // is gone is not looked up: the repository found above it would be another one.
            let same_folder = checkouts
                .iter()
                .filter(|checkout| Path::new(&checkout.root).is_dir())
                .find_map(|checkout| project::resolve(Path::new(&checkout.root)).filter(|repository| repository.root == Path::new(&checkout.root)).map(|repository| repository.name).filter(|name| name != project));
            same_folder.or_else(|| {
                let mut others: BTreeSet<&str> = checkouts.iter().filter(|checkout| !checkout.origin.is_empty()).filter_map(|checkout| living.get(checkout.origin.as_str())).flatten().copied().collect();
                others.remove(project.as_str());
                // Two living projects share the history: which one it became cannot be told.
                (others.len() == 1).then(|| others.into_iter().next().unwrap_or_default().to_string())
            })
        } else {
            None
        };
        standings.insert(project.clone(), Standing { checkouts: checkouts.clone(), gone, renamed_to });
    }
    Ok(standings)
}

fn check_name(name: &str) -> Result<()> {
    if name == crate::cleanup::COMMON {
        return Err(Error::permanent("common is the name of the shared notes, which every project reads; a project folder cannot be called that. To move a note into the shared notes, approve a share of it."));
    }
    if project::is_valid_name(name) && name.len() <= 100 {
        Ok(())
    } else {
        Err(Error::permanent(format!("\"{name}\" is not a project ID: use lowercase letters, digits, hyphens and underscores, starting with a letter or digit.")))
    }
}

fn project_notes(root: &Path, project: &str) -> Result<BTreeMap<String, String>> {
    notes::load_folder(root, &format!("projects/{project}"))
}

/// A path in `projects/<to>/` for a note named `file` that no note uses yet.
fn free_path(to: &str, file: &str, project: &str, taken: &BTreeSet<String>) -> String {
    let stem = file.strip_suffix(".md").unwrap_or(file);
    let candidates = std::iter::once(stem.to_string()).chain(std::iter::once(format!("{stem}-{project}"))).chain((2..).map(|n| format!("{stem}-{project}-{n}")));
    candidates.map(|stem| format!("projects/{to}/{stem}.md")).find(|path| !taken.iter().any(|known| known.eq_ignore_ascii_case(path))).unwrap_or_default()
}

/// Before a folder operation: notes written but not committed yet get their own commit, so that
/// the operation's commit holds only what it did. Returns the notes that wait for review.
fn prepare_commit(root: &Path) -> Result<BTreeSet<String>> {
    if !review::is_repository(root) {
        return Ok(BTreeSet::new());
    }
    if review::in_progress(root)? {
        return Err(Error::permanent("Finish the Git merge or rebase in the memory folder first."));
    }
    review::record_commit(root)?;
    Ok(review::working_changes(root)?.map(|changes| changes.notes.into_iter().map(|change| change.path).collect()).unwrap_or_default())
}

/// The notes a folder operation commits count as reviewed, since the user chose it, except those
/// in `waiting`: what a cleanup or an automatic approval changed in them has not been looked at.
fn commit(root: &Path, message: &str, touched: &[String], waiting: &BTreeSet<String>) -> Result<()> {
    if !review::is_repository(root) {
        return Ok(());
    }
    review::commit_all(root, message)?;
    // A note that was added after the last review and is now gone, or moved away, is no change
    // to review at all.
    let pending: BTreeSet<String> = review::working_changes(root)?.map(|changes| changes.notes.into_iter().map(|change| change.path).collect()).unwrap_or_default();
    let reviewed: Vec<String> = touched.iter().filter(|path| pending.contains(*path) && !waiting.contains(*path)).cloned().collect();
    if !reviewed.is_empty() {
        review::mark_reviewed(root, &reviewed)?;
    }
    Ok(())
}

/// Move every note of `projects/<from>/` into `projects/<to>/` as it is, with the project in its
/// front matter following it. A note whose file name `to` already uses gets the old project's name
/// added. Commits the move and returns where each note went.
pub fn rename(root: &Path, from: &str, to: &str) -> Result<BTreeMap<String, String>> {
    check_name(from)?;
    check_name(to)?;
    if from == to {
        return Err(Error::permanent("Choose a folder other than the one the notes are in."));
    }
    let leaving = project_notes(root, from)?;
    if leaving.is_empty() {
        return Err(Error::permanent(format!("projects/{from} holds no notes.")));
    }
    let waiting = prepare_commit(root)?;
    let mut taken: BTreeSet<String> = project_notes(root, to)?.into_keys().collect();
    let mut moved = BTreeMap::new();
    for (path, text) in &leaving {
        let file = path.rsplit('/').next().unwrap_or_default();
        let target = free_path(to, file, from, &taken);
        taken.insert(target.clone());
        crate::settings::atomic_write(&root.join(&target), moved_note(text, &target).as_bytes())?;
        moved.insert(path.clone(), target);
    }
    for path in leaving.keys() {
        std::fs::remove_file(root.join(path))?;
    }
    let _ = std::fs::remove_dir(root.join("projects").join(from));
    let log: Vec<String> = moved.iter().map(|(old, new)| format!("Moved {old} to {new}")).collect();
    let message = format!("{MOVED}{from} to {to}, {})\n\n{}\n", review::local_date(), log.join("\n"));
    let touched: Vec<String> = moved.keys().chain(moved.values()).cloned().collect();
    // A note that waited for review keeps waiting where it went; where it was is reviewed.
    let still_waiting: BTreeSet<String> = moved.iter().filter(|(old, _)| waiting.contains(*old)).map(|(_, new)| new.clone()).collect();
    commit(root, &message, &touched, &still_waiting)?;
    Ok(moved)
}

/// Delete every note of `projects/<project>/`. Files in it that are not notes stay. Commits the
/// deletion and returns the notes it removed; they come back with the commit's revert.
pub fn delete(root: &Path, project: &str) -> Result<Vec<String>> {
    check_name(project)?;
    let gone: Vec<String> = project_notes(root, project)?.into_keys().collect();
    if gone.is_empty() {
        return Err(Error::permanent(format!("projects/{project} holds no notes.")));
    }
    prepare_commit(root)?;
    for path in &gone {
        std::fs::remove_file(root.join(path))?;
    }
    let _ = std::fs::remove_dir(root.join("projects").join(project));
    let message = format!("{DELETED}{project}, {})\n\n{}\n", review::local_date(), gone.iter().map(|path| format!("Removed {path}: the user deleted the folder.")).collect::<Vec<_>>().join("\n"));
    // The user deleted them: their removal is not something to review.
    commit(root, &message, &gone, &BTreeSet::new())?;
    Ok(gone)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::process::Command;

    fn git(dir: &Path, args: &[&str]) {
        let status = Command::new("git").args(["-c", "user.name=t", "-c", "user.email=t@e", "-c", "commit.gpgsign=false"]).args(args).current_dir(dir).output().unwrap();
        assert!(status.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&status.stderr));
    }

    // The commits Lore makes read the repository's own config, so it carries an author: a CI
    // runner has no global one.
    fn repository(dir: &Path) {
        fs::create_dir_all(dir).unwrap();
        git(dir, &["init", "-q"]);
        git(dir, &["config", "user.name", "Lore Test"]);
        git(dir, &["config", "user.email", "lore@example.invalid"]);
        git(dir, &["config", "commit.gpgsign", "false"]);
        git(dir, &["config", "core.autocrlf", "false"]);
    }

    fn note(project: &str, title: &str) -> String {
        format!("---\nqmd:\n  metadata:\n    project: \"{project}\"\n    authority: \"user_decision\"\n---\n\n# {title}\n\nBody.\n\n## Sources\n- 2026-11-17, user: \"words\"\n")
    }

    #[test]
    fn a_folder_whose_checkouts_are_gone_says_so_and_names_the_project_its_history_became() {
        let dir = tempfile::tempdir().unwrap();
        let queue = Queue::open(&dir.path().join("state.sqlite")).unwrap();
        let (old, renamed, other) = (dir.path().join("old-name"), dir.path().join("new-name"), dir.path().join("other"));
        repository(&renamed);
        repository(&other);
        // A session ran in old-name, which was later renamed to new-name: same history.
        queue.saw_repository("old-name", &old, "c0ffee", 10).unwrap();
        queue.saw_repository("new-name", &renamed, "c0ffee", 20).unwrap();
        queue.saw_repository("other", &other, "beef", 30).unwrap();
        // A project whose checkout is gone with nothing that shares its history.
        queue.saw_repository("dropped", &dir.path().join("dropped"), "dead", 5).unwrap();
        let found = standings(&queue).unwrap();
        assert_eq!((found["old-name"].gone, found["old-name"].renamed_to.as_deref()), (true, Some("new-name")));
        assert_eq!((found["new-name"].gone, found["new-name"].checkouts[0].present), (false, true));
        assert!(!found["other"].gone);
        assert_eq!((found["dropped"].gone, found["dropped"].renamed_to.as_deref()), (true, None));
        // Keeping the notes forgets the checkout that is gone; one that is there stays.
        assert_eq!(queue.forget_gone_checkouts("dropped").unwrap(), 1);
        assert_eq!(queue.forget_gone_checkouts("other").unwrap(), 0);
        let found = standings(&queue).unwrap();
        assert!(!found.contains_key("dropped"));
        assert!(found.contains_key("other"));
    }

    #[test]
    fn a_checkout_that_is_gone_is_not_taken_for_the_repository_around_where_it_was() {
        let dir = tempfile::tempdir().unwrap();
        let queue = Queue::open(&dir.path().join("state.sqlite")).unwrap();
        let outer = dir.path().join("workspace");
        repository(&outer);
        queue.saw_repository("inner", &outer.join("inner"), "", 10).unwrap();
        let found = standings(&queue).unwrap();
        assert_eq!((found["inner"].gone, found["inner"].renamed_to.as_deref()), (true, None));
        // A folder that is there but is no repository of its own is not the checkout either.
        fs::create_dir_all(outer.join("inner")).unwrap();
        assert_eq!((standings(&queue).unwrap()["inner"].gone, standings(&queue).unwrap()["inner"].renamed_to.clone()), (true, None));
    }

    #[test]
    fn a_folder_that_gave_itself_another_id_is_renamed_to_it() {
        let dir = tempfile::tempdir().unwrap();
        let queue = Queue::open(&dir.path().join("state.sqlite")).unwrap();
        let checkout = dir.path().join("demo");
        repository(&checkout);
        queue.saw_repository("demo", &checkout, "", 10).unwrap();
        assert!(!standings(&queue).unwrap()["demo"].gone);
        fs::write(checkout.join(".lore.json"), "{\"project\":\"stable\"}").unwrap();
        let found = standings(&queue).unwrap();
        assert_eq!((found["demo"].gone, found["demo"].renamed_to.as_deref()), (true, Some("stable")));
    }

    #[test]
    fn renaming_a_folder_moves_its_notes_as_they_are_and_what_waits_follows_them() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("memory");
        for (path, text) in [("projects/old/alerts.md", note("old", "Alerts")), ("projects/old/style.md", note("old", "Style")), ("projects/new/style.md", note("new", "Style here"))] {
            fs::create_dir_all(root.join(path).parent().unwrap()).unwrap();
            fs::write(root.join(path), text).unwrap();
        }
        repository(&root);
        git(&root, &["add", "-A"]);
        git(&root, &["commit", "-q", "-m", "start"]);
        review::ensure_reviewed(&root).unwrap();
        let moved = rename(&root, "old", "new").unwrap();
        assert_eq!(moved, BTreeMap::from([("projects/old/alerts.md".to_string(), "projects/new/alerts.md".to_string()), ("projects/old/style.md".to_string(), "projects/new/style-old.md".to_string())]));
        assert!(!root.join("projects/old").exists());
        let alerts = fs::read_to_string(root.join("projects/new/alerts.md")).unwrap();
        assert_eq!(alerts, note("new", "Alerts"));
        assert_eq!(fs::read_to_string(root.join("projects/new/style.md")).unwrap(), note("new", "Style here"));
        // Committed, and counted as reviewed: the user chose it.
        assert!(review::working_changes(&root).unwrap().unwrap().notes.is_empty());
        let subject = review::history(&root).unwrap()[0].subject.clone();
        assert!(subject.starts_with("Move memory notes (old to new, "), "{subject}");
        assert!(rename(&root, "old", "new").unwrap_err().message.contains("holds no notes"));
        assert!(rename(&root, "new", "new").is_err());
        assert!(rename(&root, "new", "Bad Name").unwrap_err().message.contains("is not a project ID"));
        assert!(rename(&root, "new", "common").unwrap_err().message.contains("shared notes"));

        // A note added since the last review keeps waiting where it went; where it was is no change.
        fs::write(root.join("projects/new/fresh.md"), note("new", "Fresh")).unwrap();
        git(&root, &["add", "-A"]);
        git(&root, &["commit", "-q", "-m", "fresh"]);
        let moved_again = rename(&root, "new", "newer").unwrap();
        let waiting: Vec<String> = review::working_changes(&root).unwrap().unwrap().notes.into_iter().map(|change| change.path).collect();
        assert_eq!(waiting, vec![moved_again["projects/new/fresh.md"].clone()]);

        // What waits for the user follows the notes.
        let queue = Queue::open(&dir.path().join("state.sqlite")).unwrap();
        let job = queue.enqueue(crate::transcript::Provider::Claude, &dir.path().join("job.jsonl"), true, 1).unwrap();
        let origin = crate::candidate::Origin { job_id: &job, session_id: "s", provider: crate::transcript::Provider::Claude, project: "old" };
        let relation = crate::candidate::Relation::to(crate::candidate::RelationKind::Differs, "projects/old/style.md", "Style", vec!["Body.".into()], "d".into());
        let found = crate::candidate::Found { kind: crate::candidate::Kind::Rule, text: "Short.".into(), mark: "m".into(), scope: crate::candidate::Scope::Project, evidence: Vec::new(), relation };
        queue.store_candidates(&origin, 3, "h", 1, &[found], &[], 2).unwrap();
        queue.move_project("old", "new", &moved).unwrap();
        let waiting = queue.waiting_candidates().unwrap();
        assert_eq!((waiting[0].project.as_str(), waiting[0].relation.note.as_str()), ("new", "projects/new/style-old.md"));
    }

    #[test]
    fn deleting_a_folder_removes_its_notes_in_one_commit() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("memory");
        fs::create_dir_all(root.join("projects/gone")).unwrap();
        fs::write(root.join("projects/gone/a.md"), note("gone", "A")).unwrap();
        fs::write(root.join("projects/gone/notes.txt"), "not a note").unwrap();
        repository(&root);
        git(&root, &["add", "-A"]);
        git(&root, &["commit", "-q", "-m", "start"]);
        assert_eq!(delete(&root, "gone").unwrap(), vec!["projects/gone/a.md".to_string()]);
        assert!(!root.join("projects/gone/a.md").exists());
        assert!(root.join("projects/gone/notes.txt").exists());
        assert!(review::history(&root).unwrap()[0].subject.starts_with("Delete memory notes (gone, "));
        assert!(delete(&root, "gone").unwrap_err().message.contains("holds no notes"));
    }
}
