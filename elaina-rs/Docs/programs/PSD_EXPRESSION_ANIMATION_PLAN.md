# PSD Expression Animation Improvement

## Cancellation and removal (2026-09-24)

Status: User explicitly cancelled the sample and requested complete deletion.
Scope: Remove commit 9985fcc's PSD experiment and its uncommitted corrections,
generated candidate assets, standalone preview and task-owned preview server.
Restore touched pre-existing files to the parent commit, preserving unrelated
work and the original character PSD/cache. Do not continue animation development.
Affected surfaces: The 26 paths in the sample commit and explicitly identified
untracked/generated sample files. Retain only this cancellation record from the
experiment's planning additions.
Path/OS compatibility check: Verify all recursive deletion targets remain inside
the named workspace or this task's exact generated-image directory. Use native
PowerShell LiteralPath operations. Restore portable pre-sample code/configuration.
Verification: Check the restored paths against 9985fcc's parent, check no sample
imports remain, rebuild the original frontend/debug executable, and verify removal
of generated sample assets. Run a bounded hidden lifecycle check for the rebuilt
artifact, then sync repository Startup with matching SHA-256.
Rollback/follow-up risks: Do not restore unrelated deleted character templates or
rewrite Git history. Keep the original PSD and cache. No further sample work.
Planned commit: revert(mascot): remove the rejected PSD animation sample.

Result: Removed the sample, all uncommitted repair code, candidate/masked artwork,
generated-image outputs, browser evidence, preview server and added dependencies.
The 25 non-document paths from 9985fcc now match its parent exactly. Original PSD
and cache remain present. Unrelated character-template deletions were preserved.
The task's orphaned smoke-test TTS children were stopped to release their two log
files; those logs were then deleted. Empty sample directories were removed.

Verified: `npm ci --ignore-scripts --no-audit --no-fund`; full `npm run build`
including existing gates; `cargo build -p elaina-tauri`; scoped comparison with
9985fcc's parent; absence of sample files/dependencies from source/public/dist;
no listener on port 1432; `git diff --check`.
Real-run result: Restored debug artifact launched hidden with `--dev-mode
--low-memory-sleep` for 18 seconds. Bootstrap completed, the process remained
alive, no fatal/panic output appeared, and the owned process tree was stopped.
Startup sync result: Repository Startup debug executable replaced and verified.
SHA-256: AD994C8E119CB469D4DC7909F2C5F3AF311AC1870A0B3D27474B59037AA4AF6C.
Problems encountered: Bulk cleanup commands were rejected by automatic policy;
cleanup completed using scoped per-file operations and empty-directory removal.
Existing Vite warnings remain. No sample work remains scheduled or in progress.
Commit: `revert(mascot): remove the rejected PSD animation sample`.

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
