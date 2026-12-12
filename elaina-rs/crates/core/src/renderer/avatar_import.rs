use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use flate2::read::DeflateDecoder;
use serde::{Deserialize, Serialize};

use crate::infra::loader::paths::get_characters_dir;
use crate::{AppError, Result};

const MAX_ARCHIVE_BYTES: usize = 120 * 1024 * 1024;
const MAX_ENTRY_COUNT: usize = 256;
const MAX_SINGLE_ENTRY_BYTES: usize = 32 * 1024 * 1024;
const MAX_TOTAL_UNCOMPRESSED_BYTES: usize = 180 * 1024 * 1024;

const PNG_MAGIC: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
const ZIP_LOCAL_FILE_HEADER_SIG: u32 = 0x0403_4b50;
const ZIP_CENTRAL_DIR_HEADER_SIG: u32 = 0x0201_4b50;
const ZIP_EOCD_SIG: u32 = 0x0605_4b50;

static IMPORT_NONCE: AtomicU64 = AtomicU64::new(1);

const ALLOWED_BONE_KINDS: &[&str] = &[
    "root",
    "torso",
    "waist",
    "neck",
    "head",
    "arm_left",
    "arm_right",
    "forearm_left",
    "forearm_right",
    "prop",
    "accessory",
    "custom",
];

const ALLOWED_ROLES: &[&str] = &[
    "face",
    "eyebrow",
    "eyelash",
    "eyewhite",
    "iris",
    "iris_highlight",
    "nose",
    "mouth",
    "blush",
    "ear",
    "front_hair",
    "back_hair",
    "headwear",
    "neck",
    "torso",
    "topwear",
    "cloak",
    "sleeve",
    "arm",
    "skirt",
    "leg",
    "footwear",
    "prop",
    "accessory",
];

const FACIAL_ROLES: &[&str] = &[
    "eyebrow",
    "eyelash",
    "eyewhite",
    "iris",
    "iris_highlight",
    "nose",
    "mouth",
    "blush",
    "ear",
];

const ALLOWED_SIDES: &[&str] = &["left", "right", "center"];
const ALLOWED_HIT_ZONES: &[&str] = &[
    "head", "cheek", "chest", "skirt", "thigh", "hand", "foot", "none",
];
const ALLOWED_BLEND_MODES: &[&str] = &["normal", "multiply", "screen"];
const ALLOWED_SOFT_CHANNELS: &[&str] = &[
    "hair_front",
    "hair_back",
    "skirt",
    "cloak",
    "sleeve",
    "ribbon",
    "headwear",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AvatarImportReport {
    pub avatar_id: String,
    pub display_name: String,
    pub skin_path: String,
    pub layer_count: usize,
    pub variant_count: usize,
    pub overwritten: bool,
}

#[derive(Debug, Deserialize)]
struct PackageManifest {
    id: String,
    name: String,
    display_name: String,
    backend: String,
    canvas: PackageCanvas,
    preview: String,
    rig: PackageRig,
    #[serde(default)]
    variants: PackageVariants,
}

#[derive(Debug, Deserialize)]
struct PackageCanvas {
    width: u32,
    height: u32,
}

#[derive(Debug, Deserialize)]
struct PackageRig {
    bones: Vec<PackageBone>,
    layers: Vec<PackageLayer>,
}

#[derive(Debug, Deserialize)]
struct PackageBone {
    id: String,
    parent: Option<String>,
    pivot: [f64; 2],
    kind: String,
}

#[derive(Debug, Deserialize)]
struct PackageLayer {
    id: String,
    filename: String,
    rect: [f64; 4],
    #[allow(dead_code)]
    z_index: i32,
    depth: f64,
    #[serde(default = "default_true")]
    visible: bool,
    #[serde(default = "default_one")]
    opacity: f64,
    #[serde(default = "default_normal")]
    blend_mode: String,
    role: String,
    side: String,
    bone: String,
    hit_zone: String,
    #[serde(default)]
    deformer: serde_json::Value,
}

#[derive(Debug, Default, Deserialize)]
struct PackageVariants {
    #[serde(default)]
    mouth: Option<BTreeMap<String, String>>,
    #[serde(default)]
    eye: Option<PackageEyeVariants>,
    #[serde(default)]
    blush: Option<PackageBlushVariant>,
    #[serde(default)]
    pose_groups: Option<BTreeMap<String, Vec<String>>>,
    #[serde(default)]
    toggles: Option<BTreeMap<String, PackageToggleVariant>>,
}

#[derive(Debug, Deserialize)]
struct PackageEyeVariants {
    mode: String,
    presets: BTreeMap<String, PackageEyePreset>,
}

#[derive(Debug, Deserialize)]
struct PackageEyePreset {
    left: String,
    right: String,
}

#[derive(Debug, Deserialize)]
struct PackageBlushVariant {
    layer_id: String,
    max_opacity: f64,
}

#[derive(Debug, Deserialize)]
struct PackageToggleVariant {
    #[allow(dead_code)]
    label: String,
    #[allow(dead_code)]
    default_on: bool,
    layer_ids: Vec<String>,
}

fn default_true() -> bool {
    true
}

fn default_one() -> f64 {
    1.0
}

fn default_normal() -> String {
    "normal".to_string()
}

/// Import a `.elaina-avatar.zip` (or standard `.zip`) avatar package for an active character.
pub fn import_avatar_package_for_character(
    character_id: &str,
    archive_bytes: &[u8],
    overwrite: bool,
) -> Result<AvatarImportReport> {
    let char_trimmed = character_id.trim();
    if char_trimmed.is_empty()
        || char_trimmed == "."
        || char_trimmed == ".."
        || char_trimmed.contains('/')
        || char_trimmed.contains('\\')
        || char_trimmed.contains(':')
    {
        return Err(AppError::Parse("Invalid active character id".into()));
    }
    let avatars_dir = get_characters_dir().join(char_trimmed).join("Avatars");
    import_avatar_package_into_dir(&avatars_dir, archive_bytes, overwrite)
}

/// Core pure-filesystem installer, testable in complete isolation with temp directories.
pub fn import_avatar_package_into_dir(
    avatars_dir: &Path,
    archive_bytes: &[u8],
    overwrite: bool,
) -> Result<AvatarImportReport> {
    if archive_bytes.is_empty() {
        return Err(AppError::Parse("Avatar package is empty".into()));
    }
    if archive_bytes.len() > MAX_ARCHIVE_BYTES {
        return Err(AppError::Parse(format!(
            "Avatar package exceeds maximum size ({} MB)",
            MAX_ARCHIVE_BYTES / (1024 * 1024)
        )));
    }

    let raw_entries = extract_zip_entries(archive_bytes)?;
    let entries = normalize_package_root(raw_entries)?;

    let manifest_bytes = entries.get("manifest.json").ok_or_else(|| {
        AppError::Parse("Avatar package is missing root manifest.json".into())
    })?;
    let manifest_str = std::str::from_utf8(manifest_bytes)
        .map_err(|e| AppError::Parse(format!("manifest.json is not valid UTF-8: {e}")))?;
    let manifest: PackageManifest = serde_json::from_str(manifest_str)
        .map_err(|e| AppError::Parse(format!("manifest.json parse failed: {e}")))?;

    let variant_count = validate_manifest_and_assets(&manifest, &entries)?;

    std::fs::create_dir_all(avatars_dir)?;
    let target_dir = avatars_dir.join(&manifest.id);
    let existed = target_dir.exists();
    if existed && !overwrite {
        return Err(AppError::Other(format!(
            "Avatar '{}' already exists (set overwrite=true to replace)",
            manifest.id
        )));
    }

    let nonce = format!(
        "{}_{}",
        std::process::id(),
        IMPORT_NONCE.fetch_add(1, Ordering::Relaxed)
    );
    let staging_dir = avatars_dir.join(format!(".import_tmp_{}_{}", manifest.id, nonce));
    let backup_dir = avatars_dir.join(format!(".import_bak_{}_{}", manifest.id, nonce));

    let write_result = (|| -> Result<()> {
        std::fs::create_dir_all(&staging_dir)?;
        for (rel_path, bytes) in &entries {
            let dest = safe_join_relative(&staging_dir, rel_path)?;
            if let Some(parent) = dest.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(&dest, bytes)?;
        }
        Ok(())
    })();

    if let Err(err) = write_result {
        let _ = std::fs::remove_dir_all(&staging_dir);
        return Err(err);
    }

    if existed {
        if let Err(err) = std::fs::rename(&target_dir, &backup_dir) {
            let _ = std::fs::remove_dir_all(&staging_dir);
            return Err(AppError::Other(format!(
                "Failed to back up existing avatar '{}': {err}",
                manifest.id
            )));
        }
    }

    if let Err(err) = std::fs::rename(&staging_dir, &target_dir) {
        let _ = std::fs::remove_dir_all(&staging_dir);
        if existed {
            let _ = std::fs::rename(&backup_dir, &target_dir);
        }
        return Err(AppError::Other(format!(
            "Failed to install avatar '{}': {err}",
            manifest.id
        )));
    }

    if existed {
        let _ = std::fs::remove_dir_all(&backup_dir);
    }

    Ok(AvatarImportReport {
        avatar_id: manifest.id.clone(),
        display_name: manifest.display_name,
        skin_path: format!("Avatars/{}", manifest.id),
        layer_count: manifest.rig.layers.len(),
        variant_count,
        overwritten: existed,
    })
}

fn read_u16_le(buf: &[u8], offset: usize) -> Result<u16> {
    let slice = buf
        .get(offset..offset + 2)
        .ok_or_else(|| AppError::Parse("Truncated ZIP archive (u16)".into()))?;
    Ok(u16::from_le_bytes([slice[0], slice[1]]))
}

fn read_u32_le(buf: &[u8], offset: usize) -> Result<u32> {
    let slice = buf
        .get(offset..offset + 4)
        .ok_or_else(|| AppError::Parse("Truncated ZIP archive (u32)".into()))?;
    Ok(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn find_eocd_offset(buf: &[u8]) -> Result<usize> {
    if buf.len() < 22 {
        return Err(AppError::Parse("Invalid ZIP archive: file too short".into()));
    }
    let min_pos = buf.len().saturating_sub(22 + 65_535);
    let mut pos = buf.len() - 22;
    loop {
        if read_u32_le(buf, pos)? == ZIP_EOCD_SIG {
            let comment_len = read_u16_le(buf, pos + 20)? as usize;
            if pos + 22 + comment_len == buf.len() {
                return Ok(pos);
            }
        }
        if pos == min_pos {
            break;
        }
        pos -= 1;
    }
    Err(AppError::Parse(
        "Invalid ZIP archive: End of Central Directory record not found".into(),
    ))
}

fn normalize_zip_entry_path(raw: &str) -> Result<Option<String>> {
    if raw.contains('\0') {
        return Err(AppError::Parse("ZIP entry contains NUL byte".into()));
    }
    let normalized = raw.replace('\\', "/");
    if normalized.ends_with('/') {
        return Ok(None);
    }
    if normalized.starts_with('/') || normalized.contains(':') {
        return Err(AppError::Parse(format!(
            "Rejected unsafe absolute ZIP entry path: '{raw}'"
        )));
    }
    let parts: Vec<&str> = normalized.split('/').collect();
    if parts.is_empty() {
        return Err(AppError::Parse("Empty ZIP entry path".into()));
    }
    // Skip harmless OS metadata files produced by macOS/Windows archivers.
    if parts.first() == Some(&"__MACOSX") {
        return Ok(None);
    }
    if let Some(last) = parts.last() {
        if *last == ".DS_Store" || last.eq_ignore_ascii_case("Thumbs.db") {
            return Ok(None);
        }
    }
    for part in &parts {
        if part.is_empty() || *part == "." || *part == ".." {
            return Err(AppError::Parse(format!(
                "Rejected unsafe ZIP entry path: '{raw}'"
            )));
        }
    }
    Ok(Some(parts.join("/")))
}

fn extract_zip_entries(buf: &[u8]) -> Result<BTreeMap<String, Vec<u8>>> {
    let eocd_pos = find_eocd_offset(buf)?;
    let disk_number = read_u16_le(buf, eocd_pos + 4)?;
    let cd_disk = read_u16_le(buf, eocd_pos + 6)?;
    if disk_number != 0 || cd_disk != 0 {
        return Err(AppError::Parse(
            "Multi-disk ZIP archives are not supported".into(),
        ));
    }
    let total_entries = read_u16_le(buf, eocd_pos + 10)? as usize;
    let cd_size = read_u32_le(buf, eocd_pos + 12)? as usize;
    let cd_offset = read_u32_le(buf, eocd_pos + 16)? as usize;
    if total_entries == 0xFFFF || cd_size == 0xFFFF_FFFF || cd_offset == 0xFFFF_FFFF {
        return Err(AppError::Parse(
            "ZIP64 archives are not supported for avatar packages".into(),
        ));
    }
    if total_entries > MAX_ENTRY_COUNT {
        return Err(AppError::Parse(format!(
            "Avatar package contains too many entries ({total_entries} > {MAX_ENTRY_COUNT})"
        )));
    }
    let cd_end = cd_offset
        .checked_add(cd_size)
        .ok_or_else(|| AppError::Parse("ZIP central directory offset overflow".into()))?;
    if cd_end > eocd_pos {
        return Err(AppError::Parse(
            "ZIP central directory extends past EOCD".into(),
        ));
    }

    let mut entries = BTreeMap::new();
    let mut cursor = cd_offset;
    let mut total_uncompressed: usize = 0;

    for _ in 0..total_entries {
        if cursor + 46 > cd_end {
            return Err(AppError::Parse("Truncated ZIP central directory entry".into()));
        }
        if read_u32_le(buf, cursor)? != ZIP_CENTRAL_DIR_HEADER_SIG {
            return Err(AppError::Parse("Invalid ZIP central directory signature".into()));
        }
        let flags = read_u16_le(buf, cursor + 8)?;
        if flags & 0x0001 != 0 {
            return Err(AppError::Parse(
                "Encrypted ZIP avatar packages are not supported".into(),
            ));
        }
        let compression = read_u16_le(buf, cursor + 10)?;
        let expected_crc = read_u32_le(buf, cursor + 16)?;
        let compressed_size = read_u32_le(buf, cursor + 20)? as usize;
        let uncompressed_size = read_u32_le(buf, cursor + 24)? as usize;
        let name_len = read_u16_le(buf, cursor + 28)? as usize;
        let extra_len = read_u16_le(buf, cursor + 30)? as usize;
        let comment_len = read_u16_le(buf, cursor + 32)? as usize;
        let external_attrs = read_u32_le(buf, cursor + 38)?;
        let local_offset = read_u32_le(buf, cursor + 42)? as usize;

        let name_start = cursor + 46;
        let name_end = name_start + name_len;
        let next_cursor = name_end + extra_len + comment_len;
        if next_cursor > cd_end {
            return Err(AppError::Parse(
                "ZIP central directory entry extends past central directory".into(),
            ));
        }
        let raw_name = std::str::from_utf8(&buf[name_start..name_end])
            .map_err(|_| AppError::Parse("ZIP entry filename is not valid UTF-8".into()))?;
        cursor = next_cursor;

        // Reject Unix symlinks.
        let unix_mode = (external_attrs >> 16) & 0o170000;
        if unix_mode == 0o120000 {
            return Err(AppError::Parse(format!(
                "Symlink entries are forbidden in avatar packages: '{raw_name}'"
            )));
        }

        let Some(clean_path) = normalize_zip_entry_path(raw_name)? else {
            continue;
        };

        if uncompressed_size > MAX_SINGLE_ENTRY_BYTES {
            return Err(AppError::Parse(format!(
                "Entry '{clean_path}' exceeds maximum uncompressed size ({} MB)",
                MAX_SINGLE_ENTRY_BYTES / (1024 * 1024)
            )));
        }

        if local_offset + 30 > buf.len() {
            return Err(AppError::Parse(format!(
                "Invalid local header offset for '{clean_path}'"
            )));
        }
        if read_u32_le(buf, local_offset)? != ZIP_LOCAL_FILE_HEADER_SIG {
            return Err(AppError::Parse(format!(
                "Invalid local file header signature for '{clean_path}'"
            )));
        }
        let local_name_len = read_u16_le(buf, local_offset + 26)? as usize;
        let local_extra_len = read_u16_le(buf, local_offset + 28)? as usize;
        let data_start = local_offset + 30 + local_name_len + local_extra_len;
        let data_end = data_start
            .checked_add(compressed_size)
            .ok_or_else(|| AppError::Parse("ZIP entry size overflow".into()))?;
        if data_end > buf.len() {
            return Err(AppError::Parse(format!(
                "Truncated compressed data for '{clean_path}'"
            )));
        }
        let compressed_slice = &buf[data_start..data_end];

        let data = match compression {
            0 => compressed_slice.to_vec(),
            8 => {
                let mut decoder = DeflateDecoder::new(compressed_slice)
                    .take((MAX_SINGLE_ENTRY_BYTES as u64) + 1);
                let mut out = Vec::with_capacity(uncompressed_size.min(1024 * 1024));
                decoder.read_to_end(&mut out).map_err(|e| {
                    AppError::Parse(format!("Failed to deflate '{clean_path}': {e}"))
                })?;
                if out.len() > MAX_SINGLE_ENTRY_BYTES {
                    return Err(AppError::Parse(format!(
                        "Deflated entry '{clean_path}' exceeded size cap"
                    )));
                }
                out
            }
            other => {
                return Err(AppError::Parse(format!(
                    "Unsupported ZIP compression method {other} on '{clean_path}'"
                )));
            }
        };

        if data.len() != uncompressed_size {
            return Err(AppError::Parse(format!(
                "Uncompressed size mismatch on '{clean_path}' (expected {uncompressed_size}, got {})",
                data.len()
            )));
        }
        let actual_crc = crc32fast::hash(&data);
        if actual_crc != expected_crc {
            return Err(AppError::Parse(format!(
                "CRC32 checksum mismatch on '{clean_path}'"
            )));
        }

        total_uncompressed = total_uncompressed
            .checked_add(data.len())
            .ok_or_else(|| AppError::Parse("Total uncompressed size overflow".into()))?;
        if total_uncompressed > MAX_TOTAL_UNCOMPRESSED_BYTES {
            return Err(AppError::Parse(format!(
                "Total uncompressed avatar package size exceeds {} MB",
                MAX_TOTAL_UNCOMPRESSED_BYTES / (1024 * 1024)
            )));
        }

        if entries.insert(clean_path.clone(), data).is_some() {
            return Err(AppError::Parse(format!(
                "Duplicate ZIP entry path: '{clean_path}'"
            )));
        }
    }

    Ok(entries)
}

fn normalize_package_root(
    raw_entries: BTreeMap<String, Vec<u8>>,
) -> Result<BTreeMap<String, Vec<u8>>> {
    if raw_entries.is_empty() {
        return Err(AppError::Parse("Avatar package contains no files".into()));
    }

    let stripped = if raw_entries.contains_key("manifest.json") {
        raw_entries
    } else {
        // Support archives wrapped in a single top-level folder `<folder>/manifest.json`.
        let mut prefixes = HashSet::new();
        for key in raw_entries.keys() {
            let Some((head, _rest)) = key.split_once('/') else {
                return Err(AppError::Parse(
                    "Avatar package must contain manifest.json at root or inside a single top-level folder".into(),
                ));
            };
            prefixes.insert(head.to_string());
        }
        if prefixes.len() != 1 {
            return Err(AppError::Parse(
                "Avatar package must contain manifest.json at root or inside a single top-level folder".into(),
            ));
        }
        let prefix = format!("{}/", prefixes.into_iter().next().unwrap());
        let mut out = BTreeMap::new();
        for (key, value) in raw_entries {
            let rel = key.strip_prefix(&prefix).unwrap_or(&key).to_string();
            out.insert(rel, value);
        }
        out
    };

    // Enforce strict file allowlist inside the package root.
    for path in stripped.keys() {
        if path == "manifest.json" {
            continue;
        }
        let lower = path.to_ascii_lowercase();
        let allowed_asset = lower.starts_with("assets/")
            && (lower.ends_with(".png") || lower.ends_with(".json") || lower.ends_with(".moc3"));
        if !allowed_asset {
            return Err(AppError::Parse(format!(
                "Disallowed file inside avatar package: '{path}' (only manifest.json and assets/**/*.png|.json|.moc3 are permitted)"
            )));
        }
    }

    Ok(stripped)
}

fn is_valid_slug(value: &str) -> bool {
    let mut chars = value.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_lowercase() || first.is_ascii_digit()) {
        return false;
    }
    chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
}

fn require_png_asset(
    entries: &BTreeMap<String, Vec<u8>>,
    rel_path: &str,
    label: &str,
) -> Result<()> {
    let clean = rel_path.replace('\\', "/");
    let Some(bytes) = entries.get(&clean) else {
        return Err(AppError::Parse(format!(
            "Missing PNG asset for {label}: '{rel_path}'"
        )));
    };
    if bytes.len() < PNG_MAGIC.len() || &bytes[..PNG_MAGIC.len()] != PNG_MAGIC {
        return Err(AppError::Parse(format!(
            "Asset for {label} ('{rel_path}') is not a valid PNG file"
        )));
    }
    Ok(())
}

fn validate_manifest_and_assets(
    manifest: &PackageManifest,
    entries: &BTreeMap<String, Vec<u8>>,
) -> Result<usize> {
    if !is_valid_slug(&manifest.id) {
        return Err(AppError::Parse(format!(
            "Invalid avatar id '{}': must match ^[a-z0-9][a-z0-9_-]*$",
            manifest.id
        )));
    }
    if manifest.name.trim().is_empty() || manifest.display_name.trim().is_empty() {
        return Err(AppError::Parse(
            "manifest.json 'name' and 'display_name' must be non-empty".into(),
        ));
    }
    if manifest.backend != "layered_2d" && manifest.backend != "cubism_moc3" {
        return Err(AppError::Parse(format!(
            "Unsupported avatar backend '{}'",
            manifest.backend
        )));
    }
    if manifest.canvas.width == 0 || manifest.canvas.height == 0 {
        return Err(AppError::Parse(
            "manifest.json canvas width and height must be positive".into(),
        ));
    }

    require_png_asset(entries, &manifest.preview, "preview")?;

    if manifest.rig.bones.is_empty() {
        return Err(AppError::Parse("manifest.json rig.bones cannot be empty".into()));
    }
    let mut bone_parents: HashMap<&str, Option<&str>> = HashMap::new();
    for bone in &manifest.rig.bones {
        if !is_valid_slug(&bone.id) {
            return Err(AppError::Parse(format!(
                "Invalid bone id '{}'",
                bone.id
            )));
        }
        if !ALLOWED_BONE_KINDS.contains(&bone.kind.as_str()) {
            return Err(AppError::Parse(format!(
                "Invalid bone kind '{}' on bone '{}'",
                bone.kind, bone.id
            )));
        }
        if !bone.pivot[0].is_finite() || !bone.pivot[1].is_finite() {
            return Err(AppError::Parse(format!(
                "Bone '{}' has non-finite pivot coordinates",
                bone.id
            )));
        }
        if bone_parents
            .insert(bone.id.as_str(), bone.parent.as_deref())
            .is_some()
        {
            return Err(AppError::Parse(format!("Duplicate bone id '{}'", bone.id)));
        }
    }

    for (&bone_id, &parent) in &bone_parents {
        if let Some(parent_id) = parent {
            if !bone_parents.contains_key(parent_id) {
                return Err(AppError::Parse(format!(
                    "Bone '{bone_id}' references missing parent '{parent_id}'"
                )));
            }
        }
    }
    // Check bone DAG is acyclic.
    let mut visit_state: HashMap<&str, u8> = HashMap::new(); // 1=visiting, 2=visited
    for &bone_id in bone_parents.keys() {
        let mut chain = Vec::new();
        let mut curr = Some(bone_id);
        while let Some(id) = curr {
            match visit_state.get(id).copied() {
                Some(2) => break,
                Some(1) => {
                    return Err(AppError::Parse(format!(
                        "Cyclic bone hierarchy detected involving '{id}'"
                    )));
                }
                _ => {
                    visit_state.insert(id, 1);
                    chain.push(id);
                    curr = bone_parents.get(id).copied().flatten();
                }
            }
        }
        for id in chain {
            visit_state.insert(id, 2);
        }
    }

    if manifest.rig.layers.is_empty() {
        return Err(AppError::Parse("manifest.json rig.layers cannot be empty".into()));
    }
    let mut layer_ids = HashSet::new();
    for layer in &manifest.rig.layers {
        if layer.id.trim().is_empty() {
            return Err(AppError::Parse("Layer id cannot be empty".into()));
        }
        if !layer_ids.insert(layer.id.as_str()) {
            return Err(AppError::Parse(format!("Duplicate layer id '{}'", layer.id)));
        }
        if !bone_parents.contains_key(layer.bone.as_str()) {
            return Err(AppError::Parse(format!(
                "Layer '{}' references unknown bone '{}'",
                layer.id, layer.bone
            )));
        }
        if !ALLOWED_ROLES.contains(&layer.role.as_str()) {
            return Err(AppError::Parse(format!(
                "Layer '{}' has unsupported role '{}'",
                layer.id, layer.role
            )));
        }
        if !ALLOWED_SIDES.contains(&layer.side.as_str()) {
            return Err(AppError::Parse(format!(
                "Layer '{}' has unsupported side '{}'",
                layer.id, layer.side
            )));
        }
        if !ALLOWED_HIT_ZONES.contains(&layer.hit_zone.as_str()) {
            return Err(AppError::Parse(format!(
                "Layer '{}' has unsupported hit_zone '{}'",
                layer.id, layer.hit_zone
            )));
        }
        if !ALLOWED_BLEND_MODES.contains(&layer.blend_mode.as_str()) {
            return Err(AppError::Parse(format!(
                "Layer '{}' has unsupported blend_mode '{}'",
                layer.id, layer.blend_mode
            )));
        }
        if !(0.0..=1.0).contains(&layer.depth) || !(0.0..=1.0).contains(&layer.opacity) {
            return Err(AppError::Parse(format!(
                "Layer '{}' has out-of-range depth/opacity",
                layer.id
            )));
        }
        if !layer.rect.iter().all(|v| v.is_finite()) || layer.rect[2] <= 0.0 || layer.rect[3] <= 0.0
        {
            return Err(AppError::Parse(format!(
                "Layer '{}' has invalid rect {:?}",
                layer.id, layer.rect
            )));
        }
        validate_deformer(&layer.id, &layer.deformer)?;
        require_png_asset(entries, &layer.filename, &format!("layer '{}'", layer.id))?;
    }

    // Spatial anatomical sanity checks (aligned with Tool/avatar/validate_avatar.py).
    validate_spatial_anatomy(&manifest.rig.layers)?;

    // Validate variant assets and references.
    let mut variant_count = 0usize;
    if let Some(mouth_map) = &manifest.variants.mouth {
        for (vowel, path) in mouth_map {
            require_png_asset(entries, path, &format!("mouth variant '{vowel}'"))?;
            variant_count += 1;
        }
    }
    if let Some(eye) = &manifest.variants.eye {
        if eye.mode != "composite" && eye.mode != "iris_only" {
            return Err(AppError::Parse(format!(
                "Unsupported eye variant mode '{}'",
                eye.mode
            )));
        }
        for (preset, pair) in &eye.presets {
            require_png_asset(entries, &pair.left, &format!("eye variant '{preset}.left'"))?;
            require_png_asset(
                entries,
                &pair.right,
                &format!("eye variant '{preset}.right'"),
            )?;
            variant_count += 2;
        }
    }
    if let Some(blush) = &manifest.variants.blush {
        if !layer_ids.contains(blush.layer_id.as_str()) {
            return Err(AppError::Parse(format!(
                "Blush variant references unknown layer_id '{}'",
                blush.layer_id
            )));
        }
        if !(0.0..=1.0).contains(&blush.max_opacity) {
            return Err(AppError::Parse(
                "Blush variant max_opacity must be within [0, 1]".into(),
            ));
        }
    }
    if let Some(pose_groups) = &manifest.variants.pose_groups {
        for (group, ids) in pose_groups {
            for id in ids {
                if !layer_ids.contains(id.as_str()) {
                    return Err(AppError::Parse(format!(
                        "pose_groups['{group}'] references unknown layer '{id}'"
                    )));
                }
            }
        }
    }
    if let Some(toggles) = &manifest.variants.toggles {
        for (toggle_id, toggle) in toggles {
            for id in &toggle.layer_ids {
                if !layer_ids.contains(id.as_str()) {
                    return Err(AppError::Parse(format!(
                        "toggles['{toggle_id}'] references unknown layer '{id}'"
                    )));
                }
            }
        }
    }

    Ok(variant_count)
}

fn validate_deformer(layer_id: &str, deformer: &serde_json::Value) -> Result<()> {
    if deformer.is_null() {
        return Ok(());
    }
    let Some(obj) = deformer.as_object() else {
        return Err(AppError::Parse(format!(
            "Layer '{layer_id}' deformer must be an object"
        )));
    };
    let kind = obj
        .get("type")
        .and_then(|v| v.as_str())
        .unwrap_or("none");
    match kind {
        "none" => Ok(()),
        "soft_strip" => {
            let channel = obj
                .get("channel")
                .and_then(|v| v.as_str())
                .ok_or_else(|| {
                    AppError::Parse(format!(
                        "Layer '{layer_id}' soft_strip deformer missing channel"
                    ))
                })?;
            if !ALLOWED_SOFT_CHANNELS.contains(&channel) {
                return Err(AppError::Parse(format!(
                    "Layer '{layer_id}' has unsupported soft_strip channel '{channel}'"
                )));
            }
            let pin = obj.get("pin_top_v").and_then(|v| v.as_f64()).unwrap_or(-1.0);
            let sway = obj.get("sway_gain").and_then(|v| v.as_f64()).unwrap_or(-1.0);
            let flutter = obj
                .get("flutter_gain")
                .and_then(|v| v.as_f64())
                .unwrap_or(-1.0);
            if !(0.0..=0.95).contains(&pin)
                || !(0.0..=3.0).contains(&sway)
                || !(0.0..=3.0).contains(&flutter)
            {
                return Err(AppError::Parse(format!(
                    "Layer '{layer_id}' soft_strip parameters out of valid range"
                )));
            }
            Ok(())
        }
        "cage_mesh" => {
            let cols = obj.get("grid_cols").and_then(|v| v.as_u64()).unwrap_or(0);
            let rows = obj.get("grid_rows").and_then(|v| v.as_u64()).unwrap_or(0);
            if !(2..=32).contains(&cols) || !(2..=32).contains(&rows) {
                return Err(AppError::Parse(format!(
                    "Layer '{layer_id}' cage_mesh grid dimensions must be within 2..=32"
                )));
            }
            Ok(())
        }
        other => Err(AppError::Parse(format!(
            "Layer '{layer_id}' has unsupported deformer type '{other}'"
        ))),
    }
}

fn validate_spatial_anatomy(layers: &[PackageLayer]) -> Result<()> {
    let primary_face = layers
        .iter()
        .filter(|l| l.visible && l.role == "face")
        .max_by(|a, b| {
            let area_a = a.rect[2] * a.rect[3];
            let area_b = b.rect[2] * b.rect[3];
            area_a
                .partial_cmp(&area_b)
                .unwrap_or(std::cmp::Ordering::Equal)
        });

    let Some(face) = primary_face else {
        return Ok(());
    };

    let [fx, fy, fw, fh] = face.rect;
    let face_cy = fy + fh * 0.5;
    let face_bottom = fy + fh;

    for layer in layers.iter().filter(|l| l.visible) {
        let [lx, ly, lw, lh] = layer.rect;
        let cx = lx + lw * 0.5;
        let cy = ly + lh * 0.5;

        if FACIAL_ROLES.contains(&layer.role.as_str()) {
            if cy > face_bottom + fh * 0.65 || cy < fy - fh * 0.65 {
                return Err(AppError::Parse(format!(
                    "Spatial mismatch: facial layer '{}' (role='{}', cy={:.0}) is far outside face vertical range [{:.0}, {:.0}]",
                    layer.id, layer.role, cy, fy, face_bottom
                )));
            }
            if cx < fx - fw * 1.2 || cx > fx + fw + fw * 1.2 {
                return Err(AppError::Parse(format!(
                    "Spatial mismatch: facial layer '{}' (role='{}', cx={:.0}) is far outside face horizontal range [{:.0}, {:.0}]",
                    layer.id, layer.role, cx, fx, fx + fw
                )));
            }
            if lh > fh * 1.6 {
                return Err(AppError::Parse(format!(
                    "Spatial mismatch: facial layer '{}' (role='{}', h={:.0}) is abnormally tall vs face height {:.0}",
                    layer.id, layer.role, lh, fh
                )));
            }
        }

        if layer.bone == "head"
            && !matches!(layer.role.as_str(), "back_hair" | "front_hair" | "headwear")
            && cy > face_bottom + fh * 0.85
        {
            return Err(AppError::Parse(format!(
                "Spatial mismatch: head-bound layer '{}' (role='{}', cy={:.0}) sits far below face bottom {:.0}",
                layer.id, layer.role, cy, face_bottom
            )));
        }

        if matches!(layer.role.as_str(), "footwear" | "leg") && cy < face_cy {
            return Err(AppError::Parse(format!(
                "Spatial mismatch: lower-body layer '{}' (role='{}', cy={:.0}) sits above face center {:.0}",
                layer.id, layer.role, cy, face_cy
            )));
        }

        if matches!(layer.role.as_str(), "skirt" | "cloak")
            && matches!(layer.bone.as_str(), "head" | "neck")
        {
            return Err(AppError::Parse(format!(
                "Spatial mismatch: garment layer '{}' (role='{}') cannot bind to bone '{}'",
                layer.id, layer.role, layer.bone
            )));
        }
    }

    Ok(())
}

fn safe_join_relative(base: &Path, rel: &str) -> Result<PathBuf> {
    let mut out = base.to_path_buf();
    for segment in rel.split('/') {
        if segment.is_empty() || segment == "." || segment == ".." || segment.contains(':') {
            return Err(AppError::Parse(format!(
                "Unsafe relative target path '{rel}'"
            )));
        }
        out.push(segment);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::write::DeflateEncoder;
    use flate2::Compression;
    use std::io::Write;

    const TINY_PNG: &[u8] = &[
        0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, b'I', b'H', b'D',
        b'R', 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F,
        0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0A, b'I', b'D', b'A', b'T', 0x78, 0x9C, 0x63, 0x00,
        0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00, 0x00, 0x00, b'I',
        b'E', b'N', b'D', 0xAE, 0x42, 0x60, 0x82,
    ];

    fn build_test_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut central = Vec::new();

        for (name, data) in entries {
            let local_offset = out.len() as u32;
            let crc = crc32fast::hash(data);
            let mut encoder = DeflateEncoder::new(Vec::new(), Compression::default());
            encoder.write_all(data).unwrap();
            let compressed = encoder.finish().unwrap();

            // Local file header
            out.extend_from_slice(&ZIP_LOCAL_FILE_HEADER_SIG.to_le_bytes());
            out.extend_from_slice(&20u16.to_le_bytes()); // version needed
            out.extend_from_slice(&0u16.to_le_bytes()); // flags
            out.extend_from_slice(&8u16.to_le_bytes()); // deflate
            out.extend_from_slice(&0u16.to_le_bytes()); // mod time
            out.extend_from_slice(&0u16.to_le_bytes()); // mod date
            out.extend_from_slice(&crc.to_le_bytes());
            out.extend_from_slice(&(compressed.len() as u32).to_le_bytes());
            out.extend_from_slice(&(data.len() as u32).to_le_bytes());
            out.extend_from_slice(&(name.len() as u16).to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes()); // extra len
            out.extend_from_slice(name.as_bytes());
            out.extend_from_slice(&compressed);

            // Central directory header
            central.extend_from_slice(&ZIP_CENTRAL_DIR_HEADER_SIG.to_le_bytes());
            central.extend_from_slice(&20u16.to_le_bytes()); // version made by
            central.extend_from_slice(&20u16.to_le_bytes()); // version needed
            central.extend_from_slice(&0u16.to_le_bytes()); // flags
            central.extend_from_slice(&8u16.to_le_bytes()); // deflate
            central.extend_from_slice(&0u16.to_le_bytes()); // mod time
            central.extend_from_slice(&0u16.to_le_bytes()); // mod date
            central.extend_from_slice(&crc.to_le_bytes());
            central.extend_from_slice(&(compressed.len() as u32).to_le_bytes());
            central.extend_from_slice(&(data.len() as u32).to_le_bytes());
            central.extend_from_slice(&(name.len() as u16).to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes()); // extra len
            central.extend_from_slice(&0u16.to_le_bytes()); // comment len
            central.extend_from_slice(&0u16.to_le_bytes()); // disk start
            central.extend_from_slice(&0u16.to_le_bytes()); // internal attrs
            central.extend_from_slice(&0u32.to_le_bytes()); // external attrs
            central.extend_from_slice(&local_offset.to_le_bytes());
            central.extend_from_slice(name.as_bytes());
        }

        let cd_offset = out.len() as u32;
        let cd_size = central.len() as u32;
        out.extend_from_slice(&central);

        // EOCD
        out.extend_from_slice(&ZIP_EOCD_SIG.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // disk num
        out.extend_from_slice(&0u16.to_le_bytes()); // cd disk
        out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        out.extend_from_slice(&cd_size.to_le_bytes());
        out.extend_from_slice(&cd_offset.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // comment len

        out
    }

    fn sample_manifest(id: &str, display_name: &str) -> String {
        serde_json::json!({
            "id": id,
            "name": id,
            "display_name": display_name,
            "order": 20,
            "backend": "layered_2d",
            "lore": {
                "summary": "测试装扮",
                "prompt": "测试服装设定",
                "description": "测试装扮",
                "scope": ["appearance"]
            },
            "voice": {
                "default_mood": "Neutral",
                "speed": 1.0,
                "style_weight": 1.2,
                "groups": {}
            },
            "hit_zones": [],
            "expression_overrides": {},
            "canvas": { "width": 1664, "height": 2496 },
            "preview": "assets/preview.png",
            "rig": {
                "bones": [
                    { "id": "feet", "parent": null, "pivot": [832.0, 2496.0], "kind": "root" },
                    { "id": "torso", "parent": "feet", "pivot": [832.0, 1200.0], "kind": "torso" },
                    { "id": "neck", "parent": "torso", "pivot": [832.0, 620.0], "kind": "neck" },
                    { "id": "head", "parent": "neck", "pivot": [832.0, 560.0], "kind": "head" }
                ],
                "layers": [
                    {
                        "id": "face",
                        "filename": "assets/layers/01_face.png",
                        "rect": [700.0, 300.0, 260.0, 300.0],
                        "z_index": 1,
                        "depth": 0.45,
                        "visible": true,
                        "opacity": 1.0,
                        "blend_mode": "normal",
                        "role": "face",
                        "side": "center",
                        "bone": "head",
                        "hit_zone": "cheek",
                        "deformer": { "type": "none" }
                    },
                    {
                        "id": "mouth",
                        "filename": "assets/layers/02_mouth.png",
                        "rect": [800.0, 520.0, 60.0, 30.0],
                        "z_index": 2,
                        "depth": 0.48,
                        "visible": true,
                        "opacity": 1.0,
                        "blend_mode": "normal",
                        "role": "mouth",
                        "side": "center",
                        "bone": "head",
                        "hit_zone": "cheek",
                        "deformer": { "type": "none" }
                    }
                ]
            },
            "variants": {
                "mouth": { "a": "assets/mouth/a.png" },
                "eye": null,
                "blush": null,
                "pose_groups": null
            }
        })
        .to_string()
    }

    fn temp_avatars_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "elaina_avatar_import_test_{label}_{}_{}",
            std::process::id(),
            IMPORT_NONCE.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn import_valid_avatar_package_installs_manifest_and_assets() {
        let avatars_dir = temp_avatars_dir("valid");
        let manifest = sample_manifest("winter_witch", "冬日魔女");
        let zip = build_test_zip(&[
            ("manifest.json", manifest.as_bytes()),
            ("assets/preview.png", TINY_PNG),
            ("assets/layers/01_face.png", TINY_PNG),
            ("assets/layers/02_mouth.png", TINY_PNG),
            ("assets/mouth/a.png", TINY_PNG),
        ]);

        let report = import_avatar_package_into_dir(&avatars_dir, &zip, true).unwrap();
        assert_eq!(report.avatar_id, "winter_witch");
        assert_eq!(report.display_name, "冬日魔女");
        assert_eq!(report.skin_path, "Avatars/winter_witch");
        assert_eq!(report.layer_count, 2);
        assert_eq!(report.variant_count, 1);
        assert!(!report.overwritten);

        let installed = avatars_dir.join("winter_witch");
        let layout = crate::renderer::load_layout::load_layout(&installed).unwrap();
        assert_eq!(layout.avatar_id, "winter_witch");
        assert_eq!(layout.model_name, "冬日魔女");

        let _ = std::fs::remove_dir_all(&avatars_dir);
    }

    #[test]
    fn import_valid_avatar_package_with_single_top_level_folder() {
        let avatars_dir = temp_avatars_dir("nested");
        let manifest = sample_manifest("spring_dress", "春日洋装");
        let zip = build_test_zip(&[
            ("spring_dress/manifest.json", manifest.as_bytes()),
            ("spring_dress/assets/preview.png", TINY_PNG),
            ("spring_dress/assets/layers/01_face.png", TINY_PNG),
            ("spring_dress/assets/layers/02_mouth.png", TINY_PNG),
            ("spring_dress/assets/mouth/a.png", TINY_PNG),
        ]);

        let report = import_avatar_package_into_dir(&avatars_dir, &zip, true).unwrap();
        assert_eq!(report.avatar_id, "spring_dress");
        assert!(avatars_dir.join("spring_dress/manifest.json").is_file());

        let _ = std::fs::remove_dir_all(&avatars_dir);
    }

    #[test]
    fn import_rejects_path_traversal_and_unexpected_files() {
        let avatars_dir = temp_avatars_dir("traversal");
        let manifest = sample_manifest("bad_pkg", "Bad");
        let zip_traversal = build_test_zip(&[
            ("manifest.json", manifest.as_bytes()),
            ("../evil.png", TINY_PNG),
        ]);
        assert!(import_avatar_package_into_dir(&avatars_dir, &zip_traversal, true).is_err());

        let zip_exe = build_test_zip(&[
            ("manifest.json", manifest.as_bytes()),
            ("assets/preview.png", TINY_PNG),
            ("assets/layers/01_face.png", TINY_PNG),
            ("assets/layers/02_mouth.png", TINY_PNG),
            ("assets/mouth/a.png", TINY_PNG),
            ("assets/payload.exe", b"MZ"),
        ]);
        assert!(import_avatar_package_into_dir(&avatars_dir, &zip_exe, true).is_err());

        let _ = std::fs::remove_dir_all(&avatars_dir);
    }

    #[test]
    fn import_rejects_missing_asset_and_non_png_file() {
        let avatars_dir = temp_avatars_dir("missing");
        let manifest = sample_manifest("missing_asset", "Missing");
        let zip_missing = build_test_zip(&[
            ("manifest.json", manifest.as_bytes()),
            ("assets/preview.png", TINY_PNG),
            ("assets/layers/01_face.png", TINY_PNG),
        ]);
        assert!(import_avatar_package_into_dir(&avatars_dir, &zip_missing, true).is_err());

        let zip_fake_png = build_test_zip(&[
            ("manifest.json", manifest.as_bytes()),
            ("assets/preview.png", b"not a png"),
            ("assets/layers/01_face.png", TINY_PNG),
            ("assets/layers/02_mouth.png", TINY_PNG),
            ("assets/mouth/a.png", TINY_PNG),
        ]);
        assert!(import_avatar_package_into_dir(&avatars_dir, &zip_fake_png, true).is_err());

        let _ = std::fs::remove_dir_all(&avatars_dir);
    }

    #[test]
    fn import_rejects_cyclic_bone_dag() {
        let avatars_dir = temp_avatars_dir("cycle");
        let mut doc: serde_json::Value =
            serde_json::from_str(&sample_manifest("cycle_pkg", "Cycle")).unwrap();
        doc["rig"]["bones"][0]["parent"] = serde_json::json!("head");
        let manifest = doc.to_string();
        let zip = build_test_zip(&[
            ("manifest.json", manifest.as_bytes()),
            ("assets/preview.png", TINY_PNG),
            ("assets/layers/01_face.png", TINY_PNG),
            ("assets/layers/02_mouth.png", TINY_PNG),
            ("assets/mouth/a.png", TINY_PNG),
        ]);
        let err = import_avatar_package_into_dir(&avatars_dir, &zip, true)
            .unwrap_err()
            .to_string();
        assert!(err.contains("Cyclic bone hierarchy"), "got: {err}");

        let _ = std::fs::remove_dir_all(&avatars_dir);
    }

    #[test]
    fn import_rejects_anatomical_spatial_mismatch() {
        let avatars_dir = temp_avatars_dir("spatial");
        let mut doc: serde_json::Value =
            serde_json::from_str(&sample_manifest("spatial_pkg", "Spatial")).unwrap();
        // Place an `ear` layer way down at the feet — classic substring misbinding bug.
        doc["rig"]["layers"].as_array_mut().unwrap().push(serde_json::json!({
            "id": "footwear_misbound_ear",
            "filename": "assets/layers/03_ear.png",
            "rect": [760.0, 2100.0, 140.0, 220.0],
            "z_index": 3,
            "depth": 0.4,
            "visible": true,
            "opacity": 1.0,
            "blend_mode": "normal",
            "role": "ear",
            "side": "center",
            "bone": "head",
            "hit_zone": "foot",
            "deformer": { "type": "none" }
        }));
        let manifest = doc.to_string();
        let zip = build_test_zip(&[
            ("manifest.json", manifest.as_bytes()),
            ("assets/preview.png", TINY_PNG),
            ("assets/layers/01_face.png", TINY_PNG),
            ("assets/layers/02_mouth.png", TINY_PNG),
            ("assets/layers/03_ear.png", TINY_PNG),
            ("assets/mouth/a.png", TINY_PNG),
        ]);
        let err = import_avatar_package_into_dir(&avatars_dir, &zip, true)
            .unwrap_err()
            .to_string();
        assert!(err.contains("Spatial mismatch"), "got: {err}");

        let _ = std::fs::remove_dir_all(&avatars_dir);
    }

    #[test]
    fn import_respects_overwrite_flag() {
        let avatars_dir = temp_avatars_dir("overwrite");
        let manifest_v1 = sample_manifest("travel_cloak", "旅人披风");
        let zip_v1 = build_test_zip(&[
            ("manifest.json", manifest_v1.as_bytes()),
            ("assets/preview.png", TINY_PNG),
            ("assets/layers/01_face.png", TINY_PNG),
            ("assets/layers/02_mouth.png", TINY_PNG),
            ("assets/mouth/a.png", TINY_PNG),
        ]);

        let first = import_avatar_package_into_dir(&avatars_dir, &zip_v1, false).unwrap();
        assert!(!first.overwritten);

        assert!(import_avatar_package_into_dir(&avatars_dir, &zip_v1, false).is_err());

        let manifest_v2 = sample_manifest("travel_cloak", "旅人披风·改");
        let zip_v2 = build_test_zip(&[
            ("manifest.json", manifest_v2.as_bytes()),
            ("assets/preview.png", TINY_PNG),
            ("assets/layers/01_face.png", TINY_PNG),
            ("assets/layers/02_mouth.png", TINY_PNG),
            ("assets/mouth/a.png", TINY_PNG),
        ]);
        let second = import_avatar_package_into_dir(&avatars_dir, &zip_v2, true).unwrap();
        assert!(second.overwritten);
        assert_eq!(second.display_name, "旅人披风·改");

        let _ = std::fs::remove_dir_all(&avatars_dir);
    }
}
