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
