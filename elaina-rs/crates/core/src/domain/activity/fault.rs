use serde::{Deserialize, Serialize};
use std::fmt;

use super::event::EventId;
use super::time::LogicalTime;
use super::BranchId;

/// The kind of fault that has occurred in an Activity instance.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum FaultKind {
    /// The stored state cannot be deserialized by the current cartridge version.
    UnreadableState,
    /// The cartridge version referenced by an event is no longer available.
    MissingCartridgeVersion,
    /// A hash mismatch or gap was detected in the event chain.
    BrokenEventChain,
    /// The computed state hash does not match the recorded hash.
    StateHashMismatch,
    /// The data requires a migration path that does not exist or is ambiguous.
    AmbiguousMigration,
    /// An internal framework error occurred.
    InternalError(String),
}

impl fmt::Display for FaultKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FaultKind::UnreadableState => write!(f, "unreadable state"),
            FaultKind::MissingCartridgeVersion => write!(f, "missing cartridge version"),
            FaultKind::BrokenEventChain => write!(f, "broken event chain"),
            FaultKind::StateHashMismatch => write!(f, "state hash mismatch"),
            FaultKind::AmbiguousMigration => write!(f, "ambiguous migration"),
            FaultKind::InternalError(msg) => write!(f, "internal error: {msg}"),
        }
    }
}

/// Contextual information about a fault.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FaultContext {
    pub kind: FaultKind,
    pub message: String,
    pub event_id: Option<EventId>,
    pub branch_id: BranchId,
    pub details: serde_json::Value,
    pub occurred_at: LogicalTime,
}

impl FaultContext {
    pub fn new(
        kind: FaultKind,
        message: impl Into<String>,
        branch_id: impl Into<BranchId>,
        occurred_at: LogicalTime,
    ) -> Self {
        Self {
            kind,
            message: message.into(),
            event_id: None,
            branch_id: branch_id.into(),
            details: serde_json::Value::Null,
            occurred_at,
        }
    }

    pub fn with_event(mut self, event_id: EventId) -> Self {
        self.event_id = Some(event_id);
        self
    }

    pub fn with_details(mut self, details: serde_json::Value) -> Self {
        self.details = details;
        self
    }
}

/// Available recovery paths for a faulted Activity.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum FaultRecovery {
    /// The Activity can be inspected but no automatic repair is available.
    DiagnoseOnly,
    /// A new branch can be created from a known-good checkpoint.
    RepairAndBranch,
    /// The Activity cannot be recovered and should be abandoned.
    Abandon,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fault_kind_display() {
        assert_eq!(FaultKind::UnreadableState.to_string(), "unreadable state");
        assert_eq!(
            FaultKind::MissingCartridgeVersion.to_string(),
            "missing cartridge version"
        );
        assert_eq!(
            FaultKind::BrokenEventChain.to_string(),
            "broken event chain"
        );
        assert_eq!(
            FaultKind::StateHashMismatch.to_string(),
            "state hash mismatch"
        );
        assert_eq!(
            FaultKind::AmbiguousMigration.to_string(),
            "ambiguous migration"
        );
        assert_eq!(
            FaultKind::InternalError("test".into()).to_string(),
            "internal error: test"
        );
    }

    #[test]
    fn fault_context_construction() {
        let ctx = FaultContext::new(
            FaultKind::BrokenEventChain,
            "hash mismatch at event 42",
            BranchId::new("main"),
            LogicalTime::new(100),
        );
        assert_eq!(ctx.branch_id.as_str(), "main");
        assert!(ctx.event_id.is_none());
        assert_eq!(ctx.occurred_at, LogicalTime::new(100));
    }

    #[test]
    fn fault_context_with_event_and_details() {
        let ctx = FaultContext::new(
            FaultKind::StateHashMismatch,
            "expected abc, got def",
            "main",
            LogicalTime::new(50),
        )
        .with_event(EventId::new("evt_42"))
        .with_details(serde_json::json!({"expected": "abc", "actual": "def"}));

        assert_eq!(ctx.event_id.unwrap().as_str(), "evt_42");
        assert_eq!(ctx.details["expected"], "abc");
    }

    #[test]
    fn fault_kind_serialization() {
        let kinds = vec![
            FaultKind::UnreadableState,
            FaultKind::MissingCartridgeVersion,
            FaultKind::BrokenEventChain,
            FaultKind::StateHashMismatch,
            FaultKind::AmbiguousMigration,
            FaultKind::InternalError("disk full".into()),
        ];
        for kind in &kinds {
            let json = serde_json::to_string(kind).unwrap();
            let back: FaultKind = serde_json::from_str(&json).unwrap();
            assert_eq!(*kind, back);
        }
    }

    #[test]
    fn fault_recovery_variants() {
        assert_ne!(FaultRecovery::DiagnoseOnly, FaultRecovery::RepairAndBranch);
        assert_ne!(FaultRecovery::RepairAndBranch, FaultRecovery::Abandon);
    }
}
