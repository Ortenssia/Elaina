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
- **D2 — TypeScript tool plugins**: resolved 2026-10-06 in 0.5 step 3; they
  stay a governed tool source beside MCP.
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
when this file nears its 800-line cap; all 0.3 and 0.4 records, the 0.4
follow-ups and finished 0.5 steps are there.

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

Status: in progress (2026-10-07).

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

Result: pending.

## Friction Log

Empty until daily use begins.

## Result Record

Changed: Pending implementation.
Verified: Pending implementation.
Problems encountered: Pending implementation.
Remaining risks: Pending implementation.
Commit: Pending implementation.
