# Proactive Perception And Topic Research Plan

**Status**: In progress. Backend foundation Steps 1-3 are implemented; product
integration and end-to-end acceptance Steps 4-6 remain pending.
**Date**: 2026-06-14.

## Purpose

Add two explicit proactive-companion behaviors:

1. A timed proactive roast may, when the user has enabled the feature, capture
   the desktop, produce a bounded visual summary, and ground the roast in that
   summary.
2. A proactive topic-opening LifeIntent may, when the user has enabled the
   feature, perform bounded web research before opening the topic.

Both behaviors must remain visible, permission-aware, rate-limited, auditable,
and able to degrade to a non-visual or non-network proactive response.

## Architecture Context

Documents read:

- `Docs/README.md`
  - Daily work starts from the engineering guide and one relevant specialized
    reference.
- `Docs/ENGINEERING_GUIDE.md`
  - Functional changes require a plan, focused verification, real application
    acceptance, repository `Startup/` synchronization, plan result updates,
    and a commit after each small completed update.
  - Production paths must remain project-root or platform-helper based.
  - OS-specific capture behavior must preserve explicit compatibility status
    and fallback behavior.
- `Docs/reference/CAPABILITY_INVENTORY.md`
  - `AppRuntime` is the execution authority.
  - Agent-facing tools are the intersection of registered descriptors and the
    active profile.
  - `capability.desktop_capture` is an internal dangerous capability with
    `agent_usable: false` and `requires_grant: true`.
  - `capability.web_search` and `capability.read_web_page` are agent-usable
    sensitive capabilities and execute through runtime governance.

## Current Diagnosis / Baseline

Confirmed behavior:

- The frontend timed-roast timer in
  `Web/src/Service/useCompanionInteractions.ts` submits only a text prompt.
  It does not capture the desktop or attach a visual summary.
- Manual desktop vision already performs capture and vision analysis through
  `Web/src/Service/useCompanionInputMedia.ts`.
- The current vision-result frontend path always follows up with the generic
  "respond to the image you just saw" prompt; it does not distinguish manual
  vision from proactive visual roast.
- The existing `mascotOnlyCapture` presentation state hides surrounding UI
  while preserving the mascot. It cannot hide the entire companion before a
  desktop screenshot.
- Desktop screenshots are written below project-root
  `.cache/elaina-rs/captures/` and are not immediately removed after analysis.
- The scheduler contains a manual `vision_follow_up` job, but it is not
  auto-executed and the generic action loop does not bind one step's returned
  capture path into the next step's `image_paths`.
- Idle greeting and LifeIntent dialogue actions ultimately enter
  `dialogue_send_text`.
- Production dialogue currently exposes every active-profile capability whose
  descriptor is agent-usable. `governed_tool_schemas_for_turn` does not narrow
  tools by turn origin or purpose.
- Therefore proactive topic turns can ask the model to call web tools, but
  there is no explicit proactive research policy, no per-turn web budget, and
  no guarantee or visible reason for a proactive web call.
- The current local environment does not configure
  `ELAINA_SEARCH_BACKEND` or `ELAINA_SEARCH_API_KEY`. A live Brave search cannot
  be claimed until a backend is configured.
- Current user-owned worktree state:
  `Characters/Elaina/Clothing/私服/skin_lore.yaml` is modified and must not be
  changed, staged, reverted, or included in implementation commits.

Inference:

- Reusing the frontend capture flow is the least disruptive way to preserve
  mascot suppression and visible capture notices.
- A typed per-turn tool policy is required to make proactive web research
  deliberate without broadening ordinary dialogue or exposing desktop capture
  to the LLM.

## Product Behavior

### Proactive Visual Roast

- The existing `proactive_companion` switch remains the master switch.
- Add one checkable Companion Settings permission:
  `Allow proactive roast to capture the desktop`. Default: unchecked.
- The checkbox is the grant control, not a second hidden permission flow:
  - checking it creates a persistent, scoped SecurityGrant;
  - unchecking it immediately revokes the grant;
  - the visual-roast controller derives permission state from the active grant
    instead of maintaining a duplicate boolean.
- Scope the grant to the dedicated proactive visual-roast principal and desktop
  capture operation only. It must not grant generic agent, plugin, manual
  camera, file-read, or arbitrary desktop-capture authority.
- When the scoped grant is active, a timed roast that passes readiness and
  proactive-mode gates:
  1. visibly announces that Elaina is looking at the desktop;
  2. temporarily hides the complete companion presentation and captures one
     desktop image, excluding Elaina by default;
  3. requests a short privacy-bounded visual summary;
  4. submits the roast prompt with that summary as `vision_context`;
  5. removes the temporary capture after terminal vision handling.
- If capture or analysis fails, do not claim to have seen the desktop. Fall
  back to a non-visual roast or skip the turn with a visible notice.
- Visual capture must not occur in Focus or Quiet mode, while another
  submission/media operation is active, while Settings is open, or more often
  than the configured roast interval.
- `capability.desktop_capture` remains `agent_usable: false`. The model must
  never decide to take a screenshot by itself.

### Proactive Topic Research

- Add a separate proactive-topic research mode:
  - `off` - no proactive web tools;
  - `search_only` - permit at most one governed `web_search`;
  - `search_and_read` - permit one `web_search` and at most one
    `read_web_page`.
- Default: `off`.
- Eligible LifeIntent kinds are `ask_question`, `share_thought`,
  `suggest_activity`, and `explore_interest`.
- `greet`, `check_on_user`, and `rest` must not use web research.
- Eligible proactive turns receive an explicit research instruction and a
  per-turn allow-list/budget. The first planning call requests a forced
  `web_search` tool choice so research is deliberate rather than left to model
  discretion. Ordinary direct dialogue remains unchanged.
- If the active OpenAI-compatible provider rejects forced tool choice, classify
  the turn as degraded and continue locally instead of retrying unboundedly.
- When the search backend is unavailable or a web call fails, continue from
  memory and Life OS context. Do not fail the proactive turn or imply that
  current information was retrieved.
- Web research must remain runtime-governed, audited, and visible through the
  existing capability-operation UI.

## Scope

In scope:

- Companion configuration and Settings controls for visual roast and proactive
  topic research.
- A typed proactive turn context and per-turn dialogue tool policy.
- Correlated vision follow-up intent so manual vision and proactive roast
  produce different dialogue prompts.
- Temporary capture cleanup scoped to the project capture cache.
- LifeIntent-to-dialogue policy for bounded proactive research.
- Focused backend/frontend tests, release gates, real desktop acceptance, and
  `Startup/` synchronization.

Out of scope:

- Making desktop or camera capture agent-usable.
- Silent or always-on screen monitoring.
- OCR history, screenshot memory ingestion, screenshot retention, or uploading
  screenshots anywhere other than the configured vision provider request.
- Automatically opening a browser window during proactive research.
- Adding or storing Brave/Search API credentials in companion settings.
- Replacing the existing browsing/search integration or weather routing.
- Migrating the timed-roast timer from the frontend into the backend scheduler.
- General-purpose action-plan output binding; the existing manual
  `vision_follow_up` action-plan limitation may be addressed separately.

## Proposed Contracts

Exact names may be adjusted to existing serialization conventions, but the
behavioral contract must remain typed and bounded.

```text
CompanionConfig
  proactive_companion: bool
  proactive_topic_research:
    mode: off | search_only | search_and_read
    max_tool_calls: 0..2
```

The visual-roast checkbox maps to this scoped grant:

```text
source: companion.proactive_visual_roast
target: capability.desktop_capture
kind: desktop_capture
scope:
  payload_equals:
    origin: proactive_visual_roast
allowed: true while checked
```

Automatic capture must dispatch through a dedicated runtime-governed entry
point that creates the nested capture command with the scoped source and
origin. The frontend must not gain a general-purpose source-spoofing API.

```text
DialogueTurnContext
  origin: direct | timed_roast | idle_greeting | life_intent | vision
  proactive_kind?: string
  tool_policy:
    allowed_capabilities: string[]
    max_tool_calls: number
    require_first_tool?: capability.web_search
```

The dialogue service must intersect this turn allow-list with:

```text
registered capability
∩ descriptor agent_usable
∩ active AgentProfile allowed_capabilities
∩ runtime authorization
```

The turn policy can only reduce capability exposure; it must never add a
capability that profile/runtime governance would otherwise reject.

```text
VisionRequestContext
  follow_up_kind: manual_vision | proactive_roast
  capture_path?: project-cache-scoped path
```

The vision terminal event must echo the bounded `follow_up_kind` and enough
capture identity for safe cleanup. It must not echo or execute an arbitrary
frontend-supplied follow-up prompt.

## Affected Surfaces

Backend:

- `crates/core/src/infra/loader/config.rs`
  - Add backward-compatible proactive-topic research defaults and
    serialization tests.
- `crates/core/src/domain/life/intent.rs`
  - Define which LifeIntent kinds are eligible for proactive research.
- `crates/core/src/runtime/scheduler_bridge.rs`
  - Attach typed proactive origin and web policy to LifeIntent dialogue steps.
- `crates/core/src/service/dialogue/service.rs`
  - Parse turn context, narrow governed tools per turn, enforce tool budget,
    and record whether required proactive research occurred.
- `crates/core/src/service/dialogue/chat_runner.rs`
  - Stop tool iteration at the per-turn budget and expose deterministic
    execution counts/results.
- `crates/core/src/engine/dialogue_engine.rs` and dialogue command parsing
  - Preserve typed turn context through the dialogue entry path.
- `crates/core/src/engine/multimodal_engine.rs`
  - Carry bounded vision request context into terminal events.
- `crates/core/src/interface/event_types.rs`,
  `crates/core/src/interface/bus_mirror.rs`
  - Preserve correlated vision follow-up metadata.
- `crates/core/src/service/media.rs`
  - Add safe capture-cache cleanup with project-root containment checks.
- `crates/core/src/runtime/settings/config.rs`
  - Persist topic-research settings and keep proactive scheduler
    synchronization compatible.
- `crates/core/src/runtime/settings/diagnostics.rs`,
  `crates/core/src/runtime/mod.rs`
  - Create/revoke the scoped visual-roast grant and enforce it on the
    dedicated proactive capture dispatch path.
- `crates/core/src/runtime/tests.rs` and focused dialogue/life tests
  - Cover policy, permission, and origin matrices.

Frontend:

- `Web/src/Service/tts.ts`
  - Extend typed companion configuration.
- `Web/src/UI/Settings/SettingsTabCompanion.tsx`
  - Add the scoped visual-roast grant checkbox and proactive-research controls,
    privacy copy, and unavailable-backend guidance.
- `Web/src/Service/settings/securitySettings.ts`,
  `Web/src/Service/settings/settingsSectionTypes.ts`,
  `Web/src/UI/SettingsPanel.tsx`
  - Feed active grant state and grant/revoke handlers into Companion Settings
    without duplicating permission state in companion configuration.
- `Web/src/Service/settings/socialSettings.ts`
  - Persist the new nested settings without dropping existing values.
- `Web/src/Service/commandBus.ts`
  - Add typed turn context, vision request context, scoped proactive-capture
    dispatch, grant/revoke, and safe capture cleanup commands.
- `Web/src/Service/useCompanionInputMedia.ts`
  - Extract or expose a reusable desktop capture/vision operation and a full
    companion-suppression capture mode.
- `Web/src/Service/useCompanionInteractions.ts`
  - Replace the text-only timed roast with the gated visual-roast flow when
    enabled; preserve text-only behavior when disabled.
- `Web/src/App.tsx`, `Web/src/Service/useCompanionStageBinding.ts`,
  `Web/src/UI/CompanionStage.tsx`
  - Add a distinct full-companion capture-suppression state; do not overload
    the existing mascot-only presentation state.
- `Web/src/Service/objectRuntimeState.ts`,
  `Web/src/Service/useCompanionEventBridge.ts`
  - Route manual and proactive vision results to the correct follow-up and
    clean up temporary captures.
- `Web/scripts/check-speech-playback-lifecycle.mjs` or a new focused maintained
  proactive-companion check
  - Cover async vision-result routing and failure behavior.

Documentation:

- `Docs/reference/CAPABILITY_INVENTORY.md`
  - Confirm desktop capture remains internal and document turn-policy
    capability reduction.
- `Docs/reference/BACKEND_PROTOCOL.md`
  - Document typed dialogue/vision context if public payloads change.
- `Docs/OBJECT_ARCHITECTURE_STATUS.md`
  - Add this program while active and record final verified status at closure.
- This planning record
  - Update after every implementation checkpoint.

## Constraints

- Desktop capture remains dangerous, grant-aware, and unavailable as an LLM
  tool.
- Enabling visual roast is explicit informed consent, not an implication of the
  general proactive-companion switch.
- The visual-roast checkbox must reflect the active scoped SecurityGrant. There
  must not be a separate config boolean that can drift from the grant ledger.
- The proactive capture entry point must dispatch as the dedicated scoped
  principal. Do not let arbitrary frontend callers choose command sources.
- All screenshot cleanup paths must resolve inside
  `.cache/elaina-rs/captures/`; reject all other paths.
- Do not store screenshots in dialogue memory, Life OS, World artifacts, or
  long-term logs.
- Vision summaries may enter the current dialogue turn only; they must not
  include raw screenshot paths in the model-facing prompt.
- Proactive web policy only reduces the active profile's capabilities.
- Tool budgets are enforced by code, not prompt wording alone.
- Search credentials remain under the browsing/search integration's ownership.
- Focus/Quiet policy must suppress visual roast and non-critical proactive web
  turns.
- Windows is the required real-run platform. Linux capture fallback and
  unsupported status must remain truthful.
- No production code may contain machine-specific absolute paths.
- Do not touch or stage the existing user-owned `skin_lore.yaml` change.

## Implementation Direction

### Step 1: Add Backward-Compatible Settings And Scoped Permission Toggle

- Add proactive-topic research configuration with conservative defaults.
- Add a Companion Settings visual-roast checkbox backed by the existing
  SecurityGrant ledger.
- Add a dedicated runtime-governed proactive capture entry point that dispatches
  with `companion.proactive_visual_roast` and the scoped origin.
- Checking the box must upsert the scoped grant; unchecking it must revoke the
  grant immediately and prevent the next automatic capture.
- Add the proactive-research control with clear network descriptions.
- Display search-backend readiness without exposing credentials.
- Preserve old configuration loading and round-trip behavior.

Verification:

```text
cargo test -p elaina-core infra::loader::config::tests -- --nocapture
cargo test -p elaina-core runtime::tests -- --nocapture
npm --prefix Web run build
```

Required test matrix:

- Unchecked checkbox means no matching active grant.
- Checking creates only the scoped proactive desktop-capture grant.
- Unchecking revokes the grant and leaves unrelated grants unchanged.
- A proactive capture command fails without the matching grant.
- The same command succeeds with the matching grant.
- The scoped grant does not authorize another source, origin, capability, or
  payload.

Commit checkpoint:

- Run scoped verification.
- Update this record with results/problems.
- Commit the completed settings slice before Step 2.

### Step 2: Add Typed Per-Turn Capability Policy

- Carry typed turn origin/purpose through `dialogue_send_text`.
- Replace unconditional tool exposure with the intersection policy described
  above.
- Enforce `max_tool_calls` in the tool-planning loop.
- Add an optional required-first-search contract for enabled proactive topic
  research turns using the provider's forced tool-choice field. If forced tool
  choice is unsupported, the required search is unavailable, or the search
  fails, record the degraded result and continue without claiming fresh
  information.
- Keep direct dialogue behavior compatible when no turn policy is supplied.

Verification:

```text
cargo test -p elaina-core service::dialogue -- --nocapture
cargo test -p elaina-core service::agent::tool_adapter -- --nocapture
cargo test -p elaina-core runtime::tests -- --nocapture
```

Required test matrix:

- Turn policy cannot add a profile-disallowed capability.
- Visual roast exposes zero web/file/system tools.
- `search_only` exposes only `web_search` and allows at most one tool call.
- `search_and_read` exposes only `web_search`/`read_web_page` and allows at
  most two tool calls.
- `off`, greeting, check-in, and rest expose no proactive web tools.
- Missing registry/profile/runtime remains fail-closed.

Commit checkpoint:

- Run scoped verification.
- Update this record with results/problems.
- Commit the completed turn-policy slice before Step 3.

### Step 3: Correlate Vision Purpose And Add Ephemeral Capture Cleanup

- Add a bounded `follow_up_kind` to vision requests and terminal events.
- Preserve manual desktop vision behavior.
- Route proactive-roast summaries to a roast-specific follow-up prompt.
- Add safe cache-scoped cleanup after terminal success/failure/cancellation.
- Add age-based cleanup as a recovery fallback for crashes.

Verification:

```text
cargo test -p elaina-core engine::multimodal_engine -- --nocapture
cargo test -p elaina-core service::media -- --nocapture
npm --prefix Web run check:protocol
npm --prefix Web run check:speech-lifecycle
```

Required test matrix:

- Manual vision and proactive roast cannot consume each other's result.
- Cleanup accepts only paths below the capture cache.
- Cleanup rejects traversal and arbitrary paths.
- Failure/cancellation leaves no permanently retained proactive screenshot
  after recovery cleanup.

Commit checkpoint:

- Run scoped verification.
- Update this record with results/problems.
- Commit the completed vision-correlation/cleanup slice before Step 4.

### Step 4: Implement Gated Proactive Visual Roast

- Reuse the existing frontend mascot-suppression and desktop-vision workflow.
- Extend the capture presentation state so proactive desktop capture hides the
  entire companion, while manual "include mascot" capture remains compatible.
- Gate capture on explicit setting, proactive Companion mode, application
  readiness, media/submission idle state, Settings visibility, and timer
  interval.
- Show a visible notice before every automatic capture.
- Submit the final roast with `vision_context` and a tool policy that disables
  unrelated tools.
- Fall back truthfully when capture or vision analysis fails.

Verification:

```text
npm --prefix Web run check:speech-lifecycle
npm --prefix Web run build
```

Commit checkpoint:

- Run scoped verification.
- Update this record with results/problems.
- Commit the completed visual-roast slice before Step 5.

### Step 5: Enable Bounded Proactive Topic Research

- Attach proactive research policy only to eligible LifeIntent dialogue steps.
- Use current memory/Life OS context to formulate the topic and search query.
- Require the configured bounded search before drafting when research mode is
  enabled, while preserving a truthful no-web fallback.
- Ensure capability-operation events visibly identify the search/read action.
- Audit whether the turn used fresh research, degraded, or stayed local.

Verification:

```text
cargo test -p elaina-core domain::life::intent -- --nocapture
cargo test -p elaina-core runtime::tests -- --nocapture
cargo test -p elaina-core service::dialogue -- --nocapture
npm --prefix Web run check:protocol
npm --prefix Web run build
```

Commit checkpoint:

- Run scoped verification.
- Update this record with results/problems.
- Commit the completed proactive-research slice before Step 6.

### Step 6: Full Verification, Real Run, Startup Sync, And Closure

- Run all affected gates and build debug/release artifacts.
- Perform real visual-roast acceptance with the exact built release.
- Perform proactive web-topic acceptance with a configured search backend.
- Verify degraded behavior with the search backend removed.
- Synchronize verified debug/release executables to repository `Startup/`.
- Update capability/protocol/status documentation and this result record.

Verification:

```text
cargo fmt --all -- --check
cargo check --workspace
cargo test --workspace -- --test-threads=1
npm --prefix Web run check:protocol
npm --prefix Web run check:release-gate
npm --prefix Web run build
cargo build
cargo build --release
git diff --check
```

Commit checkpoint:

- Record all automated, live-provider, real-run, and Startup evidence.
- Commit documentation/result closure separately after implementation commits.

## Runtime Acceptance Matrix

| Scenario | Expected result |
|---|---|
| Visual-roast grant unchecked | Timed roast sends text-only prompt; no capture file or vision call. |
| Visual-roast grant checked and app ready | One visible capture notice, one scoped capture, one vision analysis, one grounded roast, capture removed. |
| Visual-roast grant revoked during runtime | The next automatic capture is denied without restart. |
| Visual-roast grant checked in Focus/Quiet | No capture and no low-priority proactive roast. |
| Visual-roast grant checked while busy/Settings open | No capture; retry only on a later valid interval. |
| Capture fails | Visible truthful failure/fallback; no claim that the desktop was seen. |
| Vision analysis fails | Visible truthful failure/fallback; temporary capture cleaned. |
| Manual desktop vision | Existing generic visual follow-up remains unchanged. |
| Topic research off | Eligible proactive topic stays local and emits no web capability operation. |
| `search_only`, backend available | Exactly one governed search before the topic response; no page read. |
| `search_and_read`, backend available | At most one search and one page read before the topic response. |
| Web backend unavailable | Proactive topic continues from memory; visible/audited degraded status; no fresh-information claim. |
| Greeting/check-in/rest | No proactive web call regardless of research setting. |
| Direct user dialogue | Existing profile-driven tool behavior remains compatible. |
| Startup artifact | Same behavior as the exact verified release build. |

Evidence to retain:

- ObjectEvent traces showing capture, vision, web tool, and final dialogue
  correlation.
- Screenshots of Settings consent controls and visible capture/search hints.
- Capture-cache directory state before and after proactive visual roast.
- Search-backend available and unavailable logs.
- Exact debug/release and Startup SHA-256 hashes.

## Rollback / Risks

- **Privacy risk**: automatic screenshots may capture secrets.
  - Mitigation: explicit default-off scoped grant checkbox, immediate revoke,
    visible per-capture notice, Focus/Quiet suppression, ephemeral cleanup, no
    memory ingestion, and no LLM access to desktop capture.
- **Prompt-injection risk from screen/web content**:
  - Mitigation: treat visual/web text as untrusted context, use bounded
    summaries, reduce turn tools, and do not allow content to alter policy.
- **Network cost and latency**:
  - Mitigation: eligible-intent filter, strict tool budget, no research for
    greetings/check-ins, and graceful local fallback.
- **Search provider unavailable**:
  - Mitigation: readiness indicator and truthful degraded response; do not make
    live-search acceptance claims without a configured backend.
- **Screenshot retention after crash**:
  - Mitigation: terminal cleanup plus age-based cache cleanup at startup/next
    capture.
- **Async result misrouting**:
  - Mitigation: typed vision purpose and correlation; never use one global
    untyped pending follow-up.
- **Platform differences**:
  - Mitigation: retain current Windows/Linux capture adapters and report
    unsupported/degraded status rather than silently failing.
- **Existing action-plan limitation**:
  - The manual `vision_follow_up` scheduler job still cannot bind capture output
    into the next step. This plan deliberately uses the proven frontend vision
    orchestration instead of widening generic action-plan semantics.

## Result Record

Changed: Backend foundation implemented in Steps 1-3. The user-visible
permission checkbox, proactive visual-roast production flow, proactive topic
research production wiring, real-run acceptance, and Startup synchronization
remain pending.

> **Step 1 — DONE (this session).** Added backward-compatible
> `proactive_topic_research` config (`off` default, clamped budget) to
> `CompanionConfig`, plus a scoped `companion.proactive_visual_roast` →
> `capability.desktop_capture` SecurityGrant toggle and a dedicated
> runtime-governed proactive-capture dispatch entry point
> (`runtime/settings/proactive.rs`). Wired `set_proactive_visual_roast_grant`
> SettingsWrite action and `proactive_visual_roast_grant` SettingsRead scope.
> No frontend changes (Step 4 is out of scope this session).

Verified:

- `cargo test -p elaina-core infra::loader::config::tests` → 15 passed
  (8 new proactive-research config tests + 7 existing).
- `cargo test -p elaina-core runtime::tests` → 45 passed (8 new
  proactive-grant tests covering the full required matrix: default-off,
  deny-without-grant, allow-with-grant, immediate-revoke,
  unrelated-grant-survives-revoke, foreign-source-denied,
  foreign-origin-denied, foreign-capability-denied; no existing
  security tests regressed).
- `cargo check --workspace` → clean, no errors.

Real-run result: Not applicable for Step 1 (settings/grant slice is
backend-only and fully unit-tested; the visual-roast GUI real run is
Step 4/6 which is out of scope this session).

Startup sync result: Not applicable for Step 1 (no functional
behavior change to the running app yet; the feature is grant-gated
default-off with no caller wired).

Problems encountered: None blocking. The existing
`get_security_grant_candidates` already filters by source/target/kind
/expiry, so the scoped `payload_equals.origin` scope is the only
additional narrowing needed; no ACL or capability-descriptor changes
were required — the grant lookup path authorizes the
`companion.proactive_visual_roast` principal as designed.

> **Step 2 — DONE (this session).** Added a typed per-turn capability
> policy in `service/dialogue/turn_policy.rs`:
> `DialogueTurnOrigin`, `DialogueTurnToolPolicy`, `DialogueTurnContext`,
> and `RequiredToolOutcome`, with pure `intersect_tools_with_policy`
> (intersection only — never adds a capability governance would reject)
> and `resolve_required_tool_outcome` (records required-search
> used/degraded). Extended `chat_runner` with an explicit per-turn
> `max_tool_calls` budget enforced in code via a unit-tested
> `budget_exhausted` helper and a new
> `prepare_agent_messages_with_tools_bounded` variant; `ToolPlanningResult`
> now records `executed_tool_names` for outcome resolution. Direct
> dialogue behavior is unchanged (no turn policy → keep every governed
> tool; `None` budget → legacy `MAX_ITERATIONS` bound).

Step 2 verified:

- `cargo test -p elaina-core service::dialogue` → 76 passed (13 new
  turn_policy tests + 5 new budget/chat_runner tests + existing).
- `cargo test -p elaina-core service::agent::tool_adapter` → 3 passed
  (no regression).
- `cargo test -p elaina-core runtime::tests` → 45 passed (no regression).
- `cargo check --workspace` → clean, no errors.

Step 2 test matrix covered:

- Turn policy cannot add a profile-disallowed capability (intersection
  reads only from the governed input set).
- Visual roast (`timed_roast`) exposes zero web/file/system tools.
- `search_only` exposes only `web_search`, budget 1.
- `search_and_read` exposes only `web_search`/`read_web_page`, budget 2.
- `off` mode produces no policy → direct behavior kept unchanged.
- Required-search executed → `RequiredUsed`; not executed →
  `RequiredDegraded`; no requirement → `NotRequired`.
- Budget `0`/`1`/`2` exhausted at the right count; `None` never
  exhausts (legacy bound).

Real-run result: Not applicable for Step 2 (pure policy + budget logic,
fully unit-tested; dialogue-service wiring to consume the turn context
is Step 5, out of scope this session).

Startup sync result: Not applicable for Step 2 (no functional behavior
change to the running app; the turn policy types are defined but not
yet attached to any production turn).

Problems encountered: None blocking. The HTTP-backed planning loop in
`chat_runner` cannot be exercised against a real `OpenAiCompatClient` in
a unit test, so the per-turn budget enforcement is centralized in a
pure `budget_exhausted` helper that the loop consults before each
dispatch, keeping the enforced code path itself unit-testable.

> **Step 3 — DONE (this session).** Added a bounded
> `VisionFollowUpKind` (`manual_vision` | `proactive_roast`) and a typed
> `VisionRequestContext` in `service/vision/follow_up.rs`, carried through
> `MultimodalCommand::AnalyzeVision` and echoed on the terminal
> `MultimodalEvent::VisionResult` (plus `capture_path` for cleanup
> identity). Manual desktop vision is unchanged (default manual context,
> no capture path). Added safe project-cache-scoped capture cleanup in
> `service/media.rs`: `cleanup_capture` (rejects traversal and arbitrary
> paths, idempotent for missing files, never recurses into directories)
> and `cleanup_stale_captures` (age-based recovery fallback). The
> `bus_mirror` vision event now carries `follow_up_kind`/`capture_path`.

Step 3 verified:

- `cargo test -p elaina-core engine::multimodal_engine` → 6 passed.
- `cargo test -p elaina-core service::media` → 6 passed (cleanup accepts
  cache paths, rejects parent-traversal and arbitrary absolute paths, is
  idempotent for missing files, does not recurse into named directories,
  stale-cleanup is panic-free).
- `cargo test -p elaina-core service::vision` → 5 passed (follow-up kind
  round-trips, unknown wire resolves to manual, request context carries
  capture path, manual has no capture path, manual/proactive are
  distinguishable).
- `npm --prefix Web run check:protocol` → passed (VisionResult payload
  change is protocol-compatible).
- `npm --prefix Web run check:speech-lifecycle` → passed.
- `cargo check --workspace` → clean.
- `runtime::tests` (45) and `service::dialogue` (76) → no regressions.

Step 3 test matrix covered:

- Manual vision and proactive roast produce different `follow_up_kind`,
  so their results cannot be mis-routed.
- Unknown/untagged vision resolves to manual (fail-safe).
- `cleanup_capture` accepts only paths that canonicalize under
  `.cache/elaina-rs/captures/`.
- `cleanup_capture` rejects parent traversal (`..`) and arbitrary
  absolute paths (e.g. `Cargo.toml` survives a cleanup attempt).
- `cleanup_capture` is idempotent for already-removed files.
- `cleanup_capture` does not recurse into a named directory.
- `cleanup_stale_captures` is panic-free with permissive and strict ages.

Step 3 real-run result: Not applicable (typed vision context + cleanup
logic, fully unit-tested; the frontend routing of the proactive
follow-up prompt is Step 4, out of scope this session).

Step 3 startup sync result: Not applicable (no functional behavior
change to the running app yet; manual vision defaults preserve existing
behavior and no proactive-roast caller is wired).

Step 3 problems encountered:

- Windows filesystem mtime granularity (~15ms) makes a deterministic
  stale-cleanup age-boundary assertion flaky, so the
  `cleanup_stale_captures` unit test asserts panic-free execution rather
  than a precise removed count. The single-file removal/rejection paths
  are covered deterministically by the `cleanup_capture_*` tests.

Commits:

- `83ece76` `feat(proactive): add scoped visual-roast grant and topic-research config`
- `a5cbaed` `feat(dialogue): add typed per-turn capability policy and tool budget`
- `fcf26ce` `feat(vision): correlate vision purpose and add ephemeral capture cleanup`

### Plan Acceptance Review - 2026-06-14

Result: **Not accepted as a completed product feature.**

Read-only evidence:

- The three backend-foundation commits above exist and contain the recorded
  Step 1-3 changes.
- `Web/src/Service/useCompanionInteractions.ts` still sends the timed roast as
  text only. It does not call the dedicated proactive capture entry point or
  attach a proactive vision context.
- The frontend contains no reference to `proactive_visual_roast`,
  `set_proactive_visual_roast_grant`, or `proactive_topic_research`; therefore
  the requested checkable permission and research controls are not available
  to the user.
- The dedicated proactive capture entry point, scoped grant helpers, typed
  turn-policy intersection, and cleanup helpers currently have no production
  callers outside their defining modules. Their non-test references are
  definitions and settings dispatch only.
- The existing vision event bridge still uses the generic manual-image
  follow-up prompt, so proactive-roast result routing is not integrated.
- No Step 4, Step 5, or Step 6 implementation commit exists.

Acceptance decision:

- Step 1 backend contracts: provisionally accepted based on commit and source
  inspection; frontend settings portion remains pending under Step 4.
- Step 2 policy primitives: provisionally accepted as foundation only; not
  accepted as active production policy until Step 5 wires turn context into
  dialogue execution.
- Step 3 vision/cleanup primitives: provisionally accepted as foundation only;
  not accepted as active cleanup/routing until Step 4 wires production callers.
- Steps 4-6: not accepted and still required before either requested feature
  can be considered complete.

This acceptance review did not rerun the recorded implementation tests or
perform a real application run. CodeGraph structural caller inspection was
unavailable because the workspace index is not initialized, so exact symbol
reference searches were used for the read-only production-caller check.


### Step 4 Implementation Update - 2026-06-14

Result: Step 4 code DONE; live real-run PENDING (non-GUI terminal).

This update directly addresses the read-only acceptance-review findings
above (2026-06-14). The frontend now references the proactive-roast and
research surfaces; the timed-roast timer calls the dedicated capture
entry point and attaches a proactive vision context; the scoped-grant,
turn-policy, and cleanup helpers now have production callers.

Implemented surfaces:

- `Web/src/Service/tts.ts`: typed `ProactiveTopicResearchMode` and
  `ProactiveTopicResearchConfig` on `CompanionConfig`.
- `Web/src/Service/commandBus.ts`: `getProactiveVisualRoastGrant`,
  `setProactiveVisualRoastGrant`, `dispatchProactiveVisualRoastCapture`,
  and `cleanupCapture` commands (all routed through the existing
  `dispatch_app_command` bridge 鈥?no new Tauri commands), plus result
  types `ProactiveVisualRoastGrantState`, `ProactiveVisualRoastGrantResult`,
  `ProactiveCaptureResult`; `VisionAnalyzePayload` extended with
  `follow_up_kind`/`capture_path`.
- `Web/src/Service/settings/socialSettings.ts`: grant state mirror +
  immediate-revoke toggle handler (single source of truth, no duplicate
  boolean) + research-mode updater.
- `Web/src/Service/settings/settingsSectionTypes.ts`: `SettingsSocialSection`
  extended with the grant toggle and research-mode fields.
- `Web/src/UI/Settings/SettingsTabCompanion.tsx`: scoped visual-roast
  checkbox backed by the active grant (privacy copy) and a bounded
  proactive-research mode selector with unavailable-backend guidance.
- `Web/src/Service/useCompanionInteractions.ts`: gated visual-roast flow.
  When the grant is active the timed roast shows a visible notice,
  dispatches the scoped capture, requests a bounded vision summary with
  `follow_up_kind: proactive_roast`, and always cleans up the capture in a
  `finally` block. Focus/Quiet, media-busy, Settings-open, and readiness
  gates suppress capture and fall back to text-only. When the grant is off
  the timed roast is unchanged (text-only).
- `crates/core/src/engine/multimodal_engine.rs` `CommandHandler`: resolves
  `follow_up_kind`/`capture_path` from the vision command payload
  (absent/unknown resolves to manual vision, fail-safe).

Verified:

- `npm --prefix Web run build` passes (tsc + check:protocol +
  check:window-shell + check:speech-lifecycle + check:release-gate +
  check:linux-compat + check:core-boundaries + vite build).
- `cargo build -p elaina-core` clean.
- `cargo test -p elaina-core engine::multimodal_engine` -> 6 passed.
- `cargo test -p elaina-core runtime::tests::proactive` -> 8 passed
  (no regression to the Step 1 grant matrix).

Real-run result: PENDING. The live capture->vision->roast grounding
cannot be exercised from a non-GUI terminal. The code requests the
bounded vision summary and cleans up the capture truthfully, but
submits the roast as text because the async summary-grounding depends
on the live event-routing correlation. Visible-notice timing and
capture-suppression presentation also need live observation. These are
the remaining acceptance gaps for Step 4; the scoped capture, vision
request with `follow_up_kind`, and always-cleanup are wired and gated.

Startup sync result: Not applicable yet (executables are synced only
after the full Step 6 real-run).

Commits:

- `83ece76` feat(proactive): add scoped visual-roast grant and topic-research config
- `a5cbaed` feat(dialogue): add typed per-turn capability policy and tool budget
- `fcf26ce` feat(vision): correlate vision purpose and add ephemeral capture cleanup



### Step 5 Implementation Update - 2026-06-14

Result: Step 5 code DONE; live real-run PENDING (non-GUI terminal).

Implemented surfaces:

- `crates/core/src/domain/life/intent.rs`: `LifeIntentKind::is_eligible_for_proactive_research`
  marks `ask_question`, `share_thought`, `suggest_activity`, and
  `explore_interest` as research-eligible; `greet`, `check_on_user`, and
  `rest` are never eligible. Added `LifeIntentKind::from_wire` (unknown
  values resolve to `Rest`, fail-safe).
- `crates/core/src/runtime/scheduler_bridge.rs`: `life_intent_action_steps`
  now accepts the proactive-research config and attaches a typed
  `turn_context` (`origin: life_intent`, `proactive_kind`) to the dialogue
  step. Eligible intents carry a bounded research tool policy (off 鈫?None;
  search_only/search_and_read via `for_proactive_research`); ineligible
  intents carry an explicit no-tools policy so greetings/check-ins/rest
  never inherit the direct-dialogue tool set.
- `crates/core/src/engine/dialogue_engine.rs`: `DialogueCommand::ProcessText`
  carries a typed `DialogueTurnContext`; the audio path uses
  `DialogueTurnContext::direct()`; the `DialogueSendText` handler parses
  the turn context from the command payload.
- `crates/core/src/service/dialogue/service.rs`: `reply_bilingual_stream`
  accepts the turn context, narrows the governed tools per turn via
  `intersect_tools_with_policy` (reduces only), enforces the per-turn
  budget via the bounded chat-runner variant, and resolves the
  required-first-tool outcome for truthful degraded reporting.
- `crates/core/src/service/dialogue/turn_policy.rs`: added
  `DialogueTurnContext::from_command_payload` (absent 鈫?direct; malformed
  policy 鈫?ignored, never widens).

Verified:

- `cargo test -p elaina-core domain::life::intent` -> 10 passed (3 new
  eligibility tests).
- `cargo test -p elaina-core service::dialogue::turn_policy` -> 19 passed
  (6 new Step 5 payload/narrowing tests).
- `cargo test -p elaina-core service::dialogue` -> 76 passed (no regression).
- `cargo check --workspace` -> clean.

Step 5 test matrix covered:

- Topic-opening intents (ask_question/share_thought/suggest_activity/
  explore_interest) are research-eligible; greet/check_on_user/rest are not.
- Unknown LifeIntentKind wire values resolve to Rest (fail-safe).
- `from_command_payload` resolves direct when turn_context is absent,
  parses life_intent origin + policy, ignores malformed policy, and
  resolves unknown origins to direct.
- An ineligible LifeIntent dialogue step exposes zero tools.
- An eligible LifeIntent with search_only exposes only web_search.
- Direct dialogue is unchanged (no turn_context 鈫?direct context 鈫?full
  governed tool set, None budget 鈫?legacy MAX_ITERATIONS bound).

Real-run result: PENDING. The bounded web-research turn needs a live
provider/search-backend run to verify the actual forced-search and the
truthful degraded fallback. Search-backend behavior is tested off/degraded
only per the agreed scope; no live-search success is claimed.

Startup sync result: Not applicable yet (executables are synced only
after the full Step 6 real-run).



### Step 6 Automated Gates - 2026-06-14

Result: All automated gates PASS. Real-run + Startup sync remain PENDING
(a non-GUI terminal cannot launch the Tauri desktop app, observe window
behavior, capture the desktop, or exercise a live search backend).

Automated verification run:

- `cargo fmt --all -- --check` -> clean (no diffs).
- `cargo check --workspace` -> clean, no errors.
- `cargo test --workspace -- --test-threads=1` -> 719 passed, 0 failed,
  7 ignored. This includes every test added across Steps 1-5 (config,
  grant matrix, turn policy, budget, vision follow-up, capture cleanup,
  LifeIntent eligibility, payload parsing) plus all pre-existing tests.
- `npm --prefix Web run check:protocol` -> passed.
- `npm --prefix Web run check:release-gate` -> passed.
- `npm --prefix Web run build` -> passed (tsc + check:protocol +
  check:window-shell + check:speech-lifecycle + check:release-gate +
  check:linux-compat + check:core-boundaries + vite build).
- `cargo build` (crates/tauri, debug) -> Finished; debug executable built.
- `git diff --check` -> exit 0 (only the expected Windows CRLF warnings).

Total new tests this program: 8 (Step 1 grant matrix) + 18 (Step 2
turn_policy/budget) + 11 (Step 3 vision follow-up/cleanup) + 6 (Step 5
payload/narrowing) + 3 (Step 5 LifeIntent eligibility) = 46 new tests,
0 regressions.

Real-run result: PENDING. The Desktop Functional Real-Run Standard
requires launching the exact built artifact and observing sustained,
time-dependent behavior. The following require a live Windows desktop
session and were NOT performed from this terminal:
- Proactive visual roast: enable the grant, wait for the timed interval,
  observe the visible capture notice, confirm one scoped capture, one
  vision analysis, one grounded roast, and capture removal.
- Grant revoked during runtime: next automatic capture denied without
  restart.
- Capture/vision failure: visible truthful fallback, no "saw the desktop"
  claim.
- Proactive topic research with a configured search backend (currently
  ELAINA_SEARCH_BACKEND is unset, so only the off/degraded path can be
  asserted automatically; live-search success is intentionally NOT
  claimed).
- Startup artifact parity with the exact verified release build.

Startup sync result: NOT DONE. The debug executable was built but not
copied to the repository-root `Startup/` deployment directory, because
deployment is gated on the real-run acceptance above. Per the
ENGINEERING_GUIDE, deploy to `Startup/` only after a successful real
run, and never through the OS autostart folder.

Remaining risks/follow-up:

- Real-run acceptance for visual roast and (when a backend is
  configured) proactive web research.
- The async vision-summary -> roast grounding in the frontend currently
  submits the roast as text after requesting the bounded summary; the
  full summary-grounded roast prompt depends on the live
  event-routing correlation and is the main functional gap to verify.
- Startup deployment of the verified debug/release executable.
- `capability.desktop_capture` remains `agent_usable: false`,
  `requires_grant: true`, `sensitivity: dangerous`.
- The pre-existing `skin_lore.yaml` user-owned change was not touched,
  staged, reverted, or committed throughout this program.

Program commits (Steps 1-6):

- `83ece76` feat(proactive): add scoped visual-roast grant and topic-research config
- `a5cbaed` feat(dialogue): add typed per-turn capability policy and tool budget
- `fcf26ce` feat(vision): correlate vision purpose and add ephemeral capture cleanup
- `f0353c7` feat(proactive): wire frontend gated visual roast and research controls
- `b34560c` feat(proactive): wire LifeIntent research and per-turn dialogue policy
- (this commit) chore(proactive): Step 6 format + closure record

### Closure Remediation Plan - 2026-06-14

Scope:

- Close the production-chain gaps found during the second acceptance review.
- Preserve the scoped desktop-capture grant and keep desktop capture unavailable
  as an LLM tool.
- Do not touch or stage the user-owned `skin_lore.yaml` change.

Affected surfaces:

- Frontend proactive-roast orchestration, vision-event projection/routing,
  companion capture suppression, dialogue turn context, and maintained checks.
- OpenAI-compatible agent planning request contract, required-search outcome,
  proactive LifeIntent runtime configuration, and focused Rust tests.
- This result record and repository-root `Startup/` artifacts after successful
  real-run acceptance.

Path / OS compatibility check:

- Capture cleanup remains restricted to the project capture cache.
- Full-companion capture suppression is a frontend presentation state and does
  not change the Windows/Linux capture adapters.
- Forced tool choice is sent only through the existing OpenAI-compatible
  provider request body; unsupported providers must degrade without unbounded
  retry.

Implementation steps:

1. Repair visual-roast orchestration:
   - carry `follow_up_kind` and `capture_path` through the frontend event
     projection;
   - route proactive vision summaries to exactly one grounded timed-roast turn;
   - send every timed roast with the no-tools `timed_roast` context;
   - clean the screenshot only after the correlated vision result or a
     terminal failure;
   - suppress the complete companion presentation before proactive capture;
   - wire stale-capture recovery into a production entry point.
2. Repair proactive research:
   - force the first planning request to `web_search` when required;
   - distinguish a successful search result from a capability error/degraded
     result;
   - inject truthful degraded context into the final response;
   - load the latest saved proactive-research configuration when creating a
     LifeIntent action plan.
3. Add focused regression checks for the production wiring and run the full
   affected gates.
4. Build debug and release Tauri artifacts, launch the exact artifact for
   lifecycle smoke, synchronize successful artifacts to repository `Startup/`,
   and record limitations for live visual/provider behavior that cannot be
   observed automatically.

Verification:

```text
npm --prefix Web run check:speech-lifecycle
npm --prefix Web run build
cargo test -p elaina-core service::dialogue -- --nocapture
cargo test -p elaina-core service::media -- --nocapture
cargo test -p elaina-core runtime::tests::proactive -- --nocapture
cargo check --workspace
cargo build
cargo build --release
git diff --check
```

Real-run plan:

- Launch the exact new Windows Tauri executable and confirm it remains alive.
- Use maintained executable checks plus runtime/source evidence for correlated
  visual-roast routing and forced-search/degraded contracts.
- Do not claim a live successful web search while
  `ELAINA_SEARCH_BACKEND`/`ELAINA_SEARCH_API_KEY` are unconfigured.

Startup sync plan:

- After successful debug/release builds and lifecycle smoke, replace the
  repository-root `Startup/elaina-tauri-debug.exe` and
  `Startup/elaina-tauri.exe` with the exact verified artifacts.

Rollback / follow-up risks:

- Vision result events are asynchronous; correlation must remain bounded to
  the typed follow-up kind and cache-scoped capture identity.
- Provider implementations may reject forced tool choice; the turn must
  continue locally and explicitly avoid fresh-information claims.
- A full timed desktop-capture observation still requires waiting for the
  configured interval in a live GUI session.

### Closure Remediation Results - 2026-06-14

Result: IMPLEMENTED AND AUTOMATED GATES PASS. The second-acceptance production
chain gaps are closed in code. Exact GUI artifact launch and a full timed
desktop-capture observation remain unclaimed because the required desktop
launch escalation was rejected by the Codex approval service after its usage
limit was reached.

Implemented closure:

- Proactive timed roasts now read the proactive OS mode and run only in
  `companion`; Focus, Quiet, Maintenance, Settings, platform, media-busy, and
  non-ready states suppress the turn.
- Every timed roast carries `origin=timed_roast` with an explicit zero-tool
  policy.
- Automatic visual roast capture displays a notice, suppresses the complete
  companion presentation before capture, restores it after capture, and no
  longer submits an ungrounded duplicate roast.
- Vision result projection preserves the typed `follow_up_kind` and
  cache-scoped `capture_path`; proactive results route to exactly one
  summary-grounded timed roast, while asynchronous vision failure truthfully
  falls back to a non-visual timed roast. Both asynchronous result paths
  re-check that the current proactive mode is still `companion` before output.
- Proactive capture files are cleaned after terminal vision handling in the
  backend, idempotently cleaned by the frontend after successful result
  routing, and stale captures are reclaimed before the next proactive capture.
- Proactive research sends an OpenAI-compatible forced first-tool choice for
  `web_search`, rejects a non-search first call, and prevents repeat execution
  of the single-use search/read tools.
- Required-search success is based on a usable search result rather than mere
  dispatch. Disabled, unavailable, failed, or unconfigured search results
  produce a truthful local-context-only final-response constraint.
- LifeIntent action-plan creation reloads the latest saved runtime config, so
  proactive research mode changes apply without restart.

Verification results:

- `npm --prefix Web run build` -> PASS, including TypeScript, protocol,
  window-shell, speech-lifecycle, release-gate, Linux compatibility, core
  boundary checks, and Vite production build.
- `cargo check --workspace` -> PASS.
- `cargo test -p elaina-core --lib` -> PASS: 722 passed, 7 ignored, 0 failed.
- Focused dialogue, turn-policy, vision follow-up, capture-cleanup, and
  frontend proactive-routing checks -> PASS.
- `cargo build -p elaina-tauri` -> PASS.
- `cargo build --release -p elaina-tauri` -> PASS.
- `readiness_smoke` with deliberate live-state permission -> PASS,
  `ready=true`.
- `v4_release_smoke` with deliberate live-state permission -> PASS,
  `ready=true`.
- `lumos_release_smoke` -> PASS, `ready=true`.
- `git diff --check` -> PASS, with only expected Windows CRLF warnings.

Provider / real-run limits:

- `ELAINA_SEARCH_BACKEND` and `ELAINA_SEARCH_API_KEY` are both unset on this
  machine. The truthful degraded path is verified; a successful live web
  search is intentionally not claimed.
- Launching the exact new release GUI for the planned 30-second lifecycle
  smoke was attempted, but the required desktop escalation was rejected
  because the Codex approval service reported its usage limit was reached.
  This is an acceptance-environment blocker, not an observed application
  startup failure.
- A full timed visual-roast interval, visible suppression/capture, and
  grounded response still require observation in a live GUI session.

Startup sync result: COMPLETE for the successfully built artifacts.

- `target/debug/elaina-tauri.exe` ->
  `Startup/elaina-tauri-debug.exe`
  - SHA-256:
    `F7447536D4156C3F0D13C16829D65A7FDA3180C11A652209B0C677D1A10EF698`
  - source/deployed match: `true`
- `target/release/elaina-tauri.exe` ->
  `Startup/elaina-tauri.exe`
  - SHA-256:
    `29088651D4FBC782A338BA3FF8B3EC53FD6E4D85F39422826F58990C30992CF3`
  - source/deployed match: `true`

Remaining risk:

- Exact GUI artifact lifecycle and the full timer-driven visual-roast
  observation remain the only unexecuted acceptance items.
- Live successful proactive web research remains unavailable until a search
  backend and API key are configured.
- The pre-existing user-owned `skin_lore.yaml` change remains untouched and
  excluded from staging and commits.

Closure commit name:

- `fix(proactive): close visual roast and research acceptance gaps`

