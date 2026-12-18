# ADR 0002: Local transcription with whisper.cpp and on-demand, pinned models

- Status: accepted
- Date: 2026-12-18
- PRD: FR-06, FR-07.05/07.08/07.15/07.17, ML-01..04, §24.4–24.5, §27

## Context

Wisp must transcribe meetings on the device, in many languages (code-switched
Tamil/Hindi/English included), without accounts or hidden network use, and
without ever disturbing capture. Model weights must carry permissive licenses.

## Decision

1. **Engine: whisper.cpp through `whisper-rs` 0.16** (Unlicense bindings, MIT
   engine), statically linked. Metal acceleration on macOS; CPU elsewhere for
   now. Built with CMake, so CMake is a build prerequisite.
2. **Audio path:** transcription reads the finished WAV after stop, resamples
   to 16 kHz mono with Rubato's FFT resampler (MIT), and runs on a dedicated
   worker thread. It never touches the capture thread.
3. **Jobs are persistent** (`processing_jobs`): queued on stop when
   `transcription.auto` is on (default) or from the Transcript tab; one worker
   processes them in order; jobs left running by a crash are re-queued at start.
   The model is loaded per job and dropped afterwards.
4. **Models are downloaded on demand, not bundled.** The installer stays small
   and users pick a size that suits their hardware. `models/registry.json` is
   compiled into the app; every entry pins a Hugging Face revision, exact size,
   SHA-256 and license. Downloads resume with HTTP Range, hash every byte, and
   only rename `<file>.part` into place when the hash matches; a mismatch
   deletes the partial file. Downloads start only from an explicit click and
   are logged in the privacy log. Initial set (all MIT, OpenAI Whisper weights
   converted by whisper.cpp): Base (8 GB RAM tier), Small (16 GB), Large v3
   Turbo q5_0 (32 GB). The recommendation is the largest tier that fits RAM.
5. **Original language is kept** (`translate = false`); language is
   auto-detected unless the user sets a hint. Non-speech annotations such as
   `[BLANK_AUDIO]` are dropped rather than stored as words (never invent
   evidence). Mean token probability is stored as segment confidence and
   segments under 0.5 are shown as uncertain.

## Consequences

- A native crash inside whisper.cpp would end the app process; capture data is
  already safe on disk, but the follow-up is to move inference into a
  restartable worker process (FR-07.07).
- `whisper-rs` 0.16's `set_abort_callback_safe` boxes the closure as
  `Box<dyn FnMut>` and then casts the pointer back to the concrete closure type,
  so whisper reads garbage and aborts encoding at random ("failed to encode",
  error -6). Wisp uses the raw `set_abort_callback` with a pointer to an
  `Arc<AtomicBool>` instead. Re-check when upgrading `whisper-rs`.
- Native code must target the bundle's minimum macOS (12.3);
  `src-tauri/.cargo/config.toml` sets `MACOSX_DEPLOYMENT_TARGET`.
- Hugging Face is the only network endpoint. Mirrors or a bundled default model
  can be added later without changing the verification scheme.

## Alternatives considered

- **Bundling a model in the installer:** simplest first run, but adds 150–500 MB
  to every download and fixes one size for every machine. Revisit for an
  offline installer.
- **ONNX Runtime / CTranslate2 (faster-whisper):** good accuracy, but needs a
  Python or larger native runtime; whisper.cpp is a single static C++ library
  with Metal/CUDA/Vulkan backends.
- **OS speech APIs (Apple Speech, Windows Speech):** not cross-platform, weaker
  multilingual and code-switching support, and some send audio to servers.
