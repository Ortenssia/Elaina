//! Runtime settings protocol for Stardust Activity.

use std::sync::Arc;

use chrono::Utc;
use sha2::{Digest, Sha256};

use crate::domain::activity::{
    cartridge::to_canonical_json, ActionIntent, ActivityEvent, ParticipantId,
};
use crate::engine::activity::{
    CsprngRandomProvider, EffectProcessor, ProcessActionResult, ProjectionEngine, RandomProvider,
};
use crate::infra::database::AuditRecord;
use crate::interface::command::AppCommand;
use crate::service::activity::builtin::{
    resolve_builtin_cartridge, resolve_builtin_cartridge_for_creation,
};
use crate::service::activity::werewolf::WerewolfCartridge;
use crate::service::activity::ActivityService;
use crate::service::god::{GodExecutionResult, GodService};
use crate::service::migration::{LegacyGameSessionSnapshot, LegacyImportService};
use crate::{AppError, Result};

use super::super::helpers::payload_str;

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
            "legacy_import_status" => Some(self.legacy_import_status(command)),
            _ => None,
        }
    }

    pub(super) fn dispatch_activity_write(
        &self,
        action: &str,
        command: &AppCommand,
    ) -> Option<Result<serde_json::Value>> {
        match action {
            "activity_create" => Some(self.activity_create(command)),
            "activity_transition" => Some(self.activity_transition(command)),
            "activity_submit_action" => Some(self.activity_submit_action(command)),
            "activity_create_checkpoint" => Some(self.activity_create_checkpoint(command)),
            "activity_retry_effect" => Some(self.activity_retry_effect(command)),
            "activity_cancel_effect" => Some(self.activity_cancel_effect(command)),
            "activity_god_preview" => Some(self.activity_god_preview(command)),
            "activity_god_execute" => Some(self.activity_god_execute(command)),
            "legacy_import_saved_game" => Some(self.legacy_import_saved_game(command)),
            "activity_import_legacy_werewolf" => {
                Some(self.activity_import_legacy_werewolf(command))
            }
            _ => None,
        }
    }

    fn activity_create(&self, command: &AppCommand) -> Result<serde_json::Value> {
        let instance_id = payload_str(command, "instance_id")?;
        let cartridge_id = payload_str(command, "cartridge_id")?;
        if self.activity_store.get_instance(instance_id)?.is_some() {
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
        let service = ActivityService::new(self.activity_store.clone(), random_provider);
        let engine = service.create_activity(instance_id, cartridge)?;
        self.activity_engines
            .lock()
            .map_err(|_| AppError::Other("Activity engine registry lock poisoned".into()))?
            .insert(instance_id.to_string(), engine);
        self.activity_view_for(instance_id, participant_id(command))
    }

    fn activity_transition(&self, command: &AppCommand) -> Result<serde_json::Value> {
        let instance_id = payload_str(command, "instance_id")?;
        let target = payload_str(command, "target")?;
        self.with_activity_engine(instance_id, |engine| engine.transition_lifecycle(target))?;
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
        let result =
            self.with_activity_engine(instance_id, |engine| engine.process_action(intent))?;
        match result {
            ProcessActionResult::Accepted { event_id, .. } => {
                let record = self
                    .activity_store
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

    fn activity_create_checkpoint(&self, command: &AppCommand) -> Result<serde_json::Value> {
        let instance_id = payload_str(command, "instance_id")?;
        let checkpoint =
            self.with_activity_engine(instance_id, |engine| engine.create_checkpoint())?;
        serde_json::to_value(checkpoint.as_str()).map_err(AppError::from)
    }

    fn activity_retry_effect(&self, command: &AppCommand) -> Result<serde_json::Value> {
        let effect_id = payload_str(command, "effect_id")?;
        EffectProcessor::new(self.activity_store.clone(), "").retry_effect(effect_id)?;
        Ok(serde_json::Value::Null)
    }

    fn activity_cancel_effect(&self, command: &AppCommand) -> Result<serde_json::Value> {
        let effect_id = payload_str(command, "effect_id")?;
        EffectProcessor::new(self.activity_store.clone(), "").cancel_effect(effect_id)?;
        Ok(serde_json::Value::Null)
    }

    fn activity_god_preview(&self, command: &AppCommand) -> Result<serde_json::Value> {
        ensure_god_authority(command)?;
        let instance_id = payload_str(command, "instance_id")?;
        let input = payload_str(command, "input")?;
        let service = GodService::new(self.activity_store.clone());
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
        self.pending_god_batches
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
            .activity_store
            .get_instance(instance_id)?
            .ok_or_else(|| {
                AppError::NotFound(format!("Activity instance '{instance_id}' not found"))
            })?;
        if current.state_content_hash != preview.expected_state_hash {
            return Err(AppError::Other(
                "GOD preview is stale because Activity state changed; preview again".into(),
            ));
        }

        let service = GodService::new(self.activity_store.clone());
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
        self.pending_god_batches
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

    fn legacy_import_saved_game(&self, command: &AppCommand) -> Result<serde_json::Value> {
        let snapshot: LegacyGameSessionSnapshot = serde_json::from_value(
            command
                .payload
                .get("snapshot")
                .cloned()
                .ok_or_else(|| AppError::Parse("Missing legacy snapshot".into()))?,
        )?;
        let result = LegacyImportService::new(self.activity_store.clone())
            .import_saved_game_session(snapshot)?;
        Ok(serde_json::json!({
            "instance_id": result.instance_id,
            "messages_imported": result.messages_imported,
            "has_legacy_game_state": result.has_legacy_game_state,
            "status": result.status.to_string(),
        }))
    }

    fn activity_import_legacy_werewolf(&self, command: &AppCommand) -> Result<serde_json::Value> {
        let snapshot: LegacyGameSessionSnapshot = serde_json::from_value(
            command
                .payload
                .get("snapshot")
                .cloned()
                .ok_or_else(|| AppError::Parse("Missing legacy Werewolf snapshot".into()))?,
        )?;
        if snapshot.game_mode != "werewolf" {
            return Err(AppError::Parse(
                "Only legacy Werewolf snapshots can enter the V6.1 migration path".into(),
            ));
        }
        let legacy_state = snapshot
            .werewolf_state
            .as_ref()
            .ok_or_else(|| AppError::Parse("Legacy Werewolf snapshot has no state".into()))?;
        let cartridge =
            WerewolfCartridge::from_legacy_state(legacy_state).map_err(AppError::Parse)?;
        let snapshot_value = serde_json::to_value(&snapshot)?;
        let snapshot_hash = format!("{:X}", Sha256::digest(to_canonical_json(&snapshot_value)));
        let instance_id = format!("werewolf.migrated.{}", &snapshot_hash[..16]);
        if self.activity_store.get_instance(&instance_id)?.is_some() {
            return self.activity_view_for(&instance_id, ParticipantId::new("user"));
        }

        let service = ActivityService::new(
            self.activity_store.clone(),
            Arc::new(CsprngRandomProvider::new()),
        );
        let engine = service.create_activity(instance_id.as_str(), Box::new(cartridge))?;
        engine.create_checkpoint()?;
        let branch_id = engine.main_branch_id().as_str().to_string();
        self.activity_store.append_audit_entry(&AuditRecord {
            id: format!("{instance_id}.legacy_werewolf_migration"),
            instance_id: instance_id.clone(),
            branch_id,
            event_id: None,
            kind: "legacy_werewolf_migration".into(),
            description: "Migrated supported legacy Werewolf state into V6.1 authority".into(),
            audit_json: serde_json::json!({
                "source_snapshot_hash": snapshot_hash,
                "source_preserved": true,
                "messages_preserved_in_source": snapshot.room_messages.len(),
            })
            .to_string(),
            created_at: Utc::now().to_rfc3339(),
        })?;
        self.activity_engines
            .lock()
            .map_err(|_| AppError::Other("Activity engine registry lock poisoned".into()))?
            .insert(instance_id.clone(), engine);
        self.activity_view_for(&instance_id, ParticipantId::new("user"))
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
            .activity_store
            .get_instance(instance_id)?
            .ok_or_else(|| {
                AppError::NotFound(format!("Activity instance '{instance_id}' not found"))
            })?;
        let branch = self
            .activity_store
            .get_main_branch(instance_id)?
            .ok_or_else(|| {
                AppError::NotFound(format!("Activity branch for '{instance_id}' not found"))
            })?;
        let (participants, active_window, schemas, teams, cartridge_projection) = self
            .with_activity_engine(instance_id, |engine| {
                let participants = engine.participants();
                let active_window = engine.active_window_for(&participant);
                let allowed = active_window
                    .as_ref()
                    .map(|window| window.allowed_schemas.clone())
                    .unwrap_or_default();
                let schemas = engine
                    .action_schemas()
                    .into_iter()
                    .filter(|schema| allowed.contains(&schema.id))
                    .collect::<Vec<_>>();
                let teams = engine.participant_teams(&participant);
                let cartridge_projection = engine.participant_projection(&participant);
                Ok((
                    participants,
                    active_window,
                    schemas,
                    teams,
                    cartridge_projection,
                ))
            })?;
        let recent_events = self.projected_events(instance_id, &participant, &teams, 20)?;
        let has_scripted_controllers = instance.cartridge_id.starts_with("stardust.werewolf");
        Ok(serde_json::json!({
            "id": instance.id,
            "lifecycle_state": instance.lifecycle_state,
            "cartridge_id": instance.cartridge_id,
            "state_content_hash": instance.state_content_hash,
            "participants": participants.into_iter().map(|id| serde_json::json!({
                "id": id.as_str(),
                "display_name": id.as_str(),
                "controller_kind": if id == participant {
                    "human"
                } else if has_scripted_controllers {
                    "scripted"
                } else {
                    "none"
                },
                "controller_label": null,
                "team": if id == participant { teams.first().map(|team| team.as_str()) } else { None },
            })).collect::<Vec<_>>(),
            "observers": [],
            "active_window": active_window,
            "legal_schemas": schemas,
            "recent_events": recent_events,
            "branch_id": branch.id,
            "is_god_modified": branch.is_god_modified,
            "cartridge_projection": cartridge_projection,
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
            self.activity_store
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
            self.activity_store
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

    fn legacy_import_status(&self, command: &AppCommand) -> Result<serde_json::Value> {
        serde_json::to_value(
            LegacyImportService::new(self.activity_store.clone())
                .get_legacy_status(payload_str(command, "instance_id")?)?,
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
            .activity_store
            .get_main_branch(instance_id)?
            .ok_or_else(|| {
                AppError::NotFound(format!("Activity branch for '{instance_id}' not found"))
            })?;
        let from = (branch.event_count - limit).max(0);
        let events = self
            .activity_store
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
            .activity_engines
            .lock()
            .map_err(|_| AppError::Other("Activity engine registry lock poisoned".into()))?;
        if !engines.contains_key(instance_id) {
            let instance = self
                .activity_store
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
                self.activity_store.clone(),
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
