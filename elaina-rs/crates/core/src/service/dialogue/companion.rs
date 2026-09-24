//! Desktop Companion pacing guidance.
//!
//! The spoken-beat parser needs an upper bound, but a user's words should not
//! be classified into a mandatory reply shape or character quota.

pub const COMPANION_BEAT_SCHEMA_ID: &str = "elaina.companion-beat.v1";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompanionPacing {
    ExplicitlyConcise,
    ExplicitlyExpanded,
    PrefersConcise,
    PrefersRich,
    Natural,
}

impl CompanionPacing {
    pub fn label(self) -> &'static str {
        match self {
            Self::ExplicitlyConcise => "explicitly_concise",
            Self::ExplicitlyExpanded => "explicitly_expanded",
            Self::PrefersConcise => "prefers_concise",
            Self::PrefersRich => "prefers_rich",
            Self::Natural => "natural",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompanionReplyPlan {
    pub pacing: CompanionPacing,
}

impl CompanionReplyPlan {
    pub fn max_beats(&self) -> usize {
        if self.pacing == CompanionPacing::ExplicitlyConcise {
            2
        } else {
            6
        }
    }

    pub fn trusted_instruction(&self) -> &'static str {
        match self.pacing {
            CompanionPacing::ExplicitlyConcise => {
                "## 对话节奏\n用户明确要求简短：直接回应要点，足够时立即结束，不添加例行铺垫或总结。"
            }
            CompanionPacing::ExplicitlyExpanded => {
                "## 对话节奏\n用户明确要求展开或继续：接住具体问题或上文，补足有用的细节；内容说完后自然停下。"
            }
            CompanionPacing::PrefersConcise => {
                "## 对话节奏\n通常简洁地回应，但若本轮话题需要解释、陪伴或讲述，可以自然展开；不要省略关键内容。"
            }
            CompanionPacing::PrefersRich => {
                "## 对话节奏\n可以更细致地交流，但只说与当前话题有关的内容；不为显得丰富而重复或硬加故事。"
            }
            CompanionPacing::Natural => {
                "## 对话节奏\n依本轮话题、用户语气和上文决定说多少。简短回应可以只用一个片段；需要解释或讲述时自然展开，内容说完便停下。"
            }
        }
    }
}

pub fn plan_companion_reply(user_input: &str, expansion_bias: &str) -> CompanionReplyPlan {
    let input = user_input.trim().to_lowercase();
    let explicitly_concise = contains_any(
        &input,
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
        &input,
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
            "继续说",
            "接着讲",
            "然后呢",
            "詳しく",
            "もっと詳しく",
            "続けて",
            "その先",
            "in detail",
            "elaborate",
            "go into detail",
            "continue",
            "go on",
        ],
    );
    let pacing = if explicitly_concise {
        CompanionPacing::ExplicitlyConcise
    } else if explicitly_expanded {
        CompanionPacing::ExplicitlyExpanded
    } else {
        match expansion_bias.trim() {
            "concise" => CompanionPacing::PrefersConcise,
            "rich" => CompanionPacing::PrefersRich,
            _ => CompanionPacing::Natural,
        }
    };
    CompanionReplyPlan { pacing }
}

fn contains_any(input: &str, needles: &[&str]) -> bool {
    needles.iter().any(|needle| input.contains(needle))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_length_request_overrides_durable_preference() {
        let short = plan_companion_reply("请一句话说清楚为什么", "rich");
        assert_eq!(short.pacing, CompanionPacing::ExplicitlyConcise);
        assert_eq!(short.max_beats(), 2);

        let expanded = plan_companion_reply("请详细展开这段经历", "concise");
        assert_eq!(expanded.pacing, CompanionPacing::ExplicitlyExpanded);
        assert_eq!(expanded.max_beats(), 6);
    }

    #[test]
    fn ordinary_utterances_have_no_keyword_based_length_quota() {
        for input in [
            "早安",
            "我很焦虑，能陪我想想怎么办吗？",
            "讲讲你那次旅行故事",
        ] {
            let plan = plan_companion_reply(input, "balanced");
            assert_eq!(plan.pacing, CompanionPacing::Natural);
            assert_eq!(plan.max_beats(), 6);
            assert!(!plan.trusted_instruction().contains("字"));
            assert!(!plan.trusted_instruction().contains("目标"));
        }
    }

    #[test]
    fn continuation_can_expand_even_with_concise_preference() {
        let plan = plan_companion_reply("继续说下去", "concise");
        assert_eq!(plan.pacing, CompanionPacing::ExplicitlyExpanded);
        assert_eq!(plan.max_beats(), 6);
    }

    #[test]
    fn multilingual_requests_are_case_insensitive() {
        assert_eq!(
            plan_companion_reply("Please explain this in detail", "concise").pacing,
            CompanionPacing::ExplicitlyExpanded,
        );
        assert_eq!(
            plan_companion_reply("短く答えて", "rich").pacing,
            CompanionPacing::ExplicitlyConcise,
        );
        assert_eq!(
            plan_companion_reply("その先も続けて", "balanced").pacing,
            CompanionPacing::ExplicitlyExpanded,
        );
        assert_eq!(
            plan_companion_reply("GIVE ME A SHORT ANSWER", "rich").pacing,
            CompanionPacing::ExplicitlyConcise,
        );
    }
}
