# Elaina Backend Protocol v1.0

## 1. Purpose

The backend protocol is the stable contract between the frontend shell, Tauri command adapters, runtime objects, engines, services, providers, repositories, renderers, and plugins.

The long-term target is:

```text
UI -> Command envelope -> AppRuntime -> AppObject/Capability/Provider
Backend -> Event envelope -> frontend event bus
```

Business behavior may evolve, but command/result/event envelopes must stay stable across refactors.

## 2. Current Transport

The protocol is transport-neutral, but the current implementation uses Tauri:

- Request/response commands use `invoke(...)`.
- Backend push events use Tauri event channels.
- The canonical event channel is `object-event`.
- Legacy channels `dialogue-event`, `multimodal-event`, and `ui-event` are allowed only during migration.

Transport adapters must not own business rules. They only translate frontend calls into protocol envelopes and translate protocol results/errors back to the caller.

## 3. Versioning

Every command, command result, and object event carries:

```json
{
  "protocol_version": "elaina.backend.v1.0"
}
```

Compatibility rule:

- Patch-level payload additions must be optional.
- Removing or renaming envelope fields requires a new protocol version.
- Feature-specific payload schema changes must update that payload schema version, not the envelope version.

## 3.1. v1.0 Candidate Contract

`elaina.backend.v1.0` is the v4.0 protocol contract. The v0.3 transport shape is preserved for compatibility, but newly generated commands, results, and object events now identify the stable v1.0 protocol version.

The v1.0 contract keeps the current envelope shape and tightens the rules around payloads, lifecycle events, and compatibility:

- `protocol_version`, `id`, `source`, `target`, `kind`, `correlation_id`, `causation_id`, `payload`, and `timestamp` remain stable envelope fields.
- Command and event payloads should include `schema_id` and `schema_version` when they cross a feature boundary or plugin boundary.
- `CommandResult::accepted` is only valid for async work that will later emit exactly one terminal `ObjectEvent` with the same `correlation_id` and the accepted command ID as `causation_id`.
- Terminal status is one of `finished`, `failed`, or `cancelled`; UI busy state must not depend on legacy event channels.
- Structured `ProtocolError` fields are stable: `kind`, `code`, `message`, `retryable`, and `details`.
- Legacy `dialogue-event`, `multimodal-event`, and `ui-event` channels are compatibility adapters. New feature behavior must be represented as `ObjectEvent` first.
- Plugin calls must preserve the plugin `source` through authorization, nested dispatch, terminal events, and security audit entries.

v1.0 graduation evidence:

- Rust and TypeScript protocol types to be checked against the same schema source or an equivalent drift-detection gate.
- Protocol boundary checks to cover command dispatch, managed windows, object-event consumers, and plugin invocation.
- Release evidence to include at least one async command lifecycle, one plugin command path, and one readiness gate read.

### 3.2. Semantic Event Schemas

The v4 semantic interaction surface is schema-gated in Rust through `interface::semantic_events`:

- Schema version: `1.0`
- Manifest function: `semantic_event_schema_manifest()`
- Runtime gate predicate: `semantic_event_surface_is_v4_ready()`

The required v4 semantic event schemas are:

| Event | Schema ID | Required fields |
|---|---|---|
| `MessageRawReceived` | `elaina.semantic.message_raw_received` | `raw`, `correlation_id` |
| `ReplyParsed` | `elaina.semantic.reply_parsed` | `reply`, `correlation_id` |
| `WorldInfoInjected` | `elaina.semantic.world_info_injected` | `entries`, `correlation_id` |
| `ActionExtracted` | `elaina.semantic.action_extracted` | `actions`, `correlation_id` |
| `VoiceTextReady` | `elaina.semantic.voice_text_ready` | `text`, `mood`, `correlation_id` |

`ExpressionChanged` is also schema-registered as `elaina.semantic.expression_changed`; it is not part of the minimum v4 gate but remains available for renderer/expression consumers.

## 4. Identity Rules

All IDs are strings because objects and plugins need stable external names.

Required namespaces:

```text
runtime.*
engine.*
service.*
provider.*
capability.*
renderer.*
repository.*
plugin.*
ui.*
window.*
```

Examples:

```text
runtime.elaina
engine.dialogue
engine.multimodal
service.memory
provider.MainmodelAPI
capability.speech_synthesis
ui.frontend
window.main
```

Generated IDs should use a short typed prefix:

```text
cmd_<timestamp_or_counter>
evt_<timestamp_or_counter>
turn_<timestamp_or_counter>
task_<timestamp_or_counter>
```

## 5. Command Envelope

Commands request work from a target object.

```json
{
  "protocol_version": "elaina.backend.v1.0",
  "id": "cmd_...",
  "source": "ui.frontend",
  "target": "engine.dialogue",
  "kind": "dialogue_send_text",
  "correlation_id": "turn_...",
  "causation_id": "evt_...",
  "payload": {},
  "timestamp": "2026-05-29T00:00:00Z"
}
```

Field rules:

- `id` is unique for the command.
- `source` and `target` are object IDs.
- `kind` is a stable command kind.
- `correlation_id` groups all work and events for one user-visible operation.
- `causation_id` points to the command/event that caused this command, if any.
- `payload` is command-specific JSON.
- `timestamp` is UTC.

Commands should be accepted quickly. Long work must continue through events.

## 6. Command Result Envelope

Command results report whether the command was accepted or failed synchronously.

```json
{
  "protocol_version": "elaina.backend.v1.0",
  "command_id": "cmd_...",
  "ok": true,
  "status": "accepted",
  "correlation_id": "turn_...",
  "payload": {},
  "error": null,
  "timestamp": "2026-05-29T00:00:00Z"
}
```

Rules:

- `accepted` means the target accepted responsibility for the operation.
- `finished` is allowed only for short synchronous commands.
- Long-running commands must emit lifecycle events and finish through `object-event`.
- `failed` means the command was rejected before ownership transferred.

## 7. Object Event Envelope

Events describe state changes, output, operation progress, render changes, and lifecycle milestones.

```json
{
  "protocol_version": "elaina.backend.v1.0",
  "id": "evt_...",
  "source": "engine.dialogue",
  "target": "ui.frontend",
  "kind": "output_delta",
  "correlation_id": "turn_...",
  "causation_id": "cmd_...",
  "status": "delta",
  "payload": {},
  "error": null,
  "timestamp": "2026-05-29T00:00:00Z"
}
```

Rules:

- Every event must name the object that produced it in `source`.
- `target` may be omitted for broadcast events.
- `correlation_id` is mandatory for user-visible tasks.
- `status` is mandatory for operation lifecycle events.
- `payload` must be JSON-serializable and should reference a schema in docs or descriptors.
- `error` is present only for failed/cancelled flows.

## 8. Operation Lifecycle

Every long-running operation follows this state machine:

```text
accepted -> started -> delta* -> finished
                    \-> failed
                    \-> cancelled
```

Terminal states:

- `finished`
- `failed`
- `cancelled`

Invariant:

```text
For every started operation, exactly one terminal event must be emitted for the same correlation_id.
```

Frontend implication:

- UI busy state is keyed by `correlation_id`.
- UI unlocks only on `finished`, `failed`, or `cancelled`.
- Concurrent operations cannot share a correlation ID unless they intentionally belong to one user-visible operation.

## 9. Canonical Event Kinds

Envelope-level event kinds are broad and stable:

```text
object_created
object_updated
object_removed
input_received
output_started
output_delta
output_finished
output_failed
capability_started
capability_finished
capability_failed
render_region_updated
render_hit_changed
state_changed
custom
```

Feature-specific meaning lives in payload fields, not in new envelope fields.

Recommended payload keys:

```text
dialogue: zh_text, ja_text, mood, action, token, sentence
speech: text, mood, wav_path, mouth_open
vision: instruction, image_paths, summary
memory: entries, counts, changed_keys
render: bounds, hit_regions, visible, z_index
provider: provider_id, model, latency_ms
```

## 10. Error Model

Protocol errors use structured data:

```json
{
  "kind": "provider_unavailable",
  "code": "tts.provider_offline",
  "message": "Configured TTS provider is not reachable",
  "retryable": true,
  "details": {}
}
```

Error kind is one of:

```text
bad_request
unauthorized
not_found
conflict
unsupported
cancelled
timeout
provider_unavailable
internal
custom
```

Rules:

- User-facing text should be derived from `message`.
- Program logic should branch on `kind` or `code`, not text matching.
- Provider errors must preserve enough `details` for diagnostics without leaking secrets.

## 11. Capability and Provider Discovery

Capabilities and providers are registry-visible.

Frontend and settings should discover:

- `get_registered_objects`
- `get_registered_capabilities`
- `get_registered_providers`

Rules:

- New TTS/ASR/Vision backends register as providers.
- Reusable actions register as capabilities.
- Dialogue flow should select capabilities/providers through descriptors, not hard-coded backend branches.

## 12. Runtime Settings Surface

`runtime.elaina` owns OS-level reads and short synchronous settings mutations through `settings_read` and `settings_write`. These commands still use the stable command/result envelope; `scope` and `action` live inside the payload.

Current important `settings_read` scopes:

| Scope | Purpose |
|---|---|
| `readiness_gate` | Current object architecture version and readiness checks. |
| `v4_release_gate` | Historical v4 release evidence surface. |
| `tasks` | Runtime task ledger. |
| `action_plans` | Runtime action-plan ledger. |
| `scheduler_jobs` | Scheduler job descriptors and last-run state. |
| `scheduler_state` | Persisted scheduler runtime state. |
| `proactive_os` | Current proactive mode, safe-auto policy summary, and permission guidance. |
| `diagnostics_bundle` | Recovery, supervisor, scheduler, release, and readiness diagnostics. |
| `life_state` | Life OS internal state snapshot: needs, emotion, energy, time, relationship, expression advice, and persistence health. |
| `internal_monologue` | Private monologue snapshot with optional `limit` and `kind` filters. |
| `life_intents` | Active LifeIntent queue and recent history with optional `limit`. |
| `life_narrative` | Growth markers, latest reflection summary, and diary artifact records. |
| `environment_awareness` | Permission-gated presence, classified screen context, and bounded activity patterns. |
| `lumos_task_queue` | Persistent diary/narration task lifecycle with date, status, retry count, and last error. |
| `lumos_release_manifest` | V5.8 deterministic simulation evidence ID, version, required invariants, and smoke command. |
| `memory_profile` | Memora-backed memory layer profile. |
| `security_audit_log` | Protected command/capability decisions. |
| `security_grants` | User-approved persistent capability grants. |
| `coding_agent_sessions` | Coding-agent session list snapshot with optional `limit` and `include_archived`. |
| `coding_agent_session` | One coding-agent session snapshot by `id`, including status, adapter, worktree metadata, log tail, terminal cause, and approval state when available. |
| `model_catalog` | Persisted provider model catalog: per provider host, refresh status, `fetched_at`, `last_error`, and the model list with source, capability list, and capability confidence. |
| `tts_models` | Local voice inventory; Style-Bert includes selectable `models`, backend `runtime`, `unavailable_models`, and safetensors-only `convertible_models`. |
| `tts_export` | Current runtime-owned weight export or `null`; includes job `id`, `model`, `status`, `phase`, `message`, `log_path`, and an 8 KiB `log_tail`. |

Local weight export uses `settings_write` actions `start_tts_export { model }`
and `cancel_tts_export { job_id }`, restricted to source `ui.frontend`. The start
command returns its job immediately; it does not keep the settings request open.
Only one export runs at a time. A model identity is an installed
`directory/checkpoint` safetensors weight, never an arbitrary file or executable.

Job progress uses `ObjectEvent` with source `runtime.elaina`, target `ui.frontend`,
kind `state_changed`, schema `elaina.tts.export` version `1.0`, and payload `job`.
Correlation is the job ID; causation is the start command ID. Events progress
through `started`, `delta`, then one `finished`, `failed`, or `cancelled` terminal.
The job's own `status` is `running` until the process exits and publication is
checked, even if its final progress phase says `finished`. Settings close/reopen
does not cancel the job; app shutdown does. Completion refreshes inventory without
changing the active voice route. A cancellation received after a complete publish
reports `finished`. Job snapshots last for the runtime lifetime; log files and
complete exports survive restart.

The `life_state` read includes an optional `offline_travel_bridge` with
`last_observed_at`, `resumed_at`, `scene`, and an optional `story` outline
(`premise`, ordered `beats`, `lingering_thought`). It is a fictional inference
for an unobserved interval, not a record of executed work. A six-hour-or-longer
bridge is planned before the desktop bootstrap reports ready, with a bounded
timeout and a time-only fallback. This field is read-only; UI dismissal does
not alter LifeState.

Life OS settings scopes are read-only today. State changes come from runtime events and existing command paths:

- dialogue interactions call LumosEngine feedback helpers.
- task/action outcomes update emotion, relationship, and LifeIntent history.
- scheduler ticks call `tick_lumos()`.
- LifeIntent winners become normal `TaskRecord` and `ActionPlan` records with `source = "runtime.life_intent"`.

The LifeIntent bridge uses the following canonical lifecycle mapping:

| Runtime condition | TaskRecord | ActionPlan | LifeIntent |
|---|---|---|---|
| Selected for execution | `pending` | `planned` | `queued` with both runtime IDs |
| Completed by executor | `completed` | `completed` | `executed` history |
| Failed by executor | `failed` | `failed` | `failed` history |
| Cancelled by command | `cancelled` | `cancelled` or unchanged if already terminal | `suppressed` history |
| TTL expires before start | `cancelled` | `cancelled`, pending steps become `skipped` | `expired` history |
| TTL expires while running | remains `running` and gains an expiry annotation | remains `running` | `expired` history |
| Restart finds a missing task or plan | missing side remains absent | missing side remains absent | `failed` history with reconciliation reason |

Enqueue is idempotent against the current active intent state: only
`pending` intents may create runtime work. Partial persistence failure removes
or terminates the newly created task/plan before the intent can be retried.

The `life_state.persistence` object reports:

- `kind`: `current`, `migrated`, `recovered`, `missing`, `corrupt`,
  `unsupported_future`, or `save_failed`;
- `writable`: whether automatic LifeState writes are currently allowed;
- `detail`: a user-facing diagnostic summary;
- optional `backup_path` and `preserved_corrupt_path`.

`corrupt` without a valid backup and `unsupported_future` lock automatic
writes. Runtime ticks must not overwrite the unreadable or newer state file.
The `readiness_gate` Lumos check is degraded while either condition remains.

Lumos diary and narration tasks are unique by `kind + date`. Their public
statuses are `pending`, `running`, `done`, and `failed`; failed work is retried
only while `retry_count < max_retries`. A process restart converts stale
`running` work into a retryable failed record. `last_diary_date` represents a
successfully persisted diary, never merely a scheduled attempt. Narration
failure is reported through its own task and does not invalidate readable
diary HTML.

`environment_awareness.policy` is the bounded behavior contract. It exposes
only local presence, the classified foreground category, support state,
low-priority interruption suppression, bounded returning check-in eligibility,
and a learned active-window summary. Raw foreground titles are transient and
must never appear in the payload or LifeState.

Policy rules:

- Windows + permission + `Editor` + active/passive suppresses proactive
  user-attention intents below priority 90 and prevents automatic idle greeting
  execution;
- `Returning` permits one short-lived check-in candidate;
- `Game`, `Browser`, `Other`, disabled permission, and unsupported platforms
  use neutral behavior unless another explicit rule exists;
- Focus, Quiet, Companion, and Maintenance mode policy remains authoritative
  over environment-derived suggestions.

Example `life_intents` read:

```json
{
  "target": "runtime.elaina",
  "kind": "settings_read",
  "payload": {
    "scope": "life_intents",
    "limit": 12
  }
}
```

Expected payload shape:

```json
{
  "version": "life-intents-v1",
  "active": [],
  "history": [],
  "max_history": 80,
  "total_history": 0
}
```

The frontend must treat this payload as a snapshot. It must not resolve intent competition, TTL expiry, proactive-mode suppression, or task outcome mapping in React.

### 12.1. Model Catalog Surface

Provider model lists are owned by the backend, not by a settings tab. One
persisted catalog is the single source of truth for both the Providers
(`魔力源泉`) and Models (`思考回路`) surfaces, so a refresh performed in one
window is visible in every window and survives a restart.

`settings_read { scope: "model_catalog" }` returns a snapshot:

```json
{
  "version": 1,
  "providers": {
    "MultimodelAPI": {
      "host": "dashscope.aliyuncs.com",
      "status": "ok",
      "fetched_at": "2026-09-20T11:40:00Z",
      "last_error": null,
      "models": [
        {
          "id": "qwen3.7-max-2026-06-08",
          "source": "live",
          "capabilities": ["capability.dialogue", "capability.vision_analysis"],
          "confidence": "inferred",
          "first_seen_at": "2026-09-20T11:40:00Z",
          "last_seen_at": "2026-09-20T11:40:00Z"
        }
      ]
    }
  }
}
```

Field contracts:

- `status`: `never`, `ok`, `stale`, or `error`. `stale` means a refresh failed
  but previously known models are retained.
- `source`: `live` (provider `/models`), `preset` (offline seed), or `manual`
  (typed by the user).
- `confidence`: `declared` (provider advertised it), `inferred` (backend rule
  table), or `unknown`.
- Capability ids use the canonical `capability.*` namespace
  (`capability.dialogue`, `capability.text_generation`,
  `capability.vision_analysis`, `capability.speech_recognition`,
  `capability.speech_synthesis`, `capability.embedding`).
- The catalog stores model ids and the provider host only. API keys are never
  persisted there.

Write actions:

| Action | Payload | Effect |
|---|---|---|
| `refresh_provider_models` | `provider` | Fetch one provider `/models`, merge, persist. Returns the provider entry. |
| `refresh_all_provider_models` | none | Refresh configured providers with bounded concurrency. Returns the snapshot plus `refreshed`. |
| `upsert_manual_model` | `provider`, `model` | Record a hand-typed model id. |
| `seed_provider_presets` | `provider`, `models[]` | Seed offline presets when no live data exists. Live results replace preset entries. |
| `remove_provider_models` | `provider` | Drop the entry when a provider is deleted. |
| `rename_provider_models` | `from`, `to` | Move the entry when a provider is renamed. |

Rules:

- A failed refresh never deletes models. It records `last_error` and moves the
  entry to `stale` (`error` when nothing was ever fetched).
- The UI must not hide a model because of an inferred capability. Capability is
  ordering plus a visible warning; the model stays selectable.
- Capability classification lives in
  `crates/core/src/infra/providers/model_catalog.rs`. Clients must not
  re-derive it from hard-coded model-name prefixes.
- Startup refresh is bounded: providers without a base URL or API key are
  skipped, the freshness window is 24 hours, and a failed refresh is retried no
  sooner than 10 minutes.

### 12.2. Coding-Agent Protocol Surface

Coding-agent orchestration uses the same backend protocol as the PC UI, future
mobile clients, and detachable adapters. The frontend sends `AppCommand`
envelopes to the PC runtime. Mobile clients send `MobileCommandEnvelope`
requests that the PC runtime authenticates and normalizes into `AppCommand`.
Neither surface may call Codex, Claude Code, git, MCP, the filesystem, or a
shell directly.

Protocol authority:

```text
PC UI / mobile client
  -> AppCommand
  -> AppRuntime::dispatch
  -> SecurityGuard / grants / audit
  -> capability.coding_agent_*
  -> service.coding_agent
  -> CodingToolAdapter
  -> infra adapter mechanics (local CLI, future MCP, worktree, logs)
```

Registered command targets:

```text
capability.coding_agent_start_session
capability.coding_agent_send_message
capability.coding_agent_cancel_session
capability.coding_agent_collect_diff
capability.coding_agent_collect_artifacts
capability.coding_agent_approve_step
capability.coding_agent_discard_session
```

Read-only runtime snapshots:

```text
settings_read { scope: "coding_agent_sessions", limit?, include_archived? }
settings_read { scope: "coding_agent_session", id }
capability.coding_agent_read_status { session_id? }
capability.coding_agent_read_log_tail { session_id, max_lines? }
```

Minimum `start_session` payload:

```json
{
  "schema_id": "elaina.coding_agent.start_session",
  "schema_version": "0.1",
  "adapter": "codex",
  "workspace_root": "F:/Elaina",
  "goal": "Implement the approved coding task",
  "source_surface": "pc_ui",
  "requires_visible_approval": true
}
```

The runtime may add `session_id`, `worktree_path`, and `worktree_branch`
before the adapter starts. Those generated fields must be persisted in the same
session record the adapter writes.

Dialogue-originated coding requests do not start a real adapter immediately.
High-confidence requests create a `planned` session with a
`pending_approval.action_kind = "start_session"` approval request. Approving
that request through `coding_agent_approve_step` starts the adapter with the
same session ID; rejecting it marks the planned session cancelled.

Minimum `send_message` payload:

```json
{
  "schema_id": "elaina.coding_agent.send_message",
  "schema_version": "0.1",
  "session_id": "coding_session_...",
  "adapter": "codex",
  "text": "Continue from the reviewed plan"
}
```

The command result includes `control_result`. Fake sessions may report
`{"kind":"delivered","delivery":"fake_control_channel"}`. Codex and Claude
Code sessions attempt adapter-owned local CLI follow-up delivery with
`{"kind":"delivered","delivery":"local_cli_followup"}` after writing the
message to `messages.jsonl` and `logs/session.log`. If the local CLI is
unavailable, the adapter falls back to
`{"kind":"unsupported_control","delivery":"recorded_only"}`. Durable
PTY/remote-control/MCP daemon delivery remains future adapter hardening.

Minimum `approve_step` payload:

```json
{
  "schema_id": "elaina.coding_agent.approve_step",
  "schema_version": "0.1",
  "session_id": "coding_session_...",
  "approval_id": "approval_...",
  "action_kind": "commit",
  "decision": "approved",
  "reason": "User approved reviewed diff"
}
```

Allowed `action_kind` values:

```text
merge_to_base
commit
push
reset
delete
dependency_install
dangerous_command
```

Approval rule:

- `start_session` for a real local adapter requires visible user approval.
- `commit`, `merge_to_base`, `push`, `reset`, `delete`,
  `dependency_install`, and `dangerous_command` require explicit approval and
  audit.
- `approve_step` must execute typed actions only. It must never become a
  free-form shell bridge.
- The current backend executes commit, merge, delete, push, and reset paths.
  Dependency install and dangerous command remain adapter-policy work until
  the explicit UI approval loop is implemented.
- `collect_diff` returns a bounded diff payload and, when changed files exist,
  persists a session-scoped `pending_approval` request for a commit action.
  This is a review-state update only; it must not mutate the main checkout.
- `approve_step` clears the persisted `pending_approval` after approve/reject
  and preserves adapter-owned fields in `session.json`.

Coding-agent events use the normal `object-event` envelope with
`source = "service.coding_agent"` and a feature payload:

```json
{
  "schema_id": "elaina.coding_agent.event",
  "schema_version": "0.1",
  "event": "coding_agent_session_started",
  "session_id": "coding_session_...",
  "adapter": "codex",
  "status": "running",
  "worktree_path": "F:/Elaina/.elaina/coding_sessions/.../worktree"
}
```

Recommended feature event names:

```text
coding_agent_session_started
coding_agent_log_delta
coding_agent_status_changed
coding_agent_plan_pending
coding_agent_message_sent
coding_agent_message_unsupported
coding_agent_approval_required
coding_agent_diff_collected
coding_agent_artifacts_collected
coding_agent_approval_recorded
coding_agent_approval_executed
coding_agent_session_finished
coding_agent_session_failed
coding_agent_session_cancelled
```

Lifecycle invariant:

- `start_session` returns `CommandResult::accepted()` for long-running work.
- A started session must emit exactly one terminal event:
  `coding_agent_session_finished`, `coding_agent_session_failed`, or
  `coding_agent_session_cancelled`.
- If control cannot survive restart, recovery must say so explicitly rather
  than pretending the session is controllable.

PC and mobile command parity:

```text
CommandBus.readCodingAgentSessions()
CommandBus.readCodingAgentSession(id)
CommandBus.readCodingAgentStatus(sessionId?)
CommandBus.readCodingAgentLogTail(sessionId)
CommandBus.startCodingAgentSession(plan)
CommandBus.sendCodingAgentMessage(sessionId, adapter, text)
CommandBus.cancelCodingAgentSession(sessionId, adapter)
CommandBus.collectCodingAgentDiff(sessionId)
CommandBus.collectCodingAgentArtifacts(sessionId)
CommandBus.approveCodingAgentStep(approval)
CommandBus.discardCodingAgentSession(sessionId, adapter, workspaceRoot)
```

Current PC frontend status:

```text
Web/src/Service/commandBus.ts implements the typed coding-agent protocol
methods above. The Settings controller and OS Console Coding Agents panel now
render sessions, selected detail, log tail, diff, artifacts, diagnostics, and
start/inspect/message/cancel/approve/reject/discard controls through
CommandBus. Non-fake adapter starts require visible PC confirmation and request
ask_before_mutation. Follow-up messages now return a visible `control_result`:
fake sessions report delivered; Codex/Claude Code attempt
`local_cli_followup` through the installed local CLI and only fall back to
recorded-only unsupported control when the CLI is unavailable. Restart recovery,
action-specific approvals, dependency-install/dangerous-command execution when
approval context carries a concrete command string, and PlanCardPreview
presentation are implemented backend/UI surfaces. Product hardening now focuses
on mobile app pairing/event streaming, MCP JSON-RPC extraction, and sandbox
isolation.
```

Mobile-originated requests must preserve:

```text
source = mobile.<device_id>
correlation_id
causation_id
requested_from = "mobile"
approved_by
device identity / non-secret auth context
```

Mobile transport authentication:

```text
ELAINA_MOBILE_AUTH_TOKEN must be configured on the PC runtime.
MobileCommandEnvelope.auth_token must match it.
dispatch_mobile_command rejects missing, invalid, or unconfigured tokens.
auth_token is not copied into AppCommand payload.
```

Current backend mobile status:

```text
dispatch_mobile_command(envelope)
  -> accepts interface::MobileCommandEnvelope
  -> requires ELAINA_MOBILE_AUTH_TOKEN shared-token auth
  -> validates protocol version and device_id
  -> rejects remote-shell-shaped targets
  -> allows dialogue entry, settings_read, and coding-agent capability targets
  -> produces the same AppCommand shape consumed by AppRuntime::dispatch
  -> injects requested_from, mobile_device_id, approved_by, correlation, causation, and mobile_auth metadata
  -> never injects or persists the mobile auth token in command payload
  -> preserves source = mobile.<device_id> instead of rewriting it to ui.frontend

optional mobile HTTP relay
  -> enabled when ELAINA_MOBILE_HTTP_PORT is configured
  -> binds to 127.0.0.1:<port>
  -> POST /mobile/command accepts MobileCommandEnvelope JSON
  -> POST /mobile/health returns authenticated health status
  -> uses Authorization: Bearer <ELAINA_MOBILE_AUTH_TOKEN>
```

Dedicated phone-app work is tracked in
`MOBILE_APP_CONTROL_PLANE_PLAN.md`. The next protocol additions are LAN pairing,
device-token registry/revocation, and WebSocket/SSE delivery of filtered
`ObjectEvent` envelopes. QQ or other message-channel prototypes are planned in
`SOCIAL_ACCOUNT_AGENT_PLAN.md`; they must behave as governed social connectors:
they normalize authorized messages into command envelopes and never expose raw
shell, git, filesystem, Codex, Claude Code, or MCP control.

MCP extraction rule:

MCP is the preferred detachable boundary after the local session, review,
approval, PC UI, and mobile command loops are stable. The current backend
registers `service.coding_agent.adapter.mcp` as a configurable bridge adapter:
`ELAINA_CODING_AGENT_MCP_COMMAND` points at the external bridge process,
`ELAINA_CODING_AGENT_MCP_ARGS_JSON` may provide static argv, and requests are
sent as the typed `mcp_contract.rs` JSON shape over stdio. Full MCP JSON-RPC
server/client hardening remains future work. MCP transport details stay out of
Elaina core; local subprocesses are allowed only inside adapters so Elaina can
benefit from installed Codex/Claude Code updates without reimplementing either
tool.

### 12.3. Stardust Workspace Catalogs

Named Stardust workspaces are settings scopes with catalog-level
compare-and-swap.

| Command | Storage | Payload |
|---|---|---|
| `settings_read` scope `stardust_chat_workspaces` | PostgreSQL (`workbench_assistants`, `workbench_assistant_catalog`) | `{revision, selectedId, workspaces:[{id, name, revision, settings, display, outputDirectory}]}` |
| `settings_write` action `stardust_chat_workspaces_save` with `catalog` and `expected_revision` | same | the saved catalog |
| `settings_read` scope `stardust_drawing_workspaces`, `settings_write` action `stardust_drawing_workspaces_save` | PostgreSQL (`workbench_drawing_presets`, `workbench_drawing_preset_catalog`) | drawing catalog of the same shape: `{revision, selectedId, workspaces:[{id, name, revision, defaultModel, options, outputDirectory}]}` |

Rules:

- `expected_revision` and `catalog.revision` must both equal the stored
  catalog revision; otherwise the save is rejected as stale and nothing changes.
- A workspace keeps its revision when unchanged, gets the next revision when
  edited, and must arrive with revision 1 when new.
- The catalog keeps the `default` workspace, selects an existing workspace and
  holds at most 32.
- Removing a workspace archives it: its topics or drawing jobs keep their owner
  id and are shown under the default workspace. Adding the same id again
  restores it with a revision above the archived one.
- The global Stardust settings payload (`save_stardust_config`) carries
  neither `chatWorkspaces` nor `drawingWorkspaces`; a value sent there is
  ignored.
- On the first start after upgrading, each catalog in `setting.yaml` (or one
  seeded from the legacy chat or drawing defaults) is imported once; the file
  stops carrying it at its next save.

## 13. Plugin Descriptors

Plugin manifests may register:

- object descriptors
- capability descriptors
- provider descriptors

Descriptor registration does not imply executable code is loaded. Runtime-bound plugin implementations must still provide an object/capability/provider implementation.

The v3.8 preview runtime path is sidecar process execution. A plugin manifest may set `runtime_impl` to a relative executable or script path inside the plugin directory. When `scan_plugins` discovers that path, declared capabilities are registered as runtime-bound capabilities. Invocation rules:

- `plugin_invoke` still creates the nested command, preserving the plugin `source`.
- `SecurityGuard` and persistent `security_grants` authorize the nested command before the sidecar runs.
- The sidecar receives JSON on stdin with `schema_id: "elaina.plugin.sidecar.invoke"`, `schema_version: "0.1"`, `plugin_id`, `source_id`, `capability_id`, and the original `CapabilityInput`.
- The sidecar returns JSON on stdout. It may return `{ "ok": true, "payload": {}, "artifacts": [] }`, `{ "ok": false, "error": "..." }`, or a raw JSON payload value.
- Timeout, non-zero exit, stderr, invalid UTF-8, and invalid JSON are treated as plugin runtime failures, not core runtime crashes.

Plugin manifests may also declare a security profile:

- `source_id`: the caller principal used for audit and later authorization, defaulting to `plugin.<id>`.
- `trusted`: whether the plugin is treated as a trusted local/system extension. This is descriptive today and must not bypass ACL by itself.
- `permissions`: a list of requested capability IDs plus human-readable reasons.

When loaded, the runtime injects the plugin profile into descriptor `extra.plugin`; each plugin capability also receives `extra.permission` when its capability ID appears in the permission list. Security UI surfaces missing permission declarations so plugin authors can make sensitive intent explicit before runtime bindings or user grants are added.

User-approved plugin access is stored in `security_grants`:

- `source`: plugin caller principal, usually `plugin.<id>`.
- `target`: protected capability/object ID such as `capability.camera_capture`.
- `kind`: optional serialized `CommandKind`; empty means any command kind for that source/target pair.
- `scope_json`: optional grant scope. Empty object means all payloads for the source/target/kind. Supported keys today are `payload_has` and `payload_equals`.
- `expires_at`: optional expiry timestamp. Expired grants remain visible in the ledger but are ignored by dispatch.
- `allowed`, `reason`, `granted_by`, `created_at`, `updated_at`: audit metadata for review and revocation.

`SecurityGuard` evaluates the static ACL first. If a protected command is denied, `AppRuntime` may allow it when an active grant matches the command source, target, kind, expiry, and scope. Grant changes are routed through `settings_write` actions `grant_security_capability` and `revoke_security_capability`; the Security settings tab reads `security_grants` alongside `security_audit_log`.

## 14. Migration Plan

Phase A: Envelope adoption

- Keep legacy events for compatibility.
- Mirror important legacy events as `object-event`.
- All new backend events use `ObjectEvent` first.

Phase B: Command routing

- Tauri commands become thin adapters.
- Runtime dispatch owns command routing.
- Direct `ctx.repo` / `ctx.service` calls disappear from Tauri command handlers unless they are compatibility shims.
- The current desktop frontend compatibility entry point is `dispatch_app_command`, which accepts a versioned `AppCommand` and returns a `CommandResult`. Mobile-originated requests use `dispatch_mobile_command`, which accepts `MobileCommandEnvelope`, requires `ELAINA_MOBILE_AUTH_TOKEN` shared-token authentication, preserves `mobile.<device_id>` source identity, and normalizes into the same runtime dispatch path without leaking the token into payloads.
- `runtime.elaina` handles short synchronous protocol commands for runtime/status reads, skin discovery, memory counts/history, character state updates, memory clearing, world-book CRUD, runtime config persistence, and skin switching.
- `window.main` handles Tauri shell/window protocol commands for app quit, launch mode detection, and global pointer position.
- `window.main` handles renderer hit-region updates by applying `window_click_through_update` payloads to backend `RenderableObject` state, returning the updated `render_state`, and emitting canonical `render_region_updated` events.
- `AppRuntime::dispatch` can also execute registered `capability.*` targets and return their `CapabilityOutput.payload` as a finished `CommandResult`.
- `engine.dialogue` handles `dialogue_custom_agent` for synchronous custom-agent text generation through the same protocol transport.

Phase C: Frontend bus

- Frontend adds `CommandBus` and `ObjectEventBus`.
- `App.tsx` stops calling raw `invoke(...)` for feature behavior.
- Frontend object runtime state reducers fold `ObjectEvent` lifecycle envelopes into UI operation state.
- Frontend runtime snapshots group `runtime.elaina`-owned settings/status/memory/TTS service state behind reducer actions instead of scattering each field as independent feature state.
- Frontend hooks such as `useRuntimeSnapshot` expose object snapshot controllers to `App.tsx`, keeping reducer wiring out of the top-level view.
- Frontend bootstrap hooks such as `useRuntimeBootstrap` own launch-mode detection, backend readiness, runtime config loading, and TTS service probing so the top-level shell can stay focused on view composition.
- Companion media hooks such as `useCompanionAudio` own active audio playback and lip-sync state, giving the shell a controller API instead of direct playback refs.
- Companion UI hooks such as `useCompanionSpeechBubbles` own assistant/user speech bubble state and timer cleanup, giving dialogue controllers reusable presentation state.
- Companion dialogue hooks such as `useCompanionDialogueStream` own bilingual stream buffers, action labels, finalization, and idle-finish timers, moving the character conversation loop out of the shell component.
- Companion event hooks such as `useCompanionEventBridge` own legacy/object event subscriptions and translate backend events into dialogue/audio/bubble/runtime-state controller calls.
- Canonical `ObjectEvent` payloads are now the primary frontend driver for dialogue tokens, mood/action changes, stream completion, TTS wav playback, ASR text bubbles, vision summaries, and memory consolidation; legacy dialogue and multimodal channels remain optional compatibility adapters.
- Companion input hooks such as `useCompanionInputMedia` own microphone, camera, desktop capture, and vision-analysis input workflows, giving the shell capability-style media controls.
- Companion interaction hooks such as `useCompanionInteractions` own welcome lines, hover/long-hover greetings, mascot part-click reactions, timed roast prompts, and interaction voice playback as character behavior instead of shell behavior.
- Companion voice hooks such as `useCompanionVoice` own speech synthesis, TTS provider readiness, and legacy fallback playback instead of keeping voice provider branching inside the shell.
- Companion presentation hooks such as `useCompanionPresentation` own status text, transient notices, control visibility, keyboard/settings/voice toggles, chat input state, mascot mood, and mascot motion so `App.tsx` can stay a controller composition layer without local React state.
- Companion chat hooks such as `useCompanionChatController` own prompt submission, dialogue stream startup, audio interruption, command dispatch, idle-finish scheduling, and error recovery so the shell does not call `CommandBus` directly for chat behavior.
- Companion stage views such as `CompanionStage` compose the visible character scene from controller outputs, keeping header badges, bubbles, mascot canvas, chat input, camera preview, and controls out of the top-level shell.
- `CompanionStage` accepts typed `model`, `refs`, and `actions` contracts so the visible character scene has a stable frontend object boundary instead of a long list of loose props.
- Stage binding hooks such as `useCompanionStageBinding` own stage model/action/ref assembly and call renderer synchronization hooks, keeping DOM hit-region refs and `renderer.toolbar` updates out of `App.tsx`.
- Settings panel views such as `SettingsPanel` accept typed `model` and `actions` contracts, while binding hooks such as `useSettingsPanelBinding` assemble runtime snapshot data and settings-controller capabilities for the panel.
- Shell panel views such as `LoadingScreen` and `DialoguePlatform` accept typed model/action contracts, while binding hooks such as `useShellPanelsBinding` assemble bootstrap state, platform visibility, close actions, and post-loading welcome behavior.
- Settings hooks such as `useSettingsController` own runtime config editing, settings refresh, TTS service control, wardrobe switching, memory clearing, and world-book CRUD, so the shell binds views to controller capabilities instead of owning settings business rules.
- Window shell hooks such as `useWindowShell` own platform visibility, app quit, drag handling, Escape-key exit, window sizing, and always-on-top behavior so desktop shell mechanics stay separate from companion behavior.
- Renderer hooks such as `useToolbarRenderSync` own frontend DOM bounds-to-`renderer.*` synchronization for toolbar, chat, camera preview, and settings hit regions; those updates travel through `window.main` as protocol commands and update backend `RenderableObject` state used by hit testing.
- Frontend object runtime state folds `render_region_updated` events back into a latest-render-state cache keyed by `renderer.*` object ID.
- Legacy listeners remain only as adapters.
- `CommandBus` should prefer `dispatch_app_command` for targets that already implement `CommandHandler`, and keep named legacy invokes only for commands whose backend object/capability routing is not complete yet.
- Frontend feature/system calls should now go through `dispatch_app_command`; named legacy invokes remain only as backend compatibility shims while their old callers are retired.
- `npm run check:protocol` guards that frontend source files do not bypass the protocol transport.

Phase D: Strict lifecycle

- Every started task emits one terminal event.
- Interrupt maps to `cancelled`, not silent stop.
- Provider failures map to structured `ProtocolError`.

## 15. Acceptance Gates

Before a backend feature is considered protocol-compliant:

- It accepts a versioned `AppCommand` or exposes a registered `Capability`.
- It emits `ObjectEvent` envelopes for async progress.
- It uses `correlation_id` for user-visible work.
- It emits exactly one terminal event after `started`.
- It reports errors as `ProtocolError`.
- It has a test proving envelope fields and lifecycle behavior.
