//! Encryption at rest, app side (PRD §12): the master key lives in the
//! system keychain (macOS Keychain, Windows Credential Manager, Secret
//! Service on Linux). Every other key is derived from it. At start-up the
//! database and older recordings made before encryption are converted.
//!
//! A new key is only ever made when there is nothing encrypted yet; if the
//! key can't be read while encrypted data exists, Wisp stops rather than
//! start over, so data is never orphaned by a fresh key.

use std::path::{Path, PathBuf};

use serde::Serialize;
use tauri::{AppHandle, Manager};
use wisp_crypto::Key;
use wisp_storage::encryption::{self, FileState};

use crate::state::AppState;

const SERVICE: &str = "org.wisp.desktop";
const ACCOUNT: &str = "data-key";
/// Only used where no system keychain exists (some Linux setups).
const KEY_FILE: &str = "data.key";
const DB_PURPOSE: &str = "wisp database v1";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum KeyStore {
    Keychain,
    File,
}

pub struct Vault {
    pub master: Key,
    pub store: KeyStore,
}

impl Vault {
    pub fn db_key(&self) -> Key {
        self.master.derive(DB_PURPOSE)
    }
}

/// The database key that belongs to a master key.
pub fn db_key_for(master: &Key) -> Key {
    master.derive(DB_PURPOSE)
}

/// Whether anything on disk is already encrypted (and so needs the old key).
fn has_encrypted_data(data_dir: &Path) -> bool {
    let db = matches!(encryption::file_state(&data_dir.join("wisp.db")), Ok(FileState::Encrypted));
    let audio = std::fs::read_dir(data_dir.join("recordings"))
        .map(|d| d.flatten().any(|e| e.file_name().to_string_lossy().ends_with(".enc")))
        .unwrap_or(false);
    db || audio
}

fn read_key_file(path: &Path) -> Result<Key, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("Wisp couldn't read its key file ({e})."))?;
    Key::from_hex(&text).ok_or_else(|| "Wisp's key file is damaged.".to_string())
}

fn write_key_file(path: &Path, key: &Key) -> Result<(), String> {
    use std::io::Write;
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut f = opts.open(path).map_err(|e| format!("Wisp couldn't save its key ({e})."))?;
    f.write_all(key.to_hex().as_bytes()).and_then(|_| f.sync_all()).map_err(|e| format!("Wisp couldn't save its key ({e})."))
}

/// Why Wisp can't open the user's data. `recoverable`: a recovery key may
/// fix it (the key is missing or wrong, not e.g. a disk error).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Locked {
    pub reason: String,
    pub recoverable: bool,
    /// The chosen data folder isn't there (ADR 0012): offer to go back to
    /// the default folder.
    pub location_missing: bool,
}

impl Locked {
    pub fn fatal(reason: String) -> Self {
        Self { reason, recoverable: false, location_missing: false }
    }
}

fn entry() -> Result<keyring::Entry, String> {
    keyring::Entry::new(SERVICE, ACCOUNT).map_err(|e| e.to_string())
}

/// Saves `key` in the keychain and reads it back. Where there is no
/// keychain at all (Linux without Secret Service) it goes to a private file;
/// on macOS and Windows a refusal is an error, never a silent plaintext file.
fn store_key(data_dir: &Path, key: &Key) -> Result<KeyStore, String> {
    let hex = zeroize::Zeroizing::new(key.to_hex());
    let saved = entry().and_then(|e| {
        e.set_password(&hex).map_err(|e| e.to_string())?;
        let back = zeroize::Zeroizing::new(e.get_password().map_err(|e| e.to_string())?);
        if *back == *hex {
            Ok(())
        } else {
            Err("the keychain returned a different key".into())
        }
    });
    match saved {
        Ok(()) => Ok(KeyStore::Keychain),
        Err(e) if cfg!(target_os = "linux") => {
            tracing::warn!(error = %e, "no usable system keychain; keeping the encryption key in a private file");
            let path = data_dir.join(KEY_FILE);
            let _ = std::fs::remove_file(&path);
            write_key_file(&path, key)?;
            Ok(KeyStore::File)
        }
        Err(e) => Err(format!(
            "Wisp couldn't save its encryption key in the system keychain ({e}). Open Wisp again and allow it to use the keychain."
        )),
    }
}

/// Loads the master key, creating it on first run.
pub fn unlock(data_dir: &Path) -> Result<Vault, Locked> {
    let key_file = data_dir.join(KEY_FILE);
    let read = entry().and_then(|e| {
        e.get_password().map(zeroize::Zeroizing::new).map_err(|err| match err {
            keyring::Error::NoEntry => String::new(),
            other => other.to_string(),
        })
    });
    match read {
        Ok(hex) => Key::from_hex(&hex).map(|master| Vault { master, store: KeyStore::Keychain }).ok_or_else(|| Locked {
            location_missing: false,
            reason: "Wisp's encryption key in the system keychain is damaged.".into(),
            recoverable: true,
        }),
        Err(_) if key_file.exists() => {
            read_key_file(&key_file).map(|master| Vault { master, store: KeyStore::File }).map_err(|reason| Locked { reason, recoverable: true, location_missing: false })
        }
        Err(reason) if has_encrypted_data(data_dir) => Err(Locked {
            location_missing: false,
            reason: if reason.is_empty() {
                "Wisp's encryption key is missing from the system keychain.".into()
            } else {
                format!("Wisp couldn't read its encryption key from the system keychain ({reason}). If you denied access, quit and open Wisp again, then allow it.")
            },
            recoverable: true,
        }),
        // Nothing is encrypted yet: first run with encryption (or a
        // keychain that doesn't exist). Make the key.
        Err(_) => {
            let master = Key::generate().map_err(|e| Locked::fatal(e.to_string()))?;
            let store = store_key(data_dir, &master).map_err(Locked::fatal)?;
            Ok(Vault { master, store })
        }
    }
}

/// Recovery key format: the master key in 8 groups of 8 hex digits.
pub fn format_recovery_key(key: &Key) -> String {
    let hex = zeroize::Zeroizing::new(key.to_hex().to_uppercase());
    hex.as_bytes().chunks(8).map(|c| String::from_utf8_lossy(c).into_owned()).collect::<Vec<_>>().join("-")
}

pub fn parse_recovery_key(text: &str) -> Option<Key> {
    let hex: zeroize::Zeroizing<String> = zeroize::Zeroizing::new(text.chars().filter(|c| c.is_ascii_hexdigit()).collect());
    Key::from_hex(&hex)
}

/// Unlocks with a recovery key typed by the user: it must open the existing
/// data (database, or failing that an encrypted recording). Then it is saved
/// in the keychain again.
pub fn recover(data_dir: &Path, text: &str) -> Result<(), String> {
    let key = parse_recovery_key(text).ok_or("That isn't a Wisp recovery key: it has 64 letters and digits.")?;
    let db = data_dir.join("wisp.db");
    let opens = if matches!(encryption::file_state(&db), Ok(FileState::Encrypted)) {
        encryption::check_key(&db, key.derive(DB_PURPOSE).bytes())
    } else {
        std::fs::read_dir(data_dir.join("recordings"))
            .map(|d| {
                d.flatten()
                    .map(|e| e.path())
                    .find(|p| p.to_string_lossy().ends_with(".enc"))
                    .map(|p| wisp_crypto::SealedReader::open(&p, &key).is_ok())
                    .unwrap_or(false)
            })
            .unwrap_or(false)
    };
    if !opens {
        return Err("That recovery key doesn't open your meetings.".into());
    }
    let _ = std::fs::remove_file(data_dir.join(KEY_FILE));
    store_key(data_dir, &key).map(|_| ())
}

/// Converts a plaintext database (Wisp 0.6 and earlier) before it is opened.
pub fn encrypt_database(path: &Path, vault: &Vault) -> Result<bool, String> {
    encryption::encrypt_in_place(path, vault.db_key().bytes())
        .map_err(|e| format!("Wisp couldn't encrypt your meetings database ({e}). Nothing was changed."))
}

/// Encrypts recordings made before encryption, one at a time, in the
/// background. The original is removed only once the sealed copy reads back
/// identically and the database points at it.
pub fn seal_old_recordings(app: AppHandle) {
    std::thread::Builder::new()
        .name("wisp-seal-audio".into())
        .spawn(move || {
            let Some(key) = wisp_crypto::installed() else { return };
            let state = app.state::<AppState>();
            let pending = match state.db().and_then(|db| Ok(db.plain_recordings()?)) {
                Ok(p) => p,
                Err(e) => return tracing::error!(error = %e, "could not list recordings to encrypt"),
            };
            let mut done = 0;
            for r in pending {
                let src = PathBuf::from(&r.path);
                if !src.exists() {
                    continue;
                }
                if wisp_crypto::is_sealed(&src).unwrap_or(false) {
                    continue;
                }
                let dst = wisp_crypto::sealed_path(&src);
                if let Err(e) = wisp_crypto::seal_wav_file(&src, &dst, key) {
                    tracing::warn!(recording = %r.id, error = %e, "could not encrypt a recording; leaving it as it is");
                    continue;
                }
                let bytes = std::fs::metadata(&dst).map(|m| m.len() as i64).unwrap_or(0);
                let moved = state.db().and_then(|db| Ok(db.move_recording(&r.id, &r.path, &dst.to_string_lossy(), bytes)?));
                match moved {
                    Ok(true) => {
                        if let Err(e) = std::fs::remove_file(&src) {
                            tracing::warn!(recording = %r.id, error = %e, "encrypted, but the original could not be removed yet");
                        }
                        done += 1;
                    }
                    // Deleted (or changed) while we worked: drop our copy.
                    _ => {
                        let _ = std::fs::remove_file(&dst);
                    }
                }
            }
            if done > 0 {
                tracing::info!(count = done, "encrypted earlier recordings");
                if let Ok(db) = state.db() {
                    let _ = db.log_privacy_event("recordings_encrypted", None, Some(&format!("{done} recordings")));
                }
            }
            remove_stray_plain_files(&state);
        })
        .expect("spawn audio encryption");
}

/// A plaintext `.wav` that the database no longer points at (left when it
/// couldn't be removed, e.g. open elsewhere on Windows) is removed later.
fn remove_stray_plain_files(state: &AppState) {
    let Ok(dir) = std::fs::read_dir(state.recordings_dir()) else { return };
    for e in dir.flatten() {
        let p = e.path();
        if p.extension().and_then(|x| x.to_str()) == Some("wav") && wisp_crypto::sealed_path(&p).exists() {
            let _ = std::fs::remove_file(&p);
        }
    }
}

/// Settings → Privacy: what is encrypted and where the key is kept.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EncryptionStatus {
    pub database: bool,
    pub recordings_sealed: i64,
    pub recordings_plain: i64,
    pub key_store: KeyStore,
}

pub struct VaultInfo {
    pub store: KeyStore,
}

pub fn status(app: &AppHandle) -> crate::error::AppResult<EncryptionStatus> {
    let state = app.state::<AppState>();
    let db_path = state.data_dir.join("wisp.db");
    let database = matches!(encryption::file_state(&db_path), Ok(FileState::Encrypted));
    let (sealed, plain) = state.db()?.recording_encryption_counts()?;
    let key_store = app.try_state::<VaultInfo>().map(|v| v.store).unwrap_or(KeyStore::Keychain);
    Ok(EncryptionStatus { database, recordings_sealed: sealed, recordings_plain: plain, key_store })
}
