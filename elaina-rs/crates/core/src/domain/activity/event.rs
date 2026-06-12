use serde::{Deserialize, Serialize};
use std::fmt;

use super::action::{ActionWindowChange, ValidatedAction};
use super::cartridge::{CartridgeEvent, TerminalResult};
use super::participant::VisibilityScope;
use super::time::LogicalTime;
use super::{ActivityInstanceId, BranchId, CheckpointId};

// ---------------------------------------------------------------------------
// EventId
// ---------------------------------------------------------------------------

/// Unique identifier for an event within an Activity event log.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EventId(pub String);

impl EventId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for EventId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "event:{}", self.0)
    }
}

impl From<String> for EventId {
    fn from(s: String) -> Self {
        Self(s)
    }
}

impl<'a> From<&'a str> for EventId {
    fn from(s: &'a str) -> Self {
        Self(s.to_string())
    }
}

// ---------------------------------------------------------------------------
// ActivityEvent — the core event body
// ---------------------------------------------------------------------------

/// A single committed action transition in the Activity event log.
///
/// Each event records the validated action, resulting state hash,
/// cartridge events, window changes, and optional terminal result.
/// Events are immutable after commit and form a chain via
/// `previous_event_hash`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActivityEvent {
    /// The validated action that produced this event.
    pub action: ValidatedAction,
    /// Hash of the previous event in the chain (None for the first event).
    pub previous_event_hash: Option<String>,
    /// Hash of the authoritative state after this transition.
    pub resulting_state_hash: String,
    /// Hash of this event's canonical payload.
    pub canonical_payload_hash: String,
    /// Which branch this event belongs to.
    pub branch_id: BranchId,
    /// Monotonically increasing sequence number within the branch.
    pub sequence: u64,
    /// The logical time when this event was committed.
    pub logical_time: LogicalTime,
    /// Visibility scope for this event.
    pub visibility: VisibilityScope,
    /// Cartridge-specific events produced by this transition.
    pub cartridge_events: Vec<CartridgeEvent>,
    /// Changes to action windows resulting from this transition.
    pub window_changes: Vec<ActionWindowChange>,
    /// Optional terminal result (the Activity finished after this event).
    pub terminal_result: Option<TerminalResult>,
}

impl ActivityEvent {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        action: ValidatedAction,
        branch_id: impl Into<BranchId>,
        sequence: u64,
        logical_time: LogicalTime,
        visibility: VisibilityScope,
        previous_event_hash: Option<String>,
        resulting_state_hash: String,
        canonical_payload_hash: String,
    ) -> Self {
        Self {
            action,
            previous_event_hash,
            resulting_state_hash,
            canonical_payload_hash,
            branch_id: branch_id.into(),
            sequence,
            logical_time,
            visibility,
            cartridge_events: Vec::new(),
            window_changes: Vec::new(),
            terminal_result: None,
        }
    }

    pub fn with_cartridge_events(mut self, events: Vec<CartridgeEvent>) -> Self {
        self.cartridge_events = events;
        self
    }

    pub fn with_window_changes(mut self, changes: Vec<ActionWindowChange>) -> Self {
        self.window_changes = changes;
        self
    }

    pub fn with_terminal_result(mut self, result: TerminalResult) -> Self {
        self.terminal_result = Some(result);
        self
    }
}

// ---------------------------------------------------------------------------
// EventEnvelope
// ---------------------------------------------------------------------------

/// A signed or unsigned wrapper around an ActivityEvent.
///
/// The signature is optional and used for provenance verification;
/// the event itself is always the authoritative source of truth.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EventEnvelope {
    pub event: ActivityEvent,
    /// Optional cryptographic or provenance signature.
    pub signature: Option<String>,
}

impl EventEnvelope {
    pub fn new(event: ActivityEvent) -> Self {
        Self {
            event,
            signature: None,
        }
    }

    pub fn with_signature(mut self, signature: String) -> Self {
        self.signature = Some(signature);
        self
    }
}

// ---------------------------------------------------------------------------
// Checkpoint
// ---------------------------------------------------------------------------

/// A rebuild accelerator that records the state at a known event sequence.
///
/// Checkpoints are not competing authority — the event log remains the
/// source of truth. Checkpoints only speed up replay.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Checkpoint {
    pub id: CheckpointId,
    pub branch_id: BranchId,
    pub sequence: u64,
    pub state_hash: String,
    pub event_hash: String,
    pub logical_time: LogicalTime,
}

impl Checkpoint {
    pub fn new(
        id: impl Into<CheckpointId>,
        branch_id: impl Into<BranchId>,
        sequence: u64,
        state_hash: impl Into<String>,
        event_hash: impl Into<String>,
        logical_time: LogicalTime,
    ) -> Self {
        Self {
            id: id.into(),
            branch_id: branch_id.into(),
            sequence,
            state_hash: state_hash.into(),
            event_hash: event_hash.into(),
            logical_time,
        }
    }
}

// ---------------------------------------------------------------------------
// Branch
// ---------------------------------------------------------------------------

/// A branch in the Activity event history.
///
/// The original (main) branch is created when the Activity instance is
/// created. New branches fork from an existing branch, optionally at
/// a specific checkpoint or event sequence.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Branch {
    pub id: BranchId,
    pub instance_id: ActivityInstanceId,
    pub parent_branch_id: Option<BranchId>,
    pub fork_sequence: Option<u64>,
    pub is_god_modified: bool,
    pub created_at_logical_time: LogicalTime,
}

impl Branch {
    pub fn new(
        id: impl Into<BranchId>,
        instance_id: impl Into<ActivityInstanceId>,
        created_at_logical_time: LogicalTime,
    ) -> Self {
        Self {
            id: id.into(),
            instance_id: instance_id.into(),
            parent_branch_id: None,
            fork_sequence: None,
            is_god_modified: false,
            created_at_logical_time,
        }
    }

    pub fn fork(
        id: impl Into<BranchId>,
        parent: BranchId,
        fork_sequence: u64,
        instance_id: impl Into<ActivityInstanceId>,
        created_at_logical_time: LogicalTime,
    ) -> Self {
        Self {
            id: id.into(),
            instance_id: instance_id.into(),
            parent_branch_id: Some(parent),
            fork_sequence: Some(fork_sequence),
            is_god_modified: false,
            created_at_logical_time,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::activity::action::{ActionIntent, ValidatedAction};
    use crate::domain::activity::participant::ParticipantId;

    #[test]
    fn event_id_construction() {
        let id = EventId::new("evt_001");
        assert_eq!(id.as_str(), "evt_001");
        assert_eq!(id.to_string(), "event:evt_001");
    }

    #[test]
    fn activity_event_construction() {
        let intent = ActionIntent::new(
            "move",
            ParticipantId::new("alice"),
            serde_json::json!({"x": 1}),
        );
        let action = ValidatedAction::new("act_001", intent, "window_1", LogicalTime::new(10));
        let event = ActivityEvent::new(
            action,
            "main",
            1,
            LogicalTime::new(10),
            VisibilityScope::Public,
            None,
            "state_hash_abc".into(),
            "payload_hash_xyz".into(),
        );

        assert_eq!(event.sequence, 1);
        assert_eq!(event.branch_id.as_str(), "main");
        assert!(event.previous_event_hash.is_none());
        assert!(event.terminal_result.is_none());
    }

    #[test]
    fn event_with_cartridge_and_window_changes() {
        let intent = ActionIntent::new("vote", "bob", serde_json::json!({"target": "alice"}));
        let action = ValidatedAction::new("act_002", intent, "window_1", LogicalTime::new(15));
        let mut event = ActivityEvent::new(
            action,
            "main",
            2,
            LogicalTime::new(15),
            VisibilityScope::Public,
            Some("prev_hash".into()),
            "state_hash_def".into(),
            "payload_hash_uvw".into(),
        );

        event = event.with_cartridge_events(vec![CartridgeEvent {
            kind: "reveal".into(),
            payload: serde_json::json!({"secret": "wolf"}),
            visibility: VisibilityScope::AuthorityOnly,
        }]);

        assert_eq!(event.cartridge_events.len(), 1);
        assert_eq!(event.cartridge_events[0].kind, "reveal");
    }

    #[test]
    fn event_envelope_construction() {
        let intent = ActionIntent::new("test", "system", serde_json::json!({}));
        let action = ValidatedAction::new("act_003", intent, "w1", LogicalTime::new(0));
        let event = ActivityEvent::new(
            action,
            "main",
            0,
            LogicalTime::new(0),
            VisibilityScope::Public,
            None,
            "hash_s".into(),
            "hash_p".into(),
        );
        let envelope = EventEnvelope::new(event).with_signature("sig_abc".into());
        assert!(envelope.signature.is_some());
    }

    #[test]
    fn checkpoint_construction() {
        let cp = Checkpoint::new(
            "cp_1",
            "main",
            10,
            "state_hash",
            "event_hash",
            LogicalTime::new(42),
        );
        assert_eq!(cp.id.as_str(), "cp_1");
        assert_eq!(cp.sequence, 10);
    }

    #[test]
    fn branch_construction_and_fork() {
        let main = Branch::new("main", "instance_1", LogicalTime::new(0));
        assert!(main.parent_branch_id.is_none());
        assert!(!main.is_god_modified);

        let fork = Branch::fork(
            "fork_1",
            BranchId::new("main"),
            10,
            "instance_1",
            LogicalTime::new(11),
        );
        assert_eq!(fork.parent_branch_id.unwrap().as_str(), "main");
        assert_eq!(fork.fork_sequence, Some(10));
    }
}
