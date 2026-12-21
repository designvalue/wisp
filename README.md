# Wisp

**Your conversations. Your intelligence. Your control.**

Built by [Design Value](https://designvalue.co).

Wisp is an open-source, local-first AI meeting companion for macOS, Windows and
Linux. It records your meetings without joining them as a bot, keeps the audio
on your device, transcribes it with a local speech model, and summarizes it
with an embedded local language model. No account, subscription, telemetry
or cloud, unless you choose to use your own AI provider.

> **Status: alpha (v0.8).** Recording your microphone and the call audio (no
> bot) as two channels, local transcription with voice detection and speaker
> labels (whisper.cpp + sherpa-onnx, multilingual), a live draft while
> recording, on-device summaries, decisions and suggested action items linked
> to the exact transcript lines (llama.cpp + Qwen3, shown as Wisp AI), meeting
> detection, exports (PDF, Word, Excel, Markdown, subtitles, audio, ZIP),
> translation, search by words and meaning, Ask AI, memory and meeting
> preparation. New in v0.7: the database and recordings are encrypted on the
> device (key in the system keychain, with a recovery key), a security review,
> a license audit and a macOS disk image. New in v0.8: optional cloud AI with
your own key (Claude, OpenAI, Gemini, compatible) or ChatGPT plan, approved
per meeting and never with audio; a copy-and-paste handoff to any AI tool; and
an MCP server so local AI apps can read meetings you share. Windows and Linux packages are built
> by CI but not yet tested on hardware; builds are not signed yet. See
> [docs/ROADMAP.md](docs/ROADMAP.md).

## Run it

Prerequisites: [Rust](https://rustup.rs) (stable), Node 20+, pnpm,
[CMake](https://cmake.org/download/) 3.x+ and a C++ toolchain (Xcode Command
Line Tools on macOS) to build whisper.cpp. On Linux, also the
[Tauri system dependencies](https://tauri.app/start/prerequisites/).

```bash
pnpm install
pnpm tauri dev
```

On macOS the first recording asks for microphone access. To transcribe, open
**Settings → Transcription** and download a speech model (one time). For
summaries, download a model in **Settings → Wisp AI**. The first build also
compiles the `wisp-llm` engine, which takes a few extra minutes.

To build an installer: `pnpm tauri build` (DMG on macOS; MSI on Windows;
AppImage, DEB and RPM on Linux). `scripts/build-offline.sh` builds one with
the models included, for computers without internet.

## Test

```bash
pnpm test && pnpm typecheck
(cd src-tauri && cargo test --workspace)
python3 scripts/licenses.py --check
```

Release checklist: [docs/TEST-PLAN.md](docs/TEST-PLAN.md).

## Documentation

- [Product requirements](docs/PRD.md)
- [Architecture](docs/ARCHITECTURE.md) · [Database](docs/DATABASE.md) · [Audio engine](docs/AUDIO-ENGINE.md)
- [Roadmap](docs/ROADMAP.md) · [Tasks](docs/TASKS.md) · [Decisions](docs/adr/)
- [Contributing](CONTRIBUTING.md) · [Security](SECURITY.md)
- [Website](website/README.md): the one-page marketing site and how to publish it

## Consent

Bot-free does not mean undisclosed. Tell participants when you record, and
follow local law and your organization’s policies.

## License

Apache-2.0. See [LICENSE](LICENSE) and [NOTICE](NOTICE).

Wisp is designed and built by [Design Value](https://designvalue.co).
