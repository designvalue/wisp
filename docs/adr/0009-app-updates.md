# ADR 0009: App updates from every green push to main

- Status: accepted
- Date: 2026-12-18
- Context: PRD FR-01.10 (updates, P1) and §12 ("verify models and updates").
  The owner wants every push to `main` to reach installed copies, with a
  daily check and an "Update available" prompt, or automatic installs when
  the user turns them on.

## Decision

- **Source:** GitHub Releases of the public repository
  (`designvalue/wisp`). The app reads
  `releases/latest/download/latest.json`.
- **Versions:** every push to `main` that passes CI is released as
  `MAJOR.MINOR.<commits on main>` (`scripts/set-version.py auto`).
  MAJOR.MINOR come from `package.json` and change by hand. The commit count
  only grows on a linear `main`, so each build is newer than the last.
  Release notes are the `## [Unreleased]` part of `CHANGELOG.md`; the build
  stamps that heading with its version, so the in-app release notes and
  "What's new" show it. The GitHub release and the "Update available" notes
  list only the lines added since the previous `v*` tag (`main` keeps one
  growing Unreleased section), one short line each: the bold title and its
  first sentence, plus download links on GitHub.
- **Pipeline** (`.github/workflows/release.yml`): CI green → draft release →
  installers for macOS, Windows and Linux with signed update files →
  `latest.json` written once by `scripts/updater-manifest.py` → published.
  A failed build deletes its draft. Builds run one at a time, in order.
- **Integrity:** update files are signed with a minisign key
  (`TAURI_SIGNING_PRIVATE_KEY` secret; the owner keeps the file
  `~/.tauri/wisp-updater.key`). The public key is in `tauri.conf.json`; the
  updater refuses anything it can't verify. Losing the private key means
  installed copies can't update again without a manual reinstall.
- **In the app** (`src-tauri/src/updates.rs`, `tauri-plugin-updater`):
  - Checks 90 s after start and then once a day (`updates.checkDaily`, on by
    default). The request is a plain HTTPS GET to github.com: it carries
    Wisp's version and system type, nothing about meetings.
  - Shows "Update available" with the notes, and Install and restart.
  - `updates.autoInstall` (off by default) downloads in the background and
    installs when nothing is recording and the window isn't focused.
  - Never installs or restarts during a recording; refuses Install then.
  - Development builds never check.

## Consequences

- This is the one network request Wisp makes without the user starting it.
  It is on by default because the owner asked for it, and one switch turns
  it off (Settings → About Wisp).
- Unfinished work on `main` reaches users the same day: keep `main` green
  and the Unreleased notes readable.
- Unsigned macOS builds get a new ad-hoc signature with every update, so
  macOS may ask again for keychain access after each one. A Developer ID
  (or at least a stable self-signed certificate) would stop that.
- Only Apple silicon Macs get macOS updates (the release builds on
  `macos-14`).
