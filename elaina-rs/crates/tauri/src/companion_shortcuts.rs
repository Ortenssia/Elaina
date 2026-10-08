//! Native registration queues distinct presses; the UI acknowledges the applied request.
use std::collections::VecDeque;
use std::sync::{
    atomic::{AtomicBool, AtomicU64, Ordering},
    Arc, Mutex,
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
    state: String,
    message: String,
}
struct ShortcutRuntime {
    mailbox: SummonMailbox,
}

fn status(app: &tauri::AppHandle) -> ShortcutStatus {
    let registered = crate::global_shortcuts::snapshot(app)
        .into_iter()
        .find(|status| status.id == "companion");
    match registered {
        // A rejected replacement may leave an active native binding. The
        // Companion uses this flag to suppress its duplicate DOM key handler.
        Some(status) if status.active.is_some() => ShortcutStatus {
            state: "supported".into(),
            message: String::new(),
        },
        Some(status) => ShortcutStatus {
            state: status.state,
            message: format!(
                "Ctrl＋Space 全局呼唤未能启用，可在伊蕾娜窗口内使用，或从托盘打开。{}",
                status.message
            ),
        },
        None => ShortcutStatus {
            state: "unknown".into(),
            message: "全局呼唤尚未注册，可在窗口内按 Ctrl＋Space。".into(),
        },
    }
}

fn emit_status(app: &tauri::AppHandle) {
    let _ = app.emit_to("main", "companion-shortcut-status", status(app));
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
    });
    let handle = app.handle().clone();
    app.listen("companion-shortcuts-ready", move |_| {
        emit_status(&handle);
        emit_pending(&handle);
    });
    let handle = app.handle().clone();
    app.listen("global-shortcuts-changed", move |_| emit_status(&handle));
    let handle = app.handle().clone();
    app.listen("companion-summon-handled", move |event| {
        if let Ok(ack) = serde_json::from_str::<SummonAcknowledgement>(event.payload()) {
            handle
                .state::<ShortcutRuntime>()
                .mailbox
                .acknowledge(ack.id);
        }
    });

    crate::global_shortcuts::bind(
        app.handle(),
        "companion",
        "Ctrl+Space",
        Arc::new(move |app, event| {
            use crate::global_shortcuts::ShortcutEvent;
            let state = app.state::<ShortcutRuntime>();
            match event {
                ShortcutEvent::Pressed if state.mailbox.press(needs_window_restore(app)) => {
                    show(app);
                    emit_pending(app);
                }
                ShortcutEvent::Released => state.mailbox.release(),
                _ => {}
            }
        }),
    );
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
