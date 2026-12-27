//! Native Win32 floating completion notification bubble for `《妮可冒险谭》`.
//!
//! Renders an ultra-lightweight, Per-Monitor DPI-aware, click-to-focus notification card in
//! the bottom-right work area of whichever monitor currently holds the user's cursor whenever
//! Theater finishes generating while the user is working in another app or monitor.
//!
//! Zero extra WebView2 processes (~0 MB Chromium overhead), never steals keyboard focus when
//! appearing (`WS_EX_NOACTIVATE`), and transfers foreground focus directly back to `main` on click.

use serde::{Deserialize, Serialize};
use tauri::Manager;

#[derive(Debug, Clone, Deserialize)]
pub struct TheaterTurnReadyPayload {
    #[serde(default)]
    pub card_name: String,
    #[serde(default)]
    pub preview_text: String,
    #[serde(default)]
    pub action_kind: Option<String>,
    #[serde(default)]
    pub force_show: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct TheaterTurnReadyReply {
    pub shown: bool,
    pub reason: String,
}

/// Pure gating helper: suppress notification when `main` is already foreground, visible,
/// and not minimized (unless `force_show` is set for explicit preview testing).
pub(crate) fn should_show_completion_bubble(
    main_is_foreground: bool,
    main_is_visible: bool,
    main_is_minimized: bool,
    force_show: bool,
) -> bool {
    if force_show {
        return true;
    }
    !main_is_foreground || !main_is_visible || main_is_minimized
}

/// Strip HTML/XML/thinking/status markup and collapse whitespace into a clean, UTF-8-safe
/// single-paragraph preview snippet for the floating notification bubble.
pub(crate) fn sanitize_preview_snippet(raw: &str, max_chars: usize) -> String {
    let mut cleaned = String::with_capacity(raw.len().min(256));
    let mut in_tag = false;
    let mut last_was_space = true;
    for ch in raw.chars() {
        match ch {
            '<' => {
                in_tag = true;
            }
            '>' => {
                in_tag = false;
                if !last_was_space {
                    cleaned.push(' ');
                    last_was_space = true;
                }
            }
            c if !in_tag => {
                if c.is_whitespace() {
                    if !last_was_space {
                        cleaned.push(' ');
                        last_was_space = true;
                    }
                } else {
                    cleaned.push(c);
                    last_was_space = false;
                }
            }
            _ => {}
        }
    }
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        return "新的一幕已经写好，点击卡片立即切回剧场继续阅读。".to_string();
    }
    let cap = max_chars.max(12);
    let count = trimmed.chars().count();
    if count <= cap {
        trimmed.to_string()
    } else {
        let head: String = trimmed.chars().take(cap.saturating_sub(1)).collect();
        format!("{}…", head.trim_end())
    }
}

/// Compute physical `(x, y, width, height)` for placing the completion bubble cleanly in the
/// bottom-right corner of a monitor's physical work area at that monitor's native DPI.
pub(crate) fn compute_bubble_work_area_rect(
    work_left: i32,
    work_top: i32,
    work_right: i32,
    work_bottom: i32,
    dpi: u32,
) -> (i32, i32, i32, i32) {
    let scale = (dpi.max(96) as f32) / 96.0;
    let work_w = (work_right - work_left).max(200);
    let work_h = (work_bottom - work_top).max(120);
    let width = ((356.0 * scale).round() as i32).min(work_w.saturating_sub(24).max(200));
    let height = ((108.0 * scale).round() as i32).min(work_h.saturating_sub(24).max(84));
    let margin_x = (20.0 * scale).round() as i32;
    let margin_y = (20.0 * scale).round() as i32;
    let x = (work_right - width - margin_x).max(work_left + 8);
    let y = (work_bottom - height - margin_y).max(work_top + 8);
    (x, y, width, height)
}

#[cfg(target_os = "windows")]
mod win_impl {
    use super::*;
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicIsize, Ordering};
    use std::sync::Mutex;

    const WS_POPUP: u32 = 0x8000_0000;
    const WS_VISIBLE: u32 = 0x1000_0000;
    const WS_EX_TOPMOST: u32 = 0x0000_0008;
    const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
    const WS_EX_LAYERED: u32 = 0x0008_0000;
    const WS_EX_NOACTIVATE: u32 = 0x0800_0000;

    const SW_SHOW: i32 = 5;
    const SW_RESTORE: i32 = 9;
    const SW_SHOWNOACTIVATE: i32 = 4;

    const WM_DESTROY: u32 = 0x0002;
    const WM_PAINT: u32 = 0x000F;
    const WM_CLOSE: u32 = 0x0010;
    const WM_ERASEBKGND: u32 = 0x0014;
    const WM_SETCURSOR: u32 = 0x0020;
    const WM_MOUSEACTIVATE: u32 = 0x0021;
    const WM_NCDESTROY: u32 = 0x0082;
    const WM_TIMER: u32 = 0x0113;
    const WM_MOUSEMOVE: u32 = 0x0200;
    const WM_LBUTTONDOWN: u32 = 0x0201;
    const WM_LBUTTONUP: u32 = 0x0202;
    const WM_RBUTTONUP: u32 = 0x0205;
    const WM_MOUSELEAVE: u32 = 0x02A3;
    const MA_NOACTIVATE: isize = 3;

    const GWLP_USERDATA: i32 = -21;
    const LWA_ALPHA: u32 = 0x0000_0002;
    const MONITOR_DEFAULTTONEAREST: u32 = 2;
    const MDT_EFFECTIVE_DPI: u32 = 0;
    const FLASHW_TRAY: u32 = 0x0000_0002;
    const FLASHW_TIMERNOFG: u32 = 0x0000_000C;

    const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
    const DWMWA_BORDER_COLOR: u32 = 34;
    const DWMWCP_ROUND: u32 = 2;

    const TRANSPARENT: i32 = 1;
    const CLEARTYPE_QUALITY: u32 = 5;
    const DT_LEFT: u32 = 0x0000_0000;
    const DT_TOP: u32 = 0x0000_0000;
    const DT_CENTER: u32 = 0x0000_0001;
    const DT_VCENTER: u32 = 0x0000_0004;
    const DT_WORDBREAK: u32 = 0x0000_0010;
    const DT_SINGLELINE: u32 = 0x0000_0020;
    const DT_NOPREFIX: u32 = 0x0000_0800;
    const DT_END_ELLIPSIS: u32 = 0x0000_8000;

    const IDC_HAND: *const u16 = 32649 as *const u16;
    const TME_LEAVE: u32 = 0x0000_0002;

    const TIMER_TICK_ID: usize = 1;
    const TICK_INTERVAL_MS: u32 = 100;
    const AUTO_DISMISS_MS: u64 = 14_000;

    const fn rgb(r: u8, g: u8, b: u8) -> u32 {
        ((b as u32) << 16) | ((g as u32) << 8) | (r as u32)
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct POINT {
        x: i32,
        y: i32,
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct RECT {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[repr(C)]
    struct MONITORINFO {
        cb_size: u32,
        rc_monitor: RECT,
        rc_work: RECT,
        dw_flags: u32,
    }

    #[repr(C)]
    struct FLASHWINFO {
        cb_size: u32,
        hwnd: isize,
        dw_flags: u32,
        u_count: u32,
        dw_timeout: u32,
    }

    #[repr(C)]
    struct TRACKMOUSEEVENT {
        cb_size: u32,
        dw_flags: u32,
        hwnd_track: isize,
        dw_hover_time: u32,
    }

    #[repr(C)]
    struct PAINTSTRUCT {
        hdc: isize,
        f_erase: i32,
        rc_paint: RECT,
        f_restore: i32,
        f_inc_update: i32,
        rgb_reserved: [u8; 32],
    }

    #[repr(C)]
    struct MSG {
        hwnd: isize,
        message: u32,
        w_param: usize,
        l_param: isize,
        time: u32,
        pt: POINT,
    }

    #[repr(C)]
    struct WNDCLASSEXW {
        cb_size: u32,
        style: u32,
        lpfn_wnd_proc: Option<unsafe extern "system" fn(isize, u32, usize, isize) -> isize>,
        cb_cls_extra: i32,
        cb_wnd_extra: i32,
        h_instance: isize,
        h_icon: isize,
        h_cursor: isize,
        h_br_background: isize,
        lpsz_menu_name: *const u16,
        lpsz_class_name: *const u16,
        h_icon_sm: isize,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleHandleW(lp_module_name: *const u16) -> isize;
    }

    #[link(name = "user32")]
    extern "system" {
        fn RegisterClassExW(lpwcx: *const WNDCLASSEXW) -> u16;
        fn CreateWindowExW(
            dw_ex_style: u32,
            lp_class_name: *const u16,
            lp_window_name: *const u16,
            dw_style: u32,
            x: i32,
            y: i32,
            n_width: i32,
            n_height: i32,
            hwnd_parent: isize,
            h_menu: isize,
            h_instance: isize,
            lp_param: *mut c_void,
        ) -> isize;
        fn DestroyWindow(hwnd: isize) -> i32;
        fn ShowWindow(hwnd: isize, n_cmd_show: i32) -> i32;
        fn IsWindow(hwnd: isize) -> i32;
        fn IsWindowVisible(hwnd: isize) -> i32;
        fn IsIconic(hwnd: isize) -> i32;
        fn GetForegroundWindow() -> isize;
        fn SetForegroundWindow(hwnd: isize) -> i32;
        fn BringWindowToTop(hwnd: isize) -> i32;
        fn GetCursorPos(lp_point: *mut POINT) -> i32;
        fn MonitorFromPoint(pt: POINT, dw_flags: u32) -> isize;
        fn GetMonitorInfoW(h_monitor: isize, lpmi: *mut MONITORINFO) -> i32;
        fn FlashWindowEx(pfwi: *const FLASHWINFO) -> i32;
        fn SetLayeredWindowAttributes(hwnd: isize, cr_key: u32, b_alpha: u8, dw_flags: u32) -> i32;
        fn SetWindowRgn(hwnd: isize, h_rgn: isize, b_redraw: i32) -> i32;
        fn InvalidateRect(hwnd: isize, lp_rect: *const RECT, b_erase: i32) -> i32;
        fn BeginPaint(hwnd: isize, lp_paint: *mut PAINTSTRUCT) -> isize;
        fn EndPaint(hwnd: isize, lp_paint: *const PAINTSTRUCT) -> i32;
        fn FillRect(hdc: isize, lprc: *const RECT, hbr: isize) -> i32;
        fn DrawTextW(
            hdc: isize,
            lpch_text: *const u16,
            cch_text: i32,
            lprc: *mut RECT,
            format: u32,
        ) -> i32;
        fn SetTimer(hwnd: isize, n_id_event: usize, u_elapse: u32, lp_timer_func: isize) -> usize;
        fn KillTimer(hwnd: isize, u_id_event: usize) -> i32;
        fn PostMessageW(hwnd: isize, msg: u32, w_param: usize, l_param: isize) -> i32;
        fn PostQuitMessage(n_exit_code: i32);
        fn GetMessageW(lp_msg: *mut MSG, hwnd: isize, w_msg_filter_min: u32, w_msg_filter_max: u32) -> i32;
        fn TranslateMessage(lp_msg: *const MSG) -> i32;
        fn DispatchMessageW(lp_msg: *const MSG) -> isize;
        fn DefWindowProcW(hwnd: isize, msg: u32, w_param: usize, l_param: isize) -> isize;
        fn LoadCursorW(h_instance: isize, lp_cursor_name: *const u16) -> isize;
        fn SetCursor(h_cursor: isize) -> isize;
        fn TrackMouseEvent(lp_event_track: *mut TRACKMOUSEEVENT) -> i32;
        #[cfg(target_pointer_width = "64")]
        fn SetWindowLongPtrW(hwnd: isize, n_index: i32, dw_new_long: isize) -> isize;
        #[cfg(target_pointer_width = "64")]
        fn GetWindowLongPtrW(hwnd: isize, n_index: i32) -> isize;
        #[cfg(target_pointer_width = "32")]
        fn SetWindowLongW(hwnd: isize, n_index: i32, dw_new_long: i32) -> i32;
        #[cfg(target_pointer_width = "32")]
        fn GetWindowLongW(hwnd: isize, n_index: i32) -> i32;
    }

    #[link(name = "gdi32")]
    extern "system" {
        fn CreateSolidBrush(color: u32) -> isize;
        fn CreateRoundRectRgn(x1: i32, y1: i32, x2: i32, y2: i32, w: i32, h: i32) -> isize;
        fn CreateFontW(
            c_height: i32,
            c_width: i32,
            c_escapement: i32,
            c_orientation: i32,
            c_weight: i32,
            b_italic: u32,
            b_underline: u32,
            b_strike_out: u32,
            i_char_set: u32,
            i_out_precision: u32,
            i_clip_precision: u32,
            i_quality: u32,
            i_pitch_and_family: u32,
            psz_face_name: *const u16,
        ) -> isize;
        fn SelectObject(hdc: isize, h: isize) -> isize;
        fn DeleteObject(ho: isize) -> i32;
        fn SetBkMode(hdc: isize, mode: i32) -> i32;
        fn SetTextColor(hdc: isize, color: u32) -> u32;
        fn CreateCompatibleDC(hdc: isize) -> isize;
        fn CreateCompatibleBitmap(hdc: isize, cx: i32, cy: i32) -> isize;
        fn BitBlt(
            hdc: isize,
            x: i32,
            y: i32,
            cx: i32,
            cy: i32,
            hdc_src: isize,
            x1: i32,
            y1: i32,
            rop: u32,
        ) -> i32;
        fn DeleteDC(hdc: isize) -> i32;
    }

    #[link(name = "shcore")]
    extern "system" {
        fn GetDpiForMonitor(
            hmonitor: isize,
            dpi_type: u32,
            dpi_x: *mut u32,
            dpi_y: *mut u32,
        ) -> i32;
    }

    #[link(name = "dwmapi")]
    extern "system" {
        fn DwmSetWindowAttribute(
            hwnd: isize,
            dw_attribute: u32,
            pv_attribute: *const c_void,
            cb_attribute: u32,
        ) -> i32;
    }

    const SRCCOPY: u32 = 0x00CC_0020;

    fn wide_z(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    unsafe fn set_user_data(hwnd: isize, ptr: isize) {
        #[cfg(target_pointer_width = "64")]
        {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, ptr);
        }
        #[cfg(target_pointer_width = "32")]
        {
            SetWindowLongW(hwnd, GWLP_USERDATA, ptr as i32);
        }
    }

    unsafe fn get_user_data(hwnd: isize) -> isize {
        #[cfg(target_pointer_width = "64")]
        {
            GetWindowLongPtrW(hwnd, GWLP_USERDATA)
        }
        #[cfg(target_pointer_width = "32")]
        {
            GetWindowLongW(hwnd, GWLP_USERDATA) as isize
        }
    }

    struct BubbleState {
        app_handle: tauri::AppHandle,
        main_hwnd: isize,
        title_wide: Vec<u16>,
        preview_wide: Vec<u16>,
        hint_wide: Vec<u16>,
        close_wide: Vec<u16>,
        width: i32,
        height: i32,
        scale: f32,
        close_rect: RECT,
        hovered: bool,
        close_hovered: bool,
        tracking_mouse: bool,
        pressed_down: bool,
        elapsed_ms: u64,
        dismiss_when_main_focused: bool,
    }

    static ACTIVE_BUBBLE_HWND: AtomicIsize = AtomicIsize::new(0);
    static BUBBLE_SPAWN_LOCK: Mutex<()> = Mutex::new(());

    pub fn dismiss_active_bubble() {
        let hwnd = ACTIVE_BUBBLE_HWND.swap(0, Ordering::SeqCst);
        if hwnd != 0 {
            unsafe {
                if IsWindow(hwnd) != 0 {
                    PostMessageW(hwnd, WM_CLOSE, 0, 0);
                }
            }
        }
    }

    fn focus_main_window(app_handle: &tauri::AppHandle, main_hwnd: isize) {
        unsafe {
            if main_hwnd != 0 && IsWindow(main_hwnd) != 0 {
                if IsIconic(main_hwnd) != 0 {
                    ShowWindow(main_hwnd, SW_RESTORE);
                } else {
                    ShowWindow(main_hwnd, SW_SHOW);
                }
                BringWindowToTop(main_hwnd);
                SetForegroundWindow(main_hwnd);
            }
        }
        let app_clone = app_handle.clone();
        let _ = app_handle.run_on_main_thread(move || {
            if let Some(main) = app_clone.get_webview_window("main") {
                let _ = main.show();
                if main.is_minimized().unwrap_or(false) {
                    let _ = main.unminimize();
                }
                let _ = main.set_focus();
            }
        });
    }

    unsafe fn paint_bubble(hwnd: isize, state: &BubbleState) {
        let mut ps = std::mem::zeroed::<PAINTSTRUCT>();
        let hdc = BeginPaint(hwnd, &mut ps);
        if hdc == 0 {
            return;
        }
        let w = state.width;
        let h = state.height;
        let s = state.scale;

        let mem_dc = CreateCompatibleDC(hdc);
        let mem_bmp = CreateCompatibleBitmap(hdc, w, h);
        let old_bmp = SelectObject(mem_dc, mem_bmp);

        // Background surface
        let bg_color = if state.hovered {
            rgb(39, 32, 28)
        } else {
            rgb(30, 25, 22)
        };
        let bg_brush = CreateSolidBrush(bg_color);
        let full_rc = RECT {
            left: 0,
            top: 0,
            right: w,
            bottom: h,
        };
        FillRect(mem_dc, &full_rc, bg_brush);
        DeleteObject(bg_brush);

        // Left warm gold accent bar
        let accent_w = (4.0 * s).round().max(3.0) as i32;
        let accent_color = if state.hovered {
            rgb(228, 189, 120)
        } else {
            rgb(200, 155, 84)
        };
        let accent_brush = CreateSolidBrush(accent_color);
        let accent_rc = RECT {
            left: 0,
            top: 0,
            right: accent_w,
            bottom: h,
        };
        FillRect(mem_dc, &accent_rc, accent_brush);
        DeleteObject(accent_brush);

        // Subtle 1px inner border on top/right/bottom for dark/light wallpaper contrast
        let border_brush = CreateSolidBrush(if state.hovered {
            rgb(138, 108, 65)
        } else {
            rgb(92, 74, 52)
        });
        let top_b = RECT { left: accent_w, top: 0, right: w, bottom: 1 };
        let right_b = RECT { left: w - 1, top: 0, right: w, bottom: h };
        let bot_b = RECT { left: accent_w, top: h - 1, right: w, bottom: h };
        FillRect(mem_dc, &top_b, border_brush);
        FillRect(mem_dc, &right_b, border_brush);
        FillRect(mem_dc, &bot_b, border_brush);
        DeleteObject(border_brush);

        // Bottom auto-dismiss progress hairline
        let remain_ratio = 1.0_f32 - ((state.elapsed_ms as f32) / (AUTO_DISMISS_MS as f32)).clamp(0.0, 1.0);
        let bar_h = (2.0 * s).round().max(2.0) as i32;
        let bar_w = (((w - accent_w) as f32) * remain_ratio).round() as i32;
        if bar_w > 0 {
            let bar_brush = CreateSolidBrush(rgb(184, 142, 78));
            let bar_rc = RECT {
                left: accent_w,
                top: h - bar_h,
                right: accent_w + bar_w,
                bottom: h,
            };
            FillRect(mem_dc, &bar_rc, bar_brush);
            DeleteObject(bar_brush);
        }

        // Hover pill behind close button `×`
        if state.close_hovered {
            let close_bg = CreateSolidBrush(rgb(68, 55, 47));
            FillRect(mem_dc, &state.close_rect, close_bg);
            DeleteObject(close_bg);
        }

        SetBkMode(mem_dc, TRANSPARENT);
        let font_face = wide_z("Microsoft YaHei UI");

        // Title font (12.5px logical bold)
        let title_font = CreateFontW(
            -((13.0 * s).round() as i32),
            0,
            0,
            0,
            600,
            0,
            0,
            0,
            1,
            0,
            0,
            CLEARTYPE_QUALITY,
            0,
            font_face.as_ptr(),
        );
        let old_font = SelectObject(mem_dc, title_font);
        SetTextColor(mem_dc, rgb(235, 203, 145));
        let pad_x = accent_w + (12.0 * s).round() as i32;
        let pad_top = (10.0 * s).round() as i32;
        let title_h = (22.0 * s).round() as i32;
        let mut title_rc = RECT {
            left: pad_x,
            top: pad_top,
            right: state.close_rect.left - (6.0 * s).round() as i32,
            bottom: pad_top + title_h,
        };
        DrawTextW(
            mem_dc,
            state.title_wide.as_ptr(),
            -1,
            &mut title_rc,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS,
        );

        // Close icon `×`
        SetTextColor(
            mem_dc,
            if state.close_hovered {
                rgb(248, 240, 228)
            } else {
                rgb(168, 152, 132)
            },
        );
        let mut close_rc = state.close_rect;
        DrawTextW(
            mem_dc,
            state.close_wide.as_ptr(),
            -1,
            &mut close_rc,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        DeleteObject(SelectObject(mem_dc, old_font));

        // Preview body font (12px logical regular, 2 lines)
        let body_font = CreateFontW(
            -((12.5 * s).round() as i32),
            0,
            0,
            0,
            400,
            0,
            0,
            0,
            1,
            0,
            0,
            CLEARTYPE_QUALITY,
            0,
            font_face.as_ptr(),
        );
        let old_body = SelectObject(mem_dc, body_font);
        SetTextColor(mem_dc, rgb(240, 233, 222));
        let body_top = pad_top + title_h + (4.0 * s).round() as i32;
        let hint_h = (18.0 * s).round() as i32;
        let body_bottom = h - hint_h - (8.0 * s).round() as i32;
        let mut body_rc = RECT {
            left: pad_x,
            top: body_top,
            right: w - (14.0 * s).round() as i32,
            bottom: body_bottom,
        };
        DrawTextW(
            mem_dc,
            state.preview_wide.as_ptr(),
            -1,
            &mut body_rc,
            DT_LEFT | DT_TOP | DT_WORDBREAK | DT_NOPREFIX | DT_END_ELLIPSIS,
        );
        DeleteObject(SelectObject(mem_dc, old_body));

        // Bottom hint line
        let hint_font = CreateFontW(
            -((11.0 * s).round() as i32),
            0,
            0,
            0,
            400,
            0,
            0,
            0,
            1,
            0,
            0,
            CLEARTYPE_QUALITY,
            0,
            font_face.as_ptr(),
        );
        let old_hint = SelectObject(mem_dc, hint_font);
        SetTextColor(
            mem_dc,
            if state.hovered {
                rgb(228, 195, 136)
            } else {
                rgb(162, 146, 124)
            },
        );
        let mut hint_rc = RECT {
            left: pad_x,
            top: body_bottom + (2.0 * s).round() as i32,
            right: w - (14.0 * s).round() as i32,
            bottom: h - bar_h - (4.0 * s).round() as i32,
        };
        DrawTextW(
            mem_dc,
            state.hint_wide.as_ptr(),
            -1,
            &mut hint_rc,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS,
        );
        DeleteObject(SelectObject(mem_dc, old_hint));

        BitBlt(hdc, 0, 0, w, h, mem_dc, 0, 0, SRCCOPY);
        SelectObject(mem_dc, old_bmp);
        DeleteObject(mem_bmp);
        DeleteDC(mem_dc);
        EndPaint(hwnd, &ps);
    }

    fn point_in_rect(x: i32, y: i32, r: RECT) -> bool {
        x >= r.left && x < r.right && y >= r.top && y < r.bottom
    }

    fn unpack_lparam_xy(l_param: isize) -> (i32, i32) {
        let x = (l_param & 0xFFFF) as i16 as i32;
        let y = ((l_param >> 16) & 0xFFFF) as i16 as i32;
        (x, y)
    }

    unsafe extern "system" fn bubble_wnd_proc(
        hwnd: isize,
        msg: u32,
        w_param: usize,
        l_param: isize,
    ) -> isize {
        let ptr = get_user_data(hwnd) as *mut BubbleState;
        match msg {
            WM_ERASEBKGND => 1,
            WM_MOUSEACTIVATE => MA_NOACTIVATE,
            WM_SETCURSOR => {
                let hand = LoadCursorW(0, IDC_HAND);
                if hand != 0 {
                    SetCursor(hand);
                    return 1;
                }
                DefWindowProcW(hwnd, msg, w_param, l_param)
            }
            WM_PAINT => {
                if !ptr.is_null() {
                    paint_bubble(hwnd, &*ptr);
                    return 0;
                }
                DefWindowProcW(hwnd, msg, w_param, l_param)
            }
            WM_MOUSEMOVE => {
                if !ptr.is_null() {
                    let st = &mut *ptr;
                    let (x, y) = unpack_lparam_xy(l_param);
                    let next_close = point_in_rect(x, y, st.close_rect);
                    let changed = !st.hovered || st.close_hovered != next_close;
                    st.hovered = true;
                    st.close_hovered = next_close;
                    if !st.tracking_mouse {
                        let mut tme = TRACKMOUSEEVENT {
                            cb_size: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                            dw_flags: TME_LEAVE,
                            hwnd_track: hwnd,
                            dw_hover_time: 0,
                        };
                        if TrackMouseEvent(&mut tme) != 0 {
                            st.tracking_mouse = true;
                        }
                    }
                    if changed {
                        InvalidateRect(hwnd, std::ptr::null(), 0);
                    }
                }
                0
            }
            WM_MOUSELEAVE => {
                if !ptr.is_null() {
                    let st = &mut *ptr;
                    st.hovered = false;
                    st.close_hovered = false;
                    st.tracking_mouse = false;
                    st.pressed_down = false;
                    InvalidateRect(hwnd, std::ptr::null(), 0);
                }
                0
            }
            WM_LBUTTONDOWN => {
                if !ptr.is_null() {
                    (*ptr).pressed_down = true;
                }
                0
            }
            WM_LBUTTONUP => {
                if !ptr.is_null() {
                    let st = &mut *ptr;
                    let was_pressed = st.pressed_down;
                    st.pressed_down = false;
                    let (x, y) = unpack_lparam_xy(l_param);
                    let hit_close = point_in_rect(x, y, st.close_rect);
                    let app_clone = st.app_handle.clone();
                    let main_hwnd = st.main_hwnd;
                    DestroyWindow(hwnd);
                    if was_pressed && !hit_close {
                        focus_main_window(&app_clone, main_hwnd);
                    }
                }
                0
            }
            WM_RBUTTONUP => {
                DestroyWindow(hwnd);
                0
            }
            WM_TIMER => {
                if w_param == TIMER_TICK_ID && !ptr.is_null() {
                    let st = &mut *ptr;
                    if st.dismiss_when_main_focused
                        && st.main_hwnd != 0
                        && GetForegroundWindow() == st.main_hwnd
                        && IsIconic(st.main_hwnd) == 0
                    {
                        DestroyWindow(hwnd);
                        return 0;
                    }
                    if !st.hovered {
                        st.elapsed_ms = st.elapsed_ms.saturating_add(TICK_INTERVAL_MS as u64);
                        if st.elapsed_ms >= AUTO_DISMISS_MS {
                            DestroyWindow(hwnd);
                            return 0;
                        }
                        InvalidateRect(hwnd, std::ptr::null(), 0);
                    }
                }
                0
            }
            WM_CLOSE => {
                DestroyWindow(hwnd);
                0
            }
            WM_DESTROY => {
                KillTimer(hwnd, TIMER_TICK_ID);
                let _ = ACTIVE_BUBBLE_HWND.compare_exchange(
                    hwnd,
                    0,
                    Ordering::SeqCst,
                    Ordering::SeqCst,
                );
                PostQuitMessage(0);
                0
            }
            WM_NCDESTROY => {
                if !ptr.is_null() {
                    set_user_data(hwnd, 0);
                    drop(Box::from_raw(ptr));
                }
                DefWindowProcW(hwnd, msg, w_param, l_param)
            }
            _ => DefWindowProcW(hwnd, msg, w_param, l_param),
        }
    }

    pub fn notify_turn_ready(
        app: &tauri::AppHandle,
        payload: TheaterTurnReadyPayload,
    ) -> TheaterTurnReadyReply {
        let Some(main) = app.get_webview_window("main") else {
            return TheaterTurnReadyReply {
                shown: false,
                reason: "main_window_missing".into(),
            };
        };
        let Ok(raw_hwnd) = main.hwnd() else {
            return TheaterTurnReadyReply {
                shown: false,
                reason: "hwnd_unavailable".into(),
            };
        };
        let main_hwnd = raw_hwnd.0 as isize;
        let (is_fg, is_vis, is_min) = unsafe {
            (
                GetForegroundWindow() == main_hwnd,
                IsWindowVisible(main_hwnd) != 0,
                IsIconic(main_hwnd) != 0,
            )
        };
        if !should_show_completion_bubble(is_fg, is_vis, is_min, payload.force_show) {
            return TheaterTurnReadyReply {
                shown: false,
                reason: "already_focused".into(),
            };
        }

        // Gentle taskbar highlight when away so user still notices even after auto-dismiss.
        if !is_fg || is_min {
            unsafe {
                let fwi = FLASHWINFO {
                    cb_size: std::mem::size_of::<FLASHWINFO>() as u32,
                    hwnd: main_hwnd,
                    dw_flags: FLASHW_TRAY | FLASHW_TIMERNOFG,
                    u_count: 3,
                    dw_timeout: 0,
                };
                FlashWindowEx(&fwi);
            }
        }

        let card_label = payload.card_name.trim();
        let action_label = match payload.action_kind.as_deref() {
            Some("continue") => "续写完成",
            Some("regenerate") => "重演完成",
            _ => "已写好",
        };
        let title_text = if card_label.is_empty() {
            format!("✦ 《妮可冒险谭》· {action_label}")
        } else {
            format!("✦ {card_label} · {action_label}")
        };
        let preview_text = sanitize_preview_snippet(&payload.preview_text, 64);

        let app_clone = app.clone();
        let dismiss_when_focused = !payload.force_show;

        std::thread::Builder::new()
            .name("elaina-completion-bubble".into())
            .spawn(move || {
                let _guard = BUBBLE_SPAWN_LOCK.lock().ok();
                dismiss_active_bubble();

                unsafe {
                    let hinstance = GetModuleHandleW(std::ptr::null());
                    let class_name = wide_z("ElainaTheaterDoneBubble");
                    let wc = WNDCLASSEXW {
                        cb_size: std::mem::size_of::<WNDCLASSEXW>() as u32,
                        style: 0,
                        lpfn_wnd_proc: Some(bubble_wnd_proc),
                        cb_cls_extra: 0,
                        cb_wnd_extra: 0,
                        h_instance: hinstance,
                        h_icon: 0,
                        h_cursor: LoadCursorW(0, IDC_HAND),
                        h_br_background: 0,
                        lpsz_menu_name: std::ptr::null(),
                        lpsz_class_name: class_name.as_ptr(),
                        h_icon_sm: 0,
                    };
                    let _ = RegisterClassExW(&wc);

                    // Target the monitor currently holding the user's cursor.
                    let mut cursor = POINT::default();
                    let _ = GetCursorPos(&mut cursor);
                    let hmon = MonitorFromPoint(cursor, MONITOR_DEFAULTTONEAREST);
                    let mut mi = MONITORINFO {
                        cb_size: std::mem::size_of::<MONITORINFO>() as u32,
                        rc_monitor: RECT::default(),
                        rc_work: RECT {
                            left: 0,
                            top: 0,
                            right: 1920,
                            bottom: 1040,
                        },
                        dw_flags: 0,
                    };
                    if hmon != 0 {
                        let _ = GetMonitorInfoW(hmon, &mut mi);
                    }
                    let mut dpi_x: u32 = 96;
                    let mut dpi_y: u32 = 96;
                    if hmon != 0 {
                        let _ = GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y);
                    }
                    let dpi = dpi_x.max(96);
                    let scale = (dpi as f32) / 96.0;
                    let (x, y, width, height) = compute_bubble_work_area_rect(
                        mi.rc_work.left,
                        mi.rc_work.top,
                        mi.rc_work.right,
                        mi.rc_work.bottom,
                        dpi,
                    );

                    let win_title = wide_z("Elaina Theater Completion Notification");
                    let hwnd = CreateWindowExW(
                        WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED,
                        class_name.as_ptr(),
                        win_title.as_ptr(),
                        WS_POPUP | WS_VISIBLE,
                        x,
                        y,
                        width,
                        height,
                        0,
                        0,
                        hinstance,
                        std::ptr::null_mut(),
                    );
                    if hwnd == 0 {
                        return;
                    }

                    // Windows 11 native DWM rounded corners + warm gold hairline border;
                    // fallback to GDI rounded region if DWM attribute is rejected (Win10).
                    let corner_pref = DWMWCP_ROUND;
                    let dwm_ok = DwmSetWindowAttribute(
                        hwnd,
                        DWMWA_WINDOW_CORNER_PREFERENCE,
                        (&corner_pref as *const u32).cast(),
                        std::mem::size_of::<u32>() as u32,
                    ) == 0;
                    if dwm_ok {
                        let border_color = rgb(168, 130, 74);
                        let _ = DwmSetWindowAttribute(
                            hwnd,
                            DWMWA_BORDER_COLOR,
                            (&border_color as *const u32).cast(),
                            std::mem::size_of::<u32>() as u32,
                        );
                    } else {
                        let rad = (12.0 * scale).round() as i32;
                        let rgn = CreateRoundRectRgn(0, 0, width + 1, height + 1, rad, rad);
                        if rgn != 0 {
                            SetWindowRgn(hwnd, rgn, 1);
                        }
                    }

                    SetLayeredWindowAttributes(hwnd, 0, 246, LWA_ALPHA);

                    let close_sz = (24.0 * scale).round() as i32;
                    let close_pad = (8.0 * scale).round() as i32;
                    let close_rect = RECT {
                        left: width - close_sz - close_pad,
                        top: close_pad,
                        right: width - close_pad,
                        bottom: close_pad + close_sz,
                    };

                    let state = Box::new(BubbleState {
                        app_handle: app_clone,
                        main_hwnd,
                        title_wide: wide_z(&title_text),
                        preview_wide: wide_z(&preview_text),
                        hint_wide: wide_z("点击卡片立即切回《妮可冒险谭》 · 右键关闭"),
                        close_wide: wide_z("×"),
                        width,
                        height,
                        scale,
                        close_rect,
                        hovered: false,
                        close_hovered: false,
                        tracking_mouse: false,
                        pressed_down: false,
                        elapsed_ms: 0,
                        dismiss_when_main_focused: dismiss_when_focused,
                    });
                    set_user_data(hwnd, Box::into_raw(state) as isize);
                    ACTIVE_BUBBLE_HWND.store(hwnd, Ordering::SeqCst);

                    ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                    InvalidateRect(hwnd, std::ptr::null(), 1);
                    SetTimer(hwnd, TIMER_TICK_ID, TICK_INTERVAL_MS, 0);

                    drop(_guard);

                    let mut msg = std::mem::zeroed::<MSG>();
                    while GetMessageW(&mut msg, 0, 0, 0) > 0 {
                        TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }
            })
            .ok();

        TheaterTurnReadyReply {
            shown: true,
            reason: "shown".into(),
        }
    }
}

pub fn shutdown_completion_bubble() {
    #[cfg(target_os = "windows")]
    win_impl::dismiss_active_bubble();
}

#[tauri::command]
pub async fn notify_theater_turn_ready(
    app: tauri::AppHandle,
    payload: TheaterTurnReadyPayload,
) -> Result<TheaterTurnReadyReply, String> {
    #[cfg(target_os = "windows")]
    {
        Ok(win_impl::notify_turn_ready(&app, payload))
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (app, payload);
        Ok(TheaterTurnReadyReply {
            shown: false,
            reason: "unsupported_platform".into(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn foreground_gating_suppresses_only_when_focused_visible_and_not_minimized() {
        assert!(!should_show_completion_bubble(true, true, false, false));
        assert!(should_show_completion_bubble(true, true, false, true));
        assert!(should_show_completion_bubble(false, true, false, false));
        assert!(should_show_completion_bubble(true, true, true, false));
        assert!(should_show_completion_bubble(true, false, false, false));
    }

    #[test]
    fn sanitize_preview_snippet_strips_html_and_truncates_utf8_cleanly() {
        let html = "  <div class=\"panel\">状态</div>\n\n她轻轻合上书页，\t望向窗外初降的暮雪。  ";
        let out = sanitize_preview_snippet(html, 16);
        assert!(!out.contains('<'));
        assert!(!out.contains('\n'));
        assert!(out.starts_with("状态 她轻轻合上"));
        assert!(out.ends_with('…'));
        assert!(out.chars().count() <= 16);

        let empty = sanitize_preview_snippet("   <br/>  ", 32);
        assert!(empty.contains("点击卡片"));
    }

    #[test]
    fn compute_bubble_work_area_rect_handles_negative_origin_and_hidpi_monitors() {
        // DISPLAY1: (-2560, 0, 0, 1600) @ 200% (192 DPI)
        let (x1, y1, w1, h1) = compute_bubble_work_area_rect(-2560, 0, 0, 1600, 192);
        assert_eq!(w1, 712);
        assert_eq!(h1, 216);
        assert!(x1 >= -2560 && x1 + w1 < 0);
        assert!(y1 >= 0 && y1 + h1 < 1600);

        // DISPLAY6: (0, 0, 2560, 1440) @ 150% (144 DPI)
        let (x6, y6, w6, h6) = compute_bubble_work_area_rect(0, 0, 2560, 1440, 144);
        assert_eq!(w6, 534);
        assert_eq!(h6, 162);
        assert!(x6 >= 0 && x6 + w6 < 2560);
        assert!(y6 >= 0 && y6 + h6 < 1440);
    }
}
