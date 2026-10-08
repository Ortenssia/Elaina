//! One native plugin and named registry shared by desktop shortcut consumers.
mod registry;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use tauri::{Emitter, Manager};

pub(crate) use registry::ShortcutStatus;
use registry::{Availability, Backend, Binding, Registry};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ShortcutEvent {
    Pressed,
    Released,
}

pub(crate) type Handler = Arc<dyn Fn(&tauri::AppHandle, ShortcutEvent) + Send + Sync>;
type Delivery = (Handler, ShortcutEvent);

struct NativeBackend {
    app: tauri::AppHandle,
}

impl Backend for NativeBackend {
    fn parse(&self, text: &str) -> Result<Binding, String> {
        #[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
        {
            let shortcut: tauri_plugin_global_shortcut::Shortcut = text
                .parse::<tauri_plugin_global_shortcut::Shortcut>()
                .map_err(|error| format!("快捷键格式无效：{error}"))?;
            Ok(Binding {
                id: shortcut.id(),
                display: shortcut.to_string(),
            })
        }
        #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
        {
            // Keep a stable identity on platforms without a native parser;
            // Availability::Unsupported prevents any registration attempt.
            let id = text.bytes().fold(2166136261u32, |hash, byte| {
                (hash ^ u32::from(byte)).wrapping_mul(16777619)
            });
            Ok(Binding {
                id,
                display: text.into(),
            })
        }
    }

    fn register(&mut self, binding: &Binding) -> Result<(), String> {
        #[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
        {
            use tauri_plugin_global_shortcut::GlobalShortcutExt;
            let shortcut: tauri_plugin_global_shortcut::Shortcut = binding
                .display
                .parse::<tauri_plugin_global_shortcut::Shortcut>()
                .map_err(|error| format!("{error}"))?;
            self.app
                .global_shortcut()
                .register(shortcut)
                .map_err(|error| error.to_string())
        }
        #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
        {
            let _ = (&self.app, binding);
            Err("此平台暂不支持全局快捷键。".into())
        }
    }

    fn unregister(&mut self, binding: &Binding) -> Result<(), String> {
        #[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
        {
            use tauri_plugin_global_shortcut::GlobalShortcutExt;
            let shortcut: tauri_plugin_global_shortcut::Shortcut = binding
                .display
                .parse::<tauri_plugin_global_shortcut::Shortcut>()
                .map_err(|error| format!("{error}"))?;
            self.app
                .global_shortcut()
                .unregister(shortcut)
                .map_err(|error| error.to_string())
        }
        #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
        {
            let _ = binding;
            Err("此平台暂不支持全局快捷键。".into())
        }
    }
}

struct ShortcutRuntime {
    registry: Mutex<Registry<NativeBackend, Handler>>,
    routes: Arc<Mutex<HashMap<u32, Handler>>>,
    delivery: tokio::sync::mpsc::UnboundedSender<Delivery>,
}

// Called while holding the routes lock, as is the native event enqueue. This
// preserves Pressed/Released ordering, including the release synthesized when
// a held binding is successfully removed or replaced.
fn replace_routes(
    routes: &mut HashMap<u32, Handler>,
    next: HashMap<u32, Handler>,
    delivery: &tokio::sync::mpsc::UnboundedSender<Delivery>,
) {
    for (id, handler) in routes.iter() {
        if next
            .get(id)
            .is_none_or(|replacement| !Arc::ptr_eq(handler, replacement))
        {
            let _ = delivery.send((handler.clone(), ShortcutEvent::Released));
        }
    }
    *routes = next;
}

pub(crate) fn setup(app: &mut tauri::App) {
    if app.try_state::<ShortcutRuntime>().is_some() {
        return;
    }
    let routes: Arc<Mutex<HashMap<u32, Handler>>> = Arc::new(Mutex::new(HashMap::new()));
    let (delivery, mut receiver) = tokio::sync::mpsc::unbounded_channel::<Delivery>();
    let handle = app.handle().clone();
    // Plugin handlers hold the plugin's own native map lock. Only enqueue from
    // there: application callbacks run serially after that handler returns and
    // may safely register/unregister through this helper.
    tauri::async_runtime::spawn(async move {
        while let Some((handler, event)) = receiver.recv().await {
            handler(&handle, event);
        }
    });

    #[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
    let availability = {
        let event_routes = routes.clone();
        let event_delivery = delivery.clone();
        match app.handle().plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(move |_, key, event| {
                    use tauri_plugin_global_shortcut::ShortcutState;
                    let routes = event_routes.lock().unwrap();
                    if let Some(handler) = routes.get(&key.id()) {
                        let event = match event.state() {
                            ShortcutState::Pressed => ShortcutEvent::Pressed,
                            ShortcutState::Released => ShortcutEvent::Released,
                        };
                        let _ = event_delivery.send((handler.clone(), event));
                    }
                })
                .build(),
        ) {
            Ok(()) => Availability::Ready,
            Err(error) => {
                tracing::warn!("Global shortcut plugin unavailable: {error}");
                Availability::Failed(error.to_string())
            }
        }
    };
    #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
    let availability = Availability::Unsupported;
    app.manage(ShortcutRuntime {
        registry: Mutex::new(Registry::new(
            NativeBackend {
                app: app.handle().clone(),
            },
            availability,
        )),
        routes,
        delivery,
    });
}

/// Setup/smoke entry point; the caller must already be on the desktop thread.
/// Runtime settings and worker tasks must use `bind_async`.
pub(crate) fn bind(
    app: &tauri::AppHandle,
    id: &str,
    requested: &str,
    handler: Handler,
) -> ShortcutStatus {
    // Protect the Companion reservation on startup as well as during settings
    // preflight, including a manually edited config and a failed Companion
    // registration whose external blocker has since disappeared.
    let companion_reserved = id == "quick_ask" && is_companion_chord(app, requested);
    let runtime = app.state::<ShortcutRuntime>();
    let mut registry = runtime.registry.lock().unwrap();
    let status = if companion_reserved {
        registry.reject(
            id,
            requested,
            "conflict",
            "Ctrl＋Space 已保留给 Companion 呼唤，请为快速提问选择其他快捷键。".into(),
        )
    } else {
        registry.bind(id, requested, handler)
    };
    replace_routes(
        &mut runtime.routes.lock().unwrap(),
        registry.routes(),
        &runtime.delivery,
    );
    let snapshot = registry.snapshot();
    drop(registry);
    let _ = app.emit("global-shortcuts-changed", snapshot);
    status
}

/// Main-thread counterpart of `remove_async` for setup and smoke harnesses.
pub(crate) fn remove(app: &tauri::AppHandle, id: &str) -> Result<(), String> {
    let runtime = app.state::<ShortcutRuntime>();
    let mut registry = runtime.registry.lock().unwrap();
    let result = registry.remove(id);
    replace_routes(
        &mut runtime.routes.lock().unwrap(),
        registry.routes(),
        &runtime.delivery,
    );
    let snapshot = registry.snapshot();
    drop(registry);
    let _ = app.emit("global-shortcuts-changed", snapshot);
    result
}

// Dispatch the whole transaction, rather than holding the registry on a worker
// while a native operation waits for the desktop thread. The latter could
// deadlock with a main-thread status read or another shortcut update.
pub(crate) async fn on_main_thread<T: Send + 'static>(
    app: &tauri::AppHandle,
    action: impl FnOnce(tauri::AppHandle) -> T + Send + 'static,
) -> Result<T, String> {
    let (sender, receiver) = tokio::sync::oneshot::channel();
    let handle = app.clone();
    app.run_on_main_thread(move || {
        let _ = sender.send(action(handle));
    })
    .map_err(|error| error.to_string())?;
    receiver.await.map_err(|error| error.to_string())
}

pub(crate) async fn bind_async(
    app: &tauri::AppHandle,
    id: &str,
    requested: &str,
    handler: Handler,
) -> Result<ShortcutStatus, String> {
    let id = id.to_owned();
    let requested = requested.to_owned();
    on_main_thread(app, move |app| bind(&app, &id, &requested, handler)).await
}

pub(crate) async fn remove_async(app: &tauri::AppHandle, id: &str) -> Result<(), String> {
    let id = id.to_owned();
    on_main_thread(app, move |app| remove(&app, &id)).await?
}

pub(crate) fn snapshot(app: &tauri::AppHandle) -> Vec<ShortcutStatus> {
    app.try_state::<ShortcutRuntime>()
        .map(|runtime| runtime.registry.lock().unwrap().snapshot())
        .unwrap_or_default()
}

/// Validate a desired setting before persistence, without changing OS ownership.
/// Companion keeps its reserved chord even if its native registration failed.
pub(crate) fn validate_quick_ask(app: &tauri::AppHandle, requested: &str) -> Result<(), String> {
    let runtime = app.state::<ShortcutRuntime>();
    runtime
        .registry
        .lock()
        .unwrap()
        .validate("quick_ask", requested)
        .map_err(|(_, error)| error)?;
    if is_companion_chord(app, requested) {
        return Err("Ctrl＋Space 已保留给 Companion 呼唤，请为快速提问选择其他快捷键。".into());
    }
    Ok(())
}

fn is_companion_chord(app: &tauri::AppHandle, requested: &str) -> bool {
    let backend = NativeBackend { app: app.clone() };
    backend.parse(requested.trim()).is_ok_and(|binding| {
        backend
            .parse("Ctrl+Space")
            .is_ok_and(|companion| binding.id == companion.id)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn route_changes_release_previous_handler_after_queued_press() {
        let old: Handler = Arc::new(|_, _| {});
        let other: Handler = Arc::new(|_, _| {});
        let replacement: Handler = Arc::new(|_, _| {});
        let (sender, mut receiver) = tokio::sync::mpsc::unbounded_channel();
        let mut routes = HashMap::from([(1, old.clone()), (2, other.clone())]);
        sender.send((old.clone(), ShortcutEvent::Pressed)).unwrap();
        replace_routes(
            &mut routes,
            HashMap::from([(3, replacement.clone()), (2, other.clone())]),
            &sender,
        );
        let (handler, event) = receiver.try_recv().unwrap();
        assert!(Arc::ptr_eq(&handler, &old));
        assert_eq!(event, ShortcutEvent::Pressed);
        let (handler, event) = receiver.try_recv().unwrap();
        assert!(Arc::ptr_eq(&handler, &old));
        assert_eq!(event, ShortcutEvent::Released);
        assert!(receiver.try_recv().is_err());
        // Failed transactions return identical routes, without releasing a
        // still-active consumer's held-key latch.
        replace_routes(
            &mut routes,
            HashMap::from([(3, replacement.clone()), (2, other)]),
            &sender,
        );
        assert!(receiver.try_recv().is_err());
        replace_routes(&mut routes, HashMap::new(), &sender);
        assert_eq!(receiver.try_recv().unwrap().1, ShortcutEvent::Released);
        assert_eq!(receiver.try_recv().unwrap().1, ShortcutEvent::Released);
    }
}

#[cfg(all(debug_assertions, target_os = "windows"))]
pub(crate) fn smoke() -> i32 {
    use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut};
    let mut context = crate::app_context();
    context.config_mut().app.windows.clear();
    let result = tauri::Builder::default().setup(|app| {
        setup(app);
        setup(app); // An idempotent setup must never install a second plugin.
        let handle = app.handle();
        let handler: Handler = Arc::new(|_, _| {});
        let first = bind(handle, "companion", "Ctrl+Space", handler.clone());
        let second = bind(handle, "smoke.fixture", "Ctrl+Shift+Space", handler.clone());
        let first_key: Shortcut = "Ctrl+Space".parse().unwrap();
        let second_key: Shortcut = "Ctrl+Shift+Space".parse().unwrap();
        let native_registration = first.registration == "registered" && second.registration == "registered"
            && handle.global_shortcut().is_registered(first_key) && handle.global_shortcut().is_registered(second_key);
        let invalid = bind(handle, "smoke.fixture", "invalid+shortcut+text", handler.clone());
        let duplicate = bind(handle, "smoke.fixture", "Ctrl+Space", handler.clone());
        let preserved = invalid.registration == "invalid" && duplicate.registration == "conflict"
            && invalid.active == second.active && duplicate.active == second.active;
        // Reserve an OS chord outside the registry to exercise a real native
        // registration failure without any foreground key simulation.
        let occupied: Shortcut = "Ctrl+Alt+Shift+F12".parse().unwrap();
        let reserved = handle.global_shortcut().register(occupied).is_ok();
        let failed = bind(handle, "smoke.fixture", "Ctrl+Alt+Shift+F12", handler);
        let replacement_failure = reserved && failed.registration == "failed" && failed.active == second.active
            && handle.global_shortcut().is_registered(second_key);
        let external_cleanup = reserved && handle.global_shortcut().unregister(occupied).is_ok();
        let fixture_cleanup = remove(handle, "smoke.fixture").is_ok();
        let companion_cleanup = remove(handle, "companion").is_ok();
        let cleanup = fixture_cleanup && companion_cleanup;
        let removed = !handle.global_shortcut().is_registered(first_key) && !handle.global_shortcut().is_registered(second_key)
            && snapshot(handle).is_empty();
        let no_windows = app.webview_windows().is_empty();
        let ok = native_registration && preserved && replacement_failure && external_cleanup && cleanup && removed && no_windows;
        let handle = handle.clone();
        // This worker starts before the event loop enters run_return, and its
        // awaited main-thread work can complete only after setup returns.
        tauri::async_runtime::spawn(async move {
            let async_key: Shortcut = "Ctrl+Alt+Shift+F11".parse().unwrap();
            let async_status = bind_async(&handle, "smoke.async.fixture", "Ctrl+Alt+Shift+F11", Arc::new(|_, _| {})).await;
            let async_registration = async_status.as_ref().is_ok_and(|status| status.registration == "registered")
                && handle.global_shortcut().is_registered(async_key)
                && snapshot(&handle).iter().any(|status| status.id == "smoke.async.fixture" && status.active.is_some());
            let async_cleanup = remove_async(&handle, "smoke.async.fixture").await.is_ok()
                && !handle.global_shortcut().is_registered(async_key) && snapshot(&handle).is_empty();
            let no_windows = no_windows && handle.webview_windows().is_empty();
            let ok = ok && async_registration && async_cleanup && no_windows;
            println!("{}", serde_json::json!({"ok":ok,"native_registration":native_registration,"named_registrations":3,"invalid_and_duplicate_preserved":preserved,"native_failure_preserved":replacement_failure,"unregistered":removed && async_cleanup,"external_cleanup":external_cleanup,"async_main_thread_registration":async_registration,"async_main_thread_cleanup":async_cleanup,"no_windows":no_windows}));
            handle.exit(if ok { 0 } else { 1 });
        });
        Ok(())
    }).build(context);
    match result {
        Ok(app) => app.run_return(|_, _| {}),
        Err(error) => {
            eprintln!("{error}");
            1
        }
    }
}
