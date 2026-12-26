# Theater Performance Baseline & Architecture Governance Plan

This program tracks the disciplined 9-step lightweighting and architecture governance cycle following the `63c06930` Git checkpoint commit. During this cycle, **new large features are frozen**; each step is independently verified, compared against the repeatable baseline, and committed cleanly.

## Baseline & Target Metrics

Recorded against the local library (`104` cards, `61` sessions, `9` presets) and synthetic `500`-heavy-node benchmark under the same build profile and hardware:

| Metric | Reference | Baseline (`63c06930`) | Target | Current |
|---|---:|---:|---:|---:|
| Slim catalog snapshot JSON | 3.12 MiB | **3.116 MiB** (`3,267,122 B`; presets 79.2%, worldbooks 13.1%) | ≤ 300 KiB | 3.116 MiB |
| Largest session IPC JSON | 4.16 MiB | **4.157 MiB** (`4,358,880 B`; turns 1.747 MiB / storyNodes 2.269 MiB; 86.06 ms) | ≤ 2.5 MiB | 4.157 MiB |
| 500-heavy-node 5× branch queries (Debug) | 182 ms | **624.66 ms** (+ `turns_for_node_path` 100.27 ms) | ≤ 30 ms | 624.66 ms |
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
  - Result: In progress.
