# Stardust Workbench Roadmap

Status: 0.3, 0.4, 0.5 and 0.6 complete on main (2026-10-07; releases
deferred by the user); next: 0.7 Knowledge.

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
[0.7 plan record](#07-plan-knowledge):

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
when this file nears its 800-line cap; all 0.3–0.6 records and the 0.4
follow-ups are there.

### 0.7 Plan: Knowledge

Status: planned (2026-10-07); 0.3–0.6 are complete on main, releases
deferred by the user.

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

## Friction Log

Empty until daily use begins.

## Result Record

Changed: Pending implementation.
Verified: Pending implementation.
Problems encountered: Pending implementation.
Remaining risks: Pending implementation.
Commit: Pending implementation.
