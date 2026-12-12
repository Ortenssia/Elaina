use crate::{AppError, Result};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::path::Path;

pub use crate::interface::character_types::{
    CharacterDescriptor, ExpressionMap, HitRect, HitZone, OutfitDescriptor, OutfitRenderConfig,
    OutfitVoiceGroups, VoiceDescriptor,
};

pub(crate) const CHARACTER_ENTRY_RELATIVE_PATH: &str = "Persona/elaina.yaml";
const CHARACTER_ENTRY_VERSION: u32 = 3;

pub(crate) fn normalize_skin_path(skin_path: &str) -> Result<String> {
    let normalized = skin_path.trim().replace('\\', "/");
    if normalized.is_empty() || normalized.starts_with('/') {
        return Err(AppError::Parse("Skin path must be relative".into()));
    }

    let segments: Vec<&str> = normalized.split('/').collect();
    if segments.iter().any(|segment| {
        segment.is_empty() || *segment == "." || *segment == ".." || segment.contains(':')
    }) {
        return Err(AppError::Parse(
            "Skin path contains invalid components".into(),
        ));
    }

    // Canonical format: Avatars/<avatar_id> (or Avatars/<avatar_id>/manifest.json)
    if segments.first() == Some(&"Avatars") {
        if segments.len() == 2 {
            return Ok(format!("Avatars/{}", segments[1]));
        }
        if segments.len() == 3 && segments[2].eq_ignore_ascii_case("manifest.json") {
            return Ok(format!("Avatars/{}", segments[1]));
        }
        return Err(AppError::Parse(
            "Avatar path must be Avatars/<avatar_id>".into(),
        ));
    }

    // Legacy compatibility input (normalized to Avatars/<id> via legacy_aliases during resolution)
    if segments.first() == Some(&"Clothing") && normalized.to_ascii_lowercase().ends_with(".psd") {
        return Ok(segments.join("/"));
    }

    Err(AppError::Parse(
        "Skin path must identify an avatar under Avatars/<id>".into(),
    ))
}

#[derive(Debug, Deserialize)]
struct AvatarManifestSummary {
    id: String,
    name: String,
    display_name: String,
    #[serde(default)]
    order: i32,
    #[serde(default)]
    legacy_aliases: Vec<String>,
    #[serde(default)]
    lore: AvatarLoreSummary,
    #[serde(default)]
    voice: AvatarVoiceSummary,
    #[serde(default)]
    hit_zones: Vec<HitZone>,
    #[serde(default)]
    expression_overrides: std::collections::HashMap<String, String>,
}

#[derive(Debug, Default, Deserialize)]
struct AvatarLoreSummary {
    #[serde(default)]
    summary: String,
    #[serde(default)]
    prompt: String,
    #[serde(default)]
    scope: Vec<String>,
}

#[derive(Debug, Default, Deserialize)]
struct AvatarVoiceSummary {
    #[serde(default)]
    groups: OutfitVoiceGroups,
}

#[derive(Debug, Deserialize)]
struct ExpressionsFile {
    expressions: std::collections::HashMap<String, serde_json::Value>,
}

/// Resolve an avatar identifier (canonical `Avatars/<id>`, bare `<id>`, or legacy
/// `Clothing/<name>/<name>.psd` alias) under a character directory.
pub(crate) fn resolve_avatar_dir_in(
    character_dir: &Path,
    raw_skin_path: &str,
) -> Result<(String, std::path::PathBuf)> {
    let trimmed = raw_skin_path.trim().replace('\\', "/");
    if trimmed.is_empty() {
        return Err(AppError::Config("No avatar configured".into()));
    }
    let avatars_dir = character_dir.join("Avatars");
    if !avatars_dir.is_dir() {
        return Err(AppError::NotFound(format!(
            "Avatars directory not found under {}",
            character_dir.display()
        )));
    }

    // Fast path: canonical Avatars/<id> or bare <id>
    let candidate_id = trimmed
        .strip_prefix("Avatars/")
        .map(|s| s.trim_end_matches("/manifest.json"))
        .unwrap_or(trimmed.as_str());
    if !candidate_id.is_empty()
        && !candidate_id.contains('/')
        && !candidate_id.contains("..")
        && !candidate_id.contains(':')
    {
        let direct = avatars_dir.join(candidate_id);
        if direct.join("manifest.json").is_file() {
            return Ok((candidate_id.to_string(), direct));
        }
    }

    // Alias lookup across Avatars/*/manifest.json (supports legacy Clothing/*.psd config values)
    let needle = trimmed.to_lowercase();
    if let Ok(entries) = std::fs::read_dir(&avatars_dir) {
        for entry in entries.flatten() {
            let dir = entry.path();
            let manifest_path = dir.join("manifest.json");
            if !dir.is_dir() || !manifest_path.is_file() {
                continue;
            }
            let Ok(raw) = std::fs::read_to_string(&manifest_path) else {
                continue;
            };
            let Ok(summary) = serde_json::from_str::<AvatarManifestSummary>(&raw) else {
                continue;
            };
            let matches_alias = summary.id.eq_ignore_ascii_case(&trimmed)
                || summary.name.eq_ignore_ascii_case(&trimmed)
                || summary.display_name == trimmed
                || summary
                    .legacy_aliases
                    .iter()
                    .any(|alias| alias.replace('\\', "/").to_lowercase() == needle);
            if matches_alias {
                return Ok((summary.id, dir));
            }
        }
    }

    Err(AppError::NotFound(format!(
        "Avatar asset does not exist: {trimmed}"
    )))
}

fn load_avatars(dir: &Path) -> Result<Vec<OutfitDescriptor>> {
    let avatars_dir = dir.join("Avatars");
    if !avatars_dir.is_dir() {
        return Err(AppError::Config(format!(
            "Avatars directory missing at {}",
            avatars_dir.display()
        )));
    }
    let mut loaded: Vec<(i32, String, OutfitDescriptor)> = Vec::new();
    for entry in std::fs::read_dir(&avatars_dir).map_err(|error| {
        AppError::Config(format!("Failed to read {}: {error}", avatars_dir.display()))
    })? {
        let entry = entry.map_err(|error| {
            AppError::Config(format!("Failed to inspect {}: {error}", avatars_dir.display()))
        })?;
        let avatar_dir = entry.path();
        if !avatar_dir.is_dir() {
            continue;
        }
        let manifest_path = avatar_dir.join("manifest.json");
        if !manifest_path.is_file() {
            continue;
        }
        let raw = std::fs::read_to_string(&manifest_path).map_err(|error| {
            AppError::Config(format!("Failed to read {}: {error}", manifest_path.display()))
        })?;
        let summary: AvatarManifestSummary = serde_json::from_str(&raw).map_err(|error| {
            AppError::Config(format!(
                "Failed to parse avatar manifest {}: {error}",
                manifest_path.display()
            ))
        })?;
        let skin_lore = if !summary.lore.summary.trim().is_empty() {
            summary.lore.summary
        } else {
            summary.lore.prompt
        };
        let descriptor = OutfitDescriptor {
            id: summary.id.clone(),
            name: summary.name,
            display_name: summary.display_name,
            keywords: summary.lore.scope.clone(),
            skin_lore,
            render_config: OutfitRenderConfig {
                model_path: format!("Avatars/{}", summary.id),
            },
            hit_zones: summary.hit_zones,
            voice_groups: summary.voice.groups,
            lore_scope: summary.lore.scope,
            expression_overrides: ExpressionMap {
                map: summary.expression_overrides,
            },
        };
        loaded.push((summary.order, summary.id, descriptor));
    }
    loaded.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    Ok(loaded.into_iter().map(|(_, _, d)| d).collect())
}

fn load_expressions(dir: &Path) -> Result<ExpressionMap> {
    let expr_path = dir.join("Avatars").join("expressions.json");
    let raw = std::fs::read_to_string(&expr_path).map_err(|error| {
        AppError::Config(format!("Failed to read {}: {error}", expr_path.display()))
    })?;
    let parsed: ExpressionsFile = serde_json::from_str(&raw).map_err(|error| {
        AppError::Config(format!("Failed to parse {}: {error}", expr_path.display()))
    })?;
    let mut map = std::collections::HashMap::with_capacity(parsed.expressions.len());
    for mood in parsed.expressions.keys() {
        let value = if mood == "Normal" {
            "idle".to_string()
        } else {
            mood.to_lowercase()
        };
        map.insert(mood.clone(), value);
    }
    Ok(ExpressionMap { map })
}

impl CharacterDescriptor {
    pub fn load_from_dir<P: AsRef<Path>>(dir: P) -> Result<Self> {
        let dir = dir.as_ref();
        let entry_path = dir.join(CHARACTER_ENTRY_RELATIVE_PATH);
        let entry: CharacterEntryFile = read_required_yaml(&entry_path)?;
        if entry.version != CHARACTER_ENTRY_VERSION {
            return Err(AppError::Config(format!(
                "Unsupported character entry version {} in {}; expected {}",
                entry.version,
                entry_path.display(),
                CHARACTER_ENTRY_VERSION
            )));
        }

        let id = required_text("character.id", entry.character.id, &entry_path)?;
        let name = required_text("character.name", entry.character.name, &entry_path)?;
        let display_name = required_text(
            "character.display_name",
            entry.character.display_name,
            &entry_path,
        )?;
        let system_prompt = required_text(
            "persona.system_prompt",
            entry.persona.system_prompt,
            &entry_path,
        )?;
        let languages = entry
            .character
            .languages
            .into_iter()
            .map(|language| language.trim().to_string())
            .collect::<Vec<_>>();
        if languages.is_empty() || languages.iter().any(String::is_empty) {
            return Err(AppError::Config(format!(
                "character.languages in {} must contain non-empty language ids",
                entry_path.display()
            )));
        }

        let voice = read_required_yaml(&dir.join("Voice").join("voice.yaml"))?;
        let expressions = load_expressions(dir)?;
        let wardrobe = load_avatars(dir)?;

        Ok(CharacterDescriptor {
            id,
            name,
            display_name,
            system_prompt,
            languages,
            voice,
            expressions,
            wardrobe,
            lore_paths: Vec::new(),
            persona_files: vec!["elaina.yaml".to_string()],
        })
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CharacterEntryFile {
    version: u32,
    character: CharacterEntryMetadata,
    persona: PersonaSection,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CharacterEntryMetadata {
    id: String,
    name: String,
    display_name: String,
    languages: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct PersonaSection {
    system_prompt: String,
}

fn read_required_yaml<T: DeserializeOwned>(path: &Path) -> Result<T> {
    let raw = std::fs::read_to_string(path)
        .map_err(|error| AppError::Config(format!("Failed to read {}: {error}", path.display())))?;
    serde_yaml::from_str(&raw)
        .map_err(|error| AppError::Config(format!("Failed to parse {}: {error}", path.display())))
}

fn required_text(field: &str, value: String, path: &Path) -> Result<String> {
    let value = value.trim().to_string();
    if value.is_empty() {
        Err(AppError::Config(format!(
            "{field} in {} must not be empty",
            path.display()
        )))
    } else {
        Ok(value)
    }
}

pub struct Character {
    metadata: crate::interface::object::ObjectMetadata,
    descriptor: CharacterDescriptor,
    active_outfit_id: std::sync::RwLock<String>,
}

impl Character {
    pub fn new(descriptor: CharacterDescriptor) -> Self {
        let metadata = crate::interface::object::ObjectMetadata::new(
            format!("character.{}", descriptor.id),
            crate::interface::object::ObjectType::State,
            descriptor.display_name.clone(),
        );
        let active_outfit_id = std::sync::RwLock::new(
            descriptor
                .wardrobe
                .first()
                .map(|o| o.id.clone())
                .unwrap_or_default(),
        );
        Self {
            metadata,
            descriptor,
            active_outfit_id,
        }
    }
}

impl crate::interface::object::AppObject for Character {
    fn metadata(&self) -> &crate::interface::object::ObjectMetadata {
        &self.metadata
    }

    fn as_character(&self) -> Option<&dyn crate::interface::character::CharacterObject> {
        Some(self)
    }
}

impl crate::interface::character::CharacterObject for Character {
    fn descriptor(&self) -> &CharacterDescriptor {
        &self.descriptor
    }

    fn active_outfit(&self) -> &OutfitDescriptor {
        let active_id = self.active_outfit_id.read().unwrap().clone();
        if let Some(outfit) = self.descriptor.wardrobe.iter().find(|o| o.id == active_id) {
            outfit
        } else {
            self.descriptor
                .wardrobe
                .first()
                .expect("wardrobe must not be empty")
        }
    }

    fn expression_for_mood(&self, mood: &str) -> String {
        self.descriptor
            .expressions
            .map
            .get(mood)
            .cloned()
            .unwrap_or_else(|| "idle".to_string())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CharacterSummary {
    pub id: String,
    pub name: String,
    pub display_name: String,
    pub outfit_count: usize,
    pub languages: Vec<String>,
    pub health: CharacterHealth,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CharacterHealth {
    pub status: CharacterHealthStatus,
    pub issue_count: usize,
    pub issues: Vec<CharacterHealthIssue>,
    pub persona_files: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CharacterHealthStatus {
    Ready,
    Degraded,
    Broken,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CharacterHealthIssue {
    pub code: String,
    pub message: String,
}

pub struct CharacterCatalog {
    pub characters: Vec<Character>,
}

impl CharacterCatalog {
    pub fn scan<P: AsRef<Path>>(characters_dir: P) -> Self {
        let mut characters = Vec::new();
        let dir = characters_dir.as_ref();

        if !dir.exists() {
            return Self { characters };
        }

        let entries = match std::fs::read_dir(dir) {
            Ok(entries) => entries,
            Err(_) => return Self { characters },
        };

        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            if path
                .file_name()
                .map(|name| name.to_string_lossy().starts_with('_'))
                .unwrap_or(false)
            {
                continue;
            }

            let character_entry = path.join(CHARACTER_ENTRY_RELATIVE_PATH);
            if !character_entry.is_file() {
                continue;
            }

            match CharacterDescriptor::load_from_dir(&path) {
                Ok(descriptor) => {
                    characters.push(Character::new(descriptor));
                }
                Err(e) => {
                    tracing::warn!("Failed to load character from {}: {}", path.display(), e);
                }
            }
        }

        Self { characters }
    }

    pub fn summaries(&self) -> Vec<CharacterSummary> {
        self.characters
            .iter()
            .map(|c| CharacterSummary {
                id: c.descriptor.id.clone(),
                name: c.descriptor.name.clone(),
                display_name: c.descriptor.display_name.clone(),
                outfit_count: c.descriptor.wardrobe.len(),
                languages: c.descriptor.languages.clone(),
                health: c.health(),
            })
            .collect()
    }

    pub fn find(&self, id: &str) -> Option<&Character> {
        self.characters.iter().find(|c| c.descriptor.id == id)
    }

    pub fn first_id(&self) -> Option<String> {
        self.characters.first().map(|c| c.descriptor.id.clone())
    }
}

impl Character {
    pub fn health(&self) -> CharacterHealth {
        character_health(&self.descriptor)
    }
}

fn character_health(desc: &CharacterDescriptor) -> CharacterHealth {
    let mut issues = Vec::new();

    if desc.system_prompt.trim().is_empty() {
        issues.push(CharacterHealthIssue {
            code: "missing_system_prompt".into(),
            message: "Persona/elaina.yaml must provide persona.system_prompt".into(),
        });
    }
    if desc.languages.is_empty() {
        issues.push(CharacterHealthIssue {
            code: "missing_languages".into(),
            message: "Persona/elaina.yaml must declare at least one character language".into(),
        });
    }
    if desc.wardrobe.is_empty() {
        issues.push(CharacterHealthIssue {
            code: "missing_wardrobe".into(),
            message: "Avatars/*/manifest.json should define at least one avatar".into(),
        });
    }
    if desc.expressions.map.is_empty() {
        issues.push(CharacterHealthIssue {
            code: "missing_expressions".into(),
            message: "Avatars/expressions.json should define mood mappings".into(),
        });
    }

    let status = if issues.iter().any(|issue| {
        matches!(
            issue.code.as_str(),
            "missing_system_prompt" | "missing_wardrobe"
        )
    }) {
        CharacterHealthStatus::Broken
    } else if issues.is_empty() {
        CharacterHealthStatus::Ready
    } else {
        CharacterHealthStatus::Degraded
    };

    CharacterHealth {
        status,
        issue_count: issues.len(),
        issues,
        persona_files: desc.persona_files.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infra::loader::paths::get_project_root;
    use crate::interface::character::CharacterObject;
    use crate::interface::object::AppObject;
    use std::fs;
    use std::path::PathBuf;

    fn temporary_character_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "elaina_character_persona_{}_{}_{}",
            label,
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("system clock")
                .as_nanos()
        ));
        fs::create_dir_all(&dir).expect("create temporary character directory");
        dir
    }

    fn write_minimal_character_layout(dir: &Path) {
        fs::create_dir_all(dir.join("Persona")).expect("create Persona directory");
        fs::create_dir_all(dir.join("Avatars/default")).expect("create Avatars directory");
        fs::create_dir_all(dir.join("Voice")).expect("create Voice directory");
        fs::write(
            dir.join(CHARACTER_ENTRY_RELATIVE_PATH),
            "version: 3\ncharacter:\n  id: test\n  name: Test\n  display_name: Test Character\n  languages: [zh]\npersona:\n  system_prompt: base persona\n",
        )
        .expect("write character entry");
        fs::write(
            dir.join("Avatars/expressions.json"),
            r#"{"expressions":{"Normal":{},"Happy":{}}}"#,
        )
        .expect("write expressions");
        fs::write(
            dir.join("Avatars/default/manifest.json"),
            r#"{"id":"default","name":"Default","display_name":"Default","order":0,"backend":"layered_2d","lore":{"summary":"","prompt":"","description":"Default","scope":[]},"voice":{"default_mood":"Normal","speed":1.0,"style_weight":1.0,"groups":{}},"hit_zones":[],"expression_overrides":{},"canvas":{"width":512,"height":768},"preview":"assets/preview.png","rig":{"bones":[],"layers":[]},"variants":{}}"#,
        )
        .expect("write avatar manifest");
        fs::write(
            dir.join("Voice/voice.yaml"),
            "preferred_provider: style_bert\nref_audio_map: {}\nstyle_overrides: {}\nspeed_overrides: {}\n",
        )
        .expect("write voice descriptor");
    }

    #[test]
    fn test_load_character_descriptor() {
        let root = get_project_root();
        let char_dir = root.join("Characters").join("Elaina");
        if char_dir.exists() {
            let desc = CharacterDescriptor::load_from_dir(&char_dir).unwrap();
            assert_eq!(desc.id, "elaina");
            assert_eq!(desc.name, "Elaina");
            assert!(!desc.system_prompt.is_empty());
            assert!(desc.languages.contains(&"zh".to_string()));
            assert_eq!(desc.persona_files, vec!["elaina.yaml"]);
            assert!(desc.system_prompt.contains("# 基础身份"));
            assert!(!desc.system_prompt.contains("## 输出格式"));
            assert!(!desc.system_prompt.contains("web_search"));

            let character = Character::new(desc);
            assert_eq!(character.id(), "character.elaina");
            assert!(!character.active_outfit().id.is_empty());
            assert!(character
                .active_outfit()
                .render_config
                .model_path
                .replace('\\', "/")
                .starts_with("Avatars/"));
            assert_eq!(character.expression_for_mood("Normal"), "idle");
            assert_ne!(character.health().status, CharacterHealthStatus::Broken);
        }
    }

}
