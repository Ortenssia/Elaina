# Hot Path Complexity Reduction Plan

Status: implemented; Windows real-run pending (2026-09-27)

Follow-up to the algorithmic passes recorded in
[MEMORY_FOOTPRINT_AND_PERFORMANCE_PLAN.md](./MEMORY_FOOTPRINT_AND_PERFORMANCE_PLAN.md)
(repeated-scan follow-up, shared lore snapshots, cached norms/SIMD, indexed
hit regions, coalesced render sync). That program already removed the large
per-turn and per-frame costs; this plan targets the remaining super-linear
work found in a fresh audit of per-turn and per-poll paths.

## Audit summary (2026-09-27)

Already linear or bounded, left unchanged: lore keyword matching (precompiled
matchers, per-depth history memo), semantic scoring (cached norms, SIMD),
mascot RAF loop (prepared layers, cached rect), alpha hit regions (single
linear run merge), scheduler due-jobs (hash set), RP alternative selection
(hash set), bounded ring buffers using `remove(0)` (≤ a few dozen items).

Remaining hot spots:

| Path | Frequency | Before | After |
|---|---|---|---|
| `rank_user_facts_for_query` (memory context) | every dialogue turn | per fact: rebuild query n-gram set from heap `String`s, build candidate set from heap `String`s, then `O(Q·C)` substring scans for bigram overlap, and format the searchable text twice | query grams built once as packed integer keys; one allocation-free pass per candidate computes both overlap ratio and bigram hit: `O(Q + ΣC)` |
| `HandbookStore::read` → `Handbook::dialogue_context` | every dialogue turn | deep-clones the entire handbook, including the unbounded edit `history` (each change holds full before/after entries): `O(H)` per turn and growing forever | borrows under the store lock; clones nothing but the ≤16 serialized entries |
| `Handbook::dialogue_context` sort | every dialogue turn | `sort_by_key` recomputes `query.contains(title)` inside every comparison: `O(N log N · |q|)` | `sort_by_cached_key`: one containment test per entry, same stable order |
| `handbook_snapshot` (UI poll every 15 s while open, and after writes) | poll | deep-clones full history, then keeps the last 100 | clones only the last 100 changes under the lock |
| `Handbook::save` link reconciliation | per edit | `draft.links.contains` per entry: `O(N·L)` | links are already sorted/deduped; `binary_search`: `O(N log L)` |

## Planning record

Scope:
Replace the above super-linear or growth-proportional work with equivalent
linear/borrowing implementations. No change to ranking results, prompt
content, persistence format, protocol payloads, or UI behaviour.

Affected surfaces:
`crates/core/src/service/memory/context_builder.rs`,
`crates/core/src/domain/handbook.rs`,
`crates/core/src/infra/database/handbook.rs`,
`crates/core/src/runtime/mod.rs`,
`crates/core/src/runtime/settings/handbook.rs`.

Path/OS compatibility check:
Pure in-memory algorithm changes; no paths or platform behaviour.

Implementation steps:
1. Introduce a prepared query-gram set and a single-pass candidate scorer for
   user facts; keep the previous implementation as a test oracle.
2. Add `HandbookStore::with` (borrow under lock); route `read` through it and
   use it for dialogue context and snapshots.
3. Switch the handbook context sort to `sort_by_cached_key` and link
   reconciliation to `binary_search`.

Verification:
- `cargo test -p elaina-core --lib` for `service::memory`, `domain::handbook`
  and runtime handbook tests.
- New equivalence test: optimized fact ranking/overlap equals the previous
  implementation on mixed CJK/ASCII/punctuation/whitespace inputs.
- New test: handbook dialogue context ordering unchanged; snapshot history
  capped at 100 with the correct total.
- Micro-benchmark (release) comparing old vs new fact ranking.

Real-run plan:
User rebuilds on Windows (`cargo build -p elaina-tauri`), launches from
`Startup`, holds a conversation with the handbook populated and confirms
responses and handbook panel behave as before.

Startup sync plan:
Windows debug build copied to `Startup/elaina-tauri-debug.exe` by the user;
the Linux verification environment cannot produce the Windows executable.

Rollback/follow-up risks:
Each change is local; revert the commit to roll back. Handbook `update` still
clones and serializes the document to detect no-op edits (`O(doc)` per edit,
edits are rare) — left as a follow-up.

## Result record (2026-09-27)

Changed:
- `context_builder.rs`: new `FactQueryScorer` (packed `u64` gram keys, query
  prepared once, generation-stamped dedupe, single pass per fact computing
  overlap ratio and contiguous-bigram hit). Relevance filtering moved before
  the stable sort (same output order). The previous functions remain as
  `#[cfg(test)]` oracles.
- `HandbookStore::with` borrows under the lock; `read` delegates to it.
- `handbook_context` (per turn), the snapshot, the source-reference check and
  the drawing dedupe path now borrow instead of cloning the whole document;
  the snapshot copies only the newest 100 changes.
- `dialogue_context` uses `sort_by_cached_key`; `save` uses `binary_search`
  on the already sorted and deduplicated links.

Verified (Linux, rustc/cargo 1.95, local PostgreSQL 16 via
`ELAINA_DATABASE_URL`):
- New `prepared_fact_scorer_matches_reference_ngram_overlap` (2,400
  randomized comparisons over CJK/ASCII/whitespace/punctuation) and
  `prepared_fact_ranking_matches_reference_ranking` (8 queries x 40 facts)
  passed.
- New `domain::handbook` tests for context ordering and undirected link
  reconciliation passed.
- `cargo test -p elaina-core --test lumos_handbook` (save, remote-write
  rejection, drawing dedupe through the rewritten path) passed.
- `cargo test -p elaina-core --lib -- service::memory handbook runtime::tests
  --test-threads=1`: 68 passed, 2 failed. Both failures reproduce on the
  unmodified working tree and are unrelated:
  `natural_travel_question_reaches_canonical_lore_and_dialogue_prompt`
  (prompt text assertion) and `idle_greeting_adapts_to_rhythm_and_absence`
  (greeting text assertion).
- Release micro-benchmark, 300 facts, 30-character mixed query:
  reference scoring 5.91 ms/turn; optimized full ranking including clone and
  sort 0.52 ms/turn (about 11x). The benchmark was temporary and is not
  committed.

Real-run result: not run; requires the Windows build.

Startup sync result: not performed; rebuild on Windows and copy
`target/debug/elaina-tauri.exe` to `Startup/elaina-tauri-debug.exe`.

Problems encountered:
- In parallel test mode some PostgreSQL-backed memory tests contend on the
  shared test database; they pass with `--test-threads=1`, before and after
  this change.

Remaining risks/follow-up:
- `HandbookStore::update` still clones and double-serializes the document to
  detect no-op edits.
- Handbook history is unbounded on disk; a retention policy would bound the
  remaining per-edit cost.
- Frontend stream rendering re-derives the full bubble text per chunk
  (quadratic in reply length); replies are short, so coalescing per frame was
  deferred to avoid touching the speech lifecycle without an app-native test.

Commit: see git history ("perf(memory): linearize fact ranking and borrow the handbook on hot paths").
