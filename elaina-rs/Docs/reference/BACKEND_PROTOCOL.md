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

Semantic events are defined in Rust in `interface::semantic_events`. Each
event carries a schema reference from `SemanticEvent::schema_ref()` (schema
version `1.0`); a unit test keeps every event type mapped to a known schema ID.

The core semantic event schemas are:

| Event | Schema ID | Required fields |
|---|---|---|
| `MessageRawReceived` | `elaina.semantic.message_raw_received` | `raw`, `correlation_id` |
| `ReplyParsed` | `elaina.semantic.reply_parsed` | `reply`, `correlation_id` |
| `WorldInfoInjected` | `elaina.semantic.world_info_injected` | `entries`, `correlation_id` |
| `ActionExtracted` | `elaina.semantic.action_extracted` | `actions`, `correlation_id` |
| `VoiceTextReady` | `elaina.semantic.voice_text_ready` | `text`, `mood`, `correlation_id` |

`VoiceTextSkipped`, `VoiceTextFailed` and `ExpressionChanged` are also schema-registered (`elaina.semantic.voice_text_skipped`, `elaina.semantic.voice_text_failed`, `elaina.semantic.expression_changed`) for speech and renderer consumers.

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
| `readiness_gate` | Product version and readiness checks. |
| `tasks` | Runtime task ledger. |
| `action_plans` | Runtime action-plan ledger. |
| `scheduler_jobs` | Scheduler job descriptors and last-run state. |
| `scheduler_state` | Persisted scheduler runtime state. |
| `proactive_os` | Current proactive mode, safe-auto policy summary, and permission guidance. |
| `diagnostics_bundle` | Recovery, supervisor, scheduler, and readiness diagnostics. |
| `life_state` | Life OS internal state snapshot: needs, emotion, energy, time, relationship, expression advice, and persistence health. |
| `internal_monologue` | Private monologue snapshot with optional `limit` and `kind` filters. |
| `life_intents` | Active LifeIntent queue and recent history with optional `limit`. |
| `life_narrative` | Growth markers, latest reflection summary, and diary artifact records. |
| `environment_awareness` | Permission-gated presence, classified screen context, and bounded activity patterns. |
| `lumos_task_queue` | Persistent diary/narration task lifecycle with date, status, retry count, and last error. |
| `memory_profile` | Memora-backed memory layer profile. |
| `security_audit_log` | Protected command/capability decisions. |
| `security_grants` | User-approved persistent capability grants. |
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

### 12.2. Mobile And Social Command Envelopes

Mobile clients and the social connector send `MobileCommandEnvelope` requests
that the PC runtime authenticates and normalizes into `AppCommand`. Neither
surface may reach a shell, git, the filesystem or an external tool directly.
The coding-agent surface that used this path was removed in Workbench 0.3
step 6; coding returns as Coding Hub plugins in Workbench 0.6.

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
  -> allows dialogue entry, settings_read, and the social-account settings_write
     actions; every other target or kind is rejected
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

Social slash commands: `/elaina <text>` becomes a dialogue command and `/help`
returns help text. Connector policies allow the `dialogue` command category;
the connector and the runtime reject every other command.

Dedicated phone-app work is tracked in the archived
`MOBILE_APP_CONTROL_PLANE_PLAN.md` (paused): LAN pairing, device-token
registry/revocation, and WebSocket/SSE delivery of filtered `ObjectEvent`
envelopes. Social connectors (`SOCIAL_ACCOUNT_AGENT_PLAN.md`, paused) normalize
authorized messages into command envelopes and never expose raw shell, git or
filesystem control.

### 12.3. Stardust Assistant And Drawing Preset Catalogs

Chat assistants and drawing presets are settings scopes with catalog-level
compare-and-swap. Chat topics belong to an assistant (`assistantId`); chat
topic commands use `topic_id` (`stardust_chat_topics`, `stardust_chat_topic`,
`stardust_chat_create` with optional `assistant_id` and `assistant_revision`,
`stardust_chat_send`, `stardust_chat_rename`, `stardust_chat_delete`,
`stardust_chat_select_response`, `stardust_chat_cancel`, `stardust_chat_export`),
and response events carry `topic_id`.

`settings_read` scope `stardust_assistant_presets` lists
`[{id, name, description, systemPrompt, tools, maxToolCalls}]`, the presets
whose tools are all available: today the Coding Hub conductor
(`conductor`). Creating an assistant from a preset is an ordinary
`stardust_assistants_save` that takes the preset's prompt, tools and call
limit and keeps the current assistant's models and display.

Topic list state is kept beside each topic and never changes its revision, so
sends and exports never conflict with it:

| `settings_write` action | Payload | Result |
|---|---|---|
| `stardust_chat_pin` | `topic_id`, `pinned` | all topic summaries |
| `stardust_chat_reorder` | `assistant_id`, `purpose`, `topic_ids` | all topic summaries |
| `stardust_chat_open` | `topic_id` | `{success:true}` |
| `stardust_chat_draft` | `topic_id`, `draft` (at most 65,536 characters) | `{success:true}` |

- Summaries list pinned topics first by `pinnedPosition`, then the rest by
  `updatedAt`, newest first. Pinning appends to the end of the topic's
  assistant and purpose group; unpinning closes the gap.
- `topic_ids` must be exactly that group's pinned topics in their new order;
  otherwise the reorder fails with `WORKBENCH_PINNED_SET_CONFLICT` and nothing
  changes.
- `stardust_chat_open` stamps `openedAt`; the chat view reopens the topic
  opened last. The topic read carries `draft`, and appending an exchange clears
  it in the same transaction.
- A topic JSON export carries the conversation only: no `pinnedPosition`,
  `openedAt` or `draft`.

Messages form a tree. An exchange continues a response
(`parentResponseId`, none for a first exchange) and its responses are
siblings. The active path starts at the topic's `selectedRootId` and follows
each exchange's `selectedResponseId` and each response's
`selectedExchangeId` until one is empty; a node with children always has a
selected child, except an exchange whose answer is still to be chosen.

| `settings_write` action | Payload | Result |
|---|---|---|
| `stardust_chat_send` | as before, plus optional `edit_exchange_id` (exclusive with `parent_response_id`) | the acceptance |
| `stardust_chat_regenerate` | `topic_id`, `exchange_id`, `route` | the acceptance |
| `stardust_chat_select_response` | `topic_id`, `exchange_id`, `response_id` | the topic |
| `stardust_chat_select_branch` | `topic_id`, `exchange_id` | the topic |
| `stardust_chat_delete_message` | `topic_id`, `message_id` (an exchange or a response) | the topic |

- Each of these bumps the revision and makes the node it touches part of the
  active path, selecting every ancestor on the way.
- A send continues `parent_response_id`, which must be a completed response;
  with `edit_exchange_id` it becomes a sibling of that exchange; otherwise it
  continues the end of the active path: its selected completed response, the
  same parent again when nothing there completed, or an error when completed
  answers wait for a choice.
- Selection accepts a response of any status; continuing needs a completed
  one. A regeneration adds a response to the exchange (at most 16), selects it
  and streams it from the exchange's ancestry and frozen source snapshot.
- Deleting removes the message with everything that continues it, refuses a
  subtree with an active answer, and hands a deleted selection to the newest
  remaining sibling.
- Markdown and HTML exports follow the active path; JSON keeps every branch.
- A finished answer carries `usage` (`{inputTokens, outputTokens,
  totalTokens}`) when its provider reported token counts in the stream,
  OpenAI-style or native; otherwise the field is absent.
- An answer's `toolCalls` lists the tools it called, in call order:
  `{id, callId, name, arguments, status, result, error, seq, createdAt}`,
  where `name` is the capability id, `arguments` the model's JSON text and
  `status` one of `running`, `pending_approval`, `completed`, `failed`,
  `denied`, `cancelled`, `interrupted`. Results are kept to 64 KiB. Stopping
  or finishing an answer settles its open calls; tool calls never count as
  answers, branches or search hits. Readable exports name each call;
  JSON keeps the calls whole.
- Chat settings may name tools: `tools` (at most 16 capability ids, each
  once), `searchRoute` (required when web search is named; it must be a
  configured official DeepSeek provider, checked when an assistant is saved
  and again with credentials at send) and `maxToolCalls` (1–32, default 8).
  Each is omitted when empty or default. `settings_read` scope
  `stardust_chat_tool_catalog` lists the tools answers may call:
  `[{id, name, description, source, requiresApproval}]`, the six built-in
  tools (`source: builtin`), the Coding Hub's tools while the hub is
  available (`hub`), then installed plugins' agent-usable capabilities
  (`plugin`). Saving an assistant refuses a newly chosen tool
  that is not in the catalog; an answer whose tool is no longer installed
  does not start.
- A chat topic's answer may call the topic's tools that its assistant still
  allows; translations never call tools. Its provider must stream tool calls
  (OpenAI chat or Azure OpenAI), or the answer fails. Models see each tool
  under a function name made of the id's valid characters. Calls run under
  the principal `agent.workbench.<assistant id>` through the governed
  capability path, are re-checked against the running answer and the live
  assistant at execution, and a failed call goes back to the model. Text the
  model writes between rounds is kept, separated by a blank line; usage adds
  up over the answer's requests.
- The Agent workspace and its `stardust_agent_*` commands are retired. On
  start, its `Data/Runtime/Stardust/agent/state.json` is imported once:
  each Agent assistant becomes the assistant `agent-<id>` and each task
  tree a chat topic `chat_agent_<root task id>` with the tasks' answers and
  tool calls; the file is then renamed to `state.json.imported`.
- `stardust_chat_send` may carry `tools`: capability ids from the topic's
  tools, each once. That turn's answers offer only the chosen tools the
  assistant still allows; an empty list offers none. The exchange keeps the
  choice as `tools` (absent when the turn offered every tool) and a
  regeneration repeats it. Translations refuse a choice.
- A call that admission would refuse for want of a grant waits: its row
  turns `pending_approval` and the answer keeps running until
  `settings_write` action `stardust_chat_tool_decision` (`topic_id`,
  `response_id`, `tool_id`, `decision`: `once`, `always` or `deny`) answers
  it. `once` lets exactly that command through admission once; `always`
  stores a grant for the assistant's principal first; `deny` settles the row
  `denied` and the model reads the refusal. Each decision is written to the
  security audit log. A call no longer waiting answers
  `WORKBENCH_TOOL_NOT_WAITING`; stopping the answer or a restart ends the
  wait. `stardust_assistant_tool_grants` (`assistant_id`) lists
  `[{tool, grantedAt}]`, and `stardust_assistant_tool_revoke`
  (`assistant_id`, `tool`) withdraws one and returns the rest.
- `chat_tool_call` events (status `delta`, workspace `chat`) carry
  `topic_id`, `exchange_id`, `response_id`, `revision` and `tool_call`, one
  call as listed above, when it starts and when it settles. A view adds or
  replaces the call by `id` when its `seq` is newer.

`settings_read` scope `stardust_chat_search` with `query` (1–200 characters,
at most 8 whitespace-separated terms) returns up to 50 messages of every
topic whose text contains each term, case-insensitively and literally
(`%` and `_` match themselves), newest first:
`[{topicId, topicTitle, purpose, assistantId, exchangeId, responseId,
snippet, createdAt}]`. `responseId` is set for an answer and `null` for an
input; `snippet` is about 120 characters on one line from shortly before
the first match.

| Command | Storage | Payload |
|---|---|---|
| `settings_read` scope `stardust_assistants` | PostgreSQL (`workbench_assistants`, `workbench_assistant_catalog`) | `{revision, selectedId, assistants:[{id, name, revision, settings, display, outputDirectory}]}` |
| `settings_write` action `stardust_assistants_save` with `catalog` and `expected_revision` | same | the saved catalog |
| `settings_read` scope `stardust_drawing_workspaces`, `settings_write` action `stardust_drawing_workspaces_save` | PostgreSQL (`workbench_drawing_presets`, `workbench_drawing_preset_catalog`) | `{revision, selectedId, workspaces:[...]}` |

Rules:

- `expected_revision` and `catalog.revision` must both equal the stored
  catalog revision; otherwise the save is rejected as stale and nothing changes.
- An entry keeps its revision when unchanged, gets the next revision when
  edited, and must arrive with revision 1 when new.
- A catalog keeps its `default` entry, selects an existing entry and holds at
  most 32.
- Removing an entry archives it: its topics or drawing jobs keep their owner id
  and are shown under the default entry. Adding the same id again restores it
  with a revision above the archived one.
- The global Stardust settings payload (`save_stardust_config`) carries
  neither `chatWorkspaces` nor `drawingWorkspaces`; a value sent there is
  ignored.
- On the first start after upgrading, each catalog in `setting.yaml` (or one
  seeded from the legacy chat or drawing defaults) is imported once; the file
  stops carrying it at its next save. The legacy chat catalog lists its entries
  under `workspaces`.

### 12.4. Stardust MCP Servers

MCP servers are a chat tool source. Definitions live in PostgreSQL
(`workbench_mcp_servers`); each enabled server keeps one live session.

| Command | Payload | Result |
|---|---|---|
| `settings_read` scope `stardust_mcp_servers` | — | `[{id, revision, name, enabled, timeoutSeconds, transport, createdAt, updatedAt, status}]` |
| `settings_write` action `stardust_mcp_server_create` | `id`, `server` | the server with its status |
| `settings_write` action `stardust_mcp_server_save` | `id`, `expected_revision`, `server` | the server with its status |
| `settings_write` action `stardust_mcp_server_delete` | `id`, `expected_revision` | `{success:true}` |
| `settings_write` action `stardust_mcp_server_refresh` | `id` | the server with its status |

- `id` is 1–32 lowercase letters, digits, `_` or `-` and never changes; it
  is part of every tool id. `server` is `{name, enabled, timeoutSeconds
  (1–600, default 60), transport}`, where `transport` is
  `{kind:"stdio", command, args, cwd, env:[{name, from}]}` or
  `{kind:"http", url, bearerTokenFrom}`. `from` and `bearerTokenFrom` name
  process environment variables (loaded from `.env`); their values are read
  at launch and never stored. A stale `expected_revision` answers
  `WORKBENCH_MCP_STALE`, a used id `WORKBENCH_MCP_EXISTS`.
- A stdio server starts with the command found on PATH, a minimal
  environment (paths, temporary and profile directories, locale) plus its
  named variables only, and runs in a Windows job object or a Unix process
  group; its standard error explains a failed start.
- `status` is `{health, tools, skipped:[{name, reason}], error}` with
  `health` `connecting`, `supported` (every tool usable), `degraded` (some
  skipped, such as schemas with `$ref`), `unsupported` (could not start or
  connect, or the connection ended) or `disabled`. Saving or refreshing
  reconnects; disabling or deleting ends the session.
- Each usable tool registers as `capability.mcp.<server>.<tool>` (the name
  reduced to letters, digits, `_` and `-`), dangerous and grant-gated, so a
  chat call waits for approval unless granted. The chat tool catalog lists
  them with `source: "mcp"` and `serverName`. A result is kept to 48 KiB of
  text and 12 KiB of structured content; an `isError` result is a failed
  call; a timeout or lost connection leaves the outcome unknown.

### 12.5. Stardust Coding Hub

Tasks for external coding agents (worker plugins), one Git worktree per
run, with the transcript, inbox and results in PostgreSQL.

| Command | Payload | Result |
|---|---|---|
| `settings_read` scope `stardust_hub_tasks` | — | `[{task, status, latestRun}]`, most recently active first |
| `settings_read` scope `stardust_hub_task` | `task_id` | `{overview, runs, inbox, liveRuns, checkingRuns}` |
| `settings_read` scope `stardust_hub_run_events` | `run_id`, `after_seq` (0), `limit` (200, at most 500) | `[{seq, turnId, event, createdAt}]` |
| `settings_read` scope `stardust_hub_inbox` | — | pending inbox items across runs |
| `settings_read` scope `stardust_hub_workers` | — | the presets, then custom plugins, each `{id, name, preset, manifest, revision, choice, installation, probe, installing}` |
| `settings_write` action `stardust_hub_task_create` | `task` | the task overview |
| `settings_write` action `stardust_hub_task_merge` | `task_id`, `expected_revision`, `run_id` | `{outcome:"merged", commit, task}`, `{outcome:"conflicts", files}` or `{outcome:"nothing_to_merge"}` |
| `settings_write` action `stardust_hub_task_discard` | `task_id`, `expected_revision` | the task overview |
| `settings_write` action `stardust_hub_task_delete` | `task_id`, `expected_revision` | `{success:true}` |
| `settings_write` action `stardust_hub_run_start` | `task_id`, `plugin_id`, `resume_of` (optional) | the queued run |
| `settings_write` action `stardust_hub_run_cancel` | `run_id`, `expected_revision` | the run |
| `settings_write` action `stardust_hub_run_prompt` | `run_id`, `expected_revision`, `text` | the run, running again |
| `settings_write` action `stardust_hub_run_check` | `run_id` | the run; diff and acceptance follow as events |
| `settings_write` action `stardust_hub_inbox_answer` | `item_id`, `expected_revision`, `answer` | the answered item |
| `settings_write` action `stardust_hub_worker_save` | `plugin_id`, `expected_revision` (null before the first save), `choice` | the plugin |
| `settings_write` action `stardust_hub_worker_custom_save` | `plugin_id`, `expected_revision`, `custom`, `choice` | the plugin |
| `settings_write` action `stardust_hub_worker_delete` | `plugin_id`, `expected_revision` | `{success:true}` |
| `settings_write` action `stardust_hub_worker_install` | `plugin_id` | the plugin, `installing: true`; the outcome follows as an event |
| `settings_write` action `stardust_hub_worker_uninstall` | `plugin_id` | the plugin |
| `settings_write` action `stardust_hub_worker_probe` | `plugin_id` | the plugin with its new probe |

- `task` is `{title (1–200 characters), goal (1–32,000), repository (the
  absolute root of a Git repository), baseRef (a branch to merge into),
  acceptance (up to 8 command lines)}`. A task's `status` is derived:
  `queued`, `running`, `needs_input`, `review`, `stopped` (cancelled or
  interrupted, resumable), `failed`, `done` or `discarded`.
- A run waits `queued` until fewer than `workbench.hub.maxParallelRuns`
  (default 2) runs are starting, running or waiting. It works in
  `Data/Runtime/Stardust/hub/worktrees/<run>` on branch
  `stardust/hub/<run>`; `resume_of` continues an earlier run's worktree and
  native session. Statuses: `queued`, `starting`, `running`, `waiting` (an
  inbox item is pending), `settled`, `failed`, `cancelled`, `interrupted`.
  A settled run keeps its worker process for `stardust_hub_run_prompt` and
  resumes the agent's native session once the process is gone. After each
  settled turn, `result` holds the worker's closing text, the diff
  statistics of the whole worktree against its base, and each acceptance
  command's exit code and output (the last 64 KiB), run in the worktree
  through `cmd /d /s /c` or `/bin/sh -c` for at most 20 minutes. A turn may
  take `workbench.hub.turnTimeoutMinutes` (default 60).
- `answer` is `{optionId, text}`; only option answers are delivered. An
  answer binds to the item's revision and the worker process that asked;
  otherwise it fails with `WORKBENCH_HUB_STALE_ANSWER`. An answer the
  worker could not receive leaves the item `delivery_failed`.
- Merging squashes the run's whole worktree into one commit on the base
  branch, authored with the user's Git identity. A checked-out base branch
  fast-forwards its checkout, which Git refuses rather than overwrite local
  changes; otherwise the branch moves by compare-and-swap. Hub Git commands
  use the user's Git configuration with hooks disabled. Conflicts change
  nothing. Done and discarded tasks remove their worktrees and branches.
- `choice` is `{enabled, login ("own" or "provider"), route ({provider,
  model}, exactly for a provider login), settings ({model, reasoning} as the
  manifest offers)}`; it is checked against the plugin's manifest. `custom`
  is `{name, manifest}` where the manifest runs one absolute ACP executable.
  A probe detects the program (`health` `supported`, `degraded` for an
  untested version or a custom plugin, `unsupported`) and, for ACP agents,
  records whether an `initialize` handshake offers resume.
- Events (`OutputDelta`, payload `owner: "stardust"`, `workspace: "hub"`):
  `hub_task` `{task}`, `hub_run` `{run}`, `hub_run_event` `{runId, events}`,
  `hub_run_text` `{runId, seq, turnId, delta, length}` (append to the text
  event `seq`; `length` is its whole text in UTF-16 units, so a view that
  does not end up at that length reads the transcript again), `hub_inbox` `{item}` and `hub_worker` `{worker}`.
  `hub_notice` `{notice}` marks a moment the desktop companion announces:
  `{kind, taskId, taskTitle, runId, attempt}` with `needs_input`
  (`request`, a worker opened an inbox item), `review` (`checked`, `files`,
  `passed`, `failed`, the check after a settled turn ended; a recheck the
  user asked for is not announced) or `failed` (`error`). Cancelled and
  restart-interrupted runs send none.
- Plugin choices, installs, run starts, permission answers, merges and
  discards are written to `security_audit_log` with kinds `hub_worker_choice`,
  `hub_worker_install`, `hub_run_start`, `hub_permission_answer`, `hub_merge`
  and `hub_discard`.
- Chat answers reach the hub through tools (camelCase arguments, unknown
  ones refused; results bounded below 64 KiB). Reads:
  `capability.hub_list_tasks` (`includeClosed`, `limit` 1–50),
  `capability.hub_read_task` (`taskId`, `transcript` 0–30 recent entries of
  the latest run; runs with summaries, diff sizes and acceptance results
  whose output keeps its last KiB, and pending requests with their options
  and revisions), `capability.hub_read_diff` (`runId`; the worktree's whole
  state as a patch against the base commit, clipped to 48 KiB) and
  `capability.hub_list_plugins`. Effects: `capability.hub_create_task`
  (`title`, `goal`, `repository`, `baseRef`, `acceptance`, `pluginId`;
  creates the task and starts its first run), `capability.hub_start_run`
  (`taskId`, `pluginId`, `resumeOf`), `capability.hub_follow_up` (`runId`,
  `expectedRevision`, `text`), `capability.hub_answer` (`itemId`,
  `expectedRevision`, `optionId` or `text`), `capability.hub_cancel_run`
  (`runId`, `expectedRevision`), `capability.hub_check_run` (`runId`) and
  `capability.hub_merge` (`taskId`, `expectedRevision`, `runId`). Discard
  and delete stay in the Hub view.

### 12.6. Stardust Materials And Knowledge

Files, notes and knowledge bases (`runtime/settings/resources.rs`). Content
revisions are immutable and deletes are tombstones; a knowledge base's
revision pins member revisions (`{id, revision}`).

| `settings_read` scope | Payload | Result |
|---|---|---|
| `stardust_resources` | — | resource summaries |
| `stardust_resource` | `resource_id` | the resource with its revisions |
| `stardust_resource_content` | `resource_id`, `revision?`, `include_original` (false) | extracted text and pages; the original bytes as base64 when asked |
| `stardust_knowledgebases` | — | knowledge-base summaries with current members |
| `stardust_knowledgebase` | `knowledge_base_id` | the base with its revisions |
| `stardust_knowledge_search` | `knowledge_base_id`, `expected_revision?`, `query` (1–4096 characters), `limit` (1–12, default 6) | `{collection, retrievalMode, excerpts, coverage?}` with `citationId`, page and line range per excerpt |
| `stardust_knowledge_index` | — | the index status below |

| `settings_write` action | Payload |
|---|---|
| `stardust_resource_import` | `display_name`, `mime_type?`, `file_base64` (1 byte to 16 MiB) |
| `stardust_resource_note_create` | `title`, `text` |
| `stardust_resource_note_save` | `resource_id`, `expected_revision`, `title?`, `text` |
| `stardust_resource_delete` | `resource_id`, `expected_revision`; every live base containing it gets a revision without it |
| `stardust_knowledge_create` | `name`, `members` |
| `stardust_knowledge_update` | `knowledge_base_id`, `expected_revision`, `name`, `members` |
| `stardust_knowledge_delete` | `knowledge_base_id`, `expected_revision` |
| `stardust_knowledge_index_retry` | — ; returns the index status |

- Every chunk of a live base's current members gets a vector from the
  knowledge embedder in the background (`workbench_chunk_embeddings`,
  keyed by chunk and embedder identity). The index status is
  `{embedder, state, error, knowledge: [{knowledgeId, revision, chunks,
  embedded}]}` with `state` `idle` (everything indexed), `loading` (the
  model is starting), `indexing` or `unavailable` (`error` says why; it is
  retried after a minute or on `stardust_knowledge_index_retry`). Creating,
  updating or deleting a base and deleting a resource wake the indexer.
  When the embedder identity changes, the new one indexes everything and
  the old vectors are removed once it is done.
- Event `knowledge_index` (`OutputDelta`, source
  `service.stardust.resources`, payload `owner: "stardust"`, `workspace:
  "resources"`, `status`) carries the status whenever it changes.
- Searches (the scope, chat context and the `stardust_search_knowledge`
  tool) embed the query first, waiting at most 3 s. When that works and
  member chunks have vectors from the same embedder, the keyword ranking
  and a cosine ranking (top 40 each) are fused with reciprocal rank fusion
  (k = 60): `retrievalMode` is `hybrid` and `coverage` is `{embedded,
  chunks}`. Otherwise (no indexer, a model that is loading or failed, no
  vectors yet) the search is `keyword`. A keyword match set over 8192
  chunks fails a keyword search and drops out of a hybrid one. A chat
  snapshot's `retrievalMode` is `hybrid` when any of its knowledge bases
  was, and the system prompt then says that an excerpt is not by itself
  evidence that it answers the question.

### 12.7. Workbench Backups

Archives of the whole Workbench (`runtime/settings/backup.rs`; the format is
owned by `postgres_workbench/backup.rs`).

| `settings_write` action | Payload | Result |
|---|---|---|
| `stardust_backup_create` | `directory` (an absolute path to an existing directory) | `{path, createdAt, appVersion, tables, rows, blobs, blobBytes, archiveBytes}` |
| `stardust_backup_restore` | `archive_path` (absolute path to an existing archive), `confirmed: true` | The same report, describing the restored archive |

- The archive `elaina-workbench-<UTC yyyymmddThhmmss.nanosecondsZ>.zip` holds
  `tables/<table>.jsonl` (one `row_to_json` object per line, deflated),
  `blobs/<sha256>` (each registered blob file, stored) and
  `manifest.json`: `{format: "elaina-workbench-backup", version: 1,
  appVersion, createdAt, migrations, tables: [{name, rows, sha256}],
  blobs: [{hash, byteLen}], skipped}`. `migrations` lists every applied
  migration id; `tables` is in restore order; `skipped` names the derived
  `workbench_chunk_embeddings`, which the knowledge indexer rebuilds.
- Every table and blob comes from one repeatable-read snapshot. A blob
  release (deleting the resource or drawing that held its last reference)
  waits for a running backup and fails after the 5 s lock timeout, so it
  can be retried; each blob's bytes are checked against its hash and size
  as they are copied.
- The archive is written as `<name>.partial` and renamed when complete;
  an existing file is never overwritten and a failed backup leaves
  nothing behind.
- Restore requires matching archive/app versions and migration ids, exact
  table/blob entries, row counts and SHA-256 hashes. Every Workbench table
  must be empty; existing data is never merged or overwritten. The import
  runs in one transaction, with verified blob files in place before commit.
  Tool grants and derived vectors are not restored.
- Export and restore share bounded resource limits: 32 MiB per JSONL row,
  one million rows / 1 GiB per table, 50,000 blobs, 8 GiB per blob, an
  8 MiB manifest and 32 GiB of decoded content. Export refuses data outside
  those bounds instead of publishing an archive that restore cannot accept.
- Normal startup imports default catalogs, so recovery into a fresh database
  is also available before bootstrap: `elaina-tauri --restore-workbench
  <absolute-archive-path> --confirm-restore`. Close the running app first and
  configure the intended empty database and runtime root through the usual
  environment settings. The command restores, reports the result and exits;
  the next normal launch resumes indexing and marks interrupted work.
- If database commit acknowledgement fails, restore reports an error and
  retains verified blob files because the server may already have committed.
  Restart recovery reconciles files against the database; do not assume the
  failed acknowledgement means the database is empty.
- `stardust.workbench.backup` stores `{schedule: "off" | "daily" | "weekly",
  directory, keep}` through the existing compare-and-save settings command.
  Older settings load with scheduling off and keep 7; keep must be 1-100.
  An enabled schedule requires an absolute, dedicated backup directory.
- `settings_read` scope `stardust_backup_status` returns `{running,
  lastSuccess: BackupReport | null, lastAttempt: string | null,
  error: string | null, retentionWarning: string | null, nextDue: string | null}`.
  Startup, hourly checks and settings changes inspect the saved schedule;
  intervals are 24 hours / 7 days from the most recent eligible archive.
  Published archive metadata survives restart; errors and attempts are in memory.
- Manual and scheduled backups share one operation lock. Only successful
  scheduled creation prunes excess archives in the dedicated directory.
  Filename and bounded manifest metadata must agree; candidates are fully
  hash-checked before deletion. Unknown files, links, partial files, damaged
  and incompatible archives are preserved. Cleanup failures are warnings.
  Due discovery checks metadata; restore and deletion also verify content.

### 12.8. Global Shortcuts

`settings_read` scope `global_shortcuts` returns `{shortcuts: [{id, requested,
active, state, registration, message}]}`. `active` is the registered chord or
null; `state` is `supported`, `degraded`, `unsupported` or `unknown`;
`registration` is `registered`, `conflict`, `invalid`, `failed` or `unsupported`.
The desktop transport returns observed native state after authorization and
audit. Other transports explicitly return unsupported instead of guessing.

- The native registry owns one plugin handler and routes named press/release
  callbacks. `companion` retains Ctrl+Space and its existing summon mailbox,
  held-key deduplication, ready replay and applied-request acknowledgement.
- Replacement validates syntax and internal duplicate ownership, then registers
  the new chord before removing the old one. Failed replacement keeps the old
  active chord visible alongside the failed requested chord and its reason.
- `global-shortcuts-changed` tells desktop clients to reread the snapshot.
  OS registration failure is reported as a failure unless a conflict is known;
  unsupported native registration retains the Companion's in-window/tray path.

### 12.9. Quick Ask

`stardust.workbench.quickAsk` stores `{shortcut, assistantId}` through the
existing compare-and-save settings command. Defaults are `Ctrl+Shift+Space`
and an empty assistant id; the user chooses an assistant before asking.
The desktop validates chord syntax and reserved/internal ownership before
saving. Native registration failures preserve the previous active chord and
are visible in the `global_shortcuts` snapshot as `quick_ask`.

- Managed window `quick_ask` uses the normal window commands. Closing it or
  pressing Escape hides it; reopening shows and unminimizes the existing
  window, retaining its input and running response. A settings button remains
  available when the global shortcut cannot register.
- Each question creates a new persisted chat topic from the chosen assistant
  revision and sends with that returned topic's default models. Quick Ask
  does not modify the shared catalog selection or reopen an unrelated topic.
  Streaming, cancellation and tool approval use the existing chat protocol.
- `settings_write` action `stardust_quick_ask_handoff` accepts `{topic_id,
  assistant_id}` from the native `quick_ask` WebView. The desktop verifies the
  persisted topic and owner, stores the latest request, then opens Workbench.
- Event `stardust-chat-handoff`, targeted to the `platform` WebView, contains
  `{requestId, purpose: "chat", assistantId, topicId}`; `requestId` is a string.
  The platform installs its listener before sending `settings_write` action
  `stardust_chat_handoff_ready`, which replays an unacknowledged request.
- Busy or loading views retain the latest request. After the matching topic
  and assistant are actually adopted, the platform sends
  `stardust_chat_handoff_ack` with `{request_id}`. Only that matching id clears
  the mailbox; stale acknowledgements cannot clear a newer request. Ready and
  ACK actions validate the native WebView label, not a claimed payload source.
- `quick-ask-config-changed` tells desktop clients to reread saved settings.
  Handoff uses the authorized desktop transport to `runtime.elaina`; other
  transports do not fabricate native window delivery.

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
