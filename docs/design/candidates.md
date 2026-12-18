# Recording through candidates

Lore does not write memory notes on its own judgment. The session marks what is to be
remembered while it works, the user decides, and only what the user approved reaches the notes.

## Why

A model that reads a conversation afterwards can copy what the user said, but it cannot know
which of it will matter later, how far an instruction applies, or whether it is already in the
code. Those judgments differ per user and per project, so no fixed prompt gets them right for
everyone. The user can answer them at a glance for a session they just finished. The app
therefore asks the user the question they can answer ("keep this?") and never asks the one
they cannot ("is this edit to a long note correct?").

What is offered comes from the agent of the session itself, at the moment it happens. That
agent has the whole conversation in view: who proposed what, what the user approved, and what
a short "yes" refers to. A model that reads the conversation later sees only part of a long
session and mixes up who said what: notes written that way presented the agent's findings and
the agent's reasons as the user's. Lore therefore looks for nothing in the conversation
afterwards. What the session does not mark is not offered, so the instruction asks the session
to mark what Lore keeps when it learns it.

## What is kept

Lore keeps only what later, different work will need again and cannot learn by reading the
code and docs. There are three kinds:

- `fact`: how a tool, platform, machine, server, external system or the domain actually
  behaves, including a cause found the hard way and what to check first.
- `practice`: how the user wants the agent to work with them and on their machine: when to
  ask, how to report, what to clean up, delete or run.
- `rule`: what all work (code, screens, docs, commits, PRs, releases) must follow, not one
  feature only.

Not kept, even when the user decided it: how one feature or screen is built (its behavior,
name, layout, its own constraints, plans to remove it); what the product is; the progress, next
steps and open questions of the work; what the code shows.

The kinds are defined by what a statement says, not by what happened in the session. Earlier
kinds named events (the user decided, the user corrected, the agent verified) and asked the
agent to predict what a later session would get wrong. Sessions then marked most of what was
decided, including how a single feature is built, which the code shows once the work is done.

Each piece of guidance is said in one place, because what is said twice drifts apart and what is
sent with every prompt costs every request:

- What is kept is said only in the guidance section Lore writes into `CLAUDE.md` and
  `AGENTS.md`, which every session reads at its start.
- The text the prompt hook adds to every prompt only says that memory is on and points to that
  section.
- The lore-memory skill says how to search and read notes and how to write a mark, with one
  example, and how to name a note the mark changes or ends.
- `lore-cli mark --help` gives the syntax, one line per kind, what `--by` and `--said` mean, and
  that another agent's messages are not the user's.
- A refused mark names the one thing that is missing.

## The flow

1. **Mark.** While a session runs, the session marks what Lore keeps with
   `lore-cli mark <fact|practice|rule> "<sentences>" --by <user|agent> [--said "<the user's words>"]... [--common]`.
   Where each part of this is said is listed under [What is kept](#what-is-kept):
   - A `UserPromptSubmit` hook adds one sentence to each prompt: memory is on, earlier notes
     are found with the lore-memory skill, and `lore-cli mark` keeps only what the Lore section
     of the agent's instructions lists.
   - The lore-memory skill and `lore-cli mark --help` name `lore-cli` by the path the hooks run.
   - A refused mark exits with status 2 and says what was given, what is accepted and what to
     change. When the mark should not be made at all (a mark of the user with no words of the
     user), it says so instead of how to make it pass.
   - `--by user`: the user said it in this session. `--by agent`: the agent found or proposed
     it; when the user approved it, the approval goes into `--said`.
   - A mark `--by user` needs `--said`, whatever its kind: the command refuses one without it.
   - `--common`: it applies to every project, not only this one.
   - `--updates <note>` / `--retires <note>` with `--quote "<the note's words>"`: the session read
     a note (with qmd) and knows that the mark changes what it says, or that what it says no
     longer applies. One note per mark.
   - `lore-cli mark <remove|share> "<why>" --from <note> [--quote "<passage>"]...` marks a change to
     the notes that carries no statement: a note or passages to take out, or to move into the
     shared notes. How these are prepared and written is in [Changing and moving notes](note-changes.md).
   - The command writes nothing. It prints one line,
     `LORE-MARK {"mark":{"id":…,"kind":…,"text":…,"by":…,"said":[…],"scope":…}}`, which lands
     in the session file as a tool result. The id lets the session take the mark back later:
     `--replaces <id>` on a new mark puts the new version in its place, and
     `lore-cli mark cancel <id>` prints `LORE-MARK {"cancel":…}` to withdraw it.
   - The hook runs on every prompt, so it reads no settings and opens no database: it parses
     the event and prints its sentence.
2. **Prepare.** `SessionEnd` and `PreCompact` put the session in the queue. A step reads the
   whole session file from where the last step stopped and takes the marks printed in it.
   - The program applies, in the order they were printed, what the marks replace and withdraw.
     What they name that the step does not hold was marked in an earlier step: it is withdrawn
     from the list while it waits, and stays as it is once the user decided it.
   - The program looks up every `--said` quotation in the turns of the user before the mark. One
     shorter than ten characters must be the whole turn, so that a few letters lifted from a long
     turn do not pass for evidence. A quotation it cannot find is not kept: it is not shown as the
     user's. A mark of the agent carries its own sentence as the agent's words.
   - A mark that names a note is related to it by the program alone (`differs` for `--updates`,
     `obsolete` for `--retires`), when the note is one of `common/` or the project's notes and
     every quoted passage is in it word for word. The agent read the note and knows the
     conversation, so its choice is not asked of a model again; the user sees the note and the
     passages before approving. A note that is not there, or lacks the words, is not used, and
     the mark is offered as new content.
   - No model is called. Every mark becomes a candidate that waits; one that names no note is
     new content (`new`), whatever the notes say about it. Comparing marks with the notes before
     the user sees them would only hide a few that a note already states, and it would be done
     again when they are written, where it decides what changes. So it is done there once (see
     Apply). A session that works for another agent (every input of the step is an agent's
     message) is passed over with its marks.
3. **Review.** The Candidates window lists what waits, grouped by session. The user goes
   through it one candidate at a time: rewords the sentence if needed, chooses project or all
   projects for new content, and decides approve, discard or later. Each decision moves on to
   the next undecided candidate, and keys do the same as the buttons. The window shows the
   user's own words as evidence; a candidate the agent found carries none, and the window says
   so instead of repeating the sentence. It says first what approving does: adds to the notes, edits
   a note or deletes a note, with the note's title and the quoted passages for the last two.
   It never shows a diff of a note.
   Decisions stay in the window until the user applies them, and each can be changed until
   then; applying sends the approvals and the discards at once, and what is later or undecided
   keeps waiting. A candidate starts undecided. Approving or discarding the undecided ones
   together takes every undecided candidate in the list at that moment. A discarded
   candidate does not come back. The window carries no sentences that explain how it works.
4. **Apply.** Approved candidates of one project form an apply batch. One model call gets the
   approved sentences, whose each is, and the note each named; not the conversation. It reads
   and searches the notes of `common/` and the project's folder itself, and returns new notes,
   targeted edits of existing notes, removals, `followups` and `stated`. Approved removals and
   shares are the program's work, except shared passages, which the model places in a shared note
   first (see [Changing and moving notes](note-changes.md)); no model is called for a batch of
   only those.
   - The user approved a sentence together with the note it named. That note may be edited or
     removed as the sentence requires. Any other note may only be added to (`append`,
     `add_section`), with its title kept.
   - A note that no approved candidate named, whose words an approved sentence changes or ends,
     goes into `followups` with the passages it changes (`updates`) or ends (`retires`). It is not
     touched. When the batch is written, each followup becomes a new waiting candidate: the same
     sentence, kind, scope and quotations, of the same session and mark, bound to that note
     (`differs` or `obsolete`, with the passages and the note's digest). The user decides it like
     any other; approving it edits or removes that note in a later batch. Until then the new
     sentence and the note that says otherwise are both in the folder. A sentence whose only
     place is that note waits as a whole.
   - A note that already states an approved sentence goes into `stated`, with the passages, and
     nothing is written for that sentence. A note under `common/` states it for the project too.
   The program accepts the answer only if
   - every change, removal, followup and entry of `stated` names the approved candidates it rests
     on, and every approved candidate is in at least one of them,
   - a statement goes only into notes of the folder its scope names: one about this project
     never enters a `common/` note, where every other project would read it, and one for all
     projects never ends up only in the project's folder; the same holds for a followup,
   - a candidate that named a note changed or removed that note,
   - a removal names a note that an approved `obsolete` candidate showed the user, and the note
     still reads as it did then (its digest is kept with the candidate). A note that was added
     to since is edited instead: the user has not seen what was added,
   - an edit targets an existing note of those folders with the same edit operations and checks
     as a cleanup (`replace` text occurs once, and so on), and a note that no candidate in its
     basis named gets only `append` and `add_section` and keeps its title,
   - every passage of a followup or of `stated` is in its note word for word, and a note is in at
     most one of the changes, the removals and the followups,
   - paths stay in `common/` and `projects/<project>/`.
   The result lists each note with what became of it: created, edited, removed, `proposed` (a
   followup waits for the user) or `unchanged` (it already said the sentence).
   The model is told whose each statement is: `said_by` `user`, or `said_by` `agent` with
   `user_approved`, which says whether the user approved or confirmed it in the session. A
   candidate that carries the agent's words is the agent's, even when the user's approval is
   quoted with it, so that a note never presents the agent's proposal or reasons as the user's.
   The notes are written, committed and indexed, and the result (which candidate went into
   which note) is stored for the window. A note changed by a manual approval counts as
   reviewed, unless it already waited for review: what a cleanup or an automatic approval
   changed in it has not been looked at, so it keeps waiting.
5. **Unreviewed candidates wait.** With "Approve automatically" on, a candidate that waited the
   set number of days is approved as it stands. The days count from the later of two times:
   when the candidate entered the list, and when automatic approval was turned on. Turning the
   setting on therefore approves nothing at once, and a candidate that was put back in the list
   after a failed write gets its full time again.

The user is told of candidates when a session has ended and all of it is read: one
notification that counts every candidate of the session that still waits, whichever step found
it. A compaction offers candidates without a notification, since the session goes on.

## Interruptions and failures

A session job is only read. Its states are pending, done, failed and skipped; it never holds a
half-written note. A hook that arrives while a step of the same session is being read is
counted, and the step leaves the job open when it finishes, so what was added to the session
file in the meantime is read by a further step.

Writing is the work of an apply batch, which goes through these states:

| State | Meaning | On failure |
|---|---|---|
| `pending` | Approved, no plan yet | Retried; gives up as `failed` |
| `applying` | The plan is stored and its notes are being written | Finished from the stored plan; when it gives up, what it wrote is taken back first |
| `index_pending` | Every note is written; candidates are `applied` and the result is shown | Only the commit and the index are left. Retried without end, never `failed` |
| `done` | Committed and indexed | |
| `failed` | Gave up | |

Two rules keep a batch from being written twice. A `failed` batch has left nothing in the
notes, so "Try again" plans from clean notes and "Put back in the list" returns the candidates
as they were. And a batch whose notes are written cannot fail any more, so nothing offers to
write it again. While a batch is `applying`, neither a sync nor a cleanup runs: both would
commit or rewrite notes that are half written. A plan checks only the notes it touches before
it writes, so a note that a sync brought in elsewhere does not invalidate it.

## What is stored where

- Candidates, apply batches and their results live in the app's database on this PC. They are
  never synced: a candidate is approved on the PC whose session produced it.
- A candidate the user has dealt with, and a written (`done`) batch, are kept for 30 days and
  then deleted; the window's Written tab lists the batches in that time, and its Clear deletes
  the written ones at once. A batch that is `pending`, `applying`, `index_pending` or `failed`
  is never deleted this way, since it still needs the program or the user. The notes and their
  commits are the lasting record of what was written.
- Only notes are in the memory folder, and only the memory folder is synced.
- A note's `Sources` section, which the program owns, gets one line per quotation of the
  candidates it was built from: `- 2026-11-17, user: "…"` or `- 2026-11-17, agent: "…"`; for a
  mark of the agent, the agent's line is its sentence as the session marked it. The evidence is
  in the note itself. No copy of a conversation is written into the memory folder.
- New notes carry the project in their front matter. `authority` is computed from the
  candidates, not chosen by the model: `user_decision` for the user's own statements,
  `assistant_report` for findings of the agent the user did not confirm, `mixed_evidence` for
  proposals of the agent the user approved and for a mix.
- The candidates table keeps the column `source` of the version that also found candidates
  without a mark; it now holds the mark's id, so that a later step can withdraw what it became.
- There is no code for data of an earlier version: no schema migration, no conversion of older
  notes. The app starts from an empty memory folder and a new database. A mark of an earlier
  kind (`decision`, `correction`, `lesson`) is not read, and the command refuses one.
- A note has no kind. A note on one topic gathers statements of more than one kind over time, so
  a kind chosen when it was created would mislabel it, and nothing reads it.

## Modules

| Module | Role |
|---|---|
| `mark` | The mark command's arguments and line, reading marks out of session files, replacements and withdrawals, the hook's instruction |
| `transcript` | Turns and marks of a session file |
| `session` | One step of a queued job: project, the marks since the last step, where it ends |
| `candidate` | Candidate, evidence, relation; their storage in the app database |
| `prepare` | What the marks of a step become: the user's words a mark quotes, and the note a mark names. No model |
| `integrate` | apply: request, schema, checks, the notes to write and the note changes that wait for the user |
| `worker` | One step: an apply batch if one is pending, else a queued session |
| `proposal` | Note text: front matter, sections, edit operations, source list, passages taken out (shared with cleanup) |
| `folders` | The checkouts each project's sessions worked in on this PC, folders whose repository is gone, moving and deleting a project folder |


## Limits that remain

- What the session does not mark is not offered. How much is offered depends on how well the
  agent of the session follows the instruction it gets with every prompt.
- A session is read from where the last step stopped, to the end of the file. No turn of it is
  sent to a model, so a long session needs no further steps.
- A model call returns JSON and changes nothing; the program writes the notes.

## What the model is given

- **No conversation is given.** Apply gets the approved candidates, each with whose it is. Deciding what a turn meant and who meant it is left to the agent of the
  session, which saw the whole conversation. A model given a long conversation afterwards,
  in a file or in its prompt, sees part of it or mixes up who said what.
- **The notes are read by the model.** Apply names the memory folder, the folders
  the project may change, and the qmd collections of those folders; the model searches and
  reads the notes it needs. No search by the program decides which notes the model sees. Both
  CLIs get one MCP server, the qmd server over this PC's index of the memory folder, defined as
  setup registers it for the CLIs (`lore_qmd`). qmd finds notes by meaning; the file tools find
  exact terms and read the notes. Claude runs with only its read and search tools
  (`--tools Read,Grep,Glob`), the qmd tools allowed, and the memory folder added
  (`--add-dir`); reading outside it is refused. Codex runs in its read-only sandbox from the
  memory folder (`-C`); it can read elsewhere but cannot write. What each run read and searched
  is kept in `events.jsonl` next to its prompt and answer.
- **The CLI runs with the user's setup, less what acts on its own.** Every model call (Apply,
  cleanup and sync comparisons) reads the user's own configuration: login, model
  provider, the Codex `config.toml` with its sandbox and shell environment, and the user's
  global instructions (`CLAUDE.md`, `AGENTS.md`). What would act on its own, or adds tools and
  instructions meant for interactive work, is turned off, the same on every PC:
  - Claude: `--disable-slash-commands` (skills and commands), `disableAllHooks`,
    `--strict-mcp-config` with only the qmd server, `--no-session-persistence`.
  - Codex: hooks, `notify`, plugins, apps, bundled skills and the skill list, sub-agents,
    memories, computer and browser use, image generation, goals and web search, the AGENTS.md
    of the working folder, and every MCP server of the user's `config.toml` (each by name;
    `mcp_servers={}` does not clear them); `--ephemeral`.
  A run therefore needs nothing Lore copies from the user's setup, such as a Windows sandbox
  value, and works the way the user's CLI works on that PC. The recording process also gets
  `LORE_RECORDER=1`, so that Lore's own hook would ignore it.
- A cleanup reads the notes the same way (see `cleanup.md`). Sync comparisons still get their
  notes in the prompt and have no tools: what they compare exists only in Git.

## Beside this flow

Sync, cleanup and the search index work on the notes and do not know candidates. The Review
window lists the changes the user did not decide one by one: automatic approvals and cleanups.
Notes received from another PC were decided there and do not wait for review here. A sync
comparison of notes that two PCs both changed reads the notes alone; what was said, by whom
and when is in their Sources lines.
