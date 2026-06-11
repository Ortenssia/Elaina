use crate::infra::loader::config::{
    load_runtime_config, save_runtime_config_vfs, update_skin_in_settings_vfs, RuntimeConfig,
};
use crate::infra::loader::paths::{get_config_dir, get_project_root, list_available_skins};
use crate::infra::vfs::{VfsMount, VfsNode, VfsPath};
use crate::interface::command::AppCommand;
use crate::interface::event_types::{AppEvent, UiEvent};
use crate::renderer::resource::ensure_psd_cache_for_character;
use crate::service::agent::web_search::clear_browser_page_cache;
use crate::{AppError, Result};

use super::super::helpers::*;

pub(crate) fn normalize_skin_path(skin_path: &str) -> Result<String> {
    let normalized = skin_path.trim().replace('\\', "/");
    if normalized.is_empty() || normalized.starts_with('/') {
        return Err(AppError::Parse("Skin path must be relative".into()));
    }

    let segments: Vec<&str> = normalized.split('/').collect();
    if segments.iter().any(|segment| {
        segment.is_empty() || *segment == "." || *segment == ".." || segment.contains(':')
    }) {
        return Err(AppError::Parse(
            "Skin path contains invalid components".into(),
        ));
    }
    if segments.first() != Some(&"Clothing") || !normalized.to_ascii_lowercase().ends_with(".psd") {
        return Err(AppError::Parse(
            "Skin path must identify a PSD under Clothing/".into(),
        ));
    }
    Ok(segments.join("/"))
}

fn validate_character_id(character_id: &str) -> Result<&str> {
    let trimmed = character_id.trim();
    if trimmed.is_empty()
        || trimmed == "."
        || trimmed == ".."
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.contains(':')
    {
        return Err(AppError::Parse("Invalid active character id".into()));
    }
    Ok(trimmed)
}

pub(crate) async fn apply_skin_change(
    vfs: &VfsMount,
    event_bus: &crate::interface::bus::EventBus,
    character_id: &str,
    skin_path: &str,
) -> Result<serde_json::Value> {
    let character_id = validate_character_id(character_id)?.to_string();
    let skin_path = normalize_skin_path(skin_path)?;
    let asset_path = VfsPath::new(format!("/characters/{character_id}/{skin_path}"));
    if !vfs.exists(&asset_path).await.unwrap_or(false) {
        return Err(AppError::NotFound(format!(
            "Skin asset does not exist: {character_id}/{skin_path}"
        )));
    }

    let cache_character = character_id.clone();
    let cache_skin = skin_path.clone();
    tokio::task::spawn_blocking(move || {
        ensure_psd_cache_for_character(&cache_character, &cache_skin)
    })
    .await
    .map_err(|error| AppError::Other(format!("PSD cache task failed: {error}")))??;

    update_skin_in_settings_vfs(vfs, &skin_path).await?;
    event_bus.emit(AppEvent::Ui(UiEvent::SkinChanged {
        path: skin_path.clone(),
    }));

    Ok(serde_json::json!({
        "success": true,
        "skin_path": skin_path,
        "character_id": character_id,
    }))
}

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
                let active_character = self.get_active_character_id();
                Some(
                    apply_skin_change(
                        &self.vfs_mount,
                        &self.event_bus,
                        &active_character,
                        skin_path,
                    )
                    .await,
                )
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

#[cfg(test)]
mod tests {
    use super::normalize_skin_path;

    #[test]
    fn normalize_skin_path_uses_portable_separators() {
        assert_eq!(
            normalize_skin_path(r"Clothing\书店\书店.psd").expect("normalize"),
            "Clothing/书店/书店.psd"
        );
    }

    #[test]
    fn normalize_skin_path_rejects_escape_and_non_psd_paths() {
        assert!(normalize_skin_path("../Config/setting.yaml").is_err());
        assert!(normalize_skin_path("Clothing/demo/model.png").is_err());
        assert!(normalize_skin_path("C:/Characters/Elaina/demo.psd").is_err());
    }
}
