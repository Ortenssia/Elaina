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
