//! Typed per-turn dialogue capability policy.
//!
//! This module is the contract surface for Step 2 of
//! `Docs/programs/PROACTIVE_PERCEPTION_AND_TOPIC_RESEARCH_PLAN.md`. It
//! defines the typed `DialogueTurnContext` and a pure intersection
//! function that the dialogue service uses to narrow the governed tool
//! schemas for a single turn.
//!
//! Policy rule (must never be violated): the turn policy can only
//! *reduce* capability exposure. It intersects the already-built tool
//! schemas (which are the result of `registered ∩ descriptor.agent_usable
//! ∩ AgentProfile.allowed_capabilities ∩ runtime authorization`) with the
//! turn's `allowed_capabilities`. It must never add a capability that
//! profile/runtime governance would otherwise reject.
//!
//! Tool budgets (`max_tool_calls`) are enforced by the chat-runner loop,
//! not by prompt wording alone. The required-first-tool contract is
//! recorded as an auditable outcome so callers can report a truthful
//! degraded result instead of claiming fresh information.

use serde::{Deserialize, Serialize};

use crate::infra::loader::config::ProactiveTopicResearchConfig;

/// Origin of a dialogue turn. Drives tool policy and follow-up routing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DialogueTurnOrigin {
    /// A direct, user-initiated message. Existing profile-driven tool
    /// behavior is unchanged when this origin carries no turn policy.
    Direct,
    /// A timed proactive roast turn. Exposes zero web/file/system tools.
    TimedRoast,
    /// An idle proactive greeting turn. Never uses web research.
    IdleGreeting,
    /// A context-planned idle follow-up or topic; tools remain per-turn narrowed.
    IdleReflection,
    /// A LifeIntent-driven proactive topic turn. Eligible for bounded
    /// proactive web research when the user has enabled it.
    LifeIntent,
    /// A vision-analysis follow-up turn (manual or proactive).
    Vision,
}

impl DialogueTurnOrigin {
    pub fn as_str(&self) -> &'static str {
        match self {
            DialogueTurnOrigin::Direct => "direct",
            DialogueTurnOrigin::TimedRoast => "timed_roast",
            DialogueTurnOrigin::IdleGreeting => "idle_greeting",
            DialogueTurnOrigin::IdleReflection => "idle_reflection",
            DialogueTurnOrigin::LifeIntent => "life_intent",
            DialogueTurnOrigin::Vision => "vision",
        }
    }

    /// Parse an origin from its snake_case wire form. Unknown values
    /// resolve to `Direct` so a malformed caller never widens policy.
    pub fn from_wire(value: &str) -> Self {
        match value {
            "timed_roast" => DialogueTurnOrigin::TimedRoast,
            "idle_greeting" => DialogueTurnOrigin::IdleGreeting,
            "idle_reflection" => DialogueTurnOrigin::IdleReflection,
            "life_intent" => DialogueTurnOrigin::LifeIntent,
            "vision" => DialogueTurnOrigin::Vision,
            _ => DialogueTurnOrigin::Direct,
        }
    }
}

/// Per-turn tool exposure policy. All fields are *narrowing* only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DialogueTurnToolPolicy {
    /// Capability allow-list for this turn. A tool schema is kept only if
    /// its capability id (or short name) is in this list. Empty list
    /// means "no tools for this turn".
    pub allowed_capabilities: Vec<String>,
    /// Hard upper bound on tool calls the chat-runner may execute for
    /// this turn. Enforced in code, not by prompt wording.
    pub max_tool_calls: u32,
    /// When set, the turn is expected to execute this capability id (for
    /// example `capability.web_search`) before drafting its answer. The
    /// outcome is recorded as `RequiredUsed` or `RequiredDegraded` so the
    /// caller can report a truthful result when the provider rejects a
    /// forced tool choice or the search backend is unavailable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub require_first_tool: Option<String>,
}

impl DialogueTurnToolPolicy {
    /// A policy that disables every tool for the turn and forbids any
    /// tool call. Used for `TimedRoast` and any turn that must not reach
    /// web/file/system capabilities.
    pub fn no_tools() -> Self {
        Self {
            allowed_capabilities: Vec::new(),
            max_tool_calls: 0,
            require_first_tool: None,
        }
    }

    /// Build the bounded proactive-research policy from the durable
    /// research configuration. `search_only` allows only
    /// `capability.web_search`; `search_and_read` allows that plus
    /// `capability.read_web_page`. The budget is the resolved, clamped
    /// per-turn budget from the config.
    pub fn for_proactive_research(config: &ProactiveTopicResearchConfig) -> Option<Self> {
        match config.effective_mode() {
            "off" => None,
            "search_only" => Some(Self {
                allowed_capabilities: vec!["capability.web_search".into()],
                max_tool_calls: config.effective_max_tool_calls(),
                require_first_tool: Some("capability.web_search".into()),
            }),
            "search_and_read" => Some(Self {
                allowed_capabilities: vec![
                    "capability.web_search".into(),
                    "capability.read_web_page".into(),
                ],
                max_tool_calls: config.effective_max_tool_calls(),
                require_first_tool: Some("capability.web_search".into()),
            }),
            _ => None,
        }
    }
}

/// Typed context carried through a single dialogue turn.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DialogueTurnContext {
    pub origin: DialogueTurnOrigin,
    /// For `LifeIntent` turns, the kind of intent driving the turn
    /// (for example `ask_question`). Used for eligibility filtering and
    /// audit; not used to widen capability exposure.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proactive_kind: Option<String>,
    /// Optional narrowing tool policy. `None` means "use existing
    /// profile-driven tool behavior unchanged" (direct dialogue).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_policy: Option<DialogueTurnToolPolicy>,
    /// Optional role-play context. This is state/input metadata only; it never
    /// widens the governed capability set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rp: Option<crate::domain::rp::RpTurnContext>,
}

impl DialogueTurnContext {
    /// A direct-user context with no turn policy: existing behavior.
    pub fn direct() -> Self {
        Self {
            origin: DialogueTurnOrigin::Direct,
            proactive_kind: None,
            tool_policy: None,
            rp: None,
        }
    }

    /// A visual-roast turn: every tool is disabled.
    pub fn timed_roast() -> Self {
        Self {
            origin: DialogueTurnOrigin::TimedRoast,
            proactive_kind: None,
            tool_policy: Some(DialogueTurnToolPolicy::no_tools()),
            rp: None,
        }
    }

    /// Parse a typed `DialogueTurnContext` from a `dialogue_send_text`
    /// command payload's optional `turn_context` field.
    ///
    /// When the payload carries no `turn_context` (a direct user turn),
    /// this returns a `direct()` context so existing profile-driven tool
    /// behavior is unchanged. Once a caller supplies `turn_context`, typed
    /// policy and RP fields fail closed instead of silently degrading to the
    /// more privileged direct-companion surface.
    pub fn from_command_payload(payload: &serde_json::Value) -> crate::Result<Self> {
        let Some(ctx_value) = payload.get("turn_context") else {
            return Ok(Self::direct());
        };
        let ctx_object = ctx_value
            .as_object()
            .ok_or_else(|| crate::AppError::Parse("turn_context must be an object".into()))?;
        let origin = ctx_value
            .get("origin")
            .and_then(serde_json::Value::as_str)
            .map(DialogueTurnOrigin::from_wire)
            .unwrap_or(DialogueTurnOrigin::Direct);
        let proactive_kind = ctx_value
            .get("proactive_kind")
            .and_then(serde_json::Value::as_str)
            .map(|s| s.to_string());
        let tool_policy = match ctx_object.get("tool_policy") {
            Some(value) => Some(
                serde_json::from_value::<DialogueTurnToolPolicy>(value.clone()).map_err(
                    |error| {
                        crate::AppError::Parse(format!(
                            "turn_context.tool_policy is invalid: {error}"
                        ))
                    },
                )?,
            ),
            None => None,
        };
        let rp = match ctx_object.get("rp") {
            Some(value) => {
                let object = value.as_object().ok_or_else(|| {
                    crate::AppError::Parse("turn_context.rp must be an object".into())
                })?;
                let session_id = object
                    .get("sessionId")
                    .and_then(serde_json::Value::as_str)
                    .filter(|value| crate::interface::is_canonical_route_id(value))
                    .ok_or_else(|| {
                        crate::AppError::Parse(
                            "turn_context.rp.sessionId must be an explicit non-empty id".into(),
                        )
                    })?;
                let mode = object
                    .get("mode")
                    .and_then(serde_json::Value::as_str)
                    .filter(|mode| matches!(*mode, "companion" | "roleplay"))
                    .ok_or_else(|| {
                        crate::AppError::Parse(
                            "turn_context.rp.mode must be explicitly companion or roleplay".into(),
                        )
                    })?;
                let parsed =
                    serde_json::from_value::<crate::domain::rp::RpTurnContext>(value.clone())
                        .map_err(|error| {
                            crate::AppError::Parse(format!("turn_context.rp is invalid: {error}"))
                        })?;
                debug_assert_eq!(parsed.session_id, session_id);
                debug_assert_eq!(
                    parsed.mode,
                    if mode == "roleplay" {
                        crate::domain::rp::RpMode::Roleplay
                    } else {
                        crate::domain::rp::RpMode::Companion
                    }
                );
                Some(parsed)
            }
            None => None,
        };
        Ok(Self {
            origin,
            proactive_kind,
            tool_policy,
            rp,
        })
    }
}

/// Auditable outcome of a required-first-tool contract.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RequiredToolOutcome {
    /// No required-first-tool was set for the turn.
    NotRequired,
    /// A required tool was set and at least one matching tool succeeded.
    RequiredUsed,
    /// A required tool was set but the turn did not execute it (provider
    /// rejected forced tool choice, search backend unavailable, budget
    /// reached, etc.). Callers must report a truthful degraded result.
    RequiredDegraded,
}

/// Normalize a tool schema's function name to its full capability id.
///
/// Tool schemas use the short name (with the `capability.` prefix
/// stripped) as the function name; the turn policy allow-list uses full
/// capability ids. This helper accepts either form when matching.
fn tool_capability_id(tool: &serde_json::Value) -> Option<String> {
    let name = tool.get("function")?.get("name")?.as_str()?;
    if name.starts_with("capability.") {
        Some(name.to_string())
    } else {
        Some(format!("capability.{name}"))
    }
}

/// Intersect an already-governed tool list with the turn allow-list.
///
/// The input `tools` are assumed to already be the intersection of
/// `registered ∩ descriptor.agent_usable ∩ profile.allowed_capabilities
/// ∩ runtime authorization`. This function may only *remove* entries;
/// it never adds a tool that governance would otherwise reject.
///
/// Returns the narrowed tool slice (a sub-slice reference into the
/// input, to avoid cloning) plus the indices that survived, so callers
/// can re-slice the original `Vec` without reallocation.
pub fn intersect_tools_with_policy<'a>(
    tools: &'a [serde_json::Value],
    policy: Option<&DialogueTurnToolPolicy>,
) -> Vec<&'a serde_json::Value> {
    let Some(policy) = policy else {
        // No turn policy → keep every governed tool unchanged.
        return tools.iter().collect();
    };
    if policy.allowed_capabilities.is_empty() {
        // Empty allow-list = no tools for this turn.
        return Vec::new();
    }
    tools
        .iter()
        .filter(|tool| match tool_capability_id(tool) {
            Some(id) => policy.allowed_capabilities.iter().any(|allowed| {
                // Match on full id or short name for robustness.
                allowed == &id
                    || allowed
                        .strip_prefix("capability.")
                        .map(|short| id == format!("capability.{short}"))
                        .unwrap_or(false)
            }),
            None => false,
        })
        .collect()
}

/// Resolve the required-first-tool outcome after the planning loop.
///
/// `executed_tool_capability_ids` is the list of capability ids (full or
/// short form) whose chat-runner dispatch returned a usable result.
pub fn resolve_required_tool_outcome(
    policy: Option<&DialogueTurnToolPolicy>,
    executed_tool_capability_ids: &[String],
) -> RequiredToolOutcome {
    let Some(policy) = policy else {
        return RequiredToolOutcome::NotRequired;
    };
    let Some(required) = policy.require_first_tool.as_deref() else {
        return RequiredToolOutcome::NotRequired;
    };
    let required_full = if required.starts_with("capability.") {
        required.to_string()
    } else {
        format!("capability.{required}")
    };
    let executed_any = executed_tool_capability_ids.iter().any(|executed| {
        let executed_full = if executed.starts_with("capability.") {
            executed.clone()
        } else {
            format!("capability.{executed}")
        };
        executed_full == required_full
    });
    if executed_any {
        RequiredToolOutcome::RequiredUsed
    } else {
        RequiredToolOutcome::RequiredDegraded
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tool_schema(capability_id: &str) -> serde_json::Value {
        let short = capability_id
            .strip_prefix("capability.")
            .unwrap_or(capability_id);
        serde_json::json!({
            "type": "function",
            "function": { "name": short }
        })
    }

    fn governed_tools() -> Vec<serde_json::Value> {
        vec![
            tool_schema("capability.world_book_search"),
            tool_schema("capability.web_search"),
            tool_schema("capability.read_web_page"),
            tool_schema("capability.read_file"),
            tool_schema("capability.set_system_volume"),
        ]
    }

    #[test]
    fn origin_round_trips_through_wire() {
        for origin in [
            DialogueTurnOrigin::Direct,
            DialogueTurnOrigin::TimedRoast,
            DialogueTurnOrigin::IdleGreeting,
            DialogueTurnOrigin::IdleReflection,
            DialogueTurnOrigin::LifeIntent,
            DialogueTurnOrigin::Vision,
        ] {
            let s = serde_json::to_string(&origin).unwrap();
            let back: DialogueTurnOrigin = serde_json::from_str(&s).unwrap();
            assert_eq!(origin, back);
            assert_eq!(DialogueTurnOrigin::from_wire(origin.as_str()), origin);
        }
    }

    #[test]
    fn search_only_policy_exposes_only_web_search() {
        let tools = governed_tools();
        let config = ProactiveTopicResearchConfig {
            mode: "search_only".into(),
            max_tool_calls: 1,
        };
        let policy = DialogueTurnToolPolicy::for_proactive_research(&config).unwrap();
        let narrowed = intersect_tools_with_policy(&tools, Some(&policy));
        let names: Vec<&str> = narrowed
            .iter()
            .map(|t| t["function"]["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, vec!["web_search"]);
        assert_eq!(policy.max_tool_calls, 1);
    }

    #[test]
    fn timed_roast_context_exposes_zero_web_file_system_tools() {
        let tools = governed_tools();
        let ctx = DialogueTurnContext::timed_roast();
        let narrowed = intersect_tools_with_policy(&tools, ctx.tool_policy.as_ref());
        assert!(narrowed.is_empty());
    }

    #[test]
    fn required_search_executed_reports_required_used() {
        let policy =
            DialogueTurnToolPolicy::for_proactive_research(&ProactiveTopicResearchConfig {
                mode: "search_only".into(),
                max_tool_calls: 1,
            })
            .unwrap();
        assert_eq!(
            resolve_required_tool_outcome(Some(&policy), &["capability.web_search".into()],),
            RequiredToolOutcome::RequiredUsed
        );
        // Short-name form must also match.
        assert_eq!(
            resolve_required_tool_outcome(Some(&policy), &["web_search".into()]),
            RequiredToolOutcome::RequiredUsed
        );
    }

    // ── Command-payload parsing (Step 5 dialogue wiring) ──────────────

    #[test]
    fn from_command_payload_rejects_ambiguous_rp_authority() {
        for rp in [
            serde_json::Value::Null,
            serde_json::json!({ "sessionId": "roleplay.default" }),
            serde_json::json!({ "sessionId": "roleplay.default", "mode": "rp" }),
            serde_json::json!({ "sessionId": " roleplay.default ", "mode": "roleplay" }),
            serde_json::json!({
                "sessionId": "roleplay.default",
                "mode": "roleplay",
                "director": { "allowUserActions": true }
            }),
        ] {
            let payload = serde_json::json!({
                "turn_context": {
                    "origin": "direct",
                    "rp": rp,
                }
            });
            assert!(
                DialogueTurnContext::from_command_payload(&payload).is_err(),
                "malformed RP authority must fail closed: {payload}"
            );
        }
    }

    #[test]
    fn from_command_payload_accepts_explicit_roleplay_surface() {
        let payload = serde_json::json!({
            "turn_context": {
                "origin": "direct",
                "rp": {
                    "sessionId": "roleplay.default",
                    "mode": "roleplay"
                }
            }
        });
        let context = DialogueTurnContext::from_command_payload(&payload).unwrap();
        let rp = context.rp.expect("explicit RP context");
        assert_eq!(rp.session_id, "roleplay.default");
        assert_eq!(rp.mode, crate::domain::rp::RpMode::Roleplay);
    }

}
