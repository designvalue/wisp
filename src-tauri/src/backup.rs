//! Moving Wisp to another computer (Settings → Storage): all data in one
//! password-protected backup file, and restoring it on a Mac, Windows or
//! Linux computer.
//!
//! The file is a ZIP holding `wisp-backup.json`, a snapshot of the database
//! (`wisp.db`), the recordings (`recordings/…`) and, if asked, the
//! downloaded models (`models/…`). Nothing in it is readable without the
//! password: the database and recordings stay encrypted with this computer's
//! master key, and the manifest holds that key locked with the password
//! (Argon2id + ChaCha20-Poly1305). Sign-ins kept in the system keychain
//! (online AI keys, calendars) are not included.
//!
//! Restoring never mixes keys: the database is copied and the recordings are
//! sealed again with the new computer's own key, into a staging folder.
//! At the next start that folder replaces the data (`location::prepare`);
//! the old data is deleted only once the restored database opened.
//! Everything a backup file says is checked: entry names, sizes, versions.

use std::fs::{self, File};
use std::io::{BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use wisp_crypto::{Key, PasswordError};

use crate::error::{AppError, AppResult};
use crate::location::{BACKUP_TMP, IMPORT_DIR};
use crate::state::AppState;

pub const EXT: &str = "wispbackup";
const MANIFEST: &str = "wisp-backup.json";
const FORMAT: u32 = 1;
const EVENT_PROGRESS: &str = "backup://progress";
/// Room to keep free on top of what a backup or restore writes.
const MARGIN: u64 = 256 * 1024 * 1024;
pub const MIN_PASSWORD: usize = 8;

static BUSY: AtomicBool = AtomicBool::new(false);
static CANCEL: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Manifest {
    format: u32,
    app_version: String,
    created_at: String,
    /// "macos", "windows" or "linux": shown only.
    platform: String,
    schema_version: i64,
    /// The master key, locked with the backup's password.
    key: String,
    recordings: usize,
    models: Vec<String>,
}

/// What Settings shows before a backup.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Overview {
    pub meetings: i64,
    /// Database and recordings.
    pub data_bytes: u64,
    pub model_bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportResult {
    pub path: Option<String>,
    pub cancelled: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    /// "export" or "import".
    pub step: &'static str,
    pub done: u64,
    pub total: u64,
}

/// A backup file the user picked to restore.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupFile {
    pub file_name: String,
    pub created_at: String,
    pub app_version: String,
    pub platform: String,
    pub recordings: usize,
    pub includes_models: bool,
    pub size_bytes: u64,
}

/// After the password opened the backup.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Unlocked {
    pub meetings: i64,
    /// Meetings on this computer now, which the backup replaces.
    pub current_meetings: i64,
}

struct Pending {
    path: PathBuf,
    manifest: Manifest,
    /// The backup's master key, once its password was given.
    key: Option<Key>,
}

/// The backup being restored.
#[derive(Default)]
pub struct Restore(Mutex<Option<Pending>>);

fn io_err(e: impl std::fmt::Display) -> AppError {
    AppError::msg(e.to_string())
}

/// Files directly in `dir` (no folders, no half-written `.part` files).
fn files_in(dir: &Path) -> Vec<(String, PathBuf, u64)> {
    let mut out: Vec<_> = fs::read_dir(dir)
        .map(|d| {
            d.flatten()
                .filter_map(|e| {
                    let meta = e.metadata().ok().filter(|m| m.is_file())?;
                    let name = e.file_name().to_str()?.to_string();
                    (!name.starts_with('.') && !name.ends_with(".part")).then(|| (name, e.path(), meta.len()))
                })
                .collect()
        })
        .unwrap_or_default();
    out.sort();
    out
}

fn db_size(dir: &Path) -> u64 {
    ["wisp.db", "wisp.db-wal"].iter().map(|n| fs::metadata(dir.join(n)).map(|m| m.len()).unwrap_or(0)).sum()
}

pub fn overview(app: &AppHandle) -> AppResult<Overview> {
    let state = app.state::<AppState>();
    let dir = &state.data_dir;
    let meetings = state.db()?.meeting_count()?;
    Ok(Overview {
        meetings,
        data_bytes: db_size(dir) + files_in(&dir.join("recordings")).iter().map(|f| f.2).sum::<u64>(),
        model_bytes: files_in(&dir.join("models")).iter().map(|f| f.2).sum(),
    })
}

fn emit(app: &AppHandle, step: &'static str, done: u64, total: u64) {
    let _ = app.emit(EVENT_PROGRESS, Progress { step, done, total });
}

/// Copies with progress, stopping when cancelled.
fn copy_counting(from: &mut impl Read, to: &mut impl Write, done: &mut u64, report: &mut dyn FnMut(u64)) -> AppResult<()> {
    let mut buf = vec![0u8; 1 << 20];
    loop {
        if CANCEL.load(Ordering::Relaxed) {
            return Err(AppError::msg("Cancelled"));
        }
        let n = from.read(&mut buf).map_err(io_err)?;
        if n == 0 {
            return Ok(());
        }
        to.write_all(&buf[..n]).map_err(io_err)?;
        *done += n as u64;
        report(*done);
    }
}

fn not_enough_space(needed: u64, free: Option<u64>) -> Option<String> {
    let free = free?;
    (free < needed + MARGIN).then(|| {
        format!(
            "There isn't enough free space: this needs about {}, and {} is free.",
            crate::storage_guard::human(needed + MARGIN),
            crate::storage_guard::human(free)
        )
    })
}

// ---------------------------------------------------------------------------
// Export
// ---------------------------------------------------------------------------

/// Asks where to save (a native dialog opened by Wisp; the page never picks
/// paths). The file always gets the `.wispbackup` extension.
fn choose_save(app: &AppHandle) -> Option<PathBuf> {
    use tauri_plugin_dialog::DialogExt;
    let name = format!("Wisp backup {}.{EXT}", chrono::Local::now().format("%Y-%m-%d"));
    let picked = app.dialog().file().set_title("Export all data").set_file_name(name).add_filter("Wisp backup", &[EXT]).blocking_save_file()?;
    let mut path = picked.into_path().ok()?;
    if path.extension().and_then(|e| e.to_str()).map(|e| e.eq_ignore_ascii_case(EXT)) != Some(true) {
        let mut n = path.file_name()?.to_os_string();
        n.push(format!(".{EXT}"));
        path.set_file_name(n);
    }
    Some(path)
}

pub async fn export(app: AppHandle, password: String, include_models: bool) -> AppResult<ExportResult> {
    if password.chars().count() < MIN_PASSWORD {
        return Err(AppError::msg(format!("Use a password of at least {MIN_PASSWORD} characters.")));
    }
    if BUSY.swap(true, Ordering::SeqCst) {
        return Err(AppError::msg("A backup is already running."));
    }
    CANCEL.store(false, Ordering::SeqCst);
    let res = tauri::async_runtime::spawn_blocking(move || write_backup(&app, &password, include_models))
        .await
        .map_err(|e| AppError::msg(format!("The backup stopped unexpectedly: {e}")));
    BUSY.store(false, Ordering::SeqCst);
    res?
}

fn write_backup(app: &AppHandle, password: &str, include_models: bool) -> AppResult<ExportResult> {
    let Some(path) = choose_save(app) else {
        return Ok(ExportResult { path: None, cancelled: true });
    };
    let state = app.state::<AppState>();
    let master = wisp_crypto::installed().ok_or_else(|| AppError::msg("Encryption isn't set up"))?.clone();
    let mut part = path.clone().into_os_string();
    part.push(".part");
    let part = PathBuf::from(part);
    let version = app.package_info().version.to_string();
    let mut progress = |d: u64, t: u64| emit(app, "export", d, t);
    let result = write_archive(&state.data_dir, &master, password, include_models, &version, &part, &mut progress)
        .and_then(|()| fs::rename(&part, &path).map_err(io_err));
    if let Err(e) = result {
        let _ = fs::remove_file(&part);
        return if CANCEL.load(Ordering::SeqCst) { Ok(ExportResult { path: None, cancelled: true }) } else { Err(e) };
    }
    let detail = serde_json::json!({ "models": include_models }).to_string();
    let _ = state.db()?.log_privacy_event("backup_exported", None, Some(&detail));
    if let Ok(mut known) = app.state::<crate::export::Exported>().0.lock() {
        known.push(path.clone());
    }
    Ok(ExportResult { path: Some(path.display().to_string()), cancelled: false })
}

/// Writes the backup of the data folder `dir` to `out`.
fn write_archive(
    dir: &Path,
    master: &Key,
    password: &str,
    include_models: bool,
    app_version: &str,
    out: &Path,
    progress: &mut dyn FnMut(u64, u64),
) -> AppResult<()> {
    let db_key = crate::vault::db_key_for(master);
    let tmp = dir.join(BACKUP_TMP);
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).map_err(io_err)?;
    let result = (|| -> AppResult<()> {
        progress(0, 1);
        let snapshot = tmp.join("wisp.db");
        let schema_version = wisp_storage::encryption::copy_database(&dir.join("wisp.db"), db_key.bytes(), &snapshot, db_key.bytes())?.schema_version;
        let recordings = files_in(&dir.join("recordings"));
        let models = if include_models { files_in(&dir.join("models")) } else { Vec::new() };
        let snapshot_len = fs::metadata(&snapshot).map_err(io_err)?.len();
        let total = snapshot_len + recordings.iter().chain(&models).map(|f| f.2).sum::<u64>();
        if let Some(msg) = not_enough_space(total, out.parent().and_then(crate::storage_guard::free_bytes)) {
            return Err(AppError::msg(msg));
        }
        let manifest = Manifest {
            format: FORMAT,
            app_version: app_version.to_string(),
            created_at: chrono::Local::now().to_rfc3339(),
            platform: std::env::consts::OS.to_string(),
            schema_version,
            key: wisp_crypto::lock_with_password(master, password).map_err(io_err)?,
            recordings: recordings.len(),
            models: models.iter().map(|m| m.0.clone()).collect(),
        };

        use zip::write::SimpleFileOptions;
        use zip::CompressionMethod;
        let mut zw = zip::ZipWriter::new(BufWriter::new(File::create(out).map_err(io_err)?));
        let deflate = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        // Encrypted data doesn't compress.
        let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored).large_file(true);
        zw.start_file(MANIFEST, deflate).map_err(io_err)?;
        zw.write_all(&serde_json::to_vec_pretty(&manifest).map_err(io_err)?).map_err(io_err)?;

        let mut done = 0u64;
        let mut last = 0u64;
        let mut report = |d: u64| {
            if d - last >= 8 << 20 {
                last = d;
                progress(d, total);
            }
        };
        let mut items = vec![("wisp.db".to_string(), snapshot.clone())];
        items.extend(recordings.iter().map(|(n, p, _)| (format!("recordings/{n}"), p.clone())));
        items.extend(models.iter().map(|(n, p, _)| (format!("models/{n}"), p.clone())));
        for (entry, src) in items {
            zw.start_file(entry, stored).map_err(io_err)?;
            copy_counting(&mut File::open(&src).map_err(io_err)?, &mut zw, &mut done, &mut report)?;
        }
        let w = zw.finish().map_err(io_err)?;
        w.into_inner().map_err(|e| io_err(e.into_error()))?.sync_all().map_err(io_err)?;
        progress(total, total);
        Ok(())
    })();
    let _ = fs::remove_dir_all(&tmp);
    result
}

pub fn cancel() {
    CANCEL.store(true, Ordering::SeqCst);
}

// ---------------------------------------------------------------------------
// Import
// ---------------------------------------------------------------------------

/// Where an entry of a backup goes, or `None` for anything unexpected
/// (never a path outside the staging folder).
#[derive(Debug, PartialEq)]
enum Entry<'a> {
    Database,
    Recording(&'a str),
    Model(&'a str),
}

fn entry_kind(name: &str) -> Option<Entry<'_>> {
    let plain = |s: &str| !s.is_empty() && s != "." && s != ".." && !s.starts_with('.') && !s.contains(['/', '\\', ':', '\0']);
    if name == "wisp.db" {
        return Some(Entry::Database);
    }
    if let Some(n) = name.strip_prefix("recordings/").filter(|n| plain(n)) {
        return Some(Entry::Recording(n));
    }
    name.strip_prefix("models/").filter(|n| plain(n)).map(Entry::Model)
}

fn open_archive(path: &Path) -> AppResult<zip::ZipArchive<File>> {
    zip::ZipArchive::new(File::open(path).map_err(io_err)?).map_err(|_| AppError::msg("That file isn't a Wisp backup."))
}

fn read_manifest(zip: &mut zip::ZipArchive<File>) -> AppResult<Manifest> {
    let not_backup = || AppError::msg("That file isn't a Wisp backup.");
    let f = zip.by_name(MANIFEST).map_err(|_| not_backup())?;
    let mut text = String::new();
    f.take(256 * 1024).read_to_string(&mut text).map_err(|_| not_backup())?;
    let m: Manifest = serde_json::from_str(&text).map_err(|_| not_backup())?;
    if m.format > FORMAT {
        return Err(AppError::msg("This backup was made by a newer version of Wisp. Update Wisp, then import it."));
    }
    Ok(m)
}

fn pick_file(app: &AppHandle) -> Option<PathBuf> {
    use tauri_plugin_dialog::DialogExt;
    app.dialog().file().set_title("Import data").add_filter("Wisp backup", &[EXT]).blocking_pick_file()?.into_path().ok()
}

pub async fn choose(app: AppHandle) -> AppResult<Option<BackupFile>> {
    tauri::async_runtime::spawn_blocking(move || -> AppResult<Option<BackupFile>> {
        let Some(path) = pick_file(&app) else { return Ok(None) };
        let mut zip = open_archive(&path)?;
        let manifest = read_manifest(&mut zip)?;
        if zip.by_name("wisp.db").is_err() {
            return Err(AppError::msg("This backup has no meetings database in it."));
        }
        let info = BackupFile {
            file_name: path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
            created_at: manifest.created_at.clone(),
            app_version: manifest.app_version.clone(),
            platform: manifest.platform.clone(),
            recordings: manifest.recordings,
            includes_models: !manifest.models.is_empty(),
            size_bytes: fs::metadata(&path).map(|m| m.len()).unwrap_or(0),
        };
        *app.state::<Restore>().0.lock().unwrap() = Some(Pending { path, manifest, key: None });
        Ok(Some(info))
    })
    .await
    .map_err(io_err)?
}

/// Checks the password, then copies the backup's database with this
/// computer's key into the staging folder (so the count shown is real).
pub async fn unlock(app: AppHandle, password: String) -> AppResult<Unlocked> {
    tauri::async_runtime::spawn_blocking(move || -> AppResult<Unlocked> {
        let restore = app.state::<Restore>();
        let (path, manifest) = {
            let p = restore.0.lock().unwrap();
            let p = p.as_ref().ok_or_else(|| AppError::msg("Choose a backup file first."))?;
            (p.path.clone(), p.manifest.clone())
        };
        let key = wisp_crypto::unlock_with_password(&manifest.key, &password).map_err(|e| match e {
            PasswordError::WrongPassword => AppError::msg("That password doesn't open this backup."),
            PasswordError::Damaged => AppError::msg("This backup is damaged."),
        })?;
        let state = app.state::<AppState>();
        let (here_version, current_meetings) = {
            let db = state.db()?;
            (db.schema_version()?, db.meeting_count()?)
        };
        if manifest.schema_version > here_version {
            return Err(AppError::msg("This backup was made by a newer version of Wisp. Update Wisp, then import it."));
        }
        let mut zip = open_archive(&path)?;
        let unpacked: u64 = (0..zip.len()).filter_map(|i| zip.by_index_raw(i).ok().map(|f| f.size())).sum();
        if let Some(msg) = not_enough_space(unpacked * 2, crate::storage_guard::free_bytes(&state.data_dir)) {
            return Err(AppError::msg(msg));
        }
        let staging = state.data_dir.join(IMPORT_DIR);
        let here = wisp_crypto::installed().ok_or_else(|| AppError::msg("Encryption isn't set up"))?;
        let copied = stage_database(&mut zip, &key, here, &staging)?;
        if let Some(p) = restore.0.lock().unwrap().as_mut() {
            p.key = Some(key);
        }
        Ok(Unlocked { meetings: copied.meetings, current_meetings })
    })
    .await
    .map_err(io_err)?
}

/// Copies the backup's database into a fresh `staging` folder, locked with
/// this computer's key (`here`).
fn stage_database(zip: &mut zip::ZipArchive<File>, key: &Key, here: &Key, staging: &Path) -> AppResult<wisp_storage::encryption::CopyInfo> {
    let _ = fs::remove_dir_all(staging);
    fs::create_dir_all(staging).map_err(io_err)?;
    let source = staging.join("backup.db");
    {
        let mut f = zip.by_name("wisp.db").map_err(io_err)?;
        let mut out = File::create(&source).map_err(io_err)?;
        std::io::copy(&mut f, &mut out).map_err(io_err)?;
    }
    let copied = wisp_storage::encryption::copy_database(
        &source,
        crate::vault::db_key_for(key).bytes(),
        &staging.join("wisp.db"),
        crate::vault::db_key_for(here).bytes(),
    );
    let _ = fs::remove_file(&source);
    copied.map_err(|e| {
        let _ = fs::remove_dir_all(staging);
        tracing::error!(error = %e, "backup database not restored");
        AppError::msg("This backup is damaged: its meetings couldn't be read.")
    })
}

/// Restores the recordings (sealed again with this computer's key) and any
/// models into the staging folder, then restarts to swap them in.
pub async fn import(app: AppHandle) -> AppResult<()> {
    if app.state::<AppState>().active()?.is_some() {
        return Err(AppError::msg("Stop the recording first."));
    }
    if BUSY.swap(true, Ordering::SeqCst) {
        return Err(AppError::msg("A backup is already running."));
    }
    CANCEL.store(false, Ordering::SeqCst);
    let app2 = app.clone();
    let res = tauri::async_runtime::spawn_blocking(move || stage_files(&app2))
        .await
        .map_err(|e| AppError::msg(format!("The import stopped unexpectedly: {e}")));
    BUSY.store(false, Ordering::SeqCst);
    if let Err(e) = res.and_then(|r| r) {
        if CANCEL.load(Ordering::SeqCst) {
            discard(&app);
        }
        return Err(e);
    }
    let _ = app.state::<AppState>().db().map(|db| db.log_privacy_event("backup_imported", None, None));
    crate::location::restart_into_import(&app)
}

fn stage_files(app: &AppHandle) -> AppResult<()> {
    let state = app.state::<AppState>();
    let (path, key) = {
        let p = app.state::<Restore>();
        let p = p.0.lock().unwrap();
        let p = p.as_ref().ok_or_else(|| AppError::msg("Choose a backup file first."))?;
        (p.path.clone(), p.key.clone().ok_or_else(|| AppError::msg("Enter the backup's password first."))?)
    };
    let here = wisp_crypto::installed().ok_or_else(|| AppError::msg("Encryption isn't set up"))?;
    let staging = state.data_dir.join(IMPORT_DIR);
    if !staging.join("wisp.db").is_file() {
        return Err(AppError::msg("Enter the backup's password first."));
    }
    let mut progress = |d: u64, t: u64| emit(app, "import", d, t);
    stage_archive(&path, &key, here, &staging, &state.data_dir.join("models"), &mut progress)
}

/// Unpacks the recordings (sealed again with `here`) and the models this
/// computer doesn't have into `staging`. The database is staged by `unlock`.
fn stage_archive(
    path: &Path,
    key: &Key,
    here: &Key,
    staging: &Path,
    models_here: &Path,
    progress: &mut dyn FnMut(u64, u64),
) -> AppResult<()> {
    fs::create_dir_all(staging.join("recordings")).map_err(io_err)?;
    fs::create_dir_all(staging.join("models")).map_err(io_err)?;
    let mut zip = open_archive(path)?;
    let total: u64 = (0..zip.len()).filter_map(|i| zip.by_index_raw(i).ok().map(|f| f.size())).sum();
    let mut done = 0u64;
    let mut last = 0u64;
    let mut report = |d: u64| {
        if d - last >= 8 << 20 {
            last = d;
            progress(d, total);
        }
    };
    for i in 0..zip.len() {
        let mut f = zip.by_index(i).map_err(io_err)?;
        if f.is_dir() {
            continue;
        }
        let Ok(name) = f.name().map(|n| n.into_owned()) else {
            done += f.size();
            continue;
        };
        match entry_kind(&name) {
            Some(Entry::Recording(n)) => {
                let dst = staging.join("recordings").join(n);
                if let Some(base) = n.strip_suffix(".enc") {
                    // Sealed: unpack, then seal again with this computer's key.
                    let tmp = staging.join("recordings").join(format!(".{base}.unpack"));
                    copy_counting(&mut f, &mut File::create(&tmp).map_err(io_err)?, &mut done, &mut report)?;
                    let r = wisp_crypto::reseal(&tmp, key, &dst, here);
                    let _ = fs::remove_file(&tmp);
                    if let Err(e) = r {
                        tracing::warn!(error = %e, file = n, "recording in backup couldn't be opened; skipped");
                        let _ = fs::remove_file(&dst);
                    }
                } else {
                    copy_counting(&mut f, &mut File::create(&dst).map_err(io_err)?, &mut done, &mut report)?;
                }
            }
            Some(Entry::Model(n)) if !models_here.join(n).exists() => {
                copy_counting(&mut f, &mut File::create(staging.join("models").join(n)).map_err(io_err)?, &mut done, &mut report)?;
            }
            _ => done += f.size(),
        }
    }
    progress(total, total);
    Ok(())
}

/// Forgets a backup that was picked but not imported.
pub fn discard(app: &AppHandle) {
    app.state::<Restore>().0.lock().unwrap().take();
    let _ = fs::remove_dir_all(app.state::<AppState>().data_dir.join(IMPORT_DIR));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A data folder as Wisp leaves it: database, a sealed recording, a model.
    fn data_folder(dir: &Path, master: &Key) -> (String, Vec<i16>) {
        fs::create_dir_all(dir.join("recordings")).unwrap();
        fs::create_dir_all(dir.join("models")).unwrap();
        let db = wisp_storage::Db::open(&dir.join("wisp.db"), crate::vault::db_key_for(master).bytes()).unwrap();
        let m = db.create_meeting("Board review", "manual", "completed").unwrap();
        let rec = dir.join("recordings").join(format!("{}-microphone.wav.enc", m.id));
        let samples: Vec<i16> = (0..50_000).map(|i| (i % 500) as i16 - 250).collect();
        let mut w = wisp_crypto::SealedWriter::create(&rec, master, wisp_crypto::AudioFormat::mono16(16_000)).unwrap();
        w.write_i16(&samples).unwrap();
        w.finish().unwrap();
        db.add_recording(&wisp_storage::NewRecording {
            meeting_id: m.id.clone(),
            channel: "microphone".into(),
            path: rec.to_string_lossy().into_owned(),
            format: "wav".into(),
            sample_rate: 16_000,
            channels: 1,
            device_name: None,
        })
        .unwrap();
        fs::write(dir.join("models/ggml-base.bin"), b"model bytes").unwrap();
        (m.id, samples)
    }

    #[test]
    fn backup_restores_on_another_computer_with_its_own_key() {
        let root_dir = std::env::temp_dir().join(format!("wisp-backup-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root_dir);
        fs::create_dir_all(&root_dir).unwrap();
        let root = &root_dir;
        let (old_dir, new_dir) = (root.join("old"), root.join("new"));
        let (old_key, new_key) = (Key::generate().unwrap(), Key::generate().unwrap());
        let (meeting, samples) = data_folder(&old_dir, &old_key);

        // The new computer already has a meeting of its own.
        fs::create_dir_all(new_dir.join("recordings")).unwrap();
        wisp_storage::Db::open(&new_dir.join("wisp.db"), crate::vault::db_key_for(&new_key).bytes())
            .unwrap()
            .create_meeting("Scratch", "manual", "completed")
            .unwrap();

        let file = root.join("Wisp backup.wispbackup");
        write_archive(&old_dir, &old_key, "long password", true, "0.9.0", &file, &mut |_, _| {}).unwrap();
        assert!(!old_dir.join(BACKUP_TMP).exists());
        let raw = fs::read(&file).unwrap();
        assert!(!raw.windows(12).any(|w| w == b"Board review"), "meeting text readable in the backup");
        assert!(!raw.windows(64).any(|w| w == old_key.to_hex().as_bytes()), "key readable in the backup");

        // Restore: password, database, files, then the swap at next start.
        let mut zip = open_archive(&file).unwrap();
        let manifest = read_manifest(&mut zip).unwrap();
        assert_eq!(manifest.recordings, 1);
        assert_eq!(manifest.models, vec!["ggml-base.bin".to_string()]);
        assert!(wisp_crypto::unlock_with_password(&manifest.key, "wrong password").is_err());
        let key = wisp_crypto::unlock_with_password(&manifest.key, "long password").unwrap();
        let staging = new_dir.join(IMPORT_DIR);
        let info = stage_database(&mut zip, &key, &new_key, &staging).unwrap();
        assert_eq!(info.meetings, 1);
        stage_archive(&file, &key, &new_key, &staging, &new_dir.join("models"), &mut |_, _| {}).unwrap();
        crate::location::apply_import(&new_dir).unwrap();

        let db = wisp_storage::Db::open(&new_dir.join("wisp.db"), crate::vault::db_key_for(&new_key).bytes()).unwrap();
        assert_eq!(db.meeting_count().unwrap(), 1, "the backup replaced this computer's meetings");
        assert_eq!(db.get_meeting(&meeting).unwrap().title, "Board review");
        assert_eq!(db.relocate_recordings(&new_dir.join("recordings")).unwrap(), 1);
        let rec = db.recordings_for(&meeting).unwrap().remove(0);
        assert!(rec.path.starts_with(&*new_dir.to_string_lossy()));
        let mut r = wisp_crypto::SealedReader::open(Path::new(&rec.path), &new_key).expect("sealed with the new key");
        let mut plain = Vec::new();
        r.read_to_end(&mut plain).unwrap();
        assert_eq!(plain.len(), samples.len() * 2);
        assert!(wisp_crypto::SealedReader::open(Path::new(&rec.path), &old_key).is_err());
        assert_eq!(fs::read(new_dir.join("models/ggml-base.bin")).unwrap(), b"model bytes");
        assert!(!staging.exists());
        let _ = fs::remove_dir_all(&root_dir);
    }

    #[test]
    fn only_expected_entries_are_restored() {
        assert_eq!(entry_kind("wisp.db"), Some(Entry::Database));
        assert_eq!(entry_kind("recordings/a-microphone.wav.enc"), Some(Entry::Recording("a-microphone.wav.enc")));
        assert_eq!(entry_kind("models/ggml-base.bin"), Some(Entry::Model("ggml-base.bin")));
        for bad in [
            "recordings/../wisp.db",
            "recordings/..",
            "recordings/",
            "recordings/sub/a.wav.enc",
            "recordings/..\\..\\x",
            "models/C:x",
            "models/.hidden",
            "/etc/passwd",
            "wisp-backup.json",
            "other/file",
        ] {
            assert!(!matches!(entry_kind(bad), Some(Entry::Recording(_)) | Some(Entry::Model(_))), "{bad}");
        }
    }
}
