//! `cargo run -p wisp-models --example fetch -- whisper-base <dir> [--from <models dir>]`
//!
//! Downloads a model into `<dir>` and checks its SHA-256. With `--from`, a
//! copy already on disk (e.g. Wisp's own models folder) is used instead,
//! after the same check.
fn main() {
    let mut a = std::env::args().skip(1);
    let id = a.next().expect("model id");
    let dir = a.next().expect("target dir");
    let from = match (a.next().as_deref(), a.next()) {
        (Some("--from"), Some(d)) => Some(std::path::PathBuf::from(d)),
        _ => None,
    };
    let spec = wisp_models::find(&id).expect("model");
    let store = wisp_models::ModelStore::new(dir);
    if let Some(from) = from {
        let src = from.join(&spec.file);
        store.install_bundled(&spec, &src).expect("copy and verify");
        println!("verified {} -> {}", spec.sha256, store.path(&spec).display());
        return;
    }
    let mut last = 0;
    let path = store
        .download(&spec, &std::sync::atomic::AtomicBool::new(false), |d, t| {
            let pct = d * 100 / t.max(1);
            if pct >= last + 10 {
                last = pct;
                println!("{pct}%");
            }
        })
        .expect("download");
    println!("verified {} -> {}", spec.sha256, path.display());
}
