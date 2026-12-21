//! Cleans the microphone track: removes the call's echo (FR-03.09) and
//! steady background noise (FR-03.08).
//!
//! Without headphones the microphone also hears the call from the speakers,
//! so playing both tracks together sounds doubled, with a short delay. Wisp
//! has the call itself as a clean track, which is exactly the reference an
//! echo canceller needs: after the recording stops, the microphone track is
//! run through WebRTC's AEC3 (the `sonora` port, BSD-3-Clause) with the call
//! track as the far end. Nothing is added to the audio; the echo is taken out.
//! The same pass can also run WebRTC's noise suppressor, which lowers steady
//! sounds (fans, air conditioning, hum, traffic) but not other people's voices.
//!
//! This runs on finished files, never on the capture thread.

use std::path::Path;

use sonora::config::{EchoCanceller, NoiseSuppression, NoiseSuppressionLevel};
use sonora::{AudioProcessing, Config, StreamConfig};
use wisp_crypto::Key;

use crate::resample::Linear;
use crate::{AudioError, Result};

/// What to clean.
#[derive(Debug, Clone, Copy)]
pub struct CleanOptions {
    /// Remove the call's echo (needs the call track).
    pub echo: bool,
    /// Lower steady background noise.
    pub noise: bool,
}

/// What the clean-up did, for the privacy log and tests.
#[derive(Debug, Clone, Default)]
pub struct EchoReport {
    pub sample_rate: u32,
    pub duration_ms: u64,
    pub bytes: u64,
    /// How much the echo was reduced, in dB (AEC3's own estimate).
    pub reduction_db: Option<f64>,
    /// Delay between the call track and its echo in the microphone.
    pub delay_ms: Option<i32>,
}

fn io_err(e: impl std::fmt::Display) -> AudioError {
    AudioError::Io(e.to_string())
}

fn open(path: &Path, key: Option<&Key>) -> Result<hound::WavReader<wisp_crypto::AudioReader>> {
    let r = wisp_crypto::open_audio_with(path, key).map_err(io_err)?;
    Ok(hound::WavReader::new(r)?)
}

enum Out {
    Plain(hound::WavWriter<std::io::BufWriter<std::fs::File>>),
    Sealed(wisp_crypto::SealedWriter<std::io::BufWriter<std::fs::File>>),
}

impl Out {
    fn create(path: &Path, key: Option<&Key>, rate: u32) -> Result<Self> {
        Ok(match key {
            Some(k) => Out::Sealed(wisp_crypto::SealedWriter::create(path, k, wisp_crypto::AudioFormat::mono16(rate)).map_err(io_err)?),
            None => {
                let spec = hound::WavSpec { channels: 1, sample_rate: rate, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
                Out::Plain(hound::WavWriter::create(path, spec)?)
            }
        })
    }

    fn write(&mut self, samples: &[i16]) -> Result<()> {
        match self {
            Out::Sealed(w) => w.write_i16(samples).map_err(io_err),
            Out::Plain(w) => {
                for &s in samples {
                    w.write_sample(s)?;
                }
                Ok(())
            }
        }
    }

    fn finish(self) -> Result<()> {
        match self {
            Out::Sealed(w) => w.finish().map(|_| ()).map_err(io_err),
            Out::Plain(w) => Ok(w.finalize()?),
        }
    }
}

/// Reads mono 16-bit samples, converting to -1..1.
fn next_block<R: std::io::Read>(it: &mut hound::WavIntoSamples<R, i16>, n: usize, out: &mut Vec<f32>) -> Result<usize> {
    out.clear();
    for s in it.by_ref().take(n) {
        out.push(s? as f32 / 32768.0);
    }
    Ok(out.len())
}

/// Writes `mic` with the echo of `call` removed to `out` (sealed with `key`
/// when given, else a plain WAV). Both inputs must be mono 16-bit; the call
/// track is resampled to the microphone's rate if they differ.
pub fn cancel_echo(mic: &Path, call: &Path, out: &Path, key: Option<&Key>) -> Result<EchoReport> {
    clean_microphone(mic, Some(call), out, key, CleanOptions { echo: true, noise: false })
}

/// Writes a cleaned copy of `mic` to `out`: the echo of `call` removed when
/// `options.echo` (and a call track is given), steady noise lowered when
/// `options.noise`.
pub fn clean_microphone(mic: &Path, call: Option<&Path>, out: &Path, key: Option<&Key>, options: CleanOptions) -> Result<EchoReport> {
    let echo = options.echo && call.is_some();
    if !echo && !options.noise {
        return Err(AudioError::Io("nothing to clean".into()));
    }
    let mic_reader = open(mic, key)?;
    let call_reader = match call.filter(|_| echo) {
        Some(c) => Some(open(c, key)?),
        None => None,
    };
    let ms = mic_reader.spec();
    let cs = call_reader.as_ref().map(|r| r.spec()).unwrap_or(ms);
    for s in [ms, cs] {
        if s.channels != 1 || s.bits_per_sample != 16 || s.sample_format != hound::SampleFormat::Int {
            return Err(AudioError::Io("echo removal needs mono 16-bit tracks".into()));
        }
    }
    let rate = ms.sample_rate;
    // The canceller works in 10 ms frames.
    if rate % 100 != 0 || rate < 8000 {
        return Err(AudioError::Io(format!("echo removal can't use {rate} Hz audio")));
    }
    let frame = (rate / 100) as usize;
    let call_frame = (cs.sample_rate / 100).max(1) as usize;

    let config = Config {
        echo_canceller: echo.then(EchoCanceller::default),
        noise_suppression: options.noise.then(|| NoiseSuppression { level: NoiseSuppressionLevel::High, ..Default::default() }),
        ..Default::default()
    };
    let mut apm = AudioProcessing::builder()
        .config(config)
        .capture_config(StreamConfig::new(rate, 1))
        .render_config(StreamConfig::new(rate, 1))
        .build();

    let mut mic_it = mic_reader.into_samples::<i16>();
    let mut call_it = call_reader.map(|r| r.into_samples::<i16>());
    let mut resampler = Linear::new(cs.sample_rate, rate);
    let mut far: std::collections::VecDeque<f32> = std::collections::VecDeque::with_capacity(frame * 4);
    let mut call_done = call_it.is_none();

    let mut writer = Out::create(out, key, rate)?;
    let (mut cap, mut cap_out) = (Vec::with_capacity(frame), vec![0f32; frame]);
    let (mut render, mut render_out) = (vec![0f32; frame], vec![0f32; frame]);
    let mut call_block = Vec::with_capacity(call_frame);
    let mut pcm = vec![0i16; frame];
    let mut written = 0u64;

    loop {
        let got = next_block(&mut mic_it, frame, &mut cap)?;
        if got == 0 {
            break;
        }
        cap.resize(frame, 0.0);

        while far.len() < frame && !call_done {
            let Some(it) = call_it.as_mut() else { break };
            if next_block(it, call_frame, &mut call_block)? == 0 {
                call_done = true;
            } else {
                far.extend(resampler.process(&call_block));
            }
        }
        for r in render.iter_mut() {
            *r = far.pop_front().unwrap_or(0.0);
        }

        if echo {
            apm.process_render_f32(&[&render], &mut [&mut render_out]).map_err(|e| io_err(format!("{e:?}")))?;
        }
        apm.process_capture_f32(&[&cap], &mut [&mut cap_out]).map_err(|e| io_err(format!("{e:?}")))?;

        for (p, s) in pcm.iter_mut().zip(&cap_out) {
            *p = (s * 32767.0).round().clamp(-32768.0, 32767.0) as i16;
        }
        writer.write(&pcm[..got])?;
        written += got as u64;
    }
    writer.finish()?;

    let stats = apm.statistics();
    Ok(EchoReport {
        sample_rate: rate,
        duration_ms: written * 1000 / rate as u64,
        bytes: 44 + written * 2,
        reduction_db: stats.echo_return_loss_enhancement,
        delay_ms: stats.delay_median_ms,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 48_000;

    /// Deterministic noise-like "speech": bursts of filtered noise.
    fn voice(seed: u32, len: usize) -> Vec<f32> {
        let mut x = seed.wrapping_mul(2_654_435_761).max(1);
        let mut lp = 0.0f32;
        (0..len)
            .map(|i| {
                x ^= x << 13;
                x ^= x >> 17;
                x ^= x << 5;
                let n = (x as f32 / u32::MAX as f32) * 2.0 - 1.0;
                lp = lp * 0.6 + n * 0.4;
                // Syllable-like envelope, about 4 per second.
                let env = (0.5 + 0.5 * ((i as f32 / RATE as f32) * std::f32::consts::TAU * 4.0).sin()).powi(2);
                lp * env * 0.5
            })
            .collect()
    }

    fn write(path: &Path, samples: &[f32]) {
        let spec = hound::WavSpec { channels: 1, sample_rate: RATE, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
        let mut w = hound::WavWriter::create(path, spec).unwrap();
        for s in samples {
            w.write_sample((s * 32767.0) as i16).unwrap();
        }
        w.finalize().unwrap();
    }

    fn read(path: &Path) -> Vec<f32> {
        hound::WavReader::open(path).unwrap().into_samples::<i16>().map(|s| s.unwrap() as f32 / 32768.0).collect()
    }

    fn energy(s: &[f32]) -> f32 {
        s.iter().map(|x| x * x).sum::<f32>() / s.len().max(1) as f32
    }

    fn db(ratio: f32) -> f32 {
        10.0 * ratio.max(1e-12).log10()
    }

    /// 12 s: the call talks the whole time; you talk only in seconds 8–10.
    /// The microphone hears the call 40 ms late at a third of its level.
    #[test]
    fn removes_the_call_echo_and_keeps_your_voice() {
        let dir = tempfile::tempdir().unwrap();
        let len = RATE as usize * 12;
        let call = voice(1, len);
        let you = voice(7, len);
        let delay = RATE as usize * 40 / 1000;
        let you_from = RATE as usize * 8;
        let you_to = RATE as usize * 10;
        let mic: Vec<f32> = (0..len)
            .map(|i| {
                let echo = if i >= delay { call[i - delay] * 0.35 } else { 0.0 };
                let me = if (you_from..you_to).contains(&i) { you[i] } else { 0.0 };
                echo + me
            })
            .collect();
        let (mic_p, call_p, out_p) = (dir.path().join("mic.wav"), dir.path().join("call.wav"), dir.path().join("out.wav"));
        write(&mic_p, &mic);
        write(&call_p, &call);

        let report = cancel_echo(&mic_p, &call_p, &out_p, None).unwrap();
        assert_eq!(report.sample_rate, RATE);
        let out = read(&out_p);
        assert_eq!(out.len(), len, "same length as the microphone track");

        // Echo only (after the canceller has converged): mostly removed.
        let (a, b) = (RATE as usize * 4, RATE as usize * 8);
        let echo_drop = db(energy(&out[a..b]) / energy(&mic[a..b]));
        assert!(echo_drop < -15.0, "echo only reduced by {echo_drop:.1} dB");

        // Your voice (with the call still talking): kept.
        let kept = db(energy(&out[you_from..you_to]) / energy(&you[you_from..you_to]));
        assert!(kept > -6.0, "your voice dropped by {kept:.1} dB");
    }

    /// You talk in seconds 4–6 over a steady hum-and-hiss; the rest is noise only.
    #[test]
    fn lowers_steady_noise_and_keeps_your_voice() {
        let dir = tempfile::tempdir().unwrap();
        let len = RATE as usize * 10;
        let you = voice(7, len);
        let mut x = 99u32;
        let noise: Vec<f32> = (0..len)
            .map(|i| {
                x ^= x << 13;
                x ^= x >> 17;
                x ^= x << 5;
                let hiss = ((x as f32 / u32::MAX as f32) * 2.0 - 1.0) * 0.03;
                let hum = (i as f32 / RATE as f32 * std::f32::consts::TAU * 120.0).sin() * 0.03;
                hiss + hum
            })
            .collect();
        let (from, to) = (RATE as usize * 4, RATE as usize * 6);
        let mic: Vec<f32> = (0..len).map(|i| noise[i] + if (from..to).contains(&i) { you[i] } else { 0.0 }).collect();
        let (mic_p, out_p) = (dir.path().join("mic.wav"), dir.path().join("out.wav"));
        write(&mic_p, &mic);

        clean_microphone(&mic_p, None, &out_p, None, CleanOptions { echo: false, noise: true }).unwrap();
        let out = read(&out_p);
        assert_eq!(out.len(), len);
        let (a, b) = (RATE as usize * 7, RATE as usize * 10);
        let noise_drop = db(energy(&out[a..b]) / energy(&mic[a..b]));
        assert!(noise_drop < -10.0, "noise only reduced by {noise_drop:.1} dB");
        let kept = db(energy(&out[from..to]) / energy(&you[from..to]));
        assert!(kept > -6.0, "your voice dropped by {kept:.1} dB");
    }

    #[test]
    fn rejects_rates_it_cannot_frame() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("odd.wav");
        let spec = hound::WavSpec { channels: 1, sample_rate: 22_050, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
        let mut w = hound::WavWriter::create(&p, spec).unwrap();
        w.write_sample(0i16).unwrap();
        w.finalize().unwrap();
        assert!(cancel_echo(&p, &p, &dir.path().join("o.wav"), None).is_err());
    }
}
