//! The coding worker port: one external coding agent process speaking Pi RPC
//! or ACP, seen as a session that takes prompts and reports normalized
//! events. Launch data carries credentials only as values to redact; it is
//! never wire data.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::Arc;

use futures::future::BoxFuture;
use serde::{Deserialize, Serialize};

use crate::Result;

/// Calls one turn may announce before the worker is stopped.
pub const MAX_WORKER_CALLS_PER_TURN: usize = 4096;
/// Permission requests one turn may leave open at once.
pub const MAX_WORKER_PENDING_PERMISSIONS: usize = 64;
/// Assistant message text retained while a Pi message streams.
pub const MAX_WORKER_MESSAGE_BYTES: usize = 4 * 1024 * 1024;
/// Cancelled turn ids a session remembers to fence late callbacks.
pub const MAX_WORKER_CANCELLED_TURNS: usize = 256;

/// The provider and model a Pi process must report active.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PiModel {
    pub provider: String,
    pub id: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WorkerProtocol {
    PiRpc {
        model: Option<PiModel>,
        /// When set, Pi's session file must lie inside this directory.
        session_root: Option<PathBuf>,
    },
    Acp {
        /// An advertised value of the session's model option to select;
        /// `None` keeps the agent's own default.
        model_value: Option<String>,
    },
}

/// A fully prepared process: the environment is exactly `env`.
#[derive(Clone, Debug)]
pub struct WorkerCommand {
    pub program: OsString,
    pub args: Vec<OsString>,
    pub cwd: PathBuf,
    pub env: BTreeMap<String, String>,
}

#[derive(Clone, Debug)]
pub struct WorkerLaunch {
    pub protocol: WorkerProtocol,
    pub command: WorkerCommand,
    /// Values that must never reach an event, such as a provider key.
    pub secrets: Vec<String>,
    /// The directory the agent works in.
    pub workspace: PathBuf,
    /// A native session to resume instead of starting a new one.
    pub resume: Option<String>,
    /// A Pi thinking level or ACP reasoning value.
    pub reasoning: Option<String>,
    pub turn_timeout_seconds: u64,
}

/// A worker's JSON-RPC request id, which its answer must echo.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(untagged)]
pub enum WorkerRequestId {
    String(String),
    Integer(i64),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkerOption {
    pub id: String,
    pub name: String,
    /// The protocol's hint, such as `allow_once` or `reject_always`.
    pub kind: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkerConfigChoice {
    pub value: String,
    pub name: String,
    pub group: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkerConfigOption {
    pub id: String,
    pub name: String,
    pub category: Option<String>,
    pub current_value: String,
    pub options: Vec<WorkerConfigChoice>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkerToolOutcome {
    Succeeded,
    Failed,
    /// A permission gate refused the call before it ran.
    NotExecuted,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum WorkerEvent {
    Text {
        delta: String,
    },
    /// A call the worker announced with its input. It may still be waiting
    /// for permission; a call starts at most once.
    ToolStart {
        call_id: String,
        tool: String,
        input: String,
    },
    ToolEnd {
        call_id: String,
        outcome: WorkerToolOutcome,
        output: String,
    },
    PermissionRequest {
        request_id: WorkerRequestId,
        call_id: String,
        description: String,
        options: Vec<WorkerOption>,
    },
    Config {
        options: Vec<WorkerConfigOption>,
    },
    /// The process ended without being closed.
    Exit {
        code: Option<i32>,
        message: String,
    },
}

#[derive(Clone, Debug)]
pub struct WorkerUpdate {
    /// The turn the event belongs to; `None` between turns.
    pub turn_id: Option<String>,
    pub event: WorkerEvent,
}

/// Receives every event in order. An error stops the worker process.
pub type WorkerObserver = Arc<dyn Fn(WorkerUpdate) -> BoxFuture<'static, Result<()>> + Send + Sync>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkerTurnOutcome {
    Completed,
    Failed,
    Cancelled,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkerTurnResult {
    pub outcome: WorkerTurnOutcome,
    pub stop_reason: Option<String>,
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkerIdentity {
    pub native_session_id: String,
    /// Unique per launched process; answers bind to it.
    pub process_generation: String,
    pub config_options: Vec<WorkerConfigOption>,
}

pub trait WorkerSession: Send + Sync {
    fn identity(&self) -> WorkerIdentity;
    /// Runs one turn until the worker settles it.
    fn prompt<'a>(
        &'a self,
        turn_id: &'a str,
        text: &'a str,
    ) -> BoxFuture<'a, Result<WorkerTurnResult>>;
    /// Fences the turn at once; a turn not yet sent is never sent.
    fn cancel_turn<'a>(&'a self, turn_id: &'a str) -> BoxFuture<'a, Result<()>>;
    /// Answers an open permission request with one of its options.
    fn answer_permission<'a>(
        &'a self,
        request_id: &'a WorkerRequestId,
        option_id: &'a str,
    ) -> BoxFuture<'a, Result<()>>;
    fn close<'a>(&'a self) -> BoxFuture<'a, Result<()>>;
}

pub trait WorkerPort: Send + Sync {
    /// Starts the process and completes the protocol handshake.
    fn open<'a>(
        &'a self,
        launch: WorkerLaunch,
        observer: WorkerObserver,
    ) -> BoxFuture<'a, Result<Arc<dyn WorkerSession>>>;
}
