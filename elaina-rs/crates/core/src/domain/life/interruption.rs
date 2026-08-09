use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use super::relationship::RelationshipPhase;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InterruptionKind {
    #[default]
    DirectSend,
    PoliteStop,
    SynthesisReplaced,
    /// System-owned cancellation for a turn that exceeded its terminal
    /// deadline. Unlike `DirectSend`, this is not a social interruption and
    /// must never alter relationship state, but it still reaches the dialogue
    /// engine's priority cancellation plane.
    TurnTimeout,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InterruptionPolicyMode {
    #[default]
    Normal,
    Tame,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct InterruptionRequest {
    #[serde(default)]
    pub kind: InterruptionKind,
    #[serde(default)]
    pub turn_id: Option<String>,
    #[serde(default)]
    pub speech_id: Option<String>,
    #[serde(default)]
    pub elapsed_seconds: Option<f64>,
    #[serde(default)]
    pub duration_seconds: Option<f64>,
    #[serde(default)]
    pub played_ratio: Option<f64>,
    #[serde(default)]
    pub requested_at: Option<DateTime<Utc>>,
}

impl InterruptionRequest {
    pub fn resolved_played_ratio(&self) -> f64 {
        if let (Some(elapsed), Some(duration)) = (self.elapsed_seconds, self.duration_seconds) {
            if elapsed.is_finite() && duration.is_finite() && duration > 0.0 {
                return (elapsed / duration).clamp(0.0, 1.0);
            }
        }
        self.played_ratio
            .filter(|ratio| ratio.is_finite())
            .unwrap_or(0.5)
            .clamp(0.0, 1.0)
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct InterruptionPolicyContext<'a> {
    pub request: &'a InterruptionRequest,
    pub mood: &'a str,
    pub relationship_phase: RelationshipPhase,
    pub consecutive_count: u32,
    pub mode: InterruptionPolicyMode,
}

#[derive(Debug, Clone, Copy, Default, Serialize)]
pub struct InterruptionImpact {
    pub intimacy_loss: f64,
    pub trust_loss: f64,
    pub cue_required: bool,
}

pub fn evaluate_interruption(context: &InterruptionPolicyContext<'_>) -> InterruptionImpact {
    if context.request.kind != InterruptionKind::DirectSend
        || context.mode == InterruptionPolicyMode::Tame
    {
        return InterruptionImpact::default();
    }

    let ratio_factor = match context.request.resolved_played_ratio() {
        ratio if ratio <= 0.2 => 1.5,
        ratio if ratio >= 0.8 => 0.55,
        _ => 1.0,
    };
    let mood_factor = match context.mood.to_ascii_lowercase().as_str() {
        "angry" | "sulking" => 1.2,
        "happy" | "proud" => 0.8,
        _ => 1.0,
    };
    let phase_factor = match context.relationship_phase {
        RelationshipPhase::Stranger | RelationshipPhase::Acquaintance => 1.1,
        RelationshipPhase::Companion => 1.0,
        RelationshipPhase::CloseFriend => 0.85,
        RelationshipPhase::Intimate => 0.7,
    };
    let repeat_factor = 1.0 + (context.consecutive_count.saturating_sub(1).min(3) as f64 * 0.25);
    let factor = ratio_factor * mood_factor * phase_factor * repeat_factor;

    InterruptionImpact {
        intimacy_loss: (0.18 * factor).min(0.75),
        trust_loss: (0.05 * factor).min(0.30),
        cue_required: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn context(
        kind: InterruptionKind,
        ratio: f64,
        mood: &'static str,
        phase: RelationshipPhase,
        consecutive_count: u32,
    ) -> InterruptionPolicyContext<'static> {
        let request = Box::leak(Box::new(InterruptionRequest {
            kind,
            played_ratio: Some(ratio),
            ..InterruptionRequest::default()
        }));
        InterruptionPolicyContext {
            request,
            mood,
            relationship_phase: phase,
            consecutive_count,
            mode: InterruptionPolicyMode::Normal,
        }
    }

    #[test]
    fn non_social_interruptions_have_no_relationship_impact() {
        for kind in [
            InterruptionKind::PoliteStop,
            InterruptionKind::SynthesisReplaced,
            InterruptionKind::TurnTimeout,
        ] {
            let impact = evaluate_interruption(&context(
                kind,
                0.1,
                "Angry",
                RelationshipPhase::Acquaintance,
                4,
            ));
            assert_eq!(impact.intimacy_loss, 0.0);
            assert_eq!(impact.trust_loss, 0.0);
            assert!(!impact.cue_required);
        }
    }

    #[test]
    fn early_repeated_direct_send_is_stronger_but_capped() {
        let early = evaluate_interruption(&context(
            InterruptionKind::DirectSend,
            0.1,
            "Angry",
            RelationshipPhase::Acquaintance,
            100,
        ));
        let late = evaluate_interruption(&context(
            InterruptionKind::DirectSend,
            0.95,
            "Happy",
            RelationshipPhase::Intimate,
            1,
        ));
        assert!(early.intimacy_loss > late.intimacy_loss);
        assert!(early.trust_loss > late.trust_loss);
        assert!(early.intimacy_loss <= 0.75);
        assert!(early.trust_loss <= 0.30);
    }

    #[test]
    fn tame_mode_is_an_inert_hook() {
        let mut context = context(
            InterruptionKind::DirectSend,
            0.1,
            "Angry",
            RelationshipPhase::Acquaintance,
            4,
        );
        context.mode = InterruptionPolicyMode::Tame;
        let impact = evaluate_interruption(&context);
        assert_eq!(impact.intimacy_loss, 0.0);
        assert_eq!(impact.trust_loss, 0.0);
        assert!(!impact.cue_required);
    }
}
