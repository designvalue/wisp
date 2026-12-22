# ADR 0010: Read-only calendars

- Status: accepted (descriptions: superseded by ADR 0017)
- Date: 2026-12-18
- Context: PRD FR-18.01 (calendar context for preparation) and FR-04.09
  (calendar as a detection signal). The owner asked to connect Google and
  Microsoft calendars to see upcoming meetings, plus the Mac Calendar and
  calendar links, and to use events for Home, recording titles, detection
  and speaker names.

## Decision

- **Sources**, all read-only and off until the user connects one:
  - **Mac Calendar** through EventKit (`objc2-event-kit`). It already holds
    any Google, Exchange/Microsoft 365, iCloud or CalDAV account the user
    added to macOS, needs no app registration and makes no request from Wisp.
    The recommended option.
  - **Calendar link (ICS)**: our own RFC 5545 reader (unfolding, quoted
    parameters, VALARM skipped), `rrule` for repeats with EXDATE/RDATE,
    RECURRENCE-ID overrides and cancellations, `chrono-tz` for IANA zones plus
    a table of Windows zone names (Outlook), and the standard offset of a
    VTIMEZONE as a last resort. `https`/`webcal` only, 20 MB limit.
  - **Google / Microsoft sign-in**: OAuth 2.0 authorization code with PKCE and
    a loopback redirect on `127.0.0.1` (RFC 8252), like ChatGPT sign-in.
    Scopes `calendar.readonly` and `offline_access User.Read Calendars.Read`.
    Google `events.list` with `singleEvents`; Graph `/me/calendarView` with
    UTC times and paging limited to Graph's own links.
- **Redirects:** the loopback root, `http://127.0.0.1:<port>` for Google
  (desktop clients accept any loopback port) and `http://localhost:<port>`
  for Microsoft, which ignores the port only for `localhost` and matches the
  path exactly; one registered `http://localhost` covers every port. Wisp
  also listens on `::1` for that case.
- **App registrations** are build-time values (`WISP_GOOGLE_CLIENT_ID`,
  `WISP_GOOGLE_CLIENT_SECRET`, `WISP_MICROSOFT_CLIENT_ID`, from release
  secrets; also read from the environment for development). A Google
  "desktop" client secret ships in every copy and isn't secret (Google's own
  guidance). Without them, the buttons still show and ask once for the user's
  own registration (client ID, plus Google's client secret), kept in the
  keychain (`calendar-app:<kind>`); `docs/CALENDAR-SETUP.md` walks through
  creating one.
- **Storage:** `calendar_events` (v10) is replaced per source on each sync of
  12 hours back to 14 days ahead, every 10 minutes. Descriptions are read only
  to find a meeting link and never stored. Links and tokens live in the
  system keychain (`calendar:<id>`); the source list in `calendar.sources`.
- **Use:**
  - Home lists today's and tomorrow's events with Join (opens the stored
    `https` link by event id), Prepare and Record.
  - A recording started without a title, or with the event's title, during
    an event (or up to 10 minutes before) is named after it, and the meeting
    keeps that event's attendees (`meetings.calendar_attendees`). When events
    overlap, the one that started closest to now wins; all-day events never
    name recordings.
  - The detection prompt shows the event's title.
  - Speaker naming offers invited names (excluding the user by profile email
    or name) as suggestions. Nothing is named without the user.
- Calendar data never goes to cloud AI or MCP.

## Consequences

- New dependencies (all MIT/Apache): `rrule`, `chrono-tz`, `objc2-event-kit`,
  `block2`, `regex` (already present). `chrono-tz` is flagged unmaintained by
  RustSec (informational; no vulnerability).
- The app asks macOS for calendar access only when the user clicks "Use Mac
  Calendar"; `Info.plist` explains it and the signed build has the calendars
  entitlement.
- Google requires app verification for `calendar.readonly` before more than
  100 users can sign in; Microsoft work accounts may need admin consent.
  Until those are done, the Mac Calendar and links are the paths.
- Windows and Linux have no system calendar source yet.
