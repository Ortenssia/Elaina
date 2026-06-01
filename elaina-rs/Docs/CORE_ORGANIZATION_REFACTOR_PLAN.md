# Core Organization Refactor Plan

## Purpose

`crates/core` has outgrown the early object-architecture folder layout. The current code still compiles and the architecture concepts are useful, but several folders now describe history more than responsibility:

- `service/` contains reusable services, domain models, runtime OS modules, release gates, scheduler state, task kernels, and agent tools.
- `interface/runtime/` contains concrete runtime implementation instead of only interface contracts.
- `service/life` and `service/task` are domain kernels, not generic services.
- `mainlayer`, `shared`, and `ui` are very small placeholder layers whose current value is unclear.

This document is the migration plan for turning the Rust core layout into a structure that matches how the system actually works today.

## Current Snapshot

Current root modules:

```text
crates/core/src/
  database/
  domain/
  engine/
  eventbus/
  interface/
  loader/
  mainlayer/
  plugin/
  renderer/
  runtime/
  service/
  shared/
  supervisor/
  ui/
  vfs/
```

Largest responsibility clusters observed:

| Area | Current path | Issue |
|---|---|---|
| Runtime OS | `runtime/` | Phase 1 moved concrete command dispatch, scheduler bridge, executor, readiness gate, and settings handlers out of `interface`. A short-term `interface::runtime` compatibility re-export remains. |
| Life OS | `domain/life/` | Phase 2 moved persistent state, emotion, needs, rhythm, relationship, monologue, and intents out of `service`. |
| Task/action kernel | `domain/task.rs` | Phase 2 moved task records, action plans, stores, default steps, and artifact references out of `service`. |
| Scheduler kernel | `service/scheduler.rs` | Owns scheduler jobs and persistence logic. This is infrastructure/runtime support, not a reusable service. |
| Agent tools | `service/agent/` | Mixes capability tool schema, filesystem/world artifacts, web reader/browser cache, and direct helper implementations. |
| Release/diagnostics | `service/release_gate.rs`, `v3_release.rs`, `v4_release.rs`, `diagnostics.rs` | Operational gates and diagnostic snapshots are runtime/ops surfaces, not business services. |
| Event bus | `eventbus/` | Phase 2.5 merges it into `interface/` — it is the shared pub-sub transport, not a standalone architectural layer. |
| UI state | `ui/` | Mostly tiny backend DTO/state helpers; not a real UI layer. |
| Main/shared placeholders | `mainlayer/`, `shared/` | Too small to justify their own architectural layers in current form. |

## Target Layout

Target structure:

```text
crates/core/src/
  interface/          # Shared foundation: traits, value types, event types, and EventBus transport.
                      # This is the ONLY module all other layers may depend on.
    object.rs
    lifecycle.rs
    capability.rs
    provider.rs
    renderer.rs
    repository.rs
    command.rs
    event.rs
    protocol.rs
    registry.rs
    security.rs
    semantic_events.rs
    character.rs
    event_types.rs    # AppEvent, DialogueEvent, MultimodalEvent, UiEvent (moved from eventbus/)
    bus.rs            # EventBus — broadcast channel, emit, subscribe, with_context (moved from eventbus/)
    bus_mirror.rs     # legacy event → ObjectEvent mirroring adapter (moved from eventbus/)
  runtime/            # AppRuntime implementation, command dispatch, settings scopes, gates, executor bridge.
  domain/             # Stateful business/domain kernels.
    life/
    task/
    memory/
  service/            # Reusable capability implementations and provider-facing services.
    dialogue/
    speech/
    media/
    vision/
    providers/
    agent/
  infra/              # Persistence, loading, scheduler storage, supervisor, filesystem/VFS support.
    database/
    loader/
    scheduler/
    supervisor/
    vfs/
  engine/             # Active actors/orchestrators registered as AppObject command handlers.
  renderer/           # Render-state objects, layout resources, hit-test renderables.
  plugin/             # Plugin manifests and runtime discovery.
  ops/                # Diagnostics, release gates, smoke/evidence helpers.
```

The goal is not to create more folders for their own sake. Eight top-level modules, each explainable in one sentence without "and also." The rule is:

```text
interface = shared foundation — protocol traits, event types, EventBus transport (importable by ALL layers)
runtime   = how the Elaina OS routes commands and policy
domain    = durable state and rules
service   = reusable abilities
infra     = external resources, filesystem, database, process, scheduler storage
engine    = active command-processing actors
renderer  = render-state objects, layout resources, hit-test regions
plugin    = plugin manifests and runtime discovery
ops       = validation, diagnostics, release evidence
```

## Module Move Map

Execution status:

- Phase 1 is implemented in the current worktree: `crates/core/src/runtime` exists, `lib.rs` exposes `pub mod runtime`, and `interface/mod.rs` only keeps a compatibility `interface::runtime` re-export.
- Phase 2 is implemented in the current worktree: `crates/core/src/domain` exists, `domain/life`, `domain/task.rs`, and `domain/memory` are the primary module paths, and `service/mod.rs` only keeps compatibility re-exports.
- Phase 2.5 (eventbus merge) is implemented: `eventbus/` no longer exists as a top-level module; its content is split into `interface/event_types.rs`, `interface/bus.rs`, and `interface/bus_mirror.rs`. All `crate::eventbus::*` imports updated to `crate::interface::*` across the workspace.
- Phase 3 (settings split) is implemented: `runtime/settings/` contains 11 files — `mod.rs` (dispatch), `read.rs`/`write.rs` (thin delegation), plus 8 scope modules (`config.rs`, `character.rs`, `memory.rs`, `scheduler.rs`, `tasks.rs`, `diagnostics.rs`, `life.rs`, `release.rs`).
- Phase 4 (infra consolidation) is implemented: `loader/`, `supervisor/`, `vfs/`, and `scheduler` all moved into `infra/`. Bulk path updates via sed across workspace.
- Phase 5 (ops extraction) is implemented: diagnostics, release_gate, v3_release, v4_release, soak_tests moved from `service/` to `ops/`.
- Phase 6 (placeholder cleanup) is implemented: `mainlayer/`, `shared/`, `ui/` removed as dead code (zero importers).
- Import policy enforcement: cross-cutting value types (`LoreEntry`, `ParsedReply`, `HitZone`, `HitRect`, `OutfitVoiceGroups`, `ExpressionMap`, `OutfitDescriptor`, `CharacterDescriptor`, `VoiceDescriptor` etc.) lifted into `interface/`. `interface/` layer now has zero imports from `service`, `database`, `infra`, `runtime`, or `domain`.

### Phase 1: Restore Interface Purity

Move concrete runtime implementation out of `interface`.

```text
interface/runtime/mod.rs        -> runtime/mod.rs        [done]
interface/runtime/settings.rs   -> runtime/settings.rs   [done]
interface/runtime/scheduler.rs  -> runtime/scheduler_bridge.rs [done]
interface/runtime/executor.rs   -> runtime/executor.rs   [done]
interface/runtime/gate.rs       -> runtime/readiness_gate.rs [done]
interface/runtime/helpers.rs    -> runtime/helpers.rs    [done]
interface/runtime/tts_scan.rs   -> runtime/tts_scan.rs   [done]
interface/runtime/tests.rs      -> runtime/tests.rs      [done]
```

Keep in `interface/`:

```text
object.rs
lifecycle.rs
capability.rs
provider.rs
renderer.rs
repository.rs
command.rs
event.rs
protocol.rs
registry.rs
security.rs
semantic_events.rs
character.rs
```

Compatibility strategy:

- Add `pub mod runtime;` at the crate root.
- Update imports from `crate::interface::runtime::AppRuntime` to `crate::runtime::AppRuntime`.
- Temporarily re-export runtime from `interface` only if needed for a small transition window:

```rust
pub use crate::runtime::*;
```

Acceptance:

- `cargo check --workspace`
- `cargo test -p elaina-core -- --test-threads=1`
- No behavior changes.

### Phase 2: Promote Domain Kernels

Move stateful kernels out of `service/`.

```text
service/life/         -> domain/life/   [done]
service/task.rs       -> domain/task.rs [done]
service/memory/       -> domain/memory/ [done]
```

Notes:

- `domain/life` should continue to own `LifeEngine`, `LifeState`, emotion, needs, energy, relationship, time awareness, monologue, and intents.
- `domain/task` should own `TaskRecord`, `ActionPlan`, stores, default action steps, and artifact references.
- `domain/memory` should own memory profile/context/rules/semantic scheduling logic.
- Database repository traits should still live in `database/mod.rs` until a separate repository-domain cleanup is planned.

Compatibility strategy:

- Update internal imports from `crate::service::life` to `crate::domain::life`.
- Update internal imports from `crate::service::task` to `crate::domain::task`.
- Consider short-lived re-exports under `service` only for low-risk migration:

```rust
pub use crate::domain::life;
pub use crate::domain::task;
```

Acceptance:

- `cargo check --workspace`
- `cargo test -p elaina-core -- --test-threads=1`
- Readiness gate still reports `object-architecture-v5.5.0`.

### Phase 2.5: Merge eventbus Into interface

`eventbus/` is a shared pub-sub transport that every layer imports. Its consumers span runtime, engine, service, loader, and supervisor — the same access pattern as `interface/`. Keeping it as a separate top-level module creates an unnecessary 10th layer. Since `interface/` is defined as "the shared foundation importable by all layers," eventbus belongs inside it.

Move:

```text
eventbus/mod.rs     -> interface/bus.rs        [EventBus struct, emit, subscribe, with_context]
eventbus/mirror.rs  -> interface/bus_mirror.rs  [legacy event → ObjectEvent mirroring]
```

Also extract event type definitions into a dedicated module:

```text
eventbus/mod.rs (AppEvent, DialogueEvent, MultimodalEvent, UiEvent enums)
  -> interface/event_types.rs
```

Keep in `interface/` additionally:

```text
event_types.rs     # AppEvent, DialogueEvent, MultimodalEvent, UiEvent
bus.rs             # EventBus struct + impl
bus_mirror.rs      # mirror_legacy_event conversion logic
```

Compatibility strategy:

- Update all `use crate::eventbus::*` imports to `use crate::interface::*` across the crate.
- Remove `pub mod eventbus;` from `lib.rs`.
- Keep a short-term re-export in `interface/mod.rs` if needed:

```rust
pub mod eventbus {
    pub use super::event_types::*;
    pub use super::bus::*;
}
```

Acceptance:

- `cargo check --workspace`
- `cargo test -p elaina-core -- --test-threads=1`
- `npm run check:protocol`
- No behavior changes.
- Top-level module count reduces by one.

### Phase 3: Split Runtime Settings By Scope

`runtime/settings.rs` is one of the highest-risk concentration points. Split by settings scope and write action group, not by arbitrary line count.

Target:

```text
runtime/settings/
  mod.rs
  read.rs
  write.rs
  config.rs
  character.rs
  memory.rs
  scheduler.rs
  tasks.rs
  diagnostics.rs
  life.rs
  release.rs
```

Rules:

- `mod.rs` owns the public `handle_settings_read` and `handle_settings_write` dispatch.
- Scope-specific files own helpers for one domain only.
- No scope module should mutate unrelated domain state.

Acceptance:

- Existing `settings_read` and `settings_write` payloads remain wire-compatible.
- `npm run check:protocol` still passes after frontend verification.

### Phase 4: Move Infrastructure Out Of Service

Move non-business infrastructure into `infra`.

```text
database/             -> infra/database/
loader/               -> infra/loader/
supervisor/           -> infra/supervisor/
vfs/                  -> infra/vfs/
service/scheduler.rs  -> infra/scheduler.rs
```

Potential compromise:

- Keep `database/` at top level if the churn is too wide; it is already well understood.
- Move scheduler first because its current location causes test-state confusion with runtime behavior.

Acceptance:

- Database migrations and repository tests still pass.
- Scheduler state path remains `Characters/Elaina/World/Runtime/scheduler_state.json`.
- Parallel test flake around `idle_proactive_greeting` is investigated or explicitly quarantined.

### Phase 5: Move Operational Gates

Move diagnostics and release evidence out of `service`.

```text
service/diagnostics.rs   -> ops/diagnostics.rs
service/release_gate.rs  -> ops/release_gate.rs
service/v3_release.rs    -> ops/v3_release.rs
service/v4_release.rs    -> ops/v4_release.rs
service/soak_tests.rs    -> ops/soak_tests.rs
src/bin/*_smoke.rs       -> keep in bin/, import ops modules
```

Acceptance:

- `npm run smoke:readiness`
- `npm run smoke:v4-release`
- `npm run check:release-gate`

### Phase 6: Rationalize Small Placeholder Layers

Review these after the major moves:

```text
mainlayer/
shared/
ui/
```

Likely outcomes:

- `mainlayer/runtime_descriptor.rs` moves into `runtime/descriptor.rs` or is removed if unused.
- `shared/ids.rs` moves into `interface/protocol.rs` or `runtime/helpers.rs` depending on actual ownership.
- `ui/` backend DTOs move into `renderer/`, `runtime/presentation/`, or frontend Web if they are not needed by Rust.

Acceptance:

- No top-level folder remains only as a vague architecture label.
- Every top-level folder can be explained in one sentence without "and also".

## Import Policy After Migration

Allowed dependency direction:

```text
interface <- everyone (traits, value types, event types, EventBus — the shared foundation)
domain    -> interface
service   -> interface, domain
infra     -> interface, domain
runtime   -> interface, domain, service, infra, engine, renderer, plugin, ops
engine    -> interface, domain, service
renderer  -> interface
plugin    -> interface, infra
ops       -> interface, runtime, domain, infra
```

Disallowed:

- `interface` importing `runtime`, `service`, `domain`, or `infra`. Only standard library and third-party crate imports allowed.
- `domain` importing concrete `runtime`.
- `service` owning persistent OS policy.
- `runtime` logic being added under `interface`.

## Test And Validation Gates

Minimum gates after each phase:

```text
cargo check --workspace
cargo test -p elaina-core -- --test-threads=1
npm run check:protocol
```

Full gates before calling the reorganization complete:

```text
cargo check --workspace
cargo test -p elaina-core -- --test-threads=1
npm run build
npm run smoke:readiness
npm run smoke:v4-release
```

Known current test risk:

- `cargo test -p elaina-core` can fail in parallel when runtime tests share scheduler/Life OS persisted state. The cleanup should either isolate test runtime paths or mark the affected tests serial. Do not treat this as a feature regression without reproducing under `--test-threads=1`.

Known current formatting risk:

- `cargo fmt --check` has existing drift in multiple Rust files. The reorganization should avoid mixing large move commits with broad formatting commits. Run format-only cleanup as its own explicit pass.

## Migration Rules

- One phase per PR/commit group.
- No behavior changes in pure move phases.
- Prefer Rust module re-exports during transition over giant all-at-once import churn.
- Do not split a file solely because it is long; split by ownership boundary.
- Each moved module must have a clear new owner folder and a short reason in the commit message.
- Update CodeGraph after large moves and trust CodeGraph for symbol impact once the watcher catches up.

## Immediate Next Actions

1. Move `interface/runtime` to `runtime`. ✅ (done)
2. Move stateful kernels out of `service/` into `domain/`. ✅ (done)
3. Merge `eventbus/` into `interface/` — reduce top-level module count and consolidate shared-foundation code under one roof.
4. Split `runtime/settings.rs` by settings scope.
5. Move operational gates from `service` to `ops`.
6. Move infrastructure (scheduler, database, loader, supervisor, vfs) into `infra/`.
7. Revisit `mainlayer`, `shared`, and `ui` and remove placeholder layers that no longer earn their place.

