use chrono::{NaiveDateTime, Utc};

use crate::domain::memory::models::MemoryContext;
use crate::domain::memory::scheduler::{WorkingMemoryBudget, WorkingMemoryScheduler};
use crate::infra::database::MemoryRepo;
use crate::infra::loader::config::MemoryConfig;
use crate::infra::providers::openai_compat_client::OpenAiCompatClient;
use crate::interface::LoreEntry;
use crate::service::memory::local_e5::LocalE5Embedder;
use crate::service::memory::semantic_retriever::SemanticMemoryRetriever;
use crate::Result;

const ACTIVE_CONVERSATION_GAP_MINUTES: i64 = 60;
const ACTIVE_CONVERSATION_TURNS: usize = 6;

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
    local_e5: Option<&LocalE5Embedder>,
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
        local_e5,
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
    local_e5: Option<&LocalE5Embedder>,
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
        local_e5,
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
        None,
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
    local_e5: Option<&LocalE5Embedder>,
    embedding_model: &str,
    user_query: &str,
    session_id: &str,
    active_skin: &str,
    outfit_scope: &[String],
    outfit_keywords: &[String],
    budget: LoreBudget,
    cached_lore: Option<Vec<LoreEntry>>,
) -> Result<MemoryContext> {
    let stored_history = repo.get_recent_dialogue_turns(12, session_id)?;
    let last_interaction_at = stored_history.last().map(|turn| turn.timestamp);
    let short_term_history = select_active_recent_turns(stored_history, Utc::now().naive_utc());

    let relevant_history = if refers_to_prior_dialogue(user_query) {
        let mut results = repo.search_dialogue_history(user_query, 4, session_id)?;
        let st_turns: std::collections::HashSet<String> = short_term_history
            .iter()
            .map(dialogue_turn_identity)
            .collect();
        results.retain(|turn| !st_turns.contains(&dialogue_turn_identity(turn)));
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
        let semantic_matches = if let (Some(ret), Some(local)) = (retriever, local_e5) {
            if local.is_index_ready() {
                ret.rank_lore_entries_local(
                    repo,
                    local,
                    embedding_model,
                    user_query,
                    &all_active_in_scope,
                    budget.max_entries,
                )
                .await
                .unwrap_or_default()
            } else {
                Vec::new()
            }
        } else if let (Some(ret), Some(cli)) = (retriever, client) {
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

    let user_facts = rank_user_facts_for_query(repo.get_all_user_facts()?, user_query);
    let character_states = repo.get_all_character_states()?;

    Ok(MemoryContext {
        short_term_history,
        last_interaction_at,
        offline_travel_bridge: None,
        user_facts,
        character_states,
        relevant_history,
        lore_entries,
    })
}

fn select_active_recent_turns(
    turns: Vec<crate::interface::DialogueTurn>,
    now: NaiveDateTime,
) -> Vec<crate::interface::DialogueTurn> {
    let Some(latest) = turns.last() else {
        return Vec::new();
    };
    let age = now.signed_duration_since(latest.timestamp).num_minutes();
    if !(0..=ACTIVE_CONVERSATION_GAP_MINUTES).contains(&age) {
        return Vec::new();
    }
    let mut start = turns.len() - 1;
    while start > 0 && turns.len() - start < ACTIVE_CONVERSATION_TURNS {
        let gap = turns[start]
            .timestamp
            .signed_duration_since(turns[start - 1].timestamp)
            .num_minutes();
        if !(0..=ACTIVE_CONVERSATION_GAP_MINUTES).contains(&gap) {
            break;
        }
        start -= 1;
    }
    turns[start..].to_vec()
}

fn refers_to_prior_dialogue(query: &str) -> bool {
    let query = query.trim().to_lowercase();
    [
        "刚才",
        "之前",
        "以前",
        "上次",
        "上回",
        "昨天",
        "前天",
        "记得",
        "说过",
        "提过",
        "提到过",
        "聊过",
        "谈过",
        "接着",
        "继续",
        "那件事",
        "那个话题",
        "下午说",
        "下午提",
        "今天下午那",
        "earlier",
        "previous",
        "remember",
        "last time",
        "yesterday",
        "さっき",
        "昨日",
        "覚えて",
        "続き",
    ]
    .iter()
    .any(|marker| query.contains(marker))
}

fn dialogue_turn_identity(turn: &crate::interface::DialogueTurn) -> String {
    format!(
        "{}\0{}\0{}\0{}",
        turn.timestamp, turn.sender, turn.zh_text, turn.ja_text
    )
}

fn rank_user_facts_for_query(
    mut facts: Vec<crate::interface::UserFact>,
    user_query: &str,
) -> Vec<crate::interface::UserFact> {
    let query = user_query.trim().to_lowercase();
    if query.is_empty() || is_general_memory_query(&query) {
        return facts;
    }

    let mut scored = facts
        .drain(..)
        .map(|fact| {
            let searchable =
                format!("{} {}", fact.key.replace('_', " "), fact.value).to_lowercase();
            let score = character_ngram_overlap(&query, &searchable);
            (fact, score)
        })
        .collect::<Vec<_>>();
    scored.sort_by(|(a, a_score), (b, b_score)| {
        b_score
            .partial_cmp(a_score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| {
                b.confidence
                    .partial_cmp(&a.confidence)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .then_with(|| b.updated_at.cmp(&a.updated_at))
    });

    scored
        .into_iter()
        .filter(|(fact, score)| {
            *score >= 0.10
                && meaningful_fact_overlap(
                    &query,
                    &format!("{} {}", fact.key.replace('_', " "), fact.value).to_lowercase(),
                )
        })
        .take(12)
        .map(|(fact, _)| fact)
        .collect()
}

fn meaningful_fact_overlap(query: &str, candidate: &str) -> bool {
    let chars = query
        .chars()
        .filter(|ch| !ch.is_whitespace() && !ch.is_ascii_punctuation())
        .collect::<Vec<_>>();
    chars
        .windows(2)
        .any(|pair| candidate.contains(&format!("{}{}", pair[0], pair[1])))
}

fn is_general_memory_query(query: &str) -> bool {
    [
        "记得我",
        "关于我",
        "我是谁",
        "我的资料",
        "我的偏好",
        "what do you remember",
        "about me",
        "remember me",
    ]
    .iter()
    .any(|marker| query.contains(marker))
}

fn character_ngram_overlap(query: &str, candidate: &str) -> f64 {
    let query_chars = query
        .chars()
        .filter(|ch| !ch.is_whitespace() && !ch.is_ascii_punctuation())
        .collect::<Vec<_>>();
    if query_chars.is_empty() {
        return 0.0;
    }
    let candidate_chars = candidate.chars().collect::<Vec<_>>();
    let mut query_grams = std::collections::HashSet::new();
    for ch in &query_chars {
        query_grams.insert(ch.to_string());
    }
    for window in query_chars.windows(2) {
        query_grams.insert(format!("{}{}", window[0], window[1]));
    }
    let mut candidate_grams = std::collections::HashSet::new();
    for ch in &candidate_chars {
        candidate_grams.insert(ch.to_string());
    }
    for window in candidate_chars.windows(2) {
        candidate_grams.insert(format!("{}{}", window[0], window[1]));
    }
    let overlap = query_grams.intersection(&candidate_grams).count();
    overlap as f64 / query_grams.len() as f64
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
    use crate::infra::database::postgres::PgExecutor;
    use crate::infra::database::postgres_memory::PostgresMemoryRepository;
    use crate::infra::database::MemoryRepo;
    use crate::infra::loader::canonical_world_book::load_canonical_world_book;
    use crate::interface::LoreEntry;
    use std::path::Path;

    fn fact(key: &str, value: &str, confidence: f64) -> crate::interface::UserFact {
        crate::interface::UserFact {
            key: key.to_string(),
            value: value.to_string(),
            confidence,
            updated_at: chrono::Utc::now().naive_utc(),
        }
    }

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

    #[test]
    fn user_facts_are_ranked_for_the_current_topic() {
        let facts = vec![
            fact("user_favorite_drink", "喜欢红茶", 0.8),
            fact("user_project", "正在制作桌宠", 0.99),
            fact("user_city", "住在杭州", 0.9),
        ];

        let selected = rank_user_facts_for_query(facts, "我平时喜欢喝什么？");

        assert_eq!(selected.len(), 1);
        assert_eq!(selected[0].key, "user_favorite_drink");
    }

    #[test]
    fn unrelated_facts_do_not_leak_into_a_new_topic() {
        let facts = vec![
            fact("user_alpha", "甲", 0.4),
            fact("user_beta", "乙", 0.9),
            fact("user_gamma", "丙", 0.8),
        ];

        let selected = rank_user_facts_for_query(facts, "解释一下量子隧穿");

        assert!(selected.is_empty());
    }

    #[test]
    fn afternoon_topic_expires_but_cross_midnight_continuity_survives() {
        let timestamp = |day, hour, minute| {
            chrono::NaiveDate::from_ymd_opt(2026, 9, day)
                .unwrap()
                .and_hms_opt(hour, minute, 0)
                .unwrap()
        };
        let turn = |text: &str, at| crate::interface::DialogueTurn {
            sender: "user".into(),
            zh_text: text.into(),
            ja_text: String::new(),
            timestamp: at,
            mood_state: String::new(),
        };
        let afternoon = turn("下午喝了苏打水", timestamp(24, 15, 0));
        let evening = turn("晚上继续聊书", timestamp(24, 23, 50));
        let midnight = turn("然后呢", timestamp(25, 0, 10));
        let selected = select_active_recent_turns(
            vec![afternoon.clone(), evening, midnight],
            timestamp(25, 0, 11),
        );
        assert_eq!(selected.len(), 2);
        assert!(!selected.iter().any(|item| item.zh_text.contains("苏打水")));
        assert!(select_active_recent_turns(vec![afternoon], timestamp(25, 0, 11)).is_empty());
        assert!(refers_to_prior_dialogue("下午提到的苏打水呢？"));
        assert!(!refers_to_prior_dialogue("今晚有什么新想法？"));
    }

    #[tokio::test]
    async fn old_dialogue_is_recalled_only_when_the_user_asks_for_it() {
        let repo = PostgresMemoryRepository::new_for_tests().expect("isolated repository");
        repo.add_dialogue_turn("user", "下午喝了苏打水", "", "Normal", "default")
            .unwrap();
        repo.add_dialogue_turn("elaina", "苏打水味道如何？", "", "Normal", "default")
            .unwrap();
        repo.upsert_user_fact("user_drink", "喜欢苏打水", 0.9)
            .unwrap();
        let old = (Utc::now() - chrono::Duration::hours(8)).to_rfc3339();
        repo.database()
            .connection()
            .unwrap()
            .execute("UPDATE dialogue_history SET timestamp=$1", &[&old])
            .unwrap();

        let build = |query: &'static str| {
            build_memory_context_with_budget(
                &repo,
                None,
                None,
                "",
                query,
                "default",
                "",
                &[],
                LoreBudget::default(),
                Some(Vec::new()),
            )
        };
        let fresh = build("今晚有什么新想法？").await.unwrap();
        assert!(fresh.short_term_history.is_empty());
        assert!(fresh.relevant_history.is_empty());
        assert!(fresh.user_facts.is_empty());
        assert!(fresh.last_interaction_at.is_some());

        let recalled = build("下午提到的苏打水呢？").await.unwrap();
        assert!(recalled.short_term_history.is_empty());
        assert!(recalled
            .relevant_history
            .iter()
            .any(|turn| turn.zh_text.contains("苏打水")));
    }

    #[tokio::test]
    async fn canonical_world_book_alias_reaches_context_without_embeddings() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../..")
            .join("Characters/Elaina/World/Canon/world_book.yaml");
        let book = load_canonical_world_book(&path, "elaina").expect("canonical manifest");
        let repo = PostgresMemoryRepository::new_for_tests().expect("repository");
        repo.sync_managed_lore_entries(&book.source, &book.entries)
            .expect("managed lore sync");

        let context = build_memory_context_with_budget(
            &repo,
            None,
            None,
            "",
            "芙兰老师和你是什么关系？",
            "default",
            "",
            &[],
            LoreBudget {
                max_chars: 3_500,
                max_entries: 16,
            },
            Some(repo.get_all_lore_entries().expect("cached lore")),
        )
        .await
        .expect("memory context");

        assert_eq!(context.lore_entries.len(), 1);
        assert!(context.lore_entries[0].key.contains("フラン"));
        assert!(context.lore_entries[0].value.contains("老师"));
    }

    #[tokio::test]
    async fn canonical_world_book_retrieves_behavior_and_place_topics_without_embeddings() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../..")
            .join("Characters/Elaina/World/Canon/world_book.yaml");
        let book = load_canonical_world_book(&path, "elaina").expect("canonical manifest");
        let repo = PostgresMemoryRepository::new_for_tests().expect("repository");
        repo.sync_managed_lore_entries(&book.source, &book.entries)
            .expect("managed lore sync");
        let cached_lore = repo.get_all_lore_entries().expect("cached lore");

        let diary_context = build_memory_context_with_budget(
            &repo,
            None,
            None,
            "",
            "你写旅行日记是为了什么？",
            "default",
            "",
            &[],
            LoreBudget {
                max_chars: 3_500,
                max_entries: 16,
            },
            Some(cached_lore.clone()),
        )
        .await
        .expect("diary memory context");

        assert_eq!(diary_context.lore_entries.len(), 1);
        assert!(diary_context.lore_entries[0].key.contains("旅行日记"));
        assert!(diary_context.lore_entries[0].value.contains("个人记录"));

        let limits_context = build_memory_context_with_budget(
            &repo,
            None,
            None,
            "",
            "魔女能复活死者吗？",
            "default",
            "",
            &[],
            LoreBudget {
                max_chars: 3_500,
                max_entries: 16,
            },
            Some(cached_lore.clone()),
        )
        .await
        .expect("magic limits memory context");

        assert_eq!(limits_context.lore_entries.len(), 1);
        assert!(limits_context.lore_entries[0].key.contains("复活死者"));
        assert!(limits_context.lore_entries[0]
            .value
            .contains("不能复活死者"));

        let place_context = build_memory_context_with_budget(
            &repo,
            None,
            None,
            "",
            "时钟乡罗斯托福发生过什么？",
            "default",
            "",
            &[],
            LoreBudget {
                max_chars: 3_500,
                max_entries: 16,
            },
            Some(cached_lore),
        )
        .await
        .expect("place memory context");

        assert_eq!(place_context.lore_entries.len(), 1);
        assert!(place_context.lore_entries[0]
            .key
            .contains("时钟乡罗斯特洛夫"));
        assert!(place_context.lore_entries[0].value.contains("艾丝黛儿"));
    }

    #[tokio::test]
    async fn optional_canonical_lore_activates_by_keyword_and_stays_dormant_otherwise() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../..")
            .join("Characters/Elaina/World/Canon/world_book.yaml");
        let book = load_canonical_world_book(&path, "elaina").expect("canonical manifest");
        let repo = PostgresMemoryRepository::new_for_tests().expect("repository");
        repo.sync_managed_lore_entries(&book.source, &book.entries)
            .expect("managed lore sync");
        let cached_lore = repo.get_all_lore_entries().expect("cached lore");

        let activated = build_memory_context_with_budget(
            &repo,
            None,
            None,
            "",
            "月光之国为什么用睡眠时间付款？",
            "default",
            "",
            &[],
            LoreBudget {
                max_chars: 3_500,
                max_entries: 16,
            },
            Some(cached_lore.clone()),
        )
        .await
        .expect("keyword-activated context");

        assert_eq!(activated.lore_entries.len(), 1);
        assert!(activated.lore_entries[0].key.contains("月光之国伊西利雅斯"));
        assert!(activated.lore_entries[0].value.contains("结晶怀表"));

        let dormant = build_memory_context_with_budget(
            &repo,
            None,
            None,
            "",
            "今天晚饭吃什么比较好？",
            "default",
            "",
            &[],
            LoreBudget {
                max_chars: 3_500,
                max_entries: 16,
            },
            Some(cached_lore),
        )
        .await
        .expect("unrelated context");

        assert!(dormant.lore_entries.is_empty());
    }
}
