pub(crate) use crate::infra::loader::character::normalize_skin_path;
use crate::infra::loader::config::{
    load_runtime_config, runtime_config_write_lock, save_runtime_config_vfs,
    update_skin_in_settings_vfs, RuntimeConfig,
};
use crate::infra::loader::paths::{
    get_config_dir, get_project_root, list_available_skins_for_character,
};
use crate::infra::vfs::{VfsMount, VfsNode, VfsPath};
use crate::interface::command::AppCommand;
use crate::interface::event_types::{AppEvent, UiEvent};
use crate::renderer::avatar_import::import_avatar_package_for_character;
use crate::renderer::resource::{
    ensure_psd_cache_for_character, regenerate_psd_cache_for_character,
};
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
    pub previous_committed_skin: Option<String>,
}

impl WardrobeState {
    pub fn new(initial_skin: String) -> Self {
        Self {
            committed_skin: initial_skin.clone(),
            effective_skin: initial_skin,
            preview_session: None,
            revision: 0,
            previous_committed_skin: None,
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

fn avatar_manifest_vfs_path(character_id: &str, canonical_avatar_path: &str) -> Option<VfsPath> {
    let id = canonical_avatar_path
        .strip_prefix("Avatars/")
        .map(|s| s.trim_end_matches("/manifest.json"))?;
    if id.is_empty() || id.contains('/') {
        return None;
    }
    Some(VfsPath::new(format!(
        "/characters/{character_id}/Avatars/{id}/manifest.json"
    )))
}

async fn validate_skin_asset(
    vfs: &VfsMount,
    character_id: &str,
    skin_path: &str,
) -> Result<(String, String)> {
    let character_id = validate_character_id(character_id)?.to_string();
    let normalized = normalize_skin_path(skin_path)?;

    // Resolve legacy Clothing/*.psd aliases to canonical Avatars/<id> when present on disk.
    let canonical = if normalized.starts_with("Avatars/") {
        normalized
    } else {
        let char_dir = crate::infra::loader::paths::get_characters_dir().join(&character_id);
        match crate::infra::loader::character::resolve_avatar_dir_in(&char_dir, &normalized) {
            Ok((avatar_id, _)) => format!("Avatars/{avatar_id}"),
            Err(_) => {
                return Err(AppError::NotFound(format!(
                    "Avatar asset does not exist: {character_id}/{normalized}"
                )));
            }
        }
    };

    let manifest_exists = match avatar_manifest_vfs_path(&character_id, &canonical) {
        Some(manifest_path) => vfs.exists(&manifest_path).await.unwrap_or(false),
        None => false,
    };
    if !manifest_exists {
        return Err(AppError::NotFound(format!(
            "Avatar asset does not exist: {character_id}/{canonical}"
        )));
    }

    Ok((character_id, canonical))
}

async fn prepare_skin_change(
    vfs: &VfsMount,
    character_id: &str,
    skin_path: &str,
) -> Result<(String, String)> {
    let (character_id, skin_path) = validate_skin_asset(vfs, character_id, skin_path).await?;
    let cache_character = character_id.clone();
    let cache_skin = skin_path.clone();
    tokio::task::spawn_blocking(move || {
        ensure_psd_cache_for_character(&cache_character, &cache_skin)
    })
    .await
    .map_err(|error| AppError::Other(format!("PSD cache task failed: {error}")))??;

    Ok((character_id, skin_path))
}

fn validate_preview_session(
    state: &WardrobeState,
    preview_token: &str,
    baseline_revision: u64,
) -> Result<()> {
    let session = state
        .preview_session
        .as_ref()
        .ok_or_else(|| AppError::Other("No active wardrobe preview session".into()))?;
    if session.is_expired() {
        return Err(AppError::Other("Wardrobe preview session expired".into()));
    }
    if session.token != preview_token {
        return Err(AppError::Other(
            "Wardrobe preview token does not match".into(),
        ));
    }
    if session.baseline_revision != baseline_revision || state.revision != baseline_revision {
        return Err(AppError::Other(
            "Wardrobe preview revision is no longer current".into(),
        ));
    }
    Ok(())
}

fn expire_preview_if_needed(state: &mut WardrobeState) -> Option<String> {
    if state
        .preview_session
        .as_ref()
        .map(PreviewSession::is_expired)
        .unwrap_or(false)
    {
        state.effective_skin = state.committed_skin.clone();
        state.preview_session = None;
        return Some(state.committed_skin.clone());
    }
    None
}

fn schedule_preview_expiry(
    wardrobe_state: std::sync::Arc<std::sync::RwLock<WardrobeState>>,
    wardrobe_operation: std::sync::Arc<tokio::sync::Mutex<()>>,
    event_bus: &crate::interface::bus::EventBus,
    preview_token: String,
    expires_at: String,
) {
    let Ok(expires_at) = chrono::DateTime::parse_from_rfc3339(&expires_at) else {
        return;
    };
    let delay = (expires_at.with_timezone(&chrono::Utc) - chrono::Utc::now())
        .to_std()
        .unwrap_or_default();
    let event_bus = event_bus.clone();
    tokio::spawn(async move {
        tokio::time::sleep(delay).await;
        let _operation = wardrobe_operation.lock().await;
        let restored = {
            let mut state = wardrobe_state.write().unwrap_or_else(|e| e.into_inner());
            if state
                .preview_session
                .as_ref()
                .map(|session| session.token == preview_token && session.is_expired())
                .unwrap_or(false)
            {
                expire_preview_if_needed(&mut state)
            } else {
                None
            }
        };
        if let Some(path) = restored {
            event_bus.emit(AppEvent::Ui(UiEvent::SkinChanged {
                path,
                is_preview: false,
            }));
        }
    });
}

/// Persist effective skin to setting.yaml. Called during commit.
pub(crate) async fn commit_skin_persistence(vfs: &VfsMount, skin_path: &str) -> Result<()> {
    update_skin_in_settings_vfs(vfs, skin_path).await
}

impl super::super::AppRuntime {
    pub(crate) async fn commit_skin_direct(&self, skin_path: &str) -> Result<serde_json::Value> {
        let _operation = self.wardrobe_operation.lock().await;
        let active_character = self.get_active_character_id();
        let (character_id, normalized) =
            prepare_skin_change(&self.vfs_mount, &active_character, skin_path).await?;
        {
            let _config_write = runtime_config_write_lock().lock().await;
            commit_skin_persistence(&self.vfs_mount, &normalized).await?;
            let mut live_config = self.current_runtime_config();
            live_config.companion.skin = normalized.clone();
            self.publish_runtime_config(live_config);
        }

        let (revision, invalidated_preview) = {
            let mut state = self
                .wardrobe_state
                .write()
                .unwrap_or_else(|e| e.into_inner());
            let invalidated_preview = state.preview_session.is_some();
            if state.committed_skin != normalized {
                state.previous_committed_skin = Some(state.committed_skin.clone());
            }
            state.committed_skin = normalized.clone();
            state.effective_skin = normalized.clone();
            state.preview_session = None;
            state.revision = state.revision.wrapping_add(1);
            (state.revision, invalidated_preview)
        };

        self.event_bus.emit(AppEvent::Ui(UiEvent::SkinChanged {
            path: normalized.clone(),
            is_preview: false,
        }));
        if invalidated_preview {
            self.event_bus.emit(AppEvent::Ui(UiEvent::WardrobeConflict {
                path: normalized.clone(),
                revision,
            }));
        }

        Ok(serde_json::json!({
            "success": true,
            "skin_path": normalized,
            "character_id": character_id,
            "revision": revision,
        }))
    }

    pub(super) fn dispatch_config_read(
        &self,
        scope: &str,
        _command: &AppCommand,
    ) -> Option<Result<serde_json::Value>> {
        match scope {
            "tts_models" => Some(Ok(serde_json::json!([]))),
            "runtime_config" => Some(
                serde_json::to_value(self.current_runtime_config()).map_err(AppError::from),
            ),
            "skins" => {
                let config = self.current_runtime_config();
                let active_character = self.get_active_character_id();
                let skins: Vec<_> = list_available_skins_for_character(&active_character)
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
                let state = self
                    .wardrobe_state
                    .read()
                    .unwrap_or_else(|e| e.into_inner());
                Some(Ok(serde_json::json!({
                    "committed_skin": state.committed_skin,
                    "effective_skin": state.effective_skin,
                    "has_preview_session": state.preview_session.is_some(),
                    "revision": state.revision,
                    "preview_skin": state.preview_session.as_ref().map(|s| s.preview_skin.clone()),
                    "preview_token": state.preview_session.as_ref().map(|s| s.token.clone()),
                    "baseline_revision": state.preview_session.as_ref().map(|s| s.baseline_revision),
                })))
            }
            "outfit_profile" => {
                let skin_path = match _command.payload.get("skin_path").and_then(|v| v.as_str()) {
                    Some(path) => path,
                    None => {
                        return Some(Err(crate::AppError::Parse(
                            "Missing 'skin_path' in outfit_profile read payload".into(),
                        )))
                    }
                };
                let active_character = self.get_active_character_id();
                match crate::infra::loader::outfit_profile::load_outfit_profile_for_character(
                    &active_character,
                    skin_path,
                ) {
                    Ok(profile) => Some(Ok(serde_json::to_value(profile).unwrap_or_default())),
                    Err(error) => Some(Err(error)),
                }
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
            "upsert_provider_config" => Some(self.upsert_provider_config(command).await),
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
                let config = {
                    let _config_write = runtime_config_write_lock().lock().await;
                    let current = match load_runtime_config(&get_config_dir()) {
                        Ok(config) => config,
                        Err(error) => return Some(Err(error)),
                    };
                    let config = merge_main_settings_for_write(config, &current);
                    if let Err(error) = config.validate_budgets() {
                        return Some(Err(error));
                    }
                    if let Err(error) = save_runtime_config_vfs(&self.vfs_mount, &config).await {
                        return Some(Err(error));
                    }
                    self.publish_runtime_config(config.clone());
                    config
                };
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
                Some(self.commit_skin_direct(skin_path).await)
            }
            "wardrobe_preview_skin" => {
                let _operation = self.wardrobe_operation.lock().await;
                let skin_path = match payload_str(command, "skin_path") {
                    Ok(p) => p,
                    Err(e) => return Some(Err(e)),
                };
                let active_character = self.get_active_character_id();
                let preview_token = command
                    .payload
                    .get("preview_token")
                    .and_then(|v| v.as_str());
                let baseline_revision = command
                    .payload
                    .get("baseline_revision")
                    .and_then(|v| v.as_u64());
                let (character_id, normalized) = match prepare_skin_change(
                    &self.vfs_mount,
                    &active_character,
                    skin_path,
                )
                .await
                {
                    Ok(value) => value,
                    Err(error) => return Some(Err(error)),
                };

                let (token, baseline, expires_at, created_session) = {
                    let mut state = self
                        .wardrobe_state
                        .write()
                        .unwrap_or_else(|e| e.into_inner());
                    if let Some(restored) = expire_preview_if_needed(&mut state) {
                        self.event_bus.emit(AppEvent::Ui(UiEvent::SkinChanged {
                            path: restored,
                            is_preview: false,
                        }));
                    }

                    if state.preview_session.is_some() {
                        let Some(token) = preview_token else {
                            return Some(Err(AppError::Other(
                                "An active wardrobe preview requires its preview token".into(),
                            )));
                        };
                        let Some(baseline) = baseline_revision else {
                            return Some(Err(AppError::Other(
                                "An active wardrobe preview requires its baseline revision".into(),
                            )));
                        };
                        if let Err(error) = validate_preview_session(&state, token, baseline) {
                            return Some(Err(error));
                        }
                    } else if preview_token.is_some() || baseline_revision.is_some() {
                        return Some(Err(AppError::Other(
                            "Wardrobe preview session is no longer active".into(),
                        )));
                    }

                    let created_session = state.preview_session.is_none();
                    if created_session {
                        state.preview_session =
                            Some(PreviewSession::new(state.revision, normalized.clone()));
                    } else if let Some(session) = state.preview_session.as_mut() {
                        session.preview_skin = normalized.clone();
                    }
                    state.effective_skin = normalized.clone();
                    let session = state.preview_session.as_ref().expect("preview session");
                    (
                        session.token.clone(),
                        session.baseline_revision,
                        session.expires_at.clone(),
                        created_session,
                    )
                };

                if created_session {
                    schedule_preview_expiry(
                        self.wardrobe_state.clone(),
                        self.wardrobe_operation.clone(),
                        &self.event_bus,
                        token.clone(),
                        expires_at,
                    );
                }
                self.event_bus.emit(AppEvent::Ui(UiEvent::SkinChanged {
                    path: normalized.clone(),
                    is_preview: true,
                }));
                Some(Ok(serde_json::json!({
                    "success": true,
                    "skin_path": normalized,
                    "character_id": character_id,
                    "is_preview": true,
                    "preview_token": token,
                    "baseline_revision": baseline,
                })))
            }
            "wardrobe_refresh_cache" => {
                let _operation = self.wardrobe_operation.lock().await;
                let skin_path = match payload_str(command, "skin_path") {
                    Ok(path) => path,
                    Err(error) => return Some(Err(error)),
                };
                let active_character = self.get_active_character_id();
                let (character_id, normalized) = match validate_skin_asset(
                    &self.vfs_mount,
                    &active_character,
                    skin_path,
                )
                .await
                {
                    Ok(value) => value,
                    Err(error) => return Some(Err(error)),
                };
                let cache_character = character_id.clone();
                let cache_skin = normalized.clone();
                if let Err(error) = tokio::task::spawn_blocking(move || {
                    regenerate_psd_cache_for_character(&cache_character, &cache_skin)
                })
                .await
                .map_err(|error| AppError::Other(format!("PSD cache refresh task failed: {error}")))
                .and_then(|result| result)
                {
                    return Some(Err(error));
                }

                self.event_bus
                    .emit(AppEvent::Ui(UiEvent::SkinCacheRefreshed {
                        path: normalized.clone(),
                    }));

                Some(Ok(serde_json::json!({
                    "success": true,
                    "skin_path": normalized,
                    "character_id": character_id,
                })))
            }
            "wardrobe_import_package" => {
                let _operation = self.wardrobe_operation.lock().await;
                let archive_b64 = match payload_str(command, "archive_base64") {
                    Ok(value) => value,
                    Err(error) => return Some(Err(error)),
                };
                let overwrite = command
                    .payload
                    .get("overwrite")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(true);
                let archive_bytes = match base64::Engine::decode(
                    &base64::engine::general_purpose::STANDARD,
                    archive_b64.trim(),
                ) {
                    Ok(bytes) => bytes,
                    Err(error) => {
                        return Some(Err(AppError::Parse(format!(
                            "Invalid base64 avatar package payload: {error}"
                        ))));
                    }
                };
                let active_character = self.get_active_character_id();
                let import_char = active_character.clone();
                let report = match tokio::task::spawn_blocking(move || {
                    import_avatar_package_for_character(&import_char, &archive_bytes, overwrite)
                })
                .await
                .map_err(|error| AppError::Other(format!("Avatar import task failed: {error}")))
                .and_then(|result| result)
                {
                    Ok(report) => report,
                    Err(error) => return Some(Err(error)),
                };

                if report.overwritten {
                    let is_active = self
                        .wardrobe_state
                        .read()
                        .map(|s| s.effective_skin == report.skin_path)
                        .unwrap_or(false);
                    if is_active {
                        self.event_bus
                            .emit(AppEvent::Ui(UiEvent::SkinCacheRefreshed {
                                path: report.skin_path.clone(),
                            }));
                    }
                }

                Some(Ok(serde_json::json!({
                    "success": true,
                    "character_id": active_character,
                    "avatar_id": report.avatar_id,
                    "display_name": report.display_name,
                    "skin_path": report.skin_path,
                    "layer_count": report.layer_count,
                    "variant_count": report.variant_count,
                    "overwritten": report.overwritten,
                })))
            }
            "wardrobe_commit_preview" => {
                let _operation = self.wardrobe_operation.lock().await;
                let preview_token = match payload_str(command, "preview_token") {
                    Ok(value) => value,
                    Err(error) => return Some(Err(error)),
                };
                let baseline_revision = match command
                    .payload
                    .get("baseline_revision")
                    .and_then(|value| value.as_u64())
                {
                    Some(value) => value,
                    None => {
                        return Some(Err(AppError::Parse(
                            "missing baseline_revision in wardrobe_commit_preview".into(),
                        )))
                    }
                };
                let skin_to_commit = {
                    let mut state = self
                        .wardrobe_state
                        .write()
                        .unwrap_or_else(|e| e.into_inner());
                    if let Some(restored) = expire_preview_if_needed(&mut state) {
                        self.event_bus.emit(AppEvent::Ui(UiEvent::SkinChanged {
                            path: restored,
                            is_preview: false,
                        }));
                        return Some(Err(AppError::Other(
                            "Wardrobe preview session expired".into(),
                        )));
                    }
                    if let Err(error) =
                        validate_preview_session(&state, preview_token, baseline_revision)
                    {
                        return Some(Err(error));
                    }
                    state
                        .preview_session
                        .as_ref()
                        .expect("validated preview session")
                        .preview_skin
                        .clone()
                };
                let active_character = self.get_active_character_id();
                let (character_id, normalized) =
                    match prepare_skin_change(&self.vfs_mount, &active_character, &skin_to_commit)
                        .await
                    {
                        Ok(value) => value,
                        Err(error) => return Some(Err(error)),
                    };
                {
                    let _config_write = runtime_config_write_lock().lock().await;
                    if let Err(e) = commit_skin_persistence(&self.vfs_mount, &normalized).await {
                        return Some(Err(e));
                    }
                    let mut live_config = self.current_runtime_config();
                    live_config.companion.skin = normalized.clone();
                    self.publish_runtime_config(live_config);
                }

                let revision = {
                    let mut state = self
                        .wardrobe_state
                        .write()
                        .unwrap_or_else(|e| e.into_inner());
                    if let Err(error) =
                        validate_preview_session(&state, preview_token, baseline_revision)
                    {
                        return Some(Err(error));
                    }
                    if state.committed_skin != normalized {
                        state.previous_committed_skin = Some(state.committed_skin.clone());
                    }
                    state.committed_skin = normalized.clone();
                    state.effective_skin = normalized.clone();
                    state.preview_session = None;
                    state.revision = state.revision.wrapping_add(1);
                    state.revision
                };
                self.event_bus.emit(AppEvent::Ui(UiEvent::SkinChanged {
                    path: normalized.clone(),
                    is_preview: false,
                }));

                Some(Ok(serde_json::json!({
                    "success": true,
                    "skin_path": normalized,
                    "character_id": character_id,
                    "is_preview": false,
                    "revision": revision,
                })))
            }
            "wardrobe_cancel_preview" => {
                let _operation = self.wardrobe_operation.lock().await;
                let preview_token = match payload_str(command, "preview_token") {
                    Ok(value) => value,
                    Err(error) => return Some(Err(error)),
                };
                let baseline_revision = match command
                    .payload
                    .get("baseline_revision")
                    .and_then(|value| value.as_u64())
                {
                    Some(value) => value,
                    None => {
                        return Some(Err(AppError::Parse(
                            "missing baseline_revision in wardrobe_cancel_preview".into(),
                        )))
                    }
                };
                let restored_skin = {
                    let mut state = self
                        .wardrobe_state
                        .write()
                        .unwrap_or_else(|e| e.into_inner());
                    if let Some(restored) = expire_preview_if_needed(&mut state) {
                        self.event_bus.emit(AppEvent::Ui(UiEvent::SkinChanged {
                            path: restored,
                            is_preview: false,
                        }));
                        return Some(Err(AppError::Other(
                            "Wardrobe preview session expired".into(),
                        )));
                    }
                    if let Err(error) =
                        validate_preview_session(&state, preview_token, baseline_revision)
                    {
                        return Some(Err(error));
                    }
                    let restored = state.committed_skin.clone();
                    state.effective_skin = restored.clone();
                    state.preview_session = None;
                    restored
                };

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
                let (path, removed_files) = match clear_browser_page_cache() {
                    Ok(result) => result,
                    Err(error) => return Some(Err(AppError::from(error))),
                };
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
                    if let Err(error) = std::fs::create_dir_all(parent) {
                        return Some(Err(AppError::from(error)));
                    }
                }
                let wizard_data = command
                    .payload
                    .get("wizard_data")
                    .cloned()
                    .unwrap_or_else(|| serde_json::json!({}));
                let state = serde_json::json!({ "completed": true, "completed_at": chrono::Utc::now().to_rfc3339(), "wizard_data": wizard_data });
                let serialized = match serde_json::to_string_pretty(&state) {
                    Ok(value) => value,
                    Err(error) => return Some(Err(AppError::from(error))),
                };
                if let Err(error) = std::fs::write(&state_path, serialized) {
                    return Some(Err(AppError::from(error)));
                }
                Some(Ok(
                    serde_json::json!({ "success": true, "state_path": state_path }),
                ))
            }
            "save_outfit_profile" => {
                let skin_path = match payload_str(command, "skin_path") {
                    Ok(value) => value,
                    Err(error) => return Some(Err(error)),
                };
                let profile_value = match command.payload.get("profile") {
                    Some(value) => value,
                    None => {
                        return Some(Err(AppError::Parse(
                            "Missing 'profile' in save_outfit_profile payload".into(),
                        )))
                    }
                };
                let profile: crate::infra::loader::outfit_profile::OutfitProfile =
                    match serde_json::from_value(profile_value.clone()) {
                        Ok(value) => value,
                        Err(error) => {
                            return Some(Err(AppError::Parse(format!(
                                "Invalid outfit profile: {error}"
                            ))))
                        }
                    };
                let active_character = self.get_active_character_id();
                match crate::infra::loader::outfit_profile::save_outfit_profile_for_character(
                    &active_character,
                    skin_path,
                    &profile,
                ) {
                    Ok(()) => Some(Ok(serde_json::json!({ "success": true }))),
                    Err(error) => Some(Err(error)),
                }
            }
            _ => None,
        }
    }
}

fn normalize_runtime_config_for_write(mut config: RuntimeConfig) -> RuntimeConfig {
    config.resolve();
    config
}

fn merge_main_settings_for_write(
    mut requested: RuntimeConfig,
    current: &RuntimeConfig,
) -> RuntimeConfig {
    // Preserve the dedicated proactive visual-roast toggle so general settings saves
    // cannot overwrite it with a stale frontend snapshot.
    requested.companion.proactive_visual_roast_granted =
        current.companion.proactive_visual_roast_granted;
    normalize_runtime_config_for_write(requested)
}

#[cfg(test)]
mod tests {
    use super::{expire_preview_if_needed, normalize_skin_path, validate_preview_session};
    use crate::runtime::settings::config::{PreviewSession, WardrobeState};

    // ── Wardrobe State Tests ────────────────────────────────────────────

    #[test]
    fn preview_session_validation_rejects_wrong_owner_and_revision() {
        let mut state = WardrobeState::new("Clothing/A/A.psd".into());
        let session = PreviewSession::new(state.revision, "Clothing/B/B.psd".into());
        let token = session.token.clone();
        state.preview_session = Some(session);

        assert!(validate_preview_session(&state, &token, 0).is_ok());
        assert!(validate_preview_session(&state, "preview_wrong", 0).is_err());
        assert!(validate_preview_session(&state, &token, 1).is_err());
        state.revision = 1;
        assert!(validate_preview_session(&state, &token, 0).is_err());
    }

    #[test]
    fn expired_preview_restores_committed_skin() {
        let mut state = WardrobeState::new("Clothing/A/A.psd".into());
        let mut session = PreviewSession::new(state.revision, "Clothing/B/B.psd".into());
        session.expires_at = (chrono::Utc::now() - chrono::Duration::seconds(1)).to_rfc3339();
        state.effective_skin = session.preview_skin.clone();
        state.preview_session = Some(session);

        assert_eq!(
            expire_preview_if_needed(&mut state).as_deref(),
            Some("Clothing/A/A.psd")
        );
        assert_eq!(state.effective_skin, state.committed_skin);
        assert!(state.preview_session.is_none());
    }

    #[tokio::test]
    async fn validate_skin_asset_accepts_v4_avatar_manifest() {
        use super::{avatar_manifest_vfs_path, validate_skin_asset};
        use crate::infra::vfs::{LocalFsBackend, VfsMount};

        let root = std::env::temp_dir().join(format!(
            "elaina_skin_validate_v4_{}_{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&root);
        let avatar_dir = root.join("Elaina").join("Avatars").join("classic");
        std::fs::create_dir_all(&avatar_dir).unwrap();
        std::fs::write(avatar_dir.join("manifest.json"), "{}").unwrap();

        let vfs = VfsMount::new();
        vfs.mount("/characters", std::sync::Arc::new(LocalFsBackend::new(&root)));

        assert_eq!(
            avatar_manifest_vfs_path("Elaina", "Avatars/classic").map(|p| p.as_str().to_string()),
            Some("/characters/Elaina/Avatars/classic/manifest.json".to_string())
        );

        let validated = validate_skin_asset(&vfs, "Elaina", "Avatars/classic")
            .await
            .expect("v4 avatar should pass validate_skin_asset");
        assert_eq!(validated, ("Elaina".to_string(), "Avatars/classic".to_string()));

        assert!(
            validate_skin_asset(&vfs, "Elaina", "Avatars/nonexistent")
                .await
                .is_err()
        );

        let _ = std::fs::remove_dir_all(&root);
    }
}
