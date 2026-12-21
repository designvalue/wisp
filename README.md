<picture>
  <source media="(prefers-color-scheme: dark)" srcset=".github/assets/hero-dark.png">
  <img alt="Wisp. Be in the moment. Wisp remembers the rest." src=".github/assets/hero-light.png">
</picture>

<p align="center">
  <a href="https://github.com/designvalue/wisp/releases/latest"><b>Download</b></a>
  &nbsp;·&nbsp;
  <a href="#build-from-source">Build from source</a>
  &nbsp;·&nbsp;
  <a href="CONTRIBUTING.md">Contribute</a>
  &nbsp;·&nbsp;
  <a href="docs/ROADMAP.md">Roadmap</a>
</p>

<p align="center">
  <img alt="100% open source" src="https://img.shields.io/badge/open%20source-100%25-1b1a1f?style=flat-square">
  <img alt="Works offline" src="https://img.shields.io/badge/works-offline-2f6a4d?style=flat-square">
  <img alt="Status: alpha" src="https://img.shields.io/badge/status-alpha-1b1a1f?style=flat-square">
  <img alt="macOS, Windows and Linux" src="https://img.shields.io/badge/macOS%20·%20Windows%20·%20Linux-f4f2ec?style=flat-square">
  <a href="LICENSE"><img alt="Apache-2.0" src="https://img.shields.io/badge/license-Apache--2.0-e98a2b?style=flat-square"></a>
</p>

<br>

Wisp is a quiet meeting companion for your computer. It records the call and
your microphone **without joining as a bot**, then writes the transcript,
summary and to-dos **on your computer**. No account, no subscription, no
tracking. Your meetings never leave unless you send them somewhere.

<br>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset=".github/assets/facts-dark.png">
  <img alt="No internet needed. 100% open source and on your computer." src=".github/assets/facts-light.png">
</picture>

<br>

<table>
  <tr>
    <td width="33%" valign="top">
      <h3>No bot in the call</h3>
      Wisp listens through your computer, so nobody sees a stranger join. Works with Zoom, Google Meet, Microsoft Teams, Slack, Webex, FaceTime, Discord and meetings in the room.
    </td>
    <td width="33%" valign="top">
      <h3>Stays on your computer</h3>
      Speech, notes and search run on the device. Meetings and recordings are encrypted, with the key in your system keychain.
    </td>
    <td width="33%" valign="top">
      <h3>Never makes things up</h3>
      Every decision and to-do links to the line it came from. Unknown owners and dates stay empty instead of being guessed.
    </td>
  </tr>
</table>

## See it at work

<table>
  <tr>
    <td width="50%" valign="top">
      <img src=".github/assets/tile-summary.png" alt="A meeting summary with decisions and to-dos">
      <h3>Notes, ready when the call ends</h3>
      A short summary, the decisions and the to-dos, each linked to the moment it was said. Edit it like a document; your version is kept.
    </td>
    <td width="50%" valign="top">
      <img src=".github/assets/tile-transcript.png" alt="A transcript with speakers and an English translation">
      <h3>Every word, and who said it</h3>
      Your side and the call are recorded apart, so speakers stay clear. Many languages, with translation into English next to the original.
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <img src=".github/assets/tile-actions.png" alt="The to-do list gathered from meetings">
      <h3>One list of to-dos</h3>
      Action items from every meeting land in one place, with an owner only when someone was actually named.
    </td>
    <td width="50%" valign="top">
      <img src=".github/assets/tile-ask.png" alt="Asking Wisp AI a question about past meetings">
      <h3>Ask your meetings</h3>
      “What did we decide about pricing?” Wisp AI answers from your meetings and shows the lines it used.
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <img src=".github/assets/tile-search.png" alt="Searching meetings by meaning">
      <h3>Find it by meaning</h3>
      Search by the exact words or by what was meant, across every meeting.
    </td>
    <td width="50%" valign="top">
      <img src=".github/assets/tile-privacy.png" alt="Wisp's privacy settings">
      <h3>Private by design</h3>
      Nothing is sent anywhere unless you ask. A privacy log shows every time Wisp used the network.
    </td>
  </tr>
</table>

<details>
<summary><b>And the details that add up</b></summary>
<br>

- **Notices calls.** When a call starts, Wisp asks whether to record.
- **Floating widget.** A small pill shows it's recording while you work in other apps.
- **Mute means mute.** Mute your side, or mute in the call app, and Wisp records silence.
- **Cleaner sound.** Fans and air conditioning are lowered after the call.
- **Live notes.** Short notes build up while the meeting is still going.
- **Knows voices.** Name a speaker once and Wisp recognises them next time.
- **Prepare.** A brief before a meeting, from the meetings that came before it.
- **Memory.** Wisp remembers what you tell it about your work, and you can edit it.
- **Spaces.** Keep clients, teams and personal calls apart.
- **Calendars.** Today's meetings on Home, with Join, Prepare and Record.
- **Bring your transcripts.** Import text, VTT or SRT from other apps.
- **Export anything.** PDF, Word, Excel, Markdown, subtitles, audio, or one ZIP.
- **App lock.** Open Wisp with Touch ID or your computer's password.
- **Move to a new computer.** One password-protected file carries everything.
- **Works with your tools.** Share chosen meetings with AI apps through MCP.
- **Your own AI, if you want.** Connect Claude, ChatGPT, Gemini or a compatible service, approved per meeting and never with audio.

</details>

## Get Wisp

| | Requirements | |
|:--|:--|:--|
| **macOS** | Apple Silicon, macOS 12.3 or later | [Download](https://github.com/designvalue/wisp/releases/latest) |
| **Windows** | Windows 10 or 11, 64-bit | [Download](https://github.com/designvalue/wisp/releases/latest) |
| **Linux** | .deb, .rpm or AppImage | [Download](https://github.com/designvalue/wisp/releases/latest) |

Wisp's AI runs on your computer, so it downloads its models once, in
**Settings → AI Models**. After that it works with no internet at all. It works with 8 GB of memory and writes better notes
with 16 GB or more. Updates arrive on their own; Wisp checks once a day and
never installs while you record.

> [!NOTE]
> Wisp is in **alpha**. The Windows and Linux builds are made by CI and still
> need more testing on real computers, and builds may not be signed yet: on a
> Mac, right-click the app and choose **Open** the first time.

## Build from source

You need [Rust](https://rustup.rs) (stable), Node 20+, pnpm, [CMake](https://cmake.org/download/) 3.x+
and a C++ toolchain (Xcode Command Line Tools on macOS). On Linux, also the
[Tauri system packages](https://tauri.app/start/prerequisites/).

```bash
git clone https://github.com/designvalue/wisp
cd wisp && pnpm install
pnpm tauri dev
```

The first build also compiles Wisp's AI engine, so it takes a few extra
minutes. `pnpm tauri build` makes an installer (DMG, MSI, AppImage, DEB, RPM),
and `scripts/build-offline.sh` makes one with the models included.

```bash
pnpm test && pnpm typecheck
(cd src-tauri && cargo test --workspace)
```

## Learn more

| | |
|:--|:--|
| [Product requirements](docs/PRD.md) | What Wisp is for and the rules it keeps |
| [Architecture](docs/ARCHITECTURE.md) | How the pieces fit: capture, speech, AI, storage |
| [Database](docs/DATABASE.md) · [Audio engine](docs/AUDIO-ENGINE.md) | The details underneath |
| [Decisions](docs/adr/) | Why things are the way they are |
| [Roadmap](docs/ROADMAP.md) · [Tasks](docs/TASKS.md) | What's next |
| [Contributing](CONTRIBUTING.md) · [Security](SECURITY.md) | How to help, and how to report a problem privately |
| [Website](https://github.com/designvalue/wisp/tree/website) | The one-page site, on its own `website` branch |

## A word on consent

No bot doesn't mean no notice. Tell people when you record, and follow the law
where you are and your organisation's rules.

## License

[Apache-2.0](LICENSE). Third-party credits are in [NOTICE](NOTICE) and
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

<br>

<p align="center">
  <img src=".github/assets/wisp-icon.png" width="44" alt=""><br>
  <sub>An open-source initiative by <a href="https://designvalue.co">Design Value</a> and <a href="https://srini.design">srini.design</a>.</sub>
</p>
