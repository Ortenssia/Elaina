# Stardust UI Redesign Plan

Status: incomplete checkpoint.

## Scope
Unify the custom renderer and generic fallback paths in
`Web/src/UI/StardustActivityPanel.tsx` under one Stardust panel layout.

## Affected surfaces
- `Web/src/UI/StardustActivityPanel.tsx`

## Path/OS compatibility check
This is a frontend React/Tailwind change with no path or OS-specific behavior.

## Implementation steps
1. Use one top-level Stardust shell for custom and generic renderers.
2. Keep lifecycle controls, generic actions, participants, events, GOD tools,
   and effects accessible within the unified layout.
3. Pass the active action window and optional bot response callback to custom
   renderers.

## Verification
- `npm --prefix elaina-rs/Web run build`
- `git diff --check`

## Real-run plan
After the associated Werewolf runtime regression is fixed, build and run the
desktop application and verify the Stardust panel at supported window sizes.

## Startup sync plan
Blocked until the functional real-run is accepted.

## Rollback/follow-up risks
- The UI has not been visually accepted in a real desktop run.
- The shared panel remains dense and may require further usability work.

## Result Record

Changed: Unified the Stardust panel layout and expanded custom renderer props.

Verified:
- PASS: `npm --prefix elaina-rs/Web run build`
- PASS: `git diff --check`

Real-run result: Not run; automated Werewolf runtime verification currently
fails.

Startup sync result: Not performed.

Problems encountered: No frontend build failure; the related Werewolf runtime
test failed.

Remaining risks/follow-up: Visual usability remains unverified.

Commit: `wip(activity): checkpoint V6.1 werewolf bot controller`
