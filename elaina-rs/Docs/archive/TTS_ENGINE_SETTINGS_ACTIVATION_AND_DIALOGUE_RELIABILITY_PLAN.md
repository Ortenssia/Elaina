# TTS Engine Settings Activation And Dialogue Reliability Plan

## Objective

Make TTS engine selection a reliable settings operation rather than a detached
service-control workflow. The supported local engine matrix is intentionally
limited to:

- `Style-Bert-VITS2-JPEXTRA`
- `GPT-SoVITS-V2ProPlus`

`GPT-SoVITS-V4` is not a supported engine and must not appear in runtime
catalogs, settings choices, service management, scanning, tests, or current
product documentation.

## Current Evidence

- Transactional activation and activation-state events exist, but the current
  readiness probe does not synthesize audio and therefore can report false
  success.
- The settings page dispatches activation without waiting for the terminal
  result, has no busy/failure interaction state, and still exposes detached
  engine-start controls elsewhere.
- `GPT-SoVITS-V4` was removed previously but has been reintroduced in frontend
  and backend catalogs, normalization, scanning, and service management.
- GPT-SoVITS dialogue synthesis has chunking and weight-switching support, but
  the engine activation path does not verify the selected model pair with a
  real synthesis request.
- The conversation UI can display a completed response before voice playback
  starts, then replace it with chunked bubbles whose text can lag behind audio.

## Design Constraints

- A provider/model/language selection is a draft until activation succeeds.
- Activation must start the target service, load the selected model, perform a
  real synthesis probe, and persist the route only after all checks pass.
- A failed activation must keep the previous route active and prevent the UI
  from presenting the failed route as selected.
- Activation phases must be visible in the settings UI and controls must remain
  disabled while a transaction is running.
- Normal engine startup belongs to the engine settings card. Status and system
  views may expose diagnostics and recovery information, but not a competing
  primary start workflow.
- Bubble text must be revealed before or no later than its corresponding audio,
  without first flashing the complete response.

## Implementation Steps

### 1. Restore The Two-Engine Contract

- Remove all current `GPT-SoVITS-V4` provider, service, port, scan, alias, and
  test registrations.
- Keep historical release records unchanged, but ensure current source and
  active plans describe only the two supported engines.
- Add regression checks that fail if V4 returns to current runtime surfaces.

### 2. Complete Transactional Activation

- Make the activation command await a terminal success or error.
- Stop the previously active engine when necessary to avoid duplicate resource
  use, and restart it if target activation fails.
- Perform a real synthesis probe with the selected provider/model/language.
- Commit and persist runtime configuration only after the probe returns valid
  audio.
- Restore the previous route/model state on startup, load, probe, or persistence
  failure.
- Emit deterministic phases for validating, stopping, starting, loading,
  probing, rollback, ready, and failed.

### 3. Integrate Activation Into Settings

- Keep TTS selections as local drafts until activation succeeds.
- Show phase-aware progress animation and terminal failure details.
- Disable provider, model, language, and activation controls while busy.
- Refresh the active route and service matrix after success.
- Remove detached normal-start controls from the status workflow.

### 4. Correct Dialogue Bubble And Audio Ordering

- Remove the early complete-response flash.
- Queue text and audio from the same chunk sequence.
- Reveal each chunk before starting its audio, with a small configurable lead
  rather than allowing text to trail playback.
- Preserve text-only fallback when synthesis fails.

### 5. Verification

- Run frontend type checking and TTS regression checks.
- Run focused Rust TTS tests and workspace checks.
- Build the Windows Tauri application.
- Launch the native app and use Computer Use to verify:
  - only the two supported engines are visible;
  - each engine can be selected and activated from settings;
  - activation visibly progresses and blocks conflicting controls;
  - failure keeps the previous engine selected;
  - GPT-SoVITS model pair choices are available rather than only `default`;
  - no detached primary startup action remains;
  - bubble text does not flash the full response or lag its audio.
- Sync the verified release executable to `Startup/` when the release build is
  the validated artifact.

## Verification Record

Implemented:

- Removed the retired third GPT-SoVITS route from current frontend and backend
  provider catalogs, service manifests, scanning, normalization, and tests.
- Activation now awaits a terminal result, serializes transitions, stops a
  conflicting previous engine, starts the target, waits for its port, loads the
  selected model, performs a real WAV synthesis probe, and saves configuration
  only after success.
- Failed activation keeps the previous route in configuration, stops a newly
  started failed target, restarts a stopped previous service, and reloads the
  previous model when a same-provider model transition fails.
- Settings now keeps provider/model/language choices as drafts, displays real
  activation phases with reduced-motion-safe animation, disables conflicting
  controls, and updates the active route only after success.
- Normal engine startup and provider switching were removed from the Status
  view. Advanced system diagnostics retain stop, restart, recovery, and logs.
- GPT-SoVITS now rejects ambiguous `default` model identities before network
  dispatch.
- The GPT provider adapter now uses the reference audio path already validated
  by the TTS service. Previously it recomputed the path from `voice.yaml` and
  could send a missing `Characters/Elaina/Voice/ref/Normal/...` file even though
  the activation probe used the valid `Neutral` reference path.
- The provider smoke binary now runs the transactional activation command before
  normal conversation synthesis and records the activation operation ID.
- Existing voice-synchronized bubble behavior was re-audited: full streamed text
  is suppressed while waiting for audio, the first display segment is visible
  at playback start, later segments lead the estimated spoken segment, and full
  text is restored at playback completion.

Verified:

- `npm run build`: passed, including protocol, window-shell, speech lifecycle,
  release gate, Linux compatibility, core boundaries, TypeScript, and Vite.
- `npm run check:tts-regression`: passed after restoring the previously missing
  ambiguous-`default` Rust test.
- `cargo test -p elaina-core tts --lib`: 32 passed, 3 external-service soak
  tests ignored, 0 failed.
- `cargo check --workspace`: passed.
- `cargo tauri build`: passed and produced the release executable plus MSI and
  NSIS bundles.
- Release executable startup smoke: remained running after 15 seconds and was
  then stopped cleanly.
- Current source/runtime surfaces under `crates/core/src`, `Web/src`, and
  `Web/scripts` contain no retired TTS V4 provider registration.

Live two-engine activation and conversation synthesis:

- GPT-SoVITS-V2ProPlus:
  - model `Elaina_v2ProPlus-e10.ckpt |
    Elaina_v2ProPlus_e10_s1530.pth`;
  - activation probe succeeded;
  - multi-sentence Japanese synthesis succeeded;
  - `fallback_used=false`;
  - evidence:
    `Data/Runtime/release_evidence/tts_provider_smoke_20260607_131813.json`.
- Style-Bert-VITS2-JPEXTRA:
  - model `Elaina/Elaina_e100_s41000`;
  - activation probe succeeded;
  - multi-sentence Japanese synthesis succeeded;
  - `fallback_used=false`;
  - evidence:
    `Data/Runtime/release_evidence/tts_provider_smoke_20260607_131850.json`.
- GPT restore after Style:
  - transaction switched back to the configured GPT pair;
  - activation and normal synthesis succeeded;
  - `fallback_used=false`;
  - evidence:
    `Data/Runtime/release_evidence/tts_provider_smoke_20260607_131944.json`.

Computer Use:

- Blocked before app discovery on two attempts by
  `windows sandbox failed: spawn setup refresh`.
- Native click/animation screenshots are therefore not claimed as passed.

Startup sync:

- Complete.
- Release and `Startup/elaina-tauri.exe` SHA-256:
  `F9FE1786A42709AC07DD5EFFE18B32EDCE8578F71CB233FB8C415552D17D0792`.

## Remaining Risks

- Native Settings interaction, phase animation, and failed-route selection
  visuals still need a Computer Use pass after the Windows helper recovers.
- Provider audio does not expose sentence timestamps. Bubble reveal intentionally
  leads estimated segments, but exact word-level alignment remains unavailable.
- Historical planning records retain old V4 investigation evidence by design;
  they are not current provider registrations.

## Commit

`fix: complete two-engine tts activation workflow`
