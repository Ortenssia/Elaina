use chrono::{DateTime, Utc};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;
use std::borrow::Cow;

use crate::interface::object::ObjectId;
use crate::interface::protocol::{
    default_protocol_version, CausationId, OperationStatus, ProtocolError,
};
use crate::{AppError, Result};

pub type CommandId = String;
pub type CorrelationId = String;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum CommandKind {
    DialogueSendText,
    DialogueSendAudio,
    DialogueInterrupt,
    SpeechSynthesize,
    SpeechTranscribe,
    SpeechInteractiveVoice,
    SpeechServiceStatus,
    SpeechProviderMatrix,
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
    RenderResourceRead,
    Custom(String),
}

impl CommandKind {
    pub fn from_wire(kind: &str) -> Self {
        match kind {
            "dialogue_send_text" => CommandKind::DialogueSendText,
            "dialogue_send_audio" => CommandKind::DialogueSendAudio,
            "dialogue_interrupt" => CommandKind::DialogueInterrupt,
            "speech_synthesize" => CommandKind::SpeechSynthesize,
            "speech_transcribe" => CommandKind::SpeechTranscribe,
            "speech_interactive_voice" => CommandKind::SpeechInteractiveVoice,
            "speech_service_status" => CommandKind::SpeechServiceStatus,
            "speech_provider_matrix" => CommandKind::SpeechProviderMatrix,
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
            "render_resource_read" => CommandKind::RenderResourceRead,
            other => CommandKind::Custom(other.to_string()),
        }
    }

    pub fn as_wire(&self) -> Cow<'_, str> {
        match self {
            CommandKind::DialogueSendText => Cow::Borrowed("dialogue_send_text"),
            CommandKind::DialogueSendAudio => Cow::Borrowed("dialogue_send_audio"),
            CommandKind::DialogueInterrupt => Cow::Borrowed("dialogue_interrupt"),
            CommandKind::SpeechSynthesize => Cow::Borrowed("speech_synthesize"),
            CommandKind::SpeechTranscribe => Cow::Borrowed("speech_transcribe"),
            CommandKind::SpeechInteractiveVoice => Cow::Borrowed("speech_interactive_voice"),
            CommandKind::SpeechServiceStatus => Cow::Borrowed("speech_service_status"),
            CommandKind::SpeechProviderMatrix => Cow::Borrowed("speech_provider_matrix"),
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
