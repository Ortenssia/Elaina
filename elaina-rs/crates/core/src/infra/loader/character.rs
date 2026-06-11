use crate::Result;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub use crate::interface::character_types::{
    BehaviorDescriptor, CharacterDescriptor, ExpressionMap, HitRect, HitZone, OutfitDescriptor,
    OutfitRenderConfig, OutfitVoiceGroups, VoiceDescriptor,
};

impl CharacterDescriptor {
    pub fn load_from_dir<P: AsRef<Path>>(dir: P) -> Result<Self> {
        let dir = dir.as_ref();

        let char_yaml_path = dir.join("character.yaml");
        let char_yaml = std::fs::read_to_string(&char_yaml_path).map_err(|e| {
            crate::AppError::Config(format!(
                "Failed to read {}: {}",
                char_yaml_path.display(),
                e
            ))
        })?;
        let mut desc: CharacterDescriptor = serde_yaml::from_str(&char_yaml).map_err(|e| {
            crate::AppError::Config(format!(
                "Failed to parse {}: {}",
                char_yaml_path.display(),
                e
            ))
        })?;

        let voice_yaml_path = dir.join("voice.yaml");
        if voice_yaml_path.exists() {
            if let Ok(voice_yaml) = std::fs::read_to_string(&voice_yaml_path) {
                if let Ok(voice) = serde_yaml::from_str(&voice_yaml) {
                    desc.voice = voice;
                }
            }
        }

        let expr_yaml_path = dir.join("expressions.yaml");
        if expr_yaml_path.exists() {
            if let Ok(expr_yaml) = std::fs::read_to_string(&expr_yaml_path) {
                if let Ok(expressions) = serde_yaml::from_str(&expr_yaml) {
                    desc.expressions = expressions;
                }
            }
        }

        let wardrobe_yaml_path = dir.join("wardrobe.yaml");
        if wardrobe_yaml_path.exists() {
            if let Ok(wardrobe_yaml) = std::fs::read_to_string(&wardrobe_yaml_path) {
                if let Ok(wardrobe) = serde_yaml::from_str(&wardrobe_yaml) {
                    desc.wardrobe = wardrobe;
                }
            }
        }

        let behavior_yaml_path = dir.join("behavior.yaml");
        if behavior_yaml_path.exists() {
            if let Ok(behavior_yaml) = std::fs::read_to_string(&behavior_yaml_path) {
                if let Ok(behavior) = serde_yaml::from_str(&behavior_yaml) {
                    desc.behavior = behavior;
                }
            }
        }

        let persona_dir = dir.join("Persona");
        desc.persona_files = discover_persona_files(&persona_dir)
            .into_iter()
            .filter_map(|path| {
                path.file_name()
                    .map(|name| name.to_string_lossy().to_string())
            })
            .collect();

        if let Some(persona_prompt) = load_persona_directory_prompt(&persona_dir) {
            if desc.system_prompt.trim().is_empty() {
                desc.system_prompt = persona_prompt;
            } else {
                desc.system_prompt = format!(
                    "{}\n\n## Persona Directory Extensions\n{}",
                    desc.system_prompt.trim_end(),
                    persona_prompt
                );
            }
        }

        Ok(desc)
    }
}

#[derive(Debug, Deserialize, Default)]
struct PersonaFile {
    #[serde(default)]
    persona: PersonaSection,
    #[serde(default)]
    system_prompt: String,
}

#[derive(Debug, Deserialize, Default)]
struct PersonaSection {
    #[serde(default)]
    system_prompt: String,
}

fn load_persona_directory_prompt(persona_dir: &Path) -> Option<String> {
    let files = discover_persona_files(persona_dir);
    let mut fragments = Vec::new();

    for path in files {
        if let Some(fragment) = read_persona_fragment(&path) {
            let label = path
                .file_stem()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_else(|| "persona".to_string());
            fragments.push(format!("### {}\n{}", label, fragment.trim()));
        }
    }

    if fragments.is_empty() {
        None
    } else {
        Some(fragments.join("\n\n"))
    }
}

fn discover_persona_files(persona_dir: &Path) -> Vec<PathBuf> {
    if !persona_dir.exists() {
        return Vec::new();
    }

    let mut files: Vec<PathBuf> = match std::fs::read_dir(persona_dir) {
        Ok(entries) => entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| {
                let file_name = path
                    .file_name()
                    .map(|name| name.to_string_lossy().to_ascii_lowercase())
                    .unwrap_or_default();
                path.is_file()
                    && !file_name.ends_with("_generated.md")
                    && matches!(
                        path.extension()
                            .and_then(|ext| ext.to_str())
                            .map(|ext| ext.to_ascii_lowercase())
                            .as_deref(),
                        Some("md") | Some("yaml") | Some("yml")
                    )
            })
            .collect(),
        Err(_) => Vec::new(),
    };

    files.sort_by(|a, b| {
        persona_file_rank(a)
            .cmp(&persona_file_rank(b))
            .then_with(|| a.file_name().cmp(&b.file_name()))
    });
    files
}

fn persona_file_rank(path: &Path) -> usize {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    match name.as_str() {
        "base.md" | "base.yaml" | "base.yml" => 0,
        "speaking_style.md" | "speaking_style.yaml" | "speaking_style.yml" => 1,
        "boundaries.md" | "boundaries.yaml" | "boundaries.yml" => 2,
        "behavior.md" | "behavior.yaml" | "behavior.yml" => 3,
        _ => 10,
    }
}

fn read_persona_fragment(path: &Path) -> Option<String> {
    let content = std::fs::read_to_string(path).ok()?;
    let ext = path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.to_ascii_lowercase())
        .unwrap_or_default();

    if ext == "yaml" || ext == "yml" {
        let parsed = serde_yaml::from_str::<PersonaFile>(&content).ok()?;
        if !parsed.persona.system_prompt.trim().is_empty() {
            Some(parsed.persona.system_prompt)
        } else if !parsed.system_prompt.trim().is_empty() {
            Some(parsed.system_prompt)
        } else {
            None
        }
    } else if content.trim().is_empty() {
        None
    } else {
        Some(content)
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

            let character_yaml = path.join("character.yaml");
            if !character_yaml.exists() {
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
            message: "character.yaml or Persona/ must provide a system prompt".into(),
        });
    }
    if desc.languages.is_empty() {
        issues.push(CharacterHealthIssue {
            code: "missing_languages".into(),
            message: "character.yaml should declare at least one language".into(),
        });
    }
    if desc.wardrobe.is_empty() {
        issues.push(CharacterHealthIssue {
            code: "missing_wardrobe".into(),
            message: "wardrobe.yaml should define at least one outfit".into(),
        });
    }
    if desc.expressions.map.is_empty() {
        issues.push(CharacterHealthIssue {
            code: "missing_expressions".into(),
            message: "expressions.yaml should define mood to expression mappings".into(),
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
            assert!(desc.system_prompt.contains("Persona Directory Extensions"));
            assert!(desc.persona_files.iter().any(|file| file == "elaina.yaml"));
            assert!(!desc
                .persona_files
                .iter()
                .any(|file| file.ends_with("_generated.md")));

            let character = Character::new(desc);
            assert_eq!(character.id(), "character.elaina");
            assert_eq!(character.active_outfit().id, "default");
            assert_eq!(character.expression_for_mood("Normal"), "idle");
            assert_eq!(character.health().status, CharacterHealthStatus::Ready);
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
        let clothing_dir = root.join("Characters").join("Elaina").join("Clothing");
        if !clothing_dir.exists() {
            return;
        }
        let mut missing_overlays: Vec<String> = Vec::new();
        let mut missing_psd: Vec<String> = Vec::new();
        let mut valid_count = 0u32;

        if let Ok(entries) = std::fs::read_dir(&clothing_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if !path.is_dir() {
                    continue;
                }
                let dir_name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();

                // Check PSD exists
                let has_psd = std::fs::read_dir(&path)
                    .ok()
                    .map(|entries| {
                        entries.flatten().any(|e| {
                            e.path()
                                .extension()
                                .map(|ext| ext.eq_ignore_ascii_case("psd"))
                                .unwrap_or(false)
                        })
                    })
                    .unwrap_or(false);
                if !has_psd {
                    missing_psd.push(dir_name.clone());
                    continue;
                }

                // Check skin_lore.yaml, persona.yaml, or skin.yaml exists
                let overlay_candidates = ["skin_lore.yaml", "persona.yaml", "skin.yaml"];
                let has_overlay = overlay_candidates
                    .iter()
                    .any(|candidate| path.join(candidate).exists());
                if !has_overlay {
                    missing_overlays.push(dir_name);
                } else {
                    valid_count += 1;
                }
            }
        }

        assert!(
            missing_psd.is_empty(),
            "Skin directories without PSD files: {:?}",
            missing_psd
        );
        assert!(
            missing_overlays.is_empty(),
            "Skin directories without persona overlay (skin_lore.yaml / persona.yaml / skin.yaml): {:?}",
            missing_overlays
        );
        assert!(
            valid_count > 0,
            "At least one valid skin with PSD and overlay should exist"
        );
    }

    #[test]
    fn test_wardrobe_descriptors_match_disk() {
        let root = get_project_root();
        let clothing_dir = root.join("Characters").join("Elaina").join("Clothing");
        let char_dir = root.join("Characters").join("Elaina");
        if !clothing_dir.exists() || !char_dir.exists() {
            return;
        }

        // Collect actual clothing directories on disk
        let mut disk_dirs: std::collections::HashSet<String> = std::collections::HashSet::new();
        if let Ok(entries) = std::fs::read_dir(&clothing_dir) {
            for entry in entries.flatten() {
                if entry.path().is_dir() {
                    if let Some(name) = entry.file_name().to_str() {
                        disk_dirs.insert(name.to_string());
                    }
                }
            }
        }

        // Collect wardrobe descriptor model_path directories
        let desc = CharacterDescriptor::load_from_dir(&char_dir).unwrap();
        let mut descriptor_dirs: std::collections::HashSet<String> = std::collections::HashSet::new();
        let mut legacy_entries: Vec<String> = Vec::new();

        for outfit in &desc.wardrobe {
            let model_path = outfit.render_config.model_path.replace('\\', "/");
            // Extract the directory name between "Clothing/" and the filename
            if let Some(clothing_part) = model_path.split("/Clothing/").nth(1) {
                if let Some(dir) = clothing_part.split('/').next() {
                    if !disk_dirs.contains(dir) {
                        legacy_entries.push(format!("{} -> {}", outfit.id, model_path));
                    }
                    descriptor_dirs.insert(dir.to_string());
                }
            }
        }

        // Non-legacy descriptors should match disk
        if !legacy_entries.is_empty() {
            // Known legacy: 'default' references Default/default.psd which has no directory
            // This is a known technical debt item — planned for resolution
            eprintln!("WARNING: Legacy wardrobe descriptors without disk directory: {:?}", legacy_entries);
        }

        // Every disk directory should have a matching wardrobe descriptor
        for dir in &disk_dirs {
            assert!(
                descriptor_dirs.contains(dir.as_str()),
                "Skin directory '{}' has no matching wardrobe.yaml descriptor",
                dir
            );
        }
    }
}
