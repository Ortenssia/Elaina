use chrono::{DateTime, Utc};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;
use std::borrow::Cow;

use crate::interface::object::ObjectId;
use crate::interface::protocol::{
    default_protocol_version, new_protocol_id, CausationId, OperationStatus, ProtocolError,
};
use crate::{AppError, Result};

pub type CommandId = String;
pub type CorrelationId = String;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum CommandKind {
    DialogueSendText,
    DialogueSendAudio,
    DialogueInterrupt,
    DialogueCustomAgent,
    SpeechSynthesize,
    SpeechTranscribe,
    SpeechInteractiveVoice,
    SpeechServiceStatus,
    SpeechRuntimeModeRead,
    SpeechRuntimeModeSet,
    SpeechProviderMatrix,
    SpeechServiceStart,
    SpeechServiceStartAll,
    SpeechServiceStop,
    SpeechServiceRestart,
    SpeechServiceLogs,
    SpeechServiceRecover,
    SpeechServiceActivate,
    SpeechCancel,
    CameraOpen,
    CameraClose,
    CameraCapture,
    DesktopCapture,
    VisionAnalyze,
    KnowledgeSearch,
    StateUpdate,
    SettingsRead,
    SettingsWrite,
    WindowQuit,
    WindowLaunchModeRead,
    WindowOpen,
    WindowClose,
    WindowDragStart,
    WindowClickThroughUpdate,
    PointerPositionRead,
    PluginEnable,
    PluginDisable,
    PluginInvoke,
    RenderResourceRead,
    Custom(String),
}

impl CommandKind {
    pub fn from_wire(kind: &str) -> Self {
        match kind {
            "dialogue_send_text" => CommandKind::DialogueSendText,
            "dialogue_send_audio" => CommandKind::DialogueSendAudio,
            "dialogue_interrupt" => CommandKind::DialogueInterrupt,
            "dialogue_custom_agent" => CommandKind::DialogueCustomAgent,
            "speech_synthesize" => CommandKind::SpeechSynthesize,
            "speech_transcribe" => CommandKind::SpeechTranscribe,
            "speech_interactive_voice" => CommandKind::SpeechInteractiveVoice,
            "speech_service_status" => CommandKind::SpeechServiceStatus,
            "speech_runtime_mode_read" => CommandKind::SpeechRuntimeModeRead,
            "speech_runtime_mode_set" => CommandKind::SpeechRuntimeModeSet,
            "speech_provider_matrix" => CommandKind::SpeechProviderMatrix,
            "speech_service_start" => CommandKind::SpeechServiceStart,
            "speech_service_start_all" => CommandKind::SpeechServiceStartAll,
            "speech_service_stop" => CommandKind::SpeechServiceStop,
            "speech_service_restart" => CommandKind::SpeechServiceRestart,
            "speech_service_logs" => CommandKind::SpeechServiceLogs,
            "speech_service_recover" => CommandKind::SpeechServiceRecover,
            "speech_service_activate" => CommandKind::SpeechServiceActivate,
            "speech_cancel" => CommandKind::SpeechCancel,
            "camera_open" => CommandKind::CameraOpen,
            "camera_close" => CommandKind::CameraClose,
            "camera_capture" => CommandKind::CameraCapture,
            "desktop_capture" => CommandKind::DesktopCapture,
            "vision_analyze" => CommandKind::VisionAnalyze,
            "knowledge_search" => CommandKind::KnowledgeSearch,
            "state_update" => CommandKind::StateUpdate,
            "settings_read" => CommandKind::SettingsRead,
            "settings_write" => CommandKind::SettingsWrite,
            "window_quit" => CommandKind::WindowQuit,
            "window_launch_mode_read" => CommandKind::WindowLaunchModeRead,
            "window_open" => CommandKind::WindowOpen,
            "window_close" => CommandKind::WindowClose,
            "window_drag_start" => CommandKind::WindowDragStart,
            "window_click_through_update" => CommandKind::WindowClickThroughUpdate,
            "pointer_position_read" => CommandKind::PointerPositionRead,
            "plugin_enable" => CommandKind::PluginEnable,
            "plugin_disable" => CommandKind::PluginDisable,
            "plugin_invoke" => CommandKind::PluginInvoke,
            "render_resource_read" => CommandKind::RenderResourceRead,
            other => CommandKind::Custom(other.to_string()),
        }
    }

    pub fn as_wire(&self) -> Cow<'_, str> {
        match self {
            CommandKind::DialogueSendText => Cow::Borrowed("dialogue_send_text"),
            CommandKind::DialogueSendAudio => Cow::Borrowed("dialogue_send_audio"),
            CommandKind::DialogueInterrupt => Cow::Borrowed("dialogue_interrupt"),
            CommandKind::DialogueCustomAgent => Cow::Borrowed("dialogue_custom_agent"),
            CommandKind::SpeechSynthesize => Cow::Borrowed("speech_synthesize"),
            CommandKind::SpeechTranscribe => Cow::Borrowed("speech_transcribe"),
            CommandKind::SpeechInteractiveVoice => Cow::Borrowed("speech_interactive_voice"),
            CommandKind::SpeechServiceStatus => Cow::Borrowed("speech_service_status"),
            CommandKind::SpeechRuntimeModeRead => Cow::Borrowed("speech_runtime_mode_read"),
            CommandKind::SpeechRuntimeModeSet => Cow::Borrowed("speech_runtime_mode_set"),
            CommandKind::SpeechProviderMatrix => Cow::Borrowed("speech_provider_matrix"),
            CommandKind::SpeechServiceStart => Cow::Borrowed("speech_service_start"),
            CommandKind::SpeechServiceStartAll => Cow::Borrowed("speech_service_start_all"),
            CommandKind::SpeechServiceStop => Cow::Borrowed("speech_service_stop"),
            CommandKind::SpeechServiceRestart => Cow::Borrowed("speech_service_restart"),
            CommandKind::SpeechServiceLogs => Cow::Borrowed("speech_service_logs"),
            CommandKind::SpeechServiceRecover => Cow::Borrowed("speech_service_recover"),
            CommandKind::SpeechServiceActivate => Cow::Borrowed("speech_service_activate"),
            CommandKind::SpeechCancel => Cow::Borrowed("speech_cancel"),
            CommandKind::CameraOpen => Cow::Borrowed("camera_open"),
            CommandKind::CameraClose => Cow::Borrowed("camera_close"),
            CommandKind::CameraCapture => Cow::Borrowed("camera_capture"),
            CommandKind::DesktopCapture => Cow::Borrowed("desktop_capture"),
            CommandKind::VisionAnalyze => Cow::Borrowed("vision_analyze"),
            CommandKind::KnowledgeSearch => Cow::Borrowed("knowledge_search"),
            CommandKind::StateUpdate => Cow::Borrowed("state_update"),
            CommandKind::SettingsRead => Cow::Borrowed("settings_read"),
            CommandKind::SettingsWrite => Cow::Borrowed("settings_write"),
            CommandKind::WindowQuit => Cow::Borrowed("window_quit"),
            CommandKind::WindowLaunchModeRead => Cow::Borrowed("window_launch_mode_read"),
            CommandKind::WindowOpen => Cow::Borrowed("window_open"),
            CommandKind::WindowClose => Cow::Borrowed("window_close"),
            CommandKind::WindowDragStart => Cow::Borrowed("window_drag_start"),
            CommandKind::WindowClickThroughUpdate => Cow::Borrowed("window_click_through_update"),
            CommandKind::PointerPositionRead => Cow::Borrowed("pointer_position_read"),
            CommandKind::PluginEnable => Cow::Borrowed("plugin_enable"),
            CommandKind::PluginDisable => Cow::Borrowed("plugin_disable"),
            CommandKind::PluginInvoke => Cow::Borrowed("plugin_invoke"),
            CommandKind::RenderResourceRead => Cow::Borrowed("render_resource_read"),
            CommandKind::Custom(kind) => Cow::Borrowed(kind.as_str()),
        }
    }

    pub fn validate_unambiguous(&self) -> Result<()> {
        let CommandKind::Custom(kind) = self else {
            return Ok(());
        };
        if matches!(CommandKind::from_wire(kind), CommandKind::Custom(_)) {
            return Ok(());
        }
        Err(AppError::PermissionDenied(format!(
            "Custom command kind '{kind}' aliases a reserved built-in command kind"
        )))
    }
}

impl Serialize for CommandKind {
    fn serialize<S>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(&self.as_wire())
    }
}

impl<'de> Deserialize<'de> for CommandKind {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let kind = String::deserialize(deserializer)?;
        Ok(CommandKind::from_wire(&kind))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppCommand {
    #[serde(default = "default_protocol_version")]
    pub protocol_version: String,
    pub id: CommandId,
    pub source: ObjectId,
    pub target: ObjectId,
    pub kind: CommandKind,
    #[serde(default)]
    pub correlation_id: Option<CorrelationId>,
    #[serde(default)]
    pub causation_id: Option<CausationId>,
    #[serde(default)]
    pub payload: Value,
    pub timestamp: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MobileCommandEnvelope {
    #[serde(default = "default_protocol_version")]
    pub protocol_version: String,
    #[serde(default)]
    pub id: Option<CommandId>,
    #[serde(default, skip_serializing)]
    pub auth_token: Option<String>,
    pub device_id: String,
    pub target: ObjectId,
    pub kind: CommandKind,
    #[serde(default)]
    pub correlation_id: Option<CorrelationId>,
    #[serde(default)]
    pub causation_id: Option<CausationId>,
    #[serde(default)]
    pub approved_by: Option<String>,
    #[serde(default)]
    pub payload: Value,
}

impl MobileCommandEnvelope {
    pub fn into_app_command_with_auth(self, expected_token: &str) -> Result<AppCommand> {
        let expected_token = expected_token.trim();
        if expected_token.is_empty() {
            return Err(AppError::PermissionDenied(
                "Mobile auth token is not configured".into(),
            ));
        }

        {
            let Some(provided_token) = self.auth_token.as_deref() else {
                return Err(AppError::PermissionDenied(
                    "Mobile auth token is required".into(),
                ));
            };
            if provided_token != expected_token {
                return Err(AppError::PermissionDenied(
                    "Mobile auth token is invalid".into(),
                ));
            }
        }

        let mut command = self.into_app_command()?;
        if let Some(payload) = command.payload.as_object_mut() {
            payload.insert(
                "mobile_auth".into(),
                serde_json::json!({
                    "authenticated": true,
                    "method": "shared_token"
                }),
            );
        }
        Ok(command)
    }

    fn into_app_command(self) -> Result<AppCommand> {
        if self.protocol_version != default_protocol_version() {
            return Err(AppError::Parse(format!(
                "Unsupported mobile command protocol version '{}'",
                self.protocol_version
            )));
        }
        validate_mobile_device_id(&self.device_id)?;
        validate_mobile_target(&self.target, &self.kind)?;

        let command_id = self.id.unwrap_or_else(|| new_protocol_id("cmd_mobile"));
        let mut payload = match self.payload {
            Value::Null => serde_json::Map::new(),
            Value::Object(map) => map,
            _ => {
                return Err(AppError::Parse(
                    "Mobile command payload must be a JSON object".into(),
                ))
            }
        };

        payload.insert("requested_from".into(), Value::String("mobile".into()));
        payload.insert(
            "mobile_device_id".into(),
            Value::String(self.device_id.clone()),
        );
        if let Some(approved_by) = self.approved_by {
            payload.insert("approved_by".into(), Value::String(approved_by));
        }

        let mut command = AppCommand::new(
            command_id,
            format!("mobile.{}", self.device_id),
            self.target,
            self.kind,
        )
        .with_payload(Value::Object(payload));

        command.correlation_id = Some(
            self.correlation_id
                .unwrap_or_else(|| new_protocol_id("mobile")),
        );
        command.causation_id = self.causation_id;
        Ok(command)
    }
}

impl AppCommand {
    pub fn new(
        id: impl Into<CommandId>,
        source: impl Into<ObjectId>,
        target: impl Into<ObjectId>,
        kind: CommandKind,
    ) -> Self {
        Self {
            protocol_version: default_protocol_version(),
            id: id.into(),
            source: source.into(),
            target: target.into(),
            kind,
            correlation_id: None,
            causation_id: None,
            payload: Value::Null,
            timestamp: Utc::now(),
        }
    }

    pub fn with_payload(mut self, payload: Value) -> Self {
        self.payload = payload;
        self
    }

    pub fn with_correlation(mut self, correlation_id: impl Into<CorrelationId>) -> Self {
        self.correlation_id = Some(correlation_id.into());
        self
    }

    pub fn with_causation(mut self, causation_id: impl Into<CausationId>) -> Self {
        self.causation_id = Some(causation_id.into());
        self
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommandResult {
    #[serde(default = "default_protocol_version")]
    pub protocol_version: String,
    pub command_id: CommandId,
    pub ok: bool,
    pub status: OperationStatus,
    #[serde(default)]
    pub correlation_id: Option<CorrelationId>,
    #[serde(default)]
    pub payload: Value,
    #[serde(default)]
    pub error: Option<ProtocolError>,
    pub timestamp: DateTime<Utc>,
}

impl CommandResult {
    pub fn accepted(command: &AppCommand) -> Self {
        Self::from_command(command, true, OperationStatus::Accepted, Value::Null, None)
    }

    pub fn finished(command: &AppCommand, payload: Value) -> Self {
        Self::from_command(command, true, OperationStatus::Finished, payload, None)
    }

    pub fn failed(command: &AppCommand, error: ProtocolError) -> Self {
        Self::from_command(
            command,
            false,
            OperationStatus::Failed,
            Value::Null,
            Some(error),
        )
    }

    fn from_command(
        command: &AppCommand,
        ok: bool,
        status: OperationStatus,
        payload: Value,
        error: Option<ProtocolError>,
    ) -> Self {
        Self {
            protocol_version: default_protocol_version(),
            command_id: command.id.clone(),
            ok,
            status,
            correlation_id: command.correlation_id.clone(),
            payload,
            error,
            timestamp: Utc::now(),
        }
    }
}

pub trait CommandHandler: Send + Sync {
    fn handle_command<'a>(
        &'a self,
        command: AppCommand,
    ) -> futures::future::BoxFuture<'a, crate::Result<CommandResult>>;
}

/// Shared wire identity grammar for dialogue/speech session and turn routes.
/// Route IDs cross Webviews and persistence boundaries, so accepting padded,
/// locale-dependent, or unbounded strings would make equality checks diverge.
pub fn is_canonical_route_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value == value.trim()
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-' | b':'))
}

pub fn validate_route_id(field: &str, value: &str) -> Result<()> {
    if is_canonical_route_id(value) {
        Ok(())
    } else {
        Err(AppError::Parse(format!(
            "{field} must be a canonical ASCII route id"
        )))
    }
}

fn validate_mobile_device_id(device_id: &str) -> Result<()> {
    if device_id.is_empty() || device_id.len() > 64 {
        return Err(AppError::Parse(
            "Mobile device_id must be 1..=64 characters".into(),
        ));
    }
    if !device_id
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.'))
    {
        return Err(AppError::Parse(
            "Mobile device_id may contain only ASCII letters, digits, '.', '-', '_'".into(),
        ));
    }
    Ok(())
}

fn validate_mobile_target(target: &str, kind: &CommandKind) -> Result<()> {
    let allowed = match kind {
        CommandKind::DialogueSendText => target == "engine.dialogue",
        CommandKind::SettingsRead => target == "runtime.elaina",
        // SettingsWrite is allowed for social-account audit/logging actions
        // dispatched from the connector sidecar.
        CommandKind::SettingsWrite => target == "runtime.elaina",
        CommandKind::Custom(kind) => {
            // coding_agent_* capabilities from mobile/social sources
            target.starts_with("capability.coding_agent_") && kind.starts_with("coding_agent_")
        }
        _ => false,
    };

    if allowed {
        Ok(())
    } else {
        Err(AppError::PermissionDenied(format!(
            "Mobile command target '{target}' with kind '{}' is not allowed",
            kind.as_wire()
        )))
    }
}

/// Validate that a SettingsWrite action from a mobile/social source is
/// restricted to social-account operations (audit, status, drafts).
pub fn validate_mobile_settings_write_action(action: &str) -> Result<()> {
    let allowed_actions = &[
        "save_connector_policy",
        "ingest_social_event",
        "create_social_draft",
        "approve_social_draft",
        "reject_social_draft",
        "send_approved_draft",
        "purge_social_inbox",
        "purge_social_drafts",
        "purge_social_audit",
        "update_connector_status",
        "delete_connector",
        "save_social_audit_entry",
    ];

    if allowed_actions.contains(&action) {
        Ok(())
    } else {
        Err(AppError::PermissionDenied(format!(
            "Social/mobile SettingsWrite action '{action}' is not in the allowed social-account action set"
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_and_result_carry_protocol_identity() {
        let command = AppCommand::new(
            "cmd_test",
            "ui.frontend",
            "engine.dialogue",
            CommandKind::DialogueSendText,
        )
        .with_correlation("turn_1")
        .with_causation("event_0");

        let result = CommandResult::accepted(&command);

        assert_eq!(command.protocol_version, "elaina.backend.v1.0");
        assert_eq!(command.correlation_id.as_deref(), Some("turn_1"));
        assert_eq!(command.causation_id.as_deref(), Some("event_0"));
        assert_eq!(result.protocol_version, "elaina.backend.v1.0");
        assert_eq!(result.status, OperationStatus::Accepted);
        assert_eq!(result.correlation_id.as_deref(), Some("turn_1"));
    }

    #[test]
    fn custom_command_kind_round_trips_as_wire_string() {
        let kind: CommandKind = serde_json::from_str("\"coding_agent_start_session\"").unwrap();
        assert_eq!(
            kind,
            CommandKind::Custom("coding_agent_start_session".into())
        );

        let serialized = serde_json::to_string(&kind).unwrap();
        assert_eq!(serialized, "\"coding_agent_start_session\"");
    }

    #[test]
    fn custom_command_kind_cannot_alias_reserved_wire_name() {
        assert!(CommandKind::Custom("weather_refresh".into())
            .validate_unambiguous()
            .is_ok());
        let error = CommandKind::Custom("camera_capture".into())
            .validate_unambiguous()
            .unwrap_err();
        assert!(matches!(error, AppError::PermissionDenied(_)));
    }

    #[test]
    fn mobile_envelope_builds_governed_coding_command() {
        let envelope = MobileCommandEnvelope {
            protocol_version: default_protocol_version(),
            id: Some("cmd_mobile_1".into()),
            auth_token: Some("phone-secret".into()),
            device_id: "phone.alpha".into(),
            target: "capability.coding_agent_send_message".into(),
            kind: CommandKind::Custom("coding_agent_send_message".into()),
            correlation_id: Some("mobile_turn_1".into()),
            causation_id: Some("evt_phone_tap".into()),
            approved_by: Some("user.local".into()),
            payload: serde_json::json!({
                "session_id": "cs_1",
                "adapter": "codex",
                "text": "continue"
            }),
        };

        let command = envelope.into_app_command_with_auth("phone-secret").unwrap();
        assert_eq!(command.id, "cmd_mobile_1");
        assert_eq!(command.source, "mobile.phone.alpha");
        assert_eq!(command.target, "capability.coding_agent_send_message");
        assert_eq!(command.correlation_id.as_deref(), Some("mobile_turn_1"));
        assert_eq!(command.causation_id.as_deref(), Some("evt_phone_tap"));
        assert_eq!(command.payload["requested_from"], "mobile");
        assert_eq!(command.payload["mobile_device_id"], "phone.alpha");
        assert_eq!(command.payload["approved_by"], "user.local");
        assert_eq!(command.payload["mobile_auth"]["authenticated"], true);
        assert_eq!(command.payload["mobile_auth"]["method"], "shared_token");
        assert!(command.payload.get("auth_token").is_none());
        assert!(!command.payload.to_string().contains("phone-secret"));
    }

    #[test]
    fn mobile_envelope_auth_rejects_missing_invalid_or_unconfigured_token() {
        let envelope = MobileCommandEnvelope {
            protocol_version: default_protocol_version(),
            id: Some("cmd_mobile_auth".into()),
            auth_token: Some("phone-secret".into()),
            device_id: "phone.alpha".into(),
            target: "runtime.elaina".into(),
            kind: CommandKind::SettingsRead,
            correlation_id: None,
            causation_id: None,
            approved_by: None,
            payload: serde_json::json!({ "scope": "coding_agent_sessions" }),
        };

        let missing = MobileCommandEnvelope {
            auth_token: None,
            ..envelope.clone()
        };
        let error = missing
            .into_app_command_with_auth("phone-secret")
            .unwrap_err();
        assert!(matches!(error, AppError::PermissionDenied(_)));

        let error = envelope
            .clone()
            .into_app_command_with_auth("different-secret")
            .unwrap_err();
        assert!(matches!(error, AppError::PermissionDenied(_)));

        let error = envelope.into_app_command_with_auth("  ").unwrap_err();
        assert!(matches!(error, AppError::PermissionDenied(_)));
    }

    #[test]
    fn mobile_envelope_allows_dialogue_intent_entrypoint() {
        let envelope = MobileCommandEnvelope {
            protocol_version: default_protocol_version(),
            id: None,
            auth_token: None,
            device_id: "phone-1".into(),
            target: "engine.dialogue".into(),
            kind: CommandKind::DialogueSendText,
            correlation_id: None,
            causation_id: None,
            approved_by: None,
            payload: serde_json::json!({ "text": "让 Codex 帮我修测试" }),
        };

        let command = envelope.into_app_command().unwrap();
        assert!(command.id.starts_with("cmd_mobile_"));
        assert!(command.correlation_id.unwrap().starts_with("mobile_"));
        assert_eq!(command.payload["requested_from"], "mobile");
    }

    #[test]
    fn mobile_envelope_allows_settings_read_status_entrypoint() {
        let envelope = MobileCommandEnvelope {
            protocol_version: default_protocol_version(),
            id: Some("cmd_mobile_read".into()),
            auth_token: None,
            device_id: "phone-1".into(),
            target: "runtime.elaina".into(),
            kind: CommandKind::SettingsRead,
            correlation_id: Some("mobile_read_1".into()),
            causation_id: None,
            approved_by: None,
            payload: serde_json::json!({ "scope": "coding_agent_sessions" }),
        };

        let command = envelope.into_app_command().unwrap();
        assert_eq!(command.source, "mobile.phone-1");
        assert_eq!(command.kind, CommandKind::SettingsRead);
        assert_eq!(command.payload["scope"], "coding_agent_sessions");
        assert_eq!(command.payload["requested_from"], "mobile");
    }

    #[test]
    fn mobile_envelope_rejects_unsupported_protocol_version() {
        let envelope = MobileCommandEnvelope {
            protocol_version: "elaina.backend.v0.9".into(),
            id: Some("cmd_bad_version".into()),
            auth_token: None,
            device_id: "phone-1".into(),
            target: "runtime.elaina".into(),
            kind: CommandKind::SettingsRead,
            correlation_id: None,
            causation_id: None,
            approved_by: None,
            payload: serde_json::json!({ "scope": "coding_agent_sessions" }),
        };

        let error = envelope.into_app_command().unwrap_err();
        assert!(matches!(error, AppError::Parse(_)));
    }

    #[test]
    fn mobile_envelope_rejects_remote_shell_shape() {
        let envelope = MobileCommandEnvelope {
            protocol_version: default_protocol_version(),
            id: Some("cmd_bad".into()),
            auth_token: None,
            device_id: "phone_alpha".into(),
            target: "shell.local".into(),
            kind: CommandKind::Custom("shell_exec".into()),
            correlation_id: None,
            causation_id: None,
            approved_by: None,
            payload: serde_json::json!({ "command": "git status" }),
        };

        let error = envelope.into_app_command().unwrap_err();
        assert!(matches!(error, AppError::PermissionDenied(_)));
    }

    #[test]
    fn mobile_envelope_rejects_unsafe_device_id() {
        let envelope = MobileCommandEnvelope {
            protocol_version: default_protocol_version(),
            id: Some("cmd_bad".into()),
            auth_token: None,
            device_id: "../phone".into(),
            target: "runtime.elaina".into(),
            kind: CommandKind::SettingsRead,
            correlation_id: None,
            causation_id: None,
            approved_by: None,
            payload: serde_json::json!({ "scope": "coding_agent_sessions" }),
        };

        let error = envelope.into_app_command().unwrap_err();
        assert!(matches!(error, AppError::Parse(_)));
    }
}
