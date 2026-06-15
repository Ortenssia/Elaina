# Mascot Pointer-Capture Async-Race Fix

**Status**: Done.

**Date**: 2026-06-15

**Primary owner**: Web frontend

## Scope

Fix a `Cannot read properties of null (reading 'setPointerCapture')`
runtime error thrown from `MascotCanvas.handlePointerDown` whenever the
user presses the mascot canvas. The error is a cascade root: it also
silently disables part-click interaction, because `dragStateRef` is
assigned after the failing line and `handlePointerUp` short-circuits
when `dragStateRef.current` is null.

No protocol, capability, or window-contract change. Behavior is restored
to its pre-regression intent (drag-to-move-window + click-part).

## Background

`Web/src/components/MascotCanvas.tsx::handlePointerDown` is `async`:

```tsx
const handlePointerDown = async (e) => {
  if (e.button !== 0) return;
  const appWindow = getCurrentWindow();
  const pos = await appWindow.outerPosition();
  const scaleFactor = await appWindow.scaleFactor();
  e.currentTarget.setPointerCapture(e.pointerId); // <- throws
  dragStateRef.current = { ... };
};
```

`e.currentTarget` on a React synthetic event is a lazy getter that
returns `null` once the event has finished propagating. Each `await`
yields the microtask; by the time control resumes, event propagation
has ended and `e.currentTarget` is null, so `.setPointerCapture`
throws `TypeError`. This is the same class of async-boundary defect
addressed by the Tauri event-listener race fix (see
`TAURI_EVENT_LISTENER_RACE_FIX_PLAN.md`), here on a pointer event.

Cascade on part-click: `dragStateRef.current` is assigned on the line
after the throw, so it stays null. `handlePointerUp` early-returns on
`!drag`, so `triggerPartAtClientPoint` / `handlePartClickWithZones` are
never reached. Net effect: clicking any body part produces no response,
even though hit-zone logic is correct.

## Affected Surfaces

- `Web/src/components/MascotCanvas.tsx` — `handlePointerDown` only.
  Capture the DOM node into a local before the first `await`; add a null
  guard after the awaits so a post-unmount resume is a no-op.

## Path/OS Compatibility Check

Frontend-only; no path, OS branch, or Rust surface touched.

## Implementation Steps

1. In `handlePointerDown`, bind `const canvas = e.currentTarget;`
   before the first `await`.
2. After the awaits, guard `if (!canvas) return;`.
3. Replace `e.currentTarget.setPointerCapture(...)` with
   `canvas.setPointerCapture(...)`.
4. Leave `handlePointerMove` and `handlePointerUp` unchanged: they are
   synchronous and only read `e.currentTarget` within the same tick, so
   they are not affected. `handlePointerUp` passing `e.currentTarget`
   to `triggerPartAtClientPoint` is also same-tick and safe.

## Verification

- `npm --prefix elaina-rs/Web run build` (tsc + all `check:*` gates +
  core boundary checks + vite build).
- Confirm no other `async` pointer handlers in the workspace access
  `currentTarget` across an `await` (grep `setPointerCapture`).

## Real-Run Plan

Maintainer DevTools confirmation: press the mascot, confirm no
`setPointerCapture` TypeError, confirm dragging the window works, and
confirm clicking a body part triggers `handlePartClickWithZones` /
dialogue. Record console state.

## Startup Sync Plan

Not applicable: frontend-only fix. The `Web/dist/` rebuild is the
authoritative artifact; no `.exe` redeploy is required for the logic
change, though a maintainer rebuild of the Tauri binary is the standard
path to exercise the new dist in the desktop shell.

## Rollback/Follow-Up Risks

- The local-binding + null-guard pattern is the canonical React fix for
  synthetic-event-across-await; it carries no semantic risk.
- Follow-up: audit the other two `setPointerCapture` sites
  (`CompanionStage.tsx`, `NativePresentationLayoutEditor.tsx`) are
  synchronous — confirmed safe, no change needed.

## Result Record (2026-06-15)

Changed:

- `Web/src/components/MascotCanvas.tsx` — `handlePointerDown` binds
  `const canvas = e.currentTarget` before the first `await`, adds
  `if (!canvas) return` after the awaits, and calls
  `canvas.setPointerCapture(...)` instead of the late `e.currentTarget`.

Verified:

- `npm --prefix elaina-rs/Web run build` green: tsc + all six `check:*`
  gates (protocol, window-shell, speech-lifecycle, release-gate,
  linux-compat, core-boundaries) + vite build (151 modules).
- Diff is scoped to `handlePointerDown` only (+5/-1).

Real-run result: Frontend build verified. Maintainer DevTools
confirmation pending: press mascot → no `setPointerCapture` TypeError,
drag-to-move-window works, clicking a body part triggers
`handlePartClickWithZones` / dialogue.

Startup sync result: Not applicable — frontend-only change; the rebuilt
`Web/dist/` is the authoritative artifact. A maintainer Tauri rebuild
exercises the new dist in the desktop shell.

Problems encountered: None.

Remaining risks/follow-up: None for this fix. The cascade root is
removed, so part-click interaction is restored automatically.

Commit: `fix(web): capture pointer target before await in MascotCanvas drag`
