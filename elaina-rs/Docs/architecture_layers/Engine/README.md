# Engine Layer

The Engine layer contains active orchestrators that consume commands and emit events.

Current implementation:

- `Src/Core/engine/dialogue_engine.rs`
- `Src/Core/engine/multimodal_engine.rs`

Planned migration:

- Add a common `EngineObject` adapter.
- Add correlation IDs for every engine task.
- Ensure every started task ends as `finished`, `failed`, or `cancelled`.

