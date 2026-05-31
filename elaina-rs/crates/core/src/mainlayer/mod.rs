//! Main layer for runtime lifecycle, object registration, and command routing.
//!
//! The current bootstrap still lives in `loader::bootstrap` for compatibility.
//! New runtime orchestration code should be introduced here first.

pub mod runtime_descriptor;
