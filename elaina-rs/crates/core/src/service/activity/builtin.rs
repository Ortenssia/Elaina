//! Built-in neutral cartridges used to prove the Stardust runtime product path.

use crate::domain::activity::{
    ActionSchema, ActionWindow, ActionWindowChange, Cartridge, CartridgeEvent, CartridgeId,
    MembershipPolicy, ParticipantId, StateEnvelope, TerminalResult, TransitionInput,
    TransitionOutput, VisibilityScope, WindowChangeKind, WindowMode,
};

pub const COUNTER_CARTRIDGE_ID: &str = "stardust.counter";

pub fn resolve_builtin_cartridge(id: &str) -> Option<Box<dyn Cartridge>> {
    match id {
        COUNTER_CARTRIDGE_ID => Some(Box::new(CounterCartridge)),
        _ => None,
    }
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_resolution_is_explicit() {
        assert!(resolve_builtin_cartridge(COUNTER_CARTRIDGE_ID).is_some());
        assert!(resolve_builtin_cartridge("unknown").is_none());
    }
}
