# Browsing, Search & Weather Integration Plan

## Purpose

Integrate search configuration into the Settings UI, add SearXNG as the default
zero-config search backend, route "weather" keywords to the dedicated weather API
instead of generic web search, and refactor web_search into a config-backed service.

## Decisions from Design Review

| Decision | Choice |
|---|---|
| Search backends | `searxng` (default, local) + `brave` (fallback, free tier) |
| Search config location | `LumosConfig` in `RuntimeConfig`, editable in Settings → Lumos |
| Web search refactor | `WebSearchService` struct holding config (Option B) |
| Weather keyword routing | Detect in service.rs → call `query_weather` → pass to prompt builder |
| Weather in prompt | New `weather_context: &str` param on `build_dialogue_prompt` |

## Architecture Context

Documents read:
- `crates/core/src/service/agent/web_search.rs` — current free-function impl, 532 lines, 4 tests
- `crates/core/src/service/dialogue/service.rs:479-522` — keyword matching, web_search call
- `crates/core/src/service/dialogue/prompt_builder.rs` — prompt assembly, time context injection
- `crates/core/src/service/agent/capabilities.rs:518-577` — WebSearchCapability
- `crates/core/src/infra/loader/bootstrap.rs:239-259` — capability registration
- `crates/core/src/service/weather.rs` — existing weather API capability
- `crates/core/src/infra/loader/config.rs` — LumosConfig struct
- `crates/core/src/runtime/settings/life.rs` — weather dispatch

## Scope

In scope:
- Add `search_backend`, `searxng_url`, `brave_api_key` to `LumosConfig`
- Refactor free functions → `WebSearchService` struct
- Add SearXNG search implementation
- Route "weather" keyword → `query_weather` + inject into prompt
- Add `weather_context` parameter to `build_dialogue_prompt`
- Wire config through capability/dialogue call sites
- Expose search config in Settings → Lumos tab

Out of scope:
- Changing other browsing functions (read_web_page, extract_links, clip, cache) — they stay as free functions
- OpenAI/DeepSeek-based search
- Multi-turn conversational search follow-up

## Affected Surfaces

| File | Change |
|---|---|
| `infra/loader/config.rs` | Add search fields to `LumosConfig` |
| `service/agent/web_search.rs` | Add `WebSearchService` struct + `search_searxng()` + SearXNG impl |
| `service/agent/capabilities.rs` | `WebSearchCapability` holds `WebSearchService` |
| `service/dialogue/service.rs` | Extract "天气" from search keywords → call weather API; pass weather_context |
| `service/dialogue/prompt_builder.rs` | Add `weather_context: Option<&str>` param; inject into system prompt |
| `runtime/settings/life.rs` | `query_weather` → also pass LumosConfig lat/lon |
| `infra/loader/bootstrap.rs` | Pass config to `WebSearchCapability` |
| `Web/src/UI/Settings/SettingsTabLumos.tsx` | Search backend selector + SearXNG URL + Brave key inputs |
| `Web/src/Service/commandBus.ts` | Expose new search config fields |

## Implementation Direction

### Step 1: Add search config fields to LumosConfig

**File**: `crates/core/src/infra/loader/config.rs`

```rust
// Add to LumosConfig:
#[serde(default = "default_search_backend")]
pub search_backend: String,        // "searxng" | "brave"
#[serde(default = "default_searxng_url")]
pub searxng_url: String,           // "http://127.0.0.1:8080"
#[serde(default)]
pub brave_api_key: Option<String>, // Brave API key, fallback backend

fn default_search_backend() -> String { "searxng".into() }
fn default_searxng_url() -> String { "http://127.0.0.1:8080".into() }
```

Update `LumosConfig::default()`.

**Verification**: `cargo check`, config round-trip test.

**Commit checkpoint**: verify → commit
- Message: `feat(core): add search config fields to LumosConfig`

---

### Step 2: Refactor web_search to WebSearchService

**File**: `crates/core/src/service/agent/web_search.rs`

Convert `web_search()` free function to method on `WebSearchService`:

```rust
pub struct WebSearchService {
    backend: String,       // "searxng" | "brave"
    searxng_url: String,
    brave_api_key: Option<String>,
}

impl WebSearchService {
    pub fn from_config(config: &LumosConfig) -> Self { ... }

    pub async fn search(&self, query: &str) -> String {
        // Priority: searxng → brave → error
        match self.backend.as_str() {
            "searxng" => self.search_searxng(query).await,
            "brave" => match &self.brave_api_key {
                Some(key) if !key.is_empty() => search_brave(query, key).await,
                _ => "Brave search is selected but no API key is configured. ...".into(),
            },
            _ => format!("Unknown search backend '{}'.", self.backend),
        }
    }

    async fn search_searxng(&self, query: &str) -> String {
        // POST {searxng_url}/search?format=json&q={query}
        // → extract title, snippet, url from JSON results
        // On connection failure → try brave fallback
    }
}
```

Keep the old `web_search()` free function as a thin wrapper for backward compat
during migration, then remove after call sites are updated.

**Verification**: Add SearXNG response parsing test. `cargo test --lib web_search`.

**Commit checkpoint**: verify → commit
- Message: `refactor(core): extract WebSearchService from web_search free functions`

---

### Step 3: Wire WebSearchService through call sites

Update:
- `capabilities.rs` — `WebSearchCapability` holds `WebSearchService` (constructed with config from bootstrap)
- `bootstrap.rs` — pass `config.lumos` to `WebSearchCapability::new()`
- `service.rs` — dialogue keyword handler creates `WebSearchService` from config

**Verification**: `cargo check`

**Commit checkpoint**: verify → commit
- Message: `refactor(core): wire WebSearchService through capability and dialogue`

---

### Step 4: Route "天气" keyword to weather API + inject into prompt

**4a. service.rs**: Remove "天气" from `search_keywords`. Add weather detection:
```rust
let has_weather_intent = weather_keywords.iter().any(|kw| prompt_lower.contains(kw));
// weather_keywords: ["天气", "weather", "气温", "温度", "下雨", "下雪", "刮风", "湿度"]
let mut weather_context = String::new();
if has_weather_intent {
    let lat = config.lumos.weather_latitude.unwrap_or(31.2);
    let lon = config.lumos.weather_longitude.unwrap_or(121.4);
    let service = crate::service::weather::WeatherService::new();
    if let Ok(conditions) = service.query_current(lat, lon, imperial).await {
        weather_context = crate::service::weather::weather_context_string(&conditions);
    }
}
```

**4b. prompt_builder.rs**: Add `weather_context: &str` parameter:
```rust
pub fn build_dialogue_prompt(
    ..., weather_context: &str) -> DialoguePrompt { ... }
```

In system prompt, after the time-awareness line, add weather when available:
```rust
if !weather_context.is_empty() {
    system_prompt.push_str(&format!("- 天气感知: {}\n", weather_context));
}
```

Update 3 call sites in service.rs, update prompt tests.

**Verification**: `cargo test --lib prompt_builder`

**Commit checkpoint**: verify → commit
- Message: `feat(core): route weather keyword to weather API, inject into prompt`

---

### Step 5: Add search config to Lumos settings UI

**File**: `Web/src/UI/Settings/SettingsTabLumos.tsx`

Add a new panel "Search & Web / 搜索与网络":
- Search backend dropdown: SearXNG / Brave
- SearXNG URL input (visible when SearXNG selected)
- Brave API Key input (password field, visible when Brave selected)

**File**: `Web/src/Service/commandBus.ts`
- The search fields are already in `LumosConfig` inside `RuntimeConfig`.
  Read/write through existing `getRuntimeConfig`/`saveRuntimeConfig` — no new commands needed.

**Verification**: `npm run build`, open Settings → Lumos → see search config panel.

**Commit checkpoint**: verify → commit
- Message: `feat(ui): add search backend config to Lumos settings tab`

---

### Step 6: Rebuild and verify

```bash
cd elaina-rs/Web && npm run build
cd elaina-rs/crates/tauri && cargo build --release
```

- [ ] Default search backend is searxng (local)
- [ ] "天气" keyword calls weather API, not web search
- [ ] Weather appears in dialogue prompt
- [ ] Search config visible and editable in Lumos settings
- [ ] Agent can call web_search capability with config

**Commit checkpoint**: If issues, return to relevant step; if all pass, plan closed.

---

## Verification Plan

### Static checks
```bash
cargo check --workspace
cargo test --lib web_search
cargo test --lib prompt_builder
cd elaina-rs/Web && npm run build
```

### Runtime verification
| Scenario | Expected |
|---|---|
| Say "今天天气怎么样" | Weather API called, result in prompt, no web search triggered |
| Say "搜索 Rust 最新版本" | SearXNG called, web results as audio context |
| SearXNG not running | Falls back to Brave (if key set), else clear error |
| Settings → Lumos → Search | Backend selector + URL/key fields |

## Rollback / Risks

- **Risk 1**: SearXNG not running locally → clear error, fallback works if Brave key set.
- **Risk 2**: `build_dialogue_prompt` signature change breaks existing tests.
- **Risk 3**: SearXNG response format may vary by version. Use `format=json`, handle missing fields.
- **Rollback**: Each step independent; `git revert`.

## Result Record

Changed: Pending implementation.
Verified: Pending implementation.
Problems encountered: Pending implementation.
Remaining risks: Pending implementation.
Commit: Pending implementation.
