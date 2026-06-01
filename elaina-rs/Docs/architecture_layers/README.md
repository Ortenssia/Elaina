# Architecture Layer Docs

Use this folder for current layer ownership notes. The authoritative dependency and locality rules live in [../CORE_INTERNAL_BOUNDARY_STANDARD.md](../CORE_INTERNAL_BOUNDARY_STANDARD.md).

## Current Core Layers

- [Interface](./Interface/README.md) — protocol contracts, events, DTOs, traits, registry/security contracts.
- [Domain](./Domain/README.md) — durable state models and pure rules.
- [Engine](./Engine/README.md) — agent behavior loops, decisions, state machines, Life/dialogue orchestration.
- [Service](./Service/README.md) — application service facades and reusable abilities.
- [Runtime](./Runtime/README.md) — lifecycle host, command entrypoints, event loop, settings facade, policy boundary.
- [Infra areas](./Loader/README.md) and [Database](./Database/README.md) — loader/config/path and persistence notes under `infra`.
- [Renderer](./Renderer/README.md) — render state, hit regions, visible expression/motion surfaces.
- [Plugin](./Plugin/README.md) — plugin manifest, runtime implementation, grant/security metadata.

## Retired Layer Names

These names are no longer Rust top-level layers:

- `Main`: folded into `runtime` plus `infra/loader/bootstrap.rs`. Treat "main" as a process-assembly concept only.
- `Shared`: do not recreate a vague shared module. Shared contracts belong in `interface`; generated schemas can get their own explicit owner later.
- `UI`: Rust backend UI state was removed. Frontend UI lives under `Web/`; backend render state belongs in `renderer`.

If future work needs one of these names again, it must define a sharper ownership boundary than the retired version.
