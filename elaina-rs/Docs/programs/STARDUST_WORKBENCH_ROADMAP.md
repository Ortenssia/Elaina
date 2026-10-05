# Stardust Workbench Roadmap

Status: planned 2026-10-05; no implementation has started.

Route: Stardust Workbench (魔女工坊) from product version `0.2.0` to `1.0.0`.

## Purpose

Make the Stardust Workbench the user's daily AI client, at least as usable as
Cherry Studio for the user's own workflows, and the hub that orchestrates
external coding agents, without leaving architecture debt. `1.0.0` is defined
by that outcome, not by a feature count.

## Decisions (confirmed by the user, 2026-10-05)

1. **Audience: personal use.** Installer packaging, Linux/macOS acceptance,
   mobile control and social channels are not on the 1.0 route.
2. **One product version.** A single SemVer version (`0.x` until 1.0) replaces
   `object-architecture-vX` and the V5/V6/V7 route numbers. `0.2.0` is the
   documentation and version cleanup; each later milestone bumps the minor
   version, fixes bump the patch version. Modules are named, not numbered:
   Lumos, Stardust Workbench, Stardust Activities, Agent Runtime.
3. **The Workbench is the main line.** Stardust Activities (Werewolf, Thorn
   Ruins, former V6.2-V6.5) are paused. Lumos receives maintenance only.
4. **A UI component library is allowed.** Radix UI primitives with
   shadcn-style local components, `cmdk`, `sonner` and `react-virtuoso`.
5. **Navigation.** The Stardust home keeps its two cards (魔女工坊, 时空乱流).
   Inside 魔女工坊, a narrow icon rail switches tools instead of returning home.
6. **Agent merges into chat.** The separate Agent workspace becomes an
   assistant with tools enabled.
7. **Coding Hub (resolves D1).** Stardust hosts a hub that orchestrates
   external coding agents as workers. Commonly used agents are installable,
   configurable plugins; Pi is the first. Elaina never builds its own coding
   agent. The desktop companion does not own coding orchestration; it may use
   the hub through hub tools and announce hub events.
8. **Hub order.** Manual task dispatch ships first; assistant-driven
   decomposition and dispatch (the hub exposed as tools) follows. The hub is in
   1.0 scope, after tools and before knowledge.
9. **All Workbench persistence moves to the existing PostgreSQL.** No JSON
   fallback, dual write or legacy reader remains after each cutover.

## Architecture Context

- [ENGINEERING_GUIDE.md](../ENGINEERING_GUIDE.md): plan before code, portable
  paths, explicit OS compatibility boundaries, one verified commit per small
  update, background-silent functional verification, debug deploy through
  `scripts/deploy-debug.ps1`.
- [reference/BACKEND_PROTOCOL.md](../reference/BACKEND_PROTOCOL.md): Workbench
  commands, events and settings scopes are contracts; changes are
  cross-boundary work and update that reference.
- [reference/CORE_INTERNAL_BOUNDARY_STANDARD.md](../reference/CORE_INTERNAL_BOUNDARY_STANDARD.md):
  read before the 0.3 storage work (repository placement, dependency direction).
- [reference/CAPABILITY_INVENTORY.md](../reference/CAPABILITY_INVENTORY.md):
  read before 0.3 step 6, 0.5 and 0.6; tool and worker execution stay inside
  capability governance.
- [V6_ROADMAP.md](../archive/V6_ROADMAP.md) sections "Stardust AI Workbench", "Stardust
  Agent Code and managed harness plugins" and "Stardust workspace usability
  correction": the 2026-10-02 functional requirements remain the baseline that
  this route must not regress. Lumos and Stardust ownership separation remains
  in force.
- [DOCUMENTATION_GOVERNANCE_PLAN.md](./DOCUMENTATION_GOVERNANCE_PLAN.md): owns
  the detailed 0.2.0 plan.

## Current Baseline (inspected 2026-10-05)

Storage (all under `Data/Runtime/Stardust/`, resolved from the runtime root):

- Chat and translation: one JSON catalog, `workbench.json`, through
  `crates/core/src/infra/database/json_workbench.rs`. Every transaction clones
  the whole catalog, then serializes, fsyncs and replaces it (`transact`,
  `flush`). Streaming appends reach that path up to every 50 ms
  (`service/stardust/workbench/chat.rs`: `append_delta` → `update_response` →
  `update_thread`). Hard caps: 128 threads, 256 exchanges per thread, 64 MiB.
- Files, notes and knowledge: `json_stardust_resources.rs`, capped at 256
  resources, 64 knowledge bases, 128 members per base and a 64 MiB catalog.
  Retrieval is keyword-only (`service/stardust/resources/resolver.rs`, at most
  8192 chunks).
- Drawing: `json_stardust_drawing.rs` (`drawing/jobs.json`) plus
  content-addressed `.blob` artifacts.
- Agent and Code: `json_stardust_agent.rs`, `json_stardust_code.rs`.
- Named workspace preferences: `ChatWorkspaceCatalog` and
  `DrawingWorkspaceCatalog` live in runtime configuration
  (`infra/loader/config/workspaces.rs`).
- Data in this checkout: 1 chat thread (409 B), 1 drawing job with one 2.2 MB
  image; agent, code and resource stores are empty. Migration cost is minimal
  now and grows with use.
- PostgreSQL already provides `pg_trgm` (Lumos dialogue search) and
  `embedding_cache` (`REAL[]`). `service/memory/local_e5.rs` provides a local E5
  embedder.

Coding agents (two overlapping implementations, about 15,000 lines together):

- `service/coding_agent` and `infra/coding_agent` (about 7,100 lines, added
  2026-06-02, before the Stardust platform existed). Codex and Claude Code
  adapters, worktrees, diff collection, plan/approval, restart recovery and a
  coding MCP bridge. It is wired into the desktop companion: the companion
  dialogue prompt contract (`service/dialogue/prompt_contract.rs`) advertises
  `coding_agent_prepare_session`, the companion settings panel has
  `Web/src/UI/Settings/SettingsTabCodingAgent.tsx`, and plan notices go through
  `Web/src/Service/useCompanionEventBridge.ts`.
- `service/stardust/code` and `infra/stardust_code` (about 8,200 lines). Managed
  npm installs of pinned Pi (RPC) and DeepSeek harness (ACP), a custom ACP
  launcher, owned homes and environments, worktrees, durable permission tickets
  and a JSON journal (`json_stardust_code.rs`).
- `crates/core/src/plugin/manifest.rs` is the existing plugin manifest system
  (capabilities, providers, permissions, trust).

Domain and frontend:

- Chat model: `ChatThread` → `ChatExchange` (one input) → `ChatResponse[]` with
  `parent_response_id` and `selected_response_id`
  (`crates/core/src/domain/stardust/workbench.rs`). Ordinary chat has no tools
  by design.
- `Web/src/UI/DialoguePlatform.tsx` hard-codes the tool list (9 entries in
  魔女工坊) and keeps separate visited/busy state per tool. A new module
  requires shell edits in several places.
- Native controls were replaced piecemeal by custom components
  (`StardustSelect.tsx`, commits `728c86c` and `abf6ac2`). There is no shared
  primitive layer. Tailwind v4, react-markdown, KaTeX and highlight are in use.
  The main JavaScript chunk is about 778 KB.

## Scope

In scope for 1.0:

- PostgreSQL persistence for every Workbench store, with one-shot importers.
- Frontend module registry, design tokens and a shared primitive component layer.
- Assistant/topic/message-tree conversation core, multi-model answers, global
  search, command palette.
- MCP tool support and web search inside chat; Agent merged into chat.
- Coding Hub: plugin workers, task orchestration (manual first, then
  assistant-driven), one implementation replacing both existing ones.
- Hybrid knowledge retrieval with citations.
- Translation, drawing and notes polish; quick-ask window; backup and restore.

Out of scope for 1.0:

- Stardust Activities and roleplay chapters (`json_conversation.rs`). They stay
  runnable but receive no work. Migrating their persistence to PostgreSQL is
  required when that route resumes; it is recorded as paused debt, not hidden.
- Packaging, Linux/macOS acceptance, mobile, social connectors, cloud sync.
- New Lumos features.
- Building a coding agent. Elaina only orchestrates external agents.
- Advanced hub features: task dependency graphs, dedicated reviewer agents,
  automatic retry loops, spending budgets (post-1.0 backlog).

## Target Design

### Interaction model

Inside 魔女工坊: icon rail | assistant and topic list | conversation | a
collapsible right panel (parameters, citations, tool calls). The home cards
are unchanged.

- **Assistant**: system prompt, default model(s), parameters, enabled tools
  and knowledge bases, display preferences. It replaces the chat
  `ChatWorkspace` concept.
- **Topic**: one conversation under an assistant (chat or translation purpose).
- **Message tree**: regenerate, edit and resend (new branch), switch branch,
  delete. Multi-model answers are sibling responses; one is selected to
  continue.
- **Composer**: `@` models, tool and web-search toggles, knowledge selection,
  attachments, quick phrases.
- **Specialized views**: translation, drawing and the Coding Hub.
  **Materials**: files, notes, knowledge bases.
- **Global**: `Ctrl+K` command palette, full-text search across topics,
  quick-ask window on a global shortcut. Hosting quick-ask in the desktop
  companion is a post-1.0 option.

### Persistence

- Migrations: `crates/core/migrations/postgres/0003_*.sql` onward. Tables use a
  `workbench_` prefix and never reference Lumos tables.
- Planned tables: `assistants`, `topics`, `messages` (tree through
  `parent_id`, one row per user input or model response), `message_attachments`,
  `resources`, `knowledge_bases`, `knowledge_members`, `knowledge_chunks`
  (text with a trigram index, nullable `REAL[]` embedding plus model id),
  `drawing_jobs`; in 0.5 `mcp_servers` and `tool_calls`; in 0.6 `hub_tasks`,
  `hub_runs`, `hub_inbox` and `hub_worker_plugins`. Exact columns are fixed in
  each step's record.
- Binary data stays on disk in a content-addressed blob store under
  `Data/Runtime/Stardust/blobs/`, resolved from the runtime root. The database
  stores metadata and hashes. Unreferenced blobs are collected explicitly, not
  on read.
- Streaming updates write one response row, throttled (target at most one
  write per 250 ms plus the terminal write), never the whole history.
- Per-message size bounds remain. The thread-count, exchange-count and
  catalog-size caps are removed.
- Importers run once at bootstrap, are idempotent, verify counts and blob
  hashes, and rename the source files to `*.imported` as the backup. After an
  importer ships, its JSON store module is deleted in the same step.

### Coding Hub

```text
conductor: the user | a Workbench assistant with hub tools | desktop companion
   │  hub operations: create task, dispatch, status, diff, answer, approve, merge
hub service: task truth in PostgreSQL
   │  worker port with normalized events
protocol adapters: Pi RPC | ACP
   │
one git worktree per run
```

- **Task**: goal, repository, base branch, acceptance commands. States:
  queued, running, needs input, review, done, failed, discarded.
- **Run**: one worker attempt in one worktree. A failed acceptance check can
  be sent back to the worker with its output as a new turn or a new run.
- **Inbox**: questions and permission requests from every worker in one
  place. An answer binds to the exact run, turn and request; late or stale
  answers are rejected.
- **Result**: diff, acceptance output (run by the hub in the worktree) and the
  worker's summary. Merge only after approval; conflicts go back to the worker.
- **Interactive mode**: a task with one worker that the user talks to
  directly, replacing the current single-session Code workspace.
- **Storage split**: the hub stores tasks, runs, state transitions, inbox
  items, approvals and result summaries. Full transcripts stay in each agent's
  own session store when it has one; otherwise the hub keeps bounded excerpts.
- **Normalized worker events**: text, tool start and end, permission request,
  question, settled, error, exit. Each adapter maps its protocol onto them;
  acknowledgement is never treated as completion.
- **Worker plugins**: protocol adapters are code and few (Pi RPC, ACP; a third
  only if a widely used agent cannot be reached through ACP). Agents are
  plugins and many. A plugin manifest declares id, name, protocol, launch or
  adapter command, detection and version check, optional pinned managed
  installation, authentication mode (the agent's own login and configuration
  by default, or keys from Workbench provider settings), supported features
  (resume, model choice, permission requests, steering) and a configuration
  schema the UI renders. Built-in presets cover commonly used agents; any
  ACP-capable executable can be added as a custom plugin. Extend
  `plugin/manifest.rs` rather than creating a second plugin system unless the
  0.6 record shows a concrete conflict.
- **Trust**: workers run with the user's OS permissions and a worktree is not a
  sandbox. Enabling a plugin and launching a run are explicit, audited actions;
  the UI says so.
- **Companion boundary**: the desktop companion may call hub tools and announce
  hub events (done, blocked, waiting for approval). It owns no coding state.
- **Platform**: process launch, tree termination, path conversion and shell
  discovery stay behind explicit platform helpers (today
  `infra/stardust_code/process.rs` and `paths.rs`), reporting `supported`,
  `degraded` or `unsupported`.

### Extension points

- **Providers**: model catalog entries carry capability tags (vision, tools,
  reasoning, image generation, embedding). The UI decides what to offer from
  the tags; no per-vendor special cases. Coordinate with
  [MODEL_CATALOG_SYNC_PLAN.md](./MODEL_CATALOG_SYNC_PLAN.md).
- **Tools**: MCP is the standard tool interface, implemented with the official
  Rust SDK (`rmcp`) over stdio and streamable HTTP. How the existing TypeScript
  tool plugins (`agent-tool-sdk`) are exposed is decided in the 0.5 record (D2).
- **Coding workers**: plugin manifests over the Pi RPC and ACP adapters (see
  Coding Hub).
- **Frontend modules**: a registry entry declares id, rail icon, label, lazily
  imported view, settings section, command-palette commands and keep-alive
  policy. The shell renders only from the registry.

### UI foundation

- Design tokens (color, spacing, radius, type scale, elevation, motion) in
  Tailwind v4 `@theme` variables, keeping the current dark mystical palette.
- Primitive components in `Web/src/UI/ui/`: button, input, textarea, select,
  combobox, dropdown and context menu, dialog, popover, tooltip, tabs, switch,
  slider, toast, scroll area, command palette. Built on Radix primitives in the
  shadcn style (source owned by the repository).
- Lists that can grow (messages, topics, search results, hub events) are
  virtualized.

## Phases

Commit cadence for every step: append the step's planning record to this file
→ implement → run the step's verification → update the step's result record →
commit. Never start the next step with a dirty worktree. Functional steps also
rebuild and deploy through `scripts/deploy-debug.ps1`.

### 0.2.0 — Documentation and version cleanup

Planned in
[DOCUMENTATION_GOVERNANCE_PLAN.md](./DOCUMENTATION_GOVERNANCE_PLAN.md#update-record-020-documentation-restructure-and-version-unification).
No Workbench code changes. Released 2026-10-05 as `v0.2.0`.

### 0.3.0 — Foundation

Order revised while planning step 1 (2026-10-05): topics reference assistants,
so assistants come before the chat cutover; the blob store arrives with its
first user (materials); drawing presets move with the drawing cutover. Each
step adds its own migration.

1. **Chat schema and repository.** Migration `0004_workbench_chat.sql`
   (`workbench_topics`, `workbench_messages`) and a PostgreSQL repository
   over the existing chat domain types. No service or protocol change.
   - Verification: repository tests on isolated schemas;
     `cargo check --workspace`; migration applied by the deployed app.
2. **Assistants replace the chat workspace catalog.** Add
   `workbench_assistants` and the topic foreign key; move
   `ChatWorkspaceCatalog` out of runtime configuration; update
   `BACKEND_PROTOCOL.md`.
   - Verification: settings read/write regression; importer for existing
     catalog entries; protocol gate.
3. **Chat and translation cutover.** Point `WorkbenchChatService` at the
   repository; throttled per-row streaming; importer for `workbench.json`;
   delete `json_workbench.rs`.
   - Verification: service tests for create/send/stream/cancel/restart
     interruption/branch selection; importer test on a copy of the real file;
     app build, deploy, Stardust reliability smoke.
4. **Materials cutover.** Add the blob store helper. Resources, notes and
   knowledge bases move to PostgreSQL and the blob store; keyword retrieval
   moves to SQL with `pg_trgm`; delete `json_stardust_resources.rs`.
   - Verification: ingest, revise, delete, retrieval and restart tests.
5. **Drawing cutover.** Jobs move to PostgreSQL and `DrawingWorkspaceCatalog`
   becomes drawing presets; existing artifacts are adopted by hash; delete
   `json_stardust_drawing.rs`.
   - Verification: the existing job and image survive with byte-identical
     SHA-256; export still works.
6. **Detach coding from the companion.** Remove the coding capabilities from
   the companion dialogue (prompt contract, tool registration, intent
   acceptance cases), the coding-agent settings tab, its settings scope and
   companion notices, and the Tauri or relay command entries that only serve
   it. Delete `service/coding_agent`, `infra/coding_agent` and
   `interface/coding_adapter.rs`; Codex and Claude Code return as hub plugins
   in 0.6. Update `BACKEND_PROTOCOL.md` and `CAPABILITY_INVENTORY.md`. Stardust
   Agent Code is not touched until 0.6.
   - Verification: companion dialogue and agent-runtime tests updated and
     passing; settings and protocol gates; Web build; smoke; no orphaned
     commands, settings keys, capability IDs or translations.
7. **Frontend module registry.** Replace the hard-coded tool list and per-tool
   state in `DialoguePlatform.tsx` with the registry; lazy-load module views.
   - Verification: Web build and gates; rendered navigation suite; bundle size
     recorded.
8. **Design tokens and primitives.** Add the dependencies, tokens and
   `Web/src/UI/ui/` components; migrate existing Workbench views; delete
   `StardustSelect.tsx` and other one-off control shims.
   - Verification: Web build, rendered suites, no remaining native select,
     checkbox or range input in Workbench views.
9. **Retire legacy release-evidence code.** Audit `ops/v3_release.rs`,
   `ops/v4_release.rs`, `ops/lumos_release.rs`, `ops/release_gate.rs` and the
   related smoke binaries. Delete what only proves retired phases; rename what
   still guards live behavior to stable names.
   - Verification: workspace check and tests; npm scripts no longer reference
     removed binaries.

0.3 deliberately does not migrate `json_stardust_agent.rs` (replaced in 0.5)
or `json_stardust_code.rs` and `infra/stardust_code` (rebuilt into the hub in
0.6), so no store is built only to be deleted.

### 0.4.0 — Conversation core

- Icon-rail layout inside 魔女工坊; assistant and topic management (create,
  rename, delete, pin, reorder); restore the last topic and unsent drafts.
- Message-tree operations and multi-model `@` answers with explicit selection.
- Global search over messages (`pg_trgm`) and the `Ctrl+K` command palette.
- Virtualized message list; streaming render without layout jank; token usage
  when the provider reports it; keyboard shortcuts.
- Verification per step: service tests, rendered Workbench suites, smoke.

### 0.5.0 — Tools

- MCP client (`rmcp`): server registry with enable/disable, environment and
  secret handling through existing configuration conventions, and tool listing.
  Each assistant selects its tools.
- Tool-calling loop in Workbench chat. Approval policy and audit go through
  capability governance and `security_audit_log`. Tool calls are message-tree
  rows.
- Web search as a built-in tool; reuse `service/agent/web_search.rs`.
- Merge the Agent workspace into tool-enabled assistants; migrate or retire
  `service/stardust/agent` and `json_stardust_agent.rs`.
- Decide D2 in this phase's record.
- Platform note: stdio MCP servers are child processes. Launch, environment and
  termination go through an explicit platform helper with `supported` /
  `degraded` / `unsupported` reporting.

### 0.6.0 — Coding Hub

1. **Hub domain and storage.** Tasks, runs, inbox items, approvals and result
   summaries in PostgreSQL; the normalized worker event model; task state
   machine with restart recovery (active runs become interrupted; no prompt
   replay).
   - Verification: state-machine and repository tests, including restart and
     stale-answer rejection.
2. **Worker plugins.** Extract the Pi RPC and ACP adapters from
   `infra/stardust_code` behind the worker port. Add plugin manifests,
   detection, optional pinned managed installation and built-in presets
   (D3); custom ACP plugins. Delete DeepSeek-specific code, machinery that no
   default path needs, `json_stardust_code.rs` and `service/stardust/code`.
   - Verification: adapter tests over real stdio with deterministic fixtures;
     a real Pi run in a temporary repository; an ACP fixture run; detection and
     installation failure paths.
3. **Hub MVP (manual orchestration).** Task board, task detail (live
   transcript, inbox, diff, acceptance output), merge and discard, interactive
   mode, parallel runs with a configurable limit. Replaces the Code workspace.
   - Verification: rendered hub suites; smoke with two parallel fixture
     workers; merge, conflict and discard paths on a temporary repository.
4. **Hub as tools.** Register hub operations as governed capabilities and MCP
   tools; add a conductor assistant preset; the desktop companion subscribes to
   hub events for spoken notifications without owning coding state.
   - Verification: tool-loop tests driving fixture workers end to end;
     approval and audit records; companion notification event test.

### 0.7.0 — Knowledge

- Hybrid retrieval: trigram keyword ranking plus local E5 vectors, fused with
  reciprocal rank fusion; embeddings reuse the existing embedder and cache.
- Background indexing with visible progress and failure states; reindexing on
  embedder change.
- Citations with source preview in the right panel; additional formats only
  when a real workflow needs them.

### 0.8.0 — Polish

- Translation, drawing, notes and hub refinements found during use.
- Quick-ask window on a global shortcut (OS shortcut registration behind a
  platform helper).
- Backup and restore: export Workbench tables and referenced blobs to one
  archive, with an optional schedule; verify by restoring into an empty
  database.

### 1.0.0 — Daily-use acceptance

- The user uses the Workbench as the primary AI client, including the Coding
  Hub for real coding work, for at least 14 consecutive days. Friction is
  logged below and fixed or explicitly deferred.
- No open P0/P1 Workbench defects. Version bumped to `1.0.0` and tagged.

## Verification Strategy

- Rust: `cargo check --workspace`; focused `cargo test -p elaina-core` filters
  for the touched services, with repository tests on a disposable PostgreSQL
  database.
- Web: `npm --prefix Web run build` (all gates) plus the affected
  `check:stardust-*` suites, updated as the UI changes. String-only assertions
  do not count as functional proof.
- App: rebuild, deploy with `scripts/deploy-debug.ps1`, run the hidden
  `--reliability-smoke` with Stardust workbench flags extended per step.
- Migrations: importer tests on copies of real files; record source and target
  counts and blob hashes in the step result.
- Coding workers: deterministic local model endpoints and fixture repositories;
  never the user's real repositories or paid model calls in automated checks.
- Visual layout and ergonomics are judged by the user; background evidence does
  not prove them.

## Risks And Rollback

- **Data loss during cutover.** Importers never delete sources; they rename
  them to `*.imported`. Restoring the previous executable plus the renamed
  files is the rollback path until the user removes them.
- **Schema churn.** Add columns through new migrations; never edit an applied
  migration.
- **Scope creep toward Cherry Studio parity.** Features enter a phase only when
  a real workflow needs them; the friction log is the input.
- **External process risk.** MCP servers and coding workers run with the
  user's permissions; launching one is an explicit, audited action, and the UI
  says so.
- **Agent protocol drift.** Pi RPC and ACP evolve. Plugins record the tested
  agent and adapter versions; detection reports an untested version as
  `degraded` rather than failing silently.
- **Coding gap between 0.3 and 0.6.** After 0.3 step 6, the companion can no
  longer start Codex or Claude Code tasks until the hub ships. Accepted: the
  feature is not in daily use, and keeping it would mean migrating code that
  0.6 replaces.
- **Paused debt.** `json_conversation.rs` and the Activity surfaces remain on
  the old route until 时空乱流 resumes; this record names them so they are not
  forgotten.

## Open Decisions

- **D1 — Agent Code shape**: resolved 2026-10-05 as the Coding Hub (Decision 7).
- **D2 — TypeScript tool plugins** (in 0.5): wrap them as an MCP server, or
  keep them as a built-in tool source beside MCP.
- **D3 — Built-in worker presets** (in 0.6): which commonly used agents ship as
  presets, decided after verifying each agent's current protocol support
  (native ACP, maintained ACP adapter, or Pi RPC).

## Post-1.0 Backlog

- Hub: task dependency graphs, a dedicated reviewer agent, automatic retry on
  failed acceptance checks, spending and time budgets.
- Quick-ask hosted by the desktop companion.
- Resume Stardust Activities, including their PostgreSQL migration.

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

## Friction Log

Empty until daily use begins.

## Result Record

Changed: Pending implementation.
Verified: Pending implementation.
Problems encountered: Pending implementation.
Remaining risks: Pending implementation.
Commit: Pending implementation.
