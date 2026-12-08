use regex::Regex;
use serde::{Deserialize, Serialize};
use std::env;
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

const PAGE_READ_MAX_BYTES: usize = 1_500_000;
const PAGE_TEXT_MAX_CHARS: usize = 16_000;
const CACHE_SCHEMA_VERSION: &str = "elaina.browser.page-cache.v1";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebPageReadResult {
    pub version: String,
    pub url: String,
    pub title: String,
    pub text: String,
    pub cached_at_unix: u64,
    pub cache_path: String,
    pub truncated: bool,
}

/// Reuse the currently selected official DeepSeek provider by default.
/// ELAINA_SEARCH_BACKEND=brave preserves the explicit legacy search backend;
/// disabled/off disables network search. Unknown values fail closed.
pub async fn configured_web_search(query: &str, config: &crate::infra::loader::config::RuntimeConfig) -> crate::Result<String> {
    match env::var("ELAINA_SEARCH_BACKEND").unwrap_or_default().trim().to_ascii_lowercase().as_str() {
        "" | "auto" | "deepseek" => crate::infra::providers::deepseek_search::search(config, query).await,
        "brave" => Ok(web_search(query).await),
        "disabled" | "off" => Err(crate::AppError::Config("Web search is disabled".into())),
        _ => Err(crate::AppError::Config("Unsupported search backend (use deepseek or brave)".into())),
    }
}

pub async fn web_search(query: &str) -> String {
    let query_trimmed = query.trim();
    if query_trimmed.is_empty() {
        return "Error executing web search: empty query.".to_string();
    }

    let backend = env::var("ELAINA_SEARCH_BACKEND")
        .unwrap_or_default()
        .to_lowercase();

    match backend.as_str() {
        "brave" => search_brave(query_trimmed).await,
        "" => "Web search is disabled by default. Set ELAINA_SEARCH_BACKEND=brave and ELAINA_SEARCH_API_KEY to enable it (free tier: https://brave.com/search/api/).".to_string(),
        other => format!(
            "Unsupported search backend '{}'. Supported backends: brave. \
             Set ELAINA_SEARCH_BACKEND=brave and ELAINA_SEARCH_API_KEY to enable search.",
            other
        ),
    }
}

/// Fetch a page with a lightweight HTTP client and extract readable text.
///
/// This is the "A" side of the Elaina browser design: cheap, deterministic,
/// cacheable page reading for agent context. It intentionally does not execute
/// JavaScript; pages that require rendering should be opened through the
/// dedicated Elaina browser window.
pub async fn read_web_page(url: &str) -> String {
    match fetch_web_page_result(url).await {
        Ok(result) => match write_page_cache(&result) {
            Ok(cache_path) => {
                let mut result = result;
                result.cache_path = cache_path.display().to_string();
                format_page_read_result(&result)
            }
            Err(error) => {
                let mut rendered = format_page_read_result(&result);
                rendered.push_str(&format!("\n\nCache: not written ({})", error));
                rendered
            }
        },
        Err(message) => message,
    }
}

pub async fn clip_web_page_to_world(url: &str, note: Option<&str>) -> String {
    let result = match fetch_web_page_result(url).await {
        Ok(result) => result,
        Err(message) => return message,
    };
    let cache_status = match write_page_cache(&result) {
        Ok(cache_path) => format!("Cached page text at {}", cache_path.display()),
        Err(error) => format!("Page text cache was not written: {}", error),
    };
    let content = build_web_clip_content(&result, note, &cache_status);

    match super::world_artifacts::write_world_artifact_record(
        "web_clip",
        &result.title,
        &content,
        Some(&result.url),
        None,
    ) {
        Ok(path) => format!(
            "Saved web page as Elaina World web_clip: {}\nTitle: {}\nURL: {}\nTruncated: {}\n{}",
            path, result.title, result.url, result.truncated, cache_status
        ),
        Err(error) => format!("Error saving web page as Elaina World web_clip: {}", error),
    }
}

async fn fetch_web_page_result(url: &str) -> Result<WebPageReadResult, String> {
    let url = match normalize_http_url(url) {
        Ok(url) => url,
        Err(message) => return Err(message),
    };

    let client = match reqwest::Client::builder()
        .user_agent("ElainaBrowser/0.1 (+local companion assistant)")
        .redirect(reqwest::redirect::Policy::limited(5))
        .build()
    {
        Ok(c) => c,
        Err(e) => return Err(format!("Error building HTTP client: {}", e)),
    };

    let response = match client.get(url.clone()).send().await {
        Ok(response) => response,
        Err(error) => return Err(format!("Error reading web page: {}", error)),
    };

    let status = response.status();
    if !status.is_success() {
        return Err(format!("Error reading web page: HTTP {}", status));
    }

    let content_type = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
        .to_lowercase();

    let bytes = match response.bytes().await {
        Ok(bytes) => bytes,
        Err(error) => return Err(format!("Error reading page body: {}", error)),
    };

    let byte_truncated = bytes.len() > PAGE_READ_MAX_BYTES;
    let body = String::from_utf8_lossy(&bytes[..bytes.len().min(PAGE_READ_MAX_BYTES)]).to_string();
    let (title, text) = if content_type.contains("html") || looks_like_html(&body) {
        extract_readable_html(&body)
    } else {
        ("Untitled".to_string(), normalize_whitespace(&body))
    };

    let (text, text_truncated) = truncate_chars(&text, PAGE_TEXT_MAX_CHARS);
    Ok(WebPageReadResult {
        version: CACHE_SCHEMA_VERSION.to_string(),
        url: url.to_string(),
        title,
        text,
        cached_at_unix: unix_now(),
        cache_path: String::new(),
        truncated: byte_truncated || text_truncated,
    })
}

pub async fn extract_web_links(url: &str) -> String {
    let url = match normalize_http_url(url) {
        Ok(url) => url,
        Err(message) => return message,
    };
    let client = match reqwest::Client::builder()
        .user_agent("ElainaBrowser/0.1 (+local companion assistant)")
        .redirect(reqwest::redirect::Policy::limited(5))
        .build()
    {
        Ok(c) => c,
        Err(e) => return format!("Error building HTTP client: {}", e),
    };
    let html = match client.get(url.clone()).send().await {
        Ok(response) => match response.text().await {
            Ok(text) => text,
            Err(error) => return format!("Error reading page body: {}", error),
        },
        Err(error) => return format!("Error reading web page: {}", error),
    };

    static LINK_RE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    static TAG_RE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let link_re = LINK_RE.get_or_init(|| {
        Regex::new("(?is)<a\\s+[^>]*href=[\"']([^\"']+)[\"'][^>]*>(.*?)</a>")
            .expect("link regex compiles")
    });
    let tag_re = TAG_RE.get_or_init(|| Regex::new("(?is)<[^>]+>").expect("tag regex compiles"));
    let mut links = Vec::new();
    for captures in link_re.captures_iter(&html).take(80) {
        let raw_href = captures.get(1).map(|m| m.as_str()).unwrap_or("").trim();
        if raw_href.is_empty() || raw_href.starts_with('#') || raw_href.starts_with("javascript:") {
            continue;
        }
        let absolute = match url.join(raw_href) {
            Ok(url) if matches!(url.scheme(), "http" | "https") => url,
            _ => continue,
        };
        let raw_label = captures.get(2).map(|m| m.as_str()).unwrap_or("");
        let label = normalize_whitespace(&decode_html_entities(&tag_re.replace_all(raw_label, " ")));
        links.push(format!(
            "- {}{}",
            absolute,
            if label.is_empty() {
                String::new()
            } else {
                format!(" — {}", label)
            }
        ));
    }

    if links.is_empty() {
        "No links found.".to_string()
    } else {
        links.join("\n")
    }
}

pub fn validate_browser_url(url: &str) -> Result<String, String> {
    normalize_http_url(url).map(|url| url.to_string())
}

pub fn clear_browser_page_cache() -> std::io::Result<(PathBuf, usize)> {
    let cache_dir = browser_cache_dir();
    if !cache_dir.exists() {
        return Ok((cache_dir, 0));
    }

    let mut removed = 0;
    for entry in fs::read_dir(&cache_dir)? {
        let entry = entry?;
        if entry.file_type()?.is_file() {
            fs::remove_file(entry.path())?;
            removed += 1;
        }
    }
    Ok((cache_dir, removed))
}

async fn search_brave(query: &str) -> String {
    let api_key = match env::var("ELAINA_SEARCH_API_KEY") {
        Ok(k) if !k.is_empty() => k,
        _ => {
            return "Brave Search is selected but ELAINA_SEARCH_API_KEY is not set. \
                    Get a free key at https://brave.com/search/api/"
                .to_string()
        }
    };

    static BRAVE_CLIENT: std::sync::OnceLock<reqwest::Client> = std::sync::OnceLock::new();
    let client = BRAVE_CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .pool_idle_timeout(std::time::Duration::from_secs(60))
            .build()
            .expect("Brave search HTTP client")
    });

    let resp = match client
        .get("https://api.search.brave.com/res/v1/web/search")
        .header("Accept", "application/json")
        .header("Accept-Encoding", "gzip")
        .header("X-Subscription-Token", &api_key)
        .query(&[("q", query), ("count", "4")])
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => return format!("Error executing search request: {}", e),
    };

    let body: serde_json::Value = match resp.json().await {
        Ok(v) => v,
        Err(e) => return format!("Error parsing search response: {}", e),
    };

    let web_results = match body["web"]["results"].as_array() {
        Some(arr) => arr,
        None => return "No results found.".to_string(),
    };

    let mut results = Vec::new();
    for item in web_results.iter().take(4) {
        let title = item["title"].as_str().unwrap_or("No Title");
        let snippet = item["description"].as_str().unwrap_or("");
        let url = item["url"].as_str().unwrap_or("");
        results.push(format!(
            "Title: {}\nSummary: {}\nURL: {}",
            title, snippet, url
        ));
    }

    if results.is_empty() {
        "No results found.".to_string()
    } else {
        results.join("\n\n")
    }
}

fn normalize_http_url(raw: &str) -> Result<reqwest::Url, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Error: URL cannot be empty.".to_string());
    }
    let url =
        reqwest::Url::parse(trimmed).map_err(|error| format!("Error: invalid URL: {}", error))?;
    match url.scheme() {
        "http" | "https" => Ok(url),
        other => Err(format!(
            "Error: unsupported URL scheme '{}'. Only http and https are allowed.",
            other
        )),
    }
}

fn looks_like_html(body: &str) -> bool {
    let lower = body
        .get(..body.len().min(512))
        .unwrap_or(body)
        .to_lowercase();
    lower.contains("<html") || lower.contains("<body") || lower.contains("<!doctype html")
}

fn extract_readable_html(html: &str) -> (String, String) {
    static TITLE_RE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    static STRIP_RES: std::sync::OnceLock<[Regex; 5]> = std::sync::OnceLock::new();
    static BLOCK_RE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    static TAG_RE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();

    let title_re =
        TITLE_RE.get_or_init(|| Regex::new("(?is)<title[^>]*>(.*?)</title>").expect("title regex"));
    let title = title_re
        .captures(html)
        .and_then(|captures| captures.get(1).map(|m| decode_html_entities(m.as_str())))
        .map(|title| normalize_whitespace(&title))
        .filter(|title| !title.is_empty())
        .unwrap_or_else(|| "Untitled".to_string());

    let strip_res = STRIP_RES.get_or_init(|| {
        [
            Regex::new("(?is)<script[^>]*>.*?</script>").expect("script regex"),
            Regex::new("(?is)<style[^>]*>.*?</style>").expect("style regex"),
            Regex::new("(?is)<noscript[^>]*>.*?</noscript>").expect("noscript regex"),
            Regex::new("(?is)<svg[^>]*>.*?</svg>").expect("svg regex"),
            Regex::new("(?is)<!--.*?-->").expect("comment regex"),
        ]
    });
    let mut cleaned = html.to_string();
    for re in strip_res {
        cleaned = re.replace_all(&cleaned, " ").into_owned();
    }

    let block_re = BLOCK_RE.get_or_init(|| {
        Regex::new("(?is)</(p|div|section|article|main|header|footer|li|h[1-6]|tr)>")
            .expect("block regex")
    });
    cleaned = block_re.replace_all(&cleaned, "\n").into_owned();
    let tag_re = TAG_RE.get_or_init(|| Regex::new("(?is)<[^>]+>").expect("tag regex"));
    cleaned = tag_re.replace_all(&cleaned, " ").into_owned();

    let text = normalize_whitespace(&decode_html_entities(&cleaned));
    (title, text)
}

fn decode_html_entities(input: &str) -> String {
    input
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
}

fn normalize_whitespace(input: &str) -> String {
    let mut output = String::with_capacity(input.len());
    let mut last_was_space = false;
    let mut newline_count = 0;

    for ch in input.chars() {
        if ch == '\n' || ch == '\r' {
            if newline_count < 2 {
                output.push('\n');
            }
            newline_count += 1;
            last_was_space = false;
        } else if ch.is_whitespace() {
            if !last_was_space {
                output.push(' ');
            }
            last_was_space = true;
            newline_count = 0;
        } else {
            output.push(ch);
            last_was_space = false;
            newline_count = 0;
        }
    }

    output
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

fn truncate_chars(input: &str, max_chars: usize) -> (String, bool) {
    let mut output = String::new();
    for (index, ch) in input.chars().enumerate() {
        if index >= max_chars {
            return (output, true);
        }
        output.push(ch);
    }
    (output, false)
}

fn format_page_read_result(result: &WebPageReadResult) -> String {
    format!(
        "Title: {}\nURL: {}\nTruncated: {}\nCache: {}\n\n{}",
        result.title, result.url, result.truncated, result.cache_path, result.text
    )
}

fn build_web_clip_content(
    result: &WebPageReadResult,
    note: Option<&str>,
    cache_status: &str,
) -> String {
    let mut content = String::new();
    if let Some(note) = note.map(str::trim).filter(|note| !note.is_empty()) {
        content.push_str("## Elaina Note\n\n");
        content.push_str(note);
        content.push_str("\n\n");
    }
    content.push_str("## Capture Metadata\n\n");
    content.push_str(&format!("- URL: {}\n", result.url));
    content.push_str(&format!("- Truncated: {}\n", result.truncated));
    content.push_str(&format!("- Cache: {}\n\n", cache_status));
    content.push_str("## Captured Text\n\n");
    content.push_str(&result.text);
    content
}

fn write_page_cache(result: &WebPageReadResult) -> std::io::Result<PathBuf> {
    let cache_dir = browser_cache_dir();
    fs::create_dir_all(&cache_dir)?;
    let cache_path = cache_dir.join(format!("{}.json", fnv1a_64_hex(&result.url)));
    let mut cached = result.clone();
    cached.cache_path = cache_path.display().to_string();
    let json = serde_json::to_string_pretty(&cached).map_err(std::io::Error::other)?;
    let mut file = fs::File::create(&cache_path)?;
    file.write_all(json.as_bytes())?;
    Ok(cache_path)
}

fn browser_cache_dir() -> PathBuf {
    crate::infra::loader::paths::get_elaina_world_dir()
        .join("Browser")
        .join("page_cache")
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or_default()
}

fn fnv1a_64_hex(input: &str) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in input.as_bytes() {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn html_extraction_removes_script_and_keeps_title() {
        let html = r#"
            <html><head><title>Test &amp; Page</title><script>secret()</script></head>
            <body><h1>Hello</h1><p>World&nbsp;again.</p></body></html>
        "#;

        let (title, text) = extract_readable_html(html);

        assert_eq!(title, "Test & Page");
        assert!(text.contains("Hello"));
        assert!(text.contains("World again."));
        assert!(!text.contains("secret"));
    }

    #[test]
    fn browser_url_allows_only_http_and_https() {
        assert!(validate_browser_url("https://example.com").is_ok());
        assert!(validate_browser_url("http://example.com").is_ok());
        assert!(validate_browser_url("file:///C:/secret.txt").is_err());
    }

    #[test]
    fn web_clip_content_keeps_note_metadata_and_text() {
        let result = WebPageReadResult {
            version: CACHE_SCHEMA_VERSION.to_string(),
            url: "https://example.com".to_string(),
            title: "Example".to_string(),
            text: "Readable body".to_string(),
            cached_at_unix: 1,
            cache_path: String::new(),
            truncated: false,
        };

        let content = build_web_clip_content(&result, Some("Remember the layout."), "cached");

        assert!(content.contains("## Elaina Note"));
        assert!(content.contains("Remember the layout."));
        assert!(content.contains("- URL: https://example.com"));
        assert!(content.contains("Readable body"));
    }
}
