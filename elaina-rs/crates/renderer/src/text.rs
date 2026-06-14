//! Renderer-local bubble and text layout model (Slice 9).
//!
//! Models the native renderer's text/bubble presentation sufficient for the
//! current speech, subtitle, action, stop, and capability-status behavior.
//! Complex settings/history/chat surfaces stay in Tauri; this module is the
//! renderer-local half that lets the control shell become disposable (closing
//! it does not stop character animation, audio, interaction, or runtime
//! behavior).
//!
//! Pure layout logic; the actual glyph rasterization and font fallback are
//! deferred to the GPU text backend selected after the Slice 4/5 pixel work,
//! and observed by the maintainer per the Slice 9 acceptance matrix.

use serde::{Deserialize, Serialize};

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
