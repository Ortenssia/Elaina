//! Hybrid keyword + local E5 semantic Lorebook retriever for RP Theater cards.
//!
//! Falls back cleanly to pure keyword matching when the local E5 worker is cold
//! or unavailable, so RP turns never stall waiting on embeddings.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use crate::domain::memory::semantic::cosine_similarity;
use crate::domain::stage::{
    match_lorebook_entries_with_options, LorebookBudget, LorebookEntry, LorebookMatch,
    LorebookMatchOptions, LorebookTemporalState,
};
use crate::infra::embedding::local_e5::LocalE5Embedder;

const MAX_CACHED_LORE_EMBEDDINGS: usize = 2_048;

/// Shared bounded in-memory cache of Lorebook passage embeddings keyed by `(entry_id, content_hash)`
/// so steady-state turns embed only the turn query instead of re-embedding every worldbook entry.
#[derive(Clone, Default)]
pub struct LorebookEmbeddingCache {
    inner: Arc<Mutex<HashMap<(String, u64), Vec<f32>>>>,
}

impl LorebookEmbeddingCache {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get(&self, entry_id: &str, content_hash: u64) -> Option<Vec<f32>> {
        let guard = self.inner.lock().ok()?;
        guard.get(&(entry_id.to_string(), content_hash)).cloned()
    }

    pub fn insert(&self, entry_id: String, content_hash: u64, vec: Vec<f32>) {
        let Ok(mut guard) = self.inner.lock() else {
            return;
        };
        if guard.len() >= MAX_CACHED_LORE_EMBEDDINGS {
            // Evict roughly half when ceiling is hit to keep memory bounded without thrashing.
            let remove_keys: Vec<(String, u64)> = guard
                .keys()
                .take(MAX_CACHED_LORE_EMBEDDINGS / 2)
                .cloned()
                .collect();
            for key in remove_keys {
                guard.remove(&key);
            }
        }
        guard.insert((entry_id, content_hash), vec);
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

fn lore_content_hash(content: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in content.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

pub struct HybridLorebookRetriever {
    local_e5: Option<LocalE5Embedder>,
    cache: Option<LorebookEmbeddingCache>,
}

impl HybridLorebookRetriever {
    pub fn keyword_only() -> Self {
        Self {
            local_e5: None,
            cache: None,
        }
    }

    pub fn with_local_e5(local_e5: LocalE5Embedder) -> Self {
        Self {
            local_e5: Some(local_e5),
            cache: None,
        }
    }

    pub fn with_local_e5_cached(local_e5: LocalE5Embedder, cache: LorebookEmbeddingCache) -> Self {
        Self {
            local_e5: Some(local_e5),
            cache: Some(cache),
        }
    }

    pub async fn retrieve(
        &self,
        entries: &[LorebookEntry],
        context_text: &str,
        budget: LorebookBudget,
    ) -> Vec<LorebookMatch> {
        self.retrieve_with_turns(entries, &[], context_text, budget)
            .await
    }

    pub async fn retrieve_with_turns(
        &self,
        entries: &[LorebookEntry],
        turn_texts: &[String],
        current_user_text: &str,
        budget: LorebookBudget,
    ) -> Vec<LorebookMatch> {
        self.retrieve_with_options(
            entries,
            turn_texts,
            current_user_text,
            budget,
            LorebookMatchOptions::default(),
            None,
        )
        .await
    }

    /// Compute E5 cosine similarity scores for non-constant enabled entries in `entries`
    /// without running the matcher yet, enabling unified cross-book matching in a single pass.
    pub async fn compute_semantic_scores(
        &self,
        entries: &[LorebookEntry],
        turn_texts: &[String],
        current_user_text: &str,
        default_scan_depth: Option<usize>,
    ) -> HashMap<String, f32> {
        let mut semantic_scores = HashMap::new();
        let Some(embedder) = &self.local_e5 else {
            return semantic_scores;
        };
        let query_slice = match default_scan_depth.filter(|&d| d > 0) {
            Some(depth) if depth < turn_texts.len() => &turn_texts[turn_texts.len() - depth..],
            _ => turn_texts,
        };
        let mut query_parts = Vec::with_capacity(query_slice.len() + 1);
        for part in query_slice {
            let trimmed = part.trim();
            if !trimmed.is_empty() {
                query_parts.push(trimmed);
            }
        }
        let user_trimmed = current_user_text.trim();
        if !user_trimmed.is_empty() {
            query_parts.push(user_trimmed);
        }
        let combined_query = query_parts.join("\n");
        if embedder.is_ready() && !combined_query.is_empty() && !entries.is_empty() {
            let active: Vec<&LorebookEntry> = entries
                .iter()
                .filter(|e| e.enabled && !e.constant && !e.content.trim().is_empty())
                .collect();
            if !active.is_empty() {
                let mut cached_vecs: HashMap<&str, Vec<f32>> = HashMap::new();
                let mut missing: Vec<(&LorebookEntry, u64)> = Vec::new();
                for entry in &active {
                    let trimmed = entry.content.trim();
                    let hash = lore_content_hash(trimmed);
                    if let Some(vec) = self.cache.as_ref().and_then(|c| c.get(&entry.id, hash)) {
                        cached_vecs.insert(entry.id.as_str(), vec);
                    } else {
                        missing.push((entry, hash));
                    }
                }

                let mut texts = Vec::with_capacity(missing.len() + 1);
                texts.push(format!("query: {combined_query}"));
                for (entry, _) in &missing {
                    texts.push(format!("passage: {}", entry.content.trim()));
                }
                if let Ok(vectors) = embedder.embed_batch(&texts).await {
                    if vectors.len() == texts.len() {
                        let query_vec = &vectors[0];
                        for ((entry, hash), vec) in missing.iter().zip(vectors[1..].iter()) {
                            let score = cosine_similarity(query_vec, vec);
                            semantic_scores.insert(entry.id.clone(), score);
                            if let Some(cache) = &self.cache {
                                cache.insert(entry.id.clone(), *hash, vec.clone());
                            }
                        }
                        for (entry_id, vec) in &cached_vecs {
                            let score = cosine_similarity(query_vec, vec);
                            semantic_scores.insert((*entry_id).to_string(), score);
                        }
                    }
                }
            }
        }
        semantic_scores
    }

    pub async fn retrieve_with_options(
        &self,
        entries: &[LorebookEntry],
        turn_texts: &[String],
        current_user_text: &str,
        budget: LorebookBudget,
        options: LorebookMatchOptions,
        temporal_state: Option<&mut LorebookTemporalState>,
    ) -> Vec<LorebookMatch> {
        let semantic_scores = if options.use_semantic {
            self.compute_semantic_scores(
                entries,
                turn_texts,
                current_user_text,
                options.default_scan_depth,
            )
            .await
        } else {
            HashMap::new()
        };
        match_lorebook_entries_with_options(
            entries,
            turn_texts,
            current_user_text,
            &semantic_scores,
            budget,
            options,
            temporal_state,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn falls_back_to_keyword_matching_without_e5_worker() {
        use crate::domain::stage::{LorebookPosition, PromptRole};
        let retriever = HybridLorebookRetriever::keyword_only();
        let entries = vec![LorebookEntry {
            id: "brooch".into(),
            name: "星尘胸针".into(),
            keys: vec!["星尘胸针".into(), "brooch".into()],
            secondary_keys: Vec::new(),
            content: "魔女徽章象征正式魔女的身份。".into(),
            priority: 20,
            order: 100,
            position: LorebookPosition::AfterChar,
            depth: 4,
            role: PromptRole::System,
            enabled: true,
            constant: false,
            selective: false,
            use_regex: false,
            recursive: true,
            prevent_recursion: false,
            case_sensitive: false,
            match_whole_words: false,
            scan_depth: None,
            selective_logic: crate::domain::stage::LorebookSelectiveLogic::AndAny,
            exclude_recursion: false,
            sticky: None,
            cooldown: None,
            delay: None,
            use_probability: false,
            probability: 100,
            group: String::new(),
            group_weight: 100,
            outlet_name: None,
            delay_until_recursion: None,
            extensions: None,
        }];
        let matched = retriever
            .retrieve(&entries, "她低头整理了一下星尘胸针。", LorebookBudget::default())
            .await;
        assert_eq!(matched.len(), 1);
        assert_eq!(matched[0].id, "brooch");
        assert!(matched[0].matched_by_keyword);
    }

    #[test]
    fn embedding_cache_stores_and_invalidates_on_content_change() {
        let cache = LorebookEmbeddingCache::new();
        let h1 = lore_content_hash("v1 lore");
        let h2 = lore_content_hash("v2 lore");
        assert_ne!(h1, h2);
        cache.insert("e1".into(), h1, vec![0.5, 0.5]);
        assert_eq!(cache.get("e1", h1), Some(vec![0.5, 0.5]));
        assert_eq!(cache.get("e1", h2), None);
        assert_eq!(cache.len(), 1);
    }

    #[tokio::test]
    async fn default_options_use_strictly_deterministic_matching() {
        use crate::domain::stage::{LorebookPosition, PromptRole};
        let retriever = HybridLorebookRetriever::keyword_only();
        let entries = vec![LorebookEntry {
            id: "harbor".into(),
            name: "港湾".into(),
            keys: vec!["特定暗号".into()],
            secondary_keys: Vec::new(),
            content: "海雾在黄昏升起。".into(),
            priority: 20,
            order: 100,
            position: LorebookPosition::AfterChar,
            depth: 4,
            role: PromptRole::System,
            enabled: true,
            constant: false,
            selective: false,
            use_regex: false,
            recursive: true,
            prevent_recursion: false,
            case_sensitive: false,
            match_whole_words: false,
            scan_depth: None,
            selective_logic: crate::domain::stage::LorebookSelectiveLogic::AndAny,
            exclude_recursion: false,
            sticky: None,
            cooldown: None,
            delay: None,
            use_probability: false,
            probability: 100,
            group: String::new(),
            group_weight: 100,
            outlet_name: None,
            delay_until_recursion: None,
            extensions: None,
        }];
        let opts = LorebookMatchOptions::default();
        assert!(!opts.use_semantic);
        let missed = retriever
            .retrieve_with_options(
                &entries,
                &[],
                "海雾弥漫的傍晚港口",
                LorebookBudget::default(),
                opts,
                None,
            )
            .await;
        assert!(missed.is_empty());
    }
}
