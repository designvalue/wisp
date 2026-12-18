//! App updates (FR-01.10): a check once a day against the latest GitHub
//! release, an "Update available" prompt, and, when the user turns it on,
//! automatic installs.
//!
//! - The check sends only what any download does (Wisp's version and the
//!   system type, in the request to github.com); nothing about meetings.
//! - Updates are verified against the public key in `tauri.conf.json`
//!   before they are installed; an unsigned or tampered file is refused.
//! - Wisp never installs or restarts during a recording. Automatic installs
//!   wait until nothing is recording and the window isn't in use.
//! - Development builds never check.

use std::sync::Mutex;
use std::time::Duration;

use chrono::{DateTime, Utc};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_updater::{Update, UpdaterExt};

use crate::error::{AppError, AppResult};
use crate::state::AppState;

pub const EVENT: &str = "updates://status";
const SETTING_CHECK_DAILY: &str = "updates.checkDaily";
const SETTING_AUTO_INSTALL: &str = "updates.autoInstall";
const SETTING_LAST_CHECK: &str = "updates.lastCheck";
const CHECK_EVERY: chrono::Duration = chrono::Duration::hours(24);
/// How often the background thread looks at the clock and for a quiet moment.
const TICK: Duration = Duration::from_secs(5 * 60);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum Stage {
    #[default]
    Idle,
    Checking,
    UpToDate,
    Available,
    Downloading,
    /// Downloaded and verified; installs at the next quiet moment (automatic
    /// installs) or when the user clicks Install.
    Ready,
    Installing,
    Error,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct UpdateStatus {
    pub current: String,
    pub stage: Stage,
    pub version: Option<String>,
    pub notes: Option<String>,
    /// 0–100 while downloading.
    pub progress: Option<u8>,
    pub error: Option<String>,
    pub last_check: Option<String>,
    pub check_daily: bool,
    pub auto_install: bool,
    /// False in development builds.
    pub supported: bool,
}

#[derive(Default)]
struct Inner {
    stage: Stage,
    update: Option<Update>,
    bytes: Option<Vec<u8>>,
    progress: Option<u8>,
    error: Option<String>,
}

#[derive(Default)]
pub struct Updates(Mutex<Inner>);

fn setting<T: serde::de::DeserializeOwned>(app: &AppHandle, key: &str) -> Option<T> {
    let state = app.try_state::<AppState>()?;
    let db = state.db().ok()?;
    db.get_setting(key).ok().flatten().and_then(|v| serde_json::from_value(v).ok())
}

fn set_setting(app: &AppHandle, key: &str, value: serde_json::Value) -> AppResult<()> {
    app.state::<AppState>().db()?.set_setting(key, &value)?;
    Ok(())
}

fn supported() -> bool {
    !cfg!(debug_assertions)
}

pub fn status(app: &AppHandle) -> UpdateStatus {
    let updates = app.state::<Updates>();
    let inner = updates.0.lock().unwrap_or_else(|e| e.into_inner());
    UpdateStatus {
        current: app.package_info().version.to_string(),
        stage: inner.stage,
        version: inner.update.as_ref().map(|u| u.version.clone()),
        notes: inner.update.as_ref().and_then(|u| u.body.clone()).filter(|b| !b.trim().is_empty()),
        progress: inner.progress,
        error: inner.error.clone(),
        last_check: setting(app, SETTING_LAST_CHECK),
        check_daily: setting(app, SETTING_CHECK_DAILY).unwrap_or(true),
        auto_install: setting(app, SETTING_AUTO_INSTALL).unwrap_or(false),
        supported: supported(),
    }
}

fn set(app: &AppHandle, f: impl FnOnce(&mut Inner)) {
    {
        let updates = app.state::<Updates>();
        let mut inner = updates.0.lock().unwrap_or_else(|e| e.into_inner());
        f(&mut inner);
    }
    let _ = app.emit(EVENT, status(app));
}

fn recording(app: &AppHandle) -> bool {
    app.try_state::<AppState>().and_then(|s| crate::recording::status(&s).ok()).is_some_and(|s| s.active)
}

fn window_in_use(app: &AppHandle) -> bool {
    app.get_webview_window("main").is_some_and(|w| w.is_visible().unwrap_or(false) && w.is_focused().unwrap_or(false))
}

/// Whether a check is due: daily checks on and none in the last 24 hours.
pub fn due(last: Option<&str>, now: DateTime<Utc>) -> bool {
    match last.and_then(|l| DateTime::parse_from_rfc3339(l).ok()) {
        Some(t) => now.signed_duration_since(t.with_timezone(&Utc)) >= CHECK_EVERY || t.with_timezone(&Utc) > now,
        None => true,
    }
}

/// Shown when "Check now" can't reach the update address (the details are logged).
const CHECK_FAILED: &str = "Couldn't reach the update server. Check your internet connection and try again.";

/// Looks for a newer release. `manual` is the "Check now" button: errors
/// show in Settings instead of only in the log.
pub async fn check(app: AppHandle, manual: bool) -> AppResult<UpdateStatus> {
    if !supported() {
        return Err(AppError::msg("Development builds don't update themselves"));
    }
    {
        let updates = app.state::<Updates>();
        let inner = updates.0.lock().unwrap_or_else(|e| e.into_inner());
        if matches!(inner.stage, Stage::Checking | Stage::Downloading | Stage::Installing | Stage::Ready) {
            drop(inner);
            return Ok(status(&app));
        }
    }
    set(&app, |i| {
        i.stage = Stage::Checking;
        i.error = None;
    });
    let result = match app.updater() {
        Ok(updater) => match updater.check().await {
            // No release is published at the update address yet (it answers
            // 404): nothing newer exists, so this copy is up to date.
            Err(tauri_plugin_updater::Error::ReleaseNotFound) => {
                tracing::info!("no published release found; treating as up to date");
                Ok(None)
            }
            other => other.map_err(|e| AppError::msg(e.to_string())),
        },
        Err(e) => Err(AppError::msg(e.to_string())),
    };
    let _ = set_setting(&app, SETTING_LAST_CHECK, serde_json::json!(Utc::now().to_rfc3339()));
    match result {
        Ok(Some(update)) => {
            let version = update.version.clone();
            tracing::info!(%version, "update available");
            set(&app, |i| {
                i.stage = Stage::Available;
                i.update = Some(update);
                i.bytes = None;
            });
            let auto = setting(&app, SETTING_AUTO_INSTALL).unwrap_or(false);
            if auto {
                download(&app).await?;
            } else {
                crate::notify::send(&app, "Wisp update available", &format!("Wisp {version} is ready to install. Open Wisp to see what's new."));
            }
        }
        Ok(None) => set(&app, |i| {
            i.stage = Stage::UpToDate;
            i.update = None;
        }),
        Err(e) => {
            tracing::warn!(error = %e, "update check failed");
            set(&app, |i| {
                i.stage = if manual { Stage::Error } else { Stage::Idle };
                i.error = manual.then(|| CHECK_FAILED.into());
            });
            if manual {
                return Err(AppError::msg(CHECK_FAILED));
            }
        }
    }
    Ok(status(&app))
}

/// Downloads and verifies the available update without installing it.
async fn download(app: &AppHandle) -> AppResult<()> {
    let update = {
        let updates = app.state::<Updates>();
        let inner = updates.0.lock().unwrap_or_else(|e| e.into_inner());
        if inner.bytes.is_some() {
            return Ok(());
        }
        inner.update.clone().ok_or_else(|| AppError::msg("There is no update to download"))?
    };
    set(app, |i| {
        i.stage = Stage::Downloading;
        i.progress = Some(0);
    });
    let progress_app = app.clone();
    let mut got: u64 = 0;
    let mut shown: u8 = 0;
    let result = update
        .download(
            move |chunk, total| {
                got += chunk as u64;
                if let Some(total) = total.filter(|t| *t > 0) {
                    let pct = ((got * 100) / total).min(100) as u8;
                    if pct >= shown + 5 {
                        shown = pct;
                        set(&progress_app, |i| i.progress = Some(pct));
                    }
                }
            },
            || {},
        )
        .await;
    match result {
        Ok(bytes) => {
            set(app, |i| {
                i.stage = Stage::Ready;
                i.bytes = Some(bytes);
                i.progress = None;
            });
            Ok(())
        }
        Err(e) => {
            tracing::warn!(error = %e, "update download failed");
            set(app, |i| {
                i.stage = Stage::Error;
                i.progress = None;
                i.error = Some("The update couldn't be downloaded or didn't pass verification. Try again later.".into());
            });
            Err(AppError::msg(e.to_string()))
        }
    }
}

/// Installs the update and restarts Wisp. Refused during a recording.
pub async fn install(app: AppHandle) -> AppResult<()> {
    if recording(&app) {
        return Err(AppError::msg("Stop the recording first; Wisp restarts to finish the update"));
    }
    download(&app).await?;
    let (update, bytes) = {
        let updates = app.state::<Updates>();
        let mut inner = updates.0.lock().unwrap_or_else(|e| e.into_inner());
        match (inner.update.clone(), inner.bytes.take()) {
            (Some(u), Some(b)) => (u, b),
            _ => return Err(AppError::msg("There is no update to install")),
        }
    };
    // Checked again: a recording may have started during the download.
    if recording(&app) {
        set(&app, |i| i.bytes = Some(bytes));
        return Err(AppError::msg("Stop the recording first; Wisp restarts to finish the update"));
    }
    set(&app, |i| i.stage = Stage::Installing);
    if let Err(e) = update.install(&bytes) {
        tracing::error!(error = %e, "update install failed");
        set(&app, |i| {
            i.stage = Stage::Error;
            i.error = Some("The update couldn't be installed. Wisp is unchanged.".into());
        });
        return Err(AppError::msg(e.to_string()));
    }
    tracing::info!(version = %update.version, "update installed; restarting");
    app.restart();
}

pub fn set_options(app: &AppHandle, check_daily: Option<bool>, auto_install: Option<bool>) -> AppResult<UpdateStatus> {
    if let Some(v) = check_daily {
        set_setting(app, SETTING_CHECK_DAILY, v.into())?;
    }
    if let Some(v) = auto_install {
        set_setting(app, SETTING_AUTO_INSTALL, v.into())?;
    }
    let s = status(app);
    let _ = app.emit(EVENT, &s);
    Ok(s)
}

/// The daily check and, with automatic installs on, the install at a quiet
/// moment: no recording and the Wisp window not in use.
pub fn spawn(app: AppHandle) {
    if !supported() {
        return;
    }
    tauri::async_runtime::spawn(async move {
        // Let start-up work (unlocking, indexing) finish first.
        tokio::time::sleep(Duration::from_secs(90)).await;
        loop {
            let st = status(&app);
            if st.check_daily && due(st.last_check.as_deref(), Utc::now()) {
                let _ = check(app.clone(), false).await;
            }
            let st = status(&app);
            if st.auto_install && st.stage == Stage::Available {
                let _ = download(&app).await;
            }
            if st.auto_install && status(&app).stage == Stage::Ready && !recording(&app) && !window_in_use(&app) {
                let _ = install(app.clone()).await;
            }
            tokio::time::sleep(TICK).await;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_once_a_day() {
        let now = DateTime::parse_from_rfc3339("2026-12-18T12:00:00Z").unwrap().with_timezone(&Utc);
        assert!(due(None, now));
        assert!(due(Some("not a date"), now));
        assert!(!due(Some("2026-12-18T01:00:00Z"), now));
        assert!(due(Some("2026-12-17T12:00:00Z"), now));
        // A clock set back must not stop checks forever.
        assert!(due(Some("2027-01-01T00:00:00Z"), now));
    }
}
