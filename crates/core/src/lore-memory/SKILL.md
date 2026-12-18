---
name: lore-memory
description: Search and record what Lore keeps for this user's projects (facts about tools and systems, how the user wants you to work, and rules all work must follow). Use before starting work in a project, when a question may have been settled in an earlier session, when resuming earlier work, when you learn something Lore keeps, and when the user asks you to remember something. Not for git history, CLAUDE.md or AGENTS.md, or the agent's built-in memory.
---

## Read before work

1. Find the project ID: `{cli} project` prints it.
   Its notes are the qmd collection `project-<ID>`; notes for every project are in `common`.
2. Search both collections with qmd, setting `collections` on every query: exact words for
   names and identifiers, a semantic query for the task's topic.
3. Read the notes you rely on with `get` or `multi_get`; a snippet is not enough to rely on.
   A note's Sources section lists who said what and when: `user` lines are the user's words,
   `agent` lines are what an agent found or proposed.

Reuse what you already read for this task. A search that finds nothing does not show that
nothing applies.

## Record while working

Mark what the Lore section of your instructions lists when you learn it, then carry on. Write
one to three sentences a later session understands without this conversation: what holds, the
reason if one was given, and where it applies. The user reviews every mark, so a mark the user
would discard costs their time.

    {cli} mark rule "This app must run on both Windows and macOS, so a change must not depend on a command, path or tool that only one of them has." --by user --said "It has to work on both Windows and Mac"

When the mark changes a note you read, add `--updates <note path> --quote "<the note's words>"`,
or `--retires` when the note no longer applies. All options: `{cli} mark --help`.

To take a note, or passages of it, out of the notes, or to move a project note, or passages of
it, into the notes every project reads, mark the change itself; the sentence says why. Copy each
passage from the note file as it reads; leave out `--quote` for the whole note.

    {cli} mark remove "The proxy, not the firewall, blocked the build; the code shows it." --from project-demo/build.md --quote "The firewall blocks it." --by agent
    {cli} mark share "Answering with the status first holds in every project." --from project-demo/reporting.md --by user --said "apply this to all projects"
