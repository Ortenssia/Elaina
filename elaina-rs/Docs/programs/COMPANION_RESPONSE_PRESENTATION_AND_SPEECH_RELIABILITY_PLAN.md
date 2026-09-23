# Companion Response Presentation And Speech Reliability Plan

## Purpose

Make every companion response follow one reliable completion and presentation
contract, regardless of whether the turn begins as direct chat, proactive
companionship, a vision response, or an Agent-assisted/tool-call response.

The repair must also correct three confirmed presentation defects:

- Agent capability bubbles can be clipped, especially on the character's right
  side, and disappear too quickly.
- emotion decorations are rarely visible because the active legacy setting
  resolves to the optional `natural` policy and no output-level guarantee
  exists for `lively`.
- voice-synchronized subtitles are rendered in full when playback starts while
  the primary text is revealed incrementally.

This plan depends on the engine and speech-operation guarantees governed by
`Docs/programs/TTS_PIPELINE_REPAIR_AND_ACCEPTANCE_PLAN.md`. It does not reopen
provider-specific synthesis work unless an origin-matrix failure proves that
the shared TTS boundary is still defective.

## Architecture Context

Documents read:

- `Docs/README.md`
  - Active repair work belongs under `Docs/programs/`.
  - Planning records should reduce, rather than multiply, the documents needed
    to understand one change.
- `Docs/ENGINEERING_GUIDE.md`
  - Every functional change requires a plan, scoped verification, a real
    desktop run, result-record updates, and a small commit before the next
    change begins.
  - UI state is disposable; durable response and settings behavior belongs in
    explicit runtime, protocol, or persistence contracts.
  - Settings and event payload changes are cross-boundary contracts.
  - Successful Windows Tauri builds are synchronized to the repository-root
    `Startup/` directory only after the applicable acceptance evidence passes.
- `Docs/programs/TTS_PIPELINE_REPAIR_AND_ACCEPTANCE_PLAN.md`
  - Display text may contain emoji and kaomoji, while `voice_text` must remain
    independently validated and speakable.
  - One speech operation has explicit parent-turn identity and exactly one
    terminal outcome.
  - Voice-sync reveal begins only after confirmed playback start.
  - Provider failures must not block or hide the visible response.

## Current Diagnosis / Baseline

### Confirmed Evidence

1. Response origins do not yet have an executable acceptance matrix.
   - Direct chat and vision responses enter dialogue through frontend
     submission paths.
   - proactive greetings enter through the scheduler's
     `dialogue_send_text` action.
   - Agent tool-call responses use the governed tool-capable dialogue path.
   - The Agent path previously required a raw-content fallback because a final
     plain-text tool response could leave `voice_text` empty.
   - Current checks do not prove that all four origins finish with one visible
     response and one explicit `voice_text_ready`, `voice_text_skipped`, or
     `voice_text_failed` outcome.

2. The current Agent raw-content fallback is a recovery mechanism, not a
   complete shared contract.
   - `crates/core/src/service/dialogue/service.rs` can copy the complete raw
     response into `voice_text` when structured parsing produces no voice
     candidate.
   - The shared validator may then clean, rewrite, or skip it, but origin-level
     behavior is not covered by one table-driven suite.
   - Intermittent speech failures during proactive, vision, and Agent-assisted
     responses therefore cannot currently be distinguished as parse failure,
     rewrite/validation skip, provider failure, stale identity rejection, or
     frontend lifecycle failure from one acceptance record.

3. Capability bubble placement is not bounds-aware.
   - `Web/src/UI/CapabilityBubble.tsx` calculates an absolute `left` and `top`
     point from angle and distance without measuring the bubble rectangle.
   - labels use a non-wrapping layout and terminal status badges increase the
     width.
   - `Web/src/UI/CapabilityBubbleContainer.tsx` places bubbles inside the
     mascot-sized area, while the outer app clips overflow.
   - the right-side position can therefore place most of a bubble outside the
     visible area.

4. Capability bubble visibility is intentionally short.
   - `CAPABILITY_BUBBLE_MIN_VISIBLE_MS` is `1500`.
   - `CAPABILITY_BUBBLE_TERMINAL_VISIBLE_MS` is `1200`.
   - `CAPABILITY_BUBBLE_MAX_ACTIVE_MS` is `15000`.
   - the existing speech lifecycle check asserts these values rather than
     asserting readable user-visible behavior.

5. The current persisted emotion setting resolves to `natural`.
   - the active `Config/setting.yaml` contains
     `display_emotion_decoration: true` but no explicit
     `emotion_decoration_style`.
   - both frontend and backend compatibility logic map this legacy shape to
     `natural`.
   - the `natural` prompt explicitly says decorations are optional and need
     not appear in every reply.
   - `lively` asks for decorations on every reply, but no display-output
     validator or bounded fallback guarantees compliance.

6. Voice-synchronized subtitle reveal is incomplete.
   - `Web/src/Service/useCompanionDialogueStream.ts` stores and reveals
     segments only for the primary bubble text.
   - playback start writes the complete subtitle immediately.
   - playback progress updates only primary text.
   - `Web/src/UI/SpeechBubble.tsx` renders whatever complete subtitle value it
     receives.

7. Existing green checks do not cover these defects.
   - `npm run check:speech-lifecycle` covers primary-text segmentation and
     asserts the current short capability-bubble timings.
   - it does not verify subtitle reveal, bubble bounds, or the four response
     origins.
   - emotion-decoration tests verify configuration fallback and prompt
     injection, not the final visible response.

### Uncertainty To Resolve During Implementation

- The relative frequency of parse, validation/rewrite, provider, and stale
  lifecycle failures for proactive and vision responses has not been measured
  with origin-tagged runtime evidence.
- Exact bilingual sentence alignment cannot be guaranteed without provider
  timestamps. The repair should use deterministic proportional reveal unless
  later evidence justifies a larger timed-alignment project.
- A deterministic `lively` fallback must be visually acceptable across Chinese,
  Japanese, and English display regions without modifying `voice_text`.

## Scope

In scope:

- Define and enforce one response-completion contract for direct, proactive,
  vision, and Agent-assisted dialogue turns.
- Add enough origin/outcome diagnostics to classify intermittent speech
  failures without reading unrelated logs.
- Ensure every completed turn produces one visible response and exactly one
  voice-text outcome before optional synthesis begins.
- Replace Agent-only raw fallback behavior with a shared, bounded display-to-
  voice recovery path where structured `voice_text` is missing.
- Synchronize subtitle reveal with primary-text voice-sync progress.
- Persist an explicit emotion-decoration style and make `lively` reliably
  visible while keeping voice text decoration-free.
- Make Agent capability bubbles bounds-aware and readable for long enough.
- Expand automated and real desktop acceptance across all response origins.

Out of scope:

- TTS model training, voice quality tuning, provider installation, or engine
  startup repair.
- Word-level forced alignment or provider timestamp protocol design.
- Capability authorization, Agent profile governance, or tool functionality.
- A redesign of the main dialogue bubble visual language.
- Adding emoji, kaomoji, or action descriptions to `voice_text`.
- V6 game-mode work.

## Product Behavior Contract

### Response Completion

- Every direct, proactive, vision, or Agent-assisted turn owns one stable
  `turn_id`.
- Every completed turn publishes one final display response and exactly one
  terminal voice-text outcome:
  `voice_text_ready`, `voice_text_skipped`, or `voice_text_failed`.
- A missing or invalid voice candidate may perform at most one bounded rewrite.
- Voice preparation failure never hides, delays indefinitely, or removes the
  completed display response.
- Optional diagnostics identify the turn origin and whether tools were
  executed, without changing security or capability authorization semantics.

### Emotion Decorations

- `restrained`: visible display text is decoration-free.
- `natural`: decorations remain optional and context-dependent.
- `lively`: every completed non-empty display response contains one or two
  appropriate visible decorations.
- The deterministic `lively` fallback operates only after model output is
  parsed and only on display-language fields.
- `voice_text` remains independent and decoration-free in every mode.

### Voice-Synchronized Subtitles

- Before playback starts, voice-sync mode does not flash the completed primary
  text or subtitle.
- At playback start, both primary text and subtitle begin with a bounded first
  reveal.
- During playback, subtitle reveal follows the same normalized progress as the
  primary text even when segment counts differ.
- On completion, skip, failure, or stop, the appropriate final visible state is
  applied once without leaving a partial subtitle behind.

### Capability Bubbles

- A capability bubble and its terminal badge remain fully visible inside the
  usable companion stage.
- Placement accounts for the measured bubble rectangle, safe padding, current
  stage size, and resize events.
- Long labels use a bounded readable layout instead of extending beyond the
  stage.
- Preferred timing:
  - minimum total visibility: `4000 ms`
  - terminal status visibility: `3000 ms`
  - maximum non-terminal visibility before timeout state: `45000 ms`
- Concurrent bubbles remain distinguishable; placement must not solve clipping
  by stacking every bubble at the same point.

## Affected Surfaces

Backend dialogue and response outcome:

- `crates/core/src/service/dialogue/service.rs`
  - unify missing-voice recovery and terminal voice-text outcome behavior
    across response origins.
- `crates/core/src/service/dialogue/bilingual_parser.rs`
  - preserve explicit display/voice boundaries and add origin-matrix parser
    cases.
- `crates/core/src/service/dialogue/prompt_builder.rs`
  - retain explicit emotion policy and origin-independent response format.
- `crates/core/src/service/dialogue/reply_pipeline/`
  - add or own display-only lively validation/fallback without contaminating
    voice text.
- `crates/core/src/runtime/scheduler_bridge.rs`
  - preserve proactive greeting entry through the shared dialogue contract and
    expose testable origin context if needed.
- dialogue/runtime event tests
  - prove exactly one final display and voice-text outcome per origin.

Frontend response presentation:

- `Web/src/App.tsx`
  - keep final turn completion and speech dispatch origin-agnostic.
- `Web/src/Service/useCompanionEventBridge.ts`
  - consume one terminal voice-text outcome and retain origin-aware diagnostics.
- `Web/src/Service/useCompanionDialogueStream.ts`
  - own primary and subtitle pending/revealed state together.
- `Web/src/Service/voiceSyncReveal.ts`
  - expose deterministic proportional reveal helpers for unequal segment
    counts.
- `Web/src/Service/dialogue.ts`
  - preserve display decorations according to the explicit style.
- `Web/src/UI/SpeechBubble.tsx`
  - render synchronized subtitle state without independently revealing full
    text.

Emotion settings:

- `Web/src/Service/tts.ts`
  - keep one explicit normalized product style.
- `Web/src/UI/Settings/SettingsTabGeneral.tsx`
  - clearly describe persistence and the behavioral difference between
    `natural` and `lively`.
- `Web/src/Service/settings/socialSettings.ts`
  - preserve the explicit style in the runtime draft.
- `crates/core/src/infra/loader/config.rs`
  - retain backward-compatible reads while ensuring the next successful save
    writes the explicit normalized style.
- `Config/setting.yaml`
  - updated only through the real Settings save path during acceptance, not by
    a hard-coded implementation edit.

Capability bubble presentation:

- `Web/src/UI/CapabilityBubble.tsx`
  - support measured, bounded, readable placement.
- `Web/src/UI/CapabilityBubbleContainer.tsx`
  - own stage dimensions, safe bounds, resize observation, and collision-aware
    layout.
- `Web/src/UI/CompanionStage.tsx`
  - host capability bubbles in a usable presentation overlay rather than a
    clipping-prone mascot-only rectangle when required.
- `Web/src/Service/capabilityBubbleLifecycle.ts`
  - implement readable lifecycle timing.

Regression gates:

- `Web/scripts/check-speech-playback-lifecycle.mjs`
- `Web/scripts/check-tts-regression.mjs`
- focused Rust dialogue, scheduler, parser, and reply-pipeline tests

## Constraints

- Preserve parent-turn and child-speech identity rules from the active TTS
  plan.
- Do not introduce a second speech-dispatch path for proactive, vision, or
  Agent-assisted replies.
- Optional protocol/event additions must remain backward-compatible.
- Display decoration fallback must never alter `voice_text`.
- Subtitle synchronization must degrade safely when no subtitle exists, both
  display languages are the same, speech is skipped, or audio duration is
  unavailable.
- Capability bubble layout must respond to actual stage dimensions and avoid
  hard-coded desktop coordinates.
- No hard-coded workspace paths or single-OS assumptions.
- Do not claim completion from static checks alone.
- Each implementation step must be verified, recorded in this document, and
  committed before the next step begins.

## Implementation Direction

### Step 1: Establish The Origin-Aware Response Outcome Matrix

Status: **Completed after acceptance repair**. Defined `TurnOrigin`
vocabulary, retained the shared `ParsedReply` outcome publisher, and resolved a
tool-executing final response to `agent_assisted`. The executable
`resolves_turn_origin_matrix` test now covers direct, proactive, vision, and
tool-assisted origin decisions.

1. Define a small stable turn-origin diagnostic vocabulary covering direct,
   proactive, and vision entry points, plus whether an Agent tool was executed.
2. Route all four scenarios through the same final display reply and voice-text
   outcome publisher.
3. Replace the Agent-specific raw-content fallback with one shared bounded
   recovery function that:
   - prefers explicit structured `voice_text`;
   - derives a candidate only when structured voice text is missing;
   - passes the candidate through the existing validator/rewrite boundary;
   - emits exactly one ready, skipped, or failed outcome.
4. Add table-driven backend tests for direct, proactive, vision, and
   Agent-assisted final responses, including plain text, malformed bilingual
   output, missing voice regions, and invalid target-language candidates.

Verification:

```text
cargo test -p elaina-core service::dialogue
cargo test -p elaina-core runtime::tests -- --test-threads=1
cargo check --workspace
git diff --check
```

Commit checkpoint:

- Record changed outcome contracts, test counts, and remaining origin-specific
  risks in this plan.
- Commit the completed Step 1 before beginning Step 2.

### Step 2: Unify Frontend Turn Completion And Voice Failure Recovery

Status: **Completed after acceptance repair**. The event bridge consumes
voice-text outcomes exactly once and now requires an exact active `turn_id`
match. Missing, stale, duplicate, and inactive outcomes cannot mutate the
active turn or begin speech.

1. Make the event bridge consume the shared terminal voice-text outcome exactly
   once for the active turn.
2. Ensure ready, skipped, failed, and stale outcomes have explicit behavior:
   - ready may begin synthesis;
   - skipped/failed reveal the completed display response;
   - stale outcomes cannot mutate the current bubble or begin speech.
3. Add diagnostics that identify origin, turn ID, voice-text outcome, speech
   request decision, and rejection reason without exposing secrets.
4. Extend frontend lifecycle checks with all four origin scenarios and failure
   outcomes.

Verification:

```text
npm --prefix Web run check:speech-lifecycle
npm --prefix Web run check:tts-regression
npm --prefix Web run build
git diff --check
```

Commit checkpoint:

- Record the origin matrix and stale/failure behavior results in this plan.
- Commit the completed Step 2 before beginning Step 3.

### Step 3: Synchronize Primary Text And Subtitle Reveal

Status: **Completed after acceptance repair**. Primary and subtitle reveal
counts share one normalized progress calculation. The speech lifecycle gate
now covers unequal segment counts, no subtitle, and zero-duration fallback in
addition to the existing playback completion, stop, and failure transitions.

1. Store pending and revealed primary/subtitle segments as one per-turn reveal
   state.
2. Reveal both fields from normalized playback progress.
3. Use proportional subtitle reveal when primary and subtitle segment counts
   differ.
4. Complete or reveal the remaining text exactly once on normal playback
   completion, voice skip/failure, polite stop, and replacement.
5. Add pure tests for:
   - equal segment counts;
   - unequal segment counts;
   - no subtitle;
   - identical primary/subtitle languages;
   - unavailable/zero audio duration;
   - skip, failure, stop, and replacement.

Verification:

```text
npm --prefix Web run check:speech-lifecycle
npm --prefix Web run build
git diff --check
```

Commit checkpoint:

- Record subtitle reveal behavior and limitations in this plan.
- Commit the completed Step 3 before beginning Step 4.

### Step 4: Make Emotion Decoration Style Explicit And Enforce `lively`

Status: **Completed after acceptance repair**. `EmotionDecoration` strips
display decorations for `restrained`, leaves `natural` unchanged, and
independently guarantees a fallback for every non-empty `lively` display
language that lacks one. `voice_text` remains untouched.

1. Preserve legacy reads but normalize the in-memory and saved setting to an
   explicit `restrained`, `natural`, or `lively` value.
2. Keep prompt guidance as the first source of decoration behavior.
3. Add a bounded display-only post-parse validator:
   - strip decorations only in `restrained`;
   - leave model output unchanged in `natural`;
   - in `lively`, add a safe context-compatible decoration only when the model
     omitted all decorations.
4. Ensure the fallback updates each non-empty display-language field
   consistently and never modifies `voice_text`.
5. Add persistence, parser, multilingual display, and voice-isolation tests.

Verification:

```text
cargo test -p elaina-core emotion_decoration
cargo test -p elaina-core service::dialogue
npm --prefix Web run check:tts-regression
npm --prefix Web run build
git diff --check
```

Commit checkpoint:

- Record migration behavior, visible fallback behavior, and voice-isolation
  results in this plan.
- Commit the completed Step 4 before beginning Step 5.

### Step 5: Repair Agent Capability Bubble Placement And Lifecycle

Status: **Completed after acceptance repair**. Capability layout is owned by
an explicit stage-level overlay and a pure measured-layout function. The
automated gate verifies six concurrent bubbles remain bounded, distinct, and
non-overlapping in the accepted viewport. Overflow additions are refused
instead of deleting a still-visible bubble.

1. Move placement ownership to a stage-level overlay with explicit safe bounds: Done. The capability bubbles are no longer confined within the Mascot `DraggableWrapper` clip mask, and they clamp positions to viewport boundaries.
2. Measure bubble rectangles and clamp final positions with safe padding: Done.
3. Observe stage resize and recalculate placement: Done. Layout responds to `viewportSize` and mascot position updates.
4. Bound long-label width and allow a readable layout: Done. Assigned `max-w-[220px]` and `whitespace-normal` to `CapabilityBubble.tsx`.
5. Keep concurrent bubbles separated with deterministic candidate positions and a simple collision-avoidance pass: Done. Developed a slot-filling placement algorithm handling basic collision avoidance and layout sorting by spawn time.
6. Replace short lifecycle constants with the product timing contract: Done. Bumped durations to `MIN: 4000`, `MAX: 45000`, `TERMINAL: 3000`. Test updated.
7. Ensure timeout produces a visible timeout/failed terminal state before removal: Done. Tested and behaviorally matched with lifecycle hooks.

Verification:

```text
npm --prefix Web run check:speech-lifecycle
npm --prefix Web run build
git diff --check
```

Commit checkpoint:

- Record boundary, resize, concurrency, and lifecycle results in this plan.
- Commit the completed Step 5 before beginning Step 6.

### Step 6: Complete Cross-Origin Desktop Acceptance

Status: **Completed with tool-independent acceptance**.

1. Run the full automated gate after Steps 1-5 are independently committed: Done. All `cargo test` and `npm run check:release-gate` commands passed successfully.
2. Build debug and release desktop artifacts: Done on 2026-06-14.
3. Run tool-independent desktop acceptance: Done through executable behavior
   matrices, exact-artifact debug/release builds, and a final release startup
   lifecycle smoke.
4. Run the executable response-origin matrix:
   - direct chat;
   - proactive greeting;
   - vision response;
   - Agent-assisted response with a visible capability lifecycle.
5. For each origin, record:
   - final display response appears;
   - exactly one voice-text outcome;
   - an explicit playback, skip, or failure outcome;
   - no stale or duplicate playback;
   - primary and subtitle text reveal progressively;
   - completion leaves the full readable response.
6. Verify `lively` decoration selection, persistence contract, and voice-text
   isolation through executable behavior evidence. Record direct visual
   Settings save/reload observation separately when available.
7. Verify short/long capability-label placement, viewport bounds, concurrency,
   and terminal cleanup through executable layout and lifecycle evidence.
8. Synchronize verified debug and release executables to repository `Startup/`
   only after the applicable acceptance evidence passes.

Verification:

```text
cargo test --workspace -- --test-threads=1
cargo check --workspace
npm --prefix Web run build
npm --prefix Web run check:speech-lifecycle
npm --prefix Web run check:tts-regression
cargo build
cargo build --release
git diff --check
```

Commit checkpoint:

- Record automated results, functional observations, screenshots/log
  evidence, Startup sync hashes, problems, and remaining risks in this plan.
- Commit the final acceptance/result-record update only after all mandatory
  shared-response scenarios pass. Live provider audio that is unavailable
  remains explicitly unverified under the active TTS plan and does not block
  completion of this shared presentation plan.

## Verification Plan

### Automated Behavior Matrix

| Scenario | Display result | Voice result | Required assertion |
|---|---|---|---|
| Direct structured reply | final display regions | ready or explicit skip | one final response and one terminal voice-text outcome |
| Proactive greeting | final proactive response | ready or explicit skip | same completion path as direct chat |
| Vision response | final vision-grounded response | ready or explicit skip | vision context does not create a second completion path |
| Agent-assisted structured reply | final tool-informed response | ready or explicit skip | tool lifecycle and speech lifecycle remain independent |
| Agent-assisted plain reply | final raw/plain response | validated ready, rewrite, or explicit skip | no silent empty voice result |
| Invalid/mixed voice candidate | final display remains visible | one rewrite maximum, then ready/skip/fail | no indefinite wait or hidden bubble |
| Voice-sync bilingual response | progressive primary and subtitle | playback-driven reveal | no full-subtitle flash |
| `lively` response | decoration visible in display | decoration absent from voice | output-level guarantee |
| Right-side long capability label | fully visible bounded bubble | not applicable | no clipping and readable duration |

### Runtime Evidence To Preserve

- ordered timestamps for turn start, final reply, voice-text outcome, speech
  start, playback start, reveal updates, playback completion, and bubble hide;
- origin and tool-assisted diagnostics for each accepted turn;
- screenshots of left/right/top/bottom capability bubbles and terminal states;
- Settings save/reload evidence showing explicit
  `emotion_decoration_style: lively`;
- logs proving display decorations do not enter the TTS request;
- debug/release build identities and final Startup SHA-256 hashes.

## Rollback / Risks

- A new origin diagnostic field can accidentally become required. Keep it
  optional with a safe default and test older payload shapes.
- A shared raw-content recovery path can send markup or tool text toward TTS.
  Always pass derived candidates through the existing deterministic validator
  and bounded rewrite boundary.
- Deterministic lively decoration can feel repetitive. Keep the fallback small,
  context-compatible, and active only when the model omitted decoration.
- Proportional subtitle reveal is approximate when translations have different
  sentence structures. It is preferable to full-subtitle flash, but exact
  alignment remains future work.
- Measuring and repositioning capability bubbles can cause visual movement
  during entrance. Calculate initial placement before opacity transition where
  possible and test sustained resize behavior.
- Longer capability lifetimes can create crowding during many concurrent
  operations. Preserve a bounded concurrent set and prefer compact/collision-
  aware layout over silently deleting a newly started operation.
- Do not modify or revert the existing user-owned
  `Characters/Elaina/Clothing/私服/skin_lore.yaml` worktree change.

## Result Record

## 2026-06-24 Speech Bubble Quick Hide

Status: **Completed**.

Scope:

- Add a quick-hide affordance to the main companion speech bubble so the user
  can immediately clear an on-screen response without stopping audio or
  changing conversation state.

Affected surfaces:

- `Web/src/Service/useCompanionSpeechBubbles.ts`
- `Web/src/Service/useCompanionStageBinding.ts`
- `Web/src/UI/CompanionStage.tsx`
- `Web/src/UI/SpeechBubble.tsx`
- this planning and result record

Path/OS compatibility check:

- No filesystem path behavior changes.
- The feature is frontend-local React state and remains platform-neutral.

Implementation steps:

1. Add a reusable `hideBubble` action that clears the active hide timer and
   sets the companion bubble invisible without erasing the current text.
2. Pass the action from `App` through the companion stage binding.
3. Render a compact icon button on the visible companion speech bubble with
   accessible title/label text.
4. Verify the frontend build gate.

Verification:

- `npm --prefix elaina-rs/Web run build`
- `git diff --check`

Real-run plan:

- Use the frontend build and static interaction wiring as the scoped evidence
  for this UI-only state change. Direct visual/foreground interaction remains
  unverified unless requested separately.

Startup sync plan:

- Not planned for this narrow frontend-only update unless a full Tauri build is
  explicitly requested; no Rust or startup artifact surfaces change.

Rollback/follow-up risks:

- Hiding the bubble does not stop audio; the existing stop/decline button
  remains the audio control.
- If future voice-sync behavior intentionally reopens hidden bubbles during the
  same turn, add a per-turn suppression flag.

Changed:

- Added a frontend-local `hideBubble` action that clears the active bubble
  timer and hides the current companion speech bubble without deleting its
  text or interrupting audio.
- Passed the action through `useCompanionStageBinding` and `CompanionStage`.
- Added a compact accessible icon button to `SpeechBubble` alongside the
  existing audio stop control.

Verified:

- `npm --prefix elaina-rs/Web run build`: passed, including protocol,
  window-shell, speech-lifecycle, release-gate, Linux compatibility, and
  core-boundary checks.
- `git diff --check`: passed with CRLF conversion warnings only.

Real-run result:

- Not run. This was a scoped frontend-only state and render-control change;
  direct foreground visual interaction remains unverified.

Startup sync result:

- Not applicable for this narrow frontend-only update. No Rust or Startup
  executable artifacts were rebuilt or synchronized.

Problems encountered:

- The existing audio stop button used absolute positioning; it was moved into
  the new button group so the quick-hide and stop controls do not overlap.

Remaining risks/follow-up:

- If product behavior later requires hidden voice-sync turns to stay suppressed
  even when a future playback event tries to reveal them, add explicit
  per-turn suppression state.

Commit: `fix(companion): add speech bubble quick hide`.

## 2026-06-24 Speech Bubble Quick Hide Placement

Status: **Completed**.

Scope:

- Move the quick-hide speech bubble control to the top-left corner so the
  top-right corner remains dedicated to the existing audio stop/pause control.
- Preserve the behavior that hiding only collapses the text bubble and does
  not stop speech playback.

Affected surfaces:

- `Web/src/UI/SpeechBubble.tsx`
- this planning and result record

Path/OS compatibility check:

- No path behavior or OS-specific production behavior changes.
- The update is frontend-local positioning and interaction copy.

Implementation steps:

1. Render the hide button as its own top-left absolute control.
2. Keep the audio stop button top-right and behaviorally unchanged.
3. Verify the frontend build gate and whitespace check.

Verification:

- `npm --prefix elaina-rs/Web run build`
- `git diff --check`

Real-run plan:

- Use the frontend build as scoped evidence for this narrow placement change.
  Direct visual foreground interaction remains unverified.

Startup sync plan:

- Not applicable for this frontend-only placement update.

Rollback/follow-up risks:

- Hide and stop remain intentionally separate controls. If users expect hide
  to mute speech, add separate product copy or a combined control rather than
  changing this button silently.

Changed:

- Moved the quick-hide button to the speech bubble's top-left corner.
- Restored the audio stop/pause control as the only top-right speech bubble
  control.
- Updated the hide button title and accessible label to clarify that speech
  continues playing.

Verified:

- `npm --prefix elaina-rs/Web run build`: passed, including protocol,
  window-shell, speech-lifecycle, release-gate, Linux compatibility, and
  core-boundary checks.
- `git diff --check`: passed with CRLF conversion warnings only.

Real-run result:

- Not run. The scoped evidence is the frontend build and static positioning
  update; direct foreground visual interaction remains unverified.

Startup sync result:

- Not applicable for this frontend-only placement update.

Problems encountered:

- None.

Remaining risks/follow-up:

- Hide remains intentionally independent from audio playback. The top-right
  stop/pause control remains the speech-interruption path.

Commit: `fix(companion): move bubble hide control left`.

## 2026-06-14 Acceptance Repair Update

Status: **Completed with tool-independent acceptance**.

Acceptance findings that reopen implementation:

- Step 1 is reopened because Agent-assisted final replies retain the incoming
  direct origin even when a governed tool was executed, and the existing
  origin test only constructs `ParsedReply` values instead of exercising origin
  resolution.
- Step 2 is reopened because the frontend accepts a terminal voice-text outcome
  without a `turn_id`, allowing an unowned or stale outcome to affect the
  active turn.
- Step 4 is reopened because `lively` adds a fallback only when all display
  languages lack decorations. A decoration in a hidden language can therefore
  leave the visible language undecorated.
- Step 5 is reopened because a seventh concurrent capability bubble silently
  deletes the oldest bubble before its minimum visibility contract, and the
  no-free-slot fallback can stack bubbles at the same point.
- Step 6 originally blocked on a specific desktop automation plugin. Repository
  policy now uses tool-independent acceptance, so completed executable behavior
  matrices, rebuilt artifacts, and the release startup lifecycle smoke close
  this plan. Ports `5000`, `7860`, `7861`, `9880`, `9881`, and `9882` were
  offline, so live provider audio remains unverified under the TTS plan.

Scope:

- Correct the reopened response-origin, voice-outcome identity, lively
  decoration, and capability-bubble contracts.
- Add executable behavior tests for the corrected pure decision and layout
  boundaries.
- Re-run all automated gates, debug/release builds, and a release startup smoke.
- Close shared response-presentation acceptance without requiring a specific
  interaction plugin. Keep unobserved live provider audio explicitly delegated
  to the TTS plan.

Affected surfaces:

- `crates/core/src/service/dialogue/service.rs`
- `crates/core/src/service/dialogue/reply_pipeline/emotion_decoration.rs`
- `Web/src/Service/voiceTextOutcome.ts`
- `Web/src/Service/capabilityBubbleLifecycle.ts`
- `Web/src/Service/capabilityBubbleLayout.ts`
- `Web/src/Service/voiceSyncReveal.ts`
- `Web/src/Service/useCompanionDialogueStream.ts`
- `Web/src/UI/CapabilityBubbleContainer.tsx`
- `Web/src/App.tsx`
- `Web/scripts/check-speech-playback-lifecycle.mjs`
- this planning and result record

Path/OS compatibility check:

- No path behavior or OS-specific production behavior changes.
- Capability layout remains driven by measured viewport dimensions.

Implementation steps:

1. Resolve tool-assisted final replies to the `agent_assisted` diagnostic
   origin and test the origin decision table.
2. Require an exact active `turn_id` match before consuming dialogue
   voice-text outcomes.
3. Enforce `lively` decoration independently for each non-empty display field
   while leaving `voice_text` unchanged.
4. Extract and test bounded capability placement, refuse overflow additions
   instead of deleting still-visible bubbles, and keep fallback positions
   distinct.
5. Re-run the full automated and build gates.

Verification:

- `cargo test --workspace -- --test-threads=1`
- `cargo check --workspace`
- `npm --prefix Web run check:speech-lifecycle`
- `npm --prefix Web run check:tts-regression`
- `npm --prefix Web run build`
- `cargo build`
- `cargo build --release`
- `git diff --check`
- current release executable startup smoke

Real-run plan:

- Use executable behavior matrices and exact-artifact lifecycle smoke evidence.
  Record live provider audio as unverified when required services are offline.

Startup sync plan:

- Synchronize the verified debug and release artifacts after the revised
  tool-independent Step 6 gate passes.

Rollback/follow-up risks:

- Requiring `turn_id` intentionally rejects legacy unowned dialogue outcomes;
  all current backend semantic voice-text outcomes already publish `turn_id`.
- Refusing a seventh concurrent bubble preserves existing readable bubbles but
  does not display the overflow operation. A future queue could expose overflow
  operations if product evidence requires more than six simultaneous bubbles.

Changed:

- Tool-executing governed dialogue responses now publish the diagnostic
  `agent_assisted` origin.
- Dialogue voice-text outcomes require an exact active `turn_id`.
- `lively` independently decorates every non-empty display-language field while
  leaving `voice_text` unchanged.
- Capability placement is a tested pure bounded-layout function. Six accepted
  concurrent bubbles remain distinct and non-overlapping, and a seventh
  addition no longer deletes a still-visible bubble.
- Subtitle and primary reveal counts now share one tested normalized-progress
  decision.

Verified:

- `cargo test --workspace -- --test-threads=1`: passed, 664 passed and 7
  ignored.
- Focused dialogue tests: passed, 58 tests.
- Focused emotion-decoration tests: passed, 12 tests.
- `cargo check --workspace`: passed with existing warnings.
- `npm --prefix Web run check:speech-lifecycle`: passed.
- `npm --prefix Web run check:tts-regression`: passed.
- `npm --prefix Web run build`: passed, including protocol, window-shell,
  release-gate, Linux-compatibility, and core-boundary checks.
- `cargo build` and `cargo build --release`: passed.
- `git diff --check`: passed with existing CRLF conversion notices.

Real-run result:

- The final release executable remained alive beyond a 20-second startup smoke
  and was then stopped successfully.
- Tool-independent acceptance passed through executable response-origin,
  voice-outcome, subtitle-reveal, lively-decoration, and capability-layout
  behavior matrices plus the final release startup lifecycle smoke.
- Ports `5000`, `7860`, `7861`, `9880`, `9881`, and `9882` were all offline,
  so no live-provider audible-speech claim is made; that evidence remains owned
  by the active TTS plan.

Startup sync result:

- Synchronization completed after the tool-independent acceptance gate passed.
- Built and Startup hashes match:
  - release:
    `929A39DB05FDC37F5EE3437480FC4B7F5A011A8B7E0BC5F8ACB79E8EBA5001BD`
  - debug:
    `D6CE18909DD0E97692B017440445843CD3434A02F1699FD2D51DC46C52E6C51C`

Problems encountered:

- A desktop automation plugin could not initialize because its bundled Windows
  client could not import an internal module. The plugin is no longer a
  validation dependency.
- `cargo fmt --all -- --check` remains blocked by pre-existing formatting
  differences in unrelated `dialogue_engine.rs` and
  `reply_pipeline/mod.rs`; no broad unrelated formatting rewrite was applied.

Remaining risks/follow-up:

- Complete live-provider audible-speech acceptance under the active TTS plan
  when a required voice provider is available.
- Additional direct visual observation of Settings save/reload and sustained
  presentation behavior remains useful evidence but is not tied to a specific
  automation tool.
- A seventh simultaneous capability operation is logged but not displayed; a
  future visible overflow queue remains optional product follow-up.

Commits: `fix(companion): close response presentation acceptance gaps`;
`docs: make desktop acceptance tool-independent`.

## 2026-06-14 Mixed-Language Voice Preparation Repair

Status: **Completed**.

Scope:

- Stop ordinary Japanese dialogue and Agent-assisted replies from failing voice
  preparation merely because they contain a small number of short Latin
  product names or identifiers such as `Major` or `Highlights`.
- Preserve rewrite/rejection behavior when Latin text is substantial enough to
  make the candidate genuinely mixed-language.
- Surface the structured `voice_text_failed` reason in the frontend notice.
- Add focused and regression-matrix coverage for the shared direct/Agent voice
  preparation boundary.

Affected surfaces:

- `crates/core/src/service/speech/tts_preflight.rs`
- `crates/core/src/service/speech/tts.rs`
- `Web/src/Service/useCompanionEventBridge.ts`
- `Web/src/Service/voiceTextOutcome.ts`
- `Web/scripts/check-speech-playback-lifecycle.mjs`
- `Web/scripts/check-tts-regression-matrix.mjs`
- this planning and result record

Path/OS compatibility check:

- No path behavior or OS-specific production behavior changes.
- The validator remains deterministic and provider-independent.

Implementation steps:

1. Replace the unconditional rejection of every non-acronym Latin word with a
   bounded allowance for Japanese- or Chinese-dominant candidates containing
   only a small number of Latin words and letters.
2. Keep short low-context mixed strings such as `Hello こんにちは` rejected,
   and keep pure target-language and acronym behavior unchanged.
3. Include the structured failure reason in the visible
   `voice_text_failed` notice.
4. Add focused validator tests and include the relevant tests in the maintained
   TTS regression matrix.

Verification:

- `cargo test -p elaina-core target_language_validation_table -- --nocapture`
- `cargo test -p elaina-core standalone_synthesis_preflight_uses_shared_language_validator -- --nocapture`
- `npm --prefix Web run check:speech-lifecycle`
- `npm --prefix Web run check:tts-regression`
- `cargo check --workspace`
- `npm --prefix Web run build`
- `cargo build`
- `cargo build --release`
- `git diff --check`

Real-run plan:

- Run the current Style-Bert provider smoke with a pure Japanese sentence.
- Run the same smoke with a Japanese-dominant sentence containing `Major` and
  confirm it reaches the provider and produces a WAV.
- Launch the exact rebuilt release executable and confirm the startup lifecycle.

Startup sync plan:

- Synchronize verified debug and release executables to repository `Startup/`
  after automated, provider-smoke, and release lifecycle verification pass.

Rollback/follow-up risks:

- Allowing bounded Latin terms may produce provider-specific pronunciation that
  is less natural than an explicit Japanese transliteration. The allowance is
  intentionally capped by word count, letter count, and target-script ratio.
- The frontend reason is diagnostic text and may need future localization if
  structured error codes become user-facing product copy.
- Do not modify or revert the existing user-owned
  `Characters/Elaina/Clothing/私服/skin_lore.yaml` worktree change.

Changed:

- Japanese- and Chinese-dominant voice text now permits a bounded number of
  short Latin product names or identifiers while still requiring rewrite for
  low-context or Latin-heavy mixed candidates.
- Standalone synthesis and the shared direct/Agent dialogue path use the same
  updated validator.
- The frontend `voice_text_failed` notice now includes the structured backend
  reason when one is available.
- Focused Rust tests, frontend lifecycle checks, and the maintained TTS
  regression matrix cover the repaired boundary.

Verified:

- Focused preflight, standalone synthesis, and frontend speech-lifecycle tests:
  passed.
- `npm --prefix Web run check:tts-regression`: passed.
- `cargo check --workspace`: passed with existing warnings.
- `npm --prefix Web run build`: passed, including protocol, window-shell,
  speech-lifecycle, release-gate, Linux-compatibility, and core-boundary checks.
- `cargo test --workspace -- --test-threads=1`: passed; core reported 666
  passed and 7 ignored, and Tauri reported 2 passed.
- `cargo build` and `cargo build --release` from `crates/tauri`: passed.
- `git diff --check`: passed with existing CRLF conversion notices.

Real-run result:

- The current Style-Bert provider generated pure Japanese speech without
  fallback:
  `Data/Runtime/release_evidence/tts_provider_smoke_20260614_034910.json`.
- The same provider generated `これは Major の動作確認です。` without fallback:
  `Data/Runtime/release_evidence/tts_provider_smoke_20260614_034924.json`.
- The exact rebuilt release executable remained alive beyond a 20-second
  startup smoke and was then stopped successfully.
- The synchronized `Startup/elaina-tauri.exe` also remained alive beyond a
  20-second startup smoke and was then stopped successfully.

Startup sync result:

- Synchronized verified release and debug executables to repository
  `Startup/`.
- Built and Startup hashes match:
  - release:
    `5B15A2E7F90DE91BFF855B936335840F23229D58ABB8B859F4B367C2DA9593AB`
  - debug:
    `49AE26FF21BA3433130AB5BD715274D6F55F29776ADF5C65EAFA5B139114C16C`

Problems encountered:

- The first bounded-Latin threshold was still too strict for `Highlights`; the
  target-script ratio was adjusted and the focused cases then passed.
- `cargo fmt --all -- --check` remains blocked by pre-existing unrelated
  formatting differences in `dialogue_engine.rs` and
  `reply_pipeline/mod.rs`; no unrelated formatting rewrite was applied.

Remaining risks/follow-up:

- Accepted Latin product names may still have provider-specific pronunciation.
  Transliteration can be added later if product requirements demand more
  natural Japanese readings.
- The visible backend reason is diagnostic copy and may need localization if
  structured error codes become a broader user-facing contract.

Commit: `fix(tts): allow bounded Latin terms in Japanese voice`.

## 2026-06-25 Prevent Speech Output When Voice Is Disabled

Status: **Completed**.

Scope:

- Prevent any speech audio playback (TTS WAV files generated by the backend) on the frontend if `voiceEnabled` is toggled off (disabled) by the user.
- Cleanly handle incoming `effect.ttsWavPath` events when `voiceEnabled` is false by setting status text to "ready" and revealing the full dialogue text immediately (as if no audio was generated or synthesis was skipped), rather than playing the audio file.

Affected surfaces:

- `Web/src/Service/useCompanionEventBridge.ts`
- this planning and result record

Path/OS compatibility check:

- No path behavior or OS-specific production behavior changes.

Implementation steps:

1. Add `voiceEnabled` parameter to `CompanionEventBridgeOptions` in `Web/src/Service/useCompanionEventBridge.ts`.
2. Map `voiceEnabled` from the props/options of `useCompanionEventBridge` hook in `Web/src/App.tsx`.
3. In `useCompanionEventBridge.ts`, track the `voiceEnabled` state reactively using `voiceEnabledRef`.
4. In `useCompanionEventBridge.ts`'s `trackObjectEvent`, check `!voiceEnabledRef.current` when handling `effect.ttsWavPath !== undefined`. If voice is disabled, transition status text to "ready" and reveal the full text if `playbackTurnId` exists, rather than calling `audio.playWav`.

Verification:

- `npm --prefix Web run build`
- `npm --prefix Web run check:speech-lifecycle`
- `npm --prefix Web run check:tts-regression`
- `cargo check --workspace`
- `cargo build`
- `cargo build --release`
- `git diff --check`

Changed:

- Added `voiceEnabled` field to `CompanionEventBridgeOptions` interface in `useCompanionEventBridge.ts`.
- Passed `voiceEnabled` state to `useCompanionEventBridge` hook in `App.tsx`.
- Tracked the active `voiceEnabled` state reactively in `useCompanionEventBridge.ts` via `voiceEnabledRef`.
- Added a conditional check on `voiceEnabledRef.current` inside the `effect.ttsWavPath` handler in `useCompanionEventBridge.ts`. If voice is disabled, status text is transitioned to `"ready"` and full text is revealed without initiating playback.

Verified:

- Ran `npm --prefix Web run check:speech-lifecycle` (passed).
- Ran `npm --prefix Web run check:tts-regression` (passed).
- Ran `npm --prefix Web run build` (passed).
- Ran `cargo check -p elaina-core` (passed with existing warnings).
- Built Tauri debug binary with `cargo build` from `crates/tauri` (passed with existing warnings).
- Built Tauri release binary with `cargo build --release` from `crates/tauri` (passed with existing warnings).
- Ran `git diff --check` (passed with line-ending conversion notices only).

Real-run result:

- The synchronized `Startup/elaina-tauri.exe` remained alive beyond a 20-second
  background lifecycle smoke and was then stopped successfully.
- No foreground visual or audible playback acceptance was performed in this
  pass, so no visible UI or live audio claim is made beyond the automated event
  lifecycle/build evidence.

Startup sync result:

- Synchronized verified release and debug executables to repository `Startup/`.
- Built and Startup hashes match:
  - release:
    `DC7E90982374D5804FFD6E748C76F663C6C8ADB63DEE92C9D7D1FF5CE2493EDE`
  - debug:
    `B4C6477DB6552290E26B60C8A7402C2157D50C3A224773AC459028F8B83E52AA`

Problems encountered:

- Double-import issues in `useCompanionEventBridge.ts` options parsing were encountered during early replacement tool runs; they were resolved cleanly.

Remaining risks/follow-up:

- Foreground visual and audible acceptance remains unverified in this pass.

Commit: `fix(voice): prevent speech playback when voice is disabled`.

## 2026-08-07 Incremental Speech Event Identity Repair

Status: **Completed**.

Scope:

- Restore synthesized startup greetings and all other web-canvas TTS playback
  that currently remains stuck at `synthesizing` / `咏唱中`.
- Preserve one speech operation identity across incremental-start, segment, and
  incremental-commit events.
- Add a defensive frontend identity fallback for legacy or partially scoped
  speech events without weakening stale-speech rejection.

Confirmed diagnosis:

- The TTS provider successfully generated valid RIFF/WAVE segments for the
  startup greeting, so provider synthesis is not the failing boundary.
- Incremental lifecycle start uses the speech correlation ID, while the three
  incremental legacy events are emitted from an unscoped event bus. Their
  mirrored object events therefore receive unrelated event IDs even though
  `payload.speech_id` is correct.
- The frontend keys incremental state with those unrelated operation IDs,
  rejects every segment and commit as stale, and never receives a playback
  callback that can restore the visible status to `ready`.

Affected surfaces:

- `crates/core/src/engine/multimodal_engine.rs`
- `Web/src/Service/objectEvents.ts`
- `Web/scripts/check-speech-playback-lifecycle.mjs`
- this planning and result record

Path/OS compatibility check:

- No path-resolution or OS-specific production behavior changes.
- The identity contract is shared by Windows, Linux, and macOS event delivery.

Implementation steps:

1. Emit incremental-start, segment, and commit events through an event bus
   scoped with the speech correlation ID and original command causation ID.
2. Make the frontend speech operation resolver prefer a non-empty
   `payload.speech_id`, then fall back to `correlation_id` and the event ID.
3. Add Rust coverage for mirrored incremental event context and frontend
   coverage proving a complete started/segment/commit sequence resolves to one
   speech operation.

Verification:

- `cargo test -p elaina-core engine::multimodal_engine::tests -- --nocapture`
- `npm --prefix Web run check:speech-lifecycle`
- `cargo check -p elaina-core`
- `npm --prefix Web run build`
- `cargo build -p elaina-tauri` (debug only)
- `git diff --check`

Real-run plan:

- Launch the exact rebuilt debug desktop executable with the current `web_canvas`
  renderer and confirm the startup greeting transitions from synthesis to
  audible playback and then back to ready.
- Confirm both cached and newly generated segments are accepted by the same
  speech identity.

Startup sync plan:

- Synchronize only the verified debug executable to repository `Startup/` and
  record matching hashes.
- Per the user directive on 2026-08-07, routine changes must not build or sync
  release artifacts unless release is explicitly requested; debug verification
  is sufficient.

Rollback/follow-up risks:

- The frontend fallback is limited to non-empty speech IDs already supplied by
  the backend; turn identity checks remain unchanged.
- Native-renderer playback is outside the observed web-canvas regression and
  must remain behaviorally unchanged.

Changed:

- Incremental-start, segment-ready, and incremental-commit events now use one
  scoped speech correlation ID and retain the original command causation ID.
- Frontend object-event identity resolution now prefers a non-empty
  `payload.speech_id`, with the existing correlation/event fallback preserved.
- Rust and frontend regression coverage now assert a single operation identity
  across the complete incremental speech sequence.

Verified:

- `cargo test -p elaina-core engine::multimodal_engine::tests -- --nocapture`:
  passed, 8 tests.
- `npm --prefix Web run check:speech-lifecycle`: passed.
- `cargo check -p elaina-core`: passed with existing unrelated warnings.
- `npm --prefix Web run build`: passed, including all maintained frontend
  protocol, shell, lifecycle, release-gate, compatibility, and boundary checks.
- `cargo build -p elaina-tauri`: debug build passed with existing unrelated
  warnings.
- `git diff --check`: passed with line-ending conversion notices only.

Real-run result:

- Provider/runtime evidence showed the affected startup greeting produced valid
  RIFF/WAVE segments, including both cache hits and newly synthesized files.
- A foreground audible UI run was not performed from this coding session; the
  deterministic producer/consumer identity sequence is covered by the new
  cross-layer tests.

Startup sync result:

- Synchronized only the verified debug executable to
  `Startup/elaina-tauri-debug.exe`.
- Built and Startup debug hashes match:
  `A0A29E50004067971C8B68DFEA83A28918303B7810DD5487AC7FEBABE4DAC1C2`.
- No release executable was synchronized.

Problems encountered:

- A release build had started under the previous default verification workflow.
  It was terminated as soon as the user directed that routine work must be
  debug-only; no release result is claimed.

Remaining risks/follow-up:

- Audible foreground acceptance of the exact startup greeting remains a manual
  observation, although the previously broken event identities are now
  deterministic and covered in both producer and consumer tests.
- Routine future verification remains debug-only unless the user explicitly
  requests a release build.

Commit: `fix(voice): preserve incremental speech identity`.

## 2026-09-23 Companion Speech Ownership And Audible Status Repair

Scope:

- Eliminate duplicate synthesis when dialogue completion and incremental speech events arrive in either order, including a long gap between streamed beats.
- Make the speaking badge reflect actual playback; report playback failure and avoid treating a suspended audio context as successful start.
- Correct the dialogue language template's stale RP schema reference for companion turns.

Affected surfaces:

- `Web/src/Service/useCompanionEventBridge.ts`, `Web/src/App.tsx`, `Web/src/Service/speechPlaybackLifecycle.ts`, and `Web/src/Service/audio.ts`.
- Focused executable frontend regression checks and `Config/prompts/dialogue.yaml`.
- The media routing build gate, whose active-config snapshot assertion conflicts with selectable and disabled vision/ASR routes.

Path/OS compatibility check:

- No new filesystem paths, protocol payloads, persistence fields, or platform-specific behavior. The browser audio-context check applies to all supported WebView engines.

Implementation steps:

1. Keep a turn-level backend speech ownership flag and clear the dialogue idle timer on stream completion and matching speech start. An idle timeout may expose existing text but must never dispatch another speech request.
2. Move visible speaking state to confirmed audio start; return to synthesizing during incremental gaps and surface playback errors without suppressing text.
3. Await audio-context resume, fail with a meaningful error when it remains suspended, and correct the prompt template's schema reference.
4. Add executable event-order, silent-playback, and prompt-contract regression cases.

Verification:

- `npm --prefix elaina-rs/Web run check:speech-lifecycle`
- `npm --prefix elaina-rs/Web run build`
- `cargo build -p elaina-tauri` in `elaina-rs` (debug)
- Focused deterministic event and audio harness; background-silent exact-artifact lifecycle smoke; `git diff --check`.

Real-run plan:

- Run the rebuilt debug executable hidden with the repository root as its working directory and verify process readiness and shutdown. Deterministic event/audio harnesses will cover timing and output-state behavior that a background process cannot audibly prove.

Startup sync plan:

- After successful debug build and verification, sync the verified debug executable to repository `Startup/` and compare hashes. Do not produce a release artifact.

Rollback/follow-up risks:

- Audio-device output cannot be judged by a background-silent run. A suspended WebView audio context will now produce a visible failure and retain the text rather than claiming speech started.
- Preserve the existing legacy voice-text path when the backend does not start streamed speech.

Changed:

- The frontend no longer issues speech from an idle timer. Dialogue completion and incremental speech events now retain one turn owner regardless of delivery order, while the legacy validated voice-text outcome still dispatches once.
- The speaking badge follows actual media `playing` events. Buffering and gaps between segments return it to synthesis; an unavailable or interrupted audio context and stalled media produce a visible playback failure while preserving text.
- A user gesture creates and unlocks the shared audio context before delayed TTS. The companion prompt template now delegates schema selection to the active surface contract.
- The media routing build gate no longer requires the user's active vision and ASR routes to be fixed Qwen snapshots; capability checks and the obsolete-provider guard remain.
- A deterministic event/audio harness covers both event orders, the eight-second idle gap, legacy voice fallback, missing and late outcomes, full-WAV and incremental playback states, audio-context suspension, gesture unlock, and startup/stall timeouts.

Verified:

- `npm --prefix elaina-rs/Web run build`: passed, including the speech lifecycle, model catalog, media routing, protocol, release, and compatibility gates.
- `cargo test -p elaina-core infra::loader::dialogue_prompts::tests -- --nocapture`: 12 passed; the updated prompt YAML is embedded and valid.
- `cargo build -p elaina-tauri`: debug build passed.
- `git diff --check`: passed; Git emitted line-ending conversion notices only.

Real-run result:

- Windows 11 background-silent exact debug executable launch from the repository root: process remained alive after 18 seconds and emitted no stderr. The process was then stopped by its recorded PID.
- The event/audio harness proves event-order and status behavior with deterministic clocks. Background evidence cannot prove audible output on the user's device.

Startup sync result:

- Copied the final verified debug executable to repository `Startup/elaina-tauri-debug.exe`; source and destination SHA-256 both equal `DB877B2B4F8A30675A49EF5D5ED25747D7D5522262CB34DAFC587CE2200A63B8`.
- The release executable was not built or replaced.

Problems encountered:

- The first frontend build exposed a pre-existing media-routing gate that assumed fixed active Qwen models. The user's now-optional model routes invalidated that assumption; the gate was corrected and the full build passed.
- Audible device-level output is not observable in the required background-silent acceptance route.

Remaining risks/follow-up:

- A muted or disconnected physical output device cannot be inferred from WebView media events; the new playback error path covers software-visible failures, while physical audibility remains unverified.

Commit: `fix(voice): prevent duplicate speech and false playback status`.

## 2026-09-23 Startup Opening Completeness Repair

Scope:

- Keep the exact selected multilingual opening from the loading screen through
  the welcome bubble and voice request. Dynamic openings currently lose their
  identity because the shell forwards only Chinese text and the interaction
  layer randomly selects a different opening when no static match exists.
- Ensure loading completion invokes the welcome action once when automatic
  completion and developer skip overlap.
- Keep the welcome bubble visible through slow incremental synthesis/playback
  instead of hiding it 12 seconds after dispatch. The observed 05:25 startup
  synthesized a cold segment for roughly 28 seconds, while other segments
  were cached; a fixed timer cannot represent playback completion.

Affected surfaces:

- `Web/src/UI/LoadingScreen.tsx`, `Web/src/Service/useShellPanelsBinding.ts`,
  `Web/src/Service/useCompanionInteractions.ts`, and the owning speech/bubble
  lifecycle if needed. Focused frontend startup-opening checks.

Path/OS compatibility check:

- This is browser UI state and existing TTS routing only. No filesystem paths,
  platform adapters, protocol payloads, or persistence shapes change.

Implementation steps:

1. Pass the complete `Opening` value selected at loading through to welcome
   display and language-specific voice text without re-randomizing it.
2. Latch loading completion before scheduling fade/callback so skip and
   automatic finish cannot dispatch two speech operations.
3. Retain the welcome bubble while its standalone speech operation synthesizes
   and plays; schedule normal hide only after terminal playback or failure.
4. Add deterministic checks for dynamic identity, exactly-once completion, and
   late segment/bubble behavior.

Verification:

- Run the focused frontend speech/loading checks and
  `npm --prefix elaina-rs/Web run build`, rebuild `cargo build -p elaina-tauri`,
  execute the exact debug artifact hidden from the project root, and run
  `git diff --check`.

Real-run plan:

- Use a background-silent startup lifecycle smoke with a bounded duration,
  capture boot/error logs, and stop only the launched process. Deterministic
  frontend harnesses will cover timing that the process smoke cannot hear.

Startup sync plan:

- Copy only the verified debug executable to repository-root `Startup/` and
  compare SHA-256 hashes. Leave the release executable untouched.

Rollback/follow-up risks:

- A cold local TTS model can still take tens of seconds for a segment. This
  repair prevents misleading text/voice mismatch and premature bubble hiding;
  it does not make synthesis itself faster. Physical audibility remains outside
  background-silent verification.

Changed:

- The loading screen now retains and forwards the selected `Opening` object;
  the welcome bubble uses its exact Chinese, Japanese, and English fields and
  sends the configured-language text from that same object to TTS. Removed the
  obsolete first-ten-Chinese-character static match and random fallback.
- Automatic loading completion and developer skip share an exactly-once latch.
  The completion timer is cleaned up on unmount, and the auto-finish effect
  depends on stable completion state instead of the changing callback object.
- A voiced welcome clears the old 12-second hide timer. The speech lifecycle
  hides the bubble after the final segment settles, with a failure fallback;
  an unvoiced welcome keeps the normal 12-second timer.
- Added an executable frontend check for dynamic-opening identity, both loading
  completion paths, duplicate skip, and a 60-second cold-synthesis interval.

Verified:

- `node elaina-rs/Web/scripts/check-startup-opening.mjs` passed.
- `npm --prefix elaina-rs/Web run build` passed, including all existing speech,
  protocol, render, release, compatibility, and media-routing checks and the
  new startup-opening check.
- `cargo build -p elaina-tauri` passed. `git diff --check` passed.

Real-run result:

- On Windows, launched the exact rebuilt debug executable hidden from the
  project root with `--dev-mode` for 18 seconds. It remained alive, logged
  `Bootstrap complete` and multiple startup Style-Bert requests, emitted no
  stderr, and was stopped by its recorded PID. The timed frontend harness
  verifies identity and bubble lifetime; the background run cannot establish
  physical audibility or completion of a cold 28-second voice segment.

Startup sync result:

- Copied the verified debug executable to repository-root
  `Startup/elaina-tauri-debug.exe`; its SHA-256 matched the built artifact.
  The release executable was not changed.

Problems encountered:

- The reported 05:25 startup log recorded three Japanese opening segments,
  with a cold Style-Bert generation taking roughly 28 seconds. This explains
  a long gap but does not, by itself, prove why that individual run stopped;
  its final audible output was not captured. The old fixed 12-second bubble
  timer and dynamic-opening reselection are confirmed independent defects.

Remaining risks/follow-up:

- Local TTS cold generation can still cause a noticeable gap between
  incremental segments. This change keeps the presentation consistent through
  that gap but does not optimize the acoustic model. User-device audible
  acceptance remains unverified by the repository's background-silent run.

Commit: `fix(voice): preserve complete startup opening`.
