# Contributing to Wisp

Thanks for helping. Wisp is Apache-2.0; by contributing you agree your work is
licensed the same way.

1. Read [AGENTS.md](AGENTS.md) (rules for humans and AI agents alike) and the relevant part of [docs/PRD.md](docs/PRD.md).
2. Work on a branch. Keep changes focused; record architectural decisions in `docs/adr/`.
3. Before opening a PR: `pnpm test`, `pnpm typecheck`, `cd src-tauri && cargo test --workspace`.
4. New dependencies and model weights must use permissive licenses (MIT, Apache-2.0, BSD, public domain). Note the license in the PR.
5. Never add telemetry, mandatory accounts or network calls to core features.
