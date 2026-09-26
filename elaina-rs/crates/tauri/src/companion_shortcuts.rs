//! Native registration queues distinct presses; the UI acknowledges the applied request.
use std::collections::VecDeque;
use std::sync::{
    atomic::{AtomicBool, AtomicU64, Ordering},
    Mutex,
};
use tauri::{Emitter, Listener, Manager};

#[derive(Clone, serde::Serialize)]
struct SummonRequest {
    id: u64,
    force_open: bool,
}
#[derive(serde::Deserialize)]
struct SummonAcknowledgement {
    id: u64,
}
#[derive(Default)]
struct SummonMailbox {
    pending: Mutex<VecDeque<SummonRequest>>,
    sequence: AtomicU64,
    pressed: AtomicBool,
}
impl SummonMailbox {
    fn press(&self, force_open: bool) -> bool {
        if self.pressed.swap(true, Ordering::SeqCst) {
            return false;
        }
        let id = self.sequence.fetch_add(1, Ordering::SeqCst) + 1;
        let mut pending = self.pending.lock().unwrap();
        // A second press while restoration is still pending cancels the first.
        let force_open = force_open && pending.is_empty();
        pending.push_back(SummonRequest { id, force_open });
        true
    }
    fn release(&self) {
        self.pressed.store(false, Ordering::SeqCst);
    }
    fn acknowledge(&self, id: u64) {
        self.pending
            .lock()
            .unwrap()
            .retain(|request| request.id > id);
    }
    fn pending(&self) -> Vec<SummonRequest> {
        self.pending.lock().unwrap().iter().cloned().collect()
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
    for request in app.state::<ShortcutRuntime>().mailbox.pending() {
        let _ = app.emit_to("main", "companion-summon", request);
    }
}

fn needs_window_restore(app: &tauri::AppHandle) -> bool {
    app.get_webview_window("main").is_none_or(|window| {
        !window.is_visible().unwrap_or(false)
            || window.is_minimized().unwrap_or(false)
            || !window.is_focused().unwrap_or(false)
    })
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
    app.listen("companion-summon-handled", move |event| {
        if let Ok(ack) = serde_json::from_str::<SummonAcknowledgement>(event.payload()) {
            handle
                .state::<ShortcutRuntime>()
                .mailbox
                .acknowledge(ack.id);
        }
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
                        ShortcutState::Pressed
                            if state.mailbox.press(needs_window_restore(app)) =>
                        {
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
        assert!(mailbox.press(true));
        assert!(!mailbox.press(false));
        mailbox.release();
        assert_eq!(mailbox.pending().len(), 1);
        assert!(mailbox.pending()[0].force_open);
        mailbox.acknowledge(1);
        assert!(mailbox.pending().is_empty());
        assert!(mailbox.press(false));
        assert_eq!(mailbox.pending()[0].id, 2);
    }

    #[test]
    fn distinct_presses_survive_loading_and_stale_acknowledgements() {
        let mailbox = SummonMailbox::default();
        assert!(mailbox.press(true));
        mailbox.release();
        assert!(mailbox.press(true));
        let pending = mailbox.pending();
        assert_eq!(
            pending.iter().map(|request| request.id).collect::<Vec<_>>(),
            vec![1, 2]
        );
        assert!(!pending[1].force_open);
        mailbox.acknowledge(1);
        mailbox.acknowledge(1);
        assert_eq!(mailbox.pending()[0].id, 2);
        mailbox.acknowledge(2);
        assert!(mailbox.pending().is_empty());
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
