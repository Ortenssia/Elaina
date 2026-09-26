//! Session runner bridge (Slice B: worktree-first start).
//!
//! Coordinates session start/cancel/message through the adapter registry.
//! Start creates an isolated git worktree before invoking the adapter,
//! ensuring no main-workspace mutation without review.

use std::path::Path;
use std::sync::Arc;

use crate::infra::coding_agent::git_worktree;
use crate::interface::coding_adapter::{
    CodingAgentMessage, CodingAgentStartRequest, CodingSessionSnapshot,
};
use crate::Result;

use super::adapter_registry::AdapterRegistry;
use super::store;

fn new_coding_session_id() -> String {
    crate::interface::protocol::new_protocol_id("cs")
}

/// Start a coding session through a registered adapter.
///
/// If `enable_worktree` is true, creates an isolated git worktree under
/// the sessions directory before invoking the adapter. The adapter runs
/// inside the worktree cwd, and the session snapshot records
/// `worktree_path`, `worktree_branch`, and the base ref.
///
/// When worktree creation fails, the session is still created with
/// `status: failed` and a `worktree_error` terminal cause — the caller
/// should treat this as a successful snapshot write (diagnostics visible).
pub async fn start_session(
    registry: &AdapterRegistry,
    adapter_id: &str,
    goal: &str,
    workspace_root: &str,
    correlation_id: Option<&str>,
    enable_worktree: bool,
) -> Result<CodingSessionSnapshot> {
    start_session_with_id(
        registry,
        adapter_id,
        goal,
        workspace_root,
        correlation_id,
        enable_worktree,
        None,
    )
    .await
}

/// Start a coding session with an optional pre-allocated session ID.
///
/// Planned dialogue sessions use this to keep the pre-start approval record
/// and the eventual running session under the same session directory.
pub async fn start_session_with_id(
    registry: &AdapterRegistry,
    adapter_id: &str,
    goal: &str,
    workspace_root: &str,
    correlation_id: Option<&str>,
    enable_worktree: bool,
    requested_session_id: Option<&str>,
) -> Result<CodingSessionSnapshot> {
    start_session_with_id_from(registry, adapter_id, goal, workspace_root, correlation_id,
        enable_worktree, requested_session_id, &store::sessions_dir()).await
}

pub(super) async fn start_session_with_id_from(
    registry: &AdapterRegistry, adapter_id: &str, goal: &str, workspace_root: &str,
    correlation_id: Option<&str>, enable_worktree: bool, requested_session_id: Option<&str>,
    sessions_dir: &Path,
) -> Result<CodingSessionSnapshot> {
    let adapter = registry.get(adapter_id)?;

    // Generate session_id once, before worktree + adapter.
    let session_id = requested_session_id
        .map(ToString::to_string)
        .unwrap_or_else(new_coding_session_id);

    let adapter_workspace;
    let mut worktree_path: Option<String> = None;
    let mut worktree_branch: Option<String> = None;

    if enable_worktree {
        match git_worktree::create_worktree(
            Path::new(workspace_root),
            &sessions_dir,
            &session_id,
            adapter_id,
        ) {
            Ok(info) => {
                adapter_workspace = info.worktree_path.to_string_lossy().to_string();
                worktree_path = Some(info.worktree_path.to_string_lossy().to_string());
                worktree_branch = Some(info.branch);
            }
            Err(e) => {
                // Worktree creation failed — create a failed session snapshot.
                let now = chrono::Utc::now().to_rfc3339();
                let snap = CodingSessionSnapshot {
                    schema_version: 1,
                    session_id: session_id.clone(),
                    adapter: adapter_id.into(),
                    status: "failed".into(),
                    workspace_root: workspace_root.into(),
                    worktree_path: None,
                    worktree_branch: None,
                    task_id: None,
                    plan_id: None,
                    user_request_id: correlation_id.map(String::from),
                    current_step: Some(goal.into()),
                    pending_approval: None,
                    terminal_cause: Some(serde_json::json!({
                        "kind": "worktree_error",
                        "recoverable": true,
                        "recovery_hint": e.to_string(),
                    })),
                    pid: None,
                    exit_code: None,
                    last_stderr_tail: Some(e.to_string()),
                    last_control_result: None,
                    started_at: Some(now.clone()),
                    updated_at: now.clone(),
                    last_heartbeat: Some(now),
                };
                // Write the failed snapshot to the sessions dir
                let dir = sessions_dir.join(&snap.session_id);
                let _ = std::fs::create_dir_all(dir.join("logs"));
                let _ = std::fs::write(
                    dir.join("session.json"),
                    serde_json::to_string_pretty(&snap).unwrap_or_default(),
                );
                return Ok(snap);
            }
        }
    } else {
        adapter_workspace = workspace_root.to_string();
    }

    let request = CodingAgentStartRequest {
        adapter: adapter_id.into(),
        workspace_root: adapter_workspace,
        goal: goal.into(),
        session_id: Some(session_id),
        worktree_path: worktree_path.clone(),
        worktree_branch: worktree_branch.clone(),
        network_required: false,
        network_purpose: None,
        approval_policy: "ask_before_mutation".into(),
        correlation_id: correlation_id.map(String::from),
    };

    let snap = adapter.start_session(request).await?;
    // The adapter now writes worktree metadata itself from the request,
    // so we don't need to patch it here.
    Ok(snap)
}

#[cfg(test)]
mod tests {
    use super::new_coding_session_id;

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
