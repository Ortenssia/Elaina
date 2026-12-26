use std::ops::Deref;
use std::path::PathBuf;

use elaina_core::infra::sandbox_protocol::{
    self as core_proto, GalleryResolveError, ResolvedStaticAsset, SandboxHttpRequest,
    SandboxHttpResponse, SandboxPlatformProfile,
};
use tauri::http::{header, Request, Response, StatusCode};
use tauri::{AppHandle, Manager, State};

use crate::ManagedMobileState;

pub use elaina_core::infra::sandbox_protocol::{
    current_sandbox_origin, sandbox_origin_for_platform, CacheHitTier, CachedProxyEntry,
    ProxyCacheStats, ANDROID_PROXY_CACHE_MAX_BYTES as PROXY_CACHE_MAX_BYTES,
    PROXY_MAX_PAYLOAD_BYTES, PROXY_TIMEOUT_SECS, SANDBOX_SCHEME,
};

/// Android-configured `elaina-sandbox` proxy cache (48 MiB RAM LRU + 512 MiB persistent disk cache).
#[derive(Debug, Clone)]
pub struct SandboxProxyCache(core_proto::SandboxProxyCache);

impl Default for SandboxProxyCache {
    fn default() -> Self {
        Self(core_proto::SandboxProxyCache::android_default())
    }
}

impl Deref for SandboxProxyCache {
    type Target = core_proto::SandboxProxyCache;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

pub fn android_platform_profile() -> SandboxPlatformProfile {
    SandboxPlatformProfile::android()
}

fn to_tauri_response(resp: SandboxHttpResponse) -> Response<Vec<u8>> {
    let status = StatusCode::from_u16(resp.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    let mut builder = Response::builder().status(status);
    for (name, value) in resp.headers {
        if let (Ok(k), Ok(v)) = (
            header::HeaderName::from_bytes(name.as_bytes()),
            header::HeaderValue::from_str(&value),
        ) {
            builder = builder.header(k, v);
        }
    }
    builder
        .body(resp.body)
        .unwrap_or_else(|_| Response::new(Vec::new()))
}

#[tauri::command]
pub fn sandbox_proxy_cache_stats(cache: State<'_, SandboxProxyCache>) -> ProxyCacheStats {
    cache.stats()
}

#[tauri::command]
pub fn sandbox_purge_proxy_cache(
    cache: State<'_, SandboxProxyCache>,
    include_disk: Option<bool>,
) -> usize {
    if include_disk.unwrap_or(false) {
        cache.purge()
    } else {
        cache.purge_memory()
    }
}

/// Asynchronous read-only (`GET` / `HEAD`) handler for the Android `elaina-sandbox` URI scheme.
pub async fn handle_sandbox_request(
    app: &AppHandle,
    cache: &SandboxProxyCache,
    request: Request<Vec<u8>>,
) -> Response<Vec<u8>> {
    let http_req = SandboxHttpRequest {
        method: request.method().as_str().to_string(),
        path: request.uri().path().to_string(),
        query: request.uri().query().map(ToOwned::to_owned),
        range_header: request
            .headers()
            .get(header::RANGE)
            .and_then(|v| v.to_str().ok())
            .map(ToOwned::to_owned),
        accept_header: request
            .headers()
            .get(header::ACCEPT)
            .and_then(|v| v.to_str().ok())
            .map(ToOwned::to_owned),
    };

    let app_for_assets = app.clone();
    let resolve_static_asset = move |key: &str| {
        app_for_assets
            .asset_resolver()
            .get(key.to_string())
            .map(|asset| ResolvedStaticAsset {
                bytes: asset.bytes.to_vec(),
                mime_type: asset.mime_type,
            })
    };

    let app_for_gallery = app.clone();
    let resolve_gallery_file =
        move |card_id: String, rel_path: String| -> Result<PathBuf, GalleryResolveError> {
            let state = app_for_gallery
                .try_state::<ManagedMobileState>()
                .ok_or(GalleryResolveError::NotReady("App state not ready"))?;
            let runtime = state
                .lock()
                .ok()
                .and_then(|guard| guard.runtime.clone())
                .ok_or(GalleryResolveError::NotReady("Runtime not ready"))?;
            runtime
                .resolve_theater_gallery_image_file(&card_id, &rel_path)
                .ok_or(GalleryResolveError::NotFound)
        };

    let profile = android_platform_profile();
    let response = core_proto::handle_sandbox_http_request(
        http_req,
        &cache.0,
        &profile,
        resolve_static_asset,
        resolve_gallery_file,
    )
    .await;
    to_tauri_response(response)
}

#[cfg(test)]
mod tests {
    use super::*;
    use elaina_core::infra::media_disk_cache::DEFAULT_ANDROID_MAX_BYTES;

    #[test]
    fn android_adapter_enforces_512mib_disk_cap_48mib_ram_cap_and_corp_cross_origin() {
        let profile = android_platform_profile();
        assert_eq!(profile.disk_cache_max_bytes, DEFAULT_ANDROID_MAX_BYTES);
        assert_eq!(profile.disk_cache_max_bytes, 512 * 1024 * 1024);
        assert_eq!(profile.ram_cache_max_bytes, PROXY_CACHE_MAX_BYTES);
        assert_eq!(PROXY_CACHE_MAX_BYTES, 48 * 1024 * 1024);
        assert_eq!(profile.proxy_corp_policy, "cross-origin");
        assert!(profile.user_agent.contains("Android"));

        let cache = SandboxProxyCache::default();
        assert_eq!(cache.max_ram_bytes(), 48 * 1024 * 1024);
        let stats = cache.stats();
        assert_eq!(
            stats.disk.as_ref().map(|d| d.max_bytes),
            Some(DEFAULT_ANDROID_MAX_BYTES)
        );

        let proxy_resp = to_tauri_response(core_proto::build_media_or_ranged_response_with_profile(
            b"\x89PNG\r\n\x1a\n",
            "image/png",
            "public, max-age=300",
            None,
            false,
            &profile,
        ));
        assert_eq!(proxy_resp.status(), StatusCode::OK);
        assert_eq!(
            proxy_resp
                .headers()
                .get("Cross-Origin-Resource-Policy")
                .unwrap(),
            "cross-origin"
        );

        let proxy_err = to_tauri_response(core_proto::build_proxy_error_response(
            403,
            "text/plain; charset=utf-8",
            b"blocked".to_vec(),
            &profile,
        ));
        assert_eq!(proxy_err.status(), StatusCode::FORBIDDEN);
        assert_eq!(
            proxy_err
                .headers()
                .get("Cross-Origin-Resource-Policy")
                .unwrap(),
            "cross-origin"
        );
    }
}
