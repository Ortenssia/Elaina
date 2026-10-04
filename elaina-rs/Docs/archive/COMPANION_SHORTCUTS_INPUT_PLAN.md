# Companion shortcuts and input recall

## Scope

Implement Ctrl+Space to summon the running companion and focus its input,
layered Escape dismissal, and Up/Down recall of successfully submitted text.
Preserve unsent drafts when hiding/reopening and when returning from history.
The outer Escape action is configurable: minimize (default) or hide to tray.
Settings and expanded panels handle Escape before the main window action.

## Affected surfaces

- Native Tauri global shortcut lifecycle, main window wake/unminimize, and a
  summon/ready acknowledgement so recreated WebViews do not lose requests.
- Shared frontend shortcut action handling, companion draft/history ownership,
  chat submission success/failure behavior, and ChatPanel keyboard input.
- Companion config default/type and existing window-preference settings.

## Compatibility and ownership

Use the official Tauri global-shortcut desktop adapter; Rust owns registration.
Registration failures report degraded status and retain in-window Ctrl+Space.
Do not install global Escape or arrow handlers. Guard IME composition, modified
keys and repeated dismissal. Use existing project/config paths, without new
absolute production paths. UI drafts/recall are bounded local UI state, never
model memory; only user-submitted text enters recall. Existing dialogue actions
remain the sole backend submission route. Preserve unrelated workspace changes.

## Steps

1. Add a small persisted input controller with draft/recall navigation, rejected
   submission retention, duplicate-send protection and in-flight edit safety.
2. Route chat keys through this controller; keep number-pad digits as digits
   while NumLock is on and recognize ArrowUp/ArrowDown from either key group.
3. Register Ctrl+Space natively and deliver an idempotent focus action, including
   low-memory WebView recreation. Add main-window local fallback and layered
   Escape; expose the outer action in existing preferences.
4. Exercise real React controls and event transport using a headless browser;
   cover reopens, reloads, history bounds, composition and failed/racing sends.

## Verification and real-run plan

Build Web and run existing gates plus focused input/shortcut execution tests.
Run cargo check --workspace, native shortcut unit tests, and the Windows debug
build. Use an isolated hidden native smoke for shortcut registration/status and
lifecycle/embedded assets; do not interfere with the user's foreground apps or
running process. Report separately what uses mocked IPC and what is native.

## Startup sync

Deploy the verified debug executable to repository-root Startup and compare
SHA-256. No Windows-login autostart changes.

## Risks and rollback

Ctrl+Space may be owned by another application or the input method; preserve
startup and report failed registration. Foreground activation depends on the
window manager. UI storage may be unavailable; retain drafts in memory then.
Escape must not cascade through multiple layers from one held key. Revert the
focused changes to remove the feature without altering conversation memory.

## Result (2026-09-26)

Implemented native Ctrl+Space registration with press/release repeat guards,
main-window show/unminimize/focus, and a queued summon acknowledged only after
input focus. The queue survives a missing or recreated main WebView. Desktop
registration failure is nonfatal and reports a degraded state; local shortcut
handling remains available.

Escape dismisses the active confirmation, editor/panel, or chat input before
performing the configured outer action. Existing settings close/save coordination
is preserved. Repeated Escape and IME composition do not cascade through layers.
The window preferences expose minimize (default) and hide to tray. Provider-name
Escape also cancels its edit without committing through the blur handler.

The chat input persists the draft and up to 50 submitted texts locally. It keeps
an independent draft during recall, restores it on returning to the newest
position, and preserves it when sending a recalled entry. Failed submissions
retain input; duplicate in-flight submissions are ignored; edits made during an
in-flight submission survive its completion. Native NumPad arrows are supported
with NumLock off; NumLock-on digits remain normal input.

### Executed evidence

- `tsc --noEmit`: passed.
- `check-companion-shortcuts.mjs`: passed against real React controls in headless
  Chromium with mocked receiving Tauri IPC. Covers queued loading-time summons,
  acknowledgement, focus, confirmation/input/outer Escape layering, long-held
  Escape, composition and keyCode 229, NumPad keys, history bounds, original draft,
  rejected sends, concurrent sends/edits, consecutive deduplication, remount and
  localStorage restoration, 50-entry bound and degraded registration notices.
- `check-offline-journey-ui.mjs`: passed including scoped Escape and retained
  interactive region ownership.
- Existing protocol, window-shell, render-sync, speech-lifecycle, RP presentation,
  mouth-signal, release and Linux compatibility gates passed. The settings
  ownership/autosave, model-catalog and media-routing gates also passed.
- Full `npm run build` is **not green**: the existing core-boundary gate rejects
  three unrelated service imports in `infra/providers/local_tts/tests.rs`
  (lines 315, 335 and 459). Those TTS tests were not changed here. Remaining
  relevant gates were run separately; `vite build` passed.
- Windows `cargo check --workspace --offline`: passed.
- Windows `cargo test -p elaina-tauri --lib companion_shortcuts --offline`: passed
  (1 test); existing unrelated test warnings remain.
- Windows `cargo test -p elaina-core --lib escape_action_defaults_and_round_trips
  --offline --locked`: passed (1 test). Old configs default to minimize; hide
  round-trips; invalid action values are rejected.
- Windows `cargo build -p elaina-tauri --offline --locked`: passed. Existing
  dependency versions were preserved; the lock only adds shortcut dependencies.
- Exact debug artifact, hidden `--shortcut-smoke`: returned
  `{"native_registration":true,"no_windows":true,"ok":true,"unregistered":true}`.
- Exact debug artifact, hidden `--reliability-smoke`: returned `ok:true`, validated
  8 embedded assets including `assets/index-CAYk9Sof.js`, read governed settings,
  and passed isolated PostgreSQL/loopback-provider orchestration (12 fixture HTTP
  requests, 100 seeded rows, recall and session isolation true).

### Deployment and remaining limits

Synced the verified debug executable to repository-root
`Startup/elaina-tauri-debug.exe`. Source and deployed SHA-256 both equal
`e9aafbdcd2868cb0bb74e20c25c58e2e41f3cefa5e19b95228222df058b683fe`. No foreground desktop automation or live-process
restart was performed. Changes take effect on the next application launch.

OS registration/unregistration was tested natively; full foreground activation
from another application was not simulated. Linux/macOS desktop behavior and
input-method or other application shortcut conflicts remain environment-specific.
Local storage unavailability degrades to an in-memory draft. Unrelated workspace
changes and the pre-existing failing TTS boundary gate are preserved.

Commit: `feat(companion): add layered shortcuts and persistent input recall`.

## Follow-up: shared window controls and summon toggle (2026-09-26)

Scope: move minimize/maximize/quit into the existing draggable ControlBar. It
must share the same hover/keyboard visibility, become inert while hidden, and
use the parent InteractiveSurface hit region. Remove the independent fixed
upper-left surface and duplicate quit control. Preserve existing layout offsets.

Ctrl+Space toggles the chat input when the main window is active. Summoning a
hidden/minimized/unfocused window still restores and focuses the input. Preserve
unsent drafts, IME handling, key-repeat guards and layered Escape. Prevent global
and DOM handlers from toggling twice, and identify native deliveries so queued
or repeated events cannot cancel an intentional summon. Acknowledgements for an
older request must not erase a newer press.

Implementation: update ControlBar/WindowControls ownership, frontend shortcut
state/event handling and native mailbox delivery IDs; extend executable React
and native mailbox tests. Use existing Tauri desktop capability permissions and
portable APIs, without new fixed paths or platform assumptions.

Verification: TypeScript and relevant window/protocol/render gates, real React
headless interaction/hit-region tests, focused native shortcut tests and workspace
check; rebuild Web then Windows debug binary, run hidden exact-artifact smoke,
and sync repository Startup with matching SHA-256. No foreground app automation.
The attached screenshot could not be read; placement is checked from the actual
component geometry and existing control-bar ownership.

Rollback: revert the focused change. Preserve unrelated workspace work. Risks:
global shortcut conflicts retain a local fallback; foreground activation remains
OS-dependent. Record results and commit after verification.

### Follow-up verification result

Window controls now live inside the existing 340 px ControlBar and use its
single InteractiveSurface. They move with the saved toolbar layout and share
hover/keyboard visibility. Hidden controls are inert, absent from the accessible
button set, and have no native hit region. Minimize, maximize/restore and quit
retain their existing native/governed actions; the duplicate standalone quit
button and fixed upper-left surface were removed.

The input chord now toggles without clearing the draft. Global registration owns
the chord when available; the DOM listener is the fallback. Numbered native
requests deduplicate replay and preserve distinct presses during loading. Only a
new restoration starts with force-open; a second press during pending restoration
can cancel it. Applying a close acknowledges it without refocusing the input, and
an older acknowledgement cannot clear newer pending requests.

Passed: TypeScript; protocol/window-shell/render-sync gates; workspace cargo
check; two native shortcut mailbox tests; headless React shortcut/input suite
(including loading-time cancellation, fast pairs, native/DOM deduplication,
replay, focus, drafts, IME, repeat guards and layered Escape); headless ControlBar
suite with production CSS (hidden/inert state, real native command payloads,
shared hit regions, 340 px fit, moved toolbar and hover/cleanup). Web production
Vite build and Windows debug Tauri build succeeded.

The full npm build is still blocked by unrelated core-boundary checks: three
local_tts/tests.rs imports into service (now lines 308, 349, 475), one tool_adapter
AppRuntime test import (line 280) and its stale baseline entry. This change does
not alter those modules or suppress their gate. Background checks do not prove
foreground visual quality or OS focus activation in every desktop environment.

Exact debug artifact, hidden `--reliability-smoke`: passed with `ok:true`, 8
embedded assets, governed settings, 12 loopback fixture requests, 100 seeded rows,
recall and session isolation true. The frontend references include
`assets/index-BND5HuWw.js` and `assets/index-D_gdM2f4.css`. Evidence:
`D:/Temp/elaina-window-toggle-reliability.log`.

The first hidden shortcut smoke could not register Ctrl+Space while an existing
Startup instance was running. No live user process was stopped. Once the existing
instance had exited, the deployed Startup executable passed hidden
`--shortcut-smoke` with native registration/unregistration true and no windows.
Evidence: `D:/Temp/elaina-window-toggle-shortcut.log`.

Synced the verified debug executable to repository-root
`Startup/elaina-tauri-debug.exe` using a staged copy and preserving the previous
executable. Source and deployed SHA-256 both equal
`ffe4849e478327bb60463be747d0083a861d5733a8d34f98ba90936da1283ff2`.
Evidence: `D:/Temp/elaina-window-toggle-deploy.log`. Changes take effect at the next
normal application launch. No foreground desktop automation was performed.
Commit name: fix(companion): share window controls and toggle summon shortcut.
