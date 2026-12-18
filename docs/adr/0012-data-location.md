# ADR 0012: Choosing where the data is kept

Status: accepted (December 2026)

## Context

Wisp keeps the encrypted database, recordings and models in the app data
folder. Recordings and models get large, and people asked to keep them on
another disk or an external drive. The default must not change.

## Decision

- **A pointer file in the default folder** (`data-location.json`) names the
  data folder when it isn't the default. It has to be readable before the
  database is opened, so it can't be a database setting. It holds only paths.
- **Moves happen at the next start**, in `location::prepare`, before the
  data lock, the keychain or the database are touched: Settings writes
  `moveTo` and restarts. Each item is renamed when on the same disk;
  otherwise copied and checked (sizes, file by file). Any failure undoes the
  move and leaves the data where it was, with the reason shown in Settings.
- **The old copy is deleted only after** the database opened at the new
  place and recordings were pointed at it (`location::finish`).
- **Recordings follow the folder.** Their paths are absolute; at every start
  a path outside the current `recordings/` is replaced with the file of the
  same name there, if it exists. This also covers folders moved by hand.
- **The folder is chosen in a native dialog run by the backend**; the page
  can't name a path. A non-empty folder gets a `Wisp` folder inside it. A
  folder that already has Wisp data is offered as "use this folder" (switch,
  nothing moved). Free space is checked (data plus 1 GB to keep recording).
- **A missing folder never starts over.** If the chosen folder isn't there
  (a drive not connected), Wisp shows the locked screen with "connect it and
  open Wisp again" and an explicit "Use the default location".
- Not while recording. `wisp --mcp` reads the same pointer.
- The encryption key stays in the system keychain, so the data opens from
  any folder on this computer; on another computer it needs the recovery key.

## Consequences

macOS may ask once for access to folders such as Documents or external
volumes. Unsigned builds lose that permission when the app changes, like
calendar access (see TASKS: stable signing identity).
