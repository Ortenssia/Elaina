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
when this file nears its 800-line cap; 0.3 steps 1-8 are there.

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

## Friction Log

Empty until daily use begins.

## Result Record

Changed: Pending implementation.
Verified: Pending implementation.
Problems encountered: Pending implementation.
Remaining risks: Pending implementation.
Commit: Pending implementation.
