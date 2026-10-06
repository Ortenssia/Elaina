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
when this file nears its 800-line cap; all 0.3 records and 0.4 steps 1–3 are
there.

### 0.4 Plan: Conversation Core

Status: planned (2026-10-06); 0.3.0 is complete on main and not released yet
(the user deferred the release).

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

### 0.4 Step 6: `@` Models

Status: in progress (2026-10-06).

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

Result: pending.

## Friction Log

Empty until daily use begins.

## Result Record

Changed: Pending implementation.
Verified: Pending implementation.
Problems encountered: Pending implementation.
Remaining risks: Pending implementation.
Commit: Pending implementation.
