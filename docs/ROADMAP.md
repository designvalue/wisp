# Roadmap

Proposed, not a delivery commitment (PRD §15). Release depends on native audio
and detection validation.

| Milestone | Scope | Status |
|---|---|---|
| **M1 — Shell, capture, library** | Tauri shell, tray + indicator, global shortcut, mic capture + levels, SQLite, meeting history, notes, manual actions, playback, retention, crash recovery | **Done (v0.1)** |
| M2 — System audio + speech | Transcription, model manager, transcript playback (v0.2); call audio channel, device recovery, VAD, live transcription, speaker labels, editing, exports, onboarding, worker process (v0.3) | **Done (v0.3.0)** |
| M3 — Embedded LLM + harness | llama.cpp + Qwen3 GGUF, hardware detection/profiles, unified harness, schema-validated summaries/decisions/actions with evidence | **Done (v0.4.0)** |
| M4 — Detection, multilingual, exports | Meeting detection state machine, recording policies, diarization, translation, Markdown/TXT/JSON/CSV/SRT/VTT/PDF/DOCX/XLSX/ZIP exports | **Done (v0.5.0)** — calendar-assisted detection (P1) not yet |
| M5 — Knowledge | FTS5 + sqlite-vec search, Ask AI, memory, preparation | **Done (v0.6.0)** — calendar-assisted preparation (FR-18.01, optional) and meeting relationships (FR-15.04, P2) not yet |
| M6 — Alpha | Cross-platform QA, packaging (DMG/MSI/AppImage/DEB/RPM), security review, license audit | **Done on macOS (v0.7.0)** — encryption at rest, security review fixes, license audit, DMG; Windows/Linux packages built by CI, not yet tested on hardware; signing pending |
| Final build | Optional external providers, MCP server/client, manual handoff | **Done (v0.8.0)**: your own API keys (Claude, OpenAI, Gemini, compatible), ChatGPT plan sign-in, approval per meeting, manual handoff, MCP server. Not built: MCP client |
