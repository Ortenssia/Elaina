# Companion Display Switch Layout Plan

## Status

Complete for the display-layout scope — 2026-10-02. Browser and exact-artifact
native layout verification passed; the broader reliability smoke remains
blocked in the untouched Code harness initialization.

## Problem and scope

The Lumos status bar uses a fixed top origin while the character, chat, and
controls use bottom origins. A desktop height change therefore alters the
status bar's distance from the character. The desktop rebase helper also assumes
bottom origins, so entering a desktop spanning monitors moves the bar vertically.

Unify the status bar with the scene's bottom origin while keeping its initial
top placement and independently edited offsets. Preserve existing preferences
and migrate their origin using the last saved layout viewport. No backend,
monitor configuration, or character asset changes are required.

## Implementation

1. Persist a stable status-bar anchor height alongside the existing layout
   viewport preference. Legacy preferences use their saved viewport height;
   new preferences use the initial companion viewport height.
2. Calculate the status bar's base rectangle from the current height minus that
   stable height. Reset establishes a fresh anchor for the current viewport.
3. Extend the existing executable companion-window fixture to cover expansion,
   dual-to-single height changes, repeated switches, reload, legacy preferences,
   and user-edited offsets. Check actual React bounding rectangles and storage.
4. Exercise the same relative-position contract through a real WebView/native
   resize on the existing private-desktop Tauri fixture.

## Compatibility and recovery

Keep existing layout offsets, zoom, and scene-position storage keys and shapes.
An optional positive finite anchor-height field extends the viewport preference.
Invalid storage falls back to the current viewport. Use browser/native logical
coordinates and existing DPI rebasing; no Windows-specific production branch.
Existing off-screen widget recovery remains active when a layout cannot fit.

## Verification and real run

- `node Web/scripts/check-companion-window.mjs`: production React fixture in
  headless Edge with isolated preferences and mocked monitor/native IPC.
- `npm --prefix Web run build`: TypeScript, repository gates, production assets.
- `cargo check --workspace` and Debug build through
  `scripts/deploy-debug.ps1 -NoRestart -SkipWeb` after the full Web build.
- Build `Web/scripts/build-native-companion-layout-fixture.mjs` and execute
  `scripts/check-native-companion-layout.py` against the rebuilt Debug artifact
  on a private Windows desktop. Native viewport resize represents the geometry
  change without disconnecting the user's physical displays.
- Exact deployed Startup executable reliability smoke and SHA-256 parity.
- `git diff --check`, task-only commit, and `git push`.

## Startup sync and rollback

Deploy the verified Debug executable to the repository-root
`Startup/elaina-tauri-debug.exe` through the versioned deployment script.
Rollback is a revert and Debug rebuild. Existing independent off-screen
recovery can still change separation when the whole arrangement cannot fit;
physical monitor disconnect and foreground visual quality are not claimed by
the background fixtures.

## Results

- Changed: `CompanionStage.tsx` now derives the status bar from the same bottom
  origin as the other scene widgets. A stable `badgesAnchorHeight` extends the
  existing viewport preference. Legacy viewport height, independently edited
  offsets, zoom, and scene position are retained; malformed viewport metadata
  cannot discard those preferences. Reset establishes the current anchor.
- Browser verification: `node Web/scripts/check-companion-window.mjs` passed
  against production React components in hidden Edge. It covers initial top
  placement, negative-origin desktop expansion, custom zoom/offsets, shrinking
  from 3840x1400 to 1920x900, restoration, repeated switches, reload, legacy
  dual-screen preferences loaded on the smaller screen, invalid metadata, and
  reset/reload stability. Existing alpha interaction, gesture, DPI rebase,
  capture, rejected-native-operation, and StrictMode checks also pass.
- Build verification: the final `npm --prefix Web run build` passed all gates
  and generated the production bundle. `cargo check --workspace` passed, and
  `scripts/deploy-debug.ps1 -NoRestart -SkipWeb` completed the Debug build and
  Startup deployment. Existing dynamic-import/chunk warnings and an unrelated
  agent outcome dead-code warning remain non-blocking.
- Real-run result: `build-native-companion-layout-fixture.mjs` followed by
  `check-native-companion-layout.py` passed against the exact deployed Startup
  executable on a verified private Windows desktop. The real WebView ran at
  DPR 2; native height changed from 1000 to 800 logical pixels, then returned
  to 1000. Status bar/character separation stayed at (-69, -225), including
  remount on the smaller viewport. Edited offsets did not change. Loading
  stayed bounded, saved desktop restoration was deferred correctly, and
  off-screen layout recovery remained stable. Native process exited 0.
- Startup sync result: build and deployed executable have SHA-256
  `A85C856D8B6CBB42C69013A76D71CA06B64B12D52D90B21BBC3D8A46E84BC137`.
  The versioned script kept the previous Debug file and stopped the running
  Startup copy for replacement. `-NoRestart` kept verification in the
  background; the launcher is ready for the next user start.
- Exact-artifact reliability smoke: the prerequisite-configured rerun failed
  after 66.537 seconds with `Harness protocol request timed out: initialize`
  in managed Code harness acceptance. No backend or Code harness source was
  changed in this task. The complete smoke is not reported as passing; the
  same Startup artifact passed the dedicated real Tauri layout fixture.

## Problems encountered

- The original expansion regression reproduced a status-bar screen Y change
  from 85 to -212 while character screen coordinates remained unchanged.
- The original browser fixture's real viewport was narrower than its simulated
  desktop. After expansion the character canvas was outside the real viewport,
  so IntersectionObserver correctly suspended painting and alpha interaction.
  The fixture now provides a real viewport containing the simulated desktop.
- The reset check initially expected top placement inside an uncovered corner
  of the staggered monitor union. Existing off-screen recovery correctly moved
  it onto the monitor. The assertion now checks the settled placement across
  reload, while still checking the editable reset origin separately.
- The first full reliability smoke failed because the newer Code harness
  acceptance requires `ELAINA_CODE_HARNESS_FIXTURE_ROOT`. The rerun used the
  existing pinned installations and native tool paths; no product code change
  or dependency installation was needed for that prerequisite. It then failed
  at the Code harness native initialization timeout described above. Repairing
  that independent integration is outside this display-layout change.

## Remaining risks

Physical display disconnection and foreground visual acceptance were not
performed. Headless simulated monitor geometry and actual private-desktop
native viewport changes verify the coordinate/persistence contract. Existing
per-widget recovery may still adjust separation when the saved arrangement
cannot fit the remaining visible area. Full application reliability acceptance
has an unresolved managed Code harness initialization timeout.

## Commit

`fix(companion): preserve status bar position across display changes`.
