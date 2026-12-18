//! Streaming linear resampler used only when a device is replaced mid-recording
//! by one with a different sample rate, so the file keeps its original rate.
//! (Band-limited resampling for speech recognition lives in
//! `wisp-transcription`; this path only has to keep audio intelligible.)

pub struct Linear {
    /// Input samples per output sample.
    step: f64,
    /// Position of the next output sample, relative to `prev` (0 = prev).
    pos: f64,
    prev: Option<f32>,
}

impl Linear {
    pub fn new(from: u32, to: u32) -> Self {
        Self { step: from.max(1) as f64 / to.max(1) as f64, pos: 0.0, prev: None }
    }

    pub fn is_identity(&self) -> bool {
        self.step == 1.0
    }

    pub fn process(&mut self, input: &[f32]) -> Vec<f32> {
        if self.is_identity() || input.is_empty() {
            return input.to_vec();
        }
        // Virtual signal: [prev, input...]; index 0 is prev (or input[0] at start).
        let first = self.prev.unwrap_or(input[0]);
        let at = |i: usize| if i == 0 { first } else { input[i - 1] };
        let len = input.len() + 1;
        let mut out = Vec::with_capacity((input.len() as f64 / self.step) as usize + 2);
        while self.pos + 1.0 < len as f64 {
            let i = self.pos.floor() as usize;
            let frac = (self.pos - i as f64) as f32;
            out.push(at(i) + (at(i + 1) - at(i)) * frac);
            self.pos += self.step;
        }
        self.pos -= input.len() as f64;
        self.prev = Some(input[input.len() - 1]);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_passes_through() {
        let mut r = Linear::new(48_000, 48_000);
        assert_eq!(r.process(&[0.1, 0.2]), vec![0.1, 0.2]);
    }

    #[test]
    fn keeps_duration_across_chunks() {
        // 44.1 kHz device replaced into a 48 kHz file: 1 s in ≈ 1 s out.
        let mut r = Linear::new(44_100, 48_000);
        let mut total = 0;
        for _ in 0..100 {
            total += r.process(&vec![0.5; 441]).len();
        }
        assert!((total as i64 - 48_000).abs() <= 2, "{total}");
    }

    #[test]
    fn downsampling_preserves_dc_level() {
        let mut r = Linear::new(48_000, 16_000);
        let out = r.process(&vec![0.25; 4800]);
        assert!((out.len() as i64 - 1600).abs() <= 1);
        assert!(out.iter().all(|s| (s - 0.25).abs() < 1e-6));
    }
}
