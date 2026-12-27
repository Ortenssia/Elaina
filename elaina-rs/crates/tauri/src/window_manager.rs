use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, Url, WebviewUrl, WebviewWindowBuilder, WindowEvent};

pub type Result<T> = std::result::Result<T, String>;

const APP_WEBVIEW_BROWSER_ARGS: &str = "--autoplay-policy=no-user-gesture-required --js-flags=--max-old-space-size=1536";

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WindowDescriptor {
    pub id: String,
    pub title: String,
    pub url: String,
    pub width: f64,
    pub height: f64,
    #[serde(default)]
    pub min_width: Option<f64>,
    #[serde(default)]
    pub min_height: Option<f64>,
    #[serde(default = "default_true")]
    pub resizable: bool,
    #[serde(default)]
    pub transparent: bool,
    #[serde(default = "default_true")]
    pub decorations: bool,
    #[serde(default)]
    pub always_on_top: bool,
}

impl WindowDescriptor {
    fn is_elaina_browser_window(&self) -> bool {
        self.id == "browser.elaina"
    }

    fn shares_main_webview_environment(&self) -> bool {
        !self.is_elaina_browser_window()
    }

    fn uses_native_shadow(&self) -> bool {
        !(self.id == "main" && self.transparent && !self.decorations)
    }
}

pub fn is_cloak_reusable(_id: &str) -> bool {
    false
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct SavedMainGeometry {
    position: tauri::PhysicalPosition<i32>,
    size: tauri::PhysicalSize<u32>,
    was_maximized: bool,
}

const DEFAULT_MAIN_POSITION: tauri::PhysicalPosition<i32> = tauri::PhysicalPosition::new(100, 100);
const DEFAULT_MAIN_SIZE: tauri::PhysicalSize<u32> = tauri::PhysicalSize::new(850, 650);
const ICONIC_COORD_THRESHOLD: i32 = -30_000;
const MIN_VALID_MAIN_DIM: u32 = 100;
const THEATER_WORK_AREA_DEFAULT_RATIO: f64 = 0.92;
const THEATER_GEOMETRY_FILENAME: &str = "theater_window_geometry.json";

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub(crate) struct SavedTheaterGeometry {
    pub width: f64,
    pub height: f64,
    pub was_maximized: bool,
}

/// Clamp a requested logical window size against the current monitor's logical work area.
/// `max_ratio` is `0.92` for first-time defaults (so the window sits comfortably inside the
/// taskbar-free desktop on 125%/150%-scaled laptops) and `1.0` for user-resized persisted sizes.
/// Falls back cleanly to `(requested_w.max(min_w), requested_h.max(min_h))` when monitor info
/// is unavailable.
pub(crate) fn clamp_size_to_work_area(
    requested_w: f64,
    requested_h: f64,
    min_w: f64,
    min_h: f64,
    work_area_logical: Option<(f64, f64)>,
    max_ratio: f64,
) -> (f64, f64) {
    let req_w = if requested_w.is_finite() && requested_w > 0.0 {
        requested_w
    } else {
        min_w
    };
    let req_h = if requested_h.is_finite() && requested_h > 0.0 {
        requested_h
    } else {
        min_h
    };
    let Some((wa_w, wa_h)) = work_area_logical.filter(|(w, h)| {
        w.is_finite() && h.is_finite() && *w >= MIN_VALID_MAIN_DIM as f64 && *h >= MIN_VALID_MAIN_DIM as f64
    }) else {
        return (req_w.max(min_w), req_h.max(min_h));
    };
    let ratio = max_ratio.clamp(0.5, 1.0);
    let eff_min_w = min_w.min(wa_w);
    let eff_min_h = min_h.min(wa_h);
    let cap_w = (wa_w * ratio).floor().max(eff_min_w).min(wa_w);
    let cap_h = (wa_h * ratio).floor().max(eff_min_h).min(wa_h);
    (req_w.clamp(eff_min_w, cap_w), req_h.clamp(eff_min_h, cap_h))
}

/// Build an updated `SavedTheaterGeometry` snapshot while guarding against collapsed/invalid
/// dimensions and preserving the last known normal (unmaximized) size when closing from a
/// maximized state.
pub(crate) fn sanitize_saved_theater_geometry(
    logical_size: Option<(f64, f64)>,
    was_maximized: bool,
    previous: Option<SavedTheaterGeometry>,
    default_size: (f64, f64),
    min_size: (f64, f64),
) -> Option<SavedTheaterGeometry> {
    let min_accept_w = (min_size.0 * 0.5).max(MIN_VALID_MAIN_DIM as f64);
    let min_accept_h = (min_size.1 * 0.5).max(MIN_VALID_MAIN_DIM as f64);
    let valid_live = logical_size.filter(|(w, h)| {
        w.is_finite() && h.is_finite() && *w >= min_accept_w && *h >= min_accept_h
    });
    if was_maximized {
        let (norm_w, norm_h) = previous
            .map(|p| (p.width, p.height))
            .unwrap_or(default_size);
        return Some(SavedTheaterGeometry {
            width: norm_w.max(min_size.0),
            height: norm_h.max(min_size.1),
            was_maximized: true,
        });
    }
    let (w, h) = valid_live?;
    Some(SavedTheaterGeometry {
        width: w.round().max(min_size.0),
        height: h.round().max(min_size.1),
        was_maximized: false,
    })
}

fn current_monitor_work_area_logical(window: &tauri::WebviewWindow) -> Option<(f64, f64)> {
    let monitor = window.current_monitor().ok().flatten()?;
    let scale = monitor.scale_factor();
    let scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    let wa = monitor.work_area().size;
    let w = (wa.width as f64) / scale;
    let h = (wa.height as f64) / scale;
    if w >= MIN_VALID_MAIN_DIM as f64 && h >= MIN_VALID_MAIN_DIM as f64 {
        Some((w, h))
    } else {
        None
    }
}

fn current_window_logical_inner_size(window: &tauri::WebviewWindow) -> Option<(f64, f64)> {
    let size = window.inner_size().ok()?;
    let scale = window.scale_factor().ok().unwrap_or(1.0);
    let scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    Some(((size.width as f64) / scale, (size.height as f64) / scale))
}

fn theater_geometry_file_path(app_handle: &AppHandle) -> Option<std::path::PathBuf> {
    app_handle
        .path()
        .app_local_data_dir()
        .ok()
        .map(|dir| dir.join(THEATER_GEOMETRY_FILENAME))
}

fn load_persisted_theater_geometry(app_handle: &AppHandle) -> Option<SavedTheaterGeometry> {
    let path = theater_geometry_file_path(app_handle)?;
    let raw = std::fs::read_to_string(path).ok()?;
    let parsed = serde_json::from_str::<SavedTheaterGeometry>(&raw).ok()?;
    if parsed.width.is_finite()
        && parsed.height.is_finite()
        && parsed.width >= MIN_VALID_MAIN_DIM as f64
        && parsed.height >= MIN_VALID_MAIN_DIM as f64
    {
        Some(parsed)
    } else {
        None
    }
}

fn save_persisted_theater_geometry(app_handle: &AppHandle, geom: SavedTheaterGeometry) {
    let Some(path) = theater_geometry_file_path(app_handle) else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string(&geom) {
        let _ = std::fs::write(path, json);
    }
}

/// Guard against Win32 iconic coordinates (`(-32000, -32000)`) or zero/collapsed sizes
/// when snapshotting `main`'s pre-modal geometry.
fn sanitize_saved_main_geometry(
    position: Option<tauri::PhysicalPosition<i32>>,
    size: Option<tauri::PhysicalSize<u32>>,
    was_maximized: bool,
) -> SavedMainGeometry {
    let valid_pos =
        position.filter(|p| p.x > ICONIC_COORD_THRESHOLD && p.y > ICONIC_COORD_THRESHOLD);
    let valid_size =
        size.filter(|s| s.width >= MIN_VALID_MAIN_DIM && s.height >= MIN_VALID_MAIN_DIM);
    SavedMainGeometry {
        position: valid_pos.unwrap_or(DEFAULT_MAIN_POSITION),
        size: valid_size.unwrap_or(DEFAULT_MAIN_SIZE),
        was_maximized,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum InPlaceWardrobeStageAction {
    NotInPlaceSettings,
    LiftStageSuppression,
    RestoreStageSuppression,
}

pub(crate) fn decide_in_place_settings_stage_action(
    in_place_settings_open: bool,
    theater_open: bool,
    wardrobe_preview_active: bool,
) -> InPlaceWardrobeStageAction {
    if !in_place_settings_open || theater_open {
        return InPlaceWardrobeStageAction::NotInPlaceSettings;
    }
    if wardrobe_preview_active {
        InPlaceWardrobeStageAction::LiftStageSuppression
    } else {
        InPlaceWardrobeStageAction::RestoreStageSuppression
    }
}

#[derive(Debug, Clone)]
struct InPlaceModalState {
    active_id: String,
    saved: SavedMainGeometry,
}

pub(crate) fn is_in_place_modal_window(id: &str) -> bool {
    matches!(id, "settings" | "theater")
}
fn should_hide_main_taskbar_for_window(id: &str, visible: bool) -> bool {
    id == "theater" && visible
}

/// Decide whether the companion `main` window (and its embedded D3D11 mascot
/// stage) should be hidden while managed modal windows are open.
/// - Theater always hides the companion.
/// - Settings hides the companion except when the user is actively previewing
///   outfits in the Wardrobe tab.
pub(crate) fn should_hide_companion_for_state(
    settings_open: bool,
    theater_open: bool,
    wardrobe_preview_active: bool,
) -> bool {
    theater_open || (settings_open && !wardrobe_preview_active)
}

fn sync_main_taskbar_visibility(app_handle: &AppHandle, skip_taskbar: bool) {
    if let Some(main) = app_handle.get_webview_window("main") {
        let _ = main.set_skip_taskbar(skip_taskbar);
    }
}

fn configured_companion_always_on_top(app_handle: &AppHandle) -> bool {
    let state = app_handle.state::<crate::ManagedAppState>();
    let Ok(guard) = state.lock() else {
        return true;
    };
    guard
        .app_context
        .as_ref()
        .map(|ctx| ctx.runtime.current_runtime_config().companion.always_on_top)
        .unwrap_or(true)
}

pub(crate) fn is_companion_desktop_overlay_mode(app_handle: &AppHandle) -> bool {
    #[cfg(not(target_os = "linux"))]
    {
        let _ = app_handle;
        true
    }
    #[cfg(target_os = "linux")]
    {
        let state = app_handle.state::<crate::ManagedAppState>();
        let Ok(guard) = state.lock() else {
            return true;
        };
        let env_mode = guard
            .app_context
            .as_ref()
            .map(|ctx| ctx.runtime.current_runtime_config().companion.linux_window_mode)
            .unwrap_or_else(|| "desktop_overlay".to_string());
        if env_mode == "normal_window" || env_mode == "diagnostic_safe" {
            return false;
        }
        let is_wayland = std::env::var("XDG_SESSION_TYPE")
            .map(|v| v.to_lowercase() == "wayland")
            .unwrap_or(false)
            || std::env::var("WAYLAND_DISPLAY").is_ok();
        !is_wayland
    }
}

/// Pure policy helper: hide the transparent companion overlay from taskbar & Alt+Tab in
/// `desktop_overlay` mode when no in-place modal (Theater / Settings) is open, preventing
/// a blank transparent ghost tile in Alt+Tab while keeping Theater/Settings visible there.
pub(crate) fn should_skip_main_taskbar(
    in_place_modal_open: bool,
    desktop_overlay_mode: bool,
) -> bool {
    !in_place_modal_open && desktop_overlay_mode
}

/// Returns `Some(true)` only when `main` is actively in Companion `desktop_overlay` mode
/// with `always_on_top == true` (no in-place modal, not sleeping, not hidden for modal),
/// allowing the click-through loop to self-heal Win32 `WS_EX_TOPMOST` if Windows stripped it.
pub(crate) fn companion_topmost_reconcile_target(app_handle: &AppHandle) -> Option<bool> {
    if !is_companion_desktop_overlay_mode(app_handle) {
        return None;
    }
    let state = app_handle.state::<crate::ManagedAppState>();
    let guard = state.lock().ok()?;
    if guard.low_memory_sleeping {
        return None;
    }
    if let Some(wm) = guard.window_manager.as_ref() {
        if wm.is_in_place_modal_open() {
            return None;
        }
        let hidden_for_modal = wm
            .companion_hidden_for_modal
            .lock()
            .map(|flag| *flag)
            .unwrap_or(false);
        if hidden_for_modal {
            return None;
        }
    }
    let desired = guard
        .app_context
        .as_ref()
        .map(|ctx| ctx.runtime.current_runtime_config().companion.always_on_top)
        .unwrap_or(true);
    Some(desired)
}

fn is_low_memory_sleeping(app_handle: &AppHandle) -> bool {
    app_handle
        .state::<crate::ManagedAppState>()
        .lock()
        .map(|state| state.low_memory_sleeping)
        .unwrap_or(false)
}
#[cfg(target_os = "windows")]
pub(crate) fn is_win32_topmost(window: &tauri::WebviewWindow) -> Option<bool> {
    const GWL_EXSTYLE: i32 = -20;
    const WS_EX_TOPMOST: isize = 0x0000_0008;
    #[cfg(target_pointer_width = "64")]
    #[link(name = "user32")]
    extern "system" {
        fn GetWindowLongPtrW(hwnd: isize, n_index: i32) -> isize;
    }
    #[cfg(target_pointer_width = "32")]
    #[link(name = "user32")]
    extern "system" {
        fn GetWindowLongW(hwnd: isize, n_index: i32) -> i32;
    }

    let hwnd = window.hwnd().ok()?.0 as isize;
    if hwnd == 0 {
        return None;
    }
    let ex_style: isize = unsafe {
        #[cfg(target_pointer_width = "64")]
        {
            GetWindowLongPtrW(hwnd, GWL_EXSTYLE)
        }
        #[cfg(target_pointer_width = "32")]
        {
            GetWindowLongW(hwnd, GWL_EXSTYLE) as isize
        }
    };
    Some((ex_style & WS_EX_TOPMOST) != 0)
}

#[cfg(not(target_os = "windows"))]
pub(crate) fn is_win32_topmost(_window: &tauri::WebviewWindow) -> Option<bool> {
    None
}

#[cfg(target_os = "windows")]
pub(crate) fn force_win32_topmost(window: &tauri::WebviewWindow, topmost: bool) -> bool {
    const HWND_TOPMOST: isize = -1;
    const HWND_NOTOPMOST: isize = -2;
    const SWP_NOSIZE: u32 = 0x0001;
    const SWP_NOMOVE: u32 = 0x0002;
    const SWP_NOACTIVATE: u32 = 0x0010;
    const SWP_ASYNCWINDOWPOS: u32 = 0x4000;
    #[link(name = "user32")]
    extern "system" {
        fn SetWindowPos(
            hwnd: isize,
            hwnd_insert_after: isize,
            x: i32,
            y: i32,
            cx: i32,
            cy: i32,
            u_flags: u32,
        ) -> i32;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetLastError() -> u32;
    }

    let Ok(hwnd) = window.hwnd() else {
        return false;
    };
    let raw_hwnd = hwnd.0 as isize;
    if raw_hwnd == 0 {
        return false;
    }
    let insert_after = if topmost { HWND_TOPMOST } else { HWND_NOTOPMOST };
    let ok = unsafe {
        SetWindowPos(
            raw_hwnd,
            insert_after,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
        ) != 0
    };
    if !ok {
        let last_error = unsafe { GetLastError() };
        tracing::warn!(
            hwnd = raw_hwnd,
            topmost,
            last_error,
            "force_win32_topmost SetWindowPos failed"
        );
    }
    ok
}

#[cfg(not(target_os = "windows"))]
pub(crate) fn force_win32_topmost(_window: &tauri::WebviewWindow, _topmost: bool) -> bool {
    false
}

/// Pure decision helper: returns `true` when either Tao's cached topmost bool OR the real
/// Win32 `WS_EX_TOPMOST` style bit disagrees with `desired_topmost`.
pub(crate) fn needs_topmost_enforcement(
    desired_topmost: bool,
    tao_cached_topmost: bool,
    win32_actual_topmost: Option<bool>,
) -> bool {
    tao_cached_topmost != desired_topmost
        || win32_actual_topmost.is_some_and(|actual| actual != desired_topmost)
}

/// Unified single-source-of-truth topmost setter for `main`:
/// syncs `NativeStageBridge::set_host_topmost_allowed`, updates Tauri/Tao, and verifies the
/// real Win32 `WS_EX_TOPMOST` bit (forcing `SetWindowPos(..., SWP_NOACTIVATE)` on mismatch).
pub(crate) fn apply_main_topmost_policy(
    app_handle: &AppHandle,
    window: &tauri::WebviewWindow,
    desired_topmost: bool,
) {
    let bridge = app_handle.state::<crate::native_stage::NativeStageBridge>();
    if !desired_topmost {
        bridge.set_host_topmost_allowed(false);
    }
    let _ = window.set_always_on_top(desired_topmost);
    if is_win32_topmost(window).is_some_and(|actual| actual != desired_topmost) {
        let _ = force_win32_topmost(window, desired_topmost);
    }
    if desired_topmost {
        bridge.set_host_topmost_allowed(true);
    }
}

/// Enforces non-topmost state for Theater/Settings by checking BOTH Tao's cached bool AND the
/// real Win32 `WS_EX_TOPMOST` bit, preventing stale Tao cache from leaving Theater stuck on top.
pub(crate) fn enforce_main_non_topmost_if_needed(
    app_handle: &AppHandle,
    window: &tauri::WebviewWindow,
) -> bool {
    let bridge = app_handle.state::<crate::native_stage::NativeStageBridge>();
    bridge.set_host_topmost_allowed(false);
    let tao_topmost = window.is_always_on_top().unwrap_or(false);
    let win32_topmost = is_win32_topmost(window);
    if needs_topmost_enforcement(false, tao_topmost, win32_topmost) {
        let _ = window.set_always_on_top(false);
        if win32_topmost == Some(true) || is_win32_topmost(window).unwrap_or(false) {
            let _ = force_win32_topmost(window, false);
        }
        return true;
    }
    false
}

#[cfg(target_os = "windows")]
fn set_window_cloaked(window: &tauri::WebviewWindow, cloaked: bool) -> bool {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_CLOAK};
    let Ok(hwnd) = window.hwnd() else {
        return false;
    };
    let flag: i32 = if cloaked { 1 } else { 0 };
    unsafe {
        DwmSetWindowAttribute(
            HWND(hwnd.0 as _),
            DWMWA_CLOAK,
            (&flag as *const i32).cast(),
            std::mem::size_of::<i32>() as u32,
        )
        .is_ok()
    }
}

#[cfg(not(target_os = "windows"))]
fn set_window_cloaked(_window: &tauri::WebviewWindow, _cloaked: bool) -> bool {
    false
}

pub struct WindowManager {
    app_handle: AppHandle,
    managed_windows: Mutex<HashMap<String, bool>>,
    cloaked_windows: Mutex<HashSet<String>>,
    companion_hidden_for_modal: Mutex<bool>,
    wardrobe_preview_active: Mutex<bool>,
    in_place_modal: Mutex<Option<InPlaceModalState>>,
    saved_theater_geometry: Mutex<Option<SavedTheaterGeometry>>,
}

impl WindowManager {
    pub fn new(app_handle: AppHandle) -> Self {
        let initial_theater_geom = load_persisted_theater_geometry(&app_handle);
        Self {
            app_handle,
            managed_windows: Mutex::new(HashMap::new()),
            cloaked_windows: Mutex::new(HashSet::new()),
            companion_hidden_for_modal: Mutex::new(false),
            wardrobe_preview_active: Mutex::new(false),
            in_place_modal: Mutex::new(None),
            saved_theater_geometry: Mutex::new(initial_theater_geom),
        }
    }

    pub(crate) fn snapshot_theater_geometry(&self, main: &tauri::WebviewWindow) {
        let was_maximized = main.is_maximized().unwrap_or(false);
        let logical_size = current_window_logical_inner_size(main);
        let updated = {
            let mut slot = self.saved_theater_geometry.lock().unwrap();
            let next = sanitize_saved_theater_geometry(
                logical_size,
                was_maximized,
                *slot,
                (1440.0, 900.0),
                (960.0, 620.0),
            );
            if let Some(geom) = next {
                *slot = Some(geom);
            }
            next
        };
        if let Some(geom) = updated {
            save_persisted_theater_geometry(&self.app_handle, geom);
        }
    }

    pub fn is_cloaked(&self, id: &str) -> bool {
        self.cloaked_windows
            .lock()
            .map(|set| set.contains(id))
            .unwrap_or(false)
    }

    pub fn is_in_place_modal_open(&self) -> bool {
        self.in_place_modal
            .lock()
            .map(|guard| guard.is_some())
            .unwrap_or(false)
    }

    pub fn active_in_place_modal_id(&self) -> Option<String> {
        self.in_place_modal
            .lock()
            .ok()
            .and_then(|guard| guard.as_ref().map(|m| m.active_id.clone()))
    }

    pub fn is_in_place_settings_open(&self) -> bool {
        self.in_place_modal
            .lock()
            .map(|guard| guard.as_ref().is_some_and(|m| m.active_id == "settings"))
            .unwrap_or(false)
    }

    /// Lock-safe authoritative host topmost policy for `EmbeddedNativeStage` that NEVER
    /// acquires `ManagedAppState`: callers pass the pre-read `configured_always_on_top`.
    pub fn is_host_topmost_allowed_with_config(&self, configured_always_on_top: bool) -> bool {
        if self.is_in_place_modal_open() {
            return false;
        }
        let hidden_for_modal = self
            .companion_hidden_for_modal
            .lock()
            .map(|flag| *flag)
            .unwrap_or(false);
        if hidden_for_modal {
            return false;
        }
        configured_always_on_top
    }

    /// Authoritative host topmost policy for `EmbeddedNativeStage`:
    /// strictly `false` while any in-place modal (Theater/Settings) or separate modal is active.
    /// NOTE: Acquires `ManagedAppState`; never call while already holding `ManagedAppState`.
    #[allow(dead_code)]
    pub fn is_host_topmost_allowed(&self) -> bool {
        let configured = configured_companion_always_on_top(&self.app_handle);
        self.is_host_topmost_allowed_with_config(configured)
    }

    /// Authoritative native D3D11 stage modal-suppression state for initial stage
    /// creation: respects in-place Theater, in-place Settings + Wardrobe preview,
    /// and legacy separate modal windows.
    pub fn is_native_stage_modal_suppressed(&self) -> bool {
        if let Some(active_id) = self.active_in_place_modal_id() {
            if active_id == "settings" {
                let preview = self
                    .wardrobe_preview_active
                    .lock()
                    .map(|flag| *flag)
                    .unwrap_or(false);
                return !preview;
            }
            return true;
        }
        self.companion_hidden_for_modal
            .lock()
            .map(|flag| *flag)
            .unwrap_or(false)
    }
    pub fn set_wardrobe_preview_active(&self, active: bool) {
        if let Ok(mut preview) = self.wardrobe_preview_active.lock() {
            if *preview == active {
                return;
            }
            *preview = active;
        }
        self.sync_companion_visibility_with(None, None);
    }

    pub(crate) fn sync_companion_visibility_with(
        &self,
        opening_id: Option<&str>,
        closing_id: Option<&str>,
    ) {
        let is_open = |id: &str| -> bool {
            if closing_id == Some(id) {
                return false;
            }
            if opening_id == Some(id) {
                return true;
            }
            let cloaked = self
                .cloaked_windows
                .lock()
                .map(|set| set.contains(id))
                .unwrap_or(false);
            !cloaked && self.app_handle.get_webview_window(id).is_some()
        };

        let in_place_settings_open =
            closing_id != Some("settings") && self.is_in_place_settings_open();
        let settings_open = is_open("settings");
        let theater_open = is_open("theater");

        // In-place Settings renders inside `main`, so never hide `main`.
        // Only toggle native D3D11 stage modal suppression for Wardrobe preview.
        if in_place_settings_open {
            let wardrobe_preview = self
                .wardrobe_preview_active
                .lock()
                .map(|flag| *flag)
                .unwrap_or(false);
            match decide_in_place_settings_stage_action(
                in_place_settings_open,
                theater_open,
                wardrobe_preview,
            ) {
                InPlaceWardrobeStageAction::LiftStageSuppression => {
                    let bridge = self
                        .app_handle
                        .state::<crate::native_stage::NativeStageBridge>();
                    bridge.set_host_topmost_allowed(false);
                    bridge.set_modal_suppressed(false);
                    return;
                }
                InPlaceWardrobeStageAction::RestoreStageSuppression => {
                    let bridge = self
                        .app_handle
                        .state::<crate::native_stage::NativeStageBridge>();
                    bridge.set_host_topmost_allowed(false);
                    bridge.set_modal_suppressed(true);
                    return;
                }
                InPlaceWardrobeStageAction::NotInPlaceSettings => {}
            }
        }

        let wardrobe_preview = if settings_open {
            self.wardrobe_preview_active
                .lock()
                .map(|flag| *flag)
                .unwrap_or(false)
        } else {
            if let Ok(mut flag) = self.wardrobe_preview_active.lock() {
                *flag = false;
            }
            false
        };

        let Some(main) = self.app_handle.get_webview_window("main") else {
            return;
        };

        if should_hide_companion_for_state(settings_open, theater_open, wardrobe_preview) {
            let bridge = self
                .app_handle
                .state::<crate::native_stage::NativeStageBridge>();
            bridge.set_host_topmost_allowed(false);
            bridge.set_modal_suppressed(true);
            let currently_visible = main.is_visible().unwrap_or(false);
            if currently_visible {
                if let Ok(mut hidden) = self.companion_hidden_for_modal.lock() {
                    *hidden = true;
                }
                let _ = main.hide();
            }
            return;
        }

        if settings_open && wardrobe_preview {
            let was_hidden_by_us = self
                .companion_hidden_for_modal
                .lock()
                .map(|flag| *flag)
                .unwrap_or(false);
            if was_hidden_by_us {
                // Demote before showing so Settings stays firmly above the companion
                // while the user previews outfits in the Wardrobe tab.
                apply_main_topmost_policy(&self.app_handle, &main, false);
                let _ = main.show();
                self.app_handle
                    .state::<crate::native_stage::NativeStageBridge>()
                    .set_modal_suppressed(false);
                let _ = self.app_handle.emit_to("main", "companion-restored", ());
                if let Some(settings) = self.app_handle.get_webview_window("settings") {
                    let _ = settings.set_focus();
                }
            }
            return;
        }

        if is_low_memory_sleeping(&self.app_handle) {
            return;
        }
        let should_restore = self
            .companion_hidden_for_modal
            .lock()
            .map(|mut hidden| {
                let prev = *hidden;
                *hidden = false;
                prev
            })
            .unwrap_or(false);
        if should_restore {
            let preferred_topmost = configured_companion_always_on_top(&self.app_handle);
            apply_main_topmost_policy(&self.app_handle, &main, preferred_topmost);
            let _ = main.show();
            self.app_handle
                .state::<crate::native_stage::NativeStageBridge>()
                .set_modal_suppressed(false);
            let _ = self.app_handle.emit_to("main", "companion-restored", ());
        }
    }
    pub fn open_window(&self, descriptor: WindowDescriptor) -> Result<()> {
        self.open_window_visible(descriptor, true)
    }

    pub(crate) fn open_window_visible(
        &self,
        descriptor: WindowDescriptor,
        visible: bool,
    ) -> Result<()> {
        // Single-WebView In-Place Morph: both Settings ("星象仪") and Theater ("妮可冒险谭")
        // morph the existing main WebView in-place (0 extra WebView2 processes, <30ms switch).
        if is_in_place_modal_window(&descriptor.id) && visible {
            if let Some(main) = self.app_handle.get_webview_window("main") {
                // Restore iconic/hidden `main` BEFORE snapshotting SavedMainGeometry and
                // BEFORE applying set_size()/center(), so Win32 never reports (-32000,-32000)/(0,0).
                let _ = main.show();
                if main.is_minimized().unwrap_or(false) {
                    let _ = main.unminimize();
                }

                let mut previous_active: Option<String> = None;
                let needs_morph = {
                    let mut slot = self.in_place_modal.lock().unwrap();
                    match slot.as_mut() {
                        Some(state) if state.active_id == descriptor.id => false,
                        Some(state) => {
                            previous_active = Some(state.active_id.clone());
                            state.active_id = descriptor.id.clone();
                            true
                        }
                        None => {
                            let was_maximized = main.is_maximized().unwrap_or(false);
                            let saved = sanitize_saved_main_geometry(
                                main.outer_position().ok(),
                                main.inner_size().or_else(|_| main.outer_size()).ok(),
                                was_maximized,
                            );
                            *slot = Some(InPlaceModalState {
                                active_id: descriptor.id.clone(),
                                saved,
                            });
                            true
                        }
                    }
                };

                if let Some(prev_id) = previous_active {
                    if prev_id == "settings" {
                        if let Ok(mut preview) = self.wardrobe_preview_active.lock() {
                            *preview = false;
                        }
                        if let Some(child) = self.app_handle.get_webview_window("provider_setup") {
                            let _ = child.destroy();
                        }
                    } else if prev_id == "theater" {
                        self.snapshot_theater_geometry(&main);
                        crate::force_release_theater_audio_lease(&self.app_handle);
                        let _ = self
                            .app_handle
                            .state::<crate::sandbox_protocol::SandboxProxyCache>()
                            .purge_memory();
                    }
                    let _ = self.app_handle.emit_to(
                        "main",
                        "in-place-modal-changed",
                        serde_json::json!({ "id": prev_id, "open": false }),
                    );
                    let _ = self.app_handle.emit_to(
                        "main",
                        "managed-window-closed",
                        serde_json::json!({ "id": prev_id }),
                    );
                }

                if needs_morph {
                    let bridge = self
                        .app_handle
                        .state::<crate::native_stage::NativeStageBridge>();
                    bridge.set_host_topmost_allowed(false);
                    bridge.set_modal_suppressed(true);
                    apply_main_topmost_policy(&self.app_handle, &main, false);
                    let _ = main.set_skip_taskbar(should_skip_main_taskbar(
                        true,
                        is_companion_desktop_overlay_mode(&self.app_handle),
                    ));
                    let _ = main.set_ignore_cursor_events(false);
                    let _ = main.set_shadow(true);
                    let min_w = descriptor.min_width.unwrap_or(960.0);
                    let min_h = descriptor.min_height.unwrap_or(620.0);
                    let _ = main.set_min_size(Some(tauri::LogicalSize::new(min_w, min_h)));
                    if descriptor.id == "theater" {
                        let work_area = current_monitor_work_area_logical(&main);
                        let saved_theater = {
                            let mut slot = self.saved_theater_geometry.lock().unwrap();
                            if slot.is_none() {
                                *slot = load_persisted_theater_geometry(&self.app_handle);
                            }
                            *slot
                        };
                        let (target_w, target_h, restore_maximized) = match saved_theater {
                            Some(geom) => {
                                let (w, h) = clamp_size_to_work_area(
                                    geom.width,
                                    geom.height,
                                    min_w,
                                    min_h,
                                    work_area,
                                    if geom.was_maximized {
                                        THEATER_WORK_AREA_DEFAULT_RATIO
                                    } else {
                                        1.0
                                    },
                                );
                                (w, h, geom.was_maximized)
                            }
                            None => {
                                let (w, h) = clamp_size_to_work_area(
                                    descriptor.width,
                                    descriptor.height,
                                    min_w,
                                    min_h,
                                    work_area,
                                    THEATER_WORK_AREA_DEFAULT_RATIO,
                                );
                                (w, h, false)
                            }
                        };
                        if main.is_maximized().unwrap_or(false) && !restore_maximized {
                            let _ = main.unmaximize();
                        }
                        if !restore_maximized {
                            let _ = main.set_size(tauri::LogicalSize::new(target_w, target_h));
                            let _ = main.center();
                        } else {
                            if !main.is_maximized().unwrap_or(false) {
                                let _ = main.set_size(tauri::LogicalSize::new(target_w, target_h));
                                let _ = main.center();
                                let _ = main.maximize();
                            }
                        }
                    } else {
                        if main.is_maximized().unwrap_or(false) {
                            let _ = main.unmaximize();
                        }
                        let _ = main.set_size(tauri::LogicalSize::new(descriptor.width, descriptor.height));
                        let _ = main.center();
                    }
                }
                apply_main_topmost_policy(&self.app_handle, &main, false);
                let _ = main.show();
                let _ = enforce_main_non_topmost_if_needed(&self.app_handle, &main);
                let _ = main.set_focus();
                let _ = self.app_handle.emit_to(
                    "main",
                    "in-place-modal-changed",
                    serde_json::json!({ "id": descriptor.id, "open": true }),
                );
                return Ok(());
            }
        }

        let is_browser = descriptor.is_elaina_browser_window();

        if visible && matches!(descriptor.id.as_str(), "settings" | "theater") {
            self.sync_companion_visibility_with(Some(&descriptor.id), None);
        }
        // If already open, focus app windows (uncloaking recyclable ones in <2ms).
        // The dedicated browser is reopened so a new requested URL replaces the
        // current page while preserving the isolated profile directory.
        if let Some(window) = self.app_handle.get_webview_window(&descriptor.id) {
            if is_browser {
                let _ = window.close();
                std::thread::sleep(std::time::Duration::from_millis(120));
            } else {
                if let Ok(mut cloaked) = self.cloaked_windows.lock() {
                    cloaked.remove(&descriptor.id);
                }
                let _ = set_window_cloaked(&window, false);
                if visible {
                    let _ = window.set_skip_taskbar(false);
                }
                present_existing(&window, visible)?;
                if visible {
                    let _ = self.app_handle.emit_to(
                        &descriptor.id,
                        "managed-window-shown",
                        serde_json::json!({ "id": descriptor.id }),
                    );
                }
                if should_hide_main_taskbar_for_window(&descriptor.id, visible) {
                    sync_main_taskbar_visibility(&self.app_handle, true);
                }
                return Ok(());
            }
        }

        let url = if descriptor.url.starts_with("http://") || descriptor.url.starts_with("https://")
        {
            if !is_browser {
                return Err("External URLs are only allowed for browser.elaina".to_string());
            }
            WebviewUrl::External(
                Url::parse(&descriptor.url)
                    .map_err(|error| format!("Invalid browser URL: {error}"))?,
            )
        } else {
            WebviewUrl::App(descriptor.url.clone().into())
        };

        if is_browser
            && !(descriptor.url.starts_with("http://") || descriptor.url.starts_with("https://"))
        {
            return Err("browser.elaina only opens http/https URLs".to_string());
        }

        let skip_taskbar_on_create = !visible
            || (descriptor.id == "main"
                && should_skip_main_taskbar(
                    false,
                    is_companion_desktop_overlay_mode(&self.app_handle),
                ));
        let init_script = format!("window.__ELAINA_WINDOW_ID__ = '{}';", descriptor.id);
        let mut builder = WebviewWindowBuilder::new(&self.app_handle, &descriptor.id, url)
            .initialization_script(&init_script)
            .title(&descriptor.title)
            .visible(visible)
            .focused(visible)
            .inner_size(descriptor.width, descriptor.height)
            .resizable(descriptor.resizable)
            .transparent(descriptor.transparent)
            .decorations(descriptor.decorations)
            .always_on_top(descriptor.always_on_top)
            .skip_taskbar(skip_taskbar_on_create)
            .center()
            .shadow(descriptor.uses_native_shadow());

        if descriptor.transparent {
            builder = builder.background_color(tauri::window::Color(0, 0, 0, 0));
        }

        // A transient/owned Settings child on all three desktop platforms.
        if descriptor.id == "provider_setup" {
            let parent = self
                .app_handle
                .get_webview_window("settings")
                .or_else(|| {
                    self.is_in_place_settings_open()
                        .then(|| self.app_handle.get_webview_window("main"))
                        .flatten()
                })
                .ok_or("Open Settings before configuring a provider")?;
            builder = builder.parent(&parent).map_err(|e| e.to_string())?;
        }

        if let (Some(min_width), Some(min_height)) = (descriptor.min_width, descriptor.min_height) {
            builder = builder.min_inner_size(min_width, min_height);
        }

        if descriptor.shares_main_webview_environment() {
            builder = builder.additional_browser_args(APP_WEBVIEW_BROWSER_ARGS);
        }

        #[cfg(any(target_os = "windows", target_os = "linux"))]
        {
            if descriptor.is_elaina_browser_window() {
                let profile_dir = elaina_core::infra::loader::paths::get_elaina_world_dir()
                    .join("Browser")
                    .join("elaina_profile");
                std::fs::create_dir_all(&profile_dir)
                    .map_err(|error| format!("Failed to create Elaina browser profile: {error}"))?;
                builder = builder.data_directory(profile_dir);
            }
        }

        let window = builder.build().map_err(|e| e.to_string())?;
        if should_hide_main_taskbar_for_window(&descriptor.id, visible) {
            sync_main_taskbar_visibility(&self.app_handle, true);
        }
        let app_handle = self.app_handle.clone();
        let window_id = descriptor.id.clone();
        window.on_window_event(move |event| {
            if matches!(event, WindowEvent::Destroyed) {
                if window_id == "settings" {
                    if let Some(child) = app_handle.get_webview_window("provider_setup") {
                        let _ = child.destroy();
                    }
                } else if window_id == "theater" {
                    crate::force_release_theater_audio_lease(&app_handle);
                    sync_main_taskbar_visibility(&app_handle, false);
                }
                if matches!(window_id.as_str(), "settings" | "theater") {
                    let wm = app_handle
                        .state::<crate::ManagedAppState>()
                        .lock()
                        .ok()
                        .and_then(|s| s.window_manager.clone());
                    if let Some(wm) = wm {
                        wm.sync_companion_visibility_with(None, Some(&window_id));
                    }
                }
                let _ = app_handle.emit_to(
                    "main",
                    "managed-window-closed",
                    serde_json::json!({ "id": window_id }),
                );
            }
        });
        // Native window operations can wait for the desktop thread. Never
        // hold this bookkeeping mutex across them: the desktop thread may
        // concurrently open Quick Ask or enumerate managed windows.
        if descriptor.id != "main" {
            self.managed_windows
                .lock()
                .unwrap()
                .insert(descriptor.id.clone(), true);
        }
        Ok(())
    }

    pub fn close_window(&self, id: &str) -> Result<()> {
        if is_in_place_modal_window(id) {
            let closed_state = {
                let mut slot = self.in_place_modal.lock().unwrap();
                if slot.as_ref().is_some_and(|s| s.active_id == id) {
                    slot.take()
                } else {
                    None
                }
            };
            if let Some(state) = closed_state {
                if id == "settings" {
                    if let Ok(mut preview) = self.wardrobe_preview_active.lock() {
                        *preview = false;
                    }
                    if let Some(child) = self.app_handle.get_webview_window("provider_setup") {
                        let _ = child.destroy();
                    }
                } else if id == "theater" {
                    crate::force_release_theater_audio_lease(&self.app_handle);
                    let _ = self
                        .app_handle
                        .state::<crate::sandbox_protocol::SandboxProxyCache>()
                        .purge_memory();
                    crate::memory_release::trim_current_process_working_set_best_effort();
                }
                if let Some(main) = self.app_handle.get_webview_window("main") {
                    if id == "theater" {
                        self.snapshot_theater_geometry(&main);
                    }
                    let _ = main.set_shadow(false);
                    let _ = main.set_min_size(Some(tauri::LogicalSize::new(480.0, 360.0)));
                    let _ = main.show();
                    if main.is_minimized().unwrap_or(false) {
                        let _ = main.unminimize();
                    }
                    restore_saved_main_geometry(&main, &state.saved);
                    let _ = main.set_skip_taskbar(should_skip_main_taskbar(
                        false,
                        is_companion_desktop_overlay_mode(&self.app_handle),
                    ));
                    let preferred_topmost = configured_companion_always_on_top(&self.app_handle);
                    apply_main_topmost_policy(&self.app_handle, &main, preferred_topmost);
                }
                let bridge = self
                    .app_handle
                    .state::<crate::native_stage::NativeStageBridge>();
                bridge.set_modal_suppressed(false);
                bridge.wake();
                let _ = self.app_handle.emit_to(
                    "main",
                    "in-place-modal-changed",
                    serde_json::json!({ "id": id, "open": false }),
                );
                let _ = self.app_handle.emit_to(
                    "main",
                    "managed-window-closed",
                    serde_json::json!({ "id": id }),
                );
                let _ = self.app_handle.emit_to("main", "companion-restored", ());
                return Ok(());
            }
        }
        if is_cloak_reusable(id) {
            if let Some(window) = self.app_handle.get_webview_window(id) {
                if set_window_cloaked(&window, true) {
                    let _ = window.hide();
                    if let Ok(mut cloaked) = self.cloaked_windows.lock() {
                        cloaked.insert(id.to_string());
                    }
                    let _ = self.app_handle.emit_to(
                        "main",
                        "managed-window-closed",
                        serde_json::json!({ "id": id }),
                    );
                    return Ok(());
                }
            }
        }
        if let Some(window) = self.app_handle.get_webview_window(id) {
            let _ = window.close();
        }
        if id == "theater" {
            crate::force_release_theater_audio_lease(&self.app_handle);
            sync_main_taskbar_visibility(&self.app_handle, false);
        }
        if let Ok(mut cloaked) = self.cloaked_windows.lock() {
            cloaked.remove(id);
        }
        let mut managed = self.managed_windows.lock().unwrap();
        managed.remove(id);
        drop(managed);
        if matches!(id, "settings" | "theater") {
            self.sync_companion_visibility_with(None, Some(id));
        }
        Ok(())
    }

    pub fn close_all_windows(&self) {
        crate::force_release_theater_audio_lease(&self.app_handle);
        self.app_handle
            .state::<crate::native_stage::NativeStageBridge>()
            .set_host_topmost_allowed(false);
        if let Ok(mut slot) = self.in_place_modal.lock() {
            *slot = None;
        }
        if let Ok(mut preview) = self.wardrobe_preview_active.lock() {
            *preview = false;
        }
        if let Ok(mut hidden) = self.companion_hidden_for_modal.lock() {
            *hidden = false;
        }
        let mut ids: HashSet<String> = self
            .managed_windows
            .lock()
            .map(|managed| managed.keys().cloned().collect())
            .unwrap_or_default();
        if let Ok(mut cloaked) = self.cloaked_windows.lock() {
            ids.extend(cloaked.drain());
        }
        if let Ok(mut managed) = self.managed_windows.lock() {
            managed.clear();
        }
        let restoring_main_taskbar = ids.contains("theater");
        for id in ids {
            if let Some(window) = self.app_handle.get_webview_window(&id) {
                let _ = set_window_cloaked(&window, false);
                let _ = window.destroy();
            }
        }
        if restoring_main_taskbar {
            sync_main_taskbar_visibility(&self.app_handle, false);
        }
    }
}

trait GeometryTarget {
    fn set_position(&self, pos: tauri::PhysicalPosition<i32>);
    fn set_size(&self, size: tauri::PhysicalSize<u32>);
    fn maximize(&self);
    fn unmaximize(&self);
    fn is_maximized(&self) -> bool;
    fn current_outer_position(&self) -> Option<tauri::PhysicalPosition<i32>>;
    fn current_inner_size(&self) -> Option<tauri::PhysicalSize<u32>>;
}

impl GeometryTarget for tauri::WebviewWindow {
    fn set_position(&self, pos: tauri::PhysicalPosition<i32>) {
        let _ = tauri::WebviewWindow::set_position(self, pos);
    }
    fn set_size(&self, size: tauri::PhysicalSize<u32>) {
        let _ = tauri::WebviewWindow::set_size(self, size);
    }
    fn maximize(&self) {
        let _ = tauri::WebviewWindow::maximize(self);
    }
    fn unmaximize(&self) {
        let _ = tauri::WebviewWindow::unmaximize(self);
    }
    fn is_maximized(&self) -> bool {
        tauri::WebviewWindow::is_maximized(self).unwrap_or(false)
    }
    fn current_outer_position(&self) -> Option<tauri::PhysicalPosition<i32>> {
        self.outer_position().ok()
    }
    fn current_inner_size(&self) -> Option<tauri::PhysicalSize<u32>> {
        self.inner_size().ok()
    }
}

/// Restore `main`'s saved geometry after closing an in-place modal:
/// Unmaximize first whenever `!saved.was_maximized` (so a maximized Settings/Theater
/// window returns cleanly to normal companion bounds), OR when restoring a maximized
/// window onto a different monitor (Win32 ignores/clamps `SetWindowPos` while maximized).
/// Then move (`set_position`) to the target monitor BEFORE applying `set_size` (or `maximize`)
/// so cross-monitor `WM_DPICHANGED` settles first; re-apply once if DPI rescaling shifted the result.
fn restore_saved_main_geometry(window: &impl GeometryTarget, saved: &SavedMainGeometry) {
    if !saved.was_maximized
        || (window.is_maximized()
            && window
                .current_outer_position()
                .is_none_or(|cur| cur != saved.position))
    {
        window.unmaximize();
    }
    window.set_position(saved.position);
    if saved.was_maximized {
        window.maximize();
        return;
    }
    window.set_size(saved.size);
    let size_drifted = window
        .current_inner_size()
        .is_some_and(|cur| cur != saved.size);
    let pos_drifted = window
        .current_outer_position()
        .is_some_and(|cur| cur != saved.position);
    if pos_drifted {
        window.set_position(saved.position);
    }
    if size_drifted || pos_drifted {
        window.set_size(saved.size);
    }
}

trait ExistingWindow {
    fn show(&self) -> Result<()>;
    fn unminimize(&self) -> Result<()>;
    fn focus(&self) -> Result<()>;
}
impl ExistingWindow for tauri::WebviewWindow {
    fn show(&self) -> Result<()> {
        self.show().map_err(|error| error.to_string())
    }
    fn unminimize(&self) -> Result<()> {
        self.unminimize().map_err(|error| error.to_string())
    }
    fn focus(&self) -> Result<()> {
        self.set_focus().map_err(|error| error.to_string())
    }
}
fn present_existing(window: &impl ExistingWindow, visible: bool) -> Result<()> {
    if visible {
        window.show()?;
        window.unminimize()?;
        window.focus()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn descriptor(id: &str) -> WindowDescriptor {
        WindowDescriptor {
            id: id.to_string(),
            title: id.to_string(),
            url: format!("index.html?window={id}"),
            width: 760.0,
            height: 650.0,
            min_width: None,
            min_height: None,
            resizable: true,
            transparent: true,
            decorations: false,
            always_on_top: true,
        }
    }

    #[test]
    fn managed_companion_windows_keep_native_shadow() {
        assert!(descriptor("settings").uses_native_shadow());
        assert!(descriptor("provider_setup").uses_native_shadow());
        assert!(
            !descriptor("main").uses_native_shadow(),
            "transparent borderless Companion `main` must not request native DWM shadow/frame"
        );
    }

    #[test]
    fn theater_window_hides_main_taskbar_only_when_visible() {
        assert!(should_hide_main_taskbar_for_window("theater", true));
        assert!(!should_hide_main_taskbar_for_window("theater", false));
        assert!(!should_hide_main_taskbar_for_window("settings", true));
        assert!(!should_hide_main_taskbar_for_window("provider_setup", true));

        assert!(should_skip_main_taskbar(false, true));
        assert!(!should_skip_main_taskbar(true, true));
        assert!(!should_skip_main_taskbar(false, false));
        assert!(!should_skip_main_taskbar(true, false));
    }

    #[test]
    fn managed_windows_close_cleanly_to_release_webview_memory() {
        assert!(!is_cloak_reusable("theater"));
        assert!(!is_cloak_reusable("settings"));
        assert!(!is_cloak_reusable("provider_setup"));
        assert!(!is_cloak_reusable("browser.elaina"));
    }

    #[test]
    fn in_place_modal_windows_cover_settings_and_theater_only() {
        assert!(is_in_place_modal_window("settings"));
        assert!(is_in_place_modal_window("theater"));
        assert!(!is_in_place_modal_window("provider_setup"));
        assert!(!is_in_place_modal_window("browser.elaina"));
    }

    #[test]
    fn restore_saved_geometry_moves_before_sizing_and_corrects_dpi_drift() {
        use std::cell::RefCell;

        struct MockWindow {
            ops: RefCell<Vec<&'static str>>,
            drift_first_size: RefCell<bool>,
            maximized: RefCell<bool>,
            pos: RefCell<tauri::PhysicalPosition<i32>>,
            size: RefCell<tauri::PhysicalSize<u32>>,
        }

        impl GeometryTarget for MockWindow {
            fn set_position(&self, pos: tauri::PhysicalPosition<i32>) {
                self.ops.borrow_mut().push("set_position");
                *self.pos.borrow_mut() = pos;
            }
            fn set_size(&self, size: tauri::PhysicalSize<u32>) {
                self.ops.borrow_mut().push("set_size");
                if *self.drift_first_size.borrow() {
                    *self.drift_first_size.borrow_mut() = false;
                    // Simulate WM_DPICHANGED rescaling the first set_size by 1.5x.
                    *self.size.borrow_mut() =
                        tauri::PhysicalSize::new((size.width * 3) / 2, (size.height * 3) / 2);
                } else {
                    *self.size.borrow_mut() = size;
                }
            }
            fn maximize(&self) {
                self.ops.borrow_mut().push("maximize");
                *self.maximized.borrow_mut() = true;
            }
            fn unmaximize(&self) {
                self.ops.borrow_mut().push("unmaximize");
                *self.maximized.borrow_mut() = false;
            }
            fn is_maximized(&self) -> bool {
                *self.maximized.borrow()
            }
            fn current_outer_position(&self) -> Option<tauri::PhysicalPosition<i32>> {
                Some(*self.pos.borrow())
            }
            fn current_inner_size(&self) -> Option<tauri::PhysicalSize<u32>> {
                Some(*self.size.borrow())
            }
        }

        let mock = MockWindow {
            ops: RefCell::new(Vec::new()),
            drift_first_size: RefCell::new(true),
            maximized: RefCell::new(true),
            pos: RefCell::new(tauri::PhysicalPosition::new(0, 0)),
            size: RefCell::new(tauri::PhysicalSize::new(800, 600)),
        };
        let saved = SavedMainGeometry {
            position: tauri::PhysicalPosition::new(-1920, 0),
            size: tauri::PhysicalSize::new(3840, 1080),
            was_maximized: false,
        };
        restore_saved_main_geometry(&mock, &saved);
        assert_eq!(
            *mock.ops.borrow(),
            vec!["unmaximize", "set_position", "set_size", "set_size"]
        );
        assert_eq!(*mock.pos.borrow(), saved.position);
        assert_eq!(*mock.size.borrow(), saved.size);

        // Maximized restore from unmaximized modal moves to original monitor BEFORE maximizing.
        let mock_max = MockWindow {
            ops: RefCell::new(Vec::new()),
            drift_first_size: RefCell::new(false),
            maximized: RefCell::new(false),
            pos: RefCell::new(tauri::PhysicalPosition::new(0, 0)),
            size: RefCell::new(tauri::PhysicalSize::new(800, 600)),
        };
        restore_saved_main_geometry(
            &mock_max,
            &SavedMainGeometry {
                position: tauri::PhysicalPosition::new(1920, 0),
                size: tauri::PhysicalSize::new(1920, 1080),
                was_maximized: true,
            },
        );
        assert_eq!(*mock_max.ops.borrow(), vec!["set_position", "maximize"]);

        // Cross-monitor maximized-to-maximized restore MUST unmaximize before set_position.
        let mock_cross_max = MockWindow {
            ops: RefCell::new(Vec::new()),
            drift_first_size: RefCell::new(false),
            maximized: RefCell::new(true),
            pos: RefCell::new(tauri::PhysicalPosition::new(0, 0)),
            size: RefCell::new(tauri::PhysicalSize::new(1920, 1080)),
        };
        restore_saved_main_geometry(
            &mock_cross_max,
            &SavedMainGeometry {
                position: tauri::PhysicalPosition::new(1920, 0),
                size: tauri::PhysicalSize::new(1920, 1080),
                was_maximized: true,
            },
        );
        assert_eq!(
            *mock_cross_max.ops.borrow(),
            vec!["unmaximize", "set_position", "maximize"]
        );
    }

    #[test]
    fn sanitize_saved_main_geometry_rejects_iconic_and_zero_bounds() {
        let iconic = sanitize_saved_main_geometry(
            Some(tauri::PhysicalPosition::new(-32000, -32000)),
            Some(tauri::PhysicalSize::new(0, 0)),
            false,
        );
        assert_eq!(iconic.position, DEFAULT_MAIN_POSITION);
        assert_eq!(iconic.size, DEFAULT_MAIN_SIZE);

        let collapsed = sanitize_saved_main_geometry(
            Some(tauri::PhysicalPosition::new(-1920, 120)),
            Some(tauri::PhysicalSize::new(160, 28)),
            false,
        );
        assert_eq!(collapsed.position, tauri::PhysicalPosition::new(-1920, 120));
        assert_eq!(collapsed.size, DEFAULT_MAIN_SIZE);

        let normal = sanitize_saved_main_geometry(
            Some(tauri::PhysicalPosition::new(-1920, 120)),
            Some(tauri::PhysicalSize::new(900, 700)),
            true,
        );
        assert_eq!(normal.position, tauri::PhysicalPosition::new(-1920, 120));
        assert_eq!(normal.size, tauri::PhysicalSize::new(900, 700));
        assert!(normal.was_maximized);
    }

    #[test]
    fn in_place_settings_wardrobe_preview_only_toggles_stage_suppression() {
        assert_eq!(
            decide_in_place_settings_stage_action(true, false, true),
            InPlaceWardrobeStageAction::LiftStageSuppression
        );
        assert_eq!(
            decide_in_place_settings_stage_action(true, false, false),
            InPlaceWardrobeStageAction::RestoreStageSuppression
        );
        assert_eq!(
            decide_in_place_settings_stage_action(true, true, true),
            InPlaceWardrobeStageAction::NotInPlaceSettings
        );
        assert_eq!(
            decide_in_place_settings_stage_action(false, false, true),
            InPlaceWardrobeStageAction::NotInPlaceSettings
        );
    }

    #[test]
    fn companion_hides_for_settings_and_theater_except_during_wardrobe_preview() {
        assert!(!should_hide_companion_for_state(false, false, false));
        assert!(should_hide_companion_for_state(true, false, false));
        assert!(!should_hide_companion_for_state(true, false, true));
        assert!(should_hide_companion_for_state(false, true, false));
        assert!(should_hide_companion_for_state(true, true, true));
    }

    #[test]
    fn existing_visible_requests_restore_in_order_and_hidden_requests_do_nothing() {
        #[derive(Default)]
        struct Fixture(std::cell::RefCell<Vec<&'static str>>);
        impl ExistingWindow for Fixture {
            fn show(&self) -> Result<()> {
                self.0.borrow_mut().push("show");
                Ok(())
            }
            fn unminimize(&self) -> Result<()> {
                self.0.borrow_mut().push("unminimize");
                Ok(())
            }
            fn focus(&self) -> Result<()> {
                self.0.borrow_mut().push("focus");
                Ok(())
            }
        }
        let fixture = Fixture::default();
        present_existing(&fixture, false).unwrap();
        assert!(fixture.0.borrow().is_empty());
        present_existing(&fixture, true).unwrap();
        assert_eq!(*fixture.0.borrow(), vec!["show", "unminimize", "focus"]);
    }

    #[test]
    fn clamp_size_to_work_area_protects_high_dpi_laptops_and_falls_back_cleanly() {
        // 150%-scaled 1080p laptop: logical 1280x720 minus ~40px taskbar = 1280x680 work area.
        let (w150, h150) = clamp_size_to_work_area(
            1440.0,
            900.0,
            960.0,
            620.0,
            Some((1280.0, 680.0)),
            THEATER_WORK_AREA_DEFAULT_RATIO,
        );
        assert_eq!((w150, h150), (1177.0, 625.0));

        // 125%-scaled 1080p laptop: logical 1536x824 work area.
        let (w125, h125) = clamp_size_to_work_area(
            1440.0,
            900.0,
            960.0,
            620.0,
            Some((1536.0, 824.0)),
            THEATER_WORK_AREA_DEFAULT_RATIO,
        );
        assert_eq!((w125, h125), (1413.0, 758.0));

        // 100% 1080p desktop: 1440x900 fits within 92% of 1920x1040 cleanly.
        let (w100, h100) = clamp_size_to_work_area(
            1440.0,
            900.0,
            960.0,
            620.0,
            Some((1920.0, 1040.0)),
            THEATER_WORK_AREA_DEFAULT_RATIO,
        );
        assert_eq!((w100, h100), (1440.0, 900.0));

        // Unavailable monitor info falls back to requested dimensions clamped by min size.
        let (w_none, h_none) = clamp_size_to_work_area(
            1440.0,
            900.0,
            960.0,
            620.0,
            None,
            THEATER_WORK_AREA_DEFAULT_RATIO,
        );
        assert_eq!((w_none, h_none), (1440.0, 900.0));
    }

    #[test]
    fn sanitize_saved_theater_geometry_preserves_normal_size_on_maximize_and_rejects_collapsed() {
        let normal = sanitize_saved_theater_geometry(
            Some((1520.0, 920.0)),
            false,
            None,
            (1440.0, 900.0),
            (960.0, 620.0),
        )
        .expect("valid unmaximized size should persist");
        assert_eq!(
            normal,
            SavedTheaterGeometry {
                width: 1520.0,
                height: 920.0,
                was_maximized: false,
            }
        );

        // Closing while maximized keeps the previous normal dimensions and flips was_maximized.
        let maximized = sanitize_saved_theater_geometry(
            Some((1920.0, 1040.0)),
            true,
            Some(normal),
            (1440.0, 900.0),
            (960.0, 620.0),
        )
        .expect("maximized close should persist");
        assert_eq!(
            maximized,
            SavedTheaterGeometry {
                width: 1520.0,
                height: 920.0,
                was_maximized: true,
            }
        );

        // Collapsed/iconic unmaximized sizes are rejected.
        assert!(sanitize_saved_theater_geometry(
            Some((160.0, 28.0)),
            false,
            Some(normal),
            (1440.0, 900.0),
            (960.0, 620.0),
        )
        .is_none());

        // JSON round-trip check.
        let serialized = serde_json::to_string(&maximized).unwrap();
        let deserialized: SavedTheaterGeometry = serde_json::from_str(&serialized).unwrap();
        assert_eq!(deserialized, maximized);
    }

    #[test]
    fn topmost_enforcement_catches_stale_tao_cache_when_win32_ex_topmost_drifts() {
        // Exact live PID 10268 regression: desired=false, Tao cached=false, real Win32=Some(true).
        assert!(needs_topmost_enforcement(false, false, Some(true)));
        // Both Tao and Win32 agree non-topmost -> no-op.
        assert!(!needs_topmost_enforcement(false, false, Some(false)));
        // Tao cached=true while Win32 already false -> still reconcile Tao cache.
        assert!(needs_topmost_enforcement(false, true, Some(false)));
        // Non-Windows (`None`) falls back cleanly to Tao cached state.
        assert!(!needs_topmost_enforcement(false, false, None));
        assert!(needs_topmost_enforcement(false, true, None));
        // Desired topmost=true with Win32=Some(false) -> enforce promotion.
        assert!(needs_topmost_enforcement(true, true, Some(false)));
        assert!(!needs_topmost_enforcement(true, true, Some(true)));
    }

    #[test]
    fn transparent_borderless_window_disables_native_shadow() {
        let companion_main = WindowDescriptor {
            id: "main".into(),
            title: "Elaina".into(),
            url: "index.html".into(),
            width: 850.0,
            height: 650.0,
            min_width: Some(480.0),
            min_height: Some(360.0),
            resizable: true,
            transparent: true,
            decorations: false,
            always_on_top: true,
        };
        assert!(
            !companion_main.uses_native_shadow(),
            "transparent borderless Companion overlay must not request Windows DWM shadow/frame"
        );

        let opaque_dialog = WindowDescriptor {
            transparent: false,
            decorations: true,
            ..companion_main.clone()
        };
        assert!(opaque_dialog.uses_native_shadow());

        let opaque_frameless = WindowDescriptor {
            transparent: false,
            decorations: false,
            ..companion_main
        };
        assert!(opaque_frameless.uses_native_shadow());
    }
}
