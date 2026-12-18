//! Speech model management: list, recommend, download (user-initiated only),
//! cancel and delete. Downloads are the only network access in Wisp's core
//! and each one is recorded in the privacy log (PRD §27, FR-07.05).

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use wisp_models::{ModelSpec, ModelState, ModelStore};

use crate::error::{AppError, AppResult};
use crate::state::AppState;

pub const EVENT_PROGRESS: &str = "models://progress";
pub const EVENT_DONE: &str = "models://done";
pub const SETTING_SPEECH_MODEL: &str = "transcription.modelId";

#[derive(Default)]
pub struct Downloads {
    active: Mutex<HashMap<String, Arc<AtomicBool>>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelInfo {
    #[serde(flatten)]
    pub spec: ModelSpec,
    pub state: ModelState,
    pub downloading: bool,
    pub recommended: bool,
    pub selected: bool,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProgressEvent {
    pub id: String,
    pub downloaded: u64,
    pub total: u64,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DoneEvent {
    pub id: String,
    pub ok: bool,
    pub cancelled: bool,
    pub error: Option<String>,
}

/// Offline installer (FR-01.11): models shipped inside the app under
/// `models/` are installed at start-up, in the background, after their
/// checksums are verified. The standard installer has none.
pub fn install_bundled(app: &AppHandle) {
    let Ok(dir) = app.path().resolve("models", tauri::path::BaseDirectory::Resource) else { return };
    if !dir.is_dir() {
        return;
    }
    let app = app.clone();
    std::thread::Builder::new()
        .name("wisp-bundled-models".into())
        .spawn(move || {
            let state = app.state::<AppState>();
            let store = store(&state);
            for spec in wisp_models::registry().unwrap_or_default() {
                let src = dir.join(&spec.file);
                if !src.is_file() {
                    continue;
                }
                match store.install_bundled(&spec, &src) {
                    Ok(true) => tracing::info!(model = %spec.id, "installed a model included with Wisp"),
                    Ok(false) => {}
                    Err(e) => tracing::warn!(model = %spec.id, error = %e, "a model included with Wisp could not be installed"),
                }
            }
        })
        .expect("spawn bundled model install");
}

pub fn store(state: &AppState) -> ModelStore {
    ModelStore::new(state.data_dir.join("models"))
}

fn total_ram() -> u64 {
    let mut sys = sysinfo::System::new();
    sys.refresh_memory();
    sys.total_memory()
}

/// The speech model to use: the user's choice if installed, otherwise the
/// most capable installed model that fits this machine, otherwise any installed one.
pub fn active_speech_model(state: &AppState) -> AppResult<Option<ModelSpec>> {
    let store = store(state);
    let installed: Vec<ModelSpec> = wisp_models::registry()
        .map_err(|e| AppError::msg(e.to_string()))?
        .into_iter()
        .filter(|m| m.kind == "speech" && store.state(m) == ModelState::Installed)
        .collect();
    if installed.is_empty() {
        return Ok(None);
    }
    let chosen = state.db()?.get_setting(SETTING_SPEECH_MODEL)?;
    let chosen = chosen.and_then(|v| v.as_str().map(String::from));
    if let Some(m) = chosen.and_then(|id| installed.iter().find(|m| m.id == id).cloned()) {
        return Ok(Some(m));
    }
    let gb = (total_ram() as f64 / 1024f64.powi(3)).round() as u32;
    let mut fitting: Vec<&ModelSpec> = installed.iter().filter(|m| m.min_ram_gb <= gb).collect();
    fitting.sort_by_key(|m| m.min_ram_gb);
    Ok(fitting.last().copied().or(installed.first()).cloned())
}

pub fn list(app: &AppHandle) -> AppResult<Vec<ModelInfo>> {
    let state = app.state::<AppState>();
    let downloads = app.state::<Downloads>();
    let store = store(&state);
    let ram = total_ram();
    let recommended = [wisp_models::recommend_speech(ram), wisp_models::recommend_llm(ram)];
    let selected = [active_speech_model(&state)?.map(|m| m.id), crate::intelligence::active_model(&state)?.map(|m| m.id)];
    let active = downloads.active.lock().map_err(|_| AppError::msg("download lock poisoned"))?;
    Ok(wisp_models::registry()
        .map_err(|e| AppError::msg(e.to_string()))?
        .into_iter()
        .map(|spec| ModelInfo {
            state: store.state(&spec),
            downloading: active.contains_key(&spec.id),
            recommended: recommended.iter().any(|r| r.as_deref() == Some(spec.id.as_str())),
            selected: selected.iter().any(|s| s.as_deref() == Some(spec.id.as_str())),
            spec,
        })
        .collect())
}

pub fn download(app: &AppHandle, id: &str) -> AppResult<()> {
    let spec = wisp_models::find(id).map_err(|e| AppError::msg(e.to_string()))?;
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let downloads = app.state::<Downloads>();
        let mut active = downloads.active.lock().map_err(|_| AppError::msg("download lock poisoned"))?;
        if active.contains_key(id) {
            return Ok(());
        }
        active.insert(id.to_string(), cancel.clone());
    }
    let state = app.state::<AppState>();
    let store = store(&state);
    state.db()?.log_privacy_event(
        "model_download_started",
        None,
        Some(&format!("{} from {} (revision {})", spec.file, spec.source, &spec.revision[..12])),
    )?;

    let app = app.clone();
    std::thread::Builder::new()
        .name(format!("wisp-download-{}", spec.id))
        .spawn(move || {
            let mut last = Instant::now() - Duration::from_secs(1);
            let result = store.download(&spec, &cancel, |downloaded, total| {
                if last.elapsed() >= Duration::from_millis(150) || downloaded == total {
                    last = Instant::now();
                    let _ = app.emit(EVENT_PROGRESS, ProgressEvent { id: spec.id.clone(), downloaded, total });
                }
            });
            if let Ok(mut active) = app.state::<Downloads>().active.lock() {
                active.remove(&spec.id);
            }
            let event = match &result {
                Ok(_) => DoneEvent { id: spec.id.clone(), ok: true, cancelled: false, error: None },
                Err(wisp_models::ModelError::Cancelled) => {
                    DoneEvent { id: spec.id.clone(), ok: false, cancelled: true, error: None }
                }
                Err(e) => DoneEvent { id: spec.id.clone(), ok: false, cancelled: false, error: Some(e.to_string()) },
            };
            let state = app.state::<AppState>();
            if let Ok(db) = state.db() {
                let (kind, detail) = match &result {
                    Ok(_) => ("model_download_verified", format!("{} sha256 {}", spec.file, spec.sha256)),
                    Err(e) => ("model_download_stopped", format!("{}: {e}", spec.file)),
                };
                let _ = db.log_privacy_event(kind, None, Some(&detail));
            }
            if let Err(e) = &result {
                tracing::warn!(model = %spec.id, error = %e, "model download did not complete");
            }
            let _ = app.emit(EVENT_DONE, event);
            if result.is_ok() {
                // Meetings that were waiting for a model can be transcribed now.
                crate::transcription::wake(&app);
                if spec.kind == crate::knowledge::MODEL_KIND {
                    crate::knowledge::index_all(&app);
                }
            }
        })
        .map_err(|e| AppError::msg(format!("could not start download: {e}")))?;
    Ok(())
}

pub fn cancel(app: &AppHandle, id: &str) -> AppResult<()> {
    let downloads = app.state::<Downloads>();
    let active = downloads.active.lock().map_err(|_| AppError::msg("download lock poisoned"))?;
    if let Some(flag) = active.get(id) {
        flag.store(true, Ordering::Relaxed);
    }
    Ok(())
}

pub fn delete(app: &AppHandle, id: &str) -> AppResult<()> {
    let spec = wisp_models::find(id).map_err(|e| AppError::msg(e.to_string()))?;
    cancel(app, id)?;
    if crate::transcription::is_running_with(app, id) {
        return Err(AppError::msg("This model is working on a meeting right now. Try again when it finishes."));
    }
    let state = app.state::<AppState>();
    store(&state).delete(&spec).map_err(|e| AppError::msg(e.to_string()))?;
    state.db()?.log_privacy_event("model_deleted", None, Some(&spec.file))?;
    if spec.kind == crate::knowledge::MODEL_KIND {
        // Vectors from a removed model are of no use; keyword search stays.
        crate::knowledge::clear(app);
    }
    Ok(())
}
