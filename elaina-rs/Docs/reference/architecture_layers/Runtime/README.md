# Runtime Layer

The Runtime layer owns the concrete Elaina OS process model.

`runtime` is used here in the professional "OS runtime host" sense: the process-level execution environment, object host, command router, settings facade, and policy control surface. It is not a hardware kernel, model inference engine, provider client, or storage adapter.

Current implementation:

- `crates/core/src/runtime/mod.rs`
- `crates/core/src/runtime/settings/`
- `crates/core/src/runtime/scheduler_bridge.rs`
- `crates/core/src/runtime/executor.rs`
- `crates/core/src/runtime/readiness_gate.rs`
- `crates/core/src/runtime/helpers.rs`
- `crates/core/src/runtime/tts_scan.rs`

Responsibilities:

- Own `AppRuntime`.
- Route protocol commands to registered objects.
- Expose `settings_read` and `settings_write` scopes.
- Bridge scheduler jobs and LifeIntent records into tasks and action plans.
- Enforce proactive-mode, security, task, and action-plan policy.
- Produce readiness-gate and release-gate runtime views.

Boundary rules:

- Runtime may depend on `interface`, `domain`, `service`, `infra`, `engine`, `renderer`, `plugin`, and `ops`.
- `interface` must not depend on Runtime.
- Domain modules may produce state and intent, but Runtime decides what becomes executable work.
- Tauri command files should remain transport adapters and should call Runtime through the object protocol.

Cleanup status:

- Phase 1 of [CORE_ORGANIZATION_REFACTOR_PLAN.md](../../../archive/CORE_ORGANIZATION_REFACTOR_PLAN.md) moved Runtime out of `interface/runtime`.
- The temporary `interface::runtime` compatibility re-export has been removed. Use `crate::runtime` directly.
