//! Deterministic Activity command processor.
//!
//! `ActivityEngine` is the per-Instance serialized command processor.
//! It owns the cartridge, window manager, logical time source, and
//! random provider for one Activity instance. It coordinates with
//! the `ActivityStore` for persistence and ensures deterministic,
//! atomic transitions.
//!
//! Cross-Activity work runs in parallel (different instances have
//! different engines). Within one Activity, the engine processes
//! actions sequentially through a single serialized write queue.

use std::sync::Arc;

use chrono::Utc;

use crate::domain::activity::{
    cartridge::to_canonical_json, ActionId, ActionIntent, ActivityEvent, ActivityInstanceId,
    ActivityLifecycleState, BranchId, Cartridge, CheckpointId, LogicalTime, LogicalTimeSource,
    RandomRequest, RandomResult, StateEnvelope, TerminalResult, TransitionInput, TransitionOutput,
    ValidatedAction,
};
use crate::infra::database::{
    ActivityStore, BranchRecord, BranchUpdate, CheckpointRecord, EffectRecord, EventRecord,
};

use super::randomness::RandomProvider;
use super::window::ActionWindowManager;

/// The result of processing a single action.
#[derive(Debug)]
pub enum ProcessActionResult {
    /// The action was accepted and committed.
    Accepted {
        event_id: String,
        sequence: i64,
        logical_time: LogicalTime,
        cartridge_events: Vec<crate::domain::activity::CartridgeEvent>,
        terminal_result: Option<TerminalResult>,
        new_state: StateEnvelope,
    },
    /// The action was rejected by cartridge validation.
    Rejected { reason: String },
    /// The action is a duplicate (already processed, idempotent).
    Duplicate { event_id: String, sequence: i64 },
    /// The action was invalid for the current window state.
    InvalidWindow { reason: String },
}

/// Per-Instance deterministic activity command processor.
pub struct ActivityEngine {
    instance_id: ActivityInstanceId,
    main_branch_id: BranchId,
    cartridge: Box<dyn Cartridge>,
    store: Arc<dyn ActivityStore>,
    window_manager: ActionWindowManager,
    random_provider: Arc<dyn RandomProvider>,
    logical_time: LogicalTimeSource,
    current_state: Option<StateEnvelope>,
}

impl ActivityEngine {
    /// Create a new engine for a fresh Activity instance.
    pub fn new(
        instance_id: impl Into<ActivityInstanceId>,
        main_branch_id: impl Into<BranchId>,
        cartridge: Box<dyn Cartridge>,
        store: Arc<dyn ActivityStore>,
        random_provider: Arc<dyn RandomProvider>,
    ) -> Self {
        Self {
            instance_id: instance_id.into(),
            main_branch_id: main_branch_id.into(),
            cartridge,
            store,
            window_manager: ActionWindowManager::new(),
            random_provider,
            logical_time: LogicalTimeSource::new(),
            current_state: None,
        }
    }

    // ── Public API ───────────────────────────────────────────────

    /// Initialize a new Activity: create the instance, main branch,
    /// initial state, and initial action windows.
    pub fn initialize(&mut self) -> crate::Result<()> {
        let now = Utc::now().to_rfc3339();

        // Create initial state
        let initial_state = self.cartridge.initial_state();
        let state_payload =
            serde_json::to_string(&initial_state.payload).unwrap_or_else(|_| "{}".to_string());

        // Create instance record
        let instance = crate::infra::database::ActivityInstanceRecord {
            id: self.instance_id.as_str().to_string(),
            lifecycle_state: "draft".to_string(),
            cartridge_id: self.cartridge.cartridge_id().as_str().to_string(),
            ruleset_version: self.cartridge.ruleset_version().as_str().to_string(),
            state_schema_version: self.cartridge.state_schema_version().as_str().to_string(),
            state_payload_json: state_payload,
            state_content_hash: initial_state.content_hash.clone(),
            main_branch_id: self.main_branch_id.as_str().to_string(),
            created_at: now.clone(),
            updated_at: now.clone(),
        };
        self.store.create_instance(&instance)?;

        // Create main branch
        let branch = BranchRecord {
            id: self.main_branch_id.as_str().to_string(),
            instance_id: self.instance_id.as_str().to_string(),
            parent_branch_id: None,
            fork_sequence: None,
            is_god_modified: false,
            event_count: 0,
            last_event_hash: None,
            last_state_hash: Some(initial_state.content_hash.clone()),
            created_at_logical_time: 0,
            created_at: now,
        };
        self.store.create_branch(&branch)?;

        // Initialize windows
        let windows = self.cartridge.action_windows_for_state(&initial_state);
        self.window_manager.initialize(windows);

        self.current_state = Some(initial_state);

        Ok(())
    }

    /// Load an existing engine state from the store (for resume/replay).
    pub fn load(&mut self) -> crate::Result<()> {
        // Load instance
        let _instance = self
            .store
            .get_instance(self.instance_id.as_str())?
            .ok_or_else(|| {
                crate::AppError::NotFound(format!(
                    "Activity instance {} not found",
                    self.instance_id
                ))
            })?;

        // Load main branch
        let branch = self
            .store
            .get_main_branch(self.instance_id.as_str())?
            .ok_or_else(|| {
                crate::AppError::NotFound(format!("Main branch for {} not found", self.instance_id))
            })?;

        // Set logical time from branch event count
        self.logical_time = LogicalTimeSource::at(branch.event_count as u64);

        self.main_branch_id = BranchId::new(&branch.id);

        // Rebuild state from latest checkpoint + remaining events
        let state = self.rebuild_state(&branch)?;

        // Rebuild action windows from cartridge declarations
        let windows = self.cartridge.action_windows_for_state(&state);
        self.window_manager.initialize(windows);
        self.current_state = Some(state);

        if !self.cartridge.reconstruct_windows_from_state() && branch.event_count > 0 {
            let events = self.store.get_branch_events(
                self.main_branch_id.as_str(),
                0,
                branch.event_count,
            )?;
            for event in &events {
                let parsed: std::result::Result<ActivityEvent, _> =
                    serde_json::from_str(&event.event_json);
                if let Ok(activity_event) = parsed {
                    self.window_manager
                        .apply_changes(activity_event.window_changes);
                }
            }
        }

        Ok(())
    }

    /// Process an action intent through the deterministic pipeline.
    pub fn process_action(&mut self, intent: ActionIntent) -> crate::Result<ProcessActionResult> {
        // 1. Check idempotence
        if let Some(action_id) = &intent.action_id {
            if let Some(existing) = self
                .store
                .get_event_by_action_id(self.instance_id.as_str(), action_id.as_str())?
            {
                return Ok(ProcessActionResult::Duplicate {
                    event_id: existing.id,
                    sequence: existing.sequence,
                });
            }
        }

        // 2. Check lifecycle — must be Running
        let inst = self
            .store
            .get_instance(self.instance_id.as_str())?
            .ok_or_else(|| crate::AppError::NotFound("Instance not found".into()))?;
        if inst.lifecycle_state != "running" {
            return Ok(ProcessActionResult::InvalidWindow {
                reason: format!(
                    "Activity is in state '{}', must be 'running'",
                    inst.lifecycle_state
                ),
            });
        }

        // 3. Check window
        let window = match self.window_manager.active_window_for(&intent.actor) {
            Some(w) => w.clone(),
            None => {
                return Ok(ProcessActionResult::InvalidWindow {
                    reason: format!("No active window for participant {}", intent.actor),
                })
            }
        };

        if !window.allows_schema(&intent.schema_id) {
            return Ok(ProcessActionResult::InvalidWindow {
                reason: format!(
                    "Schema '{}' not allowed in window '{}'",
                    intent.schema_id, window.id
                ),
            });
        }

        // 4. Get state
        let state = self
            .current_state
            .as_ref()
            .ok_or_else(|| crate::AppError::Other("No state loaded".into()))?;
        if let Some(expected) = &intent.expected_state_hash {
            if expected != &state.content_hash {
                return Ok(ProcessActionResult::Rejected {
                    reason: format!(
                        "stale action: expected state hash {}, current state hash {}",
                        expected, state.content_hash
                    ),
                });
            }
        }

        // 5. Assign the next committed sequence/logical time. Rejected actions
        // do not consume logical time.
        let last_event = self.store.get_last_event(self.main_branch_id.as_str())?;
        let previous_event_hash = last_event
            .as_ref()
            .map(|event| event.canonical_payload_hash.clone());
        let sequence = last_event.as_ref().map_or(0, |event| event.sequence + 1);
        let logical_time = LogicalTime::new(sequence as u64);
        let random_results = self.collect_random_results(&intent);

        // 6. Build validated action
        let action_id = intent
            .action_id
            .clone()
            .unwrap_or_else(|| ActionId::new(format!("act_{}", logical_time.value())));
        let action = ValidatedAction::new(
            action_id.clone(),
            intent.clone(),
            window.id.clone(),
            logical_time,
        )
        .with_random_results(random_results.clone());

        // 7. Validate with cartridge
        let validate_input = TransitionInput::new(&action, state, &random_results, logical_time);
        if let Err(reason) = self.cartridge.validate_action(&validate_input) {
            return Ok(ProcessActionResult::Rejected { reason });
        }

        // 8. Apply transition
        let apply_input = TransitionInput::new(&action, state, &random_results, logical_time);
        let visibility = self.cartridge.action_visibility(&apply_input);
        let output = self.cartridge.apply(apply_input);

        // 9. Compute the chained canonical event hash.
        let canonical_payload_hash =
            self.compute_event_hash(&action, &output, previous_event_hash.as_deref(), sequence);
        // 10. Record the action in the window
        self.window_manager.record_action(&window.id, &intent.actor);

        // 11. Build event JSON
        let activity_event = ActivityEvent::new(
            action,
            self.main_branch_id.clone(),
            sequence as u64,
            logical_time,
            visibility.clone(),
            previous_event_hash.clone(),
            output.new_state.content_hash.clone(),
            canonical_payload_hash.clone(),
        )
        .with_cartridge_events(output.cartridge_events.clone())
        .with_window_changes(output.window_changes.clone())
        .with_terminal_result_option(output.terminal_result.clone());

        let event_json = serde_json::to_string(&activity_event)?;

        // 12. Persist transactionally
        let now = Utc::now().to_rfc3339();
        let event_record = EventRecord {
            id: format!("evt_{}", logical_time.value()),
            instance_id: self.instance_id.as_str().to_string(),
            branch_id: self.main_branch_id.as_str().to_string(),
            sequence,
            previous_event_hash,
            resulting_state_hash: output.new_state.content_hash.clone(),
            canonical_payload_hash,
            action_id: action_id.as_str().to_string(),
            actor: intent.actor.as_str().to_string(),
            visibility: serde_json::to_string(&visibility)?,
            logical_time: logical_time.value() as i64,
            event_json,
            committed_at: now.clone(),
        };

        let branch_update = BranchUpdate {
            branch_id: self.main_branch_id.as_str().to_string(),
            event_hash: event_record.canonical_payload_hash.clone(),
            state_hash: output.new_state.content_hash.clone(),
            event_count: sequence + 1,
        };

        let effects: Vec<EffectRecord> = output
            .effect_requests
            .iter()
            .map(|e| EffectRecord {
                id: e.id.as_str().to_string(),
                instance_id: self.instance_id.as_str().to_string(),
                event_id: event_record.id.clone(),
                capability: e.capability.clone(),
                payload_json: e.payload.to_string(),
                status: "pending".into(),
                result_json: None,
                error_text: None,
                correlation_id: e.correlation_id.as_ref().map(|c| c.as_str().to_string()),
                created_at: now.clone(),
                updated_at: now.clone(),
            })
            .collect();

        let state_payload_json = serde_json::to_string(&output.new_state.payload)?;
        self.store.transactional_append_event(
            &event_record,
            &branch_update,
            &effects,
            &state_payload_json,
        )?;

        // 13. Update in-memory state
        self.logical_time = LogicalTimeSource::at((sequence + 1) as u64);
        self.current_state = Some(output.new_state.clone());

        // 14. Update lifecycle if terminal
        if output.terminal_result.is_some() {
            self.store
                .update_instance_lifecycle(self.instance_id.as_str(), "finished")?;
        }

        // 15. Apply window changes, then query cartridge for new windows if idle
        self.window_manager
            .apply_changes(output.window_changes.clone());
        if self.window_manager.is_idle() {
            let windows = self.cartridge.action_windows_for_state(&output.new_state);
            self.window_manager.initialize(windows);
        }

        Ok(ProcessActionResult::Accepted {
            event_id: event_record.id,
            sequence: event_record.sequence,
            logical_time,
            cartridge_events: output.cartridge_events,
            terminal_result: output.terminal_result,
            new_state: output.new_state,
        })
    }

    /// Create a checkpoint at the current state.
    pub fn create_checkpoint(&self) -> crate::Result<CheckpointId> {
        let state = self
            .current_state
            .as_ref()
            .ok_or_else(|| crate::AppError::Other("No state loaded".into()))?;
        let logical_time = self.logical_time.peek();
        let cp_id = CheckpointId::new(format!("cp_{}", logical_time.value()));

        let last_event = self.store.get_last_event(self.main_branch_id.as_str())?;
        let event_hash = last_event
            .as_ref()
            .map(|e| e.canonical_payload_hash.clone())
            .unwrap_or_default();
        let sequence = last_event.as_ref().map_or(-1, |event| event.sequence);

        let checkpoint = CheckpointRecord {
            id: cp_id.as_str().to_string(),
            instance_id: self.instance_id.as_str().to_string(),
            branch_id: self.main_branch_id.as_str().to_string(),
            sequence,
            state_hash: state.content_hash.clone(),
            event_hash,
            logical_time: logical_time.value() as i64,
            state_snapshot_json: serde_json::to_string(&state.payload)?,
            created_at: Utc::now().to_rfc3339(),
        };
        self.store.create_checkpoint(&checkpoint)?;
        Ok(cp_id)
    }

    /// Transition the lifecycle state.
    pub fn transition_lifecycle(&self, target: &str) -> crate::Result<()> {
        let instance = self
            .store
            .get_instance(self.instance_id.as_str())?
            .ok_or_else(|| crate::AppError::NotFound("Instance not found".into()))?;
        let current = parse_lifecycle(&instance.lifecycle_state)?;
        let target = parse_lifecycle(target)?;
        current
            .transition_to(&target)
            .map_err(crate::AppError::Other)?;
        self.store
            .update_instance_lifecycle(self.instance_id.as_str(), lifecycle_name(&target))?;
        Ok(())
    }

    pub fn current_state(&self) -> Option<&StateEnvelope> {
        self.current_state.as_ref()
    }

    pub fn instance_id(&self) -> &ActivityInstanceId {
        &self.instance_id
    }

    pub fn main_branch_id(&self) -> &BranchId {
        &self.main_branch_id
    }

    pub fn cartridge_id(&self) -> crate::domain::activity::CartridgeId {
        self.cartridge.cartridge_id()
    }

    pub fn cartridge(&self) -> &dyn Cartridge {
        self.cartridge.as_ref()
    }

    pub fn action_schemas(&self) -> Vec<crate::domain::activity::ActionSchema> {
        self.cartridge.action_schemas()
    }

    pub fn action_schemas_for(
        &self,
        participant: &crate::domain::activity::ParticipantId,
    ) -> Vec<crate::domain::activity::ActionSchema> {
        self.current_state
            .as_ref()
            .map(|state| self.cartridge.action_schemas_for(participant, state))
            .unwrap_or_default()
    }

    pub fn participants(&self) -> Vec<crate::domain::activity::ParticipantId> {
        self.current_state
            .as_ref()
            .map(|state| self.cartridge.participants(state))
            .unwrap_or_default()
    }

    pub fn participant_teams(
        &self,
        participant: &crate::domain::activity::ParticipantId,
    ) -> Vec<crate::domain::activity::TeamId> {
        self.current_state
            .as_ref()
            .map(|state| self.cartridge.participant_teams(participant, state))
            .unwrap_or_default()
    }

    pub fn participant_projection(
        &self,
        participant: &crate::domain::activity::ParticipantId,
    ) -> serde_json::Value {
        self.current_state
            .as_ref()
            .map(|state| self.cartridge.project_state(participant, state))
            .unwrap_or(serde_json::Value::Null)
    }

    pub fn presentation_status(
        &self,
        participant: &crate::domain::activity::ParticipantId,
    ) -> serde_json::Value {
        self.current_state
            .as_ref()
            .map(|state| self.cartridge.presentation_status(participant, state))
            .unwrap_or(serde_json::Value::Null)
    }

    pub fn active_window_for(
        &self,
        participant: &crate::domain::activity::ParticipantId,
    ) -> Option<crate::domain::activity::ActionWindow> {
        self.window_manager.active_window_for(participant).cloned()
    }

    // ── Controller management ────────────────────────────────────

    /// Change a participant's controller. Records an audit entry.
    pub fn change_controller(
        &self,
        participant_id: &str,
        new_kind: &str,
        new_label: Option<&str>,
    ) -> crate::Result<()> {
        let now = chrono::Utc::now().to_rfc3339();
        let description = format!("controller change: {} -> {}", participant_id, new_kind);

        // Record as an audit entry
        let audit = crate::infra::database::AuditRecord {
            id: format!("ctrl_{}", now),
            instance_id: self.instance_id.as_str().to_string(),
            branch_id: self.main_branch_id.as_str().to_string(),
            event_id: None,
            kind: "controller_change".into(),
            description,
            audit_json: serde_json::json!({
                "participant_id": participant_id,
                "new_kind": new_kind,
                "new_label": new_label,
            })
            .to_string(),
            created_at: now,
        };
        self.store.append_audit_entry(&audit)?;
        Ok(())
    }

    /// Add an observer (read-only participant) to the activity.
    pub fn add_observer(&self, observer_id: &str, display_name: &str) -> crate::Result<()> {
        let now = chrono::Utc::now().to_rfc3339();
        let audit = crate::infra::database::AuditRecord {
            id: format!("obs_{}", now),
            instance_id: self.instance_id.as_str().to_string(),
            branch_id: self.main_branch_id.as_str().to_string(),
            event_id: None,
            kind: "observer_added".into(),
            description: format!("observer {} added", observer_id),
            audit_json: serde_json::json!({
                "observer_id": observer_id,
                "display_name": display_name,
            })
            .to_string(),
            created_at: now,
        };
        self.store.append_audit_entry(&audit)?;
        Ok(())
    }

    /// Perform deterministic replay from a given sequence.
    pub fn replay_from(&mut self, from_sequence: i64) -> crate::Result<StateEnvelope> {
        if from_sequence < 0 {
            return Err(crate::AppError::Parse(
                "Replay sequence must be non-negative".into(),
            ));
        }
        let faults = self
            .store
            .verify_event_chain(self.main_branch_id.as_str(), from_sequence)?;
        if !faults.is_empty() {
            return Err(crate::AppError::Other(format!(
                "Activity event chain is invalid: {}",
                faults.join("; ")
            )));
        }
        let branch = self
            .store
            .get_branch(self.main_branch_id.as_str())?
            .ok_or_else(|| crate::AppError::NotFound("Branch not found".into()))?;
        let events =
            self.store
                .get_branch_events(self.main_branch_id.as_str(), 0, branch.event_count)?;
        let mut state = self.cartridge.initial_state();

        for event in &events {
            let activity_event: ActivityEvent = serde_json::from_str(&event.event_json)?;
            let next = self.replay_event_state(&activity_event, &state)?;
            if next.content_hash != event.resulting_state_hash {
                return Err(crate::AppError::Other(format!(
                    "Replay state hash mismatch at sequence {}",
                    event.sequence
                )));
            }
            state = next;
        }

        self.logical_time = LogicalTimeSource::at(branch.event_count as u64);
        self.current_state = Some(state.clone());
        Ok(state)
    }

    // ── Private helpers ─────────────────────────────────────────

    fn collect_random_results(&self, intent: &ActionIntent) -> Vec<RandomResult> {
        self.cartridge
            .action_schemas()
            .into_iter()
            .find(|schema| schema.id == intent.schema_id)
            .map(|schema| {
                schema
                    .random_requests
                    .into_iter()
                    .filter_map(|request| match request {
                        RandomRequest::Integer { name, max } if max > 0 => {
                            Some(self.random_provider.random_int(&name, max))
                        }
                        RandomRequest::Permutation { name, size } if size > 0 => {
                            Some(self.random_provider.random_permutation(&name, size))
                        }
                        _ => None,
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    fn compute_event_hash(
        &self,
        action: &ValidatedAction,
        output: &TransitionOutput,
        previous_event_hash: Option<&str>,
        sequence: i64,
    ) -> String {
        use sha2::{Digest, Sha256};
        let payload = serde_json::json!({
            "action": action,
            "branch_id": self.main_branch_id.as_str(),
            "sequence": sequence,
            "previous_event_hash": previous_event_hash,
            "resulting_state_hash": output.new_state.content_hash,
            "cartridge_events": output.cartridge_events,
            "window_changes": output.window_changes,
            "terminal_result": output.terminal_result,
        });
        format!("{:X}", Sha256::digest(to_canonical_json(&payload)))
    }

    fn rebuild_state(&self, branch: &BranchRecord) -> crate::Result<StateEnvelope> {
        let faults = self
            .store
            .verify_event_chain(self.main_branch_id.as_str(), 0)?;
        if !faults.is_empty() {
            return Err(crate::AppError::Other(format!(
                "Activity event chain is invalid: {}",
                faults.join("; ")
            )));
        }
        // Start from latest checkpoint
        let cp = self
            .store
            .get_latest_checkpoint(self.main_branch_id.as_str())?;

        let (mut state, from_sequence) = match cp {
            Some(ref cp) => {
                let payload: serde_json::Value = serde_json::from_str(&cp.state_snapshot_json)?;
                let s = StateEnvelope::new(self.cartridge.cartridge_id(), payload).with_versions(
                    self.cartridge.ruleset_version(),
                    self.cartridge.state_schema_version(),
                );
                if s.content_hash != cp.state_hash {
                    return Err(crate::AppError::Other(format!(
                        "Checkpoint {} state hash mismatch",
                        cp.id
                    )));
                }
                (s, cp.sequence + 1)
            }
            None => (self.cartridge.initial_state(), 0),
        };

        // Replay events from checkpoint to head
        if branch.event_count > from_sequence as i64 {
            let events = self.store.get_branch_events(
                self.main_branch_id.as_str(),
                from_sequence as i64,
                branch.event_count,
            )?;

            for event in &events {
                let activity_event: ActivityEvent = serde_json::from_str(&event.event_json)?;
                let next = self.replay_event_state(&activity_event, &state)?;
                if next.content_hash != event.resulting_state_hash {
                    return Err(crate::AppError::Other(format!(
                        "Replay state hash mismatch at sequence {}",
                        event.sequence
                    )));
                }
                state = next;
            }
        }

        Ok(state)
    }

    fn replay_event_state(
        &self,
        event: &ActivityEvent,
        state: &StateEnvelope,
    ) -> crate::Result<StateEnvelope> {
        if event.action.intent.schema_id == "god.batch" {
            let intents: Vec<crate::domain::activity::GodIntent> = serde_json::from_value(
                event
                    .action
                    .intent
                    .payload
                    .get("intents")
                    .cloned()
                    .ok_or_else(|| crate::AppError::Parse("GOD batch is missing intents".into()))?,
            )?;
            let mut next = state.clone();
            for intent in &intents {
                next = self
                    .cartridge
                    .apply_god_intent(intent, &next)
                    .map_err(crate::AppError::Other)?;
            }
            return Ok(next);
        }

        let input = TransitionInput::new(
            &event.action,
            state,
            &event.action.random_results,
            event.logical_time,
        );
        Ok(self.cartridge.apply(input).new_state)
    }
}

fn parse_lifecycle(value: &str) -> crate::Result<ActivityLifecycleState> {
    serde_json::from_value(serde_json::Value::String(value.to_string()))
        .map_err(|_| crate::AppError::Parse(format!("Unknown Activity lifecycle state '{value}'")))
}

fn lifecycle_name(value: &ActivityLifecycleState) -> &'static str {
    match value {
        ActivityLifecycleState::Draft => "draft",
        ActivityLifecycleState::Lobby => "lobby",
        ActivityLifecycleState::Running => "running",
        ActivityLifecycleState::Paused => "paused",
        ActivityLifecycleState::Finished => "finished",
        ActivityLifecycleState::Faulted => "faulted",
        ActivityLifecycleState::Abandoned => "abandoned",
    }
}

// Helper to attach terminal result to ActivityEvent
trait WithTerminalResult {
    fn with_terminal_result_option(self, result: Option<TerminalResult>) -> Self;
}

impl WithTerminalResult for ActivityEvent {
    fn with_terminal_result_option(mut self, result: Option<TerminalResult>) -> Self {
        self.terminal_result = result;
        self
    }
}
