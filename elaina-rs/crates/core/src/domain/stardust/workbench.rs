//! Durable ordinary-chat records. No provider, character, or Lumos dependency.
use serde::{Deserialize, Serialize};
use serde_json::Value;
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
    /// Built-in tools chat answers may call, by capability id.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tools: Vec<String>,
    /// The official DeepSeek route web search runs through.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub search_route: Option<ChatModelRoute>,
    /// Tool calls one answer may make before it must answer.
    #[serde(skip_serializing_if = "is_default_tool_calls")]
    pub max_tool_calls: u32,
}
/// Tool calls an answer may make unless its settings say otherwise.
pub const DEFAULT_TOOL_CALLS: u32 = 8;
/// Tools one answer may offer its model, the tool loop's bound.
pub const MAX_CHAT_TOOLS: usize = 16;
fn is_default_tool_calls(calls: &u32) -> bool {
    *calls == DEFAULT_TOOL_CALLS
}
impl Default for ChatSettings {
    fn default() -> Self {
        Self {
            models: vec![],
            system_prompt: String::new(),
            max_context_messages: 40,
            source_language: "auto".into(),
            target_language: "zh".into(),
            tools: vec![],
            search_route: None,
            max_tool_calls: DEFAULT_TOOL_CALLS,
        }
    }
}
impl ChatSettings {
    /// Tool choices: well-formed capability ids, each once and at most
    /// `MAX_CHAT_TOOLS`; a well-formed search route when web search is on;
    /// 1–32 calls per answer. Whether a tool is installed is checked when an
    /// assistant is saved and when an answer starts.
    pub fn validate_tools(&self) -> crate::Result<()> {
        use crate::interface::stardust_agent::WEB_SEARCH_TOOL;
        let well_formed = |id: &str| {
            id.len() <= 128
                && id.strip_prefix("capability.").is_some_and(|rest| !rest.is_empty())
                && id.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
        };
        let mut seen = std::collections::HashSet::new();
        if self.tools.len() > MAX_CHAT_TOOLS
            || self.tools.iter().any(|id| !well_formed(id) || !seen.insert(id))
            || !(1..=32).contains(&self.max_tool_calls)
        {
            return Err(crate::AppError::Config(
                "工具须为有效的能力标识且不重复，最多 16 个；每次回答最多调用 1～32 次".into(),
            ));
        }
        if let Some(route) = &self.search_route {
            super::workspaces::validate_models(std::slice::from_ref(route))?;
        }
        if self.tools.iter().any(|id| id == WEB_SEARCH_TOOL) && self.search_route.is_none() {
            return Err(crate::AppError::Config("联网搜索需要指定搜索模型".into()));
        }
        Ok(())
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
/// Hits one message search returns.
pub const MAX_SEARCH_HITS: usize = 50;
/// Characters of context a search snippet keeps before the first match, and in all.
const SNIPPET_BEFORE: usize = 30;
const SNIPPET_CHARS: usize = 120;

/// A message containing every term of a search.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ChatSearchHit {
    pub topic_id: String,
    pub topic_title: String,
    pub purpose: ChatPurpose,
    pub assistant_id: String,
    pub exchange_id: String,
    /// Set when the hit is an answer rather than an input.
    pub response_id: Option<String>,
    pub snippet: String,
    pub created_at: String,
}

/// About 120 characters of `text` from shortly before the first occurrence of
/// any term, case-insensitively, on one line, with "…" where it was cut.
pub fn search_snippet(text: &str, terms: &[String]) -> String {
    let fold = |character: char| character.to_lowercase().next().unwrap_or(character);
    let chars: Vec<char> = text.chars().collect();
    let folded: Vec<char> = chars.iter().copied().map(fold).collect();
    let first = terms
        .iter()
        .filter_map(|term| {
            let needle: Vec<char> = term.chars().map(fold).collect();
            (!needle.is_empty())
                .then(|| folded.windows(needle.len()).position(|window| window == needle.as_slice()))
                .flatten()
        })
        .min()
        .unwrap_or(0);
    let start = first.saturating_sub(SNIPPET_BEFORE);
    let end = (start + SNIPPET_CHARS).min(chars.len());
    let body = chars[start..end].iter().collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ");
    format!(
        "{}{body}{}",
        if start > 0 { "…" } else { "" },
        if end < chars.len() { "…" } else { "" }
    )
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
    /// The selected continuation; a response with continuations always has one.
    #[serde(default)]
    pub selected_exchange_id: Option<String>,
    /// Tokens the provider reported for this answer, if it reported any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage: Option<ChatTokenUsage>,
    /// The tools this answer called, in call order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tool_calls: Vec<ChatToolCall>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChatToolStatus {
    Running,
    /// Waiting for the user to allow or deny the call.
    PendingApproval,
    Completed,
    Failed,
    Denied,
    Cancelled,
    Interrupted,
}
impl ChatToolStatus {
    pub fn is_active(self) -> bool {
        matches!(self, Self::Running | Self::PendingApproval)
    }
}
/// One tool call an answer made.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ChatToolCall {
    pub id: String,
    /// The provider's id for the call.
    pub call_id: String,
    /// The capability the call named.
    pub name: String,
    /// The arguments as the model sent them (JSON text).
    pub arguments: String,
    pub status: ChatToolStatus,
    /// The tool's result once it ran.
    #[serde(default)]
    pub result: String,
    #[serde(default)]
    pub error: Option<String>,
    pub seq: u64,
    pub created_at: String,
}
/// Tokens a provider reported for one answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ChatTokenUsage {
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub total_tokens: u64,
}
impl ChatTokenUsage {
    /// Reads a usage report, OpenAI-style (`prompt_tokens`, `completion_tokens`)
    /// or native (`input_tokens`, `output_tokens`), over an earlier one: the
    /// fields a later report carries win. `None` until a report has a count.
    pub fn merged(previous: Option<Self>, report: &Value) -> Option<Self> {
        let count = |names: [&str; 2]| names.iter().find_map(|name| report.get(name).and_then(Value::as_u64));
        let input = count(["prompt_tokens", "input_tokens"]);
        let output = count(["completion_tokens", "output_tokens"]);
        if input.is_none() && output.is_none() {
            return previous;
        }
        let input = input.or(previous.map(|usage| usage.input_tokens)).unwrap_or(0);
        let output = output.or(previous.map(|usage| usage.output_tokens)).unwrap_or(0);
        let total = report
            .get("total_tokens")
            .and_then(Value::as_u64)
            .unwrap_or(input.saturating_add(output));
        Some(Self { input_tokens: input, output_tokens: output, total_tokens: total })
    }
    /// The usage of two requests together; `None` when neither reported.
    pub fn sum(first: Option<Self>, second: Option<Self>) -> Option<Self> {
        match (first, second) {
            (Some(a), Some(b)) => Some(Self {
                input_tokens: a.input_tokens.saturating_add(b.input_tokens),
                output_tokens: a.output_tokens.saturating_add(b.output_tokens),
                total_tokens: a.total_tokens.saturating_add(b.total_tokens),
            }),
            (usage, None) | (None, usage) => usage,
        }
    }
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
    /// The tools this turn's answers may call, when the user narrowed them;
    /// absent offers every tool the topic admits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tools: Option<Vec<String>>,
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
    /// Narrows this turn to some of the topic's tools; empty offers none.
    #[serde(default)]
    pub tools: Option<Vec<String>>,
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

#[cfg(test)]
mod tests {
    use super::{search_snippet, ChatTokenUsage};
    use serde_json::json;

    #[test]
    fn usage_reads_both_report_shapes_and_later_fields_win() {
        let usage = |input, output, total| ChatTokenUsage { input_tokens: input, output_tokens: output, total_tokens: total };
        assert_eq!(ChatTokenUsage::merged(None, &json!({"total_tokens": 9})), None);
        let openai = ChatTokenUsage::merged(None, &json!({"prompt_tokens": 7, "completion_tokens": 3, "total_tokens": 12}));
        assert_eq!(openai, Some(usage(7, 3, 12)));
        let started = ChatTokenUsage::merged(None, &json!({"input_tokens": 20, "output_tokens": 1}));
        assert_eq!(started, Some(usage(20, 1, 21)));
        assert_eq!(ChatTokenUsage::merged(started, &json!({"output_tokens": 40})), Some(usage(20, 40, 60)));
        assert_eq!(ChatTokenUsage::merged(openai, &json!({})), openai);
    }

    #[test]
    fn snippets_start_shortly_before_the_first_match_on_one_line() {
        let terms = |items: &[&str]| items.iter().map(|item| item.to_string()).collect::<Vec<_>>();
        assert_eq!(search_snippet("short\ntext", &terms(&["TEXT"])), "short text");
        let long = format!("{}needle{}", "a".repeat(100), "b".repeat(100));
        let snippet = search_snippet(&long, &terms(&["NEEDLE"]));
        assert!(snippet.starts_with('…') && snippet.ends_with('…'));
        assert_eq!(snippet.chars().count(), 122);
        assert_eq!(snippet.find("needle"), Some('…'.len_utf8() + 30));
        // The earliest of several terms leads; a missing term falls back to the start.
        assert!(search_snippet(&long, &terms(&["bbb", "needle"])).contains("needle"));
        assert_eq!(search_snippet("跳过围栏", &terms(&["围栏", "缺失"])), "跳过围栏");
    }
}

