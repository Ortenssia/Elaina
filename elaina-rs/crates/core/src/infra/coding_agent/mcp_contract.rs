//! MCP-shaped request/response contracts for coding-agent adapters (Phase 2).
//!
//! These payload shapes define the wire format a future MCP server must
//! satisfy. During Phase 2, the fake adapter writes matching session files;
//! no real MCP runtime is required yet.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Request envelope for MCP-shaped coding-agent operations.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpCodingRequest {
    pub schema_id: String,
    pub schema_version: String,
    pub adapter: String,
    #[serde(default)]
    pub operation: Option<String>,
    #[serde(default)]
    pub workspace_root: Option<String>,
    #[serde(default)]
    pub worktree_path: Option<String>,
    #[serde(default)]
    pub worktree_branch: Option<String>,
    #[serde(default)]
    pub goal: Option<String>,
    #[serde(default)]
    pub network_required: bool,
    #[serde(default)]
    pub network_purpose: Option<String>,
    #[serde(default = "default_approval_policy")]
    pub approval_policy: String,
    #[serde(default)]
    pub correlation_id: Option<String>,
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default)]
    pub session_id: Option<String>,
    #[serde(default)]
    pub max_bytes: Option<usize>,
    #[serde(default)]
    pub payload: Value,
}

fn default_approval_policy() -> String {
    "ask_before_mutation".into()
}

/// Minimum MCP-shaped session status response.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpCodingResponse {
    pub schema_id: String,
    pub session_id: Option<String>,
    pub adapter: Option<String>,
    pub status: Option<String>,
    pub log_path: Option<String>,
    #[serde(default)]
    pub current_step: Option<String>,
    #[serde(default)]
    pub terminal_cause: Option<Value>,
    #[serde(default)]
    pub control_result: Option<Value>,
    #[serde(default)]
    pub payload: Value,
    #[serde(default)]
    pub diagnostics: Vec<String>,
}

impl McpCodingRequest {
    pub fn start_session(adapter: &str, workspace_root: &str, goal: &str) -> Self {
        Self {
            schema_id: "elaina.coding_agent.start_session".into(),
            schema_version: "0.1".into(),
            adapter: adapter.into(),
            operation: Some("start_session".into()),
            workspace_root: Some(workspace_root.into()),
            worktree_path: None,
            worktree_branch: None,
            goal: Some(goal.into()),
            network_required: false,
            network_purpose: None,
            approval_policy: "ask_before_mutation".into(),
            correlation_id: None,
            message: None,
            session_id: None,
            max_bytes: None,
            payload: Value::Null,
        }
    }

    pub fn read_status(session_id: &str) -> Self {
        Self {
            schema_id: "elaina.coding_agent.read_status".into(),
            schema_version: "0.1".into(),
            adapter: String::new(),
            operation: Some("read_status".into()),
            workspace_root: None,
            worktree_path: None,
            worktree_branch: None,
            goal: None,
            network_required: false,
            network_purpose: None,
            approval_policy: String::new(),
            correlation_id: None,
            message: None,
            session_id: Some(session_id.into()),
            max_bytes: None,
            payload: Value::Null,
        }
    }

    pub fn send_message(adapter: &str, session_id: &str, message: &str) -> Self {
        Self {
            schema_id: "elaina.coding_agent.send_message".into(),
            schema_version: "0.1".into(),
            adapter: adapter.into(),
            operation: Some("send_message".into()),
            workspace_root: None,
            worktree_path: None,
            worktree_branch: None,
            goal: None,
            network_required: false,
            network_purpose: None,
            approval_policy: String::new(),
            correlation_id: None,
            message: Some(message.into()),
            session_id: Some(session_id.into()),
            max_bytes: None,
            payload: Value::Null,
        }
    }

    pub fn cancel_session(adapter: &str, session_id: &str) -> Self {
        Self {
            schema_id: "elaina.coding_agent.cancel_session".into(),
            schema_version: "0.1".into(),
            adapter: adapter.into(),
            operation: Some("cancel_session".into()),
            workspace_root: None,
            worktree_path: None,
            worktree_branch: None,
            goal: None,
            network_required: false,
            network_purpose: None,
            approval_policy: String::new(),
            correlation_id: None,
            message: None,
            session_id: Some(session_id.into()),
            max_bytes: None,
            payload: Value::Null,
        }
    }
}

/// Standard MCP/JSON-RPC error codes for bridge responses.
pub mod error_codes {
    /// Invalid JSON was received by the server.
    pub const PARSE_ERROR: i32 = -32700;
    /// The JSON sent is not a valid Request object.
    pub const INVALID_REQUEST: i32 = -32600;
    /// The method does not exist / is not available.
    pub const METHOD_NOT_FOUND: i32 = -32601;
    /// Invalid method parameter(s).
    pub const INVALID_PARAMS: i32 = -32602;
    /// Internal JSON-RPC error.
    pub const INTERNAL_ERROR: i32 = -32603;
    /// Bridge command is not configured.
    pub const BRIDGE_NOT_CONFIGURED: i32 = -32001;
    /// Bridge process failed to start.
    pub const BRIDGE_SPAWN_FAILED: i32 = -32002;
    /// Bridge process timed out.
    pub const BRIDGE_TIMEOUT: i32 = -32003;
    /// Bridge returned a non-success exit code.
    pub const BRIDGE_EXIT_ERROR: i32 = -32004;
    /// Bridge returned unparseable output.
    pub const BRIDGE_PARSE_ERROR: i32 = -32005;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mcp_contract_builds_control_requests() {
        let start = McpCodingRequest::start_session("mcp", "F:/Elaina", "fix tests");
        assert_eq!(start.operation.as_deref(), Some("start_session"));
        assert_eq!(start.schema_id, "elaina.coding_agent.start_session");
        assert_eq!(start.approval_policy, "ask_before_mutation");

        let message = McpCodingRequest::send_message("mcp", "cs_1", "continue");
        assert_eq!(message.operation.as_deref(), Some("send_message"));
        assert_eq!(message.session_id.as_deref(), Some("cs_1"));
        assert_eq!(message.message.as_deref(), Some("continue"));

        let cancel = McpCodingRequest::cancel_session("mcp", "cs_1");
        assert_eq!(cancel.operation.as_deref(), Some("cancel_session"));
        assert_eq!(cancel.schema_id, "elaina.coding_agent.cancel_session");
    }
}
