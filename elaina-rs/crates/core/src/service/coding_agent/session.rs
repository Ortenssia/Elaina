//! Coding-agent session data model.
//!
//! These DTOs define the settings-read session shape persisted in
//! `.elaina/coding_sessions/*/session.json`. The runtime also uses
//! `interface::coding_adapter::CodingSessionSnapshot` for adapter operations;
//! keep the two shapes compatible when adding session fields.
//!
//!   settings_read { scope: "coding_agent_sessions" }
//!   settings_read { scope: "coding_agent_session", id }

use serde::{Deserialize, Serialize};

/// Session lifecycle status.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CodingAgentSessionStatus {
    Planned,
    Starting,
    Running,
    WaitingApproval,
    Finished,
    Failed,
    Cancelled,
    Archived,
}

impl CodingAgentSessionStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Planned => "planned",
            Self::Starting => "starting",
            Self::Running => "running",
            Self::WaitingApproval => "waiting_approval",
            Self::Finished => "finished",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
            Self::Archived => "archived",
        }
    }
}

/// A single coding-agent session as persisted in `session.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CodingAgentSession {
    pub schema_version: u32,
    pub session_id: String,
    pub adapter: String,
    pub status: CodingAgentSessionStatus,
    pub workspace_root: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worktree_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worktree_branch: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_request_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current_step: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending_approval: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub terminal_cause: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_control_result: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_at: Option<String>,
    pub updated_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_heartbeat: Option<String>,
}

/// Response envelope for `settings_read { scope: "coding_agent_sessions" }`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CodingAgentSessionList {
    pub version: String,
    pub enabled: bool,
    pub sessions: Vec<CodingAgentSession>,
    pub total: usize,
    #[serde(default)]
    pub diagnostics: Vec<String>,
}

/// Response envelope for `settings_read { scope: "coding_agent_session", id }`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CodingAgentSessionDetail {
    pub version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<CodingAgentSession>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub log_tail: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diff_summary: Option<String>,
    #[serde(default)]
    pub diagnostics: Vec<String>,
}
