//! The hub over a fake worker port: scripted sessions in process, real
//! PostgreSQL (isolated schema) and real Git on temporary repositories.
use super::*;
use crate::domain::stardust::hub::*;
use crate::infra::hub_worker::worktree::{git, GitArea};
use crate::interface::hub_worker::*;
use futures::{future::BoxFuture, FutureExt};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;
use tokio::sync::{oneshot, Notify};

#[derive(Default)]
struct FakeLog {
    opened: u32,
    resumed: Vec<String>,
}

struct FakePort {
    log: Arc<Mutex<FakeLog>>,
    sessions: AtomicU32,
}

struct FakeSession {
    identity: WorkerIdentity,
    workspace: PathBuf,
    observer: WorkerObserver,
    pending: Mutex<HashMap<WorkerRequestId, oneshot::Sender<String>>>,
    cancelled: Notify,
    dead: std::sync::atomic::AtomicBool,
    requests: AtomicU32,
}

impl WorkerPort for FakePort {
    fn open<'a>(
        &'a self,
        launch: WorkerLaunch,
        observer: WorkerObserver,
    ) -> BoxFuture<'a, crate::Result<Arc<dyn WorkerSession>>> {
        async move {
            let n = self.sessions.fetch_add(1, Ordering::SeqCst) + 1;
            let mut log = self.log.lock().unwrap();
            log.opened += 1;
            if let Some(resume) = &launch.resume {
                log.resumed.push(resume.clone());
            }
            let session = Arc::new(FakeSession {
                identity: WorkerIdentity {
                    native_session_id: launch.resume.clone().unwrap_or(format!("fake native {n}")),
                    process_generation: format!("fake_gen_{n}"),
                    config_options: vec![],
                },
                workspace: launch.workspace.clone(),
                observer,
                pending: Mutex::new(HashMap::new()),
                cancelled: Notify::new(),
                dead: std::sync::atomic::AtomicBool::new(false),
                requests: AtomicU32::new(0),
            });
            Ok(session as Arc<dyn WorkerSession>)
        }
        .boxed()
    }
}

impl FakeSession {
    async fn send(&self, turn: &str, event: WorkerEvent) -> crate::Result<()> {
        (self.observer)(WorkerUpdate {
            turn_id: Some(turn.into()),
            event,
        })
        .await
    }
    fn done(outcome: WorkerTurnOutcome) -> WorkerTurnResult {
        WorkerTurnResult {
            outcome,
            stop_reason: Some("end_turn".into()),
            error: (outcome == WorkerTurnOutcome::Failed).then(|| "fake failure".into()),
        }
    }
}

impl WorkerSession for FakeSession {
    fn identity(&self) -> WorkerIdentity {
        self.identity.clone()
    }
    fn prompt<'a>(
        &'a self,
        turn_id: &'a str,
        text: &'a str,
    ) -> BoxFuture<'a, crate::Result<WorkerTurnResult>> {
        async move {
            if self.dead.load(Ordering::SeqCst) {
                return Err(AppError::Other("fake process is gone".into()));
            }
            let mut words = text.split_whitespace();
            match words.next() {
                Some("edit") => {
                    let file = words.next().unwrap_or("edited.txt").to_owned();
                    self.send(turn_id, WorkerEvent::ToolStart {
                        call_id: "c1".into(),
                        tool: "write".into(),
                        input: format!(r#"{{"path":"{file}"}}"#),
                    })
                    .await?;
                    let id = WorkerRequestId::Integer(i64::from(self.requests.fetch_add(1, Ordering::SeqCst)));
                    let (tx, rx) = oneshot::channel();
                    self.pending.lock().unwrap().insert(id.clone(), tx);
                    self.send(turn_id, WorkerEvent::PermissionRequest {
                        request_id: id,
                        call_id: "c1".into(),
                        description: format!("write {file}"),
                        options: vec![
                            WorkerOption { id: "allow".into(), name: "Allow".into(), kind: "allow_once".into() },
                            WorkerOption { id: "reject".into(), name: "Reject".into(), kind: "reject_once".into() },
                        ],
                    })
                    .await?;
                    let choice = tokio::select! {
                        choice = rx => choice.unwrap_or_default(),
                        _ = self.cancelled.notified() => return Ok(Self::done(WorkerTurnOutcome::Cancelled)),
                    };
                    if choice == "allow" {
                        std::fs::write(self.workspace.join(&file), "edited by the fake worker\n").unwrap();
                        self.send(turn_id, WorkerEvent::ToolEnd {
                            call_id: "c1".into(),
                            outcome: WorkerToolOutcome::Succeeded,
                            output: "written".into(),
                        })
                        .await?;
                        self.send(turn_id, WorkerEvent::Text { delta: format!("I wrote {file}.") }).await?;
                    } else {
                        self.send(turn_id, WorkerEvent::ToolEnd {
                            call_id: "c1".into(),
                            outcome: WorkerToolOutcome::NotExecuted,
                            output: "denied".into(),
                        })
                        .await?;
                    }
                    Ok(Self::done(WorkerTurnOutcome::Completed))
                }
                Some("hold") => {
                    self.send(turn_id, WorkerEvent::Text { delta: "holding".into() }).await?;
                    self.cancelled.notified().await;
                    Ok(Self::done(WorkerTurnOutcome::Cancelled))
                }
                Some("fail") => Ok(Self::done(WorkerTurnOutcome::Failed)),
                Some("exit-after") => {
                    self.send(turn_id, WorkerEvent::Text { delta: "bye".into() }).await?;
                    self.dead.store(true, Ordering::SeqCst);
                    let observer = self.observer.clone();
                    tokio::spawn(async move {
                        tokio::time::sleep(Duration::from_millis(100)).await;
                        let _ = observer(WorkerUpdate {
                            turn_id: None,
                            event: WorkerEvent::Exit { code: Some(0), message: "fake exit".into() },
                        })
                        .await;
                    });
                    Ok(Self::done(WorkerTurnOutcome::Completed))
                }
                _ => {
                    self.send(turn_id, WorkerEvent::Text { delta: format!("reply: {text}") }).await?;
                    Ok(Self::done(WorkerTurnOutcome::Completed))
                }
            }
        }
        .boxed()
    }
    fn cancel_turn<'a>(&'a self, _turn_id: &'a str) -> BoxFuture<'a, crate::Result<()>> {
        self.cancelled.notify_waiters();
        self.cancelled.notify_one();
        async { Ok(()) }.boxed()
    }
    fn answer_permission<'a>(
        &'a self,
        request_id: &'a WorkerRequestId,
        option_id: &'a str,
    ) -> BoxFuture<'a, crate::Result<()>> {
        async move {
            let tx = self
                .pending
                .lock()
                .unwrap()
                .remove(request_id)
                .ok_or_else(|| AppError::Other("no such request".into()))?;
            let _ = tx.send(option_id.to_owned());
            Ok(())
        }
        .boxed()
    }
    fn close<'a>(&'a self) -> BoxFuture<'a, crate::Result<()>> {
        self.dead.store(true, Ordering::SeqCst);
        self.cancelled.notify_waiters();
        async { Ok(()) }.boxed()
    }
}

pub(super) struct Fixture {
    root: PathBuf,
    pub(super) source: PathBuf,
    pub(super) hub: Arc<HubService>,
    log: Arc<Mutex<FakeLog>>,
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn area(root: &Path) -> GitArea {
    GitArea {
        control: root.join("fixture-git"),
        worktrees: root.join("fixture-worktrees"),
        user_config: false,
    }
}

async fn commit_all(root: &Path, directory: &Path, message: &str) {
    let area = area(root);
    git(&area, directory, &["add", "-A"]).await.unwrap();
    git(
        &area,
        directory,
        &[
            "-c",
            "user.name=Hub Fixture",
            "-c",
            "user.email=fixture@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "--quiet",
            "-m",
            message,
        ],
    )
    .await
    .unwrap();
}

pub(super) async fn fixture(limit: u8) -> Fixture {
    let root = std::env::temp_dir().join(new_protocol_id("hub_service"));
    std::fs::create_dir_all(&root).unwrap();
    let root = root.canonicalize().unwrap();
    let source = root.join("repo");
    std::fs::create_dir_all(&source).unwrap();
    git(
        &area(&root),
        &source,
        &["init", "--quiet", "--initial-branch=main"],
    )
    .await
    .unwrap();
    std::fs::write(source.join("tracked.txt"), "base\n").unwrap();
    commit_all(&root, &source, "base").await;
    let store = Arc::new(PostgresWorkbenchRepository::new_for_tests().unwrap());
    let log = Arc::new(Mutex::new(FakeLog::default()));
    let port = Arc::new(FakePort {
        log: log.clone(),
        sessions: AtomicU32::new(0),
    });
    let (bus, _) = EventBus::new(1024);
    let config: HubConfigSource = Arc::new(move || {
        let mut config = RuntimeConfig::default();
        config.stardust.workbench.hub.max_parallel_runs = limit;
        config
    });
    let hub = HubService::new(store, config, bus, port, &root).unwrap();
    hub.save_custom_worker(
        "fake",
        None,
        &crate::domain::stardust::hub::HubCustomWorker {
            name: "Fake".into(),
            manifest: WorkerManifest {
                protocol: WorkerProtocolKind::Acp,
                args: vec![],
                install: None,
                detect: None,
                executable: Some(std::env::current_exe().unwrap().to_string_lossy().into()),
                login: WorkerLoginModes {
                    preferred: WorkerLoginKind::Own,
                    own: true,
                    provider: None,
                },
                settings: vec![],
            },
        },
        &HubWorkerChoice {
            enabled: true,
            login: WorkerLoginKind::Own,
            route: None,
            settings: Default::default(),
        },
    )
    .unwrap();
    Fixture {
        root,
        source,
        hub,
        log,
    }
}

impl Fixture {
    fn task(&self, goal: &str, acceptance: &[&str]) -> HubTaskOverview {
        self.hub
            .create_task(&HubTaskDraft {
                title: format!("Task {goal}"),
                goal: goal.into(),
                repository: self.source.to_string_lossy().into(),
                base_ref: "main".into(),
                acceptance: acceptance.iter().map(|c| (*c).into()).collect(),
            })
            .unwrap()
    }
    pub(super) async fn wait(&self, run_id: &str, what: &str, done: impl Fn(&HubRun) -> bool) -> HubRun {
        for _ in 0..400 {
            let run = self.hub.store.hub_run(run_id).unwrap();
            if done(&run) {
                return run;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        panic!(
            "run {run_id} never became {what}: {:?}",
            self.hub.store.hub_run(run_id).unwrap()
        );
    }
    pub(super) async fn checked(&self, run_id: &str, commands: usize) -> HubRun {
        let run = self
            .wait(run_id, "checked", |run| {
                run.result.as_ref().is_some_and(|result| {
                    result.diff.is_some() && result.acceptance.len() == commands
                })
            })
            .await;
        for _ in 0..200 {
            if !self.hub.checking.lock().unwrap().contains(run_id) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        run
    }
    fn kinds(&self, run_id: &str) -> Vec<String> {
        self.hub
            .run_events(run_id, 0, 500)
            .unwrap()
            .iter()
            .map(|event| {
                serde_json::to_value(&event.event).unwrap()["kind"]
                    .as_str()
                    .unwrap()
                    .to_owned()
            })
            .collect()
    }
}

#[tokio::test]
async fn a_run_edits_behind_a_permission_and_merges() {
    let f = fixture(2).await;
    let task = f.task("edit feature.txt", &["echo checked-by-hub"]);
    let run = f.hub.start_run(&task.task.id, "fake", None).unwrap();
    let waiting = f
        .wait(&run.id, "waiting", |run| {
            run.status == HubRunStatus::Waiting
        })
        .await;
    assert!(waiting.worktree.is_some() && waiting.process_generation.is_some());
    let inbox = f.hub.pending_inbox().unwrap();
    assert_eq!(inbox.len(), 1);
    assert_eq!(inbox[0].request.title, "write");
    assert_eq!(
        f.hub.task(&task.task.id).unwrap().overview.status,
        HubTaskStatus::NeedsInput
    );
    let wrong = HubInboxAnswer {
        option_id: Some("maybe".into()),
        text: None,
    };
    assert!(f.hub.answer(&inbox[0].id, 1, &wrong).await.is_err());
    let allow = HubInboxAnswer {
        option_id: Some("allow".into()),
        text: None,
    };
    f.hub.answer(&inbox[0].id, 1, &allow).await.unwrap();
    assert!(
        f.hub.answer(&inbox[0].id, 2, &allow).await.is_err(),
        "answered once"
    );
    f.wait(&run.id, "settled", |run| {
        run.status == HubRunStatus::Settled
    })
    .await;
    let checked = f.checked(&run.id, 1).await;
    let result = checked.result.unwrap();
    assert_eq!(result.summary, "I wrote feature.txt.");
    assert_eq!(result.diff.unwrap().files, 1);
    assert_eq!(result.acceptance[0].exit_code, Some(0));
    assert!(result.acceptance[0].output.contains("checked-by-hub"));
    assert_eq!(
        f.kinds(&run.id),
        [
            "prompt",
            "tool_start",
            "inbox",
            "tool_end",
            "text",
            "settled"
        ]
    );
    assert_eq!(
        f.hub.task(&task.task.id).unwrap().overview.status,
        HubTaskStatus::Review
    );

    let revision = f.hub.store.hub_task(&task.task.id).unwrap().task.revision;
    let report = f.hub.merge(&task.task.id, revision, &run.id).await.unwrap();
    let HubMergeReport::Merged { task: done, .. } = report else {
        panic!("expected a merge, got {report:?}")
    };
    assert_eq!(done.status, HubTaskStatus::Done);
    // The checkout follows the user's Git settings, line endings included.
    assert_eq!(
        std::fs::read_to_string(f.source.join("feature.txt"))
            .unwrap()
            .replace("\r\n", "\n"),
        "edited by the fake worker\n"
    );
    assert!(
        !Path::new(&checked.worktree.unwrap().path).exists(),
        "worktree removed"
    );
    let subject = git(&area(&f.root), &f.source, &["log", "-1", "--format=%s"])
        .await
        .unwrap();
    assert_eq!(subject.trim(), "Task edit feature.txt");
}

#[tokio::test]
async fn the_queue_holds_runs_beyond_the_limit_and_cancel_frees_a_slot() {
    let f = fixture(1).await;
    let first_task = f.task("hold", &[]);
    let second_task = f.task("hold", &[]);
    let first = f.hub.start_run(&first_task.task.id, "fake", None).unwrap();
    f.wait(&first.id, "running", |run| {
        run.status == HubRunStatus::Running
    })
    .await;
    let second = f.hub.start_run(&second_task.task.id, "fake", None).unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(
        f.hub.store.hub_run(&second.id).unwrap().status,
        HubRunStatus::Queued
    );
    let revision = f.hub.store.hub_run(&first.id).unwrap().revision;
    let cancelled = f.hub.cancel_run(&first.id, revision).await.unwrap();
    assert_eq!(cancelled.status, HubRunStatus::Cancelled);
    f.wait(&second.id, "running", |run| {
        run.status == HubRunStatus::Running
    })
    .await;
    assert_eq!(
        f.hub.task(&first_task.task.id).unwrap().overview.status,
        HubTaskStatus::Stopped
    );
    let revision = f.hub.store.hub_run(&second.id).unwrap().revision;
    f.hub.cancel_run(&second.id, revision).await.unwrap();
    assert!(
        f.hub.cancel_run(&second.id, revision + 1).await.is_err(),
        "already ended"
    );
    assert!(!f.kinds(&first.id).contains(&"error".to_owned()));
}

#[tokio::test]
async fn follow_ups_reuse_a_live_worker_or_resume_its_session() {
    let f = fixture(2).await;
    let task = f.task("hello", &[]);
    let run = f.hub.start_run(&task.task.id, "fake", None).unwrap();
    f.checked(&run.id, 0).await;
    let settled = f.hub.store.hub_run(&run.id).unwrap();
    f.hub
        .prompt_run(&run.id, settled.revision, "again")
        .await
        .unwrap();
    let again = f
        .wait(&run.id, "settled again", |r| {
            r.status == HubRunStatus::Settled
                && r.result
                    .as_ref()
                    .is_some_and(|x| x.summary == "reply: again")
        })
        .await;
    assert_eq!(
        f.log.lock().unwrap().opened,
        1,
        "the live worker took the follow-up"
    );
    f.checked(&run.id, 0).await;

    let leaving = f
        .hub
        .prompt_run(
            &run.id,
            f.hub.store.hub_run(&run.id).unwrap().revision,
            "exit-after",
        )
        .await;
    assert!(leaving.is_ok(), "{leaving:?}");
    let gone = f
        .wait(&run.id, "without a process", |r| {
            r.status == HubRunStatus::Settled
                && r.process_generation.is_none()
                && r.revision > again.revision
        })
        .await;
    f.checked(&run.id, 0).await;
    assert!(f.hub.live(&run.id).is_none());
    let revision = f.hub.store.hub_run(&run.id).unwrap().revision;
    f.hub
        .prompt_run(&run.id, revision, "resumed")
        .await
        .unwrap();
    f.wait(&run.id, "settled after resume", |r| {
        r.result
            .as_ref()
            .is_some_and(|x| x.summary == "reply: resumed")
    })
    .await;
    let log = f.log.lock().unwrap();
    assert_eq!(log.opened, 2);
    assert_eq!(log.resumed, [gone.native_session_id.unwrap()]);
}

#[tokio::test]
async fn failures_conflicts_and_discards_leave_the_repository_safe() {
    let f = fixture(2).await;
    let failing = f.task("fail", &[]);
    let run = f.hub.start_run(&failing.task.id, "fake", None).unwrap();
    let failed = f
        .wait(&run.id, "failed", |run| run.status == HubRunStatus::Failed)
        .await;
    assert_eq!(failed.error.as_deref(), Some("fake failure"));
    assert_eq!(
        f.hub.task(&failing.task.id).unwrap().overview.status,
        HubTaskStatus::Failed
    );

    let task = f.task("edit tracked.txt", &[]);
    let run = f.hub.start_run(&task.task.id, "fake", None).unwrap();
    f.wait(&run.id, "waiting", |run| {
        run.status == HubRunStatus::Waiting
    })
    .await;
    let item = f.hub.pending_inbox().unwrap().pop().unwrap();
    f.hub
        .answer(
            &item.id,
            item.revision,
            &HubInboxAnswer {
                option_id: Some("allow".into()),
                text: None,
            },
        )
        .await
        .unwrap();
    let settled = f.checked(&run.id, 0).await;
    std::fs::write(f.source.join("tracked.txt"), "main moved\n").unwrap();
    commit_all(&f.root, &f.source, "main moved").await;
    let revision = f.hub.store.hub_task(&task.task.id).unwrap().task.revision;
    let report = f.hub.merge(&task.task.id, revision, &run.id).await.unwrap();
    assert!(matches!(&report, HubMergeReport::Conflicts { files } if files == &["tracked.txt"]));
    assert_eq!(
        std::fs::read_to_string(f.source.join("tracked.txt")).unwrap(),
        "main moved\n"
    );
    assert_eq!(
        f.hub.task(&task.task.id).unwrap().overview.status,
        HubTaskStatus::Review
    );
    let discarded = f.hub.discard_task(&task.task.id, revision).await.unwrap();
    assert_eq!(discarded.status, HubTaskStatus::Discarded);
    assert!(!Path::new(&settled.worktree.unwrap().path).exists());
    f.hub
        .delete_task(&task.task.id, discarded.task.revision)
        .unwrap();
    assert!(f.hub.store.hub_task(&task.task.id).is_err());
}

#[tokio::test]
async fn a_restart_interrupts_active_runs() {
    let f = fixture(2).await;
    let task = f.task("hold", &[]);
    let run = f.hub.start_run(&task.task.id, "fake", None).unwrap();
    f.wait(&run.id, "running", |run| {
        run.status == HubRunStatus::Running
    })
    .await;
    let (bus, _) = EventBus::new(16);
    let config: HubConfigSource = Arc::new(RuntimeConfig::default);
    let restarted = HubService::new(
        f.hub.store.clone(),
        config,
        bus,
        Arc::new(FakePort {
            log: Arc::default(),
            sessions: AtomicU32::new(0),
        }),
        &f.root,
    )
    .unwrap();
    let run = restarted.store.hub_run(&run.id).unwrap();
    assert_eq!(run.status, HubRunStatus::Interrupted);
    assert_eq!(run.error.as_deref(), Some(RESTART_INTERRUPTED));
    assert!(
        run.native_session_id.is_some(),
        "its native session can be resumed"
    );
}

#[test]
fn plugins_list_presets_first_and_check_choices() {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let f = runtime.block_on(fixture(2));
    let workers = f.hub.workers().unwrap();
    assert_eq!(
        workers.iter().map(|w| w.id.as_str()).collect::<Vec<_>>(),
        ["pi", "claude-code", "codex", "gemini-cli", "fake"]
    );
    assert!(workers[0].revision.is_none() && !workers[0].choice.enabled);
    let provider_for_codex = HubWorkerChoice {
        enabled: true,
        login: WorkerLoginKind::Provider,
        route: Some(HubProviderRoute {
            provider: "p".into(),
            model: "m".into(),
        }),
        settings: Default::default(),
    };
    assert!(f
        .hub
        .save_worker("codex", None, &provider_for_codex)
        .is_err());
    let saved = f.hub.save_worker("pi", None, &provider_for_codex).unwrap();
    assert_eq!(saved.revision, Some(1));
    assert!(
        f.hub.start_run("missing", "codex", None).is_err(),
        "codex is not enabled"
    );
    assert!(f
        .hub
        .save_custom_worker(
            "pi",
            None,
            &f.hub
                .store
                .hub_worker_plugin("fake")
                .unwrap()
                .unwrap()
                .custom
                .unwrap(),
            &provider_for_codex
        )
        .is_err());
    f.hub.delete_worker("pi", 1).unwrap();
    assert!(f.hub.worker("pi").unwrap().revision.is_none());
    drop(f);
}

/// The companion notices sent since `events` subscribed, in order.
fn notices(
    events: &mut tokio::sync::broadcast::Receiver<crate::interface::event_types::AppEvent>,
) -> Vec<Value> {
    let mut found = vec![];
    while let Ok(event) = events.try_recv() {
        if let crate::interface::event_types::AppEvent::Object(event) = event {
            if event.payload["event"] == "hub_notice" {
                found.push(event.payload["notice"].clone());
            }
        }
    }
    found
}

#[tokio::test]
async fn notices_announce_requests_results_and_failures_only() {
    let f = fixture(2).await;
    let mut events = f.hub.bus.subscribe();
    let task = f.task("edit notice.txt", &["echo ok", "exit 3"]);
    let run = f.hub.start_run(&task.task.id, "fake", None).unwrap();
    f.wait(&run.id, "waiting", |run| run.status == HubRunStatus::Waiting)
        .await;
    let item = f.hub.pending_inbox().unwrap().pop().unwrap();
    f.hub
        .answer(
            &item.id,
            item.revision,
            &HubInboxAnswer {
                option_id: Some("allow".into()),
                text: None,
            },
        )
        .await
        .unwrap();
    f.checked(&run.id, 2).await;
    let sent = notices(&mut events);
    assert_eq!(sent.len(), 2, "{sent:?}");
    assert_eq!(sent[0]["kind"], "needs_input");
    assert_eq!(sent[0]["request"], "write");
    assert_eq!(sent[0]["taskTitle"], "Task edit notice.txt");
    assert_eq!(sent[0]["runId"], run.id);
    assert_eq!(sent[1]["kind"], "review");
    assert_eq!(
        (&sent[1]["checked"], &sent[1]["files"], &sent[1]["passed"], &sent[1]["failed"]),
        (&json!(true), &json!(1), &json!(1), &json!(1))
    );

    // A recheck the user asked for and a cancel stay quiet.
    f.hub.check_run(&run.id).unwrap();
    tokio::time::sleep(Duration::from_millis(100)).await;
    f.checked(&run.id, 2).await;
    let held = f.task("hold", &[]);
    let holding = f.hub.start_run(&held.task.id, "fake", None).unwrap();
    f.wait(&holding.id, "running", |run| run.status == HubRunStatus::Running)
        .await;
    let revision = f.hub.store.hub_run(&holding.id).unwrap().revision;
    f.hub.cancel_run(&holding.id, revision).await.unwrap();
    assert!(notices(&mut events).is_empty(), "the user's own actions are not announced");

    let failing = f.task("fail", &[]);
    let failed = f.hub.start_run(&failing.task.id, "fake", None).unwrap();
    f.wait(&failed.id, "failed", |run| run.status == HubRunStatus::Failed)
        .await;
    let sent = notices(&mut events);
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert_eq!((&sent[0]["kind"], &sent[0]["error"]), (&json!("failed"), &json!("fake failure")));
}
