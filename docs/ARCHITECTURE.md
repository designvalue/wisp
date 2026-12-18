# Architecture

Wisp is a **modular monolith**: one Tauri 2 desktop process with a React UI and
a Rust core split into crates. Speech inference (whisper.cpp, ONNX Runtime)
runs in a restartable worker process: the same executable started with
`--wisp-worker` (`src-tauri/src/worker.rs`). Language-model inference
(llama.cpp) runs in a second bundled executable, `wisp-llm`
([ADR 0004](adr/0004-local-llm-sidecar-and-harness.md)).

```
React/TypeScript UI ──Tauri IPC──▶ Rust application core ──▶ crates
 (src/)                (commands.rs)  recording.rs             wisp-audio          capture, levels, WAV
                                      transcription.rs (jobs)  wisp-transcription  16 kHz resample, whisper.cpp + VAD,
                                      worker.rs (child proc)                       diarize (sherpa-onnx), merge rules
                                      models.rs (downloads)    wisp-models         registry, verified downloads
                                      storage_guard.rs         wisp-storage        SQLite schema + repository
                                      intelligence.rs (summary  wisp-llm            harness: chunking, prompts, validation,
                                        jobs, profiles)                            evidence rules, engine client + protocol
                                      power.rs, notify.rs,     wisp-llm-engine     `wisp-llm` sidecar: llama.cpp (Metal)
                                      tray.rs                  wisp-export         MD/TXT/JSON/CSV/SRT/VTT/PDF (Typst)/
                                      detection/ (machine,                         DOCX/XLSX, WAV/FLAC, complete ZIP
                                        probe, prompt window)
                                      translation.rs (jobs)
                                      export.rs (build, run)
```

Meeting detection, exports and translation:
[ADR 0005](adr/0005-detection-exports-translation.md).

## Principles

1. **Capture is independent of UI and inference.** `wisp-audio` runs the device
   stream on its own thread; the realtime callback only downmixes, meters and
   `try_send`s chunks to a writer (it never blocks; overflow is counted).
2. **One recording lifecycle.** `recording.rs` owns start / pause / resume /
   stop / cancel; IPC commands, the tray menu and the global shortcut all call
   it, so the indicator and the database never disagree.
3. **Local, encrypted persistence.** SQLCipher (bundled, WAL) under the OS
   app-data directory; audio in `<app-data>/recordings/` as sealed `.wav.enc`
   files (`wisp-crypto`). `vault.rs` loads the master key from the system
   keychain at launch (or shows the locked screen, which accepts the recovery
   key) and installs it process-wide; the speech worker gets it over stdin
   (`Unlock`). Playback goes through `audio_protocol.rs` (`wisp-audio://<id>`,
   range requests, decrypted on the fly). See ADR 0007.
4. **Least privilege in the webview.** Capabilities grant core defaults, window
   dragging and dialog ask/message, plus per-window command sets
   (`permissions/windows.toml`). No filesystem or shell access; exports pick
   their path in a dialog opened from Rust. One instance per data folder.
5. **Platform adapters behind common Rust interfaces** (system-audio capture,
   detection) — to be added per OS.

## Data flow (today)

```
Start (UI / tray / ⌥R)
  → storage_guard: refuse if < 500 MB free
  → storage.create_meeting(status=recording)
  → audio.Recorder::start(Microphone) → recordings/<id>-microphone.wav.enc   (required, sealed)
  → audio.Recorder::start(System)     → recordings/<id>-system.wav.enc       (best effort, if audio.captureSystem)
  → level ticker emits recording://level (mic + system) every 80 ms
  → start_live: live thread + worker decode new flushed audio every 4 s → transcription://live
Stop
  → each Recorder::stop() finalizes its WAV → finalize_recording + finish_meeting(completed)
  → stop_live (kills the live worker); privacy_events; notification if in background
  → if transcription.auto: processing_jobs row (kind=transcribe, queued)

Final pass (one thread, `transcription.rs`, work in a worker process)
  → claim_next_job → models: speech (choice or best for RAM), VAD + speaker add-ons if installed
  → per channel: Transcribe (VAD) → Diarize → snap starts, attribute speakers, flag overlaps
  → drop microphone lines that echo the call → replace_transcript (atomic, speakers + lines)
  → privacy_events "transcribed_locally" → transcription://done → delete audio if not kept
  → worker crash: retried once; cancel kills the worker

Summary (same queue thread, after transcripts; `intelligence.rs`)
  → after a transcript, if ai.auto and a model is installed: processing_jobs (kind=summarize)
  → waits while recording, and on battery if ai.waitForPower (unless the job has runNow)
  → plan: profile → context/threads/answer budget, shrunk to fit 70 % of RAM or refused
  → spawn Contents/MacOS/wisp-llm (JSON lines) → load model → exact token counts
  → wisp-llm harness: parts by token budget → draft per part (GBNF JSON) → combine
    → validate against the transcript (evidence, owners, deadlines, injection flags, dedupe)
  → save_intelligence (one transaction; confirmed and manual actions kept)
  → title only if still automatic → privacy_events "summarized_locally" → transcription://done
  → retried once with another seed, then a visible failure; cancel kills the engine

Translation (same queue thread and waits as summaries; `translation.rs`)
  → user picks a language → processing_jobs (kind=translate, options {language, runNow})
  → spawn wisp-llm → harness translate.rs: day/month names → {D1} markers, batches by token
    budget (GBNF JSON), check ids, numbers and script, put markers back
  → save each batch to transcript_segments.translated_text → privacy_events "translated_locally"
  → a line that fails twice stays in the original

Meeting detection (`detection/`, thread "wisp-detection", every 2 s)
  → probe: which known call apps or browsers are capturing the microphone
    (macOS 14+ Core Audio process objects; Linux pactl; Windows ConsentStore)
  → machine.rs (pure): idle → potential → confirmed after 4 s → ask / start (policy)
    → recording → microphone released for detection.endAfterSecs → stop
  → ask: small "detect" window, top-right, not focused; tray item mirrors it
  → start: recording::start_from(source="auto") + privacy event; stop: recording::stop

Export (`export.rs` → `wisp-export`, user click only)
  → build MeetingExport from the database (names as the UI shows them)
  → off the UI thread: each file to <name>.wisp-part then renamed, or one ZIP
    (Transcripts/ Intelligence/ Notes/ Recording/ Meeting-Metadata.json)
  → audio streamed per channel or mixed, WAV or FLAC; missing audio reported, never recreated
  → export://progress; cancel removes the partial file; privacy_events "exported"

Search (`knowledge.rs`, `wisp-storage` search + semantic)
  → keyword: search_fts MATCH (trigram) + LIKE for 1–2 char words, snippet + UTF-16 highlights
  → with Wisp Search: query embedded by the interactive engine (Qwen instruction prefix)
    → sqlite-vec KNN (or one meeting's passages) → RRF merge with keyword hits ("words"/"meaning"/"both")
  → index jobs (queue, after transcript/summary/translation and on edits): passages → reuse stored
    vectors for unchanged text → embed the rest → save_index → search://indexed

Ask AI (`knowledge.rs` + `wisp-llm/ask.rs`, user question only)
  → retrieve ≤12 passages: nearest by meaning, keyword-hit passages, closest decisions/actions
  → interactive engine (search model + Wisp AI model, closed after 3 idle min)
  → grammar JSON {found, answer, sources} → citations checked; no valid citation = "not found"
  → privacy_events "asked_locally"

Memory (`memory.rs` + `wisp-llm/memory.rs`)
  → after a summary (setting memory.suggest, default on): `memory` job on the queue, same waits as summaries
  → transcript lines S1..Sn → grammar JSON {items:[{kind, subject, detail, refs}]} per part
  → checks: refs exist, subject named in a cited line, no "Speaker N", lines addressing an AI ignored
  → save_memory_suggestions (status suggested; known facts only gain a source) → memory://changed

Preparation (`prep.rs`, user request only; no calendar)
  → related meetings: the seed meeting + same-series titles + named speaker/owner + hybrid search hits
  → sections straight from the DB: open actions, open questions/blockers/follow-ups, decisions, summaries, active memory
  → overview: those items as numbered sources → ask::ask on the interactive engine → citations checked
  → privacy_events "brief_prepared_locally"

Cloud AI (`cloud.rs` + `wisp-cloud`, off by default; ADR 0008)
  → route per task (settings) or "Run with" on the meeting page → provider or "local"
  → approval per meeting + provider (cloud.consent.<id>); missing → error "needs-approval:{…}" → UI dialog → cloud_approve → retry
  → Engine::Cloud(CloudBackend): redact → provider call (JSON Schema output) → restore → same harness checks
  → key or ChatGPT access token from the keychain (chatgpt.rs renews, serialized) → privacy_events "cloud_sent" (counts, never content)

Manual handoff (`handoff.rs`)
  → prompt captured from the harness (single part) + JSON Schema → clipboard
  → pasted answer replayed through harness::summarize → intelligence::save (provider "manual")

MCP server (`mcp.rs`, `wisp --mcp` started by an AI app)
  → unlock key from the keychain → open DB → rmcp over stdio
  → tools read shared (or all) meetings; save_summary only with write on, validated like a handoff → privacy_events mcp_read / mcp_write

Offline installer (`scripts/build-offline.sh`)
  → models in models/offline.json are bundled as resources/models/
  → first launch: install_bundled hard-links or copies each after checking size + sha256

Model download (`models.rs`, user click only)
  → GET pinned Hugging Face revision with Range resume → <app-data>/models/<file>.part
  → sha256 of all bytes == registry → rename into place; models://progress / models://done
```

## Resilience

- **Crash recovery (FR-03.14):** the WAV header is flushed every second. On
  launch, meetings still marked `recording`/`paused` are finalized from the
  file on disk and marked `recovered`.
- **Quit while recording:** `ExitRequested` stops and finalizes first.
- **Closing the window** hides it; Wisp keeps running in the tray (FR-01.04).
- **Device changes (FR-03.05):** a failed stream is reopened every second
  (falling back to the default microphone if the chosen one is gone); when
  following the system default, a changed default is picked up within 2 s.
  The gap is padded with silence so both channels stay on the meeting clock.
  Xruns are counted, not treated as failures.
- **Inference isolation (FR-07.07):** native crashes end only the worker or
  `wisp-llm` process; the job is retried once and the recording is never
  touched. Both child processes exit when Wisp closes their stdin.
- **Disk space (FR-05.09):** warn under 1 GB, stop and save under 200 MB.
- **Retention (FR-05.08):** on launch and when the setting changes, audio older
  than the configured period is deleted; metadata, notes and actions remain and
  the UI explains the audio is gone.

## Events (Rust → UI)

| Event | Payload |
|---|---|
| `recording://state` | `RecordingStatus` |
| `recording://level` | mic `Levels` + `meetingId` + `system: Levels?` |
| `mic-test://level` | `Levels` + `source` (microphone / system) |
| `transcription://progress` | stage (loading / transcribing / speakers / saving), percent, channel |
| `transcription://done` | job + segment count (also sent when a summary or translation job ends) |
| `transcription://live` | meeting id + new line count |
| `translation://progress` | meeting id, job id, stage (loading / translating), percent, language |
| `export://progress` | meeting id, done, total, label |
| `search://indexed` | meeting id (indexed for search by meaning) |
| `memory://changed` | — (memory entries or suggestions changed) |
| `detection://state` | policy, state (off / watching / potential / asking / recording / unsupported), app, note |
| `intelligence://progress` | meeting id, job id, stage (loading / preparing / part / combining / checking), percent, part, parts |
| `storage://low` | level, free bytes, message |
| `meetings://changed` | — |
| `app://navigate` | route name |
| `app://error` | message |
