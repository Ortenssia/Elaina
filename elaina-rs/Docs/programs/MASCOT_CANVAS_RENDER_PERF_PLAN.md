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
