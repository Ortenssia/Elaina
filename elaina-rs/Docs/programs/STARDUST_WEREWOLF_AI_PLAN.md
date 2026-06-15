# Werewolf AI Refactoring Plan

Status: incomplete checkpoint.

## Scope
Move V6.1 Werewolf from authority-owned scripted fallbacks toward participant
action submission, while keeping the Rust cartridge deterministic.

## Affected surfaces
- `crates/core/src/service/activity/werewolf.rs`
- `Web/src/UI/DialoguePlatform.tsx`
- `Web/src/UI/StardustActivityPanel.tsx`
- `Web/src/UI/WerewolfActivityRenderer.tsx`

## Path/OS compatibility check
No production paths or OS-specific behavior are changed.

## Implementation steps
1. Accumulate night actions and day votes in the authoritative cartridge.
2. Expose pending participant submissions in projections.
3. Allow the Stardust renderer to submit actions for an actor override.
4. Add a frontend bot-controller checkpoint.

## Verification
- `npm --prefix elaina-rs/Web run build`
- `cargo check --workspace`
- `cargo test -p elaina-core werewolf`
- `git diff --check`

## Real-run plan
Blocked until the Werewolf runtime regression test passes. Afterward, build and
run the desktop application and verify a complete seven-player game.

## Startup sync plan
Blocked until automated and real-run verification pass.

## Rollback/follow-up risks
- The frontend currently impersonates NPC participant IDs when submitting
  actions; this is not a proper controller authority boundary.
- NPCs are not independent LLM agents. Night actions and hunter shots use
  random or fixed scripted behavior. Only day votes call the shared default
  model with no persistent participant memory or personality.
- The current bot controller is frontend-owned, so closing or suspending the UI
  can stop NPC progress.
- Concurrent submissions rely on a shared projected state hash and need
  explicit race/retry handling.

## Result Record

Changed: Added pending participant submissions to the Rust authority and a
frontend bot-controller checkpoint.

Verified:
- PASS: `npm --prefix elaina-rs/Web run build`
- PASS: `cargo check --workspace`
- FAIL: `cargo test -p elaina-core werewolf` (12 passed, 1 failed:
  `runtime_stardust_werewolf_is_secret_safe_and_restores_after_restart`)
- PASS: `git diff --check`
- PASS: `cargo fmt --manifest-path elaina-rs/Cargo.toml --all --check`

Real-run result: Not run because the relevant runtime regression test fails.

Startup sync result: Not performed.

Problems encountered: The runtime secret-safety/restart test expected an
`inspection_result` event but received `null`.

Remaining risks/follow-up: This checkpoint does not deliver independent
LLM-controlled players or a complete, accepted game experience.

Commit: `wip(activity): checkpoint V6.1 werewolf bot controller`
