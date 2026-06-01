//! Session runner bridge (Phase 3).
//!
//! Coordinates session start/cancel/message through the adapter registry
//! and emits canonical `ObjectEvent` lifecycle events.
//!
//! The runner is consumed by capability handlers; it does not own
//! process or git mechanics.

use std::sync::Arc;

use crate::interface::coding_adapter::{
    CodingAgentMessage, CodingAgentStartRequest, CodingSessionSnapshot,
};
use crate::Result;

use super::adapter_registry::AdapterRegistry;

/// Start a coding session through a registered adapter.
pub async fn start_session(
    registry: &AdapterRegistry,
    adapter_id: &str,
    goal: &str,
    workspace_root: &str,
    correlation_id: Option<&str>,
) -> Result<CodingSessionSnapshot> {
    let adapter = registry.get(adapter_id)?;
    let request = CodingAgentStartRequest {
        adapter: adapter_id.into(),
        workspace_root: workspace_root.into(),
        goal: goal.into(),
        network_required: false,
        network_purpose: None,
        approval_policy: "ask_before_mutation".into(),
        correlation_id: correlation_id.map(String::from),
    };
    adapter.start_session(request).await
}

/// Send a message to a running session through its owning adapter.
pub async fn send_message(
    registry: &AdapterRegistry,
    adapter_id: &str,
    session_id: &str,
    text: &str,
) -> Result<CodingSessionSnapshot> {
    let adapter = registry.get(adapter_id)?;
    let message = CodingAgentMessage {
        text: text.into(),
        approval: None,
    };
    adapter.send_message(session_id, message).await
}

/// Cancel a running session through its owning adapter.
pub async fn cancel_session(
    registry: &AdapterRegistry,
    adapter_id: &str,
    session_id: &str,
) -> Result<()> {
    let adapter = registry.get(adapter_id)?;
    adapter.cancel_session(session_id).await
}

/// Read status of a session through its owning adapter.
pub async fn read_status(
    registry: &AdapterRegistry,
    adapter_id: &str,
    session_id: &str,
) -> Result<CodingSessionSnapshot> {
    let adapter = registry.get(adapter_id)?;
    adapter.read_status(session_id).await
}

/// Read status of a session using a pre-resolved adapter reference.
pub async fn read_status_direct(
    adapter: &Arc<dyn crate::interface::coding_adapter::CodingToolAdapter>,
    session_id: &str,
) -> Result<CodingSessionSnapshot> {
    adapter.read_status(session_id).await
}
