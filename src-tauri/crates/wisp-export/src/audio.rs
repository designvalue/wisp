//! Audio exports, streamed so long meetings never sit in memory:
//! each channel as recorded (WAV copy or FLAC) and a combined mix of the
//! microphone and system channels. Recordings are 16-bit mono WAV.

use crate::{ExportError, Result};
use flacenc::bitsink::ByteSink;
use flacenc::component::{BitRepr, Stream, StreamInfo};
use flacenc::error::Verify;
use flacenc::source::{Fill, FrameBuf};
use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

const BLOCK: usize = 4096;

type Reader = hound::WavReader<wisp_crypto::AudioReader>;

fn open(path: &Path) -> Result<Reader> {
    let r = wisp_crypto::open_wav(path).map_err(|e| ExportError::Other(format!("Can't read {}: {e}", path.display())))?;
    let s = r.spec();
    if s.channels != 1 || s.bits_per_sample != 16 || s.sample_format != hound::SampleFormat::Int {
        return Err(ExportError::Other(format!("{} is not a 16-bit mono recording", path.display())));
    }
    Ok(r)
}

/// A source of 16-bit samples with a known length.
pub struct Samples {
    pub rate: u32,
    pub len: u64,
    iter: Box<dyn Iterator<Item = i16> + Send>,
}

impl Samples {
    pub fn from_wav(path: &Path) -> Result<Self> {
        let r = open(path)?;
        let rate = r.spec().sample_rate;
        let len = r.duration() as u64;
        // A truncated file (e.g. after a crash) ends early: stop there, never invent samples.
        Ok(Self { rate, len, iter: Box::new(r.into_samples::<i16>().map_while(|s| s.ok())) })
    }

    /// Microphone and system mixed into one track at the first track's rate.
    /// Shorter tracks are padded with silence; the sum is clipped, not scaled,
    /// so a single speaker keeps their loudness.
    pub fn mix(a: Samples, b: Samples) -> Self {
        let rate = a.rate;
        let b = Linear::new(b, rate);
        let len = a.len.max(b.len);
        let mut ai = a.iter;
        let mut bi = b;
        let iter = (0..len).map(move |_| {
            let x = ai.next().unwrap_or(0) as i32 + bi.next().unwrap_or(0) as i32;
            x.clamp(i16::MIN as i32, i16::MAX as i32) as i16
        });
        Self { rate, len, iter: Box::new(iter) }
    }
}

impl Iterator for Samples {
    type Item = i16;
    fn next(&mut self) -> Option<i16> {
        self.iter.next()
    }
}

/// Streaming linear-interpolation resampler (adequate for a listening mix;
/// transcription uses its own band-limited resampler).
struct Linear {
    src: Samples,
    step: f64,
    pos: f64,
    prev: f32,
    cur: f32,
    taken: u64,
    len: u64,
    emitted: u64,
}

impl Linear {
    fn new(mut src: Samples, to: u32) -> Self {
        let step = src.rate as f64 / to as f64;
        let len = if src.rate == to { src.len } else { (src.len as f64 / step).ceil() as u64 };
        let prev = src.next().map(f32::from).unwrap_or(0.0);
        let cur = src.next().map(f32::from).unwrap_or(prev);
        Self { src, step, pos: 0.0, prev, cur, taken: 2, len, emitted: 0 }
    }
}

impl Iterator for Linear {
    type Item = i16;
    fn next(&mut self) -> Option<i16> {
        if self.emitted >= self.len {
            return None;
        }
        while self.pos >= 1.0 {
            self.prev = self.cur;
            self.cur = self.src.next().map(f32::from).unwrap_or(self.prev);
            self.taken += 1;
            self.pos -= 1.0;
        }
        let v = self.prev + (self.cur - self.prev) * self.pos as f32;
        self.pos += self.step;
        self.emitted += 1;
        Some(v.round().clamp(i16::MIN as f32, i16::MAX as f32) as i16)
    }
}

fn cancelled(c: &AtomicBool) -> Result<()> {
    if c.load(Ordering::Relaxed) {
        Err(ExportError::Cancelled)
    } else {
        Ok(())
    }
}

/// A canonical 44-byte header, so WAV can be streamed into a ZIP.
pub fn write_wav<W: Write>(mut s: Samples, out: &mut W, cancel: &AtomicBool) -> Result<u64> {
    let data_len = s.len * 2;
    if data_len > u32::MAX as u64 - 36 {
        return Err(ExportError::Other("This recording is too long for one WAV file; export it as FLAC.".into()));
    }
    let mut h = Vec::with_capacity(44);
    h.extend_from_slice(b"RIFF");
    h.extend_from_slice(&((36 + data_len) as u32).to_le_bytes());
    h.extend_from_slice(b"WAVEfmt ");
    h.extend_from_slice(&16u32.to_le_bytes());
    h.extend_from_slice(&1u16.to_le_bytes()); // PCM
    h.extend_from_slice(&1u16.to_le_bytes()); // mono
    h.extend_from_slice(&s.rate.to_le_bytes());
    h.extend_from_slice(&(s.rate * 2).to_le_bytes());
    h.extend_from_slice(&2u16.to_le_bytes());
    h.extend_from_slice(&16u16.to_le_bytes());
    h.extend_from_slice(b"data");
    h.extend_from_slice(&(data_len as u32).to_le_bytes());
    out.write_all(&h)?;
    let mut buf = Vec::with_capacity(BLOCK * 2);
    let mut written = 0u64;
    loop {
        buf.clear();
        for v in s.by_ref().take(BLOCK) {
            buf.extend_from_slice(&v.to_le_bytes());
        }
        if buf.is_empty() {
            break;
        }
        written += buf.len() as u64 / 2;
        out.write_all(&buf)?;
        cancelled(cancel)?;
    }
    // A short source (truncated file) is padded with silence so the header stays true.
    let missing = s.len.saturating_sub(written);
    let zeros = vec![0u8; BLOCK * 2];
    let mut left = missing * 2;
    while left > 0 {
        let n = left.min(zeros.len() as u64) as usize;
        out.write_all(&zeros[..n])?;
        left -= n as u64;
    }
    Ok(44 + data_len)
}

/// Lossless FLAC, written frame by frame.
pub fn write_flac<W: Write>(mut s: Samples, out: &mut W, cancel: &AtomicBool) -> Result<()> {
    let flac_err = |e: String| ExportError::Other(format!("FLAC: {e}"));
    let config = flacenc::config::Encoder::default().into_verified().map_err(|(_, e)| flac_err(format!("{e:?}")))?;
    let total = s.len as usize;
    let mut info = StreamInfo::new(s.rate as usize, 1, 16).map_err(|e| flac_err(format!("{e:?}")))?;
    info.set_total_samples(total);
    let block = if total > 0 && total < BLOCK { total } else { BLOCK };
    info.set_block_sizes(block, block).map_err(|e| flac_err(format!("{e:?}")))?;
    // Frame sizes and MD5 are left as "unknown" (0), which the format allows,
    // so the header can be written before the audio.
    let header = Stream::with_stream_info(info.clone());
    let mut sink = ByteSink::new();
    header.write(&mut sink).map_err(|e| flac_err(format!("{e:?}")))?;
    out.write_all(sink.as_slice())?;

    let mut fb = FrameBuf::with_size(1, block).map_err(|e| flac_err(format!("{e:?}")))?;
    let mut chunk: Vec<i32> = Vec::with_capacity(block);
    let mut frame_no = 0usize;
    let mut done = 0usize;
    while done < total {
        chunk.clear();
        let want = block.min(total - done);
        chunk.extend(s.by_ref().take(want).map(i32::from));
        chunk.resize(want, 0); // pad a truncated source with silence
        if want < block {
            fb.resize(want);
        }
        fb.fill_interleaved(&chunk).map_err(|e| flac_err(format!("{e:?}")))?;
        let frame = flacenc::encode_fixed_size_frame(&config, &fb, frame_no, &info).map_err(|e| flac_err(format!("{e:?}")))?;
        sink.clear();
        frame.write(&mut sink).map_err(|e| flac_err(format!("{e:?}")))?;
        out.write_all(sink.as_slice())?;
        frame_no += 1;
        done += want;
        if frame_no.is_multiple_of(64) {
            cancelled(cancel)?;
        }
    }
    Ok(())
}
