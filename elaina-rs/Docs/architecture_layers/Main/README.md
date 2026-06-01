# Main Layer

The Main layer owns application bootstrapping, runtime lifecycle, object registration, command routing, and process-level state.

Current implementation:

- `crates/core/src/loader/bootstrap.rs`
- `crates/core/src/runtime`
- `crates/tauri/src/lib.rs`

Current cleanup note:

- The concrete runtime implementation has moved from `crates/core/src/interface/runtime` to `crates/core/src/runtime`. The remaining cleanup plan is tracked in [../../CORE_ORGANIZATION_REFACTOR_PLAN.md](../../CORE_ORGANIZATION_REFACTOR_PLAN.md).

## Runtime Lifecycle

`AppRuntime` owns process-level orchestration:

- object and capability registration
- command routing
- scheduler ticks
- LifeEngine ticks
- task/action-plan stores
- readiness and release-gate state

The v5 Life OS tick runs alongside the scheduler tick. `AppRuntime::tick_life_engine()` updates `LifeEngine`, collects pending `LifeIntent` records, and passes them through proactive-mode policy before creating normal task/action work.

Main-layer rule:

- Bootstrap and Tauri adapters should wire runtime services together, not own Life OS, scheduler, task, or UI business rules.

Planned migration:

- Keep bootstrap orchestration behind `AppRuntime`.
- Make Tauri commands call runtime-level command routing instead of scattered state.
- Rename this conceptual layer to `runtime` in Rust module paths; keep "Main" as a documentation concept only if it remains useful.
