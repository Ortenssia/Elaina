# PSD Expression Animation Improvement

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
