# Stardust Workbench Roadmap

Status: 0.3, 0.4 and 0.5 complete on main (2026-10-07; releases deferred by
the user); 0.6 Coding Hub in progress.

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
the D3 decision are in the [0.6 plan record](#06-plan-coding-hub):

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

## Post-1.0 Backlog

- Hub: task dependency graphs, a dedicated reviewer agent, automatic retry on
  failed acceptance checks, spending and time budgets.
- Quick-ask hosted by the desktop companion.
- Serve hub operations to external MCP clients.
- Resume Stardust Activities, including their PostgreSQL migration.

## Step Records

Completed records move to
[STARDUST_WORKBENCH_HISTORY.md](../archive/STARDUST_WORKBENCH_HISTORY.md)
when this file nears its 800-line cap; all 0.3, 0.4 and 0.5 records and the
0.4 follow-ups are there.

### 0.6 Plan: Coding Hub

Status: planned (2026-10-07); 0.3–0.5 are complete on main, releases
deferred by the user.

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

## Friction Log

Empty until daily use begins.

## Result Record

Changed: Pending implementation.
Verified: Pending implementation.
Problems encountered: Pending implementation.
Remaining risks: Pending implementation.
Commit: Pending implementation.
