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
}
