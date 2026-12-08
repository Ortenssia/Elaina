//! Hybrid keyword + local E5 semantic Lorebook retriever for RP Theater cards.
//!
//! Falls back cleanly to pure keyword matching when the local E5 worker is cold
//! or unavailable, so RP turns never stall waiting on embeddings.

use std::collections::HashMap;

use crate::domain::memory::semantic::cosine_similarity;
use crate::domain::stage::{
    match_lorebook_entries_with_turns, LorebookBudget, LorebookEntry, LorebookMatch,
};
use crate::infra::embedding::local_e5::LocalE5Embedder;

pub struct HybridLorebookRetriever {
    local_e5: Option<LocalE5Embedder>,
}

impl HybridLorebookRetriever {
    pub fn keyword_only() -> Self {
        Self { local_e5: None }
    }

    pub fn with_local_e5(local_e5: LocalE5Embedder) -> Self {
        Self {
            local_e5: Some(local_e5),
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
        let mut query_parts = Vec::with_capacity(turn_texts.len() + 1);
        for part in turn_texts {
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

        let mut semantic_scores = HashMap::new();
        if let Some(embedder) = &self.local_e5 {
            if embedder.is_ready() && !combined_query.is_empty() && !entries.is_empty() {
                let active: Vec<&LorebookEntry> = entries
                    .iter()
                    .filter(|e| e.enabled && !e.content.trim().is_empty())
                    .collect();
                if !active.is_empty() {
                    let mut texts = Vec::with_capacity(active.len() + 1);
                    texts.push(format!("query: {combined_query}"));
                    for entry in &active {
                        texts.push(format!("passage: {}", entry.content.trim()));
                    }
                    if let Ok(vectors) = embedder.embed_batch(&texts).await {
                        if vectors.len() == texts.len() {
                            let query_vec = &vectors[0];
                            for (entry, vec) in active.iter().zip(vectors[1..].iter()) {
                                let score = cosine_similarity(query_vec, vec);
                                semantic_scores.insert(entry.id.clone(), score);
                            }
                        }
                    }
                }
            }
        }
        match_lorebook_entries_with_turns(
            entries,
            turn_texts,
            current_user_text,
            &semantic_scores,
            budget,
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
            extensions: None,
        }];
        let matched = retriever
            .retrieve(&entries, "她低头整理了一下星尘胸针。", LorebookBudget::default())
            .await;
        assert_eq!(matched.len(), 1);
        assert_eq!(matched[0].id, "brooch");
        assert!(matched[0].matched_by_keyword);
    }
}
