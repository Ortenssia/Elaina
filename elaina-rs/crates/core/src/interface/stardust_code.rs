//! Stardust-owned coding contracts. Credentials and live process handles are not wire data.

use std::any::Any;
use std::sync::Arc;

use futures::future::BoxFuture;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::Result;

pub const MAX_CODE_PROMPT_CHARS: usize = 12_000;
pub const MAX_CODE_OUTPUT_BYTES: usize = 128 * 1024;
pub const MAX_CODE_ARGUMENT_BYTES: usize = 16 * 1024;
pub const MAX_CODE_TOOL_OUTPUT_BYTES: usize = 64 * 1024;
pub const MAX_CODE_TOOL_AGGREGATE_BYTES: usize = 256 * 1024;
pub const MAX_CODE_TOOLS: usize = 64;
pub const MAX_CODE_TURNS: usize = 64;
pub const MAX_CODE_HISTORY_ENTRIES: usize = 2048;
pub const MAX_CODE_HISTORY_BYTES: usize = 2 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CodeModelRoute {
    pub provider: String,
    pub model: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CodeHarnessKind {
    PiRpc,
    DeepseekAcp,
    CustomAcp,
}

impl CodeHarnessKind {
    pub fn plugin_id(self) -> &'static str {
        match self {
            Self::PiRpc => "pi",
            Self::DeepseekAcp => "deepseek-harness",
            Self::CustomAcp => "",
        }
    }
    pub fn package(self) -> &'static str {
        match self {
            Self::PiRpc => "@earendil-works/pi-coding-agent",
            Self::DeepseekAcp => "@deepseek-ai/dsh",
            Self::CustomAcp => "",
        }
    }
    pub fn version(self) -> &'static str {
        match self {
            Self::PiRpc => "1.0.0",
            Self::DeepseekAcp => "0.2.0-rc.2",
            Self::CustomAcp => "",
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::PiRpc => "Pi",
            Self::DeepseekAcp => "DeepSeek Harness",
            Self::CustomAcp => "Custom ACP",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CodePluginCatalogEntry {
    pub kind: CodeHarnessKind,
    pub id: String,
    pub name: String,
    pub package: String,
    pub version: String,
    pub minimum_node_version: String,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CodeCustomLaunch {
    pub executable: String,
    pub args: Vec<String>,
    pub credential_environment_key: Option<String>,
    pub endpoint_environment_key: Option<String>,
    pub model_option_value: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CodeRuntimeSelection {
    pub node_executable: Option<String>,
    pub npm_executable: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CodeRuntimeDiscovery {
    pub ready: bool,
    pub node_executable: Option<String>,
    pub npm_executable: Option<String>,
    pub node_version: Option<String>,
    pub npm_version: Option<String>,
    pub diagnostic: Option<String>,
}

fn default_turn_timeout() -> u64 {
    900
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CodePluginConfig {
    pub default_route: Option<CodeModelRoute>,
    pub default_reasoning: Option<String>,
    #[serde(default)]
    pub project_resources: bool,
    #[serde(default)]
    pub inherited_environment_keys: Vec<String>,
    #[serde(default = "default_turn_timeout")]
    pub turn_timeout_seconds: u64,
}
impl Default for CodePluginConfig {
    fn default() -> Self {
        Self {
            default_route: None,
            default_reasoning: None,
            project_resources: false,
            inherited_environment_keys: vec![],
            turn_timeout_seconds: default_turn_timeout(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CodeInstallationStatus {
    Installing,
    Ready,
    Failed,
    Removing,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CodeInstalledRuntime {
    pub node_executable: String,
    pub npm_executable: String,
    pub entrypoint: String,
    pub installation_root: String,
    pub package_version: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CodeConfigChoice {
    pub value: String,
    pub name: String,
    pub group: Option<String>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CodeConfigOption {
    pub id: String,
    pub name: String,
    pub category: Option<String>,
    pub current_value: String,
    pub options: Vec<CodeConfigChoice>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CodeProbeReport {
    pub ready: bool,
    pub node_version: Option<String>,
    pub package_version: Option<String>,
    pub protocol: String,
    pub capabilities: Vec<String>,
    pub permission_mode: String,
    pub diagnostic: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CodePlugin {
    pub id: String,
    pub kind: CodeHarnessKind,
    pub name: String,
    pub enabled: bool,
    pub installation_status: CodeInstallationStatus,
    pub revision: u64,
    pub config: CodePluginConfig,
    pub installation: Option<CodeInstalledRuntime>,
    pub custom_launch: Option<CodeCustomLaunch>,
    pub probe: Option<CodeProbeReport>,
    pub error: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

fn required_option<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>>(
    deserializer: D,
) -> std::result::Result<Option<T>, D::Error> {
    Option::<T>::deserialize(deserializer)
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CodeInstallRequest {
    pub kind: CodeHarnessKind,
    #[serde(deserialize_with = "required_option")]
    pub expected_revision: Option<u64>,
    #[serde(default)]
    pub runtime: CodeRuntimeSelection,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CodePluginSaveRequest {
    pub plugin_id: String,
    pub expected_revision: u64,
    pub enabled: bool,
    pub config: CodePluginConfig,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CodeCustomRegisterRequest {
    pub id: String,
    pub name: String,
    #[serde(deserialize_with = "required_option")]
    pub expected_revision: Option<u64>,
    pub launch: CodeCustomLaunch,
    #[serde(default)]
    pub config: CodePluginConfig,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CodeWorkspaceStatus {
    Preparing,
    Ready,
    Failed,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CodeWorkspacePrepareRequest {
    pub name: String,
    pub source_root: String,
    pub base_ref: Option<String>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CodePreparedWorkspace {
    pub source_root: String,
    pub worktree_path: String,
    pub branch: String,
    pub base_ref: String,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CodeWorkspace {
    pub id: String,
    pub revision: u64,
    pub name: String,
    pub source_root: String,
    pub base_ref: Option<String>,
    pub status: CodeWorkspaceStatus,
    pub prepared: Option<CodePreparedWorkspace>,
    pub error: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CodeSessionStatus {
    Planned,
    Starting,
    Ready,
    Running,
    WaitingPermission,
    Stopping,
    Stopped,
    Failed,
    Interrupted,
}
impl CodeSessionStatus {
    pub fn active(self) -> bool {
        matches!(
            self,
            Self::Starting | Self::Ready | Self::Running | Self::WaitingPermission | Self::Stopping
        )
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CodeTurnStatus {
    Queued,
    Running,
    Completed,
    Failed,
    Cancelled,
    Interrupted,
}
impl CodeTurnStatus {
    pub fn active(self) -> bool {
        matches!(self, Self::Queued | Self::Running)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CodeToolStatus {
    Proposed,
    Running,
    Succeeded,
    Failed,
    UnknownOutcome,
    NotExecuted,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CodeToolRecord {
    pub call_id: String,
    pub tool: String,
    pub arguments: String,
    pub sequence: u64,
    pub status: CodeToolStatus,
    pub output: String,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum CodeNativeRequestId {
    String(String),
    Integer(i64),
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CodePermissionOption {
    pub id: String,
    pub name: String,
    pub kind: String,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CodePermissionStatus {
    Pending,
    Consumed,
    DeliveryFailed,
    Cancelled,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CodePermissionTicket {
    pub id: String,
    pub revision: u64,
    pub session_id: String,
    pub turn_id: String,
    pub process_generation: String,
    pub request_id: CodeNativeRequestId,
    pub call_id: String,
    pub description: String,
    pub options: Vec<CodePermissionOption>,
    pub status: CodePermissionStatus,
    pub selected_option: Option<String>,
    pub created_at: String,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CodeTurn {
    pub id: String,
    pub prompt: String,
    pub route: CodeModelRoute,
    pub reasoning: Option<String>,
    pub status: CodeTurnStatus,
    pub output: String,
    pub tool_records: Vec<CodeToolRecord>,
    pub permissions: Vec<CodePermissionTicket>,
    pub stop_reason: Option<String>,
    pub error: Option<String>,
    pub seq: u64,
    pub revision: u64,
    pub created_at: String,
    pub updated_at: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CodeStartRequest {
    pub plugin_id: String,
    pub expected_plugin_revision: u64,
    pub workspace_id: String,
    pub expected_workspace_revision: u64,
    pub route: CodeModelRoute,
    pub reasoning: Option<String>,
    pub prompt: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CodeSendRequest {
    pub session_id: String,
    pub expected_revision: u64,
    pub route: CodeModelRoute,
    pub reasoning: Option<String>,
    pub prompt: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CodePermissionAnswer {
    pub session_id: String,
    pub permission_id: String,
    pub expected_revision: u64,
    pub option_id: String,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CodeSession {
    pub id: String,
    pub title: String,
    pub plugin: CodePlugin,
    pub workspace: CodeWorkspace,
    pub route: CodeModelRoute,
    pub reasoning: Option<String>,
    pub status: CodeSessionStatus,
    pub seq: u64,
    pub revision: u64,
    pub native_session_id: Option<String>,
    pub process_generation: Option<String>,
    pub current_turn_id: Option<String>,
    pub config_options: Vec<CodeConfigOption>,
    pub turns: Vec<CodeTurn>,
    pub error: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CodeSessionSummary {
    pub id: String,
    pub title: String,
    pub plugin_id: String,
    pub workspace_id: String,
    pub route: CodeModelRoute,
    pub status: CodeSessionStatus,
    pub seq: u64,
    pub revision: u64,
    pub current_turn_id: Option<String>,
    pub turn_count: usize,
    pub error: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CodeHistoryEntry {
    pub seq: u64,
    pub turn_id: Option<String>,
    pub kind: String,
    pub payload: Value,
    pub timestamp: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CodeHistoryPage {
    pub entries: Vec<CodeHistoryEntry>,
    pub next_seq: Option<u64>,
}

/// Opaque immutable infrastructure snapshot. It must not implement Serialize or expose secrets.
pub trait CodeCapturedConnection: Send + Sync {
    fn same_connection(&self, other: &dyn CodeCapturedConnection) -> bool;
    fn as_any(&self) -> &dyn Any;
}

#[derive(Clone)]
pub struct CodeHarnessLaunch {
    pub session_id: String,
    pub plugin: CodePlugin,
    pub workspace: CodePreparedWorkspace,
    pub route: CodeModelRoute,
    pub reasoning: Option<String>,
    pub native_session_id: Option<String>,
}
#[derive(Clone, Debug)]
pub struct CodeHarnessIdentity {
    pub native_session_id: String,
    pub process_generation: String,
    pub config_options: Vec<CodeConfigOption>,
    pub permission_mode: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind", deny_unknown_fields)]
pub enum CodeHarnessEventKind {
    Text {
        delta: String,
    },
    ToolProposal {
        call_id: String,
        tool: String,
        arguments: String,
    },
    ToolAttempt {
        call_id: String,
    },
    ToolReceipt {
        call_id: String,
        status: CodeToolStatus,
        output: String,
    },
    Permission {
        request_id: CodeNativeRequestId,
        call_id: String,
        description: String,
        options: Vec<CodePermissionOption>,
    },
    Config {
        options: Vec<CodeConfigOption>,
    },
    Diagnostic {
        message: String,
    },
    ProcessExit {
        exit_code: Option<i32>,
        message: String,
    },
}
#[derive(Clone, Debug)]
pub struct CodeHarnessEvent {
    pub turn_id: Option<String>,
    pub event: CodeHarnessEventKind,
}
#[derive(Clone, Debug)]
pub struct CodeHarnessTurnResult {
    pub status: CodeTurnStatus,
    pub stop_reason: Option<String>,
    pub error: Option<String>,
}
pub type CodeHarnessObserver =
    Arc<dyn Fn(CodeHarnessEvent) -> BoxFuture<'static, Result<()>> + Send + Sync>;

pub trait CodeHarnessConnection: Send + Sync {
    fn identity(&self) -> CodeHarnessIdentity;
    fn prompt<'a>(
        &'a self,
        turn_id: &'a str,
        prompt: &'a str,
    ) -> BoxFuture<'a, Result<CodeHarnessTurnResult>>;
    fn cancel_turn<'a>(&'a self, turn_id: &'a str) -> BoxFuture<'a, Result<()>>;
    fn answer_permission<'a>(
        &'a self,
        request_id: &'a CodeNativeRequestId,
        option_id: &'a str,
    ) -> BoxFuture<'a, Result<()>>;
    fn close<'a>(&'a self) -> BoxFuture<'a, Result<()>>;
}
pub trait CodeHarnessPort: Send + Sync {
    fn discover_runtime<'a>(
        &'a self,
        selection: &'a CodeRuntimeSelection,
    ) -> BoxFuture<'a, Result<CodeRuntimeDiscovery>>;
    fn install<'a>(
        &'a self,
        request: &'a CodeInstallRequest,
    ) -> BoxFuture<'a, Result<CodeInstalledRuntime>>;
    fn probe<'a>(&'a self, plugin: &'a CodePlugin) -> BoxFuture<'a, Result<CodeProbeReport>>;
    fn remove<'a>(&'a self, plugin: &'a CodePlugin) -> BoxFuture<'a, Result<()>>;
    fn prepare_workspace<'a>(
        &'a self,
        workspace_id: &'a str,
        request: &'a CodeWorkspacePrepareRequest,
    ) -> BoxFuture<'a, Result<CodePreparedWorkspace>>;
    fn capture_connection(&self, route: &CodeModelRoute)
    -> Result<Arc<dyn CodeCapturedConnection>>;
    fn open_session<'a>(
        &'a self,
        launch: CodeHarnessLaunch,
        captured: Arc<dyn CodeCapturedConnection>,
        observer: CodeHarnessObserver,
    ) -> BoxFuture<'a, Result<Arc<dyn CodeHarnessConnection>>>;
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CodeGovernanceRequest {
    pub operation: String,
    pub plugin_id: String,
    pub session_id: Option<String>,
    pub turn_id: Option<String>,
    pub workspace_root: Option<String>,
    pub route: Option<CodeModelRoute>,
    pub tool_call_id: Option<String>,
    pub tool: Option<String>,
    pub arguments: Option<Value>,
    pub permission_id: Option<String>,
    pub option_id: Option<String>,
}
pub type CodeGovernancePort =
    Arc<dyn Fn(CodeGovernanceRequest) -> BoxFuture<'static, Result<()>> + Send + Sync>;
