//! Owned lifecycle tests use a controllable port. Genuine RPC/ACP/package tests
//! live beside infrastructure adapters and in the native acceptance fixture.
use super::StardustCodeService;
use crate::infra::database::json_stardust_code::*;
use crate::interface::{new_protocol_id, stardust_code::*};
use crate::{AppError, Result};
use futures::future::BoxFuture;
use serde_json::json;
use std::{
    any::Any,
    collections::HashSet,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};
use tokio::sync::{Notify, mpsc, oneshot};
#[derive(Clone)]
struct Capture(usize);
impl CodeCapturedConnection for Capture {
    fn same_connection(&self, o: &dyn CodeCapturedConnection) -> bool {
        o.as_any()
            .downcast_ref::<Self>()
            .is_some_and(|o| o.0 == self.0)
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}
struct Prompt {
    session_id: String,
    turn_id: String,
    input: String,
    observer: CodeHarnessObserver,
    reply: oneshot::Sender<Result<CodeHarnessTurnResult>>,
}
struct MockPort {
    prompts: mpsc::UnboundedSender<Prompt>,
    captured: AtomicUsize,
    opens: Mutex<Vec<(CodeHarnessLaunch, usize)>>,
    closes: Arc<AtomicUsize>,
    answers: Arc<AtomicUsize>,
    installs: AtomicUsize,
    probe_ready: AtomicBool,
}
struct Connection {
    identity: CodeHarnessIdentity,
    session: String,
    observer: CodeHarnessObserver,
    prompts: mpsc::UnboundedSender<Prompt>,
    stopped: AtomicBool,
    cancelled: Mutex<HashSet<String>>,
    notify: Notify,
    closes: Arc<AtomicUsize>,
    answers: Arc<AtomicUsize>,
}
impl CodeHarnessConnection for Connection {
    fn identity(&self) -> CodeHarnessIdentity {
        self.identity.clone()
    }
    fn prompt<'a>(
        &'a self,
        turn: &'a str,
        input: &'a str,
    ) -> BoxFuture<'a, Result<CodeHarnessTurnResult>> {
        Box::pin(async move {
            let notified = self.notify.notified();
            if self.stopped.load(Ordering::SeqCst) || self.cancelled.lock().unwrap().contains(turn)
            {
                return Err(invalid("cancelled"));
            }
            let (tx, rx) = oneshot::channel();
            self.prompts
                .send(Prompt {
                    session_id: self.session.clone(),
                    turn_id: turn.into(),
                    input: input.into(),
                    observer: self.observer.clone(),
                    reply: tx,
                })
                .map_err(|_| invalid("fixture ended"))?;
            tokio::select! {r=rx=>r.map_err(|_|invalid("fixture reply dropped"))?,_=notified=>Err(invalid("cancelled"))}
        })
    }
    fn cancel_turn<'a>(&'a self, turn: &'a str) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            self.cancelled.lock().unwrap().insert(turn.into());
            self.notify.notify_waiters();
            Ok(())
        })
    }
    fn answer_permission<'a>(
        &'a self,
        _: &'a CodeNativeRequestId,
        _: &'a str,
    ) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            if self.stopped.load(Ordering::SeqCst) {
                return Err(invalid("closed"));
            }
            self.answers.fetch_add(1, Ordering::SeqCst);
            Ok(())
        })
    }
    fn close<'a>(&'a self) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            if !self.stopped.swap(true, Ordering::SeqCst) {
                self.closes.fetch_add(1, Ordering::SeqCst);
            }
            self.notify.notify_waiters();
            Ok(())
        })
    }
}
impl CodeHarnessPort for MockPort {
    fn discover_runtime<'a>(
        &'a self,
        _: &'a CodeRuntimeSelection,
    ) -> BoxFuture<'a, Result<CodeRuntimeDiscovery>> {
        Box::pin(async {
            Ok(CodeRuntimeDiscovery {
                ready: true,
                node_executable: Some("fixture-node".into()),
                npm_executable: Some("fixture-npm".into()),
                node_version: Some("22.19.0".into()),
                npm_version: Some("10".into()),
                diagnostic: None,
            })
        })
    }
    fn install<'a>(
        &'a self,
        r: &'a CodeInstallRequest,
    ) -> BoxFuture<'a, Result<CodeInstalledRuntime>> {
        Box::pin(async move {
            self.installs.fetch_add(1, Ordering::SeqCst);
            Ok(CodeInstalledRuntime {
                node_executable: "fixture-node".into(),
                npm_executable: "fixture-npm".into(),
                entrypoint: "fixture-entry".into(),
                installation_root: "fixture-root".into(),
                package_version: r.kind.version().into(),
            })
        })
    }
    fn probe<'a>(&'a self, p: &'a CodePlugin) -> BoxFuture<'a, Result<CodeProbeReport>> {
        Box::pin(async move { Ok(report(self.probe_ready.load(Ordering::SeqCst), p.kind)) })
    }
    fn remove<'a>(&'a self, _: &'a CodePlugin) -> BoxFuture<'a, Result<()>> {
        Box::pin(async { Ok(()) })
    }
    fn prepare_workspace<'a>(
        &'a self,
        id: &'a str,
        r: &'a CodeWorkspacePrepareRequest,
    ) -> BoxFuture<'a, Result<CodePreparedWorkspace>> {
        Box::pin(async move {
            Ok(CodePreparedWorkspace {
                source_root: r.source_root.clone(),
                worktree_path: format!("{}/{id}", r.source_root),
                branch: format!("codex/{id}"),
                base_ref: r.base_ref.clone().unwrap_or("HEAD".into()),
            })
        })
    }
    fn capture_connection(&self, _: &CodeModelRoute) -> Result<Arc<dyn CodeCapturedConnection>> {
        Ok(Arc::new(Capture(self.captured.load(Ordering::SeqCst))))
    }
    fn open_session<'a>(
        &'a self,
        launch: CodeHarnessLaunch,
        capture: Arc<dyn CodeCapturedConnection>,
        observer: CodeHarnessObserver,
    ) -> BoxFuture<'a, Result<Arc<dyn CodeHarnessConnection>>> {
        Box::pin(async move {
            let n = capture.as_any().downcast_ref::<Capture>().unwrap().0;
            let generation = new_protocol_id("native");
            let native = launch
                .native_session_id
                .clone()
                .unwrap_or_else(|| new_protocol_id("saved"));
            self.opens.lock().unwrap().push((launch.clone(), n));
            Ok(Arc::new(Connection {
                identity: CodeHarnessIdentity {
                    native_session_id: native,
                    process_generation: generation,
                    config_options: vec![],
                    permission_mode: "fixture".into(),
                },
                session: launch.session_id,
                observer,
                prompts: self.prompts.clone(),
                stopped: AtomicBool::new(false),
                cancelled: Mutex::new(HashSet::new()),
                notify: Notify::new(),
                closes: self.closes.clone(),
                answers: self.answers.clone(),
            }) as Arc<dyn CodeHarnessConnection>)
        })
    }
}
struct Fixture {
    root: PathBuf,
    service: Arc<StardustCodeService>,
    port: Arc<MockPort>,
    rx: mpsc::UnboundedReceiver<Prompt>,
    denied: Arc<Mutex<Option<String>>>,
    audit: Arc<Mutex<Vec<CodeGovernanceRequest>>>,
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}
impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(new_protocol_id("stardust-code-test"));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("lumos-owner.bin"), b"unchanged").unwrap();
        let (tx, rx) = mpsc::unbounded_channel();
        let port = Arc::new(MockPort {
            prompts: tx,
            captured: AtomicUsize::new(1),
            opens: Mutex::new(vec![]),
            closes: Arc::new(AtomicUsize::new(0)),
            answers: Arc::new(AtomicUsize::new(0)),
            installs: AtomicUsize::new(0),
            probe_ready: AtomicBool::new(true),
        });
        let denied = Arc::new(Mutex::new(None::<String>));
        let audit = Arc::new(Mutex::new(vec![]));
        let deny = denied.clone();
        let log = audit.clone();
        let host: CodeGovernancePort = Arc::new(move |r| {
            let deny = deny.clone();
            let log = log.clone();
            Box::pin(async move {
                if deny.lock().unwrap().as_ref() == Some(&r.operation) {
                    return Err(AppError::PermissionDenied("fixture denied".into()));
                }
                log.lock().unwrap().push(r);
                Ok(())
            })
        });
        let service = StardustCodeService::new(&root, port.clone(), Some(host)).unwrap();
        let now = now();
        service
            .store
            .transaction(|c| {
                c.plugins.insert("pi".into(), plugin());
                c.workspaces.insert(
                    "workspace".into(),
                    CodeWorkspace {
                        id: "workspace".into(),
                        revision: 1,
                        name: "Fixture".into(),
                        source_root: root.to_string_lossy().into(),
                        base_ref: Some("HEAD".into()),
                        status: CodeWorkspaceStatus::Ready,
                        prepared: Some(CodePreparedWorkspace {
                            source_root: root.to_string_lossy().into(),
                            worktree_path: root.join("owned-worktree").to_string_lossy().into(),
                            branch: "codex/fixture".into(),
                            base_ref: "HEAD".into(),
                        }),
                        error: None,
                        created_at: now.clone(),
                        updated_at: now,
                    },
                );
                Ok(())
            })
            .unwrap();
        Self {
            root,
            service,
            port,
            rx,
            denied,
            audit,
        }
    }
    async fn start(&self, input: &str) -> CodeSession {
        self.service
            .start_session(&CodeStartRequest {
                plugin_id: "pi".into(),
                expected_plugin_revision: self.service.read_plugin("pi").unwrap().revision,
                workspace_id: "workspace".into(),
                expected_workspace_revision: 1,
                route: route(),
                reasoning: None,
                prompt: input.into(),
            })
            .await
            .unwrap()
    }
    async fn next(&mut self) -> Prompt {
        tokio::time::timeout(std::time::Duration::from_secs(5), self.rx.recv())
            .await
            .unwrap()
            .unwrap()
    }
    async fn state(&self, id: &str, p: impl Fn(&CodeSession) -> bool) -> CodeSession {
        tokio::time::timeout(std::time::Duration::from_secs(5), async {
            loop {
                let s = self.service.read_session(id).unwrap();
                if p(&s) {
                    return s;
                }
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap()
    }
    async fn idle(&self, id: &str) {
        tokio::time::timeout(std::time::Duration::from_secs(5), async {
            loop {
                let idle = self.service.driver_idle(id);
                if idle {
                    break;
                }
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
    }
}
fn route() -> CodeModelRoute {
    CodeModelRoute {
        provider: "fixture".into(),
        model: "keyless-model".into(),
    }
}
fn report(ready: bool, kind: CodeHarnessKind) -> CodeProbeReport {
    CodeProbeReport {
        ready,
        node_version: Some("22.19.0".into()),
        package_version: Some(kind.version().into()),
        protocol: "fixture-only".into(),
        capabilities: vec![],
        permission_mode: "fixture".into(),
        diagnostic: (!ready).then(|| "not ready".into()),
    }
}
fn plugin() -> CodePlugin {
    let now = now();
    CodePlugin {
        id: "pi".into(),
        kind: CodeHarnessKind::PiRpc,
        name: "Pi".into(),
        enabled: true,
        installation_status: CodeInstallationStatus::Ready,
        revision: 1,
        config: CodePluginConfig::default(),
        installation: Some(CodeInstalledRuntime {
            node_executable: "fixture-node".into(),
            npm_executable: "fixture-npm".into(),
            entrypoint: "fixture-entry".into(),
            installation_root: "fixture-root".into(),
            package_version: "1.0.0".into(),
        }),
        custom_launch: None,
        probe: Some(report(true, CodeHarnessKind::PiRpc)),
        error: None,
        created_at: now.clone(),
        updated_at: now,
    }
}
fn complete() -> CodeHarnessTurnResult {
    CodeHarnessTurnResult {
        status: CodeTurnStatus::Completed,
        stop_reason: Some("settled".into()),
        error: None,
    }
}
async fn emit(p: &Prompt, event: CodeHarnessEventKind) -> Result<()> {
    (p.observer)(CodeHarnessEvent {
        turn_id: Some(p.turn_id.clone()),
        event,
    })
    .await
}
#[test]
fn strict_requests_and_environment_bounds() {
    assert!(serde_json::from_value::<CodeInstallRequest>(json!({"kind":"pi_rpc"})).is_err());
    assert!(
        serde_json::from_value::<CodeInstallRequest>(
            json!({"kind":"pi_rpc","expectedRevision":null})
        )
        .is_ok()
    );
    assert!(serde_json::from_value::<CodeStartRequest>(json!({"pluginId":"pi","expectedPluginRevision":1,"workspaceId":"w","expectedWorkspaceRevision":1,"route":{"provider":"p","model":"m","apiKey":"secret"},"prompt":"x"})).is_err());
    let mut c = CodePluginConfig::default();
    c.inherited_environment_keys = vec!["NODE_OPTIONS".into()];
    assert!(validate_config(&c).is_err());
    c.inherited_environment_keys = vec!["OPT_IN".into(), "opt_in".into()];
    assert!(validate_config(&c).is_err());
    c.inherited_environment_keys = vec!["OPT_IN".into()];
    assert!(validate_config(&c).is_ok());
}
#[tokio::test]
async fn install_ack_probe_enable_cas_and_governance_are_truthful() {
    let f = Fixture::new();
    let before = std::fs::read(f.service.store.path()).unwrap();
    *f.denied.lock().unwrap() = Some("install".into());
    assert!(
        f.service
            .install_plugin(&CodeInstallRequest {
                kind: CodeHarnessKind::DeepseekAcp,
                expected_revision: None,
                runtime: CodeRuntimeSelection::default()
            })
            .await
            .is_err()
    );
    assert_eq!(std::fs::read(f.service.store.path()).unwrap(), before);
    assert_eq!(f.port.installs.load(Ordering::SeqCst), 0);
    *f.denied.lock().unwrap() = None;
    f.port.probe_ready.store(false, Ordering::SeqCst);
    let ack = f
        .service
        .install_plugin(&CodeInstallRequest {
            kind: CodeHarnessKind::DeepseekAcp,
            expected_revision: None,
            runtime: CodeRuntimeSelection::default(),
        })
        .await
        .unwrap();
    assert_eq!(ack.installation_status, CodeInstallationStatus::Installing);
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        while f
            .service
            .read_plugin("deepseek-harness")
            .unwrap()
            .installation_status
            == CodeInstallationStatus::Installing
        {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    let failed = f.service.read_plugin("deepseek-harness").unwrap();
    assert_eq!(failed.installation_status, CodeInstallationStatus::Failed);
    assert!(!failed.enabled);
    assert!(
        f.service
            .save_plugin(&CodePluginSaveRequest {
                plugin_id: failed.id.clone(),
                expected_revision: failed.revision,
                enabled: true,
                config: failed.config.clone()
            })
            .await
            .is_err()
    );
    f.port.probe_ready.store(true, Ordering::SeqCst);
    let p = f
        .service
        .probe_plugin(&failed.id, failed.revision)
        .await
        .unwrap();
    let enabled = f
        .service
        .save_plugin(&CodePluginSaveRequest {
            plugin_id: p.id.clone(),
            expected_revision: p.revision,
            enabled: true,
            config: p.config.clone(),
        })
        .await
        .unwrap();
    assert!(enabled.enabled);
    let bytes = std::fs::read(f.service.store.path()).unwrap();
    assert!(
        f.service
            .save_plugin(&CodePluginSaveRequest {
                plugin_id: p.id,
                expected_revision: p.revision,
                enabled: false,
                config: p.config
            })
            .await
            .is_err()
    );
    assert_eq!(bytes, std::fs::read(f.service.store.path()).unwrap());
    assert!(
        f.audit
            .lock()
            .unwrap()
            .iter()
            .any(|r| r.operation == "install" && r.arguments.is_some())
    );
}
#[tokio::test]
async fn literal_prompt_permission_consumption_terminal_history_and_next_turn() {
    let mut f = Fixture::new();
    let input = "  first\n{{user}} literal  ";
    let accepted = f.start(input).await;
    assert_eq!(accepted.status, CodeSessionStatus::Starting);
    assert_eq!(accepted.turns[0].status, CodeTurnStatus::Queued);
    let p = f.next().await;
    assert_eq!(p.input, input);
    emit(
        &p,
        CodeHarnessEventKind::Text {
            delta: "prefix ".repeat(600),
        },
    )
    .await
    .unwrap();
    emit(
        &p,
        CodeHarnessEventKind::ToolProposal {
            call_id: "call-1".into(),
            tool: "edit".into(),
            arguments: "{\"file\":\"owned.txt\"}".into(),
        },
    )
    .await
    .unwrap();
    emit(
        &p,
        CodeHarnessEventKind::Permission {
            request_id: CodeNativeRequestId::Integer(42),
            call_id: "call-1".into(),
            description: "Edit owned file".into(),
            options: vec![
                CodePermissionOption {
                    id: "allow-once".into(),
                    name: "Allow once".into(),
                    kind: "allow_once".into(),
                },
                CodePermissionOption {
                    id: "reject-once".into(),
                    name: "Reject".into(),
                    kind: "reject_once".into(),
                },
            ],
        },
    )
    .await
    .unwrap();
    let s = f.service.read_session(&accepted.id).unwrap();
    assert_eq!(s.status, CodeSessionStatus::WaitingPermission);
    let ticket = &s.turns[0].permissions[0];
    let answer = CodePermissionAnswer {
        session_id: s.id.clone(),
        permission_id: ticket.id.clone(),
        expected_revision: ticket.revision,
        option_id: "allow-once".into(),
    };
    f.service.answer_permission(&answer).await.unwrap();
    assert!(f.service.answer_permission(&answer).await.is_err());
    assert_eq!(f.port.answers.load(Ordering::SeqCst), 1);
    emit(
        &p,
        CodeHarnessEventKind::ToolAttempt {
            call_id: "call-1".into(),
        },
    )
    .await
    .unwrap();
    emit(
        &p,
        CodeHarnessEventKind::ToolReceipt {
            call_id: "call-1".into(),
            status: CodeToolStatus::Succeeded,
            output: "changed owned file".into(),
        },
    )
    .await
    .unwrap();
    p.reply.send(Ok(complete())).unwrap();
    let s = f
        .state(&s.id, |s| {
            s.status == CodeSessionStatus::Ready && s.turns[0].status == CodeTurnStatus::Completed
        })
        .await;
    f.idle(&s.id).await;
    let terminal = s.turns[0].clone();
    assert_eq!(
        terminal.permissions[0].status,
        CodePermissionStatus::Consumed
    );
    let second = f
        .service
        .send_message(&CodeSendRequest {
            session_id: s.id.clone(),
            expected_revision: s.revision,
            route: route(),
            reasoning: None,
            prompt: "next".into(),
        })
        .await
        .unwrap();
    let next = f.next().await;
    next.reply.send(Ok(complete())).unwrap();
    let finished = f
        .state(&second.id, |s| {
            s.status == CodeSessionStatus::Ready
                && s.turns.len() == 2
                && s.turns[1].status == CodeTurnStatus::Completed
        })
        .await;
    assert_eq!(finished.turns[0], terminal);
    let page = f.service.read_history(&s.id, 0, 2).unwrap();
    assert_eq!(page.entries[0].seq, 1);
    let cursor = page.next_seq.unwrap();
    let next = f.service.read_history(&s.id, cursor, 128).unwrap();
    assert!(next.entries.iter().all(|e| e.seq > cursor));
    assert_eq!(
        std::fs::read(f.root.join("lumos-owner.bin")).unwrap(),
        b"unchanged"
    );
    f.service
        .close_session(&s.id, finished.revision)
        .await
        .unwrap();
}
#[tokio::test]
async fn cancel_is_individual_late_events_cannot_revive_and_resume_replays_nothing() {
    let mut f = Fixture::new();
    let a = f.start("held A").await;
    let pa = f.next().await;
    let b = f.start("held B").await;
    let pb = f.next().await;
    assert_ne!(pa.session_id, pb.session_id);
    emit(
        &pa,
        CodeHarnessEventKind::Text {
            delta: "saved partial ".repeat(400),
        },
    )
    .await
    .unwrap();
    let s = f.service.read_session(&a.id).unwrap();
    let cancelled = f
        .service
        .cancel_turn(&a.id, &pa.turn_id, s.revision)
        .await
        .unwrap();
    assert_eq!(cancelled.status, CodeSessionStatus::Ready);
    assert_eq!(cancelled.turns[0].status, CodeTurnStatus::Cancelled);
    let frozen = cancelled.turns[0].clone();
    assert!(
        emit(
            &pa,
            CodeHarnessEventKind::Text {
                delta: "late".into()
            }
        )
        .await
        .is_err()
    );
    pb.reply.send(Ok(complete())).unwrap();
    let bdone = f
        .state(&b.id, |s| s.status == CodeSessionStatus::Ready)
        .await;
    f.idle(&b.id).await;
    assert_eq!(f.service.read_session(&a.id).unwrap().turns[0], frozen);
    let closed = f
        .service
        .close_session(&a.id, cancelled.revision)
        .await
        .unwrap();
    assert_eq!(closed.status, CodeSessionStatus::Stopped);
    let opens = f.port.opens.lock().unwrap().len();
    let resume = f
        .service
        .resume_session(&a.id, closed.revision)
        .await
        .unwrap();
    assert_eq!(resume.status, CodeSessionStatus::Starting);
    let resumed = f
        .state(&a.id, |s| s.status == CodeSessionStatus::Ready)
        .await;
    assert_eq!(resumed.turns[0], frozen);
    assert_eq!(f.port.opens.lock().unwrap().len(), opens + 1);
    assert!(f.rx.try_recv().is_err());
    assert!(
        f.port
            .opens
            .lock()
            .unwrap()
            .last()
            .unwrap()
            .0
            .native_session_id
            .is_some()
    );
    f.service
        .close_session(&a.id, resumed.revision)
        .await
        .unwrap();
    f.service
        .close_session(&b.id, bdone.revision)
        .await
        .unwrap();
}
#[tokio::test]
async fn credential_rotation_closes_idle_process_and_preserves_native_history() {
    let mut f = Fixture::new();
    let s = f.start("first").await;
    let p = f.next().await;
    p.reply.send(Ok(complete())).unwrap();
    let idle = f
        .state(&s.id, |s| s.status == CodeSessionStatus::Ready)
        .await;
    f.idle(&s.id).await;
    let native = idle.native_session_id.clone();
    let first_admission = f
        .service
        .store
        .read_record(&s.id)
        .unwrap()
        .history
        .into_iter()
        .find(|e| e.kind == "prompt")
        .unwrap();
    let plugin = f.service.read_plugin("pi").unwrap();
    let mut config = plugin.config.clone();
    config.project_resources = true;
    config.turn_timeout_seconds = 777;
    let updated = f
        .service
        .save_plugin(&CodePluginSaveRequest {
            plugin_id: plugin.id,
            expected_revision: plugin.revision,
            enabled: true,
            config,
        })
        .await
        .unwrap();
    f.port.captured.store(2, Ordering::SeqCst);
    let ack = f
        .service
        .send_message(&CodeSendRequest {
            session_id: s.id.clone(),
            expected_revision: idle.revision,
            route: route(),
            reasoning: None,
            prompt: "second".into(),
        })
        .await
        .unwrap();
    assert_eq!(ack.status, CodeSessionStatus::Starting);
    let next = f.next().await;
    assert_eq!(next.input, "second");
    assert_eq!(f.port.closes.load(Ordering::SeqCst), 1);
    let opens = f.port.opens.lock().unwrap();
    assert_eq!(opens.len(), 2);
    assert_eq!(opens[0].1, 1);
    assert_eq!(opens[1].1, 2);
    assert_eq!(opens[1].0.native_session_id, native);
    assert_eq!(opens[1].0.plugin.revision, updated.revision);
    assert!(opens[1].0.plugin.config.project_resources);
    drop(opens);
    next.reply.send(Ok(complete())).unwrap();
    let done = f
        .state(&s.id, |s| s.status == CodeSessionStatus::Ready)
        .await;
    f.idle(&s.id).await;
    let admissions: Vec<_> = f
        .service
        .store
        .read_record(&s.id)
        .unwrap()
        .history
        .into_iter()
        .filter(|e| e.kind == "prompt")
        .collect();
    assert_eq!(admissions[0], first_admission);
    assert_eq!(
        admissions[0].payload["plugin"]["config"]["projectResources"],
        false
    );
    assert_eq!(
        admissions[1].payload["plugin"]["revision"],
        updated.revision
    );
    assert_eq!(
        admissions[1].payload["plugin"]["config"]["turnTimeoutSeconds"],
        777
    );
    f.service.close_session(&s.id, done.revision).await.unwrap();
}
#[tokio::test]
async fn cancel_can_seal_inflight_records_when_receipt_budget_is_full() {
    let mut f = Fixture::new();
    let s = f.start("held full receipts").await;
    let p = f.next().await;
    f.service
        .store
        .transaction(|c| {
            let r = c.sessions.get_mut(&s.id).unwrap();
            let t = &mut r.session.turns[0];
            for i in 0..4 {
                t.tool_records.push(CodeToolRecord {
                    call_id: format!("filled-{i}"),
                    tool: "read".into(),
                    arguments: "{}".into(),
                    sequence: i + 1,
                    status: CodeToolStatus::Succeeded,
                    output: "x".repeat(MAX_CODE_TOOL_OUTPUT_BYTES),
                });
            }
            t.tool_records.push(CodeToolRecord {
                call_id: "inflight".into(),
                tool: "edit".into(),
                arguments: "{}".into(),
                sequence: 5,
                status: CodeToolStatus::Running,
                output: String::new(),
            });
            bump_turn(t)?;
            bump_session(&mut r.session)
        })
        .unwrap();
    let current = f.service.read_session(&s.id).unwrap();
    let result = f
        .service
        .cancel_turn(&s.id, &p.turn_id, current.revision)
        .await
        .unwrap();
    assert_eq!(result.status, CodeSessionStatus::Ready);
    assert_eq!(result.turns[0].status, CodeTurnStatus::Cancelled);
    assert_eq!(
        result.turns[0].tool_records[4].status,
        CodeToolStatus::UnknownOutcome
    );
    assert_eq!(result.turns[0].tool_records[4].output, "");
    assert_eq!(
        result.turns[0]
            .tool_records
            .iter()
            .map(|r| r.output.len())
            .sum::<usize>(),
        MAX_CODE_TOOL_AGGREGATE_BYTES
    );
    f.service
        .close_session(&s.id, result.revision)
        .await
        .unwrap();
}
#[tokio::test]
async fn restart_seals_full_budget_receipts_without_replay_or_recovery_rewrites() {
    let mut f = Fixture::new();
    let s = f.start("restart held").await;
    let p = f.next().await;
    p.reply.send(Ok(complete())).unwrap();
    let finished = f
        .state(&s.id, |s| s.status == CodeSessionStatus::Ready)
        .await;
    f.idle(&s.id).await;
    f.service
        .close_session(&s.id, finished.revision)
        .await
        .unwrap();
    f.service
        .store
        .transaction(|c| {
            let r = c.sessions.get_mut(&s.id).unwrap();
            r.session.status = CodeSessionStatus::Running;
            r.session.current_turn_id = Some(r.session.turns[0].id.clone());
            let t = &mut r.session.turns[0];
            t.status = CodeTurnStatus::Running;
            for i in 0..4 {
                t.tool_records.push(CodeToolRecord {
                    call_id: format!("filled-{i}"),
                    tool: "read".into(),
                    arguments: "{}".into(),
                    sequence: i + 1,
                    status: CodeToolStatus::Succeeded,
                    output: "x".repeat(MAX_CODE_TOOL_OUTPUT_BYTES),
                });
            }
            t.tool_records.push(CodeToolRecord {
                call_id: "inflight".into(),
                tool: "edit".into(),
                arguments: "{}".into(),
                sequence: 5,
                status: CodeToolStatus::Running,
                output: String::new(),
            });
            t.tool_records.push(CodeToolRecord {
                call_id: "not-dispatched".into(),
                tool: "write".into(),
                arguments: "{}".into(),
                sequence: 6,
                status: CodeToolStatus::Proposed,
                output: String::new(),
            });
            bump_turn(t)?;
            bump_session(&mut r.session)
        })
        .unwrap();
    let reopened = JsonStardustCodeStore::open(f.root.join("Data/Runtime/Stardust/code")).unwrap();
    let recovered = reopened.read_session(&s.id).unwrap();
    assert_eq!(recovered.status, CodeSessionStatus::Interrupted);
    assert_eq!(recovered.turns[0].status, CodeTurnStatus::Interrupted);
    assert_eq!(
        recovered.turns[0].tool_records[4].status,
        CodeToolStatus::UnknownOutcome
    );
    assert_eq!(recovered.turns[0].tool_records[4].output, "");
    assert_eq!(
        recovered.turns[0].tool_records[5].status,
        CodeToolStatus::NotExecuted
    );
    assert_eq!(
        recovered.turns[0]
            .tool_records
            .iter()
            .map(|r| r.output.len())
            .sum::<usize>(),
        MAX_CODE_TOOL_AGGREGATE_BYTES
    );
    let bytes = std::fs::read(reopened.path()).unwrap();
    drop(reopened);
    let reopened = JsonStardustCodeStore::open(f.root.join("Data/Runtime/Stardust/code")).unwrap();
    assert_eq!(reopened.read_session(&s.id).unwrap(), recovered);
    assert_eq!(bytes, std::fs::read(reopened.path()).unwrap());
    assert_eq!(f.port.opens.lock().unwrap().len(), 1);
}
#[tokio::test]
async fn rejected_durable_observer_stops_and_orphan_recovers_after_disk_restore() {
    let mut f = Fixture::new();
    let s = f.start("disk failure").await;
    let p = f.next().await;
    let path = f.service.store.path();
    let original = std::fs::read(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    std::fs::create_dir(&path).unwrap();
    assert!(
        emit(
            &p,
            CodeHarnessEventKind::ToolProposal {
                call_id: "never".into(),
                tool: "write".into(),
                arguments: "{}".into()
            }
        )
        .await
        .is_err()
    );
    p.reply
        .send(Err(invalid("observer failed before dispatch")))
        .unwrap();
    f.idle(&s.id).await;
    assert!(f.service.read_session(&s.id).is_err());
    assert!(f.port.closes.load(Ordering::SeqCst) > 0);
    std::fs::remove_dir(&path).unwrap();
    std::fs::write(&path, original).unwrap();
    let recovered = f.service.read_session(&s.id).unwrap();
    assert_eq!(recovered.status, CodeSessionStatus::Interrupted);
    assert!(recovered.turns[0].tool_records.is_empty());
    assert_eq!(f.port.opens.lock().unwrap().len(), 1);
    let bytes = std::fs::read(&path).unwrap();
    assert_eq!(f.service.read_session(&s.id).unwrap(), recovered);
    assert_eq!(std::fs::read(path).unwrap(), bytes);
}

#[tokio::test]
async fn governed_tool_attempt_rejection_seals_proposal_without_a_receipt_or_effect() {
    let mut f = Fixture::new();
    let s = f.start("proposal only").await;
    let p = f.next().await;
    emit(
        &p,
        CodeHarnessEventKind::ToolProposal {
            call_id: "danger".into(),
            tool: "bash".into(),
            arguments: "{\"command\":\"echo example\"}".into(),
        },
    )
    .await
    .unwrap();
    *f.denied.lock().unwrap() = Some("tool_dispatch".into());
    let error = emit(
        &p,
        CodeHarnessEventKind::ToolAttempt {
            call_id: "danger".into(),
        },
    )
    .await
    .unwrap_err();
    p.reply.send(Err(error)).unwrap();
    let failed = f
        .state(&s.id, |s| s.status == CodeSessionStatus::Failed)
        .await;
    assert_eq!(
        failed.turns[0].tool_records[0].status,
        CodeToolStatus::NotExecuted
    );
    assert!(
        !f.audit
            .lock()
            .unwrap()
            .iter()
            .any(|r| r.operation == "tool_dispatch")
    );
    assert_eq!(
        std::fs::read(f.root.join("lumos-owner.bin")).unwrap(),
        b"unchanged"
    );
}

#[tokio::test]
async fn idle_native_exit_is_authoritative_and_cannot_mutate_completed_turns() {
    let mut f = Fixture::new();
    let s = f.start("complete then crash").await;
    let p = f.next().await;
    let observer = p.observer.clone();
    p.reply.send(Ok(complete())).unwrap();
    let ready = f
        .state(&s.id, |s| s.status == CodeSessionStatus::Ready)
        .await;
    f.idle(&s.id).await;
    let frozen = ready.turns.clone();
    observer(CodeHarnessEvent {
        turn_id: None,
        event: CodeHarnessEventKind::ProcessExit {
            exit_code: Some(23),
            message: "Native coding process exited with code 23".into(),
        },
    })
    .await
    .unwrap();
    let failed = f.service.read_session(&s.id).unwrap();
    assert_eq!(failed.status, CodeSessionStatus::Failed);
    assert_eq!(failed.turns, frozen);
    assert!(
        observer(CodeHarnessEvent {
            turn_id: None,
            event: CodeHarnessEventKind::Diagnostic {
                message: "late".into()
            }
        })
        .await
        .is_err()
    );
    assert_eq!(f.port.opens.lock().unwrap().len(), 1);
    assert!(f.rx.try_recv().is_err());
}

#[tokio::test]
async fn custom_git_environment_references_reject_before_admission_without_catalog_changes() {
    let f = Fixture::new();
    let bytes = std::fs::read(f.service.store.path()).unwrap();
    let before = f.service.list_plugins().unwrap();
    for (key, credential) in [
        ("GIT_CONFIG_COUNT", true),
        ("GIT_CONFIG_VALUE_0", false),
        ("git_config_key_0", true),
        ("Git_Ssh_Command", false),
    ] {
        let launch = CodeCustomLaunch {
            executable: std::env::temp_dir()
                .join("trusted-custom-agent")
                .to_string_lossy()
                .into(),
            args: vec!["--acp".into()],
            credential_environment_key: Some(if credential { key } else { "SELECTED_KEY" }.into()),
            endpoint_environment_key: Some(
                if credential { "SELECTED_ENDPOINT" } else { key }.into(),
            ),
            model_option_value: Some("opaque actual advertised value".into()),
        };
        assert!(
            f.service
                .register_custom_plugin(&CodeCustomRegisterRequest {
                    id: "custom-git-scope".into(),
                    name: "My ACP".into(),
                    expected_revision: None,
                    launch,
                    config: CodePluginConfig {
                        default_route: Some(route()),
                        ..Default::default()
                    },
                })
                .await
                .is_err(),
            "reserved Git environment reference was admitted: {key}"
        );
        assert_eq!(bytes, std::fs::read(f.service.store.path()).unwrap());
        assert_eq!(before, f.service.list_plugins().unwrap());
        assert!(f.audit.lock().unwrap().is_empty());
        assert_eq!(f.port.installs.load(Ordering::SeqCst), 0);
        assert!(f.port.opens.lock().unwrap().is_empty());
    }
}

#[tokio::test]
async fn custom_registration_is_real_probe_gated_and_model_binding_is_explicit() {
    let f = Fixture::new();
    let launch = CodeCustomLaunch {
        executable: std::env::temp_dir()
            .join("trusted-custom-agent")
            .to_string_lossy()
            .into(),
        args: vec!["--acp".into()],
        credential_environment_key: Some("SELECTED_KEY".into()),
        endpoint_environment_key: Some("SELECTED_ENDPOINT".into()),
        model_option_value: Some("opaque actual advertised value".into()),
    };
    let registered = f
        .service
        .register_custom_plugin(&CodeCustomRegisterRequest {
            id: "custom".into(),
            name: "My ACP".into(),
            expected_revision: None,
            launch,
            config: CodePluginConfig {
                default_route: Some(route()),
                ..Default::default()
            },
        })
        .await
        .unwrap();
    assert_eq!(registered.kind, CodeHarnessKind::CustomAcp);
    assert_eq!(
        registered.installation_status,
        CodeInstallationStatus::Installing
    );
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        while f.service.read_plugin("custom").unwrap().installation_status
            == CodeInstallationStatus::Installing
        {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    let p = f.service.read_plugin("custom").unwrap();
    let p = f
        .service
        .save_plugin(&CodePluginSaveRequest {
            plugin_id: p.id.clone(),
            expected_revision: p.revision,
            enabled: true,
            config: p.config.clone(),
        })
        .await
        .unwrap();
    let bytes = std::fs::read(f.service.store.path()).unwrap();
    assert!(
        f.service
            .start_session(&CodeStartRequest {
                plugin_id: p.id,
                expected_plugin_revision: p.revision,
                workspace_id: "workspace".into(),
                expected_workspace_revision: 1,
                route: CodeModelRoute {
                    provider: "other".into(),
                    model: "same".into()
                },
                reasoning: None,
                prompt: "mismatch must not launch".into()
            })
            .await
            .is_err()
    );
    assert_eq!(bytes, std::fs::read(f.service.store.path()).unwrap());
    assert_eq!(f.port.opens.lock().unwrap().len(), 0);
    assert_eq!(f.port.installs.load(Ordering::SeqCst), 0);
}

#[test]
fn catalog_recovery_cleans_only_exact_regular_owned_publications_and_isolates_corruption() {
    let f = Fixture::new();
    let path = f.service.store.path();
    let root = path.parent().unwrap();
    let valid = root.join("state.code-save_123_1.tmp");
    let unrelated = root.join("state.code-save_not-an-id.tmp");
    std::fs::write(&valid, b"unfinished").unwrap();
    std::fs::write(&unrelated, b"preserved").unwrap();
    let bytes = std::fs::read(&path).unwrap();
    JsonStardustCodeStore::open(root).unwrap();
    assert!(!valid.exists());
    assert_eq!(std::fs::read(&unrelated).unwrap(), b"preserved");
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
    std::fs::write(&path, b"corrupt").unwrap();
    assert!(JsonStardustCodeStore::open(root).is_err());
    assert_eq!(
        std::fs::read(f.root.join("lumos-owner.bin")).unwrap(),
        b"unchanged"
    );
}

#[test]
fn catalog_recovery_rejects_owned_symlink_without_deleting_its_target() {
    let f = Fixture::new();
    let path = f.service.store.path();
    let root = path.parent().unwrap();
    let target = f.root.join("external-preserved.bin");
    std::fs::write(&target, b"keep").unwrap();
    let owned = root.join("state.code-save_123_1.tmp");
    #[cfg(unix)]
    let linked = std::os::unix::fs::symlink(&target, &owned);
    #[cfg(windows)]
    let linked = std::os::windows::fs::symlink_file(&target, &owned);
    match linked {
        Ok(()) => {
            assert!(JsonStardustCodeStore::open(root).is_err());
            assert!(
                std::fs::symlink_metadata(&owned)
                    .unwrap()
                    .file_type()
                    .is_symlink()
            );
            assert_eq!(std::fs::read(&target).unwrap(), b"keep");
        }
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
            eprintln!("Native symlink creation unavailable: {e}")
        }
        Err(e) => panic!("Unexpected symlink fixture error: {e}"),
    }
}
