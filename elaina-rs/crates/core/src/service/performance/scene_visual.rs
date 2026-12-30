//! Async Scene Background & Event CG cache service wrapping `infra/providers/image_generation.rs`.
//!
//! Design invariants:
//! - Never blocks text/portrait/voice beats if no image provider is configured (`Degraded`).
//! - Cache hit returns local disk path immediately with zero network requests.
//! - Concurrent requests for the same `SceneCacheKey` are deduplicated.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use chrono::Utc;
use tokio::sync::watch;

use crate::domain::stage::{SceneCacheEntry, SceneCacheKey, SceneCacheManifest, SceneVisualKind};
use crate::infra::loader::config::RuntimeConfig;
use crate::infra::loader::settei::{ElainaSetteiCompiler, SetteiRenderMode};
use crate::infra::providers::image_generation::{
    generate_with_references, DrawingOptions, DrawingRoute, ReferenceImageInput,
};
use crate::{AppError, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SceneVisualStatus {
    CacheHit,
    Generated,
    DegradedUnconfigured,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SceneVisualResolution {
    pub status: SceneVisualStatus,
    pub cache_key: String,
    pub image_path: Option<PathBuf>,
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct SceneGenerationParams {
    pub route_override: Option<DrawingRoute>,
    pub use_elaina_settei: bool,
    pub force_regenerate: bool,
    pub extra_references: Vec<ReferenceImageInput>,
}

pub struct SceneVisualService {
    runtime_root: PathBuf,
    cache_dir: PathBuf,
    manifest_lock: Mutex<()>,
    in_flight: Mutex<HashMap<String, watch::Sender<bool>>>,
}

struct InFlightGuard<'a> {
    in_flight: &'a Mutex<HashMap<String, watch::Sender<bool>>>,
    flight_key: String,
}

impl Drop for InFlightGuard<'_> {
    fn drop(&mut self) {
        if let Some(tx) = self
            .in_flight
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&self.flight_key)
        {
            let _ = tx.send(true);
        }
    }
}

impl SceneVisualService {
    pub fn new(runtime_root: &Path) -> Self {
        Self {
            runtime_root: runtime_root.to_path_buf(),
            cache_dir: runtime_root.join("Data").join("Theater").join("SceneCache"),
            manifest_lock: Mutex::new(()),
            in_flight: Mutex::new(HashMap::new()),
        }
    }

    pub fn cache_dir(&self) -> &Path {
        &self.cache_dir
    }

    /// Synchronous cache lookup for instant rendering without touching network.
    pub fn lookup_cached(&self, key: &SceneCacheKey) -> Option<PathBuf> {
        let digest = key.digest();
        let _guard = self.manifest_lock.lock().unwrap_or_else(|e| e.into_inner());
        let manifest = self.read_manifest_unlocked();
        let entry = manifest.entries.get(&digest)?;
        let path = self.cache_dir.join(&entry.file_name);
        path.is_file().then_some(path)
    }

    /// Resolve a scene background or event CG:
    /// 1. Return immediately on local cache hit.
    /// 2. Deduplicate concurrent misses for the same key.
    /// 3. Degrade gracefully if `config.image_primary` is unconfigured.
    /// 4. Otherwise generate via `image_generation`, persist to disk, and update manifest.
    pub async fn resolve_or_generate(
        &self,
        config: &RuntimeConfig,
        key: &SceneCacheKey,
        prompt: &str,
        options: &DrawingOptions,
    ) -> Result<SceneVisualResolution> {
        self.resolve_or_generate_with_params(
            config,
            key,
            prompt,
            options,
            &SceneGenerationParams {
                use_elaina_settei: true,
                ..Default::default()
            },
        )
        .await
    }

    /// Extended scene/CG generation supporting per-session route override,
    /// opt-out of Elaina settei (for external Chara Cards), extra reference images,
    /// and forced regeneration (`重绘`) with cache-busting filenames.
    pub async fn resolve_or_generate_with_params(
        &self,
        config: &RuntimeConfig,
        key: &SceneCacheKey,
        prompt: &str,
        options: &DrawingOptions,
        params: &SceneGenerationParams,
    ) -> Result<SceneVisualResolution> {
        let digest = key.digest();
        if !params.force_regenerate {
            if let Some(path) = self.lookup_cached(key) {
                return Ok(SceneVisualResolution {
                    status: SceneVisualStatus::CacheHit,
                    cache_key: digest,
                    image_path: Some(path),
                    detail: None,
                });
            }
        }

        let effective_route = params
            .route_override
            .clone()
            .filter(|r| !r.provider.trim().is_empty() && !r.model.trim().is_empty())
            .or_else(|| {
                config.image_primary.is_enabled().then(|| DrawingRoute {
                    provider: config.image_primary.provider.clone(),
                    model: config.image_primary.model.clone(),
                })
            });

        let Some(route) = effective_route else {
            return Ok(SceneVisualResolution {
                status: SceneVisualStatus::DegradedUnconfigured,
                cache_key: digest,
                image_path: None,
                detail: Some("未配置绘图模型，请在插画工坊或魔力回路中选择图片生成模型".into()),
            });
        };

        // Deduplicate concurrent generation for identical scene keys (bypassed on explicit redraw).
        let flight_key = if params.force_regenerate {
            format!("{digest}#regen_{}", Utc::now().timestamp_millis())
        } else {
            digest.clone()
        };
        let waiter = {
            let mut map = self.in_flight.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(existing) = map.get(&flight_key) {
                // Subscribe while still holding `in_flight` so a leader completing right after
                // unlock cannot cause a missed wakeup.
                Some(existing.subscribe())
            } else {
                let (tx, _rx) = watch::channel(false);
                map.insert(flight_key.clone(), tx);
                None
            }
        };

        if let Some(mut rx) = waiter {
            let _ = rx.wait_for(|done| *done).await;
            if let Some(path) = self.lookup_cached(key) {
                return Ok(SceneVisualResolution {
                    status: SceneVisualStatus::CacheHit,
                    cache_key: digest,
                    image_path: Some(path),
                    detail: None,
                });
            }
            return Err(AppError::Other(
                "Concurrent scene image generation did not produce a cached asset".into(),
            ));
        }

        // RAII guard guarantees `in_flight` cleanup and waiter wakeup even on async cancellation.
        let _flight_guard = InFlightGuard {
            in_flight: &self.in_flight,
            flight_key,
        };

        self.generate_and_store(config, &route, key, &digest, prompt, options, params)
            .await
    }

    async fn generate_and_store(
        &self,
        config: &RuntimeConfig,
        route: &DrawingRoute,
        key: &SceneCacheKey,
        digest: &str,
        prompt: &str,
        options: &DrawingOptions,
        params: &SceneGenerationParams,
    ) -> Result<SceneVisualResolution> {
        let compiled = if params.use_elaina_settei {
            ElainaSetteiCompiler::try_load_from_root(&self.runtime_root)?.map(|compiler| {
                let lighting =
                    ElainaSetteiCompiler::infer_lighting(Some(key.lighting.as_str()), prompt);
                match key.kind {
                    SceneVisualKind::Background => {
                        compiler.compile_empty_backdrop(prompt.trim(), lighting)
                    }
                    SceneVisualKind::EventCg => {
                        compiler.compile_elaina_scene(None, SetteiRenderMode::EventCg, prompt.trim())
                    }
                }
            })
        } else {
            None
        };
        let (effective_prompt, references): (&str, &[ReferenceImageInput]) = match compiled.as_ref()
        {
            Some(spec) => (spec.compiled_prompt.as_str(), spec.references.as_slice()),
            None => (prompt.trim(), params.extra_references.as_slice()),
        };
        let generated =
            generate_with_references(config, route, options, effective_prompt, references).await?;
        std::fs::create_dir_all(&self.cache_dir)?;

        let file_name = if params.force_regenerate {
            format!(
                "{digest}_{}.{}",
                Utc::now().timestamp_millis(),
                generated.extension
            )
        } else {
            format!("{digest}.{}", generated.extension)
        };
        let file_path = self.cache_dir.join(&file_name);
        let tmp_path = self.cache_dir.join(format!("{file_name}.tmp"));
        std::fs::write(&tmp_path, &generated.bytes)?;
        std::fs::rename(&tmp_path, &file_path)?;

        {
            let _guard = self.manifest_lock.lock().unwrap_or_else(|e| e.into_inner());
            let mut manifest = self.read_manifest_unlocked();
            manifest.entries.insert(
                digest.to_string(),
                SceneCacheEntry {
                    key: digest.to_string(),
                    kind: key.kind,
                    scene_tag: key.scene_tag.clone(),
                    lighting: key.lighting.clone(),
                    prompt: prompt.trim().to_string(),
                    file_name,
                    created_at: Utc::now().to_rfc3339(),
                },
            );
            self.write_manifest_unlocked(&manifest)?;
        }

        Ok(SceneVisualResolution {
            status: SceneVisualStatus::Generated,
            cache_key: digest.to_string(),
            image_path: Some(file_path),
            detail: None,
        })
    }

    fn manifest_path(&self) -> PathBuf {
        self.cache_dir.join("manifest.json")
    }

    fn read_manifest_unlocked(&self) -> SceneCacheManifest {
        let path = self.manifest_path();
        std::fs::read_to_string(&path)
            .ok()
            .and_then(|raw| serde_json::from_str::<SceneCacheManifest>(&raw).ok())
            .unwrap_or_else(SceneCacheManifest::new)
    }

    fn write_manifest_unlocked(&self, manifest: &SceneCacheManifest) -> Result<()> {
        let path = self.manifest_path();
        let tmp = self.cache_dir.join("manifest.json.tmp");
        let bytes = serde_json::to_vec_pretty(manifest)?;
        std::fs::write(&tmp, bytes)?;
        std::fs::rename(&tmp, &path)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::stage::SceneVisualKind;
    use crate::infra::loader::config::ProviderConfig;
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    };
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[tokio::test]
    async fn degrades_gracefully_when_image_provider_is_unconfigured() {
        let root = std::env::temp_dir().join(format!(
            "elaina_scene_cache_degraded_{}",
            crate::interface::new_protocol_id("t")
        ));
        let service = SceneVisualService::new(&root);
        let key = SceneCacheKey::new(SceneVisualKind::Background, "harbor_dusk", None, None);
        let res = service
            .resolve_or_generate(
                &RuntimeConfig::default(),
                &key,
                "harbor at dusk, anime visual novel background",
                &DrawingOptions::default(),
            )
            .await
            .unwrap();
        assert_eq!(res.status, SceneVisualStatus::DegradedUnconfigured);
        assert!(res.image_path.is_none());
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn generates_once_then_serves_local_cache_hit_without_second_http_call() {
        let calls = Arc::new(AtomicUsize::new(0));
        let counter = calls.clone();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                let mut req = Vec::new();
                loop {
                    let mut buf = [0u8; 4096];
                    let n = stream.read(&mut buf).await.unwrap();
                    if n == 0 {
                        break;
                    }
                    req.extend_from_slice(&buf[..n]);
                    if let Some(pos) = req.windows(4).position(|w| w == b"\r\n\r\n") {
                        let headers = String::from_utf8_lossy(&req[..pos]).to_lowercase();
                        let len: usize = headers
                            .lines()
                            .find_map(|l| l.strip_prefix("content-length:"))
                            .and_then(|v| v.trim().parse().ok())
                            .unwrap_or(0);
                        if req.len() >= pos + 4 + len {
                            break;
                        }
                    }
                }
                counter.fetch_add(1, Ordering::SeqCst);
                let body = serde_json::json!({
                    "data": [{
                        "b64_json": "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+a0R8AAAAASUVORK5CYII="
                    }]
                })
                .to_string();
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{}",
                    body.len(),
                    body
                );
                stream.write_all(resp.as_bytes()).await.unwrap();
            }
        });

        let root = std::env::temp_dir().join(format!(
            "elaina_scene_cache_hit_{}",
            crate::interface::new_protocol_id("t")
        ));
        let service = SceneVisualService::new(&root);
        let mut config = RuntimeConfig::default();
        config.image_primary.provider = "fixture".into();
        config.image_primary.model = "fixture-img".into();
        config.providers.insert(
            "fixture".into(),
            ProviderConfig {
                base_url: format!("http://{addr}/v1"),
                api_key: String::new(),
                api_keys: Vec::new(),
                api_key_strategy: Default::default(),
                auto_prune_exhausted_keys: false,
                timeout_seconds: 5,
                model_parameters: Default::default(),
                enabled_models: Vec::new(),
                api_type: Default::default(),
                max_tokens: 1024,
                temperature: 0.0,
            },
        );

        let key = SceneCacheKey::new(
            SceneVisualKind::Background,
            "rainy_inn",
            Some("warm_lamp"),
            None,
        );
        let first = service
            .resolve_or_generate(&config, &key, "cozy rainy inn room", &DrawingOptions::default())
            .await
            .unwrap();
        assert_eq!(first.status, SceneVisualStatus::Generated);
        assert!(first.image_path.as_ref().unwrap().is_file());
        assert_eq!(calls.load(Ordering::SeqCst), 1);

        let second = service
            .resolve_or_generate(&config, &key, "cozy rainy inn room", &DrawingOptions::default())
            .await
            .unwrap();
        assert_eq!(second.status, SceneVisualStatus::CacheHit);
        assert_eq!(second.image_path, first.image_path);
        assert_eq!(calls.load(Ordering::SeqCst), 1);

        // Forced regeneration must bypass disk cache, call provider again, and use a new filename.
        let regen = service
            .resolve_or_generate_with_params(
                &config,
                &key,
                "cozy rainy inn room redraw",
                &DrawingOptions::default(),
                &SceneGenerationParams {
                    route_override: None,
                    use_elaina_settei: false,
                    force_regenerate: true,
                    extra_references: Vec::new(),
                },
            )
            .await
            .unwrap();
        assert_eq!(regen.status, SceneVisualStatus::Generated);
        assert!(regen.image_path.as_ref().unwrap().is_file());
        assert_ne!(regen.image_path, first.image_path);
        assert_eq!(calls.load(Ordering::SeqCst), 2);

        server.abort();
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn cancelling_in_flight_leader_cleans_up_and_wakes_waiter_without_deadlock() {
        use tokio::sync::Notify;

        let first_started = Arc::new(Notify::new());
        let first_started_srv = Arc::clone(&first_started);
        let release_first = Arc::new(Notify::new());
        let release_first_srv = Arc::clone(&release_first);
        let calls = Arc::new(AtomicUsize::new(0));
        let calls_srv = Arc::clone(&calls);

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            loop {
                let Ok((mut stream, _)) = listener.accept().await else {
                    break;
                };
                let n_call = calls_srv.fetch_add(1, Ordering::SeqCst) + 1;
                let fs = Arc::clone(&first_started_srv);
                let rf = Arc::clone(&release_first_srv);
                tokio::spawn(async move {
                    let mut buf = [0u8; 4096];
                    let _ = stream.read(&mut buf).await;
                    if n_call == 1 {
                        fs.notify_waiters();
                        // Stall until released (caller will cancel before this fires).
                        rf.notified().await;
                        return;
                    }
                    let body = serde_json::json!({
                        "data": [{
                            "b64_json": "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+a0R8AAAAASUVORK5CYII="
                        }]
                    })
                    .to_string();
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{}",
                        body.len(),
                        body
                    );
                    let _ = stream.write_all(resp.as_bytes()).await;
                });
            }
        });

        let root = std::env::temp_dir().join(format!(
            "elaina_scene_inflight_cancel_{}",
            crate::interface::new_protocol_id("t")
        ));
        let service = Arc::new(SceneVisualService::new(&root));
        let mut config = RuntimeConfig::default();
        config.image_primary.provider = "fixture".into();
        config.image_primary.model = "fixture-img".into();
        config.providers.insert(
            "fixture".into(),
            ProviderConfig {
                base_url: format!("http://{addr}/v1"),
                api_key: String::new(),
                api_keys: Vec::new(),
                api_key_strategy: Default::default(),
                auto_prune_exhausted_keys: false,
                timeout_seconds: 5,
                model_parameters: Default::default(),
                enabled_models: Vec::new(),
                api_type: Default::default(),
                max_tokens: 1024,
                temperature: 0.0,
            },
        );
        let key = SceneCacheKey::new(SceneVisualKind::Background, "cancel_key", None, None);

        // Start leader and wait until it enters the HTTP call.
        let svc1 = Arc::clone(&service);
        let cfg1 = config.clone();
        let key1 = key.clone();
        let leader = tokio::spawn(async move {
            svc1.resolve_or_generate(&cfg1, &key1, "bg prompt", &DrawingOptions::default())
                .await
        });
        first_started.notified().await;

        // Start waiter on the same SceneCacheKey.
        let svc2 = Arc::clone(&service);
        let cfg2 = config.clone();
        let key2 = key.clone();
        let waiter = tokio::spawn(async move {
            svc2.resolve_or_generate(&cfg2, &key2, "bg prompt", &DrawingOptions::default())
                .await
        });
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;

        // Abort/cancel the leader mid-flight.
        leader.abort();
        let _ = leader.await;

        // Waiter MUST wake up promptly instead of deadlocking forever.
        let waiter_res = tokio::time::timeout(std::time::Duration::from_secs(2), waiter)
            .await
            .expect("waiter must not deadlock when leader is cancelled")
            .unwrap();
        assert!(waiter_res.is_err());

        // Subsequent caller MUST succeed (in_flight entry was cleaned up by Drop guard).
        let third = tokio::time::timeout(
            std::time::Duration::from_secs(2),
            service.resolve_or_generate(&config, &key, "bg prompt", &DrawingOptions::default()),
        )
        .await
        .expect("subsequent call must not hang on stale in_flight key")
        .unwrap();
        assert_eq!(third.status, SceneVisualStatus::Generated);

        release_first.notify_waiters();
        server.abort();
        let _ = std::fs::remove_dir_all(root);
    }
}
