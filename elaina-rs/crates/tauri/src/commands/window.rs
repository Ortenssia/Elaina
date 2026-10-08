use crate::{window_manager::WindowDescriptor, ManagedAppState};
use elaina_core::interface::{
    new_protocol_id, AppCommand, CommandKind, CommandResult, EventKind, ObjectEvent,
    OperationStatus, ProtocolError, ProtocolErrorKind, RenderState,
};
use tauri::Manager;

pub async fn dispatch_window_command(
    app: &tauri::AppHandle,
    command: AppCommand,
) -> Option<CommandResult> {
    if command.target != "window.main" {
        return None;
    }

    Some(match &command.kind {
        CommandKind::WindowQuit => {
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
                app.exit(0);
            });
            CommandResult::finished(&command, serde_json::Value::Null)
        }
        CommandKind::WindowLaunchModeRead => {
            let mode = if std::env::args().any(|arg| arg == "--dev-mode") {
                "dev"
            } else {
                "prod"
            };
            CommandResult::finished(&command, serde_json::json!(mode))
        }
        CommandKind::WindowOpen => {
            let descriptor = match parse_window_descriptor(&command) {
                Ok(descriptor) => descriptor,
                Err(error) => return Some(CommandResult::failed(&command, error)),
            };
            let window_id = descriptor.id.clone();
            let wm = {
                match app.state::<ManagedAppState>().lock() {
                    Ok(state) => state.window_manager.clone(),
                    Err(error) => {
                        return Some(CommandResult::failed(
                            &command,
                            ProtocolError::new(
                                ProtocolErrorKind::Internal,
                                "window.lock_poisoned",
                                format!("Lock poisoned: {error}"),
                            ),
                        ));
                    }
                }
            };
            let Some(wm) = wm else {
                return Some(CommandResult::failed(
                    &command,
                    ProtocolError::new(
                        ProtocolErrorKind::Internal,
                        "window.manager_missing",
                        "Window manager not initialized".to_string(),
                    ),
                ));
            };
            // Browser replacement waits for native destruction of its prior
            // same-label window; keep that existing wait off the desktop loop.
            let opened = if descriptor.id == "browser.elaina" {
                wm.open_window(descriptor)
            } else {
                crate::global_shortcuts::on_main_thread(app, move |_| wm.open_window(descriptor))
                    .await
                    .and_then(|result| result)
            };
            match opened {
                Ok(()) => CommandResult::finished(
                    &command,
                    serde_json::json!({ "id": window_id, "opened": true }),
                ),
                Err(message) => CommandResult::failed(
                    &command,
                    ProtocolError::new(ProtocolErrorKind::Internal, "window.open_failed", message),
                ),
            }
        }
        CommandKind::WindowClose => {
            let id = command
                .payload
                .get("id")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("")
                .to_string();
            if id.is_empty() {
                return Some(CommandResult::failed(
                    &command,
                    ProtocolError::new(
                        ProtocolErrorKind::BadRequest,
                        "window.missing_id",
                        "Missing id in payload".to_string(),
                    ),
                ));
            }
            let wm = {
                match app.state::<ManagedAppState>().lock() {
                    Ok(state) => state.window_manager.clone(),
                    Err(error) => {
                        return Some(CommandResult::failed(
                            &command,
                            ProtocolError::new(
                                ProtocolErrorKind::Internal,
                                "window.lock_poisoned",
                                format!("Lock poisoned: {error}"),
                            ),
                        ));
                    }
                }
            };
            let Some(wm) = wm else {
                return Some(CommandResult::failed(
                    &command,
                    ProtocolError::new(
                        ProtocolErrorKind::Internal,
                        "window.manager_missing",
                        "Window manager not initialized".to_string(),
                    ),
                ));
            };
            let close_id = id.clone();
            match crate::global_shortcuts::on_main_thread(app, move |_| wm.close_window(&close_id))
                .await
                .and_then(|result| result)
            {
                Ok(()) => CommandResult::finished(
                    &command,
                    serde_json::json!({ "id": id, "closed": true }),
                ),
                Err(message) => CommandResult::failed(
                    &command,
                    ProtocolError::new(ProtocolErrorKind::Internal, "window.close_failed", message),
                ),
            }
        }
        CommandKind::PointerPositionRead => match read_global_cursor_position() {
            Ok((x, y)) => CommandResult::finished(&command, serde_json::json!([x, y])),
            Err(message) => CommandResult::failed(
                &command,
                ProtocolError::new(
                    ProtocolErrorKind::Internal,
                    "pointer.position_failed",
                    message,
                ),
            ),
        },
        CommandKind::WindowClickThroughUpdate => {
            let object_id = command
                .payload
                .get("object_id")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("");

            if object_id.is_empty() {
                return Some(CommandResult::failed(
                    &command,
                    ProtocolError::new(
                        ProtocolErrorKind::BadRequest,
                        "window.missing_object_id",
                        "Missing object_id in payload".to_string(),
                    ),
                ));
            }

            let visible = command
                .payload
                .get("visible")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(true);

            let z_index = command
                .payload
                .get("z_index")
                .and_then(serde_json::Value::as_i64)
                .unwrap_or(0) as i32;

            let bounds: Option<elaina_core::interface::renderer::Bounds> = command
                .payload
                .get("bounds")
                .and_then(|v| serde_json::from_value(v.clone()).ok());

            let hit_regions: Vec<elaina_core::interface::renderer::HitRegion> = command
                .payload
                .get("hit_regions")
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .unwrap_or_default();

            let state_guard = app.state::<ManagedAppState>();
            if let Some(ratio) = command
                .payload
                .get("css_pixel_ratio")
                .and_then(serde_json::Value::as_f64)
                .filter(|ratio| ratio.is_finite() && (0.25..=8.0).contains(ratio))
            {
                if let Ok(mut state) = state_guard.lock() {
                    state.webview_css_pixel_ratio = Some(ratio);
                }
            }
            let app_ctx = {
                match state_guard.lock() {
                    Ok(s) => match &s.app_context {
                        Some(ctx) => ctx.clone(),
                        None => {
                            return Some(CommandResult::failed(
                                &command,
                                ProtocolError::new(
                                    ProtocolErrorKind::Internal,
                                    "window.not_bootstrapped",
                                    "App not bootstrapped".to_string(),
                                ),
                            ));
                        }
                    },
                    Err(e) => {
                        return Some(CommandResult::failed(
                            &command,
                            ProtocolError::new(
                                ProtocolErrorKind::Internal,
                                "window.lock_poisoned",
                                format!("Lock poisoned: {e}"),
                            ),
                        ));
                    }
                }
            };

            let render_state = match app_ctx.object_registry.get_object(object_id) {
                Ok(Some(obj)) => {
                    if let Some(renderable) = obj.as_renderable() {
                        if let Err(error) =
                            renderable.update_render_state(visible, z_index, bounds, hit_regions)
                        {
                            return Some(CommandResult::failed(
                                &command,
                                ProtocolError::new(
                                    ProtocolErrorKind::Internal,
                                    "render.update_failed",
                                    error.to_string(),
                                ),
                            ));
                        }
                        renderable.render_state()
                    } else {
                        return Some(CommandResult::failed(
                            &command,
                            ProtocolError::new(
                                ProtocolErrorKind::Unsupported,
                                "render.object_not_renderable",
                                format!("Object {object_id} is not renderable"),
                            ),
                        ));
                    }
                }
                Ok(None) => {
                    return Some(CommandResult::failed(
                        &command,
                        ProtocolError::new(
                            ProtocolErrorKind::NotFound,
                            "render.object_not_found",
                            format!("Renderable object {object_id} was not found"),
                        ),
                    ));
                }
                Err(error) => {
                    return Some(CommandResult::failed(
                        &command,
                        ProtocolError::new(
                            ProtocolErrorKind::Internal,
                            "render.registry_read_failed",
                            error.to_string(),
                        ),
                    ));
                }
            };

            app_ctx
                .event_bus
                .emit_object(render_region_updated_event(&command, &render_state));

            CommandResult::finished(
                &command,
                serde_json::json!({ "render_state": render_state_summary(&render_state) }),
            )
        }
        kind => CommandResult::failed(
            &command,
            ProtocolError::new(
                ProtocolErrorKind::Unsupported,
                "window.command_unsupported",
                format!("Command kind {kind:?} is not supported by window.main"),
            ),
        ),
    })
}

fn parse_window_descriptor(command: &AppCommand) -> Result<WindowDescriptor, ProtocolError> {
    if let Some(value) = command.payload.get("descriptor") {
        return serde_json::from_value(value.clone()).map_err(|error| {
            ProtocolError::new(
                ProtocolErrorKind::BadRequest,
                "window.invalid_descriptor",
                error.to_string(),
            )
        });
    }
    if let Some(value) = command.payload.get("descriptor_json") {
        if let Some(json) = value.as_str() {
            return serde_json::from_str(json).map_err(|error| {
                ProtocolError::new(
                    ProtocolErrorKind::BadRequest,
                    "window.invalid_descriptor",
                    error.to_string(),
                )
            });
        }
    }
    Err(ProtocolError::new(
        ProtocolErrorKind::BadRequest,
        "window.missing_descriptor",
        "Missing descriptor in payload".to_string(),
    ))
}

/// Geometry belongs to the native hit tester. UI observers need only metadata;
/// broadcasting each pixel run multiplies retained data by the queue capacity.
pub(crate) fn render_state_summary(state: &RenderState) -> serde_json::Value {
    serde_json::json!({
        "object_id": state.object_id,
        "visible": state.visible,
        "z_index": state.z_index,
        "bounds": state.bounds,
        "hit_regions_count": state.hit_regions.len(),
    })
}

pub(crate) fn render_region_updated_event(
    command: &AppCommand,
    render_state: &RenderState,
) -> ObjectEvent {
    let mut event = ObjectEvent::new(
        new_protocol_id("evt"),
        render_state.object_id.clone(),
        EventKind::RenderRegionUpdated,
    )
    .with_target("ui.frontend")
    .with_status(OperationStatus::Finished)
    .with_payload(serde_json::json!({
        "render_state": render_state_summary(render_state),
        "visible": render_state.visible,
        "z_index": render_state.z_index,
        "bounds": render_state.bounds,
        "hit_regions_count": render_state.hit_regions.len(),
    }));

    if let Some(correlation_id) = &command.correlation_id {
        event = event.with_correlation(correlation_id.clone());
    }
    if let Some(causation_id) = &command.causation_id {
        event = event.with_causation(causation_id.clone());
    } else {
        event = event.with_causation(command.id.clone());
    }

    event
}

#[cfg(target_os = "windows")]
#[repr(C)]
struct POINT {
    x: i32,
    y: i32,
}

#[cfg(target_os = "windows")]
#[link(name = "user32")]
extern "system" {
    fn GetCursorPos(lpPoint: *mut POINT) -> i32;
}

#[cfg(target_os = "windows")]
pub fn read_global_cursor_position() -> Result<(i32, i32), String> {
    let mut point = POINT { x: 0, y: 0 };
    unsafe {
        if GetCursorPos(&mut point) != 0 {
            Ok((point.x, point.y))
        } else {
            Err("Failed to get cursor position".into())
        }
    }
}

#[cfg(not(target_os = "windows"))]
pub fn read_global_cursor_position() -> Result<(i32, i32), String> {
    Err("Not supported on this platform".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use elaina_core::interface::renderer::{Bounds, HitRegion};
    use elaina_core::interface::HitBehavior;

    #[test]
    fn render_update_event_preserves_command_context_and_state() {
        let command = AppCommand::new(
            "cmd_test",
            "ui.frontend",
            "window.main",
            CommandKind::WindowClickThroughUpdate,
        )
        .with_correlation("turn_test");
        let bounds = Bounds {
            x: 1.0,
            y: 2.0,
            width: 300.0,
            height: 80.0,
        };
        let render_state = RenderState {
            object_id: "renderer.toolbar".to_string(),
            visible: true,
            z_index: 30,
            bounds: Some(bounds),
            hit_regions: vec![HitRegion {
                id: "toolbar_body".to_string(),
                bounds,
                behavior: HitBehavior::Interactive,
                alpha_threshold: None,
                metadata: serde_json::Value::Null,
            }],
            payload: serde_json::Value::Null,
        };

        let event = render_region_updated_event(&command, &render_state);

        assert_eq!(event.source, "renderer.toolbar");
        assert_eq!(event.target.as_deref(), Some("ui.frontend"));
        assert_eq!(event.kind, EventKind::RenderRegionUpdated);
        assert_eq!(event.status, Some(OperationStatus::Finished));
        assert_eq!(event.correlation_id.as_deref(), Some("turn_test"));
        assert_eq!(event.causation_id.as_deref(), Some("cmd_test"));
        assert_eq!(event.payload["hit_regions_count"], 1);
        assert!(event.payload["render_state"].get("hit_regions").is_none());
        let mut dense = render_state.clone();
        dense.hit_regions = vec![dense.hit_regions[0].clone(); 10_000];
        let dense_event = render_region_updated_event(&command, &dense);
        assert_eq!(dense_event.payload["hit_regions_count"], 10_000);
        assert!(serde_json::to_vec(&dense_event).unwrap().len() < 1024);
        assert!(
            serde_json::to_vec(&render_state_summary(&dense))
                .unwrap()
                .len()
                < 512
        );
        assert_eq!(
            event.payload["render_state"]["object_id"],
            "renderer.toolbar"
        );
    }
}
