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

    #[test]
    fn action_id_construction() {
        let id = ActionId::new("vote_001");
        assert_eq!(id.as_str(), "vote_001");
        assert_eq!(id.to_string(), "action:vote_001");
    }

    #[test]
    fn action_schema_construction() {
        let schema = ActionSchema::new(
            "submit_vote",
            "Submit a vote",
            serde_json::json!({
                "type": "object",
                "properties": {
                    "target": { "type": "string" }
                }
            }),
        );
        assert_eq!(schema.id, "submit_vote");
        assert!(schema.payload_schema.is_object());
    }

    #[test]
    fn action_window_allows_participant() {
        let alice = ParticipantId::new("alice");
        let bob = ParticipantId::new("bob");
        let window = ActionWindow::new(
            "window_1",
            WindowMode::Sequential,
            vec![alice.clone()],
            vec!["submit_vote".into()],
        );
        assert!(window.allows_participant(&alice));
        assert!(!window.allows_participant(&bob));
        assert!(window.allows_schema("submit_vote"));
        assert!(!window.allows_schema("cast_spell"));
    }

    #[test]
    fn action_intent_construction() {
        let intent = ActionIntent::new(
            "submit_vote",
            ParticipantId::new("alice"),
            serde_json::json!({"target": "bob"}),
        );
        assert_eq!(intent.schema_id, "submit_vote");
        assert_eq!(intent.actor.as_str(), "alice");
        assert!(intent.action_id.is_none());
        assert!(intent.correlation_id.is_none());
        assert!(intent.expected_state_hash.is_none());
    }

    #[test]
    fn action_intent_retry_contract() {
        let intent = ActionIntent::new("move", "alice", serde_json::json!({}))
            .with_action_id("client_action_1")
            .with_expected_state_hash("state_1");
        assert_eq!(
            intent.action_id.as_ref().unwrap().as_str(),
            "client_action_1"
        );
        assert_eq!(intent.expected_state_hash.as_deref(), Some("state_1"));
    }

    #[test]
    fn action_schema_declares_visibility_and_randomness() {
        let schema = ActionSchema::new("roll", "Roll", serde_json::json!({}))
            .with_visibility(VisibilityScope::Participant(ParticipantId::new("alice")))
            .with_random_requests(vec![RandomRequest::Integer {
                name: "d6".into(),
                max: 6,
            }]);
        assert!(matches!(
            schema.visibility,
            VisibilityScope::Participant(ref id) if id.as_str() == "alice"
        ));
        assert_eq!(schema.random_requests.len(), 1);
    }

    #[test]
    fn validated_action_construction() {
        let intent = ActionIntent::new("move", "player_1", serde_json::json!({"x": 5, "y": 3}));
        let action = ValidatedAction::new("act_001", intent, "window_1", LogicalTime::new(42))
            .with_random_results(vec![RandomResult::new("dice_roll", serde_json::json!(7))]);

        assert_eq!(action.id.as_str(), "act_001");
        assert_eq!(action.logical_time, LogicalTime::new(42));
        assert_eq!(action.random_results.len(), 1);
        assert_eq!(action.random_results[0].name, "dice_roll");
    }

    #[test]
    fn window_mode_serialization() {
        let modes = vec![
            WindowMode::Sequential,
            WindowMode::SimultaneousSealed,
            WindowMode::Reaction,
        ];
        for mode in &modes {
            let json = serde_json::to_string(mode).unwrap();
            let back: WindowMode = serde_json::from_str(&json).unwrap();
            assert_eq!(*mode, back);
        }
    }

    #[test]
    fn deadline_policy_serialization() {
        let policies = vec![
            DeadlinePolicy::None,
            DeadlinePolicy::AutoPass,
            DeadlinePolicy::DeclaredDefault,
            DeadlinePolicy::ControllerChoice,
            DeadlinePolicy::Forfeit,
            DeadlinePolicy::Custom("reroll".into()),
        ];
        for policy in &policies {
            let json = serde_json::to_string(policy).unwrap();
            let back: DeadlinePolicy = serde_json::from_str(&json).unwrap();
            assert_eq!(*policy, back);
        }
    }

    #[test]
    fn window_change_kind_serialization() {
        let open = ActionWindowChange::new("w1", WindowChangeKind::Open);
        let close = ActionWindowChange::new("w2", WindowChangeKind::Close);
        let update = ActionWindowChange::new(
            "w3",
            WindowChangeKind::Update(serde_json::json!({"deadline": "auto_pass"})),
        );

        assert_eq!(open.window_id.as_str(), "w1");
        assert_eq!(close.change_name(), "close");
        assert!(matches!(update.change, WindowChangeKind::Update(_)));
    }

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
