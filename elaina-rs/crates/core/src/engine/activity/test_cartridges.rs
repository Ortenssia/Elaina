//! Hidden development/test cartridges for the V6.0 consistency gate.
//!
//! These cartridges are NOT exported from the public module. They exist
//! only for internal testing and are hidden from the normal game lobby.
//!
//! Test cartridges:
//! - `CounterCartridge`: sequential turn tracking with counter state
//! - `SimultaneousCartridge`: simultaneous sealed submission test
//! - `EffectsCartridge`: produces effect requests for testing
//! - `GodCartridge`: handles GOD command interpretation
//! - `FaultCartridge`: triggers fault states for recovery testing

#![cfg(test)]

use std::sync::Arc;

use crate::domain::activity::{
    ActionIntent, ActionSchema, ActionWindow, ActionWindowChange, Cartridge, CartridgeId, EffectId,
    EffectRequest, MembershipPolicy, ParticipantId, RandomResult, StateEnvelope, TransitionInput,
    TransitionOutput, VisibilityScope, WindowChangeKind, WindowMode,
};
use crate::domain::activity::{GodIntent, GodRisk, TerminalResult};
use crate::engine::activity::{ActivityEngine, ProcessActionResult, SeededRandomProvider};
use crate::infra::database::{sqlite_activity::SqliteActivityRepository, ActivityStore};

// ── CounterCartridge ──────────────────────────────────────────────

/// Simple counter-based cartridge for sequential turn testing.
pub struct CounterCartridge {
    pub start_value: i64,
    pub num_participants: usize,
}

impl CounterCartridge {
    pub fn new(num_participants: usize) -> Self {
        Self {
            start_value: 0,
            num_participants,
        }
    }
}

impl Cartridge for CounterCartridge {
    fn cartridge_id(&self) -> CartridgeId {
        CartridgeId::new("test.counter")
    }
    fn ruleset_version(&self) -> crate::domain::activity::RulesetVersion {
        crate::domain::activity::RulesetVersion::new("1.0.0")
    }
    fn state_schema_version(&self) -> crate::domain::activity::StateSchemaVersion {
        crate::domain::activity::StateSchemaVersion::new("1.0.0")
    }
    fn initial_state(&self) -> StateEnvelope {
        StateEnvelope::new(
            "test.counter",
            serde_json::json!({
                "counter": self.start_value,
                "events": [],
                "participants_acted": 0,
            }),
        )
    }
    fn action_schemas(&self) -> Vec<ActionSchema> {
        vec![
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
            ActionSchema::new(
                "decrement",
                "Decrement the counter",
                serde_json::json!({
                    "type": "object",
                    "properties": {
                        "amount": { "type": "integer" }
                    }
                }),
            ),
            ActionSchema::new(
                "reset",
                "Reset the counter to zero",
                serde_json::json!({
                    "type": "object"
                }),
            ),
        ]
    }
    fn membership_policy(&self) -> MembershipPolicy {
        MembershipPolicy::FixedAfterStart
    }
    fn action_windows(&self) -> Vec<ActionWindow> {
        // One sequential window for all participants
        let participants: Vec<ParticipantId> = (0..self.num_participants)
            .map(|i| ParticipantId::new(format!("player_{}", i)))
            .collect();
        vec![ActionWindow::new(
            "main",
            WindowMode::Sequential,
            participants,
            vec!["increment".into(), "decrement".into(), "reset".into()],
        )]
    }
    fn validate_action(&self, input: &TransitionInput) -> Result<(), String> {
        let schema_id = &input.action.intent.schema_id;
        match schema_id.as_str() {
            "increment" | "decrement" | "reset" => Ok(()),
            other => Err(format!("Unknown schema: {other}")),
        }
    }
    fn apply(&self, input: TransitionInput) -> TransitionOutput {
        let schema_id = &input.action.intent.schema_id;
        let current = input.state.payload["counter"].as_i64().unwrap_or(0);

        let new_counter = match schema_id.as_str() {
            "increment" => {
                let amount = input
                    .action
                    .intent
                    .payload
                    .get("amount")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(1);
                current + amount
            }
            "decrement" => {
                let amount = input
                    .action
                    .intent
                    .payload
                    .get("amount")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(1);
                current - amount
            }
            "reset" => 0,
            _ => current,
        };

        let new_state = StateEnvelope::new(
            "test.counter",
            serde_json::json!({
                "counter": new_counter,
                "events": [],
            }),
        );

        // Close window so engine re-initializes from cartridge
        TransitionOutput::new(new_state).with_window_changes(vec![
            ActionWindowChange::new("main", WindowChangeKind::Close),
            ActionWindowChange::new("main", WindowChangeKind::Open),
        ])
    }
}

// ── EffectsCartridge ──────────────────────────────────────────────

/// Cartridge that produces effect requests for testing effect lifecycle.
pub struct EffectsCartridge;

impl Cartridge for EffectsCartridge {
    fn cartridge_id(&self) -> CartridgeId {
        CartridgeId::new("test.effects")
    }
    fn ruleset_version(&self) -> crate::domain::activity::RulesetVersion {
        crate::domain::activity::RulesetVersion::new("1.0.0")
    }
    fn state_schema_version(&self) -> crate::domain::activity::StateSchemaVersion {
        crate::domain::activity::StateSchemaVersion::new("1.0.0")
    }
    fn initial_state(&self) -> StateEnvelope {
        StateEnvelope::new("test.effects", serde_json::json!({"effects_requested": 0}))
    }
    fn action_schemas(&self) -> Vec<ActionSchema> {
        vec![
            ActionSchema::new(
                "request_narration",
                "Request LLM narration",
                serde_json::json!({
                    "type": "object",
                    "properties": {
                        "text": { "type": "string" }
                    }
                }),
            ),
            ActionSchema::new(
                "request_dice",
                "Request a dice roll",
                serde_json::json!({
                    "type": "object",
                    "properties": {
                        "sides": { "type": "integer" }
                    }
                }),
            ),
        ]
    }
    fn membership_policy(&self) -> MembershipPolicy {
        MembershipPolicy::Dynamic
    }
    fn action_windows(&self) -> Vec<ActionWindow> {
        vec![ActionWindow::new(
            "main",
            WindowMode::Sequential,
            vec![ParticipantId::new("player_0")],
            vec!["request_narration".into(), "request_dice".into()],
        )]
    }
    fn capabilities(&self) -> Vec<crate::domain::activity::CapabilityDeclaration> {
        vec![
            crate::domain::activity::CapabilityDeclaration::new(
                "llm.narration",
                true,
                "Required for narration",
            ),
            crate::domain::activity::CapabilityDeclaration::new(
                "random.dice",
                false,
                "Optional dice rolling",
            ),
        ]
    }
    fn validate_action(&self, input: &TransitionInput) -> Result<(), String> {
        let schema_id = &input.action.intent.schema_id;
        match schema_id.as_str() {
            "request_narration" | "request_dice" => Ok(()),
            other => Err(format!("Unknown schema: {other}")),
        }
    }
    fn apply(&self, input: TransitionInput) -> TransitionOutput {
        let schema_id = &input.action.intent.schema_id;
        let current = input.state.payload["effects_requested"]
            .as_i64()
            .unwrap_or(0);

        let effect = match schema_id.as_str() {
            "request_narration" => Some(EffectRequest::new(
                EffectId::new(format!("eff_{}", current)),
                "llm.narration",
                serde_json::json!({"text": input.action.intent.payload.get("text")}),
            )),
            "request_dice" => Some(EffectRequest::new(
                EffectId::new(format!("eff_{}", current)),
                "random.dice",
                serde_json::json!({"sides": input.action.intent.payload.get("sides")}),
            )),
            _ => None,
        };

        let new_state = StateEnvelope::new(
            "test.effects",
            serde_json::json!({
                "effects_requested": current + 1,
            }),
        );

        let mut output = TransitionOutput::new(new_state).with_window_changes(vec![
            ActionWindowChange::new("main", WindowChangeKind::Close),
            ActionWindowChange::new("main", WindowChangeKind::Open),
        ]);

        if let Some(e) = effect {
            output.effect_requests.push(e);
        }

        output
    }
}

// ── Fixtures ──────────────────────────────────────────────────────

// ── Consistency tests ────────────────────────────────────────────

/// Run a full consistency test: create engine, process actions, verify state.
fn run_consistency_test(
    cartridge: Box<dyn Cartridge>,
    instance_id: &str,
    actions: Vec<ActionIntent>,
    expected_final_state: serde_json::Value,
) {
    let store: Arc<dyn ActivityStore> =
        Arc::new(SqliteActivityRepository::new_in_memory().expect("in-memory store"));
    let random: Arc<SeededRandomProvider> = Arc::new(SeededRandomProvider::new(42));

    let mut engine = {
        let s = crate::service::activity::ActivityService::new(store.clone(), random.clone());
        let mut e = s.create_activity(instance_id, cartridge).expect("create");
        e.transition_lifecycle("running").expect("transition");
        e
    };

    for intent in &actions {
        let result = engine.process_action(intent.clone()).expect("process");
        match result {
            ProcessActionResult::Accepted { .. } => {}
            ProcessActionResult::Rejected { reason } => panic!("Action rejected: {}", reason),
            ProcessActionResult::InvalidWindow { reason } => panic!("Invalid window: {}", reason),
            ProcessActionResult::Duplicate { .. } => {} // ok
        }
    }

    // Replay from beginning and verify state
    let replayed = engine.replay_from(0).expect("replay");
    assert_eq!(
        replayed.payload, expected_final_state,
        "State mismatch after replay for {}",
        instance_id
    );
}

#[test]
fn consistency_sequential_increment() {
    // Single participant — same player acts multiple times
    let cartridge = Box::new(CounterCartridge::new(1));
    run_consistency_test(
        cartridge,
        "consistency_seq",
        vec![
            fixtures::increment("player_0", 5),
            fixtures::increment("player_0", 3),
        ],
        serde_json::json!({"counter": 8, "events": []}),
    );
}

#[test]
fn consistency_sequential_reset() {
    let cartridge = Box::new(CounterCartridge::new(1));
    run_consistency_test(
        cartridge,
        "consistency_reset",
        vec![
            fixtures::increment("player_0", 10),
            ActionIntent::new(
                "reset",
                ParticipantId::new("player_0"),
                serde_json::json!({}),
            ),
        ],
        serde_json::json!({"counter": 0, "events": []}),
    );
}

#[test]
fn consistency_effects_cartridge_requests_effects() {
    let store: Arc<dyn ActivityStore> =
        Arc::new(SqliteActivityRepository::new_in_memory().unwrap());
    let random: Arc<SeededRandomProvider> = Arc::new(SeededRandomProvider::new(42));

    let mut engine = {
        let s = crate::service::activity::ActivityService::new(store.clone(), random.clone());
        let mut e = s
            .create_activity("consistency_effects", Box::new(EffectsCartridge))
            .unwrap();
        e.transition_lifecycle("running").unwrap();
        e
    };

    let intent = ActionIntent::new(
        "request_narration",
        "player_0",
        serde_json::json!({"text": "The wolf howls"}),
    );
    let result = engine.process_action(intent).unwrap();

    match result {
        ProcessActionResult::Accepted { .. } => {}
        other => panic!("Expected Accepted, got {:?}", other),
    }

    // Verify effects were persisted
    let pending = store.get_pending_effects("consistency_effects").unwrap();
    assert!(!pending.is_empty(), "Expected at least one pending effect");
    assert_eq!(pending[0].capability, "llm.narration");
}

#[test]
fn consistency_replay_produces_same_hashes() {
    let store: Arc<dyn ActivityStore> =
        Arc::new(SqliteActivityRepository::new_in_memory().unwrap());
    let random: Arc<SeededRandomProvider> = Arc::new(SeededRandomProvider::new(42));

    let mut engine1 = {
        let s = crate::service::activity::ActivityService::new(store.clone(), random.clone());
        let mut e = s
            .create_activity("consistency_hash", Box::new(CounterCartridge::new(1)))
            .unwrap();
        e.transition_lifecycle("running").unwrap();
        e
    };

    // Process 3 actions
    for i in 0..3 {
        let intent = ActionIntent::new(
            "increment",
            ParticipantId::new("player_0"),
            serde_json::json!({"amount": i + 1}),
        );
        engine1.process_action(intent).unwrap();
    }

    // Store the state hash from the engine
    let state1 = engine1.replay_from(0).unwrap();
    let hash1 = state1.content_hash.clone();

    // Create a fresh engine and replay
    let mut engine2 = {
        let s = crate::service::activity::ActivityService::new(store.clone(), random.clone());
        let mut e = s
            .load_activity("consistency_hash", Box::new(CounterCartridge::new(1)))
            .unwrap();
        // Restore lifecycle state for processing
        e.transition_lifecycle("running").unwrap_or(());
        e
    };

    let state2 = engine2.replay_from(0).unwrap();
    let hash2 = state2.content_hash.clone();

    assert_eq!(hash1, hash2, "Replay should produce the same content hash");
    assert_eq!(
        state1.payload, state2.payload,
        "Replay should produce the same state"
    );
}

#[test]
fn consistency_privacy_visibility() {
    use crate::domain::activity::{
        ActionId, ActionIntent as AI, ActivityEvent, BranchId, CartridgeEvent, LogicalTime,
        ValidatedAction as VA, VisibilityScope,
    };
    use crate::engine::activity::ProjectionEngine;

    // Build an event with mixed-visibility cartridge events
    let intent = AI::new("test", ParticipantId::new("alice"), serde_json::json!({}));
    let action = VA::new(ActionId::new("act_1"), intent, "w1", LogicalTime::new(0));
    let event = ActivityEvent::new(
        action,
        BranchId::new("main"),
        0,
        LogicalTime::new(0),
        VisibilityScope::Public,
        None,
        "state_hash".into(),
        "payload_hash".into(),
    )
    .with_cartridge_events(vec![
        CartridgeEvent::new(
            "public_event",
            serde_json::json!({"info": "everyone sees this"}),
            VisibilityScope::Public,
        ),
        CartridgeEvent::new(
            "secret_role",
            serde_json::json!({"role": "wolf"}),
            VisibilityScope::Participant(ParticipantId::new("wolf")),
        ),
        CartridgeEvent::new(
            "god_secret",
            serde_json::json!({"secret": "classified"}),
            VisibilityScope::AuthorityOnly,
        ),
    ]);

    // Alice should only see the public event
    let alice_proj =
        ProjectionEngine::project_event(&event, &ParticipantId::new("alice"), &[]).unwrap();
    assert_eq!(alice_proj.visible_cartridge_events.len(), 1);
    assert_eq!(alice_proj.visible_cartridge_events[0].kind, "public_event");

    // Wolf should see public + their own secret
    let wolf_proj =
        ProjectionEngine::project_event(&event, &ParticipantId::new("wolf"), &[]).unwrap();
    assert_eq!(wolf_proj.visible_cartridge_events.len(), 2);
}

#[test]
fn consistency_branch_creation_and_fork() {
    use crate::domain::activity::BranchId;

    let store: Arc<dyn ActivityStore> =
        Arc::new(SqliteActivityRepository::new_in_memory().unwrap());
    let random: Arc<SeededRandomProvider> = Arc::new(SeededRandomProvider::new(42));

    let mut engine = {
        let s = crate::service::activity::ActivityService::new(store.clone(), random.clone());
        let mut e = s
            .create_activity("branch_test", Box::new(CounterCartridge::new(1)))
            .unwrap();
        e.transition_lifecycle("running").unwrap();
        e
    };

    // Process one action on main branch
    let intent = ActionIntent::new(
        "increment",
        ParticipantId::new("player_0"),
        serde_json::json!({"amount": 5}),
    );
    engine.process_action(intent).unwrap();

    // Create a fork branch
    let fork_id = BranchId::new("branch_test.fork_1");
    let now = chrono::Utc::now().to_rfc3339();
    let fork_branch = crate::infra::database::BranchRecord {
        id: fork_id.as_str().to_string(),
        instance_id: "branch_test".to_string(),
        parent_branch_id: Some("branch_test.main".into()),
        fork_sequence: Some(0),
        is_god_modified: false,
        event_count: 0,
        last_event_hash: None,
        last_state_hash: None,
        created_at_logical_time: 1,
        created_at: now,
    };
    store.create_branch(&fork_branch).unwrap();
}

#[test]
fn consistency_effects_cartridge_declares_capabilities() {
    let cartridge = EffectsCartridge;
    let caps = cartridge.capabilities();
    assert!(
        !caps.is_empty(),
        "EffectsCartridge should declare capabilities"
    );
    assert!(
        caps.iter().any(|c| c.id == "llm.narration"),
        "Should declare narration capability"
    );
    assert!(
        caps.iter().any(|c| c.id == "random.dice"),
        "Should declare dice capability"
    );
    assert!(
        caps.iter()
            .find(|c| c.id == "llm.narration")
            .unwrap()
            .required,
        "Narration should be required"
    );
    assert!(
        !caps
            .iter()
            .find(|c| c.id == "random.dice")
            .unwrap()
            .required,
        "Dice should be optional"
    );
}

/// Deterministic fixture data for consistency tests.
pub mod fixtures {
    use crate::domain::activity::{
        ActionIntent, LogicalTime, ParticipantId, RandomResult, ValidatedAction,
    };

    /// Create a standard test action intent.
    pub fn increment(player: &str, amount: i64) -> ActionIntent {
        ActionIntent::new(
            "increment",
            ParticipantId::new(player),
            serde_json::json!({"amount": amount}),
        )
    }

    /// Create a validated action with fixed random results.
    pub fn validated_increment(
        player: &str,
        amount: i64,
        time: u64,
        window: &str,
    ) -> ValidatedAction {
        let intent = increment(player, amount);
        ValidatedAction::new(
            format!("act_{}", time),
            intent,
            window,
            LogicalTime::new(time),
        )
    }

    /// A fixed random result for testing.
    pub fn dice_result(value: i64) -> RandomResult {
        RandomResult::new("dice", serde_json::json!(value))
    }
}
