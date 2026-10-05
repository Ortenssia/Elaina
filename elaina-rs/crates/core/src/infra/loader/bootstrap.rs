use std::sync::Arc;

use crate::engine::dialogue_engine::DialogueEngine;
use crate::engine::multimodal_engine::MultimodalEngine;
use crate::infra::database::postgres::PostgresDatabase;
use crate::infra::database::postgres_activity::PostgresActivityRepository;
use crate::infra::database::postgres_memory::PostgresMemoryRepository;
use crate::infra::database::MemoryRepo;
use crate::infra::loader::canonical_world_book::load_canonical_world_book;
use crate::infra::loader::config::load_or_create_runtime_config;
use crate::infra::loader::env::load_dotenv;
use crate::infra::loader::paths::get_config_dir;
use crate::infra::loader::paths::get_project_root;
use crate::infra::loader::persona::load_persona_system_prompt;
use crate::infra::providers::catalog::build_provider_catalog;
use crate::interface::bus::EventBus;
use crate::interface::coding_adapter::CodingToolAdapter;
use crate::interface::{AppObject, DescriptorObject, ObjectMetadata, ObjectRegistry, ObjectType};
use crate::renderer::resource::RendererResourceCapability;
use crate::runtime::AppRuntime;
use crate::service::dialogue::service::LumosDialogueService;
use crate::service::media::{CameraCaptureCapability, DesktopCaptureCapability};
use crate::service::memory::MemoryService;
use crate::service::speech::asr::AsrService;
use crate::service::speech::interactive_voice::InteractiveVoiceCapability;
use crate::service::speech::tts::TtsService;
use crate::service::stardust::conversation::{ConversationService, ConversationSettings};
use crate::service::stardust::room_history::RepositoryRoomHistory;
use crate::service::vision::service::VisionService;
use crate::Result;

const DIALOGUE_QUEUE_CAPACITY: usize = 4;

/// The fully assembled application context, held by the Tauri shell.
#[derive(Clone)]
pub struct AppContext {
    pub config: Arc<std::sync::RwLock<crate::infra::loader::config::RuntimeConfig>>,
    pub repo: Arc<dyn MemoryRepo>,
    pub event_bus: EventBus,
    pub dialogue_service: Arc<LumosDialogueService>,
    pub conversation_service: Arc<ConversationService>,
    pub memory_service: Arc<MemoryService>,
    pub autonomous_discovery_service:
        Arc<crate::service::agent::autonomous_discovery::AutonomousDiscoveryService>,
    pub continuity_planner: Arc<crate::service::agent::continuity::ContinuityPlanner>,
    pub offline_travel_bridge:
        Arc<std::sync::RwLock<Option<crate::domain::life::state::OfflineTravelBridge>>>,
    pub tts_service: Arc<TtsService>,
    pub asr_service: Arc<AsrService>,
    pub vision_service: Arc<VisionService>,
    pub object_registry: Arc<ObjectRegistry>,
    pub system_prompt: String,
    pub dialogue_engine: Arc<DialogueEngine>,
    pub conversation_engine: Arc<DialogueEngine>,
    pub multimodal_engine: Arc<MultimodalEngine>,
    pub runtime: Arc<AppRuntime>,
    pub vfs_mount: Arc<crate::infra::vfs::VfsMount>,
    pub process_supervisor: Arc<crate::infra::supervisor::ExternalProcessSupervisor>,
}

/// Bootstrap the entire runtime: load config, create DB, build services.
pub async fn bootstrap(event_bus: EventBus) -> Result<AppContext> {
    let root = get_project_root();
    load_dotenv(&root.join(".env"));

    let config_dir = get_config_dir();
    let config = load_or_create_runtime_config(&config_dir)?;

    let vfs_mount = Arc::new(crate::infra::vfs::VfsMount::new());
    vfs_mount.mount(
        "/sys",
        Arc::new(crate::infra::vfs::LocalFsBackend::new(root.join("Config"))),
    );
    vfs_mount.mount(
        "/characters",
        Arc::new(crate::infra::vfs::LocalFsBackend::new(
            root.join("Characters"),
        )),
    );
    vfs_mount.mount(
        "/engines",
        Arc::new(crate::infra::vfs::LocalFsBackend::new(
            root.join("Voice/Engines"),
        )),
    );
    vfs_mount.mount(
        "/plugins",
        Arc::new(crate::infra::vfs::LocalFsBackend::new(root.join("Plugins"))),
    );
    vfs_mount.mount(
        "/shared",
        Arc::new(crate::infra::vfs::LocalFsBackend::new(root.join("Data"))),
    );

    let database = Arc::new(PostgresDatabase::from_env()?);
    let database_health = database.health_snapshot()?;
    tracing::info!(
        database = %database_health["database"],
        user = %database_health["user"],
        server_version = %database_health["server_version"],
        migration_count = %database_health["migration_count"],
        "PostgreSQL persistence authority is ready"
    );
    let repo = Arc::new(PostgresMemoryRepository::new(database.clone()));
    let activity_store: Arc<dyn crate::interface::ActivityStore> =
        Arc::new(PostgresActivityRepository::new(database.clone()));

    let canonical_world_book_path = root
        .join("Characters")
        .join("Elaina")
        .join("World")
        .join("Canon")
        .join("world_book.yaml");
    let canonical_world_book = load_canonical_world_book(&canonical_world_book_path, "elaina")?;
    let canonical_lore_report = repo
        .sync_managed_lore_entries(&canonical_world_book.source, &canonical_world_book.entries)?;
    tracing::info!(
        source = %canonical_world_book.source,
        entries = canonical_lore_report.entries,
        removed = canonical_lore_report.removed,
        path = %canonical_world_book_path.display(),
        "Canonical character World Book synchronized"
    );

    let system_prompt = load_persona_system_prompt(&config.companion.skin)?;

    let repo_dyn = repo.clone() as Arc<dyn MemoryRepo>;
    let runtime = Arc::new(AppRuntime::new_with_root(
        config.clone(),
        repo_dyn,
        event_bus.clone(),
        vfs_mount.clone(),
        &root,
        activity_store,
    ));
    if let Err(error) =
        crate::infra::database::postgres_workbench::PostgresWorkbenchRepository::open(
            database.clone(),
            &root,
        )
        .and_then(|store| runtime.attach_stardust_workbench_store(Arc::new(store), &root))
    {
        tracing::error!("Stardust workbench storage is unavailable: {error}");
    }
    if let Err(error) = runtime.attach_stardust_agent_host() {
        tracing::warn!("Stardust Agent tools are unavailable: {error}");
    }
    if let Err(error) = runtime.attach_stardust_code_host() {
        tracing::warn!("Stardust Code execution is unavailable: {error}");
    }
    let shared_config = runtime.config.clone();
    let offline_travel_bridge = Arc::new(std::sync::RwLock::new(
        runtime
            .lumos
            .read()
            .ok()
            .and_then(|engine| engine.state.offline_travel_bridge.clone()),
    ));
    // Ensure the default agent profile exists on first boot.
    if let Err(error) = runtime.agent_profile_store.ensure_default_profile() {
        tracing::warn!("Failed to create default agent profile: {error}");
    }
    let registry = runtime.registry.clone();
    let agent_runtime: Arc<dyn crate::interface::AgentRuntimePort> = runtime.clone();

    let memory_service = Arc::new(MemoryService::new_shared(
        repo.clone(),
        shared_config.clone(),
    ));
    memory_service.start_consolidation_worker();

    let dialogue_service = Arc::new(
        LumosDialogueService::new_shared(
            shared_config.clone(),
            system_prompt.clone(),
            memory_service.clone(),
        )
        .with_offline_travel_bridge(offline_travel_bridge.clone())
        .with_capability_governance(
            registry.clone(),
            runtime.agent_profile_store.clone(),
            agent_runtime.clone(),
        ),
    );

    let conversation_persona_prompt = load_persona_system_prompt("")?;
    let conversation_config = shared_config.clone();
    let conversation_defaults = ConversationSettings::from_runtime(&config);
    let conversation_service = Arc::new(
        ConversationService::new(
            Arc::new(move || {
                conversation_config
                    .read()
                    .map(|config| ConversationSettings::from_runtime(&config))
                    .unwrap_or_else(|_| conversation_defaults.clone())
            }),
            conversation_persona_prompt,
            runtime.stardust.conversations.clone(),
        )
        .with_room_history(Arc::new(RepositoryRoomHistory::new(
            repo.clone() as Arc<dyn MemoryRepo>
        ))),
    );
    runtime
        .stardust
        .attach_conversation_service(conversation_service.clone())?;

    let supervisor = Arc::new(crate::infra::supervisor::ExternalProcessSupervisor::new(
        event_bus.clone(),
    ));

    let runtime_for_tts_skin = Arc::downgrade(&runtime);
    let runtime_for_tts_character = Arc::downgrade(&runtime);
    let tts_service = Arc::new(TtsService::new(
        shared_config.clone(),
        Arc::new(move || {
            runtime_for_tts_skin
                .upgrade()
                .map(|runtime| {
                    runtime
                        .wardrobe_state
                        .read()
                        .map(|state| state.effective_skin.clone())
                        .unwrap_or_default()
                })
                .unwrap_or_default()
        }),
        Arc::new(move || {
            runtime_for_tts_character
                .upgrade()
                .map(|runtime| runtime.get_active_character_id())
                .unwrap_or_default()
        }),
        registry.clone(),
        supervisor.clone(),
        event_bus.clone(),
    ));
    tts_service.start_idle_reaper();
    let asr_service = Arc::new(AsrService::new_shared(shared_config.clone()));
    let interactive_voice = Arc::new(InteractiveVoiceCapability::new_shared(
        shared_config.clone(),
    ));
    let runtime_clone_for_renderer = runtime.clone();
    let renderer_resource = Arc::new(RendererResourceCapability::new(
        config.companion.skin.clone(),
        move || runtime_clone_for_renderer.get_active_character_id(),
    ));
    let vision_service = Arc::new(VisionService::new_shared(shared_config.clone()));
    let desktop_capture = Arc::new(DesktopCaptureCapability::new());
    let camera_capture = Arc::new(CameraCaptureCapability::new());
    registry.register_object(runtime.clone() as Arc<dyn AppObject>)?;
    registry.register_object(Arc::new(DescriptorObject::new(ObjectMetadata::new(
        "window.main",
        ObjectType::Window,
        "Main Window",
    ))))?;

    let characters_dir = get_project_root().join("Characters");
    let catalog = crate::infra::loader::character::CharacterCatalog::scan(&characters_dir);
    for character in catalog.characters {
        registry.register_object(Arc::new(character) as Arc<dyn AppObject>)?;
    }

    let renderable_mascot = Arc::new(crate::renderer::renderable_mascot::RenderableMascot::new());
    let renderable_bubble = Arc::new(crate::renderer::renderable_bubble::RenderableBubble::new());
    let renderable_toolbar =
        Arc::new(crate::renderer::renderable_toolbar::RenderableToolbar::new());
    registry.register_object(renderable_mascot.clone() as Arc<dyn AppObject>)?;
    registry.register_object(renderable_bubble.clone() as Arc<dyn AppObject>)?;
    registry.register_object(renderable_toolbar.clone() as Arc<dyn AppObject>)?;

    registry.register_object(repo.clone() as Arc<dyn AppObject>)?;
    registry.register_capability(memory_service.clone())?;
    registry.register_object(dialogue_service.clone() as Arc<dyn AppObject>)?;
    registry.register_object(conversation_service.clone() as Arc<dyn AppObject>)?;
    registry.register_capability(tts_service.clone())?;
    registry.register_capability(asr_service.clone())?;
    registry.register_capability(interactive_voice)?;
    registry.register_capability(renderer_resource)?;
    registry.register_capability(vision_service.clone())?;
    registry.register_capability(desktop_capture)?;
    registry.register_capability(camera_capture)?;

    // Phase 3A: Register world artifact + TODO capabilities (agent-usable)
    let world_artifact_write =
        Arc::new(crate::service::agent::capabilities::WorldArtifactWriteCapability::new());
    let world_artifact_list =
        Arc::new(crate::service::agent::capabilities::WorldArtifactListCapability::new());
    let world_artifact_read =
        Arc::new(crate::service::agent::capabilities::WorldArtifactReadCapability::new());
    let world_artifact_search =
        Arc::new(crate::service::agent::capabilities::WorldArtifactSearchCapability::new());
    let todo_manage = Arc::new(crate::service::agent::capabilities::TodoManageCapability::new());
    registry.register_capability(world_artifact_write)?;
    registry.register_capability(world_artifact_list)?;
    registry.register_capability(world_artifact_read)?;
    registry.register_capability(world_artifact_search)?;
    registry.register_capability(todo_manage)?;

    // Phase 3B: Register web observation capabilities (agent-usable)
    let web_search = Arc::new(
        crate::service::agent::capabilities::WebSearchCapability::new(shared_config.clone()),
    );
    let read_web_page = Arc::new(crate::service::agent::capabilities::WebPageReadCapability::new());
    let extract_web_links =
        Arc::new(crate::service::agent::capabilities::WebLinkExtractCapability::new());
    let clip_web_page_to_world =
        Arc::new(crate::service::agent::capabilities::WebClipToWorldCapability::new());
    let open_elaina_browser = Arc::new(
        crate::service::agent::capabilities::BrowserOpenCapability::new(event_bus.clone()),
    );
    let close_elaina_browser = Arc::new(
        crate::service::agent::capabilities::BrowserCloseCapability::new(event_bus.clone()),
    );
    let clear_browser_page_cache =
        Arc::new(crate::service::agent::capabilities::BrowserClearCacheCapability::new());
    registry.register_capability(web_search)?;
    registry.register_capability(Arc::new(
        crate::service::agent::image_generation::ImageGenerationCapability::new(
            shared_config.clone(),
            event_bus.clone(),
        ),
    ))?;
    registry.register_capability(read_web_page)?;
    registry.register_capability(extract_web_links)?;
    registry.register_capability(clip_web_page_to_world)?;
    registry.register_capability(open_elaina_browser)?;
    registry.register_capability(close_elaina_browser)?;
    registry.register_capability(clear_browser_page_cache)?;

    // Phase 3C: Register local system + renderer effect capabilities (sensitive)
    let read_file = Arc::new(crate::service::agent::capabilities::FileReadCapability::new());
    let set_system_volume =
        Arc::new(crate::service::agent::capabilities::SystemVolumeCapability::new());
    let change_avatar_skin = Arc::new(
        crate::service::agent::capabilities::AvatarSkinCapability::new(Arc::downgrade(
            &agent_runtime,
        )),
    );
    let read_system_time =
        Arc::new(crate::service::agent::capabilities::SystemTimeCapability::new());
    registry.register_capability(read_file)?;
    registry.register_capability(set_system_volume)?;
    registry.register_capability(change_avatar_skin)?;
    registry.register_capability(read_system_time)?;

    // Phase 7 (V7 Agent Runtime): foundation capabilities. search_files is
    // read-only but grant-gated because it discloses project text; agent_memory
    // is a safe, profile-scoped key-value store.
    let search_files = Arc::new(crate::service::agent::file_ops::FileSearchCapability::new());
    registry.register_capability(search_files)?;
    let agent_memory_store = Arc::new(crate::infra::database::agent_memory::AgentMemoryStore::new(
        database.clone(),
    ));
    let agent_memory = Arc::new(
        crate::service::agent::agent_memory::AgentMemoryCapability::new(agent_memory_store.clone()),
    );
    registry.register_capability(agent_memory)?;
    dialogue_service.attach_discovery_memory(agent_memory_store.clone());
    let continuity_planner = Arc::new(crate::service::agent::continuity::ContinuityPlanner::new(
        repo.clone() as Arc<dyn MemoryRepo>,
        agent_memory_store.clone(),
        shared_config.clone(),
    ));
    let autonomous_discovery_service = Arc::new(
        crate::service::agent::autonomous_discovery::AutonomousDiscoveryService::new(
            repo.clone() as Arc<dyn MemoryRepo>,
            agent_memory_store,
        )?,
    );
    // Dangerous, grant-gated file mutation. Registered so a granted principal
    // can use it, but excluded from the default agent profile — invocation
    // requires an explicit security grant.
    let write_file_cap = Arc::new(crate::service::agent::file_ops::FileWriteCapability::new());
    registry.register_capability(write_file_cap)?;
    let patch_file_cap = Arc::new(crate::service::agent::file_ops::FilePatchCapability::new());
    registry.register_capability(patch_file_cap)?;
    // Process-execution implementations remain inactive scaffolding. They are
    // intentionally not registered until cross-platform process-tree cleanup,
    // cancellation, and pipe-drain behavior have executable evidence.

    // Phase 1 (coding_agent): Register service.coding_agent + read-only capabilities
    registry.register_object(Arc::new(DescriptorObject::new(ObjectMetadata::new(
        "service.coding_agent",
        ObjectType::Service,
        "Coding Agent Service",
    ))))?;
    let coding_read_status =
        Arc::new(crate::service::coding_agent::capabilities::ReadStatusCapability::new());
    let coding_read_log_tail =
        Arc::new(crate::service::coding_agent::capabilities::ReadLogTailCapability::new());
    registry.register_capability(coding_read_status)?;
    registry.register_capability(coding_read_log_tail)?;

    // Phase 2 (coding_agent): Register fake adapter for contract validation
    let sessions_dir = get_project_root().join(".elaina").join("coding_sessions");
    let fake_adapter = Arc::new(crate::infra::coding_agent::fake::FakeAdapter::new(
        sessions_dir.clone(),
    ));
    runtime.adapter_registry.register(
        fake_adapter.clone() as Arc<dyn crate::interface::coding_adapter::CodingToolAdapter>
    )?;
    registry.register_object(fake_adapter as Arc<dyn AppObject>)?;

    // Phase 3/6 (coding_agent): Register local and detachable backend adapters
    let codex_adapter = Arc::new(crate::infra::coding_agent::codex::CodexAdapter::new(
        sessions_dir.clone(),
    ));
    let claude_code_adapter = Arc::new(
        crate::infra::coding_agent::claude_code::ClaudeCodeAdapter::new(sessions_dir.clone()),
    );
    let mcp_adapter = Arc::new(crate::infra::coding_agent::mcp::McpAdapter::new(
        sessions_dir.clone(),
    ));
    let codex_installed = codex_adapter.is_installed();
    let claude_installed = claude_code_adapter.is_installed();
    let mcp_installed = mcp_adapter.is_installed();
    runtime.adapter_registry.register(
        codex_adapter.clone() as Arc<dyn crate::interface::coding_adapter::CodingToolAdapter>
    )?;
    runtime
        .adapter_registry
        .register(claude_code_adapter.clone()
            as Arc<dyn crate::interface::coding_adapter::CodingToolAdapter>)?;
    runtime.adapter_registry.register(
        mcp_adapter.clone() as Arc<dyn crate::interface::coding_adapter::CodingToolAdapter>
    )?;
    registry.register_object(codex_adapter as Arc<dyn AppObject>)?;
    registry.register_object(claude_code_adapter as Arc<dyn AppObject>)?;
    registry.register_object(mcp_adapter as Arc<dyn AppObject>)?;
    tracing::info!(
        "Coding-tool adapters: codex={} claude_code={} mcp={}",
        if codex_installed {
            "installed"
        } else {
            "not_installed"
        },
        if claude_installed {
            "installed"
        } else {
            "not_installed"
        },
        if mcp_installed {
            "installed"
        } else {
            "not_installed"
        },
    );

    // Slice A (coding_agent): Register write capabilities (dual-role CommandHandler)
    let coding_start_session = Arc::new(
        crate::service::coding_agent::capabilities::StartSessionCapability::new(
            runtime.adapter_registry.clone(),
            event_bus.clone(),
        ),
    );
    let coding_send_message = Arc::new(
        crate::service::coding_agent::capabilities::SendMessageCapability::new(
            runtime.adapter_registry.clone(),
            event_bus.clone(),
        ),
    );
    let coding_cancel_session = Arc::new(
        crate::service::coding_agent::capabilities::CancelSessionCapability::new(
            runtime.adapter_registry.clone(),
            event_bus.clone(),
        ),
    );
    registry.register_capability(Arc::new(
        crate::service::coding_agent::prepare::PrepareSessionCapability::new(
            runtime.adapter_registry.clone(),
            event_bus.clone(),
        ),
    ))?;
    registry.register_capability(coding_start_session)?;
    registry.register_capability(coding_send_message)?;
    registry.register_capability(coding_cancel_session)?;

    // Slice D (coding_agent): Register diff/artifact read + approve/discard capabilities
    let coding_collect_diff =
        Arc::new(crate::service::coding_agent::capabilities::CollectDiffCapability::new());
    let coding_collect_artifacts =
        Arc::new(crate::service::coding_agent::capabilities::CollectArtifactsCapability::new());
    let coding_approve_step = Arc::new(
        crate::service::coding_agent::capabilities::ApproveStepCapability::new(
            runtime.adapter_registry.clone(),
            event_bus.clone(),
        ),
    );
    let coding_discard_session = Arc::new(
        crate::service::coding_agent::capabilities::DiscardSessionCapability::new(
            runtime.adapter_registry.clone(),
            event_bus.clone(),
        ),
    );
    registry.register_capability(coding_collect_diff)?;
    registry.register_capability(coding_collect_artifacts)?;
    registry.register_capability(coding_approve_step)?;
    registry.register_capability(coding_discard_session)?;

    for provider in build_provider_catalog(&config) {
        registry.register_provider(provider)?;
    }

    // Prewarm performs synthesis through the registry, even if the HTTP service
    // is already online. Start it only after every provider is registered.
    if config.companion.prewarm_tts {
        let warm_tts = tts_service.clone();
        tokio::spawn(async move {
            if let Err(error) = warm_tts.prewarm_selected_provider().await {
                tracing::warn!("TTS prewarm degraded: {error}");
            }
        });
    }

    let dialogue_engine = Arc::new(DialogueEngine::spawn_lumos(
        dialogue_service.clone(),
        asr_service.clone(),
        event_bus.clone(),
        DIALOGUE_QUEUE_CAPACITY,
    ));
    registry.register_object(dialogue_engine.clone() as Arc<dyn AppObject>)?;
    let conversation_engine = Arc::new(DialogueEngine::spawn_stardust(
        conversation_service.clone(),
        asr_service.clone(),
        event_bus.clone(),
        DIALOGUE_QUEUE_CAPACITY,
    ));
    registry.register_object(conversation_engine.clone() as Arc<dyn AppObject>)?;

    let multimodal_engine = Arc::new(MultimodalEngine::spawn(
        tts_service.clone(),
        asr_service.clone(),
        vision_service.clone(),
        event_bus.clone(),
    ));
    dialogue_service.attach_speech_stream_sink(&multimodal_engine);
    conversation_service.attach_speech_stream_sink(&multimodal_engine);
    registry.register_object(multimodal_engine.clone() as Arc<dyn AppObject>)?;

    // Plugins register only after every core object, capability, provider, and
    // engine so a manifest cannot reserve a core identity before bootstrap.
    let plugins_dir = get_project_root().join("Plugins");
    if plugins_dir.exists() {
        match crate::plugin::runtime::scan_plugins(&plugins_dir) {
            Ok(discovered) => {
                for plugin in discovered {
                    if let Err(e) = plugin.register_descriptors(&registry) {
                        tracing::error!(
                            "Failed to register descriptors for plugin '{}': {}",
                            plugin.manifest.id,
                            e
                        );
                    }
                    if let Some(impl_path) = &plugin.impl_path {
                        tracing::info!(
                            "Plugin '{}' has runtime implementation at {}",
                            plugin.manifest.id,
                            impl_path.display()
                        );
                    }
                }
            }
            Err(e) => {
                tracing::warn!("Failed to scan plugins: {e}");
            }
        }
    }

    // ── Coding-agent restart recovery: scan orphaned sessions ──────────
    // Only runs when coding_sessions directory exists (no-op on first run).
    let recovered =
        crate::infra::coding_agent::restart_recovery::recover_orphaned_sessions(&sessions_dir);
    if !recovered.is_empty() {
        tracing::info!(
            "Coding-agent restart recovery: {} orphaned session(s) recovered",
            recovered.len()
        );
        for r in &recovered {
            let event = crate::interface::ObjectEvent::new(
                crate::interface::new_protocol_id("evt_ca_recovery"),
                "service.coding_agent",
                crate::interface::EventKind::CapabilityFailed,
            )
            .with_target("ui.frontend")
            .with_status(crate::interface::OperationStatus::Failed)
            .with_payload(serde_json::json!({
                "event": "coding_agent_session_recovered",
                "session_id": r.session_id,
                "adapter": r.adapter,
                "previous_status": r.previous_status,
                "recovered_status": r.recovered_status,
                "pid_alive": r.pid_alive,
                "reattachable": r.reattachable,
                "recovery_action": r.recovery_action,
            }));
            event_bus.emit_object(event);
        }
    }

    Ok(AppContext {
        config: shared_config,
        repo: repo as Arc<dyn MemoryRepo>,
        event_bus,
        dialogue_service,
        conversation_service,
        memory_service,
        autonomous_discovery_service,
        continuity_planner,
        offline_travel_bridge,
        tts_service,
        asr_service,
        vision_service,
        object_registry: registry.clone(),
        system_prompt,
        dialogue_engine,
        conversation_engine,
        multimodal_engine,
        runtime,
        vfs_mount,
        process_supervisor: supervisor,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::interface::CommandHandler;

    #[tokio::test]
    async fn test_bootstrap_registers_medium_term_capabilities_and_providers() {
        let (event_bus, _rx) = EventBus::new(128);
        let ctx = bootstrap(event_bus).await.unwrap();

        let capability_ids: Vec<String> = ctx
            .object_registry
            .list_capabilities()
            .unwrap()
            .into_iter()
            .map(|capability| capability.id)
            .collect();

        for expected in [
            "capability.speech_synthesis",
            "capability.speech_recognition",
            "capability.vision_analysis",
            "capability.desktop_capture",
            "capability.camera_capture",
            "capability.world_book_search",
            // Phase 3A: world artifact + TODO capabilities
            "capability.write_world_artifact",
            "capability.list_world_artifacts",
            "capability.read_world_artifact",
            "capability.search_world_artifacts",
            "capability.manage_todos",
            // Phase 3B: web observation capabilities
            "capability.web_search",
            "capability.read_web_page",
            "capability.extract_web_links",
            "capability.clip_web_page_to_world",
            "capability.open_elaina_browser",
            "capability.close_elaina_browser",
            "capability.clear_browser_page_cache",
            // Phase 3C: local system + renderer effect capabilities
            "capability.read_file",
            "capability.set_system_volume",
            "capability.change_avatar_skin",
            "capability.read_system_time",
            // Phase 7: V7 Agent Runtime foundation capabilities
            "capability.search_files",
            "capability.agent_memory",
            // Phase 7: grant-gated file mutation (registered, not default-profile)
            "capability.write_file",
            "capability.patch_file",
        ] {
            assert!(
                capability_ids.iter().any(|id| id == expected),
                "missing registered capability {expected}"
            );
        }
        for deferred in ["capability.execute_command", "capability.execute_code"] {
            assert!(
                !capability_ids.iter().any(|id| id == deferred),
                "deferred process capability must not be registered: {deferred}"
            );
        }

        let provider_count = ctx.object_registry.list_providers().unwrap().len();
        assert_eq!(
            provider_count,
            ctx.config.read().unwrap().providers.len() + 2
        );

        let object_ids: Vec<String> = ctx
            .object_registry
            .list_objects()
            .unwrap()
            .into_iter()
            .map(|object| object.id)
            .collect();
        assert!(
            object_ids.iter().any(|id| id == "window.main"),
            "missing registered window.main descriptor"
        );

        let readiness = ctx
            .runtime
            .handle_command(
                crate::interface::AppCommand::new(
                    "cmd_readiness_gate",
                    "ui.frontend",
                    "runtime.elaina",
                    crate::interface::CommandKind::SettingsRead,
                )
                .with_payload(serde_json::json!({ "scope": "readiness_gate" })),
            )
            .await
            .unwrap();
        assert_eq!(readiness.payload["version"], env!("CARGO_PKG_VERSION"));
        assert_eq!(readiness.payload["ready"], true, "{}", readiness.payload);
    }
}
