use crate::{AppError, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Once;

pub use crate::interface::character_types::{
    BehaviorDescriptor, CharacterDescriptor, ExpressionMap, HitRect, HitZone, OutfitDescriptor,
    OutfitRenderConfig, OutfitVoiceGroups, VoiceDescriptor,
};

static LEGACY_PERSONA_DISCOVERY_WARNING: Once = Once::new();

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
        let explicit_persona_sources = desc.persona_sources.clone();
        let strict_persona_loading = explicit_persona_sources.is_some();
        let persona_sources = match explicit_persona_sources {
            Some(sources) => resolve_explicit_persona_sources(&persona_dir, &sources)?,
            None => {
                warn_legacy_persona_discovery(dir);
                discover_persona_sources(&persona_dir)
            }
        };
        if strict_persona_loading {
            desc.persona_sources = Some(
                persona_sources
                    .iter()
                    .map(|source| source.relative_path.clone())
                    .collect(),
            );
        }
        desc.persona_files = persona_sources
            .iter()
            .map(|source| source.relative_path.clone())
            .collect();

        if let Some(persona_prompt) =
            load_persona_sources_prompt(&persona_sources, strict_persona_loading)?
        {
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

#[derive(Debug, Clone)]
struct ResolvedPersonaSource {
    relative_path: String,
    path: PathBuf,
}

fn warn_legacy_persona_discovery(character_dir: &Path) {
    LEGACY_PERSONA_DISCOVERY_WARNING.call_once(|| {
        tracing::warn!(
            character_dir = %character_dir.display(),
            "Character manifest omits persona_sources; using deprecated automatic Persona/ discovery. Add an ordered persona_sources list, or persona_sources: [] to use only the base system_prompt."
        );
    });
}

fn resolve_explicit_persona_sources(
    persona_dir: &Path,
    declared_sources: &[String],
) -> Result<Vec<ResolvedPersonaSource>> {
    if declared_sources.is_empty() {
        return Ok(Vec::new());
    }

    let canonical_persona_dir = std::fs::canonicalize(persona_dir).map_err(|error| {
        AppError::Config(format!(
            "Failed to resolve explicit Persona root {}: {error}",
            persona_dir.display()
        ))
    })?;
    let mut seen = HashSet::new();
    let mut resolved = Vec::with_capacity(declared_sources.len());

    for declared in declared_sources {
        let relative_path = normalize_persona_source(declared)?;
        let duplicate_key = relative_path.to_lowercase();
        if !seen.insert(duplicate_key) {
            return Err(AppError::Config(format!(
                "Duplicate persona source declaration: {relative_path}"
            )));
        }

        let candidate = persona_dir.join(&relative_path);
        let canonical_candidate = std::fs::canonicalize(&candidate).map_err(|error| {
            AppError::Config(format!(
                "Failed to resolve persona source {}: {error}",
                candidate.display()
            ))
        })?;
        if !canonical_candidate.starts_with(&canonical_persona_dir) {
            return Err(AppError::Config(format!(
                "Persona source must stay under {}: {relative_path}",
                persona_dir.display()
            )));
        }
        if !canonical_candidate.is_file() {
            return Err(AppError::Config(format!(
                "Persona source is not a file: {}",
                candidate.display()
            )));
        }

        resolved.push(ResolvedPersonaSource {
            relative_path,
            path: canonical_candidate,
        });
    }

    Ok(resolved)
}

fn normalize_persona_source(source: &str) -> Result<String> {
    let normalized = source.trim().replace('\\', "/");
    if normalized.is_empty() || normalized.starts_with('/') || Path::new(&normalized).is_absolute()
    {
        return Err(AppError::Config(
            "Persona source must be a non-empty relative path".into(),
        ));
    }

    let segments = normalized.split('/').collect::<Vec<_>>();
    if segments.iter().any(|segment| {
        segment.is_empty() || *segment == "." || *segment == ".." || segment.contains(':')
    }) {
        return Err(AppError::Config(format!(
            "Persona source contains invalid path components: {source}"
        )));
    }

    let normalized = segments.join("/");
    let path = Path::new(&normalized);
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase);
    if !matches!(
        extension.as_deref(),
        Some("md") | Some("yaml") | Some("yml")
    ) {
        return Err(AppError::Config(format!(
            "Persona source must use .md, .yaml, or .yml: {source}"
        )));
    }

    let file_name = path
        .file_name()
        .map(|name| name.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    if file_name.ends_with("_generated.md") {
        return Err(AppError::Config(format!(
            "Generated Persona output cannot be declared as a source: {source}"
        )));
    }

    Ok(normalized)
}

fn load_persona_sources_prompt(
    sources: &[ResolvedPersonaSource],
    strict: bool,
) -> Result<Option<String>> {
    let mut fragments = Vec::new();

    for source in sources {
        let fragment = match read_persona_fragment(&source.path) {
            Ok(fragment) => fragment,
            Err(error) if strict => return Err(error),
            Err(_) => continue,
        };
        let fragment = match fragment {
            Some(fragment) => fragment,
            None if strict => {
                return Err(AppError::Config(format!(
                    "Explicit persona source contains no prompt content: {}",
                    source.relative_path
                )));
            }
            None => continue,
        };
        let label = Path::new(&source.relative_path)
            .file_stem()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_else(|| "persona".to_string());
        fragments.push(format!("### {}\n{}", label, fragment.trim()));
    }

    if fragments.is_empty() {
        Ok(None)
    } else {
        Ok(Some(fragments.join("\n\n")))
    }
}

fn discover_persona_sources(persona_dir: &Path) -> Vec<ResolvedPersonaSource> {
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
        .into_iter()
        .filter_map(|path| {
            let relative_path = path
                .file_name()
                .map(|name| name.to_string_lossy().to_string())?;
            Some(ResolvedPersonaSource {
                relative_path,
                path,
            })
        })
        .collect()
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

fn read_persona_fragment(path: &Path) -> Result<Option<String>> {
    let content = std::fs::read_to_string(path).map_err(|error| {
        AppError::Config(format!(
            "Failed to read persona source {}: {error}",
            path.display()
        ))
    })?;
    let ext = path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.to_ascii_lowercase())
        .unwrap_or_default();

    if ext == "yaml" || ext == "yml" {
        let parsed = serde_yaml::from_str::<PersonaFile>(&content).map_err(|error| {
            AppError::Config(format!(
                "Failed to parse persona source {}: {error}",
                path.display()
            ))
        })?;
        if !parsed.persona.system_prompt.trim().is_empty() {
            Ok(Some(parsed.persona.system_prompt))
        } else if !parsed.system_prompt.trim().is_empty() {
            Ok(Some(parsed.system_prompt))
        } else {
            Ok(None)
        }
    } else if content.trim().is_empty() {
        Ok(None)
    } else {
        Ok(Some(content))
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
    use std::fs;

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

    fn write_character_manifest(dir: &Path, persona_sources: Option<&[&str]>) {
        let persona_declaration = match persona_sources {
            None => String::new(),
            Some(sources) if sources.is_empty() => "persona_sources: []\n".to_string(),
            Some(sources) => format!(
                "persona_sources:\n{}\n",
                sources
                    .iter()
                    .map(|source| format!("  - '{source}'"))
                    .collect::<Vec<_>>()
                    .join("\n")
            ),
        };
        fs::write(
            dir.join("character.yaml"),
            format!(
                "id: test\nname: Test\ndisplay_name: Test Character\nsystem_prompt: base persona\nlanguages: [zh]\n{persona_declaration}"
            ),
        )
        .expect("write temporary character manifest");
    }

    #[test]
    fn explicit_persona_sources_preserve_order_and_ignore_undeclared_files() {
        let dir = temporary_character_dir("explicit_order");
        let persona_dir = dir.join("Persona");
        fs::create_dir_all(&persona_dir).expect("create Persona directory");
        fs::write(persona_dir.join("first.md"), "FIRST DECLARED")
            .expect("write first persona source");
        fs::write(persona_dir.join("second.md"), "SECOND DECLARED")
            .expect("write second persona source");
        fs::write(persona_dir.join("undeclared.md"), "UNDECLARED CONTENT")
            .expect("write undeclared persona source");
        write_character_manifest(&dir, Some(&[" second.md ", "first.md"]));

        let desc = CharacterDescriptor::load_from_dir(&dir).expect("load explicit Persona sources");

        assert_eq!(
            desc.persona_sources,
            Some(vec!["second.md".into(), "first.md".into()])
        );
        assert_eq!(desc.persona_files, vec!["second.md", "first.md"]);
        let second = desc
            .system_prompt
            .find("SECOND DECLARED")
            .expect("second source must be loaded");
        let first = desc
            .system_prompt
            .find("FIRST DECLARED")
            .expect("first source must be loaded");
        assert!(second < first, "manifest order must control prompt order");
        assert!(!desc.system_prompt.contains("UNDECLARED CONTENT"));

        fs::remove_dir_all(dir).expect("remove temporary character directory");
    }

    #[test]
    fn explicit_empty_persona_sources_use_only_the_base_prompt() {
        let dir = temporary_character_dir("explicit_empty");
        let persona_dir = dir.join("Persona");
        fs::create_dir_all(&persona_dir).expect("create Persona directory");
        fs::write(persona_dir.join("undeclared.md"), "MUST NOT LOAD")
            .expect("write undeclared persona source");
        write_character_manifest(&dir, Some(&[]));

        let desc = CharacterDescriptor::load_from_dir(&dir).expect("load base-only Persona");

        assert_eq!(desc.persona_sources, Some(Vec::new()));
        assert!(desc.persona_files.is_empty());
        assert_eq!(desc.system_prompt, "base persona");

        fs::remove_dir_all(dir).expect("remove temporary character directory");
    }

    #[test]
    fn explicit_null_persona_sources_is_a_configuration_error() {
        let dir = temporary_character_dir("explicit_null");
        for declaration in ["persona_sources:\n", "persona_sources: null\n"] {
            fs::write(
                dir.join("character.yaml"),
                format!(
                    "id: test\nname: Test\ndisplay_name: Test Character\nsystem_prompt: base persona\nlanguages: [zh]\n{declaration}"
                ),
            )
            .expect("write null Persona declaration");

            let error = CharacterDescriptor::load_from_dir(&dir)
                .expect_err("an explicit null Persona declaration must fail");
            assert!(error.to_string().contains("Failed to parse"));
        }
        fs::remove_dir_all(dir).expect("remove temporary character directory");
    }

    #[test]
    fn explicit_persona_sources_allow_safe_nested_paths() {
        let dir = temporary_character_dir("safe_nested");
        let nested_dir = dir.join("Persona").join("nested");
        fs::create_dir_all(&nested_dir).expect("create nested Persona directory");
        fs::write(
            nested_dir.join("voice.yaml"),
            "persona:\n  system_prompt: NESTED PERSONA\n",
        )
        .expect("write nested Persona source");
        write_character_manifest(&dir, Some(&[r"nested\voice.yaml"]));

        let desc = CharacterDescriptor::load_from_dir(&dir).expect("load nested Persona source");

        assert_eq!(
            desc.persona_sources,
            Some(vec!["nested/voice.yaml".to_string()])
        );
        assert_eq!(desc.persona_files, vec!["nested/voice.yaml"]);
        assert!(desc.system_prompt.contains("NESTED PERSONA"));
        fs::remove_dir_all(dir).expect("remove temporary character directory");
    }

    #[test]
    fn explicit_persona_sources_reject_missing_files() {
        let dir = temporary_character_dir("missing_file");
        fs::create_dir_all(dir.join("Persona")).expect("create Persona directory");
        write_character_manifest(&dir, Some(&["missing.md"]));

        let error = CharacterDescriptor::load_from_dir(&dir)
            .expect_err("a missing explicit Persona source must fail");

        assert!(error
            .to_string()
            .contains("Failed to resolve persona source"));
        fs::remove_dir_all(dir).expect("remove temporary character directory");
    }

    #[test]
    fn explicit_persona_sources_reject_malformed_or_empty_content() {
        let dir = temporary_character_dir("invalid_content");
        let persona_dir = dir.join("Persona");
        fs::create_dir_all(&persona_dir).expect("create Persona directory");

        for (file_name, content, expected_error) in [
            (
                "malformed.yaml",
                "persona: [",
                "Failed to parse persona source",
            ),
            ("empty.yaml", "persona: {}\n", "contains no prompt content"),
            ("empty.md", "  \n", "contains no prompt content"),
        ] {
            fs::write(persona_dir.join(file_name), content).expect("write invalid Persona source");
            write_character_manifest(&dir, Some(&[file_name]));

            let error = CharacterDescriptor::load_from_dir(&dir)
                .expect_err("malformed or empty explicit Persona content must fail");
            assert!(
                error.to_string().contains(expected_error),
                "unexpected error for {file_name}: {error}"
            );
        }

        fs::remove_dir_all(dir).expect("remove temporary character directory");
    }

    #[test]
    fn explicit_persona_sources_reject_unsafe_paths_and_wrong_extensions() {
        for source in [
            "../escape.md",
            "nested/../escape.md",
            "/absolute.md",
            r"C:\absolute.md",
            "notes.txt",
        ] {
            let error = normalize_persona_source(source)
                .expect_err("unsafe or unsupported Persona source must fail");
            assert!(
                error.to_string().contains("Persona source"),
                "unexpected error for {source}: {error}"
            );
        }
    }

    #[test]
    fn explicit_persona_sources_reject_portable_duplicate_names() {
        let dir = temporary_character_dir("duplicate");
        let persona_dir = dir.join("Persona");
        fs::create_dir_all(&persona_dir).expect("create Persona directory");
        fs::write(persona_dir.join("base.md"), "BASE").expect("write persona source");
        write_character_manifest(&dir, Some(&["base.md", "BASE.md"]));

        let error = CharacterDescriptor::load_from_dir(&dir)
            .expect_err("case-insensitive duplicate Persona sources must fail");
        assert!(error.to_string().contains("Duplicate persona source"));

        fs::remove_dir_all(dir).expect("remove temporary character directory");
    }

    #[cfg(unix)]
    #[test]
    fn explicit_persona_sources_reject_symlink_escape() {
        use std::os::unix::fs::symlink;

        let dir = temporary_character_dir("symlink_escape");
        let persona_dir = dir.join("Persona");
        fs::create_dir_all(&persona_dir).expect("create Persona directory");
        let outside = dir.join("outside.md");
        fs::write(&outside, "OUTSIDE PERSONA").expect("write outside Persona source");
        symlink(&outside, persona_dir.join("escape.md")).expect("create Persona escape symlink");
        write_character_manifest(&dir, Some(&["escape.md"]));

        let error = CharacterDescriptor::load_from_dir(&dir)
            .expect_err("a symlink outside the Persona root must fail");

        assert!(error.to_string().contains("must stay under"));
        fs::remove_dir_all(dir).expect("remove temporary character directory");
    }

    #[test]
    fn missing_persona_sources_keeps_sorted_legacy_discovery() {
        let dir = temporary_character_dir("legacy");
        let persona_dir = dir.join("Persona");
        fs::create_dir_all(&persona_dir).expect("create Persona directory");
        fs::write(persona_dir.join("speaking_style.md"), "LEGACY STYLE")
            .expect("write legacy style source");
        fs::write(persona_dir.join("base.md"), "LEGACY BASE").expect("write legacy base source");
        fs::write(persona_dir.join("draft_generated.md"), "GENERATED")
            .expect("write generated Persona output");
        write_character_manifest(&dir, None);

        let desc = CharacterDescriptor::load_from_dir(&dir).expect("load legacy Persona sources");

        assert_eq!(desc.persona_sources, None);
        assert_eq!(desc.persona_files, vec!["base.md", "speaking_style.md"]);
        let base = desc
            .system_prompt
            .find("LEGACY BASE")
            .expect("legacy base source must load");
        let style = desc
            .system_prompt
            .find("LEGACY STYLE")
            .expect("legacy style source must load");
        assert!(base < style, "legacy rank order must remain compatible");
        assert!(!desc.system_prompt.contains("GENERATED"));

        fs::remove_dir_all(dir).expect("remove temporary character directory");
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
            if char_dir.join("Persona").join("elaina.yaml").exists() {
                assert!(desc.system_prompt.contains("Persona Directory Extensions"));
                assert!(desc.persona_files.iter().any(|file| file == "elaina.yaml"));
                assert!(!desc
                    .persona_files
                    .iter()
                    .any(|file| file.ends_with("_generated.md")));
            }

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
