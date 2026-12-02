//! Deterministic scene background & event CG cache keys and manifest model.

use crate::domain::memory::semantic::stable_text_hash;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SceneVisualKind {
    Background,
    EventCg,
}

impl SceneVisualKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Background => "background",
            Self::EventCg => "event_cg",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SceneCacheKey {
    pub kind: SceneVisualKind,
    pub scene_tag: String,
    pub lighting: String,
    pub style_tag: String,
}

impl SceneCacheKey {
    pub fn new(
        kind: SceneVisualKind,
        scene_tag: &str,
        lighting: Option<&str>,
        style_tag: Option<&str>,
    ) -> Self {
        Self {
            kind,
            scene_tag: normalize_token(scene_tag),
            lighting: normalize_token(lighting.unwrap_or("default")),
            style_tag: normalize_token(style_tag.unwrap_or("anime_vn")),
        }
    }

    /// Stable, filename-safe cache key shared across turns and restarts.
    pub fn digest(&self) -> String {
        let canonical = format!(
            "{}|{}|{}|{}",
            self.kind.as_str(),
            self.scene_tag,
            self.lighting,
            self.style_tag
        );
        let slug: String = self
            .scene_tag
            .chars()
            .filter(|ch| ch.is_ascii_alphanumeric() || *ch == '_')
            .take(28)
            .collect();
        let slug = if slug.is_empty() {
            "scene".to_string()
        } else {
            slug
        };
        format!("{}_{}_{}", self.kind.as_str(), slug, stable_text_hash(&canonical))
    }
}

fn normalize_token(raw: &str) -> String {
    raw.trim()
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join("_")
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SceneCacheEntry {
    pub key: String,
    pub kind: SceneVisualKind,
    pub scene_tag: String,
    pub lighting: String,
    pub prompt: String,
    pub file_name: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SceneCacheManifest {
    pub version: u32,
    #[serde(default)]
    pub entries: BTreeMap<String, SceneCacheEntry>,
}

impl SceneCacheManifest {
    pub fn new() -> Self {
        Self {
            version: 1,
            entries: BTreeMap::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scene_cache_key_normalizes_whitespace_and_case() {
        let a = SceneCacheKey::new(
            SceneVisualKind::Background,
            "  Rainy   Inn Room ",
            Some("Warm Lamp"),
            None,
        );
        let b = SceneCacheKey::new(
            SceneVisualKind::Background,
            "rainy inn room",
            Some("warm   lamp"),
            Some("anime_vn"),
        );
        assert_eq!(a.digest(), b.digest());
        assert!(a.digest().starts_with("background_"));
    }

    #[test]
    fn background_and_event_cg_produce_distinct_keys() {
        let bg = SceneCacheKey::new(SceneVisualKind::Background, "rooftop", Some("sunset"), None);
        let cg = SceneCacheKey::new(SceneVisualKind::EventCg, "rooftop", Some("sunset"), None);
        assert_ne!(bg.digest(), cg.digest());
    }
}
