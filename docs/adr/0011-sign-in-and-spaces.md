# ADR 0011: Sign in with the system password, and spaces

Status: accepted (December 2026)

## Context

Wisp has no account and keeps everything on the computer. People asked for
two things: a way to stop someone else at the same computer from opening
their meetings, and a way to organise calls and meetings into groups.

## Decision

**Sign-in uses the operating system's own check, not a Wisp password.**
When turned on, Wisp asks once each time it opens, through macOS
LocalAuthentication (`DeviceOwnerAuthentication`: Touch ID, or the Mac login
password). There is nothing to store, forget or reset, and Wisp never sees
the password.

- The lock is enforced in the backend: the IPC handler is wrapped so that,
  while locked, only `lock_status`, `unlock_with_recovery_key`,
  `app_lock_status`, `app_unlock`, `detection_status`, `answer_detection`
  and `recording_status` run. The `wisp-audio://` protocol serves nothing.
- Recording from the shortcut and the menu bar keeps working while locked,
  since capture must never depend on the UI.
- Turning sign-in on or off also needs the password.
- Asked only when Wisp opens (the user's choice), not after sleep or idle.
- Not available on Windows or Linux yet: the switch says so. Windows Hello
  and polkit are tracked in TASKS.
- It is not a second encryption layer: the master key stays in the keychain
  (ADR 0007). Wrapping the key with the password would make a forgotten
  login password lose every meeting, and macOS already ties the keychain to
  the login.

**Spaces are a table, with My Space built in.** `spaces(id, name,
position)` and `meetings.space_id` (NULL = My Space, so existing meetings
need no rewrite). Names are unique ignoring case. Deleting a space moves its
meetings back to My Space; meetings are never deleted with a space.

- The sidebar's space picker filters Meetings, Home and Recent; "All spaces"
  shows everything. The choice is the `spaces.current` setting, which the
  backend also reads so recordings started from the shortcut, tray or
  meeting detection land in the space the user is in.
- Moving is manual (from the meeting's page), as the user chose. No rules
  link calendars or apps to spaces.
- Search, Ask Wisp AI, Actions and MCP still cover every space for now.
