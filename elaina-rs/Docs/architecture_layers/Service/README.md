# Service Layer

The Service layer provides reusable abilities behind abstract capabilities and providers.

Current implementation:

- `Src/Core/service/dialogue`
- `Src/Core/service/memory`
- `Src/Core/service/media.rs`
- `Src/Core/service/speech`
- `Src/Core/service/vision`
- `Src/Core/service/providers`
- Registered capabilities for speech synthesis, speech recognition, vision analysis, desktop capture, camera capture, and world book search.
- Runtime-configured providers are exposed through provider descriptors.

Planned migration:

- Move remaining direct service calls behind command/capability dispatch.
- Let settings UI discover providers from registry metadata.
