//! Pure sample helpers, kept free of device code so they are unit-testable.

use cpal::{FromSample, Sample};

/// Averages interleaved frames down to mono f32.
pub fn downmix<T>(interleaved: &[T], channels: usize) -> Vec<f32>
where
    T: Sample,
    f32: FromSample<T>,
{
    let channels = channels.max(1);
    interleaved
        .chunks(channels)
        .map(|frame| frame.iter().map(|&s| f32::from_sample(s)).sum::<f32>() / frame.len() as f32)
        .collect()
}

/// Returns (rms, peak), both clamped to 0.0–1.0.
pub fn measure(samples: &[f32]) -> (f32, f32) {
    if samples.is_empty() {
        return (0.0, 0.0);
    }
    let mut sum_sq = 0.0f32;
    let mut peak = 0.0f32;
    for &s in samples {
        sum_sq += s * s;
        peak = peak.max(s.abs());
    }
    ((sum_sq / samples.len() as f32).sqrt().min(1.0), peak.min(1.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn downmix_averages_stereo_frames() {
        let stereo = [1.0f32, 0.0, -0.5, -0.5, 0.25, 0.75];
        assert_eq!(downmix(&stereo, 2), vec![0.5, -0.5, 0.5]);
    }

    #[test]
    fn downmix_converts_integer_samples() {
        let mono = downmix(&[i16::MAX, 0, i16::MIN], 1);
        assert!((mono[0] - 1.0).abs() < 1e-3);
        assert_eq!(mono[1], 0.0);
        assert!((mono[2] + 1.0).abs() < 1e-3);
    }

    #[test]
    fn measure_full_scale_square_wave() {
        let (rms, peak) = measure(&[1.0, -1.0, 1.0, -1.0]);
        assert!((rms - 1.0).abs() < 1e-6);
        assert_eq!(peak, 1.0);
    }

    #[test]
    fn measure_silence_and_empty() {
        assert_eq!(measure(&[0.0; 16]), (0.0, 0.0));
        assert_eq!(measure(&[]), (0.0, 0.0));
    }
}
