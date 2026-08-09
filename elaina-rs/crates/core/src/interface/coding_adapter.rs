//! Coding-tool adapter contract (Phase 2).
//!
//! This trait is the stable boundary between Elaina core and external coding
//! tools (Codex, Claude Code, future MCP servers). It lives in `interface`
//! because it is implemented by `infra/coding_agent` — putting it in `service`
//! would force `infra` to import `service`, violating the core dependency rules.
//!
//! `service/coding_agent` owns the application behavior that consumes this
//! trait; `infra/coding_agent` owns concrete process, MCP, git, and log
//! mechanics.

use futures::future::BoxFuture;
use serde::{Deserialize, Serialize};

use crate::interface::object::AppObject;
use crate::Result;

// ── shared DTOs ──────────────────────────────────────────────────────

/// Request to start a coding-agent session.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CodingAgentStartRequest {
    /// Adapter label: "codex", "claude_code", "fake".
    pub adapter: String,
    /// Absolute path to the repository root (or worktree if pre-allocated).
    pub workspace_root: String,
    /// Human-readable goal for this session.
    pub goal: String,
    /// Pre-allocated process-unique session ID (`cs_<millis>_<sequence>`).
    /// When set, the adapter must use this instead of generating its own.
    #[serde(default)]
    pub session_id: Option<String>,
    /// Worktree path the adapter should use as cwd (set by runner).
    #[serde(default)]
    pub worktree_path: Option<String>,
    /// Worktree branch name (set by runner).
    #[serde(default)]
    pub worktree_branch: Option<String>,
    /// Whether the session is expected to need network access.
    #[serde(default)]
    pub network_required: bool,
    /// What the network access is for (shown to the user).
    #[serde(default)]
    pub network_purpose: Option<String>,
    /// Approval policy: "ask_before_mutation" (default) or "auto_approve_safe".
    #[serde(default = "default_approval_policy")]
    pub approval_policy: String,
    /// Correlation ID from the originating dialogue turn.
    #[serde(default)]
    pub correlation_id: Option<String>,
}

fn default_approval_policy() -> String {
    "ask_before_mutation".into()
}

/// A message sent to a running coding-agent session.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CodingAgentMessage {
    /// Message text to send to the coding tool.
    pub text: String,
    /// Optional approval response for a pending approval step.
    #[serde(default)]
    pub approval: Option<ApprovalResponse>,
}

/// User's answer to a pending approval step.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApprovalResponse {
    /// The approval ID this response is for.
    pub approval_id: String,
    /// Whether the user approved or denied the step.
    pub granted: bool,
    /// Optional user note.
    #[serde(default)]
    pub note: Option<String>,
}

/// Lightweight session snapshot returned by adapter operations.
///
/// This is the stable contract shape; the richer `service/coding_agent`
/// DTOs extend this with settings-read-specific fields.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CodingSessionSnapshot {
    /// Schema version for forward compatibility.
    pub schema_version: u32,
    /// Unique session ID (cs_YYYYMMDD_HHmmss).
    pub session_id: String,
    /// Adapter label: "codex", "claude_code", "fake".
    pub adapter: String,
    /// Session lifecycle status.
    pub status: String,
    /// Absolute workspace root path.
    pub workspace_root: String,
    /// Optional worktree path (Phase 4+).
    #[serde(default)]
    pub worktree_path: Option<String>,
    /// Optional worktree branch name (Phase 4+).
    #[serde(default)]
    pub worktree_branch: Option<String>,
    /// Linked TaskRecord ID.
    #[serde(default)]
    pub task_id: Option<String>,
    /// Linked ActionPlan ID.
    #[serde(default)]
    pub plan_id: Option<String>,
    /// Originating dialogue correlation ID.
    #[serde(default)]
    pub user_request_id: Option<String>,
    /// Human-readable description of the current step.
    #[serde(default)]
    pub current_step: Option<String>,
    /// Pending approval context (null when nothing is pending).
    #[serde(default)]
    pub pending_approval: Option<serde_json::Value>,
    /// Terminal cause set when status is failed or cancelled.
    #[serde(default)]
    pub terminal_cause: Option<serde_json::Value>,
    /// Process ID of the spawned coding tool (for cross-restart reattach).
    #[serde(default)]
    pub pid: Option<u32>,
    /// Process exit code (if the process has terminated).
    #[serde(default)]
    pub exit_code: Option<i32>,
    /// Last captured stderr tail (for diagnostics).
    #[serde(default)]
    pub last_stderr_tail: Option<String>,
    /// Result of the latest live-control attempt, such as send_message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_control_result: Option<serde_json::Value>,
    /// ISO 8601: when the session was started.
    #[serde(default)]
    pub started_at: Option<String>,
    /// ISO 8601: last status update.
    pub updated_at: String,
    /// ISO 8601: last recorded heartbeat.
    #[serde(default)]
    pub last_heartbeat: Option<String>,
}

// ── adapter trait ────────────────────────────────────────────────────

/// A detachable coding-tool adapter (Codex, Claude Code, MCP, or fake).
///
/// Implementations live in `infra/coding_agent`. The service layer selects
/// an adapter at start-session time and delegates all tool interaction
/// through this trait.
pub trait CodingToolAdapter: AppObject {
    /// Machine-readable adapter identifier (e.g. "codex", "claude_code", "fake").
    fn adapter_id(&self) -> &str;

    /// Whether the adapter's backing tool is installed and usable.
    fn is_installed(&self) -> bool;

    /// List of capability IDs this adapter can satisfy (read-only during Phase 2).
    fn capabilities(&self) -> Vec<String>;

    /// Start a new coding-agent session.
    fn start_session<'a>(
        &'a self,
        request: CodingAgentStartRequest,
    ) -> BoxFuture<'a, Result<CodingSessionSnapshot>>;

    /// Send a message / instruction to a running session.
    fn send_message<'a>(
        &'a self,
        session_id: &'a str,
        message: CodingAgentMessage,
    ) -> BoxFuture<'a, Result<CodingSessionSnapshot>>;

    /// Read snapshot status of a session.
    fn read_status<'a>(
        &'a self,
        session_id: &'a str,
    ) -> BoxFuture<'a, Result<CodingSessionSnapshot>>;

    /// Cancel a running session.
    fn cancel_session<'a>(&'a self, session_id: &'a str) -> BoxFuture<'a, Result<()>>;
}
