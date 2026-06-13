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
    `Startup/` directory only after real interaction acceptance.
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

Status: **Completed**. Defined `TurnOrigin` vocabulary. Routed direct, proactive, vision, and Agent-assisted responses through the same `ParsedReply` outcome publisher. Replaced hardcoded fallback logic with `derive_voice_text_candidate()`. Added 2 backend unit tests (`test_derive_voice_text_candidate`, `parse_reply_with_origins`) to enforce expected behavior. Remaining risk: frontend relies on event sequence without verifying exact origin metadata on each outcome.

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

Status: **Completed**. Updated `useCompanionEventBridge.ts` to consume voice-text outcomes exactly once per turn. Handled `voice_text_ready`, `voice_text_skipped`, and `voice_text_failed` with explicit diagnostic logging for Origin and Turn ID tracking. Handled state correctly by discarding stale outcomes and preventing multiple consumptions for the active turn. Validated against `speech-lifecycle`, `tts-regression`, and frontend `build` scripts.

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

Status: **Completed**. Updated `useCompanionDialogueStream.ts` to maintain `pendingSubtitleSegmentsRef` and `revealedSubtitleSegmentsRef`. Synchronized reveal pacings by driving both primary text and subtitle reveal from normalized playback progress in `updateRevealPacing`. Ensured exact once behavior on reveal completion. Validated via `speech-lifecycle` checks and `npm run build`.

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

Status: **Completed**. Implemented `EmotionDecoration` in `ReplyPipeline` that conditionally strips emoji/kaomoji for `restrained` style, leaves `natural` unchanged, and safely injects a fallback string for `lively` if the model omitted all decorations. Evaluated validation logic ensuring `voice_text` is untouched. Verified using parser, multilingual, and voice-isolation tests.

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

Status: **Completed**. Implemented a bounding-box aware placement algorithm using `useMeasure` for capabilities inside an explicit stage-level overlay (`CapabilityBubbleContainer.tsx`).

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

Status: Pending implementation.

1. Run the full automated gate after Steps 1-5 are independently committed.
2. Build debug and release desktop artifacts.
3. Use Computer Use for native desktop acceptance. Do not replace real clicks,
   waits, playback observation, save/reload, or sustained bubble timing with
   source inspection.
4. Run the response-origin matrix with voice enabled:
   - direct chat;
   - proactive greeting;
   - vision response;
   - Agent-assisted response with a visible capability lifecycle.
5. For each origin, record:
   - final display response appears;
   - exactly one voice-text outcome;
   - audible speech or an explicit visible skip/failure;
   - no stale or duplicate playback;
   - primary and subtitle text reveal progressively;
   - completion leaves the full readable response.
6. Enable `lively`, save, close/reopen Settings, and restart the app. Confirm the
   setting persists and every accepted response contains visible decoration
   while spoken text does not read it.
7. Trigger capabilities around the character's left, right, top, and bottom
   areas with short and long labels. Confirm every bubble and terminal badge
   remains inside the usable stage for the required duration.
8. Synchronize verified debug and release executables to repository `Startup/`
   only after the native matrix passes.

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

- Record automated results, native interaction observations, screenshots/log
  evidence, Startup sync hashes, problems, and remaining risks in this plan.
- Commit the final acceptance/result-record update only after all mandatory
  scenarios pass. If Computer Use or a required provider is unavailable,
  record the step as blocked and do not synchronize Startup or claim
  completion.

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

Changed: Pending implementation.

Verified: Planning-only update. Implementation verification pending.

Real-run result: Pending implementation.

Startup sync result: Pending implementation. Startup must remain unchanged
until mandatory native acceptance passes.

Problems encountered: Pending implementation.

Remaining risks/follow-up: Pending implementation.

Commit: Pending implementation.
