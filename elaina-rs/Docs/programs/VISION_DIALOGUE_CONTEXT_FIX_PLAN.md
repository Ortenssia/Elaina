# Vision Dialogue Context Fix Plan

## Purpose

Fix the desktop-vision dialogue bug where the raw visual-model summary is
converted into ordinary user dialogue text. The visual summary must be treated
as contextual evidence for the dialogue model, not as something the user said.

## Current Diagnosis

- Desktop vision sends a screenshot to the multimodal engine and receives a
  `vision_result.summary` event.
- The frontend event bridge currently displays that raw summary and then calls
  `dialogue_send_text` with a generated sentence that embeds the summary.
- `dialogue_send_text` is the normal user-text entry point, so the dialogue
  engine treats the generated sentence and the visual summary as user input.
- The backend dialogue service already supports a `vision_context` argument in
  prompt construction, but the protocol command handler does not read or pass a
  `vision_context` payload field for text dialogue turns.
- The frontend bridge also bypasses the normal `submitUserPrompt` setup path,
  so the visual follow-up can enter the dialogue stream without a clean UI turn
  setup.

## Expected Behavior

- Probe vision and witch vision should analyze the screenshot first.
- The raw visual summary should not be shown as the final user-facing response.
- The follow-up dialogue turn should send a short user intent such as "respond
  to what you just saw" as normal text, while passing the visual summary through
  `vision_context`.
- The user bubble should show the short intent, not the raw visual summary.
- The assistant bubble and TTS should come from the dialogue model's response,
  not from the visual model summary itself.

## Scope

In scope:

- Extend the frontend dialogue command call to optionally send
  `vision_context`.
- Extend the backend dialogue command handler and tracked text command path to
  pass `vision_context` into `DialogueService::reply_bilingual_stream`.
- Update the visual-result event bridge to use a proper dialogue turn setup and
  to avoid displaying raw visual summaries as normal product UI.
- Add or update focused tests around the payload separation.

Out of scope:

- Changing the visual model provider or prompt beyond the minimum needed for
  the follow-up flow.
- Replacing the event bus or dialogue streaming architecture.
- Implementing a new multimodal native LLM endpoint that consumes image bytes
  directly inside the dialogue model.

## Affected Surfaces

- `Web/src/Service/commandBus.ts`
- `Web/src/Service/useCompanionEventBridge.ts`
- `Web/src/Service/useCompanionChatController.ts`
- `crates/core/src/engine/dialogue_engine.rs`
- `crates/core/src/service/dialogue/prompt_builder.rs` tests, if a focused
  assertion already exists or can be extended without broad fixture churn.

## Path/OS Compatibility Check

- No production absolute paths, drive letters, usernames, or OS-specific path
  separators should be introduced.
- The fix is protocol and state-flow level only; it does not alter desktop
  capture platform code.
- Startup synchronization still applies after the release build on Windows:
  the rebuilt release `.exe` must be copied to the project Startup directory
  and verified by hash before completion.

## Implementation Steps

1. Protocol payload separation:
   - Allow `commandBus.sendDialogueText` to send optional contextual fields.
   - Keep existing callers source-compatible.
2. Backend context propagation:
   - Read optional `vision_context` from `DialogueSendText` payload.
   - Carry it through the tracked text command and actor message.
   - Pass it to `reply_bilingual_stream` instead of hardcoding an empty string.
3. Vision bridge flow:
   - On `vision_result.summary`, start a normal dialogue follow-up turn through
     the chat controller path or an equivalent setup path.
   - Send a short user intent as `text` and the summary as `vision_context`.
   - Replace raw-summary product notices with a neutral progress notice.
4. Verification:
   - Check that visual summaries no longer appear in the dialogue text payload.
   - Check that prompt construction still receives `[視覚要約]` when
     `vision_context` is supplied.
   - Run frontend build, Rust checks/tests, Tauri release build, real-run the
     app, sync Startup exe, and commit.

## Verification Plan

Planned commands:

```text
npm --prefix Web run build
cargo check --workspace
cargo test -p elaina-core dialogue -- --test-threads=1
cargo tauri build
```

Real-run plan:

```text
1. Start the rebuilt app from the release or Startup executable.
2. Trigger probe vision and witch vision.
3. Confirm the user-facing prompt is a short vision follow-up intent, not the
   raw visual-model summary.
4. Confirm assistant bubble/TTS are generated from the dialogue response.
5. Inspect logs for absence of the old generated sentence in TTS previews.
```

## Rollback/Follow-up Risks

- If visual follow-up should not create a visible user bubble at all, a
  dedicated system-origin dialogue command may be preferable in a later design.
- `vision_context` currently enters the prompt as a textual summary. A future
  multimodal dialogue route could pass images directly to the reasoning model.
- The fix should keep existing text and ASR dialogue behavior unchanged.

## Result Record

Changed:

- `commandBus.sendDialogueText` now accepts optional dialogue context without
  changing existing callers.
- `useCompanionChatController.submitUserPrompt` forwards optional contextual
  fields while preserving normal input disabling, stream setup, audio stop, and
  user-bubble behavior.
- `useCompanionEventBridge` no longer displays raw `vision_result.summary` as a
  product notice and no longer embeds the summary into the `text` field. It
  sends a short follow-up intent and passes the visual summary as
  `visionContext`.
- `DialogueEngine` now reads optional `vision_context` and `audio_context` from
  `dialogue_send_text`, carries them through the tracked text actor command,
  and passes them into `DialogueService::reply_bilingual_stream`.
- Added a prompt-builder test that verifies the short user intent and
  `[視覚要約]` context remain separated.

Verified:

- `npm --prefix Web run build` passed, including protocol, window-shell,
  release-gate, Linux compatibility, and core-boundary checks.
- `cargo check --workspace` passed.
- `cargo test -p elaina-core dialogue -- --test-threads=1` passed.
- `rustfmt --edition 2021 --check` passed for touched Rust files after
  formatting only those files.
- `git diff --check` passed.
- Source search confirmed the old generated forwarding sentence
  `根据你刚才看到的画面，用伊蕾娜...` no longer exists in source.
- `cargo tauri build` passed and produced the release executable plus MSI/NSIS
  bundles.

Real-run result:

- `Startup\elaina-tauri.exe` was launched from the rebuilt Startup copy.
- The executable wrote fresh bootstrap logs:
  `DialogueEngine actor started`, `Bootstrap complete`,
  `MultimodalEngine actor started`.
- Bare launch and launch with the script-compatible `--dev-mode` argument both
  returned exit code 0 in the current shell observation, but the
  `elaina-tauri` process did not remain visible in `Get-Process` after several
  seconds.
- Probe/witch vision button behavior still needs manual desktop confirmation in
  the visible app session because the shell-launched process did not stay open
  long enough for UI interaction from this run.

Startup sync result:

- Copied `target/release/elaina-tauri.exe` to `Startup\elaina-tauri.exe`.
- Source and Startup SHA256 both matched:
  `3B69952854FBC025292EF5A3AB992216AFCE39633B6B1C9EE9E6BF9E61BF54C8`.
- Startup exe timestamp after sync: `2026/6/5 16:29:34`, size `13963776`
  bytes.

Problems encountered:

- The correct Startup launcher script includes `--dev-mode`, but adding that
  argument did not change the shell-observed immediate exit behavior.
- The startup log shows normal bootstrap and no crash-level error, so the
  immediate process exit needs a separate runtime/window lifecycle check if it
  also happens when launched interactively by the user.
- Existing historical log entries still contain the old visual-summary
  forwarding text from before this fix; they are not new entries.

Remaining risks/follow-up:

- Manual UI verification is still required for probe vision and witch vision:
  the user-facing bubble should show only the short follow-up intent, and TTS
  should speak the dialogue reply rather than the raw visual summary.
- If the product should avoid showing any generated user bubble for visual
  follow-ups, the next design step should be a dedicated system-origin
  `dialogue_respond_to_vision` command instead of reusing a user-text turn.

Commit:

- Recorded by the git commit that includes this execution document.
