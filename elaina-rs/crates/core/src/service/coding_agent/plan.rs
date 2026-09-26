//! Shared coding proposal and approval card protocol.

use serde::Serialize;

/// A proposal produced by the governed prepare capability.
///
/// The prepare capability creates this plan and
/// presents it as a rich card to the user for approval before dispatching
/// `capability.coding_agent_start_session`.
#[derive(Debug, Clone, Serialize)]
pub struct CodingSessionPlan {
    /// Preferred adapter: "codex", "claude_code", etc.
    pub adapter: String,
    /// Extracted goal description.
    pub goal: String,
    /// Absolute workspace root path.
    pub workspace_root: String,
    /// Whether the session may need network access.
    pub network_required: bool,
    /// Network purpose description (if network_required is true).
    pub network_purpose: Option<String>,
    /// Whether the user must explicitly approve before dispatch.
    pub requires_visible_approval: bool,
    /// Legacy display field; never an authorization signal.
    pub confidence: String,
    /// Reserved for original user text when supplied by a trusted caller.
    pub user_message: String,
    /// Card-style plan metadata for rich UI rendering.
    #[serde(default)]
    pub card: Option<PlanCard>,
}

/// Rich card representation of a coding session plan.
///
/// This is what the OS Console and dialogue bubble render as a
/// structured approval card instead of plain text.
#[derive(Debug, Clone, Serialize)]
pub struct PlanCard {
    /// Card title (e.g. "Start Codex Session")
    pub title: String,
    /// Human-readable adapter label (e.g. "OpenAI Codex CLI")
    pub adapter_label: String,
    /// Icon/emoji for the adapter
    pub adapter_icon: String,
    /// Risk badge: "safe", "sensitive", "dangerous"
    pub risk_badge: String,
    /// Estimated duration: "a few minutes", "10–30 minutes", "hours"
    pub estimated_duration: String,
    /// List of what the coding tool MAY do (informational, not guaranteed)
    pub may_do: Vec<String>,
    /// List of what the coding tool WILL NOT do (guaranteed by policy)
    pub will_not_do: Vec<String>,
    /// Network requirement badge text
    pub network_badge: Option<String>,
    /// Pre-filled approval context for the approval request
    pub approval_context: serde_json::Value,
}

impl CodingSessionPlan {
    pub fn new(adapter: &str, goal: &str, workspace_root: &str) -> Self {
        Self {
            adapter: adapter.into(),
            goal: goal.into(),
            workspace_root: workspace_root.into(),
            network_required: false,
            network_purpose: None,
            requires_visible_approval: true,
            confidence: "proposal".into(),
            user_message: String::new(),
            card: Some(build_plan_card(adapter, goal)),
        }
    }
}

fn build_plan_card(adapter: &str, goal: &str) -> PlanCard {
    let (adapter_label, adapter_icon) = match adapter {
        "codex" => ("OpenAI Codex CLI", "🤖"),
        "claude_code" => ("Anthropic Claude Code", "🧠"),
        "mcp" => ("MCP Bridge", "🔌"),
        _ => ("Coding Tool", "💻"),
    };

    let risk_badge = "sensitive";

    let may_do = vec![
        "Read source files in the workspace".into(),
        "Write or edit code files inside a sandboxed git worktree".into(),
        "Run tests or linters".into(),
        "Search and read documentation".into(),
    ];

    let will_not_do = vec![
        "Modify your main git branch directly".into(),
        "Commit, merge, push, or delete branches without your explicit approval".into(),
        "Install packages without your explicit approval".into(),
        "Access files outside the workspace".into(),
    ];

    let approval_context = serde_json::json!({
        "adapter": adapter,
        "goal": goal,
        "adapter_label": adapter_label,
        "adapter_icon": adapter_icon,
        "risk": risk_badge,
    });

    PlanCard {
        title: format!("Start {} Session", adapter_label),
        adapter_label: adapter_label.into(),
        adapter_icon: adapter_icon.into(),
        risk_badge: risk_badge.into(),
        estimated_duration: "a few minutes to 30 minutes".into(),
        may_do,
        will_not_do,
        network_badge: Some("May contact model API".into()),
        approval_context,
    }
}
