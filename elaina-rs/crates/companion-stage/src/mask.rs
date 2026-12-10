use crate::layout::{LoadedOutfit, PreparedLayer};

const ALPHA_THRESHOLD: u8 = 28;
const PADDING: f32 = 0.04;

pub const PART_NONE: u8 = 0;
pub const PART_HEAD: u8 = 1;
pub const PART_CHEEK: u8 = 2;
pub const PART_CHEST: u8 = 3;
pub const PART_SKIRT: u8 = 4;
pub const PART_THIGH: u8 = 5;
pub const PART_HAND: u8 = 6;
pub const PART_FOOT: u8 = 7;

fn part_code_to_name(code: u8) -> Option<&'static str> {
    match code {
        PART_HEAD => Some("head"),
        PART_CHEEK => Some("cheek"),
        PART_CHEST => Some("chest"),
        PART_SKIRT => Some("skirt"),
        PART_THIGH => Some("thigh"),
        PART_HAND => Some("hand"),
        PART_FOOT => Some("foot"),
        _ => None,
    }
}

/// Calibrated full-body 7.5-head anime standing fallback when a layer has no semantic name.
fn fallback_part_code(nx: f32, ny: f32) -> u8 {
    if ny < 0.11 {
        PART_HEAD
    } else if ny < 0.19 {
        PART_CHEEK
    } else if ny >= 0.20 && ny < 0.56 && (nx < 0.23 || nx > 0.77) {
        PART_HAND
    } else if ny < 0.33 {
        PART_CHEST
    } else if ny < 0.56 {
        PART_SKIRT
    } else if ny < 0.85 {
        PART_THIGH
    } else {
        PART_FOOT
    }
}

fn classify_layer_part(layer: &PreparedLayer) -> u8 {
    let name = layer.name.to_ascii_lowercase();
    if name.contains("footwear") || name.contains("shoe") || name.contains("foot") || name.contains("鞋") || name.contains("脚") {
        return PART_FOOT;
    }
    if name.contains("legwear") || name.contains("thigh") || name.contains("leg") || name.contains("腿") {
        return PART_THIGH;
    }
    if layer.flags.is_skirt || name.contains("bottomwear") || name.contains("skirt") || name.contains("裙") {
        return PART_SKIRT;
    }
    if layer.flags.is_arm || name.contains("handwear") || name.contains("hand") || name.contains("arm") || name.contains("手") {
        return PART_HAND;
    }
    if name.contains("topwear") || name.contains("neck") || name.contains("badge") || name.contains("胸") || name.contains("衣") {
        return PART_CHEST;
    }
    if layer.flags.is_object || name.contains("object") {
        return PART_HAND;
    }
    if name.contains("face")
        || name.contains("cheek")
        || name.contains("mouth")
        || name.contains("nose")
        || name.contains("eyewhite")
        || name.contains("irides")
        || name.contains("eyelash")
        || name.contains("eyewear")
        || name.contains("ear")
        || name.contains("脸")
        || name.contains("嘴")
        || name.contains("颊")
    {
        return PART_CHEEK;
    }
    if layer.flags.is_hair
        || layer.flags.is_headwear
        || layer.flags.is_eyebrow
        || name.contains("hair")
        || name.contains("hat")
        || name.contains("headwear")
        || name.contains("eyebrow")
        || name.contains("头")
        || name.contains("帽")
        || name.contains("眉")
    {
        return PART_HEAD;
    }
    PART_NONE
}

/// Compact CPU-side alpha + per-pixel semantic part silhouette mask built once per outfit load.
/// Used by Win32 `WM_NCHITTEST` and WebView2 hit testing for pixel-accurate click-through and
/// 7-zone body part detection across all full-body outfits with zero GPU readbacks.
#[derive(Debug, Clone)]
pub struct AlphaMask {
    pub width: u32,
    pub height: u32,
    pub alpha: Vec<u8>,
    /// Topmost semantic part code (`PART_*`) per pixel in painter's order.
    pub parts: Vec<u8>,
}

impl AlphaMask {
    /// Rasterize all visible outfit layers into a compact `max_dim`-bounded alpha + part mask.
    pub fn from_outfit(outfit: &LoadedOutfit, max_dim: u32) -> Self {
        let max_dim = max_dim.max(32);
        let aspect = (outfit.bounds.width / outfit.bounds.height.max(1.0)).clamp(0.2, 5.0);
        let (width, height) = if aspect >= 1.0 {
            (max_dim, ((max_dim as f32 / aspect).round() as u32).max(16))
        } else {
            (((max_dim as f32 * aspect).round() as u32).max(16), max_dim)
        };

        let mut alpha = vec![0u8; (width * height) as usize];
        let mut parts = vec![PART_NONE; (width * height) as usize];
        let scale = ((width as f32 * (1.0 - PADDING)) / outfit.bounds.width.max(1.0))
            .min((height as f32 * (1.0 - PADDING)) / outfit.bounds.height.max(1.0));
        let offset_x = width as f32 * 0.5 - outfit.bounds.center_x * scale;
        let offset_y = height as f32 * 0.5 - outfit.bounds.center_y * scale;
        // Cutoff below the chin so long hanging front/back hair locks don't steal chest/skirt hits.
        let hair_head_cutoff_y = if let Some([_, fy, _, fh]) = outfit.face_rect {
            offset_y + (fy + fh * 1.10) * scale
        } else {
            height as f32 * 0.19
        };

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

            let layer_part = classify_layer_part(layer);
            let is_hair = layer.flags.is_hair || layer.name.to_ascii_lowercase().contains("hair");
            let x0 = (dx.floor() as i32).max(0) as u32;
            let y0 = (dy.floor() as i32).max(0) as u32;
            let x1 = ((dx + dw).ceil() as i32).min(width as i32).max(0) as u32;
            let y1 = ((dy + dh).ceil() as i32).min(height as i32).max(0) as u32;

            for y in y0..y1 {
                let v = ((y as f32 + 0.5 - dy) / dh).clamp(0.0, 0.9999);
                let sy = (v * base.height as f32) as u32;
                let dst_row = (y * width) as usize;
                let src_row = (sy * base.width) as usize;
                let below_chin = (y as f32) > hair_head_cutoff_y;
                for x in x0..x1 {
                    let u = ((x as f32 + 0.5 - dx) / dw).clamp(0.0, 0.9999);
                    let sx = (u * base.width as f32) as u32;
                    let src_a = (base.rgba[(src_row + sx as usize) * 4 + 3] as f32 * layer.opacity)
                        .round() as u8;
                    let idx = dst_row + x as usize;
                    if src_a > alpha[idx] {
                        alpha[idx] = src_a;
                    }
                    if src_a > ALPHA_THRESHOLD && layer_part != PART_NONE {
                        // Painter's order: frontmost opaque semantic layer wins, except dangling
                        // hair locks below the chin never overwrite body parts underneath.
                        if !(is_hair && below_chin && parts[idx] != PART_NONE) {
                            parts[idx] = layer_part;
                        }
                    }
                }
            }
        }

        Self {
            width,
            height,
            alpha,
            parts,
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

    /// Return the semantic body part (`head`, `cheek`, `chest`, `skirt`, `thigh`, `hand`, `foot`)
    /// using exact per-pixel PSD layer semantics (falling back to calibrated full-body ratios).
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
        let mx = ((nx * self.width as f32) as u32).min(self.width - 1);
        let my = ((ny * self.height as f32) as u32).min(self.height - 1);
        let code = self.parts[(my * self.width + mx) as usize];
        if let Some(name) = part_code_to_name(code) {
            return Some(name);
        }
        part_code_to_name(fallback_part_code(nx, ny))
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

    /// Export compact normalized `[u0, v0, u1, v1, part_code]` semantic hit rectangles
    /// (`part_code` in `1..=7`) derived directly from per-pixel PSD layer rasterization.
    pub fn normalized_hit_part_rects(&self, grid_rows: u32) -> Vec<[f32; 5]> {
        if self.width == 0 || self.height == 0 {
            return Vec::new();
        }
        let rows = grid_rows.clamp(8, 96).min(self.height);
        let w = self.width as usize;
        let h = self.height as usize;
        let mut rects = Vec::new();
        let mut col_part = vec![PART_NONE; w];
        let mut counts = [0u16; 8];

        for row in 0..rows {
            let y0 = ((row as f32 / rows as f32) * h as f32).floor() as usize;
            let y1 = ((((row + 1) as f32 / rows as f32) * h as f32).ceil() as usize).clamp(y0 + 1, h);
            let v0 = y0 as f32 / h as f32;
            let v1 = y1 as f32 / h as f32;
            let v_mid = (v0 + v1) * 0.5;
            col_part.fill(PART_NONE);

            for x in 0..w {
                counts.fill(0);
                let mut any_opaque = false;
                for y in y0..y1 {
                    let idx = y * w + x;
                    if self.alpha[idx] > ALPHA_THRESHOLD {
                        any_opaque = true;
                        let code = self.parts[idx] as usize;
                        if code < counts.len() {
                            counts[code] += 1;
                        }
                    }
                }
                if !any_opaque {
                    continue;
                }
                let mut best_code = PART_NONE;
                let mut best_count = 0u16;
                for code in 1..counts.len() {
                    if counts[code] > best_count {
                        best_count = counts[code];
                        best_code = code as u8;
                    }
                }
                col_part[x] = if best_code != PART_NONE {
                    best_code
                } else {
                    fallback_part_code((x as f32 + 0.5) / w as f32, v_mid)
                };
            }

            let mut x = 0usize;
            while x < w {
                let code = col_part[x];
                if code == PART_NONE {
                    x += 1;
                    continue;
                }
                let start = x;
                while x < w && col_part[x] == code {
                    x += 1;
                }
                rects.push([
                    start as f32 / w as f32,
                    v0,
                    x as f32 / w as f32,
                    v1,
                    code as f32,
                ]);
            }
        }

        rects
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
        assert_eq!(mask.semantic_part_at(32.0, 18.0, 64.0, 64.0), Some("chest"));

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

    #[test]
    fn layer_driven_semantic_mask_identifies_all_seven_zones_accurately() {
        let solid_layer = |name: &str, x: f32, y: f32, w: f32, h: f32, z: i32| -> PreparedLayer {
            let pw = 16u32;
            let ph = 16u32;
            let mut rgba = vec![0u8; (pw * ph * 4) as usize];
            for px in rgba.chunks_exact_mut(4) {
                px[3] = 255;
            }
            PreparedLayer {
                name: name.into(),
                filename: format!("{name}.png"),
                x,
                y,
                width: w,
                height: h,
                z_index: z,
                shift_depth: 0.5,
                opacity: 1.0,
                blend_mode: BlendMode::Normal,
                flags: classify_layer(name),
                mips: vec![MipLevel { width: pw, height: ph, rgba }],
            }
        };
        // Full-body proportions matching 学院私服 (0..1000 x 0..2400).
        let outfit = LoadedOutfit {
            model_name: "school_uniform_fixture".into(),
            canvas_width: 1000.0,
            canvas_height: 2400.0,
            bounds: CharacterBounds {
                min_x: 0.0,
                max_x: 1000.0,
                min_y: 0.0,
                max_y: 2400.0,
                width: 1000.0,
                height: 2400.0,
                center_x: 500.0,
                center_y: 1200.0,
            },
            face_rect: Some([420.0, 140.0, 200.0, 260.0]),
            face_height: 260.0,
            face_rest_roll: 0.0,
            mouth_variants: Default::default(),
            eye_variants: Default::default(),
            layers: vec![
                solid_layer("legwear", 360.0, 1100.0, 340.0, 1100.0, 1),
                solid_layer("footwear", 420.0, 2140.0, 240.0, 260.0, 2),
                solid_layer("handwear-l", 700.0, 500.0, 220.0, 620.0, 3),
                solid_layer("bottomwear", 280.0, 790.0, 480.0, 480.0, 4),
                solid_layer("topwear", 340.0, 410.0, 360.0, 380.0, 5),
                solid_layer("face", 420.0, 140.0, 200.0, 260.0, 6),
                // Long front hair extends from crown down over chest; below chin must NOT steal chest!
                solid_layer("front hair", 390.0, 0.0, 260.0, 650.0, 7),
            ],
            total_texture_bytes: 0,
        };
        let mask = AlphaMask::from_outfit(&outfit, 240);
        let win_w = 100.0;
        let win_h = 240.0;
        assert_eq!(mask.semantic_part_at(50.0, 16.0, win_w, win_h), Some("head"));
        // Center of chest covered by dangling front hair below chin must still resolve to chest!
        assert_eq!(mask.semantic_part_at(52.0, 58.0, win_w, win_h), Some("chest"));
        // Plaid skirt at v ≈ 0.42 (y ≈ 100/240) MUST resolve to skirt, NEVER cheek!
        assert_eq!(mask.semantic_part_at(52.0, 100.0, win_w, win_h), Some("skirt"));
        assert_eq!(mask.semantic_part_at(80.0, 80.0, win_w, win_h), Some("hand"));
        assert_eq!(mask.semantic_part_at(52.0, 165.0, win_w, win_h), Some("thigh"));
        assert_eq!(mask.semantic_part_at(52.0, 225.0, win_w, win_h), Some("foot"));

        let part_rects = mask.normalized_hit_part_rects(48);
        let skirt_hit = part_rects.iter().find(|r| {
            0.52 >= r[0] && 0.52 <= r[2] && 0.42 >= r[1] && 0.42 <= r[3]
        });
        assert_eq!(skirt_hit.map(|r| r[4] as u8), Some(PART_SKIRT));
    }
}
