# Theater Performance Baseline & Architecture Governance Plan

This program tracks the disciplined 9-step lightweighting and architecture governance cycle following the `63c06930` Git checkpoint commit. During this cycle, **new large features are frozen**; each step is independently verified, compared against the repeatable baseline, and committed cleanly.

## Baseline & Target Metrics

Recorded against the local library (`104` cards, `61` sessions, `9` presets) and synthetic `500`-heavy-node benchmark under the same build profile and hardware:

| Metric | Reference | Baseline (`63c06930`) | Target | Current |
|---|---:|---:|---:|---:|
| Slim catalog snapshot JSON | 3.12 MiB | **3.116 MiB** (`3,267,122 B`; presets 79.2%, worldbooks 13.1%) | ≤ 300 KiB | **254.92 KiB** (-92.0%; Step 4) |
| Largest session IPC JSON | 4.16 MiB | **4.157 MiB** (`4,358,880 B`; turns 1.747 MiB / storyNodes 2.269 MiB; 86.06 ms) | ≤ 2.5 MiB | **2.410 MiB** (-42.0%, 58.55 ms; Step 4) |
| 500-heavy-node 5× branch queries (Debug) | 182 ms | **624.66 ms** (+ `turns_for_node_path` 100.27 ms) | ≤ 30 ms | **0.75 ms** (832× faster; Step 3) |
| TavernCompat steady page flip | 10–15 ms | 10–15 ms (verified prior) | No regression | 10–15 ms |
| 104-card backend private memory | ~143 MiB | ~143 MiB (cold load 3.24 s) | ≤ 60 MiB (Step 8) | ~143 MiB |

## Step Roadmap (1 Step = 1 Verified Commit)

1. **Git Checkpoint** — Completed (`63c06930`).
2. **Repeatable Performance & RP Behavior Baseline** — Add `crates/core/tests/theater_perf_baseline.rs` measuring Slim snapshot breakdown, largest session IPC (`turns` vs `storyNodes`), 500-heavy-node 5× branch queries, and RP prompt/lorebook/branch parity invariants.
3. **Rust Low-Risk Split & Story-Tree `O(n)` Zero-Copy Traversal** — Split `memory_ops.rs` into memory (`memory_ops.rs`) and visual generation (`visual_ops.rs`); add zero-copy indexed `path_node_refs` across all branch resolvers.
4. **IPC Slim Summarization & Session `turns` Deduplication** — Summarize non-active presets & worldbooks in Slim snapshot (with on-demand fetch by ID for Codex), and eliminate redundant `turns` serialization when `storyNodes` is present (with strict Rust↔TS derivation parity tests).
5. **Shared Desktop & Android `sandbox_protocol`** — Extract shared media proxy, disk cache, and protocol handlers into `elaina-core::infra::sandbox_protocol` with thin Desktop & Android adapters.
6. **`TheaterCodexView` Modularization** — Split the 7,053-line Codex into 8 lazy-loaded domain modules (`Codex/`) preserving unsaved-draft guards and Bundle U/R contracts.
7. **`TheaterWindow` Domain-Scoped External Stores** — Replace prop-drilling (`240` overlay props) with domain-scoped `useSyncExternalStore` stores (no monolithic God Context) following `theaterStreamStore`.
8. **On-Demand Card/Session Disk Loading & Memory Governance** — SQLite metadata index + LRU hot cache so cold startup and resident memory scale cleanly to 500+ cards.
9. **Final Baseline Comparison & Verification** — Re-run full benchmarks + Playwright/corpus gates + Debug deploy.

## Planning & Result Records

- **2026-12-27 (Step 2 — Repeatable Performance & RP Behavior Baseline)**:
  - Scope: Add repeatable Rust baseline suite `elaina-rs/crates/core/tests/theater_perf_baseline.rs` (zero production mutation, read-only against real `Data/Theater` when present + deterministic synthetic 500-heavy-node fixture) and record exact baseline metrics in this plan.
  - Affected surfaces: `elaina-rs/crates/core/tests/theater_perf_baseline.rs`, `elaina-rs/Docs/programs/THEATER_GOVERNANCE_AND_LIGHTWEIGHT_PLAN.md`, `elaina-rs/Docs/STATUS.md`.
  - Path/OS compatibility check: Pure Rust test harness using portable `PathBuf` and temp dirs; skips local `Data/Theater` section gracefully on CI if absent.
  - Implementation steps:
    1. Create `elaina-rs/crates/core/tests/theater_perf_baseline.rs` measuring (a) Slim catalog snapshot size & per-section breakdown (`cards`, `presets`, `worldbooks`, `sessions`, `other`), (b) largest real session IPC JSON size (`total`, `turns`, `storyNodes`, serialize ms), (c) synthetic 500-heavy-node (~100 KiB/node) 5× branch query time (`variables`, `memory_tables`, `lorebook_state`, `persona_state`, `universal_state`), and (d) RP behavior parity assertions (`turns_for_node_path` contract, prompt assembly determinism, lorebook order, branch isolation).
    2. Run `cargo test -p elaina-core --test theater_perf_baseline -- --nocapture` and record exact measured numbers.
  - Verification: `cargo test -p elaina-core --test theater_perf_baseline -- --nocapture`, `npm --prefix elaina-rs/Web run check:docs`.
  - Real-run plan: Execute baseline test against read-only copy/view of local `E:\Elaina\Data\Theater` (never mutating user data) and record exact numbers.
  - Startup sync plan: Not applicable (test-only baseline step; no runtime binary change).
  - Rollback/follow-up risks: Benchmark timing varies slightly between Debug and Release builds; always compare same profile (`debug` vs `debug`, `release` vs `release`).
  - Result:
    - Changed: Added repeatable read-only Rust baseline suite `elaina-rs/crates/core/tests/theater_perf_baseline.rs` (0 production files modified; clones local `Data/Theater` JSONs into an isolated RAII temp dir so user data is never mutated) and registered this plan in `elaina-rs/Docs/STATUS.md`.
    - Verified: `cargo test -p elaina-core --test theater_perf_baseline -- --nocapture` **4/4 PASS** (4.45 s, 0 warnings); `npm --prefix elaina-rs/Web run check:docs` PASS.
    - Real-run result: Recorded baseline on `104` cards / `61` sessions / `9` presets / `9` worldbooks — Slim snapshot `3,267,122 B` (`3.116 MiB`: presets `2.468 MiB` 79.2%, worldbooks `417.60 KiB` 13.1%, other `105.34 KiB`, cards `103.62 KiB`, sessions `36.52 KiB`), largest session `theater_1798147296607_70` `4,358,880 B` (`4.157 MiB`: turns `1.747 MiB` 42.0%, storyNodes `2.269 MiB` 54.6%, 86.06 ms serialize), 500-heavy-node 5× branch queries `624.66 ms` (+ `turns_for_node_path` `100.27 ms`).
    - Startup sync result: Not applicable (test-only baseline).
    - Problems encountered: None.
    - Remaining risks/follow-up: Proceed directly to Step 3 (`path_node_refs` zero-copy `O(n)` traversal + `memory_ops.rs` / `visual_ops.rs` split).
    - Commit: `test(theater): establish repeatable performance and RP behavior baseline (Step 2)` (staged in this step).
- **2026-12-27 (Step 3 — Rust Low-Risk Split `visual_ops.rs` & Zero-Copy `O(n)` Story-Tree Indexing)**:
  - Scope:
    1. Eliminate $O(n^2)$ linear scans and full `TheaterStoryNode` deep clones across all branch resolvers in `models.rs` by adding `path_node_refs(&self, leaf_id: Option<&str>) -> Vec<&TheaterStoryNode>` backed by a linear `HashMap<&str, usize>` index; refactor `resolve_branch_variables`, `resolve_branch_memory_tables`, `resolve_branch_lorebook_state`, `resolve_branch_persona_state`, `resolve_branch_universal_state`, `resolve_branch_summary`, `resolve_branch_stat_data`, `turns_for_node_path`, and `path_to_node` to use zero-copy references (cloning ONLY the resolved leaf value instead of all 500 nodes!).
    2. Split `elaina-rs/crates/core/src/runtime/theater/memory_ops.rs` cleanly along its natural domain boundary into `memory_ops.rs` (memory tables, sidecar queue, chronicles, summaries, ghostwrite, suggestions) and `visual_ops.rs` (background generation, ComfyUI/Colab CG generation, inline illustrations, character visual extraction), preserving 100% of public/internal method signatures.
  - Affected surfaces: `elaina-rs/crates/core/src/runtime/theater/{models.rs,memory_ops.rs,visual_ops.rs,mod.rs,persona_analyzer.rs,universal_state.rs,helpers.rs,turn_engine.rs}`.
  - Path/OS compatibility check: Pure Rust refactor; zero serialization format changes, zero IPC changes, portable across all targets.
  - Implementation steps:
    1. Add `path_node_refs` & `path_node_indices` in `models.rs` using `HashMap<&str, usize>` ($O(n)$) and update every branch resolver + `turns_for_node_path` + `rebuild_active_turns` + `persona_analyzer.rs` / `universal_state.rs` / `helpers.rs` callers to avoid cloning full node paths.
    2. Extract the visual-generation `impl TheaterManager` methods and helper functions from `memory_ops.rs` into `visual_ops.rs` and declare `mod visual_ops;` in `mod.rs`.
    3. Re-run `theater_perf_baseline`, full `elaina-core` theater/stage tests, and `cargo check --workspace --all-targets`.
  - Verification: `cargo test -p elaina-core --test theater_perf_baseline -- --nocapture`, `cargo test -p elaina-core runtime::theater`, `ELAINA_SKIP_WEB_BUILD=1 cargo check --workspace --all-targets`, `npm --prefix elaina-rs/Web run check:docs`.
  - Real-run plan: Measure post-Step-3 `BASELINE_500_NODE_MS` (target `<= 30 ms`, down from `624.66 ms`) and verify all 4 baseline tests + 125+ theater tests pass.
  - Startup sync plan: Deferred until governance wave verification (no UI/IPC changes in Step 3).
  - Rollback/follow-up risks: Ensure zero-copy path walking handles cycle guards (`visited` set) and deleted/missing `parent_id` identically to `path_to_node`.
  - Result:
    - Changed: Implemented Step 3 across 2 disjoint slices — Slice 3A (`models.rs`, `persona_analyzer.rs`, `universal_state.rs`, `turn_engine.rs`): added O(n) zero-clone `path_node_refs` (`<=16`-node `u16` bitmask fast path + `>16`-node `HashMap<&str, usize>` index + cycle guard), `turns_for_node_refs`, and `descendant_ids_of`; migrated all branch resolvers (`variables`, `memory_tables`, `lorebook_state`, `chat_metadata`, `persona_state`, `universal_state`, `story_summary`, `history_window_anchor`, `rebuild_active_turns`, `latest_descendant_of`) and analyzer/universal-state callers to zero-clone traversal. Slice 3B (`memory_ops.rs` `4,298 -> 1,759`, new `visual_ops.rs` `2,550`, `mod.rs`): cleanly separated all 22 visual-generation methods, 9 visual continuity/DNA helpers, and 4 visual unit tests into `visual_ops.rs` with zero behavior change.
    - Verified: `cargo test -p elaina-core --test theater_perf_baseline -- --nocapture` **4/4 PASS**; `cargo test -p elaina-core runtime::theater` **126/126 PASS**; `ELAINA_SKIP_WEB_BUILD=1 cargo check --workspace --all-targets` **PASS** (0 new warnings); `npm --prefix elaina-rs/Web run check:docs` PASS.
    - Real-run result: `BASELINE_500_NODE_MS` dropped from **`624.66 ms` -> `0.75 ms`** (**832× faster**, target `<= 30 ms`); `turns_for_node_path` dropped from `100.27 ms` -> `51.69 ms`.
    - Startup sync result: Deferred to governance wave deploy (no UI/IPC change).
    - Problems encountered: None.
    - Remaining risks/follow-up: Proceed directly to Step 4 (Slim Preset/Worldbook summarization + Session IPC `turns` deduplication with strict Rust↔TS derivation parity tests).
    - Commit: `refactor(theater): add O(n) zero-clone story-tree path_node_refs and split visual_ops.rs (Step 3)`.
- **2026-12-27 (Step 4 — Slim Preset/Worldbook IPC Summarization & Session `turns` Deduplication)**:
  - Scope:
    1. **Slim Catalog Preset & Worldbook Summarization (`3.116 MiB -> <= 300 KiB`)**: In `snapshot_with_options(slim=true)`, serialize ONLY the active preset in full (`slim: false`) and summarize inactive presets (metadata + `promptCount` + `regexCount` + `prompts: []`, `regexScripts: []`, `slim: true`) and summarize all standalone worldbooks (`entries: []`, `entryCount`, `slim: true`, keeping bound/active lightweight metadata); add on-demand IPC commands `theater_preset` (`preset_id`) and `theater_worldbook` (`worldbook_id`) so `TheaterCodexView`, `TheaterPresetTuningDrawer`, and `TheaterWindow` hydrate full preset/worldbook payloads on demand transparently!
    2. **Session IPC `turns` Deduplication (`4.157 MiB -> <= 2.5 MiB`)**: In `serialize_session_for_ipc` / `get_session_payload` (and `turn_engine` / `memory_ops` / `persona_analyzer` / `universal_state` session responses), omit redundant `turns` array (`turns: []`) whenever `story_nodes` is non-empty (preserving `turns` ONLY for legacy tree-less sessions where `story_nodes` is empty!), and derive exact `turns` on the frontend inside `normalizeSession` (`theaterApi.ts`) using a pure exported helper `deriveTurnsFromStoryNodes(storyNodes, activeLeafId)` proven 100% identical to Rust's `turns_for_node_path`!
  - Affected surfaces:
    - Rust: `elaina-rs/crates/core/src/runtime/theater/{mod.rs,models.rs,dispatch.rs}`, `elaina-rs/crates/core/tests/theater_perf_baseline.rs` (update IPC size checks if needed without weakening invariants).
    - Web: `elaina-rs/Web/src/Service/{commandBus.ts,theaterApi.ts}`, `elaina-rs/Web/src/UI/Theater/{TheaterWindow.tsx,TheaterCodexView.tsx}`, `elaina-rs/Web/scripts/{check-theater-stage.mjs,check-theater-compat-runtime.mjs}`.
  - Path/OS compatibility check: Backward-compatible IPC JSON (`slim?: boolean`, `promptCount`, `entryCount`, `turns` reconstructed transparently in `theaterApi.ts` before reaching any React component or Sandbox bridge); portable across Desktop & Android.
  - Implementation steps:
    1. Rust (`ipc-slim-rust-dev`): Add `serialize_preset_for_ipc(preset, slim)` & `serialize_worldbook_for_ipc(wb, slim)` + `get_preset_payload` / `get_worldbook_payload` (`theater_preset`, `theater_worldbook`) in `mod.rs`/`dispatch.rs`; omit redundant `turns` in session IPC serialization when `story_nodes` is non-empty (while keeping Rust in-memory `session.turns` & disk persistence untouched so zero internal Rust callers break!). Add Rust unit tests!
    2. Web (`ipc-slim-web-dev`): Implement `deriveTurnsFromStoryNodes(storyNodes, activeLeafId)` in `theaterApi.ts` matching Rust `turns_for_node_path` field-for-field (`id: "user_${node.id}"`, `userInput`, `userAttachments`, `stageTurn`, `statData` precedence, cycle guard), wire `commandBus.getTheaterPreset` & `getTheaterWorldbook`, and hydrate slim presets/worldbooks transparently on selection in `TheaterWindow.tsx` & `TheaterCodexView.tsx`.
    3. Verify via `theater_perf_baseline` (Slim snapshot `<= 300 KiB`, Largest session IPC `<= 2.5 MiB`), full Rust tests, full Web build + Playwright + corpus tests!
  - Verification: `cargo test -p elaina-core --test theater_perf_baseline -- --nocapture`, `cargo test -p elaina-core runtime::theater`, `Set-Location E:\Elaina\elaina-rs\Web; npm run build`, `check-theater-stage.mjs`, `check-theater-compat-runtime.mjs`, `check-theater-corpus-compat.mjs`.
  - Real-run plan: Measure post-Step-4 `SLIM_SNAPSHOT_BYTES` (`<= 300 KiB` vs `3.116 MiB` baseline) and `LARGEST_SESSION_TOTAL_BYTES` (`<= 2.5 MiB` vs `4.157 MiB` baseline), and verify Playwright Scenarios A–Q + M2 (Codex preset/worldbook editing, switching, MVU floor numbers, Sandbox `getChatMessages`) pass 100% with slim payloads!
  - Startup sync plan: Deferred until Wave 1 (Steps 3–5) completes and verifies cleanly.
  - Rollback/follow-up risks: Ensure `TheaterWindow.tsx` hydrates the active preset whenever user switches active preset or opens Codex/Preset Tuning, and ensure worldbook entry count badges (`世界书 30` / `词条 (12)`) fall back to `wb.entryCount ?? wb.entries.length` so slim worldbooks never display `0 条`!
  - Result:
    - Changed: Implemented Step 4 across 2 disjoint slices — Slice 4A (`models.rs`, `mod.rs`, `dispatch.rs`, `theater_perf_baseline.rs`): added zero-clone `TheaterSessionIpcRef` / `serialize_session_for_ipc` (omitting redundant `turns` when `!story_nodes.is_empty()` with `turnsDerivedFromStoryNodes: true` while preserving legacy empty-tree `turns`), `serialize_preset_for_ipc(preset, slim)` & `serialize_worldbook_for_ipc(wb, slim)` with accurate counts (`promptCount`, `regexCount`, `helperScriptCount`, `entryCount`), `get_preset_payload` / `get_worldbook_payload`, and `theater_preset` / `theater_worldbook` read dispatches + 3 new Rust tests. Slice 4B (`commandBus.ts`, `theaterApi.ts`, `TheaterWindow.tsx`, `TheaterCodexView.tsx`, `TheaterCatalogDrawer.tsx`): added `getTheaterPreset` / `getTheaterWorldbook`, exact Rust-parity `deriveTurnsFromStoryNodes` + `hydrateDerivedSessionTurns` wired across all 37 session-returning API methods, deduped on-demand hydration of slim active presets & mounted worldbooks, and strict save/clone guards in Codex so slim stubs can never overwrite full disk payloads.
    - Verified: `cargo test -p elaina-core --test theater_perf_baseline -- --nocapture` **4/4 PASS**; `cargo test -p elaina-core runtime::theater` **129/129 PASS**; `ELAINA_SKIP_WEB_BUILD=1 cargo check --workspace --all-targets` **PASS**; `Web npm run build` (14 gates + `tsc` + `vite build`, `check:docs` 192 links / 54 files) **PASS**; `check-theater-stage.mjs` **PASS**; `check-theater-compat-runtime.mjs` (Playwright Scenarios A–N, M2, P, Q) **PASS**; `check-theater-corpus-compat.mjs` (104 cards / 458 openings / 9 presets) **PASS**; Node 7/7 `deriveTurnsFromStoryNodes` parity check **PASS**.
    - Real-run result: Slim catalog snapshot dropped **`3.116 MiB` -> `254.92 KiB`** (**-92.0%**, target `<= 300 KiB` beaten); largest session IPC dropped **`4.157 MiB` -> `2.410 MiB`** (**-42.0% bytes**, serialize `90.51 ms` -> **`58.55 ms`**, target `<= 2.5 MiB` beaten).
    - Startup sync result: Deferred to end of Wave 1 (after Step 5).
    - Problems encountered: None blocking.
    - Remaining risks/follow-up: Proceed directly to Step 5 (shared Desktop & Android `sandbox_protocol` core).
    - Commit: `perf(theater): summarize slim presets/worldbooks and deduplicate session turns IPC (Step 4)`.
- **2026-12-27 (Step 5 — Shared Desktop & Android `sandbox_protocol` Core)**:
  - Scope: Eliminate ~88.7% code duplication (~1,300 lines) between `elaina-rs/crates/tauri/src/sandbox_protocol.rs` and `elaina-rs/crates/theater-android/src/sandbox_protocol.rs` by extracting the shared proxy/media-cache/security/response/asset core into `elaina-rs/crates/core/src/infra/sandbox_protocol.rs` with thin platform adapters preserving Desktop vs Android differences (such as Android `Cross-Origin-Resource-Policy: cross-origin` headers, Android `512 MiB` vs Desktop `2 GiB` disk cache cap, and platform asset resolution hooks).
  - Affected surfaces: `elaina-rs/crates/core/src/infra/{mod.rs,sandbox_protocol.rs}`, `elaina-rs/crates/tauri/src/sandbox_protocol.rs`, `elaina-rs/crates/theater-android/src/sandbox_protocol.rs`.
  - Path/OS compatibility check: Strictly respects `check:core-boundaries` (`infra` layer has zero references to `service`/`runtime`/`engine` or `tauri`!), portable across Windows, Linux, macOS, and Android.
  - Implementation steps:
    1. Diff Desktop `crates/tauri/src/sandbox_protocol.rs` vs Android `crates/theater-android/src/sandbox_protocol.rs` carefully to enumerate every genuine platform difference (headers, cache limits, asset root/bundle loading, Tauri `http::Response` construction).
    2. Extract shared pure/HTTP-agnostic protocol logic (SSRF guards, URL parsing, CDN/proxy fetching, `MediaDiskCache` integration, MIME sniffing, CSP/header builders, local gallery/sandbox asset resolution, diagnostics counters) into `elaina-rs/crates/core/src/infra/sandbox_protocol.rs` (using `http` or plain `SandboxHttpResponse { status, headers, body }` so `elaina-core` needs zero `tauri` dependency!).
    3. Refactor both `crates/tauri/src/sandbox_protocol.rs` and `crates/theater-android/src/sandbox_protocol.rs` into thin adapters delegating to `elaina_core::infra::sandbox_protocol` while preserving 100% of existing public symbols and platform headers/limits.
    4. Verify `cargo test -p elaina-core sandbox_protocol`, `cargo test -p elaina-tauri sandbox_protocol`, `ELAINA_SKIP_WEB_BUILD=1 cargo check --workspace --all-targets`, and `npm --prefix elaina-rs/Web run check:core-boundaries`.
  - Verification: `cargo test -p elaina-core sandbox_protocol`, `ELAINA_SKIP_WEB_BUILD=1 cargo check --workspace --all-targets`, `npm --prefix elaina-rs/Web run check:core-boundaries`, `npm --prefix elaina-rs/Web run check:docs`, `deploy-debug.ps1 -NoRestart -SkipWeb` + 4s hidden smoke (Wave 1 deploy checkpoint!).
  - Real-run plan: Verify both Desktop (`elaina-tauri`) and Android (`elaina-theater-android`) compile cleanly against the shared core with all sandbox protocol unit tests passing, and deploy verified Debug binary to `Startup/elaina-tauri-debug.exe`.
  - Startup sync plan: Deploy verified debug build via `elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb` at completion of Wave 1 (Steps 2–5).
  - Rollback/follow-up risks: Preserve Android `CORP: cross-origin` and `512 MiB` cache cap verbatim; guard `check:core-boundaries` so `elaina-core::infra::sandbox_protocol` imports only `infra`/std/third-party crates.
  - Result:
    - Changed: Implemented Step 5 — extracted Tauri-free shared `elaina-sandbox` protocol engine (`SandboxHttpRequest`/`SandboxHttpResponse`, `SandboxPlatformProfile::desktop()`/`android()`, SSRF guards, proxy fetch, `MediaDiskCache`, MIME sniffing, CSP/CORP headers, local gallery & static asset callbacks, 18 shared unit tests) into `elaina-rs/crates/core/src/infra/sandbox_protocol.rs` (2,787 lines, wired in `infra/mod.rs`), reducing `crates/tauri/src/sandbox_protocol.rs` from `2,521 -> 260` lines (-89.7%) and `crates/theater-android/src/sandbox_protocol.rs` from `1,566 -> 190` lines (-87.9%) (-850 net lines, 0 duplicated engine logic); updated static Rust CORP assertions in `check-theater-stage.mjs` (#45b, #48a).
    - Verified: `cargo test -p elaina-core sandbox_protocol` (18/18), `media_disk_cache` (5/5), `elaina-tauri sandbox_protocol` (2/2), `elaina-theater-android sandbox_protocol` (1/1) PASS; `ELAINA_SKIP_WEB_BUILD=1 cargo check --workspace --all-targets` PASS; `npm run check:core-boundaries` (0 violations) & `check:linux-compat` PASS.
    - Real-run result: `Web npm run build` (14 gates + `tsc` + `vite build`), `check-theater-stage.mjs`, `check-theater-compat-runtime.mjs` (Scenarios A–N, M2, P, Q), and `check-theater-corpus-compat.mjs` (104 cards / 458 openings / 9 presets) all PASS (`WAVE1_WEB_EXITS: build=0 stage=0 runtime=0 corpus=0`).
    - Startup sync result: Deployed Wave 1 + hotfixes to `Startup/elaina-tauri-debug.exe` (`72,929,792 B`, SHA-256 `55F4EDA45FAE5167D02D50E50B00A56280FFC5FB80220F56401DC900EAD3AF37`); hidden 4s `--low-memory-sleep` smoke `PID 27768` (`ALIVE_AT_4S=True`). Release `Startup/elaina-tauri.exe` untouched.
    - Problems encountered: None.
    - Remaining risks/follow-up: Wave 1 (Steps 1–5) complete; Wave 2 (Step 6 Codex 8-module split, Step 7 `TheaterWindow` domain stores, Step 8 on-demand card/session loading + SQLite index) ready next.
    - Commit: `refactor(sandbox): share Desktop and Android sandbox_protocol via elaina-core::infra (Step 5)` (`ab7cb311`).
- **2026-12-27 (Live Production Hotfixes — 180s Stream Header Timeout & MVU-Protected `<comment>`/`<summary>` Extraction)**:
  - Scope:
    1. Fix premature `45s` `Streaming theater chat timed out waiting for response headers after 45s` failures on long-context (`35k–50k+` tokens) thinking / anti-truncation relays (e.g. `api.chr1.com`) by lifting Theater streaming response-header timeout floor to `180s` (and `60s` for non-Theater streaming, still respecting higher user configs) with `key_pool` failover on header timeout.
    2. Fix `<comment>...</comment>` OOC prose leak on MVU cards + presets (e.g. `女神堕落系统` + `Meowssiah-2.1.9-3`) where card-level unclosed `<UpdateVariable>` regexes matched backtick-quoted `` `<UpdateVariable>` `` inside `<comment>` and swallowed `</comment>`, by extracting standalone `<comment>`/`<summary>` into `presetMetaNotes` BEFORE `runTheaterDisplayRegexScripts` whenever no active display regex targets them (plus unclosed trailing `<comment>` fallback).
  - Affected surfaces: `elaina-rs/crates/core/src/infra/providers/openai_compat_client.rs`, `elaina-rs/Web/src/UI/Theater/renderers/theaterTurnPipeline.ts`, `elaina-rs/Web/scripts/check-theater-stage.mjs`.
  - Path/OS compatibility check: Pure Rust + TypeScript; portable across all OSes.
  - Implementation steps:
    1. Add `streaming_header_timeout_secs` + key-pool header-timeout failover + 2 unit tests in `openai_compat_client.rs`.
    2. Extract unconsumed `<comment>`/`<summary>` pre-regex + add unclosed trailing `<comment>` defense-in-depth in `theaterTurnPipeline.ts` + executable regression test in `check-theater-stage.mjs` Check #52.
    3. Run full Rust + Web + Playwright + Corpus verification and deploy Debug binary to `Startup/elaina-tauri-debug.exe`.
  - Verification: `cargo test -p elaina-core openai_compat_client` (34/34), `Web npm run build` (14 gates), `check-theater-stage.mjs`, `check-theater-compat-runtime.mjs`, `check-theater-corpus-compat.mjs`, `deploy-debug.ps1 -NoRestart -SkipWeb`, hidden 4s smoke.
  - Real-run plan: Deploy verified Debug build to `Startup/elaina-tauri-debug.exe` so user can re-test `女神堕落系统` + `gemini-4-hydrogen-抗截断` immediately.
  - Startup sync plan: `deploy-debug.ps1 -NoRestart -SkipWeb` (release `Startup/elaina-tauri.exe` untouched).
  - Rollback/follow-up risks: None; pre-regex extraction only runs when no enabled display regex targets `comment`/`summary`.
  - Result:
    - Changed: (1) `openai_compat_client.rs`: added `streaming_header_timeout_secs` (`180s` floor for Theater / `pre_budgeted`, `60s` floor for non-Theater streaming, preserving higher user configs), `total_cap_secs = max(header_timeout + 300)`, and `key_pool` failover on header timeout + 2 new unit tests. (2) `theaterTurnPipeline.ts`: extracted standalone `<comment>`/`<summary>` into `presetMetaNotes` BEFORE `runTheaterDisplayRegexScripts` whenever no active display regex targets them, plus unclosed trailing `<comment>` defense-in-depth fallback. (3) `check-theater-stage.mjs`: updated Checks #45b/#48a for shared `core::infra::sandbox_protocol` and added Check #52 executable regression reproducing `女神堕落系统` unclosed `<UpdateVariable>` regex + `<comment>...\`<UpdateVariable>\`...</comment>` (`0` OOC leak).
    - Verified: `cargo test -p elaina-core openai_compat_client` **34/34 PASS**; `Web npm run build` (14 gates + `tsc` + `vite build`, `check:docs` 192 links / 54 files), `check-theater-stage.mjs`, `check-theater-compat-runtime.mjs` (Playwright Scenarios A–N, M2, P, Q), and `check-theater-corpus-compat.mjs` (104 cards / 458 openings / 9 presets) all PASS (`WAVE1_WEB_EXITS: build=0 stage=0 runtime=0 corpus=0`).
    - Real-run result: Verified executable regression against exact `女神堕落系统` + `Meowssiah-2.1.9-3` payload (`0` OOC prose leak, full `作者附注` captured in `presetMetaNotes`, `<StatusPlaceHolderImpl/>` intact); foreground live relay & WebView2 re-test pending user confirmation on `Startup/elaina-tauri-debug.exe`.
    - Startup sync result: Deployed to `Startup/elaina-tauri-debug.exe` (`72,929,792 B`, SHA-256 `55F4EDA45FAE5167D02D50E50B00A56280FFC5FB80220F56401DC900EAD3AF37`), hidden 4s `--low-memory-sleep` smoke `PID 27768` (`ALIVE_AT_4S=True`). Release `Startup/elaina-tauri.exe` untouched.
    - Problems encountered: None.
    - Remaining risks/follow-up: Ready for Wave 2 (Step 6 `TheaterCodexView` 8-module split -> Step 7 `TheaterWindow` domain-scoped external stores -> Step 8 on-demand card/session loading + SQLite index -> Step 9 final comparison).
    - Commit: `fix(theater): lift stream header timeout to 180s and protect <comment>/<summary> from MVU regexes`.
