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
