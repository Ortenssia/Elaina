//! Coding-agent session service (Phase 1: read-only).
//!
//! This module owns the session data model, file-backed session store, and
//! read-only capability descriptors. No process execution, git mutation, or
//! write paths are available yet.
//!
//! See `Docs/programs/CODING_AGENT_ORCHESTRATION_PLAN.md` for the full roadmap.

pub mod adapter_registry;
pub mod approval;
pub mod session;
pub mod store;
pub mod capabilities;
pub mod events;
pub mod runner;

#[cfg(test)]
mod tests;
