# Tasks

## Done — M1

- [x] Repository layout, Apache-2.0, agent instructions (AGENTS.md / CLAUDE.md / .cursor)
- [x] Tauri 2 shell: sidebar layout, Home / Meetings / Actions / Settings, light/dark/system
- [x] Light and dark themes meet WCAG AA contrast; one-click theme toggle in the sidebar
- [x] Tray menu (start/stop, pause, open, settings, quit) with recording indicator
- [x] Two-key global shortcut ⌥R (macOS) / Alt+R, with a warning if another app owns it; close-to-tray; finalize on quit
- [x] `wisp-audio`: CPAL mic capture → mono 16-bit WAV, levels, pause, mic test, xrun counting
- [x] `wisp-storage`: schema v1, migrations, meetings/recordings/notes/actions/settings/privacy log
- [x] Meeting library: search (title + notes), favorites, archive, delete (with audio)
- [x] Markdown notes with autosave; manual action items with owner/due/status
- [x] Audio playback via scoped asset protocol; retention 7/30/90/forever
- [x] Crash recovery of interrupted recordings

## Done — M2 part 1: local transcription (v0.2.0)

- [x] ADR 0002: whisper.cpp via whisper-rs, on-demand pinned model downloads
- [x] `wisp-models`: registry.json (pinned HF revision, sha256, size, license), RAM-based recommendation, resumable range downloads, sha256 verify before use
- [x] `wisp-transcription`: WAV → 16 kHz mono (Rubato FFT), whisper.cpp with Metal on macOS, language auto-detect / hint, no translation, segment confidence, drops `[BLANK_AUDIO]`-style annotations
- [x] Persistent job queue (`processing_jobs`), one background worker, re-queue after crash, cancel; auto-transcribe on stop (setting)
- [x] Transcript tab: segments, click-to-seek playback with live highlight, search, copy, save .txt, redo, low-confidence styling
- [x] Settings → Transcription: model list with recommend / download / resume / cancel / use / delete, language hint, auto toggle
- [x] Privacy log entries for model downloads and local transcription
- [x] Verified: English, Hindi and a live Tamil recording transcribed on an M4 (Small: ~0.8 s for 10 s of audio)

## Done — M2 part 2: call audio, speakers, live, onboarding (v0.3.0)

- [x] ADR 0003: cpal loopback for call audio, echo removal, Silero VAD, sherpa-onnx diarization, worker process, live pass
- [x] Call audio as a second synchronized channel (macOS process tap verified; Windows WASAPI / Linux monitor share the code path); You/Call labels; mic required, call best effort with a reason
- [x] Device-change recovery: follow the default device, reopen on failure, fall back to the default mic, pad gaps with silence; reconnect shown in the recording bar
- [x] Silero VAD via whisper.cpp; live chunked transcription with a final replacing pass
- [x] Speaker labels per channel (pyannote 3.0 + CAM++), overlap flags, start-time snapping; rename, merge, reassign; schema v2 (`speakers.channel/position`, `transcript_segments.edited`)
- [x] Editable transcript lines; Redo asks before replacing edits (enforced in the backend too)
- [x] Echo removal: mic lines that repeat the call are dropped
- [x] Exports: .txt, .md, .srt, .vtt with speaker names
- [x] Speech engine in a restartable worker process (`--wisp-worker`), kill to cancel, one automatic retry
- [x] First-run onboarding (FR-02): welcome/privacy, hardware, mic + call tests with System Settings shortcuts, model + add-on download, preferences
- [x] Storage guard: refuse < 500 MB, warn < 1 GB, stop and save < 200 MB
- [x] Native notifications (background only, never transcript text), launch at login, delete-audio-after-transcript, monochrome template tray icon
- [x] Independent review of the worker, queue and recording lifecycle; fixed: edits safe until save time (schema v3), cancel during worker start/restart, worker exits with the app and keeps its protocol on a private fd, block-wise audio loading for long meetings, no audio deletion after an empty transcript, cancel on meeting delete, live-pass start/stop race, cleanup when saving stop details fails
- [x] Packaging: `pnpm tauri build --bundles app` → Wisp.app 0.3.0 (47 MB) with both usage strings; its `--wisp-worker` mode transcribes and labels speakers
- [x] Verified end to end in the app: two-channel meeting with echo → 6 echo lines removed, 3 speakers correct, starts within ~80 ms

## Done — M3: Wisp AI summaries (v0.4.0)

- [x] ADR 0004: llama.cpp in a `wisp-llm` sidecar, Qwen3 GGUF (Apache-2.0), profiles, harness, validation rules
- [x] `wisp-llm-engine` sidecar (Metal on macOS), JSON-lines protocol, exits with Wisp, private protocol fd; built and bundled by `build.rs` + `externalBin`
- [x] Four "Wisp AI" models (1.7B/4B/8B/14B) pinned by revision + SHA-256, recommended by RAM; shared model manager
- [x] Hardware profiles Efficient/Balanced/Maximum; context shrinks to fit 70 % of RAM or refuses; GPU and thread overrides
- [x] Harness: exact token counts, parts by budget, combine with restore of dropped items, deterministic fallback, one retry then visible failure
- [x] Evidence rules: refs within the part, unsupported items dropped, owners only if a speaker or named in the cited lines, deadlines only if said, flagged injection lines can't be sole evidence, near-duplicate merge
- [x] 12 meeting templates; output language; generated title only replaces the automatic one
- [x] Summary jobs on the shared queue after transcripts; wait while recording and on battery; Run now; cancel kills the engine
- [x] Schema v4 (`processing_jobs.options`); summaries keep 5 versions; AI decisions agreed/proposed; AI actions as suggestions until confirmed
- [x] UI: Summary tab (evidence chips jump to and play the line, confirm/edit/dismiss suggestions, agreed/proposed toggle, template picker, progress, waiting, copy as Markdown), Settings → Wisp AI, optional model in onboarding, spoken deadlines in action rows
- [x] Both child processes (`--wisp-worker`, `wisp-llm`) now leave with `_exit` when Wisp closes their stdin, so exit handlers can't tear down whisper.cpp/llama.cpp state under a running job; model-load progress sent once per percent
- [x] Verified in the packaged app: queued summary job → bundled engine → saved in 27–34 s on battery with Run now; note untouched; a confirmed action kept on re-run without a duplicate; Summary tab, time chip jump and delete checked in the window
- [x] Fixed: an automatic title is no longer shown to the model (it copied it back as the "title"), and a generated title that repeats the old one is ignored
- [x] Packaging: Wisp.app 0.4.0 (57 MB) contains `Contents/MacOS/wisp-llm`; bundled engine summarized the 60-line test meeting in 2 parts (130 s, 4B model)

## Done — M4: detection, exports, translation (v0.5.0)

- [x] Detection state machine (FR-04): potential → confirmed (4 s) → ask/start → recording → stop after a quiet period; dismissals, no duplicates, rejoin grace (14 tests)
- [x] Microphone-use probes: macOS 14+ Core Audio process objects; Linux `pactl`; Windows ConsentStore (parsing tested)
- [x] Recording policies (FR-05.01–04): ask, approved apps, all calls, manual only; per-app Ask/Record/Ignore; quiet period 15 s–5 min
- [x] Question window (not focused, top-right), tray item, notifications, `source = detected`, privacy event
- [x] `wisp-export` crate: MD, TXT, JSON, CSV, SRT, VTT, PDF (Typst, system fonts), DOCX, XLSX, WAV, FLAC, complete-meeting ZIP (14 tests)
- [x] Export dialog (complete ZIP or chosen files, language, separate tracks, timestamps, names), progress, cancel, show in folder
- [x] Translation jobs (ML-05) with fact protection and checks; Original / translation / Both view; schema v5
- [x] Translated summary, decisions and actions (FR-20.10) in the meeting and in exports; stale translations ignored by source text; schema v6
- [x] Playback speed 0.5×–3× (§26.3)
- [x] ADR 0005

## Done — M5: knowledge (v0.6.0)

- [x] Keyword search (FR-15.01): FTS5 trigram index over titles, transcripts + translations, notes, summaries, decisions, actions; Search page (⌘K), date filter, jump to the line
- [x] Search by meaning (FR-15.02): Wisp Search model (Qwen3-Embedding-0.6B, Apache-2.0), `Embed` in the engine, sqlite-vec, background `index` jobs reusing unchanged vectors
- [x] Hybrid retrieval (FR-15.03): reciprocal-rank fusion, "similar meaning" label
- [x] Ask AI (FR-16): one meeting or all, date filter, checked citations, "not found" with closest passages; privacy log
- [x] Persistent memory (FR-17): AI-suggested people, projects, topics, terms (approval required) + user preferences; decisions/commitments listed live; edit/disable/delete/clear; invalidated when source meetings are deleted
- [x] Meeting preparation (FR-18.02–05): brief for a person/project/topic or the next meeting in a series; open actions, questions, decisions, summaries, memory; cited overview; no calendar
- [x] Memory and Prepare checked end to end in the app (approve, dismiss, add, turn off, invalidation on delete, series brief)
- [ ] Calendar-assisted preparation (FR-18.01, optional)
- [ ] Contextual relationships between meetings (FR-15.04, P2)
- [ ] Evaluate search/Ask on a real library: distance cut-offs (0.57 show / 0.72 Ask) are tuned on small samples
- [x] Released v0.6.0

## Done — M6: alpha (v0.7.0)

- [x] Encryption at rest: SQLCipher database, sealed `.wav.enc` recordings (encrypted while recording), master key in the system keychain, automatic conversion of existing data (ADR 0007)
- [x] Recovery key (Settings → Privacy) and a locked screen that accepts it
- [x] Playback through `wisp-audio://` (range requests, decrypts on the fly); asset protocol removed
- [x] Independent security review; fixed: export path chosen by Wisp's own dialog, `reveal_in_folder` limited to exports, single instance + data-folder lock, keychain fallback only where there is no keychain (Linux), per-window command permissions, content tokenized as plain text for Wisp AI, release logs at info
- [x] License audit (`scripts/licenses.py --check`), bundled THIRD_PARTY_NOTICES.md, Open-source licenses page
- [x] DMG; offline installer script with bundled models (`scripts/build-offline.sh`); CI and release workflows for macOS, Windows, Linux
- [x] Test plan with release gates ([TEST-PLAN.md](TEST-PLAN.md))
- [ ] Run CI and the release workflow once the repository is on GitHub; test MSI, AppImage, DEB, RPM on real machines
- [ ] Developer ID signing and notarization (secrets are wired in `release.yml`). Until then Mac builds are ad-hoc signed as a whole (`signingIdentity: "-"`, hardened runtime + entitlements), so a downloaded copy shows "unidentified developer" (right-click → Open) instead of "damaged"; macOS asks for permissions again after each update
- [ ] Pin sherpa-onnx prebuilt archives by checksum in CI (`SHERPA_ONNX_ARCHIVE_DIR`)
- [ ] Re-hash models occasionally (today: size at load, sha256 on download)
- [ ] Sweep plain `.wav` files no meeting points to
- [x] Released v0.7.0

## Done — final build: optional external AI (v0.8.0)

- [x] `wisp-cloud`: Claude (anthropic SDK), OpenAI Responses, Gemini Interactions, OpenAI-compatible Chat Completions; JSON Schema structured output from the same `Output` as the local grammar
- [x] Continue with ChatGPT: PKCE on 127.0.0.1, dynamic client registration, RS256 ID-token check, rotating refresh (serialized), revoke on sign-out, plan notices (ADR 0008)
- [x] Routing per task + "Run with" on the meeting page; approval per meeting and provider enforced in Rust; redaction; privacy log of every send
- [x] Manual handoff (copy prompt, paste answer, same validation)
- [x] MCP server (`wisp --mcp`): shared or all meetings, read tools, optional validated summary write
- [ ] MCP client (use other MCP servers from Wisp)
- [ ] Test each provider with a real key, ChatGPT sign-in with a real account, and the MCP server from Claude Desktop
- [ ] Usage page (tokens per provider over time)
- [x] Released v0.8.0
- [x] CI audit: DOCX written directly (docx-rs and its zip 8 removed); quick-xml advisories documented in `src-tauri/.cargo/audit.toml`
- [ ] Drop the quick-xml exception when Typst moves to quick-xml >= 0.41
- [x] App updates (ADR 0009): every green push to main is released and signed; daily check, "Update available", optional automatic install
- [ ] Updates: first end-to-end run once the `TAURI_SIGNING_PRIVATE_KEY` secret is set; Intel Mac builds; a stable signing identity so updates don't re-ask for keychain access
- [x] Calendars (ADR 0010): Mac Calendar (EventKit), ICS links (RRULE/EXDATE/moved occurrences, Windows zones), Google and Microsoft sign-in (PKCE, read-only); Upcoming on Home (Join/Prepare/Record), recording title + attendees from the current event, event name in the detection prompt, invited names as speaker suggestions
- [x] Calendars: direct Google/Microsoft buttons in every build; own app registration form when none is built in; setup guide (docs/CALENDAR-SETUP.md)
- [x] Sign in with the system password (ADR 0011): Touch ID / Mac password via LocalAuthentication when Wisp opens; IPC gate while locked; setup step + Settings → Privacy switch
- [x] Spaces: My Space built in; create/rename/delete from the sidebar switcher; filter Meetings, Home and Recent; new recordings go to the current space; move a meeting from its page
- [ ] Spaces in Search, Ask Wisp AI and Actions (they still cover every space)
- [x] Floating recording widget: pill with Wisp mark and live level bars while recording and the main window is minimised or closed; click opens Wisp, drag moves it; Settings → Recording switch (`audio.floatingWidget`)
- [x] Move to a new computer (ADR 0016): Settings → Storage → Export all data / Import data; one password-protected `.wispbackup` file (Argon2id-locked master key, encrypted DB snapshot, sealed recordings, optional models); restore re-keys to the new computer and swaps at next start; Mac/Windows/Linux paths
- [ ] Try a backup restore on a real Windows and Linux computer (round trip tested on macOS and in unit tests only)
- [x] Data location (ADR 0012): Settings → Storage; move at next start (rename or copy + check), back to default, switch to a folder with Wisp data, recordings follow the folder, missing-drive screen
- [ ] Sign-in on Windows (Windows Hello) and Linux (polkit)
- [x] CI and Release pass on Windows (2026-12-21): static C runtime for sherpa-onnx/whisper.cpp/llama.cpp; release fixes: Cargo.lock stamped with the version, license script finds `pnpm.cmd`, Apple secrets only when set, signing-key check before building, checksums with `sha256sum` on Windows. Open: macOS release jobs can wait long for GitHub runners (one run was cancelled for lack of a Mac runner)
- [ ] Calendars: register the Google Cloud and Microsoft Entra apps and add `WISP_GOOGLE_CLIENT_ID`, `WISP_GOOGLE_CLIENT_SECRET`, `WISP_MICROSOFT_CLIENT_ID` secrets; Google verification for the `calendar.readonly` scope; first real sign-in with each; Windows/Linux system calendars
- [x] User profile: name/role/team/email/picture in onboarding, Settings and the sidebar card; name labels your own lines (transcript, exports, Wisp AI owners); role/team steer local Wisp AI only; "Recorded by" in export footers
- [x] Speakers (ADR 0014): merge the same voice, fold 1–3-line fragments into the closest voice; remember named voices and recognise them later (Settings → Privacy → Voices)
- [x] Meeting page redesign: wider column, pill tabs, slim player, "…" menu; Ask anything floats at the bottom with quick questions
- [x] Settings in plain words, grouped as Meetings / Your data; technical choices under More options
- [x] Import a transcript (paste, .txt/.vtt/.srt) → meeting + summary and to-do list
- [x] Keep or delete a recording once its transcript is ready (`meetings.audio_choice`, schema v13)
- [x] Live notes (PRD P1): local Wisp AI reruns the checked summary on the live transcript every ~3 min while recording (own engine process, in memory, replaced by the final summary); Settings → AI notes switch, on by default with 16 GB+
- [x] Editor.js (Apache-2.0) for notes and edited summaries; stored as Markdown (`src/lib/blocks.ts`); an edited summary is `payload.document` + `edited`, used by search (v14 update trigger), meaning search and exports; the original stays viewable with its evidence links
- [ ] Edited summaries in Ask AI, MCP and Prepare (they still read the generated fields)
- [ ] Live notes: try on 8 GB Macs and on Windows; consider keeping the engine loaded between summary jobs
- [x] Marketing website: one static page for Vercel, no build step, no trackers; app screens captured from the real UI with sample data (`scripts/site-shots`)
- [x] Windows CI: whisper.cpp and llama.cpp built with the static C runtime (`CMAKE_MSVC_RUNTIME_LIBRARY`, `.cargo/config.toml`)
- [x] README and CONTRIBUTING rebuilt with pictures (`.github/assets/`, drawn by `scripts/readme-art/render.sh` from app screens in `.github/assets/shots/`)
- [ ] Publish a first release so the Download links (README, website) lead to installers
- [x] Website moved to its own `website` branch (no shared history with `main`), so site changes never build or release the app
- [ ] Website: connect the repository in Vercel (production branch `website`, root directory empty) and add a custom domain

## Next — later

- [ ] Detection: test on Windows and Linux machines, and browser calls (Meet in Chrome/Safari) end to end on macOS
- [ ] Calendar-assisted detection (FR-04.09, P1)
- [x] Memory page renamed "What Wisp knows" and redesigned (card grid, filter chips, suggestions box, Teach Wisp, settings in "…")
- [x] Summary versions: every summary kept (no more five-version cap), "Summary versions…" in the Summary tab's "…" menu to read and restore one (a copy becomes current, its decisions return; to-dos untouched)
- [x] Invite details (ADR 0017): agenda (description without the joining block) and organizer from every calendar source, stored (v18); invite window from Home's Coming up; "N people" on a meeting (speakers, call app, invitees); agenda and names as `<background>` for local summaries and live notes
- [ ] Summarize a real recorded call (tested so far on an inserted 20-line transcript)
- [ ] Better decision/action separation and note dedupe for small models (prompt or validation)
- [ ] Windows/Linux GPU backends for `wisp-llm` (Vulkan/CUDA); Windows battery detection
- [ ] Verify call audio on Windows and Linux hardware
- [x] Acoustic echo cancellation: after a recording stops, the call's echo is removed from the microphone track (WebRTC AEC3 via `sonora`, call track as reference), before transcription
- [x] Call apps' sound-sharing devices (Microsoft Teams Audio, ZoomAudioDevice) hidden from microphones; other virtual inputs marked
- [x] Noise suppression for loud rooms (Settings → Recording → "Remove background noise", after stop)
- [x] Mute my side (recording bar): your track recorded as silence, clock kept
- [x] Mute with the call app: follow Teams/Zoom/Webex/Slack/… mute button via macOS Accessibility (`call_mute.rs`)
- [x] Tracks on one clock (2026-12-22): both tracks count from the meeting's start, and audio after a quiet spell on the call is placed where it was heard (`align_pad`). Before, the call track started late and slipped 100–400 ms after every pause; echo removal then managed ~5 dB instead of ~60 dB
- [x] Mute with the call app: when a call app is open but Wisp has no Accessibility access, the recording bar and a notification say so (ad-hoc signed updates can drop the permission)
- [ ] Mute with the call app: verify on a real Teams and Zoom call; browser calls (Meet) not covered
- [ ] Verify the one-clock fix on a real call with speakers (no headphones): playback not doubled, echo removed
- [x] Memory (2026-12-22): AI context fits what other apps leave free (`fit_context` with available memory, 4096 floor); live notes run with ≤8192 context and 2–4 threads and close the engine between updates. Seen on a 16 GB Mac: 18.6 GB swap in use with a 4.9 GB engine
- [x] Take notes (meeting without recording) and Upload transcript next to Record on Home and Meetings
- [x] Speaker names from the call app: participant labels read while recording (`call_names.rs`), matched to the call's speakers after transcription (`wisp_storage::callnames`), shown as "From the call"; call people + calendar invitees offered when naming
- [ ] Speaker names from the call app: confirm Teams' and Zoom's participant labels on a real call (label formats are best guesses)
- [ ] Windows CI: `wisp-transcription` examples fail to link (LNK1169, duplicate symbols, likely whisper.cpp + sherpa-onnx)
- [x] Action items from Wisp AI go straight to the to-do list (no "suggested" step); removed ones remembered (ADR 0015)
- [ ] Opus compression for retained audio
- [ ] Live speaker labels (today live drafts are unlabelled)
- [ ] Selected-segment audio export (§26.3, P1)

## Known gaps

- Notes editor is a Markdown textarea; evaluate Tiptap/Lexical (FR-13).
- No signing/notarization yet; dev builds attribute macOS mic and system-audio permission to the launching terminal. Unsigned builds may ask again for keychain access after each update ("Always Allow").
- If the keychain is reset and the recovery key was not saved, encrypted meetings can't be opened. Plaintext copies from before 0.7.0 may remain in Time Machine or snapshots.
- Live transcription was verified through its parts (ranged reads of a growing WAV, the commit rule, the worker) and the final pass end to end; a long real call with live drafts still needs a manual run.
- Device-change recovery could not be exercised automatically (no way to unplug devices from a test); it needs a manual test with headphones.
- Base model writes Hindi in Urdu script on short clips; Small and up use Devanagari. Recommend Small or larger for Indian languages.
- Windows/Linux builds use whisper on CPU; add CUDA/Vulkan features later.
- Wisp AI quality limits seen with the 4B model: an agreed decision can be labelled proposed (and vice versa), a task can also appear as a decision, and two differently worded open questions may both be kept. Every item links to its evidence and can be fixed in one click.
- Translation with the 4B model is usable but rough: meaning can drift on short or idiomatic lines (“Hmm.” became “we are worried” in Hindi). Days, months and numbers are protected or checked; everything else is labelled as machine translation. ~22–26 s for 8 lines.
- Detection needs macOS 14+ on Mac; on 12.3–13 Settings says so and recording stays manual.
- Ask AI with the 4B model sometimes cites a passage it did not use, or (before prompt v1.1) added a year that was not said. Citations are checked against the sources it was given; uncited answers are shown as "not found". ~5–7 s per question including model load.
- Memory suggestions with the 4B model are grounded but sometimes mis-filed (a launch date as a "term", a one-off task as a fact about a person); that is why each needs approval.
- Search by meaning needs the 640 MB Wisp Search download; without it search uses exact words and Ask AI explains what to download.
- Speed: ~37 s for a 20-line meeting, ~130 s for 60 lines on the 4B model with Metal; the Light model is faster, Smart/Deep slower.
