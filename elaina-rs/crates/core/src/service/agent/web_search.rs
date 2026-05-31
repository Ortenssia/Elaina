use std::env;

/// Search the web using a configured backend.
///
/// ## Backend selection
///
/// The backend is chosen via the `ELAINA_SEARCH_BACKEND` environment variable:
/// - `brave` — Brave Search API (free tier: 2,000 queries/month).
///   Requires `ELAINA_SEARCH_API_KEY`.
/// - unset or empty — web search is disabled; returns a configuration hint.
///
/// No third-party HTML scraping is used. Without an explicit API key the
/// function returns a clear message so the operator can enable search
/// deliberately.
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

async fn search_brave(query: &str) -> String {
    let api_key = match env::var("ELAINA_SEARCH_API_KEY") {
        Ok(k) if !k.is_empty() => k,
        _ => {
            return "Brave Search is selected but ELAINA_SEARCH_API_KEY is not set. \
                    Get a free key at https://brave.com/search/api/"
                .to_string()
        }
    };

    let client = match reqwest::Client::builder().build() {
        Ok(c) => c,
        Err(e) => return format!("Error building HTTP client: {}", e),
    };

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
