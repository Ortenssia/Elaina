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
/// presents it to the user for approval before dispatching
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
}

impl CodingSessionPlan {
    pub fn from_detection(
        detection: &CodingIntentDetection,
        workspace_root: &str,
    ) -> Self {
        Self {
            adapter: detection
                .preferred_adapter
                .clone()
                .unwrap_or_else(|| "codex".into()),
            goal: detection
                .extracted_goal
                .clone()
                .unwrap_or_else(|| "Coding task".into()),
            workspace_root: workspace_root.into(),
            network_required: false,
            network_purpose: None,
            requires_visible_approval: true,
            confidence: detection.confidence.clone(),
            user_message: detection
                .extracted_goal
                .clone()
                .unwrap_or_default(),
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
        })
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

/// Coding-related activation terms (Chinese + English).
const CODING_KEYWORDS_HIGH: &[&str] = &[
    // Chinese — directive phrases (contain action verb + target)
    "帮我写",
    "帮我改",
    "帮我实现",
    "帮我做",
    "修复这个bug",
    "修复这个",
    "修一下这个bug",
    "修一下代码",
    "重构",
    "重构一下",
    "加一个功能",
    "写一个",
    "改一下代码",
    "修好这个",
    "做一个PR",
    // English — high confidence
    "fix this bug",
    "implement a feature",
    "refactor",
    "make a PR",
    "create a pull request",
    "write code for",
    "add a function",
    "write tests for",
    "debug this",
];

/// Medium-confidence keywords — need additional signals.
const CODING_KEYWORDS_MEDIUM: &[&str] = &[
    "代码",
    "bug",
    "测试",
    "编译",
    "运行",
    "部署",
    "依赖",
    "安装包",
    "code",
    "test",
    "build",
    "deploy",
    "dependency",
    "package",
    "library",
];

/// Adapter-specific activation terms.
const ADAPTER_CODEX: &[&str] = &["codex", "用codex", "让codex"];
const ADAPTER_CLAUDE: &[&str] = &["claude code", "claude", "用claude"];

/// Detect whether a user message is a coding-agent request.
pub fn detect_coding_intent(user_message: &str) -> CodingIntentDetection {
    let msg_lower = user_message.to_lowercase();

    // Check for high-confidence keywords first.
    for kw in CODING_KEYWORDS_HIGH {
        if msg_lower.contains(kw) {
            return CodingIntentDetection {
                is_coding_intent: true,
                confidence: "high".into(),
                preferred_adapter: detect_adapter_preference(&msg_lower),
                extracted_goal: Some(user_message.trim().to_string()),
                needs_clarification: false,
            };
        }
    }

    // Check medium-confidence keywords — need multiple signals.
    let medium_hits: Vec<&str> = CODING_KEYWORDS_MEDIUM
        .iter()
        .filter(|kw| msg_lower.contains(*kw))
        .copied()
        .collect();

    if medium_hits.len() >= 2 {
        return CodingIntentDetection {
            is_coding_intent: true,
            confidence: "medium".into(),
            preferred_adapter: detect_adapter_preference(&msg_lower),
            extracted_goal: Some(user_message.trim().to_string()),
            needs_clarification: true, // Medium confidence → ask clarifying question
        };
    }

    // Check adapter mentions even without coding keywords.
    if ADAPTER_CODEX.iter().any(|k| msg_lower.contains(k))
        || ADAPTER_CLAUDE.iter().any(|k| msg_lower.contains(k))
    {
        return CodingIntentDetection {
            is_coding_intent: true,
            confidence: "high".into(),
            preferred_adapter: detect_adapter_preference(&msg_lower),
            extracted_goal: Some(user_message.trim().to_string()),
            needs_clarification: true, // Mentioned a tool but may just be asking about it
        };
    }

    // No coding intent detected.
    CodingIntentDetection {
        is_coding_intent: false,
        confidence: "none".into(),
        preferred_adapter: None,
        extracted_goal: None,
        needs_clarification: false,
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
    fn detects_coding_intent_fix_bug() {
        let det = detect_coding_intent("帮我修复这个bug，stream.rs 里的问题");
        assert!(det.is_coding_intent);
        assert_eq!(det.confidence, "high");
    }

    #[test]
    fn detects_coding_intent_refactor() {
        let det = detect_coding_intent("refactor the chat_runner to use channels");
        assert!(det.is_coding_intent);
        assert_eq!(det.confidence, "high");
    }

    #[test]
    fn detects_coding_intent_codex_mention() {
        let det = detect_coding_intent("你能用codex帮我改一下代码吗");
        assert!(det.is_coding_intent);
        assert_eq!(det.preferred_adapter.as_deref(), Some("codex"));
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

    #[test]
    fn single_vague_keyword_is_not_coding_intent() {
        // "代码" alone is not enough — needs at least 2 medium keywords.
        let det = detect_coding_intent("你喜欢写代码吗");
        assert!(!det.is_coding_intent);
    }
}
