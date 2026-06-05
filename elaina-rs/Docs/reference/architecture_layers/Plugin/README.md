# Plugin Layer

The Plugin layer hosts optional objects, providers, renderers, and capabilities.

Current implementation:

- `crates/core/src/plugin/manifest.rs`
- `crates/core/src/plugin/runtime.rs`
- Plugin manifests can register declared object, capability, and provider descriptors into `ObjectRegistry`.
- Plugin manifests can declare `runtime_impl` for sidecar-backed runtime implementations.
- Plugin manifests can declare `source_id`, `trusted`, and `permissions` security metadata.
- Loaded plugin descriptors receive the security profile in `extra.plugin`; capability descriptors also receive `extra.permission` when the manifest explicitly declares a reason for that capability.
- Declared plugin permissions can be converted into persistent `security_grants` from the Security settings tab, with optional scope and expiry metadata.

Planned migration:

- Expand plugin discovery/loading from plugin directories.
- Allow provider implementations and character packs to register runtime-bound objects without changing core engine code.
- Add richer grant scopes such as file paths and devices.
