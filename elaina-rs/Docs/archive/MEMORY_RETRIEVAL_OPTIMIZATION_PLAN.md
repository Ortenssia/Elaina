# Memory Retrieval Optimization Plan

Status: verified on Windows and ready to commit; live-provider compatibility
remains a documented follow-up.

Planning update: 2026-07-24.

## Purpose

Reduce per-turn latency and cost on the dialogue memory hot path
(`service/memory/context_builder.rs` + `semantic_retriever.rs` +
`consolidator.rs`) without changing character-memory behavior.

## Diagnosis (current behavior)

- `build_memory_context_inner` calls `repo.get_all_lore_entries()` on EVERY
  turn, cloning and scanning the entire world book each time
  (`context_builder.rs:145`).
- `SemanticMemoryRetriever::rank_lore_entries` embeds the query and then embeds
  each candidate lore entry **sequentially** (`.await` per entry). On a cold
  cache that is `1 + N` serial network round-trips before the main reply LLM
  call can run (`semantic_retriever.rs:73-90`).
- The in-memory embedding cache is an unbounded `RwLock<HashMap>` that only ever
  grows (`semantic_retriever.rs:19,55`).
- `consolidate_memory_exchange` issues one extra LLM call after EVERY turn, even
  for contentless acknowledgements (`consolidator.rs`).

## Changes

1. **Batch embeddings (points 1+3).** Add `OpenAiCompatClient::embeddings_batch`
   (OpenAI-compatible `input: [..]`). In `rank_lore_entries`, resolve the query
   and all uncached entry contents in a SINGLE batch request instead of `1 + N`
   serial calls. Cached entries (in-memory or DB) are served without a network
   call; only the misses are batched. This collapses the cold-path serial chain
   — the substance of the "parallelize retrieval" request, since the local
   SQLite reads are already fast and the network embedding call was the real
   serial cost.
2. **Bounded embedding cache (point 4).** Replace the unbounded in-memory map
   with a capacity-bounded cache (FIFO eviction) so long sessions cannot grow
   memory without limit. The durable DB embedding cache remains the source of
   truth.
3. **Active-lore TTL cache (point 2).** `MemoryService` caches the world-book
   entries with a short TTL and passes them into `build_memory_context`, so
   rapid multi-turn exchanges do not re-scan the full table each turn. Worst-
   case staleness is bounded by the TTL; world-book edits are rare.
4. **Consolidation skip-gate (point 5).** Skip the consolidation LLM call only
   when the user input and both assistant-language outputs are all empty or an
   explicit low-information filler token. Dialogue turns are STILL recorded so
   history/short-term memory is unaffected; only the extraction LLM call is
   skipped. Punctuation and emoji are retained because they may carry emotion,
   and a substantive assistant reply may introduce a milestone or lore.

## Non-goals

- No change to retrieval ranking semantics, budgets, or persona assembly.
- True `spawn_blocking` parallelization of the synchronous SQLite reads is NOT
  done: those reads are local and fast; the dominant per-turn cost is the
  embedding network call (addressed by change 1) and the full lore scan
  (addressed by change 3). Revisit only if profiling shows DB read time matters.

## Verification

Static review only in this session (the sandbox has no Rust toolchain and blocks
the toolchain download and privilege escalation). REQUIRED on the Windows host
before commit:

- `cargo fmt -p elaina-core`
- `cargo check -p elaina-core`
- `cargo test -p elaina-core service::memory`
- `cargo test -p elaina-core infra::providers`

## Result Record (2026-07-24)

Changed:

- `infra/providers/openai_compat_client.rs`: added `embeddings_batch(model,
  inputs)` sending an OpenAI-compatible `input: [..]` and re-ordering results by
  the response `index`.
- `service/memory/semantic_retriever.rs`: replaced the unbounded cache with a
  FIFO-bounded `BoundedEmbeddingCache` (cap 4096); rewrote `rank_lore_entries`
  to resolve query + entry embeddings via `resolve_embeddings`, which serves
  cache/DB hits locally and fetches all misses in ONE `embeddings_batch` call.
  Added `cache_get`/`cache_put` helpers that scope the lock guard to the call so
  a read can never overlap a write on the same lock. Added 2 cache unit tests.
- `service/memory/mod.rs`: `MemoryService` gained a TTL'd `lore_cache`
  (`LORE_CACHE_TTL = 20s`) via `cached_lore_snapshot`, passed into
  `build_memory_context`.
- `service/memory/context_builder.rs`: threaded `cached_lore:
  Option<Vec<LoreEntry>>` through `build_memory_context`, `_with_keywords`,
  `_with_budget`, and `_inner`; `_inner` uses it in place of
  `repo.get_all_lore_entries()` when present.
- `service/memory/consolidator.rs`: added `is_trivial_exchange` and a skip-gate
  that returns current mood/intimacy without an LLM call for contentless turns
  (dialogue turns are still recorded). Added 2 predicate unit tests.

Verified:

- Static review only (the sandbox has no Rust toolchain, and the toolchain
  download plus privilege escalation are both blocked, so no local compile was
  possible). Confirmed by inspection: brace/bracket balance holds in all five
  files; the sole production caller (`MemoryService::get_memory_context_with_scope`)
  and all four context-builder signatures line up; no other Rust caller of the
  context-builder functions exists; the context-builder test module does not use
  the changed signatures; the lock-guard overlap risk was removed via
  `cache_get`/`cache_put`; no CRLF was introduced.
- REQUIRED on the Windows host before commit:
  `cargo fmt -p elaina-core`,
  `cargo check -p elaina-core`,
  `cargo test -p elaina-core service::memory`,
  `cargo test -p elaina-core infra::providers`.

Real-run result:

- Not run in this session. Behavior is intended to be identical to the previous
  implementation aside from latency/cost; a live dialogue smoke on the Windows
  host should confirm lore triggering and semantic ranking are unchanged.

Remaining risks/follow-up:

- `embeddings_batch` assumes the provider accepts array `input` (standard for
  OpenAI-compatible endpoints); if a configured provider does not, fall back to
  per-text `get_embedding`. Confirm against the configured embedding provider
  during real-run.
- Worst-case lore staleness is `LORE_CACHE_TTL` (20s); tune if world-book edits
  need to reflect faster.
- The trivial-exchange filler list is intentionally small; extend cautiously.

Commit:

- Pending local verification.

## 2026-08-07 Windows Verification And Remediation Pass

Status: completed.

Scope:

- Verify the existing memory hot-path optimization on the current Windows
  checkout, repair any compile, formatting, test, or behavioral defects found,
  and commit this update independently from the V7 agent-runtime work.

Affected surfaces:

- `crates/core/src/infra/providers/openai_compat_client.rs`
- `crates/core/src/service/memory/{mod,context_builder,semantic_retriever,consolidator}.rs`
- this planning and result record

Path/OS compatibility check:

- No production path behavior changes are planned. Provider requests remain
  HTTP/JSON and the caches remain process-local or repository-backed through
  existing abstractions, so the implementation must stay platform-neutral.

Implementation steps:

1. Run formatting, compilation, and focused provider/memory tests against the
   current Windows toolchain.
2. Review batch-response validation, cache eviction/locking, lore-cache
   invalidation bounds, and the consolidation skip predicate.
3. Apply only defects demonstrated by the checks or focused review.

Verification:

- `cargo fmt --check` for the affected Rust files after formatting.
- `cargo check -p elaina-core`.
- `cargo test -p elaina-core service::memory`.
- `cargo test -p elaina-core infra::providers`.
- A focused executable/unit scenario covering any repaired edge case.

Real-run plan:

- Use the focused Rust tests as the background-silent executable evidence for
  cache, provider-response, and consolidation behavior. Live-provider latency
  remains unverified unless a configured provider can be exercised without
  exposing credentials.

Startup sync plan:

- Not applicable to this isolated core-library update; no Tauri application
  build is required unless the change expands into a user-facing shell path.

Rollback/follow-up risks:

- Preserve the previous per-text embedding route as a possible compatibility
  fallback if a configured OpenAI-compatible provider rejects array input.
- Do not combine V7 agent-runtime files in this commit.

Result record:

Changed:

- Added strict batch-response validation for count, index range, duplicate
  indices, empty vectors, non-numeric values, and non-finite values before an
  embedding can be associated with an input text.
- Changed batch resolution to require a complete one-to-one result set instead
  of silently substituting empty vectors, and to refetch empty cache entries.
- Serialized lore-cache refreshes with a write-lock double-check, prevented
  empty queries from refreshing unused lore, and stopped swallowing the first
  snapshot read error.
- Narrowed the consolidation skip gate so emoji/punctuation and substantive
  assistant replies are still consolidated; added an executable SQLite-backed
  test proving genuinely trivial exchanges keep state and persist both turns
  without reaching the network.
- Added four provider parser tests covering response reordering and malformed
  response rejection, in addition to the existing memory cache and
  consolidation predicate tests.

Verified:

- `rustfmt --edition 2021 --check` passed for the five affected Rust files.
- `cargo check -p elaina-core` passed on Windows with pre-existing unrelated
  warnings.
- `cargo build -p elaina-core` passed on Windows.
- `cargo test -p elaina-core service::memory` passed: 19 tests, including the
  SQLite-backed no-network consolidation scenario.
- `cargo test -p elaina-core infra::providers` passed: 5 tests, including all
  four new batch-response parser cases.

Real-run result:

- The focused Rust tests executed the cache, context selection, trivial-turn
  gate, and provider-response parsing paths as background-silent executable
  evidence. No live provider request was sent, so provider-specific acceptance
  of array `input` and end-to-end latency remain unverified.

Startup sync result:

- Not applicable. This commit changes only `elaina-core`; no Tauri executable
  or frontend artifact was rebuilt or deployed.

Problems encountered:

- Review found that the initial batch parser sorted a compressed response by
  `index` without proving completeness or uniqueness. A missing or duplicate
  item could therefore attach an embedding to the wrong text. The strict
  parser and regression tests close that defect.
- The first run of the new SQLite-backed test used the repository re-export
  path instead of its module path and failed to compile. The import was
  corrected, after which the full focused memory suite passed.
- The Windows filesystem cannot hard-link Cargo incremental artifacts, so
  Cargo copied them instead. This affected build speed only.

Remaining risks/follow-up:

- Confirm array `input` against the configured embedding provider during a
  credentialed dialogue smoke. If unsupported, add a documented per-text
  compatibility fallback.
- Lore edits may remain invisible for at most 20 seconds by design.
- No V7 agent-runtime files are part of this update.

Commit:

- `perf(memory): optimize and validate retrieval hot path`
