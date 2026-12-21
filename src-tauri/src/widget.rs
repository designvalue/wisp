//! The floating recording widget: while Wisp records and its window is
//! minimised or closed, a small pill with the Wisp mark and live sound bars
//! stays on screen, above other apps and on every desktop. Clicking it
//! brings Wisp back; it can be dragged anywhere. Settings → Recording turns
//! it off (`audio.floatingWidget`).

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

use crate::state::AppState;

pub const LABEL: &str = "widget";
pub const SETTING: &str = "audio.floatingWidget";
/// The pill and a little room around it, in points.
const SIZE: (f64, f64) = (64.0, 120.0);
const TICK: Duration = Duration::from_millis(500);

static RECORDING: AtomicBool = AtomicBool::new(false);
static WATCHING: AtomicBool = AtomicBool::new(false);

/// Called whenever the recording starts or stops. While it records, a
/// background check shows the widget when the main window is away.
pub fn recording_changed(app: &AppHandle, active: bool) {
    RECORDING.store(active, Ordering::SeqCst);
    if !active {
        set_visible(app, false);
        return;
    }
    if WATCHING.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    // On its own thread: the caller may hold the database or recorder lock.
    std::thread::spawn(move || {
        let enabled = app
            .try_state::<AppState>()
            .and_then(|s| s.db().ok().and_then(|db| db.get_setting(SETTING).ok().flatten()))
            .and_then(|v| v.as_bool())
            .unwrap_or(true);
        if !enabled {
            WATCHING.store(false, Ordering::SeqCst);
            return;
        }
        let mut shown = false;
        while RECORDING.load(Ordering::SeqCst) {
            let away = app
                .get_webview_window("main")
                .map(|w| w.is_minimized().unwrap_or(false) || !w.is_visible().unwrap_or(true))
                .unwrap_or(false);
            if away != shown {
                set_visible(&app, away);
                shown = away;
            }
            std::thread::sleep(TICK);
        }
        set_visible(&app, false);
        WATCHING.store(false, Ordering::SeqCst);
    });
}

fn set_visible(app: &AppHandle, visible: bool) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(w) = handle.get_webview_window(LABEL) {
            let _ = if visible { w.show() } else { w.hide() };
            return;
        }
        if !visible {
            return;
        }
        let (w, h) = SIZE;
        let b = WebviewWindowBuilder::new(&handle, LABEL, WebviewUrl::App("index.html".into()))
            .title("Wisp is recording")
            .inner_size(w, h)
            .resizable(false)
            .minimizable(false)
            .maximizable(false)
            .decorations(false)
            .transparent(true)
            .shadow(false)
            .always_on_top(true)
            .visible_on_all_workspaces(true)
            .skip_taskbar(true)
            .focused(false)
            .accept_first_mouse(true);
        // At the right edge of the screen, a little above the middle.
        let b = match handle.primary_monitor() {
            Ok(Some(m)) => {
                let size = m.size().to_logical::<f64>(m.scale_factor());
                b.position(size.width - w - 12.0, size.height * 0.38)
            }
            _ => b,
        };
        if let Err(e) = b.build() {
            tracing::warn!(error = %e, "recording widget not shown");
        }
    });
}

/// The widget was clicked: bring Wisp's window back.
pub fn open_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
    set_visible(app, false);
}
