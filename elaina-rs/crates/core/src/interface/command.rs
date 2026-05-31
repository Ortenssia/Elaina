use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::interface::object::ObjectId;
use crate::interface::protocol::{
    default_protocol_version, CausationId, OperationStatus, ProtocolError,
};

pub type CommandId = String;
pub type CorrelationId = String;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommandKind {
    DialogueSendText,
    DialogueSendAudio,
    DialogueInterrupt,
    DialogueCustomAgent,
    SpeechSynthesize,
    SpeechTranscribe,
    SpeechInteractiveVoice,
    SpeechServiceStatus,
    SpeechServiceStart,
    SpeechServiceStartAll,
    SpeechServiceStop,
    SpeechServiceRestart,
    SpeechServiceLogs,
    SpeechServiceRecover,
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

        assert_eq!(command.protocol_version, "elaina.backend.v0.3");
        assert_eq!(command.correlation_id.as_deref(), Some("turn_1"));
        assert_eq!(command.causation_id.as_deref(), Some("event_0"));
        assert_eq!(result.protocol_version, "elaina.backend.v0.3");
        assert_eq!(result.status, OperationStatus::Accepted);
        assert_eq!(result.correlation_id.as_deref(), Some("turn_1"));
    }
}
