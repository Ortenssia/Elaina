# V6 Stardust Roadmap

Target: **V6 Stardust (星辰之屑)**

Status: active.

Baseline: `object-architecture-v5.8.0`

Historical Lumos release record:
[V5_ROADMAP.md](../archive/V5_ROADMAP.md)

## Product Target

Stardust is the durable social and interactive surface for focused
long-running dialogue, multi-participant rooms, and standardized mini-games.
Conversations can be browsed, searched, revised with provenance, branched,
resumed, and connected to governed agent capabilities without bypassing
security, privacy, memory, or Lumos boundaries.

V6 does not replace Lumos. Lumos remains the bounded inner-life and intention
system. Stardust gives conversations and shared activities durable identity,
history, recovery, and governed execution.

## Evidence Inherited From V5

V6 starts from these verified constraints:

- `LifeState` is versioned, atomically persisted, recoverable, and migration
  aware.
- Deterministic simulation and protocol-level acceptance harnesses exist.
- Narrative, intent, environment, relationship, and growth histories are
  bounded.
- Recovery and degraded states are explicit rather than silently ignored.
- Proactive behavior records explainable reasons.
- Runtime actions flow through protocol, security, task, capability, approval,
  action-plan, cancellation, and audit boundaries.
- Memora owns retrieved memory, World owns durable artifacts, and Lumos owns
  private internal state and bounded public projections.

## Current Migration Sources

V6.0 must migrate, not discard, the current surfaces:

| Current surface | Current authority | V6 destination |
|---|---|---|
| SQLite `dialogue_history` | Durable dialogue rows grouped by `session_id` | Versioned conversation/message records with stable participant identity |
| `DialoguePlatform.tsx` `roomMessages` | React state | Runtime-owned room timeline |
| `elaina_saved_game_session` | Browser `localStorage` | Runtime-owned activity instance and checkpoint |
| TRPG and Werewolf TypeScript rules | Frontend services and cartridges | Versioned activity adapters behind a common lifecycle contract |
| Social-account `conversation_id` | Connector-local external thread identity | Explicit external-link record, never an implicit room merge |

Migration must be additive and idempotent. Legacy data remains readable until
the migrated destination is verified and rollback evidence exists.

## Shared Identity Model

Focused dialogue, rooms, and activities use one durable identity vocabulary:

- `ConversationId`: durable container for a focused dialogue or room.
- `ParticipantId`: stable actor identity scoped by provider and character/user
  provenance.
- `MessageId`: immutable message identity.
- `RevisionId`: immutable content revision with editor, reason, and timestamp.
- `BranchId`: ordered alternate continuation from a checkpoint.
- `CheckpointId`: bounded context and restart recovery anchor.
- `ActivityInstanceId`: durable game/activity instance linked to a
  conversation.
- `AgentRunId`: governed capability invocation attributed to a conversation,
  participant, and initiating message.

Edits never destructively replace a message. The active revision pointer may
change, while prior revisions and affected branches remain inspectable.

## Ownership Boundaries

- `domain/conversation` owns pure conversation, participant, message, revision,
  branch, checkpoint, and ordering rules.
- `domain/activity` owns activity manifest, lifecycle, action, visibility,
  result, replay, and migration rules.
- `engine/conversation` owns bounded context assembly, checkpoint policy, and
  deterministic speaker arbitration.
- `service/conversation` coordinates Memora retrieval, model calls, and
  conversation-linked agent runs.
- `infra` owns SQLite repositories, migrations, backup, restore, and external
  provider adapters.
- `runtime` exposes operations through `AppRuntime` and existing protocol,
  security, capability, task, approval, cancellation, and audit boundaries.
- React renders projections and sends intents; it is not authoritative storage.
- Activity renderers display legal actions and state projections; they do not
  decide secret visibility or authoritative transitions.

## Privacy And Context Rules

- Private Lumos monologue is never a general conversation input.
- Raw environmental titles, diary prose, participant-local secrets, private
  roles, provider context, and capability grants are not shared implicitly.
- Long conversations use bounded recent context plus versioned summaries,
  checkpoints, and Memora retrieval with source attribution.
- Revision and branch context records exactly which message versions were used.
- External providers receive only the minimum participant-visible projection.
- Every conversation-linked agent invocation records capability, approval,
  progress, cancellation, result attribution, and audit identity.

## Milestones

### V6.0 Conversation Foundation

Goal: establish one durable source of truth before expanding UI behavior.

Deliverables:

- Versioned schemas for conversations, participants, messages, revisions,
  branches, checkpoints, activities, and migrations.
- SQLite repository and transactional ordering rules.
- Idempotent migration from `dialogue_history`.
- Import path for React `roomMessages` and
  `elaina_saved_game_session` snapshots.
- AppRuntime protocol operations for create, read, append, revise, branch,
  checkpoint, resume, and archive.
- Deterministic persistence, migration, restart, ordering, backup, restore, and
  corrupt-state evidence.

Acceptance:

- One authoritative runtime store serves focused dialogue, rooms, and
  activities.
- Re-running migration creates no duplicate conversation, message, participant,
  or activity identities.
- Restart preserves ordering, active revision, branch heads, checkpoints, and
  activity links.
- Legacy data remains recoverable until migration evidence is accepted.

### V6.1 Focused Conversation

Goal: provide a sustainable long-running conversation mode.

Deliverables:

- Browse and paginate complete conversation history.
- Search by text, participant, time, branch, activity, and agent-run linkage.
- Edit through immutable revisions with visible provenance.
- Branch, regenerate, compare, select, and resume alternate continuations.
- Bounded context assembly with checkpoint and summary provenance.
- Restart recovery for drafts, streaming turns, pending agent work, and branch
  selection.

Acceptance:

- A long conversation can be closed, restarted, searched, edited, branched, and
  resumed without losing provenance.
- Context size remains bounded as history grows.
- Editing an old message never silently rewrites unrelated branch history.

### V6.2 Agent-Capable Conversation

Goal: let a focused conversation invoke agent abilities without creating a
privileged shortcut.

Deliverables:

- Conversation-linked capability discovery.
- Explicit approval records and visible requested scope.
- Progress, cancellation, timeout, result, artifact, and failure records.
- Attribution from agent run to participant, message, branch, and capability.
- Restart recovery for pending and running work.

Acceptance:

- No agent operation executes outside existing security and capability policy.
- Cancellation and terminal outcomes are idempotent and visible in history.
- Agent output cannot be mistaken for a participant-authored message.

### V6.3 Multi-Participant Rooms

Goal: support durable rooms with humans, characters, providers, and agents.

Deliverables:

- Durable membership, role, join/leave, mute, mention, reply, and permission
  records.
- Deterministic speaker arbitration and turn-order evidence.
- Participant-specific visible context and secret isolation.
- Provider delivery, retry, deduplication, offline, and degraded-state handling.
- External social thread linking without identity collapse.

Acceptance:

- Restart preserves room membership, ordering, replies, mentions, and pending
  delivery.
- The same event cannot create duplicate messages after provider retry.
- A participant cannot receive another participant's private memory, secret
  role, provider context, or capability grant.

### V6.4 Standardized Activities

Goal: make mini-games durable cartridges rather than frontend-only special
cases.

Deliverables:

- Common manifest for activity identity, version, participants, renderer,
  capabilities, visibility, and migration.
- Lifecycle: create, lobby, start, act, pause, checkpoint, resume, finish,
  abandon, and replay.
- Typed action protocol with authoritative validation and deterministic
  transition records.
- Persistence, migration, save/resume, result, replay, and renderer contracts.
- Migrate TRPG first, then Werewolf, preserving current player-facing behavior
  while moving authority out of React and `localStorage`.

Acceptance:

- TRPG and Werewolf use the same participant/message/activity identity model.
- Invalid or secret-revealing actions are rejected before renderer publication.
- A saved activity resumes after restart and can replay to the same terminal
  result from the same ordered actions.

### V6.5 Stardust Release Candidate

Goal: close migration and release the durable social surface.

Deliverables:

- Prototype migration evidence and rollback path.
- Long-history resource and bounded-context evidence.
- Multi-participant ordering, retry, privacy, and provider-failure evidence.
- Activity migration, restart, replay, and corrupt-state recovery evidence.
- Native Windows acceptance, documentation truth, release evidence, and Startup
  artifact synchronization.

Acceptance:

- No unresolved V6 P0/P1 defect remains.
- Long-history, revision, branch, restart, ordering, agent cancellation, and
  activity replay gates pass.
- Release and Startup artifacts match by SHA-256.

## Verification Strategy

Every milestone must add deterministic automated evidence before UI expansion:

```text
cargo fmt --check
cargo check --workspace
cargo test --workspace -- --test-threads=1
npm --prefix Web run check:release-gate
npm --prefix Web run build
repository-local Markdown link check
git diff --check
```

Milestone-specific evidence must cover:

- persistence, migration, duplicate prevention, restart, backup, and restore;
- message ordering and revision/branch provenance;
- bounded long-history context and retrieval attribution;
- participant privacy and secret visibility;
- capability approval, progress, cancellation, result, and audit linkage;
- activity action validation, migration, deterministic replay, and recovery;
- exact Windows executable startup and Startup artifact hash.

## Rollback Rules

- Never delete legacy `dialogue_history` or local game saves during initial
  migration.
- Write migrations through versioned, idempotent transactions with backup and
  restore evidence.
- Keep old readers available until migrated counts, identities, ordering, and
  hashes are accepted.
- If ordering, identity, provenance, or secret visibility is ambiguous, stop the
  migration and report a degraded state.
- Feature flags may disable Stardust projections, but must not fork a second
  authoritative store.

## Non-Goals

- Replacing Lumos, Memora, World, the object protocol, or capability governance.
- A new model stack solely for Stardust.
- Unbounded autonomous execution.
- Frontend-owned authoritative rooms or game rules.
- Cross-device expansion before local persistence, recovery, privacy, and
  ordering contracts are stable.

## First Execution Slice

V6.0 begins with schema and migration evidence, not UI redesign:

1. Define conversation and activity domain contracts.
2. Add repository migrations and deterministic fixtures.
3. Import `dialogue_history` into the new identity model.
4. Add snapshot import for `roomMessages` and
   `elaina_saved_game_session`.
5. Expose read-only runtime projections.
6. Prove restart, ordering, idempotence, backup, and restore.
7. Only then move append/edit/branch and activity actions to the runtime.
