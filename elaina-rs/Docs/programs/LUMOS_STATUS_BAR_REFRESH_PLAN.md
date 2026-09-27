# Lumos Status Bar Refresh Plan

Status: implemented; visual acceptance pending on Windows (2026-09-27)

## Planning record

Scope:
Redesign the companion top status bar (`Web/src/UI/HeaderBadges.tsx`, shown
above the character as "旅程羁绊 / status / ✦ Lumos / layout / telemetry") so
it reads as one coherent Lumos glass capsule instead of five unrelated pills.
Visual and interaction polish only; no protocol, settings, or backend change.

Design:
- One glass capsule with hairline dividers between segments and a faint gold
  top highlight; segments keep their own hit targets.
- Bond segment: a small circular meter (0–100 intimacy, matching the backend
  clamp) around a star glyph, plus the numeric value.
- Status segment: a coloured status dot (per-state accent via a CSS custom
  property) with a soft halo; active states (recording, transcribing,
  thinking, synthesizing, speaking) add a ripple. During engine preparation the
  segment shows a thin progress track (`done/total`).
- Lumos, layout and telemetry controls become compact icon/text buttons inside
  the capsule with shared hover/focus-visible styling.
- Telemetry card: FPS headline plus labelled meter bars for CPU, RAM and each
  GPU, coloured by load (calm < 60 %, warm < 85 %, hot ≥ 85 %).
- Honour `prefers-reduced-motion`: ripples, shimmer and transitions are
  disabled.

Contracts preserved:
- The status element keeps `role="status"`, `title` diagnostics and
  `data-engine-preparation`; its text still contains `准备失败` / `准备中 n/m`
  (exercised by `scripts/check-loading-readiness.mjs`).
- `aria-label="打开 Lumos 手记"` on the Lumos button and all props unchanged.
- Interactive elements stay `.pointer-events-auto` so `DraggableWrapper`
  hit-region registration and native click-through keep working.
- Telemetry polling stays demand-driven (only while the card is visible).

Affected surfaces:
`Web/src/UI/HeaderBadges.tsx`, new `Web/src/UI/HeaderBadges.css`.

Path/OS compatibility check:
CSS/TSX only; no paths or OS-specific behaviour. `backdrop-filter` already in
use on WebView2 and WebKitGTK; the capsule keeps an opaque-enough fallback
background when blur is unsupported.

Implementation steps:
1. Move status-bar styling into `HeaderBadges.css` with state accents as CSS
   variables.
2. Rebuild the markup as one capsule; keep existing state/polling logic.
3. Add meter bars to the telemetry card.

Verification:
- `tsc` type check of the Web project.
- `vite build` of the Web project.
- Static gates that do not require the native shell.
- Headless render of the component in each status state for a visual check
  (screenshots), since pixel layout is not provable by background evidence.

Real-run plan:
Rebuild `Web/dist` and the debug Tauri shell on Windows, launch from the
repository `Startup` launcher and look at the bar through idle → thinking →
speaking and with the telemetry card pinned.

Startup sync plan:
Windows debug build + copy to `Startup/elaina-tauri-debug.exe` after the user
rebuilds (not possible from the Linux verification environment).

Rollback/follow-up risks:
Single-component visual change; revert the commit to roll back. Perceived
visual quality and animation feel remain for user acceptance.

## Result record (2026-09-27)

Changed:
- `HeaderBadges.tsx` rebuilt as one `lumos-bar` capsule (bond ring, status
  dot with per-state accent and ripple, preparation progress track, shared
  control buttons with `aria-pressed`) and a telemetry card with load-coloured
  meter bars. State, polling and props are unchanged.
- New `HeaderBadges.css` holds the styling; state accents are CSS variables
  keyed by `data-state`; `prefers-reduced-motion` disables motion.
- Status labels dropped the leading `✦` (the status dot replaces it); the
  preparation text is unchanged apart from that prefix.

Verified (Linux, Node 22, fresh `npm ci` from the public registry):
- `tsc` passed.
- `check:protocol`, `check:window-shell`, `check:render-sync`,
  `check:release-gate`, `check:linux-compat`, `check:core-boundaries`,
  `check:settings-boundary` passed.
- `vite build` passed.
- `scripts/check-loading-readiness.mjs` with headless Chromium
  (`ELAINA_TEST_BROWSER` wrapper adding `--no-sandbox`): `passed: true`,
  including "failed readiness has diagnostic and no opening" and
  "preparation uses existing badge after skip".
- Headless Chromium screenshots of ready / thinking (layout editing) /
  speaking / recording / error / preparing 2/4 and of the pinned telemetry
  card with mocked stats were reviewed; the card background was made more
  opaque after review.

Real-run result: not run; requires the Windows WebView2 shell.

Startup sync result: not performed; the verification environment cannot
build the Windows executable. After rebuilding on Windows, copy
`target/debug/elaina-tauri.exe` to `Startup/elaina-tauri-debug.exe`.

Problems encountered:
- `Web/package-lock.json` resolves from `registry.npmmirror.com`, which the
  verification environment cannot reach; a scratch copy was pointed at
  `registry.npmjs.org`. The repository lockfile is unchanged.

Remaining risks/follow-up:
- Perceived look inside the real transparent window over arbitrary desktops,
  WebView2 font rendering and animation feel are unverified.

Commit: see git history ("feat(ui): unify the Lumos status bar into one glass capsule").
