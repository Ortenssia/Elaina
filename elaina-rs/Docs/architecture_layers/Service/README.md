# Service Layer

The Service layer provides reusable abilities behind abstract capabilities and providers.

Current implementation:

- `crates/core/src/service/dialogue`
- `crates/core/src/service/memory`
- `crates/core/src/service/media.rs`
- `crates/core/src/service/speech`
- `crates/core/src/service/vision`
- `crates/core/src/service/providers`
- Registered capabilities for speech synthesis, speech recognition, vision analysis, desktop capture, camera capture, and world book search.
- Runtime-configured providers are exposed through provider descriptors.

Current cleanup note:

- `crates/core/src/domain/life` now owns the v5 internal state model: needs, emotion, energy, time awareness, relationship evolution, internal monologue, and autonomous intentions.
- `crates/core/src/domain/task.rs` now owns tasks and action plans.
- `crates/core/src/service/mod.rs` keeps temporary `service::life`, `service::task`, and `service::memory` compatibility re-exports.
- `crates/core/src/domain/memory` now owns memory context, profile, rules, semantic retrieval, consolidation, and maintenance logic. `scheduler.rs`, diagnostics, and release gates are still transitional placements. The target ownership is `infra/scheduler` and `ops/*`.

## Life OS Service Boundary

`domain/life` is pure state-transition logic. It owns state transitions and deterministic intent generation, but it does not dispatch privileged commands or execute actions directly.

Key objects:

- `LifeEngine`: tick loop, event feedback, persistence, snapshots.
- `LifeState`: persisted state under `Characters/Elaina/World/Life/life_state.json`.
- `NeedVector`, `EmotionVector`, `EnergyLevel`, `TimeContext`, `RelationshipModel`: internal state dimensions.
- `InternalMonologue`: private thought stream, not injected into dialogue by default.
- `LifeIntentState`: active intent queue plus bounded history.
- `LifeIntent`: structured desire record with kind, priority, source state, suggested action, TTL, and status.

Service invariants:

- Life state is deterministic for the same input state and timestamp.
- Memora remains the long-term memory home; Life OS state is character-local runtime state.
- `LifeEngine` may produce `LifeIntent` records, but runtime policy decides whether they become tasks.
- Expired, suppressed, executed, and failed intents move into history.

Planned migration:

- Move remaining direct service calls behind command/capability dispatch.
- Let settings UI discover providers from registry metadata.
