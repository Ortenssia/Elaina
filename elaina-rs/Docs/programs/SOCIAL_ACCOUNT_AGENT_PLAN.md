# Social Account Agent Plan

## Purpose

This document defines the route for letting Elaina connect to, observe, and
operate a social account as a governed agent surface.

The goal is not to make Elaina secretly become the user on a platform. The goal
is to make a social account a connector into the PC Elaina runtime:

```text
Social platform account
  -> official connector
  -> governed event/command envelope
  -> PC Elaina runtime
  -> approval, audit, memory, coding-agent, and reply surfaces
```

Target statement:

```text
Elaina can manage an authorized social account.
Elaina must not bypass platform rules or impersonate the user invisibly.
Every external action is scoped, audited, and reversible where possible.
```

## Current Implementation Baseline

Last verified: 2026-06-03.

The local S0-S7 foundation is implemented and committed. This means the project
now has an executable social-account connector route, not only a planning
document.

Implemented foundation:

```text
Rust runtime
  - normalized social account DTOs
  - bounded inbox/draft/audit/status persistence
  - settings_read/settings_write scopes for connector status, inbox, drafts,
    audit, connector policy, draft approval/rejection/send, and purge actions
  - mobile-compatible dispatch path for social-originated coding commands

Web UI
  - Settings social-account panel
  - connector status, inbox, drafts, approval controls, audit surface

TypeScript sidecar
  - social-connector package with reproducible package-lock
  - connector policy, allowlist, rate limits, replay protection, health report
  - QQ webhook receiver, event normalization, command parser, send API wrapper
  - env-based secret loading with ELAINA_* naming

Coding-agent bridge
  - /coding -> capability.coding_agent_start_session
  - /status -> coding-agent session list/detail
  - /approve and /reject -> capability.coding_agent_approve_step
  - /cancel -> capability.coding_agent_cancel_session
  - /diff -> capability.coding_agent_collect_diff
```

Current verification:

```text
npm run check                         # social-connector TypeScript check
cargo check --workspace               # Rust workspace check
cargo test -p elaina-core -- --test-threads=1
npm run build                         # Web build
```

Known external gap:

```text
The code is locally executable, but it has not yet completed a real QQ sandbox
round trip with live platform credentials, a configured webhook URL, allowlisted
sender/conversation IDs, and a real inbound/outbound message smoke test.
```

## Recommended Account Model

Use this priority order:

```text
1. Official bot / official account API
2. Business or public account API with explicit account owner authorization
3. Manual-assist personal account workflow
4. Browser-assisted personal account operation only for temporary, visible,
   user-approved experiments
```

Do not start with:

```text
unofficial personal-account login automation
password capture inside Elaina
headless client simulation to bypass platform limits
silent posting or silent private-message replies
```

The connector should be allowed to read and reply only through official APIs or
through visible, user-approved browser/manual workflows. Personal account
automation is a compliance and trust risk, so it should not be the first
implementation path.

Dedicated test personal accounts are useful, but they do not change the route
classification:

```text
Dedicated test account + official bot/API
  Preferred when the platform allows it. Treat the account as a formal connector
  identity and follow the normal approval/audit path.

Dedicated test account + visible browser/manual assist
  Allowed for experiments. The user owns login, Elaina drafts and proposes
  actions, and every send/submit stays visible and confirmable.

Dedicated test account + unofficial simulated client
  Research-only. Do not attach this to AppRuntime, memory, coding-agent approval,
  or production connector settings. It can validate feasibility in isolation, but
  it must not become the default social-account agent path.
```

The reason is practical rather than moralistic: a throwaway account reduces
blast radius, but it does not make unofficial protocol automation stable,
auditable, or platform-compliant.

## Product Scope

Social account Agent functionality should cover four surfaces:

```text
Inbox triage
  Read mentions, commands, DMs, group/channel messages, or official-account
  inbound events within configured scopes.

Command bridge
  Convert authorized messages into Elaina commands, including coding-agent
  commands such as creating a Codex/Claude Code session.

Draft and reply
  Draft replies, ask for approval when needed, send approved outbound messages,
  and record an audit trail.

Account operations
  Later: scheduled posts, pinned notices, FAQ replies, moderation suggestions,
  and analytics summaries when the platform API allows them.
```

The first version should focus on command bridge and status replies, not broad
autonomous posting.

## Architecture

### Connector Boundary

Add a social connector boundary around official platform mechanics:

```text
infra/social_account/<platform>
  owns platform credentials, API clients, event receiver, send APIs

service/social_account
  owns normalized account/session/message state, command routing, approval
  creation, outbound draft policy, audit records

runtime.elaina
  exposes settings_read/settings_write and dispatches governed commands

Web/mobile/OS Console
  show accounts, status, inbound queue, drafts, approvals, and audit trail
```

For the first QQ prototype, a sidecar connector is acceptable:

```text
QQ official bot sidecar
  -> HTTP POST /mobile/command or future /social/events
  -> PC Elaina runtime
```

The sidecar keeps platform SDK churn out of the core while the protocol proves
itself. Once stable, the connector can become a plugin or Rust infra adapter.

### Normalized Event Shape

Introduce a normalized inbound event independent of any one platform:

```json
{
  "schema_version": 1,
  "event_id": "social_evt_...",
  "platform": "qq",
  "connector_id": "qq_bot_elaina_lab",
  "account_id": "platform-account-id",
  "conversation_id": "group-or-dm-id",
  "conversation_type": "dm|group|channel|thread",
  "sender_id": "platform-user-id",
  "sender_display": "display name if available",
  "text": "/coding fix the failing tests",
  "attachments": [],
  "received_at": "iso8601",
  "raw_ref": "path-or-event-hash",
  "risk": {
    "external_visibility": "private|group|public",
    "trusted_sender": true,
    "mentions_elaina": true
  }
}
```

Raw platform payloads should be stored only as bounded audit/debug artifacts,
not injected into long-term memory by default.

### Outbound Draft Shape

External messages should be drafts first unless the account policy explicitly
allows low-risk auto replies:

```json
{
  "draft_id": "social_draft_...",
  "platform": "qq",
  "connector_id": "qq_bot_elaina_lab",
  "conversation_id": "group-or-dm-id",
  "reply_to_event_id": "social_evt_...",
  "text": "我已经创建了一个 Codex session，等待你确认启动。",
  "visibility": "group",
  "requires_approval": true,
  "approval_kind": "social_send_message",
  "expires_at": "iso8601",
  "audit": {
    "reason": "External group message",
    "policy": "ask_before_external_send"
  }
}
```

## Command Bridge

The command bridge translates social messages into governed Elaina commands.

Initial grammar:

```text
/elaina <natural language request>
/coding <request for Codex or Claude Code>
/status
/status <session_id>
/approve <approval_id>
/reject <approval_id>
/cancel <session_id>
/diff <session_id>
/help
```

For coding-agent interaction:

```text
social inbound event
  -> sender/group allowlist check
  -> command grammar or intent classifier
  -> MobileCommandEnvelope-compatible command
  -> runtime security guard
  -> capability.coding_agent_start_session or dialogue_send_text
  -> pending approval card
  -> connector replies with approval/status summary
```

Social-originated coding commands must never become raw shell commands. They
can create a planned session, send a follow-up message, read status/log tail, or
approve an existing prepared action if the sender is authorized.

## Identity And Authorization

Identity is separate from the platform account:

```text
connector_id
  one configured connector instance, such as qq_bot_elaina_lab

account_id
  the bot/public account being managed

conversation_id
  DM, group, channel, or thread

sender_id
  platform user ID from the official API

principal
  Elaina-local identity mapped from platform sender/group
```

Policy should be configured per connector:

```json
{
  "connector_id": "qq_bot_elaina_lab",
  "platform": "qq",
  "enabled": true,
  "allowed_senders": ["platform-user-id"],
  "allowed_conversations": ["group-id"],
  "allowed_commands": [
    "dialogue",
    "coding_start",
    "coding_status",
    "coding_approve",
    "coding_cancel"
  ],
  "outbound_policy": "draft_external_messages",
  "memory_policy": "no_long_term_memory_without_opt_in",
  "rate_limits": {
    "messages_per_minute": 12,
    "coding_commands_per_hour": 6
  }
}
```

## Capability Surface

Future backend capabilities:

```text
capability.social_account_list
capability.social_account_read_status
capability.social_account_connect
capability.social_account_disconnect
capability.social_account_read_inbox
capability.social_account_ingest_event
capability.social_account_create_draft
capability.social_account_approve_outbound
capability.social_account_send_message
capability.social_account_read_audit
```

Settings scopes:

```text
settings_read { scope: "social_accounts" }
settings_read { scope: "social_account", id }
settings_read { scope: "social_account_inbox", connector_id }
settings_read { scope: "social_account_drafts", connector_id }
settings_read { scope: "social_account_audit", connector_id }
```

Object events:

```text
social_account_connected
social_account_disconnected
social_message_received
social_command_dispatched
social_draft_created
social_outbound_approval_required
social_outbound_sent
social_connector_failed
social_rate_limited
```

## Approval Policy

Default policy:

```text
Read inbound event                    allowed after connector is enabled
Summarize inbound event               allowed, private to Elaina UI
Reply in private DM                   draft first unless sender is trusted
Reply in group/channel/public         approval required
Post broadcast content                approval required
Invoke coding-agent start             approval required unless explicitly trusted
Approve coding-agent destructive step approval required and audited
Send raw command                      denied
Read arbitrary filesystem             denied
```

Approval UI must show:

```text
platform
account
conversation
sender
message being answered
draft outbound text
command being invoked, if any
risk level
expiry
audit reason
```

## Privacy And Memory

Social messages are external-user data. Treat them with stricter defaults than
the direct Elaina conversation:

```text
No long-term memory write unless connector policy opts in.
No raw token, AppSecret, cookie, or platform credential in logs.
Bound raw event storage by size and retention.
Redact platform IDs in user-facing summaries unless needed for debugging.
Store only message excerpts needed for audit and approval.
Let the account owner purge connector inbox/drafts/audit artifacts.
```

Relationship/Life OS integration can happen later, but only with explicit
policy. A public group should not automatically become intimate memory.

## QQ First Prototype

QQ is the best first platform because the current project already has a mobile
command envelope and the QQ bot path can behave like a mobile/message connector.

Use the official QQ Bot route:

```text
QQ open platform bot
  -> sandbox first
  -> Gateway/WebSocket event receiver
  -> connector command parser
  -> PC Elaina /mobile/command or future /social/events
  -> status/draft reply through official send API
```

Important QQ constraints from the official documentation:

```text
QQ Bot uses an open platform with API, Gateway/WebSocket events, and webhook
events on older/developer-console surfaces.
Bots have setup, review, release, and usage-scope configuration.
Sandbox environments are available for configured channels/groups/accounts.
AppID, Token, and AppSecret are sensitive and must not be exposed.
IP whitelist and sandbox/formal API endpoint behavior can affect webhook
deployment. The newer OpenClaw-style QQ robot page may not expose webhook
callback settings at all, so the connector must support outbound Gateway mode.
```

Recommended implementation:

```text
Prototype language:
  TypeScript sidecar, because it can share command DTOs with the Web/mobile
  client and can move quickly while platform APIs are still being proven.

Runtime authority:
  PC Elaina remains Rust/Tauri/AppRuntime.

Transport:
  Use current POST /mobile/command for first proof.
  Add /social/events after the social event model is implemented.

QQ inbound mode:
  Primary: Gateway/WebSocket, because the current QQ robot list page only
  exposes AppID/AppSecret and "scan to chat"; it does not expose the old
  developer callback URL page.
  Compatibility: webhook receiver remains available for local fixture tests
  and older QQ developer-console surfaces.

Secrets:
  Store in environment variables or OS secret store.
  Never store QQ AppSecret in session.json, logs, memory, or social drafts.
```

Prototype command flow:

```text
QQ message: /coding 用 codex 检查项目当前失败的测试
  -> connector verifies sender/group allowlist
  -> connector sends MobileCommandEnvelope:
       target = runtime.elaina or capability.coding_agent_start_session
       source = social.qq.<connector_id>
       payload.requested_from = "social"
  -> Elaina creates planned session and approval
  -> connector replies:
       已创建 coding plan，等待 PC/手机端审批。approval_id=...
```

Approval flow:

```text
QQ message: /approve approval_123
  -> connector verifies the sender can approve that approval_id
  -> Elaina approve_step path handles the action
  -> connector replies with concise outcome
```

## Browser-Assisted Personal Account Mode

This is not the preferred route for production. It is acceptable for a dedicated
test account or manual-assist prototype when the account owner is present and
the browser remains visible:

```text
Elaina may open a visible browser window.
User logs in manually.
Elaina may draft text but must ask before typing/submitting.
No credential capture.
No background scraping.
No persistent personal-account automation.
Every submit/send action requires visible confirmation.
```

This mode is useful for validating UX ideas but should not become the production
social-account integration.

Test-account experiment rules:

```text
Use a dedicated account with no sensitive personal history.
Run in a sandbox group or allowlisted conversation.
Keep outbound messages behind explicit confirmation.
Keep coding-agent approvals on the existing approve_step path.
Do not persist cookies, passwords, QR login state, or device fingerprints.
Do not run headless or unattended.
Do not merge this path into the connector registry until an official or clearly
authorized API route exists.
```

## Implementation Slices

### S0: Policy And Documented Contract [Complete]

- Finalize this plan.
- Add threat model notes for social account data, outbound messaging, and
  account credentials.
- Decide first platform: QQ official bot sandbox.

### S1: Social Event And Draft Models [Complete]

- Add normalized event/draft DTOs under `interface`.
- Add storage for bounded inbox, drafts, connector status, and audit trail.
- Add settings scopes for social accounts, inbox, drafts, and audit.

### S2: Connector Runtime Boundary [Complete]

- Implement a connector runner as a sidecar process or plugin.
- Add connector health/status reporting.
- Add secret loading through environment variables or OS secret store.
- Add allowlist/rate-limit policy.

### S3: QQ Sandbox Connector [Gateway Implemented; Live Credential Smoke Pending]

- Create QQ bot in sandbox.
- Receive inbound events.
- Support `ELAINA_QQ_RECEIVER_MODE=gateway` for current QQ robot pages that do
  not expose callback URL settings.
- Retain webhook mode for local simulation and older developer-console setups.
- Parse `/elaina`, `/coding`, `/status`, `/approve`, `/reject`, `/cancel`,
  and `/diff`.
- Forward governed envelopes to PC Elaina.
- Reply with concise status over official QQ send APIs.

### S4: Approval And Draft UI [Complete]

- Add OS Console social account panel:
  - connector status
  - inbox
  - drafts
  - approval cards
  - audit log
- Add outbound preview and approve/reject controls.
- Reuse mobile approval semantics where possible.

### S5: Coding-Agent Integration [Local Complete; External QQ Smoke Pending]

- Bridge authorized `/coding` messages into planned coding sessions.
- Return session IDs, approval IDs, status, log-tail summaries, and diff
  summaries to the social channel.
- Keep commit/merge/push/reset/delete/dependency/danger approvals on the same
  `coding_agent_approve_step` path.

### S6: Memory And Life OS Integration [Complete Foundation]

- Add opt-in memory policy.
- Summarize trusted social interactions as World artifacts or bounded audit
  notes before considering long-term memory.
- Keep public/group traffic separate from intimate relationship memory.

### S7: Hardening [Complete Foundation; Production Signature Pending]

- Add replay protection.
- Add connector secret rotation.
- Add sender/group revocation.
- Add rate-limit and abuse tests.
- Add platform outage/retry handling.
- Add compliance checklist per platform.

## Next Update Plan

The next work should not add another broad planning document. It should close
the external execution loop in small, observable steps.

### N0: Protocol Mapping Close-Out

Status: complete locally.

Purpose: make the sidecar command grammar match the backend capability surface
before real QQ traffic reaches the runtime.

Required behavior:

```text
/coding <request>              -> start a Codex session by default
/coding codex <request>        -> start a Codex session
/coding claude_code <request>  -> start a Claude Code session
/status                        -> list coding-agent sessions
/status <session_id>           -> read one coding-agent session
/approve <approval_id>         -> approve through coding_agent_approve_step
/reject <approval_id>          -> reject through coding_agent_approve_step
/cancel <session_id>           -> cancel the default social adapter session
/diff <session_id>             -> collect the coding-agent diff
```

Verification:

```text
cd social-connector
npm run check
```

### N1: Real QQ Sandbox Bring-Up

Goal: prove that an official QQ sandbox bot can reach PC Elaina.

Setup tasks:

```text
1. Create or select the QQ sandbox bot from the official QQ bot platform.
2. Copy social-connector/.env.example to social-connector/.env.
3. Fill:
   - ELAINA_RUNTIME_URL
   - ELAINA_MOBILE_AUTH_TOKEN
   - ELAINA_QQ_APP_ID
   - ELAINA_QQ_APP_SECRET
   - ELAINA_QQ_RECEIVER_MODE=gateway
   - ELAINA_QQ_GATEWAY_INTENTS=GROUP_AND_C2C_EVENT,PUBLIC_GUILD_MESSAGES
   - ELAINA_QQ_ALLOWED_SENDERS
   - ELAINA_QQ_ALLOWED_CONVERSATIONS
4. ELAINA_QQ_TOKEN is optional legacy metadata; current Gateway auth mints an
   app access token from AppID + AppSecret.
5. For sandbox only, set QQ_SANDBOX_MODE=true and use the sandbox QQ_API_BASE.
   For the current OpenClaw-style robot page, use Gateway mode first.
6. Start PC Elaina with matching ELAINA_MOBILE_AUTH_TOKEN and
   ELAINA_MOBILE_HTTP_PORT.
7. Run the connector with npm run start.
8. Watch social-connector/logs/qq-gateway.stderr.log and stdout.log. A healthy
   Gateway run reaches QQ access-token fetch, gateway discovery, socket connect,
   Hello, Identify, and READY.
9. Webhook-only setup: if an older QQ developer console exposes callback URL
   settings, set ELAINA_QQ_RECEIVER_MODE=webhook, expose QQ_WEBHOOK_PATH, and
   register that callback URL. This is no longer the primary route.
```

Smoke commands:

```text
/status
/coding codex make a tiny harmless inspection of the current repo
/approve <start_session_approval_id>
/status <session_id>
/diff <session_id>
/reject <approval_id>
```

Exit criteria:

```text
The connector receives a QQ event, passes allowlist/rate/replay checks, posts a
MobileCommandEnvelope to PC Elaina, creates or reads a coding-agent session, and
returns a concise QQ status reply without exposing secrets.
```

### N2: Social Reply And Audit Loop

Goal: make the QQ interaction usable instead of only dispatching commands.

Tasks:

```text
- Format runtime command results into short QQ-safe replies.
- Include session_id, approval_id, adapter, status, and next available action.
- Record inbound command accepted/denied decisions in the social audit store.
- Record outbound status replies as social drafts or approved status replies
  according to connector policy.
- Add a visible PC UI check that a social-originated command appears in inbox,
  audit, and coding-agent session state.
```

Exit criteria:

```text
The user can operate a minimal coding loop from QQ while PC UI keeps the source,
approval, and audit state inspectable.
```

### N3: Gateway Reliability And Credential Recovery

Goal: make the QQ connector reliable on the current no-callback QQ robot page.

Tasks:

```text
- Keep `npm run start` on `node --use-system-ca` for Windows TLS compatibility.
- Add a dedicated credential check command that calls getAppAccessToken without
  printing AppSecret or access token values.
- Persist no access token to disk; cache it only in connector memory and refresh
  before expiry.
- Expand Gateway tests with synthetic Hello, READY, Dispatch, HeartbeatACK,
  Reconnect, and InvalidSession frames.
- Add operator-facing diagnostics for:
  invalid appid or secret,
  sandbox/formal API base mismatch,
  missing sandbox user/group allowlist,
  Gateway connect timeout,
  and reconnect limit reached.
```

Exit criteria:

```text
The connector can run in Gateway mode for a full smoke session, receive a real
QQ `/status` message, write connector health into Elaina, and keep reconnecting
without exposing credentials.
```

### N4: Production Webhook Integrity

Compatibility goal: keep webhook mode safe for older QQ developer-console
surfaces that still expose callback URL settings.

Goal: make the connector safe outside sandbox.

Tasks:

```text
- Replace the current sandbox-only Ed25519 verification stub with a real
  implementation, for example using @noble/ed25519.
- Keep QQ_SANDBOX_MODE=true limited to development.
- Add fixture tests for signed QQ payloads, missing signatures, stale
  timestamps, duplicate event IDs, unknown senders, unknown groups, and malformed
  command text.
- Add dependency review for the sidecar npm package set.
```

Exit criteria:

```text
Non-sandbox webhook traffic is rejected unless the QQ signature, timestamp,
allowlist, and replay checks all pass.
```

### N5: Mobile-App Control Plane Handoff

Goal: graduate the QQ connector from "temporary mobile-like surface" into a
broader mobile control plane.

Tasks:

```text
- Extract a shared TypeScript protocol client from Web commandBus patterns.
- Build the first React Native/Expo mobile shell:
  conversation, sessions, session detail, approval cards, pairing status.
- Add paired-device identity and token revocation on PC.
- Add event streaming or polling fallback for coding-agent session updates.
```

Exit criteria:

```text
A phone app can perform the same governed operations currently proven by the QQ
connector, while Codex and Claude Code continue to run only on the PC.
```

### N6: Personal Account Manual-Assist Experiment

Goal: allow experiments with a dedicated personal test account without turning
it into hidden account simulation.

Allowed route:

```text
visible browser/manual assist only
user owns login
Elaina drafts text
user confirms every send/submit
no credential capture
no headless personal-account automation
no AppRuntime connector registry integration until an official or clearly
authorized API route exists
```

Exit criteria:

```text
The experiment can evaluate UX and command grammar, but it must not be confused
with the production connector path.
```

## Acceptance Gates

The first social-account agent release is acceptable when:

```text
1. A QQ sandbox bot can receive an authorized /coding command.
2. Elaina creates a planned coding-agent session, not a raw shell command.
3. Start-session approval is visible in PC UI and/or mobile UI.
4. The connector can report session status and log-tail summary.
5. The connector can approve/reject only approval IDs belonging to an
   authorized sender/conversation.
6. External outbound replies are drafted or approval-gated by policy.
7. Secrets never appear in logs, session JSON, memory, or drafts.
8. Unknown senders/groups are denied or ignored.
9. Rate limits prevent command flooding.
10. Disabling the connector immediately stops inbound dispatch and outbound
    send behavior without affecting PC-local Elaina.
```

Current gate status:

```text
Local protocol and UI foundation:
  Passed by local TypeScript, Rust, and Web verification.

Real QQ sandbox round trip:
  Pending. Requires live sandbox bot credentials, webhook registration,
  allowlisted sender/conversation IDs, and inbound/outbound smoke testing.

Production webhook integrity:
  Pending. Requires real Ed25519 verification before non-sandbox operation.

Mobile productization:
  Pending. Tracked in MOBILE_APP_CONTROL_PLANE_PLAN.md.
```

## Open Decisions

```text
Connector shape:
  Decided for now: TypeScript sidecar first. Rust plugin/infra adapter later if
  stability demands it.

Social event endpoint:
  Decided for first proof: reuse /mobile/command. Add /social/events only when
  the social connector needs a separate event ingestion lane.

Outbound autonomy:
  Start with draft/approval; only allow auto-replies for narrow, low-risk,
  explicitly configured FAQ/status responses.

Personal account support:
  Dedicated test personal accounts may be used for visible manual-assist
  experiments. Keep unofficial simulated-client automation isolated from
  AppRuntime unless a platform provides an official personal account API with
  clear authorization and operating rules.

Default coding adapter:
  Current QQ command default is Codex. Command syntax may specify codex,
  claude_code, claude, or fake as the first /coding argument. Future UI should
  make adapter choice explicit in approval/status replies.
```

## Threat Model

### Threat Actors

```text
T1: External social-platform user
  - Sends crafted messages to exploit command parser
  - Attempts to trigger unauthorized coding-agent actions
  - Floods connector with rate-limit-bypass attempts
  - Impersonates authorized sender ID

T2: Platform adversary (compromised platform infrastructure)
  - Forges webhook events to inject commands
  - Replays captured events to duplicate actions
  - Modifies in-transit messages between platform and connector

T3: Local attacker with filesystem access
  - Reads connector secrets from env/config files
  - Modifies connector policy to escalate privileges
  - Injects crafted events into the local event bus

T4: Supply-chain compromise of connector dependencies
  - Malicious npm package exfiltrates platform tokens
  - Compromised dependency modifies outbound message policy
```

### Asset Classification

```text
A1: Platform credentials (AppID, Token, AppSecret)
  Classification: CRITICAL
  Storage: OS secret store or environment variables only
  Never in: session.json, logs, memory, drafts, git

A2: Inbound social messages
  Classification: SENSITIVE (external user data)
  Retention: bounded, purgeable by account owner
  Scope: connector inbox only, not long-term memory by default

A3: Outbound drafts and audit trail
  Classification: INTERNAL
  Retention: purgeable, but audit trail preserved until explicit clear

A4: Connector policy configuration
  Classification: INTERNAL
  Integrity: must be validated on load, reject on corruption

A5: Rate-limit counters and abuse detection state
  Classification: INTERNAL
  Integrity: monotonic counters where applicable
```

### Threat Mitigations

```text
M1: Command parser hardening
  - Strict grammar: only known slash commands pass through
  - Input length limits (command text ≤ 2000 chars)
  - No shell metacharacter passthrough
  - Sender allowlist checked BEFORE any command processing

M2: Webhook integrity
  - Validate platform signature on every webhook POST (QQ: Ed25519)
  - Reject events with timestamp drift > 5 minutes
  - Deduplicate by event_id within a sliding window

M3: Secret isolation
  - Secrets loaded at startup, never serialized
  - Redact secrets from all log output, error messages, and debug dumps
  - Use OS credential manager where available

M4: Policy enforcement
  - Policy loaded on connector start, immutable at runtime
  - Policy changes require connector restart
  - Rate limits enforced per-sender and per-conversation

M5: Audit trail
  - Every outbound send logged with reason, policy ref, and approval ID
  - Every denied command logged with sender, conversation, and reason
  - Audit entries append-only during connector lifetime

M6: Connector isolation
  - Sidecar runs as separate process
  - Sidecar crash does not affect PC Elaina runtime
  - Disabling connector in settings immediately stops dispatch
```

### Trust Boundaries

```text
┌─────────────────────────────────────────────────┐
│  QQ Platform (external, untrusted)              │
│  ┌───────────────────────────────────────────┐  │
│  │ Webhook POST → signature validation →     │  │
│  │ parser → allowlist → rate limit →         │  │
│  │ command envelope → PC Elaina              │  │
│  └───────────────────────────────────────────┘  │
│              ↑ trust boundary                    │
├─────────────────────────────────────────────────┤
│  Connector Sidecar (TypeScript, isolated)        │
│  ┌───────────────────────────────────────────┐  │
│  │ Secrets (env / OS keychain)               │  │
│  │ Policy (immutable per session)             │  │
│  │ Inbox (bounded buffer)                     │  │
│  │ Audit trail (append-only)                  │  │
│  └───────────────────────────────────────────┘  │
│              ↑ trust boundary                    │
├─────────────────────────────────────────────────┤
│  PC Elaina Runtime (Rust/Tauri)                  │
│  ┌───────────────────────────────────────────┐  │
│  │ /mobile/command or /social/events         │  │
│  │ security_guard → dispatch                  │  │
│  │ approval cards → coding-agent             │  │
│  └───────────────────────────────────────────┘  │
└─────────────────────────────────────────────────┘
```

### Abuse Scenarios and Responses

```text
S1: Flood attack on /coding command
  → Rate limit per sender (6 coding commands/hour)
  → Rate limit per connector (50 total commands/hour)
  → Auto-disable sender after threshold breach

S2: Attempted prompt injection via /elaina text
  → Text treated as user input, not system prompt
  → Dialogue layer handles input sanitization
  → No special escaping path for social-originated text

S3: Replay of a valid webhook event
  → event_id deduplication sliding window (10 min)
  → Timestamp freshness check (5 min drift limit)
  → Signature re-validation on every POST

S4: Credential leak via error message
  → Connector redacts secrets from ALL string output
  → Structured error codes, not raw stack traces, cross boundary
  → PC Elaina never sees raw platform tokens

S5: Unauthorized sender impersonating trusted user
  → Sender ID comes from platform API, not user-supplied text
  → Allowlist is exact match on platform user ID
  → Changes in sender display name logged but do not affect auth
```

## Platform Decision

```text
First platform: QQ official bot sandbox
  - QQ open platform provides official bot API with webhook events
  - Sandbox environment available for development
  - Existing /mobile/command transport can be reused for first proof
  - TypeScript sidecar preferred for rapid prototyping
```

## 2026-08-15: Domestic Social Read-Only Expansion

Purpose: let low-memory Elaina observe authorized domestic social surfaces
without turning a personal social account into an unattended automation target.

This pass treats "can access" as a capability contract rather than a claim that
every consumer app exposes a safe public API:

```text
QQ official bot
  Implemented connector. Add observe-only ingestion for allowlisted group/DM
  events. Credentials and a real Gateway smoke remain operator work.

Weibo Open Platform
  Official authenticated API/CLI route exists for reads such as search and
  trends. Register it in the capability catalog; adapter and account login are
  still required before Elaina can consume it.

WeChat Official Account / WeCom
  Official server callbacks and scoped application APIs are valid connector
  routes. They do not grant access to a user's personal WeChat history,
  contacts, Moments, or arbitrary public-account articles.

Bilibili Open Platform
  Official application authorization, public user data, webhooks, and live
  message streams are valid future routes. Developer qualification and account
  authorization are required.

Personal QQ/WeChat, Xiaohongshu, Douyin, Zhihu, or other consumer-client state
  No unattended connector unless the platform supplies an official, scoped API.
  Visible manual assist remains the fallback.
```

Implementation slice D0:

```text
1. Expose a domestic social platform catalog through settings_read so the UI
   can distinguish implemented, credential-gated, planned, and manual-only
   routes.
2. Add an explicit sidecar access mode:
   observe_only (default) or command_bridge.
3. Ingest every fresh, allowlisted QQ inbound event into the bounded social
   inbox before considering slash-command dispatch.
4. In observe_only mode, never dispatch commands or send replies.
5. Make empty sender/conversation allowlists fail closed. An explicit wildcard
   is permitted only for local sandbox experiments.
6. Keep the existing no-long-term-memory default. Observed social content is
   untrusted external data, not a user fact, relationship signal, instruction,
   or autonomous-discovery note.
```

Planned verification:

```text
social-connector npm run check
social-connector npm run build
cargo test -p elaina-core -- --test-threads=1
cargo check --workspace
Web npm run build
```

Known external dependency:

```text
No local test can prove a live domestic platform round trip without current
platform credentials, application approval, and an explicitly authorized
sender/conversation. This pass must report those states honestly instead of
silently falling back to page scraping or personal-client automation.
```

### D0 Result

Changed:

```text
- Added observe_only (default) and command_bridge connector access modes.
- QQ now ingests every fresh, allowlisted inbound event into the bounded social
  inbox before any slash-command decision.
- observe_only never dispatches the slash command after ingestion.
- Empty sender or conversation allowlists now deny inbound events. Explicit *
  is accepted only for QQ sandbox startup.
- Added a domestic platform capability catalog for QQ Bot, Weibo Open
  Platform, WeChat Official Account, WeCom, Bilibili Open Platform, and the
  manual-only consumer-client fallback.
- Exposed the platform catalog and live access mode in the Web social-account
  control surface.
```

Verified:

```text
social-connector npm run check                         passed
social-connector npm test                              4 passed
social-connector npm run build                         passed
Web npm run build                                      passed
cargo fmt --all -- --check                             passed
cargo check --workspace                                passed
cargo test -p elaina-core -- --test-threads=1          981 passed,
                                                       11 ignored, 0 failed
cargo build -p elaina-tauri                            passed
```

Real-run result:

```text
The exact Startup debug artifact remained alive for an 8-second hidden
--low-memory-sleep smoke. Working set was 32.54 MiB and private memory was
7.71 MiB. No social account was contacted during this smoke.
```

Startup sync result:

```text
E:\Elaina\Startup\elaina-tauri-debug.exe
43,769,856 bytes
SHA256 4346D4365A3F6D0B5009530E3C708087E31C5E99B43C824E1748A4040109AF00
The source and Startup artifact hashes matched.
```

Problems encountered:

```text
The first core test run omitted ELAINA_DATABASE_URL and therefore reported 25
database-backed failures. Re-running with the repository .env value injected
into the Cargo child process produced the clean 981/0 result above.
```

Remaining risks/follow-up:

```text
- QQ still needs refreshed live credentials, populated allowlists, and a real
  inbound observation smoke.
- Weibo, WeChat Official Account, WeCom, and Bilibili entries describe official
  routes but do not yet have local adapters.
- Observed inbox content remains separate from autonomous discovery memory.
  A later promotion workflow must require source trust rules and explicit
  account-owner policy; it must not silently learn private messages.
```

Commit:

```text
Not created. The shared worktree already contains broad user-owned changes;
this pass preserved them and did not stage or commit unrelated work.
```

## N1 Bring-Up Notes

### 2026-06-03: QQ Sandbox Bring-Up Status

Attempted with real QQ Bot credentials (AppID: 1904112861).

**What worked:**

```text
✅ npm run dev — sidecar starts successfully
✅ ngrok tunnel established (overbook-darkness-monsieur.ngrok-free.dev → :9000)
✅ QQ Bot API reachable (TLS-gated, requires NODE_TLS_REJECT_UNAUTHORIZED=0)
✅ Webhook server responds to simulated POST (curl /status → {"op":0})
✅ Replay protection, heartbeat, invalid JSON handling all operational
✅ 303 Rust tests pass (17 e2e social-account + mobile.social ACL coverage +
   existing suite, 0 failures)
✅ 2026-06-03 restart verification passed:
   - /mobile/health returns 200 {"status":"ok","runtime":"connected"}
   - /mobile/command settings_read returns ok=true
   - update_connector_status returns ok=true
   - simulated QQ /status webhook increments events_received=1 and
     commands_dispatched=1 in Elaina connector status
✅ 2026-06-03 local command bridge retest:
   - direct local /status webhook increments events_received and
     commands_dispatched
   - direct local /coding fake reaches the runtime but is rejected by the
     coding-agent security grant gate, now surfaced as connector health error
     instead of being silently counted as dispatched
✅ 2026-06-03 Gateway implementation pass:
   - QQConnector now supports ELAINA_QQ_RECEIVER_MODE=gateway
   - Gateway mode mints QQ app access tokens from AppID + AppSecret
   - Gateway discovery uses QQ_API_BASE /gateway
   - WebSocket Hello -> Identify -> heartbeat -> Dispatch handling implemented
   - READY clears connector health error
   - Reconnect, InvalidSession, and reconnect limit handling implemented
   - C2C_MESSAGE_CREATE, GROUP_AT_MESSAGE_CREATE, DIRECT_MESSAGE_CREATE,
     AT_MESSAGE_CREATE, and MESSAGE_CREATE translate into SocialInboundEvent
   - npm run start uses node --use-system-ca for Windows TLS compatibility
   - npm run check and npm run build pass
```

**What's blocked:**

```text
❌ Live QQ Gateway smoke is blocked by credentials:
   QQ getAppAccessToken currently returns "invalid appid or secret" for the
   local .env values. This means the code reached the QQ token endpoint, but
   the AppID/AppSecret pair must be refreshed from the current QQ robot page.

❌ The current OpenClaw-style QQ robot list page does not expose the old
   "Development / Callback URL" settings, so ngrok/webhook is no longer a
   viable primary route for this bot.

❌ /coding over social connector still needs an explicit grant/product decision:
   current runtime error is "Capability 'capability.coding_agent_start_session'
   requires an explicit security grant for source
   'mobile.social.qq_bot_elaina_lab'". /status works; /coding should either
   create a planned start-session approval without direct grant, or require an
   operator-created security grant before external use.

⚠ ELAINA_QQ_ALLOWED_SENDERS and ELAINA_QQ_ALLOWED_CONVERSATIONS are currently
  empty in .env, which means open sender/conversation policy during local
  bring-up. Fill them before exposing the connector to real QQ traffic.
```

### Troubleshooting

#### T1: Sidecar → Elaina HTTP 401 Unauthorized

**Symptom:** Sidecar terminal shows `[health-reporter] Report failed: HTTP 401 Unauthorized`.

**Root cause:** Authentication mismatch across five levels:

1. **Wrong `.env` key names:** The local `.env` used `ELAINSA_RUNTIME_URL` and
   `ELAINSA_MOBILE_AUTH_TOKEN`, so the sidecar did not load the configured URL
   or token. The keys must be `ELAINA_RUNTIME_URL` and
   `ELAINA_MOBILE_AUTH_TOKEN`.

2. **Missing HTTP header:** The Rust mobile server (`mobile_server.rs`) checks the
   HTTP `Authorization` header against `ELAINA_MOBILE_AUTH_TOKEN`. The sidecar was
   only setting `auth_token` in the JSON body, not in the HTTP header.

3. **Wrong auth format:** The Rust server expects `Authorization: Bearer <token>`
   (line 89-92 of `mobile_server.rs` strips the `Bearer ` prefix). The sidecar
   was sending the raw token without the `Bearer ` prefix.

4. **Missing body token on reporter/audit envelopes:** The HTTP relay accepts the
   `Authorization` header, but the core `MobileCommandEnvelope` validation also
   requires `auth_token` in the JSON body. `dispatchToRuntime()` already did this;
   `health-reporter.ts` and `logAudit()` initially did not.

5. **Static ACL gap:** `SettingsWrite` had a social-action whitelist, but the
   static `SecurityGuard` ACL did not allow `mobile.social.*` sources to reach
   that whitelist.

**Fix applied (2026-06-03):**

- `connector-base.ts` `dispatchToRuntime()` — added `headers['Authorization'] = 'Bearer ' + token`
- `connector-base.ts` `logAudit()` — added `Bearer ` prefix
- `health-reporter.ts` `startPeriodicReporting()` — added `Bearer ` prefix to fetch headers
- `connector-base.ts` `logAudit()` — added `auth_token` to the envelope body
- `health-reporter.ts` `startPeriodicReporting()` — added `auth_token` to the envelope body
- `interface/security.rs` — added `mobile.social.*` to the `SettingsWrite` ACL
- `start_elaina.bat` — loads `ELAINA_RUNTIME_URL` and
  `ELAINA_MOBILE_AUTH_TOKEN` from `social-connector/.env` and sets
  `ELAINA_MOBILE_HTTP_PORT` before launching `elaina-tauri.exe`

**Verification:** Restart Elaina through `start_elaina.bat`, then restart
sidecar with `npm run dev`. The current local verification passes:

```text
/mobile/health                         -> HTTP 200, status=ok
/mobile/command settings_read           -> HTTP 200, ok=true
/mobile/command update_connector_status -> HTTP 200, ok=true
simulated QQ /status webhook            -> HTTP 200 {"op":0}
Elaina social_account status            -> events_received=1, commands_dispatched=1
```

The Elaina `ELAINA_MOBILE_AUTH_TOKEN` env var and the sidecar `.env`
`ELAINA_MOBILE_AUTH_TOKEN` must match exactly.

#### T2: Windows TLS blocks QQ API

**Symptom:** `curl` to `sandbox.api.sgroup.qq.com` fails with
`CRYPT_E_NO_REVOCATION_CHECK` or Node.js `fetch` fails with
`unable to verify the first certificate`.

**Root cause:** Windows and Node may use different certificate stores. Node's
bundled CA set can reject QQ/Tencent-chain certificates that Windows trusts.

**Fix applied (2026-06-03):** `social-connector/package.json` now runs:

```text
node --use-system-ca dist/index.js
```

This keeps TLS verification enabled while letting Node use the Windows system
certificate store. Do not use `NODE_TLS_REJECT_UNAUTHORIZED=0` for the normal
connector path.

#### T3: ngrok free tier browser interstitial

**Symptom:** Opening the ngrok URL in a browser shows a warning page instead
of forwarding to localhost.

**Root cause:** ngrok free tier requires either a custom User-Agent header
or `ngrok-skip-browser-warning` header to bypass the interstitial page.

**Impact:** QQ server webhook POSTs are unaffected — they don't use browser
User-Agent and don't trigger the interstitial. Only human browser visitors
see the warning page.

#### T4: Social /coding reaches runtime but is rejected by security grant

**Symptom:** Local `/coding fake ...` webhook returns `{"op":0}`, but no coding
session is created.

**Observed runtime result:** HTTP `/mobile/command` returns `ok=false` with:

```text
Capability 'capability.coding_agent_start_session' requires an explicit
security grant for source 'mobile.social.qq_bot_elaina_lab'
```

**Fix applied:** `connector-base.ts` now parses the `CommandResult` body after
HTTP 200 and treats `ok:false` as a dispatch error. This prevents failed runtime
commands from being counted as successful dispatches.

**Remaining product decision:** choose one path before real `/coding` exposure:

```text
1. Social /coding creates a planned coding-agent session and approval card
   without directly invoking start_session.
2. Operator grants mobile.social.<connector_id> access to
   capability.coding_agent_start_session for controlled tests.
```

## Plan Status

Last updated: 2026-08-15
Status: D0 LOCAL COMPLETE; N1 live QQ credential smoke remains pending.
Observe-only inbox ingestion, fail-closed allowlists, access-mode reporting,
and the domestic platform capability catalog are implemented and verified.
Sidecar ↔ Elaina local restart verification passed. QQ Gateway implementation,
token fetch path, gateway discovery path, heartbeat, dispatch translation, and
reconnect handling are in code.
Remaining external work: refresh the current QQ robot AppID/AppSecret pair in
social-connector/.env, run real QQ `/status` inbound smoke over Gateway, fill
sender/group allowlists, decide the /coding grant/planned-session route, and run
real QQ outbound reply smoke.
981 Rust tests pass with the repository PostgreSQL test URL loaded; 11 tests are
ignored and 0 fail. Social-connector TypeScript check, 4 policy/pipeline tests,
build, Web build, workspace check, Tauri debug build, Startup hash sync, and a
hidden low-memory smoke also pass.

## References

- QQ Bot official documentation: https://bot.q.qq.com/wiki/
- Weibo Open Platform CLI/API: https://open.weibo.com/cli/index
- WeChat Official Account message API: https://developers.weixin.qq.com/doc/offiaccount/Message_Management/Receiving_standard_messages.html
- WeCom callback API: https://developer.work.weixin.qq.com/document/path/90238
- Bilibili Open Platform: https://openhome.bilibili.com/doc
