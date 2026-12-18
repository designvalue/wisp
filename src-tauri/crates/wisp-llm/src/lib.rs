//! Wisp's AI harness (PRD FR-10/FR-11): the protocol to the local language
//! model engine, versioned prompts and templates, transcript chunking with
//! hierarchical combining, and the validated meeting-intelligence schema.
//! No model or network code lives here; it is all testable without a model.

pub mod ask;
pub mod client;
pub mod harness;
pub mod intel;
pub mod memory;
pub mod prompts;
pub mod protocol;
pub mod translate;
