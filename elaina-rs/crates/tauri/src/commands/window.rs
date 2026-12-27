use crate::{
    window_manager::{WindowDescriptor, WindowManager},
    ManagedAppState,
};
use elaina_core::interface::{
    new_protocol_id, AppCommand, CommandKind, CommandResult, EventKind, ObjectEvent,
    OperationStatus, ProtocolError, ProtocolErrorKind, RenderState,
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tauri::Manager;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CompanionMonitorSnapshot {
    pub name: Option<String>,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub work_x: i32,
    pub work_y: i32,
    pub work_width: u32,
    pub work_height: u32,
    pub scale_factor: f64,
}

impl CompanionMonitorSnapshot {
    fn from_tauri_monitor(monitor: &tauri::Monitor) -> Self {
        let pos = monitor.position();
        let size = monitor.size();
        let work = monitor.work_area();
        let scale = monitor.scale_factor();
        Self {
            name: monitor.name().cloned(),
            x: pos.x,
            y: pos.y,
            width: size.width,
            height: size.height,
            work_x: work.position.x,
            work_y: work.position.y,
            work_width: work.size.width,
            work_height: work.size.height,
            scale_factor: if scale.is_finite() && scale > 0.0 {
                scale
            } else {
                1.0
            },
        }
    }

    fn contains_point(&self, px: i32, py: i32) -> bool {
        let right = self.x.saturating_add(self.width as i32);
        let bottom = self.y.saturating_add(self.height as i32);
        px >= self.x && px < right && py >= self.y && py < bottom
    }

    fn same_identity(&self, other: &Self) -> bool {
        if let (Some(a), Some(b)) = (&self.name, &other.name) {
            if !a.is_empty() && a == b {
                return true;
            }
        }
        self.x == other.x
            && self.y == other.y
            && self.width == other.width
            && self.height == other.height
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct MigrateCompanionMonitorRequest {
    #[serde(default)]
    pub monitor_name: Option<String>,
    #[serde(default)]
    pub screen_x: Option<i32>,
    #[serde(default)]
    pub screen_y: Option<i32>,
    #[serde(default)]
    pub origin_x: Option<i32>,
    #[serde(default)]
    pub origin_y: Option<i32>,
    #[serde(default)]
    pub cycle_next: bool,
    #[serde(default = "default_maximize_true")]
    pub maximize: bool,
}

fn default_maximize_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize)]
pub struct MigrateCompanionMonitorReply {
    pub moved: bool,
    pub monitor: CompanionMonitorSnapshot,
    pub monitor_count: usize,
}

/// Deterministic target monitor resolver for single-monitor native-DPI migration:
/// 1. Physical cursor `(screen_x, screen_y)` containment (used during drag-across-monitor).
/// 2. Deterministic left-to-right `cycle_next` relative to `current`.
/// 3. Exact `monitor_name` match (used for persistent monitor restore).
/// 4. Physical origin `(origin_x, origin_y)` match / nearest fallback.
pub(crate) fn select_target_monitor(
    monitors: &[CompanionMonitorSnapshot],
    current: Option<&CompanionMonitorSnapshot>,
    request: &MigrateCompanionMonitorRequest,
) -> Option<CompanionMonitorSnapshot> {
    if monitors.is_empty() {
        return None;
    }

    if let (Some(px), Some(py)) = (request.screen_x, request.screen_y) {
        if let Some(hit) = monitors.iter().find(|m| m.contains_point(px, py)) {
            return Some(hit.clone());
        }
    }

    if request.cycle_next {
        let mut sorted: Vec<CompanionMonitorSnapshot> = monitors.to_vec();
        sorted.sort_by_key(|m| (m.x, m.y, m.name.clone().unwrap_or_default()));
        if let Some(cur) = current {
            if let Some(idx) = sorted.iter().position(|m| m.same_identity(cur)) {
                return Some(sorted[(idx + 1) % sorted.len()].clone());
            }
        }
        return sorted.into_iter().next();
    }

    if let Some(req_name) = request.monitor_name.as_deref().filter(|s| !s.is_empty()) {
        if let Some(hit) = monitors
            .iter()
            .find(|m| m.name.as_deref() == Some(req_name))
        {
            return Some(hit.clone());
        }
    }

    if let (Some(ox), Some(oy)) = (request.origin_x, request.origin_y) {
        if let Some(exact) = monitors.iter().find(|m| m.x == ox && m.y == oy) {
            return Some(exact.clone());
        }
        let nearest = monitors.iter().min_by_key(|m| {
            let dx = (m.x as i64) - (ox as i64);
            let dy = (m.y as i64) - (oy as i64);
            dx.saturating_mul(dx).saturating_add(dy.saturating_mul(dy))
        });
        if let Some(hit) = nearest {
            return Some(hit.clone());
        }
    }

    current.cloned().or_else(|| monitors.first().cloned())
}

#[tauri::command]
pub async fn migrate_companion_to_monitor(
    app: tauri::AppHandle,
    request: MigrateCompanionMonitorRequest,
) -> Result<MigrateCompanionMonitorReply, String> {
    crate::global_shortcuts::on_main_thread(&app, move |app_handle| {
        let main = app_handle
            .get_webview_window("main")
            .ok_or_else(|| "Main companion window not found".to_string())?;
        let raw_monitors = main
            .available_monitors()
            .map_err(|e| format!("Failed to enumerate monitors: {e}"))?;
        let monitors: Vec<CompanionMonitorSnapshot> = raw_monitors
            .iter()
            .map(CompanionMonitorSnapshot::from_tauri_monitor)
            .collect();
        if monitors.is_empty() {
            return Err("No monitors available".to_string());
        }
        let current = main
            .current_monitor()
            .ok()
            .flatten()
            .map(|m| CompanionMonitorSnapshot::from_tauri_monitor(&m));
        let target = select_target_monitor(&monitors, current.as_ref(), &request)
            .ok_or_else(|| "Unable to resolve target monitor".to_string())?;

        let is_maximized_now = main.is_maximized().unwrap_or(false);
        let size_matches_target = main.inner_size().ok().is_some_and(|sz| {
            let fits_work = (sz.width as i64 - target.work_width as i64).abs() <= 64
                && (sz.height as i64 - target.work_height as i64).abs() <= 64;
            let fits_full = (sz.width as i64 - target.width as i64).abs() <= 64
                && (sz.height as i64 - target.height as i64).abs() <= 64;
            fits_work || fits_full
        });
        let already_on_target = current
            .as_ref()
            .is_some_and(|cur| cur.same_identity(&target))
            && is_maximized_now == request.maximize
            && (!request.maximize || size_matches_target);

        if already_on_target {
            crate::set_webview_css_pixel_ratio(target.scale_factor);
            app_handle
                .state::<crate::native_stage::NativeStageBridge>()
                .wake();
            return Ok(MigrateCompanionMonitorReply {
                moved: false,
                monitor: target,
                monitor_count: monitors.len(),
            });
        }

        // Unmaximize first: Win32 clamps/ignores SetWindowPos while a window is maximized.
        if is_maximized_now {
            let _ = main.unmaximize();
        }

        // Stage cleanly inside the target monitor's work area so Windows fires WM_DPICHANGED
        // for the target display BEFORE maximizing, eliminating mixed-DPI surface mismatch.
        let stage_w = (target.work_width / 2).clamp(480, 900).min(target.work_width.max(320));
        let stage_h = (target.work_height / 2).clamp(360, 650).min(target.work_height.max(240));
        let stage_x = target
            .work_x
            .saturating_add(((target.work_width as i32 - stage_w as i32) / 2).max(16));
        let stage_y = target
            .work_y
            .saturating_add(((target.work_height as i32 - stage_h as i32) / 2).max(16));

        let _ = main.set_size(tauri::PhysicalSize::new(stage_w, stage_h));
        let _ = main.set_position(tauri::PhysicalPosition::new(stage_x, stage_y));

        // Crossing a DPI boundary can trigger WM_DPICHANGED resize/reposition; re-anchor once
        // inside the target monitor if the outer rect drifted off-monitor before maximizing.
        let landed_on_target = main
            .current_monitor()
            .ok()
            .flatten()
            .map(|m| CompanionMonitorSnapshot::from_tauri_monitor(&m))
            .is_some_and(|cur| cur.same_identity(&target));
        if !landed_on_target {
            let _ = main.set_position(tauri::PhysicalPosition::new(stage_x, stage_y));
            let _ = main.set_size(tauri::PhysicalSize::new(stage_w, stage_h));
        }

        if request.maximize {
            let _ = main.maximize();
        }

        crate::set_webview_css_pixel_ratio(target.scale_factor);

        if let Some(desired_topmost) =
            crate::window_manager::companion_topmost_reconcile_target(&app_handle)
        {
            crate::window_manager::apply_main_topmost_policy(&app_handle, &main, desired_topmost);
        }
        app_handle
            .state::<crate::native_stage::NativeStageBridge>()
            .wake();

        Ok(MigrateCompanionMonitorReply {
            moved: true,
            monitor: target,
            monitor_count: monitors.len(),
        })
    })
    .await
    .and_then(|res| res)
}

fn window_manager(state: &ManagedAppState) -> Result<Arc<WindowManager>, ProtocolError> {
    let manager = {
        let state = state.lock().map_err(|error| {
            ProtocolError::new(
                ProtocolErrorKind::Internal,
                "window.lock_poisoned",
                format!("Lock poisoned: {error}"),
            )
        })?;
        state.window_manager.clone()
    };
    manager.ok_or_else(|| {
        ProtocolError::new(
            ProtocolErrorKind::Internal,
            "window.manager_missing",
            "Window manager not initialized".to_string(),
        )
    })
}

pub async fn dispatch_window_command(
    app: &tauri::AppHandle,
    command: AppCommand,
) -> Option<CommandResult> {
    if command.target != "window.main" {
        return None;
    }

    Some(match &command.kind {
        CommandKind::WindowQuit => {
            app.state::<crate::native_stage::NativeStageBridge>().shutdown();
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
            let wm = match window_manager(app.state::<ManagedAppState>().inner()) {
                Ok(manager) => manager,
                Err(error) => return Some(CommandResult::failed(&command, error)),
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
            let wm = match window_manager(app.state::<ManagedAppState>().inner()) {
                Ok(manager) => manager,
                Err(error) => return Some(CommandResult::failed(&command, error)),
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
                crate::set_webview_css_pixel_ratio(ratio);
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

    fn mixed_dpi_dual_monitors() -> Vec<CompanionMonitorSnapshot> {
        vec![
            CompanionMonitorSnapshot {
                name: Some(r"\\.\DISPLAY6".to_string()),
                x: 0,
                y: 0,
                width: 2560,
                height: 1440,
                work_x: 0,
                work_y: 0,
                work_width: 2560,
                work_height: 1440,
                scale_factor: 1.5,
            },
            CompanionMonitorSnapshot {
                name: Some(r"\\.\DISPLAY1".to_string()),
                x: -2560,
                y: 0,
                width: 2560,
                height: 1600,
                work_x: -2560,
                work_y: 0,
                work_width: 2560,
                work_height: 1600,
                scale_factor: 2.0,
            },
        ]
    }

    #[test]
    fn select_target_monitor_resolves_negative_origin_cursor_crossing() {
        let monitors = mixed_dpi_dual_monitors();
        let current = &monitors[0];
        let req = MigrateCompanionMonitorRequest {
            screen_x: Some(-80),
            screen_y: Some(720),
            ..Default::default()
        };
        let target = select_target_monitor(&monitors, Some(current), &req).expect("target");
        assert_eq!(target.name.as_deref(), Some(r"\\.\DISPLAY1"));
        assert_eq!(target.scale_factor, 2.0);
    }

    #[test]
    fn select_target_monitor_prefers_exact_name_then_origin_and_cycles_left_to_right() {
        let monitors = mixed_dpi_dual_monitors();
        let display6 = &monitors[0];
        let display1 = &monitors[1];

        let by_name = select_target_monitor(
            &monitors,
            Some(display6),
            &MigrateCompanionMonitorRequest {
                monitor_name: Some(r"\\.\DISPLAY1".to_string()),
                ..Default::default()
            },
        )
        .expect("by name");
        assert_eq!(by_name.x, -2560);

        let by_origin = select_target_monitor(
            &monitors,
            Some(display6),
            &MigrateCompanionMonitorRequest {
                monitor_name: Some(r"\\.\DISPLAY99".to_string()),
                origin_x: Some(-2560),
                origin_y: Some(0),
                ..Default::default()
            },
        )
        .expect("by origin fallback");
        assert_eq!(by_origin.name.as_deref(), Some(r"\\.\DISPLAY1"));

        let next_from_left = select_target_monitor(
            &monitors,
            Some(display1),
            &MigrateCompanionMonitorRequest {
                cycle_next: true,
                ..Default::default()
            },
        )
        .expect("cycle left->right");
        assert_eq!(next_from_left.name.as_deref(), Some(r"\\.\DISPLAY6"));

        let next_from_right = select_target_monitor(
            &monitors,
            Some(display6),
            &MigrateCompanionMonitorRequest {
                cycle_next: true,
                ..Default::default()
            },
        )
        .expect("cycle right->left");
        assert_eq!(next_from_right.name.as_deref(), Some(r"\\.\DISPLAY1"));
    }
}
