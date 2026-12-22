# Database

SQLite via `rusqlite` (bundled SQLCipher), file `<app-data>/wisp.db`, WAL
mode, foreign keys on.

**Encrypted (since 0.7.0).** The file is SQLCipher 4 with a raw 256-bit key
derived from the master key in the system keychain (HKDF, purpose
`"wisp database v1"`; see [ADR 0007](adr/0007-encryption-at-rest.md)). The
system `sqlite3` can't open it; use the app, or a test with
`Db::open(path, &key)`. A plaintext database from an older version is
converted on launch (`encryption::encrypt_in_place`: checkpoint, export to a
temporary encrypted copy, compare tables and row counts, rename). Recording
paths end in `.wav.enc` (sealed audio, `wisp-crypto`); older plain `.wav` rows
are sealed in the background and the row updated (`move_recording`). Privacy
events: `database_encrypted`, `recordings_encrypted`, `recovery_key_shown`. Schema: [`src-tauri/crates/wisp-storage/src/schema.sql`](../src-tauri/crates/wisp-storage/src/schema.sql).

## Migrations

Forward-only, tracked in `PRAGMA user_version`
(`crates/wisp-storage/src/migrations.rs`). Append a new SQL string to
`MIGRATIONS`; never edit one that has shipped. Each runs in a transaction.

## Entities (schema v16)

| Table | Purpose |
|---|---|
| `meetings` | Title, status, `source` (`manual`, `auto` = started by meeting detection, or `import`), timing, favorite/archived/folder, `translation_language` (v5), `space_id` (v11, NULL = My Space) |
| `spaces` | Groups of meetings (v11): `name` (unique, ignoring case, up to 60 chars), `position`. `my-space` is built in and can't be deleted; deleting another space sets its meetings' `space_id` to NULL |
| `recordings` | Audio file per channel; `retained = 0` once audio is deleted |
| `speakers` | Per meeting and channel: `label` "Speaker N" (first appearance), user `display_name`, `channel`, `position` (v2), `voice` (voiceprint, little-endian f32s) and `recognized` (name set from a remembered voice) (v12) |
| `voices` | Voices the user named, to recognise them in later meetings (ADR 0014): `name` (unique, case-insensitive), `embedding`, `samples` (times named), timestamps (v12) |
| `transcript_segments` | Timestamped speech per channel with language, confidence, `overlap`, model revision (`live:<model>` for live drafts), `edited` (v2, user corrections) and `translated_text` (machine translation into `meetings.translation_language`; cleared when the line is edited). Replaced atomically with speakers on re-transcription |
| `notes` | One Markdown body per meeting, user-authored |
| `summaries` | `MeetingIntel` schema 1.0 JSON payload + provider, model id, prompt version; every one is kept as the meeting's summary history (newest is current; restoring copies an older one to the top, with `restored_from`). The user can edit it as a document: `payload.document` (Markdown) plus `"edited": true`; no automatic summary replaces it, and search (v14 `search_summary_au` trigger) and exports use the document |
| `decisions` | `status` confirmed (agreed) / suggested (proposed), `origin` ai/user, evidence segment ids |
| `action_items` | Manual (`origin = user`, confirmed) or AI suggestions (`origin = ai`, `confirmed = 0` until the user confirms); evidence segment ids |
| `tags`, `meeting_tags` | Organization |
| `processing_jobs` | Persistent background queue (`transcribe`, `summarize`, `translate`, `memory`, `index`); one queued/running job per meeting and kind; `running` jobs are re-queued at startup; `replace_edits` (v3); `options` JSON (v4) |
| `intel_translations` | Translated summary, topic, blocker, question, follow-up, decision and action texts (v6), keyed (`summary`, `topic.<i>.title`, `decision.<id>`, `action.<id>`…) with the exact `source_text` they came from: a row applies only while that text is unchanged |
| `search_fts` | FTS5 keyword index (v7, `trigram` tokenizer: any 3+ character substring, every script) over titles, transcript lines + translations, notes, summaries, decisions, actions (title + owner) and translated summary texts. Kept by triggers; rowid = source rowid × 8 + kind |
| `search_passages` | What search by meaning and Ask AI see (v8): transcript windows (~700 chars / 75 s, one line overlap, speaker names, translations), latest summary, decisions, actions (owner/due/status, “not confirmed”), notes paragraphs |
| `search_vec` | sqlite-vec `vec0` table (v8): one 512-dim cosine vector per passage (rowid = passage id); a trigger deletes it with its passage |
| `search_index_state` | Per meeting: search model id, passage signature (FNV-1a), passage count, time (v8). A different model or signature means index again |
| `memory_entries` | Persistent memory (v9): `kind` person / project / topic / term / preference, `subject`, `detail`, `status` suggested → active / disabled / dismissed, `origin` ai / user, `invalidated` (a source meeting was deleted; cleared when the user edits) |
| `memory_sources` | Which meetings (and lines) an entry came from (v9). Deleting a meeting deletes its rows; a trigger flags the entry and deletes AI entries the user never kept (suggested/dismissed) once no source is left |
| `calendar_events` | Upcoming events from connected calendars (v10), replaced per source on each sync: `source_id`, `uid` (one per occurrence), title, `starts_at`/`ends_at` (RFC 3339 UTC), `all_day`, location, `join_url`, `attendees` JSON `[{name, email, organizer?}]`, calendar name, `agenda` (v18: the description as plain text without the joining block, ADR 0017) |
| `settings` | Key → JSON value |
| `privacy_events` | Local audit log: recording started/stopped/recovered, `recording_started_by_detection`, deletions, `summarized_locally`, `translated_locally`, `asked_locally` (scope and passage count, never the question), `memory_suggested_locally`, `memory_cleared`, `brief_prepared_locally`, `exported` (what was exported, never the content) |

Not yet created (planned with their features): `people`, `projects`,
`chat_sessions`, `chat_messages`, `models`, `providers`, `workflows`. Ask AI
conversations and preparation briefs are not stored.

v2 (`migration_002.sql`) adds `speakers.channel`, `speakers.position` and
`transcript_segments.edited`; v1 databases upgrade in place (tested). v3 (`migration_003.sql`) adds
`processing_jobs.replace_edits`: set only when the user confirmed replacing
their corrections; without it a run that finds new corrections at save time
keeps them and fails with a plain message. v4 (`migration_004.sql`) adds
`processing_jobs.options` (per-job choices such as the summary template,
language and run-now) and indexes on `summaries` and `decisions` by meeting.
v5 (`migration_005.sql`) adds `meetings.translation_language`; re-transcribing
clears it with the lines, and translating into another language replaces the
old translation. v6 (`migration_006.sql`) adds `intel_translations`. v7
(`migration_007.sql`) adds `search_fts` and its triggers and indexes existing
meetings. v8 (`migration_008.sql`) adds `search_passages`, `search_vec` and
`search_index_state`; sqlite-vec is compiled in and registered before any
connection opens (`semantic::register_vec`). v9 (`migration_009.sql`) adds
`memory_entries` and `memory_sources` with the invalidation trigger. v10 (`migration_010.sql`) adds
`calendar_events`, and `meetings.calendar_event` / `meetings.calendar_attendees` (the event a recording
started during and its attendees, used only as speaker-name suggestions). v18 (`migration_018.sql`) adds
`calendar_events.agenda` and `meetings.calendar_agenda` (ADR 0017). Deleting a meeting removes its
keyword rows, passages and vectors; deleting Wisp Search clears all vectors. v12 (`migration_012.sql`)
adds `speakers.voice`, `speakers.recognized` and `voices`. A recognised name doesn't count as the user's change
when deciding whether re-transcribing would lose edits; typing a name clears `recognized`. v13
(`migration_013.sql`) adds `meetings.audio_choice` ('keep' / 'delete', NULL until the user answers the
"keep the recording?" question shown once a transcript is ready). v15 (`migration_015.sql`) adds
`speakers.name_source` ('voice' or 'call' when Wisp set the name), `call_people` (who the call app showed in
the call, not you) and `call_talking` (when it showed each of them talking, in recording time). After
transcription these name the call's unnamed speakers only where one name covers most of a speaker's lines
(`wisp_storage::callnames::assign`), or the only other person when the call has one voice. Deleting a meeting
removes them.
v16 (`migration_016.sql`) makes Wisp AI's action items to-dos at once (ADR 0015): waiting items become
`confirmed = 1`, and `removed_actions` keeps the titles of AI to-dos the user removed, per meeting, so making
the summary again doesn't add them back.

## Rules

- Re-transcribing a meeting whose lines were edited or speakers named needs
  explicit confirmation (`transcribe_meeting(replaceEdits: true)`).
- Meetings own everything derived from them (`ON DELETE CASCADE`). Deleting a
  meeting returns its audio paths so the caller removes the files too.
- Action items with no meeting are manual, standalone actions.
- Status values are checked in SQL and in Rust.
- Owner and due date are `NULL` unless explicitly known. AI due dates are kept
  as said ("Thursday") until the user picks a date.
- `save_intelligence` replaces AI decisions and unconfirmed AI actions in one
  transaction; confirmed and manual actions and notes are never touched, and
  suggestions similar to an existing action are skipped.
- The global Actions list shows confirmed actions only.

## Settings keys

| Key | Value |
|---|---|
| `audio.inputDeviceId` | CPAL device id string, or `null` for system default |
| `audio.retentionDays` | `7`, `30`, `90`, or `null` (forever) |
| `audio.captureSystem` | record call audio (default `true`) |
| `audio.keepAfterTranscript` | keep audio once transcribed (default `true`) |
| `transcription.modelId` | chosen speech model id |
| `transcription.language` | language hint or `"auto"` |
| `transcription.auto` | transcribe on stop (default `true`) |
| `transcription.live` | live drafts while recording (default: ≥ 15 GiB RAM) |
| `transcription.speakers` | label speakers when the add-on is installed (default `true`) |
| `speakers.recognizeVoices` | remember the voices the user names and recognise them in later meetings (default `true`, ADR 0014) |
| `ai.modelId` | chosen Wisp AI model id |
| `ai.auto` | summarize after each transcript (default `true`) |
| `ai.liveNotes` | live notes from the live transcript while recording (default: on with 16 GB+ memory); kept in memory only |
| `ai.profile` | `efficient`, `balanced` (default) or `maximum` |
| `ai.waitForPower` | wait for power on battery (default `true` except `maximum`) |
| `ai.gpu` | use the GPU when available (default `true`) |
| `ai.threads` | `0` = automatic from the profile |
| `ai.language` | summary language name or `"auto"` |
| `ai.template` | default meeting type (`general`, `standup`, …) |
| `detection.policy` | `ask` (default), `approved`, `all` or `manual` |
| `detection.allow` | app keys recorded without asking (policy `approved`) |
| `detection.block` | app keys never offered |
| `detection.endAfterSecs` | quiet time before a detected recording stops (default `60`, 10–1800) |
| `notifications.enabled` | background notifications (default `true`) |
| `app.onboarded` | first-run setup finished |
| `updates.checkDaily` | daily update check (default `true`) |
| `updates.autoInstall` | install updates without asking, at a quiet moment (default `false`) |
| `updates.lastCheck` | RFC 3339 time of the last update check |
| `calendar.sources` | connected calendars: `[{id, kind (macos/ics/google/microsoft), name, enabled, lastSync, error, events}]`; their links and tokens are in the keychain (`calendar:<id>`) |
| `user.profile` | your profile: `{name, role, team, email, avatar, asked}`; avatar is a ≤400 KB PNG/JPEG/WebP data URL (resized to 256 px) |
| `app.lastSeenVersion` | for the “What’s new” dialog |

Settings keys added with v11: `spaces.current` (the space picked in the
sidebar, `"all"` or a space id; new recordings go into it) and
`security.requireLogin` (ask for the system password when Wisp opens,
ADR 0011).

The data folder (database, `recordings/`, `models/`) is the app data folder
unless the user picked another in Settings → Storage; `data-location.json`
in the default folder then names it (ADR 0012). Recording paths are
absolute; at each start any that point outside the current `recordings/`
are pointed at the file of the same name there, if it exists.
