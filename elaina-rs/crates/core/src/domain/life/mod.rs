// Life domain — pure state models, config, and deterministic rules.
//
// Architecture (Phase 2):
//   - state.rs       = LifeState, LifeConfig, LifeEventRecord
//   - rules.rs       = pure functions (classification, mapping, weighting)
//   - submodules     = emotion, energy, intent, internal_monologue, needs, relationship, time_awareness
//   - LumosEngine    = moved to engine::life (behavior loop orchestration)
//   - persistence    = moved to infra::life_persistence (load/save JSON)

pub mod emotion;
pub mod energy;
pub mod environment;
pub mod intent;
pub mod internal_monologue;
pub mod interruption;
pub mod narrative;
pub mod needs;
pub mod relationship;
pub mod rules;
pub mod state;
pub mod time_awareness;

// Re-export state types for backward compatibility during migration.
pub use environment::{ActivityPatterns, EnvironmentState, UserPresence};
pub use narrative::{GrowthMarker, LifeNarrativeState};
pub use rules::{
    classify_dialogue_emotion_event, dialogue_style_for_state, effect_label_for_emotion_event,
    expression_id_for_mood, monologue_for_emotion_event, need_value, rhythm_weighted_dominant_need,
    voice_tone_for_mood,
};
pub use state::{LifeConfig, LifeEventRecord, LifeState};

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

    #[test]
    fn environment_state_default_and_serialization() {
        let state = super::environment::EnvironmentState::default();
        assert_eq!(state.presence, super::environment::UserPresence::Active);
        assert!(!state.permission_granted);
        assert_eq!(state.activity_patterns.hourly_active_ticks.len(), 24);

        let serialized = serde_json::to_string(&state).unwrap();
        let deserialized: super::environment::EnvironmentState =
            serde_json::from_str(&serialized).unwrap();
        assert_eq!(
            deserialized.presence,
            super::environment::UserPresence::Active
        );
    }

    #[test]
    fn user_presence_serialization_lowercase() {
        let presence = super::environment::UserPresence::Returning;
        let val = serde_json::to_value(&presence).unwrap();
        assert_eq!(val.as_str().unwrap(), "returning");
    }
}
