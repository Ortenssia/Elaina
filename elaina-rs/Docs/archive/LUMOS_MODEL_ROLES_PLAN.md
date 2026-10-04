# Lumos Model Roles

Status: step 1 implemented (2026-09-28)

## Planning record

Scope:
Elaina's Lumos system sends every language-model job to `reason_primary`, so
background work competes with live replies and every job pays for the same
model. Split work by *function* into four Lumos roles. Latency and cost are
attributes shown per role, not roles themselves (agreed with the user; a
"fast" role was rejected because no call site has "being fast" as its job).

| Role | Function | Route | Call sites |
|---|---|---|---|
| 对话 Chat | Speak as Elaina: live replies, RP scenes, greetings, the fused streaming tool loop | `reason_primary` (+ `reason_backup`) | dialogue service, chat/stream runners, companion stream, `rp.rs` |
| 行动 Agent | Decide and plan tool use with the neutral planner prompt | `agent_primary` | `chat_runner::run_agent_loop` |
| 记忆 Memory | Turn conversations into durable knowledge | `memory_primary` | consolidation worker, maintenance, lore generation/extraction |
| 叙事 Narrative | Write Elaina's own texts | `narrative_primary` | diary, offline journey stories |

Out of scope: activity/game controllers (Werewolf/TRPG) belong to the
activity system, not Lumos, and keep their current routing. Vision, ASR,
TTS, image generation and local embeddings keep their routes.

Rules:
- New routes live under `runtime.models` like `image_primary`. An empty route
  means "follow the chat model" (`RuntimeConfig::route_for`), so existing
  settings behave exactly as before.
- Agent: an assigned Agent model always uses the two-request path (Agent
  plans and runs tools, Chat writes the reply) because the fused stream is the
  chat model's own reply. Unassigned keeps today's fused/planner selection.
- Failure behavior per call site is unchanged; an assigned role does not add a
  new silent fallback in this step.

Affected surfaces: `infra/loader/config.rs` (+ `config/document.rs`),
`service/dialogue/chat_runner.rs`, `service/agent/runtime.rs`,
`service/memory/mod.rs`, `service/memory/consolidation_worker.rs`,
`service/agent/continuity.rs`, `runtime/diary.rs`; Web settings types,
route policy and the 魔力回路 route groups; the settings gate.

Path/OS compatibility check: configuration and routing only.

Verification: Rust unit tests for the resolver, YAML round-trip and absence,
planner-path selection, and call-site routing (memory/narrative use the
assigned model, unassigned uses the chat model); existing dialogue, memory and
agent tests; Web build gates including the Magic Circuit regression; headless
render of the new route group.

Real-run plan: user assigns a cheaper model to Memory, chats, and confirms
the consolidation request goes to that model (logs show the route).

Startup sync plan: `build_debug.bat`.

Rollback/follow-up risks: reverting leaves unknown `runtime.models.*_primary`
keys in `setting.yaml`, which older builds ignore. Follow-up steps: a
live-first queue so background roles never delay replies, and per-role
latency/failure metrics.

## Result record (step 1, 2026-09-28)

Changed:
- `RuntimeConfig` gains optional `agent_primary`, `memory_primary`,
  `narrative_primary` (under `runtime.models`), `ModelRole`,
  `route_for(role)` (unassigned → `reason_primary`) and `role_is_assigned`.
- Agent: `resolve_model_route` understands `agent_primary`;
  `should_use_streaming_tool_loop` declines the fused stream when an Agent
  model is assigned; `run_agent_loop` plans with the Agent model while the
  chat model still writes the reply.
- Memory: lore generation/extraction, maintenance and the consolidation
  worker use `route_for(Memory)`.
- Narrative: diary and offline journey stories use `route_for(Narrative)`.
  The continuity planner's shared `route()` became `route(role)` so idle
  greeting decisions (conversational initiative) stay on Chat.
- Web: the three keys join `MODEL_ROUTE_KEYS` (selection, catalog warnings
  and provider renames apply); normalized to empty routes; the 魔力回路
  first group became "Lumos 模型分工" with 对话/行动/记忆/叙事 and the backup
  core; each role shows a live/background chip; unassigned roles read
  "跟随主模型" with a "跟随主推理核心" choice (`ModelRouteSelect` gained
  `emptyLabel`/`emptyHint`; vision/ASR/image keep "不启用").

Verified (Linux, rustc 1.95, PostgreSQL 16, Node 22):
- New Rust tests: resolver fallback and half-filled routes, independent
  assignment, YAML round trip including files without the new keys, fused
  stream declined when Agent is assigned, planner requests the Agent
  provider only when assigned.
- `cargo test -p elaina-core --lib -- --test-threads=1`: 419 passed, 5
  failed; all 5 fail identically without this change (two known
  prompt/greeting text assertions; three depend on Voice/Characters assets
  absent from the verification snapshot).
- Web: `tsc`, full `npm run build` gates; `check-model-catalog.mjs`
  extended (role selects, three "follow" choices and badges, live/background
  chips, unnumbered headings, assign and clear, provider rename carries a
  role route). Headless screenshot of the new group reviewed.

Real-run result: pending on Windows.

Remaining: step 2 (live-first queue for background roles) and step 3
(per-role latency/failure metrics). Assigned roles do not yet fall back to
the chat model on failure.

Commit: `feat(lumos): route Agent, Memory and Narrative work to their own models`.
