use crate::domain::memory::models::MemoryContext;
use crate::domain::memory::scheduler::{WorkingMemoryBudget, WorkingMemoryScheduler};
use crate::infra::database::MemoryRepo;
use crate::infra::loader::config::MemoryConfig;
use crate::infra::providers::openai_compat_client::OpenAiCompatClient;
use crate::interface::LoreEntry;
use crate::service::memory::semantic_retriever::SemanticMemoryRetriever;
use crate::Result;

pub struct LoreBudget {
    pub max_chars: usize,
    pub max_entries: usize,
}

impl Default for LoreBudget {
    fn default() -> Self {
        Self {
            max_chars: 2000,
            max_entries: 10,
        }
    }
}

impl From<&MemoryConfig> for LoreBudget {
    fn from(config: &MemoryConfig) -> Self {
        Self {
            max_chars: config.max_lore_chars,
            max_entries: config.max_lore_entries,
        }
    }
}

pub async fn build_memory_context(
    repo: &dyn MemoryRepo,
    retriever: Option<&SemanticMemoryRetriever>,
    client: Option<&OpenAiCompatClient>,
    embedding_model: &str,
    user_query: &str,
    session_id: &str,
    active_skin: &str,
    outfit_scope: &[String],
    memory_budget: WorkingMemoryBudget,
    lore_budget: LoreBudget,
    cached_lore: Option<Vec<LoreEntry>>,
) -> Result<MemoryContext> {
    build_memory_context_with_keywords(
        repo,
        retriever,
        client,
        embedding_model,
        user_query,
        session_id,
        active_skin,
        outfit_scope,
        &[],
        memory_budget,
        lore_budget,
        cached_lore,
    )
    .await
}

pub async fn build_memory_context_with_keywords(
    repo: &dyn MemoryRepo,
    retriever: Option<&SemanticMemoryRetriever>,
    client: Option<&OpenAiCompatClient>,
    embedding_model: &str,
    user_query: &str,
    session_id: &str,
    active_skin: &str,
    outfit_scope: &[String],
    outfit_keywords: &[String],
    memory_budget: WorkingMemoryBudget,
    lore_budget: LoreBudget,
    cached_lore: Option<Vec<LoreEntry>>,
) -> Result<MemoryContext> {
    let raw_context = build_memory_context_inner(
        repo,
        retriever,
        client,
        embedding_model,
        user_query,
        session_id,
        active_skin,
        outfit_scope,
        outfit_keywords,
        lore_budget,
        cached_lore,
    )
    .await?;
    let scheduler = WorkingMemoryScheduler::from_budget(memory_budget);
    Ok(scheduler.schedule(raw_context))
}

pub async fn build_memory_context_with_budget(
    repo: &dyn MemoryRepo,
    retriever: Option<&SemanticMemoryRetriever>,
    client: Option<&OpenAiCompatClient>,
    embedding_model: &str,
    user_query: &str,
    session_id: &str,
    active_skin: &str,
    outfit_scope: &[String],
    budget: LoreBudget,
    cached_lore: Option<Vec<LoreEntry>>,
) -> Result<MemoryContext> {
    build_memory_context_inner(
        repo,
        retriever,
        client,
        embedding_model,
        user_query,
        session_id,
        active_skin,
        outfit_scope,
        &[],
        budget,
        cached_lore,
    )
    .await
}

async fn build_memory_context_inner(
    repo: &dyn MemoryRepo,
    retriever: Option<&SemanticMemoryRetriever>,
    client: Option<&OpenAiCompatClient>,
    embedding_model: &str,
    user_query: &str,
    session_id: &str,
    active_skin: &str,
    outfit_scope: &[String],
    outfit_keywords: &[String],
    budget: LoreBudget,
    cached_lore: Option<Vec<LoreEntry>>,
) -> Result<MemoryContext> {
    let short_term_history = repo.get_recent_dialogue_turns(12, session_id)?;

    let relevant_history = if !user_query.trim().is_empty() {
        let mut results = repo.search_dialogue_history(user_query, 4, session_id)?;
        let st_texts: std::collections::HashSet<String> = short_term_history
            .iter()
            .map(|t| t.zh_text.clone())
            .collect();
        results.retain(|t| !st_texts.contains(&t.zh_text));
        results
    } else {
        Vec::new()
    };

    let mut lore_entries = Vec::new();
    if !user_query.trim().is_empty() {
        let all_lore = match cached_lore {
            Some(entries) => entries,
            None => repo.get_all_lore_entries()?,
        };
        let query_clean = user_query.to_lowercase();
        let active_skin_clean = active_skin.to_lowercase();

        let mut all_active_in_scope = Vec::new();
        let mut keyword_triggered = Vec::new();

        for entry in all_lore {
            if !entry.is_active {
                continue;
            }

            if !is_scope_active(&entry, outfit_scope, &active_skin_clean) {
                continue;
            }

            all_active_in_scope.push(entry.clone());

            let mut triggered = is_lore_triggered(&entry, user_query);

            if !triggered && !entry.case_sensitive {
                triggered = is_lore_triggered(&entry, &query_clean);
            }

            if !triggered && entry.scan_depth > 0 && !short_term_history.is_empty() {
                let depth = (entry.scan_depth as usize).min(short_term_history.len());
                let start_idx = short_term_history.len() - depth;
                let recent_turns = &short_term_history[start_idx..];
                let combined_history: String = recent_turns
                    .iter()
                    .map(|t| format!("{} {}", t.zh_text, t.ja_text))
                    .collect::<Vec<_>>()
                    .join(" ");

                triggered = is_lore_triggered(&entry, &combined_history);
            }

            if !triggered && !outfit_keywords.is_empty() {
                triggered = is_lore_triggered_by_keywords(&entry, outfit_keywords);
            }

            if triggered {
                keyword_triggered.push(entry);
            }
        }

        // Rank active lore entries semantically.
        let semantic_matches = if let (Some(ret), Some(cli)) = (retriever, client) {
            ret.rank_lore_entries(
                repo,
                cli,
                embedding_model,
                user_query,
                &all_active_in_scope,
                budget.max_entries,
            )
            .await
            .unwrap_or_default()
        } else {
            Vec::new()
        };

        // Combine keyword triggers and semantic matches using a hybrid score.
        let mut scored_lore: Vec<(LoreEntry, f64)> = Vec::new();
        for entry in keyword_triggered {
            let score = 0.65 + priority_component(&entry);
            scored_lore.push((entry, score));
        }
        for entry in semantic_matches {
            let semantic_score = 0.35 * entry.similarity as f64 + priority_component(&entry.entry);
            if let Some((_, score)) = scored_lore
                .iter_mut()
                .find(|(existing, _)| existing.key == entry.entry.key)
            {
                *score += semantic_score;
            } else {
                scored_lore.push((entry.entry, semantic_score));
            }
        }

        scored_lore.sort_by(|a, b| {
            b.1.partial_cmp(&a.1)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| b.0.priority.cmp(&a.0.priority))
        });
        lore_entries = scored_lore.into_iter().map(|(entry, _)| entry).collect();
        lore_entries = select_lore_within_budget(&lore_entries, &budget);
    }

    let user_facts = repo.get_all_user_facts()?;
    let character_states = repo.get_all_character_states()?;

    Ok(MemoryContext {
        short_term_history,
        user_facts,
        character_states,
        relevant_history,
        lore_entries,
    })
}

fn priority_component(entry: &LoreEntry) -> f64 {
    ((entry.priority.max(0) as f64) / 1000.0).min(0.10)
}

fn is_scope_active(entry: &LoreEntry, outfit_scope: &[String], active_skin: &str) -> bool {
    let scope = entry.scope.trim();
    if scope.is_empty() || scope == "global" {
        return true;
    }
    let scope_lower = scope.to_lowercase();
    if outfit_scope
        .iter()
        .any(|tag| tag.to_lowercase() == scope_lower)
    {
        return true;
    }
    if active_skin.contains(&scope_lower) {
        return true;
    }
    false
}

fn is_lore_triggered(entry: &LoreEntry, text: &str) -> bool {
    let keys: Vec<String> = entry.key.split(',').map(|s| s.trim().to_string()).collect();

    let any_primary = match entry.match_mode.as_str() {
        "word" => keys.iter().any(|k| {
            if k.is_empty() {
                return false;
            }
            let pattern = if entry.case_sensitive {
                format!(r"\b{}\b", regex::escape(k))
            } else {
                format!(r"(?i)\b{}\b", regex::escape(k))
            };
            regex::Regex::new(&pattern)
                .map(|r| r.is_match(text))
                .unwrap_or(false)
        }),
        "regex" => keys.iter().any(|k| {
            if k.is_empty() {
                return false;
            }
            let flags = if entry.case_sensitive { "" } else { "(?i)" };
            let pattern = format!("{}{}", flags, k);
            regex::Regex::new(&pattern)
                .map(|r| r.is_match(text))
                .unwrap_or(false)
        }),
        "exact" => keys.iter().any(|k| {
            if k.is_empty() {
                return false;
            }
            if entry.case_sensitive {
                text == k
            } else {
                text.to_lowercase() == k.to_lowercase()
            }
        }),
        _ => {
            if entry.case_sensitive {
                keys.iter().any(|k| !k.is_empty() && text.contains(k))
            } else {
                let text_lower = text.to_lowercase();
                keys.iter()
                    .any(|k| !k.is_empty() && text_lower.contains(&k.to_lowercase()))
            }
        }
    };

    if !any_primary {
        return false;
    }

    if !entry.secondary_keys.trim().is_empty() {
        let secondary: Vec<String> = entry
            .secondary_keys
            .split(',')
            .map(|s| s.trim().to_string())
            .collect();
        let all_secondary = if entry.case_sensitive {
            secondary.iter().all(|k| k.is_empty() || text.contains(k))
        } else {
            let text_lower = text.to_lowercase();
            secondary
                .iter()
                .all(|k| k.is_empty() || text_lower.contains(&k.to_lowercase()))
        };
        if !all_secondary {
            return false;
        }
    }
    true
}

fn is_lore_triggered_by_keywords(entry: &LoreEntry, keywords: &[String]) -> bool {
    let keys: Vec<String> = entry.key.split(',').map(|s| s.trim().to_string()).collect();
    for keyword in keywords {
        if keyword.trim().is_empty() {
            continue;
        }
        let keyword_lower = keyword.to_lowercase();
        for key in &keys {
            if key.is_empty() {
                continue;
            }
            if entry.case_sensitive {
                if keyword.contains(key) || key.contains(keyword) {
                    return true;
                }
            } else {
                let key_lower = key.to_lowercase();
                if keyword_lower.contains(&key_lower) || key_lower.contains(&keyword_lower) {
                    return true;
                }
            }
        }
    }
    false
}

fn select_lore_within_budget(entries: &[LoreEntry], budget: &LoreBudget) -> Vec<LoreEntry> {
    let mut selected = Vec::new();
    let mut total_chars = 0;
    for entry in entries {
        if selected.len() >= budget.max_entries {
            break;
        }
        let entry_chars = entry.value.len() + entry.key.len() + 20;
        if total_chars + entry_chars > budget.max_chars {
            continue;
        }
        selected.push(entry.clone());
        total_chars += entry_chars;
    }
    selected
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::interface::LoreEntry;

    fn make_entry(key: &str, match_mode: &str, case_sensitive: bool) -> LoreEntry {
        LoreEntry {
            key: key.to_string(),
            value: "test value".to_string(),
            is_active: true,
            source: "manual".to_string(),
            secondary_keys: String::new(),
            priority: 100,
            insertion_position: "in_context".to_string(),
            scan_depth: 5,
            scope: "global".to_string(),
            match_mode: match_mode.to_string(),
            case_sensitive,
        }
    }

    #[test]
    fn test_substring_match() {
        let entry = make_entry("魔女,伊蕾娜", "substring", false);
        assert!(is_lore_triggered(&entry, "你好魔女"));
        assert!(is_lore_triggered(&entry, "伊蕾娜是谁"));
        assert!(!is_lore_triggered(&entry, "你好世界"));
    }

    #[test]
    fn test_word_boundary_match() {
        let entry = make_entry("cat", "word", false);
        assert!(is_lore_triggered(&entry, "I have a cat"));
        assert!(!is_lore_triggered(&entry, "category"));
    }

    #[test]
    fn test_exact_match() {
        let entry = make_entry("hello", "exact", false);
        assert!(is_lore_triggered(&entry, "hello"));
        assert!(is_lore_triggered(&entry, "HELLO"));
        assert!(!is_lore_triggered(&entry, "hello world"));
    }

    #[test]
    fn test_case_sensitive() {
        let entry = make_entry("Hello", "substring", true);
        assert!(is_lore_triggered(&entry, "Hello world"));
        assert!(!is_lore_triggered(&entry, "hello world"));
    }

    #[test]
    fn test_scope_global() {
        let entry = make_entry("test", "substring", false);
        assert!(is_scope_active(&entry, &[], ""));
    }

    #[test]
    fn test_scope_outfit_match() {
        let mut entry = make_entry("test", "substring", false);
        entry.scope = "witch".to_string();
        let scope = vec!["witch".to_string(), "travel".to_string()];
        assert!(is_scope_active(&entry, &scope, ""));
    }

    #[test]
    fn test_scope_skin_fallback() {
        let mut entry = make_entry("test", "substring", false);
        entry.scope = "default".to_string();
        assert!(is_scope_active(&entry, &[], "clothing/default/default.psd"));
    }

    #[test]
    fn test_keyword_auto_activation_substring() {
        let entry = make_entry("魔女", "substring", false);
        let keywords = vec!["魔女".to_string(), "旅行".to_string()];
        assert!(is_lore_triggered_by_keywords(&entry, &keywords));
    }

    #[test]
    fn test_keyword_auto_activation_case_insensitive() {
        let entry = make_entry("Witch", "substring", false);
        let keywords = vec!["witch".to_string()];
        assert!(is_lore_triggered_by_keywords(&entry, &keywords));
    }

    #[test]
    fn test_keyword_auto_activation_no_match() {
        let entry = make_entry("魔女", "substring", false);
        let keywords = vec!["学生".to_string(), "日常".to_string()];
        assert!(!is_lore_triggered_by_keywords(&entry, &keywords));
    }

    #[test]
    fn test_keyword_auto_activation_empty_keywords() {
        let entry = make_entry("魔女", "substring", false);
        let keywords: Vec<String> = vec![];
        assert!(!is_lore_triggered_by_keywords(&entry, &keywords));
    }

    #[test]
    fn test_keyword_auto_activation_multiple_keys() {
        let entry = make_entry("魔女,伊蕾娜", "substring", false);
        let keywords = vec!["伊蕾娜".to_string()];
        assert!(is_lore_triggered_by_keywords(&entry, &keywords));
    }

    #[test]
    fn test_budget_control() {
        let entries: Vec<LoreEntry> = (0..20)
            .map(|i| {
                let mut e = make_entry(&format!("key{}", i), "substring", false);
                e.priority = 100 - i;
                e.value = "x".repeat(200);
                e
            })
            .collect();
        let budget = LoreBudget {
            max_chars: 1000,
            max_entries: 5,
        };
        let selected = select_lore_within_budget(&entries, &budget);
        assert!(selected.len() <= 5);
        let total: usize = selected
            .iter()
            .map(|e| e.value.len() + e.key.len() + 20)
            .sum();
        assert!(total <= 1000);
    }
}
