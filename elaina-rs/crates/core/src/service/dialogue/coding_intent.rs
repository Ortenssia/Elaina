//! Coding-agent intent detection (Phase 5).
//!
//! A conservative keyword gating module that detects whether a user message
//! likely requests coding work. When confidence is high, the dialogue engine
//! routes the request to `service/coding_agent` instead of the normal chat
//! path.
//!
//! This is a fast-path cost optimisation. If the keyword gate misses, the
//! normal LLM response can still suggest coding work, and the dialogue engine
//! can retry with coding routing.

use serde::Serialize;

/// A session plan produced from a high-confidence coding-intent detection.
///
/// The dialogue engine creates this plan from `CodingIntentDetection` and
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
    /// Confidence level from detection: "high" | "medium".
    pub confidence: String,
    /// Original user message.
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
    pub fn from_detection(detection: &CodingIntentDetection, workspace_root: &str) -> Self {
        let adapter = detection
            .preferred_adapter
            .clone()
            .unwrap_or_else(|| "codex".into());
        let goal = detection
            .extracted_goal
            .clone()
            .unwrap_or_else(|| "Coding task".into());

        // Build a rich card for this plan.
        let card = build_plan_card(&adapter, &goal, &detection.confidence);

        Self {
            adapter: adapter.clone(),
            goal: goal.clone(),
            workspace_root: workspace_root.into(),
            network_required: false,
            network_purpose: None,
            requires_visible_approval: true,
            confidence: detection.confidence.clone(),
            user_message: detection.extracted_goal.clone().unwrap_or_default(),
            card: Some(card),
        }
    }

    /// Convert to a dispatch payload for `capability.coding_agent_start_session`.
    pub fn to_dispatch_payload(&self) -> serde_json::Value {
        serde_json::json!({
            "adapter": self.adapter,
            "goal": self.goal,
            "workspace_root": self.workspace_root,
            "network_required": self.network_required,
            "network_purpose": self.network_purpose,
            "approval_policy": "ask_before_mutation",
            "card": self.card,
        })
    }
}

fn build_plan_card(adapter: &str, goal: &str, confidence: &str) -> PlanCard {
    let (adapter_label, adapter_icon) = match adapter {
        "codex" => ("OpenAI Codex CLI", "🤖"),
        "claude_code" => ("Anthropic Claude Code", "🧠"),
        "mcp" => ("MCP Bridge", "🔌"),
        _ => ("Coding Tool", "💻"),
    };

    let risk_badge = if confidence == "high" {
        "sensitive"
    } else {
        "sensitive"
    };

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

/// Result of coding-intent detection.
#[derive(Debug, Clone)]
pub struct CodingIntentDetection {
    /// Whether a coding request was detected.
    pub is_coding_intent: bool,
    /// Confidence level: "low", "medium", "high".
    pub confidence: String,
    /// Inferred adapter preference, if any.
    pub preferred_adapter: Option<String>,
    /// Extracted goal description from the user message.
    pub extracted_goal: Option<String>,
    /// Whether the user should be asked clarifying questions.
    pub needs_clarification: bool,
}

/// Temporary conservative bridge until governed preparation is registered.
const ADAPTER_CODEX: &[&str] = &["codex", "用codex", "让codex"];
const ADAPTER_CLAUDE: &[&str] = &["claude code", "claude", "用claude"];

pub fn detect_coding_intent(user_message: &str) -> CodingIntentDetection {
    let lower = user_message.trim().to_lowercase();
    let text = lower.strip_prefix("请").unwrap_or(&lower);
    let text = text.strip_prefix("帮我").unwrap_or(text);
    let coding_signal = [
        "代码",
        "bug",
        "仓库",
        "测试",
        "编译",
        "codex",
        "claude",
        "refactor",
        "write code",
        "fix this bug",
    ]
    .iter()
    .any(|term| text.contains(term));
    let explicit = [
        "修复这个bug",
        "修复代码",
        "重构这个仓库",
        "重构代码",
        "fix this bug ",
        "refactor this repository ",
    ]
    .iter()
    .any(|prefix| text.starts_with(prefix));
    let ambiguous = [
        "不要",
        "别",
        "不需要",
        "先解释",
        "为什么",
        "什么",
        "怎么",
        "如果",
        "然后",
        "以及",
        "是什么意思",
        "don't",
        "do not",
        "what",
        "why",
        " and ",
    ]
    .iter()
    .any(|term| text.contains(term))
        || text.contains(['?', '？', '“', '”', '"', '\'', '，', ',', ';', '；', '\n']);
    let high = explicit && !ambiguous;
    CodingIntentDetection {
        is_coding_intent: coding_signal,
        confidence: if high {
            "high"
        } else if coding_signal {
            "medium"
        } else {
            "none"
        }
        .into(),
        preferred_adapter: detect_adapter_preference(&lower),
        extracted_goal: coding_signal.then(|| user_message.trim().to_string()),
        needs_clarification: !high,
    }
}

/// Detect which adapter the user prefers (if any).
fn detect_adapter_preference(msg_lower: &str) -> Option<String> {
    if ADAPTER_CODEX.iter().any(|k| msg_lower.contains(k)) {
        Some("codex".into())
    } else if ADAPTER_CLAUDE.iter().any(|k| msg_lower.contains(k)) {
        Some("claude_code".into())
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordinary_writing_questions_and_negations_never_dispatch_coding() {
        for input in [
            "帮我写一首诗",
            "写一个睡前故事",
            "Codex 是什么？",
            "用 Codex",
            "不要修改代码，先解释原因",
            "修复这个bug是什么意思",
            "修复这个bug，然后查天气",
        ] {
            let result = detect_coding_intent(input);
            assert!(
                result.confidence != "high" || result.needs_clarification,
                "{input}"
            );
        }
        let result = detect_coding_intent("帮我修复这个bug");
        assert_eq!(result.confidence, "high");
        assert!(!result.needs_clarification);
    }

    #[test]
    fn detects_coding_intent_claude_mention() {
        let det = detect_coding_intent("让claude帮我写一个测试");
        assert!(det.is_coding_intent);
        assert_eq!(det.preferred_adapter.as_deref(), Some("claude_code"));
    }

    #[test]
    fn medium_confidence_with_multiple_signals() {
        let det = detect_coding_intent("这个代码的测试好像编译不过");
        assert!(det.is_coding_intent);
        assert_eq!(det.confidence, "medium");
        assert!(det.needs_clarification);
    }

    #[test]
    fn normal_chat_is_not_coding_intent() {
        let det = detect_coding_intent("今天天气怎么样？");
        assert!(!det.is_coding_intent);
    }
}
