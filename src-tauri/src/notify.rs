//! Native notifications (FR-01.08) for events that happen while Wisp is in
//! the background: recording started or stopped from the tray or shortcut,
//! transcript ready, problems that need attention. Shown only when the Wisp
//! window is not focused (in-app toasts cover the rest) and when the user
//! has not turned them off. Notifications never contain transcript text.

use tauri::{AppHandle, Manager};
use tauri_plugin_notification::NotificationExt;

use crate::state::AppState;

pub const SETTING_ENABLED: &str = "notifications.enabled";

pub fn enabled(app: &AppHandle) -> bool {
    app.try_state::<AppState>()
        .and_then(|s| s.db().ok().and_then(|db| db.get_setting(SETTING_ENABLED).ok().flatten()))
        .and_then(|v| v.as_bool())
        .unwrap_or(true)
}

fn window_focused(app: &AppHandle) -> bool {
    app.get_webview_window("main")
        .map(|w| w.is_visible().unwrap_or(false) && w.is_focused().unwrap_or(false))
        .unwrap_or(false)
}

pub fn send(app: &AppHandle, title: &str, body: &str) {
    if !enabled(app) || window_focused(app) {
        return;
    }
    if let Err(e) = app.notification().builder().title(title).body(body).show() {
        tracing::debug!(error = %e, "notification not shown");
    }
}
