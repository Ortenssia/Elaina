# Loader Layer

The Loader layer loads configuration, descriptors, character resources, plugins, skins, and runtime paths.

Current implementation:

- `crates/core/src/infra/loader/config.rs`
- `crates/core/src/infra/loader/env.rs`
- `crates/core/src/infra/loader/paths.rs`
- `crates/core/src/infra/loader/persona.rs`
- `crates/core/src/infra/loader/bootstrap.rs`
- `crates/core/src/renderer/load_layout.rs`

Current rules:

- Bootstrap creates `AppRuntime`, registers objects/capabilities/providers, and wires persistent paths.
- Loader code may resolve character, skin, provider, plugin, and runtime paths.
- Loader code must not own runtime business rules such as LifeIntent policy, scheduler execution, or task/action transitions.

Planned migration:

- Add descriptor loading for characters, outfits, voices, expressions, backgrounds, and behavior profiles.
- Keep bootstrap as assembly code only; do not add runtime policy there.
