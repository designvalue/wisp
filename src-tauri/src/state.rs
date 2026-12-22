use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};
use std::time::Instant;

use wisp_audio::Recorder;
use wisp_storage::Db;

use crate::error::{AppError, AppResult};

/// One captured source of a meeting (microphone or system audio) and its
/// `recordings` row.
pub struct Track {
    pub recording_id: String,
    pub recorder: Recorder,
}

pub struct ActiveRecording {
    pub meeting_id: String,
    /// The microphone track always comes first; system audio is optional.
    pub tracks: Vec<Track>,
    pub started: Instant,
    /// Why system audio is not being captured, when it was wanted.
    pub system_note: Option<String>,
    /// You muted your side in Wisp.
    pub muted_by_you: bool,
    /// The call app showing you muted (its name), when following its mute.
    pub muted_in_app: Option<String>,
    /// Why Wisp can't follow the call app's mute right now, when it can't.
    pub mute_note: Option<String>,
}

impl ActiveRecording {
    pub fn mic(&self) -> &Recorder {
        &self.tracks[0].recorder
    }

    pub fn system(&self) -> Option<&Recorder> {
        self.tracks.iter().map(|t| &t.recorder).find(|r| r.source() == wisp_audio::Source::System)
    }
}

/// A microphone or system-audio test (levels only, nothing written to disk).
pub struct MicTest {
    pub recorder: Recorder,
}

pub struct AppState {
    pub db: Mutex<Db>,
    pub active: Mutex<Option<ActiveRecording>>,
    pub mic_test: Mutex<Option<MicTest>>,
    pub data_dir: PathBuf,
}

impl AppState {
    pub fn new(data_dir: PathBuf, db: Db) -> Self {
        Self { db: Mutex::new(db), active: Mutex::new(None), mic_test: Mutex::new(None), data_dir }
    }

    pub fn db(&self) -> AppResult<MutexGuard<'_, Db>> {
        self.db.lock().map_err(|_| AppError::msg("database lock poisoned"))
    }

    pub fn active(&self) -> AppResult<MutexGuard<'_, Option<ActiveRecording>>> {
        self.active.lock().map_err(|_| AppError::msg("recorder lock poisoned"))
    }

    pub fn recordings_dir(&self) -> PathBuf {
        self.data_dir.join("recordings")
    }
}
