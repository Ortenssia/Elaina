//! Settings write action dispatch.
//! Each action is handled by its domain module; this file chains them together.

use crate::interface::command::AppCommand;
use crate::{AppError, Result};

use super::super::helpers::payload_str;

impl super::super::AppRuntime {
    pub(super) async fn handle_settings_write_body(
        &self,
        command: &AppCommand,
    ) -> Result<serde_json::Value> {
        let action = payload_str(command, "action")?;

        // Delegate to domain scope files in priority order.
        if let Some(result) = self.dispatch_config_write(action, command).await { return result; }
        if let Some(result) = self.dispatch_character_write(action, command).await { return result; }
        if let Some(result) = self.dispatch_memory_write(action, command).await { return result; }
        if let Some(result) = self.dispatch_scheduler_write(action, command).await { return result; }
        if let Some(result) = self.dispatch_tasks_write(action, command).await { return result; }
        if let Some(result) = self.dispatch_diagnostics_write(action, command).await { return result; }
        if let Some(result) = self.dispatch_agent_profiles_write(action, command).await { return result; }
        if let Some(result) = self.dispatch_life_write(action, command).await { return result; }
        if let Some(result) = self.dispatch_release_write(action, command).await { return result; }
        if let Some(result) = self.dispatch_social_account_write(action, command).await { return result; }

        Err(AppError::Unsupported(format!(
            "Settings write action '{action}' is not supported"
        )))
    }
}
