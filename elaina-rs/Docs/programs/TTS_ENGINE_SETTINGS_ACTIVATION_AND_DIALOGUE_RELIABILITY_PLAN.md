# TTS Engine Settings Activation And Dialogue Reliability Plan

## Purpose

Make voice-engine selection, service startup, model activation, and failure
recovery one coherent Settings workflow.

The product behavior must be:

- Settings presents all three supported local engines:
  - `Style-Bert-VITS2-JPEXTRA` (`style-bert-vits2-jpextra`)
  - `GPT-SoVITS-V2ProPlus` (`gpt-sovits-v2proplus`)
  - `GPT-SoVITS-V4` (`gpt-sovits-v4`)
- Selecting an engine does not immediately persist it as active.
- The user performs one visible `Enable` or `Switch to this engine` action.
- That action starts the service, activates the selected model or weights,
  verifies readiness, and only then commits the runtime selection.
- A startup or warm-up failure leaves the previous working engine selected.
- A failed engine cannot be treated as active or selected until a retry
  succeeds.
- Every click has immediate visible feedback and a terminal success or failure
  state. A button must never appear to do nothing.
- Normal conversation synthesis is verified independently for all three
  engines, not inferred from a short provider smoke.

This plan also repairs the GPT-SoVITS dialogue path that can pass short smoke
tests but fail on real conversation text.

## Existing Architecture Context

Documents read:

- `Docs/README.md`
  - Daily work starts from the engineering guide.
  - Active product execution records belong under `Docs/programs/`.
- `Docs/ENGINEERING_GUIDE.md`
  - A planning record is required before implementation.
  - UI state must not become the durable source of runtime truth.
  - Functional changes require automated checks, a real Windows app run,
    Startup executable synchronization, result recording, and small commits.
  - Public commands, events, settings payloads, and provider IDs are contracts.
- `Docs/programs/SETTINGS_PRODUCTIZATION_EXECUTION_PLAN.md`
  - TTS belongs to `SettingsTtsSection`.
  - Product Settings needs explicit loading, saving, success, and error states.
  - Advanced diagnostics must not be the primary user workflow.
  - Voice controls should remain discoverable in the normal Settings surface.

Related existing records remain useful historical context, but this document is
the active record for the combined engine activation, Settings UX, and dialogue
reliability update.

## Current Diagnosis / Baseline

Confirmed:

- Settings currently separates provider selection from service lifecycle
  controls.
- `selectTtsProvider()` chooses a model and saves runtime configuration before
  proving that the target service can start or synthesize.
- Service readiness currently treats an open TCP port as online while reporting
  model readiness as `unknown`.
- The frontend can therefore save a target provider that is not actually ready.
- Service start actions primarily provide a notice and later polling; they do
  not expose a complete, persistent activation state on the engine card.
- GPT-SoVITS V2ProPlus has produced both `200 OK` and `400 Bad Request` with the
  same installed weight pair. Short controlled text can succeed while real
  dialogue text fails.
- Style-Bert splits text into bounded chunks before synthesis. GPT-SoVITS sends
  the cleaned utterance as one request and relies on the external API's internal
  split behavior.
- A previously selected V2ProPlus `e9` weight no longer exists on disk, but was
  still used by persisted selection and failed during weight activation.
- GPT and SoVITS files are currently converted into a Cartesian product of
  model strings instead of being returned as two structured option lists.
- The frontend and current backend catalog expose V2ProPlus and Style-Bert, but
  not the required GPT-SoVITS V4 route.
- The Japanese GPT path has frontend and backend rejection branches for text
  without kana or for mixed-language text. Some branches result in full text
  reveal without audio.
- TTS synthesis is asynchronous. Command submission can return before the later
  synthesis failure event, which makes a failed request feel like no response.
- Existing TTS regression checks pass without exercising the real three-engine
  conversation path.

Observed but not accepted as final verification:

- Style-Bert has recently produced normal real-dialogue audio.
- V2ProPlus has produced a short WAV with installed weights.
- Historical smoke evidence exists for V4, but V4 is absent from the current
  selectable service catalog.
- The current app and TTS ports were offline at the end of diagnosis.
- Computer Use could not complete the earlier desktop interaction because its
  Windows sandbox helper failed. Future implementation must retry it and record
  any remaining blocker instead of claiming UI acceptance from build output.

Inference to verify during implementation:

- Several GPT `400` responses are likely caused by dialogue text shape,
  preprocessing, or a provider-internal exception rather than inability to load
  the selected weights.
- Running multiple GPU engines simultaneously may exceed practical VRAM.
  Activation should therefore serialize transitions and support rollback rather
  than blindly starting every engine.

## Scope

In scope:

- Restore the three canonical built-in TTS provider and service routes.
- Replace combined GPT/SoVITS Cartesian-product model strings with a structured
  model catalog.
- Integrate engine selection, startup, warm-up, validation, and configuration
  persistence into one Settings action.
- Add a backend-owned activation state machine and transactional rollback.
- Add immediate and sustained Settings feedback, including meaningful motion.
- Disable conflicting controls while activation is running.
- Prevent a failed target from becoming the selected engine.
- Keep logs and retry actions reachable from the failed engine card.
- Remove or demote duplicate user-facing start controls outside the Voice/TTS
  Settings workflow.
- Harden GPT-SoVITS real-dialogue synthesis through deterministic cleaning,
  bounded chunks, per-chunk errors, and WAV combination.
- Replace silent GPT-only skips with explicit, observable outcomes.
- Add automated and real-run acceptance for Style-Bert, GPT V2ProPlus, and GPT
  V4 independently.

Out of scope:

- Retraining or replacing voice models.
- Deleting training assets, checkpoints, or reference audio.
- Adding a fourth TTS engine.
- Redesigning the full Settings navigation.
- Redesigning ASR or microphone capture.
- Reworking the complete speech-bubble reveal algorithm except where a TTS
  failure must end the current reveal lifecycle correctly.
- Starting all GPU engines concurrently as a normal product workflow.

## Target User Experience

### Unified Engine Card

Each engine card owns:

- Engine identity and supported languages.
- Installed model or weight controls.
- Current lifecycle state.
- Current active/selected state.
- One primary action:
  - `Enable`
  - `Switch to this engine`
  - `Retry startup`
  - `Active`
- A secondary `View logs` action when diagnostics are available.

There is no separate ordinary-user step to select a provider and then navigate
elsewhere to start it.

### Activation States

The state model must distinguish:

```text
stopped
validating
stopping_previous
starting
loading_model
probing
ready
failed
rolling_back
```

The backend is the source of truth. The frontend may keep transient animation
state, but it must render from the current activation operation and provider
status.

### Interaction And Motion

- A click changes the primary button to a busy state within the same render
  turn.
- The engine card uses a restrained progress treatment driven by real phases,
  not a fake timer.
- `starting`, `loading_model`, and `probing` have visibly different labels.
- The selected controls, other engine actions, and repeated clicks are disabled
  while one activation transaction is in progress.
- Success uses one short completion transition and then settles into a stable
  `Active` state.
- Failure uses one short error transition, then retains a persistent error
  summary with `Retry startup` and `View logs`.
- Motion must respect `prefers-reduced-motion`.
- No animation may continue after a terminal `ready`, `failed`, or rollback
  result.

### Failure Semantics

- A target provider is not written to runtime configuration until activation
  succeeds.
- If target startup, model loading, or probe synthesis fails:
  - Do not mark the target active.
  - Do not persist its provider/model/language selection as the active route.
  - Mark the target card failed.
  - Roll back to the previous provider when one existed.
  - Keep the target's draft model choices in UI memory so the user can correct
    them and retry.
- A failed target's normal select/switch action remains prohibited until the
  user explicitly retries.
- Other healthy engines remain available after rollback.

## Affected Surfaces

Frontend Settings and state:

- `Web/src/UI/Settings/SettingsTabGeneral.tsx`
- New focused components under `Web/src/UI/Settings/`, if extraction keeps the
  tab readable.
- `Web/src/UI/Settings/SettingsComponents.tsx`
- `Web/src/UI/StatusTab.tsx`
- `Web/src/Service/settings/ttsServiceSettings.ts`
- `Web/src/Service/settings/settingsSectionTypes.ts`
- `Web/src/Service/useSettingsController.ts`
- `Web/src/Service/useSettingsPanelBinding.ts`
- `Web/src/Service/tts.ts`
- `Web/src/Service/commandBus.ts`

Dialogue and playback:

- `Web/src/App.tsx`
- `Web/src/Service/useCompanionVoice.ts`
- `Web/src/Service/useCompanionEventBridge.ts`
- `Web/src/Service/objectRuntimeState.ts`
- `Web/src/Service/speechPlaybackLifecycle.ts`

Backend provider and lifecycle:

- `crates/core/src/interface/command.rs`
- `crates/core/src/interface/event_types.rs`
- `crates/core/src/interface/bus_mirror.rs`
- `crates/core/src/service/speech/tts.rs`
- `crates/core/src/service/speech/tts_providers.rs`
- `crates/core/src/service/speech/tts_preflight.rs`
- `crates/core/src/service/speech/tts_service_manager.rs`
- `crates/core/src/runtime/tts_scan.rs`
- `crates/core/src/infra/providers/catalog.rs`
- `crates/core/src/infra/providers/tts_gpt_sovits.rs`
- `crates/core/src/engine/multimodal_engine.rs`
- Runtime configuration persistence helpers used by the existing Settings
  command path.

Contracts, checks, and evidence:

- `Docs/reference/BACKEND_PROTOCOL.md`
- `Web/scripts/check-tts-regression-matrix.mjs`
- Focused Rust and frontend tests near the owning modules.
- `crates/core/src/bin/tts_provider_smoke.rs`
- This planning record.

## Constraints

- Provider display names and canonical IDs must remain separate and explicit.
- The three engines must never be collapsed into one generic GPT result.
- Frontend must not call local Python HTTP endpoints directly.
- Engine startup, weight loading, and probe synthesis remain behind
  `service.tts`.
- Conversation synthesis remains routed through `engine.multimodal`.
- Production paths must derive from project-root and service manifest helpers.
- V2ProPlus and V4 must use separate service definitions, ports, config files,
  model directories, caches, and current-weight state.
- Only one activation transaction may run at a time.
- Activation must be idempotent for an already active and ready route.
- A port-online result alone is not sufficient readiness.
- Configuration persistence must happen after target readiness, not before it.
- Existing user-owned root `Tool/` modifications are unrelated and must not be
  altered or staged.
- Protocol changes require corresponding protocol documentation and release
  gate coverage.

## Activation Contract Direction

Add a backend-owned activation operation rather than reproducing the sequence
in React.

The command should carry the complete target route:

```text
provider
model or structured weight selection
voice_language
```

The response/event contract should expose:

```text
operation_id
target_provider
previous_provider
phase
active_provider
model_status
switch_allowed
rollback_status
error_code
error_message
```

Exact wire names must be synchronized with `Docs/reference/BACKEND_PROTOCOL.md`
during implementation.

The activation transaction should:

1. Normalize the provider ID.
2. Validate language support and required model files.
3. Reject missing, stale, or ambiguous model choices before stopping anything.
4. Capture the previous active route for rollback.
5. Serialize against other activation and synthesis transitions.
6. Stop or release a conflicting GPU service when required by the local
   resource policy.
7. Start the target service through the supervisor.
8. Wait for more than TCP readiness.
9. Activate the selected model or GPT/SoVITS weights.
10. Run a bounded provider-native readiness probe.
11. Update in-memory and persisted runtime configuration only after success.
12. Emit terminal ready state.
13. On failure, stop the failed target, restore the previous route when
    possible, preserve the original error, and emit terminal failed state.

The readiness probe must not be mistaken for the final conversation acceptance
test. It only proves that the selected route can produce valid audio.

## Structured Model Catalog Direction

Replace the current `Record<provider, string[]>` assumptions for built-in TTS
engines with provider-aware catalog entries.

Style-Bert entry:

```text
provider
models[]
supported_languages[]
```

GPT-SoVITS entry:

```text
provider
gpt_weights[]
sovits_weights[]
supported_languages[]
default_or_recommended_pair
```

Rules:

- Scan actual files every time the catalog is refreshed.
- Do not emit deleted files from persisted configuration.
- Do not generate a Cartesian product in the backend.
- Render GPT and SoVITS as two independent selects.
- Validate the selected pair during activation.
- Preserve a known-good pair as a recommendation without hiding other
  installed weights.
- V2ProPlus and V4 use separate structured catalogs.
- A provider with missing required folders or no complete pair is unavailable,
  not `default`.

## Dialogue Reliability Direction

GPT-SoVITS must receive the same class of defensive treatment already proven
useful for Style-Bert:

1. Clean display-only markup, emoji, unsupported bracket regions, and empty
   fragments before dispatch.
2. Validate the cleaned text against the selected voice language.
3. Produce an explicit skip/error event when no valid speech remains; do not
   silently return from a GPT-only frontend branch.
4. Split a complete utterance into bounded sentence chunks before calling the
   provider.
5. Synthesize chunks sequentially under the selected provider and weight lock.
6. Record the chunk index, bounded text preview, provider, language, and
   response body for failures without logging sensitive unrelated content.
7. Validate every returned audio fragment.
8. Combine valid WAV chunks with deterministic spacing.
9. Cancel the remaining chunks when the speech operation is cancelled or
   replaced.
10. Do not fall back to a different engine without an explicit product policy.

The frontend kana guard in `Web/src/App.tsx` should no longer be a silent,
provider-specific substitute for the shared backend validation contract.

## Implementation Direction And Commit Cadence

### Step 1: Restore The Canonical Three-Engine Catalog

- Restore V4 provider normalization, service manifest, port/config route,
  provider catalog registration, capability matrix entry, and frontend labels.
- Keep V2ProPlus and V4 caches and transition locks independent.
- Add tests proving every display name maps to exactly one canonical ID and
  service.
- Update this plan with actual files and verification.

Scoped verification:

```text
cargo test -p elaina-core normalize_tts_provider
cargo test -p elaina-core provider_catalog
npm --prefix Web run build
```

Commit checkpoint:

- Commit the completed catalog restoration before Step 2.
- Suggested commit: `fix: restore canonical three-engine tts catalog`

### Step 2: Introduce Structured Model Discovery

- Replace GPT Cartesian-product strings with separate GPT and SoVITS weight
  arrays.
- Report missing folders, empty lists, and stale persisted selections.
- Update frontend types and render independent weight controls.
- Keep Style-Bert on its single-model control.
- Add scan fixtures for V2ProPlus, V4, deleted files, and incomplete installs.
- Update this plan with results before committing.

Scoped verification:

```text
cargo test -p elaina-core tts_scan
npm --prefix Web run build
```

Commit checkpoint:

- Commit the model-catalog update before Step 3.
- Suggested commit: `fix: expose structured tts model catalogs`

### Step 3: Add Transactional Engine Activation

- Add the activation command, operation state, lifecycle events, serialization,
  readiness probe, configuration commit, and rollback.
- Define a deliberate one-active-GPU-engine policy or document why coexistence
  is safe on the acceptance machine.
- Ensure a failed target never becomes the persisted provider.
- Ensure rapid repeated activation requests do not create duplicate processes
  or conflicting weight transitions.
- Update backend protocol documentation and release gates.
- Update this plan with results before committing.

Scoped verification:

```text
cargo test -p elaina-core tts_activation
cargo test -p elaina-core speech_service
npm --prefix Web run check:release-gate
```

Commit checkpoint:

- Commit the activation transaction before Step 4.
- Suggested commit: `feat: activate tts engines transactionally`

### Step 4: Harden GPT Real-Dialogue Synthesis

- Move GPT cleaning, language validation, chunking, cancellation, error-body
  preservation, and WAV combination into the backend provider path.
- Remove the silent frontend-only kana rejection as an execution gate.
- Add regression texts from actual dialogue shapes:
  - Multi-sentence Japanese.
  - Japanese with kanji and kana.
  - Quotes and long punctuation.
  - Emoji and bracketed action text.
  - Mixed-language rejection.
  - Empty-after-cleaning.
- Test V2ProPlus and V4 independently.
- Update this plan with results before committing.

Scoped verification:

```text
cargo test -p elaina-core tts_preflight
cargo test -p elaina-core gpt_sovits
npm --prefix Web run check:tts-regression
```

Commit checkpoint:

- Commit dialogue synthesis hardening before Step 5.
- Suggested commit: `fix: stabilize gpt sovits dialogue synthesis`

### Step 5: Integrate Settings Selection, Startup, And Motion

- Replace separate provider-save and service-start actions with engine cards
  driven by the activation operation.
- Save draft model/language choices locally until activation succeeds.
- Add immediate button busy state, phase labels, progress treatment, success
  settle, persistent failure, retry, and logs.
- Disable duplicate clicks and conflicting engine/model controls during an
  operation.
- Remove ordinary-user lifecycle controls from the separate Status surface;
  retain read-only diagnostics and logs there if useful.
- Respect reduced-motion preferences.
- Add UI reducer/component tests for every terminal and transitional state.
- Update this plan with results before committing.

Scoped verification:

```text
npm --prefix Web run build
node Web/scripts/check-speech-playback-lifecycle.mjs
npm --prefix Web run check:tts-regression
```

Commit checkpoint:

- Commit the integrated Settings workflow before Step 6.
- Suggested commit: `feat: unify tts selection and startup in settings`

### Step 6: Complete Real-Run Acceptance And Deployment Evidence

- Build the Windows Tauri application.
- Exercise the exact Settings workflow with Computer Use.
- Run a real dialogue through each of the three engines.
- Exercise one deterministic activation failure and confirm rollback.
- Reopen Settings and restart the app to verify persistence.
- Sync the verified release executable to Startup through the project deployment
  path.
- Record all results, failures, screenshots, log paths, Startup sync status,
  and final commit in this plan.

Planned verification:

```text
cargo check --workspace
cargo test -p elaina-core
npm --prefix Web run check:tts-regression
npm --prefix Web run check:release-gate
npm --prefix Web run build
cargo tauri build
git diff --check
```

Commit checkpoint:

- Commit acceptance evidence and plan synchronization only after all required
  scenarios have a truthful status.
- Suggested commit: `test: verify three-engine tts activation workflow`

After every step:

1. Run the scoped verification.
2. Update this planning record with changed files, results, problems, and risks.
3. Commit that completed step.
4. Start the next step only from the committed checkpoint.

## Verification Plan

### Automated Contract Coverage

- Canonical provider normalization for all three engines.
- Service ID, provider ID, port, and config-file uniqueness.
- Structured V2 and V4 weight scanning.
- Missing and stale weight rejection.
- Activation idempotence.
- Single-operation serialization.
- Target failure leaves persisted selection unchanged.
- Rollback restores the previous provider when possible.
- Port online but model probe failed is not ready.
- GPT chunk synthesis and WAV combination.
- Cancellation between chunks.
- Error body reaches the observable TTS error event.
- Frontend state reducer covers every activation phase.
- Controls remain disabled while activation is non-terminal.
- Failed target is not rendered as active.
- Reduced-motion behavior does not rely on animation completion.

### Provider Smoke Matrix

Use the same short Japanese readiness phrase where supported, plus provider
language-specific checks where required.

| Engine | Scenario | Expected result | Evidence to record | Status |
|---|---|---|---|---|
| `Style-Bert-VITS2-JPEXTRA` (`style-bert-vits2-jpextra`) | Select installed model, enable from stopped state, run readiness probe | Service reaches ready, config commits, valid WAV produced | selected model, phases, route, WAV path, duration, errors | Pending |
| `GPT-SoVITS-V2ProPlus` (`gpt-sovits-v2proplus`) | Select explicit GPT and SoVITS weights, enable from stopped state, run readiness probe | Both weights activate, service reaches ready, config commits, valid WAV produced | both weights, phases, route, HTTP result, WAV path | Pending |
| `GPT-SoVITS-V4` (`gpt-sovits-v4`) | Select explicit V4 GPT and SoVITS weights, enable from stopped state, run readiness probe | V4 route and weights are independent, service reaches ready, valid WAV produced | V4 port/config, both weights, phases, HTTP result, WAV path | Pending |

### Real Conversation Matrix

Use the same user prompt and equivalent Japanese voice text across engines.
Short provider smoke does not satisfy this table.

| Engine | Real dialogue expectation | Evidence | Status |
|---|---|---|---|
| Style-Bert | Complete reply produces audible speech and synchronized bubble reveal | dialogue turn ID, provider log, audio observation, screenshot/video note | Pending |
| GPT V2ProPlus | Long multi-sentence reply is chunked, combined, and audibly played without HTTP 400 | dialogue turn ID, chunk logs, selected weights, audio observation | Pending |
| GPT V4 | Long multi-sentence reply uses V4 service and weights and audibly plays | dialogue turn ID, V4 routing evidence, chunk logs, audio observation | Pending |

### Settings Failure Matrix

- Click a stopped engine:
  - Button reacts immediately.
  - Phase progresses visibly.
  - Other activation controls are disabled.
- Cause a deterministic startup or probe failure:
  - Target card becomes failed.
  - Target is not selected.
  - Persisted provider remains unchanged.
  - Previous provider is restored when available.
  - Retry and log actions remain available.
- Double-click or rapidly click two engines:
  - Only one activation operation runs.
  - No duplicate service process is created.
- Restart the application:
  - Only the last successfully activated route is restored.
  - A failed draft is not promoted to active configuration.

### Computer Use Real-Run Plan

Preferred tool:

```text
computer-use:computer-use
```

Application:

```text
The newly built Windows Elaina Tauri executable, followed by the synchronized
Startup executable.
```

Required visible scenarios:

1. Open Settings and navigate to Voice/TTS.
2. Confirm three engine cards are visible.
3. Change model or weight selections without prematurely changing the active
   engine summary.
4. Click `Enable` or `Switch to this engine`.
5. Confirm immediate pressed/busy feedback and phase animation.
6. Confirm controls remain disabled throughout activation.
7. Confirm ready state and active summary update only after probe success.
8. Trigger a controlled failure and verify failed state, prohibited switch,
   error summary, retry, logs, and rollback.
9. Complete one real dialogue and listen for audible output.
10. Repeat independently for Style-Bert, GPT V2ProPlus, and GPT V4.
11. Close and reopen Settings.
12. Restart the application and verify the successful active route persists.

Evidence:

- Screenshots for stopped, starting/loading, ready, and failed states.
- Provider/service log timestamps.
- Selected model or weight identities.
- Operation IDs and terminal events.
- Audible-result notes for each engine.
- Startup artifact path/hash and launch result.

If Computer Use remains unavailable:

- Record the exact blocker.
- Use the best available manual interaction fallback.
- Do not mark native UI animation or click-response acceptance as passed from
  source inspection, automated tests, or screenshots alone.

## Rollback / Follow-up Risks

- Stopping the previous GPU engine before target validation introduces a short
  voice outage. Rollback must restart the previous route and report if that
  recovery also fails.
- Keeping both engines loaded may exceed VRAM. The implementation must choose
  and document a resource policy rather than relying on the acceptance machine
  having excess capacity.
- V4 may require provider-specific config, language, or inference parameters.
  V2 success cannot be generalized to V4.
- A readiness probe adds startup latency. The UI must expose that phase rather
  than hiding it.
- Chunking can alter prosody. Chunk boundaries and silence duration require
  audible acceptance, not only WAV validation.
- Existing configs may name missing weights. They should be reported as stale
  and require a valid activation instead of silently selecting `default`.
- Removing duplicate lifecycle controls from Status must not remove access to
  logs or advanced recovery information.
- If activation persistence cannot be made atomic with service readiness, stop
  and redesign the ownership boundary instead of accepting split-brain state.

## Result Record

Changed:

- Pending implementation.

Verified:

- Pending implementation.

Real-run result:

- Pending implementation.

Three-engine result:

- Style-Bert-VITS2-JPEXTRA: Pending.
- GPT-SoVITS-V2ProPlus: Pending.
- GPT-SoVITS-V4: Pending.

Computer Use result:

- Pending implementation.

Deployment or Startup sync result:

- Pending implementation.

Problems encountered:

- Pending implementation.

Remaining risks/follow-up:

- Pending implementation.

Commit:

- Pending implementation.
