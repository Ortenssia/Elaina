//! Embedded Windows Direct3D 11 + DirectComposition character stage controller
//! for Route 2 integration inside `elaina-tauri`.
//!
//! Creates a 100% click-through (`WS_EX_TRANSPARENT | WS_EX_NOACTIVATE`), visual-only
//! DirectComposition window glued immediately behind the transparent Tauri `main`
//! window (`SetWindowPos(stage_hwnd, main_hwnd, ...)`). All input, drag, hover,
//! bubbles, brooch folio, and rich UI stay owned by the React overlay while WebView2
//! runs zero 60 FPS character canvas loops and decodes zero character PNGs.

use crate::d3d11_renderer::D3D11StageRenderer;
use crate::layout::{load_outfit, LoadedOutfit};
use crate::mask::AlphaMask;
use crate::motion::{AmbientPosture, MouthShapeFrame, StageMotion};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::DirectComposition::{
    DCompositionCreateDevice, IDCompositionDevice, IDCompositionTarget, IDCompositionVisual,
};
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetCursorPos, GetWindow,
    GetWindowLongW, IsIconic, IsWindow, IsWindowVisible, PeekMessageW, RegisterClassExW,
    SetWindowPos, ShowWindow, TranslateMessage, CS_HREDRAW, CS_VREDRAW, GWL_EXSTYLE, GW_HWNDNEXT,
    HWND_NOTOPMOST, HWND_TOPMOST, MSG, PM_REMOVE, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SW_HIDE, WNDCLASSEXW, WS_EX_NOACTIVATE,
    WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

#[derive(Debug, Clone)]
pub struct EmbeddedStageUpdate {
    pub owner_hwnd: isize,
    pub visible: bool,
    pub css_left: f32,
    pub css_top: f32,
    pub css_width: f32,
    pub css_height: f32,
    pub css_pixel_ratio: f32,
    pub layout_path: Option<PathBuf>,
    pub mood: Option<String>,
    pub motion_group: Option<String>,
    pub ambient_posture: Option<String>,
    pub speech_text: Option<String>,
    pub mouth_open: Option<f32>,
    pub mouth_form: Option<f32>,
    pub audio_active: Option<bool>,
    pub audio_wav_path: Option<PathBuf>,
    pub audio_playback_nonce: Option<u64>,
    pub mount_epoch: Option<u64>,
}

#[derive(Debug, Clone)]
pub struct EmbeddedStageReply {
    pub status: &'static str,
    pub adapter_name: String,
    pub outfit_revision: u64,
    pub mask_aspect: f32,
    pub hit_rects: Option<Vec<[f32; 4]>>,
    pub hit_part_rects: Option<Vec<[f32; 5]>>,
    pub error: Option<String>,
}

const MAX_D3D11_RECOVERY_ATTEMPTS: u32 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RecoveryAction {
    Retry { attempt: u32, backoff_ms: u64 },
    GiveUpDegraded,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct D3D11RecoveryTracker {
    pub consecutive_failures: u32,
    pub degraded_unrecoverable: bool,
}

impl D3D11RecoveryTracker {
    pub(crate) fn record_failure(&mut self, max_attempts: u32) -> RecoveryAction {
        let limit = max_attempts.max(1);
        self.consecutive_failures = self.consecutive_failures.saturating_add(1);
        if self.consecutive_failures <= limit {
            let backoff_ms = 120u64.saturating_mul(1u64 << (self.consecutive_failures - 1).min(4));
            RecoveryAction::Retry {
                attempt: self.consecutive_failures,
                backoff_ms,
            }
        } else {
            self.degraded_unrecoverable = true;
            RecoveryAction::GiveUpDegraded
        }
    }

    pub(crate) fn record_success(&mut self) {
        self.consecutive_failures = 0;
        self.degraded_unrecoverable = false;
    }

    pub(crate) fn reset_for_manual_wake(&mut self) {
        self.consecutive_failures = 0;
        self.degraded_unrecoverable = false;
    }
}

const TOPMOST_REASSERT_COOLDOWN: Duration = Duration::from_millis(150);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ZOrderAction {
    /// Already visible, properly Z-ordered, and same geometry — do nothing.
    NoOp,
    /// Already visible and properly Z-ordered in the topmost band; update geometry with `SWP_NOZORDER`.
    MoveNoZOrder,
    /// `owner_topmost == true`: promote `stage_hwnd` to `HWND_TOPMOST` with target geometry and
    /// asynchronously raise `owner_hwnd` above it via `SWP_ASYNCWINDOWPOS`. Never calls
    /// `SetWindowPos(stage_hwnd, Some(owner_hwnd), ...)` which causes Win32 `user32` to strip
    /// `WS_EX_TOPMOST` whenever `owner_hwnd` is the last window in the topmost Z-band.
    PromotePairTopmost,
    /// `owner_topmost == false`: place `stage_hwnd` directly under `owner_hwnd` in the normal Z-band.
    InsertAfterOwner { demote_first: bool },
}

pub(crate) fn choose_z_order_action(
    owner_topmost: bool,
    stage_topmost: bool,
    stage_visible: bool,
    geom_changed: bool,
    z_drifted: bool,
    need_reassert: bool,
    topmost_cooldown_active: bool,
) -> ZOrderAction {
    let topmost_changed = owner_topmost != stage_topmost;
    if owner_topmost {
        let effective_z_drifted = z_drifted && !topmost_cooldown_active;
        if !stage_visible
            || !stage_topmost
            || topmost_changed
            || need_reassert
            || effective_z_drifted
        {
            ZOrderAction::PromotePairTopmost
        } else if geom_changed {
            ZOrderAction::MoveNoZOrder
        } else {
            ZOrderAction::NoOp
        }
    } else if !stage_visible || geom_changed || z_drifted || topmost_changed || need_reassert {
        ZOrderAction::InsertAfterOwner {
            demote_first: stage_topmost,
        }
    } else {
        ZOrderAction::NoOp
    }
}

pub(crate) fn compute_effective_visibility(visible: bool, modal_suppressed: bool) -> bool {
    visible && !modal_suppressed
}

/// Reconcile frontend-reported `css_ratio` (`window.devicePixelRatio`) with the live Win32
/// `GetDpiForWindow(owner_hwnd)` scale factor so dragging `main` across mixed-DPI dual monitors
/// never mis-scales or offsets `stage_hwnd` due to a stale `css_ratio`.
pub(crate) fn resolve_effective_stage_scale(css_ratio: f32, win_dpi: u32) -> f32 {
    let win_scale = win_dpi.max(96) as f32 / 96.0;
    if css_ratio.is_finite() && css_ratio >= 0.5 && (css_ratio - win_scale).abs() <= 0.05 {
        css_ratio
    } else {
        win_scale
    }
}

struct SharedControl {
    control_version: u64,
    owner_hwnd: isize,
    visible: bool,
    active_mount_epoch: u64,
    force_reassert_visibility: bool,
    recovery_reset_requested: bool,
    css_left: f32,
    css_top: f32,
    css_width: f32,
    css_height: f32,
    css_pixel_ratio: f32,
    desired_layout_path: Option<PathBuf>,
    mood: String,
    pending_motion_group: Option<String>,
    ambient_posture: String,
    pending_speech_text: Option<String>,
    mouth_open: f32,
    mouth_form: f32,
    audio_active: bool,
    audio_wav_path: Option<PathBuf>,
    audio_playback_nonce: u64,
    // Read-back state populated by the D3D11 stage thread
    loaded_layout_path: Option<PathBuf>,
    outfit_revision: u64,
    adapter_name: String,
    mask_aspect: f32,
    hit_rects: Vec<[f32; 4]>,
    hit_part_rects: Vec<[f32; 5]>,
    stage_screen_rect: Option<(i32, i32, u32, u32)>,
    degraded_unrecoverable: bool,
    last_error: Option<String>,
}

impl Default for SharedControl {
    fn default() -> Self {
        Self {
            control_version: 0,
            owner_hwnd: 0,
            visible: false,
            active_mount_epoch: 0,
            force_reassert_visibility: false,
            recovery_reset_requested: false,
            css_left: 0.0,
            css_top: 0.0,
            css_width: 330.0,
            css_height: 500.0,
            css_pixel_ratio: 1.0,
            desired_layout_path: None,
            mood: "Normal".to_string(),
            pending_motion_group: None,
            ambient_posture: "idle_calm".to_string(),
            pending_speech_text: None,
            mouth_open: 0.0,
            mouth_form: 0.0,
            audio_active: false,
            audio_wav_path: None,
            audio_playback_nonce: 0,
            loaded_layout_path: None,
            outfit_revision: 0,
            adapter_name: String::new(),
            mask_aspect: 0.66,
            hit_rects: Vec::new(),
            hit_part_rects: Vec::new(),
            stage_screen_rect: None,
            degraded_unrecoverable: false,
            last_error: None,
        }
    }
}

impl SharedControl {
    /// Apply an unmount/manual hide request, ignoring stale unmount hides whose `mount_epoch`
    /// is older than `active_mount_epoch`.
    pub(crate) fn apply_hide_with_epoch(&mut self, mount_epoch: Option<u64>) -> bool {
        if let Some(epoch) = mount_epoch {
            if epoch < self.active_mount_epoch {
                return false;
            }
        }
        self.visible = false;
        self.mouth_open = 0.0;
        self.mouth_form = 0.0;
        self.audio_active = false;
        self.audio_wav_path = None;
        self.audio_playback_nonce = 0;
        self.stage_screen_rect = None;
        self.control_version = self.control_version.wrapping_add(1);
        true
    }

    /// Update `desired_layout_path`, clearing any stale `last_error` from a previous
    /// failed outfit load so `sync()` does not abort its outfit-switch Condvar wait early.
    /// Returns `true` when `loaded_layout_path` does not yet match `path`.
    pub(crate) fn update_desired_layout_path(&mut self, path: &PathBuf) -> bool {
        if self.desired_layout_path.as_ref() != Some(path) {
            self.desired_layout_path = Some(path.clone());
            self.last_error = None;
        }
        self.loaded_layout_path.as_ref() != Some(path)
    }
}

pub struct EmbeddedNativeStage {
    shared: Arc<Mutex<SharedControl>>,
    modal_suppressed: Arc<AtomicBool>,
    outfit_ready_cv: Arc<Condvar>,
    stop: Arc<AtomicBool>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

impl EmbeddedNativeStage {
    pub fn start() -> Self {
        let shared = Arc::new(Mutex::new(SharedControl::default()));
        let modal_suppressed = Arc::new(AtomicBool::new(false));
        let outfit_ready_cv = Arc::new(Condvar::new());
        let stop = Arc::new(AtomicBool::new(false));
        let shared_bg = Arc::clone(&shared);
        let modal_bg = Arc::clone(&modal_suppressed);
        let cv_bg = Arc::clone(&outfit_ready_cv);
        let stop_bg = Arc::clone(&stop);

        let worker = thread::Builder::new()
            .name("elaina-d3d11-stage".into())
            .spawn(move || run_embedded_stage_thread(shared_bg, modal_bg, cv_bg, stop_bg))
            .ok();

        Self {
            shared,
            modal_suppressed,
            outfit_ready_cv,
            stop,
            worker: Mutex::new(worker),
        }
    }

    pub fn sync(&self, update: EmbeddedStageUpdate, client_known_revision: u64) -> EmbeddedStageReply {
        let mut need_wait_for_outfit = false;
        let requested_path = update.layout_path.clone();

        if let Ok(mut guard) = self.shared.lock() {
            if let Some(epoch) = update.mount_epoch {
                if epoch < guard.active_mount_epoch {
                    // Drop stale sync from an unmounted component instance.
                    drop(guard);
                    return self.current_reply(client_known_revision);
                }
                if epoch > guard.active_mount_epoch {
                    guard.active_mount_epoch = epoch;
                }
            }
            if update.owner_hwnd != 0 {
                guard.owner_hwnd = update.owner_hwnd;
            }
            guard.visible = update.visible;
            if update.css_width.is_finite() && update.css_width > 4.0 {
                guard.css_left = update.css_left;
                guard.css_top = update.css_top;
                guard.css_width = update.css_width;
                guard.css_height = update.css_height;
            }
            if update.css_pixel_ratio.is_finite() && (0.5..=6.0).contains(&update.css_pixel_ratio) {
                guard.css_pixel_ratio = update.css_pixel_ratio;
            }
            if let Some(ref path) = requested_path {
                if guard.update_desired_layout_path(path) {
                    need_wait_for_outfit = true;
                }
            }
            if let Some(mood) = update.mood {
                guard.mood = mood;
            }
            if let Some(group) = update.motion_group {
                if !group.is_empty() && !group.eq_ignore_ascii_case("Idle") {
                    guard.pending_motion_group = Some(group);
                }
            }
            if let Some(posture) = update.ambient_posture {
                guard.ambient_posture = posture;
            }
            if let Some(speech) = update.speech_text {
                if !speech.is_empty() {
                    guard.pending_speech_text = Some(speech);
                }
            }
            if let Some(mouth) = update.mouth_open {
                guard.mouth_open = mouth.clamp(0.0, 1.0);
            }
            if let Some(form) = update.mouth_form {
                guard.mouth_form = form.clamp(-1.0, 1.0);
            }
            if let Some(active) = update.audio_active {
                guard.audio_active = active;
                if !active {
                    guard.mouth_open = 0.0;
                    guard.mouth_form = 0.0;
                    guard.audio_wav_path = None;
                }
            }
            if let Some(nonce) = update.audio_playback_nonce {
                guard.audio_playback_nonce = nonce;
                if nonce == 0 {
                    guard.audio_wav_path = None;
                } else if let Some(path) = update.audio_wav_path {
                    guard.audio_wav_path = Some(path);
                }
            } else if let Some(path) = update.audio_wav_path {
                guard.audio_wav_path = Some(path);
            }
            guard.control_version = guard.control_version.wrapping_add(1);
        }
        self.outfit_ready_cv.notify_all();

        // Wait on Condvar (zero 8ms polling) when loading/switching outfits so the caller receives
        // fresh silhouette hit_rects in the same IPC response immediately upon GPU upload.
        if need_wait_for_outfit {
            let deadline = Instant::now() + Duration::from_millis(3500);
            if let Ok(mut guard) = self.shared.lock() {
                while guard.loaded_layout_path.as_ref() != requested_path.as_ref()
                    && guard.last_error.is_none()
                    && !self.stop.load(Ordering::Relaxed)
                {
                    let Some(remaining) = deadline.checked_duration_since(Instant::now()) else {
                        break;
                    };
                    let Ok((g, timeout_res)) = self.outfit_ready_cv.wait_timeout(guard, remaining)
                    else {
                        break;
                    };
                    guard = g;
                    if timeout_res.timed_out() {
                        break;
                    }
                }
            }
        }

        self.current_reply(client_known_revision)
    }

    fn current_reply(&self, client_known_revision: u64) -> EmbeddedStageReply {
        match self.shared.lock() {
            Ok(guard) => {
                let include_rects = guard.outfit_revision != 0
                    && guard.outfit_revision != client_known_revision;
                let status = if guard.degraded_unrecoverable
                    || (guard.last_error.is_some() && guard.outfit_revision == 0)
                {
                    "degraded"
                } else {
                    "supported"
                };
                EmbeddedStageReply {
                    status,
                    adapter_name: guard.adapter_name.clone(),
                    outfit_revision: guard.outfit_revision,
                    mask_aspect: guard.mask_aspect,
                    hit_rects: if include_rects {
                        Some(guard.hit_rects.clone())
                    } else {
                        None
                    },
                    hit_part_rects: if include_rects {
                        Some(guard.hit_part_rects.clone())
                    } else {
                        None
                    },
                    error: guard.last_error.clone(),
                }
            }
            Err(_) => EmbeddedStageReply {
                status: "degraded",
                adapter_name: String::new(),
                outfit_revision: 0,
                mask_aspect: 0.66,
                hit_rects: None,
                hit_part_rects: None,
                error: Some("native stage lock poisoned".into()),
            },
        }
    }

    pub fn hide(&self) {
        self.hide_with_epoch(None);
    }

    pub fn hide_with_epoch(&self, mount_epoch: Option<u64>) -> bool {
        let applied = if let Ok(mut guard) = self.shared.lock() {
            guard.apply_hide_with_epoch(mount_epoch)
        } else {
            false
        };
        if applied {
            self.outfit_ready_cv.notify_all();
        }
        applied
    }

    /// Separate in-place modal suppression from logical `SharedControl.visible` so opening
    /// Theater/Settings hides `stage_hwnd` without clobbering `visible`, and closing the modal
    /// immediately restores `stage_hwnd` from Rust even if frontend events race.
    pub fn set_modal_suppressed(&self, suppressed: bool) {
        self.modal_suppressed.store(suppressed, Ordering::SeqCst);
        if let Ok(mut guard) = self.shared.lock() {
            if suppressed {
                guard.mouth_open = 0.0;
                guard.mouth_form = 0.0;
                guard.audio_active = false;
                guard.audio_wav_path = None;
                guard.audio_playback_nonce = 0;
                guard.stage_screen_rect = None;
            } else {
                guard.force_reassert_visibility = true;
            }
            guard.control_version = guard.control_version.wrapping_add(1);
        }
        self.outfit_ready_cv.notify_all();
    }

    pub fn is_modal_suppressed(&self) -> bool {
        self.modal_suppressed.load(Ordering::Acquire)
    }

    /// Wake the native stage after `Alt+Tab` focus or tray restore: clears modal suppression,
    /// reasserts Win32 visibility & Z-order, and grants a fresh D3D11 recovery attempt if
    /// previously degraded.
    pub fn wake(&self) {
        self.modal_suppressed.store(false, Ordering::SeqCst);
        if let Ok(mut guard) = self.shared.lock() {
            guard.force_reassert_visibility = true;
            if guard.degraded_unrecoverable {
                guard.degraded_unrecoverable = false;
                guard.recovery_reset_requested = true;
            }
            guard.control_version = guard.control_version.wrapping_add(1);
        }
        self.outfit_ready_cv.notify_all();
    }

    /// Authoritative screen-space hit-test directly against the live D3D11 stage's
    /// positioned Win32 screen rect and exact AlphaMask `hit_rects`. Self-heals
    /// click-through even if WebView2 misses a visibility/resize sync.
    pub fn hit_test_screen_point(&self, screen_x: i32, screen_y: i32) -> bool {
        let Ok(guard) = self.shared.lock() else {
            return false;
        };
        let suppressed = self.modal_suppressed.load(Ordering::Acquire);
        if !compute_effective_visibility(guard.visible, suppressed)
            || guard.degraded_unrecoverable
            || guard.hit_rects.is_empty()
        {
            return false;
        }
        let Some(rect) = guard.stage_screen_rect else {
            return false;
        };
        hit_test_normalized_letterbox(rect, guard.mask_aspect, &guard.hit_rects, screen_x, screen_y)
    }

    pub fn shutdown(&self) {
        self.stop.store(true, Ordering::SeqCst);
        self.outfit_ready_cv.notify_all();
        if let Ok(mut w) = self.worker.lock() {
            if let Some(handle) = w.take() {
                let _ = handle.join();
            }
        }
    }
}

impl Drop for EmbeddedNativeStage {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn parse_ambient_posture(name: &str) -> AmbientPosture {
    match name {
        "focused_accompany" => AmbientPosture::FocusedAccompany,
        "music_sway" => AmbientPosture::MusicSway,
        "late_night_drowsy" => AmbientPosture::LateNightDrowsy,
        "eyes_closed" => AmbientPosture::EyesClosed,
        "listening" => AmbientPosture::Listening,
        "curiously_watching" => AmbientPosture::CuriouslyWatching,
        _ => AmbientPosture::IdleCalm,
    }
}

unsafe extern "system" fn embedded_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

fn create_overlay_stage_window() -> Result<HWND, String> {
    unsafe {
        let hinstance = GetModuleHandleW(None).map_err(|e| format!("GetModuleHandleW: {e}"))?;
        let class_name = w!("ElainaEmbeddedD3D11Stage");
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(embedded_wnd_proc),
            hInstance: hinstance.into(),
            lpszClassName: class_name,
            ..Default::default()
        };
        let _ = RegisterClassExW(&wc);

        // 100% click-through visual surface: never intercepts clicks or steals focus.
        let hwnd = CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP
                | WS_EX_TRANSPARENT
                | WS_EX_NOACTIVATE
                | WS_EX_TOOLWINDOW,
            class_name,
            w!("Elaina Native D3D11 Stage"),
            WS_POPUP,
            -32000,
            -32000,
            330,
            500,
            None,
            None,
            Some(hinstance.into()),
            None,
        )
        .map_err(|e| format!("CreateWindowExW failed: {e}"))?;
        Ok(hwnd)
    }
}

fn create_dcomp_pipeline(
    stage_hwnd: HWND,
) -> Result<(IDCompositionDevice, IDCompositionTarget, IDCompositionVisual), String> {
    let dcomp_device: IDCompositionDevice = unsafe {
        DCompositionCreateDevice::<Option<&IDXGIDevice>, IDCompositionDevice>(None)
            .map_err(|e| format!("DCompositionCreateDevice failed: {e}"))?
    };
    let dcomp_target: IDCompositionTarget = unsafe {
        dcomp_device
            .CreateTargetForHwnd(stage_hwnd, true)
            .map_err(|e| format!("CreateTargetForHwnd failed: {e}"))?
    };
    let dcomp_visual: IDCompositionVisual = unsafe {
        dcomp_device
            .CreateVisual()
            .map_err(|e| format!("CreateVisual failed: {e}"))?
    };
    unsafe {
        dcomp_target
            .SetRoot(&dcomp_visual)
            .map_err(|e| format!("SetRoot failed: {e}"))?;
        dcomp_device
            .Commit()
            .map_err(|e| format!("DirectComposition initial Commit failed: {e}"))?;
    }
    Ok((dcomp_device, dcomp_target, dcomp_visual))
}

fn run_embedded_stage_thread(
    shared: Arc<Mutex<SharedControl>>,
    modal_suppressed: Arc<AtomicBool>,
    outfit_ready_cv: Arc<Condvar>,
    stop: Arc<AtomicBool>,
) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }

    if let Err(err) = run_embedded_stage_loop(&shared, &modal_suppressed, &outfit_ready_cv, &stop) {
        if let Ok(mut g) = shared.lock() {
            g.degraded_unrecoverable = true;
            g.last_error = Some(err);
        }
        outfit_ready_cv.notify_all();
    }

    unsafe {
        CoUninitialize();
    }
}

fn run_embedded_stage_loop(
    shared: &Arc<Mutex<SharedControl>>,
    modal_suppressed: &Arc<AtomicBool>,
    outfit_ready_cv: &Arc<Condvar>,
    stop: &Arc<AtomicBool>,
) -> Result<(), String> {
    let stage_hwnd = create_overlay_stage_window()?;
    let (mut dcomp_device, mut dcomp_target, mut dcomp_visual) = create_dcomp_pipeline(stage_hwnd)?;

    let mut renderer: Option<D3D11StageRenderer> = None;
    let mut active_outfit: Option<LoadedOutfit> = None;
    let mut active_path: Option<PathBuf> = None;
    let mut recovery = D3D11RecoveryTracker::default();
    let mut motion = StageMotion::default();
    let mut last_mood = String::from("Normal");
    let mut last_posture = String::from("idle_calm");
    let mut active_timeline: Option<(u64, crate::audio::LipSyncTimeline, Instant)> = None;
    let pending_timeline: Arc<Mutex<Option<(u64, crate::audio::LipSyncTimeline, Instant)>>> =
        Arc::new(Mutex::new(None));
    let mut last_timeline_nonce: u64 = 0;

    // Cached local copies of SharedControl fields: only refreshed when `control_version` changes
    // (zero per-frame heap String/PathBuf clones during steady-state rendering).
    let mut seen_control_version: u64 = u64::MAX;
    let mut owner_raw: isize = 0;
    let mut want_visible = false;
    let mut css_left = 0.0f32;
    let mut css_top = 0.0f32;
    let mut css_width = 330.0f32;
    let mut css_height = 500.0f32;
    let mut css_ratio = 1.0f32;
    let mut desired_path: Option<PathBuf> = None;
    let mut mood = String::from("Normal");
    let mut posture = String::from("idle_calm");
    let mut mouth_open = 0.0f32;
    let mut mouth_form = 0.0f32;
    let mut audio_active = false;
    let mut audio_wav_path: Option<PathBuf> = None;
    let mut audio_playback_nonce: u64 = 0;

    let mut stage_visible = false;
    let mut force_reassert_visibility = false;
    let mut last_topmost_reassert: Option<Instant> = None;
    let mut last_pos: Option<(i32, i32, u32, u32)> = None;
    let mut prev_stage_origin: Option<(i32, i32)> = None;
    let mut prev_cursor_pos: Option<(i32, i32)> = None;
    let mut last_frame = Instant::now();
    let mut msg = MSG::default();

    while !stop.load(Ordering::Relaxed) {
        unsafe {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }

        let mut pending_motion: Option<String> = None;
        let mut pending_speech: Option<String> = None;
        match shared.lock() {
            Ok(mut g) => {
                if g.control_version != seen_control_version {
                    seen_control_version = g.control_version;
                    owner_raw = g.owner_hwnd;
                    want_visible = g.visible;
                    if g.force_reassert_visibility {
                        g.force_reassert_visibility = false;
                        force_reassert_visibility = true;
                    }
                    if g.recovery_reset_requested {
                        g.recovery_reset_requested = false;
                        recovery.reset_for_manual_wake();
                    }
                    css_left = g.css_left;
                    css_top = g.css_top;
                    css_width = g.css_width;
                    css_height = g.css_height;
                    css_ratio = g.css_pixel_ratio;
                    if desired_path != g.desired_layout_path {
                        desired_path = g.desired_layout_path.clone();
                    }
                    if mood != g.mood {
                        mood.clone_from(&g.mood);
                    }
                    pending_motion = g.pending_motion_group.take();
                    if posture != g.ambient_posture {
                        posture.clone_from(&g.ambient_posture);
                    }
                    pending_speech = g.pending_speech_text.take();
                    mouth_open = g.mouth_open;
                    mouth_form = g.mouth_form;
                    audio_active = g.audio_active;
                    if audio_wav_path != g.audio_wav_path {
                        audio_wav_path = g.audio_wav_path.clone();
                    }
                    audio_playback_nonce = g.audio_playback_nonce;
                }
            }
            Err(_) => break,
        }

        // Load or hot-swap outfit whenever desired_path changes (or after manual wake resets recovery).
        if !recovery.degraded_unrecoverable {
            if let Some(ref path) = desired_path {
                if active_path.as_ref() != Some(path) || renderer.is_none() {
                    match load_outfit(path) {
                        Ok(mut loaded) => {
                            let mask = AlphaMask::from_outfit(&loaded, 480);
                            let (mask_aspect, hit_rects) = mask.normalized_hit_rects(48);
                            let hit_part_rects = mask.normalized_hit_part_rects(48);
                            let init_w = (css_width * css_ratio).round().max(64.0) as u32;
                            let init_h = (css_height * css_ratio).round().max(64.0) as u32;

                            let gpu_result = if let Some(ref mut ren) = renderer {
                                ren.reload_outfit(&loaded)
                            } else {
                                match D3D11StageRenderer::new(
                                    &dcomp_visual,
                                    init_w,
                                    init_h,
                                    &loaded,
                                    None,
                                    css_ratio,
                                    false,
                                ) {
                                    Ok(ren) => {
                                        let _ = unsafe { dcomp_device.Commit() };
                                        renderer = Some(ren);
                                        Ok(())
                                    }
                                    Err(err) => Err(err),
                                }
                            };

                            match gpu_result {
                                Ok(()) => {
                                    loaded.release_cpu_textures();
                                    recovery.record_success();
                                    let adapter = renderer
                                        .as_ref()
                                        .map(|r| r.adapter_name().to_string())
                                        .unwrap_or_default();
                                    active_outfit = Some(loaded);
                                    active_path = Some(path.clone());
                                    if let Ok(mut g) = shared.lock() {
                                        g.loaded_layout_path = Some(path.clone());
                                        g.outfit_revision = g.outfit_revision.wrapping_add(1).max(1);
                                        g.adapter_name = adapter;
                                        g.mask_aspect = mask_aspect;
                                        g.hit_rects = hit_rects;
                                        g.hit_part_rects = hit_part_rects;
                                        g.degraded_unrecoverable = false;
                                        g.last_error = None;
                                    }
                                    outfit_ready_cv.notify_all();
                                }
                                Err(err) => {
                                    let action = recovery.record_failure(MAX_D3D11_RECOVERY_ATTEMPTS);
                                    if matches!(action, RecoveryAction::GiveUpDegraded) {
                                        unsafe {
                                            let _ = ShowWindow(stage_hwnd, SW_HIDE);
                                        }
                                        stage_visible = false;
                                    }
                                    if let Ok(mut g) = shared.lock() {
                                        if matches!(action, RecoveryAction::GiveUpDegraded) {
                                            g.degraded_unrecoverable = true;
                                            g.stage_screen_rect = None;
                                        }
                                        g.last_error = Some(err);
                                    }
                                    outfit_ready_cv.notify_all();
                                    if let RecoveryAction::Retry { backoff_ms, .. } = action {
                                        thread::sleep(Duration::from_millis(backoff_ms));
                                    }
                                }
                            }
                        }
                        Err(err) => {
                            if let Ok(mut g) = shared.lock() {
                                g.last_error = Some(err);
                            }
                            outfit_ready_cv.notify_all();
                        }
                    }
                }
            }
        }

        // Synchronize pre-extracted 60 Hz PCM WAV lip-sync timeline on playback start/stop
        // without blocking the D3D11 render thread on disk I/O.
        if !audio_active || audio_playback_nonce == 0 {
            if active_timeline.is_some() {
                active_timeline = None;
            }
            last_timeline_nonce = 0;
        } else {
            if audio_playback_nonce != last_timeline_nonce {
                last_timeline_nonce = audio_playback_nonce;
                active_timeline = None;
                if let Some(wav_path) = audio_wav_path.clone() {
                    let nonce = audio_playback_nonce;
                    let slot = Arc::clone(&pending_timeline);
                    let started_at = Instant::now();
                    let _ = thread::Builder::new()
                        .name("elaina-lipsync-wav".into())
                        .spawn(move || {
                            if let Ok(timeline) = crate::audio::extract_lip_sync_timeline(&wav_path, 16)
                            {
                                if let Ok(mut g) = slot.lock() {
                                    *g = Some((nonce, timeline, started_at));
                                }
                            }
                        });
                }
            }
            if let Ok(mut g) = pending_timeline.try_lock() {
                if let Some((nonce, timeline, started_at)) = g.take() {
                    if nonce == last_timeline_nonce {
                        active_timeline = Some((nonce, timeline, started_at));
                    }
                }
            }
        }

        // Apply motion state deltas.
        if mood != last_mood {
            motion.set_mood(&mood);
            last_mood.clone_from(&mood);
        }
        if posture != last_posture {
            motion.set_posture(parse_ambient_posture(&posture));
            last_posture.clone_from(&posture);
        }
        if let Some(group) = pending_motion {
            motion.trigger_motion(&group);
        }
        if !audio_active && active_timeline.is_none() {
            if let Some(speech) = pending_speech {
                motion.push_speech_text(&speech);
            }
        }

        // Check owner Tauri window visibility & minimize state.
        let owner_hwnd = HWND(owner_raw as *mut _);
        let owner_live = owner_raw != 0
            && unsafe {
                IsWindow(Some(owner_hwnd)).as_bool()
                    && IsWindowVisible(owner_hwnd).as_bool()
                    && !IsIconic(owner_hwnd).as_bool()
            };

        let suppressed = modal_suppressed.load(Ordering::Acquire);
        let should_show = compute_effective_visibility(want_visible, suppressed)
            && !recovery.degraded_unrecoverable
            && owner_live
            && renderer.is_some()
            && active_outfit.is_some();
        if !should_show {
            if stage_visible {
                unsafe {
                    let _ = ShowWindow(stage_hwnd, SW_HIDE);
                }
                stage_visible = false;
                last_topmost_reassert = None;
                if let Ok(mut g) = shared.lock() {
                    g.stage_screen_rect = None;
                }
            }
            last_frame = Instant::now();
            if let Ok(g) = shared.lock() {
                if g.control_version == seen_control_version && !stop.load(Ordering::Relaxed) {
                    let _ = outfit_ready_cv.wait_timeout(g, Duration::from_millis(60));
                }
            } else {
                thread::sleep(Duration::from_millis(60));
            }
            continue;
        }

        // Compute exact physical screen rect aligned to main_hwnd's client area.
        let mut client_origin = POINT { x: 0, y: 0 };
        let client_ok = unsafe { ClientToScreen(owner_hwnd, &mut client_origin).as_bool() };
        if !client_ok {
            thread::sleep(Duration::from_millis(32));
            continue;
        }

        let win_dpi = unsafe { GetDpiForWindow(owner_hwnd) }.max(96);
        let scale = resolve_effective_stage_scale(css_ratio, win_dpi);
        let target_x = client_origin.x + (css_left * scale).round() as i32;
        let target_y = client_origin.y + (css_top * scale).round() as i32;
        let target_w = (css_width * scale).round().clamp(32.0, 3200.0) as u32;
        let target_h = (css_height * scale).round().clamp(32.0, 3200.0) as u32;

        // Keep stage_hwnd glued immediately beneath owner_hwnd in Z-order (matching topmost status).
        unsafe {
            let owner_topmost = (GetWindowLongW(owner_hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0) != 0;
            let stage_topmost = (GetWindowLongW(stage_hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0) != 0;
            let next_after_owner = GetWindow(owner_hwnd, GW_HWNDNEXT).ok();
            let z_drifted = next_after_owner != Some(stage_hwnd);
            let geom_changed = last_pos != Some((target_x, target_y, target_w, target_h));
            let need_reassert = force_reassert_visibility;
            force_reassert_visibility = false;
            let topmost_cooldown_active = last_topmost_reassert
                .is_some_and(|t| t.elapsed() < TOPMOST_REASSERT_COOLDOWN);
            let action = choose_z_order_action(
                owner_topmost,
                stage_topmost,
                stage_visible,
                geom_changed,
                z_drifted,
                need_reassert,
                topmost_cooldown_active,
            );
            let mut resize_err: Option<String> = None;

            if action != ZOrderAction::NoOp {
                let was_hidden = !stage_visible;
                match action {
                    ZOrderAction::NoOp => {}
                    ZOrderAction::MoveNoZOrder => {
                        let _ = SetWindowPos(
                            stage_hwnd,
                            None,
                            target_x,
                            target_y,
                            target_w as i32,
                            target_h as i32,
                            SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                        );
                    }
                    ZOrderAction::PromotePairTopmost => {
                        // NEVER call SetWindowPos(stage_hwnd, Some(owner_hwnd), ...) when owner is
                        // topmost: when owner_hwnd is the last window in the TOPMOST band, user32
                        // inserts stage_hwnd into the non-topmost band and strips WS_EX_TOPMOST!
                        // Instead promote stage_hwnd to HWND_TOPMOST, then asynchronously raise
                        // owner_hwnd above it on its own UI thread.
                        let _ = SetWindowPos(
                            stage_hwnd,
                            Some(HWND_TOPMOST),
                            target_x,
                            target_y,
                            target_w as i32,
                            target_h as i32,
                            SWP_NOACTIVATE | SWP_SHOWWINDOW,
                        );
                        let _ = SetWindowPos(
                            owner_hwnd,
                            Some(HWND_TOPMOST),
                            0,
                            0,
                            0,
                            0,
                            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
                        );
                        last_topmost_reassert = Some(Instant::now());
                    }
                    ZOrderAction::InsertAfterOwner { demote_first } => {
                        last_topmost_reassert = None;
                        if demote_first {
                            let _ = SetWindowPos(
                                stage_hwnd,
                                Some(HWND_NOTOPMOST),
                                0,
                                0,
                                0,
                                0,
                                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                            );
                        }
                        let _ = SetWindowPos(
                            stage_hwnd,
                            Some(owner_hwnd),
                            target_x,
                            target_y,
                            target_w as i32,
                            target_h as i32,
                            SWP_NOACTIVATE | SWP_SHOWWINDOW,
                        );
                    }
                }
                if let Some(ref mut ren) = renderer {
                    if last_pos.map(|p| (p.2, p.3)) != Some((target_w, target_h)) {
                        if let Err(err) = ren.try_resize(target_w, target_h) {
                            resize_err = Some(err);
                        } else {
                            let _ = dcomp_device.Commit();
                        }
                    } else if was_hidden || need_reassert {
                        let _ = dcomp_device.Commit();
                    }
                }
                stage_visible = true;
                last_pos = Some((target_x, target_y, target_w, target_h));
                if let Ok(mut g) = shared.lock() {
                    g.stage_screen_rect = Some((target_x, target_y, target_w, target_h));
                }
            }

            if let Some(err) = resize_err {
                eprintln!("[Elaina Native Stage] D3D11 resize error, triggering recovery: {err}");
                let action = recovery.record_failure(MAX_D3D11_RECOVERY_ATTEMPTS);
                renderer = None;
                match action {
                    RecoveryAction::Retry { attempt, backoff_ms } => {
                        thread::sleep(Duration::from_millis(backoff_ms));
                        if let Some(ref path) = active_path {
                            let recover_res = create_dcomp_pipeline(stage_hwnd).and_then(
                                |(new_dev, new_target, new_visual)| {
                                    let mut reloaded = load_outfit(path)?;
                                    let new_ren = D3D11StageRenderer::new(
                                        &new_visual,
                                        target_w,
                                        target_h,
                                        &reloaded,
                                        None,
                                        scale,
                                        false,
                                    )?;
                                    dcomp_device = new_dev;
                                    dcomp_target = new_target;
                                    dcomp_visual = new_visual;
                                    let _ = dcomp_device.Commit();
                                    reloaded.release_cpu_textures();
                                    Ok((new_ren, reloaded))
                                },
                            );
                            match recover_res {
                                Ok((new_ren, reloaded)) => {
                                    eprintln!(
                                        "[Elaina Native Stage] D3D11 recovered after resize failure (attempt {attempt})"
                                    );
                                    renderer = Some(new_ren);
                                    active_outfit = Some(reloaded);
                                    recovery.record_success();
                                    force_reassert_visibility = true;
                                    if let Ok(mut g) = shared.lock() {
                                        g.degraded_unrecoverable = false;
                                        g.last_error = None;
                                    }
                                }
                                Err(rec_err) => {
                                    eprintln!(
                                        "[Elaina Native Stage] D3D11 resize recovery attempt {attempt} failed: {rec_err}"
                                    );
                                    if let Ok(mut g) = shared.lock() {
                                        g.last_error = Some(rec_err);
                                    }
                                }
                            }
                        }
                    }
                    RecoveryAction::GiveUpDegraded => {
                        eprintln!("[Elaina Native Stage] D3D11 unrecoverable after resize failures; degrading to Canvas 2D: {err}");
                        let _ = ShowWindow(stage_hwnd, SW_HIDE);
                        stage_visible = false;
                        if let Ok(mut g) = shared.lock() {
                            g.degraded_unrecoverable = true;
                            g.stage_screen_rect = None;
                            g.last_error = Some(err);
                        }
                    }
                }
                continue;
            }
        }

        let now = Instant::now();
        let dt = (now - last_frame).as_secs_f32().clamp(0.004, 0.1);
        last_frame = now;

        // Feed window drag velocity directly into spring inertia (zero JS IPC).
        if let Some((px, py)) = prev_stage_origin {
            let vx = (target_x - px) as f32 / dt / 1200.0;
            let vy = (target_y - py) as f32 / dt / 1200.0;
            motion.apply_drag_velocity(vx, vy, dt);
        }
        prev_stage_origin = Some((target_x, target_y));

        // Update cursor gaze and hair/skirt hover micro-breeze directly via Win32 (zero JS IPC,
        // reusing known `(target_x, target_y, target_w, target_h)` without redundant GetWindowRect).
        unsafe {
            let mut cursor = POINT::default();
            if GetCursorPos(&mut cursor).is_ok() {
                let srect_left = target_x;
                let srect_top = target_y;
                let srect_right = target_x + target_w as i32;
                let srect_bottom = target_y + target_h as i32;
                let hovering = cursor.x >= srect_left
                    && cursor.x <= srect_right
                    && cursor.y >= srect_top
                    && cursor.y <= srect_bottom;
                let cx = (srect_left + srect_right) as f32 * 0.5;
                let cy = srect_top as f32 + target_h as f32 * 0.28;
                let nx = ((cursor.x as f32 - cx) / 520.0).clamp(-1.0, 1.0);
                let ny = ((cursor.y as f32 - cy) / 420.0).clamp(-1.0, 1.0);
                motion.set_cursor_normalized(nx, ny, hovering);
                if hovering {
                    if let Some((pcx, pcy)) = prev_cursor_pos {
                        let sh = target_h.max(1) as f32;
                        let norm_v = ((cursor.y - srect_top) as f32 / sh).clamp(0.0, 1.0);
                        let cvx = (cursor.x - pcx) as f32 / dt / 900.0;
                        let cvy = (cursor.y - pcy) as f32 / dt / 900.0;
                        motion.apply_cursor_brush(cvx, cvy, norm_v);
                    }
                    prev_cursor_pos = Some((cursor.x, cursor.y));
                } else {
                    prev_cursor_pos = None;
                }
            }
        }

        let timeline_sample = if let Some((_, ref timeline, started)) = active_timeline {
            let sampled = timeline.sample(started.elapsed().as_secs_f32());
            if sampled.is_none() {
                active_timeline = None;
            }
            sampled
        } else {
            None
        };
        let effective_audio_active = audio_active || timeline_sample.is_some();
        let frame_mouth = timeline_sample.unwrap_or(MouthShapeFrame {
            open: mouth_open,
            form: mouth_form,
        });

        let frame = motion.step_with_audio_state(dt, frame_mouth, effective_audio_active);

        let render_result = if let (Some(ref mut ren), Some(ref outfit)) = (&mut renderer, &active_outfit) {
            ren.render_frame(outfit, &frame, None)
        } else {
            Ok(())
        };

        if let Err(err) = render_result {
            eprintln!("[Elaina Native Stage] D3D11 render_frame error, attempting recovery: {err}");
            let action = recovery.record_failure(MAX_D3D11_RECOVERY_ATTEMPTS);
            renderer = None;
            match action {
                RecoveryAction::Retry { attempt, backoff_ms } => {
                    thread::sleep(Duration::from_millis(backoff_ms));
                    if let Some(ref path) = active_path {
                        let recover_res = create_dcomp_pipeline(stage_hwnd).and_then(
                            |(new_dev, new_target, new_visual)| {
                                let mut reloaded = load_outfit(path)?;
                                let new_ren = D3D11StageRenderer::new(
                                    &new_visual,
                                    target_w,
                                    target_h,
                                    &reloaded,
                                    None,
                                    scale,
                                    false,
                                )?;
                                dcomp_device = new_dev;
                                dcomp_target = new_target;
                                dcomp_visual = new_visual;
                                let _ = unsafe { dcomp_device.Commit() };
                                reloaded.release_cpu_textures();
                                Ok((new_ren, reloaded))
                            },
                        );
                        match recover_res {
                            Ok((new_ren, reloaded)) => {
                                eprintln!(
                                    "[Elaina Native Stage] D3D11 device recovered cleanly (attempt {attempt})"
                                );
                                renderer = Some(new_ren);
                                active_outfit = Some(reloaded);
                                recovery.record_success();
                                force_reassert_visibility = true;
                                if let Ok(mut g) = shared.lock() {
                                    g.degraded_unrecoverable = false;
                                    g.last_error = None;
                                }
                            }
                            Err(rec_err) => {
                                eprintln!(
                                    "[Elaina Native Stage] D3D11 recovery attempt {attempt} failed: {rec_err}"
                                );
                                if let Ok(mut g) = shared.lock() {
                                    g.last_error = Some(rec_err);
                                }
                            }
                        }
                    }
                }
                RecoveryAction::GiveUpDegraded => {
                    eprintln!("[Elaina Native Stage] D3D11 recovery exhausted; surfacing degraded for Canvas 2D fallback: {err}");
                    unsafe {
                        let _ = ShowWindow(stage_hwnd, SW_HIDE);
                    }
                    stage_visible = false;
                    if let Ok(mut g) = shared.lock() {
                        g.degraded_unrecoverable = true;
                        g.stage_screen_rect = None;
                        g.last_error = Some(err);
                    }
                }
            }
            continue;
        } else if recovery.consecutive_failures > 0 {
            recovery.record_success();
        }

        // Adaptive frame pacing:
        // - Active state (hover, drag, gesture, life-beat, blink, speech, spring recoil):
        //   run at full monitor hardware VSync (60/120/144/165Hz) with zero extra sleep.
        // - Quiet breathing standby: pace to ~30 FPS (33ms frame budget) to cut idle GPU/CPU
        //   wakeups by 60–80%, snapping back to full VSync on the very first active frame.
        let high_refresh_audio = if effective_audio_active {
            frame_mouth.open.max(0.05)
        } else {
            frame_mouth.open
        };
        if motion.needs_high_refresh(high_refresh_audio) {
            if now.elapsed() < Duration::from_millis(2) {
                thread::sleep(Duration::from_millis(4));
            }
        } else {
            let elapsed = now.elapsed();
            let quiet_budget = Duration::from_millis(33);
            if elapsed < quiet_budget {
                thread::sleep(quiet_budget - elapsed);
            }
        }
    }

    drop(renderer);
    drop(dcomp_visual);
    drop(dcomp_target);
    drop(dcomp_device);
    unsafe {
        let _ = DestroyWindow(stage_hwnd);
    }
    Ok(())
}

pub(crate) fn hit_test_normalized_letterbox(
    rect: (i32, i32, u32, u32),
    mask_aspect: f32,
    hit_rects: &[[f32; 4]],
    screen_x: i32,
    screen_y: i32,
) -> bool {
    let (rx, ry, rw, rh) = rect;
    if rw == 0 || rh == 0 || hit_rects.is_empty() {
        return false;
    }
    let safe_aspect = if mask_aspect > 0.1 && mask_aspect.is_finite() {
        mask_aspect
    } else {
        0.66
    };
    let rw_f = rw as f32;
    let rh_f = rh as f32;
    let win_aspect = rw_f / rh_f.max(1.0);
    let (fx, fy, fw, fh) = if win_aspect > safe_aspect {
        let fw = rh_f * safe_aspect;
        (rx as f32 + (rw_f - fw) * 0.5, ry as f32, fw, rh_f)
    } else {
        let fh = rw_f / safe_aspect;
        (rx as f32, ry as f32 + (rh_f - fh) * 0.5, rw_f, fh)
    };
    let px = screen_x as f32;
    let py = screen_y as f32;
    if px < fx || px > fx + fw || py < fy || py > fy + fh {
        return false;
    }
    let u = (px - fx) / fw.max(1.0);
    let v = (py - fy) / fh.max(1.0);
    hit_rects
        .iter()
        .any(|[u0, v0, u1, v1]| u >= *u0 && u <= *u1 && v >= *v0 && v <= *v1)
}

#[cfg(test)]
mod tests {
    use super::{
        choose_z_order_action, compute_effective_visibility, hit_test_normalized_letterbox,
        resolve_effective_stage_scale, D3D11RecoveryTracker, RecoveryAction, SharedControl,
        ZOrderAction, MAX_D3D11_RECOVERY_ATTEMPTS,
    };

    #[test]
    fn screen_hit_test_matches_letterboxed_silhouette_and_rejects_transparent_margins() {
        let rects = [[0.25_f32, 0.10, 0.75, 0.90]];
        // Stage rect 660x1000 (aspect 0.66 matches mask_aspect 0.66 exactly) at (1452, 340).
        assert!(hit_test_normalized_letterbox((1452, 340, 660, 1000), 0.66, &rects, 1782, 840));
        // Left margin outside u=0.25 (1452 + 0.10 * 660 = 1518) must miss.
        assert!(!hit_test_normalized_letterbox((1452, 340, 660, 1000), 0.66, &rects, 1518, 840));
        // Outside stage rect must miss.
        assert!(!hit_test_normalized_letterbox((1452, 340, 660, 1000), 0.66, &rects, 100, 100));
    }

    #[test]
    fn modal_suppression_is_orthogonal_to_logical_visibility_and_stale_epoch_hide_is_ignored() {
        // Logical visible=true stays preserved across modal suppress/unsuppress cycles.
        assert!(compute_effective_visibility(true, false));
        assert!(!compute_effective_visibility(true, true));
        assert!(!compute_effective_visibility(false, false));
        assert!(!compute_effective_visibility(false, true));

        let mut ctrl = SharedControl::default();
        ctrl.visible = true;
        ctrl.active_mount_epoch = 2;

        // Stale unmount hide from mount epoch 1 MUST NOT clobber mount epoch 2's visibility.
        assert!(!ctrl.apply_hide_with_epoch(Some(1)));
        assert!(ctrl.visible);

        // Matching epoch 2 hide succeeds.
        assert!(ctrl.apply_hide_with_epoch(Some(2)));
        assert!(!ctrl.visible);

        // Unversioned (legacy) hide still succeeds.
        ctrl.visible = true;
        assert!(ctrl.apply_hide_with_epoch(None));
        assert!(!ctrl.visible);
    }

    #[test]
    fn d3d11_recovery_tracker_bounds_retries_degrades_and_resets_on_wake() {
        let mut tracker = D3D11RecoveryTracker::default();
        assert_eq!(
            tracker.record_failure(MAX_D3D11_RECOVERY_ATTEMPTS),
            RecoveryAction::Retry {
                attempt: 1,
                backoff_ms: 120,
            }
        );
        assert!(!tracker.degraded_unrecoverable);
        assert_eq!(
            tracker.record_failure(MAX_D3D11_RECOVERY_ATTEMPTS),
            RecoveryAction::Retry {
                attempt: 2,
                backoff_ms: 240,
            }
        );
        assert_eq!(
            tracker.record_failure(MAX_D3D11_RECOVERY_ATTEMPTS),
            RecoveryAction::Retry {
                attempt: 3,
                backoff_ms: 480,
            }
        );
        // 4th consecutive failure exhausts retry budget and surfaces degraded state.
        assert_eq!(
            tracker.record_failure(MAX_D3D11_RECOVERY_ATTEMPTS),
            RecoveryAction::GiveUpDegraded
        );
        assert!(tracker.degraded_unrecoverable);

        // Manual wake (Alt+Tab / Tray Show) resets recovery state for a fresh attempt.
        tracker.reset_for_manual_wake();
        assert!(!tracker.degraded_unrecoverable);
        assert_eq!(tracker.consecutive_failures, 0);

        // Successful render after transient failure resets consecutive failure count.
        let _ = tracker.record_failure(MAX_D3D11_RECOVERY_ATTEMPTS);
        tracker.record_success();
        assert_eq!(tracker.consecutive_failures, 0);
        assert!(!tracker.degraded_unrecoverable);
    }

    #[test]
    fn z_order_action_never_inserts_after_topmost_owner_and_avoids_churn_on_move() {
        // Live PID 9784 bug case: owner is topmost, stage lost WS_EX_TOPMOST -> MUST promote pair,
        // never InsertAfterOwner (which strips WS_EX_TOPMOST when owner is last topmost window).
        assert_eq!(
            choose_z_order_action(true, false, true, false, false, false, false),
            ZOrderAction::PromotePairTopmost
        );
        assert_eq!(
            choose_z_order_action(true, false, true, false, false, false, true),
            ZOrderAction::PromotePairTopmost
        );

        // Already visible & topmost & glued -> geometry change uses SWP_NOZORDER.
        assert_eq!(
            choose_z_order_action(true, true, true, true, false, false, false),
            ZOrderAction::MoveNoZOrder
        );
        // Steady state -> NoOp.
        assert_eq!(
            choose_z_order_action(true, true, true, false, false, false, false),
            ZOrderAction::NoOp
        );

        // Pure z_drifted during async cooldown does not oscillate PromotePairTopmost.
        assert_eq!(
            choose_z_order_action(true, true, true, false, true, false, true),
            ZOrderAction::NoOp
        );
        assert_eq!(
            choose_z_order_action(true, true, true, true, true, false, true),
            ZOrderAction::MoveNoZOrder
        );
        // Once cooldown expires, z_drifted promotes pair cleanly.
        assert_eq!(
            choose_z_order_action(true, true, true, false, true, false, false),
            ZOrderAction::PromotePairTopmost
        );

        // Non-topmost owner -> InsertAfterOwner, demoting stage first iff stage was topmost.
        assert_eq!(
            choose_z_order_action(false, true, true, false, false, false, false),
            ZOrderAction::InsertAfterOwner { demote_first: true }
        );
        assert_eq!(
            choose_z_order_action(false, false, true, true, false, false, false),
            ZOrderAction::InsertAfterOwner {
                demote_first: false
            }
        );
        assert_eq!(
            choose_z_order_action(false, false, true, false, false, false, false),
            ZOrderAction::NoOp
        );
    }

    #[test]
    fn effective_stage_scale_prefers_win_dpi_when_css_ratio_is_stale_or_invalid() {
        // Matching DPI uses css_ratio cleanly.
        assert!((resolve_effective_stage_scale(1.5, 144) - 1.5).abs() < 1e-6);
        assert!((resolve_effective_stage_scale(1.24, 120) - 1.24).abs() < 1e-6);

        // Stale css_ratio during 100% <-> 150% monitor crossing defers to live GetDpiForWindow.
        assert!((resolve_effective_stage_scale(1.0, 144) - 1.5).abs() < 1e-6);
        assert!((resolve_effective_stage_scale(1.5, 96) - 1.0).abs() < 1e-6);

        // Zero / negative / NaN css_ratio falls back to win_dpi scale.
        assert!((resolve_effective_stage_scale(0.0, 120) - 1.25).abs() < 1e-6);
        assert!((resolve_effective_stage_scale(f32::NAN, 144) - 1.5).abs() < 1e-6);
        assert!((resolve_effective_stage_scale(0.0, 0) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn switching_desired_layout_path_clears_stale_last_error() {
        let mut ctrl = SharedControl::default();
        let broken = std::path::PathBuf::from("broken/manifest.json");
        let valid = std::path::PathBuf::from("valid/manifest.json");

        assert!(ctrl.update_desired_layout_path(&broken));
        ctrl.last_error = Some("missing manifest".into());

        // Re-requesting the same broken path preserves last_error so sync doesn't stall.
        assert!(ctrl.update_desired_layout_path(&broken));
        assert!(ctrl.last_error.is_some());

        // Switching to a different outfit path clears stale last_error for the Condvar wait.
        assert!(ctrl.update_desired_layout_path(&valid));
        assert_eq!(ctrl.desired_layout_path.as_ref(), Some(&valid));
        assert!(ctrl.last_error.is_none());
    }
}
