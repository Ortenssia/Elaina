//! Durable ordinary-chat records. No provider, character, or Lumos dependency.
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChatPurpose {
    Chat,
    Translation,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChatModelRoute {
    pub provider: String,
    pub model: String,
    #[serde(
        default,
        alias = "thinkingMode",
        skip_serializing_if = "Option::is_none"
    )]
    pub thinking_mode: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct ChatSettings {
    pub models: Vec<ChatModelRoute>,
    pub system_prompt: String,
    pub max_context_messages: usize,
    pub source_language: String,
    pub target_language: String,
}
impl Default for ChatSettings {
    fn default() -> Self {
        Self {
            models: vec![],
            system_prompt: String::new(),
            max_context_messages: 40,
            source_language: "auto".into(),
            target_language: "zh".into(),
        }
    }
}

pub use crate::interface::stardust_resources::{
    CollectionRef, ResourceContextSnapshot, ResourceExcerpt, ResourceImageRef, ResourceRef,
};
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct TranslationLanguages {
    pub source_language: String,
    pub target_language: String,
}

/// Longest unsent draft a topic keeps, in characters.
pub const MAX_DRAFT_CHARS: usize = 65_536;
/// Answers one exchange may hold, comparisons and regenerations together.
pub const MAX_EXCHANGE_RESPONSES: usize = 16;

/// Error text for a response that a restart interrupted.
pub const RESTART_INTERRUPTED_MESSAGE: &str =
    "The application stopped before this response completed.";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChatResponseStatus {
    Queued,
    Running,
    Completed,
    Failed,
    Cancelled,
    Interrupted,
}
impl ChatResponseStatus {
    pub fn is_active(self) -> bool {
        matches!(self, Self::Queued | Self::Running)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ChatResponse {
    pub id: String,
    pub route: ChatModelRoute,
    pub status: ChatResponseStatus,
    pub text: String,
    #[serde(default)]
    pub error: Option<String>,
    pub seq: u64,
    /// The selected continuation; a response with continuations always has one.
    #[serde(default)]
    pub selected_exchange_id: Option<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ChatExchange {
    pub id: String,
    pub input: String,
    #[serde(default)]
    pub parent_response_id: Option<String>,
    #[serde(default)]
    pub context_snapshot: ResourceContextSnapshot,
    #[serde(default)]
    pub languages: Option<TranslationLanguages>,
    pub responses: Vec<ChatResponse>,
    #[serde(default)]
    pub selected_response_id: Option<String>,
    pub created_at: String,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ChatTopic {
    pub id: String,
    /// `workspaceId` is the name in the legacy `workbench.json` import input.
    #[serde(default = "default_assistant_id", alias = "workspaceId")]
    pub assistant_id: String,
    pub purpose: ChatPurpose,
    pub title: String,
    pub settings: ChatSettings,
    pub revision: u64,
    pub created_at: String,
    pub updated_at: String,
    /// Position among the pinned topics of its assistant and purpose; `None` when not pinned.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pinned_position: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opened_at: Option<String>,
    /// Unsent composer text; sending an exchange clears it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub draft: String,
    /// The first exchange of the active path; set whenever the topic has one.
    #[serde(default)]
    pub selected_root_id: Option<String>,
    /// Every exchange of every branch, oldest first.
    pub exchanges: Vec<ChatExchange>,
}
impl ChatTopic {
    /// The active path: the selected root exchange, then each selected
    /// response's selected continuation, until a pointer is empty.
    pub fn active_path(&self) -> Vec<&ChatExchange> {
        let by_id: HashMap<&str, &ChatExchange> =
            self.exchanges.iter().map(|exchange| (exchange.id.as_str(), exchange)).collect();
        let mut path = Vec::new();
        let mut next = self.selected_root_id.as_deref();
        // Stored pointers only reach later exchanges; the bound guards a corrupt cycle.
        while let Some(exchange) = next.and_then(|id| by_id.get(id)) {
            if path.len() == self.exchanges.len() {
                break;
            }
            path.push(*exchange);
            next = exchange
                .selected_response_id
                .as_deref()
                .and_then(|id| exchange.responses.iter().find(|response| response.id == id))
                .and_then(|response| response.selected_exchange_id.as_deref());
        }
        path
    }

    /// The conversation without local list state (pin position, last opening
    /// and the unsent draft), as exports carry it.
    pub fn record(&self) -> Self {
        Self {
            pinned_position: None,
            opened_at: None,
            draft: String::new(),
            ..self.clone()
        }
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ChatTopicSummary {
    pub id: String,
    #[serde(default = "default_assistant_id")]
    pub assistant_id: String,
    pub purpose: ChatPurpose,
    pub title: String,
    pub revision: u64,
    pub created_at: String,
    pub updated_at: String,
    #[serde(default)]
    pub pinned_position: Option<u32>,
    #[serde(default)]
    pub opened_at: Option<String>,
    pub exchange_count: usize,
    pub active_responses: usize,
}
impl From<&ChatTopic> for ChatTopicSummary {
    fn from(topic: &ChatTopic) -> Self {
        Self {
            id: topic.id.clone(),
            assistant_id: topic.assistant_id.clone(),
            purpose: topic.purpose,
            title: topic.title.clone(),
            revision: topic.revision,
            created_at: topic.created_at.clone(),
            updated_at: topic.updated_at.clone(),
            pinned_position: topic.pinned_position,
            opened_at: topic.opened_at.clone(),
            exchange_count: topic.exchanges.len(),
            active_responses: topic
                .exchanges
                .iter()
                .flat_map(|exchange| &exchange.responses)
                .filter(|response| response.status.is_active())
                .count(),
        }
    }
}
fn default_assistant_id() -> String {
    "default".into()
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ChatSendRequest {
    pub input: String,
    #[serde(default)]
    pub parent_response_id: Option<String>,
    /// Sends the input as a new sibling of this exchange (edit and resend);
    /// excludes `parent_response_id`.
    #[serde(default)]
    pub edit_exchange_id: Option<String>,
    pub models: Vec<ChatModelRoute>,
    #[serde(default)]
    pub attachment_refs: Vec<ResourceRef>,
    #[serde(default)]
    pub note_refs: Vec<ResourceRef>,
    #[serde(default)]
    pub knowledge_base_refs: Vec<CollectionRef>,
    #[serde(default)]
    pub languages: Option<TranslationLanguages>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ChatSendAccepted {
    pub topic_id: String,
    pub exchange_id: String,
    pub response_ids: Vec<String>,
    pub revision: u64,
    pub topic: ChatTopic,
}
