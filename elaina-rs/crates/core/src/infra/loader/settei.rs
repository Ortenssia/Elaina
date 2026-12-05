//! Single-character Elaina official Visual Settei loader and prompt/reference compiler.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::infra::loader::paths::get_project_root;
use crate::infra::providers::image_generation::ReferenceImageInput;
use crate::{AppError, Result};

const SETTEI_REL_PARTS: &[&str] = &["Characters", "Elaina", "Settei", "settei.yaml"];

/// Rendering intent determines whether to lock Elaina's anatomy/wardrobe or emit an empty backdrop.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SetteiRenderMode {
    EmptyBackdrop,
    EventCg,
    CharacterIllustration,
    PortraitSprite,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BackdropLighting {
    DaylightStorybook,
    TwilightNostalgic,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ElainaSetteiDoc {
    pub schema: String,
    pub character_id: String,
    pub canonical_names: BTreeMap<String, String>,
    #[serde(default)]
    pub reference_slots: BTreeMap<String, SetteiRefSlot>,
    pub immutable_anatomy_locks: serde_yaml::Value,
    pub wardrobe_states: BTreeMap<String, WardrobeStateSpec>,
    #[serde(default)]
    pub desktop_skin_overlays: BTreeMap<String, WardrobeStateSpec>,
    pub color_tokens: BTreeMap<String, ColorTokenSpec>,
    #[serde(default)]
    pub negative_drift_guards: Vec<String>,
    pub world_style_profile: WorldStyleProfile,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorldStyleProfile {
    pub concept_designer: String,
    pub art_director: String,
    pub color_designer: String,
    pub spatial_motifs: Vec<String>,
    pub empty_backdrop_slots: BTreeMap<String, String>,
    pub empty_backdrop_hard_lock: String,
    pub palettes: BTreeMap<String, Vec<WorldSwatch>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorldSwatch {
    pub token: String,
    pub label: String,
    pub hex: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SetteiRefSlot {
    pub path: String,
    pub official_doc_id: String,
    pub role: String,
    #[serde(default)]
    pub attach_in_modes: Vec<String>,
    #[serde(default)]
    pub when_wardrobe: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WardrobeStateSpec {
    #[serde(default)]
    pub match_outfit_keywords: Vec<String>,
    pub prompt_lock: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ColorTokenSpec {
    pub label: String,
    pub hex: String,
    pub rgb: [u8; 3],
    pub region: String,
}

#[derive(Debug, Clone)]
pub struct CompiledDrawingSpec {
    pub compiled_prompt: String,
    pub references: Vec<ReferenceImageInput>,
    pub settei_digest: String,
    pub missing_ref_notices: Vec<String>,
}

pub struct ElainaSetteiCompiler {
    project_root: PathBuf,
    doc: ElainaSetteiDoc,
}

impl ElainaSetteiCompiler {
    pub fn settei_path(project_root: &Path) -> PathBuf {
        SETTEI_REL_PARTS
            .iter()
            .fold(project_root.to_path_buf(), |acc, part| acc.join(part))
    }

    pub fn load_default() -> Result<Self> {
        Self::load_from_root(&get_project_root())
    }

    pub fn try_load_default() -> Result<Option<Self>> {
        Self::try_load_from_root(&get_project_root())
    }

    pub fn try_load_from_root(project_root: &Path) -> Result<Option<Self>> {
        let path = Self::settei_path(project_root);
        if !path.is_file() {
            return Ok(None);
        }
        Self::load_from_root(project_root).map(Some)
    }

    pub fn load_from_root(project_root: &Path) -> Result<Self> {
        let path = Self::settei_path(project_root);
        let raw = std::fs::read_to_string(&path).map_err(|e| {
            AppError::Config(format!("无法读取伊蕾娜官方设定文件 {}: {e}", path.display()))
        })?;
        let doc: ElainaSetteiDoc = serde_yaml::from_str(&raw)
            .map_err(|e| AppError::Parse(format!("解析 {} 失败: {e}", path.display())))?;
        Ok(Self {
            project_root: project_root.to_path_buf(),
            doc,
        })
    }

    /// Infer storybook backdrop lighting preset from scene lighting tag or prompt keywords.
    pub fn infer_lighting(hint: Option<&str>, prompt: &str) -> BackdropLighting {
        let combined = format!(
            "{} {}",
            hint.unwrap_or_default(),
            prompt
        )
        .to_ascii_lowercase();
        let twilight_kws = [
            "dusk", "twilight", "sunset", "night", "evening", "lantern", "amber", "moon",
            "薄暮", "黄昏", "傍晚", "夜景", "暮色", "夜晚", "星空", "月夜", "灯火",
        ];
        if twilight_kws.iter().any(|kw| combined.contains(kw)) {
            BackdropLighting::TwilightNostalgic
        } else {
            BackdropLighting::DaylightStorybook
        }
    }

    /// Compile an uninhabited storybook stage backdrop using Kazumasa Uchio & Hiroshi Gouroku
    /// spatial rules and color tokens without any character foreground.
    pub fn compile_empty_backdrop(
        &self,
        scene_description: &str,
        lighting: BackdropLighting,
    ) -> CompiledDrawingSpec {
        let world = &self.doc.world_style_profile;
        let (palette_key, slot_key) = match lighting {
            BackdropLighting::DaylightStorybook => ("daylight_storybook", "daylight"),
            BackdropLighting::TwilightNostalgic => ("twilight_nostalgic", "twilight"),
        };
        let palette_summary = world
            .palettes
            .get(palette_key)
            .map(|swatches| {
                swatches
                    .iter()
                    .map(|s| format!("{} ({})", s.label, s.hex))
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .unwrap_or_default();

        let motifs = world.spatial_motifs.join("; ");
        let compiled_prompt = format!(
            "[Official Wandering Witch (魔女の旅々) Background Art Direction — Concept Design: {}, Art Direction: {}] \
             {}. Spatial & painterly rules: {motifs}. \
             Canonical palette anchors: {palette_summary}. \
             HARD CONSTRAINT: {}",
            world.concept_designer,
            world.art_director,
            scene_description.trim(),
            world.empty_backdrop_hard_lock
        );

        let mut references = Vec::new();
        let mut missing_ref_notices = Vec::new();
        if let Some(rel) = world.empty_backdrop_slots.get(slot_key) {
            self.try_load_ref_file(slot_key, rel, &mut references, &mut missing_ref_notices);
        }

        let settei_digest = compute_spec_digest(&compiled_prompt, &references);
        CompiledDrawingSpec {
            compiled_prompt,
            references,
            settei_digest,
            missing_ref_notices,
        }
    }

    /// Compile an Elaina scene, or an empty scenic backdrop if the prompt explicitly requests
    /// an uninhabited landscape without Elaina.
    pub fn compile_elaina_scene(
        &self,
        wardrobe_hint: Option<&str>,
        mode: SetteiRenderMode,
        user_scene_prompt: &str,
    ) -> CompiledDrawingSpec {
        if mode == SetteiRenderMode::EmptyBackdrop
            || (wardrobe_hint.map(str::trim).unwrap_or("").is_empty()
                && is_pure_landscape_prompt(user_scene_prompt))
        {
            return self.compile_empty_backdrop(
                user_scene_prompt,
                Self::infer_lighting(None, user_scene_prompt),
            );
        }

        let (wardrobe_key, wardrobe_spec) =
            select_wardrobe_spec(&self.doc, wardrobe_hint, user_scene_prompt);
        let swatches_line = self
            .doc
            .color_tokens
            .values()
            .map(|c| format!("{}={}", c.label, c.hex))
            .collect::<Vec<_>>()
            .join(", ");
        let anatomy_yaml = serde_yaml::to_string(&self.doc.immutable_anatomy_locks)
            .unwrap_or_default()
            .replace('\n', " ");
        let display_name = self
            .doc
            .canonical_names
            .get("ja")
            .map(String::as_str)
            .unwrap_or("イレイナ");

        let mut references = Vec::new();
        let mut missing_ref_notices = Vec::new();
        let mode_tag = format!("{mode:?}");
        for (slot_id, slot) in &self.doc.reference_slots {
            if references.len() >= 4 {
                break;
            }
            let mode_ok =
                slot.attach_in_modes.is_empty() || slot.attach_in_modes.iter().any(|m| m == &mode_tag);
            let wardrobe_ok =
                slot.when_wardrobe.is_empty() || slot.when_wardrobe.iter().any(|w| w == &wardrobe_key);
            if mode_ok && wardrobe_ok {
                self.try_load_ref_file(slot_id, &slot.path, &mut references, &mut missing_ref_notices);
            }
        }

        let ref_instruction = if references.is_empty() {
            String::new()
        } else {
            let desc = references
                .iter()
                .enumerate()
                .map(|(idx, r)| format!("Ref #{}: {} ({})", idx + 1, r.slot_id, r.file_name))
                .collect::<Vec<_>>()
                .join("; ");
            format!(
                " Strictly preserve facial structure, eye hex colors, ahoge/side-locks, and outfit geometry from attached official character sheets [{desc}]."
            )
        };

        let compiled_prompt = format!(
            "Official Wandering Witch (魔女の旅々) anime & light novel art style (Azure & C2C / Takeshi Oda linework, Masato Takagi color design, Kazumasa Uchio painterly background). \
             [Canonical Settei Lock for {display_name} ({}) — Wardrobe: {wardrobe_key}] \
             Anatomy: {anatomy_yaml}. Outfit & Props: {}. \
             Official Color Swatches: {swatches_line}. \
             Scene Action & Framing: {}.{} \
             STRICTLY AVOID: {}.",
            self.doc.character_id,
            wardrobe_spec.prompt_lock,
            user_scene_prompt.trim(),
            ref_instruction,
            self.doc.negative_drift_guards.join(", ")
        );

        let settei_digest = compute_spec_digest(&compiled_prompt, &references);
        CompiledDrawingSpec {
            compiled_prompt,
            references,
            settei_digest,
            missing_ref_notices,
        }
    }

    fn try_load_ref_file(
        &self,
        slot_id: &str,
        rel_path: &str,
        out: &mut Vec<ReferenceImageInput>,
        notices: &mut Vec<String>,
    ) {
        let full = join_rel_path(&self.project_root, rel_path);
        let Ok(bytes) = std::fs::read(&full) else {
            notices.push(format!("未检测到本地官方设定原图 {rel_path}（已降级为纯色值词典锁）"));
            return;
        };
        let mime_type = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            "image/png"
        } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
            "image/jpeg"
        } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
            "image/webp"
        } else {
            notices.push(format!("参考图 {rel_path} 不是有效的 PNG/JPEG/WebP，已跳过"));
            return;
        };
        let file_name = full
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| format!("{slot_id}.png"));
        out.push(ReferenceImageInput {
            slot_id: slot_id.to_string(),
            file_name,
            mime_type,
            bytes,
        });
    }
}

fn join_rel_path(root: &Path, rel: &str) -> PathBuf {
    rel.split(['/', '\\'])
        .filter(|seg| !seg.is_empty())
        .fold(root.to_path_buf(), |acc, seg| acc.join(seg))
}

fn is_pure_landscape_prompt(prompt: &str) -> bool {
    let lower = prompt.to_ascii_lowercase();
    let mentions_elaina = ["elaina", "伊蕾娜", "イレイナ", "灰之魔女", "灰の魔女"]
        .iter()
        .any(|k| lower.contains(k));
    if mentions_elaina {
        return false;
    }
    [
        "纯风景",
        "空镜",
        "无人场景",
        "no character",
        "no human",
        "empty landscape",
        "empty scenery",
        "uninhabited",
    ]
    .iter()
    .any(|k| lower.contains(k))
}

fn match_state_map<'a>(
    map: &'a BTreeMap<String, WardrobeStateSpec>,
    needle_lower: &str,
    exact_first: bool,
) -> Option<(String, &'a WardrobeStateSpec)> {
    if exact_first {
        if let Some((k, v)) = map.iter().find(|(k, _)| k.to_ascii_lowercase() == needle_lower) {
            return Some((k.clone(), v));
        }
    }
    for (k, spec) in map {
        if spec
            .match_outfit_keywords
            .iter()
            .any(|kw| needle_lower.contains(&kw.to_ascii_lowercase()))
        {
            return Some((k.clone(), spec));
        }
    }
    None
}

fn select_wardrobe_spec<'a>(
    doc: &'a ElainaSetteiDoc,
    wardrobe_hint: Option<&str>,
    prompt: &str,
) -> (String, &'a WardrobeStateSpec) {
    if let Some(hint) = wardrobe_hint.map(str::trim).filter(|s| !s.is_empty()) {
        let lower = hint.to_ascii_lowercase();
        if let Some(found) = match_state_map(&doc.wardrobe_states, &lower, true)
            .or_else(|| match_state_map(&doc.desktop_skin_overlays, &lower, true))
        {
            return found;
        }
    }

    let prompt_lower = prompt.to_ascii_lowercase();
    if let Some(found) = match_state_map(&doc.desktop_skin_overlays, &prompt_lower, false) {
        return found;
    }

    let indoor_kws = [
        "hatless", "indoor", "sleeveless", "room", "inn", "室内", "脱帽", "脱袍", "无袖", "旅馆", "房间",
    ];
    if indoor_kws.iter().any(|kw| prompt_lower.contains(kw)) {
        if let Some(spec) = doc.wardrobe_states.get("indoor_hatless_sleeveless") {
            return ("indoor_hatless_sleeveless".to_string(), spec);
        }
    }

    if let Some(spec) = doc.wardrobe_states.get("travel_robed") {
        return ("travel_robed".to_string(), spec);
    }

    doc.wardrobe_states
        .iter()
        .next()
        .map(|(k, v)| (k.clone(), v))
        .expect("settei.yaml must define at least one wardrobe_states entry")
}

fn compute_spec_digest(prompt: &str, refs: &[ReferenceImageInput]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(prompt.as_bytes());
    for r in refs {
        hasher.update(r.slot_id.as_bytes());
        hasher.update(Sha256::digest(&r.bytes));
    }
    format!("{:x}", hasher.finalize())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo_root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("..")
    }

    #[test]
    fn loads_real_elaina_settei_and_routes_dual_states_skins_and_empty_backdrop() {
        let compiler = ElainaSetteiCompiler::load_from_root(&repo_root()).unwrap();
        assert_eq!(compiler.doc.character_id, "elaina");
        assert_eq!(compiler.doc.desktop_skin_overlays.len(), 12);

        let robed = compiler.compile_elaina_scene(
            None,
            SetteiRenderMode::CharacterIllustration,
            "站在晨雾微散的高地石桥上远望城邦",
        );
        assert!(robed.compiled_prompt.contains("Wardrobe: travel_robed"));
        assert!(robed.compiled_prompt.contains("#4D5193"));

        let indoor = compiler.compile_elaina_scene(
            None,
            SetteiRenderMode::EventCg,
            "在暖灯旅馆房间里脱帽整理旅途日记",
        );
        assert!(indoor.compiled_prompt.contains("Wardrobe: indoor_hatless_sleeveless"));
        assert!(!indoor
            .references
            .iter()
            .any(|r| r.slot_id == "robed_standing_anchor"));

        let skin = compiler.compile_elaina_scene(
            Some("school_uniform"),
            SetteiRenderMode::CharacterIllustration,
            "在学院走廊靠窗看书",
        );
        assert!(skin.compiled_prompt.contains("Wardrobe: school_uniform"));
        assert!(!skin
            .references
            .iter()
            .any(|r| r.slot_id == "robed_standing_anchor"));

        let empty = compiler.compile_elaina_scene(
            None,
            SetteiRenderMode::CharacterIllustration,
            "纯风景，薄暮下的山地石砌古城，无人物",
        );
        assert!(empty.compiled_prompt.contains("NO characters"));
        assert!(empty.compiled_prompt.contains("#4A477A"));
        assert!(!empty.compiled_prompt.contains("Canonical Settei Lock"));
    }
}
