use super::emotion::EmotionEventKind;
use super::internal_monologue::MonologueKind;
use super::needs::{DominantNeed, NeedVector};
use super::relationship::RelationshipBehaviorProfile;
use super::time_awareness::DailyRhythmProfile;

pub fn classify_dialogue_emotion_event(text: &str) -> Option<EmotionEventKind> {
    let lower = text.to_ascii_lowercase();
    let positive_markers = [
        "谢谢",
        "辛苦",
        "真棒",
        "厉害",
        "可爱",
        "喜欢你",
        "爱你",
        "做得好",
        "thank",
        "great",
        "good job",
        "well done",
        "cute",
        "love you",
    ];
    if positive_markers.iter().any(|marker| lower.contains(marker)) {
        return Some(EmotionEventKind::UserCompliment);
    }

    let critical_markers = [
        "笨", "讨厌", "失望", "不行", "太差", "没用", "烦", "stupid", "bad job", "terrible",
        "annoying", "useless",
    ];
    if critical_markers.iter().any(|marker| lower.contains(marker)) {
        return Some(EmotionEventKind::UserCriticism);
    }

    None
}

pub fn expression_id_for_mood(mood: &str) -> &'static str {
    match mood {
        "Excited" | "Happy" | "Content" => "smile",
        "Upset" => "angry",
        "Sad" | "Withdrawn" => "sad",
        _ => "idle",
    }
}

pub fn voice_tone_for_mood(mood: &str) -> &'static str {
    match mood {
        "Excited" => "bright and quick",
        "Happy" | "Content" => "warm and light",
        "Alert" => "clear and attentive",
        "Tired" | "Withdrawn" => "soft and sparse",
        "Upset" | "Sad" => "low and careful",
        _ => "balanced",
    }
}

pub fn dialogue_style_for_state(
    mood: &str,
    need: DominantNeed,
    energy: &str,
    rhythm: DailyRhythmProfile,
    absence_guidance: &str,
    relationship: RelationshipBehaviorProfile,
) -> String {
    let need_hint = match need {
        DominantNeed::Curiosity => "ask one grounded question",
        DominantNeed::Expression => "share a brief thought",
        DominantNeed::Connection => "show gentle interest in the user",
        DominantNeed::Rest => "keep responses quiet and low-effort",
    };
    format!(
        "{} mood; {}; {}; {}; {}; {}; relationship warmth {:.0}% and {}",
        mood,
        need_hint,
        energy,
        rhythm.label,
        rhythm.dialogue_tone,
        absence_guidance,
        relationship.warmth * 100.0,
        relationship.dialogue_modifier
    )
}

pub fn need_value(needs: NeedVector, need: DominantNeed) -> f64 {
    match need {
        DominantNeed::Curiosity => needs.curiosity,
        DominantNeed::Expression => needs.expression,
        DominantNeed::Connection => needs.connection,
        DominantNeed::Rest => needs.rest,
    }
}

pub fn rhythm_weighted_dominant_need(
    needs: NeedVector,
    rhythm: DailyRhythmProfile,
) -> DominantNeed {
    let weighted = [
        (
            DominantNeed::Curiosity,
            needs.curiosity * rhythm.curiosity_weight,
        ),
        (
            DominantNeed::Expression,
            needs.expression * rhythm.expression_weight,
        ),
        (
            DominantNeed::Connection,
            needs.connection * rhythm.connection_weight,
        ),
        (DominantNeed::Rest, needs.rest * rhythm.rest_weight),
    ];
    weighted
        .into_iter()
        .max_by(|(_, left), (_, right)| left.total_cmp(right))
        .map(|(need, _)| need)
        .unwrap_or(DominantNeed::Curiosity)
}

pub fn effect_label_for_emotion_event(kind: EmotionEventKind) -> &'static str {
    match kind {
        EmotionEventKind::UserCompliment => "user compliment raised valence and connection",
        EmotionEventKind::UserCriticism => "user criticism lowered valence",
        EmotionEventKind::UserReturnAfterAbsence => "user returned after absence",
        EmotionEventKind::TaskCompleted => "task completion raised confidence",
        EmotionEventKind::TaskFailed => "task failure lowered confidence",
        EmotionEventKind::InterestingObservation => "interesting observation raised curiosity",
        EmotionEventKind::LongIdle => "long idle shifted toward quiet presence",
        EmotionEventKind::InteractionBurst => "interaction burst raised arousal",
        EmotionEventKind::EveningWindDown => "evening wind-down reduced arousal",
        EmotionEventKind::MorningWakeUp => "morning wake-up raised alertness",
        EmotionEventKind::UserInterruption => {
            "user interruption lowered valence and increased arousal"
        }
    }
}

pub fn monologue_for_emotion_event(
    kind: EmotionEventKind,
) -> Option<(MonologueKind, &'static str)> {
    match kind {
        EmotionEventKind::UserCompliment => Some((
            MonologueKind::Reflection,
            "That compliment landed warmly. I feel a little more confident and connected.",
        )),
        EmotionEventKind::UserCriticism => Some((
            MonologueKind::Worry,
            "That criticism stung. I should slow down and become more careful.",
        )),
        EmotionEventKind::UserReturnAfterAbsence => Some((
            MonologueKind::MemoryTrigger,
            "The user came back after an absence. That return matters to my sense of continuity.",
        )),
        EmotionEventKind::TaskCompleted => Some((
            MonologueKind::Reflection,
            "Finishing that task gives me a small sense of competence.",
        )),
        EmotionEventKind::TaskFailed => Some((
            MonologueKind::Worry,
            "A task failed. I should remember the friction and recover calmly.",
        )),
        EmotionEventKind::InterestingObservation => Some((
            MonologueKind::Curiosity,
            "Something interesting appeared. I want to understand it before acting.",
        )),
        EmotionEventKind::LongIdle => Some((
            MonologueKind::Observation,
            "The quiet has stretched out. I can keep watch without interrupting.",
        )),
        EmotionEventKind::UserInterruption => Some((
            MonologueKind::Worry,
            "I was interrupted mid-sentence. Maybe I spoke too long or didn't notice the user's intent.",
        )),
        EmotionEventKind::InteractionBurst
        | EmotionEventKind::EveningWindDown
        | EmotionEventKind::MorningWakeUp => None,
    }
}
