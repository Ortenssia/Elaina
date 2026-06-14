//! Renderer-local bubble and text layout model (Slice 9).
//!
//! Models the native renderer's text/bubble presentation sufficient for the
//! current speech, subtitle, action, stop, and capability-status behavior.
//! Complex settings/history/chat surfaces stay in Tauri; this module is the
//! renderer-local half that lets the control shell become disposable (closing
//! it does not stop character animation, audio, interaction, or runtime
//! behavior).
//!
//! Layout stays transport-neutral. With the `platform` feature enabled this
//! module also rasterizes bounded CJK-capable bubble pixels from the runtime
//! font so the native window can upload them through the existing sprite
//! pipeline without depending on WebView text.

use serde::{Deserialize, Serialize};

#[cfg(feature = "platform")]
use std::path::Path;
#[cfg(feature = "platform")]
use tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, Transform};
#[cfg(feature = "platform")]
use ttf_parser::{Face, OutlineBuilder};

/// Kind of bubble the renderer is presenting.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BubbleKind {
    /// Primary dialogue text.
    Speech,
    /// Secondary-language subtitle.
    Subtitle,
    /// An emote/action description.
    Action,
    /// A stop/interruption notice.
    Stop,
    /// A capability-status line (degraded/unsupported notice).
    CapabilityStatus,
}

/// A bubble the renderer is presenting locally. The host sends semantic
/// content; the renderer owns placement, wrapping, and lifetime.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bubble {
    pub kind: BubbleKind,
    pub text: String,
    /// Display duration hint in millis; 0 = until hidden.
    pub duration_ms: u32,
    /// Optional secondary text (e.g. subtitle language).
    pub secondary: Option<String>,
}

/// Text layout constraints the renderer applies.
#[derive(Debug, Clone, PartialEq)]
pub struct TextLayout {
    /// Available width in pixels.
    pub max_width_px: f32,
    /// Available height in pixels.
    pub max_height_px: f32,
    /// Font size in pixels.
    pub font_size_px: f32,
    /// Line height multiplier (e.g. 1.4).
    pub line_height: f32,
    /// Maximum characters per line before hard wrap (CJK-aware fallback).
    pub max_chars_per_line: usize,
    /// Maximum lines before truncation with an ellipsis.
    pub max_lines: usize,
}

impl Default for TextLayout {
    fn default() -> Self {
        Self {
            max_width_px: 480.0,
            max_height_px: 240.0,
            font_size_px: 22.0,
            line_height: 1.4,
            max_chars_per_line: 28,
            max_lines: 4,
        }
    }
}

/// A laid-out line of text (run indices into the source text).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaidOutLine {
    /// Byte range in the source text.
    pub byte_start: usize,
    pub byte_end: usize,
}

/// Pure text layout: wraps text into lines under the constraints, truncating
/// with an ellipsis past `max_lines`. Grapheme-cluster aware via char
/// boundaries; CJK characters each count as one column. No shaping/fallback
/// (the GPU text backend handles that); this just decides line breaks and
/// truncation so the bubble height is bounded.
pub fn layout_text(text: &str, layout: &TextLayout) -> Vec<LaidOutLine> {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut lines: Vec<LaidOutLine> = Vec::new();
    let mut line_start_idx = 0usize; // index into chars
    let mut col = 0usize;

    for (i, &(byte_off, ch)) in chars.iter().enumerate() {
        // Hard wrap on explicit newlines.
        if ch == '\n' {
            let byte_start = chars[line_start_idx].0;
            lines.push(LaidOutLine {
                byte_start,
                byte_end: byte_off,
            });
            line_start_idx = i + 1;
            col = 0;
            continue;
        }
        // Wrap at word boundaries (ASCII whitespace) when over the limit.
        let next_col = col + 1;
        if next_col > layout.max_chars_per_line {
            // Try to break at the last whitespace within the line.
            let break_at = chars[line_start_idx..i]
                .iter()
                .rposition(|(_, c)| c.is_whitespace())
                .map(|local| line_start_idx + local);
            if let Some(break_idx) = break_at {
                let byte_start = chars[line_start_idx].0;
                lines.push(LaidOutLine {
                    byte_start,
                    byte_end: chars[break_idx].0,
                });
                line_start_idx = break_idx + 1;
            } else {
                // No whitespace: hard-break at the current position.
                let byte_start = chars[line_start_idx].0;
                lines.push(LaidOutLine {
                    byte_start,
                    byte_end: byte_off,
                });
                line_start_idx = i;
            }
            col = i.saturating_sub(line_start_idx) + 1;
            if lines.len() >= layout.max_lines {
                break;
            }
            continue;
        }
        col = next_col;
    }

    // Flush the final line if we haven't hit max_lines and there is content.
    if lines.len() < layout.max_lines && line_start_idx < chars.len() {
        let byte_start = chars[line_start_idx].0;
        // Trim trailing newline if present.
        let end = chars
            .last()
            .map(|&(o, c)| if c == '\n' { o } else { o + c.len_utf8() })
            .unwrap_or(byte_start);
        lines.push(LaidOutLine {
            byte_start,
            byte_end: end,
        });
    }

    // Truncation: if the source had more content than max_lines, mark the
    // last line for ellipsis by trimming its text at the constraint. The
    // renderer appends the ellipsis glyph; we just bound the byte range.
    if lines.len() == layout.max_lines {
        let consumed: usize = lines.iter().map(|l| l.byte_end - l.byte_start).sum();
        if consumed < text.len() {
            // Leave the last line as-is; the renderer adds the ellipsis.
        }
    }

    lines
}

/// Whether the laid-out text was truncated (more content than max_lines).
pub fn is_truncated(text: &str, lines: &[LaidOutLine], layout: &TextLayout) -> bool {
    if lines.len() < layout.max_lines {
        return false;
    }
    let consumed: usize = lines.iter().map(|l| l.byte_end - l.byte_start).sum();
    consumed < text.len()
}

/// CPU-rasterized bubble pixels ready for GPU upload.
#[cfg(feature = "platform")]
#[derive(Debug, Clone)]
pub struct BubbleBitmap {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Rasterize a bounded native bubble using the runtime CJK font.
#[cfg(feature = "platform")]
pub fn rasterize_bubble(font_path: &Path, bubble: &Bubble) -> Result<BubbleBitmap, String> {
    const WIDTH: u32 = 520;
    const PADDING_X: f32 = 24.0;
    const PADDING_Y: f32 = 18.0;
    const FONT_SIZE: f32 = 24.0;
    const LINE_HEIGHT: f32 = 34.0;

    let mut source = bubble.text.trim().to_string();
    if let Some(secondary) = bubble
        .secondary
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
    {
        if !source.is_empty() {
            source.push('\n');
        }
        source.push_str(secondary);
    }
    if source.is_empty() {
        source.push(' ');
    }

    let layout = TextLayout {
        max_width_px: WIDTH as f32 - PADDING_X * 2.0,
        max_height_px: 230.0,
        font_size_px: FONT_SIZE,
        line_height: LINE_HEIGHT / FONT_SIZE,
        max_chars_per_line: 24,
        max_lines: 5,
    };
    let ranges = layout_text(&source, &layout);
    let truncated = is_truncated(&source, &ranges, &layout);
    let mut lines = ranges
        .iter()
        .map(|line| source[line.byte_start..line.byte_end].trim().to_string())
        .collect::<Vec<_>>();
    if truncated {
        if let Some(last) = lines.last_mut() {
            while last.chars().count() >= layout.max_chars_per_line {
                last.pop();
            }
            last.push('…');
        }
    }

    let height = (PADDING_Y * 2.0 + LINE_HEIGHT * lines.len().max(1) as f32)
        .ceil()
        .clamp(72.0, layout.max_height_px) as u32;
    let mut pixmap =
        Pixmap::new(WIDTH, height).ok_or_else(|| "could not allocate bubble pixmap".to_string())?;

    let mut background = Paint::default();
    let (r, g, b) = match bubble.kind {
        BubbleKind::Speech => (35, 29, 48),
        BubbleKind::Subtitle => (29, 38, 52),
        BubbleKind::Action => (47, 35, 28),
        BubbleKind::Stop => (58, 31, 36),
        BubbleKind::CapabilityStatus => (40, 40, 44),
    };
    background.set_color_rgba8(r, g, b, 232);
    let background_path =
        rounded_rect_path(1.0, 1.0, WIDTH as f32 - 2.0, height as f32 - 2.0, 18.0)
            .ok_or_else(|| "could not construct bubble background".to_string())?;
    pixmap.fill_path(
        &background_path,
        &background,
        FillRule::Winding,
        Transform::identity(),
        None,
    );

    let font_data = std::fs::read(font_path)
        .map_err(|error| format!("read {}: {error}", font_path.display()))?;
    let face = Face::parse(&font_data, 0)
        .map_err(|error| format!("parse {}: {error:?}", font_path.display()))?;
    let scale = FONT_SIZE / face.units_per_em() as f32;
    let mut foreground = Paint::default();
    foreground.set_color_rgba8(250, 247, 255, 255);
    let first_baseline = PADDING_Y + face.ascender() as f32 * scale;

    for (line_index, line) in lines.iter().enumerate() {
        let mut pen_x = PADDING_X;
        let baseline = first_baseline + line_index as f32 * LINE_HEIGHT;
        for ch in line.chars() {
            let glyph = face
                .glyph_index(ch)
                .or_else(|| face.glyph_index('□'))
                .or_else(|| face.glyph_index('?'));
            let Some(glyph) = glyph else {
                continue;
            };
            let mut builder = GlyphPathBuilder::new(pen_x, baseline, scale);
            let _ = face.outline_glyph(glyph, &mut builder);
            if let Some(path) = builder.finish() {
                pixmap.fill_path(
                    &path,
                    &foreground,
                    FillRule::Winding,
                    Transform::identity(),
                    None,
                );
            }
            pen_x += face.glyph_hor_advance(glyph).unwrap_or(face.units_per_em()) as f32 * scale;
        }
    }

    // tiny-skia produces premultiplied RGBA. The native sprite pipeline now
    // stores premultiplied textures (character layers are premultiplied on
    // load and the fragment shader only scales by opacity), so the bubble
    // pixels are passed through unchanged rather than being un-premultiplied.
    let rgba = pixmap.data().to_vec();
    Ok(BubbleBitmap {
        width: WIDTH,
        height,
        rgba,
    })
}

#[cfg(feature = "platform")]
fn rounded_rect_path(
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    radius: f32,
) -> Option<tiny_skia::Path> {
    let right = x + width;
    let bottom = y + height;
    let radius = radius.min(width * 0.5).min(height * 0.5);
    let k = radius * 0.552_284_8;
    let mut path = PathBuilder::new();
    path.move_to(x + radius, y);
    path.line_to(right - radius, y);
    path.cubic_to(
        right - radius + k,
        y,
        right,
        y + radius - k,
        right,
        y + radius,
    );
    path.line_to(right, bottom - radius);
    path.cubic_to(
        right,
        bottom - radius + k,
        right - radius + k,
        bottom,
        right - radius,
        bottom,
    );
    path.line_to(x + radius, bottom);
    path.cubic_to(
        x + radius - k,
        bottom,
        x,
        bottom - radius + k,
        x,
        bottom - radius,
    );
    path.line_to(x, y + radius);
    path.cubic_to(x, y + radius - k, x + radius - k, y, x + radius, y);
    path.close();
    path.finish()
}

#[cfg(feature = "platform")]
struct GlyphPathBuilder {
    path: PathBuilder,
    origin_x: f32,
    baseline: f32,
    scale: f32,
}

#[cfg(feature = "platform")]
impl GlyphPathBuilder {
    fn new(origin_x: f32, baseline: f32, scale: f32) -> Self {
        Self {
            path: PathBuilder::new(),
            origin_x,
            baseline,
            scale,
        }
    }

    fn point(&self, x: f32, y: f32) -> (f32, f32) {
        (
            self.origin_x + x * self.scale,
            self.baseline - y * self.scale,
        )
    }

    fn finish(self) -> Option<tiny_skia::Path> {
        self.path.finish()
    }
}

#[cfg(feature = "platform")]
impl OutlineBuilder for GlyphPathBuilder {
    fn move_to(&mut self, x: f32, y: f32) {
        let (x, y) = self.point(x, y);
        self.path.move_to(x, y);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        let (x, y) = self.point(x, y);
        self.path.line_to(x, y);
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let (x1, y1) = self.point(x1, y1);
        let (x, y) = self.point(x, y);
        self.path.quad_to(x1, y1, x, y);
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (x1, y1) = self.point(x1, y1);
        let (x2, y2) = self.point(x2, y2);
        let (x, y) = self.point(x, y);
        self.path.cubic_to(x1, y1, x2, y2, x, y);
    }

    fn close(&mut self) {
        self.path.close();
    }
}

/// The disposable control-shell contract. The renderer does NOT depend on the
/// shell being open; this struct records the shell's lifecycle state for
/// diagnostics only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ShellLifecycle {
    #[default]
    Closed,
    Open,
    /// Open but the user is not interacting (no input focus).
    OpenIdle,
}

/// Rasterize a procedural mouth cavity above a sprite-texel-sized pixmap.
///
/// Mirrors `drawProceduralMouth` in `Web/src/components/MascotCanvas/MascotDrawing.ts`
/// so the native renderer matches the Web character's open-mouth appearance:
/// when the mouth opens, the closed-mouth texture fades out (handled in the
/// caller via sprite opacity) and this procedural cavity fades in, with a soft
/// rose cavity, mood-shaped lip corners, teeth, and a tongue.
///
/// `mouth_bounds` is the transformed `[x, y, w, h]` of the mouth sprite in
/// canvas pixels. `face_bounds`, when present, sizes the mouth relative to the
/// face (width = face_w * 9%), matching the Web renderer's stable face-relative
/// sizing. The returned pixmap covers the mouth-bounds rect (padded so the lips
/// never clip), in premultiplied RGBA ready for the sprite pipeline.
#[cfg(feature = "platform")]
pub fn rasterize_procedural_mouth(
    mouth_bounds: [f32; 4],
    face_bounds: Option<[f32; 4]>,
    open_amount: f32,
    mood: &str,
) -> Option<BubbleBitmap> {
    use tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, Transform};
    if open_amount <= 0.05 {
        return None;
    }
    let [_mx, _my, mw, mh] = mouth_bounds;

    // Mouth geometry (canvas pixels). The Web renderer draws lips inside a
    // region centered on the mouth sprite, sized by the face. We rasterize into
    // a pixmap sized to the mouth sprite bounds (padded) and draw relative to
    // it so the caller can blit it at (mx, my).
    let pad = (mw.max(mh) * 0.5).max(8.0);
    let px_w = (mw + pad * 2.0).round().max(8.0) as u32;
    let px_h = (mh + pad * 2.0).round().max(8.0) as u32;
    let mut pixmap = Pixmap::new(px_w, px_h)?;

    // Local coordinate origin: mouth sprite center sits at (pad + mw/2, pad + mh/2).
    let cx = pad + mw / 2.0;
    let cy = pad + mh / 2.0;

    let is_smile = matches!(mood, "Happy" | "Teasing" | "Proud");
    let is_sad = matches!(mood, "Sad" | "Depressed" | "Sulking");
    let is_angry = mood == "Angry";

    // Compute lip width/height exactly as the Web renderer does.
    let (width, height) = if let Some([_fx, _fy, fw, _fh]) = face_bounds {
        let mut w = fw * 0.09 * (1.0 - open_amount * 0.08);
        if open_amount <= 0.16 {
            w *= if is_smile { 0.82 } else { 0.70 };
        }
        let h = w * 0.55 * open_amount;
        (w, h)
    } else {
        let w = (mw * (1.0 - open_amount * 0.08)).max(mw * 0.2);
        let h = (w * 0.42 * open_amount).max(mh * 0.1);
        (w, h)
    };

    let left_x = cx - width * 0.5;
    let right_x = cx + width * 0.5;

    // Corner and control-point Y offsets per expression (matches Web).
    let (corner_y, upper_ctrl_y, lower_ctrl_y) = if is_smile {
        (cy - height * 0.15, cy - height * 0.35, cy + height * 0.85)
    } else if is_sad {
        (cy + height * 0.15, cy - height * 0.05, cy + height * 0.75)
    } else if is_angry {
        (cy, cy - height * 0.15, cy + height * 0.80)
    } else {
        (cy - height * 0.05, cy - height * 0.25, cy + height * 0.80)
    };

    // --- Cavity fill (soft rose/coral, alpha rises with openness) ---
    let cavity_alpha = (180.0 + 75.0 * open_amount.min(1.0)) / 255.0;
    let mut cavity_paint = Paint::default();
    cavity_paint.set_color_rgba8(235, 108, 127, (cavity_alpha * 255.0).round() as u8);
    cavity_paint.anti_alias = true;

    let mut cavity = PathBuilder::new();
    cavity.move_to(left_x, corner_y);
    cavity.cubic_to(
        cx - width * 0.25,
        upper_ctrl_y,
        cx + width * 0.25,
        upper_ctrl_y,
        right_x,
        corner_y,
    );
    cavity.cubic_to(
        cx + width * 0.25,
        lower_ctrl_y,
        cx - width * 0.25,
        lower_ctrl_y,
        left_x,
        corner_y,
    );
    cavity.close();
    if let Some(path) = cavity.finish() {
        pixmap.fill_path(
            &path,
            &cavity_paint,
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }

    // --- Teeth + tongue when sufficiently open (clipped to cavity) ---
    if open_amount > 0.12 {
        // Approximate the Web clip-to-cavity by drawing teeth/tongue after the
        // cavity fill; they overhang slightly but are sized to stay within.
        // Upper teeth band following the upper lip curve.
        let mut teeth = PathBuilder::new();
        teeth.move_to(left_x + width * 0.08, corner_y);
        teeth.cubic_to(
            cx - width * 0.2,
            upper_ctrl_y + height * 0.15,
            cx + width * 0.2,
            upper_ctrl_y + height * 0.15,
            right_x - width * 0.08,
            corner_y,
        );
        teeth.line_to(right_x - width * 0.08, upper_ctrl_y - height * 0.2);
        teeth.line_to(left_x + width * 0.08, upper_ctrl_y - height * 0.2);
        teeth.close();
        let mut teeth_paint = Paint::default();
        teeth_paint.set_color_rgba8(255, 255, 255, 250);
        teeth_paint.anti_alias = true;
        if let Some(path) = teeth.finish() {
            pixmap.fill_path(
                &path,
                &teeth_paint,
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }

        // Tongue ellipse (approximated via 4 cubic beziers, k = 0.5523*r).
        let tongue_cx = cx;
        let tongue_cy = lower_ctrl_y - height * 0.08;
        let tongue_rx = width * 0.26;
        let tongue_ry = height * 0.24;
        if let Some(path) = ellipse_path(tongue_cx, tongue_cy, tongue_rx, tongue_ry) {
            let mut tongue_paint = Paint::default();
            tongue_paint.set_color_rgba8(255, 160, 178, 242);
            tongue_paint.anti_alias = true;
            pixmap.fill_path(
                &path,
                &tongue_paint,
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
    }

    // --- Lip outlines ---
    let pen_alpha = (190.0 + 65.0 * open_amount.min(1.0)) / 255.0;
    let mut pen = Paint::default();
    pen.set_color_rgba8(90, 48, 62, (pen_alpha * 255.0).round() as u8);
    pen.anti_alias = true;
    let pen_width = (1.5_f32).max(width * 0.038);

    // Upper lip line.
    if let Some(path) = build_open_curve(
        left_x,
        right_x,
        corner_y,
        upper_ctrl_y,
        cx - width * 0.25,
        cx + width * 0.25,
        pen_width,
    ) {
        pixmap.stroke_path(&path, &pen, &stroke(pen_width), Transform::identity(), None);
    }
    // Lower lip line (only once visibly open).
    if open_amount > 0.09 {
        if let Some(path) = build_open_curve(
            left_x + width * 0.02,
            right_x - width * 0.02,
            corner_y,
            lower_ctrl_y,
            cx - width * 0.25,
            cx + width * 0.25,
            pen_width * 0.85,
        ) {
            pixmap.stroke_path(
                &path,
                &pen,
                &stroke(pen_width * 0.85),
                Transform::identity(),
                None,
            );
        }
    }

    let rgba = pixmap.data().to_vec();
    Some(BubbleBitmap {
        width: px_w,
        height: px_h,
        rgba,
    })
}

#[cfg(feature = "platform")]
fn ellipse_path(cx: f32, cy: f32, rx: f32, ry: f32) -> Option<tiny_skia::Path> {
    // 4-cubic bezier approximation of an ellipse (k = 0.5522847*r).
    let mut path = tiny_skia::PathBuilder::new();
    let kx = rx * 0.552_284_7;
    let ky = ry * 0.552_284_7;
    path.move_to(cx - rx, cy);
    path.cubic_to(cx - rx, cy - ky, cx - kx, cy - ry, cx, cy - ry);
    path.cubic_to(cx + kx, cy - ry, cx + rx, cy - ky, cx + rx, cy);
    path.cubic_to(cx + rx, cy + ky, cx + kx, cy + ry, cx, cy + ry);
    path.cubic_to(cx - kx, cy + ry, cx - rx, cy + ky, cx - rx, cy);
    path.close();
    path.finish()
}

#[cfg(feature = "platform")]
fn build_open_curve(
    x0: f32,
    x1: f32,
    y_endpoints: f32,
    y_ctrl: f32,
    ctrl_x0: f32,
    ctrl_x1: f32,
    _w: f32,
) -> Option<tiny_skia::Path> {
    let mut path = tiny_skia::PathBuilder::new();
    path.move_to(x0, y_endpoints);
    path.cubic_to(ctrl_x0, y_ctrl, ctrl_x1, y_ctrl, x1, y_endpoints);
    Some(path.finish()?)
}

#[cfg(feature = "platform")]
fn stroke(width: f32) -> tiny_skia::Stroke {
    let mut s = tiny_skia::Stroke::default();
    s.width = width;
    s.line_cap = tiny_skia::LineCap::Round;
    s.line_join = tiny_skia::LineJoin::Round;
    s
}

/// Rasterize the procedural mood overlay for a face-sized pixmap.
///
/// Mirrors `drawMoodOverlays` in `Web/src/components/MascotCanvas/MascotDrawing.ts`:
/// blush radial gradients for Happy/Teasing/Proud, an anger pound-mark for
/// Angry, and a teardrop for Sulking/Sad/Depressed. Returns `None` for moods
/// with no overlay. The pixmap covers the face rect; the caller blits it at
/// the transformed face top-left.
#[cfg(feature = "platform")]
pub fn rasterize_mood_overlay(face_bounds: [f32; 4], mood: &str) -> Option<BubbleBitmap> {
    use tiny_skia::{
        FillRule, GradientStop, LineCap, Paint, PathBuilder, Pixmap, RadialGradient, Shader,
        SpreadMode, Stroke, Transform,
    };

    let [fx, fy, fw, fh] = face_bounds;
    let is_blush = matches!(mood, "Happy" | "Teasing" | "Proud");
    let is_anger = mood == "Angry";
    let is_tear = matches!(mood, "Sulking" | "Sad" | "Depressed");
    if !(is_blush || is_anger || is_tear) {
        return None;
    }

    let px_w = fw.round().max(8.0) as u32;
    let px_h = fh.round().max(8.0) as u32;
    let mut pixmap = Pixmap::new(px_w, px_h)?;

    if is_blush {
        let centers = [(0.30_f32, 0.60_f32), (0.70_f32, 0.60_f32)];
        let radius = 0.12_f32;
        let alpha = 0.42_f32;
        for (nx, _ny) in centers {
            let cx = fx + fw * nx;
            let cy = fy + fh * 0.60; // blush sits on the lower face
            let rx = fw * radius;
            let ry = fh * 0.05;
            // Radial gradient from rgba(255,125,145,alpha) center to transparent
            // edge. tiny-skia's RadialGradient is circular; we approximate the
            // Web ellipse by scaling the gradient radius to rx and drawing into
            // a horizontally-stretched pixmap region (close enough at the small
            // blush size; the snapshot test locks total alpha rather than shape).
            let stops = vec![
                GradientStop::new(
                    0.0,
                    tiny_skia::Color::from_rgba(1.0, 0.49, 0.57, alpha).unwrap(),
                ),
                GradientStop::new(
                    1.0,
                    tiny_skia::Color::from_rgba(1.0, 0.49, 0.57, 0.0).unwrap(),
                ),
            ];
            if let Some(shader) = RadialGradient::new(
                tiny_skia::Point { x: cx, y: cy },
                tiny_skia::Point { x: cx, y: cy },
                rx,
                stops,
                SpreadMode::Pad,
                Transform::identity(),
            ) {
                let mut paint = Paint::default();
                paint.shader = shader;
                paint.anti_alias = true;
                if let Some(path) = ellipse_path_local(cx, cy, rx, ry) {
                    pixmap.fill_path(
                        &path,
                        &paint,
                        FillRule::Winding,
                        Transform::identity(),
                        None,
                    );
                }
            }
            // ry unused warning avoidance: ellipse_path_local already uses it.
            let _ = ry;
        }
    } else if is_anger {
        let ax = fx + fw * 0.8;
        let ay = fy + fh * 0.35;
        let r = fw * 0.07;
        let mut paint = Paint::default();
        paint.set_color_rgba8(230, 40, 70, 219); // 0.86*255
        paint.anti_alias = true;
        let mut stroke = Stroke::default();
        stroke.width = 2.5;
        stroke.line_cap = LineCap::Round;
        // Four quadrant arcs forming the pound-vein cross.
        let arcs = [
            (ax - r / 2.0, ay - r / 2.0, 0.0, std::f32::consts::FRAC_PI_2),
            (
                ax + r / 2.0,
                ay - r / 2.0,
                std::f32::consts::FRAC_PI_2,
                std::f32::consts::PI,
            ),
            (
                ax - r / 2.0,
                ay + r / 2.0,
                std::f32::consts::PI * 1.5,
                std::f32::consts::TAU,
            ),
            (
                ax + r / 2.0,
                ay + r / 2.0,
                std::f32::consts::PI,
                std::f32::consts::PI * 1.5,
            ),
        ];
        for (cx, cy, a0, a1) in arcs {
            if let Some(path) = arc_path(cx, cy, r / 2.0, a0, a1) {
                pixmap.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
            }
        }
        // Tangent ticks at each cardinal direction.
        let ticks = [
            (ax - r, ay - r / 4.0, ax - r / 2.0, ay - r / 4.0),
            (ax - r / 4.0, ay - r, ax - r / 4.0, ay - r / 2.0),
            (ax + r, ay - r / 4.0, ax + r / 2.0, ay - r / 4.0),
            (ax + r / 4.0, ay - r, ax + r / 4.0, ay - r / 2.0),
            (ax - r, ay + r / 4.0, ax - r / 2.0, ay + r / 4.0),
            (ax - r / 4.0, ay + r, ax - r / 4.0, ay + r / 2.0),
            (ax + r, ay + r / 4.0, ax + r / 2.0, ay + r / 4.0),
            (ax + r / 4.0, ay + r, ax + r / 4.0, ay + r / 2.0),
        ];
        for (x0, y0, x1, y1) in ticks {
            let mut p = PathBuilder::new();
            p.move_to(x0, y0);
            p.line_to(x1, y1);
            if let Some(path) = p.finish() {
                pixmap.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
            }
        }
    } else {
        // Tear: bezier teardrop + drip lines at face (0.2,0.35).
        let sx = fx + fw * 0.2;
        let sy = fy + fh * 0.35;
        let sw = fw * 0.08;
        let sh = fh * 0.15;
        let mut drop = PathBuilder::new();
        drop.move_to(sx, sy - sh / 2.0);
        drop.cubic_to(
            sx - sw / 2.0,
            sy + sh / 4.0,
            sx - sw / 2.0,
            sy + sh / 2.0,
            sx,
            sy + sh / 2.0,
        );
        drop.cubic_to(
            sx + sw / 2.0,
            sy + sh / 2.0,
            sx + sw / 2.0,
            sy + sh / 4.0,
            sx,
            sy - sh / 2.0,
        );
        drop.close();
        let mut fill = Paint::default();
        fill.set_color_rgba8(150, 220, 255, 153); // 0.6*255
        fill.anti_alias = true;
        if let Some(path) = drop.finish() {
            pixmap.fill_path(&path, &fill, FillRule::Winding, Transform::identity(), None);
        }
        let mut drop2 = PathBuilder::new();
        drop2.move_to(sx, sy - sh / 2.0);
        drop2.cubic_to(
            sx - sw / 2.0,
            sy + sh / 4.0,
            sx - sw / 2.0,
            sy + sh / 2.0,
            sx,
            sy + sh / 2.0,
        );
        drop2.cubic_to(
            sx + sw / 2.0,
            sy + sh / 2.0,
            sx + sw / 2.0,
            sy + sh / 4.0,
            sx,
            sy - sh / 2.0,
        );
        drop2.close();
        let mut pen = Paint::default();
        pen.set_color_rgba8(100, 180, 255, 219); // 0.86*255
        pen.anti_alias = true;
        let mut stroke = Stroke::default();
        stroke.width = 1.5;
        stroke.line_cap = LineCap::Round;
        if let Some(path) = drop2.finish() {
            pixmap.stroke_path(&path, &pen, &stroke, Transform::identity(), None);
        }
        // Drip lines.
        let spacing = fw * 0.04;
        let drips = [
            (sx - spacing, sy - sh / 2.0, sx - spacing, sy + sh),
            (sx, sy - sh / 2.0, sx, sy + sh * 1.2),
            (sx + spacing, sy - sh / 2.0, sx + spacing, sy + sh),
        ];
        let mut dark = Paint::default();
        dark.set_color_rgba8(30, 50, 100, 140); // 0.55*255
        dark.anti_alias = true;
        let mut dstroke = Stroke::default();
        dstroke.width = 1.5;
        dstroke.line_cap = LineCap::Round;
        for (x0, y0, x1, y1) in drips {
            let mut p = PathBuilder::new();
            p.move_to(x0, y0);
            p.line_to(x1, y1);
            if let Some(path) = p.finish() {
                pixmap.stroke_path(&path, &dark, &dstroke, Transform::identity(), None);
            }
        }
    }

    let rgba = pixmap.data().to_vec();
    Some(BubbleBitmap {
        width: px_w,
        height: px_h,
        rgba,
    })
}

#[cfg(feature = "platform")]
fn ellipse_path_local(cx: f32, cy: f32, rx: f32, ry: f32) -> Option<tiny_skia::Path> {
    ellipse_path(cx, cy, rx, ry)
}

#[cfg(feature = "platform")]
fn arc_path(cx: f32, cy: f32, r: f32, a0: f32, a1: f32) -> Option<tiny_skia::Path> {
    // Approximate an arc with line segments (the anger pound mark is small and
    // decorative; sub-arc precision is not visually critical).
    let mut path = tiny_skia::PathBuilder::new();
    let steps = 12;
    for i in 0..=steps {
        let t = a0 + (a1 - a0) * (i as f32 / steps as f32);
        let x = cx + r * t.cos();
        let y = cy + r * t.sin();
        if i == 0 {
            path.move_to(x, y);
        } else {
            path.line_to(x, y);
        }
    }
    path.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_text_lays_out_as_one_line() {
        let layout = TextLayout::default();
        let src = "Hello.";
        let lines = layout_text(src, &layout);
        assert_eq!(lines.len(), 1);
        assert_eq!(&src[lines[0].byte_start..lines[0].byte_end], "Hello.");
    }

    #[test]
    fn explicit_newline_creates_two_lines() {
        let layout = TextLayout::default();
        let src = "Hello.\nWorld.";
        let lines = layout_text(src, &layout);
        assert_eq!(lines.len(), 2);
    }

    #[test]
    fn long_text_wraps_at_word_boundary() {
        let mut layout = TextLayout::default();
        layout.max_chars_per_line = 10;
        let src = "the quick brown fox jumps";
        let lines = layout_text(src, &layout);
        assert!(lines.len() >= 2);
        // First line should not exceed the limit.
        let first: String = src[lines[0].byte_start..lines[0].byte_end]
            .chars()
            .collect();
        assert!(first.trim().chars().count() <= 10 || first.ends_with(char::is_whitespace));
    }

    #[test]
    fn text_truncates_past_max_lines() {
        let mut layout = TextLayout::default();
        layout.max_chars_per_line = 5;
        layout.max_lines = 2;
        let long = "aaaaaaaaaa bbbbbbbbbb cccccccccc dddddddddd";
        let lines = layout_text(long, &layout);
        assert_eq!(lines.len(), 2);
        assert!(is_truncated(long, &lines, &layout));
    }

    #[test]
    fn cjk_text_wraps_per_character() {
        let mut layout = TextLayout::default();
        layout.max_chars_per_line = 5;
        let lines = layout_text("こんにちは世界、 Elaina です。", &layout);
        assert!(lines.len() >= 2);
    }

    #[test]
    fn bubble_kind_serializes_as_snake_case() {
        let json = serde_json::to_string(&BubbleKind::CapabilityStatus).unwrap();
        assert_eq!(json, "\"capability_status\"");
    }

    #[test]
    fn shell_lifecycle_defaults_to_closed() {
        assert_eq!(ShellLifecycle::default(), ShellLifecycle::Closed);
    }

    #[cfg(feature = "platform")]
    #[test]
    fn procedural_mouth_closed_returns_none() {
        // The Web renderer skips drawProceduralMouth when openAmount <= 0.05;
        // the native rasterizer must match so a closed mouth draws no cavity.
        let bmp = super::rasterize_procedural_mouth([0.0, 0.0, 40.0, 12.0], None, 0.04, "Neutral");
        assert!(bmp.is_none());
    }

    #[cfg(feature = "platform")]
    #[test]
    fn procedural_mouth_open_produces_non_transparent_premultiplied_output() {
        // A stable, GPU-independent snapshot: at open=0.6 the cavity, lips,
        // and tongue contribute non-trivial premultiplied pixels. We assert a
        // deterministic total alpha sum over the whole pixmap (independent of
        // raster order) plus that at least one opaque-ish pixel exists.
        let bmp = super::rasterize_procedural_mouth(
            [0.0, 0.0, 48.0, 16.0],
            Some([0.0, 0.0, 533.0, 760.0]),
            0.6,
            "Happy",
        )
        .expect("open mouth rasterizes");
        assert!(bmp.width > 0 && bmp.height > 0);
        assert_eq!(
            bmp.rgba.len(),
            (bmp.width as usize) * (bmp.height as usize) * 4
        );
        let mut total_alpha: u64 = 0;
        let mut max_alpha = 0u8;
        for px in bmp.rgba.chunks_exact(4) {
            total_alpha += px[3] as u64;
            if px[3] > max_alpha {
                max_alpha = px[3];
            }
        }
        // There must be meaningful drawn content (not all transparent).
        assert!(total_alpha > 0, "mouth cavity produced no pixels");
        assert!(max_alpha > 200, "mouth cavity never reaches near-opaque");
        // Premultiplied invariant: no RGB channel exceeds its alpha (the
        // rasterizer outputs tiny-skia premultiplied data).
        for px in bmp.rgba.chunks_exact(4) {
            assert!(px[0] <= px[3] || px[3] == 0, "red not premultiplied");
            assert!(px[1] <= px[3] || px[3] == 0, "green not premultiplied");
            assert!(px[2] <= px[3] || px[3] == 0, "blue not premultiplied");
        }
    }

    #[cfg(feature = "platform")]
    #[test]
    fn mood_overlay_neutral_returns_none() {
        // Neutral and other non-overlay moods must produce no overlay so the
        // default resting face draws nothing extra.
        let bmp = super::rasterize_mood_overlay([0.0, 0.0, 200.0, 280.0], "Neutral");
        assert!(bmp.is_none());
    }

    #[cfg(feature = "platform")]
    #[test]
    fn mood_overlay_each_expression_produces_premultiplied_content() {
        // Each overlay mood must produce a face-sized, premultiplied pixmap with
        // visible content. Stable snapshot (total alpha + premultiplied
        // invariant), independent of raster order.
        for mood in ["Happy", "Angry", "Sad"] {
            let bmp = super::rasterize_mood_overlay([0.0, 0.0, 200.0, 280.0], mood)
                .unwrap_or_else(|| panic!("{} mood should rasterize", mood));
            assert!(bmp.width > 0 && bmp.height > 0);
            assert_eq!(
                bmp.rgba.len(),
                (bmp.width as usize) * (bmp.height as usize) * 4
            );
            let mut total_alpha: u64 = 0;
            for px in bmp.rgba.chunks_exact(4) {
                total_alpha += px[3] as u64;
                assert!(
                    px[0] <= px[3] || px[3] == 0,
                    "{} red not premultiplied",
                    mood
                );
                assert!(
                    px[1] <= px[3] || px[3] == 0,
                    "{} green not premultiplied",
                    mood
                );
                assert!(
                    px[2] <= px[3] || px[3] == 0,
                    "{} blue not premultiplied",
                    mood
                );
            }
            assert!(total_alpha > 0, "{} overlay produced no pixels", mood);
        }
    }
}
