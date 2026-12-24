use crate::domain::memory::rules::classify_intimacy_level;
use crate::interface::command::AppCommand;
use crate::{AppError, Result};

use super::helpers::*;

mod character;
pub(crate) mod config;
mod handbook;
mod life;
mod memory;
mod model_catalog;
mod platform_compatibility;
pub(crate) mod proactive;
mod providers;
mod read;
mod scheduler;

mod write;

impl super::AppRuntime {
    pub(super) async fn handle_settings_read_async(
        &self,
        command: &AppCommand,
    ) -> Result<serde_json::Value> {
        if let Ok(scope) = payload_str(command, "scope") {
            if matches!(
                scope,
                "theater_state"
                    | "theater_card"
                    | "theater_session"
                    | "theater_preset_storage"
                    | "theater_card_gallery_files"
                    | "theater_tts_voices"
            ) {
                let theater = std::sync::Arc::clone(&self.theater);
                let scope_owned = scope.to_string();
                let payload = command.payload.clone();
                let res = tokio::task::spawn_blocking(move || {
                    super::theater::dispatch_theater_read_with_manager(
                        &theater,
                        &scope_owned,
                        &payload,
                    )
                })
                .await
                .map_err(|e| AppError::Other(format!("Theater read task join error: {e}")))?;
                if let Some(out) = res {
                    return out;
                }
            }
        }
        self.handle_settings_read(command)
    }

    pub(super) fn handle_state_update(&self, command: &AppCommand) -> Result<serde_json::Value> {
        match payload_str(command, "action")? {
            "force_state" => {
                if command
                    .payload
                    .get("intimacy")
                    .is_some_and(|value| !value.is_null())
                {
                    return Err(AppError::PermissionDenied(
                        "Direct intimacy setting is disabled; relationship state changes only through governed interactions"
                            .into(),
                    ));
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
            "update_intimacy" => Err(AppError::PermissionDenied(
                "Arbitrary intimacy deltas are disabled; use a governed interaction event".into(),
            )),
            "record_companion_interaction" => {
                let interaction = payload_str(command, "interaction")?;
                let delta = governed_companion_interaction_delta(interaction)?;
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

fn governed_companion_interaction_delta(interaction: &str) -> Result<f64> {
    match interaction {
        "head" => Ok(0.1),
        "body" => Ok(0.05),
        other => Err(AppError::Unsupported(format!(
            "Companion interaction '{other}' cannot change relationship state"
        ))),
    }
}
