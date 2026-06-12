use crate::interface::LoreEntry;
use crate::interface::ParsedReply;
use crate::interface::PayloadSchemaRef;
use serde::{Deserialize, Serialize};

pub const SEMANTIC_EVENT_SCHEMA_VERSION: &str = "1.0";

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SemanticEventSchema {
    pub event_type: &'static str,
    pub schema_id: &'static str,
    pub schema_version: &'static str,
    pub required_fields: Vec<&'static str>,
}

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

pub fn v4_required_semantic_event_types() -> Vec<&'static str> {
    vec![
        "MessageRawReceived",
        "ReplyParsed",
        "WorldInfoInjected",
        "ActionExtracted",
        "VoiceTextReady",
    ]
}

pub fn semantic_event_schema_manifest() -> Vec<SemanticEventSchema> {
    vec![
        SemanticEventSchema {
            event_type: "MessageRawReceived",
            schema_id: "elaina.semantic.message_raw_received",
            schema_version: SEMANTIC_EVENT_SCHEMA_VERSION,
            required_fields: vec!["raw", "correlation_id"],
        },
        SemanticEventSchema {
            event_type: "ReplyParsed",
            schema_id: "elaina.semantic.reply_parsed",
            schema_version: SEMANTIC_EVENT_SCHEMA_VERSION,
            required_fields: vec!["reply", "correlation_id"],
        },
        SemanticEventSchema {
            event_type: "WorldInfoInjected",
            schema_id: "elaina.semantic.world_info_injected",
            schema_version: SEMANTIC_EVENT_SCHEMA_VERSION,
            required_fields: vec!["entries", "correlation_id"],
        },
        SemanticEventSchema {
            event_type: "ActionExtracted",
            schema_id: "elaina.semantic.action_extracted",
            schema_version: SEMANTIC_EVENT_SCHEMA_VERSION,
            required_fields: vec!["actions", "correlation_id"],
        },
        SemanticEventSchema {
            event_type: "VoiceTextReady",
            schema_id: "elaina.semantic.voice_text_ready",
            schema_version: SEMANTIC_EVENT_SCHEMA_VERSION,
            required_fields: vec!["text", "mood", "language", "turn_id", "correlation_id"],
        },
        SemanticEventSchema {
            event_type: "VoiceTextSkipped",
            schema_id: "elaina.semantic.voice_text_skipped",
            schema_version: SEMANTIC_EVENT_SCHEMA_VERSION,
            required_fields: vec!["reason", "turn_id", "correlation_id"],
        },
        SemanticEventSchema {
            event_type: "VoiceTextFailed",
            schema_id: "elaina.semantic.voice_text_failed",
            schema_version: SEMANTIC_EVENT_SCHEMA_VERSION,
            required_fields: vec!["reason", "turn_id", "correlation_id"],
        },
        SemanticEventSchema {
            event_type: "ExpressionChanged",
            schema_id: "elaina.semantic.expression_changed",
            schema_version: SEMANTIC_EVENT_SCHEMA_VERSION,
            required_fields: vec!["expression", "mood", "action", "correlation_id"],
        },
    ]
}

pub fn semantic_event_surface_is_v4_ready() -> bool {
    let manifest = semantic_event_schema_manifest();
    v4_required_semantic_event_types().iter().all(|event_type| {
        manifest.iter().any(|schema| {
            schema.event_type == *event_type
                && schema.schema_id == schema_id_for_event_type(event_type)
                && schema.schema_version == SEMANTIC_EVENT_SCHEMA_VERSION
                && schema.required_fields.contains(&"correlation_id")
        })
    })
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
    fn v4_required_semantic_events_have_schema_refs() {
        assert!(semantic_event_surface_is_v4_ready());

        let manifest = semantic_event_schema_manifest();
        for event_type in v4_required_semantic_event_types() {
            let schema = manifest
                .iter()
                .find(|schema| schema.event_type == event_type)
                .expect("required semantic event schema");
            assert!(schema.schema_id.starts_with("elaina.semantic."));
            assert_eq!(schema.schema_version, SEMANTIC_EVENT_SCHEMA_VERSION);
            assert!(schema.required_fields.contains(&"correlation_id"));
        }
    }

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
    fn voice_terminal_events_serialize_with_turn_identity() {
        for event in [
            SemanticEvent::VoiceTextSkipped {
                reason: "tts.voice_text.empty".to_string(),
                turn_id: "turn_terminal".to_string(),
                correlation_id: "turn_terminal".to_string(),
            },
            SemanticEvent::VoiceTextFailed {
                reason: "tts.voice_text.rewrite_timeout".to_string(),
                turn_id: "turn_terminal".to_string(),
                correlation_id: "turn_terminal".to_string(),
            },
        ] {
            let value = serde_json::to_value(event).expect("semantic event should serialize");
            assert_eq!(value["payload"]["turn_id"], "turn_terminal");
            assert_eq!(value["payload"]["correlation_id"], "turn_terminal");
            assert!(
                matches!(
                    value["event_type"].as_str(),
                    Some("voice_text_skipped" | "voice_text_failed")
                ),
                "unexpected terminal event type: {}",
                value["event_type"]
            );
        }
    }
}
