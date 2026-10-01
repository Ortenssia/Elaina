//! Runtime settings protocol for Stardust Activity.

use std::sync::Arc;

use chrono::Utc;
use serde::Deserialize;

use crate::domain::activity::{
    ActionIntent, ActionSchema, ActivityEvent, ParticipantId, RandomProvider,
};
use crate::engine::activity::{
    ActivityService, CsprngRandomProvider, EffectProcessor, ProcessActionResult, ProjectionEngine,
};
use crate::interface::command::AppCommand;
use crate::interface::{new_protocol_id, AuditRecord, CommandKind};
use crate::service::activity::builtin::{
    resolve_builtin_cartridge, resolve_builtin_cartridge_for_creation,
};
use crate::service::god::{GodExecutionResult, GodService};
use crate::{AppError, Result};

use super::super::helpers::payload_str;

const LOCAL_PARTICIPANT_ID: &str = "user";
const ACTIVITY_CONTROLLER_MAX_ACTIONS: usize = 64;
const ACTIVITY_CONTROLLER_ATTEMPTS: usize = 2;

#[derive(Debug, Clone)]
struct ActivityControllerRequest {
    participant: ParticipantId,
    projection: serde_json::Value,
    recent_events: serde_json::Value,
    legal_schemas: Vec<ActionSchema>,
    expected_state_hash: String,
}

#[derive(Debug, Deserialize)]
struct ActivityControllerDecision {
    schema_id: String,
    payload: serde_json::Value,
}

impl super::super::AppRuntime {
    pub(super) fn dispatch_activity_read(
        &self,
        scope: &str,
        command: &AppCommand,
    ) -> Option<Result<serde_json::Value>> {
        match scope {
            "activity_view" => Some(self.activity_view(command)),
            "activity_legal_schemas" => Some(self.activity_legal_schemas(command)),
            "activity_event_history" => Some(self.activity_event_history(command)),
            "activity_pending_effects" => Some(self.activity_pending_effects(command)),
            "activity_branches" => Some(self.activity_branches(command)),
            _ => None,
        }
    }

    pub(super) async fn dispatch_activity_write(
        &self,
        action: &str,
        command: &AppCommand,
    ) -> Option<Result<serde_json::Value>> {
        match action {
            "activity_create" => Some(self.activity_create(command)),
            "activity_transition" => Some(self.activity_transition(command).await),
            "activity_submit_action" => Some(self.activity_submit_action(command)),
            "activity_create_checkpoint" => Some(self.activity_create_checkpoint(command)),
            "activity_retry_effect" => Some(self.activity_retry_effect(command)),
            "activity_cancel_effect" => Some(self.activity_cancel_effect(command)),
            "activity_god_preview" => Some(self.activity_god_preview(command)),
            "activity_god_execute" => Some(self.activity_god_execute(command)),
            "activity_run_controllers" => Some(self.activity_run_controllers(command).await),
            _ => None,
        }
    }

    fn activity_create(&self, command: &AppCommand) -> Result<serde_json::Value> {
        let instance_id = payload_str(command, "instance_id")?;
        let cartridge_id = payload_str(command, "cartridge_id")?;
        if self
            .stardust
            .activities
            .store
            .get_instance(instance_id)?
            .is_some()
        {
            return Err(AppError::Other(format!(
                "Activity instance '{instance_id}' already exists"
            )));
        }
        let random_provider: Arc<dyn RandomProvider> = Arc::new(CsprngRandomProvider::new());
        let cartridge =
            resolve_builtin_cartridge_for_creation(cartridge_id, random_provider.as_ref())
                .ok_or_else(|| {
                    AppError::NotFound(format!(
                        "Activity cartridge '{cartridge_id}' is not installed"
                    ))
                })?;
        let service = ActivityService::new(self.stardust.activities.store.clone(), random_provider);
        let engine = service.create_activity(instance_id, cartridge)?;
        if engine
            .cartridge_id()
            .as_str()
            .starts_with("stardust.werewolf")
        {
            for participant in engine
                .participants()
                .into_iter()
                .filter(|id| id.as_str() != LOCAL_PARTICIPANT_ID)
            {
                engine.change_controller(participant.as_str(), "llm", Some("reason_primary"))?;
            }
        }
        self.stardust
            .activities
            .engines
            .lock()
            .map_err(|_| AppError::Other("Activity engine registry lock poisoned".into()))?
            .insert(instance_id.to_string(), engine);
        self.activity_view_for(instance_id, participant_id(command))
    }

    async fn activity_transition(&self, command: &AppCommand) -> Result<serde_json::Value> {
        let instance_id = payload_str(command, "instance_id")?;
        let target = payload_str(command, "target")?;
        let turns = self.with_activity_engine(instance_id, |engine| {
            engine.transition_lifecycle(target)?;
            if target != "running" {
                self.stardust
                    .activities
                    .invalidate_controller_generation(instance_id)?;
                return self.stardust.activities.controller_turn_ids(instance_id);
            }
            Ok(Vec::new())
        })?;
        if target != "running" {
            if !turns.is_empty() {
                let dialogue = self
                    .registry
                    .get_object("engine.stardust.conversation")?
                    .ok_or_else(|| {
                        AppError::NotFound("Stardust conversation engine is not registered".into())
                    })?;
                let handler = dialogue.as_command_handler().ok_or_else(|| {
                    AppError::Unsupported(
                        "Stardust conversation engine does not handle commands".into(),
                    )
                })?;
                for turn_id in turns {
                    let result = handler
                        .handle_command(
                            AppCommand::new(
                                new_protocol_id("cmd_activity_interrupt"),
                                "runtime.activity_controller",
                                "engine.stardust.conversation",
                                CommandKind::DialogueInterrupt,
                            )
                            .with_correlation(turn_id.clone())
                            .with_payload(serde_json::json!({
                                "owner": "stardust",
                                "subsystem": "activity",
                                "session_id": instance_id,
                                "turn_id": turn_id,
                                "kind": "turn_timeout",
                            })),
                        )
                        .await?;
                    if !result.ok {
                        return Err(AppError::Other(format!(
                            "Activity controller cancellation failed: {:?}",
                            result.error
                        )));
                    }
                }
            }
        }
        Ok(serde_json::Value::Null)
    }

    fn activity_submit_action(&self, command: &AppCommand) -> Result<serde_json::Value> {
        let instance_id = payload_str(command, "instance_id")?;
        let intent_value = command
            .payload
            .get("intent")
            .cloned()
            .ok_or_else(|| AppError::Parse("Missing Activity action intent".into()))?;
        let mut intent: ActionIntent = serde_json::from_value(intent_value)?;
        if intent.action_id.is_none() {
            intent.action_id = Some(crate::domain::activity::ActionId::new(command.id.clone()));
        }
        let participant = intent.actor.clone();
        if command.source == "ui.frontend" && participant != participant_id(command) {
            return Err(AppError::PermissionDenied(
                "Direct UI Activity actions may only act as the requesting participant".into(),
            ));
        }
        if command.source == "ui.frontend" && participant.as_str() == LOCAL_PARTICIPANT_ID {
            let pending_controllers = self.with_activity_engine(instance_id, |engine| {
                if !engine
                    .cartridge_id()
                    .as_str()
                    .starts_with("stardust.werewolf")
                {
                    return Ok(Vec::new());
                }
                Ok(eligible_controller_participants(engine)
                    .into_iter()
                    .map(|id| id.as_str().to_string())
                    .collect::<Vec<_>>())
            })?;
            if !pending_controllers.is_empty() {
                return Ok(serde_json::json!({
                    "rejected": format!(
                        "LLM controllers must finish before the user acts: {}",
                        pending_controllers.join(", ")
                    )
                }));
            }
        }
        let result =
            self.with_activity_engine(instance_id, |engine| engine.process_action(intent))?;
        match result {
            ProcessActionResult::Accepted { event_id, .. } => {
                let record = self
                    .stardust
                    .activities
                    .store
                    .get_event(&event_id)?
                    .ok_or_else(|| AppError::NotFound(format!("Event '{event_id}' not found")))?;
                let event: ActivityEvent = serde_json::from_str(&record.event_json)?;
                let teams = self.with_activity_engine(instance_id, |engine| {
                    Ok(engine.participant_teams(&participant))
                })?;
                Ok(
                    ProjectionEngine::project_event(&event, &participant, &teams)
                        .and_then(|projection| serde_json::to_value(projection).ok())
                        .unwrap_or_else(
                            || serde_json::json!({"accepted": true, "event_id": event_id}),
                        ),
                )
            }
            ProcessActionResult::Duplicate { event_id, sequence } => Ok(
                serde_json::json!({"duplicate": true, "event_id": event_id, "sequence": sequence}),
            ),
            ProcessActionResult::Rejected { reason }
            | ProcessActionResult::InvalidWindow { reason } => {
                Ok(serde_json::json!({"rejected": reason}))
            }
        }
    }

    async fn activity_run_controllers(&self, command: &AppCommand) -> Result<serde_json::Value> {
        let instance_id = payload_str(command, "instance_id")?;
        let resume = command.payload["resume"].as_bool().unwrap_or(false);
        // A request already queued before pause belongs to the old run, even
        // if a new explicit request has resumed the instance by lock acquisition.
        let run_generation = self.with_activity_engine(instance_id, |_| {
            self.stardust.activities.controller_generation(instance_id)
        })?;
        let _operation = self.stardust.activities.controller_operation.lock().await;

        let initial = self.with_activity_engine(instance_id, |engine| {
        let mut instance = self
            .stardust
            .activities
            .store
            .get_instance(instance_id)?
            .ok_or_else(|| {
                AppError::NotFound(format!("Activity instance '{instance_id}' not found"))
            })?;
        if self.stardust.activities.controller_generation(instance_id)? != run_generation {
            return Ok(Err(serde_json::json!({
                "status": if instance.lifecycle_state == "running" { "cancelled" } else { instance.lifecycle_state.as_str() },
                "actions_submitted": 0,
            })));
        }
        if instance.cartridge_id.starts_with("stardust.werewolf") && instance.lifecycle_state == "paused" && resume {
            engine.transition_lifecycle("running")?;
            self.append_activity_controller_audit(
                instance_id,
                "activity_controller_retry",
                "Retrying paused LLM participant controller",
                serde_json::json!({"resume": true}),
            )?;
            self.stardust.activities.controller_faults.lock().map_err(|_| {
                AppError::Other("Activity controller fault registry lock poisoned".into())
            })?.remove(instance_id);
            instance.lifecycle_state = "running".into();
        }
        Ok(Ok(instance))
        })?;
        let instance = match initial {
            Ok(instance) => instance,
            Err(status) => return Ok(status),
        };
        if !instance.cartridge_id.starts_with("stardust.werewolf") {
            return Ok(serde_json::json!({
                "status": "not_applicable",
                "actions_submitted": 0
            }));
        }
        if instance.lifecycle_state == "paused" {
            return Ok(serde_json::json!({
                "status": "paused",
                "actions_submitted": 0,
                "fault": self.activity_controller_fault(instance_id)?
            }));
        } else if instance.lifecycle_state != "running" {
            return Ok(serde_json::json!({
                "status": instance.lifecycle_state,
                "actions_submitted": 0
            }));
        }

        let mut actions_submitted = 0usize;
        for _ in 0..ACTIVITY_CONTROLLER_MAX_ACTIONS {
            if let Some(status) = self.inactive_activity_controller_status(
                instance_id,
                run_generation,
                actions_submitted,
            )? {
                return Ok(status);
            }
            let Some(request) = self.next_activity_controller_request(instance_id)? else {
                let current = self
                    .stardust
                    .activities
                    .store
                    .get_instance(instance_id)?
                    .ok_or_else(|| {
                        AppError::NotFound(format!("Activity instance '{instance_id}' not found"))
                    })?;
                let user_waiting = self.with_activity_engine(instance_id, |engine| {
                    Ok(engine
                        .active_window_for(&ParticipantId::new(LOCAL_PARTICIPANT_ID))
                        .is_some())
                })?;
                return Ok(serde_json::json!({
                    "status": if current.lifecycle_state != "running" {
                        current.lifecycle_state.as_str()
                    } else if user_waiting {
                        "waiting_human"
                    } else {
                        "idle"
                    },
                    "actions_submitted": actions_submitted
                }));
            };

            let mut last_error: Option<(&'static str, String)> = None;
            let mut accepted = false;
            for attempt in 0..ACTIVITY_CONTROLLER_ATTEMPTS {
                if let Some(status) = self.inactive_activity_controller_status(
                    instance_id,
                    run_generation,
                    actions_submitted,
                )? {
                    return Ok(status);
                }
                let response = self
                    .request_activity_controller_decision(
                        instance_id,
                        run_generation,
                        &request,
                        attempt,
                        last_error.as_ref().map(|(_, reason)| reason.as_str()),
                    )
                    .await;
                if let Some(status) = self.inactive_activity_controller_status(
                    instance_id,
                    run_generation,
                    actions_submitted,
                )? {
                    return Ok(status);
                }
                let reply = match response {
                    Ok(reply) => reply,
                    Err(error) => {
                        last_error = Some(("provider", error.to_string()));
                        continue;
                    }
                };
                let decision = match parse_activity_controller_decision(&reply) {
                    Ok(decision) => decision,
                    Err(error) => {
                        last_error = Some(("parse", error));
                        continue;
                    }
                };
                if !request
                    .legal_schemas
                    .iter()
                    .any(|schema| schema.id == decision.schema_id)
                {
                    last_error = Some((
                        "schema",
                        format!(
                            "schema '{}' is not legal for participant {}",
                            decision.schema_id, request.participant
                        ),
                    ));
                    continue;
                }

                let intent = ActionIntent::new(
                    decision.schema_id,
                    request.participant.clone(),
                    decision.payload,
                )
                .with_action_id(new_protocol_id("act_llm"))
                .with_expected_state_hash(request.expected_state_hash.clone());
                let action = self.with_activity_engine(instance_id, |engine| {
                    if let Some(status) = self.inactive_activity_controller_status(
                        instance_id,
                        run_generation,
                        actions_submitted,
                    )? {
                        return Ok(Err(status));
                    }
                    engine.process_action(intent).map(Ok)
                })?;
                let action = match action {
                    Ok(action) => action,
                    Err(status) => return Ok(status),
                };
                match action {
                    ProcessActionResult::Accepted { .. }
                    | ProcessActionResult::Duplicate { .. } => {
                        accepted = true;
                        actions_submitted += 1;
                        break;
                    }
                    ProcessActionResult::Rejected { reason }
                    | ProcessActionResult::InvalidWindow { reason } => {
                        last_error = Some(("rule", reason));
                    }
                }
            }

            if !accepted {
                let (stage, reason) = last_error.unwrap_or((
                    "unknown",
                    "LLM controller did not produce a usable decision".to_string(),
                ));
                let (status, fault) = self.pause_activity_controller(
                    instance_id,
                    run_generation,
                    request.participant.as_str(),
                    stage,
                    reason,
                )?;
                return Ok(serde_json::json!({
                    "status": status,
                    "actions_submitted": actions_submitted,
                    "fault": fault
                }));
            }
        }

        if let Some(status) = self.inactive_activity_controller_status(
            instance_id,
            run_generation,
            actions_submitted,
        )? {
            return Ok(status);
        }
        let participant_id = self
            .next_activity_controller_request(instance_id)?
            .map(|request| request.participant.as_str().to_string())
            .unwrap_or_else(|| "unknown".into());
        let reason = "Controller action limit reached before a human or terminal state";
        let (status, fault) = self.pause_activity_controller(
            instance_id,
            run_generation,
            &participant_id,
            "limit",
            reason.to_string(),
        )?;
        Ok(serde_json::json!({
            "status": status,
            "actions_submitted": actions_submitted,
            "fault": fault
        }))
    }

    fn inactive_activity_controller_status(
        &self,
        instance_id: &str,
        run_generation: u64,
        actions_submitted: usize,
    ) -> Result<Option<serde_json::Value>> {
        let current = self
            .stardust
            .activities
            .store
            .get_instance(instance_id)?
            .ok_or_else(|| {
                AppError::NotFound(format!("Activity instance '{instance_id}' not found"))
            })?;
        let invalidated = self
            .stardust
            .activities
            .controller_generation(instance_id)?
            != run_generation;
        Ok((current.lifecycle_state != "running" || invalidated).then(|| {
            serde_json::json!({
                "status": if current.lifecycle_state == "running" { "cancelled" } else { current.lifecycle_state.as_str() },
                "actions_submitted": actions_submitted,
            })
        }))
    }

    fn next_activity_controller_request(
        &self,
        instance_id: &str,
    ) -> Result<Option<ActivityControllerRequest>> {
        let request = self.with_activity_engine(instance_id, |engine| {
            let participant = eligible_controller_participants(engine).into_iter().next();
            let Some(participant) = participant else {
                return Ok(None);
            };
            let window = engine
                .active_window_for(&participant)
                .ok_or_else(|| AppError::Other("Controller action window disappeared".into()))?;
            let legal_schemas = engine
                .action_schemas_for(&participant)
                .into_iter()
                .filter(|schema| window.allowed_schemas.contains(&schema.id))
                .collect::<Vec<_>>();
            let projection = engine.participant_projection(&participant);
            let teams = engine.participant_teams(&participant);
            let expected_state_hash = engine
                .current_state()
                .ok_or_else(|| AppError::Other("Activity state is unavailable".into()))?
                .content_hash
                .clone();
            Ok(Some((
                participant,
                projection,
                legal_schemas,
                teams,
                expected_state_hash,
            )))
        })?;
        let Some((participant, projection, legal_schemas, teams, expected_state_hash)) = request
        else {
            return Ok(None);
        };
        let recent_events =
            serde_json::to_value(self.projected_events(instance_id, &participant, &teams, 20)?)?;
        Ok(Some(ActivityControllerRequest {
            participant,
            projection,
            recent_events,
            legal_schemas,
            expected_state_hash,
        }))
    }

    async fn request_activity_controller_decision(
        &self,
        instance_id: &str,
        run_generation: u64,
        request: &ActivityControllerRequest,
        attempt: usize,
        previous_error: Option<&str>,
    ) -> Result<String> {
        let turn_id = new_protocol_id("turn_activity_controller");
        // Register before checking lifecycle: a pause either sees this address
        // and cancels it, or this recheck prevents the request from starting.
        let _turn = self
            .stardust
            .activities
            .register_controller_turn(instance_id, turn_id.clone())?;
        if self
            .inactive_activity_controller_status(instance_id, run_generation, 0)?
            .is_some()
        {
            return Err(AppError::Other(
                "Activity controller instance is no longer running".into(),
            ));
        }
        let dialogue = self
            .registry
            .get_object("engine.stardust.conversation")?
            .ok_or_else(|| {
                AppError::NotFound("Stardust conversation engine is not registered".into())
            })?;
        let handler = dialogue.as_command_handler().ok_or_else(|| {
            AppError::Unsupported("Stardust conversation engine does not handle commands".into())
        })?;
        let schema_json = serde_json::to_value(&request.legal_schemas)?;
        let output_schema = activity_controller_output_schema(&request.legal_schemas);
        let system_prompt = format!(
            "You are participant '{}' in an authoritative Werewolf game. \
             Decide only for this participant. Use only the supplied projection and visible \
             events. Return exactly one JSON object with keys schema_id and payload. \
             The schema_id must be one of the supplied legal schemas. Do not use markdown, \
             commentary, hidden knowledge, tools, randomness, or another participant's identity.",
            request.participant
        );
        let mut messages = vec![serde_json::json!({
            "role": "user",
            "content": serde_json::to_string(&serde_json::json!({
                "instance_id": instance_id,
                "participant_id": request.participant.as_str(),
                "projection": request.projection,
                "recent_visible_events": request.recent_events,
                "legal_schemas": schema_json,
                "expected_state_hash": request.expected_state_hash,
            }))?
        })];
        if let Some(error) = previous_error {
            messages.push(serde_json::json!({
                "role": "user",
                "content": format!(
                    "Attempt {} was rejected: {}. Return a corrected JSON decision only.",
                    attempt, error
                )
            }));
        }
        let result = handler
            .handle_command(
                AppCommand::new(
                    new_protocol_id("cmd_activity_controller"),
                    "runtime.activity_controller",
                    "engine.stardust.conversation",
                    CommandKind::DialogueCustomAgent,
                )
                .with_correlation(turn_id.clone())
                .with_payload(serde_json::json!({
                    "owner": "stardust",
                    "subsystem": "activity",
                    "session_id": instance_id,
                    "turn_id": turn_id,
                    "provider": "",
                    "model": "",
                    "system_prompt": system_prompt,
                    "messages": messages,
                    "output_schema": output_schema,
                })),
            )
            .await?;
        if !result.ok {
            return Err(AppError::Other(format!(
                "Dialogue controller request failed: {:?}",
                result.error
            )));
        }
        result
            .payload
            .as_str()
            .map(str::to_string)
            .ok_or_else(|| AppError::Parse("Dialogue controller response was not a string".into()))
    }

    fn activity_controller_fault(&self, instance_id: &str) -> Result<serde_json::Value> {
        if let Some(fault) = self
            .stardust
            .activities
            .controller_faults
            .lock()
            .map_err(|_| {
                AppError::Other("Activity controller fault registry lock poisoned".into())
            })?
            .get(instance_id)
            .cloned()
        {
            return Ok(fault);
        }

        let Some(instance) = self.stardust.activities.store.get_instance(instance_id)? else {
            return Ok(serde_json::Value::Null);
        };
        if instance.lifecycle_state != "paused" {
            return Ok(serde_json::Value::Null);
        }
        for audit in self
            .stardust
            .activities
            .store
            .get_audit_entries(instance_id)?
            .into_iter()
            .rev()
        {
            match audit.kind.as_str() {
                "activity_controller_retry" => return Ok(serde_json::Value::Null),
                "activity_controller_fault" => {
                    return serde_json::from_str(&audit.audit_json).map_err(AppError::from);
                }
                _ => {}
            }
        }
        Ok(serde_json::Value::Null)
    }

    fn pause_activity_controller(
        &self,
        instance_id: &str,
        run_generation: u64,
        participant_id: &str,
        stage: &str,
        reason: String,
    ) -> Result<(String, serde_json::Value)> {
        self.with_activity_engine(instance_id, |engine| {
            let current = self
                .stardust
                .activities
                .store
                .get_instance(instance_id)?
                .ok_or_else(|| {
                    AppError::NotFound(format!("Activity instance '{instance_id}' not found"))
                })?;
            if current.lifecycle_state != "running"
                || self
                    .stardust
                    .activities
                    .controller_generation(instance_id)?
                    != run_generation
            {
                let status = if current.lifecycle_state == "running" {
                    "cancelled".into()
                } else {
                    current.lifecycle_state
                };
                return Ok((status, serde_json::Value::Null));
            }
            engine.transition_lifecycle("paused")?;
            self.stardust
                .activities
                .invalidate_controller_generation(instance_id)?;
            let fault = serde_json::json!({
                "participant_id": participant_id,
                "stage": stage,
                "reason": reason,
                "recoverable": true,
            });
            self.append_activity_controller_audit(
                instance_id,
                "activity_controller_fault",
                "Paused Activity after an LLM participant controller failure",
                fault.clone(),
            )?;
            self.stardust
                .activities
                .controller_faults
                .lock()
                .map_err(|_| {
                    AppError::Other("Activity controller fault registry lock poisoned".into())
                })?
                .insert(instance_id.to_string(), fault.clone());
            Ok(("paused".into(), fault))
        })
    }

    fn append_activity_controller_audit(
        &self,
        instance_id: &str,
        kind: &str,
        description: &str,
        audit: serde_json::Value,
    ) -> Result<()> {
        let branch = self
            .stardust
            .activities
            .store
            .get_main_branch(instance_id)?
            .ok_or_else(|| {
                AppError::NotFound(format!("Activity branch for '{instance_id}' not found"))
            })?;
        self.stardust
            .activities
            .store
            .append_audit_entry(&AuditRecord {
                id: new_protocol_id("audit_activity_controller"),
                instance_id: instance_id.to_string(),
                branch_id: branch.id,
                event_id: None,
                kind: kind.to_string(),
                description: description.to_string(),
                audit_json: audit.to_string(),
                created_at: Utc::now().to_rfc3339(),
            })?;
        Ok(())
    }

    fn activity_create_checkpoint(&self, command: &AppCommand) -> Result<serde_json::Value> {
        let instance_id = payload_str(command, "instance_id")?;
        let checkpoint =
            self.with_activity_engine(instance_id, |engine| engine.create_checkpoint())?;
        serde_json::to_value(checkpoint.as_str()).map_err(AppError::from)
    }

    fn activity_retry_effect(&self, command: &AppCommand) -> Result<serde_json::Value> {
        let effect_id = payload_str(command, "effect_id")?;
        EffectProcessor::new(self.stardust.activities.store.clone(), "").retry_effect(effect_id)?;
        Ok(serde_json::Value::Null)
    }

    fn activity_cancel_effect(&self, command: &AppCommand) -> Result<serde_json::Value> {
        let effect_id = payload_str(command, "effect_id")?;
        EffectProcessor::new(self.stardust.activities.store.clone(), "")
            .cancel_effect(effect_id)?;
        Ok(serde_json::Value::Null)
    }

    fn activity_god_preview(&self, command: &AppCommand) -> Result<serde_json::Value> {
        ensure_god_authority(command)?;
        let instance_id = payload_str(command, "instance_id")?;
        let input = payload_str(command, "input")?;
        let service = GodService::new(self.stardust.activities.store.clone());
        let parsed = service.parse(input);
        if !parsed.errors.is_empty() {
            return Err(AppError::Parse(parsed.errors.join("; ")));
        }
        let preview = self.with_activity_engine(instance_id, |engine| {
            service
                .preview(
                    instance_id,
                    engine.main_branch_id().as_str(),
                    &parsed.commands,
                    Some(engine.cartridge()),
                )
                .map_err(AppError::Other)
        })?;
        self.stardust
            .activities
            .pending_god_batches
            .lock()
            .map_err(|_| AppError::Other("Pending GOD batch registry lock poisoned".into()))?
            .insert(instance_id.to_string(), preview.clone());
        Ok(serde_json::json!({
            "summary": preview.summary,
            "requires_confirmation": preview.requires_confirmation,
            "checkpoint_id": preview.checkpoint_id.map(|id| id.as_str().to_string()),
        }))
    }

    fn activity_god_execute(&self, command: &AppCommand) -> Result<serde_json::Value> {
        ensure_god_authority(command)?;
        let instance_id = payload_str(command, "instance_id")?;
        let preview = self
            .stardust
            .activities
            .pending_god_batches
            .lock()
            .map_err(|_| AppError::Other("Pending GOD batch registry lock poisoned".into()))?
            .get(instance_id)
            .cloned()
            .ok_or_else(|| AppError::NotFound("No previewed GOD batch is pending".into()))?;
        if preview.requires_confirmation
            && !command.payload["confirmation"].as_bool().unwrap_or(false)
        {
            return Err(AppError::PermissionDenied(
                "High-risk GOD batches require explicit confirmation".into(),
            ));
        }
        let current = self
            .stardust
            .activities
            .store
            .get_instance(instance_id)?
            .ok_or_else(|| {
                AppError::NotFound(format!("Activity instance '{instance_id}' not found"))
            })?;
        if current.state_content_hash != preview.expected_state_hash {
            return Err(AppError::Other(
                "GOD preview is stale because Activity state changed; preview again".into(),
            ));
        }

        let service = GodService::new(self.stardust.activities.store.clone());
        let result = self.with_activity_engine(instance_id, |engine| {
            let result = service
                .execute_batch(
                    instance_id,
                    engine.main_branch_id().as_str(),
                    &preview.intents,
                    Some(engine.cartridge()),
                )
                .map_err(AppError::Other)?;
            if matches!(result, GodExecutionResult::Executed { .. }) {
                engine.load()?;
            }
            Ok(result)
        })?;
        self.stardust
            .activities
            .pending_god_batches
            .lock()
            .map_err(|_| AppError::Other("Pending GOD batch registry lock poisoned".into()))?
            .remove(instance_id);

        Ok(match result {
            GodExecutionResult::Executed {
                branch_id,
                event_ids,
                is_god_modified,
            } => serde_json::json!({
                "kind": "executed",
                "branch_id": branch_id,
                "event_ids": event_ids,
                "is_god_modified": is_god_modified,
            }),
            GodExecutionResult::Rejected { reasons } => {
                serde_json::json!({"kind": "rejected", "reasons": reasons})
            }
            GodExecutionResult::Cancelled => serde_json::json!({"kind": "cancelled"}),
        })
    }

    fn activity_view(&self, command: &AppCommand) -> Result<serde_json::Value> {
        let participant = participant_id(command);
        ensure_participant_access(command, &participant)?;
        self.activity_view_for(payload_str(command, "instance_id")?, participant)
    }

    fn activity_view_for(
        &self,
        instance_id: &str,
        participant: ParticipantId,
    ) -> Result<serde_json::Value> {
        let instance = self
            .stardust
            .activities
            .store
            .get_instance(instance_id)?
            .ok_or_else(|| {
                AppError::NotFound(format!("Activity instance '{instance_id}' not found"))
            })?;
        let branch = self
            .stardust
            .activities
            .store
            .get_main_branch(instance_id)?
            .ok_or_else(|| {
                AppError::NotFound(format!("Activity branch for '{instance_id}' not found"))
            })?;
        let (
            participants,
            active_window,
            schemas,
            teams,
            cartridge_projection,
            turn_status,
            pending_controllers,
        ) = self.with_activity_engine(instance_id, |engine| {
            let participants = engine.participants();
            let active_window = engine.active_window_for(&participant);
            let allowed = active_window
                .as_ref()
                .map(|window| window.allowed_schemas.clone())
                .unwrap_or_default();
            let schemas = engine
                .action_schemas_for(&participant)
                .into_iter()
                .filter(|schema| allowed.contains(&schema.id))
                .collect::<Vec<_>>();
            let teams = engine.participant_teams(&participant);
            let cartridge_projection = engine.participant_projection(&participant);
            let turn_status = engine.presentation_status(&participant);
            let pending_controllers = eligible_controller_participants(engine)
                .into_iter()
                .map(|id| id.as_str().to_string())
                .collect::<Vec<_>>();
            Ok((
                participants,
                active_window,
                schemas,
                teams,
                cartridge_projection,
                turn_status,
                pending_controllers,
            ))
        })?;
        let recent_events = self.projected_events(instance_id, &participant, &teams, 20)?;
        let has_llm_controllers = instance.cartridge_id.starts_with("stardust.werewolf");
        let controller_fault = self.activity_controller_fault(instance_id)?;
        Ok(serde_json::json!({
            "id": instance.id,
            "lifecycle_state": instance.lifecycle_state,
            "cartridge_id": instance.cartridge_id,
            "state_content_hash": instance.state_content_hash,
            "participants": participants.into_iter().map(|id| serde_json::json!({
                "id": id.as_str(),
                "display_name": id.as_str(),
                "controller_kind": if id.as_str() == LOCAL_PARTICIPANT_ID {
                    "human"
                } else if has_llm_controllers {
                    "llm"
                } else {
                    "none"
                },
                "controller_label": if id.as_str() != LOCAL_PARTICIPANT_ID && has_llm_controllers {
                    Some("reason_primary")
                } else {
                    None
                },
                "team": if id == participant { teams.first().map(|team| team.as_str()) } else { None },
            })).collect::<Vec<_>>(),
            "observers": [],
            "active_window": active_window,
            "legal_schemas": schemas,
            "recent_events": recent_events,
            "branch_id": branch.id,
            "is_god_modified": branch.is_god_modified,
            "cartridge_projection": cartridge_projection,
            "turn_status": turn_status,
            "controller_status": {
                "state": if !controller_fault.is_null() {
                    "faulted"
                } else if instance.lifecycle_state == "running" && !pending_controllers.is_empty() {
                    "pending"
                } else {
                    "ready"
                },
                "pending_participants": pending_controllers,
                "fault": controller_fault,
            },
        }))
    }

    fn activity_legal_schemas(&self, command: &AppCommand) -> Result<serde_json::Value> {
        ensure_participant_access(command, &participant_id(command))?;
        let view = self.activity_view(command)?;
        Ok(view["legal_schemas"].clone())
    }

    fn activity_event_history(&self, command: &AppCommand) -> Result<serde_json::Value> {
        let limit = command.payload["limit"]
            .as_i64()
            .unwrap_or(20)
            .clamp(1, 200);
        let instance_id = payload_str(command, "instance_id")?;
        let participant = participant_id(command);
        ensure_participant_access(command, &participant)?;
        let teams = self.with_activity_engine(instance_id, |engine| {
            Ok(engine.participant_teams(&participant))
        })?;
        serde_json::to_value(self.projected_events(instance_id, &participant, &teams, limit)?)
            .map_err(AppError::from)
    }

    fn activity_pending_effects(&self, command: &AppCommand) -> Result<serde_json::Value> {
        serde_json::to_value(
            self.stardust.activities.store
                .get_pending_effects(payload_str(command, "instance_id")?)?
                .into_iter()
                .map(|effect| {
                    serde_json::json!({
                        "id": effect.id,
                        "capability": effect.capability,
                        "status": effect.status,
                        "result": effect.result_json.and_then(|value| serde_json::from_str::<serde_json::Value>(&value).ok()),
                        "error": effect.error_text,
                    })
                })
                .collect::<Vec<_>>(),
        )
        .map_err(AppError::from)
    }

    fn activity_branches(&self, command: &AppCommand) -> Result<serde_json::Value> {
        serde_json::to_value(
            self.stardust
                .activities
                .store
                .get_instance_branches(payload_str(command, "instance_id")?)?
                .into_iter()
                .map(|branch| {
                    serde_json::json!({
                        "id": branch.id,
                        "is_god_modified": branch.is_god_modified,
                        "event_count": branch.event_count,
                    })
                })
                .collect::<Vec<_>>(),
        )
        .map_err(AppError::from)
    }

    fn projected_events(
        &self,
        instance_id: &str,
        participant: &ParticipantId,
        teams: &[crate::domain::activity::TeamId],
        limit: i64,
    ) -> Result<Vec<crate::engine::activity::ParticipantEventProjection>> {
        let branch = self
            .stardust
            .activities
            .store
            .get_main_branch(instance_id)?
            .ok_or_else(|| {
                AppError::NotFound(format!("Activity branch for '{instance_id}' not found"))
            })?;
        let from = (branch.event_count - limit).max(0);
        let events = self
            .stardust
            .activities
            .store
            .get_branch_events(&branch.id, from, limit)?
            .into_iter()
            .filter_map(|record| serde_json::from_str::<ActivityEvent>(&record.event_json).ok())
            .collect::<Vec<_>>();
        Ok(ProjectionEngine::project_events(
            &events,
            participant,
            teams,
        ))
    }

    fn with_activity_engine<T>(
        &self,
        instance_id: &str,
        operation: impl FnOnce(&mut crate::engine::activity::ActivityEngine) -> Result<T>,
    ) -> Result<T> {
        let mut engines = self
            .stardust
            .activities
            .engines
            .lock()
            .map_err(|_| AppError::Other("Activity engine registry lock poisoned".into()))?;
        if !engines.contains_key(instance_id) {
            let instance = self
                .stardust
                .activities
                .store
                .get_instance(instance_id)?
                .ok_or_else(|| {
                    AppError::NotFound(format!("Activity instance '{instance_id}' not found"))
                })?;
            let cartridge = resolve_builtin_cartridge(&instance.cartridge_id).ok_or_else(|| {
                AppError::NotFound(format!(
                    "Activity cartridge '{}' is not installed",
                    instance.cartridge_id
                ))
            })?;
            let service = ActivityService::new(
                self.stardust.activities.store.clone(),
                Arc::new(CsprngRandomProvider::new()),
            );
            engines.insert(
                instance_id.to_string(),
                service.load_activity(instance_id, cartridge)?,
            );
        }
        operation(
            engines
                .get_mut(instance_id)
                .expect("Activity engine inserted before operation"),
        )
    }
}

fn parse_activity_controller_decision(
    reply: &str,
) -> std::result::Result<ActivityControllerDecision, String> {
    let trimmed = reply.trim();
    let json = if trimmed.starts_with("```") {
        let body_start = trimmed
            .find('\n')
            .ok_or_else(|| "controller response code fence has no body".to_string())?
            + 1;
        let body_end = trimmed
            .rfind("```")
            .filter(|index| *index >= body_start)
            .ok_or_else(|| "controller response code fence is not closed".to_string())?;
        trimmed[body_start..body_end].trim()
    } else {
        trimmed
    };
    let decision: ActivityControllerDecision = serde_json::from_str(json)
        .map_err(|error| format!("controller response is not valid decision JSON: {error}"))?;
    if decision.schema_id.trim().is_empty() {
        return Err("controller response schema_id is empty".into());
    }
    if !decision.payload.is_object() {
        return Err("controller response payload must be a JSON object".into());
    }
    Ok(decision)
}

fn eligible_controller_participants(
    engine: &crate::engine::activity::ActivityEngine,
) -> Vec<ParticipantId> {
    let active_window = engine
        .participants()
        .into_iter()
        .find_map(|participant| engine.active_window_for(&participant));
    active_window
        .map(|window| {
            window
                .participants
                .into_iter()
                .filter(|participant| engine.active_window_for(participant).is_some())
                .take_while(|participant| participant.as_str() != LOCAL_PARTICIPANT_ID)
                .collect()
        })
        .unwrap_or_default()
}

fn activity_controller_output_schema(schemas: &[ActionSchema]) -> serde_json::Value {
    let choices = schemas
        .iter()
        .map(|schema| {
            serde_json::json!({
                "type": "object",
                "required": ["schema_id", "payload"],
                "properties": {
                    "schema_id": {
                        "type": "string",
                        "enum": [schema.id],
                    },
                    "payload": schema.payload_schema,
                },
                "additionalProperties": false,
            })
        })
        .collect::<Vec<_>>();
    if choices.len() == 1 {
        choices.into_iter().next().unwrap()
    } else {
        serde_json::json!({"oneOf": choices})
    }
}

fn participant_id(command: &AppCommand) -> ParticipantId {
    ParticipantId::new(
        command
            .payload
            .get("participant_id")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("user"),
    )
}

fn ensure_god_authority(command: &AppCommand) -> Result<()> {
    if command.source != "ui.frontend" {
        return Err(AppError::PermissionDenied(
            "GOD authority is reserved for direct user interface commands".into(),
        ));
    }
    Ok(())
}

fn ensure_participant_access(command: &AppCommand, participant: &ParticipantId) -> Result<()> {
    if command.source == "ui.frontend" && participant.as_str() != "user" {
        return Err(AppError::PermissionDenied(
            "Direct UI Activity reads may only request the local user's projection".into(),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod controller_decision_tests {
    use super::*;

    #[test]
    fn parses_plain_and_fenced_controller_json() {
        for reply in [
            r#"{"schema_id":"vote","payload":{"target":"saya"}}"#,
            "```json\n{\"schema_id\":\"vote\",\"payload\":{\"target\":\"saya\"}}\n```",
        ] {
            let decision = parse_activity_controller_decision(reply).unwrap();
            assert_eq!(decision.schema_id, "vote");
            assert_eq!(decision.payload["target"], "saya");
        }
    }
}
