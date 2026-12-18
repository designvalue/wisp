//! Offline speech recognition with whisper.cpp (FR-06, ML-01..04).
//!
//! `load_audio_16k` turns a recorded WAV into the 16 kHz mono f32 samples
//! whisper expects; `Transcriber` runs a GGML Whisper model on it and returns
//! timestamped segments with language and a confidence score. Multilingual
//! models auto-detect the language unless a hint is given; the original
//! language is kept (no translation here).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

pub mod diarize;
pub mod merge;
use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};

pub const SAMPLE_RATE: u32 = 16_000;

#[derive(Debug, thiserror::Error)]
pub enum TranscriptionError {
    #[error("could not read the recording: {0}")]
    Audio(String),
    #[error("could not load the speech model: {0}")]
    Model(String),
    #[error("transcription failed: {0}")]
    Inference(String),
    #[error("transcription cancelled")]
    Cancelled,
}

pub type Result<T> = std::result::Result<T, TranscriptionError>;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Segment {
    pub start_ms: i64,
    pub end_ms: i64,
    pub text: String,
    /// Mean token probability, 0–1 (FR-06.14).
    pub confidence: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Transcript {
    /// ISO 639-1 code detected (or hinted) for this audio, e.g. "en", "ta", "hi".
    pub language: Option<String>,
    pub segments: Vec<Segment>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Options {
    /// Language hint ("en", "ta", "hi", ...); `None` auto-detects.
    pub language: Option<String>,
    /// CPU threads; 0 picks a sensible default.
    pub threads: usize,
    /// Silero VAD model (GGML). When set, only speech is decoded, which skips
    /// silence and music and avoids phantom text in quiet stretches (FR-03.07).
    pub vad_model: Option<PathBuf>,
    /// Added to every timestamp (when transcribing a slice of a recording).
    pub offset_ms: i64,
}

// ---------------------------------------------------------------------------
// Audio
// ---------------------------------------------------------------------------

/// Reads a WAV file and returns 16 kHz mono f32 samples.
pub fn load_audio_16k(path: &Path) -> Result<Vec<f32>> {
    load_audio_range_16k(path, 0, None)
}

/// Length in milliseconds of the audio a WAV header currently describes.
/// For a recording in progress this is what has been flushed so far.
pub fn audio_duration_ms(path: &Path) -> Result<i64> {
    let reader = wisp_crypto::open_wav(path).map_err(|e| TranscriptionError::Audio(e.to_string()))?;
    let spec = reader.spec();
    Ok(reader.duration() as i64 * 1000 / spec.sample_rate.max(1) as i64)
}

/// Reads `[from_ms, to_ms)` of a WAV (to the end when `to_ms` is `None`) as
/// 16 kHz mono f32. Works on a file that is still being recorded: it reads
/// up to the length its header reports.
pub fn load_audio_range_16k(path: &Path, from_ms: i64, to_ms: Option<i64>) -> Result<Vec<f32>> {
    let audio_err = |e: hound::Error| TranscriptionError::Audio(e.to_string());
    let mut reader = wisp_crypto::open_wav(path).map_err(audio_err)?;
    let spec = reader.spec();
    let channels = spec.channels.max(1) as usize;
    let rate = spec.sample_rate.max(1) as i64;
    let total = reader.duration() as i64;
    let first = (from_ms.max(0) * rate / 1000).min(total);
    let last = to_ms.map(|t| (t * rate / 1000).min(total)).unwrap_or(total).max(first);
    reader.seek(first as u32).map_err(|e| TranscriptionError::Audio(e.to_string()))?;
    if spec.sample_format == hound::SampleFormat::Float {
        return load_float_range(path, first, last, channels, spec.sample_rate);
    }
    // Decode and resample in blocks so a long meeting never holds the whole
    // file at the device rate in memory (3 h at 48 kHz would be ~2 GB of f32).
    let frames = (last - first) as usize;
    let block = (spec.sample_rate as usize * LOAD_BLOCK_SECS).max(1);
    let mut out = Vec::with_capacity(frames * SAMPLE_RATE as usize / spec.sample_rate.max(1) as usize + 1024);
    let scale = 1.0 / (1i64 << (spec.bits_per_sample.max(1) - 1)) as f32;
    let mut ints = reader.samples::<i32>();
    let mut done = 0usize;
    let mut mono = Vec::with_capacity(block);
    while done < frames {
        let n = block.min(frames - done);
        mono.clear();
        for _ in 0..n {
            let mut sum = 0.0f32;
            for _ in 0..channels {
                sum += ints.next().transpose().map_err(audio_err)?.unwrap_or(0) as f32 * scale;
            }
            mono.push(sum / channels as f32);
        }
        out.extend(resample(&mono, spec.sample_rate, SAMPLE_RATE)?);
        done += n;
    }
    Ok(out)
}

/// Seconds of device-rate audio decoded and resampled at a time.
const LOAD_BLOCK_SECS: usize = 30;

/// Float WAVs (not written by Wisp, but importable) are read whole.
fn load_float_range(path: &Path, first: i64, last: i64, channels: usize, rate: u32) -> Result<Vec<f32>> {
    let audio_err = |e: hound::Error| TranscriptionError::Audio(e.to_string());
    let mut reader = wisp_crypto::open_wav(path).map_err(audio_err)?;
    reader.seek(first as u32).map_err(|e| TranscriptionError::Audio(e.to_string()))?;
    let interleaved: Vec<f32> = reader
        .samples::<f32>()
        .take((last - first) as usize * channels)
        .collect::<std::result::Result<_, _>>()
        .map_err(audio_err)?;
    let mono: Vec<f32> = interleaved.chunks(channels).map(|f| f.iter().sum::<f32>() / f.len() as f32).collect();
    resample(&mono, rate, SAMPLE_RATE)
}

/// Band-limited resampling (rubato FFT resampler).
pub fn resample(samples: &[f32], from: u32, to: u32) -> Result<Vec<f32>> {
    if from == to || samples.is_empty() {
        return Ok(samples.to_vec());
    }
    use rubato::audioadapter_buffers::direct::InterleavedSlice;
    use rubato::{Fft, FixedSync, Resampler};
    let mut rs = Fft::<f32>::new(from as usize, to as usize, 1024, 1, FixedSync::Input)
        .map_err(|e| TranscriptionError::Audio(e.to_string()))?;
    let input = InterleavedSlice::new(samples, 1, samples.len()).map_err(|e| TranscriptionError::Audio(e.to_string()))?;
    let out = rs
        .process_all(&input, samples.len(), None)
        .map_err(|e| TranscriptionError::Audio(e.to_string()))?;
    Ok(out.take_data())
}

// ---------------------------------------------------------------------------
// Inference
// ---------------------------------------------------------------------------

/// A loaded Whisper model. Load once per job and drop afterwards so memory is
/// released when idle (FR-07.15).
pub struct Transcriber {
    ctx: WhisperContext,
}

/// Routes whisper.cpp's own logging into `tracing` instead of stderr (once).
/// Set `WISP_WHISPER_LOG=1` to see whisper.cpp's own diagnostics on stderr.
fn init_logging() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    if std::env::var_os("WISP_WHISPER_LOG").is_none() {
        ONCE.call_once(whisper_rs::install_logging_hooks);
    }
}

impl Transcriber {
    pub fn load(model_path: &Path) -> Result<Self> {
        init_logging();
        let mut params = WhisperContextParameters::default();
        params.use_gpu(cfg!(target_os = "macos") && std::env::var_os("WISP_NO_GPU").is_none());
        let ctx = WhisperContext::new_with_params(model_path, params)
            .map_err(|e| TranscriptionError::Model(e.to_string()))?;
        Ok(Self { ctx })
    }

    /// Transcribes 16 kHz mono audio. `progress` receives 0–100; set `cancel`
    /// to stop early.
    pub fn transcribe(
        &self,
        samples: &[f32],
        options: &Options,
        progress: impl FnMut(i32) + 'static,
        cancel: Arc<AtomicBool>,
    ) -> Result<Transcript> {
        if samples.len() < SAMPLE_RATE as usize / 2 {
            return Ok(Transcript { language: options.language.clone(), segments: vec![] });
        }
        let mut state = self.ctx.create_state().map_err(|e| TranscriptionError::Inference(e.to_string()))?;

        let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
        let threads = if options.threads > 0 {
            options.threads
        } else {
            std::thread::available_parallelism().map(|n| n.get().clamp(1, 8)).unwrap_or(4)
        };
        params.set_n_threads(threads as i32);
        let hint = options.language.as_deref().filter(|l| !l.is_empty() && *l != "auto");
        params.set_language(Some(hint.unwrap_or("auto")));
        params.set_translate(false); // keep the original language (ML-04)
        params.set_print_progress(false);
        params.set_print_realtime(false);
        params.set_print_special(false);
        params.set_print_timestamps(false);
        params.set_suppress_blank(true);
        if let Some(vad) = options.vad_model.as_deref().filter(|p| p.exists()) {
            params.set_vad_model_path(vad.to_str());
            params.enable_vad(true);
        }
        params.set_progress_callback_safe(progress);
        // Not `set_abort_callback_safe`: in whisper-rs 0.16 it boxes the closure as
        // `Box<dyn FnMut>` but its trampoline casts it back to the concrete closure
        // type, so whisper reads garbage and aborts the encoder at random
        // ("failed to encode", error -6). We pass the flag directly instead.
        // SAFETY: `cancel` is an Arc that outlives `state.full` below, and the
        // callback only performs an atomic load through the pointer.
        unsafe {
            params.set_abort_callback(Some(abort_if_cancelled));
            params.set_abort_callback_user_data(Arc::as_ptr(&cancel) as *mut std::ffi::c_void);
        }

        let result = state.full(params, samples);
        if cancel.load(Ordering::Relaxed) {
            return Err(TranscriptionError::Cancelled);
        }
        result.map_err(|e| TranscriptionError::Inference(e.to_string()))?;

        let language = whisper_rs::get_lang_str(state.full_lang_id_from_state()).map(String::from);
        let eot = self.ctx.token_eot();
        let mut segments = Vec::new();
        for seg in state.as_iter() {
            let text = seg.to_str_lossy().map(|t| t.trim().to_string()).unwrap_or_default();
            if is_non_speech(&text) {
                continue;
            }
            let mut sum = 0.0f32;
            let mut n = 0u32;
            for i in 0..seg.n_tokens() {
                if let Some(tok) = seg.get_token(i) {
                    if tok.token_id() < eot {
                        sum += tok.token_probability();
                        n += 1;
                    }
                }
            }
            segments.push(Segment {
                // whisper timestamps are in centiseconds
                start_ms: seg.start_timestamp() * 10 + options.offset_ms,
                end_ms: seg.end_timestamp() * 10 + options.offset_ms,
                text,
                confidence: if n > 0 { sum / n as f32 } else { 0.0 },
            });
        }
        Ok(Transcript { language, segments })
    }
}

unsafe extern "C" fn abort_if_cancelled(data: *mut std::ffi::c_void) -> bool {
    // SAFETY: `data` is `Arc::as_ptr` of the AtomicBool passed in `transcribe`.
    unsafe { (*(data as *const AtomicBool)).load(Ordering::Relaxed) }
}

/// Whisper emits annotations such as "[BLANK_AUDIO]" or "(music)" for
/// non-speech; they are not words anyone said, so they are dropped.
pub fn is_non_speech(text: &str) -> bool {
    let t = text.trim();
    t.is_empty()
        || (t.starts_with('[') && t.ends_with(']'))
        || (t.starts_with('(') && t.ends_with(')') && !t[1..t.len() - 1].contains(['(', ')']))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resamples_48k_to_16k_and_keeps_a_tone() {
        let from = 48_000u32;
        let tone: Vec<f32> = (0..from as usize).map(|i| (i as f32 * 440.0 * std::f32::consts::TAU / from as f32).sin() * 0.5).collect();
        let out = resample(&tone, from, SAMPLE_RATE).unwrap();
        let expected = SAMPLE_RATE as usize;
        assert!((out.len() as i64 - expected as i64).abs() < 64, "got {} samples", out.len());
        let rms = (out[1000..15000].iter().map(|s| s * s).sum::<f32>() / 14000.0).sqrt();
        assert!((rms - 0.5 / 2f32.sqrt()).abs() < 0.02, "rms {rms}");
    }

    #[test]
    fn same_rate_is_identity() {
        let s = vec![0.1, -0.2, 0.3];
        assert_eq!(resample(&s, 16_000, 16_000).unwrap(), s);
    }

    #[test]
    fn reads_int16_wav_at_48k() {
        let dir = std::env::temp_dir().join(format!("wisp-t-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("t.wav");
        let spec = hound::WavSpec { channels: 2, sample_rate: 48_000, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
        let mut w = hound::WavWriter::create(&path, spec).unwrap();
        for _ in 0..48_000 {
            w.write_sample(i16::MAX / 2).unwrap();
            w.write_sample(i16::MAX / 2).unwrap();
        }
        w.finalize().unwrap();
        let s = load_audio_16k(&path).unwrap();
        assert!((s.len() as i64 - 16_000).abs() < 64);
        assert!((s[8000] - 0.5).abs() < 0.01);
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn long_files_are_resampled_in_blocks_without_losing_time() {
        let dir = std::env::temp_dir().join(format!("wisp-b-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("long.wav");
        let spec = hound::WavSpec { channels: 2, sample_rate: 48_000, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
        let mut w = hound::WavWriter::create(&path, spec).unwrap();
        // 75 s of a 440 Hz tone, stereo: spans three 30 s blocks.
        for i in 0..48_000 * 75 {
            let v = ((i as f32 * 440.0 * std::f32::consts::TAU / 48_000.0).sin() * 8000.0) as i16;
            w.write_sample(v).unwrap();
            w.write_sample(v).unwrap();
        }
        w.finalize().unwrap();
        let out = load_audio_16k(&path).unwrap();
        assert!((out.len() as i64 - 16_000 * 75).abs() <= 16, "length {}", out.len());
        // Amplitude stays steady across block boundaries (30 s, 60 s).
        for at in [30, 60] {
            let around = &out[at * 16_000 - 800..at * 16_000 + 800];
            let peak = around.iter().fold(0f32, |m, v| m.max(v.abs()));
            assert!((peak - 8000.0 / 32768.0).abs() < 0.03, "peak {peak} near {at}s");
        }
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn reads_a_time_range() {
        let dir = std::env::temp_dir().join(format!("wisp-r-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("r.wav");
        let spec = hound::WavSpec { channels: 1, sample_rate: 16_000, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
        let mut w = hound::WavWriter::create(&path, spec).unwrap();
        // 3 s: first second 0.25, second 0.5, third 0.75
        for v in [0.25f32, 0.5, 0.75] {
            for _ in 0..16_000 {
                w.write_sample((v * i16::MAX as f32) as i16).unwrap();
            }
        }
        w.finalize().unwrap();
        assert_eq!(audio_duration_ms(&path).unwrap(), 3000);
        let mid = load_audio_range_16k(&path, 1000, Some(2000)).unwrap();
        assert_eq!(mid.len(), 16_000);
        assert!((mid[100] - 0.5).abs() < 0.01);
        let tail = load_audio_range_16k(&path, 2500, None).unwrap();
        assert_eq!(tail.len(), 8_000);
        assert!(load_audio_range_16k(&path, 5000, None).unwrap().is_empty());
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn filters_annotations_but_keeps_speech() {
        assert!(is_non_speech("[BLANK_AUDIO]"));
        assert!(is_non_speech(" (music) "));
        assert!(is_non_speech(""));
        assert!(!is_non_speech("Let's ship it (finally) today"));
        assert!(!is_non_speech("நாளைக்கு meeting இருக்கு"));
    }
}

