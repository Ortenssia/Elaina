use crate::interface::character::CharacterObject;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResolvedExpression {
    pub expression_id: String,
    pub motion_group: String,
    pub bubble_tone: String,
    pub voice_group: Option<String>,
}

pub struct ExpressionResolver;

impl ExpressionResolver {
    pub fn resolve(
        character: &dyn CharacterObject,
        mood: &str,
        action: &str,
        intimacy: f64,
    ) -> ResolvedExpression {
        let outfit = character.active_outfit();

        let expression_id = outfit
            .expression_overrides
            .map
            .get(mood)
            .cloned()
            .or_else(|| character.descriptor().expressions.map.get(mood).cloned())
            .unwrap_or_else(|| "idle".to_string());

        let motion_group = if !action.is_empty() && action != "none" {
            format!("action_{}", action.to_lowercase())
        } else {
            format!("mood_{}", mood.to_lowercase())
        };

        let bubble_tone = if intimacy > 85.0 {
            "sweet"
        } else if intimacy > 50.0 {
            "warm"
        } else if intimacy > 15.0 {
            "neutral"
        } else {
            "cold"
        };

        let voice_group =
            if !outfit.voice_groups.headpat.is_empty() || !outfit.voice_groups.badge.is_empty() {
                Some(outfit.id.clone())
            } else {
                None
            };

        ResolvedExpression {
            expression_id,
            motion_group,
            bubble_tone: bubble_tone.to_string(),
            voice_group,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infra::loader::character::{
        Character, CharacterDescriptor, ExpressionMap, OutfitDescriptor, OutfitRenderConfig,
    };
    use std::collections::HashMap;

    fn make_test_character() -> Character {
        let mut expressions = HashMap::new();
        expressions.insert("Normal".to_string(), "idle".to_string());
        expressions.insert("Happy".to_string(), "smile".to_string());
        expressions.insert("Angry".to_string(), "angry".to_string());
        expressions.insert("Sad".to_string(), "sad".to_string());

        let default_outfit = OutfitDescriptor {
            id: "default".to_string(),
            name: "Default".to_string(),
            display_name: "Default Outfit".to_string(),
            skin_lore: String::new(),
            render_config: OutfitRenderConfig {
                model_path: "test.psd".to_string(),
            },
            hit_zones: Vec::new(),
            voice_groups: Default::default(),
            lore_scope: Vec::new(),
            expression_overrides: Default::default(),
            keywords: Vec::new(),
        };

        Character::new(CharacterDescriptor {
            id: "test".to_string(),
            name: "Test".to_string(),
            display_name: "Test Character".to_string(),
            system_prompt: "test".to_string(),
            languages: vec!["zh".to_string()],
            expressions: ExpressionMap { map: expressions },
            wardrobe: vec![default_outfit],
            ..Default::default()
        })
    }

    #[test]
    fn test_resolve_basic_mood() {
        let character = make_test_character();
        let result = ExpressionResolver::resolve(&character, "Happy", "", 50.0);
        assert_eq!(result.expression_id, "smile");
        assert_eq!(result.motion_group, "mood_happy");
        assert_eq!(result.bubble_tone, "neutral");
    }

    #[test]
    fn test_resolve_with_action() {
        let character = make_test_character();
        let result = ExpressionResolver::resolve(&character, "Normal", "wave", 50.0);
        assert_eq!(result.expression_id, "idle");
        assert_eq!(result.motion_group, "action_wave");
    }

    #[test]
    fn test_resolve_unknown_mood_fallback() {
        let character = make_test_character();
        let result = ExpressionResolver::resolve(&character, "Confused", "", 50.0);
        assert_eq!(result.expression_id, "idle");
    }

    #[test]
    fn test_resolve_intimacy_tones() {
        let character = make_test_character();

        let cold = ExpressionResolver::resolve(&character, "Normal", "", 10.0);
        assert_eq!(cold.bubble_tone, "cold");

        let neutral = ExpressionResolver::resolve(&character, "Normal", "", 30.0);
        assert_eq!(neutral.bubble_tone, "neutral");

        let warm = ExpressionResolver::resolve(&character, "Normal", "", 60.0);
        assert_eq!(warm.bubble_tone, "warm");

        let sweet = ExpressionResolver::resolve(&character, "Normal", "", 90.0);
        assert_eq!(sweet.bubble_tone, "sweet");
    }
}
