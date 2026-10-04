# PostgreSQL Persistence And Character Layout Plan

## Status

Complete — 2026-08-09. PostgreSQL migration and the follow-up single-entry
character layout are verified with Core tests and a Debug-only build.

## Objective

- Replace every production SQLite repository with one PostgreSQL authority.
- Do not migrate, dual-write, or retain compatibility fallbacks for current
  SQLite data; the user explicitly authorized discarding it.
- Keep character-owned declarative identity and canon in
  `Characters/Elaina`, while moving mutable relational state out of the
  character directory and into PostgreSQL.
- Remove confirmed duplicate/generated persona files and stale database/runtime
  debris without moving the already well-classified Clothing and Voice assets.
- Preserve JSON RP, life, and scheduler documents as character-local state;
  this migration concerns relational repositories, not every durable file.

## Evidence And Decisions

- The active SQLite database is not literally empty: it currently contains 44
  dialogue turns, 7 user facts, 24 milestones, 428 action plans, 429 task
  records, 1,590 security audit rows, and small supporting state. None is to be
  migrated under the user's explicit reset decision.
- PostgreSQL 18.4 is installed natively at `D:\PostgreSQL\18`. The
  `postgresql-x64-18` Windows service starts automatically and
  `pg_isready -h 127.0.0.1 -p 5432` reports that it accepts connections. The
  user manages installation and credentials; the repository does not download
  installers or bundle service-install automation.
- `MemoryRepo`, `ActivityStore`, and `AgentMemoryStore` remain synchronous
  repository boundaries. A first implementation using the synchronous
  `postgres` client nested an internal Tokio runtime when called by the async
  application and panicked. The final adapter uses a bounded `tokio-postgres`
  client pool whose socket drivers live on dedicated current-thread runtimes;
  repository callers wait on query futures without creating a nested runtime.
- The current single SQLite connection mutex serializes unrelated reads and
  writes. A bounded PostgreSQL pool removes that process-local bottleneck and
  makes ownership/lifecycle explicit.
- No prior PostgreSQL implementation exists in repository history, so this is
  a clean adapter replacement rather than restoration of dormant code.

## Authority Boundaries

1. `ELAINA_DATABASE_URL` is required for relational persistence. Missing,
   malformed, or unavailable PostgreSQL fails bootstrap clearly; it never
   creates or falls back to SQLite.
2. Versioned SQL migrations under `crates/core/migrations/postgres/` are the
   only relational schema authority.
3. `MemoryRepo`, `ActivityStore`, and agent memory share the configured
   PostgreSQL service but retain separate tables and repository interfaces.
4. Canonical World Book rows are synchronized from
   `Characters/Elaina/World/Canon/world_book.yaml`; dialogue consolidation
   cannot promote arbitrary text into canon.
5. Persona and canon definitions are source-controlled character assets.
   Mutable dialogue, facts, tasks, audits, embeddings, and activity instances
   do not live in `Characters/Elaina`.
6. RP sessions, life state, scheduler state, Clothing, and Voice assets keep
   their existing ownership and formats in this change.

## Character Layout

The supported layout after cleanup is:

```text
Characters/Elaina/
  Persona/
    elaina.yaml                 # sole character entry: identity, behavior, persona
  Clothing/
    wardrobe.yaml               # selectable outfits and render descriptors
    expressions.yaml            # mood-to-expression mapping
    <outfit assets>/
  Voice/
    voice.yaml                  # character-owned synthesis preferences
    <voice assets>/
  World/
    Canon/world_book.yaml
    Artifacts/
    Browser/
    Life/
    Runtime/
```

Cleanup is limited to exact, audited targets:

- remove `Persona/elaina_generated.md`, `Persona/opening_paradigm.md`, and
  `Persona/openings.yaml`; no production loader consumes them and the opening
  generator only retains a derived dictionary;
- remove `Background/`, root `Elaina_Memory.db`, legacy Config agent/memory
  databases, and the activity SQLite database only after PostgreSQL health and
  repository smoke checks pass;
- remove stale `*.tmp.*` and historical `*.corrupt.*` scheduler/life debris
  after preserving the canonical current JSON documents and the single
  documented `life_state.json.bak` recovery copy;
- make `Persona/elaina.yaml` the only character entry and merge the small
  behavior fragment into it; remove the redundant root `character.yaml` and
  `behavior.yaml` entry points rather than retaining compatibility loaders;
- keep the sidecars that have real independent consumers, but place them under
  their owning domains: `Clothing/wardrobe.yaml`,
  `Clothing/expressions.yaml`, and `Voice/voice.yaml`;
- keep large Clothing and Voice assets in place. Their size is asset content,
  not layout duplication.
- remove the ignored `Startup` character-workshop executable, launchers, and
  unreferenced duplicate `Startup/config` persona/settings copies; the retired
  Python workshop has no supported source or authority path.

## Implementation

1. Treat a native PostgreSQL 18 Windows service as an explicit workstation
   prerequisite and retain a read-only project health check. Installation is
   user-managed; the repository must not download installers or bundle service
   installation automation. Credentials live only in the ignored root `.env`;
   no password is committed and trust authentication is forbidden.
2. Add PostgreSQL configuration loading and startup readiness. Diagnostics must
   report PostgreSQL reachability/schema version and stop referring to an
   SQLite file.
3. Introduce a pooled PostgreSQL connection owner and versioned migrations.
   Translate current relational schema semantics, indexes, uniqueness, JSON,
   timestamps, full-text retrieval, and transaction boundaries deliberately.
4. Replace SQLite memory, lore/dialogue, task/security/social, activity, and
   agent-memory adapters. Bootstrap composes all repositories; runtime must not
   open a database internally.
5. Replace SQLite-specific tests with PostgreSQL-isolated schemas or focused
   repository fakes where the test is about service logic rather than SQL.
   Delete the `rusqlite` dependency and adapters once no production or test
   caller remains.
6. Rewire canonical World Book synchronization to PostgreSQL and remove the
   obsolete one-time SQLite seed.
7. Update active docs, `.env.example`, setting/diagnostic surfaces, and tooling.
   Retire or rewrite `Tool/build_lorebook.py`; it must not recreate a legacy
   SQLite database.
   Retire the disconnected Python character-production workshop and its
   SQLite-specific creator skill. Character definitions are now the reviewed
   manifests under `Characters/<id>/`, while relational initialization is the
   shared PostgreSQL migration/bootstrap path.
8. Run schema/repository tests, core tests, Web checks if touched, and one
   Debug-only Tauri build. No Release command is authorized.
9. After the PostgreSQL smoke check succeeds, delete only the exact audited
   SQLite/runtime debris paths and verify the supported character layout.

## Verification

- Native PostgreSQL Windows service is healthy and accepts only loopback
  connections; `psql`, `pg_isready`, and the service survive restart.
- Fresh database applies every migration exactly once; restart is idempotent.
- Memory dialogue/fact/lore/state/milestone/maintenance/embedding operations
  pass against isolated PostgreSQL schemas.
- Task, security, social, activity, and agent-memory repositories preserve
  their public contracts and transaction invariants.
- Canonical World Book first sync, idempotent sync, update/removal, collision
  rollback, and keyword retrieval pass on PostgreSQL.
- Missing/unreachable/invalid `ELAINA_DATABASE_URL` fails closed with a useful
  diagnostic and creates no SQLite files.
- Repository search shows no runtime/test `rusqlite`, `SQLiteMemoryRepository`,
  `SqliteActivityRepository`, or `AgentMemoryStore` SQLite construction.
- Character loader resolves only `Persona/elaina.yaml`; canonical World Book
  resolves only the reviewed manifest; the loader reads clothing/expression
  and voice sidecars only from their domain folders; removed root YAML files
  have no callers.
- Exact cleanup audit confirms current JSON state and Voice/Clothing assets were
  preserved.
- `cargo test -p elaina-core` and relevant focused tests.
- `npm --prefix Web run build` only if Web/config types are changed.
- `cargo build -p elaina-tauri` (Debug only).
- `git diff --check` and `git show --check` after commit.

## Destructive Data Boundary

The following data classes will be discarded rather than migrated: current
dialogue history, user facts, milestones, task/action-plan rows, security/social
audit rows, embeddings, character relational state, and activity records. The
old files remain untouched until PostgreSQL smoke verification succeeds. Their
exact paths and row-count audit will be recorded in Results before deletion.

## Real Run And Startup Sync

- Start PostgreSQL first, then launch the freshly built Debug application once.
- Verify bootstrap, canonical World Book sync, a memory round trip, an activity
  round trip, and clean restart before removing SQLite files.
- Synchronize only `target/debug/elaina-tauri.exe` to
  `Startup/elaina-tauri-debug.exe`, verify SHA-256 equality, and never replace
  the Release executable.

## Risks

- This is intentionally destructive and has no row-level rollback after old
  databases are deleted. Deletion is therefore the final step, not the first.
- PostgreSQL introduces a required local service. Setup scripts and diagnostics
  must make service state and credentials understandable rather than hiding
  them in application code.
- SQL dialect, FTS ranking, timestamp, JSON, and transaction behavior differ
  from SQLite. Repository parity tests must assert behavior rather than merely
  successful queries.
- Keeping synchronous repository traits minimizes application churn. The
  dedicated PostgreSQL drivers prevent nested-runtime panics, but a slow local
  database can still occupy a caller thread while a synchronous query waits;
  latency instrumentation and bounded pools remain important.
- Runtime JSON debris cleanup is recoverability-sensitive; only stale siblings
  are removed, never the current canonical state file.

## Results

- An attempted automated native installation was interrupted and then fully
  removed at the user's request. The downloaded installer, temporary logs,
  temporary service registration, partial program files/data cluster, and
  install wrappers were removed.
- The user subsequently installed PostgreSQL 18.4 natively at
  `D:\PostgreSQL\18`. Service `postgresql-x64-18` is running with automatic
  startup, and loopback port 5432 reports ready. Stack Builder add-ons are not
  required for this project.
- Created database `elaina` and least-privilege application role
  `elaina_app`. The connection URL exists only in the ignored root `.env`;
  no credential appears in tracked files or process arguments used by the
  health script.
- Replaced the SQLite memory, dialogue/lore, activity, task/security/social,
  and agent-memory adapters with PostgreSQL repositories and one versioned
  migration. Removed `rusqlite`, all SQLite adapters, and internal runtime
  database construction.
- The final PostgreSQL pool has eight production/four test clients. Each
  client connection is driven by its own named current-thread Tokio runtime;
  `repository_connection_is_safe_inside_a_tokio_runtime` proves repository
  access no longer panics inside application async code.
- Bootstrap now fails closed without PostgreSQL, publishes safe persistence
  health in readiness/diagnostics, and synchronizes only the reviewed
  `Characters/Elaina/World/Canon/world_book.yaml` authority. The production
  database contains one applied migration and 12 canonical Elaina lore rows.
- Mutable PostgreSQL state was intentionally reset: after the final smoke,
  dialogue turns, user facts, milestones, tasks, and action plans were all
  zero. Isolated-schema tests never wrote into production tables.
- Deleted 16 audited legacy application SQLite/SHM/WAL/backup files and the
  resulting empty `Characters/Elaina/Background` directory. A second real
  launch recreated zero legacy SQLite files. `.codegraph` and WebView2
  internal databases were explicitly excluded.
- Canonical character layout now has no root YAML files. `Persona/elaina.yaml`
  is the sole identity/persona entry; `Clothing/wardrobe.yaml` and
  `Clothing/expressions.yaml` own appearance configuration; `Voice/voice.yaml`
  owns synthesis preferences; the reviewed World/Canon manifest remains the
  only canon authority. The unused `behavior.yaml` contract and its runtime
  type were deleted rather than carried forward.
  Generated/duplicate persona sources and the disconnected Python character
  workshop/creator skill were retired. The lore builder now produces an
  evidence-backed review draft and refuses to overwrite Canon directly.
- Removed the retired Startup workshop executable, broken workshop launchers,
  and duplicate workshop config/persona copies (225,009,423 bytes). The
  Style-Bert/GPT-SoVITS WebUI and Voice assets were preserved, and the master
  voice menu was renumbered to contain only supported entries.
- Core verification: the final
  `cargo test -p elaina-core -- --test-threads=4` passed 955 tests, failed 0,
  and reported 8 intentional ignores. Focused character-layout tests passed
  7/7, including the production Elaina entry, strict sidecar failures, catalog
  discovery, outfit coverage, and disk/manifest parity.
- Web verification: `npm run build` passed TypeScript, protocol, window,
  render sync, speech lifecycle, RP presentation, mouth signal, release gate,
  Linux compatibility, zero-debt core boundaries, settings ownership, media
  routing, and Vite production build.
- Final Debug verification: `cargo build -p elaina-tauri` passed after the
  character-entry consolidation. No Release command ran. Both the build-tree
  executable and synchronized `Startup/elaina-tauri-debug.exe` are 42,965,504
  bytes with SHA-256
  `F28FB3C802F3CB48210EE245726A9B0AD6DC859F43A9CFE95D8BE736EFAC6FC5`.
- Real-run verification launched both the build-tree executable and the
  synchronized Startup executable. Each remained healthy through its bounded
  smoke window; the Startup run began without a pre-set database environment
  variable and successfully used the root `.env` discovery path.

## Problems Encountered

- The initial synchronous PostgreSQL client panicked by creating a nested
  Tokio runtime during async bootstrap tests. It was replaced with dedicated
  `tokio-postgres` driver threads and a focused regression was added.
- SQLite encoded audit booleans as `0/1`; PostgreSQL returns typed booleans.
  Three stale assertions were corrected to verify the public JSON contract.
- Activity restart tests initially created a fresh isolated PostgreSQL schema
  on the second runtime. The restart harness now preserves its persistence
  authority, while the one test that intentionally simulates missing linked
  work still uses a fresh schema explicitly.
- The Web media gate still opened the retired Python workshop loader. It now
  verifies active Rust/Web routes and fails if the retired runtime reappears.
- The first final Core invocation did not inherit the ignored root `.env`, so
  24 PostgreSQL-backed tests failed before assertions with the explicit
  missing-URL diagnostic. The command was rerun with only
  `ELAINA_DATABASE_URL` injected into the child process (without printing the
  credential), after which the complete suite passed.

## Remaining Risks

- Deleted SQLite history has no repository-managed rollback, by explicit user
  decision. PostgreSQL backups must be designed separately before new durable
  personal history becomes valuable.
- PostgreSQL is now a required local service. Service outage or invalid `.env`
  configuration intentionally prevents bootstrap instead of silently running
  without durable state.
- The Web bundle remains a single 731.01 kB JavaScript chunk (213.11 kB gzip).
  This is a non-blocking performance follow-up; current build emits only a
  chunk-size warning.

## Startup Sync

Complete. The final `target/debug/elaina-tauri.exe` was copied to
`Startup/elaina-tauri-debug.exe`; both are 42,965,504 bytes and have SHA-256
`F28FB3C802F3CB48210EE245726A9B0AD6DC859F43A9CFE95D8BE736EFAC6FC5`.
The Release executable was not changed.

## Commit

Pending final repository audit.
