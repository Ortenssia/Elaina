//! Native registration survives main WebView recreation; the UI acknowledges focus.
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Mutex,
};
use tauri::{Emitter, Listener, Manager};

#[derive(Default)]
struct SummonMailbox {
    pending: AtomicBool,
    pressed: AtomicBool,
}
impl SummonMailbox {
    fn press(&self) -> bool {
        if self.pressed.swap(true, Ordering::SeqCst) {
            return false;
        }
        self.pending.store(true, Ordering::SeqCst);
        true
    }
    fn release(&self) {
        self.pressed.store(false, Ordering::SeqCst);
    }
    fn acknowledge(&self) {
        self.pending.store(false, Ordering::SeqCst);
    }
}

#[derive(Clone, serde::Serialize)]
struct ShortcutStatus {
    state: &'static str,
    message: &'static str,
}
struct ShortcutRuntime {
    mailbox: SummonMailbox,
    status: Mutex<ShortcutStatus>,
}

fn emit_pending(app: &tauri::AppHandle) {
    if app
        .state::<ShortcutRuntime>()
        .mailbox
        .pending
        .load(Ordering::SeqCst)
    {
        let _ = app.emit_to("main", "companion-summon", ());
    }
}

pub(crate) fn setup(app: &mut tauri::App, show: fn(&tauri::AppHandle)) {
    app.manage(ShortcutRuntime {
        mailbox: SummonMailbox::default(),
        status: Mutex::new(ShortcutStatus {
            state: "unsupported",
            message: "此平台暂不支持全局呼唤，可在窗口内按 Ctrl＋Space。",
        }),
    });
    let handle = app.handle().clone();
    app.listen("companion-shortcuts-ready", move |_| {
        let status = handle
            .state::<ShortcutRuntime>()
            .status
            .lock()
            .unwrap()
            .clone();
        let _ = handle.emit_to("main", "companion-shortcut-status", status);
        emit_pending(&handle);
    });
    let handle = app.handle().clone();
    app.listen("companion-summon-handled", move |_| {
        handle.state::<ShortcutRuntime>().mailbox.acknowledge();
    });

    #[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
    {
        use tauri_plugin_global_shortcut::{
            Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState,
        };
        let shortcut = Shortcut::new(Some(Modifiers::CONTROL), Code::Space);
        let installed = app.handle().plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(move |app, key, event| {
                    if key != &shortcut {
                        return;
                    }
                    let state = app.state::<ShortcutRuntime>();
                    match event.state() {
                        ShortcutState::Pressed if state.mailbox.press() => {
                            show(app);
                            emit_pending(app);
                        }
                        ShortcutState::Released => state.mailbox.release(),
                        _ => {}
                    }
                })
                .build(),
        );
        let result = installed.map_err(|error| error.to_string()).and_then(|_| {
            app.global_shortcut()
                .register(shortcut)
                .map_err(|error| error.to_string())
        });
        let status = match result {
            Ok(()) => {
                tracing::info!("Companion global shortcut registered: Ctrl+Space");
                ShortcutStatus {
                    state: "supported",
                    message: "",
                }
            }
            Err(error) => {
                tracing::warn!("Ctrl+Space global shortcut unavailable: {error}");
                ShortcutStatus {
                    state: "degraded",
                    message: "Ctrl＋Space 全局呼唤未能启用，可在伊蕾娜窗口内使用，或从托盘打开。",
                }
            }
        };
        *app.state::<ShortcutRuntime>().status.lock().unwrap() = status;
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
    let _ = show;
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn summon_waits_for_ui_ack_and_ignores_key_repeat() {
        let mailbox = SummonMailbox::default();
        assert!(mailbox.press());
        assert!(!mailbox.press());
        mailbox.release();
        assert!(mailbox.pending.load(Ordering::SeqCst));
        mailbox.acknowledge();
        assert!(!mailbox.pending.load(Ordering::SeqCst));
        assert!(mailbox.press());
    }
}

#[cfg(all(debug_assertions, target_os = "windows"))]
pub(crate) fn smoke() -> i32 {
    use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut};
    let mut context = tauri::generate_context!();
    context.config_mut().app.windows.clear();
    let result = tauri::Builder::default().setup(|app| {
        setup(app, |_| {});
        let key = Shortcut::new(Some(Modifiers::CONTROL), Code::Space);
        let available = app.state::<ShortcutRuntime>().status.lock().unwrap().state == "supported";
        let registered = available && app.global_shortcut().is_registered(key);
        let cleanup = available && app.global_shortcut().unregister(key).is_ok();
        let removed = available && !app.global_shortcut().is_registered(key);
        let ok = registered && cleanup && removed;
        println!("{}", serde_json::json!({"ok":ok,"native_registration":registered,"unregistered":removed,"no_windows":app.webview_windows().is_empty()}));
        let handle = app.handle().clone();
        tauri::async_runtime::spawn(async move { handle.exit(if ok {0} else {1}); });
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
