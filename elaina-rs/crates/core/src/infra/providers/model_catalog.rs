//! Persisted provider model catalog.
//!
//! This is the single source of truth for the model lists shown in the
//! Magic Circuit (`魔力回路`) settings surface. A live
//! `/models` response, an offline seed, and a manual entry are all merged into
//! one durable record so that:
//!
//! - a refresh performed in one window is visible in every other window;
//! - the list survives an application restart;
//! - a failed refresh keeps the last known good list instead of erasing it.
//!
//! Capability classification lives here as well, so the UI never has to guess
//! from hard-coded model-name prefixes. Unknown capability is reported as
//! `unknown` instead of hiding the model.

use super::openai_compat_client::protocol;
use crate::infra::loader::config::ProviderApiType;
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::RwLock;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::{AppError, Result};

pub const CATALOG_VERSION: u32 = 1;
const MAX_CATALOG_BYTES: u64 = 4 * 1024 * 1024;
const MAX_MODELS_PER_PROVIDER: usize = 2000;

/// Default freshness window before a provider is considered due for refresh.
pub const DEFAULT_REFRESH_TTL_SECS: i64 = 24 * 60 * 60;
/// Short retry window after a failed refresh, so a broken endpoint is not
/// hammered on every startup.
pub const FAILED_REFRESH_RETRY_SECS: i64 = 10 * 60;

pub const CAP_DIALOGUE: &str = "capability.dialogue";
pub const CAP_TEXT_GENERATION: &str = "capability.text_generation";
pub const CAP_IMAGE_GENERATION: &str = "capability.image_generation";
pub const CAP_VISION: &str = "capability.vision_analysis";
pub const CAP_ASR: &str = "capability.speech_recognition";
pub const CAP_TTS: &str = "capability.speech_synthesis";
pub const CAP_EMBEDDING: &str = "capability.embedding";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelSource {
    Live,
    Preset,
    /// Explicit registration retained even when also advertised by the provider.
    Manual,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CapabilityConfidence {
    Declared,
    Inferred,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CatalogStatus {
    Never,
    Ok,
    Stale,
    Error,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CatalogModel {
    pub id: String,
    pub source: ModelSource,
    pub capabilities: Vec<String>,
    pub confidence: CapabilityConfidence,
    pub first_seen_at: String,
    pub last_seen_at: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CatalogProvider {
    pub host: String,
    #[serde(default)]
    pub endpoint: String,
    #[serde(default)]
    pub source_id: String,
    #[serde(skip)]
    refresh_token: String,
    pub status: CatalogStatus,
    #[serde(default)]
    pub fetched_at: Option<String>,
    /// Latest failed refresh completion, independent of the last good inventory.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_failed_at: Option<String>,
    #[serde(default)]
    pub last_error: Option<String>,
    #[serde(default)]
    pub models: Vec<CatalogModel>,
}

impl CatalogProvider {
    fn empty(host: &str) -> Self {
        Self {
            host: host.to_string(),
            endpoint: String::new(),
            source_id: String::new(),
            refresh_token: String::new(),
            status: CatalogStatus::Never,
            fetched_at: None,
            last_failed_at: None,
            last_error: None,
            models: Vec::new(),
        }
    }

    /// Placeholder used when a refresh result cannot be persisted. It keeps the
    /// protocol shape stable without pretending the provider is healthy.
    pub fn unavailable(provider: &str) -> Self {
        Self {
            host: String::new(),
            endpoint: String::new(),
            source_id: String::new(),
            refresh_token: String::new(),
            status: CatalogStatus::Error,
            fetched_at: None,
            last_failed_at: None,
            last_error: Some(format!("{provider} 的模型目录不可用")),
            models: Vec::new(),
        }
    }

    fn needs_refresh_at(&self, now: chrono::DateTime<chrono::Utc>, ttl_secs: i64) -> bool {
        let (timestamp, interval) = match self.status {
            CatalogStatus::Never => return true,
            CatalogStatus::Ok => (self.fetched_at.as_deref(), ttl_secs),
            CatalogStatus::Error | CatalogStatus::Stale => {
                (self.last_failed_at.as_deref(), FAILED_REFRESH_RETRY_SECS)
            }
        };
        let Some(last_refresh) = timestamp.and_then(parse_rfc3339) else {
            // Legacy failures have no failure timestamp. Retry once to establish
            // a cooldown instead of using the unrelated last successful fetch.
            return true;
        };
        // Recover from clock rollback or a malformed future timestamp rather
        // than suspending refreshes until the clock catches up.
        now < last_refresh || now.signed_duration_since(last_refresh).num_seconds() >= interval
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelCatalogSnapshot {
    pub version: u32,
    #[serde(default)]
    pub providers: BTreeMap<String, CatalogProvider>,
}

impl Default for ModelCatalogSnapshot {
    fn default() -> Self {
        Self {
            version: CATALOG_VERSION,
            providers: BTreeMap::new(),
        }
    }
}

/// One model as reported by a provider `/models` response.
#[derive(Debug, Clone, PartialEq)]
pub struct DiscoveredModel {
    pub id: String,
    pub declared_capabilities: Vec<String>,
}

impl DiscoveredModel {
    pub fn new(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            declared_capabilities: Vec::new(),
        }
    }
}

pub struct ModelCatalogStore {
    path: Option<PathBuf>,
    unavailable_reason: Option<String>,
    snapshot: RwLock<ModelCatalogSnapshot>,
}

impl ModelCatalogStore {
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref().to_path_buf();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let snapshot = if path.exists() {
            let size = std::fs::metadata(&path)?.len();
            if size > MAX_CATALOG_BYTES {
                return Err(AppError::Config(format!(
                    "Model catalog {} exceeds the 4 MiB limit",
                    path.display()
                )));
            }
            let raw = std::fs::read_to_string(&path).map_err(|error| {
                AppError::Config(format!(
                    "Failed to read model catalog from {}: {error}",
                    path.display()
                ))
            })?;
            let parsed: ModelCatalogSnapshot = serde_json::from_str(&raw).map_err(|error| {
                AppError::Config(format!(
                    "Failed to parse model catalog from {}: {error}",
                    path.display()
                ))
            })?;
            if parsed.version != CATALOG_VERSION {
                return Err(AppError::Config(format!(
                    "Unsupported model catalog version {} in {}",
                    parsed.version,
                    path.display()
                )));
            }
            parsed
        } else {
            ModelCatalogSnapshot::default()
        };
        Ok(Self {
            path: Some(path),
            unavailable_reason: None,
            snapshot: RwLock::new(snapshot),
        })
    }

    pub fn in_memory() -> Self {
        Self {
            path: None,
            unavailable_reason: None,
            snapshot: RwLock::new(ModelCatalogSnapshot::default()),
        }
    }

    pub fn unavailable(path: impl AsRef<Path>, reason: impl Into<String>) -> Self {
        Self {
            path: Some(path.as_ref().to_path_buf()),
            unavailable_reason: Some(reason.into()),
            snapshot: RwLock::new(ModelCatalogSnapshot::default()),
        }
    }

    pub fn unavailable_reason(&self) -> Option<&str> {
        self.unavailable_reason.as_deref()
    }

    pub fn snapshot(&self) -> ModelCatalogSnapshot {
        self.snapshot
            .read()
            .map(|guard| guard.clone())
            .unwrap_or_default()
    }

    pub fn provider(&self, provider: &str) -> Option<CatalogProvider> {
        self.snapshot
            .read()
            .ok()
            .and_then(|guard| guard.providers.get(provider).cloned())
    }

    /// Replace the advertised inventory. Only explicit manual entries from the
    /// same endpoint survive when absent from a successful response.
    pub fn merge_live(
        &self,
        provider: &str,
        base_url: &str,
        models: Vec<DiscoveredModel>,
    ) -> Result<CatalogProvider> {
        self.mutate(|snapshot| {
            let entry = snapshot
                .providers
                .entry(provider.to_string())
                .or_insert_with(|| CatalogProvider::empty(&host_of(base_url)));

            bind_source(entry, base_url, "");
            apply_live(entry, models);
            Ok(entry.clone())
        })
    }

    /// Record a failed refresh. The previously known models are preserved and
    /// the entry is marked `stale` (or `error` when nothing was ever fetched).
    pub fn record_failure(
        &self,
        provider: &str,
        base_url: &str,
        error: impl Into<String>,
    ) -> Result<CatalogProvider> {
        let error = error.into();
        self.mutate(|snapshot| {
            let entry = snapshot
                .providers
                .entry(provider.to_string())
                .or_insert_with(|| CatalogProvider::empty(&host_of(base_url)));
            bind_source(entry, base_url, "");
            apply_failure(entry, error);
            Ok(entry.clone())
        })
    }

    /// Fetch using the supplied connection, never a provider-name alias. The
    /// token is checked under the same write lock as publication, so a late
    /// response cannot restore a deleted, renamed or superseded catalog.
    pub async fn refresh(
        &self,
        provider: &str,
        base_url: &str,
        api_key: &str,
    ) -> Result<CatalogProvider> {
        self.refresh_with_api_type(provider, base_url, api_key, ProviderApiType::default())
            .await
    }

    pub async fn refresh_with_api_type(
        &self,
        provider: &str,
        base_url: &str,
        api_key: &str,
        api_type: ProviderApiType,
    ) -> Result<CatalogProvider> {
        self.refresh_with_key_pool(
            provider,
            base_url,
            api_key,
            &[],
            crate::infra::loader::config::ApiKeyRotationStrategy::Failover,
            api_type,
        )
        .await
    }

    pub async fn refresh_with_key_pool(
        &self,
        provider: &str,
        base_url: &str,
        api_key: &str,
        extra_api_keys: &[String],
        strategy: crate::infra::loader::config::ApiKeyRotationStrategy,
        api_type: ProviderApiType,
    ) -> Result<CatalogProvider> {
        let token = crate::interface::new_protocol_id("model-refresh");
        let primary = if !api_key.trim().is_empty() {
            api_key.trim()
        } else {
            extra_api_keys
                .iter()
                .map(String::as_str)
                .map(str::trim)
                .find(|s| !s.is_empty())
                .unwrap_or("")
        };
        self.mutate(|snapshot| {
            let entry = snapshot
                .providers
                .entry(provider.to_string())
                .or_insert_with(|| CatalogProvider::empty(""));
            bind_source_with_api_type(entry, base_url, primary, api_type);
            entry.refresh_token = token.clone();
            Ok(())
        })?;
        let pool = super::key_pool::normalize_key_pool(api_key, extra_api_keys);
        let candidates = super::key_pool::ordered_candidates(base_url, &pool, strategy);
        let total = candidates.len();
        let mut result = Err(AppError::Api("未配置可用密钥".into()));
        for (idx, (_slot, candidate_key)) in candidates.into_iter().enumerate() {
            match fetch_provider_models_with_api_type(base_url, &candidate_key, api_type).await {
                Ok(models) => {
                    super::key_pool::mark_key_succeeded(base_url, &candidate_key);
                    result = Ok(models);
                    break;
                }
                Err(err) => {
                    let msg = err.to_string();
                    let is_key_err = msg.contains("HTTP 401")
                        || msg.contains("HTTP 402")
                        || msg.contains("HTTP 403")
                        || msg.contains("HTTP 429");
                    if is_key_err {
                        let code = if msg.contains("429") { Some(429) } else { Some(401) };
                        super::key_pool::mark_key_failed(base_url, &candidate_key, code);
                    }
                    result = Err(err);
                    if !is_key_err || idx + 1 >= total {
                        break;
                    }
                }
            }
        }
        self.mutate(|snapshot| {
            let entry = snapshot
                .providers
                .get_mut(provider)
                .filter(|entry| entry.refresh_token == token)
                .ok_or_else(|| {
                    AppError::Other("模型刷新已被新的操作取代，请使用最新结果".into())
                })?;
            match result {
                Ok(models) => apply_live(entry, models),
                Err(error) => apply_failure(entry, error.to_string()),
            }
            Ok(entry.clone())
        })
    }

    /// Seed an offline preset list for a provider that has no live data yet.
    /// A live refresh replaces the preset source, so presets never override a
    /// real response.
    pub fn seed_presets(&self, provider: &str, model_ids: Vec<String>) -> Result<CatalogProvider> {
        self.mutate(|snapshot| {
            let now = now_rfc3339();
            let entry = snapshot
                .providers
                .entry(provider.to_string())
                .or_insert_with(|| CatalogProvider::empty(""));
            for id in model_ids {
                let id = id.trim().to_string();
                if id.is_empty() || entry.models.iter().any(|existing| existing.id == id) {
                    continue;
                }
                let (capabilities, confidence) = infer_capabilities(&id);
                entry.models.push(CatalogModel {
                    id,
                    source: ModelSource::Preset,
                    capabilities,
                    confidence,
                    first_seen_at: now.clone(),
                    last_seen_at: now.clone(),
                });
            }
            entry.models.sort_by(|a, b| a.id.cmp(&b.id));
            Ok(entry.clone())
        })
    }

    /// Record a model the user typed by hand.
    pub fn upsert_manual(&self, provider: &str, model_id: &str) -> Result<CatalogProvider> {
        self.upsert_manual_scoped(provider, model_id, None)
    }

    pub fn upsert_manual_for_source(
        &self,
        provider: &str,
        model_id: &str,
        base_url: &str,
        api_key: &str,
    ) -> Result<CatalogProvider> {
        self.upsert_manual_with_api_type(
            provider,
            model_id,
            base_url,
            api_key,
            ProviderApiType::default(),
        )
    }

    pub fn upsert_manual_with_api_type(
        &self,
        provider: &str,
        model_id: &str,
        base_url: &str,
        api_key: &str,
        api_type: ProviderApiType,
    ) -> Result<CatalogProvider> {
        self.upsert_manual_scoped(provider, model_id, Some((base_url, api_key, api_type)))
    }

    fn upsert_manual_scoped(
        &self,
        provider: &str,
        model_id: &str,
        source: Option<(&str, &str, ProviderApiType)>,
    ) -> Result<CatalogProvider> {
        let model_id = model_id.trim().to_string();
        if model_id.is_empty() {
            return Err(AppError::Config(
                "Manual model id must not be empty".to_string(),
            ));
        }
        self.mutate(|snapshot| {
            let now = now_rfc3339();
            let entry = snapshot
                .providers
                .entry(provider.to_string())
                .or_insert_with(|| CatalogProvider::empty(""));
            if let Some((base_url, api_key, api_type)) = source {
                bind_source_with_api_type(entry, base_url, api_key, api_type);
            }
            match entry
                .models
                .iter_mut()
                .find(|existing| existing.id == model_id)
            {
                Some(existing) => {
                    existing.last_seen_at = now.clone();
                    existing.source = ModelSource::Manual;
                }
                None => {
                    let (capabilities, confidence) = infer_capabilities(&model_id);
                    entry.models.push(CatalogModel {
                        id: model_id,
                        source: ModelSource::Manual,
                        capabilities,
                        confidence,
                        first_seen_at: now.clone(),
                        last_seen_at: now,
                    });
                }
            }
            entry.models.sort_by(|a, b| a.id.cmp(&b.id));
            Ok(entry.clone())
        })
    }

    pub fn remove_provider(&self, provider: &str) -> Result<()> {
        self.mutate(|snapshot| {
            snapshot.providers.remove(provider);
            Ok(())
        })
    }

    pub fn rename_provider(&self, old_name: &str, new_name: &str) -> Result<()> {
        if old_name == new_name {
            return Ok(());
        }
        self.mutate(|snapshot| {
            if let Some(mut entry) = snapshot.providers.remove(old_name) {
                entry.refresh_token.clear();
                snapshot.providers.insert(new_name.to_string(), entry);
            }
            Ok(())
        })
    }

    /// Whether a provider is due for a background refresh.
    pub fn needs_refresh(&self, provider: &str, ttl_secs: i64) -> bool {
        let Ok(snapshot) = self.snapshot.read() else {
            return true;
        };
        let Some(entry) = snapshot.providers.get(provider) else {
            return true;
        };
        entry.needs_refresh_at(chrono::Utc::now(), ttl_secs)
    }

    fn mutate<T>(&self, apply: impl FnOnce(&mut ModelCatalogSnapshot) -> Result<T>) -> Result<T> {
        self.ensure_available()?;
        let mut guard = self
            .snapshot
            .write()
            .map_err(|_| AppError::Other("Model catalog lock poisoned".into()))?;
        let mut draft = guard.clone();
        let outcome = apply(&mut draft)?;
        draft.version = CATALOG_VERSION;
        self.flush(&draft)?;
        *guard = draft;
        Ok(outcome)
    }

    fn ensure_available(&self) -> Result<()> {
        match self.unavailable_reason.as_deref() {
            Some(reason) => Err(AppError::Config(format!(
                "Model catalog is unavailable: {reason}"
            ))),
            None => Ok(()),
        }
    }

    fn flush(&self, snapshot: &ModelCatalogSnapshot) -> Result<()> {
        let Some(path) = self.path.as_ref() else {
            return Ok(());
        };
        let payload = serde_json::to_vec_pretty(snapshot).map_err(|error| {
            AppError::Config(format!("Failed to encode model catalog: {error}"))
        })?;
        // Never publish a file that open() would reject on the next startup.
        if payload.len() as u64 > MAX_CATALOG_BYTES {
            return Err(AppError::Config(
                "Model catalog exceeds the 4 MiB limit".into(),
            ));
        }
        let temp = path.with_extension("json.tmp");
        {
            let mut file = std::fs::File::create(&temp).map_err(|error| {
                AppError::Config(format!(
                    "Failed to create model catalog temp file {}: {error}",
                    temp.display()
                ))
            })?;
            file.write_all(&payload).map_err(|error| {
                AppError::Config(format!("Failed to write model catalog temp file: {error}"))
            })?;
            file.sync_all().map_err(|error| {
                AppError::Config(format!("Failed to sync model catalog temp file: {error}"))
            })?;
        }
        std::fs::rename(&temp, path).map_err(|error| {
            AppError::Config(format!(
                "Failed to replace model catalog {}: {error}",
                path.display()
            ))
        })
    }
}

/// A complete endpoint identity includes scheme, port and API path. Reject
/// credentials in URLs rather than reflecting them into catalog diagnostics.
pub fn normalize_model_endpoint(base_url: &str) -> Result<String> {
    let url = reqwest::Url::parse(base_url.trim()).map_err(|_| {
        AppError::Config("接口地址无效，请填写完整的 http:// 或 https:// 地址".into())
    })?;
    if !matches!(url.scheme(), "http" | "https")
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(AppError::Config(
            "接口地址只能包含 HTTP(S) 主机、端口和路径；密钥请填在密钥栏".into(),
        ));
    }
    Ok(url.as_str().trim_end_matches('/').to_string())
}

pub fn catalog_source_id(base_url: &str, api_key: &str) -> String {
    catalog_source_id_with_api_type(base_url, api_key, ProviderApiType::default())
}

pub fn catalog_source_id_with_api_type(
    base_url: &str,
    api_key: &str,
    api_type: ProviderApiType,
) -> String {
    let endpoint = normalize_model_endpoint(base_url).unwrap_or_default();
    let mut identity = format!("{endpoint}\n{}", api_key.trim());
    if api_type != ProviderApiType::OpenaiChat {
        identity.push_str(&format!("\n{}", api_type.as_str()));
    }
    format!("{:x}", Sha256::digest(identity.as_bytes()))
}

fn bind_source(entry: &mut CatalogProvider, base_url: &str, api_key: &str) {
    bind_source_with_api_type(entry, base_url, api_key, ProviderApiType::default());
}

fn bind_source_with_api_type(
    entry: &mut CatalogProvider,
    base_url: &str,
    api_key: &str,
    api_type: ProviderApiType,
) {
    let endpoint = normalize_model_endpoint(base_url).unwrap_or_default();
    let source_id = catalog_source_id_with_api_type(base_url, api_key, api_type);
    if entry.endpoint != endpoint || entry.source_id != source_id {
        *entry = CatalogProvider::empty(&host_of(&endpoint));
        entry.endpoint = endpoint;
        entry.source_id = source_id;
    }
}

fn apply_live(entry: &mut CatalogProvider, models: Vec<DiscoveredModel>) {
    let now = now_rfc3339();
    let previous = std::mem::take(&mut entry.models);
    entry.models = previous
        .iter()
        .filter(|m| m.source == ModelSource::Manual)
        .cloned()
        .collect();
    for discovered in models.into_iter().take(MAX_MODELS_PER_PROVIDER) {
        let id = discovered.id.trim().to_string();
        if id.is_empty() {
            continue;
        }
        let (capabilities, confidence) = if discovered.declared_capabilities.is_empty() {
            infer_capabilities(&id)
        } else {
            (
                normalize_declared(&discovered.declared_capabilities),
                CapabilityConfidence::Declared,
            )
        };
        let previous_model = previous.iter().find(|m| m.id == id);
        let first_seen_at = previous_model
            .map(|m| m.first_seen_at.clone())
            .unwrap_or_else(|| now.clone());
        // Live metadata can improve a manually added model without discarding
        // the user's choice to keep it if a later inventory omits the ID.
        let source = if previous_model.is_some_and(|m| m.source == ModelSource::Manual) {
            ModelSource::Manual
        } else {
            ModelSource::Live
        };
        entry.models.retain(|m| m.id != id);
        entry.models.push(CatalogModel {
            id,
            source,
            capabilities,
            confidence,
            first_seen_at,
            last_seen_at: now.clone(),
        });
    }
    entry.models.sort_by(|a, b| a.id.cmp(&b.id));
    entry.status = CatalogStatus::Ok;
    entry.fetched_at = Some(now);
    entry.last_failed_at = None;
    entry.last_error = None;
}

fn apply_failure(entry: &mut CatalogProvider, error: String) {
    entry.status = if entry.models.is_empty() {
        CatalogStatus::Error
    } else {
        CatalogStatus::Stale
    };
    entry.last_failed_at = Some(now_rfc3339());
    entry.last_error = Some(error);
}

/// Fetch `{base_url}/models` and normalize the response.
pub async fn fetch_provider_models(base_url: &str, api_key: &str) -> Result<Vec<DiscoveredModel>> {
    fetch_provider_models_with_api_type(base_url, api_key, ProviderApiType::default()).await
}

fn curated_vertex_ai_models() -> Result<Vec<DiscoveredModel>> {
    let curated = serde_json::json!({
        "data": [
            { "id": "gemini-2.5-pro", "capabilities": ["text", "vision"] },
            { "id": "gemini-2.5-flash", "capabilities": ["text", "vision"] },
            { "id": "gemini-2.5-flash-lite", "capabilities": ["text", "vision"] },
            { "id": "gemini-2.0-flash", "capabilities": ["text", "vision"] },
            { "id": "gemini-3-pro-preview", "capabilities": ["text", "vision"] },
            { "id": "gemini-3-flash-preview", "capabilities": ["text", "vision"] },
            { "id": "gemini-2.5-flash-image", "capabilities": ["image_generation", "vision"] },
            { "id": "imagen-3.0-generate-002", "capabilities": ["image_generation"] },
            { "id": "text-embedding-005", "capabilities": ["embedding"] }
        ]
    });
    parse_models_payload(&curated)
}

pub async fn fetch_provider_models_with_api_type(
    base_url: &str,
    api_key: &str,
    api_type: ProviderApiType,
) -> Result<Vec<DiscoveredModel>> {
    let trimmed = normalize_model_endpoint(base_url)?;
    let client = super::auxiliary_http::shared_no_redirect_client()?;

    if api_type == ProviderApiType::AzureOpenai {
        return Err(AppError::Unsupported(
            "Azure 模型路由使用部署名称，请在模型列表中手动添加部署名称".into(),
        ));
    }
    if api_type == ProviderApiType::ComfyUi {
        return Err(AppError::Unsupported(
            "ComfyUI 使用工作流 JSON 模板而非 /models 列表，请在「本幕插画工坊」导入并选择工作流".into(),
        ));
    }
    let endpoint = protocol::base(api_type, &trimmed);
    let url = format!(
        "{endpoint}/{}",
        if api_type == ProviderApiType::Ollama {
            "api/tags"
        } else {
            "models"
        }
    );
    let mut cursor = String::new();
    let mut models = Vec::new();
    let mut total_bytes = 0usize;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    for _ in 0..40 {
        let remaining = deadline.saturating_duration_since(std::time::Instant::now());
        if remaining.is_zero() {
            return Err(AppError::Api("模型列表刷新超时".into()));
        }
        let (mut request, _) =
            protocol::apply_auth(&client, api_type, client.get(&url).timeout(remaining), api_key)
                .await?;
        if matches!(api_type, ProviderApiType::Gemini | ProviderApiType::VertexAi) {
            request = request.query(&[("pageSize", "100")]);
            if !cursor.is_empty() {
                request = request.query(&[("pageToken", &cursor)]);
            }
        } else if api_type == ProviderApiType::Anthropic {
            request = request.query(&[("limit", "100")]);
            if !cursor.is_empty() {
                request = request.query(&[("after_id", &cursor)]);
            }
        }

        let mut response = request
            .send()
            .await
            .map_err(|error| AppError::Other(format!("Failed to send request: {error}")))?;
        if !response.status().is_success() {
            if api_type == ProviderApiType::VertexAi
                && matches!(response.status().as_u16(), 400 | 403 | 404)
            {
                // Vertex AI publisher/Express endpoints do not expose a public flat GET /models catalog.
                // Credentials have already been validated (including SA JWT exchange); return curated Gemini models.
                return curated_vertex_ai_models();
            }
            return Err(AppError::Other(format!(
                "模型列表请求失败：HTTP {}；{}",
                response.status(),
                match response.status().as_u16() {
                    401 | 403 => "请检查该接口对应的 API Key / OAuth 凭证和访问权限",
                    404 => "请检查 Base URL 的 API 路径（服务可能要求 /v1）",
                    429 => "请求过于频繁，请稍后重试",
                    300..=399 => "接口返回重定向，请直接填写目标 API 地址",
                    _ => "请检查提供商服务状态",
                }
            )));
        }
        if response
            .content_length()
            .is_some_and(|size| size > MAX_CATALOG_BYTES)
        {
            return Err(AppError::Other("模型列表响应超过 4 MiB 上限".into()));
        }
        let mut body = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|error| {
            AppError::Other(format!("Failed to read model catalog response: {error}"))
        })? {
            // Also enforce the limit when Content-Length is absent or inaccurate.
            if chunk.len() > MAX_CATALOG_BYTES as usize - total_bytes {
                return Err(AppError::Other("模型列表响应超过 4 MiB 上限".into()));
            }
            total_bytes += chunk.len();
            body.extend_from_slice(&chunk);
        }
        let data: Value = serde_json::from_slice(&body)
            .map_err(|error| AppError::Other(format!("Failed to parse JSON: {error}")))?;

        let normalized = match api_type {
            ProviderApiType::Gemini | ProviderApiType::VertexAi | ProviderApiType::Ollama => {
                let entries = data["models"]
                    .as_array()
                    .or_else(|| data["publisherModels"].as_array());
                let entries = match entries {
                    Some(arr) => arr,
                    None if api_type == ProviderApiType::VertexAi => {
                        return curated_vertex_ai_models();
                    }
                    None => return Err(AppError::Api("接口未返回 models 列表".into())),
                };
                if entries.iter().any(|entry| !entry.is_object()) {
                    return Err(AppError::Api("模型列表包含无效条目".into()));
                }
                serde_json::json!({"data": entries.iter().map(|entry| {
                let mut row = entry.clone();
                row["id"] = if matches!(api_type, ProviderApiType::Gemini | ProviderApiType::VertexAi) {
                    let raw_name = entry["name"].as_str().unwrap_or("");
                    let clean_id = raw_name
                        .rsplit("/models/")
                        .next()
                        .unwrap_or(raw_name)
                        .trim_start_matches("models/");
                    Value::String(clean_id.to_string())
                } else { entry["name"].clone() };
                if matches!(api_type, ProviderApiType::Gemini | ProviderApiType::VertexAi) {
                    let methods = entry["supportedGenerationMethods"].as_array();
                    let mut capabilities = vec![];
                    // Generation methods do not prove modalities; keep the existing name inference.
                    if methods.is_some_and(|a| a.iter().any(|m| m == "embedContent" || m == "batchEmbedContents")) { capabilities.push("embedding"); }
                    row["capabilities"] = serde_json::json!(capabilities);
                }
                row
            }).collect::<Vec<_>>()})
            }
            _ => data.clone(),
        };
        models.extend(parse_models_payload(&normalized)?);
        if models.len() > MAX_MODELS_PER_PROVIDER {
            return Err(AppError::Api("模型列表超过 2000 项上限".into()));
        }
        let next = if matches!(api_type, ProviderApiType::Gemini | ProviderApiType::VertexAi) {
            data["nextPageToken"].as_str().unwrap_or("")
        } else if api_type == ProviderApiType::Anthropic && data["has_more"] == true {
            data["last_id"]
                .as_str()
                .filter(|id| !id.is_empty())
                .ok_or_else(|| AppError::Api("模型分页响应缺少游标".into()))?
        } else if data["has_more"] == true {
            return Err(AppError::Other(
                "接口只返回了部分模型，当前尚不支持此分页协议".into(),
            ));
        } else {
            ""
        };
        if next.is_empty() {
            return Ok(models);
        }
        if cursor == next {
            return Err(AppError::Api("模型分页游标重复".into()));
        }
        cursor = next.to_string();
    }
    Err(AppError::Api("模型分页超过 40 页上限".into()))
}

fn parse_models_payload(data: &Value) -> Result<Vec<DiscoveredModel>> {
    if let Some(array) = data
        .get("data")
        .and_then(Value::as_array)
        .or_else(|| data.as_array())
    {
        if array.len() > MAX_MODELS_PER_PROVIDER {
            return Err(AppError::Other(format!(
                "模型列表超过 {MAX_MODELS_PER_PROVIDER} 项上限，无法保存完整目录"
            )));
        }
        // A partial parse is not a successful inventory: it would erase models
        // missing from that subset when apply_live replaces the old list.
        array.iter().map(discovered_from_value).collect()
    } else if data.get("id").is_some() {
        Ok(vec![discovered_from_value(data)?])
    } else {
        Err(AppError::Other(
            "接口未返回有效的模型列表，请检查 Base URL 和服务协议".into(),
        ))
    }
}

fn discovered_from_value(item: &Value) -> Result<DiscoveredModel> {
    let id = item
        .as_str()
        .or_else(|| item.get("id").and_then(Value::as_str))
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .ok_or_else(|| AppError::Other("模型列表包含无效条目：模型 ID 必须是非空字符串".into()))?;
    Ok(DiscoveredModel {
        id: id.to_string(),
        declared_capabilities: declared_capabilities(item),
    })
}

/// Providers sometimes advertise modality information next to the model id.
/// When present it is authoritative; otherwise the catalog infers.
fn declared_capabilities(item: &Value) -> Vec<String> {
    let mut declared = Vec::new();
    for key in ["capabilities", "capability", "modalities", "type", "task"] {
        let Some(value) = item.get(key) else {
            continue;
        };
        match value {
            Value::String(single) => declared.push(single.clone()),
            Value::Array(items) => {
                for entry in items {
                    if let Some(text) = entry.as_str() {
                        declared.push(text.to_string());
                    }
                }
            }
            _ => {}
        }
    }
    normalize_declared(&declared)
}

fn normalize_declared(values: &[String]) -> Vec<String> {
    let mut normalized: Vec<String> = values
        .iter()
        .filter_map(|value| canonical_capability(value))
        .collect();
    normalized.sort();
    normalized.dedup();
    normalized
}

fn canonical_capability(raw: &str) -> Option<String> {
    let value = raw.trim().to_ascii_lowercase();
    if value.is_empty() {
        return None;
    }
    let canonical = if value.starts_with("capability.") {
        value
    } else if value.contains("image_generation") || value.contains("text-to-image") || value.contains("text_to_image") {
        CAP_IMAGE_GENERATION.to_string()
    } else if value.contains("vision") || value.contains("image") || value.contains("multimodal") {
        CAP_VISION.to_string()
    } else if value.contains("speech_recognition")
        || value.contains("transcription")
        || value == "asr"
        || value.contains("audio_transcription")
    {
        CAP_ASR.to_string()
    } else if value.contains("speech_synthesis") || value.contains("tts") {
        CAP_TTS.to_string()
    } else if value.contains("embedding") {
        CAP_EMBEDDING.to_string()
    } else if value.contains("text") || value.contains("chat") || value.contains("completion") {
        CAP_TEXT_GENERATION.to_string()
    } else {
        return None;
    };
    Some(canonical)
}

/// Single capability rule table for model-id inference.
///
/// Ordered from most specific to least specific. A model matching nothing is
/// treated as a text/dialogue model rather than being hidden, so a brand new
/// release still shows up in every route list.
const CAPABILITY_RULES: &[(&str, &[&str])] = &[
    (
        CAP_IMAGE_GENERATION,
        &[
            "gpt-image",
            "dall-e",
            "flux",
            "sdxl",
            "stable-diffusion",
            "imagen",
            "image-generation",
            "flash-image",
            "pro-image",
            "qwen-image",
            "kontext",
            "seedream",
        ],
    ),
    (
        CAP_TTS,
        &[
            "tts",
            "speech-synthesis",
            "speech_synthesis",
            "cosyvoice",
            "sovits",
            "style-bert",
            "voice-clone",
        ],
    ),
    (
        CAP_ASR,
        &[
            "asr",
            "whisper",
            "transcribe",
            "speech-to-text",
            "sensevoice",
            "paraformer",
            "audio-transcription",
            "omni",
        ],
    ),
    (
        CAP_EMBEDDING,
        &["embed", "embedding", "bge-", "text-embedding"],
    ),
    (
        CAP_VISION,
        &[
            "vl",
            "vision",
            "visual",
            "multimodal",
            "omni",
            "llava",
            "pixtral",
            "internvl",
            "minicpm-v",
            "gemini",
            "gpt-4o",
            "gpt-4-turbo",
            "gpt-5",
            "glm-4v",
            "claude-3-5-sonnet",
            "claude-sonnet",
            "claude-opus",
            "qwen3.7-max",
            "qwen3.7-plus",
            "ernie-4.5-vl",
            "kimi-latest",
        ],
    ),
];

/// Infer capabilities from a model id. Returns `(capabilities, confidence)`.
pub fn infer_capabilities(model_id: &str) -> (Vec<String>, CapabilityConfidence) {
    let normalized = model_id.trim().to_ascii_lowercase();
    if normalized.is_empty() {
        return (Vec::new(), CapabilityConfidence::Unknown);
    }

    let mut capabilities: Vec<String> = Vec::new();
    for (capability, patterns) in CAPABILITY_RULES {
        if patterns.iter().any(|pattern| normalized.contains(pattern)) {
            capabilities.push((*capability).to_string());
        }
    }

    if capabilities.is_empty() {
        capabilities.push(CAP_TEXT_GENERATION.to_string());
        capabilities.push(CAP_DIALOGUE.to_string());
    } else if !capabilities
        .iter()
        .any(|capability| capability == CAP_EMBEDDING)
        && !capabilities.iter().any(|capability| capability == CAP_TTS || capability == CAP_IMAGE_GENERATION)
    {
        // Multimodal/omni models also answer text prompts.
        capabilities.push(CAP_DIALOGUE.to_string());
        capabilities.push(CAP_TEXT_GENERATION.to_string());
    }

    capabilities.sort();
    capabilities.dedup();
    (capabilities, CapabilityConfidence::Inferred)
}

fn host_of(base_url: &str) -> String {
    let trimmed = base_url.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let without_scheme = trimmed
        .split_once("://")
        .map(|(_, rest)| rest)
        .unwrap_or(trimmed);
    let authority = without_scheme
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default();
    let without_userinfo = authority
        .rsplit_once('@')
        .map(|(_, host)| host)
        .unwrap_or(authority);
    without_userinfo
        .split(':')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase()
}

fn now_rfc3339() -> String {
    chrono::Utc::now().to_rfc3339()
}

fn parse_rfc3339(value: &str) -> Option<chrono::DateTime<chrono::Utc>> {
    chrono::DateTime::parse_from_rfc3339(value)
        .ok()
        .map(|parsed| parsed.with_timezone(&chrono::Utc))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};

    async fn read_http_request(socket: &mut (impl AsyncRead + Unpin)) -> std::io::Result<Vec<u8>> {
        tokio::time::timeout(std::time::Duration::from_secs(2), async {
            let mut request = Vec::new();
            let mut buffer = [0; 1024];
            loop {
                let read = socket.read(&mut buffer).await?;
                if read == 0 {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::UnexpectedEof,
                        "incomplete HTTP request",
                    ));
                }
                request.extend_from_slice(&buffer[..read]);
                if request.len() > 16 * 1024 {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::InvalidData,
                        "HTTP test request exceeds header limit",
                    ));
                }
                if request.windows(4).any(|bytes| bytes == b"\r\n\r\n") {
                    return Ok(request);
                }
            }
        })
        .await
        .map_err(|_| {
            std::io::Error::new(std::io::ErrorKind::TimedOut, "HTTP test request timed out")
        })?
    }

    struct CatalogFile(PathBuf);

    impl CatalogFile {
        fn new() -> Self {
            Self(std::env::temp_dir().join(format!(
                "{}.json",
                crate::interface::new_protocol_id("catalog-quality")
            )))
        }
    }

    impl Drop for CatalogFile {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
            let _ = std::fs::remove_file(self.0.with_extension("json.tmp"));
        }
    }

    async fn serve_inventory(
        body: Vec<u8>,
        chunked: bool,
    ) -> (String, tokio::task::JoinHandle<()>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint = format!("http://{}", listener.local_addr().unwrap());
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let request = read_http_request(&mut socket).await.unwrap();
            assert!(request.starts_with(b"GET /models HTTP/1.1\r\n"));
            let framing = if chunked {
                "Transfer-Encoding: chunked".to_string()
            } else {
                format!("Content-Length: {}", body.len())
            };
            socket
                .write_all(
                    format!("HTTP/1.1 200 OK\r\n{framing}\r\nConnection: close\r\n\r\n").as_bytes(),
                )
                .await
                .unwrap();
            // Oversized responses may be rejected without draining the body.
            for part in body.chunks(16 * 1024) {
                if chunked
                    && socket
                        .write_all(format!("{:x}\r\n", part.len()).as_bytes())
                        .await
                        .is_err()
                {
                    return;
                }
                if socket.write_all(part).await.is_err() {
                    return;
                }
                if chunked && socket.write_all(b"\r\n").await.is_err() {
                    return;
                }
            }
            if chunked {
                let _ = socket.write_all(b"0\r\n\r\n").await;
            }
        });
        (endpoint, server)
    }

    #[tokio::test]
    async fn late_response_cannot_overwrite_new_source_or_restore_deleted_provider() {
        let catalog = std::sync::Arc::new(store());
        for delete in [false, true] {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let endpoint = format!("http://{}", listener.local_addr().unwrap());
            let (started_tx, started_rx) = tokio::sync::oneshot::channel();
            let (release_tx, release_rx) = tokio::sync::oneshot::channel();
            let server = tokio::spawn(async move {
                let (mut socket, _) = listener.accept().await.unwrap();
                read_http_request(&mut socket).await.unwrap();
                started_tx.send(()).unwrap();
                release_rx.await.unwrap();
                let body = r#"{"data":[{"id":"obsolete"}]}"#;
                socket.write_all(format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).as_bytes()).await.unwrap();
            });
            let store = catalog.clone();
            let pending = tokio::spawn(async move { store.refresh("P", &endpoint, "key").await });
            started_rx.await.unwrap();
            if delete {
                catalog.remove_provider("P").unwrap();
            } else {
                catalog
                    .refresh("P", "invalid-new-endpoint", "new-key")
                    .await
                    .unwrap();
            }
            let current = catalog.snapshot();
            release_tx.send(()).unwrap();
            assert!(pending.await.unwrap().is_err());
            server.await.unwrap();
            assert_eq!(catalog.snapshot(), current);
        }
    }

    fn store() -> ModelCatalogStore {
        ModelCatalogStore::in_memory()
    }

    #[test]
    fn presets_do_not_duplicate_live_entries() {
        let catalog = store();
        catalog
            .merge_live(
                "MainmodelAPI",
                "https://api.deepseek.com",
                vec![DiscoveredModel::new("deepseek-v4-flash")],
            )
            .unwrap();
        let entry = catalog
            .seed_presets(
                "MainmodelAPI",
                vec!["deepseek-v4-flash".into(), "deepseek-v4-pro".into()],
            )
            .unwrap();

        assert_eq!(entry.models.len(), 2);
        let live = entry
            .models
            .iter()
            .find(|model| model.id == "deepseek-v4-flash")
            .unwrap();
        assert_eq!(live.source, ModelSource::Live);
        let preset = entry
            .models
            .iter()
            .find(|model| model.id == "deepseek-v4-pro")
            .unwrap();
        assert_eq!(preset.source, ModelSource::Preset);
    }

    #[test]
    fn latest_failure_restarts_cooldown_and_source_changes_clear_it() {
        let catalog = store();
        let endpoint = "https://example.com";
        catalog.record_failure("P", endpoint, "offline").unwrap();
        catalog
            .mutate(|snapshot| {
                snapshot.providers.get_mut("P").unwrap().last_failed_at =
                    Some("2000-01-01T00:00:00Z".into());
                Ok(())
            })
            .unwrap();
        assert!(catalog.needs_refresh("P", DEFAULT_REFRESH_TTL_SECS));
        let retried = catalog
            .record_failure("P", endpoint, "still offline")
            .unwrap();
        assert!(!catalog.needs_refresh("P", DEFAULT_REFRESH_TTL_SECS));
        catalog.upsert_manual("P", "manual").unwrap();
        catalog.rename_provider("P", "Renamed").unwrap();
        assert!(catalog.needs_refresh("P", DEFAULT_REFRESH_TTL_SECS));
        assert!(!catalog.needs_refresh("Renamed", DEFAULT_REFRESH_TTL_SECS));
        assert_eq!(
            catalog.provider("Renamed").unwrap().last_failed_at,
            retried.last_failed_at,
        );
        let changed = catalog
            .upsert_manual_for_source("Renamed", "new-account", endpoint, "different-key")
            .unwrap();
        assert!(changed.last_failed_at.is_none());
        assert!(catalog.needs_refresh("Renamed", DEFAULT_REFRESH_TTL_SECS));
    }

}

#[cfg(test)]
mod image_capability_tests {
    use super::*;
    #[test]
    fn image_output_is_distinct_from_vision_input() {
        assert_eq!(canonical_capability("image_generation").as_deref(),Some(CAP_IMAGE_GENERATION));
        assert_eq!(canonical_capability("vision").as_deref(),Some(CAP_VISION));
        for model in ["gpt-image-1", "dall-e-3", "FLUX.1-schnell", "seedream-4"] {
            let (caps,_) = infer_capabilities(model);
            assert!(caps.iter().any(|cap| cap == CAP_IMAGE_GENERATION));
            assert!(!caps.iter().any(|cap| cap == CAP_VISION || cap == CAP_TEXT_GENERATION));
        }
    }

    #[tokio::test]
    async fn vertex_ai_catalog_falls_back_on_publisher_404_and_rejects_bad_sa_json() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buf = [0u8; 2048];
            let _ = socket.read(&mut buf).await;
            let _ = socket
                .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                .await;
        });

        let models = fetch_provider_models_with_api_type(
            &url,
            "AQ.test-express-key",
            ProviderApiType::VertexAi,
        )
        .await
        .unwrap();
        server.await.unwrap();
        assert!(models.iter().any(|m| m.id == "gemini-2.5-pro"));
        assert!(models.iter().any(|m| m.id == "text-embedding-005"));

        let err = fetch_provider_models_with_api_type(
            &url,
            "{\"bad\": true}",
            ProviderApiType::VertexAi,
        )
        .await
        .unwrap_err()
        .to_string();
        assert!(err.contains("Service Account JSON"), "{err}");
    }
}
