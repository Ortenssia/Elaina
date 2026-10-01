//! Durable ordinary-chat records. No provider, character, or Lumos dependency.
use serde::{Deserialize, Serialize};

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
pub struct ChatThreadSettings {
    pub models: Vec<ChatModelRoute>,
    pub system_prompt: String,
    pub max_context_messages: usize,
    pub source_language: String,
    pub target_language: String,
}
impl Default for ChatThreadSettings {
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ResourceRef {
    pub id: String,
    pub revision: u64,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct CollectionRef {
    pub id: String,
    #[serde(default)]
    pub expected_revision: Option<u64>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ResourceExcerpt {
    pub citation_id: String,
    pub source: ResourceRef,
    pub display_name: String,
    pub text: String,
    pub content_hash: String,
    #[serde(default)]
    pub page: Option<u32>,
    #[serde(default)]
    pub collection_id: Option<String>,
}
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct ResourceContextSnapshot {
    pub resources: Vec<ResourceRef>,
    pub collections: Vec<CollectionRef>,
    pub excerpts: Vec<ResourceExcerpt>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct TranslationLanguages {
    pub source_language: String,
    pub target_language: String,
}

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
pub struct ChatThread {
    pub id: String,
    pub purpose: ChatPurpose,
    pub title: String,
    pub settings: ChatThreadSettings,
    pub revision: u64,
    pub created_at: String,
    pub updated_at: String,
    pub exchanges: Vec<ChatExchange>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ChatThreadSummary {
    pub id: String,
    pub purpose: ChatPurpose,
    pub title: String,
    pub revision: u64,
    pub created_at: String,
    pub updated_at: String,
    pub exchange_count: usize,
    pub active_responses: usize,
}
impl From<&ChatThread> for ChatThreadSummary {
    fn from(thread: &ChatThread) -> Self {
        Self {
            id: thread.id.clone(),
            purpose: thread.purpose,
            title: thread.title.clone(),
            revision: thread.revision,
            created_at: thread.created_at.clone(),
            updated_at: thread.updated_at.clone(),
            exchange_count: thread.exchanges.len(),
            active_responses: thread
                .exchanges
                .iter()
                .flat_map(|exchange| &exchange.responses)
                .filter(|response| response.status.is_active())
                .count(),
        }
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ChatSendRequest {
    pub input: String,
    #[serde(default)]
    pub parent_response_id: Option<String>,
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
    pub thread_id: String,
    pub exchange_id: String,
    pub response_ids: Vec<String>,
    pub revision: u64,
    pub thread: ChatThread,
}
