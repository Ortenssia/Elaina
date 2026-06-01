use crate::infra::database::models::{DialogueTurn, LoreEntry, UserFact};
use crate::infra::loader::config::MemoryConfig;
use crate::domain::memory::models::MemoryContext;

pub struct TokenEstimator;

impl TokenEstimator {
    /// Estimates the token count of a given string.
    /// Uses heuristic rules:
    /// - 1 ASCII word (alphanumeric block) ≈ 1.3 tokens.
    /// - 1 ASCII punctuation/whitespace ≈ 0.25 tokens.
    /// - 1 CJK character ≈ 1.5 tokens.
    pub fn estimate_tokens(text: &str) -> usize {
        let mut total_tokens = 0.0;
        let mut english_word_chars = 0;

        for ch in text.chars() {
            if ch.is_ascii_alphanumeric() {
                english_word_chars += 1;
            } else {
                if english_word_chars > 0 {
                    total_tokens += (english_word_chars as f64 / 4.0).max(1.0) * 1.3;
                    english_word_chars = 0;
                }
                if ch.is_whitespace() || ch.is_ascii_punctuation() {
                    total_tokens += 0.25;
                } else {
                    total_tokens += 1.5;
                }
            }
        }

        if english_word_chars > 0 {
            total_tokens += (english_word_chars as f64 / 4.0).max(1.0) * 1.3;
        }

        total_tokens.round() as usize
    }

    pub fn turn_tokens(turn: &DialogueTurn) -> usize {
        Self::estimate_tokens(&turn.sender)
            + Self::estimate_tokens(&turn.zh_text)
            + Self::estimate_tokens(&turn.ja_text)
            + 10 // Formatting overhead
    }

    pub fn fact_tokens(fact: &UserFact) -> usize {
        Self::estimate_tokens(&fact.key) + Self::estimate_tokens(&fact.value) + 10
        // Formatting overhead
    }

    pub fn lore_tokens(entry: &LoreEntry) -> usize {
        Self::estimate_tokens(&entry.key) + Self::estimate_tokens(&entry.value) + 20
        // Formatting overhead
    }
}

#[derive(Debug, Clone)]
pub struct WorkingMemoryBudget {
    pub max_total_tokens: usize,
    pub system_prompt_tokens: usize,
    pub facts_ratio: f64,
    pub lore_ratio: f64,
    pub relevant_history_ratio: f64,
    pub min_dialogue_tokens: usize,
}

impl Default for WorkingMemoryBudget {
    fn default() -> Self {
        Self {
            max_total_tokens: 3000,
            system_prompt_tokens: 800,
            facts_ratio: 0.15,
            lore_ratio: 0.25,
            relevant_history_ratio: 0.30,
            min_dialogue_tokens: 500,
        }
    }
}

impl WorkingMemoryBudget {
    pub fn new(max_total: usize) -> Self {
        Self {
            max_total_tokens: max_total,
            system_prompt_tokens: (max_total * 25) / 100,
            ..Self::default()
        }
    }
}

impl From<&MemoryConfig> for WorkingMemoryBudget {
    fn from(config: &MemoryConfig) -> Self {
        Self {
            max_total_tokens: config.input_budget_tokens(),
            system_prompt_tokens: config.system_prompt_tokens as usize,
            facts_ratio: config.facts_ratio,
            lore_ratio: config.lore_ratio,
            relevant_history_ratio: config.relevant_history_ratio,
            min_dialogue_tokens: config.min_dialogue_tokens as usize,
        }
    }
}

#[derive(Debug, Clone)]
pub struct WorkingMemoryScheduler {
    pub max_total_tokens: usize,
    pub system_prompt_tokens: usize,
    pub facts_budget: usize,
    pub lore_budget: usize,
    pub relevant_history_ratio: f64,
    pub min_dialogue_tokens: usize,
}

impl Default for WorkingMemoryScheduler {
    fn default() -> Self {
        Self::from_budget(WorkingMemoryBudget::default())
    }
}

impl WorkingMemoryScheduler {
    pub fn new(max_total: usize) -> Self {
        Self::from_budget(WorkingMemoryBudget::new(max_total))
    }

    pub fn from_budget(budget: WorkingMemoryBudget) -> Self {
        let facts_ratio = budget.facts_ratio.clamp(0.0, 0.60);
        let lore_ratio = budget.lore_ratio.clamp(0.0, 0.60);
        let relevant_history_ratio = budget.relevant_history_ratio.clamp(0.0, 0.80);
        let reserved_system = budget.system_prompt_tokens.min(budget.max_total_tokens);
        Self {
            max_total_tokens: budget.max_total_tokens,
            system_prompt_tokens: reserved_system,
            facts_budget: (budget.max_total_tokens as f64 * facts_ratio).round() as usize,
            lore_budget: (budget.max_total_tokens as f64 * lore_ratio).round() as usize,
            relevant_history_ratio,
            min_dialogue_tokens: budget.min_dialogue_tokens,
        }
    }

    /// Trims a MemoryContext to fit within the dynamically calculated token budgets.
    pub fn schedule(&self, mut context: MemoryContext) -> MemoryContext {
        // 1. Facts scheduling (confidence first, recency as tie-breaker).
        context.user_facts.sort_by(|a, b| {
            b.confidence
                .partial_cmp(&a.confidence)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| b.updated_at.cmp(&a.updated_at))
        });
        let mut selected_facts = Vec::new();
        let mut facts_tokens_used = 0;
        for fact in context.user_facts {
            let tok = TokenEstimator::fact_tokens(&fact);
            if facts_tokens_used + tok <= self.facts_budget {
                selected_facts.push(fact);
                facts_tokens_used += tok;
            }
        }
        context.user_facts = selected_facts;

        // 2. Lore scheduling. Ranking is prepared upstream by the retriever/context builder.
        let mut selected_lore = Vec::new();
        let mut lore_tokens_used = 0;
        for lore in context.lore_entries {
            let tok = TokenEstimator::lore_tokens(&lore);
            if lore_tokens_used + tok <= self.lore_budget {
                selected_lore.push(lore);
                lore_tokens_used += tok;
            }
        }
        context.lore_entries = selected_lore;

        // 3. Short term history & Relevant history scheduling
        // Budget for dialogue is the remaining tokens.
        let used_so_far = self.system_prompt_tokens + facts_tokens_used + lore_tokens_used;
        let dialogue_budget = if self.max_total_tokens > used_so_far {
            self.max_total_tokens - used_so_far
        } else {
            self.min_dialogue_tokens
        };

        let relevant_budget =
            (dialogue_budget as f64 * self.relevant_history_ratio).round() as usize;
        let short_term_budget = dialogue_budget - relevant_budget;

        // Trim relevant history
        let mut selected_relevant = Vec::new();
        let mut relevant_tokens_used = 0;
        for turn in context.relevant_history {
            let tok = TokenEstimator::turn_tokens(&turn);
            if relevant_tokens_used + tok <= relevant_budget {
                selected_relevant.push(turn);
                relevant_tokens_used += tok;
            }
        }
        context.relevant_history = selected_relevant;

        // Trim short term history (keeping the most recent turns, i.e., elements at the end)
        let mut short_term_tokens_used = 0;

        // Traverse backwards from the most recent turns
        let mut turns_to_keep = Vec::new();
        for turn in context.short_term_history.iter().rev() {
            let tok = TokenEstimator::turn_tokens(turn);
            // We always try to keep at least the last 2 turns to maintain flow
            if short_term_tokens_used + tok <= short_term_budget || turns_to_keep.len() < 2 {
                turns_to_keep.push(turn.clone());
                short_term_tokens_used += tok;
            } else {
                break;
            }
        }
        turns_to_keep.reverse();
        context.short_term_history = turns_to_keep;

        context
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_token_estimation_heuristic() {
        assert_eq!(TokenEstimator::estimate_tokens("hello"), 2); // hello (5 chars) -> (5*1.3)/4 = 1.625 -> 2 tokens
        assert_eq!(TokenEstimator::estimate_tokens("魔女伊蕾娜"), 8); // 5 CJK -> 5 * 1.5 = 7.5 -> 8 tokens
    }

    #[test]
    fn test_memory_scheduler_budgeting() {
        let scheduler = WorkingMemoryScheduler::new(1000);
        assert_eq!(scheduler.facts_budget, 150);
        assert_eq!(scheduler.lore_budget, 250);
    }
}
