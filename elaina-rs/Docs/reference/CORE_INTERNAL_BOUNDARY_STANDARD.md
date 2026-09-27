# Core Internal Boundary Standard

## Structure and Configuration Refactoring (2026-09-24)

### Plan

Scope: improve project-owned configuration and speech/provider boundaries, then
consolidate remaining repeated configuration/routing definitions where the same
behavior has multiple owners. Preserve existing product behavior and public JSON
contracts unless a documented configuration bug requires correction. Vendor engine
sources and unrelated ongoing E5/character edits are outside the implementation.

Implementation batches (commit each completed batch before continuing):

1. Configuration ownership: use one settings document codec for native/VFS saves,
   move the first-run YAML template out of Rust business code, and share scoped
   skin updates. Verify configuration values survive load/save instead of silently
   reverting to code defaults; preserve unrelated document sections during scoped
   changes.
2. Speech/provider ownership: move reusable provider implementation out of the
   service layer, remove infra-to-service calls, and resolve transport addresses
   and request limits from configuration. Keep local-engine defaults in one owner
   and isolate endpoint-specific caches/weight transitions. Trace activation,
   discovery, synthesis, and prewarm so each uses the same resolved connection.
3. Consolidation: remove duplicated route/configuration decisions found across
   the touched frontend/runtime paths and add focused boundary enforcement for
   the final ownership rules. Keep model/voice-specific semantic constants named
   locally rather than turning every literal into a user setting.

Affected surfaces: core loader, speech service, provider adapters, neutral provider
contracts where needed, runtime settings/activation wiring, and relevant frontend
configuration adapters and regression gates. Existing stable command IDs and
capability IDs remain unchanged.

Path/OS compatibility: keep project-root/VFS path resolution, inject connection
settings instead of machine-specific paths or loopback URLs in request code, and
use portable temporary fixtures. Default endpoints remain backward compatible.

Verification per batch: `cargo check --workspace`, focused executable Rust tests,
changed-file formatting checks, and applicable Web core-boundary/protocol/release
gates. Build the Windows debug Tauri binary for functional changes; if frontend
code changes, rebuild Web assets first. Run all-target Clippy for the completed
refactor and retain existing unrelated warnings without blanket allowances.

Real-run plan: use temporary native/VFS settings and loopback HTTP servers with
non-default ports; test configuration round trips, scoped updates, source/cache
isolation, and failure behavior without live providers or foreground automation.
Run existing speech/catalog regressions against the rebuilt test executable.

Startup sync plan: copy each accepted debug build to the main repository's
`Startup/elaina-tauri-debug.exe` and compare SHA-256. Do not change release or OS
login Startup deployment.

Rollback/follow-up risks: keep batches independently revertible and preserve the
main checkout's existing working changes. Defaults and config compatibility need
explicit tests; moving network code must not alter speech cancellation, WAV
validation, voice identity, or weight-transition serialization. This is a bounded
structural refactor of shared hotspots, not a claim that every legacy module or
third-party engine is fully normalized.

### Results

Batch 1 — configuration document ownership:

- Changed: extracted the private settings codec to `infra/loader/config/document.rs`
  and first-run defaults to `infra/loader/defaults/setting.yaml`. Native and VFS
  saves share the same encoder; scoped skin updates share one YAML transformation.
  `runtime.agent_runtime` and top-level `lumos` now survive load/save. Legacy
  top-level `agent_runtime` is accepted, with the runtime section taking precedence.
- Verified: Windows debug Tauri build, `cargo check --workspace`, all 31 focused
  config tests, targeted formatting, and Web core-boundary/protocol/release gates
  passed. Four new tests cover actual native/VFS round trips, escaped/scoped skin
  updates, invalid documents, backend errors, and configuration precedence.
- Real-run result: the rebuilt test executable wrote and reopened temporary
  settings through both storage adapters; non-default execution limits and Lumos
  settings survived unchanged. No live settings file was modified. Logs:
  `%TEMP%/elaina-structure-config-{build,tests,check}.log`.
- Startup sync: deployed debug binary is 44,571,648 bytes; source/deployment SHA-256
  `B0B57C69DAED79219138E4F2581F7BB5DC2F5515B0496C488F06B8356BEC354B` matches.
- Problems/risks: YAML scoped edits preserve data but serializer formatting may
  replace comments/quoting. Full saves retain the existing typed-document contract;
  unknown extension fields are guaranteed only for scoped updates. Frontend assets
  are unchanged. Combined uncommitted E5 work is not part of this build.
- Commit: `refactor(config): centralize settings codec and preserve runtime policy`.

Batch 2 completed:

- Split the speech provider monolith into infra-owned transport, identity, text,
  assets, and managed-process adapters. Moved WAV parsing/I/O into `infra/audio`;
  playback scheduling reads duration through the speech facade. Removed both
  infra-to-service provider calls and protected the boundary with a tested gate.
- Reused `TtsSynthesisContext` instead of forwarding positional synthesis options.
  Typed connections share pooled HTTP clients with profile-owned request timeouts;
  fallback, prewarm, health checks and GPT/ONNX port arguments use service profiles.
  Preflight and process launch share Python executable resolution.
- Capability caches and GPT transitions now use endpoint identity. Weight updates
  obey request timeouts, encode query values, and invalidate old cache entries
  before partial transitions. API diagnostics truncate on Unicode boundaries.
- Verification: `cargo check -p elaina-core --tests`, `cargo check --workspace`,
  `cargo build -p elaina-tauri`, core-boundary gate/self-test, media-routing,
  protocol and release gates passed. Executable tests: local providers 38 passed,
  speech services 54 passed / 1 pre-existing ignored, WAV 14 passed.
- Real-run evidence: temporary loopback servers exercised non-default ports,
  endpoint-isolated caches, cross-alias serialization, encoded Japanese weight
  names, request timeout, and retry after partial activation failure. Logs:
  `%TEMP%/elaina-structure-{speech*,audio-tests}.log`.
- All-target workspace Clippy completed successfully with existing workspace
  warnings (core lib 121; core tests 167 including duplicates; Tauri 8). Final
  consolidation will remove touched-code warnings where practical.
- Startup sync: debug binary 44,585,984 bytes; source/deployment SHA-256
  `C2CF95FEF88F4906903BEC8B818BE0168B71AD055051B021CE9D2B85CB2D9BC7` matches.
- Problems/risks: media gate initially inspected the old embedded YAML location;
  updated it to inspect the new template and assert loader wiring. Torch
  Style-Bert still reads the bundled engine's `config.yml` port (no CLI override);
  its profile retains the existing default. Real engine startup/audio quality was
  not exercised; no vendor settings or models were changed. Uncommitted E5 work
  remains excluded from the debug artifact.
- Commit: `refactor(speech): separate local TTS adapters and connection policy`.

Batch 3 implementation plan: derive tab/route union types from canonical key
lists, share provider route rebinding (including optional TTS backup), and reduce
capability routing to one metadata owner. Exercise provider rename/delete with
null/absent backup routes and capability warnings through the existing executable
frontend harness. Remove touched-code Clippy findings without broad formatting.
Rebuild Web and debug, run the full frontend build gates and focused Rust suites,
then update this record, synchronize Startup, and commit.

Batch 3 completed:

- Tab and primary route types now derive from their canonical key lists. Provider
  rename/delete share one immutable rebinding function that also handles optional
  `tts_backup`; absent/null backups and unrelated routes retain their shape.
- Collapsed three parallel capability maps into one route metadata table used by
  model ordering and warnings. Backend capability lists remain authoritative.
- Extended the executable frontend harness for rename/delete and arbitrary model
  names across all capability routes. Updated the moved Rust test selector and
  scoped the speech matrix to library tests. Removed four touched-code Clippy
  findings without suppressing lints or changing unrelated files.
- Verification: full `npm run build` (TypeScript, every configured Web gate and
  production Vite assets), `cargo build -p elaina-tauri`, `cargo check --workspace`,
  and `cargo clippy --workspace --all-targets` passed. Focused Rust executable
  suites: settings 31, local providers 38, catalog 35, WAV 14, speech 54 passed
  (172 total; one existing speech test ignored). Engine cancellation/terminal
  event test also passed while running the extended speech matrix.
- Real-run evidence: frontend production modules exercised provider mutations,
  optional backups, immutable settings snapshots and capability ordering/warnings.
  Rust tests exercised temporary settings and local HTTP fixture servers. Logs:
  `%TEMP%/elaina-structure-final-*.log`, `%TEMP%/elaina-structure-web-build.log`.
- Problems resolved: Node's direct TypeScript harness requires explicit `.ts`
  runtime imports; corrected the new policy import and reran the full Web build.
- Remaining verification limits: the extended TTS matrix stops at
  `dialogue_interrupt_records_relationship_once_and_creates_one_cue` because
  `ELAINA_DATABASE_URL` is not configured for PostgreSQL repository tests, before
  exercising application behavior. This unrelated fixture was not changed and no
  live database was used. Matrix log: `%TEMP%/elaina-structure-tts-matrix.log`.
  Clippy remains warning-bearing (core lib 118, core tests 163 including duplicates,
  Tauri 8); Vite retains mixed-import and bundle-size warnings. Actual voice engine
  startup/audio quality and the combined uncommitted E5 work remain unverified.
- Startup sync: final source/deployment SHA-256
  `8CCD226D7695F4F7CD962121762A923313953337B90A4745572AFB6731CCB5ED` matches.
  Rebuilt Web assets were synchronized to the main checkout; index SHA-256
  `EDD5782E19C3AE20F73D1835B858620871F1DFB1E2A06884B9EA71986478C7A3` matches.
- Final gate alignment: the release gate's matrix membership assertion still used
  the old per-provider test name after the test moved to endpoint ownership.
  Updated the exact selector to the renamed executable test; the release gate
  passed on rerun. Production code/assets are unchanged by this correction.
- Commit: `refactor(settings): consolidate route metadata and provider rebinding`.

All three planned implementation batches are complete. This is a bounded cleanup
of shared configuration/speech/settings ownership, not a claim that every legacy
module or vendor engine has been normalized.

Batch 2 implementation refinement: keep the existing managed-local-engine product
contract. Service profiles will own default ports and HTTP request timeouts; typed
connections will be passed into transport adapters and can use non-default
endpoints in executable tests. Process launch, discovery, prewarm, and synthesis
will derive their default addresses from those profiles. Do not add an unrelated
remote-engine lifecycle feature or a second global settings loader. User-tunable
runtime execution policies use the existing settings route repaired in batch 1.

This document is the next-stage standard after the top-level `crates/core` cleanup.

The root module layout is now stable. New work should focus on keeping each internal folder honest: domain code describes the model, engine code advances agent behavior, service code exposes application abilities, runtime code hosts the process, and infra code connects external resources.

Historical cleanup plan: [archive/CORE_ORGANIZATION_REFACTOR_PLAN.md](../archive/CORE_ORGANIZATION_REFACTOR_PLAN.md)

## Current Goal

Keep `crates/core/src` organized around ownership, not history.

```text
interface = stable contracts and cross-layer value types
domain    = durable state, entities, messages, events, tools, emotion, memory, task rules
engine    = agent core: decision loops, state machines, dialogue loop, scheduling logic
service   = application services: chat, memory, voice, plugin, character facades
runtime   = lifecycle host: startup, shutdown, async tasks, event loop, object hosting
infra     = external infrastructure: LLM/TTS/ASR clients, database, files, network, process
renderer  = render state, layout resources, hit testing
plugin    = plugin manifests, discovery, sidecar runtime
ops       = diagnostics, release gates, evidence, smoke helpers
```

Compatibility re-exports are no longer part of the standard. Do not reintroduce `interface::runtime` or `service::{life, task, memory}`.

## Working Metaphor

This metaphor is only a memory aid. The formal ownership rules in this document win when the metaphor is ambiguous.

```text
domain    = body structure and inner rules
engine    = brain: thinking, decisions, state progression, behavior loops
service   = ability pathways: speech, memory, vision, tool use, character-facing abilities
infra     = external organs/devices: LLM, TTS, ASR, database, files, network, process
plugin    = pluggable prosthetics or external modules
renderer  = face and body: expressions, motion, visible state
interface = neural signal protocol: commands, events, DTOs, traits
runtime   = life support and scheduler: startup, event loop, permissions, rhythm
bin       = power button / boot entrypoint
```

## Runtime Naming Note

`runtime` is a professional term for an OS-shaped application, as long as it means the process execution environment and control surface, not a kernel.

In this project, `runtime` means:

- the host that owns `AppRuntime`
- object registry and command dispatch entrypoints
- settings read/write facade
- startup, shutdown, async task hosting, and event loop ownership
- security and proactive-mode policy boundary
- scheduler/task/action execution bridge into engines/services
- readiness and release gate views

It does not mean:

- a hardware kernel
- a device driver layer
- a provider/model inference engine
- a storage adapter

If a future document needs a more explicit phrase, use "OS runtime host" or "runtime control plane." Keep the public object ID `runtime.elaina` stable unless a versioned protocol migration is planned.

## Architecture Views

Do not mix code dependency rules with runtime flow. They answer different questions.

Code dependency rules answer: "Which layer may import which other layer?"

- `interface` is the shared contract base; every layer may import it.
- `domain` may import `interface`.
- `engine` may import `interface`, `domain`, and `service`.
- `service` may import `interface`, `domain`, and `infra`.
- `infra` may import `interface` and, when implementing repositories/adapters, `domain`.
- `runtime` may import `interface`, `domain`, `engine`, `service`, `infra`, `renderer`, `plugin`, and `ops`.
- `renderer` may import `interface` and `domain`.
- `plugin` may import `interface` and `infra`.
- `ops` may import `interface`, `runtime`, `domain`, and `infra`.

Runtime flow rules answer: "How does a command or behavior run?"

- UI/Tauri sends commands, settings requests, or events into `runtime`.
- `runtime` hosts lifecycle, dispatch, policy gates, and event loop work.
- `runtime` dispatches behavior progression to `engine`.
- `engine` applies `domain` rules and asks `service` for application abilities.
- `service` uses `infra` for provider calls, database access, files, network, and processes.
- `engine` returns intents, events, or results to `runtime`.
- `runtime` updates renderer-facing state and emits responses/events outward.

Life OS target split:

```text
domain/life  = needs, emotion, energy, relationship, time, intents, pure rules
engine/life  = Life loop, state machine progression, intent generation orchestration
runtime      = whether intents are allowed to become executable work
infra        = LifeState persistence and external resources
```

## Engine, Runtime, Service Boundary

These three layers must stay separate. They are the most likely to blur.

Short rule:

```text
engine  = what to think or decide
runtime = whether, when, and under whose lifecycle it may run
service = how to perform a concrete application ability
```

Engine owns behavior intelligence:

- decision loops
- state machines
- behavior progression
- dialogue loop orchestration
- Life loop orchestration
- intent generation
- deciding which application abilities are needed

Engine must not own:

- startup/shutdown lifecycle
- global permission gates
- settings facade
- raw provider clients
- database/file/process/network adapters

Runtime owns the OS host and control boundary:

- startup and shutdown
- object registration and command entrypoints
- event loop and async task hosting
- security/proactive policy boundary
- task/action execution admission
- settings facade
- readiness/release gate exposure

Runtime must not own:

- complex behavior rules that belong in `engine`
- pure state models that belong in `domain`
- application ability implementations that belong in `service`
- raw provider/database/file adapters that belong in `infra`

Service owns application abilities:

- chat facade
- memory facade
- voice facade
- vision/media facade
- character-facing abilities
- plugin-facing abilities
- agent tool abilities

Service must not own:

- global lifecycle
- security/proactive policy
- Life state transitions
- task/action scheduling policy
- raw external resource mechanics when they are reusable infra adapters

Ownership test:

```text
Is this deciding what should happen?              -> engine
Is this deciding whether/when/how it is hosted?   -> runtime
Is this performing a named capability?            -> service
Is this calling an external system or storage?    -> infra
Is this changing state rules or data shape?       -> domain
```

Example flow:

```text
runtime receives a UI command
engine/dialogue chooses the dialogue behavior path
service/chat performs the chat ability
infra/provider calls the external LLM API
service/chat returns an application-level reply
engine/dialogue emits behavior result/events
runtime applies policy, updates visible state, and responds outward
```

## Locality Contract

The goal is not "never look at the whole system." The goal is local-first work:

- Most changes should have one obvious primary owner folder.
- A change should expand outward only when it crosses a boundary.
- The boundary crossing should be explicit in imports, DTOs, tests, or docs.
- If a local change requires touching many unrelated folders, the ownership model is probably leaking.

Local-first means:

```text
change pure rules        -> start in domain
change agent behavior    -> start in engine
change app ability       -> start in service
change provider adapter  -> start in infra
change storage/path I/O  -> start in infra
change lifecycle host    -> start in runtime
change command actor     -> start in engine when it is an agent loop, runtime when it is host lifecycle
change render state      -> start in renderer
change plugin runtime    -> start in plugin
change release evidence  -> start in ops
change public contract   -> start in interface and expect wider review
```

Whole-system review is required when a change:

- modifies `interface` contracts, event payloads, command IDs, capability descriptors, provider descriptors, security contracts, or shared DTOs
- changes `runtime` dispatch, settings scopes, security policy, scheduler policy, task/action execution, or readiness/release gate meaning
- changes persistence schema, migration behavior, or paths used outside one adapter
- adds a new dependency direction not listed in this document
- introduces compatibility exports or legacy aliases
- changes frontend/backend protocol payloads
- touches bootstrap object registration
- changes public object IDs such as `runtime.elaina`, `service.memory`, or capability IDs

Local-only review is acceptable when:

- the change stays inside one owner folder
- public protocol payloads do not change
- imports still follow the dependency rules
- tests for that folder cover the behavior
- docs do not advertise a different owner path

If in doubt, prefer a narrow local change plus one explicit boundary adapter over a broad cross-layer edit.

## Change Routing Table

Use this table before editing code:

| Change kind | Primary owner | Usually allowed secondary owners | Must inspect wider system when |
|---|---|---|---|
| Life needs, emotion, relationship, intent rules | `domain/life` | `engine/life`, `runtime/settings/life.rs` for exposure | settings payloads, task creation, or security behavior change |
| Life loop, state machine progression, intent generation orchestration | `engine/life` target | `domain/life`, `infra` for persistence, `service` for optional context | intent semantics, persistence, or runtime policy changes |
| Task/action state model | `domain/task.rs` | `engine/task` target, `runtime/settings/tasks.rs` | persisted task/action schema or command behavior changes |
| Memory scoring/rules/budgets | `domain/memory` | `runtime/settings/memory.rs` | repository models or provider calls are involved |
| Memory embeddings/consolidation/lore generation | `service/memory` target | `infra/providers`, `infra/database` | public `service.memory` behavior or capability schema changes |
| Dialogue loop/state machine | `engine/dialogue` target | `service/chat`, `service/dialogue`, `domain/life` event feedback | protocol events or frontend rendering contracts change |
| Chat prompt/reply application service | `service/chat` or `service/dialogue` | `engine/dialogue`, `infra/providers` | command payloads, provider descriptors, or memory contracts change |
| TTS/ASR/provider implementation | `infra/providers`, `service/voice` facade | `infra/loader/config.rs` | provider descriptors, config schema, or capability IDs change |
| Vision/media capture ability | `service/vision`, `service/media.rs` | `interface/security.rs`, runtime dispatch | permissions or security audit behavior changes |
| Scheduler persistence | `infra/scheduler.rs` | `runtime/scheduler_bridge.rs` | job execution policy changes |
| Config/path loading | `infra/loader` | bootstrap only for wiring | config schema or runtime defaults change |
| Object registration/bootstrap | `infra/loader/bootstrap.rs` | affected owner modules | object IDs, capability IDs, or startup behavior change |
| Settings read/write scope | `runtime/settings` | domain/service/infra owner for data source | frontend DTOs or protocol docs change |
| Security/proactive policy | `runtime`, possibly `service/proactive_os.rs` | `interface/security.rs` for contracts | allow/deny semantics or audit payloads change |
| Renderable backend state | `renderer` | Web binding code | hit-test protocol or render object schema changes |
| Plugin manifest/runtime | `plugin` | `infra`, `runtime` tests | grant/security/source attribution semantics change |
| Release/readiness evidence | `ops` | `runtime/readiness_gate.rs` | version strings or release gate contract changes |

## Folder Work Assignments

Each folder has one cleanup assignment. Do not start broad reshuffles until these assignments are satisfied.

| Folder | Current assignment | Done when |
|---|---|---|
| `interface` | Stay pure and stable. | Import scan shows no concrete-layer imports. |
| `domain` | Pure state and rules; keep memory adapters out. | `domain/life` and `domain/task` stay pure; `domain/memory` no longer imports provider clients or concrete database models. |
| `engine` | Agent core behavior: decision loops, state machines, dialogue loop, scheduling logic. | Engine code advances behavior through domain rules and service abilities without owning provider clients or storage adapters. |
| `service` | Keep application abilities here, not OS lifecycle or raw provider clients. | Service facades can be changed without touching runtime lifecycle except registration/settings exposure. |
| `runtime` | Own lifecycle and host policy without becoming a catch-all. | Runtime hosts and dispatches but delegates agent behavior, app abilities, provider calls, and persistence adapters to their owners. |
| `infra` | Own external resources and keep bootstrap thin. | Bootstrap remains assembly-only; persistence/path/provider changes do not alter business policy. |
| `renderer` | Own backend render state only. | Renderer has no runtime/service/database imports. |
| `plugin` | Keep plugins isolated and auditable. | Plugin invocation preserves source/security context without changing core engine code. |
| `ops` | Observe and validate, do not participate in normal behavior. | No reusable runtime/domain/service module depends on `ops`. |

## Dependency Rules

Allowed dependency direction:

```text
interface <- every layer
domain    -> interface
service   -> interface, domain
infra     -> interface, domain
runtime   -> interface, domain, service, infra, engine, renderer, plugin, ops
engine    -> interface, domain, service
renderer  -> interface
plugin    -> interface, infra
ops       -> interface, runtime, domain, infra
bin       -> runtime, infra, ops
```

Temporary exceptions:

- `domain/memory` may still use `infra::loader::config::MemoryConfig` until memory configuration DTO ownership is normalized. Provider clients and concrete database models are no longer allowed there.
- `infra/loader/bootstrap.rs` may wire runtime, engines, services, providers, renderers, and repositories because it is the composition root.
- Tests may use broader imports when the test is explicitly integration-shaped.

Forbidden in new production code:

- `interface` importing any concrete layer.
- `domain/life` or `domain/task` importing `runtime`, `service`, `infra`, `engine`, `renderer`, `plugin`, or `ops`.
- New compatibility re-exports that hide the real owner path.
- Runtime policy added to `infra/loader/bootstrap.rs`.
- SQL, filesystem mutation, process spawning, or HTTP provider calls inside pure domain modules.
- New `shared`, `mainlayer`, or Rust backend `ui` modules without an explicit ownership review.
- Engine code importing provider clients, database adapters, filesystem paths, or process/network APIs directly instead of going through service/infra boundaries.

## Folder Standards

### interface

Owns:

- Protocol traits and descriptors.
- Shared value types used across multiple layers.
- Event types and EventBus transport.
- Security and registry contracts.

Must not own:

- Runtime settings implementations.
- Business policy.
- Provider clients.
- Persistence adapters.

Acceptance check:

```powershell
rg -n "use crate::(runtime|service|domain|infra|engine|renderer|plugin|ops)::" crates/core/src/interface
```

Expected result: no matches.

### domain

Owns:

- State schemas.
- Deterministic state transitions.
- Pure rule functions.
- Stores that are in-memory policy models.

May depend on:

- `interface`

Should not depend on:

- `runtime`
- `service`
- `infra`
- provider clients
- concrete database models

Current exception:

- `domain/memory` is mostly pure; its remaining exception is the direct `MemoryConfig` import from `infra::loader::config`.

Target `domain/memory` shape:

```text
domain/memory/
  models.rs           # MemoryContext, budgets, scored entries, audit DTOs
  rules.rs            # key sanitation, intimacy rules, matching helpers
  context.rs          # pure assembly from already-loaded inputs
  semantic.rs         # scoring math and stable hashes without provider clients
  profile.rs          # profile DTO projection from neutral source structs
  scheduler.rs        # budgeting and selection rules
```

Adapter targets outside `domain/memory`:

```text
service/memory/       # MemoryService, provider-backed embeddings/consolidation/lore generation
infra/database/       # repository traits and SQLite models
runtime/settings/     # settings_read memory scopes
```

### service

Owns:

- Reusable capabilities.
- Application facades such as chat, memory, voice, plugin-facing abilities, character-facing abilities, and agent tools.
- Capability-level orchestration around domain rules and infra adapters.

May depend on:

- `interface`
- `domain`
- `infra`

Should not own:

- Persistent OS policy.
- Release gates.
- Scheduler storage.
- Domain state transitions that should be deterministic without provider calls.
- Raw external provider clients when those clients are reusable infrastructure adapters.

Watch item:

- `service/proactive_os.rs` currently evaluates proactive-mode behavior with scheduler/security types. Keep it small. If it becomes runtime policy, move it under `runtime`.

### infra

Owns:

- External LLM/TTS/ASR/vision provider clients.
- SQLite repositories and migrations.
- Loader/config/path helpers.
- Scheduler persistence.
- Supervisor/process support.
- VFS support.

May depend on:

- `interface`
- `domain`

Composition-root exception:

- `infra/loader/bootstrap.rs` may depend on runtime, engines, services, renderer, and providers to assemble the process.

Bootstrap rule:

- Bootstrap wires objects together. It must not decide runtime policy, LifeIntent queue behavior, scheduler execution semantics, security grant behavior, or task/action transitions.

### runtime

Owns:

- `AppRuntime`.
- Command dispatch.
- Settings read/write scopes.
- Scheduler and LifeIntent bridges.
- Task/action execution policy.
- Security/proactive-mode enforcement.
- Readiness and release gate views.

Runtime is allowed to be the broadest dependency node. Keep that breadth visible rather than hiding it behind compatibility exports.

### engine

Owns:

- Agent decision loops.
- State machine progression.
- Dialogue loop orchestration.
- Life loop orchestration.
- Scheduling logic and intent generation.
- Behavior-level coordination across domain rules and service abilities.

May depend on:

- `interface`
- `domain`
- `service`

Should not own:

- Raw LLM/TTS/ASR/vision provider clients.
- Database, filesystem, process, or network adapters.
- Persistent OS state.
- Tauri transport.
- Startup/shutdown lifecycle.
- Settings facade.
- Security gate ownership.

Current file placement note:

- `dialogue_engine.rs` and `multimodal_engine.rs` can stay under `engine` if they are treated as behavior loops, not provider clients.
- `expression_resolver.rs` can stay under `engine` if it is treated as behavior/style resolution. If it becomes render-only, move it to `renderer`; if it becomes pure character state rules, move it to `domain`.

### renderer

Owns:

- Renderable objects.
- Layout resources.
- Hit rectangles/zones.
- Render state DTOs.

May depend on:

- `interface`

Should not depend on:

- runtime policy
- services
- database

### plugin

Owns:

- Plugin manifests.
- Discovery.
- Sidecar runtime invocation.

May depend on:

- `interface`
- `infra`

Tests may use runtime to verify end-to-end invocation.

### ops

Owns:

- Diagnostics bundles.
- Release gates.
- Evidence/smoke helpers.
- Soak tests.

May depend on:

- `interface`
- `runtime`
- `domain`
- `infra`

Should not be imported by reusable domain or service modules.

## Memory Boundary Closure Plan

The major memory boundary split is closed for provider and database ownership. The next cleanup should remove the remaining configuration DTO dependency from `domain/memory` without changing memory behavior.

### Phase M1: Separate Pure Models

Move or confirm these types are independent from repository/provider clients:

- Memory context DTOs.
- Budget structs.
- Scored lore entries.
- Audit/profile DTOs.
- Sanitization and matching helpers.

Acceptance:

- Pure model/rule files import only `std`, third-party pure crates, and `crate::interface`.
- Existing memory tests still pass.

### Phase M2: Keep Provider-Backed Work Out

Provider-dependent functions belong in service/infra adapters:

- Embedding-backed semantic retrieval that calls `OpenAiCompatClient`.
- Memory consolidation prompts.
- Lore generation prompts.
- Maintenance/audit prompt calls.
- `MemoryService` object/capability wrapper.

Target owner:

```text
crates/core/src/service/memory/
```

Acceptance:

- `domain/memory` no longer imports `crate::service::providers`.
- `MemoryService` remains registered as `service.memory`.
- World-book search behavior stays compatible.

### Phase M3: Keep Repository Input DTOs Neutral

Stop pure domain logic from depending on concrete `infra::database::models`.

Options:

- Move cross-layer memory DTOs into `interface`.
- Or define neutral domain DTOs and map database models to them in service/infra adapters.

Acceptance:

- `domain/memory` no longer imports `crate::infra::database::models`.
- Repository adapters remain behind `infra/database`.

### Phase M3.5: Normalize Memory Config Ownership

Move the pure fields needed by memory budgeting into an interface/domain DTO, or pass them into domain functions as plain values.

Acceptance:

- `domain/memory` no longer imports `crate::infra::loader::config::MemoryConfig`.
- Loader-owned config remains in `infra/loader`.
- Existing memory scheduler tests continue to pass.

### Phase M4: Tighten Settings Ownership

Keep settings transport in runtime:

- `runtime/settings/memory.rs` reads memory state.
- It may call service/domain/infra APIs, but should not contain memory scoring or provider prompt logic.

Acceptance:

- `runtime/settings/memory.rs` is dispatch/formatting glue.
- Core tests and protocol checks pass.

## Documentation Rules

When moving or renaming core modules, update:

- `Docs/archive/CORE_ORGANIZATION_REFACTOR_PLAN.md` if the historical cleanup notes need an addendum
- this document
- the affected `Docs/architecture_layers/*/README.md`
- `Docs/PRERELEASE_CHECKLIST.md` if release-gate or readiness paths change
- `Docs/reference/LIFE_OS_TECHNICAL.md` or roadmap docs if Life OS paths change

Avoid documenting temporary compatibility paths as if they are permanent. If a compatibility path is introduced, write:

- why it exists
- what imports still use it
- what removes it
- which validation gate proves it is safe to delete

## Speech WAV Quality Review (2026-09-24)

Scope: Review-driven hardening of WAV parsing and TTS chunk assembly. Keep
the change inside the speech service and preserve provider pause schedules.

Affected surfaces: `service/speech/tts_wav.rs`, its regression tests, and
existing speech-service executable tests. No protocol, settings, dependency,
or persistence schema changes.

Path/OS compatibility check: Use byte-oriented Rust parsing and checked
integer conversions on both 32-bit and 64-bit platforms. Tests use generated
audio and temporary directories, with no real provider, audio playback, or
foreground desktop interaction.

Implementation steps:
1. Reproduce malformed WAV acceptance, incompatible format merging, and
   fixed-pause arithmetic overflow with focused regression tests.
2. Validate RIFF bounds, format/frame metadata, and compatible sample formats.
   Reuse format validation for disk-cache headers without loading waveforms.
3. Consolidate fixed and scheduled pause assembly behind one checked path;
   preserve the historical single-chunk and trailing-pause semantics.
4. Verify valid PCM/float data, format mismatches, padding, and error paths.

Verification: Run focused WAV tests, serial speech-service tests,
`cargo check --workspace`, `cargo clippy --workspace --all-targets`,
`cargo build -p elaina-tauri`, and the core-boundary gate. Record existing
warnings separately from new findings.

Real-run plan: Run the rebuilt speech test executable against generated WAVs
and the existing offline cache/lifecycle fixtures. Verify sample bytes, pause
durations, malformed-input rejection, and supervised fixture lifecycle.

Startup sync plan: Sync a successful verified debug Tauri executable into the
repository-root `Startup/elaina-tauri-debug.exe`; do not replace the release
artifact. Use the isolated worktree because the main worktree contains
uncommitted memory work that currently fails compilation.

Rollback/follow-up risks: Revert this isolated change if a provider relies on
malformed WAV headers. Actual provider sound quality and non-Windows execution
remain outside this offline verification. Initial review also found 15 unused
frontend value exports and four unused type exports; defer those to a separate
frontend change.

Format references: [RIFF chunk boundaries and padding](https://learn.microsoft.com/en-us/windows/win32/xaudio2/resource-interchange-file-format--riff-)
and [WAVEFORMATEX frame metadata](https://learn.microsoft.com/en-us/windows/win32/api/mmreg/ns-mmreg-waveformatex).

### Review Findings and Result

Changed:
- P2: Equal frame sizes previously allowed incompatible channel counts,
  integer/float encodings, and extensible speaker layouts to be merged.
  Compare validated format metadata before joining audio.
- P2: Missing format chunks, invalid frame metadata, out-of-bounds RIFF data,
  and partial frames could reach playback/duration paths. Validate those inputs
  and reuse bounded format-header validation for disk-cache entries.
- P2: Fixed-pause assembly used unchecked arithmetic and allocated a separate
  silence buffer. Both entry points now use the checked assembler and reject
  oversized RIFF output before allocation, retaining the original pause policy.
- P2: Unsigned 8-bit silence used the wrong sample value and odd data chunks
  lacked padding. Correct silence and padding, and refresh an existing `fact`
  sample count after assembly.
- Added 12 regression tests (14 WAV tests in total), including PCM/float,
  extensible formats, cache files, every truncation of a sample payload,
  unknown chunks, single-chunk validation, and fixed/scheduled pause behavior.

Verified:
- Before the production fix, the first 10 WAV tests produced six failures,
  including a caught integer-overflow panic. Afterward, those tests passed.
- `cargo test -p elaina-core --lib service::speech:: -- --test-threads=1`:
  101 passed, zero failed, one intentionally ignored subprocess fixture.
  `ELAINA_ROOT` pointed to the original checkout for existing character assets;
  cache writes and supervised processes used disposable fixtures.
- `cargo check --workspace`: passed on Windows x64.
- `cargo build -p elaina-tauri`: passed (debug); the existing unchanged
  frontend distribution was copied into the isolated worktree for embedding.
- `npm --prefix Web run check:core-boundaries`: passed, zero boundary debt.
- Default `cargo clippy --workspace --all-targets` remains blocked by two
  pre-existing `unused_io_amount` errors in model-catalog tests
  (`model_catalog.rs:983,1317`). A command-only rerun with
  `-- -A clippy::unused_io_amount` passed; no diagnostics remain in
  `tts_wav.rs`. No repository lint rule was weakened. Existing warnings in
  other modules remain.
- `rustfmt --edition 2021 --check crates/core/src/service/speech/tts_wav.rs`
  and `git diff --check`: passed.

Real-run result: Speech-service executable tests verified offline cache hits,
corrupt-cache rejection, repeated unload/wake cycles, active-provider
protection, and generated waveform contents. The final post-build run passed
101 tests with zero failures and one subprocess fixture intentionally ignored,
in 19.10 seconds. No live synthesis, playback, or foreground app control ran.

Startup sync result: Copied the verified 44,481,024-byte debug executable into
the original repository's `Startup/elaina-tauri-debug.exe`. Source and deployed
SHA-256 matched:
`E6FEB5E22BD5DF5057BEBC8D5020DCAF33999247CEA35AAA5189A226E71B317C`.
The release executable was not rebuilt or replaced.

Problems encountered:
- The original checkout's uncommitted `local_e5.rs` fails compilation because
  a diagnostic formats a result containing `Worker`, which lacks `Debug`.
  This review preserved that work and built from the committed baseline in
  an isolated worktree instead.
- The isolated worktree lacks ignored character assets. Two existing speech
  tests initially failed, then passed with the original resource root.
- The broader `check:tts-regression` matrix passed its first two behavior
  cases, then stopped at a runtime repository test requiring
  `ELAINA_DATABASE_URL`. No live database was provisioned or changed.
- One intermediate extended-format regression exposed an invalid channel
  mask accepted by the first implementation; that validation is now covered.

Remaining risks/follow-up: This is a focused speech-quality pass, not a clean
bill of health for the entire repository. Address the local-E5 compilation
blocker, model-catalog test I/O lint errors, existing Clippy debt, and 19 unused
frontend exports separately. Live-provider sound quality, compressed WAV
formats, and execution on other operating systems were not verified. The
verified debug artifact excludes the unrelated uncommitted memory changes.

Commit: `fix(speech): validate and unify WAV chunk assembly`.

## Model Catalog Quality Review (Round 2, 2026-09-24)

Scope: Harden model-catalog refresh and persistence against oversized or
partially invalid inventories, and repair the existing HTTP test fixtures that
block default Clippy. Keep ownership in `infra/providers/model_catalog.rs`.

Affected surfaces: Internal HTTP response parsing, atomic catalog persistence,
and local HTTP/file regression fixtures. Preserve public DTOs, schema version,
source identity, empty-inventory semantics, and capability inference.

Path/OS compatibility check: Use runtime-selected catalog paths, portable Rust
I/O, loopback ports selected by the OS, bounded async reads, and temporary files.
Reuse the clean isolated worktree from round 1 because the original checkout's
uncommitted local-E5 implementation remains unable to compile.

Implementation steps:
1. Reproduce oversized persisted writes and malformed successful refreshes.
2. Reject persisted payloads above the existing reader limit before replacing
   the file; propagate durability errors without publishing an in-memory draft.
3. Bound HTTP response bytes, validate the entire advertised inventory, and
   reject invalid IDs or excessive model counts before replacing known data.
4. Consolidate HTTP fixture request reads with bounded complete-header handling
   and check response writes, removing the two `unused_io_amount` errors.
5. Add focused regressions for failed refresh preservation, valid empty lists,
   exact limits, fragmented HTTP input, and persisted rollback/reopen behavior.

Verification: Focused model-catalog executable tests; `cargo check --workspace`;
default `cargo clippy --workspace --all-targets` without lint exceptions;
`check:model-catalog`, `check:core-boundaries`, formatting and diff checks;
debug Tauri build. Execute all Cargo commands from the Rust workspace so its
bounded build-cache configuration applies.

Real-run plan: Run the rebuilt catalog test executable against loopback HTTP
servers and disposable on-disk catalogs. Assert old models, status, timestamps,
and persisted contents after rejected refreshes; reopen the catalog after a
rejected oversized write. No external provider or live database is needed.

Startup sync plan: Copy a verified debug Tauri executable into the original
repository-root `Startup/elaina-tauri-debug.exe` and compare SHA-256. Keep the
release artifact and unrelated uncommitted source changes intact.

Rollback/follow-up risks: Providers returning partly malformed inventories will
now report a refresh failure and retain old data. This deliberately avoids
publishing a partial inventory as complete. Existing unrelated warnings and
database-dependent tests remain separate from this focused pass.

### Round 2 Findings and Result

Changed:
- P2: Catalog writes could exceed the existing 4 MiB reader limit, leaving a
  file that failed to reopen on restart. Reject the serialized draft before
  creating/replacing the temporary file, and propagate `sync_all` errors.
  Failed persistence does not publish the in-memory draft.
- P2: HTTP 200 responses containing blank IDs or a mixture of valid/invalid
  entries could be published as an empty or partial inventory. Parse every
  entry fallibly and preserve the previous models and successful-fetch
  timestamp when refresh reports failure. Valid empty arrays still clear the
  advertised inventory.
- P2: HTTP response bodies had no byte limit, and lists beyond 2,000 entries
  were silently truncated later. Enforce the existing 4 MiB/2,000 limits
  before publishing; bound both known-length and chunked HTTP responses.
- P2: HTTP test fixtures assumed one socket read was a complete request and
  two reads failed default Clippy. Share bounded complete-header reading,
  detect EOF, and check ordinary fixture response writes. No lint exception
  or repository-wide warning suppression was introduced.
- Added five regression tests covering actual loopback HTTP, exact size/count
  boundaries, malformed inventories, disk rollback/reopen, fragmented request
  headers, and premature EOF.

Verified:
- Before the production fix: 22 catalog tests passed and four new regression
  tests failed, confirming each reproduced failure rather than a hypothetical
  concern.
- `cargo test -p elaina-core --lib infra::providers::model_catalog::tests --
  --test-threads=1`: 26 passed, zero failed (Windows x64, 1.75 seconds).
- `cargo check --workspace`: passed.
- `cargo build -p elaina-tauri`: debug build passed; reused the unchanged
  frontend distribution from round 1.
- Default `cargo clippy --workspace --all-targets`: passed without an allow
  flag; no diagnostics in `model_catalog.rs`. Unrelated existing warnings
  remain (122 core-library warnings and additional test/shell warnings).
- `npm --prefix Web run check:model-catalog`: passed executable UI regressions
  for source isolation, selection, optional routes, media guards/races,
  refresh, persistence payloads, and rendering.
- `npm --prefix Web run check:core-boundaries`: passed with zero boundary debt.
- File-scoped `rustfmt --check` and `git diff --check`: passed.

Real-run result: The catalog test executable verified HTTP response handling
and disposable disk catalogs without a provider account or live database.
The final post-build run passed all 26 tests in 1.77 seconds. Only local
loopback requests and disposable catalog files were used.

Startup sync result: Deployed the verified 44,498,432-byte debug executable to
the original repository's `Startup/elaina-tauri-debug.exe`; source and deployed
SHA-256 matched:
`985FF468AD5D7989579FDCCB20B67E3599F0FE87EA2AFF76C92CF672D0D23137`.
The release executable was left intact. This artifact includes the committed
round 1 and round 2 changes, excluding unrelated uncommitted memory work.

Problems encountered: The original checkout still contains the unchanged,
uncommitted local-E5 compilation blocker recorded in round 1, so verification
used an isolated checkout of the committed code. One test rebuild took about
14 minutes; the executed test scenarios themselves completed in under two
seconds. No source or test bypass was used to address the delay.

Remaining risks/follow-up: Providers returning malformed/oversized inventories
now surface a refresh failure and retain prior data. Real provider endpoints
and other operating systems were not exercised. Default Clippy no longer has
the two test I/O errors, but broad warning debt and unused frontend exports
remain. A separate retry-policy review should address `needs_refresh` using
the last successful `fetched_at` timestamp for failure cooldown; this round
keeps the persisted DTO and refresh scheduling policy unchanged.

Commit: `fix(models): reject incomplete and oversized catalog updates`.

## Review Checklist For Core Changes

Before a core organization change is called complete:

- [ ] The change has a primary owner folder from the Change Routing Table.
- [ ] Any secondary owner touched is explained by an explicit boundary crossing.
- [ ] Whole-system review triggers were checked; if any trigger applies, affected docs/protocol/tests were reviewed.
- [ ] No new compatibility re-export was added without a removal plan.
- [ ] `interface` has no concrete-layer imports.
- [ ] `domain/life` and `domain/task` remain free of runtime/service/infra imports.
- [ ] Any new `domain/memory` dependency is either pure or listed as part of the memory split exception.
- [ ] Bootstrap remains assembly-only.
- [ ] Docs point to current paths, not historical paths.
- [ ] CodeGraph or `rg` confirms old owner paths are gone from source.
- [ ] Validation gates pass.

Minimum validation:

```powershell
cargo check --workspace
cargo test -p elaina-core -- --test-threads=1
npm run check:protocol
npm run check:release-gate
```

Full validation:

```powershell
npm run build
npm run smoke:readiness
npm run smoke:v4-release
```

Known note:

- Parallel `cargo test -p elaina-core` may still be affected by shared runtime state. Prefer `-- --test-threads=1` for organization cleanup validation unless test isolation is part of the change.
