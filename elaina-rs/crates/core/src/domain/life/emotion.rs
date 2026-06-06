// Emotion model for Elaina's internal state.
// Uses a 2D valence/arousal circumplex model with inertia and decay.

use serde::{Deserialize, Serialize};

/// Core emotion vector: valence (pleasantness) × arousal (energy).
///
/// - **valence**: -1.0 (negative/unpleasant) to 1.0 (positive/pleasant).
/// - **arousal**:  0.0  (calm/passive)        to 1.0 (excited/active).
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct EmotionVector {
    pub valence: f64,
    pub arousal: f64,
}

impl Default for EmotionVector {
    fn default() -> Self {
        Self {
            valence: 0.2,  // slightly positive baseline
            arousal: 0.3,  // calm but alert
        }
    }
}

/// Configuration for emotion dynamics.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmotionConfig {
    /// How fast emotion decays toward baseline per second (0–1).
    /// 0.0002 means ~50% decay in ~1 hour of idle.
    pub decay_per_second: f64,
    /// Baseline valence (where emotion settles during idle).
    pub baseline_valence: f64,
    /// Baseline arousal (where emotion settles during idle).
    pub baseline_arousal: f64,
    /// Minimum step size: perturbations smaller than this are ignored.
    pub perturbation_threshold: f64,
}

impl Default for EmotionConfig {
    fn default() -> Self {
        Self {
            decay_per_second: 0.0002,
            baseline_valence: 0.2,
            baseline_arousal: 0.3,
            perturbation_threshold: 0.01,
        }
    }
}

/// A named emotional event that perturbs the emotion vector.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmotionEvent {
    pub kind: EmotionEventKind,
    /// Change in valence (-1.0 to 1.0).
    pub valence_delta: f64,
    /// Change in arousal (0.0 to 1.0).
    pub arousal_delta: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EmotionEventKind {
    UserCompliment,
    UserCriticism,
    UserReturnAfterAbsence,
    TaskCompleted,
    TaskFailed,
    InterestingObservation,
    LongIdle,
    InteractionBurst,
    EveningWindDown,
    MorningWakeUp,
    UserInterruption,
}

impl EmotionVector {
    /// Apply time decay: move each dimension toward baseline by decay_factor.
    pub fn decay(&mut self, config: &EmotionConfig, elapsed_seconds: f64) {
        let factor = (1.0 - config.decay_per_second).powf(elapsed_seconds);
        self.valence = lerp(config.baseline_valence, self.valence, factor);
        self.arousal = lerp(config.baseline_arousal, self.arousal, factor);
    }

    /// Apply an emotion perturbation (clamped to valid range).
    pub fn perturb(&mut self, event: &EmotionEvent) {
        if event.valence_delta.abs() < 0.005 && event.arousal_delta.abs() < 0.005 {
            return;
        }
        self.valence = (self.valence + event.valence_delta).clamp(-1.0, 1.0);
        self.arousal = (self.arousal + event.arousal_delta).clamp(0.0, 1.0);
    }

    /// Blend another emotion vector into this one with a given weight.
    /// weight=0.0 keeps current, weight=1.0 replaces with other.
    pub fn blend(&mut self, other: &EmotionVector, weight: f64) {
        let w = weight.clamp(0.0, 1.0);
        self.valence = lerp(self.valence, other.valence, w);
        self.arousal = lerp(self.arousal, other.arousal, w);
    }

    /// The dominant mood label derived from this emotion vector.
    pub fn mood_label(&self) -> &'static str {
        match (self.valence_sign(), self.arousal_level()) {
            (ValenceSign::Positive, ArousalLevel::High) => "Excited",
            (ValenceSign::Positive, ArousalLevel::Mid) => "Happy",
            (ValenceSign::Positive, ArousalLevel::Low) => "Content",
            (ValenceSign::Neutral, ArousalLevel::High) => "Alert",
            (ValenceSign::Neutral, ArousalLevel::Mid) => "Normal",
            (ValenceSign::Neutral, ArousalLevel::Low) => "Tired",
            (ValenceSign::Negative, ArousalLevel::High) => "Upset",
            (ValenceSign::Negative, ArousalLevel::Mid) => "Sad",
            (ValenceSign::Negative, ArousalLevel::Low) => "Withdrawn",
        }
    }

    fn valence_sign(&self) -> ValenceSign {
        if self.valence > 0.15 {
            ValenceSign::Positive
        } else if self.valence < -0.15 {
            ValenceSign::Negative
        } else {
            ValenceSign::Neutral
        }
    }

    fn arousal_level(&self) -> ArousalLevel {
        if self.arousal > 0.6 {
            ArousalLevel::High
        } else if self.arousal > 0.3 {
            ArousalLevel::Mid
        } else {
            ArousalLevel::Low
        }
    }
}

enum ValenceSign {
    Positive,
    Neutral,
    Negative,
}

enum ArousalLevel {
    High,
    Mid,
    Low,
}

/// Standard emotion events mapped to their perturbation vectors.
pub fn standard_emotion_events() -> Vec<EmotionEvent> {
    vec![
        EmotionEvent {
            kind: EmotionEventKind::UserCompliment,
            valence_delta: 0.25,
            arousal_delta: 0.15,
        },
        EmotionEvent {
            kind: EmotionEventKind::UserCriticism,
            valence_delta: -0.20,
            arousal_delta: 0.10,
        },
        EmotionEvent {
            kind: EmotionEventKind::UserReturnAfterAbsence,
            valence_delta: 0.15,
            arousal_delta: 0.20,
        },
        EmotionEvent {
            kind: EmotionEventKind::TaskCompleted,
            valence_delta: 0.10,
            arousal_delta: 0.05,
        },
        EmotionEvent {
            kind: EmotionEventKind::TaskFailed,
            valence_delta: -0.10,
            arousal_delta: -0.05,
        },
        EmotionEvent {
            kind: EmotionEventKind::InterestingObservation,
            valence_delta: 0.05,
            arousal_delta: 0.15,
        },
        EmotionEvent {
            kind: EmotionEventKind::LongIdle,
            valence_delta: -0.05,
            arousal_delta: -0.10,
        },
        EmotionEvent {
            kind: EmotionEventKind::InteractionBurst,
            valence_delta: 0.10,
            arousal_delta: 0.25,
        },
        EmotionEvent {
            kind: EmotionEventKind::EveningWindDown,
            valence_delta: 0.0,
            arousal_delta: -0.15,
        },
        EmotionEvent {
            kind: EmotionEventKind::MorningWakeUp,
            valence_delta: 0.05,
            arousal_delta: 0.15,
        },
        EmotionEvent {
            kind: EmotionEventKind::UserInterruption,
            valence_delta: -0.10,
            arousal_delta: 0.15,
        },
    ]
}

fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emotion_decays_toward_baseline() {
        let config = EmotionConfig::default();
        let mut emo = EmotionVector {
            valence: 0.8,
            arousal: 0.9,
        };

        // Decay for 1 hour (3600 seconds)
        emo.decay(&config, 3600.0);

        // Should have moved toward baseline (0.2, 0.3)
        assert!(emo.valence < 0.8);
        assert!(emo.valence > 0.2);
        assert!(emo.arousal < 0.9);
        assert!(emo.arousal > 0.3);
    }

    #[test]
    fn emotion_decays_fully_over_long_period() {
        let config = EmotionConfig::default();
        let mut emo = EmotionVector {
            valence: 0.8,
            arousal: 0.9,
        };

        // Decay for 24 hours
        emo.decay(&config, 86400.0);

        // Should be very close to baseline
        assert!((emo.valence - config.baseline_valence).abs() < 0.01);
        assert!((emo.arousal - config.baseline_arousal).abs() < 0.01);
    }

    #[test]
    fn compliment_perturbs_valence_positive() {
        let mut emo = EmotionVector::default();
        let before = emo.valence;

        emo.perturb(&EmotionEvent {
            kind: EmotionEventKind::UserCompliment,
            valence_delta: 0.25,
            arousal_delta: 0.15,
        });

        assert!(emo.valence > before);
    }

    #[test]
    fn emotion_clamps_to_valid_range() {
        let mut emo = EmotionVector {
            valence: 0.95,
            arousal: 0.95,
        };

        // Perturb beyond max
        emo.perturb(&EmotionEvent {
            kind: EmotionEventKind::UserCompliment,
            valence_delta: 0.3,
            arousal_delta: 0.3,
        });

        assert!(emo.valence <= 1.0);
        assert!(emo.arousal <= 1.0);
        assert!(emo.valence >= -1.0);
        assert!(emo.arousal >= 0.0);
    }

    #[test]
    fn mood_label_reflects_emotion_state() {
        let happy = EmotionVector {
            valence: 0.6,
            arousal: 0.4,
        };
        assert_eq!(happy.mood_label(), "Happy");

        let sad = EmotionVector {
            valence: -0.5,
            arousal: 0.4,
        };
        assert_eq!(sad.mood_label(), "Sad");

        let excited = EmotionVector {
            valence: 0.6,
            arousal: 0.8,
        };
        assert_eq!(excited.mood_label(), "Excited");
    }

    #[test]
    fn blend_mixes_two_emotions() {
        let mut current = EmotionVector {
            valence: 0.0,
            arousal: 0.5,
        };
        let target = EmotionVector {
            valence: 1.0,
            arousal: 0.5,
        };

        current.blend(&target, 0.5);

        assert!((current.valence - 0.5).abs() < 0.01);
        assert!((current.arousal - 0.5).abs() < 0.01);
    }

    #[test]
    fn small_perturbations_are_still_applied() {
        let mut emo = EmotionVector::default();
        let before_valence = emo.valence;

        // Even small deltas should have an effect
        emo.perturb(&EmotionEvent {
            kind: EmotionEventKind::InterestingObservation,
            valence_delta: 0.05,
            arousal_delta: 0.15,
        });

        assert!(emo.valence > before_valence);
    }
}
