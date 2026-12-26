# Theater Tavern Compatibility Runtime & Performance Architecture Plan

**Status**: Stages 1–3 Complete (2026-12-10); Foreground User Acceptance Pending.
**Aligned With**: [ENGINEERING_GUIDE.md](../ENGINEERING_GUIDE.md), [THEATER_PRESET_WORLDBOOK_CODEX_PLAN.md](./THEATER_PRESET_WORLDBOOK_CODEX_PLAN.md), and [PERFORMANCE_OPTIMIZATION_AND_RENDERER_PLAN.md](./PERFORMANCE_OPTIMIZATION_AND_RENDERER_PLAN.md).

## Scope

Decouple Theater (`《妮可冒险谭》`) rendering and SillyTavern card-frontend compatibility into a deterministic, performance-bounded runtime so users can play pure-text, light-frontend, and mainstream `JS-Slash-Runner` / MVU heavy-frontend cards inside Elaina without opening SillyTavern, while preserving the Grimoire outer shell and desktop companion resource discipline.

This plan explicitly targets **both capability and performance**:

1. **Dual-Pipeline Render Routing (`Grimoire` vs `TavernCompat`)**:
   - Stop running heuristic status-panel disassembly and Grimoire prose rewriting on top of card-authored HTML/CSS/JS frontends.
   - Persist per-card render mode preferences (`Auto` | `Grimoire` | `TavernCompat`) in `TheaterCatalog` with an instant header toggle.
   - Route plain-text and MVU-only cards through `GrimoirePageRenderer` (parchment prose, drop-caps, worldbook glosses, structured MVU status dossier — zero iframe overhead).
   - Route light-frontend and heavy-frontend cards through `TavernCompatRenderer` (`raw prose -> markdownOnly regexes -> Markdown/HTML -> SandboxHost`) while keeping the Grimoire shell (catalog drawer, notes, codex, branch tree, composer).
2. **Isolated Local Sandbox Protocol & Compiled Bridge (`crates/tauri` + `Web/src/Sandbox/`)**:
   - Replace the 836-line inline string template (`buildSandboxedSrcDoc`) in `TheaterHtmlWidget.tsx` with a real multi-entry Vite TypeScript build (`dist/sandbox/host.html` + `bridge.js`).
   - Serve the sandbox host and lazy-loaded local vendor runtimes (`jQuery`, `Vue 3`, `Lodash`, `Toastr`, `js-yaml`, `marked`, compact icon CSS without multi-hundred-KB full icon font packs) from an asynchronous, `GET`-only Tauri custom URI scheme (`elaina-sandbox`) backed by Tauri's embedded `AssetResolver` (never direct relative disk reads), eliminating public CDN flakiness and `Origin: null` failures (`localStorage`, ES modules, relative paths, CORS).
   - Add a bounded, LRU-cached, async `GET /proxy?url=...` endpoint under `elaina-sandbox` for remote static card templates (`$.load(url)`, remote CSS/JS) with explicit sandbox-side URL rewriting / `fetch` / `XMLHttpRequest` / `jQuery.ajax` routing, strict timeout/size/memory caps, and hardened SSRF checks (validating resolved IPs at connect/DNS time and on every redirect hop).
   - Maintain strict cross-origin isolation between the sandbox origin and the Tauri app origin while keeping HTTP/HTTPS scheme levels aligned (preventing mixed-content blocking on Android WebView); verify zero `__TAURI_INTERNALS__` exposure in the sandbox frame and enforce an explicit `postMessage` JSON-RPC whitelist.
   - Prefer clean iframe reload/recreation on page/turn transitions (fast via local `immutable` cache, zero leaked card closures/listeners/timers) over fragile in-place JS side-effect cleanup, reserving `postMessage` updates for same-turn reactive state patches.
3. **Standardized `TavernBridge` Host Layer & Bounded `SlashEngine` (`crates/core`)**:
   - Extract dedicated modules (`crates/core/src/runtime/theater_bridge.rs` and `crates/core/src/service/performance/slash_engine.rs`) instead of expanding the 7,540-line `theater.rs`.
   - Expose only a small, fixed set of **coarse-grained batch RPCs** across Rust/Tauri/Host (`variables.batch`, `messages.batch`, `lorebook.batch`, `slash.exec`, host events) and absorb the dozens of `JS-Slash-Runner` / `TavernHelper` method aliases and argument overloads strictly inside `Web/src/Sandbox/tavernHelper.ts`:
     1. Unified four-scope variables (`global` / `chat` / `message` / `character`) synchronized with MVU `stat_data`.
     2. Active-branch message floor CRUD (`getChatMessages`, `setChatMessages`, `createChatMessages`, `deleteChatMessages`, `getLastMessageId`).
     3. Dynamic worldbook entry CRUD (`getCharWorldbookNames`, `getLorebookEntries`, `setLorebookEntries`, `createLorebookEntries`, `deleteLorebookEntries`) that immediately feeds the next `build_turn_assembly`.
     4. Strictly bounded ST Slash Command parser (`|` pipes, named args, `/send`, `/sendas`, `/trigger`, `/setvar`, `/getvar`, `/addvar`, `/echo`, `/hide`, `/unhide`, `/sys`) serialized through `SessionInFlightGuard` (explicit non-goal: full STscript closures/control-flow VM).
     5. Standard host event bus (`eventOn`, `eventOnce`, `eventEmit`, `tavern_events`: `MESSAGE_RECEIVED`, `GENERATION_STARTED`, `GENERATION_ENDED`, `VARIABLES_UPDATED`, `LOREBOOK_UPDATED`).
4. **Diagnostics & One-Click Escape Hatch**:
   - Wrap `TavernHelper` / `SillyTavern` in a `Proxy` diagnostic collector alongside `window.onerror`, `unhandledrejection`, and resource-load traps.
   - Surface a subtle status indicator on sandbox frames exposing missing APIs, failed remote URLs, or script exceptions, paired with a one-click fallback to `Grimoire` plain-text mode.

## Performance & Resource Budgets

Every implementation stage must obey the following hard budgets:

| Budget Dimension | Hard Constraint | Enforcement Mechanism |
|---|---|---|
| Concurrent live sandbox iframes | Desktop `<= 2` per Theater window (`1` primary + optional `1` status modal); Mobile/Android `<= 1` (primary view and status modal mutually exclusive); `0` in `Grimoire` mode or when Theater is closed | Paginated single-turn mounting with platform-configurable cap; deterministic iframe reload/recreation on turn/card switch backed by `immutable` local cache so card-authored JS timers/listeners/closures never accumulate |
| Companion startup & main window impact | `0 KB` added to main bundle; `0 ms` startup regression | Sandbox `bridge.js` and `vendor/*` live strictly in a separate Vite entry + `elaina-sandbox` protocol; never imported by `main`, `settings`, or `Grimoire` mode |
| Local vendor footprint & parse cost | `<= 700 KB` compressed total across all bundled vendor libraries; zero unrequested runtime parsing | Static minified builds served with `Cache-Control: public, max-age=31536000, immutable`; strict per-card lazy script injection (critical for mobile WebView JS parse/compile latency) |
| Streaming CPU cost | `0` sandbox re-renders or full `markdownOnly` passes during live token streaming | Stream into lightweight throttled prose preview; run `markdownOnly` + `SandboxHost` render strictly once on `GENERATION_ENDED` |
| Async proxy & memory cap | `GET`-only; timeout `8s`, max single payload `5 MiB`, bounded in-memory LRU cache `<= 32 MiB` | `register_asynchronous_uri_scheme_protocol` on `tokio` worker pool; cache purged automatically on `low_memory_sleep`, app background pause (`visibilitychange`), or Theater window close |
| Disk I/O write amplification & durability | At most `1` `catalog.json` write per `400ms` burst window during bridge mutations; zero state loss on background pause | In-memory catalog mutations apply immediately for read consistency; debounced write coalescer flushes after `400ms` idle, before every `send_turn` / `continue_node`, on app background/visibility pause, and on graceful shutdown |
| Target incremental RAM (heavy card) | Desktop: `15–40 MiB` resident delta while a heavy-frontend card is open, returning to baseline after closing Theater; Mobile: single-frame budget | Measured in Windows background/local profiling during Stage 2 & Stage 3 verification |

## Affected Surfaces

### Rust Core (`elaina-rs/crates/core`)
- `src/runtime/theater.rs`: add `TheaterRenderMode` (`Auto` | `Grimoire` | `TavernCompat`), `TheaterCatalog::card_render_mode_prefs`, debounced catalog write coalescer (`mark_catalog_dirty` / `flush_catalog_now` triggered on idle, pre-generation, background pause, and shutdown), and delegate bridge/slash actions to new submodules.
- `src/runtime/theater_bridge.rs` *(new)*: coarse-grained batch handlers (`variables.batch`, `messages.batch`, `lorebook.batch`) for four-scope variables, active-branch floor message CRUD, and dynamic worldbook entry CRUD.
- `src/service/performance/slash_engine.rs` *(new)*: deterministic, strictly bounded ST Slash Command lexer/pipe evaluator and command dispatcher with unit tests.
- `src/runtime/mod.rs` / command dispatch surface: expose typed read/write commands for render mode preference, catalog background flush, and coarse-grained `theater_bridge_*` / `theater_slash_execute` actions.

### Tauri Desktop & Mobile Host (`elaina-rs/crates/tauri`)
- `src/sandbox_protocol.rs` *(new)*: async `GET`-only `elaina-sandbox` URI scheme handler serving embedded `sandbox/` static assets via Tauri `AssetResolver` (no direct filesystem paths), immutable `vendor/` files, and bounded LRU-cached `/proxy?url=...` static fetches with connect-time/redirect-hop SSRF validation, plus cache purge hook for `low_memory_sleep` / background pause.
- `src/lib.rs`: register `elaina-sandbox` protocol in `tauri::Builder` and wire `low_memory_sleep` / lifecycle pause cache eviction and catalog flush.
- `capabilities/default.json`: confirm IPC capabilities remain scoped to app origins only (never granting Tauri IPC to the sandbox origin).

### Frontend & Sandbox (`elaina-rs/Web`)
- `vite.config.ts`: add multi-entry build config for `sandbox/host.html` and `src/Sandbox/bridgeEntry.ts` while keeping main bundle chunks isolated.
- `public/sandbox/vendor/` *(or bundled static assets)*: pinned minified builds of `jquery`, `vue` (runtime+compiler prod), `lodash`, `toastr`, `js-yaml`, `marked`, and compact icon stylesheet (no bulky full icon font packs) with license headers.
- `src/Sandbox/` *(new)*:
  - `host.ts`: frame lifecycle controller, clean reload-ready host shell, responsive narrow-screen viewport/overflow containment wrapper (for future mobile screens), explicit `/proxy` URL rewriter + `fetch`/`XHR`/`jQuery.ajax` router, lazy vendor loader, height auto-reporting.
  - `rpcClient.ts`: typed `postMessage` JSON-RPC client with request timeouts and origin pinning.
  - `tavernHelper.ts`, `mvuBridge.ts`, `stContext.ts`, `eventBus.ts`: clean TypeScript implementations of the `JS-Slash-Runner` compatibility surface that translate all ST method aliases/overloads onto the coarse-grained host batch RPCs.
  - `diagnostics.ts`: `Proxy`-based missing-API tracker, error trap, and resource failure reporter.
- `src/Service/theaterBridgeHost.ts` *(new)*: main-window RPC host validating `event.origin`, `sessionId`, enforcing the platform iframe cap, forwarding `visibilitychange` background flushes, and routing coarse-grained batch RPC requests to `theaterApi` / single-flight generation queue.
- `src/Service/commandBus.ts` & `src/Service/theaterApi.ts`: add render-mode preference, flush hook, and coarse-grained batch bridge/slash command bindings within `check:protocol`.
- `src/UI/Theater/renderers/GrimoirePageRenderer.tsx` *(new)*: clean parchment prose renderer consuming MVU `stat_data` without HTML-widget heuristics.
- `src/UI/Theater/renderers/TavernCompatRenderer.tsx` *(new)*: faithful ST display-regex + `SandboxFrame` renderer + compact diagnostics badge & one-click Grimoire fallback.
- `src/UI/Theater/TheaterHtmlWidget.tsx` & `src/UI/Theater/theaterRichText.ts`: slim down by retiring `buildSandboxedSrcDoc` inline string hacks and removing cross-pipeline heuristic extraction from `TavernCompat` mode.
- `src/UI/Theater/TheaterWindow.tsx`: delegate page body rendering to the dual-pipeline router and expose the per-card render mode toggle.
- `scripts/check-theater-stage.mjs` & `scripts/check-theater-compat-runtime.mjs` *(new)*: automated regression and bundle/isolation checks.

## Path/OS & Android Portability Check

- **Cross-OS & Android Custom URI Scheme Origins**:
  - Windows WebView2 and Android WebView (Tauri v2) map custom scheme `elaina-sandbox` to `http(s)://elaina-sandbox.localhost/...`.
  - Linux WebKitGTK and macOS WKWebView map custom scheme `elaina-sandbox` to `elaina-sandbox://localhost/...`.
  - **Mixed-Content Alignment**: On Android WebView (`MIXED_CONTENT_NEVER_ALLOW` by default), an `https://tauri.localhost` app page cannot embed an `http://elaina-sandbox.localhost` iframe. Align scheme security levels (e.g., matching `useHttpsScheme` across app origin and `elaina-sandbox`) inside a single helper (`resolveSandboxOrigin()` in `Web/src/Service/theaterBridgeHost.ts` and platform helper in `crates/tauri/src/sandbox_protocol.rs`), reporting `supported` / `degraded` status when the custom scheme is unavailable (such as plain `vite dev` browser mode).
- **`GET`-Only Protocol Contract**:
  - Android WebView `shouldInterceptRequest` does not forward `POST` request bodies. `elaina-sandbox` therefore handles **`GET` exclusively** (static assets + `GET /proxy?url=...`); all state mutations and bridge actions travel strictly over `postMessage` JSON-RPC.
- **Packaged Asset Resolution (No Workspace-Relative Disk Reads)**:
  - Sandbox host and vendor assets must resolve strictly through Tauri's embedded `AssetResolver` / compile-time bundled assets (never `std::fs::read("Web/dist/sandbox/...")`), ensuring desktop binaries and Android APK asset packages share one code path.
  - Worldbook and catalog persistence continues to resolve strictly relative to runtime app data (`Data/Theater/`).
- **Mobile Lifecycle & Narrow-Screen Containment**:
  - Flush debounced catalog writes immediately on `visibilitychange` (`hidden`) / app background pause and purge `/proxy` LRU caches so mobile OS background kills (`onRenderProcessGone`) cannot drop uncommitted variable/worldbook edits.
  - Cap concurrent sandbox iframes to `<= 1` on mobile viewports/targets and wrap card content in a responsive containment container (`max-width: 100%`, local horizontal scroll fallback for fixed-width desktop cards).
- **Security & Capability Boundary**:
  - `elaina-sandbox` runs on a distinct origin from `tauri.localhost` / `tauri://localhost`.
  - Never expose `__TAURI__` / `__TAURI_INTERNALS__` to sandbox frames; enforce origin check on every `message` event in both directions; restrict `/proxy` to `http://` and `https://` public URLs with **connect-time DNS IP validation and per-hop redirect validation** blocking `file://`, loopback (`127.0.0.0/8`, `::1`), link-local (`169.254.0.0/16`, `fe80::/10`), and private networks (`10.0.0.0/8`, `172.16.0.0/12`, `192.168.0.0/16`, `fc00::/7`) to prevent SSRF and DNS rebinding.

## Implementation Steps

### Stage 1: Dual-Pipeline Render Decoupling & Light-Frontend Stabilization
1. Add `TheaterRenderMode` (`Auto` | `Grimoire` | `TavernCompat`) and `card_render_mode_prefs` persistence to `crates/core/src/runtime/theater.rs`, `commandBus.ts`, and `theaterApi.ts` with deterministic `Auto` detection.
2. Extract `GrimoirePageRenderer.tsx` and `TavernCompatRenderer.tsx` from `TheaterWindow.tsx`:
   - `Grimoire` mode renders pure parchment typography + MVU `stat_data` dossier with zero iframe mount.
   - `TavernCompat` mode skips `extractTheaterStatusBlocks` heuristic disassembly and renders `markdownOnly` regex output directly, keeping live streaming on the lightweight text preview until `GENERATION_ENDED`.
3. Add a compact header toggle (`书卷视图` / `酒馆原版`) and verify zero regression on plain-text and light-frontend fixture cards via unit tests and `check-theater-stage.mjs`.

### Stage 2: Isolated `elaina-sandbox` Protocol, Compiled Bridge & Lazy Local Vendor Runtime
1. Add `crates/tauri/src/sandbox_protocol.rs` with async `GET`-only static asset serving via `AssetResolver` (`host.html`, `bridge.js`, `vendor/*`), immutable cache headers, scheme-level alignment for Windows/Linux/macOS/Android, connect-time + redirect-hop SSRF-guarded bounded LRU `GET /proxy?url=...`, and `low_memory_sleep` / pause cache eviction hook.
2. Bundle pinned minified vendor runtimes (`jQuery`, `Vue 3`, `Lodash`, `Toastr`, `js-yaml`, `marked`, compact icon CSS) strictly inside the sandbox asset tree and verify zero impact on the main frontend chunk size.
3. Build `Web/src/Sandbox/` as a separate Vite entry (`host.ts`, `rpcClient.ts`, `diagnostics.ts`, and initial bridge shims) with explicit `/proxy` URL rewriting + `fetch`/`XHR`/`jQuery.ajax` interception, responsive narrow-screen overflow containment, deterministic turn/card iframe reload teardown, and platform-configurable live iframe caps (`<= 2` desktop, `<= 1` mobile).
4. Retire `buildSandboxedSrcDoc` inline JS string generation in `TheaterHtmlWidget.tsx` and add automated isolation + lazy-load + `/proxy` interception + diagnostics checks (`check-theater-compat-runtime.mjs`).

### Stage 3: Standard `TavernBridge` Host APIs, Debounced Persistence & `SlashEngine`
1. Implement debounced catalog write coalescing (`400ms` idle flush + pre-generation flush + `visibilitychange`/background pause flush + shutdown flush) in `crates/core/src/runtime/theater.rs`.
2. Create `crates/core/src/runtime/theater_bridge.rs` implementing the coarse-grained batch handlers (`variables.batch`, `messages.batch`, `lorebook.batch`) for four-scope variables, active-branch floor message CRUD, and dynamic worldbook entry CRUD.
3. Create `crates/core/src/service/performance/slash_engine.rs` implementing the bounded piped ST Slash Command parser and execution integrated with `SessionInFlightGuard`.
4. Wire `Web/src/Service/theaterBridgeHost.ts` and `Web/src/Sandbox/{tavernHelper,mvuBridge,stContext,eventBus}.ts` end-to-end (digesting ST method aliases/overloads in `tavernHelper.ts`) with real-time host event broadcasting (`MESSAGE_RECEIVED`, `GENERATION_STARTED`, `GENERATION_ENDED`, `VARIABLES_UPDATED`, `LOREBOOK_UPDATED`).
5. Run full Rust + Web + Startup debug verification and benchmark memory/write-count behavior under synthetic heavy-frontend bursts.

## Verification

- **Documentation & Governance**:
  - `npm --prefix elaina-rs/Web run check:docs`
  - `npm --prefix elaina-rs/Web run check:protocol`
  - `npm --prefix elaina-rs/Web run check:core-boundaries`
  - `npm --prefix elaina-rs/Web run check:linux-compat`
  - `npm --prefix elaina-rs/Web run check:release-gate`
- **Rust Core & Tauri**:
  - `cargo check --workspace --all-targets`
  - `cargo test -p elaina-core --lib runtime::theater`
  - `cargo test -p elaina-core --lib service::performance`
  - `cargo test -p elaina-tauri` (protocol routing, `GET`-only guard, connect-time & redirect-hop SSRF guard, LRU cache eviction, Windows/Linux/macOS/Android scheme origin mapping)
- **Frontend & Sandbox Runtime**:
  - `node elaina-rs/Web/scripts/check-theater-stage.mjs`
  - `node elaina-rs/Web/scripts/check-theater-compat-runtime.mjs` (bundle size budget, zero main-chunk vendor leakage, coarse-grained RPC whitelist, `/proxy` fetch/XHR rewrite, diagnostic capture, iframe reload teardown & mobile `<= 1` cap)
  - `npm --prefix elaina-rs/Web run build`

## Real-Run Plan

1. **Background-Silent Executable Verification (Agent-Driven)**:
   - Rebuild and deploy Debug binary via `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart`.
   - Run Rust integration tests exercising:
     - `Auto` render mode selection & per-card preference persistence;
     - 20-call burst `setLorebookEntries` + `replaceVariables` coalescing into `<= 2` catalog disk writes while preserving immediate read-after-write consistency, plus immediate flush on simulated background pause;
     - `slash_engine` pipe execution (`/setvar | /send | /trigger`) serialized under `SessionInFlightGuard`;
     - `sandbox_protocol` `GET`-only rejection of `POST`, SSRF blocking (rejecting `127.0.0.1`, `localhost`, `file://`, private IPs, and `302` redirects to loopback), payload cap (`> 5 MiB`), LRU eviction, and `low_memory_sleep` purge.
   - Run headless Chromium/Playwright checks against built `dist/sandbox/host.html` verifying lazy vendor loading, `/proxy` URL/XHR routing, `Proxy` missing-API diagnostics, narrow-screen overflow containment, and clean teardown across 20 simulated turn reloads.
   - Launch `Startup/elaina-tauri-debug.exe` in background-silent smoke mode briefly to confirm clean startup with `elaina-sandbox` protocol registered and zero startup error logs.
2. **User Foreground Visual & Interactive Acceptance (Marked Unverified Until User Confirms)**:
   - Verify visual appearance and typography of `Grimoire` vs `TavernCompat` modes on real light-frontend and heavy-frontend cards.
   - Confirm interactive card setup toggles (e.g., worldbook patch switches, opening confirmation buttons, live Vue/jQuery panels) work smoothly without double-streams, blank white frames, or noticeable RAM growth across card switches.

## Startup Sync Plan

- Deploy verified debug builds at the end of each completed stage via `elaina-rs/scripts/deploy-debug.ps1 -NoRestart` to repository-root `Startup/elaina-tauri-debug.exe` (never OS autostart).
- Keep `Startup/elaina-tauri.exe` (release build) untouched until the user explicitly requests a release build after foreground acceptance.

## Rollback/Follow-up Risks

1. **5% Compatibility Ceiling**: Cards that directly mutate SillyTavern host DOM (`$('#chat')`, top navigation bar injection), depend on full STscript VM closures, or call private APIs of obscure third-party ST extensions will remain unsupported by design. Mitigated by the `Proxy` diagnostics badge and one-click fallback to `Grimoire` mode.
2. **WebView2 & Android WebView Subframe Isolation Nuances**: Windows WebView2 and Android WebView custom URI schemes have platform-specific edge cases around `http(s)://<scheme>.localhost`, mixed-content enforcement, CORS headers, and IPC isolation. Stage 2 must explicitly verify that `__TAURI_INTERNALS__` is absent inside the sandbox iframe and that `localStorage` + `postMessage` work cleanly on Windows WebView2 (and align scheme levels for Android) before retiring the legacy `srcdoc` fallback.
3. **Card-Authored Memory Leaks**: Malicious or poorly written card scripts can leak detached DOM nodes, global listeners, or infinite timers. Mitigated by deterministic iframe reload/recreation on turn and card switches (backed by `immutable` local cache) rather than fragile in-place JS side-effect cleanup.
4. **Full `catalog.json` Serialization Scaling (Follow-Up)**: Debounced write coalescing reduces write *frequency* but not single-write *payload size*. Once users accumulate dozens of cards, large worldbooks, and long histories—especially on mobile flash storage—splitting hot session/floor/variable state out of monolithic `catalog.json` (per-session files or SQLite) should be scheduled as a dedicated follow-up plan.
5. **Future Android Build Prerequisites (Out of Scope for Stages 1–3)**: Before compiling `elaina-core` / `elaina-tauri` for `aarch64-linux-android`, a dedicated mobile-build pass will be needed to switch `elaina-core`'s `reqwest` from default `native-tls` (OpenSSL) to `rustls-tls` and gate desktop-only crates/features (`tray-icon`, `elaina-tts-native`) behind platform features.
6. **Rollback Strategy**: Stages 1, 2, and 3 are independently committable and guarded behind the `TheaterRenderMode` router; if a card misbehaves in `TavernCompat`, users can immediately switch that card back to `Grimoire` without data loss.

---

## Execution Log

*(Updated after each stage completes.)*

- **2026-12-10**: Initial architecture and performance-budget plan authored.
- **2026-12-10 (Pre-Stage 1 Revision)**: Incorporated architectural and Android-portability constraints: explicit sandbox `/proxy` URL/XHR interception & connect-time/redirect-hop SSRF hardening, `GET`-only protocol & `AssetResolver`-backed asset loading, Android WebView mixed-content origin alignment, coarse-grained batch RPC boundary, bounded `SlashEngine` scope, clean iframe reload teardown replacing fragile in-place hot-swap cleanup, mobile `<= 1` iframe cap + `visibilitychange`/pause flush + narrow-screen containment, and explicit follow-up notes for `catalog.json` sharding and Android crate features (`rustls-tls`, desktop feature gating). Pending user go-ahead for Stage 1 implementation.
- **2026-12-10 (Stage 1 Complete — Dual-Pipeline Render Decoupling & Light-Frontend Stabilization)**:
  - Changed:
    - `crates/core/src/runtime/theater.rs`: added `TheaterRenderMode` (`Auto` | `Grimoire` | `TavernCompat`), `TheaterCatalog::card_render_mode_prefs`, `set_card_render_mode`, `delete_card` cleanup, `"cardRenderModePrefs"` snapshot export, `"theater_set_card_render_mode"` command dispatch, and `card_render_mode_prefs_persist_and_cleanup_on_card_delete` unit test.
    - `Web/src/Service/commandBus.ts` & `Web/src/Service/theaterApi.ts`: added `setTheaterCardRenderMode` / `theaterApi.setCardRenderMode`, `cardRenderModePrefs` on `TheaterStateSnapshot`, and deterministic `detectCardHasTavernFrontend` / `resolveTheaterRenderPipeline` helpers.
    - `Web/src/UI/Theater/renderers/{tavernCompatPipeline.ts,theaterRenderPrimitives.tsx,GrimoirePageRenderer.tsx,TavernCompatRenderer.tsx}` & `TheaterWindow.tsx`: extracted shared primitives, built zero-iframe `GrimoirePageRenderer` and streaming-guarded `TavernCompatRenderer` (skipping `extractTheaterStatusBlocks` heuristic disassembly and bounding live iframes), wired the dual-pipeline router and compact `书卷视图` / `酒馆原版` (+ `自动` reset) header toggle.
    - `Web/scripts/check-theater-stage.mjs`: added Stage 1 executable tests for `Auto` routing, `prepareTavernCompatPageContent`, zero-iframe `GrimoirePageRenderer`, and streaming guard invariants.
  - Verified:
    - `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-core --lib runtime::theater` — PASS (10/10 passed).
    - `(cd elaina-rs/Web && ./node_modules/.bin/tsc --noEmit)` — PASS.
    - `node elaina-rs/Web/scripts/check-theater-stage.mjs` — PASS.
    - `npm --prefix elaina-rs/Web run build` (all 14 frontend gates + `vite build`, via `deploy-debug.ps1`) — PASS.
    - `pwsh -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb` (`cargo build -p elaina-tauri` + Startup sync) — PASS.
  - Real-run result: Background unit/protocol/build verification passed; foreground visual and interactive acceptance on live light-frontend and plain-text cards remains unverified until user confirms in the desktop app.
  - Startup sync: `deployed` (`Startup/elaina-tauri-debug.exe` updated and SHA-256 verified; release `Startup/elaina-tauri.exe` unchanged).
  - Remaining risks: `TavernCompatRenderer` still mounts Stage-1 `TheaterHtmlWidget` (`srcdoc`) until Stage 2 introduces the `elaina-sandbox` protocol and compiled `Web/src/Sandbox/` runtime; `Startup/elaina-tauri.exe` release artifact remains untouched.
  - Commit: Pending commit (worktree also holds uncommitted Theater Phases 27–42 from prior work).
- **2026-12-10 (Stage 2 Complete — Isolated `elaina-sandbox` Protocol, Compiled Bridge & Lazy Local Vendor Runtime)**:
  - Changed:
    - `crates/tauri/src/sandbox_protocol.rs`, `crates/tauri/Cargo.toml`, `crates/tauri/src/lib.rs`: added async `GET`-only `elaina-sandbox` custom URI scheme handler serving embedded `sandbox/` assets via Tauri `AssetResolver`, `immutable` headers for `vendor/*`, cross-OS/Android scheme origin helper (`sandbox_origin_for_platform`), connect-time DNS + redirect-hop SSRF-guarded bounded LRU `GET /proxy?url=...` (`8s` timeout, `5 MiB` payload cap, `32 MiB` LRU), `low_memory_sleep` cache purge hook, `sandbox_purge_proxy_cache` command, and 5 Rust unit tests.
    - `Web/public/sandbox/vendor/`: bundled pinned minified builds (`jquery@3.7.1`, `vue@3.5.13`, `lodash@4.17.21`, `toastr@2.1.4` JS+CSS, `js-yaml@4.1.0`, `marked@15.0.7`, compact zero-font `icons.min.css`) totaling `141.6 KB` gzip (`<= 700 KB` budget).
    - `Web/vite.config.ts`, `Web/sandbox/host.html`, `Web/src/Sandbox/{types,diagnostics,proxyRouter,vendorLoader,rpcClient,tavernBridge,host,bridgeEntry}.ts`: added separate Vite multi-entry build emitting `dist/sandbox/host.html` + `dist/sandbox/bridge.js` (`18.82 kB` / `6.87 kB` gzip; `0 KB` added to main bundle and `TheaterWindow` chunk shrank by `27.6 kB`), `Proxy` missing-API diagnostics, explicit `/proxy` `fetch`/`XHR`/`$.load` routing + CDN-to-local vendor redirection, lazy vendor loading, and narrow-screen overflow containment.
    - `Web/src/Service/theaterBridgeHost.ts`, `Web/src/Service/commandBus.ts`, `Web/src/UI/Theater/TheaterHtmlWidget.tsx`, `TavernCompatRenderer.tsx`, `TheaterWindow.tsx`: retired the 836-line `buildSandboxedSrcDoc` inline string template, switched to origin-pinned `elaina-sandbox` iframe hosting with deterministic reload teardown, diagnostics badge + 1-click Grimoire fallback, platform iframe cap (`<= 2` desktop / `<= 1` mobile), and `visibilitychange` + unmount proxy cache purge.
    - `Web/scripts/check-theater-compat-runtime.mjs` & `check-theater-stage.mjs`: added vendor budget, main-chunk isolation, origin/RPC whitelist, and headless Playwright tests (lazy vendor loading, Vue 3 + `$.load` `/proxy` routing, `Proxy` diagnostics, zero `__TAURI_INTERNALS__`, 20-turn reload teardown).
  - Verified:
    - `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-tauri --lib sandbox_protocol` — PASS (5/5 passed).
    - `npm --prefix elaina-rs/Web run build` (all 14 frontend gates + `tsc` + multi-entry `vite build`) — PASS.
    - `node elaina-rs/Web/scripts/check-theater-stage.mjs` — PASS.
    - `node elaina-rs/Web/scripts/check-theater-compat-runtime.mjs` (unit + headless Chromium Playwright harness) — PASS.
    - `pwsh -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb` (`cargo build -p elaina-tauri` + Startup sync) — PASS.
    - Background-silent smoke launch `Startup/elaina-tauri-debug.exe --low-memory-sleep` (3s hidden boot + clean stop) — PASS (`alive=True`).
  - Real-run result: Background Rust, Playwright sandbox, and hidden executable startup smoke passed; foreground WebView2 visual/interactive acceptance on real heavy-frontend cards remains unverified until user confirms in the desktop app.
  - Startup sync: `deployed` (`Startup/elaina-tauri-debug.exe` updated and SHA-256 verified; release `Startup/elaina-tauri.exe` unchanged).
  - Remaining risks: Stage 3 backend CRUD (`theater_bridge.rs` four-scope variables, active-branch floor CRUD, dynamic worldbook CRUD), `slash_engine.rs`, and `400ms` debounced catalog write coalescer remain pending; foreground Windows WebView2 custom-scheme subframe acceptance pending user verification.
  - Commit: Pending commit.
- **2026-12-10 (Stage 3 Complete — Standard `TavernBridge` Host APIs, Debounced Persistence & `SlashEngine`)**:
  - Changed:
    - `crates/core/src/runtime/theater.rs`, `crates/core/src/runtime/mod.rs`, `crates/tauri/src/lib.rs`: added `400ms` idle debounced catalog write coalescer (`mark_catalog_dirty` / `flush_catalog_now`) flushing on pre-generation (`send_turn_with_parent`, `continue_node`, `regenerate_node`), background pause (`theater_flush_catalog` & `enter_low_memory_sleep`), and graceful shutdown (`Drop`), added `TheaterCatalog::card_vars` & `TheaterSession::hidden_turn_ids` (honored in `build_turn_assembly`), and exposed `theater_bridge_{variables,messages,lorebook}_batch`, `theater_slash_execute`, and `theater_flush_catalog`.
    - `crates/core/src/runtime/theater_bridge.rs`: implemented coarse-grained batch handlers (`variables.batch` for 4 scopes synchronized with MVU `stat_data`, `messages.batch` for active-branch floor CRUD & `/hide`/`/unhide`, `lorebook.batch` for dynamic worldbook CRUD immediately feeding `collect_active_worldbooks`) and `execute_slash_sync` / `execute_slash_command` serialized under `SessionInFlightGuard`, plus 4 unit/burst tests (including 20-call burst coalescing into `<= 2` disk writes).
    - `crates/core/src/service/performance/slash_engine.rs` & `mod.rs`: implemented pure bounded ST Slash Command lexer/pipe evaluator (`|`, `{{pipe}}`, named args, `/send`, `/sendas`, `/trigger`, `/setvar`, `/getvar`, `/addvar`, `/echo`, `/hide`, `/unhide`, `/sys`, `/setinput`) with `SlashExecutionHost` trait (zero `service -> runtime` boundary violation) and 3 unit tests.
    - `Web/src/Service/{commandBus.ts,theaterApi.ts,theaterBridgeHost.ts}`, `Web/src/Sandbox/{types,rpcClient,tavernBridge,host}.ts`, `Web/src/UI/Theater/{TheaterHtmlWidget.tsx,TheaterWindow.tsx,renderers/TavernCompatRenderer.tsx}`, `Web/scripts/check-theater-compat-runtime.mjs`: wired correlation JSON-RPC request/response onto the 4 coarse-grained host RPCs, full ST `TavernHelper` worldbook/floor/4-scope variable/slash methods, real-time host event broadcasting (`GENERATION_STARTED`, `MESSAGE_RECEIVED`, `GENERATION_ENDED`, `VARIABLES_UPDATED`, `LOREBOOK_UPDATED`), `visibilitychange` + unmount `flushCatalog()` + proxy cache purge, and Playwright Scenario D RPC + host event verification.
  - Verified:
    - `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-core --lib "runtime::theater"` — PASS (14/14 passed, including 20-call burst write-coalescing benchmark).
    - `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-core --lib "service::performance"` — PASS (40/40 passed, including `slash_engine`).
    - `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-tauri --lib sandbox_protocol` — PASS (5/5 passed).
    - `npm --prefix elaina-rs/Web run build` (all 14 frontend/core-boundary/protocol/docs/linux-compat gates + `tsc` + multi-entry `vite build`: `dist/sandbox/bridge.js` `23.11 kB` / `8.02 kB` gzip) — PASS.
    - `node elaina-rs/Web/scripts/check-theater-stage.mjs` — PASS.
    - `node elaina-rs/Web/scripts/check-theater-compat-runtime.mjs` (unit + headless Chromium Playwright including JSON-RPC & host event bus) — PASS.
    - `pwsh -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb` (`elaina-core --lib` 0 warnings, `cargo build -p elaina-tauri`, Startup sync) — PASS.
    - Background-silent smoke launch `Startup/elaina-tauri-debug.exe --low-memory-sleep` (3s hidden boot + clean stop) — PASS (`alive=True`).
  - Real-run result: All background Rust, burst write-coalescing, Playwright sandbox, and hidden executable startup checks passed; foreground interactive acceptance on real light- and heavy-frontend cards in the desktop app remains unverified until user confirms.
  - Startup sync: `deployed` (`Startup/elaina-tauri-debug.exe` updated and SHA-256 verified; release `Startup/elaina-tauri.exe` unchanged).
  - Remaining risks: Foreground Windows WebView2 interactive visual/RAM acceptance on real heavy-frontend cards pending user confirmation; monolithic `catalog.json` sharding/SQLite migration and Android crate feature gating (`rustls-tls`, `tray-icon`, `elaina-tts-native`) remain documented follow-up tracks.
  - Commit: Pending commit.
- **2026-12-10 (Foreground Acceptance Fix Pass — Frameless TavernCompat, Auto-Height, MVU Dossier Overlap, CoT Collapse & WebView2 Subframe Hardening)**:
  - Changed:
    - `Web/sandbox/host.html`, `Web/src/Sandbox/host.ts`, `Web/src/UI/Theater/TheaterHtmlWidget.tsx`, `Web/src/UI/Theater/renderers/TavernCompatRenderer.tsx`: removed inner iframe scrollbars (`overflow: hidden` + `scrolling="no"`), clamped oversized fixed-width card root containers (`max-width: 100% !important`), added rAF-throttled `MutationObserver` + uncapped `maxHeight={16000}` auto-height (eliminating double vertical and horizontal scrollbars), removed nested parchment card borders/chrome around inline `TavernCompat` widgets, and actively neutralized WebView2 subframe `__TAURI_INTERNALS__` stubs without false-positive security banners on the isolated `elaina-sandbox` origin.
    - `Web/src/UI/Theater/TheaterFolio.css` & `TheaterWindow.tsx`: decoupled `TavernCompat` right reading pane (`.tavern-compat-surface` flat neutral canvas) and Wide Status Modal (`card_html` frameless dark stage with `p-0` zero parchment margin), deduplicated identical card title between Left Folio and right rubric header, and switched `thinkingExpanded` to 3-state `boolean | null` so users can freely collapse/expand `思绪折页` during active thinking.
    - `Web/src/UI/Theater/theaterRichText.ts`, `renderers/theaterRenderPrimitives.tsx`, `Web/scripts/check-theater-stage.mjs`: added CJK visual-width classification (`isCompactMvuBadge`) so long descriptions/dates render as full-width text rows instead of overflowing badges, enforced `overflow-hidden` / `max-w-[62%] truncate` on badge cells, and added regression assertions.
  - Verified:
    - `npm --prefix elaina-rs/Web run build` (all 14 gates + `tsc` + multi-entry `vite build`) — PASS.
    - `node elaina-rs/Web/scripts/check-theater-stage.mjs` — PASS.
    - `node elaina-rs/Web/scripts/check-theater-compat-runtime.mjs` — PASS.
    - `pwsh -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb` (replaced running Startup Debug copy & SHA-256 verified) — PASS.
  - Startup sync: `deployed` (`Startup/elaina-tauri-debug.exe` updated).
  - Remaining risks: Foreground visual confirmation by user after restarting Debug client.
- **2026-12-26 (Virtual Parent Document/Window Shim Fix — Full `Document` & `Window` Delegation)**:
  - Scope: Fix systemic `TypeError: doc.createElement is not a function` (and missing `Document`/`Window` APIs on `window.parent.document`, `window.top.document`, `parent.document`, `top.document`, `window.parent`, `window.top`) observed in `雌小鬼抖m小南凉绝对不会败给腹黑暴力s` (`层底状态栏与封面跳页`) and across 48 card script/regex blobs in the corpus.
  - Affected surfaces: `elaina-rs/Web/src/Sandbox/host.ts`, `elaina-rs/Web/src/Sandbox/tavernBridge.ts`, `elaina-rs/Web/src/UI/Theater/TheaterSessionScriptHost.tsx`, `elaina-rs/Web/src/UI/Theater/renderers/theaterDisplayRegex.ts`, `elaina-rs/Web/scripts/check-theater-corpus-compat.mjs`, `elaina-rs/Web/scripts/check-theater-compat-runtime.mjs`.
  - Path/OS compatibility check: Pure browser/WebView DOM Proxy delegation & JS string transforms inside the isolated `elaina-sandbox` iframe; no OS paths, no Tauri IPC, cross-OS/Android identical.
  - Implementation steps:
    1. Replace the bare 3-method `virtualParentDoc` object in `installVirtualParentDomShim` (`host.ts`) with a transparent `Proxy(document, ...)` that preserves `#send_textarea`/`#send_but` composer routing and `querySelectorAll('iframe') -> []`, exposes `defaultView -> virtualParentWindow`, delegates all `Document` properties/methods to `document` via `Reflect.get`/`Reflect.set` with cached `document`-bound methods and proxy-unwrapped arguments, and stays `instanceof Document`.
    2. Upgrade `virtualParentWindow` in `installVirtualParentDomShim` to a `Proxy({}, ...)` delegating to `window` (avoiding V8's non-configurable `window.document` Proxy invariant error) while preserving `document -> virtualParentDoc`, self-references, `name1`, `dispatchEvent` relay, `postMessage`, constructors with `.prototype`, native window methods bound to `window`, and Symbol/expando properties.
    3. Extend `rewriteLegacyParentDomScript` to support optional chaining (`window?.parent?.document`) and additional corpus `Window` globals in the bare `parent`/`top` allowlist.
    4. Fold in new-card corpus fixes (#264): unescape HTML-encoded JS operators (`&amp;&amp;`, `&amp;=`, `&lt;=`, `&gt;=`) inside `<script>` blocks in `theaterDisplayRegex.ts` and `host.ts` (`#89 掌中仙`), add offline `birpc` no-op ESM shim in `host.ts` + `TheaterSessionScriptHost.tsx`, support predicate functions `(entry) => boolean` in `deleteLorebookEntries`/`deleteWorldbookEntries` (`#85 阴阳逆乱`), and add `WORLD_INFO_ACTIVATED` to `tavernEvents` (`#84 雌堕世界的中式生活`).
    5. Add regression checks in `check-theater-corpus-compat.mjs` and `check-theater-compat-runtime.mjs` covering full `Document`/`Window` parent shims, HTML-encoded `<script>` decoding, `birpc` shim, `deleteWorldbookEntries(book, predicate)`, and `WORLD_INFO_ACTIVATED`.
  - Verification: `npx tsc --noEmit`, `node scripts/check-theater-corpus-compat.mjs`, `npm run build`, and `node scripts/check-theater-compat-runtime.mjs`.
  - Real-run plan: Execute headless Chromium Playwright sandbox checks against freshly built `dist/sandbox/host.html` + `bridge.js`.
  - Startup sync plan: Not applicable (Web-only fix coordinated in swarm; Tauri binary rebuild/deploy handled by final gate verifier if requested).
  - Rollback/follow-up risks: Low risk; strictly expands `virtualParentDoc`/`virtualParentWindow` from partial stubs to full `Document`/`Window` delegation while preserving virtual composer & `iframe` isolation.
  - Result:
    - Changed: `Web/src/Sandbox/host.ts` (`createVirtualParentDomShim` full `Proxy(document)` + `Proxy({})->window`, `rewriteLegacyParentDomScript` optional-chaining & allowlist expansion, `decodeHtmlEncodedJsScriptInSandbox`, `RE_BIRPC_MODULE`), `Web/src/Sandbox/tavernBridge.ts` (`deleteLorebookEntries`/`deleteWorldbookEntries` predicate support + `tavern_events.WORLD_INFO_ACTIVATED`), `Web/src/UI/Theater/TheaterSessionScriptHost.tsx` (`birpc` shim), `Web/src/UI/Theater/renderers/theaterDisplayRegex.ts` (`decodeHtmlEncodedJsScript`/`decodeHtmlEncodedScriptTagsInHtml` in `unwrapHtmlCodeFence`), and regression tests in `check-theater-corpus-compat.mjs` & `check-theater-compat-runtime.mjs`.
    - Verified: `npx tsc --noEmit` PASS; `npm --prefix elaina-rs/Web run build` (all 14 gates + `vite build`) PASS; `node scripts/check-theater-stage.mjs` PASS; `node scripts/check-theater-corpus-compat.mjs` PASS (9/9 synthetic fixtures, 91 cards / 417 openings / 9 presets, 11/11 invariants with 0 failures); `node scripts/check-theater-compat-runtime.mjs` PASS (Playwright Scenarios A–N).
    - Real-run result: Headless Chromium Playwright runtime verified opaque-origin `window.parent.document.createElement`, `doc.head.append`, `doc.createTreeWalker`, `$(window.parent.document).find('#send_textarea')`, `doc.defaultView`, `deleteWorldbookEntries(book, predicate)`, `birpc`, and `WORLD_INFO_ACTIVATED`. Foreground WebView2 acceptance pending next Tauri build.
    - Startup sync result: not applicable (Web bundle rebuilt; Tauri binary sync deferred to final gate verifier).
    - Problems encountered: `check-theater-stage.mjs` static check matched `querySelectorAll(sel: string)` signature; aligned helper method naming in `virtualParentDocOverrides`.
    - Remaining risks/follow-up: None blocking; `Mvu.latest` warning in static corpus audit is a known string-literal false positive in `践踏之塔`.
    - Commit: Pending coordinator commit.
