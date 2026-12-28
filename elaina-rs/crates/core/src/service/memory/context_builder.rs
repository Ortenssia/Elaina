use super::lore_snapshot::LoreSnapshot;
use chrono::{NaiveDateTime, Utc};
use std::sync::Arc;

use crate::domain::memory::models::MemoryContext;
use crate::domain::memory::scheduler::{WorkingMemoryBudget, WorkingMemoryScheduler};
use crate::infra::database::MemoryRepo;
use crate::infra::loader::config::MemoryConfig;
use crate::infra::providers::openai_compat_client::OpenAiCompatClient;
use crate::interface::LoreEntry;
use crate::infra::embedding::local_e5::LocalE5Embedder;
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
    cached_lore: Option<Arc<LoreSnapshot>>,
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
    cached_lore: Option<Arc<LoreSnapshot>>,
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
    cached_lore: Option<Arc<LoreSnapshot>>,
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
    cached_lore: Option<Arc<LoreSnapshot>>,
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
            None => Arc::new(LoreSnapshot::new(repo.get_all_lore_entries()?)),
        };
        let query_clean = user_query.to_lowercase();
        let active_skin_clean = active_skin.to_lowercase();

        let mut all_active_in_scope = Vec::new();
        let mut keyword_triggered = Vec::new();

        let mut history_by_depth = std::collections::HashMap::new();
        for (entry, matcher) in all_lore.entries.iter().zip(&all_lore.matchers) {
            if !entry.is_active {
                continue;
            }

            if !is_scope_active(&entry, outfit_scope, &active_skin_clean) {
                continue;
            }

            all_active_in_scope.push(entry);

            let mut triggered = matcher.matches(user_query, &query_clean);

            if !triggered && !entry.case_sensitive {
                triggered = matcher.matches(&query_clean, &query_clean);
            }

            if !triggered && entry.scan_depth > 0 && !short_term_history.is_empty() {
                let depth = (entry.scan_depth as usize).min(short_term_history.len());
                let (history, folded) = history_by_depth.entry(depth).or_insert_with(|| {
                    let history = short_term_history[short_term_history.len() - depth..]
                        .iter()
                        .map(|turn| format!("{} {}", turn.zh_text, turn.ja_text))
                        .collect::<Vec<_>>()
                        .join(" ");
                    let folded = history.to_lowercase();
                    (history, folded)
                });
                triggered = matcher.matches(history, folded);
            }

            if !triggered && !outfit_keywords.is_empty() {
                triggered = matcher.matches_keywords(outfit_keywords);
            }

            if triggered {
                keyword_triggered.push(entry.clone());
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
                .unwrap_or_else(|error| {
                    tracing::warn!(retrieval_mode = "keyword_fallback", reason = %error, "Local semantic recall failed");
                    Vec::new()
                })
            } else {
                tracing::debug!(
                    retrieval_mode = "keyword_fallback",
                    reason = "local_e5_not_ready",
                    "Semantic recall degraded"
                );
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
            .unwrap_or_else(|error| {
                tracing::warn!(retrieval_mode = "keyword_fallback", reason = %error, "Remote semantic recall failed");
                Vec::new()
            })
        } else {
            tracing::debug!(
                retrieval_mode = "keyword_fallback",
                reason = "embedding_unavailable",
                "Semantic recall degraded"
            );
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

    let Some(mut scorer) = FactQueryScorer::new(&query) else {
        // No scorable characters: nothing can reach the relevance floor.
        return Vec::new();
    };

    // One linear pass per fact; relevance filtering happens before sorting so
    // only candidates that can be returned are ordered. Filtering is per-item,
    // so the stable sort yields the same order as sorting everything first.
    let mut scored = facts
        .drain(..)
        .filter_map(|fact| {
            let searchable =
                format!("{} {}", fact.key.replace('_', " "), fact.value).to_lowercase();
            let (score, shares_bigram) = scorer.score(&searchable);
            (score >= 0.10 && shares_bigram).then_some((fact, score))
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

    scored.into_iter().take(12).map(|(fact, _)| fact).collect()
}

/// Packs a character unigram (`second == None`) or bigram into one hashable
/// key. `u32::MAX` is not a valid `char`, so unigrams never collide with
/// bigrams.
fn gram_key(first: char, second: Option<char>) -> u64 {
    ((first as u64) << 32) | second.map_or(u32::MAX as u64, |ch| ch as u64)
}

/// Query-side character n-grams prepared once per turn.
///
/// Equivalent to `character_ngram_overlap` plus `meaningful_fact_overlap`,
/// but the query set is built once (instead of once per fact) from packed
/// integer keys (instead of heap strings), and each candidate is scanned once
/// with no allocation: `O(Q + ΣC)` instead of `O(F·(Q + C) + F·Q·C)`.
struct FactQueryScorer {
    index: std::collections::HashMap<u64, usize>,
    is_bigram: Vec<bool>,
    seen_in: Vec<u32>,
    generation: u32,
}

impl FactQueryScorer {
    fn new(query: &str) -> Option<Self> {
        let chars = query
            .chars()
            .filter(|ch| !ch.is_whitespace() && !ch.is_ascii_punctuation())
            .collect::<Vec<_>>();
        if chars.is_empty() {
            return None;
        }
        let mut scorer = Self {
            index: std::collections::HashMap::with_capacity(chars.len() * 2),
            is_bigram: Vec::with_capacity(chars.len() * 2),
            seen_in: Vec::new(),
            generation: 0,
        };
        let mut insert = |key: u64, bigram: bool| {
            let next = scorer.is_bigram.len();
            scorer.index.entry(key).or_insert_with(|| {
                scorer.is_bigram.push(bigram);
                next
            });
        };
        for &ch in &chars {
            insert(gram_key(ch, None), false);
        }
        for pair in chars.windows(2) {
            insert(gram_key(pair[0], Some(pair[1])), true);
        }
        scorer.seen_in = vec![0; scorer.is_bigram.len()];
        Some(scorer)
    }

    /// Returns (fraction of distinct query n-grams present in `candidate`,
    /// whether any query bigram occurs contiguously in `candidate`).
    fn score(&mut self, candidate: &str) -> (f64, bool) {
        self.generation = self.generation.wrapping_add(1);
        if self.generation == 0 {
            self.seen_in.fill(0);
            self.generation = 1;
        }
        let generation = self.generation;
        let mut hits = 0usize;
        let mut shares_bigram = false;
        let mut visit = |key: u64| {
            if let Some(&slot) = self.index.get(&key) {
                if self.seen_in[slot] != generation {
                    self.seen_in[slot] = generation;
                    hits += 1;
                }
                shares_bigram |= self.is_bigram[slot];
            }
        };
        let mut previous = None;
        for ch in candidate.chars() {
            visit(gram_key(ch, None));
            if let Some(prev) = previous {
                visit(gram_key(prev, Some(ch)));
            }
            previous = Some(ch);
        }
        (hits as f64 / self.is_bigram.len() as f64, shares_bigram)
    }
}

/// Reference implementation kept as the equivalence oracle for
/// [`FactQueryScorer`].
#[cfg(test)]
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

/// Reference implementation kept as the equivalence oracle for
/// [`FactQueryScorer`].
#[cfg(test)]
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

#[cfg(test)]
pub(super) fn is_lore_triggered(entry: &LoreEntry, text: &str) -> bool {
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

#[cfg(test)]
pub(super) fn is_lore_triggered_by_keywords(entry: &LoreEntry, keywords: &[String]) -> bool {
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
        let entry_chars = entry.value.chars().count() + entry.key.chars().count() + 20;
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
    #[cfg(feature = "postgres")]
    use crate::infra::database::postgres::PgExecutor;
    #[cfg(feature = "postgres")]
    use crate::infra::database::postgres_memory::PostgresMemoryRepository;
    #[cfg(feature = "postgres")]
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
    fn test_word_boundary_match() {
        let entry = make_entry("cat", "word", false);
        assert!(is_lore_triggered(&entry, "I have a cat"));
        assert!(!is_lore_triggered(&entry, "category"));
    }

    #[test]
    fn test_scope_skin_fallback() {
        let mut entry = make_entry("test", "substring", false);
        entry.scope = "default".to_string();
        assert!(is_scope_active(&entry, &[], "clothing/default/default.psd"));
    }

    #[test]
    fn test_keyword_auto_activation_no_match() {
        let entry = make_entry("魔女", "substring", false);
        let keywords = vec!["学生".to_string(), "日常".to_string()];
        assert!(!is_lore_triggered_by_keywords(&entry, &keywords));
    }

    #[test]
    fn select_lore_within_budget_counts_unicode_chars_not_utf8_bytes() {
        let mut entry = make_entry("旅途记录", "substring", false);
        entry.value = "灰之魔女的旅途见闻".repeat(5); // 45 chars (135 UTF-8 bytes)
        // entry_chars = 45 + 4 + 20 = 69 chars, whereas byte length would be 135 + 12 + 20 = 167.
        let budget = LoreBudget {
            max_chars: 80,
            max_entries: 5,
        };
        let selected = select_lore_within_budget(&[entry], &budget);
        assert_eq!(selected.len(), 1);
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
    fn prepared_fact_scorer_matches_reference_ngram_overlap() {
        // Deterministic pseudo-random strings over CJK, ASCII, digits,
        // whitespace and punctuation, including repeated grams.
        const ALPHABET: &[char] = &[
            '我', '喜', '欢', '红', '茶', '喝', '什', '么', '住', '在', '杭', '州', 'a', 'b', 'c',
            'd', '1', '2', ' ', '\t', '？', '?', '!', ',', '_', '。', 'é', 'ß',
        ];
        let mut state = 0x9E37_79B9_7F4A_7C15u64;
        let mut next = |len: usize| {
            (0..len)
                .map(|_| {
                    state ^= state << 13;
                    state ^= state >> 7;
                    state ^= state << 17;
                    ALPHABET[(state % ALPHABET.len() as u64) as usize]
                })
                .collect::<String>()
        };
        let mut compared = 0;
        for round in 0..400 {
            let query = next(1 + round % 12).trim().to_lowercase();
            let Some(mut scorer) = FactQueryScorer::new(&query) else {
                assert_eq!(character_ngram_overlap(&query, "任何"), 0.0);
                continue;
            };
            for len in [0usize, 1, 2, 5, 17, 40] {
                let candidate = next(len).to_lowercase();
                let (score, shares_bigram) = scorer.score(&candidate);
                assert_eq!(
                    score,
                    character_ngram_overlap(&query, &candidate),
                    "overlap {query:?} / {candidate:?}"
                );
                assert_eq!(
                    shares_bigram,
                    meaningful_fact_overlap(&query, &candidate),
                    "bigram {query:?} / {candidate:?}"
                );
                compared += 1;
            }
        }
        assert!(compared > 1000);
    }

    #[test]
    fn prepared_fact_ranking_matches_reference_ranking() {
        fn reference(
            mut facts: Vec<crate::interface::UserFact>,
            user_query: &str,
        ) -> Vec<crate::interface::UserFact> {
            let query = user_query.trim().to_lowercase();
            if query.is_empty() || is_general_memory_query(&query) {
                return facts;
            }
            let text = |f: &crate::interface::UserFact| {
                format!("{} {}", f.key.replace('_', " "), f.value).to_lowercase()
            };
            let mut scored = facts
                .drain(..)
                .map(|f| {
                    let score = character_ngram_overlap(&query, &text(&f));
                    (f, score)
                })
                .collect::<Vec<_>>();
            scored.sort_by(|(a, x), (b, y)| {
                y.partial_cmp(x)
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
                .filter(|(f, s)| *s >= 0.10 && meaningful_fact_overlap(&query, &text(f)))
                .take(12)
                .map(|(f, _)| f)
                .collect()
        }

        let values = [
            "喜欢红茶",
            "喜欢绿茶和红茶",
            "正在制作桌宠",
            "住在杭州",
            "喜欢喝咖啡",
            "平时喝水",
            "什么都喜欢",
            "Likes black tea",
            "red tea lover",
            "茶",
        ];
        let facts = (0..40)
            .map(|i| {
                fact(
                    &format!("user_fact_{i}"),
                    values[i % values.len()],
                    0.5 + (i % 5) as f64 / 10.0,
                )
            })
            .collect::<Vec<_>>();
        for query in [
            "我平时喜欢喝什么？",
            "红茶",
            "tea?",
            "  ",
            "？！",
            "关于我",
            "杭州的天气",
            "Do I like TEA",
        ] {
            let expected = reference(facts.clone(), query)
                .into_iter()
                .map(|f| f.key)
                .collect::<Vec<_>>();
            let actual = rank_user_facts_for_query(facts.clone(), query)
                .into_iter()
                .map(|f| f.key)
                .collect::<Vec<_>>();
            assert_eq!(actual, expected, "query {query:?}");
        }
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

    #[cfg(feature = "postgres")]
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
                Some(Arc::new(LoreSnapshot::new(Vec::new()))),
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
}
