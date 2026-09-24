use crate::domain::memory::models::MemoryContext;
use crate::infra::loader::config::MemoryConfig;
use crate::interface::{DialogueTurn, LoreEntry, UserFact};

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
        // Preserve the retrieval layer's relevance order. Ratios are soft
        // allocations within a hard shared envelope, never independent quotas.
        let available = self
            .max_total_tokens
            .saturating_sub(self.system_prompt_tokens);
        let dialogue_reserve = self.min_dialogue_tokens.min(available);
        let facts_budget = self
            .facts_budget
            .min(available.saturating_sub(dialogue_reserve));
        let mut selected_facts = Vec::new();
        let mut facts_tokens_used = 0;
        for fact in context.user_facts {
            let tok = TokenEstimator::fact_tokens(&fact);
            if facts_tokens_used + tok <= facts_budget {
                selected_facts.push(fact);
                facts_tokens_used += tok;
            }
        }
        context.user_facts = selected_facts;

        // 2. Lore scheduling. Ranking is prepared upstream by the retriever/context builder.
        let lore_budget = self
            .lore_budget
            .min(available.saturating_sub(facts_tokens_used + dialogue_reserve));
        let mut selected_lore = Vec::new();
        let mut lore_tokens_used = 0;
        for lore in context.lore_entries {
            let tok = TokenEstimator::lore_tokens(&lore);
            if lore_tokens_used + tok <= lore_budget {
                selected_lore.push(lore);
                lore_tokens_used += tok;
            }
        }
        context.lore_entries = selected_lore;

        // 3. Short term history & Relevant history scheduling
        // Budget for dialogue is the remaining tokens.
        let dialogue_budget = available.saturating_sub(facts_tokens_used + lore_tokens_used);
        let relevant_budget = ((dialogue_budget as f64 * self.relevant_history_ratio).round()
            as usize)
            .min(dialogue_budget);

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
        let short_term_budget = dialogue_budget.saturating_sub(relevant_tokens_used);
        let mut short_term_tokens_used = 0;

        // Traverse backwards from the most recent turns
        let mut turns_to_keep = Vec::new();
        for turn in context.short_term_history.iter().rev() {
            let tok = TokenEstimator::turn_tokens(turn);
            if short_term_tokens_used + tok <= short_term_budget {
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
    fn oversized_turns_and_overlapping_allocations_cannot_exceed_budget() {
        for total in [0, 64, 500, 1000, 3000] {
            let scheduler = WorkingMemoryScheduler::from_budget(WorkingMemoryBudget {
                max_total_tokens: total,
                system_prompt_tokens: 800,
                facts_ratio: 0.6,
                lore_ratio: 0.6,
                relevant_history_ratio: 0.8,
                min_dialogue_tokens: 500,
            });
            let timestamp = chrono::Utc::now().naive_utc();
            let mut input = MemoryContext::default();
            input.user_facts = (0..100)
                .map(|i| UserFact {
                    key: format!("user_{i}"),
                    value: "fact".repeat(20),
                    confidence: 0.9,
                    updated_at: timestamp,
                })
                .collect();
            input.lore_entries = (0..100)
                .map(|i| LoreEntry {
                    key: format!("lore_{i}"),
                    value: "lore".repeat(20),
                    is_active: true,
                    source: "fixture".into(),
                    secondary_keys: String::new(),
                    priority: 100,
                    insertion_position: "in_context".into(),
                    scan_depth: 5,
                    scope: "global".into(),
                    match_mode: "substring".into(),
                    case_sensitive: false,
                })
                .collect();
            input.short_term_history = vec![
                DialogueTurn {
                    sender: "user".into(),
                    zh_text: "超长对话".repeat(5000),
                    ja_text: String::new(),
                    timestamp,
                    mood_state: "Normal".into()
                };
                2
            ];
            input.relevant_history = input.short_term_history.clone();
            let output = scheduler.schedule(input);
            let used = output
                .user_facts
                .iter()
                .map(TokenEstimator::fact_tokens)
                .sum::<usize>()
                + output
                    .lore_entries
                    .iter()
                    .map(TokenEstimator::lore_tokens)
                    .sum::<usize>()
                + output
                    .short_term_history
                    .iter()
                    .chain(&output.relevant_history)
                    .map(TokenEstimator::turn_tokens)
                    .sum::<usize>();
            assert!(used + scheduler.system_prompt_tokens <= total);
        }
    }

    #[test]
    fn retrieval_relevance_order_survives_scheduling() {
        let mut input = MemoryContext::default();
        for (key, confidence) in [("user_relevant", 0.3), ("user_unrelated", 0.99)] {
            input.user_facts.push(UserFact {
                key: key.into(),
                value: "value".into(),
                confidence,
                updated_at: chrono::Utc::now().naive_utc(),
            });
        }
        let output = WorkingMemoryScheduler::default().schedule(input);
        assert_eq!(output.user_facts[0].key, "user_relevant");
    }

    #[test]
    fn test_memory_scheduler_budgeting() {
        let scheduler = WorkingMemoryScheduler::new(1000);
        assert_eq!(scheduler.facts_budget, 150);
        assert_eq!(scheduler.lore_budget, 250);
    }
}
