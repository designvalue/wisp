//! Audio capture for Wisp.
//!
//! A `Recorder` captures one **source** — the microphone, or system playback
//! (what the other people on a call sound like) — into a mono 16-bit WAV at
//! the device's native rate. A meeting runs one recorder per source; both
//! count from the same start time (`RecorderConfig::clock`) and the writer
//! pads silence for any gap, so the files stay aligned on a common clock
//! (FR-03.03). That matters for more than playback: the call track is the
//! reference the echo canceller uses on the microphone track.
//!
//! System playback uses CPAL loopback: Core Audio process taps on macOS 14.6+
//! (asks for "capture audio from other apps", no screen recording), WASAPI
//! loopback on Windows, and a PipeWire/PulseAudio "monitor" input on Linux.
//!
//! Design rules from the PRD:
//! - Capture is independent of UI and inference: it runs on its own thread
//!   and the realtime callback never blocks (it drops chunks rather than wait).
//! - The file is flushed every second (a sealed chunk, or the WAV header) so a crash leaves a playable file
//!   (FR-03.14 crash recovery).
//! - Device changes are recovered (FR-03.05): if the device disappears, or the
//!   system default changes while following the default, the stream is
//!   re-opened on the current device and recording continues in the same file.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TrySendError};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, SizedSample};
use serde::{Deserialize, Serialize};

pub mod devices;
pub mod echo;
pub mod level;
pub mod resample;

#[derive(Debug, thiserror::Error)]
pub enum AudioError {
    #[error("no microphone found")]
    NoInputDevice,
    #[error("no audio output device found to capture system audio from")]
    NoOutputDevice,
    #[error("microphone '{0}' is not available")]
    DeviceNotFound(String),
    #[error("access was denied by the operating system")]
    PermissionDenied,
    #[error("system audio capture is not available: {0}")]
    SystemAudioUnsupported(String),
    #[error("unsupported sample format {0:?}")]
    UnsupportedFormat(SampleFormat),
    #[error("audio device error: {0}")]
    Device(String),
    #[error("could not write audio file: {0}")]
    Io(String),
    #[error("recorder thread stopped unexpectedly")]
    ThreadGone,
}

impl From<cpal::Error> for AudioError {
    fn from(e: cpal::Error) -> Self {
        match e.kind() {
            cpal::ErrorKind::PermissionDenied => AudioError::PermissionDenied,
            _ => AudioError::Device(e.to_string()),
        }
    }
}

impl From<hound::Error> for AudioError {
    fn from(e: hound::Error) -> Self {
        AudioError::Io(e.to_string())
    }
}

pub type Result<T> = std::result::Result<T, AudioError>;

/// What a recorder captures.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Source {
    /// A microphone: the people in the room with you.
    #[default]
    Microphone,
    /// System playback: the other people on a call.
    System,
}

impl Source {
    /// Name used for the `channel` column and file names.
    pub fn channel(self) -> &'static str {
        match self {
            Source::Microphone => "microphone",
            Source::System => "system",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InputDevice {
    pub id: String,
    pub name: String,
    pub is_default: bool,
    /// Made by an app rather than hardware (e.g. Krisp, Loopback); it may not
    /// carry your voice.
    pub is_virtual: bool,
}

fn device_name(d: &cpal::Device) -> String {
    d.description().map(|d| d.name().to_string()).unwrap_or_else(|_| d.to_string())
}

fn device_id(d: &cpal::Device) -> Option<String> {
    d.id().ok().map(|id| id.to_string())
}

/// Linux exposes system playback as "Monitor of <sink>" inputs.
fn is_monitor(name: &str) -> bool {
    name.to_lowercase().contains("monitor")
}

/// Lists microphones the OS exposes. Devices that fail to describe
/// themselves (e.g. unplugged mid-enumeration) are skipped, and so are Linux
/// monitor sources (those are system audio, not microphones) and call apps'
/// sound-sharing devices (see `devices`).
pub fn list_input_devices() -> Result<Vec<InputDevice>> {
    let host = cpal::default_host();
    let default_id = host.default_input_device().as_ref().and_then(device_id);
    let virtual_uids = devices::virtual_uids();
    let mut out = Vec::new();
    for dev in host.input_devices()? {
        let Some(id) = device_id(&dev) else { continue };
        let name = device_name(&dev);
        if is_monitor(&name) || devices::is_share_device(&name) {
            continue;
        }
        let is_virtual = devices::is_virtual(&id, &virtual_uids);
        out.push(InputDevice { is_default: Some(&id) == default_id.as_ref(), id, name, is_virtual });
    }
    Ok(out)
}

/// Whether system playback can be captured here, and from which device.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemAudioSupport {
    pub supported: bool,
    /// The output device that would be captured (macOS/Windows) or the
    /// monitor source (Linux).
    pub device_name: Option<String>,
    /// Why it is unavailable, in plain words.
    pub reason: Option<String>,
}

pub fn system_audio_support() -> SystemAudioSupport {
    match system_device() {
        Ok((d, _)) => SystemAudioSupport { supported: true, device_name: Some(device_name(&d)), reason: None },
        Err(e) => SystemAudioSupport { supported: false, device_name: None, reason: Some(e.to_string()) },
    }
}

/// The device to open for a source: (device, use_output_config).
fn system_device() -> Result<(cpal::Device, bool)> {
    let host = cpal::default_host();
    if cfg!(any(target_os = "macos", target_os = "windows")) {
        let out = host.default_output_device().ok_or(AudioError::NoOutputDevice)?;
        // CPAL records an output device by loopback only when it has no input of
        // its own; otherwise it would open that device's microphone instead.
        if out.supports_input() {
            return Err(AudioError::SystemAudioUnsupported(format!(
                "the current output “{}” is also a microphone, so its playback can’t be recorded separately; choose different speakers or headphones",
                device_name(&out)
            )));
        }
        Ok((out, true))
    } else {
        let monitor = host
            .input_devices()?
            .find(|d| is_monitor(&device_name(d)))
            .ok_or_else(|| AudioError::SystemAudioUnsupported("no PipeWire/PulseAudio monitor source found".into()))?;
        Ok((monitor, false))
    }
}

fn find_device(source: Source, device_id_wanted: Option<&str>) -> Result<(cpal::Device, bool)> {
    let host = cpal::default_host();
    match source {
        Source::System => system_device(),
        Source::Microphone => {
            let wanted = match device_id_wanted {
                None => None,
                Some(wanted) => Some(
                    host.input_devices()?
                        .find(|d| device_id(d).as_deref() == Some(wanted))
                        .ok_or_else(|| AudioError::DeviceNotFound(wanted.to_string()))?,
                ),
            };
            match wanted {
                // A call app's sound-sharing device never hears you (an older
                // choice from before it was hidden): use the default instead.
                Some(d) if devices::is_share_device(&device_name(&d)) => {
                    tracing::warn!(device = %device_name(&d), "chosen microphone is a sound-sharing device; using the default");
                    Ok((host.default_input_device().ok_or(AudioError::NoInputDevice)?, false))
                }
                Some(d) => Ok((d, false)),
                None => Ok((host.default_input_device().ok_or(AudioError::NoInputDevice)?, false)),
            }
        }
    }
}

/// The id of the device the system currently routes this source to.
fn current_default_id(source: Source) -> Option<String> {
    let host = cpal::default_host();
    match source {
        Source::Microphone => host.default_input_device().as_ref().and_then(device_id),
        Source::System => system_device().ok().as_ref().and_then(|(d, _)| device_id(d)),
    }
}

/// What to record. With `output_path = None` the recorder only meters levels
/// (used for the microphone / system audio tests).
#[derive(Debug, Clone, Default)]
pub struct RecorderConfig {
    pub source: Source,
    /// A specific microphone; `None` follows the system default (and switches
    /// when the default changes). Ignored for `Source::System`, which always
    /// follows the current output.
    pub device_id: Option<String>,
    pub output_path: Option<PathBuf>,
    /// Write a sealed (encrypted) recording with the key installed through
    /// `wisp_crypto::install` instead of a plain WAV.
    pub encrypt: bool,
    /// The meeting's start, shared by all its tracks: sample 0 of every file
    /// is this moment, so a track whose device opened later starts with
    /// silence instead of running early. `None`: when this stream opens.
    pub clock: Option<Instant>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamInfo {
    pub device_name: String,
    pub sample_rate: u32,
    /// Channels delivered by the device; the file is always mono.
    pub device_channels: u16,
}

#[derive(Debug, Clone, Copy, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Levels {
    /// Root-mean-square level of the latest buffer, 0.0–1.0.
    pub rms: f32,
    /// Peak absolute sample of the latest buffer, 0.0–1.0.
    pub peak: f32,
    /// Duration of audio written so far (pauses excluded).
    pub recorded_ms: u64,
    pub paused: bool,
    /// Chunks dropped because the writer fell behind (should stay 0).
    pub dropped_chunks: u64,
    /// Buffer under/overruns reported by the OS (brief glitches, not failures).
    pub xruns: u64,
    /// Times the device was lost or changed and the stream re-opened.
    pub reconnects: u32,
    /// True while the device is gone and Wisp is waiting for one to return.
    pub reconnecting: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordingSummary {
    pub path: Option<PathBuf>,
    pub sample_rate: u32,
    pub duration_ms: u64,
    pub bytes: u64,
    pub device_name: String,
    /// Last unrecovered device error; audio up to that point is kept.
    pub device_error: Option<String>,
    pub xruns: u64,
    pub reconnects: u32,
    /// Milliseconds of silence inserted to keep the file on the meeting clock.
    pub padded_ms: u64,
}

#[derive(Default)]
struct Shared {
    rms_bits: AtomicU32,
    peak_bits: AtomicU32,
    frames_written: AtomicU64,
    dropped_chunks: AtomicU64,
    xruns: AtomicU64,
    reconnects: AtomicU32,
    reconnecting: AtomicBool,
    paused: AtomicBool,
    /// Muted: keeps recording time but writes silence (your side is off).
    muted: AtomicBool,
    /// Set by the stream error callback; the capture thread re-opens.
    stream_failed: AtomicBool,
    device_error: Mutex<Option<String>>,
    device_name: Mutex<String>,
}

enum Ctrl {
    Stop,
}

/// A running capture. Dropping it stops the capture and finalizes the file.
pub struct Recorder {
    shared: Arc<Shared>,
    info: StreamInfo,
    source: Source,
    ctrl: Option<SyncSender<Ctrl>>,
    thread: Option<JoinHandle<Result<RecordingSummary>>>,
}

impl Recorder {
    /// Starts capture. Returns once the device stream is running, or with the
    /// error that prevented it (permission denied, no device, ...).
    pub fn start(config: RecorderConfig) -> Result<Self> {
        let shared = Arc::new(Shared::default());
        let (ready_tx, ready_rx) = mpsc::sync_channel::<Result<StreamInfo>>(1);
        let (ctrl_tx, ctrl_rx) = mpsc::sync_channel::<Ctrl>(4);
        let thread_shared = shared.clone();
        let source = config.source;
        let thread = std::thread::Builder::new()
            .name(format!("wisp-capture-{}", source.channel()))
            .spawn(move || capture_thread(config, thread_shared, ready_tx, ctrl_rx))
            .map_err(|e| AudioError::Device(e.to_string()))?;

        match ready_rx.recv() {
            Ok(Ok(info)) => Ok(Self { shared, info, source, ctrl: Some(ctrl_tx), thread: Some(thread) }),
            Ok(Err(e)) => {
                let _ = thread.join();
                Err(e)
            }
            Err(_) => {
                let _ = thread.join();
                Err(AudioError::ThreadGone)
            }
        }
    }

    pub fn source(&self) -> Source {
        self.source
    }

    /// Stream info as opened (the file keeps this sample rate even if the
    /// device later changes).
    pub fn info(&self) -> &StreamInfo {
        &self.info
    }

    /// The device currently being recorded (changes after a reconnect).
    pub fn current_device_name(&self) -> String {
        self.shared.device_name.lock().map(|n| n.clone()).unwrap_or_default()
    }

    pub fn pause(&self) {
        self.shared.paused.store(true, Ordering::SeqCst);
    }

    pub fn resume(&self) {
        self.shared.paused.store(false, Ordering::SeqCst);
    }

    /// While muted the file keeps its time but holds silence, so nothing said
    /// is stored and the tracks stay in step.
    pub fn set_muted(&self, muted: bool) {
        self.shared.muted.store(muted, Ordering::SeqCst);
    }

    pub fn is_muted(&self) -> bool {
        self.shared.muted.load(Ordering::Relaxed)
    }

    pub fn levels(&self) -> Levels {
        let paused = self.shared.paused.load(Ordering::Relaxed);
        let reconnecting = self.shared.reconnecting.load(Ordering::Relaxed);
        let silent = paused || reconnecting || self.shared.muted.load(Ordering::Relaxed);
        Levels {
            rms: if silent { 0.0 } else { f32::from_bits(self.shared.rms_bits.load(Ordering::Relaxed)) },
            peak: if silent { 0.0 } else { f32::from_bits(self.shared.peak_bits.load(Ordering::Relaxed)) },
            recorded_ms: frames_to_ms(self.shared.frames_written.load(Ordering::Relaxed), self.info.sample_rate),
            paused,
            dropped_chunks: self.shared.dropped_chunks.load(Ordering::Relaxed),
            xruns: self.shared.xruns.load(Ordering::Relaxed),
            reconnects: self.shared.reconnects.load(Ordering::Relaxed),
            reconnecting,
        }
    }

    /// The device error reported by the OS while it is unrecovered.
    pub fn device_error(&self) -> Option<String> {
        if !self.shared.reconnecting.load(Ordering::Relaxed) {
            return None;
        }
        self.shared.device_error.lock().ok().and_then(|e| e.clone())
    }

    /// Stops capture and finalizes the WAV file.
    pub fn stop(mut self) -> Result<RecordingSummary> {
        self.stop_inner()
    }

    fn stop_inner(&mut self) -> Result<RecordingSummary> {
        if let Some(ctrl) = self.ctrl.take() {
            let _ = ctrl.send(Ctrl::Stop);
        }
        match self.thread.take() {
            Some(t) => t.join().map_err(|_| AudioError::ThreadGone)?,
            None => Err(AudioError::ThreadGone),
        }
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        if self.thread.is_some() {
            let _ = self.stop_inner();
        }
    }
}

fn frames_to_ms(frames: u64, rate: u32) -> u64 {
    if rate == 0 {
        0
    } else {
        frames * 1000 / rate as u64
    }
}

/// Mono f32 chunk handed from the realtime callback to the writer, tagged
/// with the generation of the stream that produced it.
struct Chunk {
    generation: u32,
    samples: Vec<f32>,
    /// When the device delivered it (it may wait in the queue a while).
    at: Instant,
}

struct Opened {
    stream: cpal::Stream,
    info: StreamInfo,
    device_id: Option<String>,
}

fn open_stream(config: &RecorderConfig, generation: u32, tx: SyncSender<Chunk>, shared: Arc<Shared>) -> Result<Opened> {
    let (device, output_config) = find_device(config.source, config.device_id.as_deref())?;
    let name = device_name(&device);
    let supported = if output_config { device.default_output_config()? } else { device.default_input_config()? };
    let stream_config = supported.config();
    let info = StreamInfo { device_name: name, sample_rate: stream_config.sample_rate, device_channels: stream_config.channels };
    let args = (stream_config, generation, tx, shared);
    let stream = match supported.sample_format() {
        SampleFormat::F32 => build::<f32>(&device, args),
        SampleFormat::F64 => build::<f64>(&device, args),
        SampleFormat::I16 => build::<i16>(&device, args),
        SampleFormat::I32 => build::<i32>(&device, args),
        SampleFormat::U16 => build::<u16>(&device, args),
        SampleFormat::I8 => build::<i8>(&device, args),
        SampleFormat::U8 => build::<u8>(&device, args),
        other => return Err(AudioError::UnsupportedFormat(other)),
    }?;
    stream.play()?;
    Ok(Opened { stream, info, device_id: device_id(&device) })
}

/// Silence inserted when a device delivered nothing for this long (lost
/// device, a loopback tap that idles when nothing plays) so the file stays on
/// the meeting clock. Normal callback latency is far below this.
const GAP_PAD: Duration = Duration::from_millis(400);
/// When audio arrives further behind the meeting clock than this, the rest
/// of the gap is filled first, so the audio lands where it was heard.
/// Without it, every quiet spell on the call (the loopback tap sends
/// nothing) left the call track up to `GAP_PAD` early, and the echo
/// canceller lost track of the echo in the microphone track.
const ALIGN_SLACK: Duration = Duration::from_millis(40);

/// Frames of silence to write before a chunk of `chunk` frames so that it
/// ends at `due` (the meeting clock when it was captured), given `written`.
fn align_pad(due: u64, written: u64, chunk: u64, slack: u64) -> u64 {
    let behind = due.saturating_sub(written + chunk);
    if behind > slack {
        behind - slack / 2
    } else {
        0
    }
}
/// How often to check whether the system default device changed.
const DEFAULT_POLL: Duration = Duration::from_secs(2);
const RETRY: Duration = Duration::from_secs(1);

fn capture_thread(
    config: RecorderConfig,
    shared: Arc<Shared>,
    ready: SyncSender<Result<StreamInfo>>,
    ctrl: Receiver<Ctrl>,
) -> Result<RecordingSummary> {
    // ~10 s of headroom at typical 10 ms buffers before chunks are dropped.
    let (tx, rx) = mpsc::sync_channel::<Chunk>(1024);
    let mut generation = 0u32;
    let mut current = match open_stream(&config, generation, tx.clone(), shared.clone()) {
        Ok(o) => o,
        Err(e) => {
            let msg = e.to_string();
            let _ = ready.send(Err(e));
            return Err(AudioError::Device(msg));
        }
    };
    let file_info = current.info.clone();
    if let Ok(mut n) = shared.device_name.lock() {
        *n = file_info.device_name.clone();
    }

    let mut writer = match &config.output_path {
        Some(path) => match open_sink(path, file_info.sample_rate, config.encrypt) {
            Ok(w) => Some(w),
            Err(e) => {
                let msg = e.to_string();
                let _ = ready.send(Err(e));
                return Err(AudioError::Io(msg));
            }
        },
        None => None,
    };
    let _ = ready.send(Ok(file_info.clone()));

    let file_rate = file_info.sample_rate;
    let mut converter = resample::Linear::new(current.info.sample_rate, file_rate);
    let mut stream: Option<cpal::Stream> = Some(current.stream);
    let mut stream_device_id = current.device_id.take();
    let follow_default = config.source == Source::System || config.device_id.is_none();

    // Meeting clock: wall time spent not paused, counted from the meeting's
    // start when one is shared, so a later-opened track begins with silence.
    let mut active = config.clock.map(|c| c.elapsed()).unwrap_or(Duration::ZERO);
    let mut tick = Instant::now();
    let mut last_flush = Instant::now();
    let mut last_poll = Instant::now();
    let mut last_retry = Instant::now();
    let mut padded_frames = 0u64;
    let mut io_error: Option<AudioError> = None;

    let write = |writer: &mut Option<Sink>, samples: &[f32]| -> Result<()> {
        if let Some(w) = writer.as_mut() {
            w.write(samples)?;
        }
        shared.frames_written.fetch_add(samples.len() as u64, Ordering::Relaxed);
        Ok(())
    };

    loop {
        if let Ok(Ctrl::Stop) = ctrl.try_recv() {
            break;
        }
        let now = Instant::now();
        if !shared.paused.load(Ordering::Relaxed) {
            active += now - tick;
        }
        tick = now;

        match rx.recv_timeout(Duration::from_millis(50)) {
            Ok(chunk) if chunk.generation == generation => {
                let out = converter.process(&chunk.samples);
                // Where this chunk belongs on the meeting clock: now, less
                // the time it waited in the queue.
                let arrived = Instant::now();
                let since = if shared.paused.load(Ordering::Relaxed) { Duration::ZERO } else { arrived - tick };
                let due = (active + since).saturating_sub(arrived.saturating_duration_since(chunk.at));
                let due = (due.as_secs_f64() * file_rate as f64) as u64;
                let slack = (ALIGN_SLACK.as_secs_f64() * file_rate as f64) as u64;
                let pad = align_pad(due, shared.frames_written.load(Ordering::Relaxed), out.len() as u64, slack);
                if pad > 0 {
                    if let Err(e) = write(&mut writer, &vec![0.0; pad as usize]) {
                        io_error = Some(e);
                        break;
                    }
                    padded_frames += pad;
                }
                if let Err(e) = write(&mut writer, &out) {
                    io_error = Some(e);
                    break;
                }
            }
            Ok(_) => {} // late chunk from a stream already replaced
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }

        // Keep the file on the meeting clock: pad silence for real gaps.
        let written = shared.frames_written.load(Ordering::Relaxed);
        let expected = (active.as_secs_f64() * file_rate as f64) as u64;
        let gap = expected.saturating_sub(written);
        if gap > (GAP_PAD.as_secs_f64() * file_rate as f64) as u64 {
            // Leave ~100 ms for audio still in flight.
            let pad = gap - file_rate as u64 / 10;
            if let Err(e) = write(&mut writer, &vec![0.0; pad as usize]) {
                io_error = Some(e);
                break;
            }
            padded_frames += pad;
        }

        // Device lost, or (when following the default) the default changed.
        let failed = shared.stream_failed.load(Ordering::Relaxed);
        let default_changed = follow_default
            && stream.is_some()
            && last_poll.elapsed() >= DEFAULT_POLL
            && {
                last_poll = Instant::now();
                let now_default = current_default_id(config.source);
                now_default.is_some() && now_default != stream_device_id
            };
        if failed || default_changed {
            if stream.take().is_some() {
                shared.reconnecting.store(true, Ordering::Relaxed);
                tracing::info!(source = config.source.channel(), failed, default_changed, "audio device changed; re-opening");
            }
            if last_retry.elapsed() >= RETRY || default_changed {
                last_retry = Instant::now();
                generation += 1;
                shared.stream_failed.store(false, Ordering::Relaxed);
                match open_stream(&config_for_reopen(&config), generation, tx.clone(), shared.clone()) {
                    Ok(o) => {
                        converter = resample::Linear::new(o.info.sample_rate, file_rate);
                        if let Ok(mut n) = shared.device_name.lock() {
                            *n = o.info.device_name.clone();
                        }
                        stream_device_id = o.device_id;
                        stream = Some(o.stream);
                        shared.reconnects.fetch_add(1, Ordering::Relaxed);
                        shared.reconnecting.store(false, Ordering::Relaxed);
                        if let Ok(mut e) = shared.device_error.lock() {
                            *e = None;
                        }
                    }
                    Err(e) => {
                        shared.stream_failed.store(true, Ordering::Relaxed);
                        if let Ok(mut slot) = shared.device_error.lock() {
                            *slot = Some(e.to_string());
                        }
                    }
                }
            }
        }

        if last_flush.elapsed() >= Duration::from_secs(1) {
            if let Some(w) = writer.as_mut() {
                if let Err(e) = w.flush() {
                    io_error = Some(e);
                    break;
                }
            }
            last_flush = Instant::now();
        }
    }

    // Stop the device, then drain whatever the callback already queued.
    drop(stream);
    drop(tx);
    while let Ok(chunk) = rx.try_recv() {
        if io_error.is_none() && chunk.generation == generation {
            let out = converter.process(&chunk.samples);
            if let Err(e) = write(&mut writer, &out) {
                io_error = Some(e);
            }
        }
    }
    if let Some(w) = writer {
        w.finalize()?;
    }
    if let Some(e) = io_error {
        return Err(e);
    }

    let bytes = config
        .output_path
        .as_deref()
        .and_then(|p| std::fs::metadata(p).ok())
        .map(|m| m.len())
        .unwrap_or(0);
    let unrecovered = shared.reconnecting.load(Ordering::Relaxed);
    Ok(RecordingSummary {
        path: config.output_path,
        sample_rate: file_rate,
        duration_ms: frames_to_ms(shared.frames_written.load(Ordering::Relaxed), file_rate),
        bytes,
        device_name: file_info.device_name,
        device_error: if unrecovered { shared.device_error.lock().ok().and_then(|e| e.clone()) } else { None },
        xruns: shared.xruns.load(Ordering::Relaxed),
        reconnects: shared.reconnects.load(Ordering::Relaxed),
        padded_ms: frames_to_ms(padded_frames, file_rate),
    })
}

/// A chosen microphone that disappeared is replaced by the system default
/// rather than ending the recording.
fn config_for_reopen(config: &RecorderConfig) -> RecorderConfig {
    let mut c = config.clone();
    if c.source == Source::Microphone {
        if let Some(id) = &c.device_id {
            let still_there = cpal::default_host()
                .input_devices()
                .map(|mut ds| ds.any(|d| device_id(&d).as_deref() == Some(id)))
                .unwrap_or(false);
            if !still_there {
                c.device_id = None;
            }
        }
    }
    c
}

/// Where captured audio goes: a plain WAV (tools, tests) or a sealed file.
enum Sink {
    Wav(hound::WavWriter<std::io::BufWriter<std::fs::File>>),
    Sealed(wisp_crypto::SealedWriter<std::io::BufWriter<std::fs::File>>),
}

fn io_err(e: std::io::Error) -> AudioError {
    AudioError::Io(e.to_string())
}

impl Sink {
    fn write(&mut self, samples: &[f32]) -> Result<()> {
        match self {
            Sink::Wav(w) => {
                for &s in samples {
                    w.write_sample(i16::from_sample(s.clamp(-1.0, 1.0)))?;
                }
            }
            Sink::Sealed(w) => {
                let pcm: Vec<i16> = samples.iter().map(|&s| i16::from_sample(s.clamp(-1.0, 1.0))).collect();
                w.write_i16(&pcm).map_err(io_err)?;
            }
        }
        Ok(())
    }

    /// Makes everything so far durable enough to survive a crash.
    fn flush(&mut self) -> Result<()> {
        match self {
            Sink::Wav(w) => Ok(w.flush()?),
            Sink::Sealed(w) => w.flush().map_err(io_err),
        }
    }

    fn finalize(self) -> Result<()> {
        match self {
            Sink::Wav(w) => Ok(w.finalize()?),
            Sink::Sealed(w) => w.finish().map(|_| ()).map_err(io_err),
        }
    }
}

fn open_sink(path: &Path, sample_rate: u32, encrypt: bool) -> Result<Sink> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(io_err)?;
    }
    if encrypt {
        let key = wisp_crypto::installed().ok_or_else(|| AudioError::Io("the encryption key isn't loaded".into()))?;
        let w = wisp_crypto::SealedWriter::create(path, key, wisp_crypto::AudioFormat::mono16(sample_rate)).map_err(io_err)?;
        return Ok(Sink::Sealed(w));
    }
    let spec = hound::WavSpec { channels: 1, sample_rate, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
    Ok(Sink::Wav(hound::WavWriter::create(path, spec)?))
}

fn build<T>(
    device: &cpal::Device,
    (config, generation, tx, shared): (cpal::StreamConfig, u32, SyncSender<Chunk>, Arc<Shared>),
) -> Result<cpal::Stream>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let channels = config.channels.max(1) as usize;
    let err_shared = shared.clone();
    let stream = device.build_input_stream::<T, _, _>(
        config,
        move |data: &[T], _| {
            if shared.paused.load(Ordering::Relaxed) {
                return;
            }
            let mut mono = level::downmix::<T>(data, channels);
            if shared.muted.load(Ordering::Relaxed) {
                mono.fill(0.0);
            }
            let (rms, peak) = level::measure(&mono);
            shared.rms_bits.store(rms.to_bits(), Ordering::Relaxed);
            shared.peak_bits.store(peak.to_bits(), Ordering::Relaxed);
            // Never block the realtime thread.
            if let Err(TrySendError::Full(_)) = tx.try_send(Chunk { generation, samples: mono, at: Instant::now() }) {
                shared.dropped_chunks.fetch_add(1, Ordering::Relaxed);
            }
        },
        move |err| {
            if err.kind() == cpal::ErrorKind::Xrun {
                err_shared.xruns.fetch_add(1, Ordering::Relaxed);
                return;
            }
            tracing::warn!(error = %err, "audio stream error");
            if let Ok(mut slot) = err_shared.device_error.lock() {
                *slot = Some(err.to_string());
            }
            err_shared.stream_failed.store(true, Ordering::Relaxed);
        },
        None,
    )?;
    Ok(stream)
}

#[cfg(test)]
mod tests {
    use super::align_pad;

    #[test]
    fn audio_on_time_is_written_as_it_comes() {
        // 48 kHz: 480-frame chunks, 40 ms slack = 1920 frames.
        assert_eq!(align_pad(48_480, 48_000, 480, 1920), 0);
        // A little callback jitter is not a gap.
        assert_eq!(align_pad(49_000, 48_000, 480, 1920), 0);
        // Ahead of the clock (a device running fast): never trimmed, never padded.
        assert_eq!(align_pad(40_000, 48_000, 480, 1920), 0);
    }

    #[test]
    fn audio_after_a_quiet_spell_lands_where_it_was_heard() {
        // The call went quiet for a second and the idle padding stopped
        // ~100–400 ms short: the rest is filled before the new audio, leaving
        // half the slack for normal callback latency.
        let pad = align_pad(96_000, 80_000, 480, 1920);
        assert_eq!(pad, 96_000 - 80_000 - 480 - 960);
        assert_eq!(80_000 + pad + 480, 96_000 - 960);
    }

    #[test]
    fn a_track_that_opened_late_starts_with_silence() {
        // The call track's device opened 300 ms after the meeting started.
        let pad = align_pad(14_400 + 480, 0, 480, 1920);
        assert_eq!(pad, 14_400 - 960);
    }
}
