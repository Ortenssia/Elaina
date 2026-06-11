# GPT-SoVITS Settings And Synthesis Fix Plan

## Purpose

Fix two related GPT-SoVITS user-facing problems:

- GPT-SoVITS uses separate GPT/Text2Semantic and SoVITS/VITS weights, but the
  current Settings model route UI exposes them as one opaque model value.
- GPT-SoVITS synthesis can fail with a generic HTTP 400 when the frontend sends
  Chinese or empty fallback speech text while the configured speech mode still
  tells the backend to synthesize Japanese.

The intended behavior is:

- Settings lets users choose GPT and SoVITS weights explicitly for
  GPT-SoVITS-V2ProPlus and GPT-SoVITS-V4.
- The runtime keeps backward compatibility with the existing
  `gpt_weight | sovits_weight` persisted string until a broader config-schema
  migration is intentionally planned.
- GPT-SoVITS requests use a language that matches the text being sent, and
  empty or invalid voice text is not sent to the external `/tts` endpoint.
- Provider errors preserve actionable GPT-SoVITS response details instead of
  reducing them to a generic `HTTP status client error`.

## Existing Architecture Context

Documents read:

- `Docs/README.md`
  - Engineering work starts from `ENGINEERING_GUIDE.md`.
  - Maintainers should need the guide, at most one specialized document, and
    local code.
  - Active execution plans belong under `Docs/programs/`.
- `Docs/ENGINEERING_GUIDE.md`
  - Code changes require a planning record before edits.
  - Functional changes require automated gates plus real local app/runtime
    verification when feasible.
  - Production paths must derive from runtime roots or path helpers, not
    machine-specific absolute paths.
  - Settings/protocol/capability changes are public contracts and require
    careful boundary handling.
  - Successful Windows Tauri builds require Startup sync or a recorded reason
    why sync did not apply.
- `Docs/programs/SETTINGS_PRODUCTIZATION_EXECUTION_PLAN.md`
  - Settings should behave like a user-facing control center, not an internal
    console.
  - Models and providers are settings domains with typed controller ownership.
  - Voice/TTS controls should be product-grade and should keep user-facing
    language labels readable.
  - Existing follow-up work already treats TTS speech language binding as a
    provider-aware settings concern.

## Current Diagnosis / Baseline

Confirmed baseline from local inspection:

- `crates/core/src/runtime/tts_scan.rs` scans GPT and SoVITS directories and
  builds model options as `gpt_weight | sovits_weight`.
- `Config/setting.yaml` can already persist the combined model string under
  `runtime.models.tts_primary.model`.
- `crates/core/src/service/speech/tts_providers.rs` splits the combined string
  and calls `/set_gpt_weights` and `/set_sovits_weights` before synthesis.
- The current Settings route UI renders one generic "model name" select for
  all TTS providers, so GPT-SoVITS' two-weight reality is hidden behind one
  opaque option.
- GPT-SoVITS request language is derived only from
  `companion.tts_speech_mode`; in `ja_only`, the backend sends `text_lang =
  "ja"`.
- Frontend speech selection can fall back from empty Japanese text to Chinese
  text in `ja_only` mode. When that Chinese fallback reaches GPT-SoVITS with
  `text_lang = "ja"`, the external service can fail with HTTP 400.
- GPT-SoVITS 400 response bodies are currently discarded by
  `error_for_status()`, leaving the UI with a generic error string.
- Existing Rust tests confirm that backend dialogue parsing intentionally clears
  invalid Japanese voice text, but this does not cover the frontend fallback
  path that later calls speech synthesis.

Uncertainty to verify during implementation:

- Whether the chosen UI should store two separate frontend-only fields and join
  them for current config compatibility, or introduce a typed TTS model
  selection helper while preserving the persisted string.
- Whether GPT-SoVITS should support an explicit per-request `language` override
  from the frontend, or whether backend synthesis should infer language from
  the final text when the provider is GPT-SoVITS.
- Whether V4 weights in the local checkout are complete and should be exposed
  symmetrically with V2ProPlus in the first implementation.

## Scope

In scope:

- Add GPT-SoVITS-specific Settings controls that expose GPT and SoVITS weights
  separately while preserving the existing persisted combined string.
- Harden frontend speech text selection so `ja_only` does not send Chinese
  fallback text as Japanese.
- Harden backend GPT-SoVITS synthesis so empty text, invalid language/text
  combinations, failed weight switching, and failed `/tts` responses produce
  actionable errors.
- Add focused tests for speech text selection, GPT-SoVITS model parsing, and
  provider error handling where practical.
- Run automated gates and a real local smoke path after implementation.

Out of scope:

- Replacing the whole runtime model-route config schema.
- Redesigning all Settings navigation or form components.
- Changing GPT-SoVITS training scripts or training weight output paths.
- Adding new TTS providers.
- Changing ASR, vision, memory, social connector, or coding-agent behavior.
- Editing external GPT-SoVITS engine code unless a local runtime-only workaround
  is impossible.

## Affected Surfaces

- `Web/src/UI/Settings/SettingsTabGeneral.tsx`
- `Web/src/Service/settings/modelSettings.ts`
- `Web/src/Service/tts.ts`
- `Web/src/Service/dialogue.ts`
- `Web/src/App.tsx`
- `Web/src/Service/useCompanionVoice.ts`
- `Web/src/Service/useCompanionEventBridge.ts`
- `crates/core/src/runtime/tts_scan.rs`
- `crates/core/src/service/speech/tts.rs`
- `crates/core/src/service/speech/tts_providers.rs`
- `crates/core/src/infra/providers/tts_gpt_sovits.rs`
- Existing or new tests near the touched frontend/Rust modules.
- This planning record.

## Constraints

- Path handling:
  - Keep all production paths rooted in existing project-root/path-helper logic.
  - Do not hard-code drive letters, usernames, or absolute workspace paths.
  - GPT-SoVITS weight paths sent to the local API should remain relative to the
    GPT-SoVITS engine working directory unless the current API requires
    absolute paths.
- OS compatibility:
  - Preserve existing Windows behavior.
  - Keep TTS service launch path handling behind existing service manager
    abstractions.
  - Do not introduce Windows-only path separators in frontend or Rust logic.
- Layer/protocol boundaries:
  - Settings UI may adapt display and local selection state.
  - Durable runtime config remains owned by runtime settings and loader
    contracts.
  - `engine.multimodal` and `service.tts` remain the speech synthesis command
    path; frontend must not call GPT-SoVITS `/tts` directly.
  - Provider-specific HTTP details stay in `service/speech` or
    `infra/providers`, not in UI components.
- Documentation requirements:
  - Update this plan after implementation with changed files, verification,
    real-run result, Startup sync status, remaining risks, and commit name.
- Build/run/commit requirements:
  - Run targeted tests plus the minimum frontend/backend gates.
  - For functional behavior, rebuild and run a real local instance or record the
    blocker.
  - Commit the completed update before starting unrelated work.

## Implementation Direction

1. Add small GPT-SoVITS model helpers.
   - Parse the existing combined string into `{ gptWeight, sovitsWeight }`.
   - Join two weights back into the existing persisted string format.
   - Detect GPT-SoVITS providers through existing normalization helpers.
   - Keep `default` behavior explicit and backward compatible.

2. Split GPT-SoVITS Settings selection in the existing route card.
   - For `tts_primary` with a GPT-SoVITS provider, render two selects:
     `GPT weight` and `SoVITS weight`.
   - Source the two option lists from the scanned local models. If the backend
     still returns combined options, derive unique GPT and SoVITS option lists
     in the frontend helper for this iteration.
   - Saving still writes `tts_primary.model` as `gpt | sovits` until a typed
     config migration is separately planned.
   - Keep non-GPT-SoVITS providers on the existing single model select.

3. Harden speech text selection before synthesis.
   - In `ja_only`, do not fall back to Chinese text for providers that will send
     `text_lang = "ja"`.
   - Prefer backend `voice_text_ready` when present and validated.
   - If no valid speech text exists, finish the visual turn without calling TTS
     and show a concise recoverable notice only when useful.
   - For GPT-SoVITS Chinese speech mode, send Chinese text with Chinese language
     semantics rather than Japanese semantics.

4. Add backend request validation and clearer provider errors.
   - Before calling GPT-SoVITS, reject empty cleaned text with a structured
     `AppError` instead of calling `/tts`.
   - Preserve `/set_gpt_weights` and `/set_sovits_weights` response failures
     with status and body text.
   - Replace `error_for_status()` on `/tts` with explicit status handling that
     includes a bounded response body in the provider error.
   - Include provider, chosen language, text length, and selected weights in
     trace logs without leaking secrets.

5. Add focused tests.
   - Frontend helper tests for GPT-SoVITS combined model parsing/joining.
   - Frontend speech-selection tests for:
     - valid Japanese in `ja_only`,
     - Chinese-only text in `ja_only`,
     - Chinese text in `zh_only`,
     - bilingual mode.
   - Rust tests for GPT-SoVITS model split validation and error-body formatting
     if the existing test structure supports it without live services.

6. Update this planning record after implementation.
   - Fill `Result Record`.
   - Record real-run evidence or blocker.
   - Record Startup sync status.
   - Record commit subject.

## Verification Plan

Planned commands:

```text
cargo test -p elaina-core chinese_inside_ja_block -- --test-threads=1
cargo test -p elaina-core final_stream_voice_text -- --test-threads=1
cargo test -p elaina-core gpt_sovits -- --test-threads=1
npm --prefix Web run build
cargo check --workspace
```

Adjust the targeted Rust test filter if new test names differ.

Real-run plan:

```text
1. Start or confirm the configured GPT-SoVITS service is online for the selected provider.
2. Open the app Settings surface.
3. Select GPT-SoVITS-V2ProPlus.
4. Confirm Settings displays separate GPT and SoVITS weight selectors.
5. Pick a known local GPT/SoVITS weight pair and save settings.
6. Send a normal dialogue prompt that produces Japanese voice text.
7. Confirm speech synthesis succeeds and the generated wav plays.
8. Force or simulate a Chinese-only voice-text case in ja_only mode.
9. Confirm the app does not call GPT-SoVITS with Chinese text as ja and does not show the old generic HTTP 400 toast.
10. Trigger a known bad GPT-SoVITS request only if safe, and confirm the UI/logs preserve the provider response body.
```

If the full Tauri app cannot be run in the environment, record the blocker and
run the narrowest available local smoke command against `service.tts` and the
running GPT-SoVITS endpoint.

## Rollback / Follow-up Risks

- Existing configs with a manually edited combined model string must keep
  loading after the UI split.
- `default` model selection must remain safe for users who have no local
  custom weights.
- Deriving two selects from combined options can become unwieldy if many GPT
  and SoVITS combinations exist; a future backend `tts_models` payload may need
  typed provider metadata.
- GPT-SoVITS V4 may have different language or sample-step requirements; if V4
  local weights are incomplete, record the status instead of blocking V2ProPlus.
- Richer provider errors may expose local file names in logs and UI notices;
  keep details useful but bounded.
- This plan does not migrate the persisted config schema, so a future schema
  cleanup may still be desirable.

## Result Record

Changed:

- `Web/src/Service/tts.ts` — Added `isGptSovitsProvider`, `parseGptSovitsModel`,
  `joinGptSovitsModel`, `gptWeightOptions`, `sovitsWeightOptions` helpers and
  `GptSovitsWeights` interface.
- `Web/src/Service/dialogue.ts` — In `ja_only` mode with GPT-SoVITS providers,
  `currentSpeechText` no longer falls back to Chinese text, preventing the
  `text_lang = "ja"` / Chinese text mismatch that caused HTTP 400.
- `Web/src/UI/Settings/SettingsTabGeneral.tsx` — Added `GptSovitsRouteCard`
  component that renders separate GPT weight and SoVITS weight selects when the
  active TTS provider is GPT-SoVITS. Route rendering conditionally selects
  between `RouteCard` and `GptSovitsRouteCard`.
- `Web/src/App.tsx` — `finishDialogueTurn` now skips TTS invocation when
  GPT-SoVITS is in `ja_only` mode and the speech text contains no Japanese
  kana, preventing invalid synthesis requests.
- `crates/core/src/service/speech/tts_providers.rs` — `synthesize_gpt_sovits`
  now rejects empty/non-speakable text with a structured `AppError::Api`
  before calling the external service. Weight switching responses
  (`/set_gpt_weights`, `/set_sovits_weights`) are checked for HTTP errors
  with warning-level trace logs. The `/tts` response handling replaces
  `error_for_status()` with explicit status checking that preserves a bounded
  response body (up to 500 chars) in the error message. Added request-level
  trace logging with provider, language, text length, and weight info.
  Simplified port selection with a single `port` variable.
- `crates/core/src/service/speech/tts.rs` — Added 12 new unit tests covering
  provider normalization (6), text validation (5), and model string
  parsing (2), plus `strip_inner_voice` tests (3).

Verified:

- `cargo check --workspace` — compiles with no new warnings.
- `cargo test -p elaina-core` — 16 new GPT-SoVITS-related tests all pass;
  pre-existing test failure in `bootstrap.rs` is unrelated to this change.
- `npm --prefix Web run build` — TypeScript compilation, 6 boundary check
  scripts, and Vite production build all pass.

Real-run result:

- Pending local Tauri app run with live GPT-SoVITS service. Automated gates
  pass. Manual verification plan (steps 1–10 in Verification Plan section)
  should be executed when a full Tauri environment is available.

Startup sync result:

- Not applicable for this iteration; no Windows Tauri build was performed.

Problems encountered:

- None. All edits compiled and tested cleanly on first attempt.

Remaining risks/follow-up:

- V4 weight completeness: V4 local weights should be verified before exposing
  V4 symmetrically with V2ProPlus in production.
- Config schema migration: The persisted `tts_primary.model` still uses the
  combined `"gpt | sovits"` string format. A future typed config migration
  would provide cleaner separation.
- Frontend test infrastructure: The Web project has no test runner (vitest/jest).
  Frontend helper logic is covered by TypeScript type checking and the
  production build gate. A future addition of vitest would allow proper unit
  tests for the GPT-SoVITS model helpers and speech text selection.
- `TtsGptSovits` registered provider object is still hardcoded to
  `"gpt-sovits-v2proplus"`. V4 can only be reached through the direct fallback
  path in `tts.rs`. A future iteration could register a separate V4 provider
  object.
- Richer provider errors may expose local weight file names in logs; the
  bounded response body (500 chars) limits exposure but does not eliminate it.

Commit:

- Pending. Awaiting explicit commit instruction. → `9bc516e`
