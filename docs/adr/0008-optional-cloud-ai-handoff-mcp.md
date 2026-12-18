# ADR 0008: Optional cloud AI, manual handoff and an MCP server

- Status: accepted
- Date: 2026-12-18
- Context: PRD §27 (final build): external AI only as an explicit opt-in.

## Decision

Wisp stays local by default. Three ways to use other AI were added. Each is
off until the user turns it on.

1. **Cloud AI with the user's own access** (`crates/wisp-cloud`, `src-tauri/src/cloud.rs`)
   - Providers: Claude (Anthropic API key), OpenAI (API key), Gemini (API
     key), any OpenAI-compatible server (address, optional key), and the
     user's **ChatGPT plan** through "Continue with ChatGPT".
   - Routing is per task (summaries, translation, Ask AI, memory). Each task
     defaults to "Wisp AI on this computer". A meeting page can pick another
     engine for one run.
   - **Approval per meeting and provider.** Before a meeting's text first goes
     to a provider, a dialog shows what is sent, where, the approximate tokens
     and cost, and that audio is never sent. The check is enforced in Rust:
     enqueue, the job runner and Ask AI all refuse to send without it. Jobs
     queued after recording stay unsent until the user approves.
   - Only text is sent: transcript lines, speaker names, the title, summary
     items or retrieved excerpts. Optional redaction replaces emails, phone
     numbers and speaker names with placeholders and restores them in the
     answer.
   - Answers go through the same harness and evidence checks as Wisp AI.
     `Backend::generate` now takes an `Output` that carries both the GBNF
     grammar (local) and a JSON Schema (cloud structured output).
   - Keys and ChatGPT tokens live in the system keychain. The privacy log
     records every send (task, provider, model, token counts), never content.
2. **Manual handoff** (`handoff.rs`): copy a prompt (transcript and schema),
   paste the other tool's JSON answer back. Wisp replays the answer through
   the harness, so it gets the same validation as a local summary.
3. **MCP server** (`mcp.rs`, `wisp --mcp`, rmcp over stdio): local AI apps
   can list, read and search meetings. Scope is "shared meetings only" (the
   default) or all. Writing summaries back is a separate switch, and those
   summaries are validated like a handoff. Audio is never exposed. No MCP
   client was built.

## Subscriptions

Official terms were checked on 2026-12-18:

- **OpenAI:** documents "Sign in with ChatGPT" for open-source, locally run
  apps.
  - OIDC with PKCE on `127.0.0.1`, dynamic client registration and the
    `chatgpt.tokens.use.direct` scope.
  - Calls go to `POST /v1/responses` with `store:false` and `stream:true`.
  - Wisp follows that flow: it verifies the ID token signature against the
    JWKS (using `ring`), stores tokens only in the keychain, serializes
    refresh, revokes on sign-out, shows the one-time plan notice and offers
    "Manage usage" links.
- **Anthropic:** third-party apps may not offer Claude.ai sign-in or use
  Pro/Max plans. Wisp uses API keys only.
- **Google:** third-party use of Gemini CLI OAuth is not allowed. Wisp uses
  API keys only.

## Consequences

- New network paths exist, but none run without a setting, a key or
  sign-in, and an approval.
- The MCP process opens the encrypted database itself. On an unsigned build,
  macOS may ask for keychain access the first time an AI app starts it.
- Cloud summary jobs still wait for recording to stop and for mains power,
  like local ones. That is simpler, though not strictly needed.
