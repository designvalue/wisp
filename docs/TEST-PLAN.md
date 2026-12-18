# Test plan

How Wisp is tested before a release (PRD §16, §20). Status as of v0.7.0.
✅ verified · 🟡 partly / by its parts · ⬜ not yet (needs that hardware or setup)

## 1. Automated (every change, CI on macOS, Windows, Linux)

| Suite | Command | What it covers |
|---|---|---|
| Rust | `cd src-tauri && cargo test --workspace` | storage + migrations + encryption, audio sealing, transcription loading/merge, LLM harness (validation, evidence, citations, memory), exports, model registry |
| Lint | `cargo clippy --workspace --all-targets -- -D warnings` | |
| Frontend | `pnpm typecheck && pnpm test` | UI logic, changelog/version agreement |
| Licenses | `python3 scripts/licenses.py --check` | every shipped crate, JS package and model is permissive (MPL-2.0 allowed unmodified) |
| Advisories | `cargo audit`, `pnpm audit --prod` | known vulnerabilities (CI) |

CI (`.github/workflows/ci.yml`) runs once the repository is on GitHub; until
then only the macOS column has run.

## 2. Platforms and hardware (PRD §16)

| Platform | Build | Mic | Call audio | Detection | GPU | Encryption + keychain |
|---|---|---|---|---|---|---|
| macOS Apple Silicon (M4, 16 GB, macOS 27) | ✅ | ✅ | ✅ (Teams call) | ✅ Teams | ✅ Metal | ✅ |
| macOS Intel | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ CPU | ⬜ |
| Windows + NVIDIA / AMD / integrated | ⬜ CI build only | ⬜ | ⬜ | ⬜ | ⬜ CPU today | ⬜ Credential Manager |
| Ubuntu 22.04 / Fedora, NVIDIA / AMD / CPU | ⬜ CI build only | ⬜ | ⬜ | ⬜ | ⬜ CPU today | ⬜ Secret Service; file fallback |

## 3. Edge cases (PRD §16)

| Case | Expected | Status |
|---|---|---|
| Teams/Meet call vs app merely open | Detect the call only; never capture because an app is open | ✅ Teams on macOS; ⬜ browsers, Windows, Linux |
| Headphones disconnected / default device changes | Recording continues in the same file | 🟡 code path tested; needs a manual unplug test |
| Permission denied (mic / system audio) | Actionable error with a link to settings | ✅ macOS |
| Offline | Everything except model downloads works | ✅ (no network calls in core) |
| GPU failure | CPU fallback | 🟡 `WISP_NO_GPU=1` path |
| Invalid JSON from the model / no actions / no deadline | Retry, then validate; empty list or null | ✅ unit tests |
| Close window / quit while recording | Window hides to tray; quit finalizes the recording | ✅ |
| Crash mid-recording | Audio up to the last second recovered on next launch | 🟡 recovery tested with plain and sealed readers; kill test manual |
| Delete meeting | Audio, transcript, indexes, vectors removed; memory invalidated | ✅ |
| Switch models / regenerate | Source transcript kept; derived data replaced | ✅ |
| Cloud enabled | Disclose transfer | n/a (no cloud until the final build) |
| Four-hour session | Stable, recoverable capture | ⬜ long-run test |
| Upgrade from 0.6 (plaintext data) | Database and recordings encrypted, nothing lost | ✅ real data, 3 meetings / 5 recordings |
| Keychain item missing while data is encrypted | Explain and quit; never make a new key | 🟡 logic reviewed; manual test with a test account |
| Wrong key / damaged audio file | Clear error, no crash, nothing overwritten | ✅ unit tests |

## 4. Quality (PRD §17)

Measured on synthetic or consented recordings only. Targets are proposed.

| Metric | Target | Status |
|---|---|---|
| WER per language (en, hi, ta, …) | report | ⬜ needs a consented dataset |
| Speaker attribution | report | 🟡 spot checks |
| Valid structured output | >99% after retries | 🟡 harness retries + validation; no large run yet |
| Action precision | >90% | ⬜ |
| Unsupported AI claims | <2% | 🟡 evidence and citation checks enforce it structurally |
| Detection recall / precision | >95% / >98% | ⬜ needs a labelled set of calls |

## 5. Release gates (PRD §20)

- [x] Microphone and call audio without a bot (macOS)
- [x] Manual and automatic recording
- [x] Embedded speech and LLM runtimes; models downloaded on request and checked
- [x] Offline transcription and summarization
- [x] Structured summaries, decisions and actions with evidence
- [x] Local storage (encrypted), retention, export and deletion
- [x] Recording indicators and consent reminders
- [x] License audit and notices (`THIRD_PARTY_NOTICES.md`, Settings → About)
- [x] No unresolved critical security issues (see SECURITY.md)
- [ ] Installers on all three OSs (macOS DMG built; Windows/Linux via CI, untested)
- [ ] Physical hardware tests beyond one Mac (section 2)
- [ ] Optional external providers (final build)
