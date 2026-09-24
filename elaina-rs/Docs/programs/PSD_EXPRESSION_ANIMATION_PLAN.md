# PSD Expression Animation Improvement

## Reopened: rigged PSD sample (2026-09-24)

Status: Implementation authorized by the user after reviewing the PSD/PixiJS
sample proposal. This record explicitly reopens the completed program for a
single-outfit experiment.

Scope: Build a working sample for the existing casual outfit (private clothing,
model name `私服`). Preserve the source PSD and original mouth/eye textures.
Create separate, reference-guided candidate facial sprites; implement explicit
part bindings, bounded head rotation, eye masks, mouth selection, secondary
hair movement, and replayable actions. Ship a standalone preview using the same
renderer as the desktop integration. Keep other outfits on the existing Canvas
path and expose an explicit fallback if GPU initialization fails.

Affected surfaces: Web mascot renderer and its event binding, a small pure
TypeScript animation runtime, a sample preview entry, package/build scripts,
the PSD sample packaging tool, and local outfit sample resources. Local artwork
stays under the existing ignored Characters asset tree; reproducible packaging
and sample binding configuration are versioned. Do not distribute user artwork
by changing the repository's asset ignore policy.

Path/OS compatibility check: Derive source and output roots from the repository,
script location, or CLI arguments. Browser/PixiJS code uses WebGL, with detected
support and a documented degraded Canvas fallback. Keep per-frame work local to
the Web renderer. Preserve the existing Tauri resource and render-object/hit
region interfaces. No hard-coded machine paths in production code.

Implementation steps:
1. Audit the original composite and layers, preserve the originals, and create
   explicitly labeled image-generation candidates for missing eye/mouth art.
2. Package a named sample with validated layer coordinates, semantic bindings,
   reference bounds, masks, pivots, and facial texture alternatives. Missing
   local source art must be reported without breaking unrelated app builds.
3. Implement a pure, deterministic animation clock and action scheduler with
   unique event identities, smooth interruption, bounded parameters and
   independent speech, expression, gaze, and gesture contributions.
4. Implement PixiJS rendering with authored draw order, transform-aware hit
   regions, texture cleanup, asynchronous lifecycle cancellation, and a clear
   compatibility fallback. Integrate the sample outfit into the current stage.
5. Provide an interactive preview for the six proposed states, action replay,
   pause/step, manual controls, debug overlays, and original/sample comparison.
6. Verify the package, runtime transitions and built browser entry, then build
   the frontend and Tauri debug artifact, smoke it, and sync repository Startup.

Verification: Focused Node tests for repeated actions, interruption, speech
settling, finite bounds and different clock steps. Asset integrity checks for
all referenced files. Background browser harness when available for actual
WebGL initialization, frame advancement, teardown and hit testing. Run the
frontend build (including existing gates), git diff --check, and debug build.

Real-run plan: Exercise the built sample entry with a background browser, using
deterministic inputs and exported diagnostics. Run the exact rebuilt debug
executable hidden from the project root and collect startup/health evidence;
stop only the process started by this task. Foreground visual acceptance and
perceived quality remain unverified until explicitly requested by the user.

Startup sync plan: Copy only the verified debug executable to repository-root
Startup/elaina-tauri-debug.exe and compare SHA-256. Keep the release artifact.

Rollback/follow-up risks: New candidate art may need stylistic revision; do not
claim artist acceptance. A layered PSD supports only bounded frontal movement.
WebGL masking/blend behavior must be checked against the original composition.
Retain the existing renderer for unsupported/missing sample resources. Large
turns and complex arm poses remain outside this sample.

Planned commit: feat(mascot): add a rigged PSD animation sample.

### Sample result (2026-09-24)

Changed: Added PixiJS 8.21.0 and a single-outfit renderer with explicit part
bindings, shared head pivot, anchored neck deformation, root-preserving hair
meshes, eye clipping, facial texture selection and alpha/triangle-aware click
testing. A pure TypeScript runtime handles bounded poses, independent eyes,
speech smoothing, replayable action identities and continuous interruption.
The companion stage selects this renderer only for the casual PSD; other
outfits retain Canvas, and failed sample initialization/context loss reports
degraded support before Canvas fallback. Motion revisions also allow the
existing Canvas path to replay equal consecutive action names.

Added a separate `mascot-preview.html` build entry with original-art comparison,
portrait/full-body framing, five persistent state presets plus pointer-driven
attention, six one-shot actions, pause/step/speed, pose controls, debug overlays,
and local-only audio playback. The same runtime and GPU renderer power the
desktop sample and preview. Runtime diagnostics stay in the preview test entry.

Local assets: Preserved the source PSD and cache. Built-in imagegen produced a
six-cell reference-guided atlas; a refinement removed extra crease strokes and
glossy lip details. `package_facial_atlas.py` checks real alpha and cell margins,
then crops without repainting pixels. The selected atlas, six PNG candidates,
provenance and prompt record are in the outfit's ignored `animation-sample/`
directory. The versioned profile and build preparation tool package 23 original
layers and six facial candidates into an ignored Web public directory. A clean
checkout without user artwork reports the sample as unavailable; it does not
silently distribute or invent character assets.

Verified:
- `npm --prefix elaina-rs/Web run check:mascot-sample`: repeated same-name
  actions, duplicate identity, interruption continuity, independent wink,
  speech stop, bounded invalid inputs, pause/resume and 30/60/144 Hz comparisons.
- `npm --prefix elaina-rs/Web run build`: TypeScript, existing protocol,
  render-sync, speech, mouth, release, platform and boundary gates, Vite build.
- `npm --prefix elaina-rs/Web run smoke:mascot-sample`: built dist entry in
  background Chromium 151.0.7922.34 (existing Playwright browser revision 1234) using
  WebGL/SwiftShader. Verified frame advancement, pause, replay, closed-eye and
  open-mouth texture selection, transformed click regions, reload and explicit
  context-loss degradation. No page errors. The browser executable was selected
  with `PLAYWRIGHT_CHROMIUM_EXECUTABLE`; the script also supports Playwright's
  normally installed Chromium. Install it with `npx playwright install chromium`
  on a machine without a browser.
- PNG alpha audit: all six candidate files have transparent pixels and
  nonempty foreground; profile references and original layer geometry validated.
- `cargo build -p elaina-tauri`: debug build passed after the final frontend
  rebuild. `git diff --check`: passed for this update.

Real-run result: Windows exact debug executable launched with `--dev-mode
--low-memory-sleep`, hidden and rooted at the repository, for 18 seconds.
`Bootstrap complete` was observed; the owned process remained alive with no
fatal/panic output, and only that process was stopped. Low-memory mode avoids
opening the desktop UI; this verifies native lifecycle, not WebView animation.
The separate background browser smoke verifies the built animation entry.
Evidence is stored under ignored `diagnostics/psd-sample/` (JSON traces, logs,
and rendered snapshots). Foreground visual acceptance, real audible lip timing
and non-Windows WebViews are not claimed as verified.

Startup sync result: Copied the verified debug executable to repository-root
`Startup/elaina-tauri-debug.exe`. SHA-256:
`F545D297BE2D6BC9A97532C7F79656C2996A58AC8EBA2E8CCDE862C49726704E`.
The release executable was not replaced.

Problems encountered: The first image-generation request did not return and
was terminated; a simpler retry and one targeted edit succeeded. The first
browser fixture sent HTTP headers before a missing-file read settled; fixed
the fixture and reran successfully. A tool-host output interruption required
rerunning the final smoke with a persisted log. Existing Vite mixed-import and
large-chunk warnings remain. Concurrent, unrelated companion-memory work was
present in the shared worktree; it is not part of this update's commit.

Remaining risks/follow-up: Generated facial artwork is a candidate, not visually
accepted final art. Movement is limited to frontal, small-angle poses. Only one
outfit is rigged. The local-only asset package must be prepared again after art
changes. The old generic painted cavity/eyelid fallback has not been restored;
missing optional artwork uses the original mouth pixels. Large head turns,
phoneme-specific lips and authored arm gestures are outside this experiment.

Try the sample: `npm --prefix elaina-rs/Web run build`, then
`npm --prefix elaina-rs/Web run preview -- --host 127.0.0.1 --port 1432` and open
`http://127.0.0.1:1432/mascot-preview.html`. In the rebuilt desktop application,
select the casual outfit (private clothing) through the existing wardrobe.

Commit: `feat(mascot): add a rigged PSD animation sample`.

## Original implementation (2026-09-23)

Status: Implemented on 2026-09-23. Foreground visual acceptance remains open.

## Scope

Improve the active Web Canvas renderer's expression and idle animation for all
12 existing layered PSD outfits. This is an additive sprite-layer update. It
does not introduce Cubism as a runtime or asset dependency and does not claim
to produce a Cubism model.

## Pre-implementation record (2026-09-23)

Affected surfaces: `Web/src/components/MascotCanvas/MotionController.ts`,
`Web/src/components/MascotCanvas/MascotDrawing.ts`, and
`Web/src/components/MascotCanvas.tsx`. The existing speech mouth signal and
character layout contracts remain unchanged.

Path/OS compatibility check: The renderer operates on already resolved PSD
cache layers and Canvas2D. No absolute paths, new platform calls, or asset
format changes are planned. Missing eye, brow, or mouth layers retain the
existing rendering behavior.

Implementation steps:

1. Add smoothed expression and gaze state to the local animation controller.
2. Use existing iris and brow layers for restrained gaze and emotion poses.
3. Improve closed-mouth mood expression while preserving speech-driven mouth
   animation and authored PSD layer order.
4. Keep effects bounded by the face size so every existing outfit remains
   usable, including outfits with different layer crop dimensions.

Verification: Run the frontend build and existing render/speech checks. Add a
focused deterministic animation check only if it verifies behavioral
invariants that the existing checks cannot cover. Rebuild the Tauri debug
application, run its exact artifact in a background-silent lifecycle smoke,
and record observed results. Perceived animation quality requires a separate
foreground visual acceptance pass and will remain unverified here.

Real-run plan: Launch the rebuilt debug application hidden with the documented
project root, observe its health/logs for a bounded interval, and stop only the
process started for this check.

Startup sync plan: After a successful debug build and smoke, copy the verified
debug executable to repository-root `Startup/elaina-tauri-debug.exe` via the
documented project path. Do not change the release executable.

Rollback/follow-up risks: Restore the prior Canvas motion/drawing functions if
the layer transforms create visible artifacts. Existing PSDs provide only one
eyelash/eye and mouth pose, so the sprite renderer cannot achieve full
Live2D-grade closed-eye or head-turn deformations without new art.

## Result record (2026-09-23)

Changed: Added smoothed emotion poses for every mood in
`Characters/Elaina/Clothing/expressions.yaml`; restrained iris gaze, asymmetric
brow and eye poses, a closed-mouth expression drawing path, a more legible
blink line, and gentler front/back hair movement. The existing PSD stack and
speech-driven open-mouth path remain intact.

Verified: `npm --prefix elaina-rs/Web run build` passed, including the existing
render, speech-lifecycle, mouth-signal, protocol, boundary, compatibility, and
release checks. A Node assertion verified finite and bounded poses for all
15 configured moods and the required facial layers in all 12 PSD cache layouts.
`cargo build -p elaina-tauri` passed. `git diff --check` passed.

Real-run result: On Windows, the exact rebuilt debug executable was launched
hidden from the project root with `--dev-mode` for 16 seconds. WebView2 user
data setup and `Bootstrap complete` were observed, the process remained alive,
and the captured stdout contained no fatal/panic/error line. The started
process was stopped. This confirms startup and packaged frontend loading; it
does not prove perceived animation quality or every expression frame.

Startup sync result: Copied the verified debug executable to repository-root
`Startup/elaina-tauri-debug.exe`. SHA-256 matched the built artifact. The
release executable was not changed.

Problems encountered: Cubism Editor 5.3.04 was installed and launched, but it
does not provide an official headless rigging/export path. The user selected
the PSD animation route for this update. Its independent editor trial did not
produce a `.cmo3` or `.moc3` model.

Remaining risks/follow-up: Foreground perception, particularly the drawn
closed-eye and mouth shapes at small display sizes, needs user visual review.
The existing PSD facial art limits large head turns and elaborate lip shapes.

Commit: `feat(mascot): smooth PSD expressions and gaze`.

## Mouth artwork correction (planned 2026-09-23)

Scope: Correct the reported mismatch between speaking mouth animation and the
authored illustration. The current renderer fades out the PSD mouth at a low
audio level and draws a generic procedural cavity. The new resting expression
path also replaces the PSD mouth with generated geometry. The same
artwork-native requirement applies to the added eyelid line and generated mood
decorations. These synthetic strokes and overlays will be removed from the
character drawing path.

Affected surfaces: `Web/src/components/MascotCanvas.tsx`,
`Web/src/components/MascotCanvas/MascotDrawing.ts`, the mouth-only pose fields
in `Web/src/components/MascotCanvas/MotionController.ts`, and
`Tool/image/psd/generate_cache.py`. Audit found that the Bookstore mouth cache
includes a one-pixel alpha outlier at the PSD canvas corner, expanding its
layout to 656×1105 around a roughly 16×8 mouth. Regenerate that local cache
after fixing its crop. The speech signal and PSD cache format remain unchanged.

Path/OS compatibility check: Canvas2D drawing of the already loaded mouth PNG
is portable. The cache generator must use its existing NumPy/Pillow stack,
without adding a dependency. No paths, OS adapters, provider contracts, or
PSD sources change.

Implementation steps: Keep the original mouth layer visible at every speech
amplitude, apply only bounded source-image transforms around its authored
center, remove synthetic mouth, eyelid, and mood-overlay drawing, and retain
the eye/brow/hair transforms that deform existing artwork pixels. For an
abnormally broad mouth crop, discard tiny detached alpha islands and retain
the dominant authored mouth component; leave normal mouth crops unchanged.

Verification: Re-run the frontend build and its speech/render checks, validate
all 12 cache layouts contain a mouth layer, verify the Bookstore crop against
the PSD's dominant mouth pixels, rebuild the debug executable, run
the exact artifact hidden from the project root, and confirm the final
rendering path contains no synthetic mouth geometry. Inspect the code path for
0, intermediate, and maximum speech values. Visual quality remains a separate
foreground acceptance question.

Real-run plan: Background-silent debug executable startup with captured boot
and error logs; stop only the launched process.

Startup sync plan: Copy the verified debug executable to the repository-root
Startup debug target and compare SHA-256. Do not replace the release build.

Rollback/follow-up risks: The PSDs provide one mouth pose each. Source-only
scaling preserves the original artwork but limits the visible degree of mouth
opening. Mood decorations disappear until matching source artwork exists.
Rich lip sync requires artist-authored additional mouth sprites or a proper
deformable model; generic painted cavities must not return as a hidden fallback.

## Mouth artwork correction result (2026-09-23)

Changed: The PSD mouth PNG remains visible at rest and throughout speech. Audio
amplitude applies only a bounded vertical scaling of the original pixels around
the original layer center; no procedural cavity, replacement resting mouth,
painted eyelid line, or mood symbol is drawn. Removed now-unused synthetic
mouth pose fields. The PSD cache generator filters tiny detached alpha islands
only when a mouth layer has an implausibly broad crop. Regenerated the Bookstore
local cache from its source PSD: its mouth layout shrank from 656×1105 to 46×38
without moving its authored visible mouth.

Verified: `npm --prefix elaina-rs/Web run build` passed with its existing
render/speech/protocol checks. A Node assertion checked rest, intermediate,
and full speech transforms for all 12 outfits: mouth x, width, and center stay
fixed and vertical growth is bounded. `python -m py_compile
Tool/image/psd/generate_cache.py` passed. Source-PSD alpha audits showed only
Bookstore needed detached-island correction (72 mouth pixels versus one corner
pixel); all other outfit crops remain unchanged. After regeneration, all 12
mouth cache PNG dimensions matched their layouts and every mouth rectangle lay
within its face rectangle. `cargo build -p elaina-tauri` and `git diff --check`
passed.

Real-run result: On Windows, launched the exact rebuilt debug executable
hidden from the project root with `--dev-mode` for 16 seconds. The process
remained alive, `Bootstrap complete` appeared in stdout, and stderr was empty;
then stopped only the launched process. This confirms startup and packaged
frontend loading, not the perceived animation or audible synchronization.

Startup sync result: Copied the rebuilt debug executable to repository-root
`Startup/elaina-tauri-debug.exe`; SHA-256 matched the built artifact. The release
executable was not changed.

Problems encountered: The Bookstore source PSD contains one alpha pixel at the
far canvas corner. The existing alpha-based crop included that pixel and
created an oversized mouth layer. Its generated cache is ignored by Git, so
this workspace's cache was rebuilt; other workspaces regenerate it through the
updated script when requested.

Remaining risks/follow-up: Foreground perceived quality and lip/audio timing
were not visually or audibly accepted in this background verification. Each
outfit has only one authored mouth pose; distinct phoneme shapes require new
artist-authored source art or a rigged model.

Commit: `fix(mascot): preserve authored PSD mouth during speech`.
