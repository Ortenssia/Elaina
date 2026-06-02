//! MCP bridge adapter for coding-agent control.
//!
//! The adapter keeps Elaina core on the `CodingToolAdapter` contract while a
//! detachable MCP-style bridge process owns the real tool mechanics. The first
//! bridge shape is JSON over stdio using `mcp_contract.rs`; a later JSON-RPC
//! MCP client can replace `invoke_bridge` without changing the service layer.

use chrono::Utc;
use futures::future::BoxFuture;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use tokio::process::Command;

use crate::interface::coding_adapter::{
    CodingAgentMessage, CodingAgentStartRequest, CodingSessionSnapshot, CodingToolAdapter,
};
use crate::interface::object::{AppObject, ObjectMetadata, ObjectType};
use crate::{AppError, Result};

use super::control;
use super::mcp_contract::{McpCodingRequest, McpCodingResponse};
use super::tool_discovery;

const MCP_COMMAND_ENV: &str = "ELAINA_CODING_AGENT_MCP_COMMAND";
const MCP_ARGS_ENV: &str = "ELAINA_CODING_AGENT_MCP_ARGS_JSON";
const MCP_TIMEOUT_ENV: &str = "ELAINA_CODING_AGENT_MCP_TIMEOUT_MS";
const MCP_RETRY_ENV: &str = "ELAINA_CODING_AGENT_MCP_RETRIES";
const DEFAULT_TIMEOUT_MS: u64 = 30_000;
const DEFAULT_RETRIES: u32 = 2;
const RETRY_BASE_DELAY_MS: u64 = 200;

#[derive(Debug, Clone)]
struct McpBridgeCommand {
    command: String,
    args: Vec<String>,
    timeout_ms: u64,
    max_retries: u32,
}

pub struct McpAdapter {
    metadata: ObjectMetadata,
    sessions_root: PathBuf,
    bridge: Option<McpBridgeCommand>,
}

impl McpAdapter {
    pub fn new(sessions_root: PathBuf) -> Self {
        Self {
            metadata: ObjectMetadata::new(
                "service.coding_agent.adapter.mcp",
                ObjectType::Component,
                "MCP Coding Tool Adapter",
            ),
            sessions_root,
            bridge: bridge_from_env(),
        }
    }

    #[cfg(test)]
    fn new_with_bridge(sessions_root: PathBuf, bridge: Option<McpBridgeCommand>) -> Self {
        Self {
            metadata: ObjectMetadata::new(
                "service.coding_agent.adapter.mcp",
                ObjectType::Component,
                "MCP Coding Tool Adapter",
            ),
            sessions_root,
            bridge,
        }
    }

    fn session_dir(&self, id: &str) -> PathBuf {
        self.sessions_root.join(id)
    }

    fn write_session(&self, snap: &CodingSessionSnapshot) -> Result<()> {
        control::write_session_snapshot(&self.session_dir(&snap.session_id), snap)
    }

    fn read_session(&self, id: &str) -> Result<CodingSessionSnapshot> {
        let path = self.session_dir(id).join("session.json");
        let raw = fs::read_to_string(&path)?;
        Ok(serde_json::from_str(&raw)?)
    }

    async fn invoke_bridge(&self, request: &McpCodingRequest) -> Result<McpCodingResponse> {
        let Some(bridge) = self.bridge.as_ref() else {
            return Err(AppError::Unsupported(format!(
                "{MCP_COMMAND_ENV} is not configured"
            )));
        };

        let (program, mut args) = tool_discovery::command_invocation(Path::new(&bridge.command));
        args.extend(bridge.args.clone());

        let max_attempts = bridge.max_retries + 1;
        let mut last_error: Option<AppError> = None;

        for attempt in 0..max_attempts {
            if attempt > 0 {
                let delay = RETRY_BASE_DELAY_MS * (1u64 << (attempt - 1));
                tokio::time::sleep(Duration::from_millis(delay)).await;
                tracing::info!(
                    "MCP bridge retry {}/{} after {}ms delay",
                    attempt,
                    max_attempts.saturating_sub(1),
                    delay,
                );
            }

            match send_bridge_request(&program, &args, request, bridge.timeout_ms).await {
                Ok(response) => return Ok(response),
                Err(e) => {
                    last_error = Some(e);
                }
            }
        }

        Err(last_error.unwrap_or_else(|| {
            AppError::Api("MCP bridge request failed after all retries".into())
        }))
    }

    fn failed_snapshot(
        &self,
        request: &CodingAgentStartRequest,
        reason: impl Into<String>,
        recovery_hint: impl Into<String>,
    ) -> CodingSessionSnapshot {
        let now = Utc::now().to_rfc3339();
        CodingSessionSnapshot {
            schema_version: 1,
            session_id: request
                .session_id
                .clone()
                .unwrap_or_else(|| format!("cs_mcp_err_{}", Utc::now().format("%Y%m%d_%H%M%S"))),
            adapter: "mcp".into(),
            status: "failed".into(),
            workspace_root: request.workspace_root.clone(),
            worktree_path: request.worktree_path.clone(),
            worktree_branch: request.worktree_branch.clone(),
            task_id: None,
            plan_id: None,
            user_request_id: request.correlation_id.clone(),
            current_step: Some(request.goal.clone()),
            pending_approval: None,
            terminal_cause: Some(serde_json::json!({
                "kind": "mcp_bridge_error",
                "recoverable": true,
                "reason": reason.into(),
                "recovery_hint": recovery_hint.into(),
            })),
            pid: None,
            exit_code: None,
            last_stderr_tail: None,
            last_control_result: None,
            started_at: Some(now.clone()),
            updated_at: now.clone(),
            last_heartbeat: Some(now),
        }
    }
}

impl AppObject for McpAdapter {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }
}

impl CodingToolAdapter for McpAdapter {
    fn adapter_id(&self) -> &str {
        "mcp"
    }

    fn is_installed(&self) -> bool {
        self.bridge.is_some()
    }

    fn capabilities(&self) -> Vec<String> {
        vec![
            "start_session".into(),
            "send_message".into(),
            "read_status".into(),
            "cancel_session".into(),
        ]
    }

    fn start_session<'a>(
        &'a self,
        request: CodingAgentStartRequest,
    ) -> BoxFuture<'a, Result<CodingSessionSnapshot>> {
        Box::pin(async move {
            if self.bridge.is_none() {
                let snap = self.failed_snapshot(
                    &request,
                    format!("{MCP_COMMAND_ENV} is not configured"),
                    "Configure a coding-agent MCP bridge command before selecting adapter=mcp.",
                );
                self.write_session(&snap)?;
                return Ok(snap);
            }

            let mut mcp_request =
                McpCodingRequest::start_session("mcp", &request.workspace_root, &request.goal);
            mcp_request.session_id = request.session_id.clone();
            mcp_request.worktree_path = request.worktree_path.clone();
            mcp_request.worktree_branch = request.worktree_branch.clone();
            mcp_request.network_required = request.network_required;
            mcp_request.network_purpose = request.network_purpose.clone();
            mcp_request.approval_policy = request.approval_policy.clone();
            mcp_request.correlation_id = request.correlation_id.clone();

            let response = match self.invoke_bridge(&mcp_request).await {
                Ok(response) => response,
                Err(error) => {
                    let snap = self.failed_snapshot(
                        &request,
                        error.to_string(),
                        "Check the configured MCP bridge process and retry the session.",
                    );
                    self.write_session(&snap)?;
                    return Ok(snap);
                }
            };

            let now = Utc::now().to_rfc3339();
            let session_id = response
                .session_id
                .clone()
                .or_else(|| request.session_id.clone())
                .unwrap_or_else(|| format!("cs_mcp_{}", Utc::now().format("%Y%m%d_%H%M%S")));
            let status = response.status.clone().unwrap_or_else(|| "running".into());
            let snap = CodingSessionSnapshot {
                schema_version: 1,
                session_id: session_id.clone(),
                adapter: response.adapter.clone().unwrap_or_else(|| "mcp".into()),
                status: status.clone(),
                workspace_root: request.workspace_root,
                worktree_path: request.worktree_path.clone(),
                worktree_branch: request.worktree_branch.clone(),
                task_id: None,
                plan_id: None,
                user_request_id: request.correlation_id,
                current_step: response.current_step.clone().or(Some(request.goal)),
                pending_approval: None,
                terminal_cause: response.terminal_cause.clone().or_else(|| {
                    if status == "failed" {
                        Some(serde_json::json!({
                            "kind": "mcp_bridge_failed",
                            "recoverable": true,
                            "diagnostics": response.diagnostics.clone(),
                        }))
                    } else {
                        None
                    }
                }),
                pid: None,
                exit_code: None,
                last_stderr_tail: if response.diagnostics.is_empty() {
                    None
                } else {
                    Some(response.diagnostics.join("\n"))
                },
                last_control_result: None,
                started_at: Some(now.clone()),
                updated_at: now.clone(),
                last_heartbeat: Some(now),
            };
            self.write_session(&snap)?;
            append_response_log(&self.session_dir(&session_id), "start_session", &response);
            Ok(snap)
        })
    }

    fn send_message<'a>(
        &'a self,
        session_id: &'a str,
        message: CodingAgentMessage,
    ) -> BoxFuture<'a, Result<CodingSessionSnapshot>> {
        Box::pin(async move {
            let session_dir = self.session_dir(session_id);
            control::append_message_observability(&session_dir, "mcp", &message);
            let mut snap = self.read_session(session_id)?;

            if self.bridge.is_none() {
                control::mark_control_unavailable(
                    &mut snap,
                    "mcp",
                    "No coding-agent MCP bridge command is configured.",
                    "Configure ELAINA_CODING_AGENT_MCP_COMMAND, then send the message again.",
                    &message,
                );
                self.write_session(&snap)?;
                return Ok(snap);
            }

            let mcp_request = McpCodingRequest::send_message("mcp", session_id, &message.text);
            match self.invoke_bridge(&mcp_request).await {
                Ok(response) => {
                    let now = Utc::now().to_rfc3339();
                    snap.status = response.status.clone().unwrap_or(snap.status);
                    snap.current_step = response.current_step.clone().or_else(|| {
                        Some(format!(
                            "message delivered through MCP bridge: {}",
                            message.text
                        ))
                    });
                    snap.last_control_result = response.control_result.clone().or_else(|| {
                        Some(serde_json::json!({
                            "kind": "delivered",
                            "action": "send_message",
                            "supported": true,
                            "delivery": "mcp_bridge",
                            "adapter": "mcp",
                            "session_id": session_id,
                            "timestamp": now,
                            "reattachable": true,
                            "has_approval": message.approval.is_some(),
                        }))
                    });
                    snap.updated_at = Utc::now().to_rfc3339();
                    append_response_log(&session_dir, "send_message", &response);
                    self.write_session(&snap)?;
                }
                Err(error) => {
                    let now = Utc::now().to_rfc3339();
                    snap.current_step =
                        Some(format!("MCP bridge send_message failed: {}", message.text));
                    snap.last_control_result = Some(serde_json::json!({
                        "kind": "delivery_failed",
                        "action": "send_message",
                        "supported": true,
                        "delivery": "mcp_bridge",
                        "adapter": "mcp",
                        "session_id": session_id,
                        "timestamp": now,
                        "error": error.to_string(),
                        "has_approval": message.approval.is_some(),
                        "recovery_hint": "Check the configured MCP bridge process and send the message again.",
                    }));
                    snap.updated_at = Utc::now().to_rfc3339();
                    self.write_session(&snap)?;
                }
            }

            Ok(snap)
        })
    }

    fn read_status<'a>(
        &'a self,
        session_id: &'a str,
    ) -> BoxFuture<'a, Result<CodingSessionSnapshot>> {
        Box::pin(async move {
            let mut snap = self.read_session(session_id)?;
            if self.bridge.is_none() {
                return Ok(snap);
            }

            let mcp_request = McpCodingRequest::read_status(session_id);
            if let Ok(response) = self.invoke_bridge(&mcp_request).await {
                if let Some(status) = response.status {
                    snap.status = status;
                }
                if let Some(current_step) = response.current_step {
                    snap.current_step = Some(current_step);
                }
                if let Some(terminal_cause) = response.terminal_cause {
                    snap.terminal_cause = Some(terminal_cause);
                }
                snap.updated_at = Utc::now().to_rfc3339();
                self.write_session(&snap)?;
            }
            Ok(snap)
        })
    }

    fn cancel_session<'a>(&'a self, session_id: &'a str) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            let mcp_request = McpCodingRequest::cancel_session("mcp", session_id);
            if self.bridge.is_some() {
                self.invoke_bridge(&mcp_request).await?;
            }

            let mut snap = self.read_session(session_id)?;
            snap.status = "cancelled".into();
            snap.updated_at = Utc::now().to_rfc3339();
            snap.terminal_cause = Some(serde_json::json!({
                "kind": "cancelled",
                "recoverable": false,
                "delivery": "mcp_bridge",
            }));
            self.write_session(&snap)?;
            Ok(())
        })
    }
}

fn bridge_from_env() -> Option<McpBridgeCommand> {
    let command = std::env::var(MCP_COMMAND_ENV).ok()?.trim().to_string();
    if command.is_empty() {
        return None;
    }

    let args = std::env::var(MCP_ARGS_ENV)
        .ok()
        .and_then(|raw| serde_json::from_str::<Vec<String>>(&raw).ok())
        .unwrap_or_default();
    let timeout_ms = std::env::var(MCP_TIMEOUT_ENV)
        .ok()
        .and_then(|raw| raw.parse::<u64>().ok())
        .filter(|value| *value > 0)
        .unwrap_or(DEFAULT_TIMEOUT_MS);
    let max_retries = std::env::var(MCP_RETRY_ENV)
        .ok()
        .and_then(|raw| raw.parse::<u32>().ok())
        .unwrap_or(DEFAULT_RETRIES);

    Some(McpBridgeCommand {
        command,
        args,
        timeout_ms,
        max_retries,
    })
}

/// Send a single request to an MCP bridge process (no retry — the caller loops).
async fn send_bridge_request(
    program: &str,
    args: &[String],
    request: &McpCodingRequest,
    timeout_ms: u64,
) -> Result<McpCodingResponse> {
    let mut child = Command::new(program);
    child.args(args);
    child.stdin(Stdio::piped());
    child.stdout(Stdio::piped());
    child.stderr(Stdio::piped());

    #[cfg(target_os = "windows")]
    {
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        child.creation_flags(CREATE_NO_WINDOW);
    }

    let mut child = child.spawn().map_err(AppError::Io)?;
    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| AppError::Other("MCP bridge stdin was not available".into()))?;
    let request_json = serde_json::to_vec(request)?;
    stdin.write_all(&request_json).await?;
    stdin.write_all(b"\n").await?;
    drop(stdin);

    let output = tokio::time::timeout(Duration::from_millis(timeout_ms), async {
        child.wait_with_output().await
    })
    .await
    .map_err(|_| AppError::Api("MCP bridge request timed out".into()))??;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(AppError::Api(format!(
            "MCP bridge exited with {:?}: {}",
            output.status.code(),
            stderr
        )));
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let response_text = stdout
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .ok_or_else(|| AppError::Parse("MCP bridge returned no JSON response".into()))?;
    Ok(serde_json::from_str(response_text)?)
}

fn append_response_log(session_dir: &Path, action: &str, response: &McpCodingResponse) {
    let _ = fs::create_dir_all(session_dir.join("logs"));
    let log_path = session_dir.join("logs").join("session.log");
    if let Ok(mut file) = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_path)
    {
        use std::io::Write;
        let now = Utc::now().to_rfc3339();
        let _ = writeln!(
            file,
            "[{now}] [mcp:{action}] status={:?} diagnostics={}",
            response.status,
            response.diagnostics.join(" | ")
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(session_id: &str) -> CodingAgentStartRequest {
        CodingAgentStartRequest {
            adapter: "mcp".into(),
            workspace_root: "F:/Elaina".into(),
            goal: "Use a detached MCP coding bridge".into(),
            session_id: Some(session_id.into()),
            worktree_path: None,
            worktree_branch: None,
            network_required: false,
            network_purpose: None,
            approval_policy: "ask_before_mutation".into(),
            correlation_id: Some("turn_mcp".into()),
        }
    }

    #[test]
    fn mcp_adapter_reports_unconfigured_bridge_as_not_installed() {
        let adapter = McpAdapter::new_with_bridge(PathBuf::from("/tmp/elaina_mcp_test"), None);
        assert_eq!(adapter.adapter_id(), "mcp");
        assert!(!adapter.is_installed());
        assert!(adapter
            .capabilities()
            .contains(&"start_session".to_string()));
    }

    #[tokio::test]
    async fn mcp_start_without_bridge_writes_failed_session() {
        let tmp = std::env::temp_dir().join(format!("elaina_ca_mcp_start_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let adapter = McpAdapter::new_with_bridge(tmp.clone(), None);

        let snap = adapter
            .start_session(request("cs_mcp_missing"))
            .await
            .unwrap();
        assert_eq!(snap.adapter, "mcp");
        assert_eq!(snap.status, "failed");
        assert_eq!(snap.session_id, "cs_mcp_missing");
        assert_eq!(
            snap.terminal_cause.as_ref().unwrap()["kind"],
            "mcp_bridge_error"
        );
        assert!(tmp.join("cs_mcp_missing").join("session.json").exists());

        let _ = fs::remove_dir_all(&tmp);
    }

    #[tokio::test]
    async fn mcp_send_message_without_bridge_records_unsupported_control() {
        let tmp =
            std::env::temp_dir().join(format!("elaina_ca_mcp_message_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let session_id = "cs_mcp_control";
        let session_dir = tmp.join(session_id);
        fs::create_dir_all(session_dir.join("logs")).unwrap();
        fs::write(
            session_dir.join("session.json"),
            serde_json::to_string_pretty(&serde_json::json!({
                "schema_version": 1,
                "session_id": session_id,
                "adapter": "mcp",
                "status": "running",
                "workspace_root": "F:/Elaina",
                "updated_at": "2026-06-02T00:00:00Z"
            }))
            .unwrap(),
        )
        .unwrap();

        let adapter = McpAdapter::new_with_bridge(tmp.clone(), None);
        let snap = adapter
            .send_message(
                session_id,
                CodingAgentMessage {
                    text: "continue".into(),
                    approval: None,
                },
            )
            .await
            .unwrap();

        let control = snap.last_control_result.unwrap();
        assert_eq!(control["kind"], "unsupported_control");
        assert_eq!(control["delivery"], "recorded_only");
        assert_eq!(control["adapter"], "mcp");
        assert!(session_dir.join("messages.jsonl").exists());

        let _ = fs::remove_dir_all(&tmp);
    }
}
