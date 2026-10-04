# Frontend Mouth Signal Performance Plan

Status: complete

## Scope

Remove per-animation-frame React state updates from web-canvas lip sync. Keep
the audio analyser as the producer, expose mouth amplitude through a stable
in-memory signal, and let the existing canvas animation loop consume that
signal directly. Stabilize only the runtime actions and presentation notice
callbacks whose changing identities currently churn TTS listeners or timers.

This update does not change speech identity, playback queue ordering, voice
reveal pacing, backend commands, persisted settings, or native-renderer speech
events.

## Affected Surfaces

- `Web/src/Service/audio.ts` and `Web/src/Service/useCompanionAudio.ts`
- `Web/src/Service/useRuntimeSnapshot.ts`
- `Web/src/Service/useCompanionPresentation.ts`
- `Web/src/Service/useCompanionStageBinding.ts`
- `Web/src/UI/CompanionStage.tsx`
- `Web/src/components/MascotCanvas.tsx`
- `Web/src/components/MascotCanvas/MotionController.ts`
- A deterministic Web check under `Web/scripts/` and the Web build gate

## Path/OS Compatibility Check

- No production path handling changes are planned.
- The signal is browser/React state only and does not introduce OS-specific
  APIs.
- The deterministic check must resolve files from its own module location and
  must not embed drive letters, user names, absolute paths, or platform-specific
  separators.
- Windows remains the real-run platform for this update; Linux/macOS behavior
  is unchanged because the affected code uses Web APIs shared by the existing
  frontend.

## Implementation Steps

1. Replace the `mouthOpen` React state with a stable mutable signal owned by
   `useCompanionAudio`, while preserving lifecycle state and reset behavior.
2. Thread the signal through the stage model and let `useMascotMotion` read it
   in the canvas RAF without a React effect bridge.
3. Stabilize runtime snapshot actions and the system-notice callbacks required
   by the TTS activation listener and proactive timer effects.
4. Add an executable deterministic contract check and include it in the Web
   build before the bundle step.

## Verification

- Run the new focused deterministic check.
- Run the existing speech playback lifecycle check.
- Run `npm --prefix Web run build` from the repository root; this is the full
  frontend debug-oriented build gate and must include the new check.
- Inspect the generated `Web/dist/index.html` timestamp after the build.
- Confirm the worktree diff contains no release, Startup, backend protocol, or
  persistence changes.

## Real-Run Plan

Use the deterministic module/contract check to exercise signal publication,
readback, clamping, and reset behavior without foreground UI automation. The
full Web build verifies type integration across the audio, stage, and canvas
surfaces. A foreground React Profiler/audio-quality pass is intentionally not
part of this background-silent update, so perceived lip-sync quality and exact
commit-rate improvement will remain a follow-up measurement risk.

## Startup Sync Plan

Not planned. The user requested debug verification only and explicitly
prohibited Startup replacement for this update. No Tauri executable is built,
so there is no eligible artifact to synchronize.

## Rollback / Follow-up Risks

- Roll back the signal propagation and restore the numeric `mouthOpen` prop if
  the canvas no longer closes the mouth after completion or interruption.
- The deterministic check cannot measure perceived animation quality or React
  commit counts; a later debug Profiler pass should confirm those metrics.
- `audioActive` and speech phase remain React state intentionally, so finite
  lifecycle renders at segment boundaries are expected.
- Native WGPU rendering does not consume this web-canvas signal and must remain
  behaviorally unchanged.

## Results

Changed:

- Added a production `mouthSignal` module with stable identity, bounded
  publication, direct readback, and explicit reset behavior.
- Replaced per-RAF `setMouthOpen` calls with signal publication and threaded
  the read-only signal through the stage into `useMascotMotion`.
- Removed the React-effect bridge for mouth amplitude; the existing canvas RAF
  now reads the signal directly while retaining its smoothing behavior.
- Memoized runtime snapshot actions independently of snapshot values and
  memoized the returned runtime binding, keeping action identities stable
  across snapshot updates and unrelated parent renders.
- Stabilized system-notice clear/show callbacks so TTS listener and proactive
  timer effects no longer receive a new callback solely because the parent
  rendered.
- Added `check:mouth-signal`, which executes the production signal module, and
  included it in the Web build chain without removing the existing render-sync
  gate.

Verified:

- `npm --prefix Web run check:mouth-signal` passed.
- `node --no-experimental-strip-types Web/scripts/check-mouth-signal.mjs`
  passed, proving the check does not rely on Node's native TypeScript stripping.
- `npm --prefix Web run check:speech-lifecycle` passed.
- `npm --prefix Web run build` passed again on Windows after the portability
  correction. The build ran
  TypeScript plus protocol, window-shell, render-sync, speech-lifecycle,
  mouth-signal, release-gate, Linux-compatibility, and core-boundary checks,
  then produced the Vite bundle successfully.
- The core-boundary check reported 28 allowlisted debt occurrences and no new
  violations.
- `Web/dist/index.html` was regenerated by the successful build; no Tauri or
  release artifact was produced.

Real-run result:

- The Node check executed the same production signal module used by
  `useCompanionAudio` and verified stable object/read-function identity,
  bounded values, independent instances, and deterministic reset behavior.
- The full frontend build type-checked the complete producer-to-canvas signal
  path. No foreground UI automation was used. Exact React commit reduction and
  perceived lip-sync quality remain unmeasured because they require a debug
  WebView Profiler/audio acceptance pass.

Startup sync result: not run; explicitly excluded by this update, and no Tauri
executable was built.

Problems encountered:

- Independent review found that the first check imported the production `.ts`
  file directly. That worked on the local Node 24 runtime but would fail on
  supported Node 20.19. The check now uses the workspace TypeScript compiler to
  transpile the production module into an exact temporary directory, imports
  it as JavaScript, and removes only that directory afterward.
- The Web build retained existing Vite warnings about the single large chunk
  and mixed static/dynamic imports of `commandBus` and Tauri webview modules.
  They do not fail this update and are outside its scope.
- The build script already contained the independently added render-sync gate;
  the mouth-signal gate was integrated without overwriting that work.

Remaining risks/follow-up:

- Run a later debug React Profiler comparison during a fixed-duration speech
  sample to quantify `MainWindow` commits before and after this update.
- Perform an audible/visual debug WebView pass for normal completion,
  interruption, voice disable, and multi-segment playback. The deterministic
  check cannot assess perceived motion quality.
- Lifecycle state still intentionally causes finite React renders at playback
  boundaries.

Commit: `perf(web): decouple lip sync from React renders`.
