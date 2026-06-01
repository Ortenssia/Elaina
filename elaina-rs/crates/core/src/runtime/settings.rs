use super::helpers::*;
use chrono::Utc;

use crate::interface::character::CharacterObject;
use crate::interface::command::AppCommand;
use crate::interface::{new_protocol_id, OperationStatus};
use crate::loader::character::CharacterCatalog;
use crate::loader::config::{
    load_runtime_config, save_runtime_config_vfs, update_skin_in_settings_vfs, RuntimeConfig,
};
use crate::loader::paths::{
    get_characters_dir, get_config_dir, get_project_root, list_available_skins,
};
use crate::renderer::resource::ensure_psd_cache;
use crate::service::agent::web_search::clear_browser_page_cache;
use crate::service::agent::world_artifacts::build_world_artifact_context;
use crate::service::diagnostics::write_diagnostics_bundle;
use crate::domain::life::{
    emotion::EmotionEventKind, intent::LifeIntentStatus, internal_monologue::MonologueKind,
};
use crate::domain::memory::profile::build_memory_profile;
use crate::domain::memory::rules::classify_intimacy_level;
use crate::service::proactive_os::ProactiveModeId;
use crate::service::release_gate::v3_transition_framework;
use crate::domain::task::{
    default_required_capabilities, parse_requested_steps, parse_world_artifact_refs,
    ActionStepPatch, ActionStepStatus, TaskPatch, TaskStatus,
};
use crate::service::v3_release::write_v3_release_evidence;
use crate::service::v4_release::write_v4_release_evidence;
use crate::{AppError, Result};

impl super::AppRuntime {
    pub(super) fn handle_settings_read(&self, command: &AppCommand) -> Result<serde_json::Value> {
        match payload_str(command, "scope")? {
            "status" => self.runtime_status(),
            "tts_models" => {
                let models = self.scan_local_tts_models();
                Ok(serde_json::to_value(models)?)
            }
            "runtime_config" => serde_json::to_value(load_runtime_config(&get_config_dir())?)
                .map_err(AppError::from),
            "skins" => {
                let config =
                    load_runtime_config(&get_config_dir()).unwrap_or_else(|_| self.config.clone());
                let skins: Vec<_> = list_available_skins()
                    .into_iter()
                    .map(|(name, path)| serde_json::json!({ "name": name, "path": path }))
                    .collect();
                Ok(serde_json::json!({
                    "success": true,
                    "skins": skins,
                    "current_skin": config.companion.skin,
                }))
            }
            "memory_info" => {
                let counts = self.repo.get_memory_counts()?;
                Ok(serde_json::json!({
                    "success": true,
                    "counts": counts,
                }))
            }
            "memory_profile" => serde_json::to_value(build_memory_profile(self.repo.as_ref())?)
                .map_err(AppError::from),
            "readiness_gate" => self.v1_readiness_gate(),
            "diagnostics_bundle" => self.diagnostics_bundle(),
            "proactive_os" => self.proactive_os_snapshot(),
            "v3_release_gate" => self.v3_release_gate_snapshot(),
            "v4_release_gate" => self.v4_release_gate_snapshot(),
            "v3_transition_framework" => {
                serde_json::to_value(v3_transition_framework()).map_err(AppError::from)
            }
            "scheduler_jobs" => serde_json::to_value(self.scheduler.list()).map_err(AppError::from),
            "scheduler_state" => Ok(serde_json::json!({
                "version": "scheduler-state-v1",
                "state_path": self.scheduler_state_path.clone(),
                "jobs": self.scheduler.list(),
            })),
            "tasks" => serde_json::to_value(self.tasks.list()).map_err(AppError::from),
            "action_plans" => {
                serde_json::to_value(self.action_plans.list()).map_err(AppError::from)
            }
            "world_artifacts" => {
                build_world_artifact_context(&command.payload).map_err(AppError::Other)
            }
            "dialogue_history" => {
                let limit = command
                    .payload
                    .get("limit")
                    .and_then(serde_json::Value::as_u64)
                    .unwrap_or(100) as usize;
                let snapshot = self.repo.get_memory_snapshot(limit)?;
                Ok(snapshot
                    .get("dialogue_history")
                    .cloned()
                    .unwrap_or_else(|| serde_json::json!([])))
            }
            "security_audit_log" => {
                let limit = command
                    .payload
                    .get("limit")
                    .and_then(serde_json::Value::as_u64)
                    .unwrap_or(80) as usize;
                serde_json::to_value(self.repo.get_security_audit_log(limit)?)
                    .map_err(AppError::from)
            }
            "security_grants" => {
                serde_json::to_value(self.repo.get_security_grants()?).map_err(AppError::from)
            }
            "characters" => {
                let catalog = CharacterCatalog::scan(get_characters_dir());
                let summaries = catalog.summaries();
                let active_id = self.get_active_character_id();
                Ok(serde_json::json!({
                    "success": true,
                    "characters": summaries,
                    "active_character_id": active_id,
                }))
            }
            "first_run_state" => {
                let state_path = get_project_root()
                    .join("Data")
                    .join("Runtime")
                    .join("first_run_state.json");
                let completed = state_path.exists();
                let wizard_data = if completed {
                    std::fs::read_to_string(&state_path)
                        .ok()
                        .and_then(|content| {
                            serde_json::from_str::<serde_json::Value>(&content).ok()
                        })
                        .unwrap_or_else(|| serde_json::json!({}))
                } else {
                    serde_json::json!({})
                };
                Ok(serde_json::json!({
                    "completed": completed,
                    "state_path": state_path,
                    "wizard_data": wizard_data,
                }))
            }
            "hit_zones" => {
                let catalog = CharacterCatalog::scan(get_characters_dir());
                let active_id = self.get_active_character_id();
                let hit_zones = catalog
                    .find(&active_id)
                    .map(|c| c.active_outfit().hit_zones.clone())
                    .unwrap_or_default();
                Ok(serde_json::to_value(hit_zones).unwrap_or_default())
            }
            "life_state" => self.life_state_snapshot(),
            "life_intents" => {
                let limit = command
                    .payload
                    .get("limit")
                    .and_then(serde_json::Value::as_u64)
                    .unwrap_or(20) as usize;
                self.life_intents_snapshot(limit)
            }
            "internal_monologue" => {
                let limit = command
                    .payload
                    .get("limit")
                    .and_then(serde_json::Value::as_u64)
                    .unwrap_or(20) as usize;
                let kind = command
                    .payload
                    .get("kind")
                    .and_then(serde_json::Value::as_str)
                    .and_then(MonologueKind::from_filter);
                self.internal_monologue_snapshot(limit, kind)
            }
            scope => Err(AppError::Unsupported(format!(
                "Settings read scope '{scope}' is not supported"
            ))),
        }
    }

    pub(super) async fn handle_plugin_invoke(
        &self,
        command: &AppCommand,
    ) -> Result<serde_json::Value> {
        let source = payload_str(command, "source")?;
        if !source.starts_with("plugin.") {
            return Err(AppError::PermissionDenied(format!(
                "Plugin invoke source '{source}' must use the plugin.* namespace"
            )));
        }
        let target = payload_str(command, "target")?;
        let kind = payload_str(command, "kind")?;
        let payload = command
            .payload
            .get("payload")
            .cloned()
            .unwrap_or_else(|| serde_json::json!({}));
        let nested = AppCommand {
            protocol_version: crate::interface::BACKEND_PROTOCOL_VERSION.into(),
            id: new_protocol_id("cmd"),
            source: source.to_string(),
            target: target.to_string(),
            kind: command_kind_from_wire(kind),
            correlation_id: command.correlation_id.clone(),
            causation_id: Some(command.id.clone()),
            payload,
            timestamp: Utc::now(),
        };
        let result = Box::pin(self.dispatch(nested)).await?;
        serde_json::to_value(result).map_err(AppError::from)
    }

    pub(super) async fn handle_settings_write(
        &self,
        command: &AppCommand,
    ) -> Result<serde_json::Value> {
        match payload_str(command, "action")? {
            "save_runtime_config" => {
                let config_value = command
                    .payload
                    .get("config")
                    .cloned()
                    .ok_or_else(|| AppError::Parse("Missing 'config' in payload".into()))?;
                let config: RuntimeConfig = serde_json::from_value(config_value)?;
                save_runtime_config_vfs(&self.vfs_mount, &config).await?;
                // Sync idle_proactive_greeting scheduler job with proactive_companion toggle
                let greeting_job_id = "idle_proactive_greeting";
                if self
                    .scheduler
                    .set_enabled(greeting_job_id, config.companion.proactive_companion)
                    .is_none()
                {
                    tracing::warn!(
                        "Scheduler job '{}' not found when syncing proactive_companion",
                        greeting_job_id
                    );
                }
                self.persist_scheduler_state()?;
                Ok(serde_json::json!({
                    "success": true,
                    "proactive_companion": config.companion.proactive_companion,
                    "idle_greeting_enabled": config.companion.proactive_companion,
                }))
            }
            "set_skin" => {
                let skin_path = payload_str(command, "skin_path")?;
                ensure_psd_cache(skin_path)?;
                update_skin_in_settings_vfs(&self.vfs_mount, skin_path).await?;
                Ok(serde_json::Value::Null)
            }
            "switch_character" => {
                let character_id = payload_str(command, "character_id")?;
                let catalog = CharacterCatalog::scan(get_characters_dir());
                if catalog.find(character_id).is_none() {
                    return Err(AppError::NotFound(format!(
                        "Character '{}' not found",
                        character_id
                    )));
                }
                self.set_active_character_id(character_id);
                self.event_bus.emit(crate::interface::event_types::AppEvent::Ui(
                    crate::interface::event_types::UiEvent::CharacterChanged {
                        id: character_id.to_string(),
                    },
                ));
                Ok(serde_json::json!({
                    "success": true,
                    "active_character_id": character_id,
                }))
            }
            "grant_security_capability" => {
                let source = payload_str(command, "source")?;
                let target = payload_str(command, "target")?;
                let reason = command
                    .payload
                    .get("reason")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("User granted plugin capability access");
                let kind = payload_command_kind(command, "kind")?;
                let scope_json = command
                    .payload
                    .get("scope_json")
                    .or_else(|| command.payload.get("scope"))
                    .cloned()
                    .unwrap_or_else(|| serde_json::json!({}));
                let expires_at = command
                    .payload
                    .get("expires_at")
                    .and_then(serde_json::Value::as_str);
                let grant = self.repo.upsert_security_grant(
                    source,
                    target,
                    kind.as_ref(),
                    reason,
                    &scope_json,
                    expires_at,
                    &command.source,
                )?;
                serde_json::to_value(grant).map_err(AppError::from)
            }
            "revoke_security_capability" => {
                let source = payload_str(command, "source")?;
                let target = payload_str(command, "target")?;
                let kind = payload_command_kind(command, "kind")?;
                self.repo
                    .revoke_security_grant(source, target, kind.as_ref())?;
                Ok(serde_json::json!({
                    "success": true,
                    "source": source,
                    "target": target,
                }))
            }
            "enable_scheduler_job" => {
                let id = payload_str(command, "id")?;
                let job = self
                    .scheduler
                    .set_enabled(id, true)
                    .ok_or_else(|| AppError::NotFound(format!("Scheduler job '{id}' not found")))?;
                self.persist_scheduler_state()?;
                self.emit_scheduler_event(command, &job, OperationStatus::Finished);
                serde_json::to_value(job).map_err(AppError::from)
            }
            "disable_scheduler_job" => {
                let id = payload_str(command, "id")?;
                let job = self
                    .scheduler
                    .set_enabled(id, false)
                    .ok_or_else(|| AppError::NotFound(format!("Scheduler job '{id}' not found")))?;
                self.persist_scheduler_state()?;
                self.emit_scheduler_event(command, &job, OperationStatus::Cancelled);
                serde_json::to_value(job).map_err(AppError::from)
            }
            "run_scheduler_job" => {
                let id = payload_str(command, "id")?;
                let execute = command
                    .payload
                    .get("execute")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(false);
                self.enqueue_scheduler_job(command, id, execute).await
            }
            "tick_scheduler" => self.tick_scheduler(command).await,
            "set_proactive_mode" => {
                let mode = payload_str(command, "mode")?;
                let mode = ProactiveModeId::from_wire(mode).ok_or_else(|| {
                    AppError::Unsupported(format!("Proactive mode '{mode}' is not supported"))
                })?;
                if let Ok(mut guard) = self.proactive_mode.write() {
                    *guard = mode;
                }
                self.proactive_os_snapshot()
            }
            "write_diagnostics_bundle" => {
                let bundle = self.build_diagnostics_bundle_value()?;
                serde_json::to_value(write_diagnostics_bundle(bundle)?).map_err(AppError::from)
            }
            "write_v3_release_evidence" => {
                let snapshot = self.build_v3_release_gate_snapshot()?;
                serde_json::to_value(write_v3_release_evidence(snapshot)?).map_err(AppError::from)
            }
            "write_v4_release_evidence" => {
                let snapshot = self.build_v4_release_gate_snapshot()?;
                serde_json::to_value(write_v4_release_evidence(snapshot)?).map_err(AppError::from)
            }
            "clear_browser_page_cache" => {
                let (path, removed_files) = clear_browser_page_cache()?;
                Ok(serde_json::json!({
                    "success": true,
                    "cache_path": path.display().to_string(),
                    "removed_files": removed_files,
                }))
            }
            "create_task" => {
                let title = payload_str(command, "title")?;
                let id = command
                    .payload
                    .get("id")
                    .and_then(serde_json::Value::as_str)
                    .map(ToString::to_string)
                    .unwrap_or_else(|| new_protocol_id("task"));
                let priority = command
                    .payload
                    .get("priority")
                    .and_then(serde_json::Value::as_i64)
                    .unwrap_or(50) as i32;
                let schedule = command
                    .payload
                    .get("schedule")
                    .and_then(serde_json::Value::as_str)
                    .map(ToString::to_string);
                let memory_context = command
                    .payload
                    .get("memory_context")
                    .cloned()
                    .unwrap_or_else(|| serde_json::json!({}));
                let task = self.tasks.create(
                    id,
                    title.to_string(),
                    command.source.clone(),
                    priority,
                    schedule,
                    default_required_capabilities(&command.payload),
                    memory_context,
                );
                self.persist_task(&task)?;
                self.emit_task_event(command, &task, OperationStatus::Accepted);
                serde_json::to_value(task).map_err(AppError::from)
            }
            "update_task" => {
                let id = payload_str(command, "id")?;
                let patch = TaskPatch {
                    title: command
                        .payload
                        .get("title")
                        .and_then(serde_json::Value::as_str)
                        .map(ToString::to_string),
                    priority: command
                        .payload
                        .get("priority")
                        .and_then(serde_json::Value::as_i64)
                        .map(|value| value as i32),
                    schedule: command.payload.get("schedule").map(|value| {
                        if value.is_null() {
                            None
                        } else {
                            value.as_str().map(ToString::to_string)
                        }
                    }),
                    status: command
                        .payload
                        .get("status")
                        .cloned()
                        .map(serde_json::from_value)
                        .transpose()?,
                    required_capabilities: command
                        .payload
                        .get("required_capabilities")
                        .map(default_required_capabilities),
                    memory_context: command.payload.get("memory_context").cloned(),
                    last_error: command.payload.get("last_error").map(|value| {
                        if value.is_null() {
                            None
                        } else {
                            value.as_str().map(ToString::to_string)
                        }
                    }),
                };
                let task = self
                    .tasks
                    .update(id, patch)
                    .ok_or_else(|| AppError::NotFound(format!("Task '{id}' not found")))?;
                self.persist_task(&task)?;
                self.emit_task_event(command, &task, task_status_to_operation(&task.status));
                match task.status {
                    TaskStatus::Completed => {
                        self.record_life_emotion_event(EmotionEventKind::TaskCompleted);
                        self.record_life_intent_task_outcome(&task.id, LifeIntentStatus::Executed);
                    }
                    TaskStatus::Failed => {
                        self.record_life_emotion_event(EmotionEventKind::TaskFailed);
                        self.record_life_intent_task_outcome(&task.id, LifeIntentStatus::Failed);
                    }
                    TaskStatus::Cancelled => {
                        self.record_life_intent_task_outcome(&task.id, LifeIntentStatus::Suppressed)
                    }
                    _ => {}
                }
                serde_json::to_value(task).map_err(AppError::from)
            }
            "cancel_task" => {
                let id = payload_str(command, "id")?;
                let task = self
                    .tasks
                    .update(
                        id,
                        TaskPatch {
                            status: Some(TaskStatus::Cancelled),
                            last_error: Some(None),
                            ..TaskPatch::default()
                        },
                    )
                    .ok_or_else(|| AppError::NotFound(format!("Task '{id}' not found")))?;
                self.persist_task(&task)?;
                self.emit_task_event(command, &task, OperationStatus::Cancelled);
                serde_json::to_value(task).map_err(AppError::from)
            }
            "create_action_plan" => {
                let task_id = payload_str(command, "task_id")?;
                let task = self
                    .tasks
                    .get(task_id)
                    .ok_or_else(|| AppError::NotFound(format!("Task '{task_id}' not found")))?;
                let plan_id = command
                    .payload
                    .get("id")
                    .and_then(serde_json::Value::as_str)
                    .map(ToString::to_string)
                    .unwrap_or_else(|| new_protocol_id("plan"));
                let plan = self.action_plans.create_for_task(
                    plan_id,
                    &task,
                    parse_requested_steps(&command.payload),
                    Some(parse_world_artifact_refs(&command.payload)),
                );
                self.persist_action_plan(&plan)?;
                self.emit_action_plan_event(command, &plan, OperationStatus::Accepted);
                serde_json::to_value(plan).map_err(AppError::from)
            }
            "start_action_plan" => {
                let id = payload_str(command, "id")?;
                let plan = self
                    .action_plans
                    .start(id)
                    .ok_or_else(|| AppError::NotFound(format!("Action plan '{id}' not found")))?;
                if let Some(task) = self.tasks.update(
                    &plan.task_id,
                    TaskPatch {
                        status: Some(TaskStatus::Running),
                        last_error: Some(None),
                        ..TaskPatch::default()
                    },
                ) {
                    self.emit_task_event(command, &task, OperationStatus::Started);
                    self.persist_task(&task)?;
                }
                self.persist_action_plan(&plan)?;
                self.emit_action_plan_event(command, &plan, OperationStatus::Started);
                serde_json::to_value(plan).map_err(AppError::from)
            }
            "execute_action_plan" => {
                let id = payload_str(command, "id")?;
                let plan = self.execute_action_plan(command, id).await?;
                serde_json::to_value(plan).map_err(AppError::from)
            }
            "complete_action_step" => {
                let plan_id = payload_str(command, "plan_id")?;
                let step_id = payload_str(command, "step_id")?;
                let plan = self
                    .action_plans
                    .patch_step(
                        plan_id,
                        step_id,
                        ActionStepPatch {
                            status: Some(ActionStepStatus::Completed),
                            result: Some(command.payload.get("result").cloned()),
                            error: Some(None),
                        },
                    )
                    .ok_or_else(|| {
                        AppError::NotFound(format!(
                            "Action plan '{plan_id}' step '{step_id}' not found"
                        ))
                    })?;
                self.persist_action_plan(&plan)?;
                self.emit_action_plan_event(command, &plan, action_plan_operation_status(&plan));
                self.maybe_close_action_loop(command, &plan)?;
                serde_json::to_value(plan).map_err(AppError::from)
            }
            "fail_action_step" => {
                let plan_id = payload_str(command, "plan_id")?;
                let step_id = payload_str(command, "step_id")?;
                let error = command
                    .payload
                    .get("error")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("Action step failed")
                    .to_string();
                let plan = self
                    .action_plans
                    .patch_step(
                        plan_id,
                        step_id,
                        ActionStepPatch {
                            status: Some(ActionStepStatus::Failed),
                            result: None,
                            error: Some(Some(error.clone())),
                        },
                    )
                    .ok_or_else(|| {
                        AppError::NotFound(format!(
                            "Action plan '{plan_id}' step '{step_id}' not found"
                        ))
                    })?;
                if let Some(task) = self.tasks.update(
                    &plan.task_id,
                    TaskPatch {
                        status: Some(TaskStatus::Failed),
                        last_error: Some(Some(error)),
                        ..TaskPatch::default()
                    },
                ) {
                    self.persist_task(&task)?;
                    self.emit_task_event(command, &task, OperationStatus::Failed);
                    self.record_life_emotion_event(EmotionEventKind::TaskFailed);
                }
                self.persist_action_plan(&plan)?;
                self.emit_action_plan_event(command, &plan, OperationStatus::Failed);
                serde_json::to_value(plan).map_err(AppError::from)
            }
            "complete_first_run" => {
                let state_path = get_project_root()
                    .join("Data")
                    .join("Runtime")
                    .join("first_run_state.json");
                if let Some(parent) = state_path.parent() {
                    std::fs::create_dir_all(parent).ok();
                }
                let wizard_data = command
                    .payload
                    .get("wizard_data")
                    .cloned()
                    .unwrap_or_else(|| serde_json::json!({}));
                let state = serde_json::json!({
                    "completed": true,
                    "completed_at": Utc::now().to_rfc3339(),
                    "wizard_data": wizard_data,
                });
                std::fs::write(
                    &state_path,
                    serde_json::to_string_pretty(&state).unwrap_or_default(),
                )
                .map_err(|e| AppError::Io(e))?;
                Ok(serde_json::json!({
                    "success": true,
                    "state_path": state_path,
                }))
            }
            "record_memory_audit" => {
                let summary = payload_str(command, "summary")?;
                let event_type = command
                    .payload
                    .get("event_type")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("memory_audit");
                self.repo.add_episodic_milestone(event_type, summary)?;
                self.emit_memory_audit_event(command, event_type, summary);
                Ok(serde_json::json!({
                    "success": true,
                    "event_type": event_type,
                    "summary": summary,
                }))
            }
            action => Err(AppError::Unsupported(format!(
                "Settings write action '{action}' is not supported"
            ))),
        }
    }

    pub(super) fn handle_state_update(&self, command: &AppCommand) -> Result<serde_json::Value> {
        match payload_str(command, "action")? {
            "force_state" => {
                if let Some(intimacy) = command
                    .payload
                    .get("intimacy")
                    .and_then(serde_json::Value::as_f64)
                {
                    let level = classify_intimacy_level(intimacy);
                    self.repo.set_character_state("intimacy", level, intimacy)?;
                }
                if let Some(mood) = command
                    .payload
                    .get("mood")
                    .and_then(serde_json::Value::as_str)
                {
                    self.repo.set_character_state("mood", mood, 0.0)?;
                }
                Ok(serde_json::Value::Null)
            }
            "update_intimacy" => {
                let delta = command
                    .payload
                    .get("delta")
                    .and_then(serde_json::Value::as_f64)
                    .ok_or_else(|| AppError::Parse("Missing 'delta' in payload".into()))?;
                let current = self
                    .repo
                    .get_character_state("intimacy")?
                    .map(|state| state.val_num)
                    .unwrap_or(20.0);
                let next = (current + delta).clamp(0.0, 100.0);
                let level = classify_intimacy_level(next);
                self.repo.set_character_state("intimacy", level, next)?;
                Ok(serde_json::json!(next))
            }
            "clear_memory" => {
                let counts = self.repo.clear_memory(
                    payload_bool(command, "dialogue_history"),
                    payload_bool(command, "user_facts"),
                    payload_bool(command, "episodic_milestones"),
                    payload_bool(command, "reset_character_state"),
                    payload_bool(command, "custom_lore"),
                )?;
                Ok(serde_json::json!({
                    "success": true,
                    "counts": counts,
                }))
            }
            action => Err(AppError::Unsupported(format!(
                "State update action '{action}' is not supported"
            ))),
        }
    }

    pub(super) fn handle_knowledge_command(
        &self,
        command: &AppCommand,
    ) -> Result<serde_json::Value> {
        match payload_str(command, "action")? {
            "lore_entries" => {
                serde_json::to_value(self.repo.get_all_lore_entries()?).map_err(AppError::from)
            }
            "upsert_lore_entry" => {
                let key = payload_str(command, "key")?;
                let value = payload_str(command, "value")?;
                if key.trim().is_empty() || value.trim().is_empty() {
                    return Err(AppError::Parse("世界书条目的关键词和内容不能为空".into()));
                }
                self.repo.add_lore_entry(
                    key,
                    value,
                    command
                        .payload
                        .get("is_active")
                        .and_then(serde_json::Value::as_bool)
                        .unwrap_or(true),
                    command
                        .payload
                        .get("source")
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or("manual"),
                    command
                        .payload
                        .get("secondary_keys")
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or(""),
                    command
                        .payload
                        .get("priority")
                        .and_then(serde_json::Value::as_i64)
                        .unwrap_or(100) as i32,
                    command
                        .payload
                        .get("insertion_position")
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or("in_context"),
                    command
                        .payload
                        .get("scan_depth")
                        .and_then(serde_json::Value::as_i64)
                        .unwrap_or(5) as i32,
                    command
                        .payload
                        .get("scope")
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or("global"),
                    command
                        .payload
                        .get("match_mode")
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or("substring"),
                    command
                        .payload
                        .get("case_sensitive")
                        .and_then(serde_json::Value::as_bool)
                        .unwrap_or(false),
                )?;
                Ok(serde_json::Value::Null)
            }
            "delete_lore_entry" => {
                self.repo.delete_lore_entry(payload_str(command, "key")?)?;
                Ok(serde_json::Value::Null)
            }
            action => Err(AppError::Unsupported(format!(
                "Knowledge action '{action}' is not supported"
            ))),
        }
    }

    pub(super) fn runtime_status(&self) -> Result<serde_json::Value> {
        let intimacy = self
            .repo
            .get_character_state("intimacy")?
            .map(|state| state.val_num)
            .unwrap_or(20.0);
        let mood = self
            .repo
            .get_character_state("mood")?
            .map(|state| state.val_text)
            .unwrap_or_else(|| "Normal".into());
        Ok(serde_json::json!({
            "intimacy": intimacy,
            "mood": mood,
            "level_description": classify_intimacy_level(intimacy),
        }))
    }
}
