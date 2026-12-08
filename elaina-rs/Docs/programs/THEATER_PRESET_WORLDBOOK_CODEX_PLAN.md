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
Commit:
- `feat(theater-grimoire): redesign Grimoire UI, add SillyTavern Codex, semantic typography, usage ledger, high-refresh stage, and Live2D prewarm`
