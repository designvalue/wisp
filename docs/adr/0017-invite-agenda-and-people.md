# ADR 0017: The invite's agenda and a meeting's people

- Status: accepted
- Date: 2026-12-22
- Context: The owner asked for each meeting's invite details (organizer,
  people, agenda) in Wisp, and for summaries to use everything Wisp knows about
  who was there. ADR 0010 kept only a join link from an event's description.

## Decision

- **Agenda.** Each source keeps the invite's description as plain text
  (`wisp_calendar::agenda`): HTML reduced to text, the call app's joining block
  cut off (Teams' underscore line and "Microsoft Teams meeting", "Join Zoom
  Meeting", "Join with Google Meet" and the like, so meeting IDs, passcodes and
  dial-in numbers aren't kept), blank runs collapsed, 4,000 characters at most.
  Graph sends the body as text (`Prefer: outlook.body-content-type="text"`);
  EventKit gives the notes; ICS and Google give the description.
- **Organizer.** Attendee JSON may carry `"organizer": true`; older rows don't.
- **Storage (v18).** `calendar_events.agenda`, and `meetings.calendar_agenda`
  copied when a recording or notes start during the event, next to
  `calendar_event` and `calendar_attendees`. Inside the encrypted database.
- **A meeting's people** (`meeting_people`): its speakers who spoke (named or
  "Speaker N", with their line counts), then people the call app showed, then
  the invitees, matched by name or email, one entry each. Shown from the
  meeting page; upcoming events show their invite from Home.
- **Summaries.** On this computer only, Wisp AI gets the agenda and the names
  of people invited or in the call who aren't speakers, inside
  `<background>` (defused like the transcript, 1,800 characters at most). The
  prompt says it is not what was said: it may help spell names said in the
  transcript and order topics, never name a "Speaker N", be cited, or supply a
  topic, decision or task on its own. Evidence checks are unchanged: owners
  must still be a speaker or named in the cited line. Live notes get the same
  background. Cloud AI, the manual handoff prompt and MCP never see it.

## Consequences

- Invite text is untrusted and now stored and shown; it is displayed as plain
  text and never acted on.
- An Outlook "published calendar" link often has no attendees, so the people
  list for those meetings comes from the speakers and the call app only. Mac
  Calendar (an Exchange account added in macOS) includes them.
