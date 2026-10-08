# Stardust Workbench History

Step records moved from `programs/STARDUST_WORKBENCH_ROADMAP.md` when it
passed the 800-line cap (2026-10-06). Historical context only; the
roadmap holds the route and the open records.

## Step Records

### 0.3 Step 1: Chat Schema And Repository

Status: complete (2026-10-05).

Scope: migration `0004_workbench_chat.sql` and
`infra/database/postgres_workbench.rs`, a repository over the existing domain
types (`ChatThread`, `ChatExchange`, `ChatResponse`, `ChatThreadSummary`),
with tests on isolated schemas. No service, protocol, UI or bootstrap change;
`JsonWorkbenchStore` remains the live store until step 3.

Design:

- `workbench_topics`: id, `assistant_id` (today's workspace id; its foreign
  key arrives with `workbench_assistants` in step 2), purpose, title, settings
  (JSONB), revision, created_at, updated_at.
- `workbench_messages`: one row per user input or model response. `parent_id`
  links a response to its user row and a user row to the response it
  continues; `position` orders exchanges and the responses of one exchange.
  User rows carry context, languages and the selected response; response rows
  carry route, status, error and seq. Deleting a topic cascades.
- Operations mirror the service's current mutations at row level: insert a
  topic with its exchanges (also the step 3 importer path), get, list
  summaries, rename, delete, append an exchange with a revision check,
  response transitions (start, append text, finish, cancel, interrupt) that
  return only the changed response and the new revision, select a response,
  and startup recovery of active responses. Every mutation bumps the topic
  revision in the same transaction. Storage has no count caps; per-message
  bounds stay in the service.
- Timestamps stay RFC 3339 TEXT like the existing domain fields.

Affected surfaces: `crates/core/migrations/postgres/0004_workbench_chat.sql`;
`infra/database/postgres.rs` (migration list); `infra/database/mod.rs`; new
`infra/database/postgres_workbench.rs`.

Path/OS compatibility check: SQL and Rust only; no paths, processes or
platform behavior.

Verification: `cargo check --workspace`; `cargo test -p elaina-core --lib
postgres_workbench` on isolated schemas; the existing workbench tests still
pass; the deployed app applies the migration at startup (reliability smoke).

Startup sync plan: deploy with `scripts/deploy-debug.ps1`; the migration runs
when the app next starts.

Rollback/follow-up risks: the migration only adds two empty tables; an older
executable ignores them. JSONB must round-trip the `deny_unknown_fields`
domain types exactly, so tests compare whole threads.

Result (2026-10-05):

- Changed: `0004_workbench_chat.sql` adds `workbench_topics` and
  `workbench_messages` (role-shape CHECK, ordering indexes, an index of active
  responses). `infra/database/postgres_workbench.rs` implements the repository
  over the existing chat domain types; a stale append returns
  `AppError::Conflict` with code `WORKBENCH_TOPIC_REVISION_CONFLICT`, and the
  service's `WORKBENCH_RESPONSE_INACTIVE` text is kept. Text containing NUL is
  rejected because PostgreSQL TEXT cannot store it.
- Verified: `cargo check --workspace --tests`; rustfmt on the new file;
  `cargo test -p elaina-core --lib postgres_workbench`: 6 passed (whole-thread
  round trip with JSON fields, summaries, revision conflict, streaming
  transitions, cancel/select/interrupt/recovery, delete cascade and insert
  integrity); workbench and bootstrap filters: 24 passed.
- Real-run result: the bootstrap test started the runtime against the live
  database and applied `0004_workbench_chat` (`schema_migrations` lists
  0001-0004; `workbench_topics` is empty). The deployed exe's hidden
  `--reliability-smoke` first failed in the Code harness acceptance
  (DeepSeek ACP `initialize` timed out, the intermittent handshake noted in
  the V6 record; that adapter goes in 0.6). An immediate rerun of the same
  exe passed with `ok: true` and 69 embedded assets.
- Startup sync result: deployed.
- Observation: three `elaina_test_33312_*` schemas left by an earlier test
  process remain in the live database; none contains the new tables. They are
  left for the user to remove.
- Commit: `feat(workbench): add PostgreSQL chat schema and repository`.

### 0.3 Step 2: Assistants Replace The Chat Workspace Catalog

Status: complete (2026-10-05).

Scope: move the chat workspace catalog from `Config/setting.yaml` into
PostgreSQL (`workbench_assistants` plus a one-row catalog state). The frontend
protocol is unchanged: `settings_read stardust_chat_workspaces` and
`settings_write stardust_chat_workspaces_save` keep their payloads, catalog
CAS and per-workspace revisions. Renaming the UI to assistants belongs to 0.4;
the drawing catalog stays in configuration until step 5.

Decisions:

- Removing a workspace from the catalog archives its assistant row, so topics
  keep a valid owner and still appear under the default workspace as today
  (confirmed by the user). Re-adding an archived id restores it with a higher
  revision.
- `workbench_topics.assistant_id` gains its foreign key (the table is empty).
- Import: when the runtime attaches the workbench store and no catalog exists,
  it imports the effective catalog from configuration (an explicit
  `chatWorkspaces`, or the one seeded from the legacy chat defaults).
  Configuration still reads `chatWorkspaces` as import input only and never
  writes it again, so the key disappears at the next settings save.
- The catalog types and validation stay in `infra/loader/config/workspaces.rs`
  until the drawing catalog leaves configuration in step 5; the module then
  moves out of config in one change.

Affected surfaces: migration `0005_workbench_assistants.sql`;
`infra/database/postgres_workbench/` (split into `mod.rs`, `chat.rs`,
`assistants.rs`); `infra/loader/config/{workbench,workspaces}.rs`;
`runtime/stardust.rs`; `runtime/settings/{workspaces,workbench,stardust_export,config}.rs`
and the workspace tests; `infra/loader/bootstrap.rs`; `ops/reliability.rs` and
`ops/stardust_workspaces.rs`; `Web/src/Service/tts.ts` (drop the unused
`chatWorkspaces` field); `Docs/reference/BACKEND_PROTOCOL.md` (new Stardust
workspace subsection).

Path/OS compatibility check: SQL and Rust only; no path or platform change.

Verification: repository tests for idempotent import, CAS and stale
rejection, per-workspace revisions, archive and restore, and the topic foreign
key; updated settings tests; `cargo check --workspace --tests`; Web build and
gates; the bootstrap test against the live database (imports the real
catalog); the deployed exe's reliability smoke, whose workspace acceptance
also checks that rejected writes leave the stored catalog unchanged.

Startup sync plan: deploy; the migration and import run at the next start.

Rollback/follow-up risks: an older executable would read the catalog from
`setting.yaml`, which stops receiving updates after the next save. Step 3
must create archived assistant rows for threads whose workspace no longer
exists before importing them.

Result (2026-10-05):

- Changed: `0005_workbench_assistants.sql` adds `workbench_assistants`, the
  one-row `workbench_assistant_catalog` and the topic foreign key. The
  repository became `infra/database/postgres_workbench/` (`mod.rs`, `chat.rs`,
  `assistants.rs`). `ChatWorkspaceCatalog::apply_save` now owns the save rules
  shared with the repository; the drawing branch in
  `runtime/settings/workspaces.rs` reuses its helpers. Configuration keeps the
  chat catalog only as `legacy_chat_workspaces` (import input, never
  serialized). Topic creation, export and the workspace scopes read the stored
  catalog through `AppRuntime::stardust_chat_catalog`; bootstrap and the
  reliability runtime call `attach_stardust_workbench_store`, which imports
  the catalog when none is stored. `BACKEND_PROTOCOL.md` gained section 12.3;
  the unused `chatWorkspaces` field left `Web/src/Service/tts.ts`.
- Verified: `cargo check --workspace --tests` (no new warnings); rustfmt on new
  and previously clean files; 38 tests passed (5 new assistant repository
  tests: idempotent import, CAS and stale rejection, per-workspace revisions,
  archive and restore with topics kept, topic foreign key, one winner of two
  concurrent saves; reworked drawing CAS tests; chat repository, workbench,
  global-settings and bootstrap tests); `npm --prefix Web run build` with all
  gates.
- Real-run result: the bootstrap test applied `0005_workbench_assistants` to
  the live database and imported the catalog seeded from the legacy chat
  defaults (`setting.yaml` held no explicit catalog): revision 1, `default`
  only. The deployed exe's hidden `--reliability-smoke` first failed in the
  Code harness acceptance (DeepSeek ACP `initialize` exceeded its 45-second
  handshake, as in step 1); the workspace acceptance before it had passed. A
  rerun passed with `ok: true`, 69 embedded assets and the new
  `chat_catalog_in_postgres` flag (stored catalog unchanged by rejected writes,
  global settings without `chatWorkspaces`, settings file without the key).
- Startup sync result: deployed.
- Commit: `feat(workbench): store the chat workspace catalog in PostgreSQL`.

### 0.3 Step 3: Chat And Translation Cutover

Status: complete (2026-10-05).

Scope: `WorkbenchChatService` stores topics through
`PostgresWorkbenchRepository`, and `infra/database/json_workbench.rs` is
deleted. Frontend commands and events are unchanged (same payloads, including
the full text on each delta).

Design:

- Composition: attaching the workbench store (bootstrap and the reliability
  runtime) also imports `Data/Runtime/Stardust/workbench.json`, recovers
  responses a previous run left active, and composes the chat service with its
  resource context. `AppRuntime::new_with_root` no longer composes chat.
- Importer (`postgres_workbench/import.rs`): parses the v1 JSON catalog, marks
  active responses interrupted (as the JSON store did on open), creates an
  archived assistant for any workspace id the catalog no longer holds, inserts
  each topic not already stored, then renames the file to
  `workbench.json.imported`. A re-run after a partial failure skips stored
  topics; an unreadable file is left in place and reported.
- Service: row-level repository calls replace whole-thread closures; response
  events are built from the returned response; a stale send returns the
  repository's revision conflict with the same message. Streaming batches
  flush at most every 100 ms or 1 KiB (was 50 ms); the 1 MiB response bound
  is tracked in the stream. The 128-thread and 256-exchange caps are removed.
- Tests run on isolated schemas; "a rejected operation changed nothing"
  compares a full serialized snapshot of stored topics instead of file bytes.

Affected surfaces: `service/stardust/workbench/{chat,tests,resource_tests}.rs`;
`infra/database/postgres_workbench/{mod,import}.rs`; deleted
`infra/database/json_workbench.rs`; `runtime/{mod,stardust}.rs`;
`infra/loader/bootstrap.rs`; `ops/{reliability,stardust_workbench,stardust_resources}.rs`;
`runtime/settings/workspaces/tests.rs`.

Path/OS compatibility check: the importer reads one file below the runtime
root and renames it in the same directory; no new platform behavior.

Verification: importer tests (normal, active-response recovery, missing
workspace, re-run, malformed file left untouched); reworked service and
resource tests; `cargo check --workspace --tests`; Web build; the bootstrap
test against the live database, which performs the real import (one empty
translation topic); deploy and the reliability smoke, whose workbench
acceptance covers create, send, stream, cancel, select, reopen and delete.

Startup sync plan: deploy right after the live import, because an older
executable would find no `workbench.json`.

Rollback/follow-up risks: the original file stays as
`workbench.json.imported`; rolling back means renaming it back. Streaming
writes share the two-connection production pool.

Result (2026-10-05):

- Changed: `WorkbenchChatService` stores topics through the repository;
  `json_workbench.rs` is deleted. Attaching the workbench store now imports
  `workbench.json` (`postgres_workbench/import.rs`), interrupts responses left
  active by the previous run, and composes chat with its resource context.
  Response events come from the repository's returned response; streamed text
  flushes every 100 ms or 1 KiB; the thread and exchange caps are gone.
  `AppError::from(tokio_postgres::Error)` now keeps the SQLSTATE and server
  message (it was only "db error"). Acceptance chat rejections compare the
  stored topics (`rejected_chat`) instead of file bytes.
- Test changes: the fixture runs on an isolated schema; "nothing changed"
  checks compare a full topic snapshot; restart is a new service over the same
  store; unwritable storage is simulated with a trigger that rejects message
  updates. Two fixes surfaced: a test that relied on the JSON store creating
  `Data/Runtime/Stardust/`, and a test that reused fixed message ids across two
  topics (message ids are now globally unique, as production protocol ids
  already are).
- Verified: `cargo check --workspace --tests` (no new warnings); 38 tests
  passed (3 importer tests; chat service and resource suites; assistants and
  chat repository; settings and global-settings tests).
- Real-run result: the bootstrap test imported the live `workbench.json` (one
  empty translation topic, owner `default`) and renamed it to
  `workbench.json.imported`. The deployed exe's hidden `--reliability-smoke`
  passed on the first run with `ok: true`, 69 embedded assets and the
  workbench acceptance (create, send, stream, compare, cancel, select,
  rename, reopen and delete) through the PostgreSQL store.
- Startup sync result: deployed right after the import.
- Commit: `feat(workbench): move chat history to PostgreSQL`.

### 0.3 Step 4: Materials Cutover

Status: complete (2026-10-05).

Scope: files, notes and knowledge bases move from
`infra/database/json_stardust_resources.rs` to PostgreSQL plus a shared
content-addressed blob store; the JSON store is deleted. Frontend commands and
events are unchanged, and so are the extractors.

Design:

- Blob store (`infra/blob_store.rs`): original bytes under
  `Data/Runtime/Stardust/blobs/<sha256>`, created atomically, verified by hash
  on every read, never overwritten. Step 5 reuses it for drawing artifacts.
- Migration `0006_workbench_resources.sql`: resources, immutable resource
  revisions (metadata, extracted text and pages), revision text chunks with a
  trigram index on `lower(text)`, knowledge bases, knowledge revisions and
  pinned members. Revisions stay immutable; deletes stay tombstones; deleting
  a source still advances every live knowledge base that contained it.
- Repository (`postgres_workbench/resources.rs`): row-level operations whose
  revision checks run inside one transaction; the pure checks move to
  `domain/stardust/resources.rs` so service and repository share them.
- Search keeps the current keyword ranking exactly. SQL selects only member
  chunks containing a query term (trigram index) and returns the corpus size;
  Rust scores those candidates as before, so results are identical while a
  search no longer reads every extraction. Ranking itself (trigram similarity,
  vectors, fusion) is redesigned in 0.7. The 8192-chunk corpus limit becomes a
  candidate limit.
- Removed caps: resource, revision, knowledge base, member and blob-quota
  counts. Per-file limits (16 MiB documents, 8 MiB images, 2 MiB text) stay.
- No importer: the live `Data/Runtime/Stardust/resources` holds no catalog and
  an empty `blobs/` directory (checked 2026-10-05).
- Composition: the resources service is composed with chat when the workbench
  store is attached.

Affected surfaces: migration 0006; new `infra/blob_store.rs` and
`infra/database/postgres_workbench/resources.rs`; deleted
`infra/database/json_stardust_resources.rs`;
`domain/stardust/resources.rs`; `service/stardust/resources/{service,resolver,tests}.rs`;
`runtime/{mod,stardust}.rs`; `ops/stardust_resources.rs`.

Path/OS compatibility check: blob paths derive from the runtime root; writes
use create-new temp files and rename; no platform-specific calls are added.

Verification: blob store tests (atomic create, hash-verified read, tamper
detection); repository and service tests on isolated schemas (note CAS,
immutable history, tombstones and knowledge advancement, concurrent saves,
failed writes leaving state unchanged, keyword ranking and provenance, context
budgets, image originals); `cargo check --workspace --tests`; Web build;
deploy and the reliability smoke's resource acceptance.

Startup sync plan: deploy.

Rollback/follow-up risks: no live resource data exists, so rollback is the
previous executable. A failed database write after new blobs were created
removes those blobs; unreferenced blobs from crashes are collected later.

Result (2026-10-05):

- Changed: migration 0006 and `postgres_workbench/resources.rs` replace
  `json_stardust_resources.rs`; `infra/blob_store.rs` keeps document and image
  originals in `Data/Runtime/Stardust/blobs/`; pure rules and the tokenizer
  live in `domain/stardust/resources.rs`. Content, search and chat context read
  one repeatable-read snapshot. Count and quota caps are gone; a query matching
  more than 8192 chunks is rejected.
- Deviations: chunks store `search_text`, lowercased by the tokenizer's own
  mapping, because PostgreSQL `lower()` differs for some characters; the
  trigram index is on that column. A failed database write does not remove a
  blob it created (another resource may hold the same content); a retry reuses
  it. Notes write no blob: their original is their text, checked by hash.
- Acceptance: rejections and the drawing isolation check compare stored state.
- Verified: `cargo check --workspace --tests` (no new warnings); 60 tests
  (blob store, domain, repository, resources service including a test that
  pre-filtered search ranks exactly like a full scan, workbench chat and
  resource suites, agent resource tools, bootstrap); Web build with all gates.
- Real-run result: the bootstrap test applied `0006_workbench_resources` to the
  live database (tables empty). The deployed exe's `--reliability-smoke` passed
  on the first run (`ok: true`; all 16 resource checks). The empty legacy
  `Data/Runtime/Stardust/resources/` directory was removed.
- Startup sync result: deployed before the smoke.
- Commit: `feat(workbench): move materials to PostgreSQL and a blob store`.

### 0.3 Step 5: Drawing Cutover

Status: complete (2026-10-05).

Scope: drawing jobs and the drawing workspace catalog move from
`infra/database/json_stardust_drawing.rs` and runtime configuration to
PostgreSQL; drawing images join the shared blob store, which gains a reference
registry so a delete can reclaim bytes safely; the JSON drawing store is
deleted and the workspace catalog module leaves configuration. Frontend
commands, scopes and payloads are unchanged (`stardust_drawing_*`,
`stardust_drawing_workspaces[_save]`, job `workspaceId`); renaming workspaces
to presets in the UI belongs to 0.4.

Baseline (checked 2026-10-05): one completed job in
`Data/Runtime/Stardust/drawing/jobs.json` (no `workspaceId`, so `default`) with
one 2,201,168-byte PNG, SHA-256 `a8cbb129…c4b1`; `Config/setting.yaml` has no
`drawingWorkspaces`, so the effective catalog is the default one seeded from
`drawing.defaultModel`.

Decisions:

- Blob registry: `workbench_blobs(hash, byte_len)`; resource revisions
  (`blob_hash`, NULL for notes) and drawing jobs (`artifact_hash`) reference it
  by foreign key. A writer upserts and locks the registry row inside the
  transaction that adds its reference, then writes or verifies the file. A
  release (drawing delete) locks the row, checks that nothing references it,
  deletes the row and stages the file before commit; the staged file is
  removed after commit or restored on failure. Attach-time recovery restores
  or drops staged files by registry state and removes unregistered files
  (holding the registry slot so a concurrent writer waits). This replaces the
  step 4 note that orphans wait for a later collector.
- The repository owns the blob store (`PostgresWorkbenchRepository::new`
  takes the database and the blob root); services no longer handle blob paths.
- Drawing presets: `workbench_drawing_presets` plus a one-row catalog state,
  with the assistant semantics of step 2 (catalog CAS, per-preset revisions,
  removal archives the row, re-adding restores it with a higher revision).
  Attaching the store imports the effective configuration catalog when none is
  stored; configuration then reads `drawingWorkspaces` only as import input.
- Jobs: `workbench_drawing_jobs`, one row per job; status transitions bump
  `seq` and `revision` in the transaction that applies them; jobs left active
  by a previous run become interrupted at attach. The 256-job and 256 MiB
  caps go; at most four active jobs and the 16 MiB per-image bound stay.
- Importer: `drawing/jobs.json` jobs are inserted with their ids, revisions
  and timestamps; each artifact is verified (hash and size) and registered in
  the shared blob store; a job whose workspace is missing gets an archived
  preset. On success `drawing/` is renamed to `drawing.imported/` (the backup,
  including the original artifact files).
- `infra/loader/config/workspaces.rs` and `validate_models` move to
  `domain/stardust/workspaces.rs`; configuration keeps only legacy import
  input.

Sub-steps (each: verify, update this record, commit):

1. Blob registry. Migration `0007_workbench_blobs.sql`; `postgres_workbench/blobs.rs`
   (retain, release, recovery); `infra/blob_store.rs` gains staging and
   listing; the resources path writes through the registry.
   - Verification: registry tests (retain/release interleavings on two
     connections, staged-file recovery, unregistered-file sweep, foreign keys);
     resources, workbench and agent-tool suites; `cargo check --workspace --tests`.
2. Drawing. Migration `0008_workbench_drawing.sql`; `postgres_workbench/drawing.rs`
   (presets, jobs, importer); `StardustDrawingService` over the repository;
   `runtime/settings/{workspaces,drawing,stardust_export}.rs`;
   `infra/loader/config/workbench.rs` (legacy import input); `runtime/stardust.rs`
   composition at attach; `ops/{stardust_drawing,stardust_workspaces}.rs`;
   delete `json_stardust_drawing.rs`.
   - Verification: drawing service tests on isolated schemas (route and
     options, cancel/delete fencing, failure, active limit, restart
     interruption, shared-artifact delete, decoder limits), preset catalog
     tests, importer test on a copy of the real `drawing/` directory; Web
     build; deploy; reliability smoke; the live job and image survive with an
     identical SHA-256 and `stardust_drawing_export_original` still writes it.
3. Workspaces module out of configuration (pure move plus imports).
   - Verification: `cargo check --workspace --tests`; settings, workspace,
     chat and drawing suites; Web build; deploy.

Affected surfaces: migrations 0007 and 0008; `infra/blob_store.rs`;
`infra/database/postgres_workbench/{mod,blobs,resources,drawing}.rs`;
deleted `infra/database/json_stardust_drawing.rs`;
`service/stardust/{resources,drawing}/`; `infra/loader/{bootstrap,config}`;
`runtime/{mod,stardust}.rs`; `runtime/settings/{workspaces,drawing,stardust_export,config}.rs`;
`ops/{reliability,stardust_drawing,stardust_workspaces,stardust_resources}.rs`;
new `domain/stardust/workspaces.rs`.

Path/OS compatibility check: paths derive from the runtime root; staging uses
rename within one directory; no platform-specific calls are added (the Windows
`ReplaceFileW` path leaves with the JSON store).

Startup sync plan: deploy after sub-steps 2 and 3; the import runs on first
attach.

Rollback/follow-up risks: the import keeps `drawing.imported/` intact, so
rollback is renaming it back and running the previous executable. Resource
tables are empty, so adding `blob_hash` needs no backfill.

Result (2026-10-05):

- Changed: migrations 0007 (`workbench_blobs`, resource `blob_hash`) and 0008
  (drawing presets, preset catalog, jobs). The repository owns the shared blob
  store: writers register a blob in the referencing transaction, a delete
  releases it once nothing references it, and attach settles interrupted
  writes, staged releases and unregistered files. Drawing runs over
  `postgres_workbench/drawing.rs` and is composed at attach; the drawing
  catalog is stored like assistants (`drawingWorkspaces` in configuration is
  import input only); `json_stardust_drawing.rs` is deleted; the catalogs and
  `validate_models` moved to `domain/stardust/workspaces.rs`. Release came in
  sub-step 2 with its first user.
- Problems: the smoke first failed "last owned image not reclaimed": the
  resources fixture stores the same PNG bytes and correctly keeps the shared
  blob, so the drawing fixture now uses its own pixel. Sub-step 1 left an
  unused `root` parameter; removed.
- Verified: `cargo check --workspace --tests` (no new warnings); 120 tests;
  importer on a copy of the live `drawing/`; Web build. Startup sync result:
  deployed after sub-steps 2 and 3.
- Real-run result: the bootstrap test applied 0007 and 0008 and imported the
  live job (`default`, completed, revision 3) with its image (identical SHA-256
  `a8cbb129…c4b1`), renaming `drawing/` to `drawing.imported/`; the real
  `stardust_drawing_export_original` command returned identical bytes;
  `--reliability-smoke` passed (`ok: true`; drawing 16/16, workspaces 15/15).
- Commits: `feat(workbench): register shared blobs in PostgreSQL`, `feat(workbench):
  move drawing to PostgreSQL`, `refactor(workbench): move workspace catalogs to
  the domain layer`.

### 0.3 Step 6: Detach Coding From The Companion

Status: complete (2026-10-05).

Scope: the 2026-06 coding-agent stack (Codex, Claude Code, MCP bridge and fake
adapters, worktrees, approvals, restart recovery) and every surface that only
serves it are removed. Coding returns in 0.6 as Coding Hub plugins. Stardust
Code (Pi and DeepSeek harness sessions) is not touched.

Baseline (checked 2026-10-05): `service/coding_agent` and `infra/coding_agent`
hold about 7,100 lines plus `interface/coding_adapter.rs`; `.elaina/coding_sessions`
holds 52 test sessions (37 MB, gitignored, last used 2026-08-10); no saved
settings, agent profile or social policy references a coding capability,
category or rate limit; no git worktree belongs to it.

Removed:

- Core: both modules, the adapter interface, `AppRuntime.adapter_registry`,
  the bootstrap registrations (`service.coding_agent`, nine capabilities and
  the prepare capability, four adapters, restart recovery) and the settings
  read scopes `coding_agent_sessions`, `coding_agent_session` and
  `coding_agent_recovery_status`.
- Companion: the prompt-contract lines for `coding_agent_prepare_session`, the
  pending-approval check in the fast-reply route, the coding intent acceptance
  cases and the capability in the seeded default agent profile.
- Mobile and social: the `capability.coding_agent_*` mobile route; the social
  slash commands `/coding`, `/status`, `/approve`, `/reject`, `/cancel` and
  `/diff` (only `/elaina` and `/help` remain), the `Coding*` command
  categories, the `social_send_coding_reply` approval kind and the
  `coding_commands_per_hour` rate limit, in Rust and in `social-connector`.
- Frontend: the 编程代理 settings tab, its hook and section types, the
  `commandBus` coding types and methods, capability labels, and the
  `coding_agent_plan_pending` companion notice.
- Docs: `BACKEND_PROTOCOL.md` §12.2 becomes the mobile and social command
  envelope section; the coding scope rows, `CAPABILITY_INVENTORY.md` coding
  section, coding lines in `LINUX_COMPATIBILITY_PLAN.md`, `Config/README.md`
  and both READMEs go.

Kept and moved: `find_command` (used by media, platform compatibility, agent
tools and the Tauri shell) moves to `infra/tool_discovery.rs`;
`command_invocation` goes with its only users. The Linux check's process-group
guard moves to `infra/stardust_code/process.rs`. The settings-isolation
script keeps its registry-level latest-request checks and drops the coding
hook block. The generic `pending_approval` tool status stays.

Left on disk: `.elaina/coding_sessions` is no longer read; deleting it is the
user's choice.

Sub-steps (each: verify, update this record, commit):

1. Backend, relay and docs: Rust removal, `find_command` move, mobile and
   social surfaces, `social-connector`, reference docs.
   - Verification: `cargo check --workspace --tests` with no new warnings;
     companion dialogue, agent runtime (intent acceptance), tool outcome,
     mobile command, social account, platform compatibility and bootstrap
     tests; `npm run check` and `npm test` in `social-connector`; doc links.
2. Frontend: tab, hook, types, labels, notice and Web scripts.
   - Verification: Web build with all gates; a search shows no remaining
     coding-agent command, scope, capability ID or label outside archives and
     history records; deploy; reliability smoke.

Affected surfaces: `crates/core/src/{service,infra,interface}/mod.rs`;
deleted `service/coding_agent/`, `infra/coding_agent/` (except the moved
`tool_discovery.rs`), `interface/coding_adapter.rs`,
`runtime/settings/coding_agent.rs`; `infra/loader/bootstrap.rs`;
`infra/agent_profile_store.rs`; `runtime/{mod,settings/mod,settings/read,settings/platform_compatibility}.rs`;
`service/{media,agent/tools,agent/tool_outcome,agent/runtime,agent/runtime/intent_acceptance}.rs`;
`service/dialogue/{prompt_contract,service}.rs`; `interface/{command,social_account}.rs`;
`service/social_account/tests.rs`; `crates/tauri/src/lib.rs`;
`social-connector/src/{connector-base,policy-engine,policy-engine.test,types}.ts`;
`Web/src/Service/{commandBus,capabilityLabels,useCompanionEventBridge,useSettingsController,useSettingsPanelBinding,settingsTypes}.ts`;
`Web/src/Service/settings/{codingAgentSettings,settingsSectionTypes}.ts`;
`Web/src/UI/{SettingsPanel.tsx,Settings/SettingsTabCodingAgent.tsx,Settings/settingsNavigation.ts,Settings/capabilityPresentation.ts}`;
`Web/scripts/{check-linux-compatibility,check-settings-isolation,check-stardust-code,check-stardust-code-protocol}.mjs`;
the docs above.

Path/OS compatibility check: code is only removed; `find_command` moves
unchanged, keeping its Windows `PATHEXT` and Unix executable-bit paths.

Startup sync plan: deploy after sub-step 2.

Rollback/follow-up risks: rollback is the previous executable and commits;
no stored data is migrated. A social connector built from older sources would
send removed commands, which the runtime now rejects.

Result (2026-10-05):

- Changed: about 9,900 lines (8,600 backend, relay and docs; 1,300 frontend)
  left with the coding-agent stack: both modules,
  the adapter interface, registrations, settings scopes, companion prompt,
  fast-reply and profile hooks, the mobile route, social coding commands, the
  编程代理 settings tab, its hook, `commandBus` types, labels and notice.
  `find_command` lives in `infra/tool_discovery.rs`; protocol §12.2 is the
  mobile and social envelope section; the inventory, Linux plan, READMEs and
  `Config/README.md` no longer describe the stack.
- Deviations: the Linux check retarget (to `infra/stardust_code/process.rs`)
  and two renumbered test-only boundary baseline lines moved into sub-step 1
  so every commit builds. The generic `coding` capability category stays; the
  Stardust Code authorization capability is tagged with it.
- Verified: `cargo check --workspace --tests` (lib-test warnings 103 → 97);
  671 core tests; relay check, 4/4 tests and build; Web build with all gates;
  a search finds coding-agent names only in removal notes, history records,
  archives and Pi's own package and environment names.
- Real-run result: no saved settings, profile, social policy or draft used a
  removed value; `--reliability-smoke` passed (`ok: true`; Stardust Code and
  Agent unchanged). `.elaina/coding_sessions` (52 test sessions, 37 MB) is
  left on disk for the user to delete.
- Startup sync result: deployed after sub-step 2.
- Commits: `refactor(companion): remove the coding-agent stack`,
  `refactor(settings): remove the coding-agent tab and client`.

### 0.3 Step 7: Frontend Module Registry

Status: complete (2026-10-05).

Scope: the Stardust shell (`Web/src/UI/DialoguePlatform.tsx`) renders its
areas, tool menu, area cards and module views only from a module registry, and
each module view is a lazily imported chunk. The visible UI and its
`data-stardust-*` hooks stay as they are; the 魔女工坊 icon rail is 0.4 work.

Baseline (checked 2026-10-05): the shell hard-codes 11 modules (9 in 魔女工坊,
2 in 时空乱流), keeps seven visited/busy state pairs plus three hand-written
"any busy" conditions (close guard, Escape, close button), renders the games
picker and running game inline, and statically imports every workspace. The
`DialoguePlatform` chunk is 929.74 kB (269.17 kB gzip); `index` is 568.99 kB.
All six rendered suites (`check:stardust-{workbench,chat,resources,drawing,agent,code}`)
pass.

Design:

- `Web/src/UI/stardust/moduleRegistry.tsx` declares the two areas and every
  module: id, area, name, icon, description, its view, `keepAlive` and
  `lockNavigationWhileBusy`. A view is a lazily imported component receiving
  `{ moduleId, onBusyChange }`; modules that share a view (files, knowledge,
  notes) share one mounted instance, so the resource mode switches without
  losing state, as today. Command-palette commands and per-module settings
  sections join the entry when their consumers land (0.4), so no field is
  declared without a user.
- Policies stay as today: chat, translation, resources, drawing, Agent, Agent
  Code and global settings mount on first visit and stay mounted (hidden);
  演绎篇章 and 游戏 mount only while open; a busy 演绎篇章 blocks every
  navigation; any busy view blocks closing, the native close and Escape.
- The shell keeps one visited set and one busy set keyed by view, with stable
  per-view busy callbacks, and wraps views in `Suspense`.
- The games picker and running game move into `StardustActivitiesWorkspace.tsx`;
  its "back to games" is an in-view button. Leaving 游戏 now returns to
  时空乱流 in one Escape instead of first passing through the picker.
- `scripts/check-stardust-platform.mjs` asserts registry invariants (unique
  ids, area membership, lazily imported views only, keep-alive and
  navigation-lock policies, no workspace import or module id literal in the
  shell) in place of the per-tool regexes.

Affected surfaces: new `Web/src/UI/stardust/moduleRegistry.tsx` and
`Web/src/UI/StardustActivitiesWorkspace.tsx`; `Web/src/UI/DialoguePlatform.tsx`;
`Web/scripts/check-stardust-platform.mjs`.

Path/OS compatibility check: frontend only; no path or platform code.

Verification: Web build with all gates; the six rendered suites; bundle sizes
before and after; deploy to Startup and the reliability smoke (embedded assets).

Commit cadence: one commit (`refactor(stardust): render the shell from a
module registry`) after verification and this record's result.

Startup sync plan: deploy after verification.

Rollback/follow-up risks: rollback is the previous commit. A module view now
loads on first open, so the first visit shows a short loading state.

Result (2026-10-05):

- Changed: `UI/stardust/moduleRegistry.tsx` declares the areas, 11 modules
  and 9 lazily imported views; `DialoguePlatform.tsx` renders the menu, cards
  and views from it with one visited set and one busy set keyed by view;
  `StardustActivitiesWorkspace.tsx` holds the games picker and running game.
  `check-stardust-platform.mjs` asserts registry invariants (negative-tested
  with a static workspace import) and tolerates CRLF checkouts.
- Bundle: `DialoguePlatform` 929.74 kB → 17.67 kB (269.17 → 6.02 kB gzip);
  views load on first open: chat 656.86 kB (Markdown, KaTeX, highlighting),
  code 50.46, games 50.03, chapter 38.19, Agent 33.91, drawing 30.85,
  settings 23.80, materials 21.41 kB; `index` unchanged (568.90 kB).
- Problems: the workbench suite located the chapter textarea through the
  shared workspace container; with the kept-alive settings view now earlier in
  DOM order it found a settings textarea while the chapter chunk was loading.
  The selector now targets `[data-stardust-module-view="conversation"]`.
  Rendered suites then began stalling intermittently in headless Edge for
  every suite, including the unchanged shell (3/3), so the stall is
  environmental.
- Verified: Web build with all gates; all six rendered suites passed on the
  final registry code (workbench twice after the selector fix); deploy; the
  reliability smoke (`ok: true`, 79 embedded assets).
- Startup sync result: deployed.
- Commit: `refactor(stardust): render the shell from a module registry`.

### 0.3 Step 8: Design Tokens And Primitives

Status: complete (2026-10-05).

Scope: the 魔女工坊 views (chat, translation, materials, drawing, Agent, Agent
Code, global settings), their shared controls (`ModelRouteSelect`,
`StardustModelSetPicker`, `StardustChatSources`) and the shell's area select
move onto design tokens and repository-owned primitives in `Web/src/UI/ui/`;
`StardustSelect.tsx` and the per-view `button`/`primary`/`input` class
constants are deleted. 时空乱流 views (演绎篇章 `ConversationSettings`, the
games panel) are paused work and keep their controls.

Baseline (checked 2026-10-05): 23 `StardustSelect` uses (a custom menu that
keeps a hidden native `<select>` so tests can set `.value`), 2 native selects
in `ModelRouteSelect`, 10 native checkboxes, no range inputs; every view
defines its own button and input class strings in two slightly different
style families. The rendered suites drive selects through those hidden
elements (32 `choose()` calls, 14 option-list reads) and read checkboxes
through `.checked` (15 reads).

Design:

- Tokens: Tailwind v4 `@theme` in `Web/src/index.css` for the current dark
  palette (surface, raised surface, field, line, accent, gold, ink, muted,
  danger), control and panel radius, popover elevation and motion durations.
- Dependencies: `@radix-ui/react-select`, `@radix-ui/react-checkbox`,
  `@radix-ui/react-switch`, `clsx` and `tailwind-merge`.
- Primitives (shadcn style, source in the repository): `cn`, `Button`
  (primary, secondary, ghost, danger; two sizes), `Input`, `Textarea`,
  `Select` (Radix; the trigger keeps `aria-label` and exposes `data-name`,
  items expose `data-value`), `Checkbox` for item lists and `Switch` for
  settings toggles. Primitives the roadmap lists without a current user
  (combobox, menus, dialog, popover, tooltip, tabs, slider, toast, scroll
  area, command palette, virtual lists) arrive with their first user in 0.4,
  so no component or dependency ships unused.
- Tests drive the new controls like a user: click the select trigger, pick
  `[role="option"][data-value]`, read the trigger's `data-value`, and read
  checkboxes through `aria-checked` or `data-state`.
- `check-stardust-platform.mjs` fails on a native select, checkbox or range
  input, `StardustSelect` or a per-view class-constant control in the
  Workbench view files.

Sub-steps (each: verify, update this record, commit). Re-sequenced by
control type on 2026-10-05: `ModelRouteSelect` and the shell select are shared
by every view and by Lumos settings, so selects cannot move view by view
without a mixed state in which suites drive two select implementations.

1. Tokens, dependencies, primitives; every select in the Workbench views,
   their shared controls, `ProviderApiField` and the shell; delete
   `StardustSelect.tsx`; every suite that drives a select (the six Workbench
   suites plus `check-model-catalog`, `check-provider-setup` and
   `check-tts-selection`, which cover `ModelRouteSelect` in Lumos settings).
2. Checkboxes onto `Checkbox` (item lists) and `Switch` (settings toggles);
   suites read `aria-checked` or `data-state`.
3. Buttons, inputs and textareas onto the primitives; delete the per-view
   `button`/`primary`/`input` class constants.
4. The static check in `check-stardust-platform.mjs`; deploy; reliability
   smoke.

Verification: Web build with all gates per sub-step; the affected rendered
suites (offline since sub-step 1, so a timeout is a real hang); bundle
sizes; deploy and the reliability smoke after sub-step 4.

Affected surfaces: `Web/package.json` and lock file; `Web/src/index.css`; new
`Web/src/UI/ui/`; the views and shared controls named above;
`Web/src/UI/Settings/{ModelRouteSelect,ProviderApiField}.tsx`; deleted
`Web/src/UI/StardustSelect.tsx`; `Web/scripts/check-stardust-{platform,workbench,chat,message,resources,drawing,agent,code}.mjs`,
`check-model-catalog.mjs`, `check-provider-setup.mjs`,
`check-tts-selection.mjs`; the headless DNS rule and entry-stylesheet lookup
also touch `check-{companion-window,loading-readiness,settings-budgets,tts-export}.mjs`.

Path/OS compatibility check: frontend only.

Startup sync plan: deploy after sub-step 4.

Rollback/follow-up risks: the Workbench controls change look slightly where
the two style families are unified. Lumos settings using `ModelRouteSelect`
get the new select too.

Sub-step 1 result (2026-10-05):

- Changed: `@theme` tokens; `cn` and the Radix `Select` (dependencies
  `@radix-ui/react-select`, `clsx`, `tailwind-merge`); every select in the
  Workbench views, `ModelRouteSelect`, `ProviderApiField` and the shell;
  `StardustSelect.tsx` deleted; the shell's Escape handler ignores events an
  open menu already handled. `Button`, `Input`, `Checkbox` and `Switch` and
  their packages arrive with their first users in sub-steps 2 and 3.
- Problems: the step 7 "Edge stall" was not environmental: `index.css` loads
  Noto Serif SC from Google Fonts, a pending font fetch pauses virtual time,
  and real menus render new glyphs (code suite: 11 s on HEAD, 5 min after the
  change). The 13 headless scripts now resolve only 127.0.0.1. Chat and
  drawing awaited blob reads, letting virtual time jump to the 60 s revoke
  timer; their fixtures keep the bytes synchronously. Six Lumos/shell checks
  took the first CSS file in directory order (a lazy chunk since step 7) and
  now read the entry stylesheet from `dist/index.html`.
- Verified: Web build with all gates; the six Workbench suites twice (7-12 s
  each, 0.3-4.5 s of a 10-40 s virtual budget); `check-provider-setup`,
  `-tts-selection`, `-tts-export`, `-settings-budgets`, `-companion-window`;
  knip reports nothing new. Main JS +0.5 KB, all JS +108 KB, CSS +6 KB.
- Remaining risks: `check-loading-readiness` fails on HEAD too (headless window
  below its minimum); `check-window-controls-ui` needs the uninstalled
  Playwright; both go to step 9. The app still loads the font from Google.
- Commit: `refactor(workbench): move selects onto the Radix Select primitive`.

Sub-step 2 result (2026-10-05):

- Changed: `Checkbox` (its `onCheckedChange` takes a boolean, so callers never
  see Radix's indeterminate state) for the item lists: assistant and run
  tools, chat attachments, notes and knowledge bases, knowledge-base members.
  `Switch` for the settings toggles: chat display flags, plugin enable and
  project resources, chapter voice and low-risk user actions. Dependencies
  `@radix-ui/react-checkbox` and `@radix-ui/react-switch`. The suites read
  state through `aria-checked`.
- Verified: Web build with all gates; the six Workbench suites; knip reports
  nothing new. All JS +8 KB, CSS -2 KB.
- Commit: `refactor(workbench): move checkboxes onto Checkbox and Switch`.

Sub-step 3 result (2026-10-05):

- Changed: `Button`, `Input` and `Textarea` replace the per-view `button`,
  `primary`, `input`, `field`, `control`, `inputClass` and `codeButton`/
  `codeInput`/`codePrimary` constants in ten Workbench files, plus the
  drawing submit, the plugin-catalog refresh and the shell's back button.
  Button gained `accent` (highlighted secondary or chosen item) and `warning`
  (permission answers, stale-member updates) beyond the planned four, with
  tokens `accent-deep` and `warning`, so no call site keeps palette classes;
  only layout classes remain as overrides. Buttons, inputs and select
  triggers share one 36 px height. `cn` registers the custom radius, shadow
  and easing names, which tailwind-merge otherwise does not merge. List rows,
  chat context-menu items, home cards and tool-menu entries stay bespoke
  `<button>`s until lists and menus get primitives in 0.4.
- Problems: headless screenshots showed the full-width select trigger
  squeezing the shell header; the area select is now `w-auto`.
- Verified: Web build with all gates; the six Workbench suites; the Lumos
  checks; headless screenshots of settings, chat, Agent Code, drawing and
  files; knip reports nothing new. All JS -8 KB, CSS -2 KB.
- Commit: `refactor(workbench): move buttons and fields onto the primitives`.

Sub-step 4 result (2026-10-05):

- Changed: `check-stardust-platform.mjs` scans `DialoguePlatform.tsx`, every
  `UI/Stardust*.tsx` and `UI/stardust/*.tsx` except the three paused 时空乱流
  views, so new Workbench files are covered by default. It fails on a native
  select, checkbox or range input, `StardustSelect`, a raw `<input>` other
  than a file picker or a raw `<textarea>`, and a module-level class-string
  constant. Each rule was negative-tested by appending a violation to a view.
- Commit: `test(workbench): check that Workbench views use the primitives`.

Result (2026-10-05):

- Changed: the Workbench views, their shared controls and the shell use
  `@theme` tokens and the primitives in `Web/src/UI/ui/` (`cn`, `Select`,
  `Checkbox`, `Switch`, `Button`, `Input`, `Textarea`); `StardustSelect.tsx`
  and every per-view control class constant are gone, and the platform check
  keeps it that way. The rendered suites drive controls through roles and
  `data-`/`aria-` state, and no longer reach the network.
- Bundle: main JS +0.5 kB (569.43 kB); all JS +109 kB raw, mostly Radix
  and Popper in the view chunks; CSS +2 kB.
- Problems: see the sub-step records; the largest was that the step 7 "Edge
  stall" came from Google Fonts fetches, not the machine.
- Verified: Web build with all gates; the six Workbench suites after every
  sub-step; Lumos checks; headless screenshots; deploy (binary SHA-256
  `69CC95B8…E970C`, verified in Startup); the reliability smoke (`ok: true`,
  84 embedded assets, every Stardust section true).
- Remaining risks: the app still loads Noto Serif SC from Google at runtime;
  a non-test build warns that `ExplicitAgentOutcome` fields are unused (they
  are read only in tests; predates this step). Both, plus the dead or failing
  scripts named in sub-step 1, are candidates for step 9.
- Startup sync result: deployed.
- Commits: `refactor(workbench): move selects onto the Radix Select primitive`,
  `refactor(workbench): move checkboxes onto Checkbox and Switch`,
  `refactor(workbench): move buttons and fields onto the primitives`,
  `test(workbench): check that Workbench views use the primitives`.

### 0.3 Step 9: Retire Legacy Release-Evidence Code

Status: complete (2026-10-06).

Scope: delete code that only proves retired phases and give what still
guards live behavior stable names; revive the browser checks that stopped
running when Playwright left `package.json`.

Baseline (audited 2026-10-06):

- `ops/release_gate.rs` (v3 transition framework) is static phase metadata
  whose "is wired" check tests its own constants. `ops/v3_release.rs` and
  `ops/v4_release.rs` build snapshots of hard-coded phase labels and `true`
  constants; the only live content is "no character profile is broken".
  They reach users through settings scopes `v3_release_gate`,
  `v4_release_gate`, `v3_transition_framework`, `lumos_release_manifest`,
  write actions `write_v3_release_evidence`/`write_v4_release_evidence`,
  `bin/v4_release_smoke.rs`, npm `smoke:v4-release`, and the Lumos settings
  card "v3.0 发布闸". `interface/semantic_events.rs` keeps three helpers only
  `v4_release.rs` calls.
- The readiness gate (`runtime/readiness_gate.rs`, run at startup, by the
  scheduler and by `smoke:readiness`) is live but named `v1_readiness_gate`
  and carries four phase checks: `v3_transition_framework`,
  `v3_release_gate`, `v4_release_gate_surface` (always true) and
  `lumos_v5_release_evidence_surface` (always true).
- `ops/lumos_release.rs` (deterministic 30-day Lumos simulation) and
  `ops/lumos_acceptance.rs` (isolated protocol and restart acceptance) guard
  live Lumos behavior under phase-named IDs (`lumos-v5.8-...`).
- Eight Lumos/companion browser checks need Playwright, which was removed on
  2026-09-24: four pass once it is installed, two fail only because they
  launch without the system browser, `check-image-generation-ui` still drives
  the native select that step 8 replaced, and `check-offline-journey-ui`
  times out. `check-loading-readiness` asserts a 480x360 viewport but opens a
  520x480 window, which leaves 504x338 in headless Edge.

Sub-steps (each: verify, update this record, commit):

1. Delete `release_gate.rs`, `v3_release.rs`, `v4_release.rs`,
   `runtime/settings/release.rs`, `bin/v4_release_smoke.rs`, npm
   `smoke:v4-release`, the four scopes and two write actions, the Web
   `commandBus` methods and types, and the Lumos card. Rename
   `v1_readiness_gate` to `readiness_gate`; drop the four phase checks; keep
   the window-command check as `window_protocol`; `active_character` also
   requires that no character profile is broken. Delete the orphaned
   semantic-event helpers and test that every event variant has a known
   schema ID. Update `BACKEND_PROTOCOL.md`, `CORE_INTERNAL_BOUNDARY_STANDARD.md`
   and `STATUS.md`.
2. Rename `ops/lumos_release.rs` to `ops/lumos_simulation.rs` (types,
   evidence ID `lumos-30day-simulation`, `bin/lumos_simulation_smoke.rs`, npm
   `smoke:lumos-simulation`); the acceptance evidence ID becomes
   `lumos-protocol-acceptance`. Update `check-release-gate.mjs` and
   `LIFE_OS_TECHNICAL.md`.
3. Pin `playwright` as a dev dependency (no browser download; checks use the
   system browser), make every Playwright check launch the same way, port
   `check-image-generation-ui` to the Radix select, fix or retire
   `check-offline-journey-ui`, fix the `check-loading-readiness` window size,
   and expose the revived checks as npm scripts.

Verification: `cargo check --workspace --tests` without new warnings;
`cargo test -p elaina-core` filters for readiness, settings, semantic events
and Lumos simulation/acceptance (`.env` loaded); Web build with all gates;
the Lumos settings checks; each revived browser check; deploy and the
reliability smoke after sub-steps 1 and 3; `smoke:lumos-simulation` and
`smoke:lumos-acceptance` after sub-step 2. `smoke:readiness` touches live
state (`ELAINA_ALLOW_LIVE_STATE_SMOKE=1`); its gate is covered by the soak
test and the startup readiness run instead.

Affected surfaces: `crates/core/src/ops/`, `crates/core/src/bin/`,
`runtime/readiness_gate.rs`, `runtime/settings/{read,write}.rs`,
`interface/semantic_events.rs`; `Web/package.json` and lock file,
`Web/src/Service/commandBus.ts`, `Web/src/Service/settings/`,
`Web/src/UI/Settings/SettingsTabSystemCore.tsx`, `Web/src/UI/SettingsPanel.tsx`,
`Web/scripts/`; the reference documents and `STATUS.md` named above.

Path/OS compatibility check: no new paths; browser checks keep the
`ELAINA_TEST_BROWSER` override with a platform default.

Startup sync plan: deploy after sub-steps 1 and 3.

Rollback/follow-up risks: removed settings scopes return "unknown scope"
errors for any external caller (none in the repository). Out of scope,
recorded in `STATUS.md`: the app loads Noto Serif SC from Google at runtime;
`ExplicitAgentOutcome` fields are read only in tests (non-test build
warning); the 13 headless-Edge scripts duplicate their launch setup.

Sub-step 1 result (2026-10-06):

- Changed: the three phase modules, `runtime/settings/release.rs` and
  `bin/v4_release_smoke.rs` are deleted with their scopes, write actions, npm
  script, Web methods and types and the Lumos "v3.0 发布闸" card (whose
  `characters` prop had no other use). The readiness gate is
  `readiness_gate`; `window_protocol` replaces `v3_transition_framework`;
  `active_character` also fails on a broken character profile; the always-true
  phase checks are gone. The semantic-event manifest and v4 predicate are
  replaced by a test that maps every event type to a known schema ID.
  `check-release-gate.mjs` reads the remaining files and checks the current
  semantic-event contract. `BACKEND_PROTOCOL.md`, `LIFE_OS_TECHNICAL.md` and
  `CORE_INTERNAL_BOUNDARY_STANDARD.md` drop the removed surfaces; `STATUS.md`
  is updated with the step result.
- Verified: `cargo check --workspace --tests` (no warning in touched files);
  `cargo test -p elaina-core --lib` 671 passed, 27 ignored, including
  `soak_readiness_gate_stability` (50 live-bootstrap reads, all ready); Web
  build with all gates; Lumos settings checks; knip; deploy; the reliability
  smoke (`ok: true`, 84 embedded assets).
- Commit: `refactor(release): retire the v3 and v4 release gates`.

Sub-step 2 result (2026-10-06):

- Changed: `ops/lumos_simulation.rs` and `bin/lumos_simulation_smoke.rs`
  (types, functions and test renamed; the unused `lumos_release_manifest` is
  deleted), npm `smoke:lumos-simulation`, evidence IDs
  `lumos-30day-simulation` and `lumos-protocol-acceptance` with matching
  file names; `check-release-gate.mjs` and `LIFE_OS_TECHNICAL.md` follow.
- Verified: `cargo check --workspace --tests`; the simulation and acceptance
  tests; both smokes through npm (`ready=true`); release gate and docs checks.
- Commit: `refactor(lumos): give the simulation and acceptance evidence stable names`.

Sub-step 3 result (2026-10-06):

- Changed: `playwright` 1.63.0 and `esbuild` (already used through Vite) are
  dev dependencies; `scripts/lib/playwright-browser.mjs` owns the Playwright
  launch (system browser, local hosts only) and is a knip entry. Ported to
  current components: `check-image-generation-ui` (Radix select),
  `check-offline-journey-ui` (journey page API), `check-window-controls-ui`
  (entry stylesheet without the remote font import; maximize-state reads),
  `check-loading-readiness` (window size, serialized window operations).
  npm `check:lumos` (offline-journey and voice-runtime-mode logic) joins the
  build gates; `check:lumos-ui` runs the 13 browser-based Lumos checks.
- Verified: `check:lumos-ui` (13 passed, 75 s); Web build with all gates;
  knip reports nothing new.
- Commit: `test(lumos): revive the companion browser checks`.

Result (2026-10-06):

- Changed: the v3/v4 release gates, transition framework, their scopes,
  write actions, smoke binary and Lumos card are gone; the readiness gate has
  a stable name and only live checks; the Lumos simulation and acceptance
  evidence have stable names; every check script that had stopped running
  runs again and is reachable from an npm script.
- Verified: see the sub-step records; final deploy (binary SHA-256
  `394A277E…D084D`, verified in Startup) and the reliability smoke (`ok: true`,
  84 embedded assets, no false flag).
- Problems: the dead browser checks had drifted from three component changes,
  one of them step 8's select; nothing ran them, so nothing noticed.
- Remaining risks: recorded in `STATUS.md`: the runtime Google Fonts
  dependency, test-module unused-import warnings and the
  `ExplicitAgentOutcome` warning, and the repeated headless-Edge launch setup.
- Startup sync result: deployed.
- Commits: `refactor(release): retire the v3 and v4 release gates`,
  `refactor(lumos): give the simulation and acceptance evidence stable names`,
  `test(lumos): revive the companion browser checks`.

### 0.3 Follow-Up: Self-Hosted UI Font

Status: complete (2026-10-06).

Scope: the app stops loading Noto Serif SC from Google Fonts at runtime and
bundles it, so the UI looks the same offline and makes no network request
for its typeface (decided by the user 2026-10-06).

Baseline: `Web/src/index.css` imports Noto Serif SC 400/600/700 from
`fonts.googleapis.com`; eleven font stacks in `index.css`, `HeaderBadges.css`,
`LumosHandbook.css` and `LoadingScreen.tsx` name `Noto Serif SC`. Tauri sets
no CSP. `@fontsource/noto-serif-sc` is 87 MB unpacked (every weight, woff and
woff2); `@fontsource-variable/noto-serif-sc` is 6.4 MB and covers weights
200-900 in unicode-range woff2 subsets, so the browser loads only the
subsets a page uses.

Design: add `@fontsource-variable/noto-serif-sc` and import it in
`index.css`; add a `--font-serif` theme token (`Noto Serif SC Variable`, then
an installed `Noto Serif SC` and the existing system fallbacks), and point
every stack at the token; drop the Google import and the remote-import
stripping in `check-window-controls-ui.mjs`. The diary HTML written by
`runtime/diary.rs` is a standalone artifact and keeps naming system fonts.
The first deploy grew the debug binary by 35 MB, not 6 MB: `generate_context!`
expands in `run()` and five smoke harnesses, embedding the bundle six times
(KaTeX fonts were already in six copies). `app_context()` in the Tauri crate
becomes the single expansion that every caller uses.

Verification: Web build with all gates; `dist` references no Google host;
bundle and embedded-asset growth recorded; a headless check (external hosts
unresolvable) confirms `document.fonts` loads the bundled face; the rendered
Workbench and Lumos suites; deploy and the reliability smoke. Glyph quality
is judged by the user.

Affected surfaces: `Web/package.json` and lock file, `Web/src/index.css`,
`Web/src/UI/HeaderBadges.css`, `Web/src/UI/LumosHandbook.css`,
`Web/src/UI/LoadingScreen.tsx`, `Web/scripts/check-window-controls-ui.mjs`,
`Web/scripts/check-release-gate.mjs` (no remote font host in the UI sources),
`crates/tauri/src/{lib,main-side smoke}` context callers, `Docs/STATUS.md`.

Path/OS compatibility check: no paths; the font ships inside the bundle on
every platform.

Startup sync plan: deploy after verification.

Rollback/follow-up risks: the binary grows by the woff2 subsets (about
6 MB); a page using rare characters loads more subsets on first use.

Result (2026-10-06):

- Changed: `@fontsource-variable/noto-serif-sc` 5.3.0 is imported by
  `index.css`; the `--font-serif` token feeds every stack; the Google import
  is gone and `check-release-gate.mjs` rejects a remote font host in the UI
  sources (negative-tested). `app_context()` is the only
  `generate_context!` expansion; `run()` and the five smoke harnesses call it.
- Verified: Web build with all gates; `dist` has no Google font reference and
  100 Noto subsets (6.03 MB of 9.32 MB); an offline Playwright page over the
  built `dist` loaded the face (5 subsets, all `loaded`, no failed request);
  the six Workbench suites and `check:lumos-ui`; deploy; the reliability smoke
  (`ok: true`, 184 embedded assets); the settings-window and native
  companion-layout harnesses.
- Real-run result: the debug binary went from 83.8 MB to 78.3 MB with the font
  (one embedded copy of each asset instead of six; 118 woff2 headers).
- Problems: the first deploy measured 118.5 MB, which exposed the six-fold
  embedding.
- Remaining risks: glyph rendering is judged by the user in the app.
- Startup sync result: deployed.
- Commit: `feat(ui): bundle the Noto Serif SC typeface`.

### 0.4 Step 1: Assistants And Topics By Name

Status: complete (2026-10-06).

Scope: the chat vocabulary follows the target design. Behavior, storage and
the Lumos side do not change. Drawing presets and Agent Code git workspaces
keep their own `workspace` names.

Rename map (chat only):

| Area | Old | New |
|---|---|---|
| Domain | `ChatThread`, `ChatThreadSummary`, `ChatThreadSettings` | `ChatTopic`, `ChatTopicSummary`, `ChatSettings` |
| Domain | `ChatWorkspace`, `ChatWorkspaceCatalog` | `Assistant`, `AssistantCatalog` |
| Fields | `workspace_id` / `workspaceId` on topics and requests | `assistant_id` / `assistantId` |
| Fields | `thread_id`, `thread` in accepted sends and events | `topic_id`, `topic` |
| Service | `list_threads`, `read_thread`, `create_thread*`, `rename_thread`, `delete_thread` | `*_topic(s)` |
| Protocol | scopes `stardust_chat_threads`, `stardust_chat_thread` | `stardust_chat_topics`, `stardust_chat_topic` |
| Protocol | scope `stardust_chat_workspaces`, action `stardust_chat_workspaces_save` | `stardust_assistants`, `stardust_assistants_save` |
| Web | `StardustChatThread*`, `useStardustChatWorkspaces`, `StardustChatWorkspaceSettings.tsx` | `StardustChatTopic*`, `useStardustAssistants`, `StardustAssistantSettings.tsx` |
| Copy | 聊天区, 会话 | 助手, 话题 |

The legacy `workbench.json` importer and the configuration import input keep
reading the old JSON names through serde aliases; the export formats name
topics.

Verification: `cargo check --workspace --tests`; the Workbench service,
repository, settings and export tests; the chat, message and resources
protocol checks and rendered suites; Web build with all gates; deploy and the
reliability smoke.

Affected surfaces: the 32 chat files under `crates/core/src`,
`crates/tauri/src/commands/stardust_files.rs`, `Web/src/Service`,
`Web/src/UI`, `Web/scripts/check-stardust-{chat,chat-protocol,resources,resources-protocol}.mjs`,
`Docs/reference/BACKEND_PROTOCOL.md`.

Path/OS compatibility check: no paths or platform behavior.

Startup sync plan: deploy after verification.

Rollback/follow-up risks: an older frontend cannot talk to the renamed
scopes (frontend and backend ship together in one executable).

Result (2026-10-06):

- Changed: the rename map above across the Rust domain, repository, service,
  settings commands, export, smoke harnesses and tests; the frontend types,
  `commandBus`, events, `useStardustAssistants`, `StardustAssistantSettings`
  and copy (助手, 话题); the assistant catalog lists `assistants`. Shared
  catalog helpers became `DEFAULT_CATALOG_ID`, `default_catalog_id` and
  `validate_catalog_id` because drawing presets use them too. Serde aliases
  keep the legacy `workbench.json` (`workspaceId`) and configuration
  (`workspaces`) import inputs readable. `BACKEND_PROTOCOL.md` section 12.3
  names the assistant and topic commands.
- Problems: two text-level misses showed up only in the rendered suites:
  the fixtures quote scope names and button labels with single quotes, which
  the first pass matched only in double quotes.
- Verified: `cargo check --workspace --tests`; 196 Workbench, assistant,
  chat, export, import and workspace tests; the chat and resources protocol
  checks; Web build with all gates; the six Workbench suites; deploy; the
  reliability smoke (`ok: true`, every flag true).
- Startup sync result: deployed.
- Commit: `refactor(workbench): name chat assistants and topics`.

### 0.4 Step 2: Workshop Rail And Chat Panel

Status: complete (2026-10-06).

Scope: navigation inside 魔女工坊 and the chat view layout. No backend change.

Baseline: the shell header carries a back button, an area select ("Stardust
分区") and a "切换工具" menu that holds every module button on every page.
The chat view stacks assistant settings, topic actions, next-answer models,
translation languages and source selection above the conversation (up to 45%
of its height). `check-stardust-platform.mjs` still asserts the tool menu and
"no permanent product sidebar", which predates decision 5.

Design:

- Shell: inside the workshop area (its overview and its modules) a narrow
  icon rail on the left lists Stardust home, the workshop overview and the
  workshop modules from the registry, each with a tooltip, `aria-current`
  and the navigation lock. The area select and the tool menu are removed;
  the back button remains for the 时空乱流 pages; Escape still goes from a
  module to its area and from an area to home. Home keeps its two cards.
- Primitive: `Tooltip` on `@radix-ui/react-tooltip` (first user: the rail).
- Chat view: the header keeps the topic title and topic actions; a
  collapsible right panel ("参数面板") holds the next-answer models,
  translation languages, sources and the assistant settings. The panel
  stays mounted while collapsed so drafts survive; it starts open on windows
  at least 1100 px wide, and its state is a per-viewer convenience in
  `localStorage`.
- Tests: suite navigation goes home → workshop card → rail like a user; the
  platform check asserts the registry-driven rail instead of the tool menu.

Verification: Web build with all gates; the six Workbench suites; the
platform check (rail from the registry, lock on every navigation control);
headless screenshots of the workshop overview, chat and translation at
1280 px and a narrow width; deploy and the reliability smoke. Layout and
ergonomics are judged by the user.

Affected surfaces: `Web/src/UI/DialoguePlatform.tsx`, new
`Web/src/UI/stardust/StardustRail.tsx` and `Web/src/UI/ui/tooltip.tsx`,
`Web/src/UI/StardustChatWorkspace.tsx`, `Web/package.json` and lock file,
`Web/scripts/check-stardust-{platform,workbench,chat,resources,drawing,agent,code}.mjs`.

Path/OS compatibility check: frontend only.

Startup sync plan: deploy after verification.

Rollback/follow-up risks: a user who relied on the tool menu from the home
page now enters 魔女工坊 first.

Result (2026-10-06):

- Changed: `stardust/StardustRail.tsx` (home, overview and workshop modules
  from the registry, tooltips, lock) replaces the area select and tool menu;
  the back button serves 时空乱流 only. The chat view moved its next-answer
  models, languages, sources and assistant settings into a collapsible
  "参数面板" (mounted while hidden, open by default from 1100 px, remembered
  per viewer). New primitives: `Tooltip` (`@radix-ui/react-tooltip`) and
  `Disclosure`, which gives the three panel sections one look. The built-in
  default assistant is named 默认助手; the stored one is renamed by step 3's
  migration. The platform check asserts the registry-driven rail and its
  lock; suites navigate through an async `go()` that waits for pending
  renders and travels home → area card → rail.
- Problems: headless Edge stopped rendering after an Edge update staged
  beside the user's running browser (even `data:` pages dump nothing), so
  the suites ran on Chrome through `ELAINA_TEST_BROWSER`; the unchanged
  step 1 code passes there too. The first `go()` clicked a stale tree right
  after a remount. The first smoke run hit the known DeepSeek harness
  `initialize` timeout; the rerun passed.
- Verified: Web build with all gates; the six Workbench suites (Chrome);
  platform check rules negative-tested; screenshots of the overview, chat,
  translation and a 900 px chat window; knip; deploy; the reliability smoke
  (`ok: true`, 185 embedded assets).
- Startup sync result: deployed.
- Commit: `feat(workbench): add the workshop rail and chat parameter panel`.

### 0.4 Step 3: Topic Management

Status: complete (2026-10-06).

Scope: pin, reorder, reopen and draft handling for chat and translation
topics, plus the stored default assistant's name.

Baseline: topics list newest-first per assistant; opening the view selects
the most recently updated topic; unsent input lives only in memory, so a
restart loses it; the topic context menu is a hand-rolled overlay (rename,
export, delete); the stored default assistant is still named 默认聊天工作区.

Design:

- Migration `0009_workbench_topic_state.sql`: `workbench_topics` gains
  `pinned_position` (null when not pinned), `opened_at` and `draft` (at most
  64 KiB characters). The default assistant is renamed to 默认助手, with its
  and the catalog's revision bumped, only while it still has the old built-in
  name.
- Order: pinned topics by `pinned_position`, then the rest by last update.
  Reordering applies to pinned topics; unpinned ones follow activity.
- Commands (`settings_write`): `stardust_chat_pin` (`topic_id`, `pinned`),
  `stardust_chat_reorder` (`assistant_id`, `purpose`, `topic_ids` = exactly
  the pinned set in its new order), `stardust_chat_open` (`topic_id`),
  `stardust_chat_draft` (`topic_id`, `draft`). They do not bump the topic
  revision, so exports and sends never conflict with them. Appending an
  exchange clears the draft in the same transaction.
- UI: the topic list shows a pinned group; a Radix context menu on each topic
  (pin or unpin, move up or down among pinned, rename, export, delete)
  replaces the overlay. Opening the chat view reopens the last opened topic
  of the selected assistant; the composer restores the saved draft and saves
  edits after a short pause and when switching topics.

Verification: repository and service tests (pin order, reorder validation,
open and draft without revision change, draft cleared by send, default
name migration only when unchanged); the chat protocol check; the chat and
message suites extended with pin, reorder, reopen-after-remount and draft
restore; Web build with all gates; deploy and the reliability smoke.

Affected surfaces: the new migration;
`infra/database/postgres_workbench/chat.rs`, `service/stardust/workbench/chat.rs`,
`runtime/settings/workbench.rs`, `domain/stardust/workbench.rs`; Web
`commandBus.ts`, `stardustChatTypes.ts`, `useStardustChat.ts`,
`StardustChatWorkspace.tsx`, new `ui/context-menu.tsx`; the chat suites;
`BACKEND_PROTOCOL.md` section 12.3.

Path/OS compatibility check: no paths or platform behavior.

Startup sync plan: deploy after verification.

Rollback/follow-up risks: the migration only adds nullable or defaulted
columns; an older executable ignores them.

Result (2026-10-06):

- Changed: migration 0009; repository pin, reorder (exact pinned set or
  `WORKBENCH_PINNED_SET_CONFLICT`), open and draft writes, none bumping the
  revision; the four actions. JSON export writes `ChatTopic::record()`, so
  list state and drafts never leave the app. Web: pure order, reopen and
  move helpers; the hook lets the list own pin state, reopens the last
  opened topic and saves drafts 600 ms after typing and on switch or
  unmount, one write at a time; a send waits for those writes and pauses
  saving while in flight. `ui/context-menu.tsx` (Radix) replaces the
  overlay; the list shows 置顶 and 最近 groups.
- Problems: a topic read after a pin carries the same revision and an old
  pin state, which is why the list owns pin state. Topics of a removed
  assistant shown under the default one keep their own pinned group, so
  moves leave them out.
- Verified: 180 workbench and stardust Rust tests; chat protocol check; Web
  build with all gates; chat, message, resources and workbench suites
  (Chrome) incl. pin, move, unpin, reopen after remount and draft restore; a
  screenshot; knip (nothing new); deploy; the smoke with pin, draft and open
  through the runtime path (`ok: true`, 185 embedded assets).
- Startup sync result: deployed.
- Commit: `feat(workbench): pin, order and restore chat topics`.

### 0.4 Step 4: Message Tree Operations

Status: complete (2026-10-06).

Scope: regenerate, edit and resend, branch selection and subtree deletion in
storage, service and protocol, with an explicit active path. The chat view
keeps rendering every exchange until step 5 rebuilds it around the path.

Baseline: messages already form a tree (an exchange continues a response
through `parent_response_id`; a failed-only retry or a continuation from an
older selected answer creates sibling exchanges), and an exchange records its
selected response. Nothing records which continuation of a response, or which
root exchange, is current; the default continuation is the latest exchange by
position; only completed responses can be selected; nothing regenerates,
edits or deletes a message. `insert_topic` also drops step 3's pin, opening
and draft columns.

Design:

- Active path: the topic's `selectedRootId`, each exchange's
  `selectedResponseId` and each response's new `selectedExchangeId`, followed
  from the root until a pointer is empty. A node with children always has a
  selected child, except an exchange whose answer is still to be chosen.
- Migration `0010_workbench_message_tree.sql`: `workbench_topics` gains
  `selected_root_id`; the message shape check lets a response record its
  selected child exchange; existing topics select their newest root and each
  response's newest continuation.
- Every write that makes a node current activates the path to it: sending
  (including edit and resend), regenerating and selecting a response or a
  branch. Selection works on a response of any status; continuing still needs
  a completed parent. An explicit `parent_response_id` must be completed and
  becomes selected by continuing from it.
- Default continuation: the end of the active path (its selected completed
  response; a failed-only end is retried as its sibling; a chosen answer is
  required when completed siblings exist).
- Commands (`settings_write`, all bump the revision):
  `stardust_chat_send` gains `edit_exchange_id` (a sibling of that exchange,
  exclusive with `parent_response_id`); `stardust_chat_regenerate`
  (`topic_id`, `exchange_id`, `route`) adds and selects a new response and
  streams it from the exchange's ancestry and frozen source snapshot;
  `stardust_chat_select_branch` (`topic_id`, `exchange_id`);
  `stardust_chat_delete_message` (`topic_id`, `message_id`: an exchange or a
  response) removes it with its subtree, refuses a subtree with an active
  answer, and lets the newest remaining sibling take a deleted selection.
- An exchange holds at most 16 responses. Markdown and HTML exports follow the
  active path; JSON keeps the whole tree.
- Structure: branch writes and their tests move to a new
  `postgres_workbench/chat_tree.rs`; parent resolution and ancestry to
  `service/stardust/workbench/tree.rs`; `context.rs` splits source
  resolution from message building so a regeneration replays the snapshot.

Verification: repository tests (pointer persistence and defaults on insert,
path activation, regeneration order and cap, delete fallbacks and active
refusal, migration backfill); service tests (regeneration replays ancestry
and snapshot, edit at root and below, default continuation follows the path,
branch switch then send, the existing comparison test updated to the path
rule); the chat protocol check for the new commands; Web build with all
gates; the chat and resources suites; deploy and the reliability smoke with
regenerate, edit, branch switch and delete through the runtime path.

Affected surfaces: the new migration; `domain/stardust/workbench.rs`;
`infra/database/postgres_workbench/{chat,chat_tree}.rs`;
`service/stardust/workbench/{chat,tree,context}.rs`;
`runtime/settings/{workbench,stardust_export}.rs`;
`ops/stardust_workbench.rs`; Web `stardustChatTypes.ts`, `commandBus.ts`;
the chat protocol check; `BACKEND_PROTOCOL.md` section 12.3.

Path/OS compatibility check: no paths or platform behavior.

Startup sync plan: deploy after verification.

Rollback/follow-up risks: an older executable ignores the new column and
pointers, and the relaxed shape check accepts its writes. The behavior change
is deliberate:
selecting an older answer now moves the default continuation to it. The chat
view shows every exchange until step 5.

Result (2026-10-06):

- Changed: migration 0010 and `ChatTopic::active_path()`; branch writes in
  `postgres_workbench/chat/tree.rs` (one recursive statement activates a
  path) with shared test fixtures in `chat/fixtures.rs`; parent resolution
  and ancestry in `service/.../tree.rs`; send and regenerate share one
  launcher; `context::build` replays a frozen snapshot; three new actions
  and `edit_exchange_id`; readable exports follow the path; `insert_topic`
  now stores pin, opening, draft and branch pointers (filling missing ones).
  Web: types and command-bus methods only; the view waits for step 5.
- Problems: the CodeGraph index was corrupt, so exploration used direct
  reads. Five existing tests asserted the old rules (selection only of
  completed answers, continuation by position, imports and round trips
  without pointers) and were updated to the path rule deliberately.
- Verified: 682 `elaina-core` tests (new: path memory, activation,
  regeneration order, cap and stale revision, delete fallbacks and refusal,
  migration backfill, regeneration and edit requests, branch switch then
  send, path exports); chat protocol check; Web build; chat, message and
  resources suites (Chrome); deploy; the smoke with all four operations
  through the runtime path (`ok: true`); the live database migrated with
  every branch pointer filled.
- Startup sync result: deployed.
- Commit: `feat(workbench): regenerate, edit, switch and delete message branches`.

### 0.4 Step 5: Branch View

Status: complete (2026-10-06).

Scope: the chat and translation views render the active path with branch
switchers and the step 4 actions, in a virtualized list that follows
streaming output.

Baseline: the timeline maps every exchange in position order inside one
scrolling `div`; comparisons show every answer with "选择此回答"; the hook
continues from the latest exchange by position or a remembered
`parentChoice`; nothing regenerates, edits, switches or deletes from the UI.

Design:

- Pure helpers in `stardustChatTypes.ts`, mirroring the server:
  `activeStardustChatPath` (pointer chase), `stardustChatSiblings` (the
  exchanges sharing a parent, oldest first) and `stardustChatContinuation`
  (the parent to continue, a retry of the last step, or a required choice).
- Hook: the path end replaces the latest exchange; `parentChoice` goes away
  because choosing an answer moves the path. The composer still sends the
  explicit parent it shows. New actions `regenerate`, `edit`, `selectBranch`
  and `deleteMessage`, each validating its acknowledgement like `send`.
- View: new `StardustChatTimeline.tsx` (`react-virtuoso`, keyed by topic so
  it opens at the end, following output only while at the bottom) and
  `StardustChatExchange.tsx`. An input shows edit (inline, resent with the
  panel's models and sources) and delete, plus a "‹ 2/3 ›" switcher over
  sibling inputs. An exchange without a chosen answer keeps the comparison
  grid; once chosen it shows that answer with a switcher over its siblings,
  regenerate (same route) and delete. Deleting asks inline first.
- `StardustChatWorkspace.tsx` keeps the frame, header and composer.

Verification: protocol check of the helpers on fixed trees (retry, choice,
memory of a switched branch); the chat suite rewritten around the path, its
fixture keeping pointers like the repository (activation, edit, regenerate,
branch, delete with fallback): comparison choice then switcher, regenerate
streaming as the shown answer, edit at the root and below, switching
branches, delete with confirmation, a 60-exchange topic opening at its end
with a bounded number of rendered exchanges, and streaming that follows at
the bottom but keeps a scrolled-up position; the resources suite fixture
keeps pointers too; Web build with all gates; screenshots; deploy and the
reliability smoke.

Affected surfaces: Web `package.json` (`react-virtuoso`),
`stardustChatTypes.ts`, `useStardustChat.ts`, `StardustChatWorkspace.tsx`,
new `StardustChatTimeline.tsx` and `StardustChatExchange.tsx`;
`check-stardust-chat-protocol.mjs`, `check-stardust-chat.mjs`,
`check-stardust-resources.mjs`.

Path/OS compatibility check: no paths or platform behavior.

Startup sync plan: deploy after verification.

Rollback/follow-up risks: virtualization depends on measured heights, so
the rendered suite checks it in the headless browser; the layout itself is
judged by the user.

Result (2026-10-06):

- Changed: the path helpers, the hook actions and the two new components as
  designed (edit and delete ask inline; regenerate reuses the answer's
  route). Kept-alive views are hidden with `display: none`, which resets the
  scroll offset, so the timeline records from scroll events whether the
  reader was at the end (or which step was on top) and restores it when
  shown again; the old timeline lost that position too. The chat and
  resources suites now run on Playwright in real time.
- Problems: Virtuoso measures in animation frames, and under virtual time
  500 ms of timers passed with one ResizeObserver delivery and two frames,
  so the list rendered nothing; hence real time. Virtuoso's bottom callback
  missed a manual scroll to the end, hence the geometry record. One existing
  assertion claimed a pending assistant save blocks navigation; chat is a
  kept-alive view that never locks it, so the suite now returns to chat.
- Verified: chat suite (39 checks, three consecutive passes), message,
  resources and workbench suites; protocol check of the helpers; Web build
  with all gates; a screenshot; knip (nothing new); deploy; the smoke
  (`ok: true`, 185 embedded assets).
- Startup sync result: deployed.
- Commit: `feat(workbench): render the active branch with version switchers`.

### 0.4 Plan: Conversation Core

Status: complete (2026-10-06) with step 8's acceptance pass; neither 0.3.0
nor 0.4.0 is released (the user deferred releases).

Baseline (inspected 2026-10-06):

- Storage is already a tree: `workbench_messages` rows link through
  `parent_id`; an exchange continues one response through
  `parent_response_id`, and the responses of one exchange are siblings (one per
  model). `workbench_assistants` holds settings, display preferences and the
  output directory; every topic has an assistant.
- The protocol and UI still speak of chat workspaces (`stardust_chat_workspaces`,
  `ChatWorkspace`, "聊天区") and threads; 0.3 step 2 deferred the rename.
- The conversation view renders every exchange of a topic in order and
  continues from the last exchange's selected response. There is no branch
  view, regenerate, edit-and-resend, message delete, topic pin or order, draft
  restore, search, command palette, list virtualization or token usage.
- Navigation inside 魔女工坊 is the header area select and tool menu.

Steps (each: plan record, verify, update the record, commit; deploy and the
reliability smoke after every step that changes the app):

1. **Assistants by name.** `ChatWorkspace` becomes `Assistant` in the domain,
   service, protocol (`BACKEND_PROTOCOL.md`), frontend types, hooks and copy;
   threads become topics. Behavior does not change.
2. **Workshop layout.** Inside 魔女工坊 a narrow icon rail (from the module
   registry) replaces the header select and tool menu; the chat view becomes
   assistant and topic sidebar | conversation | collapsible right panel
   (assistant parameters). Radix tooltip, dropdown and dialog primitives
   arrive with their first users.
3. **Topic management.** Migration: topic pin and order and a saved draft;
   create, rename, delete, pin and reorder topics under an assistant; reopen
   the last topic per assistant and restore unsent drafts after a restart.
4. **Message tree operations.** Regenerate (a new sibling response), edit and
   resend (a new sibling exchange under the same parent), choose the active
   child of a response, delete a message with its subtree; the topic carries
   its active path. Repository, service and protocol, with tests.
5. **Branch view.** The conversation renders the active path with a branch
   switcher and the step 4 actions; `react-virtuoso` virtualizes the list;
   streaming appends without layout jumps.
6. **`@` models.** A `cmdk` combobox in the composer picks the models of one
   turn; their answers arrive as siblings and one is chosen explicitly.
7. **Search and command palette.** A trigram index over message text, a
   search scope and `Ctrl+K` (`cmdk`): registry commands, topics and message
   hits; opening a hit switches to its branch and scrolls to it.
8. **Token usage and shortcuts.** Provider-reported usage is stored per
   response and shown; keyboard shortcuts for new topic, palette, composer
   focus, regenerate and stop. Acceptance pass over 0.4.

Verification: `cargo check --workspace --tests`; focused `elaina-core` tests on
isolated schemas; Web build with all gates; the chat, message and workbench
suites updated as the UI changes (plus `check:lumos-ui` where shared controls
change); deploy; the reliability smoke with Workbench flags extended per step.
Visual layout and ergonomics are judged by the user.

Rollback/follow-up risks: steps 2 and 5 rewrite most of the chat view, so the
rendered chat suite is rewritten with them; migrations only add columns or
indexes and an older executable ignores them.

### 0.4 Step 6: `@` Models

Status: complete (2026-10-06).

Scope: choosing the models of the next turn from the composer.

Baseline: the next turn's models (one to four) are chosen only in the
parameter panel's "下一次回答使用的模型" section; their answers already arrive
as siblings and one is chosen explicitly (steps 4 and 5).

Design:

- Typing `@` at the start of the input or after whitespace opens a `cmdk`
  list above the composer, filtered by the text after `@`; Enter or a click
  adds the model and removes the `@` text, Escape closes and keeps it. An
  "@ 模型" button opens the same list.
- The composer shows the next turn's models as chips with a remove button.
  At most four; a model already chosen is disabled; a model without text
  generation shows its warning. Chips and the panel picker edit the same
  state, so both stay in step.
- A pure `findStardustMention(text, caret)` in `Service/stardustMention.ts`
  finds the active `@` query; `StardustModelMention.tsx` holds the chips and
  the list.

Verification: the chat protocol check for the mention helper (start of
input, after a space or newline, not inside a word such as an e-mail, a CJK
query, the caret before the end); the chat suite for opening, filtering,
adding with Enter, removing chips, the four-model limit, duplicates,
Escape, the button and a send carrying the chips in order; Web build with
all gates; a screenshot; deploy and the reliability smoke.

Affected surfaces: Web `package.json` (`cmdk`), new
`Service/stardustMention.ts` and `UI/StardustModelMention.tsx`,
`StardustChatWorkspace.tsx`; `check-stardust-chat.mjs`,
`check-stardust-chat-protocol.mjs`.

Path/OS compatibility check: no paths or platform behavior.

Startup sync plan: deploy after verification.

Rollback/follow-up risks: an input method composing text must not trigger
the list; the composer ignores keys while composing.

Result (2026-10-06):

- Changed: `Service/stardustMention.ts` (find, remove and insert a mention)
  and `UI/StardustModelMention.tsx`: a hook that follows the textarea's
  input and caret (paused while an input method composes) and takes its
  arrow, Enter, Tab and Escape keys while the list is open, the chips with
  the "@ 模型" button, and a `cmdk` list with controlled selection. Focus
  stays in the textarea, so the list is filtered by the typed query rather
  than a `cmdk` input; a dismissed mention stays closed until its `@` goes.
- Problems: none beyond test escaping (a quoted selector in the suite).
- Verified: chat protocol check (mention helpers); chat suite (40 checks,
  two consecutive passes) with filtering, keys, Escape, the button, the
  limit, duplicates, panel sync and the sent order; message, resources and
  workbench suites; Web build with all gates; screenshots of the open list
  and the chips; knip (nothing new); deploy; the smoke (`ok: true`).
- Startup sync result: deployed.
- Commit: `feat(workbench): choose the next turn's models with @`.

### 0.4 Step 7: Search And Command Palette

Status: complete (2026-10-06).

Scope: searching every chat and translation message, and a `Ctrl+K`
palette that opens modules, topics and message hits.

Baseline: `pg_trgm` is installed (migration 0001) and resource chunks are
searched with trigram-indexed `LIKE`; messages have no search; topics are
reached only through the topic list of the selected assistant; nothing
opens a given exchange.

Design:

- Migration `0011_workbench_message_search.sql`: a trigram GIN index on
  `workbench_messages.content`.
- Repository and service: `search_messages` returns hits whose text
  contains every whitespace-separated term, case-insensitively (`ILIKE ALL`,
  `%` and `_` escaped), newest first, at most 50: topic, title, purpose,
  assistant, exchange, the response for an answer, a snippet around the
  first match and the time. A query is 1–200 characters and 1–8 terms.
  Scope `settings_read` `stardust_chat_search` (`query`).
- Web: `StardustCommandPalette.tsx` (`cmdk` dialog) opened by `Ctrl+K`
  anywhere in the Stardust window: modules from the registry, topics of
  every assistant by title, and message hits (debounced, from two
  characters). Opening a topic or a hit hands a request to the chat or
  translation view through `Service/stardustChatOpen.ts`; the view selects
  the assistant, then the topic, then the hit's branch (`select_branch`, or
  `select_response` for an answer), scrolls to the exchange and marks it
  briefly. Navigation locks still apply.

Verification: repository tests (all terms, case, escaped wildcards, CJK,
both roles, order and limit), service validation; the chat protocol check
for the scope; the chat suite for `Ctrl+K`, module navigation, opening a
topic of another assistant, and a message hit on another branch of the long
topic opening scrolled to and marked; Web build with all gates; a
screenshot; deploy and the reliability smoke with a search through the
runtime path.

Affected surfaces: the new migration;
`infra/database/postgres_workbench/chat.rs` (or a `chat/search.rs` child),
`service/stardust/workbench/chat.rs`, `runtime/settings/workbench.rs`,
`domain/stardust/workbench.rs`, `ops/stardust_workbench.rs`; Web
`commandBus.ts`, `stardustChatTypes.ts`, new `Service/stardustChatOpen.ts`
and `UI/stardust/StardustCommandPalette.tsx`, `DialoguePlatform.tsx`,
`StardustChatWorkspace.tsx`, `StardustChatTimeline.tsx`,
`useStardustChat.ts`; the chat suites; `BACKEND_PROTOCOL.md` section 12.3.

Path/OS compatibility check: no paths or platform behavior; `Ctrl+K` is
also `⌘K` on macOS.

Startup sync plan: deploy after verification.

Rollback/follow-up risks: trigram search finds substrings, not meanings;
very short or very common terms are slow on large histories, so a query
needs two characters before the palette searches.

Result (2026-10-06):

- Changed: migration 0011; `chat/search.rs`, the domain hit and snippet,
  `escape_like` shared with resources; the service query rules and scope.
  Web: the palette and header button, `ui/command.tsx` (styled `cmdk`
  parts, also used by the `@` list now), the `stardustChatOpen` hand-off,
  the view's assistant switch (once; a failed switch drops the request),
  the hook's `open` and `focus`, and the timeline's scroll and mark.
- Problems: the platform check rejects per-view class constants, hence the
  primitive; `cmdk` showed "nothing found" beside force-mounted hits; the
  portaled dialog lost the frame's font. Step 5's variable rename had also
  rewritten a typed string in the chat suite, found here and restored.
- Verified: 685 `elaina-core` tests (new: literal and case-insensitive
  terms, both roles, order, limit, snippets, query rules); chat protocol
  check; chat suite (42 checks, three passes) with `Ctrl+K`, modules, an
  off-path hit, a deep hit scrolled to and marked, Escape and assistant
  switches both ways; message, resources and workbench suites; Web build;
  screenshots; knip; deploy; the smoke with a search (`ok: true`); the
  live database at 0011.
- Remaining risks: full parallel `elaina-core` runs occasionally fail to
  create a test schema (connection limit); single reruns pass.
- Startup sync result: deployed.
- Commit: `feat(workbench): search messages and open them from a command palette`.

### 0.4 Step 8: Token Usage, Shortcuts And Acceptance

Status: complete (2026-10-06).

Scope: provider-reported token usage per answer, keyboard shortcuts for
the chat views, and an acceptance pass over 0.4.

Baseline: the stream decoder already yields a `Usage` event when a provider
sends usage, but the Workbench keeps only text deltas; the only shortcut is
`Ctrl+K` (step 7). WebView2 browser accelerators stay enabled, so `Ctrl+R`
style combinations would reload the window.

Design:

- Usage: `model_execution` gains a stream of text and usage pieces; the
  answer worker keeps the last usage it saw and stores it with the finish.
  Migration `0012_workbench_message_usage.sql` adds `usage JSONB` to
  `workbench_messages`; `ChatResponse.usage` is `{inputTokens,
  outputTokens, totalTokens}`, read from OpenAI-style `prompt_tokens` /
  `completion_tokens` or native `input_tokens` / `output_tokens`, and absent
  when the provider reports none. No request option is added, so providers
  that report usage only on request (such as OpenAI's `stream_options`)
  show none.
- The answer header shows input and output tokens when present.
- Shortcuts while a chat or translation view is shown (capture phase, so
  they come before the window's Escape handling): `Ctrl+Shift+O` new topic,
  `Shift+Esc` focus the composer, `Alt+R` regenerate the shown answer at
  the end of the path, `Esc` stop all answers while any is streaming;
  `⌘` replaces `Ctrl` on macOS. The palette lists them.
- Acceptance: each 0.4 bullet is checked against the running app's suites
  and the smoke, and gaps are recorded.

Verification: repository, service and settings tests (usage stored on
finish, both shapes, none when absent, export unchanged); the stream test
for usage pieces; the chat suite for the usage display and each shortcut,
including that a hidden chat view ignores them; Web build with all gates;
`check:lumos-ui`; every Workbench suite; deploy and the smoke with usage
from the loopback provider.

Affected surfaces: the new migration; `service/model_execution.rs`,
`service/stardust/workbench/chat.rs`, `infra/database/postgres_workbench/
chat.rs`, `domain/stardust/workbench.rs`, `ops/stardust_workbench.rs`; Web
`stardustChatTypes.ts`, `StardustChatExchange.tsx`,
`StardustChatWorkspace.tsx`, new `Service/useStardustChatShortcuts.ts`,
`StardustCommandPalette.tsx`; the chat suite; `BACKEND_PROTOCOL.md`.

Path/OS compatibility check: shortcut modifiers follow the platform.

Startup sync plan: deploy after verification.

Rollback/follow-up risks: usage is informational and never limits a
request; asking providers for usage is a follow-up.

Result (2026-10-06):

- Changed: migration 0012, `ChatTokenUsage` (both report shapes, later
  fields win), `model_execution::stream_chat_pieces`, usage stored with the
  finish; the answer header's `↑ ↓` counts; `useStardustChatShortcuts`
  (capture phase, shown view only, idle while a menu, dialog or `cmdk`
  list is open) and the palette's shortcut line.
- 0.4 acceptance: rail and topic management (steps 2–3), message tree,
  branch view and `@` answers with explicit choice (4–6), search and
  palette (7), virtualized streaming list, usage and shortcuts (5, 8) each
  have suite checks and smoke flags. Gaps: usage only from providers that
  send it unasked; shortcuts and layout in the real WebView2 window are for
  the user to judge; headless Edge is still broken, so suites use Chrome.
- Verified: 687 `elaina-core` tests; chat suite (43 checks); resources,
  workbench, drawing, agent and code suites; `check:lumos-ui`; Web build;
  knip (baseline); deploy; the smoke (`ok: true`, usage, search and tree
  flags); the live database at 0012.
- Startup sync result: deployed.
- Commit: `feat(workbench): show reported token usage and add chat shortcuts`.

### 0.4 Follow-Up: Test Database Connections

Status: complete (2026-10-06).

Scope: full parallel `elaina-core` test runs that fail to create a test
schema.

Baseline: a run reproduced `53300 remaining connection slots are reserved
for roles with the SUPERUSER attribute` with 105 connections against
`max_connections = 100`. Every isolated test database opens its whole pool
of four connections at once, while most tests use one; sixteen test
threads therefore reach the limit. Failed runs also leave `elaina_test_*`
schemas behind (four found).

Design: the pool gets a lazy constructor whose slots start empty and
connect on first use (the existing reconnect path); isolated test databases
use it, so a test holds only the connections it uses. Production keeps the
eager pool, which fails fast at startup. Leftover schemas are reported to
the user, not dropped.

Verification: the pool's reconnect test plus a lazy-pool test (no
connection before the first checkout, capacity still four); five full
parallel `elaina-core` runs with the peak connection count sampled.

Affected surfaces: `crates/core/src/infra/database/postgres.rs`.

Path/OS compatibility check: none.

Startup sync plan: none; tests only.

Rollback/follow-up risks: a test that needs four simultaneous connections
still gets them, now opened on demand.

Result (2026-10-06):

- Changed: `PgPool::lazy` (empty slots, connected by the existing
  replacement path on checkout) beside the eager `PgPool::new`; isolated
  test databases use the lazy pool.
- Verified: the reconnect test and a new lazy-pool test (no connection
  before first use, reuse, two at once); five full parallel `elaina-core`
  runs passed with peaks of 38–42 connections (105 before).
- Remaining risks: four `elaina_test_*` schemas from earlier failed runs
  remain in the database for the user to drop.
- Startup sync result: none needed (tests only).
- Commit: `fix(core): open test database connections on demand`.

### 0.4 Follow-Up: Lumos Settings Selects

Status: complete (2026-10-06).

Scope: the drop-down lists of the settings window and the Lumos handbook,
which still open the Windows system list (reported by the user).

Baseline: 25 native `<select>` elements in `UI/Settings/` and 3 in
`LumosHandbook.tsx`. Their closed fields are themed (`appearance: none`,
dark color scheme), but an open native list is drawn by the system and
cannot be styled. Stardust views already use the Radix `Select` primitive
(0.3 step 8).

Design: each native select becomes the `Select` primitive, keeping its
field look through `className`, its value, disabled state, disabled
options, accessible name and `name`/`id` (the primitive exposes `name` as
`data-name` and the value as `data-value`). The settings/Lumos boundary
check rejects a native `<select>` in these files. The Stardust
conversation and activity panels (paused games) keep theirs and are listed
as remaining.

Verification: `check:lumos-ui` and `check:provider-setup` updated to drive
the primitive (TTS weights, settings budgets, provider presets, handbook
place kind); the boundary check negative-tested; Web build with all gates;
screenshots of an open list in the settings window; deploy and the
reliability smoke.

Affected surfaces: `UI/Settings/SettingsTabGeneral.tsx`, `...Companion`,
`...Appearance`, `...Memory`, `...Extensions`, `...LumosHub`,
`ProviderSetupWindow.tsx`, `TtsExportPanel.tsx`, `UI/LumosHandbook.tsx`;
`scripts/check-settings-lumos-boundary.mjs`, `check-tts-selection.mjs`,
`check-settings-budgets.mjs`, `check-provider-setup.mjs`,
`check-lumos-handbook-ui.mjs`.

Path/OS compatibility check: none; the Linux window-mode select keeps its
platform condition.

Startup sync plan: deploy after verification.

Rollback/follow-up risks: the primitive renders its list in a portal; the
settings window must keep its own font and stacking for it.

Result (2026-10-06):

- Changed: all 26 native selects of the settings window (one more than
  counted) use the `Select` primitive with their field classes, ids, names,
  titles and disabled options; former disabled first options became
  placeholders. The boundary check rejects `<select` in `UI/Settings/` and
  `SettingsPanel.tsx`.
- Not changed: the Lumos handbook keeps its 3 native selects. It lives in
  the click-through companion window, where only registered native hit
  regions take input, and a portaled list would open outside them; it needs
  its own in-surface list. The paused Stardust conversation and activity
  panels keep theirs too.
- Verified: the boundary check (negative-tested); `check:lumos-ui` (13,
  with the TTS selection, settings budgets and TTS export checks now
  driving the primitive) and `check:provider-setup`; Web build; a
  screenshot of an open in-page list; deploy; the smoke (`ok: true`).
- Startup sync result: deployed.
- Commit: `fix(settings): replace native drop-down lists with the themed Select`.

### 0.5 Step 1: Tool Rows

Status: complete (2026-10-06).

Scope: storing and showing the tool calls of an answer. Nothing executes.

Baseline: `workbench_messages` rows are `user` (exchanges) or `assistant`
(answers); an answer's children are continuation exchanges. Several queries
assume every child of an answer is an exchange or every running row is an
answer (topic summaries count active rows, the branch fill counts any
child, search maps non-user rows to their parent exchange).

Design:

- Migration `0013_workbench_tool_rows.sql`: role `tool`, a `tool JSONB`
  column (`callId`, `name`, `arguments`), statuses `pending_approval` and
  `denied`, and a shape rule per role: answers keep their statuses, tool
  rows take `running`, `pending_approval`, `completed`, `failed`, `denied`,
  `cancelled` or `interrupted`, have an answer as parent and no route,
  context or languages. A tool row's `content` is its result and `error`
  its failure.
- Domain: `ChatResponse.toolCalls` (`ChatToolCall`: id, callId, name,
  arguments, status, result, error, seq, createdAt), omitted when empty.
- Repository: answers load their tool rows in call order; inserting a
  topic stores them; `start_tool_call` and `finish_tool_call` write one row
  (used from step 2); summaries count active answers only; the branch fill
  and search consider exchanges and answers only; deleting an answer
  removes its tool rows with its subtree; startup recovery interrupts
  running tool rows like running answers.
- Exports: JSON carries tool calls; Markdown and HTML list each call's name
  and status under its answer.
- Web: types, and a collapsed card per call in the answer (name, status,
  arguments, result) above the answer text.

Verification: repository tests (round trip, order, shape rules rejecting a
tool row under an exchange, summaries, search and branch fill ignoring tool
rows, delete and recovery), export tests, the chat protocol check, the chat
suite rendering stored tool calls, Web build with all gates, deploy and
the reliability smoke.

Affected surfaces: the new migration; `domain/stardust/workbench.rs`;
`infra/database/postgres_workbench/{chat.rs,chat/tree.rs,chat/search.rs}`;
`runtime/settings/stardust_export.rs`; Web `stardustChatTypes.ts`,
`StardustChatExchange.tsx`; `check-stardust-chat.mjs`;
`BACKEND_PROTOCOL.md` section 12.3.

Path/OS compatibility check: none.

Startup sync plan: deploy after verification.

Rollback/follow-up risks: an older executable fails to load a topic that
holds tool rows (unknown role); none exist until step 2 runs tools.

Result (2026-10-06):

- Changed: migration 0013 and the tool row model as designed; tool row
  reads and writes in `postgres_workbench/chat/tools.rs` (results over
  64 KiB are cut with a marker); a finished, stopped or interrupted answer
  settles its open calls in the same transaction; summaries, the branch
  fill, search and deletion distinguish roles; readable exports name each
  call; the answer card lists calls with the `Disclosure` primitive.
- Problems: none beyond confirming that a `CHECK ... IN (...)` passes on
  NULL, so every role states `status IS NOT NULL` explicitly.
- Verified: 692 `elaina-core` tests (new: order and single settlement,
  answer stop/finish/recovery settling calls, round trip, search, shape
  rule, delete; readable exports); chat suite (44 checks); resources,
  workbench and agent suites; Web build; deploy; the smoke (`ok: true`);
  the live database at 0013.
- Startup sync result: deployed.
- Commit: `feat(workbench): store and show the tool calls of an answer`.

### 0.5 Step 2: Built-In Tools In Chat

Status: complete (2026-10-06).

Scope: chat answers call the six built-in Stardust tools through the
governed capability path, with their calls stored as tool rows.

Baseline: the six tools (`capability.stardust_time`, `..._list_sources`,
`..._read_source`, `..._search_knowledge`, `..._read_webpage`,
`..._web_search`) are registered by `runtime/stardust_agent_tools.rs`; each
execution consumes a one-shot binding validated against an Agent task
record, and runs through `dispatch_scoped_capability` (allow-list,
`SecurityGuard`, audit). Their schemas live in `service/stardust/agent`.
`AgentRuntime::run_explicit_streaming` runs the tool loop and reports
content, proposals, attempts and receipts; it drops token usage. Chat
answers stream text only.

Design:

- Shared catalog: tool ids, names, descriptions, schemas and the search
  route rule move to `service/stardust/tools.rs`, used by the Agent until
  step 6 and by chat.
- One tool host (`runtime/stardust_tools.rs`, from the Agent host): a
  binding names its owner, an Agent task or a chat answer. A chat binding
  is valid only while its tool row runs under that answer, the tool was
  admitted for the answer and the live assistant still allows it. Chat
  calls run as principal `agent.workbench.<assistant id>`.
- `ChatSettings` gains `tools` (built-in ids for now), `searchRoute`
  (required by web search, official DeepSeek as in the Agent) and
  `maxToolRounds` (1–32, default 8); topics capture them like their models.
- The answer worker runs the explicit loop when its topic admits tools:
  content goes through the existing delta path, each proposal starts a tool
  row, each receipt settles it (`Succeeded` completed, `Failed` and
  `NeedsInput` failed, `PendingApproval` waiting, `UnknownOutcome`
  interrupted, `NotExecuted` cancelled), and a `chat_tool_call` event tells
  the view to re-read. The loop also reports each request's usage, which
  adds up into the answer's usage. A route that cannot call tools fails the
  answer with a clear message. Translation topics never call tools.
- Web: the assistant settings list the built-in tools with a search route
  and a round limit; the view re-reads its topic on `chat_tool_call`.
  Choosing plugin and MCP tools and per-turn toggles stay for step 5.

Verification: service tests with a fixture provider that answers with a
tool call and then text (rows, the second request carrying the receipt,
usage added up, a revoked tool refused, an unadmitted tool name refused);
settings validation tests; the Agent tests unchanged; the chat protocol
check for the event; the chat suite for the settings and a tool answer;
Web build with all gates; deploy and the reliability smoke with a time
tool call through the runtime path.

Affected surfaces: `service/stardust/{tools.rs,agent/service.rs}`,
`service/stardust/workbench/chat.rs`, `service/agent/runtime/{journal,
explicit}.rs`, `runtime/stardust_tools.rs` (renamed),
`domain/stardust/workbench.rs`, `runtime/settings/workbench.rs`,
`ops/stardust_workbench.rs`; Web `stardustChatTypes.ts`,
`stardustChatEvents.ts`, `useStardustChat.ts`,
`StardustAssistantSettings.tsx`; the chat suite and protocol check;
`BACKEND_PROTOCOL.md`.

Path/OS compatibility check: none.

Startup sync plan: deploy after verification.

Rollback/follow-up risks: tools reach files of the user's sources and the
network; only the six read-only tools are admitted in this step, each
bound to one running answer.

Result (2026-10-06):

- Changed: as designed, with `maxToolCalls` (the loop counts calls, not
  rounds) instead of `maxToolRounds`. The explicit loop gains a failure
  feedback mode (failed calls go back to the model; a read-only tool's
  unknown outcome counts as failed), a `Usage` event, text before tool calls
  (Lumos keeps refusing it) and raised content/transcript ceilings for chat.
  Chat answers share the loop's cancellation token. The scripted provider
  fixture moved from the Agent tests to `service/stardust/provider_fixture.rs`.
- Problems: the stream collector refused text before a tool call, which
  real providers send; the explicit entry now allows it.
- Verified: 699 `elaina-core` tests (new: chat tool answers, failure and
  revocation feedback, unoffered tools, translations, tool-less providers,
  settings rules, search route rule, the loop's feedback and usage); chat
  protocol check; chat (46 checks), resources, workbench and agent suites;
  Web build; deploy; the smoke (`ok: true`, `built_in_tool_call`).
- Startup sync result: deployed.
- Commit: `feat(workbench): call built-in tools from chat answers`.

### 0.5 Step 3: Approvals And Plugin Tools

Status: complete (2026-10-06).

Scope: grant-gated tools in chat answers wait for the user's decision, and
installed plugin capabilities become chat tools, so approvals have a real
source before MCP arrives.

Baseline: chat admits only the six built-in tools, none grant-gated.
`AppRuntime::authorize_command_with_audit` denies a `requires_grant` or
dangerous capability to an `agent.*` principal unless a `security_grants`
row matches; there is no single-use approval. Plugin capabilities carry
`extra.plugin`, may be `agent_usable`, and Node ones are forced dangerous
and grant-gated. Ids like `capability.plugin.echo.x` are not valid model
function names. The explicit loop admits at most 16 tool schemas.

Design:

- Chat tools are capability ids (at most 16, well-formed, each once). The
  chat tool catalog (`stardust_chat_tool_catalog`) lists the built-in tools
  and agent-usable plugin capabilities with a `requiresApproval` flag;
  assistant saves accept only catalog tools, and an answer fails to start
  when an admitted tool is no longer available.
- The chat host becomes a trait: `describe` turns admitted ids into model
  schemas with valid, unique function names (and which tools only read),
  `needs_approval` asks the runtime's admission without auditing,
  `grant` stores an "always" grant for the assistant principal, and
  `execute` runs a call; built-in tools keep their bindings, plugin
  capabilities run through `dispatch_scoped_capability` directly.
- A call that needs approval turns its row `pending_approval` and waits,
  inside the running answer, for `stardust_chat_tool_decision`
  (`once`, `always`, `deny`): once registers a single-use approval bound
  to that exact command, which admission consumes and audits; always
  stores the grant first; deny settles the row `denied` and the model reads
  the refusal. Each decision is written to `security_audit_log`. Stopping
  the answer or a restart ends the wait like any active call.
- Assistant settings list plugin tools beside the built-in ones (marked
  when they need approval, and kept visible when no longer installed) and
  the tools the assistant may always use, each revocable
  (`stardust_assistant_tool_grants`, `stardust_assistant_tool_revoke`).
  Pending cards show 允许一次, 总是允许 and 拒绝.
- D2: TypeScript plugins stay a governed tool source beside MCP. They are
  already registry capabilities forced dangerous and grant-gated, with the
  sidecar's bounds; wrapping them as MCP servers would add a second process
  protocol without adding protection. Step 5 keeps MCP servers and the
  composer's per-turn toggles.

Verification: runtime tests for single-use approval (exact command, once,
audited) and approval checks; service tests for waiting, each decision,
stopping while waiting, unavailable tools and function names; settings
rules; the chat protocol check and suite for the cards, decisions, plugin
list and grants; Web build; deploy and the smoke with a fixture plugin
capability approved once, then always, then revoked.

Affected surfaces: `runtime/{mod.rs,stardust_tools.rs}`,
`runtime/settings/{workbench,workspaces}.rs`,
`service/stardust/{tools.rs,workbench/chat.rs}`,
`postgres_workbench/chat/tools.rs`, `domain/stardust/workbench.rs`,
`ops/stardust_workbench.rs`; Web chat types, events, hook, exchange,
assistant settings and command bus; the suite and protocol check;
`BACKEND_PROTOCOL.md`, `CAPABILITY_INVENTORY.md`.

Path/OS compatibility check: none.

Startup sync plan: deploy after verification.

Rollback/follow-up risks: plugin code runs with host privileges once
allowed; "always" grants outlive the answer until revoked; an older
executable rejects assistants that name plugin tools.

Result (2026-10-06):

- Changed: as designed. Admission splits into an unaudited decision
  (`approval_required`) and the audited path, which consumes single-use
  approvals (`runtime/approvals.rs`). A save refuses only newly chosen tools
  that are not installed, so other edits still save after a plugin goes.
  The smoke's memory comparison now ignores grants of `agent.workbench.*`
  principals, like the audit log; other grants must stay unchanged.
- Problems: the smoke first failed because an "always" grant (revoked rows
  stay, disallowed) changed the compared ledger; fixed as above.
- Verified: 704 `elaina-core` tests (new: single-use approval admission,
  waiting transitions, once/always/granted/denied answers, stopping a
  waiting answer, missing tools, function names); chat protocol check; chat
  (48 checks), resources, workbench, agent, drawing, code, Lumos UI and
  provider setup suites; Web build; deploy; the smoke (`ok: true`,
  `tool_approvals_and_grants`).
- Startup sync result: deployed.
- Commit: `feat(workbench): approve tool calls and offer plugin tools in chat`.

### 0.5 Step 4: MCP Client

Status: complete (2026-10-06).

Scope: MCP servers become a tool source: stored definitions, live
connections over stdio and streamable HTTP, and their tools as grant-gated
capabilities that chat answers call through step 3's approvals.

Baseline: no MCP client; `rmcp` 3.5.1 offers the client, a child-process
transport and a streamable HTTP client on reqwest 0.13 (the workspace uses
0.12). Registered capabilities cannot be removed. The argument validator
fails closed on unknown schema keywords, `format` and `$ref` included.
`.env` is loaded into the process environment at start.

Design:

- Server definitions in PostgreSQL (migration 0014): a chosen id (a short
  slug that becomes part of tool ids), name, enabled flag, call timeout
  (1–600 s, default 60) and transport: stdio (command, arguments, working
  directory, and environment entries that each name a process variable to
  copy at launch; values are never stored) or HTTP (URL and an optional
  variable that holds a bearer token). Saves are revision-checked.
- `infra/mcp` is the platform helper: it resolves a stdio command on PATH
  (Windows `.cmd` shims included), starts it in a Windows job object or a
  Unix process group so its children end with it, keeps a bounded stderr
  tail, shuts it down gracefully and then kills it; HTTP uses rmcp's
  streamable HTTP client. A server reports `supported` (connected, every
  tool usable), `degraded` (connected, some tools skipped),
  `unsupported` (could not start or connect, with the reason) or
  `disabled`.
- `service/stardust/mcp.rs` owns the connections: enabled servers connect
  in the background at start and after each save; disabling or deleting
  disconnects. Calls are bounded by the timeout and results by 64 KiB; an
  `isError` result is a failed call, a transport error an unknown outcome.
- Tools register as `capability.mcp.<server>.<tool>` (valid characters,
  unique), dangerous and grant-gated with `extra.mcp`; the registry gains
  capability removal so a disconnect withdraws them. The chat tool catalog
  lists them as source `mcp`. Tool annotations are hints and never make a
  tool read-only. The validator also accepts the annotation keywords
  `format` and `$comment`; tools whose schemas still use unsupported
  keywords (such as `$ref`) are skipped and named in the server status.
- Commands: `stardust_mcp_servers` (with status) and
  `stardust_mcp_server_{create,save,delete,refresh}`.
- Second commit, Web: a Workbench panel to add, edit, enable, refresh and
  remove servers with their status and skipped tools; assistant settings
  group MCP tools by server.
- The debug executable's hidden `--mcp-fixture-server` flag serves a
  fixture MCP server on stdio for the smoke; the smoke also runs a loopback
  streamable HTTP fixture.

Verification: repository, validation, name and conversion tests; a service
test against an in-process fixture server (list, call, error result,
timeout, disconnect withdrawing tools); the chat catalog; Web build and the
suites for the panel; deploy and the smoke: a stdio and an HTTP server
listed, a call approved once through a chat answer, disable and delete.

Affected surfaces: `crates/core/Cargo.toml`, `migrations/postgres/0014_*`,
`infra/mcp/`, `infra/database/postgres_workbench/mcp.rs`,
`domain/stardust/mcp.rs`, `service/stardust/mcp.rs`,
`runtime/{mcp_tools.rs,stardust_tools.rs,settings/mcp.rs}`,
`interface/registry.rs`, `service/agent/tool_schema.rs`,
`ops/stardust_workbench.rs`, `crates/tauri/src/main.rs`; Web command bus,
types and the new panel; `BACKEND_PROTOCOL.md`, `CAPABILITY_INVENTORY.md`.

Path/OS compatibility check: stdio commands go through the platform helper
(PATH lookup, job object or process group); paths stay as entered.

Startup sync plan: deploy after each commit's verification.

Rollback/follow-up risks: stdio servers run with host privileges (each call
needs an approval or a grant); reqwest 0.13 is built beside 0.12 for rmcp;
arguments are stored as entered, so secrets belong in environment entries.

Result, first commit (backend, 2026-10-06):

- Changed: as designed. rmcp connects with discovery first and falls back
  to `initialize`. A stdio server's environment is cleared to a short list
  of system variables plus its named ones, so `.env` keys never reach a
  server by default. The validator gains an up-front schema check.
- Problems: none; the stdio and HTTP fixtures worked on the first smoke.
- Verified: 711 `elaina-core` tests (new: definitions, repository, schema
  check, receipts, environment isolation, an in-process fixture session,
  the service registering, renaming, timing out, disabling, refreshing and
  deleting); deploy; the smoke (`ok: true`, `mcp_servers`: this executable
  as a stdio server, a loopback HTTP server with a bearer token, a wrong
  token refused, a tool approved once in a chat answer, disable and delete),
  with no fixture process left afterwards.
- Startup sync result: deployed.
- Commit: `feat(workbench): connect MCP servers as a tool source`.

Result, second commit (Web, 2026-10-06):

- Changed: the global settings page gains an MCP section (add, edit stdio
  or HTTP with environment references, enable, reconnect, delete; status,
  tool count, skipped tools and errors, read again while connecting);
  assistant settings group tools under plugins and each MCP server and
  explain a chosen tool that is unavailable. The fixture server moved from
  `ops` to `infra::mcp::fixture`.
- Problems: the first commit kept the fixture in `ops`, which a service
  test imported; the core-boundary gate (run by the Web build, which that
  commit skipped) rejected it, so the first commit's tree fails that gate.
- Verified: 711 `elaina-core` tests; chat protocol check (MCP payloads);
  workbench suite (the MCP flow), chat (48 checks, MCP grouping),
  resources, agent, drawing, code, Lumos UI and provider setup suites; Web
  build with all gates; deploy; the smoke (`ok: true`, `mcp_servers`).
- Startup sync result: deployed.
- Commit: `feat(workbench): manage MCP servers in the Workbench settings`.

### 0.5 Step 5: Tools For One Turn

Status: complete (2026-10-07).

Scope: the composer chooses which of the topic's tools the next answer may
call, web search included; regenerating an answer keeps that turn's choice.
Built-in, plugin and MCP tools already reach assistant settings (steps 2–4).

Baseline: every answer of a chat topic offers all the topic's tools that
its assistant still allows; there is no per-turn choice, and exchanges do
not record one.

Design:

- `stardust_chat_send` takes optional `tools`: capability ids from the
  topic's tools, each once. Absent offers all of them; an empty list asks
  for an answer without tools. Translations refuse a choice.
- The exchange stores the choice (migration 0015, `tool_choice` on input
  rows, null when absent) and exposes it as `tools`; a regeneration offers
  the stored choice, still narrowed to what the assistant allows.
- The composer shows the topic's tools as chips above the input, all on by
  default; turning one off applies to the following sends of that topic
  until it is turned on again or the view reloads. Web search is one of the
  chips.

Verification: service tests (a narrowed send offers only the chosen tools,
an empty choice offers none, regeneration repeats the choice, a tool
outside the topic and a translation choice are refused); repository round
trip; the chat protocol check for the payload; the chat suite for the chips
and the payload; Web build; deploy and the smoke.

Affected surfaces: `migrations/postgres/0015_*`,
`postgres_workbench/chat.rs`, `domain/stardust/workbench.rs`,
`service/stardust/workbench/chat.rs`, `runtime/settings/workbench.rs`;
Web chat types, command bus, hook and composer; the chat suite and protocol
check; `BACKEND_PROTOCOL.md`.

Path/OS compatibility check: none.

Startup sync plan: deploy after verification.

Rollback/follow-up risks: an older executable ignores a stored choice, and
its importer refuses a JSON export whose inputs carry `tools`; the chip
state is not saved across reloads.

Result (2026-10-07):

- Changed: as designed. A choice is checked against the topic's tools when
  the answer is admitted, so a bad choice stores nothing. The view checks
  that the acknowledged exchange carries the choice it sent.
- Problems: none.
- Verified: 712 `elaina-core` tests (new: a narrowed turn, its
  regeneration, an empty choice, refused choices); chat protocol check
  (an empty choice passes through); chat suite (49 checks: chips, the sent
  choice, all on sending none); workbench, resources, agent and Lumos UI
  suites; Web build; deploy; the smoke (`ok: true`); the live database at
  0015.
- Startup sync result: deployed.
- Commit: `feat(workbench): choose the tools of each chat turn`.

### 0.5 Step 6: Agent Merge

Status: complete (2026-10-07).

Scope: the Agent workspace's assistants and tasks move into Workbench
assistants and chat topics, and the Agent module, service, JSON store,
tool host, commands, view and suites are retired.

Baseline: the Agent keeps assistants and tasks in
`Data/Runtime/Stardust/agent/state.json` (`elaina.stardust.agent.v1`);
tasks chain through `parentId`, keep a frozen history, and record tool
calls. Chat now does everything the Agent did: built-in, plugin and MCP
tools, approvals, per-turn choices. The live installation's Agent
directory holds no state file.

Design:

- First commit, the importer (`postgres_workbench/agent_import.rs`), not
  yet called: each Agent assistant becomes a Workbench assistant
  `agent-<id>` (its route as the default model, prompt, context limit,
  tools, search route, iterations as tool calls), archived when the
  catalog is full; each root task (no parent, or a deleted one) starts a
  topic whose exchanges follow the task tree, with each task's prompt,
  answer, status and tool calls as tool rows. A task whose parent was
  deleted brings its frozen history as earlier exchanges. Statuses map to
  chat statuses (budget exhausted completes; needs input, pending approval
  and unknown outcome fail with their reason; active tasks become
  interrupted). Assistants and topics already imported are skipped; the
  file is renamed to `state.json.imported` once everything is stored.
- Second commit, the retirement: the store's attach step runs the import;
  the Agent service, store, commands (`stardust_agent_*`), its tool-host
  half, the `workbench.agent` defaults (still read, no longer written),
  the Agent view and its suites go; the built-in tool constants move from
  `interface::stardust_agent` to `interface::stardust_tools`. The smoke
  imports a fixture state file instead of running the Agent.

Verification: importer tests (assistant mapping, tree and branches,
history, statuses, tool rows, a full catalog, re-run skipping, rename,
an unsupported file left in place); `cargo check`; all `elaina-core`
tests; Web build with all gates; the remaining suites; deploy and the
smoke.

Affected surfaces: `postgres_workbench/agent_import.rs`,
`runtime/{stardust.rs,stardust_tools.rs,mod.rs,settings/agent.rs}`,
`service/stardust/{agent/,tools.rs}`, `infra/database/json_stardust_agent.rs`,
`interface/{stardust_agent.rs,stardust_tools.rs}`,
`infra/loader/config/workbench.rs`, `ops/{stardust_agent.rs,reliability.rs,
stardust_code.rs}`; Web Agent view, hook, types, state, command bus,
module registry, defaults and suites; `BACKEND_PROTOCOL.md` and the other
docs naming the Agent.

Path/OS compatibility check: the state file path comes from the runtime
root, as before.

Startup sync plan: deploy after the second commit.

Rollback/follow-up risks: an older executable finds no Agent data after the
rename (the file stays as `state.json.imported`); the Agent view's
commands are gone.

Result, first commit (importer, 2026-10-07):

- Changed: as designed; the importer reads the Agent file with its own
  minimal types, so it outlives the Agent code.
- Problems: none.
- Verified: importer tests (assistant mapping with a clamped call limit
  and a dropped web search without a route, the task tree with its newest
  branch shown, a failed sibling, tool rows, a deleted parent's history,
  an interrupted run, re-run skipping, rename, a full catalog, a foreign
  file left in place).
- Startup sync result: not deployed (the importer is not called yet).
- Commit: `feat(workbench): import Agent assistants and tasks into chat`.

Result, second commit (retirement, 2026-10-07):

- Changed: as designed. The tool host serves chat only (bindings hold the
  chat call, `attach_stardust_tool_host`); `interface::stardust_tools`
  holds the built-in ids; settings files with `workbench.agent` still
  load and drop it; the Web keeps unknown `workbench` keys, so an old
  `agent` entry survives a settings save until the backend drops it. The
  World snapshot helper moved to the code smoke; the retirement check now
  guards the removed Agent files, symbols and commands.
- Problems: the platform check and the workbench suite counted nine
  workshop tools; both now count eight.
- Verified: 699 `elaina-core` tests; Web build with all gates (the
  retirement guard included); chat, workbench, resources, drawing, code,
  Lumos UI and provider setup suites; deploy; the smoke (`ok: true`,
  `stardust_agent_import`: a fixture Agent file imported and renamed).
- Startup sync result: deployed; the live Agent directory had no state
  file, so nothing was imported there.
- Commit: `feat(workbench): retire the Agent workspace into chat`.

### 0.5 Plan: Tools

Status: complete (2026-10-07; planned 2026-10-06, release deferred by the
user).

Baseline (inspected 2026-10-06):

- Workbench chat answers carry text only; the message tree has user and
  assistant rows.
- The separate Agent workspace (`service/stardust/agent`, JSON store
  `json_stardust_agent.rs`) runs tasks through
  `AgentRuntime::run_explicit_streaming`. Its six read-only tools (time,
  sources, read source, knowledge search, read webpage, web search) are
  registry capabilities executed by `runtime/stardust_agent_tools.rs`
  (`runtime/stardust_tools.rs` since 0.5 step 2)
  through `dispatch_scoped_capability` under an `agent.stardust.<assistant>`
  principal, so `SecurityGuard`, grants and `security_audit_log` apply.
- Approval exists only as persistent `security_grants`; Node plugin
  capabilities (`agent-tool-sdk`, sidecar) are forced dangerous and
  grant-gated. There is no single-use approval.
- Web search: `service/agent/web_search.rs::configured_web_search` and the
  assistant search route through `deepseek_search`.
- No MCP client; `rmcp` 3.5 is current.

Steps (each: plan record, verify, update the record, commit; deploy and the
reliability smoke after every step that changes the app):

1. **Tool rows.** The message tree gains tool-call rows under an answer
   (name, arguments, result, status, timing); repository, protocol and a
   read-only rendering in the branch view. Nothing executes yet.
2. **Built-in tools in chat.** The six Stardust tools become Workbench chat
   tools under the assistant's principal; assistants gain a tool allow-list,
   a search route and an iteration limit; the answer worker runs the
   explicit agent loop, persisting each call as a tool row and streaming its
   progress. Read-only tools need no approval.
3. **Approvals.** A grant-gated tool pauses its answer with a pending tool
   row; the user allows it once (a single-use approval bound to that call),
   always (a grant for the assistant's principal) or denies it; every
   decision is audited. Resolves D2 (TypeScript plugins stay a governed
   tool source beside MCP unless the step finds a reason otherwise).
4. **MCP client.** `rmcp` over stdio and streamable HTTP; a PostgreSQL
   server registry with enable/disable and environment values taken from
   `.env` references, never stored secrets; a platform helper launches,
   configures and terminates stdio servers and reports `supported` /
   `degraded` / `unsupported`; listed tools register as grant-gated
   capabilities.
5. **Tool selection.** Assistant settings add MCP servers as a tool source
   (built-in and plugin tools arrive in steps 2 and 3, with approval
   controls); the composer toggles web search for the next turn.
6. **Agent merge.** Agent assistants and tasks migrate into Workbench
   assistants and topics with tool rows; the Agent module, service, JSON
   store, tool host and suite are retired.
7. **Acceptance.** A fixture MCP server in the suites and the smoke; the
   protocol and reference docs; a pass over every 0.5 bullet.

Verification: `cargo check --workspace --tests`; focused `elaina-core`
tests; Web build with all gates; the Workbench suites (chat grows tool
scenarios; the agent suite is folded in at step 6); deploy; the reliability
smoke extended per step.

Rollback/follow-up risks: tool execution reaches the network, files and
child processes, so every call stays behind the capability registry, the
assistant's allow-list and the security guard; migrations only add tables,
columns or rows until step 6 retires the Agent store after its import.

### 0.5 Step 7: Acceptance

Status: complete (2026-10-07).

Scope: a pass over every 0.5 bullet with current evidence, and the docs
that still describe the Workbench before 0.4 and 0.5.

Baseline: steps 1–6 are complete. The roadmap's status line and
`STATUS.md` "Now And Next" still describe 0.3 as done and 0.4 as next; the
known-risk note counts 13 headless-Edge scripts (now 10). Web suites mock
the backend, so the fixture MCP server runs in the core tests (in process)
and in the smoke (stdio and HTTP), while the suites cover the MCP commands
and views against their mocks.

Design:

- Re-run the whole verification once on the final tree: `cargo check
  --workspace --tests`, all `elaina-core` tests, the Web build with all
  gates, every Workbench suite, `check:lumos-ui`, knip against its
  baseline, deploy, the smoke and the live migration level.
- Record each 0.5 bullet with its evidence or the decision that replaced
  it: web search uses the DeepSeek search path that `configured_web_search`
  takes by default, with an explicit per-assistant route; the env-selected
  Brave backend stays with Lumos, and other search engines can be added as
  MCP servers.
- Update the roadmap status line and `STATUS.md` (done on main: 0.3–0.5,
  releases deferred; next: 0.6 Coding Hub), and the script count.
- No version change: releases stay deferred by the user's choice.

Verification: the commands above; the docs link check.

Affected surfaces: this roadmap, `Docs/STATUS.md`.

Path/OS compatibility check: none.

Startup sync plan: deploy the final tree before the smoke.

Rollback/follow-up risks: none beyond those recorded by steps 1–6.

Result (2026-10-07):

- MCP client: stdio and streamable HTTP through rmcp, PostgreSQL
  definitions with enable/disable, `.env` references only, listed tools with
  skipped ones explained; assistants choose built-in, plugin and per-server
  MCP tools (step 4 tests, workbench suite, smoke `mcp_servers`).
- Tool loop: tool rows in the tree, failed calls fed back, usage summed;
  approvals (once, always, deny) through admission and the audit log
  (steps 1–3 tests, chat suite, smoke `built_in_tool_call`,
  `tool_approvals_and_grants`); per-turn choice (step 5).
- Web search: the built-in tool takes the DeepSeek search path that
  `configured_web_search` uses by default, with an explicit route per
  assistant; Brave stays with Lumos; other engines can be MCP servers.
- Agent merged and retired (smoke `stardust_agent_import`, retirement
  guard); D2 decided; the platform helper and server health as planned.
- Gaps: a waiting call does not survive a restart; only fixture MCP
  servers are tested automatically, real ones are for the user to try; the
  Web suites test MCP against mocks.
- Changed here: the chat loop requires a stored row before each call and
  logs its request and call counts, so the non-test build is warning-free;
  two file-local MCP types are no longer exported; status docs updated.
- Problems: the first smoke hit the known DeepSeek harness `initialize`
  timeout; the rerun passed.
- Verified: `cargo check --workspace --tests`; 699 `elaina-core` tests;
  Web build with all gates; chat (49 checks), workbench, resources,
  drawing, code, Lumos UI and provider setup suites; knip (no 0.5
  findings); deploy; the smoke (`ok: true`); the live database at 0015.
- Startup sync result: deployed.
- Commit: `chore(workbench): accept 0.5 tools`.

### 0.6 Step 1: Hub Storage

Status: complete (2026-10-07).

Scope: hub domain types, migration 0016 and the repository. No service,
protocol or UI; nothing writes these tables until step 4.

Design:

- `domain/stardust/hub.rs`: task, run, run event and inbox types, bounds,
  validation and the two state machines.
  - Task: title (≤ 200 characters), goal (≤ 32,000), source repository
    path, base branch, up to 8 acceptance command lines, and `closed`
    (`done` with the merged run and commit, or `discarded`). Its status is
    derived, never stored: closed → `done`/`discarded`; no run or a queued
    run → `queued`; starting or running → `running`; waiting →
    `needs_input`; settled → `review`; failed → `failed`; cancelled or
    interrupted → `stopped`. `stopped` is new: a stopped run can be resumed
    or rerun, which `failed` would hide.
  - Run: attempt number, plugin id, optional run it resumes, status
    (queued → starting → running ⇄ waiting → settled; settled → running for
    a follow-up turn; any active status → failed, cancelled or interrupted),
    worktree, native session, process generation, current turn, result
    (worker summary, diff statistics, acceptance outputs), error and the
    log size.
  - Run events, the bounded transcript: prompt, text, tool start, tool end,
    inbox reference, settled, error, exit and one `truncated` marker. Text
    deltas extend the turn's last text row up to 64 KiB; tool input and
    output are clipped to 16 KiB; a run's log stops at 4 MiB except for the
    marker and terminal events.
  - Inbox item: run, turn, process generation, native request id, kind
    (permission or question), title, detail, options; status pending,
    answered, expired or delivery failed.
- Migration `0016_workbench_hub.sql`: `workbench_hub_tasks`, `_runs` (one
  active run per task by a partial unique index; attempts unique per
  task), `_run_events` (keyed by run and sequence) and `_inbox` (unique per
  run, generation and request).
- `postgres_workbench/hub.rs`: create, read, list (with each task's latest
  run) and close tasks, delete closed tasks; create runs and apply checked
  transitions with revisions; append and page run events; open, answer and
  settle inbox items; `recover_hub` (active runs become interrupted,
  pending items expire, nothing is replayed).
- An answer is accepted only while the item is pending at the expected
  revision, its run is active with the same process generation and current
  turn, and the option is one the item offered.

Verification: domain unit tests (both state machines, derived status,
bounds and clipping); repository tests on isolated schemas (task and run
lifecycle, one active run, attempts, coalescing, the log cap, paging,
answers and every stale-answer case, recovery); `cargo check --workspace
--tests`; all `elaina-core` tests; deploy, so the live database reaches
0016; the smoke.

Affected surfaces: `domain/stardust/hub.rs`, migration 0016,
`infra/database/postgres.rs` (migration list), `postgres_workbench/hub.rs`.

Path/OS compatibility check: repository paths are stored as strings;
checking them on disk belongs to step 4's platform helper.

Startup sync plan: deploy after verification; the app applies 0016 on
start.

Rollback/follow-up risks: the tables stay empty until step 4; restart
recovery is wired with the hub service there.

Result (2026-10-07):

- Added `domain/stardust/hub.rs`, migration `0016_workbench_hub.sql` and
  `postgres_workbench/hub.rs` as designed; runs change through
  `update_hub_run` (row lock, optional expected revision, domain check).
- Refined while implementing: the task column is `merged` (`MERGE` is an
  SQL keyword); runs carry a `truncated` flag, and once it is set only
  prompts and terminal events are added (the cap test caught small events
  still landing after the marker); prompts are always kept; leaving
  `waiting` for any status expires the run's pending items; recovery also
  clears the process generation of settled runs.
- Problems: a serde tag clash renamed the inbox event field to
  `itemKind`.
- Verified: 10 new tests (6 domain, 4 repository on isolated schemas);
  `cargo check --workspace --tests` (no new warnings; the non-test build
  stays warning-free); 709 `elaina-core` tests; deploy; the smoke
  (`ok: true`); the live database at 0016.
- Startup sync result: deployed.
- Commit: `feat(workbench): store Coding Hub tasks and runs`.

### 0.6 Step 2: Worker Port And Adapters

Status: complete (2026-10-07).

Scope: the worker port, the Pi RPC and ACP adapters behind it, an ACP
fixture agent, and the Code workspace moved onto the adapters. No hub
service, protocol or UI change.

Baseline: `infra/stardust_code/driver.rs` (1,120 lines) holds both
protocols in one connection that emits the Code workspace's events
(proposal, attempt, receipt, permission). Its bounds are the workspace's
own (64 tools and 128 KiB of text per turn, one-shot ACP permissions only).
One ACP prompt turn spans an agent's whole tool loop, so those bounds would
stop real Claude Code or Codex runs.

Design:

- `interface/hub_worker.rs`: `WorkerLaunch` (protocol with its setup — Pi:
  expected provider and model, the directory its session file must stay
  in; ACP: an optional model option value — plus the prepared command,
  secrets to redact, workspace, resume id, reasoning level, turn timeout),
  `WorkerSession` (identity, prompt, cancel, answer permission, close),
  `WorkerPort::open`, and normalized `WorkerEvent`s with their turn: text,
  tool start (a call the worker announced, with its input; it may still
  await permission), tool end (succeeded, failed, not executed), permission
  request, configuration options, exit. `prompt` returns the settled turn
  (completed, failed, cancelled); an acknowledgement is never completion.
  The observer can stop the process by failing.
- `infra/hub_worker/`: `process.rs` and `paths.rs` move here unchanged;
  `connection.rs` keeps the shared turn state, text batching, redaction and
  observer ordering; `pi_rpc.rs` (with the Pi permission extension it
  relies on) and `acp.rs` hold each protocol. Adapter bounds protect memory
  only: 4,096 calls and pending permissions per turn, 4 MiB of retained
  message text; size limits belong to each consumer.
- ACP: every permission option kind is passed on; resume uses
  `session/resume` or `session/load`, whichever the agent advertises; a
  model option is selected only when the launch names one.
- `infra/hub_worker/fixture.rs`: a deterministic ACP v1 agent (text, a
  tool call behind a permission request that writes a file in the session
  directory when allowed, a held turn for cancellation, an exit) served on
  standard input and output by the debug-only `--acp-fixture-agent` flag.
- The Code workspace: `driver.rs` becomes a mapper from a `WorkerSession`
  to `CodeHarnessConnection` (tool start → proposal and attempt, so its
  authorization still runs before any permission answer; permission
  options filtered to one-shot kinds; the old service keeps its own size
  limits); `configuration.rs` produces a `WorkerLaunch`. The installer and
  Git Bash discovery move in step 3 when manifests generalize them, the
  worktree helper in step 4 for per-run worktrees.

Verification: adapter tests over real stdio with the Node ACP fixture
(permission flow and answer checks, cancellation fences, observer failure
stopping the process before any reply, exit codes, split-credential
redaction); fixture unit tests; a mapper test with the old event shape; the
remaining Code tests; `cargo check --workspace --tests`; all `elaina-core`
tests; deploy; the smoke with a new `hub_worker` part (this executable as
the fixture agent through the port: allowed and denied permission, file
written, cancel, close) and the existing real Pi run through the mapper.

Affected surfaces: `interface/hub_worker.rs`, `infra/hub_worker/`,
`infra/stardust_code/{mod,driver,configuration,acceptance,tests}.rs`,
`ops/stardust_hub_worker.rs`, `ops/reliability.rs`, the Tauri flag.

Path/OS compatibility check: process launch, tree termination and path
conversion keep their existing Windows and Unix implementations; the
fixture agent is this executable, so the smoke needs no Node.

Startup sync plan: deploy after verification.

Rollback/follow-up risks: the Code workspace now depends on the new
adapters; its real Pi and DeepSeek Harness runs in the smoke cover that
path until step 5 deletes it.

Result (2026-10-07):

- Added `interface/hub_worker.rs` and `infra/hub_worker/` (`connection`,
  `pi_rpc`, `acp`, `fixture`, test support) as designed; `process.rs` and
  `paths.rs` moved there; `driver.rs` is the mapper; `configuration.rs`
  returns a `WorkerLaunch`; the custom ACP probe uses `acp_initialize`.
- No adapter emits a question yet (Pi's own extensions are disabled; ACP
  v1 has no question request); the inbox keeps the question kind.
- Fixed while testing: a later update to a started ACP call would have
  stopped the session; the Node fixture cannot load from `\\?\` paths, so
  the tests use plain temporary paths. `ops/mod.rs` now gates
  `stardust_agent_import` and `stardust_mcp` to debug builds (ungated since
  0.5, they use debug-only modules) and drops a stray attribute.
- Problems: the first smoke hit the known DeepSeek Harness `initialize`
  timeout; the rerun passed.
- Verified: 37 worker and Code infra tests (7 adapter, 1 fixture, 5
  mapper); the core boundary gate; `cargo check --workspace --tests` (no
  new warnings; the non-test build stays warning-free); 717 `elaina-core`
  tests; deploy; the smoke (`ok: true`; `hub_worker` allowed, denied,
  cancelled and resumed turns; real Pi RPC and DeepSeek Harness runs
  through the mapper).
- Startup sync result: deployed.
- Commit: `feat(workbench): add the coding worker port and adapters`.

### 0.6 Step 3: Worker Plugins

Status: complete (2026-10-07).

Scope: worker manifests, the four presets, custom ACP plugins, plugin state
in PostgreSQL, detection, managed installs, both login modes and the preset
check. No hub service, protocol or UI (steps 4 and 5).

Layering (the concrete conflict the plan asked about): `service` may not
import `plugin`, and the hub service needs manifests. The worker section is
therefore an `interface` type, `WorkerManifest`, which `PluginManifest`
embeds as an optional `worker` field and validates; presets are files in
`PluginManifest` format that `infra` reads. One schema, no second system.
`scan_plugins` skips manifests with a worker section: the hub owns them.

Design:

- `WorkerManifest`: protocol; arguments; a program source — a pinned npm
  install (package, version, integrity, entry, accepted Node versions), a
  command found on `PATH` with its tested version range, or (custom only)
  an absolute executable; login modes; features (resume, model choice,
  reasoning); settings the UI renders, limited to `model` and `reasoning`.
- Presets (D3): Pi 1.0.0 (already verified by the smoke), Claude Code
  through `claude-agent-acp` 0.86.0, Codex through `codex-acp` 2.1.1, Gemini
  CLI 0.62.0 (`gemini --acp`). Provider login is declared only where the
  agent documents it: Pi (its models file) and Claude Code
  (`ANTHROPIC_API_KEY`, `ANTHROPIC_BASE_URL`, `ANTHROPIC_MODEL`). Codex has
  no documented model variable and Gemini CLI needs its own settings file
  for key auth, so both start with their own login only.
- Own login passes the user's home and configuration directories and no
  credential variables; provider login uses an owned home with the
  selected Workbench provider in the declared variables. Custom plugins are
  ACP executables with the old custom rules (absolute path, no shell, no
  credential arguments, ordinary variable names).
- Storage: migration 0017 `workbench_hub_worker_plugins` (preset rows hold
  state only; custom rows also hold name and manifest; enabled, login,
  settings, installation and last probe). Domain types and repository in
  the hub modules.
- `infra/hub_worker`: the installer moves here and takes a pin (the Code
  workspace passes its own pins until step 5); detection resolves a managed
  install, a `PATH` command or a custom executable and reports
  `supported`, `degraded` (untested version or custom) or `unsupported`;
  launch preparation turns manifest, login and settings into a
  `WorkerLaunch`. The Windows Git Bash probe and the Git environment helper
  it needs move here too; worktrees still move in step 4.
- The preset check (`--hub-worker-preset-check`, debug only): install each
  pin into the runtime root's `Plugins/HubWorkers`, detect it, then
  handshake (ACP `initialize`; Pi `get_state` against an unreachable
  loopback provider) without model calls. It downloads about 800 MB
  unpacked (Codex's Windows binary alone is 450 MB), so it runs only with
  the user's explicit permission.

Commits: (a) manifests, presets and storage; (b) installer, detection and
launch preparation; (c) the preset check and its recorded run.

Verification: manifest and preset validation tests; repository tests on
isolated schemas; detection tests (fake `PATH` commands, version ranges,
managed installs from fixtures); launch tests for both login modes and
both protocols; the remaining Code tests; `cargo check --workspace
--tests`; all `elaina-core` tests; deploy; the smoke; the preset check.

Affected surfaces: `interface/hub_worker.rs`, `plugin/{manifest,runtime}.rs`,
`domain/stardust/hub.rs`, migration 0017, `postgres_workbench/`,
`infra/hub_worker/`, `infra/stardust_code/{installer,configuration}.rs`,
`ops/`, the Tauri flag.

Path/OS compatibility check: `PATH` detection follows the existing
Windows suffix rules (`.exe`, `.cmd`); Windows npm shims run through the
standard library's batch handling; Git Bash stays Windows only.

Startup sync plan: deploy after (a) and (b); (c) changes no app behavior.

Rollback/follow-up risks: the presets' provider and resume behavior is
unexercised until real runs in step 4 and daily use; pins change only with
a recorded preset check.

Progress:

- (a) done 2026-10-07, `feat(workbench): add worker plugin manifests and
  presets`: interface manifest types, the `worker` field and scan skip,
  four preset files, domain choice and state types, migration 0017 and
  `postgres_workbench/hub_workers.rs`. Refined: features such as resume
  come from the handshake (ACP advertises them), not manifest claims; the
  manifest declares only its settings. Verified: 724 `elaina-core` tests
  (new: manifest, preset, choice and repository tests); deploy; the smoke;
  the live database at 0017.
- (b) done 2026-10-07, `feat(workbench): install, detect and launch worker
  plugins`: the installer moved to `infra/hub_worker` and takes a pin
  (Node versions checked per pin); `detect` resolves a managed install, a
  `PATH` command (version from its npm package or version arguments) or a
  custom executable; `launch` builds both login modes (own: home and
  configuration directories only; provider: owned home, declared
  variables, Pi's models file); `platform` holds the Git environment,
  managed `PATH` and Git Bash probe. The Code workspace writes Pi's home
  through the same helpers. Verified: 732 `elaina-core` tests (new:
  installer, detection, launch); both builds warning-free; deploy; the
  smoke with real Pi runs.
- (c) command done 2026-10-07, `feat(workbench): add the worker preset
  check`: `ops/hub_worker_presets.rs` behind `--hub-worker-preset-check
  [id ...]`; the ACP handshake now reports what the agent advertises
  (resume, load, close, login methods). Verified: 733 `elaina-core` tests;
  both builds warning-free; deploy; the smoke. The run itself waits for the
  user's permission to download the packages.

Result (2026-10-07):

- The user approved the download; `--hub-worker-preset-check` passed for
  all four pins (installed, detected as managed and `supported`,
  handshake complete, no model call): Pi 1.0.0 (state and session file,
  99 s); Claude Code adapter 0.86.0 (resume, load, close; no login methods
  advertised, 174 s); Codex adapter 2.1.1 (resume, load, close; `api-key`,
  `chat-gpt`, 152 s); Gemini CLI 0.62.0 (load only; `oauth-personal`,
  `gemini-api-key`, `vertex-ai`, `gateway`, 116 s).
- The installs stay in `E:\Elaina\Plugins\HubWorkers` (about 1.3 GB with
  each plugin's npm cache) so the hub needs no second download.
- Follow-ups for step 4: managed paths join `Plugins/HubWorkers` with a
  forward slash (Windows accepts it, but stored paths should use one
  separator); a waiting Gemini resume uses `session/load`.
- Startup sync result: deployed with (c).

### 0.6 Step 4: Hub Service And Protocol

Status: complete (2026-10-07).

Scope: the hub service over steps 1–3 and its settings protocol. No UI
(step 5); the Code workspace still runs beside it.

Design:

- Git (`infra/hub_worker/worktree.rs`, moved from the Code workspace with
  its area and branch prefix as parameters; the workspace keeps thin
  wrappers): one worktree per run under `Data/Runtime/Stardust/hub/worktrees`
  on branch `stardust/hub/<run>`; a resumed run continues in the worktree
  it resumes. A snapshot writes the worktree (committed, uncommitted and
  untracked files, honoring `.gitignore`) through a temporary index into a
  commit object without touching the worker's index or branch, and yields
  the diff statistics against the base commit.
- Merge, only on the user's action: `git merge-tree` combines the base
  branch tip with the snapshot in memory; conflicts are reported with their
  files and nothing changes; otherwise one squash commit (the task title,
  authored with the user's Git identity) lands on the base branch. If the
  branch is checked out, that checkout fast-forwards with `git merge
  --ff-only`, which refuses rather than overwrite local changes; otherwise
  the ref moves by compare-and-swap. Nothing is stashed or reset; hooks
  stay disabled. Done or discarded tasks remove their worktrees and branches.
- Runs: a run waits `queued` until a slot frees (`workbench.hub.
  maxParallelRuns`, default 2); launching resolves the plugin's program,
  login and settings into a launch (Pi on Windows gets the Git Bash probe),
  records the process generation and sends the goal. Worker events become
  transcript events; permission requests become inbox items bound to the
  process and turn; answers reach the live session or are marked
  undelivered; an exit fails the run. A settled run keeps its process for
  follow-up turns (interactive mode) and resumes its native session once
  the process is gone; after each settled turn the hub records the
  worker's closing text, the snapshot's diff and the acceptance commands'
  output (run in the worktree through the platform shell, bounded output,
  `workbench.hub.turnTimeoutMinutes` per turn). Cancel stops the turn and
  the process. Startup runs `recover_hub`.
- Plugins: presets and custom plugins merged with their stored state; save
  a choice (checked against the manifest), install or remove a pin, probe
  (detection, plus an ACP `initialize` that records resume support).
- Protocol: read scopes `stardust_hub_tasks`, `stardust_hub_task`,
  `stardust_hub_run_events`, `stardust_hub_inbox`, `stardust_hub_workers`;
  `stardust_hub_*` actions for tasks, runs, answers, checks, merge, discard
  and plugins; workspace events `hub_task`, `hub_run`, `hub_run_event`,
  `hub_inbox`, `hub_worker`. Plugin choices, installs, run starts, answers
  and merges are audited in the settings layer, as tool decisions are.
  `BACKEND_PROTOCOL.md` records them; the Web settings type carries
  `workbench.hub`.

Commits: (a) worktree, snapshot, merge and acceptance helpers; (b) the
hub service; (c) protocol, composition, recovery and the smoke.

Verification: Git tests on temporary repositories (prepare, snapshot of
uncommitted and untracked work, clean merge into a checked-out and a
not-checked-out branch, conflict, refusal over conflicting local edits,
removal); service tests with an in-process fake worker port (queue limit,
events, inbox answers and stale answers, cancel, follow-up, resume after
exit, settle results, merge and discard, recovery); `cargo check
--workspace --tests`; all `elaina-core` tests; Web build; deploy; the smoke
with two parallel fixture workers on a temporary repository (allowed edit,
denied edit, merge, conflict, discard).

Affected surfaces: `infra/hub_worker/{worktree,platform}.rs`,
`infra/stardust_code/worktree.rs`, `domain/stardust/hub.rs`,
`postgres_workbench/hub.rs`, `service/stardust/hub/`, `runtime/`,
`infra/loader/config/workbench.rs`, `Web/src/Service/tts.ts`, `ops/`,
`Docs/reference/BACKEND_PROTOCOL.md`.

Path/OS compatibility check: acceptance commands run through `cmd /d /s
/c` on Windows and `/bin/sh -c` elsewhere; worktree and managed paths join
one component at a time; Git Bash stays Windows only.

Startup sync plan: deploy after (a), (b) and (c).

Rollback/follow-up risks: merging writes to the user's repository; the
design above never discards local changes, and the smoke proves it on a
temporary repository only.

Progress:

- (a) done 2026-10-07, `feat(workbench): add hub worktrees, snapshots and
  merges`: `infra/hub_worker/worktree.rs` (moved; areas choose isolated or
  user Git configuration, hooks always off), snapshot, squash merge,
  removal and the user's Git identity; `platform` gains the shared
  environments and the bounded shell runner. Refined: hub areas use the
  user's Git configuration so line endings, filters (such as LFS) and
  identity behave as in the user's own Git; the Code workspace keeps its
  isolated one. Verified: 739 `elaina-core` tests (new: prepare, snapshot,
  merge into checked-out and other branches, conflict, refusal over local
  edits, removal, shell runner); both builds warning-free; deploy; the
  smoke (first run hit the known DeepSeek Harness timeout, rerun passed).
- (b) done 2026-10-07, `feat(workbench): add the Coding Hub service`:
  `service/stardust/hub/` (plugins, tasks, runs) with the queue, sessions,
  transcript (text streams as `hub_run_text` deltas), inbox, checks,
  follow-ups, resume, merge and discard; `workbench.hub` config
  (`maxParallelRuns` 2, `turnTimeoutMinutes` 60); domain `denied` outcome
  and looser checks for worker-chosen ids (a Pi session id is a path);
  repository lookups by status and inbox item. Follow-up turns start at
  once and do not wait for a queue slot. Verified: 745 `elaina-core` tests
  (new: six service tests over a fake port, real Git and PostgreSQL,
  stable over three runs); both builds warning-free; deploy; the smoke.

Result (2026-10-07):

- (c) `feat(workbench): expose the Coding Hub over settings`: the hub is
  composed with Workbench storage (recovery at startup);
  `runtime/settings/hub.rs` serves 5 scopes and 15 actions and writes six
  audit kinds; `BACKEND_PROTOCOL.md` 12.5 records scopes, actions, events
  and rules; the Web settings type carries `workbench.hub`; the smoke part
  `stardust_hub` drives this executable as a custom ACP plugin: two
  parallel runs (allowed and denied edit), merge, nothing to merge,
  conflict (`tracked.txt`) and two discards, with no hub branch left.
- Problems: the Linux compatibility gate still named
  `infra/stardust_code/process.rs`, moved in step 2; deploys since then
  skipped the Web build (no Web change), so the gate first ran now. It now
  checks `infra/hub_worker/process.rs` and the new shell runner.
- Verified: `cargo check --workspace --tests`; 745 `elaina-core` tests;
  Web build with all gates; deploy; the smoke (`ok: true`, first run).
- Startup sync result: deployed; the live app composes the hub at start.
- Follow-up `chore: ignore managed worker installations`: the root
  `.gitignore` now ignores `Plugins/HubWorkers/` (the preset check's 1.3 GB)
  and `Plugins/StardustCoding/`.
- Commits: `feat(workbench): add hub worktrees, snapshots and merges`,
  `feat(workbench): add the Coding Hub service`, `feat(workbench): expose
  the Coding Hub over settings`.

### 0.6 Step 5: Hub View

Status: done (2026-10-07).

Scope: the Hub view replaces the Code workspace in 魔女工坊, then the Code
workspace is deleted, DeepSeek Harness included.

Design:

- Web: `stardustHubTypes.ts` (types, labels, the `hub_*` event parser),
  `useStardustHub.ts` (tasks, the selected task with its runs, transcript
  and inbox, the plugins and model options; live updates from events, text
  deltas appended to their transcript row), `StardustHubWorkspace.tsx`
  (task list with status and answers waiting; a new-task form that creates
  the task and starts its first run; task detail: attempts, transcript,
  inbox answers, result with diff and acceptance output, follow-up
  composer, stop, recheck, merge into the base branch with the conflict
  report, resume or rerun, discard and delete with confirmation) and
  `StardustHubWorkers.tsx` (presets and custom plugins: health, version and
  source; install, remove, probe; enable; login mode with a Workbench model
  route for provider logins; settings; the custom ACP form). Module `hub`
  (编码中枢) replaces `code`; Global settings gain the hub section (parallel
  runs, turn timeout) in place of the Code defaults.
- Backend deletion: `service/stardust/code`, `json_stardust_code.rs`,
  `interface/stardust_code.rs`, `infra/stardust_code` (DeepSeek Harness and
  the old pins), `runtime/settings/code.rs`, `runtime/stardust_code_host.rs`
  (`capability.stardust_code_execute`), `ops/stardust_code.rs` and the
  smoke's fixture root variable; `workbench.code` is accepted and never
  kept, like the retired Agent defaults; the retirement guard grows; the
  protocol and capability references drop the Code entries. The live Code
  store directory is empty and stays for the user to delete.

Commits: (a) the Web view, client, suites and registry, with the Web Code
files deleted; (b) the backend Code workspace deleted.

Verification: Web build with all gates; the rendered `check:stardust-hub`
suite against a fixture backend (create and start, answer, settled result
with acceptance output, follow-up, conflict report then merge, discard,
plugins: enable, provider route, install, probe, custom plugin); the
protocol check of the client payloads; the workbench and platform suites;
knip; `cargo check --workspace --tests`; all `elaina-core` tests; deploy;
the smoke. The layout is for the user to judge.

Affected surfaces: `Web/src/{Service,UI}/` hub and Code files,
`moduleRegistry.tsx`, `StardustGlobalSettings.tsx`, `tts.ts`,
`commandBus.ts`, `Web/scripts/`, `Web/package.json`; the Rust Code modules
above, `runtime/`, `ops/`, `infra/loader/config/workbench.rs`; reference
docs.

Path/OS compatibility check: none beyond step 4.

Startup sync plan: deploy after (a) and (b).

Rollback/follow-up risks: the Code workspace's sessions are not migrated
(its live store is empty); real agents are exercised only in daily use.

Result (2026-10-07):

- (a) The Hub view, client and suites replace the Web Code files.
  `hub_run_text` carries the row's full UTF-16 length; the view appends a
  delta only when it lines up and rereads otherwise. Task events refresh
  the open task's status at once.
- (b) The backend Code workspace, DeepSeek Harness included, is deleted;
  `workbench.code` is accepted and never written back. Code-only leftovers
  went with it: `scoped_git_environment`, the smoke's `rejected` helper,
  the `Plugins/StardustCoding/` ignore rule and the fixture root variable
  (the smoke timeout is a fixed 60 s again; the run takes 23 s). The
  retirement guard covers the removed files, symbols and gate.
- Verified: Web build with all gates, `check:stardust-hub` (15 checks),
  workbench and chat suites, knip with no hub or Code findings, `cargo
  check --workspace --tests` with a warning-free library, 713 `elaina-core`
  tests (the 32 Code tests left with the module), deploy, smoke `ok`.
- Problems: headless Edge prints no DOM while its update is pending, so
  the rendered suites ran with `ELAINA_TEST_BROWSER` set to the installed
  Chrome (noted in `STATUS.md`).
- Remaining: the empty `Data/Runtime/Stardust/code` directory stays for
  the user to delete; real agents are exercised only in daily use.
- Startup synced after (a) and (b). Commits: `feat(workbench): add the
  Coding Hub view`, `refactor(workbench): remove the Code workspace`.

### 0.6 Step 6: Hub As Tools

Status: done (2026-10-07).

Scope: Workbench chat answers operate the Coding Hub through tools, and a
conductor assistant preset bundles them.

Baseline: chat tools are the six built-in tools (bound to the running
answer, read-only), plugin tools and MCP tools; grant-gated calls wait for
the user (once, always, deny). The hub is reachable only through its
`stardust_hub_*` settings commands. Assistants are created by saving the
catalog; there are no assistant presets.

Design:

- `service/stardust/hub/tools.rs` owns the hub tools: ids, names, model
  descriptions, argument schemas (unknown arguments refused) and
  `HubService::call_tool`, whose results are compact and bounded below the
  64 KiB receipt limit. Reads (no grant, read-only): `hub_list_tasks`,
  `hub_read_task` (runs, results with clipped acceptance output, pending
  requests, the latest run's transcript tail), `hub_read_diff` (the run's
  patch against its base through a temporary index, clipped to 48 KiB),
  `hub_list_plugins`. Effects (`requires_grant`, dangerous, so each call
  waits for the user unless the assistant holds a grant):
  `hub_create_task` (checks the plugin, creates the task and starts its
  first run), `hub_start_run`, `hub_follow_up`, `hub_answer`,
  `hub_cancel_run`, `hub_check_run`, `hub_merge`. Effects that the
  service revision-checks take `expectedRevision`. Discard and delete stay
  user actions in the Hub view.
- The runtime registers them beside the built-in tools when the hub is
  available (`extra.hub`, bound to the running answer like the built-in
  tools); the chat tool catalog lists them with `source: hub`. Calls are
  audited by admission under the assistant's principal.
- `settings_read` scope `stardust_assistant_presets` lists presets whose
  tools are available: the conductor (编码指挥) with a system prompt for
  dispatching, following, reviewing and merging only with the user's
  consent, the hub tools and `maxToolCalls` 16. Assistant settings offer
  「新建编码指挥助手」, which saves a new assistant from the preset with the
  current assistant's models and display.
- Web: the hub tools form their own section in assistant settings; tool
  call cards and approval prompts use catalog names.

Verification: hub service tests for each tool against the fixture agent
in temporary repositories (arguments refused, bounded results, a diff
clipped, a merge through the tool); the chat protocol check for the preset
read; the chat suite for the hub section, catalog names on cards and
creating the preset assistant; Web build with all gates; `cargo check
--workspace --tests`; all `elaina-core` tests; deploy; the smoke with a
conductor answer that lists plugins, creates a task (allowed once),
reads it, answers its permission request, reads the diff and merges.

Affected surfaces: `service/stardust/hub/{mod,tools,tests}.rs`,
`infra/hub_worker/worktree.rs` (patch), `runtime/{stardust_tools.rs,
settings/workspaces.rs}`, `service/stardust/tools.rs`,
`domain/stardust/workspaces.rs` (preset type), `ops/` (conductor smoke),
`reliability.rs`; Web chat types, command bus, chat hook, assistant
settings, chat exchange; the chat suite and protocol check;
`BACKEND_PROTOCOL.md`, `CAPABILITY_INVENTORY.md`.

Path/OS compatibility check: none new; the patch read uses the existing
Git helpers.

Startup sync plan: deploy after verification.

Rollback/follow-up risks: an "always" grant on `hub_answer` lets the
assistant approve worker permission requests itself, and one on
`hub_merge` lets it write the user's repository; the settings say so and
grants stay revocable. Runs outlive the answer that started them; step 7
announces their progress.

Result (2026-10-07):

- Changed: as designed. The patch read shares the snapshot's temporary
  index staging (`stage_everything`) and reads bytes, so other encodings
  come back lossily instead of failing. `hub_read_task` drops its oldest
  transcript entries when a result would pass 60 KiB. A dangling
  `cfg(debug_assertions)` left in `ops/mod.rs` by the Code removal is gone.
- Verified: 716 `elaina-core` tests (new: a task taken from creation to
  merge through the tools, refused arguments, a clipped patch and a
  bounded task read, tool schemas and the preset); chat protocol check;
  chat (new: hub section, catalog names on cards, the preset assistant),
  resources, hub and workbench suites; Web build with all gates; knip;
  `cargo check --workspace --tests`; deploy; the smoke (`ok: true`,
  `hub_conductor`: 7 calls, approvals once, always, once, merged).
- Problems: none.
- Remaining: the conductor's behavior with a real model is unverified;
  runs still need the user to ask for progress until step 7.
- Startup sync result: deployed.
- Commit: `feat(workbench): offer the Coding Hub as chat tools`.

### 0.6 Plan: Coding Hub

Status: complete (2026-10-07; planned the same day, release deferred by
the user).

Baseline (inspected 2026-10-07):

- The Agent Code workspace is about 12,000 lines of Rust and 800 of Web:
  `interface/stardust_code.rs` (plugin, workspace, session, turn and
  permission-ticket types; `CodeHarnessPort`), `infra/stardust_code`
  (`driver.rs` speaks Pi RPC and ACP; `process.rs` frames JSON lines and
  kills process trees; `configuration.rs` writes per-session homes and the
  Pi permission extension; `installer.rs` pins npm packages by integrity;
  `worktree.rs`, `paths.rs`; `acceptance.rs` runs real Pi and DeepSeek
  Harness against a local model), `service/stardust/code` (one session per
  workspace, permission tickets bound to the process generation, restart
  interruption without replay), the JSON journal `json_stardust_code.rs`,
  20 `stardust_code_*` settings scopes and actions, the
  `capability.stardust_code_execute` governance hook and the smoke part.
- Presets: Pi 1.0.0 (RPC) and DeepSeek Harness 0.2.0-rc.2 (ACP) as managed
  installs; any absolute ACP executable as a custom plugin. Every run gets
  an owned `HOME` and a Workbench provider route, so no agent can use its
  own login.
- The live Code store (`Data/Runtime/Stardust/code/`) is empty: the
  cutover needs no importer.
- `plugin/manifest.rs` loads `PluginManifest` files (capabilities,
  providers, permissions, trust) for sidecar plugins; it has no worker
  section.
- This machine has Node 24.11 and Git for Windows, and no coding agent CLI.

D3 decision (support checked 2026-10-07 against the ACP agent list
<https://agentclientprotocol.com/overview/agents>, Gemini's ACP mode page
<https://geminicli.com/docs/cli/acp-mode/> and the npm registry):

| Preset | Protocol | Package (latest seen) | Login |
|---|---|---|---|
| Pi | Pi RPC | `@earendil-works/pi-coding-agent` 1.0.4 | Workbench provider |
| Claude Code | ACP adapter | `@agentclientprotocol/claude-agent-acp` 0.86.0, bundles the Claude Agent SDK and its Claude Code binary | own login or Anthropic key |
| Codex | ACP adapter | `@agentclientprotocol/codex-acp` 2.1.1, bundles `@openai/codex` | own login or `CODEX_API_KEY` |
| Gemini CLI | native ACP, `gemini --acp` | `@google/gemini-cli` 0.62.0 | own login or `GEMINI_API_KEY` |

- These four ship as presets with pinned managed installs (exact version
  and integrity, fixed in step 3). Other ACP agents (OpenCode, Qwen Code,
  Kimi CLI, Goose, GitHub Copilot, Cursor and more) are custom plugins: an
  executable and arguments.
- DeepSeek Harness is retired: it was the only DeepSeek-specific path, and
  DeepSeek models stay reachable through Pi's provider route. Pi keeps its
  native RPC adapter, so `pi-acp` is not needed.
- Pinning a preset version requires a passing opt-in preset check: install
  the pin, then complete the protocol handshake (ACP `initialize`, Pi
  `get_state`) without a model call. It downloads packages, so it is an ops
  command recorded in the step result, not part of the smoke.

Design decisions:

- Worker plugins are `PluginManifest`s with a new optional `worker` section
  (protocol, launch, detection and version range, managed install, login
  modes, features such as resume, model choice, permission requests and
  steering, and a configuration schema), validated in `plugin/manifest.rs`.
  Presets are embedded manifests; custom plugins are manifests stored in
  PostgreSQL; per-plugin state (enabled, installation, configuration, last
  probe) is a `workbench_hub_worker_plugins` row.
- Two login modes. Own login (the ACP presets' default): the worker sees
  the user's home and its own configuration, and nothing from the
  Workbench. Provider route (Pi's default, and an option where the manifest
  declares a key variable): an owned home with the selected Workbench
  provider passed by environment, as today.
- Normalized worker events: text, tool start, tool end, permission request,
  question, configuration options, settled, error, exit. Adapters map Pi
  RPC and ACP onto them; an acknowledgement is never completion.
- A run's transcript is a bounded event log in PostgreSQL (coalesced text,
  clipped tool output, a per-run cap); the agent's own session store stays
  the full record, and resume uses it when the plugin declares resume.
- Placement: `domain/stardust/hub.rs`, `interface/hub_worker.rs` (worker
  port), `infra/hub_worker/` (adapters, process, paths, worktree,
  installer, fixtures), `service/stardust/hub/`,
  `postgres_workbench/hub.rs`, `runtime/settings/hub.rs`, Web
  `StardustHub*`.
- Hub operations reach chat through the built-in tool source (step 6).
  Serving them to external MCP clients has no consumer yet and moves to the
  post-1.0 backlog.
- Transition: from step 2 the Code workspace runs on the extracted
  adapters through a small event mapper, so one Pi RPC and one ACP
  implementation exist at every commit; step 5 deletes the mapper with the
  Code workspace.

Steps (each: plan record, verify, update the record, commit; deploy and the
reliability smoke after every step that changes the app):

1. **Hub domain and storage.** Task, run, inbox and result types with their
   state machines; migration 0016 (`workbench_hub_tasks`, `_runs`,
   `_run_events`, `_inbox`); a repository with restart recovery (active
   runs become interrupted, pending inbox items expire, nothing is
   replayed) and stale-answer rejection (an answer binds to run, process
   generation, turn, request and revision). No service or protocol.
2. **Worker port and adapters.** The normalized events and worker port; Pi
   RPC and ACP adapters extracted from `infra/stardust_code` with the
   process, path, worktree and installer helpers; a deterministic ACP
   fixture agent behind a debug-only flag, like the MCP fixture; the Code
   workspace switches to the adapters through the mapper.
3. **Worker plugins.** The manifest `worker` section, the four presets,
   custom ACP plugins, migration 0017 for plugin state, detection with
   version checks (tested range `supported`, other versions `degraded`),
   pinned managed installs, both login modes and the preset check.
4. **Hub service and protocol.** Dispatch a task to a plugin in a new
   worktree; persisted and streamed events; inbox answers; cancel;
   follow-up turns (interactive mode); acceptance commands run by the hub
   in the worktree; diff; merge after approval, and discard; a parallel-run
   limit; enabling a plugin and launching a run are audited; scopes,
   actions and events recorded in `BACKEND_PROTOCOL.md`.
5. **Hub view.** Task board and task detail (live transcript, inbox, diff,
   acceptance output, merge and discard), interactive mode and plugin
   settings replace the Code workspace. Delete `service/stardust/code`,
   `json_stardust_code.rs`, `interface/stardust_code.rs`, the rest of
   `infra/stardust_code` (DeepSeek Harness included), the Code settings,
   governance host, smoke part, Web view and suites; extend the retirement
   guard.
6. **Hub as tools.** Hub operations become governed capabilities in the
   chat tool catalog (reads run freely, effects are grant-gated), plus a
   conductor assistant preset.
7. **Companion notices.** The desktop companion subscribes to hub events
   (done, blocked, waiting for approval) and announces them; it stores no
   coding state.
8. **Acceptance.** A pass over every 0.6 bullet with evidence; status docs.

Verification: `cargo check --workspace --tests`; focused `elaina-core`
tests (state machines, the repository on isolated schemas, adapters over
real stdio with the fixture agent, a real Pi run against the local model
fixture in a temporary repository, merge, conflict and discard on temporary
repositories); Web build with all gates; the hub suite (replacing the code
suite at step 5) and the chat suite (step 6); deploy; the reliability smoke
with two parallel fixture workers from step 4. Automated checks never touch
the user's repositories or make paid model calls.

Rollback/follow-up risks:

- Workers run with the user's OS permissions and a worktree is not a
  sandbox; enabling a plugin and launching a run are explicit, audited
  actions, and the UI says so. Own-login mode gives the agent its own
  credentials and nothing else.
- Merging writes to the user's source repository: the step 4 design must
  never stash, reset or overwrite uncommitted changes there.
- Agents and adapters release often (Pi had four patch releases in a
  week); pins change only through a recorded preset check.
- Migrations only add tables until step 5 deletes the Code workspace,
  whose live store is empty.

### 0.6 Step 7: Companion Notices

Status: done (2026-10-07).

Scope: the desktop companion tells the user when a coding run needs an
answer, has results to review, or failed, without keeping any coding state.

Baseline: hub events reach every window (the Tauri bridge broadcasts
object events), but they describe state (`hub_run`, `hub_inbox`), not
moments: a settled run is emitted again when its check finishes, and only
the view knows what changed. The companion shows short text notices
(`showSystemNotice`, top right, replacing the previous one).

Design:

- The hub service emits `hub_notice` at the moments themselves, with the
  task title, run id and attempt: `needs_input` (`request`, when a worker
  opens an inbox item), `review` (`checked`, `files`, `passed`, `failed`,
  when the check after a settled turn ends; a recheck the user asks for is
  not announced) and `failed` (`error`, when a run fails). Cancelled and
  restart-interrupted runs are the user's doing and stay quiet.
- Web: `hubNotices.ts` parses the event, words it in Chinese and queues
  texts (one at a time, 9 s each, at most five waiting) for the companion;
  `useHubNotices` mounts the listener in the companion window. Notices are
  text only: speaking them would cut into the companion's conversation
  audio. Nothing is stored.

Verification: a hub service test collecting notices from the event bus
(a request, a review with passed checks, a failure, no notice for a user
recheck or a cancel); the hub protocol check for parsing, wording and the
queue; Web build with all gates; Lumos UI and hub suites; `cargo check
--workspace --tests`; all `elaina-core` tests; deploy; the smoke, whose hub
part now counts the notices of its runs.

Affected surfaces: `service/stardust/hub/{mod,runs,tests}.rs`,
`ops/stardust_hub.rs`; Web `Service/hubNotices.ts`, `App.tsx`,
`scripts/check-stardust-hub-protocol.mjs`; `BACKEND_PROTOCOL.md`.

Path/OS compatibility check: none.

Startup sync plan: deploy after verification.

Rollback/follow-up risks: a notice shown while another system notice is up
replaces it (both are short-lived); a hidden companion window shows
nothing, and the Hub view stays the full record.

Result (2026-10-07):

- Changed: as designed; `HubService::emit_notice` names the task and run,
  and the check after a settled turn is the only announced one.
- Verified: 717 `elaina-core` tests (new: a request, a review with one of
  two checks passing and a failure announced; a user recheck and a cancel
  silent); the hub protocol check (parsing, wording, a queue that drops the
  oldest waiting text and stops when disposed); Web build with all gates;
  hub, Lumos UI and chat suites; knip; `cargo check --workspace --tests`;
  deploy; the smoke (`ok: true`; the hub part received three requests and
  three reviews, none failed or lagged).
- Problems: none.
- Remaining: the companion window itself is not rendered with a notice in
  any automated check (its notice display predates this step); how the
  wording reads on the desktop is for the user to judge.
- Startup sync result: deployed.
- Commit: `feat(workbench): announce Coding Hub moments on the companion`.

### 0.6 Step 8: Acceptance

Status: done (2026-10-07).

Scope: a pass over every 0.6 bullet (the Coding Hub design and the 0.6
plan) with current evidence, the gaps named, and the status docs.

Baseline: steps 1–7 are complete. The roadmap status line and `STATUS.md`
still call 0.6 in progress or next. The preset check still joins
`Plugins/HubWorkers` with a forward slash (a step 3 follow-up the hub
service fixed but the check did not). The Pi RPC adapter's last real-Pi
turns ran in the Code workspace's smoke (step 3 (b)); the adapter has not
changed since, but that smoke part is gone with the Code workspace.

Design:

- Re-run the whole verification once on the final tree: `cargo check
  --workspace --tests`, all `elaina-core` tests, the Web build with all
  gates, every Workbench suite, `check:lumos-ui`, knip, deploy, the smoke
  and the live migration level.
- Record each bullet with its evidence or the decision that replaced it,
  and the gaps: no adapter emits a worker question yet; a real Pi run
  through the hub and the three ACP presets' real turns are for daily use;
  the companion announces but does not call hub tools (moved to the
  post-1.0 backlog).
- The preset check joins path components separately.
- Roadmap status line and `STATUS.md`: 0.3–0.6 done on main, releases
  deferred; next: 0.7 Knowledge. No version change.

Verification: the commands above; the docs link check.

Affected surfaces: this roadmap, `Docs/STATUS.md`,
`ops/hub_worker_presets.rs`.

Path/OS compatibility check: the preset check's managed directory is
built from separate components.

Startup sync plan: deploy the final tree before the smoke.

Rollback/follow-up risks: none beyond those recorded by steps 1–7.

Result (2026-10-07):

- Hub: tasks, runs, the inbox (answers bound to run, process generation,
  turn, request and revision), results with diff, acceptance output and
  summary, merges only on approval with conflicts reported, follow-ups as
  interactive mode, bounded transcripts and native sessions for resume
  (steps 1 and 4 tests; smoke `stardust_hub`).
- Workers: one Pi RPC and one ACP adapter behind the worker port with
  normalized events; the `worker` section of `PluginManifest`; four pinned
  presets (preset check, step 3), custom ACP plugins, both login modes,
  platform helpers reporting support (steps 2–3; smoke `hub_worker`).
- The Hub view replaced the Code workspace, deleted with DeepSeek Harness
  (step 5); hub tools and the conductor preset (step 6, smoke
  `hub_conductor`); companion notices (step 7). Enabling plugins, starting
  runs and tool calls are audited; the view says workers run with the
  user's permissions and a worktree is not a sandbox.
- Gaps: no adapter emits a worker question yet; real Pi turns last ran in
  step 3 (b)'s smoke (the adapter is unchanged since) and the hub has run
  only the fixture agent, so real agents are for daily use; a failed check
  goes back to a worker only as a follow-up the user or the conductor
  writes; the companion announces but does not call hub tools (backlog).
- Changed here: the preset check builds its managed path from separate
  components; the roadmap status, backlog and `STATUS.md`.
- Verified: `cargo check --workspace --tests` (warning-free library); 717
  `elaina-core` tests; Web build with all gates; chat, resources, drawing,
  hub, workbench, Lumos UI and provider setup suites; knip (no 0.6
  findings); deploy; the smoke (`ok: true`); no migration after 0017.
- Startup sync result: deployed. Commit: `chore(workbench): accept 0.6
  Coding Hub`.

### 0.7 Step 1: Shared Embedder

Status: done (2026-10-07).

Scope: an embedder port and one E5 worker shared by Lumos memory and the
Workbench. No Workbench caller yet (step 3).

Baseline: `service/memory/local_e5.rs` (`LocalE5Embedder`: demand load,
idle release, epochs, Lumos's lore-index flags) is built inside
`MemoryService::new_shared`; Lumos adds the E5 prefixes in
`semantic_retriever.rs` and names its cache namespace
`local-e5::<model>::prefix-v1`.

Design:

- `interface/embedding.rs`: `EmbedRole` (query, passage) and
  `TextEmbedder` (an identity that names the model and its input scheme;
  batch embedding that fails while the model is loading or unavailable).
- The worker moves unchanged to `infra/embedding/local_e5.rs` with its
  tests; it implements the port by adding the `query: `/`passage: `
  prefixes, with the identity `local-e5::<model>::prefix-v1`, the scheme
  Lumos already uses. Lumos keeps calling `embed_batch` with its own
  prefixes and cache.
- `AppRuntime` owns one `LocalE5Embedder`; the bootstrap hands it to
  `MemoryService::new_shared`, and step 3 gives the same instance to the
  Workbench, so the model loads once. `MemoryService::new` (tests and the
  smoke) still builds its own.
- The fixture embedder arrives with its first user (step 3), so no commit
  carries unused code.

Verification: the moved embedder tests; a prefix test for the port; all
Lumos memory tests; the core boundary gate (Web build); `cargo check
--workspace --tests`; all `elaina-core` tests; deploy; the smoke.

Affected surfaces: `interface/{mod,embedding}.rs`, `infra/{mod.rs,
embedding/}`, `service/memory/{mod,semantic_retriever,context_builder}.rs`,
`runtime/mod.rs`, `infra/loader/bootstrap.rs`.

Path/OS compatibility check: none new; the worker keeps its project-root
paths and interpreter resolution.

Startup sync plan: deploy after verification.

Rollback/follow-up risks: releasing memory (the tray action) now unloads the
model for the Workbench as well; demand reloads it.

Result (2026-10-07):

- Changed: as designed; the port's identity is
  `local-e5::intfloat/multilingual-e5-small::prefix-v1`.
- Verified: 718 `elaina-core` tests (the moved worker tests and a new
  prefix test; Lumos memory tests unchanged); Web build with all gates
  (core boundaries included); `cargo check --workspace --tests` with no
  new warnings and a warning-free library; deploy; the smoke (`ok: true`);
  `--e5-memory-smoke` on the deployed build with the real model (two load,
  embed and release cycles, 79 s).
- Problems: none.
- Startup sync result: deployed.
- Commit: `refactor(knowledge): share the local E5 embedder behind a port`.

### 0.7 Step 2: Chunk Vectors

Status: done (2026-10-07).

Scope: storage for the vectors of knowledge chunks and the repository the
indexer (step 3) and hybrid retrieval (step 4) use. No service yet.

Baseline: chunks live in `workbench_resource_chunks`, keyed by resource,
immutable revision and index; nothing deletes revisions or chunks
(resources are tombstoned). Knowledge bases pin member revisions; the
current members are those of each base's `revision`.

Design:

- Migration 0018 `workbench_chunk_embeddings`: chunk key, `embedder`
  (the port identity), `embedding REAL[]` (1–4096 values), `created_at`;
  primary key chunk key plus embedder; a foreign key to the chunk.
- `postgres_workbench/knowledge_index.rs`:
  `pending_knowledge_chunks(embedder, limit)` (chunks of live bases'
  current members whose resource is live and that lack a vector, in a
  stable order), `knowledge_coverage(embedder)` (per live base: revision,
  chunks, embedded chunks; bases without text count zero),
  `store_chunk_embeddings(embedder, vectors)` (finite values, one
  dimension per embedder across stored vectors, an existing vector kept)
  and `drop_other_chunk_embeddings(embedder)`; the snapshot reader gains
  `member_vectors(members, embedder)`.

Verification: repository tests on isolated schemas (pending and coverage
across membership changes, deleted bases and resources, image members;
storing, keeping, dimension and value checks; member vectors; dropping
other embedders); `cargo check --workspace --tests`; all `elaina-core`
tests; deploy; the smoke; the live database reaches 0018 when the app
next starts.

Affected surfaces: `migrations/postgres/0018_*`,
`infra/database/postgres.rs`, `postgres_workbench/{mod,knowledge_index,
resources}.rs`.

Path/OS compatibility check: none.

Startup sync plan: deploy after verification.

Rollback/follow-up risks: the migration only adds a table; an older
executable ignores it.

Result (2026-10-07):

- Changed: as designed. Storing takes a per-embedder advisory lock so the
  dimension check holds under concurrent writers; the resources tests'
  note and knowledge-base helpers are shared with the new tests.
- Verified: 720 `elaina-core` tests (new: pending chunks and coverage
  across membership changes, a deleted base and an empty base; value,
  dimension and missing-chunk checks, kept vectors, member vectors,
  dropping other embedders); `cargo check --workspace --tests` (no new
  warnings, warning-free library); deploy; the smoke (`ok: true`, its
  schema migrated through 0018). The live database migrates when the app
  next starts.
- Problems: none.
- Startup sync result: deployed.
- Commit: `feat(knowledge): store vectors of knowledge chunks`.

### 0.7 Step 3: Background Indexing

Status: done (2026-10-07).

Scope: the indexer that gives every chunk of a live knowledge base's
current members a vector, its status and events, and the fixture embedder
the tests and the smoke use. Search is unchanged (step 4); the view comes
in step 5.

Baseline: step 2's repository lists pending chunks and coverage. The
resources service has no events and no background work; the runtime owns
the shared E5 worker, whose `embed_batch` fails with "loading" while the
model starts and backs off 60 s after a failure.

Design:

- The port gains `state()` (idle, loading, ready, unavailable), so callers
  can tell a model that is starting from one that failed; the E5 adapter
  maps its phases.
- `infra/embedding/fixture.rs` (tests and debug builds): deterministic
  64-value vectors from the resources tokenizer, so texts that share words
  are close; no model, no process.
- `service/stardust/resources/indexer.rs`: one task per indexer; a pass
  embeds pending chunks eight at a time as passages and stores them,
  yielding between batches; while the model loads it polls every 2 s;
  an unavailable model or a storage error marks the index unavailable with
  the reason and retries after 60 s; an empty pass drops other embedders'
  vectors and goes idle until woken. Creating, updating or deleting a
  knowledge base and deleting a resource wake it.
- Status `{embedder, state (idle, loading, indexing, unavailable), error,
  knowledge: [{knowledgeId, revision, chunks, embedded}]}`: the
  `stardust_knowledge_index` scope, and a `knowledge_index` event
  (workspace `resources`) whenever it changes; `stardust_knowledge_index_retry`
  wakes a waiting indexer.
- The runtime attaches the indexer explicitly: the bootstrap with the
  shared E5 worker after a 10 s delay (startup stays light; a fully indexed
  library never loads the model), the smoke with the fixture embedder.

Verification: indexer tests with the fixture embedder and a scripted one
(full coverage and progress events; a membership change, a deleted base,
loading then ready, unavailable then retried, a new embedder replacing the
old vectors); `cargo check --workspace --tests`; all `elaina-core` tests;
deploy; the smoke (the resources part waits for its knowledge base to be
fully indexed through the runtime path).

Affected surfaces: `interface/embedding.rs`, `infra/embedding/{mod,
local_e5,fixture}.rs`, `service/stardust/resources/{mod,service,indexer,
tests}.rs`, `runtime/{stardust.rs,settings/resources.rs}`,
`infra/loader/bootstrap.rs`, `ops/{reliability,stardust_resources}.rs`;
`BACKEND_PROTOCOL.md`.

Path/OS compatibility check: none new.

Startup sync plan: deploy after verification.

Rollback/follow-up risks: a library with pending chunks loads the E5 model
10 s after start and uses CPU until indexed; the worker's idle release
unloads it afterwards.

Result (2026-10-07):

- Changed: as designed. The E5 adapter keeps the reason of its last
  failure for the port's state. `BACKEND_PROTOCOL.md` gains 12.6 for the
  materials and knowledge commands, which 0.3 had left undocumented, with
  the index status, retry and event.
- Verified: 723 `elaina-core` tests (new: coverage, progress events,
  membership changes and a deleted base; loading then ready, unavailable
  with its reason then retried, a new embedder dropping the old vectors;
  the fixture vectors); `cargo check --workspace --tests` (no new
  warnings, warning-free library); the core boundary, Linux and protocol
  gates; docs and release gates; deploy; the smoke (`ok: true`,
  `background_knowledge_index`).
- Remaining: indexing with the real model runs only in daily use (the
  smoke uses the fixture embedder by design).
- Problems: none.
- Startup sync result: deployed.
- Commit: `feat(knowledge): index knowledge chunks in the background`.

### 0.7 Step 4: Hybrid Retrieval

Status: done (2026-10-08).

Scope: knowledge searches fuse the keyword ranking with a vector ranking,
wherever they run: chat context, the `stardust_search_knowledge` tool and
the `stardust_knowledge_search` scope.

Baseline: `resolver::search_in` ranks keyword candidates (term frequency
times rarity) and fails when more than 8192 chunks match; all three
callers reach it synchronously (chat inside a blocking preparation task,
the tool inside its async execution, the scope through the synchronous
settings read that the readiness gate also uses). Snapshots record one
`retrievalMode`, and the chat system prompt describes keyword results.

Design:

- The query is embedded first, asynchronously, by the attached indexer's
  embedder (`query:` role), waiting at most 3 s; no indexer, a loading or
  failed model, or a timeout means a keyword search. A model that is not
  loaded starts loading, so later searches are hybrid.
- `ResourceContextRequest` carries the query vector (embedder identity and
  values); `StardustResourceContext` gains `embed_query`, which chat calls
  before preparation when knowledge bases are referenced.
  `StardustResourcesService::search` becomes async; the settings scope runs
  through an async read hook in the resources module (the synchronous read
  no longer handles it).
- Ranking: when member vectors of that embedder exist, cosine similarity
  ranks them; the top 40 of each ranking are fused with reciprocal rank
  fusion (k = 60), ties broken by citation id; chunks found only by
  vectors are read for their excerpts. A keyword match set over the cap
  drops out of a hybrid search instead of failing it. Results report
  `retrievalMode` (`hybrid` or `keyword`) and, when hybrid, `coverage`
  (`embedded`, `chunks`). A snapshot is `hybrid` when any of its
  collections was, and the system prompt then says that results combine
  keyword and semantic matches, so an excerpt is not evidence by itself.
- No vector cache: vectors of a membership are read inside the search
  snapshot; a measurement with a large library decides whether that stays
  true.

Verification: resolver tests with a concept embedder (a semantic-only
match found, keyword-only without vectors, fallback when the model fails,
partial coverage, the cap no longer failing a hybrid search, fusion order);
chat context and tool tests; an ignored test with the real model on a small
Chinese and Japanese paraphrase fixture, run explicitly; an ignored timing
test for reading a large library's vectors, run explicitly; `cargo check
--workspace --tests`; all `elaina-core` tests; deploy; the smoke (its
resources search becomes hybrid with the fixture embedder).

Affected surfaces: `interface/stardust_resources.rs`,
`service/stardust/resources/{service,resolver,indexer,tests}.rs`,
`postgres_workbench/knowledge_index.rs`,
`service/stardust/workbench/{chat,context}.rs`,
`runtime/{mod.rs,stardust_tools.rs,settings/{mod,resources}.rs}`,
`ops/stardust_resources.rs`; `BACKEND_PROTOCOL.md`.

Path/OS compatibility check: none.

Startup sync plan: deploy after verification.

Rollback/follow-up risks: the first search after start may be keyword-only
while the model loads; nearest-neighbour excerpts can be unrelated when a
base has nothing relevant, which the prompt now states.

Result (2026-10-08):

- Changed: as designed, plus two findings. The timing test measured 1.9 s
  to decode 8,500 `REAL[]` vectors in the debug build the app runs, so
  migration 0019 recreates the (derived, refillable) vector table with
  little-endian `f32` bytes: the worst case (8,500 chunks, every keyword
  match over the cap) now searches in 0.70 s, with no cache. The Web
  rejected any mode but `keyword` in the knowledge search and the chat
  source preview; both accept `hybrid`, and the wording shows the mode and
  a partial vector coverage. Reciprocal rank fusion counts ranks, so a
  chunk matching only a stopword keeps its keyword rank.
- Verified: 725 `elaina-core` tests (new: a semantic-only match ranked
  first, the keyword baseline, fused order, hybrid and keyword snapshots,
  partial coverage); explicitly, the real E5 model on a Chinese, Japanese
  and English library (hybrid adds both right notes that keywords miss,
  66 s with the model load) and the 8,500-chunk timing test; Web build
  with all gates; resources (new hybrid check), chat and workbench suites;
  knip; `cargo check --workspace --tests` (no new warnings); deploy; the
  smoke (`ok: true`, its search `hybrid` with full coverage).
- Startup sync result: deployed; the live database migrates through 0019
  when the app next starts, and the indexer refills the vectors.
- Commit: `feat(knowledge): fuse keyword and vector rankings`.

### 0.7 Step 5: Knowledge View And Citations

Status: done (2026-10-08).

Scope: the knowledge view shows the semantic index of the selected base
(progress, loading, failure with its reason, retry); answers turn cited
excerpts into chips that open a source preview in the chat's right panel.

Baseline: the index status and `knowledge_index` events exist (step 3) but
nothing shows them; the knowledge view says it searches by keyword. The
model is told to cite `citationId` values; answers render markdown with
react-markdown, and citations are visible only in the collapsed 引用快照.
The chat's right panel (参数面板) holds models, languages, sources and
assistant settings.

Design:

- (a) Index view: `Service/knowledgeIndex.ts` parses the event and the
  status; `useKnowledgeIndex` reads the scope (an app without an indexer
  shows nothing), follows the events and retries;
  `StardustKnowledgeIndex.tsx` in the knowledge editor says, for the
  selected base, done (N chunks), building (x of N), loading the model,
  or unavailable with the reason and a retry button; the view's text
  names hybrid search.
- (b) Citations: `Service/stardustCitations.ts` finds bracketed citation
  ids that match excerpts the topic knows (its snapshots and the knowledge
  search tool's results), numbered by first appearance in an answer; a
  remark step turns them into links that render as chips (plain text mode
  too). A chip opens `StardustCitationPreview` at the top of the right
  panel: the excerpt's source, revision, page, lines and knowledge base,
  and its lines within the pinned revision with a few lines around them
  (the excerpt alone if the revision cannot be read). The preview is
  provided through a React context, so the timeline needs no new props.

Verification: protocol checks for the status parser, citation splitting,
numbering and tool-result excerpts; the resources suite (status texts,
an event moving progress, retry); the chat suite (chips in markdown and
plain answers, the preview with highlighted lines, the fallback); Web
build with all gates; knip; deploy; the smoke.

Affected surfaces: Web `Service/{knowledgeIndex,stardustCitations,
commandBus,stardustResourceTypes}.ts`, `UI/{StardustKnowledgeIndex,
StardustCitationPreview,StardustMessage,StardustChatExchange,
StardustChatWorkspace,StardustResourceWorkspace}.tsx`; the resources and
chat suites and the resources protocol check.

Path/OS compatibility check: none.

Startup sync plan: deploy after (a) and after (b).

Rollback/follow-up risks: a model that cites ids in another format shows
plain text; ids from tool results are read best effort.

Progress (a), 2026-10-08: the knowledge view shows the selected base's
semantic index (progress bar, done, loading, unavailable with the reason
and retry) from the status scope and events; its text names hybrid
search. Verified: the resources protocol check (status parsing and
wording, the two commands), the resources suite (progress, completion,
failure and retry driven by events), chat and workbench suites, Web build
with all gates, knip, deploy, the smoke (`ok: true`). Commit:
`feat(knowledge): show the semantic index in the knowledge view`.

Result (2026-10-08):

- (a) as recorded above.
- (b) Answers turn bracketed citation ids the topic knows (input snapshots
  and completed knowledge search results; `citationId:` prefixes and
  several ids per bracket allowed) into chips numbered by first
  appearance, in markdown and plain text; a chip opens the source preview
  at the top of the right panel with the cited lines highlighted in their
  page of the pinned revision, or the excerpt with the reason when the
  revision cannot be read. Unknown ids stay plain text.
- Verified: resources protocol check (citation parsing, numbering, cited
  line windows, tool-result excerpts); chat suite (chips, the preview with
  its context lines, the fallback); resources, workbench and hub suites;
  Web build with all gates; knip at its baseline; deploy; the smoke
  (`ok: true`).
- Remaining: plain-text chips are covered by code review and the shared
  splitter, not a rendered check; how real models cite is for daily use.
- Problems: none.
- Startup sync result: deployed after (a) and (b).
- Commits: `feat(knowledge): show the semantic index in the knowledge
  view`, `feat(knowledge): open cited sources from answers`.

### 0.7 Plan: Knowledge

Status: complete (2026-10-08; planned 2026-10-07, release deferred by the
user).

Baseline (inspected 2026-10-07):

- Materials (0.3 step 4): immutable resource revisions, their text in
  `workbench_resource_chunks` (1024-character chunks with page and line
  ranges, a lowercased `search_text` with a trigram index), knowledge bases
  whose revisions pin member revisions. Search is keyword only: trigram
  candidates (at most 8192, otherwise the query fails), then term frequency
  times rarity in `resources/resolver.rs`. Chat context, the
  `stardust_search_knowledge` tool and `stardust_knowledge_search` share it;
  snapshots record `retrievalMode: keyword`.
- The embedder: `service/memory/local_e5.rs` runs
  `intfloat/multilingual-e5-small` (384 dimensions) in a demand-loaded Python
  worker with idle release and retry backoff; Lumos memory owns the only
  instance, adds the `query: `/`passage: ` prefixes itself and caches
  vectors in its own `embedding_cache`. The model is installed under
  `Data/Models/Embeddings` (473 MB). Workbench tables must not reference
  Lumos tables, and Stardust services must not depend on Lumos services.
- Citations: excerpts carry `citationId` and the model is told to cite
  them; answers show a collapsed 引用快照 under the input. The chat view has
  a right panel (参数面板) with models, languages, sources and assistant
  settings.

D4 decision: the local E5 model is the only knowledge embedder in 0.7.
Provider embeddings would send whole documents to the provider; they move
to the backlog, one adapter behind the port below. With one embedder there
is no selection UI; the embedder identity on every vector still drives
reindexing when the model or its prefixes change.

Design decisions:

- An embedder port (`interface/embedding.rs`: identity, query and passage
  roles, batch embedding). The E5 worker moves to `infra/embedding` as is
  and one instance serves both Lumos memory and the Workbench, so the model
  loads once; Lumos keeps its prefixes, cache and lore index unchanged.
- Vectors live in `workbench_chunk_embeddings` (chunk key, embedder
  identity, `REAL[]`), computed once per immutable chunk: they are the
  Workbench's embedding cache. Only chunks of current knowledge-base
  members are indexed.
- Background indexing in the resources service: small passage batches
  (the worker bounds each request to 10 s), progress and failure per
  knowledge base as events and a status scope, retry, and cleanup of other
  identities' vectors once a pass completes.
- Hybrid retrieval: the keyword ranking and a cosine ranking over indexed
  member chunks fused with reciprocal rank fusion (k = 60). The query
  vector waits briefly; an embedder that is loading or failed gives
  keyword results, reported as such with the indexed share. A keyword
  match set over its cap no longer fails a hybrid search.
- Citations: `[citationId]` markers in answers become chips; a chip opens a
  source preview (the excerpt in its surrounding lines of the pinned
  revision) in the right panel. No new document formats.

Steps (each: plan record, verify, update the record, commit; deploy and the
smoke after every step that changes the app):

1. **Shared embedder.** The port, the E5 adapter moved to `infra/embedding`
   with its tests, one instance composed for Lumos and the Workbench, and
   a deterministic fixture embedder (debug and tests) for the smoke.
2. **Chunk vectors.** Migration 0018 and repository: pending member chunks
   per embedder, storing vectors, member vectors for ranking, coverage
   counts, cleanup.
3. **Background indexing.** The indexer, triggers (start, knowledge-base
   create and update), events, the status scope and the retry action.
4. **Hybrid retrieval.** Query embedding with fallback, cosine ranking with
   a bounded vector cache, fusion, the result's mode and coverage, used by
   chat context, the tool and the search scope; an ignored test with the
   real model on a small Chinese and Japanese paraphrase fixture.
5. **Knowledge view and citations.** Index progress, failure and retry in
   the resources workspace; snapshot wording; citation chips and the
   right-panel preview.
6. **Acceptance.** Every 0.7 bullet with evidence; status docs.

Verification: `cargo check --workspace --tests`; focused `elaina-core`
tests (repository on isolated schemas, indexer and fusion with the fixture
embedder, unchanged Lumos memory tests, the real-model test run explicitly
in step 4); Web build with all gates; the resources and chat suites; deploy;
the smoke with the fixture embedder through the runtime path (indexing,
progress events, hybrid results). Automated checks never load the real
model unless asked to.

Rollback/follow-up risks:

- Indexing competes with Lumos for the one E5 worker; batches stay small so
  a Lumos query waits at most one batch.
- Indexing a large knowledge base takes minutes of CPU on first use; the
  view shows progress and search stays keyword-only meanwhile.
- Vectors take about 1.5 KB per chunk; other identities' vectors are
  removed once a new pass completes.
- Migration 0018 only adds a table; an older executable ignores it.

### 0.7 Step 6: Acceptance

Status: done (2026-10-08).

Scope: a pass over every 0.7 bullet (the phase and the 0.7 plan) with
current evidence, the gaps named, and the status docs.

Baseline: steps 1–5 are complete (records in the history file). The
roadmap status line and `STATUS.md` still call 0.7 next. This file passed
its 800-line cap during 0.7; the step records moved to the history file
before this step.

Design:

- Re-run the whole verification once on the final tree: `cargo check
  --workspace --tests`, all `elaina-core` tests, the Web build with all
  gates, every Workbench suite, `check:lumos-ui`, knip, deploy and the
  smoke; the real-model hybrid test once more, explicitly.
- Record each bullet with its evidence or the decision that replaced it,
  and the gaps.
- Roadmap status line and `STATUS.md`: 0.3–0.7 done on main, releases
  deferred; next: 0.8 Polish. No version change.

Verification: the commands above; the docs link check.

Affected surfaces: this roadmap, `Docs/STATUS.md`.

Path/OS compatibility check: none.

Startup sync plan: deploy the final tree before the smoke.

Rollback/follow-up risks: none beyond those recorded by steps 1–5.

Result (2026-10-08):

- Hybrid retrieval: the keyword ranking (trigram candidates) and local E5
  vectors fused by reciprocal rank fusion (k = 60, 40 each); one E5
  worker shared with Lumos behind `TextEmbedder`; per-chunk vectors keyed
  by embedder identity are the Workbench's embedding cache; chat context,
  the tool and the scope all use it (steps 1, 2, 4; the real-model test
  across Chinese, Japanese and English; the smoke's `hybrid` search).
- Background indexing with progress, loading, an unavailable model with
  its reason and retry, and reindexing when the embedder identity changes
  (steps 3 and 5 (a); the smoke's `background_knowledge_index`; the
  resources suite).
- Citations open a source preview in the right panel (step 5 (b); the
  chat suite); no new document formats.
- Decisions: D4 (local E5 only, provider embeddings in the backlog);
  vectors stored as `f32` bytes after the measurement (0.70 s for 8,500
  chunks in the debug build), so no vector cache.
- Gaps: the real model indexes only in daily use (the smoke uses the
  fixture embedder); the first search after start may be keyword-only
  while the model loads; fusion keeps a stopword-only keyword match's
  rank; plain-text chips have no rendered check; the live database
  migrates through 0019 at the next start and the indexer refills it.
- Changed here: the 0.7 step records moved to the history file (this file
  had passed its cap); status docs.
- Verified: `cargo check --workspace --tests` (warning-free library); 725
  `elaina-core` tests; the real-model test (83 s); Web build with all
  gates; chat, resources, drawing, hub, workbench, Lumos UI and provider
  setup suites; knip at its baseline; deploy; the smoke (`ok: true`, 24 s).
- Startup sync result: deployed. Commit: `chore(knowledge): accept 0.7
  knowledge`.

### 0.8 Step 1: Backup Archive

Status: complete (2026-10-08).

Scope: writing a Workbench backup archive to a chosen directory. Restore
is step 2; the schedule and the settings view are step 3.

Baseline: 21 `workbench_` tables; foreign keys form one cycle (topics'
`selected_root_id` and messages' `topic_id`) and two self-references
(messages' `parent_id` and `selected_child_id`, hub runs' `resume_of`);
a CHECK requires an assistant message's `parent_id`, so it cannot be
filled in after its row. Live blob files are registered in
`workbench_blobs`; the blob store hides file paths.

Design:

- `postgres_workbench/backup.rs` holds the backup plan: every Workbench
  table in restore order with its rule (plain, parents first by a column,
  or columns filled in after all rows), and the skipped derived table
  (`workbench_chunk_embeddings`). A test reads the catalog and fails when
  a Workbench table or foreign key is not covered, so a new migration
  must extend the plan.
- The export runs in one repeatable-read transaction that first locks
  the blob rows (`FOR SHARE`), so no blob file can be released while it
  is copied; tables stream through a cursor as `row_to_json` lines.
- The archive is a zip: `tables/<name>.jsonl`, `blobs/<hash>` (stored)
  and `manifest.json` (format and version, app version, creation time,
  migration ids, per-table row counts and SHA-256, blob hashes and sizes,
  skipped tables). It is written to a `.partial` file and renamed when
  complete.
- `service/stardust/backup.rs` names archives
  (`elaina-workbench-<UTC time>.zip`) and checks the directory; settings
  action `stardust_backup_create` (`directory`) runs it off the async
  path and returns the report.

Verification: repository tests on isolated schemas (the plan matches the
catalog; an archive's manifest, table lines and blob bytes match the
database; no partial file remains); `cargo check --workspace --tests`;
all `elaina-core` tests; deploy; the smoke (a backup of the smoke's
Workbench in its disposable root, checked against the database).

Affected surfaces: `infra/blob_store.rs` (read access to a blob file),
`postgres_workbench/{mod,backup}.rs`, `service/stardust/{mod,backup}.rs`,
`runtime/settings/` (the action), `ops/` (smoke); `BACKEND_PROTOCOL.md`.

Path/OS compatibility check: the archive path joins the chosen directory
with a generated file name; entry names use `/` as zip requires.

Startup sync plan: deploy after verification.

Rollback/follow-up risks: a large table is held in memory one cursor page
at a time only; an archive needs free space about the size of the blobs.

Result (2026-10-08):

- Changed: the backup plan and archive writer
  (`postgres_workbench/backup.rs`, 20 tables in restore order, the chunk
  vectors skipped), `BlobStore::open_file`, `service/stardust/backup.rs`,
  the `stardust_backup_create` action, the smoke part
  `ops/stardust_backup.rs`, `BACKEND_PROTOCOL.md` 12.7. Blob rows are
  locked `FOR KEY SHARE` (releases wait, new references do not) and each
  blob is hashed while it is copied.
- Verified: `cargo check --workspace --tests` (warning-free library); 729
  `elaina-core` tests (4 new: the plan matches the catalog's tables and
  foreign keys; an archive's manifest, lines, hashes and blob bytes match
  the database and no partial file remains; archive names; directory
  checks); `check:core-boundaries`; deploy; the smoke (22 s): a missing
  directory refused, 20 tables, 81 rows and 3 blobs checked against the
  manifest, the database and their hashes.
- Problems: `cargo fmt -p elaina-core` rewrote the whole (not rustfmt-clean)
  crate; restored, only new files formatted. The other smokes clean up,
  so the backup smoke imports its own file.
- Risks: a resource or drawing delete that releases a blob fails after the
  5 s lock timeout while a long backup runs; it can be retried.
- Startup sync: deployed and verified (SHA-256) before the smoke.
- Commit: `feat(workbench): back up the Workbench to an archive`.

### 0.8 Step 2: Restore Archive

Status: complete (2026-10-08).

Scope: restore a validated backup into an empty Workbench with matching
migration ids. Existing Workbench data must never be merged or overwritten.
Affected surfaces: PostgreSQL Workbench backup/restore repository, blob
store, backup service, settings action, protocol record, Tauri startup
recovery command and reliability smoke.
Path/OS compatibility check: accept a user-selected archive; never extract
archive paths directly; use the blob store's content-addressed path helpers.
Implementation steps:
- Validate the manifest, exact table/blob entry set, sizes and hashes;
  reject incompatible versions, migrations and corrupt or unsafe archives.
- Lock Workbench tables, check emptiness, import rows in the existing
  restore plan order, and resolve deferred/self references transactionally.
- Restore verified blob bytes before commit; leave no database rows on
  failure and preserve any pre-existing files.
- Preserve another writer's `.partial` file when archive creation fails;
  clean up only the partial file owned by this backup attempt.
- Expose `stardust_backup_restore` and verify a disposable-schema round trip.
- Normal startup seeds assistant/drawing catalogs, so also provide
  `--restore-workbench <archive> --confirm-restore` before normal bootstrap.
  It targets the configured database/root, refuses any non-empty Workbench,
  prints a result and exits; it never deletes bootstrap defaults or user data.
Verification: isolated-schema round trip and refusal tests; focused core
tests; workspace check; protocol/release/document gates; debug build.
Real-run plan: extend the reliability smoke with export/restore into an
isolated schema and compare rows and blobs without touching user data.
Startup sync plan: deploy the verified debug artifact through deploy-debug.
Rollback/follow-up risks: large archives require temporary disk space;
restore refuses non-empty stores, so use a fresh Workbench for recovery.

Result (2026-10-08):
- Changed: bounded, validated transactional restore, streaming blob install,
  the confirmed settings action and startup-before-bootstrap recovery command;
  export now shares restore limits and preserves another writer's partial.
- Verified: 57 Workbench repository tests and 6 Tauri recovery argument tests;
  workspace check; protocol, release, documentation and core-boundary gates.
- Real-run: exact Startup debug reliability smoke passed on Windows; all 20
  tables / 81 rows / 3 blobs round-tripped in an isolated schema; populated
  and unconfirmed restores refused. Native CLI missing-argument/file checks
  exited with the expected errors. Detailed logs: ignored `target/step2-*`.
- Startup sync: deployed with SHA-256 verification.
- Problems: sandbox blocked local database sockets; isolated database tests
  and native smoke passed outside it. Existing test-only warnings remain.
- Risks: a failed COMMIT acknowledgement retains verified files until restart
  recovery; large backups hold blob locks. Visual/provider quality unverified.
- Commit: `feat(workbench): restore backups into an empty Workbench`.

### 0.8 Step 3: Backup Schedule And Settings

Status: complete (2026-10-08).

Scope: manual backup controls, optional daily/weekly backups and bounded
retention in Workbench Global settings; recovery instructions use the
startup-before-bootstrap entry point because normal startup seeds catalogs.
Affected surfaces: Workbench configuration, backup service/runtime/bootstrap,
settings commands, Global settings UI/client, protocol and smoke fixtures.
Path/OS compatibility check: existing user-selected absolute directories;
only regular generated archives are eligible for retention, never links,
unknown files or partial archives. Each Workbench uses its own directory.
Implementation steps:
- Add `workbench.backup` settings: schedule (`off`, `daily`, `weekly`),
  directory and keep (1-100, default 7); existing settings load as off.
- Serialize manual and scheduled work inside the blocking worker; inspect
  immediately on startup and hourly, and wake on configuration changes.
- Derive the last success from bounded, verified archive metadata; use one
  timestamp for manifest and nanosecond filename. Record errors/status.
- Prune only after a scheduled backup succeeds, only matching owned archive
  names/manifests in the configured dedicated directory. Preserve unknowns.
- Add directory selection, back up now, schedule/retention, result/error
  status and explicit safe recovery guidance to Global settings.
Verification: deterministic due/retention/concurrency/restart tests; settings
round trip; rendered controls; workspace check; Web build with all gates.
Real-run plan: extend isolated reliability smoke with due checks and retention
inside its owned root, and verify through the deployed debug artifact.
Startup sync plan: build and deploy debug with deploy-debug.
Rollback/follow-up risks: backups contain private material; directory ownership
is explicit. Unknown or older incompatible archives are retained. A failed
prune reports a warning without discarding the newly successful backup.

Result (2026-10-08):
- Changed: shared backup service, disabled-by-default schedule, bounded
  retention, Global settings controls/status and offline recovery guidance.
- Verified: `cargo check --workspace --offline`; 11 backup service, 3 archive
  and 4 Workbench configuration tests passed on isolated PostgreSQL schemas.
- Web: full build gates passed through the Tauri build script; backup and
  existing Workbench rendered suites, prompt settings and chat protocol passed.
- Windows debug: `deploy-debug.ps1 -NoRestart` built and synced Startup;
  SHA-256 `3BD9C61B1B1FFC07F26FAB18DDBC1807EA60ACC1E68A94CA533AAD8265D1D71B`.
- Exact Startup `--reliability-smoke` passed: 20 tables, 81 rows, 3 blobs;
  restore equality and schedule off/due/retention/restart/error flags passed.
  Evidence: `target/step3-smoke.json`, test/build/deploy logs beside it.
- Problems fixed: legacy Web default fixture; incompatible migration archives
  entering retention; manual backups in another directory affecting next due.
- Risks: use a dedicated backup directory. Due discovery verifies metadata;
  restore and deletion verify payloads. Windows tested; Unix links have a
  platform-specific test. Pixel quality and paid providers remain unverified.
- Commit: `feat(workbench): schedule backups and expose backup settings`.

### 0.8 Step 4: Global Shortcut Helper

Status: complete (2026-10-08).

Scope: one named native shortcut registry, preserving the Companion's
Ctrl+Space interaction and exposing truthful registration status in settings.
Quick Ask registration and its configurable shortcut belong to step 5.
Affected surfaces: Tauri shortcut helper/Companion/lib, authorized settings
read transport, Workbench settings client/UI, protocol and native/rendered tests.
Path/OS compatibility check: no filesystem paths; native desktop registration
has explicit supported/degraded/unsupported states and a reason. In-window
Companion keys and tray access remain available when registration fails.
Implementation steps:
- Move plugin installation and named registration to a shared helper; route
  press/release callbacks while retaining Companion mailbox/ready/ACK behavior.
- Validate duplicate/invalid chords before change; register a replacement
  before removing the previous chord, and preserve the old binding on failure.
- Report requested/active chord, registration result, platform state and reason
  through authorized `settings_read` scope `global_shortcuts` and Global UI.
- Archive completed 0.8 steps 1-3 in the existing history to keep this plan small.
Verification: native registry unit tests with controllable registration errors;
Companion held-key/ACK tests and rendered suite; settings state rendered tests;
workspace check and Web build gates.
Real-run plan: extend hidden `--shortcut-smoke` to multiple named native
registrations, replacement failure and cleanup; run exact deployed artifact.
Startup sync plan: deploy debug with `deploy-debug.ps1 -NoRestart` and run
reliability smoke. Risk/rollback: OS conflicts remain visible; restore the
previous executable if registration behavior regresses. No foreground keys.

Result (2026-10-08):
- Changed: shared native registry and main-thread async rebinding, Companion
  adapter, authorized status read and Global settings status/retry controls.
- Verified: 7 registry/routing and 2 Companion mailbox tests; workspace check;
  Web build with all gates; shortcut, Companion, backup and Workbench rendered
  suites passed. Completed backup records moved to the existing history.
- Windows debug: built and synced Startup with `deploy-debug.ps1 -NoRestart`;
  SHA-256 `A6AB9D74860C90DBBA91922AB64450C640DAEF43C767319A02C87F6210B74FA6`.
- Exact Startup `--shortcut-smoke` passed three named native registrations,
  invalid/duplicate/native-failure preservation, async dispatch and cleanup,
  with no windows. Exact Startup `--reliability-smoke` also passed.
  Evidence: `target/step4-shortcut-smoke.json`, `target/step4-smoke.json`.
- Problems addressed: plugin callback locking, held-state release after
  rebinding, failed rollback ownership and dynamic main-thread dispatch.
- Risks: OS conflicts are reported; Linux/macOS runtime behavior and physical
  keyboard/focus ergonomics remain unverified. No foreground input was sent.
- Commit: `feat(desktop): unify global shortcuts and report registration status`.

### 0.8 Step 5: Quick Ask

Status: complete (2026-10-08).

Scope: a managed quick-ask window, a configurable global shortcut and assistant,
and reliable handoff of its persisted conversation to the Workbench.
Affected surfaces: Workbench configuration, native shortcut/window transport,
managed-window routing/capabilities, shared chat hook, Global settings, protocol
and isolated native/rendered acceptance fixtures.
Path/OS compatibility check: asset URLs and existing window helpers; no fixed
filesystem paths. Shortcut failures retain visible status and a settings button
can open Quick Ask. Native registration changes use main-thread async dispatch.
Implementation steps:
- Add `workbench.quickAsk {shortcut, assistantId}` with Ctrl+Shift+Space and no
  selected assistant by default; validate before saving and expose its state.
- Add managed `quick_ask`; close/Esc hides it and retains draft/stream state.
  Reopening an existing visible-requested window shows/unminimizes/focuses it;
  hidden acceptance requests remain hidden and never steal focus.
  Share only the platform window-control grants for minimize, toggle maximize
  and observed maximized state; acceptance must read the real capability scope.
- Add one atomic chat `createAndSend(text)` operation using the selected
  assistant revision and returned topic defaults. Quick Ask owns its input,
  opens no unrelated previous topic, and never changes the shared catalog's
  selection. Buffer early response/tool events until their response exists.
- Reuse the chat timeline, cancellation and tool approval paths. A successful
  send saves every question as a distinct topic; failed sends preserve input.
- Native handoff validates the persisted topic and owns a latest-request
  mailbox. Platform readiness replays it; only adoption of the matching topic
  acknowledges it. Old ACKs cannot clear newer work, and busy/loading views
  retain the request. Explicit Workbench opening may select its assistant.
Verification: configuration round trip/validation; shared chat/Quick Ask and
handoff rendered races, existing chat/Workbench/shortcut regressions; native
mailbox and hidden window lifecycle tests; workspace check and full Web build.
Real-run plan: isolated chat/default/persistence fixtures and exact Startup
hidden window/handoff acceptance, shortcut smoke and reliability smoke.
Startup sync plan: build and deploy debug. Risks: OS shortcut conflicts and
provider failures remain visible; user visual/focus ergonomics and real paid
providers are not inferred from background tests. Rollback: previous executable.

Result (2026-10-08):
- Changed: dedicated Quick Ask window, assistant/shortcut settings, atomic new
  topic sends, retained input/streams on hide, and acknowledged Workbench handoff.
- Verified: `cargo check --workspace --offline`; focused core and Tauri tests
  (17 total); Web build with all gates; Quick Ask two-window rendered suite;
  existing chat/message, backup, shortcuts, Workbench and window routing suites.
- Rendered coverage includes early text/tool events, missing assistants/models,
  failed sends and reads, input preservation, busy/latest-request handling,
  actual topic adoption before ACK, replay/retry, settings CAS and native ACLs.
- Real-run: final Startup `--quick-ask-smoke`, `--shortcut-smoke` and
  `--reliability-smoke` passed on Windows. Isolated loopback chat persisted two
  separate questions with captured defaults and unchanged catalog selection;
  backup/restore and schedule checks also passed. Evidence: `target/step5-*`.
- Startup sync: deployed with `scripts/deploy-debug.ps1 -NoRestart`.
- Problems addressed: early event loss, stale handoff/ACK races, same-topic read
  retry, Quick Ask draft isolation, startup reserved keys and window-control ACLs.
  A registry routing gate was preserved by resolving the target through it.
- Remaining risks: native OS conflicts remain visible; physical keyboard/focus
  ergonomics, user visual judgement and live-provider quality are unverified.
- Commit: `feat(workbench): add quick ask with reliable conversation handoff`.

### 0.8 Step 6: Friction Review

Status: complete (2026-10-08).

Scope: review the recorded daily-use friction for translation, drawing, notes
and the Coding Hub, and close this step without inventing additional features.
Affected surfaces: this planning record only.
Path/OS compatibility check: no runtime or platform behavior changes.
Implementation: inspect the friction log and the reported task findings;
record whether any user-reported refinement remains actionable.
Verification: documentation links and release gate.
Real-run/Startup sync: not applicable to this documentation-only review;
the verified step 5 Startup executable remains current.
Risk/follow-up: automated fixtures do not replace daily use; later findings
enter the friction log and require their own planned fix or explicit deferral.

Result (2026-10-08):
- Changed: closed the friction review. The log contains no user-reported
  translation, drawing, notes or Hub refinement; no additional feature is added.
- Verified: the recorded scope and prior step findings; all defects discovered
  during implementation are addressed in their owning step results.
  Documentation links (158 in 29 files) and the release gate passed.
- Problems: no daily-use evidence has been supplied, so an empty log is not
  evidence that everyday use is defect-free.
- Startup sync: unchanged; step 5's verified debug deployment remains current.
- Remaining risks: daily-use and visual/ergonomic acceptance remain open for 1.0.
- Commit: `docs(workbench): close polish friction review`.
