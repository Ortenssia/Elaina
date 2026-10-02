//! Settings read scope dispatch.
//! Each scope is handled by its domain module; this file chains them together.

use crate::interface::command::AppCommand;
use crate::service::agent::world_artifacts::build_world_artifact_context;
use crate::{AppError, Result};

use super::super::helpers::payload_str;

impl super::super::AppRuntime {
    pub(super) fn handle_settings_read_body(
        &self,
        command: &AppCommand,
    ) -> Result<serde_json::Value> {
        let scope = payload_str(command, "scope")?;
        if let Some(result) = self.dispatch_workspace_read(scope) {
            return result;
        }
        if scope == "lumos_handbook" {
            return self.handbook_snapshot(command);
        }
        if scope == "lumos_journey_inbox" {
            return self.journey_inbox(command);
        }

        if scope == "tts_export" {
            return serde_json::to_value(self.tts_exports.snapshot()).map_err(AppError::from);
        }

        // Delegate to domain scope files in priority order.
        if let Some(result) = self.dispatch_platform_compatibility_read(scope, command) {
            return result;
        }
        if let Some(result) = self.dispatch_activity_read(scope, command) {
            return result;
        }
        if let Some(result) = self.dispatch_config_read(scope, command) {
            return result;
        }
        if let Some(result) = self.dispatch_model_catalog_read(scope, command) {
            return result;
        }

        if let Some(result) = self.dispatch_character_read(scope, command) {
            return result;
        }
        if let Some(result) = self.dispatch_memory_read(scope, command) {
            return result;
        }
        if let Some(result) = self.dispatch_scheduler_read(scope, command) {
            return result;
        }
        if let Some(result) = self.dispatch_tasks_read(scope, command) {
            return result;
        }
        if let Some(result) = self.dispatch_diagnostics_read(scope, command) {
            return result;
        }
        if let Some(result) = self.dispatch_proactive_read(scope) {
            return result;
        }
        if let Some(result) = self.dispatch_agent_profiles_read(scope, command) {
            return result;
        }
        if let Some(result) = self.dispatch_life_read(scope, command) {
            return result;
        }
        if let Some(result) = self.dispatch_release_read(scope, command) {
            return result;
        }
        if let Some(result) = self.dispatch_conversation_read(scope, command) {
            return result;
        }
        if let Some(result) = self.dispatch_workbench_read(scope, command) {
            return result;
        }
        if let Some(result) = self.dispatch_resources_read(scope, command) {
            return result;
        }
        if let Some(result) = self.dispatch_drawing_read(scope, command) {
            return result;
        }
        if let Some(result) = self.dispatch_agent_read(scope, command) {
            return result;
        }
        if let Some(result) = self.dispatch_code_read(scope, command) {
            return result;
        }
        if let Some(result) = self.dispatch_coding_agent_read(scope, command) {
            return result;
        }
        if let Some(result) = self.dispatch_social_account_read(scope, command) {
            return result;
        }

        // Catch-all: scopes that cross domains or are handled inline.
        match scope {
            "status" => self.runtime_status(),
            "world_artifacts" => {
                build_world_artifact_context(&command.payload).map_err(AppError::Other)
            }
            _ => Err(AppError::Unsupported(format!(
                "Settings read scope '{scope}' is not supported"
            ))),
        }
    }
}
