//! Coding Hub: tasks handed to external coding agents, the runs that work on
//! them, each run's bounded transcript and the inbox of permission requests
//! and questions waiting for the user. A task's status is derived from its
//! latest run and never stored.
use crate::interface::hub_worker::{WorkerLoginKind, WorkerManifest};
use crate::{AppError, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const MAX_TASK_TITLE_CHARS: usize = 200;
pub const MAX_TASK_GOAL_CHARS: usize = 32_000;
pub const MAX_ACCEPTANCE_COMMANDS: usize = 8;
pub const MAX_ACCEPTANCE_COMMAND_BYTES: usize = 2_000;
/// A text row grows with later deltas of its turn up to this size.
pub const MAX_TEXT_EVENT_BYTES: usize = 64 * 1024;
/// Tool input and output are clipped to this size.
pub const MAX_TOOL_EVENT_BYTES: usize = 16 * 1024;
/// A run's transcript stops growing here; prompts and terminal events are
/// still kept, after one `truncated` marker.
pub const MAX_RUN_LOG_BYTES: u64 = 4 * 1024 * 1024;
pub const MAX_INBOX_OPTIONS: usize = 16;
pub const MAX_INBOX_TEXT_BYTES: usize = 16 * 1024;
const MAX_LABEL_BYTES: usize = 512;
const MAX_PATH_BYTES: usize = 4096;
const MAX_IDENTIFIER_BYTES: usize = 256;

fn invalid(message: &str) -> AppError {
    AppError::Config(message.into())
}

/// The longest prefix of `text` within `max` bytes, cut at a character boundary.
pub fn clip(text: &str, max: usize) -> &str {
    if text.len() <= max {
        return text;
    }
    let mut end = max;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

fn label(text: &str, max: usize) -> bool {
    !text.trim().is_empty() && text.len() <= max && !text.chars().any(char::is_control)
}

/// Opaque ids chosen by the hub or reported by a worker: printable, no spaces.
pub fn valid_identifier(id: &str) -> bool {
    !id.is_empty() && id.len() <= MAX_IDENTIFIER_BYTES && id.chars().all(|c| c.is_ascii_graphic())
}

/// An id a worker chose (a native session, request or option id): one
/// bounded line. Pi's session id is a file path and may hold spaces.
pub fn valid_native_id(id: &str, max: usize) -> bool {
    !id.trim().is_empty() && id.len() <= max && !id.chars().any(char::is_control)
}

fn require_identifier(id: &str, what: &str) -> Result<()> {
    if !valid_identifier(id) {
        return Err(invalid(&format!("无效的{what}标识")));
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct HubTaskDraft {
    pub title: String,
    pub goal: String,
    /// The source repository the runs branch from.
    pub repository: String,
    pub base_ref: String,
    /// Command lines the hub runs in a run's worktree once it settles.
    #[serde(default)]
    pub acceptance: Vec<String>,
}

impl HubTaskDraft {
    pub fn validate(&self) -> Result<()> {
        if !label(&self.title, MAX_TASK_TITLE_CHARS * 4)
            || self.title.chars().count() > MAX_TASK_TITLE_CHARS
        {
            return Err(invalid("任务标题须为 1～200 个字符"));
        }
        if self.goal.trim().is_empty()
            || self.goal.chars().count() > MAX_TASK_GOAL_CHARS
            || self.goal.contains('\0')
        {
            return Err(invalid("任务目标须为 1～32000 个字符"));
        }
        if !label(&self.repository, MAX_PATH_BYTES) {
            return Err(invalid("请填写仓库路径"));
        }
        if !label(&self.base_ref, MAX_LABEL_BYTES) || self.base_ref.trim() != self.base_ref {
            return Err(invalid("请填写基础分支"));
        }
        if self.acceptance.len() > MAX_ACCEPTANCE_COMMANDS
            || self
                .acceptance
                .iter()
                .any(|command| !label(command, MAX_ACCEPTANCE_COMMAND_BYTES))
        {
            return Err(invalid("验收命令最多 8 条，每条 1～2000 字节且为单行"));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HubTaskClosure {
    Done,
    Discarded,
}

impl HubTaskClosure {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Done => "done",
            Self::Discarded => "discarded",
        }
    }
    pub fn parse(value: &str) -> Result<Self> {
        match value {
            "done" => Ok(Self::Done),
            "discarded" => Ok(Self::Discarded),
            _ => Err(AppError::Database(format!(
                "Unknown hub task closure {value}"
            ))),
        }
    }
}

/// The settled run whose branch was merged into the base branch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct HubMerge {
    pub run_id: String,
    pub commit: String,
    pub merged_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct HubTask {
    pub id: String,
    pub revision: u64,
    pub title: String,
    pub goal: String,
    pub repository: String,
    pub base_ref: String,
    pub acceptance: Vec<String>,
    pub closed: Option<HubTaskClosure>,
    pub merged: Option<HubMerge>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HubTaskStatus {
    Queued,
    Running,
    NeedsInput,
    Review,
    /// The latest run was cancelled or interrupted; it can be resumed or rerun.
    Stopped,
    Failed,
    Done,
    Discarded,
}

impl HubTaskStatus {
    pub fn derive(closed: Option<HubTaskClosure>, latest_run: Option<HubRunStatus>) -> Self {
        match (closed, latest_run) {
            (Some(HubTaskClosure::Done), _) => Self::Done,
            (Some(HubTaskClosure::Discarded), _) => Self::Discarded,
            (None, None | Some(HubRunStatus::Queued)) => Self::Queued,
            (None, Some(HubRunStatus::Starting | HubRunStatus::Running)) => Self::Running,
            (None, Some(HubRunStatus::Waiting)) => Self::NeedsInput,
            (None, Some(HubRunStatus::Settled)) => Self::Review,
            (None, Some(HubRunStatus::Failed)) => Self::Failed,
            (None, Some(HubRunStatus::Cancelled | HubRunStatus::Interrupted)) => Self::Stopped,
        }
    }
}

/// A task with its derived status and latest run, as lists show it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct HubTaskOverview {
    pub task: HubTask,
    pub status: HubTaskStatus,
    pub latest_run: Option<HubRun>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HubRunStatus {
    /// Waiting for a free run slot.
    Queued,
    Starting,
    Running,
    /// At least one inbox item of the run is pending.
    Waiting,
    /// The worker finished its turn; a follow-up turn may run it again.
    Settled,
    Failed,
    Cancelled,
    Interrupted,
}

/// Runs that hold or wait for a worker.
pub const ACTIVE_RUN_STATUSES: [HubRunStatus; 4] = [
    HubRunStatus::Queued,
    HubRunStatus::Starting,
    HubRunStatus::Running,
    HubRunStatus::Waiting,
];

const RUN_STATUSES: [(HubRunStatus, &str); 8] = [
    (HubRunStatus::Queued, "queued"),
    (HubRunStatus::Starting, "starting"),
    (HubRunStatus::Running, "running"),
    (HubRunStatus::Waiting, "waiting"),
    (HubRunStatus::Settled, "settled"),
    (HubRunStatus::Failed, "failed"),
    (HubRunStatus::Cancelled, "cancelled"),
    (HubRunStatus::Interrupted, "interrupted"),
];

impl HubRunStatus {
    pub fn active(self) -> bool {
        matches!(
            self,
            Self::Queued | Self::Starting | Self::Running | Self::Waiting
        )
    }
    /// Failed, cancelled and interrupted runs never change again.
    pub fn ended(self) -> bool {
        matches!(self, Self::Failed | Self::Cancelled | Self::Interrupted)
    }
    pub fn can_become(self, next: Self) -> bool {
        use HubRunStatus::*;
        match (self, next) {
            (Queued, Starting) | (Starting, Running) => true,
            (Running, Waiting) | (Waiting, Running) => true,
            // A worker may end its turn while a request is still open; the
            // request then expires.
            (Running | Waiting, Settled) => true,
            // A follow-up turn.
            (Settled, Running) => true,
            (from, Failed | Cancelled | Interrupted) => from.active(),
            _ => false,
        }
    }
    pub fn as_str(self) -> &'static str {
        RUN_STATUSES
            .iter()
            .find(|(status, _)| *status == self)
            .map(|(_, name)| *name)
            .unwrap_or("failed")
    }
    pub fn parse(value: &str) -> Result<Self> {
        RUN_STATUSES
            .iter()
            .find(|(_, name)| *name == value)
            .map(|(status, _)| *status)
            .ok_or_else(|| AppError::Database(format!("Unknown hub run status {value}")))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct HubWorktree {
    pub path: String,
    pub branch: String,
    pub base_commit: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct HubDiffStat {
    pub files: u32,
    pub insertions: u32,
    pub deletions: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct HubAcceptanceResult {
    pub command: String,
    pub exit_code: Option<i32>,
    pub output: String,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct HubRunResult {
    /// The worker's closing summary.
    pub summary: String,
    pub diff: Option<HubDiffStat>,
    pub acceptance: Vec<HubAcceptanceResult>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct HubRun {
    pub id: String,
    pub task_id: String,
    pub attempt: u32,
    pub plugin_id: String,
    /// The earlier run whose native session this run resumes.
    pub resume_of: Option<String>,
    pub status: HubRunStatus,
    pub revision: u64,
    /// The sequence of the run's latest transcript event.
    pub seq: u64,
    pub worktree: Option<HubWorktree>,
    pub native_session_id: Option<String>,
    /// Set while a worker process serves the run; cleared at restart.
    pub process_generation: Option<String>,
    pub current_turn_id: Option<String>,
    pub result: Option<HubRunResult>,
    pub error: Option<String>,
    pub log_bytes: u64,
    /// Whether later transcript events were dropped at the size limit.
    pub truncated: bool,
    pub created_at: String,
    pub updated_at: String,
    pub ended_at: Option<String>,
}

impl HubRun {
    /// Checks a change made to `before`: identity and transcript fields stay,
    /// the status moves along the state machine, and only failed or
    /// interrupted runs carry an error.
    pub fn check_change(before: &Self, after: &Self) -> Result<()> {
        let identity = |run: &Self| {
            (
                run.id.clone(),
                run.task_id.clone(),
                run.attempt,
                run.plugin_id.clone(),
                run.resume_of.clone(),
                run.seq,
                run.log_bytes,
                run.truncated,
                run.created_at.clone(),
            )
        };
        if identity(before) != identity(after) {
            return Err(AppError::Other("A hub run's identity cannot change".into()));
        }
        if before.status != after.status && !before.status.can_become(after.status) {
            return Err(AppError::Conflict {
                code: "WORKBENCH_HUB_RUN_STATE".into(),
                message: format!(
                    "运行无法从 {} 变为 {}",
                    before.status.as_str(),
                    after.status.as_str()
                ),
                details: serde_json::Value::Null,
            });
        }
        let erred = matches!(
            after.status,
            HubRunStatus::Failed | HubRunStatus::Interrupted
        );
        if erred != after.error.as_deref().is_some_and(|e| !e.trim().is_empty()) {
            return Err(AppError::Other(
                "Only failed or interrupted hub runs carry an error".into(),
            ));
        }
        if after
            .native_session_id
            .as_deref()
            .is_some_and(|id| !valid_native_id(id, MAX_PATH_BYTES))
        {
            return Err(invalid("无效的原生会话标识"));
        }
        for (value, what) in [
            (&after.process_generation, "进程代"),
            (&after.current_turn_id, "轮次"),
        ] {
            if let Some(value) = value {
                require_identifier(value, what)?;
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HubToolOutcome {
    Succeeded,
    Failed,
    /// A permission gate refused the call before it ran.
    Denied,
    /// The worker never reported how the call ended.
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HubInboxKind {
    Permission,
    Question,
}

impl HubInboxKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Permission => "permission",
            Self::Question => "question",
        }
    }
    pub fn parse(value: &str) -> Result<Self> {
        match value {
            "permission" => Ok(Self::Permission),
            "question" => Ok(Self::Question),
            _ => Err(AppError::Database(format!(
                "Unknown hub inbox kind {value}"
            ))),
        }
    }
}

/// One entry of a run's transcript.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum HubRunEventKind {
    /// The input of a turn.
    Prompt {
        text: String,
    },
    Text {
        text: String,
    },
    ToolStart {
        call_id: String,
        tool: String,
        input: String,
    },
    ToolEnd {
        call_id: String,
        outcome: HubToolOutcome,
        output: String,
    },
    /// An inbox item the worker opened.
    Inbox {
        item_id: String,
        item_kind: HubInboxKind,
    },
    Settled {
        stop_reason: Option<String>,
    },
    Error {
        message: String,
    },
    Exit {
        code: Option<i32>,
        message: String,
    },
    /// Later events were dropped because the transcript reached its limit.
    Truncated,
}

impl HubRunEventKind {
    /// Kept even after the transcript reached its limit.
    pub fn always_kept(&self) -> bool {
        matches!(
            self,
            Self::Prompt { .. }
                | Self::Settled { .. }
                | Self::Error { .. }
                | Self::Exit { .. }
                | Self::Truncated
        )
    }

    /// The event with every field within its bound.
    pub fn clipped(self) -> Self {
        let short = |text: String| clip(&text, MAX_LABEL_BYTES).to_owned();
        let tool = |text: String| clip(&text, MAX_TOOL_EVENT_BYTES).to_owned();
        let long = |text: String| clip(&text, MAX_TEXT_EVENT_BYTES).to_owned();
        match self {
            Self::Prompt { text } => Self::Prompt { text: long(text) },
            Self::Text { text } => Self::Text { text: long(text) },
            Self::ToolStart {
                call_id,
                tool: name,
                input,
            } => Self::ToolStart {
                call_id: short(call_id),
                tool: short(name),
                input: tool(input),
            },
            Self::ToolEnd {
                call_id,
                outcome,
                output,
            } => Self::ToolEnd {
                call_id: short(call_id),
                outcome,
                output: tool(output),
            },
            Self::Inbox { item_id, item_kind } => Self::Inbox { item_id, item_kind },
            Self::Settled { stop_reason } => Self::Settled {
                stop_reason: stop_reason.map(short),
            },
            Self::Error { message } => Self::Error {
                message: tool(message),
            },
            Self::Exit { code, message } => Self::Exit {
                code,
                message: tool(message),
            },
            Self::Truncated => Self::Truncated,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct HubRunEvent {
    pub seq: u64,
    pub turn_id: Option<String>,
    pub event: HubRunEventKind,
    pub created_at: String,
}

/// A worker's JSON-RPC request id, which its answer must echo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum HubNativeRequestId {
    String(String),
    Integer(i64),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct HubInboxOption {
    pub id: String,
    pub name: String,
    /// The worker's hint, such as `allow_once` or `reject_always`.
    pub kind: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct HubInboxRequest {
    pub title: String,
    pub detail: String,
    pub options: Vec<HubInboxOption>,
    /// Whether a free-text answer is accepted.
    pub allow_text: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct HubInboxAnswer {
    pub option_id: Option<String>,
    pub text: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HubInboxStatus {
    Pending,
    Answered,
    /// The run moved on or stopped before an answer arrived.
    Expired,
    /// The answer was recorded but the worker could not receive it.
    DeliveryFailed,
}

impl HubInboxStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Answered => "answered",
            Self::Expired => "expired",
            Self::DeliveryFailed => "delivery_failed",
        }
    }
    pub fn parse(value: &str) -> Result<Self> {
        match value {
            "pending" => Ok(Self::Pending),
            "answered" => Ok(Self::Answered),
            "expired" => Ok(Self::Expired),
            "delivery_failed" => Ok(Self::DeliveryFailed),
            _ => Err(AppError::Database(format!(
                "Unknown hub inbox status {value}"
            ))),
        }
    }
}

/// What a worker asked, bound to the exact run, process, turn and request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct HubInboxDraft {
    pub id: String,
    pub run_id: String,
    pub turn_id: String,
    pub process_generation: String,
    pub request_id: HubNativeRequestId,
    pub kind: HubInboxKind,
    pub request: HubInboxRequest,
}

impl HubInboxDraft {
    pub fn validate(&self) -> Result<()> {
        require_identifier(&self.id, "收件")?;
        require_identifier(&self.run_id, "运行")?;
        require_identifier(&self.turn_id, "轮次")?;
        require_identifier(&self.process_generation, "进程代")?;
        if let HubNativeRequestId::String(id) = &self.request_id {
            if !valid_native_id(id, MAX_IDENTIFIER_BYTES) {
                return Err(invalid("无效的请求标识"));
            }
        }
        let request = &self.request;
        if !label(&request.title, MAX_LABEL_BYTES)
            || request.detail.len() > MAX_INBOX_TEXT_BYTES
            || request.options.len() > MAX_INBOX_OPTIONS
            || (request.options.is_empty() && !request.allow_text)
        {
            return Err(invalid("收件请求须有标题，并提供选项或文字回答"));
        }
        let mut ids = std::collections::HashSet::new();
        for option in &request.options {
            if !valid_native_id(&option.id, MAX_IDENTIFIER_BYTES)
                || !ids.insert(option.id.as_str())
                || !label(&option.name, MAX_LABEL_BYTES)
                || option.kind.len() > 64
            {
                return Err(invalid("收件选项须有唯一标识与名称"));
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct HubInboxItem {
    pub id: String,
    pub task_id: String,
    pub run_id: String,
    pub turn_id: String,
    pub process_generation: String,
    pub request_id: HubNativeRequestId,
    pub kind: HubInboxKind,
    pub request: HubInboxRequest,
    pub status: HubInboxStatus,
    pub revision: u64,
    pub answer: Option<HubInboxAnswer>,
    pub created_at: String,
    pub settled_at: Option<String>,
}

impl HubInboxItem {
    /// An answer must pick an offered option or give text the request allows.
    pub fn check_answer(&self, answer: &HubInboxAnswer) -> Result<()> {
        let option_ok = answer
            .option_id
            .as_ref()
            .is_none_or(|id| self.request.options.iter().any(|o| &o.id == id));
        let text_ok = answer.text.as_ref().is_none_or(|text| {
            self.request.allow_text && !text.trim().is_empty() && text.len() <= MAX_INBOX_TEXT_BYTES
        });
        if !option_ok || !text_ok || (answer.option_id.is_none() && answer.text.is_none()) {
            return Err(AppError::Conflict {
                code: "WORKBENCH_HUB_STALE_ANSWER".into(),
                message: "回答不在这条请求提供的选项之内".into(),
                details: serde_json::Value::Null,
            });
        }
        Ok(())
    }
}

/// The Workbench provider and model a provider login uses.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct HubProviderRoute {
    pub provider: String,
    pub model: String,
}

/// What the user chose for a worker plugin.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct HubWorkerChoice {
    pub enabled: bool,
    pub login: WorkerLoginKind,
    /// Required exactly when the login is `provider`.
    pub route: Option<HubProviderRoute>,
    /// Values of the manifest's settings, by setting id.
    #[serde(default)]
    pub settings: BTreeMap<String, String>,
}

impl HubWorkerChoice {
    /// The choice a plugin starts with: disabled, with its preferred login
    /// when that needs no route, and no settings.
    pub fn initial(manifest: &WorkerManifest) -> Self {
        let login = if manifest.login.own {
            WorkerLoginKind::Own
        } else {
            WorkerLoginKind::Provider
        };
        Self {
            enabled: false,
            login,
            route: None,
            settings: BTreeMap::new(),
        }
    }

    /// Checks the choice against the plugin's manifest.
    pub fn validate(&self, manifest: &WorkerManifest) -> Result<()> {
        if !manifest.login.allows(self.login) {
            return Err(invalid("这个插件不支持所选的登录方式"));
        }
        match (self.login, &self.route) {
            (WorkerLoginKind::Provider, Some(route)) => {
                if !label(&route.provider, 128) || !label(&route.model, 512) {
                    return Err(invalid("请选择服务商与模型"));
                }
            }
            (WorkerLoginKind::Provider, None) => return Err(invalid("请选择服务商与模型")),
            (WorkerLoginKind::Own, Some(_)) => {
                return Err(invalid("使用插件自己的登录时不选择服务商"))
            }
            (WorkerLoginKind::Own, None) => {}
        }
        if self.login == WorkerLoginKind::Provider && self.settings.contains_key("model") {
            return Err(invalid("服务商登录的模型由所选模型决定"));
        }
        for (id, value) in &self.settings {
            let setting = manifest
                .settings
                .iter()
                .find(|setting| &setting.id == id)
                .ok_or_else(|| invalid("这个插件没有这项设置"))?;
            if !label(value, 512)
                || (!setting.choices.is_empty() && !setting.choices.contains(value))
            {
                return Err(invalid(&format!("「{}」的取值无效", setting.name)));
            }
        }
        Ok(())
    }
}

/// A custom plugin's own definition; presets keep theirs in the binary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct HubCustomWorker {
    pub name: String,
    pub manifest: WorkerManifest,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct HubWorkerInstallation {
    pub version: String,
    pub directory: String,
    pub installed_at: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HubWorkerHealth {
    Supported,
    /// It runs, but this version or program was never tested.
    Degraded,
    Unsupported,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HubWorkerSource {
    /// The pinned package in the managed installation.
    Managed,
    /// A command found on `PATH`.
    System,
    /// A custom plugin's executable.
    Executable,
}

/// The last detection or handshake of a plugin.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct HubWorkerProbe {
    pub health: HubWorkerHealth,
    pub source: Option<HubWorkerSource>,
    pub version: Option<String>,
    pub detail: Option<String>,
    /// Whether the agent can resume a session, when a handshake said so.
    pub resume: Option<bool>,
    pub checked_at: String,
}

/// A worker plugin's stored state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct HubWorkerPlugin {
    pub id: String,
    pub revision: u64,
    /// Present for custom plugins only.
    pub custom: Option<HubCustomWorker>,
    pub choice: HubWorkerChoice,
    pub installation: Option<HubWorkerInstallation>,
    pub probe: Option<HubWorkerProbe>,
    pub created_at: String,
    pub updated_at: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use HubRunStatus::*;

    #[test]
    fn worker_choices_fit_their_manifest() {
        use crate::interface::hub_worker::{
            ProviderLogin, WorkerLoginModes, WorkerProtocolKind, WorkerSetting,
        };
        let manifest = WorkerManifest {
            protocol: WorkerProtocolKind::PiRpc,
            args: vec![],
            install: None,
            detect: None,
            executable: None,
            login: WorkerLoginModes {
                preferred: WorkerLoginKind::Provider,
                own: true,
                provider: Some(ProviderLogin::PiModels {
                    apis: vec!["anthropic".into()],
                }),
            },
            settings: vec![WorkerSetting {
                id: "reasoning".into(),
                name: "Reasoning".into(),
                choices: vec!["low".into(), "high".into()],
            }],
        };
        let initial = HubWorkerChoice::initial(&manifest);
        assert_eq!(
            (initial.enabled, initial.login),
            (false, WorkerLoginKind::Own)
        );
        initial.validate(&manifest).unwrap();
        let route = HubProviderRoute {
            provider: "deepseek".into(),
            model: "deepseek-chat".into(),
        };
        let provider = HubWorkerChoice {
            enabled: true,
            login: WorkerLoginKind::Provider,
            route: Some(route.clone()),
            settings: BTreeMap::from([("reasoning".into(), "high".into())]),
        };
        provider.validate(&manifest).unwrap();
        for broken in [
            HubWorkerChoice {
                route: None,
                ..provider.clone()
            },
            HubWorkerChoice {
                login: WorkerLoginKind::Own,
                ..provider.clone()
            },
            HubWorkerChoice {
                settings: BTreeMap::from([("reasoning".into(), "max".into())]),
                ..provider.clone()
            },
            HubWorkerChoice {
                settings: BTreeMap::from([("model".into(), "x".into())]),
                ..provider.clone()
            },
        ] {
            assert!(broken.validate(&manifest).is_err(), "{broken:?}");
        }
        let own_only = WorkerManifest {
            login: WorkerLoginModes {
                preferred: WorkerLoginKind::Own,
                own: true,
                provider: None,
            },
            ..manifest
        };
        assert!(provider.validate(&own_only).is_err());
    }

    #[test]
    fn run_state_machine_allows_only_listed_moves() {
        let allowed = [
            (Queued, Starting),
            (Starting, Running),
            (Running, Waiting),
            (Waiting, Running),
            (Running, Settled),
            (Waiting, Settled),
            (Settled, Running),
        ];
        for (from, _) in RUN_STATUSES {
            for (to, _) in RUN_STATUSES {
                let expected = allowed.contains(&(from, to))
                    || (from.active() && matches!(to, Failed | Cancelled | Interrupted));
                assert_eq!(from.can_become(to), expected, "{from:?} -> {to:?}");
            }
        }
        for (status, name) in RUN_STATUSES {
            assert_eq!(HubRunStatus::parse(name).unwrap(), status);
            assert_eq!(status.as_str(), name);
            assert_eq!(
                status.ended(),
                matches!(status, Failed | Cancelled | Interrupted)
            );
        }
        assert!(HubRunStatus::parse("done").is_err());
    }

    #[test]
    fn task_status_follows_the_latest_run_until_closed() {
        let derive = HubTaskStatus::derive;
        assert_eq!(derive(None, None), HubTaskStatus::Queued);
        assert_eq!(derive(None, Some(Queued)), HubTaskStatus::Queued);
        assert_eq!(derive(None, Some(Starting)), HubTaskStatus::Running);
        assert_eq!(derive(None, Some(Running)), HubTaskStatus::Running);
        assert_eq!(derive(None, Some(Waiting)), HubTaskStatus::NeedsInput);
        assert_eq!(derive(None, Some(Settled)), HubTaskStatus::Review);
        assert_eq!(derive(None, Some(Failed)), HubTaskStatus::Failed);
        assert_eq!(derive(None, Some(Cancelled)), HubTaskStatus::Stopped);
        assert_eq!(derive(None, Some(Interrupted)), HubTaskStatus::Stopped);
        assert_eq!(
            derive(Some(HubTaskClosure::Done), Some(Settled)),
            HubTaskStatus::Done
        );
        assert_eq!(
            derive(Some(HubTaskClosure::Discarded), None),
            HubTaskStatus::Discarded
        );
    }

    fn draft() -> HubTaskDraft {
        HubTaskDraft {
            title: "修复登录".into(),
            goal: "Fix the login bug".into(),
            repository: "/repo".into(),
            base_ref: "main".into(),
            acceptance: vec!["cargo test".into()],
        }
    }

    #[test]
    fn task_drafts_are_bounded() {
        draft().validate().unwrap();
        let mut long = draft();
        long.title = "题".repeat(MAX_TASK_TITLE_CHARS);
        long.validate().unwrap();
        long.title.push('题');
        assert!(long.validate().is_err());
        for broken in [
            HubTaskDraft {
                goal: " ".into(),
                ..draft()
            },
            HubTaskDraft {
                repository: "".into(),
                ..draft()
            },
            HubTaskDraft {
                base_ref: " main".into(),
                ..draft()
            },
            HubTaskDraft {
                acceptance: vec!["a\nb".into()],
                ..draft()
            },
            HubTaskDraft {
                acceptance: vec!["x".into(); 9],
                ..draft()
            },
        ] {
            assert!(broken.validate().is_err(), "{broken:?}");
        }
    }

    #[test]
    fn events_are_clipped_at_character_boundaries() {
        assert_eq!(clip("魔女", 4), "魔");
        assert_eq!(clip("abc", 8), "abc");
        let output = "界".repeat(MAX_TOOL_EVENT_BYTES);
        let HubRunEventKind::ToolEnd { output, .. } = (HubRunEventKind::ToolEnd {
            call_id: "c".into(),
            outcome: HubToolOutcome::Succeeded,
            output,
        })
        .clipped() else {
            unreachable!()
        };
        assert!(output.len() <= MAX_TOOL_EVENT_BYTES && output.len() > MAX_TOOL_EVENT_BYTES - 3);
        assert!(HubRunEventKind::Truncated.always_kept());
        assert!(!HubRunEventKind::Text { text: "x".into() }.always_kept());
        let json = serde_json::to_value(HubRunEventKind::ToolStart {
            call_id: "c1".into(),
            tool: "edit".into(),
            input: "{}".into(),
        })
        .unwrap();
        assert_eq!(json["kind"], "tool_start");
        assert_eq!(json["callId"], "c1");
    }

    fn item() -> HubInboxItem {
        HubInboxItem {
            id: "inbox_1".into(),
            task_id: "task_1".into(),
            run_id: "run_1".into(),
            turn_id: "turn_1".into(),
            process_generation: "gen_1".into(),
            request_id: HubNativeRequestId::Integer(7),
            kind: HubInboxKind::Permission,
            request: HubInboxRequest {
                title: "Edit src/lib.rs".into(),
                detail: String::new(),
                options: vec![HubInboxOption {
                    id: "allow".into(),
                    name: "Allow".into(),
                    kind: "allow_once".into(),
                }],
                allow_text: false,
            },
            status: HubInboxStatus::Pending,
            revision: 1,
            answer: None,
            created_at: String::new(),
            settled_at: None,
        }
    }

    #[test]
    fn answers_must_match_the_request() {
        let answer = |option: Option<&str>, text: Option<&str>| HubInboxAnswer {
            option_id: option.map(Into::into),
            text: text.map(Into::into),
        };
        item().check_answer(&answer(Some("allow"), None)).unwrap();
        assert!(item().check_answer(&answer(Some("deny"), None)).is_err());
        assert!(item().check_answer(&answer(None, Some("yes"))).is_err());
        assert!(item().check_answer(&answer(None, None)).is_err());
        let mut question = item();
        question.request.allow_text = true;
        question
            .check_answer(&answer(None, Some("use tabs")))
            .unwrap();
        assert!(question.check_answer(&answer(None, Some(" "))).is_err());
    }

    #[test]
    fn inbox_drafts_need_identifiers_and_a_way_to_answer() {
        let valid = HubInboxDraft {
            id: "inbox_1".into(),
            run_id: "run_1".into(),
            turn_id: "turn_1".into(),
            process_generation: "gen_1".into(),
            request_id: HubNativeRequestId::String("req-1".into()),
            kind: HubInboxKind::Question,
            request: HubInboxRequest {
                title: "Which style?".into(),
                detail: String::new(),
                options: vec![],
                allow_text: true,
            },
        };
        valid.validate().unwrap();
        let mut silent = valid.clone();
        silent.request.allow_text = false;
        assert!(silent.validate().is_err());
        let mut spaced = valid.clone();
        spaced.turn_id = "turn 1".into();
        assert!(spaced.validate().is_err());
        let mut duplicate = valid;
        let option = HubInboxOption {
            id: "a".into(),
            name: "A".into(),
            kind: String::new(),
        };
        duplicate.request.options = vec![option.clone(), option];
        assert!(duplicate.validate().is_err());
    }
}
