use chrono::Utc;

use crate::domain::memory::rules::classify_intimacy_level;
use crate::interface::capability::CapabilityKind;
use crate::interface::command::{AppCommand, CommandKind};
use crate::interface::new_protocol_id;
use crate::interface::ObjectType;
use crate::{AppError, Result};

use super::helpers::*;

mod activity;
mod agent_profiles;
mod backup;
mod character;
pub(crate) mod config;
mod conversation;
mod diagnostics;
mod handbook;
mod hub;
mod life;
mod mcp;
mod memory;
mod model_catalog;
mod platform_compatibility;
pub(crate) mod proactive;
mod providers;
mod read;
mod scheduler;
mod tts_export;

mod drawing;
mod resources;
mod social_account_read;
mod social_account_write;
mod stardust_export;
mod tasks;
mod workbench;
mod workspaces;
mod write;

impl super::AppRuntime {
    pub(super) fn handle_settings_read(&self, command: &AppCommand) -> Result<serde_json::Value> {
        self.handle_settings_read_body(command)
    }

    /// Settings reads from commands: scopes that wait on other work (a
    /// knowledge search embeds its query) run here, every other scope
    /// through the synchronous read.
    pub(super) async fn handle_settings_read_async(
        &self,
        command: &AppCommand,
    ) -> Result<serde_json::Value> {
        let scope = payload_str(command, "scope")?;
        if let Some(result) = self.dispatch_resources_read_async(scope, command).await {
            return result;
        }
        self.handle_settings_read_body(command)
    }

    pub(super) async fn handle_plugin_invoke(
        &self,
        command: &AppCommand,
    ) -> Result<serde_json::Value> {
        let target = payload_str(command, "target")?;
        if !matches!(
            target.strip_prefix("capability."),
            Some(suffix) if !suffix.is_empty()
        ) {
            return Err(AppError::PermissionDenied(format!(
                "Plugin capability target '{target}' must use the capability.* namespace"
            )));
        }
        let capability = self
            .registry
            .get_capability(target)?
            .ok_or_else(|| AppError::NotFound(format!("Plugin capability not found: {target}")))?;
        let descriptor = capability.descriptor();
        let plugin = descriptor.extra.get("plugin").ok_or_else(|| {
            AppError::PermissionDenied(format!(
                "Capability '{target}' is not bound to a registered plugin source"
            ))
        })?;
        let plugin_id = plugin
            .get("id")
            .and_then(serde_json::Value::as_str)
            .ok_or_else(|| {
                AppError::PermissionDenied(format!(
                    "Capability '{target}' is not bound to a registered plugin source"
                ))
            })?;
        let source = crate::plugin::manifest::canonical_plugin_source(plugin_id).map_err(|_| {
            AppError::PermissionDenied(format!(
                "Capability '{target}' is not bound to a registered plugin source"
            ))
        })?;
        let declared_source = plugin
            .get("source_id")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default();
        if declared_source != source {
            return Err(AppError::PermissionDenied(format!(
                "Capability '{target}' declares non-canonical plugin source '{declared_source}'"
            )));
        }
        let registered_plugin = self.registry.get_object(&source)?.ok_or_else(|| {
            AppError::PermissionDenied(format!(
                "Capability '{target}' references unregistered plugin '{source}'"
            ))
        })?;
        if registered_plugin.object_type() != &ObjectType::Plugin {
            return Err(AppError::PermissionDenied(format!(
                "Capability '{target}' references non-plugin object '{source}'"
            )));
        }
        let kind = command_kind_for_plugin_capability(&descriptor.kind)?;

        if let Some(claimed_source) = command.payload.get("source") {
            let claimed_source = claimed_source
                .as_str()
                .ok_or_else(|| AppError::Parse("Plugin invoke 'source' must be a string".into()))?;
            if claimed_source != source {
                return Err(AppError::PermissionDenied(format!(
                    "Plugin invoke source '{claimed_source}' does not match registered source '{source}'"
                )));
            }
        }
        if let Some(claimed_kind) = command.payload.get("kind") {
            let claimed_kind = claimed_kind
                .as_str()
                .ok_or_else(|| AppError::Parse("Plugin invoke 'kind' must be a string".into()))?;
            if claimed_kind != kind.as_wire().as_ref() {
                return Err(AppError::PermissionDenied(format!(
                    "Plugin invoke kind '{claimed_kind}' does not match registered capability kind '{}'",
                    kind.as_wire()
                )));
            }
        }
        let payload = command
            .payload
            .get("payload")
            .cloned()
            .unwrap_or_else(|| serde_json::json!({}));
        let nested = AppCommand {
            protocol_version: crate::interface::BACKEND_PROTOCOL_VERSION.into(),
            id: new_protocol_id("cmd"),
            source,
            target: target.to_string(),
            kind,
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
        self.handle_settings_write_body(command).await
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

fn command_kind_for_plugin_capability(kind: &CapabilityKind) -> Result<CommandKind> {
    let kind = match kind {
        CapabilityKind::Dialogue => CommandKind::Custom("dialogue".into()),
        CapabilityKind::TextGeneration => CommandKind::Custom("text_generation".into()),
        CapabilityKind::SpeechSynthesis => CommandKind::SpeechSynthesize,
        CapabilityKind::SpeechRecognition => CommandKind::SpeechTranscribe,
        CapabilityKind::InteractiveVoiceLookup => CommandKind::SpeechInteractiveVoice,
        CapabilityKind::VisionAnalysis => CommandKind::VisionAnalyze,
        CapabilityKind::CameraCapture => CommandKind::CameraCapture,
        CapabilityKind::DesktopCapture => CommandKind::DesktopCapture,
        CapabilityKind::KnowledgeSearch => CommandKind::KnowledgeSearch,
        CapabilityKind::MemoryMutation => CommandKind::Custom("memory_mutation".into()),
        CapabilityKind::WindowControl => CommandKind::Custom("window_control".into()),
        CapabilityKind::Rendering => CommandKind::Custom("rendering".into()),
        CapabilityKind::Custom(value) => CommandKind::Custom(value.clone()),
    };
    kind.validate_unambiguous()?;
    Ok(kind)
}

#[cfg(test)]
mod tests {
    use super::governed_companion_interaction_delta;
}
