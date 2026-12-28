# Theater SPreset & Preset-Level TavernHelper Runtime Plan

Status: Active — Phase 1 Complete; Phase 2 Deferred (2026-12-29).

## Goal

Enable Elaina VN Theater (`《妮可冒险谭》`) to execute modern SillyTavern preset extensions — specifically **`extensions.SPreset`** (request rewriting, virtual `ToolBindings`, streaming `OutputPreprocessing` / `toolCallFormatter`, and `ChatSquash`) and **preset-level `extensions.tavern_helper.scripts`** (lifecycle event hooks and headless automation) — inside a **strictly isolated V8 sandbox** without ever injecting third-party scripts into the Tauri main WebView (`window.top`) or loading remote `inject.js` URLs.

## Motivation & Measured Preset Audit

Auditing real SillyTavern presets currently used with Theater (local third-party preset corpus):

| Preset | Size / Prompts | `regex_scripts` | `SPreset` | `tavern_helper.scripts` | Gap Today |
|---|---|---|---|---|---|
| `Ny-Gemini-1.4.6_SogonSigon.json` | 1.51 MB / 104 | 7 | None | None | Fully supported today |
| `Meowssiah-2.1.9-3.json` | 729 KB / 56 | 8 | `FinalRequestProcessing` (126 KB), `ToolBindings` (`soliumbra_reply`), `OutputPreprocessing` + `toolCallFormatter` (7.2 KB), `ForcedPostProcessing` | 2 scripts (0.7 KB remote loader + 235 KB console UI) | Core anti-routing / tool-call jailbreak & output formatter do not run |
| `TRANS-AM-v1.4.1.2.json` | 2.56 MB / 107 | 23 | None | 6 scripts (~1.92 MB): comm kernel (1.22 MB), console (606 KB), history summary window (48 KB), auto-continue (7.2 KB), decision draw (21.6 KB), relation renderer (18.6 KB) | Lifecycle hooks (`CHAT_COMPLETION_PROMPT_READY`, `GENERATION_*`, `CHAT_CHANGED`) and `TavernHelper` preset/chat/worldbook/generate APIs do not run |

## Security & Runtime Architecture Decision

1. **V8 Sandbox Execution (not `boa_engine`, not `window.top`)**:
   - `FinalRequestProcessing` (126 KB ES2022 async JS), `OutputPreprocessing` (uses RegExp lookbehind `(?<!...)`), and `TRANS-AM` kernel (1.22 MB) require full V8 ES2022+ semantics and performance.
   - All preset scripts execute inside a dedicated **cross-origin `elaina-sandbox` hidden worker/iframe** (`sandbox="allow-scripts"`), with **zero access** to Tauri IPC, local filesystem, or the main React window (`window.top`).
   - Remote `<script src="https://...">` injection stubs (e.g., `SPreset` external `inject.js` loader) are **never executed**; Elaina provides the native local `SPreset` & `TavernHelper` runtime contract directly.
2. **Per-Preset Isolated Storage (`presetStorage`)**:
   - Each preset receives a persisted JSON key-value map (stored under `Data/Theater/preset_storage/<preset_id>.json`) exposed as a sandboxed `localStorage` shim inside the preset runtime, allowing preset settings and ledgers (e.g., `CatGod_Oracle_State`) to persist cleanly across restarts without touching host WebView storage.
3. **Two-Phase Turn Orchestration (Rust Core <-> Frontend Sandbox RPC)**:
   - Keep `elaina-core` free of browser/WebView dependencies and preserve cross-platform Rust boundaries:
     - **Option A (preferred for Phase 1)**: Introduce a backend turn hook protocol where `TheaterManager` emits a correlated `preset_hook_request` event (or splits `send_turn` / `continue_node` into `prepare_request` -> sandbox `FinalRequestProcessing` -> `execute_prepared_request`, with streaming `tool_call_delta` events formatted through sandbox `OutputPreprocessing` / `toolCallFormatter`).
     - Wait/timeout safeguard: every sandbox script invocation is bounded by an explicit timeout (default `8s` for `FinalRequestProcessing`, `1.5s` for `OutputPreprocessing`) and respects the session `TheaterCancelToken` so a buggy script can never hang a turn.

## Phased Delivery Plan

### Phase 1: `SPreset` Core Request / Tool / Output Pipeline (Unlocks `Meowssiah 2.1.9` & all SPreset presets)

Scope:
1. **Schema & Importer (`crates/core/src/domain/stage/codex.rs`, `crates/core/src/service/performance/preset_importer.rs`)**:
   - Add typed `TheaterSPresetConfig` on `TheaterPreset` (`#[serde(default, skip_serializing_if = "Option::is_none")]`):
     - `chat_squash`: `enabled`, `role`, `user_prefix`, `user_suffix`, `char_prefix`, `char_suffix`, `stop_string`, `enable_stop_string`, `squashed_separator_string`, etc.
     - `tool_bindings`: `BTreeMap<String, SPresetToolBinding>` (`enabled`, `name`, `description`, `parameters`, `code`, `stealth`).
     - `final_request_processing`: `enabled`, `script`.
     - `output_preprocessing`: `enabled`, `script`, `consume_tool_calls`, `tool_call_formatter: { enabled, script }`.
     - `forced_post_processing`: `enabled`, `mode`.
   - Preserve `extensions.SPreset` during `import_sillytavern_preset_json` (and native `TheaterPreset` round-trip).
   - Add `preset_storage` persistence (`Data/Theater/preset_storage/<preset_id>.json`) in `TheaterManager` with read/write commands.
2. **Provider Client Request Pass-Through & Tool-Call Streaming (`crates/core/src/infra/providers/openai_compat_client.rs`, `protocol.rs`)**:
   - Add `TheaterRequestOverrides` (optional `tools`, `tool_choice`, `tool_config`, `response_format`, `json_schema`, `reasoning_effort`, plus passthrough of per-message `tool_calls`, `tool_call_id`, `name`, `extra_content`, `thought_signature` / `thoughtSignature`).
   - Ensure `protocol.rs` forwards `tools`, `tool_choice`, `toolConfig`, `reasoning_effort`, and `extra_content` / `thought_signature` accurately for both `OpenaiChat` and native `Gemini` / `VertexAi` / `Anthropic`.
   - Aggregate `ChatStreamEvent::ToolCallDelta` (both streaming partial JSON arguments and final assembled tool calls) in `TheaterManager::send_turn_with_parent` & `continue_node` (and extract `message.tool_calls` in `chat_raw_messages_once`).
3. **Isolated `elaina-sandbox` SPreset Host (`Web/src/Sandbox/presetRuntime.ts`, `Web/src/Service/theaterPresetRuntimeHost.ts`)**:
   - Spin up a lazy, persistent hidden `elaina-sandbox` iframe dedicated to the active preset (recycled on preset switch or Theater close).
   - Expose two strict RPC operations:
     - `runFinalRequestProcessing({ presetId, request, storage, context })` -> returns `{ request, storageMutations, telemetry, warnings }`.
     - `runOutputPreprocessing({ presetId, calls, buffer, final, state })` -> runs `toolCallFormatter({ calls, defaultText })` (when `consumeToolCalls` is enabled and `calls.length > 0`, falling back cleanly on external-tool passthrough throws) + `OutputPreprocessing.script({ buffer, final, state })` -> returns `{ output, state, consumedToolCalls }`.
   - Wire into `TheaterWindow.tsx` + `TheaterManager` turn lifecycle (including `theater_preview_prompt` so users can inspect the post-`FinalRequestProcessing` payload in Codex Preview!).
4. **Codex Visibility & Safety Controls (`Web/src/UI/Theater/TheaterCodexView.tsx`)**:
   - Display detected `SPreset` capabilities on the preset card (`FinalRequestProcessing`, `ToolBindings`, `OutputPreprocessing`, `ChatSquash`) with an explicit per-preset enable toggle (`spresetEnabled`, default on when imported with active SPreset scripts, one-click bypass for debugging).

Verification (Phase 1):
- Unit tests in `elaina-core`:
  - `import_sillytavern_preset_json` preserves `SPreset` fields from a synthetic `Meowssiah`-shaped fixture (no external user path hard-coded in tests).
  - `protocol.rs` preserves `tools`, `tool_choice`, `toolConfig`, `reasoning_effort`, and message `tool_calls` / `extra_content` across `OpenaiChat` and `Gemini`/`VertexAi`.
  - `TheaterManager` aggregates `ChatStreamEvent::ToolCallDelta` cleanly and honors `TheaterCancelToken` during preset hook wait.
- Headless Playwright / Node sandbox verification executing `FinalRequestProcessing` + `toolCallFormatter` + `OutputPreprocessing` inside `elaina-sandbox` on a fixture matching `Meowssiah-2.1.9-3.json` contract.
- Full `npm run build` (all 14 gates + `vite build`) + `check-theater-stage.mjs` + `deploy-debug.ps1 -NoRestart -SkipWeb`.

### Phase 2: Headless Preset-Level `TavernHelper` Lifecycle Runtime (Unlocks `TRANS-AM` automation & general JS-Slash-Runner preset scripts)

Scope:
1. **Importer & Schema (`codex.rs`, `preset_importer.rs`)**:
   - Preserve `extensions.tavern_helper.scripts` (id, name, enabled, content) and `extensions.tavern_helper.variables` on `TheaterPreset`, automatically skipping known remote loader stubs (`injectScript(...https://...)`) with an informational notice.
2. **Headless Preset Script Host (`Web/src/Sandbox/presetRuntime.ts` & `Web/src/Service/theaterPresetRuntimeHost.ts`)**:
   - Implement preset-level `eventOn` / `eventOnce` / `eventMakeFirst` / `eventMakeLast` / `eventEmit` supporting:
     - `CHAT_COMPLETION_PROMPT_READY` (pre-send message interception),
     - `GENERATION_STARTED`, `GENERATION_ENDED`, `GENERATION_STOPPED`,
     - `CHAT_CHANGED`.
   - Implement core global & `TavernHelper` APIs backed by existing `theaterApi` / `TavernBridge` RPC:
     - `getPreset` / `replacePreset` / `updatePresetWith` / `getPresetNames`,
     - `getChatMessages` / `setChatMessages` / `createChatMessages`,
     - `getWorldbook` / `getWorldbookNames` / `getCharWorldbookNames`,
     - `getVariables` / `replaceVariables` / `insertOrAssignVariables`,
     - `generate` / `generateRaw` (routed through bounded backend helper LLM call respecting `TheaterCancelToken`),
     - `SillyTavern.getContext()` minimal compatible snapshot + `toastr` routed to Theater notice banner.
3. **Per-Script Enable Toggles & Diagnostics**:
   - Allow enabling/disabling individual `tavern_helper.scripts` inside Codex Preset editor and surface script errors / missing API calls in the Codex diagnostics drawer without crashing Theater.

Verification (Phase 2):
- Unit + sandbox integration tests for `CHAT_COMPLETION_PROMPT_READY` message mutation, `GENERATION_ENDED` auto-continue trigger, and `generateRaw` cancellation.
- Smoke verification against `TRANS-AM` non-DOM scripts (`缺结尾标签自动继续`, `独立决策抽签`, and `通信内核` prompt-ready hook).

### Phase 3: Sandboxed Preset Console Drawer & Config Persistence (Optional / On-Demand)

Scope:
- Add a dedicated "预设控制台" slide-over drawer in `TheaterWindow` hosting UI-oriented preset scripts (e.g., `Meowssiah` Cat Oracle Console, `TRANS-AM` Console) inside an isolated `elaina-sandbox` iframe with `getButtonEvent` registration and synced `presetStorage` (`localStorage` shim) + `replacePreset` bridge, plus a native fallback JSON/key-value config editor for headless presets.

## Affected Surfaces

- `elaina-rs/crates/core/src/domain/stage/codex.rs`
- `elaina-rs/crates/core/src/service/performance/{preset_importer.rs,prompt_assembler.rs}`
- `elaina-rs/crates/core/src/infra/providers/{openai_compat_client.rs,openai_compat_client/protocol.rs,openai_stream.rs}`
- `elaina-rs/crates/core/src/runtime/theater/**`
- `elaina-rs/Web/src/Sandbox/{presetRuntime.ts,tavernBridge.ts,diagnostics.ts}`
- `elaina-rs/Web/src/Service/{commandBus.ts,theaterApi.ts,theaterPresetRuntimeHost.ts}`
- `elaina-rs/Web/src/UI/Theater/{TheaterWindow.tsx,TheaterCodexView.tsx,Codex/*}`
- `elaina-rs/Docs/STATUS.md`
- `elaina-rs/Docs/programs/THEATER_SPRESET_AND_TAVERN_HELPER_RUNTIME_PLAN.md`

## Path & OS Compatibility Check

- All preset storage files resolve under runtime-discovered `Data/Theater/preset_storage/` via `PathBuf::join` with sanitized IDs.
- Sandbox execution uses the existing cross-platform `elaina-sandbox` custom protocol (`elaina-sandbox://` / `http://elaina-sandbox.localhost`) with zero Windows-only APIs.

## Rollback & Risk Notes

- Every preset's `SPreset` and `tavern_helper.scripts` execution has a per-preset master toggle; disabling it immediately reverts the preset to pure `prompts[] + regex_scripts` assembly with zero data loss.
- Because `FinalRequestProcessing` can rewrite arbitrary provider request fields (`tools`, `tool_choice`, `extra_content`, `thought_signature`), Codex Prompt Preview must display both pre-hook and post-hook payloads to keep debugging transparent.

## Phase 1 Results

- **Status**: Phase 1 (`extensions.SPreset` Core Pipeline + Split Preset Persistence + Isolated `elaina-sandbox` V8 Runtime + Codex/Theater UI Upgrades) implemented, verified, and deployed to `Startup/`. Phase 2 (`tavern_helper.scripts` runtime for presets such as `TRANS-AM-v1.4.1.2.json`) remains deferred by design.
- **Code Delivered**:
  - **Rust Domain & Importer**: `crates/core/src/domain/stage/codex.rs`, `crates/core/src/domain/stage/mod.rs`, `crates/core/src/service/performance/preset_importer.rs` — added `TheaterSPresetConfig` (`chatSquash`, `toolBindings`, `finalRequestProcessing`, `outputPreprocessing`, `forcedPostProcessing`) + `spresetEnabled` toggle; preserved `extensions.SPreset` during SillyTavern preset import.
  - **Split Persistence & Isolated Preset Storage**: `crates/core/src/runtime/theater.rs` — split full preset payloads into `Data/Theater/presets/<id>.json` (keeping `catalog_meta.json` compact with backward-compatible automatic migration from legacy inline `meta.presets`) and added per-preset isolated storage `Data/Theater/preset_storage/<id>.json` (`theater_preset_storage` / `theater_set_preset_storage`).
  - **Provider Protocol & Turn Prepare/Finalize**: `crates/core/src/infra/providers/openai_compat_client.rs`, `crates/core/src/infra/providers/openai_compat_client/protocol.rs`, `crates/core/src/runtime/theater.rs` — added `TheaterRequestExtras` (`tools`, `tool_choice`, `toolConfig`, `response_format`, `json_schema`, `reasoning_effort`, `stop`), Gemini/Vertex `thoughtSignature` pass-through on text and `functionCall` parts, streaming `tool_call_delta` event throttling, and `theater_prepare_turn` / `theater_finalize_turn` plus optional `preparedRequest` / `storageMutations` / `deferOutputPreprocess` overrides on `send_turn`, `regenerate_node`, and `continue_node`.
  - **Isolated `elaina-sandbox` V8 SPreset Runtime & Host Bridge**: `Web/src/Sandbox/presetRuntime.ts`, `Web/src/Sandbox/bridgeEntry.ts`, `Web/src/Service/theaterPresetRuntimeHost.ts`, `Web/src/Service/commandBus.ts`, `Web/src/Service/theaterApi.ts` — lazy `0x0` hidden `elaina-sandbox` iframe (`?mode=preset`) with Tauri globals neutralized, virtual `localStorage`/`sessionStorage` dirty-tracking, `CatGodOracle` state hydration, virtual `window`/`top`/`parent` proxy, expression/script cache, and normalized flattened+nested tool-call arguments.
  - **Theater & Codex UI Upgrades**: `Web/src/UI/Theater/TheaterWindow.tsx`, `Web/src/UI/Theater/TheaterCodexView.tsx` — added Theater top-bar `✦ SPreset` status badge and live stage indicators (`preparing` / `streaming_tool` / `finalizing`), Codex preset list capability badges, 3rd preset sub-tab `SPreset 扩展` (master toggle, 4 module control cards with read-only script inspection, `CatGod_Oracle_State` visual quick controls + JSON `presetStorage` editor), and Dual-View Prompt Inspector (`原始槽位装配` vs `SPreset 最终发包`).
- **Verification**:
  - `cargo test -p elaina-core --lib "runtime::theater"` + `"infra::providers::openai_compat_client::protocol"` + `"service::performance::preset_importer"` — PASS (including new `spreset_import_split_presets_storage_and_tool_call_accumulator_work` test).
  - `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-tauri --lib` — PASS (`31 passed; 0 failed`).
  - `npm run build` (`tsc` + all 14 repository gates + `vite build`) — PASS (`dist/assets/presetRuntime-*.js` `7.23 kB` gzip `2.97 kB`).
  - `node Web/scripts/check-theater-stage.mjs` — PASS.
  - Headless Node E2E smoke test against real `Meowssiah-2.1.9-3.json` (`122.5 KB` `FinalRequestProcessing`, `soliumbra_reply` `ToolBindings`, `6.3 KB` `toolCallFormatter`, `OutputPreprocessing.script`) — PASS after fixing two real-world compatibility issues discovered during the test: (1) stripping trailing `;` on arrow-function scripts before expression wrapping, and (2) normalizing `calls[]` to carry both top-level `{ name, arguments }` and nested `{ function: { name, arguments } }`.
- **Startup Sync**:
  - Deployed via `scripts/deploy-debug.ps1 -NoRestart -SkipWeb`.
  - Artifact: `Startup/elaina-tauri-debug.exe` (`59,782,144` bytes / `57.0 MB`, SHA-256: `115CA2BD32D2279C4A05E60E36642F214080131E5EE412202FFD6DF6E228FD13`).
  - Hotfixes included:
    1. Aligned `theaterPresetRuntimeHost.ts` iframe `sandbox` attribute (`allow-scripts allow-same-origin` on cross-origin `elaina-sandbox`, `allow-scripts` + `"null"` `expectedOrigin` in dev fallback) and added `this.dispose()` on boot timeout so ES module scripts (`bridge.js` + `presetRuntime-*.js`) satisfy `CORP: same-origin` and postMessage origin pinning succeeds.
    2. Extended `theaterRichText.ts` `tokenizeMarkdownSegment` to tolerate cross-paired CJK dialogue quotes (`「...”` / `「..."` and `“...」` / `“..."` with balanced inner quotes) without breaking standard nested quotes (`「他说“好”就走了」`), locked with regression assertions in `Web/scripts/check-theater-stage.mjs`.
    3. Enabled `ChatStreamEvent::ToolCallDelta` decoding in `crates/core/src/infra/providers/openai_compat_client/protocol/streaming.rs` (`Decoder::new_with_tools`) when Theater requests supply `tools` (e.g., SPreset `soliumbra_reply` on native Vertex AI, Gemini, Anthropic, OpenAI Responses, and Ollama streams), while preserving strict rejection when `allow_tool_calls == false`.
    4. Added DeepSeek / non-Gemini OpenAI-compat SPreset compatibility in `crates/core/src/infra/providers/openai_compat_client/protocol.rs` and `openai_compat_client.rs`: automatically populates `reasoning_content` (and empty `content` when absent) on `assistant` tool-call turns for DeepSeek thinking models, strips Gemini-only `toolConfig`/`thoughtSignature`/`extra_content` on non-Gemini targets (while preserving them for Gemini OpenAI-compat relays), and retries once with `tool_choice: "auto"` if a thinking-mode provider rejects `tool_choice: "required"`.
- **Remaining Risks / Unverified Live Boundary**:
  - Live desktop WebView2 GUI rendering and live upstream Gemini/OpenAI API round-trip with `Meowssiah-2.1.9-3.json` require interactive launch by the user (`-NoRestart` kept active desktop undisturbed).
  - `tavern_helper.scripts` (e.g., `TRANS-AM-v1.4.1.2.json`) and remote `inject.js` scripts remain intentionally disabled until Phase 2.
- **Commit**: Pending user review / workspace commit.
