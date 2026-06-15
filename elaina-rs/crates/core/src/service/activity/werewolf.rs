//! Authoritative V6.1 Werewolf Activity cartridge.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::domain::activity::{
    ActionSchema, ActionWindow, ActionWindowChange, Cartridge, CartridgeEvent, CartridgeId,
    MembershipPolicy, ParticipantId, StateEnvelope, TeamId, TerminalResult, TransitionInput,
    TransitionOutput, VisibilityScope, WindowChangeKind, WindowMode,
};
use crate::engine::activity::RandomProvider;

pub const WEREWOLF_CARTRIDGE_PREFIX: &str = "stardust.werewolf.standard7";
pub const WEREWOLF_RANDOM_CARTRIDGE_ID: &str = "stardust.werewolf.standard7.random";
const USER_ID: &str = "user";
const PLAYER_IDS: [&str; 7] = [
    USER_ID, "elaina", "saya", "amnesia", "sheila", "fran", "mina",
];
const STANDARD_7_ROLE_POOL: [WerewolfRole; 7] = [
    WerewolfRole::Wolf,
    WerewolfRole::Wolf,
    WerewolfRole::Seer,
    WerewolfRole::Witch,
    WerewolfRole::Hunter,
    WerewolfRole::Guard,
    WerewolfRole::Villager,
];
const WEREWOLF_WINDOW_ID: &str = "werewolf_turn";

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum WerewolfRole {
    Wolf,
    Seer,
    Witch,
    Hunter,
    Guard,
    Villager,
}

impl WerewolfRole {
    pub fn from_variant(value: &str) -> Option<Self> {
        match value {
            "wolf" => Some(Self::Wolf),
            "seer" => Some(Self::Seer),
            "witch" => Some(Self::Witch),
            "hunter" => Some(Self::Hunter),
            "guard" => Some(Self::Guard),
            "villager" => Some(Self::Villager),
            _ => None,
        }
    }

    fn team(self) -> &'static str {
        if self == Self::Wolf {
            "wolves"
        } else {
            "good"
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum WerewolfPhase {
    Night,
    DayVote,
    HunterShot,
    Finished,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WerewolfSetup {
    pub variant: String,
    pub players: Vec<String>,
    pub user_role: WerewolfRole,
    pub win_rule: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WerewolfState {
    pub setup: WerewolfSetup,
    pub phase: WerewolfPhase,
    pub round: u32,
    pub roles: BTreeMap<String, WerewolfRole>,
    pub alive: BTreeMap<String, bool>,
    pub inspections: BTreeMap<String, WerewolfRole>,
    pub witch_save_available: bool,
    pub witch_poison_available: bool,
    pub last_guarded_target: Option<String>,
    pub pending_hunter: Option<String>,
    pub last_deaths: Vec<String>,
    pub last_vote_tally: BTreeMap<String, u32>,
    pub winner: Option<String>,
    #[serde(default)]
    pub pending_night_actions: BTreeMap<String, serde_json::Value>,
    #[serde(default)]
    pub pending_votes: BTreeMap<String, String>,
}

impl WerewolfState {
    fn standard_7(user_role: WerewolfRole) -> Self {
        let mut remaining = STANDARD_7_ROLE_POOL.to_vec();
        let remove_at = remaining
            .iter()
            .position(|role| *role == user_role)
            .expect("standard seven-player setup contains every selectable role");
        remaining.remove(remove_at);

        let mut roles = BTreeMap::new();
        roles.insert(USER_ID.to_string(), user_role);
        for (id, role) in PLAYER_IDS.iter().skip(1).zip(remaining) {
            roles.insert((*id).to_string(), role);
        }
        let alive = PLAYER_IDS
            .iter()
            .map(|id| ((*id).to_string(), true))
            .collect();

        Self {
            setup: WerewolfSetup {
                variant: "standard_7_edge_elimination".into(),
                players: PLAYER_IDS.iter().map(|id| (*id).to_string()).collect(),
                user_role,
                win_rule: "wolves win when all gods or all villagers are eliminated; good wins when all wolves are eliminated".into(),
            },
            phase: WerewolfPhase::Night,
            round: 1,
            roles,
            alive,
            inspections: BTreeMap::new(),
            witch_save_available: true,
            witch_poison_available: true,
            last_guarded_target: None,
            pending_hunter: None,
            last_deaths: Vec::new(),
            last_vote_tally: BTreeMap::new(),
            winner: None,
            pending_night_actions: BTreeMap::new(),
            pending_votes: BTreeMap::new(),
        }
    }

    fn role(&self, id: &str) -> Option<WerewolfRole> {
        self.roles.get(id).copied()
    }

    fn is_alive(&self, id: &str) -> bool {
        self.alive.get(id).copied().unwrap_or(false)
    }

    fn living_ids(&self) -> Vec<String> {
        self.setup
            .players
            .iter()
            .filter(|id| self.is_alive(id))
            .cloned()
            .collect()
    }

    fn first_living_matching(
        &self,
        mut predicate: impl FnMut(&str, WerewolfRole) -> bool,
    ) -> Option<String> {
        self.setup.players.iter().find_map(|id| {
            let role = self.role(id)?;
            (self.is_alive(id) && predicate(id, role)).then(|| id.clone())
        })
    }
}

pub struct WerewolfCartridge {
    cartridge_id: String,
    initial_state: WerewolfState,
}

impl WerewolfCartridge {
    pub fn standard_7(user_role: WerewolfRole) -> Self {
        Self {
            cartridge_id: format!("{WEREWOLF_CARTRIDGE_PREFIX}.{}", role_variant(user_role)),
            initial_state: WerewolfState::standard_7(user_role),
        }
    }

    pub fn random_standard_7(random_provider: &dyn RandomProvider) -> Self {
        let result = random_provider.random_int(
            "werewolf.standard7.user_role",
            STANDARD_7_ROLE_POOL.len() as u64,
        );
        let index = result
            .value
            .as_u64()
            .and_then(|value| usize::try_from(value).ok())
            .filter(|index| *index < STANDARD_7_ROLE_POOL.len())
            .unwrap_or(0);
        Self::standard_7(STANDARD_7_ROLE_POOL[index])
    }

    pub fn from_id(id: &str) -> Option<Self> {
        let role = id
            .strip_prefix(&format!("{WEREWOLF_CARTRIDGE_PREFIX}."))
            .and_then(WerewolfRole::from_variant)?;
        Some(Self::standard_7(role))
    }

    pub fn from_legacy_state(value: &serde_json::Value) -> Result<Self, String> {
        let roles_value = value
            .get("roles")
            .and_then(serde_json::Value::as_object)
            .ok_or_else(|| "legacy Werewolf state is missing roles".to_string())?;
        let alive_value = value
            .get("alive")
            .and_then(serde_json::Value::as_object)
            .ok_or_else(|| "legacy Werewolf state is missing alive map".to_string())?;
        let user_role = roles_value
            .get(USER_ID)
            .and_then(serde_json::Value::as_str)
            .and_then(parse_legacy_role)
            .ok_or_else(|| "legacy Werewolf user role is unsupported".to_string())?;
        let mut cartridge = Self::standard_7(user_role);
        let state = &mut cartridge.initial_state;
        state.setup.variant = "legacy_supported_import".into();
        state.setup.players = roles_value.keys().cloned().collect();
        state.roles = roles_value
            .iter()
            .map(|(id, role)| {
                role.as_str()
                    .and_then(parse_legacy_role)
                    .map(|role| (id.clone(), role))
                    .ok_or_else(|| format!("legacy Werewolf role for '{id}' is unsupported"))
            })
            .collect::<Result<_, _>>()?;
        state.alive = state
            .setup
            .players
            .iter()
            .map(|id| {
                (
                    id.clone(),
                    alive_value
                        .get(id)
                        .and_then(serde_json::Value::as_bool)
                        .unwrap_or(true),
                )
            })
            .collect();
        state.inspections = value
            .get("inspections")
            .and_then(serde_json::Value::as_object)
            .map(|inspections| {
                inspections
                    .iter()
                    .filter_map(|(id, result)| {
                        let role = match result.as_str()? {
                            "狼人" | "wolf" => WerewolfRole::Wolf,
                            "好人" | "good" => WerewolfRole::Villager,
                            other => parse_legacy_role(other)?,
                        };
                        Some((id.clone(), role))
                    })
                    .collect()
            })
            .unwrap_or_default();
        state.round = value
            .get("round")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(1) as u32;
        state.phase = match value
            .get("phase")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("night_start")
        {
            "hunter_shoot" => WerewolfPhase::HunterShot,
            "day_announce" | "day_discussion" | "day_voting" => WerewolfPhase::DayVote,
            "game_over" => WerewolfPhase::Finished,
            _ => WerewolfPhase::Night,
        };
        state.witch_save_available = !value
            .get("witchSaveUsed")
            .or_else(|| value.get("witch_save_used"))
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false);
        state.witch_poison_available = !value
            .get("witchPoisonUsed")
            .or_else(|| value.get("witch_poison_used"))
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false);
        state.last_guarded_target = value
            .get("lastGuardedTarget")
            .or_else(|| value.get("last_guarded_target"))
            .and_then(serde_json::Value::as_str)
            .map(str::to_string);
        if state.phase == WerewolfPhase::HunterShot {
            let hunter = state
                .roles
                .iter()
                .find_map(|(id, role)| (*role == WerewolfRole::Hunter).then(|| id.clone()))
                .ok_or_else(|| "legacy hunter-shot phase has no hunter".to_string())?;
            if hunter != USER_ID || state.is_alive(USER_ID) {
                return Err(
                    "legacy hunter-shot phase is supported only when the dead user is the pending hunter"
                        .into(),
                );
            }
            state.pending_hunter = Some(hunter);
        }
        if state.phase == WerewolfPhase::Finished {
            state.winner = winner(state)
                .map(str::to_string)
                .ok_or_else(|| "legacy finished state has no derivable winner".to_string())?
                .into();
        }
        Ok(cartridge)
    }

    fn state(&self, envelope: &StateEnvelope) -> Result<WerewolfState, String> {
        serde_json::from_value(envelope.payload.clone())
            .map_err(|error| format!("invalid Werewolf state: {error}"))
    }

    fn envelope(&self, state: &WerewolfState) -> StateEnvelope {
        StateEnvelope::new(
            self.cartridge_id.clone(),
            serde_json::to_value(state).expect("Werewolf state is serializable"),
        )
        .with_versions(self.ruleset_version(), self.state_schema_version())
    }

    fn close_window() -> Vec<ActionWindowChange> {
        vec![ActionWindowChange::new(
            WEREWOLF_WINDOW_ID,
            WindowChangeKind::Close,
        )]
    }

    fn finish_output(
        &self,
        mut state: WerewolfState,
        winner: &str,
        mut events: Vec<CartridgeEvent>,
    ) -> TransitionOutput {
        state.phase = WerewolfPhase::Finished;
        state.winner = Some(winner.to_string());
        events.push(CartridgeEvent::new(
            "game_finished",
            serde_json::json!({
                "winner": winner,
                "roles": state.roles,
                "alive": state.alive,
                "round": state.round,
            }),
            VisibilityScope::Public,
        ));
        TransitionOutput::new(self.envelope(&state))
            .with_events(events)
            .with_window_changes(Self::close_window())
            .with_terminal(TerminalResult::new(
                format!("{winner}_win"),
                format!("{winner} team wins"),
                serde_json::json!({
                    "winner": winner,
                    "roles": state.roles,
                    "alive": state.alive,
                    "round": state.round,
                }),
            ))
    }

    fn apply_night(&self, input: TransitionInput, mut state: WerewolfState) -> TransitionOutput {
        let actor = input.action.intent.actor.as_str();
        let payload = &input.action.intent.payload;

        if input.action.intent.schema_id == "night_action" {
            state
                .pending_night_actions
                .insert(actor.to_string(), payload.clone());
        }

        let required_participants = self
            .action_windows_for_state(input.state)
            .into_iter()
            .find(|w| w.id.as_str() == WEREWOLF_WINDOW_ID)
            .map(|w| w.participants)
            .unwrap_or_default();

        let all_submitted = required_participants
            .iter()
            .all(|p| state.pending_night_actions.contains_key(p.as_str()));

        if !all_submitted && input.action.intent.schema_id != "advance" {
            return TransitionOutput::new(self.envelope(&state));
        }

        let mut events = Vec::new();
        let mut wolf_targets = BTreeMap::new();
        let mut seer_target = None;
        let mut seer_actor = None;
        let mut guard_target = None;
        let mut witch_save = false;
        let mut poison_target = None;

        for (p, action_payload) in &state.pending_night_actions {
            let role = state.role(p).unwrap();
            match role {
                WerewolfRole::Wolf => {
                    if let Some(t) = payload_target(action_payload) {
                        wolf_targets.insert(t, ());
                    }
                }
                WerewolfRole::Seer => {
                    seer_target = payload_target(action_payload);
                    seer_actor = Some(p.clone());
                }
                WerewolfRole::Guard => {
                    guard_target = payload_target(action_payload);
                }
                WerewolfRole::Witch => {
                    if action_payload
                        .get("save")
                        .and_then(serde_json::Value::as_bool)
                        .unwrap_or(false)
                        && state.witch_save_available
                    {
                        witch_save = true;
                        state.witch_save_available = false;
                    }
                    if let Some(t) = action_payload
                        .get("poison_target")
                        .and_then(serde_json::Value::as_str)
                    {
                        if state.witch_poison_available {
                            poison_target = Some(t.to_string());
                            state.witch_poison_available = false;
                        }
                    }
                }
                _ => {}
            }
        }

        state.pending_night_actions.clear();

        let wolf_target = wolf_targets.keys().next().cloned();
        if let Some(target) = &wolf_target {
            events.push(CartridgeEvent::new(
                "wolf_target_selected",
                serde_json::json!({"target": target}),
                VisibilityScope::Team(TeamId::new("wolves")),
            ));
        }

        if let Some(target) = seer_target {
            if let Some(actor) = seer_actor {
                let role = state.role(&target).expect("validated inspection target");
                state.inspections.insert(target.clone(), role);
                events.push(CartridgeEvent::new(
                    "inspection_result",
                    serde_json::json!({"target": target, "is_wolf": role == WerewolfRole::Wolf}),
                    VisibilityScope::Participant(ParticipantId::new(&actor)),
                ));
            }
        }

        let mut deaths = Vec::new();
        if let Some(target) = &wolf_target {
            let guarded = guard_target.as_deref() == Some(target);
            let saved = witch_save;
            if (!guarded && !saved) || (guarded && saved) {
                kill(&mut state, target, &mut deaths);
            }
        }
        if let Some(target) = &poison_target {
            kill(&mut state, target, &mut deaths);
        }

        state.last_guarded_target = guard_target;
        state.last_deaths = deaths.clone();
        state.last_vote_tally.clear();
        events.push(CartridgeEvent::new(
            "night_resolved",
            serde_json::json!({"round": state.round, "deaths": deaths}),
            VisibilityScope::Public,
        ));

        if let Some(hunter) = dead_hunter(&state, &deaths) {
            state.phase = WerewolfPhase::HunterShot;
            state.pending_hunter = Some(hunter);
            return TransitionOutput::new(self.envelope(&state))
                .with_events(events)
                .with_window_changes(Self::close_window());
        }

        if let Some(winner) = winner(&state) {
            return self.finish_output(state, winner, events);
        }
        state.phase = WerewolfPhase::DayVote;
        TransitionOutput::new(self.envelope(&state))
            .with_events(events)
            .with_window_changes(Self::close_window())
    }
    fn apply_vote(&self, input: TransitionInput, mut state: WerewolfState) -> TransitionOutput {
        let actor = input.action.intent.actor.as_str();

        if input.action.intent.schema_id == "vote" {
            if let Some(target) = payload_target(&input.action.intent.payload) {
                state.pending_votes.insert(actor.to_string(), target);
            }
        }

        let required_participants = self
            .action_windows_for_state(input.state)
            .into_iter()
            .find(|w| w.id.as_str() == WEREWOLF_WINDOW_ID)
            .map(|w| w.participants)
            .unwrap_or_default();

        let all_submitted = required_participants
            .iter()
            .all(|p| state.pending_votes.contains_key(p.as_str()));

        if !all_submitted && input.action.intent.schema_id != "advance" {
            return TransitionOutput::new(self.envelope(&state));
        }

        let mut tally = BTreeMap::new();
        for target in state.pending_votes.values() {
            *tally.entry(target.clone()).or_insert(0) += 1;
        }
        let max = tally.values().copied().max().unwrap_or(0);
        let leaders = tally
            .iter()
            .filter_map(|(id, count)| (*count == max).then(|| id.clone()))
            .collect::<Vec<_>>();
        let victim = (leaders.len() == 1).then(|| leaders[0].clone());
        let mut deaths = Vec::new();
        if let Some(victim) = &victim {
            kill(&mut state, victim, &mut deaths);
        }
        state.last_deaths = deaths.clone();
        state.last_vote_tally = tally.clone();

        let events = vec![CartridgeEvent::new(
            "vote_resolved",
            serde_json::json!({"votes": state.pending_votes, "tally": tally, "victim": victim}),
            VisibilityScope::Public,
        )];

        let mut output_events = events.clone();
        state.pending_votes.clear();

        if let Some(hunter) = dead_hunter(&state, &deaths) {
            state.phase = WerewolfPhase::HunterShot;
            state.pending_hunter = Some(hunter);
            return TransitionOutput::new(self.envelope(&state))
                .with_events(output_events)
                .with_window_changes(Self::close_window());
        }
        if let Some(winner) = winner(&state) {
            return self.finish_output(state, winner, output_events);
        }
        state.phase = WerewolfPhase::Night;
        state.round += 1;
        TransitionOutput::new(self.envelope(&state))
            .with_events(output_events)
            .with_window_changes(Self::close_window())
    }
    fn apply_hunter_shot(
        &self,
        input: TransitionInput,
        mut state: WerewolfState,
    ) -> TransitionOutput {
        let target = payload_target(&input.action.intent.payload).expect("validated hunter target");
        let mut deaths = Vec::new();
        kill(&mut state, &target, &mut deaths);
        state.pending_hunter = None;
        state.last_deaths = deaths;
        let events = vec![CartridgeEvent::new(
            "hunter_shot",
            serde_json::json!({"hunter": input.action.intent.actor.as_str(), "target": target}),
            VisibilityScope::Public,
        )];
        if let Some(winner) = winner(&state) {
            return self.finish_output(state, winner, events);
        }
        state.phase = WerewolfPhase::DayVote;
        TransitionOutput::new(self.envelope(&state))
            .with_events(events)
            .with_window_changes(Self::close_window())
    }
}

impl Cartridge for WerewolfCartridge {
    fn cartridge_id(&self) -> CartridgeId {
        CartridgeId::new(self.cartridge_id.clone())
    }

    fn ruleset_version(&self) -> crate::domain::activity::RulesetVersion {
        crate::domain::activity::RulesetVersion::new("1.0.0")
    }

    fn state_schema_version(&self) -> crate::domain::activity::StateSchemaVersion {
        crate::domain::activity::StateSchemaVersion::new("1.0.0")
    }

    fn initial_state(&self) -> StateEnvelope {
        self.envelope(&self.initial_state)
    }

    fn action_schemas(&self) -> Vec<ActionSchema> {
        vec![
            ActionSchema::new(
                "night_action",
                "Submit the user's role-specific night action",
                serde_json::json!({
                    "type": "object",
                    "properties": {
                        "target": {"type": "string"},
                        "save": {"type": "boolean"},
                        "poison_target": {"type": ["string", "null"]}
                    },
                    "additionalProperties": false
                }),
            ),
            ActionSchema::new("vote", "Vote to eliminate a living player", target_schema()),
            ActionSchema::new(
                "hunter_shoot",
                "Hunter shoots one living player after death",
                target_schema(),
            ),
            ActionSchema::new(
                "advance",
                "Advance scripted controllers while the user is dead",
                serde_json::json!({"type": "object", "additionalProperties": false}),
            ),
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
        let (mode, schemas, participants) = match state.phase {
            WerewolfPhase::Night => {
                let required: Vec<ParticipantId> = state
                    .setup
                    .players
                    .iter()
                    .filter(|id| {
                        if !state.is_alive(id) {
                            return false;
                        }
                        let role = state.role(id).unwrap();
                        matches!(
                            role,
                            WerewolfRole::Wolf
                                | WerewolfRole::Seer
                                | WerewolfRole::Witch
                                | WerewolfRole::Guard
                        )
                    })
                    .map(|id| ParticipantId::new(id.clone()))
                    .collect();
                if required.is_empty() {
                    (
                        WindowMode::Sequential,
                        vec!["advance".into()],
                        vec![ParticipantId::new(USER_ID)],
                    )
                } else {
                    (
                        WindowMode::SimultaneousSealed,
                        vec!["night_action".into()],
                        required,
                    )
                }
            }
            WerewolfPhase::DayVote => {
                let required: Vec<ParticipantId> = state
                    .living_ids()
                    .into_iter()
                    .map(ParticipantId::new)
                    .collect();
                if required.is_empty() {
                    (
                        WindowMode::Sequential,
                        vec!["advance".into()],
                        vec![ParticipantId::new(USER_ID)],
                    )
                } else {
                    (
                        WindowMode::SimultaneousSealed,
                        vec!["vote".into()],
                        required,
                    )
                }
            }
            WerewolfPhase::HunterShot => {
                if let Some(hunter) = &state.pending_hunter {
                    (
                        WindowMode::Reaction,
                        vec!["hunter_shoot".into()],
                        vec![ParticipantId::new(hunter.clone())],
                    )
                } else {
                    return Vec::new();
                }
            }
            WerewolfPhase::Finished => return Vec::new(),
        };
        vec![ActionWindow::new(
            WEREWOLF_WINDOW_ID,
            mode,
            participants,
            schemas,
        )]
    }

    fn reconstruct_windows_from_state(&self) -> bool {
        true
    }

    fn participants(&self, state: &StateEnvelope) -> Vec<ParticipantId> {
        self.state(state)
            .map(|state| {
                state
                    .setup
                    .players
                    .into_iter()
                    .map(ParticipantId::new)
                    .collect()
            })
            .unwrap_or_default()
    }

    fn participant_teams(&self, participant: &ParticipantId, state: &StateEnvelope) -> Vec<TeamId> {
        self.state(state)
            .ok()
            .and_then(|state| state.role(participant.as_str()))
            .map(|role| vec![TeamId::new(role.team())])
            .unwrap_or_default()
    }

    fn project_state(
        &self,
        participant: &ParticipantId,
        envelope: &StateEnvelope,
    ) -> serde_json::Value {
        let Ok(state) = self.state(envelope) else {
            return serde_json::json!({"error": "invalid_werewolf_state"});
        };
        let id = participant.as_str();
        let role = state.role(id);
        let reveal_roles = state.phase == WerewolfPhase::Finished;
        let players = state
            .setup
            .players
            .iter()
            .map(|player_id| {
                serde_json::json!({
                    "id": player_id,
                    "alive": state.is_alive(player_id),
                    "role": reveal_roles.then(|| state.role(player_id)).flatten(),
                })
            })
            .collect::<Vec<_>>();
        let known_wolves = (role == Some(WerewolfRole::Wolf))
            .then(|| {
                state
                    .roles
                    .iter()
                    .filter_map(|(player_id, player_role)| {
                        (*player_role == WerewolfRole::Wolf).then(|| player_id.clone())
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let night_victim = (role == Some(WerewolfRole::Witch)
            && state.phase == WerewolfPhase::Night)
            .then(|| {
                state.first_living_matching(|_, target_role| target_role != WerewolfRole::Wolf)
            })
            .flatten();
        serde_json::json!({
            "variant": state.setup.variant,
            "phase": state.phase,
            "round": state.round,
            "pending_night_actions": state.pending_night_actions.keys().collect::<Vec<_>>(),
            "pending_votes": state.pending_votes.keys().collect::<Vec<_>>(),
            "user": {
                "id": id,
                "role": role,
                "alive": state.is_alive(id),
                "team": role.map(WerewolfRole::team),
            },
            "players": players,
            "known_wolves": known_wolves,
            "inspections": if role == Some(WerewolfRole::Seer) { serde_json::to_value(&state.inspections).unwrap_or_default() } else { serde_json::json!({}) },
            "witch": if role == Some(WerewolfRole::Witch) { serde_json::json!({"save_available": state.witch_save_available, "poison_available": state.witch_poison_available}) } else { serde_json::Value::Null },
            "night_victim": night_victim,
            "guard": if role == Some(WerewolfRole::Guard) { serde_json::json!({"last_guarded_target": state.last_guarded_target}) } else { serde_json::Value::Null },
            "pending_hunter": state.pending_hunter.as_deref() == Some(id),
            "last_deaths": state.last_deaths,
            "last_vote_tally": state.last_vote_tally,
            "winner": state.winner,
        })
    }

    fn validate_action(&self, input: &TransitionInput) -> Result<(), String> {
        let state = self.state(input.state)?;
        let actor = input.action.intent.actor.as_str();
        let schema = input.action.intent.schema_id.as_str();
        match (state.phase, schema) {
            (WerewolfPhase::Night, "advance") | (WerewolfPhase::DayVote, "advance") => Ok(()),
            (WerewolfPhase::Night, "night_action") if state.is_alive(actor) => {
                validate_night_payload(&state, actor, &input.action.intent.payload)
            }
            (WerewolfPhase::DayVote, "vote") if state.is_alive(actor) => {
                validate_target(&state, actor, &input.action.intent.payload, false, false)
            }
            (WerewolfPhase::HunterShot, "hunter_shoot")
                if state.pending_hunter.as_deref() == Some(actor) =>
            {
                validate_target(&state, actor, &input.action.intent.payload, false, false)
            }
            _ => Err(format!(
                "action '{schema}' is not legal during {:?}",
                state.phase
            )),
        }
    }

    fn apply(&self, input: TransitionInput) -> TransitionOutput {
        let state = self
            .state(input.state)
            .expect("Werewolf state was validated before apply");
        match state.phase {
            WerewolfPhase::Night => self.apply_night(input, state),
            WerewolfPhase::DayVote => self.apply_vote(input, state),
            WerewolfPhase::HunterShot => self.apply_hunter_shot(input, state),
            WerewolfPhase::Finished => TransitionOutput::new(self.envelope(&state)),
        }
    }

    fn action_visibility(&self, _input: &TransitionInput) -> VisibilityScope {
        // Participant projections never expose the action payload. Keeping the
        // envelope public allows public resolution and terminal cartridge
        // events through while their secret sub-events remain independently
        // scoped to a participant or team.
        VisibilityScope::Public
    }
}

fn target_schema() -> serde_json::Value {
    serde_json::json!({
        "type": "object",
        "required": ["target"],
        "properties": {"target": {"type": "string"}},
        "additionalProperties": false
    })
}

fn role_variant(role: WerewolfRole) -> &'static str {
    match role {
        WerewolfRole::Wolf => "wolf",
        WerewolfRole::Seer => "seer",
        WerewolfRole::Witch => "witch",
        WerewolfRole::Hunter => "hunter",
        WerewolfRole::Guard => "guard",
        WerewolfRole::Villager => "villager",
    }
}

fn parse_legacy_role(value: &str) -> Option<WerewolfRole> {
    match value {
        "狼人" | "wolf" => Some(WerewolfRole::Wolf),
        "预言家" | "seer" => Some(WerewolfRole::Seer),
        "女巫" | "witch" => Some(WerewolfRole::Witch),
        "猎人" | "hunter" => Some(WerewolfRole::Hunter),
        "守卫" | "guard" => Some(WerewolfRole::Guard),
        "村民" | "villager" => Some(WerewolfRole::Villager),
        _ => None,
    }
}

fn payload_target(payload: &serde_json::Value) -> Option<String> {
    payload
        .get("target")
        .and_then(serde_json::Value::as_str)
        .map(str::to_string)
}

fn validate_target(
    state: &WerewolfState,
    actor: &str,
    payload: &serde_json::Value,
    allow_self: bool,
    require_non_wolf: bool,
) -> Result<(), String> {
    let target = payload_target(payload).ok_or_else(|| "target is required".to_string())?;
    if !state.is_alive(&target) {
        return Err(format!("target '{target}' is not alive"));
    }
    if !allow_self && target == actor {
        return Err("target cannot be the actor".into());
    }
    if require_non_wolf && state.role(&target) == Some(WerewolfRole::Wolf) {
        return Err("wolves cannot target a wolf teammate".into());
    }
    Ok(())
}

fn validate_night_payload(
    state: &WerewolfState,
    actor: &str,
    payload: &serde_json::Value,
) -> Result<(), String> {
    match state.role(actor).expect("Werewolf setup has actor role") {
        WerewolfRole::Wolf => validate_target(state, actor, payload, false, true),
        WerewolfRole::Seer => validate_target(state, actor, payload, false, false),
        WerewolfRole::Guard => {
            validate_target(state, actor, payload, true, false)?;
            if payload_target(payload).as_deref() == state.last_guarded_target.as_deref() {
                return Err("guard cannot protect the same target on consecutive nights".into());
            }
            Ok(())
        }
        WerewolfRole::Witch => {
            let save = payload
                .get("save")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false);
            if save && !state.witch_save_available {
                return Err("witch save potion has already been used".into());
            }
            if let Some(target) = payload
                .get("poison_target")
                .and_then(serde_json::Value::as_str)
            {
                if !state.witch_poison_available {
                    return Err("witch poison has already been used".into());
                }
                if !state.is_alive(target) || target == USER_ID {
                    return Err("witch poison target must be another living player".into());
                }
            }
            Ok(())
        }
        WerewolfRole::Hunter | WerewolfRole::Villager => Ok(()),
    }
}

fn kill(state: &mut WerewolfState, target: &str, deaths: &mut Vec<String>) {
    if state.is_alive(target) {
        state.alive.insert(target.to_string(), false);
        deaths.push(target.to_string());
    }
}

fn dead_hunter(state: &WerewolfState, deaths: &[String]) -> Option<String> {
    deaths
        .iter()
        .find(|id| state.role(id) == Some(WerewolfRole::Hunter))
        .cloned()
}

fn winner(state: &WerewolfState) -> Option<&'static str> {
    let mut alive_wolves = 0;
    let mut alive_gods = 0;
    let mut alive_villagers = 0;
    for (id, role) in &state.roles {
        if !state.is_alive(id) {
            continue;
        }
        match role {
            WerewolfRole::Wolf => alive_wolves += 1,
            WerewolfRole::Villager => alive_villagers += 1,
            _ => alive_gods += 1,
        }
    }
    if alive_wolves == 0 {
        Some("good")
    } else if alive_gods == 0
        || alive_villagers == 0
        || alive_wolves >= alive_gods + alive_villagers
    {
        Some("wolves")
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::activity::{ActionIntent, LogicalTime, ValidatedAction};

    fn input<'a>(
        state: &'a StateEnvelope,
        schema: &str,
        payload: serde_json::Value,
    ) -> (ValidatedAction, StateEnvelope) {
        let action = ValidatedAction::new(
            "test_action",
            ActionIntent::new(schema, USER_ID, payload),
            WEREWOLF_WINDOW_ID,
            LogicalTime::new(0),
        );
        (action, state.clone())
    }

    #[test]
    fn participant_projection_hides_other_roles() {
        let cartridge = WerewolfCartridge::standard_7(WerewolfRole::Seer);
        let state = cartridge.initial_state();
        let projection = cartridge.project_state(&ParticipantId::new(USER_ID), &state);
        assert_eq!(projection["user"]["role"], "seer");
        assert!(projection["players"]
            .as_array()
            .unwrap()
            .iter()
            .all(|player| player["role"].is_null()));
        assert_eq!(projection["known_wolves"], serde_json::json!([]));
    }

    #[test]
    fn phase_windows_declare_sealed_and_reaction_modes() {
        let cartridge = WerewolfCartridge::standard_7(WerewolfRole::Hunter);
        let night = cartridge.action_windows_for_state(&cartridge.initial_state());
        assert_eq!(night[0].mode, WindowMode::SimultaneousSealed);

        let mut state = cartridge.initial_state.clone();
        state.phase = WerewolfPhase::HunterShot;
        state.alive.insert(USER_ID.into(), false);
        state.pending_hunter = Some(USER_ID.into());
        let hunter = cartridge.action_windows_for_state(&cartridge.envelope(&state));
        assert_eq!(hunter[0].mode, WindowMode::Reaction);
    }

    #[test]
    fn night_action_envelope_is_public_while_secret_events_stay_scoped() {
        let cartridge = WerewolfCartridge::standard_7(WerewolfRole::Seer);
        let state = cartridge.initial_state();
        let target = cartridge
            .initial_state
            .roles
            .iter()
            .find_map(|(id, role)| (*role == WerewolfRole::Wolf).then(|| id.clone()))
            .unwrap();
        let (mut action, mut cur_state) = input(
            &state,
            "night_action",
            serde_json::json!({"target": target}),
        );
        let mut output = cartridge.apply(TransitionInput::new(
            &action,
            &cur_state,
            &[],
            LogicalTime::new(0),
        ));

        let required: Vec<_> = cartridge.action_windows_for_state(&output.new_state)[0]
            .participants
            .iter()
            .map(|p| p.as_str().to_string())
            .collect();
        for p in required {
            if p == USER_ID {
                continue;
            }
            cur_state = output.new_state;
            action.intent.actor = ParticipantId::new(p.clone());
            output = cartridge.apply(TransitionInput::new(
                &action,
                &cur_state,
                &[],
                LogicalTime::new(0),
            ));
        }

        assert!(output
            .cartridge_events
            .iter()
            .any(|event| event.kind == "inspection_result"
                && matches!(event.visibility, VisibilityScope::Participant(_))));
    }

    #[test]
    fn wolf_cannot_target_teammate() {
        let cartridge = WerewolfCartridge::standard_7(WerewolfRole::Wolf);
        let state = cartridge.initial_state();
        let wolf_teammate = cartridge
            .initial_state
            .roles
            .iter()
            .find_map(|(id, role)| {
                (*role == WerewolfRole::Wolf && id != USER_ID).then(|| id.clone())
            })
            .unwrap();
        let (action, state) = input(
            &state,
            "night_action",
            serde_json::json!({"target": wolf_teammate}),
        );
        let transition = TransitionInput::new(&action, &state, &[], LogicalTime::new(0));
        assert!(cartridge.validate_action(&transition).is_err());
    }

    #[test]
    fn seer_night_projection_reveals_only_inspection() {
        let cartridge = WerewolfCartridge::standard_7(WerewolfRole::Seer);
        let state = cartridge.initial_state();
        let target = cartridge
            .initial_state
            .roles
            .iter()
            .find_map(|(id, role)| (*role == WerewolfRole::Wolf).then(|| id.clone()))
            .unwrap();
        let (mut action, mut cur_state) = input(
            &state,
            "night_action",
            serde_json::json!({"target": target.clone()}),
        );
        let mut output = cartridge.apply(TransitionInput::new(
            &action,
            &cur_state,
            &[],
            LogicalTime::new(0),
        ));

        let required: Vec<_> = cartridge.action_windows_for_state(&output.new_state)[0]
            .participants
            .iter()
            .map(|p| p.as_str().to_string())
            .collect();
        for p in required {
            if p == USER_ID {
                continue;
            }
            cur_state = output.new_state;
            action.intent.actor = ParticipantId::new(p.clone());
            output = cartridge.apply(TransitionInput::new(
                &action,
                &cur_state,
                &[],
                LogicalTime::new(0),
            ));
        }

        let projection = cartridge.project_state(&ParticipantId::new(USER_ID), &output.new_state);
        assert_eq!(projection["inspections"][target], "wolf");
        assert_eq!(projection["phase"], "day_vote");
    }

    #[test]
    fn legacy_supported_state_converts_to_authoritative_state() {
        let cartridge = WerewolfCartridge::from_legacy_state(&serde_json::json!({
            "phase": "day_voting",
            "round": 3,
            "roles": {
                "user": "预言家",
                "elaina": "狼人",
                "saya": "村民",
                "amnesia": "女巫"
            },
            "alive": {
                "user": true,
                "elaina": true,
                "saya": false,
                "amnesia": true
            },
            "inspections": {"elaina": "狼人", "saya": "好人"},
            "witchSaveUsed": true
        }))
        .unwrap();
        assert_eq!(cartridge.initial_state.phase, WerewolfPhase::DayVote);
        assert!(!cartridge.initial_state.witch_save_available);
        assert_eq!(cartridge.initial_state.round, 3);
        assert_eq!(
            cartridge.initial_state.inspections["elaina"],
            WerewolfRole::Wolf
        );
        assert_eq!(
            cartridge.initial_state.inspections["saya"],
            WerewolfRole::Villager
        );
    }

    #[test]
    fn legacy_user_hunter_reaction_restores_pending_action() {
        let cartridge = WerewolfCartridge::from_legacy_state(&serde_json::json!({
            "phase": "hunter_shoot",
            "roles": {
                "user": "猎人",
                "elaina": "狼人",
                "saya": "村民"
            },
            "alive": {
                "user": false,
                "elaina": true,
                "saya": true
            }
        }))
        .unwrap();

        assert_eq!(
            cartridge.initial_state.pending_hunter.as_deref(),
            Some(USER_ID)
        );
    }

    #[test]
    fn eliminating_last_wolf_produces_terminal_good_result() {
        let cartridge = WerewolfCartridge::standard_7(WerewolfRole::Villager);
        let mut state = cartridge.initial_state.clone();
        let last_wolf = state
            .roles
            .iter()
            .find_map(|(id, role)| (*role == WerewolfRole::Wolf).then(|| id.clone()))
            .unwrap();
        for (id, role) in state.roles.clone() {
            if role == WerewolfRole::Wolf && id != last_wolf {
                state.alive.insert(id, false);
            }
        }
        state.phase = WerewolfPhase::DayVote;
        let envelope = cartridge.envelope(&state);
        let (mut action, mut cur_state) = input(
            &envelope,
            "vote",
            serde_json::json!({"target": last_wolf.clone()}),
        );
        let mut output = cartridge.apply(TransitionInput::new(
            &action,
            &cur_state,
            &[],
            LogicalTime::new(0),
        ));
        let required: Vec<_> = cartridge
            .action_windows_for_state(&output.new_state)
            .first()
            .map(|w| {
                w.participants
                    .iter()
                    .map(|p| p.as_str().to_string())
                    .collect()
            })
            .unwrap_or_default();
        for p in required {
            if p == USER_ID {
                continue;
            }
            cur_state = output.new_state;
            action.intent.actor = ParticipantId::new(p.clone());
            output = cartridge.apply(TransitionInput::new(
                &action,
                &cur_state,
                &[],
                LogicalTime::new(0),
            ));
        }

        assert_eq!(output.terminal_result.unwrap().outcome, "good_win");
        assert_eq!(
            cartridge.state(&output.new_state).unwrap().phase,
            WerewolfPhase::Finished
        );
    }
}
