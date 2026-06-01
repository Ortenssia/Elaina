# Elaina Browser Design

## Goal

Elaina uses a two-layer browser design:

- **A: lightweight search and page reading** for cheap agent context.
- **B: dedicated browser window** for visual or JavaScript-heavy pages.

The two layers are intentionally separate. `web_search` should stay fast and low-memory; the browser window is only opened when Elaina or the user explicitly needs visual inspection.

## A: Lightweight Page Reader

Agent tools:

- `web_search(query)` searches through the configured backend. Current backend: Brave Search API via `ELAINA_SEARCH_BACKEND=brave` and `ELAINA_SEARCH_API_KEY`.
- `read_web_page(url)` fetches an `http` or `https` page through `reqwest`, strips scripts/styles/SVG/comments, extracts title and readable text, and writes a JSON cache file.
- `extract_web_links(url)` extracts public `http` or `https` links from a page without JavaScript execution.
- `clear_browser_page_cache()` clears the text cache.

Storage:

- Cache path: `Characters/Elaina/World/Browser/page_cache`.
- Cache format: one JSON file per URL, keyed by stable FNV-1a hash.
- Page body read limit: 1.5 MB.
- Agent text limit: 16,000 characters.
- Elaina-owned browser/page-reader artifacts live under `Characters/Elaina/World`.
- Memory remains owned by Memora / the existing memory repository; `World` is for external artifacts such as captured web notes, self-written notes, drawings, browser cache/profile data, and other files Elaina creates through her actions.
- Durable action artifacts are stored under `Characters/Elaina/World/Artifacts`, with `note`, `web_clip`, `drawing`, `observation`, and `draft` as the initial artifact kinds.
- `clip_web_page_to_world(url, note?)` turns a lightweight page read into a durable `web_clip` World artifact.
- `search_world_artifacts(query, kind?, limit?)` retrieves saved World artifacts by keyword; it does not search Memora memory.
- `settings_read { scope: "world_artifacts" }` gives action plans structured context from explicit artifact paths, a query, or list mode.

Expected cost:

- Package size impact: minimal, no bundled Chromium.
- Runtime memory: low; only HTTP buffers and extracted text are held.
- Disk growth: bounded by page cache. The UI exposes a cache clear button in Settings -> Extensions -> Elaina 观测镜.

Limitations:

- Does not execute JavaScript.
- Does not preserve login sessions.
- Dynamic sites should be opened in the dedicated browser window.

## B: Dedicated Browser Window

Agent/UI entry points:

- `open_elaina_browser(url, title?)` emits a UI event requesting the browser.
- `close_elaina_browser()` emits a UI event closing the browser.
- `commandBus.openElainaBrowser({ url, title })` opens the same surface from the frontend.

Runtime behavior:

- Window id: `browser.elaina`.
- Only `http` and `https` URLs are accepted.
- External URLs are only allowed for `browser.elaina`; normal managed windows continue to load app URLs.
- The window uses Tauri/WebView2 on Windows, not a bundled Chromium runtime.
- The browser has an isolated WebView data directory: `Characters/Elaina/World/Browser/elaina_profile`.

Expected cost:

- Package size impact: small on Windows because WebView2 is provided by the system/runtime.
- Runtime memory: roughly one WebView process group; expect about 100-300 MB for ordinary pages and more for heavy sites.
- Disk growth: profile cookies/cache/local storage can grow from tens to hundreds of MB. This is intentionally isolated from the user's main browser.

Safety model:

- `file:`, `data:`, custom schemes, and arbitrary app windows are rejected by the browser opener.
- Browser profile is separate from the user's primary browser profile.
- Search/page-read cache can be cleared without touching the browser profile.
- Elaina's self-managed TODO board is stored at `Characters/Elaina/World/TODO.md`, not at the workspace root.
- Proactive scheduler state is stored at `Characters/Elaina/World/Runtime/scheduler_state.json`; old `Data/Runtime/scheduler_state.json` is migrated on first runtime start if the World copy is missing.
- Long-term memory, dialogue memory, and memory-derived ledgers are not stored in `World`; they stay in Memora / the configured memory repository.
- `write_world_artifact`, `list_world_artifacts`, `read_world_artifact`, and `search_world_artifacts` are restricted to `Characters/Elaina/World/Artifacts`; they are not a general filesystem or memory API.
- Action plans may reference World artifacts through `ActionPlan.world_artifacts`; the runtime injects them through a `world_artifact_context` step before downstream action steps.
- Future actions that type, submit forms, download files, or reuse credentials should go through explicit user approval and security audit.

## Current Integration

Implemented:

- Brave-backed `web_search`.
- `read_web_page` tool with text cache.
- `extract_web_links` tool.
- `clear_browser_page_cache` tool and settings command.
- `open_elaina_browser` / `close_elaina_browser` tools emitting UI events.
- `clip_web_page_to_world` for durable `web_clip` capture from the lightweight reader.
- `write_world_artifact`, `list_world_artifacts`, and `read_world_artifact` for Elaina-created World artifacts.
- `search_world_artifacts` for keyword retrieval across saved World artifacts.
- `ActionPlan.world_artifacts` and `world_artifact_context` for using saved artifacts inside task/action-plan loops.
- Frontend UI-event bridge that opens `browser.elaina`.
- Settings -> Extensions -> Elaina 观测镜 manual URL opener and page-cache clear button.
- Tauri window manager support for external `http/https` URLs only on `browser.elaina`.

Not yet implemented:

- DOM extraction or screenshots from the dedicated browser back into the agent loop.
- Browser profile size reporting and profile clear.
- User-confirmed form submission/download automation.
