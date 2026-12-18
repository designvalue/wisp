//! Writes a complete meeting package from a MeetingExport JSON file.
//! cargo run --release -p wisp-export --example export -- meeting.json out.zip [wav|flac]
use std::sync::atomic::AtomicBool;
use wisp_export::{complete_items, model::*, write_zip, Format, Progress};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let m: MeetingExport = serde_json::from_slice(&std::fs::read(&a[1]).expect("read")).expect("parse");
    let audio = match a.get(3).map(String::as_str) {
        Some("wav") => Some(Format::Wav),
        Some("flac") => Some(Format::Flac),
        _ => None,
    };
    let t = std::time::Instant::now();
    let report = write_zip(
        &m,
        &complete_items(&m, audio),
        &Options::default(),
        a[2].as_ref(),
        Progress { on_step: &mut |i, n, name| eprintln!("[{i}/{n}] {name}"), cancel: &AtomicBool::new(false) },
    )
    .expect("export");
    eprintln!("{} files, skipped {:?}, {:?}", report.files.len(), report.skipped, t.elapsed());
}
