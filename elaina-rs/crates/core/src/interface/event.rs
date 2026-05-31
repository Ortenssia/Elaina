use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::interface::command::CorrelationId;
use crate::interface::object::ObjectId;
use crate::interface::protocol::{
    default_protocol_version, CausationId, OperationStatus, ProtocolError,
};

pub type EventId = String;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventKind {
    ObjectCreated,
    ObjectUpdated,
    ObjectRemoved,
    InputReceived,
    OutputStarted,
    OutputDelta,
    OutputFinished,
    OutputFailed,
    CapabilityStarted,
    CapabilityFinished,
    CapabilityFailed,
    SecurityAudit,
    RenderRegionUpdated,
    RenderHitChanged,
    StateChanged,
    Custom(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ObjectEvent {
    #[serde(default = "default_protocol_version")]
    pub protocol_version: String,
    pub id: EventId,
    pub source: ObjectId,
    #[serde(default)]
    pub target: Option<ObjectId>,
    pub kind: EventKind,
    #[serde(default)]
    pub correlation_id: Option<CorrelationId>,
    #[serde(default)]
    pub causation_id: Option<CausationId>,
    #[serde(default)]
    pub status: Option<OperationStatus>,
    #[serde(default)]
    pub payload: Value,
    #[serde(default)]
    pub error: Option<ProtocolError>,
    pub timestamp: DateTime<Utc>,
}

impl ObjectEvent {
    pub fn new(id: impl Into<EventId>, source: impl Into<ObjectId>, kind: EventKind) -> Self {
        Self {
            protocol_version: default_protocol_version(),
            id: id.into(),
            source: source.into(),
            target: None,
            kind,
            correlation_id: None,
            causation_id: None,
            status: None,
            payload: Value::Null,
            error: None,
            timestamp: Utc::now(),
        }
    }

    pub fn with_target(mut self, target: impl Into<ObjectId>) -> Self {
        self.target = Some(target.into());
        self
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

    pub fn with_status(mut self, status: OperationStatus) -> Self {
        self.status = Some(status);
        self
    }

    pub fn with_error(mut self, error: ProtocolError) -> Self {
        self.error = Some(error);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn object_event_is_versioned_and_can_track_lifecycle() {
        let event = ObjectEvent::new("evt_1", "engine.dialogue", EventKind::OutputStarted)
            .with_target("ui.frontend")
            .with_correlation("turn_1")
            .with_causation("cmd_1")
            .with_status(OperationStatus::Started);

        assert_eq!(event.protocol_version, "elaina.backend.v1.0");
        assert_eq!(event.target.as_deref(), Some("ui.frontend"));
        assert_eq!(event.correlation_id.as_deref(), Some("turn_1"));
        assert_eq!(event.causation_id.as_deref(), Some("cmd_1"));
        assert_eq!(event.status, Some(OperationStatus::Started));
    }
}
