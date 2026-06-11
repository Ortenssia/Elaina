# Vision Capture TTS Fix Plan

## Purpose

Fix two companion vision defects:

- desktop-vision replies can fail speech synthesis when Style-Bert receives a
  mood-derived style that the active model does not support;
- "witch vision" should capture the desktop with only the character UI present,
  not with the full companion controls, badges, bubbles, and notices.

## Current Diagnosis

- Style-Bert requests for vision replies commonly use `style=Happy` because
  `Happy` and `Teasing` moods map to the `Happy` style. The active local
  Style-Bert model rejects that style with HTTP 422, while the same text works
  with `style=Neutral`.
- The `include_mascot` flag currently controls only whether the whole main
  Tauri window is hidden. When `include_mascot=true`, the transport layer leaves
  the entire main window visible, so all companion UI remains in the screenshot.
- The frontend has no capture-only render state that hides controls while
  keeping `MascotCanvas` visible.

## Scope

- Add a Style-Bert request fallback from unsupported mood style to `Neutral`.
- Add a frontend capture mode for desktop vision:
  - normal/probe vision hides the whole window through the existing backend
    transport path;
  - witch vision keeps the mascot visible but suppresses non-character UI
    while the screenshot is taken.
- Keep the desktop capture capability path and OS-specific screen capture
  implementation unchanged.
- Record verification, real-run result, Startup sync status, and remaining
  risks after implementation.

Out of scope:

- Replacing the Style-Bert model or editing model assets.
- Building a native renderer-side mascot compositing pipeline.
- Changing vision model prompts beyond what is required to preserve the current
  two-button behavior.

## Affected Surfaces

- `crates/core/src/service/speech/tts_providers.rs`
- `Web/src/Service/useCompanionInputMedia.ts`
- `Web/src/App.tsx`
- `Web/src/UI/CompanionStage.tsx`
- `Web/src/Service/useCompanionStageBinding.ts`
- Vision/TTS plan and verification documentation.

## Path/OS Compatibility Check

- No production drive letters, usernames, absolute workspace paths, or
  OS-specific path separators will be introduced.
- TTS fallback only changes HTTP request handling against the already-configured
  local Style-Bert service.
- Desktop capture still uses the existing platform-specific capability and
  transport side effect. Witch-vision UI suppression is a frontend render state,
  not a Windows-only screenshot path.
- Successful Windows Tauri builds must sync the verified `.exe` to the Startup
  launch location through the existing project path, and record any dll that
  cannot be compared.

## Implementation Steps

1. Style-Bert fallback:
   - Stop using `error_for_status()` before reading the Style-Bert error body.
   - If a Style-Bert request fails because the selected `style` is unavailable,
     retry that chunk with `Neutral`.
   - Keep non-style failures visible as errors.
2. Witch-vision capture state:
   - Add a capture-only UI state in the input-media controller.
   - Before `include_mascot=true` desktop capture, hide non-character UI and
     wait for the render state to commit.
   - Restore normal UI in `finally` after capture/analyze dispatch.
   - Keep normal probe vision behavior unchanged.
3. Companion rendering:
   - Pass the capture-only state through the stage binding.
   - Render only the mascot while capture-only mode is active.
4. Verification:
   - Run targeted Rust tests or checks covering TTS code.
   - Run frontend build.
   - Run `cargo check --workspace`.
   - Run direct local Style-Bert smoke for `style=Happy` fallback behavior.
   - Build the Tauri app, start it locally, and sync the verified Windows exe
     to Startup.

## Verification Plan

Planned commands:

```text
cargo test -p elaina-core tts -- --test-threads=1
npm --prefix Web run build
cargo check --workspace
cargo tauri build
```

Real-run plan:

```text
1. Start the rebuilt Tauri app locally.
2. Trigger or directly smoke-test Style-Bert with a Happy/Teasing mood path and
   verify the request falls back to Neutral instead of surfacing HTTP 422.
3. Use probe vision and confirm the normal whole-window hide behavior remains.
4. Use witch vision and confirm the screenshot path is produced after controls,
   badges, bubbles, and notices are suppressed while the mascot remains visible.
```

Startup sync plan:

```text
After `cargo tauri build` succeeds, copy the verified
`target/release/elaina-tauri.exe` to the configured `Startup` directory and
verify hashes match. Record whether any companion dll exists in the release
output before claiming it was synced.
```

## Rollback/Follow-up Risks

- If the active Style-Bert model has additional unsupported styles, the fallback
  should handle them the same way, but style discovery would be a better
  long-term provider contract.
- Witch-vision UI suppression relies on frontend render timing; the capture
  path needs a short wait before invoking screenshot.
- True native compositing of desktop plus mascot would be more robust, but is a
  larger renderer/platform task.

## Result Record

Changed:

- `tts_providers.rs` now reads Style-Bert HTTP 422 bodies before returning an
  error. If the provider rejects the selected mood style as unavailable, the
  same chunk is retried with `Neutral`.
- `useCompanionInputMedia.ts` now enables a mascot-only capture state before
  witch-vision desktop capture, waits briefly for the render state to commit,
  and restores the UI in `finally`.
- `CompanionStage` now suppresses badges, assistant/user bubbles, system
  notices, chat panel, camera preview, control bar, and layout edit controls
  while mascot-only capture is active. The mascot remains rendered and is not
  draggable during capture.
- Added an ignored live smoke test for `Happy` Style-Bert fallback.

Verified:

- `npm --prefix Web run build` passed.
- `cargo check --workspace` passed.
- `cargo test -p elaina-core tts -- --test-threads=1` passed.
- `rustfmt --edition 2021 --check` passed for the touched Rust files.
- Local Style-Bert `Neutral` smoke returned HTTP 200 and audio bytes.
- `cargo test -p elaina-core soak_tts_style_bert_happy_falls_back_to_neutral
  -- --ignored --test-threads=1` passed, proving the `Happy` path falls back to
  `Neutral` and returns wav audio.
- `cargo tauri build` passed and produced `target/release/elaina-tauri.exe`,
  MSI, and NSIS bundles.

Real-run result:

- Started `Startup\elaina-tauri.exe` after the release build.
- Process remained alive as `elaina-tauri` from the Startup path.
- `Startup\elaina.log` recorded a fresh bootstrap sequence with
  `DialogueEngine actor started`, `Bootstrap complete`, and
  `MultimodalEngine actor started`.

Startup sync result:

- Copied `target/release/elaina-tauri.exe` to `Startup\elaina-tauri.exe`.
- Source and Startup SHA256 both matched:
  `09338DED65081B40BFB83FD950A886CC8A704FF603B6287C87D0ED61DC5FFCDA`.
- Startup exe timestamp after sync: `2026/6/5 15:26:44`, size `13963776`
  bytes.

Problems encountered:

- `cargo fmt --all -- --check` still reports unrelated pre-existing formatting
  drift across the wider workspace, so this change used targeted rustfmt checks
  for the touched Rust files rather than applying broad formatting churn.
- The direct local Style-Bert endpoint still rejects `style=Happy`; this is the
  expected provider behavior. The application-level fix is the fallback retry.

Remaining risks/follow-up:

- Witch-vision suppression is implemented at the frontend render-state layer
  and depends on a short render wait before screenshot. A native desktop-plus-
  mascot compositing path would be more deterministic but is larger in scope.
- Manual desktop visual confirmation should still be performed in the running
  app by clicking probe vision and witch vision once: probe vision should keep
  hiding the full window, witch vision should keep only the mascot visible
  during capture.

Commit:

- Recorded by the git commit that includes this execution document.
