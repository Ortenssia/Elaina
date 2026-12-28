// service/memory — MemoryService facade, consolidation, lore generation, semantic retrieval.
//
// This module owns provider-backed memory work: embeddings, consolidation prompts,
// lore generation, maintenance prompts, and the MemoryService capability wrapper.
// Pure memory scoring, budgeting, and rules stay in domain/memory.

mod blocking;
mod consolidation_worker;
pub mod consolidator;
pub mod context_builder;
pub mod lore_builder;
pub mod lore_snapshot;
pub mod maintenance;
pub mod profile_builder;
pub mod semantic_retriever;

use std::collections::HashMap;
use std::sync::{Arc, Once, RwLock};
use std::time::Duration;

use futures::future::BoxFuture;
use serde_json::Value;

use crate::domain::memory::scheduler::WorkingMemoryBudget;
use crate::infra::database::handbook::HandbookStore;
use crate::infra::database::MemoryRepo;
use crate::interface::bus::EventBus;
use crate::infra::loader::config::{MemoryConfig, ModelRole, RuntimeConfig};
use crate::infra::providers::client_factory::{build_client_for_provider, build_clients};
use crate::infra::providers::openai_compat_client::OpenAiCompatClient;
#[cfg(test)]
use crate::interface::LoreEntry;
use crate::interface::{
    AppObject, Capability, CapabilityDescriptor, CapabilityInput, CapabilityKind, CapabilityOutput,
    ObjectMetadata, ObjectType,
};
use crate::Result;

/// How long the world-book snapshot is reused before a fresh full read. World
/// book edits are rare, so a short TTL removes the per-turn full-table scan
/// while keeping worst-case staleness bounded.
const LORE_CACHE_TTL: Duration = Duration::from_secs(20);
static EMBEDDING_CONFIG_WARNING: Once = Once::new();

pub use context_builder::LoreBudget;

use crate::infra::embedding::local_e5::{LocalE5Embedder, LOCAL_E5_MODEL, LOCAL_E5_PROVIDER};
use semantic_retriever::SemanticMemoryRetriever;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TransientMemoryRelease {
    pub embedding_entries_cleared: usize,
    pub lore_cache_cleared: bool,
    pub local_e5_release: &'static str,
}

#[derive(Clone)]
pub struct MemoryService {
    metadata: ObjectMetadata,
    capability: CapabilityDescriptor,
    repo: Arc<dyn MemoryRepo>,
    config: Arc<RwLock<RuntimeConfig>>,
    retriever: Arc<SemanticMemoryRetriever>,
    local_e5: LocalE5Embedder,
    /// Cached world-book snapshot with the time it was read, refreshed after
    /// [`LORE_CACHE_TTL`]. Avoids a full lore table scan on every turn.
    lore_cache: Arc<lore_snapshot::LoreCache>,
    consolidation_worker_started: Arc<std::sync::atomic::AtomicBool>,
    consolidation_notify: Arc<tokio::sync::Notify>,
    handbook: Option<Arc<HandbookStore>>,
    event_bus: Option<EventBus>,
}

impl MemoryService {
    /// A service with its own E5 worker (tests and isolated harnesses).
    pub fn new(repo: Arc<dyn MemoryRepo>, config: RuntimeConfig) -> Self {
        Self::new_shared(repo, Arc::new(RwLock::new(config)), LocalE5Embedder::new())
    }

    /// A service on the shared configuration and the runtime's E5 worker,
    /// which the Workbench uses too, so the model loads once.
    pub fn new_shared(
        repo: Arc<dyn MemoryRepo>,
        config: Arc<RwLock<RuntimeConfig>>,
        local_e5: LocalE5Embedder,
    ) -> Self {
        Self {
            metadata: ObjectMetadata::new("service.memory", ObjectType::Service, "Memory Service"),
            capability: CapabilityDescriptor {
                id: "capability.world_book_search".into(),
                kind: CapabilityKind::KnowledgeSearch,
                name: "World Book Search".into(),
                input_schema: serde_json::json!({
                    "type": "object",
                    "required": ["text"],
                    "properties": {
                        "text": { "type": "string" }
                    }
                }),
                output_schema: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "entries": { "type": "array" }
                    }
                }),
                description: "Search active world-book lore entries relevant to text.".into(),
                extra: serde_json::json!({
                    "source": "system.memory",
                    "sensitivity": "safe",
                    "owner_layer": "service",
                    "owner_path": "service/memory",
                    "ui_category": "knowledge",
                    "agent_usable": true,
                    "requires_grant": false,
                    "execution_model": "sync",
                }),
            },
            repo,
            config,
            retriever: Arc::new(SemanticMemoryRetriever::new()),
            local_e5,
            lore_cache: Arc::new(lore_snapshot::LoreCache::default()),
            consolidation_worker_started: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            consolidation_notify: Arc::new(tokio::sync::Notify::new()),
            handbook: None,
            event_bus: None,
        }
    }

    /// Attach the handbook store and event bus so post-turn consolidation can
    /// automatically maintain Elaina's satchel items, places, promises, and notes.
    pub fn with_handbook(
        mut self,
        handbook: Arc<HandbookStore>,
        event_bus: EventBus,
    ) -> Self {
        self.handbook = Some(handbook);
        self.event_bus = Some(event_bus);
        self
    }

    fn current_config(&self) -> RuntimeConfig {
        self.config
            .read()
            .map(|config| config.clone())
            .unwrap_or_else(|poisoned| poisoned.into_inner().clone())
    }

    /// Called on nonempty semantic demand, never during bootstrap. Cold turns
    /// continue with keyword retrieval while this generation warms its index.
    pub fn warm_local_embeddings(&self) {
        let config = self.current_config();
        let model = std::env::var("ELAINA_EMBEDDING_MODEL")
            .unwrap_or_else(|_| config.memory.embedding_model.clone());
        if config.memory.effective_embedding_provider() != Some(LOCAL_E5_PROVIDER)
            || model != LOCAL_E5_MODEL
        {
            return;
        }
        let Some(epoch) = self.local_e5.begin_indexing() else {
            return;
        };
        let local = self.local_e5.for_generation(epoch);
        let repo = self.repo.clone();
        let retriever = self.retriever.clone();
        tokio::spawn(async move {
            while local.is_current(epoch) && !local.is_ready() {
                tokio::time::sleep(Duration::from_millis(250)).await;
            }
            if !local.is_current(epoch) {
                return;
            }
            let completion = local.clone();
            let result = blocking::run_async(move || async move {
                let entries = repo
                    .get_all_lore_entries()?
                    .into_iter()
                    .filter(|entry| entry.is_active)
                    .collect::<Vec<_>>();
                if !local.is_current(epoch) {
                    return Err(crate::AppError::Other("E5 indexing released".into()));
                }
                retriever
                    .rank_lore_entries_local(
                        repo.as_ref(),
                        &local,
                        &model,
                        "旅途与魔法",
                        &entries,
                        0,
                    )
                    .await?;
                Ok(entries.len())
            })
            .await;
            completion.finish_indexing(epoch, result.is_ok());
            match result {
                Ok(entries) => tracing::info!(entries, "Local E5 lore index is ready"),
                Err(error) => {
                    tracing::warn!(%error, "Local E5 indexing deferred; keyword retrieval remains active")
                }
            }
        });
    }

    /// Release only reconstructible process-local caches. Durable dialogue,
    /// memories, relationship state, user facts, and world-book rows remain
    /// untouched in the repository.
    pub fn release_transient_caches(&self) -> TransientMemoryRelease {
        let embedding_entries_cleared = self.retriever.release_embedding_cache();
        let lore_cache_cleared = self.lore_cache.release();
        TransientMemoryRelease {
            embedding_entries_cleared,
            lore_cache_cleared,
            local_e5_release: self.local_e5.release(),
        }
    }

    /// Return the world-book entries, reusing the cached snapshot when it is
    /// newer than [`LORE_CACHE_TTL`] and otherwise doing one fresh full read.
    fn cached_lore_snapshot(&self) -> Result<Arc<lore_snapshot::LoreSnapshot>> {
        self.lore_cache
            .get_or_load(LORE_CACHE_TTL, || self.repo.get_all_lore_entries())
    }

    fn resolve_session_id<'a>(config: &'a RuntimeConfig, session_id: &'a str) -> &'a str {
        let trimmed = session_id.trim();
        if trimmed.is_empty() {
            &config.companion.session_id
        } else {
            trimmed
        }
    }

    /// Canned replies are limited to a fresh conversation. No embedding work
    /// is needed to avoid swallowing an answer to an unresolved recent question.
    pub async fn has_recent_dialogue(&self, session_id: &str) -> Result<bool> {
        let config = self.current_config();
        let repo = self.repo.clone();
        let session_id = Self::resolve_session_id(&config, session_id).to_owned();
        blocking::run_async(move || async move {
            let turns = repo.get_recent_dialogue_turns(1, &session_id)?;
            Ok(turns.last().is_some_and(|turn| {
                let age = chrono::Utc::now()
                    .naive_utc()
                    .signed_duration_since(turn.timestamp)
                    .num_minutes();
                (0..=60).contains(&age)
            }))
        })
        .await
    }

    pub async fn get_memory_context(
        &self,
        user_query: &str,
    ) -> Result<crate::domain::memory::models::MemoryContext> {
        self.get_memory_context_with_scope_for_session(user_query, &[], "")
            .await
    }

    pub async fn get_memory_context_for_session(
        &self,
        user_query: &str,
        session_id: &str,
    ) -> Result<crate::domain::memory::models::MemoryContext> {
        self.get_memory_context_with_scope_for_session(user_query, &[], session_id)
            .await
    }

    pub async fn get_memory_context_with_scope(
        &self,
        user_query: &str,
        outfit_scope: &[String],
    ) -> Result<crate::domain::memory::models::MemoryContext> {
        self.get_memory_context_with_scope_for_session(user_query, outfit_scope, "")
            .await
    }

    pub async fn get_memory_context_with_scope_for_session(
        &self,
        user_query: &str,
        outfit_scope: &[String],
        session_id: &str,
    ) -> Result<crate::domain::memory::models::MemoryContext> {
        let service = self.clone();
        let query = user_query.to_owned();
        let scope = outfit_scope.to_vec();
        let session_id = session_id.to_owned();
        blocking::run_async(move || async move {
            service
                .build_context_on_worker(&query, &scope, &session_id)
                .await
        })
        .await
    }

    async fn build_context_on_worker(
        &self,
        user_query: &str,
        outfit_scope: &[String],
        session_id: &str,
    ) -> Result<crate::domain::memory::models::MemoryContext> {
        let config = self.current_config();
        let effective_session_id = Self::resolve_session_id(&config, session_id);
        let embedding_model = std::env::var("ELAINA_EMBEDDING_MODEL")
            .unwrap_or_else(|_| config.memory.embedding_model.clone());
        let use_local = config.memory.effective_embedding_provider() == Some(LOCAL_E5_PROVIDER)
            && embedding_model == LOCAL_E5_MODEL;
        if use_local && !user_query.trim().is_empty() {
            self.warm_local_embeddings();
        }
        let clients = build_clients(&config);
        let client = if use_local {
            None
        } else {
            resolve_embedding_client(&config.memory, &clients, embedding_model.as_str())
        };
        if config.memory.effective_embedding_provider().is_some() && client.is_none() && !use_local
        {
            EMBEDDING_CONFIG_WARNING.call_once(|| {
                tracing::warn!(
                    embedding_provider = ?config.memory.effective_embedding_provider(),
                    embedding_model = %embedding_model,
                    "Semantic lore retrieval is disabled because the explicit embedding route is incomplete or unavailable"
                );
            });
        }
        let cached_lore = if user_query.trim().is_empty() {
            None
        } else {
            Some(self.cached_lore_snapshot()?)
        };
        context_builder::build_memory_context(
            self.repo.as_ref(),
            Some(self.retriever.as_ref()),
            client,
            if use_local {
                Some(&self.local_e5)
            } else {
                None
            },
            &embedding_model,
            user_query,
            effective_session_id,
            &config.companion.skin,
            outfit_scope,
            WorkingMemoryBudget::from(&config.memory),
            LoreBudget::from(&config.memory),
            cached_lore,
        )
        .await
    }

    /// Persist both raw turns and their durable derivation job atomically.
    /// A single leased worker resumes queued work after provider/process failure.
    pub async fn consolidate_async(
        self: &Arc<Self>,
        user_input: String,
        ja_text: String,
        zh_text: String,
    ) -> Result<()> {
        self.consolidate_async_for_session(user_input, ja_text, zh_text, "")
            .await
    }

    pub async fn consolidate_async_for_session(
        self: &Arc<Self>,
        user_input: String,
        ja_text: String,
        zh_text: String,
        session_id: &str,
    ) -> Result<()> {
        let config = self.current_config();
        let effective_session_id = Self::resolve_session_id(&config, session_id).to_owned();
        let repo = self.repo.clone();
        let res = blocking::run(move || {
            repo.record_memory_exchange(
                &user_input,
                &ja_text,
                &zh_text,
                &effective_session_id,
                true,
            )
        })
        .await;
        if res.is_ok() {
            self.consolidation_notify.notify_one();
        }
        res?;
        self.start_consolidation_worker();
        Ok(())
    }

    /// Preserve Elaina's proactive speech without storing its internal
    /// instruction as a fabricated user message or extracting user facts.
    pub fn record_proactive_reply(&self, ja_text: &str, zh_text: &str) -> Result<()> {
        self.record_proactive_reply_for_session(ja_text, zh_text, "")
    }

    pub fn record_proactive_reply_for_session(
        &self,
        ja_text: &str,
        zh_text: &str,
        session_id: &str,
    ) -> Result<()> {
        let config = self.current_config();
        let effective_session_id = Self::resolve_session_id(&config, session_id);
        self.repo.add_dialogue_turn(
            "elaina",
            zh_text,
            ja_text,
            "proactive",
            effective_session_id,
        )
    }

    pub async fn generate_lore_from_seed(&self, seed_word: &str) -> Result<Value> {
        let config = self.current_config();
        let route = config.route_for(ModelRole::Memory);
        if let Some(client) = build_client_for_provider(&config, &route.provider) {
            lore_builder::generate_lore_from_seed(&client, &route.model, seed_word).await
        } else {
            Err(crate::AppError::NotFound(
                "No memory model client configured".into(),
            ))
        }
    }

    pub async fn extract_lore_from_text(&self, raw_text: &str) -> Result<Value> {
        let config = self.current_config();
        let route = config.route_for(ModelRole::Memory);
        if let Some(client) = build_client_for_provider(&config, &route.provider) {
            lore_builder::extract_lore_from_text(&client, &route.model, raw_text).await
        } else {
            Err(crate::AppError::NotFound(
                "No memory model client configured".into(),
            ))
        }
    }

    pub async fn run_maintenance(&self, apply_safe_updates: bool) -> Result<Value> {
        let service = self.clone();
        blocking::run_async(move || async move {
            service.maintenance_on_worker(apply_safe_updates).await
        })
        .await
    }

    async fn maintenance_on_worker(&self, apply_safe_updates: bool) -> Result<Value> {
        let config = self.current_config();
        let route = config.route_for(ModelRole::Memory);
        if let Some(client) = build_client_for_provider(&config, &route.provider) {
            maintenance::run_memory_maintenance(
                self.repo.as_ref(),
                &client,
                &route.model,
                apply_safe_updates,
            )
            .await
        } else {
            Err(crate::AppError::NotFound(
                "No memory model client configured".into(),
            ))
        }
    }

    pub async fn record_proactive_reply_async(&self, ja_text: &str, zh_text: &str) -> Result<()> {
        self.record_proactive_reply_async_for_session(ja_text, zh_text, "")
            .await
    }

    pub async fn record_proactive_reply_async_for_session(
        &self,
        ja_text: &str,
        zh_text: &str,
        session_id: &str,
    ) -> Result<()> {
        let (ja_text, zh_text, session_id) =
            (ja_text.to_owned(), zh_text.to_owned(), session_id.to_owned());
        let service = self.clone();
        blocking::run(move || {
            service.record_proactive_reply_for_session(&ja_text, &zh_text, &session_id)
        })
        .await
    }

    pub fn repo(&self) -> &dyn MemoryRepo {
        self.repo.as_ref()
    }
}

fn resolve_embedding_client<'a>(
    memory: &MemoryConfig,
    clients: &'a HashMap<String, OpenAiCompatClient>,
    embedding_model: &str,
) -> Option<&'a OpenAiCompatClient> {
    if embedding_model.trim().is_empty() {
        return None;
    }
    let provider = memory.effective_embedding_provider()?;
    clients.get(provider)
}

impl AppObject for MemoryService {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }
}

impl Capability for MemoryService {
    fn descriptor(&self) -> &CapabilityDescriptor {
        &self.capability
    }

    fn execute<'a>(&'a self, input: CapabilityInput) -> BoxFuture<'a, Result<CapabilityOutput>> {
        Box::pin(async move {
            let text = input
                .payload
                .get("text")
                .or_else(|| input.payload.get("query"))
                .and_then(Value::as_str)
                .ok_or_else(|| crate::AppError::Parse("Missing 'text' in payload".into()))?;
            let text = text.to_owned();
            let repo = self.repo.clone();
            let entries = blocking::run(move || repo.query_lore_entries(&text)).await?;
            Ok(CapabilityOutput {
                payload: serde_json::json!({ "entries": entries }),
                artifacts: Vec::new(),
            })
        })
    }
}

#[cfg(all(test, feature = "postgres"))]
mod tests {
    use super::*;
    use crate::infra::database::postgres_memory::PostgresMemoryRepository;

    #[test]
    fn semantic_retrieval_requires_an_explicit_registered_embedding_provider() {
        let mut clients = HashMap::new();
        clients.insert(
            "EmbeddingsAPI".into(),
            OpenAiCompatClient::new("https://example.invalid".into(), "test".into(), 1, 32, 0.0),
        );

        let mut default_memory = MemoryConfig::default();
        default_memory.embedding_provider = None;
        assert!(resolve_embedding_client(&default_memory, &clients, "text-embedding-v4").is_none());

        let mut configured = MemoryConfig::default();
        configured.embedding_provider = Some("MissingAPI".into());
        assert!(resolve_embedding_client(&configured, &clients, "text-embedding-v4").is_none());

        configured.embedding_provider = Some("EmbeddingsAPI".into());
        assert!(resolve_embedding_client(&configured, &clients, "text-embedding-v4").is_some());
        assert!(resolve_embedding_client(&configured, &clients, "  ").is_none());
    }

    #[tokio::test]
    async fn keyword_lore_remains_available_without_semantic_provider() {
        let repo = Arc::new(PostgresMemoryRepository::new_for_tests().unwrap());
        repo.add_lore_entry(
            "灰之魔女",
            "伊蕾娜是一位旅行中的魔女。",
            true,
            "test",
            "",
            100,
            "in_context",
            0,
            "global",
            "substring",
            false,
        )
        .unwrap();
        let service = MemoryService::new(repo, RuntimeConfig::default());

        let context = service
            .get_memory_context("灰之魔女今天在做什么？")
            .await
            .expect("keyword-only memory context");

        assert!(context
            .lore_entries
            .iter()
            .any(|entry| entry.key == "灰之魔女"));
    }

    #[tokio::test]
    #[ignore = "requires provisioned local E5 weights and PostgreSQL"]
    async fn local_e5_retrieves_paraphrased_lore_without_keywords() {
        let repo = Arc::new(PostgresMemoryRepository::new_for_tests().unwrap());
        for (key, value) in [
            ("尼可的冒险", "伊蕾娜从小憧憬尼可的冒险，努力通过魔女考试。"),
            ("数据库连接池", "数据库连接池需要设置超时。"),
        ] {
            repo.add_lore_entry(
                key,
                value,
                true,
                "test",
                "",
                100,
                "in_context",
                0,
                "global",
                "substring",
                false,
            )
            .unwrap();
        }
        let service = MemoryService::new(repo, RuntimeConfig::default());
        let query = "她为什么成为魔女？";
        let first = service.get_memory_context(query).await.unwrap();
        assert!(first.lore_entries.is_empty());
        for _ in 0..120 {
            if service.local_e5.is_index_ready() {
                break;
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
        assert!(
            service.local_e5.is_index_ready(),
            "local E5 lore index did not load"
        );
        let context = service.get_memory_context(query).await.unwrap();
        assert!(context
            .lore_entries
            .iter()
            .any(|entry| entry.key == "尼可的冒险"));
        assert!(!context
            .lore_entries
            .iter()
            .any(|entry| entry.key == "数据库连接池"));
    }

    #[tokio::test]
    async fn natural_travel_question_reaches_canonical_lore_and_dialogue_prompt() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../..")
            .join("Characters/Elaina/World/Canon/world_book.yaml");
        let book =
            crate::infra::loader::canonical_world_book::load_canonical_world_book(&path, "elaina")
                .expect("canonical world book");
        let repo = Arc::new(PostgresMemoryRepository::new_for_tests().unwrap());
        repo.sync_managed_lore_entries(&book.source, &book.entries)
            .expect("sync isolated canonical lore");
        let config = RuntimeConfig::default();
        let service = MemoryService::new(repo, config.clone());

        let travel = service
            .get_memory_context("你以前去过哪里？讲讲你的旅途。")
            .await
            .expect("keyword-only travel context");
        assert!(travel
            .lore_entries
            .iter()
            .any(|entry| entry.key.contains("讲讲你的旅途")));

        let persona = crate::infra::loader::persona::load_persona_system_prompt("")
            .expect("canonical persona");
        let prompt = crate::service::dialogue::prompt_builder::build_dialogue_prompt(
            &config,
            &persona,
            &travel,
            "你以前去过哪里？讲讲你的旅途。",
            "",
            "",
        );
        assert!(prompt.system_prompt.contains("沙耶请她指点考试"));
        assert!(prompt.system_prompt.contains("强制人们说真话"));

        let unrelated = service
            .get_memory_context("如何配置数据库索引？")
            .await
            .expect("unrelated context");
        assert!(!unrelated
            .lore_entries
            .iter()
            .any(|entry| entry.key.contains("讲讲你的旅途")));
    }

    #[tokio::test]
    async fn transient_release_discards_snapshot_but_preserves_durable_lore() {
        let repo = Arc::new(PostgresMemoryRepository::new_for_tests().unwrap());
        repo.add_lore_entry(
            "内存整理测试",
            "这条世界知识必须在缓存整理后继续存在。",
            true,
            "test",
            "",
            100,
            "in_context",
            0,
            "global",
            "substring",
            false,
        )
        .unwrap();
        let service = MemoryService::new(repo.clone(), RuntimeConfig::default());

        let context = service.get_memory_context("内存整理测试").await.unwrap();
        assert!(context
            .lore_entries
            .iter()
            .any(|entry| entry.key == "内存整理测试"));

        let release = service.release_transient_caches();
        assert!(release.lore_cache_cleared);
        assert!(repo
            .get_all_lore_entries()
            .unwrap()
            .iter()
            .any(|entry| entry.key == "内存整理测试"));
    }

    #[tokio::test]
    async fn raw_exchange_is_visible_before_derived_consolidation_runs() {
        let repo = Arc::new(PostgresMemoryRepository::new_for_tests().unwrap());
        let service = Arc::new(MemoryService::new(repo.clone(), RuntimeConfig::default()));

        service
            .consolidate_async(
                "我刚才说的内容".into(),
                "さっきの話".into(),
                "我记得你刚才说的内容。".into(),
            )
            .await
            .expect("raw exchange persistence");

        let turns = repo
            .get_recent_dialogue_turns(4, "default")
            .expect("immediate dialogue read");
        assert_eq!(turns.len(), 2);
        assert_eq!(turns[0].sender, "user");
        assert_eq!(turns[1].sender, "elaina");
    }

    #[tokio::test]
    async fn session_scoped_memory_methods_isolate_sessions_and_fallback_when_empty() {
        let repo = Arc::new(PostgresMemoryRepository::new_for_tests().unwrap());
        let mut config = RuntimeConfig::default();
        config.providers.clear();
        config.companion.session_id = "companion-default".into();
        let service = Arc::new(MemoryService::new(repo.clone(), config));

        service
            .consolidate_async_for_session(
                "自定义会话问题".into(),
                "カスタム".into(),
                "自定义会话回复".into(),
                "custom-session",
            )
            .await
            .expect("custom session consolidation");
        service
            .record_proactive_reply_async_for_session("プロアクティブ", "主动打招呼", "custom-session")
            .await
            .expect("custom session proactive reply");
        service
            .consolidate_async_for_session(
                "默认会话问题".into(),
                "デフォルト".into(),
                "默认会话回复".into(),
                "   ",
            )
            .await
            .expect("empty session falls back to companion default");

        let custom_ctx = service
            .get_memory_context_for_session("继续", "custom-session")
            .await
            .expect("custom session context");
        assert_eq!(custom_ctx.short_term_history.len(), 3);
        assert!(custom_ctx
            .short_term_history
            .iter()
            .all(|t| !t.zh_text.contains("默认会话")));

        let default_ctx = service
            .get_memory_context_for_session("继续", "")
            .await
            .expect("default session context");
        assert_eq!(default_ctx.short_term_history.len(), 2);
        assert!(default_ctx
            .short_term_history
            .iter()
            .all(|t| !t.zh_text.contains("自定义会话")));
    }
}
