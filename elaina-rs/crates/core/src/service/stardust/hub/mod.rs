//! The Coding Hub: tasks handed to external coding agents (worker plugins),
//! each run in its own Git worktree, with transcripts, the inbox and results
//! in PostgreSQL. Runs wait in a queue for a free slot; a settled run keeps
//! its worker process for follow-up turns and resumes the agent's native
//! session once that process is gone. Merging happens only on the user's
//! action and never overwrites local changes.
mod plugins;
mod runs;
mod tasks;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tool_tests;
pub mod tools;

pub use plugins::HubWorkerView;
pub use tasks::{HubMergeReport, HubTaskDetail};

use crate::domain::stardust::hub::{HubInboxItem, HubRun, HubRunEvent, HubTaskOverview};
use crate::infra::database::postgres_workbench::PostgresWorkbenchRepository;
use crate::infra::hub_worker::worktree::GitArea;
use crate::infra::loader::config::RuntimeConfig;
use crate::interface::hub_worker::{WorkerPort, WorkerSession};
use crate::interface::{bus::EventBus, new_protocol_id, EventKind, ObjectEvent, OperationStatus};
use crate::{AppError, Result};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Weak};

pub type HubConfigSource = Arc<dyn Fn() -> RuntimeConfig + Send + Sync>;

/// The reason recorded on runs a restart interrupted.
pub const RESTART_INTERRUPTED: &str = "应用重启时运行中断；可以续接原生会话或重新运行";

/// Where the hub keeps its files under the runtime root.
#[derive(Clone, Debug)]
pub(crate) struct HubPaths {
    /// `Plugins/HubWorkers`: one managed installation per plugin.
    pub managed: PathBuf,
    /// `Data/Runtime/Stardust/hub/runs`: each run's owned directory.
    pub runs: PathBuf,
    pub area: GitArea,
}

impl HubPaths {
    pub fn new(root: &Path) -> Self {
        let hub = root
            .join("Data")
            .join("Runtime")
            .join("Stardust")
            .join("hub");
        Self {
            managed: root.join("Plugins").join("HubWorkers"),
            runs: hub.join("runs"),
            area: GitArea {
                control: hub.join("git-control"),
                worktrees: hub.join("worktrees"),
                user_config: true,
            },
        }
    }
}

/// A moment the desktop companion announces. It describes what just
/// happened to one run; the companion keeps nothing.
#[derive(Debug, Clone, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum HubNoticeKind {
    /// The worker opened a request that waits for the user.
    NeedsInput { request: String },
    /// A turn settled and its check ended: the results wait for review.
    Review {
        /// Whether the diff and acceptance commands could be computed.
        checked: bool,
        files: Option<u32>,
        passed: usize,
        failed: usize,
    },
    Failed { error: String },
}

/// A run's worker process while the app runs.
pub(crate) struct LiveRun {
    pub run_id: String,
    pub task_id: String,
    pub session: Mutex<Option<Arc<dyn WorkerSession>>>,
    pub generation: Mutex<Option<String>>,
    pub turn: Mutex<Option<String>>,
    /// Tool names by call id, for inbox titles.
    pub tools: Mutex<HashMap<String, String>>,
    /// The current turn's text, for the run's closing summary.
    pub text: Mutex<String>,
    pub cancelled: std::sync::atomic::AtomicBool,
}

impl LiveRun {
    fn new(run: &HubRun) -> Arc<Self> {
        Arc::new(Self {
            run_id: run.id.clone(),
            task_id: run.task_id.clone(),
            session: Mutex::new(None),
            generation: Mutex::new(None),
            turn: Mutex::new(None),
            tools: Mutex::new(HashMap::new()),
            text: Mutex::new(String::new()),
            cancelled: std::sync::atomic::AtomicBool::new(false),
        })
    }
    pub fn session(&self) -> Option<Arc<dyn WorkerSession>> {
        self.session.lock().ok().and_then(|session| session.clone())
    }
}

pub struct HubService {
    pub(crate) store: Arc<PostgresWorkbenchRepository>,
    pub(crate) config: HubConfigSource,
    bus: EventBus,
    pub(crate) port: Arc<dyn WorkerPort>,
    pub(crate) paths: HubPaths,
    pub(crate) live: Mutex<HashMap<String, Arc<LiveRun>>>,
    /// Runs whose result is being computed.
    pub(crate) checking: Mutex<HashSet<String>>,
    /// Plugins being installed.
    pub(crate) installing: Mutex<HashSet<String>>,
    dispatch: tokio::sync::Mutex<()>,
    me: Weak<HubService>,
}

pub(crate) fn lock_error<T>(_: T) -> AppError {
    AppError::Other("A Coding Hub lock was poisoned".into())
}

impl HubService {
    /// Composes the hub over stored state. No worker survives a restart, so
    /// runs a previous run left active become interrupted.
    pub fn new(
        store: Arc<PostgresWorkbenchRepository>,
        config: HubConfigSource,
        bus: EventBus,
        port: Arc<dyn WorkerPort>,
        root: &Path,
    ) -> Result<Arc<Self>> {
        let recovery = store.recover_hub(RESTART_INTERRUPTED)?;
        if recovery.interrupted_runs + recovery.expired_items > 0 {
            tracing::warn!(
                runs = recovery.interrupted_runs,
                items = recovery.expired_items,
                "Interrupted Coding Hub runs left active by the previous run"
            );
        }
        Ok(Arc::new_cyclic(|me| Self {
            store,
            config,
            bus,
            port,
            paths: HubPaths::new(root),
            live: Mutex::new(HashMap::new()),
            checking: Mutex::new(HashSet::new()),
            installing: Mutex::new(HashSet::new()),
            dispatch: tokio::sync::Mutex::new(()),
            me: me.clone(),
        }))
    }

    pub(crate) fn this(&self) -> Result<Arc<Self>> {
        self.me
            .upgrade()
            .ok_or_else(|| AppError::Other("The Coding Hub is shutting down".into()))
    }

    pub(crate) fn live(&self, run_id: &str) -> Option<Arc<LiveRun>> {
        self.live
            .lock()
            .ok()
            .and_then(|live| live.get(run_id).cloned())
    }

    fn emit(&self, event: &str, correlation: &str, mut payload: Value) {
        payload["owner"] = json!("stardust");
        payload["workspace"] = json!("hub");
        payload["event"] = json!(event);
        self.bus.emit_object(
            ObjectEvent::new(
                new_protocol_id("evt"),
                "service.stardust.hub",
                EventKind::OutputDelta,
            )
            .with_target("ui.frontend")
            .with_correlation(correlation)
            .with_status(OperationStatus::Delta)
            .with_payload(payload),
        );
    }
    pub(crate) fn emit_task(&self, task_id: &str) {
        if let Ok(overview) = self.store.hub_task(task_id) {
            self.emit("hub_task", task_id, json!({"task": overview}));
        }
    }
    pub(crate) fn emit_task_overview(&self, overview: &HubTaskOverview) {
        self.emit("hub_task", &overview.task.id, json!({"task": overview}));
    }
    pub(crate) fn emit_run(&self, run: &HubRun) {
        self.emit("hub_run", &run.id, json!({"run": run}));
        self.emit_task(&run.task_id);
    }
    pub(crate) fn emit_run_events(&self, run_id: &str, events: &[HubRunEvent]) {
        if !events.is_empty() {
            self.emit(
                "hub_run_event",
                run_id,
                json!({"runId": run_id, "events": events}),
            );
        }
    }
    pub(crate) fn emit_inbox(&self, item: &HubInboxItem) {
        self.emit("hub_inbox", &item.run_id, json!({"item": item}));
    }
    pub(crate) fn emit_notice(&self, run: &HubRun, kind: HubNoticeKind) {
        let Ok(overview) = self.store.hub_task(&run.task_id) else {
            return;
        };
        let mut notice = json!(kind);
        notice["taskId"] = json!(run.task_id);
        notice["taskTitle"] = json!(overview.task.title);
        notice["runId"] = json!(run.id);
        notice["attempt"] = json!(run.attempt);
        self.emit("hub_notice", &run.id, json!({"notice": notice}));
    }
    pub(crate) fn emit_worker(&self, worker: &HubWorkerView) {
        self.emit("hub_worker", &worker.id, json!({"worker": worker}));
    }
}
