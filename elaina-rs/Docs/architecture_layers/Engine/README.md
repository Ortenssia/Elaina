# Engine Layer

The Engine layer contains active orchestrators that consume commands and emit events.

Current implementation:

- `crates/core/src/engine/dialogue_engine.rs`
- `crates/core/src/engine/multimodal_engine.rs`
- `engine.dialogue` command handling for dialogue text/audio flows
- `engine.multimodal` command handling for multimodal input flows

Current rules:

- Engines consume versioned commands and emit object events.
- Long-running or accepted async engine work must end with exactly one terminal object event.
- Life OS is not an Engine layer object today; it is service state owned by `AppRuntime` and exposed through runtime settings scopes.

Planned migration:

- Keep engine command handlers thin around orchestration.
- Push reusable behavior into services and capabilities.
