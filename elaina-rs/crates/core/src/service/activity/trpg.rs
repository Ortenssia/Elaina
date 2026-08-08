//! Built-in authoritative TRPG cartridges.

use serde::{Deserialize, Serialize};

use crate::domain::activity::{
    ActionSchema, ActionWindow, ActionWindowChange, Cartridge, CartridgeEvent, CartridgeId,
    MembershipPolicy, ParticipantId, RandomRequest, StateEnvelope, TerminalResult, TransitionInput,
    TransitionOutput, VisibilityScope, WindowChangeKind, WindowMode,
};

pub const THORN_RUINS_CARTRIDGE_ID: &str = "stardust.trpg.thorn_ruins";

const USER_ID: &str = "user";
const WINDOW_ID: &str = "thorn_ruins_turn";
const CHECK_RANDOM_NAME: &str = "trpg.thorn_ruins.check";

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TrpgPhase {
    ThornGate,
    InnerSanctum,
    Finished,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TrpgAttributes {
    pub body: i32,
    pub insight: i32,
    pub arcana: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TrpgSkills {
    pub investigation: i32,
    pub survival: i32,
    pub combat: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TrpgResources {
    pub hp: i32,
    pub max_hp: i32,
    pub san: i32,
    pub max_san: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TrpgItem {
    pub id: String,
    pub charges: u32,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ObjectiveStatus {
    Locked,
    Active,
    Completed,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TrpgObjective {
    pub id: String,
    pub status: ObjectiveStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TrpgEncounter {
    pub id: String,
    pub hp: i32,
    pub max_hp: i32,
    pub active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TrpgCheck {
    pub action: String,
    pub approach: String,
    pub roll: u64,
    pub total: i32,
    pub threshold: i32,
    pub success: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ThornRuinsState {
    pub module_id: String,
    pub phase: TrpgPhase,
    pub turn: u32,
    pub attributes: TrpgAttributes,
    pub skills: TrpgSkills,
    pub resources: TrpgResources,
    pub inventory: Vec<TrpgItem>,
    pub objectives: Vec<TrpgObjective>,
    pub gate_clue_found: bool,
    pub gate_open: bool,
    pub encounter: TrpgEncounter,
    pub last_check: Option<TrpgCheck>,
    pub outcome: Option<String>,
}

impl ThornRuinsState {
    fn initial() -> Self {
        Self {
            module_id: "thorn_ruins".into(),
            phase: TrpgPhase::ThornGate,
            turn: 1,
            attributes: TrpgAttributes {
                body: 2,
                insight: 3,
                arcana: 2,
            },
            skills: TrpgSkills {
                investigation: 3,
                survival: 2,
                combat: 3,
            },
            resources: TrpgResources {
                hp: 10,
                max_hp: 10,
                san: 8,
                max_san: 8,
            },
            inventory: vec![
                TrpgItem {
                    id: "field_tonic".into(),
                    charges: 1,
                },
                TrpgItem {
                    id: "ward_chalk".into(),
                    charges: 1,
                },
            ],
            objectives: vec![
                TrpgObjective {
                    id: "discover_gate_rune".into(),
                    status: ObjectiveStatus::Active,
                },
                TrpgObjective {
                    id: "enter_inner_sanctum".into(),
                    status: ObjectiveStatus::Locked,
                },
                TrpgObjective {
                    id: "seal_thorn_guardian".into(),
                    status: ObjectiveStatus::Locked,
                },
            ],
            gate_clue_found: false,
            gate_open: false,
            encounter: TrpgEncounter {
                id: "thorn_guardian".into(),
                hp: 8,
                max_hp: 8,
                active: false,
            },
            last_check: None,
            outcome: None,
        }
    }

    fn set_objective(&mut self, id: &str, status: ObjectiveStatus) {
        if let Some(objective) = self
            .objectives
            .iter_mut()
            .find(|objective| objective.id == id)
        {
            objective.status = status;
        }
    }

    fn item_charges(&self, id: &str) -> u32 {
        self.inventory
            .iter()
            .find(|item| item.id == id)
            .map(|item| item.charges)
            .unwrap_or(0)
    }

    fn consume_item(&mut self, id: &str) {
        if let Some(item) = self.inventory.iter_mut().find(|item| item.id == id) {
            item.charges = item.charges.saturating_sub(1);
        }
    }
}

pub struct ThornRuinsCartridge;

impl ThornRuinsCartridge {
    fn state(&self, envelope: &StateEnvelope) -> Result<ThornRuinsState, String> {
        serde_json::from_value(envelope.payload.clone())
            .map_err(|error| format!("invalid Thorn Ruins state: {error}"))
    }

    fn envelope(&self, state: &ThornRuinsState) -> StateEnvelope {
        StateEnvelope::new(
            THORN_RUINS_CARTRIDGE_ID,
            serde_json::to_value(state).expect("Thorn Ruins state is serializable"),
        )
        .with_versions(self.ruleset_version(), self.state_schema_version())
    }

    fn close_window() -> Vec<ActionWindowChange> {
        vec![ActionWindowChange::new(WINDOW_ID, WindowChangeKind::Close)]
    }

    fn check_schema(
        id: &str,
        description: &str,
        payload_schema: serde_json::Value,
    ) -> ActionSchema {
        ActionSchema::new(id, description, payload_schema).with_random_requests(vec![
            RandomRequest::Integer {
                name: CHECK_RANDOM_NAME.into(),
                max: 20,
            },
        ])
    }

    fn check_roll(input: &TransitionInput) -> u64 {
        input
            .random_results
            .iter()
            .find(|result| result.name == CHECK_RANDOM_NAME)
            .and_then(|result| result.value.as_u64())
            .expect("validated Thorn Ruins check has a random result")
            + 1
    }

    fn require_check(input: &TransitionInput) -> Result<(), String> {
        let valid = input.random_results.iter().any(|result| {
            result.name == CHECK_RANDOM_NAME
                && result
                    .value
                    .as_u64()
                    .map(|value| value < 20)
                    .unwrap_or(false)
        });
        valid
            .then_some(())
            .ok_or_else(|| "Thorn Ruins check requires a committed d20 result".into())
    }

    fn make_check(
        input: &TransitionInput,
        approach: &str,
        modifier: i32,
        threshold: i32,
    ) -> TrpgCheck {
        let roll = Self::check_roll(input);
        let total = roll as i32 + modifier;
        TrpgCheck {
            action: input.action.intent.schema_id.clone(),
            approach: approach.into(),
            roll,
            total,
            threshold,
            success: total >= threshold,
        }
    }

    fn check_event(check: &TrpgCheck) -> CartridgeEvent {
        CartridgeEvent::new(
            "check_resolved",
            serde_json::to_value(check).expect("TRPG check is serializable"),
            VisibilityScope::Public,
        )
    }

    fn finish(
        &self,
        mut state: ThornRuinsState,
        outcome: &str,
        summary: &str,
        mut events: Vec<CartridgeEvent>,
    ) -> TransitionOutput {
        state.phase = TrpgPhase::Finished;
        state.outcome = Some(outcome.into());
        if outcome != "ruins_secured" {
            for objective in &mut state.objectives {
                if objective.status != ObjectiveStatus::Completed {
                    objective.status = ObjectiveStatus::Failed;
                }
            }
        }
        let details = serde_json::json!({
            "module_id": state.module_id,
            "outcome": outcome,
            "turn": state.turn,
            "resources": state.resources,
            "objectives": state.objectives,
            "inventory": state.inventory,
        });
        events.push(CartridgeEvent::new(
            "module_finished",
            details.clone(),
            VisibilityScope::Public,
        ));
        TransitionOutput::new(self.envelope(&state))
            .with_events(events)
            .with_window_changes(Self::close_window())
            .with_terminal(TerminalResult::new(outcome, summary, details))
    }

    fn finish_if_depleted(
        &self,
        state: ThornRuinsState,
        events: Vec<CartridgeEvent>,
    ) -> Result<TransitionOutput, (ThornRuinsState, Vec<CartridgeEvent>)> {
        if state.resources.hp <= 0 {
            return Ok(self.finish(
                state,
                "expedition_failed",
                "The explorer fell before securing the Thorn Ruins.",
                events,
            ));
        }
        if state.resources.san <= 0 {
            return Ok(self.finish(
                state,
                "expedition_failed",
                "The explorer's resolve broke inside the Thorn Ruins.",
                events,
            ));
        }
        Err((state, events))
    }

    fn continue_output(
        &self,
        mut state: ThornRuinsState,
        events: Vec<CartridgeEvent>,
    ) -> TransitionOutput {
        state.turn += 1;
        TransitionOutput::new(self.envelope(&state))
            .with_events(events)
            .with_window_changes(Self::close_window())
    }

    fn apply_investigate(
        &self,
        input: TransitionInput,
        mut state: ThornRuinsState,
    ) -> TransitionOutput {
        let check = Self::make_check(
            &input,
            "investigation",
            state.attributes.insight + state.skills.investigation,
            14,
        );
        let mut events = vec![Self::check_event(&check)];
        if check.success {
            state.gate_clue_found = true;
            state.set_objective("discover_gate_rune", ObjectiveStatus::Completed);
            state.set_objective("enter_inner_sanctum", ObjectiveStatus::Active);
            events.push(CartridgeEvent::new(
                "objective_changed",
                serde_json::json!({
                    "completed": "discover_gate_rune",
                    "activated": "enter_inner_sanctum"
                }),
                VisibilityScope::Public,
            ));
        } else {
            state.resources.san = (state.resources.san - 2).max(0);
            events.push(CartridgeEvent::new(
                "resources_changed",
                serde_json::json!({"san": state.resources.san, "reason": "thorn_whispers"}),
                VisibilityScope::Public,
            ));
        }
        state.last_check = Some(check);
        match self.finish_if_depleted(state, events) {
            Ok(output) => output,
            Err((state, events)) => self.continue_output(state, events),
        }
    }

    fn apply_breach_gate(
        &self,
        input: TransitionInput,
        mut state: ThornRuinsState,
    ) -> TransitionOutput {
        let approach = payload_string(&input.action.intent.payload, "approach")
            .expect("validated breach approach");
        let modifier = match approach {
            "arcana" => state.attributes.arcana + state.skills.investigation,
            "force" => state.attributes.body + state.skills.survival,
            _ => unreachable!("validated breach approach"),
        };
        let check = Self::make_check(&input, approach, modifier, 14);
        let mut events = vec![Self::check_event(&check)];
        if check.success {
            state.phase = TrpgPhase::InnerSanctum;
            state.gate_open = true;
            state.encounter.active = true;
            state.set_objective("enter_inner_sanctum", ObjectiveStatus::Completed);
            state.set_objective("seal_thorn_guardian", ObjectiveStatus::Active);
            events.push(CartridgeEvent::new(
                "scene_changed",
                serde_json::json!({
                    "phase": state.phase,
                    "completed": "enter_inner_sanctum",
                    "activated": "seal_thorn_guardian"
                }),
                VisibilityScope::Public,
            ));
        } else {
            state.resources.hp = (state.resources.hp - 3).max(0);
            state.resources.san = (state.resources.san - 1).max(0);
            events.push(CartridgeEvent::new(
                "resources_changed",
                serde_json::json!({
                    "hp": state.resources.hp,
                    "san": state.resources.san,
                    "reason": "gate_backlash"
                }),
                VisibilityScope::Public,
            ));
        }
        state.last_check = Some(check);
        match self.finish_if_depleted(state, events) {
            Ok(output) => output,
            Err((state, events)) => self.continue_output(state, events),
        }
    }

    fn apply_confront_guardian(
        &self,
        input: TransitionInput,
        mut state: ThornRuinsState,
    ) -> TransitionOutput {
        let approach = payload_string(&input.action.intent.payload, "approach")
            .expect("validated guardian approach");
        let modifier = match approach {
            "strike" => state.attributes.body + state.skills.combat,
            "ward" => {
                state.consume_item("ward_chalk");
                state.attributes.arcana + state.skills.investigation + 4
            }
            _ => unreachable!("validated guardian approach"),
        };
        let check = Self::make_check(&input, approach, modifier, 14);
        let mut events = vec![Self::check_event(&check)];
        if check.success {
            state.encounter.hp = (state.encounter.hp - 4).max(0);
            if state.encounter.hp == 0 {
                state.encounter.active = false;
                state.set_objective("seal_thorn_guardian", ObjectiveStatus::Completed);
                state.last_check = Some(check);
                events.push(CartridgeEvent::new(
                    "encounter_resolved",
                    serde_json::json!({"encounter": state.encounter.id, "hp": 0}),
                    VisibilityScope::Public,
                ));
                return self.finish(
                    state,
                    "ruins_secured",
                    "The Thorn Guardian was sealed and the ruins were secured.",
                    events,
                );
            }
            state.resources.hp = (state.resources.hp - 1).max(0);
            events.push(CartridgeEvent::new(
                "encounter_changed",
                serde_json::json!({
                    "encounter": state.encounter.id,
                    "encounter_hp": state.encounter.hp,
                    "hp": state.resources.hp,
                    "reason": "guardian_retaliation"
                }),
                VisibilityScope::Public,
            ));
        } else {
            state.resources.hp = (state.resources.hp - 3).max(0);
            state.resources.san = (state.resources.san - 1).max(0);
            events.push(CartridgeEvent::new(
                "resources_changed",
                serde_json::json!({
                    "hp": state.resources.hp,
                    "san": state.resources.san,
                    "reason": "guardian_assault"
                }),
                VisibilityScope::Public,
            ));
        }
        state.last_check = Some(check);
        match self.finish_if_depleted(state, events) {
            Ok(output) => output,
            Err((state, events)) => self.continue_output(state, events),
        }
    }

    fn apply_recover(&self, mut state: ThornRuinsState) -> TransitionOutput {
        state.consume_item("field_tonic");
        state.resources.hp = (state.resources.hp + 4).min(state.resources.max_hp);
        state.resources.san = (state.resources.san + 2).min(state.resources.max_san);
        let events = vec![CartridgeEvent::new(
            "item_consumed",
            serde_json::json!({
                "item_id": "field_tonic",
                "hp": state.resources.hp,
                "san": state.resources.san,
                "remaining_charges": state.item_charges("field_tonic")
            }),
            VisibilityScope::Public,
        )];
        self.continue_output(state, events)
    }
}

impl Cartridge for ThornRuinsCartridge {
    fn cartridge_id(&self) -> CartridgeId {
        CartridgeId::new(THORN_RUINS_CARTRIDGE_ID)
    }

    fn ruleset_version(&self) -> crate::domain::activity::RulesetVersion {
        crate::domain::activity::RulesetVersion::new("1.0.0")
    }

    fn state_schema_version(&self) -> crate::domain::activity::StateSchemaVersion {
        crate::domain::activity::StateSchemaVersion::new("1.0.0")
    }

    fn initial_state(&self) -> StateEnvelope {
        self.envelope(&ThornRuinsState::initial())
    }

    fn action_schemas(&self) -> Vec<ActionSchema> {
        let empty = || serde_json::json!({"type": "object", "additionalProperties": false});
        vec![
            Self::check_schema("investigate", "Investigate the thorn gate", empty()),
            Self::check_schema(
                "breach_gate",
                "Open the thorn gate using a legal approach",
                enum_payload_schema("approach", &["arcana", "force"]),
            ),
            Self::check_schema(
                "confront_guardian",
                "Confront the Thorn Guardian",
                enum_payload_schema("approach", &["strike", "ward"]),
            ),
            ActionSchema::new(
                "recover",
                "Consume a field tonic to recover HP and SAN",
                enum_payload_schema("item_id", &["field_tonic"]),
            ),
            ActionSchema::new("retreat", "Abandon the expedition", empty()),
        ]
    }

    fn membership_policy(&self) -> MembershipPolicy {
        MembershipPolicy::FixedAfterStart
    }

    fn action_windows(&self) -> Vec<ActionWindow> {
        self.action_windows_for_state(&self.initial_state())
    }

    fn action_windows_for_state(&self, envelope: &StateEnvelope) -> Vec<ActionWindow> {
        let Ok(state) = self.state(envelope) else {
            return Vec::new();
        };
        let schemas = match state.phase {
            TrpgPhase::ThornGate => vec!["investigate", "breach_gate", "recover", "retreat"],
            TrpgPhase::InnerSanctum => vec!["confront_guardian", "recover", "retreat"],
            TrpgPhase::Finished => return Vec::new(),
        };
        vec![ActionWindow::new(
            WINDOW_ID,
            WindowMode::Sequential,
            vec![ParticipantId::new(USER_ID)],
            schemas.into_iter().map(str::to_string).collect(),
        )]
    }

    fn reconstruct_windows_from_state(&self) -> bool {
        true
    }

    fn participants(&self, _state: &StateEnvelope) -> Vec<ParticipantId> {
        vec![ParticipantId::new(USER_ID)]
    }

    fn project_state(
        &self,
        participant: &ParticipantId,
        envelope: &StateEnvelope,
    ) -> serde_json::Value {
        if participant.as_str() != USER_ID {
            return serde_json::json!({"error": "unknown_trpg_participant"});
        }
        self.state(envelope)
            .and_then(|state| serde_json::to_value(state).map_err(|error| error.to_string()))
            .unwrap_or_else(|error| serde_json::json!({"error": error}))
    }

    fn validate_action(&self, input: &TransitionInput) -> Result<(), String> {
        let state = self.state(input.state)?;
        if input.action.intent.actor.as_str() != USER_ID {
            return Err("Thorn Ruins accepts direct actions only from the user".into());
        }
        if state.phase == TrpgPhase::Finished {
            return Err("The Thorn Ruins module is already finished".into());
        }
        match input.action.intent.schema_id.as_str() {
            "investigate" if state.phase == TrpgPhase::ThornGate && !state.gate_clue_found => {
                Self::require_check(input)
            }
            "investigate" if state.gate_clue_found => {
                Err("The gate rune has already been discovered".into())
            }
            "breach_gate" if state.phase == TrpgPhase::ThornGate => {
                if !state.gate_clue_found {
                    return Err("Discover the gate rune before attempting entry".into());
                }
                require_enum_payload(
                    &input.action.intent.payload,
                    "approach",
                    &["arcana", "force"],
                )?;
                Self::require_check(input)
            }
            "confront_guardian" if state.phase == TrpgPhase::InnerSanctum => {
                let approach = require_enum_payload(
                    &input.action.intent.payload,
                    "approach",
                    &["strike", "ward"],
                )?;
                if approach == "ward" && state.item_charges("ward_chalk") == 0 {
                    return Err("Ward approach requires an unused ward_chalk".into());
                }
                Self::require_check(input)
            }
            "recover" => {
                require_enum_payload(&input.action.intent.payload, "item_id", &["field_tonic"])?;
                if state.item_charges("field_tonic") == 0 {
                    return Err("No field_tonic charge remains".into());
                }
                if state.resources.hp == state.resources.max_hp
                    && state.resources.san == state.resources.max_san
                {
                    return Err("HP and SAN are already full".into());
                }
                Ok(())
            }
            "retreat" => Ok(()),
            other => Err(format!(
                "action '{other}' is not legal during {:?}",
                state.phase
            )),
        }
    }

    fn apply(&self, input: TransitionInput) -> TransitionOutput {
        let state = self
            .state(input.state)
            .expect("Thorn Ruins state was validated before apply");
        match input.action.intent.schema_id.as_str() {
            "investigate" => self.apply_investigate(input, state),
            "breach_gate" => self.apply_breach_gate(input, state),
            "confront_guardian" => self.apply_confront_guardian(input, state),
            "recover" => self.apply_recover(state),
            "retreat" => self.finish(
                state,
                "expedition_abandoned",
                "The explorer abandoned the Thorn Ruins expedition.",
                vec![],
            ),
            _ => TransitionOutput::new(self.envelope(&state)),
        }
    }
}

fn payload_string<'a>(payload: &'a serde_json::Value, field: &str) -> Option<&'a str> {
    payload.get(field).and_then(serde_json::Value::as_str)
}

fn require_enum_payload<'a>(
    payload: &'a serde_json::Value,
    field: &str,
    allowed: &[&str],
) -> Result<&'a str, String> {
    let value = payload_string(payload, field)
        .ok_or_else(|| format!("TRPG action payload requires string field '{field}'"))?;
    allowed
        .contains(&value)
        .then_some(value)
        .ok_or_else(|| format!("unsupported {field} '{value}'"))
}

fn enum_payload_schema(field: &str, values: &[&str]) -> serde_json::Value {
    serde_json::json!({
        "type": "object",
        "properties": {
            (field): {"type": "string", "enum": values}
        },
        "required": [field],
        "additionalProperties": false
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::activity::ActionIntent;
    use crate::engine::activity::{ProcessActionResult, ReplayRandomProvider};
    use crate::infra::database::sqlite_activity::SqliteActivityRepository;
    use crate::interface::ActivityStore;
    use crate::service::activity::ActivityService;
    use std::sync::Arc;

    fn engine_with_roll(id: &str, raw_roll: u64) -> crate::engine::activity::ActivityEngine {
        let store: Arc<dyn ActivityStore> =
            Arc::new(SqliteActivityRepository::new_in_memory().unwrap());
        let random = Arc::new(ReplayRandomProvider::new(vec![
            crate::domain::activity::RandomResult::new(
                CHECK_RANDOM_NAME,
                serde_json::json!(raw_roll),
            ),
        ]));
        let service = ActivityService::new(store, random);
        let engine = service
            .create_activity(id, Box::new(ThornRuinsCartridge))
            .unwrap();
        engine.transition_lifecycle("running").unwrap();
        engine
    }

    fn submit(
        engine: &mut crate::engine::activity::ActivityEngine,
        schema: &str,
        payload: serde_json::Value,
    ) -> ProcessActionResult {
        engine
            .process_action(ActionIntent::new(schema, USER_ID, payload))
            .unwrap()
    }

    fn state(engine: &crate::engine::activity::ActivityEngine) -> ThornRuinsState {
        serde_json::from_value(engine.current_state().unwrap().payload.clone()).unwrap()
    }

    #[test]
    fn declares_authoritative_state_and_phase_actions() {
        let cartridge = ThornRuinsCartridge;
        let state: ThornRuinsState =
            serde_json::from_value(cartridge.initial_state().payload).unwrap();
        assert_eq!(state.phase, TrpgPhase::ThornGate);
        assert_eq!(state.resources.hp, 10);
        assert_eq!(state.resources.san, 8);
        assert_eq!(state.item_charges("field_tonic"), 1);

        let schemas = cartridge.action_schemas();
        let investigate = schemas
            .iter()
            .find(|schema| schema.id == "investigate")
            .unwrap();
        assert_eq!(investigate.random_requests.len(), 1);
        assert!(schemas
            .iter()
            .find(|schema| schema.id == "breach_gate")
            .unwrap()
            .payload_schema["properties"]["approach"]
            .is_object());
        assert_eq!(
            cartridge.action_windows_for_state(&cartridge.initial_state())[0].allowed_schemas,
            vec!["investigate", "breach_gate", "recover", "retreat"]
        );
    }

    #[test]
    fn complete_module_can_win_and_replay_deterministically() {
        let mut engine = engine_with_roll("thorn_win", 19);
        assert!(matches!(
            submit(&mut engine, "investigate", serde_json::json!({})),
            ProcessActionResult::Accepted { .. }
        ));
        assert!(matches!(
            submit(
                &mut engine,
                "breach_gate",
                serde_json::json!({"approach": "arcana"})
            ),
            ProcessActionResult::Accepted { .. }
        ));
        assert!(matches!(
            submit(
                &mut engine,
                "confront_guardian",
                serde_json::json!({"approach": "ward"})
            ),
            ProcessActionResult::Accepted { .. }
        ));
        let terminal = submit(
            &mut engine,
            "confront_guardian",
            serde_json::json!({"approach": "strike"}),
        );
        assert!(matches!(
            terminal,
            ProcessActionResult::Accepted {
                terminal_result: Some(_),
                ..
            }
        ));
        let finished = state(&engine);
        assert_eq!(finished.outcome.as_deref(), Some("ruins_secured"));
        assert_eq!(finished.item_charges("ward_chalk"), 0);
        let expected_hash = engine.current_state().unwrap().content_hash.clone();
        assert_eq!(engine.replay_from(0).unwrap().content_hash, expected_hash);
    }

    #[test]
    fn failed_checks_can_end_the_module() {
        let mut engine = engine_with_roll("thorn_loss", 0);
        for _ in 0..3 {
            assert!(matches!(
                submit(&mut engine, "investigate", serde_json::json!({})),
                ProcessActionResult::Accepted {
                    terminal_result: None,
                    ..
                }
            ));
        }
        assert!(matches!(
            submit(&mut engine, "investigate", serde_json::json!({})),
            ProcessActionResult::Accepted {
                terminal_result: Some(_),
                ..
            }
        ));
        let finished = state(&engine);
        assert_eq!(finished.resources.san, 0);
        assert_eq!(finished.outcome.as_deref(), Some("expedition_failed"));
    }

    #[test]
    fn resources_and_inventory_can_change_only_through_legal_actions() {
        let mut engine = engine_with_roll("thorn_recover", 0);
        assert!(matches!(
            submit(
                &mut engine,
                "recover",
                serde_json::json!({"item_id": "field_tonic"})
            ),
            ProcessActionResult::Rejected { .. }
        ));
        submit(&mut engine, "investigate", serde_json::json!({}));
        assert!(matches!(
            submit(
                &mut engine,
                "recover",
                serde_json::json!({"item_id": "field_tonic"})
            ),
            ProcessActionResult::Accepted { .. }
        ));
        let recovered = state(&engine);
        assert_eq!(recovered.resources.san, 8);
        assert_eq!(recovered.item_charges("field_tonic"), 0);
        assert!(matches!(
            submit(
                &mut engine,
                "recover",
                serde_json::json!({"item_id": "field_tonic"})
            ),
            ProcessActionResult::Rejected { .. }
        ));
    }

    #[test]
    fn activity_can_pause_resume_and_retreat() {
        let mut engine = engine_with_roll("thorn_pause", 19);
        engine.transition_lifecycle("paused").unwrap();
        assert!(matches!(
            submit(&mut engine, "investigate", serde_json::json!({})),
            ProcessActionResult::InvalidWindow { .. }
        ));
        engine.transition_lifecycle("running").unwrap();
        assert!(matches!(
            submit(&mut engine, "retreat", serde_json::json!({})),
            ProcessActionResult::Accepted {
                terminal_result: Some(_),
                ..
            }
        ));
        assert_eq!(
            state(&engine).outcome.as_deref(),
            Some("expedition_abandoned")
        );
    }
}
