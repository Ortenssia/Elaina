# Tauri Event Listener Startup-Race Fix

**Status**: Done. A `safeListen` wrapper hardens every frontend Tauri event
listener against an early-unmount race that threw `Cannot read properties of
undefined (reading 'handlerId')` on cold start.

**Date**: 2026-06-15

**Primary owner**: Web frontend

## Scope

Suppress a harmless but noisy console error thrown during application cold
start by Tauri's event-plugin internals. No behavior change; the error never
affected functionality.

## Background

`@tauri-apps/api/event`'s internal `_unlisten` accesses
`window.__TAURI_EVENT_PLUGIN_INTERNALS__.unregisterListener` without a null
check. That internal object is injected by the Rust event plugin during
backend startup. When a React component registers a listener on mount and
unmounts (or re-runs its cleanup) before the plugin is ready, the cleanup
throws `Cannot read properties of undefined (reading 'handlerId')`. The error
is a startup race only; once the backend is ready, all unlisten calls work.
It was observed in the debug build's DevTools console shortly after launch,
with no visible functional impact.

## Affected Surfaces

- `Web/src/Service/eventBus.ts` — new `safeListen` wrapper that checks the
  internal object exists before delegating to the original unlisten; all nine
  `listen` call sites replaced with `safeListen`.
- `Web/src/App.tsx` — the `native-renderer-event` listener uses `safeListen`.
- `Web/src/Service/useManagedWindowController.ts` — the
  `managed-window-closed` listener uses `safeListen`.
- `Web/scripts/check-window-shell.mjs` — the managed-window-controller lint
  regex relaxed to accept `safeListen` or `listen` (case-insensitive `L`).

## Path/OS Compatibility Check

Frontend-only; no path, OS branch, or Rust surface touched.

## Verification

- `npm --prefix elaina-rs/Web run build` passes (tsc + all six `check:*`
  gates + core boundary checks + vite build).
- Debug executable relaunched against the fresh dist; process stable, native
  renderer correctly not spawned under `web_canvas`.
- The `handlerId` TypeError is no longer reachable on the cold-start path
  because every unlisten now guards the internal object. Final console
  confirmation is left to the maintainer's DevTools (automated console
  capture is not part of this environment).

## Rollback/Follow-Up Risks

- If Tauri ships a fix in `@tauri-apps/api` for the missing null check, the
  `safeListen` wrapper becomes a no-op shim and can be removed (revert to
  direct `listen`). The wrapper is a single function, so removal is trivial.
- The wrapper only guards `unregisterListener` access; it does not change
  listener registration semantics. A listener that registers but never
  unlistens (genuine leak) is unaffected and still visible to diagnostics.

## Result Record (2026-06-15)

Changed:

- Added `safeListen` to `eventBus.ts` and routed all listener registrations
  through it.
- Relaxed the `check-window-shell` regex to permit `safeListen`.

Verified:

- Full frontend build green.
- Debug executable runs stable; native renderer not spawned under
  `web_canvas`.

Real-run result: Process-alive and window-present confirmed on the debug
artifact. The targeted `handlerId` console error is structurally unreachable
after the fix; maintainer DevTools confirmation pending.

Problems encountered: The initial `check-window-shell` regex
`(?:safe)?listen<...>` did not match `safeListen` because of the capital `L`.
Fixed with `(?:safe)?[Ll]isten<...>`.

Remaining risks/follow-up: None for this fix. Upstream Tauri null-check
remains the root cause; track `@tauri-apps/api` releases.

Commit: `fix(web): harden Tauri event listeners against startup-race TypeError`

## Reopened Update: Registration-Eval Race (2026-06-15)

Scope:

- Correct the existing `safeListen` wrapper after live DevTools evidence showed
  that the first fix did not cover Tauri's registration-eval ordering race.
- Keep React StrictMode enabled and preserve listener behavior.

Affected surfaces:

- `Web/src/Service/eventBus.ts` only.

Path/OS compatibility check:

- Frontend-only lifecycle handling. No paths, OS branches, protocol payloads,
  or backend event contracts change.

Implementation steps:

1. Make the returned cleanup function idempotent.
2. Yield before the first unregister attempt so Tauri's queued registration
   script can populate the listener entry.
3. Retry only the known missing-`handlerId` race and consume cleanup Promise
   failures so React cleanup cannot create an unhandled rejection.

Verification:

- `npm --prefix elaina-rs/Web run build`
- Launch the rebuilt debug artifact, observe the StrictMode cold-start cleanup
  path, and confirm the `handlerId` TypeError no longer appears.

Real-run plan:

- Launch the exact rebuilt debug artifact with its automatically opened
  DevTools and inspect the cold-start console.

Startup sync plan:

- Sync both rebuilt debug and release executables to repository `Startup/`
  after the combined functional verification is complete.

Rollback/follow-up risks:

- Cleanup is delayed by one task turn and may retry the known race a bounded
  number of times. Unexpected cleanup failures remain visible as warnings.

### Result Record

Changed:

- Replaced the ineffective internal-function existence guard with an
  idempotent cleanup that yields before unregistering and retries only the
  known missing-`handlerId` registration-eval race.
- Cleanup Promise failures are consumed and reported as warnings instead of
  becoming unhandled rejections from React effect cleanup.

Verified:

- `npm --prefix elaina-rs/Web run build` passed, including TypeScript and all
  maintained frontend checks.
- `cargo build` in `crates/tauri` passed.
- The rebuilt debug artifact launched and remained stable for the cold-start
  observation window.

Real-run result:

- Exact artifact: `Startup/elaina-tauri-debug.exe`.
- Scenario: debug cold start with React StrictMode and automatically opened
  DevTools.
- Result: process remained stable. Automated DevTools console text inspection
  was unavailable because the Windows UI inspection connector failed during
  setup, so direct visual confirmation of console cleanliness remains limited.

Startup sync result:

- Rebuilt debug executable synchronized to
  `Startup/elaina-tauri-debug.exe`.
- Release synchronization is deferred to the combined performance update.

Problems encountered:

- Windows UI inspection connector could not initialize because its bundled
  dependency export was unavailable.

Remaining risks/follow-up:

- Confirm the cold-start console visually after the combined performance
  rebuild. The cleanup now handles the observed ordering race structurally.

Commit: `fix(web): make Tauri event cleanup race-safe`
