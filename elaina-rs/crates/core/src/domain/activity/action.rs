use serde::{Deserialize, Serialize};
use std::fmt;

use super::participant::{ParticipantId, VisibilityScope};
use super::time::LogicalTime;

// ---------------------------------------------------------------------------
// Identity
// ---------------------------------------------------------------------------

/// Unique identifier for an action within an Activity instance.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ActionId(pub String);

impl ActionId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ActionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "action:{}", self.0)
    }
}

impl From<String> for ActionId {
    fn from(s: String) -> Self {
        Self(s)
    }
}

impl<'a> From<&'a str> for ActionId {
    fn from(s: &'a str) -> Self {
        Self(s.to_string())
    }
}

// ---------------------------------------------------------------------------
// Action schema
// ---------------------------------------------------------------------------

/// A typed action schema declared by a cartridge.
///
/// Every executable action must conform to a declared `ActionSchema`.
/// Buttons, renderers, natural-language input, LLM controllers, and GOD
/// extensions all converge on structured intents matching these schemas.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActionSchema {
    /// Machine-readable schema identifier (e.g., "submit_vote", "cast_spell").
    pub id: String,
    /// Human-readable description.
    pub description: String,
    /// JSON Schema describing the expected payload shape.
    pub payload_schema: serde_json::Value,
    /// Visibility of the action envelope itself. Secret actions must not expose
    /// their schema or actor through participant projections.
    #[serde(default)]
    pub visibility: VisibilityScope,
    /// Named random inputs that Stardust must commit before the cartridge
    /// transition executes.
    #[serde(default)]
    pub random_requests: Vec<RandomRequest>,
}

impl ActionSchema {
    pub fn new(
        id: impl Into<String>,
        description: impl Into<String>,
        payload_schema: serde_json::Value,
    ) -> Self {
        Self {
            id: id.into(),
            description: description.into(),
            payload_schema,
            visibility: VisibilityScope::Public,
            random_requests: Vec::new(),
        }
    }

    pub fn with_visibility(mut self, visibility: VisibilityScope) -> Self {
        self.visibility = visibility;
        self
    }

    pub fn with_random_requests(mut self, requests: Vec<RandomRequest>) -> Self {
        self.random_requests = requests;
        self
    }
}

// ---------------------------------------------------------------------------
// Action windows
// ---------------------------------------------------------------------------

/// The mode of an action window.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum WindowMode {
    /// Participants act one at a time in a defined order.
    Sequential,
    /// All participants submit sealed actions simultaneously, then
    /// all are revealed and resolved together.
    SimultaneousSealed,
    /// A reaction window opens after an event for rapid responses.
    Reaction,
}

/// What happens when a window deadline expires.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DeadlinePolicy {
    /// No deadline — the window stays open indefinitely.
    None,
    /// The participant automatically passes (no action submitted).
    AutoPass,
    /// A cartridge-declared default action is taken.
    DeclaredDefault,
    /// The controller may choose to act or pass.
    ControllerChoice,
    /// The participant forfeits (may have game consequences).
    Forfeit,
    /// A cartridge-defined custom timeout policy.
    Custom(String),
}

/// An action window defines when and how participants may act.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActionWindow {
    pub id: super::ActionWindowId,
    pub mode: WindowMode,
    /// Which participants may act in this window.
    pub participants: Vec<ParticipantId>,
    /// How the window deadline is handled.
    pub deadline: DeadlinePolicy,
    /// Which schema IDs are allowed in this window.
    pub allowed_schemas: Vec<String>,
}

impl ActionWindow {
    pub fn new(
        id: impl Into<super::ActionWindowId>,
        mode: WindowMode,
        participants: Vec<ParticipantId>,
        allowed_schemas: Vec<String>,
    ) -> Self {
        Self {
            id: id.into(),
            mode,
            participants,
            deadline: DeadlinePolicy::None,
            allowed_schemas,
        }
    }

    pub fn with_deadline(mut self, policy: DeadlinePolicy) -> Self {
        self.deadline = policy;
        self
    }

    /// Returns true if the given participant is allowed to act in this window.
    pub fn allows_participant(&self, participant: &ParticipantId) -> bool {
        self.participants.contains(participant)
    }

    /// Returns true if the given schema is allowed in this window.
    pub fn allows_schema(&self, schema_id: &str) -> bool {
        self.allowed_schemas.iter().any(|s| s == schema_id)
    }
}

// ---------------------------------------------------------------------------
// Action intent and validated action
// ---------------------------------------------------------------------------

/// A submitted intent to perform an action.
///
/// Intents come from human UI, LLM parsing, or GOD commands. They are
/// validated by the cartridge before becoming a `ValidatedAction`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActionIntent {
    /// Stable client-generated identity used for idempotent retries.
    #[serde(default)]
    pub action_id: Option<ActionId>,
    /// The schema this intent targets.
    pub schema_id: String,
    /// Who submitted the intent.
    pub actor: ParticipantId,
    /// The structured payload matching the schema.
    pub payload: serde_json::Value,
    /// Optional correlation ID for cross-stream tracing.
    #[serde(default)]
    pub correlation_id: Option<super::CorrelationId>,
    /// State hash observed by the submitter. A mismatch rejects stale actions.
    #[serde(default)]
    pub expected_state_hash: Option<String>,
}

impl ActionIntent {
    pub fn new(
        schema_id: impl Into<String>,
        actor: impl Into<ParticipantId>,
        payload: serde_json::Value,
    ) -> Self {
        Self {
            action_id: None,
            schema_id: schema_id.into(),
            actor: actor.into(),
            payload,
            correlation_id: None,
            expected_state_hash: None,
        }
    }

    pub fn with_action_id(mut self, action_id: impl Into<ActionId>) -> Self {
        self.action_id = Some(action_id.into());
        self
    }

    pub fn with_correlation(mut self, cid: super::CorrelationId) -> Self {
        self.correlation_id = Some(cid);
        self
    }

    pub fn with_expected_state_hash(mut self, hash: impl Into<String>) -> Self {
        self.expected_state_hash = Some(hash.into());
        self
    }
}

/// A governed random input declared by an action schema.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RandomRequest {
    Integer { name: String, max: u64 },
    Permutation { name: String, size: usize },
}

/// A named random result supplied by Stardust during an action transition.
///
/// Cartridges request randomness by name; Stardust provides the values.
/// Cartridges never generate randomness directly.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RandomResult {
    pub name: String,
    pub value: serde_json::Value,
}

impl RandomResult {
    pub fn new(name: impl Into<String>, value: serde_json::Value) -> Self {
        Self {
            name: name.into(),
            value,
        }
    }
}

/// A fully validated action ready for execution.
///
/// Once an intent passes cartridge validation, it becomes a `ValidatedAction`
/// with a unique ID, assigned window, logical time, and any random inputs.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ValidatedAction {
    pub id: ActionId,
    pub intent: ActionIntent,
    pub window_id: super::ActionWindowId,
    pub logical_time: LogicalTime,
    pub random_results: Vec<RandomResult>,
}

impl ValidatedAction {
    pub fn new(
        id: impl Into<ActionId>,
        intent: ActionIntent,
        window_id: impl Into<super::ActionWindowId>,
        logical_time: LogicalTime,
    ) -> Self {
        Self {
            id: id.into(),
            intent,
            window_id: window_id.into(),
            logical_time,
            random_results: Vec::new(),
        }
    }

    pub fn with_random_results(mut self, results: Vec<RandomResult>) -> Self {
        self.random_results = results;
        self
    }
}

// ---------------------------------------------------------------------------
// Window change
// ---------------------------------------------------------------------------

/// Describes a change to an action window resulting from a transition.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActionWindowChange {
    pub window_id: super::ActionWindowId,
    pub change: WindowChangeKind,
}

impl ActionWindowChange {
    pub fn new(window_id: impl Into<super::ActionWindowId>, change: WindowChangeKind) -> Self {
        Self {
            window_id: window_id.into(),
            change,
        }
    }
}

/// The kind of window change during a transition.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WindowChangeKind {
    /// A new window opens.
    Open,
    /// An existing window closes.
    Close,
    /// An existing window is updated with new parameters.
    Update(serde_json::Value),
}

#[cfg(test)]
mod tests {
    use super::*;

    impl ActionWindowChange {
        fn change_name(&self) -> &'static str {
            match self.change {
                WindowChangeKind::Open => "open",
                WindowChangeKind::Close => "close",
                WindowChangeKind::Update(_) => "update",
            }
        }
    }
}
