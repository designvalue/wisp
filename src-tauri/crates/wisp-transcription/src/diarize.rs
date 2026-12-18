//! Speaker diarization with sherpa-onnx (Apache-2.0): pyannote segmentation
//! 3.0 finds speaker turns, CAM++ voice embeddings cluster them into
//! speakers (FR-06.10, ML-07). It estimates *who spoke when*, never who a
//! person is: speakers stay "Speaker N" until the user names them.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::{Result, TranscriptionError, SAMPLE_RATE};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Turn {
    pub start_ms: i64,
    pub end_ms: i64,
    pub speaker: i32,
}

/// Tuned on synthetic multi-voice meetings; override with
/// `WISP_DIARIZE_THRESHOLD` when evaluating.
pub const DEFAULT_THRESHOLD: f32 = 0.7;

pub struct Diarizer {
    inner: sherpa_onnx::OfflineSpeakerDiarization,
}

impl Diarizer {
    /// `num_speakers` fixes the speaker count when the user knows it;
    /// otherwise it is estimated by clustering (no hard cap, ML-11).
    pub fn load(segmentation: &Path, embedding: &Path, num_speakers: Option<i32>) -> Result<Self> {
        let threads = std::thread::available_parallelism().map(|n| n.get().clamp(1, 4) as i32).unwrap_or(2);
        let mut config = sherpa_onnx::OfflineSpeakerDiarizationConfig::default();
        config.segmentation.pyannote.model = Some(segmentation.to_string_lossy().into_owned());
        config.segmentation.num_threads = threads;
        config.embedding.model = Some(embedding.to_string_lossy().into_owned());
        config.embedding.num_threads = threads;
        if let Some(n) = num_speakers.filter(|n| *n > 0) {
            config.clustering.num_clusters = n;
        } else {
            // Cosine-distance threshold for a new speaker; sherpa-onnx's
            // recommended range is 0.5–0.9 (higher = fewer speakers).
            config.clustering.threshold = std::env::var("WISP_DIARIZE_THRESHOLD")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(DEFAULT_THRESHOLD);
        }
        let inner = sherpa_onnx::OfflineSpeakerDiarization::create(&config)
            .ok_or_else(|| TranscriptionError::Model("could not load the speaker models".into()))?;
        Ok(Self { inner })
    }

    /// Speaker turns for 16 kHz mono audio, sorted by start time.
    pub fn run(&self, samples: &[f32], mut progress: impl FnMut(i32)) -> Result<Vec<Turn>> {
        debug_assert_eq!(self.inner.sample_rate() as u32, SAMPLE_RATE);
        // Too short to tell voices apart.
        if samples.len() < SAMPLE_RATE as usize {
            return Ok(vec![]);
        }
        let result = self
            .inner
            .process_with_callback(samples, |done, total| {
                if total > 0 {
                    progress(done * 100 / total);
                }
            })
            .ok_or_else(|| TranscriptionError::Inference("speaker detection failed".into()))?;
        Ok(result
            .sort_by_start_time()
            .into_iter()
            .map(|s| Turn {
                start_ms: (s.start * 1000.0).round() as i64,
                end_ms: (s.end * 1000.0).round() as i64,
                speaker: s.speaker,
            })
            .collect())
    }
}
