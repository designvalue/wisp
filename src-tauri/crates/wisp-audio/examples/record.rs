//! Manual check: `cargo run -p wisp-audio --example record -- out.wav 5 [system]`
//! Lists microphones, records N seconds from the default microphone (or from
//! system playback with `system`), prints levels.

fn main() {
    let mut args = std::env::args().skip(1);
    let path = args.next().map(std::path::PathBuf::from);
    let secs: u64 = args.next().and_then(|s| s.parse().ok()).unwrap_or(3);
    let source = match args.next().as_deref() {
        Some("system") => wisp_audio::Source::System,
        _ => wisp_audio::Source::Microphone,
    };

    for d in wisp_audio::list_input_devices().expect("list devices") {
        println!("{} {}  [{}]", if d.is_default { "*" } else { " " }, d.name, d.id);
    }
    println!("system audio: {:?}", wisp_audio::system_audio_support());
    let rec = wisp_audio::Recorder::start(wisp_audio::RecorderConfig { source, device_id: None, output_path: path, encrypt: false, clock: None })
        .expect("start recorder");
    println!("recording {:?} from {:?}", source, rec.info());
    for _ in 0..secs * 4 {
        std::thread::sleep(std::time::Duration::from_millis(250));
        let l = rec.levels();
        println!("rms {:.3} peak {:.3} {} ms{}", l.rms, l.peak, l.recorded_ms, if l.reconnecting { " (reconnecting)" } else { "" });
    }
    println!("{:?}", rec.stop().expect("stop"));
}
