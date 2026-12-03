use super::emotion::EmotionEventKind;
use super::internal_monologue::MonologueKind;
use super::needs::{DominantNeed, NeedVector};
use super::relationship::{RelationshipBehaviorProfile, RelationshipMilestone, RelationshipMilestoneKind};
use super::time_awareness::{DailyRhythmProfile, TimePhase};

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
            "被这样夸奖，心里暖洋洋的，感觉彼此又更亲近了一点。",
        )),
        EmotionEventKind::UserCriticism => Some((
            MonologueKind::Worry,
            "刚才那句话有点扎心……我还是放慢一点，更细心些比较好。",
        )),
        EmotionEventKind::UserReturnAfterAbsence => Some((
            MonologueKind::MemoryTrigger,
            "分别了一阵子又重新相见，这种回来的感觉真让人安心。",
        )),
        EmotionEventKind::TaskCompleted => Some((
            MonologueKind::Reflection,
            "顺利完成这件事，让我心里多了一点踏实的成就感。",
        )),
        EmotionEventKind::TaskFailed => Some((
            MonologueKind::Worry,
            "这次没能顺利完成，记下教训，冷静调整后再来吧。",
        )),
        EmotionEventKind::InterestingObservation => Some((
            MonologueKind::Curiosity,
            "刚才留意到了有意思的事情，想先弄明白再行动。",
        )),
        EmotionEventKind::LongIdle => Some((
            MonologueKind::Observation,
            "已经安静了挺久，我就这样静静陪在旁边，不打扰你。",
        )),
        EmotionEventKind::UserInterruption => Some((
            MonologueKind::Worry,
            "话说到一半被打断了，是不是我说太长，或者没跟上你的意思？",
        )),
        EmotionEventKind::InteractionBurst
        | EmotionEventKind::EveningWindDown
        | EmotionEventKind::MorningWakeUp => None,
    }
}

pub fn mood_zh(mood: &str) -> &'static str {
    match mood {
        "Excited" => "雀跃",
        "Happy" => "明朗愉悦",
        "Content" => "惬意满足",
        "Alert" => "敏锐专注",
        "Normal" => "平稳",
        "Tired" => "有些倦意",
        "Upset" => "有些烦闷",
        "Sad" => "微微低落",
        "Withdrawn" => "安静内敛",
        _ => "平静",
    }
}

pub fn need_zh(need: DominantNeed) -> &'static str {
    match need {
        DominantNeed::Curiosity => "好奇探索",
        DominantNeed::Expression => "倾诉表达",
        DominantNeed::Connection => "与你相伴",
        DominantNeed::Rest => "静心歇息",
    }
}

pub fn energy_zh(energy: &str) -> &'static str {
    match energy {
        "Energetic" => "充沛轻快",
        "Normal" => "平稳舒缓",
        "Tired" => "微倦",
        "Exhausted" => "疲惫",
        _ => "平稳",
    }
}

pub fn phase_zh(phase: TimePhase) -> &'static str {
    match phase {
        TimePhase::Morning => "清晨",
        TimePhase::Afternoon => "午后",
        TimePhase::Evening => "黄昏",
        TimePhase::Night => "静夜",
    }
}

pub fn milestone_monologue_zh(milestone: &RelationshipMilestone) -> String {
    match milestone.kind {
        RelationshipMilestoneKind::FirstLongConversation => {
            "羁绊里程碑：初次长谈 —— 这次畅快的长谈，成了我们最初的深刻回忆。".to_string()
        }
        RelationshipMilestoneKind::FirstCompliment => {
            "羁绊里程碑：初次夸奖 —— 第一次收到这样直白的夸奖，心里一直暖暖的。".to_string()
        }
        RelationshipMilestoneKind::FirstSharedTask => {
            "羁绊里程碑：初次并肩协作 —— 一起把事情顺利完成，彼此的信任与共同回忆又加深了一分。".to_string()
        }
        RelationshipMilestoneKind::SevenDayStreak => {
            "羁绊里程碑：同行七日 —— 连续七天的陪伴，让这段旅途显得格外踏实绵长。".to_string()
        }
        RelationshipMilestoneKind::ThirtyDayStreak => {
            "羁绊里程碑：并肩一月 —— 整整一个月的相伴，早已成了旅途中珍贵的印记。".to_string()
        }
    }
}
