use chrono::Utc;

use crate::domain::life::{emotion::EmotionEventKind, intent::LifeIntentStatus};
use crate::domain::task::{
    default_required_capabilities, parse_requested_steps, parse_world_artifact_refs,
    ActionStepPatch, ActionStepStatus, TaskPatch, TaskStatus,
};
use crate::interface::command::AppCommand;
use crate::interface::{new_protocol_id, OperationStatus};
use crate::loader::character::CharacterCatalog;
use crate::loader::config::{save_runtime_config_vfs, update_skin_in_settings_vfs, RuntimeConfig};
use crate::loader::paths::{get_characters_dir, get_project_root};
use crate::renderer::resource::ensure_psd_cache;
use crate::service::agent::web_search::clear_browser_page_cache;
use crate::service::diagnostics::write_diagnostics_bundle;
use crate::service::proactive_os::ProactiveModeId;
use crate::service::v3_release::write_v3_release_evidence;
use crate::service::v4_release::write_v4_release_evidence;
use crate::{AppError, Result};

use super::super::helpers::*;

impl super::super::AppRuntime {
    pub(super) async fn handle_settings_write_body(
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
}
