use serde::{Deserialize, Serialize};
use std::fmt;

use super::action::{
    ActionSchema, ActionWindow, ActionWindowChange, RandomResult, ValidatedAction,
};
use super::fault::FaultContext;
use super::participant::{MembershipPolicy, ParticipantId, TeamId, VisibilityScope};
use super::time::LogicalTime;
use super::{CorrelationId, EffectId};

// ---------------------------------------------------------------------------
// Cartridge version identity
// ---------------------------------------------------------------------------

/// Identifier for a game cartridge.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CartridgeId(pub String);

impl CartridgeId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for CartridgeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "cartridge:{}", self.0)
    }
}

impl From<String> for CartridgeId {
    fn from(s: String) -> Self {
        Self(s)
    }
}

impl<'a> From<&'a str> for CartridgeId {
    fn from(s: &'a str) -> Self {
        Self(s.to_string())
    }
}

/// The version of the ruleset a cartridge implements.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RulesetVersion(pub String);

impl RulesetVersion {
    pub fn new(v: impl Into<String>) -> Self {
        Self(v.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for RulesetVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ruleset:{}", self.0)
    }
}

impl From<String> for RulesetVersion {
    fn from(s: String) -> Self {
        Self(s)
    }
}

impl<'a> From<&'a str> for RulesetVersion {
    fn from(s: &'a str) -> Self {
        Self(s.to_string())
    }
}

/// The version of the state schema for serialization compatibility.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StateSchemaVersion(pub String);

impl StateSchemaVersion {
    pub fn new(v: impl Into<String>) -> Self {
        Self(v.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for StateSchemaVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "state-schema:{}", self.0)
    }
}

impl From<String> for StateSchemaVersion {
    fn from(s: String) -> Self {
        Self(s)
    }
}

impl<'a> From<&'a str> for StateSchemaVersion {
    fn from(s: &'a str) -> Self {
        Self(s.to_string())
    }
}

// ---------------------------------------------------------------------------
// State envelope — opaque cartridge state at framework boundaries
// ---------------------------------------------------------------------------

/// Opaque, versioned, deterministically serialized cartridge state.
///
/// At framework boundaries, cartridge state is always wrapped in a
/// `StateEnvelope`. The framework stores the envelope and verifies the
/// `content_hash` but never interprets the game-specific payload fields.
///
/// Each envelope carries the cartridge identity, ruleset and schema
/// versions, the opaque payload, and a deterministic content hash.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StateEnvelope {
    pub cartridge_id: CartridgeId,
    pub ruleset_version: RulesetVersion,
    pub state_schema_version: StateSchemaVersion,
    /// Opaque cartridge-specific state. The framework never inspects this.
    pub payload: serde_json::Value,
    /// Deterministic content hash of the envelope fields (excluding this field).
    pub content_hash: String,
}

impl StateEnvelope {
    pub fn new(cartridge_id: impl Into<CartridgeId>, payload: serde_json::Value) -> Self {
        let cartridge_id = cartridge_id.into();
        let mut envelope = Self {
            cartridge_id,
            ruleset_version: RulesetVersion::new("0.1.0"),
            state_schema_version: StateSchemaVersion::new("0.1.0"),
            payload,
            content_hash: String::new(),
        };
        envelope.content_hash = envelope.compute_hash();
        envelope
    }

    pub fn with_versions(
        mut self,
        ruleset: impl Into<RulesetVersion>,
        schema: impl Into<StateSchemaVersion>,
    ) -> Self {
        self.ruleset_version = ruleset.into();
        self.state_schema_version = schema.into();
        self.content_hash = self.compute_hash();
        self
    }

    /// Compute the deterministic content hash of this envelope.
    ///
    /// Uses SHA-256 of the canonical JSON serialization of all fields
    /// except `content_hash` itself.
    fn compute_hash(&self) -> String {
        use sha2::{Digest, Sha256};

        let canonical = serde_json::to_string(&serde_json::json!({
            "cartridge_id": self.cartridge_id.as_str(),
            "ruleset_version": self.ruleset_version.as_str(),
            "state_schema_version": self.state_schema_version.as_str(),
            "payload": self.payload,
        }))
        .unwrap_or_default();

        let hash = Sha256::digest(canonical.as_bytes());
        format!("{:X}", hash)
    }

    /// Verify that the stored content hash matches the computed hash.
    pub fn verify_hash(&self) -> bool {
        self.content_hash == self.compute_hash()
    }
}

/// Serialize a `serde_json::Value` to canonical JSON bytes for hashing.
///
/// Canonical output uses sorted map keys, no whitespace, and a fixed
/// numeric representation to ensure determinism.
pub fn to_canonical_json(value: &serde_json::Value) -> Vec<u8> {
    canonicalize(value).into_bytes()
}

fn canonicalize(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            let items: Vec<String> = keys
                .iter()
                .map(|k| format!("\"{}\":{}", k, canonicalize(&map[*k])))
                .collect();
            format!("{{{}}}", items.join(","))
        }
        serde_json::Value::Array(items) => {
            let items: Vec<String> = items.iter().map(canonicalize).collect();
            format!("[{}]", items.join(","))
        }
        serde_json::Value::String(s) => {
            // Escape the string for JSON
            let escaped = serde_json::to_string(s).unwrap_or_else(|_| format!("\"{}\"", s));
            escaped
        }
        serde_json::Value::Number(n) => n.to_string(),
        serde_json::Value::Bool(b) => b.to_string(),
        serde_json::Value::Null => "null".to_string(),
    }
}

// ---------------------------------------------------------------------------
// Terminal result
// ---------------------------------------------------------------------------

/// The terminal result of an Activity instance.
///
/// When a cartridge determines that the game has ended, it produces a
/// `TerminalResult` which is recorded in the event log and freezes rule
/// state on the main branch.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TerminalResult {
    /// Short outcome identifier (e.g., "wolves_win", "humans_win", "draw").
    pub outcome: String,
    /// Human-readable summary of the terminal state.
    pub summary: String,
    /// Detailed structured outcome data.
    pub details: serde_json::Value,
    /// If true, this result is the definitive terminal outcome.
    /// If false, the result may be provisional (e.g., subject to review).
    pub is_definitive: bool,
}

impl TerminalResult {
    pub fn new(
        outcome: impl Into<String>,
        summary: impl Into<String>,
        details: serde_json::Value,
    ) -> Self {
        Self {
            outcome: outcome.into(),
            summary: summary.into(),
            details,
            is_definitive: true,
        }
    }

    pub fn provisional(mut self) -> Self {
        self.is_definitive = false;
        self
    }
}

// ---------------------------------------------------------------------------
// Capability declaration
// ---------------------------------------------------------------------------

/// A capability that a cartridge may require or optionally use.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CapabilityDeclaration {
    /// The capability identifier (e.g., "llm.narration", "random.dice").
    pub id: String,
    /// If true, the capability is required — the Activity pauses if unavailable.
    pub required: bool,
    /// Human-readable description of how the capability is used.
    pub description: String,
}

impl CapabilityDeclaration {
    pub fn new(id: impl Into<String>, required: bool, description: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            required,
            description: description.into(),
        }
    }
}

// ---------------------------------------------------------------------------
// Cartridge event and effect request
// ---------------------------------------------------------------------------

/// A cartridge-specific event produced during a transition.
///
/// Cartridge events are recorded in the Activity event log alongside
/// the framework event data. They carry visibility scope so that
/// different participants may see different cartridge events.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CartridgeEvent {
    pub kind: String,
    pub payload: serde_json::Value,
    pub visibility: VisibilityScope,
}

impl CartridgeEvent {
    pub fn new(
        kind: impl Into<String>,
        payload: serde_json::Value,
        visibility: VisibilityScope,
    ) -> Self {
        Self {
            kind: kind.into(),
            payload,
            visibility,
        }
    }
}

/// A request for an external effect, produced by a cartridge transition.
///
/// Effects are never invoked inside a pure rule transition. Instead,
/// the transition records `EffectRequest` values; the runtime processes
/// them asynchronously.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EffectRequest {
    pub id: EffectId,
    pub capability: String,
    pub payload: serde_json::Value,
    pub correlation_id: Option<CorrelationId>,
}

impl EffectRequest {
    pub fn new(
        id: impl Into<EffectId>,
        capability: impl Into<String>,
        payload: serde_json::Value,
    ) -> Self {
        Self {
            id: id.into(),
            capability: capability.into(),
            payload,
            correlation_id: None,
        }
    }

    pub fn with_correlation(mut self, cid: CorrelationId) -> Self {
        self.correlation_id = Some(cid);
        self
    }
}

// ---------------------------------------------------------------------------
// Transition input and output
// ---------------------------------------------------------------------------

/// The input to a cartridge rule transition.
///
/// A transition receives the validated action, current state envelope,
/// random results, and current logical time. It must be pure and
/// deterministic, with no access to LLM, network, filesystem, or wall clock.
#[derive(Debug, Clone)]
pub struct TransitionInput<'a> {
    pub action: &'a ValidatedAction,
    pub state: &'a StateEnvelope,
    pub random_results: &'a [RandomResult],
    pub logical_time: LogicalTime,
}

impl<'a> TransitionInput<'a> {
    pub fn new(
        action: &'a ValidatedAction,
        state: &'a StateEnvelope,
        random_results: &'a [RandomResult],
        logical_time: LogicalTime,
    ) -> Self {
        Self {
            action,
            state,
            random_results,
            logical_time,
        }
    }
}

/// The output of a cartridge rule transition.
///
/// A transition returns new state, cartridge events, window changes,
/// effect requests, and an optional terminal result.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransitionOutput {
    pub new_state: StateEnvelope,
    pub cartridge_events: Vec<CartridgeEvent>,
    pub window_changes: Vec<ActionWindowChange>,
    pub effect_requests: Vec<EffectRequest>,
    pub terminal_result: Option<TerminalResult>,
}

impl TransitionOutput {
    pub fn new(new_state: StateEnvelope) -> Self {
        Self {
            new_state,
            cartridge_events: Vec::new(),
            window_changes: Vec::new(),
            effect_requests: Vec::new(),
            terminal_result: None,
        }
    }

    pub fn with_events(mut self, events: Vec<CartridgeEvent>) -> Self {
        self.cartridge_events = events;
        self
    }

    pub fn with_window_changes(mut self, changes: Vec<ActionWindowChange>) -> Self {
        self.window_changes = changes;
        self
    }

    pub fn with_effects(mut self, effects: Vec<EffectRequest>) -> Self {
        self.effect_requests = effects;
        self
    }

    pub fn with_terminal(mut self, result: TerminalResult) -> Self {
        self.terminal_result = Some(result);
        self
    }
}

// ---------------------------------------------------------------------------
// Cartridge trait
// ---------------------------------------------------------------------------

/// A versioned, deterministic game cartridge.
///
/// Cartridges implement the rule semantics of a discrete-event game.
/// They must be pure and deterministic: `validate_action` and `apply`
/// cannot call LLMs, network, filesystem, wall clock, or random generators
/// directly. Random values are supplied by the framework via `RandomResult`.
///
/// The framework owns lifecycle, action validation against schemas,
/// idempotence, event persistence, replay, and checkpoint logic.
/// Cartridges own game-specific state, rules, and behavior.
pub trait Cartridge: Send + Sync {
    /// Unique identifier for this cartridge.
    fn cartridge_id(&self) -> CartridgeId;

    /// Current ruleset version.
    fn ruleset_version(&self) -> RulesetVersion;

    /// Current state schema version.
    fn state_schema_version(&self) -> StateSchemaVersion;

    /// Create the initial state envelope for a new Activity instance.
    fn initial_state(&self) -> StateEnvelope;

    /// Declare the action schemas this cartridge supports.
    fn action_schemas(&self) -> Vec<ActionSchema>;

    /// Declare the currently legal schemas for one participant.
    ///
    /// Cartridges with state-dependent targets or role-specific payloads
    /// override this method. Static cartridges inherit the complete schema
    /// catalog unchanged.
    fn action_schemas_for(
        &self,
        _participant: &ParticipantId,
        _state: &StateEnvelope,
    ) -> Vec<ActionSchema> {
        self.action_schemas()
    }

    /// Declare the participant membership policy.
    fn membership_policy(&self) -> MembershipPolicy;

    /// Declare the initial action windows.
    fn action_windows(&self) -> Vec<ActionWindow>;

    /// Declare action windows for the current authoritative state.
    ///
    /// Phase-based cartridges override this while simple cartridges can keep
    /// using their static declarations.
    fn action_windows_for_state(&self, _state: &StateEnvelope) -> Vec<ActionWindow> {
        self.action_windows()
    }

    /// Whether restart should reconstruct active windows directly from the
    /// final authoritative state instead of replaying historical window
    /// changes.
    fn reconstruct_windows_from_state(&self) -> bool {
        false
    }

    /// Declare every stable participant in the current Activity state.
    fn participants(&self, state: &StateEnvelope) -> Vec<ParticipantId> {
        let mut participants = Vec::new();
        for window in self.action_windows_for_state(state) {
            for participant in window.participants {
                if !participants.contains(&participant) {
                    participants.push(participant);
                }
            }
        }
        participants
    }

    /// Return participant-visible, presentation-ready turn status.
    ///
    /// The common runtime treats this as opaque renderer data. Cartridges own
    /// the wording and may derive it only from the supplied visible state.
    fn presentation_status(
        &self,
        _participant: &ParticipantId,
        _state: &StateEnvelope,
    ) -> serde_json::Value {
        serde_json::Value::Null
    }

    /// Return the teams visible to a participant for projection filtering.
    fn participant_teams(
        &self,
        _participant: &ParticipantId,
        _state: &StateEnvelope,
    ) -> Vec<TeamId> {
        Vec::new()
    }

    /// Build a participant-safe cartridge state projection.
    fn project_state(
        &self,
        _participant: &ParticipantId,
        _state: &StateEnvelope,
    ) -> serde_json::Value {
        serde_json::Value::Null
    }

    /// Declare required and optional capabilities.
    fn capabilities(&self) -> Vec<CapabilityDeclaration> {
        Vec::new()
    }

    /// Validate whether an action intent is legal in the current state.
    ///
    /// Returns `Ok(())` if the action is valid, or `Err(reason)` with
    /// a human-readable explanation of why it was rejected.
    fn validate_action(&self, input: &TransitionInput) -> Result<(), String>;

    /// Apply a validated action and produce the transition output.
    ///
    /// This is the core deterministic rule function. It must not have
    /// side effects beyond the returned `TransitionOutput`.
    fn apply(&self, input: TransitionInput) -> TransitionOutput;

    /// Determine visibility for the committed action envelope.
    fn action_visibility(&self, input: &TransitionInput) -> VisibilityScope {
        self.action_schemas()
            .into_iter()
            .find(|schema| schema.id == input.action.intent.schema_id)
            .map(|schema| schema.visibility)
            .unwrap_or(VisibilityScope::AuthorityOnly)
    }

    // ── GOD authority hooks (optional, with defaults) ───────────

    /// Interpret a raw GOD text into a structured intent.
    /// Override this to add cartridge-specific GOD interpretation.
    fn interpret_god_text(&self, text: &str) -> GodIntent {
        GodIntent {
            schema_id: "god.command".into(),
            payload: serde_json::json!({"raw": text}),
            summary: text.to_string(),
            risk: GodRisk::High,
        }
    }

    /// Validate a GOD intent before execution.
    /// Override this to add cartridge-specific GOD validation.
    /// Return `Err(reason)` to reject the command.
    fn validate_god_intent(&self, _intent: &GodIntent) -> Result<(), String> {
        Ok(())
    }

    /// Apply a validated GOD intent to authoritative cartridge state.
    ///
    /// The operation must be pure and deterministic. Unsupported GOD
    /// mutations are rejected by default instead of fabricating state.
    fn apply_god_intent(
        &self,
        _intent: &GodIntent,
        _state: &StateEnvelope,
    ) -> Result<StateEnvelope, String> {
        Err("This cartridge does not support GOD state mutation".into())
    }
}

/// Risk level of a GOD command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum GodRisk {
    /// Low risk — executes after preview without extra confirmation.
    Low,
    /// High risk — requires explicit confirmation and pre-command checkpoint.
    High,
}

/// A structured GOD intent produced by LLM interpretation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GodIntent {
    /// Which action schema this intent targets.
    pub schema_id: String,
    /// The structured payload matching the schema.
    pub payload: serde_json::Value,
    /// Human-readable summary of what this command does.
    pub summary: String,
    /// Risk level.
    pub risk: GodRisk,
}

/// Shared result for the domain module.
pub type DomainResult<T> = std::result::Result<T, DomainError>;

/// Errors from the Activity domain layer.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DomainError {
    ActionRejected { reason: String },
    FaultDetected(FaultContext),
    CartridgeNotFound(CartridgeId),
    InvalidState(String),
    MissingDependency(String),
}

impl std::fmt::Display for DomainError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DomainError::ActionRejected { reason } => write!(f, "action rejected: {reason}"),
            DomainError::FaultDetected(ctx) => write!(f, "fault: {} — {}", ctx.kind, ctx.message),
            DomainError::CartridgeNotFound(id) => write!(f, "cartridge not found: {id}"),
            DomainError::InvalidState(msg) => write!(f, "invalid state: {msg}"),
            DomainError::MissingDependency(msg) => write!(f, "missing dependency: {msg}"),
        }
    }
}

impl std::error::Error for DomainError {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::activity::action::{ActionIntent, ActionWindow, WindowMode};
    use crate::domain::activity::time::LogicalTime;

    // -----------------------------------------------------------------------
    // Test stub cartridge
    // -----------------------------------------------------------------------

    struct TestCartridge;

    impl Cartridge for TestCartridge {
        fn cartridge_id(&self) -> CartridgeId {
            CartridgeId::new("test.echo")
        }

        fn ruleset_version(&self) -> RulesetVersion {
            RulesetVersion::new("1.0.0")
        }

        fn state_schema_version(&self) -> StateSchemaVersion {
            StateSchemaVersion::new("1.0.0")
        }

        fn initial_state(&self) -> StateEnvelope {
            StateEnvelope::new("test.echo", serde_json::json!({"counter": 0, "events": []}))
        }

        fn action_schemas(&self) -> Vec<ActionSchema> {
            vec![
                ActionSchema::new(
                    "ping",
                    "Send a ping",
                    serde_json::json!({
                        "type": "object",
                        "properties": {
                            "message": { "type": "string" }
                        }
                    }),
                ),
                ActionSchema::new(
                    "increment",
                    "Increment the counter",
                    serde_json::json!({
                        "type": "object",
                        "properties": {
                            "amount": { "type": "integer" }
                        }
                    }),
                ),
            ]
        }

        fn membership_policy(&self) -> MembershipPolicy {
            MembershipPolicy::FixedAfterStart
        }

        fn action_windows(&self) -> Vec<ActionWindow> {
            vec![ActionWindow::new(
                "main",
                WindowMode::Sequential,
                vec![],
                vec!["ping".into(), "increment".into()],
            )]
        }

        fn validate_action(&self, input: &TransitionInput) -> Result<(), String> {
            let schema_id = &input.action.intent.schema_id;
            match schema_id.as_str() {
                "ping" | "increment" => Ok(()),
                other => Err(format!("unknown action schema: {other}")),
            }
        }

        fn apply(&self, input: TransitionInput) -> TransitionOutput {
            let schema_id = &input.action.intent.schema_id;
            match schema_id.as_str() {
                "increment" => {
                    let amount = input
                        .action
                        .intent
                        .payload
                        .get("amount")
                        .and_then(serde_json::Value::as_i64)
                        .unwrap_or(1);
                    let current = input
                        .state
                        .payload
                        .get("counter")
                        .and_then(serde_json::Value::as_i64)
                        .unwrap_or(0);
                    let new_counter = current + amount;

                    let new_payload = serde_json::json!({
                        "counter": new_counter,
                        "events": []
                    });

                    let new_state = StateEnvelope::new("test.echo", new_payload);
                    TransitionOutput::new(new_state).with_events(vec![CartridgeEvent::new(
                        "counter_changed",
                        serde_json::json!({"from": current, "to": new_counter}),
                        VisibilityScope::Public,
                    )])
                }
                _ => {
                    // ping — just echo
                    let new_state = input.state.clone();
                    TransitionOutput::new(new_state).with_events(vec![CartridgeEvent::new(
                        "pong",
                        serde_json::json!({"message": input.action.intent.payload.get("message")}),
                        VisibilityScope::Public,
                    )])
                }
            }
        }
    }

    // -----------------------------------------------------------------------
    // Tests
    // -----------------------------------------------------------------------

    #[test]
    fn cartridge_id_construction() {
        let id = CartridgeId::new("werewolf.v1");
        assert_eq!(id.as_str(), "werewolf.v1");
        assert_eq!(id.to_string(), "cartridge:werewolf.v1");
    }

    #[test]
    fn ruleset_version_construction() {
        let v = RulesetVersion::new("2.1.0");
        assert_eq!(v.as_str(), "2.1.0");
        assert_eq!(v.to_string(), "ruleset:2.1.0");
    }

    #[test]
    fn state_schema_version_construction() {
        let v = StateSchemaVersion::new("1.0.0");
        assert_eq!(v.as_str(), "1.0.0");
        assert_eq!(v.to_string(), "state-schema:1.0.0");
    }

    #[test]
    fn state_envelope_construction_and_hash_verification() {
        let envelope = StateEnvelope::new("test.echo", serde_json::json!({"counter": 0}));
        assert_eq!(envelope.cartridge_id.as_str(), "test.echo");
        assert!(!envelope.content_hash.is_empty());
        assert!(envelope.verify_hash());
    }

    #[test]
    fn state_envelope_hash_mismatch_detected() {
        let mut envelope = StateEnvelope::new("test.echo", serde_json::json!({"counter": 0}));
        envelope.content_hash = "TAMPERED".into();
        assert!(!envelope.verify_hash());
    }

    #[test]
    fn test_cartridge_implements_trait() {
        let cartridge = TestCartridge;
        assert_eq!(cartridge.cartridge_id().as_str(), "test.echo");
        assert_eq!(cartridge.ruleset_version().as_str(), "1.0.0");
        assert_eq!(cartridge.action_schemas().len(), 2);
    }

    #[test]
    fn test_cartridge_validates_actions() {
        let cartridge = TestCartridge;
        let state = cartridge.initial_state();
        let intent = ActionIntent::new("ping", "alice", serde_json::json!({"message": "hello"}));
        let action = ValidatedAction::new("act_001", intent, "main", LogicalTime::new(0));
        let input = TransitionInput::new(&action, &state, &[], LogicalTime::new(0));

        assert!(cartridge.validate_action(&input).is_ok());

        let bad_intent = ActionIntent::new("fly", "alice", serde_json::json!({}));
        let bad_action = ValidatedAction::new("act_002", bad_intent, "main", LogicalTime::new(0));
        let bad_input = TransitionInput::new(&bad_action, &state, &[], LogicalTime::new(0));
        assert!(cartridge.validate_action(&bad_input).is_err());
    }

    #[test]
    fn test_cartridge_apply_increment() {
        let cartridge = TestCartridge;
        let state = cartridge.initial_state();
        let intent = ActionIntent::new("increment", "alice", serde_json::json!({"amount": 5}));
        let action = ValidatedAction::new("act_001", intent, "main", LogicalTime::new(0));
        let input = TransitionInput::new(&action, &state, &[], LogicalTime::new(0));
        let output = cartridge.apply(input);

        assert_eq!(output.new_state.payload["counter"], 5);
        assert_eq!(output.cartridge_events.len(), 1);
        assert_eq!(output.cartridge_events[0].kind, "counter_changed");
    }

    #[test]
    fn test_cartridge_apply_increment_default_amount() {
        let cartridge = TestCartridge;
        let state = cartridge.initial_state();
        let intent = ActionIntent::new("increment", "alice", serde_json::json!({}));
        let action = ValidatedAction::new("act_001", intent, "main", LogicalTime::new(0));
        let input = TransitionInput::new(&action, &state, &[], LogicalTime::new(0));
        let output = cartridge.apply(input);

        assert_eq!(output.new_state.payload["counter"], 1);
    }

    #[test]
    fn test_cartridge_apply_ping() {
        let cartridge = TestCartridge;
        let state = cartridge.initial_state();
        let intent = ActionIntent::new("ping", "alice", serde_json::json!({"message": "hello"}));
        let action = ValidatedAction::new("act_001", intent, "main", LogicalTime::new(0));
        let input = TransitionInput::new(&action, &state, &[], LogicalTime::new(0));
        let output = cartridge.apply(input);

        assert_eq!(output.cartridge_events[0].kind, "pong");
        assert!(output.terminal_result.is_none());
    }

    #[test]
    fn terminal_result_construction() {
        let result = TerminalResult::new(
            "wolves_win",
            "The wolves ate all the villagers.",
            serde_json::json!({"survivors": [], "rounds": 5}),
        );
        assert!(result.is_definitive);
        assert_eq!(result.outcome, "wolves_win");

        let provisional = result.provisional();
        assert!(!provisional.is_definitive);
    }

    #[test]
    fn capability_declaration() {
        let cap = CapabilityDeclaration::new("llm.narration", true, "Narrates game events");
        assert!(cap.required);
        assert_eq!(cap.id, "llm.narration");
    }

    #[test]
    fn effect_request_construction() {
        let effect = EffectRequest::new(
            "eff_001",
            "llm.narration",
            serde_json::json!({"text": "hello"}),
        );
        assert_eq!(effect.id.as_str(), "eff_001");
        assert!(effect.correlation_id.is_none());
    }

    #[test]
    fn domain_error_display() {
        let err = DomainError::ActionRejected {
            reason: "not your turn".into(),
        };
        assert_eq!(err.to_string(), "action rejected: not your turn");
    }

    #[test]
    fn cartridge_event_with_visibility() {
        let event = CartridgeEvent::new(
            "secret_reveal",
            serde_json::json!({"role": "wolf"}),
            VisibilityScope::AuthorityOnly,
        );
        assert_eq!(event.kind, "secret_reveal");
        assert_eq!(event.visibility, VisibilityScope::AuthorityOnly);
    }

    #[test]
    fn transition_output_builder() {
        let state = StateEnvelope::new("test", serde_json::json!({"x": 1}));
        let output = TransitionOutput::new(state.clone())
            .with_effects(vec![EffectRequest::new(
                "e1",
                "test",
                serde_json::json!({}),
            )])
            .with_terminal(TerminalResult::new("done", "Done", serde_json::json!({})));

        assert_eq!(output.effect_requests.len(), 1);
        assert!(output.terminal_result.is_some());
    }
}
