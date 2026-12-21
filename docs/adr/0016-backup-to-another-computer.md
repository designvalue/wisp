# ADR 0016: Moving Wisp to another computer with a backup file

Status: accepted (2026-12-21)

## Context

People switch computers, sometimes between macOS, Windows and Linux. Wisp's
data is a SQLCipher database and sealed recordings, both locked with a master
key that lives only in this computer's keychain (ADR 0007). Copying the data
folder by hand doesn't work on its own: the new computer has a different key,
and recovery keys are 64 hex digits that few people keep.

## Decision

Settings → Storage → **Move to a new computer** offers **Export all data** and
**Import data**, implemented in `src-tauri/src/backup.rs`.

- **One file, `.wispbackup`**: a ZIP with `wisp-backup.json` (format, app and
  schema version, date, platform, counts), `wisp.db`, `recordings/…` and,
  if asked, `models/…`. Encrypted data is stored, not compressed.
- **A password, not the recovery key.** The user chooses a password (8+
  characters). The manifest holds the master key locked with it: Argon2id
  (64 MiB, 3 passes) then ChaCha20-Poly1305 (`wisp_crypto::lock_with_password`).
  The database and recordings stay as they are, encrypted with that master
  key, so nothing in the file is readable without the password. Settings from
  the file can't ask for more than 1 GiB or 10 passes.
- **A consistent snapshot**: the database is copied with `sqlcipher_export`
  inside one read transaction while Wisp keeps running, and checked (schema
  version, row counts, integrity) before it goes into the file.
- **Restore re-keys, never mixes keys.** After the password opens the file,
  the database is copied with the new computer's own database key and each
  recording is sealed again with its master key, into `<data>/.import`. The
  old computer's key never enters this keychain; the recovery key stays this
  computer's.
- **Swap at the next start**, like a folder move (ADR 0012): Wisp restarts,
  `location::prepare` moves the current data to `.replaced`, moves the
  restored data in and adds models this computer doesn't have; if a step
  fails the current data is put back. `.replaced` is deleted only after the
  restored database opened. Recording paths are re-pointed by file name,
  which understands both `/` and `\` so backups cross systems.
- **Replace, not merge.** Importing replaces the meetings on this computer;
  the dialog says how many and offers to cancel. Merging two encrypted
  databases with their indexes is out of scope.
- **Untrusted input.** Entry names are checked (no folders, `..`, drive
  letters or hidden names), the manifest is size-limited, a newer schema or
  format is refused with “update Wisp first”, and free space is checked
  before writing.
- **Not included**: secrets kept in the keychain (online AI keys, calendar
  and ChatGPT sign-ins); the data-location pointer. The user signs in again.

## Consequences

- A forgotten backup password can't be recovered; the dialog says so.
- The backup is as strong as its password (Argon2id slows guessing).
- Paths and file names are system-neutral, so a backup from any of the three
  systems restores on the others; only macOS has been tried end to end.
