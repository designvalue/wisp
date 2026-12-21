//! Encryption at rest for the database (PRD §12). Wisp uses SQLCipher with a
//! raw 256-bit key that the app derives from the master key in the system
//! keychain. A database made by an older Wisp (plaintext) is converted once,
//! in place, by [`encrypt_in_place`].

use std::io::Read;
use std::path::{Path, PathBuf};

use rusqlite::{Connection, ErrorCode};

use crate::{Result, StorageError};

const PLAIN_HEADER: &[u8; 16] = b"SQLite format 3\0";

/// What is on disk at a database path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileState {
    /// No file, or an empty one: a new database will be created.
    Missing,
    /// A plaintext SQLite database (made before encryption).
    Plain,
    /// Anything else: an encrypted database (or not a database at all).
    Encrypted,
}

pub fn file_state(path: &Path) -> Result<FileState> {
    let mut f = match std::fs::File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(FileState::Missing),
        Err(e) => return Err(e.into()),
    };
    let mut head = [0u8; 16];
    let mut n = 0;
    while n < head.len() {
        match f.read(&mut head[n..])? {
            0 => break,
            k => n += k,
        }
    }
    Ok(match n {
        0 => FileState::Missing,
        16 if &head == PLAIN_HEADER => FileState::Plain,
        _ => FileState::Encrypted,
    })
}

fn hex(key: &[u8; 32]) -> String {
    key.iter().map(|b| format!("{b:02x}")).collect()
}

fn is_wrong_key(e: &rusqlite::Error) -> bool {
    matches!(e, rusqlite::Error::SqliteFailure(f, _) if f.code == ErrorCode::NotADatabase)
}

/// Opens `path` with `key` and checks that the key works.
pub(crate) fn open_keyed(path: &Path, key: &[u8; 32]) -> Result<Connection> {
    let conn = Connection::open(path)?;
    // Must be the first statement on the connection. Hex only, so safe to
    // put in the SQL text.
    conn.execute_batch(&format!("PRAGMA key = \"x'{}'\";", hex(key)))?;
    // Make sure this build really is SQLCipher; plain SQLite ignores
    // `PRAGMA key` and would silently write plaintext.
    let cipher: Option<String> = conn.query_row("PRAGMA cipher_version", [], |r| r.get(0)).ok();
    if cipher.is_none() {
        return Err(StorageError::Invalid("this build of Wisp has no database encryption".into()));
    }
    match conn.query_row("SELECT count(*) FROM sqlite_master", [], |r| r.get::<_, i64>(0)) {
        Ok(_) => Ok(conn),
        Err(e) if is_wrong_key(&e) => Err(StorageError::WrongKey),
        Err(e) => Err(e.into()),
    }
}

/// Whether `key` opens the encrypted database at `path` (nothing is changed).
pub fn check_key(path: &Path, key: &[u8; 32]) -> bool {
    open_keyed(path, key).is_ok()
}

fn sibling(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.file_name().map(|n| n.to_os_string()).unwrap_or_default();
    name.push(suffix);
    path.with_file_name(name)
}

fn remove_db_files(path: &Path) -> Result<()> {
    for p in [path.to_path_buf(), sibling(path, "-wal"), sibling(path, "-shm"), sibling(path, "-journal")] {
        match std::fs::remove_file(&p) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}

/// Row counts of every stored table (virtual tables are counted through
/// their shadow tables), to check a copy.
fn table_counts(conn: &Connection) -> Result<Vec<(String, i64)>> {
    let mut stmt = conn.prepare(
        "SELECT name FROM sqlite_master WHERE type = 'table' AND rootpage > 0 AND name NOT LIKE 'sqlite_%' ORDER BY name",
    )?;
    let names: Vec<String> = stmt.query_map([], |r| r.get(0))?.collect::<std::result::Result<_, _>>()?;
    let mut out = Vec::with_capacity(names.len());
    for n in names {
        let c: i64 = conn.query_row(&format!("SELECT count(*) FROM \"{}\"", n.replace('"', "\"\"")), [], |r| r.get(0))?;
        out.push((n, c));
    }
    Ok(out)
}

/// Converts a plaintext database at `path` into an encrypted one, in place.
/// The encrypted copy is written beside it, checked (schema version, every
/// table's row count, integrity), and only then replaces the original. If
/// anything fails the plaintext database is left as it was. Does nothing
/// unless the file is plaintext.
pub fn encrypt_in_place(path: &Path, key: &[u8; 32]) -> Result<bool> {
    if file_state(path)? != FileState::Plain {
        return Ok(false);
    }
    crate::semantic::register_vec();
    let tmp = sibling(path, ".encrypting");
    remove_db_files(&tmp)?;

    let result = (|| -> Result<()> {
        let (version, counts) = {
            let conn = Connection::open(path)?;
            // Everything must be in the main file before it is copied.
            let busy: i64 = conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |r| r.get(0))?;
            if busy != 0 {
                return Err(StorageError::Invalid("the database is in use".into()));
            }
            let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
            let counts = table_counts(&conn)?;
            conn.execute(
                "ATTACH DATABASE ?1 AS enc KEY ?2",
                [tmp.to_string_lossy().into_owned(), format!("x'{}'", hex(key))],
            )?;
            conn.query_row("SELECT sqlcipher_export('enc')", [], |_| Ok(()))?;
            conn.execute_batch(&format!("PRAGMA enc.user_version = {version}; DETACH DATABASE enc;"))?;
            conn.close().map_err(|(_, e)| e)?;
            (version, counts)
        };

        let enc = open_keyed(&tmp, key)?;
        let v: i64 = enc.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        let check: String = enc.query_row("PRAGMA quick_check", [], |r| r.get(0))?;
        if v != version || check != "ok" || table_counts(&enc)? != counts {
            return Err(StorageError::Invalid("the encrypted copy didn't match the database".into()));
        }
        enc.close().map_err(|(_, e)| e)?;
        if file_state(&tmp)? != FileState::Encrypted {
            return Err(StorageError::Invalid("the copy was not encrypted".into()));
        }

        // The plaintext database's WAL is empty after the checkpoint; remove
        // it so it can never be applied to the new file.
        for s in ["-wal", "-shm"] {
            let p = sibling(path, s);
            if p.exists() {
                std::fs::remove_file(p)?;
            }
        }
        std::fs::rename(&tmp, path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = remove_db_files(&tmp);
    }
    result.map(|()| true)
}

/// What a copied database holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CopyInfo {
    pub schema_version: i64,
    pub meetings: i64,
}

/// Copies the encrypted database at `src` (opened with `src_key`) into a new
/// file `dst` encrypted with `dst_key`. The copy is one consistent snapshot,
/// even while Wisp is writing to `src`, and it is checked (schema version,
/// every table's row count, integrity) before this returns. Used for backups
/// and to restore a backup with this computer's key. A failed copy is removed.
pub fn copy_database(src: &Path, src_key: &[u8; 32], dst: &Path, dst_key: &[u8; 32]) -> Result<CopyInfo> {
    crate::semantic::register_vec();
    remove_db_files(dst)?;
    let result = (|| -> Result<CopyInfo> {
        let (version, counts) = {
            let conn = open_keyed(src, src_key)?;
            conn.execute(
                "ATTACH DATABASE ?1 AS bak KEY ?2",
                [dst.to_string_lossy().into_owned(), format!("x'{}'", hex(dst_key))],
            )?;
            // One read transaction: the counts and the copy see the same data.
            conn.execute_batch("BEGIN")?;
            let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
            let counts = table_counts(&conn)?;
            conn.query_row("SELECT sqlcipher_export('bak')", [], |_| Ok(()))?;
            conn.execute_batch(&format!("PRAGMA bak.user_version = {version}; COMMIT; DETACH DATABASE bak;"))?;
            conn.close().map_err(|(_, e)| e)?;
            (version, counts)
        };
        let copy = open_keyed(dst, dst_key)?;
        let v: i64 = copy.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        let check: String = copy.query_row("PRAGMA quick_check", [], |r| r.get(0))?;
        if v != version || check != "ok" || table_counts(&copy)? != counts {
            return Err(StorageError::Invalid("the copy didn't match the database".into()));
        }
        copy.close().map_err(|(_, e)| e)?;
        let meetings = counts.iter().find(|(n, _)| n == "meetings").map(|(_, c)| *c).unwrap_or(0);
        Ok(CopyInfo { schema_version: version, meetings })
    })();
    if result.is_err() {
        let _ = remove_db_files(dst);
    }
    result
}
