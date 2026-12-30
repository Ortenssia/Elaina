use std::sync::{Arc, Mutex};

use elaina_core::infra::database::sqlite_memory::SqliteMemoryRepository;
use elaina_core::infra::database::MemoryRepo;
use elaina_core::infra::loader::config::load_or_create_runtime_config;
use elaina_core::infra::loader::paths::{
    configure_runtime_paths, get_config_dir, get_project_root,
    seed_writable_defaults_from_resources,
};
use elaina_core::infra::providers::catalog::build_provider_catalog;
use elaina_core::infra::vfs::{LocalFsBackend, VfsMount};
use elaina_core::interface::bus::EventBus;
use elaina_core::interface::event_types::AppEvent;
use elaina_core::interface::{
    AppCommand, AppObject, CommandKind, CommandResult, ProtocolError,
};
use elaina_core::runtime::AppRuntime;
use elaina_core::service::speech::tts::TtsService;
use tauri::{Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder};
use tokio::sync::broadcast;

pub mod sandbox_protocol;

pub struct MobileAppState {
    pub runtime: Option<Arc<AppRuntime>>,
    pub bootstrap_error: Option<String>,
    pub event_bus: EventBus,
}

pub type ManagedMobileState = Mutex<MobileAppState>;

fn bootstrap_mobile_runtime(event_bus: EventBus) -> elaina_core::Result<Arc<AppRuntime>> {
    let root = get_project_root();
    for rel in [
        "Config",
        "Data",
        "Data/Runtime",
        "Data/Theater",
        "Data/Fonts",
    ] {
        let _ = std::fs::create_dir_all(root.join(rel));
    }

    let config = load_or_create_runtime_config(&get_config_dir())?;

    let vfs_mount = Arc::new(VfsMount::new());
    vfs_mount.mount("/sys", Arc::new(LocalFsBackend::new(root.join("Config"))));
    vfs_mount.mount("/shared", Arc::new(LocalFsBackend::new(root.join("Data"))));

    let sqlite_path = root.join("Data").join("elaina_memory.sqlite");
    let repo = Arc::new(SqliteMemoryRepository::open(&sqlite_path)?);
    let repo_dyn: Arc<dyn MemoryRepo> = repo.clone();
    let repo_obj: Arc<dyn AppObject> = repo;

    let runtime = Arc::new(AppRuntime::new_with_root(
        config.clone(),
        repo_dyn,
        event_bus,
        vfs_mount,
        &root,
    ));

    let _ = runtime
        .registry
        .register_object(runtime.clone() as Arc<dyn AppObject>);
    let _ = runtime.registry.register_object(repo_obj);

    let theater_for_tts = runtime.theater();
    let tts_service = Arc::new(
        TtsService::new(
            runtime.config.clone(),
            Arc::new(|| String::new()),
            Arc::new(|| "Elaina".to_string()),
            runtime.registry.clone(),
        )
        .with_remote_tts_peer(Arc::new(move || {
            let cfg = theater_for_tts.load_sync_config().ok()?;
            let url = cfg.lan_url.trim().trim_end_matches('/').to_string();
            let token = cfg.lan_token.trim().to_string();
            if url.is_empty() || token.is_empty() {
                None
            } else {
                Some((url, token))
            }
        })),
    );
    let _ = runtime
        .registry
        .register_object(tts_service as Arc<dyn AppObject>);

    for provider in build_provider_catalog(&config) {
        let _ = runtime.registry.register_provider(provider);
    }

    Ok(runtime)
}

#[tauri::command]
async fn dispatch_app_command(
    state: State<'_, ManagedMobileState>,
    mut command: AppCommand,
) -> Result<CommandResult, String> {
    let discovery = matches!(&command.kind, CommandKind::SettingsRead)
        && command
            .payload
            .get("scope")
            .and_then(serde_json::Value::as_str)
            == Some("status");

    let mut retries = 0u32;
    let runtime = loop {
        let rt_opt = {
            let guard = state.lock().map_err(|e| format!("Lock poisoned: {e}"))?;
            if let Some(error) = &guard.bootstrap_error {
                return Err(format!("Mobile backend bootstrap failed: {error}"));
            }
            guard.runtime.clone()
        };
        if let Some(rt) = rt_opt {
            break rt;
        }
        if discovery || retries > 150 {
            return Err("App not bootstrapped".to_string());
        }
        retries += 1;
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    };

    let claimed_source = command.source.clone();
    command.source = "ui.frontend".to_string();
    if claimed_source != command.source {
        if let Some(payload) = command.payload.as_object_mut() {
            payload.insert(
                "_transport_claimed_source".to_string(),
                serde_json::Value::String(claimed_source),
            );
        }
    }

    let error_cmd_meta = (
        command.id.clone(),
        command.source.clone(),
        command.target.clone(),
        command.kind.clone(),
        command.correlation_id.clone(),
    );

    match runtime.dispatch(command).await {
        Ok(result) => Ok(result),
        Err(error) => {
            let (id, source, target, kind, correlation_id) = error_cmd_meta;
            let mut stub = AppCommand::new(id, source, target, kind);
            stub.correlation_id = correlation_id;
            Ok(CommandResult::failed(&stub, ProtocolError::from(&error)))
        }
    }
}

#[tauri::command]
fn get_my_label(window: tauri::WebviewWindow) -> String {
    window.label().to_string()
}

#[tauri::command]
fn get_registered_objects(state: State<'_, ManagedMobileState>) -> Result<serde_json::Value, String> {
    let runtime = {
        let guard = state.lock().map_err(|e| format!("Lock poisoned: {e}"))?;
        guard.runtime.clone()
    };
    let Some(runtime) = runtime else {
        return Ok(serde_json::json!([]));
    };
    let list = runtime
        .registry
        .list_objects()
        .map_err(|e| e.to_string())?;
    serde_json::to_value(list).map_err(|e| e.to_string())
}

#[tauri::command]
fn get_registered_capabilities(
    state: State<'_, ManagedMobileState>,
) -> Result<serde_json::Value, String> {
    let runtime = {
        let guard = state.lock().map_err(|e| format!("Lock poisoned: {e}"))?;
        guard.runtime.clone()
    };
    let Some(runtime) = runtime else {
        return Ok(serde_json::json!([]));
    };
    let list = runtime
        .registry
        .list_capabilities()
        .map_err(|e| e.to_string())?;
    serde_json::to_value(list).map_err(|e| e.to_string())
}

#[tauri::command]
fn get_registered_providers(
    state: State<'_, ManagedMobileState>,
) -> Result<serde_json::Value, String> {
    let runtime = {
        let guard = state.lock().map_err(|e| format!("Lock poisoned: {e}"))?;
        guard.runtime.clone()
    };
    let Some(runtime) = runtime else {
        return Ok(serde_json::json!([]));
    };
    let list = runtime
        .registry
        .list_providers()
        .map_err(|e| e.to_string())?;
    serde_json::to_value(list).map_err(|e| e.to_string())
}

pub fn app_context() -> tauri::Context<tauri::Wry> {
    tauri::generate_context!()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .try_init();

    let event_bus = EventBus::detached(1024);
    let bootstrap_bus = event_bus.clone();
    let forward_bus = event_bus.clone();
    let sandbox_proxy_cache = sandbox_protocol::SandboxProxyCache::default();
    let sandbox_proxy_cache_for_proto = sandbox_proxy_cache.clone();

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .register_asynchronous_uri_scheme_protocol(
            sandbox_protocol::SANDBOX_SCHEME,
            move |ctx, request, responder| {
                let app_handle = ctx.app_handle().clone();
                let cache = sandbox_proxy_cache_for_proto.clone();
                tauri::async_runtime::spawn(async move {
                    let response =
                        sandbox_protocol::handle_sandbox_request(&app_handle, &cache, request).await;
                    responder.respond(response);
                });
            },
        )
        .manage(sandbox_proxy_cache)
        .manage(Mutex::new(MobileAppState {
            runtime: None,
            bootstrap_error: None,
            event_bus: forward_bus,
        }))
        .setup(move |app| {
            let app_handle = app.handle().clone();

            let app_data_dir = app.path().app_data_dir().ok();
            let resource_dir = app.path().resource_dir().ok();
            let runtime_paths = configure_runtime_paths(app_data_dir, resource_dir);
            if let Err(error) = seed_writable_defaults_from_resources() {
                tracing::warn!(
                    "Failed to seed default runtime dirs into {:?}: {error}",
                    runtime_paths.data_root
                );
            }
            tracing::info!(
                data_root = %runtime_paths.data_root.display(),
                resource_root = %runtime_paths.resource_root.display(),
                "Theater Android runtime paths configured"
            );

            if let Err(error) = app
                .asset_protocol_scope()
                .allow_directory(get_project_root(), true)
            {
                tracing::warn!("Failed to allow data root in asset protocol scope: {error}");
            }

            let window_builder = WebviewWindowBuilder::new(
                app,
                "main",
                WebviewUrl::App("index.html".into()),
            )
            .initialization_script("window.__ELAINA_MOBILE__ = true;");

            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            let window_builder = window_builder
                .title("妮可冒险谭")
                .inner_size(412.0, 915.0)
                .resizable(true);

            window_builder.build()?;

            // Async runtime bootstrap so WebView paints immediately.
            tauri::async_runtime::spawn({
                let app_handle = app_handle.clone();
                let bootstrap_bus = bootstrap_bus.clone();
                async move {
                    match tokio::task::spawn_blocking(move || {
                        bootstrap_mobile_runtime(bootstrap_bus)
                    })
                    .await
                    {
                        Ok(Ok(runtime)) => {
                            if let Ok(mut state) =
                                app_handle.state::<ManagedMobileState>().lock()
                            {
                                state.runtime = Some(runtime.clone());
                            }
                            tracing::info!("Theater Android runtime ready");

                            // Refresh provider model lists in the background without blocking startup.
                            tauri::async_runtime::spawn({
                                let catalog_runtime = runtime.clone();
                                async move {
                                    catalog_runtime.refresh_model_catalog_in_background().await;
                                }
                            });

                            // Pre-warm Theater split catalog in background.
                            let prewarm_rt = runtime.clone();
                            let _ = tokio::task::spawn_blocking(move || {
                                prewarm_rt.prewarm_theater_catalog()
                            })
                            .await;
                        }
                        Ok(Err(err)) => {
                            tracing::error!("Theater Android bootstrap failed: {err}");
                            if let Ok(mut state) =
                                app_handle.state::<ManagedMobileState>().lock()
                            {
                                state.bootstrap_error = Some(err.to_string());
                            }
                        }
                        Err(join_err) => {
                            tracing::error!("Theater Android bootstrap task panicked: {join_err}");
                            if let Ok(mut state) =
                                app_handle.state::<ManagedMobileState>().lock()
                            {
                                state.bootstrap_error = Some(join_err.to_string());
                            }
                        }
                    }
                }
            });

            // Forward EventBus envelopes to the WebView.
            let mut event_rx = event_bus.subscribe();
            tauri::async_runtime::spawn(async move {
                loop {
                    let event = match event_rx.recv().await {
                        Ok(e) => e,
                        Err(broadcast::error::RecvError::Lagged(n)) => {
                            tracing::warn!("Mobile EventBus lagged by {n} events");
                            continue;
                        }
                        Err(broadcast::error::RecvError::Closed) => break,
                    };
                    match &event {
                        AppEvent::Object(o) => {
                            let _ = app_handle.emit("object-event", o);
                            if o.payload.get("domain").and_then(|v| v.as_str()) == Some("theater") {
                                match o.payload.get("event").and_then(|v| v.as_str()) {
                                    Some("persona_analyzer_updated") => {
                                        let _ = app_handle
                                            .emit("theater-persona-analyzer-updated", &o.payload);
                                    }
                                    Some("universal_state_updated") => {
                                        let _ = app_handle
                                            .emit("theater-universal-state-updated", &o.payload);
                                    }
                                    _ => {}
                                }
                            }
                        }
                        AppEvent::Semantic(s) => {
                            let _ = app_handle.emit("semantic-event", s);
                        }
                        AppEvent::Dialogue(_) | AppEvent::Multimodal(_) | AppEvent::Ui(_) => {}
                    }
                }
            });

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            dispatch_app_command,
            get_my_label,
            get_registered_objects,
            get_registered_capabilities,
            get_registered_providers,
            sandbox_protocol::sandbox_proxy_cache_stats,
            sandbox_protocol::sandbox_purge_proxy_cache,
        ])
        .build(app_context())
        .expect("error while building elaina-theater-android tauri application")
        .run(|app_handle, event| {
            let should_flush = matches!(
                event,
                tauri::RunEvent::Exit
                    | tauri::RunEvent::ExitRequested { .. }
                    | tauri::RunEvent::WindowEvent {
                        event: tauri::WindowEvent::Focused(false)
                            | tauri::WindowEvent::CloseRequested { .. }
                            | tauri::WindowEvent::Destroyed,
                        ..
                    }
            );
            if should_flush {
                let runtime_opt = app_handle
                    .try_state::<ManagedMobileState>()
                    .and_then(|s| s.lock().ok().and_then(|g| g.runtime.clone()));
                if let Some(runtime) = runtime_opt {
                    let _ = runtime.flush_theater_catalog();
                }
            }
        });
}
