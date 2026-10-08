//! Stardust's composition boundary. Conversation and Activity share platform
//! ownership while keeping separate stores, execution, and recovery state.
use crate::infra::database::json_conversation::JsonConversationStore;
use crate::infra::database::postgres_workbench::PostgresWorkbenchRepository;
use crate::interface::embedding::TextEmbedder;
use crate::interface::ActivityStore;
use crate::service::stardust::backup::BackupService;
use crate::service::stardust::conversation::ConversationService;
use crate::service::stardust::drawing::StardustDrawingService;
use crate::service::stardust::hub::HubService;
use crate::service::stardust::mcp::McpService;
use crate::service::stardust::resources::indexer::KnowledgeIndexer;
use crate::service::stardust::resources::StardustResourcesService;
use crate::service::stardust::workbench::WorkbenchChatService;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, OnceLock};

pub struct StardustPlatform {
    pub conversations: Arc<JsonConversationStore>,
    pub(crate) activities: ActivitySubsystem,
    conversation_service: OnceLock<Arc<ConversationService>>,
    workbench_store: OnceLock<Arc<PostgresWorkbenchRepository>>,
    backup_service: OnceLock<Arc<BackupService>>,
    workbench_chat: OnceLock<std::result::Result<Arc<WorkbenchChatService>, String>>,
    resources: OnceLock<std::result::Result<Arc<StardustResourcesService>, String>>,
    drawing: OnceLock<std::result::Result<Arc<StardustDrawingService>, String>>,
    mcp: OnceLock<std::result::Result<Arc<McpService>, String>>,
    hub: OnceLock<std::result::Result<Arc<HubService>, String>>,
}

impl StardustPlatform {
    pub fn new(
        conversations: Arc<JsonConversationStore>,
        activity_store: Arc<dyn ActivityStore>,
    ) -> Self {
        Self {
            conversations,
            activities: ActivitySubsystem::new(activity_store),
            conversation_service: OnceLock::new(),
            workbench_store: OnceLock::new(),
            backup_service: OnceLock::new(),
            workbench_chat: OnceLock::new(),
            resources: OnceLock::new(),
            drawing: OnceLock::new(),
            mcp: OnceLock::new(),
            hub: OnceLock::new(),
        }
    }
    pub fn attach_conversation_service(
        &self,
        service: Arc<ConversationService>,
    ) -> crate::Result<()> {
        self.conversation_service.set(service).map_err(|_| {
            crate::AppError::Other("Stardust conversation execution is already composed".into())
        })
    }
    pub fn conversation_service(&self) -> Option<Arc<ConversationService>> {
        self.conversation_service.get().cloned()
    }

    fn attach_workbench_store(&self, store: Arc<PostgresWorkbenchRepository>) -> crate::Result<()> {
        self.workbench_store.set(store).map_err(|_| {
            crate::AppError::Other("Stardust workbench storage is already composed".into())
        })
    }
    pub fn workbench_store(&self) -> crate::Result<Arc<PostgresWorkbenchRepository>> {
        self.workbench_store
            .get()
            .cloned()
            .ok_or_else(|| crate::AppError::Other("Stardust 工作台存储尚未初始化".into()))
    }

    pub fn backup_service(&self) -> crate::Result<Arc<BackupService>> {
        self.backup_service
            .get()
            .cloned()
            .ok_or_else(|| crate::AppError::Other("Stardust 备份服务尚未初始化".into()))
    }

    pub(crate) fn compose_workbench_chat(&self, service: crate::Result<Arc<WorkbenchChatService>>) {
        if let Err(error) = &service {
            tracing::error!("Stardust workbench chat is unavailable: {error}");
        }
        let _ = self
            .workbench_chat
            .set(service.map_err(|error| error.to_string()));
    }

    pub fn workbench_chat(&self) -> crate::Result<Arc<WorkbenchChatService>> {
        match self.workbench_chat.get() {
            Some(Ok(service)) => Ok(service.clone()),
            Some(Err(error)) => Err(crate::AppError::Other(format!(
                "Stardust 聊天存储不可用：{error}"
            ))),
            None => Err(crate::AppError::Other("Stardust 聊天尚未初始化".into())),
        }
    }
    pub(crate) fn compose_mcp(&self, service: crate::Result<Arc<McpService>>) {
        if let Err(error) = &service {
            tracing::error!("Stardust MCP servers are unavailable: {error}");
        }
        let _ = self.mcp.set(service.map_err(|error| error.to_string()));
    }
    pub fn mcp(&self) -> crate::Result<Arc<McpService>> {
        match self.mcp.get() {
            Some(Ok(service)) => Ok(service.clone()),
            Some(Err(error)) => Err(crate::AppError::Other(format!(
                "Stardust MCP 服务不可用：{error}"
            ))),
            None => Err(crate::AppError::Other("Stardust MCP 服务尚未初始化".into())),
        }
    }
    pub(crate) fn compose_hub(&self, service: crate::Result<Arc<HubService>>) {
        if let Err(error) = &service {
            tracing::error!("The Stardust Coding Hub is unavailable: {error}");
        }
        let _ = self.hub.set(service.map_err(|error| error.to_string()));
    }
    pub fn hub(&self) -> crate::Result<Arc<HubService>> {
        match self.hub.get() {
            Some(Ok(service)) => Ok(service.clone()),
            Some(Err(error)) => Err(crate::AppError::Other(format!(
                "Stardust 编码中枢不可用：{error}"
            ))),
            None => Err(crate::AppError::Other("Stardust 编码中枢尚未初始化".into())),
        }
    }
    pub(crate) fn compose_resources(&self, service: crate::Result<Arc<StardustResourcesService>>) {
        if let Err(error) = &service {
            tracing::error!("Stardust resources are unavailable: {error}");
        }
        let _ = self
            .resources
            .set(service.map_err(|error| error.to_string()));
    }
    pub fn resources(&self) -> crate::Result<Arc<StardustResourcesService>> {
        match self.resources.get() {
            Some(Ok(service)) => Ok(service.clone()),
            Some(Err(error)) => Err(crate::AppError::Other(format!(
                "Stardust 资源存储不可用：{error}"
            ))),
            None => Err(crate::AppError::Other("Stardust 资源尚未初始化".into())),
        }
    }
    pub(crate) fn compose_drawing(&self, service: crate::Result<Arc<StardustDrawingService>>) {
        if let Err(error) = &service {
            tracing::error!("Stardust drawing is unavailable: {error}");
        }
        let _ = self.drawing.set(service.map_err(|error| error.to_string()));
    }
    pub fn drawing(&self) -> crate::Result<Arc<StardustDrawingService>> {
        match self.drawing.get() {
            Some(Ok(service)) => Ok(service.clone()),
            Some(Err(error)) => Err(crate::AppError::Other(format!(
                "Stardust 绘图存储不可用：{error}"
            ))),
            None => Err(crate::AppError::Other("Stardust 绘图尚未初始化".into())),
        }
    }
}

pub(crate) struct ActivitySubsystem {
    pub store: Arc<dyn ActivityStore>,
    pub engines: Mutex<HashMap<String, crate::engine::activity::ActivityEngine>>,
    pub controller_operation: tokio::sync::Mutex<()>,
    controller_turns: Mutex<HashMap<String, HashSet<String>>>,
    controller_generations: Mutex<HashMap<String, u64>>,
    pub controller_faults: Mutex<HashMap<String, serde_json::Value>>,
    pub pending_god_batches: Mutex<HashMap<String, crate::service::god::GodPreview>>,
}
impl ActivitySubsystem {
    pub fn new(store: Arc<dyn ActivityStore>) -> Self {
        Self {
            store,
            engines: Mutex::new(HashMap::new()),
            controller_operation: tokio::sync::Mutex::new(()),
            controller_turns: Mutex::new(HashMap::new()),
            controller_generations: Mutex::new(HashMap::new()),
            controller_faults: Mutex::new(HashMap::new()),
            pending_god_batches: Mutex::new(HashMap::new()),
        }
    }

    pub fn controller_generation(&self, instance_id: &str) -> crate::Result<u64> {
        Ok(*self
            .controller_generations
            .lock()
            .map_err(|_| {
                crate::AppError::Other(
                    "Activity controller generation registry lock poisoned".into(),
                )
            })?
            .get(instance_id)
            .unwrap_or(&0))
    }

    /// Call while holding the Activity engine lock so transitions and action
    /// commits observe one generation boundary.
    pub fn invalidate_controller_generation(&self, instance_id: &str) -> crate::Result<()> {
        let mut generations = self.controller_generations.lock().map_err(|_| {
            crate::AppError::Other("Activity controller generation registry lock poisoned".into())
        })?;
        let generation = generations.entry(instance_id.to_string()).or_default();
        *generation = generation.checked_add(1).ok_or_else(|| {
            crate::AppError::Other("Activity controller generation exhausted".into())
        })?;
        Ok(())
    }

    pub fn register_controller_turn(
        &self,
        instance_id: &str,
        turn_id: String,
    ) -> crate::Result<ActivityControllerTurn<'_>> {
        self.controller_turns
            .lock()
            .map_err(|_| {
                crate::AppError::Other("Activity controller turn registry lock poisoned".into())
            })?
            .entry(instance_id.to_string())
            .or_default()
            .insert(turn_id.clone());
        Ok(ActivityControllerTurn {
            subsystem: self,
            instance_id: instance_id.to_string(),
            turn_id,
        })
    }

    pub fn controller_turn_ids(&self, instance_id: &str) -> crate::Result<Vec<String>> {
        Ok(self
            .controller_turns
            .lock()
            .map_err(|_| {
                crate::AppError::Other("Activity controller turn registry lock poisoned".into())
            })?
            .get(instance_id)
            .map(|turns| turns.iter().cloned().collect())
            .unwrap_or_default())
    }
}

/// Keeps an in-flight controller address visible until its request completes
/// or the caller drops the request future.
pub(crate) struct ActivityControllerTurn<'a> {
    subsystem: &'a ActivitySubsystem,
    instance_id: String,
    turn_id: String,
}

impl Drop for ActivityControllerTurn<'_> {
    fn drop(&mut self) {
        if let Ok(mut instances) = self.subsystem.controller_turns.lock() {
            if let Some(turns) = instances.get_mut(&self.instance_id) {
                turns.remove(&self.turn_id);
                if turns.is_empty() {
                    instances.remove(&self.instance_id);
                }
            }
        }
    }
}

impl super::AppRuntime {
    /// Starts indexing knowledge chunks with `embedder` after `delay`; needs
    /// the Workbench store and resources.
    pub fn attach_knowledge_indexer(
        &self,
        embedder: Arc<dyn TextEmbedder>,
        delay: std::time::Duration,
    ) -> crate::Result<()> {
        let resources = self.stardust.resources()?;
        resources.attach_indexer(KnowledgeIndexer::start(
            self.stardust.workbench_store()?,
            embedder,
            self.event_bus.clone(),
            delay,
        ))
    }
    /// Attaches PostgreSQL Workbench storage and composes chat, resources,
    /// drawing, MCP and the Coding Hub over it. Workspace catalogs from configuration, a
    /// `workbench.json` history and a `drawing/` directory found under
    /// `project_root` are imported first when not yet stored.
    pub fn attach_stardust_workbench_store(
        &self,
        store: Arc<PostgresWorkbenchRepository>,
        project_root: &std::path::Path,
    ) -> crate::Result<()> {
        let legacy = self
            .current_runtime_config()
            .stardust
            .workbench
            .legacy_chat_workspace_catalog();
        if store.import_assistant_catalog(&legacy)? {
            tracing::info!("Imported the chat workspace catalog into PostgreSQL");
        }
        let legacy_drawing = self
            .current_runtime_config()
            .stardust
            .workbench
            .legacy_drawing_workspace_catalog();
        match store.import_drawing_catalog(&legacy_drawing) {
            Ok(true) => tracing::info!("Imported the drawing workspace catalog into PostgreSQL"),
            Ok(false) => {}
            Err(error) => {
                tracing::error!("The drawing workspace catalog was not imported: {error}")
            }
        }
        let stardust_data = project_root.join("Data").join("Runtime").join("Stardust");
        let history = stardust_data.join("workbench.json");
        match store.import_legacy_chat_file(&history) {
            Ok(report) if report.renamed_to.is_some() => tracing::info!(
                imported = report.imported,
                skipped = report.skipped,
                archived_owners = report.archived_owners,
                "Imported workbench.json chat history into PostgreSQL"
            ),
            Ok(_) => {}
            Err(error) => tracing::error!(
                "Chat history in {} was not imported: {error}",
                history.display()
            ),
        }
        // The retired Agent workspace's assistants and tasks become chat.
        let agent_state = stardust_data.join("agent").join("state.json");
        match store.import_agent_state(&agent_state) {
            Ok(report) if report.renamed_to.is_some() => tracing::info!(
                assistants = report.assistants,
                topics = report.topics,
                skipped = report.skipped,
                "Imported the Agent workspace into chat"
            ),
            Ok(_) => {}
            Err(error) => tracing::error!(
                "Agent data in {} was not imported: {error}",
                agent_state.display()
            ),
        }
        let drawings = stardust_data.join("drawing");
        match store.import_legacy_drawing_dir(&drawings) {
            Ok(report) if report.renamed_to.is_some() => tracing::info!(
                imported = report.imported,
                skipped = report.skipped,
                archived_owners = report.archived_owners,
                images = report.images,
                "Imported drawing jobs and images into PostgreSQL"
            ),
            Ok(_) => {}
            Err(error) => tracing::error!(
                "Drawing jobs in {} were not imported: {error}",
                drawings.display()
            ),
        }
        match store.recover_blobs() {
            Ok(report) => {
                if report.restored + report.removed > 0 {
                    tracing::info!(
                        restored = report.restored,
                        removed = report.removed,
                        "Settled the Stardust blob store after restart"
                    );
                }
                if !report.missing.is_empty() {
                    tracing::warn!(
                        missing = ?report.missing,
                        "Registered Stardust blobs have no file"
                    );
                }
            }
            Err(error) => tracing::error!("Stardust blob recovery failed: {error}"),
        }
        let config = self.config.clone();
        self.stardust
            .compose_workbench_chat(WorkbenchChatService::new(
                store.clone(),
                Arc::new(move || {
                    config
                        .read()
                        .map(|config| config.clone())
                        .unwrap_or_else(|poisoned| poisoned.into_inner().clone())
                }),
                self.event_bus.clone(),
            ));
        self.stardust
            .compose_resources(Ok(StardustResourcesService::new(store.clone())));
        self.stardust.compose_mcp(Ok(McpService::new(
            store.clone(),
            self.registry.clone(),
            None,
        )));
        let config = self.config.clone();
        self.stardust.compose_hub(HubService::new(
            store.clone(),
            Arc::new(move || {
                config
                    .read()
                    .map(|config| config.clone())
                    .unwrap_or_else(|poisoned| poisoned.into_inner().clone())
            }),
            self.event_bus.clone(),
            Arc::new(crate::infra::hub_worker::HubWorkers),
            project_root,
        ));
        let config = self.config.clone();
        self.stardust.compose_drawing(StardustDrawingService::new(
            store.clone(),
            Arc::new(move || {
                config
                    .read()
                    .map(|config| config.clone())
                    .unwrap_or_else(|poisoned| poisoned.into_inner().clone())
            }),
        ));
        if let (Ok(chat), Ok(resources)) =
            (self.stardust.workbench_chat(), self.stardust.resources())
        {
            if let Err(error) = chat.attach_resource_context(resources) {
                tracing::error!("Could not attach Stardust resource context: {error}");
            }
        }
        self.stardust.attach_workbench_store(store.clone())?;
        let config = self.config.clone();
        self.stardust
            .backup_service
            .set(BackupService::new(
                store,
                Arc::new(move || {
                    config
                        .read()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .stardust
                        .workbench
                        .backup
                        .clone()
                }),
            ))
            .map_err(|_| {
                crate::AppError::Other("Stardust backup service is already composed".into())
            })
    }
}
