use crate::domain::life::internal_monologue::MonologueKind;
use crate::domain::memory::profile::build_memory_profile;
use crate::interface::character::CharacterObject;
use crate::interface::command::AppCommand;
use crate::loader::character::CharacterCatalog;
use crate::loader::config::load_runtime_config;
use crate::loader::paths::{get_characters_dir, get_config_dir, get_project_root, list_available_skins};
use crate::service::agent::world_artifacts::build_world_artifact_context;
use crate::service::release_gate::v3_transition_framework;
use crate::{AppError, Result};

use super::super::helpers::payload_str;

impl super::super::AppRuntime {
    pub(super) fn handle_settings_read_body(&self, command: &AppCommand) -> Result<serde_json::Value> {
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
}
