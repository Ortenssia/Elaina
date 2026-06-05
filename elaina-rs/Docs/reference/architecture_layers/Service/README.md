# Service Layer

The Service layer provides application abilities behind stable facades.

Current implementation:

- `crates/core/src/service/dialogue`
- `crates/core/src/service/media.rs`
- `crates/core/src/service/speech`
- `crates/core/src/service/vision`
- `crates/core/src/service/providers`
- Registered capabilities for speech synthesis, speech recognition, vision analysis, desktop capture, camera capture, and world book search.
- Runtime-configured providers are exposed through provider descriptors.

Current cleanup note:

- `crates/core/src/domain/life` now owns the v5 internal state model: needs, emotion, energy, time awareness, relationship evolution, internal monologue, and autonomous intentions.
- `crates/core/src/domain/task.rs` now owns tasks and action plans.
- `crates/core/src/domain/memory` now owns memory context, profile, rules, semantic retrieval, consolidation, and maintenance logic.
- The temporary `service::life`, `service::task`, and `service::memory` compatibility re-exports have been removed. Import domain modules through `crate::domain`.
- Scheduler storage lives in `infra/scheduler`, and diagnostics/release gates live in `ops`.
- Provider clients currently live under `service/providers`; target ownership is `infra/providers` once reusable external adapters are split from service facades.

## Service Boundary

Service answers "how do we perform this application ability?"

Examples:

- chat/reply ability
- memory search/consolidation facade
- voice facade
- vision/media facade
- character-facing ability facade
- agent tool ability facade

Service should not answer:

- "What should Elaina decide next?" -> `engine`
- "Is this allowed to run now?" -> `runtime`
- "What is the durable state model?" -> `domain`
- "How does the external API/DB/file/process work?" -> `infra`

Planned migration:

- Split reusable provider clients from `service/providers` into an `infra/providers` target when provider code is next structurally touched.
- Move `MemoryService` provider-backed embedding/consolidation/lore generation behind a service facade after pure `domain/memory` rules are isolated.
- Let settings UI discover providers from registry metadata.
