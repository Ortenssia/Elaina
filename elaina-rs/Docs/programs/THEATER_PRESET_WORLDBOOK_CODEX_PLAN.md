# Theater Preset, Worldbook, Regex & Codex Plan

Scope:
Design and implement a full SillyTavern-compatible Theater prompt orchestration stack, sampling parameter overrides, standalone + card-bound Worldbook (Lorebook) management, stateful CBS variable macros, regex script pipeline, and a dual-surface sunlit cotton-rag parchment Grimoire editor (`藏书阁` inside `TheaterWindow` plus synchronized configuration access inside `SettingsPanel` `星相仪`).

Affected surfaces:
- Rust core domain & services:
  - `elaina-rs/crates/core/src/domain/stage/character.rs`
  - `elaina-rs/crates/core/src/domain/stage/lorebook.rs`
  - `elaina-rs/crates/core/src/domain/stage/mod.rs`
  - `elaina-rs/crates/core/src/service/performance/cbs_macros.rs`
  - `elaina-rs/crates/core/src/service/performance/chara_card.rs`
  - `elaina-rs/crates/core/src/service/performance/lorebook_retriever.rs`
  - `elaina-rs/crates/core/src/service/performance/regex_engine.rs` (new)
  - `elaina-rs/crates/core/src/service/performance/preset_importer.rs` (new)
  - `elaina-rs/crates/core/src/service/performance/prompt_assembler.rs` (new)
  - `elaina-rs/crates/core/src/service/performance/mod.rs`
  - `elaina-rs/crates/core/src/infra/providers/openai_compat_client.rs`
  - `elaina-rs/crates/core/src/runtime/theater.rs`
- Web frontend:
  - `elaina-rs/Web/src/Service/commandBus.ts`
  - `elaina-rs/Web/src/Service/theaterApi.ts`
  - `elaina-rs/Web/src/UI/Theater/TheaterCodexView.tsx` (new)
  - `elaina-rs/Web/src/UI/Theater/TheaterWindow.tsx`
  - `elaina-rs/Web/src/UI/Theater/TheaterFolio.css`
  - `elaina-rs/Web/src/UI/Settings/SettingsTabTheaterCodex.tsx` (new)
  - `elaina-rs/Web/src/UI/Settings/useNavigationConfig.ts`
  - `elaina-rs/Web/src/UI/Settings/SettingsIcons.tsx`
  - `elaina-rs/Web/src/UI/SettingsPanel.tsx`
  - `elaina-rs/Web/src/Service/settingsTypes.ts`

Path/OS compatibility check:
- All catalog, preset, worldbook, and regex persistence stays inside existing `TheaterManager` relative data roots (`theater/catalog.json` via runtime path helpers). No hard-coded OS paths or platform-specific syscalls are introduced.
- Imported SillyTavern preset/worldbook files are passed as UTF-8 text or bounded byte arrays through the existing command bus; regex execution uses bounded Rust `regex::RegexBuilder::size_limit`.

Implementation steps:
1. Domain model & macro upgrades:
   - Extend `LorebookEntry` with `name`, `position` (`before_char`, `after_char`, `at_depth`), `order`, `depth`, `role`, `recursive`, `case_sensitive`, `match_whole_words` (with serde defaults for backward compatibility).
   - Add `Worldbook`, `RegexScript`, `PromptBlock`, `SamplingParams`, `OutputProtocolMode` (`direct_narrative` | `director_ndjson`), `RoleMergeStrategy`, `TheaterPreset`, and `PromptAssemblyTrace`.
   - Extend `CharacterCard` with `regex_scripts` (parsed from `data.extensions.regex_scripts` in `chara_card.rs`).
   - Extend `cbs_macros.rs` with stateful session/global variable macros (`{{setvar}}`, `{{getvar}}`, `{{addvar}}`, `{{incvar}}`, `{{decvar}}`, `{{setglobalvar}}`, `{{getglobalvar}}`) and convenience macros (`{{time}}`, `{{date}}`, `{{lastUserMessage}}`, `{{lastCharMessage}}`, `{{newline}}`, `{{trim}}`).
2. Engines & importers:
   - Build `regex_engine.rs` for bounded JS-style `/pattern/flags` script replacement at `user_input`, `ai_output`, and `prompt_only` stages.
   - Build `preset_importer.rs` for SillyTavern Chat Completion Preset JSON import and SillyTavern World Info JSON import/export (supporting both V2 object-map and V3 array formats).
   - Upgrade `lorebook.rs` and `lorebook_retriever.rs` for multi-worldbook aggregation, recursive triggering (bounded depth), position/order sorting, whole-word/case-sensitive matching, and configurable per-worldbook semantic toggle & budget.
   - Build `prompt_assembler.rs` for true multi-turn `messages[]` construction from story-tree ancestor paths, marker expansion, `@D` in-chat depth injection, optional assistant prefill, role-merge strategy, context budget trimming, and diagnostic trace generation.
   - Add `DirectNarrative` output parser extracting optional `<stage .../>` / `<sparks>...</sparks>` metadata while preserving rich Markdown/HTML/status blocks and extracting dialogue for TTS.
3. Provider & runtime integration:
   - Add `ChatSamplingOverrides` and raw `messages[]` streaming support to `openai_compat_client.rs`.
   - Persist `presets`, `worldbooks`, `regex_scripts`, `active_preset_id`, `global_vars` in `TheaterCatalog` with built-in defaults (`酒馆叙事直出` default for imported cards and `视觉小说导演 (NDJSON)` for native companion theater).
   - Persist `preset_id`, `worldbook_ids`, `variables`, and `last_prompt_trace` on `TheaterSession`.
   - Expose read/write IPC actions for presets, worldbooks, regex scripts, session bindings, live trigger testing, and prompt assembly preview.
4. Frontend Codex (`藏书阁`) & Settings (`星相仪`) UI:
   - Add typed IPC wrappers in `commandBus.ts` and `theaterApi.ts`.
   - Build `TheaterCodexView.tsx` in the sunlit cotton-rag parchment Grimoire aesthetic with three sections: Narrative Presets & Prompt Stack (with SillyTavern JSON import, sampling controls, `@D` depth & prefill slots, and live Prompt Preview), Worldbooks (global + card-embedded + session mounting, JSON import/export, entry editor, live trigger test, and last-turn hit inspector), and Regex Scripts.
   - Integrate quick preset/worldbook switcher and hit-inspector access into `TheaterWindow.tsx` plus full `藏书阁` view toggle.
   - Add a `codex` chapter (`典籍卷轴`) in `SettingsPanel.tsx` (`星相仪`) reusing the Codex controls for global/default preset, worldbook, and regex management.

Verification:
- `cargo test -p elaina-core --lib theater`
- `cargo test -p elaina-core --lib lorebook`
- `cargo test -p elaina-core --lib cbs_macros`
- `cargo test -p elaina-core --lib regex_engine`
- `cargo test -p elaina-core --lib preset_importer`
- `cargo test -p elaina-core --lib prompt_assembler`
- `cargo check --workspace`
- `npm --prefix elaina-rs/Web run build`
- `node elaina-rs/Web/scripts/check-theater-stage.mjs`
- `node elaina-rs/Web/scripts/check-window-shell.mjs`
- `npm --prefix elaina-rs/Web run check:docs`
- Rendered Playwright checks (`check-loading-readiness.mjs`, `check-settings-appearance.mjs`).

Real-run plan:
- Rebuild debug Tauri binary via `elaina-rs/scripts/deploy-debug.ps1`, confirm clean startup and embedded frontend freshness, and verify persisted catalog upgrade + protocol integration via Rust runtime tests covering preset import, worldbook import, multi-turn prompt assembly, `@D` injection, variable macros, regex transforms, and direct narrative parsing.

Startup sync plan:
- Sync `elaina-rs/target/debug/elaina-tauri.exe` to repository-root `Startup/elaina-tauri-debug.exe` using `elaina-rs/scripts/deploy-debug.ps1` with SHA-256 verification.

Rollback/follow-up risks:
- All new serde fields use `#[serde(default)]` so existing `theater/catalog.json` files load cleanly without migration loss; rolling back safely ignores added fields if reverted before catalog rewrite.
- Assistant prefill behavior varies across third-party OpenAI-compatible proxies; `RoleMergeStrategy` and prefill fallback mode are user-configurable per preset.
- Complex SillyTavern regex scripts using PCRE lookaround (`(?=...)` / `(?<=...)`) are not supported by Rust's linear-time `regex` crate; unsupported patterns are reported cleanly in diagnostics without panicking or blocking turns.

## Execution Record
Changed:
- Rust domain & engines: added `domain/stage/codex.rs`, extended `LorebookEntry` & `CharacterCard` (`regex_scripts`, `position`, `order`, `depth`, `role`, `recursive`, `case_sensitive`, `match_whole_words`), upgraded `cbs_macros.rs` (local/global variable & convenience macros), upgraded `lorebook.rs` (bounded recursive trigger scan), and added `regex_engine.rs`, `preset_importer.rs`, and `prompt_assembler.rs` (true multi-turn `messages[]`, `@D` depth injection, role-merge strategies, optional Assistant Prefill, and `DirectNarrative` `<stage>`/`<sparks>` parser).
- Runtime & provider: added `chat_raw_messages_stream` with `SamplingParams` overrides in `openai_compat_client.rs`, persisted presets/worldbooks/regex/session variables/prompt traces in `runtime/theater.rs`, wired live `prose_delta` streaming for `DirectNarrative` mode, and added full IPC CRUD + `theater_preview_prompt` + `theater_test_worldbook`.
- Frontend: extended `commandBus.ts` & `theaterApi.ts`, built sunlit parchment `TheaterCodexView.tsx` (`藏书阁`: Presets / Worldbooks / Regex / Prompt & Hit Inspector), wired top bar & quick drawer controls in `TheaterWindow.tsx`, and added the synchronized `剧场藏书阁` (`codex`) chapter in `SettingsPanel.tsx` (`星相仪`).
Verified:
- `cargo test -p elaina-core --lib theater` / `performance::` / `domain::stage::lorebook` — PASS.
- `cargo check -p elaina-core` — PASS (0 warnings).
- `npm --prefix elaina-rs/Web run build` (all 14 gates + `vite build`) — PASS.
- `node elaina-rs/Web/scripts/check-theater-stage.mjs` — PASS.
- `npm --prefix elaina-rs/Web run check:docs` (169 links in 44 files) — PASS.
- Rendered Playwright checks (`check-settings-appearance.mjs`, `check-loading-readiness.mjs`, `check-window-controls-ui.mjs`) — PASS.
Real-run result:
- Debug Tauri binary rebuilt and verified via `elaina-rs/scripts/deploy-debug.ps1 -SkipWeb` (Windows); live desktop visual layout, interactive editing ergonomics, and live LLM provider response quality remain for user acceptance.
Startup sync:
- deployed (`Startup/elaina-tauri-debug.exe`, SHA-256 verified).
Remaining risks:
- PCRE lookaround regexes in imported SillyTavern `regex_scripts` are skipped safely with diagnostic warnings in `PromptAssemblyTrace`.
- Provider support for trailing `assistant` prefill varies across third-party APIs; presets can switch to `fallback_user_hint` when needed.
- Phase 2 UI ergonomics polish (verified & deployed):
  - Stretched Worldbook entry content textarea and Regex replacement textarea to fill remaining vertical space (`flex-1`), enlarged Preset prompt block textarea (`rows=8`, `resize-y`), enforced `colorScheme: "light"` + `accent-[#8E3535]` parchment-consistent checkboxes, kept import buttons single-line (`whitespace-nowrap`), and added first-line content snippets + char counts for untitled/constant worldbook entries.
- Phase 3 Results — Semantic Ink Typography & Worldbook Inline Glossing (verified & deployed):
  - Added `theaterTypography.ts` (4 curated parchment ink palettes, 10 high-contrast ink swatches + free color picker, base font size / line height, per-role bold/italic/underline/subtleBg/fontScale controls, `localStorage` persistence + cross-window sync), upgraded `theaterRichText.ts` (dialogue `“”`/`「」`/`""` with nested term/location/bold preservation, `『』` terms, `【】` locations & standalone scene-header banners, `《》` book titles, `*...*`/`（）` actions, and zero-token Worldbook keyword annotation), created shared `TheaterStyledRun.tsx` (pixel-identical rendering + sunlit parchment hover gloss card), added optional toggleable `blk_typography_guide` to `default_direct_narrative_preset()` in `codex.rs`, added the live-preview `墨韵排版` tab in `TheaterCodexView.tsx`, and wired live typography & Worldbook glossing into `TheaterWindow.tsx`.
  - Verified: semantic rich-text & worldbook gloss unit test (`PASS_RICHTEXT_SEMANTIC`), `cargo test -p elaina-core --lib theater` (8/8 passed), `npm --prefix elaina-rs/Web run build` (all 14 gates + `vite build`), `check-theater-stage.mjs`, Playwright `check-settings-appearance.mjs` & `check-loading-readiness.mjs`, and `deploy-debug.ps1` Startup sync (`Startup/elaina-tauri-debug.exe`, SHA-256 verified).
- Phase 4 Results — Script-Dialogue Inference, Frontispiece Left-Page Redesign, Model Switcher & Live Usage Ledger (verified & deployed):
  - Backend (`domain/stage/codex.rs`, `infra/providers/openai_compat_client.rs`, `runtime/theater.rs`):
    - Added `TheaterTurnMetrics` (`provider`, `model`, `prompt_tokens`, `completion_tokens`, `cached_tokens`, `cache_hit_ratio`, `ttft_ms`, `total_ms`, `tps`, `estimated_cost_usd`, `usage_estimated`) and `build_theater_turn_metrics` normalizing usage/cache fields across OpenAI/DeepSeek (`prompt_tokens_details.cached_tokens`, `prompt_cache_hit_tokens`), Anthropic (`cache_read_input_tokens`), and Gemini (`cachedContentTokenCount`), with reference USD pricing and character-based fallback estimation when usage chunks are absent.
    - Added `chat_raw_messages_event_stream` emitting both `ContentDelta` and `Usage(Value)` (attaching `stream_options: { include_usage: true }` for `OpenaiChat | AzureOpenai`, with automatic retry fallback if a strict proxy rejects `stream_options`).
    - Added per-session `provider_override` + `model_override` on `TheaterSession` (persisted via `theater_update_settings`) and persisted `metrics: Option<TheaterTurnMetrics>` on `TheaterTurn` for both `DirectNarrative` and `DirectorNdjson` execution paths.
  - Frontend (`commandBus.ts`, `theaterApi.ts`, `theaterTypography.ts`, `theaterRichText.ts`, `TheaterVendorLogo.tsx`, `TheaterWindow.tsx`, `TheaterCodexView.tsx`):
    - Added `inferActionDialogue: boolean` (default `true`) + `inferDialogueOutsideActions` so paragraphs combining `（动作）`/`*动作*` with unquoted spoken prose (and no explicit quotation marks) render the spoken prose with the `dialogue` ink style.
    - Redesigned the Left Folio Frontispiece with an engraved upper-arch title plate (scene rubric, speaker/character name, mood seal) and a compact parchment lower `[STATUS]` / character dossier panel (`showLeftStatusPanel`, defaulting to left-page status display to free the right prose column).
    - Added `TheaterVendorLogo.tsx` (engraved inline SVG emblems for DeepSeek, Anthropic, Google/Gemini, OpenAI, Qwen, Zhipu, Ollama, and generic star), a clickable top-bar per-session model switcher dropdown reading `RuntimeConfig.providers` + `ModelCatalogSnapshot` (with manual model ID input and one-click reset to global primary model), and a quiet bottom-bar token/cache/TPS/cost ledger + clickable popover (current turn breakdown + cumulative session totals).
    - Added display toggles (`inferActionDialogue`, `showModelLogo`, `showMetricsFooter`, `showLeftStatusPanel`, `currencyUnit`) inside `藏书阁 -> 墨韵排版`.
  - Verified:
    - Scratch unit test (`test_rich_text_semantic.mjs`: `PASS_SCRIPT_DIALOGUE_AND_GLOSS runs1=14 runs2=6`) — PASS.
    - `cargo test -p elaina-core --lib theater` (8 passed, 0 failed, covering `provider_override`/`model_override` and `build_theater_turn_metrics`) — PASS.
    - `node elaina-rs/Web/scripts/check-theater-stage.mjs` — PASS.
    - `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1` (all 14 frontend gates, `tsc`, `vite build`, `cargo build -p elaina-tauri`, and Startup sync to `Startup/elaina-tauri-debug.exe`, SHA-256 `69CE459BBE30710166839F171B1158E1B5B5B4BC46F1180C1022F15C3836BA0D`) — PASS.
    - Rendered Playwright checks (`check-settings-appearance.mjs`, `check-loading-readiness.mjs` 13/13, `check-window-controls-ui.mjs`) — PASS.
  - Remaining risks:
    - Real SSE usage/cache field accuracy depends on each upstream third-party relay's compliance with `stream_options.include_usage`; relays that omit usage fall back cleanly to `~估算` indicators.
    - Per-model custom price overrides (`customPricing` in `theaterTypography.ts`) are wired in calculation logic but currently use built-in reference USD rates until per-model price inputs are requested in UI.
- Phase 5 Results — Smooth Streaming, Expanded Reading Area, End-of-Page + Quick-Drawer Choices, Nested Parens & Quill-Touch Foley (verified & deployed):
  - Changed:
    - Streaming smoothness (`runtime/theater.rs`, `TheaterWindow.tsx`): fixed `TheaterInkBleedText` resetting `typedLen` to `0` on every `prose_delta` by passing `isStreaming`, rendering streamed prose directly without resets, and tracking `streamedBeatKeyRef` so finalizing the same `beatKey` never replays from zero; switched streaming auto-scroll to near-bottom instant pinning (`scrollTop = scrollHeight`) instead of repeating `behavior: "smooth"` every chunk; tightened `DirectNarrative` `prose_delta` throttle from `65ms` to `40ms`.
    - Nested parentheses (`theaterRichText.ts`): upgraded action paren regex to support single-level nested `（...（...）...）` / `(...(...)...)` (including mixed fullwidth/halfwidth) so parenthetical narration with inline parentheticals (e.g. `（仅12%）`) stays `action` instead of triggering false bold script-dialogue inference.
    - Reading area & Plan A choice relocation (`TheaterFolio.css`, `TheaterWindow.tsx`): tightened outer padding (`p-2.5 gap-1.5`), top header bar, and right folio header (single-line rubric); narrowed left folio column from `clamp(260px, 34%, 380px)` to `clamp(224px, 26%, 295px)` and right padding from `pl-8 pr-6` to `pl-5 pr-4`; moved the 3 suggested choices into the bottom of the manuscript scroll stream (`✦ 续写灵感`) plus added a compact `灵感签(N)` quick popover button and relocated the Token/Cache/TPS/Cost ledger pill into the composer footer's left bar (uncluttering the narrower left footer); slimmed idle composer (`min-height: 34px`, auto-expanding to `82px`).
    - Tactile pen-on-paper focus SFX (`theaterFoley.ts`, `TheaterWindow.tsx`): added `playQuillTouch()` (two-layer filtered surface contact + dry paper-fiber settle noise, zero sine pitch-drop) and bound it to composer `onFocus`.
  - Verified:
    - Scratch rich-text unit test (`PASS_PHASE5_RICHTEXT nested=1 mixed=1 script=4 quoted=7`) — PASS.
    - `node elaina-rs/Web/scripts/check-theater-stage.mjs` — PASS.
    - `cargo test -p elaina-core --lib theater` (8 passed, 0 failed) — PASS.
    - `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1` (all 14 frontend gates, `tsc`, `vite build`, `cargo build -p elaina-tauri`, Startup sync to `Startup/elaina-tauri-debug.exe`, SHA-256 `1FFC5B8AB44385622CD4EE397254B6795D42968B6374D712B65F64F58B61E274`) — PASS.
    - Rendered Playwright checks (`check-settings-appearance.mjs`, `check-loading-readiness.mjs` 13/13, `check-window-controls-ui.mjs`) — PASS.
  - Remaining risks:
    - Live desktop visual balance of the slimmer left arch, streaming fluidity against real upstream relays, and subjective ear-check of `playQuillTouch()` remain for user desktop acceptance.
- Phase 6 Results — High-Refresh Framerate Pipeline & Zero-Flash Live2D Prewarming (verified & deployed):
  - Changed:
    - Native D3D11 Live2D stage (`crates/companion-stage/src/embedded.rs`): removed the double-pacing `thread::sleep(frame_budget - work)` after hardware VSync `Present(1, 0)` (which triggered Windows 15.625ms sleep overshoot / 30–44fps judder), keeping only a 4ms fallback yield when `Present` returns unblocked (<2ms); extended cold-boot outfit wait in `EmbeddedNativeStage::sync` from `1200ms` to `3500ms`.
    - Live2D prewarm & Canvas 2D refresh (`Web/src/components/MascotCanvas.tsx`, `Web/src/App.tsx`, `Web/src/UI/CompanionStage.tsx`): removed the 30fps (`1000 / 30`) idle cap in `MascotCanvas.tsx`; exported `prewarmMascotStage()` / `invalidateMascotPrewarmCache()` invoked from `App.tsx` as soon as backend `statusText === "ready"` behind `LoadingScreen` so `MascotCanvas` mounts with `loading = false` on frame 0; prevented `CompanionStage.tsx` from remounting `<MascotCanvas>` when `currentSkinPath` hydrates from `""` to the initial skin.
    - Theater high-refresh streaming & zero-reflow (`crates/core/src/runtime/theater.rs`, `Web/src/UI/Theater/theaterRichText.ts`, `Web/src/UI/Theater/BackdropStage.tsx`, `Web/src/UI/Theater/TheaterWindow.tsx`, `Web/src/UI/Theater/TheaterFolio.css`): tightened `DirectNarrative` `prose_delta` throttle from `40ms` to `16ms`; added a 60/120/144Hz `requestAnimationFrame` adaptive chase-buffer in `TheaterInkBleedText` (using `typedLenRef` for React 19 concurrent safety) to smooth bursty upstream relays; cached compiled Worldbook gloss `RegExp` matchers via `WeakMap`; wrapped `BackdropStage` in `React.memo` with native-refresh delta-time stepping; isolated `TheaterQuillComposer` textarea auto-resize to `[inputText]` and memoized `footerLeft` (eliminating per-delta layout reflow); added `contain: layout style; will-change: scroll-position` on `.theater-manuscript-leaf`.
  - Verified:
    - `PASS_PHASE5_RICHTEXT nested=1 mixed=1 script=4 quoted=7` — PASS.
    - `node elaina-rs/Web/scripts/check-theater-stage.mjs` — PASS.
    - `cargo test -p elaina-core --lib theater` (8/8 passed) — PASS.
    - `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1` (all 14 frontend gates, `tsc`, `vite build`, `cargo build -p elaina-tauri` + `elaina-companion-stage`, Startup sync to `Startup/elaina-tauri-debug.exe`, SHA-256 `07CA24DCE81B3C3EFACA7927194713C17BE0E4D95E9FC464634FF26392947AD4`) — PASS.
    - Rendered Playwright checks (`check-settings-appearance.mjs`, `check-loading-readiness.mjs` 13/13, `check-window-controls-ui.mjs`) — PASS.
  - Remaining risks:
    - High-refresh monitor (120/144Hz) hardware VSync smoothness and real cold-start Live2D transition timing remain for desktop verification.
- Phase 7 Results — Bronze Toolkit Emblem Menu, Inline Manuscript CG Card & Per-Model Profiles (verified & deployed):
  - Changed:
    - Rust backend (`domain/stage/codex.rs`, `domain/stage/mod.rs`, `infra/providers/openai_compat_client.rs`, `service/performance/preset_importer.rs`, `runtime/theater.rs`): added `TheaterModelProfile` + `apply_model_profile_to_preset` (`ModelProfile > Preset > Global` precedence for `max_tokens`, `temperature`, `top_p`, `top_k`, penalties, `context_budget_chars`, `thinking_mode`, `role_merge`, `prefill_mode`, `include_stream_usage`, display alias, vendor logo override, and custom per-1M-token USD/CNY pricing); persisted `model_profiles` in `TheaterCatalog` with `theater_save_model_profile` / `theater_delete_model_profile` IPC actions; persisted `cg_path` onto `session.story_nodes` in addition to `session.turns` so illustrations survive branch switching; raised default `SamplingParams::max_tokens` to `2400`.
    - Frontend API & Codex 6th tab (`commandBus.ts`, `theaterApi.ts`, `TheaterVendorLogo.tsx`, `theaterTypography.ts`, `TheaterCodexView.tsx`): added `TheaterModelProfile` types, `findMatchingModelProfile`, `saveModelProfile` / `deleteModelProfile`, logo override support, live custom-pricing cost resolution in `resolveTurnCostUsd`, and the `模型配置` tab in `藏书阁` (with quick-create from configured models, `2048`/`4096`/`8192` `max_tokens` shortcuts, protocol compatibility selectors, and USD/CNY relay pricing inputs).
    - Theater UI (`TheaterWindow.tsx`, `TheaterFolio.css`): replaced the 4-button left footer bar with an unobtrusive `28×28px` bronze medallion button opening the upward `卷轴器具匣` popover (audio/foley/autoplay toggles, CG painting/fullscreen, left-status/script-dialogue/ledger toggles, and quick jumps to `墨韵排版`/`模型配置`/`拼装透视`); embedded `displayedStageTurn.cgPath` permanently inside each manuscript page as a brass-framed `16:9` storybook illustration card clickable for full-screen preview with per-page regenerate; added model alias/logo override & `⚙ 专属配置` quick button inside the top-bar model switcher and `定制单价` inside the ledger popover.
  - Verified:
    - `node elaina-rs/Web/scripts/check-theater-stage.mjs` — PASS.
    - `cargo test -p elaina-core --lib theater` (8 passed, 0 failed — covering `TheaterModelProfile` persistence, preset override precedence, and custom CNY pricing) — PASS.
    - `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1` (all 14 frontend gates, `tsc`, `vite build` 2.28s, `cargo build -p elaina-tauri`, Startup sync to `Startup/elaina-tauri-debug.exe`, SHA-256 `A75343A8037DDD2EF90CB3176744ABD05E196567D05BB171299803E1B422BAB7`) — PASS.
    - Rendered Playwright checks (`check-settings-appearance.mjs`, `check-loading-readiness.mjs` 13/13, `check-window-controls-ui.mjs`) — PASS.
  - Remaining risks:
    - Desktop visual feel of the bronze medallion placement, inline CG card proportions with real generated images, and live relay `max_tokens` / custom pricing behavior remain for user acceptance.
- Phase 7.1 Results — Relocate Toolkit Pill Before Sparks, Clean Sliders Icon & Parameter Reference Guides (verified & deployed):
  - Changed:
    - `TheaterWindow.tsx`: removed the left-folio bottom-left floating button (restoring unobstructed portrait + status panel on the left folio) and placed the `器具` pill directly before `✦ 灵感签(N)` inside `composerFooterLeft`, using a clean 3-bar tuning sliders SVG icon and mutual-exclusion popovers (`toolkitMenuOpen` / `sparksPopoverOpen` / `metricsPopoverOpen`).
    - `TheaterCodexView.tsx`: added 4 one-click RP parameter style presets (`克制稳重`, `文采均衡（推荐）`, `戏剧张力`, `思考模型长文`) in `叙事预设`, plus inline range + recommended RP value micro-guides beneath every numeric sampling, context, and worldbook budget field in both `叙事预设` and `模型配置`.
  - Verified: `check-theater-stage.mjs`, `deploy-debug.ps1` (all 14 frontend gates, `tsc`, `vite build`, `cargo build -p elaina-tauri`, Startup sync to `Startup/elaina-tauri-debug.exe`, SHA-256 `3D7D74A87F9A28B6098361BBB04E6E81C27ACCD0453A69067E8FD5396F4E5ECE`), and Playwright rendered checks (`check-settings-appearance.mjs`, `check-loading-readiness.mjs` 13/13, `check-window-controls-ui.mjs`) — ALL PASS.
- Phase 7.2 Results — Unclosed / Truncated / Streaming Status Block Extraction (verified & deployed):
  - Changed: added Rule 5 in `extractTheaterStatusBlocks` (`theaterRichText.ts`) to extract trailing unclosed `[STATUS]` / `<status>` / ```` ```status ```` blocks so truncated output (or mid-stream opening tags) never leaks raw status text into prose and still updates the left status panel live.
  - Verified: `PASS_UNCLOSED_STATUS fields=7`, `check-theater-stage.mjs`, `deploy-debug.ps1` (all 14 frontend gates, `tsc`, `vite build`, `cargo build -p elaina-tauri`, Startup sync & relaunch, SHA-256 `54662ED4DAEB9F248D3E92E60D245E34A0AB3C4CC1483AB67A49494B1BC75E5F`) — ALL PASS.
- Phase 8 Results — Batch 1 RP Completeness (Thinking/CoT Foldout, In-Place Continue & Lookaround Regex Fallback, verified & deployed):
  - Changed:
    - Bounded `fancy-regex` fallback (`crates/core/Cargo.toml`, `service/performance/regex_engine.rs`): kept standard linear-time `regex` (`size_limit = 128 KB`) as primary path; added automatic fallback to `fancy_regex::RegexBuilder` (`backtrack_limit = 100_000`, `delegate_size_limit = 128 KB`) with inline `(?ims)` flags for SillyTavern scripts using PCRE lookaround (`(?<=...)` / `(?=...)`) or backreferences (`\1`), while invalid regex syntax still logs safe warnings.
    - Unified CoT / Thinking capture & isolation (`service/performance/prompt_assembler.rs`, `service/performance/mod.rs`, `runtime/theater.rs`, `theaterRichText.ts`, `theaterTypography.ts`, `TheaterWindow.tsx`, `TheaterCodexView.tsx`): added `extract_thinking_blocks` + `combine_thinking_texts` stripping closed and unclosed streaming `<think>` / `<thinking>` / `<thought>` blocks from prose and TTS extraction; captured SSE `ChatStreamEvent::ReasoningDelta` in `send_turn_with_parent` and `continue_node`, streaming `thinkingText` live on `prose_delta` and persisting `TheaterTurn.thinking_text: Option<String>` (excluded from `turns_to_history_pairs` so CoT is never re-injected into next-turn history); added collapsible sunlit-parchment `✦ 思绪折页` card above manuscript prose (auto-pulsing while reasoning streams, auto-collapsed once prose begins) with `showThinkingPanel` toggle in both `器具匣` and `墨韵排版`.
    - In-place Continue (`续写`) (`runtime/theater.rs`, `commandBus.ts`, `theaterApi.ts`, `TheaterWindow.tsx`): added `TheaterManager::continue_node` + `theater_continue_node` IPC action + `merge_continued_prose` (deduplicating CJK/ASCII seam overlap) + `merge_turn_metrics`; supports trailing `assistant` prefill continuation with automatic one-shot fallback to a `user` continuation anchor for strict proxies rejecting trailing assistant messages; streams `existing_prose + delta` smoothly and updates the existing `story_node` / `turn` in place; added `续写` button beside `润色` and `重演` in `TheaterWindow.tsx`.
  - Verified:
    - `cargo test -p elaina-core --lib "performance::"` (including lookaround/backreference regex fallback and closed/unclosed `<think>` extraction) — PASS.
    - `cargo test -p elaina-core --lib theater` (9/9 passed, including CJK seam deduplication and CoT history exclusion) — PASS.
    - Scratch rich-text unit test (`PASS_PHASE5_RICHTEXT` + `PASS_UNCLOSED_STATUS_AND_THINK fields=7`) — PASS.
    - `node elaina-rs/Web/scripts/check-theater-stage.mjs` — PASS.
    - `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1` (all 14 frontend gates, `tsc`, `vite build` 2.92s, `cargo build -p elaina-tauri`, Startup sync to `Startup/elaina-tauri-debug.exe`, SHA-256 `A78CC0E6D9B1CA5969274B07657877F8FCB0556EDF8A525BE27838D1C91787EF`) — PASS.
    - Rendered Playwright checks (`check-settings-appearance.mjs`, `check-loading-readiness.mjs` 13/13, `check-window-controls-ui.mjs`) — PASS.
  - Remaining risks:
    - Real upstream relay behavior for trailing `assistant` prefill continuation vs automatic `user` anchor fallback and live thinking-model streaming feel (e.g. DeepSeek R1 / Gemini Thinking / Claude Thinking) remain for desktop acceptance.
- Phase 9 Results — Batch 2 RP Completeness (User Persona, Author's Note @D & Long-Term Story Summary, verified & deployed):
  - Changed:
    - Domain & Prompt Assembler (`crates/core/src/domain/stage/codex.rs`, `domain/stage/mod.rs`, `service/performance/prompt_assembler.rs`): added `UserPersona` (`id`, `name`, `description`, `avatar_path`, `updated_at`), `default_user_persona()`, and `personaDescription` marker block in `default_direct_narrative_preset()`; extended `PromptAssemblyInput` with `user_persona_name`, `user_persona_description`, `story_summary`, `author_note`, `author_note_depth`, and `author_note_role`; injected CBS-expanded `personaDescription` into its preset marker slot (or before character context if absent), `story_summary` right before `chatHistory`, and `author_note` at `@D{depth}` with configurable role, all visible in `PromptAssemblyTrace`.
    - Theater Runtime (`crates/core/src/runtime/theater.rs`): persisted `personas` + `default_persona_id` in `TheaterCatalog` (seeding default `旅人` persona on first load), and `persona_id`, `author_note`, `author_note_depth` (default `4`), `author_note_role` (default `System`), `story_summary` on `TheaterSession`; replaced hardcoded `"旅人"` with `resolve_effective_persona` across opening greetings, alternate greetings, `preview_prompt`, `send_turn_with_parent`, and `continue_node`; added `save_persona`, `delete_persona`, `set_default_persona`, `update_session_narrative_meta`, and `summarize_session` (one-click AI distillation of active branch turns into `story_summary`, stripping any `<think>` blocks, never triggered silently); wired `theater_save_persona`, `theater_delete_persona`, `theater_set_default_persona`, `theater_summarize_session`, and extended `theater_update_settings`.
    - Frontend (`commandBus.ts`, `theaterApi.ts`, `TheaterCodexView.tsx`, `TheaterWindow.tsx`): added `玩家人设` tab in `藏书阁` (full CRUD, global default toggle, per-session bind) and top-bar `备忘` slide-over (`✦ 剧情备忘与人设笺`) for switching session persona, editing Author's Note (`@D` depth + role) & Story Summary, and running `✦ AI 提炼摘要`.
  - Verified:
    - `cargo test -p elaina-core --lib "performance::"` (including `injects_user_persona_story_summary_and_depth_author_note`) — PASS.
    - `cargo test -p elaina-core --lib theater` (10/10 passed, including `user_persona_crud_and_session_notes_persist_across_reload`) — PASS.
    - Scratch rich-text unit test (`PASS_PHASE5_RICHTEXT` + `PASS_UNCLOSED_STATUS_AND_THINK fields=7`) — PASS.
    - `node elaina-rs/Web/scripts/check-theater-stage.mjs` — PASS.
    - `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1` (all 14 frontend gates, `tsc`, `vite build` 2.25s, `cargo build -p elaina-tauri`, Startup sync to `Startup/elaina-tauri-debug.exe`, SHA-256 `05C66D3EAC5571BABA2295BBC3A505899A7991E1033FA7D3AFD445EB4FA7966B`) — PASS.
    - Rendered Playwright checks (`check-settings-appearance.mjs`, `check-loading-readiness.mjs` 13/13, `check-window-controls-ui.mjs`) — PASS.
  - Remaining risks:
    - Live desktop UX of the `备忘` slide-over and real LLM output quality/latency of `✦ AI 提炼摘要` remain for user desktop acceptance.
- Phase 9.1 Results — Fix UTF-8 CBS Macro Panic (Catalog Lock Poison) & Add Session/Card Deletion UI (verified & deployed):
  - Root Cause Fixed:
    - `crates/core/src/service/performance/cbs_macros.rs`: `strip_macro_prefix` previously sliced `raw[..prefix.len()]` without checking UTF-8 char boundaries; any SillyTavern card containing multi-byte CJK/emoji text inside `{{...}}` panicked during `create_session` while holding `self.catalog.lock()`, permanently poisoning the `Mutex` and causing subsequent imports to fail with `Theater catalog lock poisoned`. Replaced with boundary-safe `raw.get(..prefix.len())` and added regression test `multibyte_cjk_and_emoji_inside_braces_never_panic`.
    - `crates/core/src/runtime/theater.rs`: added `lock_catalog(&self)` with poison recovery warning across all 40 lock sites so the catalog can never remain permanently wedged; moved test-only `BUILTIN_PERSONA_TRAVELER_ID` import under `#[cfg(test)]` (0 warnings in `elaina-core`).
  - UI Added:
    - `Web/src/UI/Theater/TheaterWindow.tsx`: added two-click inline-confirmed delete controls (`删除` -> `确认删` / `取消`) to「篇章存档」(auto-switching to another session or creating a fresh default session if deleting the active one) and to external imported cards in「同行人物」(preserving built-in `companion.elaina`).
  - Verified:
    - `cargo test -p elaina-core --lib "performance::"` (including `multibyte_cjk_and_emoji_inside_braces_never_panic`) — PASS.
    - `cargo test -p elaina-core --lib theater` (10/10 passed) — PASS.
    - `PASS_PHASE5_RICHTEXT` + `PASS_UNCLOSED_STATUS_AND_THINK` & `check-theater-stage.mjs` — PASS.
    - `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1` (all 14 frontend gates, `tsc`, `vite build` 3.20s, `cargo build -p elaina-tauri`, Startup sync to `Startup/elaina-tauri-debug.exe`, SHA-256 `7DA0EF58470818A64CDD00D9BE6CF9576579228BCA4304FA49C0279C8E65AC55`) — PASS.
    - Rendered Playwright checks (`check-settings-appearance.mjs`, `check-loading-readiness.mjs` 13/13, `check-window-controls-ui.mjs`) — PASS.
  - Remaining risks:
    - Re-importing the exact card that originally triggered `Theater catalog lock poisoned` and clicking the new delete controls remain for live desktop verification.
- Phase 10 Results — Selective Per-Provider Model Enablement (`enabled_models` Allowlist, verified & deployed):
  - Changed:
    - Rust config (`crates/core/src/infra/loader/config.rs`, `config/document.rs`, 6 test fixtures): added `#[serde(default, skip_serializing_if = "Vec::is_empty")] pub enabled_models: Vec<String>` to `ProviderConfig` (empty = all discovered models enabled for backward compatibility; non-empty = explicit curated allowlist); added YAML round-trip test `provider_enabled_models_allowlist_round_trips_and_defaults_empty`.
    - Shared frontend filtering & Settings UI (`Web/src/Service/tts.ts`, `modelCatalogState.ts`, `modelSettings.ts`, `SettingsTabGeneral.tsx`): added `normalizedEnabledModelSet` & `filterEnabledProviderModels` (without altering `connectionKey` so toggling models never invalidates cached catalogs); applied allowlist filtering in `useModelSettings` (`modelOptionsForProvider`, `routeModelGroups`, preserving currently bound route model; auto-adding manually entered models into active allowlists); upgraded `ProviderModelList` in `SettingsTabGeneral.tsx` into a searchable checklist manager with capability filter pills (`全部`/`文本`/`视觉`/`绘图`), direct click-to-curate (`全部可见` -> `精选白名单`), `仅接入筛选结果`, `+ 勾选当前筛选` / `− 取消当前筛选`, stale-entry chips, and `恢复全部接入`.
    - Theater & Codex sync (`Web/src/UI/Theater/TheaterWindow.tsx`, `TheaterCodexView.tsx`): filtered Theater's top-bar model switcher (`availableModelGroups`, plus fresh config/catalog reload on dropdown open) and Codex's `模型配置` list (`configuredModelEntries`) through `filterEnabledProviderModels`.
  - Verified:
    - `cargo test -p elaina-core --lib "infra::loader::config"` (15/15 passed) — PASS.
    - Scratch unit test (`PASS_ENABLED_MODELS_FILTER curated=2 withActive=2`) — PASS.
    - `node elaina-rs/Web/scripts/check-model-catalog.mjs` & `check-theater-stage.mjs` — PASS.
    - `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1` (all 14 frontend gates, `tsc`, `vite build` 2.64s, `cargo build -p elaina-tauri`, Startup sync to `Startup/elaina-tauri-debug.exe`, SHA-256 `5318C644145427F77AEA7363D40AAC3371BCC6B0F1C19FB73E76EE197F1B00D3`) — PASS.
    - Rendered Playwright checks (`check-settings-appearance.mjs`, `check-loading-readiness.mjs` 13/13, `check-window-controls-ui.mjs`) — PASS.
  - Remaining risks:
    - Real desktop UX when curating 100+ relay models in `星相仪` and verifying instant sync in `妮可冒险谭` top-bar switcher remain for user acceptance.
- Phase 11 Results — Reading Progress Memory, Session Rename & Unified Character-Card Bookcase (verified & deployed):
  - Changed:
    - Backend & APIs (`crates/core/src/runtime/theater.rs`, `Web/src/Service/commandBus.ts`, `theaterApi.ts`): added `TheaterManager::rename_session` and wired optional `title` in `theater_update_settings` / `theaterApi.updateSettings`, persisting renamed session titles across reloads (covered in `user_persona_crud_and_session_notes_persist_across_reload`).
    - Reading progress persistence (`Web/src/UI/Theater/TheaterWindow.tsx`): persisted `lastSessionId` and per-session `pageBySession` in `localStorage` (`elaina_theater_reading_state_v1`), restoring the exact last-opened session and page on window reopen and when switching between chapters, falling back to the most recently active (`updatedAt`) session if the stored session was removed.
    - Unified Character-Card Bookcase (`Web/src/UI/Theater/TheaterWindow.tsx`): merged the split「同行人物」and「篇章存档」lists into a single searchable card-centric accordion drawer (`冒险谭 · 角色与卷宗`); each character card renders its portrait thumbnail, worldbook & archive counts, direct「阅读中 / 继续 / 开始」action, nested child sessions sorted by `updatedAt` with inline rename (`✎`) & two-click delete (`删除 -> 确认删`), and tucked-away「+ 新开一篇」/ greeting version switcher / inline voice config / remove-card controls; preserved orphaned sessions from deleted cards in a bottom fallback group.
  - Verified:
    - `cargo test -p elaina-core --lib theater` (10/10 passed, including `rename_session` persistence) — PASS.
    - `PASS_PHASE5_RICHTEXT` + `PASS_UNCLOSED_STATUS_AND_THINK` & `check-theater-stage.mjs` — PASS.
    - `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1` (all 14 frontend gates, `tsc`, `vite build` 2.17s, `cargo build -p elaina-tauri`, Startup sync to `Startup/elaina-tauri-debug.exe`, SHA-256 `8DB4F05C50AE1B1C990E53C5BC3C5216330B14267FACD62A18FE95EF9B40881C`) — PASS.
    - Rendered Playwright checks (`check-settings-appearance.mjs`, `check-loading-readiness.mjs` 13/13, `check-window-controls-ui.mjs`) — PASS.
  - Remaining risks:
    - Real desktop visual pacing of the unified bookcase drawer with 8+ cards and reopen reading-position restore remain for user desktop verification.
- Phase 12 Results — HTTP Error Diagnostics, Streaming Timeout Hygiene & Gemini Thinking Isolation (verified & deployed):
  - Changed:
    - `crates/core/src/lib.rs`: added `pub(crate) fn format_reqwest_error` exposing `[timeout]/[connect]/[body]/[decode]` tags and full `std::error::Error::source()` chain in `AppError::from(reqwest::Error)` and mid-stream connection errors.
    - `crates/core/src/infra/providers/openai_compat_client.rs`: added `connect_timeout(20s)` on `shared_http_client()`; split streaming timeouts from non-streaming total `.timeout(timeout_seconds)` by enforcing `tokio::time::timeout(timeout_seconds)` on streaming response headers and per-chunk idle reads with a generous outer socket ceiling (`(timeout_seconds * 6).max(300)`), so healthy long-form RP streams are not aborted mid-reply while stalled streams still fail with crisp `[timeout]` diagnostics.
    - `crates/core/src/infra/providers/openai_compat_client/protocol.rs`: aligned `gemini-4` with `gemini-3` for `thinkingConfig` (`thinkingLevel` when enabled; clean `AppError::Unsupported` when explicitly disabled instead of sending legacy `thinkingBudget: 0`).
    - `crates/core/src/runtime/theater.rs`: added `resolve_inherited_thinking_mode` so `reason_primary.thinking_mode` never leaks across providers/models in `send_turn_with_parent` & `continue_node`; skipped forcing `Some("disabled")` onto Gemini in `summarize_session`; added `should_fallback_to_non_streaming` & `should_retry_continue_without_prefill` so HTTP 4xx/5xx and timeout/connect errors surface directly instead of being masked by a doomed `:generateContent` fallback.
    - Local runtime config (`Config/setting.yaml`): raised `Gemini.timeout_seconds` from `30` to `120`.
  - Verified:
    - `cargo test -p elaina-core --lib "infra::providers::openai_compat_client"` (14/14 passed, including `gemini_4_thinking_config_uses_thinking_level_and_rejects_disabled`, `streaming_uses_idle_timeout_so_healthy_long_streams_succeed_past_single_timeout_window`, and `[timeout]` assertion in `model_timeout_overrides_the_provider_without_affecting_other_models`) — PASS.
    - `cargo test -p elaina-core --lib theater` (12/12 passed, including `inherited_thinking_mode_does_not_leak_across_providers` and `non_streaming_fallback_only_triggers_when_streaming_unsupported`) — PASS.
    - `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1` (`cargo build -p elaina-tauri` with 0 warnings in `elaina-core`, Startup sync to `Startup/elaina-tauri-debug.exe`, SHA-256 `902911B563DBE55B356DA54515C865B976C0E58D40154356F0618B021F5467C8`) — PASS.
  - Remaining risks:
    - Live round-trip against the user's `Gemini / gemini-4-argon` endpoint (confirming the exact remote API behavior with the user's `AQ.` key) remains for desktop runtime verification; any remaining remote error will now surface with full HTTP status or `[timeout]/[connect]` cause chain rather than a masked `:generateContent` message.
- Phase 13 Results — Parameter Layout Simplification & Sunlit Parchment Grimoire Visual Restoration (verified & deployed):
  - Changed:
    - `Web/src/UI/Theater/TheaterFolio.css`: added reusable tactile Grimoire CSS classes (`.grimoire-sheet`, `.grimoire-folio-pane`, `.grimoire-ledger-input`, `.grimoire-ledger-area`, `.grimoire-seal-btn`, `.grimoire-brass-btn`, `.grimoire-subtab-bar`, `.grimoire-subtab`, `.grimoire-section-rule`, `.grimoire-stamp`, `.grimoire-choice-plate`, `.grimoire-ledger-row`) using double-hairline brass framing, 2–3px archival corners, lined ledger inputs, cotton-rag gradients, and cinnabar wax-seal primary buttons.
    - `Web/src/UI/Theater/TheaterCodexView.tsx`: replaced flat rounded card/input/button/pill classes with Grimoire ledger/sheet/seal classes; split Preset editor into engraved `常用编排` | `采样与协议微调` sub-tabs (zero accordions; `常用编排` surfaces style plates, `2k/4k/8k/16k` output stamps, and prompt stack while `采样与协议微调` uses a clean two-column archival ledger); split Model Profile editor into `核心配置与单价` | `采样与协议覆盖` sub-tabs (`核心` focuses on identity, thinking mode, output-limit override, and custom pricing with live override count).
    - `Web/src/UI/Theater/TheaterWindow.tsx`: removed duplicated `排版 / 透视 / 藏书阁` links from the left bookcase drawer; rebuilt `器具匣` into a two-column `.grimoire-sheet` (`声画与演出` | `书页与显隐`) with quiet `●/○` ink markers instead of rounded SaaS pills plus unified footer links (`墨韵排版 / 当前模型配置 / 拼装透视`); restyled left bookcase drawer and right `备忘` (`✦ 剧情备忘与人设笺`) slide-over with double-rule parchment framing and hairline-separated sections.
    - `Web/src/UI/Settings/SettingsTabGeneral.tsx` & `Web/src/Service/settings/providerSetupProtocol.ts`: added a quiet low-contrast single-line footer strip on provider cards for `超时(秒)` / `默认上限` / `默认温度`, raised new-provider defaults to `timeout_seconds: 120` & `max_tokens: 4096`, and softened provider card header corners/badges toward archival framing.
  - Verified:
    - `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1` (all 14 frontend gates, `tsc`, `vite build` 3.62s, `cargo build -p elaina-tauri`, Startup sync to `Startup/elaina-tauri-debug.exe`, SHA-256 `A956DFFAC6D29F1942A66341C8213FDA59FB020EC27BEC7DC579380A4E94CF62`) — PASS.
    - `node elaina-rs/Web/scripts/check-theater-stage.mjs` — PASS.
    - Rendered Playwright checks (`check-settings-appearance.mjs`, `check-loading-readiness.mjs` 13/13, `check-window-controls-ui.mjs`) — PASS.
  - Remaining risks:
    - Real desktop visual proportions of the new Grimoire lined inputs, `常用编排` / `核心配置` sub-tabs, and two-column `器具匣` remain for user desktop visual inspection (and further passes can extend `.grimoire-*` tokens to Worldbooks/Regex/Personas tabs if desired).
- Phase 14 Results — Light Filigree Ornamental Buttons, Custom Ink Checkboxes & Precision Cleanup (verified & deployed):
  - Changed:
    - `Web/src/UI/Grimoire/GrimoireControls.tsx`: created reusable light-touch `<GrimoireButton variant="parchment" | "seal" | "danger" | "subtle">` with crisp 1px SVG corner filigree flourishes and delicate inner dashed lace hairline framing (zero greasy 3D bevels or heavy drop shadows), `<GrimoireCheckbox>` (custom fine brass box + cinnabar ink checkmark replacing native blue OS checkboxes), and `formatCleanDecimal`.
    - `Web/src/UI/Theater/TheaterFolio.css`: added `.grimoire-lace-btn` variants, subtle `.grimoire-choice-plate::before` dotted inner filigree trim, and `.grimoire-ink-check` styles (pure SVG strokes & crisp CSS transitions, zero live blur/filter).
    - `Web/src/UI/Theater/TheaterCodexView.tsx`: wired `<GrimoireButton>` across Codex header/preset/worldbook/model/persona actions (`返回正页`, `+ 新建`, `导入 JSON`, `+ 系统槽位`, `+ 深度注入`, `设为全局默认`, `应用于当前篇章`, `保存卷轴修改`, `保存典籍修改`, `+ 新建模型专属配置`, `保存模型配置`, `+ 新建玩家人设`, `保存人设档案`, etc.); replaced native checkboxes & boxed white prompt stack strips with `<GrimoireCheckbox>` + ruled parchment ledger rows (`01 · 〔SYS〕` / `〔动态锚点〕`); fixed `f32` temperature precision display (`0.8999999761581421` -> `0.9`).
    - `Web/src/UI/Theater/TheaterWindow.tsx`: wired `<GrimoireButton>` on drawer `+ 导入卡`, `开始`, `继续`, and notes `✦ AI 提炼摘要` / `落笔保存`.
  - Verified:
    - `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1` (all 14 frontend gates, `tsc`, `vite build` 2.60s, `cargo build -p elaina-tauri`, Startup sync to `Startup/elaina-tauri-debug.exe`, SHA-256 `C325DC796B165BD5990FB71E46E1C684CB3C9520CEE200161143CE889F74281E`) — PASS.
    - `node elaina-rs/Web/scripts/check-theater-stage.mjs` — PASS.
    - Rendered Playwright checks (`check-settings-appearance.mjs`, `check-loading-readiness.mjs` 13/13, `check-window-controls-ui.mjs`) — PASS.
  - Remaining risks:
    - Real desktop visual proportions and crispness of the 1px filigree corner flourishes and custom ink checkboxes on HiDPI screens remain for user desktop visual inspection and iterative refinement.
- Phase 15 Results — Large Chara Card Limits, Live2D Framing/Outlier Cleanup & Theater Control Polish (verified & deployed):
  - Changed:
    - `crates/core/src/infra/loader/character_card.rs`, `crates/core/src/service/performance/chara_card.rs`, `crates/core/src/service/performance/preset_importer.rs`: raised Chara Card container/metadata/JSON caps from `16 MiB file / 2 MiB metadata / 1–2 MiB JSON` to `64 MiB file / 24 MiB metadata / 16 MiB JSON` (CHARX archive `96 MiB` / entry `24 MiB`, preset & worldbook JSON `16 MiB`); updated size-limit unit tests and added a >2 MiB metadata PNG decode regression test.
    - Local character cache asset (`Characters/Elaina/Clothing/私服/私服_cache_v3/00_backhair.png` & `src_img.png`): erased the verified `15×12` detached stray pixel artifact at top-left above Elaina's head (`cleared_px=275` in `00_backhair.png`, `cleared_px=208` in `src_img.png`) while preserving exact layer dimensions and offsets.
    - `Web/src/UI/Theater/TheaterWindow.tsx`:
      - Replaced fixed `w-[260px] max-h-[500px] translate-y-2` Live2D wrapper with `w-full h-full flex items-center justify-center` so Elaina's front loafer toe is no longer clipped at the bottom edge of the left arch.
      - Removed the static `[温柔]` emotion badge from both the left frontispiece nameplate and the right page rubric header (and pruned unused `EMOTION_SEAL`).
      - Promoted `+ 导入酒馆角色卡（PNG / CHARX / JSON）` to a prominent full-width `<GrimoireButton variant="seal" size="md">` directly under the left drawer header.
      - Renamed `器具` -> `设定` (`✦ 剧场设定`), renamed `灵感签` -> `✦ 续写灵感`, and upgraded both triggers + the sparks popover to filigree `<GrimoireButton>` + `.grimoire-sheet`.
  - Verified:
    - `cargo test -p elaina-core --lib "character_card"` (9/9 passed, including >2 MiB large PNG card decode) — PASS.
    - `cargo test -p elaina-core --lib "chara_card"` & `cargo test -p elaina-core --lib theater` (12/12 passed) — PASS.
    - `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1` (all 14 frontend gates, `tsc`, `vite build` 3.41s, `cargo build -p elaina-tauri`, Startup sync to `Startup/elaina-tauri-debug.exe`, SHA-256 `50E48BBA8AA245B25BF97DABCDD514B0A4D88869F2F4EAD017CD586206D1C429`) — PASS.
    - `node elaina-rs/Web/scripts/check-theater-stage.mjs` & rendered Playwright checks (`check-settings-appearance.mjs`, `check-loading-readiness.mjs` 13/13, `check-window-controls-ui.mjs`) — PASS.
  - Remaining risks:
    - Re-importing the user's specific large character card and confirming the Live2D full-shoe framing & clean upper-left background remain for live desktop verification; note that `00_backhair.png` is inside the generated `私服_cache_v3` cache (if the PSD cache is ever force-regenerated from `私服.psd`, the stray dot in the source PSD itself would need cleaning too).
- Phase 16 Results — Native Streaming Usage & Cache Hit Extraction (Gemini / Anthropic / OpenAI Responses / Ollama, verified & deployed):
  - Changed:
    - `crates/core/src/infra/providers/openai_compat_client/protocol/streaming.rs`: extracted and emitted `ChatStreamEvent::Usage(Value)` for `Api::Gemini` (`usageMetadata`), `Api::Anthropic` (merged `message_start.message.usage` + `message_delta.usage`), `Api::OpenaiResponses` (`response.usage` on `response.completed`), and `Api::Ollama` (`prompt_eval_count` / `eval_count` on `done`).
    - `crates/core/src/domain/stage/codex.rs`: updated `build_theater_turn_metrics` to include Gemini `thoughtsTokenCount` in completion tokens, read OpenAI Responses `input_tokens_details.cached_tokens`, and fold Anthropic `cache_read_input_tokens` + `cache_creation_input_tokens` into total prompt tokens so cache hit ratio is never truncated.
    - `crates/core/src/infra/providers/openai_compat_client/protocol/tests.rs`: added `native_stream_decoders_emit_usage_and_cache_hit_metadata` verifying Gemini `usageMetadata` (with `cachedContentTokenCount` + `thoughtsTokenCount`) and Anthropic split streaming usage end-to-end through `build_theater_turn_metrics`.
  - Verified:
    - `cargo test -p elaina-core --lib "infra::providers::openai_compat_client"` (15/15 passed, including `native_stream_decoders_emit_usage_and_cache_hit_metadata`) — PASS.
    - `cargo test -p elaina-core --lib theater` (12/12 passed) — PASS.
    - `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1` (`cargo build -p elaina-tauri` with 0 warnings in `elaina-core`, Startup sync to `Startup/elaina-tauri-debug.exe`, SHA-256 `508C20A8949113F85F1C69665E54F67FFBF087462AE41A0B2ABA82367CC8EB43`) — PASS.
  - Remaining risks:
    - Live desktop confirmation of real `cachedContentTokenCount` returned by Google's `gemini-4-argon` endpoint on consecutive turns remains for user runtime verification (note: reference pricing for `gemini-4-*` shows `-` until custom relay/official pricing is configured in the model profile).
- Phase 17 Results — Gemini `safetySettings` & Explicit Stream Abort Diagnostics (verified & deployed):
  - Changed:
    - `crates/core/src/infra/providers/openai_compat_client/protocol.rs`: attached standard configurable `safetySettings` (`BLOCK_NONE` across `HARM_CATEGORY_HARASSMENT`, `HARM_CATEGORY_HATE_SPEECH`, `HARM_CATEGORY_SEXUALLY_EXPLICIT`, `HARM_CATEGORY_DANGEROUS_CONTENT`) on `Api::Gemini` requests; surfaced explicit `blockReason` and `finishReason` in non-streaming Gemini error messages.
    - `crates/core/src/infra/providers/openai_compat_client/protocol/streaming.rs`: included explicit `blockReason` and `finishReason` (e.g. `SAFETY`, `PROHIBITED_CONTENT`, `MAX_TOKENS`, `RECITATION`) in Gemini streaming error messages.
    - `crates/core/src/runtime/theater.rs`: captured stream chunk `Err` in `send_turn_with_parent` and `continue_node`; returns the error directly when no visible prose arrived before abort, or preserves partial prose while returning `streamWarning` when interrupted mid-stream.
    - `Web/src/Service/theaterApi.ts` & `Web/src/UI/Theater/TheaterWindow.tsx`: added optional `streamWarning` to `TheaterSendTurnResponse` and surfaced it via `showNotice` across send / regenerate / continue so mid-stream aborts are never silent.
    - `crates/core/src/infra/providers/openai_compat_client/protocol/tests.rs`: extended `native_stream_decoders_emit_usage_and_cache_hit_metadata` with assertions for Gemini `safetySettings` (`BLOCK_NONE`) and explicit `PROHIBITED_CONTENT` / `SAFETY` error propagation.
  - Verified:
    - `cargo test -p elaina-core --lib "infra::providers::openai_compat_client"` (15/15 passed) & `cargo test -p elaina-core --lib theater` (12/12 passed) — PASS.
    - `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1` (all 14 frontend gates, `tsc`, `vite build` 2.73s, `cargo build -p elaina-tauri` with 0 warnings in `elaina-core`, Startup sync to `Startup/elaina-tauri-debug.exe`, SHA-256 `4A9B1F0A8117B0890CE87DE46A329E4988928E4DA83A811809702A46B323EB05`) — PASS.
    - `node elaina-rs/Web/scripts/check-theater-stage.mjs` & rendered Playwright checks (`check-settings-appearance.mjs`, `check-loading-readiness.mjs` 13/13, `check-window-controls-ui.mjs`) — PASS.
  - Remaining risks:
    - Live desktop confirmation against Google's official `gemini-4-argon` endpoint remains for user runtime verification; Google's non-configurable `PROHIBITED_CONTENT` policy remains provider-enforced and now surfaces transparently when triggered.
- Phase 18 Plan — Native Google Vertex AI Dual-Mode Provider (`vertex_ai`, Express API Key + Standard GCP OAuth2 Service Account / Bearer):
  - Scope:
    - Add `ProviderApiType::VertexAi` (`vertex_ai`) across Rust config, protocol translation, streaming, embeddings, model catalog, ASR, theater summary, and frontend settings/presets/vendor logo.
    - Dual-mode credential handling in `crates/core/src/infra/providers/openai_compat_client/protocol/vertex_auth.rs` using workspace-existing `ring` (`0.17`) + `base64` + `sha2` (no heavy external JWT crate):
      1. Express Mode API Key (`AQ.…` or general API key) -> `x-goog-api-key`.
      2. Explicit OAuth2 Access Token (`ya29.…` or `Bearer …`) -> `Authorization: Bearer`.
      3. Service Account JSON (pasted JSON content or local `.json` file path) -> RS256 JWT assertion exchanged at `token_uri` (`https://oauth2.googleapis.com/token`), cached in-process and auto-refreshed 5 minutes before expiry; redact raw credentials and minted bearer tokens from all provider error messages.
    - URL normalization in `protocol::base(Api::VertexAi, url)` supporting bare Express origin (`https://aiplatform.googleapis.com` -> `/v1/publishers/google`), versioned Express URL (`/v1` -> `/v1/publishers/google`), project/location URL (`.../projects/{p}/locations/{l}` -> `.../publishers/google`), and full publisher URL (`.../publishers/google`).
    - Reuse native Gemini request/response/SSE streaming/thinking/usageMetadata pipeline for `Api::VertexAi`, with Vertex-specific `safetySettings` threshold `"OFF"` (5 categories including `HARM_CATEGORY_CIVIC_INTEGRITY`), omitting empty `systemInstruction` for Vertex strictness, forwarding `topP`/`topK`/`stopSequences` into `generationConfig`, and supporting Vertex `:predict` embeddings.
    - Model catalog refresh (`model_catalog.rs`): validate/authenticate against the endpoint first; if a standard Vertex publisher endpoint returns 404/400/403 (no flat public model listing API on Vertex Express/publisher endpoints), populate a curated Vertex Gemini model catalog while preserving manual model ID entry and `enabled_models` filtering.
    - Frontend (`tts.ts`, `providerApiTypes.ts`, `ProviderSetupWindow.tsx`, `SettingsTabGeneral.tsx`, `TheaterVendorLogo.tsx`, `check-model-catalog.mjs`): expose `Google · Vertex AI` API type and `Vertex AI` quick preset with Express/GCP endpoint hints and credential placeholders, and map `vertex` to the Google emblem.
  - Compatibility & Risks:
    - Cross-platform file reading for `.json` Service Account paths via `std::fs::read_to_string` (zero OS-specific hardcoding); `ring` RS256 works identically on Windows/Linux/macOS.
    - Live GCP/Vertex round-trip depends on user's own Vertex Express key or GCP Service Account credentials; automated verification covers unit + local mock HTTP/OAuth2 token-exchange integration tests, frontend gates, and Startup debug deployment.
  - Verification Commands:
    - `cargo test -p elaina-core --lib "infra::providers::openai_compat_client"`
    - `cargo test -p elaina-core --lib "infra::providers::model_catalog"`
    - `cargo test -p elaina-core --lib "service::speech::asr"`
    - `cargo test -p elaina-core --lib theater`
    - `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart`
    - `node elaina-rs/Web/scripts/check-model-catalog.mjs`
    - `node elaina-rs/Web/scripts/check-theater-stage.mjs`
- Phase 18 Results — Native Google Vertex AI Dual-Mode Provider (`vertex_ai`, verified & deployed):
  - Changed:
    - `crates/core/Cargo.toml` & `crates/core/src/infra/loader/config/api_type.rs`: added `ProviderApiType::VertexAi` (`vertex_ai`) and wired workspace-existing `ring = "0.17"` into `elaina-core`.
    - `crates/core/src/infra/providers/openai_compat_client/protocol/vertex_auth.rs`: implemented dual-mode Vertex AI credential resolution supporting Express API Key (`x-goog-api-key`), OAuth2 Bearer (`ya29.…` / `Bearer …`), and Google Service Account JSON (inline JSON or local `.json` path -> RS256 JWT assertion via `ring` -> `https://oauth2.googleapis.com/token` exchange with in-process expiry cache & 5-minute early refresh), plus secret redaction helper.
    - `crates/core/src/infra/providers/openai_compat_client/protocol.rs`, `protocol/streaming.rs`, `openai_compat_client.rs`, `protocol/tests.rs`: added `Api::VertexAi` URL normalization (Express origin, `/v1`, `projects/{id}/locations/{loc}`, full publisher URL, trailing `/models`), `apply_auth` async authentication with minted-token redaction, Vertex `safetySettings` (`OFF` across 5 categories), omission of empty `systemInstruction`, `topP`/`topK`/`stopSequences` forwarding, `:predict` embeddings support, and reused Gemini streaming + `usageMetadata` / `cachedContentTokenCount` + abort diagnostics.
    - `crates/core/src/infra/providers/model_catalog.rs`, `service/speech/asr_provider.rs`, `runtime/theater.rs`: wired `ProviderApiType::VertexAi` across model catalog refresh (with curated Gemini fallback when Vertex publisher/Express endpoints return 400/403/404 after credential check), ASR multimodal audio transcription, and Theater summary thinking-mode isolation.
    - `Web/src/Service/tts.ts`, `Web/src/Service/settings/providerApiTypes.ts`, `Web/src/UI/Settings/ProviderSetupWindow.tsx`, `Web/src/UI/Settings/SettingsTabGeneral.tsx`, `Web/src/UI/Theater/TheaterVendorLogo.tsx`, `Web/scripts/check-model-catalog.mjs`: added `Google · Vertex AI` API type, `Vertex AI` quick preset, Vertex-specific endpoint/credential placeholders & hints, Google emblem mapping, and catalog identity tests.
  - Verified:
    - `cargo test -p elaina-core --lib "infra::providers::openai_compat_client"` (16/16 passed, including `vertex_ai_protocol_urls_safety_off_auth_modes_streaming_and_embeddings`) — PASS.
    - `cargo test -p elaina-core --lib "infra::providers::model_catalog"` (5/5 passed, including `vertex_ai_catalog_falls_back_on_publisher_404_and_rejects_bad_sa_json`) — PASS.
    - `cargo test -p elaina-core --lib "service::speech::asr"` (6/6 passed, 1 live ignored) — PASS.
    - `cargo test -p elaina-core --lib theater` (12/12 passed) — PASS.
    - `node elaina-rs/Web/scripts/check-model-catalog.mjs` & `node elaina-rs/Web/scripts/check-theater-stage.mjs` — PASS.
    - `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart` (all 14 frontend gates, `tsc`, `vite build` 3.40s, `cargo build -p elaina-tauri` with 0 warnings in `elaina-core`, Startup sync to `Startup/elaina-tauri-debug.exe`, SHA-256 `2138A27A6750DFE11219C5CCFC8384F33E6FD83B6E5B6CFA0DA2FE42CF21F047`) — PASS.
  - Remaining risks:
    - Live round-trip against Google's remote Vertex AI endpoint (both Vertex Express `AQ.` key and real GCP Service Account RS256 OAuth2 token exchange) remains for desktop runtime verification with the user's own credentials.
- Phase 19 Plan — Preserve Manuscript Scroll Position After Streaming Finalizes:
  - Scope:
    - Fix the forced jump to `scrollTop = 0` in `Web/src/UI/Theater/TheaterWindow.tsx` when `isLiveStreamingTurn` transitions `true -> false` on single-beat direct prose turns (`clampedBeatIndex === 0`).
    - Track `wasLiveStreamingRef` and `lastScrolledPageKeyRef` (`sessionId:isViewingHistory:activePageIndex:turnId`) so:
      1. During live streaming: only follow bottom when `isUserNearBottomRef.current` is `true` (never fight manual upward scrolling).
      2. On streaming finalization (`true -> false`) across send / regenerate / continue: preserve the user's scroll position (stay at bottom if near bottom, stay put if scrolled up) and adopt the finalized page key without resetting `scrollTop = 0`.
      3. Only reset `scrollTop = 0` when genuinely switching pages, history pages, or sessions (or starting a brand new non-continued turn).
  - Verification Commands:
    - `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart`
    - `node elaina-rs/Web/scripts/check-theater-stage.mjs`
- Phase 19 Results — Preserve Manuscript Scroll Position After Streaming Finalizes (verified & deployed):
  - Changed:
    - `Web/src/UI/Theater/TheaterWindow.tsx`: added `wasLiveStreamingRef`, `lastScrolledPageKeyRef`, and `lastScrolledBeatRef` to the manuscript scroll `useEffect` so finalizing a live-streamed turn (`isLiveStreamingTurn: true -> false`) preserves the reader's scroll position (staying at bottom if near bottom, or staying put if scrolled up) instead of forcing `scrollTop = 0`; `scrollTop = 0` now runs only when genuinely switching pages, history pages, or sessions.
  - Verified:
    - `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart` (all 14 frontend gates, `tsc`, `vite build` 2.53s, `cargo build -p elaina-tauri`, Startup sync to `Startup/elaina-tauri-debug.exe`, SHA-256 `2A15CAC66450147719D40A5749106805A2D30525F1E2AB5A0D90770200A62853`) — PASS.
    - `node elaina-rs/Web/scripts/check-theater-stage.mjs` — PASS.
  - Remaining risks:
    - Interactive scrolling ergonomics during live streaming and finalization remain for live desktop confirmation.
- Phase 20 Plan — Restore Composer Draft on Send Error & Immediately Update Top User Quote/CAPUT While Streaming:
  - Scope:
    - `Web/src/UI/Theater/TheaterWindow.tsx`:
      1. Pass `restoreDraft?: { id: number; text: string } | null` into `TheaterQuillComposer`; on `handleSend` error, restore the failed user text into the composer (when composer is empty) and focus the textarea so user input is never lost.
      2. Add `pendingUserPrompt` and `pendingNewPage` state in `TheaterWindow` across `handleSend`, `handleRegenerateCurrentPage`, and `handleContinueCurrentPage` so `displayedUserPrompt` and `CAPUT` chapter numbering immediately show the newly submitted text and chapter number while waiting for and streaming the next page (never showing the previous page's user prompt).
  - Verification Commands:
    - `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart`
    - `node elaina-rs/Web/scripts/check-theater-stage.mjs`
- Phase 20 Results — Restore Composer Draft on Send Error & Immediately Update Top User Quote/CAPUT While Streaming (verified & deployed):
  - Changed:
    - `Web/src/UI/Theater/TheaterWindow.tsx`:
      - Added `restoreDraft?: { id: number; text: string } | null` to `TheaterQuillComposer`; on `handleSend` error, restores the failed user text into the composer (without overwriting newly typed content) and focuses the textarea with caret at end.
      - Added `pendingUserPrompt` and `pendingNewPage` state across `handleSend`, `handleRegenerateCurrentPage`, and `handleContinueCurrentPage` so `displayedUserPrompt` and `CAPUT` chapter numbers update immediately upon submission and stay synced throughout waiting/streaming (instead of showing the previous page's user quote).
  - Verified:
    - `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart` (all 14 frontend gates, `tsc`, `vite build` 2.75s, `cargo build -p elaina-tauri`, Startup sync to `Startup/elaina-tauri-debug.exe`, SHA-256 `A00800C1F6F2AC02E2B0F19952FC1E4CED17C118C77125FDE30A781C8CB3B58A`) — PASS.
    - `node elaina-rs/Web/scripts/check-theater-stage.mjs` — PASS.
  - Remaining risks:
    - Live desktop confirmation of draft restoration on real provider error and immediate quote/CAPUT update during streaming remains for user runtime verification.
- Phase 21 Plan — Cache-Friendly Long-Term RP Compression (Batch Small/Grand Chronicles, Covered-Turn Hiding, Old `[STATUS]` Pruning & Worldbook Promotion):
  - Scope:
    - Rust core (`crates/core/src/runtime/theater.rs`, `crates/core/src/service/performance/prompt_assembler.rs`):
      1. Add serde-defaulted `TheaterChronicleEntry` (`small` / `grand`, `covered_node_ids`, `start_chapter..end_chapter`, `hide_covered_turns`, `enabled`) and `TheaterCompactionSettings` (`prune_old_status_blocks`, `keep_recent_status_turns`, `keep_recent_raw_chapters`, `archive_batch_size`, `summary_provider`, `summary_model`, `auto_archive_enabled`) to `TheaterSession` (100% backward-compatible with existing `catalog.json`).
      2. Branch-aware chronicle activation: only chronicles whose `covered_node_ids` all lie on the active story-tree path are injected (in locked chronological order into `pre_history`) and hide their covered story nodes from `chatHistory`, preserving exact prefix stability for cloud Prompt Cache while preventing cross-branch timeline leakage.
      3. Automatic old `[STATUS]` / `<status>` / ```` ```status ```` block pruning (`strip_status_blocks_for_prompt`) on history turns older than `keep_recent_status_turns` (default 2) before sending to LLM (leaving persisted prose untouched) and logging the savings in `PromptAssemblyTrace`.
      4. Add commands: `theater_archive_batch` (batch small summary + hide covered nodes), `theater_consolidate_chronicles` (merge >=2 small chronicles into 1 grand arc summary), `theater_update_chronicle`, `theater_delete_chronicle`, `theater_promote_chronicle_to_worldbook` (solidify a chronicle into a session-mounted memory worldbook entry), and `compaction` updates in `theater_update_settings`; optional non-blocking background auto-archive when opted in (`auto_archive_enabled: true`, guarded per-session against concurrent duplicate runs).
    - Frontend (`Web/src/Service/theaterApi.ts`, `Web/src/UI/Theater/TheaterWindow.tsx`):
      1. Extend TypeScript types & API wrappers for chronicles, compaction settings, batch archive, grand consolidation, chronicle edit/toggle/delete, and worldbook promotion.
      2. Upgrade the right `✦ 剧情备忘与人设笺` slide-over with sunlit Grimoire sub-tabs (`◆ 人设与作者注` | `✦ 剧情卷宗与压缩`, zero accordions): live archive meter, one-click batch small summary & grand consolidation buttons, editable chronicle cards with hide/show & promote-to-worldbook actions, old-status pruning & opt-in auto-archive checkboxes, batch/keep-recent ledger inputs, and dedicated lightweight summarizer model selector.
  - Verification Commands:
    - `cargo test -p elaina-core --lib theater`
    - `cargo test -p elaina-core --lib prompt_assembler`
    - `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart`
    - `node elaina-rs/Web/scripts/check-theater-stage.mjs`
- Phase 21 Results — Cache-Friendly Long-Term RP Compression (Batch Small/Grand Chronicles, Covered-Turn Hiding, Old `[STATUS]` Pruning & Worldbook Promotion, verified & deployed):
  - Changed:
    - `crates/core/src/service/performance/prompt_assembler.rs` & `mod.rs`: added `strip_status_blocks_for_prompt` (compiled once via `OnceLock`) and wired `prune_old_status_blocks`, `keep_recent_status_turns`, and `hidden_archived_turns` into `assemble_theater_prompt`, stripping `[STATUS]` / `<status>` / ```` ```status ```` from historical turns older than the newest `keep_recent_status_turns` turns while surfacing compression savings in `PromptAssemblyTrace.applied_regex_names`; added regression unit test `prunes_old_status_blocks_while_keeping_recent_turns_intact`.
    - `crates/core/src/runtime/theater.rs`: added serde-defaulted `TheaterChronicleEntry` (`small` / `grand`, `covered_node_ids`, `start_chapter..end_chapter`, `hide_covered_turns`, `enabled`) and `TheaterCompactionSettings` (`prune_old_status_blocks`, `keep_recent_status_turns`, `keep_recent_raw_chapters`, `archive_batch_size`, `summary_provider`, `summary_model`, `auto_archive_enabled`) to `TheaterSession`; implemented branch-aware chronicle filtering & covered-node hiding in `build_turn_assembly`, `archive_batch`, `consolidate_chronicles`, `update_chronicle`, `delete_chronicle`, `promote_chronicle_to_worldbook`, `update_session_compaction`, opt-in non-blocking background auto-archive guarded by `archiving_sessions`, and unit test `chronicles_respect_branch_isolation_hide_covered_turns_and_promote_to_worldbook`.
    - `Web/src/Service/commandBus.ts`, `Web/src/Service/theaterApi.ts`, `Web/src/UI/Theater/TheaterWindow.tsx`: wired all 5 new chronicle commands + `compaction` persistence and `chronicle_archived` live refresh event; upgraded the right `✦ 剧情备忘与长篇卷宗` slide-over into Grimoire sub-tabs (`✦ 卷宗压缩` | `◆ 人设 · 作者注 · 手记`, zero accordions) with live archive meter, one-click batch small summary & grand arc consolidation, inline chronicle edit/hide-toggle/worldbook-promotion/delete, old-status pruning & opt-in auto-archive toggles, and dedicated lightweight summarizer model selector; added subtle `·可归档` badge on top-bar `备忘` button when unarchived chapters hit batch threshold.
  - Verified:
    - `cargo test -p elaina-core --lib prompt_assembler` (all passed including `prunes_old_status_blocks_while_keeping_recent_turns_intact`) — PASS.
    - `cargo test -p elaina-core --lib theater` (13/13 passed including `chronicles_respect_branch_isolation_hide_covered_turns_and_promote_to_worldbook`) — PASS.
    - `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart` (all 14 frontend gates, `tsc`, `vite build` 3.17s, `cargo build -p elaina-tauri` with 0 warnings in `elaina-core`, Startup sync to `Startup/elaina-tauri-debug.exe`, SHA-256 `5A762F24A411E98E9E6A6D1853E7612A5520EBA2C1CFB911E293D4438F535EEA`) — PASS.
    - `node elaina-rs/Web/scripts/check-theater-stage.mjs` — PASS.
  - Remaining risks:
    - End-to-end live LLM quality of generated `small` / `grand` chronicles and real cloud Prompt Cache hit rate improvement across >16 chapters remain for desktop runtime verification.
- Phase 22 Plan — Native One-Shot (Non-Streaming) Mode, Full-Height Polish Editor & Zero-Flash Post-Stream Scroll Fix:
  - Scope:
    - Rust core (`crates/core/src/infra/providers/openai_compat_client.rs`, `protocol.rs`, `protocol/tests.rs`, `runtime/theater.rs`):
      1. Normalize `usageMetadata` (Gemini/Vertex) and Ollama eval counts inside `protocol::response` so non-streaming replies report real token & Prompt Cache hit metrics.
      2. Add `OpenAiCompatClient::chat_raw_messages_once` (`stream: false`) preserving native multi-turn `messages[]`, sampling params, thinking capture, and real usage payload.
      3. Add serde-defaulted `stream_output: bool` (default `true`) on `TheaterSession` (persisted via `theater_update_settings`), and honor it across `send_turn_with_parent`, `regenerate_node`, and `continue_node` (also upgrading the unsupported-stream fallback to use `chat_raw_messages_once` instead of flattening messages).
    - Frontend (`Web/src/Service/commandBus.ts`, `Web/src/Service/theaterApi.ts`, `Web/src/UI/Theater/TheaterWindow.tsx`):
      1. Expose 1-click `流式逐字输出` (`● 流式` / `○ 一次性`) toggle in the bottom-bar `✦ 剧场设定` popover with clear waiting copy when one-shot mode is active.
      2. Expand the inline `润色` manuscript editor container to fill the full reading pane height (`flex-1 min-h-0 flex flex-col`, textarea `flex-1 min-h-[360px]`) using sunlit Grimoire ledger styling.
      3. Eliminate the post-streaming flash and scroll-to-top reset by: unifying `TheaterInkBleedText` run keys (`${beatKey}-r-${idx}`) across streaming & finalized branches, computing `isCompletedStream` synchronously during render (preventing 1-frame DOM teardown and `beatRevealDone` flicker), ignoring late-arriving `prose_delta` events for already-finalized turns, and switching manuscript scroll restoration to `useLayoutEffect` with explicit `lastKnownScrollTopRef` preservation.
  - Verification Commands:
    - `cargo test -p elaina-core --lib "infra::providers::openai_compat_client"`
    - `cargo test -p elaina-core --lib theater`
    - `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart`
    - `node elaina-rs/Web/scripts/check-theater-stage.mjs`
- Phase 22 Results — Native One-Shot (Non-Streaming) Mode, Full-Height Polish Editor & Zero-Flash Post-Stream Scroll Fix (verified & deployed):
  - Changed:
    - `crates/core/src/infra/providers/openai_compat_client/protocol.rs`, `openai_compat_client.rs`, `protocol/tests.rs`: normalized Gemini/Vertex `usageMetadata` and Ollama eval counts inside `protocol::response`; added `OpenAiCompatClient::chat_raw_messages_once` (`stream: false`) returning `OneShotChatReply { content, reasoning, usage }`; extended protocol tests verifying non-streaming `:generateContent` reasoning + `cachedContentTokenCount`.
    - `crates/core/src/runtime/theater.rs`: added serde-defaulted `stream_output: bool` (default `true`) to `TheaterSession` and `update_session_stream_output` wired through `theater_update_settings`; honored `stream_output` across `send_turn_with_parent`, `regenerate_node`, and `continue_node`, and upgraded unsupported-stream fallback to `chat_raw_messages_once`.
    - `Web/src/Service/commandBus.ts`, `Web/src/Service/theaterApi.ts`, `Web/src/UI/Theater/TheaterWindow.tsx`:
      - Added 1-click `生成方式` (`● 流式` / `◆ 一次性`) toggle inside bottom-bar `✦ 剧场设定` popover and waiting copy for one-shot mode.
      - Expanded the inline `润色` manuscript editor to fill the full reading pane height (`flex-1 min-h-0 flex flex-col`, `min-h-[380px] flex-1`) with Grimoire ledger styling and `<GrimoireButton>` actions.
      - Eliminated the post-stream flash and scroll-to-top snap by unifying `TheaterInkBleedText` run keys (`${beatKey}-r-${idx}`) across streaming & finalized branches, computing `isCompletedStream` synchronously in render, guarding against late Tauri `prose_delta` events via `sendingRef`, avoiding `beatRevealDone` flicker via `streamedTurnIdRef`, and preserving `lastKnownScrollTopRef` synchronously in `useLayoutEffect`.
  - Verified:
    - `cargo test -p elaina-core --lib "infra::providers::openai_compat_client"` (16/16 passed) & `cargo test -p elaina-core --lib theater` (13/13 passed) — PASS.
    - `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart` (all 14 frontend gates, `tsc`, `vite build` 4.13s, `cargo build -p elaina-tauri` with 0 warnings in `elaina-core`, Startup sync to `Startup/elaina-tauri-debug.exe`, SHA-256 `436FD6EBFC25F598E6DADBBA7A52A5FC11DE58ED2739F7EB46D3464C3708DAF0`) — PASS.
    - `node elaina-rs/Web/scripts/check-theater-stage.mjs` — PASS.
  - Remaining risks:
    - Live desktop confirmation of zero-flash post-stream scrolling, one-shot non-streaming UX, and full-height `润色` editor ergonomics remains for user runtime verification.
- Phase 23 Plan — Single Taskbar Window in Theater, Atomic Post-Stream Finalization (True Scroll-to-Top Fix) & Deliberate Page-Turning Ergonomics:
  - Scope:
    - Tauri shell (`crates/tauri/src/window_manager.rs`):
      1. When the managed `theater` window opens visibly (fresh build or `present_existing`), call `set_skip_taskbar(true)` on the `main` companion overlay window so Windows taskbar groups only a single entry (`Elaina · 妮可冒险谭`) instead of showing both `Elaina - イレイナ (Rust)` and Theater side-by-side.
      2. Restore `main.set_skip_taskbar(false)` automatically when `theater` is destroyed, closed via `close_window("theater")`, or torn down via `close_all_windows()`; add unit test for the taskbar visibility policy.
    - Frontend (`Web/src/UI/Theater/theaterTypography.ts`, `Web/src/UI/Theater/TheaterWindow.tsx`):
      1. Eliminate the true remaining root cause of post-stream scroll-to-top reset: in `handleSend`, `handleRegenerateCurrentPage`, and `handleContinueCurrentPage`, synchronously batch `setSending(false)`, `setPendingUserPrompt(null)`, and `setPendingNewPage(false)` alongside `setStreamingTurn(null)` and `setActiveSession(res.session)` BEFORE running background `theaterApi.getState()` refresh (previously `sending` stayed `true` while `streamingTurn` became `null` during `await getState()`, flipping `isWaitingFirstStreamBeat = true` and unmounting the entire manuscript DOM & collapsing `scrollTop` to `0`).
      2. Guard `stage_beat`, `turn_started`, and `turn_finished` event listeners with `sendingRef.current` so late Tauri IPC events cannot resurrect `streamingTurn` after finalization; also forbid `useLayoutEffect` from resetting `scrollTop = 0` when `!isViewingHistory` and `displayedStageTurn.id === streamedTurnIdRef.current`.
      3. Stop accidental mouse-wheel page flipping while reading: add persisted `wheelPageFlip` (default `false`) to `TheaterTypographyConfig` and expose `滚轮切页` in `✦ 剧场设定`; support `Alt + 滚轮` anytime for intentional wheel flips; when bare-wheel edge flipping is opted in, require a `500ms` edge-dwell pause + `360px` overscroll threshold + `850ms` cooldown; add subtle serif `‹` / `›` page-turn controls flanking `CAPUT` in the right folio rubric bar.
  - Verification Commands:
    - `cargo test -p elaina-tauri window_manager`
    - `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart`
    - `node elaina-rs/Web/scripts/check-theater-stage.mjs`
- Phase 23 Results — Single Taskbar Window in Theater, Atomic Post-Stream Finalization (True Scroll-to-Top Fix) & Deliberate Page-Turning Ergonomics (verified & deployed):
  - Changed:
    - `crates/tauri/src/window_manager.rs`: added `should_hide_main_taskbar_for_window` and `sync_main_taskbar_visibility` so opening the `theater` window visibly hides `main` from the OS taskbar (`set_skip_taskbar(true)`), keeping only `Elaina · 妮可冒险谭` in the taskbar group, and automatically restores `main.set_skip_taskbar(false)` on `WindowEvent::Destroyed`, `close_window("theater")`, and `close_all_windows()`; added unit test `theater_window_hides_main_taskbar_only_when_visible`.
    - `Web/src/UI/Theater/theaterTypography.ts`: added persisted `wheelPageFlip: boolean` (default `false`) to `TheaterTypographyConfig`.
    - `Web/src/UI/Theater/TheaterWindow.tsx`:
      - Fixed the true remaining root cause of post-stream flash/scroll-to-top reset across `handleSend`, `handleRegenerateCurrentPage`, and `handleContinueCurrentPage` by synchronously batching `setStreamingTurn(null)`, `setActiveSession(res.session)`, `setPendingUserPrompt(null)`, `setPendingNewPage(false)`, and `setSending(false)` BEFORE background `theaterApi.getState()` refresh (eliminating the transient `sending=true && streamingTurn=null` render that triggered `isWaitingFirstStreamBeat=true` and unmounted the manuscript DOM).
      - Guarded `turn_started`, `stage_beat`, and `turn_finished` event listeners with `sendingRef.current` so late Tauri IPC events cannot resurrect `streamingTurn` post-finalization, and prevented `useLayoutEffect` from resetting `scrollTop = 0` when `!isViewingHistory && displayedStageTurn?.id === streamedTurnIdRef.current`.
      - Disabled bare-wheel accidental page flipping by default (`wheelPageFlip: false`), added always-available `Alt + 滚轮` page turning, added `500ms` edge-dwell lock + `360px` overscroll threshold + `850ms` cooldown when opt-in `滚轮切页` (`✦ 剧场设定`) is enabled, and added serif `‹` / `›` page-turn buttons flanking `CAPUT` in the right folio header.
  - Verified:
    - `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart` (all 14 frontend gates including `check:window-shell`, `tsc`, `vite build` 3.04s, `cargo build -p elaina-tauri`, Startup sync to `Startup/elaina-tauri-debug.exe`, SHA-256 `48631F15347528BD9D0656D71D2A62690D3904DAAE603E8073F4C638B57730A0`) — PASS.
    - `cargo test -p elaina-tauri window_manager` (4/4 passed including `theater_window_hides_main_taskbar_only_when_visible`) — PASS.
    - `node elaina-rs/Web/scripts/check-theater-stage.mjs` — PASS.
  - Remaining risks:
    - Live Windows taskbar single-entry behavior, zero-jump post-stream scroll preservation, and header `‹` / `›` + `Alt + 滚轮` paging ergonomics remain for desktop runtime verification.
- Phase 24 Plan — Multi-Provider Image Generation Compatibility (OpenAI / Gemini / Vertex AI) & Theater Illustration Studio Overhaul:
  - Scope:
    - Rust core providers & catalog (`crates/core/src/infra/providers/image_generation.rs`, `image_generation_tests.rs`, `model_catalog.rs`):
      1. Extend `image_generation.rs` beyond `OpenaiChat | OpenaiResponses` to natively support `ProviderApiType::Gemini` and `ProviderApiType::VertexAi` via `protocol::base` + `protocol::apply_auth` (reusing Express `AQ.`, OAuth Bearer, and Service Account JSON auto-refresh + secret redaction): auto-route `*imagen*` models to `:predict` (`instances` / `parameters.aspectRatio` / `predictions[0].bytesBase64Encoded`) and Gemini native image models (e.g. `gemini-2.5-flash-image`, `gemini-3-pro-image-preview`) to `:generateContent` (`responseModalities: ["TEXT", "IMAGE"]`, `imageConfig.aspectRatio`, 5-category `safetySettings: OFF`, and native `inlineData` multi-reference image parts).
      2. Update `model_catalog.rs` `CAPABILITY_RULES` to classify Gemini image models (`flash-image`, `pro-image`, `image-preview`, `qwen-image`, `kontext`) as `capability.image_generation` and add curated Vertex AI image models (`gemini-2.5-flash-image`, `imagen-3.0-generate-002`) to `curated_vertex_ai_models()`.
      3. Update `image_generation_tests.rs` (switch unsupported `api_type` check to `Anthropic` and add tests covering Gemini `:generateContent` with reference images, Vertex AI `AQ.` `:generateContent`, and Imagen `:predict`).
    - Rust core scene & theater (`crates/core/src/service/performance/scene_visual.rs`, `crates/core/src/runtime/theater.rs`):
      1. Add `SceneGenerationParams` & `resolve_or_generate_with_params` to `SceneVisualService`: gate `ElainaSetteiCompiler` strictly on `use_elaina_settei == true` (preventing external Chara Cards from being hijacked by Elaina's character sheet/reference images), support per-request `route_override`, `extra_references`, and `force_regenerate` (bypassing cache hit so `重绘` produces a genuinely fresh illustration).
      2. Add serde-defaulted `TheaterDrawingConfig` on `TheaterSession` (`provider`, `model`, `size`, `quality`, `style_prefix`, `distill_prompt_with_llm`, `use_card_reference`, `auto_backdrop` default `false`) persisted via `theater_update_settings`.
      3. Stop silent per-turn auto-backdrop spam: only run `dispatch_async_backdrop` when `session.drawing.auto_backdrop == true`, fix invalid `"1344x768"` size to valid `"1536x1024"`, and scope `use_elaina_settei` to `companion.elaina`.
      4. Add `theater_draft_cg_prompt` (strips `[STATUS]`/`<think>`, optionally distills visual prompt with active LLM with deterministic fallback) and upgrade `theater_generate_cg` to accept optional `{ prompt, force, size, quality, provider, model, use_card_reference }` while attaching external card avatar as reference image when opted in.
    - Frontend (`Web/src/Service/settings/providerApiTypes.ts`, `Web/src/Service/commandBus.ts`, `Web/src/Service/theaterApi.ts`, `Web/src/UI/Theater/TheaterWindow.tsx`):
      1. Update Gemini / Vertex AI provider descriptions to reflect native image generation support.
      2. Wire `TheaterDrawingConfig`, `draftTheaterCgPrompt`, and extended `generateTheaterCg` payload.
      3. Build a sunlit Grimoire **「✦ 本幕插画工坊」** modal in `TheaterWindow.tsx` (zero accordions) for selecting drawing provider/model (global `image_primary` or session override across OpenAI / Gemini / Vertex AI), aspect ratio (`1536x1024` / `1024x1536` / `1024x1024` / `auto`), quality, style prefix, reference-portrait & auto-backdrop switches, AI prompt distillation & editable prompt preview, and one-click draw / forced redraw.
  - Verification Commands:
    - `cargo test -p elaina-core --lib image_generation`
    - `cargo test -p elaina-core --lib model_catalog`
    - `cargo test -p elaina-core --lib scene_visual`
    - `cargo test -p elaina-core --lib theater`
    - `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart`
    - `node elaina-rs/Web/scripts/check-theater-stage.mjs`
- Phase 24 Results — Multi-Provider Image Generation Compatibility (OpenAI / Gemini / Vertex AI) & Theater Illustration Studio Overhaul (verified & deployed):
  - Changed:
    - `crates/core/src/infra/providers/image_generation.rs` & `image_generation_tests.rs`: extended image generation beyond OpenAI-compatible endpoints to natively support `ProviderApiType::Gemini` and `ProviderApiType::VertexAi` via `protocol::base` + `protocol::apply_auth` (supporting Express `AQ.`, OAuth Bearer, and Service Account JSON auto-refresh): `*imagen*` models route to `:predict` (`instances` / `parameters.aspectRatio` / `predictions[0].bytesBase64Encoded`), while Gemini native image models (e.g. `gemini-2.5-flash-image`, `gemini-3-pro-image-preview`) route to `:generateContent` (`responseModalities: ["TEXT", "IMAGE"]`, `imageConfig.aspectRatio`, 5-category `safetySettings: OFF`, and native `inlineData` multi-reference image parts); added regression test `gemini_and_vertex_native_image_generation_support_generate_content_references_and_imagen`.
    - `crates/core/src/infra/providers/model_catalog.rs`: extended `CAPABILITY_RULES` for `capability.image_generation` (`flash-image`, `pro-image`, `qwen-image`, `kontext`) and added `gemini-2.5-flash-image` and `imagen-3.0-generate-002` to `curated_vertex_ai_models()`.
    - `crates/core/src/service/performance/scene_visual.rs` & `mod.rs`: added `SceneGenerationParams` and `resolve_or_generate_with_params` gating `ElainaSetteiCompiler` strictly behind `use_elaina_settei == true`, supporting `route_override`, `extra_references`, and `force_regenerate` with cache-busting filenames; extended unit test verifying forced regeneration bypasses disk cache and produces a fresh file path.
    - `crates/core/src/runtime/theater.rs`: added serde-defaulted `TheaterDrawingConfig` on `TheaterSession` (`auto_backdrop: false` by default, stopping silent per-turn auto-backdrop `"1344x768"` console spam; opt-in backdrop now uses valid `"1536x1024"`), persisted via `theater_update_settings`; added `theater_draft_cg_prompt` (strips `[STATUS]`/`<think>`, distills clean visual prompts via LLM with deterministic fallback); upgraded `theater_generate_cg` with custom prompt, forced redraw, size/quality/provider/model override, and external card portrait reference attachment (never applying Elaina settei to external cards).
    - `Web/src/Service/settings/providerApiTypes.ts`, `Web/src/Service/commandBus.ts`, `Web/src/Service/theaterApi.ts`, `Web/src/UI/Theater/TheaterWindow.tsx`: updated Gemini/Vertex provider hints, wired drawing config + prompt drafting + extended CG generation API, and added the sunlit Grimoire **「✦ 本幕插画工坊」** modal in Theater (provider/model compatibility selector across OpenAI/Gemini/Vertex AI, aspect ratio/quality/style prefix, character portrait reference & opt-in auto-backdrop toggles, AI visual prompt distillation & live editor, and forced redraw).
  - Verified:
    - `cargo test -p elaina-core --lib image_generation` — PASS.
    - `cargo test -p elaina-core --lib scene_visual` — PASS.
    - `cargo test -p elaina-core --lib "infra::providers::model_catalog"` (5/5) — PASS.
    - `cargo test -p elaina-core --lib theater` (13/13) — PASS.
    - `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart` (all 14 frontend gates, `tsc`, `vite build` 2.27s, `cargo build -p elaina-tauri` with 0 warnings in `elaina-core`, Startup sync to `Startup/elaina-tauri-debug.exe`, SHA-256 `48B530A9F90BBCB727E119B26F54775AC35FB2FDCD0EB63311C75E009015B139`) — PASS.
    - `node elaina-rs/Web/scripts/check-theater-stage.mjs` — PASS.
  - Remaining risks:
    - Live end-to-end image generation against real Vertex AI (`gemini-2.5-flash-image` / `imagen-3.0-generate-002`), Google AI Studio, and OpenAI image endpoints remains for desktop runtime verification.
- Phase 25 Plan — Eliminate Phantom Horizontal Scrollbar in Manuscript Reading Surface:
  - Scope:
    - `Web/src/UI/Theater/TheaterStyledRun.tsx`: switch the inline Worldbook gloss tooltip from `invisible ... group-hover/wb:visible` (`visibility: hidden`, which still expands `scrollWidth` by ~130px whenever a dotted-underline gloss term sits near the right margin) to `hidden ... group-hover/wb:block` (`display: none` when idle, zero layout footprint).
    - `Web/src/UI/Theater/TheaterWindow.tsx`: add explicit `overflow-x-hidden` on `manuscriptScrollRef` and `min-w-0 break-words` on the manuscript prose wrapper so neither tooltips nor long unbroken strings can ever introduce horizontal scrolling.
  - Verification Commands:
    - `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart`
    - `node elaina-rs/Web/scripts/check-theater-stage.mjs`
- Phase 25 Results — Eliminate Phantom Horizontal Scrollbar in Manuscript Reading Surface (verified & deployed):
  - Changed:
    - `Web/src/UI/Theater/TheaterStyledRun.tsx`: switched Worldbook inline gloss tooltip from `invisible`/`group-hover/wb:visible` (`visibility: hidden`, which still contributes its `260px` box to ancestor `scrollWidth`) to `hidden`/`group-hover/wb:block` (`display: none` when unhovered).
    - `Web/src/UI/Theater/TheaterWindow.tsx`: added explicit `overflow-x-hidden` on `manuscriptScrollRef` and `min-w-0 break-words` on the manuscript prose container.
  - Verified:
    - `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart` (all 14 frontend gates, `tsc`, `vite build` 4.91s, `cargo build -p elaina-tauri`, Startup sync to `Startup/elaina-tauri-debug.exe`, SHA-256 `79261C577E4881A5CCC89110F1177B6FE167A4EF99E8844C561897A37A79A7B0`) — PASS.
    - `node elaina-rs/Web/scripts/check-theater-stage.mjs` — PASS.
  - Remaining risks:
    - Live desktop confirmation that pages with right-edge Worldbook gloss terms never show a horizontal scrollbar remains for runtime verification.
- Phase 26 Plan — Universal SillyTavern Status-Bar Parser, Smart Placement, Fenced Code Isolation & Synced Backend Prompt Pruning:
  - Scope:
    - Rust core (`crates/core/src/service/performance/prompt_assembler.rs`):
      1. Upgrade `strip_status_blocks_for_prompt` so older historical turns automatically prune not only `[STATUS]` / `<status>` / ```` ```status ````, but also bare/generic fenced code blocks containing Unicode box-drawing frames (`┌┐└┘├┤─│╔╗╚╝═║╭╮╰╯━┃`) or high-density `Key: Value` status sheets, unfenced Unicode box-drawing status panels, `<details>` status blocks, and `【状态栏】` sections—without touching ordinary programming code blocks; keep the newest `keep_recent_status_turns` turns intact for continuity.
      2. Add unit tests verifying bare fenced box-drawing status panels (multi-section + emoji fields) are stripped from older turns while ordinary fenced Rust/JS code is preserved.
    - Frontend parser & renderer (`Web/src/UI/Theater/theaterRichText.ts`, `TheaterStyledRun.tsx`, `theaterTypography.ts`):
      1. Upgrade `extractTheaterStatusBlocks` with selectable extraction mode (`"auto" | "standard_only" | "preserve_raw"`) supporting bare/generic fenced status blocks (including unclosed trailing during streaming), unfenced Unicode box-drawing frames, `<details>` status blocks, and Markdown status tables.
      2. Upgrade `parseStatusBody` to strip box-drawing border characters, normalize wide-spaced sub-section titles (e.g. `✦ 旅 伴   艾 莉 ✦` -> `旅伴 · 艾莉`) into distinct `TheaterStatusBlock` sections, and parse multi-line descriptive status fields cleanly; add `isRichLongStatusBlocks` helper for smart placement.
      3. Teach `parseTheaterInlineRuns` & `TheaterStyledRun.tsx` to render triple-backtick fenced code blocks (`codeBlock: true`) as clean monospace parchment plates (never leaving literal ```` ``` ````) and disable action-parenthetical, inferred-dialogue, and Worldbook gloss highlighting inside fenced blocks and box-drawing lines.
      4. Add persisted `statusDisplayPlacement: "smart" | "left" | "footer" | "hidden"` (default `"smart"`) and `statusExtractMode: "auto" | "standard_only" | "preserve_raw"` (default `"auto"`) to `TheaterTypographyConfig`.
    - Theater UI (`Web/src/UI/Theater/TheaterWindow.tsx`):
      1. Implement Smart Status Placement: compact numeric/badge status stays in the left frontispiece plate; rich multi-section / long-prose status renders a clean multi-section Grimoire card at the page footer (above `续写灵感`) plus a compact summary/launch strip in the left frontispiece.
      2. Add a full-height sunlit Grimoire right slide-over 「✦ 本幕状态档案」 drawer for comfortable side-by-side inspection of multi-character long status dossiers.
      3. Upgrade `TheaterStatusCard` to handle both compact 2-column meters/badges and full-width multi-line descriptive fields; expose `状态档案` placement cycle (`智能分流` / `左侧铭牌` / `正文页尾` / `隐藏`) and `状态识别` mode cycle (`通用自动` / `仅标准标签` / `原文等宽`) in `✦ 剧场设定`.
  - Verification Commands:
    - `cargo test -p elaina-core --lib prompt_assembler`
    - `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart`
    - `node elaina-rs/Web/scripts/check-theater-stage.mjs`
- Phase 26 Results — Universal SillyTavern Status-Bar Parser, Smart Placement, Fenced Code Isolation & Synced Backend Prompt Pruning (verified & deployed):
  - Changed:
    - `crates/core/src/service/performance/prompt_assembler.rs`: upgraded `strip_status_blocks_for_prompt` with `looks_like_status_panel_body` and `strip_unfenced_box_status_blocks` to prune bare/generic fenced Unicode box-drawing and KV status panels, unfenced box frames, `<details>` status panels, and `【状态栏】` sections on turns older than `keep_recent_status_turns` (default 2) while leaving ordinary programming code blocks intact; added regression test `strips_bare_fenced_unicode_box_status_panels_while_preserving_code`.
    - `Web/src/UI/Theater/theaterRichText.ts`, `TheaterStyledRun.tsx`, `theaterTypography.ts`: upgraded `extractTheaterStatusBlocks` with selectable mode (`auto` / `standard_only` / `preserve_raw`), multi-section box-drawing parser (`parseStatusSections`, collapsing decorative spaced CJK titles like `旅 伴   艾 莉` -> `旅伴 · 艾莉` and supporting multi-line descriptive fields), `isRichLongStatusBlocks` classifier, native fenced code block (`codeBlock: true`) monospace parchment rendering, and suppression of action/dialogue inference & Worldbook gloss inside fenced blocks and box-drawing lines; persisted `statusDisplayPlacement` (default `"smart"`) and `statusExtractMode` (default `"auto"`).
    - `Web/src/UI/Theater/TheaterWindow.tsx`: implemented Smart Status Placement (compact numeric/badge status stays in left frontispiece; rich multi-section/long-prose status renders a multi-section Grimoire card at page footer + compact left launcher strip), added a full-height sunlit Grimoire right slide-over 「✦ 本幕状态档案」 drawer, upgraded `TheaterStatusCard` for mixed compact meters + multi-line narrative rows, and exposed `状态档案` placement cycle + `状态识别` mode cycle in `✦ 剧场设定`.
  - Verified:
    - `cargo test -p elaina-core --lib prompt_assembler` (6/6 passed including `strips_bare_fenced_unicode_box_status_panels_while_preserving_code`) — PASS.
    - Executable Node/esbuild verification of `theaterRichText.ts` on multi-section Unicode box-drawing sample (verified clean prose stripping, title normalization, multi-line value attachment, `isRichLongStatusBlocks === true`, and `preserve_raw` `codeBlock` isolation with zero Worldbook/dialogue bleed) — PASS.
    - `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart` (all 14 frontend gates, `tsc`, `vite build` 3.71s, `cargo build -p elaina-tauri`, Startup sync to `Startup/elaina-tauri-debug.exe`, SHA-256 `115559C548B62202F7DFFC50371B94E877F0F175AC8A14788905F565E80675F1`) — PASS.
    - `node elaina-rs/Web/scripts/check-theater-stage.mjs` — PASS.
  - Remaining risks:
    - Live desktop visual ergonomics across diverse third-party SillyTavern character cards with custom HTML/ASCII status blocks remain for user runtime verification.
- Phase 27 Plan — Continuous In-Place Left-Folio Status Expansion & Broken-Bar (`¦`) / Bracket Parser Polish:
  - Scope:
    - Rust core (`crates/core/src/service/performance/prompt_assembler.rs`) & Frontend parser (`Web/src/UI/Theater/theaterRichText.ts`):
      1. Add Unicode broken vertical bar `¦` (`U+00A6`) to box-drawing edge detection/stripping in both `prompt_assembler.rs` and `theaterRichText.ts` so `¦`-bordered cards leave zero leading/trailing `¦` artifacts or dangling `\n¦` continuation lines.
      2. Trim outer decorative corner brackets (`『...』` / `「...」`) from parsed status keys/values when a card wraps a whole pipe-separated header row inside `『 ... 』`.
    - Theater UI (`Web/src/UI/Theater/TheaterWindow.tsx`):
      1. Remove the detached right-side floating `本幕状态档案` drawer that overlapped the reading surface; instead expand the status dossier **in place inside the Left Folio arched parchment frame** (upward from the bottom status bar) using continuous engraved Grimoire typography (no nested floating boxes), keeping `MascotCanvas` mounted (`hidden` while viewing dossier) for zero-reload 0ms toggling between Portrait and Status Dossier.
      2. Stop duplicating status cards at the bottom of the right page in default `智能` mode (Left Folio = Portrait & Status Dossier, Right Folio = pure story manuscript); keep `页尾` available in `✦ 剧场设定 → 状态档案` for users who explicitly want status appended to the page footer.
  - Verification Commands:
    - `cargo test -p elaina-core --lib prompt_assembler`
    - `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart`
    - `node elaina-rs/Web/scripts/check-theater-stage.mjs`
- Phase 27 Results — Continuous In-Place Left-Folio Status Expansion & Broken-Bar (`¦`) / Bracket Parser Polish (verified & deployed):
  - Changed:
    - `crates/core/src/service/performance/prompt_assembler.rs` & `Web/src/UI/Theater/theaterRichText.ts`: added Unicode broken vertical bar `¦` (`U+00A6`) to box-drawing edge detection and stripping across both backend pruning and frontend extraction, and trimmed outer decorative corner brackets (`『...』`/`「...」`) from parsed status keys/values.
    - `Web/src/UI/Theater/TheaterWindow.tsx`: removed the detached right-side floating `本幕状态档案` drawer and replaced it with a continuous in-place Left-Folio expansion inside the arched sunlit parchment frame (with subtle `角色立绘 · 状态档案` switch in the arch header, continuous Grimoire section dividers without nested floating cards, bottom `收起回立绘 ▾` bar, and hidden-preserving `MascotCanvas` mounting for 0ms toggle without Live2D reload); eliminated duplicate status rendering on the right page in default `智能` mode (keeping `页尾` as an explicit option in `✦ 剧场设定`).
  - Verified:
    - Node/esbuild executable parser verification on `¦`-bordered & `『...』`-wrapped status sample (zero `¦` or bracket artifacts) — PASS.
    - `cargo test -p elaina-core --lib prompt_assembler` (6/6 passed) — PASS.
    - `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart` (all 14 frontend gates, `tsc`, `vite build` 3.75s, `cargo build -p elaina-tauri`, Startup sync to `Startup/elaina-tauri-debug.exe`, SHA-256 `5CA5C4D12858D45320753E20BB25BCE222A04AE506D9F2E908CC4A2A701A5189`) — PASS.
    - `node elaina-rs/Web/scripts/check-theater-stage.mjs` — PASS.
  - Remaining risks:
    - Live desktop visual smoothness of the in-place Left-Folio expansion and portrait/dossier toggle remains for runtime verification.
- Phases 28–30 Plan — Full SillyTavern High-Tier Card Compatibility (Stage A: MVU Variable Engine, Stage B: ST-Prompt-Template EJS Evaluator, Stage C: Sandboxed HTML/CSS/JS `TavernHelper` Renderer):
  - Scope:
    - Stage A (Phase 28 — MVU Structured Variable Engine):
      1. Add `crates/core/src/service/performance/mvu_engine.rs` supporting `[initvar]`/`[InitVar]` JSON/YAML/`<initvar>` parsing from enabled or disabled card lorebook entries, `<UpdateVariable>`/`<updatevariable>`/`<JSONPatch>` extraction & mutation via both RFC 6902 JSON Patch (`add`/`replace`/`remove`/`move`/`copy`) and `_.set`/`_.add`/`_.assign`/`_.insert`/`_.remove` helpers, prompt YAML formatting (`format_stat_data_for_prompt`), and clean prose/history stripping.
      2. Extend `cbs_macros.rs` with `stat_data` lookup (`{{format_message_variable::stat_data}}`, `{{get_message_variable::stat_data}}`, `{{weekday}}`, `{{d100}}`/`{{d20}}`).
      3. Update `regex_engine.rs` so `markdown_only` HTML/CSS/JS UI-producing regex scripts are skipped during backend plain-text storage (keeping `display_text` clean and lightweight while Stage C evaluates them live in sandboxed iframes).
      4. Persist branch-safe `stat_data` and `raw_output` on `TheaterStoryNode` / `TheaterTurn` in `theater.rs`; initialize on session creation, propagate & mutate across `send_turn`/`regenerate_node`/`continue_node`, add `theater_update_stat_data`, and map `stat_data` natively into Left-Folio Grimoire `TheaterStatusBlock[]`.
    - Stage B (Phase 29 — `ST-Prompt-Template` EJS Evaluator):
      1. Add pure-Rust `boa_engine = "0.20"` to `crates/core/Cargo.toml` and build `crates/core/src/service/performance/ejs_template.rs` with bounded execution limits (`loop_iteration_limit`, `recursion_limit`, zero OS/network/DOM access).
      2. Support full EJS syntax (`<% %>`, `<%_ _%>`, `<%- %>`, `<%= %>`, `<%# %>`, rewritten `await getwi`/`await getvar`) with `getvar(path, opts?)`, `setvar(path, val)`, `getwi(book, entryName)` (searching both enabled & disabled lorebook entries), `print`/`echo`, `char`, `user`, `lastUserMessage`, `lastCharMessage`, `variables`, and lightweight `_` helpers (`_.get`, `_.set`, `_.has`, `_.isEmpty`, `_.cloneDeep`, `_.clamp`).
      3. Integrate EJS evaluation into `prompt_assembler.rs` across character fields, activated lorebooks, author notes, and preset prompts, recording hits/warnings in `PromptAssemblyTrace`.
    - Stage C (Phase 30 — Sandboxed `iframe` HTML/CSS/JS Renderer & `TavernHelper` Bridge):
      1. Add `Web/src/UI/Theater/TheaterHtmlWidget.tsx` evaluating `markdownOnly` HTML/CSS/JS regex scripts against turn `rawOutput` + live `statData` inside strictly isolated `<iframe sandbox="allow-scripts">` (no `allow-same-origin`, zero Tauri IPC / parent DOM access) with ResizeObserver auto-height and pre-seeded synchronous `window.TavernHelper` + `window.Mvu` shim (`getVariables`, `replaceVariables`, `insertOrAssignVariables`, `getChatMessages`, `getCurrentMessageId`, `getLastMessageId`, `triggerSlash`, `eventOn`/`eventEmit`, `getCurrentPersonaName`, `getCharData`).
      2. Integrate into `TheaterWindow.tsx` with per-session `卡内前端面板` toggle (`✦ 剧场设定`), seamless `羊皮纸档案` / `卡内面板` view toggle inside the Left Folio Status Dossier (plus wide-panel modal expand for wide RPG dashboards), and inline rendering for non-status card widgets (`【首页】`, `<CreateCardPlaceHolder/>`, `<customized>`).
  - Verification Commands:
    - `cargo test -p elaina-core --lib mvu_engine`
    - `cargo test -p elaina-core --lib ejs_template`
    - `cargo test -p elaina-core --lib prompt_assembler`
    - `cargo test -p elaina-core --lib theater`
    - `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart`
    - `node elaina-rs/Web/scripts/check-theater-stage.mjs`
- Phases 28–30 Results — Native MVU Engine, Sandboxed Boa EJS Evaluator & `TavernHelper` HTML Widget Renderer (verified & deployed):
  - Changed:
    - Stage A (Phase 28):
      - Added `crates/core/src/service/performance/mvu_engine.rs` (`extract_init_stat_data`, `extract_and_apply_mvu_updates`, `format_stat_data_for_prompt`, `get_stat_data_path`, `set_stat_data_path`, `strip_mvu_tags_for_display_and_history`) supporting JSON/YAML/Chinese-colon YAML/`<initvar>` from enabled or disabled lorebook entries, RFC 6902 JSON Patch, and `_.set`/`_.add`/`_.assign`/`_.insert`/`_.remove`.
      - Extended `cbs_macros.rs` (`stat_data` lookup for `{{format_message_variable::...}}` and `{{get_message_variable::...}}`, plus `{{weekday}}` and `{{dN}}` shorthand dice).
      - Updated `regex_engine.rs` (`is_html_ui_regex_script`) so `markdown_only` HTML/CSS/JS UI widget scripts are skipped during backend plain-text storage.
      - Updated `prompt_assembler.rs` (`strip_status_blocks_for_prompt` and `strip_direct_narrative_tags_for_stream` strip MVU blocks & placeholder tags cleanly) and `theater.rs` (branch-safe `stat_data` + `raw_output` persisted on `TheaterTurn`/`TheaterStoryNode`, initialized on `create_session`/`regenerate_node`, updated on `send_turn_with_parent`/`continue_node`, plus `theater_update_stat_data` write action).
    - Stage B (Phase 29):
      - Added pure-Rust `boa_engine = "0.20"` to `crates/core/Cargo.toml` and implemented `crates/core/src/service/performance/ejs_template.rs` with bounded loop/recursion limits (`25,000` / `128`), `<% %>`/`<%_ _%>`/`<%- %>`/`<%= %>`/`<%# %>`, synchronous `await getwi`/`await getvar` rewriting, nested `getwi` evaluation (including disabled lorebook entries), `print`/`echo`, and lightweight `_` helpers.
      - Integrated EJS evaluation before CBS expansion across character fields, lorebook hits, persona/summary/author note, and preset prompt blocks in `prompt_assembler.rs`, recording evaluation counts & warnings in `PromptAssemblyTrace`.
    - Stage C (Phase 30):
      - Added `updateTheaterStatData` (`theater_update_stat_data`) and `statData`/`rawOutput` fields across `Web/src/Service/commandBus.ts` and `Web/src/Service/theaterApi.ts`, plus `enableCardHtmlWidgets` toggle in `Web/src/UI/Theater/theaterTypography.ts`.
      - Added `convertStatDataToStatusBlocks` in `Web/src/UI/Theater/theaterRichText.ts` to map any MVU `stat_data` JSON tree (filtering `$` metadata keys and unwrapping `[value, doc]` 2-tuples) directly into the Left-Folio Sunlit Grimoire Status Dossier.
      - Added `Web/src/UI/Theater/TheaterHtmlWidget.tsx` rendering card `markdownOnly` HTML/CSS/JS widgets inside strictly sandboxed `<iframe sandbox="allow-scripts">` (no `allow-same-origin`, zero Tauri IPC) with pre-seeded synchronous `window.TavernHelper` + `window.Mvu` + `window.SillyTavern.getContext()` bridge, `ResizeObserver` auto-height, and parent `postMessage` handlers for variable writeback and `/send`/`/setinput`/`/echo`/`/trigger` slash commands.
      - Integrated into `Web/src/UI/Theater/TheaterWindow.tsx`: `卡内前端` toggle in `✦ 剧场设定`, `羊皮纸档案` / `卡内原版面板` switch + `宽幅 ⤢` modal inside the Left-Folio Status Dossier, and sandboxed inline card widgets in the manuscript flow.
  - Verified:
    - `cargo test -p elaina-core --lib` across all 6 suites (`mvu_engine` 2/2, `ejs_template` 2/2, `cbs_macros` 4/4, `regex_engine` 2/2, `prompt_assembler` 6/6, `runtime::theater` 9/9) — PASS.
    - Frontend Node/esbuild smoke verification for `convertStatDataToStatusBlocks` (tuple unwrapping + `$meta` filtering) & `extractCardHtmlWidgets` (synthesized `<StatusPlaceHolderImpl/>` HTML extraction) — PASS.
    - `node elaina-rs/Web/scripts/check-theater-stage.mjs` — PASS.
    - `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart` (all 14 frontend gates, `tsc`, `vite build`, `cargo build -p elaina-tauri`, Startup sync to `Startup/elaina-tauri-debug.exe`, `51.6 MB`, SHA-256 `F4946BCF136FAE6C2B1F92D58056B78E2B752F8BD65172E7A7A7C158469D5A4B`) — PASS.
  - Remaining risks:
    - Live desktop visual verification with complex third-party cards (especially cards that depend on external CDN scripts/CSS or uncommon SillyTavern DOM hooks beyond `TavernHelper`/`Mvu`/`SillyTavern.getContext`) remains for runtime testing; `羊皮纸档案` always remains available as the guaranteed fallback view.
- Phases 31–33 Plan — GVU Composite Bundle Import, Guided Generation & Impersonate, and Universal Structured Memory Ledger (`ST-Memory-Enhancement`):
  - Scope:
    - Phase 31 (Native GVU Composite Bundle Importer):
      1. Extend `crates/core/src/service/performance/preset_importer.rs` with GVU bundle detection (`{ "gvu包", "世界书", "正则" }`) so both `import_sillytavern_worldbook_json` and `TheaterManager::import_worldbook_json` seamlessly unpack GVU bundles into worldbooks (`enabled_globally = false`) plus optional bundled regex scripts (`[GVU]` prefix, disabled by default, deduped by id).
      2. Add unit tests using neutral fantasy GVU bundle fixtures.
    - Phase 32 (Guided Single-Turn OOC Director Note + Impersonate + Quick Prompts):
      1. Extend `PromptAssemblyInput` (`prompt_assembler.rs`) and `TheaterManager::send_turn_with_parent` (`theater.rs`) with an ephemeral `guided_instruction: Option<&str>` injected at `@D0` only for that turn (never saved to `author_note` or chat history).
      2. Add `TheaterManager::impersonate_reply` + `theater_impersonate` write action so the active LLM drafts an in-character `{{user}}` reply/action into the composer based on current branch context, persona, worldbooks, `stat_data`, and optional user hint.
      3. Add persisted `quickPrompts` (OOC / direct-send chips) to `TheaterTypographyConfig` and expose a compact `导戏` popover in `TheaterWindow.tsx` (single-turn OOC input, custom quick prompt chips, and `✦ 替我发言` button).
    - Phase 33 (Universal Structured Memory Ledger — `ST-Memory-Enhancement` style):
      1. Create `crates/core/src/service/performance/memory_table.rs` defining `TheaterMemoryTable`, default 4-sheet Grimoire ledger (`时空与场景`, `人物与关系`, `重要事件`, `物品与约定`), compact Markdown prompt rendering, `<MemoryTableUpdate>` incremental row mutation parser (`add`/`update`/`delete`), and prose/stream tag stripping.
      2. Persist `memory_tables`, `memory_table_enabled`, and `memory_table_auto_extract` on `TheaterSession` (`theater.rs`); wire into `prompt_assembler.rs` and `send_turn_with_parent` / `continue_node`; add `theater_update_memory_tables` and `theater_refresh_memory_tables` (LLM-driven backfill from recent chapter prose) commands.
      3. Add a third `记忆表册` tab inside the `备忘` Grimoire drawer in `TheaterWindow.tsx` with toggle switches, `✦ AI 梳理填表`, sheet switcher, inline cell editing, row add/delete, and template initialization.
  - Verification Commands:
    - `cargo test -p elaina-core --lib preset_importer`
    - `cargo test -p elaina-core --lib memory_table`
    - `cargo test -p elaina-core --lib prompt_assembler`
    - `cargo test -p elaina-core --lib theater`
    - `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart`
    - `node elaina-rs/Web/scripts/check-theater-stage.mjs`
- Phases 31–33 Results — GVU Composite Bundle Import, Guided Generation & Impersonate, and Universal Structured Memory Ledger (verified & deployed):
  - Changed:
    - Phase 31 (`crates/core/src/service/performance/preset_importer.rs`, `crates/core/src/runtime/theater.rs`): added `import_worldbook_or_gvu_bundle_json` detecting `{ "gvu包", "世界书", "正则" }` composite bundles, unpacking worldbooks (`enabled_globally: false`) and deduped bundled regex scripts (`[GVU]` prefix, disabled by default) seamlessly inside `TheaterManager::import_worldbook_json`.
    - Phase 32 (`prompt_assembler.rs`, `theater.rs`, `commandBus.ts`, `theaterApi.ts`, `theaterTypography.ts`, `TheaterWindow.tsx`): added ephemeral single-turn `@D0` `guided_instruction` injection (auto-cleared after send, restored on send failure), `TheaterManager::impersonate_reply` (`theater_impersonate` drafting in-character `{{user}}` replies into composer), persisted customizable `quickPrompts` (OOC guide / direct reply chips), and a compact `导戏` popover in the composer toolbar.
    - Phase 33 (`crates/core/src/service/performance/memory_table.rs`, `prompt_assembler.rs`, `theater.rs`, `Web/src/UI/Theater/TheaterMemoryLedgerPanel.tsx`, `TheaterWindow.tsx`): added card-agnostic 4-sheet Grimoire Memory Ledger (`时空与场景`, `人物与关系`, `重要事件`, `物品与约定`), Markdown prompt injection, `<MemoryTableUpdate>` incremental row mutation (`add`/`update`/`upsert`/`delete`/`clear`) with clean stream/history stripping, `theater_update_memory_tables`, `theater_refresh_memory_tables` (LLM-driven backfill from recent chapter prose), and the inline-editable `▤ 记忆表册` tab inside the `备忘` drawer.
  - Verified:
    - `cargo test -p elaina-core --lib` across `preset_importer` (2/2), `memory_table` (2/2), `prompt_assembler` (6/6), `runtime::theater` (9/9) — PASS.
    - `node elaina-rs/Web/scripts/check-theater-stage.mjs` — PASS.
    - `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart` (all 14 frontend gates, `tsc`, `vite build` 2.33s, `cargo build -p elaina-tauri`, Startup sync to `Startup/elaina-tauri-debug.exe`, `51.7 MB`, SHA-256 `E70F3D2BF08584B943A3E2EB3D10F9F176D5958C25969984F273BD6A8A31ED84`) — PASS.
  - Remaining risks:
    - Live runtime verification of LLM `<MemoryTableUpdate>` adherence, `✦ AI 梳理填表`, and `✦ 替我发言` across different model providers remains for interactive desktop testing.
- Phase 34 Plan — Strict Paired Fence Scanner, Full Unicode Box-Drawing Range (`U+2500..U+257F`) & In-Place Sandboxed HTML Block Rendering:
  - Scope:
    1. Replace the partial hand-listed box-drawing character set with the complete Unicode Box Drawing block (`U+2500..=U+257F`) plus `¦` (`U+00A6`) and `｜` (`U+FF5C`) in both `crates/core/src/service/performance/prompt_assembler.rs` and `Web/src/UI/Theater/theaterRichText.ts`, eliminating stray dashed vertical bars (`┆`/`┊`/`|`) inside Left-Folio status dossiers.
    2. Replace non-paired fenced-block regexes with a single-pass strict open/close paired fence scanner in both `prompt_assembler.rs` and `theaterRichText.ts` so a preceding ```` ```html ```` (or any other language fence) can never throw subsequent bare ```` ``` ```` status fences out of phase (eliminating duplicate/stale status panels).
    3. Extract LLM-authored ```` ```html ... ``` ```` blocks (preserving `<style>` and `<script>`) in `extractTheaterStatusBlocks` with exact in-place markers (`@@ELAINA_HTML_BLOCK_N@@`), and render them in-place inside `<TheaterHtmlWidget sandbox="allow-scripts">` in `TheaterWindow.tsx` when `enableCardHtmlWidgets` is enabled.
  - Verification Commands:
    - Node/esbuild regression test reproducing mixed ```` ```html ```` + ```` ``` ```` box-status (`┆`/`╔═`) in one turn
    - `cargo test -p elaina-core --lib prompt_assembler`
    - `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart`
    - `node elaina-rs/Web/scripts/check-theater-stage.mjs`
- Phase 34 Results — Strict Paired Fence Scanner, Full Unicode Box-Drawing Strip & In-Place Sandboxed HTML Rendering (verified & deployed):
  - Changed:
    - `crates/core/src/service/performance/prompt_assembler.rs` & `Web/src/UI/Theater/theaterRichText.ts`: expanded box-drawing detection/stripping to the full Unicode Box Drawing range `U+2500..=U+257F` plus `¦` (`U+00A6`) and `｜` (`U+FF5C`) / edge `|`, eliminating stray `┆`/`|` artifacts inside Left-Folio status dossiers.
    - Replaced non-paired fenced-block regexes with a single-pass strict open/close paired fence scanner (` ```lang\n...\n``` `) in both `prompt_assembler.rs` and `theaterRichText.ts` so a preceding ```` ```html ```` block can never desync subsequent bare ```` ``` ```` status fences (fixing duplicate/stale status blocks).
    - Extracted LLM-authored ```` ```html ... ``` ```` (and standalone `<!DOCTYPE html>...</html>`) blocks intact with `<style>`/`<script>` preserved via `inlineHtmlBlocks` + `@@ELAINA_HTML_BLOCK_N@@` markers, and rendered them in-place inside `<TheaterHtmlWidget sandbox="allow-scripts">` in `Web/src/UI/Theater/TheaterWindow.tsx`.
  - Verified:
    - Node/esbuild mixed ```` ```html ```` + ```` ``` ```` `┆`-bordered status regression check (HTML + `<style>` preserved, both status blocks extracted cleanly, zero stray box chars) — PASS.
    - `cargo test -p elaina-core --lib prompt_assembler` (6/6 passed, including mixed HTML + `┆`-bordered box-status pruning test) — PASS.
    - `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart` (all 14 frontend gates, `tsc`, `vite build` 2.26s, `cargo build -p elaina-tauri`, Startup sync to `Startup/elaina-tauri-debug.exe`, `51.7 MB`, SHA-256 `4ED615D4BFC0B2343841F5421F47E23D9364677DFC4C36C50301C8A6781F4A21`) — PASS.
    - `node elaina-rs/Web/scripts/check-theater-stage.mjs` — PASS.
  - Remaining risks:
    - Live desktop visual check on the existing `CAPUT III` page remains for runtime confirmation after restarting the updated debug binary.
- Phase 35 Plan — Complete `TavernHelper` Opening-Switch & Message-Mutation Shim (`setChatMessage`, `setChatMessages`, `createChatMessages`, `include_swipes`, `tavern_events`):
  - Scope:
    1. Populate `chatMessages[0].swipes` (`[card.firstMes, ...card.alternateGreetings]` with `{{user}}`/`{{char}}` expansion), `swipe_id`, and `charData.alternate_greetings` in `Web/src/UI/Theater/TheaterHtmlWidget.tsx`.
    2. Implement `setChatMessage`, `setChatMessages`, `createChatMessages`, lowercase `window.tavernHelper` alias, and `window.tavern_events` inside the strict `<iframe sandbox="allow-scripts">` bridge, forwarding mutations to parent via source-validated `postMessage`.
    3. Wire `onSetMessage` and `onCreateMessages` in `Web/src/UI/Theater/TheaterWindow.tsx`, and update `TheaterManager::edit_node` in `crates/core/src/runtime/theater.rs` to keep `raw_output` and CBS/MVU display stripping in sync when switching opening greetings.
  - Verification Commands:
    - `cargo test -p elaina-core --lib runtime::theater`
    - `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart`
    - `node elaina-rs/Web/scripts/check-theater-stage.mjs`
- Phase 35 Results — Complete `TavernHelper` Opening-Switch & Message-Mutation Shim (verified & deployed):
  - Changed:
    - `Web/src/UI/Theater/TheaterHtmlWidget.tsx`: added `swipes` (`[firstMes, ...alternateGreetings]` with `{{user}}`/`{{char}}` expansion) & `swipe_id` on opening message `0`, exposed `first_mes` & `alternate_greetings` in `getCharData()`, implemented `setChatMessage`, `setChatMessages`, `createChatMessages`, lowercase `window.tavernHelper` alias, and `window.tavern_events` inside the strict `<iframe sandbox="allow-scripts">` bridge, forwarding mutations via source-validated `postMessage`.
    - `Web/src/UI/Theater/TheaterWindow.tsx`: wired `handleWidgetSetMessage` (edits target opening/stage node via `theaterApi.editNode` and refreshes active session) and `handleWidgetCreateMessages` (forwards user messages to `handleSend`) across all 4 `<TheaterHtmlWidget>` mount sites.
    - `crates/core/src/runtime/theater.rs`: updated `TheaterManager::edit_node` to persist `raw_output` and strip MVU control tags on `display_text` so switched opening greetings retain both clean prose and live HTML widget / MVU rendering.
  - Verified:
    - `cargo test -p elaina-core --lib runtime::theater` (9/9 passed) — PASS.
    - `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart` (all 14 frontend gates, `tsc`, `vite build` 2.52s, `cargo build -p elaina-tauri`, Startup sync to `Startup/elaina-tauri-debug.exe`, `51.7 MB`, SHA-256 `DA1BC333AE905617637BBC58C91AF93A8406B017699D4CF81FA2E92ED61A3DAD`) — PASS.
    - `node elaina-rs/Web/scripts/check-theater-stage.mjs` — PASS.
  - Remaining risks:
    - Live click-through verification of interactive opening switch buttons inside the updated debug build remains for runtime confirmation.
- Phase 36 Plan — Session Opening Greeting Tagging, Auto-Title Sync & Drawer Opening Preview:
  - Scope:
    1. Add serde-defaulted `greeting_index: Option<usize>` on `TheaterSession` (`crates/core/src/runtime/theater.rs`); auto-label multi-greeting new sessions (`<card> · 开场白 N`), record `greeting_index` on `create_session`, `regenerate_node`, and `edit_node` (accepting optional `greeting_index` and auto-updating default auto-generated titles on opening switch).
    2. Emit `greetingIndex` (with automatic fallback matching against `first_mes` / `alternate_greetings` for existing legacy sessions) and a concise plain-text `openingPreview` in `TheaterManager::snapshot()`.
    3. Display crisp `开场白 N` badges and 1-line opening excerpts on each session row inside the `冒险谭 · 角色与卷宗` drawer in `Web/src/UI/Theater/TheaterWindow.tsx`, and pass `swipeId` as `greetingIndex` from `handleWidgetSetMessage`.
  - Verification Commands:
    - `cargo test -p elaina-core --lib runtime::theater`
    - `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart`
    - `node elaina-rs/Web/scripts/check-theater-stage.mjs`
- Phase 36 Results — Session Opening Greeting Tagging, Auto-Title Sync & Drawer Opening Preview (verified & deployed):
  - Changed:
    - `crates/core/src/runtime/theater.rs`: added serde-defaulted `greeting_index: Option<usize>` on `TheaterSession`; auto-titled multi-greeting sessions as `<card> · 开场白 N` on `create_session`; updated `greeting_index` and auto-generated titles on `regenerate_node` (alternate greeting switch) and `edit_node` (root node switch via `greeting_index` while preserving user-renamed titles); added `infer_session_greeting_index` (backward-compatible matching for legacy sessions) and `extract_session_opening_preview` in `TheaterManager::snapshot()`.
    - `Web/src/Service/commandBus.ts`, `Web/src/Service/theaterApi.ts`, `Web/src/UI/Theater/TheaterWindow.tsx`: added `greetingIndex` and `openingPreview` to session summaries, rendered crisp `开场白 N` badges and 1-line opening excerpts on each chapter row inside `冒险谭 · 角色与卷宗`, and wired `swipeId` -> `greetingIndex` + sidebar refresh inside `handleWidgetSetMessage`.
  - Verified:
    - `cargo test -p elaina-core --lib runtime::theater` (9/9 passed) — PASS.
    - `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart` (all 14 frontend gates, `tsc`, `vite build` 2.23s, `cargo build -p elaina-tauri`, Startup sync to `Startup/elaina-tauri-debug.exe`, `51.8 MB`, SHA-256 `58B2B54F22F9F8A118285528EDE36BA1B3AF4C761596A251EA553FAC459575B8`) — PASS.
    - `node elaina-rs/Web/scripts/check-theater-stage.mjs` — PASS.
  - Remaining risks:
    - Live visual check of the drawer badges & opening preview lines across existing multi-greeting sessions remains for runtime confirmation.
- Phase 37 Plan — Card-Native Player Identity Mode, Per-Session `{{user}}` Override & Per-Card Persona Memory:
  - Scope:
    1. Add `PERSONA_CARD_NATIVE_ID` (`"__card_native__"`), serde-defaulted `user_name_override: Option<String>` on `TheaterSession`, and `card_persona_prefs: BTreeMap<String, TheaterCardPersonaPref>` on `TheaterCatalog` in `crates/core/src/runtime/theater.rs`.
    2. Update `resolve_effective_persona` so `"__card_native__"` suppresses external `persona.description` injection completely (letting card/lorebook built-in player identity take full effect), while `user_name_override` overrides `{{user}}` for the current session only.
    3. Persist per-card persona & name preference in `update_session_narrative_meta` and auto-inherit it in `create_session` for subsequent chapters under the same card.
    4. Expose `✦ 跟随卡内自带身份（不注入外部人设描述）` and the optional per-session `{{user}}` call-name input in `TheaterWindow.tsx` (`备忘 → 人设 · 作者注`), and sync `activePersonaName` in `TheaterHtmlWidget` seed context.
  - Verification Commands:
    - `cargo test -p elaina-core --lib runtime::theater`
    - `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart`
    - `node elaina-rs/Web/scripts/check-theater-stage.mjs`
- Phase 37 Results — Card-Native Player Identity Mode, Per-Session `{{user}}` Override & Per-Card Persona Memory (verified & deployed):
  - Changed:
    - `crates/core/src/runtime/theater.rs`: added `PERSONA_CARD_NATIVE_ID = "__card_native__"`, `TheaterCardPersonaPref`, `TheaterCatalog::card_persona_prefs`, and `TheaterSession::user_name_override`; unified `resolve_persona_for_ids` / `resolve_effective_persona` so `"__card_native__"` leaves `description` empty (suppressing `# 玩家人设档案` injection in `prompt_assembler.rs`) while preserving `{{user}}` macro expansion and optional `user_name_override`; updated `update_session_narrative_meta` to persist per-card persona & call-name preferences (and clear them when reverted to global default); updated `create_session` to auto-inherit saved per-card preferences and expand the opening greeting with the inherited call-name; extended `user_persona_crud_and_session_notes_persist_across_reload` to verify card-native suppression, call-name override, per-card inheritance across new chapters, and reload persistence.
    - `Web/src/Service/commandBus.ts`, `Web/src/Service/theaterApi.ts`, `Web/src/UI/Theater/TheaterWindow.tsx`: added `THEATER_PERSONA_CARD_NATIVE_ID` and `userNameOverride` end-to-end; added `✦ 跟随卡内自带身份（不注入外部人设描述）` option, contextual parchment hint, and optional `本篇称呼覆盖（{{user}}）` input in `备忘 → ◆ 人设 · 作者注`; updated `activePersonaName` so `TheaterHtmlWidget` (`getCurrentPersonaName()`) reflects `userNameOverride` and card-native fallback accurately.
  - Verified:
    - `cargo test -p elaina-core --lib runtime::theater` (9/9 passed, including new Phase 37 assertions) — PASS.
    - `node elaina-rs/Web/scripts/check-theater-stage.mjs` — PASS.
    - `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart` (all 14 frontend gates, `tsc`, `vite build` 2.26s, `cargo build -p elaina-tauri`, Startup sync to `Startup/elaina-tauri-debug.exe`, `51.8 MB`, SHA-256 `14E71C5362569E404151CF69359434D2783DDF473549B55AAF7F10D29427ED60`) — PASS.
  - Remaining risks:
    - Live UI verification in the restarted debug binary (toggling card-native mode, saving a per-session call-name, and creating a fresh chapter to confirm inheritance) remains for runtime confirmation.
- Phase 38 Plan — Frontend Native-JS `markdownOnly` Display Regex Pipeline, Parchment Foldables/Banners, Truncated Protocol Block Guard & Drop-Cap Safety:
  - Scope:
    1. Add `isFullHtmlWidgetReplaceString` in `Web/src/UI/Theater/TheaterHtmlWidget.tsx` so full HTML/CSS/JS widgets (`<!doctype>`, `<html>`, `<script>`, `<style>`, `<iframe>`, fenced ` ```html `) route to sandboxed `<TheaterHtmlWidget>` while lightweight `<details>` foldables and `<div>` badges stay in the parchment prose renderer.
    2. Add `applyTheaterDisplayRegexScripts` in `Web/src/UI/Theater/theaterRichText.ts` using browser-native JS `RegExp` (full support for ES2018 variable-length lookbehind `(?<!...)` and large patterns skipped by Rust `fancy-regex`) over merged `global + activePreset + activeCard` display scripts (`ai_output` + `markdownOnly || !promptOnly`), stripping raw tags of full-HTML widgets to avoid raw tag leakage.
    3. Extend `extractTheaterStatusBlocks` in `Web/src/UI/Theater/theaterRichText.ts` to extract generic `<details><summary>...</summary>...</details>` into `inlineFoldBlocks` (`@@ELAINA_FOLD_BLOCK_N@@`), lightweight single-line HTML `<div>` banners into `inlineBannerBlocks` (`@@ELAINA_BANNER_BLOCK_N@@`), and unclosed truncated trailing custom protocol tags (e.g. mid-stream API-filtered `<ta_hub>{"version":1,...`) into a clearly labeled truncated foldout instead of leaking raw JSON into prose.
    4. Wire `activePreset` + merged display regex scripts into `TheaterWindow.tsx` (`parsedRevealedBeats` and `cardHtmlWidgets`), render sunlit parchment `<details>` foldables and compact banner pills inline, and tighten `canUseDropCap` so only leading CJK/Latin characters (never raw `<` tags or punctuation) receive drop-cap styling.
    5. Add regression assertions to `Web/scripts/check-theater-stage.mjs`.
  - Verification Commands:
    - `node elaina-rs/Web/scripts/check-theater-stage.mjs`
    - `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart`
- Phase 38 Results — Frontend Native-JS `markdownOnly` Display Regex Pipeline, Parchment Foldables/Banners, Truncated Protocol Block Guard & Drop-Cap Safety (verified & deployed):
  - Changed:
    - `Web/src/UI/Theater/TheaterHtmlWidget.tsx`: added `isFullHtmlWidgetReplaceString` so full HTML/CSS/JS interactive widgets (`<!doctype>`, `<html>`, `<script>`, `<style>`, `<iframe>`, fenced ` ```html `) route to sandboxed `<TheaterHtmlWidget>` while lightweight `<details>` foldables and single-line `<div>` badges stay in the parchment prose renderer.
    - `Web/src/UI/Theater/theaterRichText.ts`: added `applyTheaterDisplayRegexScripts` using browser-native JS `RegExp` (supporting ES2018 variable-length lookbehinds `(?<!...)` and large patterns skipped by Rust `fancy-regex`) over merged `global + activePreset + activeCard` display scripts; extended `extractTheaterStatusBlocks` with generic `<details>` -> `inlineFoldBlocks` (`@@ELAINA_FOLD_BLOCK_N@@`), lightweight single-line `<div>` -> `inlineBannerBlocks` (`@@ELAINA_BANNER_BLOCK_N@@`), and unclosed truncated trailing custom protocol tag guard (`isTruncated: true` foldout).
    - `Web/src/UI/Theater/TheaterWindow.tsx`: resolved `activePreset` and `mergedDisplayRegexScripts` (`global + preset + card`), passed them to both `extractTheaterStatusBlocks` and `extractCardHtmlWidgets`, rendered sunlit parchment `<details>` foldouts and compact banner pills in-place, and tightened the drop-cap lead-tag strip regex to only known inline formatting tags so raw `<` or punctuation never triggers drop-cap styling.
    - `Web/scripts/check-theater-stage.mjs`: added executable regression checks covering preset display regex with lookbehind, `<details>` foldables, `<div>` time banners, full-HTML widget stripping, and unclosed truncated protocol blocks.
  - Verified:
    - `node elaina-rs/Web/scripts/check-theater-stage.mjs` — PASS.
    - Local dry-run replay against the latest saved session turn in `Data/Theater/catalog.json` confirmed zero leaked `<ta_plan>`/`<ta_time>`/`<ta_hub>`/raw HTML tags, 2 structured foldables (creative brief + truncated `<ta_hub>` guard), and 1 extracted `TIME` banner.
    - `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart` (all 14 frontend gates, `tsc`, `vite build` 4.79s, `cargo build -p elaina-tauri`, Startup sync to `Startup/elaina-tauri-debug.exe`, `51.8 MB`, SHA-256 `4356FEA0E618EB233DC3C69B427127F650D065E57F8768C1A4AA8E85C7D8660A`) — PASS.
  - Remaining risks:
    - `Startup/elaina-tauri.exe` (Release build) still reflects Phase 37 until rebuilt; live visual check of the rendered parchment foldables and time banner remains for runtime confirmation.
- Phase 39 Plan — Sandbox jQuery/$.load Shim, Empty `<details>` Shell Cleanup & Structured Protocol JSON Foldout Rendering:
  - Scope:
    1. In `Web/src/UI/Theater/TheaterHtmlWidget.tsx`, add a zero-dependency lightweight `$` / `jQuery` compatibility shim inside `buildSandboxedSrcDoc` supporting `$(selector).load(url, cb)` (via `fetch` + HTML injection + inline/external `<script>` reactivation + auto-resize), common DOM methods (`.html`, `.text`, `.append`, `.empty`, `.on`, `.off`, `.find`, `.addClass`, `.removeClass`, `.toggleClass`, `.attr`, `.css`, `.show`, `.hide`, `.val`, `.each`, `.ready`), and visible inline error fallback if a remote CDN URL fails to load instead of rendering a blank white iframe.
    2. In `Web/src/UI/Theater/theaterRichText.ts`, discard empty `<details><summary>...</summary></details>` shells whose inner body was already extracted (e.g. fenced status blocks moved to Left-Folio Status Dossier) so unopenable empty foldout bars never remain at the bottom of prose.
    3. In `Web/src/UI/Theater/theaterRichText.ts`, before display regexes overwrite structured JSON protocol blocks (e.g. `<ta_hub>{"version":1,"time":...,"characters":[...]}</ta_hub>` replaced with an "unmounted external helper" fallback notice), generically parse closed JSON-bearing custom protocol tags containing structured entity arrays/maps into clean, readable sunlit parchment foldouts (and allow their data to stay visible without external helper scripts).
    4. Extend `Web/scripts/check-theater-stage.mjs` with executable tests covering empty `<details>` shell removal, closed structured JSON protocol block rendering, and the sandbox `$`/`jQuery.load` shim presence.
  - Verification Commands:
    - `node elaina-rs/Web/scripts/check-theater-stage.mjs`
    - `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart`
- Phase 39 Results — Sandbox jQuery/$.load Shim, Empty `<details>` Shell Cleanup & Structured Protocol JSON Foldout Rendering (verified & deployed):
  - Changed:
    - `Web/src/UI/Theater/TheaterHtmlWidget.tsx`: added zero-dependency `$` / `jQuery` compatibility shim inside `buildSandboxedSrcDoc` (`$(sel).load(url, cb)` with CORS `fetch`, remote head `<style>`/`<link>` mounting, relative `src`/`href` URL resolution, sequential inline/external `<script>` reactivation, auto-height reporting, common DOM/event helpers, and visible error cards on HTTP/network/runtime failure instead of blank white iframes).
    - `Web/src/UI/Theater/theaterRichText.ts`: added `extractClosedJsonProtocolBlocks` + `formatStructuredJsonProtocolBlock` before display regexes run so closed structured JSON protocol blocks (e.g. `<ta_hub>{"version":1,...}</ta_hub>`) render into readable sunlit parchment foldouts instead of being replaced by "unmounted external helper" fallback notices; updated generic `<details>` extraction to discard empty `<details>` shells left behind after fenced status extraction.
    - `Web/scripts/check-theater-stage.mjs`: added Phase 39 regression assertions covering empty `<details>` shell cleanup, closed JSON protocol block extraction overriding fallback stubs, and the sandbox `$`/`jQuery.load` shim.
  - Verified:
    - `node elaina-rs/Web/scripts/check-theater-stage.mjs` — PASS.
    - `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart` (all 14 frontend gates, `tsc`, `vite build` 3.03s, `cargo build -p elaina-tauri` 5.45s, stopped running debug PID 34272, synced `Startup/elaina-tauri-debug.exe`, `51.8 MB`, SHA-256 `F6B8982B6B072880747948E1ECA86A53377756253CD5FB46A65F7ECF6572B51A`) — PASS.
  - Remaining risks:
    - Live visual verification in the restarted desktop window (confirming remote jsDelivr opening card renders or shows a clear network diagnostic, empty status `<details>` shell disappears, and closed `<ta_hub>` JSON renders as a readable foldout) remains for runtime confirmation; `Startup/elaina-tauri.exe` (Release) still reflects Phase 37 until rebuilt.
- Phase 40 Plan — SillyTavern Preset Fidelity Alignment (Pure Third-Party Framing, Mid-Chat System-to-User Preservation, Full `promptOnly` Regex Scope + Bounded Boa JS Regex Fallback, Global Default Preset Action):
  - Scope:
    1. **Pure Third-Party Preset Framing (`prompt_assembler.rs`)**: for non-builtin imported SillyTavern presets (`!preset.builtin` in `DirectNarrative` mode), do NOT inject Elaina's `# 舞台直出协议` ahead of token 0 of the preset's system prompt, and do NOT append a standalone mid-chat `当前舞台状态` (`role: system`) block after `pre_history` user/assistant anchors (fold any stage-state note into the leading system block only for builtin presets, keeping imported preset message topology intact).
    2. **Preserve Post-History / `@D0` / `@D1` Recency (`prompt_assembler.rs` & `protocol.rs`)**: in `apply_role_merge` (`MergeConsecutive` / `StrictAlternating`), convert non-leading `PromptRole::System` messages (any `system` block appearing after the first `user`/`assistant` message) in-place to `PromptRole::User` WITHOUT synthetic `[System Note]` wrappers (matching SillyTavern Semi-Strict semantics), AND in `protocol.rs` (Gemini / VertexAI / Anthropic adapters) only extract LEADING `role == "system"` messages into `systemInstruction` / `system` while mapping any remaining non-leading `system` messages in-place to `user` turns so `@D0`/`@D1`/`postHistory` blocks are NEVER hoisted back to the top of the prompt!
    3. **Full `promptOnly` Regex Coverage & Bounded Boa JS Fallback (`regex_engine.rs` & `prompt_assembler.rs`)**:
       - Raise `regex` / `fancy-regex` compiled size limit from `128 KB` to `2 MiB` (`backtrack_limit = 200_000`), and when a SillyTavern script uses JS ES2018 variable-length lookbehind `(?<!...)` rejected by `fancy-regex`, fall back to a bounded `boa_engine` JS `RegExp` evaluation (`loop_iteration_limit`, `recursion_limit`) so valid SillyTavern `promptOnly` / display scripts execute without being skipped.
       - Apply `RegexPlacement::PromptOnly` scripts (scripts with `prompt_only == true` and `placement` including `PromptOnly` or `WorldInfo` or `AiOutput`+`UserInput` prompt-wide scripts) across character card fields, lorebook blocks, history, and final outgoing prompt content consistently.
    4. **Drawer Global Default Preset Action (`TheaterWindow.tsx`)**: add a crisp one-click `设为默认` / `默认` indicator next to the left-drawer preset selector so users can promote an imported preset (`TRANS-AM`, `Ny`, etc.) to `activePresetId` immediately without hunting in the Codex modal.
    5. Add Rust unit tests covering pure imported preset framing, non-leading system-to-user preservation in both `prompt_assembler` and `protocol` (Gemini/Vertex/Anthropic), variable-length lookbehind JS regex fallback, and `promptOnly` card/lorebook coverage.
  - Verification Commands:
    - `cargo test --manifest-path "e:\Elaina\elaina-rs\Cargo.toml" -p elaina-core --lib "service::performance"`
    - `cargo test --manifest-path "e:\Elaina\elaina-rs\Cargo.toml" -p elaina-core --lib "protocol::tests"`
    - `cargo test --manifest-path "e:\Elaina\elaina-rs\Cargo.toml" -p elaina-core --lib "runtime::theater"`
    - `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart`
- Phase 40 Results — SillyTavern Preset Fidelity Alignment (Pure Third-Party Framing, Mid-Chat System-to-User Preservation, Full `promptOnly` Regex Scope + Bounded Boa JS Regex Fallback, Global Default Preset Action) (verified & deployed):
  - Changed:
    - `crates/core/src/service/performance/prompt_assembler.rs`: stopped prepending `# 舞台直出协议` and appending `当前舞台状态` for non-builtin imported DirectNarrative presets (`!preset.builtin`), keeping token 0 and pre-history user/assistant anchors intact; updated `apply_role_merge` (`MergeConsecutive` / `StrictAlternating`) to convert non-leading `PromptRole::System` blocks in-place to `PromptRole::User` (without synthetic `[System Note]` prefixes in `MergeConsecutive`, matching SillyTavern Semi-Strict); fixed history turn regex placements (`UserInput` on user history, `AiOutput` on assistant history so `prompt_only` cleanup scripts actually run on old turns) and added a final `RegexPlacement::PromptOnly` pass across all outgoing messages (covering character description, worldbook, preset system, history, and current user input); added `imported_preset_keeps_pure_framing_preserves_recency_and_applies_prompt_regexes`.
    - `crates/core/src/infra/providers/openai_compat_client/protocol.rs` & `protocol/tests.rs`: updated `protocol::request` for `OpenaiResponses`, `Anthropic`, `Gemini`, and `VertexAi` to extract ONLY leading `role == "system"` messages into `systemInstruction`/`system`/`instructions` while mapping any non-leading `system` blocks in-place to `user` turns so `@D0`/`@D1`/`postHistory` blocks are never hoisted back to the top; added `non_leading_system_messages_stay_in_place_for_gemini_vertex_and_anthropic`.
    - `crates/core/src/service/performance/regex_engine.rs`: raised `regex`/`fancy-regex` size limit to `2 MiB` (`backtrack_limit = 250_000`) and added bounded `boa_engine` ES2018 JS `RegExp` fallback (`CompiledScriptRegex::BoaJs`) for variable-length lookbehind `(?<!...)` and large NFA patterns; added `falls_back_to_bounded_boa_js_regex_for_variable_length_lookbehind`.
    - `Web/src/UI/Theater/TheaterWindow.tsx`: added a one-click `设为默认` / `全局默认` button next to the left-drawer preset selector calling `theaterApi.setActivePreset`.
  - Verified:
    - `cargo test -p elaina-core --lib service::performance` (36/36 passed) — PASS.
    - `cargo test -p elaina-core --lib protocol::tests` (13/13 passed) — PASS.
    - `cargo test -p elaina-core --lib runtime::theater` (9/9 passed) — PASS.
    - `node elaina-rs/Web/scripts/check-theater-stage.mjs` — PASS.
    - `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart` (all 14 frontend gates, `tsc`, `vite build` 2.79s, `cargo build -p elaina-tauri` 17.58s, Startup sync to `Startup/elaina-tauri-debug.exe`, `51.9 MB`, SHA-256 `3C34831D9DA558237192AD8B82AD8DFADD8126E39816BF537496A905ADC037EB`) — PASS.
  - Remaining risks:
    - Upstream provider hard safety classifiers (such as official DeepSeek output moderation or Gemini non-disableable `PROHIBITED_CONTENT`) remain external to client-side preset fidelity; live runtime test with imported presets in the restarted desktop app remains for user verification; `Startup/elaina-tauri.exe` (Release) remains at Phase 37 until rebuilt.
- Phase 41 Plan — Card-Linked Dedicated Worldbooks (`extensions.world` / `extra_worlds`), Per-Card Worldbook Memory & Constant-Safe Lorebook Budgets:
  - Scope:
    1. Add serde-defaulted `linked_worldbooks: Vec<String>` to `CharacterCard` (`crates/core/src/domain/stage/character.rs`) and extract SillyTavern `data.extensions.world` + `data.extensions.extra_worlds` during card import (`crates/core/src/service/performance/chara_card.rs`).
    2. Add `card_worldbook_prefs: BTreeMap<String, Vec<String>>` to `TheaterCatalog` (`crates/core/src/runtime/theater.rs`); persist per-card worldbook bindings in `update_session_settings`, auto-inherit them in `create_session`, clean up stale IDs on `delete_card` / `delete_worldbook`, and update `collect_active_worldbooks` to auto-mount any worldbook whose name matches `card.linked_worldbooks` (case-insensitive / optional `.json` stem match) alongside `enabled_globally` and `session.worldbook_ids`.
    3. Raise default lorebook budgets (`codex.rs`, `preset_importer.rs`, `theater.rs`) from `12 entries / 4,800 chars` to `32 entries / 24,000 chars`, and protect `constant` worldbook entries in `lorebook_retriever.rs` and `theater.rs` so core constant lore in large dedicated worldbooks is not prematurely dropped by small keyword-entry budgets (while capping at a bounded safety ceiling).
    4. Expose `linkedWorldbooks` on `TheaterCharacterCard` (`Web/src/Service/theaterApi.ts`) and distinguish `全局` / `卡绑定` / `本篇(按卡记忆)` states on the drawer worldbook pills in `Web/src/UI/Theater/TheaterWindow.tsx`.
    5. Add Rust unit tests covering `extensions.world` + `extra_worlds` parsing, auto-mounting by name, per-card worldbook inheritance across new sessions, and constant-entry budget protection.
  - Verification Commands:
    - `cargo test --manifest-path "e:\Elaina\elaina-rs\Cargo.toml" -p elaina-core --lib "service::performance"`
    - `cargo test --manifest-path "e:\Elaina\elaina-rs\Cargo.toml" -p elaina-core --lib "runtime::theater"`
    - `node elaina-rs/Web/scripts/check-theater-stage.mjs`
    - `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart`
- Phase 41 Results — Card-Linked Dedicated Worldbooks (`extensions.world` / `extra_worlds`), Per-Card Worldbook Memory & Constant-Safe Lorebook Budgets (verified & deployed):
  - Changed:
    - `crates/core/src/domain/stage/character.rs` & `crates/core/src/service/performance/chara_card.rs`: added serde-defaulted `linked_worldbooks: Vec<String>` on `CharacterCard` and parsed SillyTavern `data.extensions.world` + `data.extensions.extra_worlds` during card import (case-insensitive deduplication); added `extracts_primary_and_extra_linked_worldbooks_from_card_extensions`.
    - `crates/core/src/domain/stage/lorebook.rs`, `codex.rs`, `preset_importer.rs`, `theater.rs`: raised default lorebook budgets from `12 entries / 4,800 chars` to `32 entries / 24,000 chars`, and protected `constant` lorebook entries up to a bounded safety ceiling (`max(max_chars * 4, 32_000)` / `max(max_entries * 4, 64)`) so core constant rules in large dedicated worldbooks do not drop or starve dynamic keyword hits; added `protects_constant_entries_without_starving_dynamic_keyword_budget`.
    - `crates/core/src/runtime/theater.rs`: added `card_worldbook_prefs: BTreeMap<String, Vec<String>>` on `TheaterCatalog` with per-card persistence in `update_session_settings`, automatic inheritance in `create_session`, cleanup on `delete_card`/`delete_worldbook`, and dynamic name matching (case-insensitive / optional `.json` suffix) against `card.linked_worldbooks` in `collect_active_worldbooks`; extended `codex_presets_worldbooks_and_session_bindings_persist`.
    - `Web/src/Service/theaterApi.ts` & `Web/src/UI/Theater/TheaterWindow.tsx`: exposed `linkedWorldbooks` on `TheaterCharacterCard` and rendered distinct `★ ` (global) / `🔗 ` (card-linked auto-mounted) / `✓ ` (manually mounted & remembered per card) / `+ ` pills with clear tooltips in the left drawer.
  - Verified:
    - `cargo test -p elaina-core --lib domain::stage::lorebook` (4/4 passed) — PASS.
    - `cargo test -p elaina-core --lib service::performance` (37/37 passed) — PASS.
    - `cargo test -p elaina-core --lib runtime::theater` (9/9 passed) — PASS.
    - `node elaina-rs/Web/scripts/check-theater-stage.mjs` — PASS.
    - `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart` (all 14 frontend gates, `tsc`, `vite build` 3.87s, `cargo build -p elaina-tauri` 37.72s, Startup sync to `Startup/elaina-tauri-debug.exe`, `51.9 MB`, SHA-256 `A50E6EE813B7AF64111CCB4BF2EB1BA76070E21D055B821278DDFA5D98B7D488`) — PASS.
  - Remaining risks:
    - Existing already-imported cards in `Data/Theater/catalog.json` will only gain `linkedWorldbooks` if re-imported (though manually clicking a dedicated worldbook once in the drawer now remembers it per card automatically); live desktop UI verification remains for runtime confirmation; `Startup/elaina-tauri.exe` (Release) remains at Phase 37 until rebuilt.
- Phase 42 Plan — Dual-Stream Race Fix, MVU Diff Debug Box Suppression, Vue/Lodash/Toastr Sandbox Shims, Wide Status Dossier Relocation & On-Demand Sparks Cleanup:
  - Scope:
    1. **Eliminate Dual-Stream Strobe & Post-Stream Ink-Bleed Reset (`TheaterWindow.tsx`, `theater.rs`)**:
       - Guard `handleSend`, `handleContinueCurrentPage`, and `handleRegenerateCurrentPage` with synchronous `sendingRef.current` (preventing 2ms double-fire from interactive opening widgets calling `createChatMessages` + `triggerSlash`), debounce follow-up widget `onSendText` right after `handleWidgetCreateMessages`, lock streaming deltas to `activeStreamTurnIdRef`, and prevent `TheaterInkBleedText` from resetting `typedLen` back to 0 when handing off from live streaming to persisted turn.
       - Add per-session `in_flight_sessions` RAII guard in `TheaterManager` (`theater.rs`) so concurrent `send_turn` / `continue_node` / `regenerate_node` requests on the same session cannot interleave two streams.
    2. **Suppress Dark MVU `<UpdateVariable>` Debug Boxes (`TheaterHtmlWidget.tsx`)**: skip card regex scripts that exclusively target MVU update tags (`<updatevariable>` / `<update(?:variable)?>` / `<jsonpatch>`) since `mvu_engine` already parses and applies them natively into `stat_data`.
    3. **Sandbox `Vue 3` Auto-Loader + `toastr` / `_` (Lodash) Shims (`TheaterHtmlWidget.tsx`)**: inject lightweight `window.toastr` and `window._` helpers into `buildSandboxedSrcDoc`, and automatically load Vue 3 (`vue.global.prod.js` via CDN fallback chain) before running inline scripts when remote card HTML references `Vue` without bundling it.
    4. **Relocate Status Dossier Out of Narrow Left Column (`TheaterWindow.tsx`)**: keep the Left Folio strictly for character portrait / Live2D + chapter header; render status dossier exclusively via a spacious full-width collapsible page-footer strip (supporting both multi-column `羊皮纸档案` and full-width `卡内原版面板`) plus a 1-click `✦ 状态档案 (N)` button in the toolbar/header opening the wide centered Status Modal.
    5. **Remove Inline Manuscript Sparks & Unsolicited Dummy Opening Sparks (`TheaterWindow.tsx`, `theater.rs`, `prompt_assembler.rs`)**: remove inline `✦ 续写灵感` rendered inside the prose flow (keep toolbar popover strictly on-demand when sparks exist), stop seeding 3 hardcoded dummy opening suggestions in `create_session`, and remove the mandatory `<sparks>` tail prompt from builtin `DirectNarrative`.
  - Verification Commands:
    - `cargo test --manifest-path "e:\Elaina\elaina-rs\Cargo.toml" -p elaina-core --lib "runtime::theater"`
    - `cargo test --manifest-path "e:\Elaina\elaina-rs\Cargo.toml" -p elaina-core --lib "service::performance"`
    - `node elaina-rs/Web/scripts/check-theater-stage.mjs`
    - `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart`
- Phase 42 Results — Dual-Stream Race Fix, MVU Diff Debug Box Suppression, Vue/Lodash/Toastr Sandbox Shims, Wide Status Dossier Relocation & On-Demand Sparks Cleanup (verified & deployed):
  - Changed:
    - `crates/core/src/runtime/theater.rs`: added per-session `in_flight_sessions` RAII guard (`SessionInFlightGuard`) in `TheaterManager` serializing `send_turn_with_parent` and `continue_node` so concurrent calls from interactive opening widgets never interleave two streams; cleared hardcoded 3 dummy opening `suggested_actions` in `create_session`.
    - `crates/core/src/service/performance/prompt_assembler.rs`: removed mandatory `<sparks>` tail prompt from builtin `DirectNarrative` protocol instruction.
    - `Web/src/UI/Theater/TheaterHtmlWidget.tsx`: added `isMvuVariableUpdateDebugRegex` so raw MVU `<UpdateVariable>`/`<JSONPatch>` diff debug regexes (`[美化]完整变量更新` / `变量更新中`) are no longer rendered as dark boxes inside prose; injected lightweight `window.toastr` and `window._` (Lodash subset) shims plus automatic Vue 3 (`vue.global.prod.js` CDN fallback chain) loading before executing inline scripts when remote card frontends reference global `Vue`; surfaced failed external script URLs in error banners.
    - `Web/src/UI/Theater/TheaterWindow.tsx`: guarded `handleSend`, `handleContinueCurrentPage`, and `handleRegenerateCurrentPage` with synchronous `sendingRef.current`; debounced follow-up widget `onSendText` after `handleWidgetCreateMessages`; locked `prose_delta` events to `activeStreamTurnIdRef`; fixed `TheaterInkBleedText` so finalizing a streamed turn never replays from character 0; relocated Status Dossier out of the narrow Left Folio into a full-width collapsible right-column Page-Footer bar + toolbar `✦ 状态档案` button + upgraded spacious Wide Status Modal supporting both multi-column `羊皮纸档案` and full-width `卡内原版面板`; removed inline `✦ 续写灵感` from the manuscript flow.
    - `Web/scripts/check-theater-stage.mjs`: added Phase 42 assertions for `isMvuVariableUpdateDebugRegex` and `__ensureVueLoaded`.
  - Verified:
    - `cargo test -p elaina-core --lib runtime::theater` (9/9 passed) — PASS.
    - `cargo test -p elaina-core --lib service::performance` (37/37 passed) — PASS.
    - `node elaina-rs/Web/scripts/check-theater-stage.mjs` — PASS.
    - `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart` (all 14 frontend gates, `tsc`, `vite build` 4.06s, `cargo build -p elaina-tauri`, Startup sync to `Startup/elaina-tauri-debug.exe`, `51.9 MB`, SHA-256 `B92E448150BAF4F8782BC49E4A4DA203C747EB2575258024A3A2AF22447FD988`) — PASS.
  - Remaining risks:
    - Live visual verification in the restarted desktop app (confirming smooth single-stream typing after opening-widget submission, remote Vue 3 card rendering under local network conditions, clean wide Status Dossier modal/footer, and absence of MVU debug boxes / inline sparks) remains for runtime confirmation; `Startup/elaina-tauri.exe` (Release) remains at Phase 37 until rebuilt.
- Phase 43 Plan — Preset & Jailbreak Fidelity Repair (`Native` Default Role Strategy, `prompt_order` Orphan Isolation, `{{lastGenerationType}}`/`{{model}}`/`{{isMobile}}` Macros & Divider-Grouped Codex Preset UI):
  - Scope:
    1. **`preset_importer.rs`**: default imported SillyTavern presets to `RoleMergeStrategy::Native` when `squash_system_messages` is false (preventing mid-chat/tail `system` jailbreaks from being downgraded into `user` messages and preventing fake `assistant` confirmation anchors from merging with opening messages); disable unlisted `prompts[]` entries not present in `prompt_order` (`enabled: false`) so orphaned blocks are never auto-enabled after tail `assistant` prefills.
    2. **`cbs_macros.rs`, `prompt_assembler.rs`, `theater.rs`**: expand `{{lastGenerationType}}` (`normal` / `continue` / `regenerate`), `{{model}}`, `{{isMobile}}`, and `{{lastMessage}}` via `CbsRuntimeState` (threaded from `send_turn_with_parent`, `continue_node`, `regenerate_node`, and `preview_prompt`).
    3. **`TheaterCodexView.tsx`**: update `Native` role-merge labeling as recommended for OpenAI/DeepSeek, add live outgoing role-stack summary pill on the preset editor, and add divider-based collapsible prompt groups with bulk group enable/disable toggle + search & enabled-only filter.
    4. **Local Catalog Migration**: switch existing imported presets (`Ny-Gemini-1.4.6_SogonSigon`, `TRANS-AM-v1.4.1.2`) in local `Data/Theater/catalog.json` from `merge_consecutive` to `native`.
  - Affected Surfaces: `crates/core/src/service/performance/{preset_importer.rs,cbs_macros.rs,prompt_assembler.rs}`, `crates/core/src/runtime/theater.rs`, `Web/src/UI/Theater/TheaterCodexView.tsx`.
  - Verification Commands:
    - `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-core --lib "service::performance"`
    - `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-core --lib "runtime::theater"`
    - `npm --prefix elaina-rs/Web run build`
    - `node elaina-rs/Web/scripts/check-theater-stage.mjs`
    - `pwsh -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb`
  - Startup Sync Plan: Deploy verified Debug build to `Startup/elaina-tauri-debug.exe` (`-NoRestart`); keep Release untouched.
  - Rollback/Follow-up Risks: Users can switch any preset's `roleMerge` back to `merge_consecutive` or `strict_alternating` per preset or per model profile in `藏书阁`; Gemini/Vertex/Anthropic HTTP protocol adapters (`protocol.rs`) continue to automatically fold mid-chat `system` and merge consecutive turns at the wire boundary.
- Phase 43 Results — Preset & Jailbreak Fidelity Repair (verified & deployed):
  - Changed:
    - `crates/core/src/service/performance/preset_importer.rs`: switched default imported SillyTavern preset `role_merge` from `MergeConsecutive` to `Native` (when `squash_system_messages` is false), disabled orphaned `prompts[]` entries absent from `prompt_order` (`enabled = false`), and added `unlisted_prompts_stay_disabled_and_default_role_merge_is_native`.
    - `crates/core/src/service/performance/{cbs_macros.rs,prompt_assembler.rs}` & `crates/core/src/runtime/theater.rs`: added `generation_type` & `model_name` on `CbsRuntimeState`, expanded `{{lastGenerationType}}`, `{{model}}`, `{{isMobile}}`, and `{{lastMessage}}`, and threaded `normal` / `continue` / `impersonate` + effective model ID through `build_turn_assembly`.
    - `Web/src/UI/Theater/TheaterCodexView.tsx`: added divider-based collapsible prompt groups with bulk group enable/disable (`整组开`/`整组关`), prompt search + enabled-only filter, live outgoing role-stack counts (`sys`/`usr`/`ast`) + one-click `切原生多角色`, and updated `Native` role-merge labeling.
    - Local `Data/Theater/catalog.json`: migrated `Ny-Gemini-1.4.6_SogonSigon` and `TRANS-AM-v1.4.1.2` from `merge_consecutive` to `native`.
  - Verified:
    - `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-core --lib "service::performance"` — PASS (41/41 passed).
    - `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-core --lib "runtime::theater"` — PASS (14/14 passed).
    - `npm --prefix elaina-rs/Web run build` (all 14 frontend gates + `tsc` + multi-entry `vite build`) — PASS.
    - `node elaina-rs/Web/scripts/check-theater-stage.mjs` & `check-theater-compat-runtime.mjs` — PASS.
    - `pwsh -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb` (`elaina-core --lib` 0 warnings, `cargo build -p elaina-tauri`, Startup sync) — PASS.
  - Startup sync: `deployed` (`Startup/elaina-tauri-debug.exe` updated and SHA-256 verified; release `Startup/elaina-tauri.exe` unchanged).
  - Remaining risks: Foreground live-LLM verification on `Ny-Gemini` and `TRANS-AM` remains for user confirmation after restarting Debug client.
- Phase 44 Plan — SillyTavern Core Fidelity Loose-Ends Cleanup (`jailbreak` vs `postHistory` Separation, Raw Imported Anchor Emission, Regex `{{match}}` & `minDepth`/`maxDepth`, Protocol `top_k`/Anthropic Sampling, EJS `await` + `getpreset`/`getmessage` & Prefill EJS):
  - Scope:
    1. **`preset_importer.rs` & `prompt_assembler.rs`**: keep `"jailbreak"` distinct from `"postHistory"` (`post_history_instructions`) so presets containing both never overwrite each other; raise default fallback `context_budget_chars` from `24_000` to `96_000`; omit synthetic Chinese `# ...` headers on dynamic marker slots for user-imported presets (`!preset.builtin`); run full EJS + CBS `expand_field` on `preset.assistant_prefill`.
    2. **`domain/stage/codex.rs`, `chara_card.rs`, `regex_engine.rs`, `prompt_assembler.rs`, `theaterApi.ts`**: add serde-defaulted `min_depth`, `max_depth`, and `trim_strings` on `RegexScript`; expand `{{match}}` in Rust & Boa JS regex replacements; enforce `min_depth` / `max_depth` per history turn depth in `prompt_assembler.rs`.
    3. **`infra/providers/openai_compat_client/protocol.rs`**: strip Gemini-only `top_k` from `Api::OpenaiChat` / `AzureOpenai` payloads and forward `top_p`, `top_k`, and `stop_sequences` in `Api::Anthropic` payloads (dropping `top_p` alongside `temperature` when Claude extended thinking is enabled).
    4. **`service/performance/ejs_template.rs` & `prompt_assembler.rs`**: add string-safe `await` stripping so `ST-Prompt-Template` async EJS syntax (`await getvar(...)`, `await getwi(...)`, `await getpreset(...)`) executes cleanly in `boa_engine`, and add `getpreset`/`getPresetPrompt`, `getmessage`/`getChatMessage`, `setGlobalVar`, `incvar`/`decvar`, and `matchKeys` bindings.
  - Verification Commands:
    - `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-core --lib "service::performance"`
    - `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-core --lib "infra::providers::openai_compat_client::protocol"`
    - `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-core --lib "runtime::theater"`
    - `npm --prefix elaina-rs/Web run build`
    - `node elaina-rs/Web/scripts/check-theater-stage.mjs`
    - `pwsh -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb`
  - Startup Sync Plan: Deploy verified Debug build to `Startup/elaina-tauri-debug.exe` (`-NoRestart`); keep Release untouched.
  - Rollback/Follow-up Risks: Existing presets imported before Phase 44 retain their saved prompt array until re-imported; all new `RegexScript` fields use `#[serde(default)]` for 100% backward compatibility with `catalog.json`.
- Phase 44 Results — SillyTavern Core Fidelity Loose-Ends Cleanup (verified & deployed):
  - Changed:
    - `crates/core/src/service/performance/preset_importer.rs`: kept `"jailbreak"` distinct from `"postHistory"` (`post_history_instructions`) in `normalize_st_identifier`, raised default fallback `context_budget_chars` from `24_000` to `96_000`, and added `keeps_jailbreak_and_post_history_instructions_as_distinct_slots` unit test.
    - `crates/core/src/domain/stage/codex.rs`, `crates/core/src/service/performance/chara_card.rs`, `crates/core/src/service/performance/regex_engine.rs`, `crates/core/src/service/performance/mod.rs`, `Web/src/Service/theaterApi.ts`: added `min_depth`, `max_depth`, and `trim_strings` to `RegexScript` / `TheaterRegexScript`, implemented `apply_regex_scripts_with_depth` with case-insensitive `{{match}}` expansion (`$&`) and `trim_strings`, and added `expands_match_macro_and_respects_min_max_depth` unit test.
    - `crates/core/src/service/performance/prompt_assembler.rs`: omitted synthetic Chinese `# ...` Markdown headers on dynamic marker slots and fallbacks for user-imported presets (`!preset.builtin`), wired per-turn message depth into `apply_regex_scripts_with_depth`, passed `preset_prompts` and flattened `history_messages` into `EjsEvalContext`, and routed `preset.assistant_prefill` through full EJS + CBS `expand_field`.
    - `crates/core/src/service/performance/ejs_template.rs`: expanded `rewrite_sync_awaits` to cover all sync ST-Prompt-Template bindings and added `getpreset`/`getPresetPrompt`, `getmessage`/`getChatMessage`, `setGlobalVar`, `incvar`/`decvar`, and `matchKeys` (including nested EJS evaluation), verified by `supports_await_getpreset_getmessage_incvar_decvar_and_match_keys`.
    - `crates/core/src/infra/providers/openai_compat_client/protocol.rs` & `protocol/tests.rs`: stripped Gemini-only `top_k` from `Api::OpenaiChat`/`AzureOpenai` bodies and forwarded `top_p`, `top_k`, and `stop_sequences` in `Api::Anthropic` (dropping `top_p` alongside `temperature` when extended thinking is enabled), verified by `openai_strips_gemini_top_k_and_anthropic_forwards_sampling_params`.
  - Verified:
    - `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-core --lib "service::performance"` — PASS (44/44 passed).
    - `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-core --lib "infra::providers::openai_compat_client::protocol"` — PASS (14/14 passed).
    - `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-core --lib "runtime::theater"` — PASS (14/14 passed).
    - `npm --prefix elaina-rs/Web run build` (all 14 frontend gates + `tsc` + `vite build`) & `node elaina-rs/Web/scripts/check-theater-stage.mjs` — PASS.
    - `pwsh -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb` (`elaina-core --lib` 0 warnings, `elaina-tauri` debug `52.8 MB`, SHA-256 `EBC2AD618EE1499856972CA2EBEAB49CDB43C8958573DD5B393F08BE72CC29E4`) — PASS.
  - Startup sync: `deployed` (`Startup/elaina-tauri-debug.exe` updated and SHA-256 verified; release `Startup/elaina-tauri.exe` unchanged).
  - Remaining risks: Previously imported presets that had both `jailbreak` and `post_history_instructions` collided at import time should be re-imported once to restore both slots; live foreground verification on target providers remains for user confirmation after restarting Debug client.
- Phase 45 Plan — Branch-Isolated Memory/Variables, Real Token Budgeting, E5 Lorebook Vector Cache & Full SillyTavern World Info Controls:
  - Scope:
    1. **Branch-Isolated Memory Tables, Local Variables & Lorebook Temporal State (`runtime/theater.rs`, `domain/stage/lorebook.rs`)**: snapshot `memory_tables`, `variables`, and `lorebook_state` (`sticky` / `cooldown` timers) on each `TheaterStoryNode`, restore them automatically on branch switch / rewind / edit / regenerate / send (`rebuild_active_turns` + branch resolvers), and eliminate cross-branch memory/variable/timer leakage.
    2. **Visible-Only Global-Scan-Depth Lorebook Scanning & Persistent E5 Vector Cache (`runtime/theater.rs`, `service/performance/lorebook_retriever.rs`, `domain/stage/codex.rs`)**: filter `visible_context_turns` (excluding archived/hidden turns) before building lorebook scan windows; add configurable preset-level `lorebook_scan_depth` (default `4`) and honor `Worldbook.scan_depth` & per-entry `scan_depth`; add a bounded shared in-memory `LorebookEmbeddingCache` keyed by `(entry_id, content_hash)` on `TheaterManager` so E5 embeds only the turn query and uncached/changed entries instead of re-embedding every lorebook entry every turn.
    3. **Real `tiktoken` Token Accounting & Token-Aware Context Budgeting (`service/performance/prompt_assembler.rs`, `domain/stage/codex.rs`, `Web/src/Service/theaterApi.ts`, `Web/src/UI/Theater/TheaterWindow.tsx`)**: count outgoing prompt tokens using `tiktoken_rs::bpe_for_model("gpt-4o")` (`count_ordinary`) in `prompt_assembler.rs`, drive history window budgeting by real token count (`context_budget_tokens = context_budget_chars / 3`) to remove the 5x CJK/Latin distortion, and expose `estimatedTokens` / `contextBudgetTokens` in `PromptAssemblyTrace` and the Theater Inspector.
    4. **Complete SillyTavern World Info Controls (`domain/stage/character.rs`, `domain/stage/lorebook.rs`, `service/performance/chara_card.rs`, `service/performance/preset_importer.rs`, `runtime/theater_bridge.rs`, `Web/src/Service/theaterApi.ts`)**: add serde-defaulted `selective_logic` (`AndAny` | `NotAll` | `NotAny` | `AndAll`), separate `exclude_recursion` vs `prevent_recursion`, `sticky`, `cooldown`, `delay`, `use_probability`, `probability`, `group`, and `group_weight` across domain, card/worldbook import/export, bridge CRUD, and matching engine with comprehensive unit tests.
  - Verification Commands:
    - `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-core --lib "domain::stage::lorebook"`
    - `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-core --lib "service::performance"`
    - `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-core --lib "runtime::theater"`
    - `npm --prefix elaina-rs/Web run build`
    - `node elaina-rs/Web/scripts/check-theater-stage.mjs`
    - `pwsh -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb`
  - Startup Sync Plan: Deploy verified Debug build to `Startup/elaina-tauri-debug.exe` (`-NoRestart`); keep Release untouched.
  - Rollback/Follow-up Risks: All new `LorebookEntry`, `TheaterPreset`, `PromptAssemblyTrace`, and `TheaterStoryNode` fields are `#[serde(default)]` for 100% backward compatibility with existing `catalog.json` files; legacy story nodes without `memory_tables` / `variables` snapshots fall back cleanly to session-level values until new turns are written.
- Phase 45 Results — Branch-Isolated Memory/Variables, Real Token Budgeting, E5 Lorebook Vector Cache & Full SillyTavern World Info Controls (verified & deployed):
  - Changed:
    - `crates/core/src/domain/stage/character.rs`, `codex.rs`, `mod.rs`, `service/performance/chara_card.rs`, `preset_importer.rs`, `runtime/theater_bridge.rs`, `Web/src/Service/theaterApi.ts`: added `LorebookSelectiveLogic` (`AndAny` | `NotAll` | `NotAny` | `AndAll`), separate `exclude_recursion` vs `prevent_recursion`, `sticky`, `cooldown`, `delay`, `use_probability`, `probability`, `group`, and `group_weight` across `LorebookEntry`, card/worldbook import & ST World Info export; added `lorebook_scan_depth` (default `4`) to `TheaterPreset` and `estimated_tokens` / `context_budget_tokens` to `PromptAssemblyTrace`.
    - `crates/core/src/domain/stage/lorebook.rs`: added `LorebookTemporalState`, `LorebookEntryTemporal`, `LorebookMatchOptions`, `matched_by_sticky`, and `match_lorebook_entries_with_options` implementing all 4 `selective_logic` modes, separate `prevent_recursion` vs `exclude_recursion`, `delay`/`sticky`/`cooldown` lifecycle, `use_probability`, mutual-exclusion `group`/`group_weight`, and global `default_scan_depth`, verified by `supports_selective_logic_variants_and_separate_recursion_guards` and `supports_delay_sticky_cooldown_probability_group_and_default_scan_depth`.
    - `crates/core/src/service/performance/lorebook_retriever.rs`: added bounded shared `LorebookEmbeddingCache` (`(entry_id, content_hash) -> Vec<f32>`, max 2,048 entries) and `retrieve_with_options`, verified by `embedding_cache_stores_and_invalidates_on_content_change`.
    - `crates/core/src/service/performance/prompt_assembler.rs` & `Web/src/UI/Theater/TheaterCodexView.tsx`: added cached `tiktoken_rs` (`gpt-4o` `o200k_base`) `estimate_prompt_tokens`, switched history truncation to real BPE token budgeting (`context_budget_tokens = context_budget_chars / 3`), added sticky hit trace labels, and surfaced `estimatedTokens / contextBudgetTokens tok` in the Inspector header, verified by `reports_real_bpe_token_counts_and_budgets_history_by_tokens`.
    - `crates/core/src/runtime/theater.rs`: snapshotted `memory_tables`, `variables`, and `lorebook_state` on `TheaterStoryNode` with branch-isolated restoration on `rebuild_active_turns`, `send_turn`, `continue_node`, `update_memory_tables`, `preview_prompt`, and `draft_impersonate`; moved hidden/archived turn filtering ahead of lorebook scan windows; persisted `LorebookEmbeddingCache` on `TheaterManager`; verified by `branch_switch_restores_memory_tables_variables_and_lorebook_state_without_leakage`.
  - Verified:
    - `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-core --lib "domain::stage::lorebook"` — PASS (6/6 passed).
    - `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-core --lib "service::performance"` — PASS (46/46 passed).
    - `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-core --lib "runtime::theater"` — PASS (15/15 passed).
    - `npm --prefix elaina-rs/Web run build` (all 14 frontend gates + `tsc` + `vite build`) & `node elaina-rs/Web/scripts/check-theater-stage.mjs` — PASS.
    - `pwsh -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb` (`elaina-core --lib` 0 warnings, `elaina-tauri` debug `53.0 MB`, SHA-256 `94A751628DEAF9A99575F5114F44ADD4194F5336B674576E582C7A6C26F49F71`) — PASS.
  - Startup sync: `deployed` (`Startup/elaina-tauri-debug.exe` updated and SHA-256 verified; release `Startup/elaina-tauri.exe` unchanged).
  - Remaining risks: Existing worldbooks/cards imported before Phase 45 need re-import only if they relied on `sticky`/`cooldown`/`delay`/`group`/`selectiveLogic`/`excludeRecursion`; live foreground verification of Inspector token readout and branch rollback remains for user confirmation after restarting Debug client.
- Phase 46 Plan — Zero-Intrusion Sidecar Memory-Table Sync, Branch-Isolated Historical Chat RAG & Auto-Consolidating Long-Form Chronicles:
  - Scope:
    1. **Branch-Isolated Historical Chat RAG (`service/performance/history_rag.rs`, `prompt_assembler.rs`, `runtime/theater.rs`)**: build a bounded `HistoryEmbeddingCache` (`(node_id, content_hash) -> Vec<f32>`, max 4,096 entries) on `TheaterManager` and hybrid E5 semantic + CJK/Latin lexical retriever over active-branch archived/out-of-window story nodes only (zero cross-branch leakage); recall up to Top-3 relevant excerpts (capped at 1,200 chars) and inject them transparently into `prompt_assembler.rs` with Inspector trace attribution (`历史精准召回 (RAG · N 段)`).
    2. **Zero-Intrusion Sidecar Memory-Table Sync (`runtime/theater.rs`, `prompt_assembler.rs`, `Web/src/UI/Theater/TheaterMemoryLedgerPanel.tsx`)**: add `TheaterMemoryTableUpdateMode` (`Sidecar` [default] | `Inline` | `Manual`) on `TheaterSession`; in `Sidecar` mode omit the `@D0` `<MemoryTableUpdate>` instruction block from the main RP prompt so third-party presets/jailbreaks stay 100% unpolluted, and asynchronously run the summary/sidecar LLM after each turn (`send_turn` / `continue_node`) to update the node's branch-isolated `memory_tables` snapshot and push a live `memory_tables_updated` event to the UI.
    3. **Long-Form Chronicle Auto-Consolidation & Custom Summary Prompt (`runtime/theater.rs`, `Web/src/UI/Theater/TheaterWindow.tsx`, `theaterApi.ts`, `commandBus.ts`)**: add `history_rag_enabled` (default `true`), `auto_consolidate_threshold` (default `4` small chronicles -> auto `grand` consolidation when `auto_archive_enabled` is on), and optional `custom_summary_prompt` on `TheaterCompactionSettings`; emit live `chronicle_consolidated` and `memory_tables_updated` events and wire UI controls in `TheaterMemoryLedgerPanel.tsx` and `TheaterWindow.tsx`.
  - Verification Commands:
    - `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-core --lib "service::performance"`
    - `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-core --lib "runtime::theater"`
    - `npm --prefix elaina-rs/Web run build`
    - `node elaina-rs/Web/scripts/check-theater-stage.mjs`
    - `pwsh -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb`
  - Startup Sync Plan: Deploy verified Debug build to `Startup/elaina-tauri-debug.exe` (`-NoRestart`); keep Release untouched.
  - Rollback/Follow-up Risks: All new `TheaterSession` and `TheaterCompactionSettings` fields use `#[serde(default)]` for 100% backward compatibility with existing `catalog.json`; users can switch `memoryTableUpdateMode` between `Sidecar`, `Inline`, and `Manual` per session at any time, and toggle `historyRagEnabled` off per session if desired.
- Phase 46 Results — Zero-Intrusion Sidecar Memory-Table Sync, Branch-Isolated Historical Chat RAG & Auto-Consolidating Long-Form Chronicles (verified & deployed):
  - Changed:
    - `crates/core/src/service/performance/history_rag.rs` & `mod.rs`: added bounded `HistoryEmbeddingCache` (`(node_id, content_hash) -> Vec<f32>`, max 4,096 entries) and `HybridHistoryRetriever` combining local E5 semantic similarity with CJK 2/3-gram + Latin IDF-weighted lexical fallback (Top-3 excerpts, max 1,200 chars, chronological output), verified by `lexical_fallback_recalls_specific_past_clue_in_chronological_order` and `history_embedding_cache_stores_and_invalidates_on_content_change`.
    - `crates/core/src/service/performance/prompt_assembler.rs`: added `recalled_memories: &[RecalledHistoryExcerpt]` to `PromptAssemblyInput`, injecting recalled past scenes into `pre_history` with Inspector trace badge (`历史精准召回 (RAG · N 段)`).
    - `crates/core/src/runtime/theater.rs`: added `TheaterMemoryTableUpdateMode` (`Sidecar` [default] | `Inline` | `Manual`) on `TheaterSession`, `history_rag_enabled` (default `true`), `auto_consolidate_threshold` (default `4`), and `custom_summary_prompt` on `TheaterCompactionSettings`; added branch-safe `refresh_memory_tables_for_node` and unified `spawn_post_turn_memory_maintenance` (post-turn background Sidecar memory-table sync emitting `memory_tables_updated` + auto-archive batch + automatic `small` -> `grand` chronicle consolidation emitting `chronicle_consolidated`); wired active-branch archived/older-node RAG into `build_turn_assembly` with persistent `HistoryEmbeddingCache`; verified by `sidecar_memory_mode_and_compaction_rag_defaults_work_cleanly`.
    - `Web/src/Service/theaterApi.ts`, `commandBus.ts`, `Web/src/UI/Theater/TheaterMemoryLedgerPanel.tsx`, `TheaterWindow.tsx`: added 3-way `后台旁路` / `正文内联` / `仅手动` memory-table update selector, `远古剧情精准召回（本分支历史 RAG）` compaction toggle, and live `memory_tables_updated` & `chronicle_consolidated` event handlers.
  - Verified:
    - `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-core --lib "service::performance"` — PASS (48/48 passed).
    - `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-core --lib "runtime::theater"` — PASS (16/16 passed).
    - `npm --prefix elaina-rs/Web run build` (all 14 frontend gates + `tsc` + `vite build`) & `node elaina-rs/Web/scripts/check-theater-stage.mjs` — PASS.
    - `pwsh -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb` (`elaina-core --lib` 0 warnings, `elaina-tauri` debug `53.3 MB`, SHA-256 `6514875B369BFF13A79503EBBB33468289EF45BFD93217F212B4B0A24CF78C21`) — PASS.
  - Startup sync: `deployed` (`Startup/elaina-tauri-debug.exe` updated and SHA-256 verified; release `Startup/elaina-tauri.exe` unchanged).
  - Remaining risks: Foreground live verification of Sidecar background memory-table refresh and archived-chapter RAG recall in the restarted Debug client remains for user confirmation.
- Phase 47 Plan — Native Card / Worldbook / Preset Auto-Updater & Rollback Center (`藏书阁更新中心`):
  - Scope:
    1. **Card Version & Update-Source Discovery (`domain/stage/character.rs`, `service/performance/chara_card.rs`)**: add serde-defaulted `character_version: String` and `source_update_url: Option<String>` on `CharacterCard`, parsed from SillyTavern `data.character_version` and `data.extensions` (`update_url` / `elaina_update_url` / `tavern_helper.update_url` / `source_url`) during PNG/JSON/CHARX import.
    2. **Native Asset Updater Engine (`service/performance/asset_updater.rs`)**: support 4 native update sources (`ManifestJson` for combined card+worldbooks+preset+regex bundles, `GithubRelease` with optional mirror prefix & asset filename filter, `DirectUrl` with ETag/Last-Modified/SHA-256 checks, and `LocalPath` for local sync folders/files); enforce SSRF hardening (HTTP/HTTPS only for remote fetches, DNS IP validation rejecting loopback/link-local/private ranges across every redirect hop, bounded download limits & timeout); implement ID-preserving in-place merges (`merge_card_in_place`, `merge_worldbook_in_place`, `merge_preset_in_place` with `PreserveUserToggles` vs `ReplaceAll`), human-readable diff summaries, and automatic timestamped JSON backup & rollback under `Data/Theater/Backups/`.
    3. **Runtime Subscriptions & Commands (`runtime/theater.rs`, `Web/src/Service/commandBus.ts`, `theaterApi.ts`)**: persist `subscriptions: Vec<TheaterAssetSubscription>` in `TheaterCatalog` (exposed in `snapshot()`), clean up orphaned subscriptions on asset delete, and add `theater_save_subscription`, `theater_delete_subscription`, `theater_check_subscription`, `theater_apply_subscription`, `theater_list_asset_backups`, and `theater_rollback_asset` commands (check can run automatically/silently; apply always requires explicit user action and auto-backs up the prior version).
    4. **Codex Updates Center UI (`Web/src/UI/Theater/TheaterCodexView.tsx`, `TheaterWindow.tsx`)**: add `updates` (`更新中心`) section in Codex with update badge count, auto-discovered card source 1-click subscribe prompt, new-subscription editor for all 4 source types + preset merge policy, check-all / per-item check with Diff preview, explicit 1-click apply, and expandable backup history with 1-click rollback.
  - Verification Commands:
    - `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-core --lib "service::performance"`
    - `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-core --lib "runtime::theater"`
    - `npm --prefix elaina-rs/Web run build`
    - `node elaina-rs/Web/scripts/check-theater-stage.mjs`
    - `pwsh -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb`
  - Startup Sync Plan: Deploy verified Debug build to `Startup/elaina-tauri-debug.exe` (`-NoRestart`); keep Release untouched.
  - Rollback/Follow-up Risks: All new `CharacterCard` and `TheaterCatalog` fields use `#[serde(default)]` for 100% backward compatibility; in-place upgrades never touch `TheaterSession` history/branches/memory tables/MVU snapshots and write a timestamped pre-update backup for 1-click rollback.
- Phase 47 Results — Native Card / Worldbook / Preset Auto-Updater & Rollback Center (verified & deployed):
  - Changed:
    - `crates/core/src/domain/stage/character.rs` & `service/performance/chara_card.rs`: added serde-defaulted `character_version: String` and `source_update_url: Option<String>` on `CharacterCard`, auto-discovering `data.character_version` and HTTP(S) update URLs from `data.extensions` (`elaina_update_url` / `update_url` / `updateUrl` / `tavern_helper.update_url` / `source_url`) during card import.
    - `crates/core/src/service/performance/asset_updater.rs` & `mod.rs`: implemented `TheaterAssetSubscription`, `AssetBundleManifest`, 4 source adapters (`ManifestJson`, `GithubRelease` with optional mirror prefix & filename filter, `DirectUrl` with ETag/Last-Modified/SHA-256, `LocalPath` file/directory watcher), SSRF-hardened per-redirect DNS IP validation, ID-preserving in-place merges (`merge_card_in_place`, `merge_worldbook_in_place`, `merge_preset_in_place` with `PreserveUserToggles` vs `ReplaceAll`), diff summary reporting, and bounded timestamped backup/rollback under `Data/Theater/Backups/` (5 unit tests passing).
    - `crates/core/src/runtime/theater_updater.rs`, `runtime/theater.rs`, `runtime/mod.rs`: persisted `subscriptions` in `TheaterCatalog` (exposed in `snapshot()`, cleaned up on card/worldbook/preset delete), added `theater_save_subscription`, `theater_delete_subscription`, `theater_check_subscription`, `theater_apply_subscription`, `theater_list_asset_backups`, and `theater_rollback_asset` commands, verified end-to-end by `local_path_subscription_checks_applies_in_place_and_rolls_back`.
    - `Web/src/Service/commandBus.ts`, `theaterApi.ts`, `Web/src/UI/Theater/TheaterUpdatesPanel.tsx`, `TheaterCodexView.tsx`: added Codex `updates` (`更新中心`) tab with pending-update count badge, auto-discovered card-source 1-click subscribe prompt, new-subscription editor for all 4 source kinds + preset merge policy, check-all/per-item check with live Diff preview, explicit apply, and expandable backup history with 1-click rollback.
  - Verified:
    - `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-core --lib "service::performance"` — PASS (53/53 passed).
    - `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-core --lib "runtime::theater"` — PASS (17/17 passed, including `runtime::theater_updater` end-to-end test).
    - `npm --prefix elaina-rs/Web run build` (all 14 frontend gates + `tsc` + `vite build`) & `node elaina-rs/Web/scripts/check-theater-stage.mjs` — PASS.
    - `pwsh -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb` (`elaina-core --lib` 0 warnings, `elaina-tauri` debug `54.0 MB`, SHA-256 `2622269F76A0FF764776557CBF640D01E3C031C45095372446263D3BB8AF3205`) — PASS.
  - Startup sync: `deployed` (`Startup/elaina-tauri-debug.exe` updated and SHA-256 verified; release `Startup/elaina-tauri.exe` unchanged).
  - Remaining risks: Foreground live verification against external GitHub Release / Manifest URLs and visual inspection of the Codex Updates Center UI remain for user confirmation after restarting Debug client.
- Docs Sync (2026-12-10) — Root `README.md` & `elaina-rs/README.md` Installation/Feature Refresh:
  - Scope: Update root `README.md` and `elaina-rs/README.md` to reflect the current 4-crate Rust workspace (`core`, `tauri`, `tts-native`, `companion-stage`), zero-Python runtime architecture, Multimodal VN RP Theater (`《妮可冒险谭》`) capabilities (SillyTavern core fidelity, Dual-Pipeline Grimoire & Isolated `elaina-sandbox` runtime, branch-isolated memory/chronicles/RAG/sidecar ledger, native Codex Updates Center), accurate Windows/Linux prerequisites, `deploy-debug.ps1` workflow, and live environment variables; remove retired Stardust/Mobile-server claims.
  - Verification Command: `npm --prefix elaina-rs/Web run check:docs` (plus `npm --prefix elaina-rs/Web run check:release-gate`).
  - Verified: `npm --prefix elaina-rs/Web run check:docs` (166 links in 45 files) & `npm --prefix elaina-rs/Web run check:release-gate` (product version 0.2.0) — PASS. Startup sync: not applicable (docs only).
Commit:
- `470d7076` (Phases 1–6 pushed)
- `740c4ecc` (Phases 7–17 + concurrent native ONNX TTS / speech cleanup pushed)
- `1457e0ff` (Phases 18–26 committed locally)
- Phases 27–47 pending next commit.
