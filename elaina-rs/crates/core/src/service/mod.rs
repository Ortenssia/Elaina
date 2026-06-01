pub mod agent;
pub mod diagnostics;
pub mod dialogue;
pub mod media;
pub mod proactive_os;
pub mod providers;
pub mod release_gate;
pub mod scheduler;
pub mod speech;
pub mod v3_release;
pub mod v4_release;
pub mod vision;

pub use crate::domain::{life, memory, task};

#[cfg(test)]
mod soak_tests;
