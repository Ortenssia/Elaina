use crate::audio::{AtomicMouthSignal, NativeAudioLipSync};
use crate::d3d11_renderer::D3D11StageRenderer;
use crate::hud::{
    synthesize_preview_reply, HudHit, HudLayout, HudState, RectF, TelemetrySnapshot, QUICK_MOODS,
};
use crate::layout::{discover_all_outfits, load_outfit, LoadedOutfit};
use crate::mask::AlphaMask;
use crate::motion::{MotionFrame, StageMotion};
use crate::renderer::StageRenderer;
use std::cell::RefCell;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use windows::core::{w, Interface};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::DirectComposition::{
    DCompositionCreateDevice, IDCompositionDevice, IDCompositionTarget, IDCompositionVisual,
};
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
use windows::Win32::UI::HiDpi::{
    GetDpiForSystem, GetDpiForWindow, SetProcessDpiAwarenessContext,
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::Input::Ime::{
    ImmGetCompositionStringW, ImmGetContext, ImmReleaseContext, ImmSetCompositionWindow,
    CFS_POINT, COMPOSITIONFORM, GCS_COMPSTR,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, VK_BACK, VK_ESCAPE, VK_RETURN, VK_SPACE, VK_TAB,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetCursorPos,
    GetSystemMetrics, GetWindowLongPtrW, GetWindowRect, LoadCursorW, PeekMessageW, PostQuitMessage,
    RegisterClassExW, SetWindowLongPtrW, SetWindowPos, ShowWindow, TranslateMessage, CS_HREDRAW,
    CS_VREDRAW, GWLP_USERDATA, HTCLIENT, HTTRANSPARENT, IDC_ARROW, MSG, PM_REMOVE, SM_CXSCREEN,
    SM_CYSCREEN, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SW_MINIMIZE, SW_SHOW,
    WM_CHAR, WM_CLOSE, WM_DESTROY, WM_IME_COMPOSITION, WM_IME_ENDCOMPOSITION,
    WM_IME_STARTCOMPOSITION, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
    WM_MOUSEWHEEL, WM_NCHITTEST, WM_QUIT, WM_RBUTTONUP, WM_SIZE, WNDCLASSEXW,
    WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP, WS_VISIBLE,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenderBackend {
    D3D11,
    WgpuDx12,
}

enum ActiveRenderer {
    D3D11(D3D11StageRenderer),
    Wgpu(StageRenderer),
}

impl ActiveRenderer {
    fn adapter_name(&self) -> &str {
        match self {
            Self::D3D11(r) => r.adapter_name(),
            Self::Wgpu(r) => r.adapter_name(),
        }
    }

    fn backend_label(&self) -> &'static str {
        match self {
            Self::D3D11(_) => "D3D11+resvg",
            Self::Wgpu(_) => "wgpu-DX12",
        }
    }

    fn resize(&mut self, w: u32, h: u32) {
        match self {
            Self::D3D11(r) => r.resize(w, h),
            Self::Wgpu(r) => r.resize(w, h),
        }
    }

    fn reload_outfit(&mut self, outfit: &LoadedOutfit) -> Result<(), String> {
        match self {
            Self::D3D11(r) => r.reload_outfit(outfit),
            Self::Wgpu(r) => {
                r.reload_outfit(outfit);
                Ok(())
            }
        }
    }

    fn render_frame(
        &mut self,
        outfit: &LoadedOutfit,
        motion: &MotionFrame,
        hud: Option<(&HudState, &HudLayout)>,
    ) -> Result<(), String> {
        match self {
            Self::D3D11(r) => r.render_frame(outfit, motion, hud),
            Self::Wgpu(r) => r.render_frame(outfit, motion),
        }
    }
}

pub struct StageLaunchConfig {
    pub width: u32,
    pub height: u32,
    pub target_fps: u32,
    pub benchmark_secs: Option<f32>,
    pub backend: RenderBackend,
    pub wav_path: Option<PathBuf>,
}

enum StageAction {
    PartClick(&'static str),
    SetMood(&'static str),
    CycleOutfit,
    SelectOutfit(usize),
    DemoSpeech,
    SubmitChat(String),
    ToggleMaximize,
}

enum DragMode {
    Window {
        start_cursor: POINT,
        start_win_pos: POINT,
        down_client: (f32, f32),
        moved: bool,
    },
    Brooch {
        start_client: (f32, f32),
        start_offset_dip: (f32, f32),
        moved: bool,
    },
}

struct WindowState {
    mask: AlphaMask,
    hud: HudState,
    layout: HudLayout,
    dpi_scale: f32,
    client_w: u32,
    client_h: u32,
    pending_resize: Option<(u32, u32)>,
    pending_zoom_delta: i32,
    pending_actions: Vec<StageAction>,
    drag: Option<DragMode>,
    should_quit: bool,
}

impl WindowState {
    fn refresh_layout(&mut self) {
        self.layout = self
            .hud
            .compute_layout(self.client_w, self.client_h, self.dpi_scale);
    }

    fn is_character_opaque(&self, px: f32, py: f32) -> bool {
        let cr = self.layout.char_rect;
        if !cr.contains(px, py) {
            return false;
        }
        self.mask
            .is_opaque(px - cr.x, py - cr.y, cr.w.max(1.0), cr.h.max(1.0))
    }

    fn character_part_at(&self, px: f32, py: f32) -> Option<&'static str> {
        let cr = self.layout.char_rect;
        if !cr.contains(px, py) {
            return None;
        }
        self.mask
            .semantic_part_at(px - cr.x, py - cr.y, cr.w.max(1.0), cr.h.max(1.0))
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ProcessTelemetry {
    pub working_set_mb: f64,
    pub private_mb: f64,
    pub cpu_time_secs: f64,
}

pub fn sample_process_telemetry() -> ProcessTelemetry {
    unsafe {
        let proc = GetCurrentProcess();
        let mut pmc = PROCESS_MEMORY_COUNTERS::default();
        let (ws, private) = if K32GetProcessMemoryInfo(
            proc,
            &mut pmc,
            std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        )
        .as_bool()
        {
            (
                pmc.WorkingSetSize as f64 / (1024.0 * 1024.0),
                pmc.PagefileUsage as f64 / (1024.0 * 1024.0),
            )
        } else {
            (0.0, 0.0)
        };
        let mut create = std::mem::zeroed();
        let mut exit = std::mem::zeroed();
        let mut kernel = std::mem::zeroed();
        let mut user = std::mem::zeroed();
        let cpu = if GetProcessTimes(proc, &mut create, &mut exit, &mut kernel, &mut user).is_ok() {
            let k = ((kernel.dwHighDateTime as u64) << 32) | (kernel.dwLowDateTime as u64);
            let u = ((user.dwHighDateTime as u64) << 32) | (user.dwLowDateTime as u64);
            (k + u) as f64 * 1e-7
        } else {
            0.0
        };
        ProcessTelemetry {
            working_set_mb: ws,
            private_mb: private,
            cpu_time_secs: cpu,
        }
    }
}

fn discover_project_root() -> Option<PathBuf> {
    let mut seeds = Vec::new();
    if let Ok(cwd) = std::env::current_dir() {
        seeds.push(cwd);
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            seeds.push(dir.to_path_buf());
        }
    }
    for seed in seeds {
        for ancestor in seed.ancestors() {
            if ancestor.join("Data").join("Fonts").is_dir() {
                return Some(ancestor.to_path_buf());
            }
        }
    }
    None
}

pub fn run_native_stage(mut outfit: LoadedOutfit, cfg: StageLaunchConfig) -> Result<(), String> {
    let t_start = Instant::now();
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let mask = AlphaMask::from_outfit(&outfit, 480);
    let mask_kb = mask.memory_bytes() as f64 / 1024.0;

    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
    let result = run_stage_inner(&mut outfit, mask, mask_kb, cfg, t_start);
    unsafe {
        CoUninitialize();
    }
    result
}

fn run_stage_inner(
    outfit: &mut LoadedOutfit,
    mask: AlphaMask,
    mask_kb: f64,
    cfg: StageLaunchConfig,
    t_start: Instant,
) -> Result<(), String> {
    let all_outfits = discover_all_outfits();
    let outfit_names: Vec<String> = if all_outfits.is_empty() {
        vec![outfit.model_name.clone()]
    } else {
        all_outfits
            .iter()
            .map(|p| {
                p.parent()
                    .and_then(|d| d.parent())
                    .and_then(|d| d.file_name())
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| "服装".to_string())
            })
            .collect()
    };
    let mut outfit_index = outfit_names
        .iter()
        .position(|n| n == &outfit.model_name)
        .unwrap_or(0);

    let system_dpi = unsafe { GetDpiForSystem() }.max(96);
    let init_dpi_scale = system_dpi as f32 / 96.0;
    let init_w = ((cfg.width as f32 * init_dpi_scale).round() as u32).max(520);
    let init_h = ((cfg.height as f32 * init_dpi_scale).round() as u32).max(460);

    let hud_init = HudState::new(outfit_names.clone(), outfit_index);
    let layout_init = hud_init.compute_layout(init_w, init_h, init_dpi_scale);

    let state = Box::new(RefCell::new(WindowState {
        mask,
        hud: hud_init,
        layout: layout_init,
        dpi_scale: init_dpi_scale,
        client_w: init_w,
        client_h: init_h,
        pending_resize: None,
        pending_zoom_delta: 0,
        pending_actions: Vec::new(),
        drag: None,
        should_quit: false,
    }));
    let state_ptr = Box::into_raw(state);

    let hwnd = create_transparent_stage_window(init_w, init_h, state_ptr)?;
    let win_dpi = unsafe { GetDpiForWindow(hwnd) }.max(96);
    let dpi_scale = win_dpi as f32 / 96.0;
    let physical_w = ((cfg.width as f32 * dpi_scale).round() as u32).max(520);
    let physical_h = ((cfg.height as f32 * dpi_scale).round() as u32).max(460);
    if physical_w != init_w || physical_h != init_h {
        unsafe {
            let _ = SetWindowPos(
                hwnd,
                None,
                0,
                0,
                physical_w as i32,
                physical_h as i32,
                SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    }
    unsafe {
        let mut st = (*state_ptr).borrow_mut();
        st.dpi_scale = dpi_scale;
        st.client_w = physical_w;
        st.client_h = physical_h;
        st.refresh_layout();
    }

    let dcomp_device: IDCompositionDevice = unsafe {
        DCompositionCreateDevice::<Option<&IDXGIDevice>, IDCompositionDevice>(None)
            .map_err(|e| format!("DCompositionCreateDevice failed: {e}"))?
    };
    let dcomp_target: IDCompositionTarget = unsafe {
        dcomp_device
            .CreateTargetForHwnd(hwnd, true)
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

    let project_root = discover_project_root();
    let mut renderer = match cfg.backend {
        RenderBackend::D3D11 => ActiveRenderer::D3D11(D3D11StageRenderer::new(
            &dcomp_visual,
            physical_w,
            physical_h,
            outfit,
            project_root.as_deref(),
            dpi_scale,
            true,
        )?),
        RenderBackend::WgpuDx12 => ActiveRenderer::Wgpu(unsafe {
            StageRenderer::new_from_composition_visual(
                dcomp_visual.as_raw(),
                physical_w,
                physical_h,
                outfit,
            )?
        }),
    };
    unsafe {
        dcomp_device
            .Commit()
            .map_err(|e| format!("DirectComposition post-configure Commit failed: {e}"))?;
    }
    outfit.release_cpu_textures();

    let mouth_signal = AtomicMouthSignal::new();
    let mut audio_player = NativeAudioLipSync::new(mouth_signal.clone());
    if let Some(ref wav) = cfg.wav_path {
        if let Err(err) = audio_player.play_wav_file(wav) {
            eprintln!("[Elaina Stage P3] WAV playback error: {err}");
        }
    }

    let boot_ms = t_start.elapsed().as_secs_f64() * 1000.0;
    let init_tel = sample_process_telemetry();
    println!(
        "[Elaina Stage P3 | {}] Ready in {:.1} ms | DPI: {} ({:.0}%) | Physical: {}x{} | GPU: {} | Outfit: {} ({} layers, {} mouths, {:.2} MB textures, {:.1} KB hit-mask) | WS: {:.1} MB | Private: {:.1} MB",
        renderer.backend_label(),
        boot_ms,
        win_dpi,
        dpi_scale * 100.0,
        physical_w,
        physical_h,
        renderer.adapter_name(),
        outfit.model_name,
        outfit.layers.len(),
        outfit.mouth_variants.len(),
        outfit.total_texture_bytes as f64 / (1024.0 * 1024.0),
        mask_kb,
        init_tel.working_set_mb,
        init_tel.private_mb,
    );
    println!(
        "[Elaina Stage P3] Zero-WebView2 Native UI: Hover Elaina -> Star Brooch | Right-click anywhere -> Summon Folio | Compass -> Drag Brooch | Enter -> IME Chat | Tab -> Next Outfit ({} found)",
        outfit_names.len()
    );

    let mut motion = StageMotion::default();
    let frame_budget = Duration::from_secs_f64(1.0 / cfg.target_fps.clamp(15, 144) as f64);
    let mut last_frame = Instant::now();
    let mut report_anchor = Instant::now();
    let mut report_frames = 0u32;
    let mut report_cpu_start = init_tel.cpu_time_secs;
    let run_start = Instant::now();
    let mut current_w = physical_w;
    let mut current_h = physical_h;
    let mut saved_restore_rect: Option<RECT> = None;

    let mut msg = MSG::default();
    loop {
        let mut quit = false;
        unsafe {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == WM_QUIT {
                    quit = true;
                    break;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        if quit {
            break;
        }

        let (pending_resize, zoom_delta, actions, want_quit) = unsafe {
            let mut st = (*state_ptr).borrow_mut();
            (
                st.pending_resize.take(),
                std::mem::replace(&mut st.pending_zoom_delta, 0),
                std::mem::take(&mut st.pending_actions),
                st.should_quit,
            )
        };
        if want_quit {
            break;
        }

        for action in actions {
            match action {
                StageAction::PartClick(part) => {
                    let (mood, trigger, jp, zh, badge) = match part {
                        "head" => (
                            "Happy",
                            "Tap",
                            "ふふ……髪を乱さないでくださいね。",
                            "嗯？摸头可不算数哦，轻一点就好，别把刚整理好的头发弄乱了。",
                            "愉悦",
                        ),
                        "hand" => (
                            "Gentle",
                            "action_wave",
                            "手を繋ぐなんて……今回だけですよ。",
                            "牵手什么的……好吧，只限这一次哦。",
                            "温柔",
                        ),
                        "chest" | "skirt" => (
                            "Embarrassed",
                            "action_flinch",
                            "ちょっと、どこを触っているんですか……もう。",
                            "喂！你在乱点哪里啊，真是的……小心我用魔法把你变成青蛙。",
                            "害羞",
                        ),
                        _ => (
                            "Teasing",
                            "action_head_tilt",
                            "ふふん、そんなに私が気になりますか？",
                            "哼哼，怎么突然这么在意我？",
                            "打趣",
                        ),
                    };
                    motion.set_mood(mood);
                    motion.trigger_motion(trigger);
                    motion.push_speech_text(zh);
                    unsafe {
                        let mut st = (*state_ptr).borrow_mut();
                        st.hud.active_mood = mood.to_string();
                        st.hud.say(jp, zh, badge);
                        st.refresh_layout();
                    }
                }
                StageAction::SetMood(mood) => {
                    motion.set_mood(mood);
                    if mood == "Proud" || mood == "Smug" {
                        motion.trigger_motion("action_puff_proud");
                    } else if mood == "Sigh" || mood == "Sad" {
                        motion.trigger_motion("action_sigh_sink");
                    } else if mood == "Deadpan" {
                        motion.trigger_motion("action_head_tilt");
                    }
                    unsafe {
                        (*state_ptr).borrow_mut().hud.active_mood = mood.to_string();
                    }
                }
                StageAction::DemoSpeech => {
                    let zh = "没错，我就是那位集美貌与才华于一身的灰之魔女伊蕾娜！";
                    motion.set_mood("Proud");
                    motion.trigger_motion("action_puff_proud");
                    motion.push_speech_text(zh);
                    unsafe {
                        let mut st = (*state_ptr).borrow_mut();
                        st.hud.active_mood = "Proud".to_string();
                        st.hud.say(
                            "そう、美貌と才能を兼ね備えた灰の魔女イレイナです！",
                            zh,
                            "得意",
                        );
                        st.refresh_layout();
                    }
                }
                StageAction::SubmitChat(text) => {
                    let (jp, zh, mood, badge) = synthesize_preview_reply(&text);
                    motion.set_mood(mood);
                    motion.trigger_motion("Tap");
                    motion.push_speech_text(zh);
                    unsafe {
                        let mut st = (*state_ptr).borrow_mut();
                        st.hud.active_mood = mood.to_string();
                        st.hud.brooch_open = false;
                        st.hud.reset_brooch_pin_if_closed();
                        st.hud.say(jp, zh, badge);
                        st.refresh_layout();
                    }
                }
                StageAction::CycleOutfit => {
                    if all_outfits.len() > 1 {
                        let next_idx = (outfit_index + 1) % all_outfits.len();
                        switch_outfit(
                            &all_outfits,
                            next_idx,
                            &mut outfit_index,
                            outfit,
                            &mut renderer,
                            state_ptr,
                        );
                    }
                }
                StageAction::SelectOutfit(idx) => {
                    if idx < all_outfits.len() && idx != outfit_index {
                        switch_outfit(
                            &all_outfits,
                            idx,
                            &mut outfit_index,
                            outfit,
                            &mut renderer,
                            state_ptr,
                        );
                    }
                }
                StageAction::ToggleMaximize => unsafe {
                    let mut st = (*state_ptr).borrow_mut();
                    if let Some(restore) = saved_restore_rect.take() {
                        let rw = (restore.right - restore.left).max(520) as u32;
                        let rh = (restore.bottom - restore.top).max(460) as u32;
                        let _ = SetWindowPos(
                            hwnd,
                            None,
                            restore.left,
                            restore.top,
                            rw as i32,
                            rh as i32,
                            SWP_NOZORDER | SWP_NOACTIVATE,
                        );
                        st.hud.is_maximized = false;
                        st.pending_resize = Some((rw, rh));
                    } else {
                        let mut cur = RECT::default();
                        if GetWindowRect(hwnd, &mut cur).is_ok() {
                            saved_restore_rect = Some(cur);
                        }
                        let sw = GetSystemMetrics(SM_CXSCREEN).max(960) as u32;
                        let sh = GetSystemMetrics(SM_CYSCREEN).max(680) as u32;
                        let _ = SetWindowPos(
                            hwnd,
                            None,
                            0,
                            0,
                            sw as i32,
                            sh as i32,
                            SWP_NOZORDER | SWP_NOACTIVATE,
                        );
                        st.hud.is_maximized = true;
                        st.pending_resize = Some((sw, sh));
                    }
                },
            }
        }

        if zoom_delta != 0 {
            let factor = if zoom_delta > 0 { 1.06f32 } else { 1.0 / 1.06f32 };
            let next_w = ((current_w as f32 * factor).round() as u32).clamp(620, 2400);
            let next_h = ((current_h as f32 * factor).round() as u32).clamp(480, 1800);
            if next_w != current_w || next_h != current_h {
                current_w = next_w;
                current_h = next_h;
                unsafe {
                    let _ = SetWindowPos(
                        hwnd,
                        None,
                        0,
                        0,
                        current_w as i32,
                        current_h as i32,
                        SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                    let mut st = (*state_ptr).borrow_mut();
                    st.client_w = current_w;
                    st.client_h = current_h;
                    st.refresh_layout();
                }
                renderer.resize(current_w, current_h);
                let _ = unsafe { dcomp_device.Commit() };
            }
        } else if let Some((rw, rh)) = pending_resize {
            if rw > 0 && rh > 0 {
                current_w = rw;
                current_h = rh;
                unsafe {
                    let mut st = (*state_ptr).borrow_mut();
                    st.client_w = rw;
                    st.client_h = rh;
                    st.refresh_layout();
                }
                renderer.resize(rw, rh);
                let _ = unsafe { dcomp_device.Commit() };
            }
        }

        update_cursor_and_hover(hwnd, state_ptr, &mut motion);

        let now = Instant::now();
        let dt = (now - last_frame).as_secs_f32().min(0.1);
        last_frame = now;
        let motion_frame = motion.step_with_audio(dt, mouth_signal.read());

        unsafe {
            let mut st = (*state_ptr).borrow_mut();
            st.hud.tick(dt);
            let hud_ref = &st.hud;
            let lay_ref = &st.layout;
            if let Err(err) = renderer.render_frame(outfit, &motion_frame, Some((hud_ref, lay_ref)))
            {
                eprintln!("[Elaina Stage P3] render error: {err}");
            }
        }
        report_frames += 1;

        let report_elapsed = report_anchor.elapsed().as_secs_f64();
        if report_elapsed >= 1.25 {
            let tel = sample_process_telemetry();
            let fps = report_frames as f64 / report_elapsed;
            let cpu_pct = ((tel.cpu_time_secs - report_cpu_start) / report_elapsed) * 100.0;
            unsafe {
                (*state_ptr).borrow_mut().hud.telemetry = TelemetrySnapshot {
                    fps: fps as f32,
                    ws_mb: tel.working_set_mb as f32,
                    private_mb: tel.private_mb as f32,
                    cpu_pct: cpu_pct as f32,
                };
            }
            println!(
                "[Elaina Stage P3] FPS: {:5.1} | WS: {:5.1} MB | Private: {:5.1} MB | CPU (1-core): {:4.2}% | Mood: {} | Viewport: {}x{}",
                fps, tel.working_set_mb, tel.private_mb, cpu_pct, motion.active_mood(), current_w, current_h
            );
            report_anchor = Instant::now();
            report_frames = 0;
            report_cpu_start = tel.cpu_time_secs;
        }

        if let Some(secs) = cfg.benchmark_secs {
            if run_start.elapsed().as_secs_f32() >= secs {
                let tel = sample_process_telemetry();
                let elapsed = run_start.elapsed().as_secs_f64().max(0.001);
                let cpu_pct = ((tel.cpu_time_secs - init_tel.cpu_time_secs) / elapsed) * 100.0;
                println!(
                    "[Elaina Stage P3] Benchmark finished ({:.2}s) | WS: {:.1} MB | Private: {:.1} MB | Avg CPU (1-core): {:.2}%",
                    elapsed, tel.working_set_mb, tel.private_mb, cpu_pct
                );
                break;
            }
        }

        let work_time = now.elapsed();
        if work_time < frame_budget {
            std::thread::sleep(frame_budget - work_time);
        }
    }

    audio_player.stop();
    drop(renderer);
    drop(dcomp_visual);
    drop(dcomp_target);
    drop(dcomp_device);
    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
        let _ = DestroyWindow(hwnd);
        drop(Box::from_raw(state_ptr));
    }
    Ok(())
}

fn switch_outfit(
    all_outfits: &[PathBuf],
    next_idx: usize,
    outfit_index: &mut usize,
    outfit: &mut LoadedOutfit,
    renderer: &mut ActiveRenderer,
    state_ptr: *mut RefCell<WindowState>,
) {
    let next_path = &all_outfits[next_idx];
    let swap_t = Instant::now();
    match load_outfit(next_path) {
        Ok(mut next_outfit) => {
            let next_mask = AlphaMask::from_outfit(&next_outfit, 480);
            if let Err(err) = renderer.reload_outfit(&next_outfit) {
                eprintln!("[Elaina Stage P3] reload_outfit failed: {err}");
            } else {
                next_outfit.release_cpu_textures();
                *outfit = next_outfit;
                *outfit_index = next_idx;
                unsafe {
                    let mut st = (*state_ptr).borrow_mut();
                    st.mask = next_mask;
                    st.hud.active_outfit_idx = next_idx;
                }
                println!(
                    "[Elaina Stage P3] Switched outfit -> {} ({} layers, {} mouths) in {:.1} ms",
                    outfit.model_name,
                    outfit.layers.len(),
                    outfit.mouth_variants.len(),
                    swap_t.elapsed().as_secs_f64() * 1000.0
                );
            }
        }
        Err(err) => eprintln!("[Elaina Stage P3] load outfit failed: {err}"),
    }
}

fn update_cursor_and_hover(
    hwnd: HWND,
    state_ptr: *mut RefCell<WindowState>,
    motion: &mut StageMotion,
) {
    unsafe {
        let mut cursor = POINT::default();
        let mut win_rect = RECT::default();
        if GetCursorPos(&mut cursor).is_ok() && GetWindowRect(hwnd, &mut win_rect).is_ok() {
            let mut client_pt = cursor;
            let _ = ScreenToClient(hwnd, &mut client_pt);
            let px = client_pt.x as f32;
            let py = client_pt.y as f32;

            let mut st = (*state_ptr).borrow_mut();
            let hit = st.hud.hit_test(&st.layout, px, py);
            let over_mascot = st.is_character_opaque(px, py);
            st.hud.hovered_hit = hit;
            st.hud.hover_hud = hit != HudHit::None;
            st.hud.hover_mascot = over_mascot;

            let cr: RectF = st.layout.char_rect;
            let cx = win_rect.left as f32 + cr.x + cr.w * 0.5;
            let cy = win_rect.top as f32 + cr.y + cr.h * 0.28;
            let nx = ((cursor.x as f32 - cx) / 520.0).clamp(-1.0, 1.0);
            let ny = ((cursor.y as f32 - cy) / 420.0).clamp(-1.0, 1.0);
            motion.set_cursor_normalized(nx, ny, over_mascot || hit != HudHit::None);
        }
    }
}

fn create_transparent_stage_window(
    width: u32,
    height: u32,
    state_ptr: *mut RefCell<WindowState>,
) -> Result<HWND, String> {
    unsafe {
        let hinstance = GetModuleHandleW(None).map_err(|e| format!("GetModuleHandleW: {e}"))?;
        let class_name = w!("ElainaCompanionStageP3");
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(stage_wnd_proc),
            hInstance: hinstance.into(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: class_name,
            ..Default::default()
        };
        let _ = RegisterClassExW(&wc);

        let screen_w = GetSystemMetrics(SM_CXSCREEN).max(width as i32);
        let screen_h = GetSystemMetrics(SM_CYSCREEN).max(height as i32);
        let pos_x = (screen_w - width as i32 - 36).max(20);
        let pos_y = (screen_h - height as i32 - 64).max(20);

        let hwnd = CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            class_name,
            w!("Elaina Native Stage P3"),
            WS_POPUP | WS_VISIBLE,
            pos_x,
            pos_y,
            width as i32,
            height as i32,
            None,
            None,
            Some(hinstance.into()),
            None,
        )
        .map_err(|e| format!("CreateWindowExW failed: {e}"))?;

        SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_ptr as isize);
        let _ = ShowWindow(hwnd, SW_SHOW);
        Ok(hwnd)
    }
}

unsafe fn handle_hud_click(hwnd: HWND, st: &mut WindowState, hit: HudHit) {
    match hit {
        HudHit::Brooch => {
            if !st.hud.edit_mode {
                st.hud.brooch_open = !st.hud.brooch_open;
                st.hud.reset_brooch_pin_if_closed();
                st.refresh_layout();
            }
        }
        HudHit::FolioMic => {
            st.hud.mic_active = !st.hud.mic_active;
            st.hud.status_label = if st.hud.mic_active {
                "聆听中".to_string()
            } else {
                "魔力充沛".to_string()
            };
            st.hud.brooch_open = false;
            st.hud.reset_brooch_pin_if_closed();
            if st.hud.mic_active {
                st.hud.say(
                    "耳を澄ませていますよ。どうぞお話しください。",
                    "我已经竖起耳朵在听啦，想说什么都可以哦。",
                    "聆听",
                );
            }
            st.refresh_layout();
        }
        HudHit::FolioChat => {
            st.hud.chat_open = !st.hud.chat_open;
            st.hud.brooch_open = false;
            st.hud.reset_brooch_pin_if_closed();
            st.refresh_layout();
        }
        HudHit::FolioHandbook | HudHit::HeaderHandbook => {
            st.hud.brooch_open = false;
            st.hud.reset_brooch_pin_if_closed();
            st.hud.say(
                "旅の記憶は、すべてこの手記に綴られています。",
                "旅途手记记录着我们走过的每一页见闻——当前原生引擎零 WebView2 运行中。",
                "手记",
            );
            st.refresh_layout();
        }
        HudHit::FolioTheater => {
            st.hud.theater_open = !st.hud.theater_open;
            st.hud.brooch_open = false;
            st.hud.reset_brooch_pin_if_closed();
            st.hud.say(
                "次の物語の舞台を開きましょうか？",
                "妮可冒险谭将在正式集成主程序时按需拉起独立 WebView2 剧场，关闭即销毁不占常驻内存。",
                "绘卷",
            );
            st.refresh_layout();
        }
        HudHit::FolioDesktop | HudHit::ChatDesktop => {
            st.hud.brooch_open = false;
            st.hud.reset_brooch_pin_if_closed();
            st.hud.say(
                "ふむふむ、今はこんな画面を見ているのですね。",
                "嗯哼，正在看很有趣的东西呢……放心，我会乖乖待在桌面角落陪你的。",
                "观景",
            );
            st.refresh_layout();
        }
        HudHit::ChatSelfie => {
            st.hud.say(
                "私と一緒に写るのですか？……まあ、特別に許可します。",
                "想和我一起合影留念吗？……真拿你没办法，那就特别允许吧。",
                "合影",
            );
            st.refresh_layout();
        }
        HudHit::RitualVoice => {
            st.hud.voice_enabled = !st.hud.voice_enabled;
        }
        HudHit::RitualCloseEyes => {
            st.hud.close_eyes = !st.hud.close_eyes;
            st.pending_actions.push(StageAction::SetMood(if st.hud.close_eyes {
                "Sleepy"
            } else {
                "Normal"
            }));
        }
        HudHit::RitualSettings => {
            st.hud.settings_drawer_open = !st.hud.settings_drawer_open;
            st.refresh_layout();
        }
        HudHit::WinMinimize => {
            st.hud.brooch_open = false;
            st.hud.reset_brooch_pin_if_closed();
            let _ = ShowWindow(hwnd, SW_MINIMIZE);
        }
        HudHit::WinMaximize => {
            st.hud.brooch_open = false;
            st.hud.reset_brooch_pin_if_closed();
            st.pending_actions.push(StageAction::ToggleMaximize);
        }
        HudHit::WinClose => {
            st.should_quit = true;
            PostQuitMessage(0);
        }
        HudHit::HeaderLayoutEdit => {
            st.hud.edit_mode = !st.hud.edit_mode;
            if st.hud.edit_mode {
                st.hud.brooch_open = false;
                st.hud.reset_brooch_pin_if_closed();
            }
            st.refresh_layout();
        }
        HudHit::HeaderTelemetry => {
            st.hud.telemetry_pinned = !st.hud.telemetry_pinned;
        }
        HudHit::BubbleClose => {
            st.hud.bubble_visible = false;
        }
        HudHit::ChatSend => {
            if let Some(submitted) = st.hud.take_submitted_text() {
                st.pending_actions.push(StageAction::SubmitChat(submitted));
            }
        }
        HudHit::WardrobeOutfit(idx) => {
            st.pending_actions.push(StageAction::SelectOutfit(idx));
        }
        HudHit::WardrobeMood(idx) => {
            if let Some((mood_key, _)) = QUICK_MOODS.get(idx) {
                st.pending_actions.push(StageAction::SetMood(mood_key));
            }
        }
        _ => {}
    }
}

unsafe extern "system" fn stage_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const RefCell<WindowState>;
    if !ptr.is_null() {
        match msg {
            WM_NCHITTEST => {
                let sx = (lparam.0 & 0xFFFF) as i16 as i32;
                let sy = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                let mut pt = POINT { x: sx, y: sy };
                if ScreenToClient(hwnd, &mut pt).as_bool() {
                    let st = (*ptr).borrow();
                    let px = pt.x as f32;
                    let py = pt.y as f32;
                    let hit = st.hud.hit_test(&st.layout, px, py) != HudHit::None
                        || st.is_character_opaque(px, py);
                    return LRESULT(if hit {
                        HTCLIENT as isize
                    } else {
                        HTTRANSPARENT as isize
                    });
                }
                return LRESULT(HTTRANSPARENT as isize);
            }
            WM_RBUTTONUP => {
                let cx = (lparam.0 & 0xFFFF) as i16 as f32;
                let cy = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
                let mut st = (*ptr).borrow_mut();
                if st.is_character_opaque(cx, cy) || st.hud.hit_test(&st.layout, cx, cy) == HudHit::Brooch {
                    st.hud.edit_mode = false;
                    st.hud.pinned_brooch_px = Some((cx, cy));
                    st.hud.brooch_open = true;
                    st.refresh_layout();
                } else if st.hud.brooch_open {
                    st.hud.brooch_open = false;
                    st.hud.reset_brooch_pin_if_closed();
                    st.refresh_layout();
                }
                return LRESULT(0);
            }
            WM_LBUTTONDOWN => {
                let cx = (lparam.0 & 0xFFFF) as i16 as f32;
                let cy = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
                let mut st = (*ptr).borrow_mut();
                let hit = st.hud.hit_test(&st.layout, cx, cy);

                if hit == HudHit::Brooch && st.hud.edit_mode {
                    SetCapture(hwnd);
                    st.drag = Some(DragMode::Brooch {
                        start_client: (cx, cy),
                        start_offset_dip: st.hud.brooch_offset_dip,
                        moved: false,
                    });
                    return LRESULT(0);
                }

                if hit != HudHit::None {
                    handle_hud_click(hwnd, &mut st, hit);
                    return LRESULT(0);
                }

                // Clicking outside folio while open closes folio first
                if st.hud.brooch_open {
                    st.hud.brooch_open = false;
                    st.hud.reset_brooch_pin_if_closed();
                    st.refresh_layout();
                }

                let mut cursor = POINT::default();
                let mut win_rect = RECT::default();
                if GetCursorPos(&mut cursor).is_ok() && GetWindowRect(hwnd, &mut win_rect).is_ok() {
                    SetCapture(hwnd);
                    st.drag = Some(DragMode::Window {
                        start_cursor: cursor,
                        start_win_pos: POINT {
                            x: win_rect.left,
                            y: win_rect.top,
                        },
                        down_client: (cx, cy),
                        moved: false,
                    });
                }
                return LRESULT(0);
            }
            WM_MOUSEMOVE => {
                let cx = (lparam.0 & 0xFFFF) as i16 as f32;
                let cy = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
                let mut st = (*ptr).borrow_mut();
                let dpi_s = st.dpi_scale.max(1.0);
                let mut moved_brooch_offset: Option<(f32, f32)> = None;
                if let Some(ref mut drag) = st.drag {
                    match drag {
                        DragMode::Window {
                            start_cursor,
                            start_win_pos,
                            moved,
                            ..
                        } => {
                            let mut cursor = POINT::default();
                            if GetCursorPos(&mut cursor).is_ok() {
                                let dx = cursor.x - start_cursor.x;
                                let dy = cursor.y - start_cursor.y;
                                if dx.abs() >= 5 || dy.abs() >= 5 {
                                    *moved = true;
                                }
                                if *moved {
                                    let _ = SetWindowPos(
                                        hwnd,
                                        None,
                                        start_win_pos.x + dx,
                                        start_win_pos.y + dy,
                                        0,
                                        0,
                                        SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                                    );
                                }
                            }
                        }
                        DragMode::Brooch {
                            start_client,
                            start_offset_dip,
                            moved,
                        } => {
                            let dx = (cx - start_client.0) / dpi_s;
                            let dy = (cy - start_client.1) / dpi_s;
                            if dx.abs() >= 2.0 || dy.abs() >= 2.0 {
                                *moved = true;
                            }
                            if *moved {
                                moved_brooch_offset = Some((
                                    (start_offset_dip.0 + dx).clamp(-260.0, 320.0),
                                    (start_offset_dip.1 + dy).clamp(-160.0, 340.0),
                                ));
                            }
                        }
                    }
                }
                if let Some(next_off) = moved_brooch_offset {
                    st.hud.brooch_offset_dip = next_off;
                    st.refresh_layout();
                }
                return LRESULT(0);
            }
            WM_LBUTTONUP => {
                let _ = ReleaseCapture();
                let mut st = (*ptr).borrow_mut();
                if let Some(drag) = st.drag.take() {
                    if let DragMode::Window {
                        down_client, moved, ..
                    } = drag
                    {
                        if !moved {
                            if let Some(part) = st.character_part_at(down_client.0, down_client.1) {
                                st.pending_actions.push(StageAction::PartClick(part));
                            }
                        }
                    }
                }
                return LRESULT(0);
            }
            WM_MOUSEWHEEL => {
                let delta = ((wparam.0 >> 16) & 0xFFFF) as i16 as i32;
                let mut st = (*ptr).borrow_mut();
                if st.hud.hovered_hit == HudHit::BubbleBody {
                    let next = (st.hud.bubble_scroll_px - (delta as f32) * 0.25).clamp(0.0, 240.0);
                    st.hud.bubble_scroll_px = next;
                } else {
                    st.pending_zoom_delta += delta;
                }
                return LRESULT(0);
            }
            WM_SIZE => {
                let rw = (lparam.0 & 0xFFFF) as u32;
                let rh = ((lparam.0 >> 16) & 0xFFFF) as u32;
                (*ptr).borrow_mut().pending_resize = Some((rw, rh));
                return LRESULT(0);
            }
            WM_IME_STARTCOMPOSITION => {
                let st = (*ptr).borrow();
                if st.hud.chat_open {
                    let himc = ImmGetContext(hwnd);
                    if !himc.is_invalid() {
                        let cf = COMPOSITIONFORM {
                            dwStyle: CFS_POINT,
                            ptCurrentPos: POINT {
                                x: (st.layout.chat_input_rect.x + 8.0) as i32,
                                y: (st.layout.chat_input_rect.bottom() + 4.0) as i32,
                            },
                            rcArea: RECT::default(),
                        };
                        let _ = ImmSetCompositionWindow(himc, &cf);
                        let _ = ImmReleaseContext(hwnd, himc);
                    }
                }
            }
            WM_IME_COMPOSITION => {
                let mut st = (*ptr).borrow_mut();
                if st.hud.chat_open && (lparam.0 as u32 & GCS_COMPSTR.0) != 0 {
                    let himc = ImmGetContext(hwnd);
                    if !himc.is_invalid() {
                        let bytes = ImmGetCompositionStringW(himc, GCS_COMPSTR, None, 0);
                        if bytes > 0 {
                            let mut buf = vec![0u16; (bytes as usize) / 2];
                            let _ = ImmGetCompositionStringW(
                                himc,
                                GCS_COMPSTR,
                                Some(buf.as_mut_ptr() as *mut _),
                                bytes as u32,
                            );
                            st.hud.ime_composition = String::from_utf16_lossy(&buf);
                        } else {
                            st.hud.ime_composition.clear();
                        }
                        let _ = ImmReleaseContext(hwnd, himc);
                    }
                }
            }
            WM_IME_ENDCOMPOSITION => {
                (*ptr).borrow_mut().hud.ime_composition.clear();
            }
            WM_CHAR => {
                let mut st = (*ptr).borrow_mut();
                if st.hud.chat_open {
                    let code = wparam.0 as u32;
                    if let Some(ch) = char::from_u32(code) {
                        if !ch.is_control() {
                            st.hud.push_char(ch);
                        }
                    }
                    return LRESULT(0);
                }
            }
            WM_KEYDOWN => {
                let vk = wparam.0 as u16;
                let mut st = (*ptr).borrow_mut();
                if vk == VK_ESCAPE.0 {
                    if st.hud.edit_mode {
                        st.hud.edit_mode = false;
                        st.refresh_layout();
                    } else if st.hud.chat_open {
                        st.hud.chat_open = false;
                        st.hud.ime_composition.clear();
                        st.refresh_layout();
                    } else if st.hud.brooch_open {
                        st.hud.brooch_open = false;
                        st.hud.reset_brooch_pin_if_closed();
                        st.refresh_layout();
                    } else {
                        st.should_quit = true;
                        PostQuitMessage(0);
                    }
                    return LRESULT(0);
                } else if vk == VK_RETURN.0 {
                    if st.hud.chat_open {
                        if let Some(submitted) = st.hud.take_submitted_text() {
                            st.pending_actions.push(StageAction::SubmitChat(submitted));
                        }
                    } else {
                        st.hud.chat_open = true;
                        st.hud.brooch_open = false;
                        st.hud.reset_brooch_pin_if_closed();
                        st.refresh_layout();
                    }
                    return LRESULT(0);
                } else if vk == VK_BACK.0 && st.hud.chat_open {
                    st.hud.backspace();
                    return LRESULT(0);
                } else if !st.hud.chat_open {
                    if vk == VK_TAB.0 {
                        st.pending_actions.push(StageAction::CycleOutfit);
                        return LRESULT(0);
                    } else if vk == VK_SPACE.0 {
                        st.pending_actions.push(StageAction::DemoSpeech);
                        return LRESULT(0);
                    } else {
                        let mood = match vk {
                            0x31 => Some("Normal"),
                            0x32 => Some("Happy"),
                            0x33 => Some("Smug"),
                            0x34 => Some("Teasing"),
                            0x35 => Some("Embarrassed"),
                            0x36 => Some("Deadpan"),
                            0x37 => Some("Curious"),
                            0x38 => Some("Angry"),
                            0x39 => Some("Sad"),
                            _ => None,
                        };
                        if let Some(m) = mood {
                            st.pending_actions.push(StageAction::SetMood(m));
                            return LRESULT(0);
                        }
                    }
                }
            }
            WM_CLOSE => {
                (*ptr).borrow_mut().should_quit = true;
                PostQuitMessage(0);
                return LRESULT(0);
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                return LRESULT(0);
            }
            _ => {}
        }
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}
