# Interface Layer

The Interface layer contains stable abstractions shared by every other layer.

Current implementation:

- `crates/core/src/interface/object.rs`
- `crates/core/src/interface/lifecycle.rs`
- `crates/core/src/interface/capability.rs`
- `crates/core/src/interface/provider.rs`
- `crates/core/src/interface/renderer.rs`
- `crates/core/src/interface/repository.rs`
- `crates/core/src/interface/command.rs`
- `crates/core/src/interface/event.rs`
- `crates/core/src/interface/registry.rs`
- `crates/core/src/interface/security.rs`

Current cleanup note:

- Concrete runtime implementation now lives in `crates/core/src/runtime`.
- `crates/core/src/interface/mod.rs` keeps a short-term `interface::runtime` compatibility re-export. Remove that re-export after downstream imports have migrated to `crate::runtime`.

## Runtime Protocol Surface

`runtime.elaina` is the protocol owner for OS-level state reads and mutations. Current Life OS reads are:

- `settings_read { scope: "life_state" }`
- `settings_read { scope: "internal_monologue", limit, kind }`
- `settings_read { scope: "life_intents", limit }`

The runtime owns the bridge from service state to executable work:

```text
LifeEngine pending intents
  -> AppRuntime::enqueue_life_intents
  -> TaskRecord(source = "runtime.life_intent")
  -> ActionPlan
  -> executor
  -> LifeIntent history update
```

The interface layer policy boundary is important: `LifeEngine` can decide what Elaina wants, but `AppRuntime`, `ProactiveMode`, `SecurityGuard`, tasks, and action plans decide what is allowed to happen.

Migration rule:

- New features must first identify which interface they implement.
- Do not add feature-specific logic directly into `App.tsx`, Tauri command files, or repository files.
- Sensitive commands and capabilities must pass through `SecurityGuard` before dispatch. Protected allow/deny decisions are emitted as `SecurityAudit` events and persisted for settings review.
- Static ACL denial may be overridden only by an active persisted `security_grants` record matching command source, target, optional kind, expiry, and scope.
