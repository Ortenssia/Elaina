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
        let token = crate::interface::new_protocol_id("model-refresh");
        self.mutate(|snapshot| {
            let entry = snapshot
                .providers
                .entry(provider.to_string())
                .or_insert_with(|| CatalogProvider::empty(""));
            bind_source_with_api_type(entry, base_url, api_key, api_type);
            entry.refresh_token = token.clone();
            Ok(())
        })?;
        let result = fetch_provider_models_with_api_type(base_url, api_key, api_type).await;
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

pub async fn fetch_provider_models_with_api_type(
    base_url: &str,
    api_key: &str,
    api_type: ProviderApiType,
) -> Result<Vec<DiscoveredModel>> {
    let trimmed = normalize_model_endpoint(base_url)?;
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(std::time::Duration::from_secs(10))
        .build()
        .map_err(|error| AppError::Other(format!("Failed to build HTTP client: {error}")))?;

    if api_type == ProviderApiType::AzureOpenai {
        return Err(AppError::Unsupported(
            "Azure 模型路由使用部署名称，请在模型列表中手动添加部署名称".into(),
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
        let mut request =
            protocol::authenticate(api_type, client.get(&url).timeout(remaining), api_key);
        if api_type == ProviderApiType::Gemini {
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
            return Err(AppError::Other(format!(
                "模型列表请求失败：HTTP {}；{}",
                response.status(),
                match response.status().as_u16() {
                    401 | 403 => "请检查该接口对应的 API Key 和访问权限",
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
            ProviderApiType::Gemini | ProviderApiType::Ollama => {
                let entries = data["models"]
                    .as_array()
                    .ok_or_else(|| AppError::Api("接口未返回 models 列表".into()))?;
                if entries.iter().any(|entry| !entry.is_object()) {
                    return Err(AppError::Api("模型列表包含无效条目".into()));
                }
                serde_json::json!({"data": entries.iter().map(|entry| {
                let mut row = entry.clone();
                row["id"] = if api_type == ProviderApiType::Gemini {
                    Value::String(entry["name"].as_str().unwrap_or("").trim_start_matches("models/").to_string())
                } else { entry["name"].clone() };
                if api_type == ProviderApiType::Gemini {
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
        let next = if api_type == ProviderApiType::Gemini {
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
        && !capabilities.iter().any(|capability| capability == CAP_TTS)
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

    #[test]
    fn oversized_write_preserves_readable_catalog_and_memory_snapshot() {
        let file = CatalogFile::new();
        let catalog = ModelCatalogStore::open(&file.0).unwrap();
        catalog.upsert_manual("P", "known").unwrap();
        let before = catalog.snapshot();
        let bytes = std::fs::read(&file.0).unwrap();
        assert!(catalog
            .upsert_manual("P", &"x".repeat(MAX_CATALOG_BYTES as usize))
            .is_err());
        assert_eq!(catalog.snapshot(), before);
        assert_eq!(std::fs::read(&file.0).unwrap(), bytes);
        assert_eq!(ModelCatalogStore::open(&file.0).unwrap().snapshot(), before);
        assert!(!file.0.with_extension("json.tmp").exists());
    }

    #[tokio::test]
    async fn invalid_http_inventory_preserves_last_good_disk_and_memory_models() {
        for body in [
            serde_json::json!({"data": [{"id": " \t "}]}),
            serde_json::json!({"data": [{"id": "new"}, {}]}),
            serde_json::json!(["new", null]),
        ] {
            let (endpoint, server) =
                serve_inventory(serde_json::to_vec(&body).unwrap(), false).await;
            let file = CatalogFile::new();
            let catalog = ModelCatalogStore::open(&file.0).unwrap();
            let before = catalog
                .merge_live("P", &endpoint, vec![DiscoveredModel::new("known")])
                .unwrap();
            let after = catalog.refresh("P", &endpoint, "").await.unwrap();
            server.await.unwrap();
            assert_eq!(after.status, CatalogStatus::Stale, "payload: {body}");
            assert_eq!(after.models, before.models);
            assert_eq!(after.fetched_at, before.fetched_at);
            assert!(after.last_error.is_some());
            let reopened = ModelCatalogStore::open(&file.0)
                .unwrap()
                .provider("P")
                .unwrap();
            assert_eq!(reopened.status, CatalogStatus::Stale);
            assert_eq!(reopened.models, before.models);
        }
    }

    #[tokio::test]
    async fn http_body_size_limit_covers_content_length_and_chunked_responses() {
        for chunked in [false, true] {
            for size in [MAX_CATALOG_BYTES as usize, MAX_CATALOG_BYTES as usize + 1] {
                let mut body = br#"{"data":[{"id":"bounded"}]}"#.to_vec();
                body.resize(size, b' ');
                let (endpoint, server) = serve_inventory(body, chunked).await;
                let result = fetch_provider_models(&endpoint, "").await;
                server.await.unwrap();
                if size == MAX_CATALOG_BYTES as usize {
                    assert_eq!(result.unwrap(), vec![DiscoveredModel::new("bounded")]);
                } else {
                    assert!(
                        result.is_err(),
                        "oversized body accepted; chunked={chunked}"
                    );
                }
            }
        }
    }

    #[tokio::test]
    async fn excessive_http_model_count_preserves_last_good_inventory() {
        for count in [MAX_MODELS_PER_PROVIDER, MAX_MODELS_PER_PROVIDER + 1] {
            let rows = (0..count)
                .map(|index| serde_json::json!({"id": format!("m-{index}")}))
                .collect::<Vec<_>>();
            let (endpoint, server) = serve_inventory(
                serde_json::to_vec(&serde_json::json!({"data": rows})).unwrap(),
                false,
            )
            .await;
            let catalog = store();
            let before = catalog
                .merge_live("P", &endpoint, vec![DiscoveredModel::new("known")])
                .unwrap();
            let after = catalog.refresh("P", &endpoint, "").await.unwrap();
            server.await.unwrap();
            if count == MAX_MODELS_PER_PROVIDER {
                assert_eq!(after.status, CatalogStatus::Ok);
                assert_eq!(after.models.len(), count);
            } else {
                assert_eq!(after.status, CatalogStatus::Stale);
                assert_eq!(after.models, before.models);
            }
        }
    }

    #[tokio::test]
    async fn http_request_fixture_handles_fragmented_headers_and_premature_eof() {
        let (mut client, mut server) = tokio::io::duplex(8);
        let reader = tokio::spawn(async move { read_http_request(&mut server).await.unwrap() });
        for part in [
            b"GET /models HTTP/1.1\r".as_slice(),
            b"\nHost: localhost\r\n",
            b"\r",
            b"\n",
        ] {
            client.write_all(part).await.unwrap();
        }
        assert_eq!(
            reader.await.unwrap(),
            b"GET /models HTTP/1.1\r\nHost: localhost\r\n\r\n"
        );
        let error = read_http_request(&mut b"GET /models HTTP/1.1\r\n".as_slice())
            .await
            .unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::UnexpectedEof);
    }

    #[test]
    fn switching_source_discards_all_previous_models_and_failure_fallback() {
        let catalog = store();
        let old = "http://localhost:10001/v1";
        catalog
            .merge_live("MultimodelAPI", old, vec![DiscoveredModel::new("qwen-old")])
            .unwrap();
        catalog
            .upsert_manual("MultimodelAPI", "manual-old")
            .unwrap();
        for changed in [
            "http://localhost:10002/v1",
            "http://localhost:10001/v2",
            "https://api.deepseek.com",
        ] {
            let entry = catalog
                .record_failure("MultimodelAPI", changed, "401")
                .unwrap();
            assert_eq!(entry.status, CatalogStatus::Error);
            assert!(entry.models.is_empty());
            assert!(entry.fetched_at.is_none());
        }
        let entry = catalog
            .merge_live(
                "MultimodelAPI",
                "https://api.deepseek.com",
                vec![DiscoveredModel::new("deepseek-current")],
            )
            .unwrap();
        assert_eq!(entry.models.len(), 1);
        assert_eq!(entry.models[0].id, "deepseek-current");
    }

    #[test]
    fn successful_refresh_replaces_inventory_but_preserves_same_source_manual_entries() {
        let catalog = store();
        let endpoint = "https://api.deepseek.com";
        catalog
            .merge_live("P", endpoint, vec![DiscoveredModel::new("removed")])
            .unwrap();
        catalog.seed_presets("P", vec!["preset".into()]).unwrap();
        catalog.upsert_manual("P", "manual").unwrap();
        let entry = catalog
            .merge_live(
                "P",
                endpoint,
                vec![DiscoveredModel::new("new"), DiscoveredModel::new("new")],
            )
            .unwrap();
        assert_eq!(
            entry
                .models
                .iter()
                .map(|m| m.id.as_str())
                .collect::<Vec<_>>(),
            vec!["manual", "new"]
        );
    }

    #[test]
    fn source_identity_normalizes_urls_and_isolates_credentials() {
        assert_eq!(
            normalize_model_endpoint(" HTTPS://API.DEEPSEEK.COM:443/ ").unwrap(),
            "https://api.deepseek.com"
        );
        assert_eq!(
            catalog_source_id("https://api.deepseek.com/", " key "),
            catalog_source_id("https://api.deepseek.com", "key")
        );
        assert_ne!(
            catalog_source_id("https://api.deepseek.com", "key"),
            catalog_source_id("https://api.deepseek.com", "other")
        );
        assert!(normalize_model_endpoint("https://user:secret@example.com").is_err());
        assert!(normalize_model_endpoint("https://example.com?key=secret").is_err());
        let mut legacy = CatalogProvider::empty("api.deepseek.com");
        legacy.models.push(CatalogModel {
            id: "legacy".into(),
            source: ModelSource::Preset,
            capabilities: vec![],
            confidence: CapabilityConfidence::Unknown,
            first_seen_at: String::new(),
            last_seen_at: String::new(),
        });
        bind_source(&mut legacy, "https://api.deepseek.com", "key");
        assert!(legacy.models.is_empty());
        apply_live(&mut legacy, vec![DiscoveredModel::new("account-model")]);
        bind_source(&mut legacy, "https://api.deepseek.com", "other");
        apply_failure(&mut legacy, "401".into());
        assert!(legacy.models.is_empty());
        assert_eq!(legacy.status, CatalogStatus::Error);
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
    fn live_merge_records_models_and_status() {
        let catalog = store();
        let entry = catalog
            .merge_live(
                "MultimodelAPI",
                "https://dashscope.aliyuncs.com/compatible-mode/v1",
                vec![
                    DiscoveredModel::new("qwen3.7-max-2026-06-08"),
                    DiscoveredModel::new("qwen3-asr-flash"),
                ],
            )
            .unwrap();

        assert_eq!(entry.status, CatalogStatus::Ok);
        assert_eq!(entry.host, "dashscope.aliyuncs.com");
        assert_eq!(entry.models.len(), 2);
        assert!(entry.fetched_at.is_some());
    }

    #[test]
    fn failed_refresh_keeps_last_known_good_models() {
        let catalog = store();
        catalog
            .merge_live(
                "MainmodelAPI",
                "https://api.deepseek.com",
                vec![DiscoveredModel::new("deepseek-v4-flash")],
            )
            .unwrap();

        let old_success = (chrono::Utc::now() - chrono::Duration::days(2)).to_rfc3339();
        catalog
            .mutate(|snapshot| {
                snapshot
                    .providers
                    .get_mut("MainmodelAPI")
                    .unwrap()
                    .fetched_at = Some(old_success.clone());
                Ok(())
            })
            .unwrap();

        let entry = catalog
            .record_failure(
                "MainmodelAPI",
                "https://api.deepseek.com",
                "401 unauthorized",
            )
            .unwrap();

        assert_eq!(entry.status, CatalogStatus::Stale);
        assert_eq!(entry.models.len(), 1);
        assert_eq!(entry.models[0].id, "deepseek-v4-flash");
        assert_eq!(entry.last_error.as_deref(), Some("401 unauthorized"));
        assert_eq!(entry.fetched_at.as_deref(), Some(old_success.as_str()));
        assert!(!catalog.needs_refresh("MainmodelAPI", DEFAULT_REFRESH_TTL_SECS));
    }

    #[test]
    fn failed_first_refresh_reports_error_without_models() {
        let catalog = store();
        let entry = catalog
            .record_failure(
                "CustomAPI",
                "http://127.0.0.1:1234/v1",
                "connection refused",
            )
            .unwrap();
        assert_eq!(entry.status, CatalogStatus::Error);
        assert!(entry.models.is_empty());
        assert!(entry.fetched_at.is_none());
        assert!(!catalog.needs_refresh("CustomAPI", DEFAULT_REFRESH_TTL_SECS));
    }

    #[test]
    fn failed_refresh_cooldown_survives_restart() {
        let file = CatalogFile::new();
        {
            let catalog = ModelCatalogStore::open(&file.0).unwrap();
            catalog
                .record_failure("P", "https://example.com", "connection refused")
                .unwrap();
        }
        let reopened = ModelCatalogStore::open(&file.0).unwrap();
        assert_eq!(reopened.provider("P").unwrap().status, CatalogStatus::Error);
        assert!(!reopened.needs_refresh("P", DEFAULT_REFRESH_TTL_SECS));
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
    fn manual_entry_is_recorded_once() {
        let catalog = store();
        catalog
            .upsert_manual("CustomAPI", "my-local-model")
            .unwrap();
        let entry = catalog
            .upsert_manual("CustomAPI", "my-local-model")
            .unwrap();
        assert_eq!(entry.models.len(), 1);
        assert_eq!(entry.models[0].source, ModelSource::Manual);
    }

    #[test]
    fn manual_model_survives_live_discovery_and_omission_after_restart() {
        let file = CatalogFile::new();
        let catalog = ModelCatalogStore::open(&file.0).unwrap();
        let endpoint = "https://example.com";
        let manual = catalog
            .upsert_manual_for_source("P", "custom-model", endpoint, "")
            .unwrap()
            .models
            .remove(0);
        let discovered = catalog
            .merge_live(
                "P",
                endpoint,
                vec![
                    DiscoveredModel {
                        id: manual.id.clone(),
                        declared_capabilities: vec!["vision".into()],
                    },
                    DiscoveredModel::new("live-only"),
                ],
            )
            .unwrap();
        let observed = discovered
            .models
            .iter()
            .find(|m| m.id == manual.id)
            .unwrap();
        assert_eq!(observed.first_seen_at, manual.first_seen_at);
        assert_eq!(observed.confidence, CapabilityConfidence::Declared);
        assert!(observed.capabilities.contains(&CAP_VISION.to_string()));
        drop(catalog);

        let reopened = ModelCatalogStore::open(&file.0).unwrap();
        let omitted = reopened.merge_live("P", endpoint, Vec::new()).unwrap();
        assert_eq!(omitted.models, vec![observed.clone()]);
        assert_eq!(omitted.models[0].source, ModelSource::Manual);
        let saved = ModelCatalogStore::open(&file.0).unwrap();
        assert_eq!(saved.provider("P").unwrap().models, omitted.models);
    }

    #[test]
    fn manual_registration_of_live_model_preserves_metadata_and_retention() {
        let catalog = store();
        let endpoint = "https://example.com";
        let live = catalog
            .merge_live(
                "P",
                endpoint,
                vec![DiscoveredModel {
                    id: "custom-model".into(),
                    declared_capabilities: vec!["vision".into()],
                }],
            )
            .unwrap()
            .models
            .remove(0);
        let manual = catalog
            .upsert_manual_for_source("P", " custom-model ", endpoint, "")
            .unwrap();
        assert_eq!(manual.models.len(), 1);
        assert_eq!(manual.models[0].first_seen_at, live.first_seen_at);
        assert_eq!(manual.models[0].capabilities, live.capabilities);
        assert_eq!(manual.models[0].confidence, live.confidence);
        assert_eq!(manual.models[0].source, ModelSource::Manual);
        assert_eq!(
            catalog
                .merge_live("P", endpoint, Vec::new())
                .unwrap()
                .models,
            manual.models,
        );
    }

    #[tokio::test]
    async fn manual_addition_during_http_refresh_survives_restart_and_next_refresh() {
        tokio::time::timeout(std::time::Duration::from_secs(10), async {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let endpoint = format!("http://{}", listener.local_addr().unwrap());
            let (started_tx, started_rx) = tokio::sync::oneshot::channel();
            let (release_tx, release_rx) = tokio::sync::oneshot::channel();
            let server = tokio::spawn(async move {
                let mut first_request = Some((started_tx, release_rx));
                for body in [
                    r#"{"data":[{"id":"manual"},{"id":"live-only"}]}"#,
                    r#"{"data":[]}"#,
                ] {
                    let (mut socket, _) = listener.accept().await.unwrap();
                    read_http_request(&mut socket).await.unwrap();
                    if let Some((started, release)) = first_request.take() {
                        started.send(()).unwrap();
                        release.await.unwrap();
                    }
                    let response = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len(),
                    );
                    socket.write_all(response.as_bytes()).await.unwrap();
                }
            });
            let file = CatalogFile::new();
            let catalog = std::sync::Arc::new(ModelCatalogStore::open(&file.0).unwrap());
            let pending_store = catalog.clone();
            let pending_endpoint = endpoint.clone();
            let pending =
                tokio::spawn(
                    async move { pending_store.refresh("P", &pending_endpoint, "key").await },
                );
            started_rx.await.unwrap();
            catalog
                .upsert_manual_for_source("P", "manual", &endpoint, "key")
                .unwrap();
            release_tx.send(()).unwrap();
            assert_eq!(pending.await.unwrap().unwrap().status, CatalogStatus::Ok);
            drop(catalog);

            let reopened = ModelCatalogStore::open(&file.0).unwrap();
            let refreshed = reopened.refresh("P", &endpoint, "key").await.unwrap();
            server.await.unwrap();
            assert_eq!(refreshed.status, CatalogStatus::Ok);
            assert_eq!(refreshed.models.len(), 1);
            assert_eq!(refreshed.models[0].id, "manual");
            assert_eq!(refreshed.models[0].source, ModelSource::Manual);
            let saved = ModelCatalogStore::open(&file.0).unwrap();
            assert_eq!(saved.provider("P").unwrap().models, refreshed.models);
        })
        .await
        .expect("manual registration and both HTTP refreshes must complete");
    }

    #[test]
    fn provider_rename_moves_catalog_entry() {
        let catalog = store();
        catalog
            .merge_live(
                "Old",
                "https://api.deepseek.com",
                vec![DiscoveredModel::new("deepseek-v4-flash")],
            )
            .unwrap();
        catalog.rename_provider("Old", "New").unwrap();
        assert!(catalog.provider("Old").is_none());
        assert!(catalog.provider("New").is_some());
    }

    #[test]
    fn remove_provider_drops_entry() {
        let catalog = store();
        catalog
            .merge_live(
                "Temp",
                "https://example.com",
                vec![DiscoveredModel::new("m")],
            )
            .unwrap();
        catalog.remove_provider("Temp").unwrap();
        assert!(catalog.provider("Temp").is_none());
    }

    #[test]
    fn unknown_capability_is_not_hidden() {
        let (capabilities, confidence) = infer_capabilities("brand-new-model-2030");
        assert_eq!(confidence, CapabilityConfidence::Inferred);
        assert!(capabilities.contains(&CAP_TEXT_GENERATION.to_string()));
    }

    #[test]
    fn vision_prefixes_cover_new_naming() {
        let (capabilities, _) = infer_capabilities("qwen3-vl-plus-2027-01-01");
        assert!(capabilities.contains(&CAP_VISION.to_string()));

        let (capabilities, _) = infer_capabilities("qwen3.5-omni-plus-2026-03-15");
        assert!(capabilities.contains(&CAP_VISION.to_string()));
        assert!(capabilities.contains(&CAP_ASR.to_string()));
        assert!(capabilities.contains(&CAP_DIALOGUE.to_string()));
    }

    #[test]
    fn declared_capabilities_win_over_inference() {
        let catalog = store();
        let entry = catalog
            .merge_live(
                "Provider",
                "https://example.com",
                vec![DiscoveredModel {
                    id: "text-only".into(),
                    declared_capabilities: vec!["vision".into()],
                }],
            )
            .unwrap();
        assert_eq!(entry.models[0].confidence, CapabilityConfidence::Declared);
        assert!(entry.models[0]
            .capabilities
            .contains(&CAP_VISION.to_string()));
    }

    #[test]
    fn stale_entry_becomes_due_after_retry_window() {
        let failed_at = parse_rfc3339("2026-09-24T01:02:03.123Z").unwrap();
        let mut entry = CatalogProvider::empty("example.com");
        entry.last_failed_at = Some(failed_at.to_rfc3339());
        for status in [CatalogStatus::Error, CatalogStatus::Stale] {
            entry.status = status;
            for fetched_at in [
                None,
                Some(failed_at.to_rfc3339()),
                Some((failed_at - chrono::Duration::days(2)).to_rfc3339()),
            ] {
                entry.fetched_at = fetched_at;
                for (elapsed_ms, due) in [(0, false), (599_999, false), (600_000, true)] {
                    assert_eq!(
                        entry.needs_refresh_at(
                            failed_at + chrono::Duration::milliseconds(elapsed_ms),
                            DEFAULT_REFRESH_TTL_SECS,
                        ),
                        due,
                        "{status:?}, fetched_at={:?}, elapsed_ms={elapsed_ms}",
                        entry.fetched_at,
                    );
                }
            }
        }
    }

    #[test]
    fn successful_refresh_clears_failure_and_restores_success_ttl() {
        let catalog = store();
        catalog
            .record_failure("P", "https://example.com", "offline")
            .unwrap();
        let entry = catalog
            .merge_live("P", "https://example.com", vec![DiscoveredModel::new("m")])
            .unwrap();
        assert!(entry.last_failed_at.is_none());
        assert!(entry.last_error.is_none());
        assert!(!catalog.needs_refresh("P", DEFAULT_REFRESH_TTL_SECS));
        assert!(catalog.needs_refresh("Missing", DEFAULT_REFRESH_TTL_SECS));
        let fetched_at = parse_rfc3339(entry.fetched_at.as_deref().unwrap()).unwrap();
        for (elapsed, due) in [
            (FAILED_REFRESH_RETRY_SECS, false),
            (DEFAULT_REFRESH_TTL_SECS - 1, false),
            (DEFAULT_REFRESH_TTL_SECS, true),
        ] {
            assert_eq!(
                entry.needs_refresh_at(
                    fetched_at + chrono::Duration::seconds(elapsed),
                    DEFAULT_REFRESH_TTL_SECS,
                ),
                due,
            );
        }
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

    #[test]
    fn legacy_failed_catalog_can_retry_then_persists_cooldown() {
        let file = CatalogFile::new();
        // Version-1 files written before failure timestamps remain readable.
        let legacy = serde_json::json!({
            "version": 1,
            "providers": {"P": {
                "host": "example.com", "endpoint": "https://example.com",
                "source_id": catalog_source_id("https://example.com", ""),
                "status": "stale", "fetched_at": now_rfc3339(),
                "last_error": "offline", "models": []
            }}
        });
        std::fs::write(&file.0, serde_json::to_vec(&legacy).unwrap()).unwrap();
        let catalog = ModelCatalogStore::open(&file.0).unwrap();
        let before = catalog.provider("P").unwrap();
        assert!(before.last_failed_at.is_none());
        assert!(catalog.needs_refresh("P", DEFAULT_REFRESH_TTL_SECS));
        let failed = catalog
            .record_failure("P", "https://example.com", "offline")
            .unwrap();
        assert_eq!(failed.fetched_at, before.fetched_at);
        assert!(failed.last_failed_at.is_some());
        drop(catalog);
        let reopened = ModelCatalogStore::open(&file.0).unwrap();
        assert_eq!(reopened.provider("P").unwrap(), failed);
        assert!(!reopened.needs_refresh("P", DEFAULT_REFRESH_TTL_SECS));
    }

    #[test]
    fn missing_invalid_or_future_timestamps_allow_refresh() {
        let now = parse_rfc3339("2026-09-24T01:02:03Z").unwrap();
        let mut entry = CatalogProvider::empty("example.com");
        for status in [
            CatalogStatus::Never,
            CatalogStatus::Ok,
            CatalogStatus::Error,
            CatalogStatus::Stale,
        ] {
            entry.status = status;
            for timestamp in [
                None,
                Some("invalid".into()),
                Some((now + chrono::Duration::milliseconds(1)).to_rfc3339()),
            ] {
                entry.fetched_at = timestamp.clone();
                entry.last_failed_at = timestamp;
                assert!(entry.needs_refresh_at(now, DEFAULT_REFRESH_TTL_SECS));
            }
        }
    }

    #[tokio::test]
    async fn explicit_http_refresh_bypasses_cooldown_and_persists_recovery() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint = format!("http://{}", listener.local_addr().unwrap());
        let server = tokio::spawn(async move {
            for (status, body) in [
                ("503 Service Unavailable", "offline"),
                ("200 OK", r#"{"data":[{"id":"recovered"}]}"#),
            ] {
                let (mut socket, _) = listener.accept().await.unwrap();
                read_http_request(&mut socket).await.unwrap();
                let response = format!(
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len(),
                );
                socket.write_all(response.as_bytes()).await.unwrap();
            }
        });
        let file = CatalogFile::new();
        let catalog = ModelCatalogStore::open(&file.0).unwrap();
        let failure = catalog.refresh("P", &endpoint, "key").await.unwrap();
        assert_eq!(failure.status, CatalogStatus::Error);
        assert!(failure.fetched_at.is_none());
        assert!(failure.last_failed_at.is_some());
        assert!(!catalog.needs_refresh("P", DEFAULT_REFRESH_TTL_SECS));
        drop(catalog);
        let reopened = ModelCatalogStore::open(&file.0).unwrap();
        assert!(!reopened.needs_refresh("P", DEFAULT_REFRESH_TTL_SECS));
        let recovered = reopened.refresh("P", &endpoint, "key").await.unwrap();
        tokio::time::timeout(std::time::Duration::from_secs(2), server)
            .await
            .expect("explicit refresh must issue the second HTTP request")
            .unwrap();
        assert_eq!(recovered.status, CatalogStatus::Ok);
        assert_eq!(recovered.models[0].id, "recovered");
        assert!(recovered.fetched_at.is_some());
        assert!(recovered.last_failed_at.is_none());
        assert!(recovered.last_error.is_none());
        let saved = ModelCatalogStore::open(&file.0).unwrap();
        assert!(saved.provider("P").unwrap().last_failed_at.is_none());
        assert!(!saved.needs_refresh("P", DEFAULT_REFRESH_TTL_SECS));
    }

    #[test]
    fn snapshot_round_trips_through_disk() {
        let unique = format!(
            "elaina_model_catalog_test_{}.json",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        let path = std::env::temp_dir().join(unique);
        {
            let catalog = ModelCatalogStore::open(&path).unwrap();
            catalog
                .merge_live(
                    "MultimodelAPI",
                    "https://dashscope.aliyuncs.com/compatible-mode/v1",
                    vec![DiscoveredModel::new("qwen3.7-max-2026-06-08")],
                )
                .unwrap();
        }
        let reopened = ModelCatalogStore::open(&path).unwrap();
        let entry = reopened.provider("MultimodelAPI").unwrap();
        assert_eq!(entry.models.len(), 1);
        assert_eq!(entry.status, CatalogStatus::Ok);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn host_extraction_handles_ports_and_paths() {
        assert_eq!(host_of("https://api.deepseek.com"), "api.deepseek.com");
        assert_eq!(host_of("http://127.0.0.1:1234/v1"), "127.0.0.1");
        assert_eq!(host_of("api.deepseek.com/"), "api.deepseek.com");
        assert_eq!(host_of(""), "");
    }

    #[test]
    fn payload_parser_accepts_openai_and_plain_shapes() {
        let openai = serde_json::json!({ "data": [{ "id": "a" }, { "id": "b" }] });
        assert_eq!(parse_models_payload(&openai).unwrap().len(), 2);

        let plain = serde_json::json!(["a", "b"]);
        assert_eq!(parse_models_payload(&plain).unwrap().len(), 2);

        let single = serde_json::json!({ "id": "a" });
        assert_eq!(parse_models_payload(&single).unwrap().len(), 1);

        let declared = serde_json::json!({
            "data": [{ "id": "m", "modalities": ["vision", "text"] }]
        });
        let parsed = parse_models_payload(&declared).unwrap();
        assert!(parsed[0]
            .declared_capabilities
            .contains(&CAP_VISION.to_string()));
    }

    /// Exercises the real HTTP path against a local mock endpoint: a newly
    /// released model id must reach the persisted catalog without the UI
    /// knowing anything about it in advance.
    #[tokio::test]
    async fn live_refresh_reaches_catalog_through_http() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            read_http_request(&mut socket).await.unwrap();
            let body = r#"{"data":[{"id":"qwen4-vl-max-2030-01-01"},{"id":"deepseek-v5-flash"}]}"#;
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            socket.write_all(response.as_bytes()).await.unwrap();
            socket.flush().await.unwrap();
        });

        let base_url = format!("http://127.0.0.1:{}/v1", addr.port());
        let discovered = fetch_provider_models(&base_url, "test-key").await.unwrap();
        server.await.unwrap();

        let catalog = ModelCatalogStore::in_memory();
        let entry = catalog
            .merge_live("MockProvider", &base_url, discovered)
            .unwrap();

        assert_eq!(entry.status, CatalogStatus::Ok);
        assert_eq!(entry.host, "127.0.0.1");
        assert!(entry
            .models
            .iter()
            .any(|model| model.id == "qwen4-vl-max-2030-01-01"));

        let unknown_release = entry
            .models
            .iter()
            .find(|model| model.id == "qwen4-vl-max-2030-01-01")
            .unwrap();
        assert_eq!(unknown_release.source, ModelSource::Live);
        assert!(unknown_release
            .capabilities
            .contains(&CAP_VISION.to_string()));

        let text_model = entry
            .models
            .iter()
            .find(|model| model.id == "deepseek-v5-flash")
            .unwrap();
        assert!(text_model
            .capabilities
            .contains(&CAP_TEXT_GENERATION.to_string()));
        assert!(!text_model.capabilities.contains(&CAP_VISION.to_string()));
    }

    #[tokio::test]
    async fn successful_empty_http_inventory_clears_advertised_models() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint = format!("http://{}", listener.local_addr().unwrap());
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            read_http_request(&mut socket).await.unwrap();
            let body = r#"{"data":[]}"#;
            socket
                .write_all(
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    )
                    .as_bytes(),
                )
                .await
                .unwrap();
        });
        let catalog = store();
        catalog
            .merge_live("P", &endpoint, vec![DiscoveredModel::new("old")])
            .unwrap();
        let entry = catalog.refresh("P", &endpoint, "").await.unwrap();
        server.await.unwrap();
        assert_eq!(entry.status, CatalogStatus::Ok);
        assert!(entry.models.is_empty());
    }

    #[tokio::test]
    async fn http_error_is_reported_not_swallowed() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            read_http_request(&mut socket).await.unwrap();
            let response =
                "HTTP/1.1 401 Unauthorized\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
            socket.write_all(response.as_bytes()).await.unwrap();
            socket.flush().await.unwrap();
        });

        let base_url = format!("http://127.0.0.1:{}/v1", addr.port());
        let error = fetch_provider_models(&base_url, "bad-key")
            .await
            .unwrap_err();
        server.await.unwrap();
        assert!(error.to_string().contains("401"));
    }
}
