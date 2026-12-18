# ADR 0006: Search, search by meaning and Ask AI

- Status: accepted (v0.6.0, M5 "Knowledge", first part)
- Date: 2026-12-18

## Context

M5 starts with FR-15 (keyword P0, semantic and hybrid P1) and FR-16 (Ask AI,
P1). The PRD's acceptance criteria: "Use SQLite FTS5, sqlite-vec and local
BGE/Qwen embeddings; no separate vector server", and "Acknowledge missing
evidence rather than fabricate answers." Everything stays on the computer and
licenses must be permissive.

## Decisions

### Keyword search: one FTS5 table, trigram tokenizer, kept by triggers

`search_fts` (migration 7) indexes meeting titles, transcript lines together
with their translation, notes, summaries (summary, topics, blockers, open
questions, follow-ups), decisions, action items (title and owner) and
translated summary texts. Triggers on the source tables keep it current, and
deleting a meeting deletes its rows. The rowid is `source rowid × 8 + kind`, so
each trigger updates one row without a scan.

The `trigram` tokenizer matches any substring of 3+ characters. That works
the same for Tamil, Hindi, CJK and English with no per-language word
splitter, and it finds parts of words. Words of 1–2 characters fall back to
`LIKE`. Every word must match; quotes keep a phrase together. Only the newest
summary of a meeting is returned. Snippets and highlight ranges are computed
in Rust, in UTF-16 offsets for the UI.

### Search by meaning: Qwen3-Embedding-0.6B, sqlite-vec, 512 dimensions

- **Model.** Qwen3-Embedding-0.6B Q8_0 GGUF, Apache-2.0, 639 MB, pinned
  revision and sha256, shown as "Wisp Search · Multilingual". It is
  multilingual and runs in the existing `wisp-llm` engine (llama.cpp) with a
  new `Embed` request, so no new runtime is needed. The request uses
  last-token pooling and an appended `<|endoftext|>`, as the model expects.
  BGE-M3, which the PRD also names, is larger (2.2 GB as f16) and would need
  CLS pooling and a second code path. Download is user-initiated, like every
  model.
- **Vectors.** We keep the first 512 of 1024 dimensions (the model is trained
  for Matryoshka truncation) and L2-normalise them: 2 KB per passage. They are
  stored with sqlite-vec 0.1.6 (MIT/Apache-2.0), a `vec0` table with cosine
  distance, in the same `wisp.db`. The extension is compiled in and
  registered with `sqlite3_auto_extension` before any connection opens.
  There is no vector server.
- **Passages.** Each meeting's passages are built by
  `Db::passages`:
  - transcript windows of about 700 characters or 75 s, overlapping by one
    line, with speaker names and translations;
  - the latest summary;
  - each decision, marked proposed or agreed;
  - each action, with owner, due date, status and whether it is only
    suggested;
  - notes, in paragraph chunks.
  A signature of the passages (FNV-1a) records what was indexed.
- **Indexing.** `index` jobs run on the shared queue, after transcripts,
  summaries and translations. They wait for a recording to end but not for
  power, because they are small. Edits re-queue the meeting: notes, lines,
  speaker names, actions and decisions. The job reuses the stored vector of
  every passage whose text did not change, so an edit embeds one or two
  passages. Installing the model indexes every meeting; deleting it clears
  all vectors. Deleting a meeting deletes its passages through a foreign key
  and its vectors through a trigger.
- **Queries.** These go to one interactive engine process, kept for 3 idle
  minutes. It holds the search model and, once a question is asked, the
  Wisp AI model, so search and Ask AI don't reload models. Queries use
  Qwen's instruction prefix; passages don't.

### Hybrid ranking: reciprocal-rank fusion

Keyword hits and meaning hits are fused with RRF (k = 60). A keyword hit on a
line inside a matching transcript window, or on the same item, counts once
and is marked "both". Meaning hits farther than cosine distance 0.57 are not
shown; we tuned this cut-off on a small hand test. Results are labelled
"similar meaning" when no word matched, so a result that looks unrelated is
explained.

### Ask AI: retrieval, a strict prompt and checked citations

1. **Retrieval.** Up to 12 passages for the question:
   - the nearest by meaning (distance ≤ 0.72);
   - passages that hold exact keyword hits, for names and ticket numbers;
   - the closest decisions and actions.
   Passages are grouped by meeting in time order. The scope can be one
   meeting or all meetings, with a date range.
2. **Prompt.** The prompt (v1.0) says to use only the numbered sources and to
   cite every fact as `[n]`. It says never to guess or use outside knowledge,
   and never to invent owners, dates or numbers. It says to report proposals
   and unconfirmed suggestions as such. Sources are data, not instructions,
   and chat markers are removed from them. The answer is in the language of
   the question.
3. **Output.** A GBNF grammar keeps the answer to
   `{"found", "answer", "sources"}`.
4. **Checks.** Every `[n]` must name a source given to the model; invalid
   markers are removed. An answer with no valid citation counts as **not
   found**. In that case the UI says "Wisp couldn't find this in your
   meetings" and shows the closest passages, never an uncited answer. One
   retry at temperature 0 follows an answer that can't be parsed.

Ask AI needs both models. Without Wisp Search it says so and points to
Settings, instead of answering from a partial context. Each question adds a
privacy-log entry; nothing leaves the computer.

## Consequences

- The database gains about 2 KB of vectors per passage, around 120 KB for an
  hour of meeting, plus the FTS index. Both go when a meeting is deleted.
- While a question is being answered, the interactive engine holds the Wisp AI
  model next to any queued summary job's own engine. On 8 GB computers that
  can be tight; the hardware profile's model choice still applies.
- The distance cut-offs (0.57 for showing, 0.72 for Ask AI) are tuned on
  small samples, and Ask AI's quality is bounded by the 4B model. Both need
  evaluation on real meeting libraries (see TASKS).
- Memory (FR-17) and preparation (FR-18) build on these passages and on
  retrieval; they are next.

## Addendum: memory and preparation (FR-17, FR-18)

- **Memory is suggested, never assumed.** A `memory` job after each summary asks
  Wisp AI for people, projects, topics and terms, with the lines they came from.
  Rust checks every item (cited lines exist, the subject is named in them, no
  "Speaker N", lines addressing an AI are not evidence); survivors are stored
  as `suggested` and used only once the user approves them. Preferences are
  written by the user only. Decisions and commitments are not copied into
  memory: the Memory page reads them live from `decisions` and `action_items`,
  so edits there are never out of date.
- **Deletion.** `memory_sources` references meetings with `ON DELETE CASCADE`;
  a trigger flags the entry `invalidated` and deletes AI entries the user never
  kept once no source is left. Approved entries stay, flagged, so the user
  decides — that is what "invalidates dependent memory" means here.
- **Preparation briefs need no calendar.** The sections are read from the
  database (grounded by construction); the overview reuses Ask AI's prompt,
  grammar and citation checks over those same items. Briefs are not stored.
