//! Desktop Companion response policy.
//!
//! This module intentionally contains no RP scene, narration, branch, or
//! character-card state. It turns the current user utterance plus one durable
//! expansion bias into bounded response guidance without adding another model
//! request before the real reply.

pub const COMPANION_BEAT_SCHEMA_ID: &str = "elaina.companion-beat.v1";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompanionReplyIntent {
    Acknowledgement,
    Ordinary,
    ComfortOrAdvice,
    Explanation,
    Story,
    Continuation,
}

impl CompanionReplyIntent {
    pub fn label(self) -> &'static str {
        match self {
            Self::Acknowledgement => "acknowledgement",
            Self::Ordinary => "ordinary_conversation",
            Self::ComfortOrAdvice => "comfort_or_advice",
            Self::Explanation => "explanation_or_steps",
            Self::Story => "story_or_travel_memory",
            Self::Continuation => "continuation",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompanionReplyPlan {
    pub intent: CompanionReplyIntent,
    pub target_beats: usize,
    pub min_zh_chars: usize,
    pub max_zh_chars: usize,
    pub explicitly_concise: bool,
    pub explicitly_expanded: bool,
}

impl CompanionReplyPlan {
    pub fn max_beats(&self) -> usize {
        self.target_beats.clamp(1, 6)
    }

    pub fn trusted_instruction(&self) -> String {
        let expansion_rule = if self.explicitly_concise {
            "用户明确要求精炼：直接回答，不添加额外铺垫或重复总结。"
        } else if self.explicitly_expanded || self.intent == CompanionReplyIntent::Continuation {
            "用户明确要求展开或继续：补足具体细节、感受或例子，不要用一句敷衍带过。"
        } else {
            "长度由本轮语义决定；信息足够后自然收束，不为凑字数重复。"
        };
        format!(
            "## 本轮桌宠交谈策略（受信）\n- 语义类别：{}。\n- 目标约 {} 个可独立说出口的短段，总中文台词通常为 {}..={} 字。\n- {}\n- 先给出首个完整回应，再自然补充；不得生成旁白、舞台说明、场景账本或导演口吻。",
            self.intent.label(),
            self.target_beats,
            self.min_zh_chars,
            self.max_zh_chars,
            expansion_rule,
        )
    }
}

pub fn plan_companion_reply(user_input: &str, expansion_bias: &str) -> CompanionReplyPlan {
    let input = user_input.trim();
    let normalized_input = input.to_lowercase();
    let matching_input = normalized_input.as_str();
    let explicitly_concise = contains_any(
        matching_input,
        &[
            "一句话",
            "简短",
            "简洁",
            "简单说",
            "只说结论",
            "别展开",
            "短一点",
            "短く",
            "簡潔に",
            "briefly",
            "short answer",
            "concise",
        ],
    );
    let explicitly_expanded = contains_any(
        matching_input,
        &[
            "详细",
            "展开",
            "多说",
            "慢慢讲",
            "讲完整",
            "具体说",
            "多讲",
            "深入",
            "细说",
            "詳しく",
            "もっと詳しく",
            "in detail",
            "elaborate",
            "go into detail",
        ],
    );

    let intent = if contains_any(
        matching_input,
        &[
            "继续",
            "接着",
            "然后呢",
            "再讲",
            "没说完",
            "続けて",
            "その先",
            "continue",
            "go on",
        ],
    ) {
        CompanionReplyIntent::Continuation
    } else if contains_any(
        matching_input,
        &[
            "讲个故事",
            "讲故事",
            "旅行故事",
            "回忆",
            "经历",
            "从前",
            "那次旅行",
            "物語",
            "旅の話",
            "story",
            "travel memory",
        ],
    ) {
        CompanionReplyIntent::Story
    } else if contains_any(
        matching_input,
        &[
            "难受",
            "伤心",
            "不开心",
            "焦虑",
            "害怕",
            "累",
            "疲惫",
            "安慰",
            "陪陪",
            "怎么办",
            "つらい",
            "不安",
            "疲れた",
            "anxious",
            "sad",
            "comfort me",
        ],
    ) {
        CompanionReplyIntent::ComfortOrAdvice
    } else if contains_any(
        matching_input,
        &[
            "为什么",
            "怎么做",
            "如何",
            "区别",
            "比较",
            "步骤",
            "解释",
            "分析",
            "建议",
            "なぜ",
            "どうすれば",
            "why",
            "how",
            "explain",
            "steps",
        ],
    ) {
        CompanionReplyIntent::Explanation
    } else if input.chars().count() <= 8
        || contains_any(
            matching_input,
            &[
                "你好",
                "早安",
                "晚安",
                "谢谢",
                "嗯",
                "好呀",
                "知道了",
                "おはよう",
                "こんばんは",
                "ありがとう",
                "hello",
                "hi",
                "thanks",
            ],
        )
    {
        CompanionReplyIntent::Acknowledgement
    } else {
        CompanionReplyIntent::Ordinary
    };

    let (mut min_zh_chars, mut max_zh_chars, mut target_beats) = match intent {
        CompanionReplyIntent::Acknowledgement => (20usize, 100usize, 1usize),
        CompanionReplyIntent::Ordinary => (80, 220, 2),
        CompanionReplyIntent::ComfortOrAdvice => (120, 320, 3),
        CompanionReplyIntent::Explanation => (180, 480, 4),
        CompanionReplyIntent::Story => (280, 800, 5),
        CompanionReplyIntent::Continuation => (280, 800, 5),
    };

    if explicitly_concise {
        min_zh_chars = min_zh_chars.min(40);
        max_zh_chars = max_zh_chars.min(120);
        target_beats = target_beats.min(2);
    } else {
        let effective_bias = if explicitly_expanded {
            "rich"
        } else {
            expansion_bias.trim()
        };
        match effective_bias {
            "concise" => {
                min_zh_chars = min_zh_chars.saturating_mul(3).div_ceil(4).max(20);
                max_zh_chars = max_zh_chars.saturating_mul(3).div_ceil(4).max(80);
                target_beats = target_beats.saturating_sub(1).max(1);
            }
            "rich" => {
                min_zh_chars = min_zh_chars.saturating_mul(5).div_ceil(4);
                max_zh_chars = max_zh_chars.saturating_mul(5).div_ceil(4);
                target_beats = target_beats.saturating_add(1);
            }
            _ => {}
        }
    }

    CompanionReplyPlan {
        intent,
        target_beats: target_beats.clamp(1, 6),
        min_zh_chars: min_zh_chars.clamp(20, 800),
        max_zh_chars: max_zh_chars.clamp(80, 800).max(min_zh_chars),
        explicitly_concise,
        explicitly_expanded,
    }
}

fn contains_any(input: &str, needles: &[&str]) -> bool {
    needles.iter().any(|needle| input.contains(needle))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_length_language_overrides_durable_bias() {
        let short = plan_companion_reply("请一句话说清楚为什么", "rich");
        assert!(short.explicitly_concise);
        assert!(short.max_zh_chars <= 120);
        assert!(short.target_beats <= 2);

        let expanded = plan_companion_reply("请详细展开这段经历", "concise");
        assert!(expanded.explicitly_expanded);
        assert!(expanded.min_zh_chars >= 350);
        assert_eq!(expanded.intent, CompanionReplyIntent::Story);
    }

    #[test]
    fn semantic_intent_changes_depth_without_a_classifier_request() {
        let greeting = plan_companion_reply("早安", "balanced");
        let advice = plan_companion_reply("我很焦虑，能陪我想想怎么办吗？", "balanced");
        let story = plan_companion_reply("讲讲你那次旅行故事", "balanced");
        assert!(greeting.target_beats < advice.target_beats);
        assert!(advice.target_beats < story.target_beats);
        assert!(greeting.max_zh_chars < story.min_zh_chars);
    }

    #[test]
    fn continuation_is_never_reduced_to_an_acknowledgement() {
        let plan = plan_companion_reply("继续说下去", "concise");
        assert_eq!(plan.intent, CompanionReplyIntent::Continuation);
        assert!(plan.target_beats >= 4);
        assert!(plan.min_zh_chars >= 210);
    }

    #[test]
    fn multilingual_length_requests_keep_the_same_semantics() {
        assert!(
            plan_companion_reply("Please explain this in detail", "concise").explicitly_expanded
        );
        assert!(plan_companion_reply("短く答えて", "rich").explicitly_concise);
        assert_eq!(
            plan_companion_reply("その先も続けて", "balanced").intent,
            CompanionReplyIntent::Continuation,
        );
    }

    #[test]
    fn english_semantic_cues_are_ascii_case_insensitive() {
        let expanded = plan_companion_reply("PLEASE EXPLAIN THIS IN DETAIL", "concise");
        assert!(expanded.explicitly_expanded);
        assert_eq!(expanded.intent, CompanionReplyIntent::Explanation);

        let concise = plan_companion_reply("GIVE ME A SHORT ANSWER", "rich");
        assert!(concise.explicitly_concise);
    }
}
