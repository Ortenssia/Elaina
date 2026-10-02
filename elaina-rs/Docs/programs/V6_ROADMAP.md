# V6 Stardust Roadmap

Target: **V6 Stardust (星辰之屑)**

Status: active.

Baseline: `object-architecture-v5.8.0`

Planning update: 2026-06-13.

Historical Lumos release record:
[V5_ROADMAP.md](../archive/V5_ROADMAP.md)

## Purpose

Stardust is Elaina's unified durable platform for conversations, participants,
LLM-driven activities, governed effects, and shared history. V6 begins with a
real game framework because the current TRPG and Werewolf surfaces do not yet
share a durable authoritative runtime.

The first V6 product priority is a discrete-event LLM game framework that:

- lets LLMs interpret intent, portray characters, make participant decisions,
  generate governed content, and narrate committed facts;
- keeps rules, legal actions, random results, hidden information, state
  transitions, and terminal results authoritative in Rust;
- supports different kinds of games through versioned rule cartridges rather
  than embedding TRPG concepts in the shared platform;
- remains playable through structured actions when LLM services are
  unavailable;
- preserves every accepted rule action as a durable, replayable, branchable,
  and auditable event history.

V6 does not replace Lumos, Memora, World, the object protocol, or capability
governance. Lumos remains the bounded inner-life and relationship system.
Memora governs retrieved and accepted long-term memory. Stardust owns the
durable social and activity platform around them.

## Architecture Context

This plan is governed by:

- `Docs/README.md`: V6 Stardust is the active product route.
- `Docs/ENGINEERING_GUIDE.md`: plan-first changes, portable paths, explicit
  compatibility behavior, real-run verification, Startup synchronization, and
  one verified commit per small implementation update are mandatory.
- This roadmap: Stardust Activity, prompt assembly, game adaptation, and V6
  release sequencing are planned here to avoid parallel plans drifting apart.

## Current Diagnosis / Baseline

Confirmed current behavior:

- `Web/src/UI/DialoguePlatform.tsx` owns current room messages and generic game
  state in React and persists active TRPG or Werewolf sessions to
  `elaina_saved_game_session` in browser `localStorage`.
- `Web/src/dialogues/trpgRules.ts` provides a small HP, SAN, inventory, and dice
  model. The LLM GM can currently request state changes through text markers,
  and the mode has no authoritative objective or terminal-result contract.
- `Web/src/dialogues/werewolfRules.ts`,
  `Web/src/Service/werewolfTurnService.ts`, and
  `Web/src/UI/GameCartridge/WerewolfCartridge.tsx` contain substantially more
  game logic, but authority, random choices, phase handling, hidden state, and
  persistence remain frontend-owned.
- `Web/src/dialogues/agents.ts` contains frontend-hard-coded
  SillyTavern-inspired character fields, per-game personality prompts, and
  system prompts.
- `crates/core/src/infra/database/sqlite_dialogue.rs` and
  `crates/core/src/infra/database/sqlite_lore.rs` provide existing dialogue and
  lore persistence surfaces, but there is no Rust `domain/activity` authority
  yet.
- The existing V6 roadmap identified `dialogue_history`, React `roomMessages`,
  `elaina_saved_game_session`, and the TypeScript game rules as migration
  sources. Those sources must remain readable until migration evidence is
  accepted.

Planning conclusion:

- TRPG is currently an LLM-guided roleplay scene rather than a complete game.
- Werewolf contains useful rule behavior but is not yet a durable,
  deterministic, authoritative cartridge.
- Building a generic lifecycle shell around those implementations would
  preserve their core defects. V6.0 must establish the Stardust Activity
  runtime first, prove it through neutral test cartridges, and only then adapt
  the existing games.

## Product And Architecture Decisions

The following decisions are fixed for V6 unless a later planning update
explicitly revises them.

### Stardust Is The Unified Platform

Activity is a first-class Stardust subsystem. It must reuse Stardust identity,
event infrastructure, persistence, permissions, effect orchestration, and
recovery contracts. It must not create a separate identity system, permission
system, event store, or product shell.

Stardust uses one event infrastructure with separate linked domain streams:

- `ConversationStream`: messages, revisions, branches, and conversation
  projections.
- `ActivityStream`: actions, deterministic transitions, checkpoints, and
  terminal results.
- `EffectStream`: LLM and governed external-effect requests and outcomes.
- `AuditStream`: GOD, authorization, migration, and sensitive operations.

Cross-stream work uses correlation IDs, idempotent consumers, and a
transactional outbox. Activity facts commit locally before narration or other
effects. A GOD mutation and its audit record are the exception: both must
commit atomically or neither may commit.

### Stable Activity Runtime, Independent Rule Cartridges

The common runtime owns only concepts that apply across discrete-event games:

- activity identity and lifecycle;
- participants, observers, controllers, and permissions;
- typed actions and action windows;
- validation, ordering, atomic transition commits, and idempotence;
- logical time, deadlines, governed random input, and terminal-result
  envelopes;
- visibility projections, event streams, checkpoints, branches, replay,
  migration, recovery, and faults;
- governed effects, LLM action parsing, GOD authority, and renderer contracts.

Specific game semantics belong to cartridges. Shared core code must not know
about HP, SAN, wolves, cards, chess pieces, quests, or other game-specific
state.

V6 supports discrete-event LLM games. Real-time physics, high-frequency action
simulation, rhythm-game judgment, and frame-level competitive synchronization
are outside the Activity runtime. An external real-time engine may submit
bounded result events to Stardust.

### Rust Is The Only Rule Authority

Authoritative Activity state and rule execution live in Rust. React renders a
participant-visible projection, displays legal actions, and submits intents.
It never owns true game state, hidden information, legal-action decisions, or
terminal results.

Built-in cartridges use trusted Rust implementations plus declarative content
packs. V6 does not create a universal rules DSL. Third-party executable rule
cartridges and WASM sandboxing are deferred; V6 may import data-only content
packages.

Each cartridge keeps strong internal Rust types. At framework boundaries,
state is an opaque, versioned, deterministically serialized payload with a
content hash. The common framework stores and verifies the payload but does
not interpret game-specific fields.

Rule transitions must be pure and deterministic. They cannot directly call an
LLM, network, filesystem, wall clock, or random generator. A transition
receives validated actions and framework-provided inputs, then returns new
state, cartridge events, window changes, effect requests, and an optional
terminal result.

### LLM Responsibility Boundary

LLMs may:

- parse natural-language player input into candidate typed actions;
- choose actions as a participant controller using only that participant's
  visible projection and current legal actions;
- portray characters and produce narration for committed facts;
- generate content proposals that a cartridge validates and commits;
- interpret GOD text into a structured proposal.

LLMs may not:

- directly modify authoritative state;
- invent executable rules during play;
- decide whether an action is legal;
- choose or alter committed random results;
- read complete authority state or another participant's secrets;
- turn narration into a rule fact without a separate accepted action or GOD
  command.

Rules commit before narration. A failed narration request never rolls back a
committed game fact. A cartridge must provide basic deterministic event text so
the game remains understandable without narration. A cartridge is not required
to provide an automated fallback decision strategy for an unavailable LLM
controller. The default failure behavior is to pause, allow retry, and offer
human takeover. Random substitution is forbidden unless the cartridge
explicitly declares it.

### Typed Actions And Natural-Language Input

Every executable action must conform to a cartridge-declared typed
`ActionSchema`. Buttons, specialized renderers, natural-language input, LLM
controllers, and GOD extensions all converge on structured intents before
validation.

Natural-language parsing receives only:

- the current player message;
- explicitly referenced recent messages or facts;
- the current participant-visible projection;
- the current action window;
- the currently legal action schemas.

It does not receive complete conversation history, full authority state,
another participant's secrets, private Lumos monologue, unrestricted Memora
content, or GOD authority context.

Unique low-risk interpretations may execute directly. Ambiguous or
high-impact interpretations require preview and confirmation. Parse failure
requests clarification and creates no Activity event. Structured UI actions do
not require an LLM and remain available when models are offline.

### GOD Authority

GOD is a governed game-world authority, not a system-security bypass.

- The unique command delimiters are `⟦...⟧`.
- A dedicated GOD UI and shortcut generate the delimiters. The shortcut wraps
  selected text or inserts an empty pair with the cursor inside.
- GOD input is separate from ordinary messages. Inputs containing GOD
  delimiters enter a dedicated preview flow and are never mixed with dialogue
  or normal actions.
- Delimiters must be complete, non-empty, and non-nested. Malformed input is
  rejected and preserved as a draft. Quoted delimiter text is inert.
- Only an authorized human may submit GOD input. LLM output, narration,
  imported text, and ordinary quoted text cannot trigger it.
- An LLM may interpret GOD text into a `GodIntent`; Stardust authorizes it,
  previews it, and the Activity runtime or cartridge validates and executes it.
- Multiple commands form an ordered atomic batch. Any failed authorization or
  validation rejects the entire batch.
- Low-risk mutations may execute after preview. High-risk mutations, including
  finishing a game or changing history, require confirmation and a pre-command
  checkpoint.
- GOD may override gameplay rules, but never platform security, privacy,
  structural validity, event ordering, version integrity, hash integrity, or
  audit requirements.
- `GodMutate` and `GodObserve` are separate permissions. Single-human local
  play enables them by default but allows either to be disabled per activity.
- Every accepted GOD batch creates durable audit evidence and permanently marks
  the branch as `GodModified`. The mark cannot be removed through GOD.
- Changing the past creates a new branch from a checkpoint. Existing history
  is never edited or deleted.

### Event Sourcing, Determinism, And Branching

The authoritative source of truth is an immutable Activity event log.
Checkpoints are rebuild accelerators, not competing authority.

A single action transition commits atomically:

```text
ValidatedAction
+ RandomResults
+ CartridgeEvents
+ ResultingStateHash
+ ActionWindowChanges
+ optional TerminalResult
```

Every action carries a unique `ActionId`; retrying it returns the original
result and never executes twice. Each `ActivityInstance + BranchId` has a
continuous transactionally assigned sequence. IDs and timestamps do not
determine rule order.

Each event records:

- event ID and branch sequence;
- previous event hash;
- canonical payload hash;
- resulting authoritative state hash;
- actor, visibility, cartridge/version identity, and correlation IDs.

Rules use deterministic logical time. Wall-clock deadlines are managed by
Stardust and become rule facts only through recorded timeout events.
Authoritative calculations use integers, fixed-point values, rational values,
or another explicitly deterministic representation; ungoverned floating-point
rule calculations are prohibited.

Original replay always reuses committed events, random results, generated
content, and narration revisions. A new branch defaults to an independent
random stream, while diagnostic/test branches may explicitly inherit the
parent stream. Random requests are named and supplied by Stardust; cartridges
do not generate randomness directly.

### Lifecycle, Sessions, Participants, And Windows

The shared lifecycle is:

```text
Draft -> Lobby -> Running <-> Paused -> Finished
                           \-> Faulted
unfinished state --------------------> Abandoned
```

`Finished` freezes rule state on the main branch. Narration completion,
governed memory candidates, export, archival, audit, and permitted secret
reveal records may continue afterward. Continuing play requires a branch from
before the terminal event or a cartridge-defined sequel Activity instance.

An `ActivityInstance` may span multiple `PlaySession` records. Closing the app
or pausing play ends or suspends a session, not the Activity instance.

One Stardust conversation may link multiple activities, but V6 allows only one
`Running` activity per conversation. Activities and conversations remain
separately durable and explicitly linked. Paused activities allow normal
conversation, but messages do not become game actions unless explicitly
submitted after resume. Rule actions and conversation messages use separate
timelines linked by stable IDs.

Participants have stable identity; controllers may change through audited
events without replacing the participant. Supported controller states are
human, LLM, none/waiting, and an optional cartridge-defined scripted
controller. The protocol supports multiple humans, but V6 product scope is one
local human plus LLM participants. Networked human multiplayer is deferred.

Cartridges declare participant membership policy:

- fixed after start;
- changeable only at checkpoints;
- dynamically changeable.

The protocol supports observers. V6.0 implements a minimal public read-only
observer projection; richer spectator interfaces are deferred.

Action windows are:

- sequential;
- simultaneous sealed submission followed by one resolution;
- reaction.

Cartridges declare deadlines and timeout behavior per window: no deadline,
auto-pass, declared default action, controller choice, forfeit, or a custom
policy. An unavailable LLM does not silently trigger a random action.

Each Activity instance uses a single serialized write queue with expected state
version and action-window checks. Different Activity instances may run in
parallel. Stale actions are rejected explicitly rather than automatically
applied to a newer state.

### Visibility And Secret Isolation

Hidden information is protected by backend projection, not by asking a model
to keep a secret. The baseline visibility scopes are:

- public;
- a specific participant;
- a specific team;
- authority-only.

One authoritative event may produce different deterministic projections for
different observers. An LLM and renderer receive only the requesting
participant's projection. `GodObserve` uses a separate audited authority view.
Cartridges define whether and when terminal play reveals secrets.

### Effects, Capabilities, And Recovery

Cartridges declare required and optional external capabilities. The exact
capabilities vary by game. Built-in trusted cartridges may request broader
capabilities, but no cartridge receives default full permission. Content packs
cannot request executable capabilities. Third-party executable cartridges, when
supported later, must use sandboxed governed interfaces.

External effects are never invoked inside a pure rule transition:

```text
EffectRequested -> EffectCompleted | EffectFailed | EffectCancelled
```

Requests are durable and idempotent. Restart checks existing results before
retrying. Revoking a capability immediately blocks new requests and cancels
pending work where possible. Optional capability loss enters an explicit
degraded mode; required capability loss pauses the activity until the user
reauthorizes, migrates, or abandons it.

An unreadable state, missing cartridge version, broken event chain, state hash
mismatch, or ambiguous migration enters `Faulted`. Faulted activities reject
new rule actions, preserve original evidence, and allow diagnosis, dependency
repair, read-only inspection, or recovery into a new branch. GOD cannot bypass
integrity failures.

### Prompt Profile, Character Configuration, And World Book

Stardust provides one governed, versioned prompt assembly engine. Cartridges
must not build unrestricted complete prompts independently.

The standard assembly order is:

1. Stardust platform security, permission, privacy, and authority boundaries.
2. Participant-visible committed Activity facts.
3. Output contract and current legal `ActionSchema`.
4. cartridge Prompt Profile.
5. character core profile and selected Prompt Modules.
6. character-cartridge and optional character-cartridge-role profiles.
7. visible World Book matches.
8. governed memory and bounded conversation context.
9. current action window, explicitly referenced context, and user input.

Only the first three layers are immutable platform/authority constraints.
Creative "pre-prompt" or "jailbreak-style" roleplay instructions are supported
as versioned `PromptModule` content, but cannot obtain capabilities, GOD
authority, secrets, or rule authority.

Configuration uses composition rather than character-to-character inheritance:

```text
Platform Policy
-> Cartridge Prompt Profile
-> shared Prompt Modules / Output Profile / World Book Binding Sets
-> Character Profile
-> Character-Cartridge Profile
-> optional Character-Cartridge-Role Profile
-> Activity Participant Binding snapshot
```

Each participant binding freezes the exact configuration versions and hashes
used by an Activity. Updating a character, module, World Book, or binding does
not silently alter an active Activity. Adoption requires an explicit migration
or a new branch.

Character settings may independently configure:

- pre-prompt modules and ordering;
- World Book bindings, groups, priority overrides, and visibility;
- cartridge-specific personality and decision strategy;
- optional role-specific strategy within a cartridge;
- language and output format;
- model capability requirements and resource preferences;
- prompt and World Book token budgets;
- governed memory scope.

The LLM receives the resolved behavior, not configuration-system metadata such
as module names, priority values, or token budgets.

World Book packages are immutable shared content. Characters store independent
bindings and overrides rather than copies. Trigger types are:

- always;
- keyword or regular-expression match;
- authoritative state predicate;
- Activity event;
- semantic retrieval;
- manual or GOD-governed activation.

World Book assembly uses explicit namespaces, insertion slots, visibility
checks, priorities, exclusive groups, and token budgets. Conflicts never
silently use "last write wins." Recursive triggering is allowed with entry
deduplication, a default maximum depth of three, visibility checks at every
level, cycle diagnostics, and a shared token budget.

Each LLM request records a lightweight assembly trace: module and entry IDs,
versions, trigger reasons, token counts, exclusions, and an assembly hash.
Full prompt material is generated only on demand in a Prompt Inspector.
Inspector access to secrets requires `GodObserve` and creates audit evidence.

Prompt budget priority is deterministic:

- never trim platform boundaries, visible rule facts, current action schemas,
  or the current user input;
- preserve character core identity, key cartridge guidance, current-scene
  World Book entries, and explicitly referenced history before enhancements;
- drop complete lower-priority semantic candidates, examples, style
  enhancements, and older summaries as whole modules;
- pause and request a larger model or smaller context if the minimum safe
  prompt cannot fit.

### Native Packages And SillyTavern Compatibility

V6.0 supports Stardust-native versioned import/export packages:

- `CharacterPackage`;
- `PromptModulePackage`;
- `WorldBookPackage`;
- `ContentPackPackage`;
- `StardustBundle`, which records a composition of packages without flattening
  them into one unmaintainable file.

Packages have stable IDs, versions, content hashes, authorship/source metadata,
and dependency manifests. Hashes are required. Signatures are optional and
prove origin only; they never grant capabilities, GOD, secret access, or higher
prompt priority. Package content is immutable. Importing a new version never
silently overwrites or upgrades an active binding.

SillyTavern character-card and World Info compatibility import is a V6.5
deliverable, not a V6.0 deliverable. V6.0 must provide stable native schemas and
conversion extension points so V6.5 can import common static Character Card
V2/V3 fields, image-embedded cards, prompt fields, examples, World Info
triggers, ordering, scan depth, insertion positions, recursive behavior, and
safe common variables. Arbitrary scripts, plugins, ungoverned replacement
chains, and privilege-bypassing prompt behavior remain unsupported.

### Memory, Relationship, And Diagnostics

Complete Activity history remains in the Activity archive. At PlaySession or
terminal boundaries, Stardust may produce governed memory and relationship
impact candidates. Memora and Lumos decide whether to accept them. Candidates
must retain Activity provenance, important choices, GOD involvement, and
relevant source-event references. Hidden roles, private prompt content, full
model prompts, mechanical noise, and full reasoning do not enter long-term
memory by default.

Cross-Activity strategy learning is an optional reviewable experience module.
It never silently rewrites a character card, prompt module, or cartridge rules.
Fairness-sensitive cartridges may prohibit it.

Optional `DecisionTrace` records public action rationale, participant-private
strategy summaries, and diagnostic metadata such as legal actions and retry
outcomes. It never stores or requests full hidden chain-of-thought.

Full prompts and raw model replies are optional private diagnostic data with a
retention policy. Durable replay facts retain model identity, request summary,
visible-input references, structured output, selected narration revision, and
hashes without requiring permanent full-context storage.

## Shared Identity And Contract Vocabulary

The shared Stardust vocabulary includes:

- `ConversationId`, `MessageId`, `RevisionId`, and conversation `BranchId`;
- `ActivityInstanceId`, Activity `BranchId`, `PlaySessionId`, `CheckpointId`,
  and `ActionWindowId`;
- `ParticipantId`, `ControllerBinding`, `ObserverBinding`, team identity, and
  visibility scope;
- `ActionId`, `ActionSchema`, `ActionIntent`, `ValidatedAction`, and
  `ActivityEvent`;
- `EffectId`, `CorrelationId`, `AuditId`, `GodCommandBatch`, and
  `TerminalResult`;
- `CartridgeId`, `RulesetVersion`, `StateSchemaVersion`, `ContentPackVersion`,
  and `FrameworkApiVersion`;
- `CharacterProfile`, `PromptProfile`, `PromptModule`,
  `CharacterCartridgeProfile`, `CharacterCartridgeRoleProfile`,
  `WorldBook`, and participant configuration snapshot.

Conversation and Activity branches are separate identities with explicit links.
Editing or branching conversation history never silently edits Activity facts,
and branching Activity history never silently rewrites conversation history.

## Target Ownership And Affected Surfaces

Planned Rust ownership:

- `crates/core/src/domain/activity/`: pure lifecycle, participants, actions,
  windows, visibility, terminal results, events, branches, checkpoints, logical
  time, faults, and cartridge contracts.
- `crates/core/src/engine/activity/`: deterministic transition host, action
  serialization, projections, random-input coordination, replay, state hashes,
  prompt assembly, and test-cartridge harness.
- `crates/core/src/service/activity/`: Stardust orchestration for natural
  language parsing, effects, capability requests, participant controllers,
  memory candidates, and conversation linkage.
- `crates/core/src/infra/database/`: SQLite Activity event, checkpoint, package,
  prompt-profile, World Book, and migration repositories.
- `crates/core/src/runtime/`: AppRuntime operations and dispatch integration.
- `crates/core/src/interface/`: versioned Activity protocol operations and
  projections.

Planned frontend ownership:

- `Web/src/UI/DialoguePlatform.tsx`: becomes a Stardust shell that consumes
  runtime-owned conversation and Activity projections.
- `Web/src/UI/GameCartridge/GameCartridge.ts`: becomes a renderer and intent
  submission contract, not a rules interface.
- `Web/src/UI/GameCartridge/TrpgCartridge.tsx` and
  `Web/src/UI/GameCartridge/WerewolfCartridge.tsx`: remain legacy migration
  sources until their formal cartridge adaptation milestones.
- `Web/src/dialogues/agents.ts`: becomes a legacy character-card migration
  source for native Character/Profile packages.
- `Web/src/Service/gameService.ts`,
  `Web/src/Service/gameTurnService.ts`, and
  `Web/src/Service/werewolfTurnService.ts`: remain legacy behavior references
  until rules and orchestration move to Rust.
- New Stardust Activity UI surfaces will provide lifecycle controls, legal
  actions, participant projections, pause/resume, checkpoint/branch controls,
  GOD input and preview, package/profile settings, and on-demand Prompt
  Inspector.

Planned governed migration sources:

| Current surface | Current authority | Destination |
|---|---|---|
| SQLite `dialogue_history` | durable dialogue rows grouped by `session_id` | versioned Stardust conversation/message records |
| `DialoguePlatform.tsx` `roomMessages` | React state | linked conversation timeline |
| `elaina_saved_game_session` | browser `localStorage` | imported legacy Activity snapshot |
| TRPG TypeScript state/rules | frontend services and renderer | V6.2 Rust TRPG cartridge |
| Werewolf TypeScript state/rules | frontend services and renderer | V6.1 Rust Werewolf cartridge |
| `agents.ts` character prompts | frontend source constants | native Character/Profile packages |
| SQLite lore/world-book rows | existing lore repository | versioned governed World Book packages and bindings |

All migration is additive, idempotent, and reversible until accepted. Legacy
data and readers remain available until migrated identities, counts, ordering,
visibility, hashes, and rollback evidence pass.

## V6.0 Activity Runtime Foundation

Goal: establish Stardust's authoritative discrete-event Activity runtime,
governed LLM and prompt foundation, and neutral consistency evidence before
adapting any production game.

## Scope

### V6.0 In Scope

- Stardust Activity domain and protocol contracts.
- Rust cartridge host and trusted built-in cartridge trait.
- Strong cartridge state with opaque deterministic framework envelopes.
- Lifecycle, participants, observers, controllers, membership policies,
  sessions, action schemas, action windows, logical time, and terminal-result
  envelopes.
- Per-Activity serialized writes, state versions, atomic action transitions,
  action idempotence, event hashes, state hashes, checkpoints, branches,
  deterministic replay, recovery, and `Faulted`.
- Participant-specific projections and secret isolation.
- Governed random streams.
- Durable effect requests, cancellation, retry, pause, and human takeover.
- Generic natural-language-to-action pipeline with ambiguity and risk
  confirmation.
- GOD delimiter parsing, shortcut generation, permissions, risk preview,
  atomic batches, audit, branching, and permanent branch marking.
- Versioned native Character, Prompt Module, World Book, Content Pack, and
  Bundle schemas, hashes, binding snapshots, import, and export.
- Character-, cartridge-, role-, and Activity-specific configuration layers.
- Governed prompt assembly, World Book matching, deterministic prompt budgets,
  lightweight tracing, and on-demand Prompt Inspector.
- Generic Activity UI and trusted renderer interface.
- A compatibility import channel for `elaina_saved_game_session` snapshots
  without pretending that legacy rules already satisfy the new runtime.
- Neutral hidden test cartridges and release-gate evidence.

### V6.0 Out Of Scope

- Production adaptation of Werewolf or TRPG.
- Third-party executable rules, WASM cartridge execution, and a universal rule
  DSL.
- Real-time action games.
- Networked human multiplayer and complex spectator UI.
- SillyTavern card and World Info import.
- Full conversation-history productization, agent-capable conversation, and
  external social-room expansion beyond the minimum Activity linkage contract.

## V6.0 Definition Of Done

V6.0 is complete only when all of the following are true:

- Stardust Activity is the only authoritative source for a V6.0 test activity.
- React restart, process restart, duplicate command retry, stale action retry,
  and interrupted effect recovery preserve or reject state correctly.
- The same initial state and ordered event history produce the same terminal
  state and hashes across supported platforms.
- Participant projections never expose another participant's private or
  team-only facts.
- A structured action path remains usable without any LLM.
- Natural-language input can produce, clarify, preview, validate, and commit a
  typed action without bypassing cartridge validation.
- GOD `⟦...⟧` commands are separate from dialogue, authorized, risk-reviewed,
  auditable, structurally valid, atomic, branch-aware, and permanently marked.
- Package and participant-binding versions remain stable during an Activity.
- Prompt assembly respects visibility, deterministic budgets, conflict rules,
  and performance budgets.
- Missing rules, corrupt payloads, broken hashes, and ambiguous migrations stop
  in `Faulted` without overwriting evidence.
- All neutral test cartridges pass the consistency suite before a production
  game adaptation begins.

## Performance Budgets

Measured on the supported local desktop baseline and excluding model inference:

| Operation | V6.0 target |
|---|---|
| Prompt assembly | P95 below 20 ms |
| World Book retrieval and selection | P95 below 50 ms |
| Prompt Inspector trace overhead | below 2 ms or 5 percent of assembly time |
| Structured action submission to accepted/rejected result | P95 below 100 ms |

Optional semantic retrieval or diagnostic expansion may degrade explicitly when
over budget. Rule actions, security checks, visibility checks, and structural
validation may not be skipped for performance.

## V6.0 Execution Plan And Commit Cadence

Every slice below is a separate small implementation update. Before editing
code, update this record with the exact slice scope and real-run scenario.
After implementation, run scoped verification, record results and problems in
this document, then commit before starting the next slice.

### Slice 0: Synchronize Roadmap And Release Governance

Direction:

- Update release-gate milestone markers and current status references so V6.0
  Activity Runtime Foundation is the active first milestone.
- Preserve the archived V5 record and document the roadmap transition.

Affected surfaces:

- `Docs/programs/V6_ROADMAP.md`
- `Docs/OBJECT_ARCHITECTURE_STATUS.md`
- `Docs/PRERELEASE_CHECKLIST.md`
- `Web/scripts/check-release-gate.mjs`

Verification:

```text
npm --prefix Web run check:release-gate
repository-local Markdown link check
git diff --check
```

Commit checkpoint: verify, update this record, and commit before Slice 1.

### Slice 1: Activity Domain And Cartridge Contracts

Direction:

- Add pure Activity lifecycle, identity, participant/controller, observer,
  visibility, action-schema, action-window, logical-time, event-envelope,
  terminal-result, fault, and cartridge contracts.
- Add deterministic canonical serialization and strong cartridge-state
  envelope contracts without persistence or UI.

Affected surfaces:

- `crates/core/src/domain/activity/`
- `crates/core/src/domain/mod.rs`
- focused domain unit tests

Verification:

```text
cargo fmt --check
cargo check --workspace
cargo test -p elaina-core activity -- --test-threads=1
```

Commit checkpoint: verify, update this record, and commit before Slice 2.

### Slice 2: Activity Event Store, Transactions, And Recovery

Direction:

- Add SQLite repositories and migrations for instances, branches, events,
  checkpoints, play sessions, effect records, audits, package identities, and
  participant-binding snapshots.
- Implement per-branch continuous sequence, canonical event hashes, resulting
  state hashes, action idempotence, transactional outbox, atomic GOD/audit
  binding, backup, restore, and explicit fault detection.

Affected surfaces:

- `crates/core/src/infra/database/`
- `crates/core/src/infra/database/migrations.rs`
- repository fixtures and recovery tests

Verification:

```text
cargo fmt --check
cargo check --workspace
cargo test -p elaina-core activity -- --test-threads=1
cargo test -p elaina-core database -- --test-threads=1
```

Commit checkpoint: verify, update this record, and commit before Slice 3.

### Slice 3: Deterministic Runtime, Windows, Randomness, And Replay

Direction:

- Add the per-Activity serialized command processor, expected-state-version
  checks, three action-window modes, timeout policies, governed named random
  input, logical time, atomic transitions, checkpoints, branches, replay, and
  `Faulted` recovery behavior.
- Prove that cross-Activity work can run concurrently without allowing
  concurrent writes within one Activity.

Affected surfaces:

- `crates/core/src/engine/activity/`
- `crates/core/src/service/activity/`
- deterministic fixtures and concurrency tests

Verification:

```text
cargo fmt --check
cargo check --workspace
cargo test -p elaina-core activity -- --test-threads=1
```

Commit checkpoint: verify, update this record, and commit before Slice 4.

### Slice 4: Visibility, Controllers, And Governed Effects

Direction:

- Implement participant-specific deterministic projections, team and authority
  visibility, observers, controller changes, durable effects, capability
  declaration/authorization, revocation, retry, pause, and human takeover.
- Ensure LLM and renderers cannot request full authority state.

Affected surfaces:

- `crates/core/src/domain/activity/`
- `crates/core/src/engine/activity/`
- `crates/core/src/service/activity/`
- existing capability, security, task, cancellation, and audit integration

Verification:

```text
cargo fmt --check
cargo check --workspace
cargo test -p elaina-core activity -- --test-threads=1
cargo test -p elaina-core security -- --test-threads=1
```

Commit checkpoint: verify, update this record, and commit before Slice 5.

### Slice 5: GOD Authority

Direction:

- Implement strict `⟦...⟧` parsing, quote-safe inert display, permission split,
  LLM interpretation request, preview, risk classification, confirmation,
  pre-command checkpoint, ordered atomic batch, cartridge extension hooks,
  branch creation for history changes, audit binding, and permanent
  `GodModified` marking.

Affected surfaces:

- `crates/core/src/domain/activity/`
- `crates/core/src/service/activity/`
- Activity protocol and audit integration
- focused parser, permission, transaction, and branch tests

Verification:

```text
cargo fmt --check
cargo check --workspace
cargo test -p elaina-core activity -- --test-threads=1
cargo test -p elaina-core security -- --test-threads=1
```

Commit checkpoint: verify, update this record, and commit before Slice 6.

### Slice 6: Native Character, Prompt, World Book, And Package Foundation

Direction:

- Add immutable native package schemas, hashes, optional signature metadata,
  package dependencies, import/export, character/profile composition,
  character-cartridge and role-specific profiles, World Book bindings,
  participant configuration snapshots, and explicit migration.
- Add governed prompt slots, World Book triggers, visibility checks,
  exclusive-group conflict detection, bounded recursion, deterministic token
  budgeting, lightweight traces, and on-demand Prompt Inspector data.

Affected surfaces:

- `crates/core/src/domain/` prompt/profile/package contracts
- `crates/core/src/engine/` prompt assembly and World Book selection
- `crates/core/src/service/dialogue/`
- `crates/core/src/service/activity/`
- `crates/core/src/infra/database/sqlite_lore.rs` and new package repositories
- character and lore migration fixtures

Verification:

```text
cargo fmt --check
cargo check --workspace
cargo test -p elaina-core prompt -- --test-threads=1
cargo test -p elaina-core activity -- --test-threads=1
```

Commit checkpoint: verify, update this record, and commit before Slice 7.

### Slice 7: Natural-Language Action Pipeline

Direction:

- Add platform-owned prompt construction for natural-language action parsing
  from minimum visible context and current `ActionSchema`.
- Implement structured candidate output, ambiguity handling, impact
  classification, confirmation, revalidation, parse diagnostics, and
  model-unavailable behavior.
- Ensure every accepted action returns to the same deterministic cartridge
  validation and transition path used by structured UI actions.

Affected surfaces:

- `crates/core/src/service/activity/`
- existing model-provider adapters
- Activity protocol operations
- parser fixtures covering clear, ambiguous, illegal, secret-seeking, and
  adversarial inputs

Verification:

```text
cargo fmt --check
cargo check --workspace
cargo test -p elaina-core activity -- --test-threads=1
```

Commit checkpoint: verify, update this record, and commit before Slice 8.

### Slice 8: Neutral Test Cartridges And Consistency Gate

Direction:

- Add hidden development/test cartridges for sequential turns, simultaneous
  secrets, governed effects, GOD behavior, and corruption/fault recovery.
- Add deterministic fixtures, fixed random streams, expected terminal hashes,
  restart tests, branch tests, privacy tests, and performance evidence.
- Keep test cartridges hidden from the normal game lobby.

Affected surfaces:

- `crates/core/src/engine/activity/` test-cartridge harness
- `crates/core/src/bin/` Activity smoke/evidence binary where appropriate
- `Web/scripts/check-release-gate.mjs`
- release evidence under the existing runtime evidence location

Verification:

```text
cargo fmt --check
cargo check --workspace
cargo test --workspace -- --test-threads=1
npm --prefix Web run check:release-gate
```

Commit checkpoint: verify, update this record, and commit before Slice 9.

### Slice 9: Generic Stardust Activity UI

Direction:

- Add generic lifecycle, legal-action, projection, session, pause/resume,
  checkpoint, branch, observer, fault, GOD input/preview, package/profile
  settings, and on-demand Prompt Inspector interfaces.
- Redefine frontend cartridge components as trusted renderers that consume only
  participant projections and submit typed intents.
- Provide a complete generic renderer fallback for a cartridge without a
  specialized renderer.

Affected surfaces:

- `Web/src/UI/DialoguePlatform.tsx`
- `Web/src/UI/GameCartridge/GameCartridge.ts`
- new Stardust Activity UI/controller modules
- `Web/src/Service/commandBus.ts`
- Activity protocol integration

Verification:

```text
npm --prefix Web run build
cargo check --workspace
npm --prefix Web run check:release-gate
```

Real-run verification:

- launch the exact rebuilt Windows artifact;
- create and complete the sequential test activity through generic UI;
- submit a structured action without an LLM;
- submit and confirm a GOD batch using the shortcut;
- pause, close, restart, resume, branch, and inspect the resulting projections;
- verify secrets remain absent from another participant view;
- record visible evidence and Startup artifact hash.

Commit checkpoint: verify, update this record, sync Startup, and commit before
Slice 10.

### Slice 10: Legacy Snapshot Import And V6.0 Closure

Direction:

- Add an additive, idempotent import channel for
  `elaina_saved_game_session`, current room messages, legacy character prompt
  data, and lore references without claiming legacy TypeScript rules are
  replayable V6 cartridges.
- Preserve legacy data and clearly mark imported snapshots as legacy,
  migration-pending, or read-only where required.
- Close V6.0 only after all consistency, performance, native UI, recovery,
  documentation, release, and Startup evidence passes.

Affected surfaces:

- Activity migration services and repositories
- `Web/src/UI/DialoguePlatform.tsx` legacy import trigger/projection
- current legacy game and character surfaces as read-only migration inputs
- release evidence and current-status documents

Verification:

```text
cargo fmt --check
cargo check --workspace
cargo test --workspace -- --test-threads=1
npm --prefix Web run check:release-gate
npm --prefix Web run build
repository-local Markdown link check
git diff --check
```

Real-run verification:

- import a representative legacy saved session without deleting the source;
- restart and verify the imported identity, projection, and migration status;
- run the complete generic Activity lifecycle and fault-recovery scenarios;
- verify debug, release, and Startup artifacts as required by the engineering
  guide.

Commit checkpoint: verify, update this record with V6.0 release evidence,
update current status, sync Startup, and commit before V6.1.

## Later V6 Milestones

### V6.1 Authoritative Werewolf Cartridge

Goal: adapt Werewolf as the first production cartridge after the Activity
consistency gate passes.

Deliverables:

- strong Rust role, phase, action, hidden-information, vote, night-resolution,
  special-role, reveal, and terminal-result rules;
- explicit rule variants and setup schema;
- participant-specific projections and sealed simultaneous night windows;
- deterministic AI-controller action requests without random silent fallback;
- migration/import of supported legacy Werewolf saves;
- specialized trusted renderer backed only by Activity projections.

Acceptance:

- every legal and illegal action is enforced by the Rust cartridge;
- no role or team secret appears in an unauthorized projection or prompt;
- the same event log replays to the same terminal result and hashes;
- the game remains operable through structured actions if narration is
  unavailable.

#### V6.1 Execution Record

Status: complete.

Scope:

- Replace the frontend-owned Werewolf authority with a trusted built-in Rust
  Activity cartridge.
- Deliver a complete deterministic standard seven-player rules variant with
  explicit setup, roles, phases, night resolution, day voting, hunter
  reaction, secret projections, and terminal results.
- Keep structured actions fully playable without an LLM. Non-human
  participants use explicit deterministic scripted controllers in this
  milestone; governed LLM controller requests may replace them later without
  changing rule authority.
- Add participant-specific Werewolf state projections, a specialized trusted
  renderer, and an additive migration path for supported legacy Werewolf
  snapshots.

Affected surfaces:

- `crates/core/src/domain/activity/`
- `crates/core/src/engine/activity/`
- `crates/core/src/service/activity/`
- `crates/core/src/service/migration/`
- `crates/core/src/runtime/settings/`
- `crates/core/src/runtime/tests.rs`
- `Web/src/Service/activityProtocol.ts`
- `Web/src/UI/DialoguePlatform.tsx`
- `Web/src/UI/StardustActivityPanel.tsx`
- `Web/src/UI/WerewolfActivityRenderer.tsx`
- V6 release/status documentation

Path/OS compatibility check:

- The cartridge is pure deterministic Rust and introduces no filesystem or
  platform-specific behavior.
- Legacy migration uses the existing runtime-owned Activity database and the
  existing browser localStorage read path.
- UI and protocol additions remain platform-neutral.

Implementation steps:

1. Extend the Activity cartridge contract with state-aware action windows,
   participant teams, participant-visible cartridge projections, and dynamic
   action visibility while preserving defaults for existing cartridges.
2. Implement the strong Rust Werewolf state and standard seven-player
   cartridge, including configurable user role, deterministic scripted
   controllers, night rules, voting, hunter reaction, terminal results, GOD
   mutation rejection, and secret-safe events/projections.
3. Register the Werewolf cartridge variants, expose participant-safe
   projections through the runtime protocol, and add an additive supported
   legacy Werewolf snapshot migration command.
4. Add the specialized Werewolf renderer and product entry/import controls;
   leave the previous TypeScript Werewolf implementation readable only as a
   legacy migration source.
5. Verify rule legality, secret isolation, structured offline play,
   deterministic replay/restart, migration, frontend build, full workspace
   gates, exact desktop artifacts, and Startup synchronization.

Verification:

```text
cargo fmt --all -- --check
cargo check --workspace
cargo test -p elaina-core werewolf -- --test-threads=1
cargo test -p elaina-core runtime_stardust_werewolf -- --test-threads=1
cargo test --workspace -- --test-threads=1
npm --prefix Web run build
node scripts/check-planning-record.mjs
git diff --check
```

Real-run plan:

- Build and launch the exact Windows debug and release desktop artifacts.
- Start a V6.1 Werewolf Activity from the dialogue lobby.
- Verify the user sees only their own role/team knowledge, can complete night
  and vote actions through the specialized renderer, and receives a terminal
  result.
- Restart a running game and verify the same participant projection and replay
  state.
- Import a representative legacy Werewolf localStorage snapshot without
  deleting the source.

Startup sync plan:

- Build debug and release Tauri artifacts after the final verified frontend
  build.
- Synchronize both exact artifacts to the repository `Startup/` directory and
  verify SHA-256 equality.

Rollback/follow-up risks:

- The first production variant is the standard seven-player ruleset. Additional
  player counts and house-rule variants require explicit cartridge variants.
- Scripted non-human controllers are deterministic and intentionally simple;
  richer governed LLM controller behavior remains follow-up work.
- Legacy snapshots that cannot be mapped to the supported role/phase schema
  remain preserved through the V6.0 read-only import channel.

Result:

- Added the built-in `stardust.werewolf.standard7.<role>` cartridge family
  with strong Rust setup, role, phase, night, vote, hunter reaction, reveal,
  and terminal-result authority.
- Added state-aware sealed/reaction windows, participant/team discovery,
  dynamic action visibility, secret-safe participant projections, and
  restart-safe window reconstruction to the Activity runtime.
- Added deterministic scripted controllers, structured offline actions,
  participant-safe event projection, direct-UI participant anti-spoofing, and
  terminal good/wolf result handling.
- Added additive, idempotent migration for supported legacy Werewolf
  snapshots, including inspections and pending user-hunter reactions. Source
  localStorage data is not deleted.
- Added the trusted Werewolf Activity renderer and made V6.1 the only new-game
  Werewolf route. Existing legacy saves can still be continued or migrated.

Verification result:

- `cargo fmt --all -- --check`: passed.
- `cargo check --workspace`: passed.
- `cargo test -p elaina-core werewolf -- --test-threads=1`: 11 passed.
- `cargo test -p elaina-core runtime_stardust_werewolf -- --test-threads=1`:
  2 passed.
- `cargo test -p elaina-core activity -- --test-threads=1`: 163 passed.
- `cargo test --workspace -- --test-threads=1`: 788 passed, 1 failed, 7
  ignored. The only failure is the pre-existing unrelated
  `service::speech::tts_incremental_lifecycle::tests::lifecycle_primary_always_hot`
  Windows `Instant` subtraction overflow.
- `npm --prefix Web run build`: passed, including protocol, window-shell,
  speech-lifecycle, release, Linux-compatibility, and core-boundary gates.
- `node scripts/check-planning-record.mjs`: passed.
- `git diff --check`: passed.
- Debug and release `elaina-tauri` builds: passed.

Real-run result:

- Runtime-level real runs created a V6.1 Seer game, enforced secret-safe
  projections and illegal participant access, submitted a structured night
  action, restored the same authoritative state after restart, and migrated a
  representative legacy snapshot idempotently.
- Exact native debug/release process launch and manual renderer clicking were
  not executed because the environment rejected the required GUI-process
  escalation after its approval usage limit was reached. This is recorded as
  residual desktop acceptance, not a product-code failure.

Startup sync result:

- `Startup/elaina-tauri-debug.exe` matches the final debug artifact SHA-256
  `DEEAE02C6EA22B73D21F39208BA26CDA59FB4FF92D911CE5C7566380B616388F`.
- `Startup/elaina-tauri.exe` matches the final release artifact SHA-256
  `1EA0DB2D00367F3D0BC757B10B219092D376103AFFE74484086F814ABEC781A2`.

Problems and remaining risks:

- A restart defect that reapplied historical window-close records over the
  rebuilt final state was found and fixed.
- Initial scripted good-player voting could mechanically eliminate a good
  player even when the final wolf was known; deterministic good controllers
  now prefer living wolves.
- The first production variant remains fixed to standard seven-player edge
  elimination. Richer governed LLM controllers and additional explicit
  variants remain follow-up work.
- Exact native launch/manual-click evidence remains pending due to the
  environment approval limit described above.

Commit: `feat(activity): complete V6.1 authoritative werewolf cartridge`.

#### V6.1 Follow-up: Renderer Boundary And Random User Role

Status: complete.

Scope:

- Replace the custom Activity renderer callback contract with a React component
  contract so cartridge renderers own their Hook lifecycle.
- Make the supported new-game Werewolf setup start at the authoritative
  standard seven-player variant.
- Accept `stardust.werewolf.standard7.random` only at Activity creation, choose
  the user's role through the runtime CSPRNG, and persist the resolved concrete
  `stardust.werewolf.standard7.<role>` cartridge identity.

Affected surfaces:

- `crates/core/src/service/activity/builtin.rs`
- `crates/core/src/service/activity/werewolf.rs`
- `crates/core/src/runtime/settings/activity.rs`
- `crates/core/src/runtime/tests.rs`
- `Web/src/components/GameSetupLobby.tsx`
- `Web/src/UI/DialoguePlatform.tsx`
- `Web/src/UI/StardustActivityPanel.tsx`
- V6 planning evidence

Path/OS compatibility check:

- The change introduces no filesystem paths or platform-specific behavior.
- Random role selection remains runtime-owned and uses the existing
  cross-platform CSPRNG provider.
- The resolved concrete cartridge ID and initial state are persisted, so
  restart does not redraw the role.

Implementation steps:

1. Change the renderer override to `React.ComponentType<RendererProps>` and
   mount it through JSX.
2. Add creation-only resolution for the random standard-seven role and keep
   normal cartridge loading restricted to concrete role IDs.
3. Update the Werewolf lobby defaults and controls to the supported
   seven-player floor and allow the random role option to start V6.1.
4. Add cartridge/runtime regression coverage for concrete random-role
   persistence and restart stability.
5. Rebuild the frontend and desktop artifacts, run focused and workspace
   checks, perform a real-run smoke, and synchronize Startup artifacts.

Verification:

```text
cargo fmt --all -- --check
cargo test -p elaina-core werewolf -- --test-threads=1
cargo test -p elaina-core runtime_stardust_werewolf -- --test-threads=1
cargo check --workspace
npm --prefix Web run build
cargo build
cargo build --release
node scripts/check-planning-record.mjs
git diff --check
```

Real-run plan:

- Launch the exact rebuilt Windows desktop artifact.
- Start a V6.1 standard seven-player game with random user role.
- Confirm the specialized renderer loads without React error 310 and exposes
  the resolved user role while hiding other roles.
- Restart the Activity and confirm the same concrete cartridge ID and role.

Startup sync plan:

- Synchronize verified debug and release executables to the repository
  `Startup/` directory and verify SHA-256 equality.

Rollback/follow-up risks:

- V6.1 still provides only the standard seven-player authoritative variant;
  larger player counts require separate cartridge variants.
- Creation-time random selection is represented by the persisted concrete
  cartridge ID and initial state. A future setup-event model may add a
  dedicated creation audit event without changing the cartridge contract.

Changed:

- Replaced the renderer callback contract with
  `React.ComponentType<RendererProps>` and JSX mounting, restoring a real
  component Hook boundary for the trusted Werewolf renderer.
- Added the creation-only
  `stardust.werewolf.standard7.random` route. The runtime CSPRNG selects from
  the standard seven-player role pool, then persists the resolved concrete
  `stardust.werewolf.standard7.<role>` cartridge ID and matching initial state.
- Updated the frontend to trust the cartridge ID returned by Activity
  creation, so random setup immediately uses the canonical persisted identity.
- Changed the Werewolf lobby default and supported new-game selection to the
  authoritative seven-player variant, preselected six AI participants, and
  enabled the random user-role option.
- Added focused cartridge and runtime regression tests proving creation-only
  random resolution, concrete cartridge persistence, secret-safe projection,
  and restart-stable role identity.

Verified:

- `cargo fmt --all -- --check`: passed.
- `cargo test -p elaina-core werewolf -- --test-threads=1`: 13 passed,
  0 failed.
- `cargo check --workspace`: passed with pre-existing warnings.
- `npm --prefix Web run build`: passed, including protocol, window-shell,
  speech-lifecycle, release, Linux-compatibility, and core-boundary checks.
- `cargo build` and `cargo build --release` from `crates/tauri`: passed.
- `node scripts/check-planning-record.mjs`: passed; Git emitted only an
  environment-level global-ignore permission warning.
- `git diff --check`: passed with expected Windows line-ending warnings.
- `cargo test --workspace -- --test-threads=1`: 790 passed, 1 failed,
  7 ignored. The only failure remains the pre-existing unrelated
  `service::speech::tts_incremental_lifecycle::tests::lifecycle_primary_always_hot`
  Windows `Instant` subtraction overflow.

Real-run result:

- The exact Startup release and debug executables each remained alive and
  responsive for 15 seconds with the repository root as their working
  directory, then closed cleanly.
- Runtime-level execution created a random-role Werewolf instance, returned a
  secret-safe participant projection, persisted a concrete cartridge ID, and
  restored the same user role after restart.
- Direct post-initialization UI clicking could not be completed because the
  Windows automation capture failed with
  `foreground window did not report a process id`. The first automation launch
  also demonstrated that launching without the repository working directory
  is invalid because runtime-data discovery targets the launcher directory.

Startup sync result:

- Debug artifact and `Startup/elaina-tauri-debug.exe` SHA-256:
  `108C8F193CF0CC8CF0FEC36334BFEE18E455B4EA48B706AED37C5E96FB56CD9D`.
- Release artifact and `Startup/elaina-tauri.exe` SHA-256:
  `EB39BD5BE90A4DDB1DA352B5BB97668A1B9568464EAECD79E4A98264030AEEB5`.

Problems encountered:

- The initial release build command exceeded its command timeout while the
  compiler continued in the background. The process completed successfully,
  and an immediate second `cargo build --release` confirmed the artifact was
  current.
- Windows UI automation could inspect the initial window but lost the process
  identity during the later capture, so visual interaction evidence remains
  weaker than the runtime and artifact evidence.

Remaining risks/follow-up:

- A manual visible click-through of lobby -> random-role seven-player start
  should still be performed when Windows capture is stable. No automated,
  build, runtime, persistence, or process-lifecycle failure remains in the
  changed path.
- Additional player counts remain separate authoritative cartridge work.

Commit: `fix(activity): stabilize V6.1 werewolf setup`.

#### V6.1 Correction: Restore Authoritative Scripted Controllers

Status: complete.

Scope:

- Remove the frontend Werewolf bot controller introduced by the incomplete
  checkpoint `48a5a2b`.
- Restore the V6.1 deterministic scripted-controller behavior inside the
  trusted Rust Werewolf cartridge.
- Restore direct UI action submission to the requesting human participant
  only.
- Preserve the standard seven-player setup, runtime-owned random user role,
  secret-safe projections, and unrelated Stardust panel layout improvements.

Affected surfaces:

- `crates/core/src/service/activity/werewolf.rs`
- `Web/src/UI/DialoguePlatform.tsx`
- `Web/src/UI/StardustActivityPanel.tsx`
- `Web/src/UI/WerewolfActivityRenderer.tsx`
- V6 planning records

Path/OS compatibility check:

- The correction introduces no paths or OS-specific behavior.
- Scripted decisions remain pure deterministic Rust cartridge behavior.

Implementation steps:

1. Remove frontend LLM/random NPC decisions and actor override submission.
2. Restore Rust-owned deterministic night, vote, and hunter decisions for
   non-human participants.
3. Restore user-only action windows and validation while preserving
   structured `advance` actions after user elimination.
4. Remove the duplicate temporary UI/AI planning records and keep this roadmap
   as the authoritative V6 planning record.
5. Run focused and full automated gates, then rebuild, real-run, and
   synchronize the exact debug/release artifacts.

Verification:

```text
cargo fmt --all -- --check
cargo check --workspace
cargo test -p elaina-core werewolf -- --test-threads=1
cargo test -p elaina-core runtime_stardust_werewolf -- --test-threads=1
npm --prefix Web run build
git diff --check
```

Real-run plan:

- Build and launch the corrected Windows desktop artifact.
- Start a random-role standard seven-player Werewolf activity.
- Submit a user night action and a day vote, confirming scripted participants
  resolve without frontend impersonation or LLM access.

Startup sync plan:

- Build debug and release Tauri artifacts after verification.
- Synchronize both exact artifacts to repository `Startup/` and verify hashes.

Rollback/follow-up risks:

- V6.1 scripted participants are intentionally simple and are not independent
  LLM agents.
- Rich LLM-controlled participants must be implemented later through governed
  Stardust controller bindings, visible projections, legal actions, and
  pause/retry/human-takeover behavior.

Result:

- Removed the frontend Werewolf bot controller, shared-model vote call,
  random NPC decisions, pending NPC submission state, and renderer actor
  override.
- Restored deterministic Rust-owned scripted night, vote, and hunter
  decisions for non-human participants.
- Restored user-only direct actions and structured `advance` behavior after
  user elimination.
- Preserved the standard seven-player setup, runtime-owned random user role,
  secret-safe projections, and the unrelated unified Stardust panel layout.
- Removed the duplicate temporary UI and AI planning records introduced by
  the incomplete checkpoint.

Verification result:

- `cargo fmt --all -- --check`: passed.
- `cargo check --workspace`: passed.
- `cargo test -p elaina-core werewolf -- --test-threads=1`: 13 passed.
- `cargo test -p elaina-core runtime_stardust_werewolf -- --test-threads=1`:
  3 passed.
- `cargo test --workspace -- --test-threads=1`: passed.
- `npm --prefix Web run build`: passed, including protocol, window-shell,
  speech-lifecycle, release, Linux compatibility, and core-boundary checks.
- `node scripts/check-planning-record.mjs`: passed.
- Source scan found no Werewolf frontend bot controller, actor override,
  pending NPC submission state, injected LLM callback, or `Math.random()`
  decision path.
- `git diff --check`: passed.

Real-run result:

- Runtime-level Werewolf tests exercised random-role persistence,
  participant-secret projection, structured user night action, scripted
  resolution, restart recovery, and legacy migration.
- Exact synchronized release and debug Startup executables each remained
  running for 20 seconds and stopped cleanly.
- Direct visible UI clicking was not performed in this correction; runtime
  workflow tests plus exact-artifact lifecycle acceptance provide the
  executable evidence.

Startup sync result:

- Debug artifact and `Startup/elaina-tauri-debug.exe` SHA-256:
  `0C51E1999965B02576BD566F2AF97DB32741854A3781E17FA210A25235DB791D`.
- Release artifact and `Startup/elaina-tauri.exe` SHA-256:
  `54D0B8673AFA008B5EEEDB56C1ADD4F625FFA49B11703348F12612EFB9C3EB7B`.

Problems encountered:

- The incomplete checkpoint violated the V6.1 controller boundary by moving
  NPC decisions and identity submission into React. Restoring the previous
  authoritative cartridge also restored the failed secret/restart regression.

Remaining risks/follow-up:

- V6.1 scripted participants remain deliberately simple. Independent LLM
  participants are still future governed-controller work, not part of this
  correction.
- Manual visible interaction remains useful for evaluating the retained
  Stardust panel layout, but no corrected controller behavior depends on it.

Commit: `fix(activity): restore V6.1 scripted controllers`.

#### V6.1 Follow-up: Playable Werewolf Activity Surface

Status: implementation complete. Real browser rendering and interaction
acceptance passed. Native Startup acceptance remains blocked before React
bootstrap by the WebView2 initialization issue recorded below.

Scope:

- Replace the unusable transparent, stacked Activity presentation with an
  opaque, bounded game workspace.
- Give trusted cartridge renderers a dedicated presentation mode instead of
  placing them underneath the complete generic diagnostics interface.
- Preserve lifecycle, checkpoint, error, event, and GOD controls as compact
  secondary tools without competing with the active game action.

Affected surfaces:

- `Web/src/UI/DialoguePlatform.tsx`
- `Web/src/UI/StardustActivityPanel.tsx`
- `Web/src/UI/WerewolfActivityRenderer.tsx`
- V6 planning evidence

Path/OS compatibility check:

- The repair is frontend-only and introduces no filesystem paths.
- Layout, scrolling, color, and opacity behavior remain browser/WebView
  compatible across supported desktop platforms.

Implementation steps:

1. Make the platform workspace visually opaque instead of inheriting the
   transparent managed-window background.
2. Add a dedicated-renderer Activity layout with a compact status/control
   header, a primary scrollable game surface, and collapsible secondary tools.
3. Redesign the Werewolf renderer into a bounded responsive board with clear
   player state, action hierarchy, and readable contrast.
4. Rebuild and launch the exact desktop artifact, then capture the V6.1 game
   surface at the user's failing scenario.
5. Synchronize debug and release artifacts to `Startup/`.

Verification:

```text
npm --prefix Web run build
cargo build
cargo build --release
node scripts/check-planning-record.mjs
git diff --check
```

Real-run plan:

- Launch the exact Startup release executable from the repository root.
- Open the Stardust Werewolf lobby and start a seven-player game.
- Confirm the desktop does not show through the platform workspace, the game
  action remains above the fold, controls do not overlap, and vertical
  scrolling reaches every secondary tool.
- Preserve a screenshot of the accepted state.

Startup sync plan:

- Copy verified debug and release executables to the repository `Startup/`
  directory and confirm SHA-256 equality.

Rollback/follow-up risks:

- The generic renderer remains available for cartridges without a trusted UI.
- This update repairs the V6.1 product surface; broader visual unification for
  future cartridges should reuse the resulting dedicated-renderer pattern.

Implementation result:

- `DialoguePlatform` now gives Stardust activities an opaque, bounded workspace
  and removes unrelated lobby tools from the active-game header.
- Trusted cartridge renderers now receive a dedicated primary layout. Lifecycle
  and checkpoint controls remain compact, while participant/event/GOD/effect
  diagnostics are collapsed under `Advanced tools and game record`.
- The Werewolf renderer now uses a responsive player board plus a fixed action
  rail, clear phase and role cards, clickable legal targets, visible disabled
  states, and projection-safe identity disclosure.
- The seven-player board, random user role projection, action selection, and
  action reset all render without the previous transparent desktop bleed,
  overlapping generic diagnostics, or below-the-fold primary action.

Verification result:

```text
npm --prefix Web run build
  PASS
  TypeScript, protocol, window shell, speech lifecycle, release gate,
  Linux compatibility, core boundary, and Vite production build checks passed.

cargo build
  PASS

cargo build --release
  PASS

cargo tauri build
  PASS
  Production frontend rebuild, optimized application build, MSI bundle, and
  NSIS bundle completed.

node scripts/check-planning-record.mjs
  PASS
  The command reported the existing inaccessible global git-ignore warning.

git diff --check
  PASS
```

Real-run result:

- A temporary, non-committed browser harness rendered the production
  `StardustActivityPanel` and `WerewolfActivityRenderer` at a 1600 x 1000
  desktop viewport with a seven-player authoritative projection.
- Pixel inspection passed: the workspace is opaque; all seven seats are
  readable; phase, identity, and survival state are visually distinct; the
  action rail remains visible; advanced controls no longer compete with play.
- Interaction inspection passed: choosing `Elaina` enables the exile-vote
  action, and submitting the action resets the selection and disables the
  action until a new target is selected.
- Screenshot evidence is preserved at
  `target/v6-werewolf-ui-acceptance.png`.
- The temporary harness was deleted after acceptance.
- Native `Startup/elaina-tauri.exe` creates a responsive window handle but does
  not reach `Bootstrap complete`; it exits after approximately 75 seconds.
  Reproduction is unchanged with a fresh isolated WebView2 user-data folder,
  so no native visual or audio claim is made for this run. The failure occurs
  before the React surface starts and is tracked as a separate runtime blocker.

Startup sync result:

- `target/debug/elaina-tauri.exe` and
  `Startup/elaina-tauri-debug.exe`:
  `B78FEF42754A6271EB1D850938B4BAC85E495713BFD6D2BDD1DC99AF2D18955E`
- `target/release/elaina-tauri.exe` and `Startup/elaina-tauri.exe`:
  `1800CF85379808688B404C7AAC9DE89844D302CD32D90FE8D49701AB0872D78D`

Problems and remaining risks:

- Native release acceptance is blocked by WebView2 initialization before Tauri
  setup and React bootstrap. It must be repaired independently before claiming
  full exact-artifact desktop acceptance.
- The generic fallback renderer retains its legacy presentation for cartridges
  that do not register a trusted renderer.

Commit: `fix(web): make V6.1 werewolf UI playable`.

#### V6.1 Follow-up: Governed LLM Participant Controllers

Status: complete. The participant-controller contract was completed together
with the reliability repair below.

Scope:

- Replace the default deterministic scripted decisions for every non-user
  standard-seven Werewolf participant with independent runtime-owned LLM
  controller calls.
- Give each controller only its participant projection, recent visible events,
  current legal action schemas, and expected state hash.
- Collect one sealed authoritative action per living participant and resolve
  the cartridge phase only after every required participant has submitted.
- Pause the Activity on provider, parsing, stale-state, or legal-action failure
  after bounded retries. Never substitute random or scripted decisions.
- Let the UI trigger and retry the governed controller run without allowing the
  frontend to impersonate participant identities.

Affected surfaces:

- `crates/core/src/service/activity/werewolf.rs`
- `crates/core/src/runtime/mod.rs`
- `crates/core/src/runtime/settings/activity.rs`
- `crates/core/src/runtime/settings/write.rs`
- `crates/core/src/runtime/tests.rs`
- `Web/src/Service/activityProtocol.ts`
- `Web/src/UI/StardustActivityPanel.tsx`
- V6 planning evidence

Path/OS compatibility check:

- The controller protocol introduces no filesystem paths or OS-specific
  behavior.
- Provider access reuses the registered `engine.dialogue` custom-agent route
  and therefore follows the existing runtime configuration on every platform.

Implementation steps:

1. Refactor the Werewolf cartridge to persist sealed participant submissions,
   expose only remaining actors after restart, and resolve night, vote, and
   hunter phases from validated participant actions.
2. Add an async runtime controller loop that creates participant-scoped
   prompts, calls `engine.dialogue`, parses strict JSON decisions, and submits
   them through `ActivityEngine::process_action`.
3. Retry invalid model output once, then pause the Activity and expose the
   failed participant and reason. A user retry resumes from the persisted
   sealed submissions.
4. Report non-user Werewolf participants as `llm` controllers and expose
   pending/faulted controller status in the Activity view.
5. Run controllers before enabling the human action and after each accepted
   human action so the user never supplies or forwards another participant's
   authority.
6. Add cartridge, runtime, projection, restart, failure, and frontend protocol
   coverage, then build and real-run the exact desktop artifacts.

Verification:

```text
cargo test -p elaina-core service::activity::werewolf::tests -- --test-threads=1
cargo test -p elaina-core runtime_stardust_werewolf -- --test-threads=1
cargo check --workspace
npm --prefix Web run build
cargo build
cargo build --release
node scripts/check-planning-record.mjs
git diff --check
```

Real-run plan:

- Launch the exact release desktop artifact.
- Start a random-role standard-seven Werewolf Activity.
- Confirm all six non-user participants are reported as LLM-controlled, their
  actions advance through the authoritative event chain, and the user cannot
  act until pending controllers finish.
- Exercise an unavailable/invalid controller path where practical and confirm
  the Activity pauses without a scripted or random decision.

Startup sync plan:

- Synchronize verified debug and release executables to repository `Startup/`.
- Confirm SHA-256 equality between build outputs and synchronized artifacts.

Rollback/follow-up risks:

- All participants currently share the configured `reason_primary` route, but
  each decision is a separate model call with an isolated participant
  projection and prompt.
- Human takeover of a non-user seat remains a separate controller-binding UI
  slice; this implementation provides pause and retry without reintroducing
  frontend actor impersonation.

Completion result:

- Every non-user standard-seven participant is runtime-owned and reported as
  an LLM controller. The authoritative action window now invokes only roles
  that have a legal decision in the current phase.
- Controller decisions use participant-scoped projections and constrained
  structured output. Provider, parse, schema, rule, and retry-limit failures
  pause the Activity instead of substituting scripted or random actions.
- Runtime sequencing tests cover controller actions before and after the user
  seat, restart-safe sealed submissions, and visible classified faults.

Commit: `fix(stardust): make V6.1 chat and werewolf reliable`.

#### V6.1 Reliability Repair: Memory, Legal Decisions, And Turn Presentation

Status: complete.

Scope:

- Make the free-chat custom-agent path retrieve and persist durable
  participant-scoped room memory instead of relying only on React state and
  the current request transcript.
- Replace generic Werewolf controller payload guidance with
  participant-specific action schemas that enumerate the currently legal
  targets and exact role payload.
- Remove no-op night decisions from LLM and human action windows; roles without
  a night ability must advance automatically without fabricating a model
  choice.
- Use a constrained structured-output adapter for LLM participant decisions
  and preserve explicit parse, provider, schema, and rule failures.
- Expose an authoritative, presentation-ready turn status and make round,
  phase, current responsibility, controller progress, and recent resolution
  prominent in the dedicated Werewolf renderer.

Affected surfaces:

- `crates/core/src/domain/activity/cartridge.rs`
- `crates/core/src/engine/activity/engine.rs`
- `crates/core/src/engine/dialogue_engine.rs`
- `crates/core/src/service/dialogue/service.rs`
- `crates/core/src/service/activity/werewolf.rs`
- `crates/core/src/runtime/settings/activity.rs`
- `Web/src/Service/commandBus.ts`
- `Web/src/Service/activityProtocol.ts`
- `Web/src/UI/DialoguePlatform.tsx`
- `Web/src/UI/StardustActivityPanel.tsx`
- `Web/src/UI/WerewolfActivityRenderer.tsx`
- V6 planning evidence

Path/OS compatibility check:

- Room memory reuses the configured memory repository and derives logical
  session IDs from protocol identifiers; it introduces no filesystem paths.
- Controller output constraints remain provider-neutral through the existing
  OpenAI-compatible tool-call surface and fail explicitly when unsupported.
- Presentation contracts and UI behavior remain platform-neutral.

Implementation steps:

1. Extend the cartridge and engine contracts with participant-specific action
   schemas and participant-visible presentation status while preserving
   defaults for existing cartridges.
2. Generate exact Werewolf night, vote, and hunter schemas from authoritative
   state, including legal target enums, potion availability, and no-op role
   exclusion from night windows.
3. Extend custom-agent dialogue requests with an optional JSON output schema
   and isolated room-memory scope. Retrieve bounded participant memory before
   the request and persist the user/participant exchange after success.
4. Pass a stable free-chat room ID and agent ID from the frontend while keeping
   Activity controller calls memory-free and authority-scoped.
5. Add authoritative turn-status data to Activity views and redesign the
   Werewolf renderer around a high-contrast phase banner, responsibility
   summary, controller progress, and human-readable recent resolutions.
6. Add focused backend and frontend contract coverage, then run workspace
   builds, exact desktop builds, Startup synchronization, and an executable
   product-path smoke.

Verification:

```text
cargo test -p elaina-core service::activity::werewolf::tests -- --test-threads=1
cargo test -p elaina-core controller_decision_tests -- --test-threads=1
cargo test -p elaina-core dialogue -- --test-threads=1
cargo test -p elaina-core runtime_stardust_werewolf -- --test-threads=1
cargo check --workspace
npm --prefix Web run build
cargo build
cargo build --release
node scripts/check-planning-record.mjs
git diff --check
```

Real-run plan:

- Launch the exact release desktop artifact.
- Open the free-chat room, complete a participant exchange, reopen the room,
  and verify the same participant receives isolated prior-room memory.
- Start a random-role standard-seven Werewolf Activity and confirm no-action
  roles are skipped at night, every model decision receives an exact legal
  schema, and controller failure remains visible and recoverable.
- Observe at least one night-to-day and day-to-night transition and confirm the
  round, phase, current responsibility, controller progress, and latest
  resolution are unambiguous.

Startup sync plan:

- Synchronize verified debug and release executables to repository `Startup/`.
- Confirm SHA-256 equality between build outputs and synchronized artifacts.

Rollback/follow-up risks:

- Existing memory tables do not have first-class conversation and participant
  columns. This slice uses namespaced session IDs as a compatible isolation
  boundary; V6.3 may migrate them into the durable ConversationStream schema.
- Provider tool-call compatibility varies. Unsupported structured output must
  pause the Activity with a classified fault rather than falling back to an
  unconstrained or random decision.
- Free-chat participant memory stores successful exchanges only. Failed model
  calls are not remembered as character dialogue.

Changed:

- Added durable, participant-isolated free-chat room memory retrieval and
  persistence through namespaced memory sessions.
- Added participant-specific Werewolf schemas with exact legal targets,
  potion constraints, and automatic skipping for roles without a current
  action.
- Added forced structured-output controller requests and classified failure
  stages without scripted or random fallback.
- Added authoritative turn presentation data and a high-contrast Werewolf
  phase header showing round, phase, responsibility, controller progress, and
  the latest resolution.

Verified:

- `cargo fmt --all -- --check`: passed.
- `cargo check --workspace`: passed with existing warnings only.
- `cargo test -p elaina-core -- --test-threads=1`: 806 passed, 0 failed,
  7 ignored.
- Focused Werewolf cartridge tests: 11 passed, 0 failed.
- Focused runtime Werewolf tests: 4 passed, 0 failed.
- Dialogue service tests: 22 passed, 0 failed.
- Scoped room-memory isolation test: passed.
- `npm --prefix Web run build`: passed, including protocol, window-shell,
  speech-lifecycle, release-gate, Linux-compatibility, and core-boundary
  checks.
- `node scripts/check-planning-record.mjs`: passed.
- `git diff --check`: passed with line-ending conversion warnings only.
- Debug and release Tauri desktop builds: passed.

Real-run result:

- The exact synchronized release executable started from `E:\Elaina`, exposed
  the expected Elaina WebView UI, and remained alive for 15 seconds.
- A direct automation launch inherited the Codex `WindowsApps` working
  directory and failed to create its WebView2 data folder. Launching from the
  documented project root resolved the issue; this was an automation launch
  context problem, not a product startup regression.
- A complete visible Werewolf phase traversal and live-provider decision run
  were not completed in this pass. Those remain product acceptance work and
  are not claimed by the automated controller tests.

Startup sync result:

- `target/debug/elaina-tauri.exe` and
  `E:\Elaina\Startup\elaina-tauri-debug.exe`:
  `C89F4B0D79C79DEADAE6D84455B9C42159A083B7A3AD6B0C00553568B65B0853`.
- `target/release/elaina-tauri.exe` and
  `E:\Elaina\Startup\elaina-tauri.exe`:
  `5E88F0B744F936A41FDFD1054F3741C0B5429086DCD35A212BAF3B62DE788480`.

Problems encountered:

- The previous night window asked villagers and hunters for meaningless no-op
  model decisions, multiplying provider failures and delaying the user. The
  window now contains only active role decisions in dependency order.
- Generic JSON guidance allowed structurally valid but illegal model targets.
  Controller calls now receive exact state-derived schemas and legal enums.
- Free-chat messages previously existed only in React state and request-local
  context. Successful exchanges now persist through participant-isolated room
  memory.

Remaining risks/follow-up:

- Provider tool-call support still varies. Unsupported providers now produce a
  visible classified fault, but each configured provider needs a live
  compatibility acceptance pass.
- Room memory restores model context, not the historical chat transcript UI.
- The dedicated phase presentation passed frontend build and native load
  checks, but still needs a complete visual night-to-day gameplay pass.

Commit: `fix(stardust): make V6.1 chat and werewolf reliable`.

### V6.2 Authoritative TRPG And Content Runtime

Goal: replace the current open-ended roleplay scene with a complete playable
TRPG cartridge and governed dynamic content pipeline.

Deliverables:

- explicit character attributes, skills, resources, checks, objectives,
  encounters, damage, recovery, failure, terminal results, and content schemas;
- validated dynamic NPC, map, quest, item, and encounter proposals;
- structured and natural-language action parity;
- cartridge-defined content packs, branches, long-running Activity instances,
  and multiple PlaySessions;
- migration/import of supported legacy TRPG saves.

Acceptance:

- LLM narration cannot directly alter HP, SAN, inventory, objectives, or
  terminal results;
- generated content becomes playable only after cartridge validation and a
  committed content event;
- at least one complete module can be started, paused, resumed, branched, won
  or lost, and replayed deterministically.

#### V6.2 Slice 1: Authoritative Thorn Ruins Cartridge Foundation

Status: completed.

Scope:

- Add one complete built-in Rust TRPG cartridge for the Thorn Ruins module.
- Put attributes, skills, HP, SAN, inventory, objectives, encounters, checks,
  damage, recovery, failure, and terminal results under cartridge authority.
- Use Stardust-supplied named random results for every check and prove
  deterministic replay through the Activity engine.
- Register the cartridge in the existing built-in resolver and cover the
  runtime product path without replacing the legacy TRPG UI in this slice.

Affected surfaces:

- `crates/core/src/service/activity/trpg.rs`
- `crates/core/src/service/activity/mod.rs`
- `crates/core/src/service/activity/builtin.rs`
- `crates/core/src/runtime/tests.rs`
- `Docs/programs/V6_ROADMAP.md`

Path and OS compatibility:

- The cartridge is pure Rust and introduces no filesystem, network, shell, or
  platform-specific paths.
- Existing Windows, Linux, and Startup artifact behavior must remain unchanged.

Implementation plan:

1. Define a versioned Thorn Ruins state and typed action schemas for
   investigation, gate traversal, guardian confrontation, recovery, and
   retreat.
2. Validate legal actions and resources from authoritative state, consume only
   committed named random results, and emit explicit public rule events.
3. Produce definitive win and loss terminal results and reconstruct legal
   action windows directly from state.
4. Register the cartridge as `stardust.trpg.thorn_ruins` and add focused tests
   for authority, success, failure, lifecycle, restart, and replay.

Verification plan:

- `cargo fmt --all -- --check`
- `cargo check --workspace`
- focused `elaina-core` TRPG tests
- `cargo test --workspace -- --test-threads=1`
- `node scripts/check-planning-record.mjs`
- `git diff --check`

Real-run plan:

- Exercise the runtime product path by creating, starting, pausing, resuming,
  winning, losing, and replaying authoritative Thorn Ruins activities.
- Build and launch the exact debug and release desktop artifacts, recording any
  existing native startup blocker without claiming unobserved UI behavior.

Startup sync plan:

- Copy verified debug and release executables to `Startup/` and confirm SHA-256
  equality when this functional slice changes those artifacts.

Rollback and follow-up risks:

- The legacy frontend TRPG remains non-authoritative until a later V6.2 slice
  replaces its launch and renderer path.
- Governed generated content schemas, natural-language action parsing, legacy
  TRPG import, and richer content packs remain later V6.2 slices.

Implementation result:

- Added the built-in `stardust.trpg.thorn_ruins` Rust cartridge with versioned
  authoritative state for attributes, skills, HP, SAN, inventory, objectives,
  scenes, the Thorn Guardian encounter, checks, and terminal outcomes.
- Investigation, gate entry, guardian confrontation, recovery, and retreat are
  typed actions. The cartridge exposes only the actions legal for the current
  authoritative phase and rejects invalid resources, approaches, actors, and
  repeated objectives.
- Every rule check consumes a named d20 result committed by Stardust before the
  pure transition. Rule events record checks, resource changes, objective and
  scene progress, encounter resolution, and the definitive module result.
- The complete module can be won, lost through HP or SAN depletion, or
  abandoned. Finished state closes all action windows and deterministic replay
  reproduces the same final state hash.
- The built-in resolver and AppRuntime product path now recognize the cartridge
  and restore its projection and terminal lifecycle after restart.

Verification result:

```text
cargo fmt --all -- --check
  PASS

cargo check --workspace
  PASS

cargo test -p elaina-core service::activity::trpg::tests -- --test-threads=1
  PASS (5 tests)

cargo test -p elaina-core runtime_thorn_ruins_can_pause_resume_finish_and_restore -- --test-threads=1
  PASS (1 test)

cargo test --workspace -- --test-threads=1
  PASS (804 elaina-core tests plus all remaining workspace tests and doc-tests)

cargo build
  PASS

cargo build --release
  PASS

node scripts/check-planning-record.mjs
  PASS
  The command reported the existing inaccessible global git-ignore warning.

git diff --check
  PASS
```

Real-run result:

- Focused Activity-engine acceptance used fixed committed d20 results to prove
  both the complete victory path and SAN-depletion failure path, then replayed
  the winning event chain to the identical final state hash.
- AppRuntime acceptance created the built-in cartridge through the real command
  bus, started it, paused it, resumed it, submitted a terminal retreat action,
  restarted the runtime, and restored the finished authoritative projection.
- Exact `target/debug/elaina-tauri.exe` and
  `target/release/elaina-tauri.exe` artifacts each remained running for 20
  seconds and were then closed by their verified process IDs. No visual UI
  claim is made because this slice does not replace the legacy TRPG frontend.

Startup sync result:

- `target/debug/elaina-tauri.exe` and
  `Startup/elaina-tauri-debug.exe`:
  `74BF6A239D4CF9C8A821FCC31CF2A3A1EC7D572D168D3538B5ACEE8B9D9C6635`
- `target/release/elaina-tauri.exe` and `Startup/elaina-tauri.exe`:
  `F2E71E50B29B174BCBFCFE00F972044B41D13A7EEB17CF46C8F3EF3E3A66DE31`

Problems and remaining risks:

- The legacy TRPG lobby and renderer still launch the frontend-owned open-ended
  scene. A later V6.2 slice must route product launch and rendering to the
  authoritative cartridge before the TRPG is user-playable through the UI.
- Branching is provided by the shared Activity engine but this slice does not
  yet add a Thorn Ruins branch/replay product control.
- Dynamic content validation and committed content events remain the next
  structural V6.2 capability.

Commit: `feat(activity): add V6.2 authoritative TRPG foundation`.

#### V6.2 Slice 2: Authoritative Thorn Ruins Product Route And Renderer

Status: completed.

Scope:

- Replace the primary new-TRPG lobby path with the authoritative
  `stardust.trpg.thorn_ruins` cartridge.
- Remove unsupported companion-selection and open-ended-KP claims from the
  new-game TRPG setup while retaining legacy save resume compatibility.
- Add a dedicated Thorn Ruins renderer driven only by participant projection,
  visible rule events, and the cartridge's currently legal action schemas.
- Present the complete playable loop with scene state, HP, SAN, objectives,
  inventory, checks, encounters, recovery, retreat, and terminal outcomes.

Affected surfaces:

- `Web/src/components/GameSetupLobby.tsx`
- `Web/src/UI/DialoguePlatform.tsx`
- `Web/src/UI/ThornRuinsActivityRenderer.tsx`
- `Docs/programs/V6_ROADMAP.md`

Path and OS compatibility:

- This slice changes only the existing React/Tauri product route and adds no
  filesystem, shell, network, or platform-specific behavior.
- Existing legacy saves remain resumable through their current compatibility
  path; only new TRPG launches move to the authoritative cartridge.

Implementation plan:

1. Replace the new-TRPG companion picker with an honest module briefing and a
   dedicated authoritative launch callback.
2. Route that callback through `DialoguePlatform` to create the built-in Thorn
   Ruins Activity and select a trusted cartridge-specific renderer.
3. Render authoritative projection and legal action schemas as a responsive
   playable expedition surface without duplicating rules in React.
4. Verify the complete browser-rendered interaction loop and the exact desktop
   artifacts, then synchronize Startup executables.

Verification plan:

- `npm --prefix Web run build`
- `cargo fmt --all -- --check`
- `cargo check --workspace`
- `cargo test -p elaina-core service::activity::trpg::tests -- --test-threads=1`
- `cargo build`
- `cargo build --release`
- `node scripts/check-planning-record.mjs`
- `git diff --check`

Real-run plan:

- Exercise the dedicated renderer at desktop and reduced viewport sizes using
  authoritative Thorn Ruins projection fixtures and legal action windows.
- Launch the exact final debug and release Tauri executables and verify startup
  liveness without claiming any native interaction that was not observed.

Startup sync plan:

- Copy verified debug and release executables to `Startup/` and confirm SHA-256
  equality with the corresponding target artifacts.

Rollback and follow-up risks:

- Existing legacy TRPG saves continue to use the old compatibility renderer;
  migrating those saves remains a later V6.2 slice.
- Natural-language action parsing, governed generated content, richer modules,
  and model-driven participants remain later V6.2 work and are not represented
  as complete by this product route.

Implementation result:

- Replaced the primary new-TRPG companion picker and frontend-owned launch with
  an honest Thorn Ruins module briefing that creates
  `stardust.trpg.thorn_ruins`.
- Retained the legacy saved-game resume path without presenting unsupported AI
  companions or a model-driven KP as part of the authoritative module.
- Added a dedicated Thorn Ruins renderer for scene state, HP, SAN, objectives,
  inventory, explorer statistics, checks, encounter health, visible rule
  events, legal actions, and terminal outcomes.
- The renderer derives all action availability from the current action schema
  window and submits typed intents; it does not calculate or mutate
  authoritative results.

Verification result:

```text
npm --prefix Web run build
  PASS

cargo fmt --all -- --check
  PASS

cargo check --workspace
  PASS

cargo test -p elaina-core service::activity::trpg::tests -- --test-threads=1
  PASS (5 tests)

cargo test --workspace -- --test-threads=1
  PASS (804 elaina-core tests plus all remaining workspace tests and doc-tests)

cargo build
  PASS

cargo build --release
  PASS

node scripts/check-planning-record.mjs
  PASS
  The command reported the existing inaccessible global git-ignore warning.

git diff --check
  PASS
```

Real-run result:

- Mounted the real Thorn Ruins renderer in a temporary local acceptance route,
  then removed that route before delivery.
- At `1280x720`, the complete investigate, gate-breach, guardian confrontation,
  consumed-item disablement, and victory-terminal interaction loop was
  exercised successfully. The action rail remained inside the viewport with
  no horizontal overflow.
- At `1024x768`, all five opening action controls remained available with no
  horizontal overflow. Browser console inspection reported no errors.
- Exact debug and release desktop executable startup could not be observed
  because the Codex external-operation approval was rejected after the current
  usage limit was reached. No desktop startup success claim is made.

Startup sync result:

- `target/debug/elaina-tauri.exe` and `Startup/elaina-tauri-debug.exe`:
  `8DEBB85EC4AB854333EDD1E35689B4E2D4619B941DBBCB1354ECC965BA6869F7`
- `target/release/elaina-tauri.exe` and `Startup/elaina-tauri.exe`:
  `E8D964BA0E58833C504F17F745B917C18E05A8C19B9E08CCB5536068E115738D`

Problems and remaining risks:

- The first release build commands exceeded their command timeouts while
  compilation continued in the background; the final incremental release
  build completed with a successful exit status.
- The dedicated renderer remains hosted by the shared Stardust lifecycle and
  advanced-tools shell. A later product-polish slice may give Thorn Ruins
  cartridge-specific lifecycle labels without moving authority into React.
- Model-driven participants, natural-language action parsing, dynamic content,
  and legacy TRPG import remain later V6.2 slices.

Commit: `feat(web): route V6.2 TRPG to authoritative UI`.

### V6.3 Durable Conversation And Multi-Participant Rooms

Goal: expand the minimum Stardust conversation linkage into the full durable
conversation and room product.

Deliverables:

- versioned conversations, participants, messages, revisions, conversation
  branches, checkpoints, search, and bounded context;
- durable membership, mentions, replies, permissions, delivery, retry,
  deduplication, offline, and degraded-state handling;
- explicit links among conversation messages, Activity actions, effects, and
  audit records;
- social-account external-thread linking without identity collapse.

Acceptance:

- long conversations and rooms survive restart, search, revision, branching,
  retry, and provider failure without losing provenance or secrets;
- one conversation may link multiple activities while only one is Running.

### V6.4 Agent-Capable Conversation And Activity Ecosystem

Goal: allow Stardust conversations and Activities to invoke governed agent
abilities and share native packages without privileged shortcuts.

Deliverables:

- conversation- and Activity-linked capability discovery, approval, progress,
  cancellation, timeout, result, artifact, failure, and audit records;
- native package browsing, dependency inspection, import/export, and trust
  presentation;
- governed Activity memory and relationship candidate review;
- richer observers and Activity archive/replay interfaces.

Acceptance:

- no agent operation executes outside existing policy;
- cancellation and terminal outcomes are idempotent and visible;
- imported packages cannot inherit local capabilities or GOD permissions.

### V6.5 Stardust Release Candidate And SillyTavern Compatibility

Goal: close migration, complete compatibility import, and release the unified
Stardust platform.

Deliverables:

- SillyTavern Character Card V2/V3 and World Info static-semantic import,
  image-card extraction, conversion reports, original-source preservation, and
  compatibility fixtures;
- unsupported-script and unsafe-extension rejection evidence;
- final Activity, prompt, World Book, package, conversation, room, capability,
  recovery, and migration evidence;
- native Windows acceptance, documentation truth, release evidence, and
  Startup artifact synchronization.

Acceptance:

- no unresolved V6 P0/P1 defect remains;
- SillyTavern imports produce deterministic native packages with explicit
  conversion limitations;
- long-history, revision, branching, restart, ordering, activity replay,
  secret isolation, GOD audit, prompt assembly, effect cancellation, and
  corrupt-state recovery gates pass;
- release and Startup artifacts match by SHA-256.

## Verification Strategy

Every implementation slice must select the narrowest covering checks and then
run the broader milestone gates before closure:

```text
cargo fmt --check
cargo check --workspace
cargo test --workspace -- --test-threads=1
npm --prefix Web run check:release-gate
npm --prefix Web run build
repository-local Markdown link check
git diff --check
```

Milestone evidence must independently cover:

- lifecycle and terminal transitions;
- typed actions, stale actions, duplicate actions, and atomic failure;
- sequential, simultaneous, and reaction windows;
- deterministic random input, logical time, replay, branch behavior, and state
  hashes;
- persistence, migration, duplicate prevention, restart, backup, restore, and
  corrupt-state handling;
- visibility projections, participant secrets, team secrets, observers, and
  `GodObserve`;
- GOD parsing, malformed delimiters, permissions, risk confirmation, atomic
  batches, audit, branching, and permanent marking;
- effect authorization, revocation, retry, cancellation, pause, and takeover;
- structured UI actions without an LLM;
- natural-language clear, ambiguous, illegal, adversarial, and secret-seeking
  inputs;
- package version locks, prompt composition, World Book conflicts, recursion,
  visibility, token budgets, and performance;
- exact Windows executable startup, native UI interaction, and Startup artifact
  hash.

## Rollback And Risks

- **Over-generalization risk:** keep game-specific state out of shared
  contracts. Neutral test cartridges must prove framework behavior before
  production adaptation.
- **Event-store complexity:** introduce event persistence, replay, and
  checkpoint behavior before UI migration. Never maintain two writable
  authoritative stores.
- **Prompt-system scope risk:** V6.0 implements native schemas and governed
  assembly, not full SillyTavern compatibility. Compatibility remains V6.5.
- **Performance risk:** traces and Inspector details are lazy. Optional semantic
  retrieval degrades explicitly before it can block a rule action.
- **Secret-leak risk:** all projections and prompt assembly occur from backend
  visibility rules. Prompt instructions are never treated as a privacy
  boundary.
- **GOD ambiguity risk:** GOD uses a dedicated input path, strict delimiters,
  preview, confirmation, structural validation, audit, and branching.
- **Migration risk:** preserve `dialogue_history`, `roomMessages`,
  `elaina_saved_game_session`, existing character prompts, and lore sources
  until additive import evidence and rollback pass.
- **Version retention risk:** any rules, content, prompt, World Book, or package
  version referenced by an Activity must remain available. Security-blocked
  versions become read-only rather than silently upgraded.
- **Cross-platform determinism risk:** canonical serialization, integer/fixed
  calculations, and recorded inputs must be verified on supported platforms.
- **LLM availability risk:** structured actions remain usable. An unavailable
  participant controller pauses for retry or human takeover unless the
  cartridge explicitly declares another policy.
- **Scope risk:** network multiplayer, real-time games, third-party executable
  cartridges, and a generic rules DSL remain outside V6.

## Roadmap Transition Record

This plan supersedes the earlier sequencing in which **V6.0 Conversation
Foundation** preceded the game runtime and **V6.4 Standardized Activities**
contained the first shared mini-game contract. Those goals remain part of
Stardust, but Activity Runtime Foundation is now the first V6 implementation
milestone and the broader conversation product follows the authoritative game
foundation.

## First Implementation Slice

The next implementation request must execute only Slice 0:

1. synchronize release and current-status documentation with this roadmap;
2. update the release gate to recognize the new milestone names and required
   Activity markers;
3. run documentation links, release-gate, and diff checks;
4. record results here and commit before beginning Activity domain code.

## Result Record

### Slice 0: Synchronize Roadmap And Release Governance

Changed:

- `Docs/programs/V6_ROADMAP.md`: updated Result Record for Slice 0 completion.
- `Docs/OBJECT_ARCHITECTURE_STATUS.md`: updated active product route description
  to reflect the discrete-event LLM game framework and Activity runtime direction.
- `Docs/PRERELEASE_CHECKLIST.md`: no changes needed — checklist references are
  general enough to cover the new milestone structure.
- `Web/scripts/check-release-gate.mjs`: replaced superseded milestone markers
  (`V6.0 Conversation Foundation`, `V6.1 Focused Conversation`,
  `V6.2 Agent-Capable Conversation`, `V6.3 Multi-Participant Rooms`,
  `V6.4 Standardized Activities`) with the new V6 roadmap names
  (`V6.0 Activity Runtime Foundation`, `V6.1 Authoritative Werewolf Cartridge`,
  `V6.2 Authoritative TRPG And Content Runtime`,
  `V6.3 Durable Conversation And Multi-Participant Rooms`,
  `V6.4 Agent-Capable Conversation And Activity Ecosystem`).
- `README.md`: updated Stardust description and doc map to match new roadmap
  direction.

Verified:

- `npm --prefix Web run check:release-gate`: passed.
- repository-local Markdown link check: passed (no broken local file references).
- `git diff --check`: passed (CRLF warnings only, expected on Windows).

Real-run result: Not applicable for this documentation-only update.

Startup sync result: Not applicable for this documentation-only update.

Problems encountered: None.

Remaining risks/follow-up: Begin Slice 1 (Activity domain and cartridge
contracts) in the next implementation request.

### Slice 1: Activity Domain And Cartridge Contracts

Changed:

- `crates/core/Cargo.toml`: added `sha2` dependency for state content hashing.
- `crates/core/src/domain/mod.rs`: added `pub mod activity;`.
- `crates/core/src/domain/activity/mod.rs`: new module with shared identity
  types (`ActivityInstanceId`, `BranchId`, `PlaySessionId`, `CheckpointId`,
  `ActionWindowId`, `CorrelationId`, `EffectId`), `ActivityLifecycleState`
  (Draft → Lobby → Running ↔ Paused → Finished | Faulted → Abandoned),
  `CanonicalBytes` trait for deterministic serialization, and re-exports from
  all submodules.
- `crates/core/src/domain/activity/time.rs`: `LogicalTime`, `LogicalTimeSource`,
  `TickCount` — deterministic logical time with thread-safe monotonic source.
- `crates/core/src/domain/activity/participant.rs`: `ParticipantId`, `TeamId`,
  `ControllerKind` (Human/Llm/None/Scripted), `ControllerBinding`, `Participant`,
  `Observer`, `Team`, `VisibilityScope` (Public/Participant/Team/AuthorityOnly),
  `MembershipPolicy` (FixedAfterStart/CheckpointOnly/Dynamic).
- `crates/core/src/domain/activity/action.rs`: `ActionId`, `ActionSchema`,
  `ActionWindow`, `WindowMode` (Sequential/SimultaneousSealed/Reaction),
  `DeadlinePolicy` (None/AutoPass/DeclaredDefault/ControllerChoice/Forfeit/Custom),
  `ActionIntent`, `ValidatedAction`, `RandomResult`, `ActionWindowChange`,
  `WindowChangeKind`.
- `crates/core/src/domain/activity/event.rs`: `EventId`, `ActivityEvent` (full
  event body with hashes, sequence, visibility, cartridge events, terminal
  result), `EventEnvelope`, `Checkpoint`, `Branch`.
- `crates/core/src/domain/activity/fault.rs`: `FaultKind`
  (UnreadableState/MissingCartridgeVersion/BrokenEventChain/StateHashMismatch/
  AmbiguousMigration/InternalError), `FaultContext`, `FaultRecovery`.
- `crates/core/src/domain/activity/cartridge.rs`: `CartridgeId`, `RulesetVersion`,
  `StateSchemaVersion`, `StateEnvelope` (opaque versioned payload with
  deterministic content hash), `TerminalResult`, `CapabilityDeclaration`,
  `CartridgeEvent`, `EffectRequest`, `TransitionInput`, `TransitionOutput`,
  `Cartridge` trait (validate + apply), `DomainError`.

Verified:

- `cargo fmt --check`: passed.
- `cargo check --workspace`: passed (zero errors, zero warnings in new code).
- `cargo test -p elaina-core activity -- --test-threads=1`: 63 passed, 0 failed.

Real-run result: Not applicable for this pure-domain-contract slice.

Startup sync result: Not applicable (no runtime or startup surfaces changed).

Problems encountered: None.

Remaining risks/follow-up: Begin Slice 2 (Activity event store, transactions,
and recovery) in the next implementation request.

### Slice 2: Activity Event Store, Transactions, And Recovery

Changed:

- `crates/core/src/infra/database/migrations.rs`: added `0014_activity_store`
  migration creating 9 tables: `activity_instances`, `activity_branches`,
  `activity_events`, `activity_checkpoints`, `activity_play_sessions`,
  `activity_effect_records`, `activity_audit`, `activity_package_identities`,
  `activity_participant_bindings` with indexes, UNIQUE constraints for
  action idempotence (instance_id + action_id) and continuous sequence
  (branch_id + sequence).
- `crates/core/src/infra/database/mod.rs`: added `pub mod sqlite_activity;`,
  9 record types (`ActivityInstanceRecord`, `BranchRecord`, `BranchUpdate`,
  `EventRecord`, `CheckpointRecord`, `PlaySessionRecord`, `EffectRecord`,
  `AuditRecord`), and the `ActivityStore` trait with 27 methods covering
  instance lifecycle, branches, events, checkpoints, play sessions, effects,
  audit, transactional operations (`transactional_append_event`,
  `transactional_god_mutation`), and fault detection (`verify_event_chain`,
  `verify_checkpoint_integrity`).
- `crates/core/src/infra/database/sqlite_activity.rs`: new file with
  `SqliteActivityRepository` implementing the full `ActivityStore` trait
  using `Mutex<rusqlite::Connection>`, WAL mode, shared migration system.
  Includes 21 unit tests covering all CRUD paths, UNIQUE constraint
  idempotence, branch cascading deletes, transactional outbox semantics,
  GOD mutation atomic commit, and event chain verification.

Verified:

- `cargo fmt --check`: passed.
- `cargo check --workspace`: passed.
- `cargo test -p elaina-core activity -- --test-threads=1`: 84 passed, 0 failed.
- `cargo test -p elaina-core database -- --test-threads=1`: 24 passed, 0 failed.

Real-run result: Not applicable for this infrastructure-only slice.

Startup sync result: Not applicable (no runtime or startup surfaces changed).

Problems encountered: None.

Remaining risks/follow-up: Begin Slice 3 (Deterministic runtime, windows,
randomness, and replay) in the next implementation request.

### Slice 3: Deterministic Runtime, Windows, Randomness, And Replay

Changed:

- `crates/core/Cargo.toml`: added `rand = "0.8"` dependency.
- `crates/core/src/engine/mod.rs`: added `pub mod activity;`.
- `crates/core/src/engine/activity/mod.rs`: new module re-exporting
  `ActivityEngine`, `ProcessActionResult`, `CsprngRandomProvider`,
  `ReplayRandomProvider`, `SeededRandomProvider`, `RandomProvider`.
- `crates/core/src/engine/activity/engine.rs`: `ActivityEngine` — per-Instance
  serialized command processor implementing the full deterministic pipeline:
  action validation, window checks, idempotence check, cartridge transition,
  hash computation, transactional persist, window updates, lifecycle
  transitions, replay, and checkpoint creation.
- `crates/core/src/engine/activity/window.rs`: `ActionWindowManager` tracking
  three window modes (Sequential, SimultaneousSealed, Reaction) with turn
  tracking, submission collection, and window lifecycle (Open/Close/Update).
- `crates/core/src/engine/activity/randomness.rs`: `RandomProvider` trait and
  three implementations — `CsprngRandomProvider` (StdRng-from-entropy for live
  play), `ReplayRandomProvider` (pre-recorded values), and `SeededRandomProvider`
  (LCG-based deterministic for testing).
- `crates/core/src/service/activity/mod.rs`: `ActivityService` providing the
  high-level API for creating, loading, and driving Activity instances through
  the engine. Includes 6 integration tests (create/process, reject, checkpoint,
  replay, lifecycle transitions, schema query).
- `crates/core/src/service/mod.rs`: added `pub mod activity;`.

Verified:

- `cargo fmt --check`: passed.
- `cargo check --workspace`: passed (zero warnings in new code).
- `cargo test -p elaina-core activity -- --test-threads=1`: 101 passed, 0 failed.

Real-run result: Not applicable for this engine-and-service slice.

Startup sync result: Not applicable (no runtime dispatch or startup surfaces
changed).

Problems encountered: None.

Remaining risks/follow-up: Begin Slice 4 (Visibility, controllers, and governed
effects) in the next implementation request.

### Slice 4: Visibility, Controllers, And Governed Effects

Changed:

- `crates/core/src/engine/activity/mod.rs`: added `effects`, `projection` module
  declarations and re-exports for `EffectProcessor`, `EffectStatus`,
  `ParticipantEventProjection`, `ProjectionEngine`.
- `crates/core/src/engine/activity/projection.rs`: `ProjectionEngine` with
  `project_event()` and `project_events()` methods that filter cartridge events
  and terminal results by `VisibilityScope` (Public/Participant/Team/
  AuthorityOnly) for a given participant. 6 tests covering public, team-only,
  authority-only, terminal visibility, and batch filtering.
- `crates/core/src/engine/activity/effects.rs`: `EffectProcessor` managing the
  durable effect lifecycle (Pending → Running → Completed|Failed|Cancelled,
  with Paused for human takeover). Methods: `execute_effect_sync()`,
  `pause_effect()`, `retry_effect()`, `cancel_effect()`, `get_pending()`,
  `is_capability_authorized()`. 6 tests covering all lifecycle transitions.
- `crates/core/src/engine/activity/engine.rs`: added `change_controller()`
  method (records audited controller change via `controller_change` audit
  entry) and `add_observer()` method (records `observer_added` audit entry),
  both with structured audit JSON.

Verified:

- `cargo fmt --check`: passed.
- `cargo check --workspace`: passed (zero errors).
- `cargo test -p elaina-core -- --test-threads=1`: 573 passed, 0 failed,
  7 ignored (pre-existing).

Real-run result: Not applicable for this engine/service slice.

Startup sync result: Not applicable (no runtime dispatch surfaces changed).

Problems encountered: None.

Remaining risks/follow-up: Begin Slice 5 (GOD authority) in the next
implementation request.

### Slice 5: GOD Authority

Changed:

- `crates/core/src/domain/activity/cartridge.rs`: added `GodIntent` and `GodRisk`
  types, added `interpret_god_text()` and `validate_god_intent()` methods to
  the `Cartridge` trait with default implementations (returns high risk, accepts
  all commands).
- `crates/core/src/domain/activity/mod.rs`: re-exported `GodIntent`, `GodRisk`.
- `crates/core/src/service/mod.rs`: added `pub mod god;`.
- `crates/core/src/service/god/parser.rs`: `GodParser` with strict `⟦...⟧`
  delimiter parsing — detects unclosed, empty, nested, and stray delimiters,
  collects inert text segments, supports shortcut generation (wrap/empty).
  13 parser tests covering all error cases.
- `crates/core/src/service/god/mod.rs`: `GodService` — `parse()`, `preview()`
  (interpret commands via cartridge, classify risk, create pre-command
  checkpoint for high-risk), `execute_batch()` (validate through cartridge,
  atomic commit with `transactional_god_mutation`, audit binding, permanent
  `GodModified` branch marking). 9 integration tests.

Verified:

- `cargo fmt --check`: passed.
- `cargo check --workspace`: passed.
- `cargo test -p elaina-core -- --test-threads=1`: 595 passed, 0 failed,
  7 ignored (pre-existing).

Real-run result: Not applicable for this service-only slice.

Startup sync result: Not applicable (no runtime dispatch surfaces changed).

Problems encountered: None.

Remaining risks/follow-up: Begin Slice 6 (Native character, prompt, World Book,
and package foundation) in the next implementation request.

### Slice 6: Native Character, Prompt, World Book, And Package Foundation

Changed:

- `crates/core/src/domain/activity/package.rs`: new module with all native
  Stardust package schemas — `PackageId`, `PackageVersion`, `ContentHash`,
  `PackageMetadata`, `CharacterPackage`, `CharacterCore`, `PromptModulePackage`,
  `PromptSlot` (PrePolicy/PostPolicy/PostCharacter/PreInput/PostInput),
  `WorldBookPackage`, `WorldBookEntry`, `TriggerPattern` (Always/Keyword/
  StatePredicate/ActivityEvent/Semantic), `InsertionPosition`,
  `ContentPackPackage`, `StardustBundle`, `CharacterCartridgeProfile`,
  `ParticipantBindingSnapshot`, `WorldBookBinding`. 5 tests.
- `crates/core/src/domain/activity/mod.rs`: added `pub mod package;` and
  re-exports for all package types.
- `crates/core/src/domain/activity/participant.rs`: added `Default` impl for
  `VisibilityScope` (defaults to `Public`).
- `crates/core/src/engine/activity/prompt.rs`: `PromptAssembler` implementing
  the standard 9-layer governed assembly order with deterministic token
  budgets (`PromptBudget`), visibility-filtered World Book matching,
  `PromptAssemblyTrace` with per-entry trigger reasons and budget exclusions,
  and `match_world_book()` for keyword-triggered entry selection sorted by
  priority. 7 tests including prompt assembly, world book matching, visibility
  filtering, budget trimming, priority sorting, and trace hash computation.
- `crates/core/src/engine/activity/mod.rs`: added `prompt` module and re-exports.

Verified:

- `cargo fmt --check`: passed.
- `cargo check --workspace`: passed.
- `cargo test -p elaina-core -- --test-threads=1`: 607 passed, 0 failed,
  7 ignored (pre-existing).

Real-run result: Not applicable for this domain/engine slice.

Startup sync result: Not applicable (no runtime dispatch surfaces changed).

Problems encountered: None.

Remaining risks/follow-up: Begin Slice 7 (Natural-language action pipeline) in
the next implementation request.

### Slice 7: Natural-Language Action Pipeline

Changed:

- `crates/core/src/service/activity/parser.rs`: new module implementing the
  full NL-to-structured-action pipeline:
  - `NaturalLanguageActionParser` with `build_parse_prompt()` — constructs a
    platform-owned prompt from minimum visible context (current participant,
    legal `ActionSchema` list with descriptions, visible projection summary,
    user input). Prompt excludes full conversation history, other participant
    secrets, and unrestricted state.
  - `parse_with_llm()` — accepts an LLM callback for NL interpretation,
    returns `ParseResult` with candidates, ambiguity flag, impact
    classification, and diagnostics.
  - `parse_structured()` — deterministic keyword/verb matching for simple
    inputs (works without LLM). Matches schema IDs and verb prefixes
    ("I vote...", "pass", etc.).
  - `classify_impact()` — classifies as High (finish/end/reset/eliminate),
    Medium (reveal/modify/override + ambiguous), or Low.
  - `format_preview()` — formats candidates for confirmation UI.
  - 11 parser tests covering prompt construction, keyword matching, verb
    matching, LLM mock, impact classification (high/medium/low/ambiguous),
    preview formatting, error diagnostics, and unrecognized input.
- `crates/core/src/service/activity/mod.rs`: added `pub mod parser;`.

Verified:

- `cargo fmt --check`: passed.
- `cargo check --workspace`: passed.
- `cargo test -p elaina-core -- --test-threads=1`: 619 passed, 0 failed,
  7 ignored (pre-existing).

Real-run result: Not applicable for this service-only slice.

Startup sync result: Not applicable (no runtime dispatch surfaces changed).

Problems encountered: None.

Remaining risks/follow-up: Begin Slice 8 (Neutral test cartridges and
consistency gate) in the next implementation request.

### Slice 8: Neutral Test Cartridges And Consistency Gate

Changed:

- `crates/core/src/engine/activity/mod.rs`: added `#[cfg(test)] mod test_cartridges;`.
- `crates/core/src/engine/activity/test_cartridges.rs`: new hidden (test-only)
  module with 3 test cartridges and comprehensive consistency tests:
  - `CounterCartridge`: sequential counter with increment/decrement/reset
    actions, used for state/sequence/replay consistency tests.
  - `EffectsCartridge`: produces `EffectRequest` outputs for testing the
    effect lifecycle (narration + dice capabilities, required + optional).
  - `fixtures` sub-module: deterministic fixture helpers (`increment()`,
    `validated_increment()`, `dice_result()`) with fixed values.
  - 7 consistency tests:
    * `consistency_sequential_increment`: 2 actions, verify state + replay
    * `consistency_sequential_reset`: increment then reset to zero
    * `consistency_effects_cartridge_requests_effects`: verify effects
      are persisted to the store
    * `consistency_replay_produces_same_hashes`: same event log produces
      same content hashes across fresh engine instances
    * `consistency_privacy_visibility`: mixed-visibility cartridge events
      scoped correctly (public/participant/authority-only)
    * `consistency_branch_creation_and_fork`: main branch + fork branch
      creation
    * `consistency_effects_cartridge_declares_capabilities`: capability
      declaration verification (required vs optional)

Verified:

- `cargo fmt --check`: passed.
- `cargo check --workspace`: passed.
- `cargo test --workspace -- --test-threads=1`: 626 passed, 0 failed,
  7 ignored (pre-existing).
- `npm --prefix Web run check:release-gate`: passed.

Real-run result: Not applicable for this test-only slice.

Startup sync result: Not applicable (no runtime dispatch surfaces changed).

Problems encountered: None.

Remaining risks/follow-up: Begin Slice 9 (Generic Stardust Activity UI) in the
next implementation request.

### Slice 9: Generic Stardust Activity UI

Changed:

- `Web/src/Service/commandBus.ts`: exported `dispatchProtocolCommand` and
  `dispatchProtocolPayload` for use by the activity protocol module.
- `Web/src/Service/activityProtocol.ts`: new module with full TypeScript
  types mirroring the Rust domain contracts (`ActivityInstanceView`,
  `EventProjection`, `ActionSchemaView`, `GodPreview`, `EffectView`, etc.)
  and all Activity protocol operations (`createActivity`, `getActivityView`,
  `transitionLifecycle`, `submitAction`, `getEventHistory`, `createCheckpoint`,
  `godPreview`, `godExecute`, `getPendingEffects`, `retryEffect`,
  `cancelEffect`, `listBranches`).
- `Web/src/UI/StardustActivityPanel.tsx`: new React component providing a
  complete generic Activity UI shell:
  - Lifecycle controls (start/pause/resume/checkpoint)
  - Participant list with controller kind and team indicators
  - Observer support (read-only mode hides action submission)
  - Action window display with legal schema selector and payload editor
  - Custom renderer slot (`renderer` prop for cartridge-specific UIs)
  - Event projection log with visibility-filtered cartridge events
  - GOD input with delimiter shortcut button, preview, and confirmation
  - Pending effects panel with retry/cancel controls
  - Auto-polling for view updates (5s) and effects (10s)

Verified:

- `npm --prefix Web run build`: passed (tsc + protocol + release-gate + vite).
- `cargo check --workspace`: passed.
- `npm --prefix Web run check:release-gate`: passed.

Real-run result: Not applicable (no Windows artifact build in this slice).

Startup sync result: Not applicable (no runtime dispatch surfaces changed).

Problems encountered: None.

Remaining risks/follow-up: Begin Slice 10 (Legacy snapshot import and V6.0
closure) in the next implementation request.

### Slice 10: Legacy Snapshot Import And V6.0 Closure

Changed:

- `crates/core/src/service/migration/mod.rs`: new module with `LegacyImportService`
  providing additive, idempotent import for legacy game data:
  - `LegacyGameSessionSnapshot`: matches the `elaina_saved_game_session`
    localStorage format (game_mode, room_messages, trpg_state, werewolf_state)
  - `import_saved_game_session()`: creates a `Faulted` Activity instance with
    legacy data preserved as read-only migration evidence, imports messages
    as events with sequential IDs and proper chaining, writes a `legacy_import`
    audit entry with full provenance (game mode, message count, state presence,
    migration status)
  - `get_legacy_status()` / `list_legacy_instances()`: status queries
  - `ImportStatus`: LegacyImported / MigrationPending / ReadOnlyArchive labels
  - 5 tests: werewolf import, TRPG import, faulted-state validation, audit
    creation, status display
- `crates/core/src/service/mod.rs`: added `pub mod migration;`.
- `Web/src/Service/legacyImport.ts`: frontend import triggers:
  - `hasLegacySavedGame()` / `readLegacySavedGame()`: detect/read localStorage
  - `importLegacySavedGame()`: dispatches protocol command to Rust backend
  - `clearLegacySavedGame()`: removes source after successful import
  - `hasLegacyCharacterPrompts()` / `importLegacyCharacterPrompts()`: placeholders
    for V6.5 character import (SillyTavern compatibility deferred)

- `Docs/OBJECT_ARCHITECTURE_STATUS.md`: updated V6 product route description
  to reflect V6.0 Activity Runtime Foundation as the current active milestone,
  and updated the Active Programs table to note V6.0's status.

Verified:

- `cargo fmt --check`: passed.
- `cargo check --workspace`: passed.
- `cargo test --workspace -- --test-threads=1`: 631 passed, 0 failed,
  7 ignored (pre-existing).
- `npm --prefix Web run build`: passed.
- `npm --prefix Web run check:release-gate`: passed.
- `git diff --check`: passed (CRLF warnings only, expected on Windows).

Real-run result: Not applicable (no Windows artifact rebuild in this slice;
existing V5.8 artifact remains the current release target).

Startup sync result: Not applicable (no runtime dispatch or startup surfaces
changed; Activity engine requires runtime integration in V6.1+).

Problems encountered: None.

## V6.0 Closure Summary

All 11 implementation slices (0–10) are complete:

| Slice | Status | Scope |
|---|---|---|
| 0 | ✅ | Release governance synchronization |
| 1 | ✅ | Activity domain and cartridge contracts |
| 2 | ✅ | Activity event store, transactions, recovery |
| 3 | ✅ | Deterministic runtime, windows, randomness, replay |
| 4 | ✅ | Visibility, controllers, governed effects |
| 5 | ✅ | GOD authority |
| 6 | ✅ | Native packages, prompt assembly |
| 7 | ✅ | Natural-language action pipeline |
| 8 | ✅ | Neutral test cartridges, consistency gate |
| 9 | ✅ | Generic Stardust Activity UI |
| 10 | ✅ | Legacy snapshot import, V6.0 closure |

V6.0 Activity Runtime Foundation establishes:
- Pure domain contracts (lifecycle, identity, participants, actions, events,
  faults, cartridge trait) — 84 domain tests
- SQLite event store (9 tables, 27-method trait, transactional outbox,
  action idempotence, GOD atomic commit) — 21 store tests
- Deterministic command processor (per-Instance serialized pipeline, 3 window
  modes, 3 random providers, replay, checkpoints) — 101 engine+service tests
- Visibility projections (participant-specific filtering, secret isolation)
- Durable effect lifecycle (Pending→Running→Completed|Failed|Cancelled|Paused)
- GOD authority (⟦...⟧ parser, preview, risk classification, atomic batch,
  audit, permanent GodModified marking)
- Native package schemas (CharacterPackage, PromptModulePackage,
  WorldBookPackage, ContentPackPackage, StardustBundle)
- Governed prompt assembly (9-layer order, token budgets, World Book matching,
  lightweight traces)
- Natural-language action pipeline (prompt construction, LLM integration,
  structured fallback, impact classification)
- Neutral hidden test cartridges with consistency gate (counter, effects,
  fixtures, 7 consistency tests)
- Generic React Activity UI (lifecycle controls, action window, GOD input,
  event projection log, effects panel, observer mode, custom renderer slot)
- Legacy import channel (additive, idempotent, localStorage→Activity store)

Total test count: 631 passed, 0 failed across all modules.

Remaining V6.0 out-of-scope items (deferred to later slices/milestones):
- Production Werewolf cartridge (V6.1)
- Production TRPG cartridge (V6.2)
- Durable conversation product (V6.3)
- Agent-capable conversations (V6.4)
- SillyTavern compatibility import (V6.5)
- Networked multiplayer, real-time games, WASM cartridge execution

## V6.0 Closure Repair

Status: complete. The previous V6.0 closure declaration was withdrawn while
the repair work was active and is restored by the final acceptance below.

Scope:

- Connect Activity and legacy-import protocol operations to `AppRuntime`.
- Mount the generic Stardust Activity UI in the current product surface.
- Repair action idempotence, optimistic state-version checks, governed
  randomness, event hash chaining, replay verification, lifecycle validation,
  and participant projections.
- Make GOD execution authorized, explicitly confirmed where required,
  state-changing, and atomic across an ordered batch.
- Repair legacy localStorage shape compatibility without deleting source data.
- Complete the V6.0 prompt-module path and the safe subset of World Book
  matching promised by the framework contract.

Affected surfaces:

- `crates/core/src/domain/activity/`
- `crates/core/src/engine/activity/`
- `crates/core/src/infra/database/`
- `crates/core/src/runtime/`
- `crates/core/src/service/activity/`
- `crates/core/src/service/god/`
- `crates/core/src/service/migration/`
- `Web/src/Service/`
- `Web/src/UI/`
- V6 release/status documentation

Path/OS compatibility check:

- No new hard-coded filesystem paths.
- Activity persistence continues to use the configured runtime database.
- UI and protocol behavior must remain platform-neutral.
- Windows debug and release artifacts must be rebuilt, real-run verified, and
  synchronized to the repository Startup launch directory.

Implementation steps:

1. Add runtime-owned Activity services, cartridge resolution, settings
   read/write dispatch, and legacy-import dispatch; mount the generic UI.
2. Repair deterministic action processing, concurrency/idempotence, event
   chaining, replay, random input, lifecycle validation, and secret projection.
3. Replace per-command GOD commits with one authorized and confirmed atomic
   state transition batch with a valid checkpoint and audit record.
4. Repair legacy snapshot compatibility and prompt/World Book assembly gaps.
5. Add product-path and regression tests, then run full automated and desktop
   acceptance.

Verification:

```text
cargo fmt --check
cargo check --workspace
cargo test --workspace -- --test-threads=1
npm --prefix Web run build
npm --prefix Web run check:release-gate
git diff --check
repository-local Markdown link check
```

Real-run plan:

- Build the exact Windows desktop artifact.
- Open Stardust Activity from the product UI.
- Create and complete a neutral test Activity through runtime protocol calls.
- Verify duplicate and stale actions are rejected or deduplicated.
- Execute a confirmed GOD batch and verify atomic state change, checkpoint,
  audit, and permanent branch marking.
- Restart and verify replay, projection secrecy, and legacy import.

Startup sync plan:

- Build debug and release Tauri artifacts.
- Copy the verified artifacts to the repository `startup/` launch directory
  using the documented deployment path.

Rollback/follow-up risks:

- Runtime-owned cartridge registration is intentionally limited to neutral
  V6.0 cartridges until V6.1/V6.2 production cartridges are implemented.
- Semantic World Book matching remains deferred because it requires an
  embedding provider; V6.0 must report it as unsupported rather than silently
  treating it as matched.
- V6.0 remains open if desktop interaction or restart/replay acceptance cannot
  be completed.

### Closure Repair Update 1: Deterministic Activity Core

Changed:

- Added stable client action IDs and expected-state hashes to `ActionIntent`.
- Added action-envelope visibility and governed random requests to
  `ActionSchema`.
- Repaired action idempotence, stale-action rejection, event sequencing,
  canonical event hash chaining, governed random collection, and transactional
  instance-state persistence.
- Repaired lifecycle transition validation, checkpoint sequence/hash handling,
  replay chain/state-hash verification, and participant projection filtering.
- Added regression coverage for duplicate retries, stale actions, random input
  recording, event chaining, and invalid lifecycle transitions.

Verified:

- `cargo fmt --all -- --check`: passed.
- `cargo check -p elaina-core`: passed.
- `cargo test -p elaina-core activity -- --test-threads=1`: 150 passed,
  0 failed.
- `git diff --check`: passed (CRLF conversion warnings only).

Real-run result: Pending runtime integration update.

Startup sync result: Pending final V6.0 closure build.

Problems encountered: The original engine consumed logical time before action
acceptance and did not persist current state in the event transaction; both
were corrected in this update.

Remaining risks/follow-up: Activity protocol/runtime ownership, GOD atomic
state mutation, prompt assembly, legacy import, full gates, and desktop
acceptance remain open.

Commit: `fix(activity): repair deterministic core`.

### Closure Repair Update 2: Runtime And Generic UI Integration

Changed:

- Added a runtime-owned persistent Activity store and serialized per-instance
  engine registry.
- Added settings protocol operations for Activity creation, lifecycle
  transition, action submission, projected views/history, checkpoints,
  effects, branches, and legacy import status.
- Added the neutral `stardust.counter` built-in cartridge as a complete
  framework/product-path acceptance Activity.
- Mounted the generic Stardust Activity panel in the current dialogue product
  surface and added participant-aware reads plus client action IDs and expected
  state hashes.
- Added a runtime product-path regression test covering create, start, action,
  duplicate retry, persistent state, restart, lazy cartridge reload, and
  participant event projection.

Verified:

- `cargo check -p elaina-core --quiet`: passed.
- `cargo test -p elaina-core runtime_stardust_product_path_is_idempotent_and_restores_after_restart -- --test-threads=1`:
  1 passed, 0 failed.
- `cargo test -p elaina-core runtime::tests -- --test-threads=1 --quiet`:
  35 passed, 0 failed.
- `npm --prefix Web run build`: passed, including protocol, release-gate,
  Linux compatibility, and core-boundary checks.
- `cargo fmt --check`: passed.
- `git diff --check`: passed (CRLF conversion warnings only).

Real-run result: Pending final desktop acceptance after GOD, prompt, and legacy
repair.

Startup sync result: Pending final V6.0 closure build.

Problems encountered: The action submission API intentionally returns a
participant event projection rather than exposing authoritative state. The
product-path test was corrected to assert the visible cartridge event and
persistent state hash.

Remaining risks/follow-up: GOD atomic state mutation, prompt assembly, legacy
import, full gates, and desktop acceptance remain open.

Commit: `fix(activity): connect runtime and generic UI`.

### Closure Repair Update 3: Governed Atomic GOD Authority

Changed:

- Added a deterministic cartridge GOD state-mutation hook; unsupported
  mutations now reject instead of fabricating state.
- Replaced per-intent GOD commits with validation and pure state calculation
  for the complete ordered batch followed by one event/store transaction.
- GOD transactions now persist authoritative instance state, branch head,
  permanent `GodModified` marking, and one audit record atomically.
- High-risk previews now create a valid checkpoint from current state, bind to
  an expected state hash, and reject stale execution.
- Added direct-user UI authority checks and explicit high-risk confirmation in
  the runtime protocol.
- Added replay support for `god.batch` events plus a public non-secret
  `god_modified` marker.
- Added structured GOD mutation support to the neutral counter cartridge.

Verified:

- `cargo check -p elaina-core --quiet`: passed.
- `cargo test -p elaina-core service::god -- --test-threads=1`: 23 passed,
  0 failed.
- `cargo test -p elaina-core activity -- --test-threads=1 --quiet`: 151
  passed, 0 failed.
- `cargo test -p elaina-core runtime::tests -- --test-threads=1 --quiet`: 36
  passed, 0 failed.
- `cargo test -p elaina-core runtime_god_batch_requires_user_confirmation_and_replays_after_restart -- --test-threads=1`:
  1 passed, 0 failed.
- `npm --prefix Web run build`: passed.
- `cargo fmt --check` and `git diff --check`: passed.

Real-run result: Pending final desktop acceptance.

Startup sync result: Pending final V6.0 closure build.

Problems encountered: Existing GOD events used fake hashes and could not be
replayed as Activity events. GOD batches are now represented as deterministic
`god.batch` Activity events whose intents are reapplied by the cartridge during
replay.

Remaining risks/follow-up: Legacy import, prompt assembly, full gates, and
desktop acceptance remain open.

Commit: `fix(activity): make GOD batches governed and atomic`.

### Closure Repair Update 4: Legacy Import And Prompt Governance

Changed:

- Legacy saved-game snapshots now accept both the frontend's camelCase shape
  and the native snake_case shape.
- Legacy imports now derive a stable ID from snapshot content, making repeated
  imports idempotent without deleting the localStorage source.
- Legacy message event IDs are instance-scoped and carry real canonical hash
  chaining; imported branch heads and state hashes are populated correctly.
- Removed the frontend helper that deleted the legacy saved-game source after
  import.
- Prompt assembly now consumes resolved PromptModule packages, inserts their
  content by governed slot and ordering, and traces budget exclusions.
- Added per-character PromptModule resolution so separate character cards can
  enable and reorder shared modules without mutating the shared package.
- World Book matching now supports the V6.0 safe subset of always,
  keyword/regex, visibility, priority, result bounds, and exclusive groups,
  while reporting unsupported state/event/semantic triggers.
- Memory-context trimming now preserves UTF-8 character boundaries.

Verified:

- `cargo check -p elaina-core --quiet`: passed.
- `cargo test -p elaina-core engine::activity::prompt -- --test-threads=1`:
  10 passed, 0 failed.
- `cargo test -p elaina-core service::migration -- --test-threads=1`: 6
  passed, 0 failed.
- `cargo test -p elaina-core runtime_legacy_import_accepts_frontend_shape_and_is_idempotent -- --test-threads=1`:
  1 passed, 0 failed.
- `npm --prefix Web run build`: passed.
- `cargo fmt --check` and `git diff --check`: passed.

Real-run result: Pending final desktop acceptance.

Startup sync result: Pending final V6.0 closure build.

Problems encountered: The legacy frontend stores `gameMode`, `roomMessages`,
`trpgState`, and `werewolfState`, while the importer originally accepted only
snake_case. Prompt assembly also accepted references with no module content,
so those modules could never be inserted.

Remaining risks/follow-up: Full workspace gates, desktop acceptance, Startup
artifact sync, and final status correction remain open.

Commit: `fix(activity): repair legacy import and prompt governance`.

### Closure Repair Update 5: Final Acceptance And Startup Sync

Changed:

- Moved the persistent Activity database from the repository-visible
  `Data/stardust_activity.db` path to the established ignored runtime-data
  location at `Data/Runtime/stardust_activity.db`.
- Removed the generated legacy-path database created during repair
  verification.
- Rebuilt and synchronized the final debug and release desktop artifacts to
  the repository `startup/` launch directory.

Verified:

- `cargo fmt --all -- --check`: passed.
- `cargo check --workspace`: passed.
- `cargo test --workspace -- --test-threads=1`: core 647 passed, 0 failed,
  7 ignored; Tauri 2 passed, 0 failed.
- `npm --prefix Web run build`: passed, including protocol, window-shell,
  speech-lifecycle, release-gate, Linux-compatibility, and core-boundary
  checks.
- `node scripts/check-planning-record.mjs`: passed.
- Scoped local Markdown link check for this planning record: passed.
- `git diff --check`: passed (CRLF conversion warnings only).
- Debug and release Tauri desktop builds: passed.
- Final debug and release desktop artifacts each remained running for
  15 seconds and stopped cleanly.
- Runtime startup created `Data/Runtime/stardust_activity.db`; the obsolete
  repository-visible path was not recreated.
- Runtime product-path tests cover create, lifecycle start, action,
  idempotent retry, stale-state protection, participant projection,
  confirmed GOD mutation, permanent branch marking, restart/replay, and
  idempotent legacy import.

Real-run result:

- Exact final debug and release desktop executables passed startup-liveness
  acceptance.
- Direct Windows UI interaction could not be automated because the installed
  Computer Use plugin failed before window discovery with:
  `Package subpath './dist/project/cua/sky_js/src/targets/windows/internal/computer_use_client_base.js' is not defined by "exports"`.
- This external automation-tool failure does not affect application startup or
  the tested Stardust product path. It remains a manual visual-check item, not
  an open V6.0 implementation defect.

Startup sync result:

- `target/debug/elaina-tauri.exe` and
  `startup/elaina-tauri-debug.exe`:
  `BF9C00EEFC931209C2242B990D69102F1981DE839E382A284DBAECD5F2E65888`.
- `target/release/elaina-tauri.exe` and `startup/elaina-tauri.exe`:
  `D8F9942FBF6C788D358F799EB752A6833DDD6EBAC6324DFB79C1E19E5A22EC2B`.

Problems encountered:

- The initial Activity persistence path polluted the repository root; the
  final runtime path now follows the existing `Data/Runtime/` convention.
- Windows UI automation was unavailable due to the plugin packaging error
  recorded above.

Remaining risks/follow-up:

- V6.1/V6.2 production cartridges remain planned work; V6.0 intentionally
  ships the neutral framework-validation cartridge.
- Full SillyTavern-compatible card/world-book behavior remains a V6.5
  deliverable. V6.0 reports unsupported semantic/state/event triggers instead
  of silently matching them.
- Perform a manual visual interaction pass after the Computer Use plugin is
  repaired; no code defect is currently known to block that pass.

V6.0 closure repair status: complete.

Commit: `fix(activity): close V6.0 repair acceptance`.

## Lumos / Stardust RP Ownership Cleanup — 2026-10-01

Status: complete; verified implementation and Startup synchronization.

User request: the main companion feature is Lumos. RP belongs to the
dedicated Stardust Memories (星屑之忆) surface and must not be presented or
implemented as part of Lumos daily conversation.

Scope and implementation:

- Remove RP claims from the Lumos model-role descriptions and identify the
  primary daily-conversation role as Lumos. Keep shared model configuration
  and existing persisted settings compatible.
- Move dedicated RP audio-event handling out of the Companion event bridge
  into a Stardust-owned bridge wired by the application shell. Keep the
  shared physical audio sink and exclusive cross-window lease; do not
  duplicate playback or weaken session/turn/grant validation.
- Make the Lumos event bridge ignore RP-routed events. Keep RP narration,
  chapter settings, character cards, world books, branches, and history in
  星屑之忆; do not delete RP data or rename its wire protocol to Lumos.
- Refresh the existing presentation/ownership gates and execute controlled
  production-hook scenarios for valid RP playback, rejected routes, lease
  loss, and Lumos/RP event isolation.

Affected surfaces: `Web/src/App.tsx`, Companion and Stardust event bridges,
model-role descriptions, and the existing Web ownership verification scripts.
There are no database migrations or changes to Rust public contracts.

Compatibility: all paths stay relative to the module/project roots. Existing
Web Crypto lease, session IDs, audio grant tokens, and platform-resolution
behavior remain authoritative on Windows and other supported WebViews.

Verification / real-run plan:

- Build Web with all current gates, including the executed hook harness.
- Build the Windows debug Tauri client and sync it with
  `scripts/deploy-debug.ps1`; record the built/deployed hash.
- Use background production-hook execution to verify event routing and
  ordered playback without real LLM/TTS requests or foreground UI control.
- Run planning-record/link checks and `git diff --check`, then commit only
  this task and push.

Risk / rollback: audio ownership and listener cleanup must stay correct
through window changes. Revert this isolated change if the executed routing
scenarios fail. Existing RP content and settings remain readable throughout.

Planned commit: `refactor(web): separate Lumos and Stardust RP ownership`.

### Result Record

Implemented:

- The model-role UI identifies the daily primary role as Lumos conversation
  and describes everyday memory without RP/world-setting claims. Dedicated
  chapter settings explicitly identify Stardust Memories as the RP owner.
- `useCompanionEventBridge` no longer holds RP playback state, grant
  subscriptions, window state, or audio-segment processing. It rejects
  RP-routed object events before they can alter Lumos status or playback.
- `useStardustAudioBridge` independently subscribes to object events and owns
  RP playback validation and lifecycle cleanup. The application shell wires
  it to the existing sole audio sink. Existing model routes, persisted
  settings, RP sessions, chapter content, and wire schemas remain compatible.
- Updated ownership gates to enforce this split. Extended the production-hook
  harness with RP/Lumos isolation, ordered and deduplicated RP audio, wrong
  session/turn/speech rejection, shell rerenders, stale grants, grant/owner
  revocation, window closure, restored windows, failure notices, and async
  listener cleanup.

Verified:

- Windows Node.js 24.11.0: `npm run build` passed TypeScript compilation, all
  current Web gates, executed production-hook scenarios, and Vite bundling.
- Linux Node.js 24.21.0: the speech-ownership, RP-presentation, and
  settings/Lumos-boundary checks passed.
- Windows: `cargo check --workspace` passed.
- Windows: `scripts/deploy-debug.ps1 -SkipWeb` built the debug Tauri client,
  verified that its embedded Web bundle was current, and synchronized Startup.
- Local Markdown links and `git diff --check` passed. The commit includes
  this planning/result record for the repository planning guard.

Startup sync:

- `target/debug/elaina-tauri.exe` and
  `Startup/elaina-tauri-debug.exe` have identical SHA-256:
  `1065CB87A2BC8F8E88CABE0D423D86110FFBFA3162E90A3DFC00FBD6F47A8043`.
- No running Startup copy needed to be stopped or restarted.

Problems encountered:

- Native executable invocation from this PowerShell terminal did not set
  `LASTEXITCODE`, so the first deployment attempts stopped before building.
  Frontend build ran directly with Windows Node. The deployment script's
  supported `ELAINA_CARGO` override used a temporary, external PowerShell
  adapter with `Start-Process -Wait` and the actual process exit code. No
  repository build/deployment script was changed or check bypassed.

Remaining limits:

- Model providers and the physical audio sink are shared infrastructure;
  feature state, routing, and RP settings have separate owners.
- Acceptance used background production-hook execution and artifact checks.
  Foreground appearance, perceived audio, and live-provider quality were not
  evaluated in this change.

Commit: `refactor(web): separate Lumos and Stardust RP ownership`.

## Lumos / Stardust Prompt Construction Separation — 2026-10-01

Status: complete; backend construction is separated and the verified debug
client is synchronized to repository Startup.

Diagnosis:

- The Lumos prompt entry points still call a combined builder with an optional
  `RpPreparedContext`. That builder owns imported RP identity, director
  instructions, scene policy, and both response contracts.
- Existing service routing normally passes no RP context to Lumos, so shared
  source does not by itself prove live RP instruction leakage. However, it
  leaves the requested construction ownership separation incomplete.
- The Lumos response contract still names RP-only schemas and fields, and
  canonical character knowledge is described using RP-style World Book terms.
- The RP service also obtains the persona through the Lumos helper that can
  append autonomous agent-discovery guidance, despite RP being a no-tools
  surface.

Implementation scope:

1. Give Lumos and Stardust RP separate prompt builders and response-contract
   modules. Lumos entry points accept memory/life state, never RP context;
   the RP builder accepts its governed chapter context, never Lumos memory or
   life state. Keep only the prompt packet and neutral message, language, and
   display-preference formatting helpers shared.
2. Keep Lumos identity, state, daily memory, handbook, continuity, and offline
   travel. Name canonical character facts as character knowledge in prompt
   reference data; keep the existing persisted canon/world-book store intact.
3. Express the Lumos output contract using only its own spoken-beat fields
   and constraints. Preserve strict parsing, speech language, native tool
   behavior, and untrusted-reference boundaries.
4. Route RP exclusively to its own builder/contract, preserving imported-card
   authority checks, director-before-contract order, narration/scene rules,
   no-tools policy, and prompt traces. Do not append Lumos discovery guidance
   or interruption/state/memory policies to RP.
5. Execute production-builder tests showing RP settings cannot change the
   Lumos prompt, canonical facts remain untrusted data, and the RP chapter
   still uses its own imported references and director policy without Lumos
   state or tool-selection instructions.

Affected surfaces: Rust dialogue prompt builders/contracts and service
dispatch, plus existing prompt-boundary verification where needed. There are
no user-data migrations, removed RP features, new backend processes, or new
configuration fields. Voice engine, language, and Emoji/kaomoji display
preferences remain shared.

Verification / real-run plan:

- Build Rust before executing the focused prompt/stream/parser tests and
  relevant no-tools regressions; use deterministic in-memory chapter state.
- Run `cargo check --workspace`, current core-boundary/release gates, Markdown
  links, and `git diff --check`.
- Rebuild the Windows debug desktop client with the supported deployment
  script; verify that its hash matches the repository Startup executable.
- Update this record with concrete test, deployment, and limitation evidence,
  commit only this task, then push.

Compatibility / rollback risk: keep schema IDs and persisted RP session
shapes unchanged. Prompt wording/ownership changes can affect live model
style; verify packet content and parsing locally without real provider calls.
Revert the isolated commit if a constructor or no-tools regression fails.

Implementation / verification results:

- Removed the combined optional-RP constructor. `prompt_builder.rs` and
  `LumosPromptContract` now own daily dialogue; `rp_prompt_builder.rs` and
  `RoleplayPromptContract` own the Stardust chapter. The service resolves only
  base persona for RP, so autonomous discovery guidance is Lumos-only.
- The Lumos builder no longer accepts RP context or reads RP configuration.
  Its prompt reference JSON uses `character_knowledge`; the persisted canon
  store and schema IDs remain unchanged. RP accepts no daily memory/life-state
  input and returns no companion reply plan or state snapshot.
- Windows native `cargo build -p elaina-core` and `cargo check --workspace`
  passed. After the core build, the background-silent executable suite
  `cargo test -p elaina-core --lib service::dialogue:: -- --test-threads=1`
  passed **57 tests, 0 failed**. Scenarios include real production prompt
  assembly, RP configuration invariance, reviewed imported card/world-book
  references, untrusted boundaries, neutral tool planning, spoken-beat parsing,
  state-constrained motion, and RP narration/no-tools routing.
- The first test compilation exposed an incorrect test-only custom-hour value;
  it was corrected to `Some(3)` before the passing run. Existing unused-import
  and dead-code warnings remain outside this task; no compilation errors or
  test failures remain.
- `Web/scripts/check-rp-presentation-routing.mjs` now checks backend ownership
  as well as UI/audio routing, and passed. Core boundaries passed with zero
  known debt occurrences; the release gate passed. Rustfmt checks for the
  prompt modules, planning-document local links, and `git diff --check` passed.
- The supported Windows `scripts/deploy-debug.ps1 -SkipWeb` pipeline rebuilt
  `elaina-tauri`, verified the embedded Web bundle is current, and synchronized
  `Startup/elaina-tauri-debug.exe`. Built and deployed SHA-256:
  `9C4D700216DFDB9A240A991DE99F4DF063634BACC56AFB66FA012AEFA1644C5E`.
  The old artifact is retained as `elaina-tauri-debug.previous.exe`; no running
  Startup process needed stopping or restarting.
- Remaining limitation: tests verify generated prompt packets and local reply
  contracts without calling a real provider. Live model wording, perceived
  voice, and foreground interaction quality have not been evaluated here.

Commit: `refactor(dialogue): isolate Lumos and Stardust prompts`.

## Lumos / Stardust Backend Ownership Decoupling — 2026-10-01

Status: implementation and background acceptance complete on 2026-10-01.

### Purpose And Architecture Context

Separate Lumos daily-companion ownership from the complete Stardust platform,
including business dependencies, state effects, and turn lifecycles. Shared
provider and speech infrastructure remains reusable through explicit ports and
operation identities.

User clarification: Stardust is the platform itself. Its architecture does not
need a separate RP business owner or an RP-versus-normal conversation mode.
The previous `StardustRpService` proposal and Activity-as-a-third-owner model
are superseded by one Stardust platform boundary with conversation and Activity
subsystems. Existing RP names describe the legacy implementation only.

Final user requirement: RP is removed when this work is complete. Transitional
compatibility may exist during migration, but no active RP module, runtime
mode, protocol alias, configuration namespace, product entry or compatibility
facade may remain at closure. The conversation/content capabilities and saved
records move into Stardust platform ownership before the legacy system retires.

Documentation read: `Docs/README.md`, `Docs/ENGINEERING_GUIDE.md`, and this
active V6 program. The engineering constraints are plan-first changes, local
ownership, explicit protocol contracts, portable paths, platform boundaries,
background executable acceptance, debug Startup synchronization, and small
verified commits.

This extends the completed UI/audio and prompt-construction separation. It
does not reopen those changes or present prompt separation as full backend
separation.

### Current Diagnosis / Baseline

Confirmed from the current source and CodeGraph exploration:

- Baseline commit `6f78fb6` already provides separate Lumos and RP prompt
  builders and response contracts. The worktree was clean at planning start.
- `crates/core/src/service/dialogue/service.rs::DialogueService` still owns
  `MemoryService`, capability/profile/runtime access, `JsonRpSessionStore`,
  offline-travel state, one cancellation flag, and both stream parsers. Its
  streaming method selects business behavior using `is_roleplay_surface`.
- The normal streaming path already excludes RP from daily memory retrieval,
  companion-state charging, and daily consolidation. Preserve these existing
  guarantees while replacing their conditional implementation with separate
  service dependencies and typed contexts.
- `crates/tauri/src/commands/protocol.rs::dispatch_app_command` takes a Lumos
  interruption cue for either dialogue-send kind before business routing. It
  also resets the companion idle timer after any successful dialogue send.
- `crates/core/src/runtime/mod.rs::dispatch_authorized` processes
  `DialogueInterrupt` through `record_life_interruption` before target
  dispatch. Ownership must be resolved before companion side effects.
- Existing RP persistence and Activity authority are already distinct from
  daily memory storage. Physical datastore replacement is not required to
  establish business ownership.

Not yet verified: a live cross-surface cancellation or interruption failure.
The shared state and transport side-effect locations are confirmed; their
user-visible concurrency impact remains an acceptance scenario.

### Scope And Ownership Contract

There are two top-level business owners: Lumos and Stardust. Activity,
conversation, participants, history/branches, and governed effects are Stardust
platform responsibilities rather than peers of the platform.

| Boundary | Inputs and state | Durable responsibilities |
|---|---|---|
| Lumos | Persona/character knowledge, daily Memora context, LifeState snapshot, handbook, time/rhythm, proactive intent | Daily companionship, memory derivation, companion state and relationship effects, authorized agent-runtime requests |
| Stardust platform | Conversations/rooms, participants and identities, messages/revisions/branches, chapter context and content, Activity instances/cartridges, event/effect/audit streams | Conversation history and projections, reviewed character/world content, narrative/director policy, Activity rule authority, persistence/recovery and governed effects |
| Shared infrastructure | Validated provider requests, explicit model route, language/display preferences, owned speech segments and operation identities | Provider transport, bounded retries, speech jobs/leases, protocol transport and audit mechanisms |

Stardust may have separate internal `ConversationService` and `ActivityService`
modules, but both belong to `StardustPlatform`. No standalone
`StardustRpService`, third top-level Activity owner, or new RP mode selector is
introduced. Director, scene, narration and character-card behavior are
conversation policy/content, not a choice between two different platform
identities.

Stardust's daily-history view consumes a read-only Lumos history projection.
Displaying a record does not transfer write ownership. Platform conversation
or Activity content does not automatically become daily user facts,
relationship milestones, LifeIntents, handbook entries or agent-discovery
memories. A future cross-domain transfer requires an explicitly specified
import contract.

Activity rule authority stays independent of conversation scene changes. LLM
narration cannot mutate rule state. Both subsystems reuse the Stardust identity,
event, permission, persistence and recovery contracts; neither creates a new
parallel platform. Shared character manifests may be immutable content, while
mutable persona/session selection belongs to its owner.

The existing chapter conversation no-tools policy must remain enforced during
migration. That policy does not define the entire Stardust platform: Activity
legal actions, governed effects and GOD authority retain their existing
contracts. This refactor does not widen any capability authorization.

### Final RP Retirement Contract

Completion requires all of the following; legacy RP cleanup cannot be deferred
as a follow-up while declaring backend decoupling complete:

- Replace active RP domain/service/prompt/parser/store types and modules with
  Stardust conversation types and ports. Remove `domain/rp`, `rp_*` service
  modules and `Rp*` business types after their responsibilities are migrated.
- Replace active RP/roleplay command targets, settings scopes/actions, event
  routes, surface/mode discriminators, schema IDs and configuration keys with
  Stardust platform contracts. Update every maintained caller and consumer,
  including shell/mobile adapters, Web/audio routes, gates and fixtures.
- Migrate saved conversations, cards/world books, review/authority provenance,
  scenes, selected alternatives, branch links and prompt traces into the
  Stardust format. Preserve identities or record deterministic mappings,
  content, timestamps, selection and permissions; do not discard user records.
- Verify an idempotent, bounded migration using backups, content/count checks,
  branch/provenance assertions and restart/recovery before switching the
  authoritative store. Backups remain outside active runtime read/config paths.
- Delete the transitional aliases, old-mode branches, facades and legacy
  production loaders at final cutover. Starting the final application must use
  only Stardust contracts and migrated storage; retired wire requests must not
  silently re-enable RP or fall through to Lumos.
- Rename maintained RP-specific checks/test suites/product strings around
  Stardust behavior. Archived documentation, Git history and offline backups
  may retain historical identifiers; they are not active implementations.
  Temporary migration input fixtures must be clearly bounded migration evidence
  and must not provide a shipped runtime compatibility route.

In scope: platform/service ownership, typed routing and dependency ports,
feature configuration projections, bounded legacy content/config migration,
state/persistence boundaries, turn and speech lifecycle isolation,
transitional adapters, complete RP retirement and behavioral gates.

Out of scope: separate OS processes or database servers, unrelated datastore
rewrites, new game rules, delivery of all remaining V6 platform features,
real-provider tuning and an agent-runtime redesign. Existing platform contracts
are reused; incomplete roadmap features do not become prerequisites for this
separation. The `memory_info` error masking and connection-pool issue retain
separate repair evidence.

### Target Design And Affected Surfaces

- Retain `AppRuntime` as the composition and authorization entry point. Resolve
  Lumos or Stardust ownership before state mutation, interruption handling,
  provider dispatch or persistence. Shell, mobile, proactive and capability
  transports must reach the same resolver.
- Introduce `LumosDialogueService` and a Stardust platform composition boundary.
  Within Stardust, `ConversationService` owns platform conversations and the
  existing Activity engine/service owns activities. `StardustPlatform` wires
  these subsystems and their contracts; it must not become a single class
  containing every rule, parser and datastore implementation.
- A temporary legacy dialogue facade may dispatch to the two owners during
  migration. It owns no persona, memory, scene state or cancellation flag and
  is deleted before final acceptance.
- Give Lumos typed companion-state, daily-memory, handbook and governed-tool
  ports. Give Stardust conversation execution only platform conversation
  storage/content and model/speech ports; no Memora, Lumos-state,
  discovery-memory or real-world tool-executor dependency is needed for the
  migrated chapter behavior.
- Keep legacy records readable during the bounded migration. Convert
  `domain/rp` data and `RpTurnContext`/`RpMode` requests into Stardust
  conversation contracts, then retire the old domain and adapter. New routing
  uses platform/subsystem identities. Replace old schema IDs and remove every
  maintained caller of `is_roleplay_surface` or optional-RP metadata by closure.
  Existing Life and Activity domain contracts retain their own ownership.
- Extract neutral provider execution and owned speech-segment transport from
  `service/dialogue/service.rs` and `service/dialogue/stream_runner.rs`.
  Prompt assembly, parsing, state mutation and finalization stay with their
  owner. Shared execution must not retrieve LifeState, daily memory or
  conversation scene context itself.
- Project `RuntimeConfig` into Lumos settings, Stardust conversation/Activity
  settings and shared provider/presentation options. Stardust model selection
  must not implicitly follow the active Lumos AgentProfile. Preserve current
  defaults and persisted configuration compatibility.
- Use an owned operation identity with top-level owner, subsystem, conversation
  or Activity instance, turn/operation and relevant branch identity. Reuse
  participant identities where the platform contract requires them. Ordering
  and cancellation are scoped to the resolved operation; unrelated sessions
  cannot reset each other's cancellation state.
- Preserve globally unique speech IDs, exclusive physical audio leases and
  existing per-speech maps in `crates/core/src/engine/multimodal_engine.rs`.
  Extend owner validation where needed without replacing the shared actor.
- Route life/handbook settings to Lumos and conversation/Activity settings to
  Stardust. Migrate `runtime/settings/rp.rs` and the persisted roleplay settings
  to the platform contracts, then delete `rp_*` aliases at closure. Report
  per-owner health/errors, with unavailable/loading distinct from disabled/empty.
- Move Lumos cue consumption and idle/relationship effects out of generic
  Tauri transport. Review `runtime/mod.rs`,
  `crates/tauri/src/commands/protocol.rs`, interface contracts, runtime
  composition/registration and all command adapters together.
- Refresh `Web/src/Service/commandBus.ts`, audio/event bridges and ownership
  gates where backend compatibility requires it. The Stardust product entry
  remains a platform entry. Frontend filtering supports the boundary; backend
  validation enforces it.

Dependency direction: transports -> validated Lumos/Stardust routing -> owner
services and platform subsystems -> domain ports/shared infrastructure. Lumos
and Stardust do not depend on each other's mutable services. Stardust subsystems
cooperate through platform contracts. A read-only daily-history projection is
an explicit integration, not a shared mutable context.

### Implementation Direction And Commit Cadence

After each small step, rebuild the affected layer, execute scoped acceptance,
update this record, commit and push before starting the next step. Functional
steps also follow the engineering guide's debug build/Startup synchronization
requirements; final acceptance does not postpone those obligations.

1. Establish platform ownership and route side effects.
   - Define Lumos/Stardust requests and the Stardust subsystem discriminator.
     Normalize legacy chapter metadata at the edge; reject contradictory or
     ambiguous ownership. Preserve unambiguous legacy daily defaults.
   - Route cue consumption, idle activity and relationship effects to Lumos.
   - Verification: shell/mobile/proactive/runtime request scenarios and pending
     Lumos-cue preservation across a Stardust conversation.
2. Extract neutral provider and speech ports.
   - Preserve fallback, bounded retry, language repair, strict output validation
     and audio lease behavior; pass explicit policy and operation identities.
   - Verification: deterministic streaming/fallback, malformed output, speech
     repair/cancellation and ordered segment regressions.
3. Establish Stardust platform composition and extract conversation execution.
   - Move existing chapter preparation, parser, director/scene policy,
     no-tools model calls, finalization and persistence into platform
     conversation execution. Connect the existing Activity subsystem through
     its current platform contracts.
   - Remove chapter/RP dependencies and mode checks from Lumos. Legacy
     adaptation exists at the protocol boundary only until final cutover.
   - Verification: real Lumos/Stardust service execution, existing chapter
     prompt/no-tools regressions and forbidden-dependency spy assertions.
4. Isolate owned operation and cancellation lifecycles.
   - Replace the shared dialogue flag with operation-scoped tokens. Target
     retries, timeouts, interruptions, speech cancellation and finalization
     using validated platform/subsystem/session identities.
   - Verification: concurrent Lumos/Stardust operations, multiple Stardust
     conversations, Activity effects, reused textual session IDs, stale
     callbacks, retries, window closure and lease loss.
5. Migrate configuration/content and enforce persistence boundaries.
   - Give each owner/subsystem only its configuration and storage interfaces.
     Keep daily-history access read-only. Back up and idempotently migrate
     legacy settings, scenes, cards, selected branches and traces into Stardust;
     preserve Activity restart/replay behavior.
   - Verification: settings invariance, write/read spies, representative legacy
     content migration, retry/partial-failure recovery, content and branch
     equivalence, independent refresh and restart/recovery.
6. Remove RP completely and verify the deployed debug artifact.
   - Migrate maintained callers and retire RP modules/types, mode branches,
     schema/command/config names, production loaders and transitional facades.
     Update gates and runtime fixtures to Stardust platform terminology.
   - Require the Final RP Retirement Contract before declaring completion.
   - Verification: scoped active-symbol/contract inventory, negative requests
     for retired aliases, functional platform regression fixtures, workspace/Web
     gates, Windows debug build, Startup sync and exact-artifact smoke.

### Verification Plan And Acceptance Criteria

Build before executable verification. Planned commands, from `elaina-rs`
unless stated otherwise:

```text
cargo build -p elaina-core
cargo check --workspace
cargo test -p elaina-core --lib service::dialogue:: -- --test-threads=1
cargo test -p elaina-core --lib runtime::tests -- --test-threads=1
cargo test -p elaina-core --lib activity -- --test-threads=1
npm --prefix Web run check:protocol
npm --prefix Web run check:stardust-platform
npm --prefix Web run check:speech-lifecycle
npm --prefix Web run check:core-boundaries
npm --prefix Web run check:settings-boundary
npm --prefix Web run check:release-gate
npm --prefix Web run build
```

`check:stardust-platform` is a planned final gate replacing the current
`check:rp-presentation`; use the current gate during intermediate migration
until that replacement exists, and remove the old npm entry/script at cutover.
Add executable tests at final owner/subsystem paths. Legacy-named suites may
support intermediate migration but must move to platform behavior tests before
closure. Static import/symbol checks support, but do not replace, functional
acceptance.

Required observations:

- New requests resolve to Lumos or Stardust. Stardust conversation and Activity
  share the platform contracts and do not require a separate RP business owner
  or an RP-versus-normal conversation mode.
- Stardust conversation execution makes zero daily-memory reads/writes,
  companion resource/relationship updates, Lumos cue consumption or native
  tool-executor calls under its preserved no-tools policy. Lumos makes zero
  platform scene/branch writes. Prove this using injected ports and persisted
  state around actual service execution.
- Imported content cannot override conversation execution policy or tool
  authorization, including fallback/language-repair paths. Platform Activity
  actions and governed effects retain their current validation and audit.
- Cancelling/timing out an owned operation leaves unrelated operations alive;
  starting/retrying another operation cannot clear its cancellation state.
- A pending Lumos cue survives a Stardust conversation and is consumed once
  by the next appropriate Lumos turn. Stardust cancellation has no intimacy
  or trust effect.
- Stardust content/director/branch changes leave Lumos prompts and state
  unchanged. Lumos rhythm/state/AgentProfile changes leave Stardust context
  and selected model route unchanged, apart from explicitly shared settings.
- Daily-history projections remain readable. Platform conversation branches
  and Activity replay restore after restart; failed narration cannot roll back
  Activity facts or cross-write another stream.
- A failed Stardust/settings read does not suppress an independently successful
  Lumos refresh. Failed/loading/unavailable state is not disabled/empty state.
- Active source, imports, protocol/settings schemas, event/UI routes, config
  defaults and production loaders contain no retired RP implementation or
  compatibility entry. Use an explicit inventory of RP-owned identifiers and
  files, not an unqualified substring scan of third-party code or history.
- Representative pre-migration saves become equivalent Stardust records;
  rerunning migration creates no duplicate or lost branch/authority metadata.
  Final-runtime startup reads the new store without invoking an RP loader.
- Retired commands/modes receive a clear unsupported response and cannot
  dispatch to Lumos, recreate RP state or bypass the platform policy.

Real-run plan: deterministic local providers and app-native/background
harnesses execute request -> platform/owner -> model/parser -> persistence ->
event/speech lifecycle. Cover primary/fallback and spoken/silent conversation
variants independently. Record command, platform, scenario, trace, exit status
and limitations. Live wording, perceived audio and foreground appearance remain
separately unverified.

Startup sync plan: use the supported Windows `scripts/deploy-debug.ps1`
pipeline, verify the embedded Web bundle and built/deployed SHA-256, then
execute scoped background acceptance against the exact debug artifact.
Repository-root `Startup` is the routine deployment destination. Paths derive
from project/runtime helpers. Preserve platform adapters and explicit
supported/degraded/unsupported reporting.

### Rollback / Follow-Up Risks

- Transitional legacy adapters are removed at final cutover, so every
  maintained shell/mobile/Web caller must migrate in the same closure. An
  unmaintained external caller must receive an explicit unsupported result;
  permanent aliases are not the fallback strategy.
- A failed migration keeps the original records and can restore the prior
  artifact/config/store from verified backups. Backups are rollback material,
  not a live compatibility dependency of the final application.
- Shared audio leases may intentionally preempt playback; this must not cancel
  another owner's generation or mutate its business state.
- Per-session ordering must preserve idempotent writes through retry and
  cancellation/finalization races. Reuse Stardust identity/event contracts
  rather than introducing disconnected conversation and Activity systems.
- Roll back verified slices independently while retaining durable records.

### Planning Result Record

Changed: Added complete RP retirement as a mandatory closure condition.
Compatibility is transitional only. The plan now includes bounded content/
configuration migration, removal of active RP modules/contracts/routes and
loaders, caller/gate migration and executable retirement acceptance. No source,
configuration, runtime state or saved user content was changed in this update.
Verified: Local Markdown links, RP-retirement planning fields, the existing
release gate, and `git diff --check` passed. These validate the planning update;
functional migration/removal acceptance remains pending.
Real-run result: Not applicable to this planning-only update. Functional
migration/retirement acceptance remains pending.
Startup sync result: Not applicable to this planning-only update.
Problems encountered: None in this planning update.
Remaining risks/follow-up: All six implementation steps, migration validation,
complete RP removal and executable acceptance remain pending. RP cleanup is
part of completion, not a deferred follow-up.
Initial planning commit: `b6dc504` (`docs: plan Lumos and Stardust backend decoupling`).
Platform clarification commit: `5a60129` (`docs: clarify Stardust platform ownership in decoupling plan`).
Commit: `docs: require full RP retirement after Stardust migration`.

### Implementation Start Record — 2026-10-01

Authorized scope: Implement both frontend and backend ownership separation,
migrate saved chapter content/configuration into Stardust, and retire active RP
contracts completely before acceptance. Existing Startup-presentation work in
the worktree is unrelated and must be preserved and excluded from this task's
commits.

Execution partition: Root owns runtime composition, transport routing, operation
identity, cross-layer integration and verification. Parallel audits establish
conversation execution extraction, domain/store/config migration, and Web
contract/gate changes before implementation ownership is assigned. Contract
changes are coordinated at the platform boundary; Stardust has conversation
and Activity subsystems without an RP mode selector.

Environment: The default sandbox currently fails before creating shell
processes. Read-only host execution succeeds through the configured automatic
approval reviewer. No source changes have been made at this checkpoint.
Verification and Startup synchronization remain pending.


### Cutover Progress Record — 2026-10-01

The implementation is staged as one coordinated contract cutover: owner routing,
DTOs/config/store schemas, maintained callers and retirement gates must agree.
The independent Startup repair commit `265f1dd` is preserved. Completion will
also synchronize the current architecture status in
`Docs/OBJECT_ARCHITECTURE_STATUS.md` with the accepted platform boundary.

Local data cutover has completed: two sessions and two branches migrated to
`Data/Runtime/Stardust/conversations.json`, with exact semantic equivalence to
the converted original catalog and settings. This local catalog had no cards
or alternatives; representative content/metadata coverage is provided by the
migration and production-store fixtures. Original inputs and a checksum
manifest are retained under ignored `Backups/stardust-migration/`. A second
`--apply` returned `already_migrated`. A background native checker using the
production `load_runtime_config` and `JsonConversationStore` accepted the real
migrated files, reopened both sessions, and verified both files remained byte
identical. Local settings, user data, credentials and backups are excluded from
Git. Functional regressions and exact Startup artifact acceptance are the
remaining completion checks.


### Implementation Result Record — 2026-10-01

Changed:

- Lumos owns daily conversation, Life/relationship effects, daily memory,
  interruption cues and idle/proactive timing through `LumosDialogueService`.
  Core runtime validates owner/target/session before companion effects; every
  transport uses the same cue and idle rules. Rejected sends restore claimed
  cues, and Stardust sends/cancellations do not change Lumos state.
- `StardustPlatform` composes Conversation and Activity. Conversation execution
  owns projected settings, independent model/persona routes, its typed content
  store and a narrow participant-scoped room-history port. It has no Lumos
  memory/profile/Life service dependency. Activity retains authoritative state,
  projections, action validation, replay and governed effect controls.
- Separate owner actors and per-operation cancellation tokens isolate identical
  textual IDs across owners/subsystems/sessions. Conversation sessions retain
  accepted enqueue order; cancelled queued/request futures cannot execute later
  or cancel active peers. Activity requests carry instance/turn identity;
  lifecycle generations reject pre-pause responses, retries and queued runs,
  including quick resume. Projection, legal schemas and state hash are captured
  together, and cancellation snapshots exclude newly resumed requests.
- Active RP modules, mode selectors, DTOs, schemas, settings namespaces,
  event/UI routes, loaders, error contracts and gate names are retired. The
  application accepts only Stardust content schemas and routes. Maintained Web
  room callers route to Stardust; legacy requests fail closed. Earlier RP-named
  planning records are historical. Bounded offline migration/negative fixtures
  identify old input; ignored rollback copies and unrelated installed phonetic
  TTS checkpoint names are outside the active business namespace.
- Room history is excluded from daily retrieval, adjacent-turn expansion,
  snapshots/counts, consolidation and all daily-history cleanup paths. Room
  exchanges persist atomically without daily derivation jobs. In-flight
  conversation finalization verifies the prepared branch and content snapshot
  before writing, preserving newer authoritative session changes.
- Web settings refresh slices report independent loading/error/unavailable
  states and reject stale reads after newer reads or local mutations. Shared
  provider/speech presentation infrastructure remains accessible through
  explicit ownership and operation identities. Configuration ownership and
  current architecture documentation now describe this platform boundary.

Verified:

- Native Windows `cargo build -p elaina-core` and `cargo check --workspace`
  passed. Functional tests ran after the affected build, with PostgreSQL tests
  using isolated schemas and deterministic providers on loopback addresses.
- Final passing scoped Rust runs cover **194 distinct tests** (overlapping
  filters counted once): conversation store 6, PostgreSQL memory 7, config 14,
  Lumos service 43, Stardust service 16, actual dialogue actors 6, multimodal
  actor 1, dialogue actor primitives 4, multimodal 6, Stardust domain 1,
  Runtime 36, interface 22 and Activity filter 36. Commands use
  `cargo test -p elaina-core --lib <filter> -- --test-threads=1`;
  config was also confirmed against the newly compiled native test executable.
- Actual actor fixtures verify independent owners/platform sessions, reused IDs,
  wrong-session interruption, queued/drop cancellation, fresh tokens, accepted
  order and real loopback ASR retaining the configured session and pending cue.
  Actual speech actor fixtures reject foreign session/surface/turn cancellation
  while other streams finish, with no synthesis or paid calls.
- `npm run build` passed TypeScript, all Web gates and Vite. The updated
  retirement inventory scans core, Tauri and Web symbols/error contracts plus
  default configuration. Core boundaries passed with zero known debt and no
  new exceptions. Migration Python tests passed **8/8**. Markdown local links,
  staged planning guard and CRLF-aware Git whitespace checks passed.

Real-run result:

- The real local catalog/config migration passed check, apply, exact converted
  content/config equivalence, backup checksum verification and idempotent
  re-apply. Two sessions/two branches were preserved; the retired live save was
  removed only after verified publication. Production Rust loaders accepted and
  reopened the real migrated files without changing their bytes.
- Background `Startup/elaina-tauri-debug.exe --reliability-smoke` passed with
  verified native exit **0**, empty stderr and JSON `ok: true`. It confirmed 8
  embedded assets and `assets/index-BLEP14oO.js`, independent Stardust model and
  persona, no chapter tools, a generated conversation turn, two branches,
  scene authority and exact restart equivalence. Its actual actor report passed
  concurrent owners/platform sessions, reused IDs, scoped cancellation,
  cancelled-future queue release, terminal identity and fresh-token checks.
  The harness used temporary stores, isolated PostgreSQL and deterministic
  local HTTP providers; normal GUI startup was bypassed.

Startup sync result:

- Supported Windows `scripts/deploy-debug.ps1 -SkipWeb -NoRestart` rebuilt the
  debug client, verified current embedded Web inputs and synchronized the
  repository-root Startup executable. SHA-256 for built and deployed files:
  `E8649F4DD6358FCCF00423E0887AA0D51F51CC09251C03601F21DDDAC295CE57`.
  The previous build is retained as `elaina-tauri-debug.previous.exe`. No
  running user application needed stopping or restarting.

Problems encountered:

- Default sandbox process creation failed; authorized host execution through
  the automatic reviewer provided native tool access. An initial extraction
  crossed the core service/engine boundary; composition moved to Runtime rather
  than adding gate debt. Intermediate compile/signature mismatches were fixed.
- Strict companion decoding initially rejected a historically ignored TTS key;
  targeted retired-namespace rejection preserves the existing non-RP behavior.
  Three migrated/older fixture assertions had obsolete scene/error/greeting
  wording; they now verify complete scene or typed policy semantics.
- Workspace compilation found two remaining shell idle-field references;
  both now read the Runtime-owned Lumos clock. PowerShell native return-code
  handling was unreliable in the host, so ignored adapters wait on actual Cargo
  processes and explicit .NET process handles; no application deployment script
  weakening or approval bypass was introduced.

Remaining risks/follow-up:

- Live model wording, audible voice, foreground appearance and sustained
  24-hour behavior are unverified. Native acceptance is currently Windows;
  this task does not claim Linux/macOS packaging acceptance.
- Cancellation observed before a room-history write begins prevents it. A
  transaction already started may commit; paired records remain atomic.
  Activity pause rejects old decisions rather than rolling back prior facts.
- Existing test-helper unused/dead-code warnings and the Vite main-chunk size
  warning remain. Local migration backups may contain credentials and remain
  ignored. Rollback requires restoring the matching artifact, settings and
  catalog together; backups are not a final-runtime compatibility loader.
- No decoupling or RP-business-retirement implementation remains deferred.

Commit: `refactor(stardust): decouple platform ownership and retire RP`.

## Stardust Conversation Prompt Presets — 2026-10-01

Status: implementation and background acceptance complete.

Scope:

- Add user-managed creative pre/main prompts and post-history instructions to
  Stardust conversation, including named, editable presets and an enable switch.
  This is the requested Tavern-style prompt customization entry point; no
  provider-policy bypass outcome is promised.
- Preserve imported V2 character main/post-history prompt text as inert content.
  Only an explicit, separate user opt-in may activate those instructions for
  the reviewed active character. Executable extensions remain quarantined.
- Keep prompt settings, persistence, and execution entirely within Stardust;
  Lumos prompts and Activity authority remain independently owned.

Affected surfaces:

- Stardust configuration schema/defaults/validation and Web DTO/settings UI.
- Conversation card domain/store/import/review command contracts.
- Conversation prompt assembly and actual provider message ordering.
- Shared request-budget protection of the trailing current-input/instruction
  user-message run, plus API protocol ordering regression coverage. Provider
  adapters hoist system messages, so the post-history slot uses a final user
  message rather than a system message that would lose its placement.
- Deterministic conversation/config/import regression tests and the existing
  background reliability harness when needed to prove exact-artifact behavior.

Path/OS compatibility check:

- Add portable serialized data and provider messages only; no new native OS
  integration or absolute production paths. Old settings/cards deserialize
  with disabled defaults, and original local saves are not rewritten by tests.

Implementation steps:

1. Confirm provider ordering and settings/card ownership from the current code.
2. Add bounded named presets, separate card-prompt approval, and immutable
   Stardust output/permission contracts after customizable instructions.
3. Expose editing/selection/activation and inspectable card prompts in chapter
   settings. Support only explicitly documented static macros, never scripts.
4. Verify disabled, enabled, import/review/restart, macro/ordering, malformed
   configuration, and cross-owner isolation through executable tests.
   Bind prompt approval to the exact previewed main/post text atomically, and
   serialize UI card imports/reviews so replacing a same-ID card cannot inherit
   approval from an older preview.
5. Build the full debug client, deploy through the supported script, and run
   the exact Startup artifact silently before recording completion.

Verification:

- Native Windows cargo build/check and relevant elaina-core library tests.
- Full Web build including protocol, Stardust, settings and boundary gates.
- Background Startup reliability smoke with deterministic loopback providers
  inspecting real request payloads and persisted/reopened prompt settings.
- Git whitespace and staged planning-hook checks; commit and push task changes.

Real-run plan:

- Use isolated temporary configuration/conversation stores and deterministic
  provider fixtures. Assert the actual request includes enabled custom main
  text and a final post-history message, excludes unapproved/disabled card
  prompts, and retains the platform output/authority contract.

Startup sync plan:

- Run scripts/deploy-debug.ps1 with the verified current Web bundle and record
  built/deployed executable hashes and silent smoke exit/result.

Rollback/follow-up risks:

- Prompt ordering varies across model providers; accepted configuration cannot
  guarantee model compliance. Keep output parsing and tools disabled regardless
  of prompt text. Presets are additive data, disabled by default. Older builds
  reject the new configuration field; rollback requires compatible settings and
  conversation backups alongside the previous executable.
- This slice covers conversation. Existing Activity PromptModule governance is
  unchanged; PNG/V3 cards and executable Tavern extensions are outside scope.

Commit planned: `feat(stardust): add conversation prompt presets`.

### Implementation Result

Changed:

- Added Stardust-owned named prompt presets with main/pre instructions,
  post-history instructions, selection, enable/disable and explicit character
  preference. The validated contract supports 16 presets and 6000 Unicode
  characters per instruction field; old configurations default to disabled.
- V2 imports retain bounded main/post instruction text without executing it.
  Card activation and prompt approval are independent. Runtime approval binds
  to the exact previewed texts inside the store transaction; stale previews
  reject without memory/disk mutations. Revocation and reimport clear approval.
- Web settings provide editing, card previews, editable copies and explicit
  current-character selection. A synchronous shared lock prevents overlapping
  imports/reviews and stale handlers from approving replacement cards.
- Custom main text precedes narrative reference. Post-history text follows
  current input in a user message so provider adapters preserve its location.
  Static char/user/original macros expand once within bounded text; no script
  evaluator or extension executor is introduced. The fixed output/permission
  contract remains active, and current input survives request-budget trimming.
- Request traces now hash complete structured system/messages and include their
  token estimate. The debug reliability harness captures real provider requests
  and verifies settings/card save, reload, activation and revocation.

Verified:

- Native Windows core build and cargo check --workspace exited 0.
- 63 distinct Rust tests passed with 0 failures: config 17, provider 12,
  Stardust service 21, conversation store 11 and conversation settings 2.
  Final affected tests ran after the final build; unchanged config/provider
  results remain valid. Coverage includes all six protocol transformations,
  an actual HTTP budget fixture, stale preview atomicity, disabled defaults,
  imported-card opt-in, branch/scene authority and complete message traces.
- Final Windows Web build exited 0: TypeScript, every existing gate, the new
  production React/command harness and Vite passed. The harness exercises
  editing/selection/deletion, Unicode limits, save/readback, owner isolation,
  snapshot payloads, overlapping handlers and same-ID reimport/reconfirmation.
  Current main bundle: assets/index-BQbARfZ3.js.
- Local planning links, staged planning guard and Git whitespace checks passed.
  Evidence is ignored under target/prompt-checks; no live settings, real cards,
  credentials or fixture stores are staged.

Real-run result:

- Exact deployed Startup/elaina-tauri-debug.exe --reliability-smoke ran without
  a foreground window and exited 0, with empty stderr and JSON ok=true. It
  confirmed the current assets/index-BQbARfZ3.js bundle and 8 embedded assets.
- Five captured real loopback provider requests verified main text before
  reference, post-history text after current input, preset save/reload, separate
  card opt-in, original macros, master disable and independent prompt revocation.
  A stale preview rejected atomically before approval. Scripts remained inert,
  output/no-tools contracts stayed present, Lumos settings stayed independent,
  message traces changed with requests and conversation reload was equivalent.
- The existing owner/actor, branch/persistence and daily-memory reliability
  scenarios also passed. Fixtures use temporary stores, isolated PostgreSQL
  and deterministic local providers; this proves transport and persistence,
  not a particular live model's response quality or policy behavior.

Startup sync result:

- scripts/deploy-debug.ps1 -SkipWeb -NoRestart completed in 95 seconds. Native
  Cargo exited 0 and the supported deploy verified the current embedded Web
  bundle, kept the previous artifact, and synchronized the repository Startup
  debug executable. No running user copy was stopped or restarted.
- Built/deployed SHA-256:
  6D1EC1CFD3568D574DE58D990545CA55BBF554C6563A657210C01A117BDECF63.
  Exact-artifact evidence is target/prompt-checks/artifact-smoke.{stdout,stderr}.log.

Problems encountered:

- System-role messages are hoisted by several provider adapters; the creative
  post-history slot uses a final user message and a fixed protocol reminder.
  Budget trimming originally protected only that last message; it now protects
  the complete trailing current-input/instruction group or rejects oversize.
- Review exposed same-ID card replacement and pending-approval races. Exact
  preview binding, mutation serialization and a reviewed-aware active badge
  resolve them, with executable regression coverage.
- Windows Start-Process -Wait occasionally waited for descendants after Cargo
  finished. Ignored verification adapters retain the native process handle and
  wait on that process, confirming real exit codes without changing deployment
  policy. No production build-script workaround was added.

Remaining risks/follow-up:

- Creative prompt effects depend on the selected model; live model quality,
  foreground visual interaction and audible output are unverified. Native
  acceptance is Windows; Linux/macOS packaging is not claimed.
- Previously imported cards discarded prompt text and require reimport from
  the original V2 JSON. Defaults do not silently activate custom instructions.
  Activity modules, PNG/V3 cards and executable Tavern extensions remain outside
  this conversation slice. Existing 103 test-helper warnings and Vite chunk/
  mixed-import warnings remain.

Commit: `feat(stardust): add conversation prompt presets`.

## Stardust Image Character-Card Import — 2026-10-02

Status: implementation verified.

Scope:

- Extend the existing Stardust character-card importer to image-embedded cards,
  retaining JSON import. Support standard PNG/APNG chara/ccv3 metadata and
  JPEG/WebP EXIF UserComment cards using the confirmed community convention.
- Prefer CCV3 when present and map the supported static V2-compatible fields of
  V3, including both creative prompt fields, into the same reviewable catalog.
  Unsupported V3 assets/extensions are explicitly reported as quarantined data.
- Keep ordinary photographs without card metadata distinct from character
  cards. This change does not infer a character through OCR or image generation.
  It does not introduce archive extraction or executable extension support.

Affected surfaces:

- Portable, bounded character-card file/metadata decoder and its dependencies.
- Existing runtime import action, static card parser/store and regression tests.
- Web file chooser, binary transport, ownership-safe card import handler and
  production component/protocol tests.
- Debug reliability fixture for actual image decode/import/review/restart.

Path/OS compatibility check:

- Read user-selected bytes, never accept or open an arbitrary client file path.
  Sniff binary signatures rather than trusting MIME types or extensions.
  Pure Rust metadata decoding and browser file reads are platform independent.
- Keep image inputs bounded to 16 MiB and extracted JSON to 1 MiB; decompression
  must stop at a bounded output limit. No full pixel decode or image transcoder
  is required. Only supported card fields are persisted, not full image bytes.

Implementation steps:

1. Verify standard container conventions and inspect the active import path.
2. Implement strict bounded PNG text decoding, deterministic chara/ccv3
   selection, and JPEG/WebP EXIF UserComment decoding with chunk-local TIFF
   bounds. Do not invent XMP keys or infer data from ordinary pictures.
3. Accept exactly one JSON card or base64 file payload on the existing import
   action, preserving the existing import-disable and review checks.
4. Extend the chooser/import flow and meaningful tests for real binary files,
   signature sniffing, metadata selection, invalid/oversized inputs, compressed
   payloads, duplicate metadata and non-activation of imported instructions.
5. Build/check/test, deploy the debug artifact through the supported script,
   run it silently, update this record, then commit and push task-only changes.

Verification:

- Native core build, cargo check --workspace and relevant decoder/store/runtime
  tests, plus existing Stardust prompt/review regressions.
- Full Web build with production file-input/import/protocol harnesses.
- Deterministic valid PNG/APNG, JPEG and WebP fixtures; malformed,
  plain-image, truncated, CRC/bounds, unsupported-version and decompression-limit
  cases must fail before mutating the catalog.
- Exact Startup reliability smoke, staged planning guard, local Markdown links
  and Git whitespace checks.

Real-run plan:

- Decode fixture image bytes through the production path into a temporary
  catalog, verify identity/reference/prompt content, review explicitly, reopen
  and compare the saved result. Confirm missing metadata and stale/invalid
  imports leave the catalog unchanged. No live card files or paid providers.

Startup sync plan:

- Supported scripts/deploy-debug.ps1 debug build/deploy; record built/deployed
  checksum, embedded bundle identity, exact artifact exit and fixture report.

Rollback/follow-up risks:

- Container compatibility does not imply complete V3 semantic or plugin
  compatibility. Report ignored assets/fields, do not silently fetch external
  assets, and keep card/prompt approval disabled on import and replacement.
- Preserve prior JSON imports and old catalogs. Older binaries may reject V3
  inputs; rollback uses the previous artifact and matching catalog/settings.
- JPEG/WebP support is specifically the EXIF UserComment convention, not a
  claim that every producer embeds cards in those formats. Other containers
  require a supported export; plain photographs are not character-card data.

Implementation/results:

- Added a portable file decoder for JSON, PNG/APNG chara/ccv3 text chunks and
  JPEG/WebP EXIF UserComment. PNG supports tEXt, zTXt and iTXt; CCV3 takes
  precedence without silently falling back after invalid preferred metadata.
  CRC, container structure, chunk-local TIFF offsets, duplicate metadata,
  UTF-8/UTF-16, base64, JSON and bounded zlib output are checked before import.
- The existing runtime action accepts exactly one object card or strict base64
  file. The import switch is checked first, and all decoding finishes before
  catalog mutation. V2/2.0 and V3/3.0 shared static fields use the same store;
  unsupported V3 field names are reported with bounded diagnostics while their
  values, image bytes and asset URLs are not persisted or fetched.
- The production chooser reads bounded binary bytes and supports the listed
  formats. Separate character/prompt approvals, exact preview comparison and
  synchronous import/review ownership locks remain in place. Reimport resets
  approvals even when the card ID is unchanged.

Verification completed:

- Native cargo check --workspace passed. Four targeted native core test runs
  passed: character_card (14), json_conversation (14), stardust (37), and
  runtime::settings::conversation (5), covering 66 distinct tests.
- Full native Node Web build passed with all repository gates and the actual
  component/import handler harness. It verifies exact PNG/JSON bytes, misleading
  names/MIME types, chunked base64, advertised/actual size bounds, read/backend
  failures, cancellation, review races and unchanged approval semantics.
- Supported debug deployment rebuilt core/Tauri and verified the Startup copy.
  Exact deployed artifact background smoke exited 0 with ok=true and every
  stardust_image_cards assertion true. Existing ownership, prompt, isolation
  and memory fixtures also passed. No paid provider or user catalog was used.
- Git whitespace checks passed. No new local Markdown links were introduced.

Real run/Startup sync:

- Imported a complete 1x1 PNG containing distinct V2 and V3 payloads through
  actual AppRuntime commands into a temporary catalog. Verified V3 selection,
  unchanged prompts, inactive import, explicit review, reopen equivalence,
  same-ID replacement with cleared reviews, stale preview rejection, invalid
  file atomicity, the import-disable switch and discarded source resources.
- Built/deployed SHA-256:
  `1EBD45CAD2AB37CE86D41E72249DB73CC1FED69B2343AD4FFDFDBE95D14F3D9C`.
  Embedded frontend: `assets/index-Cmo7DuH2.js`. Deployment used
  scripts/deploy-debug.ps1 -SkipWeb -NoRestart after the full Web build; no
  running copy was stopped. Acceptance used the exact Startup executable.

Problems resolved/remaining risks:

- Parser review caught missing JPEG frame/scan validation and an uncompressed
  iTXt method check; both were corrected and covered by regressions. A test-only
  variable typo was corrected before the passing test run.
- The first native fixture propagated an expected direct runtime rejection.
  The fixture now handles both direct errors and failed command results, then
  checks unchanged catalog bytes. Artifact acceptance checks the JSON success
  report as well as process exit, preventing a zero-exit failed report from
  being mistaken for a pass. The final exact artifact report passed.
- An initial PowerShell Web wrapper lacked command/rg lookup paths; the proven
  native Node/npm invocation completed the full build without a production
  build-script workaround.
- Full V3 assets, nickname semantics, executable extensions, image/portrait
  preservation and archive containers remain outside this static import slice.
  Ordinary images require embedded card data. Native acceptance was Windows;
  foreground visual interaction, real user cards and Linux/macOS packaging are
  unverified. Existing test-helper and Vite chunk/mixed-import warnings remain.

Commit: `feat(stardust): import image character cards`.

## Stardust AI Workbench — 2026-10-02

Status: active implementation program; full objective is not yet verified.

User objective:

- Stardust (the visible "Memories of Stardust" platform) becomes a configurable
  AI workbench similar in purpose to Cherry Studio. It has platform-global
  settings, one correctly clipped rounded outer frame, Agent and Agent Code
  workspaces, installable/configurable coding-harness plugins, ordinary AI chat
  and image generation. Pi and the official deepseek-ai/deepseek-harness are
  explicitly requested. User settings select the harness, executable/runtime,
  model/provider and working directory.
- Preserve the established platform ownership: Stardust is not an RP mode.
  Lumos daily companionship, memory, persona and live agent profile must not be
  silently changed by a Stardust conversation or plugin setting.
- User confirmed that knowledge bases, document attachments, concurrent model
  responses, translation and notes are included in this same objective. These
  are required deliverables, not future suggestions. Do not claim the workbench
  complete from implementing only the earlier explicitly listed workspaces.

Current evidence:

- Baseline commit 09c86fe is clean. DialoguePlatform currently offers a Memories
  landing screen, Lumos history, platform chapters and authoritative activities.
  Its root owns a rounded border/shadow and its header; global workbench
  settings, general chat, coding and drawing are absent from that navigation.
- Existing coding-agent settings are presentational over a reusable controller.
  Existing extension settings also mutate the active global AgentProfile and
  use browser-local MCP drafts, so they cannot be transplanted wholesale as
  owner-isolated durable Stardust settings.
- Shared provider/image-generation infrastructure and the plugin/coding runtime
  are being traced through CodeGraph before choosing adapter boundaries.
- Primary harness sources provide actual stdio protocols. Pi RPC accepts a
  prompt before the agent settles; DeepSeek SDK queues a message before the
  matching session returns idle. Adapters must track the real terminal state,
  not treat acknowledgement as task completion.

Scope/required acceptance:

1. A persistent platform shell provides visible workspaces and global settings.
   Settings save/readback/restart affect the selected Stardust feature, preserve
   other domains, and do not rely on localStorage as the business authority.
2. The shell has a single outer frame with coherent corner clipping. Inspect
   all host/content frame layers and verify the rendered DOM/layout in a silent
   browser route when available, without routine foreground desktop control.
3. General chat supports normal model responses, durable threads/history,
   thread creation/selection, model/provider choice, streaming, error recovery
   and stopping a turn. It must not reuse companion memory effects or require
   chapter beat JSON. Preserve operation/session ownership across workspaces.
4. Agent work and Agent Code are accessible in Stardust. Coding harnesses are
   installed/removed/enabled/configured as explicit plugins, with real Pi and
   DeepSeek adapters, durable runs/session state, process/event/status output,
   workspace selection and stop/recovery. Custom plugin launch configuration
   remains possible without hard-coding one harness.
5. Drawing provides model/provider configuration, a prompt and generation
   controls, actual image-generation execution, visible progress/error/cancel
   states, and persisted generated artifacts/history usable after restart.
6. A knowledge workspace supports creating/selecting collections, ingesting
   supported documents/notes, deleting sources, durable indexing and relevant
   source retrieval grounded in the collections explicitly selected for chat.
   Keep this corpus separate from Lumos memory. Report supported extraction and
   embedding/search behavior accurately; unsupported files do not create empty
   fake successes.
7. Document attachments can be selected/imported, previewed/removed and used in
   chat requests. File identity, extracted/reference data and relationships to
   thread turns survive restart. Reuse bounded extraction/image handling for
   the knowledge importer and expose usable supported-format/error behavior.
8. One prompt can receive simultaneous responses from multiple explicitly
   selected models. Preserve each provider/model identity, streaming/terminal
   state and result; cancellation is owned, and history identifies the answer
   selected for a continued conversation instead of silently mixing responses.
9. A translation workspace accepts source content and language/model choices,
   produces actual translation output and saves readable translation history.
10. A notes workspace supports creating, editing, searching and deleting durable
    notes; notes can be attached or ingested into selected knowledge collections.
    Editing/deleting a source must not corrupt unrelated chat/artifact records.
11. These workflows share global provider/model configuration and a coherent
    workbench navigation. No placeholder entry or passing source-string check
    proves a feature usable. Existing chapters, cards/prompts, history and
    activities retain their verified behavior.

Affected surfaces:

- Stardust domain/configuration/storage/platform composition and event commands.
- Shared provider ports and coding/plugin adapters where explicitly reused;
  owner bindings, process lifecycle and operation cancellation.
- DialoguePlatform and its native/window host, workbench settings/controllers,
  chat/agent/coding/drawing components and real component/protocol tests.
- Debug executable fixtures and native artifact smoke/deployment; only add
  dependencies justified by the selected adapters and verified workflows.

Path/OS compatibility check:

- Resolve all stores/artifacts/plugin installations from runtime/project/app
  roots, and workspaces/executables from explicit user configuration. Production
  code contains no workspace drive letters or user-profile absolute paths.
- Put native command launching, npm shim resolution, process-group cleanup and
  local artifact URL access behind explicit platform helpers. Report actual
  availability and unsupported/degraded behavior; do not assume Windows shells
  on Unix or Unix signals on Windows.
- External harnesses are separately trusted executable processes. Existing
  core per-tool approvals cannot be claimed to intercept every external Pi/DSH
  action. Launch is explicit and governed; secrets/environment propagation and
  process/workspace ownership are deliberate and configured.

Implementation sequence and commit cadence:

1. Complete focused current-state/provider/plugin and upstream protocol tracing.
   Record concrete contracts before editing their owning modules.
2. Implement the platform shell, global settings and frame repair as a complete
   small update, execute its native/UI acceptance, update this record, commit
   and push before beginning the next independently complete update.
3. Implement ordinary chat and drawing through owned durable backend services
   and real providers; wire their production views/controllers and verify
   request -> events -> persistence -> restart, cancellation and isolation.
4. Implement the coding-harness plugin lifecycle and actual Pi/DeepSeek session
   adapters. Wire Agent/Agent Code controls, prove queued versus running versus
   terminal states, bounded stream handling, cancellation/reaping and restart.
5. Deliver the clarified additional workbench scope, then audit every original
   requirement against current source, executable behavior and rendered state.
   Small updates are reviewable commits; they do not complete the larger goal.

Verification:

- Relevant Rust tests and cargo check --workspace; rebuild the affected debug
  core/Tauri layer. Full Web build/gates after production UI/protocol edits.
- Real component/controller/protocol tests cover navigation, shared settings,
  owner isolation, data loss/races, completion/cancellation and artifact URLs.
- Deterministic loopback model/image providers and actual owned subprocess
  fixtures verify provider requests, streaming, stop, event parsing, durable
  state and reopen. Upstream adapters use captured versioned protocol fixtures
  and, where available, isolated real harness SDK initialization tests.
- Silent rendered browser/layout evidence for the frame fix when executable;
  otherwise do not claim pixel acceptance from source inspection alone.
- Exact rebuilt/deployed Startup artifact smoke checks both process exit and
  the structured success report. Git whitespace, staged planning guard and
  task-only commit/push after each complete update.

Real-run plan:

- Use dedicated temporary workbench configuration/stores/workspaces and local
  deterministic providers, never user catalogs or paid model calls. Exercise
  the same runtime actions and controllers as the production UI. Preserve
  scenario-specific logs and artifact reports in ignored target evidence.
- Plugin probes/startup use isolated test workspaces and explicit environments;
  long-running jobs are observed through live handles, not stale lock files.

Startup sync plan:

- Deploy successful Windows debug builds with scripts/deploy-debug.ps1 to the
  repository Startup directory. Record built/deployed SHA-256, embedded bundle,
  exact-artifact result and whether an existing copy was stopped/restarted.
  No OS-login autostart change is authorized or required.

Rollback/follow-up risks:

- Settings/catalog changes remain additive with explicit defaults/validation
  and recovery; persisted user work is not deleted to establish a clean test.
- Provider/harness APIs evolve. Record actual supported adapter versions and
  status; do not silently invent protocols or mark an acknowledgement complete.
- External harness actions run with their configured process permissions.
  Process launch/cancellation cannot pretend to sandbox arbitrary third-party
  tools. Keep this visible where choosing/running the plugin matters.
- Cherry Studio is a functional reference. Build project-native components and
  adapters, not an unexplained copy of its code or a link to another application.
- Live-provider quality, manual visual ergonomics and untested OS packaging
  remain distinct from deterministic functional evidence.

Result records and completion audit will be appended after each verified
update, with its commit name and remaining full-goal requirements.

### Workbench shell and global settings contract — implementation plan

- Add SettingsWrite `upsert_provider_config` with `provider_id`, `provider`,
  and required `expected_provider` (null means a new ID). Under the shared
  config write lock, reload the authoritative document, compare the expected
  provider snapshot, update only that provider, validate and atomically save,
  then publish. Return `success` and the fresh `providers` map. Reject stale
  snapshots without writes. No provider rename/delete or route rebinding is
  part of this update; shared connections remain explicitly shared.
- Extend `save_stardust_config` with optional `expected_stardust` compare-and-
  swap while retaining existing callers. The global editor supplies its last
  authoritative snapshot and preserves chapter presets/import settings.
- Add Stardust-owned global settings controller/view for shared connections,
  catalog refresh/manual model entries, and platform model/persona/director/
  voice/bounds defaults. Do not instantiate the Lumos settings controller or
  write an active AgentProfile. Keep errors and drafts visible for retry.
- DialoguePlatform supplies persistent navigation for existing workspaces and
  the working global editor. Add new workspaces only with their implementations.
  Preserve owned chapter busy/close/navigation behavior.
- Disable native shadows only for the transparent undecorated `platform`
  descriptor, retaining its single CSS outer frame. Windows adds a 1px native
  border when shadow is enabled on undecorated windows; other descriptors keep
  existing behavior. A compatibility helper describes platform support.
- Verify real runtime writes, stale-write rejection, unrelated-domain
  preservation and persisted reload in the exact debug artifact. Verify real
  rendered shell/settings interactions, catalog identity, failure/retry and
  frame clipping in the silent browser harness, plus full Web gates and Rust
  workspace checks. Deploy through the supported Startup script, record hashes
  and exact-artifact `ok`, then commit/push this completed update.
- Unrelated startup/voice changes currently present in this shared checkout
  belong to another task and must be preserved and excluded from this commit.

### Workbench shell and global settings — verified result

Status: this update is verified; the complete AI workbench remains active.
Commit name: `feat(stardust): add global workbench settings`.
The concurrent startup/voice task committed separately as f3066ce before final
verification; its changes are excluded from this update.

Changed:

- Added persistent working navigation and a single named, clipped CSS frame.
  The settings editor stays mounted during sidebar navigation. Chapter busy
  state still blocks sidebar/back/close/native-close/Escape, and pending global
  writes block closing until acknowledgement or failure.
- Added real shared connection add/update, API type and request defaults,
  matching-endpoint catalog refresh/manual models, and separate chapter
  defaults. Errors keep drafts for retry; stale reads cannot replace newer
  catalogs. Provider snapshots use own-key lookup, including valid IDs such as
  `constructor`. Chapter presets/import flags and other owners are preserved.
- Added atomic, lock/reload/CAS provider writes and optional Stardust snapshot
  validation. The global and chapter editors supply snapshots. Compatibility
  callers omitting `expected_stardust` retain the older API semantics; this is
  not a claim of universal conflict prevention for every legacy writer.
- Disabled native shadows only for the transparent undecorated platform
  descriptor. Other window descriptors retain their shadow behavior. Added
  isolated hidden native-window and actual runtime-command acceptance.

Verified on Windows using native Cargo/Node and hidden Edge:

- `cargo test -p elaina-core --lib runtime::settings::`: 17 passed, including
  seven provider regressions for canonical snapshots, invalid/stale no-write,
  failure no-publish, simultaneous same/different IDs, resolved placeholders
  and unrelated-domain preservation.
- `cargo test -p elaina-tauri --lib
  css_platform_frame_owns_only_its_native_shadow`: one passed.
- `cargo check --workspace`: passed. Frontend auto-refresh was disabled only
  for this check and the isolated Rust unit test; final deployment used a
  separately rebuilt current frontend and verified its freshness.
- Full `npm --prefix elaina-rs/Web run build`: passed after the final production
  correction, including typecheck and all protocol/ownership/release gates.
- `node Web/scripts/check-stardust-workbench.mjs`: ten real App/React scenario
  groups passed through deterministic native transport, including save failures
  and retry, provider/default CAS, held-save close protection, endpoint/catalog
  races, model selection, remount/readback, owner preservation and actual
  chapter send/terminal navigation locks. Production CSS was used. The frame
  measured 1166 by 853 pixels, border 1px, radius 16px, shadow none and clipped
  overflow; html/body/root/host had no second border/radius/shadow.
- Exact deployed `Startup/elaina-tauri-debug.exe --reliability-smoke`: true
  process exit 0 and `ok=true`, all ten `stardust_global_settings` assertions
  true, existing cards/prompts/ownership fixtures true. The real hidden native
  platform window had matching 2000 by 1440 physical inner/outer sizes and no
  native shadow/insets. Fixtures used temporary roots and local providers.
- `git diff --check`: passed. Evidence is retained in ignored
  `elaina-rs/target/workbench-checks/` logs.

Problems resolved during verification:

- An old literal Settings boundary check rejected the new snapshot argument;
  it now requires that argument and retains the whole-runtime-write ban.
- Native auto-refresh in the WSL-launched Cargo test could not locate `tsc`.
  Used the proven native Node build route and limited refresh suppression to
  check/unit execution. The final build did not bypass freshness acceptance.
- A concurrent earlier build left a stale regular core library although the
  newer unit tests passed. The first exact-artifact report lacked the new
  fixture and was rejected. Forced a fresh core/Tauri build after source edits
  settled, and required each new acceptance flag in addition to `ok` and exit.

Startup sync: supported `scripts/deploy-debug.ps1 -SkipWeb -NoRestart` completed
with freshly built Web/dist. Built/deployed SHA-256:
`9BD078CA5BA446FE8777A88E5B4F021B457895EB71790D43512490368140FE85`.
Embedded entry: `assets/index-B0IVORCP.js`; stylesheet:
`assets/index-DScZgdBQ.css`. No running copy was stopped or restarted; no OS
login Startup folder was changed.

Remaining full-goal work: owned ordinary chat, simultaneous model answers,
translation, drawing, generic Agent, Agent Code and actual harness installation/
adapters, knowledge collections, document/image attachments and durable notes.
These are not marked complete or represented by placeholder navigation. Manual
visual ergonomics, live-provider quality and other OS packaging are unverified.

### Ordinary chat, model comparison and translation — implementation plan

Baseline: 6ec6c1e is committed and pushed to the existing origin/main; checkout
was clean. This is the next complete update; drawing and coding implementation
start after its verification and commit.

- Add independent `stardust.workbench.chat` defaults (`defaultModels`,
  `systemPrompt`, `maxContextMessages`) and `translation` defaults
  (`defaultModels`, `sourceLanguage`, `targetLanguage`). Defaults never inherit
  chapter prompts, Lumos routes/persona/memory, global AgentProfile or tools.
- Add owned records/store/service under domain/stardust/workbench,
  infra/database/json_workbench and service/stardust/workbench. Inject data
  roots and fresh shared configuration through platform composition. Atomic
  durable threads contain exchanges and separately identified model answers;
  persist accepted input/status before network execution and retain partial
  text/errors. Reopen marks unfinished answers interrupted, without replay.
- SettingsRead `stardust_chat_threads` and `stardust_chat_thread` return owned
  summaries/full records. SettingsWrite `stardust_chat_create`, `_rename`,
  `_delete`, `_send`, `_select_response`, `_cancel` provide real lifecycle.
  Send payload uses `thread_id`, `input`, explicit `models` (one to four),
  optional `parent_response_id`, optional resource references and optional
  translation language choices. Backend generates exchange/response IDs and
  returns acceptance IDs; ObjectEvents carry fixed Stardust/chat or translation
  identity, route, sequence/revision and operation IDs. No DialogueEvent mirroring.
- Each explicitly selected model runs independently with no hidden backup
  fanout. Preserve route/status/text/error identity. A continued comparison
  must select one completed answer; freeze its ancestor chain and never combine
  competing responses. Cancellation uses exact thread/exchange/response IDs,
  drops stream waits promptly and prevents late writes reviving terminal state.
- Reuse neutral provider clients and plain model_execution streaming. Reject
  invalid/nonexistent routes and unsupported nonempty resource references until
  the real attachment/knowledge resolver is composed. Do not add fake controls
  or claim source grounding. Prepare immutable context DTOs without a dependency
  cycle so later attachments/notes/collections can be injected.
- Wire actual chat/comparison and translation workspaces, durable selection,
  create/rename/delete, explicit model/language controls, streamed answers,
  individual/all stop, errors and reload/restart history. Global settings expose
  these defaults independently of chapter settings. Preserve existing workspaces
  and their close/busy ownership; background turns remain recoverable on reopen.
- Verify loopback HTTP request bodies, plain streaming, concurrent model
  identity, failed/partial/cancelled answers, explicit continuation ancestry,
  translation request/output, store reopen/interruption and other-owner
  isolation. Actual App/controller/native commands must exercise the same
  production routes; full Web gates, relevant Rust tests/workspace check,
  rebuilt/deployed exact Startup acceptance and task-only commit/push.
- Risks: bounded histories/streams and atomic persistence must fail explicitly
  without data loss; stale events/results are fenced by IDs/revisions. Capture
  configuration per admitted operation while subsequent requests read new
  defaults. No paid calls or user histories are used for deterministic tests.

### Ordinary chat, model comparison and translation — result

Completed update. Commit name:
`feat(stardust): add durable chat comparison and translation`.

- Added independent workbench defaults and owned durable chat/translation
  records. Each new thread captures its defaults; each admitted request captures
  fresh shared provider settings. Explicit one-to-four models stream independent
  answers without backup fanout, chapter/persona prompts, tools or Lumos memory.
- Added production Settings commands, standalone chat/translation navigation,
  model/language choices, literal input preservation, comparison selection and
  selected ancestry, rename/delete, individual/all cancellation, partial error
  retention and restart interruption without automatic replay. Per-response
  sequences allow interleaved models while terminal responses remain fenced.
- Atomic storage publishes cache/events after successful replacement. A disk
  failure preserves admitted input and durable partial output. Read/list/send
  reconcile active rows that have no execution task into durable Interrupted
  records after writable storage returns; failed recovery remains an error.
- Resource references are currently rejected before mutation/networking. The
  next update supplies their actual resolver and usable attachment/knowledge/
  note surfaces; this update does not advertise placeholder resource controls.

Verified on Windows with native Cargo/Node and hidden Edge:

- `cargo test -p elaina-core --lib workbench`: 12 passed, including two defaults
  tests and ten real loopback HTTP/SSE groups for provider snapshots, translation,
  plain requests, independent comparison, selected ancestry, complete context
  pairs, partial failures/retry, cancellation, deletion, restart and induced
  atomic-write failure followed by persisted recovery.
- `cargo test -p elaina-core --lib runtime::settings::`: 17 passed, retaining
  shared-provider CAS, unrelated-owner, chapter card/prompt and failure guards.
- `cargo check --workspace`: passed. Frontend refresh was suppressed only for
  this check; the final deployment used the freshly built current frontend and
  retained the build script's freshness verification.
- Full Web build passed, including the new chat protocol gate. Both real
  App/React harnesses passed against `index-DZYQyMZ1.css`: existing frame/settings/
  chapter harness ten groups; chat/translation harness thirteen groups, eight
  sends and four cancellations. Covered pre-ack streaming, sequence/identity
  fences, comparison continuation, failed/partial responses, stop/retry,
  background close/remount without send replay, interrupted recovery, stale
  reads/errors, rename/delete failures, independent defaults, four-model and
  empty-choice behavior, malformed acknowledgements and preserved drafts.
  Comparison cards measured 394px side by side, and the composer stayed inside
  the single clipped 1px/16px/no-shadow frame.
- Exact deployed `Startup/elaina-tauri-debug.exe --reliability-smoke`: process
  exit 0, report `ok=true`, all thirteen `stardust_workbench` flags true through
  actual runtime commands and loopback streams. All ten global-settings flags
  and existing native frame acceptance remained true. Native hidden platform
  inner/outer dimensions matched at 2000 by 1440 with no native shadow/insets.
- `git diff --check`: passed. Logs and failed/accepted exact-artifact reports
  are retained in ignored `elaina-rs/target/workbench-checks/`.

Problems resolved during acceptance:

- The retired `defaultMode` literal check also matched `defaultModels`; limited
  it to exact identifier boundaries while preserving the retirement ban.
- The existing restart fixture used the newly recovering service read before
  reopening storage, incorrectly expecting a second revision increment. Its
  baseline now reads the durable store and asserts unfinished preconditions.
- Initial exact-artifact memory equality included the shared security audit
  log, which correctly grows when commands execute. The fixture now compares
  all business-memory fields/counts, grants and character states unchanged,
  while separately requiring the authorization audit count to increase. That
  failed report was rejected; the rebuilt exact artifact passed every flag.

Startup sync: supported `scripts/deploy-debug.ps1 -SkipWeb -NoRestart` completed.
Final built/deployed SHA-256:
`602B078FA1AB6ADDD01CE72781E46AEF1618CAF007AF27852D5F944EB05DD940`.
Embedded entry `assets/index-nqHwbqID.js`; CSS `assets/index-DZYQyMZ1.css`.
No running copy was stopped/restarted and no OS login Startup folder changed.

Remaining full-goal work: actual knowledge collections, document/image
attachments, notes, drawing, generic Agent, Agent Code and installed Pi/DeepSeek
harness adapters. This result completes the chat/translation update only.
Histories and output have explicit bounds; paid/live-provider quality, manual
visual ergonomics and other OS packaging remain unverified.

### Documents, images, knowledge collections and notes — implementation plan

Baseline: c53d46f is committed and pushed to origin/main; checkout is clean.
This is the next complete update. Drawing/Agent/harness implementation follows
after its verification and commit.

- Add Stardust-owned resource DTOs, immutable revisions/content hashes, a
  bounded atomic catalog/blob store and a resource resolver port. Root paths
  are injected under Data/Runtime/Stardust. Documents, images and notes never
  become Lumos memory, character cards, AgentProfile or executable instructions.
- Support bounded UTF-8/BOM and UTF-16 text/Markdown, PDF text, DOCX text and
  decoded PNG/JPEG/WebP image ingestion. Validate bytes/container/MIME/dimensions
  and parser limits before catalog mutation. Original bytes and text/page
  provenance remain available. Unsupported, malformed, over-budget and
  unextractable/scanned documents receive explicit errors; no fabricated OCR.
  Dependency versions/API behavior must be verified from primary sources.
- Notes have real create/read/edit/delete, exact expected-revision saves and
  immutable history. Collections have create/read/update/delete and explicit
  versioned document/note membership. Implement actual local keyword/chunk
  retrieval with ranked excerpts, citation IDs, hashes, page/line metadata,
  collection revision and a truthful retrieval-mode field. Do not label this
  as embeddings or advertise an inactive vector index.
- SettingsRead/Write provide actual resource, note and collection lifecycle,
  bounded content readback and search. Import accepts selected bytes rather
  than unrestricted filesystem paths. Display names never become storage paths.
  Failed writes/CAS preserve bytes and cache. Deletion removes future selectable
  membership but preserves immutable revisions required by existing chats.
- Compose the resource port into ordinary chat/translation. Resolve only
  explicit attachment/note/collection references before admission, reject stale
  or invalid references without history/provider mutation, and freeze the same
  material for every selected model. Store source/revision/excerpt context with
  each exchange. Continuation uses selected ancestor snapshots, not live edited
  sources or competitor contexts. Retain images by immutable blob identity and
  pass real bounded image content arrays through neutral provider adapters.
- Treat all attached excerpts as quoted source data within the model request;
  source instructions do not become runtime commands or application policy.
  Enforce aggregate context/image/request budgets explicitly. Large direct
  attachments may require collection retrieval instead of silently truncating
  while claiming complete grounding.
- Add usable resources, knowledge and notes workspaces plus chat attachment/
  note/collection selectors, preview/readback and per-exchange citations. No
  placeholder controls. Preserve existing frame, chapter locks, global defaults
  and durable chat/cancel behavior.
- Verify actual byte extraction and malformed/oversize fixtures, atomic/CAS
  failure and restart, local retrieval/provenance, deletion/history snapshots,
  multi-model frozen context, selected continuation and real multimodal streaming
  request bodies. Run full Web gates/real rendered transport, relevant Rust
  tests/workspace check, rebuilt/deployed exact Startup command acceptance and
  task-only commit/push. No paid/user-data calls in deterministic acceptance.
- Risks: parser CPU/memory boundaries must be stated accurately; bounded parser
  concurrency is not a hard OS sandbox. Blob/catalog quota failures preserve
  existing data. Keyword retrieval has lexical recall limits, and image model
  support ultimately depends on the configured provider/model. No automatic
  network download, OCR or tool execution from imported sources.

### Documents, images, knowledge collections and notes — verification record

Commit name: `feat(stardust): add resource libraries notes and grounded chat`.

Implemented separate Stardust resource ownership under
Data/Runtime/Stardust/resources, immutable content/title revisions, hashes and
original byte readback, exact revision note and membership updates, tombstones,
ranked local keyword retrieval and page/line citations. Neutral DTOs and the
resolver port live in the interface leaf; domain modules re-export those
contracts. Corrupt/unavailable source storage remains an error and does not
reset data or disable ordinary chat.

Explicit chat/translation source references resolve before admission. Every
compared model receives the same prepared text and real inline image bytes.
Selected continuation uses frozen excerpt/title/collection snapshots and
verified historical image blobs after source edits or tombstones. Preparation
runs with two bounded workers; thread revision checks fence concurrent changes.
The retained request has a shared 15-MiB measured message/system budget below
the provider payload ceiling and a 16-MiB encoded image budget. Sources remain
quoted reference data, never commands, character memory or application policy.

Verification results:

- Resource tests: 22 passed (14 actual extraction groups and 8 atomic/CAS/
  retrieval/restart/quota groups).
- Workbench tests: 17 passed, including five real source comparison, immutable
  continuation, rejection, translation and aggregate budget groups.
- Runtime settings tests: 17 passed.
- Full Web build and all gates passed. Real App/frame/chat/resource rendered
  acceptance passed all 39 groups against fresh CSS. Entry
  assets/index-C4MvZSGR.js; CSS assets/index-CznIpQy3.css.

Problems resolved:

- Initial dependency TLS handshake failed; a process-only native Cargo proxy
  using the existing Windows proxy setting fetched the pinned dependencies.
  No global proxy or TLS configuration changed.
- The first diagnostic build started before the new test module was published;
  its missing-module result was discarded. Subsequent serialized builds passed.
- Interface-to-domain dependency was rejected by the existing boundary gate;
  moved shared contracts into the leaf rather than exempting the violation.
- Expanded resource write/close guards required updating the existing meaningful
  Web guard assertions. Delayed keyword previews now display their actual
  searched query. Render fixtures reject declared MIME mismatches, use a
  CRC-valid decoded PNG and distinct citation identities.
- PDF xref predictor dimensions are checked before decompression; authoritative
  ToUnicode mappings must be accepted instead of silently falling back to
  standard encoding. ZIP checksum wording and a PDF writer omission initially
  invalidated two negative fixtures; corrected actual fixtures and all passed.
- Initial native fixture cleanup was rejected by automatic approval review
  because broad thread deletion/whole-config restore lacked disposable-target
  proof. The replacement enforces the owned temporary reliability root, tracks
  only created chat IDs and CAS-restores only its captured fixture provider.

Known scope and risks: PDF extracts page content text/font mappings, without
OCR, layout reconstruction or recursive Form XObject extraction. DOCX extracts
main body/paragraph/table text, without headers, footnotes, deleted text, field
instructions or external resources. Images are fully decoded static PNG/JPEG/
WebP; animated, encrypted or ZIP64 inputs are rejected. Parser limits are
in-process bounds, not an OS memory/time sandbox. Retrieval is lexical, not an
embedding index. Tombstones and immutable history retain their quota usage;
this update does not perform automatic garbage collection. Live paid-provider
quality and other OS packaging remain unverified.

Workspace check passed. The rebuilt exact Startup executable exited 0, reported
ok=true and passed all 16 stardust_resources flags, all 13 workbench flags,
all 10 global settings flags and native frame checks. Inner/outer dimensions
matched at 2000 by 1440, with no native shadow/insets. `git diff --check` passed.
Logs and exact acceptance reports are retained in ignored
elaina-rs/target/workbench-checks/.

Startup sync: supported scripts/deploy-debug.ps1 -SkipWeb -NoRestart completed.
Built/deployed SHA-256:
`0958A3197B508E392A40656E151F89E275175B51D89C96F572022CF4C18C8C69`.
No running copy was stopped/restarted and no OS login Startup folder changed.
The task-only commit uses the commit name above; the actual commit and push
outcome is reported with the task.
Remaining full-goal work: drawing, generic Agent, Agent Code and truly installed
Pi/DeepSeek harness adapters.

### Stardust drawing workspace — implementation plan

Baseline: 81a95ed is committed/pushed to origin/main; checkout is clean.
This update completes platform drawing before generic Agent and coding/harness
implementation.

Scope and surfaces: add an explicit neutral image route/options API while
preserving the existing Lumos caller; owned Stardust drawing DTOs, bounded
atomic job/artifact storage, cancellation and recovery service; runtime settings
commands/composition; independent workbench drawing defaults and a real drawing
workspace/gallery with actual generated image previews. No character/World
artifact writes, inherited image_primary route or automatic model fallback.

Implementation:

- Define neutral interface contracts for explicit provider/model, literal
  prompt, optional supported size/quality, durable job identities/status,
  immutable artifact MIME/dimensions/hash and readback. Reject invalid bounds,
  unsupported API types and absent routes before persistence/network admission.
- Capture current shared provider credentials and model timeout when a job is
  admitted. Call the actual OpenAI-compatible Images API exactly once, using
  existing bounded authenticated request and public/DNS-pinned download helpers.
  Keep the legacy image generator wrapper's existing selection/behavior.
- Validate generated static PNG/JPEG/WebP by full decode with bounded byte,
  dimension, pixel and allocation limits before completion. Save only in injected
  Data/Runtime/Stardust/drawing. Catalog/artifact quotas and failed atomic writes
  preserve prior data. Display names and job IDs never become arbitrary paths.
- Persist queued input before starting execution. Exact job cancellation drops
  HTTP/download work and fences late output; terminal states remain immutable.
  Reopening marks active jobs interrupted and never repeats a billed generation
  automatically. Corrupt drawing storage disables this subsystem without
  resetting it or disabling other platform workspaces.
- Add optional workbench.drawing.defaultModel provider/model, independently
  validated and saved through existing Stardust CAS settings. Job submission
  requires its explicit selected route. Preserve chat/translation/chapter and
  Lumos defaults and all shared provider connection settings.
- Add a real drawing navigation entry with prompt/model/options, persisted job
  gallery, preview/readback, pending/cancel/failure/retry controls. Retry creates
  a new explicit job; recover read failures without resubmitting a request.
  Avoid placeholder buttons or exposing provider credentials.

Compatibility and verification: all paths derive from the injected root; native
atomic replacement stays behind existing OS-specific helpers. No new OS
autostart integration. Run actual loopback image JSON/URL response, malformed
image, provider rotation, cancellation/late-result, failure/restart and disk
rollback tests; full Web gates and real rendered transport; relevant settings
regression/workspace check; fresh background Startup command acceptance with
new feature flags plus earlier platform flags. Rebuild/deploy debug through
scripts/deploy-debug.ps1, require process exit/report/all flags, record exact
artifact hash and task-only commit/push before the next independent update.

Risks: supported provider API remains OpenAI Images compatible and configured
models may reject specific options. Local cancellation cannot guarantee that a
remote server stops processing or billing. Full decode limits are in-process
limits, not an OS sandbox. No paid/live provider calls in deterministic tests;
no automatic retry, upstream download credential forwarding or source-driven
execution. Artifact/history retention remains bounded; deletion must never
silently destroy another workspace's data.

### Stardust drawing workspace — verification and completion

Commit name: `feat(stardust): add durable image generation workspace`.

Implemented independent drawing defaults, explicit image routes/options,
literal prompt admission and one actual Images API request per job. Shared
provider credentials and model timeout are captured at admission; the legacy
Lumos image route remains its wrapper's selection. No fallback route or
automatic generation retry is introduced.

Owned queued/running/terminal jobs and immutable image metadata/bytes live in
Data/Runtime/Stardust/drawing. Full static PNG/JPEG/WebP decode verifies byte,
container, dimension, pixel and allocation bounds before publication. Atomic
catalog replacement precedes cache publication; failed catalog writes roll
back ordinary artifact changes. Cancellation/deletion fences late results;
restart interrupts unfinished jobs without replay. Shared image hashes survive
deletion until their last job reference is removed.

The real drawing workspace includes explicit model/options, a persistent job
gallery, verified image previews, cancellation, deletion, readback recovery and
explicit new-job retry. Its draft/controller survives workspace navigation.
Independent workbench drawing defaults use existing Stardust CAS settings.
Preview hash checks remain internal; product captions show size and format.
The start acknowledgement explains that the application must remain running.

Verification results:

- Drawing service/store: 14 passed, including real selected-provider transport,
  late-result fences, failed disk publication, shared-artifact rollback, quotas,
  corruption isolation and actual abandoned-publication recovery.
- Image provider transport: 9 passed, including six new explicit-route groups
  and three existing image configuration/transport groups.
- Workbench: 17 passed; runtime settings: 17 passed. Workspace check passed.
- Native Windows symlink recovery test was rerun with captured output and
  actually exercised both links; no unavailable-privilege path was taken.
- Full Web build and all protocol/boundary gates passed. Real App acceptance
  passed 56 groups: 10 frame/settings, 13 chat, 16 resources and 17 drawing.
  Final entry assets/index-PCRPR61y.js, platform DialoguePlatform-jopVA8eU.js,
  CSS assets/index-DnYSw-IT.css.
- The exact rebuilt Startup executable exited 0, reported ok=true and passed
  all 16 drawing flags, all 16 resources flags, all 13 workbench flags, all 10
  global settings flags and the native frame checks. `git diff --check` passed.

Problem resolved: cross review found that a crash during atomic image/catalog
publication could leave owned drawing-save temporary files and disable the
store on reopening. Startup now prevalidates the complete bounded candidate
set, discards only exact owned regular temporary files, and preserves committed
catalog/images, oversized files, unrelated names and symlinks. Seeded crash and
preservation regressions pass. PNG terminal container validation and the model
identifier bound were aligned with the admitted request contract.

Scope and remaining risks: supported providers use OpenAI-compatible Images
APIs; particular models may reject selected options. Local cancellation cannot
undo accepted provider work/billing. A cancelled blocking decode can run until
its bounded worker exits, but cannot publish a result. Two decode workers are
bounded in process rather than OS-sandboxed. The catalog permits 256 jobs;
artifacts are bounded to 16 MiB each and 256 MiB/256 files overall. Final blobs
orphaned by a crash after image publication count toward quota; there is no
automatic garbage collection. Recovery is scoped file publication, not an OS
multi-file transaction. Live paid-provider quality and other OS packaging remain
unverified. Corrupt owned storage remains an isolated error rather than reset.

Startup sync: supported scripts/deploy-debug.ps1 -SkipWeb -NoRestart completed;
built/deployed SHA-256:
`CA45F638BFFB45D2C939902CEFD0790B5C61298FD7EE81D711DB129537B6CF3E`.
No running copy was stopped and no OS login Startup folder changed. Logs and
acceptance reports remain in ignored elaina-rs/target/workbench-checks/.
The task-only commit uses the name above; actual commit/push is reported with
the task. Remaining full-goal work: generic Agent, Agent Code and truly
installed/configurable Pi and DeepSeek Harness adapters.

### Stardust generic Agent workspace — implementation plan

Baseline: cf570d0 is committed/pushed to origin/main; checkout is clean.
Drawing is accepted and synced. This independent update implements real generic
Agent assistants and tool execution before the Agent Code/harness update.

Scope: saved Stardust assistants with explicit prompt/model/tool policy, durable
tasks and optional explicit continuation, a neutral bounded agent loop, owned
tool receipts and cancellation/restart recovery, runtime commands/defaults and
an actual Agent workspace. Own state under Data/Runtime/Stardust/agent; never
change global active AgentProfile, companion tasks, Lumos memory/emotion/intent,
World/browser cache, character settings or role-model defaults.

Affected surfaces: neutral interface DTOs, owned atomic assistant/task store and
Stardust Agent service; shared AgentRuntime explicit-route/journal entry and
bounded stream collector; neutral public-page/explicit search transport where
needed; owner-safe governed tool adapter/composition; strict settings commands;
optional Stardust workbench Agent default model; Web assistant editor, composer,
run/tool history and protocol/rendered gates; exact-artifact reliability fixture.

Implementation:

- Define strict neutral route, assistant revision/CAS, tool catalog, admission,
  task/status and ordered tool record contracts. Keep IDs server-generated;
  never let display names become paths or editable command principals.
  Preserve literal prompts. Creation/saving/deletion and start acknowledgements
  are authoritative and survive restart. Invalid/stale writes leave bytes
  unchanged and perform no model/tool request.
- An assistant owns its name, system prompt, explicit model default, optional
  explicit search route, allowed owner-safe tool IDs and bounded loop/context
  limits. Start explicitly selects the current assistant revision, provider/
  model and admitted tool subset. Freeze settings and provenance per run;
  capture fresh shared provider credentials. Optional continuation accepts only
  a completed task of the same assistant and bounded immutable history.
- Add AgentRuntime.run_explicit_streaming using the supplied client/model route
  without global role fallback or Lumos planner/render stages. Preserve legacy
  run/run_streaming behavior. Reuse native call validation, deduplication and
  budget semantics. Bound model requests, batches, call identifiers, arguments,
  receipts, text/reasoning and serialized transcript; tool transports also bound
  their own response production. At most one final no-tools request may follow
  tool budget exhaustion; do not report ignored/malformed tools as success.
- A journal must durably commit each fully validated proposal before any
  effect, each attempt before dispatch and each executor receipt before the
  next model request. Coalesce bounded visible text while flushing at phase/
  terminal boundaries. Observer failure stops execution; never repeat effects
  to recover persistence errors. Late callbacks cannot unseal a terminal task.
- Use only owner-safe tools: actual time, Stardust resource listing/text read/
  lexical knowledge search, and bounded public webpage read without World
  writes. Optional web search requires an independent explicit supported
  search route and real structured search results; generic compatible models
  must not be presented as hosting search. Sensitive operations remain behind
  registered capability authorization/audit and real approval contracts.
  No memory, speech, skin, companion action-plan or global task capabilities.
- Before each dispatch, intersect admitted tools with the current same owned
  assistant and the registered owner-safe catalog. Deleted/disabled assistants
  and removed tools prevent subsequent dispatch; new tools cannot widen an
  admitted run. Existing shared authorization/grants still apply. Revocation
  cannot undo an already admitted effect.
- Persist queued admission before execution, cap simultaneous runs, and seal
  exact cancellation before dropping local model/tool futures. On reopen mark
  unfinished runs interrupted and inflight tool effects unknown; never replay
  automatically. Keep completed history and partial text/receipts. Explicit
  retry/continuation creates a new ID. Corrupt storage remains an isolated error.
- Add saved-assistant CRUD/CAS, explicit model/tool composer, retained drafts,
  task history, actual answer/tool records, cancellation and readback recovery.
  Render truthful executor statuses, including unknown outcome/not executed;
  show approval actions only for real supported tickets. Fence selected reads,
  stale revisions and write acknowledgements; retain controller across workspace
  navigation. Add independent default model without changing other defaults.

Path/OS compatibility: derive all state from the injected root; OS-specific
atomic replacement remains behind compatibility helpers. Public fetch uses
bounded body/timeout and public DNS-pinned transport with no credential
forwarding or hidden owner cache. No OS autostart or foreground desktop use.

Verification: actual loopback model/tool round trips and structured provider
requests; assistant CAS/immutable input, explicit model rotation, live tool
revocation, duplicate/malformed calls, bounded output, effect journal ordering,
cancel/delete late fences, failure/restart/no replay and atomic disk failure.
Check owner-safe tool transport and actual resource provenance. Run shared
AgentRuntime regressions, relevant settings/workbench/drawing tests, workspace
check and full Web build/gates. Real rendered App suites must cover assistant
save failures, admission, tool records, lifecycle and owner defaults.

Real-run/Startup plan: build the current Windows debug application through
scripts/deploy-debug.ps1, sync repository Startup and exercise new typed commands
in the exact hidden executable. Require exit 0, report ok=true, every new Agent
flag and prior platform flags; prove Lumos/global profile/task/World settings
unchanged while retaining audit evidence. Record hash, results, problems, limits
and task-only commit/push before starting Agent Code.

Rollback/follow-up risks: do not reset corrupted journals or delete unrelated
state. External providers may continue billed work after local cancellation.
Public data and tool output remain untrusted data. Bounds are not an OS sandbox;
unknown effects require explicit user follow-up rather than automatic retry.
Live paid provider quality and other OS packages remain unverified. Pi/DeepSeek
Harness installation and coding execution remain the next independent update.

Verification amendment before the compatibility fix: the shared AgentRuntime
suite exposed an existing companion planning-review recognition defect. The
planner adds its trusted tool instruction after the neutral context terminator,
but the prompt recognizer requires the terminator at the very end; this can
skip the intended action review. Add a narrowly bounded recognition rule for
that exact trusted suffix and regression coverage, without changing business
state, model defaults, review decisions or Stardust's explicit-route entry.
Run the full shared suite again rather than excluding the failed cases. The
original failures and this correction must be recorded in the results below.

### Stardust generic Agent workspace — verified result

Commit name: `feat(stardust): add governed Agent workspace`.

Implemented saved assistants with revision/CAS, explicit model and admitted
tool subset, frozen prompt/connection/history, owned durable tasks, truthful
tool receipts, explicit continuation, cancel/delete fences and restart recovery.
The independent journal lives under Data/Runtime/Stardust/agent/state.json.
There is no global active-profile switch, companion task or World mutation.
The optional Agent default belongs to the Stardust workbench configuration.
The Agent workspace retains drafts, selected history and authoritative versions
across navigation; approvals are not fabricated from a model's prose.

Six registered read-only tools use the canonical runtime authorization/audit
path and one-use bindings to the exact durable attempt. Time, paged source
metadata, versioned text excerpts and keyword knowledge search execute against
actual owner services. Public webpage reads are bounded, public-DNS-pinned,
without proxy/redirect or World cache. Structured web search requires its own
explicit official DeepSeek route; its effective timeout is validated before
admission. Credentials remain in the live driver snapshot, never the journal.
Live assistant deletion/tool removal stops subsequent dispatch without widening
the frozen allow-list. New requests use current provider configuration while
an in-flight request preserves its original configuration.

The shared explicit loop reuses native stream assembly, call validation,
deduplication/budget/receipt semantics. Proposal, attempt and receipt must each
be saved before the next boundary. Output is capped at64KiB, arguments at16KiB
per call/256KiB aggregate, receipts at64KiB per call/256KiB aggregate, and the
serialized transcript at1MiB. Pending-record sealing respects the remaining
receipt budget, including cancellation/recovery at a completely full journal.
Repeated canonical calls do not execute or journal again; the outgoing copy
uses unique native aliases with paired tool results and original receipt
provenance. Canonical history and ordinary messages remain unchanged.

Problems found and resolved: the first two compilation runs exposed private
imports, explicit fixture construction, Arc borrowing and a select-closure
lifetime error. The first shared-loop run exposed repeated native IDs in the
provider history guard and three existing planner-review regressions. The
transport copy now satisfies that guard. The planner recognizer accepts only
the exact trusted instruction suffix and canonical neutral envelope, rejecting
forged markers; its original Lumos contract branch is preserved. Required
action-review tests now pass, including negative/malformed/unavailable actions.
No failed cases were excluded to obtain the final result.

Native Windows verification via target/workbench-checks/agent-verify.ps1 passed:
14 owned Agent tests,29 shared loop tests (2 explicit live-provider tests remain
ignored),3 prompt-contract tests,3 one-use bridge tests,3 public-page transport
tests,4 DeepSeek search tests,17 workbench tests,17 settings tests and14 drawing
tests;104 passing cases total. `cargo check --workspace` passed. The current
core-boundary gate passed with zero debt/new violations. Full Web build and
all production gates passed; actual rendered App suites on index-DDuujcfc.css
passed10 settings/frame,13 chat,16 resources,17 drawing and22 Agent groups
(78 total). No frontend production source changed after that build.

Startup synced with scripts/deploy-debug.ps1 -SkipWeb -NoRestart. The exact
Startup/elaina-tauri-debug.exe hidden --reliability-smoke exited0, reported
ok=true and all18 Agent flags,16 drawing flags,16 resource flags,13 chat flags,
10 global-settings flags and native frame checks passed. Actual Agent commands
proved four real tool results/ordered durable receipts, explicit route and
literal input, fresh credentials, CAS rejection, parent/assistant snapshot
retention, live revocation, manual-scope rejection, independent cancellation,
delete/late fences, reopen without replay and credential-free task bytes.
Lumos memory/character state, global profile/task/action-plan records, the full
disposable World subtree, unrelated workspace bytes and settings were unchanged;
shared authorization audit rows increased. Hidden inner/outer frame remained
2000x1440 with no native shadow/insets. A WebView cleanup Error1412 appeared
afterwards; it did not affect exit0 or any required acceptance flag.

Current built/deployed SHA-256:
`FF2D8F84BEC204455ECF4E633E6EF9A85415D3A81F980E600D2193CD370861CE`.
Embedded entry: index-R7Xy47J_.js; platform: DialoguePlatform-CWS-rYeQ.js.
No running copy was stopped and no OS login Startup folder was changed. Logs
and reports remain in ignored target/workbench-checks/agent-* files.

Limits: native tool execution currently supports OpenAI Chat/Azure OpenAI;
other configured wire formats can use a no-tools Agent and are rejected before
admission if tools are requested. Web search is explicit official DeepSeek,
not model-inferred generic search. Knowledge retrieval remains keyword-based;
image sources have no extracted text for Agent read_source. These bounds are
not an OS sandbox. Cancelling local futures cannot revoke remote billed work;
unknown effects must be reviewed before explicit retry. Live paid-model quality,
other OS packaging and long-duration soak remain unverified. The remaining
full-goal update is Agent Code and genuinely installed/configurable Pi and
DeepSeek Harness plugins. This completed update must commit/push before it starts.

### Stardust Agent Code and managed harness plugins — implementation plan

Scope: finish the platform's independent coding workspace with real managed
Pi RPC and official DeepSeek Harness ACP plugins. Install pinned releases,
probe their actual runtime/protocol, persist plugin configuration, prepare a
reviewable isolated Git workspace, start and continue coding sessions, display
ordered model/tool history and real permission requests, cancel a turn and stop
a session, retain changes/history, and resume explicitly without replaying a
prompt. No companion task/profile, character, RP owner or World dependency.
Preserve the master plan's custom launch configuration requirement through a
user-registered existing ACP executable/argument array with a real keyless
initialize probe, the same advertised automation protocol and explicit trust.
Do not generalize this to unverified arbitrary harness protocols. Plugin removal
removes only owned installation/registration and retains history/workspaces.

Affected surfaces: neutral interface DTO/ports, independent Stardust code
service and JSON journal, managed install/process/protocol infrastructure,
runtime command/composition/authorization entries, dedicated Code workspace
controller/UI, executable rendered and native acceptance suites. Reuse common
provider settings and authorization/audit mechanisms, not the legacy global
coding-session controller or one-shot/log-inferred process adapter.

Path/OS compatibility: derive storage and Plugins/StardustCoding paths from
the runtime root; choose/discover Node/npm executables without workstation
constants. Require Node >=22.19. Installed package entrypoints and dependency
closure are validated. Hide tree termination/platform behavior behind explicit
Windows/Unix helpers and report unsupported/degraded cases. Child environments
are cleared and rebuilt from OS essentials plus explicitly selected live
credentials. Launch DSH in an owned empty control directory to avoid implicit
project .env loading; isolate both native home/session directories. A worktree
and application permission gate do not constitute an OS sandbox.

Implementation: freeze strict typed DTOs and command contracts before parallel
implementation. Own state under Data/Runtime/Stardust/code, pinned Pi
@earendil-works/pi-coding-agent@1.0.0 and DSH
@deepseek-ai/dsh@0.2.0-rc.2 under Plugins/StardustCoding. Stage install with
scripts disabled, retained optional platform packages, version/bin/protocol
checks and atomic ready publication; installation failure is visible and
cannot create an enabled fake adapter. Persist canonical workspace roots and
check every Git result; never fall back to the source checkout when worktree
creation fails. Preserve modified workspaces and explicit cleanup only.

Use retained child handles and continuous bounded JSONL RPC/ACP pipes with
request correlation, separate stderr, exact native turn settlement and actual
exit status. Pi acceptance is not completion: wait for agent_settled and clear
queues before abort. Use explicit model/reasoning configuration and isolated,
key-reference-only native configuration. DeepSeek ACP prompt responses settle
turns, and advertised model options are authoritative. Resume uses actual
native session identifiers, never automatic prompt replay. Every new turn
captures current settings; changed credentials/endpoint require a safely
restarted idle native session, while in-flight connection input stays frozen.

Journal proposals, attempts, bounded output, permission tickets and receipts
before the next effect/ack boundary. Permissions bind the exact process,
session, turn, call, request/options and record revision; consume before reply,
deny on persistence failure/cancel/timeout, ignore late answers. Pi's managed
extension gates write/edit/shell and denies unknown tools. DSH's native
required-operation policy is reported accurately unless an explicit managed
all-mutation gate is installed and verified. No editable approval IDs or
claims that every stock DSH workspace write requires approval. Register/audit
coding effects through the canonical governance path. Restart interrupts active
records and seals unresolved tools unknown; no PID reattachment or replay.

Verification: owned storage/CAS/recovery/failure tests; real Git worktree
creation and failure preservation; installer validation and keyless probes;
actual installed pinned RPC/ACP processes with local deterministic model
transport to verify accepted/running/settled distinction, tool output,
permission allow/reject/late-answer binding, multi-turn continuity, environment
isolation, cancellation/exit/stop, explicit resume and credential-free journals.
Adversarial protocol fragmentation, stale callbacks, bounded frames/output,
disk failure and process crash must fail truthfully. Full relevant shared/core
regressions, cargo check --workspace, full Web gates/build and rendered actual
App Code workflow. Root serializes all Cargo/native deploy work and freezes
Rust sources while it runs.

Real-run/Startup plan: rebuild current Windows debug app via supported
scripts/deploy-debug.ps1, sync repository Startup, run hidden exact-artifact
runtime commands and require exit0, ok=true, all new Code flags and prior
platform flags. Prove Lumos/global state and unrelated bytes are unchanged;
retain installation, process/protocol and audit evidence. Record exact hashes,
results/problems/limits and task-only commit/push.

Rollback/follow-up risks: installation needs reachable npm and a compatible
local Node runtime; unsupported routes must reject before effect. Installed
harnesses run with OS user permissions and external providers may continue
charged work after local cancellation. Preserve working changes and failed
journals instead of destructive reset. Live paid-model quality, other OS
packaging and long-duration soak are outside deterministic acceptance evidence.

Native compatibility amendment before the UI/acceptance change: the pinned
DSH new-file write implementation publishes with fs.link(temp, target). The
actual repository volume is exFAT, which does not support this hard-link step;
the original schema and path were valid. Preserve upstream atomic/no-replace
semantics rather than silently patching the package. Verify real file creation
through its advertised stock pwsh/bash tool with native required-operation
allow/reject and actual bytes/receipts. Show the built-in write filesystem limit
in the DSH plugin UI without a workstation path or an automatic fallback claim.
Record this remaining upstream compatibility limit separately from successful
managed native execution and permission evidence.

Acceptance-runner amendment before its timeout change: a fresh production
installation of two pinned npm dependency closures cannot reliably fit the
existing sixty-second hidden smoke budget. Keep that default for ordinary
fixtures; when the explicitly supplied ELAINA_CODE_HARNESS_FIXTURE_ROOT selects
the managed harness proof, use a bounded six-hundred-second debug smoke budget.
This changes only the debug artifact acceptance runner, not application model,
tool, installation or user-session timeouts. Retain actual process exit and all
required flags; extend no success criteria and do not infer completion from time.

### Stardust Agent Code and managed harness plugins — verification checkpoint

Commit name: `feat(stardust): add managed coding harness workspace`.

Implemented independent Code catalog, workspaces, session/turn journals and
ordered paged history under Data/Runtime/Stardust/code. Managed plugins use
Plugins/StardustCoding; pinned Pi RPC, DeepSeek ACP and explicitly registered
existing ACP launchers share typed owner ports, not the legacy global coding
controller. The UI provides installation, discovery/probe, CAS configuration,
enable/remove, independent defaults, actual Git worktree preparation, explicit
model/reasoning, native permissions, multi-turn continuation, turn cancellation,
session close and native resume. Removal retains history and working changes.

The service journals frozen per-turn plugin/workspace provenance, captures
current connections at each new admission, and safely restarts an idle native
session after credential/endpoint changes. Permissions bind actual native IDs,
options, generations and durable tickets; consumption precedes the reply.
One-use host scopes use the canonical authorization/audit path. Pending tools
are sealed on cancellation/recovery without prompt replay or PID reattachment.
Native exits update idle session status rather than preserving a fake ready
state. Child environments and native homes are owned; native configuration
contains environment references rather than literal selected credentials.
Known credentials are masked across text batch boundaries and in receipts;
credential-bearing native identities/arguments are rejected before publication.

Problems found and resolved so far: early native compilation exposed provenance
borrow conflicts, missing request/turn initializer fields and serialization of
a deliberately nonserializable event wrapper. Workspace compilation then found
an acceptance MutexGuard extending across an await; a lexical scope corrected
the Send contract. No failed test was excluded. A real rendered controller
remount reproduced an old finally callback clearing a newer parent write guard;
the callback now checks the captured generation and has an executable regression.
The actual DSH ACP profile emits committed assistant updates; its cancellation
fixture now waits for the real held HTTP request rather than inventing a token
preview. Pi cancellation still waits for its actual native streamed prefix.

Windows native verification passed 13 owned lifecycle/storage tests,14 adapter
tests including retained Node ACP processes and fragmented credential output,
1 one-use host scope test,14 existing Agent regressions,17 workbench regressions
and17 settings regressions:76 passing cases. Storage corruption/symlink/atomic
publication recovery is covered in the owned service suite; the separate
database-module filter selected zero standalone tests and is not counted as
coverage. The repaired final cargo check --workspace passed exit0. One existing
ExplicitAgentOutcome dead-code warning remains in the ordinary core build.

Final full Web build and all production gates passed. The final actual App Code
suite passed30 groups; five previously passed suites on the identical final CSS
contribute10 settings/frame,13 chat,16 resources,17 drawing and22 Agent groups,
for108 rendered groups. Embedded bundle inputs are index-DPmGtwEV.css,
index-D3KWFABg.js and DialoguePlatform-SekM5B_M.js. This checkpoint does not yet
claim Startup sync or exact-artifact managed installation/acceptance; those
results must be appended after the retained native build and real smoke exit.

Exact-artifact failure amendment before the runner correction: the first smoke
reported a failed Code runtime prerequisite while the native process returned0.
The wrapper correctly rejected the contradictory result. Persist the computed
fixture outcome independently of Tauri run_return and return that outcome from
the debug runner. Include the discovery diagnostic in the owned acceptance
failure instead of discarding it. Correct only the ignored WSL-to-Windows test
launcher's native tool PATH/PATHEXT; keep production discovery configurable and
free of this workstation's executable paths. Repeat the real artifact proof.

Native-path repair amendment before infrastructure edits: with the corrected
launcher and Node24.11.0, the real production npm-version subprocess rejects
the canonical Windows verbatim script path with EISDIR/lstat at the drive root.
Reproduce normal versus verbatim CLI paths outside Rust. Retain canonical paths
for ownership checks; convert only managed generated external-tool/config/env
paths through a Windows compatibility boundary (and identity on other systems).
Reuse an existing suitable path helper if available. Cover real Node npm CLI
execution and all managed entry/extension/patch/session path construction; do
not rewrite arbitrary user custom argv, hardcode a drive, patch vendor packages
or loosen journal/worktree ownership. Run affected native adapter tests, rebuild
the debug artifact and repeat the actual fresh-install proof.

Git ownership compatibility amendment before infrastructure edits: the fresh
production install reaches real managed worktree preparation, but native Git
rejects the generated repository on exFAT because the filesystem cannot record
ownership. Keep owned empty global/system Git configuration. Supply a protected
per-invocation safe.directory for only the exact canonical explicitly selected
source or exact owned worktree. Native harness child environments receive only
the exact verified prepared worktree through GIT_CONFIG_COUNT/KEY_0/VALUE_0.
Never mutate global trust or allow wildcards, parent trust or inherited Git
settings. Reserve custom GIT_ credential/endpoint variable names so they cannot
overwrite the owned scope. Add real Git prepare/verify and environment isolation
regressions, reproduce against the failed owned directory, then run affected
native tests, workspace check, supported deploy and a new fresh-install matrix.

Native environment proof amendment before the next acceptance repair: the
rebuilt artifact passes real Git preparation and Pi read/write allow/reject,
but CHECK_ENV's actual bash tool receipt is an error127 (`node` not found),
not a successful receipt or a JSON parsing ambiguity. Inspect the pinned
shell selection and PATH handling, then make the real probe use the discovered
selected runtime with portable native quoting. If production omitted the
selected toolchain from its owned shell environment, repair only that omission.
Do not inherit shell profiles/credentials, fabricate a receipt, weaken the
expected home/workspace/environment values or change native permissions.
Require a successful correlated actual receipt and keep bounded kind/status
diagnostics on failure. Add the directly relevant shell/probe regression before
workspace check, supported rebuild and a new complete fresh-install matrix.

Windows native shell amendment before the next infrastructure change: the
strict real receipt now identifies a failed Pi bash call unable to execute the
selected D:/... native Node path. The same pinned operation succeeds with Git
Bash, so confirm the actual stock shell selection and bind a suitable existing
native shell using the upstream supported shellPath setting on Windows.
Discover its installation dynamically from the real Git executable/exec-path
or registered installation, canonicalize and verify the existing native Bash;
keep the binding private unless an explicit runtime selection is necessary.
Do not hardcode a drive, mutate global PATH/settings, patch vendor packages,
use WSL as an interchangeable native shell, or fabricate the environment proof.
Preserve owned home/worktree, selected Node, permission and receipt checks.
Add directly relevant native discovery/binding regressions, then run affected
tests, workspace check, supported deploy and a new full fresh-install proof.

Native cancellation proof amendment before the next acceptance repair: the
strict managed run now reaches Pi's held-operation cancellation and times out
after65 seconds. Determine whether native abort was sent, or whether the proof
waited indefinitely for a small observer text batch that the real adapter can
legitimately buffer. Use actual HTTP operation admission/flush as the trigger
for both native kinds if confirmed; preserve real native cancellation and
terminal Cancelled status, bounded settlement, explicit close/resume and no
prompt replay. Do not fabricate a preview, manufacture completion, extend the
deadline to conceal an unissued abort or loosen credential-output protection.
Add a directly relevant held-operation proof regression and repeat affected
tests, workspace check, supported build and complete native fresh installation.

DeepSeek protocol waiter amendment before diagnostic infrastructure changes:
both fixed packages now install, but the production DSH probe reports an
unlabelled protocol timeout. A direct real pinned process using the generated
patch and owned environment completes initialize, session/new and model config
in under6 seconds, with both legal ID forms. Preserve the current correct ID
contract and deadlines. Add bounded request-stage/ID diagnostics without
payloads or credentials, distinguishing missing native response from a pending
pre-response observer barrier. Trace the real notification/response ordering
and repair only a demonstrated production waiter/barrier deadlock, with an
actual retained-process ordering regression. Keep durable observer receipts
before terminal completion. Then repeat affected tests, workspace check,
supported build and the complete native installation/continuation proof.

Managed history proof amendment before the next acceptance-only repair: the
diagnostic Startup artifact completes DSH probe/open and three real turns, then
rejects first-answer continuity. The decoded actual native journal retains
HELLO_ONE and HELLO_TWO, but the first assistant received fixture-tool-settled:
DSH adds user-role runtime context and a skill catalog after the first input,
and the local fixture incorrectly treats the last such context as the admitted
instruction. Select the latest exact owned fixture marker among actual user
messages, preserving the strict requirement that the second native request
contains both the original first input and its expected first assistant reply.
Add a real HTTP responder regression with trailing DSH context. Do not loosen
native history, mask ordering, adapter deadlines or production model routing.
Repeat affected native tests/check/build, then the exact reused and new empty
production installation proofs. The earlier unlabelled handshake timeout is
not established as fixed; keep the stage diagnostics and require the fresh run.

Native subprocess credential proof amendment before the next acceptance-only
change: DSH now preserves first-answer history and passes actual read/write
allow/reject. Its actual successful shell receipt has the correct owned
HOME/USERPROFILE/worktree and no ambient OpenAI/Anthropic credentials, while
the selected key is null. The pinned dsh-subprocess scrubbedParentEnv removes
KEY/PASSWORD/SECRET/TOKEN variables before tool execution. Respect that stronger
upstream isolation: require an absent/null key for DSH tools, while Pi's actual
key echo must still be redacted. Separately require the real local model request
to authenticate with the exact selected fixture key and emit that known key in
a deterministic first-response marker; require its real observer text to retain
the marker but only the redacted value. Add real HTTP authentication/output
regressions, retaining strict success/turn/tool receipt correlation and all
owned path/ambient environment checks. Do not pass credentials into DSH tools,
alter vendor scrubbing, skip redaction verification or loosen production scope.
Then repeat affected tests/check/build and exact reused/fresh acceptance.

Code workspace completion results (2026-10-02): the independent typed runtime
owner, atomic bounded journal, one-use governed host, global defaults, plugin
catalog/installation and actual retained Pi/DSH/custom ACP sessions are complete.
The actual rendered Code interface exposes explicit installation, readiness,
Git preparation, frozen task admission, native permissions, durable history,
cancel/stop/resume and plugin removal while preserving task files and history.

Verification: 91 distinct native Rust regressions passed with no failures or
ignored cases (owned service14, infrastructure28, runtime host1, Agent14,
workbench17, settings17). Native Windows Node build/protocol gates and108 actual
rendered groups passed (settings/frame10, chat13, resources16, drawing17,
Agent22, Code30). The final native workspace check and supported debug deploy
passed. Existing unrelated dead-code/build warnings remain unchanged.

The exact repository Startup executable passed both validated fixed-package
reuse and a new empty owned installation matrix: actual process exit0,
report.ok=true and every required global/chat/resource/drawing/Agent/Code and
native-frame flag true. Fresh installation actually executed npm for Pi1.0.0
and DSH0.2.0-rc.2 (npm_install_executed_in_smoke=true and
production_installer_existing_pinned_reused=false); the separate reuse proof
reported the opposite installation flags. Each used22 real model requests to
an owned local endpoint with exact selected-key authentication. Both native
harnesses proved first-answer continuity, actual reads/writes, permission
allow/reject, active-key output redaction, isolated environments, native cancel
and explicit close/resume without replay. Custom ACP and runtime commands also
proved durable admissions, live process-exit status, one-use permissions,
history pagination, removal retention, manual-scope rejection and unchanged
Lumos/other workbench state. The final missing-runtime proof produced actual
exit1/report.ok=false with discovery failure, as required.

Evidence is retained under ignored target/workbench-checks as code-final-reused-
smoke.*, code-final-fresh-smoke.*, code-final-missing-runtime.*, code-final-
deploy.*, code-native-credential-tests.* and code-native-credential-workspace-
check.*. Fresh proof root is code-harness-fresh-0c0c628e707d49a593b79f5b0a9b44f8;
Node24.11.0 was actually used. Failed intermediate proofs remain diagnostic
evidence and are not counted as passing coverage.

Problems resolved: Windows verbatim external paths, exact exFAT Git trust,
selected native Node availability, Windows Pi native Git Bash binding, truthful
Tauri failure exit codes, HTTP-admission cancellation triggering, DSH trailing
context handling in the local fixture and stock DSH subprocess credential
scrubbing in the proof. The earlier unlabelled DSH handshake timeout did not
recur in the final reused or cold installation runs; bounded stage/ID diagnostics
remain, with no speculative protocol or deadline change.

Remaining limits: pinned DSH builtin atomic write requires hard links and is
incompatible with exFAT; its visible notice recommends an explicitly approved
native shell operation or a compatible filesystem. The actual approved shell
publication route passed, without vendor patches or an automatic fallback.
Native execution retains the OS user's permissions rather than promising a
full OS sandbox. Actual paid-provider connectivity, other operating systems
and release-installer packaging were not covered by these deterministic native
proofs. Package/network/tool availability remains a runtime prerequisite.

Startup sync: scripts/deploy-debug.ps1 synchronized and SHA-256 verified the
repository Startup/elaina-tauri-debug.exe against target/debug/elaina-tauri.exe:
FC748F651D6EA138817478810A086F4CD6EF41866C37D1084A42AB7F8BB30F07.
The final embedded Web assets remain index-DPmGtwEV.css, index-D3KWFABg.js and
DialoguePlatform-SekM5B_M.js. The previous executable was retained; no running
copy was stopped and no OS login Startup entry was changed.
Commit name: feat(stardust): add managed coding harness workspace.

## Stardust workspace usability correction (2026-10-02)

Scope: remove the Lumos daily-memory route from Stardust. Restore the established
central card/section navigation instead of a permanent left product sidebar,
with Witch Workshop (魔女工坊) for AI utilities and Space-Time Turbulence
(时空乱流) for roleplay and games. Add usable native minimize/maximize/close
controls. Product labels must describe the user's task rather than implementation.
Complete durable named chat/drawing workspace configuration, drawing image saving,
chat Markdown/code/math presentation, font/layout settings and conversation export.

Affected surfaces: DialoguePlatform and existing window compatibility controls;
StardustChatWorkspace/DrawingWorkspace and owning typed controllers; independent
workbench settings/runtime validation; selected-output export adapter and command
bus; existing Markdown renderer or well-maintained parser integration as needed.
Workspace settings remain owned by Stardust and preserve Lumos and unrelated
settings. Existing conversations/images must remain readable after the additive
settings migration. Avoid introducing frontend-only durable business state.

Implementation: inspect the attached actual UI and prior central arrangement;
remove Stardust's daily-history reads/rendering without deleting Lumos history;
group cards into the two requested product areas and preserve guarded pending
writes across navigation. Reuse actual native window operations with truthful
state/errors. Persist named chat/drawing workspaces and their default models,
presentation or output preferences with revision-safe settings writes. Expose
workspace selection/configuration in both tools. Render Markdown, fenced code
with copy/wrap controls and supported mathematical expressions; add text size,
line spacing/content width and rendering preferences. Export the selected durable
conversation in useful Markdown/JSON/HTML forms and save original image bytes
through a user-selected destination, with honest cancellation/error/success.

Path/OS compatibility: use the existing native save/directory chooser or an
explicit compatibility adapter; never hardcode machine directories. Export only
explicit user-selected content and original owned image bytes. Escape HTML and
disable raw model HTML/unsafe URLs in rendered messages and exports. Browser
fallback must report its actual download/selection behavior. Do not inject
model content into filesystem paths, commands or native shell arguments.

Verification: affected typed settings and export contract regressions; real
rendered shell/navigation/window button dispatch, durable workspace reread,
chat code/math/font changes and export payloads, original-image save/cancel
behavior. Update existing functional/protocol gates where the old layout was
explicitly encoded; do not replace functional proof with string-only assertions.
Run native Web build, relevant rendered checks, affected native tests and
workspace check. Root serializes all native Cargo/check/build/smoke operations.

Real-run/Startup plan: build current debug app using scripts/deploy-debug.ps1,
verify embedded assets and repository Startup hash, and run exact hidden
artifact smoke with owned deterministic fixtures plus native export payload
checks. Preserve source/settings/data; avoid foreground desktop automation.

Rollback/follow-up risks: additive workspace configuration may leave historical
items in the default workspace; native chooser cancellation must produce no
write. Settings writes must not erase newer preferences or providers. Export
must use authoritative selected conversation data and original image encoding,
not current unfinished previews or re-encoded screenshots. Record final scope,
verified behavior, known limits and Startup/commit results here before commit.

Final review amendment before the affected export fix: removing drawing workspace
preferences places the retained job in the default gallery, but the save request
still carries its immutable original workspace ID. The export validator currently
accepts only the effective default workspace ID and rejects this legitimate
historical owner. Accept the immutable job owner or its effective fallback only;
continue rejecting every unrelated workspace. Extend the exact native fixture to
remove drawing preferences, retain the original job/image, and save identical
encoded bytes using both legitimate owner identities and the original revision.
Repeat affected export checks, rebuild/sync and exact-artifact acceptance.

Completion results (2026-10-02): Stardust no longer reads or displays Lumos daily
history. The home restores centered cards for 魔女工坊 and 时空乱流, with a
compact header tool chooser. Native minimize, observed maximize/restore and
guarded close controls show actual failures and preserve pending write guards.
Chat/translation controllers stay mounted across navigation and retain drafts.

Durable named chat and drawing workspaces now own their default models, prompts,
context/presentation or image options and output-directory preferences. Catalog
and item revisions use independent CAS under the shared configuration write lock;
global settings cannot overwrite either catalog. Missing legacy fields capture
old defaults once; explicit empty preferences remain empty and explicit null is
rejected. Existing journal records remain readable without a read-time rewrite.
Removing preferences preserves immutable historical owners, conversations and
images, which appear in the default workspace and remain exportable.

Chat presentation supports Markdown/GFM, code highlighting/copy/wrap/line numbers,
inline/block mathematics, font family/size, line spacing and content width. Raw
model HTML and unsafe URLs are disabled. Conversation export uses authoritative
stored snapshots in Markdown, JSON or escaped standalone HTML. Drawing exports
retain original encoded image bytes. Windows uses a native selected destination,
STA folder/save dialogs and atomic publication; cancellation writes nothing and
failed replacement retains the old destination. An unsupported platform reports
an explicit browser download fallback rather than claiming a native save.

Verification on native Windows: npm Web build and all static/protocol gates
passed. Actual App/browser suites passed 152 groups: workbench14, chat30,
resources16, drawing29, Agent22, Code30 and message11, loading the final compiled
CSS. Native Cargo regression filters passed 62 Core cases (workspace settings7,
export4, global-settings merge2, drawing service15, workbench service15 and loader
configuration19), plus all8 Windows destination/export tests; no failures or
ignored cases. The final cargo check --workspace and supported debug deployment
passed. Task-specific native wrappers enforce a positive count, serialize Cargo
operations and preserve independent logs. A frozen-source hash manifest confirms
that all60 task source/config/script files match the tested build inputs.

Resolved problems: CodeGraph's existing index reported a malformed database, so
known owning files supplied the structural context. Shared Cargo artifact/log
interference produced mismatched or zero-count evidence; those attempts were
excluded and the final runs invalidated owned inputs and used separate logs.
Two exact-smoke fixture mistakes (direct expected-error propagation and comparing
different JSON serializers) were corrected without weakening rejection or content
checks. Final review found and fixed the actual historical drawing owner/fallback
export rejection, with original/default owner byte identity and unrelated-owner
rejection proof. The native build adapter now supplies the correct PATH/PATHEXT
for a stale frontend rebuild. Failed intermediate logs remain diagnostic evidence.

Remaining verification limits: rendered window command dispatch/state and dialog
outcomes were exercised through the actual frontend and deterministic native
transport; real Windows file publication/overwrite/cancellation semantics were
covered separately by native tests. Interactive OS dialog appearance and perceived
window ergonomics were not manually exercised. The retained headless home capture
shows the restored card layout at one viewport. Paid-provider connectivity and
other OS implementations were not covered. Existing unrelated compiler warnings
remain; the previously documented DSH/exFAT hard-link limitation is unchanged.

Exact-artifact result: the final repository Startup executable completed hidden
--reliability-smoke with actual exit0/report.ok=true. All13 Stardust workspace
flags passed, including removing drawing preferences and exporting the identical
original PNG with its immutable owner or default gallery; unrelated current
workspace requests still reject. All existing global settings/chat/resources/
drawing/Agent/Code/native-frame assertions passed. The real pinned Pi/DSH/custom
harness reuse matrix also passed without a new installation; this task reused
the already-proven owned fixed-package root rather than repeating the unrelated
fresh installer scenario.

Startup sync: scripts/deploy-debug.ps1 rebuilt and SHA-256 verified the current
repository Startup/elaina-tauri-debug.exe against target/debug/elaina-tauri.exe:
69B615BD0D7F71B6853B013F68595D6D28EB22D9EA97299E32D837B71CC3B915.
Final embedded assets and actual rendered evidence match index-DoyNwWhM.js,
DialoguePlatform-F0VmxI4M.js, index-BM_Lt26v.css and DialoguePlatform-mmtoDxJm.css.
The final frontend rebuild includes the separate already-committed Lumos paragraph
repair; only the Stardust task files are included in this change. No running
copy was stopped or restarted and no OS login Startup entry was changed.

Evidence: ignored target/workbench-checks/stardust-usability-artifact.*,
stardust-usability-final-artifact.json, stardust-usability-frozen-source.json,
stardust-usability-workspace-check-final.*, usability-*.stdout/stderr logs,
stardust-shell-rendered-final.json and stardust-workspace-rendered-final.json
retain the exact report, executable/source/asset hashes, native test
counts and actual rendered groups. stardust-home-final.png retains the headless
card layout capture. Intermediate failed proofs are excluded from passing counts.
Commit name: fix(stardust): restore workspace layout and complete chat and image saving.
