//! Compares voiceprints across recordings, for tuning recognition:
//!
//!   cargo run --release -p wisp-transcription --example voices -- <models dir> a.wav a.truth b.wav b.truth
//!
//! Each found speaker is named after the real speaker it mostly is (truth
//! files: `start_ms end_ms name`), then every voice in a is scored against
//! every voice in b.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use wisp_transcription::diarize::{similarity, Diarizer, Voice};

fn named(d: &Diarizer, wav: &str, truth: &str) -> Vec<(String, Voice)> {
    let samples = wisp_transcription::load_audio_16k(Path::new(wav)).expect("audio");
    let r = d.run(&samples, |_| {}).expect("diarize");
    let truth: Vec<(i64, i64, String)> = std::fs::read_to_string(truth)
        .expect("truth")
        .lines()
        .filter_map(|l| {
            let mut p = l.split_whitespace();
            Some((p.next()?.parse().ok()?, p.next()?.parse().ok()?, p.next()?.to_string()))
        })
        .collect();
    r.voices
        .into_iter()
        .map(|v| {
            let mut by: HashMap<&str, i64> = HashMap::new();
            for t in r.turns.iter().filter(|t| t.speaker == v.speaker) {
                for (a, b, n) in &truth {
                    *by.entry(n).or_default() += (t.end_ms.min(*b) - t.start_ms.max(*a)).max(0);
                }
            }
            let name = by.into_iter().max_by_key(|x| x.1).map(|x| x.0.to_string()).unwrap_or_default();
            (name, v)
        })
        .collect()
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let m = PathBuf::from(&a[0]);
    let d = Diarizer::load(&m.join("pyannote-segmentation-3.0.onnx"), &m.join("3dspeaker-campplus-voxceleb-16k.onnx"), None).expect("models");
    let x = named(&d, &a[1], &a[2]);
    let y = named(&d, &a[3], &a[4]);
    let (mut same, mut diff) = (Vec::new(), Vec::new());
    for (na, va) in &x {
        for (nb, vb) in &y {
            let s = similarity(&va.embedding, &vb.embedding);
            println!("  {na:>8} vs {nb:<8} {s:.2}");
            if na == nb { same.push(s) } else { diff.push(s) }
        }
    }
    let f = |v: &[f32]| v.iter().copied().fold((f32::MAX, f32::MIN), |(lo, hi), s| (lo.min(s), hi.max(s)));
    println!("same person: {:?}  different: {:?}", f(&same), f(&diff));
}
