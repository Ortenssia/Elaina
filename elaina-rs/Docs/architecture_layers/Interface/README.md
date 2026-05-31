# Interface Layer

The Interface layer contains stable abstractions shared by every other layer.

Current implementation:

- `Src/Core/interface/object.rs`
- `Src/Core/interface/lifecycle.rs`
- `Src/Core/interface/capability.rs`
- `Src/Core/interface/provider.rs`
- `Src/Core/interface/renderer.rs`
- `Src/Core/interface/repository.rs`
- `Src/Core/interface/command.rs`
- `Src/Core/interface/event.rs`
- `Src/Core/interface/registry.rs`
- `Src/Core/interface/security.rs`

Migration rule:

- New features must first identify which interface they implement.
- Do not add feature-specific logic directly into `App.tsx`, Tauri command files, or repository files.
- Sensitive commands and capabilities must pass through `SecurityGuard` before dispatch. Protected allow/deny decisions are emitted as `SecurityAudit` events and persisted for settings review.
- Static ACL denial may be overridden only by an active persisted `security_grants` record matching command source, target, optional kind, expiry, and scope.
