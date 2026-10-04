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

pub use crate::interface::stardust_resources::{
    CollectionRef, ResourceContextSnapshot, ResourceExcerpt, ResourceImageRef, ResourceRef,
};
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct TranslationLanguages {
    pub source_language: String,
    pub target_language: String,
}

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
    #[serde(default = "default_workspace_id")]
    pub workspace_id: String,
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
    #[serde(default = "default_workspace_id")]
    pub workspace_id: String,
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
            workspace_id: thread.workspace_id.clone(),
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
fn default_workspace_id() -> String {
    "default".into()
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
