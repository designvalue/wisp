# Audio engine (`wisp-audio`)

## Today

- **Two sources** (`Source::Microphone`, `Source::System`), each a `Recorder`
  writing its own mono 16-bit PCM WAV at the device's native rate with `hound`;
  header flushed every second for crash safety.
- **Microphone** via CPAL 0.18 (Core Audio / WASAPI / ALSA·PulseAudio·PipeWire).
  Monitor devices are hidden from the microphone list.
- **Call (system) audio** via CPAL loopback: macOS 14.6+ Core Audio process
  tap on the default output (needs `NSAudioCaptureUsageDescription`, asks once),
  Windows WASAPI loopback, Linux PipeWire/Pulse monitor source.
  `system_audio_support()` says whether and why not. See ADR 0003.
- Any sample format → f32, **downmixed to mono**; RMS and peak per buffer via
  `Recorder::levels()` (plus `reconnects`, `reconnecting`); UI meters use a
  −60…0 dB scale.
- **Meeting clock:** active (unpaused) wall time. Pause drops buffers, so
  `recordedMs` excludes paused time. Gaps > 400 ms (device change) are padded
  with silence so channels stay aligned.
- **Device recovery:** stream errors reopen the device every second; the
  chosen mic falls back to the default if it is gone; when following the
  default, a new default is picked up within 2 s. A linear resampler converts
  a new device's rate to the file's rate.
- `RecorderConfig { output_path: None }` meters without writing (audio tests).
- Smoke tests: `cargo run -p wisp-audio --example record -- /tmp/t.wav 3`
  and `… -- /tmp/sys.wav 5 system` (play something meanwhile).

Verified on macOS (Apple Silicon): 48 kHz capture from the built-in mic and
from "MacBook Pro Speakers" via process tap.

## Next

| Item | PRD | Notes |
|---|---|---|
| Verify Windows / Linux call capture | FR-03.02 | Same code path, needs hardware runs |
| Noise suppression / AEC | FR-03.08/09 | AEC: WebRTC AEC3 (`sonora`, BSD-3) runs on the finished microphone track with the call track as reference (`wisp-audio/src/echo.rs`); transcripts also drop echo lines (ADR 0003). Noise suppression: not yet |
| Compression | FR-03.13 | Opus for retained audio |
