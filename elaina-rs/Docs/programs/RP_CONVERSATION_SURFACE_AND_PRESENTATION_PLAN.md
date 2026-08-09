# RP Conversation Surface And Presentation Plan

Status: Complete

## Objective

Move continuous role-play out of the desktop companion chat controls and into a dedicated conversation view inside **Stardust Memories** (`DialoguePlatform`). Make the structured RP protocol authoritative about presentation: character speech, narration, motion, and scene state remain separate from generation through rendering. The companion speech bubble must show only words the character actually says.

This change intentionally removes the old per-turn `in_character`, `out_of_character`, and `director` input classifications. The product now has two explicit surfaces instead:

- the desktop companion surface always sends ordinary companion dialogue;
- the Stardust Memories RP surface always sends role-play dialogue into its own durable RP session.

No legacy input-mode compatibility UI or runtime behavior is retained.

## User-visible behavior

1. The compact desktop chat panel no longer shows the three RP mode buttons.
2. Opening Stardust Memories exposes a dedicated **Role-play Journey** view alongside history and authoritative activities.
3. The RP view renders:
   - user turns as traveler input;
   - `narrationZh` as narration prose;
   - `speechZh` as character dialogue;
   - motion and scene metadata as separate chips/panels.
4. The mascot speech bubble consumes only `speechZh`. Narration and environmental prose never appear as quoted character speech and never enter TTS.
5. Ordinary companion dialogue is pinned to companion mode. Role-play is pinned to the dedicated Stardust Memories session.

## Affected surfaces

- `Web/src/UI/ChatPanel.tsx`
- `Web/src/App.tsx`
- `Web/src/UI/CompanionStage.tsx`
- `Web/src/UI/DialoguePlatform.tsx`
- a dedicated RP conversation component under `Web/src/UI/`
- `Web/src/Service/useCompanionChatController.ts`
- `Web/src/Service/useCompanionInteractions.ts`
- `Web/src/Service/proactiveVisionRouting.ts`
- `Web/src/Service/useCompanionStageBinding.ts`
- `Web/src/Service/useManagedWindowController.ts`
- `Web/src/Service/useWindowShell.ts`
- `Web/src/Service/useCompanionVoice.ts`
- `Web/src/Service/useCompanionAudio.ts`
- `Web/src/Service/useCompanionEventBridge.ts`
- `Web/src/Service/useCompanionDialogueStream.ts`
- `Web/src/Service/voicePreference.ts`
- `Web/src/Service/useCompanionPresentation.ts`
- `Web/src/Service/commandBus.ts`
- `Web/src/Service/eventBus.ts`
- `Web/src/Service/objectRuntimeState.ts`
- `Web/src/Service/rpBeatEvents.ts`
- `Web/src/Service/roleplayAudioEvents.ts`
- `Web/src/Service/audioSurfaceLease.ts`
- `Web/src/Service/speechPlaybackIdentity.ts`
- `Web/src/Service/roleplaySession.ts`
- `Web/src/Service/motionLabels.ts`
- `Web/src/UI/RoleplayConversation.tsx`
- `Web/src/components/MascotCanvas.tsx`
- `Web/src/Service/tts.ts`
- `Web/src/UI/Settings/SettingsTabCompanion.tsx`
- `crates/core/src/domain/rp.rs`
- `crates/core/src/domain/task.rs`
- `crates/core/src/domain/life/interruption.rs`
- `crates/core/src/engine/dialogue_engine.rs`
- `crates/core/src/engine/multimodal_engine.rs`
- `crates/core/src/infra/loader/config.rs`
- `crates/core/src/infra/database/json_rp.rs`
- `crates/core/src/interface/event_types.rs`
- `crates/core/src/interface/command.rs`
- `crates/core/src/interface/bus.rs`
- `crates/core/src/interface/bus_mirror.rs`
- `crates/core/src/interface/speech_stream.rs`
- `crates/core/src/runtime/mod.rs`
- `crates/core/src/runtime/executor.rs`
- `crates/core/src/runtime/diary.rs`
- `crates/core/src/ops/soak_tests.rs`
- `crates/core/src/service/dialogue/prompt_contract.rs`
- `crates/core/src/service/dialogue/prompt_builder.rs`
- `crates/core/src/service/dialogue/rp.rs`
- `crates/core/src/service/dialogue/service.rs`
- `crates/core/src/service/dialogue/turn_policy.rs`
- `Web/package.json`, focused Web/Rust regression checks, and the local ignored `Config/setting.yaml`

## Compatibility and migration

- Remove `RpInputMode` and `inputMode` from the active Rust and TypeScript protocol.
- Remove `rp.defaultMode`; surface ownership determines `companion` versus `roleplay`.
- Existing structured RP session files remain readable because beats, alternatives, branches, character cards, world-book data, and scene state do not change shape.
- The dedicated surface owns the canonical `roleplay.default` session. Legacy/default session aliases and old UI/controller state are not imported or emulated.
- The local ignored setting is updated to remove `defaultMode`; secrets and unrelated settings must not be printed or rewritten.

## Implementation

1. Replace the main chat callback with a parameterless companion send and remove the three input-mode buttons and related type plumbing.
2. Add a dedicated RP view to `DialoguePlatform` with a stable RP session id, canonical transcript loading, live beat rendering, scene summary, one input field, progress/error states, and correlation/session-scoped event handling.
3. Extend the RP beat event envelope with routing identity (`sessionId`, `turnId`, `mode`) so a separate window can consume only its own stream without guessing from global events.
4. Make `speechZh` the sole companion bubble/final display authority. Keep `narrationZh` in the structured RP beat/session and render it only in the RP transcript.
5. Make the output contract surface-aware: ordinary companion output forbids narration; dedicated RP output permits bounded narration according to the RP narrative policy. Preserve motion as typed metadata and TTS as speech-only.
6. Remove the obsolete input-mode/default-mode branches, prompt wording, configuration controls, template fields, and tests.
7. Add focused protocol and Web checks for routing, speech-only bubbles, separate narration rendering, companion/RP surface ownership, and absence of the removed classifications.
8. Force dedicated RP turns to expose no runtime tools regardless of caller payload, so imported cards/world-book prose cannot trigger browser, file, settings, or other side effects.
9. Add a zero-relationship-impact `turn_timeout` interruption that reaches the dialogue engine's priority control plane and targets only the timed-out turn; the UI remains locked until the matching terminal event arrives.
10. Validate the complete RP beat envelope at the shared decoder boundary and require correlation/session/turn/mode agreement before either window can project it.
11. Make RP session writes bounded and atomic, fail visibly instead of silently switching to empty in-memory state, and normalize persisted director choices before prompt assembly.
12. Carry an explicit typed speech route through both streaming RP speech and standalone/dialogue companion synthesis so each Webview has one audio owner without weakening event filtering.
13. Treat route identity as one contract: outer object-event session/surface, inner RP beat session/mode, correlation, and speech scope must agree before presentation.
14. Remove per-turn and per-session director overrides; the current `companion.rp.director` setting is the sole authority for every dedicated RP turn.
15. Enforce one token-fenced audio owner across Webviews at both event routing and the final playback sink; losing the RP lease cancels only its exact speech stream, drains its queue, and cannot be reclaimed by a stale heartbeat.
16. Require the configured companion session id on every direct, proactive, vision-follow-up, and mascot hit-zone dialogue send so global object events cannot be claimed across companion sessions.
17. Serialize every companion submission through one live lock and invalidate delayed proactive/vision continuations when a newer interactive turn begins, preventing two same-session streams from sharing one bubble.
18. Reconcile managed-window existence from the native Webview registry on mount and keep the RP audio route unresolved until that check completes, so a main-window Debug reload cannot cancel an already-open RP surface.

## Verification

- `cargo fmt --all -- --check`
- focused Rust RP/prompt/dialogue tests
- `cargo test -p elaina-core --lib` (Debug only)
- focused Web RP presentation check
- `npm --prefix Web run build`
- `cargo build -p elaina-tauri` (Debug only)
- background-silent launch of the Debug binary with bounded log inspection
- copy the verified Debug binary to `Startup/elaina-tauri-debug.exe` and verify SHA-256 equality
- `git diff --check`

No Release build is authorized or required.

## Real-run acceptance

- Main compact chat shows no RP classification controls and sends companion mode.
- Stardust Memories opens a dedicated RP conversation view and can continue a persisted session.
- A beat containing both `narrationZh` and `speechZh` displays narration and dialogue in different RP transcript elements.
- The mascot bubble and TTS contain only `speechZh`; motion remains a motion cue.
- Closing/reopening the RP window restores the selected canonical alternatives without mixing ordinary companion history.

## Rollback and risks

- The frontend subscribes to a global event bus, so routing identity must fail closed; an RP view must ignore beats from other sessions/turns.
- A final semantic snapshot must not reintroduce narration into the companion bubble after the live beat stream.
- Existing RP data may contain narration-heavy beats; the new transcript preserves them while the bubble changes to speech-only.
- If a model emits narration-only beats, they remain visible in the RP transcript but produce no false speech bubble or TTS utterance.
- Rollback is one code/config commit; no destructive session-data migration is planned.

## Results

- Removed the compact panel's per-turn RP classifications and pinned every
  compact-chat, mascot, ASR, vision, and proactive send to one serialized
  companion submission path with an explicit session id.
- Added the `roleplay.default` conversation child under Stardust Memories with
  canonical active-branch restoration, traveler-input cards, separate
  narration/dialogue/performance lanes, scene details, bounded cancellation,
  and session-generation fencing.
- Made the structured RP envelope authoritative and fail closed across the
  Rust parser, event mirror, Web decoder, dedicated RP consumer, companion
  projection, final semantic snapshot, TTS stream, and persistence boundary.
  The mascot bubble and TTS now consume spoken text only.
- Forced dedicated RP through the RP parser with no deterministic side paths
  and no tool surface. Imported cards/world-book material cannot authorize
  durable scene changes, runtime tools, or real-world side effects.
- Removed per-turn and persisted director overrides; current Settings are the
  sole director-policy authority for `roleplay.default`.
- Bounded RP JSON writes to 8 MiB, made replacement atomic, preserved the last
  valid catalog on failure, and made corrupt/unavailable storage visibly fail
  closed instead of silently starting an empty in-memory history.
- Added exact, zero-relationship-impact `turn_timeout` cancellation and an
  actor-side targeted tombstone so active and queued turns are cancelled once
  without affecting another turn or speech stream.
- Centralized HTML audio in the main Webview. Companion and RP speech are
  separated by typed route, operation id, session, turn, playback-intent
  generation, token-fenced surface lease, and an exact per-turn RP grant.
  Ordered segments, failed/cancelled terminals, voice-off, window loss,
  replacement, stale callbacks, and Debug Webview reload all converge locally.
- Updated the ignored local `Config/setting.yaml` for the new surface and fast
  response behavior without rewriting or exposing credentials.

Final verification (Windows, Debug only):

- `cargo fmt --all -- --check` — passed.
- `npm --prefix Web run build` — passed, including TypeScript, protocol,
  window-shell, render-sync, speech lifecycle, RP presentation, mouth-signal,
  release-gate, Linux compatibility, core-boundary, and Vite gates. The main
  JavaScript artifact is 732.35 kB (212.45 kB gzip).
- `cargo test -p elaina-core --lib` — passed: 938 passed, 0 failed, 8 ignored
  (946 total).
- `cargo build -p elaina-tauri` — passed in the Debug profile.
- Hidden exact-artifact smoke — `target/debug/elaina-tauri.exe --dev-mode`
  remained alive for the 15-second observation, logged `Bootstrap complete`
  plus both dialogue and multimodal actor startup, produced no stderr, closed
  normally through its own main window, and left zero workspace processes.
- `git diff --check` — passed; only Git's existing LF/CRLF and inaccessible
  global-ignore warnings were emitted.

## Problems encountered

- The first format check found mechanical rustfmt differences; `cargo fmt
  --all` corrected them and the check then passed.
- The first full Web build found that the Mascot canvas still used
  `commandBus` for layout/hit-zone reads after its dialogue send was moved to a
  callback. Restoring the value import fixed the TypeScript errors without
  reintroducing direct dialogue dispatch.
- Two focused source-contract checks still expected old identifier/spelling
  shapes after the production boundaries became stricter. Their assertions
  were updated to verify the new fail-closed lease and managed-window
  reconciliation behavior; the complete build gate then passed.
- Repeated adversarial review exposed cross-actor terminal ordering,
  cross-Webview audio ownership, stale standalone speech, ASR lock handoff,
  session switching, Debug Webview reload, and delayed proactive-send races.
  Each was closed with exact identity/generation checks before the final build.

## Remaining risks

- Background evidence verifies contracts, state convergence, persistence, and
  application startup, but not visual ergonomics, audible quality, or live
  provider role-play quality. Those remain user acceptance items.
- The RP turn remains locked until its matching terminal. At 90 seconds the
  watchdog sends an exact `turn_timeout` and continues waiting for the real
  cancelled terminal instead of allowing a duplicate retry.
- Existing RP files can retain already-persisted scene content created by old
  builds; without per-alternative provenance it cannot be safely inferred and
  deleted. New imported-reference turns cannot extend that scene ledger.
- No Release artifact was built or replaced.

## Startup synchronization

Synchronized only `E:\Elaina\Startup\elaina-tauri-debug.exe` from the verified
Debug artifact. Source and destination are both 43,341,824 bytes with SHA-256
`86765F2BD0DE7985F55DA69B33AC49D35A1C82805DC22AE0448B671587EA4EA4`.
The existing Release executable hash was unchanged.

## Commit

`feat(rp): separate roleplay presentation and speech`
