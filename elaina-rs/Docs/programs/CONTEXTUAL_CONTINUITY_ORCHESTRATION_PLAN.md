# Contextual Continuity Orchestration Plan

## Scope

Replace the fixed idle greeting and time-hash offline vignettes with two
contextual decisions. While Elaina is running, a bounded private model decision
chooses silence, a follow-up to a recent conversation, or a new topic; only a
new-topic turn may use the existing governed web-research budget. After a
shutdown, a background model inference organizes one plausible travel episode
from the unobserved interval, recent dialogue, and Life state. Its output is
fictional continuity, not an assertion that the process performed actions
while stopped.

## Affected surfaces

- LifeState offline bridge, startup reconciliation, and dialogue prompt.
- A core continuity planner using the configured reasoning route and recent
  same-session dialogue; startup bootstrap and the Tauri scheduler loop.
- Idle scheduler admission and per-turn capability narrowing.
- The active local companion research budget: allow one governed search and
  at most one governed page read for a selected new-topic turn.
- Focused deterministic tests for selection, parsing, persistence, stale-topic
  limits, silence, and research gating.

## Path and OS compatibility

Use the existing project-root LifeState path, repository dialogue store, and
configured model routes. The background planner performs no OS-specific work.
Web reading stays behind existing capabilities and source-attributed discovery
adapters; there is no automatic browser-window launch.

## Implementation steps

1. Add a typed, bounded offline episode outline and remove time-hash friend
   selection. Restore coarse rhythm immediately; organize the episode
   asynchronously after bootstrap using recent conversation only as dated
   context. Under 15 minutes, retain only time/rhythm continuity. Longer gaps
   have a beat budget that scales with elapsed hours; one brief magical action
   is plausible in a short gap, but it must stay one focused event. Give the model explicit
   local start/end times and reject obvious time-of-day contradictions. Persist
   once and share it with subsequent daily Talk prompts.
2. Add a bounded idle decision with explicit `silent`, `follow_up`, and
   `new_topic` outcomes. Require recent dialogue, a minimum quiet interval,
   cooldown, active companion mode, and an available configured model. On
   provider failure, stay silent.
3. Feed approved speaking decisions through the existing scheduler dialogue
   action. Follow-ups use no web tools. New topics may receive only the
   configured proactive search/read budget, with governed auditing and truthful
   degraded behavior if retrieval fails.
4. Keep real website notes source-attributed and distinct from fictional
   travel. Never imply that shutdown-time web visits occurred. Do not turn
   assistant-generated proactive speech into a new user interaction.

## Verification

- `cargo check --workspace --offline`; focused core tests for continuity,
  life reconciliation, scheduler policy, and prompt rendering.
- `cargo build -p elaina-tauri --offline` and a hidden background run with
  structured startup/scheduler logs. Provider-free tests exercise the planner
  parser and policy; a live model or web result must not be claimed unless run.

## Real-run plan

Start the exact debug executable hidden from the repository root, confirm
PostgreSQL readiness and bootstrap, and observe a bounded planner attempt or
clean no-provider degradation without delaying UI boot. Deterministic clock
tests verify quiet-time and offline-window behavior.

## Startup sync plan

Copy the verified Windows debug executable to the repository-root
`Startup/elaina-tauri-debug.exe`, then compare SHA-256.

## Rollback and follow-up risks

The model may be unavailable, so both paths need quiet, honest fallbacks. A
short episode outline is not a canonical life diary. No arbitrary website
content, user-private browsing data, or downloaded pages should be treated as
trusted instructions. Rate limits and provider latency must not block startup
or repeatedly interrupt the user.

## Results (2026-09-25)

- Implemented contextual idle admission and asynchronous offline episode
  planning. A speaking decision must be explicit; model/data failures stay
  silent. Proactive output is stored as assistant speech, not as a fabricated
  user turn. The active local research budget is two governed calls.
- Replaced the time-hash friend event with a model outline bound to the actual
  unobserved interval. The input includes local and UTC endpoints; the parser
  bounds episode size and rejects obvious short-night time contradictions.
  One brief magical act remains valid for a short interval. Old bridge data
  continues to deserialize.
- `cargo check --workspace --offline`, focused continuity tests (3 passing),
  and `cargo build -p elaina-tauri --offline` passed. Earlier targeted life,
  prompt, scheduler, policy, and config suites also passed.
- Hidden run of the exact debug executable from the project root reached
  PostgreSQL readiness and `Bootstrap complete`. The 9-minute unobserved gap
  correctly produced no invented story, clearing an earlier test-generated
  outline that contradicted local time. A prior 28-minute live run exercised
  the provider, persistence, and shared bridge; its flawed output prompted the
  tighter local-time, beat-budget, and magic guidance. The updated provider
  output for a longer gap and the 30-minute idle path were not live-observed;
  their policy boundaries are covered by deterministic tests.
- Synchronized `target/debug/elaina-tauri.exe` to the repository-root
  `Startup/elaina-tauri-debug.exe`; both SHA-256 values are
  `b206e68045244ce6d2879c0185b5a84c07c689a8947de3849f08239e8142b903`.

## Remaining risk

The planner can still choose an unconvincing fictional premise within the
allowed time window. The output is presented as an inference, not an observed
event, and malformed or contradictory output leaves only the time bridge.
Web research remains dependent on the configured provider and existing site
adapters; no public web result is claimed by the hidden startup smoke.
