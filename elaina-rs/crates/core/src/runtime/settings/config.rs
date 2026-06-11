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

// ── Wardrobe Transaction State ──────────────────────────────────────────

/// A preview session owned by the Settings panel.
/// Created on first preview selection, consumed on commit or cancel.
#[derive(Clone, Debug)]
pub struct PreviewSession {
    pub token: String,
    pub baseline_revision: u64,
    pub preview_skin: String,
    pub started_at: String,
    pub expires_at: String,
}

/// Runtime wardrobe state separate from durable config.
///
/// - `committed_skin`:  stored in setting.yaml, restored on restart.
/// - `effective_skin`:  currently rendered and used for persona.
/// - `preview_session`: optional Settings-owned preview.
/// - `revision`:        monotonic counter incremented on every direct commit.
#[derive(Clone)]
pub struct WardrobeState {
    pub committed_skin: String,
    pub effective_skin: String,
    pub preview_session: Option<PreviewSession>,
    pub revision: u64,
}

impl WardrobeState {
    pub fn new(initial_skin: String) -> Self {
        Self {
            committed_skin: initial_skin.clone(),
            effective_skin: initial_skin,
            preview_session: None,
            revision: 0,
        }
    }
}

impl PreviewSession {
    pub fn new(current_revision: u64, preview_skin: String) -> Self {
        Self {
            token: crate::interface::new_protocol_id("preview"),
            baseline_revision: current_revision,
            preview_skin,
            started_at: chrono::Utc::now().to_rfc3339(),
            expires_at: (chrono::Utc::now() + chrono::Duration::minutes(30)).to_rfc3339(),
        }
    }

    pub fn is_expired(&self) -> bool {
        match chrono::DateTime::parse_from_rfc3339(&self.expires_at) {
            Ok(expires) => chrono::Utc::now() > expires,
            Err(_) => false,
        }
    }
}

// ── Path Validation Helpers ─────────────────────────────────────────────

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

/// Check wardrobe state for an active preview session and emit a conflict
/// event if one exists. Called before a direct commit so the preview owner
/// (Settings window) learns about the external change.
fn emit_wardrobe_conflict_if_preview_active(
    wardrobe_state: &std::sync::RwLock<WardrobeState>,
    event_bus: &crate::interface::bus::EventBus,
    committed_skin: &str,
) {
    if let Ok(state) = wardrobe_state.read() {
        if state.preview_session.is_some() {
            event_bus.emit(AppEvent::Ui(UiEvent::WardrobeConflict {
                path: committed_skin.to_string(),
                revision: state.revision.wrapping_add(1),
            }));
        }
    }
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
        is_preview: false,
    }));

    Ok(serde_json::json!({
        "success": true,
        "skin_path": skin_path,
        "character_id": character_id,
    }))
}

/// Preview a skin change: validate + generate cache + emit preview event.
/// Does NOT persist to setting.yaml — the caller must commit explicitly.
pub(crate) async fn preview_skin(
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

    event_bus.emit(AppEvent::Ui(UiEvent::SkinChanged {
        path: skin_path.clone(),
        is_preview: true,
    }));

    Ok(serde_json::json!({
        "success": true,
        "skin_path": skin_path,
        "character_id": character_id,
        "is_preview": true,
    }))
}

/// Persist effective skin to setting.yaml. Called during commit.
pub(crate) async fn commit_skin_persistence(
    vfs: &VfsMount,
    skin_path: &str,
) -> Result<()> {
    update_skin_in_settings_vfs(vfs, skin_path).await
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
            "wardrobe_state" => {
                let state = self.wardrobe_state.read().unwrap_or_else(|e| e.into_inner());
                Some(Ok(serde_json::json!({
                    "committed_skin": state.committed_skin,
                    "effective_skin": state.effective_skin,
                    "has_preview_session": state.preview_session.is_some(),
                    "revision": state.revision,
                    "preview_skin": state.preview_session.as_ref().map(|s| s.preview_skin.clone()),
                    "preview_token": state.preview_session.as_ref().map(|s| s.token.clone()),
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

                // If there is an active preview session, emit a conflict
                // event before the direct commit overwrites it.
                let committed_before = {
                    self.wardrobe_state
                        .read()
                        .unwrap_or_else(|e| e.into_inner())
                        .committed_skin
                        .clone()
                };
                emit_wardrobe_conflict_if_preview_active(
                    &self.wardrobe_state,
                    &self.event_bus,
                    &committed_before,
                );

                let result = apply_skin_change(
                    &self.vfs_mount,
                    &self.event_bus,
                    &active_character,
                    skin_path,
                )
                .await;

                // Track committed skin in wardrobe state for consistency
                if let Ok(ref value) = result {
                    if let Some(skin) = value["skin_path"].as_str() {
                        if let Ok(mut state) = self.wardrobe_state.write() {
                            state.committed_skin = skin.to_string();
                            state.effective_skin = skin.to_string();
                            state.preview_session = None;
                            state.revision += 1;
                        }
                    }
                }
                Some(result)
            }
            "wardrobe_preview_skin" => {
                let skin_path = match payload_str(command, "skin_path") {
                    Ok(p) => p,
                    Err(e) => return Some(Err(e)),
                };
                let active_character = self.get_active_character_id();
                let create_session = command
                    .payload
                    .get("create_session")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(true);
                let result = preview_skin(
                    &self.vfs_mount,
                    &self.event_bus,
                    &active_character,
                    skin_path,
                )
                .await;

                if let Ok(ref value) = result {
                    if let Some(skin) = value["skin_path"].as_str() {
                        if let Ok(mut state) = self.wardrobe_state.write() {
                            state.effective_skin = skin.to_string();
                            if create_session && state.preview_session.is_none() {
                                state.preview_session = Some(PreviewSession::new(
                                    state.revision,
                                    skin.to_string(),
                                ));
                            } else if let Some(ref mut session) = state.preview_session {
                                session.preview_skin = skin.to_string();
                            }
                        }
                    }
                }
                Some(result)
            }
            "wardrobe_commit_preview" => {
                let force_skin: Option<String> = payload_str(command, "skin_path").ok().map(|s| s.to_string());
                let (skin_to_commit, revision) = {
                    let state = self.wardrobe_state.read().unwrap_or_else(|e| e.into_inner());
                    let skin = force_skin.unwrap_or_else(|| state.effective_skin.clone());
                    (skin, state.revision)
                };
                let active_character = self.get_active_character_id();

                // Authoritative validation + cache before persistence
                let normalized = match normalize_skin_path(&skin_to_commit) {
                    Ok(p) => p,
                    Err(e) => {
                        return Some(Err(e));
                    }
                };
                let asset_path = VfsPath::new(format!("/characters/{active_character}/{normalized}"));
                if !self.vfs_mount.exists(&asset_path).await.unwrap_or(false) {
                    return Some(Err(AppError::NotFound(format!(
                        "Skin asset does not exist: {active_character}/{normalized}"
                    ))));
                }
                let cache_character = active_character.clone();
                let cache_skin = normalized.clone();
                if let Err(e) = tokio::task::spawn_blocking(move || {
                    ensure_psd_cache_for_character(&cache_character, &cache_skin)
                })
                .await
                .map_err(|error| AppError::Other(format!("PSD cache task failed: {error}")))
                {
                    return Some(Err(e));
                }

                // Persist to setting.yaml
                if let Err(e) = commit_skin_persistence(&self.vfs_mount, &normalized).await {
                    return Some(Err(e));
                }

                // Emit authoritative commit event
                self.event_bus.emit(AppEvent::Ui(UiEvent::SkinChanged {
                    path: normalized.clone(),
                    is_preview: false,
                }));

                // Update wardrobe state
                if let Ok(mut state) = self.wardrobe_state.write() {
                    state.committed_skin = normalized.clone();
                    state.effective_skin = normalized.clone();
                    state.preview_session = None;
                    state.revision = revision.wrapping_add(1);
                }

                Some(Ok(serde_json::json!({
                    "success": true,
                    "skin_path": normalized,
                    "character_id": active_character,
                    "is_preview": false,
                })))
            }
            "wardrobe_cancel_preview" => {
                let restored_skin = {
                    let state = self.wardrobe_state.read().unwrap_or_else(|e| e.into_inner());
                    state.committed_skin.clone()
                };

                if let Ok(mut state) = self.wardrobe_state.write() {
                    state.effective_skin = restored_skin.clone();
                    state.preview_session = None;
                }

                // Emit event restoring the committed skin to canvas
                self.event_bus.emit(AppEvent::Ui(UiEvent::SkinChanged {
                    path: restored_skin.clone(),
                    is_preview: false,
                }));

                Some(Ok(serde_json::json!({
                    "success": true,
                    "skin_path": restored_skin,
                    "is_preview": false,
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

#[cfg(test)]
mod tests {
    use super::normalize_skin_path;
    use crate::runtime::settings::config::{PreviewSession, WardrobeState};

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

    // ── Wardrobe State Tests ────────────────────────────────────────────

    #[test]
    fn wardrobe_state_initializes_with_committed_skin() {
        let state = WardrobeState::new("Clothing/书店/书店.psd".into());
        assert_eq!(state.committed_skin, "Clothing/书店/书店.psd");
        assert_eq!(state.effective_skin, "Clothing/书店/书店.psd");
        assert!(state.preview_session.is_none());
        assert_eq!(state.revision, 0);
    }

    #[test]
    fn wardrobe_state_empty_skin_initializes_cleanly() {
        let state = WardrobeState::new(String::new());
        assert!(state.committed_skin.is_empty());
        assert!(state.effective_skin.is_empty());
        assert!(state.preview_session.is_none());
    }

    #[test]
    fn preview_session_has_unique_token_and_expiry() {
        let session = PreviewSession::new(0, "Clothing/咖啡店/咖啡店.psd".into());
        assert!(session.token.starts_with("preview_"));
        assert_eq!(session.baseline_revision, 0);
        assert_eq!(session.preview_skin, "Clothing/咖啡店/咖啡店.psd");
        assert!(!session.is_expired());
    }

    #[test]
    fn preview_session_captures_current_revision() {
        let session = PreviewSession::new(42, "Clothing/泳装/泳装.psd".into());
        assert_eq!(session.baseline_revision, 42);
        assert_eq!(session.preview_skin, "Clothing/泳装/泳装.psd");
    }

    #[test]
    fn wardrobe_state_tracks_preview_and_commit_cycle() {
        let mut state = WardrobeState::new("Clothing/默认/默认.psd".into());
        assert_eq!(state.revision, 0);

        // Simulate begin preview
        state.preview_session = Some(PreviewSession::new(
            state.revision,
            "Clothing/咖啡店/咖啡店.psd".into(),
        ));
        state.effective_skin = "Clothing/咖啡店/咖啡店.psd".into();
        assert!(state.preview_session.is_some());
        assert_eq!(state.effective_skin, "Clothing/咖啡店/咖啡店.psd");
        assert_eq!(state.committed_skin, "Clothing/默认/默认.psd");

        // Simulate commit
        state.committed_skin = state.effective_skin.clone();
        state.preview_session = None;
        state.revision += 1;
        assert!(state.preview_session.is_none());
        assert_eq!(state.committed_skin, "Clothing/咖啡店/咖啡店.psd");
        assert_eq!(state.revision, 1);
    }

    #[test]
    fn wardrobe_state_cancel_restores_committed_skin() {
        let mut state = WardrobeState::new("Clothing/初始/初始.psd".into());

        // Begin preview of a different skin
        state.effective_skin = "Clothing/泳装/泳装.psd".into();
        state.preview_session = Some(PreviewSession::new(state.revision, "Clothing/泳装/泳装.psd".into()));

        // Cancel: restore effective to committed
        state.effective_skin = state.committed_skin.clone();
        state.preview_session = None;

        assert_eq!(state.effective_skin, "Clothing/初始/初始.psd");
        assert_eq!(state.committed_skin, "Clothing/初始/初始.psd");
        assert!(state.preview_session.is_none());
    }

    #[test]
    fn wardrobe_state_multiple_previews_in_session() {
        let mut state = WardrobeState::new("Clothing/A/A.psd".into());

        // Begin preview -> skin B
        state.effective_skin = "Clothing/B/B.psd".into();
        state.preview_session = Some(PreviewSession::new(state.revision, "Clothing/B/B.psd".into()));

        // Preview skin C within same session
        if let Some(ref mut session) = state.preview_session {
            session.preview_skin = "Clothing/C/C.psd".into();
        }
        state.effective_skin = "Clothing/C/C.psd".into();

        assert_eq!(state.effective_skin, "Clothing/C/C.psd");
        assert_eq!(
            state.preview_session.as_ref().unwrap().preview_skin,
            "Clothing/C/C.psd"
        );

        // Commit
        state.committed_skin = state.effective_skin.clone();
        state.preview_session = None;
        state.revision += 1;

        assert_eq!(state.committed_skin, "Clothing/C/C.psd");
    }
}
