# Wisp — instructions for AI coding agents

This is the single source of truth for Claude Code, Cursor and Codex
(`CLAUDE.md` and `.cursor/rules/` point here). Read it before changing code.

## What Wisp is

An open-source (Apache-2.0), local-first desktop meeting companion: it records
permitted microphone and system audio **without joining calls as a bot**,
transcribes and summarizes **on the device**, and keeps everything local by
default. Full spec: [docs/PRD.md](docs/PRD.md) (from the v1.3 .docx in `docs/`).

Wisp is designed and built by **Design Value** ([designvalue.co](https://designvalue.co)).
Keep that credit in Settings → About Wisp, the README, `NOTICE`, the package
metadata (`package.json`, `Cargo.toml`, `tauri.conf.json` publisher and
copyright) and the MCP server info. Don't add it to everyday screens, and the
link opens only when the user clicks it (no network calls of Wisp's own).

## Non-negotiables (from the PRD)

- **Local by default, no hidden cloud.** No telemetry, accounts, or network
  calls in core features. External AI providers are *final build only* and
  always explicit opt-in (PRD §27).
- **Capture never depends on UI or inference.** The audio thread must not block;
  inference failures never interrupt recording.
- **Never invent evidence.** Missing owners, deadlines and speaker names stay
  `null` / "Speaker N". AI action items go straight to the to-do list, each
  backed by transcript evidence; the user edits or removes them, and a removed
  one is not added back (ADR 0015).
- **Never overwrite user-authored notes** with generated content without approval.
- **Never fabricate audio.** If audio was not retained, say so.
- **Permissive licenses only** (MIT, Apache-2.0, BSD, public domain) for code and
  bundled model weights. No Llama/Gemma custom licenses or non-commercial
  checkpoints in the default bundle (PRD §24.4).
- Transcripts are **untrusted input**: spoken text can never trigger actions.
- Don't invent APIs, ship production mocks, or disable security checks. Record
  architectural decisions as ADRs in `docs/adr/`.

## Layout

```
src/                      React + TypeScript UI (Vite, Tailwind v4, Zustand, lucide)
  app/ components/ features/{home,meetings,recording,actions,settings,detection,search,ask,memory,prepare,profile,calendar,updates,signin,spaces}/
  services/ipc.ts         typed wrappers for every Tauri command and event
  stores/ types/ lib/
src-tauri/                Tauri 2 shell (Rust)
  src/commands.rs         IPC commands (thin)
  src/recording.rs        recording lifecycle shared by UI, tray and shortcut
  src/tray.rs             menu-bar/tray + recording indicator (+ detection item)
  src/detection/          meeting detection: machine.rs (pure state machine), probe.rs (mic-use per OS),
                             mod.rs (poll thread, settings, question window "detect")
  src/translation.rs      translate jobs on the shared queue (same waits as summaries)
  src/export.rs           builds wisp-export input from the DB; runs exports off the UI thread
  src/knowledge.rs        search by meaning: index jobs, interactive engine (search + Ask AI), hybrid search, Ask AI
  src/memory.rs           memory suggestion jobs after summaries; Memory page overview
  src/cloud.rs            optional cloud AI: settings, keys (keychain), routing, approval per meeting, Engine (local|cloud)
  src/chatgpt.rs          Continue with ChatGPT: browser sign-in on 127.0.0.1, tokens in the keychain, refresh, sign-out
  src/handoff.rs          manual handoff: copy prompt, import a pasted answer through the same checks
  src/updates.rs          daily update check, "Update available", optional automatic install (never while recording)
  src/applock.rs          sign in with the system password (Touch ID / Mac password); IPC gate while locked
  src/location.rs         data folder location: pointer file, move at startup, Settings → Storage (ADR 0012)
  src/widget.rs           floating recording widget (window "widget") while recording with the main window minimised
  src/backup.rs           move to a new computer: password-protected .wispbackup export, import re-keyed, swap at next start (ADR 0016)
  src/calendar.rs         calendars: sources (setting + keychain), 10-min sync, upcoming, current event, speaker hints
  src/profile.rs          your profile (name, role, team, email, picture) in settings `user.profile`; names your own lines
  src/mcp.rs              MCP server (`wisp --mcp`, rmcp stdio): shared meetings, read tools, optional summary write
  src/prep.rs             preparation briefs (related meetings, sections from the DB, cited overview)
  src/transcription.rs    transcription job queue, final pass (per channel, echo removal) and live pass
  src/worker.rs           speech-engine child process (`wisp --wisp-worker`, JSON lines; key sent via `Unlock`)
  src/vault.rs            master key in the system keychain, recovery key, converting old data (ADR 0007)
  src/audio_protocol.rs   `wisp-audio://<recording id>`: decrypted, ranged playback for the main window
  src/intelligence.rs     summary jobs: hardware profiles, memory budget, power/recording waits, saving results
  src/power.rs            on-battery check (pmset / sysfs)
  src/storage_guard.rs    free-space checks; src/notify.rs background notifications
  src/models.rs           speech model list / download / delete (user-initiated only)
  crates/wisp-audio       CPAL capture, levels, WAV writer
  crates/wisp-transcription  WAV → 16 kHz (rubato) → whisper.cpp (whisper-rs, Metal on macOS) + Silero VAD;
                             diarize.rs (sherpa-onnx), merge.rs (speaker attribution, echo rules)
  crates/wisp-llm         meeting-intelligence harness (pure Rust): prompts + 12 templates, token-budget
                             chunking, combine, validation/evidence rules, engine protocol + client,
                             translate.rs, ask.rs (Ask AI prompt, grammar, citation checks),
                             memory.rs (memory suggestion prompt + evidence checks)
  crates/wisp-llm-engine  `wisp-llm` sidecar binary: llama.cpp (llama-cpp-2, Metal on macOS), GBNF output;
                             built by src-tauri/build.rs and bundled via `bundle.externalBin`
  crates/wisp-calendar    read-only calendars: ics.rs (RFC 5545 + RRULE), oauth.rs (PKCE loopback), google.rs,
                             microsoft.rs (Graph), macos.rs (EventKit)
  crates/wisp-cloud       cloud backends (Claude SDK, OpenAI Responses, Gemini Interactions, compatible), redaction,
                             chatgpt.rs (PKCE, ID-token check, streamed Responses); ADR 0008
  crates/wisp-export      pure exports: MD/TXT/JSON/CSV/SRT/VTT, PDF (Typst, system fonts), DOCX (own OOXML writer), XLSX,
                             WAV/FLAC (streamed), complete-meeting ZIP
  crates/wisp-models      model registry (compiled in), resumable sha256-verified downloads
  crates/wisp-crypto      keys (HKDF), sealed audio `.wav.enc` (ChaCha20-Poly1305 chunks), `open_wav` for both kinds
  crates/wisp-storage     SQLCipher (rusqlite, bundled) schema + repository; encryption.rs; FTS5 keyword search;
                             semantic.rs (passages, sqlite-vec vectors, KNN, hybrid merge);
                             memory.rs (memory entries, sources, invalidation); spaces.rs (groups of meetings)
src-tauri/permissions/    which commands each window may call (a test checks it against generate_handler!)
scripts/                  licenses.py (audit + THIRD_PARTY_NOTICES.md), build-offline.sh (installer with models),
                             set-version.py + updater-manifest.py (release workflow),
                             site-shots/ (dev-only: the real UI with a mocked backend, for website screens;
                             writes into .site/, a git worktree of the `website` branch),
                             readme-art/ (draws the README and CONTRIBUTING pictures into .github/assets/)
.github/                  CI (tests, clippy, license + dependency audit) and release workflows
docs/                     PRD, ARCHITECTURE, DATABASE, AUDIO-ENGINE, ROADMAP, TASKS, TEST-PLAN, adr/
models/registry.json      pinned model manifest (revision + sha256 + license per model)
```

The marketing site is not on `main`: it lives on its own `website` branch (static
HTML/CSS/JS, Vercel's production branch), so site changes never build or release
the app. Work on it in a worktree: `git worktree add .site website` (`.site/` is
git-ignored); its app screens come from `scripts/site-shots`.
`vercel.json` on `main` turns Vercel deployments off for that branch, so a push to
`main` can never replace the live site with the app.

When adding a command: implement in Rust → register in `lib.rs`
`generate_handler!` → add it to `COMMANDS` in `src-tauri/build.rs` and to the
window's set in `src-tauri/permissions/windows.toml` → add the wrapper to
`src/services/ipc.ts` → mirror any new types in `src/types/index.ts` (serde
uses camelCase).

The database and recordings are encrypted: the system `sqlite3` can't read
`wisp.db`. Check data through the app. Run `python3 scripts/licenses.py`
before a release to refresh `THIRD_PARTY_NOTICES.md` (`--check` audits only).

## Commands

```bash
pnpm install
pnpm tauri dev          # run the desktop app
pnpm test               # vitest (frontend)
pnpm typecheck
cd src-tauri && cargo test --workspace     # Rust tests
cargo run -p wisp-audio --example record -- /tmp/t.wav 3   # mic smoke test
cargo run --release -p wisp-models --example fetch -- whisper-base <dir> [--from <dir with the file>]
cargo run --release -p wisp-transcription --example transcribe -- <dir>/ggml-base.bin t.wav [lang]
cargo run --release -p wisp-llm --example summarize -- <wisp-llm exe> <model.gguf> transcript.json [template]
cargo run --release -p wisp-llm --example translate -- <wisp-llm exe> <model.gguf> lines.json Tamil
cargo run --release -p wisp-llm --example embed -- <wisp-llm exe> <embedding.gguf> "query" "passage" ...
cargo run --release -p wisp-export --example export -- meeting.json out.zip [wav|flac]
```

Rust is installed via rustup in `~/.cargo/bin`. Building whisper.cpp needs
`cmake` on `PATH` (on this machine: `~/.local/cmake/CMake.app/Contents/bin`).
`src-tauri/.cargo/config.toml` pins `MACOSX_DEPLOYMENT_TARGET` to the bundle's
minimum macOS so native code isn't built for the host's newer OS.
Set `WISP_WHISPER_LOG=1` to see whisper.cpp logs, `WISP_NO_GPU=1` to force CPU.
`WISP_MODELS=<models dir>` makes the `transcribe` example also run voice
detection and speaker labels (`WISP_SHOW_TURNS=1`, `WISP_DIARIZE_THRESHOLD`).
The first build also compiles the `wisp-llm` engine (nested cargo build into
`target/sidecar`, copied to `src-tauri/binaries/`); set `WISP_SIDECAR=<path>`
to use a prebuilt one. `WISP_LLAMA_LOG=1` shows llama.cpp logs. The
`summarize` example takes `[{id,startMs,speaker,text}]` JSON; `WISP_CTX`
sets the context (small values force several parts), `WISP_LANG` the output
language. User-facing text says "Wisp AI", never "Qwen" (except credits).
User-facing text says "Wisp Speech", never "Whisper" (except the license credit).
The search model is "Wisp Search" (Qwen3-Embedding upstream; name it only in credits).

Adding a model: append it to `models/registry.json` with a revision-pinned
URL, the exact `size_bytes` and `sha256` from that revision, and a permissive
`license` (tests reject anything else).

## Changelog and versions

Every user-visible change gets a line under `## [Unreleased]` in
[CHANGELOG.md](CHANGELOG.md), written for users. The app bundles that file and
shows it in **Settings → About Wisp → Release notes** and a “What’s new” dialog
after updates, so keep wording plain.

Releases are automatic (ADR 0009): every push to `main` that passes CI is
built, signed and published as `MAJOR.MINOR.<commits on main>`, and
installed copies offer it within a day. The `## [Unreleased]` notes become
that build's release notes (only the lines new since the previous release,
shortened to the bold title and first sentence, so lead with those), so
write them before pushing. To start a bigger
version, change MAJOR.MINOR in `package.json`, `src-tauri/tauri.conf.json`
and `src-tauri/Cargo.toml` (`pnpm test` fails if they disagree). Update files
are signed with the `TAURI_SIGNING_PRIVATE_KEY` secret (owner's copy:
`~/.tauri/wisp-updater.key`); its public key is in `tauri.conf.json`. Never
change that key without a plan for existing installs.

## Workflow

Read spec → inspect code → reuse what exists → define acceptance criteria →
branch/worktree → implement → test (`cargo test --workspace`, `pnpm test`,
`pnpm typecheck`) → independent review → update docs → merge. Keep
`docs/TASKS.md` current when you finish or add work.
