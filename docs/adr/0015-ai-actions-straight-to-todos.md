# ADR 0015: Wisp AI's action items go straight to the to-do list

Status: accepted (December 2026). Replaces the "suggestions until confirmed"
rule of PRD FR-12 and AGENTS.md.

## Context

Wisp AI's action items waited on the meeting's summary as suggestions; each
had to be confirmed before it appeared in Actions. People found the extra
step slow and asked for the AI to add them itself: they would remove what
they don't want, or edit it, instead of approving every item.

## Decision

- `save_intelligence` adds every checked AI action item as a to-do
  (`confirmed = 1`). The checks are unchanged: each item cites transcript
  lines and is dropped if the transcript doesn't support it; owners and due
  dates nobody stated stay empty.
- Migration v16 turns items still waiting for review into to-dos.
- Removing an AI to-do records its title in `removed_actions` for that
  meeting. Making the summary again skips items similar to a to-do that
  exists or was removed, so edits and removals stick.
- Making the summary again no longer deletes anything from the to-do list.
- The same applies to summaries pasted back (manual handoff) and saved by an
  AI app over MCP: both go through the same checks first.

## Consequences

- One fewer step after every meeting; Actions shows AI items right away.
- A wrong item now lands on the list until the user removes it. The evidence
  link on each item shows what it came from.
- `confirmed` stays in the schema (old data, possible future use) but is
  always 1 for new items.
