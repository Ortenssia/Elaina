//! Native Win32 floating completion notification bubble for `《妮可冒险谭》`.
//!
//! Renders a quiet, editorial bookmark-style notification slip that adapts automatically to
//! Windows Light/Dark theme (`AppsUseLightTheme`), supports Per-Monitor DPI scaling, displays
//! the active card's rounded cover thumbnail (or an editorial monogram fallback), and transfers
//! foreground focus directly back to `main` on click without spawning extra WebView2 processes.

use serde::{Deserialize, Serialize};
use std::sync::OnceLock;
use tauri::Manager;

fn default_play_sound() -> bool {
    true
}

#[derive(Debug, Clone, Deserialize)]
pub struct TheaterTurnReadyPayload {
    #[serde(default)]
    pub card_name: String,
    #[serde(default)]
    pub preview_text: String,
    #[serde(default)]
    pub action_kind: Option<String>,
    #[serde(default, alias = "card_cover_path")]
    pub cover_path: Option<String>,
    #[serde(default)]
    pub force_show: bool,
    #[serde(default)]
    pub is_error: bool,
    #[serde(default = "default_play_sound", alias = "playSound")]
    pub play_sound: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct TheaterTurnReadyReply {
    pub shown: bool,
    pub reason: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    #[cfg(target_os = "windows")]
    pub(crate) const fn to_colorref(self) -> u32 {
        ((self.2 as u32) << 16) | ((self.1 as u32) << 8) | (self.0 as u32)
    }

    #[cfg(target_os = "windows")]
    pub(crate) const fn to_argb(self, alpha: u8) -> u32 {
        ((alpha as u32) << 24)
            | ((self.0 as u32) << 16)
            | ((self.1 as u32) << 8)
            | (self.2 as u32)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BubbleTheme {
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct BubblePalette {
    pub surface: Rgb,
    pub surface_hover: Rgb,
    pub border: Rgb,
    pub border_hover: Rgb,
    pub accent: Rgb,
    pub accent_hover: Rgb,
    pub title: Rgb,
    pub snippet: Rgb,
    pub meta: Rgb,
    pub close_hover_fg: Rgb,
    pub close_hover_bg: Rgb,
    pub progress: Rgb,
    pub monogram_bg: Rgb,
    pub monogram_border: Rgb,
    pub monogram_fg: Rgb,
    pub cover_ring: Rgb,
    pub cover_ring_alpha: u8,
}

/// Resolve Light/Dark bubble theme from Windows `AppsUseLightTheme` registry DWORD.
/// `Some(0)` selects Dark mode; `Some(1)` (or unreadable `None`) defaults to Light vellum.
pub(crate) fn theme_from_apps_use_light_theme(reg_value: Option<u32>) -> BubbleTheme {
    match reg_value {
        Some(0) => BubbleTheme::Dark,
        _ => BubbleTheme::Light,
    }
}

pub(crate) fn palette_for_theme(theme: BubbleTheme) -> BubblePalette {
    match theme {
        BubbleTheme::Light => BubblePalette {
            surface: Rgb(0xFA, 0xF8, 0xF4),
            surface_hover: Rgb(0xFF, 0xFF, 0xFF),
            border: Rgb(0xDD, 0xD6, 0xCA),
            border_hover: Rgb(0xC4, 0xB9, 0xA7),
            accent: Rgb(0x5B, 0x6B, 0x8C),
            accent_hover: Rgb(0x4A, 0x5A, 0x7C),
            title: Rgb(0x23, 0x1F, 0x1C),
            snippet: Rgb(0x5E, 0x57, 0x4F),
            meta: Rgb(0x9A, 0x91, 0x86),
            close_hover_fg: Rgb(0x3A, 0x34, 0x2E),
            close_hover_bg: Rgb(0xEE, 0xE9, 0xE0),
            progress: Rgb(0xC8, 0xC0, 0xB2),
            monogram_bg: Rgb(0xEC, 0xEF, 0xF5),
            monogram_border: Rgb(0xD8, 0xDD, 0xE7),
            monogram_fg: Rgb(0x4A, 0x58, 0x76),
            cover_ring: Rgb(0x23, 0x1F, 0x1C),
            cover_ring_alpha: 24,
        },
        BubbleTheme::Dark => BubblePalette {
            surface: Rgb(0x22, 0x21, 0x20),
            surface_hover: Rgb(0x29, 0x28, 0x26),
            border: Rgb(0x3A, 0x38, 0x35),
            border_hover: Rgb(0x50, 0x4C, 0x46),
            accent: Rgb(0x7B, 0x8D, 0xB3),
            accent_hover: Rgb(0x8D, 0x9E, 0xC2),
            title: Rgb(0xF0, 0xEC, 0xE6),
            snippet: Rgb(0xAD, 0xA6, 0x9D),
            meta: Rgb(0x7C, 0x76, 0x6E),
            close_hover_fg: Rgb(0xE8, 0xE2, 0xDA),
            close_hover_bg: Rgb(0x38, 0x36, 0x32),
            progress: Rgb(0x4D, 0x4A, 0x45),
            monogram_bg: Rgb(0x2D, 0x31, 0x3B),
            monogram_border: Rgb(0x40, 0x45, 0x52),
            monogram_fg: Rgb(0xC2, 0xCE, 0xE5),
            cover_ring: Rgb(0xFF, 0xFF, 0xFF),
            cover_ring_alpha: 26,
        },
    }
}

pub(crate) fn palette_for_theme_and_status(theme: BubbleTheme, is_error: bool) -> BubblePalette {
    let mut palette = palette_for_theme(theme);
    if is_error {
        match theme {
            BubbleTheme::Light => {
                palette.accent = Rgb(0xB8, 0x42, 0x46);
                palette.accent_hover = Rgb(0x9A, 0x32, 0x36);
                palette.border_hover = Rgb(0xD5, 0xA2, 0xA4);
                palette.meta = Rgb(0xA6, 0x3B, 0x40);
                palette.monogram_bg = Rgb(0xFA, 0xEC, 0xEC);
                palette.monogram_border = Rgb(0xE8, 0xC6, 0xC8);
                palette.monogram_fg = Rgb(0x9A, 0x32, 0x36);
            }
            BubbleTheme::Dark => {
                palette.accent = Rgb(0xDB, 0x6B, 0x6F);
                palette.accent_hover = Rgb(0xE8, 0x80, 0x84);
                palette.border_hover = Rgb(0x6C, 0x43, 0x45);
                palette.meta = Rgb(0xE4, 0x8A, 0x8D);
                palette.monogram_bg = Rgb(0x3B, 0x28, 0x2A);
                palette.monogram_border = Rgb(0x5A, 0x39, 0x3C);
                palette.monogram_fg = Rgb(0xF0, 0xB4, 0xB6);
            }
        }
    }
    palette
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

/// Format clean card title without sparkle icons or boilerplate suffixes.
pub(crate) fn format_bubble_title(card_name: &str) -> String {
    let trimmed = card_name.trim();
    if trimmed.is_empty() {
        "妮可冒险谭".to_string()
    } else {
        trimmed.to_string()
    }
}

/// Quiet right-aligned micro-label beside the close button.
pub(crate) fn format_action_meta(action_kind: Option<&str>) -> &'static str {
    match action_kind {
        Some("continue") => "续写完成",
        Some("regenerate") => "重演完成",
        _ => "刚刚",
    }
}

pub(crate) fn format_action_meta_for_status(
    action_kind: Option<&str>,
    is_error: bool,
) -> &'static str {
    if is_error {
        match action_kind {
            Some("continue") => "续写失败",
            Some("regenerate") => "重演失败",
            _ => "生成失败",
        }
    } else {
        format_action_meta(action_kind)
    }
}

/// Extract a clean single-character editorial monogram glyph for the avatar fallback tile.
/// Strips leading quotes, book brackets, and decorative symbols; never emits sparkle/emoji.
pub(crate) fn extract_monogram_glyph(card_name: &str) -> String {
    for ch in card_name.trim().chars() {
        if ch.is_alphanumeric() {
            if ch.is_ascii_alphabetic() {
                return ch.to_ascii_uppercase().to_string();
            }
            return ch.to_string();
        }
    }
    "妮".to_string()
}

/// Portrait-friendly square cover crop `(src_x, src_y, src_w, src_h)`.
/// For tall portraits, biases vertically toward the upper-center (~20% from top) to preserve faces.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(crate) fn compute_cover_crop_rect(img_w: u32, img_h: u32) -> (i32, i32, i32, i32) {
    if img_w == 0 || img_h == 0 {
        return (0, 0, 0, 0);
    }
    if img_h > img_w {
        let side = img_w;
        let offset_y = (((img_h - side) as f32) * 0.20).round() as i32;
        (0, offset_y.max(0), side as i32, side as i32)
    } else {
        let side = img_h;
        let offset_x = ((img_w - side) / 2) as i32;
        (offset_x, 0, side as i32, side as i32)
    }
}

/// Strip HTML/XML/thinking/status markup and collapse whitespace into a clean, UTF-8-safe
/// preview snippet suitable for a 2-line editorial notification body.
pub(crate) fn sanitize_preview_snippet(raw: &str, max_chars: usize) -> String {
    sanitize_preview_snippet_for_status(raw, max_chars, false)
}

pub(crate) fn sanitize_preview_snippet_for_status(
    raw: &str,
    max_chars: usize,
    is_error: bool,
) -> String {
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
        return if is_error {
            "本轮生成出错，点击切回查看并重试。".to_string()
        } else {
            "新的一幕已落笔，静候翻阅。".to_string()
        };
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

/// Compute physical `(x, y, width, height)` for placing the compact editorial bookmark bubble
/// (`332 × 86` logical px) in the bottom-right corner of a monitor's physical work area at its
/// native DPI.
pub(crate) fn compute_bubble_work_area_rect(
    work_left: i32,
    work_top: i32,
    work_right: i32,
    work_bottom: i32,
    dpi: u32,
) -> (i32, i32, i32, i32) {
    let scale = (dpi.max(96) as f32) / 96.0;
    let work_w = (work_right - work_left).max(200);
    let work_h = (work_bottom - work_top).max(100);
    let width = ((332.0 * scale).round() as i32).min(work_w.saturating_sub(24).max(200));
    let height = ((86.0 * scale).round() as i32).min(work_h.saturating_sub(24).max(72));
    let margin_x = (20.0 * scale).round() as i32;
    let margin_y = (72.0 * scale).round() as i32;
    let x = (work_right - width - margin_x).max(work_left + 8);
    let y = (work_bottom - height - margin_y).max(work_top + 8);
    (x, y, width, height)
}

const CHIME_SAMPLE_RATE: u32 = 44_100;
const CHIME_DURATION_MS: u32 = 320;

fn synthesize_two_note_chime_wav(
    note1_hz: f64,
    note1_tau_s: f64,
    note2_hz: f64,
    note2_start_s: f64,
    note2_tau_s: f64,
    harmonic_ratio: f64,
    target_peak: f64,
) -> Vec<u8> {
    let total_samples = ((CHIME_SAMPLE_RATE as u64 * CHIME_DURATION_MS as u64) / 1000) as usize;
    let attack_s = 0.008;
    let fade_out_s = 0.018;
    let total_s = (total_samples as f64) / (CHIME_SAMPLE_RATE as f64);

    let mut raw = Vec::with_capacity(total_samples);
    let mut max_abs = 0.0_f64;

    for i in 0..total_samples {
        let t = (i as f64) / (CHIME_SAMPLE_RATE as f64);

        // Note 1: smooth sine-squared attack + warm exponential decay.
        let env1 = if t < attack_s {
            let u = t / attack_s;
            u * u
        } else {
            (-(t - attack_s) / note1_tau_s).exp()
        };
        let phase1 = 2.0 * std::f64::consts::PI * note1_hz * t;
        let mut sample = env1 * (phase1.sin() + harmonic_ratio * (2.0 * phase1).sin());

        // Note 2: overlaps gently after `note2_start_s` for a soft, airy chime interval.
        if t >= note2_start_s {
            let t2 = t - note2_start_s;
            let env2 = if t2 < attack_s {
                let u = t2 / attack_s;
                u * u
            } else {
                (-(t2 - attack_s) / note2_tau_s).exp()
            };
            let phase2 = 2.0 * std::f64::consts::PI * note2_hz * t2;
            sample += env2 * (phase2.sin() + harmonic_ratio * (2.0 * phase2).sin());
        }

        // Gentle tail fade to guarantee zero DC/click at buffer end.
        let remaining = total_s - t;
        if remaining < fade_out_s {
            let u = (remaining / fade_out_s).clamp(0.0, 1.0);
            sample *= u * u;
        }

        max_abs = max_abs.max(sample.abs());
        raw.push(sample);
    }

    let scale = if max_abs > 1e-9 {
        (target_peak.clamp(0.05, 0.45) / max_abs) * (i16::MAX as f64)
    } else {
        0.0
    };

    let data_bytes = (total_samples * 2) as u32;
    let riff_size = 36u32 + data_bytes;
    let mut wav = Vec::with_capacity(44 + data_bytes as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&riff_size.to_le_bytes());
    wav.extend_from_slice(b"WAVE");
    wav.extend_from_slice(b"fmt ");
    wav.extend_from_slice(&16u32.to_le_bytes()); // PCM fmt chunk size
    wav.extend_from_slice(&1u16.to_le_bytes()); // AudioFormat = 1 (PCM)
    wav.extend_from_slice(&1u16.to_le_bytes()); // NumChannels = 1 (mono)
    wav.extend_from_slice(&CHIME_SAMPLE_RATE.to_le_bytes());
    wav.extend_from_slice(&(CHIME_SAMPLE_RATE * 2).to_le_bytes()); // ByteRate
    wav.extend_from_slice(&2u16.to_le_bytes()); // BlockAlign
    wav.extend_from_slice(&16u16.to_le_bytes()); // BitsPerSample
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_bytes.to_le_bytes());

    for s in raw {
        let pcm = (s * scale).round().clamp(i16::MIN as f64, i16::MAX as f64) as i16;
        wav.extend_from_slice(&pcm.to_le_bytes());
    }
    wav
}

static COMPLETION_CHIME_WAV: OnceLock<Vec<u8>> = OnceLock::new();
static ERROR_CHIME_WAV: OnceLock<Vec<u8>> = OnceLock::new();

/// Returns a `'static` 16-bit PCM mono 44.1kHz WAV buffer for the completion/error bubble chime.
/// - Normal completion (`is_error == false`): warm rising E5 (659.25Hz) -> B5 (987.77Hz) chime.
/// - Error (`is_error == true`): restrained descending D4 (293.66Hz) -> A3 (220.00Hz) tone.
pub(crate) fn completion_bubble_chime_wav(is_error: bool) -> &'static [u8] {
    if is_error {
        ERROR_CHIME_WAV
            .get_or_init(|| {
                synthesize_two_note_chime_wav(293.66, 0.075, 220.00, 0.115, 0.095, 0.06, 0.24)
            })
            .as_slice()
    } else {
        COMPLETION_CHIME_WAV
            .get_or_init(|| {
                synthesize_two_note_chime_wav(659.25, 0.075, 987.77, 0.105, 0.095, 0.10, 0.28)
            })
            .as_slice()
    }
}

#[cfg(target_os = "windows")]
pub(crate) fn play_completion_bubble_chime(is_error: bool) {
    use windows::core::PCWSTR;
    use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};

    let wav = completion_bubble_chime_wav(is_error);
    unsafe {
        let _ = PlaySoundW(
            PCWSTR(wav.as_ptr() as *const u16),
            None,
            SND_MEMORY | SND_ASYNC | SND_NODEFAULT,
        );
    }
}

#[cfg(not(target_os = "windows"))]
pub(crate) fn play_completion_bubble_chime(is_error: bool) {
    tracing::debug!(
        is_error,
        "completion_bubble: chime skipped on non-Windows platform"
    );
}

#[cfg(target_os = "windows")]
mod win_impl {
    use super::*;
    use std::ffi::c_void;
    use std::path::Path;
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

    const HKEY_CURRENT_USER: isize = 0x8000_0001u32 as i32 as isize;
    const RRF_RT_REG_DWORD: u32 = 0x0000_0010;

    const TRANSPARENT: i32 = 1;
    const CLEARTYPE_QUALITY: u32 = 5;
    const DT_LEFT: u32 = 0x0000_0000;
    const DT_TOP: u32 = 0x0000_0000;
    const DT_CENTER: u32 = 0x0000_0001;
    const DT_RIGHT: u32 = 0x0000_0002;
    const DT_VCENTER: u32 = 0x0000_0004;
    const DT_SINGLELINE: u32 = 0x0000_0020;
    const DT_CALCRECT: u32 = 0x0000_0400;
    const DT_NOPREFIX: u32 = 0x0000_0800;
    const DT_END_ELLIPSIS: u32 = 0x0000_8000;

    const IDC_HAND: *const u16 = 32649 as *const u16;
    const TME_LEAVE: u32 = 0x0000_0002;

    const SRCCOPY: u32 = 0x00CC_0020;

    const GP_FILL_MODE_ALTERNATE: i32 = 0;
    const GP_COMBINE_MODE_REPLACE: i32 = 0;
    const GP_UNIT_PIXEL: i32 = 2;
    const GP_SMOOTHING_ANTI_ALIAS: i32 = 4;
    const GP_PIXEL_OFFSET_HIGH_QUALITY: i32 = 4;
    const GP_INTERPOLATION_HIGH_QUALITY_BICUBIC: i32 = 7;
    const GP_PIXEL_FORMAT_32BPP_ARGB: i32 = 0x0026_200A;

    const TIMER_TICK_ID: usize = 1;
    const TICK_INTERVAL_MS: u32 = 100;
    const AUTO_DISMISS_MS: u64 = 14_000;
    const MAX_COVER_FILE_BYTES: u64 = 25 * 1024 * 1024;

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct POINT {
        x: i32,
        y: i32,
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct SIZE {
        cx: i32,
        cy: i32,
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

    #[repr(C)]
    struct GdiplusStartupInput {
        gdiplus_version: u32,
        debug_event_callback: isize,
        suppress_background_thread: i32,
        suppress_external_codecs: i32,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleHandleW(lp_module_name: *const u16) -> isize;
    }

    #[link(name = "advapi32")]
    extern "system" {
        fn RegGetValueW(
            hkey: isize,
            lp_sub_key: *const u16,
            lp_value: *const u16,
            dw_flags: u32,
            pdw_type: *mut u32,
            pv_data: *mut c_void,
            pcb_data: *mut u32,
        ) -> i32;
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
        fn GetMessageW(
            lp_msg: *mut MSG,
            hwnd: isize,
            w_msg_filter_min: u32,
            w_msg_filter_max: u32,
        ) -> i32;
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
        fn GetTextExtentExPointW(
            hdc: isize,
            lpsz_str: *const u16,
            cch_string: i32,
            n_max_extent: i32,
            lpn_fit: *mut i32,
            lpn_dx: *mut i32,
            lp_size: *mut SIZE,
        ) -> i32;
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

    #[link(name = "gdiplus")]
    extern "system" {
        fn GdiplusStartup(
            token: *mut usize,
            input: *const GdiplusStartupInput,
            output: *mut c_void,
        ) -> i32;
        fn GdiplusShutdown(token: usize);
        fn GdipCreateFromHDC(hdc: isize, graphics: *mut *mut c_void) -> i32;
        fn GdipDeleteGraphics(graphics: *mut c_void) -> i32;
        fn GdipSetSmoothingMode(graphics: *mut c_void, smoothing_mode: i32) -> i32;
        fn GdipSetInterpolationMode(graphics: *mut c_void, interpolation_mode: i32) -> i32;
        fn GdipSetPixelOffsetMode(graphics: *mut c_void, pixel_offset_mode: i32) -> i32;
        fn GdipCreateSolidFill(color: u32, brush: *mut *mut c_void) -> i32;
        fn GdipDeleteBrush(brush: *mut c_void) -> i32;
        fn GdipCreatePen1(
            color: u32,
            width: f32,
            unit: i32,
            pen: *mut *mut c_void,
        ) -> i32;
        fn GdipDeletePen(pen: *mut c_void) -> i32;
        fn GdipCreatePath(brush_mode: i32, path: *mut *mut c_void) -> i32;
        fn GdipDeletePath(path: *mut c_void) -> i32;
        fn GdipAddPathArc(
            path: *mut c_void,
            x: f32,
            y: f32,
            width: f32,
            height: f32,
            start_angle: f32,
            sweep_angle: f32,
        ) -> i32;
        fn GdipClosePathFigure(path: *mut c_void) -> i32;
        fn GdipFillPath(graphics: *mut c_void, brush: *mut c_void, path: *mut c_void) -> i32;
        fn GdipDrawPath(graphics: *mut c_void, pen: *mut c_void, path: *mut c_void) -> i32;
        fn GdipSetClipPath(
            graphics: *mut c_void,
            path: *mut c_void,
            combine_mode: i32,
        ) -> i32;
        fn GdipResetClip(graphics: *mut c_void) -> i32;
        fn GdipCreateBitmapFromFile(filename: *const u16, bitmap: *mut *mut c_void) -> i32;
        fn GdipCreateBitmapFromScan0(
            width: i32,
            height: i32,
            stride: i32,
            format: i32,
            scan0: *mut u8,
            bitmap: *mut *mut c_void,
        ) -> i32;
        fn GdipGetImageGraphicsContext(
            image: *mut c_void,
            graphics: *mut *mut c_void,
        ) -> i32;
        fn GdipGetImageWidth(image: *mut c_void, width: *mut u32) -> i32;
        fn GdipGetImageHeight(image: *mut c_void, height: *mut u32) -> i32;
        fn GdipDrawImageRectRectI(
            graphics: *mut c_void,
            image: *mut c_void,
            dstx: i32,
            dsty: i32,
            dstwidth: i32,
            dstheight: i32,
            srcx: i32,
            srcy: i32,
            srcwidth: i32,
            srcheight: i32,
            src_unit: i32,
            image_attributes: *mut c_void,
            callback: isize,
            callback_data: *mut c_void,
        ) -> i32;
        fn GdipDrawImageRectI(
            graphics: *mut c_void,
            image: *mut c_void,
            x: i32,
            y: i32,
            width: i32,
            height: i32,
        ) -> i32;
        fn GdipDisposeImage(image: *mut c_void) -> i32;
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

    fn wide_z(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn wide_no_nul(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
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

    pub(super) fn detect_windows_bubble_theme() -> BubbleTheme {
        let subkey = wide_z(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
        let value_name = wide_z("AppsUseLightTheme");
        let mut dword: u32 = 1;
        let mut size: u32 = std::mem::size_of::<u32>() as u32;
        let status = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                subkey.as_ptr(),
                value_name.as_ptr(),
                RRF_RT_REG_DWORD,
                std::ptr::null_mut(),
                (&mut dword as *mut u32).cast(),
                &mut size,
            )
        };
        if status == 0 {
            theme_from_apps_use_light_theme(Some(dword))
        } else {
            theme_from_apps_use_light_theme(None)
        }
    }

    pub(super) struct GdiplusGuard {
        token: usize,
        pub(super) active: bool,
    }

    impl GdiplusGuard {
        pub(super) fn start() -> Self {
            let input = GdiplusStartupInput {
                gdiplus_version: 1,
                debug_event_callback: 0,
                suppress_background_thread: 0,
                suppress_external_codecs: 0,
            };
            let mut token: usize = 0;
            let status = unsafe { GdiplusStartup(&mut token, &input, std::ptr::null_mut()) };
            Self {
                token,
                active: status == 0 && token != 0,
            }
        }
    }

    impl Drop for GdiplusGuard {
        fn drop(&mut self) {
            if self.active {
                unsafe {
                    GdiplusShutdown(self.token);
                }
            }
        }
    }

    /// Owns an in-memory pre-scaled GDI+ ARGB bitmap (source file handle already released).
    pub(super) struct CoverBitmap {
        handle: *mut c_void,
    }

    impl Drop for CoverBitmap {
        fn drop(&mut self) {
            if !self.handle.is_null() {
                unsafe {
                    GdipDisposeImage(self.handle);
                }
                self.handle = std::ptr::null_mut();
            }
        }
    }

    /// Decode and portrait-crop a local cover image into an in-memory `tile_px × tile_px` bitmap.
    /// Immediately disposes the source image so no Windows file lock is retained.
    pub(super) unsafe fn load_scaled_cover_bitmap(
        cover_path: Option<&str>,
        tile_px: i32,
        gdiplus_active: bool,
    ) -> Option<CoverBitmap> {
        if !gdiplus_active || tile_px <= 0 {
            return None;
        }
        let raw_path = cover_path?.trim();
        if raw_path.is_empty() {
            return None;
        }
        let path = Path::new(raw_path);
        let meta = std::fs::metadata(path).ok()?;
        if !meta.is_file() || meta.len() == 0 || meta.len() > MAX_COVER_FILE_BYTES {
            return None;
        }

        let wide_path = wide_z(raw_path);
        let mut src_img: *mut c_void = std::ptr::null_mut();
        if GdipCreateBitmapFromFile(wide_path.as_ptr(), &mut src_img) != 0 || src_img.is_null() {
            return None;
        }

        let mut img_w: u32 = 0;
        let mut img_h: u32 = 0;
        let dim_ok = GdipGetImageWidth(src_img, &mut img_w) == 0
            && GdipGetImageHeight(src_img, &mut img_h) == 0
            && img_w > 0
            && img_h > 0;
        if !dim_ok {
            GdipDisposeImage(src_img);
            return None;
        }

        let (sx, sy, sw, sh) = compute_cover_crop_rect(img_w, img_h);
        let mut dst_bmp: *mut c_void = std::ptr::null_mut();
        if GdipCreateBitmapFromScan0(
            tile_px,
            tile_px,
            0,
            GP_PIXEL_FORMAT_32BPP_ARGB,
            std::ptr::null_mut(),
            &mut dst_bmp,
        ) != 0
            || dst_bmp.is_null()
        {
            GdipDisposeImage(src_img);
            return None;
        }

        let mut g: *mut c_void = std::ptr::null_mut();
        let draw_ok = if GdipGetImageGraphicsContext(dst_bmp, &mut g) == 0 && !g.is_null() {
            GdipSetSmoothingMode(g, GP_SMOOTHING_ANTI_ALIAS);
            GdipSetInterpolationMode(g, GP_INTERPOLATION_HIGH_QUALITY_BICUBIC);
            GdipSetPixelOffsetMode(g, GP_PIXEL_OFFSET_HIGH_QUALITY);
            let st = GdipDrawImageRectRectI(
                g,
                src_img,
                0,
                0,
                tile_px,
                tile_px,
                sx,
                sy,
                sw,
                sh,
                GP_UNIT_PIXEL,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
            );
            GdipDeleteGraphics(g);
            st == 0
        } else {
            false
        };

        GdipDisposeImage(src_img);

        if draw_ok {
            Some(CoverBitmap { handle: dst_bmp })
        } else {
            GdipDisposeImage(dst_bmp);
            None
        }
    }

    unsafe fn create_rounded_rect_path(
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
    ) -> *mut c_void {
        let mut path: *mut c_void = std::ptr::null_mut();
        if GdipCreatePath(GP_FILL_MODE_ALTERNATE, &mut path) != 0 || path.is_null() {
            return std::ptr::null_mut();
        }
        let r = radius.min(w * 0.5).min(h * 0.5).max(0.5);
        let d = r * 2.0;
        GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
        GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
        GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
        GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
        GdipClosePathFigure(path);
        path
    }

    unsafe fn gp_fill_rounded_rect(
        g: *mut c_void,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
        argb: u32,
    ) {
        let path = create_rounded_rect_path(x, y, w, h, radius);
        if path.is_null() {
            return;
        }
        let mut brush: *mut c_void = std::ptr::null_mut();
        if GdipCreateSolidFill(argb, &mut brush) == 0 && !brush.is_null() {
            GdipFillPath(g, brush, path);
            GdipDeleteBrush(brush);
        }
        GdipDeletePath(path);
    }

    unsafe fn gp_stroke_rounded_rect(
        g: *mut c_void,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
        stroke_w: f32,
        argb: u32,
    ) {
        let path = create_rounded_rect_path(x, y, w, h, radius);
        if path.is_null() {
            return;
        }
        let mut pen: *mut c_void = std::ptr::null_mut();
        if GdipCreatePen1(argb, stroke_w, GP_UNIT_PIXEL, &mut pen) == 0 && !pen.is_null() {
            GdipDrawPath(g, pen, path);
            GdipDeletePen(pen);
        }
        GdipDeletePath(path);
    }

    fn is_ascii_word_u16(ch: u16) -> bool {
        (0x30..=0x39).contains(&ch) || (0x41..=0x5A).contains(&ch) || (0x61..=0x7A).contains(&ch)
    }

    /// Render a strictly 2-line UTF-16 snippet with airy line spacing and native GDI ellipsis on
    /// line 2 (`DT_SINGLELINE | DT_END_ELLIPSIS`), avoiding `DT_WORDBREAK` third-line clipping.
    unsafe fn draw_two_line_snippet(
        hdc: isize,
        chars: &[u16],
        left: i32,
        top: i32,
        right: i32,
        line_height: i32,
    ) {
        if chars.is_empty() || right <= left {
            return;
        }
        let max_w = (right - left).max(16);
        let mut fit1: i32 = 0;
        let mut sz = SIZE::default();
        let ok = GetTextExtentExPointW(
            hdc,
            chars.as_ptr(),
            chars.len() as i32,
            max_w,
            &mut fit1,
            std::ptr::null_mut(),
            &mut sz,
        );
        let mut split = if ok != 0 && fit1 > 0 {
            (fit1 as usize).min(chars.len())
        } else {
            chars.len()
        };

        // Never split a UTF-16 surrogate pair.
        if split < chars.len() && split > 1 && (0xDC00..=0xDFFF).contains(&chars[split]) {
            split -= 1;
        }

        // Preserve whole Latin/ASCII words when wrapping between ASCII alphanumerics.
        if split < chars.len()
            && split > 1
            && is_ascii_word_u16(chars[split - 1])
            && is_ascii_word_u16(chars[split])
        {
            let search_floor = split.saturating_sub(14);
            if let Some(rel_sp) = chars[search_floor..split]
                .iter()
                .rposition(|&c| c == 0x0020)
            {
                let candidate = search_floor + rel_sp;
                if candidate > 0 {
                    split = candidate;
                }
            }
        }

        let mut rc1 = RECT {
            left,
            top,
            right,
            bottom: top + line_height,
        };
        DrawTextW(
            hdc,
            chars.as_ptr(),
            split as i32,
            &mut rc1,
            DT_LEFT | DT_TOP | DT_SINGLELINE | DT_NOPREFIX,
        );

        if split < chars.len() {
            let mut rest = &chars[split..];
            while let Some(&first) = rest.first() {
                if first == 0x0020 {
                    rest = &rest[1..];
                } else {
                    break;
                }
            }
            if !rest.is_empty() {
                let mut rc2 = RECT {
                    left,
                    top: top + line_height,
                    right,
                    bottom: top + line_height * 2,
                };
                DrawTextW(
                    hdc,
                    rest.as_ptr(),
                    rest.len() as i32,
                    &mut rc2,
                    DT_LEFT | DT_TOP | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS,
                );
            }
        }
    }

    struct BubbleState {
        app_handle: tauri::AppHandle,
        main_hwnd: isize,
        palette: BubblePalette,
        gdiplus_active: bool,
        dwm_rounded: bool,
        title_wide: Vec<u16>,
        meta_wide: Vec<u16>,
        preview_utf16: Vec<u16>,
        monogram_wide: Vec<u16>,
        close_wide: Vec<u16>,
        cover_bitmap: Option<CoverBitmap>,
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

    unsafe fn apply_dwm_border_color(hwnd: isize, color: Rgb) {
        let colorref = color.to_colorref();
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            (&colorref as *const u32).cast(),
            std::mem::size_of::<u32>() as u32,
        );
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
        let pal = state.palette;

        let mem_dc = CreateCompatibleDC(hdc);
        let mem_bmp = CreateCompatibleBitmap(hdc, w, h);
        let old_bmp = SelectObject(mem_dc, mem_bmp);

        // 1. Clean paper / matte charcoal card surface
        let surface_rgb = if state.hovered {
            pal.surface_hover
        } else {
            pal.surface
        };
        let bg_brush = CreateSolidBrush(surface_rgb.to_colorref());
        let full_rc = RECT {
            left: 0,
            top: 0,
            right: w,
            bottom: h,
        };
        FillRect(mem_dc, &full_rc, bg_brush);
        DeleteObject(bg_brush);

        // Layout metrics (compact 332×86 logical px editorial bookmark slip)
        let accent_x = (7.0 * s).round();
        let accent_w = (3.0 * s).round().max(2.0);
        let accent_top = (15.0 * s).round();
        let accent_h = (h as f32 - 30.0 * s).max(24.0);

        let tile_sz = (48.0 * s).round() as i32;
        let tile_x = (20.0 * s).round() as i32;
        let bar_h = (2.0 * s).round().max(2.0) as i32;
        let tile_y = ((h - bar_h - tile_sz) / 2).max((12.0 * s).round() as i32);
        let tile_radius = 8.0 * s;

        let accent_rgb = if state.hovered {
            pal.accent_hover
        } else {
            pal.accent
        };
        let border_rgb = if state.hovered {
            pal.border_hover
        } else {
            pal.border
        };

        // 2. Anti-aliased GDI+ vector & image elements
        let mut painted_cover = false;
        if state.gdiplus_active {
            let mut g: *mut c_void = std::ptr::null_mut();
            if GdipCreateFromHDC(mem_dc, &mut g) == 0 && !g.is_null() {
                GdipSetSmoothingMode(g, GP_SMOOTHING_ANTI_ALIAS);
                GdipSetPixelOffsetMode(g, GP_PIXEL_OFFSET_HIGH_QUALITY);

                // Slim inset left bookmark ribbon (rounded pill caps)
                gp_fill_rounded_rect(
                    g,
                    accent_x,
                    accent_top,
                    accent_w,
                    accent_h,
                    accent_w * 0.5,
                    accent_rgb.to_argb(255),
                );

                // Cover thumbnail OR editorial monogram rounded tile (48×48 logical px)
                if let Some(ref cover) = state.cover_bitmap {
                    let clip_path = create_rounded_rect_path(
                        tile_x as f32,
                        tile_y as f32,
                        tile_sz as f32,
                        tile_sz as f32,
                        tile_radius,
                    );
                    if !clip_path.is_null() {
                        GdipSetClipPath(g, clip_path, GP_COMBINE_MODE_REPLACE);
                        GdipDrawImageRectI(g, cover.handle, tile_x, tile_y, tile_sz, tile_sz);
                        GdipResetClip(g);
                        GdipDeletePath(clip_path);
                        painted_cover = true;
                    }
                    gp_stroke_rounded_rect(
                        g,
                        tile_x as f32 + 0.5,
                        tile_y as f32 + 0.5,
                        tile_sz as f32 - 1.0,
                        tile_sz as f32 - 1.0,
                        tile_radius,
                        1.0,
                        pal.cover_ring.to_argb(pal.cover_ring_alpha),
                    );
                } else {
                    gp_fill_rounded_rect(
                        g,
                        tile_x as f32,
                        tile_y as f32,
                        tile_sz as f32,
                        tile_sz as f32,
                        tile_radius,
                        pal.monogram_bg.to_argb(255),
                    );
                    gp_stroke_rounded_rect(
                        g,
                        tile_x as f32 + 0.5,
                        tile_y as f32 + 0.5,
                        tile_sz as f32 - 1.0,
                        tile_sz as f32 - 1.0,
                        tile_radius,
                        1.0,
                        pal.monogram_border.to_argb(255),
                    );
                }

                // Subtle rounded hover pill behind `×` close icon
                if state.close_hovered {
                    let cr = state.close_rect;
                    gp_fill_rounded_rect(
                        g,
                        cr.left as f32,
                        cr.top as f32,
                        (cr.right - cr.left) as f32,
                        (cr.bottom - cr.top) as f32,
                        5.0 * s,
                        pal.close_hover_bg.to_argb(255),
                    );
                }

                // Win10 non-DWM fallback: crisp anti-aliased outer hairline border
                if !state.dwm_rounded {
                    gp_stroke_rounded_rect(
                        g,
                        0.5,
                        0.5,
                        (w as f32) - 1.0,
                        (h as f32) - 1.0,
                        10.0 * s,
                        1.0,
                        border_rgb.to_argb(255),
                    );
                }

                GdipDeleteGraphics(g);
            }
        } else {
            // Pure GDI fallback if GDI+ failed to initialize
            let accent_brush = CreateSolidBrush(accent_rgb.to_colorref());
            let accent_rc = RECT {
                left: accent_x as i32,
                top: accent_top as i32,
                right: (accent_x + accent_w) as i32,
                bottom: (accent_top + accent_h) as i32,
            };
            FillRect(mem_dc, &accent_rc, accent_brush);
            DeleteObject(accent_brush);

            let tile_brush = CreateSolidBrush(pal.monogram_bg.to_colorref());
            let tile_rc = RECT {
                left: tile_x,
                top: tile_y,
                right: tile_x + tile_sz,
                bottom: tile_y + tile_sz,
            };
            FillRect(mem_dc, &tile_rc, tile_brush);
            DeleteObject(tile_brush);

            if state.close_hovered {
                let close_bg = CreateSolidBrush(pal.close_hover_bg.to_colorref());
                FillRect(mem_dc, &state.close_rect, close_bg);
                DeleteObject(close_bg);
            }
        }

        // 3. Whisper-thin 2px bottom auto-dismiss hairline
        let remain_ratio =
            1.0_f32 - ((state.elapsed_ms as f32) / (AUTO_DISMISS_MS as f32)).clamp(0.0, 1.0);
        let bar_w = ((w as f32) * remain_ratio).round() as i32;
        if bar_w > 0 {
            let bar_brush = CreateSolidBrush(pal.progress.to_colorref());
            let bar_rc = RECT {
                left: 0,
                top: h - bar_h,
                right: bar_w,
                bottom: h,
            };
            FillRect(mem_dc, &bar_rc, bar_brush);
            DeleteObject(bar_brush);
        }

        // 4. Crisp ClearType Typography (GDI)
        SetBkMode(mem_dc, TRANSPARENT);
        let font_face = wide_z("Microsoft YaHei UI");

        // Monogram glyph inside fallback tile (only when no cover image was painted)
        if !painted_cover {
            let mono_font = CreateFontW(
                -((20.0 * s).round() as i32),
                0,
                0,
                0,
                500,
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
            let old_mono = SelectObject(mem_dc, mono_font);
            SetTextColor(mem_dc, pal.monogram_fg.to_colorref());
            let mut mono_rc = RECT {
                left: tile_x,
                top: tile_y,
                right: tile_x + tile_sz,
                bottom: tile_y + tile_sz,
            };
            DrawTextW(
                mem_dc,
                state.monogram_wide.as_ptr(),
                -1,
                &mut mono_rc,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
            DeleteObject(SelectObject(mem_dc, old_mono));
        }

        let text_left = tile_x + tile_sz + (12.0 * s).round() as i32;
        let text_right = w - (14.0 * s).round() as i32;
        let title_top = (14.0 * s).round() as i32;
        let title_h = (20.0 * s).round() as i32;

        // Quiet right-aligned micro-label (`刚刚` / `续写完成` / `重演完成`)
        let meta_font = CreateFontW(
            -((10.5 * s).round() as i32),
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
        let old_meta = SelectObject(mem_dc, meta_font);
        let mut calc_rc = RECT::default();
        DrawTextW(
            mem_dc,
            state.meta_wide.as_ptr(),
            -1,
            &mut calc_rc,
            DT_SINGLELINE | DT_NOPREFIX | DT_CALCRECT,
        );
        let meta_w = (calc_rc.right - calc_rc.left).max(0);
        let meta_right = state.close_rect.left - (6.0 * s).round() as i32;
        let meta_left = (meta_right - meta_w).max(text_left + (48.0 * s).round() as i32);
        SetTextColor(mem_dc, pal.meta.to_colorref());
        let mut meta_rc = RECT {
            left: meta_left,
            top: title_top + (1.0 * s).round() as i32,
            right: meta_right,
            bottom: title_top + title_h,
        };
        DrawTextW(
            mem_dc,
            state.meta_wide.as_ptr(),
            -1,
            &mut meta_rc,
            DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        DeleteObject(SelectObject(mem_dc, old_meta));

        // Clean card title (13.5px logical SemiBold, left-aligned)
        let title_font = CreateFontW(
            -((13.5 * s).round() as i32),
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
        let old_title = SelectObject(mem_dc, title_font);
        SetTextColor(mem_dc, pal.title.to_colorref());
        let mut title_rc = RECT {
            left: text_left,
            top: title_top,
            right: (meta_left - (8.0 * s).round() as i32).max(text_left + 16),
            bottom: title_top + title_h,
        };
        DrawTextW(
            mem_dc,
            state.title_wide.as_ptr(),
            -1,
            &mut title_rc,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS,
        );
        DeleteObject(SelectObject(mem_dc, old_title));

        // Subtle close button `×`
        let close_font = CreateFontW(
            -((13.5 * s).round() as i32),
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
        let old_close = SelectObject(mem_dc, close_font);
        SetTextColor(
            mem_dc,
            if state.close_hovered {
                pal.close_hover_fg.to_colorref()
            } else {
                pal.meta.to_colorref()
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
        DeleteObject(SelectObject(mem_dc, old_close));

        // Airy 2-line preview snippet (12px logical Regular, strictly 2 lines max)
        let body_font = CreateFontW(
            -((12.0 * s).round() as i32),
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
        SetTextColor(mem_dc, pal.snippet.to_colorref());
        let body_top = title_top + title_h + (5.0 * s).round() as i32;
        let line_h = (17.5 * s).round().max(15.0) as i32;
        draw_two_line_snippet(
            mem_dc,
            &state.preview_utf16,
            text_left,
            body_top,
            text_right,
            line_h,
        );
        DeleteObject(SelectObject(mem_dc, old_body));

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
                    let entered = !st.hovered;
                    let changed = entered || st.close_hovered != next_close;
                    st.hovered = true;
                    st.close_hovered = next_close;
                    if entered && st.dwm_rounded {
                        apply_dwm_border_color(hwnd, st.palette.border_hover);
                    }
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
                    let was_hovered = st.hovered;
                    st.hovered = false;
                    st.close_hovered = false;
                    st.tracking_mouse = false;
                    st.pressed_down = false;
                    if was_hovered && st.dwm_rounded {
                        apply_dwm_border_color(hwnd, st.palette.border);
                    }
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

        let title_text = format_bubble_title(&payload.card_name);
        let is_error = payload.is_error;
        let play_sound = payload.play_sound;
        let meta_text = format_action_meta_for_status(payload.action_kind.as_deref(), is_error);
        let monogram_text = extract_monogram_glyph(&title_text);
        let preview_text = sanitize_preview_snippet_for_status(&payload.preview_text, 88, is_error);
        let cover_path = payload.cover_path;

        let app_clone = app.clone();
        let dismiss_when_focused = !payload.force_show;

        std::thread::Builder::new()
            .name("elaina-completion-bubble".into())
            .spawn(move || {
                let _guard = BUBBLE_SPAWN_LOCK.lock().ok();
                dismiss_active_bubble();

                // Declared before any CoverBitmap/BubbleState so GDI+ shuts down strictly last.
                let gp_guard = GdiplusGuard::start();
                let theme = detect_windows_bubble_theme();
                let palette = palette_for_theme_and_status(theme, is_error);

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

                    let tile_px = (48.0 * scale).round() as i32;
                    let cover_bitmap =
                        load_scaled_cover_bitmap(cover_path.as_deref(), tile_px, gp_guard.active);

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
                        drop(cover_bitmap);
                        return;
                    }

                    // Windows 11 native DWM rounded corners + theme-adaptive crisp stone border;
                    // fallback to GDI rounded region on older Windows builds.
                    let corner_pref = DWMWCP_ROUND;
                    let dwm_rounded = DwmSetWindowAttribute(
                        hwnd,
                        DWMWA_WINDOW_CORNER_PREFERENCE,
                        (&corner_pref as *const u32).cast(),
                        std::mem::size_of::<u32>() as u32,
                    ) == 0;
                    if dwm_rounded {
                        apply_dwm_border_color(hwnd, palette.border);
                    } else {
                        let rad = (10.0 * scale).round() as i32;
                        let rgn = CreateRoundRectRgn(0, 0, width + 1, height + 1, rad, rad);
                        if rgn != 0 {
                            SetWindowRgn(hwnd, rgn, 1);
                        }
                    }

                    SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA);

                    let close_sz = (20.0 * scale).round() as i32;
                    let close_right_pad = (10.0 * scale).round() as i32;
                    let close_top = (14.0 * scale).round() as i32;
                    let close_rect = RECT {
                        left: width - close_sz - close_right_pad,
                        top: close_top,
                        right: width - close_right_pad,
                        bottom: close_top + close_sz,
                    };

                    let state = Box::new(BubbleState {
                        app_handle: app_clone,
                        main_hwnd,
                        palette,
                        gdiplus_active: gp_guard.active,
                        dwm_rounded,
                        title_wide: wide_z(&title_text),
                        meta_wide: wide_z(meta_text),
                        preview_utf16: wide_no_nul(&preview_text),
                        monogram_wide: wide_z(&monogram_text),
                        close_wide: wide_z("×"),
                        cover_bitmap,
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
                    if play_sound {
                        play_completion_bubble_chime(is_error);
                    }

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
    fn theme_and_palette_adapt_to_windows_apps_use_light_theme() {
        assert_eq!(theme_from_apps_use_light_theme(Some(1)), BubbleTheme::Light);
        assert_eq!(theme_from_apps_use_light_theme(None), BubbleTheme::Light);
        assert_eq!(theme_from_apps_use_light_theme(Some(0)), BubbleTheme::Dark);

        let light = palette_for_theme(BubbleTheme::Light);
        assert_eq!(light.surface, Rgb(0xFA, 0xF8, 0xF4));
        assert_eq!(light.surface_hover, Rgb(0xFF, 0xFF, 0xFF));
        assert_eq!(light.border, Rgb(0xDD, 0xD6, 0xCA));
        assert_eq!(light.accent, Rgb(0x5B, 0x6B, 0x8C));
        assert_eq!(light.title, Rgb(0x23, 0x1F, 0x1C));
        assert_eq!(light.snippet, Rgb(0x5E, 0x57, 0x4F));
        assert_eq!(light.progress, Rgb(0xC8, 0xC0, 0xB2));

        let dark = palette_for_theme(BubbleTheme::Dark);
        assert_eq!(dark.surface, Rgb(0x22, 0x21, 0x20));
        assert_eq!(dark.surface_hover, Rgb(0x29, 0x28, 0x26));
        assert_eq!(dark.border, Rgb(0x3A, 0x38, 0x35));
        assert_eq!(dark.accent, Rgb(0x7B, 0x8D, 0xB3));
        assert_eq!(dark.title, Rgb(0xF0, 0xEC, 0xE6));
        assert_eq!(dark.snippet, Rgb(0xAD, 0xA6, 0x9D));
        assert_eq!(dark.progress, Rgb(0x4D, 0x4A, 0x45));
    }

    #[test]
    fn editorial_copy_strips_sparkles_and_boilerplate_suffixes() {
        let title = format_bubble_title("  汐歌流光  ");
        assert_eq!(title, "汐歌流光");
        assert!(!title.contains('✦'));
        assert!(!title.contains("已写好"));

        assert_eq!(format_bubble_title("   "), "妮可冒险谭");
        assert_eq!(format_action_meta(None), "刚刚");
        assert_eq!(format_action_meta(Some("send")), "刚刚");
        assert_eq!(format_action_meta(Some("continue")), "续写完成");
        assert_eq!(format_action_meta(Some("regenerate")), "重演完成");
        assert_eq!(format_action_meta_for_status(None, true), "生成失败");
        assert_eq!(format_action_meta_for_status(Some("send"), true), "生成失败");
        assert_eq!(format_action_meta_for_status(Some("continue"), true), "续写失败");
        assert_eq!(format_action_meta_for_status(Some("regenerate"), true), "重演失败");

        let light_err = palette_for_theme_and_status(BubbleTheme::Light, true);
        let light_ok = palette_for_theme_and_status(BubbleTheme::Light, false);
        assert_ne!(light_err.accent, light_ok.accent);
        assert_eq!(
            sanitize_preview_snippet_for_status("   ", 32, true),
            "本轮生成出错，点击切回查看并重试。"
        );
    }

    #[test]
    fn monogram_fallback_extracts_clean_initial_without_symbols() {
        assert_eq!(extract_monogram_glyph("汐歌流光"), "汐");
        assert_eq!(extract_monogram_glyph("《妮可冒险谭》"), "妮");
        assert_eq!(extract_monogram_glyph("✦ elaina"), "E");
        assert_eq!(extract_monogram_glyph("   — · ✦  "), "妮");
    }

    #[test]
    fn cover_crop_biases_portraits_toward_upper_center_and_centers_landscapes() {
        assert_eq!(compute_cover_crop_rect(600, 900), (0, 60, 600, 600));
        assert_eq!(compute_cover_crop_rect(1200, 800), (200, 0, 800, 800));
        assert_eq!(compute_cover_crop_rect(512, 512), (0, 0, 512, 512));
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
        assert!(!empty.contains("点击卡片"));
        assert!(!empty.contains("右键关闭"));
        assert!(!empty.is_empty());
    }

    #[test]
    fn compute_bubble_work_area_rect_handles_negative_origin_and_hidpi_monitors() {
        // DISPLAY1: (-2560, 0, 0, 1600) @ 200% (192 DPI) -> 332×86 * 2.0 = 664×172,
        // margin_x = 40px, margin_y = 144px
        let (x1, y1, w1, h1) = compute_bubble_work_area_rect(-2560, 0, 0, 1600, 192);
        assert_eq!(w1, 664);
        assert_eq!(h1, 172);
        assert!(x1 >= -2560 && x1 + w1 < 0);
        assert!(y1 >= 0 && y1 + h1 < 1600);
        assert_eq!(0 - (x1 + w1), 40);
        assert_eq!(1600 - (y1 + h1), 144);

        // DISPLAY6: (0, 0, 2560, 1440) @ 150% (144 DPI) -> 332×86 * 1.5 = 498×129,
        // margin_x = 30px, margin_y = 108px (clears Windows taskbar even when floating/transparent)
        let (x6, y6, w6, h6) = compute_bubble_work_area_rect(0, 0, 2560, 1440, 144);
        assert_eq!(w6, 498);
        assert_eq!(h6, 129);
        assert!(x6 >= 0 && x6 + w6 < 2560);
        assert!(y6 >= 0 && y6 + h6 < 1440);
        assert_eq!(2560 - (x6 + w6), 30);
        assert_eq!(1440 - (y6 + h6), 108);
        assert_eq!(y6, 1440 - 129 - 108);

        // Short work area still clamps y to work_top + 8 despite raised margin_y
        let (_, y_clamped, _, _) = compute_bubble_work_area_rect(0, 40, 800, 180, 96);
        assert_eq!(y_clamped, 48);
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn win32_theme_registry_and_gdiplus_cover_loader_execute_cleanly() {
        // Registry read succeeds cleanly and returns a valid theme variant.
        let theme = win_impl::detect_windows_bubble_theme();
        assert!(matches!(theme, BubbleTheme::Light | BubbleTheme::Dark));

        // Minimal valid 1×1 RGBA PNG
        const TINY_PNG: &[u8] = &[
            0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48,
            0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00,
            0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78,
            0x9C, 0x63, 0x60, 0xF8, 0xCF, 0xC0, 0x00, 0x00, 0x03, 0x01, 0x01, 0x00, 0x18, 0xDD,
            0x8D, 0xB0, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
        ];
        let tmp_path = std::env::temp_dir().join(format!(
            "elaina_bubble_cover_test_{}.png",
            std::process::id()
        ));
        std::fs::write(&tmp_path, TINY_PNG).expect("write temp png");

        let gp = win_impl::GdiplusGuard::start();
        assert!(gp.active, "GDI+ startup should succeed on Windows");

        let cover = unsafe {
            win_impl::load_scaled_cover_bitmap(tmp_path.to_str(), 48, gp.active)
        };
        assert!(cover.is_some(), "GDI+ should decode valid PNG cover");

        // File handle must already be released while CoverBitmap is still alive.
        std::fs::remove_file(&tmp_path).expect("temp png should not remain locked by GDI+");

        // Missing/corrupt paths gracefully fall back to None (editorial monogram tile).
        let missing = unsafe {
            win_impl::load_scaled_cover_bitmap(Some("Z:\\nonexistent\\cover.png"), 48, gp.active)
        };
        assert!(missing.is_none());

        drop(cover);
        drop(gp);
    }

    #[test]
    fn payload_play_sound_defaults_true_and_accepts_camel_or_snake_override() {
        let default_payload: TheaterTurnReadyPayload =
            serde_json::from_str(r#"{"card_name":"伊蕾娜"}"#).expect("default payload");
        assert!(default_payload.play_sound);

        let snake_false: TheaterTurnReadyPayload =
            serde_json::from_str(r#"{"card_name":"伊蕾娜","play_sound":false}"#)
                .expect("snake false");
        assert!(!snake_false.play_sound);

        let camel_false: TheaterTurnReadyPayload =
            serde_json::from_str(r#"{"card_name":"伊蕾娜","playSound":false}"#)
                .expect("camel false");
        assert!(!camel_false.play_sound);
    }

    #[test]
    fn synthesized_chime_wavs_have_valid_headers_expected_duration_and_bounded_pcm_peak() {
        let ok_wav = completion_bubble_chime_wav(false);
        let err_wav = completion_bubble_chime_wav(true);
        assert_ne!(ok_wav, err_wav, "completion and error chimes must differ");

        let expected_samples =
            ((CHIME_SAMPLE_RATE as u64 * CHIME_DURATION_MS as u64) / 1000) as usize;
        let expected_data_bytes = expected_samples * 2;
        let expected_total_bytes = 44 + expected_data_bytes;

        for (label, wav, max_allowed_ratio) in [
            ("completion", ok_wav, 0.30_f64),
            ("error", err_wav, 0.26_f64),
        ] {
            assert_eq!(wav.len(), expected_total_bytes, "{label}: unexpected wav byte length");
            assert_eq!(&wav[0..4], b"RIFF", "{label}: missing RIFF header");
            let riff_size = u32::from_le_bytes(wav[4..8].try_into().unwrap()) as usize;
            assert_eq!(riff_size + 8, wav.len(), "{label}: RIFF size mismatch");
            assert_eq!(&wav[8..12], b"WAVE", "{label}: missing WAVE header");
            assert_eq!(&wav[12..16], b"fmt ", "{label}: missing fmt chunk");
            let fmt_size = u32::from_le_bytes(wav[16..20].try_into().unwrap());
            let audio_fmt = u16::from_le_bytes(wav[20..22].try_into().unwrap());
            let channels = u16::from_le_bytes(wav[22..24].try_into().unwrap());
            let sample_rate = u32::from_le_bytes(wav[24..28].try_into().unwrap());
            let byte_rate = u32::from_le_bytes(wav[28..32].try_into().unwrap());
            let block_align = u16::from_le_bytes(wav[32..34].try_into().unwrap());
            let bits_per_sample = u16::from_le_bytes(wav[34..36].try_into().unwrap());
            assert_eq!(fmt_size, 16, "{label}: fmt size");
            assert_eq!(audio_fmt, 1, "{label}: PCM format");
            assert_eq!(channels, 1, "{label}: mono channel");
            assert_eq!(sample_rate, 44_100, "{label}: 44.1kHz sample rate");
            assert_eq!(byte_rate, 88_200, "{label}: byte rate");
            assert_eq!(block_align, 2, "{label}: block align");
            assert_eq!(bits_per_sample, 16, "{label}: 16-bit PCM");
            assert_eq!(&wav[36..40], b"data", "{label}: missing data chunk");
            let data_size = u32::from_le_bytes(wav[40..44].try_into().unwrap()) as usize;
            assert_eq!(data_size, expected_data_bytes, "{label}: data chunk size mismatch");

            let mut peak: i32 = 0;
            for chunk in wav[44..].chunks_exact(2) {
                let sample = i16::from_le_bytes([chunk[0], chunk[1]]) as i32;
                peak = peak.max(sample.abs());
            }
            let max_bound = ((i16::MAX as f64) * max_allowed_ratio).ceil() as i32;
            assert!(
                peak > 2_000 && peak <= max_bound,
                "{label}: peak {peak} out of gentle audible bounds (2000..={max_bound})"
            );
            // Last sample decays smoothly to silence (no click at tail).
            let last_sample =
                i16::from_le_bytes([wav[wav.len() - 2], wav[wav.len() - 1]]).abs();
            assert!(last_sample <= 4, "{label}: tail should decay near zero, got {last_sample}");
        }
    }
}
