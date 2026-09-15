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
    if segments.first() != Some(&"Clothing") || !normalized.to_ascii_lowercase().ends_with(".psd") {
        return Err(AppError::Parse(
            "Skin path must identify a PSD under Clothing/".into(),
        ));
    }
    Ok(segments.join("/"))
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
        let expressions = read_required_yaml(&dir.join("Clothing").join("expressions.yaml"))?;
        let wardrobe = read_required_yaml(&dir.join("Clothing").join("wardrobe.yaml"))?;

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
            message: "Clothing/wardrobe.yaml should define at least one outfit".into(),
        });
    }
    if desc.expressions.map.is_empty() {
        issues.push(CharacterHealthIssue {
            code: "missing_expressions".into(),
            message: "Clothing/expressions.yaml should define mood mappings".into(),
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
        fs::create_dir_all(dir.join("Clothing")).expect("create Clothing directory");
        fs::create_dir_all(dir.join("Voice")).expect("create Voice directory");
        fs::write(
            dir.join(CHARACTER_ENTRY_RELATIVE_PATH),
            "version: 3\ncharacter:\n  id: test\n  name: Test\n  display_name: Test Character\n  languages: [zh]\npersona:\n  system_prompt: base persona\n",
        )
        .expect("write character entry");
        fs::write(
            dir.join("Clothing/expressions.yaml"),
            "Normal: idle\nHappy: smile\n",
        )
        .expect("write expressions");
        fs::write(
            dir.join("Clothing/wardrobe.yaml"),
            "- id: default\n  name: Default\n  display_name: Default\n  skin_lore: ''\n  render_config:\n    model_path: Clothing/Test/test.psd\n",
        )
        .expect("write wardrobe");
        fs::write(
            dir.join("Voice/voice.yaml"),
            "preferred_provider: style_bert\nref_audio_map: {}\nstyle_overrides: {}\nspeed_overrides: {}\n",
        )
        .expect("write voice descriptor");
    }

    #[test]
    fn persona_entry_is_the_only_character_authority() {
        let dir = temporary_character_dir("sole_entry");
        write_minimal_character_layout(&dir);

        let desc = CharacterDescriptor::load_from_dir(&dir).expect("load canonical entry");

        assert_eq!(desc.id, "test");
        assert_eq!(desc.system_prompt, "base persona");
        assert_eq!(desc.persona_files, vec!["elaina.yaml"]);
        assert_eq!(
            desc.expressions.map.get("Normal").map(String::as_str),
            Some("idle")
        );
        fs::remove_dir_all(dir).expect("remove temporary character directory");
    }

    #[test]
    fn missing_or_wrong_version_persona_entry_fails_closed() {
        let missing = temporary_character_dir("missing_entry");
        let error = CharacterDescriptor::load_from_dir(&missing)
            .expect_err("missing canonical entry must fail");
        assert!(
            error.to_string().contains("Persona\\elaina.yaml")
                || error.to_string().contains("Persona/elaina.yaml")
        );
        fs::remove_dir_all(missing).expect("remove missing-entry fixture");

        let wrong = temporary_character_dir("wrong_version");
        write_minimal_character_layout(&wrong);
        let entry = wrong.join(CHARACTER_ENTRY_RELATIVE_PATH);
        let raw = fs::read_to_string(&entry).expect("read entry fixture");
        fs::write(&entry, raw.replacen("version: 3", "version: 2", 1))
            .expect("write wrong version");
        let error = CharacterDescriptor::load_from_dir(&wrong)
            .expect_err("unsupported entry version must fail");
        assert!(error.to_string().contains("expected 3"));
        fs::remove_dir_all(wrong).expect("remove wrong-version fixture");
    }

    #[test]
    fn required_domain_sidecars_fail_closed() {
        for relative_path in [
            "Clothing/wardrobe.yaml",
            "Clothing/expressions.yaml",
            "Voice/voice.yaml",
        ] {
            let dir = temporary_character_dir("missing_sidecar");
            write_minimal_character_layout(&dir);
            fs::remove_file(dir.join(relative_path)).expect("remove required sidecar");
            let error = CharacterDescriptor::load_from_dir(&dir)
                .expect_err("missing required sidecar must fail");
            assert!(
                error
                    .to_string()
                    .contains(relative_path.replace('/', "\\").as_str())
                    || error.to_string().contains(relative_path)
            );
            fs::remove_dir_all(dir).expect("remove sidecar fixture");
        }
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
                .contains("/Clothing/"));
            assert_eq!(character.expression_for_mood("Normal"), "idle");
            assert_ne!(character.health().status, CharacterHealthStatus::Broken);
        }
    }

    #[test]
    fn test_scan_characters_dir() {
        let root = get_project_root();
        let characters_dir = root.join("Characters");
        if characters_dir.exists() {
            let catalog = CharacterCatalog::scan(&characters_dir);
            assert!(
                !catalog.characters.is_empty(),
                "Should find at least one character"
            );

            let summaries = catalog.summaries();
            assert!(summaries.iter().any(|s| s.id == "elaina"));

            let elaina = catalog.find("elaina");
            assert!(elaina.is_some());
        }
    }

    #[test]
    fn test_every_selectable_skin_has_persona_overlay() {
        let root = get_project_root();
        let char_dir = root.join("Characters").join("Elaina");
        let desc = CharacterDescriptor::load_from_dir(&char_dir)
            .expect("tracked Elaina character descriptor must load");
        assert!(
            !desc.wardrobe.is_empty(),
            "Elaina wardrobe must not be empty"
        );

        let mut ids = std::collections::HashSet::new();
        let mut model_paths = std::collections::HashSet::new();
        let mut prompts = std::collections::HashSet::new();
        for outfit in &desc.wardrobe {
            assert!(
                ids.insert(outfit.id.clone()),
                "duplicate outfit id: {}",
                outfit.id
            );
            let model_path = outfit.render_config.model_path.replace('\\', "/");
            assert!(
                model_paths.insert(model_path.clone()),
                "duplicate outfit model path: {}",
                model_path
            );
            let relative = model_path
                .strip_prefix("Characters/Elaina/")
                .expect("Elaina outfit path must stay under Characters/Elaina");
            let overlay_path = char_dir
                .join(
                    std::path::Path::new(relative)
                        .parent()
                        .expect("skin parent"),
                )
                .join("skin_lore.yaml");
            let raw = std::fs::read_to_string(&overlay_path).unwrap_or_else(|error| {
                panic!(
                    "missing overlay for {} at {}: {error}",
                    outfit.id,
                    overlay_path.display()
                )
            });
            let yaml: serde_yaml::Value =
                serde_yaml::from_str(&raw).expect("skin_lore.yaml must be valid YAML");
            let prompt = yaml
                .get("skin_prompt")
                .and_then(serde_yaml::Value::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .unwrap_or_else(|| panic!("{} must define a non-empty skin_prompt", outfit.id));
            assert!(
                prompts.insert(prompt.to_string()),
                "{} duplicates another skin_prompt",
                outfit.id
            );
        }
    }

    #[test]
    fn test_wardrobe_descriptors_match_disk() {
        let root = get_project_root();
        let clothing_dir = root.join("Characters").join("Elaina").join("Clothing");
        let char_dir = root.join("Characters").join("Elaina");
        let desc = CharacterDescriptor::load_from_dir(&char_dir)
            .expect("tracked Elaina character descriptor must load");
        let mut disk_dirs: std::collections::HashSet<String> = std::collections::HashSet::new();
        if let Ok(entries) = std::fs::read_dir(&clothing_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                let has_psd = std::fs::read_dir(&path)
                    .ok()
                    .map(|files| {
                        files.flatten().any(|file| {
                            file.path()
                                .extension()
                                .map(|ext| ext.eq_ignore_ascii_case("psd"))
                                .unwrap_or(false)
                        })
                    })
                    .unwrap_or(false);
                if path.is_dir() && has_psd {
                    if let Some(name) = entry.file_name().to_str() {
                        disk_dirs.insert(name.to_string());
                    }
                }
            }
        }
        if disk_dirs.is_empty() {
            return;
        }

        let mut descriptor_dirs: std::collections::HashSet<String> =
            std::collections::HashSet::new();

        for outfit in &desc.wardrobe {
            let model_path = outfit.render_config.model_path.replace('\\', "/");
            if let Some(clothing_part) = model_path.split("/Clothing/").nth(1) {
                if let Some(dir) = clothing_part.split('/').next() {
                    descriptor_dirs.insert(dir.to_string());
                }
            }
        }

        assert_eq!(
            descriptor_dirs, disk_dirs,
            "wardrobe.yaml descriptors must exactly match locally installed PSD skin directories"
        );
    }
}
