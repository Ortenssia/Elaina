use crate::layout::LoadedOutfit;

const ALPHA_THRESHOLD: u8 = 28;
const PADDING: f32 = 0.04;

/// Compact CPU-side alpha silhouette mask built once per outfit load.
/// Used by Win32 `WM_NCHITTEST` for O(1) pixel-accurate click-through with zero GPU readbacks.
#[derive(Debug, Clone)]
pub struct AlphaMask {
    pub width: u32,
    pub height: u32,
    pub alpha: Vec<u8>,
}

impl AlphaMask {
    /// Rasterize all visible outfit layers into a compact `max_dim`-bounded alpha mask.
    pub fn from_outfit(outfit: &LoadedOutfit, max_dim: u32) -> Self {
        let max_dim = max_dim.max(32);
        let aspect = (outfit.bounds.width / outfit.bounds.height.max(1.0)).clamp(0.2, 5.0);
        let (width, height) = if aspect >= 1.0 {
            (max_dim, ((max_dim as f32 / aspect).round() as u32).max(16))
        } else {
            (((max_dim as f32 * aspect).round() as u32).max(16), max_dim)
        };

        let mut alpha = vec![0u8; (width * height) as usize];
        let scale = ((width as f32 * (1.0 - PADDING)) / outfit.bounds.width.max(1.0))
            .min((height as f32 * (1.0 - PADDING)) / outfit.bounds.height.max(1.0));
        let offset_x = width as f32 * 0.5 - outfit.bounds.center_x * scale;
        let offset_y = height as f32 * 0.5 - outfit.bounds.center_y * scale;

        for layer in &outfit.layers {
            let Some(base) = layer.mips.first() else {
                continue;
            };
            let dx = offset_x + layer.x * scale;
            let dy = offset_y + layer.y * scale;
            let dw = layer.width * scale;
            let dh = layer.height * scale;
            if dw <= 0.5 || dh <= 0.5 {
                continue;
            }

            let x0 = (dx.floor() as i32).max(0) as u32;
            let y0 = (dy.floor() as i32).max(0) as u32;
            let x1 = ((dx + dw).ceil() as i32).min(width as i32).max(0) as u32;
            let y1 = ((dy + dh).ceil() as i32).min(height as i32).max(0) as u32;

            for y in y0..y1 {
                let v = ((y as f32 + 0.5 - dy) / dh).clamp(0.0, 0.9999);
                let sy = (v * base.height as f32) as u32;
                let dst_row = (y * width) as usize;
                let src_row = (sy * base.width) as usize;
                for x in x0..x1 {
                    let u = ((x as f32 + 0.5 - dx) / dw).clamp(0.0, 0.9999);
                    let sx = (u * base.width as f32) as u32;
                    let src_a = (base.rgba[(src_row + sx as usize) * 4 + 3] as f32 * layer.opacity)
                        .round() as u8;
                    let idx = dst_row + x as usize;
                    if src_a > alpha[idx] {
                        alpha[idx] = src_a;
                    }
                }
            }
        }

        Self {
            width,
            height,
            alpha,
        }
    }

    /// Test whether a client-space pixel `(client_x, client_y)` inside a `(win_w, win_h)` viewport
    /// hits an opaque part of the character silhouette.
    pub fn is_opaque(&self, client_x: f32, client_y: f32, win_w: f32, win_h: f32) -> bool {
        if win_w <= 0.0 || win_h <= 0.0 || self.width == 0 || self.height == 0 {
            return false;
        }
        // Map client pixel into the letterboxed aspect-preserving character frame.
        let mask_aspect = self.width as f32 / self.height as f32;
        let win_aspect = win_w / win_h;
        let (frame_x, frame_y, frame_w, frame_h) = if win_aspect > mask_aspect {
            let fw = win_h * mask_aspect;
            ((win_w - fw) * 0.5, 0.0, fw, win_h)
        } else {
            let fh = win_w / mask_aspect;
            (0.0, (win_h - fh) * 0.5, win_w, fh)
        };
        if client_x < frame_x
            || client_x >= frame_x + frame_w
            || client_y < frame_y
            || client_y >= frame_y + frame_h
        {
            return false;
        }
        let u = (client_x - frame_x) / frame_w;
        let v = (client_y - frame_y) / frame_h;
        let mx = ((u * self.width as f32) as u32).min(self.width - 1);
        let my = ((v * self.height as f32) as u32).min(self.height - 1);
        self.alpha[(my * self.width + mx) as usize] > ALPHA_THRESHOLD
    }

    /// Return the semantic body part (`head`, `hand`, `chest`, `skirt`, `thigh`, `foot`)
    /// if the client point hits an opaque character pixel, matching `HitTestController.ts`.
    pub fn semantic_part_at(
        &self,
        client_x: f32,
        client_y: f32,
        win_w: f32,
        win_h: f32,
    ) -> Option<&'static str> {
        if !self.is_opaque(client_x, client_y, win_w, win_h) {
            return None;
        }
        let mask_aspect = self.width as f32 / self.height as f32;
        let win_aspect = win_w / win_h;
        let (frame_x, frame_y, frame_w, frame_h) = if win_aspect > mask_aspect {
            let fw = win_h * mask_aspect;
            ((win_w - fw) * 0.5, 0.0, fw, win_h)
        } else {
            let fh = win_w / mask_aspect;
            (0.0, (win_h - fh) * 0.5, win_w, fh)
        };
        let nx = ((client_x - frame_x) / frame_w).clamp(0.0, 1.0);
        let ny = ((client_y - frame_y) / frame_h).clamp(0.0, 1.0);

        if ny < 0.31 {
            Some("head")
        } else if (0.34..0.76).contains(&ny) && !(0.24..=0.76).contains(&nx) {
            Some("hand")
        } else if ny < 0.52 {
            Some("chest")
        } else if ny < 0.68 {
            Some("skirt")
        } else if ny < 0.91 {
            Some("thigh")
        } else {
            Some("foot")
        }
    }

    /// Export compact normalized `[u0, v0, u1, v1]` hit-region rectangles (`0.0..=1.0` inside
    /// the letterboxed character frame) preserving transparent margins and interior holes.
    /// Returns `(mask_aspect, rects)` so a transparent overlay window can map silhouette hit
    /// regions to any viewport aspect ratio without decoding character PNGs in WebView2.
    pub fn normalized_hit_rects(&self, grid_rows: u32) -> (f32, Vec<[f32; 4]>) {
        if self.width == 0 || self.height == 0 {
            return (1.0, Vec::new());
        }
        let aspect = self.width as f32 / self.height as f32;
        let rows = grid_rows.clamp(8, 96).min(self.height);
        let w = self.width as usize;
        let h = self.height as usize;
        let mut rects = Vec::new();
        let mut col_opaque = vec![false; w];

        for row in 0..rows {
            let y0 = ((row as f32 / rows as f32) * h as f32).floor() as usize;
            let y1 = ((((row + 1) as f32 / rows as f32) * h as f32).ceil() as usize).clamp(y0 + 1, h);
            col_opaque.fill(false);

            for y in y0..y1 {
                let base = y * w;
                for x in 0..w {
                    if self.alpha[base + x] > ALPHA_THRESHOLD {
                        col_opaque[x] = true;
                    }
                }
            }

            let v0 = y0 as f32 / h as f32;
            let v1 = y1 as f32 / h as f32;
            let mut x = 0usize;
            while x < w {
                if !col_opaque[x] {
                    x += 1;
                    continue;
                }
                let start = x;
                while x < w && col_opaque[x] {
                    x += 1;
                }
                rects.push([start as f32 / w as f32, v0, x as f32 / w as f32, v1]);
            }
        }

        (aspect, rects)
    }

    pub fn memory_bytes(&self) -> usize {
        self.alpha.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{classify_layer, BlendMode, CharacterBounds, MipLevel, PreparedLayer};

    #[test]
    fn alpha_mask_preserves_transparent_margins_and_interior_hole() {
        // 32x32 frame with a solid 16x16 square in center and an 8x8 interior transparent hole.
        let mut rgba = vec![0u8; 32 * 32 * 4];
        for y in 8..24 {
            for x in 8..24 {
                if (12..20).contains(&x) && (12..20).contains(&y) {
                    continue;
                }
                let i = (y * 32 + x) * 4;
                rgba[i + 3] = 255;
            }
        }
        let outfit = LoadedOutfit {
            model_name: "fixture".into(),
            canvas_width: 32.0,
            canvas_height: 32.0,
            bounds: CharacterBounds {
                min_x: 0.0,
                max_x: 32.0,
                min_y: 0.0,
                max_y: 32.0,
                width: 32.0,
                height: 32.0,
                center_x: 16.0,
                center_y: 16.0,
            },
            face_rect: None,
            face_height: 10.0,
            face_rest_roll: 0.0,
            mouth_variants: Default::default(),
            eye_variants: Default::default(),
            layers: vec![PreparedLayer {
                name: "body".into(),
                filename: "body.png".into(),
                x: 0.0,
                y: 0.0,
                width: 32.0,
                height: 32.0,
                z_index: 0,
                shift_depth: 0.5,
                opacity: 1.0,
                blend_mode: BlendMode::Normal,
                flags: classify_layer("body"),
                mips: vec![MipLevel {
                    width: 32,
                    height: 32,
                    rgba,
                }],
            }],
            total_texture_bytes: 32 * 32 * 4,
        };
        let mask = AlphaMask::from_outfit(&outfit, 64);
        assert!(!mask.is_opaque(4.0, 32.0, 64.0, 64.0), "left margin must be transparent");
        assert!(mask.is_opaque(20.0, 32.0, 64.0, 64.0), "ring wall must be opaque");
        assert!(!mask.is_opaque(32.0, 32.0, 64.0, 64.0), "interior hole must stay transparent");
        assert_eq!(mask.semantic_part_at(32.0, 32.0, 64.0, 64.0), None);
        assert_eq!(mask.semantic_part_at(32.0, 18.0, 64.0, 64.0), Some("head"));

        let (aspect, rects) = mask.normalized_hit_rects(32);
        assert!((aspect - 1.0).abs() < 0.05);
        assert!(!rects.is_empty());
        // Center hole (0.5, 0.5) must NOT be covered by any normalized hit rect.
        let hole_hit = rects
            .iter()
            .any(|r| 0.5 >= r[0] && 0.5 <= r[2] && 0.5 >= r[1] && 0.5 <= r[3]);
        assert!(!hole_hit, "normalized_hit_rects must preserve interior hole");
        // Ring wall (0.31, 0.5) MUST be covered.
        let wall_hit = rects
            .iter()
            .any(|r| 0.31 >= r[0] && 0.31 <= r[2] && 0.5 >= r[1] && 0.5 <= r[3]);
        assert!(wall_hit, "normalized_hit_rects must cover opaque ring wall");
    }
}
