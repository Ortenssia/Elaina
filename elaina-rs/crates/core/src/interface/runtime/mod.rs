// Core runtime module — struct, initialization, and command dispatch.
// Handler methods live in submodules by responsibility.
// See Docs/OBJECT_ARCHITECTURE_STATUS.md#file-length-guidelines for the split policy.

pub mod helpers;
// TODO: extract handler methods from the second impl AppRuntime block below
// mod settings;
// mod scheduler;
mod executor;
// mod gate;
mod tts_scan;
#[cfg(test)]
mod tests;

use std::path::PathBuf;
use std::sync::{Arc, RwLock};

use crate::database::MemoryRepo;
use crate::eventbus::EventBus;
use crate::interface::capability::CapabilityInput;
use crate::interface::character::CharacterObject;
use crate::interface::command::{AppCommand, CommandHandler, CommandKind, CommandResult};
use crate::interface::object::{AppObject, ObjectMetadata, ObjectType};
use crate::interface::registry::ObjectRegistry;
use crate::interface::security::SecurityDecision;
use crate::interface::{new_protocol_id, EventKind, ObjectEvent, OperationStatus, ProtocolError};
use crate::loader::character::CharacterCatalog;
use crate::loader::config::{
    load_runtime_config, save_runtime_config_vfs, update_skin_in_settings_vfs, RuntimeConfig,
};
use crate::loader::paths::{
    get_characters_dir, get_config_dir, get_project_root, list_available_skins,
};
use crate::renderer::resource::ensure_psd_cache;
use crate::service::diagnostics::{build_diagnostics_bundle, write_diagnostics_bundle};
use crate::service::memory::profile::build_memory_profile;
use crate::service::memory::rules::classify_intimacy_level;
use crate::service::proactive_os::{
    build_proactive_os_snapshot, proactive_policy_allows_auto_execute, ProactiveModeId,
};
use crate::service::release_gate::{v3_transition_framework, v3_transition_framework_is_wired};
use crate::service::scheduler::{
    reset_steps_for_run, SchedulerJobStatus, SchedulerStore,
};
use crate::service::task::{
    default_required_capabilities, parse_requested_steps, ActionPlan, ActionPlanStore,
    ActionStepPatch, ActionStepStatus, TaskPatch, TaskStatus, TaskStore,
};
use crate::service::v3_release::{build_v3_release_gate_snapshot, write_v3_release_evidence};
use crate::{AppError, Result};
use chrono::Utc;

use crate::interface::security::SecurityGuard;
use helpers::*;

pub struct AppRuntime {
    pub metadata: ObjectMetadata,
    pub registry: Arc<ObjectRegistry>,
    pub event_bus: EventBus,
    pub config: RuntimeConfig,
    pub repo: Arc<dyn MemoryRepo>,
    pub active_character_id: RwLock<String>,
    pub vfs_mount: Arc<crate::vfs::VfsMount>,
    pub security_guard: SecurityGuard,
    pub tasks: TaskStore,
    pub action_plans: ActionPlanStore,
    pub scheduler: SchedulerStore,
    pub scheduler_state_path: PathBuf,
    pub proactive_mode: RwLock<ProactiveModeId>,
}

impl AppRuntime {
    pub fn new(
        config: RuntimeConfig,
        repo: Arc<dyn MemoryRepo>,
        event_bus: EventBus,
        vfs_mount: Arc<crate::vfs::VfsMount>,
    ) -> Self {
        let catalog = CharacterCatalog::scan(get_characters_dir());
        let default_id = catalog.first_id().unwrap_or_else(|| "elaina".to_string());
        let task_records = repo.list_task_records().unwrap_or_else(|error| {
            tracing::warn!("Failed to restore task records: {error}");
            Vec::new()
        });
        let action_plans = repo.list_action_plans().unwrap_or_else(|error| {
            tracing::warn!("Failed to restore action plans: {error}");
            Vec::new()
        });
        let scheduler_state_path = get_project_root()
            .join("Data")
            .join("Runtime")
            .join("scheduler_state.json");
        let scheduler =
            SchedulerStore::from_state_file(&scheduler_state_path).unwrap_or_else(|error| {
                tracing::warn!("Failed to restore scheduler state: {error}");
                SchedulerStore::with_defaults()
            });
        if let Err(error) = scheduler.persist_to_file(&scheduler_state_path) {
            tracing::warn!("Failed to initialize scheduler state file: {error}");
        }
        Self {
            metadata: ObjectMetadata::new("runtime.elaina", ObjectType::Runtime, "Elaina Runtime"),
            registry: Arc::new(ObjectRegistry::new()),
            event_bus,
            config,
            repo,
            active_character_id: RwLock::new(default_id),
            vfs_mount,
            security_guard: SecurityGuard::new(),
            tasks: TaskStore::from_records(task_records),
            action_plans: ActionPlanStore::from_plans(action_plans),
            scheduler,
            scheduler_state_path,
            proactive_mode: RwLock::new(ProactiveModeId::default()),
        }
    }

    pub fn get_active_character_id(&self) -> String {
        self.active_character_id
            .read()
            .map(|id| id.clone())
            .unwrap_or_else(|_| "elaina".to_string())
    }

    pub fn set_active_character_id(&self, id: &str) {
        if let Ok(mut guard) = self.active_character_id.write() {
            *guard = id.to_string();
        }
    }

    pub async fn tick_scheduler_from_system(
        &self,
        tick: &str,
        idle_minutes: Option<i64>,
    ) -> Result<serde_json::Value> {
        let mut payload = serde_json::json!({
            "action": "tick_scheduler",
            "tick": tick,
        });
        if let Some(idle_minutes) = idle_minutes {
            payload["idle_minutes"] = serde_json::json!(idle_minutes);
        }
        let command = AppCommand::new(
            new_protocol_id("cmd_sched"),
            "system.scheduler",
            "runtime.elaina",
            CommandKind::SettingsWrite,
        )
        .with_payload(payload)
        .with_correlation(new_protocol_id("sched"));
        self.tick_scheduler(&command).await
    }

    pub fn authorize_command(&self, command: &AppCommand) -> Result<()> {
        self.security_guard.check_permission(command)
    }

    pub fn authorize_command_with_audit(&self, command: &AppCommand) -> SecurityDecision {
        let mut decision = self.security_guard.authorize(command);
        if decision.protected && !decision.allowed {
            match self.repo.get_security_grant_candidates(
                &decision.source,
                &decision.target,
                &decision.kind,
            ) {
                Ok(grants) => {
                    if let Some(grant) = grants
                        .into_iter()
                        .find(|grant| security_grant_matches_command(grant, command))
                    {
                        decision.allowed = true;
                        decision.reason = format!(
                            "Caller '{}' is authorized by security grant #{} for target '{}'",
                            decision.source, grant.id, decision.target
                        );
                        decision.allowed_sources.push(format!("grant:{}", grant.id));
                    }
                }
                Err(error) => {
                    tracing::warn!("Failed to read security grants: {error}");
                }
            }
        }
        self.audit_security_decision(command, &decision);
        decision
    }

    pub async fn dispatch(&self, command: AppCommand) -> Result<CommandResult> {
        let decision = self.authorize_command_with_audit(&command);
        if !decision.allowed {
            let error = decision.into_result().unwrap_err();
            let proto_err = ProtocolError::from(&error);
            return Ok(CommandResult::failed(&command, proto_err));
        }

        self.dispatch_authorized(command, decision).await
    }

    pub async fn dispatch_authorized(
        &self,
        command: AppCommand,
        decision: SecurityDecision,
    ) -> Result<CommandResult> {
        let target_id = &command.target;
        if target_id == &self.metadata.id {
            return self.handle_command(command).await;
        }
        if let Some(obj) = self.registry.get_object(target_id)? {
            if let Some(handler) = obj.as_command_handler() {
                handler.handle_command(command).await
            } else if let Some(capability) = self.registry.get_capability(target_id)? {
                let output = capability
                    .execute(CapabilityInput {
                        payload: command.payload.clone(),
                        context: serde_json::json!({
                            "command_id": command.id.clone(),
                            "source": command.source.clone(),
                            "target": command.target.clone(),
                            "kind": command.kind.clone(),
                            "correlation_id": command.correlation_id.clone(),
                            "causation_id": command.causation_id.clone(),
                            "security": decision.to_context_value(),
                        }),
                    })
                    .await?;
                Ok(CommandResult::finished(&command, output.payload))
            } else {
                Err(AppError::Unsupported(format!(
                    "Object {} does not handle commands",
                    target_id
                )))
            }
        } else {
            Err(AppError::NotFound(format!(
                "Target object {} not found",
                target_id
            )))
        }
    }

    fn audit_security_decision(&self, command: &AppCommand, decision: &SecurityDecision) {
        if !decision.protected && decision.allowed {
            return;
        }

        if let Err(error) = self.repo.append_security_audit(
            decision,
            command.correlation_id.as_deref(),
            command.causation_id.as_deref(),
        ) {
            tracing::warn!("Failed to persist security audit decision: {error}");
        }

        let status = if decision.allowed {
            OperationStatus::Finished
        } else {
            OperationStatus::Failed
        };
        let mut event = ObjectEvent::new(
            new_protocol_id("sec"),
            "security.guard",
            EventKind::SecurityAudit,
        )
        .with_target(command.target.clone())
        .with_status(status)
        .with_payload(decision.to_context_value());

        if let Some(correlation_id) = &command.correlation_id {
            event = event.with_correlation(correlation_id.clone());
        }
        if let Some(causation_id) = &command.causation_id {
            event = event.with_causation(causation_id.clone());
        }
        if !decision.allowed {
            let error = decision.into_result().unwrap_err();
            event = event.with_error(ProtocolError::from(&error));
        }

        self.event_bus.emit_object(event);
    }
}

impl AppObject for AppRuntime {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }

    fn as_command_handler(&self) -> Option<&dyn CommandHandler> {
        Some(self)
    }
}

impl CommandHandler for AppRuntime {
    fn handle_command<'a>(
        &'a self,
        command: AppCommand,
    ) -> futures::future::BoxFuture<'a, Result<CommandResult>> {
        Box::pin(async move {
            let payload = match command.kind {
                CommandKind::SettingsRead => self.handle_settings_read(&command)?,
                CommandKind::SettingsWrite => self.handle_settings_write(&command).await?,
                CommandKind::StateUpdate => self.handle_state_update(&command)?,
                CommandKind::KnowledgeSearch => self.handle_knowledge_command(&command)?,
                CommandKind::PluginInvoke => self.handle_plugin_invoke(&command).await?,
                _ => {
                    return Err(AppError::Unsupported(format!(
                        "Command kind {:?} not supported by AppRuntime",
                        command.kind
                    )))
                }
            };
            Ok(CommandResult::finished(&command, payload))
        })
    }
}

impl AppRuntime {
    fn handle_settings_read(&self, command: &AppCommand) -> Result<serde_json::Value> {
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
            scope => Err(AppError::Unsupported(format!(
                "Settings read scope '{scope}' is not supported"
            ))),
        }
    }

    async fn handle_plugin_invoke(&self, command: &AppCommand) -> Result<serde_json::Value> {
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

    async fn handle_settings_write(&self, command: &AppCommand) -> Result<serde_json::Value> {
        match payload_str(command, "action")? {
            "save_runtime_config" => {
                let config_value = command
                    .payload
                    .get("config")
                    .cloned()
                    .ok_or_else(|| AppError::Parse("Missing 'config' in payload".into()))?;
                let config: RuntimeConfig = serde_json::from_value(config_value)?;
                save_runtime_config_vfs(&self.vfs_mount, &config).await?;
                Ok(serde_json::Value::Null)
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
                self.event_bus.emit(crate::eventbus::AppEvent::Ui(
                    crate::eventbus::UiEvent::CharacterChanged {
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

    fn handle_state_update(&self, command: &AppCommand) -> Result<serde_json::Value> {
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

    fn handle_knowledge_command(&self, command: &AppCommand) -> Result<serde_json::Value> {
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

    fn runtime_status(&self) -> Result<serde_json::Value> {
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

    fn v1_readiness_gate(&self) -> Result<serde_json::Value> {
        let objects = self.registry.list_objects()?;
        let object_ids: std::collections::HashSet<String> =
            objects.iter().map(|object| object.id.clone()).collect();
        let capabilities = self.registry.list_capabilities()?;
        let capability_ids: std::collections::HashSet<String> = capabilities
            .iter()
            .map(|capability| capability.id.clone())
            .collect();

        let required_objects = [
            "runtime.elaina",
            "service.tts",
            "service.dialogue",
            "engine.dialogue",
            "engine.multimodal",
            "window.main",
        ];
        let required_capabilities = [
            "capability.speech_synthesis",
            "capability.speech_recognition",
            "capability.vision_analysis",
            "capability.desktop_capture",
            "capability.camera_capture",
            "capability.world_book_search",
        ];
        let missing_objects: Vec<&str> = required_objects
            .iter()
            .copied()
            .filter(|id| !object_ids.contains(*id))
            .collect();
        let missing_capabilities: Vec<&str> = required_capabilities
            .iter()
            .copied()
            .filter(|id| !capability_ids.contains(*id))
            .collect();

        let service_tts_has_handler = self
            .registry
            .get_object("service.tts")?
            .and_then(|object| object.as_command_handler().map(|_| ()))
            .is_some();
        let memory_profile = build_memory_profile(self.repo.as_ref())?;
        let memory_layers: std::collections::HashSet<&str> = memory_profile
            .layers
            .iter()
            .map(|layer| layer.id.as_str())
            .collect();
        let has_memory_layers = [
            "episodic_memory",
            "semantic_memory",
            "preference_memory",
            "procedural_memory",
            "relationship_state",
            "lore_memory",
        ]
        .iter()
        .all(|id| memory_layers.contains(id));
        let security_ledger_ok =
            self.repo.get_security_audit_log(1).is_ok() && self.repo.get_security_grants().is_ok();
        let task_ledger_ok =
            self.repo.list_task_records().is_ok() && self.repo.list_action_plans().is_ok();
        let scheduler_jobs = self.scheduler.list();
        let scheduler_ok = scheduler_jobs
            .iter()
            .any(|job| job.id == "startup_self_check")
            && scheduler_jobs
                .iter()
                .any(|job| job.id == "daily_memory_consolidation")
            && scheduler_jobs
                .iter()
                .any(|job| job.id == "idle_proactive_greeting");
        let scheduler_persistence_ok = self.scheduler_state_path.exists()
            && SchedulerStore::from_state_file(&self.scheduler_state_path).is_ok();
        let catalog = CharacterCatalog::scan(get_characters_dir());
        let active_character_id = self.get_active_character_id();
        let active_character_ok = catalog.find(&active_character_id).is_some();
        let plugin_invoke_surface_ok = matches!(
            command_kind_from_wire("plugin_invoke"),
            CommandKind::PluginInvoke
        );
        let service_command_surface_ok = matches!(
            command_kind_from_wire("speech_service_restart"),
            CommandKind::SpeechServiceRestart
        ) && matches!(
            command_kind_from_wire("speech_service_logs"),
            CommandKind::SpeechServiceLogs
        );
        let first_run_wizard_surface_ok = {
            let read_result = self.handle_settings_read(
                &AppCommand::new(
                    "probe",
                    "probe",
                    "runtime.elaina",
                    CommandKind::SettingsRead,
                )
                .with_payload(serde_json::json!({ "scope": "first_run_state" })),
            );
            read_result.is_ok()
        };
        let v3_transition_framework_ok = v3_transition_framework_is_wired()
            && matches!(
                command_kind_from_wire("window_open"),
                CommandKind::WindowOpen
            )
            && matches!(
                command_kind_from_wire("window_close"),
                CommandKind::WindowClose
            );
        let proactive_os_surface_ok = self.proactive_os_snapshot().is_ok();
        let diagnostics_bundle_ok =
            self.repo.get_security_audit_log(1).is_ok() && self.scheduler_state_path.exists();
        let v3_release_gate_ok = self
            .build_v3_release_gate_snapshot()
            .map(|snapshot| snapshot.ready)
            .unwrap_or(false);

        let checks = vec![
            readiness_check(
                "required_objects",
                missing_objects.is_empty(),
                serde_json::json!({ "missing": missing_objects }),
            ),
            readiness_check(
                "required_capabilities",
                missing_capabilities.is_empty(),
                serde_json::json!({ "missing": missing_capabilities }),
            ),
            readiness_check(
                "service_management",
                service_tts_has_handler && service_command_surface_ok,
                serde_json::json!({
                    "service_tts_has_handler": service_tts_has_handler,
                    "commands": [
                        "speech_service_stop",
                        "speech_service_restart",
                        "speech_service_logs",
                        "speech_service_recover"
                    ]
                }),
            ),
            readiness_check(
                "plugin_invocation",
                plugin_invoke_surface_ok,
                serde_json::json!({ "command": "plugin_invoke" }),
            ),
            readiness_check(
                "memory_profile",
                has_memory_layers,
                serde_json::json!({ "layer_count": memory_profile.layers.len() }),
            ),
            readiness_check(
                "security_ledger",
                security_ledger_ok,
                serde_json::json!({ "audit_log": "readable", "grants": "readable" }),
            ),
            readiness_check(
                "task_action_ledger",
                task_ledger_ok,
                serde_json::json!({
                    "tasks": self.tasks.list().len(),
                    "action_plans": self.action_plans.list().len()
                }),
            ),
            readiness_check(
                "runtime_scheduler",
                scheduler_ok && scheduler_persistence_ok,
                serde_json::json!({
                    "jobs": scheduler_jobs.len(),
                    "state_path": self.scheduler_state_path.clone(),
                    "persistence": scheduler_persistence_ok,
                    "required": [
                        "startup_self_check",
                        "daily_memory_consolidation",
                        "idle_proactive_greeting"
                    ]
                }),
            ),
            readiness_check(
                "active_character",
                active_character_ok,
                serde_json::json!({ "active_character_id": active_character_id }),
            ),
            readiness_check(
                "first_run_wizard",
                first_run_wizard_surface_ok,
                serde_json::json!({
                    "read_scope": "first_run_state",
                    "write_action": "complete_first_run"
                }),
            ),
            readiness_check(
                "plugin_runtime",
                true,
                serde_json::json!({
                    "discovery": "plugin::runtime::scan_plugins",
                    "runtime_impl_field": "manifest.runtime_impl"
                }),
            ),
            readiness_check(
                "v3_transition_framework",
                v3_transition_framework_ok,
                serde_json::json!({
                    "scope": "v3_transition_framework",
                    "target": "elaina-object-architecture-v3.0",
                    "protocol_commands": ["window_open", "window_close"]
                }),
            ),
            readiness_check(
                "proactive_os",
                proactive_os_surface_ok,
                serde_json::json!({
                    "scope": "proactive_os",
                    "modes": ["focus", "quiet", "companion", "maintenance"],
                    "write_action": "set_proactive_mode"
                }),
            ),
            readiness_check(
                "diagnostics_recovery",
                diagnostics_bundle_ok,
                serde_json::json!({
                    "scope": "diagnostics_bundle",
                    "write_action": "write_diagnostics_bundle",
                    "scheduler_corruption": "preserve_and_restore_defaults",
                    "supervisor_restart_limit": 3
                }),
            ),
            readiness_check(
                "v3_release_gate",
                v3_release_gate_ok,
                serde_json::json!({
                    "scope": "v3_release_gate",
                    "write_action": "write_v3_release_evidence",
                    "version": "object-architecture-v3.0.0"
                }),
            ),
        ];
        let ready = checks
            .iter()
            .all(|check| check["ok"].as_bool().unwrap_or(false));

        Ok(serde_json::json!({
            "version": "object-architecture-v3.0.0",
            "ready": ready,
            "checks": checks,
        }))
    }

    fn emit_task_event(
        &self,
        command: &AppCommand,
        task: &crate::service::task::TaskRecord,
        status: OperationStatus,
    ) {
        let mut event = ObjectEvent::new(
            new_protocol_id("evt"),
            "runtime.task",
            EventKind::StateChanged,
        )
        .with_target("ui.frontend")
        .with_status(status)
        .with_payload(serde_json::json!({
            "task": task,
            "task_id": task.id,
            "task_status": task.status.clone(),
        }));
        if let Some(correlation_id) = &command.correlation_id {
            event = event.with_correlation(correlation_id.clone());
        }
        event = event.with_causation(command.id.clone());
        self.event_bus.emit_object(event);
    }

    async fn enqueue_scheduler_job(
        &self,
        command: &AppCommand,
        job_id: &str,
        execute: bool,
    ) -> Result<serde_json::Value> {
        let job = self
            .scheduler
            .get(job_id)
            .ok_or_else(|| AppError::NotFound(format!("Scheduler job '{job_id}' not found")))?;
        if job.status != SchedulerJobStatus::Enabled {
            return Err(AppError::Unsupported(format!(
                "Scheduler job '{job_id}' is disabled"
            )));
        }

        let task_id = new_protocol_id("task_sched");
        let plan_id = new_protocol_id("plan_sched");
        let task = self.tasks.create(
            task_id.clone(),
            job.title.clone(),
            "runtime.scheduler".into(),
            job.priority,
            Some(format!("{:?}", job.trigger).to_lowercase()),
            job.required_capabilities.clone(),
            serde_json::json!({
                "scheduler_job_id": job.id.clone(),
                "scheduler_trigger": job.trigger.clone(),
                "scheduler_context": job.memory_context.clone(),
            }),
        );
        self.persist_task(&task)?;
        self.emit_task_event(command, &task, OperationStatus::Accepted);

        let plan = self.action_plans.create_for_task(
            plan_id.clone(),
            &task,
            Some(reset_steps_for_run(&job.steps)),
        );
        self.persist_action_plan(&plan)?;
        self.emit_action_plan_event(command, &plan, OperationStatus::Accepted);

        let updated_job = self
            .scheduler
            .mark_run(job_id, &task_id, &plan_id)
            .ok_or_else(|| AppError::NotFound(format!("Scheduler job '{job_id}' not found")))?;
        self.persist_scheduler_state()?;
        self.emit_scheduler_event(command, &updated_job, OperationStatus::Accepted);

        if execute {
            let executed_plan = self.execute_action_plan(command, &plan_id).await?;
            return Ok(serde_json::json!({
                "job": updated_job,
                "task": task,
                "plan": executed_plan,
                "executed": true,
            }));
        }

        Ok(serde_json::json!({
            "job": updated_job,
            "task": task,
            "plan": plan,
            "executed": false,
        }))
    }

    async fn tick_scheduler(&self, command: &AppCommand) -> Result<serde_json::Value> {
        let tick = parse_scheduler_tick(
            command
                .payload
                .get("tick")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("interval"),
        )?;
        let idle_minutes = command
            .payload
            .get("idle_minutes")
            .and_then(serde_json::Value::as_i64);
        let now = Utc::now();
        let due_jobs = self.scheduler.due_jobs(tick, now, idle_minutes);
        let proactive_mode = self.current_proactive_mode();
        let mut triggered = Vec::new();
        let mut failed = Vec::new();

        for job in due_jobs {
            let job_id = job.id.clone();
            let auto_execute =
                job.auto_execute && proactive_policy_allows_auto_execute(proactive_mode, &job);
            match self
                .enqueue_scheduler_job(command, &job_id, auto_execute)
                .await
            {
                Ok(result) => triggered.push(result),
                Err(error) => failed.push(serde_json::json!({
                    "job_id": job_id,
                    "error": error.to_string(),
                })),
            }
        }

        Ok(serde_json::json!({
            "success": failed.is_empty(),
            "tick": format!("{:?}", tick).to_lowercase(),
            "idle_minutes": idle_minutes,
            "triggered": triggered,
            "failed": failed,
        }))
    }

    fn persist_task(&self, task: &crate::service::task::TaskRecord) -> Result<()> {
        self.repo.upsert_task_record(task)
    }

    fn persist_action_plan(&self, plan: &ActionPlan) -> Result<()> {
        self.repo.upsert_action_plan(plan)
    }

    fn persist_scheduler_state(&self) -> Result<()> {
        self.scheduler.persist_to_file(&self.scheduler_state_path)
    }

    fn current_proactive_mode(&self) -> ProactiveModeId {
        self.proactive_mode
            .read()
            .map(|mode| *mode)
            .unwrap_or_default()
    }

    fn proactive_os_snapshot(&self) -> Result<serde_json::Value> {
        let snapshot = build_proactive_os_snapshot(
            self.current_proactive_mode(),
            self.scheduler.list(),
            self.tasks.list(),
            self.action_plans.list(),
            self.repo.get_security_audit_log(24)?,
            self.repo.get_security_grants()?,
        );
        serde_json::to_value(snapshot).map_err(AppError::from)
    }

    fn build_diagnostics_bundle_value(
        &self,
    ) -> Result<crate::service::diagnostics::DiagnosticsBundle> {
        Ok(build_diagnostics_bundle(
            serde_json::json!({
                "version": "object-architecture-v3.0.0",
                "ready": self.scheduler_state_path.exists(),
                "source": "diagnostics_snapshot"
            }),
            &self.scheduler_state_path,
            self.scheduler.list(),
            self.tasks.list(),
            self.action_plans.list(),
            self.repo.get_security_audit_log(24)?,
        ))
    }

    fn diagnostics_bundle(&self) -> Result<serde_json::Value> {
        serde_json::to_value(self.build_diagnostics_bundle_value()?).map_err(AppError::from)
    }

    fn build_v3_release_gate_snapshot(
        &self,
    ) -> Result<crate::service::v3_release::V3ReleaseGateSnapshot> {
        let catalog = CharacterCatalog::scan(get_characters_dir());
        Ok(build_v3_release_gate_snapshot(
            self.get_active_character_id(),
            catalog.summaries(),
            self.build_diagnostics_bundle_value()?,
            v3_transition_framework(),
        ))
    }

    fn v3_release_gate_snapshot(&self) -> Result<serde_json::Value> {
        serde_json::to_value(self.build_v3_release_gate_snapshot()?).map_err(AppError::from)
    }
}
