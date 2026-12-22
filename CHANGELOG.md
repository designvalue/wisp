# Changelog

All notable changes to Wisp are recorded here and shown inside the app
(**Settings → About Wisp → Release notes**, and a “What’s new” note after an
update). Format: [Keep a Changelog](https://keepachangelog.com/en/1.1.0/);
versions follow [Semantic Versioning](https://semver.org/).

Write entries for people using Wisp, not for developers. Add changes under
**Unreleased** as you make them; on release, rename it to the new version and
date (the version must match `package.json`, `src-tauri/tauri.conf.json` and
`src-tauri/Cargo.toml` — a test checks this).

## [Unreleased]

### Added
- **Summary versions.** Every summary a meeting has had is now kept, including your edited ones. Open “…” → Summary versions on the Summary tab to read any of them, and Restore one to make it the summary again, with its decisions. The summary it replaces stays in the list, and your to-dos and notes are never changed.
- **See who’s in a meeting, and its agenda.** Click a meeting under Coming up on Home to see who’s invited, who organised it and the agenda from the invite, with Join and Record. A recorded meeting shows “N people” under its title: the speakers and how much each said, who Teams or Zoom showed in the call, and who was invited. Wisp AI on your computer also reads the agenda and names, so summaries spell names right and follow the agenda; online AI never gets them.
- **A floating recording widget.** Minimise or close Wisp while it records and a small dark pill stays on screen, above your other apps, with the Wisp mark and green bars that move with the sound. Click it to open Wisp, or drag it anywhere. Turn it off in Settings → Recording → While recording.
- **Move Wisp to a new computer** (Settings → Storage). **Export all data** saves your meetings, recordings, notes, memory and settings in one file protected by a password you choose, with the AI models too if you like. On the new Mac, Windows or Linux computer, **Import data** opens that file with the password and Wisp restarts with your meetings. Importing replaces the meetings already there, and Wisp says so first. Sign-ins to calendars and online AI aren't in the file; sign in again on the new computer.
- **Notes and Upload** sit next to Record on Home and Meetings. Notes opens a meeting for your own notes without recording anything; Upload brings in a transcript from Zoom, Teams, Meet or another app (it was “Import transcript” on Meetings).
- **Speaker names from the call app** (Settings → Transcripts, on by default). While recording, Wisp notes who Teams, Zoom or another call app shows in the call and who it shows talking, then names the matching speakers, marked “From the call”. A name is only used when it clearly lines up with that speaker's voice; otherwise it stays “Speaker N”. People from the call and from the calendar invite are offered when you type a name. It needs the Accessibility permission on Mac; Wisp reads only names, never messages.
- **Mute my side.** While recording, the microphone button in the recording bar mutes your side: it's recorded as silence and the call keeps recording, so nothing you say while muted is stored or transcribed.
- **Mute with the call app** (Settings → Recording, on by default). While you're muted in Teams, Zoom, Webex, Slack or another call app, Wisp records your side as silence too, so side conversations with people in the room stay private. It needs the Accessibility permission on Mac, and reads only the app's mute button.
- **Remove background noise** (Settings → Recording, on by default). When a recording stops, steady sounds like fans, air conditioning and traffic are lowered in your track. People talking nearby are voices, so they may still be heard.
- **Live notes during a meeting.** While you record, Wisp AI reads the live transcript every few minutes and keeps short notes on the meeting's Summary tab: what's being discussed, decisions and action items so far, and open questions, each linked to what was said. They're written on this computer and replaced by the full summary after the meeting. Turn it on or off in Settings → AI notes → “Take notes during the meeting”.
- **Edit the summary like a document.** Click anywhere in a summary and type: headings, lists, checklists, quotes. It saves as you type, and your version is kept, searched and exported. **Show the original** brings back the AI version with its links to what was said. A new transcript no longer replaces an edited summary, and Redo asks first.
- **Better notes.** The Notes tab is now a block editor: type / or press + for headings, lists, checklists, quotes and dividers, and select text for bold, italic, links and highlight. Notes are still saved as plain Markdown.
- **Import a transcript from another app.** On Meetings, choose **Import transcript**, then paste the text or choose a .txt, .vtt or .srt file from Zoom, Teams, Google Meet, Otter or anywhere else. Wisp makes a meeting from it and writes the summary and to-do list. Names in the text, like “Priya:”, become the speakers.
- **Keep or delete a recording right away.** When a meeting's transcript is ready, the meeting asks whether to keep its recording. Delete it there and the transcript, summary and notes stay.
- **Wisp recognises people you’ve named.** Name a speaker once in a transcript and Wisp remembers their voice, on this computer only, and names them in later meetings. Recognised names are marked so you can correct them. See or forget remembered voices, or turn this off, in Settings → Privacy → Voices.

- **Your profile.** Add your name, role, team, email and a picture during setup, in Settings → Profile, or from your name at the bottom of the sidebar. It stays on this computer, encrypted with your meetings.
- Your name replaces “You” on your own lines in transcripts and exports, and Wisp AI can now name you as the owner of the action items you took on.
- Wisp AI on this computer uses your role and team to put what matters to you first. They are never sent to a cloud provider.
- Exports say who recorded the meeting when your profile has a name.
- Home asks once if you'd like to add your name.
- **Updates.** Wisp checks for a new version once a day and shows “Update available” with what's new and an Install button. Turn on “Install updates automatically” in Settings → About Wisp to have it install by itself when you aren't recording or using the window. Updates are verified before they're installed, and Wisp never restarts during a recording.
- **Calendars.** Connect your calendar in Settings → Calendars: the Mac Calendar app (which already includes any Google, Microsoft 365 or iCloud accounts you added to your Mac), a private calendar link (ICS), or, in builds set up for it, Sign in with Google or Microsoft. Read only, and off until you connect one.
- **Connect Google Calendar** and **Connect Outlook / Microsoft 365** sign in directly in your browser, with read-only access. If your copy of Wisp doesn't include the sign-in apps yet, it walks you through adding your own (docs/CALENDAR-SETUP.md).
- Home shows today's and tomorrow's meetings, with Join, Prepare and Record.
- **Sign in with your Mac password.** Wisp can ask for Touch ID or your Mac password each time it opens, so someone else using your computer can't read your meetings. There's no separate Wisp password to remember. Setup offers it, and you can turn it on or off in Settings → Privacy (both need your password). Recording still works from the menu bar and the shortcut while Wisp is locked.
- **Spaces.** Organise calls and meetings into spaces such as “Client A” or “Personal”. Everything starts in My Space. Pick a space at the top of the sidebar to see only its meetings; new recordings go into the space you're in. Create, rename and delete spaces from the same menu, and move a meeting from its page. Deleting a space never deletes meetings; they go back to My Space.
- **Choose where your data is kept.** Settings → Storage shows where Wisp keeps your meetings, recordings and models, and how much space they use. Click **Change location…** to move them to another folder, disk or external drive; **Move back to the default location** returns them. Wisp restarts to move everything, checks every copied file before removing the old one, and keeps your data where it was if anything goes wrong. Picking a folder that already has Wisp data opens those meetings instead. If the folder is on a drive that isn't connected, Wisp tells you rather than starting empty.
- Recordings started during a calendar event are named after it, and the "Record this call?" prompt says which meeting it is.
- When naming speakers, Wisp suggests the people invited to the meeting. It never names anyone on its own.

### Changed
- **Memory is now “What Wisp knows”.** A simpler page: people, companies, projects and words as tidy cards with filters, new suggestions in one box to Keep or mark “Not right”, and “Teach Wisp” to add your own. Pause, Forget and “Forget everything” replace the old wording.
- **Organisations in Memory.** Memory has a new kind for companies, banks, clients and partners, so a name like “SIB” is remembered as an organisation instead of a person or a term. Wisp AI uses it from now on, and you can change an existing entry's kind when you edit it.
- **Action items go straight to your to-do list.** Wisp AI adds the action items it finds to Actions right away; there's no more confirming each one. Edit any of them, mark them done, or remove the ones you don't want, and a removed one won't come back when the summary is made again. Items waiting for review were added to your to-dos.
- **A simpler Actions page.** Your to-dos are one table, one line each: tick, to-do, owner, due date, meeting and status, all editable in place. Search, filter by status, owner, meeting or due date, and click a column title to sort. **Add to-do** opens a small window to add one.
- **Plain action items in summaries.** A meeting summary lists its action items as a simple to-do list: a tick and the task. Owners and dates are on the Actions page.
- **Sign in when Wisp opens** is now on Settings → General, next to “Open Wisp when you log in”. Turn it on or off there.
- Wisp now names its maker, Design Value (designvalue.co), in the Windows installer and Linux package, and to AI apps connected through MCP, which used to see a generic name.
- **AI Models.** One page for every model: Wisp AI and Wisp Search on this computer, and, if you turn them on, online models with your own ChatGPT, Claude, OpenAI or Gemini account. Each service shows its logo.
- **Tools.** Calendars and AI apps (MCP) are now together on one page. Connect Google Calendar, Outlook / Microsoft 365, Mac Calendar or a calendar link, and let Claude Desktop, Claude Code or Cursor read the meetings you choose, with setup steps for each.
- **Every model is on AI Models now**, including Wisp Speech and the speaker labels. Recording, Transcripts and AI notes keep only their settings, each with a short status line and a button to change the model.
- **Cleaner Recording, Transcripts and AI notes pages.** Fewer boxes and icons, and settings in simple groups.
- **Real app icons.** Call apps in Settings → Recording show their own icons, taken from the apps on your Mac, and the “Record this call?” window shows the call app's icon too. Apps you don't have show their logo instead (Zoom, Discord, WhatsApp, Webex, Firefox, Arc, Brave, Opera and Vivaldi).
- **Sign Out** is one label everywhere, always in red.
- In AI notes, “Usual kind of meeting” is now **Default template**, with an example of what it changes.
- **Redesigned Recording, Transcripts, AI notes and Privacy pages.** Each one starts with where things stand, and choices like “When a call starts” and Performance are now cards you click.
- **About Wisp** links to the Design Value website and to Wisp’s source code on GitHub.
- **Settings → General now includes your profile.** Edit your name, role, team, email and picture right on the page; changes save as you go. Pick the theme from small previews.
- **Settings → Updates** is its own page: whether Wisp is up to date, Check now or Install, and how updates happen.
- **A new About Wisp page**, with credits for the open-source projects Wisp is built on. Wisp is designed and built by Design Value (designvalue.co).
- **A new Storage page** shows how much space Wisp uses and on what (AI models, recordings, meetings), and where it’s kept. Click the folder path to open it.
- **A cleaner meeting page.** Copy summary, Redo summary (where you pick the meeting type) and Summarize with another AI tool are in the **…** menu instead of a row of buttons.
- **More room at the top.** Pages start right under the window bar; on a meeting, back, “…” and Export sit in the bar itself.
- **Ask anything** starts as a short bar at the bottom of Home and of a meeting, and widens when you click it.
- **Ask Wisp AI works like a chat.** Start from one box in the middle of the page; your questions appear on the right with answers below, the box stays at the bottom, and **New chat** starts over.
- The **Record** button shows only on Home and the Meetings list. ⌥R and the menu bar still start a recording from anywhere.
- **Simpler Settings.** Pages are grouped as Meetings (Recording, Transcripts, AI notes, Online AI) and Your data (Privacy, Storage, About), in plain words. Each page shows the everyday choices first; downloads, speed and technical details are under **More options**.
- **A cleaner meeting page.** A large title, small pill tabs, and the summary as plain reading text with simple headings. Favorites, archive, prepare and delete are in the **…** menu next to **Export**, the player sits on the Transcript tab, and **Ask anything** floats at the bottom of every meeting: answers open in a panel above it, with quick questions, and fold away when you click outside.
- The **“Record this call?”** window now looks like a Mac notification: a rounded glass card with Wisp’s icon, the meeting’s name, and **Record** and **Options** buttons (Options: always record or never record that app). Hover it to close it. **Show a sample** in Settings → Recording → Meeting detection shows what it looks like.
- **Settings** has its own layout: a sidebar with your profile, pages grouped as Preferences, Profile, Calendars, Recording, Transcription, Wisp AI, Cloud AI and apps, Privacy and security, Storage and About Wisp, and each page’s options in tidy cards. The back button returns you to where you were.
- **Settings → Preferences → Shortcuts** lists every keyboard shortcut in Wisp.
- Setting up your own Google or Microsoft calendar sign-in now shows the steps right in Settings → Calendars, with copy buttons for the exact values and a button that opens the right console, instead of sending you to a long web page.

- **A new look.** Home opens on **Coming up**: today's date beside your next meetings from your calendars, then your past meetings by day, and an **Ask anything** box at the bottom that takes your question to Ask Wisp AI.
- **Spaces are listed in the sidebar.** Click one to see its meetings; hover to rename or delete it; use + to add one.
- **Your name at the bottom of the sidebar** opens a short menu: your profile, Settings (⌘,), theme and **Sign out** (when sign-in is on). Sign out locks Wisp until Touch ID or your Mac password; recording keeps working from the menu bar.
- **Record** sits at the top right of every page. Search and a button to hide the sidebar sit beside the window controls.
- **Resize the sidebar** by dragging the line between it and the page. Wisp remembers the width; double-click the line to reset it.

### Security

- Word (.docx) exports are now written by Wisp itself, replacing a library that relied on a ZIP component with known security problems. Documents look the same.

### Improved
- **A calmer transcript.** Copy, Export and Transcribe again now live in the meeting’s “…” menu, next to a new Redo summary that you can run without leaving the transcript. Lines read like a document: each speaker’s name and start time head their turn, and a line’s time and Correct button show when you point at it.

### Fixed
- **Your computer stays responsive during meetings.** Live notes now use a smaller share of memory and only a few cores while you record, and close between updates instead of holding gigabytes for the whole call. Wisp AI also sizes itself to the memory your other apps leave free, so it no longer pushes Teams or your browser out to disk.
- **No more echo when you record without headphones.** Your track and the call’s track now stay exactly in step, so playback no longer sounds doubled and Wisp can take the call’s echo out of your microphone. Before, the call’s track slipped a little after every quiet moment on the call.
- **Wisp tells you when it can’t see your mute in Teams.** If Wisp isn’t allowed to read the call app (Privacy & Security → Accessibility), the recording bar says so, with a link to the setting, instead of quietly recording you while you’re muted there.
- On a Mac, Wisp downloaded from the website no longer shows as “damaged” when you open it the first time. macOS now asks whether to open an app from an unidentified developer instead: right-click Wisp and choose **Open**.
- On Mac, the close, minimise and full-screen buttons now line up with the sidebar and search buttons instead of sitting tight in the corner.
- **No more doubled sound when you record without headphones.** Your microphone also hears the call from your speakers, so playback sounded twice, with a short echo. When a recording stops, Wisp now removes the call's echo from your microphone track, keeping your voice, before making the transcript.
- **“Microsoft Teams Audio” is no longer offered as a microphone.** Teams uses it to share your computer's sound, so choosing it recorded nothing of your voice. If it was chosen, Wisp now uses your default microphone. Other virtual inputs, such as Krisp, are marked “virtual” with a note.
- Wisp no longer freezes when you turn online models on or off, or save their settings. Saving now finishes at once instead of waiting forever, which made macOS report Wisp as not responding.
- The Windows version builds again, so new versions of Wisp can be released for every system.
- The Meetings list shows **Transcribing…**, **Summarizing…** or **Translating…** while Wisp is still working on a meeting, instead of looking finished.
- **Fewer made-up speakers.** A long call could show dozens of speakers for a few people, because short replies and crosstalk became speakers of their own. Wisp now compares voices after detecting speakers, merges the ones that are the same person, and folds speakers with only a few lines into the closest voice. Use **Redo** on a meeting’s transcript to apply it to an older meeting.
- Long meetings no longer fail with “The summary could not be made” when Wisp AI runs out of room for its answer: it keeps every complete item it wrote, each still checked against the transcript.
- A recording you started yourself during a call (Record button, ⌥R, the menu bar or Coming up) now **stops when the call ends**, like one Wisp started. Recordings with no call, like an in-person meeting, keep going until you stop them.

- The number next to **Actions** in the sidebar now counts only actions on your Actions list. Wisp AI’s unconfirmed suggestions show as “suggested” on the meeting instead, and the Actions page links to the meetings where they wait for review.
- **Check now** in Settings → About Wisp no longer shows an error when no newer version has been published; it says Wisp is up to date. If the update server can't be reached, it says so plainly.
- On Windows, Wisp now warns when the disk is nearly full and stops a recording before it runs out of space. The check never worked there before.

## [0.8.0] - 2026-12-18

Wisp can now work with other AI when you choose to. Everything still runs on
this computer unless you turn it on.

### Added

- **Cloud AI with your own access** (Settings → AI → Cloud AI): use Claude, OpenAI or Gemini with your own API key, any OpenAI-compatible server, or **your ChatGPT plan** with “Continue with ChatGPT”. Choose which tasks use them: summaries, translation, Ask AI or memory suggestions. Wisp AI on this computer stays the default.
- **You approve before anything is sent.** The first time a meeting would go to a provider, Wisp shows what is sent and where, about how many tokens it is and what it may cost. Only text is sent, never audio. You can hide email addresses, phone numbers and speaker names before sending, and every send is listed in Settings → Privacy.
- **Run with:** a meeting’s Summary tab lets you choose where this summary is made.
- **Summarize with another AI tool:** copy a ready prompt, paste it into any AI tool you trust, then paste the answer back. Wisp checks every item against the transcript before saving it.
- **Let AI apps use your meetings (MCP):** AI apps on this computer, like Claude Desktop, can read meetings you share with them. Turn it on in Settings, share a meeting with the robot button on its page, and copy the setup snippet. Saving summaries back is a separate switch, and audio is never available.

### Changed

- Ask AI and translation say where they run when you route them to a provider.

## [0.7.0] - 2026-12-18

Wisp now encrypts your meetings on this computer, and is ready to install
from a disk image.

### Added

- **Encryption on this computer:** your meetings database and recordings are encrypted, and recordings are encrypted while you record. The key is kept in your system keychain. Meetings you already had are converted automatically the first time you open this version. Settings → Privacy shows what is encrypted.
- **Recovery key** (Settings → Privacy → Show recovery key): save it somewhere safe. If your computer’s keychain is ever reset, Wisp asks for it and your meetings open again.
- **Open-source licenses** in Settings → About Wisp: the full license text of every component Wisp includes.
- Wisp for macOS comes as a disk image (.dmg). An offline installer with Wisp Speech, Wisp AI and Wisp Search already included can be built for computers without internet.

### Changed

- When you export, Wisp opens the save window itself and always adds the right file extension.
- Opening Wisp again while it is running brings the running window forward instead of starting a second copy.
- While macOS asks about the keychain, Wisp shows “Opening your meetings…” and then opens normally, instead of an empty window.
- Exports are ordinary files and are not encrypted: keep them somewhere safe.
- macOS may ask once whether Wisp can use its key in the keychain: choose **Always Allow**.

### Security

- Words spoken or typed in a meeting can no longer be read by Wisp AI as instructions or control markers.
- The “Record this call?” window can only read and answer its own question.
- Wisp keeps less detail in its logs.

## [0.6.0] - 2026-12-18

### Added

- Search every meeting at once (Search in the sidebar, or ⌘K): titles, transcripts and their translations, your notes, summaries, decisions and action items. Works in any language, including Tamil and Hindi, and finds parts of words. Filter by date. Click a result to jump to that moment in the transcript.
- Search by meaning with **Wisp Search** (an optional 640 MB download in Settings → Wisp AI): “advertising spend” finds the line about the launch ads budget, even across languages. Results found only by meaning are labelled “similar meaning”. Meetings are indexed on this computer in the background, and again when you edit them.
- **Ask Wisp AI** about all your meetings (in the sidebar) or one meeting (the new Ask tab). Answers come only from your meetings and link to the exact passages they used. When your meetings don’t answer a question, Wisp says so and shows the closest passages instead of guessing. Filter by date. Runs on this computer; each question is noted in the privacy log.
- **Memory** (in the sidebar): after each summary, Wisp AI suggests things worth remembering — who people are, projects and how far along they are, recurring topics and blockers, and what terms mean — each linked to the moment it was said. Nothing is used until you approve it. Edit, turn off or delete any entry, add your own preferences, or turn suggestions off. Decisions and open commitments from all meetings are listed there too. Deleting a meeting removes suggestions that came only from it and flags approved entries that relied on it.
- **Prepare** (in the sidebar, or the new button on a meeting): a brief for your next meeting about a person, project or topic — or the next meeting in a series — with what is still open, open questions and blockers, decisions, previous summaries and what Wisp remembers, plus a short overview by Wisp AI that links to its sources. No calendar needed. Copy it as Markdown.

## [0.5.0] - 2026-12-18

Wisp now notices when a call starts, exports meetings in the formats you
use, and translates transcripts, all on your computer.

### Added

- Meeting detection: when Zoom, Teams, Slack, Webex, Discord, WhatsApp, FaceTime or a browser call starts using your microphone, Wisp asks whether to record it. A small window appears in the corner without taking focus from your call. Opening an app alone never starts a recording, and Wisp never joins the call.
- Choose what happens when a call starts (Settings → Meeting detection): ask me, record the apps I choose, record every call, or only when I start it. Set each app to Ask, Record or Ignore.
- A recording Wisp started for a call stops by itself when the call ends. Choose how long the call must be quiet first (15 seconds to 5 minutes); rejoining within that time keeps the same recording.
- “Not now” ignores that call; “Never for this app” stops asking for it. The menu bar shows what Wisp sees, and you can start recording a detected call from there.
- Export a meeting (the share button on a meeting): the complete meeting as one ZIP, or pick what you need. Transcripts as PDF, Word, Markdown, text, JSON or subtitles (SRT, WebVTT); the summary, meeting minutes and decisions as PDF, Word, Markdown or text; action items for Excel, CSV or JSON; your notes; and the recording as FLAC or WAV, mixed or as separate tracks.
- Exported files keep Wisp’s rules: proposed decisions are marked as not agreed, AI suggestions are marked until you confirm them, missing owners and deadlines say “Not said”, and every item shows when it was said.
- PDFs show Tamil, Hindi and other scripts correctly, using the fonts already on your computer.
- Translate a meeting into another language with Wisp AI: the transcript, the summary, decisions and action items. Switch between the original, the translation, or both. A new summary of a translated meeting is translated too. Exports can include the original, the translation, or both.
- Playback speed from 0.5× to 3×.

### Safety

- Translations keep days, months and numbers exactly as said; a line Wisp AI can’t translate reliably stays in the original and is marked. Translations are labelled as machine translations, and the original transcript stays the record.
- Correcting a line or an action removes its old translation, so a translation never disagrees with the text it came from. Owners, deadlines and statuses are never translated.
- Audio that was deleted under your retention setting is reported as missing in exports, never recreated.
- Exports are written only where you choose and are recorded in the privacy log (what was exported, never the content).

### Fixed

- Finishing a summary no longer shows a “Transcript ready” message.

## [0.4.0] - 2026-12-18

Wisp now writes the summary for you, on your computer, and shows where every
point came from.

### Added

- Summaries with Wisp AI: after the transcript is ready, Wisp writes a summary, the decisions, action items, topics, blockers, open questions and follow-ups. It all runs on this computer; nothing is sent anywhere.
- Every item links to what was said. Click a time to jump to that line in the transcript and hear it.
- Decisions are marked Agreed or Proposed, so an idea someone floated is not mistaken for a decision. Change it with one click if Wisp got it wrong.
- Action items are suggestions until you confirm them. Owners and deadlines appear only when someone said them in the meeting (“Thursday” stays “Thursday”); otherwise they show as not said. Only confirmed actions go to your Actions list.
- Meeting types (stand-up, customer call, design review, interview and more) change what the summary focuses on. Pick one per meeting, or set a default.
- A clear title for new meetings, written from the conversation. Titles you typed yourself are never changed.
- Choose the summary language, or let Wisp use the language of the meeting.
- Copy a summary as Markdown, with the time of each point.
- Settings → Wisp AI: four model sizes (Light, Balanced, Smart, Deep) with one recommended for your computer, a performance profile (Efficient, Balanced, Maximum), graphics processor on or off, and the number of processor threads.
- Summaries wait while you are recording, and on battery unless you choose otherwise. “Run now” starts one anyway.
- The setup guide offers the AI model as an optional download.

### Safety

- Things said in a meeting can’t give Wisp instructions. Lines that try (“ignore previous instructions…”) are marked and can never be the only source for a summary item.
- Wisp checks every item against the transcript before saving it and drops anything it cannot trace back to what was said.
- Your notes are never changed. Making a new summary replaces only the suggestions you have not confirmed.

## [0.3.0] - 2026-12-18

Wisp now hears both sides of a call, tells voices apart, and shows the
transcript while you talk.

### Added

- Call audio: Wisp records what other people say in Zoom, Meet, Teams or any app from the sound playing on your computer, as its own channel next to your microphone. No bot joins the call. Turn it off any time in Settings → Audio.
- Two level meters while recording, “You” and “Call”, so you can see both are being heard.
- No headphones? Your microphone also picks up the call. Wisp keeps the clean call copy and removes the echo from your track, so nothing appears twice.
- Speaker labels: transcripts show who spoke as Speaker 1, Speaker 2… You can name each speaker, merge two that are the same person, or move a line to another speaker. Lines where people talked over each other are marked.
- Correct any line of a transcript. Your corrections are marked as edited, and Wisp asks before a redo would replace them.
- Live transcript: while you record, a draft appears every few seconds (on by default on computers with 16 GB of memory or more). A full, more accurate pass runs after you stop.
- Voice detection skips silence and music, so transcripts are faster and stray text no longer appears during quiet stretches.
- Export transcripts as text, Markdown, or subtitles (.srt and .vtt), with speaker names.
- Play both channels together from the meeting page, with a mute button for each.
- First-run setup: what Wisp does and how it protects your privacy, a look at your computer, separate tests for your microphone and call audio (with a shortcut to the right System Settings page when access is blocked), the recommended model download, and your preferences.
- Open Wisp when you log in (Settings → General). It waits in the menu bar and never records on its own.
- Notifications when Wisp is in the background: recording started or saved, transcript ready, problems. They never include what was said, and you can turn them off.
- Option to delete each recording as soon as its transcript is ready (Settings → Audio retention).
- A new menu-bar icon that matches light and dark menu bars and changes while recording.

### Improved

- If your microphone or headphones disconnect mid-meeting, Wisp switches to the available device and keeps recording; the gap is kept as silence so the timeline stays in sync. If you use the system default, Wisp follows it when you change it.
- Wisp refuses to start a recording when the disk is nearly full, warns you when space runs low, and stops and saves the recording safely before the disk fills up.
- Transcription runs in a separate process. If it ever crashes, your recording and the app are unaffected, and Wisp tries once more by itself.
- Clicking a transcript line now starts playback right where the words begin.
- Corrections you make while a transcript is being made (or to the live draft) are never replaced without asking.
- Long meetings use far less memory while being transcribed.
- If you choose to delete audio after transcribing, Wisp keeps it when the transcript came out empty.
- Quitting Wisp in the middle of a transcription picks it up again next time.

### Privacy

- Voice detection and speaker labels run on this computer, like transcription. They need a small one-time download (35 MB, MIT and Apache-2.0 licensed), checked against a known fingerprint before use.
- Speaker labels only estimate who spoke when. Wisp never guesses names; you add them.

## [0.2.0] - 2026-12-18

Meetings now turn into searchable transcripts, made entirely on your computer.

### Added

- Transcripts: when you stop a recording, Wisp transcribes it in the background and tells you when it is ready.
- Click any line of a transcript to play the recording from that moment; the line being played is highlighted.
- Search inside a transcript, copy it, or save it as a text file.
- Mixed-language meetings: the spoken language is detected automatically (for example Tamil, Hindi and English), and you can set it yourself in Settings if detection guesses wrong.
- Lines Wisp is unsure about are shown faded, so you know what to double-check.
- Transcribe or redo any meeting from its Transcript tab, or turn off automatic transcription in Settings.
- Settings → Transcription: choose a Wisp Speech model (Fast, Balanced or Accurate). Wisp recommends the one that suits your computer; downloads can be paused and resumed.

### Privacy

- Speech-to-text runs on this computer; audio is never uploaded.
- Downloading a speech model is the only time Wisp connects to the internet, and only when you click Download. Each model comes from a fixed source and is checked against a known fingerprint (SHA-256) before it is used; the download is noted in the privacy log.

## [0.1.0] - 2026-12-18

First development build: record, organise and take notes on meetings, entirely
on your device.

### Added

- Record your microphone with one click, from the menu bar, or with the **⌥R** (Alt+R) shortcut from any app.
- A recording bar with timer, live level meter, pause, resume, stop and discard.
- Meeting library grouped by day, with search across titles and notes, favourites and archive.
- Markdown notes for every meeting that save as you type.
- Action items with owner, due date and status; overdue items are highlighted.
- Play back recordings inside Wisp.
- Audio retention: keep recordings forever, or delete audio automatically after 7, 30 or 90 days.
- Choose and test your microphone in Settings.
- Light and dark themes (or follow your system), with a one-click switch in the sidebar.
- Wisp keeps running in the menu bar when you close the window, and the menu bar always shows when you are recording.

### Privacy

- No account, no telemetry and no internet connection: recordings, notes and actions stay on this device.
- If Wisp closes unexpectedly while recording, the audio captured so far is recovered the next time it opens.
