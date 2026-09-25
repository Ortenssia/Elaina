use std::collections::{HashMap, VecDeque};
use std::sync::RwLock;

use crate::domain::memory::semantic::{cosine_similarity, stable_text_hash};
use crate::infra::database::MemoryRepo;
use crate::infra::providers::openai_compat_client::OpenAiCompatClient;
use crate::interface::LoreEntry;
use crate::service::memory::local_e5::LocalE5Embedder;
use crate::Result;

const DEFAULT_SEMANTIC_THRESHOLD: f32 = 0.70;
// E5 scores have a high baseline even for unrelated multilingual text.
const LOCAL_E5_THRESHOLD: f32 = 0.83;
const LOCAL_E5_BEST_MARGIN: f32 = 0.04;
/// Upper bound on distinct embeddings kept in the process-memory cache. The
/// durable per-text embedding cache in the database remains the source of
/// truth; this only avoids repeated DB/network lookups within a session.
const EMBEDDING_CACHE_CAP: usize = 4096;

#[derive(Debug, Clone)]
pub struct ScoredLoreEntry {
    pub entry: LoreEntry,
    pub similarity: f32,
}

/// A capacity-bounded embedding cache with FIFO eviction, so long-running
/// sessions cannot grow process memory without limit.
struct BoundedEmbeddingCache {
    map: HashMap<String, Vec<f32>>,
    order: VecDeque<String>,
    cap: usize,
}

impl BoundedEmbeddingCache {
    fn new(cap: usize) -> Self {
        Self {
            map: HashMap::new(),
            order: VecDeque::new(),
            cap: cap.max(1),
        }
    }

    fn get(&self, key: &str) -> Option<Vec<f32>> {
        self.map.get(key).cloned()
    }

    fn insert(&mut self, key: String, value: Vec<f32>) {
        if self.map.insert(key.clone(), value).is_some() {
            return; // already present; value refreshed, order unchanged
        }
        self.order.push_back(key);
        while self.map.len() > self.cap {
            match self.order.pop_front() {
                Some(evicted) => {
                    self.map.remove(&evicted);
                }
                None => break,
            }
        }
    }

    fn release(&mut self) -> usize {
        let released = self.map.len();
        self.map = HashMap::new();
        self.order = VecDeque::new();
        released
    }
}

pub struct SemanticMemoryRetriever {
    embedding_cache: RwLock<BoundedEmbeddingCache>,
}

impl SemanticMemoryRetriever {
    pub fn new() -> Self {
        Self {
            embedding_cache: RwLock::new(BoundedEmbeddingCache::new(EMBEDDING_CACHE_CAP)),
        }
    }

    /// Read from the in-memory cache, scoping the read guard to this call so it
    /// can never overlap a later write acquisition on the same lock.
    fn cache_get(&self, key: &str) -> Option<Vec<f32>> {
        self.embedding_cache.read().unwrap().get(key)
    }

    /// Insert into the in-memory cache, scoping the write guard to this call.
    fn cache_put(&self, key: String, value: Vec<f32>) {
        self.embedding_cache.write().unwrap().insert(key, value);
    }

    /// Discard embeddings that can be reconstructed from the durable database
    /// cache or provider. This never removes stored memory or lore records.
    pub fn release_embedding_cache(&self) -> usize {
        self.embedding_cache
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .release()
    }

    /// Resolve a single embedding (in-memory cache → DB cache → network).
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
        if let Some(emb) = self.cache_get(&cache_key) {
            return Ok(emb);
        }
        if let Ok(Some(emb)) = repo.get_cached_embedding(&namespace, &text_hash) {
            self.cache_put(cache_key, emb.clone());
            return Ok(emb);
        }
        let emb = client.embeddings(model, text).await?;
        let _ = repo.insert_cached_embedding(&namespace, &text_hash, text, &emb);
        self.cache_put(cache_key, emb.clone());
        Ok(emb)
    }

    fn cached_embeddings(
        &self,
        repo: &dyn MemoryRepo,
        namespace: &str,
        texts: &[String],
        dimensions: Option<usize>,
    ) -> Vec<Option<Vec<f32>>> {
        let started = std::time::Instant::now();
        let valid = |embedding: &Vec<f32>| {
            !embedding.is_empty() && dimensions.map_or(true, |dim| embedding.len() == dim)
        };
        let mut resolved = vec![None; texts.len()];
        let mut pending = Vec::new();
        for (index, text) in texts.iter().enumerate() {
            let hash = stable_text_hash(text);
            if let Some(embedding) = self.cache_get(&format!("{namespace}:{hash}")).filter(valid) {
                resolved[index] = Some(embedding);
            } else {
                pending.push((index, hash));
            }
        }
        let hashes: Vec<String> = pending
            .iter()
            .map(|(_, hash)| hash.clone())
            .collect::<std::collections::HashSet<_>>()
            .into_iter()
            .collect();
        let stored = repo
            .get_cached_embeddings(namespace, &hashes)
            .unwrap_or_default();
        let mut database_hits = 0;
        for (index, hash) in &pending {
            if let Some(embedding) = stored.get(hash).filter(|embedding| valid(embedding)) {
                self.cache_put(format!("{namespace}:{hash}"), embedding.clone());
                resolved[*index] = Some(embedding.clone());
                database_hits += 1;
            }
        }
        tracing::debug!(
            inputs = texts.len(),
            memory_hits = texts.len() - pending.len(),
            database_hits,
            database_batches = hashes.len().div_ceil(256),
            elapsed_ms = started.elapsed().as_millis(),
            "Embedding cache lookup"
        );
        resolved
    }

    /// Resolve embeddings for many texts, aligned with the input order. Cached
    /// hits (in-memory or DB) are served without a network call; all remaining
    /// misses are fetched in ONE batch request instead of serially.
    async fn resolve_embeddings(
        &self,
        repo: &dyn MemoryRepo,
        client: &OpenAiCompatClient,
        model: &str,
        namespace: &str,
        texts: &[String],
    ) -> Result<Vec<Vec<f32>>> {
        let mut resolved = self.cached_embeddings(repo, namespace, texts, None);
        let missing: Vec<usize> = resolved
            .iter()
            .enumerate()
            .filter_map(|(index, value)| value.is_none().then_some(index))
            .collect();

        if !missing.is_empty() {
            let missing_texts: Vec<&str> = missing.iter().map(|&i| texts[i].as_str()).collect();
            let fetched = client.embeddings_batch(model, &missing_texts).await?;
            if fetched.len() != missing.len() {
                return Err(crate::AppError::Api(format!(
                    "Batch embeddings result count mismatch: expected {}, got {}",
                    missing.len(),
                    fetched.len()
                )));
            }
            for (&index, emb) in missing.iter().zip(fetched) {
                let text_hash = stable_text_hash(&texts[index]);
                let cache_key = format!("{namespace}:{text_hash}");
                let _ = repo.insert_cached_embedding(namespace, &text_hash, &texts[index], &emb);
                self.cache_put(cache_key, emb.clone());
                resolved[index] = Some(emb);
            }
        }

        resolved
            .into_iter()
            .enumerate()
            .map(|(index, value)| {
                value.ok_or_else(|| {
                    crate::AppError::Api(format!(
                        "Embedding resolution left input index {index} unresolved"
                    ))
                })
            })
            .collect()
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

        let namespace = embedding_namespace(client, model);

        // Index 0 is the query; the rest are entry contents, in entry order.
        let mut texts: Vec<String> = Vec::with_capacity(entries.len() + 1);
        texts.push(query.to_string());
        for entry in entries {
            texts.push(format!("{} {}", entry.key, entry.value));
        }

        let embeddings = self
            .resolve_embeddings(repo, client, model, &namespace, &texts)
            .await?;
        Ok(score_lore_embeddings(
            entries,
            &embeddings,
            limit,
            DEFAULT_SEMANTIC_THRESHOLD,
            None,
        ))
    }

    pub async fn rank_lore_entries_local(
        &self,
        repo: &dyn MemoryRepo,
        local: &LocalE5Embedder,
        model: &str,
        query: &str,
        entries: &[LoreEntry],
        limit: usize,
    ) -> Result<Vec<ScoredLoreEntry>> {
        if entries.is_empty() || query.trim().is_empty() {
            return Ok(Vec::new());
        }
        let namespace = local_e5_namespace(model);
        let texts = local_e5_input_texts(query, entries);
        let mut resolved = self.cached_embeddings(repo, &namespace, &texts, Some(384));
        let missing: Vec<usize> = resolved
            .iter()
            .enumerate()
            .filter_map(|(index, value)| value.is_none().then_some(index))
            .collect();
        if !missing.is_empty() {
            let missing_texts: Vec<String> =
                missing.iter().map(|&index| texts[index].clone()).collect();
            let fetched = local.embed_batch(&missing_texts).await?;
            if fetched.len() != missing.len() {
                return Err(crate::AppError::Api(
                    "Local E5 embedding count mismatch".into(),
                ));
            }
            for (&index, embedding) in missing.iter().zip(fetched) {
                let hash = stable_text_hash(&texts[index]);
                let key = format!("{namespace}:{hash}");
                let _ = repo.insert_cached_embedding(&namespace, &hash, &texts[index], &embedding);
                self.cache_put(key, embedding.clone());
                resolved[index] = Some(embedding);
            }
        }
        let embeddings = resolved
            .into_iter()
            .map(|embedding| {
                embedding
                    .ok_or_else(|| crate::AppError::Api("Local E5 embedding unresolved".into()))
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(score_lore_embeddings(
            entries,
            &embeddings,
            limit,
            LOCAL_E5_THRESHOLD,
            Some(LOCAL_E5_BEST_MARGIN),
        ))
    }
}

fn score_lore_embeddings(
    entries: &[LoreEntry],
    embeddings: &[Vec<f32>],
    limit: usize,
    threshold: f32,
    best_margin: Option<f32>,
) -> Vec<ScoredLoreEntry> {
    let query_emb = &embeddings[0];

    let mut scored_entries: Vec<(LoreEntry, f32)> = Vec::new();
    for (offset, entry) in entries.iter().enumerate() {
        let entry_emb = &embeddings[offset + 1];
        if entry_emb.is_empty() {
            continue;
        }
        let similarity = cosine_similarity(query_emb, entry_emb);
        if similarity > threshold {
            scored_entries.push((entry.clone(), similarity));
        }
    }

    if let Some(margin) = best_margin {
        if let Some(best) = scored_entries
            .iter()
            .map(|(_, similarity)| *similarity)
            .reduce(f32::max)
        {
            scored_entries.retain(|(_, similarity)| *similarity >= best - margin);
        }
    }

    scored_entries.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));

    scored_entries
        .into_iter()
        .take(limit)
        .map(|(entry, similarity)| ScoredLoreEntry { entry, similarity })
        .collect()
}

fn embedding_namespace(client: &OpenAiCompatClient, model: &str) -> String {
    if client.api_type() == crate::infra::loader::config::ProviderApiType::OpenaiChat {
        format!("{}::{model}", client.base_url())
    } else {
        format!(
            "{}::{}::{model}",
            client.api_type().as_str(),
            client.base_url()
        )
    }
}

fn local_e5_namespace(model: &str) -> String {
    format!("local-e5::{model}::prefix-v1")
}

fn local_e5_input_texts(query: &str, entries: &[LoreEntry]) -> Vec<String> {
    let mut texts = Vec::with_capacity(entries.len() + 1);
    texts.push(format!("query: {}", query.trim()));
    for entry in entries {
        texts.push(format!("passage: {} {}", entry.key, entry.value));
    }
    texts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_e5_uses_distinct_prefix_and_cache_namespace() {
        assert_eq!(local_e5_input_texts(" 旅行 ", &[]), vec!["query: 旅行"]);
        assert_eq!(
            local_e5_namespace("intfloat/multilingual-e5-small"),
            "local-e5::intfloat/multilingual-e5-small::prefix-v1"
        );
        assert_ne!(
            local_e5_namespace("model-v2"),
            local_e5_namespace("model-v1")
        );
    }

    #[test]
    fn local_e5_filters_high_baseline_unrelated_lore() {
        let entry = |key: &str| LoreEntry {
            key: key.into(),
            value: key.into(),
            is_active: true,
            source: "test".into(),
            secondary_keys: String::new(),
            priority: 0,
            insertion_position: "in_context".into(),
            scan_depth: 0,
            scope: "global".into(),
            match_mode: "substring".into(),
            case_sensitive: false,
        };
        let entries = vec![entry("relevant"), entry("unrelated")];
        let vectors = vec![vec![1.0, 0.0], vec![0.88, 0.475], vec![0.80, 0.60]];
        let matches = score_lore_embeddings(
            &entries,
            &vectors,
            10,
            LOCAL_E5_THRESHOLD,
            Some(LOCAL_E5_BEST_MARGIN),
        );
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].entry.key, "relevant");
    }

    #[test]
    fn batched_cache_preserves_order_duplicates_namespaces_and_dimension_validation() {
        use crate::infra::database::postgres_memory::PostgresMemoryRepository;
        let repo = PostgresMemoryRepository::new_for_tests().unwrap();
        let texts: Vec<String> = ["first", "wrong dimension", "other namespace", "first"]
            .into_iter()
            .map(str::to_string)
            .collect();
        repo.insert_cached_embedding(
            "fixture",
            &stable_text_hash(&texts[0]),
            &texts[0],
            &vec![1.0; 384],
        )
        .unwrap();
        repo.insert_cached_embedding("fixture", &stable_text_hash(&texts[1]), &texts[1], &[2.0])
            .unwrap();
        repo.insert_cached_embedding(
            "other",
            &stable_text_hash(&texts[2]),
            &texts[2],
            &vec![3.0; 384],
        )
        .unwrap();
        let retriever = SemanticMemoryRetriever::new();
        let result = retriever.cached_embeddings(&repo, "fixture", &texts, Some(384));
        assert_eq!(result[0], Some(vec![1.0; 384]));
        assert!(result[1].is_none());
        assert!(result[2].is_none());
        assert_eq!(result[3], result[0]);
        assert_eq!(
            retriever.cached_embeddings(&repo, "fixture", &texts, Some(384)),
            result
        );
    }

    #[test]
    #[ignore = "explicit disposable-database cache timing comparison"]
    fn compare_single_and_batched_cache_lookup() {
        use crate::infra::database::postgres::PgExecutor;
        use crate::infra::database::postgres_memory::PostgresMemoryRepository;
        let repo = PostgresMemoryRepository::new_for_tests().unwrap();
        let hashes: Vec<String> = (0..512).map(|i| format!("fixture-{i}")).collect();
        let vector = vec![0.5_f32; 384];
        let mut conn = repo.database().connection().unwrap();
        let mut tx = conn.transaction().unwrap();
        for hash in &hashes {
            tx.execute("INSERT INTO embedding_cache(namespace,text_hash,text,embedding,dim) VALUES('benchmark',$1,'fixture',$2,384)", &[hash, &vector]).unwrap();
        }
        tx.commit().unwrap();
        drop(conn);
        let started = std::time::Instant::now();
        for _ in 0..3 {
            for hash in &hashes {
                assert_eq!(
                    repo.get_cached_embedding("benchmark", hash).unwrap(),
                    Some(vector.clone())
                );
            }
        }
        let single = started.elapsed();
        let started = std::time::Instant::now();
        for _ in 0..3 {
            let result = repo.get_cached_embeddings("benchmark", &hashes).unwrap();
            assert_eq!(result.len(), hashes.len());
            for hash in &hashes {
                assert_eq!(&result[hash], &vector);
            }
        }
        eprintln!(
            "CACHE_BENCHMARK vectors=512 dimensions=384 rounds=3 single_ms={:.2} batch_ms={:.2}",
            single.as_secs_f64() * 1000.0 / 3.0,
            started.elapsed().as_secs_f64() * 1000.0 / 3.0
        );
    }

    #[test]
    fn bounded_cache_evicts_oldest_beyond_capacity() {
        let mut cache = BoundedEmbeddingCache::new(2);
        cache.insert("a".into(), vec![1.0]);
        cache.insert("b".into(), vec![2.0]);
        cache.insert("c".into(), vec![3.0]); // evicts "a"
        assert!(cache.get("a").is_none());
        assert_eq!(cache.get("b"), Some(vec![2.0]));
        assert_eq!(cache.get("c"), Some(vec![3.0]));
        assert!(cache.map.len() <= 2);
    }

    #[test]
    fn bounded_cache_refresh_does_not_grow_order() {
        let mut cache = BoundedEmbeddingCache::new(2);
        cache.insert("a".into(), vec![1.0]);
        cache.insert("a".into(), vec![9.0]); // refresh, not a new slot
        assert_eq!(cache.get("a"), Some(vec![9.0]));
        assert_eq!(cache.order.len(), 1);
    }

    #[test]
    fn bounded_cache_release_drops_entries_and_order_storage() {
        let mut cache = BoundedEmbeddingCache::new(2);
        cache.insert("a".into(), vec![1.0]);
        cache.insert("b".into(), vec![2.0]);

        assert_eq!(cache.release(), 2);
        assert!(cache.map.is_empty());
        assert!(cache.order.is_empty());
        assert_eq!(cache.release(), 0);
    }
}
