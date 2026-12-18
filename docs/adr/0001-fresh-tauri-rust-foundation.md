# ADR 0001 — Build Wisp fresh on Tauri 2 + Rust + React

Date: 2026-12-18 · Status: accepted

## Context

PRD §9.1 suggests evaluating an upstream foundation (e.g. Meetily, murmur)
before building. The PRD also requires no Python/Docker/Ollama runtime, a
crate-per-concern Rust core, and Apache-2.0 for new code.

## Decision

Start a fresh repository laid out per PRD §13: Tauri 2 shell, React/TypeScript
UI, Rust workspace crates (`wisp-audio`, `wisp-storage`, more per milestone).
Upstream projects are consulted file by file; any code reused must carry a
compatible license and attribution.

## Consequences

- Clean architecture and licensing from day one; no inherited Python sidecars.
- More work up front on capture and inference that upstream projects already
  solved; mitigated by reusing their libraries (whisper.cpp, llama.cpp,
  sherpa-onnx) rather than their apps.
