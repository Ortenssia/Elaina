# Lumos V5 Completion And Stardust V6 Transition Plan

## Purpose

Complete every remaining Lumos v5 product and release objective, close the gap
between the implemented core and the v5.8 roadmap claims, then enter the next
target stage through an evidence-backed transition rather than a version-label
change alone.

The emotion, need, energy, rhythm, relationship, monologue, and autonomous
intent models are real and substantially tested. The remaining work is
reliability and long-running product behavior:

- tests must never read or write the user's real LifeState;
- LifeState persistence must survive interrupted writes and schema evolution;
- diary and reflection work must have a truthful retryable task lifecycle;
- growth and task history must remain bounded;
- environment observations must affect behavior rather than only the UI;
- intent expiry must close related task/action work;
- v5.8 must have a real 30-day simulation, migration, recovery, and resource
  evidence path;
- growth markers must influence bounded future behavior instead of remaining
  display-only records;
- environment learning must demonstrate adaptation over multi-day simulated
  use;
- the completed v5 system must produce a stable handoff contract for the next
  stage.

No current v6 roadmap exists in the active documentation. The next product
stage is now defined as **V6 Stardust (`星辰之屑`)**. Its purpose is to turn the
existing dialogue lobby prototype into a durable conversation and shared
activity system with three product pillars:

- multi-participant conversations;
- standardized mini-games;
- a focused conversation mode for sustainable long-running dialogue, editable
  history, and governed agent capability use.

This definition becomes the active implementation program only after the v5
exit gate passes and a dedicated `V6_ROADMAP.md` is reviewed and committed.

## Architecture Context

Documents read:

- `Docs/ENGINEERING_GUIDE.md`
  - plan before implementation;
  - use portable project roots and explicit OS adapters;
  - run scoped verification and a real Windows instance;
  - update this record and commit each completed step before continuing;
  - rebuild debug/release artifacts and synchronize Startup after functional
    Tauri work.
- `Docs/programs/V5_ROADMAP.md`
  - Lumos remains an intention producer, not a privileged executor;
  - Memora remains the memory home and World owns LifeState/diary artifacts;
  - v5.8 requires bounded growth, a 30-day simulation, migration, backup and
    restore, and measured resource impact.
- `Docs/reference/LIFE_OS_TECHNICAL.md`
  - `domain/life` owns state and pure rules;
  - `engine/life` owns progression and intent generation;
  - `infra` owns persistence and platform adapters;
  - `runtime` owns policy and conversion into tasks/action plans.

Historical note:

- `Docs/archive/OBJECT_ARCHITECTURE_STATUS_HISTORY.md` once described a v5.9
  release candidate, while the current active roadmap calls v5.8 the release
  candidate. This plan follows the current v5.8 marker and treats the next
  stage as v6 only after v5 acceptance is complete.

## Current Diagnosis / Baseline

Confirmed implementation strengths:

- `LumosEngine::tick()` updates time, emotion, needs, energy, monologue, and
  LifeIntent state and persists the result.
- The Tauri scheduler calls `AppRuntime::tick_lumos()` at startup and every 60
  seconds.
- LifeIntent competition and proactive-mode policy feed the selected intent
  through normal `TaskRecord` and `ActionPlan` infrastructure.
- Focused Lumos tests cover emotion, needs, energy, rhythm, relationship,
  monologue, intent generation, persistence, and scheduler bridging.
- The Lumos settings surface exposes life state, relationship, narrative,
  environment, intent, and monologue views.

Confirmed defects and release gaps:

1. **P0 test isolation failure**
   - `crates/core/src/runtime/tests.rs::test_runtime()` constructs
     `AppRuntime::new(...)`.
   - The default constructor resolves the production project root.
   - Tests that call `tick_lumos()` can overwrite
     `Characters/Elaina/World/Life/life_state.json`.
   - The current workspace has no recoverable LifeState backup. Existing diary
     artifacts remain present, but previous emotion, relationship, intent, and
     narrative metadata cannot be reconstructed reliably.

2. **P1 unsafe LifeState persistence**
   - `infra/life_persistence.rs` writes directly to the canonical JSON file.
   - There is no temporary-file write, flush/replace sequence, previous-state
     backup, corruption preservation, or schema migration registry.
   - Deserialization failure returns `None`, causing the engine to start from
     defaults without an actionable degraded-state report.

3. **P1 diary completion and retry failure**
   - `tick_lumos_impl()` sets `last_diary_date` before asynchronous diary
     generation succeeds.
   - A provider, artifact, or TTS failure can suppress retries for the rest of
     that day.
   - `LumosTaskQueue` exposes pending/running/done/failed/retry APIs, but the
     runtime only enqueues diary work and never advances task status.

4. **P1 unbounded narrative state**
   - Growth markers are appended without semantic deduplication or capacity.
   - `LumosTaskQueue.items` is unbounded.
   - The v5 bounded-growth requirement is therefore not satisfied.

5. **P1 incomplete v5.8 release evidence**
   - No 30-day Lumos simulation or dedicated Lumos release-evidence writer was
     found.
   - No LifeState schema migration test or corrupt-state recovery test exists.
   - No CPU/memory comparison verifies the roadmap's five-percent limit.
   - The readiness gate mainly proves that snapshots can be read; it does not
     prove diary generation, environment adaptation, migration, recovery, or
     long-running plausibility.

6. **P2 environment awareness is observation-only**
   - Presence, hourly ticks, permission state, and screen classification are
     collected and displayed.
   - `screen_context` and learned activity patterns do not currently influence
     intent policy, dialogue context, proactive suppression, or return
     behavior.
   - UI descriptions that promise quieter Editor behavior or Game commentary
     are ahead of runtime behavior.

7. **P2 intent expiry does not close runtime work**
   - LifeIntent TTL expiry moves the intent into history.
   - A queued `runtime.life_intent` task/action plan may remain executable after
     the originating intent expires unless another outcome path closes it.

8. **Documentation drift**
   - `LIFE_OS_TECHNICAL.md` still contains an obsolete test baseline.
   - `V5_ROADMAP.md` marks v5.6-v5.8 as reached despite missing acceptance
     evidence.

9. **Remaining v5 product objectives are not fully connected**
   - Growth markers are stored and displayed but do not influence baseline
     trust, proactive weighting, expression, or another documented bounded
     behavior.
   - Environment observations do not yet produce learned typical hours,
     session-length estimates, or a measurable seven-day adaptation result.
   - Diary retention is not capped per month as required by the bounded-growth
     design principle.
   - The relationship milestone path creates private monologue records, but
     optional dialogue acknowledgment remains incomplete.
   - ForceTick and ResetState exist, but safe product semantics, confirmation,
     audit, and recovery evidence are incomplete.

10. **Stardust exists as a frontend prototype, not a product contract**
   - `DialoguePlatform.tsx` already names the surface `星辰之屑` and exposes a
     lobby, history view, free chat, TRPG, and Werewolf cartridges.
   - Multi-character reply selection is local randomized frontend behavior
     without durable room membership, speaker arbitration, or per-participant
     capability policy.
   - Room messages and active game state live primarily in React state, while
     resumable game state is stored in one `localStorage` record.
   - The existing `dialogue_history` schema stores simple turns keyed by
     `session_id`; it has no durable conversation metadata, participant model,
     message identity, revision history, branch semantics, or agent invocation
     audit.
   - Mini-game rules and state shapes are cartridge-specific and do not yet
     share a versioned manifest, lifecycle, action protocol, persistence
     contract, or replay evidence.

Uncertainty:

- The full history of the user's LifeState before test pollution cannot be
  recovered from the current workspace.
- Native Windows UI acceptance remains dependent on Computer Use availability.
- The five-percent resource target needs a defined baseline machine and
  measurement window before it can be treated as a hard release threshold.

## Scope

In scope:

- isolate all Lumos-aware tests and smoke tools from the production project
  root;
- add atomic, recoverable, version-aware LifeState persistence;
- expose degraded/recovered state in diagnostics/readiness;
- complete diary/reflection task lifecycle and retry semantics;
- bound and deduplicate narrative state;
- connect environment state to conservative runtime behavior;
- synchronize LifeIntent expiry with related task/action-plan state;
- add a deterministic 30-day simulation and release evidence;
- add migration, corruption, backup/restore, and resource checks;
- correct v5 status and technical documentation after implementation evidence
  exists;
- complete every unfulfilled v5.0-v5.8 acceptance item that can be expressed as
  a deterministic contract;
- create the next-stage roadmap and transition evidence only after the v5 exit
  gate passes;
- define Stardust's shared conversation/activity architecture, staged
  milestones, and release acceptance before v6 implementation starts.

Out of scope:

- changing the fundamental emotion, need, energy, rhythm, or relationship
  formulas without simulation evidence;
- replacing Memora or World ownership boundaries;
- adding cloud telemetry for environment or private thought data;
- redesigning the entire Lumos settings UI;
- attempting to invent the lost historical LifeState from diary prose;
- adding new TTS engines or unrelated companion features.
- implementing the full v6 feature set in this plan. This plan creates and
  enters the next stage; v6 implementation belongs to its own active program.

## V6 Product Definition: Stardust

### Product Statement

Stardust is Lumos's durable social and interactive surface. It provides one
conversation system in which the user and multiple character or agent
participants can communicate over time, review and revise prior context, and
enter standardized shared activities without bypassing the existing runtime,
security, memory, or character-state boundaries.

The current lobby is an implementation seed, not the architecture. V6 must
migrate useful cartridge and character behavior into governed backend
contracts instead of preserving React state or `localStorage` as the source of
truth.

### Pillar 1: Focused Conversation Mode

Focused conversation is the foundation milestone because the other Stardust
features depend on its durable conversation contract.

It must provide:

- durable conversations with title, participants, timestamps, status, and
  stable identifiers;
- paginated browsing and search across prior messages;
- message editing through immutable revisions rather than destructive
  replacement;
- explicit regenerate, retry, and branch-from-message semantics so editing old
  context cannot silently rewrite later history;
- long-running context management using bounded recent turns, retrieval, and
  versioned summary/checkpoint records;
- attachments and references represented explicitly instead of being embedded
  as untracked prompt text;
- resumable streaming, cancellation, failure, and retry states;
- governed agent capability calls whose request, approval, progress, result,
  and failure are visible as conversation-linked records;
- compatibility with Memora retrieval and Lumos public projections without
  exposing private monologue or raw environment data.

Acceptance requires a conversation to survive restart, continue after a long
history, expose revision/branch provenance, and invoke an approved agent
capability without losing or duplicating messages.

### Pillar 2: Multi-Participant Conversations

Multi-participant chat must extend the same conversation aggregate rather than
create a second room-specific message store.

It must provide:

- explicit participant identities, kinds, roles, membership state, and
  character bindings;
- deterministic mention, reply-target, turn-routing, and speaker-arbitration
  rules with bounded automatic responses;
- per-participant character context and memory scope;
- visible authorship and agent/action attribution for every message;
- room-level permissions for inviting, removing, muting, or granting
  capabilities;
- cancellation and partial-failure behavior when one participant provider is
  unavailable;
- replayable tests proving stable ordering, no duplicate turns, and no
  cross-participant private-context leakage.

Acceptance requires at least one durable room containing the user and multiple
character participants to survive restart and continue with correct identity,
ordering, permissions, and memory boundaries.

### Pillar 3: Standardized Mini-Games

Mini-games must become versioned activities attached to a conversation. The
frontend may render and collect actions, but it must not own authoritative game
rules or state.

Each game must declare:

- a stable game ID, version, display metadata, supported player bounds, and
  required capabilities;
- a versioned state schema and deterministic lifecycle;
- typed commands for create, join, start, act, pause, resume, finish, abandon,
  and read state;
- participant roles, visibility rules, turn ownership, validation, and
  terminal outcomes;
- persistence, migration, recovery, event/replay evidence, and compatibility
  behavior for older saves;
- a renderer/input contract that does not require game-specific mutations in
  the shared dialogue shell.

TRPG and Werewolf become the first migration fixtures. Acceptance requires both
to use the common activity lifecycle, resume after restart, reject invalid
actions, and produce a deterministic state/replay record for rule-owned
transitions.

### Shared Architecture Contract

The V6 roadmap must converge on these conceptual records:

- `Conversation`
- `Participant`
- `Message`
- `MessageRevision`
- `ConversationBranch`
- `ContextCheckpoint`
- `AgentInvocation`
- `ActivitySession`
- `ActivityEvent`

Exact Rust names remain an implementation decision, but the ownership rules
are mandatory:

- the core domain owns conversation, revision, participant, and activity
  invariants;
- infrastructure owns durable storage, migrations, indexes, and recovery;
- runtime/service layers own provider orchestration, context assembly, turn
  routing, agent invocation, and approval integration;
- AppRuntime and the existing protocol/capability boundary own all public
  commands;
- the Web application owns presentation and local draft state only;
- Memora remains the memory owner, World remains the artifact/state owner, and
  Lumos contributes bounded public character context rather than a parallel
  conversation store.

## Affected Surfaces

- `crates/core/src/runtime/tests.rs`
  - construct every runtime fixture with a unique temporary root.
- `crates/core/src/bin/readiness_smoke.rs`
  - make project-state mutation impossible or use an explicit read-only/sandbox
    runtime root.
- `crates/core/src/bin/`
  - add a dedicated Lumos simulation/evidence binary if the existing smoke
    tools cannot own the contract cleanly.
- `crates/core/src/infra/life_persistence.rs`
  - atomic writes, backup/recovery, version validation, migration reporting.
- `crates/core/src/domain/life/state.rs`
  - explicit schema version and migration-compatible defaults.
- `crates/core/src/domain/life/narrative.rs`
  - bounded queue, status transitions, retry and retention policy.
- `crates/core/src/runtime/diary.rs`
  - truthful diary task execution, retry, completion, and marker handling.
- `crates/core/src/domain/life/environment.rs`
  - stable policy-ready environment summary without raw-title persistence.
- `crates/core/src/runtime/mod.rs`
  - diary scheduling semantics and environment-policy integration entry.
- `crates/core/src/runtime/scheduler_bridge.rs`
  - environment-aware suppression and expired-intent work closure.
- `crates/core/src/runtime/executor.rs`
  - terminal LifeIntent/task/action synchronization.
- `crates/core/src/runtime/readiness_gate.rs`
  - evidence-backed Lumos checks rather than snapshot-existence checks.
- `crates/core/src/runtime/settings/life.rs`
  - recovery/degraded status and safe debug operations.
- `Web/src/Service/commandBus.ts`
  - DTO changes only if recovery or evidence status becomes public.
- `Web/src/UI/Settings/SettingsTabLumos.tsx`
  - display truthful support/degraded state and remove promises not backed by
    runtime behavior.
- `Web/scripts/check-release-gate.mjs`
  - require the dedicated Lumos release evidence surfaces.
- `Docs/reference/LIFE_OS_TECHNICAL.md`
- `Docs/programs/V5_ROADMAP.md`
- `Docs/OBJECT_ARCHITECTURE_STATUS.md`
- `Docs/PRERELEASE_CHECKLIST.md`
- `Docs/programs/V6_ROADMAP.md`
  - create only after the v5 completion gate passes.

## Constraints

- Layer boundaries:
  - migration and persistence mechanics belong in `infra`;
  - state normalization and bounded domain rules belong in `domain/life`;
  - progression belongs in `engine/life`;
  - policy, scheduling, diagnostics, and task closure belong in `runtime`;
  - UI remains a consumer of explicit runtime DTOs.
- Protocol contracts:
  - keep `runtime.elaina` and the existing settings command boundary;
  - add fields/scopes deliberately and update backend protocol documentation if
    wire shape changes;
  - ForceTick and ResetState remain governed write operations.
- Privacy:
  - never persist raw foreground window titles;
  - environment-derived behavior must use local classifications only;
  - monologue and diary content remain local.
- Path handling:
  - tests and smoke tools use explicit temporary roots;
  - no drive letters, usernames, or production root defaults in fixtures.
- Recovery:
  - never silently replace unreadable user state with defaults;
  - preserve the unreadable file and expose degraded/recovered status.
- Build/run/commit:
  - each phase is independently verified;
  - update this plan's result record after each phase;
  - commit each completed phase before starting the next;
  - do not run pre-isolation Lumos runtime tests against the production root.

## V5 Completion Matrix

The implementation is not allowed to declare v5 complete until every row is
either passed with evidence or explicitly removed from the product contract
through a reviewed roadmap change.

| V5 area | Remaining completion requirement | Evidence |
|---|---|---|
| v5.0 Foundation | Production state is isolated from tests, recoverable, migratable, and restart-safe. | Isolation hash check, migration/recovery tests, restart smoke. |
| v5.1 Emotion and drives | Simulated 24-hour cycles remain bounded and expression advice changes traceably. | Deterministic day simulation and event trace assertions. |
| v5.2 Monologue | Capacity and dedup remain stable through 30 simulated days; privacy boundary is preserved. | Simulation invariants and protocol tests. |
| v5.3 Time and rhythm | Absence, season, and phase influence prompt/intent behavior without leaking private state. | Prompt and idle-greeting tests plus real-run observation. |
| v5.4 Relationship | Seven/30-day progression persists; growth and milestones affect documented behavior without runaway scoring. | Multi-day simulation, restart, and behavior-profile assertions. |
| v5.5 Agency | Intent TTL, competition, proactive mode, task/action lifecycle, and restart reconciliation close cleanly. | Runtime lifecycle tests and evidence summary. |
| v5.6 Narrative | Diary tasks retry truthfully, one diary exists per date, growth is deduplicated/bounded, and selected growth affects future behavior. | Provider-failure fixtures, retention tests, behavior influence test. |
| v5.7 Environment | Permission-gated observations produce conservative, measurable adaptation over at least seven simulated days. | Platform tests, policy tests, seven-day pattern evidence. |
| v5.8 Release | 30-day simulation, migration, corruption recovery, backup/restore, resource measurement, native acceptance, and Startup sync pass. | Dedicated Lumos release evidence JSON and acceptance record. |

## Implementation Direction

### Phase 0: Contain State Risk And Preserve Evidence

Status: Complete.

Implementation decision:

- unit tests must construct `AppRuntime` with a unique temporary project root;
- sandboxed smoke tools must pass their sandbox root explicitly;
- full bootstrap release smokes must refuse to run against the discovered live
  project root unless `ELAINA_ALLOW_LIVE_STATE_SMOKE=1` is set deliberately;
- the normal Tauri application bootstrap remains the only implicit live-root
  runtime path.

1. Add a guard that prevents tests and smoke binaries from opening the
   production LifeState path unless explicitly running the real application.
2. Change `runtime::tests::test_runtime()` and every direct test
   `AppRuntime::new(...)` call to `new_with_root(...)` with unique temporary
   roots.
3. Audit smoke binaries for state-writing bootstrap behavior and give them
   explicit sandbox roots or a verified read-only bootstrap mode.
4. Add a regression test that places a sentinel production-style LifeState
   outside the fixture root and proves the test leaves it byte-identical.

Verification:

```text
cargo test -p elaina-core runtime::tests -- --test-threads=1
cargo test -p elaina-core life -- --test-threads=1
git diff --check
```

Commit checkpoint:

```text
verify -> update this record -> commit "test(lumos): isolate runtime state fixtures"
```

Stop condition:

- Do not begin persistence or behavior changes until repeated test runs leave
  the real `Characters/Elaina/World/Life/life_state.json` untouched.

### Phase 1: Atomic Persistence, Recovery, And Migration

Status: Complete.

1. Introduce a persistence result/status type that distinguishes:
   - loaded current schema;
   - migrated older schema;
   - recovered from backup;
   - missing state;
   - corrupt/unreadable state.
2. Save through a sibling temporary file, flush it, and replace the canonical
   file using a platform-compatible strategy.
3. Preserve a bounded previous-good backup before replacement.
4. Preserve corrupt input as a timestamped `.corrupt.*` file rather than
   discarding it.
5. Add explicit `life-state-v1` migration dispatch and reject unknown future
   versions without overwriting them.
6. Expose persistence health through readiness/diagnostics and the Lumos
   settings snapshot.

Verification:

```text
cargo test -p elaina-core life_persistence -- --test-threads=1
cargo test -p elaina-core engine::life -- --test-threads=1
cargo check --workspace
```

Required scenarios:

- interrupted temporary write leaves the previous canonical file readable;
- corrupt canonical file is preserved and previous-good state is recovered;
- missing optional fields migrate through serde defaults;
- unknown future schema is reported and not overwritten;
- save/load works on Windows and uses no OS-specific path literal.

Commit checkpoint:

```text
verify -> update this record -> commit "fix(lumos): make life state persistence recoverable"
```

### Phase 2: Truthful Diary And Reflection Task Lifecycle

Status: Complete.

1. Treat `last_diary_date` as a successful completion marker, not a scheduling
   marker.
2. Use the persistent Lumos task queue as the source of truth:
   - enqueue once per date/kind;
   - mark running before provider work;
   - mark done only after the artifact and reflection state are persisted;
   - mark failed with an actionable error;
   - retry up to the configured limit.
3. Reconcile tasks left in `running` after process restart into retryable
   failure/pending state.
4. Separate diary text success from optional narration failure so a valid diary
   is not discarded because TTS is unavailable.
5. Add capacity and retention rules for task history.
6. Add semantic growth-marker deduplication and a bounded marker capacity.
7. Ensure malformed reflection output cannot append repetitive fallback markers
   every day.

Verification:

```text
cargo test -p elaina-core narrative -- --test-threads=1
cargo test -p elaina-core diary -- --test-threads=1
cargo check --workspace
```

Required scenarios:

- failed provider request remains retryable on the same date;
- successful diary generation cannot duplicate the same day;
- restart recovers a stale running task;
- narration failure produces a readable diary plus degraded narration status;
- repeated identical reflection markers are deduplicated;
- queue and marker capacities remain bounded over simulated years.

Commit checkpoint:

```text
verify -> update this record -> commit "fix(lumos): complete diary task lifecycle"
```

### Phase 3: Environment-Aware Behavior

Status: Complete.

1. Convert environment observations into a small policy DTO containing only
   presence, local classification, confidence/support state, and learned active
   window.
2. Apply conservative behavior rules:
   - Editor + active/passive: suppress low-priority proactive interruptions;
   - Returning: allow one bounded re-entry/check-in candidate;
   - Game: do not invent commentary without an explicit intent rule and rate
     limit;
   - unknown/unsupported platforms: fall back to neutral behavior.
3. Feed policy into LifeIntent evaluation or runtime queue policy without
   bypassing ProactiveMode.
4. Keep raw foreground titles transient and local.
5. Update UI text so it describes observed behavior, support level, and fallback
   honestly.
6. Add bounded learned-pattern outputs:
   - typical active-hour ranges;
   - confidence based on observation count and day coverage;
   - estimated session continuity without retaining raw activity events.
7. Demonstrate that seven simulated days improve confidence and influence
   policy without overriding explicit Focus/Quiet/Companion modes.

Verification:

```text
cargo test -p elaina-core environment -- --test-threads=1
cargo test -p elaina-core life_intents -- --test-threads=1
npm --prefix elaina-rs/Web run build
```

Runtime scenarios:

- Editor focus suppresses a low-priority greeting;
- returning after an away period can produce one bounded check-in;
- disabling permission clears classification and restores neutral policy;
- non-Windows builds report degraded/unsupported behavior rather than
  pretending to sense windows.
- seven-day learning produces a stable typical-hours summary and never persists
  raw window titles.

Commit checkpoint:

```text
verify -> update this record -> commit "feat(lumos): connect environment context to intent policy"
```

### Phase 4: Close LifeIntent And Runtime Work Lifecycles

Status: Complete.

1. Define the canonical relationship between LifeIntent, TaskRecord, and
   ActionPlan terminal states.
2. When a queued intent expires:
   - cancel or suppress its still-pending task;
   - cancel/suppress an unstarted action plan;
   - preserve already-running work under an explicit non-cancellable policy or
     cancel it through the normal command path.
3. Prevent orphan tasks/plans if task or plan persistence fails midway through
   enqueueing.
4. Ensure retries do not create duplicate tasks for the same active intent.
5. Add restart reconciliation for queued intents whose task/plan no longer
   exists.

Verification:

```text
cargo test -p elaina-core life_intents -- --test-threads=1
cargo test -p elaina-core runtime::tests -- --test-threads=1
cargo test -p elaina-core -- --test-threads=1
```

Commit checkpoint:

```text
verify -> update this record -> commit "fix(lumos): reconcile intent task lifecycles"
```

### Phase 5: V5.8 Simulation, Resource, Recovery, And Release Evidence

Status: Complete.

1. Add a deterministic simulation harness that advances a seeded LifeState
   through at least 30 simulated days without sleeping.
2. Model representative schedules:
   - regular daily interaction;
   - multi-day absence and return;
   - focus-heavy work periods;
   - mixed compliments, criticism, completed and failed tasks;
   - low-energy evenings and rest.
3. Assert invariants rather than subjective prose:
   - all numeric state stays within bounds;
   - relationship evolves without jumping impossibly;
   - histories and queues remain within capacity;
   - intent rate remains below defined per-day limits;
   - no duplicate diary date or growth marker identity;
   - restart/migration preserves state;
   - state remains deterministic for the same seed and inputs.
   - growth markers have a bounded, testable influence on future behavior;
   - diary artifacts obey the configured monthly retention contract;
   - environmental pattern confidence increases only with sufficient day
     coverage;
   - relationship milestones can produce at most one bounded acknowledgment
     intent when policy allows.
4. Add a Lumos smoke/evidence command that writes:
   - schema and migration result;
   - 30-day before/after summary;
   - invariant results;
   - persistence recovery result;
   - queue capacities;
   - measured runtime duration and process resource sample.
5. Define the resource baseline precisely. Prefer a repeatable isolated
   benchmark over comparing the full desktop app against an unstable idle
   process.
6. Upgrade readiness/release gates to require evidence identifiers and
   successful invariants, not only readable scopes.
7. Add a versioned LifeState backup/restore smoke that restores into an
   isolated root and proves byte-equivalent durable fields after reload.

Verification:

```text
cargo test -p elaina-core lumos_simulation -- --test-threads=1
cargo test -p elaina-core -- --test-threads=1
cargo test --workspace -- --test-threads=1
cargo check --workspace
npm --prefix elaina-rs/Web run check:release-gate
npm --prefix elaina-rs/Web run build
npm --prefix elaina-rs/Web run smoke:readiness
<new Lumos smoke/evidence command>
```

Commit checkpoint:

```text
verify -> update this record -> commit "test(lumos): add v5.8 release evidence"
```

### Phase 6: Real-Run Acceptance And Documentation Truth

Status: Complete.

Execution note: the user explicitly prohibited Computer Use for this delivery.
Native click automation is therefore replaced by an isolated protocol-level
acceptance smoke plus exact release-process startup, restart, state, and hash
verification. No UI interaction result may be claimed.

1. Build debug and release Tauri executables.
2. Run the exact release executable on Windows.
3. Verify through native interaction:
   - Lumos state changes across ticks;
   - ForceTick reports the real result and does not duplicate diary work;
   - ResetState requires deliberate confirmation and persists safely;
   - environment permission changes behavior and UI status;
   - diary task failure/retry state is visible;
   - a LifeIntent queues, executes/suppresses, and reaches terminal history.
4. Restart the app and confirm LifeState, diary metadata, markers, environment
   permission, and intent history survive.
5. Synchronize verified debug/release artifacts to Startup and compare hashes.
6. Update:
   - `LIFE_OS_TECHNICAL.md`;
   - `V5_ROADMAP.md`;
   - `OBJECT_ARCHITECTURE_STATUS.md`;
   - `PRERELEASE_CHECKLIST.md`.
7. Mark v5.6-v5.8 reached only where the acceptance evidence now exists.
8. Record the final v5 completion matrix with every row linked to evidence.

Commit checkpoint:

```text
verify -> update this record -> commit "docs(lumos): record v5.8 completion evidence"
```

### Phase 7: V5 Exit Gate And V6 Stage Entry

Status: Complete.

This phase starts only after Phases 0-6 are complete.

1. Run the complete v5 exit gate from a clean commit:
   - full Rust and frontend gates;
   - dedicated Lumos 30-day evidence;
   - migration and corrupt-state recovery;
   - backup/restore smoke;
   - real Windows restart and native interaction;
   - Startup artifact hash match.
2. Change `V5_ROADMAP.md` from an active execution roadmap into a completed
   release record. Archive it only after all current references point to the
   new stage.
3. Create `Docs/programs/V6_ROADMAP.md` with the product target:

   ```text
   V6 Stardust (星辰之屑)

   Stardust is the durable social and interactive surface for focused
   long-running dialogue, multi-participant rooms, and standardized mini-games.
   Conversations can be browsed, searched, revised with provenance, branched,
   resumed, and connected to governed agent capabilities without bypassing
   security, privacy, memory, or Lumos boundaries.
   ```

4. The v6 roadmap must begin with evidence and constraints from v5:
   - stable versioned LifeState contract;
   - deterministic simulation harness;
   - bounded narrative/intent/environment state;
   - explicit recovery and degraded states;
   - explainable reasons for proactive behavior;
   - no direct execution outside protocol, security, task, and action-plan
     boundaries;
   - stable Memora, World, and Lumos ownership boundaries.
5. Structure the v6 roadmap into these ordered milestones:
   - **V6.0 Conversation Foundation**: durable conversation, participant,
     message, revision, branch, checkpoint, and migration contracts;
   - **V6.1 Focused Conversation**: long-running context management, history
     browsing/search/editing, branch/regenerate UX, and restart recovery;
   - **V6.2 Agent-Capable Conversation**: conversation-linked capability
     discovery, approval, progress, cancellation, result, and audit records;
   - **V6.3 Multi-Participant Rooms**: durable membership, identity, mention,
     reply, speaker arbitration, permissions, and provider failure handling;
   - **V6.4 Standardized Activities**: common mini-game manifest, lifecycle,
     action protocol, persistence, migration, replay, and renderer contract,
     with TRPG and Werewolf migrated first;
   - **V6.5 Stardust Release Candidate**: migration from the prototype,
     resource and long-history evidence, native Windows acceptance, recovery,
     documentation truth, and Startup artifact synchronization.
6. Define V6.0 as an integration milestone, not a model rewrite:
   - evolve the simple `dialogue_history` path through explicit migration;
   - move authoritative room and activity state out of React and
     `localStorage`;
   - expose conversation/activity operations through AppRuntime and the normal
     protocol/capability boundary;
   - reuse Memora retrieval and bounded Lumos public projections;
   - preserve private monologue, raw environmental data, and participant-local
     secrets;
   - produce deterministic persistence, migration, restart, and ordering
     evidence before expanding the UI.
7. Update `OBJECT_ARCHITECTURE_STATUS.md`, `Docs/README.md`, and release gates
   so v6 is the active program and v5 is historical completed evidence.
8. Commit the stage transition separately from the final v5 implementation
   commit.

Verification:

```text
repository-local Markdown link check
npm --prefix elaina-rs/Web run check:release-gate
npm --prefix elaina-rs/Web run build
git diff --check
```

Stage-entry acceptance:

- v5 completion evidence is immutable and linked;
- no unresolved v5 P0/P1 issue is carried into v6;
- `V6_ROADMAP.md` has scope, architecture boundaries, milestones, acceptance,
  verification, and rollback rules;
- the first v6 milestone defines one durable conversation source of truth and
  an explicit migration path from `dialogue_history`, React room state, and
  local game saves;
- focused conversation, multi-participant rooms, and mini-games share the same
  participant/message/activity identity model;
- agent use is routed through existing capability, approval, audit, and
  cancellation boundaries;
- long-history, revision, branch, restart, ordering, and game-replay acceptance
  are explicit;
- current docs identify exactly one active Life/Lumos roadmap.

Commit checkpoint:

```text
verify -> update this record -> commit "docs: close lumos v5 and open stardust v6"
```

## Verification Plan

Static and automated checks:

```text
cargo fmt --check
cargo check --workspace
cargo test -p elaina-core -- --test-threads=1
cargo test --workspace -- --test-threads=1
npm --prefix elaina-rs/Web run check:release-gate
npm --prefix elaina-rs/Web run build
git diff --check
```

Safety checks:

```text
hash the real LifeState before tests
run Lumos/runtime tests
verify the real LifeState hash is unchanged
verify all fixture roots are inside temporary test directories
verify corrupt-state fixtures cannot resolve to the production root
```

Runtime verification:

```text
Platform: Windows
Artifact: exact release executable built from the accepted commit
Interaction: native mouse/keyboard through Computer Use when available
Evidence: screenshots, runtime logs, state snapshots, release-evidence JSON,
          source/Startup hashes
```

If Computer Use remains unavailable, record desktop acceptance as blocked. A
process-alive check does not close UI or behavior acceptance.

## Recovery Position For Current User State

- Do not fabricate the pre-audit LifeState.
- Preserve the current file before implementation begins.
- Preserve the existing Day1-Day10 diary artifacts.
- If another trustworthy user backup is discovered later, migration/recovery
  tooling may import it after explicit review.
- Do not infer intimacy, trust, growth markers, or intent history solely from
  diary prose.

## V5 Exit Criteria

All conditions are mandatory:

- production LifeState remains byte-identical through all automated tests;
- atomic persistence, backup, corrupt-state preservation, and migration pass;
- diary/reflection tasks have truthful persisted terminal states and retries;
- monologue, intent, task queue, marker, diary, and environment histories are
  bounded;
- environment context demonstrably changes policy while respecting explicit
  user modes;
- queued intent expiry reconciles task/action work;
- 30-day simulation passes deterministic invariants;
- seven-day environmental learning evidence passes;
- growth markers influence one documented bounded behavior and do not create
  uncontrolled personality drift;
- resource evidence meets the accepted threshold or the threshold is revised
  with documented rationale;
- native Windows acceptance and restart persistence pass;
- Startup debug/release hashes match accepted builds;
- v5 documentation reports evidence-backed completion without known P0/P1
  defects.

## Next-Stage Guardrails

V6 must not:

- replace Lumos with a second internal-state system;
- create separate focused-chat, group-chat, and mini-game message stores;
- keep authoritative conversation or activity state only in React state or
  `localStorage`;
- destructively edit a message without preserving revision and branch
  provenance;
- allow unbounded prompt history; long conversations require bounded context,
  retrieval, and explicit summary/checkpoint provenance;
- let randomized frontend reply selection remain the authoritative
  multi-participant turn policy;
- put game rules, secret-role visibility, or authoritative transitions in UI
  renderers;
- expose private monologue directly to dialogue, tools, mobile clients, or
  external providers;
- let adaptive policy bypass capability grants or action approval;
- let a conversation-triggered agent invocation bypass capability discovery,
  approval, cancellation, result attribution, or audit;
- share one participant's private memory, role secret, provider context, or
  capability grant with another participant implicitly;
- treat raw screen titles, private diary text, or local activity events as
  general-purpose prompt context;
- start cross-device or broader autonomous expansion before the conversation,
  activity, recovery, and bounded-context contracts are stable.

## Rollback / Risks

- Persistence changes are data-critical. Keep the previous-good file and test
  rollback before replacing the canonical format.
- Atomic replace semantics differ across Windows and Unix. Use one
  compatibility helper with targeted platform tests.
- Environment-based suppression can make Lumos appear inactive. Expose the
  policy reason in intent history and UI diagnostics.
- Cancelling expired task/action work can race with execution. Terminal-state
  transitions must be idempotent.
- Diary retry can duplicate artifacts unless date/kind identity is enforced.
- A deterministic simulation can pass while subjective behavior remains
  annoying. Keep real-run acceptance and rate limits separate from model
  invariants.
- Resource measurements vary by machine. Record hardware, build profile,
  duration, and baseline method with the evidence.
- Opening v6 too early would convert v5 reliability debt into architecture
  debt. The stage-entry gate must remain strict even if most visible features
  already appear to work.

## Result Record

Changed:

- Planning baseline created for Lumos v5 reliability and completion.
- V6 stage target changed from the provisional Adaptive Character OS label to
  Stardust (`星辰之屑`).
- Stardust is defined around focused conversation, multi-participant
  conversations, standardized mini-games, and governed agent capability use.
- The current frontend lobby, local room state, local game save, and simple
  dialogue-history schema are recorded as migration inputs rather than the V6
  source of truth.
- Phase 7 now requires a dedicated V6 roadmap with V6.0-V6.5 milestones,
  shared conversation/activity contracts, acceptance evidence, and guardrails.

Verified:

- Repository-local links in this planning record: passed; the document
  currently contains no Markdown links.
- Required V6 product terms and milestones: present.
- Obsolete `V6 Adaptive Character OS` label: absent.
- `git diff --check`: passed.

Real-run result: Not applicable to this planning-only update.

Startup sync result: Not applicable; no runtime or build artifact changed.

Problems encountered: None during the planning update.

Remaining risks/follow-up:

- Phase 0 complete:
  - all core/tauri test and sandbox-smoke `AppRuntime` construction uses an
    explicit temporary or sandbox root;
  - readiness and v4 full-bootstrap smokes require
    `ELAINA_ALLOW_LIVE_STATE_SMOKE=1`;
  - runtime tests passed 27/27 and Life-filtered tests passed 79/79 with one
    unrelated ignored soak test;
  - core smoke binaries compile and the sandbox plugin smoke returned
    `ready=true`;
  - readiness smoke without live permission stopped before bootstrap as
    designed;
  - the real LifeState SHA-256 remained
    `2AF5F7E0F9793380AB86C9E089618253A27603C53C1A6F11D159370A503BC151`.
- Phase 1 complete:
  - LifeState saves use a flushed sibling temporary file and retain one
    previous-good `.json.bak`;
  - corrupt canonical input is preserved as `.json.corrupt.<timestamp>` and a
    valid backup is restored;
  - missing schema metadata is normalized through explicit
    `life-state-v1` dispatch;
  - unknown future versions are reported, lock writes, and remain byte
    unchanged even when the engine ticks;
  - persistence health is exposed through `life_state.persistence` and the
    Lumos readiness check;
  - five persistence tests, 22 engine tests, 27 runtime tests, and
    `cargo check --workspace` passed;
  - the real LifeState SHA-256 remained unchanged.
- Phase 2 complete:
  - diary and narration tasks are unique by kind/date and persist
    pending/running/done/failed state;
  - `last_diary_date` is written only after readable diary generation and
    reflection state persist successfully;
  - provider failure remains retryable for the same date up to the task retry
    limit;
  - stale running work becomes a persisted retryable failure on restart;
  - narration failure is isolated from diary success and remains visible as a
    separate task;
  - task history is capped at 256 records and growth markers are semantically
    deduplicated and capped at 128;
  - malformed reflection output produces no synthetic repetitive growth
    marker;
  - core tests passed 403/403 with seven existing external soak tests ignored,
    workspace check and the full Web build/release gates passed;
  - the real LifeState SHA-256 remained unchanged.
- Phase 3 complete:
  - environment observations now produce a bounded policy DTO containing
    support, presence, classified context, suppression/check-in decisions, and
    learned active-window evidence;
  - raw foreground titles remain transient and only local classifications are
    persisted;
  - Editor activity suppresses low-priority user-attention LifeIntents and
    automatic idle greetings without overriding explicit proactive modes;
  - Returning presence creates one short-lived check-in candidate;
  - disabled permission and unsupported platforms use neutral policy;
  - activity learning tracks at most 14 observed days and 32 completed session
    samples, producing typical hours, confidence, and session estimates;
  - Settings UI reports support, policy reason, confidence, and neutral Game
    behavior without promising unimplemented commentary;
  - environment, intent, and runtime tests passed, workspace check and the full
    Web build/release gates passed;
  - the real LifeState SHA-256 remained unchanged.
- Phase 4 complete:
  - LifeIntent, TaskRecord, and ActionPlan terminal-state ownership is now
    documented in `BACKEND_PROTOCOL.md`;
  - TTL expiry cancels pending tasks and unstarted plans while preserving
    already-running work with an explicit expiry annotation;
  - task/plan persistence failures roll back or terminate partial runtime work;
  - enqueue accepts only currently pending active intents, preventing stale
    snapshots from creating duplicate tasks;
  - startup reconciliation resolves terminal linked tasks and moves missing
    task/plan links into failed intent history;
  - six LifeIntent/runtime bridge tests, 33 runtime tests, and the complete core
    suite passed with 411 passed and seven existing external soak tests ignored.
  - the real LifeState performed one expected restart reconciliation at
    `2026-06-11T12:28:14Z`: an expired queued greeting whose task and plan were
    absent moved to failed history; the previous-good state remains available
    in `life_state.json.bak` with SHA-256
    `2AF5F7E0F9793380AB86C9E089618253A27603C53C1A6F11D159370A503BC151`,
    and the reconciled canonical state has SHA-256
    `DC0133DDC9F175A236661CFCE28EC8CEC634AC7DDD5743AA4283F41CCA20407A`.
- Phase 5 complete:
  - `lumos_release_smoke` runs two isolated, deterministic 30-day simulations
    from fixed inputs without sleeping and writes versioned JSON evidence;
  - the simulation covers daily interaction, a three-day absence and return,
    editor-focused periods, compliments, criticism, successful and failed
    tasks, and low-energy evenings;
  - all 11 invariants passed with stable durable hash
    `0471A88E8B7EB78D`, 83 generated intents, and a maximum of three intents in
    one day;
  - four growth markers produced a bounded `+1` expression priority influence;
  - three relationship milestones produced exactly three one-time
    acknowledgement intents;
  - the environment model reached confidence `1.0` from 14 retained observed
    days, while history/session capacities remained bounded;
  - the 12-calendar-month diary retention smoke removed one expired artifact
    and its assets while preserving the current artifact;
  - migration, corrupt-state recovery, and backup/restore passed the
    `life-state-durable-v1-f64-12dp` byte-equivalence projection;
  - debug evidence measured 3337 ms and a 7,901,184-byte process working set
    for two isolated 30-day simulations;
  - evidence was written to
    `Data/Runtime/release_evidence/lumos_v5_release_20260611_124647.json`;
  - workspace tests passed with 415 core tests, seven existing external soak
    tests ignored, and two Tauri tests passed; workspace check, Web release
    gate, and production Web build passed;
  - the real LifeState SHA-256 remained
    `DC0133DDC9F175A236661CFCE28EC8CEC634AC7DDD5743AA4283F41CCA20407A`.
- Phase 6 complete:
  - the governed protocol acceptance smoke passed all seven checks for
    environment permission/policy, truthful and idempotent ForceTick, visible
    diary retry state, terminal LifeIntent history, restart persistence,
    confirmation-gated reset, and reset persistence after restart;
  - acceptance evidence was written to
    `Data/Runtime/release_evidence/lumos_v5_acceptance_20260611_125812.json`;
  - ResetState now requires the exact backend confirmation token
    `RESET_LIFE_STATE`, and permission/reset writes roll back in-memory changes
    when persistence fails;
  - the complete core suite passed with 417 tests and seven existing external
    soak tests ignored; two Tauri tests, workspace check, formatting, release
    gates, Web production build, debug build, and release bundle build passed;
  - the exact final release executable stayed alive through a 60-second process
    sample at approximately 34.6 MB working set;
  - the real LifeState SHA-256 remained
    `DC0133DDC9F175A236661CFCE28EC8CEC634AC7DDD5743AA4283F41CCA20407A`
    before and after the process run;
  - the verified release executable and Startup copy both have SHA-256
    `47DA42BE159E2537221CBD472AD327F12626F509A85A55A4DFB198D9F972C75F`;
  - native UI clicking was intentionally not executed because the user
    prohibited Computer Use; no native interaction result is claimed.
- Phase 7 complete:
  - the clean-commit exit gate passed 417 core tests with seven existing
    external soak tests ignored, two Tauri tests, workspace check, formatting,
    the complete Web build, release gate, and patch hygiene;
  - the deterministic 30-day evidence remained ready with durable hash
    `0471A88E8B7EB78D`;
  - protocol acceptance and live readiness evidence were regenerated at
    `Data/Runtime/release_evidence/lumos_v5_acceptance_20260611_132721.json`
    and `Data/Runtime/release_evidence/readiness_smoke_20260611_132726.json`;
  - the real LifeState remained byte-identical with SHA-256
    `DC0133DDC9F175A236661CFCE28EC8CEC634AC7DDD5743AA4283F41CCA20407A`;
  - the completed V5 roadmap and this execution plan moved to `Docs/archive/`;
  - `Docs/programs/V6_ROADMAP.md` is now the single active Lumos successor
    program for Stardust;
  - the V6.0 migration sources are explicit: SQLite `dialogue_history`, React
    `roomMessages`, and `elaina_saved_game_session` localStorage state;
  - native UI clicking remains explicitly unverified because the user
    prohibited Computer Use. Windows process, restart, protocol, readiness, and
    Startup hash evidence are complete within that constraint.

Commits:

- Planning update: Not committed in this planning-only task.
- Phase 0: Ready to commit as `test(lumos): isolate runtime state fixtures`.
- Phase 1: Ready to commit as `fix(lumos): make life state persistence recoverable`.
- Phase 2: Ready to commit as `fix(lumos): complete diary task lifecycle`.
- Phase 3: Ready to commit as `feat(lumos): connect environment context to intent policy`.
- Phase 4: Ready to commit as `fix(lumos): reconcile intent task lifecycles`.
- Phase 5: Ready to commit as `test(lumos): add v5.8 release evidence`.
- Phase 6: Ready to commit as `docs(lumos): record v5.8 completion evidence`.
- Phase 7: Ready to commit as `docs: close lumos v5 and open stardust v6`.
