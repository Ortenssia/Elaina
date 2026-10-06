# Stardust Workbench Roadmap

Status: 0.3 complete on main (2026-10-06, release deferred); 0.4 in progress.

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

Completed records move to
[STARDUST_WORKBENCH_HISTORY.md](../archive/STARDUST_WORKBENCH_HISTORY.md)
when this file nears its 800-line cap; all 0.3 and 0.4 records are there.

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

### 0.5 Plan: Tools

Status: planned (2026-10-06); 0.3.0 and 0.4.0 are complete on main and not
released (the user deferred releases).

Baseline (inspected 2026-10-06):

- Workbench chat answers carry text only; the message tree has user and
  assistant rows.
- The separate Agent workspace (`service/stardust/agent`, JSON store
  `json_stardust_agent.rs`) runs tasks through
  `AgentRuntime::run_explicit_streaming`. Its six read-only tools (time,
  sources, read source, knowledge search, read webpage, web search) are
  registry capabilities executed by `runtime/stardust_agent_tools.rs`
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
5. **Tool selection.** Assistant settings choose tools by source (built-in,
   plugins, MCP servers); the composer toggles web search for the next turn;
   tool-call cards show arguments, results and approval controls.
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

Status: in progress (2026-10-06).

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

Result: pending.

## Friction Log

Empty until daily use begins.

## Result Record

Changed: Pending implementation.
Verified: Pending implementation.
Problems encountered: Pending implementation.
Remaining risks: Pending implementation.
Commit: Pending implementation.
