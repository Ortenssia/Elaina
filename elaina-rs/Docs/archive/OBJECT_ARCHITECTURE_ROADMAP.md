# Elaina Rust Object Architecture Roadmap

Archived note: this is a historical object-architecture migration route. The
current authority is [OBJECT_ARCHITECTURE_STATUS.md](../OBJECT_ARCHITECTURE_STATUS.md)
and [CORE_INTERNAL_BOUNDARY_STANDARD.md](../reference/CORE_INTERNAL_BOUNDARY_STANDARD.md).

## 1. Goal

This project is moving from a feature-stack architecture to an object-system architecture.

The long-term goal is:

- Keep files small enough to reason about.
- Make features replaceable through interfaces instead of hard-coded branches.
- Let new providers, renderers, characters, inputs, outputs, and knowledge sources be added as objects.
- Prevent UI state, Tauri commands, database code, and model calls from becoming coupled again.

The design target is:

```text
Elaina is a runtime of registered AppObject instances.
Each object can expose capabilities, lifecycle hooks, render regions, repositories, providers, or event handlers.
```

## 2. Core Principles

- Abstract first, implementation second.
- Objects communicate by commands and events.
- UI renders object state; it does not own business rules.
- Engines orchestrate; services provide capabilities; repositories persist state.
- Concrete providers are plugins behind provider interfaces.
- Renderable objects define their own hit regions, so transparent areas do not block the desktop.

## 3. Stable Top-Level Concepts

```text
Interface  - shared traits and value objects
Main       - runtime, lifecycle, registry, command routing
Engine     - active orchestrators
Service    - reusable abilities
Loader     - object/config/resource loading
Renderer   - visual objects and hit regions
Database   - repositories and migrations
Plugin     - optional object/capability/provider packages
UI         - presentation only
Shared     - shared utilities and DTOs
```

Folders are named in PascalCase (e.g. Core, Tauri, Web, Docs, Src), and the conceptual boundaries above are mandatory.

## 4. Object Model

Every major unit should map to one or more abstract object roles:

```text
AppObject
  RuntimeObject
  EngineObject
  ServiceObject
  ProviderObject
  RenderableObject
  InputObject
  OutputObject
  KnowledgeObject
  StateObject
  PluginObject
```

Examples:

```text
Elaina character     -> RenderableObject + StateObject
Speech bubble        -> RenderableObject + OutputObject
Chat input           -> InputObject
Microphone           -> InputObject
Camera               -> InputObject + CapabilityObject
Desktop screenshot   -> CapabilityObject
TTS provider         -> ProviderObject + CapabilityObject
World book           -> KnowledgeObject + Repository-backed object
Timed roast          -> EngineObject
```

## 5. First Implementation Target

The first version must introduce the abstract skeleton without breaking current behavior:

- `crates/core/src/interface/object.rs`
- `crates/core/src/interface/lifecycle.rs`
- `crates/core/src/interface/capability.rs`
- `crates/core/src/interface/provider.rs`
- `crates/core/src/interface/renderer.rs`
- `crates/core/src/interface/repository.rs`
- `crates/core/src/interface/command.rs`
- `crates/core/src/interface/event.rs`
- `crates/core/src/interface/registry.rs`

This phase does not rewrite existing features yet. Existing services will later be adapted into these interfaces.

## 6. Migration Phases

### Phase 1: Abstract Skeleton

Deliverables:

- Add interface module.
- Add object registry.
- Add command and event envelopes.
- Add capability/provider/renderer/repository traits.
- Compile successfully with no behavior change.

Acceptance:

- `cargo check` passes.
- Existing Tauri commands still compile.
- No feature is removed.

### Phase 2: Runtime and Command Bus

Deliverables:

- Add `AppRuntime`.
- Add `ServiceRegistry`.
- Tauri commands call runtime objects instead of directly touching scattered state.
- Define typed command kinds for dialogue, media, settings, and window operations.

Acceptance:

- Commands are thin adapters.
- Runtime owns lifecycle and object registration.

### Phase 3: Event Protocol Upgrade

Deliverables:

- All backend events use a stable envelope:

```text
event_id
source
target
kind
correlation_id
payload
timestamp
```

- Dialogue turns use correlation IDs.
- Every started operation must end with `finished`, `failed`, or `cancelled`.

Acceptance:

- No UI state can remain locked after failed model/TTS/ASR calls.
- Consecutive dialogue turns cannot pollute each other.

### Phase 4: Renderer Object System

Deliverables:

- Character, bubble, toolbar, camera preview become renderable objects.
- Render layers publish hit regions.
- Click-through uses render hit regions instead of CSS-only guesses.

Acceptance:

- Transparent window regions pass through reliably.
- Hidden objects do not block mouse input.

### Phase 5: Provider and Capability Plugins

Deliverables:

- TTS, ASR, vision, world book search, desktop capture, camera capture are capabilities.
- Concrete implementations are providers.
- Settings UI reads available providers from registry metadata.

Acceptance:

- Adding a new TTS or vision backend does not require editing the main dialogue flow.

### Phase 6: Descriptor-Driven Characters

Deliverables:

- Characters, outfits, voices, expressions, backgrounds, and behavior profiles load from descriptors.

Example:

```text
Assets/Characters/Elaina/
  object.toml
  render.toml
  voice.toml
  expressions.toml
  wardrobe.toml
  background.toml
  behavior.toml
```

Acceptance:

- New character assets can be added without changing core engine code.

## 7. File Size Rules

- React component: target under 250 lines, hard limit 400 lines.
- Controller/ViewModel: target under 300 lines, hard limit 500 lines.
- Rust service: target under 300 lines, hard limit 500 lines.
- Repository: target under 300 lines.
- Type/DTO files may be longer but must not contain business logic.

If a file exceeds the hard limit, the next feature touching it must split it first.

## 8. Development Rule

Before adding a feature, answer:

```text
What AppObject is this?
What Capability does it expose?
What Provider implements it?
Does it render?
Does it need persistence?
What commands and events does it use?
```

If the answer is unclear, the feature should not be added directly to `App.tsx`, a Tauri command file, or a database file.

## 9. Current OS Baseline

As of the `object-architecture-v2.0.0` line, the Rust refactor has crossed the threshold from feature stack to personal role OS baseline.

The system currently has:

- Object protocol: versioned command/result/event envelopes.
- Runtime registry: objects, capabilities, providers, renderables, repositories, and plugins.
- Readiness gate: kernel-level self-check over required objects, capabilities, ledgers, scheduler, service surface, plugin invocation, memory layers, and active character health.
- Character OS: descriptor-driven character discovery, active character switching, outfits, expressions, hit zones, lore scope, and persona fragments.
- Memory OS profile: episodic, semantic, preference, procedural, relationship, and lore layers.
- Security ledger: protected capability checks, audit log, scoped grants, expiry, and plugin invocation preservation.
- Task kernel: durable tasks, action plans, step state, executor, and async terminal-event waiting.
- Scheduler: startup, interval, idle, and manual jobs with persisted policy under `Characters/Elaina/World/Runtime/scheduler_state.json`.
- Service supervisor: managed Python-backed speech services with status, restart/recover, and log-tail access.
- OS Console: operator cockpit for readiness, scheduler, task/action queues, memory, character, TTS services, security audit, and grants.

Current practical completion estimate as of `object-architecture-v5.8.0`:

- Architecture baseline: about 95%.
- Life OS release-candidate scope: about 90%.
- Local coding-agent and social-connector foundation: about 80%.
- Mature daily-use OS: about 65-70%.

The remaining gap is not "more primitives"; it is product maturity: external QQ/social smoke, dedicated mobile app pairing and event streaming, MCP server extraction, stronger isolation modes, installer/update polish, and longer soak evidence.

## 10. Road To Mature Daily OS

### v2.1: Daily-Use Entry And Diagnostics

Focus: make the current kernel usable without reading source files.

Deliverables:

- First-run setup wizard for model provider, TTS provider, active character, voice services, plugin permissions, and scheduler policy.
- OS Console diagnostics export with readiness gate, scheduler state, service logs, task/action queues, security audit, active character health, and recent protocol failures.
- Readiness gate repair hints, not only boolean checks.
- Clear operator controls for failed services and failed action plans.

Acceptance:

- A clean environment can reach `readiness_gate.ready = true` through guided setup.
- If the system is not ready, the UI says which subsystem is broken and what the next repair action is.
- Failed TTS services can be restarted or recovered from the OS Console.

### v2.2: Protocol Closure

Focus: make object protocol the only system boundary.

Deliverables:

- Route remaining raw frontend invokes, especially managed-window open/close, through protocol commands.
- Treat legacy `dialogue-event`, `multimodal-event`, and `ui-event` as adapters only.
- Add strict lifecycle handling for cancellation and timeouts.
- Ensure every started operation emits exactly one terminal event.
- Extend protocol boundary checks so new code cannot bypass `CommandBus`.

Acceptance:

- No feature code calls Tauri `invoke` directly except protocol transport shims.
- User interruption maps to `cancelled` with preserved correlation IDs.
- Operation busy state cannot remain stuck after provider failure, cancellation, or timeout.

### v2.3: Interaction Pipeline Maturity

Focus: make role output deterministic, speakable, and extensible.

Deliverables:

- Complete and document the reply pipeline for display text, voice text, mood, action, expression, and lore signals.
- Ensure TTS never receives action text, narrator text, inner voice, malformed Japanese, Chinese fallback, or punctuation-only content.
- Add deterministic lore/world-info injection order.
- Move expression/motion state into a dedicated expression controller.
- Add skin/outfit keywords for scoped lore and expression overrides.

Acceptance:

- Renderer, TTS, memory, and expression systems consume separate fields rather than parsing display text.
- Outfit and scene context can influence lore and expressions without hard-coded branches.

### v2.4: Proactive Personal OS

Focus: make the OS safely proactive.

Deliverables:

- Scheduler policies for startup self-check, daily memory consolidation, idle greeting, visual follow-up, and user-defined recurring tasks.
- Safe auto-execution for trusted low-risk jobs; approval gates for sensitive jobs.
- Focus, quiet, companion, and maintenance modes.
- Task/action-plan timeline in the OS Console.

Acceptance:

- The system can create, execute, audit, and persist useful daily tasks without frontend hand-holding.
- Proactive behavior respects current mode, user activity, capability permissions, and scheduler policy.

### v2.5: Reliability And Recovery

Focus: survive long-running use.

Deliverables:

- Soak tests for dialogue provider, TTS service supervisor, camera capture, desktop capture, scheduler loop, plugin grants, and database persistence.
- Service supervisor restart limits, degraded state, recovery attempts, and log rotation.
- SQLite backup/restore and migration verification.
- Corrupt scheduler-state recovery.
- Diagnostics bundle suitable for bug reports.

Acceptance:

- Overnight idle runs do not leak tasks, leave busy states stuck, or grow logs without bounds.
- Failed services become visible, recoverable, and audited.
- Database and scheduler state can recover from common local corruption cases.

### v3.0: Mature Daily Role OS

Focus: a non-developer can install, configure, use, update, diagnose, and trust the system.

Deliverables:

- Installer and update path.
- Permission center for plugins and sensitive capabilities.
- Multi-character and multi-profile management.
- Stable backup, restore, and migration flow.
- Release gate covering Rust compile, Rust tests, frontend build, protocol boundary, runtime readiness, and at least one soak suite.

Acceptance:

- A clean install becomes usable without editing config files.
- Routine failures are repairable from the UI.
- The system can run as a daily companion OS rather than a development build.

## 11. Immediate Engineering Priorities (updated v5.8.0)

Already closed by the v2.3.0 hardening pass:

- [x] Close dialogue/model/TTS cancellation with canonical `cancelled` events. → `Arc<AtomicBool>` cancel flag + `cancel_current_stream()` in `DialogueService`.
- [x] Fix `sqlite_memory.rs` Mutex poisoning (26 `.lock().unwrap()` → `lock_conn()` recovery). File is still oversized and needs splitting when next touched.

Remaining priorities:

- Maintain the Rust core organization cleanup tracked in [CORE_ORGANIZATION_REFACTOR_PLAN.md](./CORE_ORGANIZATION_REFACTOR_PLAN.md): the root-module cleanup, compatibility re-export removal, Life split, Memory split, and provider relocation are done; next work is only residual boundary drift control.
- Audit large high-churn files when touched, but split them only when responsibilities are mixed or local reasoning has become difficult. File length alone is not a release blocker.
- Keep managed-window and other frontend operations behind protocol/window-shell shims; route any new raw invoke surface through the established command boundary.
- Execute the next productization loop: real QQ sandbox smoke, paired mobile-device identity, LAN/event streaming design, and outbound status reply hardening.
- Plan MCP JSON-RPC server extraction after the current local adapter contract remains stable through external connector smoke.
- Plan stronger isolation modes for high-risk coding-agent sessions: WSL, sandboxed worktrees, or remote execution.
