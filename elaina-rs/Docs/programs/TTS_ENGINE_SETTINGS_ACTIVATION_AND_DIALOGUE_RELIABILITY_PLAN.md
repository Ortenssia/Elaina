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

Pending implementation and runtime verification.

## Remaining Risks

- Live GPT-SoVITS verification depends on local model assets and Python service
  dependencies being available.
- A model server may partially load one checkpoint before a later checkpoint
  fails; rollback must actively reload the previous known-good pair.
- Native UI automation may be limited by the Windows sandbox. If so, record the
  exact blocked step and retain build/test evidence.

## Commit

Pending.
