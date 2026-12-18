# Changing and moving notes

Two gaps are closed here. A session could mark only statements to remember, so the notes could
not be told that a passage is wrong with nothing to replace it, that a note is not something Lore
keeps, or that a project note holds in every project. And a project's notes are found through
the repository the session works in, so a repository that was deleted or renamed left its notes
where no session finds them, with nothing in the app that noticed or could move them.

## Why

The guidance tells a session not to edit notes and to mark a change instead. A change that a mark
cannot express therefore had no way in: the agent left it, or the user edited the file by hand,
and the edit reached the notes without approval and without sources. The user asked that an agent
be able to judge and mark, at least, the removal of wrong passages, the removal of a whole note,
and moving a project note or part of it to the shared notes, with the user deciding as for any
other candidate. The user also asked that the app manage notes whose project folder no longer
matches a repository, even where an agent cannot.

## Marks that change the notes

Two kinds join `fact`, `practice` and `rule`. They are not statements: their sentence says why,
and nothing of it is written into a note.

    lore-cli mark remove "<why>" --from <note> [--quote "<passage>"]... --by <user|agent> [--said "<words>"]...
    lore-cli mark share  "<why>" --from <note> [--quote "<passage>"]... --by <user|agent> [--said "<words>"]...

- `remove` takes a note, or the quoted passages, out of the notes: it is wrong and nothing
  replaces it, or it is not something Lore keeps. A wrong passage that has a correct statement
  in its place is still marked with `--updates`.
- `share` moves a project note, or the quoted passages, into `common/`, with the Sources lines
  they rest on. A note of `common/` cannot be shared.
- `--from` names the note, as `--updates` and `--retires` do for a statement. Without `--quote`
  the whole note is meant. Each passage must be in the note's body (below the title, above the
  Sources) exactly once, since only there can it be taken out and only then is it clear which
  occurrence is meant. Two passages that share words are refused, since taking out one would
  leave part of the other.
- `--said` works as for a statement. `--common`, `--updates` and `--retires` are refused with
  these kinds, and `--from` is refused with a statement.

The command still writes nothing. Before it prints the line, it checks the note and the passages
against this PC's memory folder and refuses with the reason (exit status 2), so the session can
fix the mark at once. The command's own folder stands in for the session's project; a note of
another project's folder is therefore not checked, since the shell may have moved. When it cannot
read the settings, the repository or the notes, as in a sandbox, it prints the mark unchecked.

### Prepare

The program relates the mark to its note alone, as for `--updates` and `--retires`: relation
`named`, with the passages and the note's digest. A share gets scope `common`, a removal the
scope of its note's folder. A removal or share whose note is not in `common/` or the project's
folder, or whose passages are not in it once, is not offered: it has nothing to act on, unlike a
statement, which is then offered as new content. The step's activity entry says how many marks
were left out this way.

### Review

The Candidates window shows the kind as `Remove` or `Share`, the sentence under "Why", and in
"What approving does": "Deletes this note", "Removes from a note", "Moves a note to all projects"
or "Moves passages to all projects", with the note and the passages. There is no scope to choose.

### Apply

The program does what it can do exactly; the model does only what needs writing.

| Candidate | Who | What happens |
|---|---|---|
| `remove`, whole note | program | The note is deleted. |
| `remove`, passages | program | Each passage is taken out word for word. Only where it was is tidied: the line it leaves empty or with a bare list marker goes, the two blank lines that then meet become one, and the `## ` section it leaves without content goes with its heading. The rest of the note stays as written. A note left with no text is deleted. The front matter, title and Sources stay. |
| `share`, whole note | program | The note moves to `common/<same name>.md` as it is, with `project: "common"` in its front matter and its Sources. A name that is taken gets `-<project>` added. |
| `share`, passages | model, then program | The model puts the passages into a shared note, as a statement of scope `common`, and names the project note in `sources_from` with the Sources lines they rest on. The program then takes the passages out of the project note. |

- A whole note is removed or moved only while it reads as the user was shown it. The digest
  kept with the candidate covers the title and the body, not the front matter or the Sources,
  so a note moved to another folder still reads the same. One that changed since is left as it
  is, and the candidate waits again, bound to the note as it reads now, the way a followup does.
- Passages are taken out before any whole note is removed or moved, whatever order the user
  approved them in, so a wrong passage never travels into the shared notes. A note that changed
  in the batch this way, or that an approved statement in the same batch changes or ends, is not
  removed or moved whole: that candidate waits again.
- The model is told which notes leave the batch whole (`leaving`) and may not change, remove,
  list or quote them. A note an approved statement names is never among them.
- A change whose basis has a share must name that share's note in `sources_from`, and only that
  note; the lines must be in its Sources. A share must end in a change or an entry of `stated`
  under `common/`, because the program takes the passages out of the project note afterwards.
- The authority of a shared passage is that of the note it came from, not of whoever shared it.
- A passage that is gone by the time the batch is written is passed over; one that occurs more
  than once fails the batch, which can be tried again.
- A moved note is listed in the result as `moved`, with where it was.

## Project folders and their repositories

### What this PC remembers

When a session is read, the app stores in its database (table `repositories`) the project, the
root of the repository the session worked in, the first commit of the repository's history and
when. Nothing goes into the memory folder. A checkout is "here" while its folder exists and
still resolves to the same project ID.

A project folder is **without its repository** when every checkout remembered for it is gone. If
one of those folders now resolves to another project ID (a `.lore.json` added or changed), or if
exactly one other project has a checkout here that shares the first commit, that project is what
the repository became (`renamed_to`). Two living projects with the same history cannot be told
apart, so none is named then.

### What the user sees

- **Needs attention** in the tray window: "1 notes folder without its repository", saying what it
  became when that is known. **Open** opens the cleanup window.
- The cleanup window marks such a folder "No repository" and shows, above its cleanup state, the
  checkouts of this PC and what can be done. For every project folder the same section is at the
  bottom, without the question.
  - **Move notes to `<renamed_to>`**, when known.
  - **Move to another folder…**: the notes move as they are into the folder of the project ID the
    user types, existing or not.
  - **Delete notes…**, after a confirmation.
  - **Keep notes**: the checkouts that are gone are forgotten, so the folder no longer asks. A
    session in a checkout of it later records the checkout again.

### Moving and deleting a folder

Both are done by the program, without a model, under the same gate as recording, cleanup and sync,
and refused while a batch is half written or a cleanup waits or runs.

- **Move**: every note of `projects/<from>/` is written to `projects/<to>/` as it is, with the
  project in its front matter following it; a file name that `to` already uses gets `-<from>`
  added. `common` is refused as a project ID here: it is the shared folder's name, and a share
  is how a note gets there. Notes written but not committed yet are committed first, then the move is one commit,
  `Move memory notes (<from> to <to>, <date>)`, whose body lists each note's old and new path.
  Waiting and approved candidates of `from`, and pending or failed batches, follow to `to`, and a
  candidate bound to a moved note is bound to its new path. The checkouts of `from` that are gone
  are forgotten.
- **Delete**: every note of `projects/<project>/` is removed in one commit,
  `Delete memory notes (<project>, <date>)`. Files there that are not notes stay. Reverting the
  commit brings the notes back. Candidates of the project stay as they are.
- The user chose either, so the notes count as reviewed, except a moved note that waited for
  review: it keeps waiting at its new path.
- The search index drops the collection of a folder that is gone and registers the new one. The
  same happens on every PC at its next index refresh, so a sync spreads both.
- Each is listed in the recent activity ("Notes moved", "Notes deleted").

`lore-cli folders` lists the folders with their repository on this PC; `lore-cli folders move
<from> <to>` and `lore-cli folders delete <folder>` do the same with the tray app closed.

## Calls made by the designer

- `remove` and `share` are kinds of mark, not options of a statement, because they carry no
  statement: what a statement mark writes, `remove` never writes, and the window shows "Why"
  instead of "Sentence to remember". `--from` names their note so that `--updates` and `--retires`
  keep meaning "this statement changes or ends that note".
- Whole notes and removed passages are handled by the program, not the model, so that what the
  user approved (these passages, this note) is exactly what changes. Only shared passages need the
  model, because where they belong among the shared notes and how they read there is writing.
- A whole note that changed since it was shown is offered again rather than removed or moved,
  because the user has not seen what was added to it.
- A removal or share without its note is left out and counted in the activity, not offered as
  new content: it has nothing to add. The mark command's own check catches most of these while the
  session can still fix them.
- Repositories are remembered per PC, in the database, not in the memory folder: which checkouts
  a PC has is that PC's business, and the memory folder holds only notes.
- Moving a folder is offered rather than writing `.lore.json` into the user's repository. A
  `.lore.json` that keeps the old ID is still the way to make every PC agree when checkout names
  differ (see `docs/multiplatform.md`).
- The folder actions live in the cleanup window, which already lists every folder and can merge
  one into another with the model. Moving here keeps notes as they are; merging rewrites them.
- Automatic approval approves a removal or a share that waited the set number of days, as it
  approves a `--retires` that deletes a note. Turning it on is the user's choice to let what
  waits be applied; the notes it changed then wait in the review window, and the commit can be
  reverted.
- The first commit of a checkout is looked up once (`git rev-list --max-parents=0 HEAD` walks the
  history) and kept with the checkout.

## Limits that remain

- An agent cannot mark moving a note to another project, splitting a note, or moving passages
  from one project note to another. Moving a whole folder is possible in the app; the rest is
  still done by a cleanup or by hand.
- A renamed repository is recognised only on a PC where a session ran both before and after the
  rename. Another PC sees only that its own checkouts are there or gone.
- A passage of a shared note keeps its Sources lines; the lines it leaves behind in the project
  note stay there too, since other passages of the note may rest on them.
- Candidates follow a moved folder only on the PC that moved it. On another PC, candidates that
  name a note of the old folder no longer find it once the move arrives with a sync: a statement
  is then written as new content, and a removal or share of that note changes nothing.
- A passage is found in the text as written. One inside a code block is taken out like any other,
  and a `## ` line inside a code block counts as a heading when the section around the removal is
  looked at.
