use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::atomic::{AtomicU64, Ordering};

pub const BACKEND_PROTOCOL_VERSION: &str = "elaina.backend.v1.0";
pub const OBJECT_EVENT_CHANNEL: &str = "object-event";
pub const LEGACY_DIALOGUE_EVENT_CHANNEL: &str = "dialogue-event";
pub const LEGACY_MULTIMODAL_EVENT_CHANNEL: &str = "multimodal-event";
pub const LEGACY_UI_EVENT_CHANNEL: &str = "ui-event";

pub type TraceId = String;
pub type CausationId = String;
pub type SchemaId = String;

static PROTOCOL_ID_COUNTER: AtomicU64 = AtomicU64::new(1);

pub fn default_protocol_version() -> String {
    BACKEND_PROTOCOL_VERSION.into()
}

pub fn new_protocol_id(prefix: &str) -> String {
    let millis = Utc::now().timestamp_millis();
    let seq = PROTOCOL_ID_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("{prefix}_{millis}_{seq}")
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OperationStatus {
    Accepted,
    Started,
    Delta,
    Finished,
    Failed,
    Cancelled,
}

impl OperationStatus {
    pub fn is_terminal(&self) -> bool {
        matches!(
            self,
            OperationStatus::Finished | OperationStatus::Failed | OperationStatus::Cancelled
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProtocolErrorKind {
    BadRequest,
    Unauthorized,
    PermissionDenied,
    NotFound,
    Conflict,
    Unsupported,
    Cancelled,
    Timeout,
    ProviderUnavailable,
    Internal,
    Custom(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProtocolError {
    pub kind: ProtocolErrorKind,
    pub code: String,
    pub message: String,
    #[serde(default)]
    pub retryable: bool,
    #[serde(default)]
    pub details: Value,
}

impl ProtocolError {
    pub fn new(
        kind: ProtocolErrorKind,
        code: impl Into<String>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            kind,
            code: code.into(),
            message: message.into(),
            retryable: false,
            details: Value::Null,
        }
    }

    pub fn retryable(mut self, retryable: bool) -> Self {
        self.retryable = retryable;
        self
    }

    pub fn with_details(mut self, details: Value) -> Self {
        self.details = details;
        self
    }
}

impl From<&crate::AppError> for ProtocolError {
    fn from(error: &crate::AppError) -> Self {
        match error {
            crate::AppError::NotFound(message) => {
                ProtocolError::new(ProtocolErrorKind::NotFound, "object.not_found", message)
            }
            crate::AppError::Unsupported(message) => ProtocolError::new(
                ProtocolErrorKind::Unsupported,
                "command.unsupported",
                message,
            ),
            crate::AppError::Api(message) => ProtocolError::new(
                ProtocolErrorKind::ProviderUnavailable,
                "provider.request_failed",
                message,
            )
            .retryable(true),
            crate::AppError::Config(message) => {
                ProtocolError::new(ProtocolErrorKind::BadRequest, "config.invalid", message)
            }
            crate::AppError::Parse(message) => ProtocolError::new(
                ProtocolErrorKind::BadRequest,
                "payload.parse_failed",
                message,
            ),
            crate::AppError::Database(error) => ProtocolError::new(
                ProtocolErrorKind::Internal,
                "database.error",
                error.to_string(),
            ),
            crate::AppError::Io(error) => {
                ProtocolError::new(ProtocolErrorKind::Internal, "io.error", error.to_string())
            }
            crate::AppError::PermissionDenied(message) => ProtocolError::new(
                ProtocolErrorKind::PermissionDenied,
                "security.permission_denied",
                message,
            ),
            crate::AppError::Conflict {
                code,
                message,
                details,
            } => ProtocolError::new(ProtocolErrorKind::Conflict, code, message)
                .with_details(details.clone()),
            crate::AppError::Other(message) => {
                ProtocolError::new(ProtocolErrorKind::Internal, "internal.error", message)
            }
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PayloadSchemaRef {
    pub id: SchemaId,
    pub version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProtocolAudit {
    pub protocol_version: String,
    pub checked_at: DateTime<Utc>,
    pub legacy_event_channels_allowed: bool,
}

impl ProtocolAudit {
    pub fn current() -> Self {
        Self {
            protocol_version: BACKEND_PROTOCOL_VERSION.into(),
            checked_at: Utc::now(),
            legacy_event_channels_allowed: true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn operation_status_marks_only_terminal_states() {
        assert!(OperationStatus::Finished.is_terminal());
        assert!(OperationStatus::Failed.is_terminal());
        assert!(OperationStatus::Cancelled.is_terminal());
        assert!(!OperationStatus::Started.is_terminal());
        assert!(!OperationStatus::Delta.is_terminal());
    }

    #[test]
    fn protocol_version_is_stable() {
        assert_eq!(default_protocol_version(), "elaina.backend.v1.0");
    }

    #[test]
    fn generated_protocol_ids_are_prefixed_and_unique() {
        let first = new_protocol_id("evt");
        let second = new_protocol_id("evt");

        assert!(first.starts_with("evt_"));
        assert!(second.starts_with("evt_"));
        assert_ne!(first, second);
    }
}
