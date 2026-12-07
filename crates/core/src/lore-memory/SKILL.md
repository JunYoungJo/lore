---
name: lore-memory
description: Search and record this user's project decisions, corrections and lessons in Lore. Use before starting work in a project, when a question may have been settled in an earlier session, when resuming earlier work, and when the user decides something, corrects how you work, or asks you to remember something. Not for git history, CLAUDE.md or AGENTS.md, or the agent's built-in memory.
---

## Read before work

1. Find the project ID: `{cli} project` prints it.
   Its notes are the qmd collection `project-<ID>`; notes for every project are in `common`.
2. Search both collections with qmd, setting `collections` on every query: exact words for
   names and identifiers, a semantic query for decisions and lessons.
3. Read the notes you rely on with `get` or `multi_get`; a snippet does not establish a decision.
   A note's Sources section lists who said what and when: `user` lines are decisions,
   `agent` lines are proposals or reports.

Reuse what you already read for this task. A search that finds nothing does not show that
nothing was decided.

## Record while working

Mark when it happens, then carry on.

| What happened | Mark |
|---|---|
| The user decided something | `decision --by user --said "<their words>"` |
| You proposed it and the user approved | `decision --by agent --said "<the approval>"` |
| The user corrected how you work | `correction --by user --said "<their words>"` |
| You verified something a later session would get wrong, and the code, docs and notes do not say it | `lesson --by agent` |

Not marks: progress, plans, open questions, session summaries, what the code or docs already
say, and messages from another agent. An orchestrator's instruction is not the user's decision.

Write one to three sentences a later session understands without this conversation: what holds,
the reason if one was given, and where it applies. The user reviews every mark, so a mark the
user would discard costs their time.

    {cli} mark decision "Finished jobs raise no desktop alert; the user wants the tray quiet." --by user --said "완료 알림은 끄자"

When the mark changes a note you read, add `--updates <note path> --quote "<the note's words>"`,
or `--retires` when the note no longer applies. All options: `{cli} mark --help`.

## Gotchas

- `--said` is copied exactly from one message the user typed. Under 10 characters it must be the
  whole message. Words not found in the user's messages are not shown as the user's.
- A correction comes only from the user. If the user did not say it, it is not a correction.
- One mark names one note; mark another note's change separately.
- Do not edit note files.
