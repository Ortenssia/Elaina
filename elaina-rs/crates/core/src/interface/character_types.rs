use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

// ── Hit-test / interaction types ──────────────────────────────────────

/// Hit-test rectangle for desktop click-through regions.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct HitRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// A named clickable zone on the character, e.g. headpat area.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct HitZone {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub rect: Option<HitRect>,
    #[serde(default = "default_reaction_type")]
    pub reaction_type: String,
    #[serde(default)]
    pub dialogue_keys: Vec<String>,
}

fn default_reaction_type() -> String {
    "voice".to_string()
}

/// Voice groups keyed by interaction type (headpat, badge, click, idle).
#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct OutfitVoiceGroups {
    #[serde(default)]
    pub headpat: Vec<String>,
    #[serde(default)]
    pub badge: Vec<String>,
    #[serde(default)]
    pub click: Vec<String>,
    #[serde(default)]
    pub idle: Vec<String>,
}

// ── Character descriptor types (shared data contracts) ─────────────────

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct ExpressionMap {
    #[serde(flatten)]
    pub map: HashMap<String, String>,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct OutfitRenderConfig {
    pub model_path: String,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct VoiceDescriptor {
    pub preferred_provider: String,
    pub ref_audio_map: HashMap<String, PathBuf>,
    pub style_overrides: HashMap<String, String>,
    pub speed_overrides: HashMap<String, f64>,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct OutfitDescriptor {
    pub id: String,
    pub name: String,
    pub display_name: String,
    pub skin_lore: String,
    pub render_config: OutfitRenderConfig,
    #[serde(default)]
    pub hit_zones: Vec<HitZone>,
    #[serde(default)]
    pub voice_groups: OutfitVoiceGroups,
    #[serde(default)]
    pub lore_scope: Vec<String>,
    #[serde(default)]
    pub expression_overrides: ExpressionMap,
    #[serde(default)]
    pub keywords: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct BehaviorDescriptor {
    #[serde(default)]
    pub roast_config: serde_json::Value,
    #[serde(default)]
    pub interaction_patterns: serde_json::Value,
}

fn deserialize_present_persona_sources<'de, D>(
    deserializer: D,
) -> Result<Option<Vec<String>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Option::<Vec<String>>::deserialize(deserializer)?
        .map(Some)
        .ok_or_else(|| serde::de::Error::custom("persona_sources must be a sequence, not null"))
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct CharacterDescriptor {
    pub id: String,
    pub name: String,
    pub display_name: String,
    pub system_prompt: String,
    pub languages: Vec<String>,
    #[serde(default)]
    pub voice: VoiceDescriptor,
    #[serde(default)]
    pub expressions: ExpressionMap,
    #[serde(default)]
    pub wardrobe: Vec<OutfitDescriptor>,
    #[serde(default)]
    pub behavior: BehaviorDescriptor,
    #[serde(default)]
    pub lore_paths: Vec<PathBuf>,
    #[serde(
        default,
        deserialize_with = "deserialize_present_persona_sources",
        skip_serializing_if = "Option::is_none"
    )]
    pub persona_sources: Option<Vec<String>>,
    #[serde(default, skip_serializing)]
    pub persona_files: Vec<String>,
}
