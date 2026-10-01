use serde::{Deserialize, Serialize};
use std::collections::HashSet;

pub const MAX_PROMPT_CHARS: usize = 6000;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct StardustPromptPreset {
    pub id: String,
    pub name: String,
    pub main_prompt: String,
    pub post_history_instructions: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", try_from = "PromptPresetsDocument")]
pub struct StardustPromptPresets {
    pub enabled: bool,
    pub selected_preset_id: String,
    pub presets: Vec<StardustPromptPreset>,
    pub prefer_character_prompts: bool,
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
struct PromptPresetsDocument {
    enabled: bool,
    selected_preset_id: String,
    presets: Vec<StardustPromptPreset>,
    prefer_character_prompts: bool,
}

impl TryFrom<PromptPresetsDocument> for StardustPromptPresets {
    type Error = String;

    fn try_from(value: PromptPresetsDocument) -> Result<Self, Self::Error> {
        let settings = Self {
            enabled: value.enabled,
            selected_preset_id: value.selected_preset_id,
            presets: value.presets,
            prefer_character_prompts: value.prefer_character_prompts,
        };
        settings.validate().map_err(|error| error.to_string())?;
        Ok(settings)
    }
}

impl StardustPromptPresets {
    pub fn selected(&self) -> Option<&StardustPromptPreset> {
        self.presets
            .iter()
            .find(|preset| preset.id == self.selected_preset_id)
    }

    pub fn validate(&self) -> crate::Result<()> {
        let invalid = |message: &str| crate::AppError::Config(message.into());
        if self.presets.len() > 16 {
            return Err(invalid("Stardust supports at most 16 prompt presets"));
        }
        let mut ids = HashSet::new();
        for preset in &self.presets {
            if preset.id.is_empty()
                || preset.id.len() > 64
                || !preset
                    .id
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"._-".contains(&byte))
            {
                return Err(invalid(
                    "Stardust prompt preset IDs require 1..64 ASCII letters, digits, '.', '_' or '-'",
                ));
            }
            if !ids.insert(&preset.id) {
                return Err(invalid("Stardust prompt preset IDs must be unique"));
            }
            if preset.name.trim().is_empty() || preset.name.chars().count() > 80 {
                return Err(invalid(
                    "Stardust prompt preset names require 1..80 characters",
                ));
            }
            if preset.main_prompt.chars().count() > MAX_PROMPT_CHARS
                || preset.post_history_instructions.chars().count() > MAX_PROMPT_CHARS
            {
                return Err(invalid(
                    "Each Stardust prompt field supports at most 6000 characters",
                ));
            }
        }
        if !self.selected_preset_id.is_empty() && self.selected().is_none() {
            return Err(invalid("Selected Stardust prompt preset does not exist"));
        }
        if self.enabled && self.selected().is_none() && !self.prefer_character_prompts {
            return Err(invalid(
                "Enabled Stardust prompts require a selected preset or character-prompt preference",
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn preset() -> serde_json::Value {
        json!({"id":"creative","name":"创作","mainPrompt":"描写场景","postHistoryInstructions":"保持角色语气"})
    }

    #[test]
    fn prompt_presets_default_disabled_and_validate_explicit_selection() {
        let old: super::super::StardustConfig = serde_json::from_value(json!({})).unwrap();
        assert_eq!(old.prompt_presets, StardustPromptPresets::default());
        let valid = json!({"enabled":true,"selectedPresetId":"creative","presets":[preset()]});
        let parsed: StardustPromptPresets = serde_json::from_value(valid.clone()).unwrap();
        assert_eq!(
            serde_json::to_value(parsed).unwrap()["presets"][0],
            preset()
        );
        assert!(serde_json::from_value::<StardustPromptPresets>(json!({"enabled":true})).is_err());
        assert!(serde_json::from_value::<StardustPromptPresets>(
            json!({"enabled":true,"preferCharacterPrompts":true})
        )
        .is_ok());
        for selected in ["missing", " creative "] {
            let mut malformed = valid.clone();
            malformed["selectedPresetId"] = json!(selected);
            assert!(serde_json::from_value::<StardustPromptPresets>(malformed).is_err());
        }
    }

    #[test]
    fn prompt_presets_reject_duplicates_limits_unknown_fields_and_invalid_ids() {
        let mut malformed = json!({"presets":[preset(),preset()]});
        assert!(serde_json::from_value::<StardustPromptPresets>(malformed.clone()).is_err());
        malformed["presets"] = json!(vec![preset(); 17]);
        assert!(serde_json::from_value::<StardustPromptPresets>(malformed).is_err());
        for (field, value) in [
            ("id", "x".repeat(65)),
            ("id", "invalid id".into()),
            ("name", "字".repeat(81)),
            ("name", "  ".into()),
            ("mainPrompt", "字".repeat(6001)),
            ("postHistoryInstructions", "字".repeat(6001)),
        ] {
            let mut malformed = json!({"presets":[preset()]});
            malformed["presets"][0][field] = json!(value);
            assert!(serde_json::from_value::<StardustPromptPresets>(malformed).is_err());
        }
        assert!(
            serde_json::from_value::<StardustPromptPresets>(json!({"executeScript":true})).is_err()
        );
        let mut maximum = preset();
        maximum["mainPrompt"] = json!("字".repeat(6000));
        assert!(
            serde_json::from_value::<StardustPromptPresets>(json!({"presets":[maximum]})).is_ok()
        );
    }
}
