//! MCP-shaped request/response contracts for coding-agent adapters (Phase 2).
//!
//! These payload shapes define the wire format a future MCP server must
//! satisfy. During Phase 2, the fake adapter writes matching session files;
//! no real MCP runtime is required yet.

use serde::{Deserialize, Serialize};

/// Request envelope for MCP-shaped coding-agent operations.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpCodingRequest {
    pub schema_id: String,
    pub schema_version: String,
    pub adapter: String,
    #[serde(default)]
    pub workspace_root: Option<String>,
    #[serde(default)]
    pub goal: Option<String>,
    #[serde(default)]
    pub network_required: bool,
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
    pub diagnostics: Vec<String>,
}

impl McpCodingRequest {
    pub fn start_session(adapter: &str, workspace_root: &str, goal: &str) -> Self {
        Self {
            schema_id: "elaina.coding_agent.start_session".into(),
            schema_version: "0.1".into(),
            adapter: adapter.into(),
            workspace_root: Some(workspace_root.into()),
            goal: Some(goal.into()),
            network_required: false,
            approval_policy: "ask_before_mutation".into(),
            correlation_id: None,
            message: None,
            session_id: None,
            max_bytes: None,
        }
    }

    pub fn read_status(session_id: &str) -> Self {
        Self {
            schema_id: "elaina.coding_agent.read_status".into(),
            schema_version: "0.1".into(),
            adapter: String::new(),
            workspace_root: None,
            goal: None,
            network_required: false,
            approval_policy: String::new(),
            correlation_id: None,
            message: None,
            session_id: Some(session_id.into()),
            max_bytes: None,
        }
    }
}
