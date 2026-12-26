use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::time::Duration;

use elaina_core::infra::sandbox_protocol::{
    self as core_proto, GalleryResolveError, ResolvedStaticAsset, SandboxHttpRequest,
    SandboxHttpResponse, SandboxPlatformProfile,
};
use tauri::http::{header, Request, Response, StatusCode};
use tauri::{AppHandle, Manager, State};

pub use elaina_core::infra::sandbox_protocol::{
    current_sandbox_origin, is_allowed_dns_resolved_ip, is_public_ip, is_public_ipv4,
    parse_http_byte_range, proxy_cache_control_for_media, resolve_and_validate_proxy_target,
    resolve_redirect_url, sandbox_origin_for_platform, validate_proxy_url_static, ByteRangeSpec,
    CacheHitTier, CachedProxyEntry, ProxyCacheStats, ProxyValidationError,
    DESKTOP_PROXY_CACHE_MAX_BYTES as PROXY_CACHE_MAX_BYTES, PROXY_MAX_PAYLOAD_BYTES,
    PROXY_TIMEOUT_SECS, SANDBOX_SCHEME,
};

/// Desktop-configured `elaina-sandbox` proxy cache (96 MiB RAM LRU + 2 GiB persistent disk cache).
#[derive(Debug, Clone)]
pub struct SandboxProxyCache(core_proto::SandboxProxyCache);

impl Default for SandboxProxyCache {
    fn default() -> Self {
        Self(core_proto::SandboxProxyCache::desktop_default())
    }
}

impl Deref for SandboxProxyCache {
    type Target = core_proto::SandboxProxyCache;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl SandboxProxyCache {
    pub fn with_capacity(max_bytes: usize, ttl: Duration) -> Self {
        Self(core_proto::SandboxProxyCache::with_capacity(max_bytes, ttl))
    }

    pub fn with_capacity_and_disk(
        max_bytes: usize,
        ttl: Duration,
        disk_dir: Option<PathBuf>,
    ) -> Self {
        Self(core_proto::SandboxProxyCache::with_capacity_and_disk(
            max_bytes, ttl, disk_dir,
        ))
    }
}

pub fn desktop_platform_profile() -> SandboxPlatformProfile {
    SandboxPlatformProfile::desktop()
}

pub fn read_bounded_body(chunks: &[&[u8]], max_bytes: usize) -> Result<Vec<u8>, StatusCode> {
    core_proto::read_bounded_body(chunks, max_bytes)
        .map_err(|code| StatusCode::from_u16(code).unwrap_or(StatusCode::PAYLOAD_TOO_LARGE))
}

pub fn resolve_local_font_file(
    fonts_dir: &Path,
    raw_filename: &str,
) -> Result<(PathBuf, &'static str), (StatusCode, &'static str)> {
    core_proto::resolve_local_font_file(fonts_dir, raw_filename)
        .map_err(|(code, msg)| (StatusCode::from_u16(code).unwrap_or(StatusCode::BAD_REQUEST), msg))
}

pub fn build_media_or_ranged_response(
    bytes: &[u8],
    content_type: &str,
    cache_control: &str,
    range_header: Option<&str>,
    is_head: bool,
) -> Response<Vec<u8>> {
    to_tauri_response(core_proto::build_media_or_ranged_response_with_profile(
        bytes,
        content_type,
        cache_control,
        range_header,
        is_head,
        &desktop_platform_profile(),
    ))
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
    let wipe_disk = include_disk.unwrap_or(false);
    let freed = if wipe_disk {
        cache.purge()
    } else {
        cache.purge_memory()
    };
    if freed > 0 || wipe_disk {
        tracing::info!(
            freed_bytes = freed,
            include_disk = wipe_disk,
            "Purged elaina-sandbox proxy cache"
        );
    }
    freed
}

/// Asynchronous read-only (`GET` / `HEAD`) handler for the Desktop `elaina-sandbox` URI scheme.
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
                .try_state::<crate::ManagedAppState>()
                .ok_or(GalleryResolveError::NotReady("App state not ready"))?;
            let ctx = state
                .lock()
                .ok()
                .and_then(|guard| guard.app_context.clone())
                .ok_or(GalleryResolveError::NotReady("Runtime not ready"))?;
            ctx.runtime
                .resolve_theater_gallery_image_file(&card_id, &rel_path)
                .ok_or(GalleryResolveError::NotFound)
        };

    let profile = desktop_platform_profile();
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
    use elaina_core::infra::media_disk_cache::DEFAULT_DESKTOP_MAX_BYTES;

    #[test]
    fn desktop_adapter_enforces_2gib_disk_cap_96mib_ram_cap_and_origin_mapping() {
        let profile = desktop_platform_profile();
        assert_eq!(profile.disk_cache_max_bytes, DEFAULT_DESKTOP_MAX_BYTES);
        assert_eq!(profile.disk_cache_max_bytes, 2 * 1024 * 1024 * 1024);
        assert_eq!(profile.ram_cache_max_bytes, PROXY_CACHE_MAX_BYTES);
        assert_eq!(PROXY_CACHE_MAX_BYTES, 96 * 1024 * 1024);

        let cache = SandboxProxyCache::default();
        assert_eq!(cache.max_ram_bytes(), 96 * 1024 * 1024);
        let stats = cache.stats();
        assert_eq!(
            stats.disk.as_ref().map(|d| d.max_bytes),
            Some(DEFAULT_DESKTOP_MAX_BYTES)
        );

        assert_eq!(
            sandbox_origin_for_platform("windows", false),
            "http://elaina-sandbox.localhost"
        );
        assert_eq!(
            sandbox_origin_for_platform("linux", false),
            "elaina-sandbox://localhost"
        );
        assert_eq!(
            sandbox_origin_for_platform("macos", true),
            "elaina-sandbox://localhost"
        );
    }

    #[test]
    fn desktop_adapter_converts_core_response_headers_to_tauri_http_response() {
        let proxy_ok = build_media_or_ranged_response(
            b"\x89PNG\r\n\x1a\n",
            "image/png",
            "public, max-age=300",
            None,
            false,
        );
        assert_eq!(proxy_ok.status(), StatusCode::OK);
        assert_eq!(
            proxy_ok.headers().get("Cross-Origin-Resource-Policy").unwrap(),
            "cross-origin"
        );
        assert_eq!(
            proxy_ok.headers().get(header::ACCEPT_RANGES).unwrap(),
            "bytes"
        );

        let asset = to_tauri_response(core_proto::build_response(
            200,
            "text/html; charset=utf-8",
            "no-cache",
            desktop_platform_profile().static_asset_corp_policy,
            b"<!doctype html>".to_vec(),
        ));
        assert_eq!(asset.status(), StatusCode::OK);
        assert_eq!(
            asset.headers().get("Cross-Origin-Resource-Policy").unwrap(),
            "same-origin"
        );
        assert_eq!(asset.body().as_slice(), b"<!doctype html>");
    }
}
