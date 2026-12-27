mod pointer_capture;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use elaina_core::infra::loader::bootstrap::bootstrap;
use elaina_core::infra::loader::bootstrap::AppContext;
use elaina_core::infra::loader::paths::{
    configure_runtime_paths, get_project_root, get_resource_root,
    seed_writable_defaults_from_resources,
};
use elaina_core::interface::bus::EventBus;
use elaina_core::interface::event_types::AppEvent;
use elaina_core::runtime::AppRuntime;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::Emitter;
use tauri::Listener;
use tauri::Manager;
use tokio::sync::broadcast;

mod commands;
#[cfg(target_os = "windows")]
mod audio_identity;
mod memory_release;
mod native_stage;
mod completion_bubble;
mod companion_shortcuts;
mod global_shortcuts;
pub mod sandbox_protocol;
pub mod sync_server;
pub mod window_manager;

pub struct AppState {
    pub app_context: Option<Arc<AppContext>>,
    pub bootstrap_error: Option<String>,
    pub event_bus: EventBus,
    pub window_manager: Option<Arc<window_manager::WindowManager>>,
    pub low_memory_sleeping: bool,
}

pub type ManagedAppState = Mutex<AppState>;

/// Lock-free storage of the latest webview CSS pixel ratio (`0` = unset, else `f64::to_bits`).
static WEBVIEW_CSS_PIXEL_RATIO_BITS: AtomicU64 = AtomicU64::new(0);

pub(crate) fn set_webview_css_pixel_ratio(ratio: f64) {
    WEBVIEW_CSS_PIXEL_RATIO_BITS.store(ratio.to_bits(), Ordering::Relaxed);
}

fn load_webview_css_pixel_ratio() -> Option<f64> {
    let bits = WEBVIEW_CSS_PIXEL_RATIO_BITS.load(Ordering::Relaxed);
    if bits == 0 {
        None
    } else {
        Some(f64::from_bits(bits))
    }
}

const ELAINA_TRAY_ID: &str = "elaina-tray";

async fn organize_startup_offline_story(context: &Arc<AppContext>) {
    let bridge = context
        .offline_travel_bridge
        .read()
        .ok()
        .and_then(|value| value.clone());
    let Some(bridge) = bridge else { return };
    let state = context
        .runtime
        .lumos
        .read()
        .ok()
        .map(|engine| engine.state.clone());
    let Some(state) = state else { return };
    let Some(story) = context
        .continuity_planner
        .plan_offline_story(&bridge, &state)
        .await
    else {
        return;
    };
    let updated = {
        let Ok(mut engine) = context.runtime.lumos.write() else {
            return;
        };
        let Some(current) = engine.state.offline_travel_bridge.as_mut() else {
            return;
        };
        if current.resumed_at != bridge.resumed_at
            || current.last_observed_at != bridge.last_observed_at
            || current.story.is_some()
        {
            return;
        }
        current.story = Some(story);
        if let Err(error) = engine.persist_state() {
            if let Some(current) = engine.state.offline_travel_bridge.as_mut() {
                current.story = None;
            }
            tracing::warn!("Could not persist offline story: {error}");
            return;
        }
        engine.state.offline_travel_bridge.clone()
    };
    if let Ok(mut shared) = context.offline_travel_bridge.write() {
        *shared = updated;
    }
    // Keep the story after the next resume replaces the live bridge.
    if context.runtime.archive_offline_journey() {
        tracing::info!("Offline travel story archived to the Lumos handbook");
    }
    tracing::info!("Contextual offline travel story organized");
}

fn should_prevent_exit_for_low_memory_sleep(code: Option<i32>, low_memory_sleeping: bool) -> bool {
    code.is_none() && low_memory_sleeping
}

fn is_window_effectively_visible(is_visible: bool, is_minimized: bool) -> bool {
    is_visible && !is_minimized
}

fn low_memory_sleep_requested() -> bool {
    std::env::args_os().any(|argument| argument == std::ffi::OsStr::new("--low-memory-sleep"))
}

/// DevTools are opt-in so a daily debug launch does not pay for an extra
/// WebView2 renderer. Enable with `--devtools` or `ELAINA_DEVTOOLS=1`.
fn devtools_requested() -> bool {
    std::env::args_os().any(|argument| argument == std::ffi::OsStr::new("--devtools"))
        || std::env::var("ELAINA_DEVTOOLS")
            .map(|value| value == "1")
            .unwrap_or(false)
}

fn set_tray_tooltip(app_handle: &tauri::AppHandle, tooltip: &str) {
    if let Some(tray) = app_handle.tray_by_id(ELAINA_TRAY_ID) {
        let _ = tray.set_tooltip(Some(tooltip));
    }
}

pub(crate) fn force_release_theater_audio_lease(app_handle: &tauri::AppHandle) -> bool {
    let lease = app_handle
        .try_state::<ManagedAppState>()
        .and_then(|state| state.lock().ok().and_then(|s| s.app_context.clone()))
        .map(|ctx| ctx.runtime.audio_surface_lease());
    let released = lease.is_some_and(|lease| {
        lease.force_release_surface(elaina_core::domain::stage::StageSurface::Theater)
    });
    if released {
        tracing::info!("Force-released orphaned Theater AudioSurfaceLease");
    }
    released
}

fn should_enable_tts_on_wake(provider: &str) -> bool {
    !matches!(
        provider.trim().to_ascii_lowercase().as_str(),
        "none" | "disabled" | "off"
    )
}

fn restore_speech_after_low_memory_wake(context: &AppContext) {
    let config = context.runtime.current_runtime_config();
    let enable_tts = should_enable_tts_on_wake(&config.tts_primary.provider);
    context
        .dialogue_service
        .set_speech_streaming_enabled(enable_tts);
    context.tts_service.set_enabled(enable_tts);
    if enable_tts && config.companion.prewarm_tts {
        context.tts_service.prewarm_native_tts_async();
    }
    tracing::info!(
        enable_tts,
        prewarm_tts = config.companion.prewarm_tts,
        "Restored speech services after low-memory wake"
    );
}

fn wake_companion_stage_if_idle(app_handle: &tauri::AppHandle) {
    let (low_memory_sleeping, in_place_modal_open, desired_topmost) = app_handle
        .state::<ManagedAppState>()
        .lock()
        .map(|state| {
            let modal_open = state
                .window_manager
                .as_ref()
                .is_some_and(|wm| wm.is_in_place_modal_open());
            let desired = state
                .app_context
                .as_ref()
                .map(|ctx| ctx.runtime.current_runtime_config().companion.always_on_top);
            (state.low_memory_sleeping, modal_open, desired)
        })
        .unwrap_or((false, false, None));
    if low_memory_sleeping {
        return;
    }
    if in_place_modal_open {
        if let Some(main) = app_handle.get_webview_window("main") {
            let _ = window_manager::enforce_main_non_topmost_if_needed(app_handle, &main);
        }
        return;
    }
    if let (Some(main), Some(desired)) = (app_handle.get_webview_window("main"), desired_topmost) {
        let tao_topmost = main.is_always_on_top().unwrap_or(false);
        let win32_topmost = window_manager::is_win32_topmost(&main);
        let bridge_allowed = app_handle
            .state::<native_stage::NativeStageBridge>()
            .is_host_topmost_allowed();
        if window_manager::needs_topmost_enforcement(desired, tao_topmost, win32_topmost)
            || bridge_allowed != desired
        {
            window_manager::apply_main_topmost_policy(app_handle, &main, desired);
        }
    }
    app_handle.state::<native_stage::NativeStageBridge>().wake();
    let _ = app_handle.emit_to("main", "companion-restored", ());
}

const TRAY_SLEEP_TOGGLE_COOLDOWN_MS: u64 = 1200;
static LAST_TRAY_SLEEP_TOGGLE_MS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static MAIN_WEBVIEW_TRANSITIONING: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

fn should_accept_tray_sleep_toggle(last_ms: u64, now_ms: u64, cooldown_ms: u64) -> bool {
    last_ms == 0 || now_ms.saturating_sub(last_ms) >= cooldown_ms
}

fn try_accept_tray_sleep_toggle() -> bool {
    use std::sync::atomic::Ordering;
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(1);
    let prev = LAST_TRAY_SLEEP_TOGGLE_MS.load(Ordering::Acquire);
    if !should_accept_tray_sleep_toggle(prev, now_ms, TRAY_SLEEP_TOGGLE_COOLDOWN_MS) {
        return false;
    }
    LAST_TRAY_SLEEP_TOGGLE_MS
        .compare_exchange(prev, now_ms, Ordering::AcqRel, Ordering::Acquire)
        .is_ok()
}

struct MainWebviewTransitionGuard;

impl MainWebviewTransitionGuard {
    fn try_acquire() -> Option<Self> {
        use std::sync::atomic::Ordering;
        MAIN_WEBVIEW_TRANSITIONING
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .ok()
            .map(|_| Self)
    }
}

impl Drop for MainWebviewTransitionGuard {
    fn drop(&mut self) {
        MAIN_WEBVIEW_TRANSITIONING.store(false, std::sync::atomic::Ordering::Release);
    }
}

fn show_or_recreate_main_window(app_handle: &tauri::AppHandle) {
    let Some(_transition_guard) = MainWebviewTransitionGuard::try_acquire() else {
        tracing::info!("Ignored concurrent show_or_recreate_main_window during transition");
        return;
    };
    if let Some(window) = app_handle.get_webview_window("main") {
        let _ = window.show();
        if window.is_minimized().unwrap_or(false) {
            let _ = window.unminimize();
        }
        let _ = window.set_focus();
        let (was_sleeping, app_context) = app_handle
            .state::<ManagedAppState>()
            .lock()
            .map(|mut state| {
                let was = state.low_memory_sleeping;
                state.low_memory_sleeping = false;
                (was, state.app_context.clone())
            })
            .unwrap_or((false, None));
        if let Some(context) = app_context.as_ref() {
            if was_sleeping || !context.tts_service.is_enabled() {
                restore_speech_after_low_memory_wake(context);
            }
        }
        set_tray_tooltip(app_handle, "Elaina");
        wake_companion_stage_if_idle(app_handle);
        return;
    }

    let (window_manager, app_context, was_sleeping) = {
        let state = app_handle.state::<ManagedAppState>();
        let Ok(mut state) = state.lock() else {
            return;
        };
        let was_sleeping = state.low_memory_sleeping;
        state.low_memory_sleeping = false;
        (
            state.window_manager.clone(),
            state.app_context.clone(),
            was_sleeping,
        )
    };
    let Some(window_manager) = window_manager else {
        return;
    };
    let config = app_context
        .as_ref()
        .map(|context| context.runtime.current_runtime_config());
    let always_on_top = config
        .as_ref()
        .map(|config| config.companion.always_on_top)
        .unwrap_or(true);
    let descriptor = window_manager::WindowDescriptor {
        id: "main".into(),
        title: "Elaina - イレイナ (Rust)".into(),
        url: "index.html".into(),
        // The frontend restores the last freely resized logical dimensions.
        width: 850.0,
        height: 650.0,
        min_width: Some(480.0),
        min_height: Some(360.0),
        resizable: true,
        transparent: true,
        decorations: false,
        always_on_top,
    };
    // Create hidden first with transparent Color(0,0,0,0), shadow=false, and skip_taskbar=true
    // so Windows 11 DWM never flashes or sticks an opaque white 850x650 rounded box on wake.
    if let Err(error) = window_manager.open_window_visible(descriptor, false) {
        tracing::error!("Failed to recreate main WebView after low-memory sleep: {error}");
        if let Ok(mut state) = app_handle.state::<ManagedAppState>().lock() {
            state.low_memory_sleeping = true;
        }
        set_tray_tooltip(app_handle, "Elaina（唤醒失败）");
        return;
    }
    tracing::info!("Recreated main WebView after low-memory sleep");
    if let Some(window) = app_handle.get_webview_window("main") {
        let _ = window.set_shadow(false);
        let _ = window.set_skip_taskbar(window_manager::should_skip_main_taskbar(
            false,
            window_manager::is_companion_desktop_overlay_mode(app_handle),
        ));
        let _ = window.set_ignore_cursor_events(true);
        window_manager::apply_main_topmost_policy(app_handle, &window, always_on_top);
        let _ = window.show();
    }
    wake_companion_stage_if_idle(app_handle);
    set_tray_tooltip(app_handle, "Elaina");

    if let Some(context) = app_context.as_ref() {
        if was_sleeping || !context.tts_service.is_enabled() {
            restore_speech_after_low_memory_wake(context);
        }
    }

    if was_sleeping {
        if let Some(context) = app_context {
            tauri::async_runtime::spawn(async move {
                // Let the recreated frontend attach to the event bus before a
                // queued autonomous dialogue starts streaming.
                tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
                if let Err(error) = context.runtime.resume_queued_life_intent_after_wake().await {
                    tracing::warn!("Failed to resume queued LifeIntent after wake: {error}");
                }
            });
        }
    }
}

fn enter_low_memory_sleep(app_handle: &tauri::AppHandle) {
    let Some(_transition_guard) = MainWebviewTransitionGuard::try_acquire() else {
        tracing::info!("Ignored concurrent enter_low_memory_sleep during transition");
        return;
    };
    let (window_manager, app_context) = {
        let state = app_handle.state::<ManagedAppState>();
        let Ok(mut state) = state.lock() else {
            return;
        };
        state.low_memory_sleeping = true;
        (state.window_manager.clone(), state.app_context.clone())
    };
    if let Some(window_manager) = window_manager {
        if window_manager.active_in_place_modal_id().as_deref() == Some("theater") {
            if let Some(main) = app_handle.get_webview_window("main") {
                window_manager.snapshot_theater_geometry(&main);
            }
        }
        window_manager.close_all_windows();
    }
    force_release_theater_audio_lease(app_handle);
    app_handle.state::<native_stage::NativeStageBridge>().shutdown();
    if let Some(window) = app_handle.get_webview_window("main") {
        if window.destroy().is_err() {
            let _ = window.close();
        }
    }
    set_tray_tooltip(app_handle, "Elaina（低内存休眠中）");
    tracing::info!("Entered low-memory sleep; WebViews closed and Lumos runtime retained");

    if let Some(context) = app_context {
        context.dialogue_service.set_speech_streaming_enabled(false);
        context.tts_service.set_enabled(false);
        let release = context.memory_service.release_transient_caches();
        tracing::info!(local_e5 = release.local_e5_release, "Released transient memory for low-memory sleep");
        let _ = elaina_core::infra::providers::tts_elaina_native::shared_native_tts_actor().unload_l2();
        if let Err(err) = context.runtime.flush_theater_catalog() {
            tracing::warn!("Theater catalog sleep flush failed: {err}");
        }
    }
    memory_release::trim_current_process_working_set_best_effort();
    let freed_proxy_bytes = app_handle
        .state::<sandbox_protocol::SandboxProxyCache>()
        .purge_memory();
    if freed_proxy_bytes > 0 {
        tracing::info!(
            freed_proxy_bytes,
            "Purged elaina-sandbox proxy RAM LRU cache for low-memory sleep (disk cache preserved)"
        );
    }
}

fn refresh_sleeping_intent_hint(runtime: &AppRuntime, app_handle: &tauri::AppHandle) {
    let sleeping = app_handle
        .state::<ManagedAppState>()
        .lock()
        .map(|state| state.low_memory_sleeping)
        .unwrap_or(false);
    if !sleeping {
        return;
    }
    let has_intent = runtime
        .lumos
        .read()
        .map(|engine| {
            engine.state.intents.active.iter().any(|intent| {
                matches!(
                    intent.status,
                    elaina_core::domain::life::intent::LifeIntentStatus::Pending
                        | elaina_core::domain::life::intent::LifeIntentStatus::Queued
                )
            })
        })
        .unwrap_or(false);
    if has_intent {
        set_tray_tooltip(app_handle, "Elaina 有话想说（点击唤醒）");
    } else {
        set_tray_tooltip(app_handle, "Elaina（低内存休眠中）");
    }
}

fn start_scheduler_loop(context: Arc<AppContext>, app_handle: tauri::AppHandle) {
    tauri::async_runtime::spawn(async move {
        let runtime = context.runtime.clone();
        runtime.tick_lumos_startup();

        if let Err(error) = runtime.tick_scheduler_from_system("startup", None).await {
            tracing::warn!("Startup scheduler tick failed: {error}");
        }

        loop {
            tokio::time::sleep(std::time::Duration::from_secs(60)).await;

            runtime.tick_lumos();
            refresh_sleeping_intent_hint(&runtime, &app_handle);

            if let Err(error) = runtime.tick_scheduler_from_system("interval", None).await {
                tracing::warn!("Interval scheduler tick failed: {error}");
            }

            let idle_minutes = runtime.lumos_idle_minutes();
            let sleeping = app_handle
                .state::<ManagedAppState>()
                .lock()
                .map(|state| state.low_memory_sleeping)
                .unwrap_or(false);

            let idle_due = runtime
                .scheduler
                .due_jobs(
                    elaina_core::infra::scheduler::SchedulerTick::Idle,
                    chrono::Utc::now(),
                    Some(idle_minutes as i64),
                )
                .iter()
                .any(|job| job.id == "idle_proactive_greeting");
            let companion_mode = runtime
                .proactive_mode
                .read()
                .map(|mode| *mode == elaina_core::runtime::ProactiveModeId::Companion)
                .unwrap_or(false);
            let in_place_modal_open = app_handle
                .try_state::<ManagedAppState>()
                .and_then(|state| state.lock().ok().and_then(|s| s.window_manager.clone()))
                .is_some_and(|wm| wm.is_in_place_modal_open());
            let decision = if idle_due
                && companion_mode
                && !sleeping
                && !in_place_modal_open
                && runtime.queued_life_intent_for_wake().is_none()
            {
                let last_user_interaction_at = runtime
                    .lumos
                    .read()
                    .ok()
                    .and_then(|engine| engine.state.last_interaction_at);
                context
                    .continuity_planner
                    .decide_idle(
                        idle_minutes as i64,
                        chrono::Utc::now(),
                        last_user_interaction_at,
                    )
                    .await
            } else {
                elaina_core::service::agent::continuity::IdleDecision::silent()
            };
            let current_idle_minutes = runtime.lumos_idle_minutes();
            let decision = if current_idle_minutes >= 8 {
                decision
            } else {
                elaina_core::service::agent::continuity::IdleDecision::silent()
            };
            if let Err(error) = runtime
                .tick_idle_scheduler_with_decision(current_idle_minutes as i64, &decision)
                .await
            {
                tracing::warn!("Idle scheduler tick failed: {error}");
            }
        }
    });
}

#[cfg(target_os = "linux")]
fn get_cpu_usage_linux() -> u32 {
    fn read_cpu_ticks() -> Option<(u64, u64)> {
        let content = std::fs::read_to_string("/proc/stat").ok()?;
        let first_line = content.lines().next()?;
        let mut parts = first_line.split_whitespace();
        if parts.next()? != "cpu" {
            return None;
        }
        let mut user = 0u64;
        let mut nice = 0u64;
        let mut system = 0u64;
        let mut idle = 0u64;
        let mut iowait = 0u64;
        let mut irq = 0u64;
        let mut softirq = 0u64;
        let mut steal = 0u64;
        if let Some(v) = parts.next().and_then(|s| s.parse().ok()) {
            user = v;
        }
        if let Some(v) = parts.next().and_then(|s| s.parse().ok()) {
            nice = v;
        }
        if let Some(v) = parts.next().and_then(|s| s.parse().ok()) {
            system = v;
        }
        if let Some(v) = parts.next().and_then(|s| s.parse().ok()) {
            idle = v;
        }
        if let Some(v) = parts.next().and_then(|s| s.parse().ok()) {
            iowait = v;
        }
        if let Some(v) = parts.next().and_then(|s| s.parse().ok()) {
            irq = v;
        }
        if let Some(v) = parts.next().and_then(|s| s.parse().ok()) {
            softirq = v;
        }
        if let Some(v) = parts.next().and_then(|s| s.parse().ok()) {
            steal = v;
        }

        let idle_ticks = idle + iowait;
        let total_ticks = user + nice + system + idle_ticks + irq + softirq + steal;
        Some((idle_ticks, total_ticks))
    }

    if let Some((idle1, total1)) = read_cpu_ticks() {
        std::thread::sleep(std::time::Duration::from_millis(80));
        if let Some((idle2, total2)) = read_cpu_ticks() {
            let idle_diff = idle2.saturating_sub(idle1);
            let total_diff = total2.saturating_sub(total1);
            if total_diff > 0 {
                let used_diff = total_diff.saturating_sub(idle_diff);
                return ((used_diff * 100) / total_diff) as u32;
            }
        }
    }
    0
}

#[cfg(target_os = "linux")]
fn get_mem_percent_linux() -> u32 {
    if let Ok(content) = std::fs::read_to_string("/proc/meminfo") {
        let mut total = 0u64;
        let mut available = 0u64;
        for line in content.lines() {
            let mut parts = line.split_whitespace();
            if let Some(name) = parts.next() {
                if name == "MemTotal:" {
                    if let Some(val) = parts.next().and_then(|s| s.parse::<u64>().ok()) {
                        total = val;
                    }
                } else if name == "MemAvailable:" {
                    if let Some(val) = parts.next().and_then(|s| s.parse::<u64>().ok()) {
                        available = val;
                    }
                }
            }
        }
        if total > 0 {
            return (((total - available) * 100) / total) as u32;
        }
    }
    0
}

#[cfg(target_os = "linux")]
fn get_app_mem_mb_linux() -> u32 {
    if let Ok(content) = std::fs::read_to_string("/proc/self/statm") {
        if let Some(first) = content.split_whitespace().next() {
            if let Ok(pages) = first.parse::<u64>() {
                let resident_pages = content
                    .split_whitespace()
                    .nth(1)
                    .and_then(|s| s.parse::<u64>().ok())
                    .unwrap_or(pages);
                return ((resident_pages * 4096) / (1024 * 1024)) as u32;
            }
        }
    }
    0
}

#[cfg(target_os = "linux")]
fn get_cpu_temp_linux() -> u32 {
    for i in 0..10 {
        let path = format!("/sys/class/thermal/thermal_zone{}/temp", i);
        if let Ok(content) = std::fs::read_to_string(&path) {
            if let Ok(millidegrees) = content.trim().parse::<i32>() {
                return (millidegrees / 1000).max(0) as u32;
            }
        }
    }
    0
}

#[cfg(target_os = "linux")]
fn get_gpu_stats_linux() -> (u32, u32, String) {
    use elaina_core::infra::tool_discovery::find_command;
    if find_command("nvidia-smi").is_some() {
        if let Ok(output) = std::process::Command::new("nvidia-smi")
            .args([
                "--query-gpu=utilization.gpu,temperature.gpu,name",
                "--format=csv,noheader,nounits",
            ])
            .output()
        {
            if output.status.success() {
                let out_str = String::from_utf8_lossy(&output.stdout);
                let mut lines = out_str.lines();
                if let Some(line) = lines.next() {
                    let parts: Vec<&str> = line.split(',').map(|s| s.trim()).collect();
                    if parts.len() >= 2 {
                        let gpu_util = parts[0].parse::<u32>().unwrap_or(0);
                        let gpu_temp = parts[1].parse::<u32>().unwrap_or(0);
                        let gpu_name = parts.get(2).copied().unwrap_or("NVIDIA GPU").to_string();

                        let gpu_json = serde_json::json!([{
                            "name": gpu_name,
                            "kind": "dedicated",
                            "utilization": gpu_util,
                            "temperature": gpu_temp
                        }]);

                        return (gpu_util, gpu_temp, gpu_json.to_string());
                    }
                }
            }
        }
    }
    (0, 0, "[]".to_string())
}

#[cfg(any(target_os = "windows", test))]
const SYSTEM_STATS_FALLBACK: &str = "0|0|0";

#[cfg(any(target_os = "windows", test))]
async fn run_system_stats_collector<F>(collector: F) -> String
where
    F: FnOnce() -> String + Send + 'static,
{
    match tokio::task::spawn_blocking(collector).await {
        Ok(stats) => stats,
        Err(error) => {
            tracing::warn!("System stats collector task failed: {error}");
            SYSTEM_STATS_FALLBACK.to_string()
        }
    }
}

const CLICK_THROUGH_POLL_MS: u64 = 8;
const CLICK_THROUGH_PREWAKE_MAX_PX: f64 = 28.0;
const CLICK_THROUGH_IDLE_REFRESH_TICKS: u32 = 15;

fn compute_prewake_point(
    prev: Option<(f64, f64)>,
    current: (f64, f64),
    max_lead_px: f64,
) -> Option<(f64, f64)> {
    let prev = prev?;
    let dx = current.0 - prev.0;
    let dy = current.1 - prev.1;
    let dist = (dx * dx + dy * dy).sqrt();
    if !dist.is_finite() || dist < 0.5 || max_lead_px <= 0.0 {
        return None;
    }
    let projected = dist * 0.65;
    let scale = if projected > max_lead_px {
        max_lead_px / dist
    } else {
        0.65
    };
    Some((current.0 + dx * scale, current.1 + dy * scale))
}

#[cfg(target_os = "windows")]
fn collect_system_stats_windows() -> String {
    use std::collections::{HashMap, HashSet};
    use std::os::windows::process::CommandExt;
    use std::process::Command;
    use std::sync::Mutex;
    use windows_sys::Win32::Foundation::{CloseHandle, FILETIME};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::ProcessStatus::{
        K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
    };
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    use windows_sys::Win32::System::Threading::{
        GetCurrentProcess, GetCurrentProcessId, GetSystemTimes, OpenProcess,
        PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_VM_READ,
    };

    static PREV_CPU_TIMES: Mutex<Option<(u64, u64, u64)>> = Mutex::new(None);

    #[inline]
    fn filetime_to_u64(ft: FILETIME) -> u64 {
        ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64)
    }

    fn sample_system_times() -> Option<(u64, u64, u64)> {
        let mut idle = FILETIME {
            dwLowDateTime: 0,
            dwHighDateTime: 0,
        };
        let mut kernel = FILETIME {
            dwLowDateTime: 0,
            dwHighDateTime: 0,
        };
        let mut user = FILETIME {
            dwLowDateTime: 0,
            dwHighDateTime: 0,
        };
        let ok = unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) };
        if ok == 0 {
            None
        } else {
            Some((
                filetime_to_u64(idle),
                filetime_to_u64(kernel),
                filetime_to_u64(user),
            ))
        }
    }

    fn compute_cpu_usage(prev: (u64, u64, u64), curr: (u64, u64, u64)) -> f64 {
        let idle_delta = curr.0.saturating_sub(prev.0);
        let kernel_delta = curr.1.saturating_sub(prev.1);
        let user_delta = curr.2.saturating_sub(prev.2);
        let total = kernel_delta.saturating_add(user_delta);
        if total == 0 {
            return 0.0;
        }
        let busy = total.saturating_sub(idle_delta);
        ((busy as f64 / total as f64) * 100.0).clamp(0.0, 100.0)
    }

    // 1. CPU utilization via native Win32 GetSystemTimes delta.
    let cpu = {
        let mut guard = PREV_CPU_TIMES.lock().unwrap_or_else(|e| e.into_inner());
        let prev = match *guard {
            Some(prev) => Some(prev),
            None => {
                let first = sample_system_times();
                if first.is_some() {
                    std::thread::sleep(std::time::Duration::from_millis(60));
                }
                first
            }
        };
        let curr = sample_system_times();
        match (prev, curr) {
            (Some(p), Some(c)) => {
                *guard = Some(c);
                compute_cpu_usage(p, c)
            }
            (None, Some(c)) => {
                *guard = Some(c);
                0.0
            }
            _ => 0.0,
        }
    };

    // 2. Physical memory utilization via GlobalMemoryStatusEx.
    let mut mem_status: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
    mem_status.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
    let mem_percent = if unsafe { GlobalMemoryStatusEx(&mut mem_status) } != 0 {
        f64::from(mem_status.dwMemoryLoad)
    } else {
        0.0
    };

    // 3. Process tree WorkingSetSize (includes WebView2 subprocesses).
    let root_pid = unsafe { GetCurrentProcessId() };
    let mut tree_pids: HashSet<u32> = HashSet::new();
    tree_pids.insert(root_pid);

    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snapshot != -1isize as _ && !snapshot.is_null() {
        let mut children_map: HashMap<u32, Vec<u32>> = HashMap::new();
        let mut entry: PROCESSENTRY32W = unsafe { std::mem::zeroed() };
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        if unsafe { Process32FirstW(snapshot, &mut entry) } != 0 {
            loop {
                children_map
                    .entry(entry.th32ParentProcessID)
                    .or_default()
                    .push(entry.th32ProcessID);
                if unsafe { Process32NextW(snapshot, &mut entry) } == 0 {
                    break;
                }
            }
        }
        unsafe {
            CloseHandle(snapshot);
        }

        let mut stack = vec![root_pid];
        while let Some(pid) = stack.pop() {
            if let Some(children) = children_map.get(&pid) {
                for &child in children {
                    if tree_pids.insert(child) {
                        stack.push(child);
                    }
                }
            }
        }
    }

    let mut total_ws_bytes: usize = 0;
    for pid in tree_pids {
        let handle = if pid == root_pid {
            unsafe { GetCurrentProcess() }
        } else {
            unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ, 0, pid) }
        };
        if handle.is_null() {
            continue;
        }
        let mut pmc: PROCESS_MEMORY_COUNTERS = unsafe { std::mem::zeroed() };
        pmc.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
        if unsafe { K32GetProcessMemoryInfo(handle, &mut pmc, pmc.cb) } != 0 {
            total_ws_bytes = total_ws_bytes.saturating_add(pmc.WorkingSetSize);
        }
        if pid != root_pid {
            unsafe {
                CloseHandle(handle);
            }
        }
    }
    let app_mem_mb = (total_ws_bytes as f64) / (1024.0 * 1024.0);

    // 4. Optional NVIDIA telemetry (opt-in via ELAINA_ENABLE_NVIDIA_SMI=1).
    // Spawning `nvidia-smi.exe` every 5s wakes sleeping NVIDIA dGPUs out of D3cold on hybrid
    // laptops and adds ~40-150ms CPU overhead per poll; keep disabled by default.
    const CREATE_NO_WINDOW: u32 = 0x08000000;
    let mut gpu_util: u32 = 0;
    let mut gpu_temp: u32 = 0;
    let mut gpu_adapters: Vec<serde_json::Value> = Vec::new();
    let nvidia_smi_enabled = std::env::var("ELAINA_ENABLE_NVIDIA_SMI")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false);
    if nvidia_smi_enabled {
        if let Ok(output) = Command::new("nvidia-smi")
            .args([
                "--query-gpu=name,utilization.gpu,temperature.gpu",
                "--format=csv,noheader,nounits",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
        {
            if output.status.success() {
                let stdout = String::from_utf8_lossy(&output.stdout);
                for line in stdout.lines() {
                    let parts: Vec<&str> = line.split(',').map(|s| s.trim()).collect();
                    if parts.len() >= 3 {
                        let name = if parts[0].is_empty() {
                            "NVIDIA GPU"
                        } else {
                            parts[0]
                        };
                        let util = parts[1].parse::<u32>().unwrap_or(0);
                        let temp = parts[2].parse::<u32>().unwrap_or(0);
                        if gpu_adapters.is_empty() {
                            gpu_util = util;
                            gpu_temp = temp;
                        }
                        gpu_adapters.push(serde_json::json!({
                            "name": name,
                            "kind": "dedicated",
                            "utilization": util,
                            "temperature": temp,
                        }));
                    }
                }
            }
        }
    }

    let gpu_json = serde_json::to_string(&gpu_adapters).unwrap_or_else(|_| "[]".to_string());
    format!(
        "{:.1}|{:.1}|{:.0}|0|{}|{}|{}",
        cpu, mem_percent, app_mem_mb, gpu_util, gpu_temp, gpu_json
    )
}

#[cfg(test)]
mod system_stats_collector_tests {
    use super::{
        compute_prewake_point, is_window_effectively_visible, run_system_stats_collector,
        should_enable_tts_on_wake, should_prevent_exit_for_low_memory_sleep,
        CLICK_THROUGH_POLL_MS, CLICK_THROUGH_PREWAKE_MAX_PX, SYSTEM_STATS_FALLBACK,
    };
    use elaina_core::domain::life::time_awareness::TimePhase;

    #[tokio::test]
    async fn system_stats_collector_join_failure_uses_fallback() {
        let stats = run_system_stats_collector(|| panic!("collector failure")).await;
        assert_eq!(stats, SYSTEM_STATS_FALLBACK);
    }

    #[test]
    fn prewake_point_ignores_stationary_and_clamps_fast_motion() {
        assert_eq!(CLICK_THROUGH_POLL_MS, 8);
        assert_eq!(compute_prewake_point(None, (100.0, 100.0), CLICK_THROUGH_PREWAKE_MAX_PX), None);
        assert_eq!(
            compute_prewake_point(Some((100.0, 100.0)), (100.2, 100.1), CLICK_THROUGH_PREWAKE_MAX_PX),
            None
        );
        let projected =
            compute_prewake_point(Some((100.0, 100.0)), (120.0, 100.0), CLICK_THROUGH_PREWAKE_MAX_PX)
                .unwrap();
        assert!((projected.0 - 133.0).abs() < 1e-6);
        assert!((projected.1 - 100.0).abs() < 1e-6);

        let clamped =
            compute_prewake_point(Some((0.0, 0.0)), (100.0, 0.0), CLICK_THROUGH_PREWAKE_MAX_PX)
                .unwrap();
        assert!((clamped.0 - 128.0).abs() < 1e-6);
        assert!((clamped.1 - 0.0).abs() < 1e-6);
    }

    #[test]
    fn low_memory_sleep_exit_guard_and_minimized_visibility_contracts() {
        // Closing the last WebView during low-memory sleep (code: None) must prevent exit.
        assert!(should_prevent_exit_for_low_memory_sleep(None, true));
        // Explicit quit (code: Some(0)) must still exit even while sleeping.
        assert!(!should_prevent_exit_for_low_memory_sleep(Some(0), true));
        // Normal close when not sleeping must exit.
        assert!(!should_prevent_exit_for_low_memory_sleep(None, false));

        // Minimized Windows HWND still reports IsWindowVisible == true, so treat as hidden.
        assert!(is_window_effectively_visible(true, false));
        assert!(!is_window_effectively_visible(true, true));
        assert!(!is_window_effectively_visible(false, false));

        // Low-memory wake TTS restoration respects explicit disable sentinels while re-enabling active providers.
        assert!(should_enable_tts_on_wake("elaina-native"));
        assert!(should_enable_tts_on_wake("kokoro"));
        assert!(should_enable_tts_on_wake(""));
        assert!(!should_enable_tts_on_wake("none"));
        assert!(!should_enable_tts_on_wake("DISABLED"));
        assert!(!should_enable_tts_on_wake(" off "));

        // Tray left-click cooldown must reject 11ms double-clicks that tear down WebView2 on wake.
        assert!(super::should_accept_tray_sleep_toggle(
            0,
            10_000,
            super::TRAY_SLEEP_TOGGLE_COOLDOWN_MS
        ));
        assert!(!super::should_accept_tray_sleep_toggle(
            10_000,
            10_011,
            super::TRAY_SLEEP_TOGGLE_COOLDOWN_MS
        ));
        assert!(!super::should_accept_tray_sleep_toggle(
            10_000,
            11_199,
            super::TRAY_SLEEP_TOGGLE_COOLDOWN_MS
        ));
        assert!(super::should_accept_tray_sleep_toggle(
            10_000,
            11_200,
            super::TRAY_SLEEP_TOGGLE_COOLDOWN_MS
        ));
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn windows_native_system_stats_returns_seven_fields_without_powershell() {
        let stats = super::collect_system_stats_windows();
        let parts: Vec<&str> = stats.split('|').collect();
        assert_eq!(parts.len(), 7, "expected 7 pipe-separated fields, got: {stats}");
        assert!(parts[0].parse::<f64>().is_ok(), "cpu field invalid: {stats}");
        assert!(parts[1].parse::<f64>().is_ok(), "mem field invalid: {stats}");
        assert!(parts[2].parse::<f64>().is_ok(), "app_mem field invalid: {stats}");
        assert!(serde_json::from_str::<serde_json::Value>(parts[6]).is_ok());
    }
}

#[tauri::command]
async fn get_system_stats() -> std::result::Result<String, String> {
    #[cfg(target_os = "windows")]
    {
        return Ok(run_system_stats_collector(collect_system_stats_windows).await);
    }

    #[cfg(target_os = "linux")]
    {
        let cpu = get_cpu_usage_linux();
        let mem = get_mem_percent_linux();
        let app_mem = get_app_mem_mb_linux();
        let cpu_temp = get_cpu_temp_linux();
        let (gpu, gpu_temp, gpu_json) = get_gpu_stats_linux();

        return Ok(format!(
            "{}|{}|{}|{}|{}|{}|{}",
            cpu, mem, app_mem, cpu_temp, gpu, gpu_temp, gpu_json
        ));
    }

    #[cfg(all(not(target_os = "windows"), not(target_os = "linux")))]
    Ok("0|0|0|0|0|0|[]".to_string())
}

#[tauri::command]
fn quit_app(app: tauri::AppHandle) {
    app.state::<native_stage::NativeStageBridge>().shutdown();
    app.exit(0);
}

#[tauri::command]
fn get_my_label(window: tauri::WebviewWindow) -> String {
    window.label().to_string()
}

/// The application context. `generate_context!` embeds the whole frontend
/// bundle, so it expands only here; each call returns a fresh context.
pub fn app_context() -> tauri::Context<tauri::Wry> {
    tauri::generate_context!()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // The guard owns its COM worker until the desktop event loop exits.
    #[cfg(target_os = "windows")]
    let _audio_identity = audio_identity::start();
    #[cfg(not(target_os = "windows"))]
    tracing::debug!("Audio session identity uses the platform's native app identity");
    #[cfg(target_os = "windows")]
    configure_webview2_user_data_folder();

    let low_memory_boot = low_memory_sleep_requested();
    let mut tauri_context = app_context();
    if low_memory_boot {
        // A configured window is created before `setup` runs. Remove it from
        // the boot context so low-memory mode can initialize Lumos and the
        // tray without paying for WebView2; wake recreates the same window.
        tauri_context.config_mut().app.windows.clear();
    }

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
        .manage(Arc::new(sync_server::LanSyncServerManager::new()))
        .manage(Mutex::new(AppState {
            app_context: None,
            bootstrap_error: None,
            event_bus: forward_bus,
            window_manager: None,
            low_memory_sleeping: low_memory_boot,
        }))
        .manage(native_stage::NativeStageBridge::new())
        .on_window_event(|window, event| {
            if window.label() == "main" {
                match event {
                    tauri::WindowEvent::CloseRequested { api, .. } => {
                        let app_handle = window.app_handle().clone();
                        let wm = app_handle
                            .state::<ManagedAppState>()
                            .lock()
                            .ok()
                            .and_then(|s| s.window_manager.clone());
                        if let Some(wm) = wm {
                            if let Some(active_id) = wm.active_in_place_modal_id() {
                                api.prevent_close();
                                let close_handle = app_handle.clone();
                                let _ = close_handle.run_on_main_thread(move || {
                                    if let Err(err) = wm.close_window(&active_id) {
                                        tracing::warn!(
                                            modal = %active_id,
                                            "Failed to close in-place modal on CloseRequested: {err}"
                                        );
                                    }
                                });
                            }
                        }
                    }
                    tauri::WindowEvent::Destroyed => {
                        force_release_theater_audio_lease(window.app_handle());
                        let sleeping = window
                            .app_handle()
                            .state::<ManagedAppState>()
                            .lock()
                            .map(|s| s.low_memory_sleeping)
                            .unwrap_or(false);
                        if sleeping {
                            window
                                .app_handle()
                                .state::<native_stage::NativeStageBridge>()
                                .shutdown();
                        }
                    }
                    tauri::WindowEvent::Focused(true) => {
                        wake_companion_stage_if_idle(window.app_handle());
                    }
                    tauri::WindowEvent::Resized(_) => {
                        let app_handle = window.app_handle();
                        let modal_open = app_handle
                            .state::<ManagedAppState>()
                            .lock()
                            .ok()
                            .and_then(|s| {
                                s.window_manager
                                    .as_ref()
                                    .map(|wm| wm.is_in_place_modal_open())
                            })
                            .unwrap_or(false);
                        if modal_open {
                            if let Some(main) = app_handle.get_webview_window("main") {
                                let _ = window_manager::enforce_main_non_topmost_if_needed(
                                    app_handle,
                                    &main,
                                );
                            }
                        }
                    }
                    tauri::WindowEvent::Moved(_) => {
                        wake_companion_stage_if_idle(window.app_handle());
                    }
                    tauri::WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                        if scale_factor.is_finite() && *scale_factor > 0.0 {
                            // Never overwrite a live WebView2-reported `window.devicePixelRatio`
                            // with Win32 monitor `scale_factor` (they intentionally diverge on
                            // mixed-DPI multi-monitor expanded desktops); emit `companion-scale-changed`
                            // so the WebView immediately re-reports its true CSS pixel ratio.
                            if load_webview_css_pixel_ratio().is_none() {
                                set_webview_css_pixel_ratio(*scale_factor);
                            }
                            let app_handle = window.app_handle();
                            let _ = app_handle.emit_to(
                                "main",
                                "companion-scale-changed",
                                serde_json::json!({ "scaleFactor": *scale_factor }),
                            );
                            wake_companion_stage_if_idle(app_handle);
                        }
                    }
                    _ => {}
                }
            }
        })
        .setup(move |app| {
            let app_handle = app.handle().clone();

            // Separate writable user data from read-only bundled resources (installed/mobile safe).
            let app_data_dir = app.path().app_data_dir().ok();
            let resource_dir = app.path().resource_dir().ok();
            let runtime_paths = configure_runtime_paths(app_data_dir, resource_dir);
            if let Err(error) = seed_writable_defaults_from_resources() {
                tracing::warn!("Failed to seed default runtime assets into {:?}: {error}", runtime_paths.data_root);
            }
            tracing::info!(
                data_root = %runtime_paths.data_root.display(),
                resource_root = %runtime_paths.resource_root.display(),
                "Elaina runtime paths configured"
            );

            if let Err(error) = app
                .asset_protocol_scope()
                .allow_directory(get_project_root(), true)
            {
                tracing::warn!("Failed to register project asset scope: {error}");
            }
            let res_root = get_resource_root();
            if res_root != get_project_root() && res_root.exists() {
                if let Err(error) = app
                    .asset_protocol_scope()
                    .allow_directory(res_root, true)
                {
                    tracing::warn!("Failed to register resource asset scope: {error}");
                }
            }
            if let Ok(mut state) = app_handle.state::<ManagedAppState>().lock() {
                state.window_manager = Some(Arc::new(window_manager::WindowManager::new(
                    app_handle.clone(),
                )));
            }
            let wardrobe_preview_app = app_handle.clone();
            app_handle.listen("settings-wardrobe-preview", move |event| {
                let active = serde_json::from_str::<serde_json::Value>(event.payload())
                    .ok()
                    .and_then(|v| v.get("active").and_then(|b| b.as_bool()))
                    .unwrap_or(false);
                let wm = wardrobe_preview_app
                    .state::<ManagedAppState>()
                    .lock()
                    .ok()
                    .and_then(|s| s.window_manager.clone());
                if let Some(wm) = wm {
                    let preview_app = wardrobe_preview_app.clone();
                    let _ = preview_app.run_on_main_thread(move || {
                        wm.set_wardrobe_preview_active(active);
                    });
                }
            });

            if let Err(error) = setup_tray(app) {
                tracing::warn!("Failed to setup system tray: {error}. Proceeding without tray.");
                elaina_core::interface::platform::TRAY_ONLINE.store(false, std::sync::atomic::Ordering::SeqCst);
            } else {
                elaina_core::interface::platform::TRAY_ONLINE.store(true, std::sync::atomic::Ordering::SeqCst);
            }

            global_shortcuts::setup(app);
            companion_shortcuts::setup(app, show_or_recreate_main_window);

            // Bootstrap async
            tauri::async_runtime::spawn({
                let app_handle = app_handle.clone();
                let bootstrap_bus = bootstrap_bus.clone();
                async move {
                    tracing::info!("Starting Elaina runtime bootstrap");
                    match bootstrap(bootstrap_bus).await {
                        Ok(ctx) => {
                            let ctx = Arc::new(ctx);
                            let still_sleeping = app_handle
                                .state::<ManagedAppState>()
                                .lock()
                                .map(|s| s.low_memory_sleeping)
                                .unwrap_or(false);
                            if low_memory_sleep_requested() && still_sleeping {
                                ctx.dialogue_service.set_speech_streaming_enabled(false);
                                ctx.tts_service.set_enabled(false);
                                tracing::info!(
                                    "TTS disabled for the low-memory session; silent discovery remains active"
                                );
                            }
                            let state = app_handle.state::<ManagedAppState>();
                            if let Ok(mut s) = state.lock() {
                                s.app_context = Some(ctx.clone());
                            }
                            tracing::info!("Bootstrap complete");

                            // Narrative enrichment must not hold core readiness.
                            tauri::async_runtime::spawn({
                                let context = ctx.clone();
                                async move {
                                    organize_startup_offline_story(&context).await;
                                }
                            });

                            start_scheduler_loop(ctx.clone(), app_handle.clone());

                            // Auto-start PC embedded LAN/Tailscale sync server if previously enabled.
                            tauri::async_runtime::spawn({
                                let sync_runtime = ctx.runtime.clone();
                                let sync_app = app_handle.clone();
                                async move {
                                    let sync_cfg = sync_runtime
                                        .theater()
                                        .load_sync_config()
                                        .unwrap_or_default();
                                    if sync_cfg.lan_enabled {
                                        let mgr = sync_app
                                            .state::<Arc<sync_server::LanSyncServerManager>>()
                                            .inner()
                                            .clone();
                                        match mgr.reconcile_with_config(&sync_runtime, &sync_cfg).await {
                                            Ok(status) => {
                                                tracing::info!(
                                                    port = status.port,
                                                    urls = ?status.urls,
                                                    "Auto-started LAN Theater sync server"
                                                );
                                            }
                                            Err(err) => {
                                                tracing::warn!(
                                                    "Failed to auto-start LAN Theater sync server: {err}"
                                                );
                                            }
                                        }
                                    }
                                }
                            });

                            // Refresh provider model lists in the background.
                            // The Models and Providers settings surfaces read
                            // the same persisted catalog, so a stale list is
                            // corrected without blocking startup or the UI.
                            tauri::async_runtime::spawn({
                                let catalog_runtime = ctx.runtime.clone();
                                async move {
                                    catalog_runtime.refresh_model_catalog_in_background().await;
                                }
                            });

                            // Low-priority background pre-warm for Theater split catalog so the
                            // first click on 《妮可冒险谭》 hits hot RAM instead of cold-reading
                            // dozens of card/session JSON files on demand.
                            if !low_memory_sleep_requested() {
                                tauri::async_runtime::spawn({
                                    let theater_runtime = ctx.runtime.clone();
                                    async move {
                                        tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
                                        let started = std::time::Instant::now();
                                        match tokio::task::spawn_blocking(move || {
                                            theater_runtime.prewarm_theater_catalog()
                                        })
                                        .await
                                        {
                                            Ok(true) => {
                                                tracing::info!(
                                                    elapsed_ms = started.elapsed().as_millis() as u64,
                                                    "Pre-warmed Theater catalog in background"
                                                );
                                            }
                                            Ok(false) => {}
                                            Err(err) => {
                                                tracing::warn!(
                                                    "Background Theater catalog pre-warm failed: {err}"
                                                );
                                            }
                                        }
                                    }
                                });
                            }

                            let config = ctx.runtime.current_runtime_config();

                            // Handle Linux window modes on startup
                            if let Some(window) = app_handle.get_webview_window("main") {
                                let mode = if cfg!(target_os = "linux") {
                                    let env_mode = &config.companion.linux_window_mode;
                                    if env_mode == "normal_window" {
                                        "normal_window"
                                    } else if env_mode == "diagnostic_safe" {
                                        "diagnostic_safe"
                                    } else {
                                        // Default is desktop_overlay. Force degrade on Wayland.
                                        let is_wayland = std::env::var("XDG_SESSION_TYPE")
                                            .map(|v| v.to_lowercase() == "wayland")
                                            .unwrap_or(false)
                                            || std::env::var("WAYLAND_DISPLAY").is_ok();
                                        if is_wayland {
                                            tracing::info!("Wayland compositor detected: degrading desktop_overlay to normal_window");
                                            "normal_window"
                                        } else {
                                            "desktop_overlay"
                                        }
                                    }
                                } else {
                                    "desktop_overlay"
                                };

                                tracing::info!("Applying window properties for mode: {}", mode);
                                if mode == "normal_window" || mode == "diagnostic_safe" {
                                    let _ = window.set_decorations(true);
                                    let _ = window.set_skip_taskbar(false);
                                    window_manager::apply_main_topmost_policy(
                                        &app_handle,
                                        &window,
                                        false,
                                    );
                                    let _ = window.set_shadow(true);
                                } else {
                                    let _ = window.set_decorations(false);
                                    let _ = window.set_skip_taskbar(true);
                                    window_manager::apply_main_topmost_policy(
                                        &app_handle,
                                        &window,
                                        config.companion.always_on_top,
                                    );
                                    let _ = window.set_shadow(false);
                                }
                            }

                            // Keep the Web control shell interactive while
                            // transparent empty space remains click-through (120Hz lock-free polling + pre-wake).
                            #[cfg(target_os = "windows")]
                            fn read_window_client_rect(
                                window: &tauri::WebviewWindow,
                            ) -> Option<((i32, i32), (u32, u32))> {
                                #[repr(C)]
                                struct RECT {
                                    left: i32,
                                    top: i32,
                                    right: i32,
                                    bottom: i32,
                                }
                                #[repr(C)]
                                struct POINT {
                                    x: i32,
                                    y: i32,
                                }
                                #[link(name = "user32")]
                                extern "system" {
                                    fn GetClientRect(hwnd: isize, lp_rect: *mut RECT) -> i32;
                                    fn ClientToScreen(hwnd: isize, lp_point: *mut POINT) -> i32;
                                }
                                let hwnd = window.hwnd().ok()?.0 as isize;
                                let mut rect = RECT {
                                    left: 0,
                                    top: 0,
                                    right: 0,
                                    bottom: 0,
                                };
                                let mut origin = POINT { x: 0, y: 0 };
                                unsafe {
                                    if GetClientRect(hwnd, &mut rect) == 0
                                        || ClientToScreen(hwnd, &mut origin) == 0
                                    {
                                        return None;
                                    }
                                }
                                let width = (rect.right - rect.left).max(0) as u32;
                                let height = (rect.bottom - rect.top).max(0) as u32;
                                Some(((origin.x, origin.y), (width, height)))
                            }

                            #[cfg(not(target_os = "windows"))]
                            fn read_window_client_rect(
                                window: &tauri::WebviewWindow,
                            ) -> Option<((i32, i32), (u32, u32))> {
                                let pos = window.inner_position().ok()?;
                                let size = window.inner_size().ok()?;
                                Some(((pos.x, pos.y), (size.width, size.height)))
                            }

                            let app_handle_for_loop = app_handle.clone();
                            tauri::async_runtime::spawn(async move {
                                let mut capture = pointer_capture::PointerCaptureLatch::default();
                                let mut last_cursor_pos: Option<(i32, i32)> = None;
                                let mut last_rel_point: Option<(f64, f64)> = None;
                                let mut last_button_down: Option<bool> = None;
                                let mut last_ignore: Option<bool> = None;
                                let mut idle_ticks: u32 = 0;
                                let mut still_ticks: u32 = 0;
                                let mut cached_hit_sources: Option<
                                    Vec<Arc<dyn elaina_core::interface::renderer::HitTestSource>>,
                                > = None;
                                let mut cached_scale_factor: Option<f64> = None;
                                let mut cached_wm: Option<std::sync::Arc<crate::window_manager::WindowManager>> =
                                    None;
                                let mut was_in_place_modal = false;
                                let mut last_companion_topmost_check = std::time::Instant::now();

                                loop {
                                    let Some(window) =
                                        app_handle_for_loop.get_webview_window("main")
                                    else {
                                        last_cursor_pos = None;
                                        last_rel_point = None;
                                        last_ignore = None;
                                        cached_scale_factor = None;
                                        idle_ticks = 0;
                                        still_ticks = 0;
                                        tokio::time::sleep(std::time::Duration::from_millis(250))
                                            .await;
                                        continue;
                                    };
                                    if cached_wm.is_none() {
                                        cached_wm = app_handle_for_loop
                                            .state::<ManagedAppState>()
                                            .lock()
                                            .ok()
                                            .and_then(|s| s.window_manager.clone());
                                    }
                                    let in_place_modal_open = cached_wm
                                        .as_ref()
                                        .is_some_and(|wm| wm.is_in_place_modal_open());
                                    if in_place_modal_open {
                                        was_in_place_modal = true;
                                        if last_ignore != Some(false) {
                                            let _ = window.set_ignore_cursor_events(false);
                                            last_ignore = Some(false);
                                        }
                                        let _ = crate::window_manager::enforce_main_non_topmost_if_needed(
                                            &app_handle_for_loop,
                                            &window,
                                        );
                                        last_cursor_pos = None;
                                        last_rel_point = None;
                                        capture = pointer_capture::PointerCaptureLatch::default();
                                        still_ticks = 0;
                                        tokio::time::sleep(std::time::Duration::from_millis(100))
                                            .await;
                                        continue;
                                    }
                                    if was_in_place_modal {
                                        was_in_place_modal = false;
                                        last_ignore = None;
                                        last_cursor_pos = None;
                                        last_rel_point = None;
                                        capture = pointer_capture::PointerCaptureLatch::default();
                                        still_ticks = 0;
                                    }
                                    if !window.is_visible().unwrap_or(true)
                                        || window.is_minimized().unwrap_or(false)
                                    {
                                        last_cursor_pos = None;
                                        last_rel_point = None;
                                        last_ignore = None;
                                        capture = pointer_capture::PointerCaptureLatch::default();
                                        still_ticks = 0;
                                        tokio::time::sleep(std::time::Duration::from_millis(120))
                                            .await;
                                        continue;
                                    }
                                    // Self-heal Win32 WS_EX_TOPMOST in Companion desktop_overlay mode:
                                    // Windows 10/11 can demote a frameless maximized overlay out of the
                                    // topmost band on maximize/shell transitions, which allows other
                                    // windows to sandwich between `main` and `ElainaEmbeddedD3D11Stage`.
                                    if last_companion_topmost_check.elapsed()
                                        >= std::time::Duration::from_millis(500)
                                    {
                                        last_companion_topmost_check = std::time::Instant::now();
                                        if window_manager::companion_topmost_reconcile_target(
                                            &app_handle_for_loop,
                                        ) == Some(true)
                                            && window_manager::is_win32_topmost(&window)
                                                == Some(false)
                                        {
                                            tracing::info!(
                                                "Re-asserting lost Win32 WS_EX_TOPMOST on companion main window and waking native stage"
                                            );
                                            window_manager::apply_main_topmost_policy(
                                                &app_handle_for_loop,
                                                &window,
                                                true,
                                            );
                                            app_handle_for_loop
                                                .state::<native_stage::NativeStageBridge>()
                                                .wake();
                                        }
                                    }
                                    // (32ms) after ~300ms of pointer stillness to cut idle wakeups.
                                    let poll_ms = if still_ticks >= 38 {
                                        32
                                    } else {
                                        CLICK_THROUGH_POLL_MS
                                    };
                                    tokio::time::sleep(std::time::Duration::from_millis(poll_ms))
                                        .await;

                                    let (cx, cy) =
                                        match crate::commands::window::read_global_cursor_position()
                                        {
                                            Ok(pos) => pos,
                                            Err(_) => continue,
                                        };
                                    let primary_down = pointer_capture::primary_button_down();
                                    let cursor_moved = last_cursor_pos != Some((cx, cy));
                                    let button_changed = last_button_down != primary_down;

                                    if !cursor_moved && !button_changed {
                                        still_ticks = still_ticks.saturating_add(1);
                                        if idle_ticks < CLICK_THROUGH_IDLE_REFRESH_TICKS {
                                            idle_ticks += 1;
                                            continue;
                                        }
                                    } else {
                                        still_ticks = 0;
                                    }
                                    idle_ticks = 0;
                                    last_cursor_pos = Some((cx, cy));
                                    last_button_down = primary_down;
                                    if cached_hit_sources.is_none() {
                                        if let Ok(s) =
                                            app_handle_for_loop.state::<ManagedAppState>().lock()
                                        {
                                            if let Some(ctx) = &s.app_context {
                                                cached_hit_sources =
                                                    Some(ctx.hit_test_sources.clone());
                                            }
                                        }
                                    }
                                    if let Some(ratio) = load_webview_css_pixel_ratio() {
                                        cached_scale_factor = Some(ratio);
                                    }

                                    let ((client_x, client_y), (client_w, client_h)) =
                                        match read_window_client_rect(&window) {
                                            Some(rect) => rect,
                                            None => continue,
                                        };
                                    if cached_scale_factor.is_none() {
                                        cached_scale_factor = window.scale_factor().ok();
                                    }
                                    let scale_factor = cached_scale_factor.unwrap_or(1.0);

                                    let inside = client_w > 0
                                        && client_h > 0
                                        && cx >= client_x
                                        && cx <= client_x + client_w as i32
                                        && cy >= client_y
                                        && cy <= client_y + client_h as i32;
                                    // Settings and Theater now morph in-place inside `main`, so only
                                    // auxiliary separate modal `provider_setup` needs overlap checking.
                                    let cursor_over_modal = cached_wm
                                        .as_ref()
                                        .is_none_or(|wm| !wm.is_cloaked("provider_setup"))
                                        && app_handle_for_loop
                                            .get_webview_window("provider_setup")
                                            .filter(|w| w.is_visible().unwrap_or(false))
                                            .and_then(|w| read_window_client_rect(&w))
                                            .is_some_and(|((mx, my), (mw, mh))| {
                                                mw > 0
                                                    && mh > 0
                                                    && cx >= mx
                                                    && cx <= mx + mw as i32
                                                    && cy >= my
                                                    && cy <= my + mh as i32
                                            });
                                    let mut hit = false;
                                    if inside && !cursor_over_modal {
                                        let point = pointer_capture::css_pointer(
                                            (cx, cy),
                                            (client_x, client_y),
                                            scale_factor,
                                        );
                                        let prewake_point = if primary_down != Some(true) {
                                            compute_prewake_point(
                                                last_rel_point,
                                                (point.x, point.y),
                                                CLICK_THROUGH_PREWAKE_MAX_PX,
                                            )
                                            .map(|(px, py)| {
                                                elaina_core::interface::renderer::Point {
                                                    x: px,
                                                    y: py,
                                                }
                                            })
                                        } else {
                                            None
                                        };
                                        last_rel_point = Some((point.x, point.y));

                                        if let Some(sources) = &cached_hit_sources {
                                            for hit_source in sources {
                                                if hit_source.hit_test(point).is_some()
                                                    || prewake_point.is_some_and(|pw| {
                                                        hit_source.hit_test(pw).is_some()
                                                    })
                                                {
                                                    hit = true;
                                                    break;
                                                }
                                            }
                                        }
                                        if !hit
                                            && app_handle_for_loop
                                                .state::<native_stage::NativeStageBridge>()
                                                .hit_test_screen_point(cx, cy)
                                        {
                                            hit = true;
                                        }
                                    } else {
                                        last_rel_point = None;
                                    }
                                    let interactive = capture.update(hit, primary_down);
                                    let should_ignore = !interactive;
                                    if last_ignore != Some(should_ignore) {
                                        if window.set_ignore_cursor_events(should_ignore).is_ok() {
                                            if last_ignore == Some(false) && should_ignore {
                                                let _ = window.emit("companion-pointer-left", ());
                                            }
                                            last_ignore = Some(should_ignore);
                                        }
                                    }
                                }
                            });

                            if low_memory_sleep_requested() {
                                let still_sleeping = app_handle
                                    .state::<ManagedAppState>()
                                    .lock()
                                    .map(|s| s.low_memory_sleeping)
                                    .unwrap_or(false);
                                if still_sleeping {
                                    enter_low_memory_sleep(&app_handle);
                                }
                            }
                        }
                        Err(e) => {
                            tracing::error!("Bootstrap failed: {}", e);
                            if let Ok(mut state) = app_handle.state::<ManagedAppState>().lock() {
                                state.bootstrap_error = Some(e.to_string());
                            }
                        }
                    }
                }
            });

            // Event forwarding
            let mut event_rx = event_bus.subscribe();
            tauri::async_runtime::spawn(async move {
                loop {
                    let event = match event_rx.recv().await {
                        Ok(e) => e,
                        Err(broadcast::error::RecvError::Lagged(n)) => {
                            tracing::warn!("EventBus lagged by {} events", n);
                            continue;
                        }
                        Err(broadcast::error::RecvError::Closed) => break,
                    };

                    // Forward only the unified object-event & semantic-event streams directly
                    // as typed JSON payloads (no duplicate legacy channels or double JSON encoding).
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

            #[cfg(debug_assertions)]
            {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.set_shadow(false);
                    // DevTools are opt-in. Opening them on every debug launch
                    // spawns an extra WebView2 renderer, so a daily debug run
                    // paid for a panel nobody was looking at.
                    if devtools_requested() {
                        let _ = window.open_devtools();
                        tracing::info!("DevTools opened (--devtools / ELAINA_DEVTOOLS=1)");
                    }
                }
            }
            #[cfg(not(debug_assertions))]
            {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.set_shadow(false);
                }
            }

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            quit_app,
            get_my_label,
            commands::protocol::dispatch_app_command,
            commands::protocol::prewarm_tts,
            commands::status::get_registered_objects,
            commands::status::get_registered_capabilities,
            commands::status::get_registered_providers,
            get_system_stats,
            memory_release::release_memory,
            native_stage::native_mascot_stage_sync,
            native_stage::native_mascot_stage_hide,
            completion_bubble::notify_theater_turn_ready,
            commands::window::migrate_companion_to_monitor,
            sandbox_protocol::sandbox_proxy_cache_stats,
            sandbox_protocol::sandbox_purge_proxy_cache,
        ])
        .build(tauri_context)
        .expect("error while building tauri application")
        .run(|app_handle, event| match event {
            tauri::RunEvent::ExitRequested { api, code, .. } => {
                let sleeping = app_handle
                    .state::<ManagedAppState>()
                    .lock()
                    .map(|s| s.low_memory_sleeping)
                    .unwrap_or(false);
                if should_prevent_exit_for_low_memory_sleep(code, sleeping) {
                    api.prevent_exit();
                    return;
                }
                let runtime_opt = app_handle
                    .state::<ManagedAppState>()
                    .lock()
                    .ok()
                    .and_then(|s| s.app_context.as_ref().map(|ctx| ctx.runtime.clone()));
                if let Some(runtime) = runtime_opt {
                    runtime.stop_colab_on_app_exit();
                }
            }
            tauri::RunEvent::Exit => {
                if let Some(sync_mgr) =
                    app_handle.try_state::<Arc<sync_server::LanSyncServerManager>>()
                {
                    sync_mgr.stop();
                }
                app_handle.state::<native_stage::NativeStageBridge>().shutdown();
                completion_bubble::shutdown_completion_bubble();
                let runtime_opt = app_handle
                    .state::<ManagedAppState>()
                    .lock()
                    .ok()
                    .and_then(|s| s.app_context.as_ref().map(|ctx| ctx.runtime.clone()));
                if let Some(runtime) = runtime_opt {
                    runtime.stop_colab_on_app_exit();
                }
            }
            _ => {}
        });
}

#[cfg(all(debug_assertions, target_os = "windows"))]
pub fn run_audio_identity_smoke() -> i32 {
    audio_identity::smoke::run()
}

#[cfg(target_os = "windows")]
fn resolve_pre_setup_webview2_root() -> std::path::PathBuf {
    let cwd = std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."));
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(std::path::Path::to_path_buf));
    let env_override = std::env::var_os("ELAINA_ROOT")
        .filter(|value| !value.is_empty())
        .map(std::path::PathBuf::from);
    // Match Tauri v2's Windows `app_data_dir()` (`%APPDATA%\com.elaina.rust`) so installed
    // builds do not fall back to `cwd` before `.setup()` runs `configure_runtime_paths`.
    let installed_app_data = std::env::var_os("APPDATA")
        .or_else(|| std::env::var_os("LOCALAPPDATA"))
        .filter(|value| !value.is_empty())
        .map(|base| std::path::PathBuf::from(base).join("com.elaina.rust"));
    elaina_core::infra::loader::paths::resolve_runtime_paths(
        &cwd,
        exe_dir.as_deref(),
        env_override,
        installed_app_data,
        None,
    )
    .data_root
}

#[cfg(target_os = "windows")]
fn configure_webview2_user_data_folder() {
    if std::env::var_os("WEBVIEW2_USER_DATA_FOLDER").is_some() {
        return;
    }

    let root = resolve_pre_setup_webview2_root();
    let primary_dir = root.join("Data").join("Runtime").join("WebView2").join("main");
    let profile_dir = if std::fs::create_dir_all(&primary_dir).is_ok() {
        primary_dir
    } else if let Some(local_app_data) = std::env::var_os("LOCALAPPDATA") {
        let fallback = std::path::PathBuf::from(local_app_data)
            .join("com.elaina.rust")
            .join("WebView2")
            .join("main");
        if let Err(error) = std::fs::create_dir_all(&fallback) {
            tracing::warn!(
                "Failed to prepare fallback WebView2 user data folder {:?}: {error}",
                fallback
            );
            return;
        }
        fallback
    } else {
        tracing::warn!(
            "Failed to prepare isolated WebView2 user data folder {:?}",
            primary_dir
        );
        return;
    };

    std::env::set_var("WEBVIEW2_USER_DATA_FOLDER", &profile_dir);
    tracing::info!("Using isolated WebView2 user data folder {:?}", profile_dir);
}

fn setup_tray(app: &tauri::App) -> tauri::Result<()> {
    let show_item = MenuItem::with_id(app, "show", "显示", true, None::<&str>)?;
    let sleep_item = MenuItem::with_id(app, "sleep", "低内存休眠", true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, "quit", "退出", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show_item, &sleep_item, &quit_item])?;
    let icon = app
        .default_window_icon()
        .cloned()
        .ok_or_else(|| tauri::Error::AssetNotFound("default window icon".into()))?;

    TrayIconBuilder::with_id(ELAINA_TRAY_ID)
        .tooltip("Elaina")
        .icon(icon)
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => show_or_recreate_main_window(app),
            "sleep" => enter_low_memory_sleep(app),
            "quit" => {
                app.state::<native_stage::NativeStageBridge>().shutdown();
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                if !try_accept_tray_sleep_toggle() {
                    return;
                }
                let app = tray.app_handle();
                if let Some(window) = app.get_webview_window("main") {
                    let visible = is_window_effectively_visible(
                        window.is_visible().unwrap_or(false),
                        window.is_minimized().unwrap_or(false),
                    );
                    if visible {
                        enter_low_memory_sleep(app);
                    } else {
                        show_or_recreate_main_window(app);
                    }
                } else {
                    show_or_recreate_main_window(app);
                }
            }
        })
        .build(app)?;

    Ok(())
}

#[cfg(all(debug_assertions, target_os = "windows"))]
pub fn run_shortcut_smoke() -> i32 { global_shortcuts::smoke() }
