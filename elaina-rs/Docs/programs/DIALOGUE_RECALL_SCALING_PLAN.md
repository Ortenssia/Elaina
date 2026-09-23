# Dialogue Recall Scaling Plan

Status: complete

## Objective and evidence

Review the backend dialogue hot path after the streaming-route latency fix.
The memory phase previously completed in roughly 35 ms on the current data,
so this work targets growth with longer histories rather than promising a
large immediate first-token improvement. `PostgresMemoryRepository::search_dialogue_history`
ranks at most 512 recent candidates, but its final exchange-recall query uses
`lag` and `lead` over every row in the selected session on every matching
turn. The migration already supplies an index on `(session_id, id DESC)`.

## Scope and compatibility

Replace only the final adjacency lookup with index-bounded previous/next
queries for the small selected hit set. Keep candidate ranking, session
isolation, sender-specific neighbor direction, de-duplication, and
chronological output unchanged. No public API, schema, settings, or frontend
change is planned. The change must work on PostgreSQL on every supported OS.

## Verification and real-run plan

- Add a regression covering interleaved sessions, deleted dialogue gaps,
  first/last hits, and duplicate neighbor selection.
- Run the focused PostgreSQL memory tests and the core library test suite.
- Compare old and new query behavior and query plans or timings on an isolated
  synthetic PostgreSQL schema; do not alter the user's live dialogue history.
- Build the debug Tauri executable, run a background-silent executable check,
  and synchronize the verified build to repository `Startup` on Windows.
- Run `git diff --check`, update this record with results and limitations, and
  commit the small completed change.

## Rollback and risks

The SQL can revert to the window-function query if the indexed neighbor
lookup changes recall semantics or degrades PostgreSQL performance. Query
planner choices and network/model latency can limit the immediate visible
speedup. No release build is planned.

## Results

- Replaced the session-wide `lag`/`lead` window with indexed previous/next
  lookups for the ranked hit IDs. The `(session_id, id DESC)` index already
  exists; no migration was required.
- An isolated PostgreSQL regression passed for interleaved sessions, deleted
  ID gaps, duplicate hits in one exchange, assistant-to-previous-user recall,
  and a last user turn without a reply. The existing chronological exchange
  regression also passed.
- Windows 11 / PostgreSQL 18 temporary-table benchmark, 50,000 generated
  rows with 40,000 in the target session: the old adjacency query measured
  54.761–65.547 ms across three executions; the new query measured
  0.102–0.127 ms across three executions. This isolates the final adjacency
  stage, not the entire memory phase or user-visible response time. The test
  used a temporary table and did not modify live dialogue rows.
- `cargo test -p elaina-core --lib -- --test-threads=1` passed with the local
  database URL loaded only into the test process: 1019 passed, 12 ignored,
  0 failed. Repository tests used automatically removed isolated schemas.
- Focused `rustfmt --check` passed for the touched Rust file. Workspace-wide
  formatting check exposed unrelated pre-existing formatting differences in
  other modules; those files were left unchanged. `git diff --check` passed
  with only the existing line-ending notice.
- `cargo build -p elaina-tauri` passed in debug. The exact debug executable
  was copied to repository `Startup`, source and destination SHA-256 matched
  `9057ADE0DEC550DEDADDE98D75F83806AE2AC001DF72523CCB9A69766B70AAC1`
  (44,412,928 bytes), and `elaina-rs/start_elaina.bat --check` passed.
  No release build was made. The database integration test is the functional
  executable evidence; desktop UI and provider timing were not measured.

## Remaining risks

- At the present roughly 1,000-row history, the end-to-end memory phase may
  improve only slightly; the measured gain mainly prevents history growth
  from making this adjacency stage linear in session size.
- PostgreSQL query planning can vary by data distribution, though the
  regression test covers recall semantics and the existing composite index
  supports both lookup directions.

## Commit

`perf(memory): bound dialogue exchange recall to ranked hits`
