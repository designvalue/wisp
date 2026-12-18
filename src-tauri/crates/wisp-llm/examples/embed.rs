//! Embeds a query and passages with the search model and ranks the passages.
//! cargo run --release -p wisp-llm --example embed -- <wisp-llm exe> <model.gguf> "query" "passage" ["passage"...]

use std::path::PathBuf;

use wisp_llm::client::EngineProcess;
use wisp_llm::protocol::EngineSettings;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 4 {
        eprintln!("usage: embed <wisp-llm exe> <model.gguf> <query> <passage>...");
        std::process::exit(2);
    }
    let exe = PathBuf::from(&args[0]);
    let model = PathBuf::from(&args[1]);
    let settings = EngineSettings { ctx_size: 2048, threads: 0, gpu: std::env::var_os("WISP_NO_GPU").is_none() };
    let mut engine = EngineProcess::spawn(&exe, model.clone(), settings).expect("engine");
    let query = format!(
        "Instruct: Given a question or search words, find passages of meeting transcripts, summaries, decisions, action items and notes that answer or mention it\nQuery: {}",
        args[2]
    );
    let started = std::time::Instant::now();
    let q = engine.embed(&model, &[query], 512, 128).expect("query").remove(0);
    let passages = &args[3..];
    let vs = engine.embed(&model, passages, 512, 512).expect("passages");
    let mut ranked: Vec<(f32, &String)> = vs.iter().zip(passages).map(|(v, p)| (1.0 - v.iter().zip(&q).map(|(a, b)| a * b).sum::<f32>(), p)).collect();
    ranked.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (d, p) in ranked {
        println!("{d:.3}  {p}");
    }
    eprintln!("{} ms (with model load)", started.elapsed().as_millis());
}
