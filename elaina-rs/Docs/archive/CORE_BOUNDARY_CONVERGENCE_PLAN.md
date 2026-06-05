# Core Boundary Convergence Plan

This plan turns the current core boundary standard into code movement.

The current standard lives in [CORE_INTERNAL_BOUNDARY_STANDARD.md](../reference/CORE_INTERNAL_BOUNDARY_STANDARD.md). The earlier root-module cleanup is tracked in [CORE_ORGANIZATION_REFACTOR_PLAN.md](./CORE_ORGANIZATION_REFACTOR_PLAN.md).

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

## Phase 1: Freeze The Documentation Entry Points ✅

**Status: Done** (verified 2026-06-02 — docs already organized, retired layers absent, `cargo check --workspace` passes)

Purpose: prevent new architecture drift.

Work:

- Treat [Docs/README.md](../README.md) as the documentation entry point.
- Treat [CORE_INTERNAL_BOUNDARY_STANDARD.md](../reference/CORE_INTERNAL_BOUNDARY_STANDARD.md) as the current boundary authority.
- Keep [architecture_layers/README.md](../reference/architecture_layers/README.md) as the layer-note index.
- Do not recreate retired `Main`, `Shared`, or backend `UI` layers.
- Place new docs under an existing category: standards, references, roadmaps, release evidence, or layer notes.

Acceptance:

```powershell
cargo check --workspace
```

Run the local Markdown link check from the current thread or add it to an automated script in Phase 7.

## Phase 2: Split Life OS By Boundary ✅

**Status: Done** (verified 2026-06-02 — purity grep clean, 177 tests pass, zero warnings)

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
- Move `LumosEngine` tick orchestration into an `engine/life` target.
- Move `life_state.json` load/save behind an infra-owned state store.
- Keep `runtime` as the tick entrypoint and execution-policy boundary.
- Preserve existing settings payloads.

Concrete split map for `domain/life/mod.rs` (~1280 lines, the main file to split):

```text
domain/life/mod.rs → domain/life/state.rs  [LifeState, LifeConfig, LifeEventRecord structs + Default impls — lines 34-103]
domain/life/mod.rs → domain/life/rules.rs  [classify_dialogue_emotion_event, expression_id_for_mood,
                                             voice_tone_for_mood, dialogue_style_for_state, need_value,
                                             rhythm_weighted_dominant_need, effect_label_for_emotion_event,
                                             monologue_for_emotion_event — lines 740-901]
domain/life/mod.rs → domain/life/mod.rs     [keep: pub mod declarations + re-exports for state, rules, submodules]
domain/life/mod.rs → engine/life/mod.rs     [LumosEngine struct + new(), tick(), record_interaction(),
                                             record_emotion_event(), snapshot methods, intent marking methods,
                                             apply_time_phase_emotion(), apply_emotion_event(),
                                             expression_advice(), relationship/rhythm snapshots,
                                             generate_tick_monologue(), push_monologue(),
                                             push_relationship_milestones(), monologue_state_ref()
                                             — lines 106-719]
domain/life/mod.rs → infra/life_persistence.rs [save_state(), load_state() — lines 721-737]
domain/life/mod.rs → domain/life/tests.rs   [cfg(test) module — lines 903-1280; some tests are integration-shaped
                                             and may stay alongside LumosEngine in engine/life/]
```

Key dependency rule enforced by this split:
- `domain/life/state.rs` and `domain/life/rules.rs` import only `crate::interface` + submodules (emotion, energy, intent, etc.) — no `std::path`, `std::fs`, `infra`, `service`, or `runtime`
- `engine/life/mod.rs` imports `domain/life` (state + rules), never calls `std::fs` directly — it calls `infra/life_persistence` for I/O
- `infra/life_persistence.rs` imports `domain/life::state::LifeState`, uses `std::fs`, re-exposes `load()`/`save()` to engine
- `runtime/mod.rs` changes from `use crate::domain::life::LumosEngine` to `use crate::engine::life::LumosEngine`

Persistence store target:
- `infra/life_persistence.rs` owns `life_state.json` path resolution, serialization, and filesystem I/O
- `LumosEngine::new()` accepts `LifeState` directly (loaded by runtime or bootstrap via infra), breaking the hidden filesystem dependency in the constructor

Code acceptance:

```powershell
rg "std::(path|fs)" crates/core/src/domain/life
rg "use crate::(runtime|service|infra|engine|renderer|plugin|ops)" crates/core/src/domain/life
cargo test -p elaina-core -- --test-threads=1
npm run check:protocol
```

The first two searches should have no matches in production code after Phase 2 (test modules may use broader imports).

Behavior acceptance:

- `settings_read { scope: "life_state" }` payload remains compatible.
- LifeIntent queue behavior remains compatible.
- Task/action bridge still records `runtime.life_intent` work.

## Phase 3: Split Memory By Boundary ✅

**Status: Done** (verified 2026-06-02 — both boundary grep checks CLEAN, 177 tests pass, zero warnings)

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

DTO strategy for `domain/memory/models.rs`:
- `MemoryContext` currently imports concrete database structs `{CharacterState, DialogueTurn, LoreEntry, UserFact}` from `crate::infra::database::models`.
- These types (`LoreEntry`, etc.) are already lifted into `crate::interface` per the import policy cleanup (see CORE_ORGANIZATION_REFACTOR_PLAN.md §Import Policy Enforcement).
- **Decision**: redefine `MemoryContext` to use `crate::interface` DTOs (`crate::interface::LoreEntry`, etc.) instead of `crate::infra::database::models::*`. If an interface-level DTO is missing for a type, lift it now. Do NOT define duplicate neutral domain DTOs — interface is the shared contract base and is the correct home for cross-layer value types.
- Pure matching/scoring code (`semantic.rs`, `scheduler.rs`, `rules.rs`) should import from `crate::interface`, never from `crate::infra::database::models`.
- Repository adapters in `infra/database` continue owning the SQLite-backed versions of those types and map from database rows into interface DTOs.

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

## Phase 4: Move Provider Clients Toward Infra ✅

**Status: Done** (verified 2026-06-02 — 177 tests pass, zero warnings)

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

## Phase 5: Verify Engine Boundary Purity ✅

**Status: Done** (verified 2026-06-02 — engine production code clean, all infra usage is either delegation or test-only)

Purpose: confirm that engine code obeys the boundary rules after the Life, Memory, and Provider moves of Phases 2–4.

This phase does NOT create new engine submodules — `engine/life` was created in Phase 2, `engine/dialogue` fills out naturally through dialogue service work, and the engine directory structure evolves with each phase. This phase is a verification gate, not a structural move.

Target ownership (should already be true after Phases 2–4):

```text
engine/life       = Life loop orchestration (LumosEngine tick + intent lifecycle)
engine/dialogue   = dialogue behavior loop, state-machine progression
engine/behavior   = proactive behavior and scheduling decisions if needed
engine/expression = behavior/style resolution if it is not purely render state
```

Work:

- Verify engine code focuses on decision loops, state-machine progression, and orchestration.
- Verify engines use domain rules and service abilities, not infra adapters directly.
- Verify provider clients, database, filesystem, process, and network adapters are absent from engine code.
- Decide whether `expression_resolver.rs` is behavior/style logic, render state, or pure domain expression rules when next touched.

Acceptance:

```powershell
rg "infra::|reqwest|rusqlite|std::fs|std::path" crates/core/src/engine
rg "use crate::service::providers" crates/core/src/engine
cargo test -p elaina-core -- --test-threads=1
```

Expected result: no production matches for direct infra/provider/database/filesystem usage in `engine`.

## Phase 6: Slim Runtime Back To Host And Policy Boundary ✅

**Status: Done** (verified 2026-06-02 — runtime already well-bounded after Phases 2-5; 177 tests pass)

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

## Phase 7: Automate Boundary Checks ✅

**Status: Done** (verified 2026-06-02 — `npm run check:core-boundaries` passes all 9 checks)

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

1. Life OS split (creates `engine/life`, extracts `infra/life_persistence`).
2. Memory split (creates `service/memory` facade, purges `infra::database` imports from domain).
3. Provider clients toward infra (creates `infra/providers`, updates `service/memory` imports).
4. Engine boundary verification (confirm no infra/provider leakage in engine after all moves).
5. Runtime slimming (now safe because engine owns behavior, service owns abilities, infra owns persistence).
6. Automated boundary checks.

Each phase should be a single commit. Preserve behavior unless the phase explicitly says otherwise. If behavior tests fail after a move, revert the commit before debugging — do not patch forward across a broken boundary.
