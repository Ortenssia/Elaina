use std::collections::HashMap;
use std::sync::RwLock;

use crate::domain::memory::semantic::{cosine_similarity, stable_text_hash};
use crate::infra::database::MemoryRepo;
use crate::interface::LoreEntry;
use crate::service::providers::openai_compat_client::OpenAiCompatClient;
use crate::Result;

const DEFAULT_SEMANTIC_THRESHOLD: f32 = 0.70;

#[derive(Debug, Clone)]
pub struct ScoredLoreEntry {
    pub entry: LoreEntry,
    pub similarity: f32,
}

pub struct SemanticMemoryRetriever {
    embedding_cache: RwLock<HashMap<String, Vec<f32>>>,
}

impl SemanticMemoryRetriever {
    pub fn new() -> Self {
        Self {
            embedding_cache: RwLock::new(HashMap::new()),
        }
    }

    pub async fn get_embedding(
        &self,
        repo: &dyn MemoryRepo,
        client: &OpenAiCompatClient,
        model: &str,
        text: &str,
    ) -> Result<Vec<f32>> {
        let namespace = embedding_namespace(client, model);
        let text_hash = stable_text_hash(text);
        let cache_key = format!("{namespace}:{text_hash}");
        {
            let cache = self.embedding_cache.read().unwrap();
            if let Some(emb) = cache.get(&cache_key) {
                return Ok(emb.clone());
            }
        }

        if let Ok(Some(emb)) = repo.get_cached_embedding(&namespace, &text_hash) {
            let mut cache = self.embedding_cache.write().unwrap();
            cache.insert(cache_key, emb.clone());
            return Ok(emb);
        }

        let emb = client.embeddings(model, text).await?;
        let _ = repo.insert_cached_embedding(&namespace, &text_hash, text, &emb);

        let mut cache = self.embedding_cache.write().unwrap();
        cache.insert(cache_key, emb.clone());
        Ok(emb)
    }

    pub async fn rank_lore_entries(
        &self,
        repo: &dyn MemoryRepo,
        client: &OpenAiCompatClient,
        model: &str,
        query: &str,
        entries: &[LoreEntry],
        limit: usize,
    ) -> Result<Vec<ScoredLoreEntry>> {
        if entries.is_empty() || query.trim().is_empty() {
            return Ok(Vec::new());
        }

        let query_emb = self.get_embedding(repo, client, model, query).await?;

        let mut scored_entries = Vec::new();
        for entry in entries {
            let content = format!("{} {}", entry.key, entry.value);
            let entry_emb = match self.get_embedding(repo, client, model, &content).await {
                Ok(emb) => emb,
                Err(e) => {
                    tracing::error!("Failed to get embedding for entry content: {:?}", e);
                    continue;
                }
            };

            let similarity = cosine_similarity(&query_emb, &entry_emb);
            if similarity > DEFAULT_SEMANTIC_THRESHOLD {
                scored_entries.push((entry.clone(), similarity));
            }
        }

        scored_entries.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));

        let result: Vec<ScoredLoreEntry> = scored_entries
            .into_iter()
            .take(limit)
            .map(|(entry, similarity)| ScoredLoreEntry { entry, similarity })
            .collect();
        Ok(result)
    }
}

fn embedding_namespace(client: &OpenAiCompatClient, model: &str) -> String {
    format!("{}::{model}", client.base_url())
}
