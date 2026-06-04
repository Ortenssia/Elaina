# Life OS Technical Notes

## Scope

Life OS is the v5 internal-state system that gives Elaina persistent needs, emotion, time and relationship awareness, private thoughts, and autonomous intentions. It is currently implemented in `crates/core/src/domain/life/` and owned by `AppRuntime` through `LifeEngine`.

Target ownership under [CORE_INTERNAL_BOUNDARY_STANDARD.md](./CORE_INTERNAL_BOUNDARY_STANDARD.md):

- `domain/life`: state models and pure rules.
- `engine/life`: Life loop, state-machine progression, and intent-generation orchestration.
- `infra`: LifeState persistence and external resource adapters.
- `runtime`: permission/proactive policy and conversion of allowed intents into executable work.

Current release gate: `object-architecture-v5.8.0`.

## Module Map

```text
crates/core/src/domain/life/
├── mod.rs                  # current LifeEngine, LifeState, persistence, public snapshot APIs
├── needs.rs                # curiosity, expression, connection, rest
├── emotion.rs              # valence/arousal, decay, event perturbation
├── energy.rs               # energy level, recharge/drain, labels
├── time_awareness.rs       # local phase, season, absence, rhythm profiles
├── relationship.rs         # intimacy/trust, phases, milestones, behavior profiles
├── internal_monologue.rs   # private thought stream
├── intent.rs               # LifeIntent generation, TTL, active/history state
├── narrative.rs            # daily diary and self-reflection
└── environment.rs          # presence sensing, active pattern learning, window classification
```

Runtime bridge files:

```text
crates/core/src/runtime/mod.rs                   # owns LifeEngine and tick entrypoint
crates/core/src/runtime/settings/                # settings_read/settings_write surfaces
crates/core/src/runtime/scheduler_bridge.rs      # LifeIntent -> TaskRecord/ActionPlan bridge
crates/core/src/runtime/executor.rs              # action outcome -> LifeIntent history
crates/core/src/runtime/readiness_gate.rs        # readiness checks
```

Frontend bridge files:

```text
Web/src/Service/commandBus.ts                    # LifeState/LifeIntent DTOs and reads
Web/src/Service/useSettingsController.ts         # OS Console refresh ownership
Web/src/UI/Settings/SettingsTabOSConsole.tsx     # Life OS, relationship, intent panels
```

## Persistent State

`LifeState` persists to:

```text
Characters/Elaina/World/Life/life_state.json
```

The current state owns:

- `needs`: curiosity, expression, connection, rest.
- `emotion`: valence/arousal vector and last emotion event trace.
- `energy`: numeric level and label.
- `time_context`: local hour, phase, day/week, season, absence level, rhythm profile.
- `relationship`: intimacy, trust, shared experience count, streaks, milestones, phase.
- `internal_monologue`: bounded private thought entries.
- `intents`: active `LifeIntent` queue and bounded history.

Memora remains the long-term memory system. Life OS state is character-local runtime state, not a replacement for memory.

## Tick Flow

`AppRuntime::tick_life_engine()` runs beside the scheduler tick. The flow is:

1. `LifeEngine::tick(now)` checks the configured interval and returns early if the tick is too soon.
2. Time context is rebuilt from the current time and last interaction.
3. Emotion decays toward the current rhythm baseline.
4. Needs grow with elapsed time; idle rest can satisfy the rest need.
5. Long idle and explicit runtime events can perturb emotion.
6. Energy updates from time-of-day rhythm multipliers.
7. Expression advice and internal monologue are refreshed.
8. `LifeIntentState::tick()` expires old intents and generates new candidates.
9. Runtime collects pending intents and sends them through `enqueue_life_intents()`.

Dialogue interactions and task outcomes feed back into the same state via runtime helpers rather than bypassing `LifeEngine`.

## Autonomous Intent Lifecycle

`LifeIntent` is the v5.5 structured record for what Elaina wants to do:

- `id`
- `kind`
- `priority`
- `source_state`
- `suggested_action`
- `created_at`
- `expires_at`
- `ttl_seconds`
- `status`
- optional `scheduler_task_id`
- optional `action_plan_id`
- optional `queue_policy`

Supported kinds:

- `greet`
- `ask_question`
- `share_thought`
- `suggest_activity`
- `check_on_user`
- `explore_interest`
- `rest`

Status values:

- `pending`
- `queued`
- `executed`
- `expired`
- `suppressed`
- `failed`

Generation is deterministic for the same `LifeState` and timestamp. Current rules include:

- Two hours idle creates a `greet` candidate.
- One or more days away creates a high-priority `check_on_user` candidate.
- High curiosity during active time creates `ask_question` or `explore_interest`.
- High expression creates `share_thought`.
- High connection with enough relationship warmth creates `suggest_activity`.
- Low energy during evening/night creates a single `rest` intent and suppresses other impulses.

## Policy And Queueing

Life OS is an intention producer, not a privileged executor.

`enqueue_life_intents()` sorts pending intents by priority, picks the highest-priority intent allowed by the current `ProactiveMode`, and converts only that winner into normal runtime work:

```text
LifeIntent -> TaskRecord(source = "runtime.life_intent") -> ActionPlan -> executor
```

Mode policy:

- `companion`: allows all intent kinds.
- `focus`: allows only critical intents with priority >= 90.
- `quiet`: allows only critical intents with priority >= 90.
- `maintenance`: allows `rest`.

Allowed non-winners are moved to history with `queue_policy = "suppressed_by_competition"`. Mode-blocked intents are moved to history with `queue_policy = "suppressed_by_<mode>"`.

Task/action outcomes close the loop:

- completed plan/task -> `LifeIntentStatus::Executed`
- failed plan/task -> `LifeIntentStatus::Failed`
- cancelled task -> `LifeIntentStatus::Suppressed`
- TTL timeout -> `LifeIntentStatus::Expired`

## Protocol Surface

All reads go through `runtime.elaina` using `settings_read`:

```json
{ "scope": "life_state" }
```

```json
{ "scope": "internal_monologue", "limit": 20, "kind": "reflection" }
```

```json
{ "scope": "life_intents", "limit": 12 }
```

The frontend uses `CommandBus` DTOs for `LifeStateSnapshot`, `InternalMonologueSnapshot`, and `LifeIntentSnapshot`. The OS Console is read-only for Life OS state today; mutating behavior still travels through runtime commands, scheduler jobs, task/action updates, and dialogue interactions.

## Readiness And Validation

Readiness must report `object-architecture-v5.8.0` and include checks for:

- life state snapshot
- internal monologue snapshot
- daily rhythm
- relationship model
- life intents
- life narrative
- environment awareness

Current validation command set:

```bash
npm run build
cargo check --workspace
cargo test --workspace
npm run check:release-gate
npm run smoke:readiness
npm run smoke:v4-release
```

As of v5.8, `cargo test -p elaina-core` is expected to pass with `303 passed, 6 ignored`. Run the frontend build first when `Web/dist` is absent, because the Tauri workspace check embeds that directory.
