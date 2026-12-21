//! Speaker detection on a WAV file, for tuning:
//!
//!   cargo run --release -p wisp-transcription --example diarize -- <models dir> meeting.wav [truth.txt]
//!
//! Prints how many speakers were found and how much speech each has. With a
//! truth file (`start_ms end_ms name` per line) it also prints which real
//! speaker each found speaker mostly is, and the share of speech labelled
//! with the right speaker (each found speaker mapped to its main real one).

use std::collections::HashMap;
use std::path::PathBuf;

use wisp_transcription::diarize::Diarizer;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let models = PathBuf::from(&args[0]);
    let samples = wisp_transcription::load_audio_16k(std::path::Path::new(&args[1])).expect("read audio");
    let d = Diarizer::load(
        &models.join("pyannote-segmentation-3.0.onnx"),
        &models.join("3dspeaker-campplus-voxceleb-16k.onnx"),
        None,
    )
    .expect("load models");
    let t = std::time::Instant::now();
    let r = d.run(&samples, |_| {}).expect("diarize");
    println!("{} speakers, {} turns, {} voiceprints in {:.1}s", count(&r.turns), r.turns.len(), r.voices.len(), t.elapsed().as_secs_f32());
    if std::env::var_os("WISP_SHOW_SIMILARITY").is_some() {
        for a in &r.voices {
            let row: Vec<String> = r.voices.iter().map(|b| format!("{:.2}", wisp_transcription::diarize::similarity(&a.embedding, &b.embedding))).collect();
            println!("  sim {} ({:.0}s): {}", a.speaker, a.speech_ms as f32 / 1000.0, row.join(" "));
        }
    }
    let mut speech: HashMap<i32, i64> = HashMap::new();
    for t in &r.turns {
        *speech.entry(t.speaker).or_default() += t.end_ms - t.start_ms;
    }
    let mut v: Vec<_> = speech.into_iter().collect();
    v.sort();
    for (s, ms) in &v {
        println!("  speaker {s}: {:.1}s", *ms as f32 / 1000.0);
    }
    let Some(truth) = args.get(2) else { return };
    let truth: Vec<(i64, i64, String)> = std::fs::read_to_string(truth)
        .expect("truth")
        .lines()
        .filter_map(|l| {
            let mut p = l.split_whitespace();
            Some((p.next()?.parse().ok()?, p.next()?.parse().ok()?, p.next()?.to_string()))
        })
        .collect();
    // Overlap of each found speaker with each real one.
    let mut m: HashMap<(i32, String), i64> = HashMap::new();
    for t in &r.turns {
        for (a, b, name) in &truth {
            let o = (t.end_ms.min(*b) - t.start_ms.max(*a)).max(0);
            if o > 0 {
                *m.entry((t.speaker, name.clone())).or_default() += o;
            }
        }
    }
    let mut right = 0i64;
    let mut total = 0i64;
    for (s, _) in &v {
        let mut by: Vec<(String, i64)> = m.iter().filter(|((sp, _), _)| sp == s).map(|((_, n), o)| (n.clone(), *o)).collect();
        by.sort_by_key(|a| std::cmp::Reverse(a.1));
        total += by.iter().map(|x| x.1).sum::<i64>();
        right += by.first().map(|x| x.1).unwrap_or(0);
        println!("  speaker {s} → {:?}", by.iter().map(|(n, o)| format!("{n} {:.1}s", *o as f32 / 1000.0)).collect::<Vec<_>>());
    }
    println!("purity {:.1}%", right as f32 * 100.0 / total.max(1) as f32);
}

fn count(turns: &[wisp_transcription::diarize::Turn]) -> usize {
    let mut s: Vec<i32> = turns.iter().map(|t| t.speaker).collect();
    s.sort();
    s.dedup();
    s.len()
}
