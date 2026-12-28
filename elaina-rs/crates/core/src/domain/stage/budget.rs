//! Unified Theater Play Modes, 3-Tier Modern Long-Context Token Budgets, and Runtime Telemetry.
//!
//! Pure domain contracts: zero I/O, zero external service/runtime dependencies.

use serde::{Deserialize, Serialize};

/// Unified player-facing Theater play mode selector.
///
/// - `Original`: Keep original card & preset untouched (0 extra background calls).
/// - `Immersive` (recommended): Local World Details + cached World Laws + Four-Part Consciousness (4-turn cycle) + Offstage Agendas + `Standard` (256K) token budget.
/// - `DeepSim`: Full simulation with Four-Part Consciousness (2-turn cycle) + `Deep` (512K–1M) token budget.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TheaterPlayMode {
    #[default]
    Original,
    Immersive,
    DeepSim,
}

impl TheaterPlayMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Original => "original",
            Self::Immersive => "immersive",
            Self::DeepSim => "deep_sim",
        }
    }

    pub fn from_str_opt(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "original" | "card" | "raw" => Some(Self::Original),
            "immersive" | "standard" | "recommended" => Some(Self::Immersive),
            "deep_sim" | "deep-sim" | "deepsim" | "deep" => Some(Self::DeepSim),
            _ => None,
        }
    }

    pub fn recommended_budget_tier(&self) -> TheaterBudgetTier {
        match self {
            Self::Original => TheaterBudgetTier::Standard,
            Self::Immersive => TheaterBudgetTier::Standard,
            Self::DeepSim => TheaterBudgetTier::Deep,
        }
    }

    pub fn default_consciousness_cycle(&self) -> u32 {
        match self {
            Self::Original => 4,
            Self::Immersive => 4,
            Self::DeepSim => 2,
        }
    }
}

/// Unified 3-tier Token Budget profile targeting modern long-context models (64K / 256K / 512K–1M).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TheaterBudgetTier {
    Light,
    #[default]
    Standard,
    Deep,
}

impl TheaterBudgetTier {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Standard => "standard",
            Self::Deep => "deep",
        }
    }

    pub fn from_str_opt(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "light" | "lite" | "compact" => Some(Self::Light),
            "standard" | "default" | "normal" => Some(Self::Standard),
            "deep" | "long" | "max" | "ultra" => Some(Self::Deep),
            _ => None,
        }
    }

    pub const fn profile(self) -> TheaterTokenBudgetProfile {
        match self {
            Self::Light => TheaterTokenBudgetProfile {
                tier: Self::Light,
                main_context_tokens: 65_536,
                main_context_max_tokens: 131_072,
                output_reserve_cap_tokens: 8_192,
                world_distill_input_tokens: 32_768,
                world_distill_card_chars: 8_000,
                world_distill_opening_chars: 6_000,
                world_distill_output_tokens: 4_096,
                world_laws_min: 3,
                world_laws_max: 6,
                world_cue_max_tokens: 256,
                world_cue_max_chars: 360,
                consciousness_lore_tokens: 8_192,
                consciousness_delta_tokens: 16_384,
                consciousness_total_input_tokens: 16_384,
                consciousness_output_tokens: 4_096,
                consciousness_cue_max_tokens: 1_024,
                consciousness_cue_max_chars: 1_400,
                consciousness_default_cycle: 4,
            },
            Self::Standard => TheaterTokenBudgetProfile {
                tier: Self::Standard,
                main_context_tokens: 262_144,
                main_context_max_tokens: 1_048_576,
                output_reserve_cap_tokens: 16_384,
                world_distill_input_tokens: 98_304,
                world_distill_card_chars: 12_000,
                world_distill_opening_chars: 8_000,
                world_distill_output_tokens: 8_192,
                world_laws_min: 6,
                world_laws_max: 12,
                world_cue_max_tokens: 512,
                world_cue_max_chars: 768,
                consciousness_lore_tokens: 16_384,
                consciousness_delta_tokens: 32_768,
                consciousness_total_input_tokens: 65_536,
                consciousness_output_tokens: 8_192,
                consciousness_cue_max_tokens: 2_048,
                consciousness_cue_max_chars: 2_800,
                consciousness_default_cycle: 4,
            },
            Self::Deep => TheaterTokenBudgetProfile {
                tier: Self::Deep,
                main_context_tokens: 524_288,
                main_context_max_tokens: 1_048_576,
                output_reserve_cap_tokens: 32_768,
                world_distill_input_tokens: 262_144,
                world_distill_card_chars: 16_000,
                world_distill_opening_chars: 12_000,
                world_distill_output_tokens: 8_192,
                world_laws_min: 6,
                world_laws_max: 12,
                world_cue_max_tokens: 1_024,
                world_cue_max_chars: 1_536,
                consciousness_lore_tokens: 32_768,
                consciousness_delta_tokens: 65_536,
                consciousness_total_input_tokens: 131_072,
                consciousness_output_tokens: 8_192,
                consciousness_cue_max_tokens: 2_048,
                consciousness_cue_max_chars: 2_800,
                consciousness_default_cycle: 2,
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterTokenBudgetProfile {
    pub tier: TheaterBudgetTier,
    pub main_context_tokens: usize,
    pub main_context_max_tokens: usize,
    pub output_reserve_cap_tokens: usize,
    pub world_distill_input_tokens: usize,
    pub world_distill_card_chars: usize,
    pub world_distill_opening_chars: usize,
    pub world_distill_output_tokens: u32,
    pub world_laws_min: usize,
    pub world_laws_max: usize,
    pub world_cue_max_tokens: usize,
    pub world_cue_max_chars: usize,
    pub consciousness_lore_tokens: usize,
    pub consciousness_delta_tokens: usize,
    pub consciousness_total_input_tokens: usize,
    pub consciousness_output_tokens: u32,
    pub consciousness_cue_max_tokens: usize,
    pub consciousness_cue_max_chars: usize,
    pub consciousness_default_cycle: u32,
}

/// Concise runtime status snapshot surfaced inside Prompt Assembly Inspector (Phase 5.1C).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterRuntimeStatusSummary {
    pub play_mode: TheaterPlayMode,
    pub budget_tier: TheaterBudgetTier,
    pub world_enabled: bool,
    pub world_laws_count: usize,
    pub world_lore_included: usize,
    pub world_lore_eligible: usize,
    pub world_triggered_count: usize,
    pub world_cue_tokens: usize,
    pub consciousness_enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub consciousness_template: Option<String>,
    pub consciousness_cycle: u32,
    pub consciousness_manual_only: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub consciousness_last_floor: Option<usize>,
    pub consciousness_pending_turns: usize,
    pub consciousness_uncovered_turns: usize,
    pub context_used_tokens: usize,
    pub context_budget_tokens: usize,
    pub output_reserve_tokens: usize,
    pub extra_model_calls: usize,
}

/// Fast, deterministic pure-domain token count estimator calibrated to `o200k_base`
/// across CJK prose (~0.75 tok/char) and Latin/JSON (~0.27 tok/char).
pub fn estimate_domain_tokens(text: &str) -> usize {
    if text.is_empty() {
        return 0;
    }
    let mut cjk_units = 0usize;
    let mut ascii_units = 0usize;
    for ch in text.chars() {
        if ch.is_ascii() {
            ascii_units += 1;
        } else {
            cjk_units += 1;
        }
    }
    // CJK ~3/4 token per char, ASCII ~1/4 token per char (conservative enough to stay within budget).
    let cjk_toks = (cjk_units * 3 + 3) / 4;
    let ascii_toks = (ascii_units + 3) / 4;
    (cjk_toks + ascii_toks).max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn budget_tiers_match_phase51_long_context_spec() {
        let light = TheaterBudgetTier::Light.profile();
        let std = TheaterBudgetTier::Standard.profile();
        let deep = TheaterBudgetTier::Deep.profile();

        assert_eq!(light.main_context_tokens, 65_536);
        assert_eq!(light.world_distill_input_tokens, 32_768);
        assert_eq!(light.consciousness_total_input_tokens, 16_384);

        assert_eq!(std.main_context_tokens, 262_144);
        assert_eq!(std.output_reserve_cap_tokens, 16_384);
        assert_eq!(std.world_distill_input_tokens, 98_304);
        assert_eq!(std.world_distill_output_tokens, 8_192);
        assert_eq!(std.world_laws_min, 6);
        assert_eq!(std.world_laws_max, 12);
        assert_eq!(std.world_cue_max_tokens, 512);
        assert_eq!(std.consciousness_lore_tokens, 16_384);
        assert_eq!(std.consciousness_delta_tokens, 32_768);
        assert_eq!(std.consciousness_total_input_tokens, 65_536);
        assert_eq!(std.consciousness_output_tokens, 8_192);
        assert_eq!(std.consciousness_cue_max_tokens, 2_048);
        assert_eq!(std.consciousness_default_cycle, 4);

        assert_eq!(deep.main_context_tokens, 524_288);
        assert_eq!(deep.main_context_max_tokens, 1_048_576);
        assert_eq!(deep.output_reserve_cap_tokens, 32_768);
        assert_eq!(deep.world_distill_input_tokens, 262_144);
        assert_eq!(deep.world_cue_max_tokens, 1_024);
        assert_eq!(deep.consciousness_total_input_tokens, 131_072);
        assert_eq!(deep.consciousness_default_cycle, 2);
    }

    #[test]
    fn estimate_domain_tokens_scales_predictably_for_cjk_and_ascii() {
        assert_eq!(estimate_domain_tokens(""), 0);
        let cjk = "银行每月十五日核查酒坊债务与展期契约。".repeat(10);
        let toks = estimate_domain_tokens(&cjk);
        assert!(toks >= 100 && toks <= 220, "got {toks}");
        let ascii = "world_law_trigger_keyword ".repeat(20);
        let atoks = estimate_domain_tokens(&ascii);
        assert!(atoks >= 80 && atoks <= 200, "got {atoks}");
    }
}
