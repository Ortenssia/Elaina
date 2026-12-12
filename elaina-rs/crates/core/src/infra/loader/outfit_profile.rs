use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::infra::loader::paths::get_project_root;
use crate::{AppError, Result};

// ── Types ────────────────────────────────────────────────────────────────

/// Bounded semantic voice defaults for an outfit.
///
/// - `default_mood`: used when the turn mood is neutral-like (`Normal`, `Proud`,
///   `Gentle`, or empty). Explicit emotional turns (`Happy`, `Angry`, `Sad`,
///   `Scared`, `Surprised`) retain their turn mood.
/// - `speed`: provider-neutral multiplier (clamped 0.75..1.25).
/// - `style_weight`: applied only by Style-Bert (clamped 0.0..2.0).
/// - `rhythm_variation`, `voice_variation`, and `pause_variation`: semantic
///   Style-Bert detail controls with conservative bounded defaults.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OutfitVoiceProfile {
    #[serde(default = "default_voice_mood")]
    pub default_mood: String,
    #[serde(default = "default_voice_speed")]
    pub speed: f64,
    #[serde(default = "default_style_weight")]
    pub style_weight: f64,
    #[serde(default = "default_rhythm_variation")]
    pub rhythm_variation: f64,
    #[serde(default = "default_voice_variation")]
    pub voice_variation: f64,
    #[serde(default = "default_pause_variation")]
    pub pause_variation: f64,
}

/// Complete editable outfit persona and voice profile.
///
/// Backward-compatible with legacy `skin_lore.yaml` files that only contain
/// `skin_prompt` and `description` — the `voice` section is optional.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OutfitProfile {
    #[serde(default)]
    pub skin_prompt: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub voice: Option<OutfitVoiceProfile>,
}

// ── Defaults ─────────────────────────────────────────────────────────────

fn default_voice_mood() -> String {
    "Neutral".to_string()
}

fn default_voice_speed() -> f64 {
    1.0
}

fn default_style_weight() -> f64 {
    1.2
}

fn default_rhythm_variation() -> f64 {
    0.2
}

fn default_voice_variation() -> f64 {
    0.6
}

fn default_pause_variation() -> f64 {
    0.8
}

// ── Validation ──────────────────────────────────────────────────────────

const SUPPORTED_MOODS: &[&str] = &[
    "Neutral",
    "Happy",
    "Sad",
    "Angry",
    "Scared",
    "Surprised",
    "Gentle",
    "Proud",
];

impl OutfitVoiceProfile {
    /// Validate and clamp all fields to their allowed ranges.
    pub fn sanitize(mut self) -> Self {
        if !SUPPORTED_MOODS
            .iter()
            .any(|m| m.eq_ignore_ascii_case(&self.default_mood))
        {
            self.default_mood = "Neutral".to_string();
        } else {
            // Normalize to title case
            let lower = self.default_mood.to_lowercase();
            if let Some(canonical) = SUPPORTED_MOODS
                .iter()
                .find(|m| m.eq_ignore_ascii_case(&lower))
            {
                self.default_mood = canonical.to_string();
            }
        }
        self.speed = if self.speed.is_finite() {
            self.speed.clamp(0.75, 1.25)
        } else {
            default_voice_speed()
        };
        self.style_weight = if self.style_weight.is_finite() {
            self.style_weight.clamp(0.0, 2.0)
        } else {
            default_style_weight()
        };
        self.rhythm_variation = if self.rhythm_variation.is_finite() {
            self.rhythm_variation.clamp(0.0, 1.0)
        } else {
            default_rhythm_variation()
        };
        self.voice_variation = if self.voice_variation.is_finite() {
            self.voice_variation.clamp(0.1, 2.0)
        } else {
            default_voice_variation()
        };
        self.pause_variation = if self.pause_variation.is_finite() {
            self.pause_variation.clamp(0.1, 2.0)
        } else {
            default_pause_variation()
        };
        self
    }
}

impl OutfitProfile {
    /// Validate lengths and return a sanitized copy.
    pub fn sanitize(mut self) -> Self {
        truncate_utf8(&mut self.skin_prompt, 4096);
        truncate_utf8(&mut self.description, 512);
        if let Some(voice) = self.voice {
            self.voice = Some(voice.sanitize());
        }
        self
    }
}

fn truncate_utf8(value: &mut String, max_bytes: usize) {
    if value.len() <= max_bytes {
        return;
    }
    let mut end = max_bytes;
    while !value.is_char_boundary(end) {
        end -= 1;
    }
    value.truncate(end);
}

// ── Load ────────────────────────────────────────────────────────────────

fn validate_character_id(character_id: &str) -> Result<&str> {
    let character_id = character_id.trim();
    if character_id.is_empty()
        || character_id == "."
        || character_id == ".."
        || character_id.contains(['/', '\\', ':'])
    {
        return Err(AppError::Parse("Invalid character id".into()));
    }
    Ok(character_id)
}

fn character_directory(root: &Path, character_id: &str) -> Result<PathBuf> {
    let character_id = validate_character_id(character_id)?;
    let characters_dir = root.join("Characters");
    for entry in std::fs::read_dir(&characters_dir)? {
        let entry = entry?;
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        if entry
            .file_name()
            .to_string_lossy()
            .eq_ignore_ascii_case(character_id)
        {
            return Ok(path);
        }

        let descriptor_path =
            path.join(crate::infra::loader::character::CHARACTER_ENTRY_RELATIVE_PATH);
        let Ok(content) = std::fs::read_to_string(descriptor_path) else {
            continue;
        };
        let Ok(value) = serde_yaml::from_str::<serde_yaml::Value>(&content) else {
            continue;
        };
        if value
            .get("character")
            .and_then(|character| character.get("id"))
            .and_then(serde_yaml::Value::as_str)
            .is_some_and(|id| id.eq_ignore_ascii_case(character_id))
        {
            return Ok(path);
        }
    }
    Err(AppError::NotFound(format!(
        "Character directory not found: {character_id}"
    )))
}

fn resolve_skin_dir_for_character(character_id: &str, skin_path: &str) -> Result<PathBuf> {
    resolve_skin_dir_for_character_at(&get_project_root(), character_id, skin_path)
}

fn resolve_existing_skin_dir(character_dir: &Path, skin_path: &str) -> Option<PathBuf> {
    crate::infra::loader::character::resolve_avatar_dir_in(character_dir, skin_path)
        .ok()
        .map(|(_, dir)| dir)
}

fn resolve_skin_dir_for_character_at(
    root: &Path,
    character_id: &str,
    skin_path: &str,
) -> Result<PathBuf> {
    let normalized = crate::infra::loader::character::normalize_skin_path(skin_path)?;
    let character_dir = character_directory(root, character_id)?;
    resolve_existing_skin_dir(&character_dir, &normalized).ok_or_else(|| {
        AppError::NotFound(format!(
            "Avatar asset does not exist: {character_id}/{normalized}"
        ))
    })
}

fn resolve_skin_dir(skin_path: &str) -> Result<PathBuf> {
    resolve_skin_dir_at(&get_project_root(), skin_path)
}

fn resolve_skin_dir_at(root: &Path, skin_path: &str) -> Result<PathBuf> {
    let normalized = crate::infra::loader::character::normalize_skin_path(skin_path)?;
    let characters_dir = root.join("Characters");
    let mut matches = Vec::new();
    for entry in std::fs::read_dir(&characters_dir)? {
        let entry = entry?;
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        if let Some(skin_dir) = resolve_existing_skin_dir(&path, &normalized) {
            matches.push(skin_dir);
        }
    }
    match matches.as_slice() {
        [skin_dir] => Ok(skin_dir.clone()),
        [] => Err(AppError::NotFound(format!(
            "Avatar asset does not exist: {normalized}"
        ))),
        _ => Err(AppError::Config(format!(
            "Avatar path is ambiguous across characters: {normalized}"
        ))),
    }
}

/// Load the outfit profile for a given character and skin path.
///
/// Returns `Ok(OutfitProfile)` with defaults for missing fields.
/// Returns `Err` only on I/O or parse errors (malformed YAML).
pub fn load_outfit_profile(skin_path: &str) -> Result<OutfitProfile> {
    load_outfit_profile_from_dir(resolve_skin_dir(skin_path)?)
}

pub fn load_outfit_profile_for_character(
    character_id: &str,
    skin_path: &str,
) -> Result<OutfitProfile> {
    load_outfit_profile_from_dir(resolve_skin_dir_for_character(character_id, skin_path)?)
}

#[cfg(test)]
fn load_outfit_profile_for_character_at(
    root: &Path,
    character_id: &str,
    skin_path: &str,
) -> Result<OutfitProfile> {
    load_outfit_profile_from_dir(resolve_skin_dir_for_character_at(
        root,
        character_id,
        skin_path,
    )?)
}

fn load_outfit_profile_from_dir(avatar_dir: PathBuf) -> Result<OutfitProfile> {
    let manifest_path = avatar_dir.join("manifest.json");
    if manifest_path.is_file() {
        let content = std::fs::read_to_string(&manifest_path)?;
        let doc: serde_json::Value = serde_json::from_str(&content).map_err(|error| {
            AppError::Config(format!(
                "Failed to parse avatar manifest at {}: {error}",
                manifest_path.display()
            ))
        })?;
        let lore = doc.get("lore");
        let prompt = lore
            .and_then(|v| v.get("prompt"))
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .or_else(|| lore.and_then(|v| v.get("summary")).and_then(|v| v.as_str()))
            .unwrap_or_default()
            .to_string();
        let description = lore
            .and_then(|v| v.get("description"))
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string();
        let voice = doc.get("voice").and_then(|v| {
            let default_mood = v
                .get("default_mood")
                .and_then(|m| m.as_str())
                .unwrap_or("Normal")
                .to_string();
            let speed = v.get("speed").and_then(|n| n.as_f64()).unwrap_or(1.0);
            let style_weight = v.get("style_weight").and_then(|n| n.as_f64()).unwrap_or(1.0);
            let rhythm_variation = v
                .get("rhythm_variation")
                .and_then(|n| n.as_f64())
                .unwrap_or(0.2);
            let voice_variation = v
                .get("voice_variation")
                .and_then(|n| n.as_f64())
                .unwrap_or(0.6);
            let pause_variation = v
                .get("pause_variation")
                .and_then(|n| n.as_f64())
                .unwrap_or(0.8);
            Some(OutfitVoiceProfile {
                default_mood,
                speed,
                style_weight,
                rhythm_variation,
                voice_variation,
                pause_variation,
            })
        });
        return Ok(OutfitProfile {
            skin_prompt: prompt,
            description,
            voice,
        }
        .sanitize());
    }

    Ok(OutfitProfile {
        skin_prompt: String::new(),
        description: String::new(),
        voice: None,
    })
}

// ── Persist ──────────────────────────────────────────────────────────────

/// Atomically save an outfit profile to the character's skin directory.
///
/// Writes to a temporary file first, then renames atomically.
/// Does NOT emit any UI events or mutate WardrobeState.
pub fn save_outfit_profile(skin_path: &str, profile: &OutfitProfile) -> Result<()> {
    save_outfit_profile_to_dir(resolve_skin_dir(skin_path)?, profile)
}

pub fn save_outfit_profile_for_character(
    character_id: &str,
    skin_path: &str,
    profile: &OutfitProfile,
) -> Result<()> {
    save_outfit_profile_to_dir(
        resolve_skin_dir_for_character(character_id, skin_path)?,
        profile,
    )
}

#[cfg(test)]
fn save_outfit_profile_for_character_at(
    root: &Path,
    character_id: &str,
    skin_path: &str,
    profile: &OutfitProfile,
) -> Result<()> {
    save_outfit_profile_to_dir(
        resolve_skin_dir_for_character_at(root, character_id, skin_path)?,
        profile,
    )
}

fn save_outfit_profile_to_dir(avatar_dir: PathBuf, profile: &OutfitProfile) -> Result<()> {
    let target_path = avatar_dir.join("manifest.json");
    let raw = std::fs::read_to_string(&target_path).map_err(|e| {
        AppError::NotFound(format!(
            "Cannot save outfit profile; manifest not found at {}: {e}",
            target_path.display()
        ))
    })?;
    let mut doc: serde_json::Value = serde_json::from_str(&raw).map_err(|e| {
        AppError::Config(format!(
            "Failed to parse avatar manifest at {}: {e}",
            target_path.display()
        ))
    })?;

    let sanitized = profile.clone().sanitize();
    if let Some(root_obj) = doc.as_object_mut() {
        let lore_obj = root_obj
            .entry("lore")
            .or_insert_with(|| serde_json::json!({}));
        if let Some(lore) = lore_obj.as_object_mut() {
            lore.insert(
                "prompt".to_string(),
                serde_json::Value::String(sanitized.skin_prompt.clone()),
            );
            lore.insert(
                "description".to_string(),
                serde_json::Value::String(sanitized.description.clone()),
            );
        }
        if let Some(voice_cfg) = sanitized.voice {
            let voice_obj = root_obj
                .entry("voice")
                .or_insert_with(|| serde_json::json!({}));
            if let Some(voice) = voice_obj.as_object_mut() {
                voice.insert(
                    "default_mood".to_string(),
                    serde_json::Value::String(voice_cfg.default_mood),
                );
                voice.insert("speed".to_string(), serde_json::json!(voice_cfg.speed));
                voice.insert(
                    "style_weight".to_string(),
                    serde_json::json!(voice_cfg.style_weight),
                );
                voice.insert(
                    "rhythm_variation".to_string(),
                    serde_json::json!(voice_cfg.rhythm_variation),
                );
                voice.insert(
                    "voice_variation".to_string(),
                    serde_json::json!(voice_cfg.voice_variation),
                );
                voice.insert(
                    "pause_variation".to_string(),
                    serde_json::json!(voice_cfg.pause_variation),
                );
            }
        }
    }

    let tmp_path = avatar_dir.join(format!(
        ".manifest.{}.tmp",
        crate::interface::new_protocol_id("write")
    ));
    let json_content = format!(
        "{}\n",
        serde_json::to_string_pretty(&doc).map_err(|e| {
            crate::AppError::Config(format!("Failed to serialize avatar manifest: {e}"))
        })?
    );

    let result = (|| -> Result<()> {
        let mut file = std::fs::File::create(&tmp_path)?;
        file.write_all(json_content.as_bytes())?;
        file.sync_all()?;
        std::fs::rename(&tmp_path, &target_path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp_path);
    }
    result
}

// ── Tests ────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture_root(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "elaina_outfit_profile_{}_{}",
            std::process::id(),
            name
        ));
        let _ = std::fs::remove_dir_all(&root);
        root
    }

    #[test]
    fn test_voice_profile_sanitize_replaces_non_finite_numbers() {
        let p = OutfitVoiceProfile {
            default_mood: "Neutral".into(),
            speed: f64::NAN,
            style_weight: f64::INFINITY,
            rhythm_variation: f64::NAN,
            voice_variation: f64::INFINITY,
            pause_variation: f64::NEG_INFINITY,
        }
        .sanitize();
        assert_eq!(p.speed, 1.0);
        assert_eq!(p.style_weight, 1.2);
        assert_eq!(p.rhythm_variation, 0.2);
        assert_eq!(p.voice_variation, 0.6);
        assert_eq!(p.pause_variation, 0.8);
    }

    #[test]
    fn test_load_rejects_invalid_or_missing_skin_paths() {
        assert!(load_outfit_profile("../../../Config/setting.yaml").is_err());
        assert!(load_outfit_profile("../Other/skin.psd").is_err());
        assert!(load_outfit_profile("Clothing/nonexistent/skin.psd").is_err());
    }

    #[test]
    fn test_round_trip_preserves_fields() {
        let original = OutfitProfile {
            skin_prompt: "Test scene: a quiet library.".into(),
            description: "テストシーン".into(),
            voice: Some(OutfitVoiceProfile {
                default_mood: "Gentle".into(),
                speed: 0.85,
                style_weight: 1.0,
                rhythm_variation: 0.35,
                voice_variation: 0.55,
                pause_variation: 0.75,
            }),
        };

        let yaml = serde_yaml::to_string(&original).expect("serialize");
        let deserialized: OutfitProfile = serde_yaml::from_str(&yaml).expect("deserialize");

        assert_eq!(deserialized.skin_prompt, original.skin_prompt);
        assert_eq!(deserialized.description, original.description);
        let voice = deserialized.voice.expect("voice present");
        assert_eq!(voice.default_mood, "Gentle");
        assert!((voice.speed - 0.85).abs() < 1e-6);
        assert!((voice.style_weight - 1.0).abs() < 1e-6);
        assert!((voice.rhythm_variation - 0.35).abs() < 1e-6);
        assert!((voice.voice_variation - 0.55).abs() < 1e-6);
        assert!((voice.pause_variation - 0.75).abs() < 1e-6);
    }

    #[test]
    fn test_round_trip_atomic_write_and_read() {
        use std::fs;
        let root = fixture_root("round_trip");
        let temp_skin = "Avatars/test_outfit";
        let avatar_dir = root
            .join("Characters")
            .join("Elaina")
            .join("Avatars")
            .join("test_outfit");
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&avatar_dir).expect("create fixture");
        fs::write(
            avatar_dir.join("manifest.json"),
            r#"{"id":"test_outfit","name":"Test","display_name":"测试","order":0,"backend":"layered_2d","lore":{"summary":"","prompt":"previous","description":"old","scope":[]},"voice":{"default_mood":"Normal","speed":1.0,"style_weight":1.0,"groups":{}},"hit_zones":[],"expression_overrides":{},"canvas":{"width":512,"height":512},"preview":"assets/preview.png","rig":{"bones":[],"layers":[]},"variants":{}}"#,
        )
        .expect("write fixture manifest");

        let profile = OutfitProfile {
            skin_prompt: "Atomic test persona.".into(),
            description: "Atomic Test".into(),
            voice: Some(OutfitVoiceProfile {
                default_mood: "Proud".into(),
                speed: 0.9,
                style_weight: 1.5,
                rhythm_variation: 0.2,
                voice_variation: 0.6,
                pause_variation: 0.8,
            }),
        };

        save_outfit_profile_for_character_at(&root, "elaina", temp_skin, &profile).expect("save");
        let loaded = load_outfit_profile_for_character_at(&root, "elaina", temp_skin)
            .expect("load after save");
        assert_eq!(loaded.skin_prompt, profile.skin_prompt);
        assert_eq!(loaded.description, profile.description);
        let voice = loaded.voice.expect("voice saved");
        assert_eq!(voice.default_mood, "Proud");
        assert!((voice.speed - 0.9).abs() < 1e-6);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn test_avatar_resolves_canonical_and_legacy_alias() {
        use std::fs;
        let root = fixture_root("avatar_alias");
        let avatar_dir = root.join("Characters").join("Elaina").join("Avatars").join("classic");
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&avatar_dir).expect("create avatar dir");
        fs::write(
            avatar_dir.join("manifest.json"),
            r#"{"id":"classic","name":"Classic","display_name":"经典","order":0,"backend":"layered_2d","legacy_aliases":["Clothing/经典/经典.psd"],"lore":{"summary":"","prompt":"经典魔女装","description":"经典灰之魔女","scope":[]},"voice":{"default_mood":"Proud","speed":1.0,"style_weight":1.0,"groups":{}},"hit_zones":[],"expression_overrides":{},"canvas":{"width":1664,"height":2496},"preview":"assets/preview.png","rig":{"bones":[],"layers":[]},"variants":{}}"#,
        )
        .expect("write manifest");

        let canonical = load_outfit_profile_for_character_at(&root, "elaina", "Avatars/classic")
            .expect("canonical Avatars/classic must load");
        assert_eq!(canonical.description, "经典灰之魔女");

        let legacy = load_outfit_profile_for_character_at(&root, "elaina", "Clothing/经典/经典.psd")
            .expect("legacy Clothing alias must resolve");
        assert_eq!(legacy.skin_prompt, "经典魔女装");

        let _ = fs::remove_dir_all(&root);
    }
}
