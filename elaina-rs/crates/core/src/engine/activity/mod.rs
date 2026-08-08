//! Deterministic Activity runtime engine.
//!
//! This module implements the per-Activity serialized command processor,
//! action window management, governed randomness, and replay machinery.
//!
//! ## Architecture
//!
//! Each `ActivityInstance` runs in its own `ActivityEngine`, ensuring
//! serialized writes within one instance and parallel execution across
//! instances. The engine coordinates:
//!
//! 1. **Action processing**: validate → window check → cartridge transition
//!    → hash → persist → update windows
//! 2. **Window management**: sequential turns, simultaneous sealed
//!    submissions, and reaction windows
//! 3. **Random input**: governed named random values supplied by the
//!    framework, not the cartridge
//! 4. **Replay/Recovery**: deterministic replay from checkpoints or
//!    the full event log
//! 5. **Visibility projections**: participant-specific event and state views
//! 6. **Durable effects**: effect lifecycle, retry, pause, and takeover

mod effects;
mod engine;
mod projection;
mod prompt;
mod randomness;
mod service;
#[cfg(test)]
mod test_cartridges;
mod window;

pub use effects::{EffectProcessor, EffectStatus};
pub use engine::{ActivityEngine, ProcessActionResult};
pub use projection::{ParticipantEventProjection, ProjectionEngine};
pub use prompt::{
    AssembledPrompt, PromptAssembler, PromptAssemblyTrace, PromptBudget, PromptComponent,
};
pub use randomness::{CsprngRandomProvider, ReplayRandomProvider, SeededRandomProvider};
pub use service::ActivityService;
