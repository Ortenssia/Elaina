use crate::infra::loader::config::{
    load_runtime_config, save_runtime_config_vfs, update_skin_in_settings_vfs, RuntimeConfig,
};
use crate::infra::loader::paths::{get_config_dir, get_project_root, list_available_skins};
use crate::interface::command::AppCommand;
use crate::renderer::resource::ensure_psd_cache;
use crate::service::agent::web_search::clear_browser_page_cache;
use crate::{AppError, Result};

use super::super::helpers::*;

impl super::super::AppRuntime {
    pub(super) fn dispatch_config_read(
        &self,
        scope: &str,
        _command: &AppCommand,
    ) -> Option<Result<serde_json::Value>> {
        match scope {
            "tts_models" => {
                let models = self.scan_local_tts_models();
                Some(Ok(serde_json::to_value(models).ok()?))
            }
            "runtime_config" => Some(
                serde_json::to_value(load_runtime_config(&get_config_dir()).ok()?)
                    .map_err(AppError::from),
            ),
            "skins" => {
                let config =
                    load_runtime_config(&get_config_dir()).unwrap_or_else(|_| self.config.clone());
                let skins: Vec<_> = list_available_skins()
                    .into_iter()
                    .map(|(name, path)| serde_json::json!({ "name": name, "path": path }))
                    .collect();
                Some(Ok(serde_json::json!({
                    "success": true,
                    "skins": skins,
                    "current_skin": config.companion.skin,
                })))
            }
            _ => None,
        }
    }

    pub(super) async fn dispatch_config_write(
        &self,
        action: &str,
        command: &AppCommand,
    ) -> Option<Result<serde_json::Value>> {
        match action {
            "save_runtime_config" => {
                let config_value = match command.payload.get("config").cloned() {
                    Some(v) => v,
                    None => {
                        return Some(Err(AppError::Parse(
                            "missing config in save_runtime_config".into(),
                        )))
                    }
                };
                let config: RuntimeConfig = match serde_json::from_value(config_value) {
                    Ok(c) => c,
                    Err(e) => return Some(Err(AppError::Parse(format!("invalid config: {}", e)))),
                };
                if let Err(e) = save_runtime_config_vfs(&self.vfs_mount, &config).await {
                    return Some(Err(e));
                }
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
                if let Err(e) = self.persist_scheduler_state() {
                    return Some(Err(e));
                }
                Some(Ok(serde_json::json!({
                    "success": true,
                    "proactive_companion": config.companion.proactive_companion,
                    "idle_greeting_enabled": config.companion.proactive_companion,
                })))
            }
            "set_skin" => {
                let skin_path = match payload_str(command, "skin_path") {
                    Ok(p) => p,
                    Err(e) => return Some(Err(e)),
                };
                // Validate skin asset before mutating any state
                if let Err(e) = ensure_psd_cache(skin_path) {
                    return Some(Err(e));
                }
                // Persist the skin through the backend configuration owner
                if let Err(e) = update_skin_in_settings_vfs(&self.vfs_mount, skin_path).await {
                    return Some(Err(e));
                }
                let active_character = self.get_active_character_id();
                // Emit authoritative skin-changed event after persistence succeeds
                self.event_bus
                    .emit(crate::interface::event_types::AppEvent::Ui(
                        crate::interface::event_types::UiEvent::SkinChanged {
                            path: skin_path.to_string(),
                        },
                    ));
                // Return canonical result with enough data for consumers
                Some(Ok(serde_json::json!({
                    "success": true,
                    "skin_path": skin_path,
                    "character_id": active_character,
                })))
            }
            "clear_browser_page_cache" => {
                let (path, removed_files) = clear_browser_page_cache().ok()?;
                Some(Ok(serde_json::json!({
                    "success": true,
                    "cache_path": path.display().to_string(),
                    "removed_files": removed_files,
                })))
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
                let state = serde_json::json!({ "completed": true, "completed_at": chrono::Utc::now().to_rfc3339(), "wizard_data": wizard_data });
                std::fs::write(
                    &state_path,
                    serde_json::to_string_pretty(&state).unwrap_or_default(),
                )
                .ok()?;
                Some(Ok(
                    serde_json::json!({ "success": true, "state_path": state_path }),
                ))
            }
            _ => None,
        }
    }
}
