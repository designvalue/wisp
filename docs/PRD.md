<!-- Converted from Wisp_Meeting_Intelligence_PRD_v1.3.docx. The .docx is the source of truth; regenerate rather than hand-edit. -->

# Wisp — Product requirements document


### Open-source, local-first AI meeting intelligence

| Version 1.3  |  December 2026  |  Proposed specification |
|---|---|---|

Local by default. Cloud by choice. Intelligence without compromise.

| Attribute | Specification |
|---|---|
| Product name | Wisp |
| Platforms | macOS, Windows, Linux |
| Distribution | Open source; proposed Apache 2.0 |
| Development | Claude Code, Cursor and Codex |
| Reference | Granola |
| Audience | Professionals, teams and enterprises |


## 1. Executive summary

A private desktop AI companion that detects meetings, captures permitted microphone and system audio without joining as a bot, transcribes locally, and generates summaries, decisions and action items. Embedded speech and language inference eliminate separate AI installations. Optional external providers offer additional intelligence. The long-term vision is a personal AI coworker with persistent professional context.


## 2. Vision and principles

Privacy first; open source; offline capable; self-contained; autonomous within user permissions; user controlled; model agnostic. No mandatory account, subscription, telemetry, cloud infrastructure or separate AI server.


## 3. Problem statement

| Problem | Solution |
|---|---|
| Meeting bots and cloud uploads | Native permitted audio capture and local processing |
| Subscription and internet dependency | Free offline core |
| Manual recording and complex setup | Automatic detection and managed models |
| Generic notes and forgotten commitments | Evidence-grounded summaries and action center |
| Vendor lock-in and fragmented knowledge | Unified harness and persistent local memory |


## 4. Objectives and non-goals

Deliver reliable cross-platform capture, automatic detection, embedded inference, hardware acceleration, summaries and actions. Maximize mature open-source reuse and modularity for AI-assisted development. Later add semantic search, preparation, workflows and community extensibility. Do not build a conferencing platform, mandatory cloud collaboration suite or unauthorized autonomous communications system. Never bypass recording restrictions.


## 5. Target users

Product managers, UX designers, engineers, leadership, sales professionals, consultants, researchers, privacy-conscious professionals, enterprises and open-source enthusiasts. Primary jobs: capture decisions, requirements, feedback, commitments, blockers and research insights.


## 6. Scope and priorities

| Priority | Scope |
|---|---|
| P0 — MVP | Desktop, dual-channel audio, manual and automatic capture, all-call rules, local transcription and LLM, model manager, GPU, summaries, decisions, actions, notes, history, privacy, export; multilingual code-switching, group diarization, translation, full meeting and audio downloads |
| P1 — Stable | Live notes, semantic search, chat, memory, templates, advanced multilingual refinement, preparation, overlapping speaker separation |
| P2 — Expansion | Knowledge graph, custom agents, workflows, plugins, enterprise administration |


## 7. Functional requirements


### FR-01 — Desktop application

| ID | Requirement | Priority |
|---|---|---|
| FR-01.01 | macOS Apple Silicon and Intel subject to validation | P0 |
| FR-01.02 | Windows 10/11 subject to supported OS policy | P0 |
| FR-01.03 | Linux Ubuntu and Fedora | P0 |
| FR-01.04 | Background operation | P0 |
| FR-01.05 | System tray and menu bar | P0 |
| FR-01.06 | Startup configuration | P0 |
| FR-01.07 | Global shortcuts | P0 |
| FR-01.08 | Native notifications | P0 |
| FR-01.09 | Light/dark/system themes | P0 |
| FR-01.10 | Updates | P1 |
| FR-01.11 | Offline installer | P0 |
| FR-01.12 | No mandatory login | P0 |

Acceptance: Install and generate notes without Docker, Python, Ollama or an account.


### FR-02 — Onboarding

| ID | Requirement | Priority |
|---|---|---|
| FR-02.01 | Welcome and privacy explanation | P0 |
| FR-02.02 | Detect OS, CPU, RAM, GPU, VRAM and storage | P0 |
| FR-02.03 | Request audio permissions | P0 |
| FR-02.04 | Recommend compatible models | P0 |
| FR-02.05 | Provision models with resumable downloads and checksum verification | P0 |
| FR-02.06 | Test microphone and system audio separately | P0 |
| FR-02.07 | Configure recording and retention | P0 |
| FR-02.08 | Troubleshoot permission and storage failures | P0 |

Acceptance: Complete setup without external API credentials; full offline installer requires no network.


### FR-03 — Audio capture

| ID | Requirement | Priority |
|---|---|---|
| FR-03.01 | Microphone capture | P0 |
| FR-03.02 | System playback capture | P0 |
| FR-03.03 | Separate synchronized streams | P0 |
| FR-03.04 | Headphone and Bluetooth support | P0 |
| FR-03.05 | Recover device changes | P0 |
| FR-03.06 | Resample and synchronize | P0 |
| FR-03.07 | Voice activity detection | P0 |
| FR-03.08 | Noise suppression | P0 |
| FR-03.09 | Echo cancellation and duplicate speech prevention | P0 |
| FR-03.10 | Audio level monitoring | P0 |
| FR-03.11 | Application-specific capture where supported | P1 |
| FR-03.12 | Audio import | P1 |
| FR-03.13 | Configurable quality | P1 |
| FR-03.14 | Crash recovery | P0 |

Acceptance: Both sides are captured reliably; inference failure never interrupts capture. Use ScreenCaptureKit/Core Audio, WASAPI, PipeWire/PulseAudio and CPAL; evaluate Rubato, RNNoise, WebRTC AEC3 and Opus/FLAC.


### FR-04 — Automatic meeting detection

| ID | Requirement | Priority |
|---|---|---|
| FR-04.01 | Detect supported app activity | P0 |
| FR-04.02 | Detect start and end | P0 |
| FR-04.03 | Apply recording policy | P0 |
| FR-04.04 | Visible recording status | P0 |
| FR-04.05 | Dismiss false detections | P0 |
| FR-04.06 | Application allow/block lists | P0 |
| FR-04.07 | Prevent duplicate sessions | P0 |
| FR-04.08 | Handle reconnection | P1 |
| FR-04.09 | Calendar-assisted detection | P1 |
| FR-04.10 | Configurable inactivity threshold | P0 |

Acceptance: Opening an app alone never starts capture. Combine permitted app, audio session, microphone and browser signals. Lifecycle: idle → potential → confirmed → recording → processing → completed. Target Teams, Meet, Zoom, Slack, Webex, Discord, WhatsApp and FaceTime; validate per OS.


### FR-05 — Recording management

| ID | Requirement | Priority |
|---|---|---|
| FR-05.01 | Ask before recording (default) | P0 |
| FR-05.02 | Automatically record approved meetings | P0 |
| FR-05.03 | Record all supported permitted calls | P0 |
| FR-05.04 | Manual-only mode | P0 |
| FR-05.05 | Start/pause/resume/stop/cancel/delete | P0 |
| FR-05.06 | Persistent recording indicator | P0 |
| FR-05.07 | Duration and audio levels | P0 |
| FR-05.08 | Separate audio retention policy | P0 |
| FR-05.09 | Storage warnings | P0 |
| FR-05.10 | Remove temporary audio after successful processing when retention disabled | P0 |

Acceptance: Explicit opt-in and appropriate participant consent; immediate stop from tray and keyboard. Retention options 7/30/90 days or forever.


### FR-06 — Local transcription

| ID | Requirement | Priority |
|---|---|---|
| FR-06.01 | Offline speech recognition | P0 |
| FR-06.02 | Incremental transcription | P0 |
| FR-06.03 | Timestamped segments | P0 |
| FR-06.04 | Local/remote source labels | P0 |
| FR-06.05 | Language detection | P0 |
| FR-06.06 | Multilingual support | P0 |
| FR-06.07 | Post-meeting refinement | P1 |
| FR-06.08 | Editable transcript | P0 |
| FR-06.09 | Custom vocabulary | P1 |
| FR-06.10 | Speaker diarization | P0 |
| FR-06.11 | Speaker renaming | P0 |
| FR-06.12 | Timestamp playback | P0 |
| FR-06.13 | Transcript export | P0 |
| FR-06.14 | Confidence indicators | P1 |
| FR-06.15 | Mixed-language optimization | P0 |

Acceptance: Benchmark Whisper Base/Small/Medium/Large V3 Turbo and alternatives such as Parakeet and sherpa-onnx. Prioritize English, Tamil, Hindi and mixed-language evaluation.


### FR-07 — Embedded LLM

| ID | Requirement | Priority |
|---|---|---|
| FR-07.01 | Bundle llama.cpp | P0 |
| FR-07.02 | GGUF support | P0 |
| FR-07.03 | Hardware detection | P0 |
| FR-07.04 | Model recommendations | P0 |
| FR-07.05 | Managed downloads | P0 |
| FR-07.06 | Model selection | P0 |
| FR-07.07 | CPU inference | P0 |
| FR-07.08 | GPU inference | P0 |
| FR-07.09 | Hybrid inference | P0 |
| FR-07.10 | Local fallback | P0 |
| FR-07.11 | Context configuration | P1 |
| FR-07.12 | Custom GGUF import | P1 |
| FR-07.13 | Structured JSON | P0 |
| FR-07.14 | Benchmarking | P1 |
| FR-07.15 | Unload idle models | P0 |
| FR-07.16 | Multiple models | P1 |
| FR-07.17 | Integrity and license verification | P0 |

Acceptance: No separate runtime setup; model registry supports replacement without retraining. Benchmark Qwen and Gemma candidates and verify redistribution rights.


### FR-08 — Hardware and resource management

| ID | Requirement | Priority |
|---|---|---|
| FR-08.01 | Automatic/CPU/Metal/CUDA/Vulkan selection | P0 |
| FR-08.02 | Evaluate ROCm where supported | P1 |
| FR-08.03 | Efficient/balanced/maximum profiles | P0 |
| FR-08.04 | Memory budget | P0 |
| FR-08.05 | CPU thread controls | P0 |
| FR-08.06 | Battery-aware processing | P0 |
| FR-08.07 | Defer inference under load | P0 |
| FR-08.08 | Graceful local fallback | P0 |

Acceptance: Audio capture takes priority; unsupported backends are hidden; never silently fall back to cloud.


### FR-09 — External AI providers

| ID | Requirement | Priority |
|---|---|---|
| FR-09.01 | Bring your own API key | Final build |
| FR-09.02 | OS credential vault | Final build |
| FR-09.03 | Connection test | Final build |
| FR-09.04 | Model selection | Final build |
| FR-09.05 | Explicit cloud opt-in | Final build |
| FR-09.06 | Per-meeting override | Final build |
| FR-09.07 | Per-task routing | Final build |
| FR-09.08 | Token and cost estimates | Final build |
| FR-09.09 | Custom endpoint | Final build |
| FR-09.10 | Redaction | Final build |
| FR-09.11 | Disable external connections | Final build |
| FR-09.12 | Local fallback | Final build |

Acceptance: Support OpenAI, Gemini, Claude and compatible endpoints; evaluate OpenRouter, Groq, Mistral and optional Ollama. Keep audio and transcription local by default and disclose transmitted content. Delivery: final build only; no external provider is required for MVP.


### FR-10 — Unified AI harness

| ID | Requirement | Priority |
|---|---|---|
| FR-10.01 | Standard inference interface | P0 |
| FR-10.02 | Capability discovery | P0 |
| FR-10.03 | Versioned prompts | P0 |
| FR-10.04 | Context and token management | P0 |
| FR-10.05 | Long transcript chunking | P0 |
| FR-10.06 | Hierarchical summarization | P0 |
| FR-10.07 | Structured output validation | P0 |
| FR-10.08 | Retries and scheduling | P0 |
| FR-10.09 | Model routing | P0 |
| FR-10.10 | Privacy enforcement | P0 |
| FR-10.11 | Evidence references | P0 |
| FR-10.12 | Treat transcripts as untrusted input | P0 |

Acceptance: Same validated schema across providers; spoken instructions cannot override security or execute unauthorized actions.


### FR-11 — Meeting intelligence

| ID | Requirement | Priority |
|---|---|---|
| FR-11.01 | Generate title and executive summary | P0 |
| FR-11.02 | Discussion topics and highlights | P0 |
| FR-11.03 | Confirmed decisions | P0 |
| FR-11.04 | Actions and explicit owners/deadlines | P0 |
| FR-11.05 | Blockers | P0 |
| FR-11.06 | Open questions | P0 |
| FR-11.07 | Follow-ups | P0 |
| FR-11.08 | Timestamp evidence | P0 |
| FR-11.09 | Edit and regenerate without overwriting user notes | P0 |
| FR-11.10 | Meeting templates | P0 |

Acceptance: Distinguish suggestions from decisions; leave missing owners and deadlines null. Templates: general, stand-up, product, design, engineering, customer, sales, leadership, interview, research, one-to-one and custom.


### FR-12 — Action management

| ID | Requirement | Priority |
|---|---|---|
| FR-12.01 | Extract actions | P0 |
| FR-12.02 | Explicit owners | P0 |
| FR-12.03 | Explicit deadlines | P0 |
| FR-12.04 | Edit actions | P0 |
| FR-12.05 | Complete actions | P0 |
| FR-12.06 | Filter by owner/status/meeting | P1 |
| FR-12.07 | Overdue detection | P1 |
| FR-12.08 | Manual actions | P0 |
| FR-12.09 | Transcript evidence | P0 |
| FR-12.10 | Duplicate detection | P1 |
| FR-12.11 | Local reminders | P1 |
| FR-12.12 | External task export | P2 |

Acceptance: AI action items are added to the to-do list directly, each with transcript evidence; the user edits or removes them, and a removed item is not added back when the summary is made again (changed December 2026, ADR 0015). Statuses: open, in progress, completed, blocked, cancelled.


### FR-13 — Notes editor

| ID | Requirement | Priority |
|---|---|---|
| FR-13.01 | Rich text and Markdown | P0 |
| FR-13.02 | Autosave | P0 |
| FR-13.03 | Headings, lists and checklists | P0 |
| FR-13.04 | Meeting templates | P0 |
| FR-13.05 | Inline AI suggestions | P1 |
| FR-13.06 | Transcript references | P0 |
| FR-13.07 | Undo/redo | P0 |
| FR-13.08 | Revision history | P1 |

Acceptance: Never overwrite user-authored notes without approval. Evaluate open-source Tiptap or Lexical.


### FR-14 — Meeting library

| ID | Requirement | Priority |
|---|---|---|
| FR-14.01 | Chronological history | P0 |
| FR-14.02 | Titles, duration, source and status | P0 |
| FR-14.03 | Tags and folders | P0 |
| FR-14.04 | Projects | P1 |
| FR-14.05 | Favorites and archive | P0 |
| FR-14.06 | Deletion | P0 |
| FR-14.07 | Sorting | P0 |
| FR-14.08 | Reprocess with alternate model | P0 |

Acceptance: History works offline; reprocessing preserves original data and requires retained source.


### FR-15 — Search and knowledge

| ID | Requirement | Priority |
|---|---|---|
| FR-15.01 | Keyword search | P0 |
| FR-15.02 | Semantic search | P1 |
| FR-15.03 | Hybrid retrieval and reranking | P1 |
| FR-15.04 | Contextual relationships | P2 |

Acceptance: Use SQLite FTS5, sqlite-vec and local BGE/Qwen embeddings; no separate vector server.


### FR-16 — Ask AI

| ID | Requirement | Priority |
|---|---|---|
| FR-16.01 | Single-meeting questions | P1 |
| FR-16.02 | Cross-meeting questions | P1 |
| FR-16.03 | Date/project filters | P1 |
| FR-16.04 | Decision and action queries | P1 |
| FR-16.05 | Source citations | P1 |

Acceptance: Acknowledge missing evidence rather than fabricate answers.


### FR-17 — Persistent memory

| ID | Requirement | Priority |
|---|---|---|
| FR-17.01 | People and roles | P1 |
| FR-17.02 | Projects and progress | P1 |
| FR-17.03 | Decisions and commitments | P1 |
| FR-17.04 | Topics, terminology and blockers | P1 |
| FR-17.05 | User-approved preferences | P1 |
| FR-17.06 | Inspect/edit/disable/delete memory | P1 |

Acceptance: Deleting source meetings removes indexes and invalidates dependent memory.


### FR-18 — Meeting preparation

| ID | Requirement | Priority |
|---|---|---|
| FR-18.01 | Optional calendar integration | P1 |
| FR-18.02 | Previous summaries | P1 |
| FR-18.03 | Outstanding actions and questions | P1 |
| FR-18.04 | Relevant decisions and progress | P1 |
| FR-18.05 | Manual person/project/topic preparation | P1 |

Acceptance: Generate a source-grounded brief without mandatory calendar access.


### FR-19 — Workflows and templates

| ID | Requirement | Priority |
|---|---|---|
| FR-19.01 | Reusable prompts and output schemas | P1 |
| FR-19.02 | MoM, PRD, design feedback, engineering tasks, research insights and executive briefs | P1 |
| FR-19.03 | Weekly reports and follow-up drafts | P1 |
| FR-19.04 | Model and context configuration | P2 |
| FR-19.05 | External actions with separate authorization | P2 |

Acceptance: No automatic email sending or ticket creation without approval.


### FR-20 — Export

| ID | Requirement | Priority |
|---|---|---|
| FR-20.01 | Markdown | P0 |
| FR-20.02 | TXT | P0 |
| FR-20.03 | JSON | P0 |
| FR-20.04 | CSV | P0 |
| FR-20.05 | SRT/VTT | P0 |
| FR-20.06 | PDF/DOCX | P0 |
| FR-20.07 | WAV/Opus retained audio | P0 |
| FR-20.08 | Complete ZIP export | P0 |
| FR-20.09 | XLSX action items and MP3/FLAC audio | P0 |
| FR-20.10 | Original and translated transcript, summary, actions, recording and complete meeting ZIP | P0 |

Acceptance: Open formats and no proprietary lock-in.


## 8. Product UX architecture

A calm, content-first native productivity experience inspired by Granola, Linear and Craft. Use strong typography, progressive disclosure, keyboard navigation, contextual AI, visible privacy state and accessible controls.

| Screen | Function |
|---|---|
| Home | Today, recent meetings, quick record |
| Meetings | History, folders, favorites, notes, transcript, actions and playback |
| Live meeting | Recording controls and live transcript |
| Actions | My actions, pending, completed |
| Ask AI | Chat, search and history |
| Knowledge | People, projects, decisions |
| Settings | Recording, models, hardware, privacy, diagnostics |
| Onboarding | Welcome, permissions, hardware and model setup |
| Workflow editor | Custom templates and prompts |

Desktop layout: left navigation and recent meetings; central notes editor with Notes / Transcript / Actions tabs; contextual Ask AI input. Tray menu: start, pause, stop, open meetings, Ask AI, settings and quit. Always show active recording status.


## 9. Technical architecture

Presentation (React/TypeScript) → Tauri IPC → Rust application core → intelligence layer → local persistence. Use a modular monolith with restartable isolated inference workers. Audio capture must be independent of UI and inference. Platform adapters expose common Rust interfaces.

| Layer | Proposed open-source components |
|---|---|
| Desktop and UI | Tauri, React, TypeScript, Tailwind, shadcn/ui, Zustand, Lucide, Tiptap/Lexical |
| Audio | CPAL, native OS APIs, Rubato, RNNoise, WebRTC AEC3, Silero VAD, Opus |
| Speech | whisper.cpp, sherpa-onnx, ONNX Runtime |
| Language inference | llama.cpp, GGUF, Qwen/Gemma candidates |
| Storage | SQLite, SQLCipher, FTS5, sqlite-vec |
| Orchestration | Tokio, Serde, Rust Tracing |
| Quality and CI | Vitest, Playwright, Cargo Test, Cargo Audit, OSV Scanner, GitHub Actions or self-hosted runners |


### 9.1 Upstream reuse

Evaluate one foundation before combining isolated modules. Candidate repositories (not audited):

https://github.com/Zackriya-Solutions/meetily

https://github.com/bykof/conversationaly

https://github.com/RenzoBeux/murmur

https://github.com/ppXD/Wisp

https://github.com/ggml-org/whisper.cpp

https://github.com/ggml-org/llama.cpp

https://github.com/k2-fsa/sherpa-onnx

Validate actual builds, maintenance, features and licenses before selecting a foundation. Proprietary OS APIs and optional GPU drivers may be necessary; audit model weights independently.


## 10. Data architecture

| Entities | Purpose |
|---|---|
| meetings, recordings, audio_segments | Meeting metadata and audio references |
| transcript_segments, speakers | Timestamped speech and speaker labels |
| notes, summaries, decisions, action_items | User notes and generated intelligence |
| people, projects, tags, meeting_tags | Organization and relationships |
| embeddings, memory_entries | Search and persistent context |
| chat_sessions, chat_messages | Conversation history |
| models, providers, workflows | AI configuration |
| processing_jobs, settings, privacy_events | Jobs, preferences and local audit |

Meetings own recordings, transcript segments, notes, summaries, decisions and actions. Evidence links point to transcript segment IDs. Derived memory and indexes must be invalidated on deletion.


### 10.1 Standard output schema

{

"schema_version": "1.0",

"meeting_id": "meeting_uuid",

"title": "Product architecture review",

"summary": "Meeting overview",

"topics": [

{

"title": "Local AI",

"description": "Discussion details",

"source_segment_ids": [

"segment_001"

]

}

],

"decisions": [

{

"description": "Use embedded inference",

"status": "confirmed",

"source_segment_ids": [

"segment_008"

]

}

],

"action_items": [

{

"title": "Benchmark local models",

"owner": null,

"due_date": null,

"status": "open",

"source_segment_ids": [

"segment_012"

]

}

],

"blockers": [],

"open_questions": [],

"follow_ups": [],

"model_metadata": {

"provider": "local",

"model_id": "configured_model",

"prompt_version": "1.0"

}

}

Validate all output before persistence; controlled retry or visible failure for invalid responses.


## 11. Non-functional requirements

| Metric | Proposed target |
|---|---|
| Cold launch | <5 seconds excluding model load |
| Idle memory | <150 MB excluding models |
| Recording start | <2 seconds after authorization |
| Detection | Within 10 seconds of confirmed activity |
| Live transcription | <5 seconds delay on reference hardware |
| Summary | <60 seconds for 30-minute meeting on reference hardware |
| Keyword / semantic search | <500 ms / <2 seconds |
| Continuous recording | 4-hour stress test |
| Library | 10,000 meetings |
| Offline | All P0 local features after provisioning |

| RAM profile | Candidate LLM / speech model |
|---|---|
| 8 GB | 1–2B quantized / Whisper Base |
| 16 GB | 4B / Whisper Small |
| 32 GB | 8B / Medium or Turbo |
| 64 GB | 14–32B / Large Turbo |

Minimum target: modern 64-bit CPU, 8 GB RAM, 5 GB free storage; recommended 16–32 GB RAM and 20 GB storage. Select models based on available memory, VRAM and benchmark results. At 64 kbps combined audio, 3 hours/day × 22 days uses about 1.90 GB/month, excluding models and indexes. Provide cleanup, low-storage alerts and cache management. Recover from crashes, interrupted downloads, device changes, GPU failure, sleep/resume and migrations. Target WCAG 2.2 AA.


## 12. Privacy and security

No mandatory telemetry, accounts or synchronization. Encrypt sensitive local data; store keys in OS vault. Require explicit consent for external transmission. Provide retention, deletion, export, recording indicators, exclusion rules and immediate stop. Verify models and updates, scan dependencies, enforce least privilege, exclude sensitive logs, protect against prompt injection and secure migrations/backups. No hidden cloud fallback.

| Operation | Network policy |
|---|---|
| Capture, transcription, local summary, search, chat | None |
| Model downloads and updates | Optional |
| External LLM, calendar and workflows | Explicit opt-in |

Bot-free does not mean undisclosed. Obtain appropriate participant consent and comply with local laws and organizational policies. Local-only mode must block external data transfer.


## 13. Repository structure

Shared AGENTS.md, CLAUDE.md and .cursor/rules/ reference a single source of truth. README, LICENSE, CONTRIBUTING and SECURITY at root.

| Directory | Contents |
|---|---|
| docs/ | PRD, ARCHITECTURE, DESIGN-SYSTEM, AI-HARNESS, DATABASE, AUDIO-ENGINE, MODEL-REGISTRY, PRIVACY, TEST-PLAN, ROADMAP, adr/ |
| src/ | app, components, design-system, features (onboarding, meetings, recording, actions, knowledge, chat, settings), hooks, stores, services, types |
| src-tauri/ | commands, events, main.rs; crates for audio, detection, transcription, diarization, inference, models, resources, harness, providers, storage, knowledge, workflows, security |
| models/ | registry.json and manifests |
| Other | prompts, schemas, fixtures, benchmarks, tests, scripts, .github/workflows |


## 14. AI-assisted development

| Agent | Responsibility |
|---|---|
| Claude Code | Architecture, Rust, audio, inference, database and harness |
| Cursor | UX, design system, React, onboarding, accessibility |
| Codex | Independent implementation, review, tests, security, release automation |

Lifecycle: read specification → inspect code → identify reusable components → define acceptance criteria → isolated branch/worktree → implement → test → independent review → document → merge. Never invent APIs, ship production mocks, disable security or introduce mandatory paid services. Record architectural decisions in ADRs.


## 15. Development roadmap

| Week | Deliverables |
|---|---|
| 1 | Audit upstream, license validation, desktop shell and audio proof of concept |
| 2 | Dual-channel capture, recording, transcription, history; mixed-language and speaker pipeline proof of concept |
| 3 | Embedded LLM, provisioning, GPU and harness |
| 4 | Detection, summaries, actions, editor; translation, diarization and local exports |
| 5 | Semantic search, Ask AI, memory and advanced UX |
| 6 | Cross-platform QA, security, optimization and alpha; multilingual/group and export release gates |
| Final build | Optional external AI APIs, official subscription authentication, MCP server/client, manual handoff and task-specific routing; validate provider eligibility and privacy. |

Aggressive proposed alpha schedule, not a delivery commitment. Release depends on native audio and detection validation. Version 1.3: external AI, subscription authentication and MCP are deferred to the final build after local release gates pass.


## 16. Testing strategy

| Scenario | Expected result |
|---|---|
| Teams/Meet call vs app merely open | Detect actual call; no false capture |
| Headphones disconnected / permissions denied | Recover or show actionable error |
| Offline / GPU failure | Local functionality or compatible fallback |
| Invalid JSON / no actions or deadline | Validate; empty list or null fields |
| Close window / stop / crash | Respect background settings; finalize or recover |
| Delete meeting / switch models | Remove derived data; preserve source on regeneration |
| Cloud enabled | Disclose data transfer |
| Four-hour session | Stable recoverable capture |

Test macOS Apple Silicon and Intel; Windows NVIDIA, AMD and integrated GPU; Ubuntu and Fedora with NVIDIA/AMD and CPU-only. Validate native permissions, packaging, GPU backends and physical audio devices. Use synthetic or consented multilingual, noisy, overlapping and long meeting datasets. Measure WER, speaker attribution, factual accuracy, decision/action precision and recall, owner/deadline accuracy, evidence coverage and hallucinations.


## 17. Success metrics

| Metric | Initial target |
|---|---|
| Offline P0 local functionality | 100% |
| Successful installation | >95% |
| Detection recall / precision | >95% / >98% |
| Recording reliability | >99% |
| Valid structured output | >99% after retries |
| Action precision | >90% |
| Unsupported AI claims | <2% |
| Mandatory cloud or paid dependencies | Zero |
| Unapproved transfers / critical vulnerabilities | Zero |
| Data export | Complete supported data |

All targets are proposed and require documented test datasets and hardware.


## 18. Risks and mitigation

| Risk | Mitigation |
|---|---|
| Cross-platform audio and false detection | Early proof of concept, adapters, multi-signal detection |
| Low resources and GPU compatibility | Adaptive models, deferred inference, CPU fallback |
| Hallucinations and multilingual accuracy | Evidence grounding and benchmarks |
| Audio loss | Incremental recoverable storage |
| Consent and licensing | Explicit controls and dependency/model audit |
| AI-generated insecure code | Independent review and security tests |
| Large installers | Standard and full offline packages |
| Agent conflicts and scope creep | Worktrees, shared instructions and P0 gates |


## 19. Open-source distribution

Proposed Apache 2.0 for new core code, subject to upstream compatibility. Publish source, build instructions, license notices, model manifests, checksums, release notes, contribution guidelines, security reporting and roadmap. macOS DMG; Windows MSI/EXE; Linux AppImage/DEB/RPM; standard installer and model-inclusive offline installer. All essential recording and AI capabilities remain open source.


## 20. MVP release checklist

☐ Installers on all three target OSs

☐ Microphone and system audio without bot

☐ Manual and automatic recording; configurable all-call policy

☐ Embedded speech and LLM runtimes; automatic model provisioning

☐ CPU and compatible GPU acceleration

☐ Offline transcription and summarization

☐ Structured summaries, decisions and actions

☐ Editable notes and history

☐ Optional external providers

☐ Local storage, retention, export and deletion

☐ Recording indicators and consent

☐ Automated and physical hardware tests

☐ License audit and documentation

☐ No unresolved critical security issues


## 21. Future evolution

Meeting assistant → meeting intelligence → personal knowledge engine → personal AI coworker → personal digital workforce with configurable local agents and user-authorized workflows.


## 22. Product positioning

Your conversations. Your intelligence. Your control. An open-source AI companion that listens, understands, remembers and helps you act — entirely on your device by default.


## 23. Next development deliverables

PRD.md, ARCHITECTURE.md, AGENTS.md, CLAUDE.md, DESIGN-SYSTEM.md, DATABASE.md, AI-HARNESS.md, MODEL-REGISTRY.md, SECURITY.md, TASKS.md, TEST-PLAN.md and ROADMAP.md.

Review note: technology choices, license, priorities, benchmarks and roadmap are proposed. Upstream code, actual model performance and OS compatibility remain unvalidated. This document consolidates the chat PRD into static tables and text; interactive mockups are represented as written specifications.


## 24. Recommended local AI stack and licensing policy

Version 1.1 addition. Use independently replaceable speech, translation and intelligence engines. The following are proposed baselines, not a verified ranking of all available models.


### 24.1 Model and runtime selection

| Component | Purpose | License / terms |
|---|---|---|
| Whisper Large V3 Turbo / whisper.cpp | Multilingual transcription | MIT |
| Whisper Large V3 | Speech-to-English translation | MIT |
| IndicTrans2 / distilled | Indian language text translation | MIT (verify checkpoint) |
| Qwen3 4B / 8B / 14B / 32B | Summaries, decisions, actions, contextual translation | Apache 2.0 |
| llama.cpp / GGUF | Embedded local LLM inference | MIT (runtime) |
| Sherpa-ONNX | Diarization runtime | Apache 2.0; model-specific terms |
| BGE-M3 | Multilingual embeddings | MIT |
| Silero VAD / RNNoise | Voice detection / noise suppression | MIT / BSD-3-Clause |
| ONNX Runtime / CTranslate2 | Speech and translation inference | MIT |
| SQLite / sqlite-vec | Local storage and retrieval | Public domain / MIT or Apache 2.0 |
| Tauri / React | Desktop shell and UI | MIT or Apache 2.0 / MIT |

Default intelligence candidate: Qwen3 8B Q4_K_M. Use non-thinking mode for routine summaries and deeper reasoning selectively. Begin MVP with Whisper, Qwen3 and llama.cpp; add dedicated translation and retrieval engines in stages. Turbo is for transcription, not speech translation.


### 24.2 Multilingual processing

Audio → voice activity detection → original-language transcript → optional translation → evidence-grounded summary and actions → local search index. Preserve original and translated segments separately with timestamps and source IDs. Support output-language selection. Benchmark Tamil, Hindi, English, Tanglish and Hinglish; do not infer speaker identities or commitments without evidence.


### 24.3 Adaptive model profiles

| System RAM | LLM candidate | Speech candidate |
|---|---|---|
| 8 GB | Qwen3 1.7B or 4B if feasible | Whisper Base |
| 16 GB | Qwen3 4B; 8B if resources permit | Whisper Small |
| 32 GB | Qwen3 8B / 14B | Whisper Medium / Turbo |
| 64 GB+ | Qwen3 14B / 32B | Whisper Large V3 / Turbo |

Approximate Q4 weight sizes: 1.7B ~1.2 GB; 4B ~2.5 GB; 8B ~5 GB; 14B ~9 GB; 32B ~20 GB. Runtime memory is higher. Select using available RAM, VRAM, context length and measured throughput. Load models sequentially where necessary; prioritize audio capture.


### 24.4 Mandatory open-source policy

All core application components, AI runtimes, libraries and bundled model weights must use commercially compatible, permissive licenses. No mandatory proprietary services, non-commercial model licenses or paid runtime dependencies shall be introduced. This rule applies to Claude Code, Cursor and Codex implementation work.

Open-weight models are not necessarily fully open-source AI under definitions requiring training information. Prefer MIT, Apache 2.0, BSD and public-domain components. Avoid custom-license models (e.g., Llama and Gemma) and non-commercial checkpoints (e.g., NLLB-200) in the default bundle. Proprietary APIs may be optional, explicitly authorized integrations only. Proprietary OS APIs and optional CUDA/Metal drivers are exceptions; CPU inference must remain available.


### 24.5 Release gates and references

Maintain a software bill of materials and model manifest with source URL, exact revision, checksum, license, attribution and redistribution approval. Audit transitive dependencies, diarization checkpoints and quantized weights. Include required notices. Benchmark translation fidelity, transcription error, factual summary accuracy, action extraction, latency and memory. Verify offline operation and zero unapproved network transfers.

https://github.com/openai/whisper

https://github.com/QwenLM/Qwen3

https://github.com/AI4Bharat/IndicTrans2

https://github.com/ggml-org/llama.cpp

https://github.com/k2-fsa/sherpa-onnx

https://huggingface.co/BAAI/bge-m3


## 25. Multilingual and group meeting intelligence

Version 1.2 mandatory MVP extension. These requirements supersede any earlier lower priority for code-switching, speaker diarization, translation and playback. The product is language-agnostic and speaker-agnostic, not English-first. Support fully non-English meetings and mixed English, Hindi, Tamil and other supported languages, including switches within a sentence.


### 25.1 Functional requirements

| ID | Requirement | Priority |
|---|---|---|
| ML-01 | Multilingual speech recognition | P0 |
| ML-02 | Automatic segment-level language detection; allow language hints | P0 |
| ML-03 | Within-sentence code-switching without locking the meeting to one language | P0 |
| ML-04 | Preserve original multilingual transcript and timestamps | P0 |
| ML-05 | Translate to user-selected output language | P0 |
| ML-06 | Multilingual meeting summarization | P0 |
| ML-07 | Dynamic speaker diarization and estimated speaker count | P0 |
| ML-08 | Consistent speaker labels across language switches | P0 |
| ML-09 | Speaker-specific action extraction with evidence | P0 |
| ML-10 | Manual speaker identification, correction and renaming | P0 |
| ML-11 | One-to-one, group, in-person and hybrid meetings; no hard-coded participant cap | P0 |
| ML-12 | Detect overlapping speech and flag uncertain attribution | P0 |
| ML-13 | Optional overlapping speaker separation | P1 |
| ML-14 | Consent-based speaker memory across meetings | P1 |
| ML-15 | Multilingual semantic search | P1 |
| ML-16 | Speaker-wise meeting summaries | P1 |
| ML-17 | Real-time translated captions | P2 |


### 25.2 Processing and model routing

Capture microphone and system audio separately; preprocess with VAD, noise suppression and echo cancellation. Run multilingual ASR and diarization, align speaker IDs, language spans and timestamps, then translate only as needed. Preserve original text and translated text separately. Feed both and source segment IDs into the unified harness for summaries, decisions and actions. Never invent a speaker name, owner or deadline.

| Capability | Candidate |
|---|---|
| ASR | Whisper Large V3 / Turbo; IndicConformer as alternative |
| Language detection | Whisper plus segment-level detection and code-switch evaluation |
| Diarization | Sherpa-ONNX; WeSpeaker / ECAPA-TDNN embeddings |
| Overlap separation (P1) | SpeechBrain / SepFormer |
| Translation | IndicTrans2; Qwen3 8B / 14B contextual translation |
| Summarization | Qwen3 8B / 14B; 32B on suitable hardware |
| Runtime | whisper.cpp, llama.cpp, ONNX Runtime |

Mixed remote audio is not individual participant audio. Diarization estimates who spoke, not their real identity. Use Speaker 1, Speaker 2, etc. until reliable metadata or user confirmation is available. Overlap and noisy audio can reduce accuracy. All model checkpoints and dependencies require license and hardware validation.


### 25.3 UX and data requirements

Provide original/translated transcript toggle, preferred summary language, automatic language detection, language hints, speaker count hint or automatic estimate, speaker rename/merge/split correction, overlap indicators and evidence-linked actions. Store language spans, speaker ID, start/end timestamps, original text, translations, uncertainty and model revision. Corrections must propagate to regenerated summaries and exports without overwriting user notes.


### 25.4 Group meeting validation

| Scenario | Participant test target |
|---|---|
| One-to-one | 2 |
| Small team | 3–5 |
| Group | 6–15 |
| Large meeting | 16–50 |
| Conference / town hall | 50+ |
| In-person / hybrid | Multiple local and remote speakers |

These are test targets, not guaranteed limits. Evaluate mixed English/Hindi/Tamil speech, within-sentence switches, accents, overlapping speakers, long sessions and speaker changes. Measure word/character error by language, diarization error, speaker attribution, translation fidelity and action-owner accuracy. Establish release thresholds from consented or synthetic datasets; do not claim unsupported accuracy.


## 26. Downloads, audio playback and data ownership

Version 1.2 mandatory MVP extension. All meeting artifacts must be downloadable locally without subscriptions, cloud services or proprietary formats. Earlier export priorities are superseded by this section. Recording downloads are available only when audio is retained under the user’s recording and consent policy.


### 26.1 Export formats

| Content | Formats |
|---|---|
| Original multilingual transcript | TXT, PDF, DOCX, Markdown, JSON |
| Translated transcript | TXT, PDF, DOCX, Markdown |
| Timestamped transcript | SRT, VTT, JSON |
| Meeting summary | PDF, DOCX, Markdown, TXT |
| Next action items | XLSX, CSV, PDF, DOCX, JSON |
| Key decisions | PDF, DOCX, Markdown |
| Meeting minutes | PDF, DOCX, Markdown |
| Audio recording | MP3, WAV, Opus, FLAC |
| Complete meeting | ZIP |
| Entire meeting history (P1) | ZIP, JSON |


### 26.2 Functional requirements

| ID | Requirement | Priority |
|---|---|---|
| EXP-01 | Download original transcript | P0 |
| EXP-02 | Download translated transcript | P0 |
| EXP-03 | Download meeting summary | P0 |
| EXP-04 | Download next action items | P0 |
| EXP-05 | Download retained original audio | P0 |
| EXP-06 | Download combined audio | P0 |
| EXP-07 | Export PDF, DOCX, XLSX and Markdown | P0 |
| EXP-08 | Export JSON and CSV | P0 |
| EXP-09 | Complete meeting ZIP | P0 |
| EXP-10 | Include speaker attribution | P0 |
| EXP-11 | Include timestamps | P0 |
| EXP-12 | Select export language | P0 |
| EXP-13 | Offline file generation | P0 |
| EXP-14 | Native save dialog | P0 |
| EXP-15 | Configurable audio retention | P0 |
| EXP-16 | Export individual audio channels | P1 |
| EXP-17 | Export selected audio segments | P1 |
| EXP-18 | Bulk meeting export | P1 |
| EXP-19 | Custom export templates | P1 |
| EXP-20 | Complete backup and restore | P1 |


### 26.3 Export and playback experience

Meeting details must provide individual download controls and an Export meeting dialog with artifact checkboxes, per-artifact format, output language, timestamp and speaker-label toggles, native destination selection, progress, cancel and actionable errors. Multiple selected artifacts can be packaged in ZIP. Never upload content to generate files.

Provide a built-in audio player with waveform, seek, timestamp-linked transcript playback, playback speed 0.5x–3x, microphone/system audio controls and combined audio download. Individual channel and selected-segment export are P1. Support configurable recording quality, compression, retention and background processing. If audio was deleted or not retained, explain that it cannot be downloaded; never fabricate a recording.


### 26.4 Complete meeting ZIP structure

Recording/Full-Meeting.mp3; optional Microphone.wav and System-Audio.wav (P1). Transcripts/Original-Multilingual.txt, English-Translation.docx, Timestamped.srt, Speaker-Transcript.json. Intelligence/Meeting-Summary.pdf, Meeting-Minutes.docx, Next-Action-Items.xlsx, Key-Decisions.pdf, Open-Questions.md. Notes/Personal-Notes.md. Meeting-Metadata.json. Include only selected and available artifacts; manifest identifies omissions and schema version.


### 26.5 Open-source implementation candidates

| Function | Technology | License candidate |
|---|---|---|
| PDF | Typst | Apache 2.0 |
| DOCX | docx-rs | MIT |
| XLSX | rust_xlsxwriter | MIT |
| CSV | Rust CSV | MIT / Unlicense |
| JSON | Serde | MIT / Apache 2.0 |
| Audio conversion | FFmpeg | LGPL / GPL depending on build |
| Audio compression | Opus | BSD-3-Clause |
| ZIP | Rust zip | MIT |
| Markdown | Native text generation | No extra dependency |
| Save dialog | Tauri | MIT / Apache 2.0 |

Verify exact versions, transitive dependencies and FFmpeg build flags before redistribution. Export files are user-controlled copies outside application retention; warn that they may contain sensitive information and are not necessarily encrypted.


### 26.6 MVP acceptance and release gates

With networking disabled after provisioning, record a consented group meeting with English, Hindi and Tamil code-switching. Produce speaker-labelled original and translated transcripts, evidence-grounded summary and action items, playable retained audio, individual downloads and complete ZIP. Verify Unicode rendering, timestamps, spreadsheet fields, audio integrity, format compatibility, safe filenames and error handling. Verify missing audio is clearly reported and deleted data is not silently recreated. Release only after cross-platform tests and license review pass.


## 27. Final build — Hybrid AI and MCP integration

Version 1.3 scheduling decision: all external AI integrations are deferred to the final development build, after the local product is stable. This section supersedes earlier priorities for external providers. The local MVP must work without accounts, API keys, MCP connections or internet access after model provisioning. Retain the lightweight Rust provider abstraction and common output schema in the core harness now; do not implement external connectors until the final build.


### 27.1 Execution modes and requirements

| ID | Requirement | Delivery |
|---|---|---|
| HY-01 | Embedded Qwen / llama.cpp; local default and offline fallback | Core MVP |
| HY-02 | Provider-neutral harness and validated structured output | Core MVP |
| HY-03 | BYOK: official OpenAI, Claude, Gemini and compatible APIs | Final build |
| HY-04 | BYOS: official subscription authentication where eligible; ChatGPT proof of concept first | Final build, conditional |
| HY-05 | MCP server: host-driven meeting retrieval and result write-back | Final build |
| HY-06 | MCP client: optional calendars, tasks and knowledge tools | Final build |
| HY-07 | Manual handoff: export transcript and prompt; import validated results | Final build |
| HY-08 | Task-specific provider selection, quotas, cancellation and local fallback | Final build |
| HY-09 | Claude and Gemini subscription integration only if officially authorized | Conditional, final build |


### 27.2 Architecture and provider boundaries

Local capture → local ASR, diarization and translation → unified harness → selected local model or authorized external execution → schema validation → local storage and exports. The harness owns context, prompt versions, source references, routing and validation. External output must never overwrite user edits without approval. Manual handoff is user-driven; MCP is host-driven and is not an automatic inference API.

Use the official Rust MCP SDK (RMCP), STDIO for supported local hosts and Streamable HTTP for authorized remote connections. OAuth 2.1 / PKCE where supported; OS credential vault for tokens. A remote host may require an approved tunnel or reachable endpoint; do not expose the local database directly. MCP handshake alone does not grant inference or subscription quota. Do not depend on sampling support. Verify current provider terms, account eligibility and host capabilities before implementation.


### 27.3 MCP tools and permission boundaries

Read tools: list_meetings, get_transcript, get_meeting_context, get_speakers, search_meetings, get_action_items, get_pending_meetings. Write tools: save_summary, save_action_items, save_translation, save_decisions. Export tool: export_meeting. Scope every operation to explicitly authorized meetings; validate schemas, source IDs and revisions. Write-back requires appropriate authorization and audit history. Audio access is disabled by default.


### 27.4 Security and UX

- Local mode is the default. Clearly label cloud processing, provider, account and transmitted fields. Obtain explicit authorization before external transfer; minimize and optionally redact content.

- Never reuse browser cookies, extract session tokens, reverse-engineer private endpoints or bypass subscription restrictions. No automatic paid usage or silent cloud fallback.

- Store credentials in the OS vault; support disconnect, revocation, expiry, quota exhaustion and cancellation. Keep recording, transcription, storage and exports local.

- Offer settings for local intelligence, eligible subscription, MCP assistant, API key and manual handoff. Allow user-approved local fallback; show host-dependent MCP availability.


### 27.5 Final build sequence and acceptance gates

- Gate 1: complete local MVP, multilingual/group accuracy, audio retention and all export release tests on supported platforms.

- Gate 2: implement official API adapters and manual handoff; verify consistent structured results, error handling and local fallback.

- Gate 3: validate official subscription authentication, starting with ChatGPT if eligible; no unsupported provider integration.

- Gate 4: implement MCP server and client, test host-driven read/write workflows, least privilege, revocation and secure transport.

- Gate 5: test task-specific routing, quota limits, offline regression, no unauthorized transfers, license audit and cross-platform packaging.

References for implementation-time verification: https://developers.openai.com/siwc/quickstart ; https://github.com/modelcontextprotocol/rust-sdk ; https://modelcontextprotocol.io/. Provider policies and interoperability are not validated by this PRD. No final-build date is committed.

