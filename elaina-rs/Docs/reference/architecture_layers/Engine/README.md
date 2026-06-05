# Engine Layer

The Engine layer owns the agent's behavior loops: decision logic, state machines, dialogue loop orchestration, scheduling logic, Life loop orchestration, and behavior-level coordination across domain rules and service abilities.

Engine is not the OS lifecycle host and not the external provider layer.

Current implementation:

- `crates/core/src/engine/dialogue_engine.rs`
- `crates/core/src/engine/multimodal_engine.rs`
- `crates/core/src/engine/expression_resolver.rs`
- `engine.dialogue` command handling for dialogue text/audio flows
- `engine.multimodal` command handling for multimodal input flows

Current rules:

- Engines consume versioned commands and emit object events.
- Long-running or accepted async engine work must end with exactly one terminal object event.
- Engine code may depend on `interface`, `domain`, and `service`.
- Engine code should not call external LLM/TTS/ASR/vision APIs directly; those are infra adapters exposed through services.
- Life OS should split into `domain/life` for state/rules, `engine/life` for the Life loop, `infra` for persistence, and `runtime` for execution policy.

Planned migration:

- Add `engine/life` when LumosEngine is split from pure `domain/life` state/rules.
- Keep dialogue and multimodal engines focused on behavior orchestration, not provider clients.
- Assign `expression_resolver.rs` to `renderer`, `domain/expression`, or keep it in `engine` based on whether it is render state, pure character state, or behavior/style resolution when next touched.
