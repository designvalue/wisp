//! Sign in with the computer's own password (ADR 0011): when turned on, Wisp
//! asks for the Mac's login password or Touch ID each time it opens. Until
//! then the window shows only the sign-in screen and the backend refuses
//! every command that reads or changes meetings (see `allowed_while_locked`).
//! Recording keeps working from the shortcut and the menu bar, since capture
//! never depends on the UI.
//!
//! There is no Wisp password: the operating system checks the user, so there
//! is nothing to forget or store. This guards the app; the data itself is
//! already encrypted with a key in the system keychain (ADR 0007).

use std::sync::atomic::{AtomicBool, Ordering};

use serde::Serialize;
use tauri::{AppHandle, Manager};

use crate::error::{AppError, AppResult};
use crate::state::AppState;

pub const SETTING: &str = "security.requireLogin";

/// Locked until the user signs in. Set at startup from the setting.
static LOCKED: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppLockStatus {
    /// Sign-in is turned on.
    pub enabled: bool,
    /// The window must sign in before anything else.
    pub locked: bool,
    /// This computer can check its own password (macOS).
    pub available: bool,
    /// "Touch ID or your Mac password", for buttons and hints.
    pub method: String,
}

/// Commands the sign-in screen and the call prompt need while locked. None
/// of them read meetings.
const ALLOWED_WHILE_LOCKED: &[&str] = &[
    "lock_status",
    "unlock_with_recovery_key",
    "data_location_reset",
    "app_lock_status",
    "app_unlock",
    "detection_status",
    "answer_detection",
    "recording_status",
];

pub fn allowed_while_locked(command: &str) -> bool {
    ALLOWED_WHILE_LOCKED.contains(&command)
}

pub fn is_locked() -> bool {
    LOCKED.load(Ordering::SeqCst)
}

fn enabled(state: &AppState) -> bool {
    state.db().ok().and_then(|db| db.get_setting(SETTING).ok().flatten()).and_then(|v| v.as_bool()).unwrap_or(false)
}

/// At startup: lock when sign-in is on and this computer can check it.
pub fn init(state: &AppState) {
    LOCKED.store(enabled(state) && available(), Ordering::SeqCst);
}

pub fn status(app: &AppHandle) -> AppLockStatus {
    let enabled = app.try_state::<AppState>().map(|s| enabled(&s)).unwrap_or(false);
    AppLockStatus { enabled, locked: is_locked(), available: available(), method: method().into() }
}

/// Signs in: asks the system, then unlocks. Blocking (waits for the user).
pub fn unlock(app: &AppHandle) -> AppResult<AppLockStatus> {
    if is_locked() {
        authenticate("open your meetings")?;
        LOCKED.store(false, Ordering::SeqCst);
        if let Some(state) = app.try_state::<AppState>() {
            let _ = state.db().map(|db| db.log_privacy_event("signed_in", None, None));
        }
    }
    Ok(status(app))
}

/// Signs out: locks Wisp until the user signs in again. Only when sign-in is
/// on, so nobody locks themselves out of a Wisp that never asks.
pub fn sign_out(app: &AppHandle) -> AppResult<AppLockStatus> {
    let s = status(app);
    if !s.enabled || !s.available {
        return Err(AppError::msg("Turn on sign-in in Settings → Privacy first."));
    }
    LOCKED.store(true, Ordering::SeqCst);
    if let Some(state) = app.try_state::<AppState>() {
        let _ = state.db().map(|db| db.log_privacy_event("signed_out", None, None));
    }
    Ok(status(app))
}

/// Turns sign-in on or off. Both need the system password, so nobody at an
/// unlocked Wisp can quietly switch it off.
pub fn set_enabled(app: &AppHandle, on: bool) -> AppResult<AppLockStatus> {
    if !available() {
        return Err(AppError::msg("This computer can't check its password for Wisp yet."));
    }
    authenticate(if on { "turn on sign-in" } else { "turn off sign-in" })?;
    let state = app.state::<AppState>();
    let db = state.db()?;
    db.set_setting(SETTING, &serde_json::json!(on))?;
    db.log_privacy_event(if on { "sign_in_enabled" } else { "sign_in_disabled" }, None, None)?;
    drop(db);
    Ok(status(app))
}

#[cfg(target_os = "macos")]
fn method() -> &'static str {
    "Touch ID or your Mac password"
}

#[cfg(not(target_os = "macos"))]
fn method() -> &'static str {
    "your computer's password"
}

#[cfg(target_os = "macos")]
fn available() -> bool {
    use objc2_local_authentication::{LAContext, LAPolicy};
    let ctx = unsafe { LAContext::new() };
    unsafe { ctx.canEvaluatePolicy_error(LAPolicy::DeviceOwnerAuthentication) }.is_ok()
}

#[cfg(not(target_os = "macos"))]
fn available() -> bool {
    false
}

/// Shows the system's own sign-in sheet (Touch ID, or the login password).
#[cfg(target_os = "macos")]
fn authenticate(reason: &str) -> AppResult<()> {
    use block2::RcBlock;
    use objc2::runtime::Bool;
    use objc2_foundation::{NSError, NSString};
    use objc2_local_authentication::{LAContext, LAPolicy};

    let ctx = unsafe { LAContext::new() };
    let (tx, rx) = std::sync::mpsc::channel::<Result<(), String>>();
    let block = RcBlock::new(move |ok: Bool, err: *mut NSError| {
        let result = if ok.as_bool() {
            Ok(())
        } else {
            // LAError codes: -2 user cancel, -4 system cancel, -9 app cancel.
            let code = unsafe { err.as_ref() }.map(|e| e.code()).unwrap_or(0);
            Err(match code {
                -2 | -4 | -9 => "Sign-in was cancelled.".to_string(),
                -1 => "That password didn't work. Try again.".to_string(),
                _ => "macOS couldn't check your password. Try again.".to_string(),
            })
        };
        let _ = tx.send(result);
    });
    let reason = NSString::from_str(reason);
    unsafe { ctx.evaluatePolicy_localizedReason_reply(LAPolicy::DeviceOwnerAuthentication, &reason, &block) };
    rx.recv_timeout(std::time::Duration::from_secs(300))
        .unwrap_or_else(|_| Err("Sign-in timed out.".into()))
        .map_err(AppError::msg)
}

#[cfg(not(target_os = "macos"))]
fn authenticate(_reason: &str) -> AppResult<()> {
    Err(AppError::msg("Sign-in with the system password isn't available on this computer yet."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_harmless_commands_run_while_locked() {
        assert!(allowed_while_locked("app_unlock"));
        assert!(allowed_while_locked("answer_detection"));
        for cmd in ["list_meetings", "get_meeting", "search", "ask", "export_meeting", "get_settings", "set_setting", "app_lock_set"] {
            assert!(!allowed_while_locked(cmd), "{cmd} must wait for sign-in");
        }
    }
}
