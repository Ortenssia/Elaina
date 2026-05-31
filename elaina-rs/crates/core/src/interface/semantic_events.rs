use crate::database::models::LoreEntry;
use crate::service::dialogue::reply_pipeline::ParsedReply;
use serde::{Deserialize, Serialize};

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
        correlation_id: String,
    },
    ExpressionChanged {
        expression: String,
        mood: String,
        action: String,
        correlation_id: String,
    },
}
