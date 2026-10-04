# Mobile App Control Plane Plan

## Purpose

This document defines the product and technical route for a future Elaina
mobile app.

The mobile app is an interaction surface. The PC runtime remains the execution
authority. Mobile clients can ask Elaina to coordinate Codex, Claude Code, MCP
bridges, tasks, approvals, and status views, but they must not receive direct
filesystem, git, shell, Codex, Claude Code, or MCP authority.

Target statement:

```text
Mobile Elaina talks to PC Elaina.
PC Elaina controls local tools.
Codex and Claude Code remain installed PC tools, not embedded mobile features.
```

## Current Backend Foundation

The PC backend already has the minimum command foundation for a mobile client:

```text
MobileCommandEnvelope
  -> shared-token validation through ELAINA_MOBILE_AUTH_TOKEN
  -> source/device/correlation metadata normalization
  -> remote-shell-shaped target rejection
  -> governed AppCommand dispatch
```

The Tauri backend also has an optional localhost HTTP relay:

```text
ELAINA_MOBILE_HTTP_PORT=<port>
ELAINA_MOBILE_AUTH_TOKEN=<shared token>

POST /mobile/command
POST /mobile/health
```

This relay binds to `127.0.0.1` today. That is correct for the first executable
backend loop. A real phone app still needs pairing, LAN/relay exposure, event
streaming, and device management before it should be treated as a production
remote-control surface.

Social/message connector foundation now also exists locally:

```text
social-connector TypeScript sidecar
  -> QQ sandbox webhook receiver
  -> slash-command parser
  -> allowlist/rate/replay policy
  -> MobileCommandEnvelope
  -> PC /mobile/command
```

This is useful because QQ can act as a temporary mobile-like control surface
while the dedicated phone app is still unbuilt. It does not change the mobile
architecture: PC Elaina remains the authority and Codex/Claude Code remain PC
tools.

## Framework Decision

Recommended first implementation:

```text
React Native + Expo + TypeScript for the mobile app.
Rust stays on the PC runtime side.
Protocol models are shared with the existing Web frontend.
```

Reasoning:

- The existing desktop frontend is already TypeScript/React. React Native lets
  the mobile app reuse protocol DTOs, command helpers, approval-card models,
  validation helpers, and mental model from `Web/src/Service/commandBus.ts`.
- The mobile app should be a thin governed client, not a second execution
  runtime. It does not need Rust to spawn Codex, Claude Code, git, or MCP.
- Rust is still the right language for the PC runtime, Tauri backend, command
  gate, adapter orchestration, session store, process control, and security
  policy.
- A pure Rust mobile UI is not the best first route because it would increase
  UI/product complexity while adding little value to this specific thin-client
  surface.

Acceptable alternatives:

```text
Tauri Mobile
  Use only as an experiment if reusing the current web UI and Tauri command
  model becomes more important than native mobile velocity.

Flutter
  Viable if the priority becomes highly custom mobile UI polish and the project
  accepts a new Dart codebase. It is not the first choice because it duplicates
  the protocol/UI model already present in TypeScript.

Native Android/iOS
  Keep as a later option for platform-specific features such as notification
  channels, biometrics, deep links, or background networking.
```

Framework references:

```text
Tauri:        https://v2.tauri.app/start/
React Native: https://reactnative.dev/docs/intro-react-native-components
Flutter:      https://flutter.dev/
```

## Product Surfaces

The first mobile app should include these screens:

```text
Conversation
  Chat with Elaina and send coding requests in natural language.

Coding Sessions
  List active/planned/finished/failed sessions, adapter, status, branch, and
  last control result.

Session Detail
  Show current step, log tail, artifacts, changed files, diff summary, recovery
  state, and available actions.

Approval Cards
  Show start_session, commit, merge_to_base, push, reset, delete,
  dependency_install, and dangerous_command approvals as structured cards.

Recovery
  Show lost_process and restart-recovery diagnostics so the user can decide
  whether to retry, inspect, continue, cancel, or discard.

Pairing And Devices
  Pair with a PC runtime, rotate tokens, revoke devices, and display last-seen
  audit metadata.
```

The mobile app should not expose a terminal. It should expose prepared actions.

## Transport Route

### M0: Existing Localhost Relay

Status: implemented on the PC side.

```text
Mobile-like client -> POST /mobile/command on localhost
```

Use this for local testing, desktop-to-desktop smoke tests, and connector
prototypes running on the same PC.

### M1: LAN Pairing

Goal: a phone on the same trusted network can pair with PC Elaina.

Implementation route:

```text
PC Settings
  -> enable mobile LAN access
  -> choose bind address or explicit network interface
  -> generate one-time pairing code
  -> show QR payload

Phone
  -> scan QR
  -> verify PC identity label
  -> exchange one-time pairing code for a device token
  -> store token in secure storage

PC Runtime
  -> persist hashed device token
  -> record device_id, display_name, created_at, last_seen_at
  -> allow revoke/rotate
```

The QR payload should contain only pairing metadata, not a long-lived secret:

```json
{
  "protocol": "elaina-mobile-pairing-v1",
  "pc_name": "desktop-name",
  "base_url": "http://192.168.x.x:port",
  "pairing_code": "short-lived-code",
  "expires_at": "iso8601"
}
```

### M2: Event Streaming

Goal: mobile receives progress without polling every view.

Preferred route:

```text
WebSocket /mobile/events
  -> ObjectEvent stream
  -> session status updates
  -> approval created/decided
  -> log-tail notifications
  -> recovery events
```

Fallback route:

```text
settings_read { scope: "coding_agent_sessions" }
settings_read { scope: "coding_agent_session", id }
settings_read { scope: "coding_agent_recovery_status" }
```

### M3: Remote Relay

Goal: optional control when the phone and PC are not on the same LAN.

This must be a relay for governed command/event envelopes only:

```text
Phone -> relay -> PC Elaina -> local tools
PC Elaina -> relay -> phone
```

The relay must never receive direct repository, shell, git, Codex, Claude Code,
or MCP authority. End-to-end command signing or per-device tokens should be
designed before enabling this outside trusted networks.

## Command Policy

Allowed mobile-originated targets:

```text
runtime.elaina / dialogue_send_text
runtime.elaina / settings_read
capability.coding_agent_read_status
capability.coding_agent_read_log_tail
capability.coding_agent_start_session
capability.coding_agent_send_message
capability.coding_agent_cancel_session
capability.coding_agent_collect_diff
capability.coding_agent_collect_artifacts
capability.coding_agent_approve_step
capability.coding_agent_discard_session
```

Denied mobile-originated shapes:

```text
raw shell command
arbitrary filesystem read/write
direct git operation
direct Codex/Claude/MCP invocation
unbounded log streaming
token-bearing payload echo
```

Every destructive or high-risk action must remain approval-gated:

```text
commit
merge_to_base
push
reset
delete
dependency_install
dangerous_command
```

The mobile app can approve a prepared command. It cannot invent a raw command
and ask PC Elaina to execute it as a shell.

## QQ Or Messaging Connector Prototype

The detailed social-account route is tracked in
[SOCIAL_ACCOUNT_AGENT_PLAN.md](./SOCIAL_ACCOUNT_AGENT_PLAN.md). A QQ connector
can be used as a temporary mobile-like control surface, but it should be modeled
as a connector, not as Elaina "taking over" a personal QQ account.

Recommended route:

```text
Official QQ Bot API / sandbox bot
  -> QQ connector process
  -> MobileCommandEnvelope
  -> PC /mobile/command
  -> AppRuntime dispatch
  -> coding-agent capability
  -> ObjectEvent/status polling
  -> QQ reply
```

Do not make the connector a remote shell. The connector should only translate
message intents into governed command envelopes and translate runtime status
back into concise replies.

Initial QQ command grammar:

```text
/elaina <natural language request>
/coding <request for Codex or Claude Code>
/status
/status <session_id>
/approve <approval_id>
/reject <approval_id>
/cancel <session_id>
/diff <session_id>
```

Risk rules:

```text
Use official QQ bot APIs where possible.
Start in sandbox/test group scope.
Do not automate a personal QQ account with unofficial login/client control.
Do not store QQ secrets in logs or session payloads.
Require explicit approval echo for destructive actions.
Rate-limit inbound commands per sender and group.
Bind allowed senders/groups before enabling coding-agent requests.
```

This prototype is enough to test agent-coding interaction before the dedicated
mobile app exists because the PC backend already accepts governed mobile-style
commands. The local connector foundation now exists. The remaining work is real
QQ sandbox credentials, webhook registration, allowlisted sender/group testing,
runtime result formatting, and production signature verification.

QQ official documentation:

```text
https://bot.q.qq.com/wiki/
```

## Implementation Slices

### M1: Shared Mobile Protocol Client

- Extract or mirror TypeScript DTOs from `Web/src/Service/commandBus.ts`.
- Add a small mobile protocol client with:
  - `sendCommand(envelope)`
  - `readSessions()`
  - `readSession(id)`
  - `approveStep(payload)`
  - `sendCodingAgentMessage(sessionId, adapter, text)`
- Add fixture tests for `MobileCommandEnvelope` payloads.

### M2: Pairing And Device Registry

- Add PC settings scope for mobile devices.
- Store hashed device tokens and device metadata.
- Add revoke/rotate actions.
- Add QR pairing flow.
- Reject unknown or revoked device IDs.

### M3: Mobile App Shell

- Create the React Native app.
- Implement pairing, conversation, sessions, session detail, and approval cards.
- Keep visual hierarchy dense and operational: this is a control surface, not a
  marketing app.

### M4: Event Stream

- Add `/mobile/events` WebSocket or SSE on the PC runtime.
- Stream filtered `ObjectEvent` envelopes to paired devices.
- Add polling fallback for unstable networks.

### M5: QQ Connector Prototype [Local Sidecar Foundation Complete; Real QQ Smoke Pending]

- Build an authorized QQ bot connector as a sidecar process or plugin following
  [SOCIAL_ACCOUNT_AGENT_PLAN.md](./SOCIAL_ACCOUNT_AGENT_PLAN.md).
- Normalize QQ sender/group metadata into device identity.
- Forward only governed envelopes to PC Elaina.
- Summarize status, approval cards, and terminal outcomes back to QQ.

Current status:

```text
Done locally:
  TypeScript sidecar, QQ webhook receiver, command parser, allowlist/rate/replay
  policy, health reporting, env secret loading, and MobileCommandEnvelope
  dispatch.

Pending externally:
  Real QQ sandbox bot, live webhook URL, allowlisted sender/conversation IDs,
  inbound /coding smoke, outbound status replies, and non-sandbox Ed25519
  verification.
```

### M6: Hardening

- Device-level audit trail.
- Token rotation and revocation tests.
- Rate limits and replay protection.
- Remote relay design, if needed.
- Notification strategy.
- Threat model review for mobile-originated approvals.

## Next Mobile Product Update Plan

The next mobile work should proceed only after the QQ/social connector proves
the same command-envelope loop from an external surface.

### MP0: Social Connector External Smoke

Dependency: [SOCIAL_ACCOUNT_AGENT_PLAN.md](./SOCIAL_ACCOUNT_AGENT_PLAN.md) N1-N3.

Exit criteria:

```text
An external QQ sandbox message can create/read/approve/reject/cancel/diff a
coding-agent session through PC Elaina without exposing shell, git, filesystem,
Codex, Claude Code, MCP, or secret authority to the connector.
```

### MP1: Shared TypeScript Protocol Client

Tasks:

```text
- Extract a small protocol client from Web/src/Service/commandBus.ts patterns.
- Keep DTOs aligned with MobileCommandEnvelope and coding-agent command payloads.
- Add fixture tests for mobile and social-originated envelopes.
- Keep auth token handling outside logged payloads.
```

Exit criteria:

```text
Web, mobile prototype, and social connector can all construct the same governed
command shapes without copying fragile ad hoc JSON.
```

### MP2: Pairing And Device Registry

Tasks:

```text
- PC settings scope for mobile devices.
- One-time QR pairing code.
- Hashed per-device tokens.
- Device revoke/rotate/list actions.
- Reject unknown, revoked, or expired devices.
```

Exit criteria:

```text
A phone is a named, revocable principal instead of a shared anonymous token.
```

### MP3: React Native/Expo App Shell

Tasks:

```text
- Pairing screen.
- Conversation screen.
- Coding session list.
- Session detail with status, log tail, diff summary, artifacts, and recovery.
- Structured approval cards for start_session, commit, merge, push, reset,
  delete, dependency_install, and dangerous_command.
```

Exit criteria:

```text
The phone can operate the same coding-agent lifecycle currently exposed by the
desktop OS Console, while PC Elaina keeps all execution authority.
```

### MP4: Event Stream And Notifications

Tasks:

```text
- Add WebSocket or SSE /mobile/events.
- Stream filtered ObjectEvent envelopes to paired devices.
- Keep polling fallback.
- Add notification strategy for new approvals, finished sessions, failed
  sessions, and lost-process recovery.
```

Exit criteria:

```text
The mobile app can follow long-running Codex/Claude Code work without becoming a
terminal or remote shell.
```

## Acceptance Gates

The mobile app route is production-ready only when all gates pass:

```text
1. A paired phone can ask Elaina to plan a coding session.
2. PC Elaina creates a planned session and approval card.
3. The phone can approve start_session through the same approve_step path.
4. Codex or Claude Code runs on the PC, not on the phone.
5. The phone can read status, log tail, diff summary, artifacts, and recovery.
6. The phone can approve or reject final commit/merge/push/reset/delete actions.
7. Unknown, revoked, expired, or malformed mobile devices are rejected.
8. Mobile requests cannot become raw shell, direct git, direct filesystem, or
   direct MCP calls.
9. All mobile-originated actions carry source, device, correlation, causation,
   and audit metadata.
10. QQ or other message connectors obey the same envelope and approval rules.
```

## Open Decisions

```text
Remote access model:
  LAN-only first, then optional encrypted relay.

Event transport:
  WebSocket is preferred for bidirectional status; SSE is simpler if commands
  stay HTTP-only.

Shared protocol packaging:
  Either extract a small TypeScript package under Web/ or create a repo-level
  package later.

Mobile identity:
  Start with device_id + token hash; evolve toward per-device public keys if
  remote relay becomes real.
```
