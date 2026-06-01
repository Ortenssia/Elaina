use serde::{Deserialize, Serialize};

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
