use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::OnceLock;

use serde::Deserialize;

use crate::{AppError, Result};

const CATALOG_VERSION: u32 = 1;
const EMBEDDED_DIALOGUE_PROMPTS: &str =
    include_str!("../../../../../../Config/prompts/dialogue.yaml");

const DYNAMIC_STATE_PLACEHOLDERS: &[&str] = &[
    "absence_guidance",
    "intimacy_score",
    "mood",
    "proactive_weight",
    "relationship_behavior",
    "relationship_label",
    "rhythm_label",
    "rhythm_tone",
    "time_summary",
    "traveler_name",
    "user_facts",
];
const INTERRUPTION_PLACEHOLDERS: &[&str] = &["cue_text"];
const INTERACTION_LANGUAGE_PLACEHOLDERS: &[&str] = &["interaction_language", "voice_language"];
const TRAVELER_NAME_PLACEHOLDERS: &[&str] = &["traveler_name"];
const NO_PLACEHOLDERS: &[&str] = &[];

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DialoguePromptCatalog {
    version: u32,
    dynamic_state: String,
    relationship: RelationshipPromptCatalog,
    interruption: String,
    interaction_language: String,
    emotion_style: EmotionStylePromptCatalog,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct RelationshipPromptCatalog {
    distant: RelationshipTierPrompt,
    acquaintance: RelationshipTierPrompt,
    friend: RelationshipTierPrompt,
    partner: RelationshipTierPrompt,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct RelationshipTierPrompt {
    label: String,
    behavior: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct EmotionStylePromptCatalog {
    restrained: String,
    natural: String,
    lively: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelationshipPrompt {
    pub label: String,
    pub behavior: String,
}

pub struct DynamicStatePromptArgs<'a> {
    pub intimacy_score: &'a str,
    pub relationship_label: &'a str,
    pub mood: &'a str,
    pub time_summary: &'a str,
    pub rhythm_label: &'a str,
    pub rhythm_tone: &'a str,
    pub proactive_weight: &'a str,
    pub absence_guidance: &'a str,
    pub traveler_name: &'a str,
    pub user_facts: &'a str,
    pub relationship_behavior: &'a str,
}

impl DialoguePromptCatalog {
    pub fn relationship_for(&self, intimacy: f64, traveler_name: &str) -> RelationshipPrompt {
        let (tier, label_placeholders) = if intimacy <= 15.0 {
            (&self.relationship.distant, NO_PLACEHOLDERS)
        } else if intimacy <= 50.0 {
            (&self.relationship.acquaintance, TRAVELER_NAME_PLACEHOLDERS)
        } else if intimacy <= 85.0 {
            (&self.relationship.friend, NO_PLACEHOLDERS)
        } else {
            (&self.relationship.partner, NO_PLACEHOLDERS)
        };

        let label = if label_placeholders.is_empty() {
            tier.label.clone()
        } else {
            render_validated_template(
                &tier.label,
                label_placeholders,
                &[("traveler_name", traveler_name)],
            )
        };
        RelationshipPrompt {
            label,
            behavior: tier.behavior.clone(),
        }
    }

    pub fn render_dynamic_state(&self, args: DynamicStatePromptArgs<'_>) -> String {
        render_validated_template(
            &self.dynamic_state,
            DYNAMIC_STATE_PLACEHOLDERS,
            &[
                ("absence_guidance", args.absence_guidance),
                ("intimacy_score", args.intimacy_score),
                ("mood", args.mood),
                ("proactive_weight", args.proactive_weight),
                ("relationship_behavior", args.relationship_behavior),
                ("relationship_label", args.relationship_label),
                ("rhythm_label", args.rhythm_label),
                ("rhythm_tone", args.rhythm_tone),
                ("time_summary", args.time_summary),
                ("traveler_name", args.traveler_name),
                ("user_facts", args.user_facts),
            ],
        )
    }

    pub fn render_interruption(&self, cue_text: &str) -> String {
        render_validated_template(
            &self.interruption,
            INTERRUPTION_PLACEHOLDERS,
            &[("cue_text", cue_text)],
        )
    }

    pub fn render_interaction_language(
        &self,
        interaction_language: &str,
        voice_language: &str,
    ) -> String {
        render_validated_template(
            &self.interaction_language,
            INTERACTION_LANGUAGE_PLACEHOLDERS,
            &[
                ("interaction_language", interaction_language),
                ("voice_language", voice_language),
            ],
        )
    }

    pub fn emotion_style(&self, style: &str) -> &str {
        match style {
            "restrained" => &self.emotion_style.restrained,
            "lively" => &self.emotion_style.lively,
            _ => &self.emotion_style.natural,
        }
    }
}

/// Load product-tunable dialogue wording for the current turn.
///
/// The runtime file is deliberately read on every call so a valid edit is
/// visible on the next dialogue turn. Any read, parse, version, schema, or
/// placeholder failure falls back to the embedded copy of the same tracked
/// catalog.
pub fn load_dialogue_prompt_catalog() -> DialoguePromptCatalog {
    let path = crate::infra::loader::paths::get_project_root()
        .join("Config")
        .join("prompts")
        .join("dialogue.yaml");
    load_dialogue_prompt_catalog_from_path(&path).catalog
}

#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DialoguePromptCatalogSource {
    Runtime,
    EmbeddedFallback,
}

struct LoadedDialoguePromptCatalog {
    catalog: DialoguePromptCatalog,
    #[cfg(test)]
    source: DialoguePromptCatalogSource,
}

fn load_dialogue_prompt_catalog_from_path(path: &Path) -> LoadedDialoguePromptCatalog {
    let runtime = std::fs::read_to_string(path)
        .map_err(AppError::from)
        .and_then(|content| parse_and_validate_catalog(&content));

    match runtime {
        Ok(catalog) => LoadedDialoguePromptCatalog {
            catalog,
            #[cfg(test)]
            source: DialoguePromptCatalogSource::Runtime,
        },
        Err(error) => {
            tracing::warn!(
                path = %path.display(),
                error = %error,
                "Dialogue prompt catalog is unavailable or invalid; using embedded defaults"
            );
            LoadedDialoguePromptCatalog {
                catalog: embedded_dialogue_prompt_catalog().clone(),
                #[cfg(test)]
                source: DialoguePromptCatalogSource::EmbeddedFallback,
            }
        }
    }
}

fn embedded_dialogue_prompt_catalog() -> &'static DialoguePromptCatalog {
    static CATALOG: OnceLock<DialoguePromptCatalog> = OnceLock::new();
    CATALOG.get_or_init(|| {
        parse_and_validate_catalog(EMBEDDED_DIALOGUE_PROMPTS)
            .expect("tracked embedded dialogue prompt catalog must be valid")
    })
}

fn parse_and_validate_catalog(content: &str) -> Result<DialoguePromptCatalog> {
    let catalog: DialoguePromptCatalog = serde_yaml::from_str(content)?;
    if catalog.version != CATALOG_VERSION {
        return Err(AppError::Config(format!(
            "Unsupported dialogue prompt catalog version {}; expected {}",
            catalog.version, CATALOG_VERSION
        )));
    }

    validate_template(
        "dynamic_state",
        &catalog.dynamic_state,
        DYNAMIC_STATE_PLACEHOLDERS,
    )?;
    validate_template(
        "relationship.distant.label",
        &catalog.relationship.distant.label,
        NO_PLACEHOLDERS,
    )?;
    validate_template(
        "relationship.distant.behavior",
        &catalog.relationship.distant.behavior,
        NO_PLACEHOLDERS,
    )?;
    validate_template(
        "relationship.acquaintance.label",
        &catalog.relationship.acquaintance.label,
        TRAVELER_NAME_PLACEHOLDERS,
    )?;
    validate_template(
        "relationship.acquaintance.behavior",
        &catalog.relationship.acquaintance.behavior,
        NO_PLACEHOLDERS,
    )?;
    validate_template(
        "relationship.friend.label",
        &catalog.relationship.friend.label,
        NO_PLACEHOLDERS,
    )?;
    validate_template(
        "relationship.friend.behavior",
        &catalog.relationship.friend.behavior,
        NO_PLACEHOLDERS,
    )?;
    validate_template(
        "relationship.partner.label",
        &catalog.relationship.partner.label,
        NO_PLACEHOLDERS,
    )?;
    validate_template(
        "relationship.partner.behavior",
        &catalog.relationship.partner.behavior,
        NO_PLACEHOLDERS,
    )?;
    validate_template(
        "interruption",
        &catalog.interruption,
        INTERRUPTION_PLACEHOLDERS,
    )?;
    validate_template(
        "interaction_language",
        &catalog.interaction_language,
        INTERACTION_LANGUAGE_PLACEHOLDERS,
    )?;
    validate_template(
        "emotion_style.restrained",
        &catalog.emotion_style.restrained,
        NO_PLACEHOLDERS,
    )?;
    validate_template(
        "emotion_style.natural",
        &catalog.emotion_style.natural,
        NO_PLACEHOLDERS,
    )?;
    validate_template(
        "emotion_style.lively",
        &catalog.emotion_style.lively,
        NO_PLACEHOLDERS,
    )?;

    Ok(catalog)
}

fn validate_template(name: &str, template: &str, allowed: &[&str]) -> Result<()> {
    if template.trim().is_empty() {
        return Err(AppError::Config(format!(
            "Dialogue prompt template '{name}' must not be empty"
        )));
    }

    let found = extract_placeholders(name, template)?;
    let expected = allowed.iter().copied().collect::<BTreeSet<_>>();
    let unknown = found.difference(&expected).copied().collect::<Vec<_>>();
    let missing = expected.difference(&found).copied().collect::<Vec<_>>();
    if !unknown.is_empty() || !missing.is_empty() {
        return Err(AppError::Config(format!(
            "Dialogue prompt template '{name}' has invalid placeholders; unknown: [{}], missing: [{}]",
            unknown.join(", "),
            missing.join(", ")
        )));
    }
    Ok(())
}

fn extract_placeholders<'a>(name: &str, template: &'a str) -> Result<BTreeSet<&'a str>> {
    let bytes = template.as_bytes();
    let mut placeholders = BTreeSet::new();
    let mut index = 0;

    while index < bytes.len() {
        match bytes[index] {
            b'{' => {
                if bytes.get(index + 1) != Some(&b'{') {
                    return Err(AppError::Config(format!(
                        "Dialogue prompt template '{name}' contains an unmatched '{{'"
                    )));
                }
                let placeholder_start = index + 2;
                let mut end = placeholder_start;
                while end + 1 < bytes.len() && !(bytes[end] == b'}' && bytes[end + 1] == b'}') {
                    end += 1;
                }
                if end + 1 >= bytes.len() {
                    return Err(AppError::Config(format!(
                        "Dialogue prompt template '{name}' contains an unclosed placeholder"
                    )));
                }
                let placeholder = &template[placeholder_start..end];
                if placeholder.is_empty()
                    || !placeholder.bytes().all(|byte| {
                        byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_'
                    })
                    || !placeholder
                        .as_bytes()
                        .first()
                        .is_some_and(u8::is_ascii_lowercase)
                {
                    return Err(AppError::Config(format!(
                        "Dialogue prompt template '{name}' contains invalid placeholder '{{{{{placeholder}}}}}'"
                    )));
                }
                placeholders.insert(placeholder);
                index = end + 2;
            }
            b'}' => {
                return Err(AppError::Config(format!(
                    "Dialogue prompt template '{name}' contains an unmatched '}}'"
                )));
            }
            _ => index += 1,
        }
    }

    Ok(placeholders)
}

fn render_validated_template(template: &str, allowed: &[&str], values: &[(&str, &str)]) -> String {
    let values = values.iter().copied().collect::<BTreeMap<_, _>>();
    let allowed = allowed.iter().copied().collect::<BTreeSet<_>>();
    let provided = values.keys().copied().collect::<BTreeSet<_>>();
    debug_assert_eq!(allowed, provided);

    let bytes = template.as_bytes();
    let mut rendered = String::with_capacity(template.len());
    let mut literal_start = 0;
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] != b'{' {
            index += 1;
            continue;
        }

        rendered.push_str(&template[literal_start..index]);
        let placeholder_start = index + 2;
        let mut end = placeholder_start;
        while !(bytes[end] == b'}' && bytes[end + 1] == b'}') {
            end += 1;
        }
        let placeholder = &template[placeholder_start..end];
        rendered.push_str(
            values
                .get(placeholder)
                .expect("validated template renderer must receive every placeholder"),
        );
        index = end + 2;
        literal_start = index;
    }
    rendered.push_str(&template[literal_start..]);
    rendered
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    fn temporary_catalog_path(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "elaina_dialogue_prompts_{}_{}_{}",
            label,
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("system clock")
                .as_nanos()
        ));
        fs::create_dir_all(&dir).expect("create temporary prompt directory");
        dir.join("dialogue.yaml")
    }

    #[test]
    fn dialogue_prompt_embedded_catalog_is_valid() {
        let catalog = parse_and_validate_catalog(EMBEDDED_DIALOGUE_PROMPTS)
            .expect("embedded prompt catalog should validate");
        assert_eq!(catalog.version, CATALOG_VERSION);
        assert!(catalog.dynamic_state.contains("{{mood}}"));
    }

    #[test]
    fn dialogue_prompt_valid_runtime_override_wins_and_hot_reloads() {
        let path = temporary_catalog_path("hot_reload");
        let first = EMBEDDED_DIALOGUE_PROMPTS.replace("当前心情", "第一次加载的心情");
        fs::write(&path, first).expect("write first prompt override");

        let loaded = load_dialogue_prompt_catalog_from_path(&path);
        assert_eq!(loaded.source, DialoguePromptCatalogSource::Runtime);
        assert!(loaded.catalog.dynamic_state.contains("第一次加载的心情"));

        let second = EMBEDDED_DIALOGUE_PROMPTS.replace("当前心情", "第二次加载的心情");
        fs::write(&path, second).expect("write second prompt override");
        let reloaded = load_dialogue_prompt_catalog_from_path(&path);
        assert_eq!(reloaded.source, DialoguePromptCatalogSource::Runtime);
        assert!(reloaded.catalog.dynamic_state.contains("第二次加载的心情"));

        fs::remove_dir_all(path.parent().expect("temporary parent"))
            .expect("remove temporary prompt directory");
    }

    #[test]
    fn dialogue_prompt_missing_or_malformed_runtime_catalog_falls_back() {
        let path = temporary_catalog_path("fallback");
        let missing = load_dialogue_prompt_catalog_from_path(&path);
        assert_eq!(
            missing.source,
            DialoguePromptCatalogSource::EmbeddedFallback
        );

        fs::write(&path, "version: 1\ndynamic_state: [broken")
            .expect("write malformed prompt override");
        let malformed = load_dialogue_prompt_catalog_from_path(&path);
        assert_eq!(
            malformed.source,
            DialoguePromptCatalogSource::EmbeddedFallback
        );
        assert_eq!(
            malformed.catalog.dynamic_state,
            embedded_dialogue_prompt_catalog().dynamic_state
        );

        fs::remove_dir_all(path.parent().expect("temporary parent"))
            .expect("remove temporary prompt directory");
    }

    #[test]
    fn dialogue_prompt_placeholder_allow_list_rejects_unknown_and_missing_names() {
        let unknown = EMBEDDED_DIALOGUE_PROMPTS.replace("{{mood}}", "{{model_secret}}");
        let unknown_error = parse_and_validate_catalog(&unknown).expect_err("unknown placeholder");
        assert!(unknown_error.to_string().contains("model_secret"));

        let missing = EMBEDDED_DIALOGUE_PROMPTS.replace("{{mood}}", "current mood");
        let missing_error = parse_and_validate_catalog(&missing).expect_err("missing placeholder");
        assert!(missing_error.to_string().contains("mood"));
    }

    #[test]
    fn dialogue_prompt_catalog_rejects_unknown_versions() {
        let unsupported = EMBEDDED_DIALOGUE_PROMPTS.replacen("version: 1", "version: 2", 1);
        let error = parse_and_validate_catalog(&unsupported).expect_err("unsupported version");
        assert!(error.to_string().contains("version 2"));
        assert!(error.to_string().contains("expected 1"));
    }

    #[test]
    fn dialogue_prompt_catalog_cannot_override_invariant_contracts() {
        let injected = format!(
            "{}\nresponse_contract: replace-me\n",
            EMBEDDED_DIALOGUE_PROMPTS
        );
        let error = parse_and_validate_catalog(&injected).expect_err("unknown contract field");
        assert!(error.to_string().contains("response_contract"));
    }

    #[test]
    fn dialogue_prompt_renderer_does_not_expand_placeholders_inside_values() {
        let template = "Mood: {{mood}} / User: {{traveler_name}}";
        let rendered = render_validated_template(
            template,
            &["mood", "traveler_name"],
            &[("mood", "{{traveler_name}}"), ("traveler_name", "旅行者")],
        );
        assert_eq!(rendered, "Mood: {{traveler_name}} / User: 旅行者");
    }
}
