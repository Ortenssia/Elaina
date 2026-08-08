//! Stardust Activity Domain Contracts
//!
//! Pure domain types for the discrete-event Activity runtime. These types
//! define the vocabulary that the engine, service, and infrastructure layers
//! build upon — no persistence, I/O, or runtime dispatch is included here.
//!
//! ## Organization
//!
//! | Module | Contents |
//! |---|---|
//! | `mod.rs` | Shared identity types, lifecycle state, canonical serialization |
//! | `participant` | Participants, controllers, observers, teams, visibility |
//! | `action` | Action schemas, windows, intents, validated actions |
//! | `event` | Event envelope, activity events, checkpoints, branches |
//! | `cartridge` | Cartridge trait, state envelope, terminal result |
//! | `time` | Logical time, time sources, tick counts |
//! | `fault` | Fault kinds, context, recovery |

pub mod action;
pub mod cartridge;
pub mod event;
pub mod fault;
pub mod package;
pub mod participant;
pub mod randomness;
pub mod time;

use serde::{Deserialize, Serialize};
use std::fmt;

// ---------------------------------------------------------------------------
// Shared identity types
// ---------------------------------------------------------------------------

/// Unique identifier for an Activity instance.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ActivityInstanceId(pub String);

impl ActivityInstanceId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ActivityInstanceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "activity:{}", self.0)
    }
}

impl From<String> for ActivityInstanceId {
    fn from(s: String) -> Self {
        Self(s)
    }
}

impl<'a> From<&'a str> for ActivityInstanceId {
    fn from(s: &'a str) -> Self {
        Self(s.to_string())
    }
}

/// Unique identifier for a branch within an Activity event history.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BranchId(pub String);

impl BranchId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for BranchId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "branch:{}", self.0)
    }
}

impl From<String> for BranchId {
    fn from(s: String) -> Self {
        Self(s)
    }
}

impl<'a> From<&'a str> for BranchId {
    fn from(s: &'a str) -> Self {
        Self(s.to_string())
    }
}

/// Unique identifier for a play session within an Activity instance.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PlaySessionId(pub String);

impl PlaySessionId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for PlaySessionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "session:{}", self.0)
    }
}

impl From<String> for PlaySessionId {
    fn from(s: String) -> Self {
        Self(s)
    }
}

impl<'a> From<&'a str> for PlaySessionId {
    fn from(s: &'a str) -> Self {
        Self(s.to_string())
    }
}

/// Unique identifier for a checkpoint in the event log.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CheckpointId(pub String);

impl CheckpointId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for CheckpointId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "checkpoint:{}", self.0)
    }
}

impl From<String> for CheckpointId {
    fn from(s: String) -> Self {
        Self(s)
    }
}

impl<'a> From<&'a str> for CheckpointId {
    fn from(s: &'a str) -> Self {
        Self(s.to_string())
    }
}

/// Unique identifier for an action window within an Activity instance.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ActionWindowId(pub String);

impl ActionWindowId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ActionWindowId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "window:{}", self.0)
    }
}

impl From<String> for ActionWindowId {
    fn from(s: String) -> Self {
        Self(s)
    }
}

impl<'a> From<&'a str> for ActionWindowId {
    fn from(s: &'a str) -> Self {
        Self(s.to_string())
    }
}

/// Cross-stream correlation identifier for tracing related events.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CorrelationId(pub String);

impl CorrelationId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for CorrelationId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "correlation:{}", self.0)
    }
}

impl From<String> for CorrelationId {
    fn from(s: String) -> Self {
        Self(s)
    }
}

impl<'a> From<&'a str> for CorrelationId {
    fn from(s: &'a str) -> Self {
        Self(s.to_string())
    }
}

/// Unique identifier for an effect request within the Activity runtime.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EffectId(pub String);

impl EffectId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for EffectId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "effect:{}", self.0)
    }
}

impl From<String> for EffectId {
    fn from(s: String) -> Self {
        Self(s)
    }
}

impl<'a> From<&'a str> for EffectId {
    fn from(s: &'a str) -> Self {
        Self(s.to_string())
    }
}

// ---------------------------------------------------------------------------
// Activity lifecycle
// ---------------------------------------------------------------------------

/// The lifecycle state of an Activity instance.
///
/// ```text
/// Draft -> Lobby -> Running <-> Paused -> Finished
///                            \-> Faulted
/// unfinished state --------------------> Abandoned
/// ```
///
/// `Finished` freezes rule state on the main branch. Narration, memory,
/// export, and other post-game operations may continue.
///
/// `Faulted` indicates an unrecoverable integrity failure. The original
/// evidence is preserved and read-only inspection is possible.
///
/// `Abandoned` means the Activity was abandoned while in an unfinished
/// state and cannot be resumed.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ActivityLifecycleState {
    /// Initial creation — not yet open for participant setup.
    Draft,
    /// Open for participant invitations and setup.
    Lobby,
    /// Active play — rule transitions are being processed.
    Running,
    /// Paused — no rule transitions accepted until resumed.
    Paused,
    /// Terminal — rule state frozen; post-game operations only.
    Finished,
    /// Integrity failure — reject new rule actions, preserve evidence.
    Faulted,
    /// Abandoned in an unfinished state — cannot be resumed.
    Abandoned,
}

impl ActivityLifecycleState {
    /// Returns true if the Activity is in a terminal state.
    pub fn is_terminal(&self) -> bool {
        matches!(self, Self::Finished | Self::Faulted | Self::Abandoned)
    }

    /// Returns true if the Activity can accept rule actions.
    pub fn can_accept_actions(&self) -> bool {
        matches!(self, Self::Running)
    }

    /// Returns true if the Activity can be resumed.
    pub fn can_resume(&self) -> bool {
        matches!(self, Self::Paused)
    }

    /// Attempt a lifecycle transition. Returns `Err` if the transition
    /// is invalid.
    pub fn transition_to(&self, target: &Self) -> Result<(), String> {
        use ActivityLifecycleState::*;
        match (self, target) {
            // Starting transitions
            (Draft, Lobby) => Ok(()),

            // Play transitions
            (Lobby, Running) => Ok(()),
            (Running, Paused) => Ok(()),
            (Paused, Running) => Ok(()),

            // Terminal transitions
            (Running, Finished) => Ok(()),
            (Running, Faulted) => Ok(()),
            (Paused, Faulted) => Ok(()),

            // Abandon from any non-terminal state
            (s, Abandoned) if !s.is_terminal() => Ok(()),

            // Everything else is invalid
            _ => Err(format!("cannot transition from {:?} to {:?}", self, target)),
        }
    }
}

// ---------------------------------------------------------------------------
// Canonical serialization
// ---------------------------------------------------------------------------

/// A value that can be serialized to canonical bytes for deterministic
/// hashing and comparison.
///
/// Canonical serialization uses JSON with sorted keys, no whitespace,
/// and a fixed representation. The same logical value must always
/// produce the same byte sequence.
pub trait CanonicalBytes {
    fn to_canonical_bytes(&self) -> Vec<u8>;
}

impl CanonicalBytes for serde_json::Value {
    fn to_canonical_bytes(&self) -> Vec<u8> {
        cartridge::to_canonical_json(self)
    }
}

impl CanonicalBytes for String {
    fn to_canonical_bytes(&self) -> Vec<u8> {
        self.as_bytes().to_vec()
    }
}

// Note: types that need CanonicalBytes should implement it directly
// or use cartridge::to_canonical_json(). The trait provides the
// interface; concrete implementations ensure deterministic hashing.

// ---------------------------------------------------------------------------
// Pre-export commonly-used types at the activity module level
// ---------------------------------------------------------------------------
pub use action::{
    ActionId, ActionIntent, ActionSchema, ActionWindow, ActionWindowChange, DeadlinePolicy,
    RandomRequest, RandomResult, ValidatedAction, WindowChangeKind, WindowMode,
};
pub use cartridge::{
    CapabilityDeclaration, Cartridge, CartridgeEvent, CartridgeId, DomainError, DomainResult,
    EffectRequest, GodIntent, GodRisk, RulesetVersion, StateEnvelope, StateSchemaVersion,
    TerminalResult, TransitionInput, TransitionOutput,
};
pub use event::{ActivityEvent, Branch, Checkpoint, EventEnvelope, EventId};
pub use fault::{FaultContext, FaultKind, FaultRecovery};
pub use package::{
    CharacterCartridgeProfile, CharacterCore, CharacterPackage, ContentHash, ContentPackPackage,
    InsertionPosition, PackageId, PackageVersion, ParticipantBindingSnapshot, PromptModulePackage,
    PromptModuleRef, PromptSlot, StardustBundle, TriggerPattern, WorldBookBinding, WorldBookEntry,
    WorldBookPackage,
};
pub use participant::{
    ControllerBinding, ControllerKind, MembershipPolicy, Observer, Participant, ParticipantId,
    Team, TeamId, VisibilityScope,
};
pub use randomness::RandomProvider;
pub use time::{LogicalTime, LogicalTimeSource, TickCount};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lifecycle_draft_to_lobby() {
        assert_eq!(
            ActivityLifecycleState::Draft.transition_to(&ActivityLifecycleState::Lobby),
            Ok(())
        );
    }

    #[test]
    fn lifecycle_running_paused_round_trip() {
        assert!(ActivityLifecycleState::Running
            .transition_to(&ActivityLifecycleState::Paused)
            .is_ok());
        assert!(ActivityLifecycleState::Paused
            .transition_to(&ActivityLifecycleState::Running)
            .is_ok());
    }

    #[test]
    fn lifecycle_terminal_transitions_are_final() {
        let finished = ActivityLifecycleState::Finished;
        assert!(finished
            .transition_to(&ActivityLifecycleState::Running)
            .is_err());
        assert!(finished
            .transition_to(&ActivityLifecycleState::Paused)
            .is_err());
    }

    #[test]
    fn lifecycle_faulted_cannot_transition_to_running() {
        assert!(ActivityLifecycleState::Faulted
            .transition_to(&ActivityLifecycleState::Running)
            .is_err());
    }

    #[test]
    fn lifecycle_abandon_from_any_non_terminal() {
        assert!(ActivityLifecycleState::Draft
            .transition_to(&ActivityLifecycleState::Abandoned)
            .is_ok());
        assert!(ActivityLifecycleState::Lobby
            .transition_to(&ActivityLifecycleState::Abandoned)
            .is_ok());
        assert!(ActivityLifecycleState::Running
            .transition_to(&ActivityLifecycleState::Abandoned)
            .is_ok());
        assert!(ActivityLifecycleState::Paused
            .transition_to(&ActivityLifecycleState::Abandoned)
            .is_ok());
    }

    #[test]
    fn lifecycle_cannot_abandon_terminal_states() {
        assert!(ActivityLifecycleState::Finished
            .transition_to(&ActivityLifecycleState::Abandoned)
            .is_err());
        assert!(ActivityLifecycleState::Faulted
            .transition_to(&ActivityLifecycleState::Abandoned)
            .is_err());
    }

    #[test]
    fn lifecycle_is_terminal() {
        assert!(ActivityLifecycleState::Finished.is_terminal());
        assert!(ActivityLifecycleState::Faulted.is_terminal());
        assert!(ActivityLifecycleState::Abandoned.is_terminal());
        assert!(!ActivityLifecycleState::Running.is_terminal());
    }

    #[test]
    fn lifecycle_can_accept_actions() {
        assert!(ActivityLifecycleState::Running.can_accept_actions());
        assert!(!ActivityLifecycleState::Paused.can_accept_actions());
        assert!(!ActivityLifecycleState::Finished.can_accept_actions());
    }

    #[test]
    fn identity_types_display_format() {
        assert_eq!(
            ActivityInstanceId::new("game_1").to_string(),
            "activity:game_1"
        );
        assert_eq!(BranchId::new("main").to_string(), "branch:main");
        assert_eq!(PlaySessionId::new("s1").to_string(), "session:s1");
        assert_eq!(CheckpointId::new("cp1").to_string(), "checkpoint:cp1");
        assert_eq!(ActionWindowId::new("w1").to_string(), "window:w1");
        assert_eq!(CorrelationId::new("c1").to_string(), "correlation:c1");
        assert_eq!(EffectId::new("e1").to_string(), "effect:e1");
    }

    #[test]
    fn identity_types_round_trip_serialization() {
        // Verify each identity type serializes and deserializes correctly
        let instance_id = ActivityInstanceId::new("a1");
        let json = serde_json::to_string(&instance_id).unwrap();
        let back: ActivityInstanceId = serde_json::from_str(&json).unwrap();
        assert_eq!(instance_id, back);

        let branch_id = BranchId::new("b1");
        let json = serde_json::to_string(&branch_id).unwrap();
        let back: BranchId = serde_json::from_str(&json).unwrap();
        assert_eq!(branch_id, back);

        let session_id = PlaySessionId::new("p1");
        let json = serde_json::to_string(&session_id).unwrap();
        let back: PlaySessionId = serde_json::from_str(&json).unwrap();
        assert_eq!(session_id, back);

        let cp_id = CheckpointId::new("c1");
        let json = serde_json::to_string(&cp_id).unwrap();
        let back: CheckpointId = serde_json::from_str(&json).unwrap();
        assert_eq!(cp_id, back);

        let w_id = ActionWindowId::new("w1");
        let json = serde_json::to_string(&w_id).unwrap();
        let back: ActionWindowId = serde_json::from_str(&json).unwrap();
        assert_eq!(w_id, back);

        let corr_id = CorrelationId::new("cr1");
        let json = serde_json::to_string(&corr_id).unwrap();
        let back: CorrelationId = serde_json::from_str(&json).unwrap();
        assert_eq!(corr_id, back);

        let eff_id = EffectId::new("e1");
        let json = serde_json::to_string(&eff_id).unwrap();
        let back: EffectId = serde_json::from_str(&json).unwrap();
        assert_eq!(eff_id, back);
    }

    #[test]
    fn canonical_bytes_for_json_value() {
        let v1 = serde_json::json!({"b": 2, "a": 1});
        let v2 = serde_json::json!({"a": 1, "b": 2});
        let b1 = v1.to_canonical_bytes();
        let b2 = v2.to_canonical_bytes();
        assert_eq!(
            b1, b2,
            "canonical bytes should be independent of key ordering"
        );
    }

    #[test]
    fn canonical_bytes_different_for_different_values() {
        let v1 = serde_json::json!({"x": 1});
        let v2 = serde_json::json!({"x": 2});
        assert_ne!(v1.to_canonical_bytes(), v2.to_canonical_bytes());
    }

    #[test]
    fn lifecycle_state_serialization() {
        let states = vec![
            ActivityLifecycleState::Draft,
            ActivityLifecycleState::Lobby,
            ActivityLifecycleState::Running,
            ActivityLifecycleState::Paused,
            ActivityLifecycleState::Finished,
            ActivityLifecycleState::Faulted,
            ActivityLifecycleState::Abandoned,
        ];
        for state in &states {
            let json = serde_json::to_string(state).unwrap();
            let back: ActivityLifecycleState = serde_json::from_str(&json).unwrap();
            assert_eq!(*state, back);
        }
    }
}
