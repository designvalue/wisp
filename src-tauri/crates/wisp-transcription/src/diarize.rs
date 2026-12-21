//! Speaker diarization with sherpa-onnx (Apache-2.0): pyannote segmentation
//! 3.0 finds speaker turns, CAM++ voice embeddings cluster them into
//! speakers (FR-06.10, ML-07). It estimates *who spoke when*, never who a
//! person is: speakers stay "Speaker N" until the user names them (or Wisp
//! recognises a voice the user named before, ADR 0014).
//!
//! Clustering a long call turn by turn leaves many stray "speakers": short
//! replies, crosstalk and noise get voiceprints too far from anyone's. So
//! after clustering, each speaker gets a voiceprint from its clearest turns,
//! speakers whose voices match are merged, and fragments join the closest
//! real speaker ([`consolidate`]).

use std::collections::HashMap;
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

/// A speaker's voiceprint: the mean of the voice embeddings of its clearest
/// turns, unit length. Compared by cosine similarity.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Voice {
    pub speaker: i32,
    pub embedding: Vec<f32>,
    pub speech_ms: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Diarization {
    pub turns: Vec<Turn>,
    /// One per speaker with enough clear speech for a voiceprint.
    #[serde(default)]
    pub voices: Vec<Voice>,
}

/// Tuned on synthetic multi-voice meetings; override with
/// `WISP_DIARIZE_THRESHOLD` when evaluating.
pub const DEFAULT_THRESHOLD: f32 = 0.7;

/// Two speakers whose voiceprints are at least this similar are one person.
/// On test meetings one person split in two scored 0.64–0.77 and two
/// different (even similar-sounding) people at most 0.56.
pub const MERGE_SIMILARITY: f32 = 0.6;
/// A fragment joins the closest real speaker when at least this similar.
pub const ABSORB_SIMILARITY: f32 = 0.3;
/// Less speech than this is a fragment, not a speaker of its own.
pub const MIN_SPEAKER_MS: i64 = 5_000;

/// Turns shorter than this give unreliable voiceprints.
const MIN_TURN_MS: i64 = 1_000;
/// At most this much audio from one turn, and this many turns per speaker.
const MAX_TURN_MS: i64 = 8_000;
const MAX_TURNS: usize = 12;

pub struct Diarizer {
    inner: sherpa_onnx::OfflineSpeakerDiarization,
    voices: sherpa_onnx::SpeakerEmbeddingExtractor,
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
        let voices = sherpa_onnx::SpeakerEmbeddingExtractor::create(&sherpa_onnx::SpeakerEmbeddingExtractorConfig {
            model: Some(embedding.to_string_lossy().into_owned()),
            num_threads: threads,
            ..Default::default()
        })
        .ok_or_else(|| TranscriptionError::Model("could not load the voice model".into()))?;
        Ok(Self { inner, voices })
    }

    /// Speaker turns for 16 kHz mono audio, sorted by start time, with a
    /// voiceprint per speaker.
    pub fn run(&self, samples: &[f32], mut progress: impl FnMut(i32)) -> Result<Diarization> {
        debug_assert_eq!(self.inner.sample_rate() as u32, SAMPLE_RATE);
        // Too short to tell voices apart.
        if samples.len() < SAMPLE_RATE as usize {
            return Ok(Diarization::default());
        }
        let result = self
            .inner
            .process_with_callback(samples, |done, total| {
                if total > 0 {
                    progress(done * 90 / total);
                }
            })
            .ok_or_else(|| TranscriptionError::Inference("speaker detection failed".into()))?;
        let turns: Vec<Turn> = result
            .sort_by_start_time()
            .into_iter()
            .map(|s| Turn { start_ms: (s.start * 1000.0).round() as i64, end_ms: (s.end * 1000.0).round() as i64, speaker: s.speaker })
            .collect();

        let clusters: Vec<Cluster> = speakers(&turns)
            .into_iter()
            .map(|speaker| Cluster { speaker, embedding: self.voiceprint(samples, &turns, speaker), speech_ms: speech(&turns, speaker) })
            .collect();
        progress(97);
        // `WISP_DIARIZE_RAW=1` keeps clustering's speakers, for comparison.
        let map = if std::env::var_os("WISP_DIARIZE_RAW").is_some() {
            clusters.iter().map(|c| (c.speaker, Some(c.speaker))).collect()
        } else {
            consolidate(&clusters)
        };
        let out = apply(&turns, &clusters, &map);
        progress(100);
        Ok(out)
    }

    /// Mean embedding of a speaker's longest turns (all of its speech
    /// together when no turn is long enough on its own).
    fn voiceprint(&self, samples: &[f32], turns: &[Turn], speaker: i32) -> Option<Vec<f32>> {
        let mut own: Vec<&Turn> = turns.iter().filter(|t| t.speaker == speaker).collect();
        own.sort_by_key(|t| std::cmp::Reverse(t.end_ms - t.start_ms));
        let clip = |t: &Turn| {
            let len = (t.end_ms - t.start_ms).min(MAX_TURN_MS);
            let mid = (t.start_ms + t.end_ms) / 2;
            let (a, b) = (ms_to_index(mid - len / 2, samples.len()), ms_to_index(mid + len / 2, samples.len()));
            &samples[a..b]
        };
        let long: Vec<&[f32]> = own.iter().filter(|t| t.end_ms - t.start_ms >= MIN_TURN_MS).take(MAX_TURNS).map(|t| clip(t)).collect();
        let parts: Vec<Vec<f32>> = if long.is_empty() {
            let joined: Vec<f32> = own.iter().flat_map(|t| clip(t).iter().copied()).collect();
            if joined.len() < (SAMPLE_RATE as usize * MIN_TURN_MS as usize / 1000) {
                return None;
            }
            self.embed(&joined).into_iter().collect()
        } else {
            long.iter().filter_map(|a| self.embed(a)).collect()
        };
        mean(&parts.iter().map(|e| (e.as_slice(), 1.0)).collect::<Vec<_>>())
    }

    fn embed(&self, audio: &[f32]) -> Option<Vec<f32>> {
        let stream = self.voices.create_stream()?;
        stream.accept_waveform(SAMPLE_RATE as i32, audio);
        stream.input_finished();
        if !self.voices.is_ready(&stream) {
            return None;
        }
        self.voices.compute(&stream).map(unit)
    }
}

fn ms_to_index(ms: i64, len: usize) -> usize {
    ((ms.max(0) as usize) * SAMPLE_RATE as usize / 1000).min(len)
}

fn speakers(turns: &[Turn]) -> Vec<i32> {
    let mut s: Vec<i32> = turns.iter().map(|t| t.speaker).collect();
    s.sort_unstable();
    s.dedup();
    s
}

fn speech(turns: &[Turn], speaker: i32) -> i64 {
    turns.iter().filter(|t| t.speaker == speaker).map(|t| t.end_ms - t.start_ms).sum()
}

/// Scales a vector to unit length (cosine similarity is then a dot product).
pub fn unit(mut v: Vec<f32>) -> Vec<f32> {
    let n = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if n > 0.0 {
        v.iter_mut().for_each(|x| *x /= n);
    }
    v
}

/// Cosine similarity of two voiceprints (0 when their sizes differ).
pub fn similarity(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }
    let dot: f32 = a.iter().zip(b).map(|(x, y)| x * y).sum();
    let na = a.iter().map(|x| x * x).sum::<f32>().sqrt();
    let nb = b.iter().map(|x| x * x).sum::<f32>().sqrt();
    if na == 0.0 || nb == 0.0 {
        0.0
    } else {
        dot / (na * nb)
    }
}

/// Weighted mean of unit vectors, back to unit length.
pub fn mean(parts: &[(&[f32], f32)]) -> Option<Vec<f32>> {
    let dim = parts.first()?.0.len();
    let mut out = vec![0.0f32; dim];
    for (v, w) in parts {
        if v.len() != dim {
            continue;
        }
        let v = unit(v.to_vec());
        out.iter_mut().zip(&v).for_each(|(o, x)| *o += x * w);
    }
    Some(unit(out))
}

/// One speaker as clustering left it.
#[derive(Debug, Clone)]
pub struct Cluster {
    pub speaker: i32,
    pub embedding: Option<Vec<f32>>,
    pub speech_ms: i64,
}

/// Which final speaker each clustered speaker becomes (`None`: too little
/// speech to say whose it is; its lines take a neighbouring turn's speaker
/// or none, see `merge::attribute`). Final speakers are numbered from 0.
pub fn consolidate(clusters: &[Cluster]) -> HashMap<i32, Option<i32>> {
    // Groups of clustered speakers, each with a combined voiceprint.
    struct Group {
        members: Vec<i32>,
        embedding: Vec<f32>,
        speech_ms: i64,
    }
    let with_voice: Vec<&Cluster> = clusters.iter().filter(|c| c.embedding.is_some()).collect();
    let real = |c: &&Cluster| c.speech_ms >= MIN_SPEAKER_MS;
    // A short recording may have no "real" speaker yet: then all count.
    let any_real = with_voice.iter().any(real);
    let (mut groups, fragments): (Vec<Group>, Vec<&Cluster>) = {
        let (big, small): (Vec<&Cluster>, Vec<&Cluster>) = with_voice.iter().partition(|c| !any_real || real(c));
        (
            big.into_iter()
                .map(|c| Group { members: vec![c.speaker], embedding: c.embedding.clone().unwrap_or_default(), speech_ms: c.speech_ms })
                .collect(),
            small,
        )
    };

    // Merge the most similar pair until no two are alike.
    loop {
        let mut best: Option<(usize, usize, f32)> = None;
        for i in 0..groups.len() {
            for j in i + 1..groups.len() {
                let s = similarity(&groups[i].embedding, &groups[j].embedding);
                if s >= MERGE_SIMILARITY && best.is_none_or(|b| s > b.2) {
                    best = Some((i, j, s));
                }
            }
        }
        let Some((i, j, _)) = best else { break };
        let b = groups.remove(j);
        let a = &mut groups[i];
        let (wa, wb) = (a.speech_ms as f32, b.speech_ms as f32);
        a.embedding = mean(&[(&a.embedding, wa), (&b.embedding, wb)]).unwrap_or_default();
        a.members.extend(b.members);
        a.speech_ms += b.speech_ms;
    }

    // Fragments join the closest group, or stand alone if nobody is close.
    for f in fragments {
        let e = f.embedding.as_deref().unwrap_or_default();
        let closest = groups
            .iter()
            .enumerate()
            .map(|(i, g)| (i, similarity(e, &g.embedding)))
            .max_by(|a, b| a.1.total_cmp(&b.1));
        match closest {
            Some((i, s)) if s >= ABSORB_SIMILARITY => {
                groups[i].members.push(f.speaker);
                groups[i].speech_ms += f.speech_ms;
            }
            _ => groups.push(Group { members: vec![f.speaker], embedding: e.to_vec(), speech_ms: f.speech_ms }),
        }
    }

    let mut map: HashMap<i32, Option<i32>> = clusters.iter().map(|c| (c.speaker, None)).collect();
    for (n, g) in groups.iter().enumerate() {
        for m in &g.members {
            map.insert(*m, Some(n as i32));
        }
    }
    map
}

/// Relabels turns by `map` (dropping unassigned ones, joining neighbours of
/// the same speaker) and gives each final speaker its combined voiceprint.
pub fn apply(turns: &[Turn], clusters: &[Cluster], map: &HashMap<i32, Option<i32>>) -> Diarization {
    let mut out: Vec<Turn> = Vec::new();
    for t in turns {
        let Some(Some(s)) = map.get(&t.speaker) else { continue };
        match out.last_mut() {
            Some(last) if last.speaker == *s && t.start_ms <= last.end_ms + 200 => last.end_ms = last.end_ms.max(t.end_ms),
            _ => out.push(Turn { speaker: *s, ..*t }),
        }
    }
    let mut finals: Vec<i32> = map.values().flatten().copied().collect();
    finals.sort_unstable();
    finals.dedup();
    let voices = finals
        .into_iter()
        .filter_map(|s| {
            let members: Vec<&Cluster> = clusters.iter().filter(|c| map.get(&c.speaker) == Some(&Some(s))).collect();
            let parts: Vec<(&[f32], f32)> =
                members.iter().filter_map(|c| c.embedding.as_deref().map(|e| (e, c.speech_ms as f32))).collect();
            let speech_ms = speech(&out, s);
            mean(&parts).map(|embedding| Voice { speaker: s, embedding, speech_ms })
        })
        .collect();
    Diarization { turns: out, voices }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(speaker: i32, e: Option<[f32; 3]>, secs: i64) -> Cluster {
        Cluster { speaker, embedding: e.map(|e| unit(e.to_vec())), speech_ms: secs * 1000 }
    }

    #[test]
    fn similar_voices_are_one_speaker_and_fragments_join_the_closest() {
        let clusters = [
            c(0, Some([1.0, 0.0, 0.0]), 60),
            c(1, Some([0.0, 1.0, 0.0]), 50),
            c(2, Some([0.95, 0.1, 0.0]), 40), // the same person as 0
            c(3, Some([0.2, 0.9, 0.1]), 2),   // a short reply by 1
            c(4, None, 0),                    // too short to tell
        ];
        let m = consolidate(&clusters);
        assert_eq!(m[&0], m[&2]);
        assert_eq!(m[&3], m[&1]);
        assert_ne!(m[&0], m[&1]);
        assert_eq!(m[&4], None);
        let mut finals: Vec<i32> = m.values().flatten().copied().collect();
        finals.sort();
        finals.dedup();
        assert_eq!(finals, vec![0, 1], "numbered from 0");
    }

    #[test]
    fn different_voices_stay_apart() {
        let clusters = [c(0, Some([1.0, 0.0, 0.0]), 30), c(1, Some([0.0, 1.0, 0.0]), 30), c(2, Some([0.0, 0.0, 1.0]), 30)];
        let m = consolidate(&clusters);
        let mut finals: Vec<i32> = m.values().flatten().copied().collect();
        finals.sort();
        finals.dedup();
        assert_eq!(finals.len(), 3);
    }

    #[test]
    fn a_fragment_unlike_anyone_stays_its_own_speaker() {
        let m = consolidate(&[c(0, Some([1.0, 0.0, 0.0]), 30), c(1, Some([0.0, 0.0, 1.0]), 2)]);
        assert!(m[&1].is_some());
        assert_ne!(m[&0], m[&1]);
    }

    #[test]
    fn a_short_recording_keeps_its_speakers() {
        let m = consolidate(&[c(0, Some([1.0, 0.0, 0.0]), 2), c(1, Some([0.0, 1.0, 0.0]), 3)]);
        assert_ne!(m[&0], m[&1]);
        assert!(m[&0].is_some() && m[&1].is_some());
    }

    #[test]
    fn apply_relabels_joins_and_drops() {
        let turns = [
            Turn { start_ms: 0, end_ms: 1000, speaker: 5 },
            Turn { start_ms: 1100, end_ms: 2000, speaker: 7 }, // merged into 5's speaker
            Turn { start_ms: 2500, end_ms: 3000, speaker: 9 }, // dropped
            Turn { start_ms: 3000, end_ms: 4000, speaker: 6 },
        ];
        let clusters = [c(5, Some([1.0, 0.0, 0.0]), 1), c(7, Some([1.0, 0.0, 0.0]), 1), c(6, Some([0.0, 1.0, 0.0]), 1), c(9, None, 0)];
        let map: HashMap<i32, Option<i32>> = [(5, Some(0)), (7, Some(0)), (6, Some(1)), (9, None)].into();
        let d = apply(&turns, &clusters, &map);
        assert_eq!(
            d.turns,
            vec![Turn { start_ms: 0, end_ms: 2000, speaker: 0 }, Turn { start_ms: 3000, end_ms: 4000, speaker: 1 }]
        );
        assert_eq!(d.voices.len(), 2);
        assert!((similarity(&d.voices[0].embedding, &[1.0, 0.0, 0.0]) - 1.0).abs() < 1e-5);
    }
}
