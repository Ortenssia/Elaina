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
