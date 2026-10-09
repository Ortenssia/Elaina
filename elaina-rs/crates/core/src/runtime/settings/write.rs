//! Settings write action dispatch.
//! Each action is handled by its domain module; this file chains them together.

use crate::interface::command::{validate_mobile_settings_write_action, AppCommand};
use crate::{AppError, Result};

use super::super::helpers::payload_str;

impl super::super::AppRuntime {
    pub(in crate::runtime) async fn handle_settings_write(
        &self,
        command: &AppCommand,
    ) -> Result<serde_json::Value> {
        let action = payload_str(command, "action")?;

        // ── Social/mobile source guard ──────────────────────────────
        // SettingsWrite from mobile/social sources is restricted to
        // social-account operations (audit, status, drafts, etc.).
        // Other SettingsWrite actions from these sources are denied.
        if command.source.starts_with("mobile.") || command.source.starts_with("social.") {
            validate_mobile_settings_write_action(action)?;
        }
        if let Some(result) = self.dispatch_workspace_write(action, command).await {
            return result;
        }
        if let Some(result) = self.dispatch_stardust_export_write(action, command) {
            return result;
        }

        if matches!(action, "start_tts_export" | "cancel_tts_export") {
            return self.dispatch_tts_export(action, command);
        }

        // Delegate to domain scope files in priority order.
        if matches!(
            action,
            "save_handbook_entry"
                | "flag_handbook_entry"
                | "illustrate_handbook"
                | "mark_journey_read"
        ) {
            return self.write_handbook(action, command);
        }
        if let Some(result) = self.dispatch_activity_write(action, command).await {
            return result;
        }
        if let Some(result) = self.dispatch_config_write(action, command).await {
            return result;
        }
        if let Some(result) = self.dispatch_model_catalog_write(action, command).await {
            return result;
        }
        if let Some(result) = self.dispatch_character_write(action, command).await {
            return result;
        }
        if let Some(result) = self.dispatch_memory_write(action, command).await {
            return result;
        }
        if let Some(result) = self.dispatch_scheduler_write(action, command).await {
            return result;
        }
        if let Some(result) = self.dispatch_tasks_write(action, command).await {
            return result;
        }
        if let Some(result) = self.dispatch_diagnostics_write(action, command).await {
            return result;
        }
        if let Some(result) = self.dispatch_proactive_write(action, command).await {
            return result;
        }
        if let Some(result) = self.dispatch_agent_profiles_write(action, command).await {
            return result;
        }
        if let Some(result) = self.dispatch_life_write(action, command).await {
            return result;
        }
        if let Some(result) = self.dispatch_conversation_write(action, command).await {
            return result;
        }
        if let Some(result) = self.dispatch_workbench_write(action, command).await {
            return result;
        }
        if let Some(result) = self.dispatch_mcp_write(action, command).await {
            return result;
        }
        if let Some(result) = self.dispatch_hub_write(action, command).await {
            return result;
        }
        if let Some(result) = self.dispatch_resources_write(action, command).await {
            return result;
        }
        if let Some(result) = self.dispatch_backup_write(action, command).await {
            return result;
        }
        if let Some(result) = self.dispatch_drawing_write(action, command).await {
            return result;
        }
        if let Some(result) = self.dispatch_social_account_write(action, command).await {
            return result;
        }

        Err(AppError::Unsupported(format!(
            "Settings write action '{action}' is not supported"
        )))
    }
}
