//! Summarize a transcript with the real engine.
//! cargo run --release -p wisp-llm --example summarize -- <wisp-llm exe> <model.gguf> <transcript.json> [template]
//! transcript.json: [{"id","startMs","speaker","text"}, …]
use wisp_llm::client::EngineProcess;
use wisp_llm::harness::{summarize, MeetingInput, Options, TranscriptLine};
use wisp_llm::protocol::EngineSettings;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let raw: Vec<serde_json::Value> = serde_json::from_str(&std::fs::read_to_string(&a[3]).unwrap()).unwrap();
    let lines: Vec<TranscriptLine> = raw
        .iter()
        .map(|v| TranscriptLine {
            id: v["id"].as_str().unwrap().into(),
            start_ms: v["startMs"].as_i64().unwrap(),
            speaker: v["speaker"].as_str().unwrap().into(),
            text: v["text"].as_str().unwrap().into(),
        })
        .collect();
    let mut speakers: Vec<String> = lines.iter().map(|l| l.speaker.clone()).collect();
    speakers.sort();
    speakers.dedup();
    let ctx: u32 = std::env::var("WISP_CTX").ok().and_then(|v| v.parse().ok()).unwrap_or(8192);
    let mut engine = EngineProcess::spawn(a[1].as_ref(), a[2].clone().into(), EngineSettings { ctx_size: ctx, threads: 0, gpu: true }).unwrap();
    let input = MeetingInput { meeting_id: "example".into(), title: "Meeting".into(), lines, speakers };
    let opts = Options {
        template: a.get(4).cloned().unwrap_or_else(|| "general".into()),
        custom_focus: None,
        reader: None,
        language: std::env::var("WISP_LANG").ok(),
        ctx_size: ctx,
        max_output_tokens: 1500,
        provider: "local".into(),
        model_id: "example".into(),
        background: None,
    };
    let t = std::time::Instant::now();
    let r = summarize(&mut engine, &input, &opts, &mut |s, p| eprintln!("{s:?} {p}%"));
    match r {
        Ok(i) => println!("{}\n({:.1}s)", serde_json::to_string_pretty(&i).unwrap(), t.elapsed().as_secs_f32()),
        Err(e) => println!("ERROR: {e}"),
    }
}
