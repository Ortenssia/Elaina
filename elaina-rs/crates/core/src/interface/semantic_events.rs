use crate::interface::LoreEntry;
use crate::interface::ParsedReply;
use crate::interface::PayloadSchemaRef;
use serde::{Deserialize, Serialize};

pub const SEMANTIC_EVENT_SCHEMA_VERSION: &str = "1.0";

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "event_type", content = "payload")]
#[serde(rename_all = "snake_case")]
pub enum SemanticEvent {
    MessageRawReceived {
        raw: String,
        correlation_id: String,
    },
    ReplyParsed {
        reply: ParsedReply,
        correlation_id: String,
    },
    WorldInfoInjected {
        entries: Vec<LoreEntry>,
        correlation_id: String,
    },
    ActionExtracted {
        actions: Vec<String>,
        correlation_id: String,
    },
    VoiceTextReady {
        text: String,
        mood: String,
        #[serde(default)]
        language: String,
        #[serde(default)]
        turn_id: String,
        correlation_id: String,
    },
    VoiceTextSkipped {
        reason: String,
        #[serde(default)]
        turn_id: String,
        correlation_id: String,
    },
    VoiceTextFailed {
        reason: String,
        #[serde(default)]
        turn_id: String,
        correlation_id: String,
    },
    ExpressionChanged {
        expression: String,
        mood: String,
        action: String,
        correlation_id: String,
    },
}

impl SemanticEvent {
    pub fn event_type(&self) -> &'static str {
        match self {
            SemanticEvent::MessageRawReceived { .. } => "MessageRawReceived",
            SemanticEvent::ReplyParsed { .. } => "ReplyParsed",
            SemanticEvent::WorldInfoInjected { .. } => "WorldInfoInjected",
            SemanticEvent::ActionExtracted { .. } => "ActionExtracted",
            SemanticEvent::VoiceTextReady { .. } => "VoiceTextReady",
            SemanticEvent::VoiceTextSkipped { .. } => "VoiceTextSkipped",
            SemanticEvent::VoiceTextFailed { .. } => "VoiceTextFailed",
            SemanticEvent::ExpressionChanged { .. } => "ExpressionChanged",
        }
    }

    pub fn schema_id(&self) -> &'static str {
        schema_id_for_event_type(self.event_type())
    }

    pub fn schema_ref(&self) -> PayloadSchemaRef {
        PayloadSchemaRef {
            id: self.schema_id().to_string(),
            version: SEMANTIC_EVENT_SCHEMA_VERSION.to_string(),
        }
    }
}

fn schema_id_for_event_type(event_type: &str) -> &'static str {
    match event_type {
        "MessageRawReceived" => "elaina.semantic.message_raw_received",
        "ReplyParsed" => "elaina.semantic.reply_parsed",
        "WorldInfoInjected" => "elaina.semantic.world_info_injected",
        "ActionExtracted" => "elaina.semantic.action_extracted",
        "VoiceTextReady" => "elaina.semantic.voice_text_ready",
        "VoiceTextSkipped" => "elaina.semantic.voice_text_skipped",
        "VoiceTextFailed" => "elaina.semantic.voice_text_failed",
        "ExpressionChanged" => "elaina.semantic.expression_changed",
        _ => "elaina.semantic.unknown",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semantic_event_instances_report_schema_refs() {
        let event = SemanticEvent::VoiceTextReady {
            text: "もちろんです。".to_string(),
            mood: "Proud".to_string(),
            language: "ja".to_string(),
            turn_id: "turn_schema".to_string(),
            correlation_id: "turn_schema".to_string(),
        };
        let schema = event.schema_ref();

        assert_eq!(event.event_type(), "VoiceTextReady");
        assert_eq!(schema.id, "elaina.semantic.voice_text_ready");
        assert_eq!(schema.version, SEMANTIC_EVENT_SCHEMA_VERSION);
    }

    #[test]
    fn every_semantic_event_type_has_a_known_schema_id() {
        for event_type in [
            "MessageRawReceived",
            "ReplyParsed",
            "WorldInfoInjected",
            "ActionExtracted",
            "VoiceTextReady",
            "VoiceTextSkipped",
            "VoiceTextFailed",
            "ExpressionChanged",
        ] {
            assert_ne!(schema_id_for_event_type(event_type), "elaina.semantic.unknown", "{event_type}");
        }
    }

}
