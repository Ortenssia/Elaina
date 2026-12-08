use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Deserialize)]
pub struct RawMascotLayout {
    pub model_name: String,
    pub canvas_width: f32,
    pub canvas_height: f32,
    pub layers: Vec<RawLayer>,
    #[serde(default)]
    pub pose_groups: Option<HashMap<String, Vec<String>>>,
    #[serde(default)]
    pub mouth_variants: Option<HashMap<String, String>>,
    #[serde(default)]
    pub eye_variants: Option<HashMap<String, RawEyeVariantPair>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RawEyeVariantPair {
    pub left: Option<String>,
    pub right: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RawLayer {
    pub name: String,
    pub filename: String,
    pub width: f32,
    pub height: f32,
    pub x: f32,
    pub y: f32,
    pub z_index: i32,
    #[serde(default)]
    pub depth: Option<f32>,
    #[serde(default = "default_true")]
    pub visible: bool,
    #[serde(default = "default_one")]
    pub opacity: f32,
    #[serde(default)]
    pub blend_mode: Option<String>,
}

fn default_true() -> bool {
    true
}

fn default_one() -> f32 {
    1.0
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlendMode {
    Normal,
    Multiply,
    Screen,
}

impl BlendMode {
    pub fn from_raw(raw: Option<&str>) -> Self {
        match raw.unwrap_or("normal").trim().to_ascii_lowercase().as_str() {
            "multiply" => Self::Multiply,
            "screen" => Self::Screen,
            _ => Self::Normal,
        }
    }
}

#[derive(Debug, Clone)]
pub struct MipLevel {
    pub width: u32,
    pub height: u32,
    /// Premultiplied RGBA8 pixels.
    pub rgba: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct VariantSprite {
    pub filename: String,
    /// Full uncropped source PNG dimensions (used for centering mouth/eye overlays cleanly).
    pub natural_width: f32,
    pub natural_height: f32,
    /// Trimmed offset within the source PNG.
    pub crop_x: f32,
    pub crop_y: f32,
    pub crop_w: f32,
    pub crop_h: f32,
    pub mips: Vec<MipLevel>,
}

#[derive(Debug, Clone)]
pub struct LayerFlags {
    pub is_hair: bool,
    pub is_front_hair: bool,
    pub is_back_hair: bool,
    pub is_headwear: bool,
    pub is_body: bool,
    pub is_lower_body: bool,
    pub is_arm: bool,
    pub is_skirt: bool,
    pub is_object: bool,
    pub is_ear: bool,
    pub is_face_feature: bool,
    pub is_head_layer: bool,
    pub is_mouth: bool,
    pub is_eyebrow: bool,
    pub is_iris: bool,
    pub is_eye_white: bool,
    pub is_eyelash: bool,
    pub is_eye: bool,
    pub is_left: bool,
    pub is_exact_face: bool,
    pub use_soft_mesh: bool,
}

#[derive(Debug, Clone)]
pub struct PreparedLayer {
    pub name: String,
    pub filename: String,
    /// Trimmed canvas-space bounding box.
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub z_index: i32,
    pub shift_depth: f32,
    pub opacity: f32,
    pub blend_mode: BlendMode,
    pub flags: LayerFlags,
    pub mips: Vec<MipLevel>,
}

#[derive(Debug, Clone)]
pub struct CharacterBounds {
    pub min_x: f32,
    pub max_x: f32,
    pub min_y: f32,
    pub max_y: f32,
    pub width: f32,
    pub height: f32,
    pub center_x: f32,
    pub center_y: f32,
}

#[derive(Debug, Clone)]
pub struct LoadedOutfit {
    pub model_name: String,
    pub canvas_width: f32,
    pub canvas_height: f32,
    pub bounds: CharacterBounds,
    pub face_rect: Option<[f32; 4]>,
    pub face_height: f32,
    pub face_rest_roll: f32,
    pub layers: Vec<PreparedLayer>,
    /// Keyed by canonical mouth key (`"closed"`, `"a"`, `"i"`, `"u"`, `"e"`, `"o"`, `"smile"`, `"pout"`).
    pub mouth_variants: HashMap<String, VariantSprite>,
    /// Keyed by `"{variant}:{side}"`, e.g. `"jitome:left"`, `"starry:right"`.
    pub eye_variants: HashMap<String, VariantSprite>,
    pub total_texture_bytes: usize,
}

impl LoadedOutfit {
    /// Drop CPU-side RGBA mip buffers after GPU textures and CPU hit mask are uploaded.
    pub fn release_cpu_textures(&mut self) {
        for layer in &mut self.layers {
            layer.mips.clear();
            layer.mips.shrink_to_fit();
        }
        for sprite in self.mouth_variants.values_mut() {
            sprite.mips.clear();
            sprite.mips.shrink_to_fit();
        }
        for sprite in self.eye_variants.values_mut() {
            sprite.mips.clear();
            sprite.mips.shrink_to_fit();
        }
    }
}

const HEAD_KEYWORDS: &[&str] = &[
    "face", "eyebrow", "eyelash", "irides", "eyewhite", "eyewear", "headwear", "hat", "ears",
    "nose", "mouth", "cheek", "blush", "眼", "眉", "嘴", "鼻", "脸", "耳", "帽",
];

const BODY_KEYWORDS: &[&str] = &[
    "neck", "topwear", "bottomwear", "legwear", "footwear", "handwear", "objects", "body", "torso",
    "arm", "hand", "leg", "脖", "颈", "衣", "裙", "腿", "脚", "鞋", "手", "身体",
];

pub fn classify_layer(name: &str) -> LayerFlags {
    let lower = name.to_lowercase();
    let lower = lower.trim();
    let is_hair = lower.contains("hair") || lower.contains("发") || lower.contains("髪");
    let is_front_hair =
        lower.contains("front hair") || lower.contains("fronthair") || lower.contains("前发");
    let is_back_hair = is_hair && !is_front_hair;
    let is_head_keyword = HEAD_KEYWORDS.iter().any(|k| lower.contains(k));
    let is_body = BODY_KEYWORDS.iter().any(|k| lower.contains(k));
    let is_left = lower.ends_with("-l") || lower.ends_with("_l") || lower.contains("左");
    let is_arm = lower.contains("handwear") || lower.contains("arm") || lower.contains("手");
    let is_skirt = lower.contains("bottomwear") || lower.contains("skirt") || lower.contains("裙");
    let is_object = lower.contains("objects") || lower.contains("prop") || lower.contains("物");
    let is_ear = lower.contains("ear") || lower.contains("耳");
    let is_headwear = lower.contains("headwear") || lower.contains("hat") || lower.contains("帽");
    let is_footwear = lower.contains("footwear")
        || lower.contains("shoe")
        || lower.contains("鞋")
        || lower.contains("脚");
    let is_legwear = lower.contains("legwear")
        || lower.contains("leg")
        || lower.contains("腿")
        || lower.contains("袜");
    let is_lower_body = is_footwear || is_legwear;
    let is_mouth = lower.contains("mouth") || lower.contains("嘴");
    let is_nose = lower.contains("nose") || lower.contains("鼻");
    let is_eyebrow = lower.contains("eyebrow") || lower.contains("眉");
    let is_iris = lower.contains("irides") || lower.contains("iris") || lower.contains("瞳");
    let is_eye_white = lower.contains("eyewhite") || lower.contains("眼白");
    let is_eyelash = lower.contains("eyelash")
        || lower.contains("睫")
        || (lower.contains("眼")
            && !lower.contains("eyebrow")
            && !lower.contains("眼白")
            && !lower.contains("瞳"));
    let is_eye = (lower.contains("eyelash")
        || lower.contains("irides")
        || lower.contains("eyewhite")
        || lower.contains("眼"))
        && !lower.contains("eyebrow");
    let is_face_feature = is_eye
        || is_eyebrow
        || is_nose
        || is_mouth
        || lower.contains("eyewear")
        || lower.contains("cheek")
        || lower.contains("blush");
    let is_exact_face = lower == "face" || lower == "脸";
    let use_soft_mesh = is_hair || is_skirt || is_headwear;

    LayerFlags {
        is_hair,
        is_front_hair,
        is_back_hair,
        is_headwear,
        is_body,
        is_lower_body,
        is_arm,
        is_skirt,
        is_object,
        is_ear,
        is_face_feature,
        is_head_layer: is_head_keyword || is_hair,
        is_mouth,
        is_eyebrow,
        is_iris,
        is_eye_white,
        is_eyelash,
        is_eye,
        is_left,
        is_exact_face,
        use_soft_mesh,
    }
}

fn find_clothing_root() -> Option<PathBuf> {
    let candidates = [
        PathBuf::from("Characters/Elaina/Clothing"),
        PathBuf::from("../Characters/Elaina/Clothing"),
        PathBuf::from("../../Characters/Elaina/Clothing"),
        PathBuf::from("../../../Characters/Elaina/Clothing"),
    ];
    for c in &candidates {
        if c.is_dir() {
            return Some(c.clone());
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        let mut dir = exe.parent();
        while let Some(d) = dir {
            let candidate = d.join("Characters/Elaina/Clothing");
            if candidate.is_dir() {
                return Some(candidate);
            }
            dir = d.parent();
        }
    }
    None
}

/// Discover all cached outfit `model_layout.json` files under `Characters/Elaina/Clothing`.
pub fn discover_all_outfits() -> Vec<PathBuf> {
    let Some(root) = find_clothing_root() else {
        return Vec::new();
    };
    let mut found = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&root) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            if let Ok(sub_entries) = std::fs::read_dir(&path) {
                for sub in sub_entries.flatten() {
                    let sp = sub.path();
                    if sp.is_dir() {
                        let layout = sp.join("model_layout.json");
                        if layout.is_file() {
                            found.push(layout);
                        }
                    }
                }
            }
        }
    }
    found.sort();
    // Place exact default 私服 first if present so startup opens with Elaina's signature casual outfit.
    if let Some(pos) = found.iter().position(|p| {
        p.parent()
            .and_then(|d| d.file_name())
            .and_then(|n| n.to_str())
            .map(|n| n.starts_with("私服_"))
            .unwrap_or(false)
    }) {
        let item = found.remove(pos);
        found.insert(0, item);
    }
    found
}

/// Discover the default `私服_cache_v3/model_layout.json` relative to CWD or executable parents.
pub fn discover_default_layout_path() -> Option<PathBuf> {
    discover_all_outfits().into_iter().next()
}

pub fn load_outfit(layout_path: &Path) -> Result<LoadedOutfit, String> {
    let cache_dir = layout_path
        .parent()
        .ok_or_else(|| format!("layout path has no parent: {}", layout_path.display()))?;
    let file = File::open(layout_path)
        .map_err(|e| format!("failed to open {}: {e}", layout_path.display()))?;
    let raw: RawMascotLayout = serde_json::from_reader(BufReader::new(file))
        .map_err(|e| format!("failed to parse {}: {e}", layout_path.display()))?;

    let mut visible_raw: Vec<RawLayer> = raw
        .layers
        .into_iter()
        .filter(|l| l.visible && l.opacity > 0.0)
        .collect();
    visible_raw.sort_by_key(|l| l.z_index);

    if let Some(ref pose_groups) = raw.pose_groups {
        let mut all_pose = HashSet::new();
        for names in pose_groups.values() {
            for n in names {
                all_pose.insert(n.as_str());
            }
        }
        let default_pose: HashSet<&str> = pose_groups
            .get("default")
            .map(|v| v.iter().map(|s| s.as_str()).collect())
            .unwrap_or_default();
        visible_raw.retain(|l| {
            !all_pose.contains(l.name.as_str()) || default_pose.contains(l.name.as_str())
        });
    }

    let face_depth = visible_raw
        .iter()
        .find(|l| {
            let low = l.name.to_lowercase();
            (low.contains("face") || low.contains("脸"))
                && l.depth.map(|d| d.is_finite()).unwrap_or(false)
        })
        .and_then(|l| l.depth)
        .unwrap_or(0.3568);

    let body_depth = visible_raw
        .iter()
        .find(|l| {
            let low = l.name.to_lowercase();
            (low.trim() == "topwear" || low.contains("topwear") || low.contains("衣"))
                && l.depth.map(|d| d.is_finite()).unwrap_or(false)
        })
        .and_then(|l| l.depth)
        .unwrap_or(0.55);

    let mut min_x = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for l in &visible_raw {
        min_x = min_x.min(l.x);
        max_x = max_x.max(l.x + l.width);
        min_y = min_y.min(l.y);
        max_y = max_y.max(l.y + l.height);
    }
    let char_w = if max_x > min_x {
        max_x - min_x
    } else {
        raw.canvas_width
    };
    let char_h = if max_y > min_y {
        max_y - min_y
    } else {
        raw.canvas_height
    };
    let bounds = CharacterBounds {
        min_x: if min_x.is_finite() { min_x } else { 0.0 },
        max_x: if max_x.is_finite() {
            max_x
        } else {
            raw.canvas_width
        },
        min_y: if min_y.is_finite() { min_y } else { 0.0 },
        max_y: if max_y.is_finite() {
            max_y
        } else {
            raw.canvas_height
        },
        width: char_w,
        height: char_h,
        center_x: (if min_x.is_finite() { min_x } else { 0.0 }) + char_w * 0.5,
        center_y: (if min_y.is_finite() { min_y } else { 0.0 }) + char_h * 0.5,
    };

    let mut layers = Vec::with_capacity(visible_raw.len());
    let mut total_texture_bytes = 0usize;
    let mut face_rect = None;
    let mut face_height = 140.0f32;

    for raw_layer in visible_raw {
        let png_path = cache_dir.join(&raw_layer.filename);
        let Ok((img_w, img_h, mut straight_rgba)) = decode_png_rgba(&png_path) else {
            continue;
        };
        if img_w == 0 || img_h == 0 {
            continue;
        }
        despeckle_isolated_stray_dots(img_w, img_h, &mut straight_rgba);
        let Some((crop_x, crop_y, crop_w, crop_h, premul_rgba)) =
            trim_and_premultiply(img_w, img_h, &straight_rgba)
        else {
            continue;
        };

        let scale_x = raw_layer.width / img_w as f32;
        let scale_y = raw_layer.height / img_h as f32;
        let trimmed_x = raw_layer.x + crop_x as f32 * scale_x;
        let trimmed_y = raw_layer.y + crop_y as f32 * scale_y;
        let trimmed_w = crop_w as f32 * scale_x;
        let trimmed_h = crop_h as f32 * scale_y;

        let mips = build_mip_chain(crop_w, crop_h, premul_rgba);
        for mip in &mips {
            total_texture_bytes += mip.rgba.len();
        }

        let flags = classify_layer(&raw_layer.name);
        if flags.is_exact_face {
            face_rect = Some([trimmed_x, trimmed_y, trimmed_w, trimmed_h]);
            face_height = trimmed_h;
        }
        let shift_depth = if flags.is_hair {
            raw_layer
                .depth
                .filter(|d| d.is_finite())
                .unwrap_or(face_depth)
        } else if flags.is_head_layer {
            face_depth
        } else {
            body_depth
        };

        layers.push(PreparedLayer {
            name: raw_layer.name,
            filename: raw_layer.filename,
            x: trimmed_x,
            y: trimmed_y,
            width: trimmed_w,
            height: trimmed_h,
            z_index: raw_layer.z_index,
            shift_depth,
            opacity: raw_layer.opacity.clamp(0.0, 1.0),
            blend_mode: BlendMode::from_raw(raw_layer.blend_mode.as_deref()),
            flags,
            mips,
        });
    }

    if layers.is_empty() {
        return Err(format!(
            "no visible PNG layers decoded from {}",
            cache_dir.display()
        ));
    }

    // Compute natural head roll from left/right eye centers (matches MascotCanvas.tsx).
    let left_eye = layers
        .iter()
        .find(|l| (l.flags.is_iris || l.flags.is_eyelash) && l.flags.is_left);
    let right_eye = layers
        .iter()
        .find(|l| (l.flags.is_iris || l.flags.is_eyelash) && !l.flags.is_left);
    let face_rest_roll = match (left_eye, right_eye) {
        (Some(l), Some(r)) => {
            let lx = l.x + l.width * 0.5;
            let ly = l.y + l.height * 0.5;
            let rx = r.x + r.width * 0.5;
            let ry = r.y + r.height * 0.5;
            let dx = lx - rx;
            if dx.abs() < 8.0 {
                0.0
            } else {
                let raw_roll = if dx > 0.0 {
                    (ly - ry).atan2(dx)
                } else {
                    (ry - ly).atan2(-dx)
                };
                raw_roll.clamp(-0.26, 0.26)
            }
        }
        _ => 0.0,
    };

    // Decode optional mouth & eye sprite variants for authentic anime lip-sync & expressions.
    let mut mouth_variants = HashMap::new();
    if let Some(ref map) = raw.mouth_variants {
        for (key, filename) in map {
            if filename.is_empty() {
                continue;
            }
            if let Some(sprite) = load_variant_sprite(cache_dir, filename) {
                for mip in &sprite.mips {
                    total_texture_bytes += mip.rgba.len();
                }
                mouth_variants.insert(key.clone(), sprite);
            }
        }
    }

    let mut eye_variants = HashMap::new();
    if let Some(ref map) = raw.eye_variants {
        for (variant, pair) in map {
            if let Some(ref f) = pair.left {
                if let Some(sprite) = load_variant_sprite(cache_dir, f) {
                    for mip in &sprite.mips {
                        total_texture_bytes += mip.rgba.len();
                    }
                    eye_variants.insert(format!("{variant}:left"), sprite);
                }
            }
            if let Some(ref f) = pair.right {
                if let Some(sprite) = load_variant_sprite(cache_dir, f) {
                    for mip in &sprite.mips {
                        total_texture_bytes += mip.rgba.len();
                    }
                    eye_variants.insert(format!("{variant}:right"), sprite);
                }
            }
        }
    }

    Ok(LoadedOutfit {
        model_name: raw.model_name,
        canvas_width: raw.canvas_width,
        canvas_height: raw.canvas_height,
        bounds,
        face_rect,
        face_height,
        face_rest_roll,
        layers,
        mouth_variants,
        eye_variants,
        total_texture_bytes,
    })
}

fn load_variant_sprite(cache_dir: &Path, filename: &str) -> Option<VariantSprite> {
    let png_path = cache_dir.join(filename);
    let (img_w, img_h, straight_rgba) = decode_png_rgba(&png_path).ok()?;
    if img_w == 0 || img_h == 0 {
        return None;
    }
    let (crop_x, crop_y, crop_w, crop_h, premul_rgba) =
        trim_and_premultiply(img_w, img_h, &straight_rgba)?;
    let mips = build_mip_chain(crop_w, crop_h, premul_rgba);
    Some(VariantSprite {
        filename: filename.to_string(),
        natural_width: img_w as f32,
        natural_height: img_h as f32,
        crop_x: crop_x as f32,
        crop_y: crop_y as f32,
        crop_w: crop_w as f32,
        crop_h: crop_h as f32,
        mips,
    })
}

fn decode_png_rgba(path: &Path) -> Result<(u32, u32, Vec<u8>), String> {
    let file = File::open(path).map_err(|e| format!("open {}: {e}", path.display()))?;
    let mut decoder = png::Decoder::new(BufReader::new(file));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder
        .read_info()
        .map_err(|e| format!("read_info {}: {e}", path.display()))?;
    let mut buf = vec![0u8; reader.output_buffer_size().unwrap_or(0)];
    let info = reader
        .next_frame(&mut buf)
        .map_err(|e| format!("next_frame {}: {e}", path.display()))?;
    let bytes = &buf[..info.buffer_size()];
    let pixel_count = (info.width * info.height) as usize;

    let rgba = match info.color_type {
        png::ColorType::Rgba => bytes.to_vec(),
        png::ColorType::Rgb => {
            let mut out = Vec::with_capacity(pixel_count * 4);
            for chunk in bytes.chunks_exact(3) {
                out.extend_from_slice(&[chunk[0], chunk[1], chunk[2], 255]);
            }
            out
        }
        png::ColorType::GrayscaleAlpha => {
            let mut out = Vec::with_capacity(pixel_count * 4);
            for chunk in bytes.chunks_exact(2) {
                out.extend_from_slice(&[chunk[0], chunk[0], chunk[0], chunk[1]]);
            }
            out
        }
        png::ColorType::Grayscale => {
            let mut out = Vec::with_capacity(pixel_count * 4);
            for &g in bytes {
                out.extend_from_slice(&[g, g, g, 255]);
            }
            out
        }
        other => return Err(format!("unsupported PNG color type {other:?}")),
    };
    Ok((info.width, info.height, rgba))
}

/// Remove tiny isolated stray brush dots floating in empty space on large layers
/// without touching small facial features or genuine hair strands.
pub fn despeckle_isolated_stray_dots(width: u32, height: u32, rgba: &mut [u8]) -> usize {
    let w = width as usize;
    let h = height as usize;
    let total = w * h;
    if total < 20_000 {
        return 0;
    }

    let mut visited = vec![0u8; total];
    let mut stack: Vec<usize> = Vec::with_capacity(1024);
    let mut components: Vec<(usize, usize, usize, usize, Vec<usize>)> = Vec::new();
    let mut largest_count = 0usize;
    let mut total_opaque = 0usize;

    for idx in 0..total {
        if visited[idx] != 0 || rgba[idx * 4 + 3] <= 4 {
            continue;
        }
        visited[idx] = 1;
        stack.clear();
        stack.push(idx);
        let mut pixels = Vec::new();
        let mut min_x = w;
        let mut max_x = 0usize;
        let mut min_y = h;
        let mut max_y = 0usize;

        while let Some(cur) = stack.pop() {
            pixels.push(cur);
            let x = cur % w;
            let y = cur / w;
            min_x = min_x.min(x);
            max_x = max_x.max(x);
            min_y = min_y.min(y);
            max_y = max_y.max(y);

            if x > 0 {
                let n = cur - 1;
                if visited[n] == 0 && rgba[n * 4 + 3] > 4 {
                    visited[n] = 1;
                    stack.push(n);
                }
            }
            if x + 1 < w {
                let n = cur + 1;
                if visited[n] == 0 && rgba[n * 4 + 3] > 4 {
                    visited[n] = 1;
                    stack.push(n);
                }
            }
            if y > 0 {
                let n = cur - w;
                if visited[n] == 0 && rgba[n * 4 + 3] > 4 {
                    visited[n] = 1;
                    stack.push(n);
                }
            }
            if y + 1 < h {
                let n = cur + w;
                if visited[n] == 0 && rgba[n * 4 + 3] > 4 {
                    visited[n] = 1;
                    stack.push(n);
                }
            }
        }

        total_opaque += pixels.len();
        largest_count = largest_count.max(pixels.len());
        components.push((min_x, min_y, max_x, max_y, pixels));
    }

    if total_opaque < 12_000 || largest_count < 8_000 || components.len() <= 1 {
        return 0;
    }

    let mut cleared = 0usize;
    let margin = 20usize;
    for (ci, (min_x, min_y, max_x, max_y, pixels)) in components.iter().enumerate() {
        let count = pixels.len();
        let bbox_w = max_x - min_x + 1;
        let bbox_h = max_y - min_y + 1;
        if count >= 450 || bbox_w > 32 || bbox_h > 32 || count * 200 >= largest_count {
            continue;
        }
        let near_other = components.iter().enumerate().any(|(oi, (ox0, oy0, ox1, oy1, op))| {
            if oi == ci || op.len() < 450 {
                return false;
            }
            !(ox1 + margin < *min_x
                || *max_x + margin < *ox0
                || oy1 + margin < *min_y
                || *max_y + margin < *oy0)
        });
        if !near_other {
            for &p in pixels {
                let i = p * 4;
                rgba[i] = 0;
                rgba[i + 1] = 0;
                rgba[i + 2] = 0;
                rgba[i + 3] = 0;
            }
            cleared += count;
        }
    }
    cleared
}

/// Crop outer alpha==0 rows/columns and convert straight RGBA8 to premultiplied RGBA8.
pub fn trim_and_premultiply(
    width: u32,
    height: u32,
    straight_rgba: &[u8],
) -> Option<(u32, u32, u32, u32, Vec<u8>)> {
    let w = width as usize;
    let h = height as usize;
    let mut min_x = w;
    let mut min_y = h;
    let mut max_x = 0usize;
    let mut max_y = 0usize;

    for y in 0..h {
        let row = y * w * 4;
        for x in 0..w {
            if straight_rgba[row + x * 4 + 3] > 0 {
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
        }
    }
    if min_x > max_x || min_y > max_y {
        return None;
    }

    let min_x = min_x.saturating_sub(1);
    let min_y = min_y.saturating_sub(1);
    let max_x = (max_x + 1).min(w - 1);
    let max_y = (max_y + 1).min(h - 1);
    let crop_w = max_x - min_x + 1;
    let crop_h = max_y - min_y + 1;

    let mut out = vec![0u8; crop_w * crop_h * 4];
    for y in 0..crop_h {
        let src_row = (min_y + y) * w * 4 + min_x * 4;
        let dst_row = y * crop_w * 4;
        for x in 0..crop_w {
            let si = src_row + x * 4;
            let di = dst_row + x * 4;
            let a = straight_rgba[si + 3] as u16;
            if a == 0 {
                continue;
            }
            out[di] = ((straight_rgba[si] as u16 * a + 127) / 255) as u8;
            out[di + 1] = ((straight_rgba[si + 1] as u16 * a + 127) / 255) as u8;
            out[di + 2] = ((straight_rgba[si + 2] as u16 * a + 127) / 255) as u8;
            out[di + 3] = a as u8;
        }
    }

    Some((min_x as u32, min_y as u32, crop_w as u32, crop_h as u32, out))
}

/// Generate a complete premultiplied RGBA8 mipmap chain using a crisp 4-tap Lanczos-2
/// separable kernel so fine anime lineart, eyelashes, and plaid patterns stay sharp when downscaled.
pub fn build_mip_chain(width: u32, height: u32, base_rgba: Vec<u8>) -> Vec<MipLevel> {
    let mut mips = vec![MipLevel {
        width,
        height,
        rgba: base_rgba,
    }];
    const K: [f32; 4] = [-0.068_965_5, 0.568_965_5, 0.568_965_5, -0.068_965_5];

    while let Some(prev) = mips.last() {
        if prev.width <= 1 && prev.height <= 1 {
            break;
        }
        let pw = prev.width as usize;
        let ph = prev.height as usize;
        let next_w = (prev.width / 2).max(1) as usize;
        let next_h = (prev.height / 2).max(1) as usize;

        let mut horiz = vec![0.0f32; next_w * ph * 4];
        for y in 0..ph {
            let src_row = y * pw * 4;
            let dst_row = y * next_w * 4;
            for x in 0..next_w {
                let base_x = (x * 2) as isize;
                let xs = [
                    (base_x - 1).clamp(0, pw as isize - 1) as usize,
                    base_x.clamp(0, pw as isize - 1) as usize,
                    (base_x + 1).clamp(0, pw as isize - 1) as usize,
                    (base_x + 2).clamp(0, pw as isize - 1) as usize,
                ];
                let di = dst_row + x * 4;
                let mut acc = [0.0f32; 4];
                for (tap, &sx) in xs.iter().enumerate() {
                    let w = K[tap];
                    let si = src_row + sx * 4;
                    acc[0] += prev.rgba[si] as f32 * w;
                    acc[1] += prev.rgba[si + 1] as f32 * w;
                    acc[2] += prev.rgba[si + 2] as f32 * w;
                    acc[3] += prev.rgba[si + 3] as f32 * w;
                }
                horiz[di..di + 4].copy_from_slice(&acc);
            }
        }

        let mut next = vec![0u8; next_w * next_h * 4];
        for y in 0..next_h {
            let base_y = (y * 2) as isize;
            let ys = [
                (base_y - 1).clamp(0, ph as isize - 1) as usize,
                base_y.clamp(0, ph as isize - 1) as usize,
                (base_y + 1).clamp(0, ph as isize - 1) as usize,
                (base_y + 2).clamp(0, ph as isize - 1) as usize,
            ];
            let dst_row = y * next_w * 4;
            for x in 0..next_w {
                let mut acc = [0.0f32; 4];
                for (tap, &sy) in ys.iter().enumerate() {
                    let w = K[tap];
                    let si = (sy * next_w + x) * 4;
                    acc[0] += horiz[si] * w;
                    acc[1] += horiz[si + 1] * w;
                    acc[2] += horiz[si + 2] * w;
                    acc[3] += horiz[si + 3] * w;
                }
                let a = acc[3].clamp(0.0, 255.0);
                let di = dst_row + x * 4;
                next[di] = acc[0].clamp(0.0, a).round() as u8;
                next[di + 1] = acc[1].clamp(0.0, a).round() as u8;
                next[di + 2] = acc[2].clamp(0.0, a).round() as u8;
                next[di + 3] = a.round() as u8;
            }
        }

        mips.push(MipLevel {
            width: next_w as u32,
            height: next_h as u32,
            rgba: next,
        });
    }
    mips
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trim_and_premultiply_removes_transparent_margins_and_premultiplies_alpha() {
        let mut img = vec![0u8; 6 * 6 * 4];
        let idx = (3 * 6 + 3) * 4;
        img[idx..idx + 4].copy_from_slice(&[200, 100, 50, 128]);
        let (cx, cy, cw, ch, premul) = trim_and_premultiply(6, 6, &img).expect("trimmed");
        assert_eq!((cx, cy, cw, ch), (2, 2, 3, 3));
        let ci = (3 + 1) * 4;
        assert_eq!(premul[ci + 3], 128);
        assert!((premul[ci] as i32 - 100).abs() <= 1);
        assert!((premul[ci + 1] as i32 - 50).abs() <= 1);
    }

    #[test]
    fn mip_chain_reaches_1x1() {
        let base = vec![255u8; 8 * 4 * 4];
        let mips = build_mip_chain(8, 4, base);
        assert_eq!(mips.len(), 4);
        assert_eq!((mips[0].width, mips[0].height), (8, 4));
        assert_eq!((mips[3].width, mips[3].height), (1, 1));
    }

    #[test]
    fn despeckle_removes_isolated_stray_dot_while_preserving_main_body() {
        let (w, h) = (200u32, 200u32);
        let mut rgba = vec![0u8; (w * h * 4) as usize];
        for y in 60..180 {
            for x in 60..180 {
                let i = (y * w as usize + x) * 4;
                rgba[i..i + 4].copy_from_slice(&[200, 200, 200, 255]);
            }
        }
        for y in 5..13 {
            for x in 5..13 {
                let i = (y * w as usize + x) * 4;
                rgba[i..i + 4].copy_from_slice(&[84, 84, 226, 200]);
            }
        }
        let removed = despeckle_isolated_stray_dots(w, h, &mut rgba);
        assert_eq!(removed, 64);
        assert_eq!(rgba[(8 * w as usize + 8) * 4 + 3], 0);
        assert_eq!(rgba[(100 * w as usize + 100) * 4 + 3], 255);
    }

    #[test]
    fn discovers_outfits_and_loads_mouth_variants_when_present() {
        let outfits = discover_all_outfits();
        if let Some(first) = outfits.first() {
            let outfit = load_outfit(first).expect("default outfit should load");
            assert!(outfit.layers.len() >= 15);
            assert!(outfit.total_texture_bytes > 0);
            assert!(outfit.face_rect.is_some());
            assert!(
                !outfit.mouth_variants.is_empty(),
                "expected mouth_variants sprites in outfit cache"
            );
        }
    }
}
