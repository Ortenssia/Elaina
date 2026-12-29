//! Branch-isolated historical chat RAG (`Archived / Out-of-Window Recall`) for RP Theater.
//!
//! Recalls up to Top-K relevant excerpts from earlier or archived chapters along the
//! **active story branch only** (structural zero cross-branch leakage), combining cached
//! local E5 semantic embeddings with a zero-dependency CJK + Latin lexical fallback when
//! the E5 worker is cold or unavailable.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use crate::domain::memory::semantic::cosine_similarity;
use crate::infra::embedding::local_e5::LocalE5Embedder;

const MAX_CACHED_HISTORY_EMBEDDINGS: usize = 4_096;
const MAX_EXCERPT_CHARS: usize = 780;

#[derive(Debug, Clone)]
pub struct HistoryRagCandidate {
    pub node_id: String,
    pub chapter_index: usize,
    pub time_label: Option<String>,
    pub user_text: String,
    pub assistant_text: String,
}

impl HistoryRagCandidate {
    pub fn combined_text(&self) -> String {
        let u = self.user_text.trim();
        let a = self.assistant_text.trim();
        match (u.is_empty(), a.is_empty()) {
            (true, true) => String::new(),
            (false, true) => format!("玩家：{u}"),
            (true, false) => a.to_string(),
            (false, false) => format!("玩家：{u}\n{a}"),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct RecalledHistoryExcerpt {
    pub node_id: String,
    pub chapter_index: usize,
    pub time_label: Option<String>,
    pub excerpt: String,
    pub score: f32,
    pub matched_by_semantic: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HistoryRagBudget {
    pub max_excerpts: usize,
    pub max_total_chars: usize,
    pub encode_max_chars: usize,
    pub semantic_threshold: f32,
    pub lexical_threshold: f32,
}

/// Alias matching Phase 5.2B planning terminology (`HistoryRagConfig::for_budget_tier`).
pub type HistoryRagConfig = HistoryRagBudget;

impl HistoryRagBudget {
    /// Tier-aware evicted-history RAG budget aligned with `TheaterBudgetTier`:
    /// - `Light`:    3 snippets / 1,800 chars / 1,200-char head+tail encode window
    /// - `Standard`: 5 snippets / 3,600 chars / 1,800-char head+tail encode window
    /// - `Deep`:     7 snippets / 5,400 chars / 2,400-char head+tail encode window
    pub fn for_budget_tier(tier: crate::domain::stage::TheaterBudgetTier) -> Self {
        match tier {
            crate::domain::stage::TheaterBudgetTier::Light => Self {
                max_excerpts: 3,
                max_total_chars: 1_800,
                encode_max_chars: 1_200,
                semantic_threshold: 0.45,
                lexical_threshold: 0.25,
            },
            crate::domain::stage::TheaterBudgetTier::Standard => Self {
                max_excerpts: 5,
                max_total_chars: 3_600,
                encode_max_chars: 1_800,
                semantic_threshold: 0.45,
                lexical_threshold: 0.25,
            },
            crate::domain::stage::TheaterBudgetTier::Deep => Self {
                max_excerpts: 7,
                max_total_chars: 5_400,
                encode_max_chars: 2_400,
                semantic_threshold: 0.45,
                lexical_threshold: 0.25,
            },
        }
    }

    /// Prepare a candidate passage for semantic encoding under this budget's `encode_max_chars`
    /// cap, preserving head (~45%) and tail (~55%) when truncation is required.
    pub fn encode_passage(&self, text: &str) -> String {
        truncate_head_tail_chars(text, self.encode_max_chars.max(256))
    }

    fn per_excerpt_max_chars(&self) -> usize {
        (self.max_total_chars / self.max_excerpts.max(1))
            .clamp(self.max_total_chars.min(240), MAX_EXCERPT_CHARS)
    }
}

impl Default for HistoryRagBudget {
    fn default() -> Self {
        Self::for_budget_tier(crate::domain::stage::TheaterBudgetTier::Standard)
    }
}

/// Shared bounded in-memory cache of archived story-node passage embeddings keyed by
/// `(node_id, content_hash)` so long RP turns embed only the query and newly archived nodes.
#[derive(Clone, Default)]
pub struct HistoryEmbeddingCache {
    inner: Arc<Mutex<HashMap<(String, u64), Vec<f32>>>>,
}

impl HistoryEmbeddingCache {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get(&self, node_id: &str, content_hash: u64) -> Option<Vec<f32>> {
        let guard = self.inner.lock().ok()?;
        guard.get(&(node_id.to_string(), content_hash)).cloned()
    }

    pub fn insert(&self, node_id: String, content_hash: u64, vec: Vec<f32>) {
        let Ok(mut guard) = self.inner.lock() else {
            return;
        };
        if guard.len() >= MAX_CACHED_HISTORY_EMBEDDINGS {
            let remove_keys: Vec<(String, u64)> = guard
                .keys()
                .take(MAX_CACHED_HISTORY_EMBEDDINGS / 2)
                .cloned()
                .collect();
            for key in remove_keys {
                guard.remove(&key);
            }
        }
        guard.insert((node_id, content_hash), vec);
    }

    pub fn len(&self) -> usize {
        self.inner.lock().map(|g| g.len()).unwrap_or(0)
    }

    pub fn clear(&self) {
        if let Ok(mut guard) = self.inner.lock() {
            guard.clear();
        }
    }
}

fn content_hash(text: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in text.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

pub struct HybridHistoryRetriever {
    local_e5: Option<LocalE5Embedder>,
    cache: Option<HistoryEmbeddingCache>,
}

impl HybridHistoryRetriever {
    pub fn lexical_only() -> Self {
        Self {
            local_e5: None,
            cache: None,
        }
    }

    pub fn with_local_e5_cached(local_e5: LocalE5Embedder, cache: HistoryEmbeddingCache) -> Self {
        Self {
            local_e5: Some(local_e5),
            cache: Some(cache),
        }
    }

    pub async fn recall(
        &self,
        candidates: &[HistoryRagCandidate],
        query_text: &str,
        budget: HistoryRagBudget,
    ) -> Vec<RecalledHistoryExcerpt> {
        let query_trimmed = query_text.trim();
        if budget.max_excerpts == 0
            || budget.max_total_chars == 0
            || candidates.is_empty()
            || query_trimmed.is_empty()
        {
            return Vec::new();
        }

        let docs: Vec<(&HistoryRagCandidate, String)> = candidates
            .iter()
            .filter_map(|c| {
                let text = c.combined_text();
                (!text.is_empty()).then_some((c, text))
            })
            .collect();
        if docs.is_empty() {
            return Vec::new();
        }

        let mut semantic_scores: HashMap<&str, f32> = HashMap::new();
        if let Some(embedder) = &self.local_e5 {
            if embedder.is_ready() {
                let mut cached_vecs: HashMap<&str, Vec<f32>> = HashMap::new();
                let mut missing: Vec<(&str, u64, String)> = Vec::new();
                for (cand, text) in &docs {
                    let encoded_passage = budget.encode_passage(text);
                    let hash = content_hash(&encoded_passage);
                    if let Some(vec) = self.cache.as_ref().and_then(|c| c.get(&cand.node_id, hash))
                    {
                        cached_vecs.insert(cand.node_id.as_str(), vec);
                    } else {
                        missing.push((cand.node_id.as_str(), hash, encoded_passage));
                    }
                }
                let mut texts = Vec::with_capacity(missing.len() + 1);
                texts.push(format!("query: {}", truncate_chars(query_trimmed, 512)));
                for (_, _, encoded_passage) in &missing {
                    texts.push(format!("passage: {encoded_passage}"));
                }
                if let Ok(vectors) = embedder.embed_batch(&texts).await {
                    if vectors.len() == texts.len() {
                        let query_vec = &vectors[0];
                        for ((node_id, hash, _), vec) in missing.iter().zip(vectors[1..].iter()) {
                            let score = cosine_similarity(query_vec, vec);
                            semantic_scores.insert(*node_id, score);
                            if let Some(cache) = &self.cache {
                                cache.insert((*node_id).to_string(), *hash, vec.clone());
                            }
                        }
                        for (node_id, vec) in &cached_vecs {
                            let score = cosine_similarity(query_vec, vec);
                            semantic_scores.insert(*node_id, score);
                        }
                    }
                }
            }
        }

        let query_terms = extract_distinctive_terms(query_trimmed);
        let mut doc_freq: HashMap<&str, usize> = HashMap::new();
        let doc_lowers: Vec<String> = docs.iter().map(|(_, t)| t.to_lowercase()).collect();
        for term in &query_terms {
            let count = doc_lowers
                .iter()
                .filter(|d| d.contains(term.as_str()))
                .count();
            if count > 0 {
                doc_freq.insert(term.as_str(), count);
            }
        }

        let per_excerpt_cap = budget.per_excerpt_max_chars();
        let mut scored: Vec<RecalledHistoryExcerpt> = Vec::new();
        let total_docs = docs.len() as f32;
        for ((cand, text), lower_doc) in docs.iter().zip(doc_lowers.iter()) {
            let sem = semantic_scores
                .get(cand.node_id.as_str())
                .copied()
                .unwrap_or(0.0);
            let sem_hit = sem >= budget.semantic_threshold;

            let (lex_score, matched_term) =
                compute_lexical_score(&query_terms, &doc_freq, total_docs, lower_doc);
            let lex_hit = lex_score >= budget.lexical_threshold;

            if !sem_hit && !lex_hit {
                continue;
            }
            let combined_score = if sem_hit {
                sem + (lex_score * 0.25)
            } else {
                lex_score
            };
            let excerpt = build_focused_excerpt(text, matched_term, per_excerpt_cap);
            scored.push(RecalledHistoryExcerpt {
                node_id: cand.node_id.clone(),
                chapter_index: cand.chapter_index,
                time_label: cand.time_label.clone(),
                excerpt,
                score: combined_score,
                matched_by_semantic: sem_hit,
            });
        }

        scored.sort_by(|a, b| {
            b.score
                .total_cmp(&a.score)
                .then_with(|| b.chapter_index.cmp(&a.chapter_index))
        });

        let mut selected = Vec::new();
        let mut used_chars = 0usize;
        for item in scored {
            if selected.len() >= budget.max_excerpts {
                break;
            }
            let len = item.excerpt.chars().count();
            if !selected.is_empty() && used_chars + len > budget.max_total_chars {
                continue;
            }
            used_chars += len;
            selected.push(item);
        }

        // Present recalled scenes in chronological order so narrative continuity reads naturally.
        selected.sort_by_key(|item| item.chapter_index);
        selected
    }
}

fn is_cjk(c: char) -> bool {
    matches!(
        c as u32,
        0x4E00..=0x9FFF | 0x3400..=0x4DBF | 0x3040..=0x30FF | 0xAC00..=0xD7AF
    )
}

fn is_stop_word_en(w: &str) -> bool {
    matches!(
        w,
        "this"
            | "that"
            | "with"
            | "from"
            | "have"
            | "what"
            | "when"
            | "where"
            | "your"
            | "they"
            | "them"
            | "then"
            | "just"
            | "into"
            | "about"
            | "there"
            | "their"
            | "would"
            | "could"
            | "should"
            | "been"
            | "were"
            | "will"
            | "very"
            | "some"
            | "more"
            | "here"
    )
}

fn is_stop_bigram_zh(g: &str) -> bool {
    matches!(
        g,
        "什么"
            | "怎么"
            | "可以"
            | "没有"
            | "不是"
            | "还是"
            | "但是"
            | "因为"
            | "所以"
            | "如果"
            | "已经"
            | "一个"
            | "这个"
            | "那个"
            | "我们"
            | "你们"
            | "他们"
            | "自己"
            | "现在"
            | "觉得"
            | "知道"
            | "时候"
            | "一下"
            | "起来"
            | "出来"
            | "这里"
            | "那里"
            | "刚才"
            | "之前"
            | "之后"
            | "记得"
            | "请问"
            | "然后"
    )
}

fn extract_distinctive_terms(query: &str) -> Vec<String> {
    let mut terms: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    // 1. ASCII / Latin tokens >= 4 chars
    let mut ascii_buf = String::new();
    for ch in query.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            ascii_buf.push(ch.to_ascii_lowercase());
        } else if !ascii_buf.is_empty() {
            if ascii_buf.len() >= 4 && !is_stop_word_en(&ascii_buf) && seen.insert(ascii_buf.clone())
            {
                terms.push(ascii_buf.clone());
            }
            ascii_buf.clear();
        }
    }
    if ascii_buf.len() >= 4 && !is_stop_word_en(&ascii_buf) && seen.insert(ascii_buf.clone()) {
        terms.push(ascii_buf);
    }

    // 2. Contiguous CJK runs -> 2-char & 3-char grams
    let mut cjk_run: Vec<char> = Vec::new();
    let flush_cjk = |run: &mut Vec<char>, terms: &mut Vec<String>, seen: &mut HashSet<String>| {
        if run.len() >= 2 {
            for win in run.windows(3) {
                let s: String = win.iter().collect();
                if seen.insert(s.clone()) {
                    terms.push(s);
                }
            }
            for win in run.windows(2) {
                let s: String = win.iter().collect();
                if !is_stop_bigram_zh(&s) && seen.insert(s.clone()) {
                    terms.push(s);
                }
            }
        }
        run.clear();
    };
    for ch in query.chars() {
        if is_cjk(ch) {
            cjk_run.push(ch);
        } else if !cjk_run.is_empty() {
            flush_cjk(&mut cjk_run, &mut terms, &mut seen);
        }
    }
    if !cjk_run.is_empty() {
        flush_cjk(&mut cjk_run, &mut terms, &mut seen);
    }

    terms.truncate(48);
    terms
}

fn compute_lexical_score<'a>(
    query_terms: &'a [String],
    doc_freq: &HashMap<&str, usize>,
    total_docs: f32,
    lower_doc: &str,
) -> (f32, Option<&'a str>) {
    if query_terms.is_empty() {
        return (0.0, None);
    }
    let mut matched_weight = 0.0f32;
    let mut matched_count = 0usize;
    let mut has_strong_match = false;
    let mut best_term: Option<(&'a str, f32)> = None;

    for term in query_terms {
        if !lower_doc.contains(term.as_str()) {
            continue;
        }
        let df = doc_freq.get(term.as_str()).copied().unwrap_or(1) as f32;
        let idf = ((total_docs + 1.0) / (df + 0.5)).ln().max(0.4);
        let char_len = term.chars().count();
        let len_boost = if char_len >= 3 { 1.4 } else { 1.0 };
        let w = idf * len_boost;
        matched_weight += w;
        matched_count += 1;
        if char_len >= 3 || term.is_ascii() {
            has_strong_match = true;
        }
        if best_term.map_or(true, |(_, bw)| w > bw) {
            best_term = Some((term.as_str(), w));
        }
    }

    if matched_count == 0 || (!has_strong_match && matched_count < 2) {
        return (0.0, None);
    }
    // Normalize into ~0..1 range so a focused 1-2 distinctive-phrase hit reliably clears 0.25.
    let denom = (query_terms.len().min(8) as f32) * 0.9;
    let score = (matched_weight / denom.max(1.0)).clamp(0.0, 0.95);
    (score, best_term.map(|(t, _)| t))
}

fn build_focused_excerpt(text: &str, matched_term: Option<&str>, max_chars: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= max_chars {
        return text.to_string();
    }
    if max_chars <= 2 {
        return truncate_head_tail_chars(text, max_chars);
    }
    if let Some(term) = matched_term {
        let lower_text = text.to_lowercase();
        if let Some(byte_idx) = lower_text.find(term) {
            let match_char_idx = lower_text[..byte_idx]
                .chars()
                .count()
                .min(chars.len().saturating_sub(1));
            let inner_budget = max_chars.saturating_sub(2).max(1);
            let half = inner_budget / 2;
            let start = match_char_idx.saturating_sub(half);
            let end = (start + inner_budget).min(chars.len());
            let adjusted_start = end.saturating_sub(inner_budget);
            let mut out = String::new();
            if adjusted_start > 0 {
                out.push('…');
            }
            out.extend(&chars[adjusted_start..end]);
            if end < chars.len() {
                out.push('…');
            }
            return out;
        }
    }
    truncate_head_tail_chars(text, max_chars)
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    let mut out = String::new();
    for (idx, ch) in text.chars().enumerate() {
        if idx >= max_chars {
            out.push('…');
            break;
        }
        out.push(ch);
    }
    out
}

/// Preserve both opening setup (~45%) and ending cliffhanger/dialogue (~55%) when a passage
/// exceeds `max_chars` during semantic encoding or fallback excerption.
pub fn truncate_head_tail_chars(text: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= max_chars {
        return text.to_string();
    }
    if max_chars <= 8 {
        let mut out: String = chars.iter().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        return out;
    }
    let sep = "\n…\n";
    let usable = max_chars.saturating_sub(sep.chars().count());
    let head_len = (usable * 45) / 100;
    let tail_len = usable.saturating_sub(head_len);
    let mut out = String::with_capacity(max_chars + 4);
    out.extend(&chars[..head_len]);
    out.push_str(sep);
    out.extend(&chars[chars.len().saturating_sub(tail_len)..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn lexical_fallback_recalls_specific_past_clue_in_chronological_order() {
        let retriever = HybridHistoryRetriever::lexical_only();
        let candidates = vec![
            HistoryRagCandidate {
                node_id: "n2".into(),
                chapter_index: 2,
                time_label: Some("第1天 深夜".into()),
                user_text: "老船长给我们的暗语是什么？".into(),
                assistant_text: "老船长压低声音说：「午夜钟响三声时，去红杉码头对出暗号『白鸥归巢』。」".into(),
            },
            HistoryRagCandidate {
                node_id: "n5".into(),
                chapter_index: 5,
                time_label: Some("第2天 上午".into()),
                user_text: "我们在酒馆点了热汤。".into(),
                assistant_text: "壁炉燃烧得很旺，窗外飘着细雪。".into(),
            },
            HistoryRagCandidate {
                node_id: "n9".into(),
                chapter_index: 9,
                time_label: Some("第2天 傍晚".into()),
                user_text: "走之前再确认一下红杉码头的接头人。".into(),
                assistant_text: "接头人戴着青铜怀表，只在红杉码头南侧栈桥等候。".into(),
            },
        ];

        let hits = retriever
            .recall(
                &candidates,
                "我们到红杉码头了，快对一下老船长说的白鸥归巢暗号！",
                HistoryRagBudget::default(),
            )
            .await;

        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].node_id, "n2");
        assert_eq!(hits[0].time_label.as_deref(), Some("第1天 深夜"));
        assert_eq!(hits[1].node_id, "n9");
        assert_eq!(hits[1].time_label.as_deref(), Some("第2天 傍晚"));
        assert!(hits[0].excerpt.contains("白鸥归巢"));
        assert!(hits[1].excerpt.contains("青铜怀表"));
    }

    #[test]
    fn history_embedding_cache_stores_and_invalidates_on_content_change() {
        let cache = HistoryEmbeddingCache::new();
        let h1 = content_hash("old chapter text");
        let h2 = content_hash("edited chapter text");
        assert_ne!(h1, h2);
        cache.insert("node_1".into(), h1, vec![0.1, 0.9]);
        assert_eq!(cache.get("node_1", h1), Some(vec![0.1, 0.9]));
        assert_eq!(cache.get("node_1", h2), None);
        assert_eq!(cache.len(), 1);
    }

    #[test]
    fn tier_rag_budgets_scale_and_head_tail_preserves_opening_and_cliffhanger() {
        use crate::domain::stage::TheaterBudgetTier;

        let light = HistoryRagConfig::for_budget_tier(TheaterBudgetTier::Light);
        let std = HistoryRagConfig::for_budget_tier(TheaterBudgetTier::Standard);
        let deep = HistoryRagConfig::for_budget_tier(TheaterBudgetTier::Deep);

        assert_eq!(
            (light.max_excerpts, light.max_total_chars, light.encode_max_chars),
            (3, 1_800, 1_200)
        );
        assert_eq!(
            (std.max_excerpts, std.max_total_chars, std.encode_max_chars),
            (5, 3_600, 1_800)
        );
        assert_eq!(
            (deep.max_excerpts, deep.max_total_chars, deep.encode_max_chars),
            (7, 5_400, 2_400)
        );
        assert_eq!(HistoryRagBudget::default(), std);

        let long_turn = format!(
            "开篇约定：林晚把铜钥匙交给沈舟。{}尾声悬念：窗外传来急促马蹄声，密信失窃！",
            "日常细节描写。".repeat(400)
        );
        assert!(long_turn.chars().count() > 2_500);

        let encoded = std.encode_passage(&long_turn);
        assert!(encoded.chars().count() <= 1_800);
        assert!(encoded.contains("\n…\n"));
        assert!(encoded.contains("开篇约定：林晚把铜钥匙交给沈舟"));
        assert!(encoded.contains("尾声悬念：窗外传来急促马蹄声，密信失窃！"));

        // Tail slice (~55%) should be larger than head slice (~45%) to favor ending dialogue/cliffhangers.
        let (head, tail) = encoded
            .split_once("\n…\n")
            .expect("head/tail separator must be present");
        assert!(tail.chars().count() > head.chars().count());

        // Short text passes through untouched.
        let short_turn = "短对话无需截断。";
        assert_eq!(truncate_head_tail_chars(short_turn, 1_800), short_turn);
    }

    #[test]
    fn build_focused_excerpt_preserves_head_tail_without_lexical_anchor_and_respects_cap() {
        let long_turn = format!(
            "开篇场景：雨夜钟楼下两人立下盟约。{}尾声转折：钟楼暗门开启，藏着银色徽章！",
            "长段环境铺垫与人物内心独白。".repeat(220)
        );
        assert!(long_turn.chars().count() > 2_500);

        // Semantic-only recall (matched_term = None) preserves head + tail instead of head-only truncation.
        let semantic_excerpt = build_focused_excerpt(&long_turn, None, 720);
        assert!(semantic_excerpt.chars().count() <= 720);
        assert!(semantic_excerpt.contains("\n…\n"));
        assert!(semantic_excerpt.contains("开篇场景：雨夜钟楼下两人立下盟约"));
        assert!(semantic_excerpt.contains("尾声转折：钟楼暗门开启，藏着银色徽章！"));

        // Lexical match at the tail centers around the ending clue while strictly honoring max_chars.
        let lexical_excerpt = build_focused_excerpt(&long_turn, Some("银色徽章"), 720);
        assert!(lexical_excerpt.chars().count() <= 720);
        assert!(lexical_excerpt.contains("银色徽章"));
    }

    #[tokio::test]
    async fn recall_scales_excerpts_and_preserves_ending_clues_across_budget_tiers() {
        use crate::domain::stage::TheaterBudgetTier;

        let retriever = HybridHistoryRetriever::lexical_only();
        let filler = "港口雾气沉沉，海浪拍打着石阶与灯塔底座。".repeat(130); // > 2,600 chars
        let candidates: Vec<HistoryRagCandidate> = (1..=8)
            .map(|idx| HistoryRagCandidate {
                node_id: format!("n{idx}"),
                chapter_index: idx,
                time_label: Some(format!("第{idx}幕")),
                user_text: format!("开篇询问第{idx}号港口档案。"),
                assistant_text: format!(
                    "开篇铺垫第{idx}幕。{filler}尾声线索：琥珀灯塔密室第{idx}把密钥埋在礁石下！"
                ),
            })
            .collect();

        for cand in &candidates {
            assert!(cand.combined_text().chars().count() > 2_500);
        }

        let query = "请回忆琥珀灯塔密室的密钥埋在哪里？";

        let light_hits = retriever
            .recall(
                &candidates,
                query,
                HistoryRagConfig::for_budget_tier(TheaterBudgetTier::Light),
            )
            .await;
        let std_hits = retriever
            .recall(
                &candidates,
                query,
                HistoryRagConfig::for_budget_tier(TheaterBudgetTier::Standard),
            )
            .await;
        let deep_hits = retriever
            .recall(
                &candidates,
                query,
                HistoryRagConfig::for_budget_tier(TheaterBudgetTier::Deep),
            )
            .await;

        assert_eq!(light_hits.len(), 3);
        assert_eq!(std_hits.len(), 5);
        assert_eq!(deep_hits.len(), 7);

        let total_chars = |hits: &[RecalledHistoryExcerpt]| -> usize {
            hits.iter().map(|h| h.excerpt.chars().count()).sum()
        };
        assert!(total_chars(&light_hits) <= 1_800);
        assert!(total_chars(&std_hits) <= 3_600);
        assert!(total_chars(&deep_hits) <= 5_400);

        for hit in light_hits.iter().chain(std_hits.iter()).chain(deep_hits.iter()) {
            assert!(
                hit.excerpt.contains("琥珀灯塔密室"),
                "ending clue must survive recall on >2,500-char turn: {}",
                hit.excerpt
            );
        }
    }
}
