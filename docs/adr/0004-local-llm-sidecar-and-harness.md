# ADR 0004: Local LLM engine, models and the meeting-intelligence harness

- Status: accepted (v0.4.0)
- Date: 2026-12-18

## Context

M3 needs on-device summaries, decisions and action items with evidence
(FR-07, FR-08, FR-10, FR-11, FR-12). Inference must never interrupt capture,
must fit the computer it runs on, must treat the transcript as untrusted
input, and must never invent owners, deadlines or evidence. Code and default
weights must be permissively licensed (PRD §24.4).

## Decisions

### llama.cpp in a separate executable (`wisp-llm`)

The engine is the `wisp-llm-engine` crate, built as the `wisp-llm` binary on
`llama-cpp-2` 0.1.161 (MIT/Apache-2.0; llama.cpp is MIT), with Metal on macOS
and CPU elsewhere. It is a sidecar rather than a library in the app because
`whisper-rs` and `llama-cpp-sys-2` each vendor ggml and cannot be linked into
one binary, and because a separate process can be killed to cancel, cannot
take the recorder down if it crashes, and returns all its memory when it exits.

- Protocol: JSON lines on stdin/stdout (`wisp-llm/src/protocol.rs`):
  `countTokens` and `generate` requests; `progress`, `counts`, `generated` and
  `error` responses. On Unix the engine moves its protocol to a private copy of
  fd 1 and points fd 1 at stderr, so llama.cpp output can't corrupt it.
- The engine reads stdin on its own thread and exits when stdin closes, so it
  never outlives Wisp. It keeps one loaded model between requests.
- Qwen3 ChatML with thinking disabled; output constrained by a GBNF grammar
  (`intel::DRAFT_GRAMMAR`) so it is always parseable JSON of a fixed shape.
- `src-tauri/build.rs` builds the engine with a nested
  `cargo build --release -p wisp-llm-engine` into `target/sidecar` and copies
  it to `src-tauri/binaries/wisp-llm-<target>`, which Tauri bundles via
  `bundle.externalBin` next to the app executable. `WISP_SIDECAR=<path>` uses
  a prebuilt engine instead.

### Models: Qwen3 GGUF (Apache-2.0), shown as "Wisp AI"

From the official `Qwen/*-GGUF` repositories, pinned by revision and SHA-256
in `models/registry.json`: 1.7B Q8_0 (Light, 8 GB), 4B Q4_K_M (Balanced,
16 GB), 8B Q4_K_M (Smart, 32 GB), 14B Q4_K_M (Deep, 48 GB). The recommendation
follows total memory (`wisp_models::recommend_llm`). Downloads are user
initiated only, like speech models. Llama and Gemma were excluded by their
custom licenses.

### Hardware profiles and memory budget (FR-08)

| Profile | Context | Answer tokens | Threads |
|---|---|---|---|
| Efficient | 8,192 | 1,500 | 50 % of cores |
| Balanced (default) | 16,384 | 2,000 | 75 % |
| Maximum | 32,768 | 3,000 | 100 % |

Model size + context × KV bytes per token (115–165 KB by model size) +
600 MB must stay within 70 % of RAM; the context halves until it fits, down to
4,096, otherwise Wisp refuses with a message to pick a smaller model. Threads
and GPU can be overridden in Settings.

### Scheduling

Summaries are `processing_jobs` of kind `summarize` on the same single queue
thread as transcription (transcripts first), so speech and LLM inference never
compete. A summary waits while any recording is active, and on battery when
`ai.waitForPower` is on (default on except for the Maximum profile); "Run now"
sets `runNow` on that job. The queue re-checks power every 60 s. A summary is
queued automatically after each transcript when `ai.auto` is on and a model is
installed.

### The harness (`wisp-llm` crate, no native code)

1. Lines are formatted `S12 [03:41] Name: text`; lines that look like
   instructions to an AI are flagged `(flag)`. The transcript is fenced in
   `<transcript>` and chat-template tokens are stripped (`defuse`).
2. Exact token counts come from the engine; lines are chunked greedily into
   parts that fit `context − prompt overhead − answer budget`.
3. Each part is summarized to a draft; several drafts are combined by the
   model, then `restore_uncovered` puts back any item the combine dropped, and
   a deterministic merge is the fallback if combining fails.
4. Each call is retried once with a different temperature and seed; then the
   job fails visibly. There is no silent partial result.
5. Validation (`intel::validate_draft`) is the safety net, not the prompt:
   refs must be lines of the current part; items without valid refs are
   dropped; flagged lines can't be the only evidence; an owner must be a
   meeting speaker or named in the cited lines (vague owners become `null`);
   a deadline must appear in the cited lines; near-duplicates merge
   (content-word Jaccard ≥ 0.75, or a subset of ≥ 2 words).
6. The result is `MeetingIntel` schema 1.0 (PRD §10.1) with model metadata
   (provider, model, prompt version, template, language, parts, time).
   Prompt version `1.0`; 12 meeting templates (FR-11.10).

### Storage and user control

`save_intelligence` runs in one transaction: it adds the summary (keeping the
newest five), replaces AI decisions, replaces unconfirmed AI actions, skips
suggestions similar to existing actions, and inserts the new suggestions with
`confirmed = 0`. Confirmed and manual actions and the user's notes are never
touched. The generated title replaces only the automatic "Meeting — …" title.
The global Actions list shows only confirmed actions. Schema v4 adds
`processing_jobs.options`.

## Consequences

- Two native engines ship in the bundle (`wisp` and `wisp-llm`), about 11 MB
  more.
- The 4B model took ~37 s for a 20-line meeting and ~134 s for a 60-line one
  split into two parts on an Apple-silicon Mac with Metal.
- Small models can still mislabel an agreed decision as proposed; the UI makes
  that a one-click fix, and every item links to its evidence.
- Windows and Linux run the engine on CPU until GPU backends are built.
- Battery detection uses `pmset` on macOS and sysfs on Linux; on Windows it is
  unknown, so summaries never wait for power there.
