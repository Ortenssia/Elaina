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
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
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
    GetWindowLongW, GetWindowRect, IsIconic, IsWindow, IsWindowVisible, PeekMessageW,
    RegisterClassExW, SetWindowPos, ShowWindow, TranslateMessage, CS_HREDRAW, CS_VREDRAW,
    GWL_EXSTYLE, GW_HWNDNEXT, HWND_NOTOPMOST, MSG, PM_REMOVE, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOSIZE, SWP_SHOWWINDOW, SW_HIDE, WNDCLASSEXW, WS_EX_NOACTIVATE,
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

struct SharedControl {
    owner_hwnd: isize,
    visible: bool,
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
    // Read-back state populated by the D3D11 stage thread
    loaded_layout_path: Option<PathBuf>,
    outfit_revision: u64,
    adapter_name: String,
    mask_aspect: f32,
    hit_rects: Vec<[f32; 4]>,
    hit_part_rects: Vec<[f32; 5]>,
    last_error: Option<String>,
}

impl Default for SharedControl {
    fn default() -> Self {
        Self {
            owner_hwnd: 0,
            visible: false,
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
            loaded_layout_path: None,
            outfit_revision: 0,
            adapter_name: String::new(),
            mask_aspect: 0.66,
            hit_rects: Vec::new(),
            hit_part_rects: Vec::new(),
            last_error: None,
        }
    }
}

pub struct EmbeddedNativeStage {
    shared: Arc<Mutex<SharedControl>>,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl EmbeddedNativeStage {
    pub fn start() -> Self {
        let shared = Arc::new(Mutex::new(SharedControl::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let shared_bg = Arc::clone(&shared);
        let stop_bg = Arc::clone(&stop);

        let worker = thread::Builder::new()
            .name("elaina-d3d11-stage".into())
            .spawn(move || run_embedded_stage_thread(shared_bg, stop_bg))
            .ok();

        Self {
            shared,
            stop,
            worker,
        }
    }

    pub fn sync(&self, update: EmbeddedStageUpdate, client_known_revision: u64) -> EmbeddedStageReply {
        let mut need_wait_for_outfit = false;
        let requested_path = update.layout_path.clone();

        if let Ok(mut guard) = self.shared.lock() {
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
                if guard.desired_layout_path.as_ref() != Some(path) {
                    guard.desired_layout_path = Some(path.clone());
                }
                if guard.loaded_layout_path.as_ref() != Some(path) {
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
        }

        // Wait briefly (bounded) when loading/switching outfits so the caller receives
        // fresh silhouette hit_rects in the same IPC response without polling.
        if need_wait_for_outfit {
            let deadline = Instant::now() + Duration::from_millis(3500);
            while Instant::now() < deadline {
                let ready = self
                    .shared
                    .lock()
                    .map(|g| {
                        g.loaded_layout_path.as_ref() == requested_path.as_ref()
                            || g.last_error.is_some()
                    })
                    .unwrap_or(true);
                if ready {
                    break;
                }
                thread::sleep(Duration::from_millis(8));
            }
        }

        match self.shared.lock() {
            Ok(guard) => {
                let include_rects = guard.outfit_revision != 0
                    && guard.outfit_revision != client_known_revision;
                let status = if guard.last_error.is_some() && guard.outfit_revision == 0 {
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
        if let Ok(mut guard) = self.shared.lock() {
            guard.visible = false;
            guard.mouth_open = 0.0;
        }
    }

    pub fn shutdown(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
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

fn run_embedded_stage_thread(shared: Arc<Mutex<SharedControl>>, stop: Arc<AtomicBool>) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }

    if let Err(err) = run_embedded_stage_loop(&shared, &stop) {
        if let Ok(mut g) = shared.lock() {
            g.last_error = Some(err);
        }
    }

    unsafe {
        CoUninitialize();
    }
}

fn run_embedded_stage_loop(
    shared: &Arc<Mutex<SharedControl>>,
    stop: &Arc<AtomicBool>,
) -> Result<(), String> {
    let stage_hwnd = create_overlay_stage_window()?;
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

    let mut renderer: Option<D3D11StageRenderer> = None;
    let mut active_outfit: Option<LoadedOutfit> = None;
    let mut active_path: Option<PathBuf> = None;
    let mut motion = StageMotion::default();
    let mut last_mood = String::from("Normal");
    let mut last_posture = String::from("idle_calm");

    let mut stage_visible = false;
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

        let (
            owner_raw,
            want_visible,
            css_left,
            css_top,
            css_width,
            css_height,
            css_ratio,
            desired_path,
            mood,
            pending_motion,
            posture,
            pending_speech,
            mouth_open,
        ) = match shared.lock() {
            Ok(mut g) => (
                g.owner_hwnd,
                g.visible,
                g.css_left,
                g.css_top,
                g.css_width,
                g.css_height,
                g.css_pixel_ratio,
                g.desired_layout_path.clone(),
                g.mood.clone(),
                g.pending_motion_group.take(),
                g.ambient_posture.clone(),
                g.pending_speech_text.take(),
                g.mouth_open,
            ),
            Err(_) => break,
        };

        // Load or hot-swap outfit whenever desired_path changes.
        if let Some(ref path) = desired_path {
            if active_path.as_ref() != Some(path) {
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
                                    g.last_error = None;
                                }
                            }
                            Err(err) => {
                                if let Ok(mut g) = shared.lock() {
                                    g.last_error = Some(err);
                                }
                            }
                        }
                    }
                    Err(err) => {
                        if let Ok(mut g) = shared.lock() {
                            g.last_error = Some(err);
                        }
                    }
                }
            }
        }

        // Apply motion state deltas.
        if mood != last_mood {
            motion.set_mood(&mood);
            last_mood = mood;
        }
        if posture != last_posture {
            motion.set_posture(parse_ambient_posture(&posture));
            last_posture = posture;
        }
        if let Some(group) = pending_motion {
            motion.trigger_motion(&group);
        }
        if let Some(speech) = pending_speech {
            motion.push_speech_text(&speech);
        }

        // Check owner Tauri window visibility & minimize state.
        let owner_hwnd = HWND(owner_raw as *mut _);
        let owner_live = owner_raw != 0
            && unsafe {
                IsWindow(Some(owner_hwnd)).as_bool()
                    && IsWindowVisible(owner_hwnd).as_bool()
                    && !IsIconic(owner_hwnd).as_bool()
            };

        let should_show = want_visible && owner_live && renderer.is_some() && active_outfit.is_some();
        if !should_show {
            if stage_visible {
                unsafe {
                    let _ = ShowWindow(stage_hwnd, SW_HIDE);
                }
                stage_visible = false;
            }
            last_frame = Instant::now();
            thread::sleep(Duration::from_millis(60));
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
        let scale = if css_ratio >= 0.5 {
            css_ratio
        } else {
            win_dpi as f32 / 96.0
        };
        let target_x = client_origin.x + (css_left * scale).round() as i32;
        let target_y = client_origin.y + (css_top * scale).round() as i32;
        let target_w = (css_width * scale).round().clamp(32.0, 3200.0) as u32;
        let target_h = (css_height * scale).round().clamp(32.0, 3200.0) as u32;

        // Keep stage_hwnd glued immediately beneath owner_hwnd in Z-order (matching topmost status).
        unsafe {
            let owner_topmost = (GetWindowLongW(owner_hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0) != 0;
            let stage_topmost = (GetWindowLongW(stage_hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0) != 0;
            if !owner_topmost && stage_topmost {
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

            let next_after_owner = GetWindow(owner_hwnd, GW_HWNDNEXT).ok();
            let z_drifted = next_after_owner != Some(stage_hwnd);
            let geom_changed = last_pos != Some((target_x, target_y, target_w, target_h));

            if !stage_visible || geom_changed || z_drifted {
                let _ = SetWindowPos(
                    stage_hwnd,
                    Some(owner_hwnd),
                    target_x,
                    target_y,
                    target_w as i32,
                    target_h as i32,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
                if let Some(ref mut ren) = renderer {
                    if last_pos.map(|p| (p.2, p.3)) != Some((target_w, target_h)) {
                        ren.resize(target_w, target_h);
                        let _ = dcomp_device.Commit();
                    }
                }
                stage_visible = true;
                last_pos = Some((target_x, target_y, target_w, target_h));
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

        // Update cursor gaze and hair/skirt hover micro-breeze directly via Win32 (zero JS IPC!).
        unsafe {
            let mut cursor = POINT::default();
            let mut srect = RECT::default();
            if GetCursorPos(&mut cursor).is_ok() && GetWindowRect(stage_hwnd, &mut srect).is_ok() {
                let hovering = cursor.x >= srect.left
                    && cursor.x <= srect.right
                    && cursor.y >= srect.top
                    && cursor.y <= srect.bottom;
                let cx = (srect.left + srect.right) as f32 * 0.5;
                let cy = srect.top as f32 + (srect.bottom - srect.top) as f32 * 0.28;
                let nx = ((cursor.x as f32 - cx) / 520.0).clamp(-1.0, 1.0);
                let ny = ((cursor.y as f32 - cy) / 420.0).clamp(-1.0, 1.0);
                motion.set_cursor_normalized(nx, ny, hovering);
                if hovering {
                    if let Some((pcx, pcy)) = prev_cursor_pos {
                        let sh = (srect.bottom - srect.top).max(1) as f32;
                        let norm_v = ((cursor.y - srect.top) as f32 / sh).clamp(0.0, 1.0);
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

        let frame = motion.step_with_audio(
            dt,
            MouthShapeFrame {
                open: mouth_open,
                form: 0.0,
            },
        );

        if let (Some(ref mut ren), Some(ref outfit)) = (&mut renderer, &active_outfit) {
            let _ = ren.render_frame(outfit, &frame, None);
        }

        // Adaptive frame pacing:
        // - Active state (hover, drag, gesture, life-beat, blink, speech, spring recoil):
        //   run at full monitor hardware VSync (60/120/144/165Hz) with zero extra sleep.
        // - Quiet breathing standby: pace to ~30 FPS (33ms frame budget) to cut idle GPU/CPU
        //   wakeups by 60–80%, snapping back to full VSync on the very first active frame.
        if motion.needs_high_refresh(mouth_open) {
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
