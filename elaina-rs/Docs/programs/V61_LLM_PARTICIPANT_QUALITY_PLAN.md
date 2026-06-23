# V6.1 LLM Participant Quality Plan

## Purpose

V6.1 Werewolf is rule-authoritative, but real play is broken in two distinct
ways, confirmed by user-provided runtime screenshots plus code reading:

1. **Hard P0 — game does not advance.** Submitting a night action fails with
   `UNIQUE constraint failed: activity_events.id`, and the LLM controller then
   stalls the whole game with `角色控制器已暂停` after a JSON parse error. The
   Activity enters `paused` and cannot recover without manual retry.
2. **Quality gap — NPCs feel dumb and identical.** Six non-user participants
   share one generic prompt, have no per-character persona, no decision memory,
   and parse model output with a brittle JSON extractor.

This plan defines the staged repair. It treats item 1 as a blocking hotfix
(Slice 0, must land first) and item 2 as follow-up quality work. It does not
change Rust rule authority, secret isolation, event sourcing, or the cartridge
contract. All changes are confined to event ID generation, idempotence
handling, controller request assembly, decision parsing, fault handling, and
prompt assembly wiring.

## Evidence Correction Note

The first draft of this plan was written from code inference alone and skipped
two user-provided screenshots. The screenshots are the primary evidence and
corrected the priority:

- Screenshot 1: red banner `行动提交失败：Error: UNIQUE constraint failed:
  activity_events.id` during night action submission. This is a persistence-
  layer hard error that the code-inference draft completely missed. It is now
  Slice 0.
- Screenshot 2: purple banner `角色控制器已暂停` with
  `elaina · parse: controller response is not valid decision JSON: expected
  ident at line 1 column 3`, whole Activity paused. This confirmed the brittle
  parsing (Slice 2) and single-participant-failure-stalls-game (Slice 3)
  diagnoses already in the draft.

Lesson recorded: runtime evidence from the user outranks code inference. The
plan now leads with the screenshot-confirmed P0.

## Architecture Context

Read before implementation:

- `Docs/ENGINEERING_GUIDE.md` — mandatory change protocol: plan before code,
  portable paths, real-run verification, one verified commit per small update,
  Startup sync for functional changes.
- `Docs/programs/V6_ROADMAP.md` — Stardust is the active product route. V6.1 is
  marked complete on the rule-authority bar; this plan is follow-up quality and
  reliability work under the same milestone, not a new milestone.
- `Docs/reference/CORE_INTERNAL_BOUNDARY_STANDARD.md` — service/runtime/engine
  ownership boundaries. Event persistence belongs in `infra/database/`; the
  deterministic pipeline belongs in `engine/activity/engine.rs`; controller
  orchestration belongs in `runtime/settings/activity.rs`; prompt assembly
  belongs in `engine/activity/prompt.rs`; rule purity stays in
  `service/activity/werewolf.rs`.

Constraints extracted:

- Controller calls must remain memory-free of cross-participant secrets; any
  memory injection must use the requesting participant's own projection scope.
- Pure rule transitions in the cartridge must not gain filesystem, network,
  clock, or random access. Memory and persona injection happen in the service
  layer before the LLM call, never inside the cartridge.
- Event sourcing invariants must hold: action idempotence, monotonic sequence,
  canonical hash chaining, and deterministic replay. Slice 0 must repair these
  without weakening them.
- One verified commit per slice. Each slice must rebuild, run scoped tests,
  update this record, and commit before the next slice begins.
- Functional changes require background-silent executable verification plus
  Startup artifact sync per the engineering guide.

## Current Diagnosis / Baseline

Confirmed by code reading plus user screenshots (all evidence in this
repository, current `main`):

### P0 — Event ID primary key collision (Screenshot 1)

- `crates/core/src/infra/database/migrations.rs:290-306`:
  `activity_events.id TEXT PRIMARY KEY` plus `UNIQUE(instance_id, action_id)`.
- `crates/core/src/engine/activity/engine.rs:311`:
  `id: format!("evt_{}", logical_time.value())`. The event primary key is
  derived from `logical_time`, which `engine.rs:258` sets to
  `LogicalTime::new(sequence as u64)`.
- `crates/core/src/engine/activity/engine.rs:188-200`: the idempotence check
  queries `get_event_by_action_id` — it guards the `action_id` uniqueness
  constraint, **not** the `id` primary key.
- Therefore two action intents that resolve to the same `sequence` produce the
  same `evt_{sequence}` primary key. The first `INSERT` succeeds; the second
  hits `UNIQUE constraint failed: activity_events.id` and the raw database
  error bubbles to the UI as the red banner in Screenshot 1.
- Realistic triggers:
  - **Concurrency window:** the idempotence check reads committed state. If
    intent A is still in flight when intent B checks `action_id`, B does not
    see A, both compute `sequence = last + 1`, both emit `evt_N`, the second
    insert collides.
  - **Empty `action_id` fallback:** `runtime/settings/activity.rs:142` assigns
    `command.id` to `action_id`. If the frontend omits `command.id`,
    `engine.rs:262-265` falls back to `act_{logical_time}`, which collapses
    distinct concurrent actions onto the same fallback id and same sequence.
  - **Restart sequence skew:** after restart `get_last_event` reads the
    persisted sequence, but the in-memory `window_manager` is rebuilt
    independently. A new action can land on a sequence already occupied by a
    persisted event.
- The roadmap promise "retrying it returns the original result and never
  executes twice" is therefore broken on the production path: the idempotence
  layer guards `action_id` but the collision is on `event.id`.

### P1 — Brittle controller JSON parsing (Screenshot 2)

- `runtime/settings/activity.rs:1016-1042` `parse_activity_controller_decision`
  accepts only raw JSON or a single ```` ```json ```` fence.
- The screenshot error `expected ident at line 1 column 3` indicates the model
  reply did not start with valid JSON (prose prefix, quote, contraction, etc.).
  Each such failure consumes an attempt slot.

### P1 — Single-participant failure stalls the whole game (Screenshot 2)

- `runtime/settings/activity.rs:31` `ACTIVITY_CONTROLLER_ATTEMPTS = 2`.
- `runtime/settings/activity.rs:339-354`: any one participant exhausting its
  attempts calls `pause_activity_controller`, which transitions the entire
  Activity to `paused`. Screenshot 2 shows exactly this state.

### P2 — No per-participant persona

- `runtime/settings/activity.rs:433-440` builds an identical system prompt for
  every non-user participant, varying only the `participant` name string.
- `engine/activity/prompt.rs:93-123` defines
  `PromptAssembler::resolve_prompt_modules` and `assemble` that consume
  `CharacterPackage` + `PromptModulePackage`. A `grep` for these symbols in
  `runtime/` and `service/activity/` returns zero hits. The assembler is built
  and unit-tested but never called from the controller path — a wiring gap.

### P2 — No decision memory per participant

- `request_activity_controller_decision` (`:417-489`) sends only `projection`,
  `recent_visible_events(20)`, `legal_schemas`, `expected_state_hash`. No field
  carries the participant's prior accepted decisions. A Seer can re-inspect the
  same target across rounds because it has no structured memory of prior
  inspections.

### P2 — Schema description / payload enum double source

- `service/activity/werewolf.rs:630-694` writes both a human description and a
  `payload_schema` enum of legal targets. Models often follow the prose and
  ignore the enum, then Rust rejects the illegal target, consuming a retry.

### P3 — Frontend polls every 5 s during controller runs

- `Web/src/UI/StardustActivityPanel.tsx:114` `setInterval(refreshView, 5000)`.
  Users see no progress between polls, so stalls feel longer than they are.

Uncertainty: the live-provider failure rate has not been measured. Slice 0 is
the confirmed blocking defect; Slices 1-6 address the residual quality gap.

## Scope

### In scope

- **Slice 0 (P0 hotfix):** eliminate `activity_events.id` collisions by making
  the event primary key globally unique and independent of `sequence`, and
  guarantee `action_id` is never empty so the idempotence check is effective.
- Tolerant decision parsing that extracts a JSON decision object from common
  model output shapes (prose-wrapped, fenced, trailing commentary) without
  weakening the structural validation that the payload is a JSON object with a
  non-empty schema_id.
- Fault isolation: a single participant's repeated failure degrades that
  participant rather than pausing the entire Activity, while preserving the
  rule that an unavailable controller never silently substitutes a random or
  scripted decision.
- Controller request assembly that adds the participant's own prior accepted
  decisions and observations as short-term memory, scoped to that
  participant's visibility.
- De-duplicating schema guidance so the `payload_schema` enum is the single
  source of legal targets and the human description only explains intent.
- Per-participant persona injection into the controller system prompt, using
  existing `CharacterPackage` / `CharacterCartridgeProfile` types and the
  existing `PromptAssembler`.
- Frontend controller-run feedback: shorter poll interval or event-driven
  refresh during controller runs, with a visible "X is thinking" indicator.

### Out of scope

- Per-participant model/provider routing override. Configuration-layer work;
  deferred to a follow-up plan once persona injection proves the prompt
  assembly path.
- New rule variants, new player counts, or changes to the standard seven-player
  Werewolf cartridge rules.
- Changing the pure cartridge transition contract or adding LLM/network/
  filesystem access inside cartridge transitions.
- Full event-stream / SSE replacement of the controller-run protocol.
- V6.2 TRPG controller adaptation. This plan is V6.1 Werewolf only.

## Affected Surfaces

- `crates/core/src/engine/activity/engine.rs` — event ID generation (Slice 0),
  idempotence interaction with the new ID scheme.
- `crates/core/src/runtime/settings/activity.rs` — guarantee non-empty
  `action_id` (Slice 0); controller loop, retry policy, fault isolation,
  persona + memory injection, tolerant parsing (Slices 1-5).
- `crates/core/src/infra/database/sqlite_activity.rs` — confirm `append_event`
  behavior under the new ID scheme; add a collision-regression test (Slice 0).
- `crates/core/src/engine/activity/prompt.rs` — expose or extend
  `PromptAssembler` so the controller path can assemble a participant system
  prompt from a `CharacterPackage` + `CharacterCartridgeProfile` + selected
  `PromptModulePackage` set (Slice 5).
- `crates/core/src/service/activity/werewolf.rs` — clarify action schema
  descriptions so prose is intent-only and `payload_schema` enum is the legal
  source (Slice 4); no rule changes.
- `crates/core/src/runtime/tests.rs` — regression coverage for event ID
  uniqueness under concurrency/restart, persona injection, decision memory
  scoping, single-participant fault isolation, and tolerant parsing.
- `Web/src/UI/StardustActivityPanel.tsx` — controller-run progress feedback and
  poll cadence (Slice 6).
- `Web/src/Service/activityProtocol.ts` — only if the controller-run protocol
  shape changes; otherwise untouched.
- `Docs/programs/V6_ROADMAP.md` — append a V6.1 follow-up execution record per
  slice, per the docs-first protocol.
- `Docs/programs/V61_LLM_PARTICIPANT_QUALITY_PLAN.md` — this document; update
  the Result Record after each slice.

## Constraints

- Layer boundaries:
  - Event ID generation belongs in `engine/activity/engine.rs`. The database
    layer must continue to enforce `PRIMARY KEY` and `UNIQUE` constraints; it
    must not paper over collisions silently.
  - Persona and memory assembly belong in `runtime/settings/activity.rs`
    calling `engine/activity/prompt.rs`. They must not enter
    `service/activity/werewolf.rs` cartridge transitions.
  - Tolerant parsing is a pure helper beside `parse_activity_controller_decision`.
- Protocol contracts:
  - The event `id` remains a `TEXT PRIMARY KEY`. Slice 0 changes how it is
    generated, not its column or type. Existing replay and hash-chaining must
    reproduce identical results given the same inputs; the `id` is not part of
    the canonical payload hash, so changing its format does not break replay.
  - The controller reply contract remains `{schema_id, payload}` with
    `payload` a JSON object.
- Path handling: no new filesystem paths.
- OS compatibility: pure Rust + frontend changes; no platform-specific behavior.
- Build/run/commit requirements: each slice runs scoped `cargo test`, workspace
  `cargo check`, `npm --prefix Web run build` when frontend changes, debug and
  release Tauri builds plus Startup SHA-256 sync for the closing slice.

## Implementation Direction

Each slice is a separate commit. Before each slice, confirm scope in this
record. After each slice, run its verification, fill its Result Record fields,
and commit before starting the next.

### Slice 0: Eliminate activity_events.id Collisions (P0 Hotfix)

Direction:

- Stop deriving the event primary key from `logical_time`/`sequence`. Generate
  it with `new_protocol_id("evt")` (timestamp + atomic counter,
  `interface/protocol.rs:22`), which is already used elsewhere for unique IDs.
  Keep `sequence` as the authoritative monotonic business field and the
  canonical hash chain input; only the `id` column source changes.
- Guarantee `action_id` is never empty before the idempotence check. If the
  frontend omits `command.id`, synthesize a unique fallback via
  `new_protocol_id("act")` instead of `act_{logical_time}`, so two distinct
  concurrent intents never collapse onto the same fallback id.
- Add a regression test that submits two intents whose `action_id` is empty and
  proves both persist with distinct `event.id` and distinct fallback
  `action_id`, and that a literal duplicate `action_id` still returns
  `ProcessActionResult::Duplicate` without touching the database constraint.
- Add a restart-skew test: persist an event, drop the in-memory engine, reload
  from the store, and confirm the next action's sequence and `event.id` do not
  collide with the persisted event.

Verification:

```text
cargo fmt --all -- --check
cargo check --workspace
cargo test -p elaina-core engine::activity -- --test-threads=1
cargo test -p elaina-core infra::database -- --test-threads=1
cargo test -p elaina-core runtime_stardust_werewolf -- --test-threads=1
```

Real-run scenario: reproduce the screenshot-1 flow — start a seven-player
Werewolf Activity, submit the user night action while LLM controllers also
submit, and confirm no `UNIQUE constraint failed` error and every action
persists with a unique event id.

Commit checkpoint: verify → update Result Record → commit before Slice 1.

### Slice 1: Tolerant Decision Parsing (P1)

Direction:

- Replace the strict raw-or-fence parser with a tolerant extractor that finds
  the first balanced `{...}` object in the reply, then runs the existing
  structural validation on it. Keep rejecting empty schema_id and non-object
  payload.
- Preserve all existing parser tests and add cases for prose-prefixed,
  prose-suffixed, nested-fence, and multi-object (take first) inputs.
- Verify that illegal payloads (e.g. `"payload":"saya"` string) still fail.

Verification:

```text
cargo fmt --all -- --check
cargo check --workspace
cargo test -p elaina-core controller_decision -- --test-threads=1
cargo test -p elaina-core runtime_stardust_werewolf -- --test-threads=1
```

Commit checkpoint: verify → update Result Record → commit before Slice 2.

### Slice 2: Single-Participant Fault Isolation (P1)

Direction:

- Introduce a per-participant fault state distinct from whole-Activity pause.
  When a participant exhausts its attempts, mark that participant as faulted,
  skip it for the current window, and continue other participants that still
  have legal actions.
- Preserve the rule that no controller failure silently substitutes a random
  or scripted decision. A faulted participant's action is recorded as a
  visible controller fault, and the user is offered retry or human-takeover
  for that seat only.
- Only pause the whole Activity when the faulted participant is required to
  advance the phase (e.g. the only living wolf cannot act) and no legal skip
  exists.

Verification:

```text
cargo fmt --all -- --check
cargo check --workspace
cargo test -p elaina-core runtime_stardust_werewolf -- --test-threads=1
cargo test -p elaina-core service::activity::werewolf::tests -- --test-threads=1
```

Real-run scenario: simulate a participant that always returns illegal JSON and
confirm the rest of the table advances; confirm the user sees a per-seat retry
control instead of a whole-game pause.

Commit checkpoint: verify → update Result Record → commit before Slice 3.

### Slice 3: Participant Decision Memory (P2)

Direction:

- Extend the controller request with a bounded short-term memory field built
  from that participant's own projected accepted actions and observed outcomes
  (e.g. Seer inspections, prior votes, wolf kills the wolf itself participated
  in). Source it from the existing projected event stream, filtered to the
  requesting participant's visibility.
- Hard-cap the memory to a small token-bounded window (e.g. the most recent N
  decisions) to avoid prompt bloat. Do not include any event the participant
  cannot already see in its projection.
- Keep the request authority-scoped: memory is read-only context, never a rule
  input.

Verification:

```text
cargo fmt --all -- --check
cargo check --workspace
cargo test -p elaina-core runtime_stardust_werewolf -- --test-threads=1
cargo test -p elaina-core engine::activity::projection -- --test-threads=1
```

Real-run scenario: run two Seer turns against the same target and confirm the
second turn's prompt carries the first inspection; run a Wolf night and confirm
the next night's prompt carries the prior kill only for wolf-team visibility.

Commit checkpoint: verify → update Result Record → commit before Slice 4.

### Slice 4: Schema Guidance De-duplication (P2)

Direction:

- Rewrite Werewolf `ActionSchema` descriptions to state intent only ("Vote to
  eliminate") and explicitly point to the `payload_schema` enum as the legal
  target set. Do not restate the legal set in prose.
- Add a system-prompt clause that payload values must come from the supplied
  enum and any target outside it will be rejected.
- No cartridge rule changes. Existing legal-target enumeration tests remain
  authoritative.

Verification:

```text
cargo fmt --all -- --check
cargo check --workspace
cargo test -p elaina-core service::activity::werewolf::tests -- --test-threads=1
cargo test -p elaina-core runtime_stardust_werewolf -- --test-threads=1
```

Commit checkpoint: verify → update Result Record → commit before Slice 5.

### Slice 5: Per-Participant Persona Injection (P2)

Direction:

- Wire the existing `PromptAssembler` into the controller request path. Resolve
  a `CharacterPackage` + selected `PromptModulePackage` set + optional
  `CharacterCartridgeProfile` for each non-user participant and assemble a
  persona-bearing system prompt.
- Provide a fallback: if no package is bound for a participant, keep the
  current generic prompt so the slice is additive and cannot break existing
  setups.
- Keep persona text outside rule authority: it shapes style and reasoning tone,
  it must never grant capabilities, secrets, GOD, or legality.

Verification:

```text
cargo fmt --all -- --check
cargo check --workspace
cargo test -p elaina-core engine::activity::prompt -- --test-threads=1
cargo test -p elaina-core runtime_stardust_werewolf -- --test-threads=1
```

Real-run scenario: bind distinct persona packages to two participants and
confirm their system prompts differ and stay within each participant's
visibility scope.

Commit checkpoint: verify → update Result Record → commit before Slice 6.

### Slice 6: Frontend Controller-Run Feedback (P3)

Direction:

- During controller runs, reduce the view refresh interval and surface a
  per-participant "thinking" indicator driven by the controller status fields
  already exposed by the runtime. Surface per-seat faults (from Slice 2) with
  a per-seat retry control.
- If partial-progress fields were added to the run result protocol, consume
  them; otherwise improve the polling cadence and the visible status text only.

Verification:

```text
npm --prefix Web run build
cargo check --workspace
node scripts/check-planning-record.mjs
git diff --check
```

Real-run scenario: start a controller run and confirm the UI shows which
participant is thinking and updates within roughly one second, and that a
per-seat fault shows a per-seat retry instead of a whole-game pause banner.

Commit checkpoint: verify → update Result Record → commit before Slice 7.

### Slice 7: Closure Build, Verification, Startup Sync

Direction:

- Run the full automated gate suite and the closing real-run pass.
- Rebuild debug and release Tauri artifacts, synchronize both to the repository
  `Startup/` directory, and verify SHA-256 equality per the engineering guide.
- Append a consolidated V6.1 follow-up execution record to
  `Docs/programs/V6_ROADMAP.md` summarizing the seven delivery slices.

Verification:

```text
cargo fmt --all -- --check
cargo check --workspace
cargo test -p elaina-core -- --test-threads=1
cargo test --workspace -- --test-threads=1
npm --prefix Web run build
node scripts/check-planning-record.mjs
git diff --check
```

Real-run plan:

- Launch the exact synchronized release artifact from the repository root.
- Start a random-role standard seven-player Werewolf Activity.
- Confirm no `UNIQUE constraint` error under concurrent user + controller
  submissions, distinct persona prompts, no whole-game pause on a single bad
  reply, per-seat retry availability, Seer memory across rounds, and
  controller-run progress feedback in the UI.

Startup sync plan:

- Build debug and release Tauri artifacts after the final frontend build.
- Synchronize both exact artifacts to repository `Startup/` and confirm SHA-256
  equality with the build outputs.

Commit checkpoint: verify → update Result Record → update V6 roadmap → commit.

## Verification Plan

Static checks per slice are listed under each slice. The closing slice runs the
full workspace gate.

Runtime verification (background-silent, per engineering guide):

- **Slice 0 regression:** submit two intents with empty `action_id`
  concurrently and confirm both persist with distinct `event.id`; restart the
  engine mid-Activity and confirm the next action does not collide with a
  persisted event id; confirm a literal duplicate `action_id` still returns
  `Duplicate` without raising a database constraint error.
- Controller-fault isolation: a participant that always returns invalid output
  must not pause the whole game; other participants must continue; the faulted
  seat must expose a per-seat retry.
- Persona injection: bound distinct packages to two participants and assert the
  assembled system prompts differ and contain no other participant's secrets.
- Decision memory: assert a second Seer inspection of the same target carries
  the first inspection in the prompt context, and a Wolf's prior kill appears
  only in wolf-team-visible context.
- Deterministic replay: existing replay tests must still reproduce the same
  terminal state hash. The event `id` is not part of the canonical payload
  hash, so changing its format must not alter replay hashes; add an explicit
  test asserting this.
- Startup artifact liveness: synchronized debug and release executables each
  remain alive for the documented duration and stop cleanly.

Evidence to record per slice: command output, focused test counts, runtime
scenario observations, artifact SHA-256 values.

## Rollback / Risks

- Slice 0 changes the event `id` format from `evt_{sequence}` to
  `evt_{millis}_{seq}`. The `id` is not part of the canonical hash chain, so
  replay and state hashes are unaffected, but any code or tooling that
  pattern-matches `evt_\d+` must be checked. Audit `grep "evt_"` before merge.
- Slice 0's empty-`action_id` fallback change means legacy persisted events
  with `act_{logical_time}` ids remain valid; only new events use the new
  fallback. Confirm no migration of historical ids is required.
- Persona injection changes the system prompt shape. If a provider behaves
  worse with longer persona prompts, the no-package-bound fallback must keep
  today's behavior exactly. Verify the fallback path explicitly.
- Decision memory increases prompt size. Hard-cap the window and confirm prompt
  assembly stays inside the V6.0 prompt budget.
- Tolerant parsing must not accept structurally invalid payloads. The existing
  rejection tests are the regression guard; do not relax them.
- Per-participant fault isolation must not create a path where a required
  participant silently skips and the game softlocks. If a faulted participant
  is required to advance the phase, the Activity must still pause with a clear
  fault, never advance on a missing decision.
- Frontend polling changes must not increase backend load unreasonably; prefer
  the smallest interval that removes the perceived stall.
- If live-provider acceptance cannot be completed in the environment (the
  documented Windows GUI automation limit), record runtime-level and
  artifact-lifecycle evidence explicitly and mark visible-interaction
  acceptance as pending, not as passed.

## Result Record

Changed: Pending implementation.
Verified: Pending implementation.
Real-run result: Pending implementation.
Startup sync result: Pending implementation.
Problems encountered: Pending implementation.
Remaining risks/follow-up: Pending implementation.
Commit: Pending implementation.
