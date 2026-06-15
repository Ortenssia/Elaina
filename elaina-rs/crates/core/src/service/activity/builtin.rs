//! Built-in neutral cartridges used to prove the Stardust runtime product path.

use crate::domain::activity::{
    ActionSchema, ActionWindow, ActionWindowChange, Cartridge, CartridgeEvent, CartridgeId,
    GodIntent, GodRisk, MembershipPolicy, ParticipantId, StateEnvelope, TerminalResult,
    TransitionInput, TransitionOutput, VisibilityScope, WindowChangeKind, WindowMode,
};
use crate::engine::activity::RandomProvider;

pub const COUNTER_CARTRIDGE_ID: &str = "stardust.counter";

pub fn resolve_builtin_cartridge(id: &str) -> Option<Box<dyn Cartridge>> {
    match id {
        COUNTER_CARTRIDGE_ID => Some(Box::new(CounterCartridge)),
        super::trpg::THORN_RUINS_CARTRIDGE_ID => Some(Box::new(super::trpg::ThornRuinsCartridge)),
        _ => super::werewolf::WerewolfCartridge::from_id(id)
            .map(|cartridge| Box::new(cartridge) as Box<dyn Cartridge>),
    }
}

pub fn resolve_builtin_cartridge_for_creation(
    id: &str,
    random_provider: &dyn RandomProvider,
) -> Option<Box<dyn Cartridge>> {
    if id == super::werewolf::WEREWOLF_RANDOM_CARTRIDGE_ID {
        return Some(Box::new(
            super::werewolf::WerewolfCartridge::random_standard_7(random_provider),
        ));
    }
    resolve_builtin_cartridge(id)
}

/// A small complete Activity used for framework acceptance. It has explicit
/// rules, a terminal result, deterministic replay, and no LLM dependency.
pub struct CounterCartridge;

impl Cartridge for CounterCartridge {
    fn cartridge_id(&self) -> CartridgeId {
        CartridgeId::new(COUNTER_CARTRIDGE_ID)
    }

    fn ruleset_version(&self) -> crate::domain::activity::RulesetVersion {
        crate::domain::activity::RulesetVersion::new("1.0.0")
    }

    fn state_schema_version(&self) -> crate::domain::activity::StateSchemaVersion {
        crate::domain::activity::StateSchemaVersion::new("1.0.0")
    }

    fn initial_state(&self) -> StateEnvelope {
        StateEnvelope::new(
            COUNTER_CARTRIDGE_ID,
            serde_json::json!({"counter": 0, "target": 3}),
        )
        .with_versions(self.ruleset_version(), self.state_schema_version())
    }

    fn action_schemas(&self) -> Vec<ActionSchema> {
        vec![
            ActionSchema::new(
                "increment",
                "Increment the counter",
                serde_json::json!({
                    "type": "object",
                    "properties": {"amount": {"type": "integer", "minimum": 1}},
                    "additionalProperties": false
                }),
            ),
            ActionSchema::new(
                "decrement",
                "Decrement the counter",
                serde_json::json!({
                    "type": "object",
                    "properties": {"amount": {"type": "integer", "minimum": 1}},
                    "additionalProperties": false
                }),
            ),
            ActionSchema::new(
                "finish",
                "Finish after reaching the target",
                serde_json::json!({"type": "object", "additionalProperties": false}),
            ),
        ]
    }

    fn membership_policy(&self) -> MembershipPolicy {
        MembershipPolicy::FixedAfterStart
    }

    fn action_windows(&self) -> Vec<ActionWindow> {
        vec![ActionWindow::new(
            "counter_turn",
            WindowMode::Sequential,
            vec![ParticipantId::new("user")],
            vec!["increment".into(), "decrement".into(), "finish".into()],
        )]
    }

    fn validate_action(&self, input: &TransitionInput) -> Result<(), String> {
        let counter = input.state.payload["counter"].as_i64().unwrap_or(0);
        let target = input.state.payload["target"].as_i64().unwrap_or(3);
        match input.action.intent.schema_id.as_str() {
            "increment" | "decrement" => Ok(()),
            "finish" if counter >= target => Ok(()),
            "finish" => Err(format!("counter must reach {target} before finishing")),
            other => Err(format!("unknown counter action '{other}'")),
        }
    }

    fn apply(&self, input: TransitionInput) -> TransitionOutput {
        let counter = input.state.payload["counter"].as_i64().unwrap_or(0);
        let target = input.state.payload["target"].as_i64().unwrap_or(3);
        let amount = input.action.intent.payload["amount"].as_i64().unwrap_or(1);
        let next = match input.action.intent.schema_id.as_str() {
            "increment" => counter + amount,
            "decrement" => counter - amount,
            _ => counter,
        };
        let state = StateEnvelope::new(
            COUNTER_CARTRIDGE_ID,
            serde_json::json!({"counter": next, "target": target}),
        )
        .with_versions(self.ruleset_version(), self.state_schema_version());
        let mut output = TransitionOutput::new(state)
            .with_events(vec![CartridgeEvent::new(
                "counter_changed",
                serde_json::json!({"counter": next, "target": target}),
                VisibilityScope::Public,
            )])
            .with_window_changes(vec![
                ActionWindowChange::new("counter_turn", WindowChangeKind::Close),
                ActionWindowChange::new("counter_turn", WindowChangeKind::Open),
            ]);
        if input.action.intent.schema_id == "finish" {
            output = output.with_terminal(TerminalResult::new(
                "target_reached",
                "Counter target reached",
                serde_json::json!({"counter": next, "target": target}),
            ));
        }
        output
    }

    fn interpret_god_text(&self, text: &str) -> GodIntent {
        let parts = text.split_whitespace().collect::<Vec<_>>();
        let parsed = match parts.as_slice() {
            ["set", field @ ("counter" | "target"), value] => value
                .parse::<i64>()
                .ok()
                .map(|value| serde_json::json!({"field": field, "value": value})),
            _ => None,
        };
        GodIntent {
            schema_id: "counter.set".into(),
            payload: parsed.unwrap_or_else(|| serde_json::json!({"raw": text})),
            summary: text.to_string(),
            risk: GodRisk::High,
        }
    }

    fn validate_god_intent(&self, intent: &GodIntent) -> Result<(), String> {
        let field = intent.payload["field"]
            .as_str()
            .ok_or_else(|| "Use 'set counter <integer>' or 'set target <integer>'".to_string())?;
        if !matches!(field, "counter" | "target") || !intent.payload["value"].is_i64() {
            return Err("Counter GOD mutation has an invalid field or value".into());
        }
        Ok(())
    }

    fn apply_god_intent(
        &self,
        intent: &GodIntent,
        state: &StateEnvelope,
    ) -> Result<StateEnvelope, String> {
        self.validate_god_intent(intent)?;
        let mut payload = state.payload.clone();
        payload[intent.payload["field"].as_str().unwrap()] = intent.payload["value"].clone();
        Ok(StateEnvelope::new(COUNTER_CARTRIDGE_ID, payload)
            .with_versions(self.ruleset_version(), self.state_schema_version()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::activity::SeededRandomProvider;

    #[test]
    fn builtin_resolution_is_explicit() {
        assert!(resolve_builtin_cartridge(COUNTER_CARTRIDGE_ID).is_some());
        assert!(resolve_builtin_cartridge(super::super::trpg::THORN_RUINS_CARTRIDGE_ID).is_some());
        assert!(resolve_builtin_cartridge("stardust.werewolf.standard7.seer").is_some());
        assert!(
            resolve_builtin_cartridge(super::super::werewolf::WEREWOLF_RANDOM_CARTRIDGE_ID)
                .is_none()
        );
        assert!(resolve_builtin_cartridge("unknown").is_none());
    }

    #[test]
    fn random_werewolf_role_resolves_to_a_concrete_cartridge_for_creation() {
        let random_provider = SeededRandomProvider::new(42);
        let cartridge = resolve_builtin_cartridge_for_creation(
            super::super::werewolf::WEREWOLF_RANDOM_CARTRIDGE_ID,
            &random_provider,
        )
        .expect("random Werewolf creation route should resolve");
        let cartridge_id = cartridge.cartridge_id();

        assert!(cartridge_id
            .as_str()
            .starts_with(super::super::werewolf::WEREWOLF_CARTRIDGE_PREFIX));
        assert_ne!(
            cartridge_id.as_str(),
            super::super::werewolf::WEREWOLF_RANDOM_CARTRIDGE_ID
        );
        assert!(resolve_builtin_cartridge(cartridge_id.as_str()).is_some());
    }
}
