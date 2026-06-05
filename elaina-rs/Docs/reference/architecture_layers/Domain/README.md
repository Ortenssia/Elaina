# Domain Layer

The Domain layer owns durable state models and business rules that are not merely reusable provider services.

Current implementation:

- `crates/core/src/domain/life`
- `crates/core/src/domain/task.rs`
- `crates/core/src/domain/memory`

Responsibilities:

- Own state schemas and deterministic state transitions.
- Model user-facing OS concepts such as Life OS needs, emotion, relationship, intentions, tasks, and action plans.
- Remain independent from concrete Tauri transport and frontend state.
- Expose data structures that Runtime can turn into executable work.

Current domains:

- `domain/life`: currently contains `LumosEngine`, `LifeState`, needs, emotion, energy, time awareness, relationship evolution, internal monologue, and autonomous intentions.
- `domain/task`: `TaskRecord`, `ActionPlan`, step state, task/action stores, default action steps, and world-artifact references.
- `domain/memory`: memory context assembly, profile snapshots, rules, semantic retrieval, consolidation, maintenance, and `MemoryService`.

Boundary rules:

- Domain may depend on `interface`.
- Domain should not depend on concrete Runtime.
- Domain should not directly dispatch privileged commands.
- Runtime decides whether domain state becomes a scheduler job, task, action plan, or protocol command.
- Services may use domain types when implementing capabilities, but should not own domain policy.

Cleanup status:

- Phase 2 of [CORE_ORGANIZATION_REFACTOR_PLAN.md](../../../archive/CORE_ORGANIZATION_REFACTOR_PLAN.md) moved Life OS, task/action kernels, and memory domain logic out of `service`.
- The temporary `service::life`, `service::task`, and `service::memory` compatibility re-exports have been removed.
- `domain/task` is domain-shaped. `domain/life` should split `LumosEngine` orchestration into `engine/life` when Life OS is next structurally touched. `domain/memory` is still a mixed boundary because it directly uses repository/config infrastructure and OpenAI-compatible provider clients; that should be split into pure memory rules plus service/infra adapters in a later pass.
