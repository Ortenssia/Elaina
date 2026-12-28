use std::sync::Arc;

use crate::engine::dialogue_engine::DialogueEngine;
use crate::engine::multimodal_engine::MultimodalEngine;
#[cfg(feature = "postgres")]
use crate::infra::database::postgres::PostgresDatabase;
#[cfg(feature = "postgres")]
use crate::infra::database::postgres_memory::PostgresMemoryRepository;
use crate::infra::database::sqlite_memory::SqliteMemoryRepository;
use crate::infra::database::MemoryRepo;
use crate::infra::loader::canonical_world_book::load_canonical_world_book;
use crate::infra::loader::config::load_or_create_runtime_config;
use crate::infra::loader::env::load_dotenv;
use crate::infra::loader::paths::get_config_dir;
use crate::infra::loader::paths::get_project_root;
use crate::infra::loader::persona::load_persona_system_prompt;
use crate::infra::providers::catalog::build_provider_catalog;
use crate::interface::bus::EventBus;
use crate::interface::{AppObject, DescriptorObject, ObjectMetadata, ObjectRegistry, ObjectType};
use crate::renderer::resource::RendererResourceCapability;
use crate::runtime::AppRuntime;
use crate::service::dialogue::service::LumosDialogueService;
use crate::service::media::{CameraCaptureCapability, DesktopCaptureCapability};
use crate::service::memory::MemoryService;
use crate::service::speech::asr::AsrService;
use crate::service::speech::interactive_voice::InteractiveVoiceCapability;
use crate::service::speech::tts::TtsService;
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
    pub memory_service: Arc<MemoryService>,
    pub continuity_planner: Arc<crate::service::agent::continuity::ContinuityPlanner>,
    pub offline_travel_bridge:
        Arc<std::sync::RwLock<Option<crate::domain::life::state::OfflineTravelBridge>>>,
    pub tts_service: Arc<TtsService>,
    pub asr_service: Arc<AsrService>,
    pub vision_service: Arc<VisionService>,
    pub object_registry: Arc<ObjectRegistry>,
    /// Direct cached references to the 3 interactive overlay hit-test surfaces
    /// (mascot, bubble, toolbar) so the 125 Hz click-through loop never locks `ObjectRegistry`.
    pub hit_test_sources: Vec<Arc<dyn crate::interface::renderer::HitTestSource>>,
    pub system_prompt: String,
    pub dialogue_engine: Arc<DialogueEngine>,
    pub multimodal_engine: Arc<MultimodalEngine>,
    pub runtime: Arc<AppRuntime>,
    pub vfs_mount: Arc<crate::infra::vfs::VfsMount>,
}

/// Open the relational memory authority.
///
/// - Explicit `ELAINA_DATABASE_URL` pointing to PostgreSQL (`postgres://`, `postgresql://`,
///   or libpq `host=...`) keeps existing PostgreSQL installations unchanged.
/// - Absent/blank `ELAINA_DATABASE_URL` (or `sqlite://<path>`) opens zero-config embedded
///   SQLite at `<data_root>/Data/elaina_memory.sqlite`, eliminating external DB setup.
fn open_memory_repository(
    root: &std::path::Path,
) -> Result<(Arc<dyn MemoryRepo>, Arc<dyn AppObject>)> {
    let raw_url = std::env::var("ELAINA_DATABASE_URL").unwrap_or_default();
    let trimmed = raw_url.trim();
    let use_postgres = !trimmed.is_empty()
        && !trimmed.starts_with("sqlite:")
        && !trimmed.eq_ignore_ascii_case("sqlite");

    if use_postgres {
        #[cfg(feature = "postgres")]
        {
            let database = Arc::new(PostgresDatabase::from_env()?);
            let database_health = database.health_snapshot()?;
            tracing::info!(
                database = %database_health["database"],
                user = %database_health["user"],
                server_version = %database_health["server_version"],
                migration_count = %database_health["migration_count"],
                "PostgreSQL persistence authority is ready"
            );
            let repo = Arc::new(PostgresMemoryRepository::new(database));
            return Ok((repo.clone() as Arc<dyn MemoryRepo>, repo as Arc<dyn AppObject>));
        }
        #[cfg(not(feature = "postgres"))]
        {
            return Err(crate::AppError::Unsupported(
                "PostgreSQL persistence is disabled on this build; omit ELAINA_DATABASE_URL or use sqlite://".into(),
            ));
        }
    }
    {
        let sqlite_path = if let Some(rest) = trimmed.strip_prefix("sqlite://") {
            let p = rest.trim();
            if p.is_empty() {
                root.join("Data").join("elaina_memory.sqlite")
            } else {
                std::path::PathBuf::from(p)
            }
        } else if let Some(rest) = trimmed.strip_prefix("sqlite:") {
            let p = rest.trim();
            if p.is_empty() {
                root.join("Data").join("elaina_memory.sqlite")
            } else {
                std::path::PathBuf::from(p)
            }
        } else {
            root.join("Data").join("elaina_memory.sqlite")
        };
        let repo = Arc::new(SqliteMemoryRepository::open(&sqlite_path)?);
        let health = repo.persistence_health()?;
        tracing::info!(
            backend = "sqlite",
            database = %health["database"],
            server_version = %health["server_version"],
            migration_count = %health["migration_count"],
            "Embedded SQLite persistence authority is ready"
        );
        Ok((repo.clone() as Arc<dyn MemoryRepo>, repo as Arc<dyn AppObject>))
    }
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

    let (repo_dyn, repo_obj) = open_memory_repository(&root)?;

    let canonical_world_book_path = root
        .join("Characters")
        .join("Elaina")
        .join("World")
        .join("Canon")
        .join("world_book.yaml");
    if canonical_world_book_path.is_file() {
        let canonical_world_book = load_canonical_world_book(&canonical_world_book_path, "elaina")?;
        let canonical_lore_report = repo_dyn.sync_managed_lore_entries(
            &canonical_world_book.source,
            &canonical_world_book.entries,
        )?;
        tracing::info!(
            source = %canonical_world_book.source,
            entries = canonical_lore_report.entries,
            removed = canonical_lore_report.removed,
            path = %canonical_world_book_path.display(),
            "Canonical character World Book synchronized"
        );
    } else {
        tracing::warn!(
            path = %canonical_world_book_path.display(),
            "Canonical character World Book file not found; continuing without managed canon lore"
        );
    }

    let system_prompt = load_persona_system_prompt(&config.companion.skin)?;

    let runtime = Arc::new(AppRuntime::new_with_root(
        config.clone(),
        repo_dyn.clone(),
        event_bus.clone(),
        vfs_mount.clone(),
        &root,
    ));
    let shared_config = runtime.config.clone();
    let offline_travel_bridge = Arc::new(std::sync::RwLock::new(
        runtime
            .lumos
            .read()
            .ok()
            .and_then(|engine| engine.state.offline_travel_bridge.clone()),
    ));
    let registry = runtime.registry.clone();
    let agent_runtime: Arc<dyn crate::interface::AgentRuntimePort> = runtime.clone();

    let memory_service = Arc::new(
        MemoryService::new_shared(
            repo_dyn.clone(),
            shared_config.clone(),
            runtime.local_embedder.clone(),
        )
        .with_handbook(runtime.handbook.clone(), runtime.event_bus.clone()),
    );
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
            agent_runtime.clone(),
        ),
    );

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
    ));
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
    let hit_test_sources: Vec<Arc<dyn crate::interface::renderer::HitTestSource>> = vec![
        renderable_mascot.clone(),
        renderable_bubble.clone(),
        renderable_toolbar.clone(),
    ];
    registry.register_object(renderable_mascot.clone() as Arc<dyn AppObject>)?;
    registry.register_object(renderable_bubble.clone() as Arc<dyn AppObject>)?;
    registry.register_object(renderable_toolbar.clone() as Arc<dyn AppObject>)?;

    registry.register_object(repo_obj)?;
    registry.register_capability(memory_service.clone())?;
    registry.register_object(dialogue_service.clone() as Arc<dyn AppObject>)?;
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
    registry.register_capability(world_artifact_write)?;
    registry.register_capability(world_artifact_list)?;
    registry.register_capability(world_artifact_read)?;
    registry.register_capability(world_artifact_search)?;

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
    let set_system_volume =
        Arc::new(crate::service::agent::capabilities::SystemVolumeCapability::new());
    let change_avatar_skin = Arc::new(
        crate::service::agent::capabilities::AvatarSkinCapability::new(Arc::downgrade(
            &agent_runtime,
        )),
    );
    let read_system_time =
        Arc::new(crate::service::agent::capabilities::SystemTimeCapability::new());
    registry.register_capability(set_system_volume)?;
    registry.register_capability(change_avatar_skin)?;
    registry.register_capability(read_system_time)?;

    let continuity_planner = Arc::new(crate::service::agent::continuity::ContinuityPlanner::new(
        repo_dyn.clone(),
        shared_config.clone(),
    ));

    for provider in build_provider_catalog(&config) {
        registry.register_provider(provider)?;
    }

    if config.companion.prewarm_tts {
        tts_service.prewarm_native_tts_async();
    }

    let dialogue_engine = Arc::new(DialogueEngine::spawn_lumos(
        dialogue_service.clone(),
        asr_service.clone(),
        event_bus.clone(),
        DIALOGUE_QUEUE_CAPACITY,
    ));
    registry.register_object(dialogue_engine.clone() as Arc<dyn AppObject>)?;

    let multimodal_engine = Arc::new(MultimodalEngine::spawn_with_audio_lease(
        tts_service.clone(),
        asr_service.clone(),
        vision_service.clone(),
        event_bus.clone(),
        runtime.audio_surface_lease(),
    ));
    dialogue_service.attach_speech_stream_sink(&multimodal_engine);
    registry.register_object(multimodal_engine.clone() as Arc<dyn AppObject>)?;

    Ok(AppContext {
        config: shared_config,
        repo: repo_dyn,
        event_bus,
        dialogue_service,
        memory_service,
        continuity_planner,
        offline_travel_bridge,
        tts_service,
        asr_service,
        vision_service,
        object_registry: registry.clone(),
        hit_test_sources,
        system_prompt,
        dialogue_engine,
        multimodal_engine,
        runtime,
        vfs_mount,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    struct ScopedEnvSqliteDb {
        prev: Option<std::ffi::OsString>,
        db_path: std::path::PathBuf,
    }

    impl ScopedEnvSqliteDb {
        fn new() -> Self {
            let db_path = std::env::temp_dir().join(format!(
                "elaina_bootstrap_test_{}.sqlite",
                crate::interface::new_protocol_id("db")
            ));
            let prev = std::env::var_os("ELAINA_DATABASE_URL");
            std::env::set_var(
                "ELAINA_DATABASE_URL",
                format!("sqlite://{}", db_path.display()),
            );
            Self { prev, db_path }
        }
    }

    impl Drop for ScopedEnvSqliteDb {
        fn drop(&mut self) {
            match &self.prev {
                Some(v) => std::env::set_var("ELAINA_DATABASE_URL", v),
                None => std::env::remove_var("ELAINA_DATABASE_URL"),
            }
            let _ = std::fs::remove_file(&self.db_path);
        }
    }

    #[tokio::test]
    async fn test_bootstrap_registers_medium_term_capabilities_and_providers() {
        let _db_guard = ScopedEnvSqliteDb::new();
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
            // Phase 3A: world artifact capabilities
            "capability.write_world_artifact",
            "capability.list_world_artifacts",
            "capability.read_world_artifact",
            "capability.search_world_artifacts",
            // Phase 3B: web observation capabilities
            "capability.web_search",
            "capability.read_web_page",
            "capability.extract_web_links",
            "capability.clip_web_page_to_world",
            "capability.open_elaina_browser",
            "capability.close_elaina_browser",
            "capability.clear_browser_page_cache",
            // Phase 3C: local system + renderer effect capabilities
            "capability.set_system_volume",
            "capability.change_avatar_skin",
            "capability.read_system_time",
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
            ctx.config.read().unwrap().providers.len() + 1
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
    }

    #[tokio::test]
    async fn multimodal_engine_suppresses_companion_speech_when_theater_holds_audio_lease() {
        use crate::domain::stage::StageSurface;
        use crate::interface::event_types::AppEvent;
        use crate::interface::OperationStatus;
        use crate::service::performance::AudioSurfaceLease;
        use std::collections::HashSet;

        let (event_bus, mut events) = EventBus::new(64);
        let shared_config = Arc::new(std::sync::RwLock::new(
            crate::infra::loader::config::RuntimeConfig::default(),
        ));
        let registry = Arc::new(ObjectRegistry::new());
        let tts = Arc::new(TtsService::new(
            shared_config.clone(),
            Arc::new(String::new),
            Arc::new(|| "elaina".to_string()),
            registry,
        ));
        let asr = Arc::new(AsrService::new_shared(shared_config.clone()));
        let vision = Arc::new(VisionService::new_shared(shared_config));
        let lease = AudioSurfaceLease::new();
        let theater_token = lease.acquire(StageSurface::Theater);

        let engine = MultimodalEngine::spawn_with_audio_lease(
            tts,
            asr,
            vision,
            event_bus,
            lease.clone(),
        );

        engine.synthesize_tracked(
            "cmd_comp_1".into(),
            "speech_comp_1".into(),
            "你好，旅人。",
            "Normal",
            None,
            "default".into(),
            "companion".into(),
            true,
            Some("zh".into()),
        );
        engine
            .begin_speech_stream(
                "cmd_stream_1".into(),
                "speech_stream_1".into(),
                "turn_1".into(),
                "default".into(),
                "companion".into(),
                "欢迎回来。".into(),
                "zh".into(),
                1,
            )
            .unwrap();
        engine
            .append_speech_beat("speech_stream_1", 1, "欢迎回来。", "Normal", 0)
            .unwrap();
        engine.commit_speech_stream("speech_stream_1").unwrap();

        let mut cancelled_ids = HashSet::new();
        while cancelled_ids.len() < 2 {
            let event = tokio::time::timeout(std::time::Duration::from_secs(2), events.recv())
                .await
                .expect("expected cancelled lifecycle events")
                .expect("event bus closed");
            if let AppEvent::Object(obj) = event {
                if obj.status == Some(OperationStatus::Cancelled) {
                    if let Some(cid) = obj.correlation_id {
                        cancelled_ids.insert(cid);
                    }
                }
            }
        }
        assert!(cancelled_ids.contains("speech_comp_1"));
        assert!(cancelled_ids.contains("speech_stream_1"));
        assert!(lease.is_active(StageSurface::Theater, theater_token));
        assert_eq!(lease.active_surface(), Some(StageSurface::Theater));
    }
}
