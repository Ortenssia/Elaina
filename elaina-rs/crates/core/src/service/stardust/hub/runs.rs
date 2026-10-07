//! Runs: the dispatch queue, the worker session behind each run, its
//! transcript and inbox, follow-up turns and the results of settled turns.
use super::{lock_error, HubNoticeKind, HubService, LiveRun};
use crate::domain::stardust::hub::*;
use crate::infra::hub_worker::{
    detect::{detect, WorkerProgram},
    launch::{prepare, LaunchLogin, LaunchRequest},
    platform::{run_shell_line, user_environment},
    worktree::{self, Prepared},
};
use crate::interface::hub_worker::*;
use crate::interface::new_protocol_id;
use crate::{AppError, Result};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

/// The closing text a settled run keeps as its summary.
const SUMMARY_BYTES: usize = 4096;
const ACCEPTANCE_OUTPUT_BYTES: usize = 64 * 1024;
const ACCEPTANCE_TIMEOUT: Duration = Duration::from_secs(20 * 60);
const MAX_PROMPT_CHARS: usize = 32_000;

fn conflict(code: &str, message: &str) -> AppError {
    AppError::Conflict {
        code: code.into(),
        message: message.into(),
        details: serde_json::Value::Null,
    }
}

fn tail(text: &str, max: usize) -> String {
    if text.len() <= max {
        return text.trim().to_owned();
    }
    let mut start = text.len() - max;
    while !text.is_char_boundary(start) {
        start += 1;
    }
    text[start..].trim().to_owned()
}

fn request_id(id: &WorkerRequestId) -> HubNativeRequestId {
    match id {
        WorkerRequestId::String(s) => HubNativeRequestId::String(s.clone()),
        WorkerRequestId::Integer(i) => HubNativeRequestId::Integer(*i),
    }
}

fn worker_request_id(id: &HubNativeRequestId) -> WorkerRequestId {
    match id {
        HubNativeRequestId::String(s) => WorkerRequestId::String(s.clone()),
        HubNativeRequestId::Integer(i) => WorkerRequestId::Integer(*i),
    }
}

enum Ended {
    Failed(String),
    Cancelled,
}

impl HubService {
    pub fn run_events(
        &self,
        run_id: &str,
        after_seq: u64,
        limit: usize,
    ) -> Result<Vec<HubRunEvent>> {
        self.store.hub_run_events(run_id, after_seq, limit)
    }

    pub fn pending_inbox(&self) -> Result<Vec<HubInboxItem>> {
        self.store.pending_hub_inbox()
    }

    /// Queues a run of the task with an enabled plugin; `resume_of` names an
    /// earlier run whose worktree and native session it continues.
    pub fn start_run(
        &self,
        task_id: &str,
        plugin_id: &str,
        resume_of: Option<&str>,
    ) -> Result<HubRun> {
        let worker = self.worker(plugin_id)?;
        if !worker.choice.enabled {
            return Err(AppError::Config("请先启用这个编码插件".into()));
        }
        worker.choice.validate(&worker.manifest)?;
        let run = self.store.create_hub_run(
            task_id,
            &new_protocol_id("hub_run"),
            plugin_id,
            resume_of,
        )?;
        self.emit_run(&run);
        self.pump();
        Ok(run)
    }

    /// Starts queued runs while slots are free.
    pub(crate) fn pump(&self) {
        let Ok(this) = self.this() else { return };
        tokio::spawn(async move {
            if let Err(error) = this.clone().dispatch_queued().await {
                tracing::error!("The Coding Hub queue stalled: {error}");
            }
        });
    }

    async fn dispatch_queued(self: Arc<Self>) -> Result<()> {
        let _queue = self.dispatch.lock().await;
        let limit = usize::from(
            (self.config)()
                .stardust
                .workbench
                .hub
                .max_parallel_runs
                .clamp(1, 8),
        );
        loop {
            let busy = self
                .store
                .hub_runs_with_status(&[
                    HubRunStatus::Starting,
                    HubRunStatus::Running,
                    HubRunStatus::Waiting,
                ])?
                .len();
            if busy >= limit {
                return Ok(());
            }
            let Some(next) = self
                .store
                .hub_runs_with_status(&[HubRunStatus::Queued])?
                .into_iter()
                .next()
            else {
                return Ok(());
            };
            let started = self.store.update_hub_run(&next.id, None, |run| {
                run.status = HubRunStatus::Starting;
                Ok(())
            })?;
            let live = LiveRun::new(&started);
            self.live
                .lock()
                .map_err(lock_error)?
                .insert(started.id.clone(), live.clone());
            self.emit_run(&started);
            let this = self.clone();
            tokio::spawn(async move { this.launch(live, started).await });
        }
    }

    async fn launch(self: Arc<Self>, live: Arc<LiveRun>, run: HubRun) {
        if let Err(error) = self.clone().launch_inner(&live, &run).await {
            if !live.cancelled.load(Ordering::SeqCst) {
                self.end_run(&live, Ended::Failed(error.to_string())).await;
            }
        }
    }

    async fn launch_inner(self: Arc<Self>, live: &Arc<LiveRun>, run: &HubRun) -> Result<()> {
        let task = self.store.hub_task(&run.task_id)?.task;
        let (worktree, resume) = match &run.resume_of {
            Some(previous) => {
                let previous = self.store.hub_run(previous)?;
                let worktree = previous
                    .worktree
                    .clone()
                    .ok_or_else(|| conflict("WORKBENCH_HUB_RESUME", "被续接的运行没有工作区"))?;
                worktree::verify(
                    &self.paths.area,
                    &Prepared {
                        source_root: PathBuf::from(&task.repository),
                        worktree: PathBuf::from(&worktree.path),
                        base_commit: worktree.base_commit.clone(),
                        branch: worktree.branch.clone(),
                    },
                )
                .await?;
                (worktree, previous.native_session_id.clone())
            }
            None => {
                let prepared = worktree::prepare(
                    &self.paths.area,
                    &task.repository,
                    &run.id,
                    Some(&task.base_ref),
                    &format!("stardust/hub/{}", run.id),
                )
                .await?;
                (
                    HubWorktree {
                        path: prepared.worktree.to_string_lossy().into_owned(),
                        branch: prepared.branch,
                        base_commit: prepared.base_commit,
                    },
                    None,
                )
            }
        };
        if live.cancelled.load(Ordering::SeqCst) {
            return Ok(());
        }
        let run = self.store.update_hub_run(&run.id, None, |run| {
            run.worktree = Some(worktree.clone());
            Ok(())
        })?;
        self.emit_run(&run);
        self.open_session(live, &run, &worktree, resume).await?;
        if live.cancelled.load(Ordering::SeqCst) {
            self.close_live(live).await;
            return Ok(());
        }
        self.begin_turn(live, &run.id, task.goal.clone()).await?;
        Ok(())
    }

    /// Starts the plugin's worker for `run` in its worktree.
    async fn open_session(
        &self,
        live: &Arc<LiveRun>,
        run: &HubRun,
        worktree: &HubWorktree,
        resume: Option<String>,
    ) -> Result<()> {
        let worker = self.worker(&run.plugin_id)?;
        let search = std::env::var_os("PATH").unwrap_or_default();
        let detection = detect(
            &worker.manifest,
            &self.paths.managed.join(&run.plugin_id),
            &search,
        )
        .await;
        let program = detection.program.ok_or_else(|| {
            AppError::Unsupported(
                detection
                    .detail
                    .clone()
                    .unwrap_or_else(|| "这个编码插件当前不可用".into()),
            )
        })?;
        let config = (self.config)();
        let provider = match (&worker.choice.login, &worker.choice.route) {
            (WorkerLoginKind::Provider, Some(route)) => Some((
                config
                    .providers
                    .get(&route.provider)
                    .cloned()
                    .ok_or_else(|| {
                        AppError::Config(format!("服务商「{}」不存在", route.provider))
                    })?,
                route.model.clone(),
            )),
            (WorkerLoginKind::Provider, None) => {
                return Err(AppError::Config("请为服务商登录选择模型".into()))
            }
            _ => None,
        };
        let login = match &provider {
            Some((provider, model)) => LaunchLogin::Provider { provider, model },
            None => LaunchLogin::Own,
        };
        let directory = self.paths.runs.join(&run.id);
        std::fs::create_dir_all(&directory)?;
        let shell = self
            .native_shell(&worker.manifest, provider.is_some(), &program, &directory)
            .await?;
        let launch = prepare(LaunchRequest {
            manifest: &worker.manifest,
            program: &program,
            login,
            settings: &worker.choice.settings,
            workspace: Path::new(&worktree.path),
            directory: &directory,
            resume,
            turn_timeout_seconds: u64::from(
                config
                    .stardust
                    .workbench
                    .hub
                    .turn_timeout_minutes
                    .clamp(5, 480),
            ) * 60,
            native_shell: shell.as_deref(),
        })?;
        let session = self.port.open(launch, self.observer(&run.id)).await?;
        let identity = session.identity();
        *live.generation.lock().map_err(lock_error)? = Some(identity.process_generation.clone());
        *live.session.lock().map_err(lock_error)? = Some(session);
        let run = self.store.update_hub_run(&run.id, None, |run| {
            if !identity.native_session_id.is_empty() {
                run.native_session_id = Some(identity.native_session_id.clone());
            }
            run.process_generation = Some(identity.process_generation.clone());
            Ok(())
        })?;
        self.emit_run(&run);
        Ok(())
    }

    /// Pi on Windows with a provider login needs Git Bash as its shell.
    #[allow(unused_variables)]
    async fn native_shell(
        &self,
        manifest: &WorkerManifest,
        provider: bool,
        program: &WorkerProgram,
        directory: &Path,
    ) -> Result<Option<PathBuf>> {
        #[cfg(windows)]
        if provider && manifest.protocol == WorkerProtocolKind::PiRpc {
            let node = match program {
                WorkerProgram::Managed(installed) => installed.toolchain.node.clone(),
                WorkerProgram::Direct(_) => crate::infra::tool_discovery::find_command("node")
                    .ok_or_else(|| AppError::Config("Pi 需要 PATH 上的 Node".into()))?,
            };
            let shell = crate::infra::hub_worker::platform::discover_native_git_bash(
                &directory.join("shell-probe"),
                &node,
            )
            .await?;
            return Ok(Some(shell));
        }
        Ok(None)
    }

    fn observer(&self, run_id: &str) -> WorkerObserver {
        let me = self.this().ok().map(|this| Arc::downgrade(&this));
        let run_id = run_id.to_owned();
        Arc::new(move |update| {
            let me = me.clone();
            let run_id = run_id.clone();
            Box::pin(async move {
                let this = me
                    .and_then(|me| me.upgrade())
                    .ok_or_else(|| AppError::Other("The Coding Hub is gone".into()))?;
                this.on_worker_event(&run_id, update).await
            })
        })
    }

    async fn on_worker_event(&self, run_id: &str, update: WorkerUpdate) -> Result<()> {
        let live = self
            .live(run_id)
            .ok_or_else(|| AppError::Other("The run is no longer live".into()))?;
        let turn = update.turn_id.clone();
        let event = match update.event {
            WorkerEvent::Text { delta } => {
                let mut text = live.text.lock().map_err(lock_error)?;
                text.push_str(&delta);
                if text.len() > SUMMARY_BYTES * 4 {
                    *text = tail(&text, SUMMARY_BYTES * 2);
                }
                drop(text);
                let written = self.store.append_hub_run_events(
                    run_id,
                    vec![(
                        turn,
                        HubRunEventKind::Text {
                            text: delta.clone(),
                        },
                    )],
                )?;
                if let Some(HubRunEvent {
                    seq,
                    turn_id,
                    event: HubRunEventKind::Text { text },
                    ..
                }) = written.last()
                {
                    self.emit_text(run_id, *seq, turn_id.as_deref(), &delta, text.encode_utf16().count());
                }
                return Ok(());
            }
            WorkerEvent::ToolStart {
                call_id,
                tool,
                input,
            } => {
                live.tools
                    .lock()
                    .map_err(lock_error)?
                    .insert(call_id.clone(), tool.clone());
                HubRunEventKind::ToolStart {
                    call_id,
                    tool,
                    input,
                }
            }
            WorkerEvent::ToolEnd {
                call_id,
                outcome,
                output,
            } => HubRunEventKind::ToolEnd {
                call_id,
                outcome: match outcome {
                    WorkerToolOutcome::Succeeded => HubToolOutcome::Succeeded,
                    WorkerToolOutcome::Failed => HubToolOutcome::Failed,
                    WorkerToolOutcome::NotExecuted => HubToolOutcome::Denied,
                },
                output,
            },
            WorkerEvent::PermissionRequest {
                request_id: id,
                call_id,
                description,
                options,
            } => return self.open_request(&live, turn, &id, &call_id, &description, options),
            WorkerEvent::Config { .. } => return Ok(()),
            WorkerEvent::Exit { code, message } => return self.on_exit(&live, turn, code, message),
        };
        let written = self
            .store
            .append_hub_run_events(run_id, vec![(turn, event)])?;
        self.emit_run_events(run_id, &written);
        Ok(())
    }

    fn open_request(
        &self,
        live: &LiveRun,
        turn: Option<String>,
        id: &WorkerRequestId,
        call_id: &str,
        description: &str,
        options: Vec<WorkerOption>,
    ) -> Result<()> {
        let turn = turn
            .ok_or_else(|| AppError::Other("A permission request arrived outside a turn".into()))?;
        let generation = live
            .generation
            .lock()
            .map_err(lock_error)?
            .clone()
            .ok_or_else(|| AppError::Other("The worker has no process generation".into()))?;
        let title = live
            .tools
            .lock()
            .map_err(lock_error)?
            .get(call_id)
            .cloned()
            .unwrap_or_else(|| "工具调用".into());
        let draft = HubInboxDraft {
            id: new_protocol_id("hub_inbox"),
            run_id: live.run_id.clone(),
            turn_id: turn,
            process_generation: generation,
            request_id: request_id(id),
            kind: HubInboxKind::Permission,
            request: HubInboxRequest {
                title: clip(&title, 500).to_owned(),
                detail: clip(description, MAX_INBOX_TEXT_BYTES).to_owned(),
                options: options
                    .into_iter()
                    .map(|option| HubInboxOption {
                        id: option.id,
                        name: clip(&option.name, 500).to_owned(),
                        kind: clip(&option.kind, 64).to_owned(),
                    })
                    .collect(),
                allow_text: false,
            },
        };
        let (item, run, events) = self.store.open_hub_inbox_item(&draft)?;
        self.emit_inbox(&item);
        self.emit_run(&run);
        self.emit_run_events(&run.id, &events);
        self.emit_notice(
            &run,
            HubNoticeKind::NeedsInput {
                request: item.request.title.clone(),
            },
        );
        Ok(())
    }

    /// The worker process ended without being closed. An active run fails
    /// when its turn returns; an idle settled run just loses its process.
    fn on_exit(
        &self,
        live: &Arc<LiveRun>,
        turn: Option<String>,
        code: Option<i32>,
        message: String,
    ) -> Result<()> {
        if let Ok(mut session) = live.session.lock() {
            session.take();
        }
        if let Ok(mut generation) = live.generation.lock() {
            generation.take();
        }
        let written = self.store.append_hub_run_events(
            &live.run_id,
            vec![(turn, HubRunEventKind::Exit { code, message })],
        )?;
        self.emit_run_events(&live.run_id, &written);
        let run = self.store.hub_run(&live.run_id)?;
        if run.status == HubRunStatus::Settled {
            let run = self.store.update_hub_run(&live.run_id, None, |run| {
                run.process_generation = None;
                Ok(())
            })?;
            if let Ok(mut map) = self.live.lock() {
                map.remove(&live.run_id);
            }
            self.emit_run(&run);
        }
        Ok(())
    }

    /// Sends `prompt` as a new turn of a starting or settled run.
    async fn begin_turn(
        self: &Arc<Self>,
        live: &Arc<LiveRun>,
        run_id: &str,
        prompt: String,
    ) -> Result<HubRun> {
        let turn = new_protocol_id("hub_turn");
        let generation = live.generation.lock().map_err(lock_error)?.clone();
        let run = self.store.update_hub_run(run_id, None, |run| {
            run.status = HubRunStatus::Running;
            run.current_turn_id = Some(turn.clone());
            run.process_generation = generation.clone();
            Ok(())
        })?;
        *live.turn.lock().map_err(lock_error)? = Some(turn.clone());
        live.text.lock().map_err(lock_error)?.clear();
        live.tools.lock().map_err(lock_error)?.clear();
        let written = self.store.append_hub_run_events(
            run_id,
            vec![(
                Some(turn.clone()),
                HubRunEventKind::Prompt {
                    text: prompt.clone(),
                },
            )],
        )?;
        self.emit_run(&run);
        self.emit_run_events(run_id, &written);
        let this = self.clone();
        let live = live.clone();
        tokio::spawn(async move { this.run_turn(live, turn, prompt).await });
        Ok(run)
    }

    async fn run_turn(self: Arc<Self>, live: Arc<LiveRun>, turn: String, prompt: String) {
        let Some(session) = live.session() else {
            self.end_run(&live, Ended::Failed("编码插件的进程已经结束".into()))
                .await;
            return;
        };
        let result = session.prompt(&turn, &prompt).await;
        if live.cancelled.load(Ordering::SeqCst) {
            return;
        }
        match result {
            Ok(result) => match result.outcome {
                WorkerTurnOutcome::Completed => self.settle(&live, result.stop_reason).await,
                WorkerTurnOutcome::Cancelled => self.end_run(&live, Ended::Cancelled).await,
                WorkerTurnOutcome::Failed => {
                    let error = result
                        .error
                        .unwrap_or_else(|| "编码插件结束了这一轮但没有完成".into());
                    self.end_run(&live, Ended::Failed(error)).await
                }
            },
            Err(error) => self.end_run(&live, Ended::Failed(error.to_string())).await,
        }
        self.pump();
    }

    async fn close_live(&self, live: &Arc<LiveRun>) {
        let session = live
            .session
            .lock()
            .ok()
            .and_then(|mut session| session.take());
        if let Some(session) = session {
            let _ = session.close().await;
        }
        if let Ok(mut map) = self.live.lock() {
            map.remove(&live.run_id);
        }
    }

    async fn end_run(&self, live: &Arc<LiveRun>, ended: Ended) {
        self.close_live(live).await;
        let (status, error) = match &ended {
            Ended::Failed(error) => (HubRunStatus::Failed, Some(clip(error, 4000).to_owned())),
            Ended::Cancelled => (HubRunStatus::Cancelled, None),
        };
        if let Some(error) = &error {
            let turn = live.turn.lock().ok().and_then(|turn| turn.clone());
            if let Ok(written) = self.store.append_hub_run_events(
                &live.run_id,
                vec![(
                    turn,
                    HubRunEventKind::Error {
                        message: error.clone(),
                    },
                )],
            ) {
                self.emit_run_events(&live.run_id, &written);
            }
        }
        match self.store.update_hub_run(&live.run_id, None, |run| {
            run.status = status;
            run.error = error.clone();
            run.process_generation = None;
            Ok(())
        }) {
            Ok(run) => {
                self.emit_run(&run);
                if let Some(error) = error {
                    self.emit_notice(&run, HubNoticeKind::Failed { error });
                }
            }
            Err(error) => tracing::debug!("Run {} had already ended: {error}", live.run_id),
        }
        self.pump();
    }

    async fn settle(self: &Arc<Self>, live: &Arc<LiveRun>, stop_reason: Option<String>) {
        let summary = live
            .text
            .lock()
            .map(|text| tail(&text, SUMMARY_BYTES))
            .unwrap_or_default();
        let turn = live.turn.lock().ok().and_then(|turn| turn.clone());
        if let Ok(written) = self.store.append_hub_run_events(
            &live.run_id,
            vec![(turn, HubRunEventKind::Settled { stop_reason })],
        ) {
            self.emit_run_events(&live.run_id, &written);
        }
        match self.store.update_hub_run(&live.run_id, None, |run| {
            run.status = HubRunStatus::Settled;
            run.result = Some(HubRunResult {
                summary: summary.clone(),
                diff: None,
                acceptance: vec![],
            });
            Ok(())
        }) {
            Ok(run) => {
                self.emit_run(&run);
                let this = self.clone();
                let id = run.id.clone();
                tokio::spawn(async move { this.check(id, true).await });
            }
            Err(error) => tracing::debug!("Run {} could not settle: {error}", live.run_id),
        }
    }

    /// Recomputes a settled run's diff and acceptance output.
    pub fn check_run(&self, run_id: &str) -> Result<HubRun> {
        let run = self.store.hub_run(run_id)?;
        if run.status != HubRunStatus::Settled {
            return Err(conflict("WORKBENCH_HUB_RUN_STATE", "只能检查已完成的运行"));
        }
        if self.checking.lock().map_err(lock_error)?.contains(run_id) {
            return Err(conflict("WORKBENCH_HUB_CHECKING", "验收检查仍在进行"));
        }
        let this = self.this()?;
        let id = run_id.to_owned();
        tokio::spawn(async move { this.check(id, false).await });
        Ok(run)
    }

    /// Computes a settled run's results; `announce` tells the companion
    /// once they are ready, which a recheck the user asked for does not.
    async fn check(self: Arc<Self>, run_id: String, announce: bool) {
        if !self
            .checking
            .lock()
            .map(|mut checking| checking.insert(run_id.clone()))
            .unwrap_or(false)
        {
            return;
        }
        let outcome = self.check_inner(&run_id).await;
        let checked = outcome.is_ok();
        if let Ok(mut checking) = self.checking.lock() {
            checking.remove(&run_id);
        }
        if let Err(error) = outcome {
            tracing::warn!("Checking run {run_id} failed: {error}");
            if let Ok(written) = self.store.append_hub_run_events(
                &run_id,
                vec![(
                    None,
                    HubRunEventKind::Error {
                        message: format!("检查失败：{error}"),
                    },
                )],
            ) {
                self.emit_run_events(&run_id, &written);
            }
        }
        if let Ok(run) = self.store.hub_run(&run_id) {
            self.emit_run(&run);
            if announce && run.status == HubRunStatus::Settled {
                let acceptance = run
                    .result
                    .as_ref()
                    .map(|result| result.acceptance.as_slice())
                    .unwrap_or_default();
                let passed = acceptance
                    .iter()
                    .filter(|check| check.exit_code == Some(0))
                    .count();
                self.emit_notice(
                    &run,
                    HubNoticeKind::Review {
                        checked,
                        files: run
                            .result
                            .as_ref()
                            .and_then(|result| result.diff.as_ref())
                            .map(|diff| diff.files),
                        passed,
                        failed: acceptance.len() - passed,
                    },
                );
            }
        }
    }

    async fn check_inner(&self, run_id: &str) -> Result<()> {
        let run = self.store.hub_run(run_id)?;
        let task = self.store.hub_task(&run.task_id)?.task;
        let worktree = run
            .worktree
            .clone()
            .ok_or_else(|| AppError::Other("The run has no worktree".into()))?;
        let area = &self.paths.area;
        let identity = worktree::user_identity(area, Path::new(&task.repository)).await;
        let snapshot = worktree::snapshot(
            area,
            Path::new(&worktree.path),
            &worktree.base_commit,
            "Coding Hub check",
            &identity,
        )
        .await?;
        let diff = HubDiffStat {
            files: snapshot.diff.files,
            insertions: snapshot.diff.insertions,
            deletions: snapshot.diff.deletions,
        };
        let run = self.store.update_hub_run(run_id, None, |run| {
            if run.status != HubRunStatus::Settled {
                return Err(conflict("WORKBENCH_HUB_RUN_STATE", "运行已经继续"));
            }
            let result = run.result.get_or_insert_with(|| HubRunResult {
                summary: String::new(),
                diff: None,
                acceptance: vec![],
            });
            result.diff = Some(diff.clone());
            result.acceptance.clear();
            Ok(())
        })?;
        self.emit_run(&run);
        let environment = user_environment();
        for command in &task.acceptance {
            let result = match run_shell_line(
                command,
                Path::new(&worktree.path),
                &environment,
                ACCEPTANCE_TIMEOUT,
                ACCEPTANCE_OUTPUT_BYTES,
            )
            .await
            {
                Ok(outcome) => HubAcceptanceResult {
                    command: command.clone(),
                    exit_code: outcome.exit_code,
                    output: if outcome.timed_out {
                        format!("{}\n（超时，已停止）", outcome.output)
                    } else {
                        outcome.output
                    },
                    duration_ms: outcome.duration_ms,
                },
                Err(error) => HubAcceptanceResult {
                    command: command.clone(),
                    exit_code: None,
                    output: error.to_string(),
                    duration_ms: 0,
                },
            };
            let run = self.store.update_hub_run(run_id, None, |run| {
                if run.status != HubRunStatus::Settled {
                    return Err(conflict("WORKBENCH_HUB_RUN_STATE", "运行已经继续"));
                }
                if let Some(stored) = run.result.as_mut() {
                    stored.acceptance.push(result.clone());
                }
                Ok(())
            })?;
            self.emit_run(&run);
        }
        Ok(())
    }

    /// Answers a permission request with one of its options.
    pub async fn answer(
        &self,
        item_id: &str,
        expected_revision: u64,
        answer: &HubInboxAnswer,
    ) -> Result<HubInboxItem> {
        let option = answer
            .option_id
            .clone()
            .ok_or_else(|| AppError::Config("请选择一个选项".into()))?;
        let item = self.store.hub_inbox_item(item_id)?;
        let stale = || {
            conflict(
                "WORKBENCH_HUB_STALE_ANSWER",
                "这条请求已过期或已被回答，请刷新后再试",
            )
        };
        let live = self.live(&item.run_id).ok_or_else(stale)?;
        let generation = live
            .generation
            .lock()
            .map_err(lock_error)?
            .clone()
            .ok_or_else(stale)?;
        let (answered, run) =
            self.store
                .answer_hub_inbox_item(item_id, expected_revision, &generation, answer)?;
        self.emit_inbox(&answered);
        self.emit_run(&run);
        let session = live.session().ok_or_else(stale)?;
        if let Err(error) = session
            .answer_permission(&worker_request_id(&answered.request_id), &option)
            .await
        {
            let marked = self.store.mark_hub_inbox_undelivered(item_id)?;
            self.emit_inbox(&marked);
            return Err(error);
        }
        Ok(answered)
    }

    /// Stops an active run: its turn is cancelled and its process closed.
    pub async fn cancel_run(&self, run_id: &str, expected_revision: u64) -> Result<HubRun> {
        let run = self.store.hub_run(run_id)?;
        if !run.status.active() {
            return Err(conflict("WORKBENCH_HUB_RUN_STATE", "运行已经结束"));
        }
        let live = self.live(run_id);
        if let Some(live) = &live {
            live.cancelled.store(true, Ordering::SeqCst);
        }
        let cancelled = self
            .store
            .update_hub_run(run_id, Some(expected_revision), |run| {
                run.status = HubRunStatus::Cancelled;
                run.process_generation = None;
                Ok(())
            });
        let cancelled = match cancelled {
            Ok(run) => run,
            Err(error) => {
                if let Some(live) = &live {
                    live.cancelled.store(false, Ordering::SeqCst);
                }
                return Err(error);
            }
        };
        self.emit_run(&cancelled);
        if let Some(live) = live {
            let turn = live.turn.lock().ok().and_then(|turn| turn.clone());
            if let (Some(session), Some(turn)) = (live.session(), turn) {
                let _ = session.cancel_turn(&turn).await;
            }
            self.close_live(&live).await;
        }
        self.pump();
        Ok(cancelled)
    }

    /// Sends a follow-up turn to a settled run, reopening its native session
    /// when the worker process is gone.
    pub async fn prompt_run(
        &self,
        run_id: &str,
        expected_revision: u64,
        text: &str,
    ) -> Result<HubRun> {
        if text.trim().is_empty() || text.chars().count() > MAX_PROMPT_CHARS || text.contains('\0')
        {
            return Err(AppError::Config("消息须为 1～32000 个字符".into()));
        }
        let run = self.store.hub_run(run_id)?;
        if run.revision != expected_revision {
            return Err(conflict(
                "WORKBENCH_HUB_RUN_STALE",
                "运行已变化，请刷新后再试",
            ));
        }
        if run.status != HubRunStatus::Settled {
            return Err(conflict(
                "WORKBENCH_HUB_RUN_STATE",
                "只能向已完成的运行继续发送",
            ));
        }
        if self.checking.lock().map_err(lock_error)?.contains(run_id) {
            return Err(conflict("WORKBENCH_HUB_CHECKING", "验收检查仍在进行"));
        }
        if self.store.hub_task(&run.task_id)?.task.closed.is_some() {
            return Err(conflict("WORKBENCH_HUB_TASK_CLOSED", "任务已经结束"));
        }
        let this = self.this()?;
        let live = match self.live(run_id).filter(|live| live.session().is_some()) {
            Some(live) => live,
            None => {
                let native = run.native_session_id.clone().ok_or_else(|| {
                    conflict("WORKBENCH_HUB_RESUME", "这个运行没有可续接的原生会话")
                })?;
                let worktree = run
                    .worktree
                    .clone()
                    .ok_or_else(|| conflict("WORKBENCH_HUB_RESUME", "这个运行没有工作区"))?;
                let live = LiveRun::new(&run);
                self.live
                    .lock()
                    .map_err(lock_error)?
                    .insert(run.id.clone(), live.clone());
                if let Err(error) = self
                    .open_session(&live, &run, &worktree, Some(native))
                    .await
                {
                    self.close_live(&live).await;
                    return Err(error);
                }
                live
            }
        };
        this.begin_turn(&live, run_id, text.to_owned()).await
    }

    /// A text delta; `length` is the row's whole text in UTF-16 units, so a
    /// view can tell whether the delta extends what it shows.
    fn emit_text(&self, run_id: &str, seq: u64, turn: Option<&str>, delta: &str, length: usize) {
        self.emit(
            "hub_run_text",
            run_id,
            serde_json::json!({"runId": run_id, "seq": seq, "turnId": turn, "delta": delta, "length": length}),
        );
    }
}
