# SQLite Dialogue Retrieval Performance Plan

> Archived on 2026-09-24. This record preserves past implementation evidence;
> use [current engineering guidance](../README.md) for active work.
> SQLite dialogue persistence has been replaced by native PostgreSQL.

Status: complete

## Scope

Reduce lock contention in SQLite dialogue retrieval without changing persisted
data, public repository APIs, candidate inclusion, result ordering, score
calculation, or fallback behavior. The connection mutex must cover only SQL
execution and row materialization; tokenization, TF-IDF calculation, semantic
ranking, and result assembly must run after the connection guard is dropped.

FTS-based candidate limiting is explicitly conditional on proving ordering and
result parity with the current full-session algorithm. If that proof cannot be
established locally, this update will only shorten the lock scope and record
candidate limiting as follow-up work.

## Affected Surfaces

- `crates/core/src/infra/database/sqlite_dialogue.rs`
- Focused deterministic tests colocated with the SQLite dialogue repository

No protocol, schema, migration, configuration, frontend, or release surface is
in scope.

## Path / OS Compatibility Check

- No path construction or platform-specific API changes are planned.
- Tests must use in-memory SQLite or portable temporary resources rather than
  fixed paths, drive letters, user directories, or OS-specific separators.
- Lock and concurrency behavior must use portable `std::sync` primitives and
  deterministic barriers/channels so Windows, Linux, and macOS share the same
  contract.

## Implementation Steps

1. Trace the current connection lock, SQL/FTS materialization, TF-IDF, and
   ranking chain and capture its exact ordering semantics.
2. Extract or reorganize retrieval so the connection guard is dropped
   immediately after all required rows are owned in memory.
3. Preserve the current candidate set, score calculation, tie-breaking,
   truncation, and fallback behavior.
4. Add a deterministic test hook or testable helper proving deliberately slow
   ranking does not block a second operation that needs the same SQLite
   connection.
5. Add parity coverage comparing the refactored path with the established
   ranking semantics.
6. Only introduce FTS-first candidate limiting if the tests can prove complete
   result and ordering parity; otherwise defer it explicitly.

## Verification

- Run targeted `rustfmt --check` only for the edited Rust file.
- Run `git diff --check` and inspect the scoped diff/status.
- Do not run Cargo in this parallel track; the parent will run focused tests
  and the debug build serially after integration.

## Real-Run Plan

Deterministic in-memory SQLite concurrency and parity tests are the executable
behavior route. This track will add the tests but will not execute Cargo while
the parent owns the serialized Rust verification queue. The result record must
therefore distinguish source/test readiness from parent-run executable results.

## Startup Sync Plan

No Startup sync. This track does not build a Tauri executable and is forbidden
from release, deployment, staging, or commit operations.

## Rollback / Follow-up Risks

- Roll back the lock-scope refactor if result identity, score, ordering, FTS
  fallback, or session filtering changes.
- Materializing owned rows before ranking may increase short-lived heap use;
  preserve the existing data set and measure before adding candidate limits.
- FTS-first limiting may alter TF-IDF corpus statistics and recall. Defer it
  unless full parity is demonstrable.
- A test-only ranking hook must not add production latency or expose a public
  runtime control surface.

## Results

Changed:

- Kept query normalization, complete session materialization, FTS/LIKE lookup,
  TF-IDF scoring, deduplication, ordering, and final truncation semantics intact.
- Moved the connection guard into a SQL-only scope that returns owned dialogue
  rows and keyword IDs. Document construction, n-gram tokenization, TF-IDF,
  score sorting, ID mapping, deduplication, cloning, and truncation now run
  after the guard is dropped.
- Added a private generic ranking seam used by production with the existing
  `tfidf_search` function. It does not change the public repository API or add
  a runtime configuration surface.
- Added a legacy-parity test that compares the refactored materialized ranking
  order with the pre-refactor TF-IDF-first/keyword-second algorithm. Both paths
  now consume the same hard-coded TF-IDF match sequence so the test isolates
  combination semantics without rerunning randomized-map ranking twice.
- Added a deterministic concurrency test that pauses ranking, verifies the
  connection mutex is available, and completes another dialogue insert before
  ranking is released.
- Did not add FTS-first candidate limiting because restricting the corpus would
  change TF-IDF document frequencies and could alter recall or ordering without
  a stronger equivalence proof.

Verified:

- `rustfmt --edition 2021 --check crates/core/src/infra/database/sqlite_dialogue.rs`
  passed.
- `git diff --check` passed.
- The scoped diff was reviewed to confirm no schema, migration, path, protocol,
  frontend, release, or Startup changes.
- `cargo test -p elaina-core materialized_ranking_preserves_legacy_result_order
  --lib -- --nocapture` passed (1 test).
- `cargo test -p elaina-core
  slow_ranking_does_not_hold_the_sqlite_connection_mutex --lib -- --nocapture`
  passed (1 test).
- `cargo build -p elaina-core` passed in the debug profile. The existing core
  warnings in unrelated activity/god code remain unchanged.

Real-run result: the deterministic in-memory SQLite parity and paused-ranking
concurrency routes both passed. No application smoke run was required because
the change has no UI, protocol, or deployment surface.

Startup sync result: not run; not applicable to this track.

Problems encountered:

- A safe FTS candidate cap could not preserve the current full-session IDF and
  recall contract by construction, so that optimization was deferred.
- The parent's first focused Cargo run exposed a false-green risk in the parity
  test: legacy and refactored helpers each reran `tfidf_search`, and independent
  randomized `HashMap` seeds could reverse approximately tied matches, producing
  `[3, 1, 4]` versus `[1, 3, 4]`. The test now creates one deterministic,
  hard-coded `tfidf_matches` sequence and shares it with both algorithms; no
  production code was changed for this correction.

Remaining risks/follow-up:

- Search still materializes and ranks the complete session, so CPU complexity
  and short-lived heap use remain linear; this update removes DB lock occupancy
  during that work but does not reduce the work itself.
- Both SQL queries still serialize on the repository's single connection. A
  future bounded candidate/index design needs measured recall and ordering
  acceptance criteria before implementation.

Commit: `perf(dialogue): release sqlite lock before ranking`.
