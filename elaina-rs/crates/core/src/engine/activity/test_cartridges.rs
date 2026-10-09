//! Internal effect cartridge and executable lifecycle fixture.

#![cfg(test)]

use std::sync::Arc;

use crate::domain::activity::{
    ActionIntent, ActionSchema, ActionWindow, ActionWindowChange, Cartridge, CartridgeId, EffectId,
    EffectRequest, MembershipPolicy, ParticipantId, StateEnvelope, TransitionInput,
    TransitionOutput, WindowChangeKind, WindowMode,
};
use crate::engine::activity::{ProcessActionResult, SeededRandomProvider};
use crate::infra::database::postgres_activity::PostgresActivityRepository;
use crate::interface::ActivityStore;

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

#[test]
fn consistency_effects_cartridge_requests_effects() {
    let store: Arc<dyn ActivityStore> =
        Arc::new(PostgresActivityRepository::new_for_tests().unwrap());
    let random: Arc<SeededRandomProvider> = Arc::new(SeededRandomProvider::new(42));

    let mut engine = {
        let s = crate::engine::activity::ActivityService::new(store.clone(), random.clone());
        let e = s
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
