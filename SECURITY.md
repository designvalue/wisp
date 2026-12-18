# Security policy

Wisp handles private meeting audio and notes, so we take security reports
seriously.

## Reporting

Please report vulnerabilities privately through GitHub Security Advisories on
this repository rather than in public issues. Include steps to reproduce and
the affected version/OS. We aim to acknowledge within 5 working days.

## Design commitments

- All data stays on the device by default; no telemetry, accounts or hidden
  network calls. Network access happens only when the user starts it: a model
  download from a pinned revision with its size and SHA-256 checked, or (since
  0.8.0) optional cloud AI the user set up. Both are recorded in the privacy log.
  The one exception is the daily update check (ADR 0009): a request to
  github.com carrying only Wisp's version and system type, on by default
  and off with one switch in Settings → About Wisp. Updates are installed
  only after their signature checks against the key built into Wisp.
  Calendars the user connects (ADR 0010) sync every 10 minutes.
- Transcripts, notes and titles are treated as untrusted input to AI
  components (see below).
- Only permissive licenses ship (`scripts/licenses.py --check` in CI).

## Encryption at rest (since 0.7.0)

Design: [docs/adr/0007-encryption-at-rest.md](docs/adr/0007-encryption-at-rest.md).

- **Database:** SQLCipher (AES-256, per-page HMAC), with a key derived from a
  random 256-bit master key. An existing plaintext database is converted on
  first launch and checked before it replaces the original.
- **Recordings:** `.wav.enc` files, sealed in 64 KiB ChaCha20-Poly1305 chunks
  with a per-file key (HKDF from the master key and a random file id). The
  header is authenticated; reordered, changed or removed chunks fail to open.
  Audio is encrypted while it is recorded.
- **Key:** kept in the system keychain (macOS Keychain, Windows Credential
  Manager, Secret Service on Linux). Only on Linux without a usable keychain
  does Wisp keep it in a private file (`data.key`, mode 0600) and say so in
  Settings → Privacy. It reaches the speech engine over stdin, never in
  arguments, the environment or logs.
- **Recovery key:** Settings → Privacy → Show recovery key. If the keychain is
  reset, the "Wisp can't open your meetings" screen accepts it.
- **Not encrypted:** exports (they are ordinary files the user saves), models,
  settings in the database file name/size, and plaintext that existed before
  0.7.0 in backups or file-system snapshots.

## Webview and IPC

- Strict CSP: scripts and styles from the app only; `connect-src` allows IPC.
  No HTML or markdown from content is rendered.
- Each window gets only the commands it needs: the "Record this call?" window
  can read the detection state and answer it, nothing else
  (`src-tauri/permissions/windows.toml`; a test checks every command is
  declared).
- No file-system, shell or opener plugin. Recordings play through the
  `wisp-audio://` protocol: main window only, GET only, by recording id
  (looked up in the database, never a path), byte ranges capped at 1 MiB.
- Exports: Wisp opens the save dialog itself; the page can't name a path.
  "Show in folder" opens only files Wisp exported in this session.
- One copy of Wisp runs at a time (single-instance plugin plus a lock on the
  data folder).

## AI components

- Prompts are assembled so meeting content is tokenized as plain text: no
  spoken or typed words can become a chat-control token. Markers and the
  tags that frame untrusted text are also broken up (`defuse`).
- Output is constrained by a grammar and validated: references must point to
  real transcript lines, missing owners and dates stay empty, and AI action
  items are suggestions until the user confirms them.
- Inference runs in separate processes; a crash never touches the recording.

## Your profile

Name, role, team, email and picture are stored in the encrypted database
(`user.profile`) and never sent anywhere by Wisp. Your name labels your own
lines, so it is part of any transcript you export or approve for a cloud
provider. Role and team are given only to Wisp AI on this computer, as a
hint about emphasis (defused like other user text). Pictures are limited to
PNG, JPEG or WebP data URLs under 400 KB; SVG is refused.

## Sign-in with the system password

- Optional (offered in setup, Settings → Privacy). When on, Wisp asks for
  Touch ID or the Mac login password through macOS LocalAuthentication each
  time it opens. Wisp never sees or stores the password.
- Until then the backend refuses every command except the sign-in screen's
  and the call prompt's, and the audio protocol serves nothing; the check is
  in the IPC handler, not only the UI. Recording from the shortcut and the
  menu bar keeps working (capture never depends on the UI).
- Turning it on or off needs the password too. **Sign out** (profile menu)
  locks the window again without quitting; it is offered only when sign-in is
  on. Sign-ins, sign-outs and changes are written to the privacy log.
- It guards the app window. The data itself is protected by encryption at
  rest; someone with the Mac's login can still unlock both.

## Data location

- The data folder can be moved in Settings → Storage (ADR 0012). The data
  stays encrypted wherever it is; the key stays in the system keychain.
- The folder is picked in a native dialog in the backend; the page never
  sends a path. The choice is a small `data-location.json` in the default
  folder holding only the path.
- Moves happen at the next start, before anything is opened. Copies are
  checked file by file before the old copy is deleted; on failure the data
  stays where it was. A missing folder never makes Wisp start over silently.

## Calendars

- Off until the user connects one; read-only access everywhere (macOS
  Calendar full access is requested by macOS for reading; Google
  `calendar.readonly`; Microsoft `Calendars.Read`).
- The Mac Calendar is read on the device. An ICS link and Google/Microsoft
  sync are network requests the user started by connecting them; they
  repeat every 10 minutes, `https` only, and connect/disconnect is written
  to the privacy log.
- ICS links (they work as passwords) and sign-in tokens are kept only in the
  system keychain. Google/Microsoft sign-in uses PKCE with a loopback
  redirect (`127.0.0.1`, or `localhost` for Microsoft) and a state check. A
  user's own app registration is kept in the keychain too.
- Stored per event (encrypted DB): title, times, location, meeting link,
  attendee names/emails, calendar name. Descriptions are never stored (read
  only to find a meeting link). Disconnecting deletes the source's events.
- Calendar data is never sent to cloud AI or exposed over MCP. Attendee
  names are offered as suggestions when naming speakers, never applied
  automatically. Meeting links open only for `https` links of stored events.

## Optional cloud AI and MCP (since 0.8.0)

- Off until the user turns on external connections and adds a key or signs
  in. Each task defaults to Wisp AI on this computer.
- Before a meeting's text first goes to a provider, the user approves it. Rust
  enforces this at enqueue, in the job runner and in Ask AI. Only text is sent,
  never audio. Redaction of emails, phones and names is optional.
- API keys and ChatGPT tokens are kept only in the system keychain: never in
  the database, logs or URLs. ChatGPT sign-in uses PKCE on `127.0.0.1` and
  checks the ID token signature, issuer, audience, expiry and nonce. Refresh
  is serialized, and sign-out revokes the session.
- Compatible servers must use `https`, except `localhost`.
- Cloud answers, pasted handoff answers and summaries written over MCP all go
  through the same evidence checks as Wisp AI, and remain suggestions.
- The MCP server runs only when an AI app starts `wisp --mcp`. It answers
  nothing until it is enabled, then exposes only shared meetings by default
  and never audio. Writing is a separate switch.

## Known limits (0.8.0)

- `cargo audit` ignores two `quick-xml` advisories (RUSTSEC-2026-0194,
  RUSTSEC-2026-0195). That parser comes only through Typst's bibliography
  support, which Wisp's PDF template never uses, and meeting text reaches
  Typst only as JSON data. The reasons are in `src-tauri/.cargo/audit.toml`,
  and the exception goes once Typst updates. Advisories marking
  dependencies as unmaintained are reported but don't fail CI.

- Builds are **not signed or notarized** yet (macOS Gatekeeper warns; the
  release workflow is ready for a Developer ID). Unsigned builds may ask
  again for keychain access after each update.
- Windows and Linux builds come from CI and have not been tested on real
  machines yet.
- The `sherpa-onnx` build downloads prebuilt native libraries without a
  pinned checksum; pinning them is planned.
- Installed models are checked by size at load (by SHA-256 on download).
- Plain `.wav` files that no meeting points to (left from before 0.7.0) are
  not swept.
- Debug logs are off in release builds; logs never contain transcript or
  notes text.
