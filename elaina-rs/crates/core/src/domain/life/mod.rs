// Life domain — pure state models, config, and deterministic rules.
//
// Architecture (Phase 2):
//   - state.rs       = LifeState, LifeConfig, LifeEventRecord
//   - rules.rs       = pure functions (classification, mapping, weighting)
//   - submodules     = emotion, energy, intent, internal_monologue, needs, relationship, time_awareness
//   - LifeEngine     = moved to engine::life (behavior loop orchestration)
//   - persistence    = moved to infra::life_persistence (load/save JSON)

pub mod emotion;
pub mod energy;
pub mod intent;
pub mod internal_monologue;
pub mod needs;
pub mod relationship;
pub mod rules;
pub mod state;
pub mod time_awareness;
pub mod narrative;

// Re-export state types for backward compatibility during migration.
pub use rules::{
    classify_dialogue_emotion_event, dialogue_style_for_state, effect_label_for_emotion_event,
    expression_id_for_mood, monologue_for_emotion_event, need_value,
    rhythm_weighted_dominant_need, voice_tone_for_mood,
};
pub use state::{LifeConfig, LifeEventRecord, LifeState};
pub use narrative::{GrowthMarker, LifeNarrativeState};

#[cfg(test)]
mod tests {
    use super::rules::classify_dialogue_emotion_event;
    use super::state::LifeConfig;
    use crate::domain::life::emotion::EmotionEventKind;

    #[test]
    fn compliment_classifier_detects_positive_dialogue() {
        assert_eq!(
            classify_dialogue_emotion_event("谢谢你，今天做得好，真可爱"),
            Some(EmotionEventKind::UserCompliment)
        );
    }

    #[test]
    fn criticism_classifier_detects_negative_dialogue() {
        assert_eq!(
            classify_dialogue_emotion_event("这个结果太差了，bad job"),
            Some(EmotionEventKind::UserCriticism)
        );
    }

    #[test]
    fn life_config_default_values() {
        let config = LifeConfig::default();
        assert!(config.enabled);
        assert_eq!(config.tick_interval_seconds, 60);
    }
}
