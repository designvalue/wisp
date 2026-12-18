//! Translate a transcript with the real engine.
//! cargo run --release -p wisp-llm --example translate -- <wisp-llm exe> <model.gguf> <transcript.json> <language>
//! transcript.json: [{"id","text"}, …]. WISP_CTX sets the context (default 8192).
use wisp_llm::client::EngineProcess;
use wisp_llm::protocol::EngineSettings;
use wisp_llm::translate::{translate, Line, Progress};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let raw: Vec<serde_json::Value> = serde_json::from_str(&std::fs::read_to_string(&a[3]).unwrap()).unwrap();
    let lines: Vec<Line> = raw.iter().map(|v| Line { id: v["id"].as_str().unwrap().into(), text: v["text"].as_str().unwrap().into() }).collect();
    let ctx: u32 = std::env::var("WISP_CTX").ok().and_then(|v| v.parse().ok()).unwrap_or(8192);
    let mut engine = EngineProcess::spawn(a[1].as_ref(), a[2].clone().into(), EngineSettings { ctx_size: ctx, threads: 0, gpu: true }).unwrap();
    let t = std::time::Instant::now();
    let mut out: Vec<(String, String)> = Vec::new();
    let r = translate(
        &mut engine,
        &lines,
        &a[4],
        ctx,
        Progress { on_lines: &mut |d, n| eprintln!("{d}/{n}"), cancelled: &|| false },
        &mut |b| out.extend_from_slice(b),
    );
    for l in &lines {
        let tr = out.iter().find(|(id, _)| *id == l.id).map(|(_, t)| t.as_str()).unwrap_or("(not translated)");
        println!("{}\n  → {tr}", l.text);
    }
    println!("{r:?} in {:.1}s", t.elapsed().as_secs_f32());
}
