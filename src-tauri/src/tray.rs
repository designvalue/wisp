//! System tray / menu bar (FR-01.05). The tray always shows whether Wisp is
//! recording (FR-05.06 persistent recording indicator).

use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::image::Image;
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Manager, Wry};

use crate::recording::{self, RecordingStatus};

const TRAY_ID: &str = "wisp-tray";

pub struct TrayItems {
    /// FR-04.04: what meeting detection sees ("Record Zoom call", …).
    pub detect: MenuItem<Wry>,
    pub record: MenuItem<Wry>,
    pub pause: MenuItem<Wry>,
}

pub fn show_main_window(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

pub fn build(app: &AppHandle) -> tauri::Result<()> {
    let detect = MenuItem::with_id(app, "detect", "Watching for calls", false, None::<&str>)?;
    let record = MenuItem::with_id(app, "record", "Start recording", true, None::<&str>)?;
    let pause = MenuItem::with_id(app, "pause", "Pause", false, None::<&str>)?;
    let open = MenuItem::with_id(app, "open", "Open Wisp", true, None::<&str>)?;
    let settings = MenuItem::with_id(app, "settings", "Settings…", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit Wisp", true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[
            &detect,
            &PredefinedMenuItem::separator(app)?,
            &record,
            &pause,
            &PredefinedMenuItem::separator(app)?,
            &open,
            &settings,
            &PredefinedMenuItem::separator(app)?,
            &quit,
        ],
    )?;

    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .menu(&menu)
        .tooltip("Wisp — not recording")
        .show_menu_on_left_click(true)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "record" => recording::toggle(app),
            "detect" => {
                let _ = crate::detection::answer(app, crate::detection::machine::Answer::Record);
            }
            "pause" => {
                let paused = recording::status(&app.state()).map(|s| s.paused).unwrap_or(false);
                let _ = recording::set_paused(app, !paused);
            }
            "open" => show_main_window(app),
            "settings" => {
                show_main_window(app);
                let _ = tauri::Emitter::emit(app, "app://navigate", "settings");
            }
            "quit" => self::quit(app),
            _ => {}
        });
    // macOS: a monochrome template glyph the system tints for light and dark
    // menu bars. Elsewhere the colour app icon stays legible on any taskbar.
    if cfg!(target_os = "macos") {
        builder = builder.icon_templated(idle_icon()?);
    } else if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    app.manage(TrayItems { detect, record, pause });
    Ok(())
}

/// Quits Wisp; a recording in progress is stopped and saved first.
pub fn quit(app: &AppHandle) {
    if recording::status(&app.state()).map(|s| s.active).unwrap_or(false) {
        let _ = recording::stop(app);
    }
    app.exit(0);
}

fn idle_icon() -> tauri::Result<Image<'static>> {
    Image::from_bytes(include_bytes!("../icons/tray@2x.png"))
}

fn recording_icon() -> tauri::Result<Image<'static>> {
    Image::from_bytes(include_bytes!("../icons/tray-recording@2x.png"))
}

pub fn reflect_status(app: &AppHandle, s: &RecordingStatus) {
    if let Some(items) = app.try_state::<TrayItems>() {
        let _ = items.record.set_text(if s.active { "Stop recording" } else { "Start recording" });
        let _ = items.pause.set_enabled(s.active);
        let _ = items.pause.set_text(if s.paused { "Resume" } else { "Pause" });
    }
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let (title, tip) = match (s.active, s.paused) {
            (true, false) => (Some("● REC"), "Wisp — recording"),
            (true, true) => (Some("❚❚ Paused"), "Wisp — recording paused"),
            _ => (None, "Wisp — not recording"),
        };
        let _ = tray.set_title(title);
        if cfg!(target_os = "macos") {
            if let Ok(icon) = if s.active { recording_icon() } else { idle_icon() } {
                let _ = tray.set_icon_templated(Some(icon));
            }
        }
        let _ = tray.set_tooltip(Some(tip));
    }
}

pub fn reflect_detection(app: &AppHandle, s: &crate::detection::DetectionStatus) {
    let Some(items) = app.try_state::<TrayItems>() else { return };
    let name = s.app.as_ref().map(|a| a.name.as_str()).unwrap_or("");
    let (text, enabled) = match s.state.as_str() {
        "asking" => (format!("Record {name} call"), true),
        "recording" => (format!("Recording {name} call"), false),
        "off" => ("Automatic detection is off".to_string(), false),
        "unsupported" => ("Automatic detection unavailable".to_string(), false),
        _ => ("Watching for calls".to_string(), false),
    };
    let _ = items.detect.set_text(text);
    let _ = items.detect.set_enabled(enabled);
}
