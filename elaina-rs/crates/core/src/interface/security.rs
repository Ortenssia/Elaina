use crate::interface::command::{AppCommand, CommandKind};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

use crate::{AppError, Result};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SecurityDecision {
    pub command_id: String,
    pub source: String,
    pub target: String,
    pub kind: CommandKind,
    pub protected: bool,
    pub allowed: bool,
    pub reason: String,
    pub allowed_sources: Vec<String>,
}

impl SecurityDecision {
    pub fn into_result(&self) -> Result<()> {
        if self.allowed {
            Ok(())
        } else {
            Err(AppError::PermissionDenied(self.reason.clone()))
        }
    }

    pub fn to_context_value(&self) -> serde_json::Value {
        serde_json::json!({
            "command_id": self.command_id,
            "source": self.source,
            "target": self.target,
            "kind": self.kind,
            "protected": self.protected,
            "allowed": self.allowed,
            "reason": self.reason,
            "allowed_sources": self.allowed_sources,
        })
    }
}

pub struct SecurityGuard {
    acl: HashMap<CommandKind, Vec<String>>,
}

impl Default for SecurityGuard {
    fn default() -> Self {
        let mut acl = HashMap::new();

        // 1. Camera access: only allowed for system.dialogue_engine, system.vision, and ui.frontend
        acl.insert(
            CommandKind::CameraOpen,
            vec![
                "system.dialogue_engine".to_string(),
                "system.vision".to_string(),
                "ui.frontend".to_string(),
            ],
        );
        acl.insert(
            CommandKind::CameraClose,
            vec![
                "system.dialogue_engine".to_string(),
                "system.vision".to_string(),
                "ui.frontend".to_string(),
            ],
        );
        acl.insert(
            CommandKind::CameraCapture,
            vec![
                "system.dialogue_engine".to_string(),
                "system.vision".to_string(),
                "ui.frontend".to_string(),
            ],
        );

        // 2. Desktop Capture: only allowed for system.vision and ui.frontend
        acl.insert(
            CommandKind::DesktopCapture,
            vec!["system.vision".to_string(), "ui.frontend".to_string()],
        );

        // 3. Settings Write: only allowed for system settings, UI, runtime
        // action loop, and governed social connector status/audit writes.
        acl.insert(
            CommandKind::SettingsWrite,
            vec![
                "system.settings".to_string(),
                "runtime.action_loop".to_string(),
                "mobile.social.*".to_string(),
                "ui.frontend".to_string(),
            ],
        );

        // 4. Plugin control: only allowed for system.plugin_manager, ui.frontend
        acl.insert(
            CommandKind::PluginEnable,
            vec![
                "system.plugin_manager".to_string(),
                "ui.frontend".to_string(),
            ],
        );
        acl.insert(
            CommandKind::PluginDisable,
            vec![
                "system.plugin_manager".to_string(),
                "ui.frontend".to_string(),
            ],
        );
        acl.insert(
            CommandKind::PluginInvoke,
            vec![
                "system.plugin_manager".to_string(),
                "ui.frontend".to_string(),
            ],
        );

        // 5. Window Quit: only allowed for system.window_manager, ui.frontend
        acl.insert(
            CommandKind::WindowQuit,
            vec![
                "system.window_manager".to_string(),
                "ui.frontend".to_string(),
            ],
        );
        acl.insert(
            CommandKind::WindowOpen,
            vec![
                "system.window_manager".to_string(),
                "ui.frontend".to_string(),
            ],
        );
        acl.insert(
            CommandKind::WindowClose,
            vec![
                "system.window_manager".to_string(),
                "ui.frontend".to_string(),
            ],
        );

        Self { acl }
    }
}

impl SecurityGuard {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn authorize(&self, command: &AppCommand) -> SecurityDecision {
        let source_id = command.source.to_string();

        if let Err(error) = command.kind.validate_unambiguous() {
            return SecurityDecision {
                command_id: command.id.clone(),
                source: source_id,
                target: command.target.clone(),
                kind: command.kind.clone(),
                protected: true,
                allowed: false,
                reason: error.to_string(),
                allowed_sources: Vec::new(),
            };
        }

        let mut decision = if let Some(allowed_sources) = self.acl.get(&command.kind) {
            let is_allowed = allowed_sources.iter().any(|allowed| {
                if allowed == "*" {
                    true
                } else if allowed.ends_with(".*") {
                    let prefix = &allowed[..allowed.len() - 2];
                    source_id.starts_with(prefix)
                } else {
                    source_id == *allowed
                }
            });
            let reason = if is_allowed {
                format!(
                    "Caller '{}' is authorized to invoke command '{:?}'",
                    source_id, command.kind
                )
            } else {
                format!(
                    "Caller '{}' is not authorized to invoke command '{:?}'",
                    source_id, command.kind
                )
            };
            SecurityDecision {
                command_id: command.id.clone(),
                source: source_id.clone(),
                target: command.target.clone(),
                kind: command.kind.clone(),
                protected: true,
                allowed: is_allowed,
                reason,
                allowed_sources: allowed_sources.clone(),
            }
        } else {
            SecurityDecision {
                command_id: command.id.clone(),
                source: source_id.clone(),
                target: command.target.clone(),
                kind: command.kind.clone(),
                protected: false,
                allowed: true,
                reason: "Command kind is not ACL protected".into(),
                allowed_sources: Vec::new(),
            }
        };

        if source_id.starts_with("plugin.") {
            decision.protected = true;
            decision.allowed = false;
            decision.reason = format!(
                "Plugin principal '{}' requires an explicit security grant for capability '{}'",
                source_id, command.target
            );
        }

        decision
    }

    pub fn check_permission(&self, command: &AppCommand) -> Result<()> {
        self.authorize(command).into_result()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::interface::command::{AppCommand, CommandKind};

    #[test]
    fn test_security_guard_camera_denied() {
        let guard = SecurityGuard::new();
        let cmd = AppCommand::new(
            "cmd_1",
            "plugin.weather", // unauthorized source
            "capability.camera",
            CommandKind::CameraOpen,
        );
        let res = guard.check_permission(&cmd);
        assert!(res.is_err());
    }

    #[test]
    fn test_security_guard_camera_allowed() {
        let guard = SecurityGuard::new();
        let cmd = AppCommand::new(
            "cmd_1",
            "system.dialogue_engine", // authorized source
            "capability.camera",
            CommandKind::CameraOpen,
        );
        let res = guard.check_permission(&cmd);
        assert!(res.is_ok());
    }

    #[test]
    fn test_security_guard_decision_carries_audit_context() {
        let guard = SecurityGuard::new();
        let cmd = AppCommand::new(
            "cmd_1",
            "plugin.weather",
            "capability.camera",
            CommandKind::CameraOpen,
        );
        let decision = guard.authorize(&cmd);
        assert!(decision.protected);
        assert!(!decision.allowed);
        assert_eq!(decision.source, "plugin.weather");
        assert!(decision
            .allowed_sources
            .iter()
            .any(|source| source == "ui.frontend"));
    }

    #[test]
    fn plugin_custom_capability_requires_explicit_grant() {
        let guard = SecurityGuard::new();
        let cmd = AppCommand::new(
            "cmd_plugin_custom",
            "plugin.weather",
            "service.plugin.weather.refresh",
            CommandKind::Custom("weather_refresh".into()),
        );

        let decision = guard.authorize(&cmd);
        assert!(decision.protected);
        assert!(!decision.allowed);
        assert!(decision.reason.contains("explicit security grant"));
    }

    #[test]
    fn reserved_custom_wire_alias_is_denied() {
        let guard = SecurityGuard::new();
        let cmd = AppCommand::new(
            "cmd_plugin_alias",
            "plugin.weather",
            "capability.plugin.weather.camera",
            CommandKind::Custom("camera_capture".into()),
        );

        let decision = guard.authorize(&cmd);
        assert!(decision.protected);
        assert!(!decision.allowed);
        assert!(decision.reason.contains("reserved built-in"));
    }

    #[test]
    fn settings_write_allows_mobile_social_connector_sources() {
        let guard = SecurityGuard::new();
        let cmd = AppCommand::new(
            "cmd_1",
            "mobile.social.qq_bot_elaina_lab",
            "runtime.elaina",
            CommandKind::SettingsWrite,
        );

        let decision = guard.authorize(&cmd);
        assert!(decision.allowed);
    }
}
