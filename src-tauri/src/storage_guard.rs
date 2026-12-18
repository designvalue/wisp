//! Disk-space protection (FR-05.09, FR-03.15).
//!
//! Before recording, Wisp refuses to start when the disk is nearly full.
//! While recording it warns when space runs low and, before the disk is
//! completely full, stops the recording safely so the audio captured so far
//! stays intact (a full disk would otherwise corrupt the file).

use std::path::Path;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::error::{AppError, AppResult};
use crate::state::AppState;

pub const EVENT_STORAGE: &str = "storage://low";

const MB: u64 = 1024 * 1024;
/// Below this, a new recording is refused.
pub const MIN_TO_START: u64 = 500 * MB;
/// Below this, the user is warned during a recording.
pub const WARN_BELOW: u64 = 1024 * MB;
/// Below this, the recording is stopped and saved.
pub const STOP_BELOW: u64 = 200 * MB;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Level {
    Ok,
    Low,
    Critical,
}

pub fn classify(free: u64) -> Level {
    if free < STOP_BELOW {
        Level::Critical
    } else if free < WARN_BELOW {
        Level::Low
    } else {
        Level::Ok
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageEvent {
    pub level: Level,
    pub free_bytes: u64,
    pub message: String,
}

/// Free space on the volume holding `path` (the deepest matching mount).
pub fn free_bytes(path: &Path) -> Option<u64> {
    // `dunce` keeps Windows paths as `C:\…`: std's canonicalize gives
    // `\\?\C:\…`, which never starts with a mount point like `C:\`.
    let path = dunce::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let disks = sysinfo::Disks::new_with_refreshed_list();
    disks
        .list()
        .iter()
        .filter(|d| path.starts_with(d.mount_point()))
        .max_by_key(|d| d.mount_point().as_os_str().len())
        .map(|d| d.available_space())
}

pub fn human(bytes: u64) -> String {
    if bytes >= 1024 * MB {
        format!("{:.1} GB", bytes as f64 / (1024 * MB) as f64)
    } else {
        format!("{} MB", bytes / MB)
    }
}

pub fn duration_label(ms: i64) -> String {
    let s = ms / 1000;
    if s >= 3600 {
        format!("{}h {:02}m", s / 3600, (s % 3600) / 60)
    } else {
        format!("{}m {:02}s", s / 60, s % 60)
    }
}

pub fn check_before_recording(state: &AppState) -> AppResult<()> {
    match free_bytes(&state.recordings_dir()) {
        Some(free) if free < MIN_TO_START => Err(AppError::msg(format!(
            "Your disk is almost full ({} free). Free up space before recording, or delete old meeting audio in Settings → Storage.",
            human(free)
        ))),
        _ => Ok(()),
    }
}

/// Watches free space while recording; warns once when low, and stops the
/// recording safely when critical.
pub fn spawn_monitor(app: AppHandle) {
    let _ = std::thread::Builder::new().name("wisp-storage".into()).spawn(move || {
        let mut warned_for: Option<String> = None;
        loop {
            std::thread::sleep(Duration::from_secs(10));
            let state = app.state::<AppState>();
            let meeting = state.active().ok().and_then(|a| a.as_ref().map(|a| a.meeting_id.clone()));
            let Some(meeting) = meeting else {
                warned_for = None;
                continue;
            };
            let Some(free) = free_bytes(&state.recordings_dir()) else { continue };
            match classify(free) {
                Level::Ok => {}
                Level::Low if warned_for.as_deref() != Some(meeting.as_str()) => {
                    warned_for = Some(meeting);
                    let message = format!("Disk space is running low ({} free). Wisp will stop and save the recording before the disk fills up.", human(free));
                    let _ = app.emit(EVENT_STORAGE, StorageEvent { level: Level::Low, free_bytes: free, message: message.clone() });
                    crate::notify::send(&app, "Disk space is low", &message);
                }
                Level::Low => {}
                Level::Critical => {
                    tracing::warn!(free, "disk nearly full; stopping recording");
                    let message = format!("Recording stopped and saved: only {} of disk space left.", human(free));
                    match crate::recording::stop(&app) {
                        Ok(m) => {
                            if let Ok(db) = state.db() {
                                let _ = db.log_privacy_event("recording_stopped_low_storage", Some(&m.id), Some(&human(free)));
                            }
                            let _ = app.emit(EVENT_STORAGE, StorageEvent { level: Level::Critical, free_bytes: free, message: message.clone() });
                            crate::notify::send(&app, "Recording stopped", &message);
                        }
                        // Already stopped (e.g. by the user at the same moment): nothing to report.
                        Err(e) => tracing::warn!(error = %e, "could not stop recording on low storage"),
                    }
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thresholds() {
        assert_eq!(classify(5 * 1024 * MB), Level::Ok);
        assert_eq!(classify(700 * MB), Level::Low);
        assert_eq!(classify(100 * MB), Level::Critical);
        assert_eq!(human(1536 * MB), "1.5 GB");
        assert_eq!(human(300 * MB), "300 MB");
    }

    #[test]
    fn finds_free_space_for_a_real_path() {
        let free = free_bytes(&std::env::temp_dir()).expect("temp dir is on a disk");
        assert!(free > 0);
    }
}
