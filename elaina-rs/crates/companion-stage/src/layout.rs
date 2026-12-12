use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Deserialize)]
pub struct AvatarManifest {
    pub id: String,
    pub name: String,
    pub display_name: String,
    #[serde(default)]
    pub order: i32,
    pub backend: String,
    pub canvas: CanvasSize,
    pub preview: String,
    pub rig: RawRig,
    #[serde(default)]
    pub variants: RawVariants,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CanvasSize {
    pub width: f32,
    pub height: f32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RawRig {
    pub bones: Vec<RawBone>,
    pub layers: Vec<RawLayer>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BoneKind {
    Root,
    Torso,
    Waist,
    Neck,
    Head,
    ArmLeft,
    ArmRight,
    ForearmLeft,
    ForearmRight,
    Prop,
    Accessory,
    Custom,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RawBone {
    pub id: String,
    pub parent: Option<String>,
    pub pivot: [f32; 2],
    pub kind: BoneKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LayerRole {
    Face,
    Eyebrow,
    Eyelash,
    Eyewhite,
    Iris,
    IrisHighlight,
    Nose,
    Mouth,
    Blush,
    Ear,
    FrontHair,
    BackHair,
    Headwear,
    Neck,
    Torso,
    Topwear,
    Cloak,
    Sleeve,
    Arm,
    Skirt,
    Leg,
    Footwear,
    Prop,
    Accessory,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LayerSide {
    Left,
    Right,
    Center,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HitZoneKind {
    Head,
    Cheek,
    Chest,
    Skirt,
    Thigh,
    Hand,
    Foot,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SoftChannel {
    HairFront,
    HairBack,
    Skirt,
    Cloak,
    Sleeve,
    Ribbon,
    Headwear,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum DeformerSpec {
    None,
    SoftStrip {
        channel: SoftChannel,
        pin_top_v: f32,
        sway_gain: f32,
        flutter_gain: f32,
    },
    CageMesh {
        grid_cols: u16,
        grid_rows: u16,
        #[serde(default)]
        control_weights: Vec<f32>,
    },
}

impl Default for DeformerSpec {
    fn default() -> Self {
        Self::None
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct RawLayer {
    pub id: String,
    pub filename: String,
    pub rect: [f32; 4],
    pub z_index: i32,
    pub depth: f32,
    #[serde(default = "default_true")]
    pub visible: bool,
    #[serde(default = "default_one")]
    pub opacity: f32,
    #[serde(default)]
    pub blend_mode: Option<String>,
    pub role: LayerRole,
    pub side: LayerSide,
    pub bone: String,
    pub hit_zone: HitZoneKind,
    #[serde(default)]
    pub deformer: DeformerSpec,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EyeVariantMode {
    #[default]
    Composite,
    IrisOnly,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RawEyeVariantPair {
    pub left: String,
    pub right: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RawEyeVariants {
    #[serde(default)]
    pub mode: EyeVariantMode,
    #[serde(default)]
    pub presets: HashMap<String, RawEyeVariantPair>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RawBlushVariant {
    pub layer_id: String,
    #[serde(default = "default_blush_opacity")]
    pub max_opacity: f32,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct RawVariants {
    #[serde(default)]
    pub mouth: Option<HashMap<String, String>>,
    #[serde(default)]
    pub eye: Option<RawEyeVariants>,
    #[serde(default)]
    pub blush: Option<RawBlushVariant>,
    #[serde(default)]
    pub pose_groups: Option<HashMap<String, Vec<String>>>,
}

fn default_true() -> bool {
    true
}

fn default_one() -> f32 {
    1.0
}

fn default_blush_opacity() -> f32 {
    0.9
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RigBone {
    pub id: String,
    pub parent_idx: Option<usize>,
    pub pivot: [f32; 2],
    pub kind: BoneKind,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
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

impl LayerFlags {
    pub fn from_rig(role: LayerRole, side: LayerSide, deformer: &DeformerSpec) -> Self {
        let is_front_hair = role == LayerRole::FrontHair;
        let is_back_hair = role == LayerRole::BackHair;
        let is_hair = is_front_hair || is_back_hair;
        let is_headwear = role == LayerRole::Headwear;
        let is_ear = role == LayerRole::Ear;
        let is_mouth = role == LayerRole::Mouth;
        let is_eyebrow = role == LayerRole::Eyebrow;
        let is_iris = matches!(role, LayerRole::Iris | LayerRole::IrisHighlight);
        let is_eye_white = role == LayerRole::Eyewhite;
        let is_eyelash = role == LayerRole::Eyelash;
        let is_eye = is_iris || is_eye_white || is_eyelash;
        let is_exact_face = role == LayerRole::Face;
        let is_face_feature = is_eye
            || is_eyebrow
            || matches!(role, LayerRole::Nose | LayerRole::Mouth | LayerRole::Blush);
        let is_head_layer = is_hair || is_headwear || is_ear || is_exact_face || is_face_feature;
        let is_lower_body = matches!(role, LayerRole::Leg | LayerRole::Footwear);
        let is_arm = matches!(role, LayerRole::Arm | LayerRole::Sleeve);
        let is_skirt = role == LayerRole::Skirt;
        let is_object = role == LayerRole::Prop;
        let is_body = !is_head_layer;
        let use_soft_mesh = matches!(deformer, DeformerSpec::SoftStrip { .. });

        Self {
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
            is_head_layer,
            is_mouth,
            is_eyebrow,
            is_iris,
            is_eye_white,
            is_eyelash,
            is_eye,
            is_left: side == LayerSide::Left,
            is_exact_face,
            use_soft_mesh,
        }
    }
}

#[derive(Debug, Clone)]
pub struct PreparedLayer {
    pub id: String,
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
    pub role: LayerRole,
    pub side: LayerSide,
    pub bone_idx: usize,
    pub hit_zone: HitZoneKind,
    pub deformer: DeformerSpec,
    pub visible_by_default: bool,
    pub is_blush_variant: bool,
    pub flags: LayerFlags,
    pub mips: Vec<MipLevel>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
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
    pub avatar_id: String,
    pub model_name: String,
    pub canvas_width: f32,
    pub canvas_height: f32,
    pub bounds: CharacterBounds,
    pub face_rect: Option<[f32; 4]>,
    pub face_height: f32,
    pub face_rest_roll: f32,
    /// Topologically sorted parent-before-child skeleton bones.
    pub bones: Vec<RigBone>,
    pub layers: Vec<PreparedLayer>,
    /// Keyed by canonical mouth key (`"closed"`, `"a"`, `"i"`, `"u"`, `"e"`, `"o"`, `"smile"`, `"pout"`).
    pub mouth_variants: HashMap<String, VariantSprite>,
    pub eye_variant_mode: EyeVariantMode,
    /// Keyed by `"{variant}:{side}"`, e.g. `"jitome:left"`, `"starry:right"`.
    pub eye_variants: HashMap<String, VariantSprite>,
    pub blush_max_opacity: f32,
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

fn build_sorted_bones(raw_bones: &[RawBone]) -> Result<(Vec<RigBone>, HashMap<String, usize>), String> {
    let mut by_id: HashMap<&str, &RawBone> = HashMap::with_capacity(raw_bones.len());
    for bone in raw_bones {
        if by_id.insert(bone.id.as_str(), bone).is_some() {
            return Err(format!("duplicate bone id '{}'", bone.id));
        }
    }

    let mut ordered: Vec<RigBone> = Vec::with_capacity(raw_bones.len());
    let mut idx_map: HashMap<String, usize> = HashMap::with_capacity(raw_bones.len());
    let mut pending: Vec<&RawBone> = raw_bones.iter().collect();

    while !pending.is_empty() {
        let before = pending.len();
        let mut next_pending = Vec::new();
        for bone in pending {
            match bone.parent.as_deref() {
                None => {
                    let idx = ordered.len();
                    idx_map.insert(bone.id.clone(), idx);
                    ordered.push(RigBone {
                        id: bone.id.clone(),
                        parent_idx: None,
                        pivot: bone.pivot,
                        kind: bone.kind,
                    });
                }
                Some(parent_id) => {
                    if let Some(&parent_idx) = idx_map.get(parent_id) {
                        let idx = ordered.len();
                        idx_map.insert(bone.id.clone(), idx);
                        ordered.push(RigBone {
                            id: bone.id.clone(),
                            parent_idx: Some(parent_idx),
                            pivot: bone.pivot,
                            kind: bone.kind,
                        });
                    } else if !by_id.contains_key(parent_id) {
                        return Err(format!(
                            "bone '{}' references missing parent '{}'",
                            bone.id, parent_id
                        ));
                    } else {
                        next_pending.push(bone);
                    }
                }
            }
        }
        if next_pending.len() == before {
            return Err("cycle detected in rig.bones hierarchy".to_string());
        }
        pending = next_pending;
    }

    Ok((ordered, idx_map))
}

fn find_avatars_root() -> Option<PathBuf> {
    let candidates = [
        PathBuf::from("Characters/Elaina/Avatars"),
        PathBuf::from("../Characters/Elaina/Avatars"),
        PathBuf::from("../../Characters/Elaina/Avatars"),
        PathBuf::from("../../../Characters/Elaina/Avatars"),
    ];
    for c in &candidates {
        if c.is_dir() {
            return Some(c.clone());
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        let mut dir = exe.parent();
        while let Some(d) = dir {
            let candidate = d.join("Characters/Elaina/Avatars");
            if candidate.is_dir() {
                return Some(candidate);
            }
            dir = d.parent();
        }
    }
    None
}

/// Discover all avatar `manifest.json` files under `Characters/Elaina/Avatars`, ordered by `order` then `id`.
pub fn discover_all_outfits() -> Vec<PathBuf> {
    let Some(root) = find_avatars_root() else {
        return Vec::new();
    };
    let mut found: Vec<(i32, String, PathBuf)> = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&root) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let manifest = path.join("manifest.json");
            if !manifest.is_file() {
                continue;
            }
            let (order, id) = File::open(&manifest)
                .ok()
                .and_then(|f| serde_json::from_reader::<_, serde_json::Value>(BufReader::new(f)).ok())
                .map(|v| {
                    let ord = v.get("order").and_then(|o| o.as_i64()).unwrap_or(999) as i32;
                    let id = v
                        .get("id")
                        .and_then(|s| s.as_str())
                        .unwrap_or_default()
                        .to_string();
                    (ord, id)
                })
                .unwrap_or((999, String::new()));
            found.push((order, id, manifest));
        }
    }
    found.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    found.into_iter().map(|(_, _, p)| p).collect()
}

/// Discover the default avatar `manifest.json` relative to CWD or executable parents.
pub fn discover_default_layout_path() -> Option<PathBuf> {
    discover_all_outfits().into_iter().next()
}

const OUTFIT_CACHE_FILE: &str = ".elaina_stage_cache_v1.bin";
const OUTFIT_CACHE_MAGIC: &[u8; 8] = b"ELSTG001";

#[derive(Serialize, Deserialize)]
struct CachedLayerMeta {
    id: String,
    name: String,
    filename: String,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    z_index: i32,
    shift_depth: f32,
    opacity: f32,
    blend_mode: BlendMode,
    role: LayerRole,
    side: LayerSide,
    bone_idx: usize,
    hit_zone: HitZoneKind,
    deformer: DeformerSpec,
    visible_by_default: bool,
    is_blush_variant: bool,
    flags: LayerFlags,
    mip_count: u32,
}

#[derive(Serialize, Deserialize)]
struct CachedVariantMeta {
    key: String,
    filename: String,
    natural_width: f32,
    natural_height: f32,
    crop_x: f32,
    crop_y: f32,
    crop_w: f32,
    crop_h: f32,
    mip_count: u32,
}

#[derive(Serialize, Deserialize)]
struct CachedOutfitMeta {
    avatar_id: String,
    model_name: String,
    canvas_width: f32,
    canvas_height: f32,
    bounds: CharacterBounds,
    face_rect: Option<[f32; 4]>,
    face_height: f32,
    face_rest_roll: f32,
    bones: Vec<RigBone>,
    layers: Vec<CachedLayerMeta>,
    mouth_variants: Vec<CachedVariantMeta>,
    eye_variant_mode: EyeVariantMode,
    eye_variants: Vec<CachedVariantMeta>,
    blush_max_opacity: f32,
    total_texture_bytes: usize,
}

fn fnv1a_update(mut hash: u64, bytes: &[u8]) -> u64 {
    for &b in bytes {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

fn compute_outfit_fingerprint(
    avatar_dir: &Path,
    manifest_bytes: &[u8],
    active_raw: &[RawLayer],
    raw_variants: &RawVariants,
) -> u64 {
    let mut h = fnv1a_update(0xcbf2_9ce4_8422_2325, manifest_bytes);
    let mut filenames: Vec<&str> = active_raw.iter().map(|l| l.filename.as_str()).collect();
    if let Some(ref map) = raw_variants.mouth {
        for f in map.values() {
            if !f.is_empty() {
                filenames.push(f.as_str());
            }
        }
    }
    if let Some(ref eye) = raw_variants.eye {
        for pair in eye.presets.values() {
            if !pair.left.is_empty() {
                filenames.push(pair.left.as_str());
            }
            if !pair.right.is_empty() {
                filenames.push(pair.right.as_str());
            }
        }
    }
    filenames.sort_unstable();
    filenames.dedup();
    for name in filenames {
        h = fnv1a_update(h, name.as_bytes());
        if let Ok(meta) = std::fs::metadata(avatar_dir.join(name)) {
            h = fnv1a_update(h, &meta.len().to_le_bytes());
            if let Ok(modified) = meta.modified() {
                if let Ok(dur) = modified.duration_since(std::time::UNIX_EPOCH) {
                    h = fnv1a_update(h, &dur.as_secs().to_le_bytes());
                    h = fnv1a_update(h, &dur.subsec_nanos().to_le_bytes());
                }
            }
        }
    }
    h
}

fn read_u32_le<R: Read>(r: &mut R) -> Option<u32> {
    let mut buf = [0u8; 4];
    r.read_exact(&mut buf).ok()?;
    Some(u32::from_le_bytes(buf))
}

fn read_u64_le<R: Read>(r: &mut R) -> Option<u64> {
    let mut buf = [0u8; 8];
    r.read_exact(&mut buf).ok()?;
    Some(u64::from_le_bytes(buf))
}

fn read_mips_binary<R: Read>(r: &mut R, count: u32) -> Option<Vec<MipLevel>> {
    let mut mips = Vec::with_capacity(count as usize);
    for _ in 0..count {
        let width = read_u32_le(r)?;
        let height = read_u32_le(r)?;
        let len = read_u32_le(r)? as usize;
        if len != (width as usize).saturating_mul(height as usize).saturating_mul(4) {
            return None;
        }
        let mut rgba = vec![0u8; len];
        r.read_exact(&mut rgba).ok()?;
        mips.push(MipLevel { width, height, rgba });
    }
    Some(mips)
}

fn try_load_outfit_binary_cache(avatar_dir: &Path, expected_fingerprint: u64) -> Option<LoadedOutfit> {
    let cache_path = avatar_dir.join(OUTFIT_CACHE_FILE);
    let file = File::open(&cache_path).ok()?;
    let mut r = BufReader::with_capacity(256 * 1024, file);
    let mut magic = [0u8; 8];
    r.read_exact(&mut magic).ok()?;
    if &magic != OUTFIT_CACHE_MAGIC {
        return None;
    }
    let stored_fp = read_u64_le(&mut r)?;
    if stored_fp != expected_fingerprint {
        return None;
    }
    let meta_len = read_u32_le(&mut r)? as usize;
    if meta_len == 0 || meta_len > 16 * 1024 * 1024 {
        return None;
    }
    let mut meta_bytes = vec![0u8; meta_len];
    r.read_exact(&mut meta_bytes).ok()?;
    let meta: CachedOutfitMeta = serde_json::from_slice(&meta_bytes).ok()?;

    let mut layers = Vec::with_capacity(meta.layers.len());
    for lm in meta.layers {
        let mips = read_mips_binary(&mut r, lm.mip_count)?;
        layers.push(PreparedLayer {
            id: lm.id,
            name: lm.name,
            filename: lm.filename,
            x: lm.x,
            y: lm.y,
            width: lm.width,
            height: lm.height,
            z_index: lm.z_index,
            shift_depth: lm.shift_depth,
            opacity: lm.opacity,
            blend_mode: lm.blend_mode,
            role: lm.role,
            side: lm.side,
            bone_idx: lm.bone_idx,
            hit_zone: lm.hit_zone,
            deformer: lm.deformer,
            visible_by_default: lm.visible_by_default,
            is_blush_variant: lm.is_blush_variant,
            flags: lm.flags,
            mips,
        });
    }

    let mut mouth_variants = HashMap::with_capacity(meta.mouth_variants.len());
    for vm in meta.mouth_variants {
        let mips = read_mips_binary(&mut r, vm.mip_count)?;
        mouth_variants.insert(
            vm.key,
            VariantSprite {
                filename: vm.filename,
                natural_width: vm.natural_width,
                natural_height: vm.natural_height,
                crop_x: vm.crop_x,
                crop_y: vm.crop_y,
                crop_w: vm.crop_w,
                crop_h: vm.crop_h,
                mips,
            },
        );
    }

    let mut eye_variants = HashMap::with_capacity(meta.eye_variants.len());
    for vm in meta.eye_variants {
        let mips = read_mips_binary(&mut r, vm.mip_count)?;
        eye_variants.insert(
            vm.key,
            VariantSprite {
                filename: vm.filename,
                natural_width: vm.natural_width,
                natural_height: vm.natural_height,
                crop_x: vm.crop_x,
                crop_y: vm.crop_y,
                crop_w: vm.crop_w,
                crop_h: vm.crop_h,
                mips,
            },
        );
    }

    Some(LoadedOutfit {
        avatar_id: meta.avatar_id,
        model_name: meta.model_name,
        canvas_width: meta.canvas_width,
        canvas_height: meta.canvas_height,
        bounds: meta.bounds,
        face_rect: meta.face_rect,
        face_height: meta.face_height,
        face_rest_roll: meta.face_rest_roll,
        bones: meta.bones,
        layers,
        mouth_variants,
        eye_variant_mode: meta.eye_variant_mode,
        eye_variants,
        blush_max_opacity: meta.blush_max_opacity,
        total_texture_bytes: meta.total_texture_bytes,
    })
}

fn write_mips_binary<W: Write>(w: &mut W, mips: &[MipLevel]) -> std::io::Result<()> {
    for mip in mips {
        w.write_all(&mip.width.to_le_bytes())?;
        w.write_all(&mip.height.to_le_bytes())?;
        w.write_all(&(mip.rgba.len() as u32).to_le_bytes())?;
        w.write_all(&mip.rgba)?;
    }
    Ok(())
}

fn save_outfit_binary_cache(avatar_dir: &Path, fingerprint: u64, outfit: &LoadedOutfit) {
    let mut mouth_keys: Vec<&String> = outfit.mouth_variants.keys().collect();
    mouth_keys.sort();
    let mut eye_keys: Vec<&String> = outfit.eye_variants.keys().collect();
    eye_keys.sort();

    let meta = CachedOutfitMeta {
        avatar_id: outfit.avatar_id.clone(),
        model_name: outfit.model_name.clone(),
        canvas_width: outfit.canvas_width,
        canvas_height: outfit.canvas_height,
        bounds: outfit.bounds.clone(),
        face_rect: outfit.face_rect,
        face_height: outfit.face_height,
        face_rest_roll: outfit.face_rest_roll,
        bones: outfit.bones.clone(),
        layers: outfit
            .layers
            .iter()
            .map(|l| CachedLayerMeta {
                id: l.id.clone(),
                name: l.name.clone(),
                filename: l.filename.clone(),
                x: l.x,
                y: l.y,
                width: l.width,
                height: l.height,
                z_index: l.z_index,
                shift_depth: l.shift_depth,
                opacity: l.opacity,
                blend_mode: l.blend_mode,
                role: l.role,
                side: l.side,
                bone_idx: l.bone_idx,
                hit_zone: l.hit_zone,
                deformer: l.deformer.clone(),
                visible_by_default: l.visible_by_default,
                is_blush_variant: l.is_blush_variant,
                flags: l.flags.clone(),
                mip_count: l.mips.len() as u32,
            })
            .collect(),
        mouth_variants: mouth_keys
            .iter()
            .filter_map(|k| {
                let s = outfit.mouth_variants.get(*k)?;
                Some(CachedVariantMeta {
                    key: (*k).clone(),
                    filename: s.filename.clone(),
                    natural_width: s.natural_width,
                    natural_height: s.natural_height,
                    crop_x: s.crop_x,
                    crop_y: s.crop_y,
                    crop_w: s.crop_w,
                    crop_h: s.crop_h,
                    mip_count: s.mips.len() as u32,
                })
            })
            .collect(),
        eye_variant_mode: outfit.eye_variant_mode,
        eye_variants: eye_keys
            .iter()
            .filter_map(|k| {
                let s = outfit.eye_variants.get(*k)?;
                Some(CachedVariantMeta {
                    key: (*k).clone(),
                    filename: s.filename.clone(),
                    natural_width: s.natural_width,
                    natural_height: s.natural_height,
                    crop_x: s.crop_x,
                    crop_y: s.crop_y,
                    crop_w: s.crop_w,
                    crop_h: s.crop_h,
                    mip_count: s.mips.len() as u32,
                })
            })
            .collect(),
        blush_max_opacity: outfit.blush_max_opacity,
        total_texture_bytes: outfit.total_texture_bytes,
    };

    let Ok(meta_bytes) = serde_json::to_vec(&meta) else {
        return;
    };
    let final_path = avatar_dir.join(OUTFIT_CACHE_FILE);
    let tmp_path = avatar_dir.join(format!("{OUTFIT_CACHE_FILE}.tmp"));
    let write_res = (|| -> std::io::Result<()> {
        let file = File::create(&tmp_path)?;
        let mut w = BufWriter::with_capacity(256 * 1024, file);
        w.write_all(OUTFIT_CACHE_MAGIC)?;
        w.write_all(&fingerprint.to_le_bytes())?;
        w.write_all(&(meta_bytes.len() as u32).to_le_bytes())?;
        w.write_all(&meta_bytes)?;
        for layer in &outfit.layers {
            write_mips_binary(&mut w, &layer.mips)?;
        }
        for k in &mouth_keys {
            if let Some(s) = outfit.mouth_variants.get(*k) {
                write_mips_binary(&mut w, &s.mips)?;
            }
        }
        for k in &eye_keys {
            if let Some(s) = outfit.eye_variants.get(*k) {
                write_mips_binary(&mut w, &s.mips)?;
            }
        }
        w.flush()?;
        Ok(())
    })();

    if write_res.is_ok() {
        let _ = std::fs::rename(&tmp_path, &final_path);
    } else {
        let _ = std::fs::remove_file(&tmp_path);
    }
}

pub fn load_outfit(manifest_path: &Path) -> Result<LoadedOutfit, String> {
    let avatar_dir = manifest_path
        .parent()
        .ok_or_else(|| format!("manifest path has no parent: {}", manifest_path.display()))?;
    let manifest_bytes = std::fs::read(manifest_path)
        .map_err(|e| format!("failed to open {}: {e}", manifest_path.display()))?;
    let raw: AvatarManifest = serde_json::from_slice(&manifest_bytes)
        .map_err(|e| format!("failed to parse avatar manifest {}: {e}", manifest_path.display()))?;

    if raw.backend != "layered_2d" {
        return Err(format!(
            "avatar '{}' uses backend '{}' which is not handled by layered_2d renderer",
            raw.id, raw.backend
        ));
    }

    let (bones, bone_index_by_id) = build_sorted_bones(&raw.rig.bones)?;
    let blush_layer_id = raw.variants.blush.as_ref().map(|b| b.layer_id.clone());
    let blush_max_opacity = raw
        .variants
        .blush
        .as_ref()
        .map(|b| b.max_opacity.clamp(0.0, 1.0))
        .unwrap_or(0.9);

    let mut active_raw: Vec<RawLayer> = raw
        .rig
        .layers
        .into_iter()
        .filter(|l| {
            let is_blush_target = blush_layer_id.as_deref() == Some(l.id.as_str());
            (l.visible && l.opacity > 0.0) || is_blush_target
        })
        .collect();
    active_raw.sort_by_key(|l| l.z_index);

    if let Some(ref pose_groups) = raw.variants.pose_groups {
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
        active_raw.retain(|l| !all_pose.contains(l.id.as_str()) || default_pose.contains(l.id.as_str()));
    }

    // Fast path: load preprocessed premultiplied mipmaps directly from binary cache when valid.
    let fingerprint =
        compute_outfit_fingerprint(avatar_dir, &manifest_bytes, &active_raw, &raw.variants);
    if let Some(cached) = try_load_outfit_binary_cache(avatar_dir, fingerprint) {
        return Ok(cached);
    }

    let face_depth = active_raw
        .iter()
        .find(|l| l.role == LayerRole::Face && l.depth.is_finite())
        .map(|l| l.depth)
        .unwrap_or(0.3568);

    let body_depth = active_raw
        .iter()
        .find(|l| {
            matches!(l.role, LayerRole::Topwear | LayerRole::Cloak | LayerRole::Torso)
                && l.depth.is_finite()
        })
        .map(|l| l.depth)
        .unwrap_or(0.55);

    let mut min_x = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for l in active_raw.iter().filter(|l| l.visible) {
        min_x = min_x.min(l.rect[0]);
        max_x = max_x.max(l.rect[0] + l.rect[2]);
        min_y = min_y.min(l.rect[1]);
        max_y = max_y.max(l.rect[1] + l.rect[3]);
    }
    let char_w = if max_x > min_x { max_x - min_x } else { raw.canvas.width };
    let char_h = if max_y > min_y { max_y - min_y } else { raw.canvas.height };
    let bounds = CharacterBounds {
        min_x: if min_x.is_finite() { min_x } else { 0.0 },
        max_x: if max_x.is_finite() { max_x } else { raw.canvas.width },
        min_y: if min_y.is_finite() { min_y } else { 0.0 },
        max_y: if max_y.is_finite() { max_y } else { raw.canvas.height },
        width: char_w,
        height: char_h,
        center_x: (if min_x.is_finite() { min_x } else { 0.0 }) + char_w * 0.5,
        center_y: (if min_y.is_finite() { min_y } else { 0.0 }) + char_h * 0.5,
    };

    // Validate bone bindings upfront before parallel decode.
    let mut layer_jobs: Vec<(usize, RawLayer, usize)> = Vec::with_capacity(active_raw.len());
    for (idx, raw_layer) in active_raw.into_iter().enumerate() {
        let &bone_idx = bone_index_by_id.get(&raw_layer.bone).ok_or_else(|| {
            format!(
                "layer '{}' binds unknown bone '{}' in {}",
                raw_layer.id,
                raw_layer.bone,
                manifest_path.display()
            )
        })?;
        layer_jobs.push((idx, raw_layer, bone_idx));
    }

    let worker_count = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .clamp(1, 8)
        .min(layer_jobs.len().max(1));
    let chunk_size = (layer_jobs.len() + worker_count - 1) / worker_count;

    let mut decoded_layers: Vec<(usize, PreparedLayer)> = std::thread::scope(|scope| {
        let mut handles = Vec::with_capacity(worker_count);
        for chunk in layer_jobs.chunks(chunk_size.max(1)) {
            let blush_id_ref = blush_layer_id.as_deref();
            handles.push(scope.spawn(move || {
                let mut local = Vec::with_capacity(chunk.len());
                for (orig_idx, raw_layer, bone_idx) in chunk {
                    let png_path = avatar_dir.join(&raw_layer.filename);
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

                    let [rx, ry, rw, rh] = raw_layer.rect;
                    let scale_x = rw / img_w as f32;
                    let scale_y = rh / img_h as f32;
                    let trimmed_x = rx + crop_x as f32 * scale_x;
                    let trimmed_y = ry + crop_y as f32 * scale_y;
                    let trimmed_w = crop_w as f32 * scale_x;
                    let trimmed_h = crop_h as f32 * scale_y;

                    let mips = build_mip_chain(crop_w, crop_h, premul_rgba);
                    let flags =
                        LayerFlags::from_rig(raw_layer.role, raw_layer.side, &raw_layer.deformer);
                    let shift_depth = if flags.is_hair {
                        if raw_layer.depth.is_finite() {
                            raw_layer.depth
                        } else {
                            face_depth
                        }
                    } else if flags.is_head_layer {
                        face_depth
                    } else {
                        body_depth
                    };
                    let is_blush_variant = blush_id_ref == Some(raw_layer.id.as_str());
                    local.push((
                        *orig_idx,
                        PreparedLayer {
                            id: raw_layer.id.clone(),
                            name: raw_layer.id.clone(),
                            filename: raw_layer.filename.clone(),
                            x: trimmed_x,
                            y: trimmed_y,
                            width: trimmed_w,
                            height: trimmed_h,
                            z_index: raw_layer.z_index,
                            shift_depth,
                            opacity: raw_layer.opacity.clamp(0.0, 1.0),
                            blend_mode: BlendMode::from_raw(raw_layer.blend_mode.as_deref()),
                            role: raw_layer.role,
                            side: raw_layer.side,
                            bone_idx: *bone_idx,
                            hit_zone: raw_layer.hit_zone,
                            deformer: raw_layer.deformer.clone(),
                            visible_by_default: raw_layer.visible,
                            is_blush_variant,
                            flags,
                            mips,
                        },
                    ));
                }
                local
            }));
        }
        let mut all = Vec::with_capacity(layer_jobs.len());
        for h in handles {
            if let Ok(part) = h.join() {
                all.extend(part);
            }
        }
        all
    });
    decoded_layers.sort_by_key(|(idx, _)| *idx);

    let mut layers = Vec::with_capacity(decoded_layers.len());
    let mut total_texture_bytes = 0usize;
    let mut face_rect = None;
    let mut face_height = 140.0f32;
    for (_, layer) in decoded_layers {
        for mip in &layer.mips {
            total_texture_bytes += mip.rgba.len();
        }
        if layer.flags.is_exact_face {
            face_rect = Some([layer.x, layer.y, layer.width, layer.height]);
            face_height = layer.height;
        }
        layers.push(layer);
    }

    if layers.is_empty() {
        return Err(format!(
            "no visible PNG layers decoded from {}",
            avatar_dir.display()
        ));
    }

    let left_eye = layers
        .iter()
        .find(|l| (l.flags.is_iris || l.flags.is_eyelash) && l.side == LayerSide::Left);
    let right_eye = layers
        .iter()
        .find(|l| (l.flags.is_iris || l.flags.is_eyelash) && l.side == LayerSide::Right);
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

    // Decode mouth + eye variant sprites in parallel as well.
    let mut variant_jobs: Vec<(bool, String, String)> = Vec::new();
    if let Some(ref map) = raw.variants.mouth {
        for (key, filename) in map {
            if !filename.is_empty() {
                variant_jobs.push((true, key.clone(), filename.clone()));
            }
        }
    }
    let mut eye_variant_mode = EyeVariantMode::Composite;
    if let Some(ref eye_cfg) = raw.variants.eye {
        eye_variant_mode = eye_cfg.mode;
        for (variant, pair) in &eye_cfg.presets {
            if !pair.left.is_empty() {
                variant_jobs.push((false, format!("{variant}:left"), pair.left.clone()));
            }
            if !pair.right.is_empty() {
                variant_jobs.push((false, format!("{variant}:right"), pair.right.clone()));
            }
        }
    }

    let mut mouth_variants = HashMap::new();
    let mut eye_variants = HashMap::new();
    if !variant_jobs.is_empty() {
        let vw = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4)
            .clamp(1, 8)
            .min(variant_jobs.len());
        let vchunk = (variant_jobs.len() + vw - 1) / vw;
        let decoded_variants: Vec<(bool, String, VariantSprite)> = std::thread::scope(|scope| {
            let mut handles = Vec::with_capacity(vw);
            for chunk in variant_jobs.chunks(vchunk.max(1)) {
                handles.push(scope.spawn(move || {
                    let mut out = Vec::with_capacity(chunk.len());
                    for (is_mouth, key, filename) in chunk {
                        if let Some(sprite) = load_variant_sprite(avatar_dir, filename) {
                            out.push((*is_mouth, key.clone(), sprite));
                        }
                    }
                    out
                }));
            }
            let mut all = Vec::with_capacity(variant_jobs.len());
            for h in handles {
                if let Ok(part) = h.join() {
                    all.extend(part);
                }
            }
            all
        });
        for (is_mouth, key, sprite) in decoded_variants {
            for mip in &sprite.mips {
                total_texture_bytes += mip.rgba.len();
            }
            if is_mouth {
                mouth_variants.insert(key, sprite);
            } else {
                eye_variants.insert(key, sprite);
            }
        }
    }

    let loaded = LoadedOutfit {
        avatar_id: raw.id,
        model_name: raw.display_name,
        canvas_width: raw.canvas.width,
        canvas_height: raw.canvas.height,
        bounds,
        face_rect,
        face_height,
        face_rest_roll,
        bones,
        layers,
        mouth_variants,
        eye_variant_mode,
        eye_variants,
        blush_max_opacity,
        total_texture_bytes,
    };

    save_outfit_binary_cache(avatar_dir, fingerprint, &loaded);
    Ok(loaded)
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
        png::ColorType::Rgba => {
            let valid_len = info.buffer_size();
            buf.truncate(valid_len);
            buf
        }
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

    #[test]
    fn loads_classic_outfit_with_mouth_and_eye_variants_when_present() {
        let Some(root) = find_avatars_root() else {
            return;
        };
        let classic_manifest = root.join("classic").join("manifest.json");
        if !classic_manifest.is_file() {
            return;
        }
        let outfit = load_outfit(&classic_manifest).expect("classic avatar should load cleanly");
        assert_eq!(outfit.avatar_id, "classic");
        assert_eq!(outfit.model_name, "经典");
        assert_eq!(outfit.bones.len(), 7);
        assert!(outfit.layers.len() >= 48);
        assert!(outfit.face_rect.is_some());
        assert_eq!(outfit.mouth_variants.len(), 8);
        assert_eq!(outfit.eye_variants.len(), 8);
        assert!(
            outfit.layers.iter().any(|l| l.is_blush_variant && !l.visible_by_default),
            "classic avatar should load artist blush layer as hidden-by-default variant"
        );
        for key in [
            "jitome:left",
            "jitome:right",
            "starry:left",
            "starry:right",
            "avert:left",
            "avert:right",
            "closed_smug:left",
            "closed_smug:right",
        ] {
            assert!(outfit.eye_variants.contains_key(key), "missing eye variant {key}");
        }
        let mask = crate::mask::AlphaMask::from_outfit(&outfit, 256);
        let (_, hit_rects) = mask.normalized_hit_rects(48);
        let part_rects = mask.normalized_hit_part_rects(48);
        assert!(!hit_rects.is_empty(), "classic outfit alpha mask must produce hit rects");
        assert!(!part_rects.is_empty(), "classic outfit alpha mask must produce part rects");

        // Second load must hit the fingerprinted binary cache with identical geometry and textures.
        let cache_file = root.join("classic").join(OUTFIT_CACHE_FILE);
        assert!(cache_file.is_file(), "binary outfit cache should be written on first load");
        let t_cached = std::time::Instant::now();
        let cached = load_outfit(&classic_manifest).expect("cached classic avatar should load");
        let cached_ms = t_cached.elapsed().as_millis();
        assert_eq!(cached.layers.len(), outfit.layers.len());
        assert_eq!(cached.total_texture_bytes, outfit.total_texture_bytes);
        assert_eq!(cached.mouth_variants.len(), outfit.mouth_variants.len());
        assert_eq!(cached.eye_variants.len(), outfit.eye_variants.len());
        eprintln!(
            "[Wave 11B benchmark] classic binary-cache load: {} ms ({} layers, {:.2} MB mips)",
            cached_ms,
            cached.layers.len(),
            cached.total_texture_bytes as f64 / (1024.0 * 1024.0)
        );
    }
}
