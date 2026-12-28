use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use reqwest::Url;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Default disk cache budget on desktop (2 GiB).
pub const DEFAULT_DESKTOP_MAX_BYTES: u64 = 2 * 1024 * 1024 * 1024;
/// Default disk cache budget on Android / mobile (512 MiB).
pub const DEFAULT_ANDROID_MAX_BYTES: u64 = 512 * 1024 * 1024;
/// Maximum single cached entry size (25 MiB).
pub const MAX_SINGLE_ENTRY_BYTES: usize = 25 * 1024 * 1024;
/// TTL for non-media text/CSS/JS/JSON proxy entries (7 days).
/// Verified `image`, `font`, and `media` entries have NO TTL (permanent retention).
pub const NON_MEDIA_TTL_SECS: i64 = 7 * 24 * 3600;
/// Debounce window before refreshing `last_accessed_at` on disk hits (1 hour).
const TOUCH_DEBOUNCE_SECS: i64 = 3600;
/// Eviction target watermark as a percentage of `max_bytes`.
const EVICT_WATERMARK_PERCENT: u64 = 90;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MediaKind {
    Image,
    Font,
    Media,
    Other,
}

impl MediaKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Image => "image",
            Self::Font => "font",
            Self::Media => "media",
            Self::Other => "other",
        }
    }

    pub fn from_db(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "image" => Self::Image,
            "font" => Self::Font,
            "media" => Self::Media,
            _ => Self::Other,
        }
    }

    /// Verified images, fonts, and audio/video media are retained permanently (zero TTL).
    pub fn is_permanent(self) -> bool {
        matches!(self, Self::Image | Self::Font | Self::Media)
    }
}

#[derive(Debug, Clone)]
pub struct DiskCacheEntry {
    pub hash: String,
    pub canonical_url: String,
    pub bytes: Vec<u8>,
    pub content_type: String,
    pub media_kind: MediaKind,
    pub saved_at: i64,
    pub last_accessed_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PutOutcome {
    Stored {
        hash: String,
        content_type: String,
        media_kind: MediaKind,
    },
    RejectedEmptyOrOversized,
    RejectedHtml,
    RejectedInvalidMedia,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaDiskCacheStats {
    pub entry_count: u64,
    pub total_bytes: u64,
    pub max_bytes: u64,
    pub disk_hits: u64,
    pub disk_misses: u64,
    pub image_entries: u64,
    pub font_entries: u64,
    pub media_entries: u64,
    pub other_entries: u64,
    pub cache_dir: String,
}

#[derive(Debug, Clone)]
enum CacheRootMode {
    Explicit(PathBuf),
    LazyProjectRoot,
}

struct DiskInner {
    root: PathBuf,
    conn: Connection,
}

#[derive(Clone)]
pub struct MediaDiskCache {
    root_mode: CacheRootMode,
    max_bytes: u64,
    inner: Arc<Mutex<Option<DiskInner>>>,
    write_nonce: Arc<AtomicU64>,
    disk_hits: Arc<AtomicU64>,
    disk_misses: Arc<AtomicU64>,
}

impl std::fmt::Debug for MediaDiskCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MediaDiskCache")
            .field("root_mode", &self.root_mode)
            .field("max_bytes", &self.max_bytes)
            .field("disk_hits", &self.disk_hits.load(Ordering::Relaxed))
            .field("disk_misses", &self.disk_misses.load(Ordering::Relaxed))
            .finish()
    }
}

fn unix_now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Decodes HTML `&amp;` entities (case-insensitive) that occasionally appear in scraped card URLs.
fn decode_html_amp_entities(raw: &str) -> String {
    let mut s = raw.trim().to_string();
    for _ in 0..4 {
        let lower = s.to_ascii_lowercase();
        if !lower.contains("&amp;") && !lower.contains("&#38;") && !lower.contains("&#x26;") {
            break;
        }
        let mut out = String::with_capacity(s.len());
        let bytes = s.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'&' {
                let rem = &s[i..];
                let rem_lower = rem.to_ascii_lowercase();
                if rem_lower.starts_with("&amp;") {
                    out.push('&');
                    i += 5;
                    continue;
                }
                if rem_lower.starts_with("&#38;") {
                    out.push('&');
                    i += 5;
                    continue;
                }
                if rem_lower.starts_with("&#x26;") {
                    out.push('&');
                    i += 6;
                    continue;
                }
            }
            let ch = s[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
        }
        if out == s {
            break;
        }
        s = out;
    }
    s
}

/// Canonicalizes an HTTP(S) URL for stable cache keying:
/// - Decodes HTML `&amp;` entities before parsing.
/// - Lowercases scheme and host, strips default ports (`:80` / `:443`) and `#fragment`.
/// - Strips internal Elaina retry params (`_r`, `bypass_cache`) if present while preserving
///   all upstream query parameters (e.g. `ex`, `is`, `hm`, `raw`) byte-for-byte.
pub fn canonicalize_url(raw_url: &str) -> Result<String, String> {
    let decoded = decode_html_amp_entities(raw_url);
    if decoded.is_empty() {
        return Err("empty url".to_string());
    }
    let mut parsed = Url::parse(&decoded).map_err(|e| format!("invalid url: {e}"))?;
    match parsed.scheme() {
        "http" | "https" => {}
        other => return Err(format!("unsupported scheme: {other}")),
    }
    parsed.set_fragment(None);
    if (parsed.scheme() == "http" && parsed.port() == Some(80))
        || (parsed.scheme() == "https" && parsed.port() == Some(443))
    {
        let _ = parsed.set_port(None);
    }

    if let Some(query) = parsed.query() {
        let has_internal = query.split('&').any(|pair| {
            let key = pair.split_once('=').map(|(k, _)| k).unwrap_or(pair);
            key == "_r" || key == "bypass_cache"
        });
        if has_internal {
            let kept: Vec<&str> = query
                .split('&')
                .filter(|pair| {
                    if pair.is_empty() {
                        return false;
                    }
                    let key = pair.split_once('=').map(|(k, _)| k).unwrap_or(pair);
                    key != "_r" && key != "bypass_cache"
                })
                .collect();
            if kept.is_empty() {
                parsed.set_query(None);
            } else {
                let rejoined = kept.join("&");
                parsed.set_query(Some(&rejoined));
            }
        }
    }

    Ok(parsed.into())
}

/// Computes lowercase hex SHA-256 of a canonicalized URL string.
pub fn sha256_hex(input: &str) -> String {
    let digest = Sha256::digest(input.as_bytes());
    let mut out = String::with_capacity(64);
    for byte in digest {
        use std::fmt::Write;
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

/// Sniffs binary/SVG magic headers to determine true MIME type and `MediaKind`.
/// Covers: PNG, JPEG, WebP, GIF, AVIF, BMP, ICO, SVG, WOFF, WOFF2, TTF, OTF, MP3, OGG, WAV, FLAC, MP4, WebM.
pub fn sniff_media_magic(bytes: &[u8]) -> Option<(&'static str, MediaKind)> {
    if bytes.is_empty() {
        return None;
    }

    // PNG: 89 50 4E 47 0D 0A 1A 0A
    if bytes.len() >= 8 && bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some(("image/png", MediaKind::Image));
    }

    // JPEG: FF D8 FF
    if bytes.len() >= 3 && bytes[0] == 0xFF && bytes[1] == 0xD8 && bytes[2] == 0xFF {
        return Some(("image/jpeg", MediaKind::Image));
    }

    // GIF: GIF87a / GIF89a
    if bytes.len() >= 6 && (bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a")) {
        return Some(("image/gif", MediaKind::Image));
    }

    // RIFF containers: WebP or WAV
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" {
        if &bytes[8..12] == b"WEBP" {
            return Some(("image/webp", MediaKind::Image));
        }
        if &bytes[8..12] == b"WAVE" {
            return Some(("audio/wav", MediaKind::Media));
        }
    }

    // ISO BMFF (`ftyp`): AVIF / MP4 / M4A
    if bytes.len() >= 12 && &bytes[4..8] == b"ftyp" {
        let major = &bytes[8..12];
        if major == b"avif" || major == b"avis" {
            return Some(("image/avif", MediaKind::Image));
        }
        // Also scan compatible brands in the ftyp box (up to first 64 bytes)
        let box_end = bytes.len().min(64);
        let mut offset = 16;
        while offset + 4 <= box_end {
            let brand = &bytes[offset..offset + 4];
            if brand == b"avif" || brand == b"avis" {
                return Some(("image/avif", MediaKind::Image));
            }
            offset += 4;
        }
        if major == b"M4A " {
            return Some(("audio/mp4", MediaKind::Media));
        }
        if matches!(
            major,
            b"mp41" | b"mp42" | b"isom" | b"iso2" | b"iso5" | b"iso6" | b"avc1" | b"qt  " | b"M4V " | b"dash"
        ) {
            return Some(("video/mp4", MediaKind::Media));
        }
    }

    // BMP: "BM" + zero reserved bytes [6..10]
    if bytes.len() >= 14 && &bytes[0..2] == b"BM" && bytes[6..10] == [0, 0, 0, 0] {
        return Some(("image/bmp", MediaKind::Image));
    }

    // ICO: 00 00 01 00 + non-zero image count
    if bytes.len() >= 6
        && bytes[0..4] == [0x00, 0x00, 0x01, 0x00]
        && u16::from_le_bytes([bytes[4], bytes[5]]) > 0
    {
        return Some(("image/x-icon", MediaKind::Image));
    }

    // Fonts: WOFF2, WOFF, OTF, TTF
    if bytes.len() >= 4 {
        match &bytes[0..4] {
            b"wOF2" => return Some(("font/woff2", MediaKind::Font)),
            b"wOFF" => return Some(("font/woff", MediaKind::Font)),
            b"OTTO" => return Some(("font/otf", MediaKind::Font)),
            [0x00, 0x01, 0x00, 0x00] | b"true" => return Some(("font/ttf", MediaKind::Font)),
            _ => {}
        }
    }

    // OGG: OggS
    if bytes.len() >= 4 && &bytes[0..4] == b"OggS" {
        return Some(("audio/ogg", MediaKind::Media));
    }

    // FLAC: fLaC
    if bytes.len() >= 4 && &bytes[0..4] == b"fLaC" {
        return Some(("audio/flac", MediaKind::Media));
    }

    // MP3: ID3 tag or MPEG audio frame sync
    if bytes.len() >= 3
        && (&bytes[0..3] == b"ID3"
            || (bytes[0] == 0xFF
                && matches!(bytes[1], 0xFB | 0xF3 | 0xF2 | 0xFA | 0xE3 | 0xE2)))
    {
        return Some(("audio/mpeg", MediaKind::Media));
    }

    // WebM / Matroska EBML header: 1A 45 DF A3
    if bytes.len() >= 4 && bytes[0..4] == [0x1A, 0x45, 0xDF, 0xA3] {
        return Some(("video/webm", MediaKind::Media));
    }

    // SVG: text XML/SVG root without HTML wrapper
    let prefix_len = bytes.len().min(512);
    if let Ok(prefix) = std::str::from_utf8(&bytes[..prefix_len]) {
        let trimmed = prefix.trim_start_matches('\u{feff}').trim_start();
        let lower = trimmed.to_ascii_lowercase();
        if !lower.starts_with("<!doctype html") && !lower.starts_with("<html") {
            let starts_svg = lower.starts_with("<svg")
                && lower
                    .as_bytes()
                    .get(4)
                    .is_some_and(|b| b.is_ascii_whitespace() || *b == b'>' || *b == b'/');
            let xml_with_svg = (lower.starts_with("<?xml") || lower.starts_with("<!--"))
                && lower.contains("<svg");
            if starts_svg || xml_with_svg {
                return Some(("image/svg+xml", MediaKind::Image));
            }
        }
    }

    None
}

/// Returns true if the payload looks like an HTML document (e.g. Cloudflare challenge,
/// hotlink blocker page, or 404/403 HTML page mistakenly served with HTTP 200 OK).
pub fn looks_like_html_document(bytes: &[u8]) -> bool {
    let prefix_len = bytes.len().min(1024);
    let prefix = String::from_utf8_lossy(&bytes[..prefix_len]);
    let trimmed = prefix.trim_start_matches('\u{feff}').trim_start();
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("<!doctype html")
        || lower.starts_with("<html")
        || lower.starts_with("<head")
        || lower.starts_with("<body")
        || lower.starts_with("<title")
    {
        return true;
    }
    if lower.starts_with("<!--")
        && (lower.contains("<!doctype html") || lower.contains("<html"))
    {
        return true;
    }
    false
}

/// Returns true if an HTML document appears to be a Cloudflare/anti-bot challenge or error page.
pub fn looks_like_error_or_challenge_html(bytes: &[u8]) -> bool {
    if !looks_like_html_document(bytes) {
        return false;
    }
    let prefix_len = bytes.len().min(2048);
    let lower = String::from_utf8_lossy(&bytes[..prefix_len]).to_ascii_lowercase();
    lower.contains("just a moment")
        || lower.contains("cf-browser-verification")
        || lower.contains("attention required! | cloudflare")
        || lower.contains("cloudflare")
        || lower.contains("access denied")
        || lower.contains("403 forbidden")
        || lower.contains("404 not found")
        || lower.contains("hotlink")
        || lower.contains("error 1020")
}

/// Returns true if the URL path or declared MIME suggests an image, font, or audio/video asset.
pub fn url_or_mime_expects_media(url_path: &str, upstream_ct: Option<&str>) -> bool {
    if let Some(ct) = upstream_ct {
        let lower = ct.trim().to_ascii_lowercase();
        if lower.starts_with("image/")
            || lower.starts_with("font/")
            || lower.starts_with("audio/")
            || lower.starts_with("video/")
        {
            return true;
        }
    }
    let path_lower = url_path.to_ascii_lowercase();
    [
        ".png", ".jpg", ".jpeg", ".webp", ".gif", ".avif", ".bmp", ".ico", ".svg",
        ".woff", ".woff2", ".ttf", ".otf",
        ".mp3", ".ogg", ".oga", ".opus", ".wav", ".m4a", ".weba", ".aac", ".flac",
        ".mp4", ".m4v", ".webm",
    ]
    .iter()
    .any(|ext| path_lower.ends_with(ext))
}

/// Resolves the normalized Content-Type and `MediaKind` for a fetched payload.
/// Returns `Ok((normalized_content_type, media_kind))` if valid to cache, or `Err(PutOutcome)` if rejected.
pub fn classify_payload_for_cache(
    bytes: &[u8],
    upstream_ct: Option<&str>,
    url_path: &str,
) -> Result<(String, MediaKind), PutOutcome> {
    if bytes.is_empty() || bytes.len() > MAX_SINGLE_ENTRY_BYTES {
        return Err(PutOutcome::RejectedEmptyOrOversized);
    }

    let raw_ct = upstream_ct.map(str::trim).unwrap_or("");
    let raw_ct_lower = raw_ct.to_ascii_lowercase();

    if let Some((sniffed_ct, kind)) = sniff_media_magic(bytes) {
        // Preserve `audio/webm` when upstream explicitly declared audio/webm for an EBML container.
        let final_ct = if sniffed_ct == "video/webm" && raw_ct_lower.starts_with("audio/webm") {
            "audio/webm".to_string()
        } else {
            sniffed_ct.to_string()
        };
        return Ok((final_ct, kind));
    }

    // Never persist HTML documents (Cloudflare challenges, hotlink blocks, error pages) to disk cache.
    if looks_like_html_document(bytes) || raw_ct_lower.starts_with("text/html") {
        return Err(PutOutcome::RejectedHtml);
    }

    // If upstream or URL claimed this is an image/font/media asset, but magic bytes didn't match,
    // reject so plain-text error messages ("Forbidden", "Not Found") never poison the cache.
    if url_or_mime_expects_media(url_path, upstream_ct) {
        return Err(PutOutcome::RejectedInvalidMedia);
    }

    // Legitimate non-media text/CSS/JS/JSON assets (7-day TTL).
    let normalized = if !raw_ct.is_empty() {
        raw_ct.to_string()
    } else if url_path.to_ascii_lowercase().ends_with(".css") {
        "text/css; charset=utf-8".to_string()
    } else if url_path.to_ascii_lowercase().ends_with(".js")
        || url_path.to_ascii_lowercase().ends_with(".mjs")
    {
        "text/javascript; charset=utf-8".to_string()
    } else if url_path.to_ascii_lowercase().ends_with(".json") {
        "application/json; charset=utf-8".to_string()
    } else {
        "application/octet-stream".to_string()
    };

    Ok((normalized, MediaKind::Other))
}

impl MediaDiskCache {
    /// Creates a cache rooted at an explicit directory (ideal for tests and custom overrides).
    pub fn new_at(root: PathBuf, max_bytes: u64) -> Self {
        Self {
            root_mode: CacheRootMode::Explicit(root),
            max_bytes: max_bytes.max(1024),
            inner: Arc::new(Mutex::new(None)),
            write_nonce: Arc::new(AtomicU64::new(1)),
            disk_hits: Arc::new(AtomicU64::new(0)),
            disk_misses: Arc::new(AtomicU64::new(0)),
        }
    }

    /// Creates a cache that lazily resolves `get_project_root()/Data/Theater/proxy_cache`
    /// on first disk operation so it is safe to construct before `.setup()` runs `configure_runtime_paths`.
    pub fn new_lazy_default(max_bytes: u64) -> Self {
        Self {
            root_mode: CacheRootMode::LazyProjectRoot,
            max_bytes: max_bytes.max(1024),
            inner: Arc::new(Mutex::new(None)),
            write_nonce: Arc::new(AtomicU64::new(1)),
            disk_hits: Arc::new(AtomicU64::new(0)),
            disk_misses: Arc::new(AtomicU64::new(0)),
        }
    }

    /// Default desktop cache (2 GiB cap, lazy project-root resolution).
    pub fn desktop_default() -> Self {
        Self::new_lazy_default(DEFAULT_DESKTOP_MAX_BYTES)
    }

    /// Default Android/mobile cache (512 MiB cap, lazy project-root resolution).
    pub fn android_default() -> Self {
        Self::new_lazy_default(DEFAULT_ANDROID_MAX_BYTES)
    }

    pub fn resolve_root(&self) -> PathBuf {
        match &self.root_mode {
            CacheRootMode::Explicit(p) => p.clone(),
            CacheRootMode::LazyProjectRoot => {
                crate::infra::loader::paths::get_project_root()
                    .join("Data")
                    .join("Theater")
                    .join("proxy_cache")
            }
        }
    }

    pub fn max_bytes(&self) -> u64 {
        self.max_bytes
    }

    fn blob_path(root: &Path, hash: &str) -> PathBuf {
        let prefix = hash.get(0..2).unwrap_or("00");
        root.join("blobs").join(prefix).join(format!("{hash}.bin"))
    }

    fn ensure_initialized<'a>(
        &self,
        slot: &'a mut Option<DiskInner>,
    ) -> std::result::Result<&'a mut DiskInner, String> {
        if slot.is_none() {
            let root = self.resolve_root();
            std::fs::create_dir_all(root.join("blobs"))
                .map_err(|e| format!("create cache dir failed: {e}"))?;
            let db_path = root.join("index.db");
            let conn = Connection::open(&db_path)
                .map_err(|e| format!("open cache index.db failed: {e}"))?;
            conn.execute_batch(
                "PRAGMA journal_mode = WAL;
                 PRAGMA synchronous = NORMAL;
                 PRAGMA busy_timeout = 5000;
                 CREATE TABLE IF NOT EXISTS entries (
                     hash TEXT PRIMARY KEY,
                     url TEXT NOT NULL,
                     content_type TEXT NOT NULL,
                     media_kind TEXT NOT NULL,
                     byte_len INTEGER NOT NULL,
                     saved_at INTEGER NOT NULL,
                     last_accessed_at INTEGER NOT NULL,
                     card_id TEXT
                 );
                 CREATE INDEX IF NOT EXISTS idx_entries_last_accessed_at
                     ON entries(last_accessed_at ASC);
                 CREATE INDEX IF NOT EXISTS idx_entries_card_id
                     ON entries(card_id);",
            )
            .map_err(|e| format!("init cache schema failed: {e}"))?;
            *slot = Some(DiskInner { root, conn });
        }
        Ok(slot.as_mut().expect("initialized above"))
    }

    /// Looks up a URL in the persistent disk cache.
    /// - Verified `image`/`font`/`media` entries never expire by age.
    /// - `other` entries expire after `NON_MEDIA_TTL_SECS` (7 days).
    /// - Refreshes `last_accessed_at` with 1-hour debouncing to avoid write amplification.
    pub fn get(&self, raw_url: &str) -> Option<DiskCacheEntry> {
        let canonical = canonicalize_url(raw_url).ok()?;
        let hash = sha256_hex(&canonical);
        let now = unix_now_secs();

        let (root, content_type, media_kind, saved_at, last_accessed_at) = {
            let mut guard = self.inner.lock().ok()?;
            let inner = self.ensure_initialized(&mut guard).ok()?;
            let row: Option<(String, String, i64, i64, i64)> = inner
                .conn
                .query_row(
                    "SELECT content_type, media_kind, byte_len, saved_at, last_accessed_at
                     FROM entries WHERE hash = ?1",
                    params![hash],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
                )
                .optional()
                .ok()
                .flatten();

            let Some((ct, kind_str, byte_len, saved_at, last_accessed_at)) = row else {
                self.disk_misses.fetch_add(1, Ordering::Relaxed);
                return None;
            };

            let media_kind = MediaKind::from_db(&kind_str);
            if byte_len <= 0 || (byte_len as usize) > MAX_SINGLE_ENTRY_BYTES {
                let _ = inner.conn.execute("DELETE FROM entries WHERE hash = ?1", params![hash]);
                let _ = std::fs::remove_file(Self::blob_path(&inner.root, &hash));
                self.disk_misses.fetch_add(1, Ordering::Relaxed);
                return None;
            }

            if !media_kind.is_permanent() && now.saturating_sub(saved_at) > NON_MEDIA_TTL_SECS {
                let _ = inner.conn.execute("DELETE FROM entries WHERE hash = ?1", params![hash]);
                let _ = std::fs::remove_file(Self::blob_path(&inner.root, &hash));
                self.disk_misses.fetch_add(1, Ordering::Relaxed);
                return None;
            }

            (inner.root.clone(), ct, media_kind, saved_at, last_accessed_at)
        };

        let blob_path = Self::blob_path(&root, &hash);
        let bytes = match std::fs::read(&blob_path) {
            Ok(b) if !b.is_empty() && b.len() <= MAX_SINGLE_ENTRY_BYTES => b,
            _ => {
                if let Ok(mut guard) = self.inner.lock() {
                    if let Ok(inner) = self.ensure_initialized(&mut guard) {
                        let _ = inner
                            .conn
                            .execute("DELETE FROM entries WHERE hash = ?1", params![hash]);
                    }
                }
                let _ = std::fs::remove_file(&blob_path);
                self.disk_misses.fetch_add(1, Ordering::Relaxed);
                return None;
            }
        };

        // Debounced LRU touch: only write back if older than 1 hour.
        let effective_accessed = if now.saturating_sub(last_accessed_at) > TOUCH_DEBOUNCE_SECS {
            if let Ok(mut guard) = self.inner.lock() {
                if let Ok(inner) = self.ensure_initialized(&mut guard) {
                    let _ = inner.conn.execute(
                        "UPDATE entries SET last_accessed_at = ?1 WHERE hash = ?2",
                        params![now, hash],
                    );
                }
            }
            now
        } else {
            last_accessed_at
        };

        self.disk_hits.fetch_add(1, Ordering::Relaxed);
        Some(DiskCacheEntry {
            hash,
            canonical_url: canonical,
            bytes,
            content_type,
            media_kind,
            saved_at,
            last_accessed_at: effective_accessed,
        })
    }

    /// Validates, sniffs, atomically writes, and indexes a `200 OK` payload.
    /// Evicts oldest-accessed entries down to 90% watermark when over `max_bytes`.
    pub fn put(
        &self,
        raw_url: &str,
        bytes: &[u8],
        upstream_content_type: Option<&str>,
        card_id: Option<&str>,
    ) -> Result<PutOutcome, String> {
        let canonical = canonicalize_url(raw_url)?;
        let url_path = Url::parse(&canonical)
            .map(|u| u.path().to_string())
            .unwrap_or_default();

        let (normalized_ct, media_kind) =
            match classify_payload_for_cache(bytes, upstream_content_type, &url_path) {
                Ok(pair) => pair,
                Err(rejected) => return Ok(rejected),
            };

        let hash = sha256_hex(&canonical);
        let root = self.resolve_root();
        let shard_dir = root.join("blobs").join(&hash[0..2]);
        std::fs::create_dir_all(&shard_dir)
            .map_err(|e| format!("create blob shard dir failed: {e}"))?;

        let nonce = self.write_nonce.fetch_add(1, Ordering::Relaxed);
        let tmp_path = shard_dir.join(format!("{hash}.{nonce}.tmp"));
        let final_path = shard_dir.join(format!("{hash}.bin"));

        if let Err(err) = std::fs::write(&tmp_path, bytes) {
            let _ = std::fs::remove_file(&tmp_path);
            return Err(format!("write temp blob failed: {err}"));
        }
        if let Err(err) = std::fs::rename(&tmp_path, &final_path) {
            let _ = std::fs::remove_file(&tmp_path);
            return Err(format!("atomic rename blob failed: {err}"));
        }

        let now = unix_now_secs();
        let clean_card_id = card_id
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);

        let files_to_unlink: Vec<PathBuf> = {
            let mut guard = self
                .inner
                .lock()
                .map_err(|_| "disk cache mutex poisoned".to_string())?;
            let inner = self.ensure_initialized(&mut guard)?;

            inner
                .conn
                .execute(
                    "INSERT OR REPLACE INTO entries
                     (hash, url, content_type, media_kind, byte_len, saved_at, last_accessed_at, card_id)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                    params![
                        hash,
                        canonical,
                        normalized_ct,
                        media_kind.as_str(),
                        bytes.len() as i64,
                        now,
                        now,
                        clean_card_id
                    ],
                )
                .map_err(|e| format!("upsert cache entry failed: {e}"))?;

            let total_bytes: i64 = inner
                .conn
                .query_row("SELECT COALESCE(SUM(byte_len), 0) FROM entries", [], |r| {
                    r.get(0)
                })
                .unwrap_or(0);

            if (total_bytes as u64) > self.max_bytes {
                let watermark = self.max_bytes.saturating_mul(EVICT_WATERMARK_PERCENT) / 100;
                let mut victims: Vec<String> = Vec::new();
                let mut remaining = total_bytes as u64;

                {
                    let mut stmt = inner
                        .conn
                        .prepare(
                            "SELECT hash, byte_len FROM entries
                             WHERE hash != ?1
                             ORDER BY last_accessed_at ASC, saved_at ASC",
                        )
                        .map_err(|e| format!("prepare eviction query failed: {e}"))?;
                    let rows = stmt
                        .query_map(params![hash], |r| {
                            Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
                        })
                        .map_err(|e| format!("query eviction candidates failed: {e}"))?;
                    for row in rows.flatten() {
                        if remaining <= watermark {
                            break;
                        }
                        let (victim_hash, victim_len) = row;
                        remaining = remaining.saturating_sub(victim_len.max(0) as u64);
                        victims.push(victim_hash);
                    }
                }

                if !victims.is_empty() {
                    let tx = inner
                        .conn
                        .transaction()
                        .map_err(|e| format!("begin eviction tx failed: {e}"))?;
                    for v_hash in &victims {
                        let _ = tx.execute("DELETE FROM entries WHERE hash = ?1", params![v_hash]);
                    }
                    let _ = tx.commit();
                    victims
                        .into_iter()
                        .map(|v| Self::blob_path(&inner.root, &v))
                        .collect()
                } else {
                    Vec::new()
                }
            } else {
                Vec::new()
            }
        };

        for path in files_to_unlink {
            let _ = std::fs::remove_file(path);
        }

        Ok(PutOutcome::Stored {
            hash,
            content_type: normalized_ct,
            media_kind,
        })
    }

    /// Returns aggregate statistics for the persistent disk cache.
    pub fn stats(&self) -> MediaDiskCacheStats {
        let root = self.resolve_root();
        let mut stats = MediaDiskCacheStats {
            max_bytes: self.max_bytes,
            disk_hits: self.disk_hits.load(Ordering::Relaxed),
            disk_misses: self.disk_misses.load(Ordering::Relaxed),
            cache_dir: root.to_string_lossy().to_string(),
            ..Default::default()
        };

        if let Ok(mut guard) = self.inner.lock() {
            if let Ok(inner) = self.ensure_initialized(&mut guard) {
                if let Ok((count, total)) = inner.conn.query_row(
                    "SELECT COUNT(*), COALESCE(SUM(byte_len), 0) FROM entries",
                    [],
                    |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)),
                ) {
                    stats.entry_count = count.max(0) as u64;
                    stats.total_bytes = total.max(0) as u64;
                }
                if let Ok(mut stmt) = inner
                    .conn
                    .prepare("SELECT media_kind, COUNT(*) FROM entries GROUP BY media_kind")
                {
                    if let Ok(rows) = stmt.query_map([], |r| {
                        Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
                    }) {
                        for row in rows.flatten() {
                            let cnt = row.1.max(0) as u64;
                            match MediaKind::from_db(&row.0) {
                                MediaKind::Image => stats.image_entries = cnt,
                                MediaKind::Font => stats.font_entries = cnt,
                                MediaKind::Media => stats.media_entries = cnt,
                                MediaKind::Other => stats.other_entries = cnt,
                            }
                        }
                    }
                }
            }
        }

        stats
    }

    /// Removes all persistent disk cache entries and backing `.bin` blobs attributed to `card_id`.
    /// Returns the number of entries deleted. Avoids creating `index.db` if the cache does not exist yet.
    pub fn delete_by_card(&self, card_id: &str) -> Result<usize, String> {
        let clean_id = card_id.trim();
        if clean_id.is_empty() {
            return Ok(0);
        }

        let (root, hashes): (PathBuf, Vec<String>) = {
            let mut guard = self
                .inner
                .lock()
                .map_err(|_| "disk cache mutex poisoned".to_string())?;
            if guard.is_none() {
                let candidate_root = self.resolve_root();
                if !candidate_root.join("index.db").is_file() {
                    return Ok(0);
                }
            }
            let inner = self.ensure_initialized(&mut guard)?;
            let mut stmt = inner
                .conn
                .prepare("SELECT hash FROM entries WHERE card_id = ?1")
                .map_err(|e| format!("prepare delete_by_card query failed: {e}"))?;
            let found: Vec<String> = stmt
                .query_map(params![clean_id], |r| r.get::<_, String>(0))
                .map_err(|e| format!("query delete_by_card hashes failed: {e}"))?
                .flatten()
                .collect();
            drop(stmt);

            if found.is_empty() {
                return Ok(0);
            }

            let tx = inner
                .conn
                .transaction()
                .map_err(|e| format!("begin delete_by_card tx failed: {e}"))?;
            tx.execute("DELETE FROM entries WHERE card_id = ?1", params![clean_id])
                .map_err(|e| format!("delete_by_card sql failed: {e}"))?;
            tx.commit()
                .map_err(|e| format!("commit delete_by_card tx failed: {e}"))?;
            (inner.root.clone(), found)
        };

        let count = hashes.len();
        for hash in hashes {
            let _ = std::fs::remove_file(Self::blob_path(&root, &hash));
        }
        Ok(count)
    }

    /// Explicit user-triggered disk cache wipe. Returns freed byte count.
    pub fn purge_disk(&self) -> u64 {
        let mut freed: u64 = 0;
        let root = self.resolve_root();
        if let Ok(mut guard) = self.inner.lock() {
            if let Ok(inner) = self.ensure_initialized(&mut guard) {
                freed = inner
                    .conn
                    .query_row("SELECT COALESCE(SUM(byte_len), 0) FROM entries", [], |r| {
                        r.get::<_, i64>(0)
                    })
                    .unwrap_or(0)
                    .max(0) as u64;
                let _ = inner.conn.execute("DELETE FROM entries", []);
            }
        }
        let blobs_dir = root.join("blobs");
        if blobs_dir.exists() {
            let _ = std::fs::remove_dir_all(&blobs_dir);
        }
        let _ = std::fs::create_dir_all(&blobs_dir);
        // Clean up any legacy flat `.bin`/`.mime` files from prior versions.
        if let Ok(rd) = std::fs::read_dir(&root) {
            for entry in rd.flatten() {
                let p = entry.path();
                if p.is_file() {
                    if let Some(ext) = p.extension().and_then(|e| e.to_str()) {
                        if matches!(ext, "bin" | "mime" | "tmp") {
                            let _ = std::fs::remove_file(&p);
                        }
                    }
                }
            }
        }
        freed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_cache_dir(tag: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "elaina_media_disk_cache_{tag}_{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ))
    }

    fn sample_png(extra_len: usize) -> Vec<u8> {
        let mut out = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        out.resize(8 + extra_len, 0xAB);
        out
    }

    fn sample_webp(extra_len: usize) -> Vec<u8> {
        let mut out = b"RIFF\x24\x00\x00\x00WEBP".to_vec();
        out.resize(12 + extra_len, 0xCD);
        out
    }

    #[test]
    fn url_canonicalization_normalizes_and_preserves_signed_query_params() {
        let discord = "HTTPS://CDN.DiscordApp.com:443/attachments/1/2/pic.png?ex=67a1b2&amp;is=67a000&amp;hm=deadbeef#top";
        let canon = canonicalize_url(discord).unwrap();
        assert_eq!(
            canon,
            "https://cdn.discordapp.com/attachments/1/2/pic.png?ex=67a1b2&is=67a000&hm=deadbeef"
        );

        // Strips internal `_r` and `bypass_cache` while keeping upstream `raw=true`.
        let with_retry =
            "https://cdn.jsdelivr.net/gh/foo/bar.png?raw=true&_r=12345&bypass_cache=1#frag";
        assert_eq!(
            canonicalize_url(with_retry).unwrap(),
            "https://cdn.jsdelivr.net/gh/foo/bar.png?raw=true"
        );

        // Same canonical URL with and without default port/fragment produces identical hash.
        let a = canonicalize_url("http://files.catbox.moe:80/abc.webp#v1").unwrap();
        let b = canonicalize_url("HTTP://FILES.CATBOX.MOE/abc.webp?_r=9").unwrap();
        assert_eq!(a, b);
        assert_eq!(sha256_hex(&a), sha256_hex(&b));
    }

    #[test]
    fn magic_byte_sniffing_fixes_extensionless_urls_and_covers_all_media_formats() {
        assert_eq!(
            sniff_media_magic(&sample_png(16)),
            Some(("image/png", MediaKind::Image))
        );
        assert_eq!(
            sniff_media_magic(&[0xFF, 0xD8, 0xFF, 0xE0, 0x00]),
            Some(("image/jpeg", MediaKind::Image))
        );
        assert_eq!(
            sniff_media_magic(&sample_webp(8)),
            Some(("image/webp", MediaKind::Image))
        );
        assert_eq!(
            sniff_media_magic(b"GIF89a\x01\x00"),
            Some(("image/gif", MediaKind::Image))
        );
        assert_eq!(
            sniff_media_magic(b"\x00\x00\x00\x1cftypavif\x00\x00\x00\x00"),
            Some(("image/avif", MediaKind::Image))
        );
        assert_eq!(
            sniff_media_magic(b"BM\x36\x00\x00\x00\x00\x00\x00\x00\x36\x00\x00\x00"),
            Some(("image/bmp", MediaKind::Image))
        );
        assert_eq!(
            sniff_media_magic(&[0x00, 0x00, 0x01, 0x00, 0x01, 0x00]),
            Some(("image/x-icon", MediaKind::Image))
        );
        assert_eq!(
            sniff_media_magic(b"  <svg xmlns=\"http://www.w3.org/2000/svg\"></svg>"),
            Some(("image/svg+xml", MediaKind::Image))
        );
        assert_eq!(
            sniff_media_magic(b"wOF2\x00\x01\x00\x00"),
            Some(("font/woff2", MediaKind::Font))
        );
        assert_eq!(
            sniff_media_magic(b"wOFF\x00\x01\x00\x00"),
            Some(("font/woff", MediaKind::Font))
        );
        assert_eq!(
            sniff_media_magic(b"OTTO\x00\x0c"),
            Some(("font/otf", MediaKind::Font))
        );
        assert_eq!(
            sniff_media_magic(&[0x00, 0x01, 0x00, 0x00, 0x00]),
            Some(("font/ttf", MediaKind::Font))
        );
        assert_eq!(
            sniff_media_magic(b"ID3\x03\x00\x00"),
            Some(("audio/mpeg", MediaKind::Media))
        );
        assert_eq!(
            sniff_media_magic(b"OggS\x00\x02"),
            Some(("audio/ogg", MediaKind::Media))
        );
        assert_eq!(
            sniff_media_magic(b"RIFF\x24\x00\x00\x00WAVE"),
            Some(("audio/wav", MediaKind::Media))
        );
        assert_eq!(
            sniff_media_magic(b"\x00\x00\x00\x18ftypisom\x00\x00\x02\x00"),
            Some(("video/mp4", MediaKind::Media))
        );
        assert_eq!(
            sniff_media_magic(&[0x1A, 0x45, 0xDF, 0xA3, 0x9F]),
            Some(("video/webm", MediaKind::Media))
        );

        // Extensionless image host (e.g., imgbed.hssgmd.xyz/img/12345) with octet-stream -> image/png
        let dir = temp_cache_dir("magic_extless");
        let cache = MediaDiskCache::new_at(dir.clone(), 10 * 1024 * 1024);
        let url = "https://imgbed.hssgmd.xyz/img/abc123";
        let outcome = cache
            .put(url, &sample_png(32), Some("application/octet-stream"), Some("card_1"))
            .unwrap();
        assert!(matches!(
            outcome,
            PutOutcome::Stored {
                media_kind: MediaKind::Image,
                ..
            }
        ));
        let hit = cache.get(url).expect("should hit cached extensionless image");
        assert_eq!(hit.content_type, "image/png");
        assert_eq!(hit.media_kind, MediaKind::Image);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn html_error_and_cloudflare_pages_are_rejected_from_disk_cache() {
        let dir = temp_cache_dir("reject_html");
        let cache = MediaDiskCache::new_at(dir.clone(), 10 * 1024 * 1024);

        let cf_html = b"<!DOCTYPE html><html><head><title>Just a moment...</title></head><body>Cloudflare</body></html>";
        assert!(looks_like_html_document(cf_html));
        assert!(looks_like_error_or_challenge_html(cf_html));

        let res = cache
            .put(
                "https://files.catbox.moe/blocked.png",
                cf_html,
                Some("text/html; charset=utf-8"),
                None,
            )
            .unwrap();
        assert_eq!(res, PutOutcome::RejectedHtml);
        assert!(cache.get("https://files.catbox.moe/blocked.png").is_none());

        // Plain-text 200 OK error on a .png URL is also rejected.
        let res_txt = cache
            .put(
                "https://files.catbox.moe/broken.png",
                b"403 Hotlink Denied",
                Some("text/plain"),
                None,
            )
            .unwrap();
        assert_eq!(res_txt, PutOutcome::RejectedInvalidMedia);
        assert!(cache.get("https://files.catbox.moe/broken.png").is_none());

        let stats = cache.stats();
        assert_eq!(stats.entry_count, 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn persistence_across_restart_and_permanent_media_vs_other_ttl() {
        let dir = temp_cache_dir("persist");
        let img_url = "https://files.catbox.moe/cg_01.webp";
        let css_url = "https://cdn.example.com/theme.css";
        let img_bytes = sample_webp(64);
        let css_bytes = b"body { color: #fff; }";

        {
            let c1 = MediaDiskCache::new_at(dir.clone(), 10 * 1024 * 1024);
            c1.put(img_url, &img_bytes, Some("image/webp"), Some("card_a"))
                .unwrap();
            c1.put(css_url, css_bytes, Some("text/css"), None).unwrap();

            // Backdate both entries by 30 days to verify image stays permanent while CSS expires.
            let old_ts = unix_now_secs() - 30 * 24 * 3600;
            let mut guard = c1.inner.lock().unwrap();
            let inner = c1.ensure_initialized(&mut guard).unwrap();
            inner
                .conn
                .execute(
                    "UPDATE entries SET saved_at = ?1, last_accessed_at = ?1",
                    params![old_ts],
                )
                .unwrap();
        }

        // Fresh handle simulates app restart.
        let c2 = MediaDiskCache::new_at(dir.clone(), 10 * 1024 * 1024);
        let img_hit = c2.get(img_url).expect("verified image must survive >30d (zero TTL)");
        assert_eq!(img_hit.bytes, img_bytes);
        assert_eq!(img_hit.content_type, "image/webp");
        assert_eq!(img_hit.media_kind, MediaKind::Image);
        // Debounced touch refreshed last_accessed_at since it was > 1 hour old.
        assert!(unix_now_secs() - img_hit.last_accessed_at <= 5);

        // Non-media CSS expired after 7 days.
        assert!(c2.get(css_url).is_none());

        let stats = c2.stats();
        assert_eq!(stats.entry_count, 1);
        assert_eq!(stats.image_entries, 1);
        assert_eq!(stats.disk_hits, 1);
        assert_eq!(stats.disk_misses, 1);

        let freed = c2.purge_disk();
        assert_eq!(freed, img_bytes.len() as u64);
        assert!(c2.get(img_url).is_none());
        assert_eq!(c2.stats().entry_count, 0);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn lru_eviction_removes_least_recently_accessed_down_to_watermark() {
        let dir = temp_cache_dir("lru_evict");
        // Budget = 2000 bytes; 90% watermark = 1800 bytes.
        let cache = MediaDiskCache::new_at(dir.clone(), 2000);

        let u1 = "https://img.example.com/1.png";
        let u2 = "https://img.example.com/2.png";
        let u3 = "https://img.example.com/3.png";
        let u4 = "https://img.example.com/4.png";

        // Each PNG is 700 bytes (8 header + 692 payload).
        cache.put(u1, &sample_png(692), Some("image/png"), None).unwrap();
        cache.put(u2, &sample_png(692), Some("image/png"), None).unwrap();

        // Set explicit deterministic timestamps: u2 is oldest (t=100), u1 was touched more recently (t=200).
        {
            let h1 = sha256_hex(&canonicalize_url(u1).unwrap());
            let h2 = sha256_hex(&canonicalize_url(u2).unwrap());
            let mut guard = cache.inner.lock().unwrap();
            let inner = cache.ensure_initialized(&mut guard).unwrap();
            inner
                .conn
                .execute(
                    "UPDATE entries SET last_accessed_at = 200, saved_at = 100 WHERE hash = ?1",
                    params![h1],
                )
                .unwrap();
            inner
                .conn
                .execute(
                    "UPDATE entries SET last_accessed_at = 100, saved_at = 100 WHERE hash = ?1",
                    params![h2],
                )
                .unwrap();
        }

        // Adding u3 (total 2100 > 2000) evicts least-recently-accessed u2 -> remaining 1400 <= 1800.
        cache.put(u3, &sample_png(692), Some("image/png"), None).unwrap();
        assert!(cache.get(u2).is_none(), "oldest-accessed u2 should be evicted");
        assert!(cache.get(u1).is_some(), "recently-accessed u1 should remain");
        assert!(cache.get(u3).is_some(), "newly inserted u3 should remain");

        // Adding u4 (total 2100 > 2000) evicts the next oldest.
        cache.put(u4, &sample_png(692), Some("image/png"), None).unwrap();
        assert!(cache.stats().total_bytes <= 1800);
        assert!(cache.get(u4).is_some());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn delete_by_card_removes_target_rows_and_blobs_without_affecting_other_cards() {
        let dir = temp_cache_dir("delete_by_card");
        let cache = MediaDiskCache::new_at(dir.clone(), DEFAULT_DESKTOP_MAX_BYTES);

        let u_a1 = "https://img.example.com/card_a_1.png";
        let u_a2 = "https://img.example.com/card_a_2.webp";
        let u_b1 = "https://img.example.com/card_b_1.png";
        let u_shared = "https://img.example.com/unscoped.png";

        let PutOutcome::Stored { hash: h_a1, .. } = cache
            .put(u_a1, &sample_png(64), Some("image/png"), Some("card_alpha"))
            .unwrap()
        else {
            panic!("expected stored");
        };
        let PutOutcome::Stored { hash: h_a2, .. } = cache
            .put(u_a2, &sample_webp(64), Some("image/webp"), Some("card_alpha"))
            .unwrap()
        else {
            panic!("expected stored");
        };
        let PutOutcome::Stored { hash: h_b1, .. } = cache
            .put(u_b1, &sample_png(64), Some("image/png"), Some("card_beta"))
            .unwrap()
        else {
            panic!("expected stored");
        };
        cache
            .put(u_shared, &sample_png(64), Some("image/png"), None)
            .unwrap();

        assert!(MediaDiskCache::blob_path(&dir, &h_a1).is_file());
        assert!(MediaDiskCache::blob_path(&dir, &h_a2).is_file());
        assert!(MediaDiskCache::blob_path(&dir, &h_b1).is_file());

        let deleted = cache.delete_by_card("card_alpha").unwrap();
        assert_eq!(deleted, 2);
        assert!(!MediaDiskCache::blob_path(&dir, &h_a1).exists());
        assert!(!MediaDiskCache::blob_path(&dir, &h_a2).exists());
        assert!(cache.get(u_a1).is_none());
        assert!(cache.get(u_a2).is_none());

        // Other cards and unscoped entries remain intact.
        assert!(MediaDiskCache::blob_path(&dir, &h_b1).is_file());
        assert!(cache.get(u_b1).is_some());
        assert!(cache.get(u_shared).is_some());
        assert_eq!(cache.delete_by_card("card_alpha").unwrap(), 0);
        assert_eq!(cache.delete_by_card("  ").unwrap(), 0);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn delete_by_card_is_noop_when_cache_db_does_not_exist() {
        let dir = temp_cache_dir("delete_by_card_empty");
        let cache = MediaDiskCache::new_at(dir.clone(), DEFAULT_DESKTOP_MAX_BYTES);
        assert_eq!(cache.delete_by_card("card_missing").unwrap(), 0);
        assert!(
            !dir.join("index.db").exists(),
            "delete_by_card must not initialize an empty index.db when cache does not exist"
        );
    }
}
