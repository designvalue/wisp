//! Where Wisp keeps its data (ADR 0012). By default that's the app data
//! folder (`~/Library/Application Support/org.wisp.desktop` on macOS). People
//! can pick another folder (another disk, an external drive) in Settings.
//!
//! The choice lives in a small pointer file, `data-location.json`, that
//! always stays in the default folder: it must be readable before the
//! encrypted database is opened. It holds no meeting data.
//!
//! The database can't move while it's open, so a move happens at the next
//! start, before anything is opened: Wisp writes `moveTo` and restarts,
//! `prepare` moves every file (a rename on the same disk; otherwise copy,
//! check sizes, then delete the old copy once the database opened at the new
//! place and its recording paths were updated). If anything fails the data
//! stays where it was and Settings says why. Nothing is ever deleted before
//! its copy is checked.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::error::{AppError, AppResult};
use crate::state::AppState;

pub const POINTER: &str = "data-location.json";
/// Kept in each data folder; never moved (each folder has its own).
const LOCK: &str = ".lock";
/// The folder Wisp creates inside a chosen folder that isn't empty.
const SUBFOLDER: &str = "Wisp";
/// A backup being restored (see `backup.rs`): the data, already locked
/// with this computer's key, waiting for the next start.
pub const IMPORT_DIR: &str = ".import";
/// The data a restored backup replaced, deleted once the new data opened.
const REPLACED_DIR: &str = ".replaced";
/// Scratch space while a backup is written.
pub const BACKUP_TMP: &str = ".backup-tmp";

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
struct Pointer {
    /// The data folder; `None` is the default folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    path: Option<PathBuf>,
    /// A move asked for; done at the next start.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    move_to: Option<PathBuf>,
    /// After a copy to another disk: the old folder, deleted once the database
    /// opened at the new place.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    moved_from: Option<PathBuf>,
    /// Files copied from `moved_from` (deleted with it); renamed ones are gone already.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    copied: Vec<String>,
    /// Why the last move didn't happen, for Settings.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    last_error: Option<String>,
    /// The last move worked (shown once in Settings).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    moved: bool,
    /// A restored backup is ready in `IMPORT_DIR`; it replaces the data at
    /// the next start.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    import_ready: bool,
    /// The last start restored a backup (shown once in Settings).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    imported: bool,
    /// Why the last restore didn't happen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    import_error: Option<String>,
}

fn read_pointer(default: &Path) -> Pointer {
    fs::read(default.join(POINTER)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn write_pointer(default: &Path, p: &Pointer) -> std::io::Result<()> {
    let path = default.join(POINTER);
    if *p == Pointer::default() {
        return match fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    }
    let tmp = default.join(format!("{POINTER}.tmp"));
    fs::write(&tmp, serde_json::to_vec_pretty(p).map_err(std::io::Error::other)?)?;
    fs::rename(tmp, path)
}

/// The data folder the pointer names (no moving). Used by `wisp --mcp` and
/// the recovery-key screen.
pub fn current(default: &Path) -> PathBuf {
    read_pointer(default).path.unwrap_or_else(|| default.to_path_buf())
}

/// At startup, before the data is opened: does a pending move and returns
/// the folder to open. `Err` when a chosen folder isn't there (a drive that
/// isn't connected): Wisp must not start over with empty data.
pub fn prepare(default: &Path) -> Result<PathBuf, String> {
    let mut p = read_pointer(default);
    let current = p.path.clone().unwrap_or_else(|| default.to_path_buf());
    if let Some(to) = p.move_to.take() {
        match move_data(&current, &to, default) {
            Ok(copied) => {
                tracing::info!(from = %current.display(), to = %to.display(), copied = copied.len(), "data moved");
                p.path = (to != default).then_some(to.clone());
                p.moved = true;
                p.last_error = None;
                if !copied.is_empty() {
                    p.moved_from = Some(current);
                    p.copied = copied;
                }
            }
            Err(e) => {
                tracing::error!(error = %e, "data not moved");
                p.last_error = Some(e);
            }
        }
        write_pointer(default, &p).map_err(|e| format!("Wisp couldn't save where your data is ({e})."))?;
    }
    let dir = p.path.clone().unwrap_or_else(|| default.to_path_buf());
    if p.path.is_some() && !dir.is_dir() {
        return Err(format!(
            "Wisp keeps your meetings in “{}”, which isn't available right now. If it's on an external drive, connect it and open Wisp again.",
            dir.display()
        ));
    }
    if std::mem::take(&mut p.import_ready) {
        match apply_import(&dir) {
            Ok(()) => {
                tracing::info!("backup restored");
                p.imported = true;
                p.import_error = None;
            }
            Err(e) => {
                tracing::error!(error = %e, "backup not restored");
                p.import_error = Some(e);
            }
        }
        write_pointer(default, &p).map_err(|e| format!("Wisp couldn't save where your data is ({e})."))?;
    }
    // Leftovers of a restore that was started but not finished, or of a backup.
    for stale in [IMPORT_DIR, BACKUP_TMP] {
        let _ = fs::remove_dir_all(dir.join(stale));
    }
    Ok(dir)
}

/// The parts of the data a restored backup replaces.
const DATA_PARTS: [&str; 4] = ["wisp.db", "wisp.db-wal", "wisp.db-shm", "recordings"];

/// Swaps in a restored backup from `IMPORT_DIR`: the current data goes to
/// `REPLACED_DIR` (deleted by `finish` once the new database opened), the
/// restored data takes its place, and models it brought are added. If any
/// step fails, the current data is put back.
pub(crate) fn apply_import(dir: &Path) -> Result<(), String> {
    let staged = dir.join(IMPORT_DIR);
    if !staged.join("wisp.db").is_file() {
        return Err("The backup wasn't fully restored. Import it again.".into());
    }
    let old = dir.join(REPLACED_DIR);
    let _ = fs::remove_dir_all(&old);
    fs::create_dir_all(&old).map_err(|e| format!("Wisp couldn't restore the backup ({e})."))?;
    let mut moved_aside = Vec::new();
    let mut moved_in = Vec::new();
    let result = (|| -> std::io::Result<()> {
        for name in DATA_PARTS {
            if dir.join(name).exists() {
                fs::rename(dir.join(name), old.join(name))?;
                moved_aside.push(name);
            }
        }
        for name in DATA_PARTS {
            if staged.join(name).exists() {
                fs::rename(staged.join(name), dir.join(name))?;
                moved_in.push(name);
            }
        }
        Ok(())
    })();
    if let Err(e) = result {
        for name in moved_in {
            let _ = fs::rename(dir.join(name), staged.join(name));
        }
        for name in moved_aside {
            let _ = fs::rename(old.join(name), dir.join(name));
        }
        return Err(format!("Wisp couldn't restore the backup ({e}). Your meetings here weren't changed."));
    }
    // Models the backup brought, unless this computer has them already.
    if let Ok(models) = fs::read_dir(staged.join("models")) {
        let _ = fs::create_dir_all(dir.join("models"));
        for e in models.flatten() {
            let to = dir.join("models").join(e.file_name());
            if !to.exists() {
                let _ = fs::rename(e.path(), to);
            }
        }
    }
    let _ = fs::remove_dir_all(&staged);
    Ok(())
}

/// After the database opened: point recordings at this folder (after a
/// move, a switch, or a folder moved by hand), then delete the old copy of
/// files that were copied and checked.
pub fn finish(default: &Path, data_dir: &Path, db: &wisp_storage::Db) {
    match db.relocate_recordings(&data_dir.join("recordings")) {
        Ok(0) => {}
        Ok(n) => tracing::info!(n, "recordings pointed at the data folder"),
        Err(e) => {
            tracing::error!(error = %e, "recording paths not updated; keeping any old copy");
            return;
        }
    }
    // A restored backup opened: the data it replaced can go.
    let _ = fs::remove_dir_all(data_dir.join(REPLACED_DIR));
    let mut p = read_pointer(default);
    let Some(from) = p.moved_from.clone() else { return };
    for name in &p.copied {
        let path = from.join(name);
        let r = if path.is_dir() { fs::remove_dir_all(&path) } else { fs::remove_file(&path) };
        if let Err(e) = r {
            tracing::warn!(error = %e, path = %path.display(), "old copy not deleted");
        }
    }
    if from != default {
        let _ = fs::remove_file(from.join(LOCK));
        let _ = fs::remove_dir(&from); // only if now empty
    }
    p.moved_from = None;
    p.copied.clear();
    let _ = write_pointer(default, &p);
}

/// Everything in the data folder except the pointer and the lock.
fn entries(dir: &Path) -> std::io::Result<Vec<String>> {
    let mut names = Vec::new();
    for e in fs::read_dir(dir)? {
        let name = e?.file_name().to_string_lossy().into_owned();
        let scratch = [IMPORT_DIR, REPLACED_DIR, BACKUP_TMP].contains(&name.as_str());
        if name != POINTER && name != LOCK && !scratch && !name.starts_with(&format!("{POINTER}.")) {
            names.push(name);
        }
    }
    names.sort();
    Ok(names)
}

/// Moves the data. Returns the names that were copied (their originals are
/// deleted later by `finish_move`); renamed ones are already gone.
fn move_data(from: &Path, to: &Path, default: &Path) -> Result<Vec<String>, String> {
    if from == to {
        return Ok(vec![]);
    }
    check_target(from, to, default)?;
    fs::create_dir_all(to).map_err(|e| format!("Wisp couldn't create “{}” ({e}).", to.display()))?;
    let names = entries(from).map_err(|e| format!("Wisp couldn't read its data folder ({e})."))?;
    let mut copied = Vec::new();
    let mut renamed = Vec::new();
    for name in &names {
        let (src, dst) = (from.join(name), to.join(name));
        if fs::rename(&src, &dst).is_ok() {
            renamed.push(name.clone());
            continue;
        }
        // Another disk: copy, then check every file arrived whole.
        let result = copy_tree(&src, &dst).and_then(|_| same_tree(&src, &dst));
        if let Err(e) = result {
            // Undo: put renamed files back, drop partial copies.
            for n in &renamed {
                let _ = fs::rename(to.join(n), from.join(n));
            }
            for n in copied.iter().chain(std::iter::once(name)) {
                let d = to.join(n);
                let _ = if d.is_dir() { fs::remove_dir_all(&d) } else { fs::remove_file(&d) };
            }
            return Err(format!("Copying “{name}” failed ({e}). Your data is still in “{}”.", from.display()));
        }
        copied.push(name.clone());
    }
    Ok(copied)
}

fn copy_tree(src: &Path, dst: &Path) -> std::io::Result<()> {
    if src.is_dir() {
        fs::create_dir_all(dst)?;
        for e in fs::read_dir(src)? {
            let e = e?;
            copy_tree(&e.path(), &dst.join(e.file_name()))?;
        }
        Ok(())
    } else {
        fs::copy(src, dst).map(|_| ())
    }
}

fn same_tree(src: &Path, dst: &Path) -> std::io::Result<()> {
    if src.is_dir() {
        for e in fs::read_dir(src)? {
            let e = e?;
            same_tree(&e.path(), &dst.join(e.file_name()))?;
        }
        Ok(())
    } else if fs::metadata(src)?.len() == fs::metadata(dst)?.len() {
        Ok(())
    } else {
        Err(std::io::Error::other(format!("{} is incomplete", dst.display())))
    }
}

pub fn size_of(path: &Path) -> u64 {
    match fs::symlink_metadata(path) {
        Ok(m) if m.is_dir() => fs::read_dir(path).map(|it| it.flatten().map(|e| size_of(&e.path())).sum()).unwrap_or(0),
        Ok(m) => m.len(),
        Err(_) => 0,
    }
}

fn is_empty_dir(p: &Path) -> bool {
    fs::read_dir(p).map(|mut it| it.all(|e| e.map(|e| e.file_name() == ".DS_Store").unwrap_or(false))).unwrap_or(false)
}

/// The folder a move would use, given the folder the user picked: the
/// folder itself if it's empty, else a "Wisp" folder inside it.
fn target_for(picked: &Path, default: &Path) -> PathBuf {
    if picked == default || is_empty_dir(picked) || picked.join("wisp.db").exists() {
        picked.to_path_buf()
    } else {
        picked.join(SUBFOLDER)
    }
}

fn check_target(from: &Path, to: &Path, default: &Path) -> Result<(), String> {
    if to.starts_with(from) && to != default {
        return Err("Pick a folder outside Wisp's current data folder.".into());
    }
    if from.starts_with(to) && to != default {
        return Err("Pick a folder that doesn't contain Wisp's current data folder.".into());
    }
    if to.exists() && to != default && !is_empty_dir(to) {
        return Err(format!("“{}” isn't empty.", to.display()));
    }
    if to == default && default.join("wisp.db").exists() {
        return Err("The default folder already has Wisp data in it.".into());
    }
    Ok(())
}

/// Whether Wisp can write there (creates and deletes a test file).
fn writable(dir: &Path) -> bool {
    let probe = dir.join(".wisp-write-test");
    let ok = fs::write(&probe, b"ok").is_ok();
    let _ = fs::remove_file(&probe);
    ok
}

// ---- Settings ------------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DataLocation {
    pub path: String,
    pub default_path: String,
    pub is_default: bool,
    /// Bytes Wisp's data uses.
    pub used_bytes: u64,
    /// Of that: recordings, downloaded models, and the meetings database
    /// (transcripts, notes, summaries, search). The rest is small files.
    pub recordings_bytes: u64,
    pub models_bytes: u64,
    pub database_bytes: u64,
    pub free_bytes: Option<u64>,
    /// Why the last move didn't happen.
    pub last_error: Option<String>,
    /// The last restart moved the data (shown once).
    pub just_moved: bool,
    /// The last restart restored a backup (shown once).
    pub just_imported: bool,
    /// Why the last restore didn't happen.
    pub import_error: Option<String>,
}

/// A folder the user picked, checked and waiting for "Move" / "Use".
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MovePlan {
    pub target: String,
    /// "move": copy the data there. "use": that folder already has Wisp data;
    /// switch to it (the data here stays where it is).
    pub action: String,
    pub needed_bytes: u64,
    pub free_bytes: Option<u64>,
    /// Same disk: the move is instant.
    pub same_disk: bool,
}

#[derive(Default)]
pub struct Planned(Mutex<Option<(PathBuf, bool)>>);

fn default_dir(app: &AppHandle) -> AppResult<PathBuf> {
    app.path().app_data_dir().map_err(|e| AppError::msg(e.to_string()))
}

pub fn status(app: &AppHandle) -> AppResult<DataLocation> {
    let default = default_dir(app)?;
    let mut p = read_pointer(&default);
    let state = app.state::<AppState>();
    let dir = state.data_dir.clone();
    let just_moved = std::mem::take(&mut p.moved);
    let just_imported = std::mem::take(&mut p.imported);
    let import_error = p.import_error.take();
    if just_moved || just_imported || import_error.is_some() {
        let _ = write_pointer(&default, &p);
    }
    Ok(DataLocation {
        path: dir.to_string_lossy().into_owned(),
        default_path: default.to_string_lossy().into_owned(),
        is_default: dir == default,
        used_bytes: entries(&dir).map(|n| n.iter().map(|n| size_of(&dir.join(n))).sum()).unwrap_or(0),
        recordings_bytes: size_of(&dir.join("recordings")),
        models_bytes: size_of(&dir.join("models")),
        database_bytes: ["wisp.db", "wisp.db-wal", "wisp.db-shm"].iter().map(|n| size_of(&dir.join(n))).sum(),
        free_bytes: crate::storage_guard::free_bytes(&dir),
        last_error: p.last_error,
        just_moved,
        just_imported,
        import_error,
    })
}

#[cfg(unix)]
fn same_disk(a: &Path, b: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let dev = |p: &Path| p.ancestors().find_map(|a| fs::metadata(a).ok()).map(|m| m.dev());
    dev(a).is_some() && dev(a) == dev(b)
}

#[cfg(not(unix))]
fn same_disk(a: &Path, b: &Path) -> bool {
    a.components().next() == b.components().next()
}

/// Checks a folder the user picked (or the default one) and remembers it.
pub fn plan(app: &AppHandle, picked: PathBuf) -> AppResult<MovePlan> {
    let default = default_dir(app)?;
    let state = app.state::<AppState>();
    let from = state.data_dir.clone();
    let target = target_for(&picked, &default);
    if target == from {
        return Err(AppError::msg("Wisp already keeps its data there."));
    }
    let existing = target.join("wisp.db").exists();
    if !existing {
        check_target(&from, &target, &default).map_err(AppError::msg)?;
        if !writable(&picked) {
            return Err(AppError::msg("Wisp can't write to that folder. Pick another one, or check its permissions."));
        }
    }
    let same = same_disk(&from, &picked);
    let needed = if existing || same { 0 } else { entries(&from).map(|n| n.iter().map(|n| size_of(&from.join(n))).sum()).unwrap_or(0) };
    let free = crate::storage_guard::free_bytes(&picked);
    // Keep 1 GB spare so recording can go on after the move.
    if let Some(free) = free {
        if needed > 0 && needed + (1 << 30) > free {
            return Err(AppError::msg(format!(
                "That disk has {} free; Wisp's data needs {} plus some room to record.",
                crate::storage_guard::human(free),
                crate::storage_guard::human(needed)
            )));
        }
    }
    *app.state::<Planned>().0.lock().unwrap() = Some((target.clone(), existing));
    Ok(MovePlan {
        target: target.to_string_lossy().into_owned(),
        action: if existing { "use" } else { "move" }.into(),
        needed_bytes: needed,
        free_bytes: free,
        same_disk: same,
    })
}

/// Applies the last plan and restarts. Refused while recording.
pub fn apply(app: &AppHandle) -> AppResult<()> {
    let state = app.state::<AppState>();
    if state.active()?.is_some() {
        return Err(AppError::msg("Stop the recording first."));
    }
    let (target, existing) = app
        .state::<Planned>()
        .0
        .lock()
        .unwrap()
        .take()
        .ok_or_else(|| AppError::msg("Pick a folder first."))?;
    let default = default_dir(app)?;
    let mut p = read_pointer(&default);
    p.last_error = None;
    if existing {
        p.path = (target != default).then_some(target.clone());
    } else {
        p.move_to = Some(target.clone());
    }
    write_pointer(&default, &p).map_err(|e| AppError::msg(format!("Wisp couldn't save the new location ({e}).")))?;
    let _ = state.db().map(|db| db.log_privacy_event(if existing { "data_location_switched" } else { "data_location_move" }, None, None));
    tracing::info!(to = %target.display(), existing, "restarting to change the data location");
    app.restart()
}

/// A restored backup is ready in `IMPORT_DIR`: swap it in and restart.
pub fn restart_into_import(app: &AppHandle) -> AppResult<()> {
    let default = default_dir(app)?;
    let mut p = read_pointer(&default);
    p.import_ready = true;
    p.import_error = None;
    write_pointer(&default, &p).map_err(|e| AppError::msg(format!("Wisp couldn't save the restore ({e}).")))?;
    tracing::info!("restarting to restore a backup");
    app.restart()
}

/// From the locked screen when the chosen folder is missing: go back to the
/// default folder (the data in the missing folder isn't touched).
pub fn reset(app: &AppHandle) -> AppResult<()> {
    let default = default_dir(app)?;
    let mut p = read_pointer(&default);
    p.path = None;
    p.move_to = None;
    write_pointer(&default, &p).map_err(|e| AppError::msg(e.to_string()))?;
    app.restart()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("wisp-loc-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn fill(dir: &Path) {
        fs::create_dir_all(dir.join("recordings")).unwrap();
        fs::write(dir.join("wisp.db"), b"db").unwrap();
        fs::write(dir.join("recordings/a.wav.enc"), vec![7u8; 4096]).unwrap();
        fs::write(dir.join(LOCK), b"").unwrap();
    }

    #[test]
    fn moves_and_comes_back() {
        let root = tmp("move");
        let default = root.join("default");
        fs::create_dir_all(&default).unwrap();
        fill(&default);
        let target = root.join("drive/Wisp");

        // Ask for a move; it happens at the next start.
        write_pointer(&default, &Pointer { move_to: Some(target.clone()), ..Default::default() }).unwrap();
        let dir = prepare(&default).unwrap();
        assert_eq!(dir, target);
        assert!(target.join("wisp.db").exists());
        assert_eq!(fs::read(target.join("recordings/a.wav.enc")).unwrap().len(), 4096);
        assert!(!default.join("wisp.db").exists(), "same disk: renamed, not copied");
        assert!(default.join(LOCK).exists(), "each folder keeps its own lock");
        let p = read_pointer(&default);
        assert_eq!(p.path.as_deref(), Some(target.as_path()));
        assert!(p.moved);

        // Back to the default.
        write_pointer(&default, &Pointer { path: Some(target.clone()), move_to: Some(default.clone()), ..Default::default() }).unwrap();
        assert_eq!(prepare(&default).unwrap(), default);
        assert!(default.join("wisp.db").exists());
        assert_eq!(read_pointer(&default).path, None);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_missing_folder_never_starts_over() {
        let root = tmp("missing");
        let default = root.join("default");
        fs::create_dir_all(&default).unwrap();
        write_pointer(&default, &Pointer { path: Some(root.join("unplugged")), ..Default::default() }).unwrap();
        let err = prepare(&default).unwrap_err();
        assert!(err.contains("isn't available"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn refuses_a_folder_with_other_files_and_keeps_the_data() {
        let root = tmp("busy");
        let default = root.join("default");
        fs::create_dir_all(&default).unwrap();
        fill(&default);
        let busy = root.join("busy");
        fs::create_dir_all(&busy).unwrap();
        fs::write(busy.join("notes.txt"), b"mine").unwrap();
        write_pointer(&default, &Pointer { move_to: Some(busy.clone()), ..Default::default() }).unwrap();
        assert_eq!(prepare(&default).unwrap(), default);
        assert!(default.join("wisp.db").exists());
        assert!(read_pointer(&default).last_error.unwrap().contains("isn't empty"));
        // Picking it in Settings uses a "Wisp" folder inside instead.
        assert_eq!(target_for(&busy, &default), busy.join(SUBFOLDER));
        assert_eq!(target_for(&root.join("default"), &default), default);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn copies_are_checked_before_anything_is_deleted() {
        let root = tmp("copy");
        let (a, b) = (root.join("a"), root.join("b"));
        fill(&a);
        copy_tree(&a.join("recordings"), &b.join("recordings")).unwrap();
        assert!(same_tree(&a.join("recordings"), &b.join("recordings")).is_ok());
        fs::write(b.join("recordings/a.wav.enc"), b"short").unwrap();
        assert!(same_tree(&a.join("recordings"), &b.join("recordings")).is_err());
        let _ = fs::remove_dir_all(&root);
    }
}
