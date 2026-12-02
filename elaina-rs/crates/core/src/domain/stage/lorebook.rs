//! Pure hybrid keyword + semantic vector Lorebook matcher with strict budgets.

use super::LorebookEntry;
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LorebookBudget {
    pub max_entries: usize,
    pub max_chars: usize,
    pub semantic_threshold: f32,
}

impl Default for LorebookBudget {
    fn default() -> Self {
        Self {
            max_entries: 6,
            max_chars: 2400,
            semantic_threshold: 0.42,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct LorebookMatch {
    pub id: String,
    pub content: String,
    pub priority: i32,
    pub score: f32,
    pub matched_by_keyword: bool,
    pub matched_by_semantic: bool,
    pub constant: bool,
}

/// Rank and budget Lorebook entries using constant flags, keyword/selective keys,
/// and optional precomputed semantic similarity scores (`entry.id -> cosine score`).
pub fn match_lorebook_entries(
    entries: &[LorebookEntry],
    haystack: &str,
    semantic_scores: &HashMap<String, f32>,
    budget: LorebookBudget,
) -> Vec<LorebookMatch> {
    if budget.max_entries == 0 || budget.max_chars == 0 || entries.is_empty() {
        return Vec::new();
    }
    let lowered = haystack.to_lowercase();
    let mut candidates = Vec::new();

    for entry in entries {
        if !entry.enabled || entry.content.trim().is_empty() {
            continue;
        }
        let primary_hit = entry
            .keys
            .iter()
            .map(|key| key.trim().to_lowercase())
            .filter(|key| !key.is_empty())
            .any(|key| lowered.contains(&key));
        let secondary_ok = !entry.selective
            || entry.secondary_keys.is_empty()
            || entry
                .secondary_keys
                .iter()
                .map(|key| key.trim().to_lowercase())
                .filter(|key| !key.is_empty())
                .any(|key| lowered.contains(&key));
        let keyword_hit = primary_hit && secondary_ok;

        let sem_score = semantic_scores.get(&entry.id).copied().unwrap_or(0.0);
        let semantic_hit = sem_score >= budget.semantic_threshold;

        if !entry.constant && !keyword_hit && !semantic_hit {
            continue;
        }

        let score = (if entry.constant { 2.0 } else { 0.0 })
            + (if keyword_hit { 1.0 } else { 0.0 })
            + sem_score.max(0.0);

        candidates.push(LorebookMatch {
            id: entry.id.clone(),
            content: entry.content.trim().to_string(),
            priority: entry.priority,
            score,
            matched_by_keyword: keyword_hit,
            matched_by_semantic: semantic_hit,
            constant: entry.constant,
        });
    }

    candidates.sort_by(|a, b| {
        b.constant
            .cmp(&a.constant)
            .then_with(|| b.priority.cmp(&a.priority))
            .then_with(|| b.score.total_cmp(&a.score))
            .then_with(|| a.id.cmp(&b.id))
    });

    let mut selected = Vec::new();
    let mut used_chars = 0usize;
    for candidate in candidates {
        if selected.len() >= budget.max_entries {
            break;
        }
        let len = candidate.content.chars().count();
        if used_chars + len > budget.max_chars {
            continue;
        }
        used_chars += len;
        selected.push(candidate);
    }
    selected
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, keys: &[&str], content: &str, priority: i32) -> LorebookEntry {
        LorebookEntry {
            id: id.into(),
            keys: keys.iter().map(|s| (*s).into()).collect(),
            secondary_keys: Vec::new(),
            content: content.into(),
            priority,
            enabled: true,
            constant: false,
            selective: false,
        }
    }

    #[test]
    fn matches_constant_keyword_and_semantic_entries_within_budget() {
        let mut constant = entry("const", &[], "World rule: magic obeys conservation.", 5);
        constant.constant = true;
        let kw = entry("guild", &["魔法协会", "guild"], "The Magic Guild sits on the hill.", 20);
        let sem = entry("harbor", &["unmatched_key"], "Harbor fog rises at dusk.", 15);
        let mut selective = entry("secret", &["key"], "Hidden vault behind the clock.", 30);
        selective.selective = true;
        selective.secondary_keys = vec!["midnight".into()];

        let mut scores = HashMap::new();
        scores.insert("harbor".into(), 0.78);

        let matched = match_lorebook_entries(
            &[kw, sem, constant, selective],
            "We visited the Magic Guild with a key at noon.",
            &scores,
            LorebookBudget {
                max_entries: 4,
                max_chars: 500,
                semantic_threshold: 0.45,
            },
        );
        let ids: Vec<&str> = matched.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, vec!["const", "guild", "harbor"]);
        assert!(matched[0].constant);
        assert!(matched[1].matched_by_keyword);
        assert!(matched[2].matched_by_semantic);
    }

    #[test]
    fn enforces_max_chars_and_max_entries_budgets() {
        let entries = vec![
            entry("a", &["rain"], &"x".repeat(80), 20),
            entry("b", &["rain"], &"y".repeat(80), 10),
            entry("c", &["rain"], &"z".repeat(40), 5),
        ];
        let matched = match_lorebook_entries(
            &entries,
            "rain",
            &HashMap::new(),
            LorebookBudget {
                max_entries: 2,
                max_chars: 130,
                semantic_threshold: 0.5,
            },
        );
        let ids: Vec<&str> = matched.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, vec!["a", "c"]);
    }
}
