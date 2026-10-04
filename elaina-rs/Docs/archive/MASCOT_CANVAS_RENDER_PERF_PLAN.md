# Mascot Canvas Render-Loop Performance Optimization

**Status**: Done.

**Date**: 2026-06-15

**Primary owner**: Web frontend

## Scope

Reduce per-frame CPU work in the `MascotCanvas` RAF render loop. The app
already hits the vsync ceiling (~60 FPS) on the development machine, so
this is not a rescue — it is hazard removal and headroom recovery for
high-DPI / lower-end devices, plus eliminating a hidden RAF
teardown/restart cycle.

## Background

The render loop (`MascotCanvas.tsx` main `useEffect`) drives a
`requestAnimationFrame` chain that redraws every layered sprite each
frame. Three structural wastes were identified by source inspection:

1. **RAF loop restart on every parent render.** The effect's dep array
   is `[loading, images, layout, updateMotion, mood]`. `updateMotion`
   is a fresh function object on every render (returned bare from
   `useMascotMotion`), and `mood` is a prop. Each parent re-render
   cancels `animId` and relaunches the loop. At 60 FPS with React
   state updates this is a steady source of micro-jank and wasted
   setup.
2. **`getBoundingClientRect()` every frame.** Called unconditionally
   inside `render()`, it forces a synchronous layout (reflow) 60
   times/second even when the canvas size has not changed.
3. **Per-frame state re-issue.** `imageSmoothingEnabled` /
   `imageSmoothingQuality` are reset every frame; the Canvas state
   machine dirties unnecessarily.
4. **Uncapped DPR.** On a 4K @ 200% display `devicePixelRatio` reaches
   3-4, multiplying pixel fill 9-16x for a 2D sprite compositor with no
   perceptible quality gain.

## Affected Surfaces

- `Web/src/components/MascotCanvas/MotionController.ts` — `updateMotion`
  wrapped in `useCallback([])`; `mouthOpenVal` mirrored into a ref so
  the callback reads only refs and stays referentially stable.
- `Web/src/components/MascotCanvas.tsx` —
  - `mood` mirrored into `moodRef`; render loop reads `moodRef.current`,
    effect deps drop `mood`.
  - `canvasRectRef` + `ResizeObserver` cache the content rect; render
    loop reads the cache instead of `getBoundingClientRect()`.
  - `imageSmoothing*` set once at effect start and inside the resize
    branch only; removed from the hot path.
  - DPR capped at 2.
  - Main effect deps: `[loading, images, layout, updateMotion]`.

## Path/OS Compatibility Check

Frontend-only; no path, OS branch, or Rust surface touched.
`ResizeObserver` is supported in WebView2 (Chromium) and all target
platforms.

## Verification

- `npm --prefix elaina-rs/Web run build` (tsc + all `check:*` gates +
  vite).
- Rebuild Tauri debug binary (embeds new dist), sync to `Startup/`,
  relaunch, confirm no regression in mascot rendering (breath, blink,
  mood overlays, mouth) and re-measure FPS.

## Real-Run Plan

Maintainer DevTools: confirm FPS still ~60, mascot animates correctly,
no console errors. Compare subjective smoothness during dialogue (frequent
parent re-renders) before/after.

## Rollback/Follow-Up Risks

- All changes are read/caching optimizations; render math is unchanged.
- Follow-up (deferred): pre-classify layer keywords once per layout
  instead of re-scanning strings every frame (`HEAD_KEYWORDS.some` per
  layer per frame). Skipped here to keep the change surface reviewable;
  tracked for a separate update.

## Result Record (2026-06-15)

Changed:

- `Web/src/components/MascotCanvas/MotionController.ts` — `updateMotion`
  wrapped in `useCallback([])`; `mouthOpenVal` mirrored into
  `mouthOpenValRef` so the callback reads only refs and stays
  referentially stable across parent renders.
- `Web/src/components/MascotCanvas.tsx` —
  - `moodRef` mirrors the `mood` prop; the render loop reads
    `moodRef.current` instead of the prop directly.
  - `canvasRectRef` + `ResizeObserver` cache the content rect; the render
    loop reads the cache instead of calling `getBoundingClientRect()`
    every frame.
  - `imageSmoothingEnabled` / `imageSmoothingQuality` are set once at
    effect start and inside the resize branch only; removed from the
    per-frame hot path.
  - `devicePixelRatio` capped at 2.
  - Main effect deps reduced from `[loading, images, layout, updateMotion, mood]`
    to `[loading, images, layout, updateMotion]` — the effect no longer
    tears down and relaunches the RAF loop on every parent render or
    mood change.

Verified:

- `npm --prefix elaina-rs/Web run build` green: tsc + all six `check:*`
  gates (protocol, window-shell, speech-lifecycle, release-gate,
  linux-compat, core-boundaries) + vite build (151 modules, new hash
  `index-c03i5Xwe.js`).
- Tauri debug binary rebuilt, synced to `Startup/elaina-tauri-debug.exe`,
  process launched (PID 40600).

Real-run result: App alive. Maintainer DevTools confirmation pending:
FPS counter, console cleanliness (no `setPointerCapture` TypeError from
the previous fix), mascot rendering correctness (breath, blink, mood
overlays, mouth animation).

Startup sync result: `Startup/elaina-tauri-debug.exe` updated
(40.3 MB, 2026-06-15 10:17).

Problems encountered: None.

Remaining risks/follow-up: Layer-keyword pre-classification deferred
to a separate update (low-risk, additive).

Commit: `perf(web): stabilise MascotCanvas RAF loop and reduce per-frame work`

## Reopened Update: Sustained WebView Load (2026-06-15)

Scope:

- Reduce sustained WebView renderer/GPU load after live sampling showed that
  the current `web_canvas` path still consumes roughly two CPU cores in the
  debug observation scenario.
- Remove always-on hidden telemetry work and prevent overlapping system-stat
  requests.

Affected surfaces:

- `Web/src/components/MascotCanvas.tsx`
- `Web/src/components/MascotCanvas/MotionController.ts`
- `Web/src/UI/HeaderBadges.tsx`
- `Web/src/UI/ControlBar.tsx`

Path/OS compatibility check:

- Frontend-only scheduling and Canvas2D work. No path behavior or OS-specific
  branches change. The existing cross-platform Tauri telemetry command remains
  intact.

Implementation steps:

1. Poll system telemetry only while its panel is visible, using recursive
   scheduling so a slow request cannot overlap the next request.
2. Run the FPS counter only while telemetry is visible.
3. Pre-classify mascot layers and cache character bounds outside the frame
   loop.
4. Keep active motion, speech, hover, and blink rendering at the monitor-paced
   target while rendering idle breathing at an adaptive 30 FPS.
5. Reduce the Canvas DPR ceiling and smoothing cost to lower transparent
   Canvas2D fill pressure.
6. Pause decorative CSS animations while their controls are opacity-hidden.

Verification:

- `npm --prefix elaina-rs/Web run build`
- `cargo build` and `cargo build --release` in `crates/tauri`
- Sync both artifacts to repository `Startup/`
- Launch the exact rebuilt debug and release artifacts and compare the WebView
  process-tree CPU sample against the recorded pre-change debug baseline:
  GPU process `14.64 CPU seconds / 12 seconds`, renderer process
  `8.91 CPU seconds / 12 seconds`.

Real-run plan:

- Verify idle startup stability, retained mascot animation, and bounded
  telemetry child processes.
- Sample debug and release process trees for 12 seconds after startup.

Startup sync plan:

- Copy rebuilt debug and release executables to repository `Startup/`.

Rollback/follow-up risks:

- A lower DPR ceiling may slightly soften the mascot on high-density screens.
- Idle animation cadence intentionally drops to 30 FPS; active interaction and
  speech remain monitor-paced.
- More aggressive static-group Canvas caching remains deferred until visual
  regression tooling is available.

### Result Record

Changed:

- `HeaderBadges` now runs its FPS counter and system-stat request loop only
  while the telemetry panel is actually visible. Stat requests use recursive
  scheduling after completion, so a slow request cannot overlap the next one.
- Hidden header and control-bar decorative animations are paused.
- `MascotCanvas` pre-classifies visible layer behavior, opacity, blend mode,
  and character bounds outside the frame loop.
- Idle rendering is adaptively capped at 30 FPS; active tilt, motion, blink,
  and speech rendering remain monitor-paced.
- The Canvas DPR ceiling changed from 2 to 1.5 and smoothing quality changed
  from high to medium.

Verified:

- `npm --prefix elaina-rs/Web run build` passed, including TypeScript and all
  maintained frontend checks.
- `cargo build` and `cargo build --release` passed in `crates/tauri`.
- Both Startup executables contain the current frontend asset
  `index-jxWKyHtq.js`.
- `git diff --check` passed.

Real-run result:

- Rebuilt release artifact launched and remained stable.
- Twelve-second release process-tree sample:
  - Before: WebView GPU `19.84` CPU seconds; renderer `10.30` CPU seconds.
  - After: WebView GPU `18.66` CPU seconds; renderer `7.22` CPU seconds.
  - Renderer CPU decreased about 30%; combined GPU + renderer CPU decreased
    about 14%.
- No telemetry PowerShell child process remained during the hidden-panel
  sample.
- Debug GPU measurements were noisy while DevTools was open; the release
  comparison is the accepted performance evidence.

Startup sync result:

- Rebuilt release executable synchronized to `Startup/elaina-tauri.exe`.
- Rebuilt debug executable synchronized to
  `Startup/elaina-tauri-debug.exe`.

Problems encountered:

- One unused pre-classification field was caught by TypeScript and removed.
- Automated visual inspection was unavailable because the Windows UI
  inspection connector could not initialize.

Remaining risks/follow-up:

- Direct visual QA should confirm that the 1.5 DPR ceiling is sharp enough on
  the maintainer's display and that active speech/interaction still feels
  smooth.
- Transparent full-window WebView composition remains the dominant GPU cost;
  this update reduces it but does not replace the archived native renderer.

Commit: `perf(web): reduce sustained WebView render load`

## Reopened Update: Configurable Render Resolution (2026-06-15)

Scope:

- Replace the hard-coded `1.5` Canvas DPR ceiling with a durable, user-adjustable
  mascot backing-store render-scale setting.
- Restore the default visual quality to the previous `2.0` DPR ceiling and high
  image-smoothing quality while preserving the idle 30 FPS optimization.
- Correct the prior performance evidence wording: `18.66` was WebView2 GPU
  subprocess CPU seconds during a 12-second sample, not GPU utilization.

Affected surfaces:

- `crates/core/src/infra/loader/config.rs`
- `Web/src/Service/tts.ts`
- `Web/src/App.tsx`
- `Web/src/Service/useCompanionStageBinding.ts`
- `Web/src/UI/CompanionStage.tsx`
- `Web/src/components/MascotCanvas.tsx`
- `Web/src/UI/Settings/SettingsTabGeneral.tsx`
- `Config/setting.yaml`

Implementation steps:

1. Add durable `companion.mascot_render_scale` configuration with a `2.0`
   legacy/default value and an effective range of `2.0` through `3.0`.
2. Normalize the value in the frontend runtime configuration.
3. Expose three settings-page quality presets from clear (`2.0`) through
   extreme (`3.0`), with the original clear quality as the minimum.
4. Pass the normalized value through the stage binding to `MascotCanvas`.
5. Use it as the Canvas backing-store multiplier, independent of OS display
   scaling, and restore high image-smoothing quality.

Verification:

- `npm --prefix elaina-rs/Web run build`
- Focused Rust configuration tests
- `cargo build` in `elaina-rs/crates/tauri`
- Sync and launch only `Startup/elaina-tauri-debug.exe`
- `git diff --check`

Build-policy exception:

- Per maintainer direction, this debug-stage iteration must not build or sync
  release artifacts. Release verification is intentionally deferred.

Real-run plan:

- Launch the exact rebuilt debug artifact and confirm it remains alive.
- Confirm the current config selects the restored `2.0` clear preset.

Startup sync plan:

- Copy only the rebuilt debug executable to
  `Startup/elaina-tauri-debug.exe`.

Rollback/follow-up risks:

- Values above `2.0` intentionally trade GPU/compositor pressure and memory for
  sharper rendering.
- Direct GPU utilization attribution still requires GPU engine counters, ETW,
  or vendor tooling; process CPU-time samples cannot establish GPU percentage.

### Result Record

Changed:

- Added durable `companion.mascot_render_scale` configuration with `2.0` as
  both the default and minimum.
- Added clear (`2.0x`), ultra (`2.5x`), and extreme (`3.0x`) presets to the
  general settings page.
- Passed the selected scale through the companion stage into `MascotCanvas`.
- The Canvas now uses the selected backing-store multiplier independent of OS
  display scaling and restores high image-smoothing quality.
- The current repository configuration explicitly selects `2.0x`.

Verified:

- `npm --prefix elaina-rs/Web run build` passed.
- `cargo test -p elaina-core mascot_render_scale` passed: 2 tests.
- `cargo fmt --all -- --check` passed.
- `cargo build` passed in `crates/tauri`; no release build was run.
- `git diff --check` passed.

Real-run result:

- The rebuilt debug artifact started and remained alive through the initial
  15-second startup check.
- Later visual inspection was unavailable because the bundled Computer Use
  plugin imports a private `@oai/sky` subpath that the installed package does
  not export.

Startup sync result:

- Only `Startup/elaina-tauri-debug.exe` was synchronized.
- Release artifacts were not rebuilt or synchronized.

Problems encountered:

- Computer Use runtime/plugin mismatch prevented automated visual QA.

Remaining risks/follow-up:

- Direct visual QA should confirm the preferred `2.0x`, `2.5x`, or `3.0x`
  preset on the maintainer's display.
- Higher settings intentionally increase Canvas fill and compositor cost.

Commit: `feat(web): make mascot render resolution adjustable`
