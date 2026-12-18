# ADR 0003: Call audio, speaker labels and the speech-engine worker

- Status: accepted (v0.3.0)
- Date: 2026-12-18

## Context

M2 needs both sides of a call without joining it as a bot (FR-03.02/03.03),
speaker labels (FR-06.10, ML-07), voice detection (FR-03.07), live
transcription (FR-06.02) and isolation of native inference (FR-07.07). Code
and bundled weights must be permissively licensed (PRD §24.4).

## Decisions

### Call audio through cpal loopback

cpal 0.18 opens an *output* device as an input stream: Core Audio process taps
on macOS 14.6+ (`CATapDescription` + private aggregate device, permission
string `NSAudioCaptureUsageDescription`), WASAPI loopback on Windows, and the
PipeWire/Pulse "monitor" source on Linux. This avoids ScreenCaptureKit's
screen-recording permission and an Objective-C bridge, and keeps one capture
code path. The microphone and the call are written as two mono WAV files on
one meeting clock (active, unpaused wall time; gaps after a device change are
padded with silence) so they stay aligned. The microphone is required; call
audio is best effort and the reason is shown when it is unavailable.

### Echo instead of acoustic echo cancellation (for now)

Without headphones the microphone hears the call. Rather than AEC on the live
stream, the final pass drops microphone lines that overlap a call line in
time (±300 ms) with ≥ 60 % word overlap (`merge::is_echo`). It is
script-agnostic and cannot remove real speech that differs from the call.
True AEC (WebRTC AEC3) stays on the roadmap for noisy rooms.

### Voice detection: whisper.cpp's built-in Silero VAD

`ggml-silero-v6.2.0.bin` (MIT, 0.9 MB) passed to `FullParams::set_vad_model_path`.
No extra runtime; skips silence and music before decoding.

### Speaker labels: sherpa-onnx (Apache-2.0)

pyannote segmentation 3.0 (MIT, CNRS) finds turns; 3D-Speaker CAM++ VoxCeleb
embeddings (Apache-2.0) cluster them (cosine threshold 0.7, unlimited
speakers unless the user gives a count). Pure-Rust alternatives were not
mature; pyannote-audio itself needs Python. The crate links ONNX Runtime
statically. Each channel is diarized separately, so a call speaker and a
person in the room are never merged. Labels stay "Speaker N" (by first
appearance) until the user names them. Lines take the speaker who talks most
during them; a second speaker covering ≥ 30 % flags `overlap`. Line starts are
snapped to the first voice turn inside the line because Whisper stretches
starts over preceding silence.

Tested on a synthetic (text-to-speech) three-voice meeting: all 7 turn
boundaries and 3 speakers found, but two lines of one voice were clustered
with another at every threshold (0.4–0.8) and with all three embedding models
tried (CAM++ VoxCeleb chosen for size). A single voice stays one speaker.
Merge and reassign in the transcript exist for exactly these mistakes; real
voices still need measuring.

### Restartable worker process

The Wisp executable re-runs itself with `--wisp-worker` and speaks JSON lines
on stdin/stdout (`Transcribe { model, audio, fromMs, toMs, options }`,
`Diarize { … }` → `progress*`, then a result or `error`). Cancel = kill. A
crash ends only the worker; the job is retried once, then marked failed with a
plain message. The worker reads requests on a separate thread and exits as
soon as Wisp's end of the pipe closes, so it never outlives the app. On Unix its
replies go to a private duplicate of stdout while fd 1 points at stderr, so
native-library prints cannot corrupt the protocol. Memory is returned when the worker exits after each job. Live
transcription uses its own worker that keeps the model loaded between chunks.

### Live transcription

Every 4 s, for each channel with ≥ 12 s of new flushed audio, the live worker
decodes `[cursor, end − 0.3 s)`, commits segments that end ≥ 2 s before the
window end and moves the cursor to the last committed end (silence advances
the cursor; a 30 s window without a break is committed whole). Lines are
stored with `model_revision = live:<model>` and replaced by the final pass.
Default on with ≥ 15 GiB RAM.

## Consequences

- One more permission prompt on macOS (system audio), explained in onboarding
  with a link to the right System Settings pane.
- The app binary grows by ONNX Runtime (~20 MB).
- Windows and Linux call capture use the same code but are not yet verified on
  real hardware.
