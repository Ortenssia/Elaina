# Web Incremental Speech State Convergence Plan

Status: complete

## Objective

Make the Web-canvas speech status describe the phase that is actually running
and converge to `ready` for every incremental speech terminal ordering,
including disabled voice and cleared playback queues.

## Evidence and diagnosis

- The captured reply completed Style-Bert synthesis for six segments in roughly
  two seconds, while their audio duration totals roughly 27.5 seconds.
- The event bridge leaves the status at `synthesizing` when the first segment
  begins playback, so normal playback time is mislabeled as “咏唱中”.
- Incremental commit and the final playback callback can arrive in either order,
  but the current completion logic only converges for one ordering.
- Disabling voice clears queued audio without settling every queued callback,
  while the commit path conditionally avoids restoring `ready`; this can leave
  a genuinely permanent synthesizing state.

## Scope

1. Switch the visible state to `speaking` when the first incremental segment
   actually starts playback.
2. Track pending/settled segments and a finalized flag, then complete when both
   conditions are true regardless of callback ordering.
3. Make disabled-voice and empty-segment paths reveal the final reply and
   restore `ready` without waiting on callbacks that cannot arrive.
4. Add deterministic lifecycle coverage for commit-before-settle,
   settle-before-commit, speaking transition, and disabled voice.

## Affected surfaces

- `elaina-rs/Web/src/Service/useCompanionEventBridge.ts`
- `elaina-rs/Web/src/Service/useCompanionAudio.ts` to settle callbacks for
  queued segments discarded by an explicit stop
- `elaina-rs/Web/src/Service/speechPlaybackLifecycle.ts` for the pure,
  deterministic incremental batch state transition
- `elaina-rs/Web/scripts/check-speech-playback-lifecycle.mjs`
- this planning record

## Compatibility and safety

- Speech identity and stale-event rejection remain unchanged.
- Audio synthesis, segment order, and Japanese voice selection remain
  unchanged; only presentation state and terminal convergence change.
- No release build or release executable synchronization is authorized.

## Verification plan

- Deterministic Web lifecycle script covering both terminal orderings and voice
  disable before/during incremental playback.
- Full Web type-check/build gate.
- Combined debug Tauri build and debug Startup synchronization only.
- `git diff --check` and final worktree audit.

## Real-run plan

If a stable background-silent app smoke is practical, observe one multi-segment
reply and verify `synthesizing -> speaking -> ready`. Otherwise record the GUI
limitation and rely on deterministic state-machine coverage.

## Startup sync plan

Sync only `Startup/elaina-tauri-debug.exe` after combined verification. Do not
build or replace the release executable.

## Results

### Changed

- Added a frontend-owned incremental playback batch state that converges only
  after the backend commits the batch and every queued segment settles,
  independent of which terminal condition arrives first.
- The first confirmed incremental audio start now transitions the visible
  status to `speaking`.
- Explicit audio stops now settle callbacks for discarded queued segments, so
  voice disable, polite stop, replacement, and window changes cannot strand
  pending incremental playback state.
- Disabled-voice and empty-segment commit paths now restore `ready` and reveal
  the completed reply without waiting for playback callbacks that cannot
  arrive.
- Added deterministic lifecycle cases for commit-before-settle,
  settle-before-commit, the speaking transition, no-playback commit, and a
  stopped multi-segment queue.

### Verified

- `npm --prefix Web run check:speech-lifecycle`: passed.
- `Web/node_modules/.bin/tsc.cmd --noEmit -p Web/tsconfig.json`: passed.
- `npm --prefix Web run build`: passed the full Web gate.
- `cargo test -p elaina-core --lib -- --test-threads=1`: passed, 955
  passed / 7 ignored.
- `cargo build -p elaina-tauri`: passed in debug; no release build was run.
- The synchronized Startup debug artifact matches the target SHA-256
  `7FDA707F088E25CC4F5248961D906C14FC3CB2D4844F46FDF97E8FC8412253AD`
  and is 42,217,984 bytes. `start_elaina.bat --check` passed.
- A GUI playback smoke was not launched because it would open user-visible
  windows and invoke live speech/model services. The pure transition gate
  covers both commit/settle orders, disabled voice, queue stop, speaking, and
  ready convergence without external side effects.

## Problems encountered

- The first standalone TypeScript check invocation used an `npm exec` argument
  form that printed compiler help instead of loading the project. Re-running
  the local compiler directly with `--noEmit -p Web/tsconfig.json` passed.

## Remaining risks

- A native renderer has a separate speech status path; this slice targets the
  active Web-canvas renderer shown in the report.
- There is a very small React state-to-ref window immediately after disabling
  voice, and same-turn replacement speech shares a permissive completion
  identity rule. Neither reproduced the reported stuck state; both are suitable
  follow-ups with a hook-level queue integration harness.

## Commit

`fix(dialogue): restore fast language-safe replies`
