# Shared Layer

The Shared layer contains cross-cutting DTOs, utilities, schemas, and documentation shared by multiple layers.

Current implementation:

- protocol DTOs live in Rust interface modules and TypeScript `CommandBus` types until schema generation is centralized.
- layer documentation lives under `Docs/architecture_layers`.
- release and readiness documentation lives under `Docs/`.

Current rules:

- Shared code should be layer-neutral.
- Do not put runtime policy, UI state, SQL access, provider behavior, or Life OS state transitions here.
- If a DTO crosses Rust/TypeScript boundaries, keep it represented in protocol docs or release-gate checks until generated schemas exist.

Planned migration:

- Move shared command/event DTO schemas here.
- Keep layer-neutral utilities here only.
