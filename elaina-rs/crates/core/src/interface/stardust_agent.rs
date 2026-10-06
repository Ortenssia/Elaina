//! Owner-neutral Stardust Agent contracts. Authority is derived by the host.
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The built-in tool that needs an explicit search route.
pub const WEB_SEARCH_TOOL: &str = "capability.stardust_web_search";
pub const AGENT_TOOL_IDS: [&str; 6] = [
    "capability.stardust_time",
    "capability.stardust_list_sources",
    "capability.stardust_read_source",
    "capability.stardust_search_knowledge",
    "capability.stardust_read_webpage",
    WEB_SEARCH_TOOL,
];
pub const MAX_AGENT_OUTPUT: usize = 64 * 1024;
pub const MAX_AGENT_ARGUMENTS: usize = 16 * 1024;
pub const MAX_AGENT_RECEIPT: usize = 64 * 1024;
pub const MAX_AGENT_TRANSCRIPT: usize = 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct AgentModelRoute {
    pub provider: String,
    pub model: String,
    #[serde(default)]
    pub thinking_mode: Option<String>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct AgentAssistantDraft {
    pub name: String,
    pub system_prompt: String,
    pub route: AgentModelRoute,
    #[serde(default)]
    pub search_route: Option<AgentModelRoute>,
    #[serde(default)]
    pub tools: Vec<String>,
    #[serde(default = "default_iterations")]
    pub max_iterations: u32,
    #[serde(default = "default_context")]
    pub max_context_messages: usize,
}
fn default_iterations() -> u32 {
    8
}
fn default_context() -> usize {
    40
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct AgentAssistant {
    pub id: String,
    pub revision: u64,
    pub name: String,
    pub system_prompt: String,
    pub route: AgentModelRoute,
    pub search_route: Option<AgentModelRoute>,
    pub tools: Vec<String>,
    pub max_iterations: u32,
    pub max_context_messages: usize,
    pub created_at: String,
    pub updated_at: String,
}
impl AgentAssistant {
    pub fn draft(&self) -> AgentAssistantDraft {
        AgentAssistantDraft {
            name: self.name.clone(),
            system_prompt: self.system_prompt.clone(),
            route: self.route.clone(),
            search_route: self.search_route.clone(),
            tools: self.tools.clone(),
            max_iterations: self.max_iterations,
            max_context_messages: self.max_context_messages,
        }
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct AgentStartRequest {
    pub assistant_id: String,
    pub expected_revision: u64,
    pub prompt: String,
    pub route: AgentModelRoute,
    pub tools: Vec<String>,
    #[serde(default)]
    pub parent_id: Option<String>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentTaskStatus {
    Queued,
    Running,
    Completed,
    Failed,
    Cancelled,
    Interrupted,
    NeedsInput,
    PendingApproval,
    UnknownOutcome,
    BudgetExhausted,
}
impl AgentTaskStatus {
    pub fn is_active(self) -> bool {
        matches!(self, Self::Queued | Self::Running)
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentToolStatus {
    Proposed,
    Running,
    Succeeded,
    Failed,
    NeedsInput,
    PendingApproval,
    UnknownOutcome,
    NotExecuted,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct AgentToolRecord {
    pub call_id: String,
    pub tool: String,
    pub arguments: String,
    pub sequence: u64,
    pub status: AgentToolStatus,
    pub output: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct AgentTask {
    pub id: String,
    pub assistant_id: String,
    pub assistant_revision: u64,
    pub assistant: AgentAssistant,
    pub route: AgentModelRoute,
    pub tools: Vec<String>,
    pub parent_id: Option<String>,
    pub prompt: String,
    pub status: AgentTaskStatus,
    pub seq: u64,
    pub revision: u64,
    pub output: String,
    pub error: Option<String>,
    pub tool_records: Vec<AgentToolRecord>,
    pub created_at: String,
    pub updated_at: String,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct AgentToolInfo {
    pub id: String,
    pub name: String,
    pub description: String,
    pub requires_search_route: bool,
}
/// Constructed only by the owned service after a durable attempt and live
/// assistant intersection check. It contains no caller-supplied principal.
#[derive(Debug, Clone)]
pub struct AgentToolInvocation {
    pub task_id: String,
    pub assistant: AgentAssistant,
    pub route: AgentModelRoute,
    pub admitted_tools: Vec<String>,
    pub call_id: String,
    pub tool: String,
    pub arguments: Value,
}
