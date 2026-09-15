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

fn resolve_skin_dir_for_character_at(
    root: &Path,
    character_id: &str,
    skin_path: &str,
) -> Result<PathBuf> {
    let normalized = crate::infra::loader::character::normalize_skin_path(skin_path)?;
    let character_dir = character_directory(root, character_id)?;
    let asset_path = character_dir.join(Path::new(&normalized));
    if !asset_path.is_file() {
        return Err(AppError::NotFound(format!(
            "Skin asset does not exist: {character_id}/{normalized}"
        )));
    }
    asset_path
        .parent()
        .map(Path::to_path_buf)
        .ok_or_else(|| AppError::Parse(format!("Skin asset has no parent directory: {normalized}")))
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
        let asset_path = path.join(Path::new(&normalized));
        if asset_path.is_file() {
            matches.push(asset_path);
        }
    }
    match matches.as_slice() {
        [asset_path] => asset_path.parent().map(Path::to_path_buf).ok_or_else(|| {
            AppError::Parse(format!("Skin asset has no parent directory: {normalized}"))
        }),
        [] => Err(AppError::NotFound(format!(
            "Skin asset does not exist: {normalized}"
        ))),
        _ => Err(AppError::Config(format!(
            "Skin path is ambiguous across characters: {normalized}"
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

fn load_outfit_profile_from_dir(skin_dir: PathBuf) -> Result<OutfitProfile> {
    let candidates = ["skin_lore.yaml", "persona.yaml", "skin.yaml"];
    for candidate in &candidates {
        let config_path = skin_dir.join(candidate);
        if config_path.exists() {
            let content = std::fs::read_to_string(&config_path)?;
            #[derive(serde::Deserialize)]
            struct LegacySkinConfig {
                #[serde(default)]
                skin_prompt: String,
                #[serde(default)]
                system_prompt: String,
                #[serde(default)]
                description: String,
            }

            let legacy = serde_yaml::from_str::<LegacySkinConfig>(&content).map_err(|error| {
                AppError::Config(format!(
                    "Failed to parse outfit profile at {}: {error}",
                    config_path.display()
                ))
            })?;
            let mut profile = serde_yaml::from_str::<OutfitProfile>(&content).map_err(|error| {
                AppError::Config(format!(
                    "Failed to parse outfit profile at {}: {error}",
                    config_path.display()
                ))
            })?;
            if profile.skin_prompt.trim().is_empty() {
                profile.skin_prompt = if !legacy.skin_prompt.trim().is_empty() {
                    legacy.skin_prompt
                } else if !legacy.system_prompt.trim().is_empty() {
                    legacy.system_prompt
                } else {
                    legacy.description.clone()
                };
            }
            return Ok(profile.sanitize());
        }
    }

    // No overlay file exists — return empty defaults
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

fn save_outfit_profile_to_dir(skin_dir: PathBuf, profile: &OutfitProfile) -> Result<()> {
    let target_path = skin_dir.join("skin_lore.yaml");
    let tmp_path = skin_dir.join(format!(
        ".skin_lore.{}.tmp",
        crate::interface::new_protocol_id("write")
    ));

    let sanitized = profile.clone().sanitize();
    let yaml_content = serde_yaml::to_string(&sanitized)
        .map_err(|e| crate::AppError::Config(format!("Failed to serialize outfit profile: {e}")))?;

    let result = (|| -> Result<()> {
        let mut file = std::fs::File::create(&tmp_path)?;
        file.write_all(yaml_content.as_bytes())?;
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
    fn test_voice_profile_sanitize_clamps_speed() {
        let p = OutfitVoiceProfile {
            default_mood: "Neutral".into(),
            speed: 5.0,
            style_weight: -1.0,
            rhythm_variation: 2.0,
            voice_variation: 0.0,
            pause_variation: 3.0,
        }
        .sanitize();
        assert_eq!(p.speed, 1.25);
        assert_eq!(p.style_weight, 0.0);
        assert_eq!(p.rhythm_variation, 1.0);
        assert_eq!(p.voice_variation, 0.1);
        assert_eq!(p.pause_variation, 2.0);
    }

    #[test]
    fn test_voice_profile_sanitize_normalizes_mood() {
        let p = OutfitVoiceProfile {
            default_mood: "happy".into(),
            speed: 1.0,
            style_weight: 1.2,
            rhythm_variation: 0.2,
            voice_variation: 0.6,
            pause_variation: 0.8,
        }
        .sanitize();
        assert_eq!(p.default_mood, "Happy");

        let p = OutfitVoiceProfile {
            default_mood: "UnknownMood".into(),
            speed: 1.0,
            style_weight: 1.2,
            rhythm_variation: 0.2,
            voice_variation: 0.6,
            pause_variation: 0.8,
        }
        .sanitize();
        assert_eq!(p.default_mood, "Neutral");
    }

    #[test]
    fn test_outfit_profile_sanitize_truncates_long_fields() {
        let long_prompt = "衣".repeat(5000);
        let long_desc = "装".repeat(1000);
        let p = OutfitProfile {
            skin_prompt: long_prompt,
            description: long_desc,
            voice: None,
        }
        .sanitize();
        assert!(p.skin_prompt.len() <= 4096);
        assert!(p.description.len() <= 512);
        assert!(p.skin_prompt.is_char_boundary(p.skin_prompt.len()));
        assert!(p.description.is_char_boundary(p.description.len()));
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
    fn test_tracked_skin_overlays_load_as_profiles() {
        // Read from the two tracked test overlays
        let bookstore =
            load_outfit_profile("Clothing/书店/书店.psd").expect("bookstore profile should load");
        assert!(!bookstore.skin_prompt.is_empty());
        assert_eq!(bookstore.description, "知性阅读系私服");
        let bv = bookstore.voice.expect("bookstore voice profile");
        assert_eq!(bv.default_mood, "Gentle");

        let spring =
            load_outfit_profile("Clothing/春游/春游.psd").expect("spring profile should load");
        assert!(!spring.skin_prompt.is_empty());
        assert!(!spring.description.is_empty());
        let sv = spring.voice.expect("spring voice profile");
        assert_eq!(sv.default_mood, "Gentle");

        let modern = load_outfit_profile("Clothing/现代都市立绘/现代都市立绘.psd")
            .expect("modern city profile should load");
        assert!(modern.skin_prompt.contains("细框眼镜"));
        assert!(modern.skin_prompt.contains("双臂抱在胸前"));
        assert!(!modern.skin_prompt.contains("冰山美人"));
        assert!(!modern.skin_prompt.contains("毒舌御姐"));
        assert!(!modern.skin_prompt.contains("嫌弃"));
        let mv = modern.voice.expect("modern city voice profile");
        assert_eq!(mv.default_mood, "Proud");
        assert_eq!(mv.speed, 0.94);
        assert_eq!(mv.style_weight, 1.35);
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
    fn test_legacy_overlay_without_voice_deserializes_with_defaults() {
        let legacy_yaml = r#"
skin_prompt: |
  Elaina in a cozy bookstore.
description: Bookstore scene
"#;
        let profile: OutfitProfile = serde_yaml::from_str(legacy_yaml).expect("legacy parse");
        assert!(!profile.skin_prompt.is_empty());
        assert_eq!(profile.description, "Bookstore scene");
        assert!(profile.voice.is_none());
    }

    #[test]
    fn test_load_legacy_system_prompt() {
        use std::fs;
        let root = fixture_root("legacy");
        let temp_skin = "Clothing/_test_outfit_legacy/skin.psd";
        let skin_dir = root
            .join("Characters")
            .join("Elaina")
            .join("Clothing")
            .join("_test_outfit_legacy");
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&skin_dir).expect("create fixture");
        fs::write(skin_dir.join("skin.psd"), b"fixture").expect("write fixture PSD");
        fs::write(
            skin_dir.join("skin_lore.yaml"),
            "system_prompt: legacy persona\ndescription: legacy description\n",
        )
        .expect("write legacy profile");

        let loaded = load_outfit_profile_for_character_at(&root, "elaina", temp_skin)
            .expect("load legacy profile");
        assert_eq!(loaded.skin_prompt, "legacy persona");
        assert_eq!(loaded.description, "legacy description");

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn test_round_trip_atomic_write_and_read() {
        use std::fs;
        let root = fixture_root("round_trip");
        let temp_skin = "Clothing/_test_outfit_profile/skin.psd";
        let skin_dir = root
            .join("Characters")
            .join("Elaina")
            .join("Clothing")
            .join("_test_outfit_profile");
        // Clean up if previous test left residue
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&skin_dir).expect("create fixture");
        fs::write(skin_dir.join("skin.psd"), b"fixture").expect("write fixture PSD");
        fs::write(skin_dir.join("skin_lore.yaml"), "skin_prompt: previous\n")
            .expect("write previous profile");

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

        // Clean up
        let _ = fs::remove_dir_all(&root);
    }
}
