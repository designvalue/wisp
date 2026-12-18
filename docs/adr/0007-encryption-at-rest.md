# ADR 0007: Encryption at rest

- Status: accepted (v0.7.0, M6 "Alpha")
- Date: 2026-12-18

## Context

PRD §12: "Encrypt sensitive local data; store keys in OS vault." §13 lists
SQLCipher for storage. Until 0.6 the database (`wisp.db`) and the recordings
(`recordings/*.wav`) were plaintext, protected only by the user's account and
disk encryption (FileVault, BitLocker, LUKS) if turned on. Existing users'
data has to be converted without loss, recording must keep its crash safety
(capture never depends on anything else), and transcription, live
transcription, export and playback all read the audio.

## Decisions

### One master key in the system keychain; derived keys for everything else

A random 256-bit master key is stored with the `keyring` crate: macOS
Keychain, Windows Credential Manager, Secret Service on Linux (service
`org.wisp.desktop`, account `data-key`). Purpose keys are derived with
HKDF-SHA256 (`wisp database v1`; `wisp sealed audio v1` salted with each
file's random id), so no key encrypts two kinds of thing.

A key is generated **only** when nothing encrypted exists yet. If the key
can't be read (keychain locked, access denied, item missing) while an
encrypted database or recording exists, Wisp shows a locked screen and
touches nothing: a fresh key would orphan the user's data. Only on Linux, when
no usable keychain exists (no Secret Service), does the key go to
`<app-data>/data.key` (mode 0600), and Settings → Privacy says so. On macOS
and Windows a keychain refusal is an error, never a silent plaintext file.

**Recovery key.** Settings → Privacy shows the master key as 8 groups of 8 hex
digits, on request (logged as `recovery_key_shown`). The locked screen accepts
it, checks that it opens the database (or a sealed recording), stores it in
the keychain again and restarts. Without it, a reset keychain means the data
is gone; that is the point of encrypting it.

**One instance.** The single-instance plugin plus an exclusive lock on
`<app-data>/.lock` keep two processes from generating different keys on the
first launch, or recovering each other's live recording.

### Database: SQLCipher with a raw key

`rusqlite` is built with `bundled-sqlcipher` (CommonCrypto on Apple,
vendored OpenSSL elsewhere). `Db::open(path, key)` sets `PRAGMA key` to the
raw derived key (no PBKDF2: the key is already random) and refuses to run if
`PRAGMA cipher_version` is missing, so a build that silently lost SQLCipher
can't write plaintext. FTS5 and sqlite-vec keep working (sqlite-vec is
compiled with `SQLITE_CORE` against the same library).

Conversion of an old plaintext database (`encryption::encrypt_in_place`):
checkpoint the WAL, `sqlcipher_export` into `wisp.db.encrypting`, set the
schema version, then verify the copy (opens with the key, `quick_check`, the
same row count in every table, header not plaintext) before renaming it over
the original. The empty WAL of the plaintext file is removed first so it can
never be replayed into the new file. Any failure leaves the plaintext
database as it was. Tested on a copy of a real 0.6 database (meetings,
keyword hits and vectors identical).

### Recordings: a sealed chunk format

`wisp-crypto` writes `<meeting>-<channel>.wav.enc`: a 64-byte plaintext
header (magic `WISPSEAL`, version, PCM format, chunk size, random file id)
and ChaCha20-Poly1305 chunks of `u32 length | ciphertext | tag`. The nonce
is the chunk index and the header is the associated data of every chunk,
so chunks can't be altered, reordered, or moved between files, and a wrong
key fails at open. Files are only ever created, never appended to after
closing, so a (key, nonce) pair is never reused.

Crash safety is kept: the recorder seals and flushes whatever it has every
second (as the WAV header was flushed before), and a reader stops at a chunk
that was only partly written. Removing whole chunks from the end is
indistinguishable from a crash and is not detected; everything else is.

Readers get a virtual WAV (`wisp_crypto::open_wav`), so whisper, diarization,
export and crash recovery read sealed and plain files the same way. The
speech engine child receives the master key over its private stdin pipe
(`Unlock`), never via arguments or environment. Playback goes through a
custom `wisp-audio://<recording id>` protocol that decrypts the requested
byte range; the page names a recording id, never a path, and the old
`asset:` protocol (which let the page read the recordings folder) is gone.

Recordings from before 0.7 are sealed in the background after start-up
(`vault::seal_old_recordings`): seal to a temporary file, read it back and
compare SHA-256 of the PCM, rename, point the database at it, then delete the
plaintext. A recording deleted meanwhile has its new copy removed.

## Consequences

- An attacker with the files but not the user's keychain can't read
  meetings, transcripts, notes, memory, search indexes or audio.
- Malware running as the user can still ask the keychain (it may prompt);
  encryption at rest isn't a defense against a compromised account.
- Exports are ordinary files by design (PRD §26); Settings says so.
- Unsigned builds: macOS ties keychain access to the app's signature, so a
  rebuilt or updated unsigned app asks once for keychain access ("Always
  Allow"). Developer ID signing makes this stable across updates.
- The system `sqlite3` tool can no longer open `wisp.db`; debugging needs a
  SQLCipher shell and the key.
- Deleting a file securely isn't possible on SSDs; plaintext from before 0.7
  may survive in free space until overwritten (FileVault covers this).
