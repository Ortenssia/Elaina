//! Quick Ask's desktop entry point and acknowledged cross-window chat handoff.
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};

use elaina_core::domain::stardust::workbench::ChatPurpose;
use elaina_core::interface::{
    new_protocol_id, AppCommand, CommandKind, CommandResult, ProtocolError, ProtocolErrorKind,
};
use elaina_core::runtime::AppRuntime;
use tauri::{Emitter, Manager};

use crate::global_shortcuts::{self, ShortcutEvent, ShortcutStatus};
use crate::window_manager::{WindowDescriptor, WindowManager};
use crate::ManagedAppState;

#[derive(Clone, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct ChatHandoff {
    request_id: String,
    purpose: &'static str,
    assistant_id: String,
    topic_id: String,
}

#[derive(Default)]
struct HandoffMailbox {
    latest: Option<ChatHandoff>,
}
impl HandoffMailbox {
    fn enqueue(&mut self, assistant_id: String, topic_id: String) -> ChatHandoff {
        let request = ChatHandoff {
            request_id: new_protocol_id("chat-handoff"),
            purpose: "chat",
            assistant_id,
            topic_id,
        };
        self.latest = Some(request.clone());
        request
    }
    fn pending(&self) -> Option<ChatHandoff> {
        self.latest.clone()
    }
    fn acknowledge(&mut self, request_id: &str) -> bool {
        if self
            .latest
            .as_ref()
            .is_some_and(|request| request.request_id == request_id)
        {
            self.latest = None;
            true
        } else {
            false
        }
    }
}

#[derive(Default)]
struct QuickAskRuntime {
    mailbox: Mutex<HandoffMailbox>,
    pressed: AtomicBool,
}

pub(crate) fn setup(app: &mut tauri::App) {
    app.manage(QuickAskRuntime::default());
}

pub(crate) fn descriptor() -> WindowDescriptor {
    WindowDescriptor {
        id: "quick_ask".into(),
        title: "Elaina · 快速提问".into(),
        url: "index.html?window=quick_ask".into(),
        width: 640.0,
        height: 640.0,
        min_width: Some(480.0),
        min_height: Some(400.0),
        resizable: true,
        transparent: true,
        decorations: false,
        always_on_top: false,
    }
}

fn platform_descriptor() -> WindowDescriptor {
    WindowDescriptor {
        id: "platform".into(),
        title: "Dialogue Platform".into(),
        url: "index.html?window=platform".into(),
        width: 1200.0,
        height: 750.0,
        min_width: None,
        min_height: None,
        resizable: true,
        transparent: true,
        decorations: false,
        always_on_top: true,
    }
}

fn window_manager(app: &tauri::AppHandle) -> Result<Arc<WindowManager>, String> {
    app.state::<ManagedAppState>()
        .lock()
        .map_err(|error| error.to_string())?
        .window_manager
        .clone()
        .ok_or_else(|| "Window manager not initialized".into())
}

/// Read configuration inside the main-thread apply, so a delayed older save
/// cannot roll the native registration back after a newer save has completed.
pub(crate) async fn reconcile(app: &tauri::AppHandle) -> Result<ShortcutStatus, String> {
    global_shortcuts::on_main_thread(app, |app| {
        let runtime = app
            .state::<ManagedAppState>()
            .lock()
            .map_err(|error| error.to_string())?
            .app_context
            .as_ref()
            .map(|context| context.runtime.clone())
            .ok_or_else(|| "App not bootstrapped".to_string())?;
        let requested = runtime
            .current_runtime_config()
            .stardust
            .workbench
            .quick_ask
            .shortcut;
        Ok(global_shortcuts::bind(
            &app,
            "quick_ask",
            &requested,
            Arc::new(|app, event| {
                let state = app.state::<QuickAskRuntime>();
                match event {
                    ShortcutEvent::Released => {
                        state.pressed.store(false, Ordering::SeqCst);
                    }
                    ShortcutEvent::Pressed if !state.pressed.swap(true, Ordering::SeqCst) => {
                        let handle = app.clone();
                        tauri::async_runtime::spawn(async move {
                            let result = global_shortcuts::on_main_thread(&handle, |app| {
                                window_manager(&app)?.open_window(descriptor())
                            })
                            .await
                            .and_then(|result| result);
                            if let Err(error) = result {
                                tracing::warn!("Quick Ask window unavailable: {error}");
                            }
                        });
                    }
                    _ => {}
                }
            }),
        ))
    })
    .await?
}

fn settings_action(command: &AppCommand) -> Option<&str> {
    if command.target == "runtime.elaina" && matches!(command.kind, CommandKind::SettingsWrite) {
        command
            .payload
            .get("action")
            .and_then(serde_json::Value::as_str)
    } else {
        None
    }
}

pub(crate) fn is_config_save(command: &AppCommand) -> bool {
    settings_action(command) == Some("save_stardust_config")
}

pub(crate) fn preflight_save(app: &tauri::AppHandle, command: &AppCommand) -> Result<(), String> {
    if is_config_save(command) {
        // Core validates the complete configuration and its types before save.
        // Missing Quick Ask fields use the same backwards-compatible default.
        let shortcut = command
            .payload
            .pointer("/stardust/workbench/quickAsk/shortcut")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("Ctrl+Shift+Space");
        global_shortcuts::validate_quick_ask(app, shortcut)?;
    }
    Ok(())
}

fn require_caller(actual_label: &str, expected: &str) -> Result<(), String> {
    if actual_label != expected {
        Err(format!("此操作仅允许由 {expected} 窗口发起。"))
    } else {
        Ok(())
    }
}

fn validate_topic(
    requested_topic: &str,
    requested_assistant: &str,
    stored_topic: &str,
    stored_assistant: &str,
    purpose: ChatPurpose,
) -> Result<(), String> {
    if requested_topic.is_empty()
        || requested_assistant.is_empty()
        || requested_topic != stored_topic
        || requested_assistant != stored_assistant
        || purpose != ChatPurpose::Chat
    {
        Err("快速提问只能移交所选助手拥有的已保存聊天话题。".into())
    } else {
        Ok(())
    }
}

fn emit_pending(app: &tauri::AppHandle) -> Result<bool, String> {
    let pending = app
        .state::<QuickAskRuntime>()
        .mailbox
        .lock()
        .map_err(|error| error.to_string())?
        .pending();
    if let Some(request) = pending {
        app.emit_to("platform", "stardust-chat-handoff", request)
            .map_err(|error| error.to_string())?;
        Ok(true)
    } else {
        Ok(false)
    }
}

fn failed(command: &AppCommand, message: impl Into<String>) -> CommandResult {
    CommandResult::failed(
        command,
        ProtocolError::new(
            ProtocolErrorKind::BadRequest,
            "stardust.quick_ask_failed",
            message,
        ),
    )
}

// Main-thread only: replay/ACK and enqueue+emit are serialized together, so a
// readiness replay can never emit an older snapshot after a newer request.
fn mailbox_command(
    app: &tauri::AppHandle,
    caller: &str,
    action: &str,
    payload: &serde_json::Value,
) -> Option<Result<serde_json::Value, String>> {
    if !matches!(
        action,
        "stardust_chat_handoff_ready" | "stardust_chat_handoff_ack"
    ) {
        return None;
    }
    Some((|| {
        require_caller(caller, "platform")?;
        if action == "stardust_chat_handoff_ready" {
            return Ok(serde_json::json!({"pending": emit_pending(app)?}));
        }
        let request_id = payload
            .get("request_id")
            .and_then(serde_json::Value::as_str)
            .filter(|value| !value.is_empty())
            .ok_or("缺少移交请求标识。")?;
        let acknowledged = app
            .state::<QuickAskRuntime>()
            .mailbox
            .lock()
            .map_err(|error| error.to_string())?
            .acknowledge(request_id);
        Ok(serde_json::json!({"acknowledged": acknowledged}))
    })())
}

/// Called only after the normal authorization and audit gate. `caller` comes
/// from Tauri's injected WebviewWindow, never from a frontend source claim.
pub(crate) async fn dispatch_command(
    app: &tauri::AppHandle,
    runtime: &AppRuntime,
    caller: &str,
    command: &AppCommand,
) -> Option<CommandResult> {
    let action = settings_action(command)?;
    if !matches!(
        action,
        "stardust_quick_ask_handoff" | "stardust_chat_handoff_ready" | "stardust_chat_handoff_ack"
    ) {
        return None;
    }
    if matches!(
        action,
        "stardust_chat_handoff_ready" | "stardust_chat_handoff_ack"
    ) {
        let caller = caller.to_owned();
        let action = action.to_owned();
        let payload = command.payload.clone();
        let result = global_shortcuts::on_main_thread(app, move |app| {
            mailbox_command(&app, &caller, &action, &payload).expect("recognized mailbox action")
        })
        .await
        .and_then(|result| result);
        return Some(match result {
            Ok(payload) => CommandResult::finished(command, payload),
            Err(error) => failed(command, error),
        });
    }
    let result = async {
        require_caller(caller, "quick_ask")?;
        let topic_id = command
            .payload
            .get("topic_id")
            .and_then(serde_json::Value::as_str)
            .filter(|id| !id.is_empty())
            .ok_or("缺少聊天话题。")?;
        let assistant_id = command
            .payload
            .get("assistant_id")
            .and_then(serde_json::Value::as_str)
            .filter(|id| !id.is_empty())
            .ok_or("缺少助手标识。")?;
        let topic = runtime
            .stardust
            .workbench_chat()
            .and_then(|service| service.read_topic(topic_id))
            .map_err(|error| error.to_string())?;
        validate_topic(
            topic_id,
            assistant_id,
            &topic.id,
            &topic.assistant_id,
            topic.purpose,
        )?;
        let assistant_id = assistant_id.to_owned();
        let topic_id = topic_id.to_owned();
        global_shortcuts::on_main_thread(app, move |app| {
            let request = app
                .state::<QuickAskRuntime>()
                .mailbox
                .lock()
                .map_err(|error| error.to_string())?
                .enqueue(assistant_id, topic_id);
            window_manager(&app)?.open_window(platform_descriptor())?;
            emit_pending(&app)?;
            Ok::<_, String>(serde_json::json!({"requestId": request.request_id}))
        })
        .await?
    }
    .await;
    Some(match result {
        Ok(payload) => CommandResult::finished(command, payload),
        Err(error) => failed(command, error),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn latest_handoff_survives_ready_replays_and_old_acknowledgements() {
        let mut mailbox = HandoffMailbox::default();
        let first = mailbox.enqueue("assistant-1".into(), "topic-1".into());
        assert_eq!(mailbox.pending().unwrap().request_id, first.request_id);
        assert_eq!(mailbox.pending().unwrap().request_id, first.request_id);
        let latest = mailbox.enqueue("assistant-2".into(), "topic-2".into());
        assert!(!mailbox.acknowledge(&first.request_id));
        assert_eq!(mailbox.pending().unwrap().topic_id, "topic-2");
        assert!(mailbox.acknowledge(&latest.request_id));
        assert!(mailbox.pending().is_none());
        assert!(!mailbox.acknowledge(&latest.request_id));
    }

    #[test]
    fn transport_caller_and_persisted_topic_identity_are_required() {
        assert!(require_caller("quick_ask", "platform").is_err());
        assert!(require_caller("platform", "quick_ask").is_err());
        assert!(require_caller("settings", "quick_ask").is_err());
        assert!(require_caller("platform", "platform").is_ok());
        assert!(validate_topic(
            "topic",
            "assistant",
            "topic",
            "assistant",
            ChatPurpose::Chat
        )
        .is_ok());
        assert!(validate_topic(
            "topic",
            "assistant",
            "different",
            "assistant",
            ChatPurpose::Chat
        )
        .is_err());
        assert!(validate_topic("topic", "assistant", "topic", "other", ChatPurpose::Chat).is_err());
        assert!(validate_topic(
            "topic",
            "assistant",
            "topic",
            "assistant",
            ChatPurpose::Translation
        )
        .is_err());
        assert!(validate_topic("", "assistant", "", "assistant", ChatPurpose::Chat).is_err());
    }
}

#[cfg(all(debug_assertions, target_os = "windows"))]
mod smoke;
#[cfg(all(debug_assertions, target_os = "windows"))]
pub(crate) use smoke::run as smoke;
