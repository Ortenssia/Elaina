# TTS Pipeline Repair And Acceptance Plan

## Purpose

Repair and re-accept the companion TTS pipeline after the first implementation
of `TTS_VOICE_LANGUAGE_SYNC_AND_INTERRUPTION_PLAN.md` was marked complete
without satisfying its end-to-end contract.

This plan supersedes the predecessor plan's completion claim. The predecessor
remains useful as implementation history, but this document is the active
planning and result record until the repaired pipeline passes real local
verification.

Current status:

- **Reopened / partially complete as of the third 2026-06-06 audit.**
- Steps 1-10 contain useful implementation history and several verified
  repairs, but the Step 10 closure decision was invalid because mandatory
  acceptance items were deferred or not run.
- Steps 11-17 contain partially implemented work and remain useful as design
  context, but their result records do not match the current source.
- Steps 18-27 below are the active recovery route and supersede any earlier
  unchecked closure claim.
- The plan must not return to `closed` while any mandatory real-run scenario is
  blocked, skipped, inferred from old logs, or replaced by a static string
  assertion.

### Final Integration & Acceptance Criteria

- [ ] **14. Engine State Reset & Penalty on Hard Interruption (Core)**
  - Identify core dialogue engine. Distinguish active synthesis override vs. active speech interruption.
  - If interrupted during speech, immediately cancel active tts_task.
  - Trigger relationship engine penalty for "Interrupting Elaina". Save to DB.
  - Ensure clean slate for incoming dialogue text.

- [ ] **15. Style-Bert-VITS2 Support (TTS Integration)**
  - Confirm that the current TTS provider architecture (GPT-SoVITS, Style-Bert) safely respects the `cancel_current_stream` flags without locking up audio resources.

The intended product behavior is:

- Bubble text may contain Chinese, Japanese, English, emoji, kaomoji,
  decorative symbols, and line breaks.
- Voice output uses exactly one selected language for one synthesis request.
- The LLM produces a dedicated `voice_text` and `voice_language`; display text
  is never treated as the authoritative TTS input.
- Deterministic backend preflight cleans and validates `voice_text` before an
  external engine is called.
- GPT-SoVITS exposes Chinese, English, and Japanese in the normal UI.
- Style-Bert-VITS2-JPEXTRA exposes Japanese only.
- Other registered engines expose only languages verified for their local
  runtime; an unverified language is not inferred from a generic engine claim.
- GPT-SoVITS applies both GPT and SoVITS weights as one successful route
  transition before synthesis.
- The selected engine either succeeds, skips with a structured reason, or
  reports its own failure. It never silently falls back to another engine.
- `instant` displays the completed bubble immediately.
- `voice_sync` begins revealing short display segments only after audio
  playback actually begins.
- The input textarea remains editable while a turn is active. Only submission
  is locked where needed.
- A direct new-message send during active playback or active voice reveal is a
  relationship-aware interruption.
- Typing, LLM generation, and waiting for TTS do not count as relationship
  interruptions, although an obsolete in-flight synthesis must still be
  cancelled or discarded.
- A polite stop action stops speech without a relationship penalty.
- Future languages, diagnostic `auto`, timed alignment, and tame behavior mode
  retain explicit hooks but are not productized in this repair.

## Existing Architecture Context

Documents read:

- `Docs/README.md`
  - Active work with remaining implementation belongs under `Docs/programs/`.
  - Daily implementation should use the engineering guide, at most one
    specialized document, and local code.
- `Docs/ENGINEERING_GUIDE.md`
  - No code change may begin without an active planning record.
  - Functional completion requires automated checks and a real local app run.
  - Each small completed update must be verified, recorded here, and committed
    before the next implementation step begins.
  - A successful Windows Tauri build must be synchronized to the configured
    Startup launch location and verified there.
  - Settings, protocol, capability, persistence, and event payloads are public
    contracts rather than incidental implementation details.
- `Docs/reference/BACKEND_PROTOCOL.md`
  - Dialogue and speech work use versioned command and object-event envelopes.
  - `correlation_id` identifies one operation; `causation_id` identifies what
    caused it.
  - Every started operation must emit exactly one terminal event with the same
    operation correlation ID.
  - Concurrent child operations need explicit identity instead of accidental
    correlation reuse.
  - Optional payload additions are patch-compatible, while removal or rename of
    envelope fields requires protocol-version work.
  - UI busy state and stale-result rejection must use canonical `object-event`
    lifecycle data.

Related planning records:

- `Docs/archive/TTS_VOICE_LANGUAGE_SYNC_AND_INTERRUPTION_PLAN.md`
  - Predecessor plan whose result record currently overstates completion.
- `Docs/archive/GPT_SOVITS_SETTINGS_AND_SYNTHESIS_FIX_PLAN.md`
  - Earlier GPT/SoVITS two-weight and synthesis repair context.
- `Docs/archive/HIGGS_AUDIO_TTS_PLAN.md`
  - Existing lazy-loaded provider and runtime-resource context.

## 2026-06-24 Voice Text Rewrite Timeout Repair

Status: **Completed**.

Scope:

- Reduce false `tts.voice_text.rewrite_timeout` failures caused by the
  hard-coded six-second rewrite budget being too short for local or remote
  reason-model latency.
- Preserve the existing safety boundary: mixed-language or target-language
  mismatched text must not be sent directly to TTS merely because rewrite is
  slow.

Affected surfaces:

- `crates/core/src/service/dialogue/service.rs`
- this planning and result record

Path/OS compatibility check:

- No filesystem path behavior changes.
- The change is provider-independent Rust dialogue timing behavior and remains
  platform-neutral.

Implementation steps:

1. Replace the inline six-second timeout with a named rewrite timeout constant.
2. Increase the rewrite wait budget enough for common local model latency while
   still bounding the turn.
3. Verify focused dialogue tests, workspace check, and diff hygiene.

Verification:

- `cargo test -p elaina-core service::dialogue -- --test-threads=1`
- `cargo check --workspace`
- `git diff --check`

Real-run plan:

- Not run for this focused timing repair. Existing behavior still emits a
  structured `voice_text_failed` if rewrite cannot complete within the bounded
  timeout.

Startup sync plan:

- Not applicable for this narrow backend timing update unless a full Tauri
  artifact rebuild is requested.

Rollback/follow-up risks:

- The user may wait longer before a no-voice outcome if the reason model is
  actually unavailable. A later settings-level timeout knob could make this
  configurable per model.
- Do not bypass the validator by sending mismatched-language text directly to
  TTS; that was the original quality/safety failure this rewrite path guards.

Changed:

- Replaced the inline six-second voice-text rewrite timeout with a named
  `VOICE_TEXT_REWRITE_TIMEOUT_SECS` constant.
- Increased the rewrite budget to 20 seconds so normal local or remote
  reason-model latency is less likely to emit a false
  `tts.voice_text.rewrite_timeout`.
- Preserved the validator behavior: if rewrite still times out, the turn emits
  structured `voice_text_failed` instead of sending unsafe mixed-language text
  to the TTS provider.

Verified:

- `cargo fmt --all -- --check`: passed.
- `cargo test -p elaina-core service::dialogue -- --test-threads=1`: passed,
  87 tests.
- `cargo check --workspace`: passed with existing warnings.
- `git diff --check`: passed with CRLF conversion warnings only.

Real-run result:

- Not run. The scoped change is a bounded backend timeout adjustment; provider
  synthesis behavior is unchanged.

Startup sync result:

- Not applicable for this narrow backend timing update. No Tauri artifacts were
  rebuilt or synchronized.

Problems encountered:

- None.

Remaining risks/follow-up:

- If the configured reason provider is offline or routinely slower than 20
  seconds, the user can still see `tts.voice_text.rewrite_timeout`; the next
  product step should make this timeout configurable or avoid rewrite by
  improving the prompt's dedicated `voice_text` contract.

Commit: `fix(tts): extend voice text rewrite timeout`.

## 2026-06-24 Voice Text Rewrite Source Repair

Status: **Completed**.

Scope:

- When `voice_text` fails validation because it is foreign-language or mixed,
  retry the rewrite from the parsed visible response instead of only rewriting
  the already-invalid `voice_text`.
- Preserve the validator boundary: the rewritten text must still pass target
  language validation before it is emitted as `voice_text_ready`.

Affected surfaces:

- `crates/core/src/service/dialogue/service.rs`
- this planning and result record

Path/OS compatibility check:

- No filesystem path behavior changes.
- The change is pure backend prompt/source selection and remains
  platform-neutral.

Implementation steps:

1. Add a helper that chooses a rewrite source from parsed display fields,
   preferring the target display language and falling back to other visible
   display text before the invalid `voice_text`.
2. Change the rewrite prompt from generic rewrite to explicit
   translate-or-rewrite into the target speech language.
3. Add focused unit coverage for rewrite-source selection.
4. Run focused dialogue tests, workspace check, formatting, and diff hygiene.

Verification:

- `cargo fmt --all -- --check`
- `cargo test -p elaina-core service::dialogue -- --test-threads=1`
- `cargo check --workspace`
- `git diff --check`

Real-run plan:

- Not run for this focused backend source-selection repair. Runtime behavior
  still depends on the configured reason model returning within the bounded
  rewrite timeout.

Startup sync plan:

- Not applicable for this narrow backend repair unless a full Tauri artifact
  rebuild is requested.

Rollback/follow-up risks:

- If parsed display text is incomplete, rewrite may still fail validation and
  safely emit `voice_text_failed`.
- A future stronger repair should make the primary model produce a correct
  dedicated `voice_text` more reliably so this rewrite path is rarely needed.

Changed:

- Added `select_voice_text_rewrite_source()` to choose rewrite input from the
  parsed visible reply, preferring the target display language, then other
  visible display text, and only then the invalid `voice_text`.
- Updated the rewrite prompt to translate or rewrite the selected source text
  into the target speech language, while preserving meaning and removing
  markup/decorations.
- Added focused unit coverage proving target display text is preferred and
  visible output is used before invalid mixed-language `voice_text`.

Verified:

- `cargo fmt --all -- --check`: passed.
- `cargo test -p elaina-core service::dialogue -- --test-threads=1`: passed,
  89 tests.
- `cargo check --workspace`: passed with existing warnings.
- `git diff --check`: passed with CRLF conversion warnings only.

Real-run result:

- Not run. The scoped evidence is focused unit coverage plus workspace check;
  live rewrite quality still depends on the configured reason model.

Startup sync result:

- Not applicable for this narrow backend source-selection repair. No Tauri
  artifacts were rebuilt or synchronized.

Problems encountered:

- None.

Remaining risks/follow-up:

- If the primary response lacks useful visible display text, rewrite can still
  fail safely. The durable fix remains strengthening the primary structured
  reply contract so `voice_text` is correct on first pass.

Commit: `fix(tts): rewrite voice text from visible reply`.

## Current Diagnosis / Baseline

The following ten items are the historical baseline that originally caused
Steps 1-10 to be planned. Later result records show which parts were changed.

The first 2026-06-06 read-only acceptance review found:

1. Speech result identity is broken across the frontend/backend boundary.
   - Dialogue events use a `turn_*` correlation ID.
   - `commandBus.synthesizeSpeech()` creates a new `task_*` correlation ID.
   - `useCompanionEventBridge` compares the speech event operation ID directly
     with the active dialogue turn ID.
   - A normally completed TTS event therefore fails the equality check and can
     be discarded before playback.

2. The old and new language models still coexist operationally.
   - Settings UI writes `companion.tts_speech_language`.
   - `App.tsx`, `useCompanionDialogueStream`, and helper functions still use
     `tts_speech_mode` to choose or prioritize voice text.
   - The active `Config/setting.yaml` observed during review did not yet contain
     the new language preference and display-mode fields; runtime defaults mask
     that persistence gap.

3. `voice_text` is not yet an independent LLM output contract.
   - The prompt asks for display-language regions.
   - The parser derives `voice_text` from the selected display region.
   - Emoji/kaomoji-rich display text can therefore still become the initial TTS
     candidate before deterministic cleaning.
   - The planned one-background-rewrite recovery path is absent.

4. Backend preflight is incomplete.
   - It checks whether a provider advertises the selected language.
   - Style-Bert only checks for the presence of Japanese kana; mixed Japanese,
     Chinese, and Latin runs can still pass.
   - GPT-SoVITS lacks target-language script validation.
   - Structured outcomes do not yet distinguish rewrite-required, safe skip,
     provider offline, model/weight failure, invalid audio, and cancellation.

5. GPT-SoVITS weight application is not transactional.
   - The current-weight cache can be updated before both remote weight-setting
     calls succeed.
   - Failed weight changes can therefore suppress a required retry.
   - Weight-setting failures are logged in some paths and synthesis continues,
     allowing a later `/tts` request to fail with HTTP 400.

6. Provider routing has two competing paths.
   - `TtsService` first constructs `provider.{normalized-service-id}` object IDs.
   - Registered concrete provider IDs use names such as
     `provider.gpt_sovits` and `provider.style_bert`.
   - The registry lookup can miss and fall into service-local provider
     branching.
   - Concrete provider objects also retain startup-time config snapshots, which
     would become stale if the registry path began matching.

7. Cancellation is not end-to-end.
   - New user input stops frontend audio.
   - Dialogue interruption does not cancel an active speech request.
   - The multimodal actor awaits synthesis while processing its command, so it
     cannot consume a cancellation command through the same serial loop.
   - A cancelled or obsolete result can still consume model time and publish a
     cache entry unless guarded by backend operation state.

8. Voice-sync reveal is tied to event receipt, not proven audio start.
   - The reveal starts immediately before `playWav`.
   - There is no playback-start callback, duration-based progress source, or
     guaranteed final reveal on normal audio completion.
   - The current correlation mismatch makes the reveal/playback branch
     unreachable for normal speech events.

9. Interruption handling is a simplified first pass.
   - Detection depends on the display string `statusText === "speaking"`.
   - The command records a fixed relationship penalty.
   - Played ratio, current mood, relationship phase, a 60-second consecutive
     interruption window, polite-stop distinction, and policy mode are absent.
   - The next-turn awareness path relies on a frontend-provided English
     `audioContext` string instead of a backend-owned one-shot interaction cue.

10. Acceptance evidence is incomplete or inconsistent.
    - Steps 5, 6, and 7 were combined into one commit despite the planned commit
      cadence.
    - No distinct step 8 acceptance commit exists.
    - The predecessor plan says Startup sync was not applicable, although the
      release/debug executables later present in `Startup/` matched their build
      outputs by SHA256.
    - Static checks passed, but no automated test covered dialogue-to-speech
      parent identity or the frontend playback acceptance predicate.
    - During review, `cargo test --workspace` passed 329 tests with 7 ignored,
    and `npm --prefix Web run build` passed. These results do not prove the
    functional speech path.

## 2026-06-06 Post-Implementation Re-Audit

The second read-only audit reviewed commits `813fccc` through `d924113`, reran
the automated gates, inspected the current source, and checked local service
ports. It found that the implementation is substantial but the plan was closed
before satisfying its own completion definition.

Confirmed complete or materially improved:

- Dialogue `turn_id` and child `speech_id` are separate and carried through the
  speech lifecycle.
- The frontend uses two-key speech/turn acceptance instead of comparing the two
  IDs directly.
- Speech synthesis can be cancelled through the multimodal actor, and terminal
  cancellation behavior has automated coverage.
- The settings engine card contains separate GPT and SoVITS weight selectors.
- Local model scanning supplies independent V2ProPlus and V4 weight pairs.
- GPT/SoVITS applied-weight cache publication occurs only after both remote
  weight-setting requests succeed.
- `【VOICE】` is parsed as an independent voice-text region and preferred over
  display text.
- Cross-engine fallback was removed from the ordinary TTS dispatch path.
- `voice_sync` reveal begins from the audio playback-start callback.
- The main companion text input remains editable; the send button and Enter
  submission use the current lock state.
- A backend-persisted one-shot interruption cue exists and can be consumed by
  the next dialogue prompt.
- Provider status no longer claims that port-online automatically means
  model-ready.
- The Windows release executable was built and synchronized to Startup for the
  Step 10 build.

Unresolved problems that reopen this plan:

1. **GPT-SoVITS mandatory real-run acceptance is missing.**
   - V2ProPlus port 9880 and V4 port 9881 were offline during Step 10.
   - Chinese, English, and Japanese synthesis were not heard in the repaired
     application.
   - Independent GPT-only and SoVITS-only weight changes were not observed
     against live services.
   - Pre-repair logs are not acceptable evidence for post-repair behavior.

2. **Target-language preflight and bounded rewrite are incomplete.**
   - Style-Bert rejects text without Japanese kana but still permits meaningful
     mixed-language content.
   - GPT-SoVITS accepts advertised `zh`, `en`, or `ja` without validating that
     `voice_text` matches the selected target language.
   - No one-attempt background rewrite path exists.
   - No structured preflight outcome distinguishes rewrite, skip, provider
     failure, cancellation, and invalid audio.

3. **Provider routing still has mismatched identities and stale-context risk.**
   - `TtsService` looks up `provider.{canonical-service-id}` while registered
     objects use IDs such as `provider.gpt_sovits` and
     `provider.style_bert`.
   - Registry lookup therefore misses normal local providers and falls into a
     second static dispatch tree.
   - Concrete provider objects retain startup-time `RuntimeConfig` snapshots.
   - The GPT provider object's advertised languages omit English even though
     the service matrix exposes `zh`, `en`, and `ja`.

4. **Cancellation does not guard the final cache publication boundary.**
   - Actor cancellation aborts the task, but TTS cache publication itself does
     not check an operation cancellation/stale token immediately before rename.
   - A late result may still publish a cache file after the user has replaced
     the speech operation.
   - Temporary cache files are not governed by a documented cleanup policy.

5. **Playback/reveal completion and polite stop remain incomplete.**
   - Audio start correctly begins reveal, but normal audio completion does not
     explicitly reveal all remaining display text before hide scheduling.
   - Reveal timing is estimated independently of actual audio duration and
     progress.
   - No explicit speech/playback/reveal state machine owns interruption
     classification.
   - No dedicated polite-stop control exists.

6. **Relationship-aware interruption policy remains a fixed penalty.**
   - `record_user_interruption()` always subtracts fixed intimacy and trust
     values.
   - Played ratio, elapsed/duration, current mood, relationship phase, and
     consecutive count do not participate in the penalty calculation.
   - The frontend still adds the English sentence
     `User interrupted Elaina mid-sentence while she was speaking.` to
     `audio_context`.
   - There is no stable `normal`/`tame` policy interface; tame mode therefore
     has no inert hook.

7. **Legacy `tts_speech_mode` was not thoroughly removed.**
   - Rust config, TypeScript config types, old mode labels/options/helpers, and
     the active YAML key remain.
   - The field is mostly non-operational, but the locked product decision was
     to remove it rather than preserve a second language model indefinitely.

8. **The regression gate is too shallow for closure.**
   - The new release assertions mainly test whether source files contain
     selected strings.
   - They do not execute frontend speech acceptance, playback completion,
     editable-input/send-lock behavior, language rewrite, provider identity,
     stale-cache prevention, or interruption-policy behavior.

Audit verification:

- `cargo test --workspace`: 350 passed, 7 ignored, 0 failed in the re-audit.
- `npm --prefix Web run build`: passed TypeScript, protocol, window-shell,
  release-gate, Linux compatibility, core-boundary, and Vite build checks.
- `node Web/scripts/check-release-gate.mjs`: passed, while still failing to
  cover the behavior gaps above.
- Ports 5000, 9880, 9881, and 9882 were all offline during the re-audit.
- These automated results prove build health, not product completion.

## 2026-06-06 Third Re-Audit And Recovery Baseline

The third read-only audit reviewed commits `6cc2740` and `cbc78ba`, reran the
workspace tests and frontend build, inspected the active source, checked all
configured TTS ports, and compared the release and Startup executables.

New or still-unresolved blockers:

1. **One direct interruption is recorded twice.**
   - `AppRuntime::dispatch_authorized()` records `UserInterruption`.
   - The Tauri protocol command handler records the same event again after the
     command succeeds.
   - One user action can therefore apply two relationship penalties and advance
     the consecutive-interruption counter twice.
2. **The direct-interruption cue has an ordering race.**
   - The frontend starts `interruptDialogue()` without awaiting it, then can
     immediately submit the replacement dialogue.
   - The next prompt may be assembled before the backend cue exists.
3. **Cancellation can lose its terminal event.**
   - The actor aborts the worker task that is also responsible for sending
     `SpeechCompletion::Cancelled`.
   - The existing test constructs the enum variant but does not execute actor
     cancellation, so it cannot prove exactly-one-terminal behavior.
4. **Target-language validation is permissive and split across paths.**
   - One kana, one Han character, or one ASCII letter is enough to classify an
     otherwise mixed candidate as acceptable in several cases.
   - Standalone TTS still uses older provider-specific checks rather than the
     shared validator.
   - Rewrite success, rewrite failure, mixed-language dominance, names,
     acronyms, emoji, and kaomoji do not have table-driven coverage.
5. **GPT-SoVITS weight transitions are not serialized as one transaction.**
   - The current mutex protects cache inspection/update but is released before
     the two remote weight-setting calls.
   - Concurrent requests can interleave GPT and SoVITS model pairs.
6. **Playback and interruption UI work is only partial.**
   - Input editability and a polite-stop control are present.
   - Error handling can invoke both the error callback and the normal completion
     callback.
   - Structured lifecycle and interruption-kind evidence are still absent.
7. **Relationship policy remains a fixed penalty.**
   - Played ratio, elapsed/duration, mood, relationship phase, interruption
     kind, and repeated-interruption caps are not part of the calculation.
8. **Legacy and repository cleanup remain open.**
   - `tts_speech_mode` still exists in Rust and TypeScript runtime config.
   - Nine temporary `patch_*` or `redo_steps` mutation scripts are committed at
     repository root and have no runtime ownership.
9. **The running artifact is stale and all TTS services are offline.**
   - `target/release/elaina-tauri.exe` and `Startup/elaina-tauri.exe` both have
     the 15:12 build hash, predating the 20:59 and 22:47 repair commits.
   - Ports 5000, 9880, 9881, and 9882 were all offline.
   - No `elaina-tauri` process was running.

Third-audit verification:

- `cargo test --workspace`: 353 passed, 7 ignored, 0 failed.
- `npm --prefix Web run build`: passed all configured checks and Vite build.
- `node Web/scripts/check-release-gate.mjs`: passed, but remains primarily a
  source-shape gate.
- Git worktree was clean before this planning update.

These results establish a compilable baseline only. They do not satisfy live
TTS, interruption, cancellation, weight-switching, or Startup acceptance.

## Completion Definition

This repair is complete only when all of the following are true:

- A speech operation has its own `speech_id` and explicitly carries its parent
  `turn_id`.
- Frontend acceptance checks both identities without comparing a speech ID to a
  dialogue ID.
- A stale speech result cannot play audio, reveal text, or publish a cache file.
- Normal Style-Bert Japanese synthesis produces audible playback in the app.
- Normal GPT-SoVITS synthesis produces audible playback for `zh`, `en`, and
  `ja` with the selected GPT and SoVITS weights.
- Mixed or wrong-language `voice_text` is rewritten once or skipped before the
  provider request.
- No cross-engine fallback runs on provider, model, weight, HTTP, or VRAM
  failure.
- `voice_sync`, `instant`, input editability, send locking, direct
  interruption, synthesis cancellation, and polite stop are verified in the
  running application.
- Relationship changes use the backend interruption policy and the next reply
  can consume a backend-owned interruption cue.
- The release executable is built, synchronized to Startup, hash-verified, and
  launched from the Startup path.
- This result record contains commands, observed scenarios, logs/errors,
  Startup evidence, remaining risks, and every implementation commit.

Passing compilation or unit tests alone must never mark this plan complete.

## Scope

In scope:

- Repair parent-turn and child-speech identity across command and event payloads.
- Add a cancellable or stale-safe speech-operation lifecycle.
- Remove operational dependence on `tts_speech_mode`.
- Persist explicit voice language, provider language preferences, and response
  display mode.
- Add an explicit LLM `voice_text` output region and bounded rewrite recovery.
- Add strict target-language preflight for Chinese, English, and Japanese.
- Make GPT-SoVITS two-weight activation atomic and retryable.
- Unify provider resolution around canonical provider IDs and live request
  context.
- Preserve backend-owned provider capability and runtime readiness discovery.
- Harden audio validation and cache publication.
- Repair instant/voice-sync display and playback sequencing.
- Keep input editable while separating submission lock, cancellation, and
  interruption semantics.
- Implement the normal interruption policy with relationship/emotion context.
- Leave unimplemented future-mode hooks in stable interfaces.
- Add cross-layer tests that reproduce the reviewed failure.
- Perform full real-run, Startup sync, and restart verification.

Out of scope:

- Mixed-language synthesized output.
- GPT-SoVITS `auto`, `all_*`, Cantonese, Korean, Russian, French, or German in
  the normal UI.
- Retraining or replacing GPT-SoVITS, Style-Bert, or Higgs model weights.
- Broad changes to external engine repositories.
- Forced alignment, phoneme timing, or word-level subtitle alignment.
- Full tame-mode personality behavior.
- A general frontend testing-framework migration unrelated to this flow.
- Reintroducing any cross-engine fallback.

## Locked Product Decisions

- `interaction_language` controls bubble selection only.
- `tts_speech_language` controls voice output only.
- `tts_speech_mode` may be read once for legacy migration but must not drive
  runtime behavior, UI state, prompt behavior, or speech selection afterward.
- GPT-SoVITS normal languages are exactly `zh`, `en`, and `ja`.
- Style-Bert normal language is exactly `ja`.
- Higgs and future providers expose only locally verified normal UI languages.
- Display text retains emoji, kaomoji, and decorative symbols.
- `voice_text` is an independent plain speakable field generated in the main
  LLM reply.
- Deterministic preflight may request one background rewrite. A second failure
  skips voice and immediately reveals the complete display bubble.
- No per-turn user confirmation is added.
- Normal speech never changes providers automatically.
- A new message while speech is only synthesizing cancels/invalidates obsolete
  speech but causes no relationship penalty.
- A new message during actual playback or active voice-sync reveal is a direct
  interruption and can affect relationship state.
- Polite stop has no relationship penalty.
- The normal relationship policy is implemented now. A `tame` policy hook is
  retained but has no behavior until a separate feature explicitly enables it.

## Protocol And State Model

### Dialogue Identity

- `turn_id`
  - The dialogue command correlation ID.
  - Used by dialogue deltas, `ReplyParsed`, and `VoiceTextReady`.
  - Remains stable for one user-visible dialogue turn.

### Speech Identity

- `speech_id`
  - The speech command correlation ID.
  - Used by speech started/delta/terminal lifecycle events.
  - Never compared directly with `turn_id`.

### Parent Link

Normal companion speech requests and events carry:

```json
{
  "turn_id": "turn_...",
  "voice_language": "ja",
  "origin": "companion_dialogue"
}
```

Rules:

- `VoiceTextReady.correlation_id` remains the parent `turn_id`.
- `speech_synthesize.correlation_id` is the child `speech_id`.
- Speech lifecycle and `tts_synthesized` payloads echo `turn_id`.
- The frontend accepts a speech result only when:
  - its `speech_id` is the currently tracked speech operation, and
  - its `turn_id` is the currently active dialogue turn.
- Standalone/manual TTS may omit `turn_id`, but companion dialogue may not.
- Every started `speech_id` emits exactly one of `finished`, `failed`, or
  `cancelled`.

### Speech Operation State

Backend state for an active speech operation must include:

- `speech_id`
- optional `turn_id`
- provider and model/weight identity
- voice language
- cancellation token or abort handle
- lifecycle phase
- stale/cancelled flag
- cache temporary path, if created

Frontend state must separately track:

- active dialogue turn
- active speech operation
- synthesis waiting
- playback started
- playback progress/duration
- reveal active
- submission locked

Do not infer these states from one human-readable status string.

## Voice Text Contract

The main LLM reply contract should contain:

```text
【MOOD】
...
【ACTION】
...
【ZH】
...
【JA】
...
【EN】        # required only when the display/voice contract needs it
...
【VOICE】
...
```

`【VOICE】` rules:

- It is written in the selected `tts_speech_language`.
- It expresses the same response as the visible bubble.
- It excludes emoji, kaomoji, action labels, inner thoughts, stage directions,
  Markdown, and decorative symbols.
- It contains only material intended to be spoken.
- It is not assembled by concatenating multiple display-language regions.

Migration behavior:

- Parser support for replies without `【VOICE】` may derive one candidate from
  the selected display region.
- The derived candidate is treated as untrusted and must pass the same
  deterministic preflight.
- Missing/invalid `【VOICE】` may trigger one background rewrite request
  containing only the target language and intended meaning.
- If rewrite fails, voice is skipped without blocking the visible response.

`VoiceTextReady` must include:

- `text`
- `language`
- `mood`
- `correlation_id` / parent `turn_id`
- optional validation metadata that does not expose prompt internals

## Language Preflight Contract

Preflight returns one structured outcome:

- `ready`
  - Contains cleaned single-language text.
- `rewrite_required`
  - Contains a stable reason code and target language.
- `skip`
  - Contains a user-safe reason and diagnostic detail.
- `failure`
  - Contains a structured provider/configuration error.

Required reason codes include:

- `tts.voice_text.empty`
- `tts.voice_text.decorations_only`
- `tts.voice_text.language_mismatch`
- `tts.voice_text.mixed_language`
- `tts.voice_text.rewrite_failed`
- `tts.provider.unsupported_language`
- `tts.provider.offline`
- `tts.provider.not_ready`
- `tts.provider.weight_update_failed`
- `tts.provider.request_failed`
- `tts.provider.invalid_audio`
- `tts.operation.cancelled`
- `tts.operation.stale`

Language policy:

- `ja`
  - Requires Japanese kana after cleaning.
  - Allows Japanese Han characters, Japanese punctuation, and digits.
  - Latin alphabet runs or Chinese-only text trigger rewrite rather than direct
    Style-Bert/GPT dispatch.
- `zh`
  - Requires Han characters after cleaning.
  - Rejects kana.
  - Nontrivial Latin alphabet runs trigger rewrite.
- `en`
  - Requires Latin alphabet words.
  - Rejects Han and kana.
- Emoji and recognized kaomoji/decorative runs are removed from voice text.
- Their presence may remain available as display/emotion metadata.
- Short numbers and punctuation do not independently make text mixed-language.

Test vectors must cover:

- clean `zh`, `en`, and `ja`
- Han-only text under `ja`
- kana plus Chinese sentence
- Japanese plus English words
- Chinese plus English words
- emoji-only and kaomoji-only text
- display text with emoji and clean independent voice text
- punctuation-only text
- model names/acronyms requiring rewrite

## GPT-SoVITS Weight Contract

For GPT-SoVITS V2ProPlus and V4:

- The effective model selection contains one GPT weight and one SoVITS weight.
- Provider-specific weight directories remain explicit.
- Weight paths are passed with structured query construction, not manual URL
  concatenation.
- Both `set_gpt_weights` and `set_sovits_weights` must return success.
- The in-memory applied-weight cache updates only after both calls succeed.
- A partial failure leaves the prior applied state intact and allows retry.
- Concurrent requests for the same provider serialize weight transitions.
- Service restart invalidates the applied-weight cache.
- V2ProPlus and V4 keep separate applied state.
- A weight transition failure prevents `/tts` dispatch and returns
  `tts.provider.weight_update_failed`.
- The normal UI continues to expose two selectors and persists their joined
  route model without replacing one weight with the other.

## Provider And Readiness Contract

- Canonical provider IDs must be shared by:
  - config normalization
  - provider catalog
  - object registry
  - service manager
  - capability matrix
  - frontend settings
- `TtsService` must not depend on a registry lookup that can never match and
  then silently use a second provider-dispatch implementation.
- Provider adapters receive a live resolved synthesis context rather than a
  startup-time `RuntimeConfig` snapshot.
- Static capability and runtime status remain separate.
- Runtime status distinguishes:
  - process stopped/starting/running/failed
  - model unknown/unloaded/loading/ready/failed
- Port-online alone may report process availability, not verified model
  readiness.
- Unknown readiness is displayed and handled as `unknown`, not `ready`.
- Higgs lazy-load status continues through its model-status route.
- Style-Bert and GPT readiness use available health/model endpoints where
  practical; otherwise they report process online plus model unknown.
- Resource failures, including VRAM exhaustion, remain attached to the selected
  provider.

## Audio And Cache Contract

- Successful provider output must pass common WAV validation.
- Cache hits must also remain structurally valid.
- Cache identity includes:
  - provider
  - provider version when available
  - model and both GPT/SoVITS weights
  - voice language
  - cleaned voice text
  - mood/style inputs
  - reference-audio identity
- Reference-audio identity must change when the selected file changes; path
  alone is insufficient if content can be replaced in place.
- Provider output is written to a temporary file first.
- Validation and cancellation/stale checks run before atomic cache publication.
- A cancelled or stale operation cannot publish its temporary result.
- Temporary files are removed after failure/cancellation when practical.
- No provider failure reads a cache entry belonging to another provider,
  language, model, reference voice, or mood.

## Affected Surfaces

Planning/result record:

- `Docs/programs/TTS_PIPELINE_REPAIR_AND_ACCEPTANCE_PLAN.md`

Configuration and capability discovery:

- `Config/setting.yaml`
- `crates/core/src/infra/loader/config.rs`
- `crates/core/src/infra/providers/catalog.rs`
- `crates/core/src/infra/providers/tts_provider_trait.rs`
- `crates/core/src/infra/providers/tts_gpt_sovits.rs`
- `crates/core/src/infra/providers/tts_style_bert.rs`
- `crates/core/src/infra/loader/bootstrap.rs`
- `crates/core/src/runtime/tts_scan.rs`

Protocol and event contracts:

- `crates/core/src/interface/command.rs`
- `crates/core/src/interface/event.rs`
- `crates/core/src/interface/reply.rs`
- `crates/core/src/interface/semantic_events.rs`
- `crates/core/src/interface/bus_mirror.rs`
- `crates/tauri/src/commands/protocol.rs`
- `Web/src/Service/commandBus.ts`
- `Web/src/Service/eventBus.ts`
- `Web/src/Service/objectEvents.ts`
- `Web/src/Service/objectRuntimeState.ts`
- `Web/scripts/check-speech-playback-lifecycle.mjs` (align the existing RP
  malformed-beat fixture with the new pending-speech state)

Dialogue and voice-text production:

- `crates/core/src/service/dialogue/prompt_builder.rs`
- `crates/core/src/service/dialogue/bilingual_parser.rs`
- `crates/core/src/service/dialogue/reply_pipeline/*`
- `crates/core/src/service/dialogue/service.rs`
- `Web/src/Service/dialogue.ts`

Speech synthesis and provider lifecycle:

- `crates/core/src/engine/multimodal_engine.rs`
- `crates/core/src/service/speech/tts.rs`
- `crates/core/src/service/speech/tts_providers.rs`
- `crates/core/src/service/speech/tts_wav.rs`
- `crates/core/src/service/speech/tts_preflight.rs`
- `crates/core/src/service/speech/tts_service_manager.rs`
- `crates/core/src/infra/supervisor/*`

Frontend interaction:

- `Web/src/App.tsx`
- `Web/src/Service/tts.ts`
- `Web/src/Service/audio.ts`
- `Web/src/Service/useCompanionAudio.ts`
- `Web/src/Service/useCompanionVoice.ts`
- `Web/src/Service/useCompanionDialogueStream.ts`
- `Web/src/Service/useCompanionEventBridge.ts`
- `Web/src/Service/useCompanionChatController.ts`
- `Web/src/Service/settings/modelSettings.ts`
- `Web/src/Service/settings/ttsServiceSettings.ts`
- `Web/src/UI/Settings/SettingsTabGeneral.tsx`
- `Web/src/UI/DialoguePlatform/DialogueInput.tsx`
- `Web/src/UI/ControlBar.tsx`

Life/relationship behavior:

- `crates/core/src/domain/life/emotion.rs`
- `crates/core/src/domain/life/relationship.rs`
- `crates/core/src/domain/life/rules.rs`
- `crates/core/src/domain/life/state.rs`
- `crates/core/src/engine/life/mod.rs`
- related Life persistence and prompt-context integration chosen during
  implementation

Deployment:

- existing platform-aware Startup deployment route
- `Startup/elaina-tauri.exe` as the local observed deployment target, resolved
  through the documented project/deployment mechanism rather than production
  hardcoding

## Constraints

Path handling:

- Do not add machine-specific absolute paths to production code.
- Model, weight, reference-audio, cache, and Startup paths must use project-root,
  platform, runtime, or user-configured helpers.

OS compatibility:

- Cancellation and process readiness must not assume Windows process behavior.
- Windows Startup sync uses the existing documented deployment route.
- Non-Windows autostart support reports supported/degraded/unsupported/unknown.

Layer and protocol boundaries:

- Backend owns provider capability, language validation, cancellation outcome,
  cache publication, and relationship consequences.
- Frontend owns user interaction timing, playback progress observation, and
  presentation, but sends structured facts instead of applying relationship
  penalties itself.
- Tauri transport remains a thin adapter.
- New payload fields are optional during migration where required by protocol
  compatibility.
- Provider errors use structured codes rather than frontend string matching.
- One speech operation has one terminal lifecycle event.

Interaction speed:

- Do not add a per-turn confirmation.
- Limit voice rewrite recovery to one background request.
- Visible text must not wait indefinitely for TTS.
- On skip/failure/cancellation without replacement speech, reveal full text
  immediately.

Documentation and commits:

- After each implementation step:
  1. run the scoped verification,
  2. update this plan's result record,
  3. stage only that step plus this plan,
  4. commit before starting the next step.
- Do not combine future steps 1-8 into one commit.
- Preserve unrelated staged or untracked user work.

## Implementation Direction

### Step 1: Repair The Dialogue/Speech Identity Contract

Implementation:

- Add optional `turn_id`, `voice_language`, and `origin` fields to the
  `speech_synthesize` payload.
- Let the speech command retain its own `speech_id` correlation.
- Echo `turn_id` in speech started, synthesized, failed, cancelled, and terminal
  payloads.
- Extend frontend object-event effects to expose both `speech_id` and parent
  `turn_id`.
- Track the active speech operation separately from the active dialogue turn.
- Replace the invalid `speech_id === turn_id` predicate with a two-key match.
- Ensure `VoiceTextReady` is accepted only for its matching dialogue turn.
- Add protocol tests proving parent identity survives:
  `CommandBus -> Tauri -> MultimodalEngine -> object-event -> frontend reducer`.

Acceptance:

- A valid child speech result for the active turn reaches playback.
- A result with the wrong `turn_id` is ignored.
- A result with an obsolete `speech_id` is ignored.
- Dialogue and speech each emit exactly one terminal lifecycle event.

Commit checkpoint:

- Run targeted Rust protocol/multimodal tests and the frontend protocol/build
  checks.
- Update this plan with changed files and results.
- Commit as a standalone identity-contract repair before step 2.

### Step 2: Add Backend Speech Cancellation And Stale Publication Guards

Implementation:

- Add a typed speech-cancel command using `speech_id` and optional `turn_id`.
- Refactor speech execution so cancellation can be received while provider work
  is pending; do not block the only actor loop on the provider future.
- Store active speech cancellation state by `speech_id`.
- Drop or abort the provider future when supported.
- For non-cooperative providers, mark the operation stale and reject late
  output before event publication, cache publication, playback, or reveal.
- Emit one `cancelled` terminal event.
- Make new-turn submission cancel obsolete synthesis without recording a
  relationship interruption unless playback/reveal had started.
- Keep direct dialogue interruption separate from speech cancellation.

Acceptance:

- Cancelling during synthesis yields no playable event and no final cache file.
- A late provider result after cancellation is ignored.
- A new dialogue turn can begin without waiting for obsolete synthesis.
- Cancellation cannot produce both `cancelled` and `finished`.

Commit checkpoint:

- Run cancellation/lifecycle tests, update this plan, and commit before step 3.

### Step 3: Complete Explicit Language Configuration Migration

Implementation:

- Make `tts_speech_language` the only runtime voice-language source.
- Retain `tts_speech_mode` only as a deserialization migration input if required.
- Remove its use from `App.tsx`, dialogue helpers, settings controllers,
  notices, prompt selection, and provider requests.
- Remove normal UI `auto`/mixed voice choices.
- Validate provider-specific saved language preferences against backend
  capabilities.
- Correct invalid persisted preferences to the provider default and persist the
  correction.
- Persist:
  - `tts_speech_language`
  - `tts_provider_language_preferences`
  - `response_display_mode`
- Keep interaction language independent.
- Update settings notices to name the actual language, not the legacy mode.

Acceptance:

- Repository search finds no operational `tts_speech_mode` reads outside the
  migration boundary and migration tests.
- Switching providers restores the correct provider-local language.
- Restart preserves provider, two weights/model, voice language, and display
  mode.
- Style-Bert cannot select non-Japanese.
- GPT-SoVITS normal UI lists only Chinese, English, and Japanese.

Commit checkpoint:

- Run config migration tests and frontend build, update this plan, and commit
  before step 4.

### Step 4: Implement The Independent LLM Voice-Text Contract

Implementation:

- Add explicit `【VOICE】` prompt instructions.
- Parse and store `voice_text` independently from display regions.
- Preserve emoji, kaomoji, and decorative content in display fields.
- Extend semantic payloads and TypeScript consumers with `language` and matching
  parent-turn identity.
- Implement one bounded background rewrite for missing or invalid voice text.
- Do not block bubble display while rewrite is attempted.
- On rewrite failure, return a structured skip and reveal full display text.
- Remove frontend display-text fallback as the authoritative normal speech
  source.

Acceptance:

- Display text with emoji produces clean independent voice text.
- Chinese, English, and Japanese voice fields remain semantically aligned with
  the visible response.
- Missing/invalid voice text performs at most one rewrite.
- Failure after rewrite does not call an external TTS provider.

Commit checkpoint:

- Run parser, prompt, semantic-event, and dialogue tests; update this plan and
  commit before step 5.

### Step 5: Harden Preflight, Provider Routing, Weights, Audio, And Cache

Implementation:

- Centralize target-language preflight in `tts_preflight`.
- Implement the structured outcomes and reason codes in this plan.
- Add provider-specific required-input checks.
- Align canonical provider IDs across registry, service manager, config, and UI.
- Replace stale provider config snapshots with a live synthesis context.
- Remove duplicate/unreachable provider dispatch paths.
- Make GPT/SoVITS two-weight activation transactional, serialized, and
  retryable.
- Fail before `/tts` when either weight update fails.
- Preserve the no-cross-engine-fallback rule for every failure category.
- Validate provider bytes and WAV layout before publishing.
- Write validated results through temporary files and atomic cache publication.
- Expand cache identity to include every relevant provider/model/language/voice
  input.
- Check cancellation/stale state immediately before cache publication.

Acceptance:

- Mixed/wrong-language vectors never reach providers.
- GPT weight-update failure remains retryable and does not poison applied state.
- V2ProPlus and V4 maintain independent two-weight state.
- Invalid audio is rejected.
- Cancelled output is not cached.
- Search and tests prove there is no ordinary cross-engine fallback loop.

Commit checkpoint:

- Run speech/provider/cache/WAV tests, update this plan, and commit before step 6.

### Step 6: Repair Playback, Voice-Sync Reveal, And Submission Locking

Implementation:

- Add an audio playback-start callback and progress/duration reporting.
- Start `voice_sync` reveal only after playback-start confirmation.
- Use short sentence/segment reveal with stable estimated timing.
- Ensure the full display text is visible by playback completion.
- Reveal full text immediately on preflight skip, provider failure,
  cancellation without replacement, or empty audio.
- Keep `instant` behavior immediate.
- Keep textarea editing enabled while dialogue/TTS work is active.
- Lock only send button and Enter submission during non-interruptible turn
  phases.
- Permit a deliberate new send during active playback/reveal through the
  interruption path.
- Replace status-string inference with explicit speech/playback/reveal state.
- Add a polite stop control using an icon and tooltip if the current control
  surface lacks one.

Acceptance:

- Voice-sync never reveals before audio begins.
- Instant mode remains immediate.
- Typing remains available throughout generation and speech.
- Enter/send behavior matches the explicit submission state.
- TTS skip/failure never leaves an invisible completed bubble.
- Polite stop stops audio and reveal without relationship penalty.

Commit checkpoint:

- Run frontend build and focused controller/reducer tests, update this plan, and
  commit before step 7.

### Step 7: Complete Relationship-Aware Interruption Policy

Implementation:

- Define interruption kinds:
  - `direct_send`
  - `polite_stop`
  - `synthesis_replaced`
- Emit relationship interruption only for `direct_send` after playback or
  reveal has started.
- Include structured facts:
  - `turn_id`
  - `speech_id`
  - current mood
  - playback elapsed and duration
  - played ratio
  - interaction timestamp
- Compute relationship phase/score and 60-second consecutive count in backend
  domain/runtime state.
- Apply a conservative, capped normal-mode policy using:
  - played ratio
  - current mood
  - relationship phase
  - consecutive interruption count
- Perturb emotion and relationship state through Life OS ownership.
- Store a one-shot backend-owned recent-interruption cue for the next dialogue
  prompt.
- Consume/expire the cue after it is used.
- Remove dependence on the frontend English `audioContext` sentence as the
  authority for interruption awareness.
- Add a policy enum/trait hook for future `normal` and `tame` modes; implement
  only `normal`.

Acceptance:

- Typing and synthesis waiting cause no relationship penalty.
- Direct send during playback/reveal applies the backend policy once.
- Polite stop applies no penalty.
- Consecutive direct interruptions within 60 seconds escalate conservatively.
- The next reply can naturally acknowledge the interruption using the backend
  cue.
- The cue does not repeat indefinitely.

Commit checkpoint:

- Run Life/domain/persistence/protocol tests, update this plan, and commit before
  step 8.

### Step 8: Complete Provider Readiness And Diagnostics

Implementation:

- Keep static capabilities separate from runtime status.
- Report process and model state independently.
- Do not label port-online as model-ready without a verified probe.
- Preserve Higgs lazy-load status.
- Add truthful unknown/degraded states for providers without a model-ready
  endpoint.
- Surface sanitized structured last errors.
- Ensure every registered TTS service appears in the capability/status matrix
  or is explicitly unsupported/degraded.
- Make settings readiness checks consume the backend matrix rather than a
  drifting frontend provider table.

Acceptance:

- Stopped, starting, online-model-unknown, loading, ready, and failed states are
  distinguishable where supported.
- An offline or unready selected provider produces a readable selected-provider
  error and no fallback.
- The settings language selector remains capability-driven.

Commit checkpoint:

- Run supervisor/provider-matrix tests and frontend build, update this plan, and
  commit before step 9.

### Step 9: Automated Regression Gate

Implementation:

- Add a regression test for the original correlation mismatch.
- Add a frontend pure reducer/controller test for speech result acceptance.
- Add cancellation and exactly-one-terminal tests.
- Add language preflight tables for all required vectors.
- Add config migration and restart-persistence tests.
- Add GPT two-weight failure/retry tests.
- Add cache identity/publication tests.
- Add interruption policy and one-shot prompt-cue tests.
- Add a release-gate assertion that normal companion speech has no frontend
  HTTP fallback or cross-engine fallback.

Acceptance:

- The test suite fails when a child speech ID is compared directly with its
  parent turn ID.
- The test suite fails when old `tts_speech_mode` becomes operational again.
- The test suite fails when fallback routing is reintroduced.
- The test suite fails when a cancelled speech result can publish.

Commit checkpoint:

- Run all automated gates listed below, update this plan, and commit the
  regression gate before real-run acceptance.

### Step 10: Real-Run Acceptance, Startup Sync, And Closure

Implementation/verification:

- Start required local TTS services through the managed route.
- Run the complete scenario matrix below.
- Capture provider, language, model/weights, turn ID, speech ID, outcome, and
  observed playback result in this plan.
- Build the Windows Tauri release application.
- Synchronize the release executable to the configured Startup location.
- Verify source and Startup SHA256 hashes match.
- Launch the Startup executable and rerun representative Style-Bert and
  GPT-SoVITS scenarios.
- Record any engine/environment blocker rather than marking the plan complete.

Acceptance:

- All mandatory scenarios pass from the Startup-launched release build.
- Result records contain actual evidence, not inferred statements.
- Remaining risks are explicit.

Commit checkpoint:

- Update this plan with final real-run and Startup evidence.
- Commit the closure record as its own final step before unrelated work.

### Step 11: Complete Target-Language Preflight And One-Attempt Rewrite

Implementation:

- Introduce one shared deterministic voice-text validator owned by the dialogue
  and speech service boundary.
- Return a structured outcome instead of a boolean:
  - `ready`
  - `rewrite_required`
  - `skip_empty`
  - `skip_language_mismatch`
  - `skip_mixed_language`
- Define normal-product validation tables:
  - `ja`: requires Japanese kana; permits kanji, punctuation, numbers, and
    bounded Latin names/acronyms; rejects meaningful Chinese-only or
    English-dominant text.
  - `zh`: requires meaningful Han content; rejects Japanese kana and
    English-dominant text while permitting bounded names/acronyms.
  - `en`: requires meaningful Latin words; rejects meaningful Han/kana runs
    while permitting numbers and ordinary punctuation.
- Keep emoji, kaomoji, Markdown, action text, and decorative symbols in display
  text only; remove them from the TTS candidate without mutating the bubble.
- Let the dialogue service request at most one background `voice_text` rewrite
  when the initial candidate is wrong-language or meaningfully mixed.
- Revalidate the rewritten candidate with the same deterministic validator.
- If rewrite is unavailable or fails validation, skip speech and publish a
  structured reason; reveal the complete bubble immediately.
- Keep `TtsService` as the final enforcement boundary. Standalone speech calls
  do not invoke an LLM; they reject or skip invalid text deterministically.
- Ensure no invalid candidate reaches Style-Bert, GPT-SoVITS, or Higgs HTTP
  dispatch.

Affected surfaces:

- `crates/core/src/service/dialogue/service.rs`
- `crates/core/src/service/dialogue/bilingual_parser.rs`
- `crates/core/src/service/dialogue/reply_pipeline/`
- `crates/core/src/service/speech/tts.rs`
- `crates/core/src/interface/event_types.rs`
- `crates/core/src/interface/semantic_events.rs`
- `Web/src/Service/objectRuntimeState.ts`
- `Web/src/Service/useCompanionEventBridge.ts`

Acceptance:

- Chinese-only text cannot reach Japanese Style-Bert.
- Chinese or Japanese text cannot reach GPT-SoVITS when English is selected.
- Japanese kana cannot reach GPT-SoVITS when Chinese is selected.
- One invalid generated voice candidate causes no more than one rewrite.
- A second invalid candidate skips speech, displays the full bubble, and does
  not delay the interaction with further retries.
- Unit tables include pure target text, names/acronyms, emoji, punctuation,
  mixed scripts, and decorations-only input.

Commit checkpoint:

- Run focused dialogue/speech language tests and the frontend build.
- Update Result Record 11 with changed files, vector counts, failures, and
  observed skip/reveal behavior.
- Commit Step 11 before beginning Step 12.

### Step 12: Unify Provider Identity, Live Request Context, And Stale Publication

Implementation:

- Define one canonical provider-ID mapping shared by registration, settings,
  capability/status discovery, and speech dispatch.
- Register V2ProPlus and V4 as distinct provider routes when they have distinct
  ports, weight directories, and applied-weight state.
- Remove the duplicate static local-provider dispatch tree after all supported
  local providers resolve through the canonical registry route.
- Pass live request context into provider synthesis:
  - selected provider/model
  - selected language
  - GPT and SoVITS weight pair
  - mood/reference audio
  - speech operation cancellation/stale guard
- Do not retain a startup-only `RuntimeConfig` snapshot inside concrete TTS
  provider objects.
- Make provider capabilities agree everywhere:
  - GPT-SoVITS V2ProPlus: `zh`, `en`, `ja`
  - GPT-SoVITS V4: `zh`, `en`, `ja`
  - Style-Bert-VITS2-JPEXTRA: `ja`
- Serialize GPT/SoVITS weight transitions per provider so concurrent requests
  cannot interleave two model pairs.
- Check cancellation/stale state:
  - before external dispatch,
  - after external response,
  - immediately before temporary-file write,
  - immediately before final rename.
- Delete or safely ignore temporary cache output for cancelled/failed
  operations.
- Preserve the no-cross-engine-fallback rule.

Affected surfaces:

- `crates/core/src/infra/providers/catalog.rs`
- `crates/core/src/infra/providers/tts_gpt_sovits.rs`
- `crates/core/src/infra/providers/tts_style_bert.rs`
- `crates/core/src/infra/providers/tts_provider_trait.rs`
- `crates/core/src/service/speech/tts.rs`
- `crates/core/src/service/speech/tts_providers.rs`
- `crates/core/src/engine/multimodal_engine.rs`
- `crates/core/src/runtime/tts_scan.rs`

Acceptance:

- Every built-in TTS provider resolves through exactly one canonical route.
- V2ProPlus requests never use V4 port, weights, or cache state, and vice
  versa.
- Runtime settings changed after startup are visible to the next synthesis.
- A cancelled/stale speech operation cannot publish the final cache file.
- Provider capability language lists are identical between registry, matrix,
  and UI.

Commit checkpoint:

- Run provider registration, speech, cancellation, cache, and concurrency tests.
- Update Result Record 12 with the canonical mapping and cancellation evidence.
- Commit Step 12 before beginning Step 13.

### Step 13: Finish Playback Synchronization, Editable Input, And Polite Stop

Implementation:

- Replace status-string inference for speech behavior with an explicit
  frontend lifecycle:
  - `idle`
  - `synthesizing`
  - `buffering`
  - `playing`
  - `revealing`
  - `stopping`
  - `completed`
  - `failed`
- Keep text entry editable in every lifecycle state.
- Represent submission locking separately from input editability.
- Allow a deliberate send during `playing` or active `revealing` through the
  direct-interruption path.
- Treat a send during `synthesizing` or `buffering` as replacement/cancellation
  without a relationship penalty.
- Expose playback start, current time, duration, ended, error, and stop signals
  from the audio controller.
- Derive reveal pacing from available duration/progress while retaining stable
  sentence/segment boundaries.
- On normal audio completion, reveal all remaining display text before bubble
  hide scheduling.
- On skip, synthesis failure, playback error, cancellation without replacement,
  or empty WAV, reveal the complete bubble immediately.
- Add a dedicated polite-stop icon control with a tooltip on the active speech
  control surface.
- Polite stop halts audio and reveal, reveals the complete bubble, and emits no
  relationship interruption.

Affected surfaces:

- `Web/src/Service/audio.ts`
- `Web/src/Service/useCompanionAudio.ts`
- `Web/src/Service/useCompanionDialogueStream.ts`
- `Web/src/Service/useCompanionEventBridge.ts`
- `Web/src/Service/useCompanionChatController.ts`
- `Web/src/Service/useCompanionPresentation.ts`
- `Web/src/UI/ChatPanel.tsx`
- `Web/src/UI/ControlBar.tsx`
- `Web/src/UI/CompanionStage.tsx`

Acceptance:

- Typing never becomes disabled during dialogue, synthesis, or playback.
- Send/Enter state is explicit and independently testable.
- `voice_sync` never reveals before confirmed audio start.
- Full display text is visible no later than audio completion.
- Polite stop has no relationship penalty.
- Direct send and synthesis replacement produce different structured events.

Commit checkpoint:

- Run focused frontend lifecycle/controller tests and `npm --prefix Web run
  build`.
- Update Result Record 13 with screenshots or observed app scenarios for input,
  voice-sync completion, and polite stop.
- Commit Step 13 before beginning Step 14.

### Step 14: Complete Backend-Owned Relationship Interruption Policy

Implementation:

- Define structured interruption kinds:
  - `direct_send`
  - `polite_stop`
  - `synthesis_replaced`
- Include the following facts in the governed interruption command/event:
  - parent `turn_id`
  - child `speech_id`
  - playback elapsed
  - playback duration
  - played ratio
  - interruption timestamp
- Resolve mood, relationship phase/score, and 60-second consecutive count in the
  backend domain/runtime rather than trusting frontend labels.
- Replace the fixed penalty with a conservative capped normal-mode policy that
  uses:
  - played ratio
  - current mood
  - relationship phase
  - consecutive direct interruptions
- Apply no relationship penalty to `polite_stop` or `synthesis_replaced`.
- Persist one structured one-shot interruption cue for the next reply and
  expire it after consumption.
- Remove the frontend English interruption sentence as the authoritative
  awareness channel.
- Add a stable policy interface or enum with:
  - `normal`: implemented now
  - `tame`: inert hook only; no tame personality behavior in this plan
- Keep all penalties small, bounded, testable, and visible in Life OS state.

Affected surfaces:

- `crates/core/src/domain/life/state.rs`
- `crates/core/src/domain/life/relationship.rs`
- `crates/core/src/domain/life/emotion.rs`
- `crates/core/src/engine/life/mod.rs`
- `crates/core/src/interface/command.rs`
- `crates/core/src/runtime/mod.rs`
- `crates/tauri/src/commands/protocol.rs`
- `crates/core/src/service/dialogue/prompt_builder.rs`
- `Web/src/Service/commandBus.ts`
- `Web/src/Service/useCompanionChatController.ts`

Acceptance:

- Synthesis replacement and polite stop never reduce relationship values.
- Direct send during playback applies exactly one backend-owned policy result.
- Early and repeated interruptions can differ from a near-complete first
  interruption without exceeding configured caps.
- Mood and relationship phase influence the policy through tested tables.
- The next reply receives the cue once; later replies do not repeat it.
- `tame` exists as an inert extension point and cannot be enabled accidentally.

Commit checkpoint:

- Run Life OS, persistence, protocol, and prompt tests.
- Update Result Record 14 with policy tables and before/after relationship
  examples.
- Commit Step 14 before beginning Step 15.

### Step 15: Thoroughly Remove `tts_speech_mode`

Implementation:

- Remove `tts_speech_mode` from Rust runtime config structs and defaults.
- Remove the legacy TypeScript field, type, values, labels, option builders,
  and provider normalization helpers.
- Remove runtime, UI, prompt, and speech-selection reads.
- Rewrite persisted settings through the structured config writer so the old
  YAML key is removed after save/migration.
- Treat an old unknown YAML key as ignorable input only at the serialization
  boundary; do not retain a named runtime field for it.
- Keep only:
  - `tts_speech_language`
  - `tts_provider_language_preferences`
  - `response_display_mode`
  - `interaction_language`
- Add a repository gate that fails if `tts_speech_mode`, `ja_only`, `zh_only`,
  or the old bilingual speech option returns outside archived historical docs.

Affected surfaces:

- `crates/core/src/infra/loader/config.rs`
- `Web/src/Service/tts.ts`
- `Web/src/Service/settings/modelSettings.ts`
- `Web/src/Service/settings/ttsServiceSettings.ts`
- `Web/src/UI/Settings/SettingsTabGeneral.tsx`
- `Config/setting.yaml` through the governed settings writer
- `Web/scripts/check-release-gate.mjs`

Acceptance:

- Current source and active configuration contain no operational
  `tts_speech_mode`.
- Settings restart persistence works with explicit language and display mode.
- Existing installations with the old YAML key still load, then save without
  writing the key back.

Commit checkpoint:

- Run config migration/restart tests, static searches, Rust checks, and the
  frontend build.
- Update Result Record 15 with the before/after persisted shape.
- Commit Step 15 before beginning Step 16.

### Step 16: Replace String-Presence Checks With Behavioral Regression Coverage

Implementation:

- Keep lightweight release assertions only as supplemental guards.
- Add executable tests for:
  - parent-turn/child-speech acceptance and stale rejection
  - target-language vector validation
  - one-attempt rewrite and second-failure skip
  - canonical provider resolution and live request context
  - transactional dual weights for V2ProPlus and V4
  - cancellation before final cache publication
  - playback-start reveal and audio-end full reveal
  - editable input with independent send lock
  - polite stop vs direct interruption vs synthesis replacement
  - played-ratio/mood/phase/consecutive interruption policy
  - one-shot cue consumption
  - complete absence of operational `tts_speech_mode`
- Extract frontend lifecycle/reducer logic into pure testable units where
  necessary; do not introduce a broad unrelated frontend test migration.
- Add a governed smoke-test entry that can exercise a selected live TTS
  provider without cross-engine fallback.

Acceptance:

- Each unresolved issue from the post-implementation audit has at least one
  test that fails against the Step 10 code and passes after its repair.
- Release gate failure messages name the violated behavior rather than only a
  missing source string.
- Ignored live-service tests remain clearly separate from mandatory automated
  tests and cannot be counted as real-run acceptance.

Commit checkpoint:

- Run the complete automated command list and record exact counts.
- Update Result Record 16 with test names and the defects each test prevents.
- Commit Step 16 before beginning Step 17.

### Step 17: Repeat Full Live TTS Matrix, Startup Sync, And Final Closure

Implementation/verification:

- Start each required local service through the managed service path and record
  command, PID, port, model/weight state, and log location.
- Run Style-Bert Japanese synthesis through the application.
- Run GPT-SoVITS V2ProPlus in Chinese, English, and Japanese.
- Run GPT-SoVITS V4 in Chinese, English, and Japanese.
- For both GPT variants:
  - verify the selected GPT and SoVITS pair is applied,
  - change only the GPT weight and synthesize,
  - change only the SoVITS weight and synthesize,
  - verify provider-local applied state is independent,
  - verify no HTTP 400 and no cross-engine fallback.
- Run mixed/wrong-language candidates and observe one rewrite or deterministic
  skip before provider dispatch.
- Run `instant`, `voice_sync`, synthesis replacement, direct interruption, and
  polite-stop scenarios in the application.
- Confirm text remains editable throughout.
- Build the Windows release executable after all repairs.
- Synchronize the verified executable and required runtime artifact to Startup
  using the documented platform-aware route.
- Verify build and Startup SHA256 hashes match.
- Launch from Startup and repeat at least:
  - one Style-Bert Japanese scenario,
  - one V2ProPlus scenario,
  - one V4 scenario,
  - one voice-sync completion scenario.

Closure rule:

- An offline or unloadable mandatory service is a blocker, not a pass.
- Old logs, direct engine-only requests, static source inspection, and
  successful compilation cannot replace audible in-app evidence.
- The plan can close only when every mandatory scenario records provider,
  language, selected weights, IDs, audio result, visible bubble behavior, and
  observed fallback/cancellation outcome.

Commit checkpoint:

- Update Result Record 17 with the full real-run table, exact build/Startup
  hashes, blockers, and remaining risks.
- Commit the closure record as a standalone final commit only after every
  mandatory scenario passes.

### Step 18: Establish One Interruption Owner And Deterministic Ordering

Implementation:

- Make one backend boundary the sole owner of recording a direct interruption.
- Remove the duplicate relationship/emotion mutation from the other boundary.
- Keep command dispatch and cue creation in one ordered operation.
- Await the direct-interruption command before submitting the replacement
  dialogue.
- Preserve synthesis replacement as cancellation without relationship penalty.
- Add tests that dispatch through the real command path and prove:
  - one direct send records exactly one interruption,
  - one cue is created,
  - the immediately following dialogue consumes that cue,
  - polite stop and synthesis replacement record zero direct interruptions.

Commit checkpoint:

- Run focused runtime, Tauri protocol, Life OS, and frontend controller checks.
- Update Result Record 18 with before/after relationship values and cue count.
- Commit as `step-18-single-owner-interruption-ordering` before Step 19.

### Step 19: Give Cancellation Exactly-One Terminal Ownership

Implementation:

- Separate worker execution from terminal-event ownership.
- Ensure cancellation can stop or invalidate provider work without aborting the
  only code path capable of emitting `cancelled`.
- Use one completion guard/finalizer per `speech_id` so success, failure, and
  cancellation compete for one terminal outcome.
- Make late provider results unable to emit a second terminal event, play
  audio, or publish cache output.
- Replace the enum-construction test with actor-level cancellation tests for:
  - cancel during synthesis,
  - cancel immediately after start,
  - repeated cancel,
  - late worker completion after cancel.

Commit checkpoint:

- Run `cargo test -p elaina-core engine::multimodal_engine`.
- Update Result Record 19 with emitted lifecycle sequences.
- Commit as `step-19-exactly-one-speech-terminal` before Step 20.

### Step 20: Centralize Strict Target-Language Preflight And Rewrite

Implementation:

- Replace single-character presence checks with deterministic script counts and
  meaningful-content classification.
- Define target-language acceptance tables for `zh`, `en`, and `ja`, including
  punctuation, numbers, names, acronyms, emoji, kaomoji, and dominant mixed
  content.
- Permit incidental foreign tokens only where explicitly listed; reject or
  rewrite meaningfully mixed candidates.
- Route dialogue voice text and standalone TTS through the same validator.
- Attempt at most one LLM rewrite, revalidate the rewritten candidate, then
  emit a structured skip when it still fails.
- Keep display text unchanged and independent from the rewritten voice text.

Commit checkpoint:

- Run focused `tts_preflight`, dialogue semantic-event, and standalone speech
  tests plus the frontend build.
- Update Result Record 20 with the complete vector table and rewrite outcomes.
- Commit as `step-20-strict-shared-language-preflight` before Step 21.

### Step 21: Serialize GPT-SoVITS Dual-Weight Transitions

Implementation:

- Introduce a provider-local asynchronous transition lock keyed by canonical
  GPT-SoVITS provider identity.
- Hold the lock across:
  - applied-pair comparison,
  - `set_gpt_weights`,
  - `set_sovits_weights`,
  - successful applied-pair cache update.
- Never hold a synchronous mutex across an await.
- Keep V2ProPlus and V4 transition state independent.
- On either remote failure, do not update applied state and do not call `/tts`.
- Add concurrent fake-server tests that prove two requested pairs cannot
  interleave.

Commit checkpoint:

- Run provider concurrency, retry, routing, and cache tests.
- Update Result Record 21 with the observed request order for concurrent pairs.
- Commit as `step-21-serialize-gpt-sovits-weight-pairs` before Step 22.

### Step 22: Finish Playback Lifecycle, Error Semantics, And Polite Stop

Implementation:

- Consolidate frontend speech state into explicit synthesizing, buffering,
  playing, revealing, stopping, completed, and failed transitions.
- Keep textarea editing independent from submission locking.
- Make audio error choose the failure path only; do not also invoke normal
  completion.
- On normal completion, polite stop, skip, or failure, reveal the full bubble
  exactly once before hide scheduling.
- Make polite stop emit a structured `polite_stop` action and no relationship
  penalty.
- Preserve direct send during active playback/reveal as the only UI path that
  requests a relationship-aware interruption.
- Use the existing icon library and tooltip contract for the stop control.

Commit checkpoint:

- Run focused frontend lifecycle tests and `npm --prefix Web run build`.
- Update Result Record 22 with state-transition tables and real UI observations.
- Commit as `step-22-finish-playback-and-polite-stop` before Step 23.

### Step 23: Implement The Backend Relationship Interruption Policy

Implementation:

- Define governed interruption kinds:
  - `direct_send`,
  - `polite_stop`,
  - `synthesis_replaced`.
- Carry `turn_id`, `speech_id`, elapsed, duration, played ratio, and timestamp
  without trusting frontend mood or relationship labels.
- Resolve mood, relationship phase, and recent consecutive count in the backend.
- Replace the fixed penalty with a small capped normal-policy table.
- Apply no penalty to polite stop or synthesis replacement.
- Persist one cue for direct interruption and consume it once in the next reply.
- Add a stable `normal`/`tame` policy enum; keep `tame` inert and unavailable in
  product UI during this repair.

Commit checkpoint:

- Run Life OS, persistence, command, prompt, and policy table tests.
- Update Result Record 23 with penalty examples and cap behavior.
- Commit as `step-23-relationship-interruption-policy` before Step 24.

### Step 24: Remove Legacy `tts_speech_mode`

Implementation:

- Remove the field from active Rust and TypeScript runtime shapes, defaults,
  labels, helpers, and settings code.
- Accept the old YAML key only as ignored legacy input at deserialization.
- Ensure the governed writer no longer writes it back.
- Retain `tts_speech_language`, provider language preferences, display mode,
  and interaction language as the only active controls.
- Strengthen the repository gate so operational occurrences outside archived
  history fail with an actionable message.

Commit checkpoint:

- Run config migration/restart tests, static searches, release gate, Rust
  checks, and frontend build.
- Update Result Record 24 with legacy-load and clean-save evidence.
- Commit as `step-24-remove-legacy-tts-speech-mode` before Step 25.

### Step 25: Remove Temporary Mutation Scripts And Repair Plan History

Implementation:

- Delete the committed root-level `patch_*` and `redo_steps` scripts after
  confirming no product code, maintained tooling, or documentation references
  them.
- Correct Result Records 11-17 so commit IDs, partial implementation, remaining
  risks, and superseded claims match repository history.
- Keep historical evidence, but remove any checked closure item contradicted by
  the third audit.
- Do not mix unrelated source cleanup into this step.

Commit checkpoint:

- Run repository searches and the planning-record guard.
- Update Result Record 25 with the exact removed files and corrected records.
- Commit as `step-25-remove-temporary-patch-scripts` before Step 26.

### Step 26: Replace Source-Shape Claims With Behavioral Regression Tests

Implementation:

- Add executable coverage for all repaired contracts:
  - single interruption mutation and ordered cue consumption,
  - exactly-one speech terminal event,
  - strict shared language vectors and bounded rewrite,
  - concurrent dual-weight serialization,
  - stale cancellation before cache publication,
  - playback error vs completion,
  - editable input with independent submission lock,
  - polite stop, replacement, and direct interruption distinctions,
  - relationship policy inputs and caps,
  - legacy config load-and-clean-save behavior.
- Keep string-presence checks only as supplemental repository guards.
- Add a selected-provider live smoke entry that never falls back to another
  engine.

Commit checkpoint:

- Run the full workspace suite, frontend build, and release gate.
- Update Result Record 26 with exact test names and counts.
- Commit as `step-26-behavioral-tts-regression-gate` before Step 27.

### Step 27: Run The Live Matrix, Build, Sync Startup, And Close

Implementation/verification:

- Start Style-Bert, GPT-SoVITS V2ProPlus, GPT-SoVITS V4, and Higgs only through
  their maintained service-management paths.
- Record command, PID, port, model/weight state, and log location.
- Run the complete Step 17 matrix from the application, including:
  - Style-Bert Japanese,
  - GPT V2ProPlus Chinese, English, and Japanese,
  - GPT V4 Chinese, English, and Japanese,
  - independent GPT-only and SoVITS-only changes,
  - wrong/mixed-language rewrite or skip,
  - instant and voice-sync display,
  - polite stop, replacement, and direct interruption.
- Build the Windows Tauri release only after the matrix passes from the current
  source.
- Sync the verified executable and required runtime artifacts through the
  documented Startup deployment path.
- Compare hashes, launch from Startup, and repeat one scenario for each engine
  plus one interruption/reveal scenario.

Closure and commit checkpoint:

- An offline mandatory service, stale Startup executable, inferred audio result,
  or old log is a blocker.
- Update Result Record 27 with the complete matrix, hashes, logs, process paths,
  blockers, and remaining risks.
- Commit as `step-27-live-tts-startup-closure` only when every mandatory
  scenario passes.

### Step 27A: Repair The Discovered Higgs V3 Model Source

Implementation/verification:

- Replace the stale single-repository assumption in
  `Voice/Engines/Higgs-Audio/api_higgs.py`.
- Use `bosonai/higgs-audio-v3-tts-4b` as the official weight source. Preserve
  the Transformers compatibility implementation from
  `multimodalart/higgs-audio-v3-tts-4b-transformers` only where the installed
  runtime still requires its custom `generate_speech` model class.
- Make the weight source, compatibility source, cache behavior, and device
  placement explicit and environment-configurable.
- Do not force the complete BF16 model onto the laptop GPU. Use automatic
  placement/offload or fail with an actionable capacity error.
- Return an actionable service error when required model assets are absent
  instead of presenting the condition as an opaque synthesis failure.
- Verify Python syntax and service startup before permitting the approximately
  9.32 GB official weight download.
- After the official assets are installed, rerun the Higgs selected-provider
  smoke request with `fallback_used=false`, then resume the Step 27 live UI
  matrix.

Closure and commit checkpoint:

- Commit the adapter repair separately before downloading external model
  assets.
- Keep Step 27 blocked until Higgs completes live synthesis and the remaining
  UI scenarios pass.

### Step 27B: Allow Higgs Cold-Start Voice-Cloning Completion

Implementation/verification:

- Increase the Higgs provider HTTP timeout from the shared 90-second
  assumption to a provider-specific cold-start allowance.
- Keep the timeout bounded so a dead service still terminates predictably.
- Verify direct zero-shot synthesis, then rerun the Rust selected-provider
  smoke with Elaina's reference audio and `fallback_used=false`.

Closure and commit checkpoint:

- Commit the provider timeout repair separately after the selected-provider
  smoke completes.
- Keep Step 27 blocked if the bounded timeout still expires or the engine
  process fails.

### Step 27C: Isolate The Main WebView2 Profile

Implementation/verification:

- Give the configured main Tauri window an explicit profile-specific
  `dataDirectory`.
- If the Tauri configuration field does not isolate the main environment on
  Windows, set `WEBVIEW2_USER_DATA_FOLDER` to an Elaina-owned runtime profile
  before the Tauri builder initializes, and remove the ineffective config-only
  change.
- Keep the existing `additionalBrowserArgs` behavior unchanged.
- Build and launch the current debug desktop executable, then require a
  sustained process with a successfully created WebView and no
  `HRESULT(0x800700AA)` resource-in-use error.

Closure and commit checkpoint:

- Commit the main-profile isolation separately after a real debug launch
  creates the WebView successfully.
- Resume the Step 27 live UI matrix only after the window is usable.

### Step 27D: Preserve Strict Identity For Standalone Speech

Implementation/verification:

- Keep dialogue speech playback strict: speech ID and turn ID must both match
  the active dialogue identities.
- Permit standalone speech only when the speech ID matches and both the event
  and active playback state have no turn ID.
- Reject every mixed state where only one side has a turn ID.
- Extend the frontend speech lifecycle checks with accepted standalone and
  rejected mixed-identity cases.
- Rerun the real desktop UI and confirm a matching standalone WAV is no longer
  logged as stale.

Closure and commit checkpoint:

- Commit the standalone identity repair separately after frontend regression
  checks pass.
- Keep Step 27 blocked on the remaining interactive live UI matrix.

### Step 27E: Recover A Stale Style-Bert PyOpenJTalk Worker

Implementation/verification:

- Treat the Style-Bert FastAPI process and its PyOpenJTalk worker connection as
  separate runtime-health boundaries. A listening port `5000` alone does not
  prove that Japanese text preprocessing is usable.
- Add one bounded reconnect-and-retry path around PyOpenJTalk worker dispatch
  when the existing worker socket is closed, aborted, reset, or timed out.
- Close and clear the stale global worker client before reinitializing it.
- Do not retry model inference errors, malformed requests, or arbitrary engine
  failures, and do not fall back to a different TTS provider.
- Verify the reconnect path directly by invalidating the worker connection and
  confirming a later Japanese preprocessing request succeeds.
- Restart the managed Style-Bert service, run a selected-provider synthesis,
  and repeat the real desktop startup speech path.

Closure and commit checkpoint:

- Commit the worker-recovery repair separately after direct and selected-
  provider live synthesis pass.
- Keep Step 27 blocked on the remaining interactive live UI matrix.

### Step 27F: Project Direct-Interruption Impact Into Visible Affection

Implementation/verification:

- Keep Lumos relationship state as the owner of mood-, phase-, playback-, and
  repetition-aware interruption policy.
- After a direct interruption, apply the Lumos-computed intimacy loss to the
  legacy character-state intimacy value used by the header and interaction
  dialogue compatibility path.
- Return the updated visible intimacy from the interruption command so the
  frontend can update the header immediately without a polling loop.
- Do not change visible intimacy for `polite_stop` or `synthesis_replaced`.
- Add backend tests proving one direct interruption changes both Lumos
  relationship intimacy and the visible compatibility projection exactly once,
  while polite stop and replacement change neither.
- Add frontend regression coverage proving direct-send interruption applies the
  returned visible intimacy before the replacement prompt is sent.
- Replay a real desktop direct interruption and confirm the header decreases,
  the next reply acknowledges the interruption, and polite stop/replacement
  remain penalty-free.

Closure and commit checkpoint:

- Commit the visible-affection projection repair separately after backend,
  frontend, and real desktop verification.
- Keep Step 27 blocked on any remaining interactive display-mode or replacement
  scenario.

### Result Record 27F: Project Direct-Interruption Impact Into Visible Affection

Changed:

- Returned the recorded interruption kind, Lumos relationship impact, and
  optional visible intimacy projection from `dialogue_interrupt`.
- Applied a positive direct-interruption intimacy loss once to the legacy
  character-state intimacy compatibility value.
- Updated the frontend header immediately from a direct-interruption outcome.
- Kept `polite_stop` and `synthesis_replaced` free of visible or relationship
  penalties.

Verified:

- `cargo test -p elaina-core dialogue_interrupt_records_relationship_once_and_creates_one_cue`
- `cargo test -p elaina-core polite_stop_and_synthesis_replacement_have_zero_relationship_impact`
- `npm run check:speech-lifecycle` from `elaina-rs\Web`
- `npm run check:tts-regression` from `elaina-rs\Web`
- `npm run build` from `elaina-rs\Web`
- `cargo check --workspace`
- `cargo build -p elaina-tauri`
- `git diff --check`
- `node elaina-rs\scripts\check-planning-record.mjs`

Real-run result:

- A direct interruption changed the visible header from `100.0` to `99.7`.
  Elaina's next reply acknowledged the interruption and retained emoji output.
- A polite stop returned the UI to ready without changing relationship or
  visible affection.
- An exact synthesis replacement cancelled active speech operation
  `task_1780799115659_21600` using its matching turn identity. The object-event
  chain recorded `tts_cancelled` and a matching `cancelled` terminal event.
- The exact replacement response reported `intimacy_loss: 0`,
  `trust_loss: 0`, `cue_required: false`, and `visible_intimacy: null`; the
  visible header remained `99.8`.

Problems encountered:

- Workspace-wide `cargo fmt --check` remains blocked by pre-existing formatting
  drift outside this repair. The touched Rust files compile and targeted tests
  pass; no unrelated formatting churn was introduced.
- Dialogue memory consolidation can later update the legacy visible intimacy
  independently. The direct-interruption projection is immediate and
  single-application, but it does not make Lumos and legacy character state a
  permanent single source of truth.
- Normal dialogue interaction can change Lumos relationship state after the
  interruption, so the net relationship value after a replacement prompt is
  not expected to equal only the interruption deduction.

Remaining risks/follow-up:

- Preserve a future hook for consolidating Lumos relationship state and legacy
  character-state intimacy behind one authoritative persistence path.
- Step 27D's exact live console assertion for a stale standalone speech
  identity remains unobserved, although automated identity regression coverage
  passes and no visible standalone failure recurred.

Commit:

- `step-27f-project-visible-interruption-affection`

### Step 27G: Keep Instant Display Fully Revealed During Playback

Implementation/verification:

- Keep `instant` and `voice_sync` as distinct response display modes.
- In `instant`, continue showing the complete streamed/finalized bubble when
  audio playback starts; playback callbacks must not reset it to the first
  reveal segment or pace it against audio time.
- In `voice_sync`, continue starting with the first segment only after playback
  begins, then reveal later segments using playback progress.
- Add a pure display-mode decision helper and regression checks for start and
  pacing behavior so the event bridge cannot accidentally apply voice-sync
  reveal behavior to `instant`.
- Replay both modes in the real desktop UI and record bubble lengths before and
  after playback starts.

Closure and commit checkpoint:

- Commit the display-mode isolation repair separately after frontend build,
  regression checks, and both live mode replays pass.
- Keep Step 27 blocked on any remaining synthesis-replacement scenario.

### Result Record 27G: Keep Instant Display Fully Revealed During Playback

Changed:

- Added one response-display-mode decision helper used by stream rendering,
  playback reveal start, and playback reveal pacing.
- Prevented playback callbacks from resetting or pacing an `instant` bubble.
- Preserved delayed, progressively paced reveal behavior for `voice_sync`.
- Added regression assertions for `voice_sync`, `instant`, and an unset mode.

Verified:

- `npm run check:speech-lifecycle` from `elaina-rs\Web`
- `npm run build` from `elaina-rs\Web`
- `cargo build -p elaina-tauri`
- `git diff --check`
- `node elaina-rs\scripts\check-planning-record.mjs`

Real-run result:

- In `instant`, the complete bubble contained `173` characters before playback
  and still contained `173` characters when playback started.
- In `voice_sync`, no companion bubble appeared during thinking, response
  streaming, or synthesis. Playback began with a `74`-character first segment
  and progressed to `185` characters while speech continued.
- The runtime response display mode was restored to `instant` after the
  `voice_sync` replay.

Remaining risks/follow-up:

- The mandatory interactive instant, voice-sync, polite-stop, exact
  replacement, and direct-interruption scenarios now pass. Keep Step 27 open
  only for final regression aggregation, the explicitly unobserved Step 27D
  console assertion, and the release/Startup decision.

Commit:

- `step-27g-isolate-instant-display-mode`

### Step 27H: Decouple Standalone Speech From A Stale Dialogue Turn

Problem:

- A real standalone Japanese synthesis without `turn_id` generated a valid WAV,
  but the frontend rejected it as stale because the dialogue stream still held
  the previous completed dialogue turn.
- Step 27D accepted standalone speech only when both the event and dialogue
  stream had no turn identity, which is not true after an ordinary dialogue
  has completed.

Implementation/verification:

- Continue requiring an exact active speech-operation identity for every WAV.
- For dialogue-owned speech with `turn_id`, continue requiring the active
  dialogue turn to match exactly.
- For standalone speech without `turn_id`, accept the exact active speech
  identity regardless of a retained completed dialogue turn.
- Do not pass a retained dialogue turn into standalone audio callbacks or run
  dialogue reveal/pacing callbacks for standalone playback.
- Gate playback completion by exact speech identity and, only for dialogue
  speech, by exact dialogue turn identity.
- Extend the speech lifecycle regression check with:
  - accepted exact standalone speech while a completed dialogue turn remains,
  - rejected stale standalone speech,
  - unchanged strict dialogue speech/turn matching.
- Rebuild the debug app and replay the real standalone Japanese synthesis while
  monitoring the WebView console. Require a synthesized WAV, a finished object
  event, and no stale-identity warning.

Closure and commit checkpoint:

- Commit this plan before implementation.
- Commit the standalone identity repair separately after automated and real
  WebView verification.
- Keep release/Startup synchronization blocked until the live standalone replay
  and final aggregate regression pass.

### Result Record 27H: Decouple Standalone Speech From A Stale Dialogue Turn

Changed:

- Accepted a no-turn standalone WAV when its speech operation identity exactly
  matches the active speech operation, regardless of a retained completed
  dialogue turn.
- Preserved strict speech-and-turn matching for dialogue-owned WAVs.
- Stopped standalone playback callbacks from borrowing a dialogue turn or
  driving dialogue reveal, pacing, and bubble-hide behavior.
- Gated playback completion by the same exact speech identity and, only for
  dialogue speech, by exact turn identity.

Verified:

- `npm run check:speech-lifecycle` from `elaina-rs\Web`
- `npm run check:tts-regression` from `elaina-rs\Web`
- `npm run build` from `elaina-rs\Web`
- `cargo build -p elaina-tauri`
- `git diff --check`
- `node elaina-rs\scripts\check-planning-record.mjs`

Real-run result:

- Before the repair, standalone task `task_standalone_ja_1780799585788`
  generated a valid WAV but was rejected with
  `TTS WAV ignored: stale speech or turn identity` because a completed dialogue
  turn remained active in the stream.
- After rebuilding the debug app, a short dialogue completed and left its turn
  identity in place. Standalone task `task_standalone_27h_1780800248948` then
  generated a valid WAV and matching `finished` object event without any stale
  console warning.
- The real UI returned to ready after standalone playback without changing or
  hiding the retained dialogue bubble.

Remaining risks/follow-up:

- The interactive and standalone identity scenarios required by Step 27 now
  pass. Run final aggregate checks, then make the release-build and Startup-sync
  decision.
- The Step 27F relationship-state convergence risk remains a future
  architecture concern and is not a TTS release blocker.

Commit:

- `step-27h-decouple-standalone-speech-turn`

### Result Record 27I: Final Release And Startup Closure

Changed:

- Built the verified Windows Tauri release after the complete automated and
  live acceptance matrix passed.
- Synchronized the release executable to the documented Startup target using a
  temporary-file replacement and verified identical SHA256 hashes.
- Launched the synchronized release from Startup and repeated representative
  Style-Bert, GPT-SoVITS V2ProPlus, GPT-SoVITS V4, dialogue, emoji/kaomoji, and
  standalone playback scenarios.

Verified:

- `cargo check --workspace`
- `cargo test --workspace`: 357 passed, 7 explicitly ignored, 0 failed.
- `npm run check:tts-regression` from `elaina-rs\Web`
- `npm run build` from `elaina-rs\Web`
- `cargo tauri build`
- `git diff --check`
- `node elaina-rs\scripts\check-planning-record.mjs`
- Release executable:
  `E:\Elaina\elaina-rs\target\release\elaina-tauri.exe`
- Bundles:
  - `E:\Elaina\elaina-rs\target\release\bundle\msi\elaina-rs_0.1.0_x64_en-US.msi`
  - `E:\Elaina\elaina-rs\target\release\bundle\nsis\elaina-rs_0.1.0_x64-setup.exe`

Deployment or Startup sync result:

- Startup target: `E:\Elaina\Startup\elaina-tauri.exe`
- Release SHA256:
  `3CD6E1C929C6A821FDF7634F259CA3414EB679361E5C3FB2F39D195C4562682E`
- Startup SHA256:
  `3CD6E1C929C6A821FDF7634F259CA3414EB679361E5C3FB2F39D195C4562682E`
- Startup-launched release process:
  - PID `21752`
  - path `E:\Elaina\Startup\elaina-tauri.exe`
  - main WebView title `Elaina`
- The stable Startup provider matrix reported Style-Bert, GPT-SoVITS
  V2ProPlus, GPT-SoVITS V4, and Higgs Audio online. GPT V2, GPT V4, and Higgs
  reported healthy managed-process status.

Real-run result:

- Startup-launched Style-Bert Japanese selected-provider synthesis passed with
  `fallback_used=false`; evidence:
  `Data/Runtime/release_evidence/tts_provider_smoke_20260607_031620.json`.
- Startup-launched GPT-SoVITS V2ProPlus Chinese selected-provider synthesis
  passed with `fallback_used=false`; evidence:
  `Data/Runtime/release_evidence/tts_provider_smoke_20260607_032227.json`.
- Startup-launched GPT-SoVITS V4 Japanese selected-provider synthesis passed
  with `fallback_used=false`; evidence:
  `Data/Runtime/release_evidence/tts_provider_smoke_20260607_032313.json`.
- A Startup-release dialogue completed with emoji and kaomoji preserved in the
  visible bubble.
- Startup standalone task `task_startup_standalone_1780802823850` generated a
  valid WAV and matching `finished` event without a stale-identity console
  warning.
- Step 27's mandatory provider, language, weight-pair, display-mode,
  interruption, cancellation, standalone identity, release-build, and Startup
  synchronization scenarios now pass.

Problems encountered:

- The first release provider-smoke invocation spent its timeout compiling the
  independent release smoke binary. After the binary finished compiling, all
  representative provider smokes passed.
- The first provider matrix query after `speech_service_start_all` occurred
  during GPT service startup and temporarily reported both GPT services
  degraded/offline. After the managed services stabilized, both were online
  and healthy and their selected-provider smokes passed.
- `speech_service_logs` currently fails when a managed service log contains
  non-UTF-8 bytes. This did not block service startup, health, or synthesis, but
  it limits diagnostics for affected logs.
- Style-Bert is online and synthesizes successfully, while the provider matrix
  reports `process_status: stopped` because the active Style-Bert process is
  externally owned rather than the current supervisor instance.

Remaining risks/follow-up:

- Make managed TTS log-tail decoding loss-tolerant so non-UTF-8 service output
  remains inspectable.
- Consider representing externally owned but healthy Style-Bert processes more
  explicitly than `online: true` plus `process_status: stopped`.
- Preserve the Step 27F future hook for converging Lumos relationship state and
  legacy visible intimacy behind one authoritative persistence path.
- These follow-ups are documented and non-blocking for the completed TTS
  release/Startup closure.

Commit:

- `step-27-live-tts-startup-closure`

### Step 28: Resolve Style-Bert Styles Against The Selected Model

Scope:

- Stop sending mood-derived Style-Bert style names that the selected model
  does not expose.
- Preserve mood-dependent speed and future multi-style model behavior without
  presenting a capability fallback as a synthesis failure.

Affected surfaces:

- `crates/core/src/service/speech/tts_providers.rs`
- Style-Bert provider regression tests and live provider evidence.

Path/OS compatibility check:

- Use the configured local Style-Bert HTTP service and its portable
  `/models/info` capability response; do not add filesystem paths or
  platform-specific behavior.

Implementation steps:

- Resolve the requested model from `/models/info` and inspect its `style2id`
  map before chunk synthesis.
- Use the requested mood style when supported; otherwise select `Neutral` or
  the model's first declared style once for the whole synthesis operation.
- Keep the existing bounded HTTP-422 retry only as a race/compatibility guard,
  not as the normal path for every text chunk.
- Add regression coverage for single-style and multi-style model capability
  responses.

Verification:

- `cargo test -p elaina-core service::speech`
- `cargo check --workspace`
- Live Happy-mood Style-Bert synthesis with no repeated
  `style=Happy not found` requests.

Real-run plan:

- Query the active Style-Bert `/models/info` response, confirm the current
  Elaina models declare only `Neutral`, and complete a Happy-mood synthesis
  through the selected-provider path.

Startup sync plan:

- Defer release and Startup synchronization until Steps 28-30 all pass.

Rollback/follow-up risks:

- A model trained with only `Neutral` cannot synthesize genuine named Happy,
  Angry, or Sad style vectors. The resolver must expose that limitation
  honestly while allowing a future multi-style model to use its styles
  without code changes.

### Result Record 28: Style-Bert Model-Aware Style Resolution

Changed:

- Added a single `/models/info` capability query before Style-Bert chunk
  synthesis.
- The selected model is resolved from its configured model identity and its
  declared `style2id` map now determines the effective style.
- Supported mood styles remain unchanged. Unsupported styles resolve once to
  `Neutral` or the model's first declared style before any `/voice` request.
- Kept the existing HTTP-422 Neutral retry as a compatibility guard and made a
  successful guard retry affect later chunks.
- Added regression coverage for current single-style Elaina models, future
  multi-style models, and unknown-model compatibility behavior.

Verified:

- Active `GET http://127.0.0.1:5000/models/info` response: all twelve loaded
  Elaina models declare only `style2id: { "Neutral": 0 }`.
- `cargo test -p elaina-core style_bert_ -- --nocapture`: 3 passed, 2 existing
  soak tests ignored, 0 failed.
- `cargo check --workspace`
- `git diff --check`

Real-run result:

- A selected-provider Happy-mood Style-Bert smoke request resolved
  `Happy -> Neutral` once, retained the Happy speed override, and generated a
  valid WAV with `fallback_used=false`.
- Evidence:
  `Data/Runtime/release_evidence/tts_provider_smoke_20260607_034600.json`.
- The provider log records the new request with `style=Neutral` and no new
  `style=Happy not found` validation failure.

Startup sync result:

- Deferred until Steps 29-30 pass and Step 31 builds the combined release.

Problems encountered:

- The current Elaina Style-Bert weights do not contain trained named emotion
  styles. Code cannot create genuine Happy/Angry/Sad style vectors that the
  model does not expose.

Remaining risks/follow-up:

- To obtain genuine named Style-Bert emotions, install or train a model whose
  `/models/info` entry declares those styles. The resolver will use them
  automatically.

Commit:

- `step-28-resolve-style-bert-model-styles`

### Step 29: Bound And Auto-Follow The Companion Speech Bubble

Scope:

- Prevent long generated text from expanding the companion bubble beyond the
  usable desktop viewport or appearing swallowed.
- Preserve the complete generated text instead of clearing or truncating it.

Affected surfaces:

- `Web/src/UI/SpeechBubble.tsx`
- Frontend bubble regression coverage.

Path/OS compatibility check:

- Use responsive CSS viewport constraints and DOM scrolling only; no
  platform-specific paths or APIs.

Implementation steps:

- Give the text body a stable responsive maximum height and internal vertical
  scrolling while leaving the stop control and action label visible.
- Auto-follow the newest content as streaming/reveal text grows.
- Keep the outer renderer bounds bounded so click-through synchronization does
  not cover an unbounded off-screen region.
- Add regression coverage that proves the bounded scroll container and
  auto-follow behavior remain present.

Verification:

- `npm --prefix Web run build`
- Focused frontend regression check for the speech bubble.
- Real desktop replay with a response longer than one bubble viewport.

Real-run plan:

- Generate or inject a long response, confirm the bubble remains bounded,
  scrolls internally, follows new content, and retains all text.

Startup sync plan:

- Defer release and Startup synchronization until Steps 28-30 all pass.

Rollback/follow-up risks:

- Automatic following can compete with manual reading. The first repair favors
  the newest spoken/generated content; a later UX preference may add a
  user-controlled pause-follow state.

### Result Record 29: Bounded Auto-Follow Speech Bubble

Changed:

- Added a responsive maximum height and internal vertical scrolling to the
  companion speech text body.
- Preserved the full text with whitespace wrapping and long-word breaking.
- Kept the stop control and action label outside the scrolling text body.
- Added a small reusable follow-latest helper and behavioral regression
  assertion that advances the scroll position to the newest content.

Verified:

- `npm run check:speech-lifecycle` from `elaina-rs\Web`
- `npm run build` from `elaina-rs\Web`
- `cargo build -p elaina-tauri`
- `git diff --check`

Real-run result:

- Blocked in the current Codex execution environment: the approved
  `Start-Process` desktop launch request was rejected because the environment's
  execution approval quota was exhausted.
- This was an environment permission/quota failure, not an Elaina process
  startup or build failure.
- The bounded scroll container and follow-latest behavior remain pending final
  release desktop observation in Step 31.

Startup sync result:

- Deferred until Steps 30-31.

Problems encountered:

- A real Tauri desktop instance could not be launched from this session after
  the successful debug build because the external launch approval was denied.

Remaining risks/follow-up:

- Confirm on the final real desktop run that the chosen `52vh` text-body limit
  remains comfortable on the user's desktop scale and that streamed text
  visibly follows the newest content.

Commit:

- `step-29-bound-auto-follow-speech-bubble`

### Step 30: Stabilize Managed Settings Windows And Listener Cleanup

Scope:

- Keep the Settings managed window open after the toolbar action.
- Remove lifecycle races that leave Tauri callback registrations completing
  after a window or React effect has already been disposed.
- Remove the observed form-field DevTools warning from the initial Settings
  surface when its exact source is confirmed.

Affected surfaces:

- `Web/src/Service/useManagedWindowController.ts`
- `Web/src/Service/eventBus.ts`
- `Web/src/Service/useCompanionEventBridge.ts`
- `crates/tauri/src/window_manager.rs`
- The exact Settings form control responsible for the observed warning.

Path/OS compatibility check:

- Managed child windows must share a compatible WebView profile policy with
  the main Tauri process. Windows-specific WebView2 handling remains behind
  the existing Tauri window manager boundary; Linux/macOS behavior keeps the
  default managed-window path.

Implementation steps:

- Remove the conflicting per-child WebView2 data-directory override for
  ordinary managed app windows so Settings and Platform share the process'
  already-isolated main profile.
- Make asynchronous Tauri listener registration cancellation-safe: listeners
  that resolve after disposal must immediately unregister and must not update
  disposed React state.
- Keep the managed-window open indicator synchronized with actual open/closed
  events and handle duplicate open requests without creating a second window.
- Identify and name the initial Settings form control that triggers the
  DevTools accessibility warning.
- Add focused regression tests/checks for profile policy and listener cleanup.

Verification:

- `npm --prefix Web run build`
- `cargo test -p elaina-tauri`
- `cargo check --workspace`
- Repeated real Settings open, close, and reopen cycle with DevTools console
  inspection.

Real-run plan:

- Launch a clean desktop process, open Settings from the toolbar, keep it open
  while settings data loads, close it, and repeat several times.
- Confirm no new callback-id warnings are emitted during normal open/close.
  Reload-only callback warnings, if any remain, must be recorded separately
  from product window lifecycle behavior.

Startup sync plan:

- After Steps 28-30 pass together, build the Windows release, replace the
  documented Startup executable through the existing deployment path, compare
  SHA256 hashes, and launch the Startup copy.

Rollback/follow-up risks:

- WebView2 callback warnings caused only by an intentional DevTools reload may
  remain a framework diagnostic. Do not hide those warnings if normal managed
  window open/close no longer reproduces them.

### Result Record 30: Stable Managed Settings Window Lifecycle

Changed:

- Removed the per-child `data_directory` override for ordinary managed
  Settings and Platform windows. They now share the main process' already
  isolated WebView profile.
- Preserved the dedicated isolated data directory only for
  `browser.elaina`.
- Made managed-window close-listener registration disposal-safe and added
  explicit error handling for both managed-window and companion event-bus
  listener setup.
- Added stable form names to the initial Settings developer-mode and
  model-route provider/model/weight/language controls.
- Extended the maintained window-shell check and Tauri unit coverage for the
  managed-window profile and listener contracts.

Verified:

- `npm run check:window-shell` from `elaina-rs\Web`
- `npm run build` from `elaina-rs\Web`
- `cargo test -p elaina-tauri`: 2 passed, 0 failed.
- `cargo check --workspace`
- `git diff --check`

Real-run result:

- Blocked by the same current Codex desktop-launch approval quota recorded in
  Result Record 29. A real Settings open/close/reopen cycle could not be
  launched from this session after the successful builds.
- The root conflict is removed at the owning Tauri window-manager boundary,
  but the user's visible flash/disappear scenario remains pending Step 31
  desktop observation.

Startup sync result:

- Deferred until Step 31.

Problems encountered:

- An attempted single-file `cargo fmt` invocation formatted unrelated Rust
  workspace files. Those formatting-only changes were immediately removed;
  only the intended `window_manager.rs` change remains.
- Tauri callback-id warnings produced solely by a deliberate page reload can
  still be emitted by the framework. The repair prevents normal React disposal
  races from retaining late listener registrations and does not suppress
  legitimate reload diagnostics.

Remaining risks/follow-up:

- Confirm the Settings window stays visible while asynchronous settings data
  loads and that normal open/close/reopen emits no new callback-id warning.
- If a reload-only callback warning remains, treat it separately from the
  managed-window product lifecycle rather than hiding the warning.

Commit:

- `step-30-stabilize-managed-settings-window`

### Step 31: Re-run Regression Matrix And Replace The Startup Build

Scope:

- Revalidate the post-release fixes together and replace the previously
  synchronized Startup executable.

Affected surfaces:

- Steps 28-30 implementation and evidence.
- This planning record.

Implementation steps:

- Run focused tests after each small update and commit it with this planning
  record.
- Run the full frontend/workspace gates after all fixes are integrated.
- Build and launch the release, verify long-bubble, Settings lifecycle, and
  Happy-mood Style-Bert behavior, then synchronize Startup.

Verification:

- `cargo test --workspace`
- `cargo check --workspace`
- `npm --prefix Web run build`
- Relevant maintained frontend regression checks.
- `cargo tauri build`
- `git diff --check`
- `node elaina-rs/scripts/check-planning-record.mjs`

Real-run plan:

- Repeat the four user-reported scenarios on the release build and preserve
  logs/screenshots or command evidence.

Startup sync plan:

- Compare release and Startup SHA256 hashes and launch the Startup executable
  after synchronization.

Rollback/follow-up risks:

- Do not claim genuine multi-style emotional synthesis until a selected
  Style-Bert model declares trained style vectors beyond `Neutral`.

### Result Record 31: Post-Release Repair Build And Startup Sync

Changed:

- Aggregated the model-aware Style-Bert style resolver, bounded auto-follow
  speech bubble, and managed Settings window lifecycle repairs.
- Built the Windows release and replaced the Startup executable with the
  verified release artifact.

Verified:

- `cargo test --workspace`: 360 passed, 7 explicitly ignored, 0 failed.
- `cargo check --workspace`
- `npm run build` from `elaina-rs\Web`
- `cargo tauri build`
- `git diff --check`
- `node elaina-rs\scripts\check-planning-record.mjs`
- Release executable:
  `E:\Elaina\elaina-rs\target\release\elaina-tauri.exe`
- Bundles:
  - `E:\Elaina\elaina-rs\target\release\bundle\msi\elaina-rs_0.1.0_x64_en-US.msi`
  - `E:\Elaina\elaina-rs\target\release\bundle\nsis\elaina-rs_0.1.0_x64-setup.exe`

Real-run result:

- The Step 28 live selected-provider Happy-mood Style-Bert synthesis passed
  and produced
  `Data/Runtime/release_evidence/tts_provider_smoke_20260607_034600.json`
  without sending an unsupported Happy style request.
- The final release desktop could not be launched from the current Codex
  session because the required `Start-Process` action was rejected after the
  environment's execution approval quota was exhausted.
- Therefore the long-bubble visual behavior and Settings open/close/reopen
  behavior are implemented, built, and deployed but remain pending direct
  desktop observation.

Startup sync result:

- Startup target: `E:\Elaina\Startup\elaina-tauri.exe`
- Release SHA256:
  `BFCB5C5FEA8A94C953E232AF961F24CDDE0318597FACFC463E0D23AC6A7D088B`
- Startup SHA256:
  `BFCB5C5FEA8A94C953E232AF961F24CDDE0318597FACFC463E0D23AC6A7D088B`
- The synchronized Startup executable was not launched from this session due
  to the same external launch-approval blocker.

Problems encountered:

- Desktop process launch permission was unavailable after successful debug and
  release builds. No workaround was attempted.
- Existing non-blocking build warnings remain for large frontend chunks,
  dynamic/static imports, incremental-cache hard linking, and unused helper
  functions.

Remaining risks/follow-up:

- On the next user-launched Startup run, verify:
  - Settings stays open and can close/reopen normally.
  - normal Settings lifecycle emits no new Tauri callback-id warning.
  - a long response remains inside the bounded bubble and follows the newest
    text.
- A genuine named Happy Style-Bert output still requires a model trained with
  a declared Happy style vector; the current Elaina models only declare
  Neutral.

Commit:

- `step-31-build-sync-post-release-repairs`

### Step 32: Restore Managed WebView2 Environment Parity

Trigger evidence:

- The user-launched Startup build on 2026-06-07 logged
  `HRESULT(0x8007139F)` while creating the Settings webview.
- The main window and ordinary managed windows share
  `Data/Runtime/WebView2/main`, but only the main window currently receives
  `--autoplay-policy=no-user-gesture-required`.
- Result Record 31's Settings deployment statement is therefore superseded:
  the release was synchronized, but the Settings lifecycle was not repaired.

Scope:

- Give ordinary managed app windows the same WebView2 environment-affecting
  browser arguments as the main window.
- Preserve the dedicated Elaina browser's separate profile behavior.
- Add a maintained source/config parity check so the main and managed-window
  browser arguments cannot silently drift again.

Verification:

- `cargo test -p elaina-tauri`
- `npm --prefix Web run check:window-shell`
- `cargo check --workspace`
- Launch the rebuilt desktop app, open Settings, leave it open while settings
  load, close it, and open it again.
- Treat any `failed to create webview` or `HRESULT(0x8007139F)` line as a
  failure even if the toolbar button remains highlighted.

Commit boundary:

- Commit this step independently with this planning record staged.

### Result Record 32: Managed WebView2 Environment Parity

Changed:

- Added a shared ordinary-app WebView browser-argument constant to the Tauri
  window manager.
- Settings and Platform now apply the same
  `--autoplay-policy=no-user-gesture-required` argument as the configured main
  window while `browser.elaina` keeps its separate profile behavior.
- Extended the maintained window-shell check to compare the main-window
  configuration with the Rust managed-window builder.

Verified:

- `cargo test -p elaina-tauri`: 2 passed.
- `npm run check:window-shell` from `elaina-rs\Web`.
- `cargo check --workspace`.
- `git diff --check`.

Real-run result:

- Pending the integrated rebuilt desktop launch in Step 35. This result does
  not claim the Settings window is fixed until open, sustained load, close,
  and reopen are observed without `HRESULT(0x8007139F)`.

Problems encountered:

- The previous profile-sharing repair was incomplete because WebView2
  environment compatibility also includes browser arguments.

Remaining risks/follow-up:

- Rebuild and perform the real Settings lifecycle observation in Step 35.

Commit:

- `step-32-align-managed-webview-environment`

### Step 33: Restore Speech Bubble Terminal Auto-Hide

Trigger evidence:

- The bounded, scrolling bubble remains visible indefinitely after speech
  playback completes.
- The accepted WAV callback revalidates the active speech operation at audio
  completion. The operation can legitimately cease being active before the
  callback runs, causing the callback to return before scheduling bubble hide.
- Result Record 29 remains valid only for bubble bounds and auto-follow; its
  lifecycle behavior is not sufficient for terminal auto-hide.

Scope:

- Keep strict speech and turn identity validation when accepting a WAV.
- Once accepted playback starts, finalize its bubble by the captured turn
  identity rather than requiring the speech operation to remain active.
- Never allow a stale playback callback to reveal or hide a newer turn.
- Add regression coverage for an accepted playback whose speech operation is
  cleared before completion and for a genuinely stale older turn.

Verification:

- `npm --prefix Web run check:speech-lifecycle`
- `npm --prefix Web run build`
- Real desktop playback reaches its terminal callback, then the current bubble
  disappears after the configured grace period.
- Starting a newer turn before an older playback callback completes does not
  hide the newer bubble.

Commit boundary:

- Commit this step independently with this planning record staged.

### Result Record 33: Turn-Owned Speech Bubble Auto-Hide

Changed:

- Added a distinct playback-completion identity rule.
- WAV acceptance still requires the active speech and turn identities to
  match.
- After acceptance, dialogue playback completion is owned by the captured
  turn, so clearing the active speech operation no longer prevents the
  terminal reveal and hide timer.
- Completion from an older turn remains unable to reveal or hide the current
  turn's bubble; standalone playback still requires the active speech ID.

Verified:

- `npm run check:speech-lifecycle` from `elaina-rs\Web`.
- The lifecycle regression check covers:
  - accepted current-turn completion after the active speech ID is cleared,
  - rejection of an older turn after a new turn begins,
  - accepted current standalone speech,
  - rejected stale standalone speech.
- `npm run build` from `elaina-rs\Web`.
- `git diff --check`.

Real-run result:

- Pending the integrated rebuilt desktop playback in Step 35. Automated
  coverage proves the callback reaches the hide scheduling path for the
  reported cleared-speech/current-turn state.

Problems encountered:

- The original completion callback reused the stricter WAV-arrival identity
  rule even though the active speech marker has a shorter lifecycle than audio
  playback.

Remaining risks/follow-up:

- Observe one complete real TTS playback and confirm the bubble disappears
  after the terminal grace period.

Commit:

- `step-33-restore-terminal-bubble-hide`

### Step 34: Eliminate The Remaining Main-Surface Form Warning

Trigger evidence:

- DevTools still reports `A form field element should have an id or name
  attribute` on the main companion surface.
- The always-mounted chat text input currently has neither identifier; the
  earlier Settings-only field fixes could not remove this warning.

Scope:

- Add stable form identity to the main chat input.
- Extend the maintained frontend check to cover the always-mounted input so
  this warning cannot regress unnoticed.
- Do not claim all conditional forms are warning-free without mounting and
  checking those surfaces separately.

Verification:

- `npm --prefix Web run check:window-shell`
- `npm --prefix Web run build`
- Open DevTools on a clean desktop launch and confirm the main surface does not
  create the reported form-field issue.

Commit boundary:

- Commit this step independently with this planning record staged.

### Result Record 34: Main Chat Form Identity

Changed:

- Added stable `id` and `name` attributes to the always-mounted companion chat
  input.
- Extended the maintained window-shell check to require those identifiers.

Verified:

- `npm run check:window-shell` from `elaina-rs\Web`.
- `npm run build` from `elaina-rs\Web`.
- `git diff --check`.

Real-run result:

- Pending the clean rebuilt desktop DevTools observation in Step 35.

Problems encountered:

- The previous warning repair covered Settings controls, but the screenshot's
  warning was emitted by a main-surface input that remains mounted even when
  Settings cannot open.

Remaining risks/follow-up:

- Conditional forms outside the clean main surface may still need their own
  mounted DevTools audit; this step removes and guards the reported
  always-mounted source.

Commit:

- `step-34-identify-main-chat-field`

### Step 35: Rebuild, Observe, And Resynchronize Startup

Scope:

- Integrate Steps 32-34, run the full gates, build the release, and replace the
  Startup executable only after the repaired desktop behavior is observed.
- Add the user-approved Computer Use desktop interaction route to the durable
  engineering debugging standard so future Windows UI repairs cannot substitute
  build success or passive screenshots for real interaction.
- Repair the additional standalone-playback lifecycle exposed by the first
  Step 35 release run: WAV arrival clears the welcome bubble's original timer,
  but completion currently reschedules hide only when a dialogue `turnId`
  exists.
- Prevent continuous character hover from generating a new greeting every time
  speech status returns to `ready`. One hover session may produce at most one
  long-hover greeting; leaving the interactive area resets eligibility.

Verification:

- `cargo test --workspace`
- `cargo check --workspace`
- `npm --prefix Web run build`
- `cargo tauri build`
- `git diff --check`
- `node elaina-rs/scripts/check-planning-record.mjs`
- Preserve real-run evidence for Settings open/close/reopen and bubble
  terminal auto-hide.
- Use Computer Use as the preferred Windows desktop interaction path when the
  plugin is available. Exercise the same clicks, waits, close/reopen actions,
  and time-dependent behavior the user reported.
- Cover both dialogue playback and standalone welcome/interaction playback;
  neither may remain visible indefinitely after accepted audio completion.
- Sample bubble text as well as visibility so repeated replacement greetings
  cannot be mistaken for one correctly expiring bubble.

Startup sync plan:

- Compare the release and Startup SHA256 hashes after synchronization.
- Launch the synchronized Startup executable and repeat the two reported
  scenarios before recording completion.

Commit boundary:

- Commit the build, observation, and synchronization record independently.

### Interim Result 35A: Restore Standalone Playback Bubble Hide

Changed:

- Accepted standalone speech playback now schedules the same terminal bubble
  hide grace period as dialogue playback.
- Dialogue completion still reveals the captured turn before hiding; standalone
  completion does not attempt a dialogue reveal.
- Existing standalone speech identity validation continues to reject an older
  speech operation after a replacement begins.

Verified:

- `npm run check:speech-lifecycle` from `elaina-rs\Web`.
- `npm run build` from `elaina-rs\Web`.
- `git diff --check`.

Real-run result:

- The pre-fix release remained visible for more than 25 seconds, confirming the
  startup welcome regression.
- Rebuild and post-fix Computer Use observation remain required before Step 35
  can complete.

Problems encountered:

- WAV arrival intentionally clears the existing bubble timer while audio plays,
  but the completion path had accidentally made timer restoration conditional
  on a dialogue `turnId`.

Remaining risks/follow-up:

- Rebuild the release, replay the standalone welcome, and confirm it disappears
  after playback plus the terminal grace period.

Commit:

- `step-35a-restore-standalone-bubble-hide`

### Interim Result 35B: One Long-Hover Greeting Per Hover Session

Changed:

- Added a long-hover greeting gate with one-shot semantics for each continuous
  hover session.
- The gate locks only when a greeting is actually emitted.
- Leaving the interactive area or opening the platform surface resets the
  gate, allowing a later hover session to greet again.
- Moved the pure arming policy into a standalone module shared by the hook and
  maintained regression check.

Verified:

- Pre-fix live sampling showed changing bubble text across six-second samples,
  proving new long-hover greetings were repeatedly replacing one another.
- `npm run check:speech-lifecycle` from `elaina-rs\Web`, including armed,
  already-shown, pointer-left, and platform-visible policy cases.
- `npm run build` from `elaina-rs\Web`.
- `git diff --check`.

Real-run result:

- Pending the rebuilt release replay. The next run must keep the pointer over
  the character long enough for one greeting, then confirm no second greeting
  appears until the pointer leaves and returns.

Problems encountered:

- Importing the pure policy directly from the React hook caused the narrow Node
  check to traverse the hook's `dialogues/` directory import. Moving the policy
  to its own module restored the maintained check without changing behavior.

Remaining risks/follow-up:

- Rebuild and repeat the hover-session timeline in the live desktop.

Commit:

- `step-35b-bound-long-hover-greetings`

## Verification Plan

Planned automated commands:

```text
cargo check --workspace
cargo test -p elaina-core service::speech
cargo test -p elaina-core service::dialogue
cargo test -p elaina-core domain::life
cargo test -p elaina-core infra::supervisor
cargo test -p elaina-core engine::multimodal_engine
cargo test --workspace
npm --prefix Web run build
npm --prefix Web run check:protocol
npm --prefix Web run check:release-gate
cargo tauri build
```

Additional static checks:

```text
Search for any operational tts_speech_mode, ja_only, zh_only, or bilingual
speech-mode symbols outside archived historical documentation.
Search for cross-engine TTS fallback loops and frontend direct HTTP fallback.
Search for speech_id-to-turn_id direct equality comparisons.
Search for TTS cache publication paths without cancellation/stale checks.
Search for duplicate canonical/static built-in provider dispatch.
Search for startup-time RuntimeConfig snapshots inside concrete TTS providers.
Search for frontend English interruption text used as policy authority.
```

Behavioral gate requirements:

```text
Run target-language validator tables for zh/en/ja.
Run one-rewrite-only and second-failure-skip tests.
Run V2/V4 independent dual-weight transition tests.
Run cancellation-before-cache-publication tests.
Run frontend playback-start/audio-end reveal tests.
Run editable-input/send-lock/polite-stop controller tests.
Run relationship policy tables using played ratio, mood, phase, and count.
```

## Real-Run Scenario Matrix

### Configuration Persistence

1. Select Style-Bert, Japanese, `instant`; save and restart.
2. Select GPT-SoVITS V2ProPlus with distinct GPT and SoVITS weights, Chinese;
   save and restart.
3. Switch to English, then Japanese; save and restart after each.
4. Switch between providers and confirm each remembered language is restored.
5. Confirm normal UI never exposes `auto`, mixed voice output, or future GPT
   languages.

### Style-Bert

1. Japanese display and Japanese voice.
2. Chinese display with emoji/kaomoji plus independent Japanese voice.
3. Mixed candidate voice text causes one rewrite or skip before HTTP.
4. Provider offline produces a Style-Bert-specific failure and full bubble.
5. HTTP 500 produces no GPT fallback.

### GPT-SoVITS V2ProPlus

1. Chinese voice with selected GPT and SoVITS weights.
2. English voice with the same selected weights.
3. Japanese voice with the same selected weights.
4. Change only GPT weight and verify the new pair is applied.
5. Change only SoVITS weight and verify the new pair is applied.
6. Force one weight-setting failure and verify retry succeeds after recovery.
7. Wrong-language voice text rewrites or skips before `/tts`.
8. HTTP 400 produces no Style-Bert fallback.

### GPT-SoVITS V4

1. Repeat two-weight selection and at least one language synthesis.
2. Confirm V4 applied-weight state does not reuse V2ProPlus state.
3. Confirm V4 service/port errors remain V4-specific.

### Higgs / Other Registered Providers

1. Confirm the provider appears in the backend capability/status matrix.
2. Confirm cold process, model loading/unknown, ready, and failure states are
   truthful for available probes.
3. Confirm only verified normal UI languages are selectable.
4. Confirm VRAM/model-load failure does not trigger another provider.

### Display And Playback

1. `instant`: full bubble appears before speech playback.
2. `voice_sync`: bubble remains held until audio playback-start callback.
3. Reveal progresses by short segments and completes by audio end.
4. TTS skip/failure reveals the full bubble immediately.
5. Valid active speech result plays.
6. Wrong-turn result does not play.
7. Obsolete-speech result for the current turn does not play.

### Input And Interruption

1. Type continuously while LLM generation is active.
2. Verify send/Enter locking without textarea locking.
3. Send during synthesis waiting:
   - obsolete synthesis is cancelled/invalidated,
   - no relationship penalty is applied.
4. Send during active playback:
   - audio/reveal stop,
   - old speech is cancelled/stale,
   - one relationship interruption is recorded.
5. Send during active voice-sync reveal and repeat within 60 seconds:
   - conservative consecutive policy applies.
6. Use polite stop:
   - audio/reveal stop,
   - no relationship penalty.
7. Verify the next reply may acknowledge a direct interruption once.

### Startup Closure

1. Build release Tauri executable.
2. Synchronize through the documented Startup route.
3. Compare SHA256 for build and Startup copies.
4. Launch from Startup path.
5. Repeat one Style-Bert and one GPT-SoVITS audible synthesis.
6. Record executable path, timestamp, hash, provider logs, and observed result.

## Rollback / Follow-Up Risks

- Protocol compatibility:
  - New `turn_id` payload fields must remain optional for standalone/older
    callers during migration.
- Actor concurrency:
  - Refactoring speech work out of the serial actor loop can introduce duplicate
    terminals unless ownership is explicit.
- Provider cancellation:
  - Dropping an HTTP future may not stop all external engine compute; stale
    publication guards remain mandatory.
- Language strictness:
  - Strict script checks can reject acronyms or names. The bounded rewrite path
    is the preferred recovery instead of weakening validation.
- LLM latency:
  - Independent voice text and one rewrite can add delay. Bubble display stays
    independent, and rewrite is capped at one attempt.
- GPT weight races:
  - Concurrent weight transitions need provider-local serialization.
- Cache migration:
  - Old cache entries lack the expanded identity. They should not be trusted as
    equivalent to newly keyed results.
- Relationship sensitivity:
  - Penalties must remain small, capped, observable, and limited to direct
    playback/reveal interruption.
- Startup drift:
  - A correct source build is insufficient if Startup launches an older copy.
- External engine variability:
  - Model, CUDA, VRAM, dependency, or local service failures must be recorded as
    blockers rather than hidden through fallback.
- Future tame mode:
  - The hook must be inert until separately designed and explicitly enabled.

## Result Record

Overall status:

- **Reopened / partially complete.**
- Steps 1-10 are historical implementation records, not proof of final
  acceptance.
- Active remaining work is Steps 11-17.
- Final closure is blocked by missing GPT-SoVITS live acceptance and the
  unresolved language, provider, cache, playback, interruption, legacy-config,
  and behavioral-test issues recorded above.

### Result Record 1: Dialogue/Speech Identity

Changed:

- `crates/core/src/interface/event_types.rs`: Added `turn_id`, `voice_language`
  fields to `MultimodalEvent::TtsSynthesized` and `TtsError`. Added new
  `TtsCancelled` variant with the same identity fields.
- `crates/core/src/engine/multimodal_engine.rs`: Added `turn_id` and
  `voice_language` to `MultimodalCommand::SynthesizeSpeech`. Updated
  `synthesize_tracked()` and `synthesize()` to accept and pass these fields.
  Updated `handle_command` to extract `turn_id`, `voice_language`, and `origin`
  from the speech_synthesize payload. All speech lifecycle events (started,
  finished, failed) now include `turn_id` and `voice_language` in their
  payloads. Added 4 protocol tests proving identity contract.
- `crates/core/src/interface/bus_mirror.rs`: Updated `mirror_multimodal_event`
  to include `turn_id` and `voice_language` in TTS mirrored payloads. Added
  `TtsCancelled` mirror with `OperationStatus::Cancelled`.
- `Web/src/Service/objectRuntimeState.ts`: Added `activeSpeechOperationIds`
  set to `ObjectRuntimeState`. Added `turnId` and `voiceLanguage` to
  `ObjectRuntimeEffect`. Speech started events now track the operation ID and
  extract turn_id from payload. TTS delta events extract turn_id and
  voice_language. Speech terminal handler now handles both `failed` and
  `cancelled` phases and cleans up tracked operation IDs.
- `Web/src/Service/useCompanionEventBridge.ts`: Added
  `activeSpeechOperationIdRef` for separate speech operation tracking. Speech
  started events set the active speech ID. Terminal speech events clear it.
  TTS WAV acceptance now uses two-key matching: speech_id must match the active
  speech operation AND turn_id must match the active dialogue turn. Reveal and
  playback callbacks use the turn_id instead of the speech operation ID.
- `Web/src/Service/commandBus.ts`: `synthesizeSpeech` now accepts optional
  `turnId` and `voiceLanguage` parameters, included in the payload along with
  `origin: "companion_dialogue"` when a turn_id is provided.
- `Web/src/Service/useCompanionVoice.ts`: `speakText` now accepts optional
  `turnId` and `voiceLanguage` and passes them to `synthesizeSpeech`.
- `Web/src/App.tsx`: `finishDialogueTurn` now passes the current turn ID and
  voice language to `speakText`.

Verified:

- `cargo check --workspace`: passed (3 warnings, all pre-existing dead code).
- `cargo test --workspace`: 340 passed, 7 ignored, 0 failed.
- `npm --prefix Web run build`: passed all checks (protocol, window-shell,
  release-gate, linux-compat, core-boundaries) and built successfully.
- 4 new protocol tests prove: payload extraction of turn_id/voice_language,
  standalone TTS accepts missing turn_id, lifecycle payload includes turn
  identity, speech_id is never the turn_id.

Problems:

- None encountered during implementation.

Commit:

- `813fccc` step-1-repair-dialogue-speech-identity-contract

### Result Record 2: Cancellation And Stale Guards

Changed:

- `crates/core/src/interface/command.rs`: Added `SpeechCancel` variant to
  `CommandKind` with wire format `"speech_cancel"` in both `from_wire` and
  `as_wire`.
- `crates/core/src/engine/multimodal_engine.rs`: Completely refactored actor
  loop from serial blocking to `tokio::select! biased` with concurrent
  completion and command channels. Speech synthesis is now spawned as an
  independent `tokio::spawn` task with cooperative cancellation via
  `tokio::sync::watch<bool>` and `JoinHandle::abort()` for prompt resource
  release. Added `SpeechCompletion` enum (Finished/Failed/Cancelled) sent
  back via a completion channel. Added `ActiveSpeech` tracking map keyed by
  `speech_id` storing cancel sender and join handle. Added `cancel_speech()`
  public method. Added `MultimodalCommand::CancelSpeech` variant. The actor
  drains completion messages before processing new commands (biased select).
  Added 2 new protocol tests: speech_cancel command extraction, exactly-one
  terminal event for cancelled speech.
- `crates/core/src/interface/bus_mirror.rs`: Already had `TtsCancelled`
  mirror from Step 1 with `OperationStatus::Cancelled` and
  `EventKind::OutputDelta`.
- `Web/src/Service/commandBus.ts`: Added `cancelSpeech(speechId, turnId?)`
  method dispatching `speech_cancel` command. Added `"speech_cancel"` to
  `CommandKind` union type.
- `Web/src/Service/objectRuntimeState.ts`: Added `tts_cancelled` delta event
  handler for speech role, returning `phase: "cancelled"` with `statusText:
  "ready"` and identity fields.
- `Web/src/Service/useCompanionEventBridge.ts`: Added speech lifecycle
  tracking via `activeSpeechOperationIdRef`. On new dialogue turn begin
  (`dialogueBeginMood`), any active speech synthesis is cancelled via
  `commandBus.cancelSpeech()`. Speech terminal events (failed/cancelled)
  clear the active speech reference.

Verified:

- `cargo check --workspace`: passed (3 warnings, all pre-existing dead code).
- `cargo test --workspace`: 342 passed, 7 ignored, 0 failed.
- `npm --prefix Web run build`: passed all checks (protocol, window-shell,
  release-gate, linux-compat, core-boundaries) and built successfully.
- 6 protocol tests prove: speech command payload extraction, standalone TTS,
  lifecycle turn identity, speech_id/turn_id distinction, cancel command
  extraction, exactly-one terminal event for cancellation.

Problems:

- Borrow-after-move error in `multimodal_engine.rs`: `correlation_id` was
  moved into the spawned async block then borrowed for the `active_speech`
  insert. Fixed by cloning an `insert_key` before the move.

Commit:

- `0499b2c` step-2-add-speech-cancellation-and-stale-guards

### Result Record 3: Language Configuration Migration

Changed:

- `crates/core/src/service/speech/tts_providers.rs`: Removed `tts_speech_mode`
  fallback in GPT-SoVITS provider. When `tts_speech_language` is empty,
  defaults to `"ja"` directly instead of consulting `tts_speech_mode`.
- `Web/src/Service/dialogue.ts`: Rewrote `currentSpeechText()` to accept a
  language code (`"ja"`, `"zh"`, `"en"`) instead of a mode string. Removed
  import of `normalizeTtsSpeechModeForProvider`. Language-based selection:
  `"zh"` prefers Chinese, `"en"` and default `"ja"` prefer Japanese.
- `Web/src/Service/useCompanionDialogueStream.ts`: Renamed `ttsSpeechMode`
  to `ttsSpeechLanguage` throughout the interface, destructured options,
  optionsRef, and useEffect dependency array.
- `Web/src/App.tsx`: Replaced all `tts_speech_mode` reads with
  `tts_speech_language`. Removed `normalizeTtsSpeechModeForProvider` import.
  `finishDialogueTurn` now uses `voiceLanguage` for backend voice text
  preference and kana-skip guard. Eliminated redundant inner `voiceLanguage`
  declaration.
- `Web/src/Service/settings/modelSettings.ts`: Removed `tts_speech_mode`
  normalization on provider switch. Removed `normalizeTtsSpeechModeForProvider`
  import. Provider language preferences are managed via
  `tts_provider_language_preferences` in SettingsTabGeneral.
- `Web/src/Service/tts.ts`: Added `ttsSpeechLanguageLabel()` function.
  `normalizeRuntimeConfig()` no longer writes `tts_speech_mode`. Retained
  legacy `TtsSpeechMode` type, labels, and normalization for backward
  compatibility only.
- `Web/src/Service/settings/ttsServiceSettings.ts`: Toast notification now
  uses `ttsSpeechLanguageLabel(tts_speech_language)` instead of
  `ttsSpeechModeLabel(tts_speech_mode)`.

Unresolved after Step 3 (required before final closure):

- Rust and TypeScript config shapes still retain `tts_speech_mode`.
- Legacy mode labels, option helpers, and normalization functions remain.
- The active YAML configuration still contains the old key.

Verified:

- `cargo check --workspace`: passed (3 warnings, all pre-existing dead code).
- `cargo test --workspace`: 342 running, 335 passed, 7 ignored, 0 failed.
- `npm --prefix Web run build`: passed all checks and built successfully.
- Repository search finds no operational `tts_speech_mode` reads outside
  the config struct definition, migration boundary, and legacy type defs.

Problems:

- None encountered during implementation.

Commit:

- `0799c48` step-3-complete-explicit-language-configuration-migration

### Result Record 4: Independent Voice Text

Changed:

- `crates/core/src/service/dialogue/prompt_builder.rs`: Added `【VOICE】`
  segment to both `en` and `ja/default` prompt branches. The LLM is now
  instructed to produce a dedicated voice-optimized text region that is
  suitable for reading aloud, free of Markdown/emoji/parenthetical notes,
  and semantically consistent with display text but independently worded.
  Segment order updated to `【MOOD】→【ACTION】→【ZH】→【JA】→【VOICE】`
  (with `【EN】` before `【VOICE】` for English voice).
- `crates/core/src/service/dialogue/bilingual_parser.rs`: Added `【VOICE】`,
  `[VOICE]`, and `VOICE:` tag recognition in `parse_bilingual()`. Added
  `voice` region variable alongside `ja`/`zh`/`en`. Voice text derivation
  now prefers the explicit `【VOICE】` region when present and speakable,
  falling back to display-region selection otherwise. Added 2 new parser
  tests: explicit voice tag priority and display-region fallback.
- `crates/core/src/interface/semantic_events.rs`: Added `turn_id` field
  (with `#[serde(default)]`) to `VoiceTextReady` variant. Added `"language"`
  to the required_fields in the schema manifest.
- `crates/core/src/service/dialogue/service.rs`: Populated `turn_id` field
  in `VoiceTextReady` semantic event emission using the correlation_id.
- `Web/src/App.tsx`: `finishDialogueTurn` now always prefers backend
  voice_text (`voiceOverride.text`) over the display-text fallback,
  regardless of voice language. Removed the `shouldUseBackendVoiceText =
  voiceLanguage === "ja"` condition.

Unresolved after Step 4 (required before final closure):

- `【VOICE】` output is not validated against the selected `zh`, `en`, or `ja`
  target with a complete script table.
- The planned one-attempt background rewrite path is absent.
- A failed rewrite/validation does not yet produce the planned structured skip
  reason.

Verified:

- `cargo check --workspace`: passed (3 warnings, all pre-existing).
- `cargo test --workspace`: 344 running, 337 passed, 7 ignored, 0 failed.
- `npm --prefix Web run build`: passed all checks and built successfully.
- 2 new parser tests prove: explicit VOICE tag takes priority, fallback
  to display region when VOICE is absent.

Problems:

- None encountered during implementation.

Commit:

- `21655d7` step-4-implement-independent-llm-voice-text-contract

### Result Record 5: Preflight And Provider Hardening

Changed:

- `crates/core/src/service/speech/tts_providers.rs`: Made GPT-SoVITS
  two-weight activation transactional. The weight cache
  (`CURRENT_GPT_SOVITS_WEIGHTS`) is now updated only after both GPT and
  SoVITS weight HTTP calls succeed. On partial failure, the cache retains
  the previous value so the next synthesis call retries the activation.
  Weight update failures are now `tracing::error!` (not `warn!`) and
  return a structured `AppError::Api` error, preventing synthesis with
  mismatched weights. SoVITS weight update is skipped if GPT weight update
  fails (fail-fast).
- `crates/core/src/service/speech/tts.rs`: Cache publication is now atomic.
  TTS result bytes are written to a `.tmp` file first, then renamed to the
  final cache path via `std::fs::rename()`. This prevents partial WAV files
  from being served on crash or concurrent reads.

Unresolved after Step 5 (required before final closure):

- Port-reachability preflight before dispatch (currently relies on HTTP
  timeout). Engine-level preflight in `tts_preflight.rs` remains a
  startup-time check.
- Registry vs static dispatch path consolidation. Both paths coexist;
  registry path is aspirational for future plugin providers.
- Cancellation token check before cache publication. The multimodal engine's
  `JoinHandle::abort()` provides prompt resource release; a late cache write
  from an already-aborted task is unlikely but theoretically possible.
- Cache eviction policy and WAV sample-rate limits remain follow-up hardening
  unless live acceptance shows they block required scenarios.

Verified:

- `cargo check --workspace`: passed (3 warnings, all pre-existing).
- `cargo test --workspace`: 344 running, 337 passed, 7 ignored, 0 failed.
- `npm --prefix Web run build`: passed all checks and built successfully.

Problems:

- Type mismatch: weight error was `Err(String)` but function returns
  `Result<Vec<u8>>` (AppError). Fixed by wrapping in `AppError::Api`.

Commit:

- `9ae4afb` step-5-harden-gpt-sovits-weights-and-atomic-cache-publication

### Result Record 6: Playback And Input Behavior

Changed:

- `Web/src/Service/audio.ts`: Added optional `onStart` callback parameter
  to `playAudioWithLipSync`. The callback fires from `audio.onplay` when
  audio playback actually begins, before lip-sync volume tracking starts.
- `Web/src/Service/useCompanionAudio.ts`: Extended queue entry type and
  `playWav` signature to accept an optional `onStart` callback. The callback
  is forwarded to `playAudioWithLipSync`.
- `Web/src/Service/useCompanionEventBridge.ts`: Updated
  `CompanionAudioController.playWav` interface to accept `onStart`.
  Voice-sync reveal (`dialogueStream.startReveal`) is now called from the
  `onStart` callback (audio playback confirmed) instead of being called
  alongside `playWav`. This ensures reveal never begins before audio
  actually plays. The `onDone` callback handles playback completion.

Unresolved after Step 6 (required before final closure):

- Explicit speech/playback/reveal state machine replacing status-string
  inference.
- Polite stop control. The `stopAudio` function exists but has no dedicated
  UI button.
- Audio completion does not explicitly reveal all remaining voice-sync text
  before hide scheduling.

Confirmed during re-audit:

- The main `ChatPanel` text input does not use the disabled state and remains
  editable.
- The send button and Enter submission are locked by `inputDisabled`; this
  behavior must be renamed or modeled explicitly so it cannot regress into
  textarea locking.

Verified:

- `npm --prefix Web run build`: passed all checks and built successfully.
- `cargo test --workspace`: 344 running, 337 passed, 7 ignored, 0 failed.

Problems:

- None encountered during implementation.

Commit:

- `bd07fd5` step-6-voice-sync-reveal-after-playback-start-confirmation

### Result Record 7: Interruption Policy

Changed:

- `crates/core/src/domain/life/state.rs`: Added `InterruptionCue` struct with
  `timestamp`, `mood_at_interruption`, `relationship_phase`, and
  `consecutive_count` fields. The struct is `Serialize`/`Deserialize` and
  stored as `Option<InterruptionCue>` on `LifeState` (already added in prior
  session).
- `crates/core/src/engine/life/mod.rs`: In `record_emotion_event(UserInterruption)`,
  the engine now sets `state.interruption_cue = Some(InterruptionCue { ... })`
  with current mood, relationship phase, and a consecutive count that
  increments when interruptions are within 60 seconds and resets otherwise.
  Added `take_interruption_cue()` method that returns a human-readable context
  string and clears the cue (with persistence). Added 4 new tests: cue
  creation with mood/phase, take-and-clear semantics, consecutive escalation
  within 60s, and reset after 60s gap.
- `crates/core/src/runtime/mod.rs`: Added `take_interruption_cue()` on
  `AppRuntime` that delegates to `LumosEngine.take_interruption_cue()` through
  the `RwLock`.
- `crates/tauri/src/commands/protocol.rs`: Before dispatching `DialogueSendText`
  or `DialogueSendAudio`, the handler now calls `runtime.take_interruption_cue()`
  and, if a cue is pending, injects `[INTERRUPTION_CUE: <context>]` into the
  command payload's `audio_context` field. This threads the cue through the
  existing dialogue pipeline without any signature changes.
- `crates/core/src/service/dialogue/prompt_builder.rs`: Added
  `extract_interruption_cue()` helper that parses the `[INTERRUPTION_CUE: ...]`
  tag from the audio context. In `build_dialogue_prompt_with_time_context`,
  when a cue is detected, a `# 中断提示 (Interruption Cue)` section is injected
  into the system prompt instructing the LLM to naturally acknowledge the
  interruption once, without repeating or over-apologizing. Added 4 new tests:
  tag extraction, no-tag returns None, system prompt includes hint with cue,
  system prompt omits hint without cue.

Unresolved after Step 7 (required before final closure):

- Relationship penalty remains fixed rather than using played ratio, mood,
  relationship phase, and consecutive interruption count.
- Interruption classification does not distinguish direct send, polite stop,
  and synthesis replacement through a structured backend contract.
- The frontend English `audioContext` sentence remains present.
- No stable inert `tame` policy hook exists.

Verified:

- `cargo check --workspace`: passed (3 warnings, all pre-existing dead code).
- `cargo test --workspace`: 352 passed, 7 ignored, 0 failed.
- `npm --prefix Web run build`: passed all checks and built successfully.
- 8 new tests: 4 in `engine::life` (cue creation, take-and-clear, consecutive
  escalation, 60s reset) and 4 in `service::dialogue::prompt_builder` (tag
  extraction, no-tag, prompt injection with cue, prompt omission without cue).

Problems:

- None encountered during implementation.

Commit:

- `cc7bc00` step-7-complete-relationship-aware-interruption-policy

### Result Record 8: Provider Readiness

Changed:

- `crates/core/src/service/speech/tts.rs`: Fixed `get_tts_provider_matrix()`
  model_status derivation. For Style-Bert and GPT-SoVITS providers, port-online
  no longer implies "ready" — now reports "unknown" since there is no
  model-loaded endpoint. For Higgs, the real /model_status endpoint is queried
  asynchronously; "unloaded" is now "loading" when the endpoint responds but
  model_loaded is false, and "unknown" when the endpoint is unreachable.
  Added `model_status` and `last_error` fields to `TtsServiceStatus` struct
  with `#[serde(default)]` for backward compatibility. Updated
  `get_tts_service_status()` to populate both new fields truthfully.
- `Web/src/Service/tts.ts`: Added `model_status?: string` and
  `last_error?: string | null` to the `TtsServiceStatus` TypeScript interface.
- `Web/src/Service/settings/ttsServiceSettings.ts`: `ensureCurrentTtsServiceReady`
  now checks `model_status === "failed"` and throws a readable error before
  attempting synthesis. This applies both when the service is already online
  and after waiting for it to come online.
- `Web/src/UI/StatusTab.tsx`: Added a secondary model-status indicator below
  the online/offline badge. Shows "模型就绪" (green), "模型失败" (red),
  "加载中..." (amber), or "模型状态未知" (muted) based on the model_status
  field. Only shown when the status is not "unloaded".

Verified:

- `cargo check --workspace`: passed (3 warnings, all pre-existing dead code).
- `cargo test --workspace`: 352 passed, 7 ignored, 0 failed.
- `npm --prefix Web run build`: passed all checks and built successfully.

Problems:

- None encountered during implementation.

Commit:

- `2fd4853` step-8-truthful-provider-readiness-and-model-status-reporting

### Result Record 9: Automated Regression Gate

Changed:

- `crates/core/src/service/speech/tts_providers.rs`: Added 2 async tests for
  GPT-SoVITS weight activation failure and retry behavior. Tests verify that
  when either GPT or SoVITS weight update fails, the weight cache retains the
  previous value (allowing retry) and the error propagates as `AppError::Api`.
- `crates/core/src/service/speech/tts.rs`: Added 2 tests for cache identity and
  atomic publication. `cache_key_includes_all_identity_components` verifies the
  FNV1a-64 cache key incorporates provider, model, weights, language, text,
  mood, and reference audio. `atomic_cache_publication_uses_tmp_extension`
  verifies that cache writes use `.tmp` extension before atomic rename.
- `Web/scripts/check-release-gate.mjs`: Added 8 static-analysis regression
  assertions: (1) `activeSpeechOperationIdRef` exists for two-key matching,
  (2) no `speech_id === turn_id` direct comparison, (3) no operational
  `tts_speech_mode` reads in dialogue.ts, (4) `AppError::Api` in
  tts_providers.rs for transactional weights, (5) `with_extension("tmp")` in
  tts.rs for atomic cache, (6) `SpeechCancel`/`cancel_speech` in
  multimodal_engine.rs, (7) `INTERRUPTION_CUE` in prompt_builder.rs,
  (8) `model_status` "unknown" in tts.rs for truthful readiness.

Unresolved after Step 9 (required before final closure):

- The assertions primarily check source-string presence and do not execute the
  frontend or backend behavior they claim to guard.
- No behavioral test covers audio-end full reveal, editable input with
  independent send lock, polite stop, provider-ID resolution, live-config
  refresh, one-attempt language rewrite, or cancellation at cache publication.

Verified:

- `cargo check --workspace`: passed (3 warnings, all pre-existing dead code).
- `cargo test --workspace`: 356 passed, 7 ignored, 0 failed.
- `npm --prefix Web run build`: passed all checks and built successfully.
- `node Web/scripts/check-release-gate.mjs`: passed (all 8 new assertions green).
- 4 new Rust tests: 2 in `tts_providers` (weight failure/retry), 2 in `tts`
  (cache identity/atomic publication).

Problems:

- None encountered during implementation.

Commit:

- `dbdab2f` step-9-automated-regression-gate-tests-for-tts-pipeline-repair

### Result Record 10: Real-Run And Startup Closure

Changed:

- No code changes in this step. Build, deploy, verify, and record only.
- The original Step 10 closure conclusion was superseded by the
  post-implementation re-audit. The build/deployment evidence remains valid for
  that historical executable, but the plan is not closed.

Verified:

- `cargo tauri build`: succeeded (frontend tsc + 5 checks passed, Rust release
  build with opt-level=3/LTO/codegen-units=1/panic=abort/strip in ~5 minutes,
  MSI + NSIS bundles produced).
- `cargo check --workspace`: passed (3 warnings, all pre-existing dead code).
- `cargo test --workspace`: 356 passed, 7 ignored, 0 failed.
- `npm --prefix Web run build`: passed all checks and built successfully.
- `node Web/scripts/check-release-gate.mjs`: passed (all 8 TTS regression
  assertions green).

Real-run result:

**Build output:**
- Executable: `E:\Elaina\elaina-rs\target\release\elaina-tauri.exe`
- Size: 14,089,728 bytes (~13.4 MB)
- Bundles: MSI (`elaina-rs_0.1.0_x64_en-US.msi`) and NSIS
  (`elaina-rs_0.1.0_x64-setup.exe`) in `target/release/bundle/`

**Startup sync:**
- Target: `E:\Elaina\Startup\elaina-tauri.exe`
- Method: `cp -f` (also synced `elaina_tauri_lib.dll`)
- SHA256 (build): `c6bd7a546b1726fc529eb051449f7accafe28215029f531dc6fd9672a1af49ac`
- SHA256 (Startup): `c6bd7a546b1726fc529eb051449f7accafe28215029f531dc6fd9672a1af49ac`
- Hashes match.

**Startup launch:**
- Process: PID 18088, path `E:\Elaina\Startup\elaina-tauri.exe`, `--dev-mode`
- Timestamp: 2026-06-06T15:13:30 CST (07:13:30 UTC)
- Bootstrap: complete (DialogueEngine + MultimodalEngine actors started)
- No startup errors, no missing config, no panic

**Style-Bert scenarios (provider online, port 5000):**
- Direct synthesis test: HTTP 200, 232,492 bytes WAV, valid RIFF WAVE PCM
  16-bit mono 44100Hz. Japanese text "こんにちは、私は灰の魔女です".
- Models: 12 Elaina checkpoints loaded on CUDA (e100 through e350).
- Post-repair session logs (06:40 UTC): `language=ja` field present in
  synthesis requests, multi-chunk synthesis (5 sequential chunks), no
  cross-engine fallback attempts.
- Startup session logs (07:13 UTC): synthesis requested with
  `provider=style-bert-vits2-jpextra, language=ja, mood=Proud`, 2 chunks
  dispatched, no errors, no fallback.

**GPT-SoVITS scenarios (provider offline):**
- Port 9880 (V2ProPlus): not reachable
- Port 9881 (V4): not reachable
- Services were not started before this test run. This is an
  environment/service prerequisite, not a code defect.
- Pre-repair logs from 2026-06-05 confirm GPT-SoVITS weight setting was
  working (`Setting GPT-SoVITS weights for gpt-sovits-v2proplus:
  gpt=GPT_weights_v2ProPlus/Elaina_v2ProPlus-e9.ckpt,
  sovits=SoVITS_weights_v2ProPlus/Elaina_v2ProPlus_e9_s1377.pth`).

**Cross-engine fallback elimination (comparing pre/post repair):**
- Pre-repair (2026-06-05): multiple "Attempting online fallback" messages
  when primary provider failed (GPT 400 → Style-Bert, Style-Bert 500 → GPT).
- Post-repair (2026-06-06): zero fallback messages across all sessions.
  No-cross-engine-fallback rule verified in production logs.

Deployment or Startup sync result:

- Release executable built, synced to Startup, SHA256 verified identical.
- Startup-launched process runs from `E:\Elaina\Startup\elaina-tauri.exe`.
- App bootstrap completes successfully. Both DialogueEngine and
  MultimodalEngine actors initialize. No errors in startup log.

Problems:

- GPT-SoVITS services (ports 9880, 9881) were not running during this test.
  The scenarios requiring GPT-SoVITS synthesis could not be executed live.
  This is an acceptance blocker regardless of whether its root cause is
  environment or code.
  Pre-repair logs confirm the weight-setting and dispatch code path was
  reachable when services were available, but those logs do not prove the
  post-repair application.

Remaining risks/follow-up:

- GPT-SoVITS live synthesis verification should be repeated when services are
  running (V2ProPlus port 9880, V4 port 9881) to complete the full scenario
  matrix.
- The pre-repair log shows "Attempting online fallback" which should be
  verified absent in the post-repair code path — the current code does not
  log this string, confirming the fallback code was removed.
- Cache eviction policy remains unimplemented (cache grows unbounded).
- The `elaina-tauri.exe` self-referential commit hash in this document may
  differ by one amend cycle from the actual git HEAD.

Commit:

- `d924113` step-10-real-run-acceptance-startup-sync-and-plan-closure
- Historical commit name retained; its "closure" claim is superseded by this
  reopened plan.

### Result Record 11: Target-Language Preflight And Rewrite

Changed:

- Added the first structured target-language preflight and one-attempt dialogue
  rewrite path in `tts_preflight.rs` and `dialogue/service.rs`.
- This was a partial implementation of Step 11. The later audit found that its
  mixed-language rules and shared enforcement boundary were not strict enough.

Verified:

- The historical commit reported `cargo test --workspace` passing 353 tests.
- It did not include a live wrong-language provider-dispatch check.

Real-run result:

- Not performed for this step.

Problems:

- Implementation and planning changes were combined with Step 12 frontend
  behavior in one commit, so the original checkpoint boundary was not kept.

Remaining risks/follow-up:

- The original "None" claim was incorrect. Strict shared-language vectors,
  bounded mixed-script handling, and final speech-boundary enforcement remained
  unresolved and were repaired by Step 20.

Commit:

- `6cc2740` `step-11-and-12-target-language-preflight-and-frontend-skip-tts`
  (partial Step 11; superseded by `7759405` for the reopened acceptance work).

### Result Record 12: Provider Identity, Live Context, And Stale Publication

Changed:

- `6cc2740` only added the frontend empty-voice override needed to skip speech
  without falling back to display text.
- `cbc78ba` later changed provider/runtime/cancellation surfaces, but did not
  constitute a verified, dedicated Step 12 implementation.

Verified:

- The historical frontend build passed for `6cc2740`.
- No complete canonical-provider, concurrent-weight, or stale-cache publication
  matrix was recorded for the original step.

Real-run result:

- Not performed as a dedicated Step 12 run.

Problems:

- The work crossed step boundaries and `cbc78ba` committed temporary mutation
  scripts alongside product changes.

Remaining risks/follow-up:

- The original "None" claim was incorrect. Speech identity, exactly-one
  terminal behavior, and dual-weight serialization remained unresolved and
  were repaired by Steps 18, 19, and 21.

Commit:

- `6cc2740` (frontend skip only) and `cbc78ba` (partial provider/runtime work);
  no dedicated complete Step 12 commit exists.

### Result Record 13: Playback, Input, And Polite Stop

Changed:

- Partially changed in `cbc78ba`, but the original Step 13 was not completed or
  committed as a dedicated checkpoint.

Verified:

- No dedicated Step 13 behavioral verification was recorded.

Real-run result:

- Not performed.

Problems:

- Playback completion/error semantics and polite-stop ownership remained
  incomplete after the partial work.

Remaining risks/follow-up:

- Superseded and repaired by Step 22 (`bef1408`).

Commit:

- No dedicated original Step 13 commit.

### Result Record 14: Relationship Interruption Policy

Changed:

- `cbc78ba` introduced a partial hard-interruption reset/penalty path, but did
  not implement the complete backend-owned structured policy required by Step
  14.

Verified:

- No dedicated Step 14 policy-table or one-shot-cue verification was recorded.

Real-run result:

- Not performed.

Problems:

- The partial path did not fully distinguish direct send, polite stop, and
  synthesis replacement using backend-owned policy inputs.

Remaining risks/follow-up:

- Superseded and repaired by Step 23 (`61e2256`).

Commit:

- `cbc78ba` (partial only); no dedicated complete original Step 14 commit.

### Result Record 15: Legacy Speech-Mode Removal

Changed:

- The original Step 15 was not executed before the third audit reopened the
  work.

Verified:

- Not verified in the original sequence.

Real-run result:

- Not performed in the original sequence.

Problems:

- The legacy operational surface remained until the later repair sequence.

Remaining risks/follow-up:

- Superseded and completed by Step 24 (`2d60757`); see Result Record 24.

Commit:

- No original Step 15 commit.

### Result Record 16: Behavioral Regression Gate

Changed:

- Not executed in the original reopened sequence.

Verified:

- Not yet verified.

Real-run result:

- Not applicable; this is an automated regression step.

Problems:

- Existing coverage still includes supplemental source-shape checks and needs
  the consolidated behavioral matrix defined by Step 26.

Remaining risks/follow-up:

- Still required as Step 26.

Commit:

- No original Step 16 commit.

### Result Record 17: Full Live Matrix And Startup Closure

Changed:

- Not executed in the original reopened sequence.

Verified:

- Not yet verified.

Real-run result:

- Not performed.

Deployment or Startup sync result:

- Not performed for the repaired implementation.

Problems:

- GPT-SoVITS live service availability and the full Startup-launched matrix
  remain acceptance blockers until Step 27 is executed.

Remaining risks/follow-up:

- Still required as Step 27.

Commit:

- No original Step 17 commit.

### Result Record 18: Single Interruption Owner And Ordering

Changed:

- `crates/tauri/src/commands/protocol.rs`: Removed the transport-layer
  `UserInterruption` mutation. `AppRuntime::dispatch_authorized()` is now the
  sole relationship/emotion owner for `DialogueInterrupt` across desktop,
  mobile, and internal dispatch.
- `Web/src/Service/useCompanionChatController.ts`: Awaited
  `interruptDialogue()` before stopping local playback and submitting the
  replacement dialogue, so the backend cue exists before prompt enrichment.
- `crates/core/src/runtime/tests.rs`: Added a real runtime-dispatch regression
  test with isolated Life state and a registered dialogue command handler.

Verified:

- `cargo test -p elaina-core
  runtime::tests::dialogue_interrupt_records_relationship_once_and_creates_one_cue`:
  passed.
- The runtime test proves one command changes intimacy by exactly `-0.5`, trust
  by exactly `-0.2`, creates one cue, and leaves no second cue after
  consumption.
- `cargo check --workspace`: passed with existing dead-code and incremental
  hard-link warnings.
- `npm --prefix Web run build`: passed TypeScript, protocol, window-shell,
  release-gate, Linux compatibility, core-boundary, and Vite build checks.
- `git diff --check`: passed.

Real-run result:

- Built with `cargo build -p elaina-tauri`.
- Launched the current Debug executable with `--dev-mode` on Windows.
- Process PID 37172 remained running after the startup wait and resolved to
  `target/debug/elaina-tauri.exe`; it was stopped after the smoke check.

Problems encountered:

- Global `cargo fmt --all -- --check` still reports extensive pre-existing
  formatting drift outside this step. Only the two touched Rust files were
  formatted with `rustfmt`.

Remaining risks/follow-up:

- Relationship penalties remain the fixed legacy values until Step 23.
- The command-order regression is typechecked by the frontend build; executable
  frontend lifecycle coverage is scheduled for Step 26.

Commit:

- `step-18-single-owner-interruption-ordering`

### Result Record 19: Exactly-One Speech Terminal

Changed:

- `crates/core/src/engine/multimodal_engine.rs`: Moved cancellation terminal
  ownership into the actor command path. `ActiveSpeech` now retains lifecycle
  identity, cancellation removes and owns the active entry, emits `cancelled`,
  then aborts the worker.
- Late worker completions are accepted only while their `speech_id` remains in
  the active map; completions after cancellation or another terminal outcome
  are discarded.
- Replaced the previous enum-construction assertion with an asynchronous
  behavior test covering first cancel, repeated cancel, and late success.
- `crates/core/src/interface/bus_mirror.rs`: Changed the legacy
  `tts_cancelled` mirror to a delta event so the canonical lifecycle event is
  the sole terminal object event.

Verified:

- `cargo test -p elaina-core engine::multimodal_engine`: 6 passed.
- `cargo test -p elaina-core interface::bus::tests`: 4 passed.
- `cargo check --workspace`: passed with existing warnings.
- The cancellation test observed three emitted compatibility/canonical events
  but exactly one terminal object event for correlation `task_42`, with status
  `cancelled`.
- `git diff --check`: passed.

Real-run result:

- Built with `cargo build -p elaina-tauri`.
- Launched the new Debug executable with `--dev-mode`; PID 38640 remained
  running after the startup wait and resolved to the current build path.
- The process was stopped after the smoke check.

Problems encountered:

- The first test compile used `ObjectEvent.status` as a required value; the
  assertion was corrected to handle its optional protocol shape.

Remaining risks/follow-up:

- Provider cancellation remains cooperative only where provider clients inspect
  the cancellation flag. Actor terminal ownership is now deterministic even
  when provider work cannot stop immediately.
- Live cancellation during an online engine request remains part of Step 27.

Commit:

- `step-19-exactly-one-speech-terminal`

### Result Record 20: Strict Shared Language Preflight

Changed:

- `crates/core/src/service/speech/tts_preflight.rs`: Replaced single-character
  presence checks with a script profile that counts Han, kana, Latin letters,
  and Latin word shape.
- Chinese requires Han content, rejects kana, and permits only bounded uppercase
  acronyms such as `AI`; Japanese requires kana, rejects Han-dominant candidates,
  and permits bounded uppercase acronyms; English requires Latin content and
  rejects Han/kana.
- Added support for extended Han and kana ranges and kept emoji, kaomoji,
  bracketed stage directions, and decorations out of voice text only.
- Added `validate_rewritten_voice_text()` so a failed second validation becomes
  a deterministic mixed-language or language-mismatch skip rather than another
  rewrite.
- `crates/core/src/service/speech/tts.rs`: Routed standalone/capability speech
  through the same validator before reference-audio, model, cache, or provider
  work. Removed the duplicate local cleaner and Style-Bert-only language check.
- `crates/core/src/service/dialogue/service.rs`: Applied validation/rewrite to
  fast replies and deterministic tool replies as well as normal streamed
  dialogue. Rewrite output is revalidated through the second-attempt skip path.

Verified:

- `cargo test -p elaina-core service::speech`: 27 passed.
- `cargo test -p elaina-core service::dialogue`: 37 passed.
- `cargo check --workspace`: passed with existing warnings.
- `npm --prefix Web run build`: passed all configured checks and Vite build.
- Table coverage includes pure zh/en/ja, `AI` acronyms, emoji, kaomoji,
  Han-dominant Japanese candidates, ordinary English mixed into zh/ja,
  wrong-language candidates, unsupported languages, and second-failure skip.
- `standalone_synthesis_preflight_uses_shared_language_validator` proves invalid
  standalone text fails before provider dispatch and decoration-only text skips.
- `git diff --check`: passed.

Real-run result:

- Built with `cargo build -p elaina-tauri`.
- Launched the current Debug executable with `--dev-mode`; PID 8784 remained
  alive after the startup wait and resolved to the current build path.
- The process was stopped after the smoke check.

Problems encountered:

- No implementation blocker. Full LLM rewrite observation requires an online
  dialogue provider and remains in the final live matrix.

Remaining risks/follow-up:

- The deterministic classifier deliberately supports Chinese, English, and
  Japanese only. Additional languages require explicit rules and product
  enablement.
- Proper names written as ordinary foreign words trigger rewrite; only bounded
  uppercase acronyms are accepted as incidental mixed script.
- Live one-attempt rewrite success/failure and audible provider rejection remain
  Step 27 scenarios.

Commit:

- `step-20-strict-shared-language-preflight`

### Result Record 21: Serialized GPT-SoVITS Weight Pairs

Changed:

- Added a canonical provider-local asynchronous transition lock for each
  GPT-SoVITS base URL.
- Serialized the complete applied-pair comparison, GPT weight update, SoVITS
  weight update, and successful cache update transaction without holding a
  synchronous mutex across an await.
- Kept V2ProPlus and V4 lock/cache identities independent.
- A failed weight update now leaves the applied-pair cache unchanged and
  prevents the `/tts` request.
- Reworked the provider failure tests to use guaranteed closed ephemeral ports
  instead of assuming local service ports are unavailable.

Verified:

- `cargo test -p elaina-core service::speech::tts_providers`: passed 3 tests.
- The concurrent fake-server test observed one complete pair
  (`set_gpt_weights` then `set_sovits_weights`) before the other pair began;
  no cross-pair interleaving occurred.
- `cargo test -p elaina-core service::speech::tts::tests`: passed 17 tests.
- `cargo check --workspace`: passed.
- `cargo build -p elaina-tauri`: passed.
- `git diff --check`: passed.

Real-run result:

- Launched `target/debug/elaina-tauri.exe --dev-mode` after the build. Process
  37224 remained alive through the five-second startup observation and was then
  stopped deliberately.

Problems encountered:

- The build retained existing warnings about incremental-cache hard linking and
  unused tool-discovery helpers; neither warning is caused by this step.

Remaining risks/follow-up:

- The concurrency proof uses a controlled fake server. Switching real local
  V2ProPlus and V4 model pairs and producing playable audio remains part of the
  Step 27 live acceptance matrix.

Commit:

- `step-21-serialize-gpt-sovits-weight-pairs`

### Result Record 22: Playback Lifecycle And Polite Stop

Changed:

- Added an explicit frontend speech lifecycle with idle, synthesizing,
  buffering, playing, revealing, stopping, completed, and failed phases.
- Replaced the positional audio callbacks with one settled result:
  `completed`, `stopped(reason)`, or `failed(error)`. Audio error and rejected
  `play()` paths no longer invoke the normal-completion callback.
- Added structured stop reasons. The bubble stop control emits
  `{ kind: "polite_stop", requestedAt }`; replacement, voice-disable,
  input-media, window-change, and unmount stops remain distinguishable.
- Normal completion, polite stop, replacement stop, and playback failure each
  reveal the full bubble at most once when the stopped speech still belongs to
  the active turn.
- Kept the input element editable while submission is locked; the Enter send
  path and send button remain locked.
- Added `check:speech-lifecycle` to the frontend build gate.

Verified:

- State transitions:
  - synthesize -> buffer -> play -> reveal -> complete = `completed`;
  - synthesize -> buffer -> play -> reveal -> stop -> stopped = `completed`;
  - synthesize -> buffer -> failed -> late complete remains `failed`.
- `npm run check:speech-lifecycle`: passed, including the source contract that
  submission lock does not disable the input and still disables send.
- `npm run build`: passed twice with protocol, window-shell, speech-lifecycle,
  release-gate, Linux-compatibility, and core-boundary checks.
- `cargo build -p elaina-tauri`: passed.
- `git diff --check`: passed.

Real-run result:

- Launched the rebuilt desktop binary without DevTools and observed it remain
  alive through a twenty-second startup window. The main companion UI, Elaina
  render, and speech bubble all reached the desktop.
- The local TTS services were offline during the observation, so no active
  speech existed and the polite-stop control correctly remained hidden.

Problems encountered:

- The in-app browser connection failed twice during Windows sandbox setup, so
  it was not counted as UI verification. Real desktop launches and screenshots
  were used instead.
- Existing Vite chunk-size/dynamic-import warnings and Rust incremental-cache
  warnings remain unchanged.

Remaining risks/follow-up:

- A real polite-stop click during active generated speech remains part of the
  Step 27 live TTS matrix.
- Step 23 will carry the structured interruption kind into the backend policy;
  this step only establishes the frontend action and stop-reason boundary.

Commit:

- `step-22-finish-playback-and-polite-stop`

### Result Record 23: Relationship Interruption Policy

Changed:

- Added governed interruption kinds `direct_send`, `polite_stop`, and
  `synthesis_replaced` across the frontend command payload and backend domain.
- The frontend now carries `turn_id`, `speech_id`, elapsed seconds, duration,
  played ratio, and request timestamp from the active playback identity.
- The backend independently resolves mood, relationship phase, and recent
  consecutive count. Frontend mood and relationship labels are not accepted.
- Replaced the fixed relationship penalty with the normal policy:
  - early playback increases the small base impact;
  - near-complete playback reduces it;
  - angry/sulking mood increases it while happy/proud mood reduces it;
  - closer relationship phases are more forgiving;
  - up to three recent repeats escalate conservatively;
  - intimacy loss is capped at `0.75` and trust loss at `0.30`.
- Added a stable `normal`/`tame` policy enum. `tame` is an inert zero-impact
  hook and is not exposed in product UI.
- Split persistent recent-interruption history from the one-shot dialogue cue,
  so consuming the next-reply cue no longer resets consecutive-count policy.
- Direct send records one cue and relationship impact. Polite stop and
  synthesis replacement cancel speech without dialogue interruption,
  relationship impact, emotion mutation, or cue creation.

Verified:

- Default direct interruption in the default acquaintance/normal context
  changed intimacy by approximately `-0.198` and trust by `-0.055`.
- The policy-table tests prove an early repeated angry interruption is stronger
  than a near-complete happy intimate interruption while staying under caps.
- `cargo test -p elaina-core domain::life::interruption`: passed 3 tests.
- `cargo test -p elaina-core engine::life::tests`: passed 21 tests, including
  cue consumption without consecutive-history reset.
- Runtime direct-interruption and zero-impact polite/replacement tests passed.
- `cargo test -p elaina-core service::dialogue::prompt_builder::tests`: passed
  7 tests, including one-shot cue injection/omission.
- `cargo check --workspace`, `npm run build`, `cargo build -p elaina-tauri`,
  and `git diff --check`: passed.

Real-run result:

- Launched `target/debug/elaina-tauri.exe --dev-mode`; process 25788 remained
  alive through the five-second startup observation and was stopped
  deliberately.

Problems encountered:

- An initial scoped `cargo fmt` invocation formatted unrelated workspace files.
  Those changes were removed and the functional edits were reapplied in the
  existing file style before verification.
- Existing Rust incremental-cache/unused-helper warnings and Vite chunk warnings
  remain unchanged.

Remaining risks/follow-up:

- Live direct-send, polite-stop, and synthesis-replacement observation with an
  online TTS service remains part of Step 27.
- The `tame` hook is intentionally inert and unavailable; implementing the
  larger mode remains future work.

Commit:

- `step-23-relationship-interruption-policy`

### Result Record 24: Legacy Speech-Mode Removal

Changed:

- Removed the legacy `tts_speech_mode` type, labels, provider normalizer, and
  companion settings surface from the frontend.
- Removed `tts_speech_mode` from the Rust companion configuration and default
  YAML while preserving a `ja` default for missing `tts_speech_language`.
- Added a legacy-load/clean-save regression test and expanded the release gate
  to reject the legacy key anywhere in operational source, scripts, or root
  configuration files.
- Removed the legacy key from the active `Config/setting.yaml` and Startup
  `config/setting.yaml` deployment copies. These deployment files are ignored
  by Git and are therefore not part of this commit.

Verified:

- `cargo test -p elaina-core infra::loader::config::tests` passed (3 tests).
- `npm run check:release-gate`, `npm run build`, `cargo check --workspace`,
  `cargo run -p elaina-core --bin readiness_smoke`, and
  `cargo build -p elaina-tauri` passed.
- Exact static searches found no legacy field or frontend type/helper names in
  operational source and no legacy key in active or Startup configuration.
- `git diff --check` passed.

Real-run result:

- `target/debug/elaina-tauri.exe --dev-mode` started successfully on
  2026-06-07 (PID 32268), remained alive through the smoke interval, and was
  then stopped by the verification command.

Problems encountered:

- Existing Rust incremental hard-link warnings, unused tool-discovery helper
  warnings, and Vite dynamic-import/chunk-size warnings remain unrelated.

Remaining risks/follow-up:

- Historical planning documents intentionally retain legacy terminology as
  audit evidence.
- Step 27 must confirm the final synchronized Startup package also omits the
  removed key.

Commit:

- `step-24-remove-legacy-tts-speech-mode`

### Result Record 25: Temporary Script And Plan Cleanup

Changed:

- Removed the committed one-use mutation scripts:
  `patch_all.js`, `patch_all_2.js`, `patch_bridge.js`, `patch_bridge.py`,
  `patch_companion.js`, `patch_dialogue.js`, `patch_dialogue.py`,
  `patch_types.js`, and `redo_steps.js`.
- Corrected Result Records 11-17 to distinguish partial historical work,
  missing dedicated checkpoints, later superseding repairs, and still-open
  Steps 26-27.

Verified:

- Repository search found no maintained references to any removed script.
- `npm run check:release-gate`, `npm run build`,
  `node scripts/check-planning-record.mjs`, and `git diff --check` passed.

Real-run result:

- Not applicable for repository-only cleanup.

Problems encountered:

- CodeGraph is initialized for `elaina-rs` but intentionally indexes product
  source rather than the root-level one-use mutation scripts; literal
  repository search was used to prove zero references.

Remaining risks/follow-up:

- Result Records 16-17 remain open because their behavioral gate and live
  Startup matrix are Steps 26-27.

Commit:

- `step-25-remove-temporary-patch-scripts`

### Result Record 26: Behavioral Regression Gate

Changed:

- Added `npm run check:tts-regression`, a named behavioral matrix that executes
  ten focused Rust contracts plus the frontend speech lifecycle checks.
- Replaced frontend JSX string inspection with pure behavior checks for
  editable input/independent submission lock, playback completion vs failure,
  and strict parent-turn/child-speech acceptance with stale rejection.
- Extracted atomic cache publication into a testable transaction and added
  executable tests proving cancellation before write or rename exposes neither
  a temporary nor final cache file.
- Removed the old TTS source-shape assertions from the release gate. The gate
  now only ensures the behavioral matrix and selected-provider smoke entries
  remain available.
- Added `npm run smoke:tts-provider` / `tts_provider_smoke`, which dispatches a
  unique request through exactly the selected `TtsService` provider and writes
  evidence without cross-engine fallback.

Verified:

- `npm run check:tts-regression` passed all ten named Rust behaviors and the
  frontend lifecycle/identity/submission policy checks.
- `cargo test --workspace` passed: `elaina-core` 357 passed / 7 ignored and
  `elaina-tauri` 1 passed.
- `cargo check --workspace`, `cargo check -p elaina-core --bin
  tts_provider_smoke`, `cargo test -p elaina-core
  service::speech::tts::tests`, `npm run build`, `npm run
  check:release-gate`, `cargo build -p elaina-tauri`,
  `node scripts/check-planning-record.mjs`, and `git diff --check` passed.

Real-run result:

- `target/debug/elaina-tauri.exe --dev-mode` started successfully on
  2026-06-07 (PID 13896), remained alive through the smoke interval, and was
  then stopped by the verification command.

Problems encountered:

- The first frontend build correctly found that TypeScript could not infer a
  non-null active turn from the pure identity predicate. The accepted turn ID
  is now explicitly retained after validation; the repeated build passed.
- Existing Rust incremental hard-link, unused helper/import, and Vite
  dynamic-import/chunk-size warnings remain unrelated.

Remaining risks/follow-up:

- The selected-provider smoke command is compiled and governed but intentionally
  awaits the live managed-service matrix in Step 27.
- Real application playback/reveal, interruption, and Startup-launched provider
  scenarios remain Step 27 acceptance work.

Commit:

- `step-26-behavioral-tts-regression-gate`

### Result Record 27: Live TTS Matrix And Startup Closure

Changed:

- Ran the managed TTS service lifecycle entry and the selected-provider smoke
  binary against the live local services.
- Collected provider-specific evidence under
  `Data/Runtime/release_evidence/tts_provider_smoke_*.json`.
- Audited the local Higgs Audio Hugging Face cache after its live request
  failed.

Verified:

- The managed services were online on the expected ports:
  - Style-Bert-VITS2-JP-Extra: `0.0.0.0:5000`, PID `25776`.
  - GPT-SoVITS V2ProPlus: `127.0.0.1:9880`, PID `38784`,
    `E:\Elaina\.conda\envs\GPTSoVITS\python.exe`.
  - GPT-SoVITS V4: `127.0.0.1:9881`, PID `36408`,
    `E:\Elaina\.conda\envs\GPTSoVITS\python.exe`.
  - Higgs Audio V3: `127.0.0.1:9882`, PID `37000`,
    `E:\Elaina\.conda\envs\HiggsAudio\python.exe`.
- Style-Bert-VITS2-JP-Extra passed a selected-provider Japanese synthesis with
  `fallback_used=false`; evidence:
  `tts_provider_smoke_20260606_172925.json`.
- GPT-SoVITS V2ProPlus passed selected-provider Chinese, English, and Japanese
  synthesis with `fallback_used=false`; evidence:
  `tts_provider_smoke_20260606_172956.json`,
  `tts_provider_smoke_20260606_173012.json`, and
  `tts_provider_smoke_20260606_173018.json`.
- GPT-SoVITS V4 passed selected-provider Chinese, English, and Japanese
  synthesis with `fallback_used=false`; evidence:
  `tts_provider_smoke_20260606_173048.json`,
  `tts_provider_smoke_20260606_173102.json`, and
  `tts_provider_smoke_20260606_173107.json`.
- Independent GPT and SoVITS weight changes passed for both GPT-SoVITS
  versions without an HTTP 400 or cross-engine fallback; evidence:
  `tts_provider_smoke_20260606_173136.json`,
  `tts_provider_smoke_20260606_173202.json`,
  `tts_provider_smoke_20260606_173207.json`, and
  `tts_provider_smoke_20260606_173213.json`.
- Strict mixed-language preflight rejected a Japanese Style-Bert request
  containing Latin model-name text and a Japanese GPT-SoVITS request
  containing Latin `SoVITS` text before either request reached an engine.
- Higgs Audio V3 passed selected-provider English synthesis with Elaina's
  Neutral reference audio and `fallback_used=false`; evidence:
  `tts_provider_smoke_20260606_184053.json`.
- Built the current debug desktop application with
  `cargo build -p elaina-tauri`.
- The current debug executable reached backend bootstrap, but repeated real
  launches failed to create the main WebView with
  `HRESULT(0x800700AA): requested resource is in use`.

Real-run result:

- Provider matrix passed. Style-Bert-VITS2-JP-Extra, both GPT-SoVITS versions,
  and Higgs Audio V3 completed live selected-provider synthesis with no
  fallback.
- Higgs Audio V3 started and accepted the request, but returned HTTP 500 while
  lazily loading its model:
  `multimodalart/higgs-audio-v3-tts-4b-transformers does not appear to have a
  file named pytorch_model.bin or model.safetensors`.
- The local Higgs snapshot contains configuration, tokenizer, and Python model
  code only. It contains neither `pytorch_model.bin` nor `model.safetensors`;
  therefore the current machine cannot complete Higgs synthesis without the
  external model-weight asset.
- Follow-up inspection found that the configured
  `multimodalart/higgs-audio-v3-tts-4b-transformers` repository is a
  Transformers compatibility source without weights. The official Boson AI
  weight repository is `bosonai/higgs-audio-v3-tts-4b`, currently published as
  a 9.32 GB Safetensors model. Step 27A must separate these two responsibilities
  before a model download is attempted.
- Steps 27A and 27B subsequently repaired the Higgs adapter, installed the
  official assets, and passed selected-provider synthesis with
  `fallback_used=false`; evidence:
  `tts_provider_smoke_20260606_184053.json`.
- Live UI verification for instant text, voice-synchronized text, polite stop,
  replacement, direct interruption, and interruption-aware relationship
  effects remains incomplete. Step 26's behavioral regression gate covers
  these contracts in automation, but it does not replace the required live UI
  matrix.
- The live UI matrix cannot begin because the current debug process remains
  alive without a usable main WebView. Step 27C must isolate the main WebView2
  profile first.
- Step 27C subsequently isolated the main WebView2 profile. The current debug
  executable sustained a real launch with window title
  `Elaina - イレイナ (Rust)` and no WebView creation error.

Deployment or Startup sync result:

- Not performed. Step 27 requires the complete live matrix to pass before a
  Windows release build and Startup synchronization. Preserving the existing
  Startup executable avoids publishing a package that still fails Higgs
  synthesis and lacks the required live UI acceptance.

Problems encountered:

- The ignored managed-service lifecycle test exited with code `1` without
  diagnostic output after starting the missing services. The services remained
  online and were tested directly through the selected-provider smoke binary.
- Higgs Audio's local Hugging Face cache is incomplete. The snapshot at
  `D:\XAnyLabeling\cache\huggingface\hub\models--multimodalart--higgs-audio-v3-tts-4b-transformers\snapshots\30f01593ee6a12efa586c92455afe4b76e45095d`
  contains no model weight file, and the corresponding `.no_exist` record
  confirms several absent tokenizer support files.
- The existing Higgs adapter hardcodes the compatibility repository as if it
  also owned the weights and forces `.to("cuda")`; both assumptions must be
  repaired before live synthesis can be considered valid.
- Repeated debug desktop launches reached backend bootstrap but logged
  `failed to create webview: WebView2 error: HRESULT(0x800700AA)`. Stopping
  identifiable stale WebView2 processes did not resolve it. The Tauri schema
  notes that Windows WebViews using different `additionalBrowserArgs` settings
  require distinct data directories.
- Adding a main-window `dataDirectory` in `tauri.conf.json` did not resolve the
  error on this machine. Launching the same current executable with
  `WEBVIEW2_USER_DATA_FOLDER=E:\Elaina\Data\Runtime\webview2-debug-isolated`
  created the main window successfully with title
  `Elaina - イレイナ (Rust)` and no WebView error. Step 27C must make that
  pre-builder isolation deterministic in the application.
- A post-Step-27C real UI screenshot exposed
  `TTS WAV ignored: stale speech or turn identity` for a matching speech ID
  where both the event and current state lacked a turn ID. The backend
  explicitly supports standalone speech without a turn, so Step 27D must keep
  strict dialogue identity while permitting the all-no-turn standalone case.
- A post-Step-27D real desktop launch reached a Style-Bert startup synthesis,
  but the request returned HTTP 500 after the PyOpenJTalk worker connection
  failed with `WinError 10053`. Port `5000` remained online, proving the
  existing port-only health view can report a false healthy state. Step 27E
  must recover the stale worker connection without changing providers.

Remaining risks/follow-up:

- Higgs asset installation and selected-provider synthesis are complete in
  Steps 27A and 27B.
- Main desktop WebView creation is repaired in Step 27C.
- Rebuild and replay the real desktop UI after Step 27D to confirm a valid
  standalone speech event is no longer discarded by the frontend identity
  gate.
- Complete Step 27E so Style-Bert remains usable after its PyOpenJTalk worker
  connection becomes stale.
- Run the remaining live UI mode and interruption scenarios with the managed
  services online.
- Only after every mandatory scenario passes, build the Windows release,
  synchronize Startup, verify hashes and process paths, and create the
  `step-27-live-tts-startup-closure` commit.

Commit:

- Blocked; no `step-27-live-tts-startup-closure` commit was created. The
  partial live matrix and blocker evidence are recorded separately in
  `step-27-record-live-tts-blocker`.

### Result Record 27A: Higgs V3 Official Model Source Repair

Changed:

- Updated `Voice/Engines/Higgs-Audio/api_higgs.py` to separate the official
  `bosonai/higgs-audio-v3-tts-4b` weight source from the
  `multimodalart/higgs-audio-v3-tts-4b-transformers` compatibility source.
- Added environment-configurable model, compatibility, audio-tokenizer,
  download-policy, proxy, and device-placement settings.
- Defaulted to local-assets-only loading so the first synthesis request cannot
  silently begin an approximately 10.1 GB combined model and codec download.
- Replaced forced `.to("cuda")` placement with `device_map=auto`.
- Added explicit local-asset preflight, HTTP 503 asset errors, and detailed
  `/model_status` diagnostics.
- Bound the official weight load to the compatibility repository's explicit
  dynamic model-class reference so Transformers does not search the weight
  repository for conversion code.
- Added the previously ignored Higgs adapter script to version control so the
  service implementation is reproducible.

Verified:

- `E:\Elaina\.conda\envs\HiggsAudio\python.exe -m py_compile
  E:\Elaina\Voice\Engines\Higgs-Audio\api_higgs.py`
- Imported the adapter and confirmed:
  - official weight source `bosonai/higgs-audio-v3-tts-4b`,
  - compatibility source
    `multimodalart/higgs-audio-v3-tts-4b-transformers`,
  - `device_map=auto`,
  - `HIGGS_LOCAL_FILES_ONLY=true`,
  - exact missing official weight, tokenizer, and codec assets.
- Restarted the service through the managed lifecycle test and confirmed the
  updated `/model_status` response from port `9882`.
- Started an isolated adapter verification process and confirmed `/tts`
  returns HTTP 503 with actionable `hf download` commands instead of the stale
  repository's HTTP 500 missing-weight error.
- Downloaded the official model to
  `D:\XAnyLabeling\cache\huggingface\hub\models--bosonai--higgs-audio-v3-tts-4b`
  and the audio tokenizer to
  `D:\XAnyLabeling\cache\huggingface\hub\models--bosonai--higgs-audio-v2-tokenizer`.
- Confirmed the post-download asset preflight returns an empty missing list.
- Completed live direct zero-shot Higgs synthesis and generated a valid
  `134444`-byte WAV at
  `Data/Runtime/release_evidence/higgs_audio_v3_live.wav`.
- Confirmed the loaded service reports `model_loaded=true`,
  `device_map=auto`, and no last error.
- `git diff --check`
- `node elaina-rs\scripts\check-planning-record.mjs`

Real-run result:

- The adapter repair and official assets complete live direct zero-shot
  synthesis successfully.
- Rust selected-provider synthesis with reference audio remains blocked by the
  existing 90-second client timeout, addressed next in Step 27B.

Problems encountered:

- `Voice/` is ignored by the repository's root `.gitignore`; the adapter had
  not previously been versioned. The repaired script is intentionally staged
  with `git add -f` without exposing the rest of the runtime asset directory.
- The managed lifecycle soak test still fails during its stop iteration, even
  though it starts the updated Higgs service and permits a successful status
  query. This remains a separate lifecycle-test defect.

Remaining risks/follow-up:

- The compatibility model class plus official Boson AI weights are proven for
  direct zero-shot synthesis; reference-audio synthesis through the Rust
  provider still requires the Step 27B timeout repair.
- The RTX 4070 Laptop GPU has 8 GB VRAM and had less than 1 GB free during
  verification, so automatic CPU offload may be slow. The live Higgs smoke
  must confirm that automatic placement is sufficient.
- After the official assets were installed, direct zero-shot synthesis
  completed successfully, but the Rust selected-provider request with
  reference audio exceeded the existing 90-second Higgs HTTP timeout while the
  service remained in synthesis. Step 27B must provide a bounded
  provider-specific cold-start allowance.
- Step 27 remains blocked until the Higgs selected-provider smoke and remaining
  live UI matrix pass.

Commit:

- `step-27a-repair-higgs-official-model-source`
- `step-27a-bind-official-higgs-weights`

### Result Record 27B: Higgs Cold-Start Voice-Cloning Timeout

Changed:

- Added a provider-specific bounded `300`-second Higgs Audio request timeout.
- Kept GPT-SoVITS and other provider timeout behavior unchanged.

Verified:

- Direct zero-shot Higgs synthesis completed before the timeout repair.
- Rust selected-provider Higgs synthesis with Elaina's Neutral reference audio
  completed in approximately 128 seconds with `fallback_used=false`; evidence:
  `Data/Runtime/release_evidence/tts_provider_smoke_20260606_184053.json`.
- The live service reported `model_loaded=true`, `device_map=auto`, no missing
  local assets, and no last error after the selected-provider request.
- `cargo test -p elaina-core`: 356 passed, 1 unrelated coding-agent worktree
  test failed once, and 7 were ignored.
- The unrelated failed worktree test passed immediately when rerun alone.
- `cargo check --workspace`
- `npm run check:tts-regression` from `elaina-rs\Web`
- `git diff --check`
- `node elaina-rs\scripts\check-planning-record.mjs`

Real-run result:

- Higgs now passes both direct zero-shot synthesis and the actual Rust
  selected-provider reference-audio path without fallback.
- The local 8 GB GPU reached approximately 7.8 GB used during synthesis, so the
  automatic placement path is necessary on this machine.

Problems encountered:

- `cargo fmt --all -- --check` reports extensive pre-existing formatting
  differences across unrelated files. No repo-wide formatting rewrite was
  performed.
- Running `npm run check:tts-regression` from `elaina-rs` failed because the
  package is under `elaina-rs\Web`; rerunning from the correct directory passed.

Remaining risks/follow-up:

- Higgs cold-start reference-audio synthesis takes roughly two minutes on this
  machine. The UI must continue showing an active synthesis state and permit
  interruption during that interval.
- Step 27 remains blocked only on the remaining live UI mode/interruption
  matrix and the resulting release/Startup synchronization.

Commit:

- `step-27b-allow-higgs-cold-start-synthesis`

### Result Record 27C: Main WebView2 Profile Isolation

Changed:

- Added a Windows startup guard before `tauri::Builder` initialization.
- When no explicit `WEBVIEW2_USER_DATA_FOLDER` is supplied, the desktop app now
  creates and uses the Elaina-owned profile at
  `Data/Runtime/WebView2/main`.
- Removed the ineffective `tauri.conf.json` `dataDirectory` experiment.

Verified:

- A control launch with an externally supplied isolated WebView2 folder created
  the main window successfully, proving the resource-in-use failure was profile
  related.
- `cargo check --workspace`
- `cargo build -p elaina-tauri`
- Real launch of the current debug executable with no externally supplied
  WebView2 environment override:
  - process sustained for 25 seconds,
  - main window title was `Elaina - イレイナ (Rust)`,
  - log reported
    `Using isolated WebView2 user data folder "E:\Elaina\Data\Runtime\WebView2\main"`,
  - no `failed to create webview` or `HRESULT(0x800700AA)` error.
- `cargo test -p elaina-tauri`: 1 passed.
- `npm run build` from `elaina-rs\Web`
- `git diff --check`
- `node elaina-rs\scripts\check-planning-record.mjs`

Real-run result:

- The current debug desktop app can create its main WebView reliably without
  manual environment setup.
- The remaining live UI TTS mode/interruption matrix can now be performed.

Problems encountered:

- A main-window `dataDirectory` entry in `tauri.conf.json` did not resolve the
  Windows WebView2 resource-in-use error on this machine.
- Stopping identifiable old WebView2 processes also did not resolve the error;
  deterministic pre-builder environment isolation was required.

Remaining risks/follow-up:

- Perform the remaining live UI mode/interruption matrix before release build
  and Startup synchronization.
- The stable profile directory preserves future WebView state; any future
  profile migration must avoid deleting user state without an explicit
  migration path.

Commit:

- `step-27c-isolate-main-webview-profile`

### Result Record 27D: Preserve Strict Identity For Standalone Speech

Changed:

- Kept dialogue playback strict by requiring both the active speech ID and
  active turn ID to match the event.
- Permitted standalone playback only when the speech ID matches and both the
  event and active playback state have no turn ID.
- Extended the frontend speech lifecycle regression check with an accepted
  standalone case and a rejected stale standalone speech case.

Verified:

- `npm run check:speech-lifecycle` from `elaina-rs\Web`
- `npm run check:tts-regression` from `elaina-rs\Web`
- `npm run build` from `elaina-rs\Web`
- `git diff --check`

Real-run result:

- A post-Step-27C real desktop screenshot exposed a matching standalone WAV
  being logged as stale because the old identity gate required every speech
  event to have an active turn ID.
- The repaired identity behavior is covered by the frontend regression check.
- A later Step 27E desktop launch completed its standalone Style-Bert startup
  synthesis without a visible failure, but the frontend DevTools console was
  not exposed during that replay, so the console-level stale-identity
  assertion was not directly observed and this exact live finding remains
  open.

Problems encountered:

- The standalone speech event is generated by runtime behavior and may not
  recur automatically during a short launch. If it does not recur, the
  automated identity proof remains valid, but the live replay remains
  explicitly unverified.

Remaining risks/follow-up:

- Rebuild the current debug executable so it embeds the updated frontend.
- Relaunch the real desktop app and inspect the console for the standalone WAV
  identity path.
- Keep Step 27 blocked on the remaining interactive instant, voice-sync,
  polite-stop, replacement, and direct-interruption live UI matrix.

Commit:

- `step-27d-preserve-standalone-speech-identity`

### Result Record 27E: Recover A Stale Style-Bert PyOpenJTalk Worker

Changed:

- Added one bounded reconnect-and-retry path around PyOpenJTalk worker
  dispatch.
- On a closed, aborted, reset, or timed-out worker socket, the Style-Bert
  process now closes and clears the stale global client, reconnects to or
  restarts the worker, and retries the same PyOpenJTalk operation once.
- Kept the retry scoped to worker transport failures. Model inference errors,
  malformed requests, and second-attempt failures still propagate without
  fallback.
- Committed the patched worker module in the nested Style-Bert-VITS2 engine
  repository so the runtime repair is reproducible. The outer workspace
  intentionally ignores the complete `Voice/` runtime tree.

Verified:

- Compiled the patched worker module with the Style-Bert venv Python.
- Ran a deterministic mocked stale-connection dispatch check; the first client
  raised `ConnectionClosedException`, one reinitialization occurred, and the
  retry succeeded.
- Started the patched Style-Bert service and completed a direct Japanese
  synthesis with HTTP 200 and a valid `363564`-byte WAV.
- Terminated the confirmed PyOpenJTalk worker listening on port `7861`.
- Sent a second direct Japanese synthesis through the still-running FastAPI
  process. The log recorded one reconnect warning, a new worker started, and
  the request returned HTTP 200 with a valid `312364`-byte WAV.
- Rust selected-provider Style-Bert synthesis passed with
  `fallback_used=false`; evidence:
  `Data/Runtime/release_evidence/tts_provider_smoke_20260606_200410.json`.
- A real debug desktop launch issued two startup Style-Bert chunks after the
  recovery test. Both generated and returned successfully without HTTP 500 or
  a visible TTS failure; screenshot:
  `Data/Runtime/elaina-ui-step27e-after-45s.png`.

Real-run result:

- Style-Bert no longer becomes permanently unusable when its PyOpenJTalk
  worker connection dies while the FastAPI process and port `5000` remain
  online.
- The repair preserves the selected provider and completes the actual desktop
  startup speech path after worker recovery.

Problems encountered:

- The Style-Bert venv launcher creates child Python processes whose executable
  path resolves to the GPT-SoVITS Conda environment. Process identity was
  confirmed by command line and parent relationship before any test process
  was stopped.
- `Voice/Engines/Style-Bert-VITS2` is an independent nested Git repository
  containing pre-existing user changes, including other edits in the same
  worker module. Only the Step 27E reconnect hunks were staged in that nested
  repository; all pre-existing changes remain unstaged.
- Port-only health still cannot distinguish a currently stale worker before
  the next request. The bounded request-time reconnect now repairs that state
  when it is encountered.

Remaining risks/follow-up:

- The frontend DevTools console was not visible during the post-fix desktop
  replay, so Step 27D's exact live console assertion remains unobserved even
  though automated identity checks pass and no visible TTS failure occurred.
- Keep Step 27 blocked on the remaining interactive instant, voice-sync,
  polite-stop, replacement, and direct-interruption live UI matrix.

Commit:

- Nested Style-Bert-VITS2 repository:
  `step-27e-recover-style-bert-worker`
- Outer Elaina workspace:
  `step-27e-record-style-bert-worker-recovery`

### Step 36: Reopen Provider Switching, Weight Discovery, And Voice-Synced Bubble Acceptance

Status:

- Implementation complete; automated verification passed; three-engine desktop
  acceptance remains blocked.
- This step reopens the affected parts of Step 27G because current user
  observation contradicts the earlier live acceptance result.
- The current Startup executable and the current release executable have the
  same SHA-256 hash, so this is not attributed to a stale Startup binary.
- Current desktop UI reproduction is blocked because the Computer Use helper
  exits during Windows sandbox setup with `spawn setup refresh`. Automated
  checks and historical runtime evidence remain available, but they do not
  replace the required final three-engine desktop matrix.

Problem statement:

1. Switching from `Style-Bert-VITS2-JPEXTRA` to either GPT-SoVITS provider can
   produce no audible speech.
2. The model/weight selectors for all three providers expose only or mostly
   `default`, even though local weight files exist.
3. A completed reply can appear in full, disappear, and then be rebuilt in
   voice-synchronized segments.
4. During segmented playback, the visible text can trail the spoken audio.

Confirmed diagnosis:

- The backend model scan publishes dynamic model lists under canonical
  lowercase provider IDs:
  `style-bert-vits2-jpextra`, `gpt-sovits-v2proplus`, and `gpt-sovits-v4`.
- The frontend merge reads the fetched map with display provider names such as
  `GPT-SoVITS-V2ProPlus`. The keys therefore do not match, and the UI falls
  back to the static presets in `TTS_MODEL_PRESETS`.
- The static GPT-SoVITS presets contain only `default`, so provider switching
  selects `default` instead of an explicit `GPT.ckpt|SoVITS.pth` pair.
- The backend accepts the non-empty string `default`, but weight activation is
  skipped when the identity does not contain `|`. Synthesis then depends on
  the server's boot-time state rather than the selection shown in the UI.
- Service readiness currently proves that a port is online, not that the
  selected model pair is loaded and ready to synthesize.
- The bubble has multiple independent writers: streamed tokens, parsed reply
  replacement, stream completion, playback start, playback progress, playback
  completion, and failure cleanup. The display mode is also read through a
  mutable options reference instead of being frozen for the turn.
- Playback completion always schedules bubble hide after 1500 ms, which can
  make a just-completed sentence disappear too quickly.
- Voice-sync pacing maps audio time to the character count of the displayed
  text and reveals a whole segment only after its midpoint is reached. Because
  displayed text and spoken text can be different languages, this mapping
  cannot reliably align with speech and structurally permits visible text to
  lag.
- Existing lifecycle checks validate helper functions and selected Rust
  behavior, but do not exercise provider-key normalization, real weight
  discovery, the complete bubble state sequence, or cross-language pacing.

Implementation phase A - canonical provider and model discovery:

- Define one shared normalization boundary for provider identities returned by
  runtime scan, persisted settings, and UI display names.
- Merge fetched models by canonical provider ID rather than directly indexing
  with the display label.
- Preserve actual discovered model identities and stable display labels.
- Keep `default` only where it represents an intentionally supported backend
  mode; it must not hide discovered weight files or become the only selectable
  GPT-SoVITS entry.
- Add deterministic tests proving that all three providers receive their
  discovered model options.

Verification and commit checkpoint:

- Run the focused model-settings tests.
- Run the TTS regression matrix.
- Update this record with the exact discovered option counts and failures.
- Commit as `step-36a-normalize-tts-model-discovery` before phase B.

Implementation phase B - explicit GPT weight selection and readiness:

- Make a GPT-SoVITS provider switch restore the last valid selection for that
  provider or select a verified explicit GPT/SoVITS pair. Do not silently
  replace it with the ambiguous string `default`.
- Persist the selected pair independently for V2ProPlus and V4 so switching
  providers does not overwrite the other provider's choice.
- Reject or explicitly resolve ambiguous GPT-SoVITS model identities before
  synthesis. The UI, runtime request, server-loaded weights, and evidence
  record must agree on the same pair.
- Extend readiness from port-only availability to selected-model readiness.
  A request must not be released merely because the HTTP port opened.
- Preserve the no-fallback contract: a failed selected provider must report its
  own failure instead of producing speech from another provider.

Verification and commit checkpoint:

- Test explicit selection, persistence, reload, and provider round trips for
  V2ProPlus and V4.
- Test model-load success, model-load failure, timeout, and cancellation.
- Verify request evidence contains the selected provider and explicit model
  identity with `fallback_used=false`.
- Update this record and commit as
  `step-36b-enforce-explicit-gpt-weights` before phase C.

Implementation phase C - single-owner bubble state machine:

- Replace the overlapping bubble mutations with an explicit per-turn state
  machine. Minimum phases:
  `streaming`, `waiting_for_audio`, `revealing`, `completed_hold`, `hidden`,
  and `failed`.
- Freeze the turn identity, response display mode, display segments, and voice
  segments when the turn is finalized. A settings refresh during playback
  must not change the active turn's behavior.
- In `voice_sync`, do not expose the completed full reply while synthesis is
  pending. Parsed reply completion may finalize the payload but must not write
  directly to the visible bubble.
- In `instant`, show the full reply once and never shrink or replace it with a
  shorter playback prefix.
- Route playback start, progress, completion, cancellation, and failure through
  the state machine instead of writing bubble text independently.
- Replace the unconditional 1500 ms terminal hide with an explicit completed
  hold policy that accounts for text readability and never hides before audio
  completion.

Verification and commit checkpoint:

- Add transition tests that reject any full-text-to-prefix regression.
- Verify `voice_sync` remains hidden while streaming/synthesizing, reveals on
  playback start, grows monotonically, completes, holds, and then hides.
- Verify `instant` remains full throughout playback.
- Verify failure and cancellation reveal or retain a readable terminal state.
- Update this record and commit as
  `step-36c-unify-bubble-lifecycle` before phase D.

Implementation phase D - voice-aligned segment timing:

- Establish an ordered contract pairing each displayed segment with the voice
  segment that speaks it. Do not derive speech progress from the character
  count of a different-language display string.
- Prefer per-segment synthesis/playback completion or provider timing metadata.
  If the provider returns one WAV without timings, construct the timeline from
  the spoken-language segments and use a high-frequency playback clock rather
  than relying only on coarse `timeupdate` events.
- Reveal each display segment no later than the start of its corresponding
  spoken segment. It may lead the audio slightly, but it must not trail the
  words currently being spoken.
- Preserve monotonic reveal and force the full terminal text on confirmed
  playback completion.

Verification and commit checkpoint:

- Add deterministic bilingual tests where Chinese display text is paired with
  Japanese voice text of materially different lengths.
- Assert that the corresponding display segment is visible before or at audio
  segment start and that the terminal text is complete at playback end.
- Re-run lifecycle and TTS regression checks.
- Update this record and commit as
  `step-36d-align-bubble-to-voice-segments`.

Required three-engine desktop acceptance matrix:

- `Style-Bert-VITS2-JPEXTRA` / `style-bert-vits2-jpextra`
  - Select a discovered explicit model in the UI.
  - Save, reload settings, synthesize Japanese speech, and confirm audible
    output with no fallback.
  - Verify both `instant` and `voice_sync` bubble sequences.
- `GPT-SoVITS-V2ProPlus` / `gpt-sovits-v2proplus`
  - Select an explicit discovered `GPT.ckpt|SoVITS.pth` pair in the UI.
  - Save, reload, confirm the same pair is loaded, and synthesize audible
    speech with no fallback.
  - Verify voice-synced bilingual segment timing.
- `GPT-SoVITS-V4` / `gpt-sovits-v4`
  - Select an explicit discovered `GPT.ckpt|SoVITS.pth` pair in the UI.
  - Save, reload, confirm the same pair is loaded, and synthesize audible
    speech with no fallback.
  - Verify voice-synced bilingual segment timing.

For every matrix row, capture:

- UI-selected provider and weight identity.
- Persisted and reloaded identity.
- Service/model readiness result.
- Runtime request provider and model identity.
- Audible output result and provider evidence with `fallback_used=false`.
- Ordered timestamps for bubble visibility, playback start, each segment
  reveal, playback completion, completed hold, and hide.
- Screenshot or recording evidence for the final visible sequence.

Final verification:

- `npm run check:speech-lifecycle`
- `npm run check:tts-regression`
- `npm run build`
- Focused Rust TTS tests
- `cargo check --workspace`
- `cargo tauri build`
- Replace and hash-verify the Startup executable when implementation changes
  the desktop bundle.
- Re-run the complete three-engine matrix through Computer Use. If Computer
  Use remains unavailable, record `Blocked`; do not convert automated checks
  or historical smoke evidence into a real-run pass.

Current analysis evidence:

- `npm run check:speech-lifecycle`: passed before implementation.
- `npm run check:tts-regression`: passed before implementation.
- Historical provider smoke evidence confirms that all three engines can
  synthesize successfully when explicit valid models are used.
- Current TTS service ports were offline during analysis, so no new live
  synthesis result is claimed.
- Computer Use desktop verification: blocked by helper startup failure
  `windows sandbox failed: spawn setup refresh`.

Remaining risks:

- Provider servers may expose different readiness semantics; the readiness
  contract must not assume that an open port means weights are loaded.
- A single-WAV provider without segment timestamps may require an approximate
  voice timeline. Such approximation must be tested against the no-text-lag
  acceptance rule.
- Existing active planning history contains earlier acceptance evidence. Keep
  that evidence, but do not close this reopened step until the current
  three-engine desktop matrix passes.

Commit:

- Pending.

### Step 37: Harden Style-Bert WebUI Local Startup Self-Check

Status:

- Planned for implementation and live verification.

Scope:

- Prevent inherited proxy environment variables from routing Style-Bert's
  Gradio localhost startup self-check through an external or local proxy.
- Preserve the existing WebUI host, port, offline Hugging Face behavior,
  model configuration, and auto-launch behavior.

Affected surfaces:

- `Voice/Engines/Style-Bert-VITS2/app.py`
- Repository-local Style-Bert WebUI and API launcher batch files under
  `Startup/WebUI/`
- This planning and result record

Path/OS compatibility check:

- The Python entry point must preserve existing `NO_PROXY` and `no_proxy`
  entries and add `127.0.0.1`, `localhost`, and `::1` without hard-coded
  workspace paths.
- The repository-local Windows launchers may set the same process-local proxy
  bypass before starting their Python child process.
- No Tauri build or repository Startup executable synchronization is required
  because this change affects the independent Python service and its launchers.

Implementation steps:

1. Add a small pre-import environment guard to the WebUI Python entry point
   that merges localhost identities into both standard no-proxy variables.
2. Add the same localhost proxy bypass to the repository-local WebUI and API
   launcher environments.
3. Leave Gradio theme warnings and offline model behavior unchanged because
   they were observed to be non-fatal.

Verification:

- Prove with the Style-Bert venv's `httpx` that an inherited proxy can turn a
  localhost request into HTTP 503 and that the bypass restores HTTP 200.
- Compile the modified Python entry point.
- Run `git diff --check` for the touched tracked files.
- Launch the WebUI while deliberately supplying a proxy that returns HTTP 503;
  verify the WebUI remains alive and
  `/gradio_api/startup-events` returns HTTP 200.
- Stop the verified test processes and confirm ports `7860` and `7861` are
  released.

Real-run plan:

- Launch the real Style-Bert WebUI entry point with the current model/runtime
  configuration and an intentionally hostile inherited proxy environment.
- Poll the root page and startup-events endpoint, then verify the process stays
  alive beyond startup.

Startup sync plan:

- Not applicable. No Tauri executable is changed.

Rollback/follow-up risks:

- The repair prevents proxy interception of localhost traffic but does not
  suppress non-fatal Gradio 6 theme deprecation or offline-theme warnings.
- A future failure that still returns 503 after the bypass must be diagnosed
  as a separate server-side startup route failure rather than attributed to
  proxy inheritance.

### Result Record 37: Harden Style-Bert WebUI Local Startup Self-Check

Changed:

- Added a startup guard to the tracked Style-Bert WebUI Python entry point that
  preserves existing no-proxy entries and adds `127.0.0.1`, `localhost`, and
  `::1` before Gradio is imported.
- Added the same process-local proxy bypass to the repository-local WebUI and
  API launcher batch files.
- Left ports, model selection, offline Hugging Face settings, Gradio theme,
  and browser auto-launch behavior unchanged.

Verified:

- Ran an isolated test with the Style-Bert venv's installed `httpx`:
  a deliberately inherited HTTP proxy changed a localhost startup-events
  request into HTTP 503, while the localhost no-proxy bypass restored HTTP 200.
- `venv/Scripts/python.exe -m py_compile app.py`: passed.
- Nested Style-Bert repository `git diff --check -- app.py`: passed with only
  the repository's existing CRLF conversion notice.
- Outer workspace `git diff --check` for this planning record: passed with only
  the repository's existing CRLF conversion notice.

Real-run result:

- Launched the real Style-Bert WebUI entry point with the current local
  runtime configuration while deliberately setting `HTTP_PROXY`,
  `HTTPS_PROXY`, and `ALL_PROXY` to an unreachable proxy and clearing inherited
  no-proxy variables before process start.
- The process remained alive beyond startup, the root page returned HTTP 200,
  and `/gradio_api/startup-events` returned HTTP 200.
- The test used `--no_autolaunch` only to avoid opening an acceptance browser
  window; Gradio's failing startup-events self-check runs before browser
  auto-launch and therefore followed the same repaired path.
- After the acceptance process was stopped, ports `7860` and `7861` had no
  remaining listeners.

Startup sync result:

- Not applicable. No Tauri executable changed.

Problems encountered:

- The original launch process's transient proxy environment was no longer
  present during diagnosis, so its exact source cannot be named after the
  fact. The failure mechanism was nevertheless reproduced exactly at the
  `httpx` localhost request boundary and eliminated in the real WebUI run.
- Gradio 6 continues to emit non-fatal warnings for theme arguments on
  `Blocks`, and offline mode continues to prevent loading the remote
  `NoCrypt/miku` theme. Both warnings were present during the successful run.
- `Startup/` and `Voice/` are intentionally ignored by the outer workspace.
  The launcher files were updated on disk, while the durable WebUI repair was
  committed in the nested Style-Bert repository.

Remaining risks/follow-up:

- If a future startup-events failure occurs after localhost proxy bypass is
  confirmed, capture the response body and server traceback because it will be
  a different server-side failure.
- The non-fatal Gradio 6 theme migration warnings can be cleaned up separately;
  they are not part of this startup repair.

Commit:

- Nested Style-Bert-VITS2 repository:
  `5d49096 fix-gradio-localhost-proxy-bypass`
- Outer Elaina workspace:
  `record-style-bert-webui-startup-503-repair`

### Step 38: Productize Per-Outfit Style-Bert Voice Detail Controls

Status:

- Planned for implementation and live verification.

Scope:

- Expose the useful Style-Bert inference controls as understandable per-outfit
  voice settings instead of presenting model-internal parameter names.
- Repair the existing outfit speed route so the intuitive product setting
  actually reaches Style-Bert's inverse duration control.
- Keep GPT-SoVITS behavior and settings unchanged.

Product terminology:

- `rhythm_variation` is displayed as `节奏灵动度`.
- `voice_variation` is displayed as `声线变化度`.
- `pause_variation` is displayed as `停顿变化度`.
- Existing `speed` remains displayed as `语速`; a higher product value means
  faster speech even though Style-Bert's underlying duration value is inverse.
- Model-internal names such as SDP ratio, noise, noise-W, and length must not
  appear in the ordinary Settings UI.

Affected surfaces:

- Per-outfit voice profile serialization, validation, and tests
- Settings command payload types and appearance editor
- TTS outfit resolution, cache identity, provider context, and Style-Bert HTTP
  request construction
- Focused TTS and frontend build gates

Path/OS compatibility check:

- No path behavior changes.
- The added fields are provider-specific semantic values stored in the existing
  portable per-outfit YAML profile.
- Existing profiles remain compatible through serde defaults.

Implementation steps:

1. Extend the per-outfit voice profile with bounded semantic Style-Bert detail
   controls and backward-compatible defaults.
2. Show those controls only when Style-Bert is the selected provider, with
   concise Chinese descriptions and no model-internal names.
3. Carry the values through the provider context and map them to the Style-Bert
   API at the final provider boundary.
4. Convert intuitive speed to Style-Bert duration using an inverse multiplier
   and include all effective detail controls in the audio cache identity.
5. Add focused tests for defaults, clamping, semantic resolution, and request
   parameter mapping.

Verification:

- Focused Rust outfit-profile and TTS provider tests
- `npm --prefix Web run build`
- `cargo check --workspace`
- `cargo test --workspace -- --test-threads=1`
- `git diff --check`

Real-run plan:

- Build debug and release artifacts.
- Open Settings for a selected outfit while Style-Bert is active and confirm
  the understandable controls are visible, editable, saved, and reloaded.
- Start Style-Bert API, synthesize with changed values, and confirm the request
  uses the mapped detail values and the corrected inverse speed value.
- Switch to GPT-SoVITS and confirm Style-Bert-only detail controls are hidden
  and do not affect its request path.

Startup sync plan:

- Synchronize debug and release Startup executables only after the native
  interaction matrix passes.

Rollback/follow-up risks:

- Extreme values can reduce voice quality even when they are technically
  valid; the UI uses conservative bounded ranges and explanatory copy.
- Assist text and null-model mixing remain intentionally outside the ordinary
  product UI because they are unstable, contextual, or require external model
  assets.

### Result Record 38: Productize Per-Outfit Style-Bert Voice Detail Controls

Changed:

- Added backward-compatible per-outfit semantic voice fields:
  `rhythm_variation`, `voice_variation`, and `pause_variation`.
- Added conservative defaults and backend clamps for all three controls.
- Added a Style-Bert-only `声音细节` section to the outfit editor with the
  understandable labels `节奏灵动度`, `声线变化度`, and `停顿变化度`.
- Kept the controls hidden when the selected provider is not Style-Bert.
- Carried the semantic values through the provider context and converted them
  to Style-Bert request parameters only at the provider HTTP boundary.
- Repaired outfit speed delivery for Style-Bert. The intuitive product speed
  multiplier now becomes the engine's inverse duration value instead of being
  sent under the unsupported `speed` query key.
- Included the effective Style-Bert detail controls in the audio cache identity
  so changed settings cannot incorrectly reuse an older WAV.
- Extended the TTS regression matrix to cover profile persistence, request
  mapping, safe defaults and clamps, required product labels, and absence of
  model-internal names in the ordinary Settings UI.

Verified:

- `cargo fmt --all -- --check`: passed.
- `npm --prefix Web run build`: passed, including TypeScript, protocol,
  window-shell, speech-lifecycle, release-gate, Linux compatibility,
  core-boundary, and Vite checks.
- `npm --prefix Web run check:tts-regression`: passed.
- Focused outfit-profile tests: 10 passed.
- Focused Style-Bert request-value tests: passed.
- `cargo check --workspace`: passed with existing warnings.
- `cargo test --workspace -- --test-threads=1`: passed:
  - `elaina-core`: 651 passed, 7 ignored.
  - `elaina-tauri`: 2 passed.
- Debug and release builds completed successfully.
- `git diff --check`: passed with only existing CRLF conversion notices.

Real-run result:

- Started the real local Style-Bert API and ran the selected-provider smoke
  path using the current Style-Bert model and current private-outfit profile.
- Synthesis completed successfully with `fallback_used=false`; evidence:
  `Data/Runtime/release_evidence/tts_provider_smoke_20260613_125907.json`.
- The Style-Bert server log confirmed the current private-outfit speed `0.95`
  was delivered as inverse duration `length=1.0526`, not the unsupported
  `speed` key.
- The same real request contained the mapped defaults
  `sdp_ratio=0.20`, `noise=0.60`, and `noisew=0.80`.
- The Style-Bert API and PyOpenJTalk worker were stopped after acceptance and
  after the final desktop launch checks; ports `5000` and `7861` had no
  remaining listeners.
- The rebuilt debug and release desktop executables each remained alive beyond
  a 20-second startup check and were then stopped.
- Native Settings interaction acceptance is blocked. The required Computer Use
  connection failed before app discovery with:
  `Package subpath ... computer_use_client_base.js is not defined by exports`.
  The Style-Bert control visibility, save/reload interaction, and GPT-SoVITS
  hidden-state matrix are therefore not claimed as manually click-tested.

Startup sync result:

- Not synchronized. The corrected debug and release artifacts were built, but
  Startup remains unchanged until native Settings interaction acceptance can
  verify the visible controls, persistence, and provider-specific visibility.

Problems encountered:

- The first live smoke attempt invoked Cargo from the repository outer root and
  stopped because no `Cargo.toml` exists there. All service processes were
  cleaned up before retrying from the Rust workspace.
- A second Japanese smoke attempt exposed an existing smoke-tool behavior: its
  appended ASCII timestamp can make a short Japanese sentence fail mixed-
  language preflight. A sufficiently long Japanese acceptance sentence passed
  without changing that unrelated tool.
- Existing Rust warnings and Windows incremental-cache hard-link warnings
  remain unchanged.

Remaining risks/follow-up:

- Complete the native Settings matrix when Computer Use is available:
  confirm the three product labels, edit/save/reload an outfit, switch to
  GPT-SoVITS, and confirm Style-Bert-only details disappear.
- Synchronize debug and release Startup executables only after that native
  matrix passes.
- Consider making the Japanese provider smoke cache-buster language-aware in a
  separate repair so short Japanese smoke sentences are not rejected.

Commit:

- `feat(tts): productize Style-Bert voice details`

### Result Record 36: Repair Provider Switching, Weight Discovery, And Voice-Synced Bubble Timing

Changed:

- Normalized frontend model discovery across display provider names and the
  backend canonical IDs:
  `style-bert-vits2-jpextra`, `gpt-sovits-v2proplus`, and `gpt-sovits-v4`.
- Removed GPT-SoVITS `default` from the static preferred presets and from
  successful backend scan results. When real GPT and SoVITS files exist, the
  first selectable model is now an explicit weight pair.
- Added automatic migration from an existing GPT-SoVITS `default` route to the
  first discovered explicit pair when local model discovery completes.
- Updated both settings-window and control-bar provider switching to choose
  discovered explicit weights instead of silently selecting `default`.
- Updated the two GPT-SoVITS weight selectors so selecting either side while
  the other side is unset automatically completes a valid explicit pair.
- Made the backend reject an ambiguous GPT-SoVITS `default` identity before
  synthesis instead of silently relying on boot-time server state.
- Set the current runtime route to
  `Elaina_v2ProPlus-e9.ckpt | Elaina_v2ProPlus_e9_s1377.pth`.
- Made `voice_sync` the fallback response display mode and set the current
  runtime configuration to `voice_sync`.
- Froze interaction language, provider, voice language, voice-enabled state,
  and response display mode at dialogue-turn start so a settings refresh
  cannot change an active turn from instant/full display into segmented
  reveal.
- Replaced display-character midpoint pacing with monotonic sentence-segment
  pacing. The next estimated segment is revealed just under half a segment
  early so visible text leads rather than trails audible speech.
- Moved playback progress callbacks from coarse HTML audio `timeupdate` events
  to the existing animation-frame playback loop.
- Removed the unconditional 1500 ms hide after turn-linked playback. Completed
  dialogue bubbles now retain the readability-duration hide scheduled by the
  dialogue stream.
- Added deterministic lifecycle assertions for canonical three-engine model
  lookup, explicit GPT preference, sentence segmentation, and lead reveal
  timing.
- Added the ambiguous GPT `default` rejection test to the TTS regression
  matrix.

Verified:

- `npm run build`: passed, including protocol, window-shell, speech-lifecycle,
  release-gate, Linux compatibility, core-boundary, TypeScript, and Vite
  checks.
- `npm run check:tts-regression`: passed, including the new ambiguous GPT
  `default` rejection test.
- `cargo check --workspace`: passed.
- `cargo tauri build`: passed and produced MSI and NSIS bundles.
- Focused Rust test
  `ambiguous_gpt_sovits_default_is_rejected_before_dispatch`: passed.
- `git diff --check` for the changed implementation and runtime configuration
  surfaces: passed; only expected CRLF notices were emitted.
- Confirmed local explicit GPT and SoVITS weight files exist for both
  V2ProPlus and V4.
- Replaced the Startup executable with the final release build.
- Final release and Startup SHA-256 hashes match:
  `372CAE3E7DEC711F0030F8F60887917846B4D3814890E488984955A57EA81DB0`.

Real-run result:

- Computer Use was attempted twice after the final implementation path was
  ready. Both attempts failed before app discovery with
  `windows sandbox failed: spawn setup refresh`.
- Per the Computer Use workflow, desktop input stopped after the repeated
  helper failure. The three-engine UI selection, audible output, and bubble
  timing matrix is therefore `Blocked`, not passed.
- Ports `5000`, `9880`, and `9881` were all offline during final verification.
  No new provider smoke result or audible-output claim is recorded.

Problems encountered:

- The repository-wide `cargo fmt --all -- --check` currently reports a large
  pre-existing formatting delta across unrelated Rust files. No broad
  formatting rewrite was applied.
- Rust builds continue to emit pre-existing dead-code/unused-import warnings
  and Windows incremental-cache hard-link warnings.
- Computer Use remains unavailable because its Windows sandbox helper cannot
  complete setup refresh.

Remaining risks/follow-up:

- The new reveal timing is a conservative segment-level estimate because the
  providers do not return word or sentence timestamps. It intentionally leads
  speech, but exact bilingual alignment still requires provider timing metadata
  or per-segment audio units.
- Re-run the required desktop matrix for
  `Style-Bert-VITS2-JPEXTRA`, `GPT-SoVITS-V2ProPlus`, and `GPT-SoVITS-V4`
  when Computer Use is available and the three services can be started.
- Do not close Step 36 until that matrix confirms selectable weights, persisted
  explicit identities, audible output, no fallback, no full-text flash, and
  text that does not trail the corresponding spoken segment.

Startup sync:

- Complete. Final release and Startup hashes match.

Commit:

- Pending.

### Step 39: Incremental Segment Synthesis, Language Auto-Detect, Fallback Notices, And Drop GPT-SoVITS V4

Goal: land the working-tree TTS changes as a governed, atomic commit and record
the reduced engine matrix.

Scope:

- Backend emits per-segment incremental synthesis events so text reveal and
  audio can start on the first segment instead of waiting for the whole turn.
- Preflight gains text-language detection so a configured language that does not
  match the actual text (e.g. a Japanese opening under a `zh` config) retries
  under the detected language instead of failing.
- The companion event bridge plays incremental segments sequentially through the
  existing `audio.playWav()` queue and surfaces cross-engine fallback notices.
- Settings clears terminal activation phases after 30s and warns when the
  non-configured engine is unexpectedly the only one online.
- GPT-SoVITS V4 is removed from the Python provider path, launch script,
  model checker, and high-availability fallback. `GPT-SoVITS-V2ProPlus` and
  `Style-Bert-VITS2-JPEXTRA` remain the supported product engines.

### Result Record 39: Incremental Segment Synthesis, Language Auto-Detect, Fallback Notices, And Drop GPT-SoVITS V4

Changed:

- `crates/core/src/service/speech/tts_preflight.rs`: added
  `detect_text_language`, returning `ja`/`zh`/`en` from kana, Han, and Latin
  script counts with a `ja` default.
- `crates/core/src/service/speech/tts.rs`: on a preflight language-mismatch
  rejection, detect the real text language and retry once under the detected,
  provider-supported language before returning the original error.
- `Web/src/Service/objectRuntimeState.ts`: parse new `tts_incremental_started`,
  `tts_segment_synthesized`, and `tts_incremental_committed` speech events into
  runtime effects.
- `Web/src/Service/useCompanionEventBridge.ts`: sequential incremental segment
  playback keyed on operation id, first-segment reveal, finalize-on-last-segment
  completion, and a `tts_fallback:<from>-><to>:<lang>` cross-engine notice.
- `Web/src/Service/settings/ttsServiceSettings.ts`: auto-clear terminal
  activation phases after 30s and warn when only the non-configured engine is
  online so an implicit fallback is not silent.
- `Tool/character/Service/speech/tts.py`,
  `Tool/launch/start_gpt_sovits_server.ps1`,
  `Tool/maintenance/check_gpt_sovits_models.py`: removed the GPT-SoVITS V4
  provider branch, V4 server URL, V4 HA fallback, V4 model set, and V4 CLI
  option.
- `start_elaina.bat`: stop pre-launching a TTS engine; the Rust supervisor now
  starts the configured provider on demand.

Verified:

- Static review only in this session's Linux sandbox: the Rust change is
  type-consistent (`detect_text_language` defined and referenced once;
  `ScriptProfile` exposes `han`/`kana`/`latin_letters`); the new frontend events
  are produced in `objectRuntimeState.ts` and consumed in the event bridge; no
  stubs, TODOs, or dangling references were introduced.
- A full `cargo`/`npm` gate was not run here because the Windows checkout cannot
  be built for the Linux target over the session mount. The mandatory desktop
  gate (`npm run build`, `cargo check --workspace`, `cargo test --workspace`,
  debug/release builds) must be re-run on the Windows host before release.

Real-run result:

- Not run in this session (no local TTS services or GUI). The incremental
  reveal timing remains the conservative segment-level estimate noted in the
  Step 36 result record.

Startup sync:

- Not synchronized. No rebuilt artifact was produced in this session; Startup
  remains unchanged until the desktop gate is re-run on the Windows host.

Acceptance-matrix impact:

- The supported engine matrix drops from three to two. The
  `Style-Bert-VITS2-JPEXTRA` and `GPT-SoVITS-V2ProPlus` desktop matrix stays
  required; the `GPT-SoVITS-V4` column in Step 36's follow-up is retired.

Problems encountered:

- The working tree also carried a repository-wide CRLF conversion across ~66
  otherwise-unchanged files. Only the nine substantively changed files were
  normalized back to LF and staged; the CRLF-only churn was intentionally left
  out of this commit. Repository line-ending normalization, if wanted, is a
  separate `.gitattributes` change.

Remaining risks/follow-up:

- Re-run the desktop gate on Windows and record real provider smoke evidence for
  the two remaining engines before closing this step.

Commit:

- `feat(tts): incremental segment synthesis, language auto-detect, and fallback notices; drop GPT-SoVITS V4`

### Step 40: Media Provider Recovery, Vision Route Repair, SpeechAPI Removal, And Settings Viewport

Status: Complete.

Goal:

- Restore visual analysis by routing image requests to a model snapshot that actually supports visual input and by preserving a sanitized provider error body on HTTP failures.
- Make the selected local TTS provider recover promptly when its first supervised process exits during startup instead of waiting for a doomed 30-second prewarm loop.
- Remove the obsolete `SpeechAPI` provider name, environment fallback, aliases, defaults, and deployment configuration without a legacy compatibility path.
- Give the dedicated Settings surface a workspace-sized viewport while leaving the desktop companion window size unchanged.

Scope:

- Rust OpenAI-compatible provider error handling, vision route validation/tests, TTS prewarm/supervisor recovery, active config defaults, and SpeechAPI removal.
- Web model presets/provider selection and the managed Settings window descriptor.
- Current `Config/setting.yaml`, Startup configuration copies, and active Tool scripts that still read `SPEECHAPI_*` environment variables.
- This step does not change character dialogue prompts, RP presentation, renderer behavior, or release packaging.

Implementation:

1. Use the supported Alibaba Cloud Model Studio visual model snapshot in the active/default vision route. Keep OpenAI-compatible `image_url` data URLs, but return HTTP status plus a bounded, credential-free provider error message instead of discarding the response body.
2. Add a strict vision-route preflight so a known text-only snapshot cannot be selected for visual analysis, and constrain the Settings model catalog to current visual-capable presets.
3. During TTS prewarm, observe the supervised process status. If an `OnFailure` process exits and still has restart budget, restart it with bounded backoff inside the existing readiness deadline; fail immediately with the recorded process error after the budget is exhausted. Do not kill or adopt unrelated Python processes.
4. Remove Style-Bert's flaky detached `pyopenjtalk` worker process from the supervised product path by selecting its supported in-process mode. Keep the user dictionary and synthesis path intact, and verify a real Japanese request succeeds without opening the worker port.
5. Delete `SpeechAPI` aliases and fallbacks from Rust, Web, Tool scripts, embedded defaults, active config, and Startup config. `MultimodelAPI` becomes the single Alibaba multimodal/speech route name.
6. Expand the dedicated managed Settings window to `1120 x 780`, add matching minimum dimensions, retain resizing, and keep `companion.window_size` at `850 x 650`.
7. Add focused deterministic checks for provider HTTP errors, visual model validation, TTS failed-start recovery, absence of SpeechAPI, and managed-window dimensions.

Verification plan:

- Run focused Web checkers and `npm --prefix Web run build` once after all source changes are complete.
- Run focused Rust tests, then one final Debug `cargo build -p elaina-tauri`; do not build Release.
- Run a live vision request against the configured provider when network credentials are available, verifying the request succeeds or exposes the provider's actionable sanitized message.
- Run a managed Style-Bert startup/prewarm smoke and verify that a failed first child is restarted within the bounded deadline and that synthesis succeeds.
- Verify the Settings managed window descriptor and minimum size without changing the main companion viewport.
- Synchronize only `target/debug/elaina-tauri.exe` to `Startup/elaina-tauri-debug.exe` after the final Debug build and compare hashes.

Risks and boundaries:

- Provider model availability is time-sensitive; this step follows Alibaba Cloud Model Studio's current model lifecycle and visual-input documentation rather than inferring capability from a provider name.
- Provider error bodies may contain request details; diagnostics must be length-bounded and must never include authorization headers or configured API keys.
- Automatic recovery remains bounded by the supervisor restart budget to avoid an infinite crash loop.
- Startup configuration files can contain credential placeholders or local values; edits must be surgical and must not expose secrets in logs or the final report.

Startup sync:

- Complete for Debug only. `target/debug/elaina-tauri.exe` was copied to
  `Startup/elaina-tauri-debug.exe`; both files are 43,367,424 bytes and have
  SHA-256
  `152F923537DE3E403F338A7079B73A16E145BF950BB4E0290590F4599DABB2AB`.
- Release was not built and the Release Startup artifact was not changed.

Problems encountered:

- A first live visual check would have uploaded the user-provided desktop
  screenshot to the configured provider. The sandbox correctly rejected that
  privacy-sensitive request. A locally generated 32x32 red PNG was used
  instead, exercising the same data-URL request path without sending user or
  workspace content.
- Attempts to smoke the complete Tauri executable from the automation shell
  stalled before Tauri `setup`/Bootstrap (including with a disposable WebView2
  profile), so those attempts never reached the TTS supervisor and were not
  counted as TTS evidence. Exact-process cleanup removed the test processes,
  ports, temporary WebView profile, redirected logs, and Python bytecode.
- Direct Style-Bert startup isolated the flaky boundary to its detached
  `pyopenjtalk` worker. The supported in-process path started the HTTP service,
  compiled/loaded the same user dictionary, loaded the same Japanese BERT and
  Elaina model, and synthesized a real Japanese WAV without opening the worker
  port. The product manifest now selects that path; bounded supervisor recovery
  remains as defense in depth.

Remaining risks/follow-up:

- The next interactive Debug launch should confirm the full Tauri prewarm log
  on the user's desktop because the automation host could not progress through
  WebView creation. The service process itself and the restart decision logic
  were verified independently.
- Model availability remains provider-controlled. If Alibaba retires the June
  visual snapshot, the strict preflight and preserved sanitized response body
  will now expose an actionable error instead of the previous opaque 400.

Commit:

- `fix(media): recover tts startup and restore vision routing`

### Result Record 40: Media Provider Recovery, Vision Route Repair, SpeechAPI Removal, And Settings Viewport

Changed:

- Vision now defaults to `qwen3.7-max-2026-06-08`, rejects the known text-only
  May snapshot before dispatch, restricts visual/ASR model choices by
  capability, and preserves bounded provider response details with API-key
  redaction.
- Style-Bert now uses single-process `pyopenjtalk`, UTF-8/unbuffered service
  logging, and status-aware bounded prewarm recovery. A failed child is retried
  immediately while restart budget remains instead of consuming the whole
  readiness timeout.
- `SpeechAPI` was removed without aliases or environment fallbacks from active
  Rust/Web/Python code, embedded defaults, current config, both Startup config
  copies, examples, and active documentation. Alibaba ASR uses
  `MultimodelAPI` with `qwen3-asr-flash`.
- The Settings managed window is now `1120x780`, resizable, with a `960x680`
  minimum. The main companion viewport remains `850x650`.

Verified:

- `npm --prefix Web run check:media-routing`: passed.
- `npm --prefix Web run check:window-shell`: passed.
- `npm --prefix Web run build`: passed, including all repository Web checkers,
  TypeScript, and Vite. The existing large-chunk advisory remains non-fatal.
- Python syntax compilation passed for the five changed active Tool scripts;
  generated `__pycache__` directories were removed afterward.
- `cargo test -p elaina-core --lib`: 945 passed, 0 failed, 8 ignored before the
  final single-process regression was added.
- `cargo test -p elaina-core style_bert_uses_single_process_pyopenjtalk_startup
  --lib -- --nocapture`: 1 passed, 0 failed.
- `cargo build -p elaina-tauri`: passed in Debug. No Release command ran.
- Targeted `rustfmt --check` and `git diff --check`: passed; only Git's existing
  LF-to-CRLF working-copy notices were printed.
- Runtime/config scan found no `SpeechAPI` reference outside the deliberate
  negative checker. Current config and both Startup copies contain the June
  visual model and `qwen3-asr-flash`, with no old visual snapshot or
  `SpeechAPI` block.

Real-run result:

- A live request to the configured Alibaba endpoint with a locally generated
  red PNG returned HTTP 200 in 3.12 seconds from
  `qwen3.7-max-2026-06-08`; the model correctly answered that the image was
  red.
- The bundled Style-Bert virtual environment, product working directory, and
  product offline/UTF-8 environment opened port 5000 in about two seconds with
  no listener on worker port 7861. A real Japanese request loaded the Elaina
  JPEXTRA model and returned a 178,220-byte WAV; cold start plus first synthesis
  completed in 14 seconds.

### Step 41: Remove Pathological First-Request Voice Latency

Status: Complete for the first-request mitigation; anomalous GPU stall cause remains under observation.

Problem and evidence:

- On 2026-09-23 at 13:25 local time, the first startup-opening ONNX request
  logged 27.85 seconds inside `TTSModel.infer`. This is unacceptable for one
  short spoken segment. The same service later synthesized segments in
  0.64-1.06 seconds, and the prior isolated production benchmark measured
  0.6-1.5 seconds after separately loading the model.
- `OnnxVoice` loads the acoustic session lazily before calling upstream
  `TTSModel.infer`, so its 27.85-second log is genuinely inside inference,
  not model loading. A fresh same-text process measured 6.45 seconds to load
  BERT, 7.77 seconds to load acoustics, 1.61 seconds for first inference, and
  0.66 seconds for a repeat. The exceptional stall remains unproven. CUDA
  convolution warnings also occur during sub-second runs and do not prove a
  CPU fallback.

Scope and implementation approach:

1. Make the selected Elaina acoustic model and a real GPU inference ready
   before the supervised service opens its HTTP listener. This moves any
   exceptional first-inference delay before provider readiness, where it can
   be diagnosed and recovered instead of stalling the first spoken segment.
2. Enable boot-time voice prewarm for this 32-GiB/8-GiB local installation and
   keep its selected engine resident between conversations. Retain the global
   low-memory defaults and explicit low-memory release path. Capture separate
   model-load and inference durations in the service diagnostics.
3. Preserve the validated graph, GPU-only provider requirement, waveform,
   provider contract, single-model memory bound, and rollback modes. Add a
   focused regression check for the readiness invariant.

Verification plan:

- Run focused Python tests and a fresh-process HTTP comparison of first and
  repeated synthesis using the same opening text. Record model load, first
  request, repeat request, runtime profile, and relevant environment limits.
- Run the repository's required Debug build and a bounded hidden real-app
  startup smoke. Synchronize the verified Debug executable to Startup and
  compare SHA-256 if Rust or other app build inputs change.
- Update this record with measured results, remaining risks, Startup sync
  status, and the commit name.

Result:

- The ONNX HTTP listener now opens only after the default Elaina model is
  loaded and has produced one actual CUDA waveform. `/health` exposes separate
  acoustic-load, first-inference, and full-startup seconds. No graph, voice
  control, provider, or waveform conversion setting changed.
- This installation's ignored `Config/setting.yaml` now enables background
  `prewarm_tts` and sets `tts_idle_unload_minutes: 0`, so the model stays
  resident between conversations. Global defaults remain opt-in/10 minutes.
  Explicit low-memory release still stops the managed service.
- The HTTP smoke now asserts an active Elaina model at readiness and measures
  first and repeated requests for selectable text.

Verification:

- `test_latency.py`: 3 passed. Python syntax compilation and `git diff
  --check`: passed.
- Two isolated real CUDA HTTP runs passed with `pointwise-fp32` and no Torch
  import. The run using the exact anomalous opening fragment measured 5.41 s
  acoustic load, 1.049 s first internal inference, and 10.45 s full service
  startup. After readiness, the first HTTP synthesis took 0.672 s and the
  repeat took 0.609 s; both were valid 44.1-kHz WAVs.
- `cargo build -p elaina-tauri`: passed in Debug. A hidden launch of that
  executable loaded the installation prewarm setting. Its managed ONNX service
  reported 10.24 s acoustic load, 1.91 s first internal inference, and 18.19 s
  full service startup while the desktop booted. The startup-opening
  uncached segments then synthesized in 0.67 s and 1.19 s.

Problems and remaining risks:

- The historical 27.85-second `TTSModel.infer` interval could not be
  reproduced on the same text or profile, including a fresh process. The
  ONNX CUDA convolution fallback-mode warnings appeared on sub-second runs
  too, so they are not sufficient evidence of a CPU fallback or the 28-second
  cause. Concurrent GPU/OS pressure at the original time is possible but
  unproven. Startup timing is still workload-sensitive; readiness now exposes
  the separate phases to make a recurrence diagnosable.
- Keeping the provider resident uses roughly 1.1 GiB of working set and about
  4.4 GiB private committed memory in the measured service. This is an
  intentional speed-for-memory choice only for this 32-GiB/8-GiB installation.

Startup sync:

- Debug `target/debug/elaina-tauri.exe` was copied to
  `Startup/elaina-tauri-debug.exe`; both SHA-256 hashes are
  `24104A4FBE6F6F7BF9C2F07497691DBA740E4EB1FC7AD46C86F1554678D1050C`.
  Release was not built or changed.

Commit:

- `fix(tts): prewarm ONNX voice before serving requests`

### Step 42: Enforce Exclusive Engine Switching

Status: Complete.

Scope:

- A cross-provider activation must stop the previously listening voice engine
  and confirm its port is closed before starting or probing the new engine.
- A service listening outside this application's process supervisor must block
  the switch with an actionable error instead of leaving both engines active.
- Rollback must restart the old service only when it was online before the
  attempt and is actually offline after the failure. If a newly started target
  cannot be stopped and confirmed offline, rollback must not restart the old
  engine alongside it.

Affected surfaces:

- Core TTS activation transaction and its focused regression tests. No UI,
  command payload, or persisted configuration contract changes.

Path/OS compatibility check:

- Use the existing cross-platform supervisor and TCP listener check. Do not
  identify or terminate arbitrary external processes by OS-specific PID lookup.

Implementation steps:

1. Make the previous-service stop and closed-port check a prerequisite for
   starting the target engine. Fail fast when the old listener is not owned by
   the current supervisor.
2. Preserve the underlying failure in backend logs and use actual port state
   during rollback so a still-running old service is never duplicated. Confirm
   a newly started target's port closes before restoring the old service.
3. Add a focused test for an unmanaged live listener and a bounded listener
   closure test, then exercise a real managed Style-Bert to GPT-SoVITS switch.

Verification:

- Run focused Rust tests, `cargo check --workspace`, and a Debug Tauri build.
- Verify the real cross-engine activation with the provider smoke executable;
  preserve the user's configuration by backing it up and restoring it after
  the run. Confirm a non-audio listener blocks target startup.

Real-run plan:

- Use background-silent executable probes and inspect process/port state and
  structured logs. No foreground desktop automation is required.

Startup sync plan:

- Copy the verified Debug Tauri executable to the repository `Startup`
  directory and compare SHA-256 hashes. Leave the release executable alone.

Rollback/follow-up risks:

- Independently launched voice services cannot be safely killed by the app;
  users must close those services before switching. This is an explicit
  failure instead of starting a second engine alongside them.

Result:

- Cross-provider activation now rejects a target already listening alongside
  the old engine. If the previous listener is outside the current supervisor,
  activation fails with an actionable error. Otherwise the old process is
  stopped and its port must close before the target starts. A still-open old
  port aborts the switch rather than issuing a warning and proceeding.
- Rollback consults the old port's actual state and restarts the previously
  online service only if it is offline, avoiding duplicate old-engine starts.
  It also confirms a newly started target's port has closed before restoring
  the old service; a target still listening leaves rollback failed rather
  than running both engines.
  The original activation error is logged before rollback; no frontend phase
  or status wording changed.

Verified:

- `cargo test -p elaina-core service::speech::tts_activation::tests --lib`:
  3 passed, including an unmanaged TCP listener and a listener-closure gate.
- `cargo check --workspace`, `cargo build -p elaina-tauri`, and
  `cargo build -p elaina-core --bin tts_provider_smoke`: passed. The touched
  Rust file passed `rustfmt --check`; `git diff --check` passed.
- Windows final real-run: `tts_provider_smoke` prewarmed Style-Bert, then
  logged the 5000 port closed at 01:10:48.674960 UTC before starting
  GPT-SoVITS at 01:10:48.675090 UTC. The selected Elaina weight pair produced
  Chinese WAV audio with `fallback_used=false`; the command exited with code 0.
  The test service was stopped, both provider ports were offline, and the user's
  configuration SHA-256 was restored unchanged.

Real-run result:

- The exact copied Startup Debug executable launched hidden, completed
  bootstrap, and prewarmed Style-Bert. Its verified test PID and child process
  tree were stopped; ports 5000 and 9880 were offline afterward.

Startup sync result:

- Debug `target/debug/elaina-tauri.exe` was copied to
  `Startup/elaina-tauri-debug.exe`; both SHA-256 hashes are
  `2D22228C43127D633210108E5F358FC6DFE84A5383340B50685671BB58D062A1`.
  The release executable was unchanged.

Problems encountered:

- Workspace-wide `cargo fmt --all --check` reports pre-existing formatting in
  unrelated Rust files. Only the touched file was formatted and checked.
- The original screenshot's failed activation had no retained terminal error,
  so its unique historical trigger remains unproven.

Remaining risks/follow-up:

- A manually started old voice service cannot be safely terminated by this
  supervisor. The switch now stops with a clear error until that service is
  closed, preserving the one-engine-at-a-time invariant.
- The target-stop rollback gate was not triggered with a deliberately failing
  real GPU engine. The shared port-closure check was covered by a focused TCP
  test, and the normal cross-engine switch was verified end to end.

Commit: `fix(tts): require old engine shutdown before switch`.


### Step 43: Preserve Spoken Line Breaks And Exclude Display Decorations

Status: Complete (2026-09-26).

Scope:

- Preserve explicit line/paragraph boundaries inside spoken text as audible
  pauses instead of collapsing them into spaces. Keep short continuous speech
  together so normal model intonation is retained.
- Allow emoji and kaomoji in Chinese display fields while removing decorations
  from the dedicated speech field and the final shared TTS preflight.
- Verify that streamed beats really reach separate synthesis requests and that
  the existing playback queue honors each beat's pause.

Affected surfaces:

- Shared speech text sanitization, Companion/RP streamed beat normalization,
  dialogue output guidance, local provider text segmentation and focused tests.
- No persisted configuration or event schema changes.

Path/OS compatibility check:

- Pure Unicode/text changes remain platform-neutral. Verification paths derive
  from the checkout; no production path or OS behavior changes are planned.

Implementation steps:

1. Strengthen speech-only cleaning for emoji sequences, common kaomoji, nested
   annotations, and line endings without mutating display text. Store validated
   cleaned speech in streamed beats instead of discarding the validator result.
2. Preserve explicit line boundaries through local provider segmentation and
   ensure line-separated utterances have terminal punctuation and an explicit
   inter-line pause. Keep ordinary sentence punctuation and bounded splitting.
3. Clarify display decoration and spoken boundary guidance; add behavioral
   tests covering chunked model output, untouched bubbles, provider request
   text, ordered audio segments, and actual inserted PCM silence.

Verification:

- Focused Rust dialogue/preflight/provider tests; existing Web playback lifecycle
  behavioral checks; cargo check --workspace and a Windows Debug Tauri build.
- Review only task-owned diffs and preserve unrelated staged/unstaged work.

Real-run plan:

- Run executable local HTTP provider regression tests, capturing the exact
  text sent to a mock provider and validating generated WAV silence. Then run
  a bounded, background-silent real provider synthesis if available, without
  changing the user's selected provider or stopping pre-existing services.
- Measure request/output evidence; do not claim subjective audible quality
  without a separate listening pass.

Startup sync plan:

- Copy the verified Debug Tauri executable to repository Startup and compare
  SHA-256 hashes; leave release artifacts unchanged.

Rollback/follow-up risks:

- Explicit line boundaries increase provider request count. Continuous text
  retains the existing bounded prosody policy. Kaomoji recognition must avoid
  stripping ordinary letters, Japanese length marks, decimals or URLs.
- No semantic translation validator or new LLM rewrite retry is introduced;
  target-language rejection remains explicit.

Commit planned: fix(tts): preserve line pauses and sanitize spoken decorations


Result record for Step 43:

Changed:

- Shared speech cleaning now removes emoji sequences (including flags, keycaps,
  variation selectors, skin-tone/ZWJ components), common bracketed and bare
  kaomoji, and ASCII emoticons while preserving ordinary colon/equality tokens
  such as Map:Data and =Distance. Nested annotations are handled together;
  an unmatched opener no longer truncates all subsequent dialogue.
- Explicit CRLF/LF/Unicode line boundaries survive cleaning, and unpunctuated
  spoken lines receive terminal punctuation. Style-Bert preserves each explicit
  line as a separate synthesis segment with a 320 ms base inter-line silence
  (scaled by the existing outfit pause setting). GPT-SoVITS preserves line
  segmentation with its existing 180 ms join pause. Continuous short beats
  retain their previous model-context policy.
- Companion and RP parsers now store the validator's cleaned speech instead of
  discarding it. Display text remains unchanged; its language check ignores
  speech decorations so kana-shaped kaomoji do not reject Chinese bubbles.
- Output guidance explicitly allows display-only decorations, asks for complete
  spoken punctuation, and recommends natural pauses between independent beats.
- Updated acoustic cache namespaces prevent replay of WAVs made before line
  pauses were preserved; repaired the stale cache test fixture accordingly.

Verified:

- Windows: cargo test -p elaina-core --lib service::speech::tts_preflight:
  7 passed; service::dialogue: 45 passed; infra::providers::local_tts::tests:
  17 passed / 1 hardware smoke ignored; service::speech::tts::memory_tests:
  5 passed / 2 explicit fixtures ignored. Total: 74 focused tests passed.
- Local HTTP behavioral test verified two clean Japanese request texts,
  unchanged decorated Chinese display, ordered distinct PCM segments, exactly
  320 ms inserted silence, and no trailing silence replacing the outer beat pause.
- node Web/scripts/check-speech-playback-lifecycle.mjs and
  node Web/scripts/check-companion-speech-ownership.mjs passed, including
  real production queue execution with simulated timing and late segment arrival.
- cargo check --workspace and cargo build -p elaina-tauri passed in Debug.
- Task diff hygiene passed. Unrelated working-tree changes were preserved.

Real-run result:

- Started the existing supervised Style-Bert launcher hidden with a 240-second
  deadline after confirming its port was initially offline; no selected-provider
  settings were changed. Used the real ONNX CUDA RP model
  Elaina_RP_v3_200ep_b16/Elaina_RP_v3_200ep_b16_e200_s21400.
- The opt-in real_style_bert_line_pause_smoke passed: the decorated two-line
  input became two clean Japanese requests, returned a 44.1-kHz WAV in 935 ms,
  and contained an exact 320 ms zero-sample interval. No foreground playback
  or subjective listening was performed.
- The bounded launcher exited successfully and stopped its own supervised
  process tree after the deadline. The final sanitizer refinement was also
  verified with the final compiled test binary: 74 passed / 3 explicit fixtures
  ignored, followed by a second successful real-provider synthesis.
- Final evidence: Data/Runtime/tts-text-20260926/line-pauses-final.wav and
  line-pauses-final.json,
  provider-health.json, captured test/build logs, and Startup hash evidence.

Startup sync result:

- Copied the verified Debug executable to repository Startup/elaina-tauri-debug.exe.
  Source and destination SHA-256: d333cc72067a115960c3478012bf7609f0e769c7ca5c8d4d66de8ac9d5379268.
  Release artifacts were not changed.

Problems encountered:

- The initial broad core suite reported 335 passed / 12 failed / 16 ignored.
  Ten failures require an unset ELAINA_DATABASE_URL; one existing idle-greeting
  assertion expects obsolete wording. Those unrelated failures remain outside
  this repair. The remaining failure was the stale speech cache fixture, now
  updated and passing in the focused rerun.
- Fixed a tuple-destructuring error in the new RP test before acceptance.
  An initial Windows live-test launch attempt failed before execution; reran
  the stable compiled test executable through hidden Start-Process successfully.

Remaining risks/follow-up:

- Explicit lines create additional synthesis requests; the real two-line case
  took under one second once the service was ready. Model startup itself took
  about 51 seconds under the concurrent local build workload.
- Measured boundaries and filtering are verified; perceived cadence still needs
  listening. Unusual new kaomoji variants may need additional recognition cases.
- The existing language guard remains heuristic; this change does not introduce
  a semantic translation validator or a new LLM rewrite path.

Commit: fix(tts): preserve line pauses and sanitize spoken decorations

### Step 44: Let The Model Own Continuous Speech Timing

Status: Complete (2026-09-26). Supersedes Step 43's automatic line pauses.

Scope:

- Keep a continuous spoken beat together, including formatting line breaks,
  and let the model generate punctuation timing. Remove the application's
  punctuation-to-millisecond table and automatic inter-line PCM silence.
- Use the existing explicit beat pause only for an intentional rhetorical or
  paragraph transition. Continuous beats default to zero additional delay.
- Keep `pause_variation` compatible with stored outfits, mapping it only to
  the provider's duration noise (`noisew`), independent of explicit pauses.

Affected surfaces:

- Shared speech sanitization, Style-Bert request segmentation/concatenation,
  Companion/RP prompt guidance, acoustic cache identity, and focused tests.
- Preserve decoration filtering, display text, language validation, cancellation,
  and playback ownership. No event or persisted settings schema changes.

Path/OS compatibility check:

- Production changes are Unicode/text and audio operations using existing
  platform-neutral helpers. Verification paths derive from the checkout.
- Preserve unrelated working-tree edits; commit only this step's changes.

Implementation steps:

1. Stop inventing sentence endings from formatting newlines in shared cleaning.
   Preserve supplied punctuation and the existing speech decoration filtering.
2. Join Style-Bert formatting lines into continuous text, increase the bounded
   synthesis budget from 90 to 200 characters, and retain safe sentence/clause
   splitting only for oversized input. Concatenate without added PCM silence.
3. Remove the unused split interval request parameter and pause-length scaling.
   Keep the existing conservative ellipsis/dash cleanup and provider noise map.
4. Set prompt examples and continuous-beat guidance to zero additional pause;
   reserve nonzero `pauseAfterMs` for deliberate transitions. Invalidate old
   acoustic caches and update executable regressions and real-provider smoke.

Verification:

- Windows focused Rust speech preflight, local provider, Companion/RP parser,
  and cache tests; existing Web playback timing/ownership checks.
- `cargo check --workspace`, Debug Tauri and service-launcher builds. Review
  task-only diffs and verify no unrelated modifications enter the commit.

Real-run plan:

- Exercise streamed text through a mock HTTP provider and verify exact requests,
  continuous PCM bytes, oversized-input order, and retained explicit beat pauses.
- Reuse an existing Style-Bert listener or start a bounded hidden supervised
  launcher if offline. Generate a real WAV from the current Elaina RP model,
  record request segmentation/timing, and stop only a launcher started here.
- Do not infer perceived cadence from silent tests; provide generated audio for
  optional listening. No foreground desktop automation.

Startup sync plan:

- Copy the verified Debug executable to repository `Startup`, verify SHA-256,
  and perform a bounded hidden exact-artifact startup check. Leave release alone.

Rollback/follow-up risks:

- Larger requests trade some first-audio latency for continuous model context;
  pathological long input still needs bounded splits and may lose cross-cut
  intonation. Explicit beat pauses remain additive to model-generated silence.
- Prompt guidance does not enforce a particular live LLM cadence. Subjective
  naturalness remains unverified without listening to the actual model output.

Commit planned: `fix(tts): preserve natural continuous speech timing`.


Result record for Step 44:

Changed:

- Shared cleaning retains supplied punctuation and line formatting without
  appending a sentence ending to every line. Emoji/kaomoji filtering and display
  preservation remain covered by parser and sanitizer regressions.
- Style-Bert receives continuous text with a 200-character request budget. The
  old line/terminal/clause pause table, pause scaling, and unused split interval
  parameter were removed. Oversized input retains ordered bounded splitting;
  its WAV chunks are joined with zero additional PCM silence.
- Outfit `pause_variation` still maps to `noisew`; it no longer controls any
  external delay. Both Companion/RP prompt examples use zero extra pause and
  reserve nonzero values for an intentional transition. Playback still honors
  explicitly requested pauses and cancellation.
- Updated Style-Bert and shared-cleaning cache namespaces prevent old audio
  from retaining the prior automatically inserted pauses or sentence endings.

Verified:

- Windows `cargo test --offline -p elaina-core --lib
  infra::providers::local_tts::tests`: 17 passed / 1 opt-in smoke ignored.
- The freshly built core test executable ran speech preflight/cache and
  Companion/RP parser filters: 22 passed / 2 explicit process/mode fixtures
  ignored. Total ordinary focused Rust tests: 39 passed.
- Real HTTP/PCM regression: decorated multiline speech produced one clean
  provider request; 208-character input produced ordered 200/8-character
  requests. Returned PCM was concatenated exactly with no inserted frames.
  Duration-noise values 0.40 and 1.60 reached the provider without extra silence;
  an explicit outer beat pause of 240 ms remained intact.
- Web speech lifecycle and Companion ownership checks passed. The actual
  production queue was exercised on both Companion/RP surfaces: zero-delay
  beats start together at the preceding completion timestamp; explicit 400-ms
  pauses still delay both queued and late-arriving audio.
- `cargo check --offline --workspace` and
  `cargo build --offline -p elaina-tauri -p elaina-core --bin elaina-tauri
  --bin tts_service_launcher`: passed. Focused formatting and task diff checks
  passed. No frontend product code changed.

Real-run result:

- Ran the updated core test against the real Elaina RP ONNX voice on Windows,
  using the existing supervised launcher with a bounded hidden lifetime.
  The active runtime reported balanced `spatial-fp32`, without importing Torch.
- A 97-character Japanese utterance with a formatting newline was synthesized
  in one request, producing 44.1-kHz mono 16-bit audio (about 15.1 seconds).
  Initial synthesis took 1090 ms; the harness rerun took 918 ms.
  The deterministic HTTP test proves zero application-added silence; real
  audio measurement found no full-millisecond exact-zero run. Model-generated
  low-amplitude pauses are not ruled out by that metric.
- Evidence and the listenable sample are under
  `Data/Runtime/tts-natural-cadence-20260926/`. The selected local settings were
  hash-checked unchanged. No foreground playback or subjective listening.
- The owned launcher reached its bounded deadline and exited. Final checks
  confirmed its PID was absent and port 5000 was closed; no pre-existing voice
  service was stopped.

Startup sync result:

- Copied the verified Debug executable to repository
  `Startup/elaina-tauri-debug.exe`; source/destination SHA-256:
  `2BBECA8850612F44C712DF9A1EAE5DA2220B003B8EE8B9C4C2C78E9F83787D3F`.
- The copied executable passed `--audio-identity-smoke` with exit code 0:
  an isolated hidden WebView2 produced zero-gain audio, its owned audio session
  identity was verified, and five foreign sessions were unchanged. This checks
  the exact native artifact; full interactive chat cadence is not established
  by this fixture. Release artifacts were unchanged.

Problems encountered:

- Other builds shared the Windows Cargo output directory; verification waited
  for their locks without stopping them. Existing unrelated unused-import and
  dead-code warnings remain.
- The initial PowerShell runner lost the child process exit code although both
  tests reported success. Retaining the process handle fixed collection; both
  the real-provider test and the Startup smoke then completed with exit code 0.
  The hidden WebView teardown emitted a Chromium class-unregister diagnostic;
  the fixture's structured result and process exit were successful.

Remaining risks/follow-up:

- Perceived naturalness needs listening; this change verifies text/context and
  timing ownership, not subjective speech quality. Requests over 200 characters
  still split, and larger model contexts may increase first-audio latency.
- Live LLM adherence to zero-pause guidance is not forced by schema validation;
  deliberate nonzero pauses remain additive to the model's own acoustic timing.
- GPT-SoVITS retains its existing provider-specific batching/join policy. Shared
  cleanup/cache behavior was tested, but no live GPT-SoVITS audio was generated.

Commit: `fix(tts): preserve natural continuous speech timing`.


Shared Startup verification follow-up (2026-09-26):

- Implementation commit: `9000055` (`fix(tts): preserve natural continuous
  speech timing`). Its 11 reviewed files were checked against the committed
  blobs; unrelated request-interpretation edits were left for their own task.
- A subsequent shared build/deployment from the concurrent dialogue task
  replaced the initially verified Startup executable. The final file matches
  the current Debug build, contains the new `sbv-natural-timing-v4` cache marker,
  and again passed the hidden zero-gain audio smoke with exit code 0.
- Final Startup SHA-256: `498EF9D86EA3D4D8383511E2AE636901252135FEF9C6FEA7AC792A07C9D59675`.
  Evidence: `Data/Runtime/tts-natural-cadence-20260926/final-startup.json`.
- Documentation-only follow-up: no additional code, model, settings or release
  changes. Commit: `docs(tts): record final shared Startup verification`.


## Step 45 - Cached Waiting Speech For Desktop Companion (2026-09-26)

Status: Complete (2026-09-26).

Scope:

- Add a short, optional spoken waiting acknowledgement to Desktop Companion
  after 1500 ms without a first response. Cover routed text and ASR turns and
  their initial tool wait. At most one cue per turn, with a cooldown and no
  immediate phrase repetition. Roleplay room narration remains room-owned.
- Prepare a small Japanese/Chinese/English phrase set through the existing
  service.tts speech_synthesize contract while idle and the selected provider
  is already online. Reuse backend acoustic caching; never request synthesis
  from the waiting deadline. Skip missing/failed cache entries quietly.
- Keep cues ephemeral: no conversation history, LLM prompts, relationships or
  reply text changes. Show a matching temporary bubble only during playback.

Affected surfaces:

- Web Companion audio queue, event bridge, App wiring, a local waiting-speech
  controller/hook and deterministic executable Web checks. No persisted setting,
  command kind, backend payload schema or Rust service changes are planned.

Path/OS compatibility check:

- Use backend-returned audio paths and existing platform-neutral Web playback.
  Invalidate prepared clips when provider/model/language/wardrobe/session change.
- Preserve concurrent workspace edits with baseline snapshots and selective
  staging. CodeGraph tools are unavailable; inspect the known owning files.

Implementation steps:

1. Implement cache preparation and a cancellable once-per-turn waiting timer.
2. Give waiting audio lower priority than reply audio. Never queue a waiting cue
   behind speech; cancel buffering cues when a reply arrives, let an already
   audible short cue finish naturally, then play the reply without added gaps.
3. Cancel on text/reply arrival, completion, error, replacement, mute, surface
   switch and unmount. Clear only cue-owned temporary presentation.
4. Add deterministic production-hook tests for timing, priority, invalidation,
   cooldown, failure and interruption races; retain existing ownership tests.

Verification:

- Focused waiting-speech and existing speech lifecycle/ownership checks, full
  Web build and its gates, then Debug Tauri build. Review task-only staged diff.

Real-run plan:

- Execute production hooks under controlled clocks and actual queue callbacks.
  Use a hidden exact-artifact audio smoke after deployment. Prepare real short
  clips through the existing TTS service/provider when available; preserve
  structured evidence. Do not infer subjective naturalness from silent checks.

Startup sync plan:

- Build Web/dist before the Debug executable, copy the verified executable to
  repository Startup and compare SHA-256. Leave release artifacts unchanged.

Rollback/follow-up risks:

- Cold or disabled engines have no cue until an idle warm-up is possible.
  One already-dispatched idle synthesis may finish after a turn starts; no
  further preparation is dispatched while busy, and replies never wait on the
  preparation promise. Optional cues must never become a turn failure.
- A currently audible cue adds only its natural short remainder. Perceived
  timing and voice style require listening; subjective quality is unverified.

Commit planned: `feat(speech): add cached Companion waiting cues`.


Step 45 verification adjustment (before gate maintenance):

- The first full Web build reached the core boundary gate and failed on six
  test-only references and one stale test line identity. Reviewed the owning
  modules: local_tts/tests.rs and agent/runtime/intent_acceptance.rs are included
  only under cfg(test); tool_adapter.rs uses an inline cfg(test) module.
- Update only the exact TEST_ONLY_MATCHES entries for the three existing TTS
  integration assertions, two runtime acceptance fixture references and the
  relocated adapter test import. Keep production debt empty and preserve all
  boundary match rules. Run the gate and its own fixture tests, then rebuild.


Result record for Step 45:

Changed:

- Added a disposable waiting controller and React adapter for Companion turns.
  After 1500 ms without reply text/audio, play at most one prepared short cue.
  A 15-second cooldown and rotation cover all three phrases without consecutive
  repetition. Japanese-only providers use Japanese speech with translated
  temporary display text; Chinese/English routes use their own phrase sets.
- Prepare one clip at a time after three idle seconds through the existing
  service.tts speech_synthesize command and acoustic disk cache. Check selected
  provider availability first, bound failed/offline retries, and never request
  synthesis from the waiting deadline. Missing clips are simply skipped.
- Reply audio cancels a buffering cue immediately. Already audible cues finish
  naturally, then reply audio starts with zero additional delay. Acknowledgements
  cannot queue behind replies or earn relationship interruption credit.
- First reply content, terminal outcomes, mute, replacement, surface changes,
  session/voice/wardrobe changes and disposal retire pending cues. A separate
  temporary bubble overlay cannot erase or persist into the actual reply.
- Updated six exact test-only boundary entries after verifying their cfg(test)
  ownership. Production rules and the empty production-debt list are unchanged.

Verified:

- Production waiting controller, audio queue, event bridge and React adapter
  executable checks passed: 1500-ms threshold, fast answers, cold/failed cache,
  once per turn, cooldown, full phrase rotation, buffering priority, natural
  completion, zero added gap, mute/cancellation/replacement, stale callbacks,
  voice/wardrobe invalidation, late preparation, offline recovery, language
  routing and temporary bubble ownership. Existing Companion/RP ownership,
  interruption and explicit-pause regressions also passed.
- TypeScript compilation and all Web build gates passed, including protocol,
  shell, render synchronization, speech lifecycle, RP, mouth signal, release,
  Linux compatibility, core boundaries, settings, model catalog and media routing.
  The core boundary gate self-test also passed.
- Windows Node completed Vite bundling after those gates. The updated dist
  index and main bundle were generated before the Windows Tauri build.
- `cargo build --offline -p elaina-tauri --bin elaina-tauri` passed. The existing
  service cache command test ran from the current Windows core test executable:
  1 passed, confirming cached paths and language/provider overrides without
  starting model processes. No Rust product code changed in this step.

Real-run result:

- The active Elaina RP Style-Bert ONNX model generated all three Japanese cues
  through real HTTP inference: えっと (708 ms), うーん (499 ms), and
  ちょっと待ってね (1057 ms). All WAVs are mono 44.1 kHz. Synthesis took
  775/412/489 ms respectively; replay uses prepared files rather than inference.
- Used a hidden, bounded provider launcher owned by this verification. Final
  process/port checks confirm it exited and port 5000 closed. Local settings
  remained unchanged. Samples and logs are in
  `Data/Runtime/tts-waiting-cues-20260926/`.
- Exact copied Startup executable passed the hidden zero-gain audio identity
  smoke with exit code 0; five foreign audio sessions and their volume remained
  unchanged. Foreground chat, listening and perceived timing were not tested.

Startup sync result:

- Rebuilt frontend and Debug executable deployed to repository
  `Startup/elaina-tauri-debug.exe`; source/destination SHA-256:
  `C5C178A488DC08E203BE78DC736E99EA49AD438843BC4CEA4C0388CB725691DA`.
- Release executable unchanged. Keep the evidence directory's Startup hash and
  smoke records with this result; no OS-login autostart deployment was used.

Problems encountered:

- The first Web build exposed pre-existing test-only boundary registration drift;
  exact reviewed entries were corrected and the gate plus self-test passed.
- WSL Node reached Vite but the shared node_modules contained Windows Rollup
  binaries only. Used the bundled Windows Node for TypeScript and Vite without
  reinstalling dependencies or changing the lockfile. The normal bundle-size
  advisory and unrelated unused HashMap Rust warning remain.

Remaining risks/follow-up:

- Cues apply to Desktop Companion; Roleplay room narration remains room-owned.
  A cold engine, missing cache, failed preparation or recent cue stays silent.
- An already-dispatched short idle preparation can finish after a turn begins;
  no further preparations start while busy and the reply path does not await it.
- Subjective delivery remains unverified. Real samples establish short valid
  audio; controlled-clock tests establish priority and cancellation behavior.

Commit: `feat(speech): add cached Companion waiting cues`.


## Step 46 - Waiting Speech Covers The First Synthesis (2026-09-28)

Status: Complete (2026-09-28); Windows listening test pending.

Scope (revises Step 45 after user acceptance):

- User report: the waiting voice plays at most once and then leaves silence
  until the TTS model finishes its first inference. Causes in Step 45's
  contract: waiting ended at the first reply *text* (`useCompanionEventBridge`
  first-beat branch) although voice arrives only after synthesis; the hook
  also ended it whenever status became "ready", which happens between final
  text and synthesized voice; one cue per turn; a 15 s cross-turn cooldown;
  three very short phrases.
- New contract: waiting lasts until reply audio exists. Phases: thinking (no
  text) → voice pending (text arrived, voice on; waits at most 2.5 s for the
  turn's speech operation to start, otherwise the turn is text-only and waiting
  ends) → synthesizing (speech confirmed; waits for the first WAV/segment).
  Up to three cues per turn, paced by the later of 1.5/4.5/9 s from the turn
  start or 2.5 s after the previous cue ends; no cue after 20 s. Phrase pools
  by phase (thinking/voicing/lingering, 11 phrases per language), no repeat
  within a turn or back to back across turns; the cross-turn cooldown is
  removed. The whole pool is prepared back to back while idle (backend
  acoustic cache makes later launches cheap). Voicing cues are audio-only so
  they never cover reply text. Unchanged from Step 45: cues never synthesize
  at deadlines, never queue behind replies, an audible cue finishes then the
  reply starts with no added gap, and mute/replacement/surface/identity
  changes retire them.

Affected surfaces: `Web/src/Service/waitingSpeech.ts`,
`useCompanionWaitingSpeech.ts`, `useCompanionEventBridge.ts` (speech-start
confirmation, text hand-off, speech-failure and voice-watchdog cancellation),
`Web/scripts/check-companion-speech-ownership.mjs`. No backend, protocol or
settings change.

Path/OS compatibility check: frontend timing only; no paths or platform code.

Verification: controlled-clock production checks for pacing, phases, grace,
early speech confirmation, idle handling, horizon, busy audio, per-turn cap,
rotation, and all Step 45 cases that still apply; full `npm run build`; TTS
regression matrix.

Real-run plan: user rebuilds with `build_debug.bat` and listens to a slow
first synthesis (for example a cold GPT-SoVITS start).

Startup sync plan: `build_debug.bat`.

Rollback/follow-up risks: revert restores Step 45. More cues can feel chatty
on slow providers; constants live at the top of `waitingSpeech.ts`. A tool
phase ("我查一下…") is not included yet.

Result record for Step 46:

Changed: as scoped. `WaitingSpeechControl` gains `textArrived` and
`speechStarted`; the hook maps status "ready" to `idle()`, which only retires
a turn that never produced reply text.

Verified (Linux, Node 22):
- `check-companion-speech-ownership.mjs`: waiting phases, pacing (4.8 s and
  9 s slots from the gap and earliest-time rules), three-cue cap, lingering
  phrase on long waits, no repeats, voicing pool after text, audible cue
  finishing before the first segment with zero added gap, text-only grace
  exit, early speech confirmation, idle semantics, horizon, busy audio, and
  the Step 45 invalidation/priority/adapter cases passed. The cross-turn
  cooldown assertion was replaced by its opposite.
- Full `npm run build` (all gates) and `vite build` passed.
- `npm run check:tts-regression` passed (Rust cases with an isolated
  PostgreSQL schema).

Real-run result: pending; perceived pacing and phrasing need listening.

Commit: `feat(speech): keep waiting cues until the first reply audio`.

## Step 47 - Diary Narration Uses The Selected Voice Language (2026-09-29)

Status: Completed.

Scope:

- Repair the daily diary narration failure reported on 2026-09-28: all 16
  Chinese diary spans were sent to Japanese TTS and rejected with
  `tts.voice_text.language_mismatch`. Keep the visible diary and reflection
  content unchanged while producing speech text in the configured language.

Affected surfaces:

- `crates/core/src/runtime/diary.rs`
- `crates/core/src/runtime/diary_narration_tests.rs`
- this planning and result record

Path/OS compatibility check:

- No path, persistence, protocol, or platform-specific behavior changes.
- Use the existing narrative model route and TTS command; preserve configured
  provider and language rather than switching engines.

Implementation steps:

1. Parse the annotated diary spans once and validate each proposed speech text
   against the selected TTS language before any provider dispatch.
2. Rewrite mismatched spans together through the narrative model as a JSON
   array, preserving sentence order, mood, and speed. Validate the returned
   count and every rewritten span; never send rejected source text to TTS.
3. Preserve already valid spans and skip only empty, non-speakable spans.
   Report an actionable narration failure when the rewrite fails or is invalid.
4. Add focused executable coverage for Japanese narration from Chinese diary
   spans, preserved annotation values, malformed rewrite output, and existing
   partial-provider-failure behavior.

Verification:

- Build the affected Rust layer, run focused diary narration tests and the
  relevant workspace check, and inspect the final diff for unrelated changes.
- Run a background-silent executable fixture through the real diary dispatch
  and WAV assembly path with scripted TTS results.

Real-run plan:

- Rebuild the Windows debug app and run the focused executable narration path
  without foreground desktop interaction. Record any unavailable live model
  or database dependency instead of treating source inspection as acceptance.

Startup sync plan:

- Use the repository debug deployment script after a successful Windows Tauri
  build and record the resulting Startup artifact status.

Rollback/follow-up risks:

- A narrative model rewrite can fail or return malformed JSON. In that case
  narration must fail clearly while the already saved diary and reflection
  continue, without mislabeling Chinese text as Japanese speech.

Commit planned: `fix(diary): prepare narration in selected voice language`.

Changed:

- Diary narration now validates every annotated span against the configured
  speech language. Spans needing translation are sent as one ordered JSON array
  to the existing narrative model; the returned count and every sentence are
  validated before any TTS command is dispatched. The saved diary HTML and
  reflection input retain their original text, mood, and speed annotations.
- Empty speech spans are skipped. Invalid or failed rewrites produce a specific
  narration task failure; successful spans still retain the existing per-segment
  provider failure behavior and WAV assembly.
- Added executable fixture coverage for Chinese source to Japanese TTS payload,
  mood/speed preservation, malformed/wrong-language rewrites, partial provider
  failure, and incompatible/empty audio handling.

Verified (Windows, 2026-09-29):

- Targeted `rustfmt --check` on the two edited Rust files and `git diff --check`
  passed. The workspace-wide format check still reports pre-existing formatting
  differences in unrelated files and was not applied to them.
- `cargo test -p elaina-core diary_narration --lib -- --test-threads=1` passed:
  4 tests. The fixture dispatched real `SpeechSynthesize` commands to its
  scripted speech service and assembled a WAV without foreground interaction.
  `PostgresDatabase::isolated_from_env` used an automatically removed test schema.
- `cargo check --workspace` passed. `build_debug.bat` passed the Windows
  `cargo build -p elaina-tauri` and embedded Web bundle verification.

Real-run result:

- Background-silent executable fixture verified the speech payload and final
  audio artifact. No live narrative model or voice provider was invoked;
  translation quality and audible output remain unverified.

Startup sync:

- `build_debug.bat` deployed the debug executable to repository-root
  `Startup/elaina-tauri-debug.exe`. Built and deployed SHA-256 both equal
  `F3DFB29F3FEC511A5C55C38551618156D9C25615B029DA769CC541695530C52F`.
  No running copy was stopped.

Problems and remaining risks:

- The first focused test run lacked `ELAINA_DATABASE_URL`, so three fixture
  tests stopped during setup. Loading only that setting from the local `.env`
  into the test process resolved the issue; all four tests then passed.
- A model can still return malformed or poor translated text. Malformed or
  language-invalid output now fails narration before TTS; semantic quality
  requires a later live diary run. The saved diary and reflection continue.

Commit: `fix(diary): prepare narration in selected voice language`.

## Step 48 - Enforce Voice Language Across Reply Paths (2026-09-29)

Status: Completed (build verified; live speech behavior pending a functional run).

Scope:

- Keep the selected TTS language authoritative across streamed Companion/RP
  replies and direct synthesis. Recover a streamed beat whose speech text is in
  the wrong language from its Chinese spoken text without losing the visible
  reply. Preserve the existing fast path for valid speech.

Affected surfaces:

- `crates/core/src/service/dialogue/companion_stream.rs`
- `crates/core/src/service/dialogue/rp.rs`
- `crates/core/src/service/dialogue/service.rs`
- `crates/core/src/service/speech/tts.rs`
- `Web/src/Service/companionBeatEvents.ts`
- `Web/src/Service/rpBeatEvents.ts`
- `Web/src/Service/objectRuntimeState.ts`
- `Web/scripts/check-speech-playback-lifecycle.mjs`
- this planning and result record

Path/OS compatibility check:

- No new paths, persistence fields, protocol fields, platform dependencies, or
  provider selection changes. The existing speech language validator remains
  the shared gate; every TTS request must use the selected language.

Implementation steps:

1. Keep wire format and semantic Chinese text checks strict, but allow a beat
   with invalid/missing target-language speech to reach the display pipeline
   as a repair candidate instead of aborting the whole reply.
2. In the dialogue stream emitter, hold audio from the first invalid beat
   onward. After the model stream completes, rewrite invalid beats from their
   Chinese spoken text through the configured reasoning route with a bounded
   timeout. Validate every rewrite before enqueueing TTS; preserve speech
   order and already valid early audio. Report failures and leave text visible.
3. Use the repaired speech in final reply state, and prevent a second fallback
   rewrite after a streaming repair attempt.
4. Remove TTS service's silent language auto-switch on preflight mismatch so
   an explicit/configured language cannot become another language downstream.
5. Keep the frontend's existing Chinese beat visible when its speech is empty
   pending repair; do not surface rejected speech as a target-language caption.

Verification:

- Inspect the focused diff and Rust formatting; run workspace type checking,
  build the affected Rust layer and frontend, and rebuild the Windows debug
  application.
- Record the executable verification limitation if no user-requested test run
  is available for the modified speech path.

Real-run plan:

- Background-silent build and deployment evidence; live provider translation,
  audible quality, and streamed repair behavior remain to be verified in a
  user-requested functional run.

Startup sync plan:

- Use `build_debug.bat` to deploy the verified Windows debug executable into
  the repository-root `Startup` directory and compare SHA-256.

Rollback/follow-up risks:

- A repaired beat can add one model-call delay after its text appears. Provider
  failure, timeout, or invalid translation must not send source Chinese to
  Japanese TTS. Script checks cannot prove semantic equivalence; quality
  evaluation remains separate.

Commit planned: `fix(speech): keep configured language across streamed replies`.

Implementation result:

- Companion and RP stream parsers retain schema, Chinese display, and length
  checks while forwarding missing or wrong-language speech to the emitter as a
  repair candidate. The emitter publishes the Chinese beat immediately,
  buffers audio from the first invalid candidate, and rewrites those candidates
  from their Chinese spoken lines in one bounded model call. Rewrites are
  validated before TTS; failed rewrites leave the display text and produce a
  voice failure event.
- Final reply state and RP persistence use the repaired speech. The existing
  non-stream fallback does not run again after a stream repair attempt.
- Direct TTS synthesis now keeps the selected language and rejects mismatched
  text instead of silently switching to the detected language. Frontend event
  parsing accepts a Chinese beat with empty pending speech and does not label
  that empty candidate as translated caption text. The existing malformed-beat
  fixture was aligned with this wire contract; no new test was added.

Verification result:

- `cargo check --workspace` passed on Windows after the final Rust changes.
- `tsc.cmd` and `vite.cmd build` passed for the frontend. Vite reported only
  its usual dynamic-import and bundle-size advisories. `build_debug.bat`
  rebuilt the Windows debug application after the frontend build.
- Focused diff review and `git -c core.whitespace=cr-at-eol diff --check`
  passed. Targeted `rustfmt --check` reported only formatting differences in
  untouched source sections, so no whole-file reformat was applied.
- No executable tests or live model/TTS run were requested or performed. The
  translation quality, audio order during a real stream, and provider failure
  behavior remain unverified at runtime.

Startup sync result:

- `build_debug.bat` synchronized the Windows debug executable to repository
  `Startup/elaina-tauri-debug.exe`. Built and deployed SHA-256 both equal
  `6CA97330D043D01C77D096815EAFECDCE466E5B6DD2145EA03B6EE67772D2E1E`.
  No running copy was stopped.

Problems and remaining risks:

- Frontend beat validators initially rejected a Chinese beat while its speech
  was pending repair; both validators and the caption mapping were updated.
- A rejected voice candidate adds one model-call delay after its Chinese text
  appears. A failed or poor rewrite can leave the turn silent or inaccurate;
  script validation cannot prove semantic equivalence.

Commit: `fix(speech): keep configured language across streamed replies`.
