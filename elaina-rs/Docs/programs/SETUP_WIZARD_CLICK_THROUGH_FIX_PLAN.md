# Setup Wizard Click-Through Fix

Status: complete (2026-10-16); foreground click acceptance pending the user.

## Problem

On a fresh checkout the first-run Setup Wizard opens inside the transparent
`desktop_overlay` companion window, but it does not respond to the mouse. The
native pointer loop in `crates/tauri/src/lib.rs` makes the window ignore cursor
events unless a registered hit region is under the pointer. Settings, the
Stardust platform and the loading screen mark the window as a full-screen
overlay through `useToolbarRenderSync(isFullScreenOverlay)`. The wizard does not
(`App.tsx`: `isFullScreenOverlay: showSettings || showPlatform || loadingVisible`).
Its `pointer-events-auto` wrapper is CSS only, so clicks pass through to the
windows behind it. The user cannot finish or skip the wizard.

## Plan

Scope: treat the visible first-run wizard as a full-screen overlay so the
existing full-viewport interactive region is registered while it is open.

Affected surfaces: `elaina-rs/Web/src/App.tsx` only. No protocol, settings,
capability or Rust change.

Path/OS compatibility check: no paths; uses the existing cross-platform
toolbar render-object sync. `normal_window` and `diagnostic_safe` modes are
unaffected.

Implementation steps:
1. Compute `showWizard` from `wizard.loading` / `wizard.completed` before the
   companion stage binding and include it in `isFullScreenOverlay`.

Verification: `npm --prefix elaina-rs/Web run build` (all gates), then
`elaina-rs/scripts/deploy-debug.ps1`.

Real-run plan: the user reruns `Startup/elaina-tauri-debug.exe` on the
unfinished first run and confirms the wizard buttons respond. Pointer
interaction is a foreground behavior and is not proven by background checks.

Startup sync plan: deploy the debug build through `deploy-debug.ps1`.

Rollback/follow-up risks: while the wizard is open the whole window captures
the pointer (same as Settings); that is the intended modal behavior.

## Result Record

Changed: `App.tsx` computes `showWizard` before the companion stage binding and
includes it in `isFullScreenOverlay`; the later duplicate declaration was removed.
Verified: `deploy-debug.ps1 -NoRestart` passed: Web build with all npm gates,
`cargo build -p elaina-tauri` (debug), and an embedded-bundle check.
Real-run result: not yet confirmed. The user reported the original freeze
(wizard step 4/6 did not respond); clicking the wizard is a foreground check.
Startup sync result: deployed (`Startup/elaina-tauri-debug.exe`; previous build kept).
Problems encountered: none in the build; the existing `Unsupported` dead-code warning remains.
Remaining risks/follow-up: other transparent-window modals should register hit
regions or use the full-screen overlay flag.
Commit: `Make the first-run setup wizard clickable in the overlay window`.

## Follow-Up: Compact Wizard And Vendor-Neutral Media Defaults (2026-10-16)

Status: complete; foreground acceptance pending the user. User report after the first fix: the wizard covers the
whole screen with a dark backdrop and cannot be moved aside; the character and
wardrobe do not load; vision/ASR show models absent from the user's gateway.

Findings:
- `SetupWizard.tsx` renders a `fixed inset-0 bg-black/80` backdrop; with the
  first fix the whole overlay window captured the pointer.
- Character resources had not been restored (`--group characters` was not run);
  only the `models` group was present. Restoring is an asset step, not code.
- `defaults/setting.yaml` binds `vision_primary`/`asr_primary` to DashScope
  model IDs although `MultimodelAPI` is any user-supplied OpenAI-compatible URL.

Scope:
1. Wizard: drop the full-screen backdrop; register only the card through
   `InteractiveSurface` so the rest of the desktop stays click-through. Revert
   the `isFullScreenOverlay` wizard term from the first fix.
2. Defaults: keep `provider: MultimodelAPI` but leave vision/ASR `model` empty
   (route disabled until the user picks a listed model, as `image_primary`
   already does). Update `check-media-provider-routing.mjs` to require the
   provider with an unbound model instead of fixed vendor IDs.
3. Local only (ignored files): clear the two models in `Config/setting.yaml`;
   restore the `characters` asset group.
4. Wardrobe settings: an empty skin list showed "正在扫描衣柜..." forever; show
   an empty state that names the asset restore command
   (`Web/src/UI/Settings/SettingsTabAppearance.tsx`).

Affected surfaces: `Web/src/UI/SetupWizard.tsx`, `Web/src/App.tsx`,
`crates/core/src/infra/loader/defaults/setting.yaml`,
`Web/scripts/check-media-provider-routing.mjs`. No protocol shape change;
`ModelRoute::is_enabled` already treats an empty model as disabled.

Path/OS compatibility check: no paths or OS-specific code.
Verification: `npm --prefix elaina-rs/Web run build`, `cargo check --workspace`,
`deploy-debug.ps1`, local asset `--verify-only` for `characters`.
Real-run plan: user relaunches; checks a compact wizard, a clickable desktop,
the character and wardrobe, and empty vision/ASR selectors.
Startup sync plan: `deploy-debug.ps1`.
Rollback/follow-up risks: existing installs keep their stored vision/ASR models
(intended); TTS needs the Style-Bert-VITS2 engine provisioned separately.

### Follow-Up Result Record

Changed: wizard has no backdrop and registers only its card (`setup_wizard`
hit region); the `isFullScreenOverlay` wizard term was reverted. Default
vision/ASR routes keep `MultimodelAPI` with an empty model; the routing gate
was updated. Wardrobe empty state names the restore command. Local
`Config/setting.yaml` vision/ASR models cleared (ignored file).
Verified: `deploy-debug.ps1 -NoRestart` passed (all Web gates including
`check:media-routing`, debug Tauri build, embedded-bundle check).
Real-run result: pending user confirmation (foreground layout and clicks).
Startup sync result: deployed.
Problems encountered: Windows PowerShell 5.1 aborts the deploy script when a
gate's expected stderr line is redirected with `*>&1`; run it unredirected.
The `characters` restore was in progress at commit time (slow small-file download).
Remaining risks/follow-up: TTS reports `Not found: style-bert-vits2-jpextra`
because the Style-Bert-VITS2 engine runtime is not provisioned; only its model
assets are restored.
Commit: `Keep the setup wizard compact and stop pre-binding vendor media models`.

## Follow-Up: Align Companion Layout Editor Overlays With Rendered UI Bounds (2026-10-16)

Status: complete; foreground visual acceptance pending the user.

Problem:
- In layout edit mode (`CompanionStage.tsx`), `DraggableWrapper` applies fixed `DEFAULT_LAYOUT_RECTS` heights (`150px` for `bubble`, `120px` for `userBubble` and `chatPanel`, `64px` for `controlBar`, and `420x48px` for `badges`) and stretches the `.border-dashed` overlay across `inset-0` of that outer wrapper.
- Dynamic or compact child components (`SpeechBubble`, `UserSpeechBubble`, `ChatPanel`, `ControlBar`, and `.lumos-bar` inside `HeaderBadges`) either overflow the fixed-height purple box (when dialogue + subtitles are long) or leave empty purple dashed regions around/below the actual UI widget.

Plan:
- Scope: make `DraggableWrapper` and its `.border-dashed` edit overlay match the actual rendered bounds and border-radius of each companion widget while preserving wrapper anchor coordinates (`left`/`top`) and existing layout persistence contracts.
- Affected surfaces: `elaina-rs/Web/src/UI/CompanionStage.tsx`, `elaina-rs/Web/src/UI/ChatPanel.tsx`. No protocol, Rust, or persistence format changes.
- Path/OS compatibility check: pure frontend DOM/CSS layout calculation; no file paths or OS-specific APIs.
- Implementation steps:
  1. In `CompanionStage.tsx`, apply fixed wrapper `height` only to `mascot` (`id === "mascot"`), allowing `bubble`, `userBubble`, `chatPanel`, and `controlBar` wrappers to size their height to their rendered child component.
  2. When `interactionQuery` is provided on a `DraggableWrapper` (`badges` -> `.pointer-events-auto`), track the matched child element's local box inside `wrapperRef` so the `.border-dashed` overlay and interactive hit region wrap `.lumos-bar` tightly with a compact single-row label layout.
  3. Match the `.border-dashed` border-radius to each widget (`rounded-full` for `badges`/`controlBar`, `rounded-2xl` for `userBubble`, `rounded-3xl` for `bubble`/`chatPanel`) and remove the stray `mb-2` margin on `ChatPanel.tsx`.
- Verification: `npm --prefix elaina-rs/Web run build`, `node elaina-rs/Web/scripts/check-companion-window.mjs`, and `pwsh -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart`.
- Real-run plan: user enters layout edit mode in the running companion window and verifies that all 5 draggable overlays match their visible UI widgets.
- Startup sync plan: deploy `Startup/elaina-tauri-debug.exe` via `deploy-debug.ps1`.
- Rollback/follow-up risks: low; `baseRect` anchor coordinates and persisted `elaina_layout_offsets` remain unchanged.

### Layout Overlay Alignment Result Record

Changed: `CompanionStage.tsx` now sizes non-mascot `DraggableWrapper` heights to their rendered child components, tracks the `interactionQuery` child bounds (`.lumos-bar` for `badges`) via `ResizeObserver` for the `.border-dashed` edit overlay and hit region, matches overlay border radii (`rounded-full`/`rounded-2xl`/`rounded-3xl`), and uses a single-row label layout for compact bars; `ChatPanel.tsx` drops the redundant `mb-2` bottom margin.
Verified: `npm --prefix elaina-rs/Web run build` (all gates including `check:docs`), `node elaina-rs/Web/scripts/check-companion-window.mjs` (`passed: true`), and `deploy-debug.ps1 -SkipWeb -NoRestart` passed.
Real-run result: pending foreground visual confirmation by the user in layout edit mode.
Startup sync result: deployed (`Startup/elaina-tauri-debug.exe`).
Problems encountered: none.
Remaining risks/follow-up: none.
Commit: `Align companion layout edit overlays with rendered widget bounds`.
