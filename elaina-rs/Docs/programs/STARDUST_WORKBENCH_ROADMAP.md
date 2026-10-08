# Stardust Workbench Roadmap

Status: 0.3 to 0.7 complete on main (2026-10-08; releases deferred by the
user); next: 0.8 Polish.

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
  `hub_runs`, `hub_run_events`, `hub_inbox` and `hub_worker_plugins`. Exact
  columns are fixed in each step's record.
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
  discovery stay behind explicit platform helpers (`infra/hub_worker`:
  `process.rs`, `paths.rs`, `platform.rs`), reporting `supported`,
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

Order revised while planning (2026-10-07): the worker port and plugins come
before the hub service, the Code workspace is deleted when the hub view
replaces it, and the companion gets its own step. Steps, verification and
the D3 decision are in the [0.6 plan record](../archive/STARDUST_WORKBENCH_HISTORY.md#06-plan-coding-hub):

1. Hub domain and storage.
2. Worker port and adapters.
3. Worker plugins.
4. Hub service and protocol.
5. Hub view, replacing the Code workspace.
6. Hub as tools.
7. Companion notices.
8. Acceptance.

### 0.7.0 — Knowledge

- Hybrid retrieval: trigram keyword ranking plus local E5 vectors, fused with
  reciprocal rank fusion; embeddings reuse the existing embedder and cache.
- Background indexing with visible progress and failure states; reindexing on
  embedder change.
- Citations with source preview in the right panel; additional formats only
  when a real workflow needs them.

Steps, verification and the D4 decision are in the
[0.7 plan record](../archive/STARDUST_WORKBENCH_HISTORY.md#07-plan-knowledge):

1. Shared embedder.
2. Chunk vectors.
3. Background indexing.
4. Hybrid retrieval.
5. Knowledge view and citations.
6. Acceptance.

### 0.8.0 — Polish

- Translation, drawing, notes and hub refinements found during use.
- Quick-ask window on a global shortcut (OS shortcut registration behind a
  platform helper).
- Backup and restore: export Workbench tables and referenced blobs to one
  archive, with an optional schedule; verify by restoring into an empty
  database.

Steps and the D5 and D6 decisions are in the
[0.8 plan record](#08-plan-polish):

1. Backup archive.
2. Restore into an empty Workbench.
3. Backup schedule and settings.
4. Global shortcut helper.
5. Quick-ask window.
6. Refinements from the friction log.
7. Acceptance.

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
- **D2 — TypeScript tool plugins**: resolved 2026-10-06 in 0.5 step 3; they
  stay a governed tool source beside MCP.
- **D3 — Built-in worker presets**: resolved 2026-10-07 in the 0.6 plan: Pi
  (Pi RPC), Claude Code and Codex (maintained ACP adapters) and Gemini CLI
  (native ACP); other ACP agents are custom plugins.
- **D4 — Knowledge embedders**: resolved 2026-10-07 in the 0.7 plan: the
  local E5 model only; provider embeddings are in the backlog.
- **D5 — Quick ask**: resolved 2026-10-08 in the 0.8 plan: a small window
  on a configurable shortcut (default Ctrl+Shift+Space) that asks one
  chosen assistant and keeps each question as a topic.
- **D6 — Backup scope**: resolved 2026-10-08 in the 0.8 plan: every
  Workbench table except derived vectors, plus the registered blobs;
  restore only into an empty Workbench of the same schema.

## Post-1.0 Backlog

- Hub: task dependency graphs, a dedicated reviewer agent, automatic retry on
  failed acceptance checks, spending and time budgets.
- Quick-ask hosted by the desktop companion.
- The desktop companion calling hub tools (it announces hub moments).
- Serve hub operations to external MCP clients.
- Knowledge embeddings from a provider's `/embeddings` route (sends
  documents to the provider; one adapter behind the embedder port).
- Resume Stardust Activities, including their PostgreSQL migration.

## Step Records

Completed records move to
[STARDUST_WORKBENCH_HISTORY.md](../archive/STARDUST_WORKBENCH_HISTORY.md)
when this file nears its 800-line cap; all 0.3–0.6 records, the 0.4
follow-ups and the 0.7 plan and step records are there.

### 0.8 Plan: Polish

Status: in progress (2026-10-08); 0.3–0.7 are complete on main, releases
deferred by the user.

Baseline (inspected 2026-10-08):

- Workbench data is 21 `workbench_` tables in PostgreSQL plus files in the
  content-addressed blob store (`Data/Runtime/Stardust/blobs/`), each live
  file registered in `workbench_blobs`. Nothing exports or restores them;
  the importers only read legacy JSON. The `zip` and `flate2` crates are
  already dependencies. Assistant tool grants live in `security_grants`,
  outside the Workbench tables.
- Global shortcuts: `tauri-plugin-global-shortcut` registers only the
  companion's Ctrl+Space in `companion_shortcuts.rs`, whose plugin handler
  serves that one shortcut and reports `supported` or `unsupported`.
  Managed windows are `settings`, `platform` and `provider_setup`.
- The friction log is empty: no refinement has been reported from daily
  use yet.

D5 decision (quick ask): a small frameless window on a configurable global
shortcut (default Ctrl+Shift+Space; Alt+Space belongs to Windows and
Ctrl+Space to the companion). It asks one chosen assistant with that
assistant's default models; each question becomes a topic under it, so
the answer can be continued in the Workbench, and the window offers to
open it there. Esc hides the window.

D6 decision (backup scope): an archive holds every `workbench_` table
except `workbench_chunk_embeddings` (derived; the indexer refills it) and
the registered blob files, with a manifest of the app version, migration
ids, row counts and blob hashes. Restore loads an archive only into an
empty Workbench whose migration ids equal the archive's; anything else is
refused with the reason, so a restore can never merge into or overwrite
data. Tool grants are not included (they are granted again on use).

Design decisions:

- Table rows travel as `row_to_json` lines and return through
  `json_populate_record`, so column types round-trip without per-table
  code; restore orders tables by their foreign keys, read from the
  catalog, inside one transaction, and writes blob files before it
  commits.
- The schedule (off, daily, weekly), the directory and how many archives
  to keep are Workbench settings; a runtime task makes a due backup at
  start and then hourly checks, and prunes older archives it made.
- A platform helper owns global shortcuts: several named shortcuts behind
  the one plugin handler, each with its own status (registered, in use by
  another program, unsupported); the companion moves onto it.
- The quick-ask window is a managed window (`quick_ask`) built from the
  existing chat client; it streams the answer like the chat view.

Steps (each: plan record, verify, update the record, commit; deploy and the
smoke after every step that changes the app):

1. **Backup archive.** The export (manifest, tables, blobs) and
   `stardust_backup_create` writing it to a chosen directory.
2. **Restore.** `stardust_backup_restore` into an empty Workbench, with the
   checks above and verification of counts and hashes before commit.
3. **Schedule and settings.** The schedule task, retention and the Global
   settings section (back up now, schedule, directory, restore with
   confirmation).
4. **Global shortcut helper.** The shared registry, the companion moved
   onto it, statuses reported to the settings.
5. **Quick-ask window.** The window, its shortcut and assistant setting,
   streaming, open in the Workbench.
6. **Refinements.** Translation, drawing, notes and hub items from the
   friction log; with an empty log the step records that nothing was
   reported.
7. **Acceptance.** Every 0.8 bullet with evidence; status docs.

Verification: core tests on isolated schemas (an archive round trip from a
populated schema into a fresh one, compared row by row and by blob hash;
refusals for a non-empty Workbench, another schema and a corrupted
archive; retention); the shortcut registry's tests; Web suites for the
backup settings and the quick-ask window against mocks; Web build with all
gates; deploy; the smoke (a backup and a restore into a disposable schema,
the quick-ask window's command path). Automated checks never write
outside the disposable roots.

Rollback/follow-up risks:

- An archive of a large library can reach the size of its blobs; the
  settings show it and the schedule keeps a bounded number.
- Restoring a backup from an older or newer app version is refused, not
  migrated; restoring then means the matching version.
- A shortcut that another program holds stays unregistered and the
  settings say so.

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

## Friction Log

Empty until daily use begins.

## Result Record

Changed: Pending implementation.
Verified: Pending implementation.
Problems encountered: Pending implementation.
Remaining risks: Pending implementation.
Commit: Pending implementation.
