# Core Boundary Convergence Plan

This plan turns the current core boundary standard into code movement.

The current standard lives in [CORE_INTERNAL_BOUNDARY_STANDARD.md](./CORE_INTERNAL_BOUNDARY_STANDARD.md). The earlier root-module cleanup is tracked in [CORE_ORGANIZATION_REFACTOR_PLAN.md](./CORE_ORGANIZATION_REFACTOR_PLAN.md).

## Goal

Move `crates/core` from a runnable historical structure into the current ownership model:

```text
domain    = models and rules
engine    = agent behavior loops and state-machine progression
service   = application ability facades
runtime   = lifecycle host and policy boundary
infra     = external resources and adapters
interface = contracts
renderer  = visible render state
plugin    = plugin system
ops       = diagnostics and release evidence
```

The main rule is local-first change: start in the owner folder, expand only when a boundary is crossed.

## Phase 1: Freeze The Documentation Entry Points

Purpose: prevent new architecture drift.

Work:

- Treat [Docs/README.md](./README.md) as the documentation entry point.
- Treat [CORE_INTERNAL_BOUNDARY_STANDARD.md](./CORE_INTERNAL_BOUNDARY_STANDARD.md) as the current boundary authority.
- Keep [architecture_layers/README.md](./architecture_layers/README.md) as the layer-note index.
- Do not recreate retired `Main`, `Shared`, or backend `UI` layers.
- Place new docs under an existing category: standards, references, roadmaps, release evidence, or layer notes.

Acceptance:

```powershell
cargo check --workspace
```

Run the local Markdown link check from the current thread or add it to an automated script in Phase 7.

## Phase 2: Split Life OS By Boundary

Purpose: make Life OS follow the new model.

Target ownership:

```text
domain/life  = needs, emotion, energy, relationship, time, intents, pure rules
engine/life  = Life loop, state machine progression, intent generation orchestration
infra        = LifeState persistence and external resources
runtime      = permission/proactive policy and intent -> task/action bridge
```

Work:

- Move pure state structs and deterministic rules into `domain/life`.
- Move `LifeEngine` tick orchestration into an `engine/life` target.
- Move `life_state.json` load/save behind an infra-owned state store.
- Keep `runtime` as the tick entrypoint and execution-policy boundary.
- Preserve existing settings payloads.

Acceptance:

```powershell
cargo test -p elaina-core -- --test-threads=1
npm run check:protocol
```

Behavior acceptance:

- `settings_read { scope: "life_state" }` payload remains compatible.
- LifeIntent queue behavior remains compatible.
- Task/action bridge still records `runtime.life_intent` work.

## Phase 3: Split Memory By Boundary

Purpose: remove the largest remaining mixed boundary.

Target ownership:

```text
domain/memory   = memory DTOs, budgets, rules, scoring, profile projection
service/memory  = MemoryService facade, consolidation, lore generation, semantic retrieval service
infra/database  = repository traits, SQLite models, migrations
infra/providers = reusable model/provider clients
```

Work:

- Keep pure memory matching, scoring, budgets, and profile DTOs in `domain/memory`.
- Move provider-backed embeddings, consolidation, lore generation, and maintenance prompts out of `domain/memory`.
- Move `MemoryService` object/capability wrapper into a service-owned memory facade.
- Remove direct dependency on concrete database models from pure memory logic where possible.

Acceptance:

```powershell
rg "service::providers" crates/core/src/domain/memory
rg "infra::database::models" crates/core/src/domain/memory
cargo test -p elaina-core -- --test-threads=1
```

The first search should have no matches after Phase 3. The second should be driven toward no production matches; if a temporary mapper remains, document why.

Behavior acceptance:

- World-book search behavior remains compatible.
- Memory profile and audit settings payloads remain compatible.

## Phase 4: Move Provider Clients Toward Infra

Purpose: separate external API mechanics from application service facades.

Target ownership:

```text
infra/providers = OpenAI-compatible client, TTS/ASR/vision provider clients, reusable provider adapters
service/chat    = chat application facade
service/voice   = voice application facade
service/vision  = vision application facade
service/memory  = memory application facade
```

Work:

- Move reusable external provider clients from `service/providers` into an `infra/providers` target.
- Keep provider descriptors and application-facing capability surfaces stable.
- Make services call infra adapters rather than implementing raw HTTP/provider protocol details directly.

Acceptance:

```powershell
npm run check:protocol
cargo test -p elaina-core -- --test-threads=1
```

Behavior acceptance:

- Provider catalog still registers expected descriptors.
- Existing TTS/ASR/vision/chat behavior remains compatible.

## Phase 5: Fill Out Engine As Agent Behavior Layer

Purpose: make `engine` own behavior loops rather than provider or lifecycle work.

Target ownership:

```text
engine/life       = Life loop
engine/dialogue   = dialogue behavior loop
engine/behavior   = proactive behavior and scheduling decisions if needed
engine/expression = behavior/style resolution if it is not purely render state
```

Work:

- Keep engines focused on decision loops, state-machine progression, and orchestration.
- Make engines use domain rules and service abilities.
- Keep provider clients, database, filesystem, process, and network adapters out of engine code.
- Decide whether `expression_resolver.rs` is behavior/style logic, render state, or pure domain expression rules when next touched.

Acceptance:

```powershell
rg "infra::|reqwest|rusqlite|std::fs" crates/core/src/engine
cargo test -p elaina-core -- --test-threads=1
```

Expected result: no production matches for direct infra/provider/database/filesystem usage in `engine`.

## Phase 6: Slim Runtime Back To Host And Policy Boundary

Purpose: keep runtime broad enough to host the OS, but not broad enough to become a catch-all.

Target ownership:

```text
runtime = lifecycle host, object registry, command entrypoints, event loop, settings facade, security/proactive policy, execution admission
engine  = behavior progression
service = application abilities
infra   = external resources
domain  = state and rules
```

Work:

- Keep runtime as the command and lifecycle entrypoint.
- Keep settings scopes as thin adapters over domain/engine/service/infra.
- Move behavior progression into engine when boundaries are ready.
- Keep permission/proactive/task-action admission policy explicit in runtime.

Acceptance:

```powershell
cargo check --workspace
cargo test -p elaina-core -- --test-threads=1
npm run check:protocol
npm run check:release-gate
```

## Phase 7: Automate Boundary Checks

Purpose: make the standard enforceable.

Work:

- Add a `check:core-boundaries` script.
- Check for forbidden imports:
  - `interface` importing concrete layers.
  - `domain/life` importing runtime/service/infra.
  - `engine` importing infra/provider/database/filesystem/process/network code directly.
  - reusable domain/service/runtime modules importing `ops`.
- Add a Markdown local-link check.
- Wire the checks into `npm run build` or a release-gate script once stable.

Acceptance:

```powershell
npm run check:core-boundaries
npm run build
cargo test -p elaina-core -- --test-threads=1
```

## Recommended Order

Do not slim runtime first. Runtime is currently large because Life, Memory, Provider, and Engine boundaries are not fully settled.

Preferred order:

1. Life OS split.
2. Memory split.
3. Provider clients toward infra.
4. Engine behavior layer fill-out.
5. Runtime slimming.
6. Automated boundary checks.

Each phase should preserve behavior unless the phase explicitly says otherwise.
