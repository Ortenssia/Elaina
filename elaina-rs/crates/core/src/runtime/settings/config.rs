pub(crate) use crate::infra::loader::character::normalize_skin_path;
use crate::infra::loader::config::{
    load_runtime_config, save_runtime_config_vfs, update_skin_in_settings_vfs, RuntimeConfig,
};
use crate::infra::loader::paths::{get_config_dir, get_project_root, list_available_skins};
use crate::infra::vfs::{VfsMount, VfsNode, VfsPath};
use crate::interface::command::AppCommand;
use crate::interface::event_types::{AppEvent, UiEvent};
use crate::interface::{
    CompanionPresentationLayout, PRESENTATION_LAYOUT_SCHEMA_ID, PRESENTATION_LAYOUT_SCHEMA_VERSION,
};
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

async fn validate_skin_asset(
    vfs: &VfsMount,
    character_id: &str,
    skin_path: &str,
) -> Result<(String, String)> {
    let character_id = validate_character_id(character_id)?.to_string();
    let skin_path = normalize_skin_path(skin_path)?;
    let asset_path = VfsPath::new(format!("/characters/{character_id}/{skin_path}"));
    if !vfs.exists(&asset_path).await.unwrap_or(false) {
        return Err(AppError::NotFound(format!(
            "Skin asset does not exist: {character_id}/{skin_path}"
        )));
    }

    Ok((character_id, skin_path))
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

fn presentation_layout_payload(layout: &CompanionPresentationLayout) -> serde_json::Value {
    serde_json::json!({
        "schema_id": PRESENTATION_LAYOUT_SCHEMA_ID,
        "schema_version": PRESENTATION_LAYOUT_SCHEMA_VERSION,
        "layout": layout,
    })
}

fn canonicalize_layout_commit(
    current: &CompanionPresentationLayout,
    base_revision: u64,
    mut proposed: CompanionPresentationLayout,
) -> Result<CompanionPresentationLayout> {
    if current.revision != base_revision {
        return Err(AppError::Conflict {
            code: "renderer.presentation_layout_revision_conflict".into(),
            message: format!(
                "Presentation layout revision {base_revision} is stale; current revision is {}",
                current.revision
            ),
            details: presentation_layout_payload(current),
        });
    }
    proposed.validate().map_err(AppError::Config)?;
    proposed.revision = current
        .revision
        .checked_add(1)
        .ok_or_else(|| AppError::Config("presentation layout revision overflow".into()))?;
    Ok(proposed)
}

impl super::super::AppRuntime {
    pub async fn commit_presentation_layout(
        &self,
        base_revision: u64,
        proposed: CompanionPresentationLayout,
    ) -> Result<CompanionPresentationLayout> {
        let _operation = self.presentation_layout_operation.lock().await;
        let mut config =
            load_runtime_config(&get_config_dir()).unwrap_or_else(|_| self.config.clone());
        let committed = canonicalize_layout_commit(
            &config.companion.presentation_layout,
            base_revision,
            proposed,
        )?;
        config.companion.presentation_layout = committed.clone();
        save_runtime_config_vfs(&self.vfs_mount, &config).await?;
        self.event_bus
            .emit(AppEvent::Ui(UiEvent::PresentationLayoutChanged {
                layout: committed.clone(),
            }));
        Ok(committed)
    }

    pub(crate) async fn commit_skin_direct(&self, skin_path: &str) -> Result<serde_json::Value> {
        let _operation = self.wardrobe_operation.lock().await;
        let active_character = self.get_active_character_id();
        let (character_id, normalized) =
            prepare_skin_change(&self.vfs_mount, &active_character, skin_path).await?;
        commit_skin_persistence(&self.vfs_mount, &normalized).await?;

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
            "tts_models" => {
                let models = self.scan_local_tts_models();
                Some(Ok(serde_json::to_value(models).ok()?))
            }
            "runtime_config" => Some(
                serde_json::to_value(load_runtime_config(&get_config_dir()).ok()?)
                    .map_err(AppError::from),
            ),
            "companion_presentation_layout" => {
                let config =
                    load_runtime_config(&get_config_dir()).unwrap_or_else(|_| self.config.clone());
                Some(Ok(presentation_layout_payload(
                    &config.companion.presentation_layout,
                )))
            }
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
            "commit_companion_presentation_layout" => {
                if let Some(schema_id) = command.payload.get("schema_id").and_then(|v| v.as_str()) {
                    if schema_id != PRESENTATION_LAYOUT_SCHEMA_ID {
                        return Some(Err(AppError::Parse(format!(
                            "unsupported presentation layout schema_id '{schema_id}'"
                        ))));
                    }
                }
                if let Some(schema_version) = command
                    .payload
                    .get("schema_version")
                    .and_then(|v| v.as_u64())
                {
                    if schema_version != u64::from(PRESENTATION_LAYOUT_SCHEMA_VERSION) {
                        return Some(Err(AppError::Parse(format!(
                            "unsupported presentation layout schema_version '{schema_version}'"
                        ))));
                    }
                }
                let base_revision = match command
                    .payload
                    .get("base_revision")
                    .and_then(|value| value.as_u64())
                {
                    Some(value) => value,
                    None => {
                        return Some(Err(AppError::Parse(
                            "missing base_revision in commit_companion_presentation_layout".into(),
                        )))
                    }
                };
                let proposed: CompanionPresentationLayout = match command
                    .payload
                    .get("layout")
                    .cloned()
                    .ok_or_else(|| {
                        AppError::Parse(
                            "missing layout in commit_companion_presentation_layout".into(),
                        )
                    })
                    .and_then(|value| serde_json::from_value(value).map_err(AppError::from))
                {
                    Ok(value) => value,
                    Err(error) => return Some(Err(error)),
                };

                let committed = match self
                    .commit_presentation_layout(base_revision, proposed)
                    .await
                {
                    Ok(value) => value,
                    Err(error) => return Some(Err(error)),
                };
                Some(Ok(presentation_layout_payload(&committed)))
            }
            "save_runtime_config" => {
                let config_value = match command.payload.get("config").cloned() {
                    Some(v) => v,
                    None => {
                        return Some(Err(AppError::Parse(
                            "missing config in save_runtime_config".into(),
                        )))
                    }
                };
                let mut config: RuntimeConfig = match serde_json::from_value(config_value) {
                    Ok(c) => c,
                    Err(e) => return Some(Err(AppError::Parse(format!("invalid config: {}", e)))),
                };
                let _layout_operation = self.presentation_layout_operation.lock().await;
                let current =
                    load_runtime_config(&get_config_dir()).unwrap_or_else(|_| self.config.clone());
                config.companion.presentation_layout =
                    current.companion.presentation_layout.clone();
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
                if let Err(e) = commit_skin_persistence(&self.vfs_mount, &normalized).await {
                    return Some(Err(e));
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

#[cfg(test)]
mod tests {
    use super::{
        canonicalize_layout_commit, expire_preview_if_needed, normalize_skin_path,
        validate_preview_session,
    };
    use crate::interface::CompanionPresentationLayout;
    use crate::runtime::settings::config::{PreviewSession, WardrobeState};
    use crate::AppError;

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
        state.preview_session = Some(PreviewSession::new(
            state.revision,
            "Clothing/泳装/泳装.psd".into(),
        ));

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
        state.preview_session = Some(PreviewSession::new(
            state.revision,
            "Clothing/B/B.psd".into(),
        ));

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

    #[test]
    fn presentation_layout_commit_allocates_revision() {
        let current = CompanionPresentationLayout::default();
        let mut proposed = current.clone();
        proposed.character.offset_x = 80;

        let committed = canonicalize_layout_commit(&current, 0, proposed).unwrap();
        assert_eq!(committed.revision, 1);
        assert_eq!(committed.character.offset_x, 80);
    }

    #[test]
    fn presentation_layout_commit_rejects_stale_revision_with_details() {
        let mut current = CompanionPresentationLayout::default();
        current.revision = 3;

        let error =
            canonicalize_layout_commit(&current, 2, current.clone()).expect_err("must conflict");
        match error {
            AppError::Conflict { code, details, .. } => {
                assert_eq!(code, "renderer.presentation_layout_revision_conflict");
                assert_eq!(details["layout"]["revision"], 3);
            }
            other => panic!("expected conflict, got {other:?}"),
        }
    }
}
