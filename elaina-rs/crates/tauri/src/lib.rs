use std::sync::{Arc, Mutex};

use elaina_core::infra::loader::bootstrap::bootstrap;
use elaina_core::infra::loader::bootstrap::AppContext;
use elaina_core::infra::loader::paths::get_project_root;
use elaina_core::interface::bus::EventBus;
use elaina_core::interface::event_types::AppEvent;
use elaina_core::runtime::AppRuntime;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::Emitter;
use tauri::Manager;
use tokio::sync::broadcast;

mod commands;
#[cfg(target_os = "windows")]
mod audio_identity;
#[cfg(all(debug_assertions, target_os = "windows"))]
mod settings_window_smoke;
mod memory_release;
pub mod mobile_server;
pub mod window_manager;

pub struct AppState {
    pub app_context: Option<Arc<AppContext>>,
    pub event_bus: EventBus,
    pub window_manager: Option<Arc<window_manager::WindowManager>>,
    pub last_pointer_position: Option<(i32, i32)>,
    pub last_user_activity_at: std::time::Instant,
    pub low_memory_sleeping: bool,
}

pub type ManagedAppState = Mutex<AppState>;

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
    tracing::info!("Contextual offline travel story organized");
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

fn parse_main_window_size(value: &str) -> (f64, f64) {
    value
        .split_once('x')
        .and_then(|(width, height)| {
            Some((
                width.trim().parse::<f64>().ok()?,
                height.trim().parse::<f64>().ok()?,
            ))
        })
        .filter(|(width, height)| *width >= 320.0 && *height >= 320.0)
        .unwrap_or((850.0, 650.0))
}

fn show_or_recreate_main_window(app_handle: &tauri::AppHandle) {
    if let Some(window) = app_handle.get_webview_window("main") {
        let _ = window.show();
        let _ = window.set_focus();
        if let Ok(mut state) = app_handle.state::<ManagedAppState>().lock() {
            state.low_memory_sleeping = false;
        }
        set_tray_tooltip(app_handle, "Elaina");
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
    let (width, height) = config
        .as_ref()
        .map(|config| parse_main_window_size(&config.companion.window_size))
        .unwrap_or((850.0, 650.0));
    let always_on_top = config
        .as_ref()
        .map(|config| config.companion.always_on_top)
        .unwrap_or(true);
    let descriptor = window_manager::WindowDescriptor {
        id: "main".into(),
        title: "Elaina - イレイナ (Rust)".into(),
        url: "index.html".into(),
        width,
        height,
        min_width: None,
        min_height: None,
        resizable: true,
        transparent: true,
        decorations: false,
        always_on_top,
    };
    if let Err(error) = window_manager.open_window(descriptor) {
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
        let _ = window.set_ignore_cursor_events(true);
    }
    set_tray_tooltip(app_handle, "Elaina");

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
    let (window_manager, app_context) = {
        let state = app_handle.state::<ManagedAppState>();
        let Ok(mut state) = state.lock() else {
            return;
        };
        state.low_memory_sleeping = true;
        (state.window_manager.clone(), state.app_context.clone())
    };
    if let Some(window_manager) = window_manager {
        window_manager.close_all_windows();
    }
    if let Some(window) = app_handle.get_webview_window("main") {
        let _ = window.close();
    }
    set_tray_tooltip(app_handle, "Elaina（低内存休眠中）");
    tracing::info!("Entered low-memory sleep; WebViews closed and Lumos runtime retained");

    if let Some(context) = app_context {
        tauri::async_runtime::spawn(async move {
            context.process_supervisor.stop_all().await;
        });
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

fn low_memory_discovery_ready(runtime: &AppRuntime) -> bool {
    runtime
        .lumos
        .read()
        .map(|engine| {
            low_memory_discovery_state_ready(
                engine.state.energy.level,
                engine.state.time_context.phase,
            )
        })
        .unwrap_or(false)
}

fn low_memory_discovery_state_ready(
    energy_level: f64,
    phase: elaina_core::domain::life::time_awareness::TimePhase,
) -> bool {
    energy_level > 0.35
        && !matches!(
            phase,
            elaina_core::domain::life::time_awareness::TimePhase::Night
        )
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

            let idle_minutes = app_handle
                .state::<ManagedAppState>()
                .lock()
                .ok()
                .map(|state| state.last_user_activity_at.elapsed().as_secs() / 60)
                .unwrap_or(0);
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
                .map(|mode| *mode == elaina_core::service::proactive_os::ProactiveModeId::Companion)
                .unwrap_or(false);
            let decision = if idle_due
                && companion_mode
                && !sleeping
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
            let current_idle_minutes = app_handle
                .state::<ManagedAppState>()
                .lock()
                .ok()
                .map(|state| state.last_user_activity_at.elapsed().as_secs() / 60)
                .unwrap_or(0);
            let decision = if current_idle_minutes >= 30 {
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

            if (sleeping || idle_minutes >= 30) && low_memory_discovery_ready(&runtime) {
                match context
                    .autonomous_discovery_service
                    .discover_if_due()
                    .await
                {
                    Ok(
                        elaina_core::service::agent::autonomous_discovery::DiscoveryOutcome::Learned {
                            title,
                            source_url,
                        },
                    ) => {
                        let short_title: String = title.chars().take(36).collect();
                        set_tray_tooltip(
                            &app_handle,
                            &format!("Elaina 刚了解到：{short_title}（点击唤醒）"),
                        );
                        tracing::info!(title, source_url, "Low-memory autonomous discovery stored");
                    }
                    Ok(
                        elaina_core::service::agent::autonomous_discovery::DiscoveryOutcome::Degraded {
                            reason,
                        },
                    ) => {
                        tracing::warn!(reason, "Low-memory autonomous discovery is degraded");
                    }
                    Ok(
                        elaina_core::service::agent::autonomous_discovery::DiscoveryOutcome::NotDue,
                    ) => {}
                    Err(error) => {
                        tracing::warn!("Low-memory autonomous discovery failed: {error}");
                    }
                }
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
    use elaina_core::infra::coding_agent::tool_discovery::find_command;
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

#[cfg(target_os = "windows")]
fn collect_system_stats_windows() -> String {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    let script = r#"
            $cpuCounter = Get-Counter '\Processor Information(_Total)\% Processor Utility' -ErrorAction SilentlyContinue;
            if ($cpuCounter) {
                $cpu = [Math]::Round($cpuCounter.CounterSamples[0].CookedValue);
                if ($cpu -gt 100) { $cpu = 100 }
            } else {
                $cpu = (Get-CimInstance Win32_Processor).LoadPercentage;
                if ($cpu -eq $null) { $cpu = 0 }
            }
            $os = Get-CimInstance Win32_OperatingSystem;
            $memTotal = $os.TotalVisibleMemorySize;
            $memFree = $os.FreePhysicalMemory;
            $memPercent = [Math]::Round((($memTotal - $memFree) / $memTotal) * 100);
            $appMemBytes = (Get-Process -Name "elaina-tauri" -ErrorAction SilentlyContinue | Measure-Object -Property WorkingSet64 -Sum).Sum;
            if ($appMemBytes -eq $null) { $appMemBytes = 0 }
            $appMemMB = [Math]::Round($appMemBytes / 1MB);
            
            $cpuTemp = 0;
            $thermal = Get-CimInstance -ClassName Win32_PerfFormattedData_Counters_ThermalZoneInformation -ErrorAction SilentlyContinue;
            if ($thermal) {
                $first = $thermal | Select-Object -First 1;
                $cpuTemp = $first.Temperature - 273;
                if ($cpuTemp -lt 0 -or $cpuTemp -gt 150) { $cpuTemp = 0 }
            }
            
            $gpu = 0;
            $gpuTemp = 0;
            $gpuAdapters = @();
            $videoControllers = @(Get-CimInstance Win32_VideoController -ErrorAction SilentlyContinue);
            if (Get-Command nvidia-smi -ErrorAction SilentlyContinue) {
                $gpuStats = nvidia-smi --query-gpu=utilization.gpu,temperature.gpu --format=csv,noheader,nounits 2>$null;
                if ($gpuStats) {
                    $parts = $gpuStats.Split(",");
                    if ($parts.Length -eq 2) {
                        $gpu = [int]($parts[0].Trim());
                        $gpuTemp = [int]($parts[1].Trim());
                    }
                }
            }
            foreach ($controller in $videoControllers) {
                $name = [string]$controller.Name;
                if ([string]::IsNullOrWhiteSpace($name)) { continue }
                $kind = "unknown";
                if ($name -match "Intel|Iris|UHD|Radeon\(TM\) Graphics|AMD Radeon Graphics") { $kind = "integrated" }
                if ($name -match "NVIDIA|GeForce|RTX|GTX|Quadro|Radeon RX|Arc") { $kind = "dedicated" }
                $util = 0;
                $temp = 0;
                if ($name -match "NVIDIA" -and $gpu -gt 0) {
                    $util = $gpu;
                    $temp = $gpuTemp;
                }
                $gpuAdapters += [PSCustomObject]@{
                    name = $name;
                    kind = $kind;
                    utilization = $util;
                    temperature = $temp;
                };
            }
            if ($gpuAdapters.Count -eq 0 -and ($gpu -gt 0 -or $gpuTemp -gt 0)) {
                $gpuAdapters += [PSCustomObject]@{
                    name = "NVIDIA GPU";
                    kind = "dedicated";
                    utilization = $gpu;
                    temperature = $gpuTemp;
                };
            }
            $gpuJson = ($gpuAdapters | ConvertTo-Json -Compress);
            if ([string]::IsNullOrWhiteSpace($gpuJson)) { $gpuJson = "[]" }
            Write-Output "$cpu|$memPercent|$appMemMB|$cpuTemp|$gpu|$gpuTemp|$gpuJson"
        "#;

    let mut cmd = Command::new("powershell");
    cmd.args(["-NoProfile", "-Command", script]);

    const CREATE_NO_WINDOW: u32 = 0x08000000;
    cmd.creation_flags(CREATE_NO_WINDOW);

    if let Ok(output) = cmd.output() {
        if output.status.success() {
            let out_str = String::from_utf8_lossy(&output.stdout);
            let trimmed = out_str.trim().to_string();
            if !trimmed.is_empty() {
                return trimmed;
            }
        }
    }
    SYSTEM_STATS_FALLBACK.to_string()
}

#[cfg(test)]
mod system_stats_collector_tests {
    use super::{
        low_memory_discovery_state_ready, parse_main_window_size, run_system_stats_collector,
        SYSTEM_STATS_FALLBACK,
    };
    use elaina_core::domain::life::time_awareness::TimePhase;

    #[test]
    fn main_window_size_parser_rejects_invalid_or_tiny_values() {
        assert_eq!(parse_main_window_size("850x650"), (850.0, 650.0));
        assert_eq!(parse_main_window_size("invalid"), (850.0, 650.0));
        assert_eq!(parse_main_window_size("100x100"), (850.0, 650.0));
    }

    #[test]
    fn low_memory_discovery_respects_energy_and_night_rest() {
        assert!(low_memory_discovery_state_ready(0.36, TimePhase::Morning));
        assert!(!low_memory_discovery_state_ready(
            0.35,
            TimePhase::Afternoon
        ));
        assert!(!low_memory_discovery_state_ready(1.0, TimePhase::Night));
    }

    #[tokio::test]
    async fn system_stats_collector_preserves_result() {
        let stats = run_system_stats_collector(|| "1|2|3|4|5|6|[]".to_string()).await;
        assert_eq!(stats, "1|2|3|4|5|6|[]");
    }

    #[tokio::test(flavor = "current_thread")]
    async fn system_stats_collector_runs_off_the_async_runtime_thread() {
        let runtime_thread = std::thread::current().id();
        let execution_thread = run_system_stats_collector(move || {
            if std::thread::current().id() == runtime_thread {
                "runtime"
            } else {
                "blocking"
            }
            .to_string()
        })
        .await;

        assert_eq!(execution_thread, "blocking");
    }

    #[tokio::test]
    async fn system_stats_collector_join_failure_uses_fallback() {
        let stats = run_system_stats_collector(|| panic!("collector failure")).await;
        assert_eq!(stats, SYSTEM_STATS_FALLBACK);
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
    app.exit(0);
}

#[tauri::command]
fn get_my_label(window: tauri::WebviewWindow) -> String {
    window.label().to_string()
}

#[tauri::command]
async fn open_window_cmd(
    _app: tauri::AppHandle,
    state: tauri::State<'_, ManagedAppState>,
    descriptor_json: String,
) -> Result<(), String> {
    let descriptor: crate::window_manager::WindowDescriptor =
        serde_json::from_str(&descriptor_json).map_err(|e| e.to_string())?;
    let wm = {
        let lock = state.lock().map_err(|e| e.to_string())?;
        lock.window_manager.clone()
    };
    if let Some(wm) = wm {
        wm.open_window(descriptor).map_err(|e| e.to_string())
    } else {
        Err("Window manager not initialized".to_string())
    }
}

#[tauri::command]
async fn close_window_cmd(
    _app: tauri::AppHandle,
    state: tauri::State<'_, ManagedAppState>,
    id: String,
) -> Result<(), String> {
    let wm = {
        let lock = state.lock().map_err(|e| e.to_string())?;
        lock.window_manager.clone()
    };
    if let Some(wm) = wm {
        wm.close_window(&id).map_err(|e| e.to_string())
    } else {
        Err("Window manager not initialized".to_string())
    }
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
    let mut tauri_context = tauri::generate_context!();
    if low_memory_boot {
        // A configured window is created before `setup` runs. Remove it from
        // the boot context so low-memory mode can initialize Lumos and the
        // tray without paying for WebView2; wake recreates the same window.
        tauri_context.config_mut().app.windows.clear();
    }

    let (event_bus, _rx) = EventBus::new(1024);

    let bootstrap_bus = event_bus.clone();
    let forward_bus = event_bus.clone();

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .manage(Mutex::new(AppState {
            app_context: None,
            event_bus: forward_bus,
            window_manager: None,
            last_pointer_position: None,
            last_user_activity_at: std::time::Instant::now(),
            low_memory_sleeping: false,
        }))
        .setup(move |app| {
            tracing::info!("Tauri setup entered");
            let app_handle = app.handle().clone();

            if let Err(error) = app
                .asset_protocol_scope()
                .allow_directory(get_project_root(), true)
            {
                tracing::warn!("Failed to register project asset scope: {error}");
            }

            if let Ok(mut state) = app_handle.state::<ManagedAppState>().lock() {
                state.window_manager = Some(Arc::new(window_manager::WindowManager::new(
                    app_handle.clone(),
                )));
            }

            if let Err(error) = setup_tray(app) {
                tracing::warn!("Failed to setup system tray: {error}. Proceeding without tray.");
                elaina_core::interface::platform::TRAY_ONLINE.store(false, std::sync::atomic::Ordering::SeqCst);
            } else {
                elaina_core::interface::platform::TRAY_ONLINE.store(true, std::sync::atomic::Ordering::SeqCst);
            }

            // Bootstrap async
            tauri::async_runtime::spawn({
                let app_handle = app_handle.clone();
                let bootstrap_bus = bootstrap_bus.clone();
                async move {
                    tracing::info!("Starting Elaina runtime bootstrap");
                    match bootstrap(bootstrap_bus).await {
                        Ok(ctx) => {
                            let ctx = Arc::new(ctx);
                            let wait_for_story = ctx
                                .offline_travel_bridge
                                .read()
                                .ok()
                                .and_then(|bridge| {
                                    bridge.as_ref().map(
                                        elaina_core::service::agent::continuity::story_requires_loading_barrier,
                                    )
                                })
                                .unwrap_or(false);
                            if wait_for_story {
                                tracing::info!("Organizing long offline journey during loading");
                                organize_startup_offline_story(&ctx).await;
                            }
                            if low_memory_sleep_requested() {
                                ctx.dialogue_service.set_speech_streaming_enabled(false);
                                ctx.tts_service.set_enabled(false);
                                tracing::info!(
                                    "TTS disabled for the low-memory session; silent discovery remains active"
                                );
                            }
                            let scheduler_runtime = ctx.runtime.clone();
                            let state = app_handle.state::<ManagedAppState>();
                            if let Ok(mut s) = state.lock() {
                                s.app_context = Some(ctx.clone());
                            }
                            tracing::info!("Bootstrap complete");

                            if !wait_for_story {
                                tauri::async_runtime::spawn({
                                    let context = ctx.clone();
                                    async move {
                                        organize_startup_offline_story(&context).await;
                                    }
                                });
                            }

                            // Start mobile HTTP command relay if configured.
                            mobile_server::start_mobile_server_if_configured(
                                scheduler_runtime.clone(),
                            );

                            start_scheduler_loop(ctx.clone(), app_handle.clone());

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
                                    let _ = window.set_always_on_top(false);
                                    let _ = window.set_shadow(true);
                                } else {
                                    let _ = window.set_decorations(false);
                                    let _ = window.set_always_on_top(config.companion.always_on_top);
                                    let _ = window.set_shadow(false);
                                }
                            }

                            // Keep the Web control shell interactive while
                            // transparent empty space remains click-through.
                            let app_handle_for_loop = app_handle.clone();
                            tauri::async_runtime::spawn(async move {
                                loop {
                                    let Some(window) =
                                        app_handle_for_loop.get_webview_window("main")
                                    else {
                                        tokio::time::sleep(std::time::Duration::from_millis(250))
                                            .await;
                                        continue;
                                    };
                                    tokio::time::sleep(std::time::Duration::from_millis(35)).await;

                                        let (cx, cy) =
                                            match crate::commands::window::read_global_cursor_position()
                                            {
                                                Ok(pos) => pos,
                                                Err(_) => continue,
                                            };

                                        if let Ok(mut s) = app_handle_for_loop
                                            .state::<ManagedAppState>()
                                            .lock()
                                        {
                                            let current = Some((cx, cy));
                                            if s.last_pointer_position != current {
                                                s.last_pointer_position = current;
                                            }
                                        }

                                        let pos = match window.outer_position() {
                                            Ok(p) => p,
                                            Err(_) => continue,
                                        };
                                        let size = match window.outer_size() {
                                            Ok(s) => s,
                                            Err(_) => continue,
                                        };
                                        let scale_factor = match window.scale_factor() {
                                            Ok(sf) => sf,
                                            Err(_) => continue,
                                        };

                                        let inside = cx >= pos.x
                                            && cx <= pos.x + size.width as i32
                                            && cy >= pos.y
                                            && cy <= pos.y + size.height as i32;
                                        if inside {
                                            let local_x = (cx - pos.x) as f64 / scale_factor;
                                            let local_y = (cy - pos.y) as f64 / scale_factor;
                                            let point = elaina_core::interface::renderer::Point {
                                                x: local_x,
                                                y: local_y,
                                            };

                                            let mut hit = false;
                                            let app_ctx = {
                                                if let Ok(s) =
                                                    app_handle_for_loop.state::<ManagedAppState>().lock()
                                                {
                                                    s.app_context.clone()
                                                } else {
                                                    None
                                                }
                                            };

                                            if let Some(ctx) = app_ctx {
                                                if let Ok(objects) = ctx.object_registry.list_objects() {
                                                    for obj_meta in objects {
                                                        if let Ok(Some(obj)) =
                                                            ctx.object_registry.get_object(&obj_meta.id)
                                                        {
                                                            if let Some(hit_source) = obj.as_hit_test() {
                                                                if hit_source.hit_test(point).is_some() {
                                                                    hit = true;
                                                                    break;
                                                                }
                                                            }
                                                        }
                                                    }
                                                }
                                            }

                                            let _ = window.set_ignore_cursor_events(!hit);
                                        } else {
                                            let _ = window.set_ignore_cursor_events(true);
                                        }
                                }
                            });

                            if low_memory_sleep_requested() {
                                enter_low_memory_sleep(&app_handle);
                            }
                        }
                        Err(e) => {
                            tracing::error!("Bootstrap failed: {}", e);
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

                    let (event_type, payload) = match &event {
                        AppEvent::Dialogue(d) => ("dialogue-event", serde_json::to_string(d).ok()),
                        AppEvent::Multimodal(m) => {
                            ("multimodal-event", serde_json::to_string(m).ok())
                        }
                        AppEvent::Ui(u) => ("ui-event", serde_json::to_string(u).ok()),
                        AppEvent::Object(o) => ("object-event", serde_json::to_string(o).ok()),
                        AppEvent::Semantic(s) => ("semantic-event", serde_json::to_string(s).ok()),
                    };

                    if let (et, Some(json)) = (event_type, payload) {
                        let _ = app_handle.emit(et, json);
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
            commands::protocol::dispatch_mobile_command,
            commands::status::get_registered_objects,
            commands::status::get_registered_capabilities,
            commands::status::get_registered_providers,
            commands::status::list_characters,
            commands::status::switch_character,
            open_window_cmd,
            close_window_cmd,
            get_system_stats,
            memory_release::release_memory,
        ])
        .build(tauri_context)
        .expect("error while building tauri application")
        .run(|_app_handle, event| {
            if let tauri::RunEvent::Exit = event {
                use tauri::Manager;
                if let Ok(state) = _app_handle.state::<ManagedAppState>().lock() {
                    if let Some(ctx) = &state.app_context {
                        tauri::async_runtime::block_on(async {
                            ctx.process_supervisor.stop_all().await;
                        });
                    }
                }
            }
        });
}

#[cfg(all(debug_assertions, target_os = "windows"))]
pub fn run_audio_identity_smoke() -> i32 {
    audio_identity::smoke::run()
}

#[cfg(target_os = "windows")]
fn configure_webview2_user_data_folder() {
    if std::env::var_os("WEBVIEW2_USER_DATA_FOLDER").is_some() {
        return;
    }

    let profile_dir = elaina_core::infra::loader::paths::get_project_root()
        .join("Data")
        .join("Runtime")
        .join("WebView2")
        .join("main");
    if let Err(error) = std::fs::create_dir_all(&profile_dir) {
        tracing::warn!(
            "Failed to prepare isolated WebView2 user data folder {:?}: {error}",
            profile_dir
        );
        return;
    }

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
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let app = tray.app_handle();
                if let Some(window) = app.get_webview_window("main") {
                    let visible = window.is_visible().unwrap_or(false);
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
pub fn run_settings_window_smoke() -> i32 {
    settings_window_smoke::run()
}
