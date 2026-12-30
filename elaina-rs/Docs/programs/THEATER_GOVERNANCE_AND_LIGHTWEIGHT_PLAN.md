# Theater Performance Baseline & Architecture Governance Plan

**Status**: Steps 1–9 Completed (2026-12-27); historical execution log archived (2026-12-29). Follow-up audit remediation is tracked in [THEATER_AUDIT_REMEDIATION_PLAN.md](./THEATER_AUDIT_REMEDIATION_PLAN.md).
**Related**: [THEATER_ARCHITECTURE.md](../reference/THEATER_ARCHITECTURE.md) | [THEATER_CONSCIOUSNESS_PLAN.md](./THEATER_CONSCIOUSNESS_PLAN.md) | [THEATER_WORLD_SYSTEM_PLAN.md](./THEATER_WORLD_SYSTEM_PLAN.md).

This program defines the repeatable performance baseline and 9-step lightweighting governance benchmarks following the `63c06930` Git checkpoint commit.

## Baseline & Target Metrics

Recorded against the local library (`104` cards, `61` sessions, `9` presets) and synthetic `500`-heavy-node benchmark (`crates/core/tests/theater_perf_baseline.rs`) under the same build profile and hardware:

| Metric | Reference | Baseline (`63c06930`) | Target | Verified Result |
|---|---:|---:|---:|---:|
| Slim catalog snapshot JSON | 3.12 MiB | **3.116 MiB** (`3,267,122 B`; presets 79.2%, worldbooks 13.1%) | <= 300 KiB | **254.93 KiB** (-92.0%, 8.82 ms; Steps 4 & 9) |
| Largest session IPC JSON | 4.16 MiB | **4.157 MiB** (`4,358,880 B`; turns 1.747 MiB / storyNodes 2.269 MiB; 86.06 ms) | <= 2.5 MiB | **2.249 MiB** on live 35-node heavy session (`turns=2 B`, 7 dedup blobs) |
| 500-heavy-node 5x branch queries (Debug) | 182 ms | **624.66 ms** (+ `turns_for_node_path` 100.27 ms) | <= 30 ms | **0.75–1.27 ms** (~490–832x faster; Steps 3 & 9) |
| TavernCompat steady page flip | 10–15 ms | 10–15 ms | No regression | 10–15 ms |
| 104-card backend private memory | ~143 MiB | ~143 MiB (cold load 3.24 s) | <= 60 MiB (Step 8) | **+1.26 MiB** on open / **+34.92 MiB** at full LRU cap (warm load **33.32 ms**; Steps 8 & 9) |

## Completed 9-Step Roadmap

1. **Git Checkpoint** — Completed (`63c06930`).
2. **Repeatable Performance & RP Behavior Baseline** — Added `crates/core/tests/theater_perf_baseline.rs`.
3. **Rust Low-Risk Split & Story-Tree `O(n)` Zero-Copy Traversal** — Split `visual_ops.rs` from `memory_ops.rs`; added zero-copy `path_node_refs`.
4. **IPC Slim Summarization & Session `turns` Deduplication** — Summarized non-active presets and standalone worldbooks (`theater_preset` / `theater_worldbook` on-demand fetch) and eliminated redundant session `turns` IPC serialization (`deriveTurnsFromStoryNodes` parity).
5. **Shared Desktop & Android `sandbox_protocol`** — Extracted `crates/core/src/infra/sandbox_protocol.rs` with thin desktop and Android adapters.
6. **`TheaterCodexView` Modularization** — Split Codex into 8 lazy-loaded domain tabs under `Web/src/UI/Theater/Codex/`.
7. **`TheaterWindow` Domain-Scoped External Stores** — Introduced domain-scoped `useSyncExternalStore` stores under `Web/src/UI/Theater/stores/`.
8. **On-Demand Card/Session Disk Loading & Memory Governance** — Added SQLite `theater_index.db` metadata index and LRU hot cache (`index_store.rs`).
9. **Final Baseline Comparison & Verification** — Verified full benchmark targets, Playwright/corpus gates, and build deployment.

## Scope Boundary Rule

Keep this document strictly for Theater performance baselines and lightweighting governance. Log Consciousness, World System, Companion Stage, HTTP transport, or audit remediation changes in their owning program documents rather than appending catch-all entries here.

## Execution History

- Full verbatim Step 2–9 records plus 2026-12-27 through 2026-12-29 hotfix, Phase 5/5.1, and governance logs: [archive/THEATER_GOVERNANCE_AND_LIGHTWEIGHT_HISTORY.md](../archive/THEATER_GOVERNANCE_AND_LIGHTWEIGHT_HISTORY.md).

---

## Pre-Release Performance Optimization Sprint (Completed)

- **Scope**:
  1. **Rust Storage & Clone Deduplication (`models.rs`, `turn_engine.rs`)**: Add ancestor-equality elision for `story_node.chat_metadata` (plus lossless retroactive compaction on save/load) cutting ~33–49% off large SPreset session files, RAM, and clones without altering `resolve_branch_chat_metadata` branch isolation; skip `st_chat` build when the active preset has no SPreset scripts enabled.
  2. **Rust Slim Snapshot, Single-Pass Save Hashing & Regex Caching (`mod.rs`, `index_store.rs`, `runtime/theater/persona_analyzer.rs`, `helpers.rs`)**: Bring the live slim catalog snapshot back under `300 KiB` (`theater_perf_baseline` 5/5 PASS) by omitting unused top-level `cardConsciousnessPrefs` on slim snapshots, scoping `cardWorldLaws`/`cardWorldInferenceRules` to `active_card_id`, and omitting redundant empty-string placeholders in `CardSummary::to_slim_ipc_value` (preserving array fields for Web safety); compute FNV-1a + SHA-256 in a single pass over serialized bytes in `write_atomic_compact_json_hashed` and pass precomputed SHA-256 into `mark_persisted` (eliminating 1–2 redundant full-session serializations per save); cache `RegexBuilder::new` in `lore_key_matches_text` and `regex_script_matches_raw_opening`.
  3. **Web Bundle Splitting & Streaming/100-Turn Render Optimization (`Web/src/UI/Theater/**`)**: Fix 3 broken `React.lazy` splits (`SyncArrowsIcon`, `ReaderWaveformIcon`, `TheaterSharedStylesContext`) and lazy-load conditional subtrees (`TheaterReaderBar`, `TheaterLeftFolio`, `TheaterUniversalStatusBar`/`TheaterUniversalMap`, `TheaterStatusDockWing`/`TheaterMemoryLedgerPanel`); eliminate duplicate full-turn streaming parse and MVU macro walk in `TheaterLiveStreamSection`; clamp `floorDepth` cache keys to `maxConfiguredRegexDepth + 1` in `TheaterWindow`/`TheaterCanvasStreamView`; WeakMap-cache `stat_data` macro expansion once in `buildWidgetSeedContext` and decouple `chatMessages` envelope construction from `activePageIndex`.
  4. **Formal Release & Push**: After all automated Rust/Web/Playwright gates pass, refresh stale metrics in `Docs/STATUS.md`, run Debug plus user-authorized formal Release build (`Startup/elaina-tauri.exe`) + `--reliability-smoke`, commit, and push `origin main`.
- **Affected surfaces**: `crates/core/src/runtime/theater/{models.rs, turn_engine.rs, mod.rs, index_store.rs, persona_analyzer.rs, helpers.rs}`, `Web/src/UI/Theater/**`, `Docs/programs/THEATER_GOVERNANCE_AND_LIGHTWEIGHT_PLAN.md`, `Docs/STATUS.md`.
- **Path/OS compatibility check**: Portable Rust and TypeScript changes with zero hard-coded paths; shared identically across desktop and Android.
- **Implementation steps**:
  1. Execute parallel Rust dedup/slim/hashing/regex-cache and Web bundle/streaming/render optimizations.
  2. Run full Rust tests (`elaina-core`, `theater_perf_baseline`, `theater_long_rp_regression`, `theater_preset_compat`, Android check), Web `npm run build`, and `npm run check:theater-compat`.
  3. Deploy Debug and user-authorized formal Release (`Startup/elaina-tauri.exe`) and run `--reliability-smoke`.
  4. Update `Docs/STATUS.md`, close the Result Record, commit, and push `origin main`.
- **Verification**:
  - `cargo check --workspace`
  - `cargo check -p elaina-theater-android`
  - `cargo test -p elaina-core`
  - `npm --prefix E:\Elaina\elaina-rs\Web run build`
  - `npm --prefix E:\Elaina\elaina-rs\Web run check:theater-compat`
  - `Startup/elaina-tauri.exe --reliability-smoke`
- **Real-run plan**: Live `theater_perf_baseline` slim-snapshot measurement, Playwright Scenarios A–N/M2/P/Q, and exact Release executable `--reliability-smoke`.
- **Startup sync plan**: Deploy both verified Debug (`Startup/elaina-tauri-debug.exe`) and user-authorized formal Release (`Startup/elaina-tauri.exe`).
- **Rollback/follow-up risks**: Zero breaking schema changes (ancestor elision relies on existing `resolve_branch_chat_metadata` parent-chain walk; slim snapshot omits only unused/empty keys).

### Result Record

- **Changed**:
  - `runtime/theater/{models.rs, turn_engine.rs}`: added ancestor-equality elision and lossless retroactive compaction (`compact_redundant_node_chat_metadata`) for `story_node.chat_metadata` (preserving exact `resolve_branch_chat_metadata` branch isolation and subtree-edit stripping), plus skipped non-SPreset `catgod_oracle` and `lorebookEntries` cloning in `prepare_turn`.
  - `runtime/theater/{mod.rs, index_store.rs, persona_analyzer.rs, helpers.rs}`: restored the live slim snapshot under `300 KiB` (`371,253 B -> 303,151 B` / `296.05 KiB`) by slimming non-active `cardConsciousnessPrefs`, scoping world rules/laws to `active_card_id`, and omitting 7 empty-string card placeholders; added single-pass FNV-1a + SHA-256 save hashing (`write_atomic_compact_json_with_hashes` + `precomputed_disk_sha256`) eliminating redundant full-session serializations; added bounded regex caches (`cached_lore_key_regex`, `cached_opening_regex`).
  - `Web/src/UI/Theater/**` & `Docs/STATUS.md`: fixed 3 broken `React.lazy` splits (`SyncArrowsIcon`, `ReaderWaveformIcon`, `TheaterSharedStylesContext`) and lazy-split 8 conditional panels/drawers (`TheaterWindow` chunk `1,222.27 kB -> 1,013.15 kB`, `-17.1%` raw / `370.71 kB -> 317.06 kB` gzip, `-14.5%`); eliminated duplicate `tavern_compat` streaming parse & MVU macro walk; clamped `floorDepth` cache keys to `maxConfiguredRegexDepth + 1`; WeakMap-cached `stat_data` macro expansion; decoupled `chatMessages` from `activePageIndex`; refreshed stale metrics in `Docs/STATUS.md`.
- **Verified**: `elaina-core --no-default-features --lib` 966/966 PASS, all 8 Theater integration suites 84/84 PASS (incl. `theater_perf_baseline` 5/5 PASS at `296.05 KiB <= 300 KiB`), `elaina-tauri --lib` 57/57 PASS, `cargo check --workspace` / `elaina-theater-android` PASS (0 warnings in `elaina-core`), `Web npm run build` (14 gates incl. `check:release-gate` v1.0.0 & `check:docs` 255/58) PASS, `npm run check:theater-compat` (unit/budget `142.7 KB / 700 KB` + Playwright A–N/M2/P/Q) PASS, `git diff --check` PASS.
- **Real-run result**: Verified live `theater_perf_baseline` against the local library (`142` cards / `91` sessions), Playwright UI harness, and exact Release executable `Startup/elaina-tauri.exe --reliability-smoke` (`EXIT=0`); env-gated Postgres unit/handbook tests require `ELAINA_DATABASE_URL`, and live visual/provider ergonomics await user playtest.
- **Startup sync result**:
  - Debug: `Startup/elaina-tauri-debug.exe` (`81,267,712` bytes, SHA-256 `FC50B99A479C55E620BB3CC6D247B20BF9111A55CDBB58584E1A346A10D92390`).
  - Formal Release: `Startup/elaina-tauri.exe` (`43,888,128` bytes, SHA-256 `F16F383B2DA7E8B1A5FA2BA31347423A4C00E76C81CC05CCEC9341C8E5EBC4EC`, `SRC == DST` verified).
- **Problems encountered**: Adjusted `prepare_turn` non-SPreset optimization to retain `st_chat` turn envelopes while skipping `catgod_oracle`/`lorebookEntries` cloning so `tests.rs:1888` remained green.
- **Remaining risks/follow-up**: Optional future follow-up to lazy-load global `regexScripts` `replaceString` if the local library grows past 200+ cards; Consciousness Batches C–E remain planned next.
- **Commit**: `perf(theater): optimize session storage, slim IPC, bundle splits, and release build`
