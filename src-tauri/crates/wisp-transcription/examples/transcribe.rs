//! `cargo run --release -p wisp-transcription --example transcribe -- <model.bin> <audio.wav> [lang]`
//! With `WISP_MODELS=<dir>` it also uses voice detection and speaker labels
//! from that folder (the app's models directory).
use std::path::PathBuf;
use std::sync::{atomic::AtomicBool, Arc};

use wisp_transcription::{diarize::Diarizer, merge::attribute};

fn main() {
    let mut a = std::env::args().skip(1);
    let model = a.next().expect("model path");
    let wav = a.next().expect("wav path");
    let language = a.next();
    let dir = std::env::var_os("WISP_MODELS").map(PathBuf::from);
    let vad_model = dir.as_ref().map(|d| d.join("ggml-silero-v6.2.0.bin"));

    let t0 = std::time::Instant::now();
    let samples = wisp_transcription::load_audio_16k(wav.as_ref()).expect("audio");
    let tr = wisp_transcription::Transcriber::load(model.as_ref()).expect("model");
    println!("loaded in {:?}; audio {:.1}s; vad {}", t0.elapsed(), samples.len() as f32 / 16_000.0, vad_model.is_some());
    let t1 = std::time::Instant::now();
    let options = wisp_transcription::Options { language, vad_model, ..Default::default() };
    let out = tr.transcribe(&samples, &options, |_| {}, Arc::new(AtomicBool::new(false))).expect("transcribe");
    println!("transcribed in {:?}; language {:?}", t1.elapsed(), out.language);

    let turns = match &dir {
        Some(d) => {
            let t2 = std::time::Instant::now();
            let embedding = std::env::var_os("WISP_EMBEDDING").map(PathBuf::from).unwrap_or_else(|| d.join("3dspeaker-campplus-voxceleb-16k.onnx"));
            let diarizer = Diarizer::load(&d.join("pyannote-segmentation-3.0.onnx"), &embedding, None)
                .expect("speaker models");
            let turns = diarizer.run(&samples, |_| {}).expect("diarize").turns;
            let n = turns.iter().map(|t| t.speaker).collect::<std::collections::HashSet<_>>().len();
            println!("diarized in {:?}: {} turns, {} speakers", t2.elapsed(), turns.len(), n);
            if std::env::var_os("WISP_SHOW_TURNS").is_some() {
                for t in &turns {
                    println!("  turn {:>6} - {:>6} S{}", t.start_ms, t.end_ms, t.speaker + 1);
                }
            }
            turns
        }
        None => vec![],
    };
    for s in out.segments {
        let who = attribute(s.start_ms, s.end_ms, &turns);
        let label = who.speaker.map(|n| format!("S{}", n + 1)).unwrap_or_else(|| "--".into());
        println!("[{:>6} - {:>6}] {label}{} ({:.2}) {}", s.start_ms, s.end_ms, if who.overlap { "*" } else { "" }, s.confidence, s.text);
    }
}
