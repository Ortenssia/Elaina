use crate::infra::database::json_stardust_code::*;
use crate::interface::{new_protocol_id, stardust_code::*};
use crate::{AppError, Result};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    path::Path,
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

struct Pending {
    turn_id: Option<String>,
    text: String,
    last: Instant,
}
struct Driver {
    generation: String,
    captured: Arc<dyn CodeCapturedConnection>,
    plugin: CodePlugin,
    route: CodeModelRoute,
    reasoning: Option<String>,
    connection: Mutex<Option<Arc<dyn CodeHarnessConnection>>>,
    cancelled: AtomicBool,
    busy: AtomicBool,
    pending: Mutex<Pending>,
    settled: tokio::sync::Notify,
}
impl Driver {
    fn new(
        plugin: CodePlugin,
        route: CodeModelRoute,
        reasoning: Option<String>,
        captured: Arc<dyn CodeCapturedConnection>,
    ) -> Arc<Self> {
        Arc::new(Self {
            generation: new_protocol_id("process"),
            captured,
            plugin,
            route,
            reasoning,
            connection: Mutex::new(None),
            settled: tokio::sync::Notify::new(),
            cancelled: AtomicBool::new(false),
            busy: AtomicBool::new(true),
            pending: Mutex::new(Pending {
                turn_id: None,
                text: String::new(),
                last: Instant::now(),
            }),
        })
    }
    fn connection(&self) -> Result<Arc<dyn CodeHarnessConnection>> {
        self.connection
            .lock()
            .map_err(poisoned)?
            .clone()
            .ok_or_else(|| invalid("Coding process is not ready"))
    }
}
pub struct StardustCodeService {
    pub store: Arc<JsonStardustCodeStore>,
    harness: Arc<dyn CodeHarnessPort>,
    governance: OnceLock<CodeGovernancePort>,
    drivers: Mutex<HashMap<String, Arc<Driver>>>,
    operations: Mutex<HashSet<String>>,
}
impl StardustCodeService {
    pub fn new(
        root: &Path,
        harness: Arc<dyn CodeHarnessPort>,
        governance: Option<CodeGovernancePort>,
    ) -> Result<Arc<Self>> {
        let service = Arc::new(Self {
            store: Arc::new(JsonStardustCodeStore::open(
                root.join("Data/Runtime/Stardust/code"),
            )?),
            harness,
            governance: OnceLock::new(),
            drivers: Mutex::new(HashMap::new()),
            operations: Mutex::new(HashSet::new()),
        });
        if let Some(g) = governance {
            service.attach_governance(g)?;
        }
        Ok(service)
    }
    pub fn attach_governance(&self, g: CodeGovernancePort) -> Result<()> {
        self.governance
            .set(g)
            .map_err(|_| invalid("Code governance is already composed"))
    }
    async fn authorize(&self, r: CodeGovernanceRequest) -> Result<()> {
        self.governance.get().ok_or_else(|| {
            AppError::PermissionDenied("Code execution governance is unavailable".into())
        })?(r)
        .await
    }
    pub fn plugin_catalog(&self) -> Vec<CodePluginCatalogEntry> {
        [CodeHarnessKind::PiRpc, CodeHarnessKind::DeepseekAcp]
            .into_iter()
            .map(|kind| CodePluginCatalogEntry {
                kind,
                id: kind.plugin_id().into(),
                name: kind.name().into(),
                package: kind.package().into(),
                version: kind.version().into(),
                minimum_node_version: "22.19.0".into(),
            })
            .collect()
    }
    pub fn list_plugins(&self) -> Result<Vec<CodePlugin>> {
        let ops = self.operations.lock().map_err(poisoned)?;
        let catalog = self.store.snapshot()?;
        for p in catalog.plugins.values().filter(|p| {
            matches!(
                p.installation_status,
                CodeInstallationStatus::Installing | CodeInstallationStatus::Removing
            )
        }) {
            if !ops.contains(&format!("plugin:{}", p.id)) {
                self.store.transaction(|c| { let p = c.plugins.get_mut(&p.id).unwrap();p.enabled=false;p.installation_status=CodeInstallationStatus::Failed;p.error=Some("Native installation stopped before its result could be saved. Probe or reinstall explicitly.".into());bump_plugin(p) })?;
            }
        }
        self.store.list_plugins()
    }
    pub fn read_plugin(&self, id: &str) -> Result<CodePlugin> {
        self.list_plugins()?;
        self.store.read_plugin(id)
    }
    pub fn list_workspaces(&self) -> Result<Vec<CodeWorkspace>> {
        let ops = self.operations.lock().map_err(poisoned)?;
        for w in self
            .store
            .list_workspaces()?
            .into_iter()
            .filter(|w| w.status == CodeWorkspaceStatus::Preparing)
        {
            if !ops.contains(&format!("workspace:{}", w.id)) {
                self.store.transaction(|c| {let w=c.workspaces.get_mut(&w.id).unwrap();w.status=CodeWorkspaceStatus::Failed;w.error=Some("Git preparation stopped before the result could be saved. Inspect the owned worktree before creating another.".into());w.revision=next(w.revision)?;w.updated_at=now();Ok(())})?;
            }
        }
        self.store.list_workspaces()
    }
    pub fn read_workspace(&self, id: &str) -> Result<CodeWorkspace> {
        self.list_workspaces()?;
        self.store.read_workspace(id)
    }
    pub async fn discover_runtime(&self, r: &CodeRuntimeSelection) -> Result<CodeRuntimeDiscovery> {
        for p in [&r.node_executable, &r.npm_executable]
            .into_iter()
            .flatten()
        {
            if p.len() > 4096 || p.chars().any(char::is_control) {
                return Err(invalid("Invalid runtime executable selection"));
            }
        }
        self.harness.discover_runtime(r).await
    }
    pub async fn install_plugin(self: &Arc<Self>, r: &CodeInstallRequest) -> Result<CodePlugin> {
        if r.kind == CodeHarnessKind::CustomAcp {
            return Err(invalid(
                "Custom ACP must be registered with an explicit executable",
            ));
        }
        let id = r.kind.plugin_id();
        let old = self.store.snapshot()?.plugins.get(id).cloned();
        check_expected(old.as_ref().map(|p| p.revision), r.expected_revision)?;
        let mut auth = scope("install", id, None);
        auth.arguments = Some(serde_json::to_value(r)?);
        self.authorize(auth).await?;
        let mut ops = self.operations.lock().map_err(poisoned)?;
        if !ops.insert(format!("plugin:{id}")) {
            return Err(invalid("Plugin operation already active"));
        }
        let admitted = self.store.transaction(|c| {
            check_expected(c.plugins.get(id).map(|p| p.revision), r.expected_revision)?;
            if c.sessions
                .values()
                .any(|s| s.session.plugin.id == id && s.session.status.active())
            {
                return Err(invalid("Close this plugin's sessions before reinstalling"));
            }
            let now = now();
            let mut p = old.unwrap_or(CodePlugin {
                id: id.into(),
                kind: r.kind,
                name: r.kind.name().into(),
                enabled: false,
                installation_status: CodeInstallationStatus::Installing,
                revision: 0,
                config: CodePluginConfig::default(),
                installation: None,
                custom_launch: None,
                probe: None,
                error: None,
                created_at: now.clone(),
                updated_at: now,
            });
            p.enabled = false;
            p.installation_status = CodeInstallationStatus::Installing;
            p.error = None;
            p.probe = None;
            bump_plugin(&mut p)?;
            c.plugins.insert(id.into(), p.clone());
            Ok(p)
        });
        let p = match admitted {
            Ok(p) => p,
            Err(e) => {
                ops.remove(&format!("plugin:{id}"));
                return Err(e);
            }
        };
        drop(ops);
        let service = self.clone();
        let request = r.clone();
        let snapshot = p.clone();
        tokio::spawn(async move {
            let result = service.harness.install(&request).await;
            let result = match result {
                Ok(runtime) => {
                    let mut p = snapshot.clone();
                    p.installation = Some(runtime.clone());
                    service
                        .harness
                        .probe(&p)
                        .await
                        .map(|probe| (Some(runtime), probe))
                }
                Err(e) => Err(e),
            };
            service.finish_install(&snapshot, result);
        });
        Ok(p)
    }
    pub async fn register_custom_plugin(
        self: &Arc<Self>,
        r: &CodeCustomRegisterRequest,
    ) -> Result<CodePlugin> {
        if !valid_id(&r.id)
            || matches!(r.id.as_str(), "pi" | "deepseek-harness")
            || !label(&r.name, 80)
        {
            return Err(invalid("Invalid custom plugin identity"));
        }
        validate_custom(&r.launch)?;
        validate_config(&r.config)?;
        check_expected(
            self.store
                .snapshot()?
                .plugins
                .get(&r.id)
                .map(|p| p.revision),
            r.expected_revision,
        )?;
        let mut auth = scope("register_custom", &r.id, None);
        auth.arguments = Some(serde_json::to_value(r)?);
        self.authorize(auth).await?;
        let mut ops = self.operations.lock().map_err(poisoned)?;
        let key = format!("plugin:{}", r.id);
        if !ops.insert(key.clone()) {
            return Err(invalid("Plugin operation already active"));
        }
        let admitted = self.store.transaction(|c| {
            check_expected(
                c.plugins.get(&r.id).map(|p| p.revision),
                r.expected_revision,
            )?;
            if c.sessions
                .values()
                .any(|s| s.session.plugin.id == r.id && s.session.status.active())
            {
                return Err(invalid(
                    "Close the custom plugin's sessions before replacing its launch configuration",
                ));
            }
            let now = now();
            let p = CodePlugin {
                id: r.id.clone(),
                kind: CodeHarnessKind::CustomAcp,
                name: r.name.clone(),
                enabled: false,
                installation_status: CodeInstallationStatus::Installing,
                revision: next(r.expected_revision.unwrap_or(0))?,
                config: r.config.clone(),
                installation: None,
                custom_launch: Some(r.launch.clone()),
                probe: None,
                error: None,
                created_at: c
                    .plugins
                    .get(&r.id)
                    .map_or(now.clone(), |p| p.created_at.clone()),
                updated_at: now,
            };
            c.plugins.insert(r.id.clone(), p.clone());
            Ok(p)
        });
        let p = match admitted {
            Ok(p) => p,
            Err(e) => {
                ops.remove(&key);
                return Err(e);
            }
        };
        drop(ops);
        let service = self.clone();
        let snapshot = p.clone();
        tokio::spawn(async move {
            let result = service.harness.probe(&snapshot).await.map(|p| (None, p));
            service.finish_install(&snapshot, result);
        });
        Ok(p)
    }
    fn finish_install(
        &self,
        snapshot: &CodePlugin,
        result: Result<(Option<CodeInstalledRuntime>, CodeProbeReport)>,
    ) {
        let _ = self.store.transaction(|c| {
            let p = c
                .plugins
                .get_mut(&snapshot.id)
                .ok_or_else(|| missing("plugin", &snapshot.id))?;
            if p.revision != snapshot.revision {
                return Err(conflict("Plugin changed while installation was active"));
            }
            match result {
                Ok((runtime, probe)) => {
                    p.installation = runtime;
                    p.installation_status = if probe.ready {
                        CodeInstallationStatus::Ready
                    } else {
                        CodeInstallationStatus::Failed
                    };
                    p.error = if probe.ready {
                        None
                    } else {
                        Some(clip(
                            probe
                                .diagnostic
                                .as_deref()
                                .unwrap_or("Native protocol probe failed"),
                            8000,
                        ))
                    };
                    p.probe = Some(probe);
                }
                Err(e) => {
                    p.installation_status = CodeInstallationStatus::Failed;
                    p.error = Some(clip(&e.to_string(), 8000));
                }
            }
            bump_plugin(p)
        });
        if let Ok(mut ops) = self.operations.lock() {
            ops.remove(&format!("plugin:{}", snapshot.id));
        }
    }
    pub async fn probe_plugin(&self, id: &str, expected: u64) -> Result<CodePlugin> {
        let p = self.store.read_plugin(id)?;
        check_expected(Some(p.revision), Some(expected))?;
        self.authorize(scope("probe", id, None)).await?;
        {
            let mut ops = self.operations.lock().map_err(poisoned)?;
            if !ops.insert(format!("plugin:{id}")) {
                return Err(invalid("Plugin operation already active"));
            }
        }
        let result = self.harness.probe(&p).await;
        let saved = self.store.transaction(|c| {
            let p = c.plugins.get_mut(id).ok_or_else(|| missing("plugin", id))?;
            check_expected(Some(p.revision), Some(expected))?;
            match result {
                Ok(probe) => {
                    p.installation_status = if probe.ready {
                        CodeInstallationStatus::Ready
                    } else {
                        CodeInstallationStatus::Failed
                    };
                    if !probe.ready {
                        p.enabled = false;
                    }
                    p.error = probe.diagnostic.clone().filter(|_| !probe.ready);
                    p.probe = Some(probe);
                }
                Err(e) => {
                    p.enabled = false;
                    p.installation_status = CodeInstallationStatus::Failed;
                    p.error = Some(clip(&e.to_string(), 8000));
                }
            }
            bump_plugin(p)?;
            Ok(p.clone())
        });
        self.operations
            .lock()
            .map_err(poisoned)?
            .remove(&format!("plugin:{id}"));
        saved
    }
    pub async fn save_plugin(self: &Arc<Self>, r: &CodePluginSaveRequest) -> Result<CodePlugin> {
        validate_config(&r.config)?;
        if self
            .operations
            .lock()
            .map_err(poisoned)?
            .contains(&format!("plugin:{}", r.plugin_id))
        {
            return Err(invalid("Plugin operation is active"));
        }
        let p = self.store.transaction(|c| {
            let p = c
                .plugins
                .get_mut(&r.plugin_id)
                .ok_or_else(|| missing("plugin", &r.plugin_id))?;
            check_expected(Some(p.revision), Some(r.expected_revision))?;
            if r.enabled
                && (p.installation_status != CodeInstallationStatus::Ready
                    || !p.probe.as_ref().is_some_and(|p| p.ready))
            {
                return Err(invalid(
                    "Probe the actual native runtime before enabling this plugin",
                ));
            }
            p.enabled = r.enabled;
            p.config = r.config.clone();
            bump_plugin(p)?;
            Ok(p.clone())
        })?;
        if !p.enabled {
            let sessions = self.store.list_sessions()?;
            for s in sessions
                .into_iter()
                .filter(|s| s.plugin.id == p.id && s.status.active())
            {
                let _ = self.close_session(&s.id, s.revision).await;
            }
        }
        Ok(p)
    }
    pub async fn remove_plugin(self: &Arc<Self>, id: &str, expected: u64) -> Result<bool> {
        let p = self.store.read_plugin(id)?;
        check_expected(Some(p.revision), Some(expected))?;
        self.authorize(scope("remove", id, None)).await?;
        {
            let mut ops = self.operations.lock().map_err(poisoned)?;
            if !ops.insert(format!("plugin:{id}")) {
                return Err(invalid("Plugin operation already active"));
            }
        }
        let admitted = self.store.transaction(|c| {
            let p = c.plugins.get_mut(id).ok_or_else(|| missing("plugin", id))?;
            check_expected(Some(p.revision), Some(expected))?;
            p.enabled = false;
            p.installation_status = CodeInstallationStatus::Removing;
            bump_plugin(p)?;
            Ok(p.clone())
        });
        let result = async {
            let p = admitted?;
            for s in self
                .store
                .list_sessions()?
                .into_iter()
                .filter(|s| s.plugin.id == id && s.status.active())
            {
                self.close_session(&s.id, s.revision).await?;
            }
            self.harness.remove(&p).await?;
            self.store.transaction(|c| {
                if c.plugins.get(id).is_some_and(|x| x.revision == p.revision) {
                    c.plugins.remove(id);
                    Ok(true)
                } else {
                    Err(conflict("Plugin changed while removing"))
                }
            })
        }
        .await;
        self.operations
            .lock()
            .map_err(poisoned)?
            .remove(&format!("plugin:{id}"));
        result
    }
    pub async fn prepare_workspace(
        self: &Arc<Self>,
        r: &CodeWorkspacePrepareRequest,
    ) -> Result<CodeWorkspace> {
        if !label(&r.name, 80)
            || !Path::new(&r.source_root).is_absolute()
            || r.source_root.len() > 4096
            || r.source_root.chars().any(char::is_control)
            || r.base_ref
                .as_ref()
                .is_some_and(|s| !label(s, 256) || s.starts_with('-'))
        {
            return Err(invalid("Invalid Git workspace request"));
        }
        let mut auth = scope("prepare_workspace", "", None);
        auth.workspace_root = Some(r.source_root.clone());
        auth.arguments = Some(serde_json::to_value(r)?);
        self.authorize(auth).await?;
        let id = new_protocol_id("workspace");
        let timestamp = now();
        let w = CodeWorkspace {
            id: id.clone(),
            revision: 1,
            name: r.name.clone(),
            source_root: r.source_root.clone(),
            base_ref: r.base_ref.clone(),
            status: CodeWorkspaceStatus::Preparing,
            prepared: None,
            error: None,
            created_at: timestamp.clone(),
            updated_at: timestamp,
        };
        let mut ops = self.operations.lock().map_err(poisoned)?;
        ops.insert(format!("workspace:{id}"));
        let admitted = self.store.transaction(|c| {
            c.workspaces.insert(id.clone(), w.clone());
            Ok(())
        });
        if let Err(error) = admitted {
            ops.remove(&format!("workspace:{id}"));
            return Err(error);
        }
        drop(ops);
        let service = self.clone();
        let request = r.clone();
        tokio::spawn(async move {
            let result = service.harness.prepare_workspace(&id, &request).await;
            let _ = service.store.transaction(|c| {
                let w = c
                    .workspaces
                    .get_mut(&id)
                    .ok_or_else(|| missing("workspace", &id))?;
                match result {
                    Ok(prepared) => {
                        w.source_root = prepared.source_root.clone();
                        w.prepared = Some(prepared);
                        w.status = CodeWorkspaceStatus::Ready;
                    }
                    Err(e) => {
                        w.status = CodeWorkspaceStatus::Failed;
                        w.error = Some(clip(&e.to_string(), 8000));
                    }
                }
                w.revision = next(w.revision)?;
                w.updated_at = now();
                Ok(())
            });
            if let Ok(mut ops) = service.operations.lock() {
                ops.remove(&format!("workspace:{id}"));
            }
        });
        Ok(w)
    }
    pub fn list_sessions(&self) -> Result<Vec<CodeSessionSummary>> {
        let drivers = self.drivers.lock().map_err(poisoned)?;
        for s in self.store.list_sessions()? {
            self.reconcile(&s.id, &drivers)?;
        }
        Ok(self
            .store
            .list_sessions()?
            .into_iter()
            .map(summary)
            .collect())
    }
    pub fn read_session(&self, id: &str) -> Result<CodeSession> {
        let drivers = self.drivers.lock().map_err(poisoned)?;
        self.reconcile(id, &drivers)
    }
    fn reconcile(&self, id: &str, drivers: &HashMap<String, Arc<Driver>>) -> Result<CodeSession> {
        let s = self.store.read_session(id)?;
        if s.status.active() && !drivers.contains_key(id) {
            self.store.transaction(|c|{let r=c.sessions.get_mut(id).ok_or_else(||missing("session",id))?;interrupt_session(&mut r.session,"The native process is no longer active. Resume explicitly without replaying old prompts.");bump_session(&mut r.session)?;Ok(r.session.clone())})
        } else {
            Ok(s)
        }
    }
    pub fn read_history(&self, id: &str, after_seq: u64, limit: usize) -> Result<CodeHistoryPage> {
        if !(1..=128).contains(&limit) {
            return Err(invalid("Code history page limit must be 1–128"));
        }
        self.read_session(id)?;
        let r = self.store.read_record(id)?;
        let entries: Vec<_> = r
            .history
            .iter()
            .filter(|e| e.seq > after_seq)
            .take(limit)
            .cloned()
            .collect();
        let next_seq = entries
            .last()
            .filter(|last| r.history.last().is_some_and(|e| e.seq > last.seq))
            .map(|e| e.seq);
        Ok(CodeHistoryPage { entries, next_seq })
    }
    pub async fn start_session(self: &Arc<Self>, r: &CodeStartRequest) -> Result<CodeSession> {
        validate_prompt(&r.prompt)?;
        validate_route(&r.route)?;
        validate_reasoning(&r.reasoning)?;
        let plugin = self.store.read_plugin(&r.plugin_id)?;
        check_expected(Some(plugin.revision), Some(r.expected_plugin_revision))?;
        validate_enabled(&plugin, &r.route)?;
        let workspace = self.store.read_workspace(&r.workspace_id)?;
        check_expected(
            Some(workspace.revision),
            Some(r.expected_workspace_revision),
        )?;
        if workspace.status != CodeWorkspaceStatus::Ready {
            return Err(invalid(
                "Prepare an independent Git worktree before starting a coding session",
            ));
        }
        let captured = self.harness.capture_connection(&r.route)?;
        let id = new_protocol_id("code");
        let turn = new_turn(&r.prompt, &r.route, &r.reasoning);
        let mut auth = scope("start", &plugin.id, Some(&id));
        auth.workspace_root = workspace.prepared.as_ref().map(|w| w.worktree_path.clone());
        auth.route = Some(r.route.clone());
        auth.turn_id = Some(turn.id.clone());
        self.authorize(auth).await?;
        let mut drivers = self.drivers.lock().map_err(poisoned)?;
        if drivers.len() >= 4 {
            return Err(invalid(
                "Four coding processes are already active; close one first",
            ));
        }
        let driver = Driver::new(
            plugin.clone(),
            r.route.clone(),
            r.reasoning.clone(),
            captured,
        );
        let now = now();
        let s = CodeSession {
            id: id.clone(),
            title: clip(r.prompt.lines().next().unwrap_or("Code session"), 256),
            plugin: plugin.clone(),
            workspace: workspace.clone(),
            route: r.route.clone(),
            reasoning: r.reasoning.clone(),
            status: CodeSessionStatus::Starting,
            seq: 0,
            revision: 1,
            native_session_id: None,
            process_generation: None,
            current_turn_id: Some(turn.id.clone()),
            config_options: vec![],
            turns: vec![turn.clone()],
            error: None,
            created_at: now.clone(),
            updated_at: now,
        };
        self.store.transaction(|c| {
            if c.plugins.get(&plugin.id) != Some(&plugin)
                || c.workspaces.get(&workspace.id) != Some(&workspace)
            {
                return Err(conflict(
                    "Plugin or workspace changed before session admission",
                ));
            }
            let mut record = CodeSessionRecord {
                session: s.clone(),
                history: vec![],
            };
            let payload=json!({"prompt":turn.prompt,"route":turn.route,"reasoning":turn.reasoning,"plugin":record.session.plugin.clone(),"workspace":record.session.workspace.clone()});
            append_history(
                &mut record,
                Some(turn.id.clone()),
                "prompt",
                payload,
            )?;
            c.sessions.insert(id.clone(), record);
            Ok(())
        })?;
        drivers.insert(id.clone(), driver.clone());
        drop(drivers);
        let service = self.clone();
        tokio::spawn(async move {
            service.run_turn(id, driver, turn.id, true).await;
        });
        Ok(s)
    }
    pub async fn send_message(self: &Arc<Self>, r: &CodeSendRequest) -> Result<CodeSession> {
        validate_prompt(&r.prompt)?;
        validate_route(&r.route)?;
        validate_reasoning(&r.reasoning)?;
        let old = self.read_session(&r.session_id)?;
        check_expected(Some(old.revision), Some(r.expected_revision))?;
        if old.status != CodeSessionStatus::Ready {
            return Err(invalid("Only a ready coding session can accept a new turn"));
        }
        let plugin = self.store.read_plugin(&old.plugin.id)?;
        validate_enabled(&plugin, &r.route)?;
        let captured = self.harness.capture_connection(&r.route)?;
        let turn = new_turn(&r.prompt, &r.route, &r.reasoning);
        let mut auth = scope("send", &plugin.id, Some(&old.id));
        auth.turn_id = Some(turn.id.clone());
        auth.route = Some(r.route.clone());
        auth.workspace_root = old
            .workspace
            .prepared
            .as_ref()
            .map(|w| w.worktree_path.clone());
        self.authorize(auth).await?;
        let mut drivers = self.drivers.lock().map_err(poisoned)?;
        let existing = drivers
            .get(&old.id)
            .cloned()
            .ok_or_else(|| invalid("Resume this session before sending"))?;
        if existing.busy.load(Ordering::SeqCst) {
            return Err(invalid("Coding process is not idle"));
        }
        let changed = existing.plugin != plugin
            || existing.route != r.route
            || existing.reasoning != r.reasoning
            || !existing.captured.same_connection(captured.as_ref());
        let driver = if changed {
            Driver::new(
                plugin.clone(),
                r.route.clone(),
                r.reasoning.clone(),
                captured,
            )
        } else {
            existing.clone()
        };
        let s = self.store.transaction(|c| {
            if c.plugins.get(&plugin.id) != Some(&plugin) {
                return Err(conflict("Plugin changed before sending"));
            }
            let record = c
                .sessions
                .get_mut(&old.id)
                .ok_or_else(|| missing("session", &old.id))?;
            check_expected(Some(record.session.revision), Some(r.expected_revision))?;
            if record.session.status != CodeSessionStatus::Ready {
                return Err(invalid("Session is no longer ready"));
            }
            let s = &mut record.session;
            s.plugin = plugin;
            s.route = r.route.clone();
            s.reasoning = r.reasoning.clone();
            s.current_turn_id = Some(turn.id.clone());
            s.status = if changed {
                CodeSessionStatus::Starting
            } else {
                CodeSessionStatus::Running
            };
            s.turns.push(turn.clone());
            bump_session(s)?;
            let payload=json!({"prompt":turn.prompt,"route":turn.route,"reasoning":turn.reasoning,"plugin":record.session.plugin.clone(),"workspace":record.session.workspace.clone()});
            append_history(
                record,
                Some(turn.id.clone()),
                "prompt",
                payload,
            )?;
            Ok(record.session.clone())
        })?;
        driver.busy.store(true, Ordering::SeqCst);
        driver.cancelled.store(false, Ordering::SeqCst);
        drivers.insert(old.id.clone(), driver.clone());
        drop(drivers);
        let service = self.clone();
        let id = old.id;
        tokio::spawn(async move {
            if changed {
                existing.cancelled.store(true, Ordering::SeqCst);
                if let Ok(conn) = existing.connection() {
                    if let Err(e) = conn.close().await {
                        service.fail_driver(&id, &driver, &e.to_string()).await;
                        return;
                    }
                }
            }
            service.run_turn(id, driver, turn.id, changed).await;
        });
        Ok(s)
    }
    pub async fn resume_session(self: &Arc<Self>, id: &str, expected: u64) -> Result<CodeSession> {
        let s = self.read_session(id)?;
        check_expected(Some(s.revision), Some(expected))?;
        if !matches!(
            s.status,
            CodeSessionStatus::Stopped | CodeSessionStatus::Interrupted | CodeSessionStatus::Failed
        ) || s.native_session_id.is_none()
        {
            return Err(invalid(
                "Only a stopped recorded native session can be resumed",
            ));
        }
        let plugin = self.store.read_plugin(&s.plugin.id)?;
        validate_enabled(&plugin, &s.route)?;
        let captured = self.harness.capture_connection(&s.route)?;
        let mut auth = scope("resume", &plugin.id, Some(id));
        auth.route = Some(s.route.clone());
        auth.workspace_root = s
            .workspace
            .prepared
            .as_ref()
            .map(|w| w.worktree_path.clone());
        self.authorize(auth).await?;
        let mut drivers = self.drivers.lock().map_err(poisoned)?;
        if drivers.contains_key(id) || drivers.len() >= 4 {
            return Err(invalid(
                "Close the previous process or another active session before resuming",
            ));
        }
        let driver = Driver::new(
            plugin.clone(),
            s.route.clone(),
            s.reasoning.clone(),
            captured,
        );
        let out = self.store.transaction(|c| {
            if c.plugins.get(&plugin.id) != Some(&plugin) {
                return Err(conflict("Plugin changed before resume"));
            }
            let record = c
                .sessions
                .get_mut(id)
                .ok_or_else(|| missing("session", id))?;
            check_expected(Some(record.session.revision), Some(expected))?;
            record.session.plugin = plugin;
            record.session.status = CodeSessionStatus::Starting;
            record.session.error = None;
            record.session.process_generation = None;
            record.session.current_turn_id = None;
            bump_session(&mut record.session)?;
            let payload=json!({"plugin":record.session.plugin.clone(),"workspace":record.session.workspace.clone(),"route":record.session.route.clone(),"reasoning":record.session.reasoning.clone()});
            append_history(record,None,"resume_admitted",payload)?;
            Ok(record.session.clone())
        })?;
        drivers.insert(id.into(), driver.clone());
        drop(drivers);
        let service = self.clone();
        let id = id.to_owned();
        tokio::spawn(async move {
            match service.open(&id, &driver).await {
                Ok(_) => {
                    driver.busy.store(false, Ordering::SeqCst);
                }
                Err(e) => service.fail_driver(&id, &driver, &e.to_string()).await,
            }
        });
        Ok(out)
    }
    pub async fn cancel_turn(
        self: &Arc<Self>,
        id: &str,
        turn_id: &str,
        expected: u64,
    ) -> Result<CodeSession> {
        let driver = self
            .drivers
            .lock()
            .map_err(poisoned)?
            .get(id)
            .cloned()
            .ok_or_else(|| invalid("Coding process is not active"))?;
        let out = self.store.transaction(|c| {
            let r = c
                .sessions
                .get_mut(id)
                .ok_or_else(|| missing("session", id))?;
            check_expected(Some(r.session.revision), Some(expected))?;
            if r.session.current_turn_id.as_deref() != Some(turn_id) {
                return Err(conflict("The active turn changed"));
            }
            let t = r
                .session
                .turns
                .iter_mut()
                .find(|t| t.id == turn_id && t.status.active())
                .ok_or_else(|| invalid("Turn is already terminal"))?;
            t.status = CodeTurnStatus::Cancelled;
            seal_turn(t);
            bump_turn(t)?;
            r.session.current_turn_id = None;
            r.session.status = CodeSessionStatus::Stopping;
            bump_session(&mut r.session)?;
            Ok(r.session.clone())
        })?;
        driver.cancelled.store(true, Ordering::SeqCst);
        driver.pending.lock().map_err(poisoned)?.text.clear();
        if let Ok(conn) = driver.connection() {
            match conn.cancel_turn(turn_id).await {
                Ok(()) => {
                    if let Err(e) = self.wait_settled(&driver).await {
                        self.fail_driver(id, &driver, &e.to_string()).await;
                        return self.store.read_session(id);
                    }
                    let s = self.store.transaction(|c| {
                        let r = c
                            .sessions
                            .get_mut(id)
                            .ok_or_else(|| missing("session", id))?;
                        if r.session.status != CodeSessionStatus::Stopping {
                            return Ok(r.session.clone());
                        }
                        r.session.status = CodeSessionStatus::Ready;
                        bump_session(&mut r.session)?;
                        Ok(r.session.clone())
                    })?;
                    Ok(s)
                }
                Err(e) => {
                    self.fail_driver(id, &driver, &e.to_string()).await;
                    self.store.read_session(id)
                }
            }
        } else {
            Ok(out)
        }
    }
    pub async fn close_session(self: &Arc<Self>, id: &str, expected: u64) -> Result<CodeSession> {
        let driver = self.drivers.lock().map_err(poisoned)?.get(id).cloned();
        let out = self.store.transaction(|c| {
            let r = c
                .sessions
                .get_mut(id)
                .ok_or_else(|| missing("session", id))?;
            check_expected(Some(r.session.revision), Some(expected))?;
            if r.session.status == CodeSessionStatus::Stopped {
                return Ok(r.session.clone());
            }
            for t in r.session.turns.iter_mut().filter(|t| t.status.active()) {
                t.status = CodeTurnStatus::Cancelled;
                seal_turn(t);
                bump_turn(t)?;
            }
            r.session.current_turn_id = None;
            r.session.status = CodeSessionStatus::Stopping;
            bump_session(&mut r.session)?;
            Ok(r.session.clone())
        })?;
        if out.status == CodeSessionStatus::Stopped && driver.is_none() {
            return Ok(out);
        }
        if let Some(d) = &driver {
            d.cancelled.store(true, Ordering::SeqCst);
            d.pending.lock().map_err(poisoned)?.text.clear();
            if let Ok(conn) = d.connection() {
                if let Err(e) = conn.close().await {
                    self.fail_driver(id, d, &e.to_string()).await;
                    return self.store.read_session(id);
                }
            } else if d.busy.load(Ordering::SeqCst) {
                return Ok(out);
            }
        }
        let s = self.store.transaction(|c| {
            let r = c
                .sessions
                .get_mut(id)
                .ok_or_else(|| missing("session", id))?;
            r.session.status = CodeSessionStatus::Stopped;
            r.session.process_generation = None;
            bump_session(&mut r.session)?;
            Ok(r.session.clone())
        })?;
        if let Some(d) = driver {
            self.remove_driver(id, &d);
        }
        Ok(s)
    }
    pub async fn answer_permission(
        self: &Arc<Self>,
        r: &CodePermissionAnswer,
    ) -> Result<CodeSession> {
        let driver = self
            .drivers
            .lock()
            .map_err(poisoned)?
            .get(&r.session_id)
            .cloned()
            .ok_or_else(|| invalid("Original permission process is no longer active"))?;
        let identity = driver.connection()?.identity();
        let session = self.store.read_session(&r.session_id)?;
        let ticket = session
            .turns
            .iter()
            .flat_map(|t| &t.permissions)
            .find(|p| p.id == r.permission_id)
            .cloned()
            .ok_or_else(|| missing("permission", &r.permission_id))?;
        validate_ticket(&session, &ticket, &identity, r)?;
        self.ensure_driver(&session.id, &driver, Some(&ticket.turn_id))?;
        let mut auth = scope("permission_answer", &session.plugin.id, Some(&session.id));
        auth.turn_id = Some(ticket.turn_id.clone());
        auth.permission_id = Some(ticket.id.clone());
        auth.option_id = Some(r.option_id.clone());
        auth.tool_call_id = Some(ticket.call_id.clone());
        auth.workspace_root = session
            .workspace
            .prepared
            .as_ref()
            .map(|w| w.worktree_path.clone());
        self.authorize(auth).await?;
        self.ensure_driver(&session.id, &driver, Some(&ticket.turn_id))?;
        let s = self.store.transaction(|c| {
            validate_enabled(
                c.plugins
                    .get(&session.plugin.id)
                    .ok_or_else(|| missing("plugin", &session.plugin.id))?,
                &session.route,
            )?;
            let record = c
                .sessions
                .get_mut(&r.session_id)
                .ok_or_else(|| missing("session", &r.session_id))?;
            let p = record
                .session
                .turns
                .iter()
                .flat_map(|t| &t.permissions)
                .find(|p| p.id == r.permission_id)
                .cloned()
                .ok_or_else(|| missing("permission", &r.permission_id))?;
            validate_ticket(&record.session, &p, &identity, r)?;
            let t = record
                .session
                .turns
                .iter_mut()
                .find(|t| t.id == p.turn_id)
                .unwrap();
            let p = t
                .permissions
                .iter_mut()
                .find(|p| p.id == r.permission_id)
                .unwrap();
            p.status = CodePermissionStatus::Consumed;
            p.selected_option = Some(r.option_id.clone());
            p.revision = next(p.revision)?;
            bump_turn(t)?;
            record.session.status = if t
                .permissions
                .iter()
                .any(|p| p.status == CodePermissionStatus::Pending)
            {
                CodeSessionStatus::WaitingPermission
            } else {
                CodeSessionStatus::Running
            };
            bump_session(&mut record.session)?;
            append_history(
                record,
                Some(ticket.turn_id.clone()),
                "permission_answer",
                json!({"permissionId":ticket.id,"optionId":r.option_id}),
            )?;
            Ok(record.session.clone())
        })?;
        if self
            .ensure_driver(&session.id, &driver, Some(&ticket.turn_id))
            .is_err()
        {
            return Err(invalid("Permission process was stopped before delivery"));
        }
        if let Err(e) = driver
            .connection()?
            .answer_permission(&ticket.request_id, &r.option_id)
            .await
        {
            let _ = self.store.transaction(|c| {
                let record = c
                    .sessions
                    .get_mut(&r.session_id)
                    .ok_or_else(|| missing("session", &r.session_id))?;
                if let Some(t) = record
                    .session
                    .turns
                    .iter_mut()
                    .find(|t| t.id == ticket.turn_id && t.status.active())
                {
                    if let Some(p) = t.permissions.iter_mut().find(|p| p.id == ticket.id) {
                        p.status = CodePermissionStatus::DeliveryFailed;
                        p.revision = next(p.revision)?;
                    }
                    bump_turn(t)?;
                    bump_session(&mut record.session)?;
                }
                Ok(())
            });
            self.fail_driver(
                &r.session_id,
                &driver,
                &format!("Permission delivery failed; it will not be resent: {e}"),
            )
            .await;
            return self.store.read_session(&r.session_id);
        }
        Ok(s)
    }
    #[cfg(test)]
    pub(super) fn driver_idle(&self, id: &str) -> bool {
        self.drivers
            .lock()
            .unwrap()
            .get(id)
            .is_none_or(|d| !d.busy.load(Ordering::SeqCst))
    }
    pub fn delete_session(&self, id: &str, expected: u64) -> Result<bool> {
        let drivers = self.drivers.lock().map_err(poisoned)?;
        if drivers.contains_key(id) {
            return Err(invalid(
                "Close the native process before deleting its journal",
            ));
        }
        self.store.transaction(|c| {
            let Some(r) = c.sessions.get(id) else {
                return Ok(false);
            };
            check_expected(Some(r.session.revision), Some(expected))?;
            if r.session.status.active() {
                return Err(invalid("Cannot delete an active coding session"));
            }
            c.sessions.remove(id);
            Ok(true)
        })
    }
    async fn open(
        self: &Arc<Self>,
        id: &str,
        d: &Arc<Driver>,
    ) -> Result<Arc<dyn CodeHarnessConnection>> {
        self.ensure_driver(id, d, None)?;
        let s = self.store.read_session(id)?;
        validate_enabled(&self.store.read_plugin(&s.plugin.id)?, &s.route)?;
        let launch = CodeHarnessLaunch {
            session_id: id.into(),
            plugin: d.plugin.clone(),
            workspace: s
                .workspace
                .prepared
                .clone()
                .ok_or_else(|| invalid("Prepared worktree is missing"))?,
            route: d.route.clone(),
            reasoning: d.reasoning.clone(),
            native_session_id: s.native_session_id.clone(),
        };
        let weak = Arc::downgrade(self);
        let sid = id.to_owned();
        let generation = d.generation.clone();
        let observer: CodeHarnessObserver = Arc::new(move |event| {
            let weak = weak.clone();
            let sid = sid.clone();
            let generation = generation.clone();
            Box::pin(async move {
                weak.upgrade()
                    .ok_or_else(|| invalid("Coding owner was disposed"))?
                    .observe(&sid, &generation, event)
                    .await
            })
        });
        let conn = self
            .harness
            .open_session(launch, d.captured.clone(), observer)
            .await?;
        if let Err(e) = self.ensure_driver(id, d, None) {
            let _ = conn.close().await;
            return Err(e);
        }
        let identity = conn.identity();
        if !label(&identity.native_session_id, 512) || !label(&identity.process_generation, 128) {
            let _ = conn.close().await;
            return Err(invalid("Invalid native session identity"));
        }
        validate_options(&identity.config_options)?;
        *d.connection.lock().map_err(poisoned)? = Some(conn.clone());
        let saved = self.store.transaction(|c| {
            let r = c
                .sessions
                .get_mut(id)
                .ok_or_else(|| missing("session", id))?;
            if r.session.status != CodeSessionStatus::Starting {
                return Err(invalid("Session stopped during native initialization"));
            }
            r.session.native_session_id = Some(identity.native_session_id);
            r.session.process_generation = Some(identity.process_generation);
            r.session.config_options = identity.config_options;
            r.session.status = if r.session.current_turn_id.is_some() {
                CodeSessionStatus::Running
            } else {
                CodeSessionStatus::Ready
            };
            r.session.error = None;
            bump_session(&mut r.session)?;
            append_history(
                r,
                None,
                "native_ready",
                json!({"permissionMode":identity.permission_mode}),
            )?;
            Ok(())
        });
        if let Err(e) = saved {
            let _ = conn.close().await;
            return Err(e);
        }
        Ok(conn)
    }
    async fn run_turn(self: &Arc<Self>, id: String, d: Arc<Driver>, turn_id: String, open: bool) {
        let result = async {
            let conn = if open { self.open(&id, &d).await? } else { d.connection()? };
            self.ensure_driver(&id, &d, Some(&turn_id))?;
            let prompt = self.store.transaction(|c| {
                let r = c.sessions.get_mut(&id).ok_or_else(|| missing("session", &id))?;
                let t = r.session.turns.iter_mut().find(|t| t.id == turn_id && t.status.active()).ok_or_else(|| invalid("Turn stopped before native prompt"))?;
                t.status = CodeTurnStatus::Running;
                bump_turn(t)?;
                r.session.status = CodeSessionStatus::Running;
                bump_session(&mut r.session)?;
                Ok(t_prompt(&r.session, &turn_id))
            })?;
            self.ensure_driver(&id, &d, Some(&turn_id))?;
            let timer_owner = self.clone();
            let timer_id = id.clone();
            let timer_driver = d.clone();
            let timer = tokio::spawn(async move {
                let mut tick = tokio::time::interval(Duration::from_millis(200));
                loop {
                    tick.tick().await;
                    if timer_driver.cancelled.load(Ordering::SeqCst) { break; }
                    if timer_owner.flush_pending(&timer_id, &timer_driver).is_err() {
                        timer_driver.cancelled.store(true, Ordering::SeqCst);
                        if let Ok(c) = timer_driver.connection() { let _ = c.close().await; }
                        break;
                    }
                }
            });
            let result = tokio::time::timeout(Duration::from_secs(d.plugin.config.turn_timeout_seconds), conn.prompt(&turn_id, &prompt)).await;
            timer.abort();
            let result = result.map_err(|_| invalid("Coding turn deadline exceeded; native process will be closed"))??;
            self.flush_pending(&id, &d)?;
            self.ensure_driver(&id, &d, Some(&turn_id))?;
            if result.status.active() { return Err(invalid("Native prompt returned an unsettled turn")); }
            self.store.transaction(|c| {
                let r = c.sessions.get_mut(&id).ok_or_else(|| missing("session", &id))?;
                let t = r.session.turns.iter_mut().find(|t| t.id == turn_id && t.status.active()).ok_or_else(|| invalid("Turn already sealed"))?;
                t.status = result.status;
                t.error = result.error.as_deref().map(|s| clip(s, 8000));
                t.stop_reason = result.stop_reason.as_deref().map(|s| clip(s, 512));
                seal_turn(t);
                bump_turn(t)?;
                r.session.current_turn_id = None;
                r.session.status = CodeSessionStatus::Ready;
                bump_session(&mut r.session)?;
                append_history(r, Some(turn_id.clone()), "turn_settled", json!({"status":result.status,"stopReason":result.stop_reason,"error":result.error}))?;
                Ok(())
            })?;
            Ok::<(), AppError>(())
        }.await;
        if let Err(e) = result {
            if d.cancelled.load(Ordering::SeqCst) {
                let state = self.store.read_session(&id).ok();
                if state
                    .as_ref()
                    .is_some_and(|s| s.status == CodeSessionStatus::Stopping)
                {
                    // An initialized process is being settled by cancel/close. Do
                    // not race that caller or make the session Ready on an ACK.
                    if d.connection().is_err() {
                        let _ = self.store.transaction(|c| {
                            let r = c
                                .sessions
                                .get_mut(&id)
                                .ok_or_else(|| missing("session", &id))?;
                            r.session.status = CodeSessionStatus::Stopped;
                            r.session.process_generation = None;
                            bump_session(&mut r.session)
                        });
                        self.remove_driver(&id, &d);
                    }
                } else {
                    self.fail_driver(&id, &d, &e.to_string()).await;
                }
            } else {
                self.fail_driver(&id, &d, &e.to_string()).await;
            }
        }
        d.busy.store(false, Ordering::SeqCst);
        d.settled.notify_waiters();
    }
    async fn wait_settled(&self, d: &Driver) -> Result<()> {
        tokio::time::timeout(Duration::from_secs(30), async {
            loop {
                let notified = d.settled.notified();
                if !d.busy.load(Ordering::SeqCst) {
                    break;
                }
                notified.await;
            }
        })
        .await
        .map_err(|_| invalid("Native turn did not settle after stop; close the process"))
    }
    fn ensure_driver(&self, id: &str, d: &Arc<Driver>, turn: Option<&str>) -> Result<()> {
        let drivers = self.drivers.lock().map_err(poisoned)?;
        if d.cancelled.load(Ordering::SeqCst) || !drivers.get(id).is_some_and(|x| Arc::ptr_eq(x, d))
        {
            return Err(invalid("Coding process or turn was stopped"));
        }
        let s = self.store.read_session(id)?;
        if !s.status.active() || turn.is_some_and(|t| s.current_turn_id.as_deref() != Some(t)) {
            return Err(invalid("Coding event no longer belongs to the active turn"));
        }
        validate_enabled(&self.store.read_plugin(&s.plugin.id)?, &s.route)?;
        Ok(())
    }
    fn remove_driver(&self, id: &str, d: &Arc<Driver>) {
        if let Ok(mut all) = self.drivers.lock() {
            if all.get(id).is_some_and(|x| Arc::ptr_eq(x, d)) {
                all.remove(id);
            }
        }
    }
    async fn fail_driver(&self, id: &str, d: &Arc<Driver>, message: &str) {
        if !self
            .drivers
            .lock()
            .is_ok_and(|all| all.get(id).is_some_and(|x| Arc::ptr_eq(x, d)))
        {
            return;
        }
        d.cancelled.store(true, Ordering::SeqCst);
        let _ = self.flush_pending(id, d);
        let _ = self.store.transaction(|c| {
            let r = c
                .sessions
                .get_mut(id)
                .ok_or_else(|| missing("session", id))?;
            if r.session.status == CodeSessionStatus::Stopped {
                return Ok(());
            }
            for t in r.session.turns.iter_mut().filter(|t| t.status.active()) {
                t.status = CodeTurnStatus::Failed;
                t.error = Some(clip(message, 8000));
                seal_turn(t);
                bump_turn(t)?;
            }
            r.session.current_turn_id = None;
            r.session.status = CodeSessionStatus::Failed;
            r.session.error = Some(clip(message, 8000));
            r.session.process_generation = None;
            bump_session(&mut r.session)
        });
        if let Ok(conn) = d.connection() {
            if conn.close().await.is_err() {
                return;
            }
        }
        self.remove_driver(id, d);
    }
    fn flush_pending(&self, id: &str, d: &Arc<Driver>) -> Result<()> {
        let mut p = d.pending.lock().map_err(poisoned)?;
        if p.text.is_empty() {
            return Ok(());
        }
        let turn = p
            .turn_id
            .clone()
            .ok_or_else(|| invalid("Text checkpoint has no turn"))?;
        let text = p.text.clone();
        self.store.transaction(|c| {
            let r = c
                .sessions
                .get_mut(id)
                .ok_or_else(|| missing("session", id))?;
            let t = r
                .session
                .turns
                .iter_mut()
                .find(|t| t.id == turn && t.status.active())
                .ok_or_else(|| invalid("Late text for terminal turn"))?;
            if t.output.len() + text.len() > MAX_CODE_OUTPUT_BYTES {
                return Err(invalid("Coding output quota exceeded"));
            }
            t.output.push_str(&text);
            bump_turn(t)?;
            bump_session(&mut r.session)?;
            append_history(r, Some(turn), "text", json!({"delta":text}))?;
            Ok(())
        })?;
        p.text.clear();
        p.last = Instant::now();
        Ok(())
    }
    async fn observe(
        self: &Arc<Self>,
        id: &str,
        generation: &str,
        event: CodeHarnessEvent,
    ) -> Result<()> {
        let d = self
            .drivers
            .lock()
            .map_err(poisoned)?
            .get(id)
            .filter(|d| d.generation == generation)
            .cloned()
            .ok_or_else(|| invalid("Late native process event"))?;
        if let CodeHarnessEventKind::ProcessExit { exit_code, message } = &event.event {
            if d.cancelled.load(Ordering::SeqCst) {
                return Ok(());
            }
            if message.len() > 8000 {
                return Err(invalid("Native exit diagnostic exceeds bounds"));
            }
            if let Err(error) = self.flush_pending(id, &d) {
                d.cancelled.store(true, Ordering::SeqCst);
                self.remove_driver(id, &d);
                return Err(error);
            }
            let result = self.store.transaction(|c| {
                let record = c
                    .sessions
                    .get_mut(id)
                    .ok_or_else(|| missing("session", id))?;
                if matches!(
                    record.session.status,
                    CodeSessionStatus::Stopping | CodeSessionStatus::Stopped
                ) {
                    return Ok(());
                }
                for t in record
                    .session
                    .turns
                    .iter_mut()
                    .filter(|t| t.status.active())
                {
                    t.status = CodeTurnStatus::Failed;
                    t.error = Some(clip(message, 8000));
                    seal_turn(t);
                    bump_turn(t)?;
                }
                record.session.current_turn_id = None;
                record.session.status = CodeSessionStatus::Failed;
                record.session.error = Some(clip(message, 8000));
                record.session.process_generation = None;
                bump_session(&mut record.session)?;
                // A failed checkpoint cannot publish an unpersisted terminal state.
                // Do not duplicate text/history on a later retry.
                let _ = (exit_code, message);
                Ok(())
            });
            d.cancelled.store(true, Ordering::SeqCst);
            self.remove_driver(id, &d);
            return result;
        }
        self.ensure_driver(id, &d, event.turn_id.as_deref())?;
        if let CodeHarnessEventKind::Text { delta } = &event.event {
            let turn = event
                .turn_id
                .as_ref()
                .ok_or_else(|| invalid("Native text has no turn identity"))?;
            if delta.len() > MAX_CODE_OUTPUT_BYTES {
                return Err(invalid("Native text batch exceeds limit"));
            }
            let s = self.store.read_session(id)?;
            let t = s
                .turns
                .iter()
                .find(|t| &t.id == turn)
                .ok_or_else(|| missing("turn", turn))?;
            let mut pending = d.pending.lock().map_err(poisoned)?;
            if pending.turn_id.as_ref().is_some_and(|id| id != turn) && !pending.text.is_empty() {
                return Err(invalid("Unflushed text from a different turn"));
            }
            if t.output.len() + pending.text.len() + delta.len() > MAX_CODE_OUTPUT_BYTES {
                return Err(invalid("Native output exceeds limit"));
            }
            pending.turn_id = Some(turn.clone());
            pending.text.push_str(delta);
            let flush =
                pending.text.len() >= 4096 || pending.last.elapsed() >= Duration::from_millis(200);
            drop(pending);
            if flush {
                self.flush_pending(id, &d)?;
            }
            return Ok(());
        }
        self.flush_pending(id, &d)?;
        if let CodeHarnessEventKind::ToolAttempt { call_id } = &event.event {
            let s = self.store.read_session(id)?;
            let turn = event
                .turn_id
                .as_ref()
                .ok_or_else(|| invalid("Tool attempt has no turn"))?;
            let t = s
                .turns
                .iter()
                .find(|t| &t.id == turn)
                .ok_or_else(|| missing("turn", turn))?;
            let tr = t
                .tool_records
                .iter()
                .find(|tr| &tr.call_id == call_id && tr.status == CodeToolStatus::Proposed)
                .ok_or_else(|| invalid("Native attempt lacks a durable proposal"))?;
            let mut auth = scope("tool_dispatch", &s.plugin.id, Some(id));
            auth.turn_id = Some(turn.clone());
            auth.tool_call_id = Some(call_id.clone());
            auth.tool = Some(tr.tool.clone());
            auth.arguments = Some(serde_json::from_str(&tr.arguments)?);
            auth.workspace_root = s
                .workspace
                .prepared
                .as_ref()
                .map(|w| w.worktree_path.clone());
            auth.route = Some(s.route);
            self.authorize(auth).await?;
            self.ensure_driver(id, &d, Some(turn))?;
        }
        let identity = d
            .connection
            .lock()
            .map_err(poisoned)?
            .as_ref()
            .map(|c| c.identity());
        self.store.transaction(|c| {
            let r = c
                .sessions
                .get_mut(id)
                .ok_or_else(|| missing("session", id))?;
            if let CodeHarnessEventKind::Config { options } = &event.event {
                validate_options(options)?;
                r.session.config_options = options.clone();
                bump_session(&mut r.session)?;
                append_history(r, event.turn_id.clone(), "config", json!(options))?;
                return Ok(());
            }
            if let CodeHarnessEventKind::Diagnostic { message } = &event.event {
                if message.len() > 8000 {
                    return Err(invalid("Native diagnostic exceeds bounds"));
                }
                append_history(
                    r,
                    event.turn_id.clone(),
                    "diagnostic",
                    json!({"message":message}),
                )?;
                bump_session(&mut r.session)?;
                return Ok(());
            }
            let turn = event
                .turn_id
                .as_ref()
                .ok_or_else(|| invalid("Native journal event has no turn"))?;
            if r.session.current_turn_id.as_ref() != Some(turn) {
                return Err(invalid("Late native event for a sealed turn"));
            }
            let t = r
                .session
                .turns
                .iter_mut()
                .find(|t| &t.id == turn && t.status.active())
                .ok_or_else(|| invalid("Native event arrived after terminal sealing"))?;
            match &event.event {
                CodeHarnessEventKind::ToolProposal {
                    call_id,
                    tool,
                    arguments,
                } => {
                    if !label(call_id, 128)
                        || !label(tool, 128)
                        || arguments.len() > MAX_CODE_ARGUMENT_BYTES
                        || !serde_json::from_str::<Value>(arguments)
                            .is_ok_and(|v| v.is_object() || v.is_null())
                    {
                        return Err(invalid("Invalid native tool proposal"));
                    }
                    if t.tool_records.iter().any(|r| &r.call_id == call_id) {
                        return Err(invalid("Duplicate native call identity"));
                    }
                    t.tool_records.push(CodeToolRecord {
                        call_id: call_id.clone(),
                        tool: tool.clone(),
                        arguments: arguments.clone(),
                        sequence: t.tool_records.len() as u64 + 1,
                        status: CodeToolStatus::Proposed,
                        output: String::new(),
                    });
                }
                CodeHarnessEventKind::ToolAttempt { call_id } => {
                    let tr = t
                        .tool_records
                        .iter_mut()
                        .find(|r| &r.call_id == call_id && r.status == CodeToolStatus::Proposed)
                        .ok_or_else(|| invalid("Native attempt lacks a new proposal"))?;
                    tr.status = CodeToolStatus::Running;
                }
                CodeHarnessEventKind::ToolReceipt {
                    call_id,
                    status,
                    output,
                } => {
                    if matches!(status, CodeToolStatus::Proposed | CodeToolStatus::Running)
                        || output.len() > MAX_CODE_TOOL_OUTPUT_BYTES
                    {
                        return Err(invalid("Invalid native tool receipt"));
                    }
                    let tr = t
                        .tool_records
                        .iter_mut()
                        .find(|r| {
                            &r.call_id == call_id
                                && matches!(
                                    r.status,
                                    CodeToolStatus::Running | CodeToolStatus::Proposed
                                )
                        })
                        .ok_or_else(|| invalid("Native receipt lacks a live call"))?;
                    tr.status = *status;
                    tr.output = output.clone();
                }
                CodeHarnessEventKind::Permission {
                    request_id,
                    call_id,
                    description,
                    options,
                } => {
                    let identity = identity
                        .as_ref()
                        .ok_or_else(|| invalid("Native permission arrived before handshake"))?;
                    if t.permissions.iter().any(|p| &p.request_id == request_id) {
                        return Err(invalid("Duplicate native permission request"));
                    }
                    t.permissions.push(CodePermissionTicket {
                        id: new_protocol_id("permission"),
                        revision: 1,
                        session_id: id.into(),
                        turn_id: turn.clone(),
                        process_generation: identity.process_generation.clone(),
                        request_id: request_id.clone(),
                        call_id: call_id.clone(),
                        description: description.clone(),
                        options: options.clone(),
                        status: CodePermissionStatus::Pending,
                        selected_option: None,
                        created_at: now(),
                    });
                    r.session.status = CodeSessionStatus::WaitingPermission;
                }
                _ => return Err(invalid("Unexpected native journal event")),
            }
            bump_turn(t)?;
            bump_session(&mut r.session)?;
            append_history(
                r,
                Some(turn.clone()),
                "native",
                serde_json::to_value(&event.event)?,
            )?;
            Ok(())
        })
    }
}
fn validate_enabled(p: &CodePlugin, r: &CodeModelRoute) -> Result<()> {
    if !p.enabled
        || p.installation_status != CodeInstallationStatus::Ready
        || !p.probe.as_ref().is_some_and(|p| p.ready)
    {
        return Err(invalid(
            "The selected coding plugin is not installed, probed and enabled",
        ));
    }
    if p.kind == CodeHarnessKind::CustomAcp
        && (p.config.default_route.as_ref() != Some(r)
            || p.custom_launch
                .as_ref()
                .and_then(|c| c.model_option_value.as_ref())
                .is_none())
    {
        return Err(invalid(
            "Custom ACP requires an explicit advertised model value bound to this exact default route",
        ));
    }
    Ok(())
}
fn check_expected(actual: Option<u64>, expected: Option<u64>) -> Result<()> {
    if actual != expected {
        return Err(conflict(
            "Coding state changed; reload its authoritative revision",
        ));
    }
    Ok(())
}
fn new_turn(prompt: &str, route: &CodeModelRoute, reasoning: &Option<String>) -> CodeTurn {
    let now = now();
    CodeTurn {
        id: new_protocol_id("turn"),
        prompt: prompt.into(),
        route: route.clone(),
        reasoning: reasoning.clone(),
        status: CodeTurnStatus::Queued,
        output: String::new(),
        tool_records: vec![],
        permissions: vec![],
        stop_reason: None,
        error: None,
        seq: 0,
        revision: 1,
        created_at: now.clone(),
        updated_at: now,
    }
}
fn t_prompt(s: &CodeSession, id: &str) -> String {
    s.turns.iter().find(|t| t.id == id).unwrap().prompt.clone()
}
fn summary(s: CodeSession) -> CodeSessionSummary {
    CodeSessionSummary {
        id: s.id,
        title: s.title,
        plugin_id: s.plugin.id,
        workspace_id: s.workspace.id,
        route: s.route,
        status: s.status,
        seq: s.seq,
        revision: s.revision,
        current_turn_id: s.current_turn_id,
        turn_count: s.turns.len(),
        error: s.error,
        created_at: s.created_at,
        updated_at: s.updated_at,
    }
}
fn scope(operation: &str, plugin_id: &str, session_id: Option<&str>) -> CodeGovernanceRequest {
    CodeGovernanceRequest {
        operation: operation.into(),
        plugin_id: plugin_id.into(),
        session_id: session_id.map(str::to_owned),
        turn_id: None,
        workspace_root: None,
        route: None,
        tool_call_id: None,
        tool: None,
        arguments: None,
        permission_id: None,
        option_id: None,
    }
}
fn validate_ticket(
    s: &CodeSession,
    p: &CodePermissionTicket,
    identity: &CodeHarnessIdentity,
    r: &CodePermissionAnswer,
) -> Result<()> {
    if p.status != CodePermissionStatus::Pending
        || p.revision != r.expected_revision
        || s.current_turn_id.as_ref() != Some(&p.turn_id)
        || !matches!(
            s.status,
            CodeSessionStatus::Running | CodeSessionStatus::WaitingPermission
        )
        || p.process_generation != identity.process_generation
        || s.process_generation.as_ref() != Some(&identity.process_generation)
        || !p.options.iter().any(|o| o.id == r.option_id)
    {
        return Err(conflict(
            "Permission expired, changed or does not belong to the current native request",
        ));
    }
    Ok(())
}
