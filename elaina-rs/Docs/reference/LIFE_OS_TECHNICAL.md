# Life OS Technical Notes

## Scope

Life OS is the v5 internal-state system that gives Elaina persistent needs, emotion, time and relationship awareness, private thoughts, and autonomous intentions. It is currently implemented in `crates/core/src/domain/life/` and owned by `AppRuntime` through `LumosEngine`.

Target ownership under [CORE_INTERNAL_BOUNDARY_STANDARD.md](./CORE_INTERNAL_BOUNDARY_STANDARD.md):

- `domain/life`: state models and pure rules.
- `engine/life`: Life loop, state-machine progression, and intent-generation orchestration.
- `infra`: LifeState persistence and external resource adapters.
- `runtime`: permission/proactive policy and conversion of allowed intents into executable work.

Readiness reports the product version (`CARGO_PKG_VERSION`); see
[STATUS.md](../STATUS.md#version).

## Module Map

```text
crates/core/src/domain/life/
├── mod.rs                  # domain exports and dialogue emotion classification
├── state.rs                # versioned LifeState and LifeConfig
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
crates/core/src/runtime/mod.rs                   # owns LumosEngine and tick entrypoint
crates/core/src/runtime/settings/                # settings_read/settings_write surfaces
crates/core/src/runtime/scheduler_bridge.rs      # LifeIntent -> TaskRecord/ActionPlan bridge
crates/core/src/runtime/executor.rs              # action outcome -> LifeIntent history
crates/core/src/runtime/readiness_gate.rs        # readiness checks
crates/core/src/ops/lumos_release.rs              # deterministic 30-day release evidence
crates/core/src/ops/lumos_acceptance.rs           # isolated protocol/restart acceptance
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
- `narrative`: diary completion metadata, reflection summary, and bounded growth markers.
- `environment`: permission, local classification, and bounded activity patterns.
- `lumos_task_queue`: retryable diary and narration work.

Memora remains the long-term memory system. Life OS state is character-local runtime state, not a replacement for memory.

## State Consistency Implementation Record (2026-09-30)

### Scope and accepted behavior

Unify the handbook, Companion dialogue, expression/motion advice, proactive
policy, and offline-travel narrative around the state owned by `LumosEngine`.
Emotion and available energy remain independent: a happy, tired character may
smile and respond warmly while using quieter movement and less initiative.
Ordinary direct user conversation remains available at low energy.

Confirmed baseline: the saved state contained zero energy while the archived
offline story described a full day of sleep and the Companion reply claimed
full vigor. Dialogue prompt construction receives legacy memory mood and the
offline story but no current energy. Restart reconciliation retains only the
last twelve hours of energy changes. Existing Life engine tests passed (4),
but they do not cover this contradiction.

### Affected surfaces

- `crates/core/src/domain/life/`: state projections, activity/energy/rest rules,
  presentation limits, and backwards-compatible state loading.
- `crates/core/src/engine/life/mod.rs`: authoritative snapshots, runtime activity
  progression, one-time interaction accounting, and offline reconciliation.
- Runtime/agent ports and Companion prompt/output paths: freeze one Lumos
  projection per turn and carry presentation advice with the resulting reply.
- `crates/core/src/service/agent/continuity.rs`: narrate a settled, inferred
  activity timeline and endpoint, with a time-only fallback on invalid output.
- Handbook persistence/protocol and `Web/src/`: current versus historical
  state, complete mood translations, and energy-aware presentation.

### Path and OS compatibility check

Use existing root discovery, character-local persistence, and deployment
helpers. Do not embed machine paths in production code. State transitions use
explicit timestamps and local-time adapters; tests cover configured offsets
and day/night boundaries. New persisted fields and DTOs must tolerate older
state/journey records. Disabled Lumos and unavailable runtime ports retain
deliberate fallbacks. Offline records remain explicitly inferred fiction.

### Implementation steps and commit cadence

1. **Shared state and presentation**: expose a typed current-state projection;
   freeze it once per Companion turn; derive dialogue and motion/voice advice
   from emotion plus energy; complete handbook translations. Keep legacy mood
   only as a compatibility fallback.
2. **Activity and energy dynamics**: add a small activity vocabulary for sleep,
   rest, quiet companionship, conversation, and travel; make rest restore
   energy and reduce rest urgency; calibrate sustainable daily rates and
   account for each user turn once. Use the same rules for online and offline
   advancement, without replaying unseen tasks or observations.
3. **Offline timeline and historical state**: settle an inferred activity
   timeline before narration; include its endpoint as an explicit story
   constraint; persist the endpoint with journey pages. Bound long-gap work
   without dropping the recovery portion of normal daily cycles. Reopening or
   rereading a journey must not repeat settlement.

For each completed step: rebuild the affected layers, run scoped executable
verification, update this record with evidence and limitations, then commit
before starting the next step. Push completed task commits at closeout.

### Verification and real-run plan

- Core builds/checks and focused tests for snapshot consistency, happy/low
  energy presentation, activity transitions, once-per-turn accounting, old
  state loading, disabled-mode fallbacks, and sustained daily schedules.
- Executable Companion tests must demonstrate that the production prompt
  receives the frozen energy/mood/activity projection and that emitted reply
  presentation follows that same projection.
- Deterministic restart cases: 37.5-hour absence with afternoon return, short
  gaps, day/night boundaries, long absences, repeated restart/read, and failed
  or contradictory story output. Compare persisted state and journey endpoint.
- Run `cargo check --workspace`, focused `cargo test -p elaina-core` selections,
  the frontend build/gates, and the existing relevant handbook integration
  tests. Add meaningful regressions for the accepted behavior.
- Rebuild the Windows debug application and use background-silent executable
  tests/protocol or persisted-state evidence for functional acceptance. Do not
  infer perceived animation quality or live-model reliability from these tests.

### Startup sync plan

Use `scripts/deploy-debug.ps1` / `build_debug.bat` to deploy the verified debug
executable to the repository-root `Startup` directory. Record artifact/hash
evidence and any restart result; do not deploy a release artifact or an OS-login
autostart entry.

### Rollback and follow-up risks

Preserve existing character data and legacy record readability. New activity
and endpoint fields must have defaults or be optional. Do not let generated
prose directly mutate numerical state. Avoid double charging dialogue events,
unbounded long-gap loops, per-beat state rereads, or forcing fatigue into sadness.
Natural-language consistency and perceived motion/voice quality have limits
that must be stated separately from deterministic contract verification.

### Results

Checkpoint 2 implementation detail (recorded before edits):
Use explicit clock overrides at engine startup and ticks. Calibrate baseline
sleep recovery to 10%/hour, travel drain to 4%/hour, quiet recovery to 1%/hour,
and reduce fixed dialogue drain to 0.15% per user turn. Rest urgency follows
activity elapsed time rather than a fixed reduction every tick. User dialogue
accounting moves to the admitted dialogue path and runtime port before prompt
construction;
bounded persisted turn IDs prevent transport retry/response double charges.
Remove desktop/mobile post-response charging. A pure interval transition uses
hour-boundary pieces and composable clamped daily-cycle transforms so complete
long absences include every recovery cycle with bounded work. Verify old JSON,
disabled state, hourly boundaries, offsets, 30-day schedules and restart retries.

Checkpoint 1 - shared state and presentation:

Changed: Companion prompt construction freezes one typed Lumos snapshot per
turn, uses current mood ahead of legacy memory mood, and carries the snapshot
in spoken-beat events. Both stored and emitted motions respect its energy
budget; emotion is preserved. Handbook current-state labels cover all moods.
Verified (Windows, background): core and Tauri debug builds; workspace check;
12 Life tests, 3 Companion parser tests, frozen-prompt regression (1), and
frozen-emitter regression all passed. The full frontend build and all gates
passed using the Windows Node runtime already matching installed dependencies.
Executable evidence: production prompt/parser/emitter tests prove an excited,
exhausted character retains happy emotion, has vigorous motion removed, and
keeps the original snapshot even if live state changes during the turn.
Startup sync: deploy-debug.ps1 copied and hash-verified the debug executable;
SHA-256 E18BEFD3DC56F3F00AED1610D8B0F9A4DE54A4CF153BBF4D79A34CDDF99936FE.
No running Startup copy required restarting.
Problems: a broad test filter selected one PostgreSQL-dependent runtime test
without ELAINA_DATABASE_URL; it could not run. Scoped non-database tests passed.
Linux Node could not load the Windows Rollup native module; Windows Node build
passed. PowerShell native invocation needed a disposable Start-Process/wait
cargo wrapper outside the repository for reliable deployment exit reporting.
Remaining: activity dynamics and historical offline endpoints are next.
Natural-language/provider reliability and perceived motion/audio remain
unverified by background tests; voice tone currently guides wording.
Commit: feat(lumos): share frozen state across dialogue and handbook.

Checkpoint 3 implementation detail (recorded before edits):
Persist the inferred activity template and a frozen endpoint on each new
bridge; use integer basis points for durable history equality. Narrative input
uses that endpoint and its configured offset rather than later live state.
Require the provider to echo the endpoint identity; reject inconsistent energy
and impossible rest-duration claims, retaining a time-only bridge on failure.
Archive the same endpoint with each page and label it as historical in the UI.
Legacy journeys keep unknown endpoints; do not fabricate or overwrite them.
Verify provider-input drift, contradictory/invalid output, archive/read/restart
idempotence and isolated handbook protocol tests, then rebuild and Startup-sync.

Checkpoint 2 - activity and resources:

Changed: sleep/rest/quiet companionship/conversation/travel share elapsed-time
resource rules. Default sleep restores 10%/hour, quiet presence 1%/hour, travel
costs 4%/hour, and a user turn costs 0.15%. Rest recovery also lowers rest need.
Explicit configured clocks now reach Lumos initialization/ticks/interactions.
Dialogue is accounted before replies, with 128 persisted retry IDs; desktop
and mobile response handlers no longer charge again. Low energy prioritizes
rest at every hour and defers relationship milestone initiative. Whole offline
intervals use exact clamped daily-cycle composition with bounded work.
Verified (Windows, background): core/Tauri debug builds, full frontend build
and gates, workspace check, 18 Life tests, and the frozen-emitter test passed.
Real-run evidence: persisted restart retry does not charge again; zero-energy
37.5-hour restart recovers above 85% and repeated restart is unchanged. A
30-day hourly replay matches compressed settlement within 1e-9, and 100 daily
conversation turns over 30 days remain above 50% at day end. Legacy fields and
disabled-state accounting are covered. The previously unavailable runtime
intent test passed using the configured PostgreSQL connection in an isolated,
automatically removed schema; no production rows are shared.
Startup sync: deploy-debug.ps1 verified SHA-256
EDDB3435B9F1B806B0F0E51567DBEFE87C7C98B7C25C69893A4AB71421F60B27;
no running Startup copy required restarting.
Problems: release gate still required transport-owned accounting; updated it
to require the single dialogue-owned path and reject transport charging.
Remaining: archive settled historical endpoints and constrain story generation.
Retry deduplication is bounded to the most recent 128 turns. Offline activities
are inferred schedules, not observations. Perceived audio/animation remains
unverified; calibrated rates may need later product tuning.
Commit: fix(lumos): settle energy by activity and charge user turns once.

Checkpoint 3 - historical settlement and narrative:

Changed: new offline bridges persist a bounded inferred activity timeline and
an immutable endpoint (energy/rest basis points, mood, activity and clock).
Narrative input uses that endpoint even when current live state has advanced.
The provider must echo its snapshot identity; known incompatible ending-energy,
sleep-duration and travel claims degrade to a time-only bridge. Prose cannot
change numeric state. Journey pages archive that same endpoint; the handbook
labels it as the state at journey end and keeps legacy endpoints unknown.
Current view includes activity, and multi-day journey headers include both dates.
Sleep/rest also constrain presentation. Initial load and direct interaction now
refresh configured clocks immediately, covered by a new regression.
Verified (Windows, background): full frontend build/gates and workspace check;
18 Life tests, final 8 engine tests (including immediate clock initialization),
6 continuity tests, 6 handbook domain tests, 10 production prompt tests, the
frozen-emitter test, and 2 isolated PostgreSQL handbook protocol tests passed.
Executable evidence: the narrative factory keeps an excited/zero-energy
historical endpoint after live energy becomes full; bad identity, contradictory
recovery and impossible sleep claims are rejected without changing settlement.
Persisted 37.5-hour restart carries exact timeline totals and endpoint, and
reopening does not settle again. Protocol archive/read tests preserve a 20%
historical endpoint after current energy becomes 95%, while current energy is
unchanged by reading; legacy pages round-trip with unknown endpoints.
Startup sync: final deploy-debug.ps1 rebuild passed and verified SHA-256
E4AACCD2A86CEEB9061A10F8FEEEB581EBED84FFCE77AED8CD270551779C865E
for the built binary and repository Startup copy; no running copy required
restarting. The final deployment includes the immediate-clock correction.
Problems: frontend compilation caught an unused time-only helper after journey
headers began showing both dates; removed it and rebuilt successfully. The
initial-clock review gap was corrected and the engine/prompt/emitter/workspace
checks were rerun. No remaining failing checks.
Remaining limitations: offline schedules remain inferred fiction. Natural
language guards cover explicit known claims, not every possible paraphrase;
live-provider wording and perceived animation/audio are unverified. Voice tone
is prompt guidance, not a provider-independent speech-rate control. Persisted
retry deduplication is bounded to 128 turns. No character data reset was used.
Commit: fix(lumos): bind travel narratives to settled historical state.

All three accepted implementation checkpoints are complete after final debug
artifact synchronization and task commit/push; the snapshot, resources and
historical settlement now share one authoritative Lumos state model.

Saves are atomic through a sibling temporary file and retain one previous-good
`life_state.json.bak`. Corrupt canonical state is preserved and recovered from
that backup when possible. Unknown future schema versions lock writes instead
of being overwritten.

## Tick Flow

`AppRuntime::tick_lumos()` runs beside the scheduler tick. The flow is:

1. `LumosEngine::tick(now)` checks the configured interval and returns early if the tick is too soon.
2. Time context is rebuilt from the current time and last interaction.
3. Emotion decays toward the current rhythm baseline.
4. Activity transitions grow needs and recover energy/rest with elapsed time.
5. Long idle and explicit runtime events can perturb emotion.
6. Energy follows sleep/rest/quiet/conversation/travel under the configured clock.
7. Expression advice and internal monologue are refreshed.
8. `LifeIntentState::tick()` expires old intents and generates new candidates.
9. Runtime collects pending intents and sends them through `enqueue_life_intents()`.

Dialogue interactions and task outcomes feed back into the same state via runtime helpers rather than bypassing `LumosEngine`.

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
- Growth markers add a bounded expression priority bonus, capped at `+6`.
- Each relationship milestone can create at most one acknowledgement intent.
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

Queued intent expiry cancels a pending task and unstarted action plan. Work
already running is preserved and annotated. Startup reconciliation moves
missing task/plan links into failed intent history.

## Protocol Surface

All reads go through `runtime.elaina` using `settings_read`:

```json
{ "scope": "life_state" }
```

The snapshot exposes the optional `offline_travel_bridge`. For gaps of at
least six hours, the bounded fictional story planner finishes during desktop
loading before the first ready snapshot is published. A failed or invalid
outline leaves the time bridge without a story; the frontend may present a
valid outline as an optional interactive journey, and a user-initiated question
enters the ordinary dialogue path.

```json
{ "scope": "internal_monologue", "limit": 20, "kind": "reflection" }
```

```json
{ "scope": "life_intents", "limit": 12 }
```

```json
{ "scope": "lumos_release_manifest" }
```

Mutations use governed `settings_write` actions. `reset_life_state` requires
the exact backend confirmation token `RESET_LIFE_STATE`; a frontend dialog
alone is not sufficient authorization.

## Readiness And Validation

Readiness must report the product version (`CARGO_PKG_VERSION`) and include checks for:

- life state snapshot
- internal monologue snapshot
- daily rhythm
- relationship model
- life intents
- life narrative
- environment awareness
- V5.8 release evidence manifest

Current validation command set:

```bash
npm run build
cargo check --workspace
cargo test --workspace
npm run check:release-gate
npm run smoke:readiness
npm run smoke:v4-release
npm run smoke:lumos-release
npm run smoke:lumos-acceptance
```

The V5.8 deterministic evidence ID is
`lumos-v5.8-30day-release-evidence`; the isolated command/restart evidence ID
is `lumos-v5.8-protocol-acceptance`.

As of the final V5 implementation pass, `cargo test -p elaina-core` is expected
to pass with `417 passed, 7 ignored`. Run the frontend build first when
`Web/dist` is absent, because the Tauri workspace check embeds that directory.
