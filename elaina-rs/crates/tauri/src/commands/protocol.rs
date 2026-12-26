use std::sync::Arc;
use tauri::{Manager, State};

use crate::sync_server::LanSyncServerManager;
use crate::ManagedAppState;
use elaina_core::interface::{
    AppCommand, CommandKind, CommandResult, ProtocolError,
};

#[tauri::command]
pub async fn dispatch_app_command(
    app: tauri::AppHandle,
    _window: tauri::WebviewWindow,
    state: State<'_, ManagedAppState>,
    command: AppCommand,
) -> Result<CommandResult, String> {
    // Launch mode is a read-only shell property and does not depend on runtime
    // authorization or bootstrap. All other window commands retain the gate.
    if command.target == "window.main" && matches!(&command.kind, CommandKind::WindowLaunchModeRead)
    {
        if let Some(result) =
            crate::commands::window::dispatch_window_command(&app, command.clone()).await
        {
            return Ok(result);
        }
    }
    let discovery = matches!(&command.kind, CommandKind::SettingsRead)
        && command
            .payload
            .get("scope")
            .and_then(serde_json::Value::as_str)
            == Some("status");
    let mut retries = 0;
    let (runtime, session_id) = loop {
        let ctx_opt = {
            let state_guard = state.lock().map_err(|e| format!("Lock poisoned: {e}"))?;
            if let Some(error) = &state_guard.bootstrap_error {
                return Err(format!("Backend bootstrap failed: {error}"));
            }
            state_guard.app_context.clone()
        };
        if let Some(ctx) = ctx_opt {
            let session_id = ctx
                .config
                .read()
                .map_err(|_| "Config poisoned")?
                .companion
                .session_id
                .clone();
            break (ctx.runtime.clone(), session_id);
        }
        if discovery || retries > 150 {
            return Err("App not bootstrapped".to_string());
        }
        retries += 1;
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    };

    let command = enrich_transport_command(command, &session_id);

    // Registration belongs to the native shell.
    if command.target == "runtime.elaina"
        && matches!(&command.kind, CommandKind::SettingsRead)
        && command
            .payload
            .get("scope")
            .and_then(serde_json::Value::as_str)
            == Some("global_shortcuts")
    {
        return Ok(CommandResult::finished(
            &command,
            serde_json::json!({"shortcuts": crate::global_shortcuts::snapshot(&app)}),
        ));
    }

    if command.target.starts_with("window.") {
        if let Some(result) =
            crate::commands::window::dispatch_window_command(&app, command.clone()).await
        {
            return Ok(result);
        }
    }

    let is_settings_write = matches!(&command.kind, CommandKind::SettingsWrite);
    let is_theater_sync_status = matches!(&command.kind, CommandKind::SettingsRead)
        && command
            .payload
            .get("scope")
            .and_then(serde_json::Value::as_str)
            == Some("theater_sync_status");
    let is_theater_sync_config = matches!(&command.kind, CommandKind::SettingsWrite)
        && command
            .payload
            .get("action")
            .and_then(serde_json::Value::as_str)
            == Some("theater_sync_config");

    let restore_main_window = prepare_transport_side_effects(&app, &command).await;
    let error_cmd_meta = (
        command.id.clone(),
        command.source.clone(),
        command.target.clone(),
        command.kind.clone(),
        command.correlation_id.clone(),
    );
    let mut result: Result<CommandResult, String> = match runtime.dispatch(command).await {
        Ok(result) => Ok(result),
        Err(error) => {
            let (id, source, target, kind, correlation_id) = error_cmd_meta;
            let mut stub = AppCommand::new(id, source, target, kind);
            stub.correlation_id = correlation_id;
            Ok(CommandResult::failed(&stub, ProtocolError::from(&error)))
        }
    };

    if is_settings_write && result.as_ref().is_ok_and(|r| r.ok) {
        let modal_open = state
            .lock()
            .ok()
            .and_then(|s| s.window_manager.as_ref().map(|wm| wm.is_in_place_modal_open()))
            .unwrap_or(false);
        if !modal_open {
            if let Some(main) = app.get_webview_window("main") {
                let desired = runtime.current_runtime_config().companion.always_on_top;
                let tao_topmost = main.is_always_on_top().unwrap_or(false);
                let win32_topmost = crate::window_manager::is_win32_topmost(&main);
                let bridge_allowed = app
                    .state::<crate::native_stage::NativeStageBridge>()
                    .is_host_topmost_allowed();
                if crate::window_manager::needs_topmost_enforcement(
                    desired,
                    tao_topmost,
                    win32_topmost,
                ) || bridge_allowed != desired
                {
                    let app_for_topmost = app.clone();
                    let _ = app.run_on_main_thread(move || {
                        if let Some(main_win) = app_for_topmost.get_webview_window("main") {
                            let still_modal_open = app_for_topmost
                                .state::<ManagedAppState>()
                                .lock()
                                .ok()
                                .and_then(|s| {
                                    s.window_manager
                                        .as_ref()
                                        .map(|wm| wm.is_in_place_modal_open())
                                })
                                .unwrap_or(false);
                            if !still_modal_open {
                                crate::window_manager::apply_main_topmost_policy(
                                    &app_for_topmost,
                                    &main_win,
                                    desired,
                                );
                            }
                        }
                    });
                }
            }
        }
    }

    if (is_theater_sync_status || is_theater_sync_config)
        && result.as_ref().is_ok_and(|r| r.ok)
    {
        if let Some(sync_mgr) = app.try_state::<Arc<LanSyncServerManager>>() {
            let sync_cfg = runtime.theater().load_sync_config().unwrap_or_default();
            let lan_res = if is_theater_sync_config || (sync_cfg.lan_enabled && !sync_mgr.is_running()) {
                sync_mgr.reconcile_with_config(&runtime, &sync_cfg).await
            } else {
                Ok(sync_mgr.status(sync_cfg.lan_port, &sync_cfg.lan_token))
            };
            if let Ok(ref mut cmd_res) = result {
                if let Some(obj) = cmd_res.payload.as_object_mut() {
                    match lan_res {
                        Ok(lan_status) => {
                            if let Ok(val) = serde_json::to_value(lan_status) {
                                obj.insert("lanServer".to_string(), val);
                            }
                        }
                        Err(err) => {
                            let stopped = crate::sync_server::LanSyncServerStatus::stopped(
                                sync_cfg.lan_port,
                                &sync_cfg.lan_token,
                            );
                            if let Ok(val) = serde_json::to_value(stopped) {
                                obj.insert("lanServer".to_string(), val);
                            }
                            obj.insert(
                                "lanServerError".to_string(),
                                serde_json::Value::String(err),
                            );
                        }
                    }
                }
            }
        }
    }

    if restore_main_window {
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.show();
        }
    }

    result
}

#[tauri::command]
pub async fn prewarm_tts(state: State<'_, ManagedAppState>) -> Result<(), String> {
    let tts_service = {
        let state_guard = state.lock().map_err(|e| format!("Lock poisoned: {e}"))?;
        state_guard
            .app_context
            .as_ref()
            .map(|ctx| ctx.tts_service.clone())
    };
    if let Some(tts) = tts_service {
        tts.prewarm_native_tts_async();
    }
    Ok(())
}

fn enrich_transport_command(mut command: AppCommand, session_id: &str) -> AppCommand {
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

    if command.target == "engine.dialogue"
        && matches!(&command.kind, CommandKind::DialogueSendText)
        && command.payload.get("session_id").is_none()
    {
        if let Some(payload) = command.payload.as_object_mut() {
            payload.insert(
                "session_id".to_string(),
                serde_json::Value::String(session_id.to_string()),
            );
        }
    }
    command
}

async fn prepare_transport_side_effects(app: &tauri::AppHandle, command: &AppCommand) -> bool {
    if !matches!(&command.kind, CommandKind::DesktopCapture) {
        return false;
    }

    let include_mascot = command
        .payload
        .get("include_mascot")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(true);
    if include_mascot {
        return false;
    }

    let Some(window) = app.get_webview_window("main") else {
        return false;
    };
    let was_visible = window.is_visible().unwrap_or(false);
    let _ = window.hide();
    tokio::time::sleep(std::time::Duration::from_millis(140)).await;
    was_visible
}
