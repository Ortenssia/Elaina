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
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use windows::core::w;
use windows::Win32::Foundation::{GetLastError, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::DirectComposition::{
    DCompositionCreateDevice, IDCompositionDevice, IDCompositionTarget, IDCompositionVisual,
};
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
#[cfg(target_pointer_width = "64")]
use windows::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW;
#[cfg(target_pointer_width = "32")]
use windows::Win32::UI::WindowsAndMessaging::GetWindowLongW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect, GetCursorPos,
    GetWindow, GetWindowRect, IsIconic, IsWindow, IsWindowVisible, PeekMessageW, RegisterClassExW,
    SetWindowPos, ShowWindow, ShowWindowAsync, TranslateMessage, CS_HREDRAW, CS_VREDRAW,
    GWL_EXSTYLE, GW_HWNDNEXT, HWND_NOTOPMOST, HWND_TOPMOST, MSG, PM_REMOVE, SWP_ASYNCWINDOWPOS,
    SWP_HIDEWINDOW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SW_HIDE,
    SW_SHOWNOACTIVATE, WNDCLASSEXW, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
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
    pub viewport_css_width: Option<f32>,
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
    pub presented_frames: u64,
    pub native_visible: bool,
    pub host_topmost_allowed: bool,
}

#[cfg(test)]
const MAX_D3D11_RECOVERY_ATTEMPTS: u32 = 3;
const MAX_CONSECUTIVE_PRESENT_FAILURES: u32 = 3;
const MAX_VISIBILITY_RESTORE_RETRIES: u32 = 2;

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
    #[cfg(test)]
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

    /// Record a D3D11 Present / DirectComposition Commit failure.
    /// Transitions to `GiveUpDegraded` as soon as `consecutive_failures >= degrade_threshold` (default 3).
    pub(crate) fn record_present_failure(&mut self, degrade_threshold: u32) -> RecoveryAction {
        let threshold = degrade_threshold.max(1);
        self.consecutive_failures = self.consecutive_failures.saturating_add(1);
        if self.consecutive_failures >= threshold {
            self.degraded_unrecoverable = true;
            RecoveryAction::GiveUpDegraded
        } else {
            let backoff_ms = 120u64.saturating_mul(1u64 << (self.consecutive_failures - 1).min(4));
            RecoveryAction::Retry {
                attempt: self.consecutive_failures,
                backoff_ms,
            }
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

pub(crate) fn compute_stage_status(
    degraded_unrecoverable: bool,
    consecutive_present_failures: u32,
    has_degraded_reason: bool,
    has_last_error: bool,
    outfit_revision: u64,
) -> &'static str {
    if degraded_unrecoverable
        || has_degraded_reason
        || consecutive_present_failures >= MAX_CONSECUTIVE_PRESENT_FAILURES
        || (has_last_error && outfit_revision == 0)
    {
        "degraded"
    } else {
        "supported"
    }
}

/// Unified topmost authority gate: strictly forbids promoting `stage_hwnd` or `owner_hwnd`
/// to `HWND_TOPMOST` whenever `host_topmost_allowed` is `false` (e.g. Theater/Settings open
/// or user disabled companion always-on-top) or `modal_suppressed` is `true`.
pub(crate) fn can_promote_host_topmost(
    owner_topmost: bool,
    host_topmost_allowed: bool,
    modal_suppressed: bool,
) -> bool {
    owner_topmost && host_topmost_allowed && !modal_suppressed
}

pub(crate) fn choose_z_order_action_with_policy(
    owner_topmost: bool,
    host_topmost_allowed: bool,
    modal_suppressed: bool,
    stage_topmost: bool,
    stage_visible: bool,
    geom_changed: bool,
    z_drifted: bool,
    need_reassert: bool,
    topmost_cooldown_active: bool,
) -> ZOrderAction {
    let effective_owner_topmost =
        can_promote_host_topmost(owner_topmost, host_topmost_allowed, modal_suppressed);
    choose_z_order_action(
        effective_owner_topmost,
        stage_topmost,
        stage_visible,
        geom_changed,
        z_drifted,
        need_reassert,
        topmost_cooldown_active,
    )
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

/// Reconcile frontend-reported `css_ratio` (`window.devicePixelRatio`), live Win32
/// `GetDpiForWindow(owner_hwnd)`, and measured `client_width_px / viewport_css_width`.
///
/// On mixed-DPI dual-monitor expanded desktops (e.g. left display 200% + right primary 150%),
/// `GetDpiForWindow(owner_hwnd)` can report `192` (`2.0x`) while WebView2 renders the DOM at
/// `window.devicePixelRatio = 1.5` (`client_w = 5120`, `viewport_css_width = 3413`). Measuring
/// `client_w / viewport_css_width` distinguishes this real WebView2 scale (`1.5`) from a stale
/// single-monitor `WM_DPICHANGED` crossing (where `client_w` jumps immediately to `win_scale`).
pub(crate) fn resolve_effective_stage_scale_with_viewport(
    css_ratio: f32,
    win_dpi: u32,
    viewport_css_width: Option<f32>,
    client_width_px: i32,
) -> f32 {
    let win_scale = win_dpi.max(96) as f32 / 96.0;
    let valid_css = css_ratio.is_finite() && (0.5..=8.0).contains(&css_ratio);
    if let Some(vp_w) = viewport_css_width {
        if vp_w.is_finite() && vp_w >= 64.0 && client_width_px > 0 {
            let measured = client_width_px as f32 / vp_w;
            if measured.is_finite() && (0.5..=8.0).contains(&measured) {
                if valid_css && (css_ratio - measured).abs() <= 0.08 {
                    return css_ratio;
                }
                if (win_scale - measured).abs() <= 0.08 {
                    return win_scale;
                }
                return measured;
            }
        }
    }
    resolve_effective_stage_scale(css_ratio, win_dpi)
}

/// Fallback reconciliation when `viewport_css_width` is unavailable.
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
    viewport_css_width: Option<f32>,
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
            viewport_css_width: None,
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
    /// Reconcile logical visibility and `force_reassert_visibility` for an incoming `sync()`.
    /// Ignores unversioned (`mount_epoch == None`) `visible: false` requests (such as a late
    /// prewarm) once a mounted `MascotCanvas` (`active_mount_epoch > 0`) owns the stage.
    pub(crate) fn apply_sync_visibility(
        &mut self,
        visible: bool,
        mount_epoch: Option<u64>,
        native_visible_now: bool,
        has_layout_path: bool,
    ) -> bool {
        if !visible && mount_epoch.is_none() && self.active_mount_epoch > 0 {
            return false;
        }
        if visible && (!self.visible || !native_visible_now || has_layout_path) {
            self.force_reassert_visibility = true;
        }
        self.visible = visible;
        true
    }

    /// Apply an unmount/manual hide request, ignoring stale unmount hides whose `mount_epoch`
    /// is older than `active_mount_epoch`, and advancing `active_mount_epoch` when a newer
    /// degrade/unmount epoch arrives so older in-flight `visible: true` syncs are atomically dropped.
    pub(crate) fn apply_hide_with_epoch(&mut self, mount_epoch: Option<u64>) -> bool {
        if let Some(epoch) = mount_epoch {
            if epoch < self.active_mount_epoch {
                return false;
            }
            if epoch > self.active_mount_epoch {
                self.active_mount_epoch = epoch;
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

struct StageTelemetry {
    stage_hwnd: Arc<AtomicIsize>,
    modal_suppressed: Arc<AtomicBool>,
    host_topmost_allowed: Arc<AtomicBool>,
    presented_frames: Arc<AtomicU64>,
    native_visible: Arc<AtomicBool>,
    consecutive_present_failures: Arc<AtomicU32>,
    degraded_reason: Arc<Mutex<Option<String>>>,
}

pub struct EmbeddedNativeStage {
    shared: Arc<Mutex<SharedControl>>,
    stage_hwnd: Arc<AtomicIsize>,
    modal_suppressed: Arc<AtomicBool>,
    host_topmost_allowed: Arc<AtomicBool>,
    presented_frames: Arc<AtomicU64>,
    native_visible: Arc<AtomicBool>,
    consecutive_present_failures: Arc<AtomicU32>,
    degraded_reason: Arc<Mutex<Option<String>>>,
    outfit_ready_cv: Arc<Condvar>,
    stop: Arc<AtomicBool>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

impl EmbeddedNativeStage {
    pub fn start() -> Self {
        let shared = Arc::new(Mutex::new(SharedControl::default()));
        let stage_hwnd = Arc::new(AtomicIsize::new(0));
        let modal_suppressed = Arc::new(AtomicBool::new(false));
        let host_topmost_allowed = Arc::new(AtomicBool::new(true));
        let presented_frames = Arc::new(AtomicU64::new(0));
        let native_visible = Arc::new(AtomicBool::new(false));
        let consecutive_present_failures = Arc::new(AtomicU32::new(0));
        let degraded_reason = Arc::new(Mutex::new(None));
        let outfit_ready_cv = Arc::new(Condvar::new());
        let stop = Arc::new(AtomicBool::new(false));

        let shared_bg = Arc::clone(&shared);
        let telemetry_bg = StageTelemetry {
            stage_hwnd: Arc::clone(&stage_hwnd),
            modal_suppressed: Arc::clone(&modal_suppressed),
            host_topmost_allowed: Arc::clone(&host_topmost_allowed),
            presented_frames: Arc::clone(&presented_frames),
            native_visible: Arc::clone(&native_visible),
            consecutive_present_failures: Arc::clone(&consecutive_present_failures),
            degraded_reason: Arc::clone(&degraded_reason),
        };
        let cv_bg = Arc::clone(&outfit_ready_cv);
        let stop_bg = Arc::clone(&stop);

        let worker = thread::Builder::new()
            .name("elaina-d3d11-stage".into())
            .spawn(move || run_embedded_stage_thread(shared_bg, telemetry_bg, cv_bg, stop_bg))
            .ok();

        Self {
            shared,
            stage_hwnd,
            modal_suppressed,
            host_topmost_allowed,
            presented_frames,
            native_visible,
            consecutive_present_failures,
            degraded_reason,
            outfit_ready_cv,
            stop,
            worker: Mutex::new(worker),
        }
    }

    fn request_immediate_async_hide(&self) {
        let raw = self.stage_hwnd.load(Ordering::Acquire);
        if raw != 0 {
            unsafe {
                let hwnd = HWND(raw as *mut _);
                if IsWindow(Some(hwnd)).as_bool() {
                    let _ = ShowWindowAsync(hwnd, SW_HIDE);
                }
            }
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
            if !guard.apply_sync_visibility(
                update.visible,
                update.mount_epoch,
                self.native_visible.load(Ordering::Acquire),
                requested_path.is_some(),
            ) {
                drop(guard);
                return self.current_reply(client_known_revision);
            }
            if update.css_width.is_finite() && update.css_width > 4.0 {
                guard.css_left = update.css_left;
                guard.css_top = update.css_top;
                guard.css_width = update.css_width;
                guard.css_height = update.css_height;
            }
            if update.css_pixel_ratio.is_finite() && (0.5..=6.0).contains(&update.css_pixel_ratio) {
                guard.css_pixel_ratio = update.css_pixel_ratio;
            }
            if let Some(vp_w) = update.viewport_css_width {
                if vp_w.is_finite() && vp_w >= 64.0 {
                    guard.viewport_css_width = Some(vp_w);
                }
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
        if !update.visible {
            self.request_immediate_async_hide();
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
        let presented_frames = self.presented_frames.load(Ordering::Acquire);
        let native_visible = self.native_visible.load(Ordering::Acquire);
        let host_topmost_allowed = self.host_topmost_allowed.load(Ordering::Acquire);
        let consecutive_failures = self.consecutive_present_failures.load(Ordering::Acquire);
        let degraded_reason = self.degraded_reason.lock().ok().and_then(|g| g.clone());

        match self.shared.lock() {
            Ok(guard) => {
                let include_rects = guard.outfit_revision != 0
                    && guard.outfit_revision != client_known_revision;
                let status = compute_stage_status(
                    guard.degraded_unrecoverable,
                    consecutive_failures,
                    degraded_reason.is_some(),
                    guard.last_error.is_some(),
                    guard.outfit_revision,
                );
                let error = degraded_reason.or_else(|| guard.last_error.clone());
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
                    error,
                    presented_frames,
                    native_visible,
                    host_topmost_allowed,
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
                presented_frames,
                native_visible: false,
                host_topmost_allowed,
            },
        }
    }

    pub fn set_host_topmost_allowed(&self, allowed: bool) {
        let prev = self.host_topmost_allowed.swap(allowed, Ordering::SeqCst);
        if prev != allowed {
            if let Ok(mut guard) = self.shared.lock() {
                guard.force_reassert_visibility = true;
                guard.control_version = guard.control_version.wrapping_add(1);
            }
            self.outfit_ready_cv.notify_all();
        }
    }

    pub fn is_host_topmost_allowed(&self) -> bool {
        self.host_topmost_allowed.load(Ordering::Acquire)
    }

    pub fn presented_frames(&self) -> u64 {
        self.presented_frames.load(Ordering::Acquire)
    }

    pub fn is_native_visible(&self) -> bool {
        self.native_visible.load(Ordering::Acquire)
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
            self.request_immediate_async_hide();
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
        if suppressed {
            self.request_immediate_async_hide();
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
        self.consecutive_present_failures.store(0, Ordering::SeqCst);
        if let Ok(mut reason) = self.degraded_reason.lock() {
            *reason = None;
        }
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

unsafe fn read_window_ex_style(hwnd: HWND) -> u32 {
    #[cfg(target_pointer_width = "64")]
    {
        GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32
    }
    #[cfg(target_pointer_width = "32")]
    {
        GetWindowLongW(hwnd, GWL_EXSTYLE) as u32
    }
}

unsafe fn hide_stage_window_checked(stage_hwnd: HWND, native_visible: &AtomicBool) {
    let _ = ShowWindow(stage_hwnd, SW_HIDE);
    if IsWindowVisible(stage_hwnd).as_bool() {
        let err = GetLastError();
        tracing::warn!(
            "[Elaina Native Stage] ShowWindow(SW_HIDE) left stage_hwnd visible (GetLastError={err:?}); retrying SWP_HIDEWINDOW"
        );
        if let Err(swp_err) = SetWindowPos(
            stage_hwnd,
            None,
            0,
            0,
            0,
            0,
            SWP_HIDEWINDOW | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        ) {
            let swp_gle = GetLastError();
            tracing::warn!(
                "[Elaina Native Stage] SetWindowPos(SWP_HIDEWINDOW) failed: {swp_err} (GetLastError={swp_gle:?})"
            );
        }
    }
    let still_visible = IsWindowVisible(stage_hwnd).as_bool();
    native_visible.store(still_visible, Ordering::SeqCst);
}

fn mark_stage_degraded(
    stage_hwnd: HWND,
    shared: &Arc<Mutex<SharedControl>>,
    telemetry: &StageTelemetry,
    outfit_ready_cv: &Arc<Condvar>,
    reason: String,
) {
    unsafe {
        hide_stage_window_checked(stage_hwnd, &telemetry.native_visible);
    }
    if let Ok(mut dr) = telemetry.degraded_reason.lock() {
        *dr = Some(reason.clone());
    }
    if let Ok(mut g) = shared.lock() {
        g.degraded_unrecoverable = true;
        g.stage_screen_rect = None;
        g.last_error = Some(reason);
    }
    outfit_ready_cv.notify_all();
}

fn run_embedded_stage_thread(
    shared: Arc<Mutex<SharedControl>>,
    telemetry: StageTelemetry,
    outfit_ready_cv: Arc<Condvar>,
    stop: Arc<AtomicBool>,
) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }

    if let Err(err) = run_embedded_stage_loop(&shared, &telemetry, &outfit_ready_cv, &stop) {
        telemetry.native_visible.store(false, Ordering::SeqCst);
        if let Ok(mut dr) = telemetry.degraded_reason.lock() {
            *dr = Some(err.clone());
        }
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
    telemetry: &StageTelemetry,
    outfit_ready_cv: &Arc<Condvar>,
    stop: &Arc<AtomicBool>,
) -> Result<(), String> {
    let stage_hwnd = create_overlay_stage_window()?;
    let (mut dcomp_device, mut dcomp_target, mut dcomp_visual) = create_dcomp_pipeline(stage_hwnd)?;
    telemetry
        .stage_hwnd
        .store(stage_hwnd.0 as isize, Ordering::SeqCst);
    telemetry
        .native_visible
        .store(unsafe { IsWindowVisible(stage_hwnd).as_bool() }, Ordering::SeqCst);

    let mut renderer: Option<D3D11StageRenderer> = None;
    let mut active_outfit: Option<LoadedOutfit> = None;
    let mut active_path: Option<PathBuf> = None;
    let mut failed_outfit_path: Option<PathBuf> = None;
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
    let mut viewport_css_width: Option<f32> = None;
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
                        failed_outfit_path = None;
                    }
                    css_left = g.css_left;
                    css_top = g.css_top;
                    css_width = g.css_width;
                    css_height = g.css_height;
                    css_ratio = g.css_pixel_ratio;
                    viewport_css_width = g.viewport_css_width;
                    if desired_path != g.desired_layout_path {
                        desired_path = g.desired_layout_path.clone();
                        failed_outfit_path = None;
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
                if (active_path.as_ref() != Some(path) || renderer.is_none())
                    && failed_outfit_path.as_ref() != Some(path)
                {
                    match load_outfit(path) {
                        Ok(mut loaded) => {
                            failed_outfit_path = None;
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
                                        let commit_res = unsafe {
                                            dcomp_device.Commit().map_err(|e| {
                                                format!(
                                                    "DCompositionCommit after renderer init failed: {e} (hresult=0x{:08X})",
                                                    e.code().0 as u32
                                                )
                                            })
                                        };
                                        match commit_res {
                                            Ok(()) => {
                                                renderer = Some(ren);
                                                Ok(())
                                            }
                                            Err(err) => {
                                                tracing::warn!("[Elaina Native Stage] {err}");
                                                Err(err)
                                            }
                                        }
                                    }
                                    Err(err) => Err(err),
                                }
                            };

                            match gpu_result {
                                Ok(()) => {
                                    loaded.release_cpu_textures();
                                    recovery.record_success();
                                    telemetry
                                        .consecutive_present_failures
                                        .store(0, Ordering::SeqCst);
                                    if let Ok(mut dr) = telemetry.degraded_reason.lock() {
                                        *dr = None;
                                    }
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
                                    let fail_count = telemetry
                                        .consecutive_present_failures
                                        .fetch_add(1, Ordering::SeqCst)
                                        .saturating_add(1);
                                    tracing::warn!(
                                        "[Elaina Native Stage] GPU outfit init/reload error (consecutive={fail_count}): {err}"
                                    );
                                    let action = recovery
                                        .record_present_failure(MAX_CONSECUTIVE_PRESENT_FAILURES);
                                    if matches!(action, RecoveryAction::GiveUpDegraded) {
                                        stage_visible = false;
                                        last_topmost_reassert = None;
                                        mark_stage_degraded(
                                            stage_hwnd,
                                            shared,
                                            telemetry,
                                            outfit_ready_cv,
                                            err,
                                        );
                                    } else {
                                        if let Ok(mut g) = shared.lock() {
                                            g.last_error = Some(err);
                                        }
                                        outfit_ready_cv.notify_all();
                                        if let RecoveryAction::Retry { backoff_ms, .. } = action {
                                            thread::sleep(Duration::from_millis(backoff_ms));
                                        }
                                    }
                                }
                            }
                        }
                        Err(err) => {
                            tracing::warn!(
                                "[Elaina Native Stage] load_outfit({path:?}) failed; suppressing per-frame retries until path changes or manual wake: {err}"
                            );
                            failed_outfit_path = Some(path.clone());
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

        let suppressed = telemetry.modal_suppressed.load(Ordering::Acquire);
        let should_show = compute_effective_visibility(want_visible, suppressed)
            && !recovery.degraded_unrecoverable
            && owner_live
            && renderer.is_some()
            && active_outfit.is_some();
        if !should_show {
            let actually_visible = unsafe { IsWindowVisible(stage_hwnd).as_bool() };
            if stage_visible || actually_visible {
                unsafe {
                    hide_stage_window_checked(stage_hwnd, &telemetry.native_visible);
                    // Ensure hidden/suppressed stage never lingers in the topmost Z-band.
                    if (read_window_ex_style(stage_hwnd) & WS_EX_TOPMOST.0) != 0 {
                        if let Err(err) = SetWindowPos(
                            stage_hwnd,
                            Some(HWND_NOTOPMOST),
                            0,
                            0,
                            0,
                            0,
                            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                        ) {
                            let gle = GetLastError();
                            tracing::warn!(
                                "[Elaina Native Stage] demote hidden stage_hwnd failed: {err} (GetLastError={gle:?})"
                            );
                        }
                    }
                }
                stage_visible = false;
                last_topmost_reassert = None;
                if let Ok(mut g) = shared.lock() {
                    g.stage_screen_rect = None;
                }
            } else {
                telemetry.native_visible.store(false, Ordering::SeqCst);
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
            let gle = unsafe { GetLastError() };
            tracing::warn!(
                "[Elaina Native Stage] ClientToScreen(owner_hwnd={owner_raw}) failed (GetLastError={gle:?})"
            );
            thread::sleep(Duration::from_millis(32));
            continue;
        }

        let win_dpi = unsafe { GetDpiForWindow(owner_hwnd) }.max(96);
        let mut client_rect = RECT::default();
        let client_width_px = if unsafe { GetClientRect(owner_hwnd, &mut client_rect).is_ok() } {
            (client_rect.right - client_rect.left).max(0)
        } else {
            0
        };
        let scale = resolve_effective_stage_scale_with_viewport(
            css_ratio,
            win_dpi,
            viewport_css_width,
            client_width_px,
        );
        let target_x = client_origin.x + (css_left * scale).round() as i32;
        let target_y = client_origin.y + (css_top * scale).round() as i32;
        let target_w = (css_width * scale).round().clamp(32.0, 3200.0) as u32;
        let target_h = (css_height * scale).round().clamp(32.0, 3200.0) as u32;

        // Keep stage_hwnd glued immediately beneath owner_hwnd in Z-order (strictly respecting
        // unified host_topmost_allowed & modal_suppressed authority so Theater/Settings are never
        // promoted to HWND_TOPMOST by the stage thread).
        unsafe {
            let actual_visible_before = IsWindowVisible(stage_hwnd).as_bool();
            if stage_visible && !actual_visible_before {
                tracing::warn!(
                    "[Elaina Native Stage] stage_hwnd unexpectedly hidden by OS; scheduling visibility restore"
                );
                stage_visible = false;
                force_reassert_visibility = true;
            }

            let mut resize_err: Option<String> = None;
            let mut z_sync_failed = false;

            for attempt in 0..=MAX_VISIBILITY_RESTORE_RETRIES {
                let host_allowed = telemetry.host_topmost_allowed.load(Ordering::Acquire);
                let suppressed_now = telemetry.modal_suppressed.load(Ordering::Acquire);
                if suppressed_now {
                    hide_stage_window_checked(stage_hwnd, &telemetry.native_visible);
                    stage_visible = false;
                    last_topmost_reassert = None;
                    if let Ok(mut g) = shared.lock() {
                        g.stage_screen_rect = None;
                    }
                    z_sync_failed = true;
                    break;
                }

                let owner_topmost = (read_window_ex_style(owner_hwnd) & WS_EX_TOPMOST.0) != 0;
                let stage_topmost = (read_window_ex_style(stage_hwnd) & WS_EX_TOPMOST.0) != 0;
                let next_after_owner = GetWindow(owner_hwnd, GW_HWNDNEXT).ok();
                let z_drifted = next_after_owner != Some(stage_hwnd);
                let geom_changed = last_pos != Some((target_x, target_y, target_w, target_h));
                let need_reassert = force_reassert_visibility || attempt > 0;
                force_reassert_visibility = false;
                let topmost_cooldown_active = last_topmost_reassert
                    .is_some_and(|t| t.elapsed() < TOPMOST_REASSERT_COOLDOWN);
                let action = choose_z_order_action_with_policy(
                    owner_topmost,
                    host_allowed,
                    suppressed_now,
                    stage_topmost,
                    stage_visible && IsWindowVisible(stage_hwnd).as_bool(),
                    geom_changed,
                    z_drifted,
                    need_reassert,
                    topmost_cooldown_active,
                );

                let mut swp_ok = true;
                if action != ZOrderAction::NoOp {
                    let was_hidden = !stage_visible;
                    match action {
                        ZOrderAction::NoOp => {}
                        ZOrderAction::MoveNoZOrder => {
                            if let Err(err) = SetWindowPos(
                                stage_hwnd,
                                None,
                                target_x,
                                target_y,
                                target_w as i32,
                                target_h as i32,
                                SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                            ) {
                                let gle = GetLastError();
                                tracing::warn!(
                                    "[Elaina Native Stage] SetWindowPos(MoveNoZOrder, attempt={attempt}) failed: {err} (GetLastError={gle:?})"
                                );
                                swp_ok = false;
                            }
                        }
                        ZOrderAction::PromotePairTopmost => {
                            // Double-check authority right before touching HWND_TOPMOST.
                            if can_promote_host_topmost(
                                owner_topmost,
                                telemetry.host_topmost_allowed.load(Ordering::Acquire),
                                telemetry.modal_suppressed.load(Ordering::Acquire),
                            ) {
                                // NEVER call SetWindowPos(stage_hwnd, Some(owner_hwnd), ...) when
                                // owner is topmost: user32 strips WS_EX_TOPMOST if owner is last
                                // in the TOPMOST band. Promote stage_hwnd, then asynchronously
                                // raise owner_hwnd above it on its own UI thread.
                                if let Err(err) = SetWindowPos(
                                    stage_hwnd,
                                    Some(HWND_TOPMOST),
                                    target_x,
                                    target_y,
                                    target_w as i32,
                                    target_h as i32,
                                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                                ) {
                                    let gle = GetLastError();
                                    tracing::warn!(
                                        "[Elaina Native Stage] SetWindowPos(stage HWND_TOPMOST, attempt={attempt}) failed: {err} (GetLastError={gle:?})"
                                    );
                                    swp_ok = false;
                                } else if telemetry.host_topmost_allowed.load(Ordering::Acquire)
                                    && !telemetry.modal_suppressed.load(Ordering::Acquire)
                                {
                                    if let Err(err) = SetWindowPos(
                                        owner_hwnd,
                                        Some(HWND_TOPMOST),
                                        0,
                                        0,
                                        0,
                                        0,
                                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
                                    ) {
                                        let gle = GetLastError();
                                        tracing::warn!(
                                            "[Elaina Native Stage] SetWindowPos(owner HWND_TOPMOST, attempt={attempt}) failed: {err} (GetLastError={gle:?})"
                                        );
                                        swp_ok = false;
                                    } else {
                                        last_topmost_reassert = Some(Instant::now());
                                    }
                                }
                            } else {
                                // Policy flipped to non-topmost concurrently: demote stage safely.
                                last_topmost_reassert = None;
                                if stage_topmost {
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
                                if let Err(err) = SetWindowPos(
                                    stage_hwnd,
                                    Some(owner_hwnd),
                                    target_x,
                                    target_y,
                                    target_w as i32,
                                    target_h as i32,
                                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                                ) {
                                    let gle = GetLastError();
                                    tracing::warn!(
                                        "[Elaina Native Stage] SetWindowPos(demote fallback, attempt={attempt}) failed: {err} (GetLastError={gle:?})"
                                    );
                                    swp_ok = false;
                                }
                            }
                        }
                        ZOrderAction::InsertAfterOwner { demote_first } => {
                            last_topmost_reassert = None;
                            if demote_first {
                                if let Err(err) = SetWindowPos(
                                    stage_hwnd,
                                    Some(HWND_NOTOPMOST),
                                    0,
                                    0,
                                    0,
                                    0,
                                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                                ) {
                                    let gle = GetLastError();
                                    tracing::warn!(
                                        "[Elaina Native Stage] SetWindowPos(stage HWND_NOTOPMOST, attempt={attempt}) failed: {err} (GetLastError={gle:?})"
                                    );
                                    swp_ok = false;
                                }
                            }
                            if let Err(err) = SetWindowPos(
                                stage_hwnd,
                                Some(owner_hwnd),
                                target_x,
                                target_y,
                                target_w as i32,
                                target_h as i32,
                                SWP_NOACTIVATE | SWP_SHOWWINDOW,
                            ) {
                                let gle = GetLastError();
                                tracing::warn!(
                                    "[Elaina Native Stage] SetWindowPos(InsertAfterOwner, attempt={attempt}) failed: {err} (GetLastError={gle:?})"
                                );
                                swp_ok = false;
                            }
                        }
                    }

                    let mut verify_rect = RECT::default();
                    if let Err(err) = GetWindowRect(stage_hwnd, &mut verify_rect) {
                        let gle = GetLastError();
                        tracing::warn!(
                            "[Elaina Native Stage] GetWindowRect(stage_hwnd, attempt={attempt}) failed: {err} (GetLastError={gle:?})"
                        );
                        swp_ok = false;
                    }

                    let mut is_vis_now = IsWindowVisible(stage_hwnd).as_bool();
                    if !is_vis_now {
                        let _ = ShowWindow(stage_hwnd, SW_SHOWNOACTIVATE);
                        is_vis_now = IsWindowVisible(stage_hwnd).as_bool();
                        if !is_vis_now {
                            let gle = GetLastError();
                            tracing::warn!(
                                "[Elaina Native Stage] ShowWindow(SW_SHOWNOACTIVATE, attempt={attempt}) failed to make stage_hwnd visible (GetLastError={gle:?})"
                            );
                            swp_ok = false;
                        }
                    }
                    telemetry.native_visible.store(is_vis_now, Ordering::SeqCst);

                    if !swp_ok || !is_vis_now {
                        stage_visible = false;
                        if attempt < MAX_VISIBILITY_RESTORE_RETRIES {
                            thread::sleep(Duration::from_millis(12));
                            continue;
                        }
                        z_sync_failed = true;
                        break;
                    }

                    if let Some(ref mut ren) = renderer {
                        if last_pos.map(|p| (p.2, p.3)) != Some((target_w, target_h)) {
                            if let Err(err) = ren.try_resize(target_w, target_h) {
                                resize_err = Some(err);
                            } else if let Err(err) = dcomp_device.Commit() {
                                resize_err = Some(format!(
                                    "DCompositionCommit after resize failed: {err} (hresult=0x{:08X})",
                                    err.code().0 as u32
                                ));
                            }
                        } else if was_hidden || need_reassert {
                            if let Err(err) = dcomp_device.Commit() {
                                resize_err = Some(format!(
                                    "DCompositionCommit on show/reassert failed: {err} (hresult=0x{:08X})",
                                    err.code().0 as u32
                                ));
                            }
                        }
                    }
                    stage_visible = true;
                    last_pos = Some((target_x, target_y, target_w, target_h));
                    if let Ok(mut g) = shared.lock() {
                        g.stage_screen_rect = Some((target_x, target_y, target_w, target_h));
                    }
                } else {
                    telemetry
                        .native_visible
                        .store(IsWindowVisible(stage_hwnd).as_bool(), Ordering::SeqCst);
                }
                break;
            }

            if z_sync_failed {
                if !telemetry.modal_suppressed.load(Ordering::Acquire) {
                    let fail_count = telemetry
                        .consecutive_present_failures
                        .fetch_add(1, Ordering::SeqCst)
                        .saturating_add(1);
                    let err_msg = format!(
                        "Native stage visibility/Z-order sync failed after {} retries",
                        MAX_VISIBILITY_RESTORE_RETRIES
                    );
                    tracing::warn!(
                        "[Elaina Native Stage] {err_msg} (consecutive={fail_count})"
                    );
                    let action =
                        recovery.record_present_failure(MAX_CONSECUTIVE_PRESENT_FAILURES);
                    if matches!(action, RecoveryAction::GiveUpDegraded) {
                        stage_visible = false;
                        last_topmost_reassert = None;
                        mark_stage_degraded(
                            stage_hwnd,
                            shared,
                            telemetry,
                            outfit_ready_cv,
                            err_msg,
                        );
                    }
                }
                thread::sleep(Duration::from_millis(24));
                continue;
            }

            if let Some(err) = resize_err {
                let fail_count = telemetry
                    .consecutive_present_failures
                    .fetch_add(1, Ordering::SeqCst)
                    .saturating_add(1);
                tracing::warn!(
                    "[Elaina Native Stage] D3D11 resize/commit error (consecutive={fail_count}), triggering recovery: {err}"
                );
                let action = recovery.record_present_failure(MAX_CONSECUTIVE_PRESENT_FAILURES);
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
                                    new_dev.Commit().map_err(|e| {
                                        format!(
                                            "DCompositionCommit during resize recovery failed: {e} (hresult=0x{:08X})",
                                            e.code().0 as u32
                                        )
                                    })?;
                                    dcomp_device = new_dev;
                                    dcomp_target = new_target;
                                    dcomp_visual = new_visual;
                                    reloaded.release_cpu_textures();
                                    Ok((new_ren, reloaded))
                                },
                            );
                            match recover_res {
                                Ok((new_ren, reloaded)) => {
                                    tracing::warn!(
                                        "[Elaina Native Stage] D3D11 recovered after resize failure (attempt {attempt})"
                                    );
                                    renderer = Some(new_ren);
                                    active_outfit = Some(reloaded);
                                    recovery.record_success();
                                    telemetry
                                        .consecutive_present_failures
                                        .store(0, Ordering::SeqCst);
                                    if let Ok(mut dr) = telemetry.degraded_reason.lock() {
                                        *dr = None;
                                    }
                                    force_reassert_visibility = true;
                                    if let Ok(mut g) = shared.lock() {
                                        g.degraded_unrecoverable = false;
                                        g.last_error = None;
                                    }
                                }
                                Err(rec_err) => {
                                    tracing::warn!(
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
                        tracing::warn!(
                            "[Elaina Native Stage] D3D11 unrecoverable after resize/commit failures; degrading to Canvas 2D: {err}"
                        );
                        stage_visible = false;
                        last_topmost_reassert = None;
                        mark_stage_degraded(stage_hwnd, shared, telemetry, outfit_ready_cv, err);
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

        let render_result: Result<(), String> =
            if let (Some(ref mut ren), Some(ref outfit)) = (&mut renderer, &active_outfit) {
                ren.render_frame(outfit, &frame, None).and_then(|()| {
                    unsafe {
                        dcomp_device.Commit().map_err(|e| {
                            format!(
                                "DCompositionCommit after Present failed: {e} (hresult=0x{:08X})",
                                e.code().0 as u32
                            )
                        })
                    }
                })
            } else {
                Err("D3D11 renderer or outfit unavailable".into())
            };

        if let Err(err) = render_result {
            let fail_count = telemetry
                .consecutive_present_failures
                .fetch_add(1, Ordering::SeqCst)
                .saturating_add(1);
            tracing::warn!(
                "[Elaina Native Stage] D3D11 render_frame/DCompositionCommit error (consecutive={fail_count}), attempting recovery: {err}"
            );
            let action = recovery.record_present_failure(MAX_CONSECUTIVE_PRESENT_FAILURES);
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
                                unsafe {
                                    new_dev.Commit().map_err(|e| {
                                        format!(
                                            "DCompositionCommit during device recovery failed: {e} (hresult=0x{:08X})",
                                            e.code().0 as u32
                                        )
                                    })?;
                                }
                                dcomp_device = new_dev;
                                dcomp_target = new_target;
                                dcomp_visual = new_visual;
                                reloaded.release_cpu_textures();
                                Ok((new_ren, reloaded))
                            },
                        );
                        match recover_res {
                            Ok((new_ren, reloaded)) => {
                                tracing::warn!(
                                    "[Elaina Native Stage] D3D11 device recovered cleanly (attempt {attempt})"
                                );
                                renderer = Some(new_ren);
                                active_outfit = Some(reloaded);
                                recovery.record_success();
                                telemetry
                                    .consecutive_present_failures
                                    .store(0, Ordering::SeqCst);
                                if let Ok(mut dr) = telemetry.degraded_reason.lock() {
                                    *dr = None;
                                }
                                force_reassert_visibility = true;
                                if let Ok(mut g) = shared.lock() {
                                    g.degraded_unrecoverable = false;
                                    g.last_error = None;
                                }
                            }
                            Err(rec_err) => {
                                tracing::warn!(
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
                    tracing::warn!(
                        "[Elaina Native Stage] D3D11 recovery exhausted after {fail_count} consecutive failures; surfacing degraded for Canvas 2D fallback: {err}"
                    );
                    stage_visible = false;
                    last_topmost_reassert = None;
                    mark_stage_degraded(stage_hwnd, shared, telemetry, outfit_ready_cv, err);
                }
            }
            continue;
        } else {
            let visible_after_present = unsafe { IsWindowVisible(stage_hwnd).as_bool() };
            telemetry
                .native_visible
                .store(visible_after_present, Ordering::SeqCst);
            if visible_after_present {
                telemetry.presented_frames.fetch_add(1, Ordering::SeqCst);
                telemetry
                    .consecutive_present_failures
                    .store(0, Ordering::SeqCst);
                if recovery.consecutive_failures > 0 {
                    recovery.record_success();
                }
                if let Ok(mut dr) = telemetry.degraded_reason.lock() {
                    if dr.is_some() {
                        *dr = None;
                    }
                }
            } else {
                // Stage window unexpectedly vanished right after present: force reassert next tick.
                stage_visible = false;
                force_reassert_visibility = true;
            }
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

    telemetry.stage_hwnd.store(0, Ordering::SeqCst);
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
        can_promote_host_topmost, choose_z_order_action, choose_z_order_action_with_policy,
        compute_effective_visibility, compute_stage_status, hit_test_normalized_letterbox,
        resolve_effective_stage_scale, resolve_effective_stage_scale_with_viewport,
        D3D11RecoveryTracker, RecoveryAction, SharedControl,
        ZOrderAction, MAX_CONSECUTIVE_PRESENT_FAILURES, MAX_D3D11_RECOVERY_ATTEMPTS,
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

        // Newer degrade epoch (3) advances active_mount_epoch so older in-flight epoch-2 syncs are dropped.
        ctrl.visible = true;
        assert!(ctrl.apply_hide_with_epoch(Some(3)));
        assert!(!ctrl.visible);
        assert_eq!(ctrl.active_mount_epoch, 3);
        assert!(!ctrl.apply_hide_with_epoch(Some(2)));

        // Unversioned (legacy) hide still succeeds.
        ctrl.visible = true;
        assert!(ctrl.apply_hide_with_epoch(None));
        assert!(!ctrl.visible);
    }

    #[test]
    fn sync_visibility_ignores_unversioned_hide_when_mounted_and_sets_force_reassert() {
        let mut ctrl = SharedControl::default();
        // Before any mount (active_mount_epoch == 0), prewarm hidden sync is accepted.
        assert!(ctrl.apply_sync_visibility(false, None, false, true));
        assert!(!ctrl.visible);
        assert!(!ctrl.force_reassert_visibility);

        // Mounted epoch 1 becomes visible -> force_reassert_visibility is set.
        ctrl.active_mount_epoch = 1;
        assert!(ctrl.apply_sync_visibility(true, Some(1), false, false));
        assert!(ctrl.visible);
        assert!(ctrl.force_reassert_visibility);

        // Late prewarm (`mount_epoch: None`, `visible: false`) MUST be ignored while mounted.
        ctrl.force_reassert_visibility = false;
        assert!(!ctrl.apply_sync_visibility(false, None, true, true));
        assert!(ctrl.visible);
        assert!(!ctrl.force_reassert_visibility);

        // Even when logical `ctrl.visible` is already true, if Win32 `native_visible_now` is false
        // (e.g. after minimize/modal/OS hide), visible sync MUST set `force_reassert_visibility`.
        ctrl.force_reassert_visibility = false;
        assert!(ctrl.apply_sync_visibility(true, Some(1), false, false));
        assert!(ctrl.force_reassert_visibility);

        // Explicit `layout_path` recovery sync also sets `force_reassert_visibility` even if visible.
        ctrl.force_reassert_visibility = false;
        assert!(ctrl.apply_sync_visibility(true, Some(1), true, true));
        assert!(ctrl.force_reassert_visibility);

        // Steady-state visible sync with native already visible and no layout_path does not churn.
        ctrl.force_reassert_visibility = false;
        assert!(ctrl.apply_sync_visibility(true, Some(1), true, false));
        assert!(!ctrl.force_reassert_visibility);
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
    fn mixed_dpi_expanded_desktop_uses_webview_css_scale_not_mismatched_win_dpi() {
        // Left monitor 2560x1600 @ 200% (dpi=192) + right primary 2560x1440 @ 150% (dpi=144):
        // Expanded window spans 5120px physical; GetDpiForWindow reports 192 (2.0x), while WebView2
        // renders CSS at dpr=1.5 (innerWidth=3413). Stage MUST stay at 1.5 so visuals match DOM hits.
        let s1 = resolve_effective_stage_scale_with_viewport(1.5, 192, Some(3413.0), 5120);
        assert!((s1 - 1.5).abs() < 1e-6, "got {s1}");

        // Reverse: WebView2 at dpr=2.0 (innerWidth=2560) while GetDpiForWindow reports 144 (1.5x).
        let s2 = resolve_effective_stage_scale_with_viewport(2.0, 144, Some(2560.0), 5120);
        assert!((s2 - 2.0).abs() < 1e-6, "got {s2}");

        // Single-monitor WM_DPICHANGED crossing: physical client width jumps immediately from
        // 850*1.5=1275 to 850*2.0=1700 while css_ratio/viewport are still stale at 1.5/850.
        let s3 = resolve_effective_stage_scale_with_viewport(1.5, 192, Some(850.0), 1700);
        assert!((s3 - 2.0).abs() < 1e-6, "got {s3}");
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

    #[test]
    fn topmost_policy_strictly_forbids_hwnd_topmost_when_disallowed_or_modal_suppressed() {
        // Allowed + non-suppressed + owner topmost -> may promote pair.
        assert!(can_promote_host_topmost(true, true, false));
        assert_eq!(
            choose_z_order_action_with_policy(
                true, true, false, false, true, false, false, false, false
            ),
            ZOrderAction::PromotePairTopmost
        );

        // Theater/Settings active (host_topmost_allowed == false): EVEN IF Win32 owner_topmost
        // still transiently reads true, NEVER return PromotePairTopmost; demote stage_hwnd instead!
        assert!(!can_promote_host_topmost(true, false, false));
        assert_eq!(
            choose_z_order_action_with_policy(
                true, false, false, true, true, false, false, false, false
            ),
            ZOrderAction::InsertAfterOwner { demote_first: true }
        );
        assert_eq!(
            choose_z_order_action_with_policy(
                true, false, false, false, false, false, false, true, false
            ),
            ZOrderAction::InsertAfterOwner {
                demote_first: false
            }
        );

        // modal_suppressed == true also strictly forbids PromotePairTopmost.
        assert!(!can_promote_host_topmost(true, true, true));
        assert_eq!(
            choose_z_order_action_with_policy(
                true, true, true, true, true, false, false, false, false
            ),
            ZOrderAction::InsertAfterOwner { demote_first: true }
        );
    }

    #[test]
    fn consecutive_present_failures_transition_to_degraded_at_three() {
        let mut tracker = D3D11RecoveryTracker::default();
        assert_eq!(
            compute_stage_status(false, 0, false, false, 1),
            "supported"
        );

        assert_eq!(
            tracker.record_present_failure(MAX_CONSECUTIVE_PRESENT_FAILURES),
            RecoveryAction::Retry {
                attempt: 1,
                backoff_ms: 120,
            }
        );
        assert!(!tracker.degraded_unrecoverable);
        assert_eq!(
            compute_stage_status(tracker.degraded_unrecoverable, 1, false, true, 1),
            "supported"
        );

        assert_eq!(
            tracker.record_present_failure(MAX_CONSECUTIVE_PRESENT_FAILURES),
            RecoveryAction::Retry {
                attempt: 2,
                backoff_ms: 240,
            }
        );
        assert!(!tracker.degraded_unrecoverable);
        assert_eq!(
            compute_stage_status(tracker.degraded_unrecoverable, 2, false, true, 1),
            "supported"
        );

        // 3rd consecutive failure transitions immediately to GiveUpDegraded -> "degraded".
        assert_eq!(
            tracker.record_present_failure(MAX_CONSECUTIVE_PRESENT_FAILURES),
            RecoveryAction::GiveUpDegraded
        );
        assert!(tracker.degraded_unrecoverable);
        assert_eq!(
            compute_stage_status(tracker.degraded_unrecoverable, 3, true, true, 1),
            "degraded"
        );
        assert_eq!(
            compute_stage_status(false, 3, false, false, 1),
            "degraded"
        );
    }
}
