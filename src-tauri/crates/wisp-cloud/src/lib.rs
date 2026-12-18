//! Optional cloud AI for Wisp (PRD §27, final build). Off by default; the
//! app sends only the text a task needs, never audio, and only after the user
//! has approved sending that meeting to that provider.
//!
//! - Claude: the official Anthropic SDK (`anthropic`).
//! - OpenAI: the Responses API (`POST /v1/responses`) with a JSON schema.
//! - Gemini: the Interactions API (`POST /v1/interactions`) with a JSON schema.
//! - OpenAI-compatible servers: Chat Completions with `response_format`.
//!
//! Every provider implements [`wisp_llm::harness::Backend`], so summaries,
//! translation, Ask AI and memory reuse the same prompts and the same
//! evidence checks as the local engine.

pub mod backend;
pub mod chatgpt;
pub mod provider;
pub mod redact;

pub use backend::{CloudBackend, Usage};
pub use provider::{Kind, ProviderConfig};
pub use redact::Redactor;
