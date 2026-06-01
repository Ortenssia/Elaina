//! Coding-agent event payloads (Phase 3).
//!
//! Canonical `ObjectEvent` payload helpers for coding-agent session
//! lifecycle transitions. Uses the standard event builder pattern
//! with coding-specific payload shapes.

use crate::interface::coding_adapter::CodingSessionSnapshot;
use crate::interface::{EventKind, ObjectEvent, OperationStatus};

/// Build a `session_started` event from a snapshot.
pub fn session_started_event(
    snap: &CodingSessionSnapshot,
    command_id: &str,
    correlation_id: &str,
) -> ObjectEvent {
    ObjectEvent::new(
        format!("evt_session_started_{}", snap.session_id),
        "service.coding_agent",
        EventKind::CapabilityStarted,
    )
    .with_target("ui.frontend")
    .with_correlation(correlation_id)
    .with_causation(command_id)
    .with_status(OperationStatus::Started)
    .with_payload(serde_json::json!({
        "event": "coding_agent_session_started",
        "session_id": snap.session_id,
        "adapter": snap.adapter,
        "status": snap.status,
        "current_step": snap.current_step,
        "log_path": format!(
            ".elaina/coding_sessions/{}/logs/session.log",
            snap.session_id
        ),
    }))
}

/// Build a terminal `finished` event.
pub fn session_finished_event(
    snap: &CodingSessionSnapshot,
    correlation_id: &str,
    command_id: &str,
) -> ObjectEvent {
    ObjectEvent::new(
        format!("evt_session_finished_{}", snap.session_id),
        "service.coding_agent",
        EventKind::CapabilityFinished,
    )
    .with_target("ui.frontend")
    .with_correlation(correlation_id)
    .with_causation(command_id)
    .with_status(OperationStatus::Finished)
    .with_payload(serde_json::json!({
        "event": "coding_agent_session_finished",
        "session_id": snap.session_id,
        "adapter": snap.adapter,
        "current_step": snap.current_step,
    }))
}

/// Build a terminal `failed` event.
pub fn session_failed_event(
    snap: &CodingSessionSnapshot,
    correlation_id: &str,
    command_id: &str,
) -> ObjectEvent {
    ObjectEvent::new(
        format!("evt_session_failed_{}", snap.session_id),
        "service.coding_agent",
        EventKind::CapabilityFailed,
    )
    .with_target("ui.frontend")
    .with_correlation(correlation_id)
    .with_causation(command_id)
    .with_status(OperationStatus::Failed)
    .with_payload(serde_json::json!({
        "event": "coding_agent_session_failed",
        "session_id": snap.session_id,
        "adapter": snap.adapter,
        "terminal_cause": snap.terminal_cause,
    }))
}

/// Build a terminal `cancelled` event.
pub fn session_cancelled_event(
    session_id: &str,
    adapter_id: &str,
    correlation_id: &str,
    command_id: &str,
) -> ObjectEvent {
    ObjectEvent::new(
        format!("evt_session_cancelled_{}", session_id),
        "service.coding_agent",
        EventKind::CapabilityFailed,
    )
    .with_target("ui.frontend")
    .with_correlation(correlation_id)
    .with_causation(command_id)
    .with_status(OperationStatus::Cancelled)
    .with_payload(serde_json::json!({
        "event": "coding_agent_session_cancelled",
        "session_id": session_id,
        "adapter": adapter_id,
    }))
}

