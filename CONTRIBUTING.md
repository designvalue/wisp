<h1 align="center">Contributing to Wisp</h1>

<p align="center">
  Thanks for helping. Every fix, idea and question makes Wisp better for the people who use it.
</p>

<br>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset=".github/assets/flow-dark.png">
  <img alt="Pick a task, branch, test, open a pull request, and it ships in the next update." src=".github/assets/flow-light.png">
</picture>

## Ways to help

<table>
  <tr>
    <td width="25%" valign="top">
      <h3>Report a bug</h3>
      <a href="https://github.com/designvalue/wisp/issues/new">Open an issue</a> with what you did, what you expected and your system. A screenshot helps.
    </td>
    <td width="25%" valign="top">
      <h3>Suggest an idea</h3>
      Describe the problem first, then the change you'd like. Small and specific is easiest to build.
    </td>
    <td width="25%" valign="top">
      <h3>Write code</h3>
      Pick an open issue or an unchecked line in <a href="docs/TASKS.md">docs/TASKS.md</a>, and say you're on it.
    </td>
    <td width="25%" valign="top">
      <h3>Try it and tell us</h3>
      Windows and Linux builds most need testing on real computers. Notes from any setup are welcome.
    </td>
  </tr>
</table>

Found a security problem? Please don't open an issue. Report it privately, as
[SECURITY.md](SECURITY.md) explains.

## Set up

You need [Rust](https://rustup.rs) (stable), Node 20+, pnpm, [CMake](https://cmake.org/download/) 3.x+
and a C++ toolchain (Xcode Command Line Tools on macOS). On Linux, also the
[Tauri system packages](https://tauri.app/start/prerequisites/).

```bash
git clone https://github.com/designvalue/wisp
cd wisp && pnpm install
pnpm tauri dev
```

The first build compiles the speech and AI engines, so give it a few minutes.
Then download models in **Settings → AI Models**.

## Find your way around

```
src/                   the interface: React and TypeScript
  features/            one folder per screen (meetings, actions, ask, settings…)
  services/ipc.ts      every call from the interface to the app
src-tauri/             the app: Rust
  src/                 recording, jobs, settings and commands
  crates/              audio, speech, AI, storage, export, calendars…
docs/                  product requirements, architecture and decisions
```

The one-page website lives on its own [`website`](https://github.com/designvalue/wisp/tree/website)
branch. To work on it: `git worktree add .site website`.

[AGENTS.md](AGENTS.md) has the full map and the rules, for people and AI
coding assistants alike. Read it before your first change.

## Making a change

1. **Pick a task** and read the matching part of [docs/PRD.md](docs/PRD.md).
2. **Branch** from `main` and keep the change to one thing.
3. **Test** it:

   ```bash
   pnpm test && pnpm typecheck
   (cd src-tauri && cargo test --workspace)
   ```

4. **Open a pull request** that says what changed and why, with a screenshot
   for anything you can see. CI runs the tests on macOS, Windows and Linux.
5. **Shipped.** Every change merged into `main` that passes CI goes out as an
   update within a day.

## What we always keep

- **Local first.** No telemetry, accounts or network calls in core features.
  Online AI stays optional and off until someone turns it on.
- **Recording comes first.** The audio thread never waits, and an AI failure
  never stops a recording.
- **Never invent evidence.** Unknown owners, dates and speaker names stay
  empty. Every AI to-do links to the line it came from.
- **People's words are theirs.** Never overwrite notes someone wrote.
- **Transcripts are untrusted.** Spoken text can never trigger an action.
- **Permissive licenses only.** MIT, Apache-2.0, BSD or public domain for code
  and bundled models.

## Before you open a pull request

- [ ] Tests and type checks pass
- [ ] A user-visible change has a plain line under **Unreleased** in [CHANGELOG.md](CHANGELOG.md) (people read it in the app)
- [ ] A new command is wired through, as [AGENTS.md](AGENTS.md) lists
- [ ] A bigger design choice is written down in [docs/adr/](docs/adr/)
- [ ] A new dependency or model has a permissive license, named in the pull request
- [ ] [docs/TASKS.md](docs/TASKS.md) is up to date

## Words we use

The app says **Wisp Speech**, **Wisp AI** and **Wisp Search** for its models.
Write for people, not engineers: short sentences, plain words, and say what
happens.

## License

Wisp is [Apache-2.0](LICENSE). By contributing, you agree your work is licensed
the same way.

<br>

<p align="center">
  <img src=".github/assets/wisp-icon.png" width="44" alt=""><br>
  <sub>An open-source initiative by <a href="https://designvalue.co">Design Value</a> and <a href="https://srini.design">srini.design</a>.</sub>
</p>
