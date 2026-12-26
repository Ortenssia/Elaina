# Theater Tavern Card Compatibility & Dynamic Stage Refactoring Plan

**Status**: Implemented (Verified Automated Gates & Startup Debug Sync, 2026-12-05).
**Aligned With**: [GALGAME_NATIVE_STAGE_AND_VOICE_ARCHITECTURE_PLAN.md](./GALGAME_NATIVE_STAGE_AND_VOICE_ARCHITECTURE_PLAN.md) and [ENGINEERING_GUIDE.md](../ENGINEERING_GUIDE.md).

## Scope

Upgrade Surface B ("Nicole's Adventure" / Theater subsystem) inside `elaina-rs` without bundling external SillyTavern code or Node processes:

1. **Protocol-Only Tavern Card V2/V3/`.charx`, Lorebook & CBS Macro Engine (`crates/core`)**:
   - Extend `CharacterCard`, `LorebookEntry`, and `VoiceBinding` with `post_history_instructions`, `alternate_greetings`, `use_regex`, `scan_depth`, `extensions`, and `ref_audio_path`.
   - Support regex keys and `scan_depth`-windowed history scanning in `domain/stage/lorebook.rs` and `service/performance/lorebook_retriever.rs`.
   - Implement pure-Rust single-pass `expand_cbs_macros` (`{{char}}`, `{{user}}`, `{{pick::...}}`, `{{random::...}}`, `{{roll:NdM}}`, comments) in `service/performance/cbs_macros.rs`.
   - Replace the duplicate PNG chunk scanner in `service/performance/chara_card.rs` with `infra/loader/character_card::decode_character_card_file` (handling PNG `tEXt`/`zTXt`/compressed `iTXt`, JPEG EXIF, WebP, and JSON) and add hardened pure-Rust `.charx` (ZIP) unpacking for `card.json` and embedded expression sprites (`embeded://` and `embedded://`).
2. **Non-Blocking Streaming `send_turn`, Empty-Stage Scene Compiler & Multi-Speaker TTS Override (`crates/core`)**:
   - Create `service/performance/scene_compiler.rs` with 0 ms weather/atmosphere inference (`rain`, `snow`, `embers`, `sakura`, `dust`, `none`), environment-probe scene fallback, uninhabited anti-ghosting empty-stage backdrop prompt compilation, and opening greeting speech cleanup.
   - Add validated `ref_audio_path` override in `service/speech/tts.rs` (preserving existing cache hashes when unset).
   - Upgrade `runtime/theater.rs` to expand CBS macros on session creation and prompt assembly, populate opening `speech_text`, stream `StageBeat` objects via `EventBus` (`ObjectEvent` with source `runtime.theater`) as each beat arrives, spawn `tokio::spawn` background image resolution, manage per-card `VoiceBinding` updates, and expose `AudioSurfaceLease` acquire/release commands.
3. **Dynamic Theater Frontend Stage, Three-Mode Sprites & Multi-Speaker Voice Routing (`Web/`)**:
   - Extend `Web/src/Service/commandBus.ts` and `Web/src/Service/theaterApi.ts` within the existing `check:protocol` boundary.
   - Add `Web/src/UI/Theater/BackdropStage.tsx` with pre-decoded dual-buffer image cross-fade (`img.decode()`), camera depth-of-field parallax, and Canvas 2D weather particles.
   - Upgrade `Web/src/UI/Theater/TheaterWindow.tsx` to subscribe to `runtime.theater` live `object-event` deltas, render `LayeredRig` (`MascotCanvas`), `PortraitSprites` (`expressionSprites`), or parchment-framed `CardAvatar`, dim visuals slightly during narrator beats, acquire/release `AudioSurfaceLease`, drive 60 Hz lip-sync via Web Audio `AnalyserNode`, and allow configuring card voice bindings + alternate greetings.

## Affected Surfaces

- `elaina-rs/crates/core/src/domain/stage/{character,lorebook}.rs`
- `elaina-rs/crates/core/src/service/performance/{mod,chara_card,cbs_macros,lorebook_retriever,scene_compiler}.rs`
- `elaina-rs/crates/core/src/service/speech/tts.rs`
- `elaina-rs/crates/core/src/runtime/theater.rs`
- `elaina-rs/Web/src/Service/{commandBus,theaterApi}.ts`
- `elaina-rs/Web/src/UI/Theater/{BackdropStage.tsx,TheaterWindow.tsx}`
- `elaina-rs/Web/scripts/check-theater-stage.mjs`

## Path/OS Compatibility Check

- All extracted card avatars (`Data/Theater/Avatars/`) and `.charx` sprite assets (`Data/Theater/Assets/{card_id}/`) resolve relative to the runtime project root.
- `.charx` archive extraction validates archive size (`48 MiB`), entry count (`256`), per-entry uncompressed size (`16 MiB`), CRC32 integrity, image extensions, and blocks path traversal (`..`, drive letters, NUL bytes).
- `TtsService` `ref_audio_path` overrides canonicalize and restrict paths to `Data/`, `Characters/`, or `Voice/` under the project root.

## Implementation Steps

1. Create this planning record before editing any source files.
2. Extend `domain/stage` models, Lorebook regex + `scan_depth`, add `cbs_macros.rs`, and unify `chara_card.rs` + hardened `.charx` parsing.
3. Implement `scene_compiler.rs`, `TtsService` safe `ref_audio_path` override, streaming `TheaterManager::send_turn`, async backdrop spawning, and Tauri runtime theater commands.
4. Build `BackdropStage.tsx`, upgrade `TheaterWindow.tsx` + `theaterApi.ts` + `commandBus.ts`, and add `check-theater-stage.mjs`.
5. Run Rust and Web verification gates, deploy the Windows debug executable to `Startup/`, and record verified outcomes below.

## Verification

- `cargo check --workspace --all-targets`
- `cargo test -p elaina-core --lib domain::stage`
- `cargo test -p elaina-core --lib service::performance`
- `cargo test -p elaina-core --lib runtime::theater`
- `cargo test -p elaina-core --lib service::speech`
- `cargo test -p elaina-tauri`
- `node elaina-rs/Web/scripts/check-theater-stage.mjs`
- `npm --prefix elaina-rs/Web run build`

## Real-Run Plan

- Exercise deterministic Rust unit/protocol suites (card parsing including `zTXt` PNG and `.charx` archives, CBS macros, Lorebook regex/`scan_depth`, empty-stage scene compiler, streaming parser, TTS cache stability) and Node frontend verification gates. Live LLM streaming turns, generated image API calls, perceived WebView backdrop cross-fades, and real audio playback remain unverified until interactive acceptance.

## Startup Sync Plan

- Run `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb` after `npm run build` and Rust tests pass, confirming `Startup/elaina-tauri-debug.exe` SHA-256 and `Web/dist/index.html`.

## Rollback/Follow-Up Risks

- All new `CharacterCard` / `LorebookEntry` / `VoiceBinding` fields use `#[serde(default)]` to preserve existing `Data/Theater/catalog.json` sessions.
- External `.charx` parsing intentionally implements uncompressed (`STORE`) and `DEFLATE` ZIP entries with bounded memory caps; exotic ZIP compression methods (`LZMA`, `ZSTD`) are rejected explicitly rather than risking unbounded extraction.

## Result Record

- **Changed**:
  - `elaina-rs/crates/core/src/domain/stage/{character,lorebook,mod}.rs`: added `ref_audio_path` on `VoiceBinding`, `use_regex` / `scan_depth` / `extensions` on `LorebookEntry`, `post_history_instructions` / `alternate_greetings` on `CharacterCard`, regex key compilation, and `match_lorebook_entries_with_turns` turn-window slicing.
  - `elaina-rs/crates/core/src/service/performance/{mod,cbs_macros,chara_card,lorebook_retriever,scene_compiler,voice_prefetch}.rs`: added single-pass `expand_cbs_macros`, unified `chara_card.rs` to delegate PNG/JPEG/WebP/JSON decoding to `infra::loader::character_card::decode_character_card_file` + added hardened `.charx` ZIP extraction, added `scene_compiler.rs` (weather inference, environment cue fallback probe, anti-ghosting uninhabited backdrop prompts, opening greeting speech cleanup), and propagated `scan_depth` in `HybridLorebookRetriever`.
  - `elaina-rs/crates/core/src/service/speech/tts.rs`: added validated `ref_audio_path` override confined to project `Data/`, `Characters/`, or `Voice/` without mutating default cache hashes.
  - `elaina-rs/crates/core/src/runtime/theater.rs`: upgraded `import_card_bytes` (persisting `.charx` expression sprites & avatars), `create_session` (CBS macro expansion, alternate greetings, non-empty opening `speech_text`), `build_theater_director_prompt` / `build_theater_user_payload` (static prefix + `mes_example` + `post_history_instructions`), `send_turn` (streaming `ObjectEvent` beat emission + 0 ms `atmosphere_changed` + async `tokio::spawn` `backdrop_ready`), `update_card_voice_binding`, and `theater_audio_lease`.
  - `elaina-rs/Web/src/{components/MascotCanvas.tsx,Service/commandBus.ts,Service/theaterApi.ts,UI/Theater/BackdropStage.tsx,UI/Theater/TheaterWindow.tsx}` and `elaina-rs/Web/scripts/check-theater-stage.mjs`: added `syncRender` prop guard on `MascotCanvas`, dual-buffer `BackdropStage` with `img.decode()` cross-fade + Canvas 2D weather particles, streaming `object-event` listeners, three-mode portrait rendering + narrator dimming, `VoiceBinding` / `AudioSurfaceLease` / `AnalyserNode` lip-sync wiring, and drawer controls for `.charx` / alternate greetings / voice overrides.
- **Verified**:
  - `cargo check --workspace --all-targets`: exit 0.
  - `cargo test -p elaina-core --lib domain::stage`: 10 passed, 0 failed.
  - `cargo test -p elaina-core --lib service::performance`: 16 passed, 0 failed.
  - `cargo test -p elaina-core --lib runtime::theater`: 2 passed, 0 failed.
  - `cargo test -p elaina-core --lib service::speech`: 32 passed, 0 failed, 3 ignored.
  - `cargo test -p elaina-tauri`: 21 lib + 2 bin tests passed, 0 failed.
  - `node elaina-rs/Web/scripts/check-theater-stage.mjs`: passed.
  - `npm --prefix elaina-rs/Web run build`: passed (`tsc`, all 14 project gates including `check:protocol` and `check:core-boundaries` at 0 debt, plus `vite build`).
- **Real-run result**: Deterministic Rust unit tests, TypeScript compiler, Node stage/architecture gates, and debug executable compilation passed locally. Live interactive LLM streaming turns, image generation API calls, perceived WebView backdrop cross-fade animations, and live multi-speaker audio output remain unverified until interactive Theater acceptance testing.
- **Startup sync result**: `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb` exited 0 and deployed `Startup/elaina-tauri-debug.exe` (`55.9 MB`, SHA-256 `B3AB2042C3837462A42F3D0BEE920E1611073C71FBEF0328FAACE4AF5E245071`); `Web/dist/index.html` refreshed by `npm run build`.
- **Problems encountered**:
  - Initial `.charx` unit test caught icon fallback double-counting (`assets/icon/main.png` added into `expression_assets`); fixed via `seen_paths` and `/icon/` exclusion in `chara_card.rs`.
  - Embedding `MascotCanvas` in `TheaterWindow.tsx` would overwrite main desktop window `renderer.mascot` hit regions; prevented via opt-out `syncRender={false}` prop.
  - `resolveCardExpressionSprite` missed reverse lookup for extended `embarrassed`/`smug`/`proud` mood keys; added full alias keys in `theaterApi.ts` and aligned `mapTheaterCameraToStageCue` with `MascotDrawing.ts`'s `StageCameraCue` union.
- **Remaining risks/follow-up**: Run interactive Theater window acceptance with an online LLM + image generation provider to visually inspect dual-buffer transitions, weather particles, `.charx` sprite switching, and per-card TTS switching in live playback.
- **Commit**: `feat(stage-ui-settei): add Galgame/Theater stage, Wandering Witch UI, native TTS crate, and Elaina visual settei`.

---

## Theater Turn Cancellation & Companion Background Silence Plan (2026-12-22)

Status: Planned.

Scope:
1. **Theater generation abort/stop mechanism** (`send_turn_with_parent`, `regenerate_node`, `continue_node`):
   - Add per-session cancellation token (`TheaterCancelToken` backed by `AtomicBool` + `tokio::sync::Notify`) managed by `SessionInFlightGuard` inside `TheaterManager`, plus `TheaterManager::cancel_turn(session_id)` and `dispatch_theater_write` action `"theater_cancel_turn"`.
   - Race `tokio::select!` against `cancel_token.cancelled()` during LLM stream connect, non-streaming `chat_raw_messages_once`, and streaming `stream.next().await` loops so users can abort immediately even before TTFT.
   - Preserve partial generated prose when visible tokens have already arrived (`cancelled: true, partialSaved: true`), or exit cleanly without writing an empty node when cancelled before output (`cancelled: true, partialSaved: false`).
   - Add clickable "停笔中止" stop control in `TheaterQuillComposer` while `sending` (plus `Esc` shortcut when no modal/drawer is open, and auto-cancel on `TheaterWindow` unmount) restoring unsent prompt text when aborted before first token.
2. **Silence companion proactive/background voice while Theater is open**:
   - Gate `start_scheduler_loop` idle proactive greeting in `crates/tauri/src/lib.rs` behind `!in_place_modal_open` so opening Theater/Settings never triggers backend `idle_proactive_greeting` speech.
   - Pass `showSettings || settingsWindowOpen || theaterWindowOpen` into `useCompanionInteractions` (`settingsOpen`) and gate `longHoverGreeting` + `runTimedRoast` (including post-await checks) so timed roasts and hover greetings never fire while Theater/Settings is open.
   - On `theaterWindowOpen` becoming `true` in `App.tsx`, immediately retire active companion speech (`retireCompanionSpeech("window_change")`), invalidate delayed proactive dialogue, and interrupt any in-flight companion turn; also pass `companionAudioMuted: theaterWindowOpen` into `useCompanionEventBridge` and gate `finishDialogueTurn` speech dispatch so stray companion TTS events cannot play aloud over Theater.

Affected surfaces:
- `elaina-rs/crates/core/src/runtime/theater.rs`
- `elaina-rs/crates/tauri/src/lib.rs`
- `elaina-rs/Web/src/Service/{commandBus.ts,theaterApi.ts,useCompanionInteractions.ts,useCompanionEventBridge.ts}`
- `elaina-rs/Web/src/App.tsx`
- `elaina-rs/Web/src/UI/Theater/{TheaterWindow.tsx,TheaterFolio.css}`
- `elaina-rs/Docs/programs/THEATER_TAVERN_DYNAMIC_STAGE_PLAN.md`

Path/OS compatibility check:
- Uses portable `tokio::sync::Notify` / `AtomicBool` and existing cross-platform `WindowManager::is_in_place_modal_open()`; no OS-specific paths or APIs introduced.

Verification:
- `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-core --lib "runtime::theater"` (incl. new cancellation token tests)
- `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-tauri --lib`
- `npm run build` (from `E:\Elaina\elaina-rs\Web`, all 14 gates + `vite build`)
- `node scripts/check-theater-stage.mjs`
- `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb`

### Theater Turn Cancellation & Companion Background Silence Results

Changed:
- `crates/core/src/runtime/theater.rs`: added per-session `TheaterCancelToken` (`AtomicBool` + `tokio::sync::Notify`) held by `SessionInFlightGuard`, `TheaterManager::cancel_turn(session_id)`, and `dispatch_theater_write` action `"theater_cancel_turn"`; raced `tokio::select!` across LLM stream connect, non-streaming `chat_raw_messages_once`, and streaming `stream.next().await` loops in `send_turn_with_parent` (also used by `regenerate_node`) and `continue_node` so mid-flight turns abort immediately while preserving already-streamed prose (`partialSaved: true`) or exiting cleanly without writing an empty page (`partialSaved: false`), and skipping async backdrop/memory-table sidecars on cancel.
- `crates/tauri/src/lib.rs`: gated `start_scheduler_loop` `idle_proactive_greeting` behind `!in_place_modal_open` (`WindowManager::is_in_place_modal_open()`) so backend idle greetings never fire while Theater/Settings is open.
- `Web/src/Service/{commandBus.ts,theaterApi.ts,useCompanionInteractions.ts,useCompanionEventBridge.ts}`, `Web/src/App.tsx`, `Web/src/UI/Theater/{TheaterWindow.tsx,TheaterFolio.css}`: added clickable「停笔中止」buttons (composer wax seal + waiting-line button + `Esc` shortcut + unmount auto-cancel) restoring unsent prompt drafts when stopped before first token; passed `showSettings || settingsWindowOpen || theaterWindowOpen` to `useCompanionInteractions` (`settingsOpen`) and gated `longHoverGreeting`/`runTimedRoast`; immediately retired active companion speech and interrupted in-flight turns on opening Theater while passing `companionAudioMuted: theaterWindowOpen` to `useCompanionEventBridge` to block stray companion TTS playback over Theater.
Verified:
- `cargo test -p elaina-core --lib "runtime::theater"` — PASS (19 passed, 0 failed, incl. `theater_cancel_turn_signals_in_flight_token_and_cleans_up_on_drop`).
- `cargo test -p elaina-tauri --lib` — PASS (31 passed, 0 failed).
- `npm run build` (`tsc` + all 14 gates incl. `check:speech-lifecycle`, `check:window-shell`, `check:docs` 188 links + `vite build` 4.44s) & `node scripts/check-theater-stage.mjs` — PASS.
Real-run & Startup sync: deployed `Startup/elaina-tauri-debug.exe` (`56.51 MB`, SHA-256 `E7546820ACB66B5E2738A80BBDFF7E85760D43537DB6E6669390F895355E5C16`, stopped previous PID 38808, `-NoRestart`); live interactive abort-before-TTFT / mid-stream preservation and multi-minute Theater silence await user relaunch check.
Problems encountered: `check-companion-speech-ownership.mjs` evaluates `finishDialogueTurn` in an isolated scope; moved the mute gate cleanly into `useCompanionEventBridge.ts` (`finishPendingDialogueTurn`) so the contract stays intact.
Commit: pending.

---

## Theater Desktop Interaction Overhaul (Selection, Context Menu, Scoped Shortcuts, In-Session Search)

### Goals
1. **Manuscript Text Selection & Selection Popover**: Enable native `select-text` on the manuscript reading surface and user prompt block; guard `advanceBeat` against drag/selection accidental triggers; remove prose `onDoubleClick` edit hijacking; add a sunlit-parchment floating Selection Popover (`复制` / `引用回应` / `局部改写` / `记入备忘` / `收录世界书` / `朗读此段`).
2. **Adaptive Parchment Context Menu**: Add a custom Grimoire context menu (`selection` | `manuscript` | `card` contexts) with shortcut hints, viewport clamping, `Shift + Right-Click` native passthrough, and zero interference inside `TavernCompatRenderer` sandbox iframes.
3. **Focus-Scoped Keyboard Shortcuts & Discovery**: Enforce a strict focus scope hierarchy (`input/edit` > `popovers/menus` > `modals/codex/drawers` > `reading`), close all active overlay layers cleanly on `Esc` (and allow `Esc` generation abort while focused in composer), add sibling draft switching (`[`/`]` or `Alt+←`/`Alt+→`), composer focus (`/` or `I`), in-place edit (`E`, `Ctrl+S`/`Ctrl+Enter` save), regenerate/continue (`R`/`C`), panel toggles (`Ctrl+1..4`), font zoom (`Ctrl+=`/`-`/`0`), voice toggle (`M`), `Home`/`End`, and `?` shortcut cheat-sheet modal.
4. **In-Session Full-Text Search (`Ctrl+F`)**: Search across all `stagePages` in the active session with match counter, `Enter`/`Shift+Enter` next/prev navigation, direct page jump, and matched-excerpt preview.
5. **Metrics Accuracy & Dual Deployment**: Fix single-burst `gen_ms < 50` TPS inflation in `crates/core/src/runtime/theater.rs` (fallback to `total_ms.max(1)` for single-chunk tool calls), verify all automated gates/tests, and sync both `Startup/elaina-tauri-debug.exe` and `Startup/elaina-tauri.exe` (release).

### Results & Verification
- **Code Delivered**:
  - `Web/src/UI/Theater/TheaterInteractionOverlays.tsx`: Added `TheaterSelectionPopover`, `TheaterContextMenu`, `TheaterSessionSearchBar`, and `TheaterShortcutsHelpModal`.
  - `Web/src/UI/Theater/TheaterWindow.tsx`: Restored `select-text` on manuscript prose and user prompts; added pointer-drag & selection guards on `advanceBeat`; wired floating selection popover (`复制` / `引用回应` / `局部改写` / `记入备忘` / `收录世界书` / `朗读`), 3-context Grimoire right-click menu (`Shift+Right-Click` native passthrough), `Ctrl+F` cross-page search, `?` cheat-sheet modal, and focus-scoped global keyboard shortcuts (`←`/`→`, `↑`/`↓`, `PgUp`/`PgDn`, `Home`/`End`, `[`/`]` & `Alt+←`/`→` sibling drafts, `/` or `I` focus composer, `E` + `Ctrl+S`/`Ctrl+Enter` edit/save, `R`/`C`, `Ctrl+1..4`, `Ctrl+=`/`-`/`0`, `M`, unified layered `Esc`).
  - `Web/src/UI/Theater/renderers/GrimoirePageRenderer.tsx` & `TavernCompatRenderer.tsx`: Removed prose `onDoubleClick` edit hijacking so native word selection works cleanly.
  - `Web/src/UI/Theater/TheaterCodexView.tsx`: Added `initialWorldbookSeed` handoff for creating pre-populated Worldbook entries from selected Theater prose.
  - `crates/core/src/runtime/theater.rs`: Fixed single-burst `gen_ms < 50` TPS fallback to `total_ms.max(1)` on both send and continue paths.
  - `Web/scripts/check-theater-stage.mjs`: Added structural regression checks for selection safety, no double-click hijack, overlays, and `Shift+Right-Click` passthrough.
- **Automated Verification**:
  - `cargo test -p elaina-core --lib "runtime::theater"` — PASS (`20 passed; 0 failed`).
  - `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-tauri --lib` — PASS (`31 passed; 0 failed`).
  - `npm run build` (`tsc` + all 14 repository gates + `vite build` 2.18s) & `node Web/scripts/check-theater-stage.mjs` — PASS.
- **Startup Sync (Debug + Release)**:
  - Debug: `Startup/elaina-tauri-debug.exe` (`59,757,568` bytes / `57.0 MB`, SHA-256 `36EF9D887A32B6E80D1AE632CBCEA2D52595C642CDBCB1BCCFBB5CCAAB98D12F`, deployed via `deploy-debug.ps1 -NoRestart -SkipWeb`).
  - Release: `Startup/elaina-tauri.exe` (`32,140,288` bytes / `30.7 MB`, SHA-256 `CD69704CF4BDCCECAC2681354CA6E6BAED2122F2965F40E99E95FF583B85F205`, built via `cargo build --release -p elaina-tauri` with fresh `Web/dist`, backed up previous to `elaina-tauri.previous.exe`).
- **Remaining Risks / Unverified Live Boundary**:
  - Live desktop WebView2 interaction feel (popover clamping at window edges, right-click ergonomics, TTS snippet playback, and live single-chunk TPS readout) awaits interactive user check on launch.
- **Commit**: Pending user review / workspace commit.

---




### Scope & Goals
Address all 6 verified audit findings from code review of Waves 1–3:
1. **P0 Pre-Send `CHAT_COMPLETION_PROMPT_READY` Hook + Real `replacePreset` / `replaceTavernRegexes` Persistence**:
   - Allow `prepare_turn_request` to run even when `preset.spreset` is `None` (whenever enabled `tavern_helper.scripts` exist).
   - Add `elaina_sandbox_prompt_ready_request` / `response` round-trip so `TheaterSessionScriptHost` invokes `CHAT_COMPLETION_PROMPT_READY` listeners to modify `request.messages` (`eventData.chat`) prior to `sendTurn`.
   - Implement `preset.update` and `regex.update` sandbox RPCs backed by `TheaterManager::bridge_update_preset` and `bridge_update_regexes` so `replacePreset` / `updatePresetWith` / `replaceTavernRegexes` / `updateTavernRegexesWith` persist to `catalog` and refresh frontend state.
2. **P0 Per-Script Closure Isolation in `TheaterSessionScriptHost`**:
   - Eliminate shared `window.__elainaActiveScriptId` / `__elainaActiveScriptName` race condition by creating per-script scoped `TavernHelper` wrappers (`__elainaCreateScopedScriptBridge(scriptId, scriptName)`) passed into each script's IIFE closure.
3. **P1 Frontend `ejsRuntime.ts` Real `getwi` + Distinct `lastUserMessage` / `lastCharMessage`**:
   - Hydrate `lorebookEntries` (`{ book, name, content }`) into `SandboxSeedContext` and `PresetRuntimeContext`, implement worldbook-filtered `getwi(bookName, entryName)` (with nested EJS eval) in `ejsRuntime.ts`, and compute distinct `lastUserMessage` vs `lastCharMessage`.
4. **P1 Inline Styled HTML Fidelity & WebFont `@import` Sandbox Routing**:
   - Preserve inline styled HTML (`<span style/class>`, `<mark>`, `<ruby>`, etc.) in `tavern_compat` via Shadow DOM without tag stripping or `adaptColorForParchment` recoloring; route static light HTML containing `@import` font rules into isolated `elaina-sandbox` iframes (where `/proxy` handles external fonts without violating main-origin `check-release-gate`).
5. **P1 Pure Preset Cache Protection (`helpers.rs`)**:
   - Gate `effective_story_summary` and `history_rag_enabled` behind `preset.builtin` so external SillyTavern presets never suffer host-injected dynamic summary/RAG prefix cache busts.
6. **P2 Accurate Thinking Auto-Dedup & True Zero-Chrome Canvas Stage**:
   - Check post-regex rendered blocks/widgets (not pre-regex raw output) to auto-deduplicate `✦ 思绪折页`.
   - Strip parchment border/shadow, `font-serif`, Roman `CAPUT`, and tilted quill composer in `tavern_compat` Canvas mode (introducing a clean flat modern composer bar and neutral stream cards while keeping Storybook mode unchanged).



---

## Theater Spine Progress Rail & Direct Chapter Deletion

### Goals
1. **True Per-Chapter Spine Rail**: Replace the hard-sampled 10-dot cap in `TheaterBookmarkRail` so sessions up to 48 chapters render every chapter as an individual clickable/hoverable node with semantic markers (multi-draft branch nodes, CG plates, archive boundaries, active ruby diamond, Arabic `第 N / Total 幕` hover preview), and sessions > 48 chapters render full-range proportional ticks plus a hover chapter-window quick picker.
2. **Chapter Quick-Jump & Manage Popover**: Turn the `CAPUT X · Y` rubric into a clickable chapter navigator with direct page-number input (`跳至第 N 幕`), full chapter list auto-scrolled to current page, status badges, and per-chapter quick delete.
3. **Direct Single vs Prune Chapter Deletion**: Extend Rust `delete_node` with `mode: "single" | "prune"` (re-parenting direct children on `"single"` to stitch `N-1 -> N+1` cleanly, cleaning chronicle coverage, and guarding the sole remaining opening node); expose direct `删除` actions in the page header marginalia, manuscript context menu, `Shift+Delete` shortcut, chapter jump popover, and branch tree (with auto-scroll to active page on open).
4. **Dual Build Sync**: Verify all Rust & Web gates and deploy updated `Startup/elaina-tauri-debug.exe` and `Startup/elaina-tauri.exe`.

### Results & Verification
- **Code Delivered**:
  - `crates/core/src/runtime/theater.rs`: Added `delete_node_with_mode(session_id, node_id, "single" | "prune")` (stitching direct children onto `target_parent` on `"single"`, cleaning chronicle coverage records, and protecting the sole remaining opening node); added unit test `delete_node_single_stitches_children_and_prune_removes_subtree`.
  - `Web/src/Service/commandBus.ts`, `Web/src/Service/theaterApi.ts`: Extended `deleteTheaterNode` / `deleteNode` with `mode: "prune" | "single"`.
  - `Web/src/UI/Theater/TheaterFolio.css`, `Web/src/UI/Theater/TheaterWindow.tsx`: Upgraded `TheaterBookmarkRail` to render every chapter individually (diamond `<= 20`, compact `21–48`, dense proportional ticks `> 48`) with semantic markers (anchor, branched, CG, archived, hovered) and Arabic `第 N/Total 幕` preview; turned `CAPUT X · Y` into a clickable chapter navigator trigger; added direct `删除` action in page header marginalia, manuscript context menu, and `Shift+Delete` shortcut.
  - `Web/src/UI/Theater/TheaterInteractionOverlays.tsx`: Added `TheaterChapterJumpModal` (direct page-number input, filter pills, full chapter list with quick delete) and `TheaterDeleteChapterModal` (calm single-chapter stitch vs subtree prune confirmation).
  - `Web/src/UI/Theater/TheaterBranchTree.tsx`: Added auto-scroll to active page on open, `定位当前页` quick button, and dual `仅删此章` / `剪除分支` confirmation for interior nodes.
  - `Web/scripts/check-theater-stage.mjs`: Added structural checks for `TheaterChapterJumpModal` and `TheaterDeleteChapterModal`.
- **Automated Verification**:
  - `cargo test -p elaina-core --lib "runtime::theater"` — PASS (`21 passed; 0 failed`).
  - `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-tauri --lib` — PASS (`31 passed; 0 failed`).
  - `npm run build` (`tsc` + all 14 gates + `vite build` 1.85s) & `node Web/scripts/check-theater-stage.mjs` — PASS.
- **Startup Sync (Debug + Release, also includes Vertex/Gemini/Anthropic streaming tool-call fix)**:
  - Debug: `Startup/elaina-tauri-debug.exe` (`59,776,000` bytes / `57.0 MB`, SHA-256 `2042528BBE6EE2CBD5D13409060E85E920BB5AA994D465832B2099B7C7223F8F`).
  - Release: `Startup/elaina-tauri.exe` (`32,152,064` bytes / `30.7 MB`, SHA-256 `3A273CA29ADD0399907C7ABB9E009D2D247F9D7C19FA6CD6A08A83D52DA5776E`).
- **Remaining Risks / Unverified Live Boundary**:
  - Visual density of the 40+ chapter spine rail, chapter jump popover scroll positioning, and live single-chapter deletion on an active multi-branch session await interactive desktop check.
- **Commit**: Pending user review / workspace commit.

---




### Scope & Goals
Address all 6 verified audit findings from code review of Waves 1–3:
1. **P0 Pre-Send `CHAT_COMPLETION_PROMPT_READY` Hook + Real `replacePreset` / `replaceTavernRegexes` Persistence**:
   - Allow `prepare_turn_request` to run even when `preset.spreset` is `None` (whenever enabled `tavern_helper.scripts` exist).
   - Add `elaina_sandbox_prompt_ready_request` / `response` round-trip so `TheaterSessionScriptHost` invokes `CHAT_COMPLETION_PROMPT_READY` listeners to modify `request.messages` (`eventData.chat`) prior to `sendTurn`.
   - Implement `preset.update` and `regex.update` sandbox RPCs backed by `TheaterManager::bridge_update_preset` and `bridge_update_regexes` so `replacePreset` / `updatePresetWith` / `replaceTavernRegexes` / `updateTavernRegexesWith` persist to `catalog` and refresh frontend state.
2. **P0 Per-Script Closure Isolation in `TheaterSessionScriptHost`**:
   - Eliminate shared `window.__elainaActiveScriptId` / `__elainaActiveScriptName` race condition by creating per-script scoped `TavernHelper` wrappers (`__elainaCreateScopedScriptBridge(scriptId, scriptName)`) passed into each script's IIFE closure.
3. **P1 Frontend `ejsRuntime.ts` Real `getwi` + Distinct `lastUserMessage` / `lastCharMessage`**:
   - Hydrate `lorebookEntries` (`{ book, name, content }`) into `SandboxSeedContext` and `PresetRuntimeContext`, implement worldbook-filtered `getwi(bookName, entryName)` (with nested EJS eval) in `ejsRuntime.ts`, and compute distinct `lastUserMessage` vs `lastCharMessage`.
4. **P1 Inline Styled HTML Fidelity & WebFont `@import` Sandbox Routing**:
   - Preserve inline styled HTML (`<span style/class>`, `<mark>`, `<ruby>`, etc.) in `tavern_compat` via Shadow DOM without tag stripping or `adaptColorForParchment` recoloring; route static light HTML containing `@import` font rules into isolated `elaina-sandbox` iframes (where `/proxy` handles external fonts without violating main-origin `check-release-gate`).
5. **P1 Pure Preset Cache Protection (`helpers.rs`)**:
   - Gate `effective_story_summary` and `history_rag_enabled` behind `preset.builtin` so external SillyTavern presets never suffer host-injected dynamic summary/RAG prefix cache busts.
6. **P2 Accurate Thinking Auto-Dedup & True Zero-Chrome Canvas Stage**:
   - Check post-regex rendered blocks/widgets (not pre-regex raw output) to auto-deduplicate `✦ 思绪折页`.
   - Strip parchment border/shadow, `font-serif`, Roman `CAPUT`, and tilted quill composer in `tavern_compat` Canvas mode (introducing a clean flat modern composer bar and neutral stream cards while keeping Storybook mode unchanged).



---

## Preset Narrative Tag Unification & TavernCompat Sandbox Lifecycle Fix

### Scope & Goals
1. **Unified Thinking Tag Recognition (`prompt_assembler.rs` + `theaterRichText.ts`)**: Extend both Rust streaming/post-parse thinking extraction (`extract_thinking_blocks`) and frontend `extractTheaterThinkingBlocks` to recognize `<think_nya~?>...</think_nya~?>` and `<report_nya~?>...</report_nya~?>` (including trailing `<!-- </think> -->` and unclosed streaming blocks) so preset CoT routes into the top collapsible thinking bar instead of leaking into prose or dropping below prose as a pink widget.
2. **Native Grimoire Parchment Support for Preset Narrative Markup (`theaterRichText.ts` + `prompt_assembler.rs` + `TheaterWindow.tsx`)**:
   - Unwrap `<game>...</game>` cleanly in both Grimoire and TavernCompat prose so raw `<game>` tags never leak.
   - In Grimoire mode (`extractTheaterStatusBlocks`), extract thinking blocks, `<options>/<choices>/<suggestions>`, standalone `<summary>` (`本幕小结`), and `<comment>` (`作者附注`) BEFORE `applyTheaterDisplayRegexScripts` strips HTML-widget regex matches — folding `<summary>`/`<comment>` into subtle parchment foldouts and routing `<options>` into `nativeSparks`.
   - In Rust `parse_direct_narrative_output` and frontend `TheaterWindow.tsx`, populate `✦ 续写灵感` from `<options>/<choices>/<suggestions>` (falling back to existing `suggestedActions`, overriding hardcoded generic fallback strings when real preset options exist on the turn), plus add a non-destructive「填入」action next to each spark.
3. **TavernCompat Sandbox Lifecycle & Widget Placement (`Sandbox/host.ts` + `tavernCompatPipeline.ts` + `TavernCompatRenderer.tsx`)**:
   - Replay `DOMContentLoaded` (bubbling from `document` to `window`) and `load` inside `mountHtmlFragmentInto` after executing injected widget `<script>` tags so widgets bootstrapping on `DOMContentLoaded` (e.g., Meowssiah `前端综合面板`) initialize immediately instead of stalling on `正在读取神谕…`.
   - Hide broken remote `<img>` elements gracefully on `error` while still recording diagnostics, avoiding torn-image placeholders when external hosts (`catbox.moe`) are unreachable.
   - Track `placement: "before_prose" | "after_prose"` for inline HTML widgets in `tavernCompatPipeline.ts` and render `before_prose` widgets above prose and `after_prose` widgets below prose in `TavernCompatRenderer.tsx`.

### Affected Surfaces
- `elaina-rs/crates/core/src/service/performance/prompt_assembler.rs`
- `elaina-rs/Web/src/UI/Theater/theaterRichText.ts`
- `elaina-rs/Web/src/UI/Theater/TheaterWindow.tsx`
- `elaina-rs/Web/src/UI/Theater/renderers/tavernCompatPipeline.ts`
- `elaina-rs/Web/src/UI/Theater/renderers/TavernCompatRenderer.tsx`
- `elaina-rs/Web/src/Sandbox/host.ts`
- `elaina-rs/Web/scripts/check-theater-stage.mjs`

### Path/OS Compatibility Check
- Pure cross-platform Rust regex + TypeScript DOM/React logic; no OS-specific paths or privileges touched.

### Verification Plan
- `cargo test --manifest-path E:\Elaina\elaina-rs\Cargo.toml -p elaina-core --lib "prompt_assembler|runtime::theater"`
- `npm --prefix E:\Elaina\elaina-rs\Web run build` (tsc + all 14 gates + vite build)
- `node E:\Elaina\elaina-rs\Web\scripts\check-theater-stage.mjs` (plus real-sample regression assertions on `<think_nya>`, `<game>`, `<options>`, `<summary>`, `<comment>`, `DOMContentLoaded` replay, and before/after widget placement)
- Rebuild & sync `Startup/elaina-tauri-debug.exe` via `deploy-debug.ps1 -NoRestart -SkipWeb` (and `Startup/elaina-tauri.exe` if requested/needed).

### Rollback / Follow-up Risks
- Presets whose HTML `<options>` scripts directly access `window.parent.document.getElementById('send_textarea')` remain blocked from parent DOM mutation by cross-origin `elaina-sandbox` isolation; users can always click the extracted options directly inside Theater's native `✦ 续写灵感` popover in both views.

### Results & Verification
- **Changed**:
  - `crates/core/src/service/performance/prompt_assembler.rs`: Extended `extract_thinking_blocks` for `<think_nya~?>` / `<report_nya~?>` (closed, trailing `<!-- </think> -->`, and unclosed streaming), and extended `parse_direct_narrative_output` to extract `<options>`/`<choices>`/`<suggestions>` into `sparks` when `<sparks>` is absent; added unit test `extracts_think_nya_and_preset_options_into_thinking_and_sparks`.
  - `Web/src/UI/Theater/theaterRichText.ts`: Extended `extractTheaterThinkingBlocks` for `<think_nya~?>`/`<report_nya~?>`, added `extractTheaterNativeSparks`, and updated `extractTheaterStatusBlocks` to extract thinking blocks, unwrap `<game>`, harvest `<options>`, and fold standalone `<summary>` (`本幕小结`) / `<comment>` (`作者附注`) into Grimoire parchment foldouts before preset HTML-widget regexes strip them.
  - `Web/src/UI/Theater/TheaterWindow.tsx`: Wired `effectiveSuggestedActions` to prefer live/saved native `<options>` sparks and added a non-destructive `填入` composer action beside each spark.
  - `Web/src/UI/Theater/renderers/tavernCompatPipeline.ts` & `TavernCompatRenderer.tsx`: Unwrapped `<game>` tags cleanly and tracked `before_prose` / `after_prose` placement so inline widgets render in their original relative position around prose.
  - `Web/src/Sandbox/host.ts`: Replayed `DOMContentLoaded` (bubbling `document -> window`) + `load` after dynamically injecting widget `<script>` tags, and attached graceful `img.onerror` hiding + diagnostics for unreachable remote images.
  - `Web/scripts/check-theater-stage.mjs`: Added regression suite #12 covering `<think_nya>`, `<game>`, `<options>`, `<summary>`, `<comment>`, widget placement, and `DOMContentLoaded` replay.
- **Verified**:
  - `cargo test -p elaina-core --lib "prompt_assembler"` — PASS.
  - `npm --prefix Web run build` (`tsc` + all 14 repository gates + `vite build` 3.43s) — PASS.
  - `node Web/scripts/check-theater-stage.mjs` — PASS (475ms).
  - Real-session verification against `Data/Theater/Sessions/theater_1797957844941_1318.json` + `Meowssiah-2.1.9-3`: confirmed Grimoire routes `1553`-char `<think_nya>` to top thinking bar, produces tag-free prose (`3066` chars), harvests all 3 `<options>` into `nativeSparks`, and folds `本幕小结`/`作者附注`; confirmed TavernCompat lifts `<think_nya>`, strips `<game>`, and mounts only `前端综合面板` (`after_prose`) + card HUD.
- **Real-run & Startup Sync Result**:
  - Debug: `Startup/elaina-tauri-debug.exe` (`57.0 MB`, SHA-256 `8D2CD52BA161D65A2AD034A3E4C1BF65F3D943BD3DBA328CA546FA91116540A6`, deployed via `deploy-debug.ps1 -NoRestart -SkipWeb`). Visual live check in WebView2 awaits user relaunch; Release rebuild pending confirmation.
- **Problems Encountered**: Initial `tavernPipe` typo in `check-theater-stage.mjs` fixed to `tavernPipeline`.
- **Commit**: Pending user review / workspace commit.

---




### Scope & Goals
Address all 6 verified audit findings from code review of Waves 1–3:
1. **P0 Pre-Send `CHAT_COMPLETION_PROMPT_READY` Hook + Real `replacePreset` / `replaceTavernRegexes` Persistence**:
   - Allow `prepare_turn_request` to run even when `preset.spreset` is `None` (whenever enabled `tavern_helper.scripts` exist).
   - Add `elaina_sandbox_prompt_ready_request` / `response` round-trip so `TheaterSessionScriptHost` invokes `CHAT_COMPLETION_PROMPT_READY` listeners to modify `request.messages` (`eventData.chat`) prior to `sendTurn`.
   - Implement `preset.update` and `regex.update` sandbox RPCs backed by `TheaterManager::bridge_update_preset` and `bridge_update_regexes` so `replacePreset` / `updatePresetWith` / `replaceTavernRegexes` / `updateTavernRegexesWith` persist to `catalog` and refresh frontend state.
2. **P0 Per-Script Closure Isolation in `TheaterSessionScriptHost`**:
   - Eliminate shared `window.__elainaActiveScriptId` / `__elainaActiveScriptName` race condition by creating per-script scoped `TavernHelper` wrappers (`__elainaCreateScopedScriptBridge(scriptId, scriptName)`) passed into each script's IIFE closure.
3. **P1 Frontend `ejsRuntime.ts` Real `getwi` + Distinct `lastUserMessage` / `lastCharMessage`**:
   - Hydrate `lorebookEntries` (`{ book, name, content }`) into `SandboxSeedContext` and `PresetRuntimeContext`, implement worldbook-filtered `getwi(bookName, entryName)` (with nested EJS eval) in `ejsRuntime.ts`, and compute distinct `lastUserMessage` vs `lastCharMessage`.
4. **P1 Inline Styled HTML Fidelity & WebFont `@import` Sandbox Routing**:
   - Preserve inline styled HTML (`<span style/class>`, `<mark>`, `<ruby>`, etc.) in `tavern_compat` via Shadow DOM without tag stripping or `adaptColorForParchment` recoloring; route static light HTML containing `@import` font rules into isolated `elaina-sandbox` iframes (where `/proxy` handles external fonts without violating main-origin `check-release-gate`).
5. **P1 Pure Preset Cache Protection (`helpers.rs`)**:
   - Gate `effective_story_summary` and `history_rag_enabled` behind `preset.builtin` so external SillyTavern presets never suffer host-injected dynamic summary/RAG prefix cache busts.
6. **P2 Accurate Thinking Auto-Dedup & True Zero-Chrome Canvas Stage**:
   - Check post-regex rendered blocks/widgets (not pre-regex raw output) to auto-deduplicate `✦ 思绪折页`.
   - Strip parchment border/shadow, `font-serif`, Roman `CAPUT`, and tilted quill composer in `tavern_compat` Canvas mode (introducing a clean flat modern composer bar and neutral stream cards while keeping Storybook mode unchanged).



---

## Theater Light-Frontend Card Support Overhaul (P0 + P1)

### Scope & Goals
Survey of the active library (`41` cards, `21` containing HTML/CSS/JS frontend elements) revealed five bottlenecks in light-frontend card rendering and interaction. This wave addresses both P0 and P1:
1. **P0 — Multi-Match Interleaved Block Pipeline (`tavernCompatPipeline.ts`, `TavernCompatRenderer.tsx`)**:
   - Iterate all global matches of each display HTML widget regex (bounded at 16 per script) instead of only `re.exec()` once, inserting deterministic `@@ELAINA_TAVERN_WIDGET_<n>@@` sentinels so multiple light-frontend blocks (SMS bubbles, system notices, cards) are never swallowed and render interleaved in exact original prose order (`blocks: TavernCompatPageBlock[]`).
   - Classify each inline widget with `isStaticLightHtml` (pure HTML+CSS without `<script>`, inline `on*` handlers, `javascript:`, or `<iframe>`) so static light-frontend blocks do not consume sandbox iframe slots.
   - Replace silent `inlineWidgets.slice(0, 2)` truncation with active-slot management: static HTML+CSS widgets mount unconditionally via Shadow DOM; interactive JS widgets mount within `resolveMaxLiveSandboxIframes()` (`<= 2` desktop / `<= 1` mobile) and any overflow JS widget renders a 1-click mount/swap parchment trigger card so no widget is ever silently dropped.
2. **P0 — Separate Preset UI Skin vs Card Frontend Toggle (`TheaterWindow.tsx`)**:
   - Detect when the active preset carries full-HTML display skin regexes (e.g. Meowssiah `前端综合面板`) separately from card regexes, and provide a persisted 1-click toggle (`隐藏预设皮肤` / `预设皮肤`) beside the `酒馆原版` pill (defaulting to hiding preset HTML skins when the active card already ships its own frontend so preset themes never clash with card UIs).
3. **P0 — Sandbox Bridge & Legacy Parent-DOM Action Compatibility (`Sandbox/tavernBridge.ts`, `Sandbox/host.ts`, `TheaterHtmlWidget.tsx`)**:
   - Fix `getChatMessages('-1')` negative string index parsing bug and expand `{{lastMessageId}}`/`{{currentMessageId}}` range macros.
   - Add `updateVariablesWith`, `triggerSlashWithResult`, `getLorebookSettings`, and enrich `SillyTavern.getContext()` with `generate()`, `executeSlashCommands()`, `executeSlashCommandsWithOptions()`, `characters`, `characterId`/`this_chid`, `eventSource`, `event_types`, and `saveMetadata()`.
   - Forward legacy `{ type: 'resizeIframe', height }` postMessages to `elaina_iframe_height` and provide safe in-sandbox fallback storage if `localStorage` throws in opaque origins.
   - Provide a strictly sandbox-local virtual `#send_textarea` / `#send_but` shim (`__elainaVirtualParentDoc`) routed exclusively through whitelisted `elaina_th_trigger_slash` (`/setinput` / `/send`) messages for legacy inline scripts accessing `window.parent.document` (zero host DOM exposure, preserving cross-origin isolation).
4. **P1 — Lightweight Shadow DOM Static Renderer & Floating Widget Controls (`TheaterLightShadowWidget.tsx`, `TavernCompatRenderer.tsx`, `TheaterHtmlWidget.tsx`)**:
   - Render `isStaticLightHtml` widgets inside an isolated open Shadow DOM host (`TheaterLightShadowWidget.tsx`) with strict HTML sanitization (stripping `<script>`, `<iframe>`, `<object>`, `<embed>`, `<meta>`, `on*`, `javascript:`), `:host` style isolation, and broken-image fallback — zero iframe overhead and instant 0ms paint.
   - Add a sleek hover/top mini-control bar on inline widgets supporting `↻ 重载` (re-mount iframe), `宽幅 ⤢` (inspect any inline widget in a centered wide modal), and diagnostics toggle.

### Affected Surfaces
- `elaina-rs/Web/src/UI/Theater/renderers/tavernCompatPipeline.ts`
- `elaina-rs/Web/src/UI/Theater/renderers/TheaterLightShadowWidget.tsx` (new)
- `elaina-rs/Web/src/UI/Theater/renderers/TavernCompatRenderer.tsx`
- `elaina-rs/Web/src/UI/Theater/TheaterHtmlWidget.tsx`
- `elaina-rs/Web/src/UI/Theater/TheaterWindow.tsx`
- `elaina-rs/Web/src/Sandbox/tavernBridge.ts`
- `elaina-rs/Web/src/Sandbox/host.ts`
- `elaina-rs/Web/scripts/check-theater-stage.mjs`
- `elaina-rs/Web/scripts/check-theater-compat-runtime.mjs`

### Path/OS Compatibility Check
- Pure frontend TypeScript/React/Shadow DOM/Sandbox bridge; preserves `resolveMaxLiveSandboxIframes()` desktop (`2`) and mobile (`1`) budgets and cross-origin `elaina-sandbox` isolation across Windows/Linux/macOS/Android.

### Verification Plan
- `npm --prefix E:\Elaina\elaina-rs\Web run build` (`tsc` + all 14 gates + `vite build`)
- `node E:\Elaina\elaina-rs\Web\scripts\check-theater-stage.mjs`
- `node E:\Elaina\elaina-rs\Web\scripts\check-theater-compat-runtime.mjs`
- Real-library smoke test against actual cards (`蛊真人 v10.2`, `家规`, `合欢天下第一鸭`, `女尊都市`, `成为大小姐的狗吧`)
- Rebuild & sync `Startup/elaina-tauri-debug.exe` via `deploy-debug.ps1 -NoRestart -SkipWeb` (and Release if requested).

### Rollback / Follow-up Risks
- Cards using exotic non-standard parent DOM queries beyond `#send_textarea` / `#send_but` remain safely isolated; Shadow DOM static widgets that rely on global page CSS variables can still be switched to sandbox iframe or wide modal inspection if needed.

### Results & Verification
- **Changed**:
  - `Web/src/UI/Theater/renderers/tavernCompatPipeline.ts`: Replaced single `re.exec()` widget match with bounded global multi-match (`<= 16`/script) sentinel substitution (`@@ELAINA_TAVERN_WIDGET_<n>@@`), emitting an ordered interleaved `blocks: TavernCompatPageBlock[]` stream (`prose` ↔ `widget`) plus `isStaticLightHtml` classification and `scriptProducesHtmlSkinWidget()` helper.
  - `Web/src/UI/Theater/renderers/TheaterLightShadowWidget.tsx` (new): Zero-iframe open Shadow DOM renderer for pure HTML+CSS light-frontend blocks with strict HTML/CSS sanitization (`<script>`/`<iframe>`/`on*`/`javascript:` stripped) and broken-image hiding.
  - `Web/src/UI/Theater/renderers/TavernCompatRenderer.tsx`: Rendered interleaved `prepared.blocks`; mounted static light-frontend widgets unconditionally via Shadow DOM (0 iframe slots); preserved `resolveMaxLiveSandboxIframes()` (`<= 2` desktop / `<= 1` mobile) while replacing silent truncation of extra JS widgets with 1-click mount/swap cards; added per-widget mini-control bar (`↻ 重载`, `全宽 ⤢`) and centered wide inspection modal (`Esc` to close).
  - `Web/src/UI/Theater/TheaterHtmlWidget.tsx`: Added pinned-origin legacy `{ type: 'resizeIframe', height }` handling, `reloadVersion` remount support, and `IntersectionObserver` `lazyMount` support.
  - `Web/src/UI/Theater/TheaterWindow.tsx`: Added persisted `elaina_theater_preset_html_skin_mode` (`仅卡内前端` / `含预设皮肤`) toggle beside `酒馆原版`, auto-suppressing preset HTML skin regexes when the active card already ships its own frontend UI.
  - `Web/src/Sandbox/tavernBridge.ts` & `Web/src/Sandbox/host.ts`: Fixed `getChatMessages('-1')` negative string index parsing + `{{lastMessageId}}`/`{{currentMessageId}}` range macros; added `updateVariablesWith`, `triggerSlashWithResult`, `getLorebookSettings`, enriched `SillyTavern.getContext()` (`generate`, `executeSlashCommandsWithOptions`, `characters`, `eventSource`, `event_types`, `saveMetadata`), added opaque-origin `localStorage` fallback, and installed strictly sandbox-local virtual `#send_textarea`/`#send_but` shim (`__elainaVirtualParentDoc`) routing legacy parent-DOM composer scripts safely through `/setinput` & `/send`.
  - `Web/scripts/check-theater-stage.mjs`: Added regression suite #13 covering multi-match interleaved blocks, static Shadow DOM classification, negative `getChatMessages('-1')`, virtual parent-DOM shim, and preset skin toggle.
- **Verified**:
  - `npm --prefix Web run build` (`tsc` + all 14 gates + `vite build` 4.56s) — PASS.
  - `node Web/scripts/check-theater-stage.mjs` — PASS.
  - `node Web/scripts/check-theater-compat-runtime.mjs` (Playwright live sandbox isolation, lazy-load, `/proxy` routing, Proxy diagnostics & 20-turn reload checks) — PASS.
  - Real-library smoke test across all 21 frontend cards in `Data/Theater/cards/` — PASS (0 errors).
- **Real-run & Startup Sync Result**:
  - Debug: `Startup/elaina-tauri-debug.exe` (`57.0 MB`, SHA-256 `98B19B45F50CD8A453CB332606067470BB98FD7A2CE337E44D5C52AF73874007`, deployed via `deploy-debug.ps1 -NoRestart -SkipWeb`). Live WebView2 visual/click ergonomics across individual cards awaits user testing; Release rebuild pending confirmation.
- **Problems Encountered**: Initial regex escape typo in `check-theater-stage.mjs` for `^-?\d+$` check fixed to literal `includes`.
- **Commit**: Pending user review / workspace commit.

---




### Scope & Goals
Address all 6 verified audit findings from code review of Waves 1–3:
1. **P0 Pre-Send `CHAT_COMPLETION_PROMPT_READY` Hook + Real `replacePreset` / `replaceTavernRegexes` Persistence**:
   - Allow `prepare_turn_request` to run even when `preset.spreset` is `None` (whenever enabled `tavern_helper.scripts` exist).
   - Add `elaina_sandbox_prompt_ready_request` / `response` round-trip so `TheaterSessionScriptHost` invokes `CHAT_COMPLETION_PROMPT_READY` listeners to modify `request.messages` (`eventData.chat`) prior to `sendTurn`.
   - Implement `preset.update` and `regex.update` sandbox RPCs backed by `TheaterManager::bridge_update_preset` and `bridge_update_regexes` so `replacePreset` / `updatePresetWith` / `replaceTavernRegexes` / `updateTavernRegexesWith` persist to `catalog` and refresh frontend state.
2. **P0 Per-Script Closure Isolation in `TheaterSessionScriptHost`**:
   - Eliminate shared `window.__elainaActiveScriptId` / `__elainaActiveScriptName` race condition by creating per-script scoped `TavernHelper` wrappers (`__elainaCreateScopedScriptBridge(scriptId, scriptName)`) passed into each script's IIFE closure.
3. **P1 Frontend `ejsRuntime.ts` Real `getwi` + Distinct `lastUserMessage` / `lastCharMessage`**:
   - Hydrate `lorebookEntries` (`{ book, name, content }`) into `SandboxSeedContext` and `PresetRuntimeContext`, implement worldbook-filtered `getwi(bookName, entryName)` (with nested EJS eval) in `ejsRuntime.ts`, and compute distinct `lastUserMessage` vs `lastCharMessage`.
4. **P1 Inline Styled HTML Fidelity & WebFont `@import` Sandbox Routing**:
   - Preserve inline styled HTML (`<span style/class>`, `<mark>`, `<ruby>`, etc.) in `tavern_compat` via Shadow DOM without tag stripping or `adaptColorForParchment` recoloring; route static light HTML containing `@import` font rules into isolated `elaina-sandbox` iframes (where `/proxy` handles external fonts without violating main-origin `check-release-gate`).
5. **P1 Pure Preset Cache Protection (`helpers.rs`)**:
   - Gate `effective_story_summary` and `history_rag_enabled` behind `preset.builtin` so external SillyTavern presets never suffer host-injected dynamic summary/RAG prefix cache busts.
6. **P2 Accurate Thinking Auto-Dedup & True Zero-Chrome Canvas Stage**:
   - Check post-regex rendered blocks/widgets (not pre-regex raw output) to auto-deduplicate `✦ 思绪折页`.
   - Strip parchment border/shadow, `font-serif`, Roman `CAPUT`, and tilted quill composer in `tavern_compat` Canvas mode (introducing a clean flat modern composer bar and neutral stream cards while keeping Storybook mode unchanged).



---

## Theater Visual Cohesion, Stage Themes & Dockable HUD Wing (Layers 1 + 2 + 3)

### Scope & Goals
Address visual clash between community light-frontend cards (often authored for dark/modern SillyTavern themes) and Elaina's warm vintage parchment UI without corrupting original card palettes:
1. **Layer 1 — Frameless Hover Controls & Official `--SmartTheme*` Variable Injection**:
   - Create `Web/src/Sandbox/themeTokens.ts` mapping each stage theme (`parchment` / `nocturne` / `vellum`) to SillyTavern's official `--SmartTheme*` CSS variables (`--SmartThemeBodyColor`, `--SmartThemeBlurTintColor`, `--SmartThemeBorderColor`, `--SmartThemeQuoteColor`, `--SmartThemeChatTintColor`, etc.) plus `color-scheme` and `data-theme`.
   - Inject and live-sync these tokens into `Sandbox/host.ts` (both initial mount and `elaina_sandbox_patch_state`) and `TheaterLightShadowWidget.tsx` Shadow DOM `:host`.
   - Remove the permanent bordered container and permanent top title strip around inline widgets in `TavernCompatRenderer.tsx`, replacing them with frameless inline embedding and a hover-revealed top-right translucent pill (`↻` / `⤢`) to eliminate nested box-in-box visual clutter.
2. **Layer 2 — 3 Per-Card Remembered Stage Themes (`羊皮纸` / `暮夜` / `素白`)**:
   - Add `data-stage-theme="parchment" | "nocturne" | "vellum"` styling in `TheaterFolio.css` (warm cotton parchment, warm obsidian nocturne dark mode with crisp readable ink/dialogue contrast, and clean neutral vellum paper for modern/anime cards).
   - Persist per-card theme choices in `localStorage` (`elaina_theater_card_stage_themes`) with a compact 3-mode switcher in Theater's top bar, live-syncing stage surfaces and mounted sandbox/Shadow DOM widgets.
3. **Layer 3 — Right Dockable Card HUD Wing (`状态翼栏`)**:
   - Add a collapsible right-hand 3rd column (`.theater-book-spread.has-status-dock`) inside `TheaterWindow.tsx` when status panels exist (`statusWidgets` or `frontispieceStatusBlocks`), letting players keep RPG/MVU HUDs docked beside a completely clean manuscript flow.
   - Automatically hide the duplicate footer status strip while docked and account for the docked status iframe inside `TavernCompatRenderer`'s concurrent iframe budget (`resolveMaxLiveSandboxIframes()`).

### Affected Surfaces
- `elaina-rs/Web/src/Sandbox/themeTokens.ts` (new)
- `elaina-rs/Web/src/Sandbox/types.ts`
- `elaina-rs/Web/src/Sandbox/host.ts`
- `elaina-rs/Web/src/UI/Theater/TheaterFolio.css`
- `elaina-rs/Web/src/UI/Theater/TheaterHtmlWidget.tsx`
- `elaina-rs/Web/src/UI/Theater/renderers/TheaterLightShadowWidget.tsx`
- `elaina-rs/Web/src/UI/Theater/renderers/TavernCompatRenderer.tsx`
- `elaina-rs/Web/src/UI/Theater/TheaterWindow.tsx`
- `elaina-rs/Web/scripts/check-theater-stage.mjs`

### Path/OS Compatibility Check
- Pure frontend CSS/TS/React; preserves cross-origin `elaina-sandbox` isolation and desktop (`<=2`) / mobile (`<=1`) concurrent iframe budgets.

### Verification Plan
- `npm --prefix E:\Elaina\elaina-rs\Web run build` (`tsc` + all 14 gates + `vite build`)
- `node E:\Elaina\elaina-rs\Web\scripts\check-theater-stage.mjs`
- `node E:\Elaina\elaina-rs\Web\scripts\check-theater-compat-runtime.mjs`
- Rebuild & deploy `Startup/elaina-tauri-debug.exe` via `deploy-debug.ps1 -NoRestart -SkipWeb`.

### Rollback / Follow-up Risks
- Cards with hard-coded dark text or hard-coded white backgrounds that ignore `--SmartTheme*` can be paired with either `素白` or `暮夜` per card; visual contrast polish across edge-case cards awaits live desktop review.

### Results & Verification
- **Changed**:
  - `Web/src/Sandbox/themeTokens.ts` (new): Defined official SillyTavern `--SmartTheme*` CSS token sets for `parchment`, `nocturne`, and `vellum` stage surface themes.
  - `Web/src/Sandbox/types.ts`, `Web/src/Sandbox/host.ts`, `Web/src/UI/Theater/TheaterHtmlWidget.tsx`, `Web/src/UI/Theater/renderers/TheaterLightShadowWidget.tsx`: Propagated `stageTheme` in `SandboxSeedContext`, live-applied `--SmartTheme*` variables + `data-theme` + `color-scheme` + `catgod-oracle:theme` postMessage on mount & theme switches in both sandbox iframes and Shadow DOM static light-frontend widgets.
  - `Web/src/UI/Theater/renderers/TavernCompatRenderer.tsx`: Removed permanent bordered box & permanent title strip around inline widgets in favor of frameless inline embedding with a hover-revealed top-right translucent pill (`↻` / `⤢`); accounted for `dockedStatusIframeActive` in the concurrent iframe budget.
  - `Web/src/UI/Theater/TheaterFolio.css` & `Web/src/UI/Theater/TheaterWindow.tsx`: Added 3 per-card persisted stage themes (`羊皮纸` / `素白` / `暮夜`, `elaina_theater_card_stage_themes`) with a top-bar switcher, plus a collapsible 3rd-column right dockable HUD wing (`has-status-dock`, `翼栏`, `elaina_theater_status_dock_open`) with `原版/档案` switch, `↻` reload, and `⤢` wide modal while suppressing duplicate footer status strips.
  - `Web/scripts/check-theater-stage.mjs`: Added regression suite #14 covering SmartTheme variables, live host sync, hover-revealed frameless controls, 3 stage themes, and right HUD dock.
- **Verified**:
  - `npm --prefix Web run build` (`tsc` + all 14 gates + `vite build` 3.22s) — PASS.
  - `node Web/scripts/check-theater-stage.mjs` — PASS.
  - `node Web/scripts/check-theater-compat-runtime.mjs` (Playwright live sandbox isolation, lazy-load, `/proxy` routing, Proxy diagnostics & 20-turn reload) — PASS.
- **Real-run & Startup Sync Result**:
  - Debug: `Startup/elaina-tauri-debug.exe` (`57.0 MB`, SHA-256 `D7A1AF75DC939326AFE60BBEE25E2511FDE56DED811827BBA292BB3E63ADF9D6`, deployed via `deploy-debug.ps1 -NoRestart -SkipWeb` in 9s). Live visual feel across `parchment` / `vellum` / `nocturne` themes and docked HUD cards awaits user inspection; Release rebuild pending confirmation.
- **Problems Encountered**: None.
- **Commit**: Pending user review / workspace commit.

---




### Scope & Goals
Address all 6 verified audit findings from code review of Waves 1–3:
1. **P0 Pre-Send `CHAT_COMPLETION_PROMPT_READY` Hook + Real `replacePreset` / `replaceTavernRegexes` Persistence**:
   - Allow `prepare_turn_request` to run even when `preset.spreset` is `None` (whenever enabled `tavern_helper.scripts` exist).
   - Add `elaina_sandbox_prompt_ready_request` / `response` round-trip so `TheaterSessionScriptHost` invokes `CHAT_COMPLETION_PROMPT_READY` listeners to modify `request.messages` (`eventData.chat`) prior to `sendTurn`.
   - Implement `preset.update` and `regex.update` sandbox RPCs backed by `TheaterManager::bridge_update_preset` and `bridge_update_regexes` so `replacePreset` / `updatePresetWith` / `replaceTavernRegexes` / `updateTavernRegexesWith` persist to `catalog` and refresh frontend state.
2. **P0 Per-Script Closure Isolation in `TheaterSessionScriptHost`**:
   - Eliminate shared `window.__elainaActiveScriptId` / `__elainaActiveScriptName` race condition by creating per-script scoped `TavernHelper` wrappers (`__elainaCreateScopedScriptBridge(scriptId, scriptName)`) passed into each script's IIFE closure.
3. **P1 Frontend `ejsRuntime.ts` Real `getwi` + Distinct `lastUserMessage` / `lastCharMessage`**:
   - Hydrate `lorebookEntries` (`{ book, name, content }`) into `SandboxSeedContext` and `PresetRuntimeContext`, implement worldbook-filtered `getwi(bookName, entryName)` (with nested EJS eval) in `ejsRuntime.ts`, and compute distinct `lastUserMessage` vs `lastCharMessage`.
4. **P1 Inline Styled HTML Fidelity & WebFont `@import` Sandbox Routing**:
   - Preserve inline styled HTML (`<span style/class>`, `<mark>`, `<ruby>`, etc.) in `tavern_compat` via Shadow DOM without tag stripping or `adaptColorForParchment` recoloring; route static light HTML containing `@import` font rules into isolated `elaina-sandbox` iframes (where `/proxy` handles external fonts without violating main-origin `check-release-gate`).
5. **P1 Pure Preset Cache Protection (`helpers.rs`)**:
   - Gate `effective_story_summary` and `history_rag_enabled` behind `preset.builtin` so external SillyTavern presets never suffer host-injected dynamic summary/RAG prefix cache busts.
6. **P2 Accurate Thinking Auto-Dedup & True Zero-Chrome Canvas Stage**:
   - Check post-regex rendered blocks/widgets (not pre-regex raw output) to auto-deduplicate `✦ 思绪折页`.
   - Strip parchment border/shadow, `font-serif`, Roman `CAPUT`, and tilted quill composer in `tavern_compat` Canvas mode (introducing a clean flat modern composer bar and neutral stream cards while keeping Storybook mode unchanged).




---

## Theater Top-Bar Declutter, Dynamic Sidecar Sparks & Codex Streamlining (UI Polish Wave)

### Scope & Goals
Address three UX and capability polish points across Theater:
1. **Top-Bar Decluttering (`TheaterWindow.tsx`)**:
   - Consolidate view controls (`书卷视图 / 酒馆原版 / 自动`, `仅卡内前端 / 含预设皮肤`, `纸 / 白 / 墨` per-card stage themes, and `状态翼栏` dock toggle) into one clean, compact `视图 ▾` popover pill beside the model stamp so the Theater header never crowds on medium/narrow viewports, while keeping a visual theme swatch + active mode label visible at a glance.
2. **Dynamic Sidecar Continuation Sparks (`theater.rs`, `commandBus.ts`, `theaterApi.ts`, `TheaterWindow.tsx`)**:
   - Add Rust command `theater_generate_sparks(session_id, node_id?, style_hint?)` that builds a compact (~2k-token) prompt from card/persona summary + current scene + last 2–3 turns prose + optional direction hint (`综合` / `情感拉近` / `推进剧情` / `试探拉扯` / `意外转折`), prefers `session.compaction.summary_provider / summary_model` (cheap fast sidecar like `deepseek-flash`) with fallback to active model, forces non-thinking fast output (`max_tokens: 480`), parses 3–4 plot-grounded continuation sparks, persists them onto the target node's `stage_turn.suggested_actions`, and never touches main Prompt Cache.
   - Upgrade the bottom `✦ 续写灵感` popover in `TheaterWindow.tsx`: always accessible on the active page, top row of 5 direction chips + `↻ 生成/换一批` button showing which model generated them, clicking a spark body fills the composer for editing (`填入微调`), plus dedicated `扩写` (feeds directly into `theaterApi.impersonate`!) and `直发 ↵` actions.
   - Enhance `导戏` Quick Prompt chips with clearer action tooltips and instant apply feedback.
3. **Codex Visual Hierarchy & Quick Search (`TheaterCodexView.tsx`)**:
   - Add a calm 1-line contextual guide strip below the Codex navigation bar explaining each section's responsibility and key action, plus instant sidebar search filtering for Presets & Worldbooks so large libraries (40+ cards / multi-book worldbooks) are scannable without scrolling.

### Affected Surfaces
- `elaina-rs/crates/core/src/runtime/theater.rs`
- `elaina-rs/Web/src/Service/commandBus.ts`
- `elaina-rs/Web/src/Service/theaterApi.ts`
- `elaina-rs/Web/src/UI/Theater/TheaterWindow.tsx`
- `elaina-rs/Web/src/UI/Theater/TheaterCodexView.tsx`
- `elaina-rs/Web/scripts/check-theater-stage.mjs`

### Path/OS Compatibility Check
- Pure cross-platform Rust LLM client + React UI; no OS-specific APIs or hard-coded paths.

### Verification Plan
- `cargo test --manifest-path E:\Elaina\elaina-rs\Cargo.toml -p elaina-core --lib "runtime::theater"`
- `npm --prefix E:\Elaina\elaina-rs\Web run build` (`tsc` + all 14 gates + `vite build`)
- `node E:\Elaina\elaina-rs\Web\scripts\check-theater-stage.mjs`
- `node E:\Elaina\elaina-rs\Web\scripts\check-theater-compat-runtime.mjs`
- Rebuild & sync `Startup/elaina-tauri-debug.exe` via `deploy-debug.ps1 -NoRestart -SkipWeb`.

### Rollback / Follow-up Risks
- Live sidecar spark generation quality and latency depend on the configured summary/active model; static parser unit tests verify JSON/bullet extraction deterministically.

### Verification Results (2026-12-23)
- **Automated Checks**:
  - `cargo test --manifest-path E:\Elaina\elaina-rs\Cargo.toml -p elaina-core --lib "runtime::theater"`: **PASS** (including `parse_generated_sparks_list_handles_fenced_json_and_bullet_fallback`).
  - `npm --prefix E:\Elaina\elaina-rs\Web run build`: **PASS** (`tsc`, all 14 frontend regression gates, and `vite build` in 2.75s).
  - `node E:\Elaina\elaina-rs\Web\scripts\check-theater-stage.mjs`: **PASS** (15/15 suites including UI Polish Wave assertions).
  - `node E:\Elaina\elaina-rs\Web\scripts\check-theater-compat-runtime.mjs`: **PASS** (Playwright sandbox isolation + 20-turn reload + local vendor gzip `141.6 KB / 700 KB`).
- **Real-run & Startup Sync Result**:
  - Debug: `Startup/elaina-tauri-debug.exe` (`57.1 MB`, SHA-256 `45B768E3BAAB9D7CAF15F1C5E334DFAE06D42DADB73714B213E35396A79D1439`, deployed via `deploy-debug.ps1 -NoRestart -SkipWeb` in 24s).
  - Live interactive inspection of the consolidated `视图 ▾` popover, live LLM sidecar spark latency/quality, and Codex sidebar filtering awaits user testing in the running app; Release rebuild (`elaina-tauri.exe`) pending user confirmation.
- **Problems Encountered**: None.
- **Commit**: Pending user review / workspace commit.

---




### Scope & Goals
Address all 6 verified audit findings from code review of Waves 1–3:
1. **P0 Pre-Send `CHAT_COMPLETION_PROMPT_READY` Hook + Real `replacePreset` / `replaceTavernRegexes` Persistence**:
   - Allow `prepare_turn_request` to run even when `preset.spreset` is `None` (whenever enabled `tavern_helper.scripts` exist).
   - Add `elaina_sandbox_prompt_ready_request` / `response` round-trip so `TheaterSessionScriptHost` invokes `CHAT_COMPLETION_PROMPT_READY` listeners to modify `request.messages` (`eventData.chat`) prior to `sendTurn`.
   - Implement `preset.update` and `regex.update` sandbox RPCs backed by `TheaterManager::bridge_update_preset` and `bridge_update_regexes` so `replacePreset` / `updatePresetWith` / `replaceTavernRegexes` / `updateTavernRegexesWith` persist to `catalog` and refresh frontend state.
2. **P0 Per-Script Closure Isolation in `TheaterSessionScriptHost`**:
   - Eliminate shared `window.__elainaActiveScriptId` / `__elainaActiveScriptName` race condition by creating per-script scoped `TavernHelper` wrappers (`__elainaCreateScopedScriptBridge(scriptId, scriptName)`) passed into each script's IIFE closure.
3. **P1 Frontend `ejsRuntime.ts` Real `getwi` + Distinct `lastUserMessage` / `lastCharMessage`**:
   - Hydrate `lorebookEntries` (`{ book, name, content }`) into `SandboxSeedContext` and `PresetRuntimeContext`, implement worldbook-filtered `getwi(bookName, entryName)` (with nested EJS eval) in `ejsRuntime.ts`, and compute distinct `lastUserMessage` vs `lastCharMessage`.
4. **P1 Inline Styled HTML Fidelity & WebFont `@import` Sandbox Routing**:
   - Preserve inline styled HTML (`<span style/class>`, `<mark>`, `<ruby>`, etc.) in `tavern_compat` via Shadow DOM without tag stripping or `adaptColorForParchment` recoloring; route static light HTML containing `@import` font rules into isolated `elaina-sandbox` iframes (where `/proxy` handles external fonts without violating main-origin `check-release-gate`).
5. **P1 Pure Preset Cache Protection (`helpers.rs`)**:
   - Gate `effective_story_summary` and `history_rag_enabled` behind `preset.builtin` so external SillyTavern presets never suffer host-injected dynamic summary/RAG prefix cache busts.
6. **P2 Accurate Thinking Auto-Dedup & True Zero-Chrome Canvas Stage**:
   - Check post-regex rendered blocks/widgets (not pre-regex raw output) to auto-deduplicate `✦ 思绪折页`.
   - Strip parchment border/shadow, `font-serif`, Roman `CAPUT`, and tilted quill composer in `tavern_compat` Canvas mode (introducing a clean flat modern composer bar and neutral stream cards while keeping Storybook mode unchanged).




---

## Semantic Entity Glossing & Optional External-Preset Typography Guide (Entity Highlighting Wave)

### Scope & Goals
Make in-text items, spells, locations, and proper nouns reliably highlighted — not just character dialogue — across both built-in and imported external presets (e.g., `Meowssiah-2.1.9-3`):
1. **Zero-Token Entity Highlighting & Tinted Glosses (`theaterRichText.ts`, `TheaterStyledRun.tsx`, `TheaterWindow.tsx`, `TheaterCodexView.tsx`)**:
   - Extend `TheaterWorldbookGlossTerm` and `TheaterTextRun.worldbookGloss` with an optional semantic `category?: "worldbook" | "item" | "location" | "character"`.
   - Extract active session entities from **Memory Tables (`activeSession.memoryTables`)** (item/equipment/skill/location/character rows) and **MVU `statData` (`activeNodeStatData`)** (item/inventory/equipment/skill/location entries) and merge them alongside Worldbook `keys` into `activeWorldbookGlossTerms` (with clean deduplication, raised cap from `80 -> 200`, and filtering of generic stop-terms).
   - Upgrade `TheaterStyledRun.tsx` so matched worldbook & entity glosses visually **tint narration/action ink** with category-harmonized color (`item` -> `roles.term.color`, `location` -> `roles.location.color`, `worldbook`/`character` -> `worldbookGlossColor`) + subtle medium weight + dotted underline + rich hover tooltip showing source & category badge, while keeping spoken `dialogue` ink cohesive (dotted underline + hover tooltip without breaking quote color).
2. **Optional Global Typography Punctuation Guide Injection (`theater.rs`, `prompt_assembler.rs`, `commandBus.ts`, `theaterApi.ts`, `theaterTypography.ts`, `TheaterCodexView.tsx`)**:
   - Add `inject_typography_guide: bool` (default `false`) persisted on `TheaterCatalog` (`catalog_meta.json`), exposed via `theater_state` (`injectTypographyGuide`), and toggled via `theater_set_typography_guide`.
   - When enabled, `assemble_theater_prompt` appends a compact static system block (`文稿语义标点约定`, placed in the static `pre_history` prefix so Prompt Cache stays stable across turns) instructing the model to wrap key items/magic/proper nouns in `『...』` and scene/location headings in `【...】` — automatically skipped if the active preset already contains a `typography_guide` block or explicit `『` instruction.
   - Surface the toggle inside 「墨韵排版」 in `TheaterCodexView.tsx` (synced with `TheaterTypographyConfig` + persisted via `theaterApi.setTypographyGuide`) with a clear Prompt Cache note.

### Affected Surfaces
- `elaina-rs/crates/core/src/service/performance/prompt_assembler.rs`
- `elaina-rs/crates/core/src/runtime/theater.rs`
- `elaina-rs/Web/src/Service/commandBus.ts`
- `elaina-rs/Web/src/Service/theaterApi.ts`
- `elaina-rs/Web/src/UI/Theater/theaterRichText.ts`
- `elaina-rs/Web/src/UI/Theater/theaterTypography.ts`
- `elaina-rs/Web/src/UI/Theater/TheaterStyledRun.tsx`
- `elaina-rs/Web/src/UI/Theater/TheaterWindow.tsx`
- `elaina-rs/Web/src/UI/Theater/TheaterCodexView.tsx`
- `elaina-rs/Web/scripts/check-theater-stage.mjs`

### Path/OS Compatibility Check
- Cross-platform Rust state + React/TS text parsing; no OS-specific logic.

### Verification Plan
- `cargo test --manifest-path E:\Elaina\elaina-rs\Cargo.toml -p elaina-core --lib "runtime::theater|prompt_assembler"`
- `npm --prefix E:\Elaina\elaina-rs\Web run build`
- `node E:\Elaina\elaina-rs\Web\scripts\check-theater-stage.mjs`
- Sync `Startup/elaina-tauri-debug.exe` via `deploy-debug.ps1 -NoRestart -SkipWeb`.

### Rollback / Follow-up Risks
- Enabling `injectTypographyGuide` alters the static prompt prefix for external presets once (subsequent turns remain cache-stable); defaulted to `false` so existing sessions are unaffected until opted in.

### Verification Results (2026-12-23)
- **Automated Checks**:
  - `cargo test --manifest-path E:\Elaina\elaina-rs\Cargo.toml -p elaina-core --lib prompt_assembler`: **PASS** (including `injects_optional_typography_guide_into_external_preset_only_when_enabled`).
  - `cargo test --manifest-path E:\Elaina\elaina-rs\Cargo.toml -p elaina-core --lib runtime::theater`: **PASS** (22/22 tests passed).
  - `npm --prefix E:\Elaina\elaina-rs\Web run build`: **PASS** (`tsc` + all 14 frontend gates + `vite build` 2.86s).
  - `node E:\Elaina\elaina-rs\Web\scripts\check-theater-stage.mjs`: **PASS** (16/16 suites including Memory Tables / MVU `statData` entity extraction, category-tinted `TheaterStyledRun`, and `injectTypographyGuide` plumbing).
- **Real-run & Startup Sync Result**:
  - Debug: `Startup/elaina-tauri-debug.exe` (`57.1 MB`, SHA-256 `215B6638217634376DE66A6BA13EA52FE21E609D61752CBEBAE03E25DCC23220`, deployed via `deploy-debug.ps1 -NoRestart -SkipWeb` in 23s).
  - Live visual inspection of entity tinting on active cards and model adherence when `injectTypographyGuide` is toggled on with external presets awaits user testing; Release rebuild pending confirmation.
- **Problems Encountered**: Fixed minor unused variable / test literal field mismatch in `theater.rs` and `setNotice` reference in `TheaterCodexView.tsx` before final passing run.
- **Commit**: Pending user review / workspace commit.

---




### Scope & Goals
Address all 6 verified audit findings from code review of Waves 1–3:
1. **P0 Pre-Send `CHAT_COMPLETION_PROMPT_READY` Hook + Real `replacePreset` / `replaceTavernRegexes` Persistence**:
   - Allow `prepare_turn_request` to run even when `preset.spreset` is `None` (whenever enabled `tavern_helper.scripts` exist).
   - Add `elaina_sandbox_prompt_ready_request` / `response` round-trip so `TheaterSessionScriptHost` invokes `CHAT_COMPLETION_PROMPT_READY` listeners to modify `request.messages` (`eventData.chat`) prior to `sendTurn`.
   - Implement `preset.update` and `regex.update` sandbox RPCs backed by `TheaterManager::bridge_update_preset` and `bridge_update_regexes` so `replacePreset` / `updatePresetWith` / `replaceTavernRegexes` / `updateTavernRegexesWith` persist to `catalog` and refresh frontend state.
2. **P0 Per-Script Closure Isolation in `TheaterSessionScriptHost`**:
   - Eliminate shared `window.__elainaActiveScriptId` / `__elainaActiveScriptName` race condition by creating per-script scoped `TavernHelper` wrappers (`__elainaCreateScopedScriptBridge(scriptId, scriptName)`) passed into each script's IIFE closure.
3. **P1 Frontend `ejsRuntime.ts` Real `getwi` + Distinct `lastUserMessage` / `lastCharMessage`**:
   - Hydrate `lorebookEntries` (`{ book, name, content }`) into `SandboxSeedContext` and `PresetRuntimeContext`, implement worldbook-filtered `getwi(bookName, entryName)` (with nested EJS eval) in `ejsRuntime.ts`, and compute distinct `lastUserMessage` vs `lastCharMessage`.
4. **P1 Inline Styled HTML Fidelity & WebFont `@import` Sandbox Routing**:
   - Preserve inline styled HTML (`<span style/class>`, `<mark>`, `<ruby>`, etc.) in `tavern_compat` via Shadow DOM without tag stripping or `adaptColorForParchment` recoloring; route static light HTML containing `@import` font rules into isolated `elaina-sandbox` iframes (where `/proxy` handles external fonts without violating main-origin `check-release-gate`).
5. **P1 Pure Preset Cache Protection (`helpers.rs`)**:
   - Gate `effective_story_summary` and `history_rag_enabled` behind `preset.builtin` so external SillyTavern presets never suffer host-injected dynamic summary/RAG prefix cache busts.
6. **P2 Accurate Thinking Auto-Dedup & True Zero-Chrome Canvas Stage**:
   - Check post-regex rendered blocks/widgets (not pre-regex raw output) to auto-deduplicate `✦ 思绪折页`.
   - Strip parchment border/shadow, `font-serif`, Roman `CAPUT`, and tilted quill composer in `tavern_compat` Canvas mode (introducing a clean flat modern composer bar and neutral stream cards while keeping Storybook mode unchanged).



---

## High-Detail 6-Sheet World & Status Ledger + Cache-Safe @D1 Injection + Right Wing Dock (Memory Ledger 2.0 Wave)

### Scope & Goals
Upgrade the universal structured Memory Ledger (`memoryTables`) into a first-class, detail-preserving Scene / Map / Character Status / Inventory / Quests / Events tracking system:
1. **Rich Detail-Preserving 6-Sheet Schema & Non-Destructive `patch` Op (`memory_table.rs`, `theater.rs`)**:
   - Upgrade `default_theater_memory_tables()` to 6 detailed sheets:
     1. `时空与场景` (`tbl_scene`): `时间 | 地点与空间 | 氛围/感官细节 | 在场人物与站位 | 当前局势与目标`
     2. `地图与区域` (`tbl_map`): `区域/地点名 | 所属/方位 | 连通路径 | 环境特征与设施 | 探索状态与隐藏线索`
     3. `人物与实时状态` (`tbl_characters`): `角色 | 外貌/衣装细节 | 身心状态与位置 | 对玩家态度/数值 | 掌握情报与未兑现承诺`
     4. `背包与物品` (`tbl_items`): `物品名称 | 持有者/存放处 | 数量与外观细节 | 状态/耐久 | 效果/来源与线索`
     5. `任务与约定` (`tbl_quests`): `事项/约定 | 相关人物 | 触发条件/期限 | 当前进度 | 潜在代价或奖励`
     6. `重要事件与伏笔` (`tbl_events`): `时间/阶段 | 地点 | 关键经过与细节 | 已知后果与未解伏笔`
   - Add `upgrade_memory_tables_to_six_sheet_template(existing)` for non-destructive migration of existing 4-sheet sessions (preserves every row while expanding detail columns and appending `地图与区域` & `任务与约定`).
   - Add `"op": "patch"` (column-keyed partial cell update) and detail-preserving `"op": "update"` (empty / `"不变"` / `"无变化"` cells retain existing recorded details instead of erasing them!).
   - Upgrade `build_memory_table_backfill_messages` & `build_memory_table_update_protocol` to enforce strict micro-detail retention (outfits/accessories, physical state/marks, exact item holder/storage, map exits/connections, knowledge asymmetry, promises) and pass low-temperature (`0.25`) + ample output cap (`max_tokens: 2048`) + wider context excerpt (`10k` post-turn / `24k` manual) to the sidecar model.
2. **Prompt-Cache-Safe Low-Depth `@D1` Injection (`prompt_assembler.rs`)**:
   - Move `# 结构化记忆表册（当前剧情事实）` out of `pre_history` and into `depth_injections` at `depth: 1`, `order: 88` (right after all historical turns `1..N-1` and right before current user input `N`) so background sidecar table updates NEVER invalidate the cached prefix of historical turns while maximizing model recency attention.
3. **First-Class Right Status Wing Dock (`TheaterMemoryLedgerPanel.tsx`, `TheaterWindow.tsx`)**:
   - Export compact, card-based `TheaterMemoryDockView` tailored for the Right Status Wing (sheet pills, spatial map neighbor chips for `地图与区域`, outfit/state/intel sections for `人物与实时状态`, holder/status badges for `背包与物品`, inline cell editing, quick `+` add, `✦ AI梳理`, and 1-click jump to full spreadsheet editor).
   - Wire `dockMode` (`"ledger" | "grimoire" | "card_html"`) into the Right Status Wing in `TheaterWindow.tsx` so users can pin the 6-sheet World Ledger beside the prose permanently and switch cleanly alongside MVU / Card HTML panels.

### Affected Surfaces
- `elaina-rs/crates/core/src/service/performance/memory_table.rs`
- `elaina-rs/crates/core/src/service/performance/prompt_assembler.rs`
- `elaina-rs/crates/core/src/service/performance/mod.rs`
- `elaina-rs/crates/core/src/runtime/theater.rs`
- `elaina-rs/Web/src/Service/commandBus.ts`
- `elaina-rs/Web/src/Service/theaterApi.ts`
- `elaina-rs/Web/src/UI/Theater/TheaterMemoryLedgerPanel.tsx`
- `elaina-rs/Web/src/UI/Theater/TheaterWindow.tsx`
- `elaina-rs/Web/scripts/check-theater-stage.mjs`

### Path/OS Compatibility Check
- Cross-platform Rust JSON/Markdown table engine & React UI; no OS-specific assumptions.

### Verification Plan
- `cargo test --manifest-path E:\Elaina\elaina-rs\Cargo.toml -p elaina-core --lib memory_table`
- `cargo test --manifest-path E:\Elaina\elaina-rs\Cargo.toml -p elaina-core --lib prompt_assembler`
- `cargo test --manifest-path E:\Elaina\elaina-rs\Cargo.toml -p elaina-core --lib runtime::theater`
- `npm --prefix E:\Elaina\elaina-rs\Web run build`
- `node E:\Elaina\elaina-rs\Web\scripts\check-theater-stage.mjs`
- Deploy updated Debug binary to `Startup/elaina-tauri-debug.exe`.

### Rollback / Follow-up Risks
- Sidecar detail fidelity depends on the selected summary model (`deepseek-flash` or primary model); non-destructive `patch` & detail-preserving `update` protect previously captured details against accidental omissions.

### Verification Results (2026-12-23)
- **Automated Checks**:
  - `cargo test --manifest-path E:\Elaina\elaina-rs\Cargo.toml -p elaina-core --lib memory_table`: **PASS** (including 6-sheet `patch` detail preservation and legacy 4-sheet non-destructive upgrade tests).
  - `cargo test --manifest-path E:\Elaina\elaina-rs\Cargo.toml -p elaina-core --lib prompt_assembler`: **PASS** (including `injects_memory_tables_at_low_depth_d1_to_preserve_history_cache_prefix`).
  - `cargo test --manifest-path E:\Elaina\elaina-rs\Cargo.toml -p elaina-core --lib runtime::theater`: **PASS** (22/22 tests passed).
  - `npm --prefix E:\Elaina\elaina-rs\Web run build`: **PASS** (`tsc` + 14 frontend gates + `vite build` 3.32s).
  - `node E:\Elaina\elaina-rs\Web\scripts\check-theater-stage.mjs`: **PASS** (17/17 suites including `TheaterMemoryDockView` & `upgrade_template` wiring).
- **Real-run & Startup Sync Result**:
  - Debug: `Startup/elaina-tauri-debug.exe` (`57.1 MB`, SHA-256 `7CECF2ED7FAED663C4526C5D0E03859695CA33B45348BEB045A43CB090D3358A`, deployed via `deploy-debug.ps1 -NoRestart -SkipWeb` in 18s).
  - Live visual check of the 6-sheet Right Status Wing dock, map exit chips, and sidecar detail extraction quality on long multi-turn sessions awaits user testing; Release rebuild pending confirmation.
- **Problems Encountered**: Fixed `SamplingParams` path/Option type in `theater.rs` and duplicate `needsSixSheetUpgrade` in `TheaterMemoryLedgerPanel.tsx` before final passing run.
- **Commit**: Pending user review / workspace commit.

---




### Scope & Goals
Address all 6 verified audit findings from code review of Waves 1–3:
1. **P0 Pre-Send `CHAT_COMPLETION_PROMPT_READY` Hook + Real `replacePreset` / `replaceTavernRegexes` Persistence**:
   - Allow `prepare_turn_request` to run even when `preset.spreset` is `None` (whenever enabled `tavern_helper.scripts` exist).
   - Add `elaina_sandbox_prompt_ready_request` / `response` round-trip so `TheaterSessionScriptHost` invokes `CHAT_COMPLETION_PROMPT_READY` listeners to modify `request.messages` (`eventData.chat`) prior to `sendTurn`.
   - Implement `preset.update` and `regex.update` sandbox RPCs backed by `TheaterManager::bridge_update_preset` and `bridge_update_regexes` so `replacePreset` / `updatePresetWith` / `replaceTavernRegexes` / `updateTavernRegexesWith` persist to `catalog` and refresh frontend state.
2. **P0 Per-Script Closure Isolation in `TheaterSessionScriptHost`**:
   - Eliminate shared `window.__elainaActiveScriptId` / `__elainaActiveScriptName` race condition by creating per-script scoped `TavernHelper` wrappers (`__elainaCreateScopedScriptBridge(scriptId, scriptName)`) passed into each script's IIFE closure.
3. **P1 Frontend `ejsRuntime.ts` Real `getwi` + Distinct `lastUserMessage` / `lastCharMessage`**:
   - Hydrate `lorebookEntries` (`{ book, name, content }`) into `SandboxSeedContext` and `PresetRuntimeContext`, implement worldbook-filtered `getwi(bookName, entryName)` (with nested EJS eval) in `ejsRuntime.ts`, and compute distinct `lastUserMessage` vs `lastCharMessage`.
4. **P1 Inline Styled HTML Fidelity & WebFont `@import` Sandbox Routing**:
   - Preserve inline styled HTML (`<span style/class>`, `<mark>`, `<ruby>`, etc.) in `tavern_compat` via Shadow DOM without tag stripping or `adaptColorForParchment` recoloring; route static light HTML containing `@import` font rules into isolated `elaina-sandbox` iframes (where `/proxy` handles external fonts without violating main-origin `check-release-gate`).
5. **P1 Pure Preset Cache Protection (`helpers.rs`)**:
   - Gate `effective_story_summary` and `history_rag_enabled` behind `preset.builtin` so external SillyTavern presets never suffer host-injected dynamic summary/RAG prefix cache busts.
6. **P2 Accurate Thinking Auto-Dedup & True Zero-Chrome Canvas Stage**:
   - Check post-regex rendered blocks/widgets (not pre-regex raw output) to auto-deduplicate `✦ 思绪折页`.
   - Strip parchment border/shadow, `font-serif`, Roman `CAPUT`, and tilted quill composer in `tavern_compat` Canvas mode (introducing a clean flat modern composer bar and neutral stream cards while keeping Storybook mode unchanged).



---

## Realistic Acoustic Foley & Extensible Sound-Pack Architecture (Tactile Audio Wave)

### Scope & Goals
Replace harsh white-noise typing static and synthetic pitch-slide oscillator clicks in `theaterFoley.ts` with a realistic, restrained physical acoustic engine and a forward-compatible Sound Pack registry:
1. **Extensible Cue-Based Sound-Pack Architecture (`theaterFoley.ts`)**:
   - Define typed `TheaterFoleyCueId` (`"click_soft" | "click_primary" | "page_forward" | "page_back" | "seal" | "drawer" | "quill_touch" | "quill_scratch"`), `TheaterFoleyProfileId` (`"study" | "minimal" | "silent"` or custom registered pack ID), and `TheaterFoleyPack` supporting real decoded `AudioBuffer` samples (`.wav`/`.ogg`/`.mp3` via `loadSamplePackFromUrls` / `setCustomCueSample`) with graceful fallback to physical synthesis.
   - Route all playback through a shared warm master bus (`GainNode` master volume + gentle low-shelf warmth + 5.2 kHz soft lowpass anti-harshness rolloff + subtle limiter/soft ceiling) and lazy `AudioContext` creation (zero audio resource usage when muted).
2. **Realistic Physical Acoustic Synthesis (Zero Plastic Beeps, Zero Typing Static)**:
   - Replace raw white noise with **Paul Kellet Pink Noise** (`-3 dB/oct`) & **Brown Noise** (`-6 dB/oct`).
   - **Click (`click_soft` / `click_primary`)**: 8–14ms damped walnut/brass physical impulse (short pink-noise transient + 2 inharmonic modal body resonances, zero pitch-sliding sine/triangle beep).
   - **Page Turn (`page_forward` / `page_back`)**: 3-phase cotton-rag sheet articulation (soft edge catch → warm low-mid air arc → muted page-settle pat), no piercing treble hiss.
   - **Wax Seal / Send (`seal`)**: Grounded mahogany desk stamp thud (dual damped wood resonances + subtle parchment compression), removing the electronic C5-G5 triangle chime.
   - **Drawer (`drawer`)**: Soft linen-bound cover slide in warm low-mid brown noise.
   - **Typing (`quill_scratch`)**: Silenced by default in both `study` and `minimal` profiles (eliminates annoying continuous typing static).
3. **User Controls & Persistence (`theaterTypography.ts`, `TheaterWindow.tsx`, `TheaterCodexView.tsx`)**:
   - Persist `foleyProfile` (`"study" | "minimal" | "silent"`, default `"study"`) and `foleyVolume` (`0.0..1.0`, default `0.65`) in `TheaterTypographyConfig` (`localStorage`), synced automatically to `theaterFoley`.
   - Expose quick `交互音效` profile selector + volume slider right inside the top-bar `视图 ▾` popover AND full preview (`试听轻点` / `试听翻页` / `试听落印`) + custom `.wav/.ogg/.mp3` cue upload slot in 「墨韵排版」.

### Affected Surfaces
- `elaina-rs/Web/src/UI/Theater/theaterFoley.ts`
- `elaina-rs/Web/src/UI/Theater/theaterTypography.ts`
- `elaina-rs/Web/src/UI/Theater/TheaterWindow.tsx`
- `elaina-rs/Web/src/UI/Theater/TheaterCodexView.tsx`
- `elaina-rs/Web/scripts/check-theater-stage.mjs`

### Path/OS Compatibility Check
- Pure Web Audio API + standard `AudioBuffer` decoding; cross-platform across Windows/Linux/macOS WebViews.

### Verification Plan
- `npm --prefix E:\Elaina\elaina-rs\Web run build` (`tsc` + 14 gates + `vite build`)
- `node E:\Elaina\elaina-rs\Web\scripts\check-theater-stage.mjs`
- Sync updated Debug binary (`Startup/elaina-tauri-debug.exe`) and optionally build Release (`Startup/elaina-tauri.exe`) if requested.

### Rollback / Follow-up Risks
- Perceived acoustic realism is inherently subjective and requires live audible testing on the user's speakers/headphones; the `minimal` and `silent` profiles plus custom sample-pack loader ensure immediate fallback and easy future real-recording upgrades.

### Verification Results (2026-12-23)
- **Automated Checks**:
  - `npm --prefix E:\Elaina\elaina-rs\Web run build`: **PASS** (`tsc`, all 14 gates, `vite build` 3.22s).
  - `node E:\Elaina\elaina-rs\Web\scripts\check-theater-stage.mjs`: **PASS** (19/19 suites including Pink/Brown modal engine, zero-oscillator check, `registerPack`/`loadSamplePackFromUrls`, and UI controls).
  - `node E:\Elaina\elaina-rs\Web\scripts\check-theater-compat-runtime.mjs`: **PASS** (Playwright sandbox + 20-turn reload + local vendor gzip `141.6 KB / 700 KB`).
- **Real-run & Startup Sync Result**:
  - Debug: `Startup/elaina-tauri-debug.exe` (`57.5 MB`, SHA-256 `A7A70609DA43E9414FA52946B7468045509AAE28A484F63E785E26A8313F212E`, deployed via `deploy-debug.ps1 -NoRestart -SkipWeb` in 8s).
  - Audible realism on user speakers/headphones and custom `.wav/.ogg/.mp3` sample playback await interactive user testing; Release build (`Startup/elaina-tauri.exe`) pending confirmation.
- **Problems Encountered**: None.
- **Commit**: Pending user review / workspace commit.

---




### Scope & Goals
Address all 6 verified audit findings from code review of Waves 1–3:
1. **P0 Pre-Send `CHAT_COMPLETION_PROMPT_READY` Hook + Real `replacePreset` / `replaceTavernRegexes` Persistence**:
   - Allow `prepare_turn_request` to run even when `preset.spreset` is `None` (whenever enabled `tavern_helper.scripts` exist).
   - Add `elaina_sandbox_prompt_ready_request` / `response` round-trip so `TheaterSessionScriptHost` invokes `CHAT_COMPLETION_PROMPT_READY` listeners to modify `request.messages` (`eventData.chat`) prior to `sendTurn`.
   - Implement `preset.update` and `regex.update` sandbox RPCs backed by `TheaterManager::bridge_update_preset` and `bridge_update_regexes` so `replacePreset` / `updatePresetWith` / `replaceTavernRegexes` / `updateTavernRegexesWith` persist to `catalog` and refresh frontend state.
2. **P0 Per-Script Closure Isolation in `TheaterSessionScriptHost`**:
   - Eliminate shared `window.__elainaActiveScriptId` / `__elainaActiveScriptName` race condition by creating per-script scoped `TavernHelper` wrappers (`__elainaCreateScopedScriptBridge(scriptId, scriptName)`) passed into each script's IIFE closure.
3. **P1 Frontend `ejsRuntime.ts` Real `getwi` + Distinct `lastUserMessage` / `lastCharMessage`**:
   - Hydrate `lorebookEntries` (`{ book, name, content }`) into `SandboxSeedContext` and `PresetRuntimeContext`, implement worldbook-filtered `getwi(bookName, entryName)` (with nested EJS eval) in `ejsRuntime.ts`, and compute distinct `lastUserMessage` vs `lastCharMessage`.
4. **P1 Inline Styled HTML Fidelity & WebFont `@import` Sandbox Routing**:
   - Preserve inline styled HTML (`<span style/class>`, `<mark>`, `<ruby>`, etc.) in `tavern_compat` via Shadow DOM without tag stripping or `adaptColorForParchment` recoloring; route static light HTML containing `@import` font rules into isolated `elaina-sandbox` iframes (where `/proxy` handles external fonts without violating main-origin `check-release-gate`).
5. **P1 Pure Preset Cache Protection (`helpers.rs`)**:
   - Gate `effective_story_summary` and `history_rag_enabled` behind `preset.builtin` so external SillyTavern presets never suffer host-injected dynamic summary/RAG prefix cache busts.
6. **P2 Accurate Thinking Auto-Dedup & True Zero-Chrome Canvas Stage**:
   - Check post-regex rendered blocks/widgets (not pre-regex raw output) to auto-deduplicate `✦ 思绪折页`.
   - Strip parchment border/shadow, `font-serif`, Roman `CAPUT`, and tilted quill composer in `tavern_compat` Canvas mode (introducing a clean flat modern composer bar and neutral stream cards while keeping Storybook mode unchanged).




---

## Theater Monolith Modularization & Full Release Sync Wave

### Scope & Goals
Break up the two largest monolith files in the workspace without changing any external API or user behavior, cutting first-load Theater JS size, isolating overlay re-renders, and improving Rust incremental build maintainability, then build and sync both Debug and Release Startup binaries:
1. **Frontend `TheaterWindow.tsx` Modularization (`Web/src/UI/Theater/overlays/`)**:
   - Extract 4 heavy, low-frequency overlay drawers/modals out of `TheaterWindow.tsx` into dedicated lazy-loaded (`React.lazy`) components:
     - `overlays/TheaterCatalogDrawer.tsx` (left cards/sessions bookcase & voice binding drawer)
     - `overlays/TheaterNotesDrawer.tsx` (right chronicles archive / memory ledger / persona & author-note drawer)
     - `overlays/TheaterCgStudioModal.tsx` (illustration studio modal)
     - `overlays/TheaterWideStatusModal.tsx` (wide status dossier modal + CG fullscreen lightbox)
2. **Backend `crates/core/src/runtime/theater.rs` → `crates/core/src/runtime/theater/` Package Split**:
   - Replace the 11,100-line `theater.rs` monolith with clean, zero-breaking-change Rust submodules under `crates/core/src/runtime/theater/`:
     - `mod.rs` (Catalog storage, `TheaterManager` core & CRUD)
     - `models.rs` (`TheaterSession`, `TheaterTurn`, `TheaterStoryNode`, `TheaterCatalog`, tree/chronicle methods)
     - `turn_engine.rs` (prompt assembly, streaming `send_turn` / `regenerate` / `continue` / `prepare` / `finalize`)
     - `memory_ops.rs` (Memory Tables, background maintenance, chronicles archive/consolidate, `impersonate`, `generate_sparks`, CG generation)
     - `workshop_ops.rs` (Card Workshop save/duplicate/export/copilot/cover/workspace sync)
     - `dispatch.rs` (`AppCore` `"theater_*"` protocol command dispatcher)
     - `tests.rs` (unit tests)
3. **Full Verification & Dual Startup Sync (Debug + Release)**:
   - Run full Rust core tests, Web build + 14 gates, `check-theater-stage.mjs`, and `check-theater-compat-runtime.mjs`.
   - Deploy both `Startup/elaina-tauri-debug.exe` and `Startup/elaina-tauri.exe` (Release, bundling all of today's Theater, Memory Ledger 2.0, Card Workshop, and Acoustic Foley upgrades).

### Affected Surfaces
- `elaina-rs/Web/src/UI/Theater/TheaterWindow.tsx` (`9,493` → `7,841` lines; main chunk `291.36 kB` / `91.90 kB` gzip)
- `elaina-rs/Web/src/UI/Theater/overlays/{TheaterCatalogDrawer,TheaterNotesDrawer,TheaterCgStudioModal,TheaterWideStatusModal}.tsx` (`740` / `710` / `368` / `233` lines; 4 lazy Vite chunks)
- `elaina-rs/crates/core/src/runtime/theater/{mod,models,helpers,turn_engine,memory_ops,workshop_ops,dispatch,tests}.rs` (`1,954` / `1,054` / `1,150` / `2,693` / `1,700` / `343` / `1,578` / `1,219` lines, replacing monolithic `11,643`-line `theater.rs`)
- `Startup/elaina-tauri-debug.exe` & `Startup/elaina-tauri.exe`

### Path/OS Compatibility Check
- Pure structural refactoring; no OS-specific logic or paths introduced.

### Verification Plan
- `cargo test --manifest-path E:\Elaina\elaina-rs\Cargo.toml -p elaina-core --lib theater` (plus `card_workshop`, `memory_table`, `prompt_assembler`)
- `npm --prefix E:\Elaina\elaina-rs\Web run build`
- `node E:\Elaina\elaina-rs\Web\scripts\check-theater-stage.mjs`
- `node E:\Elaina\elaina-rs\Web\scripts\check-theater-compat-runtime.mjs`
- Sync Debug (`deploy-debug.ps1 -NoRestart -SkipWeb`) and Release (`cargo build --release -p elaina-tauri` + atomic sync to `Startup/elaina-tauri.exe`).

### Rollback / Follow-up Risks
- Pure mechanical extraction verified by full Rust test suite and all Theater frontend/Playwright suites; live interactive smoke on the newly synced Release binary remains for user sign-off. Previous Release binary preserved at `Startup/elaina-tauri.previous.exe`.

### Result Record
- **Verification Results**:
  - `cargo test -p elaina-core --lib theater`: `26 passed; 0 failed` (`runtime::theater`, `theater_bridge`, `theater_updater`, `memory_firewall`, `beat_stream`).
  - `cargo test -p elaina-core --lib card_workshop`: `4 passed; 0 failed`.
  - `cargo test -p elaina-core --lib memory_table`: `5 passed; 0 failed`.
  - `cargo test -p elaina-core --lib prompt_assembler`: `11 passed; 0 failed`.
  - `npm --prefix Web run build`: `tsc` + all 14 gates (including `check-core-boundaries.mjs` with `0` violations) + `vite build` passed in `2.78s`.
    - Split lazy overlay chunks: `TheaterNotesDrawer` (`16.99 kB` / `5.77 kB` gzip), `TheaterCatalogDrawer` (`16.12 kB` / `5.33 kB` gzip), `TheaterCgStudioModal` (`9.44 kB` / `3.58 kB` gzip), `TheaterWideStatusModal` (`3.96 kB` / `1.73 kB` gzip).
    - Main `TheaterWindow` chunk reduced to `291.36 kB` (`91.90 kB` gzip).
  - `node Web/scripts/check-theater-stage.mjs`: passed.
  - `node Web/scripts/check-theater-compat-runtime.mjs`: passed (Playwright sandbox isolation, lazy-load, `/proxy` routing, Proxy diagnostics & 20-turn reload).
- **Real-run & Startup Sync Result**:
  - Debug: `Startup/elaina-tauri-debug.exe` (`57.54 MB`, SHA-256 `1610F2B6AF27222142A70608B83ABB47A4EB74E61276788AF68D107843ED8719`, deployed via `deploy-debug.ps1 -NoRestart -SkipWeb`).
  - Release: `Startup/elaina-tauri.exe` (`30.89 MB`, SHA-256 `FA8E4AFA08E51E0BAFC2CB343283E5FE5D6D27D6BB88D89E889EE679CE205EFB`, built via `cargo build --release -p elaina-tauri`, atomic sync verified; prior Release backed up to `Startup/elaina-tauri.previous.exe`).
  - Live interactive launch/smoke on the new Release executable awaits user verification.
- **Problems Encountered**: Initial automated extraction placed `pub(super)` on 6 trait-impl methods (`Default`, `Write`, `Drop`) and 2 `TheaterManager` private helpers triggering `E0449` / `private_interfaces`, and 2 type alias names in `TheaterWideStatusModal.tsx` differed from `TheaterHtmlWidget.tsx` exports (`ExtractedCardHtmlWidget`, `TheaterHtmlWidgetSeedContext`); all resolved cleanly with 0 new warnings.
- **Commit**: Pending user review / workspace commit.

---




### Scope & Goals
Address all 6 verified audit findings from code review of Waves 1–3:
1. **P0 Pre-Send `CHAT_COMPLETION_PROMPT_READY` Hook + Real `replacePreset` / `replaceTavernRegexes` Persistence**:
   - Allow `prepare_turn_request` to run even when `preset.spreset` is `None` (whenever enabled `tavern_helper.scripts` exist).
   - Add `elaina_sandbox_prompt_ready_request` / `response` round-trip so `TheaterSessionScriptHost` invokes `CHAT_COMPLETION_PROMPT_READY` listeners to modify `request.messages` (`eventData.chat`) prior to `sendTurn`.
   - Implement `preset.update` and `regex.update` sandbox RPCs backed by `TheaterManager::bridge_update_preset` and `bridge_update_regexes` so `replacePreset` / `updatePresetWith` / `replaceTavernRegexes` / `updateTavernRegexesWith` persist to `catalog` and refresh frontend state.
2. **P0 Per-Script Closure Isolation in `TheaterSessionScriptHost`**:
   - Eliminate shared `window.__elainaActiveScriptId` / `__elainaActiveScriptName` race condition by creating per-script scoped `TavernHelper` wrappers (`__elainaCreateScopedScriptBridge(scriptId, scriptName)`) passed into each script's IIFE closure.
3. **P1 Frontend `ejsRuntime.ts` Real `getwi` + Distinct `lastUserMessage` / `lastCharMessage`**:
   - Hydrate `lorebookEntries` (`{ book, name, content }`) into `SandboxSeedContext` and `PresetRuntimeContext`, implement worldbook-filtered `getwi(bookName, entryName)` (with nested EJS eval) in `ejsRuntime.ts`, and compute distinct `lastUserMessage` vs `lastCharMessage`.
4. **P1 Inline Styled HTML Fidelity & WebFont `@import` Sandbox Routing**:
   - Preserve inline styled HTML (`<span style/class>`, `<mark>`, `<ruby>`, etc.) in `tavern_compat` via Shadow DOM without tag stripping or `adaptColorForParchment` recoloring; route static light HTML containing `@import` font rules into isolated `elaina-sandbox` iframes (where `/proxy` handles external fonts without violating main-origin `check-release-gate`).
5. **P1 Pure Preset Cache Protection (`helpers.rs`)**:
   - Gate `effective_story_summary` and `history_rag_enabled` behind `preset.builtin` so external SillyTavern presets never suffer host-injected dynamic summary/RAG prefix cache busts.
6. **P2 Accurate Thinking Auto-Dedup & True Zero-Chrome Canvas Stage**:
   - Check post-regex rendered blocks/widgets (not pre-regex raw output) to auto-deduplicate `✦ 思绪折页`.
   - Strip parchment border/shadow, `font-serif`, Roman `CAPUT`, and tilted quill composer in `tavern_compat` Canvas mode (introducing a clean flat modern composer bar and neutral stream cards while keeping Storybook mode unchanged).



---

## Escaped Story Body Recovery From `<think_nya>` & SPreset Tool Binding Guard

### Scope & Goals
Prevent models (e.g. `deepseek-flash` under `Meowssiah-2.1.9-3` SPreset) that stuff the entire story response (`</think_nya>`, `<game_content>`, `<options>`, `<summary>`, `<comment>`) into the single `soliumbra_reply.think_nya` argument from having the entire chapter HTML-escaped by `toolCallFormatter` and swallowed into `思绪折页` with empty `……` prose:
1. Add `recover_escaped_body_from_thinking_wrapper` in `crates/core/src/service/performance/prompt_assembler.rs` and wire it into `extract_thinking_blocks`, `parse_direct_narrative_output`, and `crates/core/src/runtime/theater/turn_engine.rs` (`commit_send_turn_output` & `commit_continue_node_output`) so both live streaming and committed turns unescape the leaked body, normalize `<game_content>` → `<game>`, preserve genuine thinking in `思绪折页`, and restore prose/sparks/MVU/MemoryTable updates cleanly.
2. Guard `!Array.isArray(binding.parameters)` in `Web/src/Sandbox/presetRuntime.ts` (`resolveToolBindingDefinition`) so array-shaped SPreset parameter descriptors fall through to `binding.code` JSON Schema generation.
3. Recover the user's already-saved affected turn (`turn_1798040981857_93` in `Data/Theater/sessions/theater_1797962987674_851.json`) safely on disk while no app instance is running, and sync both Debug and Release `Startup/` binaries.

### Affected Surfaces
- `elaina-rs/crates/core/src/service/performance/prompt_assembler.rs`
- `elaina-rs/crates/core/src/service/performance/mod.rs`
- `elaina-rs/crates/core/src/runtime/theater/mod.rs` & `turn_engine.rs`
- `elaina-rs/Web/src/Sandbox/presetRuntime.ts`
- `Startup/elaina-tauri-debug.exe` & `Startup/elaina-tauri.exe`

### Verification Plan
- `cargo test --manifest-path E:\Elaina\elaina-rs\Cargo.toml -p elaina-core --lib prompt_assembler`
- `cargo test --manifest-path E:\Elaina\elaina-rs\Cargo.toml -p elaina-core --lib theater`
- `npm --prefix E:\Elaina\elaina-rs\Web run build`
- `node E:\Elaina\elaina-rs\Web\scripts\check-theater-stage.mjs`
- `node E:\Elaina\elaina-rs\Web\scripts\check-theater-compat-runtime.mjs`
- Rebuild & sync both `Startup/elaina-tauri-debug.exe` and `Startup/elaina-tauri.exe` with SHA-256 verification.

### Result Record
- **Verification Results**:
  - `cargo test -p elaina-core --lib prompt_assembler`: `13 passed; 0 failed` (including new `recovers_escaped_story_body_stuffed_inside_think_nya_tool_argument` and `does_not_false_trigger_recovery_on_backticked_tag_examples_in_thinking`).
  - `cargo test -p elaina-core --lib theater`: `26 passed; 0 failed`.
  - `npm --prefix Web run build`: `tsc` + all 14 gates + `vite build` (`2.46s`) passed.
  - `node Web/scripts/check-theater-stage.mjs` & `node Web/scripts/check-theater-compat-runtime.mjs`: passed.
- **Data Recovery & Startup Sync Result**:
  - Recovered affected turn `turn_1798040981857_93` in `Data/Theater/sessions/theater_1797962987674_851.json` (`2,199` chars prose + `3` follow-up sparks restored; thinking trimmed to `8,853` chars; backup saved in conversation scratch).
  - Debug: `Startup/elaina-tauri-debug.exe` (`57.56 MB`, SHA-256 `49582A1C8E6C0DE56EF50B6C6D7380892DD0D4D9882E9A73CB00CB5BA56834BE`).
  - Release: `Startup/elaina-tauri.exe` (`30.90 MB`, SHA-256 `209E60C6D23BB51A0FE854A7CFFCD47C9BB9B375D8A89D80DEE05F11C2AFCCB0`).
  - Live interactive relaunch smoke awaits user verification.
- **Problems Encountered**: None.
- **Commit**: Pending user review / workspace commit.

---




### Scope & Goals
Address all 6 verified audit findings from code review of Waves 1–3:
1. **P0 Pre-Send `CHAT_COMPLETION_PROMPT_READY` Hook + Real `replacePreset` / `replaceTavernRegexes` Persistence**:
   - Allow `prepare_turn_request` to run even when `preset.spreset` is `None` (whenever enabled `tavern_helper.scripts` exist).
   - Add `elaina_sandbox_prompt_ready_request` / `response` round-trip so `TheaterSessionScriptHost` invokes `CHAT_COMPLETION_PROMPT_READY` listeners to modify `request.messages` (`eventData.chat`) prior to `sendTurn`.
   - Implement `preset.update` and `regex.update` sandbox RPCs backed by `TheaterManager::bridge_update_preset` and `bridge_update_regexes` so `replacePreset` / `updatePresetWith` / `replaceTavernRegexes` / `updateTavernRegexesWith` persist to `catalog` and refresh frontend state.
2. **P0 Per-Script Closure Isolation in `TheaterSessionScriptHost`**:
   - Eliminate shared `window.__elainaActiveScriptId` / `__elainaActiveScriptName` race condition by creating per-script scoped `TavernHelper` wrappers (`__elainaCreateScopedScriptBridge(scriptId, scriptName)`) passed into each script's IIFE closure.
3. **P1 Frontend `ejsRuntime.ts` Real `getwi` + Distinct `lastUserMessage` / `lastCharMessage`**:
   - Hydrate `lorebookEntries` (`{ book, name, content }`) into `SandboxSeedContext` and `PresetRuntimeContext`, implement worldbook-filtered `getwi(bookName, entryName)` (with nested EJS eval) in `ejsRuntime.ts`, and compute distinct `lastUserMessage` vs `lastCharMessage`.
4. **P1 Inline Styled HTML Fidelity & WebFont `@import` Sandbox Routing**:
   - Preserve inline styled HTML (`<span style/class>`, `<mark>`, `<ruby>`, etc.) in `tavern_compat` via Shadow DOM without tag stripping or `adaptColorForParchment` recoloring; route static light HTML containing `@import` font rules into isolated `elaina-sandbox` iframes (where `/proxy` handles external fonts without violating main-origin `check-release-gate`).
5. **P1 Pure Preset Cache Protection (`helpers.rs`)**:
   - Gate `effective_story_summary` and `history_rag_enabled` behind `preset.builtin` so external SillyTavern presets never suffer host-injected dynamic summary/RAG prefix cache busts.
6. **P2 Accurate Thinking Auto-Dedup & True Zero-Chrome Canvas Stage**:
   - Check post-regex rendered blocks/widgets (not pre-regex raw output) to auto-deduplicate `✦ 思绪折页`.
   - Strip parchment border/shadow, `font-serif`, Roman `CAPUT`, and tilted quill composer in `tavern_compat` Canvas mode (introducing a clean flat modern composer bar and neutral stream cards while keeping Storybook mode unchanged).



---

## Theater Parsing, Tool-Fallback, Foley & Card-Workspace Hardening Wave

### Scope & Goals
Close all 5 verified risk gaps uncovered by the post-modularization security & reliability audit:
1. **Multi-think-block escaped body recovery (`prompt_assembler.rs`)**: Strip all closed/open thinking blocks before testing whether outer prose is empty, then scan each extracted block so a leading raw `<think>...</think>` followed by `<think_nya>...&lt;/think_nya&gt;&lt;game_content&gt;...</think_nya>` still recovers cleanly.
2. **SPreset tool-call fallback preservation & semantic tag wrapping (`models.rs`, `turn_engine.rs`)**: Retain `fallback_tool_calls` inside `PendingSendFinalization` / `PendingContinueFinalization` so a sandbox `formatOutput` error/timeout never commits empty `……`, and wrap structured tool fields (`think_nya`, `game_content`/`game`, `options`, `summary`, `comment`) in their canonical tags inside `fallback_extract_tool_call_text`.
3. **Live-streaming frontend escaped body recovery (`theaterRichText.ts`)**: Mirror escaped-body recovery in `extractTheaterThinkingBlocks` so SPreset streaming preview (`drainToolFormatQueue`) renders recovered prose immediately rather than snapping only at turn finalization.
4. **Foley mute & preview gain hygiene (`theaterFoley.ts`)**: Always call `syncMasterGain()` in `setEnabled`, sync gain on normal `playCue`, and automatically decay `masterGain` back to `0` after `forcePreview` when foley is muted/silent.
5. **Card Workshop workspace export directory guard (`card_workshop.rs`)**: Refuse exporting into a non-empty directory that does not already contain `card.json`, preventing accidental overwrite/deletion of unrelated `.md` files.

### Affected Surfaces
- `elaina-rs/crates/core/src/service/performance/prompt_assembler.rs`
- `elaina-rs/crates/core/src/service/performance/card_workshop.rs`
- `elaina-rs/crates/core/src/runtime/theater/{models,turn_engine,tests}.rs`
- `elaina-rs/Web/src/UI/Theater/{theaterRichText,theaterFoley}.ts`
- `Startup/elaina-tauri-debug.exe` & `Startup/elaina-tauri.exe`

### Verification Plan
- `cargo test --manifest-path E:\Elaina\elaina-rs\Cargo.toml -p elaina-core --lib prompt_assembler`
- `cargo test --manifest-path E:\Elaina\elaina-rs\Cargo.toml -p elaina-core --lib card_workshop`
- `cargo test --manifest-path E:\Elaina\elaina-rs\Cargo.toml -p elaina-core --lib theater`
- `npm --prefix E:\Elaina\elaina-rs\Web run build`
- `node E:\Elaina\elaina-rs\Web\scripts\check-theater-stage.mjs`
- `node E:\Elaina\elaina-rs\Web\scripts\check-theater-compat-runtime.mjs`
- Rebuild & sync both `Startup/elaina-tauri-debug.exe` and `Startup/elaina-tauri.exe` with SHA-256 verification.

### Result Record
- **Verification Results**:
  - `cargo test -p elaina-core --lib prompt_assembler`: `14 passed; 0 failed` (including new `recovers_escaped_body_even_when_preceded_by_separate_think_block`).
  - `cargo test -p elaina-core --lib card_workshop`: `5 passed; 0 failed` (including new `refuses_exporting_card_workspace_into_non_empty_non_card_directory`).
  - `cargo test -p elaina-core --lib theater`: `27 passed; 0 failed` (including new `fallback_extract_tool_call_text_wraps_semantic_tags_to_keep_thinking_isolated`).
  - `npm --prefix Web run build`: `tsc` + all 14 gates + `vite build` (`3.47s`) passed.
  - `node Web/scripts/check-theater-stage.mjs` & `node Web/scripts/check-theater-compat-runtime.mjs`: passed.
- **Startup Sync Result**:
  - Debug: `Startup/elaina-tauri-debug.exe` (`57.57 MB`, SHA-256 `B8FF711D7CA56020AEB1872AE34A71908140396DD50ACFE7FC929E19FE007AFE`).
  - Release: `Startup/elaina-tauri.exe` (`30.91 MB`, SHA-256 `432CE9CDE98CFF1973A336350BC1B9BCC1E31C72207FB33938285D19C3FD814B`).
  - Live interactive relaunch smoke awaits user verification.
- **Problems Encountered**: None.
- **Commit**: Pending user review / workspace commit.

---




### Scope & Goals
Address all 6 verified audit findings from code review of Waves 1–3:
1. **P0 Pre-Send `CHAT_COMPLETION_PROMPT_READY` Hook + Real `replacePreset` / `replaceTavernRegexes` Persistence**:
   - Allow `prepare_turn_request` to run even when `preset.spreset` is `None` (whenever enabled `tavern_helper.scripts` exist).
   - Add `elaina_sandbox_prompt_ready_request` / `response` round-trip so `TheaterSessionScriptHost` invokes `CHAT_COMPLETION_PROMPT_READY` listeners to modify `request.messages` (`eventData.chat`) prior to `sendTurn`.
   - Implement `preset.update` and `regex.update` sandbox RPCs backed by `TheaterManager::bridge_update_preset` and `bridge_update_regexes` so `replacePreset` / `updatePresetWith` / `replaceTavernRegexes` / `updateTavernRegexesWith` persist to `catalog` and refresh frontend state.
2. **P0 Per-Script Closure Isolation in `TheaterSessionScriptHost`**:
   - Eliminate shared `window.__elainaActiveScriptId` / `__elainaActiveScriptName` race condition by creating per-script scoped `TavernHelper` wrappers (`__elainaCreateScopedScriptBridge(scriptId, scriptName)`) passed into each script's IIFE closure.
3. **P1 Frontend `ejsRuntime.ts` Real `getwi` + Distinct `lastUserMessage` / `lastCharMessage`**:
   - Hydrate `lorebookEntries` (`{ book, name, content }`) into `SandboxSeedContext` and `PresetRuntimeContext`, implement worldbook-filtered `getwi(bookName, entryName)` (with nested EJS eval) in `ejsRuntime.ts`, and compute distinct `lastUserMessage` vs `lastCharMessage`.
4. **P1 Inline Styled HTML Fidelity & WebFont `@import` Sandbox Routing**:
   - Preserve inline styled HTML (`<span style/class>`, `<mark>`, `<ruby>`, etc.) in `tavern_compat` via Shadow DOM without tag stripping or `adaptColorForParchment` recoloring; route static light HTML containing `@import` font rules into isolated `elaina-sandbox` iframes (where `/proxy` handles external fonts without violating main-origin `check-release-gate`).
5. **P1 Pure Preset Cache Protection (`helpers.rs`)**:
   - Gate `effective_story_summary` and `history_rag_enabled` behind `preset.builtin` so external SillyTavern presets never suffer host-injected dynamic summary/RAG prefix cache busts.
6. **P2 Accurate Thinking Auto-Dedup & True Zero-Chrome Canvas Stage**:
   - Check post-regex rendered blocks/widgets (not pre-regex raw output) to auto-deduplicate `✦ 思绪折页`.
   - Strip parchment border/shadow, `font-serif`, Roman `CAPUT`, and tilted quill composer in `tavern_compat` Canvas mode (introducing a clean flat modern composer bar and neutral stream cards while keeping Storybook mode unchanged).



---

## Theater UX Reliability Wave (Live Sidecar Sync, Session Switch Guard, Workshop Dirty Guard & Ledger Flush)

### Scope & Goals
Fix 4 verified day-to-day UX bugs uncovered in the post-hardening Theater audit:
1. **Fix stale `activeSession` closure in event listener (`TheaterWindow.tsx`)**: Use `activeSessionIdRef.current` (plus re-check after async `getSession`) in `chronicle_archived`, `chronicle_consolidated`, and `memory_tables_updated` handlers so background Sidecar Memory Ledger 2.0 updates and auto-archive/consolidation refresh the live UI immediately.
2. **Guard session switching (`TheaterWindow.tsx`)**: Block `handleSelectSession` while `sendingRef.current` is true (with a clear notice), call `stopAudioAndLease()`, and clear stale session-scoped UI state (`dynamicSparks`, `selectionAnchor`, `contextMenu`, `sparksPopoverOpen`) when changing chapters.
3. **Card Workshop unsaved-draft protection & React 18 purity (`TheaterCardWorkshop.tsx`, `TheaterWindow.tsx`)**: Guard `loadCardIntoEditor`, `handleNewBlankCard`, close button, and `Escape` dismissal when `dirty === true` (via lightweight inline confirmation bar / dirty-ref check), and move `setSelectedLoreId` / `setSelectedRegexId` out of `setDraft` updater callbacks.
4. **Memory Ledger cell flush on unmount (`TheaterMemoryLedgerPanel.tsx`)**: Track `cellDirtyRef` + latest `draftTablesRef` and flush pending cell edits on unmount (e.g., when the user hits `Escape` before blurring the cell `<input>`).

### Affected Surfaces
- `elaina-rs/Web/src/UI/Theater/TheaterWindow.tsx`
- `elaina-rs/Web/src/UI/Theater/TheaterCardWorkshop.tsx`
- `elaina-rs/Web/src/UI/Theater/TheaterMemoryLedgerPanel.tsx`
- `Startup/elaina-tauri-debug.exe` & `Startup/elaina-tauri.exe`

### Verification Plan
- `npm --prefix E:\Elaina\elaina-rs\Web run build`
- `node E:\Elaina\elaina-rs\Web\scripts\check-theater-stage.mjs`
- `node E:\Elaina\elaina-rs\Web\scripts\check-theater-compat-runtime.mjs`
- Rebuild & sync both `Startup/elaina-tauri-debug.exe` and `Startup/elaina-tauri.exe` with SHA-256 verification.

### Result Record
- **Verification Results**:
  - `npm --prefix Web run build`: `tsc` + all 14 gates + `vite build` (`3.05s`) passed.
  - `node Web/scripts/check-theater-stage.mjs` & `node Web/scripts/check-theater-compat-runtime.mjs`: passed.
- **Startup Sync Result**:
  - Debug: `Startup/elaina-tauri-debug.exe` (`57.57 MB`, SHA-256 `BA7DBC930A69416507E55EF3EF19A37B39213EFC9129BF9D3B0D080BEE95BC14`).
  - Release: `Startup/elaina-tauri.exe` (`30.91 MB`, SHA-256 `7DDA29F8CF47E00A73C0CECD666B26F6BEB3E2CA856A77645BD4C3BBB46906C2`).
  - Live interactive smoke awaits user verification.
- **Problems Encountered**: None.
- **Commit**: Pending user review / workspace commit.

---




### Scope & Goals
Address all 6 verified audit findings from code review of Waves 1–3:
1. **P0 Pre-Send `CHAT_COMPLETION_PROMPT_READY` Hook + Real `replacePreset` / `replaceTavernRegexes` Persistence**:
   - Allow `prepare_turn_request` to run even when `preset.spreset` is `None` (whenever enabled `tavern_helper.scripts` exist).
   - Add `elaina_sandbox_prompt_ready_request` / `response` round-trip so `TheaterSessionScriptHost` invokes `CHAT_COMPLETION_PROMPT_READY` listeners to modify `request.messages` (`eventData.chat`) prior to `sendTurn`.
   - Implement `preset.update` and `regex.update` sandbox RPCs backed by `TheaterManager::bridge_update_preset` and `bridge_update_regexes` so `replacePreset` / `updatePresetWith` / `replaceTavernRegexes` / `updateTavernRegexesWith` persist to `catalog` and refresh frontend state.
2. **P0 Per-Script Closure Isolation in `TheaterSessionScriptHost`**:
   - Eliminate shared `window.__elainaActiveScriptId` / `__elainaActiveScriptName` race condition by creating per-script scoped `TavernHelper` wrappers (`__elainaCreateScopedScriptBridge(scriptId, scriptName)`) passed into each script's IIFE closure.
3. **P1 Frontend `ejsRuntime.ts` Real `getwi` + Distinct `lastUserMessage` / `lastCharMessage`**:
   - Hydrate `lorebookEntries` (`{ book, name, content }`) into `SandboxSeedContext` and `PresetRuntimeContext`, implement worldbook-filtered `getwi(bookName, entryName)` (with nested EJS eval) in `ejsRuntime.ts`, and compute distinct `lastUserMessage` vs `lastCharMessage`.
4. **P1 Inline Styled HTML Fidelity & WebFont `@import` Sandbox Routing**:
   - Preserve inline styled HTML (`<span style/class>`, `<mark>`, `<ruby>`, etc.) in `tavern_compat` via Shadow DOM without tag stripping or `adaptColorForParchment` recoloring; route static light HTML containing `@import` font rules into isolated `elaina-sandbox` iframes (where `/proxy` handles external fonts without violating main-origin `check-release-gate`).
5. **P1 Pure Preset Cache Protection (`helpers.rs`)**:
   - Gate `effective_story_summary` and `history_rag_enabled` behind `preset.builtin` so external SillyTavern presets never suffer host-injected dynamic summary/RAG prefix cache busts.
6. **P2 Accurate Thinking Auto-Dedup & True Zero-Chrome Canvas Stage**:
   - Check post-regex rendered blocks/widgets (not pre-regex raw output) to auto-deduplicate `✦ 思绪折页`.
   - Strip parchment border/shadow, `font-serif`, Roman `CAPUT`, and tilted quill composer in `tavern_compat` Canvas mode (introducing a clean flat modern composer bar and neutral stream cards while keeping Storybook mode unchanged).



---

## Large Character-Card JSON Cap Increase (16 MiB → 32 MiB)

### Scope & Goals
Support modern Tavern-Helper-heavy Chara Card JSON/PNG containers (e.g., `19 MB` cards with inline `extensions.tavern_helper` assets) without failing container decode:
1. Raise `MAX_CHARACTER_CARD_JSON_BYTES` (`16 MiB` → `32 MiB`) and `MAX_METADATA_TEXT_BYTES` (`24 MiB` → `48 MiB`) in `crates/core/src/infra/loader/character_card.rs` (keeping `MAX_CHARACTER_CARD_FILE_BYTES = 64 MiB`).
2. Raise `MAX_CARD_JSON_BYTES` & `MAX_CHARX_ENTRY_BYTES` to `32 MiB` in `crates/core/src/service/performance/chara_card.rs` and `MAX_REMOTE_JSON_BYTES` to `32 MiB` in `crates/core/src/service/performance/asset_updater.rs`.
3. Import `E:\Alotofink\SillyTavern\角色卡\7d3c739b723dde47.json` (`淫符控仙录`) via native `parse_imported_card_bytes` and sync both Debug and Release Startup binaries.

### Affected Surfaces
- `elaina-rs/crates/core/src/infra/loader/character_card.rs`
- `elaina-rs/crates/core/src/service/performance/chara_card.rs`
- `elaina-rs/crates/core/src/service/performance/asset_updater.rs`
- `Startup/elaina-tauri-debug.exe` & `Startup/elaina-tauri.exe`

### Verification Plan
- `cargo test --manifest-path E:\Elaina\elaina-rs\Cargo.toml -p elaina-core --lib character_card`
- `cargo test --manifest-path E:\Elaina\elaina-rs\Cargo.toml -p elaina-core --lib chara_card`
- Import `7d3c739b723dde47.json` via native parser & verify saved card size and metadata.
- Sync Debug & Release Startup binaries with SHA-256 verification.

### Result Record
- **Verification Results**:
  - `cargo test -p elaina-core --lib character_card`: `9 passed; 0 failed`.
  - `cargo test -p elaina-core --lib chara_card`: `5 passed; 0 failed`.
  - Native import of `7d3c739b723dde47.json` (`淫符控仙录`): succeeded (`card__3697d51166`, `97` lorebook entries, `1` regex script, normalized to `350,963` bytes on disk).
- **Startup Sync Result**:
  - Debug: `Startup/elaina-tauri-debug.exe` (`57.57 MB`, SHA-256 `6F73E6E2EBB4DDC8273785B65B7D109B76E7AAA0848326B5AC3AD7191B92C5F2`).
  - Release: `Startup/elaina-tauri.exe` (`30.91 MB`, SHA-256 `D46ABACE2085167AC6064F091957A50A4BE1BF0B8B27AAA667B5FBA37316CD9B`).
  - Live interactive relaunch smoke awaits user verification.
- **Problems Encountered**: None.
- **Commit**: Pending user review / workspace commit.

---




### Scope & Goals
Address all 6 verified audit findings from code review of Waves 1–3:
1. **P0 Pre-Send `CHAT_COMPLETION_PROMPT_READY` Hook + Real `replacePreset` / `replaceTavernRegexes` Persistence**:
   - Allow `prepare_turn_request` to run even when `preset.spreset` is `None` (whenever enabled `tavern_helper.scripts` exist).
   - Add `elaina_sandbox_prompt_ready_request` / `response` round-trip so `TheaterSessionScriptHost` invokes `CHAT_COMPLETION_PROMPT_READY` listeners to modify `request.messages` (`eventData.chat`) prior to `sendTurn`.
   - Implement `preset.update` and `regex.update` sandbox RPCs backed by `TheaterManager::bridge_update_preset` and `bridge_update_regexes` so `replacePreset` / `updatePresetWith` / `replaceTavernRegexes` / `updateTavernRegexesWith` persist to `catalog` and refresh frontend state.
2. **P0 Per-Script Closure Isolation in `TheaterSessionScriptHost`**:
   - Eliminate shared `window.__elainaActiveScriptId` / `__elainaActiveScriptName` race condition by creating per-script scoped `TavernHelper` wrappers (`__elainaCreateScopedScriptBridge(scriptId, scriptName)`) passed into each script's IIFE closure.
3. **P1 Frontend `ejsRuntime.ts` Real `getwi` + Distinct `lastUserMessage` / `lastCharMessage`**:
   - Hydrate `lorebookEntries` (`{ book, name, content }`) into `SandboxSeedContext` and `PresetRuntimeContext`, implement worldbook-filtered `getwi(bookName, entryName)` (with nested EJS eval) in `ejsRuntime.ts`, and compute distinct `lastUserMessage` vs `lastCharMessage`.
4. **P1 Inline Styled HTML Fidelity & WebFont `@import` Sandbox Routing**:
   - Preserve inline styled HTML (`<span style/class>`, `<mark>`, `<ruby>`, etc.) in `tavern_compat` via Shadow DOM without tag stripping or `adaptColorForParchment` recoloring; route static light HTML containing `@import` font rules into isolated `elaina-sandbox` iframes (where `/proxy` handles external fonts without violating main-origin `check-release-gate`).
5. **P1 Pure Preset Cache Protection (`helpers.rs`)**:
   - Gate `effective_story_summary` and `history_rag_enabled` behind `preset.builtin` so external SillyTavern presets never suffer host-injected dynamic summary/RAG prefix cache busts.
6. **P2 Accurate Thinking Auto-Dedup & True Zero-Chrome Canvas Stage**:
   - Check post-regex rendered blocks/widgets (not pre-regex raw output) to auto-deduplicate `✦ 思绪折页`.
   - Strip parchment border/shadow, `font-serif`, Roman `CAPUT`, and tilted quill composer in `tavern_compat` Canvas mode (introducing a clean flat modern composer bar and neutral stream cards while keeping Storybook mode unchanged).



---

## Interactive Opening Greeting Swipe (`swipe_id`), Sandbox Runtime Parity & Two-Column Opening Picker

### Scope & Goals
Fix real-world SillyTavern frontend card failures across the 64-card library and replace blind opening-greeting cycling with full-preview classification:
1. **Backend `messages.batch` (`"set"`) `swipe_id` + embedded card worldbook fallback (`theater_bridge.rs`)**:
   - Resolve `card.first_mes` (`0`) or `card.alternate_greetings[idx - 1]` (`1..`) when `op.swipe_id` is sent on floor 0, expanding `{{user}}`/`{{char}}` macros and updating `raw_output`, `beats[0]`, `greeting_index`, and auto-title.
   - Fall back to embedded `card.lorebook` (`card.name` / `"__card__"`) in `get_char_worldbook_names` and `set_entries`, and add `list_worldbook_names`.
2. **TavernHelper / JS-Slash-Runner Sandbox Runtime & Layout Parity (`Sandbox/{types,tavernBridge,zodShim,vendorLoader,host}.ts`, `TheaterHtmlWidget.tsx`)**:
   - Pre-seed `charWorldbookNames` & `worldbookNames` for synchronous `getCharWorldbookNames()` / `getWorldbookNames()`, plus `updateWorldbookWith`, `getWorldbook`, `replaceWorldbook`.
   - Add zero-network Zod v3/v4 compatible `createZodShim()` (`window.z`, `window.zod`, `z.z`, `.prefault()`, `.catch()`, `.describe()`, `.transform()`, `z.coerce`, etc.), `waitGlobalInitialized`, `errorCatched`, `eventMakeLast`/`eventMakeFirst`/`eventClear*`, `getMessageId`/`getIframeName`/`reloadIframe`, and `window.YAML` alias for `jsyaml`.
   - Fix `host.ts` theme/height bugs: move transparent base theme into low-specificity prepended `<style id="elaina-base-theme">` (stopping card dark backgrounds like `容妍` from being wiped out by inline `body.style.background = "transparent"`), inject `<style id="elaina-layout-clamp">` neutralizing `min-height: 100vh` blank-space feedback loops, and measure `#elaina-sandbox-root` before `body.scrollHeight`.
3. **Opening Greeting Classification & Two-Column Sunlit Parchment Picker (`openingGreetings.ts`, `TheaterOpeningPickerModal.tsx`, `TheaterCatalogDrawer.tsx`, `TheaterWindow.tsx`)**:
   - Classify every opening into `正文开局` (`narrative`), `交互入口` (`interactive_launcher`, preferring non-status opening widget regexes), or `仅占位符·无正文` (`unsupported_placeholder`, e.g., host-DOM script markers `[[GF_OPENING]]`, `<IdentityMenu/>`).
   - Replace blind `<button>开场白 k/N ↻</button>` in Catalog Drawer and cramped dropdown in CAPUT 1 with a lazy-loaded 2-column full-preview modal (`TheaterOpeningPickerModal`) with badge filters (`仅看可玩开局`) and automatic skipping of broken `unsupported_placeholder` first messages when creating a new session (e.g. `仙姝堕2.0` auto-starts at `#2`).
4. **Grimoire & TavernCompat Empty-Placeholder Guards (`GrimoirePageRenderer.tsx`, `TavernCompatRenderer.tsx`)**:
   - Never render a blank white page when viewing an interactive-only opening (`<OpeningPlaceHolder/>`) in `书卷视图` or a host-DOM placeholder (`[[GF_OPENING]]`) in `酒馆原版`; display a clear Sunlit Parchment explanation card with 1-click **"切回「酒馆原版」显示交互页"** / **"预览并切换其他开场白"** actions.

### Affected Surfaces
- `elaina-rs/crates/core/src/runtime/theater_bridge.rs`
- `elaina-rs/Web/src/Sandbox/{types,tavernBridge,zodShim,vendorLoader,host}.ts`
- `elaina-rs/Web/src/UI/Theater/{openingGreetings,TheaterHtmlWidget,TheaterWindow}.tsx/.ts`
- `elaina-rs/Web/src/UI/Theater/overlays/{TheaterCatalogDrawer,TheaterOpeningPickerModal}.tsx`
- `elaina-rs/Web/src/UI/Theater/renderers/{GrimoirePageRenderer,TavernCompatRenderer}.tsx`

### Verification Plan
- `cargo test --manifest-path E:\Elaina\elaina-rs\Cargo.toml -p elaina-core --lib theater`
- `npm --prefix E:\Elaina\elaina-rs\Web run build` (`tsc` + 14 gates + `vite build`)
- `node E:\Elaina\elaina-rs\Web\scripts\check-theater-stage.mjs`
- `node E:\Elaina\elaina-rs\Web\scripts\check-theater-compat-runtime.mjs`
- Live Edge Playwright audit across 9 real opening/status widgets (`雌男法`×2, `容妍`, `不能让姐姐`×2, `男女比例2.0`×2, `恶女后宫`, `放开那女妖`) + 64-card opening classifier audit.
- Defer Cargo Debug/Release `Startup/` build until user confirms (per explicit `"先别build"` instruction).

### Result Record
- **Verification Results**:
  - `cargo test -p elaina-core --lib theater`: **28 passed; 0 failed** (including `messages_batch_swipe_id_switches_opening_and_lorebook_batch_toggles_embedded_card_entries`).
  - `npm --prefix Web run build`: `tsc` + all 14 gates + `vite build` — **PASSED**.
  - `node Web/scripts/check-theater-stage.mjs` & `node Web/scripts/check-theater-compat-runtime.mjs`: **PASSED**.
  - Live Edge Playwright real-card harness (9 widgets): **9/9 PASSED** with `0` `scriptErrors`, `0` `missingApis`, `0` `failedUrls` (`雌男法·开局/状态栏`, `容妍·主页`, `不能让姐姐·开局表单/状态栏`, `男女比例2.0·开局/状态栏`, `恶女后宫·开局`, `放开那女妖·开局`).
  - 64-card (`236` openings) classifier check: accurately distinguishes `正文开局` / `交互入口` / `仅占位符·无正文` and auto-skips `仙姝堕2.0` `#1 <IdentityMenu/>` to `#2`.
- **Startup Sync Result**: Not built yet (holding per user's `"先别build"` request; ready to build & sync Debug + Release once confirmed).
- **Remaining Known Boundary**: 2 cards rely on SillyTavern host-DOM `extensions.tavern_helper.scripts` injection (`蒸汽都市的侦探少女 · 灰雾阁楼` `[[GF_OPENING]]` with 0 alternate greetings, and `仙姝堕2.0` opening #1 `<IdentityMenu/>` which now auto-skips to its 6 playable narrative openings).
- **Commit**: Pending build confirmation & workspace commit.

---

## Route A: 4-Layer Tavern Frontend Resilience & Compatibility Architecture

### Scope & Goals
Move from per-card reactive bugfixing to structural UI resilience across all 4 defenses:
1. **Defense 1 — Sandbox Runtime Health Probe & Automatic Circuit-Breaker Fallback (`Sandbox/types.ts`, `Sandbox/host.ts`, `Service/theaterBridgeHost.ts`, `TheaterHtmlWidget.tsx`)**:
   - Emit structured `elaina_sandbox_health` (`{ textLen, visibleElements, rootHeight, scriptErrorCount, missingApiCount, emptyRender, oversized, probePhase }`) from `host.ts` after mount stabilization (~700ms and ~2400ms).
   - Add an automatic circuit breaker inside `TheaterHtmlWidget`: when a widget suffers fatal script errors with empty/tiny render (`textLen < 20 && visibleElements === 0` or `rootHeight < 24`) OR stays completely blank (`emptyRender === true`) after the final stabilization probe, automatically collapse the broken iframe and render a calm Sunlit Parchment fallback card explaining the exact diagnostic cause with 1-click **"切至书卷原生视图"** and **"仍尝试原版（忽略熔断）"** actions. Never trip on healthy widgets that render visible content despite non-fatal warnings.
2. **Defense 2 — JS-Slash-Runner Public Contract Alignment & Safe No-Op Fallbacks (`Sandbox/tavernBridge.ts`, `Sandbox/vendorLoader.ts`)**:
   - Proactively cover common `JS-Slash-Runner` / `TavernHelper` global helpers so future community cards do not crash with `ReferenceError`: audio list/control safe stubs (`getAudioList`, `playAudio`, `pauseAudio`, `insertAudioList`, `replaceAudioList`), preset stubs (`getPresetNames`, `getPreset`, `replacePreset`, `updatePresetWith`), script/button/regex helpers (`getScriptId`, `getScriptName`, `getScriptInfo`, `getScriptButtons`, `replaceScriptButtons`, `getButtonEvent`, `getTavernRegexes`, `replaceTavernRegexes`, `updateTavernRegexesWith`, `formatAsTavernRegexedString`), `generate`/`generateRaw`/`stopGenerationById`/`stopAllGeneration`, `getGlobalVariable`/`setGlobalVariable`, `createWorldbookEntries`/`deleteWorldbookEntries` on `window`, `substituteMacros` on `window`, `Mvu` helpers (`setMvuVariable`, `parseMessage`, `isMvuAvailable`), enriched `SillyTavern.getContext()`, and offline-safe `window.lucide` stub.
3. **Defense 3 — Import-Time Card Compatibility Linter & Catalog Badges (`cardCompatibility.ts`, `TheaterCatalogDrawer.tsx`, `TheaterWindow.tsx`)**:
   - Pure static linter `analyzeCardCompatibility(card)` classifying cards into `native` (`原生直玩`), `frontend_ready` (`前端兼容`), `host_script_limited` (`宿主脚本受限`), or `empty_opening` (`无开场白`) with concise actionable warnings.
   - Surface the compatibility report immediately upon card import (in the import Toast notice) and render quiet archival badges + 1-line compatibility notes in `TheaterCatalogDrawer`.
4. **Defense 4 — Permanent Real-Pattern Playwright Regression Gate (`Web/scripts/check-theater-compat-runtime.mjs`)**:
   - Expand `check-theater-compat-runtime.mjs` with anonymous minimal fixtures covering 5 real-world patterns: (E) Vue3 + Zod v4 (`z.z.object`, `.prefault()`, `.catch()`, `.transform()`) + `waitGlobalInitialized('Mvu')` + `errorCatched`, (F) dark full-bleed background + `min-height: 100vh` clamp check, (G) synchronous worldbook APIs + `updateWorldbookWith` + `swipe_id` switch, (H) broken empty-render widget health-probe trip verification (`scriptErrorCount > 0 && emptyRender === true`), and (I) safe no-op JS-Slash-Runner extra helpers.

### Result Record
- **Verification Results**:
  - `npm --prefix Web run build`, `check-theater-stage.mjs`, `check-theater-compat-runtime.mjs` (Scenarios A–I), 9/9 real card Playwright audit, 64-card compatibility audit, `cargo test -p elaina-core --lib theater` (28/28): **ALL PASSED**.
- **Startup Sync Result**:
  - Debug: `Startup/elaina-tauri-debug.exe` (`57.59 MB`, SHA-256 `D2A9720AA3E0B1C7F3251F95F3DA886560BB6D859CD9043B82AF734818D5FC71`).
  - Release: `Startup/elaina-tauri.exe` (`30.92 MB`, SHA-256 `473F03F8694085C5BAA227F82299F51790ADDFC63A67C39BA13A4121290BB391`).

---

## Theater Tavern Full-Viewport Expansion, Worldbook Tooltip Viewport Clamping & Prompt-Seed Opening Classification

### Scope & Goals
1. Classify short natural-language triggers (e.g. `阿里卡` `生成形态2的开场白`) as `prompt_seed` (`AI 触发开局`) with 1-click **「✦ 按此指令生成开场剧情」**.
2. Replace clipped CSS worldbook tooltips with viewport-clamped `position: fixed` `WorldbookGlossSpan` + whitespace/divider cleanup (`max-h-[120px]`).
3. Hide left frontispiece by default in `tavern_compat` (`.no-left-folio`, toggleable in `视图 ▾`), keeping a compact mini character pill in the CAPUT bar.
4. Flatten & tighten `TheaterQuillComposer` in `tavern_compat` with a 1-click collapsible composer toggle (`收起 ▾` / `✎ 展开书写栏 ▴`).

### Result Record
- **Verification Results**: `npm --prefix Web run build`, `check-theater-stage.mjs`, `check-theater-compat-runtime.mjs` (Scenarios A–I), opening classifier audit: **ALL PASSED**.
- **Startup Sync Result**: Debug `Startup/elaina-tauri-debug.exe` (`57.6 MB`, SHA-256 `F65224ADE043702F9DC01EA51BF209F7343E2CA17326A02FCEBB739F5ABE365B`).

---

## Theater Card Image Gallery, Inline CG Rendering, Local Image Pack & Offline Downloader (P0 + P1 + P1.5)

### Scope & Goals
1. **P0 — Native Inline Images & Light-HTML CGs (`theaterRichText.ts`, `TheaterStyledRun.tsx`, `tavernCompatPipeline.ts`, `TheaterLightShadowWidget.tsx`)**:
   - Parse Markdown `![alt](url)` and bare `<img src="...">` into lazy parchment image plates with retry/copy fallback and click-to-lightbox.
   - Lift light-HTML CG regexes (`<img`, `role="img"`, `background-image:url(`, `data:image/`) to zero-iframe Shadow DOM with local filename override and click-to-lightbox.
2. **P1 — Local Image Pack Storage, Scanner & Lazy Gallery Modal (`models.rs`, `mod.rs`, `dispatch.rs`, `cardGallery.ts`, `TheaterGalleryModal.tsx`, `TheaterWindow.tsx`)**:
   - Persist `card_gallery_dirs` in `catalog_meta.json`, scan up to 2000 images (max depth 2) in default `Data/Theater/gallery/<card_id>/` or custom bound dir, and provide lazy-loaded `TheaterGalleryModal` (`36`/batch) + unified multi-image `TheaterLightboxOverlay`.
3. **P1.5 — SSRF-Hardened Offline Image Downloader & Auto-Cache (`mod.rs`, `dispatch.rs`, `TheaterGalleryModal.tsx`, `TheaterStyledRun.tsx`, `TheaterWindow.tsx`)**:
   - Add `theater_download_card_gallery_images(card_id, urls)` reusing `fetch_remote_bytes_ssrf_safe` with 4-way semaphore concurrency, 20 MiB cap, PNG/JPEG/WebP/GIF/AVIF magic-byte validation, atomic `.elaina_part` -> rename writes, and skip-existing resume support.
   - Add cancellable 24-image batch「⬇ 一键离线保存 (N)」with live progress banner, single-image Lightbox「⬇ 存到本地」, and persisted「看过即存」auto-cache toggle.

### Result Record
- **Verification Results**:
  - `cargo test -p elaina-core --lib theater`: **29 passed; 0 failed** (including `card_gallery_dir_binding_scans_images_and_clears_cleanly` with SSRF & magic-byte checks).
  - `npm --prefix Web run build` (`tsc` + 14 gates + `vite build` `2.81s`), `check-theater-stage.mjs`, `check-theater-compat-runtime.mjs` (Scenarios A–I), and real-card gallery smoke (`魅魔` 400, `恶女后宫` 350, `命定之诗` 77, `不能让姐姐` 47, `阿里卡` 12): **ALL PASSED**.
- **Startup Sync Result**:
  - Debug: `Startup/elaina-tauri-debug.exe` (`57.7 MB`, SHA-256 `B8112DBC311B338ABBE0C76D36CC6E25667690023415313BCF1C3DC4E79AE468`, deployed via `deploy-debug.ps1 -NoRestart -SkipWeb` in `26s`).
  - Release: `Startup/elaina-tauri.exe` (`30.98 MB`, SHA-256 `7BCF7E42EAD0AAE3DC31C1EE529A401854FBBD9BBAF48F9A26DC4B15A5B83C3C`, built in `5m 13s`, SHA-256 verified match).
- **Commit**: Pending workspace commit.

---

## Fix Worldbook Tooltip Portal Clamping & Synchronous Object Global Variables (`容妍` Version Switcher)

### Scope & Goals
1. **Portal Worldbook Tooltip to `document.body` (`TheaterStyledRun.tsx`)**: Escape `contain: layout style` on `.theater-folio-right` / `.theater-manuscript-leaf` which trapped `position: fixed` tooltips off-screen.
2. **Preserve Structured Objects & Synchronous `updateVariablesWith` (`Sandbox/types.ts`, `Sandbox/tavernBridge.ts`, `theaterBridgeHost.ts`, `TheaterHtmlWidget.tsx`, `TheaterWindow.tsx`)**:
   - Stop coercing `global`/`character`/`chat` variables via `String(v)` (which turned objects like `rong_yan_portrait_versions` into `"[object Object]"`).
   - Execute synchronous `updateVariablesWith` updaters synchronously before returning so immediate `eventEmit(...)` calls read the newly written value.
   - Seed & sync `globalVars` between `theaterSnapshot.globalVars` and `SandboxSeedContext` so global card preferences persist across turns and restarts.
3. **Playwright Gate**: Add Scenario J in `check-theater-compat-runtime.mjs` covering synchronous object mutation in `{ type: 'global' }` + immediate `eventEmit` readback.

### Affected Surfaces
- `elaina-rs/Web/src/UI/Theater/{TheaterStyledRun,TheaterHtmlWidget,TheaterWindow}.tsx`
- `elaina-rs/Web/src/UI/Theater/renderers/TavernCompatRenderer.tsx`
- `elaina-rs/Web/src/Sandbox/{types,tavernBridge}.ts`
- `elaina-rs/Web/src/Service/theaterBridgeHost.ts`
- `elaina-rs/Web/scripts/check-theater-compat-runtime.mjs`
- `Startup/elaina-tauri-debug.exe`

### Result Record
- **Verification Results**:
  - `npm --prefix Web run build` (`tsc` + 14 gates + `vite build` `3.39s`): **PASSED**.
  - `node Web/scripts/check-theater-stage.mjs`: **PASSED**.
  - `node Web/scripts/check-theater-compat-runtime.mjs` (Scenarios A–J, including Scenario J synchronous `{ type: 'global' }` object mutation + immediate `eventEmit` readback): **PASSED**.
  - Live Edge Playwright test on real `容妍` (`card__b679b1cbec.json`) `插图` widget: selecting `版本二` for `许风灵` switched `<img>` `src` from `.../zhangqi/xu_fengling_tease.png` to `.../img2/xu_fengling_tease.png` with `0` `scriptErrors` and emitted structured `variables.batch` `global` writeback.
- **Startup Sync Result**:
  - Debug: `Startup/elaina-tauri-debug.exe` (`57.7 MB`, SHA-256 `B1E8041E1C947936885A962C227EEAF789B0AA4A46B97E59AFEB0F0598897154`, deployed via `deploy-debug.ps1 -NoRestart -SkipWeb` in `11s`).
  - Release: Not yet rebuilt (awaiting user confirmation after Debug verification).
- **Problems Encountered**: None.
- **Commit**: Pending workspace commit.

---

## Fix Stale Previous-Page Thinking Inherited on New/Regenerated Pages

### Scope & Goals
1. Prevent `effectiveThinkingText` in `TheaterWindow.tsx` from falling back to `displayedStageTurn?.thinkingText` or `parsedRevealedBeats` (which still reference the previous page) while `isWaitingFirstStreamBeat` is true during a new page (`handleSend`) or page regeneration (`handleRegenerateCurrentPage`).
2. Reset `streamingTurn` and `thinkingExpanded` immediately upon submitting `handleSend` and `handleRegenerateCurrentPage` (before `turn_started` arrives, e.g., during SPreset request preparation) so the new page shows live stage status and opens fresh thinking only when the current turn emits its own reasoning deltas.

### Affected Surfaces
- `elaina-rs/Web/src/UI/Theater/TheaterWindow.tsx`
- `Startup/elaina-tauri-debug.exe`

### Result Record
- **Verification Results**:
  - `npm --prefix Web run build` (`tsc` + 14 gates + `vite build` `3.45s`): **PASSED**.
  - `node Web/scripts/check-theater-stage.mjs`: **PASSED**.
- **Startup Sync Result**:
  - Debug: `Startup/elaina-tauri-debug.exe` (`57.7 MB`, SHA-256 `79D2D495B190DA384D2F98DB805705E90EFA6CD00FC33844DF32A7FA57990ABB`, deployed via `deploy-debug.ps1 -NoRestart -SkipWeb` in `9s`).
  - Release: Not yet rebuilt (awaiting user verification in Debug).
- **Problems Encountered**: None.
- **Commit**: Pending workspace commit.

---

## Wave 1–3 Unified Roadmap: Multi-Key Provider Pool, Preset/Protocol/Backend Hardening, Frontend Fidelity, `tavern_helper` Script Host & Dual-Stage Theater UI

### Wave 1 Scope & Goals
1. **Multi-Key Provider Pool per URL (`config.rs`, `providers/{key_pool,openai_compat_client,client_factory,model_catalog,image_generation,deepseek_search}.rs`, `Web/src/Service/tts.ts`, `Web/src/UI/Settings/{SettingsTabGeneral,ProviderSetupWindow}.tsx`)**:
   - Add `api_keys: Vec<String>` and `api_key_strategy: ApiKeyRotationStrategy` (`failover` default, `round_robin`) to `ProviderConfig` with `env_expand` and 100% backward compatibility for existing single-key `setting.yaml`.
   - Implement process-wide `key_pool` tracking round-robin cursors and per-key cooldowns (`429` 60s, `401/402/403` 600s, auth errors), automatic header-phase failover retry without retrying non-key `400/404/422` errors, and full-pool secret redaction.
   - Support multi-key pool across chat/streaming/embeddings (`OpenAiCompatClient`), model catalog refresh, image generation, and DeepSeek search.
   - Add Settings UI for adding/removing backup keys, line-by-line batch paste, and selecting `failover` vs `round_robin`.
2. **Model Protocol, Pure Preset Contract & SPreset Real Context (`protocol.rs`, `protocol/streaming.rs`, `openai_stream.rs`, `helpers.rs`, `prompt_assembler.rs`, `preset_importer.rs`, `turn_engine.rs`, `presetRuntime.ts`, `TheaterWindow.tsx`)**:
   - Fix `protocol.rs`: emit `"includeThoughts": true` in Gemini/Vertex `thinkingConfig`; preserve `top_k` when `is_gemini_relay == true`; add SillyTavern Prompt Post-Processing strategies (`Native`, `MergeSameRole`, `SemiStrict`, `StrictAlternating`, `SingleUser`) and preserve Gemini `TOOL_CALLS`/`FUNCTION_CALL` finish reasons + OpenAI Responses reasoning summaries.
   - Fix `protocol/streaming.rs` & `openai_stream.rs`: emit buffered `ReasoningDelta`/`ContentDelta`/`Usage` before returning truncation error; tolerate Vertex `FINISH_REASON_UNSPECIFIED`; read `delta["reasoning"]` & `message["reasoning"]`; handle usage-only final SSE chunks and indexless tool calls.
   - Fix `helpers.rs` & `prompt_assembler.rs` & `turn_engine.rs`: use `turn.raw_output` (fallback to `display_text`) in `turns_to_history_pairs` for external presets so depth-scoped `promptOnly` regexes match raw protocol tags; add Pure Preset mode (skipping host auto-pruning/auto-summary/typography injection for external imported presets); strip `<think>` blocks BEFORE `apply_mvu_update_if_present` & `extract_and_apply_memory_table_updates` in `commit_send_turn_output`.
   - Fix `presetRuntime.ts` & `TheaterWindow.tsx`: hydrate real `chat`, persistent `session.chatMetadata`, `chatCompletionSettings` (`prompts`/`prompt_order`), `getVariables`, and `getChatMessages` into SPreset `FinalRequestProcessing` / `OutputPreprocessing` and persist `chatMetadata` mutations back to `TheaterSession`.
3. **Rust Core P0 Stability & Security Fixes (`theater/mod.rs`, `theater/models.rs`, `theater_bridge.rs`, `turn_engine.rs`, `asset_updater.rs`)**:
   - Fix `mark_catalog_dirty` vs `save_catalog` disk overwrite race (bump dirty version inside `save_catalog` and verify dirty version before stale snapshot write).
   - Fix `chat`-scope `variables.batch` synchronization to active leaf `story_node.variables` so `rebuild_active_turns()` never wipes it; persist turn-time `global_vars` and merge rather than clobber concurrent `global_vars` edits.
   - Fix `parse_floor_range_indices` negative indices (`"-1"`, `"-3--1"`), `messages.batch` `swipe_id` precedence & `session.greeting_index` update, and `lorebook.batch` explicit-name resolution / embedded-card `delete_entries` fallback.
   - Fix gallery downloader: percent-decode UTF-8 filenames safely before truncation, sanitize Windows reserved device names, use unique per-task `.elaina_part` temp paths with error cleanup, align extensionless cache lookup, and fix Windows `open_card_gallery_dir` path normalization.
   - Fix SSRF IPv6 bracketed literal bypass (`"[::1]"`) and bounded streaming body read in `fetch_remote_bytes_ssrf_safe`.

### Wave 2 Scope & Goals
1. **Tavern Frontend HTML Fidelity & Security (`tavernCompatPipeline.ts`, `TheaterLightShadowWidget.tsx`, `TavernCompatRenderer.tsx`, `TheaterStyledRun.tsx`)**:
   - Fix Shadow DOM XSS: inject sanitized CSS via `document.createElement("style"); el.textContent = css` and multi-pass sanitize `javascript:`/`on*` + font-CDN `@import` whitelist.
   - Preserve styled inline/block HTML (`<details>`, `<summary>`, styled `<div>`/`<span>`/`<table>`) in `tavern_compat` without stripping tags or mutating author colors via `adaptColorForParchment`.
   - Fix `tavernCompatPipeline` `{{match}}` expansion on widget replacements and preserve matches beyond cap instead of erasing them.
2. **Sandbox Viewport/Flow Height, 6–8 Iframe Budget, 25 MiB Proxy Cache & Frontend P0/P1 Fixes (`Sandbox/host.ts`, `Sandbox/tavernBridge.ts`, `TheaterHtmlWidget.tsx`, `sandbox_protocol.rs`, `TheaterGalleryModal.tsx`, `TheaterWindow.tsx`)**:
   - Distinguish fixed-viewport `100vh` cards vs auto-height flow cards and stop `+4px` infinite growth loops.
   - Raise desktop concurrent sandbox iframe budget to 6; raise `sandbox_protocol.rs` proxy limit to 25 MiB / 25s with disk cache + retry placeholder instead of `display: none`.
   - Fix `variables_updated` 3x loop & in-flight clobber, wire `onGlobalVarsUpdated` on all 4 widget mounts, forward cross-iframe custom events, soften circuit breaker false positives, fix gallery/auto-cache card-switch races, Esc double-close, Lightbox live refresh, worldbook tooltip scroll-dismiss, and modal hotkey guards.

### Wave 3 Scope & Goals
1. **`extensions.tavern_helper` Script Host & Extended Macros (`chara_card.rs`, `preset_importer.rs`, `cbs.rs`, `regex_engine.rs`, `Sandbox/sessionScriptHost.ts`)**:
   - Retain `extensions.tavern_helper` scripts in `CharacterCard` and `TheaterPreset`, mount them in an isolated hidden sandbox host with structured panel slots & RPC, and add `{{xbgetvar}}`/`{{xbsetvar}}`/`{{format_message_variable}}`/`{{lastMessage}}`/`{{lastUserMessage}}` + regex `trimStrings`.
2. **Dual-Stage Theater UI Decoupling & Preset Tuning Drawer (`TheaterWindow.tsx` split into `StorybookStage` + `CanvasStreamStage` + `TheaterPresetDrawer`)**:
   - Separate Sunlit Parchment Storybook mode from zero-chrome continuous-stream Canvas mode with auto chrome de-duplication and a top-bar Preset Tuning Drawer to toggle individual preset prompt entries.

### Verification Plan
- After Wave 1+2 checkpoint: `cargo test -p elaina-core`, `cargo check --workspace`, `npm --prefix Web run build`, `check-theater-stage.mjs`, `check-theater-compat-runtime.mjs`, and Debug Startup deploy (`deploy-debug.ps1`).
- After Wave 3 + Odysseia `ST-Prompt-Template` / `TavernHelper` parity: full Rust + Web + Playwright regression suite and final Debug Startup deploy.

### Result Record (Waves 1–3 + Odysseia Ecosystem Parity)
- **Changed**:
  - **Wave 1 (Multi-Key Pool, Protocol, Pure Preset Contract, SPreset Context & Rust P0 Stability)**:
    - `crates/core/src/infra/providers/key_pool.rs`, `config.rs`, `client_factory.rs`, `openai_compat_client.rs`, `model_catalog.rs`, `image_generation.rs`, `deepseek_search.rs`, `Web/src/UI/Settings/ProviderKeyPoolEditor.tsx`: per-URL multi-key pool (`failover` + `round_robin`), cooldowns (`429->60s`, `401/402/403->600s`, `503->20s`), header-phase failover without retrying `400/404/422`, full-pool secret redaction, and batch-paste Settings UI.
    - `protocol.rs`, `protocol/streaming.rs`, `openai_stream.rs`, `preset_importer.rs`, `prompt_assembler.rs`, `helpers.rs`, `turn_engine.rs`, `presetRuntime.ts`, `TheaterWindow.tsx`: Gemini/Vertex `"includeThoughts": true`, `top_k` preserved on `is_gemini_relay`, OpenAI Responses reasoning summaries, `RoleMergeStrategy::SingleUser` + `prompt_post_processing` mapping, `<think>`-stripped `raw_output` history & Pure Preset mode for external presets, real `chat`/`chatMetadata`(persisted)/`chatCompletionSettings`/`getVariables` in SPreset runtime, and `<think>` stripping before MVU/memory-table extraction.
    - `theater/mod.rs`, `theater_bridge.rs`, `asset_updater.rs`: fixed `mark_catalog_dirty` vs `save_catalog` race, bracketed IPv6 SSRF & bounded reads, negative floor ranges, `chat`-scope `story_node.variables` sync, `swipe_id` precedence, `lorebook.batch` explicit-name & embedded-card fallback, and Windows gallery path/filename sanitization.
  - **Wave 2 (Frontend HTML Fidelity, Sandbox Lifecycle & P0/P1 Fixes)**:
    - `TheaterLightShadowWidget.tsx`, `tavernCompatPipeline.ts`, `TavernCompatRenderer.tsx`, `Sandbox/host.ts`, `Sandbox/tavernBridge.ts`, `TheaterHtmlWidget.tsx`, `sandbox_protocol.rs`, `TheaterGalleryModal.tsx`, `TheaterStyledRun.tsx`, `cardGallery.ts`, `TheaterWindow.tsx`: fixed Shadow DOM XSS (`styleEl.textContent` + multi-pass scrub), promoted styled `<details>`/`<table>`/`<div>` light HTML to static Shadow DOM without stripping tags or recoloring, removed `+4px` growth loop, raised desktop iframe budget to `6`, raised sandbox proxy to `25 MiB`/`25s`/`96 MiB` cache + retry placeholder, fixed `variables_updated` 3x loop & in-flight clobber, wired `onGlobalVarsUpdated` + cross-iframe custom event relay, softened circuit breaker, and fixed gallery/tooltip/Esc/turnId races.
  - **Wave 3 (`tavern_helper` Script Host, Extended Macros & Dual-Stage UI)**:
    - `cbs_macros.rs`, `codex.rs`, `character.rs`, `chara_card.rs`, `preset_importer.rs`, `card_workshop.rs`: retained `extensions.tavern_helper` scripts on cards & presets, added `xbgetvar`/`xbsetvar`/`xbgetglobalvar`/`xbsetglobalvar`/`hasvar`/`hasglobalvar` + default-arg `getvar`.
    - `TheaterSessionScriptHost.tsx`, `TheaterPresetTuningDrawer.tsx`, `TheaterCanvasStreamView.tsx`, `TheaterWindow.tsx`: isolated cross-origin session script host with shortcut button bar, continuous chat stream stage (`连续流`), top-bar Preset Tuning Drawer for toggling individual prompt entries, and auto chrome de-duplication.
  - **Odysseia (`ST-Prompt-Template` + `TavernHelper`) Full Parity Top-Off**:
    - `ejs_template.rs`, `prompt_assembler.rs`, `helpers.rs`: fixed `getwi(bookName, entryName)` to filter by worldbook name first (exact -> case-insensitive -> includes) before fallback, and expanded `_` with full Lodash collection/object/array/string/equality methods (`filter`, `map`, `find`, `pick`, `omit`, `uniqBy`, `sortBy`, `orderBy`, `groupBy`, `keyBy`, `sumBy`, `size`, `isEqual`, etc.).
    - `Web/src/Sandbox/ejsRuntime.ts`, `tavernBridge.ts`, `presetRuntime.ts`: exposed `window.EjsTemplate` (`evalTemplate`, `evalTemplateSync`, `render`, `prepareContext`, `getContext`) in both widget and SPreset sandboxes.
    - `tavernBridge.ts`, `types.ts`, `theaterBridgeHost.ts`, `theaterApi.ts`, `commandBus.ts`, `TheaterHtmlWidget.tsx`, `TheaterSessionScriptHost.tsx`, `theater_bridge.rs`, `dispatch.rs`: upgraded `playAudio`/`pauseAudio` (real channel-managed HTML5 Audio with unload cleanup), `getPreset`/`getPresetNames`/`getTavernRegexes` (live active preset & regex snapshot), `replaceScriptButtons` (live dynamic shortcut bar in `TheaterSessionScriptHost` firing both `<name>` and `button_clicked_<name>`), and `generateRaw` (real stateless backend LLM RPC `theater_bridge_generate_raw` without mutating story nodes).
- **Verified**:
  - `cargo test -p elaina-core --lib ejs_template`: **6 passed; 0 failed** (incl. `getwi_filters_by_worldbook_name_before_fallback`, `lodash_collection_and_object_helpers_work_in_ejs`).
  - `cargo test -p elaina-core --lib prompt_assembler`: **14 passed; 0 failed**.
  - `cargo test -p elaina-core --lib theater`: **29 passed; 0 failed**.
  - `cargo test -p elaina-core --lib key_pool`, `client_factory`, `config::document`, `protocol`, `openai_stream`, `asset_updater`, `cbs_macros`, `chara_card`, `preset_importer`, `card_workshop`: **ALL PASSED**.
  - `ELAINA_SKIP_WEB_BUILD=1 cargo check --workspace`: **PASSED** (0 errors).
  - `npm --prefix Web run build` (`tsc` + all 14 repository gates + `vite build`): **PASSED**.
  - `node Web/scripts/check-theater-stage.mjs`: **PASSED**.
  - `node Web/scripts/check-theater-compat-runtime.mjs` (Playwright Scenarios A–J): **PASSED**.
- **Startup Sync Result**:
  - Debug: `Startup/elaina-tauri-debug.exe` (`58.1 MB`, SHA-256 `D3C37C0A75ECEACE61CEC1B2F381A995BCE5CF23D68509600D4F7C42FCD7B368`, deployed via `deploy-debug.ps1 -NoRestart -SkipWeb`).
  - Release: Not rebuilt yet (routine builds stay Debug until user approves Release after interactive verification).
- **Remaining Unverified Boundary**:
  - Live interactive WebView2 visual/audio acceptance on real Odysseia cards (`extensions.tavern_helper` scripts, `generateRaw` live LLM call, `playAudio`, continuous stream scrolling, and multi-key live 429 failover against real upstream endpoints) awaits user testing in Debug.
- **Commit**: Pending user review / workspace commit.

---



---

## Odysseia & TavernCompat 6-Defect Fixup Pass (75 -> 95+ Parity)

### Scope & Goals
Address all 6 verified audit findings from code review of Waves 1–3:
1. **P0 Pre-Send `CHAT_COMPLETION_PROMPT_READY` Hook + Real `replacePreset` / `replaceTavernRegexes` Persistence**:
   - Allow `prepare_turn_request` to run even when `preset.spreset` is `None` (whenever enabled `tavern_helper.scripts` exist).
   - Add `elaina_sandbox_prompt_ready_request` / `response` round-trip so `TheaterSessionScriptHost` invokes `CHAT_COMPLETION_PROMPT_READY` listeners to modify `request.messages` (`eventData.chat`) prior to `sendTurn`.
   - Implement `preset.update` and `regex.update` sandbox RPCs backed by `TheaterManager::bridge_update_preset` and `bridge_update_regexes` so `replacePreset` / `updatePresetWith` / `replaceTavernRegexes` / `updateTavernRegexesWith` persist to `catalog` and refresh frontend state.
2. **P0 Per-Script Closure Isolation in `TheaterSessionScriptHost`**:
   - Eliminate shared `window.__elainaActiveScriptId` / `__elainaActiveScriptName` race condition by creating per-script scoped `TavernHelper` wrappers (`__elainaCreateScopedScriptBridge(scriptId, scriptName)`) passed into each script's IIFE closure.
3. **P1 Frontend `ejsRuntime.ts` Real `getwi` + Distinct `lastUserMessage` / `lastCharMessage`**:
   - Hydrate `lorebookEntries` (`{ book, name, content }`) into `SandboxSeedContext` and `PresetRuntimeContext`, implement worldbook-filtered `getwi(bookName, entryName)` (with nested EJS eval) in `ejsRuntime.ts`, and compute distinct `lastUserMessage` vs `lastCharMessage`.
4. **P1 Inline Styled HTML Fidelity & WebFont `@import` Sandbox Routing**:
   - Preserve inline styled HTML (`<span style/class>`, `<mark>`, `<ruby>`, etc.) in `tavern_compat` via Shadow DOM without tag stripping or `adaptColorForParchment` recoloring; route static light HTML containing `@import` font rules into isolated `elaina-sandbox` iframes (where `/proxy` handles external fonts without violating main-origin `check-release-gate`).
5. **P1 Pure Preset Cache Protection (`helpers.rs`)**:
   - Gate `effective_story_summary` and `history_rag_enabled` behind `preset.builtin` so external SillyTavern presets never suffer host-injected dynamic summary/RAG prefix cache busts.
6. **P2 Accurate Thinking Auto-Dedup & True Zero-Chrome Canvas Stage**:
   - Check post-regex rendered blocks/widgets (not pre-regex raw output) to auto-deduplicate `✦ 思绪折页`.
   - Strip parchment border/shadow, `font-serif`, Roman `CAPUT`, and tilted quill composer in `tavern_compat` Canvas mode (introducing a clean flat modern composer bar and neutral stream cards while keeping Storybook mode unchanged).

### Verification Plan
- `cargo test -p elaina-core --lib "ejs_template|prompt_assembler|theater"` + `ELAINA_SKIP_WEB_BUILD=1 cargo check --workspace`
- `npm --prefix elaina-rs/Web run build`, `check-theater-stage.mjs`, `check-theater-compat-runtime.mjs`
- `deploy-debug.ps1 -NoRestart -SkipWeb` and verify `Startup/elaina-tauri-debug.exe` SHA-256.

### Result Record (6-Defect Fixup Pass)
- **Changed**:
  - **#1 Pre-send `CHAT_COMPLETION_PROMPT_READY` + Real `replacePreset` / `replaceTavernRegexes` Persistence**:
    - `Sandbox/types.ts`, `Sandbox/host.ts`, `Sandbox/tavernBridge.ts`, `Service/theaterBridgeHost.ts`, `TheaterHtmlWidget.tsx`, `TheaterSessionScriptHost.tsx`, `TheaterWindow.tsx`: added `elaina_sandbox_prompt_ready_request` / `response` round-trip (`registerSessionPromptReadyInterceptor` / `dispatchSessionPromptReady`) wired into `runTurnWithSPreset` whenever enabled `tavern_helper.scripts` exist (even without SPreset), awaiting `CHAT_COMPLETION_PROMPT_READY` / `chat_completion_prompt_ready` listeners before `sendTurn`.
    - `crates/core/src/runtime/theater_bridge.rs`, `dispatch.rs`, `commandBus.ts`, `theaterApi.ts`, `theaterBridgeHost.ts`, `tavernBridge.ts`, `TheaterHtmlWidget.tsx`, `TheaterWindow.tsx`: implemented `preset.update` (`TheaterManager::bridge_update_preset`) and `regex.update` (`TheaterManager::bridge_update_regexes`) with immediate disk persistence and frontend `theaterSnapshot` refresh, plus unit test `bridge_update_preset_and_regexes_persist_to_catalog`.
  - **#2 Per-Script Closure Isolation (`scriptId` / `scriptName` Race Fix)**:
    - `Sandbox/tavernBridge.ts` (`__elainaCreateScopedScriptBridge` + `scriptButtonsById` Map) & `TheaterSessionScriptHost.tsx`: bound every script IIFE to its own lexical `TavernHelper`, `getScriptId`, `getScriptName`, `getScriptInfo`, `getScriptButtons`, and `replaceScriptButtons` closure instead of mutating shared `window.__elainaActiveScriptId`.
  - **#3 Frontend `ejsRuntime.ts` Real `getwi` + Distinct `lastUserMessage` / `lastCharMessage`**:
    - `Sandbox/ejsRuntime.ts`, `Sandbox/types.ts`, `Sandbox/tavernBridge.ts`, `Sandbox/presetRuntime.ts`, `TheaterHtmlWidget.tsx`, `turn_engine.rs`: hydrated `lorebookEntries` (`{ book, name, content }`) from card + active worldbooks into both widget & SPreset sandboxes, implemented worldbook-filtered `getwi(bookName, entryName)` with nested EJS evaluation (`depth <= 4`), and separated `lastUserMessage` vs `lastCharMessage` by scanning history backward on `is_user`.
  - **#4 Inline Styled HTML Fidelity & WebFont `@import` Sandbox Routing**:
    - `tavernCompatPipeline.ts`, `TheaterLightShadowWidget.tsx`, `TavernCompatRenderer.tsx`, `TheaterCanvasStreamView.tsx`: added `hasRichInlineStyledHtml` routing author-styled inline HTML (`<span style/class>`, `<mark>`, `<ruby>`, `<details>`, etc.) through `TheaterLightShadowWidget` (`preserveWhitespace`) without tag stripping or `adaptColorForParchment` recoloring; routed static HTML containing `@import` rules into isolated `elaina-sandbox` iframes so `/proxy` handles external WebFonts while keeping main-origin `check-release-gate` 100% clean.
  - **#5 Pure Preset Cache Protection (`helpers.rs`)**:
    - `crates/core/src/runtime/theater/helpers.rs`: gated `effective_story_summary` and `history_rag_enabled` behind `preset.builtin` so external SillyTavern presets are exempt from host `# 前情提要` and `history_rag` injections.
  - **#6 Post-Regex Thinking Auto-Dedup & True Zero-Chrome Canvas Stage**:
    - `TheaterWindow.tsx`, `TheaterFolio.css`, `TheaterCanvasStreamView.tsx`: evaluated `prepareTavernCompatPageContent` post-regex output to auto-deduplicate `✦ 思绪折页`; added `.tavern-canvas-stage` (borderless/no parchment shadow), switched `tavern_compat` Canvas mode to neutral sans (`font-sans`), replaced Roman `CAPUT` with `第 N / M 幕`, added flat un-tilted `.is-clean-modern` composer bar (hiding tilted deckle paper & SVG quill), and neutralized stream history cards.
- **Verified**:
  - `cargo test -p elaina-core --lib ejs_template`: **6 passed; 0 failed**.
  - `cargo test -p elaina-core --lib prompt_assembler`: **14 passed; 0 failed**.
  - `cargo test -p elaina-core --lib theater`: **30 passed; 0 failed** (incl. `bridge_update_preset_and_regexes_persist_to_catalog`).
  - `ELAINA_SKIP_WEB_BUILD=1 cargo check --workspace`: **PASSED**.
  - `npm --prefix Web run build` (`tsc` + all 14 gates + `vite build` `3.91s`), `check-theater-stage.mjs`, `check-theater-compat-runtime.mjs` (Scenarios A–J): **ALL PASSED**.
- **Startup Sync Result**:
  - Debug: `Startup/elaina-tauri-debug.exe` (`58.1 MB`, SHA-256 `E2CA9E5D9A1EE7B282568B147169CEDBE58A78D2A6B5A965C8E43A1D0CC703D5`, deployed via `deploy-debug.ps1 -NoRestart -SkipWeb`).
- **Remaining Unverified Boundary**:
  - Live desktop WebView2 interaction with real `TRANS-AM` / Odysseia multi-script cards (testing live `CHAT_COMPLETION_PROMPT_READY` prompt mutation, `replacePreset`/`replaceTavernRegexes` persistence across restarts, WebFont `@import` proxy rendering, and zero-chrome Canvas visual polish) awaits user trial in Debug.
- **Commit**: Pending user review / workspace commit.


---

## Sandbox Image Pipeline & Local Gallery Parity Fix (4 Image Blind Spots)

### Scope & Goals
Close the 4 verified broken-image gaps in `elaina-sandbox` JS/Vue/CSS frontend cards:
1. **Same-Origin Local Gallery Route (`/gallery`) + Sandbox Local Gallery Override**:
   - Add canonicalized, path-traversal-safe `TheaterManager::resolve_card_gallery_image_file` / `AppRuntime::resolve_theater_gallery_image_file` and serve `GET /gallery?card=<card_id>&path=<rel_path>` inside `crates/tauri/src/sandbox_protocol.rs`.
   - Pass active card `localGallery` lookup map (`cardId`, `byRelPath`, `byFileName`) into `SandboxSeedContext` and resolve matching external URLs & relative filenames to `/gallery?...` first inside `proxyRouter.ts` (`rewriteSandboxResourceUrl`).
2. **Anti-Hotlink `no-referrer` + CSS `url(...)` & Dynamic `MutationObserver` Rewriting**:
   - Add `<meta name="referrer" content="no-referrer" />` to `Web/sandbox/host.html`.
   - Rewrite `url(...)` inside `<style>` tags and inline `[style]` attributes via `rewriteCssUrls`.
   - Upgrade `Sandbox/host.ts` `MutationObserver` (watching `src` & `style` mutations and newly added DOM nodes) to rewrite dynamic Vue/JS `<img :src>` & `[style]` updates through local `/gallery` or `/proxy`, apply `no-referrer`, and bind idempotent click-to-retry fallback.
3. **Standard Desktop Browser `User-Agent` & `Accept` Header in `/proxy`**:
   - Replace `"ElainaSandboxProxy/1.0"` in `crates/tauri/src/sandbox_protocol.rs` with a standard desktop Chrome UA + `Accept: image/avif,image/webp,image/apng,image/svg+xml,image/*,*/*;q=0.8` (with zero `Referer` forwarding) to avoid Cloudflare/WAF 403 blocks on `catbox.moe` / `postimg.cc` / R2 hosts.
4. **Expand `{{char}}` & `{{user}}` Macros in Display Regex Replacements**:
   - Expand `{{char}}` and `{{user}}` (safely escaping `$`) alongside `{{match}}` in `tavernCompatPipeline.ts` so card display regex image paths containing `{{char}}` never request literal `%7B%7Bchar%7D%7D`.

### Verification Plan
- `cargo test -p elaina-core --lib theater` + `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-tauri --lib sandbox_protocol`
- `npm --prefix elaina-rs/Web run build`, `check-theater-stage.mjs`, `check-theater-compat-runtime.mjs`
- `deploy-debug.ps1 -NoRestart -SkipWeb` and verify `Startup/elaina-tauri-debug.exe` SHA-256.


### Result Record (Sandbox Image Pipeline Fix)
- **Changed**:
  - `crates/core/src/runtime/theater/mod.rs`, `crates/core/src/runtime/mod.rs`, `crates/core/src/runtime/theater/tests.rs`, `crates/tauri/src/sandbox_protocol.rs`:
    - Added canonicalized, path-traversal-hardened `TheaterManager::resolve_card_gallery_image_file` / `AppRuntime::resolve_theater_gallery_image_file` (with unit test coverage for valid gallery files, `../` traversal blocking, non-image blocking, and unknown card rejection).
    - Added same-origin `GET /gallery?card=<card_id>&path=<rel_path>` handler and extended image MIME types (`.jpg`/`.jpeg`/`.gif`/`.avif`) in `sandbox_protocol.rs`.
    - Replaced `"ElainaSandboxProxy/1.0"` with standard desktop Chrome `User-Agent` and added `Accept: image/avif,image/webp,image/apng,image/svg+xml,image/*,*/*;q=0.8` + `Accept-Language` headers without forwarding `Referer`.
  - `Web/sandbox/host.html`, `Web/src/Sandbox/{types,proxyRouter,host}.ts`, `Web/src/UI/Theater/{cardGallery.ts,TheaterHtmlWidget.tsx,TheaterWindow.tsx}`:
    - Added `<meta name="referrer" content="no-referrer" />` to `Web/sandbox/host.html`.
    - Added `SandboxLocalGalleryMap` to `SandboxSeedContext` and `resolveLocalGallerySandboxUrl` to `proxyRouter.ts`, rewriting both matching remote URLs and relative filenames to same-origin `/gallery?...` first.
    - Added `rewriteCssUrls` for `<style>` blocks and inline `[style]` attributes, plus dynamic `MutationObserver` media rewriting (`src` / `style` / newly inserted nodes) and idempotent click-to-retry placeholders in `Sandbox/host.ts` (including live upgrade on `elaina_sandbox_patch_state`).
  - `Web/src/UI/Theater/renderers/{tavernCompatPipeline.ts,TavernCompatRenderer.tsx,TheaterCanvasStreamView.tsx}` & `TheaterWindow.tsx`:
    - Expanded `{{char}}` and `{{user}}` (with `$` safely escaped) alongside `{{match}}` inside display regex replacements.
- **Verified**:
  - `cargo test -p elaina-core --lib theater`: **30 passed; 0 failed** (incl. `resolve_card_gallery_image_file` assertions).
  - `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-tauri --lib sandbox_protocol`: **PASSED**.
  - `ELAINA_SKIP_WEB_BUILD=1 cargo check --workspace`: **PASSED**.
  - `npm --prefix Web run build` (`tsc` + all 14 gates + `vite build` `3.35s`), `check-theater-stage.mjs`, `check-theater-compat-runtime.mjs` (Scenarios A–J): **ALL PASSED**.
- **Startup Sync Result**:
  - Debug: `Startup/elaina-tauri-debug.exe` (`58.1 MB`, SHA-256 `F60C7B1B2BE5BE22A354A32AC580CE6FE2AD89B60816BCBBAFF5F2C0BA428356`, deployed via `deploy-debug.ps1 -NoRestart -SkipWeb`).
- **Remaining Unverified Boundary**:
  - Live WebView2 rendering of real Vue/JS dynamic sprite cards with bound offline image packs, Cloudflare/catbox/postimg remote images, CSS background images, and `{{char}}`-macro display regexes awaits interactive check in Debug.
- **Commit**: Pending user review / workspace commit.


---

## Micro-Polish Pass: Legacy Card Script Auto-Backfill, Display Regex Depth/trimStrings, & Disk Proxy Cache

### Scope & Goals
1. **One-Time Silent `tavern_helper` Backfill for Existing Cards (`theater/mod.rs`)**:
   - On catalog load (guarded by `.tavern_helper_backfill_v1.done`), scan existing cards with empty `tavern_helper_scripts` whose original PNG exists in `Data/Theater/avatars/`, decode `extensions.tavern_helper` from PNG metadata, and persist back to card JSONs automatically.
2. **Frontend Display Regex `minDepth`/`maxDepth` & Per-Match `trimStrings` Parity (`regex_engine.rs`, `tavernCompatPipeline.ts`, `TavernCompatRenderer.tsx`, `TheaterCanvasStreamView.tsx`, `TheaterWindow.tsx`)**:
   - Pass accurate `floorDepth` (`0` for latest floor, `>= 1` for history/stream floors) to `prepareTavernCompatPageContent` and honor `minDepth` / `maxDepth`.
   - Align both backend `regex_engine.rs` and frontend `tavernCompatPipeline.ts` so `trimStrings` strips tokens strictly from matched captures (`$&` / `$1..$n`) before substitution rather than globally across the entire message.
3. **Local Gallery `fetch`/`XHR` + `.svg` Scan + Persistent Proxy Disk Cache (`proxyRouter.ts`, `theater/mod.rs`, `sandbox_protocol.rs`)**:
   - Include `rewritten.localGallery` in `window.fetch` and `XMLHttpRequest.prototype.open` interception in `proxyRouter.ts`.
   - Include `"svg"` in `list_card_gallery_files` directory scan in `theater/mod.rs`.
   - Back `SandboxProxyCache` with bounded persistent disk storage under `Data/Theater/proxy_cache/` (SHA-256 keyed, 256 MiB cap, cleaned on purge).


### Result Record (Micro-Polish Pass)
- **Changed**:
  - `crates/core/src/runtime/theater/{mod,tests}.rs`: added one-time silent `backfill_card_tavern_helper_scripts_from_avatars` (guarded by `.tavern_helper_backfill_v1.done`, scanning both `Avatars/` and `avatars/` for `.png`/`.webp`/`.jpg` plus `card.avatar_path`) to recover `extensions.tavern_helper` scripts for all previously imported cards; added `"svg"` to `list_card_gallery_files` scan; added unit test `legacy_cards_backfill_tavern_helper_scripts_from_archived_avatar_png`.
  - `crates/core/src/service/performance/regex_engine.rs`: refactored `trim_strings` to strip tokens strictly inside matched captures (`$&` / `$1..$n`) before substitution across `Linear`, `Fancy`, and `BoaJs` paths; added unit test `trim_strings_only_strip_matched_captures_without_corrupting_outer_prose`.
  - `Web/src/UI/Theater/renderers/{tavernCompatPipeline.ts,TavernCompatRenderer.tsx,TheaterCanvasStreamView.tsx}` & `TheaterWindow.tsx`: added `floorDepth` propagation (`0` for newest floor, `>= 1` for historical/stream floors), enforced `minDepth`/`maxDepth`, and implemented per-match capture `trimStrings`.
  - `Web/src/Sandbox/proxyRouter.ts`: included `rewritten.localGallery` in `window.fetch` and `XMLHttpRequest.prototype.open` interception.
  - `crates/tauri/src/sandbox_protocol.rs`: added bounded persistent disk backing (`Data/Theater/proxy_cache/`, 256 MiB cap, 7-day TTL, cleaned on `purge`) to `SandboxProxyCache` + unit test `proxy_disk_cache_persists_across_restarts_and_purges_cleanly`.
- **Verified**:
  - `cargo test -p elaina-core --lib regex_engine`: **PASSED** (incl. `trim_strings_only_strip_matched_captures_without_corrupting_outer_prose`).
  - `cargo test -p elaina-core --lib theater`: **31 passed; 0 failed** (incl. `legacy_cards_backfill_tavern_helper_scripts_from_archived_avatar_png`).
  - `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-tauri --lib sandbox_protocol`: **6 passed; 0 failed** (incl. `proxy_disk_cache_persists_across_restarts_and_purges_cleanly`).
  - `ELAINA_SKIP_WEB_BUILD=1 cargo check --workspace`: **PASSED**.
  - `npm --prefix Web run build` (`tsc` + all 14 gates + `vite build` `2.25s`), `check-theater-stage.mjs`, `check-theater-compat-runtime.mjs` (Scenarios A–J): **ALL PASSED**.
- **Startup Sync Result**:
  - Debug: `Startup/elaina-tauri-debug.exe` (`58.2 MB`, SHA-256 `46A3349F3EA70F87679538A27E690ACB96FC5BD93515EA37185F59EB3704D7C0`, deployed via `deploy-debug.ps1 -NoRestart -SkipWeb`).
- **Remaining Unverified Boundary**:
  - Interactive Debug trial on your real 63-card library (verifying first-open silent backfill log, `TRANS-AM` re-import, live `minDepth`/`maxDepth` display regexes, and disk proxy cache persistence across app restarts).
- **Commit**: Pending user review / workspace commit.


---

## Performance & Stability Hardening Wave (All 7 Audited Bottlenecks)

### Scope & Goals
Address all 7 performance and stability findings across frontend React rendering, WebView2 heap, cross-origin sandbox IPC, HTTP/2 connection pooling, disk I/O, lock contention, and streaming complexity:
1. **[P0] Eliminate 31 FPS Streaming `React.memo` Breakage (`TheaterWindow.tsx`, `TheaterCanvasStreamView.tsx`)**:
   - Memoize `sessionHelperScripts`, `streamHistoryPages`, `preparedActiveTavernPage`, and all callbacks passed to `<TheaterSessionScriptHost>`, `<TheaterCanvasStreamHistory>`, and `<TavernCompatRenderer>`.
   - Extract per-floor `React.memo` child `TheaterCanvasStreamFloorCard` in `TheaterCanvasStreamView.tsx` so streaming tokens on the latest floor cause 0 re-renders and 0 regex evaluations on historical floors.
   - Deduplicate `prepareTavernCompatPageContent` between thinking auto-dedup and `<TavernCompatRenderer>`.
2. **[P0] Eliminate Double Prompt Assembly on `prepareTurn` -> `sendTurn` (`turn_engine.rs`, `theater/mod.rs`, `theater/models.rs`, `TheaterWindow.tsx`)**:
   - Cache the assembled prompt, variables, lorebook state, and metadata under a bounded 60s single-use `prepare_token` inside `TheaterManager`, and reuse it inside `send_turn_with_override` / `continue_node_with_override` instead of re-running E5 retrieval, Boa EJS VM, and depth regexes twice (also preventing double side-effects like `incvar`).
3. **[P0] Lock-Free HTTP/2 `/proxy` Client, Async Disk I/O, Unique Temp Writes & Singleflight (`sandbox_protocol.rs`)**:
   - Implement a custom `reqwest::dns::Resolve` (`SsrfSafeDnsResolver`) that enforces public-IP SSRF checks inside a single globally shared `reqwest::Client`, restoring HTTP/2 multiplexing and Keep-Alive without relaxing SSRF protection.
   - Offload disk cache reads/writes/evictions to `tokio::task::spawn_blocking`, track `disk_total_bytes` in memory (avoiding per-write `read_dir` full scans), use unique atomic `.tmp` filenames per write (eliminating Windows sharing violations), and deduplicate concurrent upstream fetches for identical URLs via in-flight singleflight coalescing.
4. **[P1] Raise WebView2 V8 Heap Limit (`tauri.conf.json`)**:
   - Raise `--js-flags=--max-old-space-size` from `768` to `1536` to prevent multi-sandbox OOM white screens on large card libraries.
5. **[P1] Fix `pendingPromptReadyRef` Timeout Cleanup & Incremental Sandbox State Patch (`TheaterHtmlWidget.tsx`, `theaterBridgeHost.ts`, `Sandbox/types.ts`, `Sandbox/host.ts`, `Sandbox/tavernBridge.ts`)**:
   - Clean up timeout timers and `pendingPromptReadyRef` entries bidirectionally on both resolve and timeout.
   - Send lightweight incremental state patches (`statData`, `variables`, `globalVars`, `chatMessages`, `currentMessageId`, `lastMessageId`, `stageTheme`, `localGallery` only when changed) instead of cloning full `lorebookEntries` / `activePreset` / `tavernRegexes` across all mounted iframes on every variable change.
6. **[P1] Provider HTTP Client Pool Caching & Lock-Free `/gallery` Path Index (`client_factory.rs`, `theater/mod.rs`)**:
   - Cache `HashMap<String, Arc<dyn LlmClient>>` by provider configuration fingerprint inside `build_clients` so every turn / `generateRaw` reuses live HTTP/2/TLS connections instead of paying 150–400ms TLS handshakes.
   - Maintain a lightweight `RwLock<BTreeMap<String, PathBuf>>` mirror of effective card gallery directories so `/gallery` requests never contend with `lock_catalog()` during debounced catalog saves.
7. **[P1] $O(N)$ Streaming Preview Extraction for Long Replies (`turn_engine.rs`)**:
   - Cache the closed `</think>` / `</think_nya>` byte boundary during streaming so 32ms preview updates slice and clean only the prose tail instead of re-running full-text multi-pass regexes over 15k+ character buffers.

### Verification Plan
- `cargo test -p elaina-core --lib "client_factory|regex_engine|prompt_assembler|theater"`
- `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-tauri --lib sandbox_protocol`
- `ELAINA_SKIP_WEB_BUILD=1 cargo check --workspace`
- `npm --prefix elaina-rs/Web run build`, `check-theater-stage.mjs`, `check-theater-compat-runtime.mjs`
- `deploy-debug.ps1 -NoRestart -SkipWeb` and verify `Startup/elaina-tauri-debug.exe` SHA-256.


### Result Record (Performance & Stability Hardening Wave)
- **Changed**:
  - **#1 (P0) 31 FPS Streaming `React.memo` Stabilization & Single-Pass Regex**:
    - `Web/src/UI/Theater/TheaterWindow.tsx`: memoized `sessionHelperScripts`, `streamHistoryPages`, `preparedActiveTavernPage`, `hasPresetManagedThinkingUi`, and all 12 widget/stream callbacks; passed `precomputedPage={preparedActiveTavernPage}` to `<TavernCompatRenderer>` to eliminate duplicate display regex execution.
    - `Web/src/UI/Theater/renderers/TheaterCanvasStreamView.tsx`: extracted per-floor `React.memo` child `TheaterCanvasStreamFloorCard` so streaming updates on the active floor execute 0 re-renders and 0 regexes on historical floors.
  - **#2 (P0) Single-Pass `prepare_token` Reuse**:
    - `crates/core/src/runtime/theater/{models,mod,turn_engine}.rs`, `Web/src/Service/{commandBus,theaterApi}.ts`, `TheaterWindow.tsx`: cached `CachedPreparedTurn` (60s TTL, max 16 entries) in `TheaterManager::prepared_turns` under `prepareToken`; `send_turn_with_override` & `continue_node_with_override` consume the cached assembly/vars/lorebook state and skip redundant `build_turn_assembly` (eliminating double E5/Boa EJS/depth-regex execution and duplicate `incvar` side effects).
  - **#3 (P0) HTTP/2 Custom SSRF DNS Proxy Client, Async Disk I/O, Unique Temp Writes & Singleflight**:
    - `crates/tauri/src/sandbox_protocol.rs`: added `SsrfSafeDnsResolver` (`reqwest::dns::Resolve` enforcing `is_public_ip`) mounted on a single shared HTTP/2 `shared_proxy_http_client()`; offloaded disk cache reads/writes to `tokio::task::spawn_blocking`, tracked `disk_total_bytes` via `AtomicU64` (avoiding per-write `read_dir`), used unique `.{nonce}.tmp` filenames to eliminate Windows sharing violations, and added per-URL `in_flight` Singleflight coalescing.
  - **#4 (P1) WebView2 V8 Heap Limit Raised to 1536MB**:
    - `crates/tauri/tauri.conf.json` & `crates/tauri/src/window_manager.rs`: aligned `--js-flags=--max-old-space-size=1536` across main and managed app WebView windows (satisfying `check:window-shell`).
  - **#5 (P1) `pendingPromptReady` Timeout Cleanup & Incremental Sandbox State Patch**:
    - `Web/src/Service/theaterBridgeHost.ts`, `Web/src/UI/Theater/TheaterHtmlWidget.tsx`, `Web/src/Sandbox/{types,host,tavernBridge}.ts`: cleared `setTimeout` handles bidirectionally on resolve/timeout/unmount; split `elaina_sandbox_patch_state` into light `partial: true` patches (`statData`, `variables`, `globalVars`, `chatMessages`, `currentMessageId`, `lastMessageId`, `stageTheme`) when static heavy payloads (`lorebookEntries`, `activePreset`, `tavernRegexes`, `localGallery`) are unchanged.
  - **#6 (P1) Cached Provider Client Map & Lock-Free `/gallery` Path Index**:
    - `crates/core/src/infra/providers/client_factory.rs`: cached `HashMap<String, OpenAiCompatClient>` by config fingerprint (reusing `shared_http_client()` HTTP/2 pool without rebuilding provider metadata every turn).
    - `crates/core/src/runtime/theater/mod.rs`: added `gallery_dir_index: RwLock<BTreeMap<String, PathBuf>>` synced on load/import/delete/bind so `/gallery` requests never contend with `lock_catalog()`.
  - **#7 (P1) $O(N)$ Streaming Preview Extraction**:
    - `crates/core/src/service/performance/{prompt_assembler,mod}.rs` & `turn_engine.rs`: added `StreamPreviewState` caching the closed leading `</think>` / `</think_nya>` byte boundary during streaming so 32ms ticks only slice and strip control tags on the post-thinking prose tail.
- **Verified**:
  - `cargo test -p elaina-core --lib client_factory`: **PASSED**.
  - `cargo test -p elaina-core --lib prompt_assembler`: **14 passed; 0 failed**.
  - `cargo test -p elaina-core --lib theater`: **31 passed; 0 failed**.
  - `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-tauri --lib sandbox_protocol`: **6 passed; 0 failed**.
  - `ELAINA_SKIP_WEB_BUILD=1 cargo check --workspace`: **PASSED**.
  - `npm --prefix Web run build` (`tsc` + all 14 gates incl. `check:window-shell` + `vite build`), `check-theater-stage.mjs`, `check-theater-compat-runtime.mjs` (Playwright Scenarios A–J): **ALL PASSED**.
- **Startup Sync Result**:
  - Debug: `Startup/elaina-tauri-debug.exe` (`58.4 MB`, SHA-256 `5EBFB75BF23AA5BDB1EE2FADF141E01A8B0D26D9EC0141579F804CC8B8F65DB0`, deployed via `deploy-debug.ps1 -NoRestart -SkipWeb`).
- **Remaining Unverified Boundary**:
  - Real-world 31 FPS streaming CPU/memory profile, HTTP/2 multi-image concurrency against `catbox`/`postimg`, and long-session memory stability await interactive measurement in the live Debug build; lightweight `CardSummary` pagination for shelves remains optional future work if 63+ card memory footprint is still noticeable.
- **Commit**: Pending user review / workspace commit.


---

## Performance & Stability Edge-Case Fixup Pass (3 Audit Findings)

### Scope & Goals
Close the 3 concurrency/cache/index edge cases identified during line-by-line review of the Performance & Stability Hardening Wave:
1. **`sandbox_protocol.rs` Singleflight Lost-Wakeup Race**:
   - Replace stateless `Arc<tokio::sync::Notify>` in `SandboxProxyCache::in_flight` with stateful `Arc<tokio::sync::watch::Sender<bool>>` (`watch::channel(false)` -> `send(true)` on `InFlightGuard::drop`), checking `!*tx.borrow()` before coalescing and `Arc::ptr_eq` before removal. Guarantees zero lost wakeups (eliminating the 17s timeout window) and zero spin/remove races.
2. **`client_factory.rs` In-Place `model_parameters` Cache Invalidation**:
   - Replace `p.model_parameters.len().hash(&mut hasher)` with sorted `(model_name, serde_json::to_string(params))` hashing so in-place edits to per-model `max_tokens` / `timeout_seconds` / `temperature` immediately invalidate `build_clients` cache.
3. **`theater/mod.rs` Unified `gallery_dir_index` Synchronization**:
   - Call `self.sync_gallery_dir_index(catalog)` centrally inside `save_catalog` so `delete_card` (and every future catalog mutation) immediately evicts deleted cards from the lock-free `/gallery` index.

### Verification Plan
- Add deterministic unit tests for all 3 fixes (`sandbox_protocol`, `client_factory`, `theater`).
- `cargo test -p elaina-core --lib client_factory`
- `cargo test -p elaina-core --lib theater`
- `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-tauri --lib sandbox_protocol`
- `ELAINA_SKIP_WEB_BUILD=1 cargo check --workspace`
- Sync Debug executable via `deploy-debug.ps1 -NoRestart -SkipWeb` and verify SHA-256.

### Result Record (Edge-Case Fixup Pass)
- **Changed**:
  - `crates/tauri/src/sandbox_protocol.rs`: replaced `Arc<tokio::sync::Notify>` in `SandboxProxyCache::in_flight` with stateful `Arc<tokio::sync::watch::Sender<bool>>` (`watch::channel(false)` -> `send(true)` on `InFlightGuard::drop`), coalescing only onto entries where `!*tx.borrow()` and guarding removal with `Arc::ptr_eq`; added unit test `singleflight_watch_does_not_lose_wakeup_if_leader_finishes_before_await`.
  - `crates/core/src/infra/providers/client_factory.rs`: updated `config_clients_fingerprint` to hash sorted `(model_name, serde_json::to_string(params))` instead of `model_parameters.len()`; added unit test `build_clients_invalidates_cache_on_in_place_model_parameter_edit`.
  - `crates/core/src/runtime/theater/{mod,tests}.rs`: centralized `self.sync_gallery_dir_index(catalog)` inside `save_catalog` (covering `delete_card`, `import_card_bytes`, `set_card_gallery_dir`, and all future catalog mutations); added unit test `delete_card_evicts_gallery_dir_index_immediately`.
- **Verified**:
  - `cargo test -p elaina-core --lib client_factory`: **3 passed; 0 failed**.
  - `cargo test -p elaina-core --lib theater`: **32 passed; 0 failed**.
  - `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-tauri --lib sandbox_protocol`: **7 passed; 0 failed**.
  - `ELAINA_SKIP_WEB_BUILD=1 cargo check --workspace`: **PASSED**.
- **Startup Sync Result**:
  - Debug: `Startup/elaina-tauri-debug.exe` (`58.4 MB`, SHA-256 `487B993E15C502F2270727C941F213AFB1FDDA2D18A211EBFC4EAE5F15BB19A3`, deployed via `deploy-debug.ps1 -NoRestart -SkipWeb`).
- **Remaining Unverified Boundary**:
  - Live Debug playtesting on the 63-card library and formal Release build await user confirmation.
- **Commit**: Pending user review / workspace commit.


---

## Theater Display Hygiene + Model Pipeline, KV Cache, Budget & Memory Optimization Wave

### Scope & Goals
1. **Theater Display & Typography Fixes (`Web/src/UI/Theater/**`, `Web/src/Sandbox/host.ts`)**:
   - Eliminate unexplained leading vertical whitespace between the thinking fold and first prose paragraph.
   - Strip leaked custom variable-update tags (e.g., `<GlobalUpdateVariable_nsfw_body>...</GlobalUpdateVariable_nsfw_body>` and `<*UpdateVariable*>`) from rendered prose.
   - Restore the user's artistic/literary serif font stack for prose in `tavern_compat` mode while keeping embedded card HTML widgets isolated.
   - Make broken-image retry UI compact on tiny/circular avatars (`<= 64px`) inside `Sandbox/host.ts`.
2. **KV Cache & Protocol / Request Budget Hardening (`protocol.rs`, `request_budget.rs`, `openai_compat_client.rs`, `preset_importer.rs`, `codex.rs`)**:
   - Add `cache_control: {"type": "ephemeral"}` breakpoints for `Api::Anthropic` (last tool, system block end, and history boundary) so Claude requests achieve high KV cache hits.
   - Fix `request_budget.rs` fallback from raw UTF-8 byte length to cached `o200k_base` BPE for unknown models, and prevent silent pruning of Theater `pre_history` `user`/`assistant` preset anchor pairs; lift `preset_importer.rs` `240_000` char hard cap.
   - Add `Api::OpenaiChat` cross-model safety guardrails (`claude` temperature `<= 1.0`; `deepseek` safe `max_tokens` and temperature `<= 1.5`) and `repetition_penalty` (`rep_pen`) / `min_p` import & passthrough.
   - Default imported/external worldbooks `use_semantic` to `false`.
3. **Worldbook Retrieval, Stride Eviction & CoT/MVU Hygiene (`lorebook.rs`, `lorebook_retriever.rs`, `prompt_assembler.rs`, `mvu_engine.rs`)**:
   - Make card/imported worldbooks strictly deterministic keyword/regex/recursive by default; gate E5 semantic fallback behind explicit opt-in with `>= 0.80` threshold ranked strictly after keyword hits; support optional green-light `@D1/@D2` tail sinking to preserve static top `System` prefix.
   - Replace 1-turn sliding eviction with Stride Eviction (evicting 6–8 turns in batch with ~15–20% headroom, anchored to a persisted start node ID).
   - Extend `extract_thinking_blocks` for `<cot>` / `<*_cot>` and strip/process `<GlobalUpdateVariable*>` / `<*UpdateVariable*>` tags in `mvu_engine.rs` & `prompt_assembler.rs`, trimming leading blank lines cleanly.
4. **Runtime Chronicles, SPreset `extra`, Clean Continue & Memory Sidecar (`models.rs`, `mod.rs`, `helpers.rs`, `turn_engine.rs`, `memory_ops.rs`, `theater_bridge.rs`, `memory_table.rs`, `Web/src/Sandbox/presetRuntime.ts`)**:
   - Smoothly migrate legacy imported presets stuck at `lorebook_max_chars <= 4800` to `>= 24_000` (and `lorebook_max_entries <= 12` to `>= 32`).
   - Fix external-preset chronicle summary disconnect: inject active-branch chronicle summaries (and user summaries) safely at the history-start anchor whenever covered turns are hidden, even when `!preset.builtin`.
   - Persist `history_window_anchor_node_id` on `TheaterSession` for Stride Eviction; add smart status-block pruning fallback when external preset/card has no `promptOnly` regex.
   - Include current user turn in `st_chat` in `prepare_turn_request`, persist node-level `extra` (`TheaterStoryNode::extra`) across turns for SPreset diff ledgers (`Meowssiah`), and clean external-preset `Continue` to avoid tail-copying and host stage-tag pollution.
   - Branch-isolate `story_summary`, strip status blocks + use low temperature (`0.25`) in `summarize_session`, slim `Sidecar` auto-update to current 6-table snapshot + latest 1–2 turns, and forbid sensory/rhetorical copying in 6-table & chronicle summary prompts.

### Verification Plan
- Deterministic Rust unit tests across `elaina-core` (`protocol`, `request_budget`, `preset_importer`, `lorebook`, `prompt_assembler`, `mvu_engine`, `theater`) and `elaina-tauri`.
- `ELAINA_SKIP_WEB_BUILD=1 cargo check --workspace`
- `npm --prefix elaina-rs/Web run build` (`tsc` + 14 gates + `vite build`), `check-theater-stage.mjs`, `check-theater-compat-runtime.mjs`
- Sync `Startup/elaina-tauri-debug.exe` via `deploy-debug.ps1 -NoRestart -SkipWeb` and verify SHA-256.

### Result Record (Display Hygiene + Model Pipeline, KV Cache, Budget & Memory Wave)
- **Changed**:
  - **#1 Theater Display Hygiene, Serif Typography & Compact Avatar Retry (`Web/src/UI/Theater/{TheaterWindow.tsx,TheaterFolio.css,theaterRichText.ts}`, `Web/src/UI/Theater/renderers/{TavernCompatRenderer.tsx,tavernCompatPipeline.ts,TheaterCanvasStreamView.tsx,TheaterLightShadowWidget.tsx}`, `Web/src/Sandbox/host.ts`, `Web/scripts/check-theater-stage.mjs`)**:
    - Eliminated the leading blank vertical gap between `✦ 思绪折页` and first prose paragraph by stripping HTML comments (`<!-- ... -->`) before block splitting and trimming leading/trailing blank lines and empty line-break runs across `theaterRichText.ts`, `tavernCompatPipeline.ts`, and `TheaterLightShadowWidget.tsx`.
    - Added `stripRawVariableUpdateBlocks()` to strip closed and unclosed streaming `<*Update_?Variable*>` (including `<GlobalUpdateVariable_nsfw_body>`), `<*JSONPatch*>`, `<*StatusPlaceHolderImpl*/>`, and `<cot>`/`<*_cot>` tags, and routed `<cot>`/`<*_cot>` into `extractTheaterThinkingBlocks()`.
    - Restored `font-serif tracking-[0.02em]` / `var(--font-serif)` on narrative prose in `tavern_compat` Canvas mode while isolating embedded card widgets (`font-sans tracking-normal` wrapper + `:host` `var(--font-sans)`).
    - Added `isCompactImageBox()` in `Sandbox/host.ts` so failed `<= 64px` avatar images render a centered circular `↻` button (`data-elaina-sandbox-img-retry-compact="1"`, `title="加载失败，点击重试"`) instead of overflowing multi-line chips.
    - Added regression suite #20 to `Web/scripts/check-theater-stage.mjs`.
  - **#2 KV Cache, BPE Request Budget, Preset Importer & Cross-Model Guardrails (`crates/core/src/infra/providers/{openai_compat_client.rs,openai_compat_client/protocol.rs,openai_compat_client/protocol/tests.rs,openai_compat_client/request_budget.rs,openai_compat_client/request_budget/tests.rs}`, `crates/core/src/service/performance/preset_importer.rs`, `crates/core/src/domain/stage/codex.rs`)**:
    - Added Claude native `cache_control: {"type": "ephemeral"}` breakpoints in `Api::Anthropic` (non-empty `system` block, last `tool`, and history boundary `turns[turns.len().saturating_sub(3)]` when `turns.len() >= 3`), strictly enforcing `<= 4` total breakpoints.
    - Replaced `request_budget.rs` unknown-model `text.len()` fallback with `OnceLock`-cached `tiktoken_rs::o200k_base()` (falling back to `chars().count() / 2` only on `> 65_536` byte fields or BPE init failure); added `BudgetOptions { pre_budgeted }`, `OpenAiCompatClient::with_pre_budgeted_messages(bool)`, and `_protected`/`_pre_history` anchor protection (stripped before wire serialization).
    - Lifted `preset_importer.rs` `openai_max_context` cap from `240_000` to `3_000_000` chars (default `384_000`); defaulted `Worldbook.use_semantic` to `false` in `codex.rs` and `preset_importer.rs`; added `repetition_penalty` & `min_p` to `SamplingParams` with `rep_pen`/`min_p` import and relay-only passthrough (omitted on strict native OpenAI/Azure/Anthropic endpoints).
    - Added `Api::OpenaiChat` cross-model safety guardrails (`claude` `temperature <= 1.0`; `deepseek` `temperature <= 1.5` and `max_tokens`/`max_completion_tokens` clamped to `<= 32_768` for `reasoner`/`r1` or `<= 8_192` for standard chat).
  - **#3 Deterministic Worldbook, Stride Eviction & Backend CoT/MVU Hygiene (`crates/core/src/domain/stage/lorebook.rs`, `crates/core/src/service/performance/{lorebook_retriever.rs,prompt_assembler.rs,mvu_engine.rs}`)**:
    - Added `LorebookMatchOptions.use_semantic` (default `false`) and `MIN_SEMANTIC_ACTIVATION_THRESHOLD = 0.80`; skipped E5 completely when `!use_semantic`, enforced `>= 0.80` floor when opted in, and ranked deterministic hits strictly before semantic-only candidates.
    - Added `PromptAssemblyInput.sink_green_light_to_tail` to sink non-constant `BeforeChar`/`AfterChar` green-light hits to `@D1` so top `System` stays static.
    - Implemented Stride Eviction (`HistoryTurnPair.node_id`, `PromptAssemblyInput.history_window_anchor_node_id`, `AssembledPrompt.next_history_window_anchor_node_id`), preserving anchor while suffix fits and evicting oldest batch down to `<= 82%` of `history_token_budget` on overflow.
    - Extended `mvu_engine.rs` (`has_mvu_update_block`, paired `<*UpdateVariable*>`/`<*JSONPatch*>` parsing & stripping) and `prompt_assembler.rs` (`<cot>`/`<*_cot>` extraction, closed/unclosed `<*UpdateVariable*>` stripping, leading comment & blank-line trimming).
  - **#4 Runtime Chronicles, Anchor Persistence, SPreset `extra`, Clean Continue & Memory Sidecar (`crates/core/src/runtime/theater/{models.rs,mod.rs,helpers.rs,turn_engine.rs,memory_ops.rs,tests.rs}`, `crates/core/src/runtime/theater_bridge.rs`, `crates/core/src/service/performance/memory_table.rs`, `Web/src/Sandbox/presetRuntime.ts`)**:
    - Defaulted card embedded lorebooks to deterministic matching (`use_semantic: false`) and added catalog-load migration `migrate_legacy_external_preset_caps()` (`lorebook_max_chars <= 4800 -> 24_000`, `lorebook_max_entries <= 12 -> 32` for `!preset.builtin`).
    - Fixed external-preset chronicle summary disconnect in `helpers.rs`: populates `effective_story_summary` whenever active branch chronicles hide covered turns or a non-empty branch summary exists, while keeping `history_rag_enabled` gated behind `preset.builtin`.
    - Persisted Stride Eviction anchors (`history_window_anchor_node_id` + per-branch `branch_history_window_anchors`) across send/continue/branch switches/deletes; added `should_prune_old_status_blocks()` fallback when external preset/card has no `promptOnly` regex; wired `with_pre_budgeted_messages(true)`, `sink_green_light_to_tail: !preset.builtin`, and `mvu_engine::has_mvu_update_block`.
    - Added `extra` on `TheaterStoryNode`/`TheaterTurn`, appended pending current user turn (`__pending_user__`) to `st_chat` in `prepare_turn_request`, round-tripped mutated `chat[idx].extra` diffs from `presetRuntime.ts` back to Rust nodes on commit, and cleaned external-preset `Continue` fallback instruction (`build_continue_fallback_user_instruction`).
    - Branch-isolated `story_summary` (`branch_summaries`), stripped status blocks + set `temperature = 0.25` in `summarize_session`/archive/consolidate, slimmed `Sidecar` auto-update to current 6-table snapshot + latest 1–2 turns, and added strict factual/no-sensory-copy rules to 6-table & chronicle summary prompts.
- **Verified**:
  - `cargo test -p elaina-core --lib -- protocol request_budget preset_importer lorebook prompt_assembler mvu_engine theater client_factory codex memory_table openai_compat_client`: **109 passed; 0 failed**.
  - `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-tauri --lib sandbox_protocol`: **7 passed; 0 failed**.
  - `ELAINA_SKIP_WEB_BUILD=1 cargo check --workspace`: **PASSED**.
  - `npm --prefix Web run build` (`tsc` + all 14 gates + `vite build`): **PASSED**.
  - `node Web/scripts/check-theater-stage.mjs` (incl. regression suite #20): **PASSED**.
  - `node Web/scripts/check-theater-compat-runtime.mjs` (Playwright Scenarios A–J): **PASSED**.
- **Startup Sync Result**:
  - Debug: `Startup/elaina-tauri-debug.exe` (`58.6 MB`, SHA-256 `26007BFB0B4A37CDBB70AA125A095CC5412CDB7B71E83C92D5A51ACD68404CA8`, deployed via `deploy-debug.ps1 -NoRestart -SkipWeb`).
- **Remaining Unverified Boundary**:
  - Live desktop WebView2 interaction (real Turn 5 prose serif rendering without leading blank gap, `<GlobalUpdateVariable_*>` suppression on saved/streaming turns, compact `↻` retry button on broken Cat Oracle circular avatar, live Anthropic/DeepSeek/OpenAI-compat KV cache hit rates & Stride Eviction behavior over long multi-turn sessions, and `Meowssiah` SPreset `chat[idx].extra` persistence across turns) awaits interactive verification in the deployed Debug build.
- **Commit**: Pending user review / workspace commit.


---

## Prompt Pipeline Audit, Status-Bar MVU Parity, Sandbox Fonts & UX Fixup Wave (Wave 2)

### Scope & Goals
Close all verified bugs from the full prompt-pipeline & 66-card audit plus live user reports:
1. **Prompt Pipeline & Macro/EJS/Regex/Protocol Parity (`cbs_macros.rs`, `ejs_template.rs`, `prompt_assembler.rs`, `regex_engine.rs`, `lorebook.rs`, `codex.rs`, `chara_card.rs`, `card_workshop.rs`, `preset_importer.rs`, `protocol.rs`, `helpers.rs`, `turn_engine.rs`, `Web/src/Sandbox/ejsRuntime.ts`)**:
   - Fix `last_user_message` off-by-one in `helpers.rs` (use current `user_text` on non-continue turns) and `{{lastMessage}}` macro semantics in `cbs_macros.rs`.
   - Parse balanced `{{...}}` spans (preventing `{{// ...}}` comment leaks on inner `{{user}}` and supporting nested macros), add per-turn roll occurrence counter for `{{roll}}`/`{{random}}`/`{{dN}}`, and expand legacy exact `<user>`/`<char>` angle-bracket macros.
   - Fix 1-arg `getwi('entryName')` in both Rust `ejs_template.rs` and browser `ejsRuntime.ts`, round-trip `globalVars`, and bind `lastMessage`/`lastMessageId`/`getLastMessageId`/`getChatMessages`/`substituteParams`.
   - Fix exact per-message ST depth math (`depth = (chat.len() - 1) - msg_idx`), split `RegexPlacement::{WorldInfo, Reasoning}` (`5`/`6`) and `RegexScript.substitute_regex` (`0`/`1`/`2`), support JS `$<name>` named capture groups and CBS substitution in regexes, sort lorebook hits by `(position, order, id)` before expansion, lazily expand markers in `preset.prompts` order, and expand `{{char}}`/`{{user}}` in lorebook keys.
   - Fix `continue` mode post-history placement, `prepare_token` double-append, root opening-greeting lorebook scan, and `regenerate` `generation_type = "regenerate"`.
   - Fix Anthropic & Gemini/Vertex Turn-1 leading `assistant`/`model` anchoring (`"[Start]"`) and system-only `ChatSquash` handling.
2. **MVU Status-Bar Freeze & Official Card Panel Recovery (`chara_card.rs`, `theater/mod.rs`, `mvu_engine.rs`, `Web/src/Sandbox/tavernBridge.ts`)**:
   - Prioritize non-null `extensions.position` / `extensions.depth` / `extensions.role` ahead of top-level CCv2 fallback in `chara_card.rs` so `AtDepth` (`4`) MVU rules are no longer misclassified as `after_char`, and auto-heal already-imported cards/worldbooks on catalog load (`heal_legacy_at_depth_lorebook_entries`).
   - Support MVU JSONPatch `"delta"` and `"insert"` ops in `mvu_engine.rs`.
   - Expose `getAllVariables()` (with top-level `stat_data`) and remaining JS-Slash-Runner aliases (`substituteParams`, `insertVariables`, `eventOnWithoutBeingBlocked`, `stopAudio`, `iframe_events`, `TavernHelper.tavern_events`) in `tavernBridge.ts`.
3. **Sparks Direction Tabs/Cache, Sandbox Artistic Fonts, Session Delete & ESM Script Host (`sandbox_protocol.rs`, `Web/sandbox/host.html`, `TheaterWindow.tsx`, `TheaterCatalogDrawer.tsx`, `TheaterLightShadowWidget.tsx`, `TheaterSessionScriptHost.tsx`, `Sandbox/host.ts`, `theaterRichText.ts`, `tavernCompatPipeline.ts`, `TavernCompatRenderer.tsx`)**:
   - Add per-`(turnId, direction)` `sparksCacheByKey` with auto-generation on non-`综合` direction chips and stale-race guards.
   - Serve read-only `GET /fonts/<filename>` from `Data/Fonts/` with canonicalized containment & extension allowlist in `sandbox_protocol.rs`, and wire `@font-face` (`LXGW WenKai`, `Cinzel Decorative`, `Ma Shan Zheng`) + serif defaults in `host.html` and `TheaterLightShadowWidget.tsx`.
   - Allow deleting non-active sessions while another session is streaming (with clear toast on active-streaming deletion and `stopPropagation` on confirmation controls).
   - Transform top-level ESM `import`/`export` inside `TheaterSessionScriptHost` (`transformSessionScriptForScopedAsync` + `__elainaSafeDynamicImport` MVU/Zod fallback shim) and auto-promote classic ESM `<script>` tags to `type="module"` in `Sandbox/host.ts`.
   - Unwrap standalone `<正文>`/`</正文>` tags and expand legacy exact `<user>`/`<char>` in display rendering.

### Result Record (Wave 2)
- **Changed**:
  - `crates/core/src/service/performance/{cbs_macros.rs,ejs_template.rs,prompt_assembler.rs,regex_engine.rs,mvu_engine.rs,chara_card.rs,card_workshop.rs,preset_importer.rs}`, `crates/core/src/domain/stage/{lorebook.rs,codex.rs}`, `crates/core/src/infra/providers/openai_compat_client/{protocol.rs,protocol/tests.rs,request_budget.rs}`, `crates/core/src/runtime/theater/{helpers.rs,turn_engine.rs,mod.rs,tests.rs}`, `crates/tauri/src/sandbox_protocol.rs`.
  - `Web/sandbox/host.html`, `Web/src/Sandbox/{ejsRuntime.ts,tavernBridge.ts,host.ts}`, `Web/src/UI/Theater/{TheaterWindow.tsx,TheaterCatalogDrawer.tsx,TheaterSessionScriptHost.tsx,theaterRichText.ts}`, `Web/src/UI/Theater/renderers/{tavernCompatPipeline.ts,TavernCompatRenderer.tsx,TheaterLightShadowWidget.tsx}`, `Web/scripts/check-theater-stage.mjs`.
- **Verified**:
  - `cargo test -p elaina-core --lib -- cbs_macros ejs_template regex_engine lorebook prompt_assembler mvu_engine theater protocol request_budget preset_importer codex chara_card card_workshop client_factory memory_table openai_compat_client`: **147 passed; 0 failed**.
  - `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-tauri --lib sandbox_protocol`: **8 passed; 0 failed** (incl. `local_font_resolver_allows_valid_fonts_and_blocks_traversal_or_bad_extensions`).
  - `ELAINA_SKIP_WEB_BUILD=1 cargo check --workspace`: **PASSED**.
  - `npm --prefix Web run build` (`tsc` + all 14 project gates + `vite build` `2.14s`): **PASSED**.
  - `node Web/scripts/check-theater-stage.mjs` (incl. suites #20–#22): **PASSED**.
  - `node Web/scripts/check-theater-compat-runtime.mjs` (Playwright Scenarios A–J): **PASSED**.
- **Startup Sync Result**:
  - Debug: `Startup/elaina-tauri-debug.exe` (`58.7 MB`, SHA-256 `4026F580B6BE9250556D0852486F7D1AACFE78CF918025B40342458C9B00B11F`, deployed via `deploy-debug.ps1 -NoRestart -SkipWeb`).
  - Release: `Startup/elaina-tauri.exe` (`31.5 MB` / `33,011,200` bytes, SHA-256 `E9B50FE59280069C0CE6F2E7EE794D261E7E41D894527EDB59487F726B27FA5F`, built via `cargo build -p elaina-tauri --release` in `8m 04s` with current `Web/dist`, deployed with previous copy preserved as `Startup/elaina-tauri.previous.exe`).
- **Remaining Unverified Boundary**:
  - Live desktop WebView2 verification against real cards (`授孕伴侣匹配` multi-turn MVU `stat_data` progression + official panel live refresh + zero ESM script-host errors, `给你一百万，离开我女儿` `<正文>`/`<user>` rendering, `Meowssiah`/`TRANS-AM`/`Ny-Gemini` live turns, sparks direction-tab auto-generation, inactive-session deletion during active streaming, and `/fonts/*` artistic typography inside sandboxed iframes) awaits user playtesting in the deployed Debug build.
- **Commit**: Pending user review / workspace commit.


---

## Theater Macro Lifecycle, Sparks UX, Sandbox Font Parity & Deep Prompt Audit Wave

### Scope & Goals
1. **SillyTavern Macro Lifecycle Alignment (`helpers.rs`, `cbs_macros.rs`, `prompt_assembler.rs`)**:
   - Fix `last_user_message` off-by-one in `helpers.rs`: when current turn `user_input` is non-empty, use it as `last_user_message` (falling back to latest historical user message only on empty-input `continue`), preventing `Meowssiah`'s `setLastMessage:{{lastUserMessage}}` from re-injecting the previous turn's user message.
   - Fix `{{lastMessage}}` in `cbs_macros.rs` so normal/regenerate turns with non-empty user input resolve to the current user message (matching SillyTavern's `chat[chat.length - 1]`), while `continue` resolves to `last_char_message`.
2. **Sparks Direction Chips Auto-Generate & Per-Direction Cache (`TheaterWindow.tsx`)**:
   - Clicking `情感拉近` / `推进剧情` / `试探拉扯` / `意外转折` automatically triggers `generateSparks` for that direction if not yet cached for the current turn, caching results per `(turnId, direction)`.
   - Switching back to `综合` restores native/default turn options without extra API calls; clicking `↻ 换一批` forces a fresh regeneration for the active direction.
3. **Sandbox Artistic Font Parity (`sandbox_protocol.rs`, `Web/sandbox/host.html`, `TheaterLightShadowWidget.tsx`)**:
   - Expose a strict read-only `/fonts/<file>` route in `elaina-sandbox` serving `Data/Fonts/` (canonicalized prefix containment + `.woff2/.woff/.ttf/.otf` allowlist).
   - Register `@font-face` (`LXGW WenKai`, `Noto Serif SC`, etc.) in `Web/sandbox/host.html` and default both `host.html` and `TheaterLightShadowWidget.tsx` to the user's literary serif stack (`LXGW WenKai` / `var(--font-serif)`) when card authors do not hardcode another font.
4. **Deep Prompt Pipeline Audit & Follow-Up Fixes (`prompt-auditor` -> authors)**:
   - Audit macro nesting/expansion, `@D0`/`@D1` depth placement relative to current user turn, `promptOnly` regex depth math & `substituteRegex`, EJS vs CBS evaluation order, and `prepare_turn_request` parity across `Meowssiah`, `TRANS-AM`, and `Ny-Gemini`; fix all confirmed real defects found.

### Verification Plan
- Deterministic Rust unit tests (`cbs_macros`, `ejs_template`, `regex_engine`, `prompt_assembler`, `lorebook`, `protocol`, `theater`, `sandbox_protocol`), `cargo check --workspace`.
- `npm --prefix elaina-rs/Web run build`, `check-theater-stage.mjs`, `check-theater-compat-runtime.mjs`.
- Sync `Startup/elaina-tauri-debug.exe` via `deploy-debug.ps1 -NoRestart -SkipWeb` and update Result Record.


---

## Wave A (Adaptive Card Chameleon `tavern_compat` UI) & Wave B (4 Backend KV-Cache/Budget/Index Hardening Items)

### Scope & Goals
1. **Wave A — `tavern_compat` Zero-Parchment Adaptive Shell & Card Accent Chameleon (`Web/src/Sandbox/themeTokens.ts`, `Web/src/UI/Theater/cardAccentExtractor.ts`, `TheaterWindow.tsx`, `TheaterFolio.css`, `TavernCompatRenderer.tsx`, `TheaterCanvasStreamView.tsx`, `TheaterLightShadowWidget.tsx`, `TheaterHtmlWidget.tsx`, `check-theater-stage.mjs`)**:
   - Extend `TheaterStageSurfaceTheme` with `"adaptive"` + optional `CardAccentPalette` (`accentHex`, `accentInkHex`, `tintRgba`, `borderRgba`, `isDarkCard`); provide neutral dark `#141518/#1B1D22` and zero-yellow porcelain `#F7F8FA/#FFFFFF` bases with dynamic `--SmartThemeQuoteColor`/`--SmartThemeBorderColor`/`--SmartThemeUnderlineColor`.
   - Add `cardAccentExtractor.ts` with zero-streaming-overhead LRU-cached sync CSS extraction (darkness detection + weighted dominant hue), async `16x16` canvas avatar fallback, and HSL perceptual guardrails.
   - Decouple default surface by render pipeline (`tavern_compat` -> `"adaptive"`, `grimoire` -> `"parchment"` with 100% preserved parchment/brass/quill/wax-seal aesthetics); mount `data-render-pipeline` and `--card-*` CSS variables; remove double brass inner frame, parchment texture, and `<TheaterBookmarkRail />` in non-parchment `tavern_compat`.
   - Upgrade `tavern_compat` prose & stream dividers to adaptive neutral/accent palette (preserving user's preferred `var(--font-serif)` reading font for prose while using crisp modern `font-sans` for topbar, chapter bar, buttons, and composer); de-stationery `TheaterQuillComposer` in `cleanModern` mode (hide quill SVG & deckle bg, skip caret DOM measurement, silence quill/wax-seal foley, modern placeholders & `发送`/`停止` accent button, modern subtle toolkit pills).
2. **Wave B — Backend KV-Cache, Output Budget Reserve & Gallery Index Verification (`protocol.rs`, `prompt_assembler.rs`, `theater/mod.rs`)**:
   - `Api::Anthropic`: upgrade single sliding history breakpoint to 4-aligned quantized anchor + trailing step dual history breakpoints (`<= 4` total breakpoints) so consecutive turns hit cached history prefixes.
   - `Api::OpenaiChat`: for `claude` models on OpenAI-compatible relays without existing `cache_control` blocks, attach `cache_control: {"type": "ephemeral"}` to first long `system` (`>= 1024` chars) and quantized history anchor.
   - `prompt_assembler.rs`: sink builtin `stage_state_note` (`order: 84`) and `recalled_memories` (`order: 86`) from `pre_history` into `@D1` so `pre_history + selected_history` stays byte-static; deduct bounded `output_reserve_tokens` (`clamp(1024, 8192).min(context_budget_tokens / 4)`) from `history_token_budget`.
   - Verify `delete_card` -> `save_catalog` -> `sync_gallery_dir_index` & existing unit test `delete_card_evicts_gallery_dir_index_immediately` remain intact.

### Verification Plan
- `cargo test -p elaina-core --lib -- protocol prompt_assembler theater`
- `ELAINA_SKIP_WEB_BUILD=1 cargo check --workspace`
- `npm --prefix elaina-rs/Web run build`, `check-theater-stage.mjs`, `check-theater-compat-runtime.mjs`
- Sync `Startup/elaina-tauri-debug.exe` via `deploy-debug.ps1 -NoRestart -SkipWeb` and update Result Record.


---

## Companion Mascot Disappearance, Alt+Tab Restore & D3D11 Device-Loss Fix Wave

### Scope & Goals
Address all 4 root causes behind the Companion Mascot vanishing (leaving only the circular `StarBroochArc` over transparent air) and failing to restore on `Alt+Tab`:
1. **Decouple `modal_suppressed` from `SharedControl.visible` (`crates/companion-stage/src/embedded.rs`, `crates/tauri/src/native_stage.rs`, `crates/tauri/src/window_manager.rs`)**:
   - Track `modal_suppressed: AtomicBool` separately from desired `visible` so opening Theater/Settings suppresses rendering without wiping `visible`, and closing Theater/Settings immediately clears `modal_suppressed` and wakes the render loop in Rust.
   - Guard against stale unmount `hideNativeMascotStage` IPCs clobbering a newer remount.
2. **Frontend Restore & Drag Hardening (`Web/src/components/MascotCanvas.tsx`, `Web/src/Service/useManagedWindowController.ts`)**:
   - Fix `MascotCanvas.tsx:1714` drag handler sending stale `visible: renderActive` -> `visible: true`.
   - `await commandBus.closeWindow(id)` before `setIsOpen(false)` in `useManagedWindowController.ts` (with `finally` fallback) so `<MascotCanvas>` does not remount before Rust clears `in_place_modal`.
   - Retry `pushNativeGeometry(true)` via `requestAnimationFrame` if layout rect is temporarily `0x0` during CSS unhide, and listen for `window.focus` to force geometry/visibility resync.
3. **`Alt+Tab` Focus Self-Healing (`crates/tauri/src/lib.rs`, `Web/src/components/MascotCanvas.tsx`)**:
   - Handle `WindowEvent::Focused(true)` on `"main"` and `show_or_recreate_main_window` to wake `NativeStageBridge` (when no modal is open) and emit `companion-restored`.
4. **D3D11 Device-Loss & `ResizeBuffers` RTV Recovery (`crates/companion-stage/src/embedded.rs`, `crates/companion-stage/src/d3d11_renderer.rs`)**:
   - Propagate `ResizeBuffers` / missing-RTV errors and check `render_frame` `Err` in `embedded.rs`.
   - Recreate `D3D11StageRenderer` and rebind/commit DirectComposition visual on `DXGI_ERROR_DEVICE_REMOVED`/`RESET` or missing RTV (with bounded backoff); mark degraded for Canvas 2D fallback if recovery repeatedly fails.

### Verification Plan
- `cargo test -p elaina-companion-stage`, `cargo test -p elaina-tauri --lib`, `ELAINA_SKIP_WEB_BUILD=1 cargo check --workspace`
- `npm --prefix elaina-rs/Web run build`, `check-theater-stage.mjs`, `check-theater-compat-runtime.mjs`
- Sync `Startup/elaina-tauri-debug.exe` via `deploy-debug.ps1 -NoRestart -SkipWeb` and update Result Record.

### Result Record (Wave A + Wave B + Companion Mascot Visibility / Alt+Tab / D3D11)
- **Changed**:
  - **Wave A — Adaptive Card Chameleon & Zero-Parchment `tavern_compat` UI**:
    - `Web/src/Sandbox/{themeTokens.ts,types.ts,host.ts}`, `Web/src/UI/Theater/cardAccentExtractor.ts` (new), `Web/src/UI/Theater/{TheaterWindow.tsx,TheaterFolio.css,TheaterHtmlWidget.tsx}`, `Web/src/UI/Theater/renderers/{TavernCompatRenderer.tsx,TheaterCanvasStreamView.tsx,TheaterLightShadowWidget.tsx}`, `Web/scripts/check-theater-stage.mjs`: added `"adaptive"` surface theme + `CardAccentPalette` (`--SmartTheme*` & `--card-*` sync), LRU-cached sync CSS accent/darkness extractor + async `16x16` avatar fallback, zero-brass/zero-bookmark-rail `tavern_compat` shell, `.tavern-modern-prose` preserving `var(--font-serif)`, de-stationery `modernStage` composer (`发送`/`停止`), and Wave A Section 23 regression assertions (`grimoire` parchment/brass/quill/wax-seal unchanged).
  - **Wave B — KV-Cache Breakpoints, `@D1` Sink, Output Reserve & Gallery Index**:
    - `crates/core/src/infra/providers/openai_compat_client/{protocol.rs,protocol/tests.rs}`: upgraded `Api::Anthropic` to 4-aligned quantized anchor + trailing step dual history breakpoints (`<= 4` total) and added `Api::OpenaiChat` Claude relay `cache_control` passthrough (skipping SPreset-tagged, multimodal, and non-Claude requests).
    - `crates/core/src/service/performance/prompt_assembler.rs`: sunk builtin `stage_state_note` (`order: 84`) and `recalled_memories` (`order: 86`) into `@D1` before Memory Ledger (`order: 88`), and deducted bounded `output_reserve_tokens` (`clamp(1_024, 8_192).min(context_budget_tokens / 4)`) from `history_token_budget`.
    - Verified `crates/core/src/runtime/theater/mod.rs` (`save_catalog` -> `sync_gallery_dir_index`) and `delete_card_evicts_gallery_dir_index_immediately` remain intact.
  - **Companion Mascot Visibility, Alt+Tab Wake & D3D11 Device-Loss Recovery**:
    - `crates/companion-stage/src/{embedded.rs,d3d11_renderer.rs}`, `crates/tauri/src/{native_stage.rs,window_manager.rs,lib.rs}`: separated `modal_suppressed` from `SharedControl.visible` with Condvar wake, added optional `mount_epoch` stale-unmount guard, added `WindowEvent::Focused(true)` & `show_or_recreate_main_window` wake + `companion-restored`, propagated `ResizeBuffers`/missing-RTV errors, and added bounded `D3D11RecoveryTracker` (up to 3 recreate attempts before surfacing `degraded`).
    - `Web/src/components/MascotCanvas.tsx`, `Web/src/Service/useManagedWindowController.ts`: fixed drag sync `visible: true`, awaited `closeWindow(id)` before `setIsOpen(false)`, added `focus`/`visibilitychange` forced resync, `0x0` rAF retry, monotonic `activeNativeStageMountToken` unmount guard, and `degraded` -> Canvas 2D fallback.
- **Verified**:
  - `cargo test -p elaina-companion-stage`: **24 passed; 0 failed**.
  - `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-tauri --lib`: **36 passed; 0 failed**.
  - `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-core --lib -- protocol request_budget preset_importer lorebook prompt_assembler mvu_engine theater client_factory codex chara_card card_workshop memory_table cbs_macros ejs_template regex_engine openai_compat_client`: **151 passed; 0 failed**.
  - `ELAINA_SKIP_WEB_BUILD=1 cargo check --workspace`: **PASSED**.
  - `npm --prefix Web run build` (`tsc` + all 14 gates + `vite build` `2.97s`): **PASSED**.
  - `node Web/scripts/check-theater-stage.mjs` (incl. Section 23): **PASSED**.
  - `node Web/scripts/check-theater-compat-runtime.mjs` (Playwright Scenarios A–J): **PASSED**.
- **Startup Sync Result**:
  - Debug: `Startup/elaina-tauri-debug.exe` (`58.8 MB`, SHA-256 `D36D91E171EBB18193DC80F88451C85D844E5692F4A1E7B033B33A14196CC2C6`, deployed via `deploy-debug.ps1 -NoRestart -SkipWeb`).
- **Remaining Unverified Boundary**:
  - Live desktop WebView2 visual verification of adaptive light/dark card chameleon theming, `grimoire` visual parity, real D3D11 device-loss recovery after screen lock/GPU reset, rapid Theater/Settings open-close & `Alt+Tab` focus restoration, and live Anthropic/OpenAI-relay KV cache hit rates awaits interactive testing in the deployed Debug build.
- **Commit**: `7e3e593e` (Companion Mascot/native stage/WebView2 heap) + `feat(theater,providers,sandbox): SPreset/MVU/prompt pipeline, adaptive UI, typography, key pool & TUN proxy` (Theater/Wave A/Wave B).


---

## Global `--font-mono` CJK Sans-Serif Fallback Fix

### Scope & Goals
- Add `"PingFang SC", "Microsoft YaHei UI", "Hiragino Sans GB"` before `monospace` in `--font-mono` (`Web/src/index.css` and `Web/src/styles/elaina_settei_tokens.css` if defined there) so Chinese characters inside `font-mono` labels (e.g., `[官Ais]` model pill, `缓存94%` metrics bar) render in crisp system sans-serif instead of jagged Windows `NSimSun`, while preserving monospace Latin/digits.
- Verify via `npm --prefix Web run build` + `check-theater-stage.mjs` and sync `Startup/elaina-tauri-debug.exe`.

### Result Record (`--font-mono` CJK Fallback)
- **Changed**: `Web/src/index.css:31` (`--font-mono` now includes `"PingFang SC", "Microsoft YaHei UI", "Hiragino Sans GB"` before `monospace`; `Web/src/styles/elaina_settei_tokens.css` verified to have no `--font-mono` override).
- **Verified**: `npm --prefix Web run build` (`tsc` + all 14 project gates + `vite build` `3.19s`) **PASSED**; `node scripts/check-doc-links.mjs` **PASSED**.
- **Startup Sync Result**: Debug `Startup/elaina-tauri-debug.exe` (`58.8 MB`, SHA-256 `00CB17909D51EBFD442CD3E15CB94CCB37211A95507E3C565B83B355954D1790`, deployed via `deploy-debug.ps1 -NoRestart -SkipWeb`).
- **Remaining Unverified Boundary**: Visual CJK glyph rendering inside `[官Ais]` / `缓存94%` pills awaits interactive inspection in the deployed Debug build.
- **Commit**: Pending user review / workspace commit.


---

## Sandbox `/proxy` TUN Fake-IP (`198.18.0.0/15`) & System Proxy Compatibility Fix

### Scope & Goals
- Fix `crates/tauri/src/sandbox_protocol.rs` falsely blocking foreign image hosts (e.g., `files.catbox.moe`) with `403 Blocked non-public IP address: 198.18.1.220` when the user runs Clash/Mihomo/sing-box TUN Fake-IP (`198.18.0.0/15`) or a local HTTP system proxy.
- Keep strict SSRF blocking for all literal URL IPs (including literal `http://198.18.x.x/`), `localhost`/`.localhost`/`.local`/`.internal`, and all RFC 1918 / loopback / link-local / CGNAT / private IPv6 DNS resolutions; allow `198.18.0.0/15` exclusively for DNS-resolved valid public hostnames, and avoid local-DNS pre-check failure when an HTTP/HTTPS proxy is active.
- Add unit tests in `sandbox_protocol.rs`, verify with `cargo test -p elaina-tauri --lib sandbox_protocol`, and sync `Startup/elaina-tauri-debug.exe`.

### Result Record (Sandbox `/proxy` TUN Fake-IP Compatibility)
- **Changed**: `crates/tauri/src/sandbox_protocol.rs`: kept `is_public_ipv4`/`is_public_ip`/`validate_proxy_url_static` strictly unchanged (literal `198.18.0.0/15` URLs still blocked `403`), added `is_allowed_dns_resolved_ip` permitting RFC 2544 `198.18.0.0/15` (incl. IPv4-mapped IPv6) strictly for DNS-resolved public hostnames in `resolve_and_validate_proxy_target` & `SsrfSafeDnsResolver::resolve`, skipped local pre-connect DNS check when explicit env proxy (`HTTPS_PROXY`/`HTTP_PROXY`/`ALL_PROXY`) is configured, and added unit test `tun_fake_ip_allowed_only_for_dns_resolution_while_literal_url_and_private_ips_stay_blocked`.
- **Verified**: `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-tauri --lib sandbox_protocol` (**9 passed; 0 failed**), `ELAINA_SKIP_WEB_BUILD=1 cargo check --workspace` (**PASSED**), `node scripts/check-doc-links.mjs` (**PASSED**).
- **Startup Sync Result**: Debug `Startup/elaina-tauri-debug.exe` (`58.8 MB`, SHA-256 `2A86591C4FA1E85F72C8C968BA3FA03690AD08DAFB9A978D150A540EA078253A`, deployed via `deploy-debug.ps1 -NoRestart -SkipWeb`).
- **Remaining Unverified Boundary**: Live external card image loading (`files.catbox.moe`) through Clash/Mihomo TUN Fake-IP awaits interactive verification in the deployed Debug build.
- **Commit**: Pending user review / workspace commit.


---

## `tavern_compat` Reading Typography Polish (Line Length, Real Font Weights, Dialogue & Name Emphasis)

### Scope & Goals
1. **Reading column width**: limit `tavern_compat` narrative prose blocks to a centered ~`42em` measure (≈30–40 CJK chars/line) while card HTML widgets (Shadow DOM / sandbox iframes, status panels, option panels) keep full stage width. `grimoire` unchanged.
2. **Eliminate synthetic (faux) bold on LXGW WenKai**: only `LXGWWenKai-Regular.ttf` is bundled while dialogue uses bold and `@font-face` declares `font-weight: 100 900`. Bundle an official LXGW WenKai Medium weight in `Data/Fonts/` if obtainable from the official release (SIL OFL), declare real per-file weight descriptors in the main-window font loader and `Web/sandbox/host.html`, set dialogue emphasis to `500`, and add `font-synthesis-weight: none` on prose. If the Medium file cannot be obtained, keep Regular-only with correct `400` descriptor + weight `500` + `font-synthesis-weight: none` (no faux bold).
3. **Calmer dialogue & name emphasis**: keep dialogue color (adaptive `accentInkHex` / grimoire four-ink) but lower weight from bold to `500`; character-name highlight underline in `tavern_compat` switches from fixed blue dotted underline to a subtle card-accent-tinted underline.

### Verification Plan
- `npm --prefix elaina-rs/Web run build` (`tsc` + 14 gates + `vite build`), `check-theater-stage.mjs`, `check-theater-compat-runtime.mjs`.
- `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-tauri --lib sandbox_protocol` if the `/fonts` route or font allowlist is touched.
- Sync `Startup/elaina-tauri-debug.exe` via `deploy-debug.ps1 -NoRestart -SkipWeb` and update Result Record.

### Result Record (`tavern_compat` Reading Typography Polish)
- **Changed**:
  - `Data/Fonts/LXGWWenKai-Medium.ttf` (`25,800,076` bytes, valid TrueType `00 01 00 00` from official `lxgw/LxgwWenKai` SIL OFL release; served dynamically by existing `/fonts/<file>` route with zero Rust changes).
  - `Web/src/App.tsx` & `Web/sandbox/host.html`: replaced static `100 900` weight ranges with exact per-file weights (`LXGWWenKai-Regular.ttf` -> `400`, `LXGWWenKai-Medium.ttf` -> `500`, `CinzelDecorative-Bold.ttf` -> `700`, `MaShanZheng-Regular.ttf` -> `400`) and added `font-synthesis-weight: none`.
  - `Web/src/UI/Theater/{TheaterFolio.css,theaterTypography.ts,TheaterStyledRun.tsx,TheaterWindow.tsx}`, `Web/src/UI/Theater/renderers/{TavernCompatRenderer.tsx,TheaterCanvasStreamView.tsx,TheaterLightShadowWidget.tsx,theaterRenderPrimitives.tsx}`, `Web/scripts/check-theater-stage.mjs`: added centered `42em` `.tavern-prose-column` on `tavern_compat` prose/streaming/header/collapsed-archive bars while keeping all card HTML widgets full width, set dialogue emphasis to weight `500` + `font-synthesis-weight: none`, added `calmGlossMode` card-accent-tinted underline for character/worldbook highlights in `tavern_compat` (`grimoire` unchanged apart from `font-synthesis-weight: none`), and added Section 24 regression checks.
- **Verified**:
  - `npm --prefix Web run build` (`tsc` + all 14 gates + `vite build` `2.07s`): **PASSED**.
  - `node Web/scripts/check-theater-stage.mjs` (incl. Section 24): **PASSED**.
  - `node Web/scripts/check-theater-compat-runtime.mjs` (Playwright Scenarios A–J): **PASSED**.
  - `node scripts/check-doc-links.mjs`: **PASSED**.
- **Startup Sync Result**: Debug `Startup/elaina-tauri-debug.exe` (`58.8 MB`, SHA-256 `B134981B886D454E28470F4D07042C309C681891DE54D783336D6A0870F998BA`, deployed via `deploy-debug.ps1 -NoRestart -SkipWeb`).
- **Remaining Unverified Boundary**: Visual appearance of the `42em` prose measure, real WenKai Medium (`500`) dialogue rendering without faux bold, and calm accent-tinted name underlines awaits interactive inspection in the deployed Debug build.
- **Commit**: `feat(theater,providers,sandbox): SPreset/MVU/prompt pipeline, adaptive UI, typography, key pool & TUN proxy`.


---

## Consolidation Wave: Git Baseline, Reading/Chrome Polish, Font Payload, TheaterWindow Split & Release

### Scope & Goals (in order)
1. **Git baseline (local only, no push)**: commit all verified changes from this session's Theater/prompt/MVU/mascot/UI/proxy/font waves in clean batches allowed by the `.githooks` pre-commit policy (planning record staged with each governed commit); never commit unrelated pre-existing changes; record commit names here.
2. **Reading & chrome polish (`tavern_compat`)**: CJK punctuation trimming via `text-spacing-trim` (progressive enhancement), normalized paragraph spacing (~`0.7em`) and line-height (~`1.8`), collapsed user-friendly sandbox diagnostics bar (raw proxy URLs behind a 「详情」 toggle), top bar grouping (less-used entries under a 「更多」 menu), higher-contrast small chrome text and `tabular-nums` sans metrics.
3. **Font payload**: convert bundled TTF fonts in `Data/Fonts/` to `woff2` (keeping TTF as fallback) using Node tooling (no Python on this machine), loading `woff2` first in the main-window font loader and `Web/sandbox/host.html`; optional `unicode-range` subsetting only if verified safe.
4. **`TheaterWindow.tsx` behavior-preserving split**: extract top bar, chapter bar, composer, stage bodies and stateful hooks into separate modules without changing behavior; keep all regression gates meaningful (update file-path assertions, never weaken them).
5. **Release**: after all gates pass, commit, then rebuild Release and sync `Startup/elaina-tauri.exe`.
- Real-device verification (mascot restore after Theater close / `Alt+Tab`, adaptive palette on dark cards) requires the user's live desktop session and is tracked as a manual acceptance step.

### Verification Plan
- `cargo test` for touched crates, `ELAINA_SKIP_WEB_BUILD=1 cargo check --workspace`
- `npm --prefix elaina-rs/Web run build` (`tsc` + 14 gates + `vite build`), `check-theater-stage.mjs`, `check-theater-compat-runtime.mjs`, `check-doc-links.mjs`
- Debug sync via `deploy-debug.ps1 -NoRestart -SkipWeb`; final Release build & sync.

### Result Record (Consolidation Wave)
- **Baseline Commits**:
  - `7e3e593e` `fix(companion,stage): harden native D3D11 visibility, Alt+Tab restore, modal suppression & WebView2 heap`
  - `a86f821b` `feat(theater,providers,sandbox): SPreset/MVU/prompt pipeline, adaptive UI, typography, key pool & TUN proxy`
- **Changed (Step 3 — WOFF2 Font Payload)**:
  - `Data/Fonts/{CinzelDecorative-Bold,LXGWWenKai-Regular,LXGWWenKai-Medium,MaShanZheng-Regular,ZCOOLXiaoWei-Regular}.woff2` (`57.11 MB` TTF -> `23.63 MB` WOFF2, `-58.6%` total; startup stack `42.85 MB -> 16.92 MB`, `-60.5%`; original `.ttf` kept as fallback; all 5 verified valid `wOF2` headers; `unicode-range` subsetting skipped to preserve full CJK coverage).
  - `Web/src/App.tsx` & `Web/sandbox/host.html`: load `.woff2` first with `.ttf` fallback preserving exact per-file weights (`Regular=400`, `Medium=500`, `CinzelDecorative-Bold=700`, `MaShanZheng=400`).
- **Commit (Step 3)**: `82ed0ecb` (`perf(fonts): add WOFF2 bundled fonts with TTF fallback (-60.5% startup font I/O)`).
- **Changed (Step 2 — `tavern_compat` Reading/Chrome Polish & `TheaterWindow.tsx` Modular Split)**:
  - Part A (`TheaterFolio.css`, `TavernCompatRenderer.tsx`, `TheaterCanvasStreamView.tsx`, `TheaterHtmlWidget.tsx`, `TheaterTopBar.tsx`, `TheaterChapterBar.tsx`, `TheaterComposerToolbar.tsx`): `@supports (text-spacing-trim: trim-start)` CJK punctuation trimming, `.tavern-prose-flow` + `splitTavernProseParagraphs` (`0.7em` spacing, `1.8` line-height, collapsed blank-line runs), friendly collapsible sandbox diagnostics with `详情 ▾` toggle, keyboard-accessible `更多 ▾` topbar menu in `tavern_compat` (`grimoire` unchanged), WCAG AA small-chrome contrast & `tabular-nums` sans metrics bar.
  - Part B (`TheaterWindow.tsx` `10,046 -> 4,870` lines, `-51.5%`, + 15 extracted modules under `Web/src/UI/Theater/` and `Web/src/UI/Theater/hooks/` + updated `Web/scripts/check-theater-stage.mjs` Section 25 & module-wide boundary checks).
- **Verified**:
  - `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-tauri --lib sandbox_protocol`: **9 passed; 0 failed**.
  - `ELAINA_SKIP_WEB_BUILD=1 cargo check --workspace`: **PASSED**.
  - `npm --prefix Web run build` (`tsc` + all 14 project gates + `vite build` `1.98s`): **PASSED**.
  - `node Web/scripts/check-theater-stage.mjs` (incl. Section 25): **PASSED**.
  - `node Web/scripts/check-theater-compat-runtime.mjs` (Playwright Scenarios A–J): **PASSED**.
  - `node scripts/check-doc-links.mjs`: **PASSED** (190 links in 52 files).
- **Startup Sync Result**:
  - Debug: `Startup/elaina-tauri-debug.exe` (`58.8 MB`, SHA-256 `34A217B7C68AE34638659EA1E28F1802F07B9C6E37FCBD6EF226AB3418001C51`, deployed via `deploy-debug.ps1 -NoRestart -SkipWeb`).
  - Release: rebuilt and synced to `Startup/elaina-tauri.exe` from this committed tree immediately following this commit (preserving `Startup/elaina-tauri.previous.exe`).
- **Remaining Unverified Boundary**:
  - Live desktop WebView2 acceptance (mascot restore after Theater close / `Alt+Tab`, adaptive dark-card palette, `tavern_compat` paragraph rhythm / `更多` menu / collapsible diagnostics / WOFF2 rendering) awaits manual user session check.
- **Commit (Step 2)**: `refactor(theater): polish tavern_compat reading/chrome and split TheaterWindow into 15 modules`.


---

## Split `TheaterWindow` Playwright Smoke Verification & Redundant `.ttf` Cleanup

### Scope & Goals
1. **Playwright interactive smoke verification (`Web/scripts/check-theater-compat-runtime.mjs`)**:
   - Verify WOFF2 font loading (`LXGW WenKai` 400 & 500, `Cinzel Decorative` 700, `Ma Shan Zheng` 400 via `/fonts/*.woff2` with zero `.ttf` requests).
   - Verify split `TheaterWindow` interactive flows: `tavern_compat` top bar「更多」menu (keyboard Arrow/Escape + click-outside), composer send/stop, sparks direction chips, collapsible sandbox diagnostics, and light/dark adaptive card chameleon palette.
2. **Redundant `.ttf` removal (`Data/Fonts/`, `Web/src/App.tsx`, `Web/sandbox/host.html`)**:
   - Only after WOFF2 Playwright verification passes, remove the 5 redundant `.ttf` fallback files (`CinzelDecorative-Bold.ttf`, `LXGWWenKai-Regular.ttf`, `LXGWWenKai-Medium.ttf`, `MaShanZheng-Regular.ttf`, `ZCOOLXiaoWei-Regular.ttf`, saving ~54.5 MB), clean up `.ttf` fallback references in `App.tsx` and `host.html` (and any tests referencing `.ttf`), commit locally (no remote push), and sync Debug.

### Verification Plan
- `npm --prefix elaina-rs/Web run build`, `check-theater-stage.mjs`, `check-theater-compat-runtime.mjs`
- `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-tauri --lib sandbox_protocol`
- `node elaina-rs/scripts/check-doc-links.mjs`
- Local commit + `deploy-debug.ps1 -NoRestart -SkipWeb` (no remote push).

### Result Record (Playwright Split-Stage/WOFF2 Smoke & Option B `.ttf` Cleanup)
- **Changed**:
  - `Web/scripts/check-theater-compat-runtime.mjs`: added Playwright Scenarios K & L (serving `/fonts/*.woff2` with strict 410 `.ttf` rejection and verifying `document.fonts` load status on `sandbox/host.html` and `App.tsx`, plus real-bundle interactive smoke L2–L7 covering adaptive light/dark card themes, `更多` menu keyboard/Escape navigation, collapsible sandbox diagnostics, sparks direction cache, and modern composer send/cancel).
  - `Data/Fonts/LXGWWenKai-Regular.{ttf,woff2}`: upgraded legacy `v1.330` (which failed Chromium OTS `cmap` parsing) to official `lxgw/LxgwWenKai` `v1.530` (`25,928,940` B TTF -> `8,100,600` B OTS-valid WOFF2).
  - Option B `.ttf` cleanup (preserving the 3 DirectWrite `d2d_hud.rs` `.ttf` files `LXGWWenKai-Regular.ttf`, `ZCOOLXiaoWei-Regular.ttf`, `CinzelDecorative-Bold.ttf` alongside all 5 `.woff2` files): deleted the 2 Web-only `.ttf` files `Data/Fonts/LXGWWenKai-Medium.ttf` (`24.60 MB`) and `Data/Fonts/MaShanZheng-Regular.ttf` (`5.59 MB`) — **`30.19 MB` removed** (`-25.28 MB` net after `v1.330 -> v1.530` Regular upgrade) — and cleaned dead `.ttf` references in `Web/src/App.tsx`, `Web/sandbox/host.html`, `Web/src/UI/LumosHandbook.tsx`, and `Web/scripts/check-theater-stage.mjs`.
- **Verified**:
  - `npm --prefix Web run build` (`tsc` + all 14 project gates + `vite build` `2.58s`): **PASSED**.
  - `node Web/scripts/check-theater-stage.mjs`: **PASSED**.
  - `node Web/scripts/check-theater-compat-runtime.mjs` (unit + budget `141.6 KB / 700 KB` + Playwright Scenarios A–L, 0 `.ttf` requests, 0 `pageerror`): **PASSED**.
  - `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-tauri --lib sandbox_protocol`: **9 passed; 0 failed**.
  - `ELAINA_SKIP_WEB_BUILD=1 cargo check --workspace`: **PASSED**.
  - `node scripts/check-doc-links.mjs`: **PASSED** (190 links in 52 files).
- **Startup Sync Result**:
  - Debug: `Startup/elaina-tauri-debug.exe` (`58.8 MB`, SHA-256 `56D4DDE10F7972718EAA18067C6218344F42E6B686C2804AAF600BADAE2E8491`, deployed via `deploy-debug.ps1 -NoRestart -SkipWeb`).
  - Release: `Startup/elaina-tauri.exe` (`31.5 MB` / `33,046,016` bytes, SHA-256 `AB17C0D07021BFF2182E5E2DC72B497D34AEF8D1770A99125CA61A3D84DAB48E`, built from `41526448` in `5m 11s` with current `Web/dist`, deployed with previous copy preserved as `Startup/elaina-tauri.previous.exe`).
- **Remaining Unverified Boundary**: Live desktop WebView2 visual inspection of `v1.530` `LXGW WenKai` Regular + Medium WOFF2 rendering and native DirectWrite `d2d_hud.rs` speech bubbles awaits interactive check in the deployed builds.
- **Commit**: `41526448` (`test(theater,fonts): add Playwright split-stage/WOFF2 smoke, fix WenKai OTS & remove Web-only TTFs`) + `docs(theater): record Release Startup sync SHA-256 for 41526448`.


---

## Native Stage Win32 `WS_EX_TOPMOST` Demotion Fix (`embedded.rs`)

### Root Cause (Live Win32 `EnumWindows` Proof on PID 9784)
- Live probe captured `main_hwnd` at `z=7, vis=True, top=True` (`ex=0x40118`) while `stage_hwnd` (`ElainaNativeStage`) sat at `z=34, vis=True, top=False` (`ex=0x82000A0` — missing `WS_EX_TOPMOST`), buried behind Antigravity and 26 other normal windows.
- `crates/companion-stage/src/embedded.rs:896-961` promoted `stage_hwnd` to `HWND_TOPMOST` and immediately called `SetWindowPos(stage_hwnd, Some(owner_hwnd), ..., SWP_NOACTIVATE | SWP_SHOWWINDOW)`. On Windows, when `owner_hwnd` is the last window in the `TOPMOST` band (followed by a non-topmost window), inserting `stage_hwnd` after `owner_hwnd` demotes `stage_hwnd` out of the `TOPMOST` band (`top=False`). Even the recovery check at L942–961 repeated `SetWindowPos(stage_hwnd, Some(owner_hwnd), ...)`, re-demoting it immediately.

### Fix & Verification
- In `crates/companion-stage/src/embedded.rs`: when `owner_topmost == true`, place `stage_hwnd` at `HWND_TOPMOST` with its target rect (`SWP_NOACTIVATE | SWP_SHOWWINDOW`) and then raise `owner_hwnd` above it with `SetWindowPos(owner_hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS)` — keeping BOTH in the `TOPMOST` band with `owner_hwnd` directly above `stage_hwnd` (`GetWindow(owner_hwnd, GW_HWNDNEXT) == Some(stage_hwnd)`). Keep `SetWindowPos(stage_hwnd, Some(owner_hwnd), ...)` only for the non-topmost (`owner_topmost == false`) Z-band.
- Add unit test for Z-order policy selection, run `cargo test -p elaina-companion-stage`, `cargo check --workspace`, and sync `Startup/elaina-tauri-debug.exe`.

### Result Record (Native Stage Win32 `WS_EX_TOPMOST` Demotion Fix)
- **Changed**: `crates/companion-stage/src/embedded.rs`: extracted `choose_z_order_action(...) -> ZOrderAction` (`NoOp`, `MoveNoZOrder`, `PromotePairTopmost`, `InsertAfterOwner { demote_first }`) so `owner_topmost == true` never calls `SetWindowPos(stage_hwnd, Some(owner_hwnd), ...)`, uses `SWP_NOZORDER` on steady-state geometry updates, promotes `stage_hwnd` to `HWND_TOPMOST` and asynchronously raises `owner_hwnd` via `SWP_ASYNCWINDOWPOS` with `150ms` `TOPMOST_REASSERT_COOLDOWN`, and added unit test `z_order_action_never_inserts_after_topmost_owner_and_avoids_churn_on_move`.
- **Verified**:
  - `cargo test -p elaina-companion-stage`: **25 passed; 0 failed**.
  - `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-tauri --lib`: **37 passed; 0 failed**.
  - `ELAINA_SKIP_WEB_BUILD=1 cargo check --workspace`: **PASSED**.
  - `node scripts/check-doc-links.mjs`: **PASSED** (190 links in 52 files).
- **Startup Sync Result**: Debug `Startup/elaina-tauri-debug.exe` (`58.8 MB`, SHA-256 `2BA8E2CA26871107F20A1EC2B7B60B08F2FF35158A15D34419BEEBAFB3B9C05B`, deployed via `deploy-debug.ps1 -NoRestart -SkipWeb`).
- **Remaining Unverified Boundary**: Live desktop verification in Debug (confirming `stage_hwnd` retains `WS_EX_TOPMOST` directly below `main_hwnd` across Theater open/close, Alt+Tab, and topmost switches) awaits user check before commit/Release/push.
- **Commit**: `e82e4b93`.


---

## Part A (Theater UI Chrome Unification & Layout) + Part B (Companion Layout Anchoring, Dual-Monitor DPI & Brooch Collision Fix)

### Scope & Goals
1. **Part A — Theater UI Alignment (`Web/src/UI/Theater/**`, `check-theater-stage.mjs`, `check-theater-compat-runtime.mjs`)**:
   - Restore `备忘`, `藏书阁`, `工坊`, `分支树` directly onto the top bar (removing the unnecessary `更多` fold on normal desktop width).
   - Add frameless window Minimize (`—`) and Maximize/Restore (`□`/`❐`) buttons next to Close (`✕`) + top-bar double-click maximize in `TheaterTopBar.tsx`.
   - Unify ALL Theater drawers, modals, popovers, and `藏书阁` (`TheaterCatalogDrawer`, `TheaterCodexPanel`, `TheaterComposerToolbar` popovers, `TheaterStageOverlays`) with the active stage theme (`adaptive`/`vellum`/`nocturne` use porcelain/dark-slate + `--card-accent`/`--card-border`/`--card-tint`; `grimoire` keeps 100% parchment/brass).
   - Remove the narrow `42em` prose column squeeze so prose fills the reading pane comfortably with clean side padding (keeping WenKai 400/500 weights, zero faux bold, `0.7em` spacing, `1.8` line-height).
2. **Part B — Companion Layout, Dual-Monitor DPI & `旅途随行` Collision Avoidance (`CompanionStage.tsx`, `StarBroochArc.tsx`, `MascotCanvas.tsx`, `desktopLayout.ts`, `useFreeWindowSize.ts`, `window_manager.rs`, `lib.rs`, `embedded.rs`)**:
   - Unify companion widget anchoring relative to `mascot` and eliminate destructive per-widget `clampOffset` mutation on edit-exit/resize (use whole-scene translation / non-destructive visual clamping).
   - Add `ChatPanel` collision avoidance to `StarBroochArc` (`旅途随行`), auto-close menu on `ChatPanel` interaction, and show dashed popover footprint preview in layout edit mode.
   - Fix modal close restore order (`set_position` before `set_size` with `inner_size`) and preserve `elaina_desktop_layout` across modal open/close.
   - Fix mixed-DPI dual-monitor alignment: include `dpr` in `MascotCanvas` change detection, handle `WindowEvent::ScaleFactorChanged` in `lib.rs`, reconcile `GetDpiForWindow` vs stale `css_ratio` in `embedded.rs`, and protect `elaina_companion_zoom` from transient DPI ratios.

### Verification Plan
- `cargo test -p elaina-companion-stage`, `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-tauri --lib`, `ELAINA_SKIP_WEB_BUILD=1 cargo check --workspace`
- `npm --prefix elaina-rs/Web run build` (14 gates), `check-theater-stage.mjs`, `check-theater-compat-runtime.mjs` (Scenarios A–L)
- Deploy Debug via `deploy-debug.ps1 -NoRestart -SkipWeb` and update Result Record (hold Git commit/Release/push until live Debug acceptance).

### Result Record (Part A Theater UI Chrome Unification + Part B Companion Layout, Dual-Monitor DPI & Brooch Collision)
- **Changed**:
  - **Part A (Theater UI)**: `Web/src/UI/Theater/{TheaterTopBar.tsx,TheaterWindow.tsx,TheaterFolio.css,TheaterCodexView.tsx,TheaterCardWorkshop.tsx,TheaterComposerToolbar.tsx,TheaterStageOverlays.tsx,TheaterStatusDockWing.tsx,TheaterInteractionOverlays.tsx}`, `Web/src/UI/Theater/overlays/{TheaterCatalogDrawer,TheaterCgStudioModal,TheaterGalleryModal,TheaterNotesDrawer,TheaterOpeningPickerModal,TheaterPresetTuningDrawer,TheaterWideStatusModal}.tsx`, `Web/src/UI/Theater/renderers/TavernCompatRenderer.tsx`, `Web/scripts/{check-theater-stage.mjs,check-theater-compat-runtime.mjs}`: restored flat 1-click top bar, added Minimize (`—`) & Maximize/Restore (`□`/`❐`) + double-click header maximize, unified all sub-panels/drawers/modals/popovers under `data-modern-chrome="1"` + `.theater-subpanel` for adaptive light/dark (`grimoire` `data-modern-chrome="0"` unchanged), and lifted `.tavern-prose-column` `max-width: 42em` -> `max-width: none`.
  - **Part B (Companion Frontend & Rust)**: `Web/src/UI/{CompanionStage.tsx,StarBroochArc.tsx}`, `Web/src/components/MascotCanvas.tsx`, `Web/src/Service/{desktopLayout.ts,useFreeWindowSize.ts}`, `crates/tauri/src/{window_manager.rs,lib.rs}`, `crates/companion-stage/src/embedded.rs`: anchored all companion widgets relative to `mascotBaseRect`, replaced destructive 220ms per-widget `clampOffset` loop with non-destructive whole-scene group recovery, added `resolveFolioPlacement` / `menuTopOffsetPx` `ChatPanel` collision avoidance + auto-close on `ChatPanel` interaction + edit-mode `224x400` footprint preview, preserved `elaina_desktop_layout` across modal restore with `set_position` before `set_size` (`inner_size`) + DPI-drift correction, handled `WindowEvent::ScaleFactorChanged` (`companion-scale-changed`), reconciled `GetDpiForWindow` via `resolve_effective_stage_scale`, and added `dpr` tracking in `MascotCanvas`.
- **Verified**:
  - `cargo test -p elaina-companion-stage`: **26 passed; 0 failed**.
  - `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-tauri --lib`: **38 passed; 0 failed**.
  - `ELAINA_SKIP_WEB_BUILD=1 cargo check --workspace`: **PASSED**.
  - `npm --prefix Web run build` (`tsc` + all 14 project gates + `vite build` `2.10s`): **PASSED**.
  - `node Web/scripts/check-theater-stage.mjs`: **PASSED**.
  - `node Web/scripts/check-theater-compat-runtime.mjs` (unit + budget `141.6 KB / 700 KB` + Playwright Scenarios A–L): **PASSED**.
  - `node scripts/check-doc-links.mjs`: **PASSED** (190 links in 52 files).
- **Startup Sync Result**: Debug `Startup/elaina-tauri-debug.exe` (`58.8 MB`, SHA-256 `52082A055576EB25F506D301970DE667E359BC772B0AF1BBC0325B934918B882`, deployed via `deploy-debug.ps1 -NoRestart -SkipWeb`).
- **Remaining Unverified Boundary**: Live desktop acceptance in Debug (flat Theater topbar + min/max, adaptive light/dark drawers/codex/popovers, wide prose, Companion layout persistence across save/modal/dual-monitor mixed-DPI switches, and `旅途随行` avoiding `落墨`) awaits user check before commit/Release/push.
- **Commit**: `e82e4b93`.


---

## Sandbox `parentWindow` Alias Shim & `SillyTavern.saveSettingsDebounced` Fix

### Scope & Goals
- Fix `Meowssiah` Cat Oracle option panel (`直接发送` & `增量填入`) failing silently on `SecurityError` when reading `parentWindow?.HTMLTextAreaElement` / `parentWindow?.Event` after `const parentWindow = window.parent;` in cross-origin `elaina-sandbox` iframes (`Web/src/Sandbox/host.ts`).
- Add `window.__elainaVirtualParentWindow` (with virtual `document` incl. `querySelectorAll`, `HTMLTextAreaElement`, `HTMLInputElement`, `Event`, `SillyTavern`, `TavernHelper`, and safe `postMessage`) and extend `rewriteLegacyParentDomScript` to rewrite `= window.parent` / `= window.top` assignments safely; verify `send_textarea` value setter + `send_but.click()` routes cleanly to `/setinput` (for `增量填入`) and `/send` (for `直接发送`).
- Add `saveSettingsDebounced` no-op shim on `SillyTavern` and `SillyTavern.getContext()` (`Web/src/Sandbox/tavernBridge.ts`) to silence the mode-toggle diagnostic warning.
- Add Playwright regression test in `check-theater-compat-runtime.mjs`, verify all Web gates, and sync `Startup/elaina-tauri-debug.exe`.

### Result Record (Sandbox `parentWindow` Alias Shim & `SillyTavern.saveSettingsDebounced`)
- **Changed**:
  - `Web/src/Sandbox/host.ts`: added `querySelectorAll(sel)` to `win.__elainaVirtualParentDoc` (`#send_textarea`, `#send_but`, `iframe -> []`), installed `win.__elainaVirtualParentWindow` (`document`, live `SillyTavern`/`TavernHelper`/`jQuery`/`$` getters, `HTMLTextAreaElement`, `HTMLInputElement`, `Event`, `MouseEvent`, `KeyboardEvent`, `CustomEvent`, safe `postMessage`), extended `rewriteLegacyParentDomScript` to rewrite aliased `window.parent`/`window.top` and non-shadowed `parent` expressions (preserving `.postMessage`), and tuned `scheduleSetInput` debounce to `100ms` (cancelled by `sendButton.click()` so `直接发送` emits `/send` only with 0 `/setinput`).
  - `Web/src/Sandbox/tavernBridge.ts`: exposed `saveSettingsDebounced`, `saveSettings`, and `saveMetadataDebounced` on both `window.SillyTavern` and `SillyTavern.getContext()`, and persisted `extensionSettings` across `getContext()` calls within the iframe.
  - `Web/src/UI/Theater/{TheaterQuillComposer.tsx,TheaterWindow.tsx}`: added `mode: "replace"` to `restoreDraft` and updated `handleWidgetSetInputStable` to emit `mode: "replace"` with a monotonic ID so repeated `增量填入` clicks update non-empty composer drafts cleanly.
  - `Web/scripts/{check-theater-stage.mjs,check-theater-compat-runtime.mjs}`: added Section 26 static assertions and Playwright Scenario M running inside an opaque cross-origin `sandbox="allow-scripts"` iframe (`直接发送` `/send` only, 2-click `增量填入` `/setinput`, `closeOptionFrame` `querySelectorAll('iframe')`, `SillyTavern.saveSettingsDebounced()` + `getContext().saveSettingsDebounced()`, 0 `scriptErrors`/0 `missingApis`).
- **Verified**:
  - `npm --prefix Web run build` (`tsc` + all 14 project gates + `vite build` `3.73s`): **PASSED**.
  - `node Web/scripts/check-theater-stage.mjs` (incl. Section 26): **PASSED**.
  - `node Web/scripts/check-theater-compat-runtime.mjs` (unit + budget `141.6 KB / 700 KB` + Playwright Scenarios A–M): **PASSED**.
  - `node scripts/check-doc-links.mjs`: **PASSED**.
- **Startup Sync Result**: Debug `Startup/elaina-tauri-debug.exe` (`58.8 MB`, SHA-256 `D94773673098E2AF722D3774AE124F07772CCA136334A9C67982A6763BD4BD86`, deployed via `deploy-debug.ps1 -NoRestart -SkipWeb`).
- **Remaining Unverified Boundary**: Live interactive test on the real `Meowssiah` Cat Oracle panel (`直接发送`, repeated `增量填入`, and mode toggle without diagnostic warnings) awaits user acceptance in the deployed Debug build before commit/Release/push.
- **Commit**: `e82e4b93`.


---

## Per-Segment HTML/Prose Splitting in `tavern_compat` (Dialogue Highlight Preservation Alongside Raw `<details>` Status Bars)

### Scope & Goals
- Fix `TavernCompatRenderer.tsx` and `TheaterCanvasStreamView.tsx` bypassing `TheaterStaticRichText` (losing dialogue color and worldbook gloss underlines) across an entire page whenever the LLM outputs a raw HTML `<details>...</details>` status bar at the end of a `prose` block.
- Add balanced top-level HTML block splitting + per-paragraph `hasRichInlineStyledHtml` routing in `tavernCompatPipeline.ts` so plain-text prose paragraphs always render via `TheaterStaticRichText` while `<details>` / styled HTML fragments render cleanly via `TheaterLightShadowWidget`.
- Verify against Turn 7 of `theater_1798060775103_92.json`, add regression checks in `check-theater-stage.mjs` and `check-theater-compat-runtime.mjs`, and sync `Startup/elaina-tauri-debug.exe`.

### Result Record (Per-Segment HTML/Prose Splitting in `tavern_compat`)
- **Changed**:
  - `Web/src/UI/Theater/renderers/tavernCompatPipeline.ts`: moved `splitTavernProseParagraphs` here (re-exported from `TavernCompatRenderer.tsx`) and added balanced `splitTavernProseAndHtmlSegments(text)` extracting top-level `<details>`/`<table>`/`<div>`/`<section>`/`<blockquote>`/`<style>` blocks (attaching leading `<style>` to an immediately following HTML block, tracking nested same-tag depth and quoted attributes) while splitting surrounding text per-paragraph (`hasRichInlineStyledHtml(para)` -> `{ kind: "html", isBlockHtml: false }`, otherwise `{ kind: "prose" }`).
  - `Web/src/UI/Theater/renderers/{TavernCompatRenderer.tsx,TheaterCanvasStreamView.tsx}`: replaced whole-block `hasRichInlineStyledHtml(block.text)` routing with `splitTavernProseAndHtmlSegments(block.text)` so contiguous plain prose paragraphs always render via `<TheaterStaticRichText>` (preserving dialogue color and worldbook gloss underlines) while HTML segments render via `<TheaterLightShadowWidget preserveWhitespace={!item.isBlockHtml} />`.
  - `Web/scripts/{check-theater-stage.mjs,check-theater-compat-runtime.mjs}`: added Section 27 assertions (balanced multi-line `<details>` + inline `<span>` + plain prose + optional real Turn 7 fixture `theater_1798060775103_92.json`) and extended Playwright Scenario L2 to verify dialogue span inline coloring alongside Shadow DOM `<details><summary>状态栏</summary>`.
- **Verified**:
  - `npm --prefix Web run build` (`tsc` + all 14 project gates + `vite build` `3.72s`): **PASSED**.
  - `node Web/scripts/check-theater-stage.mjs` (incl. Section 27 + real Turn 7 fixture): **PASSED**.
  - `node Web/scripts/check-theater-compat-runtime.mjs` (unit + budget `141.6 KB / 700 KB` + Playwright Scenarios A–M, incl. L2 dialogue color + `<details>` Shadow DOM): **PASSED**.
  - `node scripts/check-doc-links.mjs`: **PASSED**.
- **Startup Sync Result**: Debug `Startup/elaina-tauri-debug.exe` (`58.8 MB`, SHA-256 `F678AE5644DC779B751C892BC135372870383805B61AC39E2DF3A70891BB6CDC`, deployed via `deploy-debug.ps1 -NoRestart -SkipWeb`).
- **Remaining Unverified Boundary**: Live visual check on Turn 7 in the deployed Debug build (dialogue color, worldbook gloss underlines, and compact `<details>` foldout spacing) awaits user acceptance before commit/Release/push.
- **Commit**: `e82e4b93`.


---

## Universal Worldbook Image Trigger Protection, Local Gallery Auto-Lorebook & Sparks Relay-HTML Guard

### Scope & Goals
1. **Protect Card Worldbook `<details><summary>` from SPreset Filter (`Web/src/Sandbox/presetRuntime.ts`)**:
   - Temporarily shield HTML `<summary>`/`</summary>` tags inside `<details>...</details>` blocks of `role === "system"` prompt messages before running SPreset `FinalRequestProcessing` (preventing `Meowssiah`'s `isValidWiChunk = !s.includes('</summary>')` from deleting card status-bar headers & `[[ARIKA_GALLERY_ICON]]`), and restore `</summary>` in returned `request.messages`, `chatMetadata`, and `chatExtraUpdates`.
2. **Auto-Invalidate Stale `catgod_oracle.ledger` (`crates/core/src/runtime/theater/turn_engine.rs`, `mod.rs`)**:
   - When a session's persisted `chatMetadata.catgod_oracle.ledger` has `baseD0Chunks: []` while the current turn actually injects `@D0` worldbook entries (e.g. sessions started before CCv2 `AtDepth` auto-heal), or when card lorebook / linked worldbooks are edited, automatically reset the stale ledger so `@D0` status-bar & image rules activate immediately at `@D0`.
3. **Automatic Local-Gallery `@D1` Worldbook Synthesis + Markdown Gallery Resolution (`helpers.rs`, `Web/src/UI/Theater/theaterRichText.ts`, `TheaterStyledRun.tsx`)**:
   - When a card has local gallery image files AND its own lorebook/regexes do NOT already define image output rules, automatically inject a concise `@D1` (`order: 82`) worldbook entry listing up to 24 local filenames with `![描述](文件名)` trigger format (zero conflict with cards that already have native worldbook image rules).
   - Ensure Markdown `![alt](filename)` runs in `TheaterStaticRichText` resolve local gallery filenames via `resolveLocalGalleryOverride`.
4. **Sparks Relay-HTML Guard (`helpers.rs`, `memory_ops.rs`)**:
   - Reject HTML/CSS refusal cards (`<div>`, `<style>`, CSS selector rules like `.xy6{...}`) inside `parse_generated_sparks_list` and return a clear actionable error in `generate_sparks` instead of displaying CSS lines as sparks.

### Verification Plan
- `cargo test -p elaina-core --lib -- theater prompt_assembler`
- `ELAINA_SKIP_WEB_BUILD=1 cargo check --workspace`
- `npm --prefix elaina-rs/Web run build`, `check-theater-stage.mjs`, `check-theater-compat-runtime.mjs`
- Sync `Startup/elaina-tauri-debug.exe` via `deploy-debug.ps1 -NoRestart -SkipWeb` and update Result Record.

### Result Record (Worldbook `<details><summary>` Shielding, Local Gallery Auto-Lorebook, Sparks Relay-HTML Guard & Dark-Mode Sub-Panel Contrast)
- **Changed**:
  - `Web/src/Sandbox/presetRuntime.ts`: exported `ELAINA_HTML_SUMMARY_CLOSE_SENTINEL` (`</__elaina_html_summary__>`), `shieldDetailsSummaryInText`, `restoreDetailsSummaryInText`, `shieldRequestSystemDetailsSummaries`, and `restoreDetailsSummaryDeep`; shields `</summary>` inside `<details>...</details>` blocks of `role === "system"` prompts before SPreset `FinalRequestProcessing` (leaving standalone `<summary>` and `assistant` turns untouched) and restores `</summary>` in `finally` across `req.messages`, `chatMetadata`, `chat[*].extra` (`chatExtraUpdates`), and `__catgodFinalSentPayload`.
  - `crates/core/src/runtime/theater/{helpers.rs,mod.rs,turn_engine.rs,memory_ops.rs,tests.rs}`:
    - Auto-invalidated stale `catgod_oracle.ledger` (`baseD0Chunks: []`) and historical `extra.catgod_oracle` / `activeD0Chunks` snapshots whenever `@D0` worldbook hits are active or card lorebook / linked worldbooks are edited/saved/imported/deleted/mounted/healed.
    - Added `card_has_native_image_rules`, `scan_card_local_gallery_filenames(card_id, 24)`, and `build_local_gallery_worldbook_hit` synthesizing a concise `@D1` (`depth: 1`, `order: 82`, `role: system`) local gallery catalog ONLY when local gallery images exist on disk and the card defines no native image rules.
    - Hardened `parse_generated_sparks_list` to reject upstream relay HTML/CSS refusal cards (`<div>`, `<style>`, CSS selector blocks like `.xy6{...}`) and return an actionable error in `generate_sparks`.
  - `Web/src/UI/Theater/theaterRichText.ts`: extended `tokenizeMarkdownSegment` so bare local gallery filenames (`![alt](cg_smile.png)`, `![alt](scenes/night rain.webp)`, `![alt](<my img.png>)`) parse into `inlineImage` runs resolved by `TheaterInlineImagePlate` (`resolveLocalGalleryOverride` + `subscribeLocalGalleryChanges` + click-to-lightbox).
  - `Web/src/UI/Theater/TheaterFolio.css`: added exhaustive dark-mode contrast overrides strictly scoped to `[data-modern-chrome="1"][data-adaptive-dark="1"]` and `[data-stage-theme="nocturne"]` (leaving light adaptive & `grimoire` untouched), mapping all dark-ink hex classes (`#1..#9`) to readable light ink (`#F3F4F6`/`#D1D5DB`/`#9CA3AF`/`var(--card-accent-ink)`), all light cream/parchment/white fills to dark slate (`#20232A`/`#17191E`), and selected/active items (e.g. `Meowssiah-2.1.9-3` in `藏书阁`) to elevated accent-tinted dark slate (`color-mix(in srgb, var(--card-accent) 18%, #1E2128)`) with `#F9FAFB` badges.
  - `Web/scripts/{check-theater-stage.mjs,check-theater-compat-runtime.mjs}`: added Sections 28 & 29 (`![alt](cg_smile.png)` parsing + `presetRuntime.ts` `<details><summary>` Meowssiah filter round-trip) and Playwright checks L2b (end-to-end local-gallery image resolution + lightbox) & L7b (dark adaptive `藏书阁` computed luminance `bgLum < 0.25`, `textLum > 0.45` across unselected presets, selected `Meowssiah-2.1.9-3` + badges, and all 4 style cards).
- **Verified**:
  - `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-core --lib -- theater prompt_assembler`: **64 passed; 0 failed** (incl. new `parse_generated_sparks_list_rejects_html_css_refusal_cards_and_keeps_valid_lists`, `stale_catgod_oracle_ledger_auto_resets_when_d0_worldbook_active_and_on_lorebook_edit`, and `local_gallery_d1_worldbook_synthesizes_only_without_native_image_rules`).
  - `ELAINA_SKIP_WEB_BUILD=1 cargo check --workspace`: **PASSED**.
  - `npm --prefix Web run build` (`tsc` + all 14 project gates + `vite build` `3.65s`): **PASSED**.
  - `node Web/scripts/check-theater-stage.mjs` (incl. Sections 28–29): **PASSED**.
  - `node Web/scripts/check-theater-compat-runtime.mjs` (unit + budget `141.6 KB / 700 KB` + Playwright Scenarios A–M incl. L2b & L7b): **PASSED**.
  - `node scripts/check-doc-links.mjs`: **PASSED**.
- **Startup Sync Result**: Debug `Startup/elaina-tauri-debug.exe` (`58.8 MB`, SHA-256 `E04A46102A10CD067D317859AEAD3A01330FDDF0BDAD6142618B14D5C8D4BBE9`, deployed via `deploy-debug.ps1 -NoRestart -SkipWeb`).
- **Remaining Unverified Boundary**: Live interactive verification in the deployed Debug build (`阿里卡` `@D0` status-bar & `[[ARIKA_GALLERY_ICON]]` surviving `Meowssiah`, auto-resetting stale `catgod_oracle.ledger`, universal local-gallery image generation on a non-native-CG card, Gemini relay HTML refusal error handling on sparks, and dark adaptive `藏书阁` readability) awaits user acceptance before final commit/Release/push.
- **Commit**: `e82e4b93`.

---

## TavernCompat Native Status Panel Default, Dark-Mode `TheaterStatusCard` Contrast & Quick Font-Size Controls

### Scope & Goals
1. **Default to Card Native HTML Status Panel (`card_html`) in `tavern_compat` (`TheaterWindow.tsx`)**:
   - When `effectiveRenderPipeline === "tavern_compat"` and `cardHtmlWidgets.statusWidgets.length > 0`, default the active dossier view to `"card_html"` (so expanding `本幕状态档案` or opening `状态档案` immediately presents the card's native HTML status bar instead of raw MVU `羊皮纸档案`, while keeping manual switching to `羊皮纸档案` intact and leaving `grimoire` mode's `"grimoire"` default unchanged).
2. **Dark & Light Modern Surface Styling for `TheaterStatusCard` (`TheaterFolio.css`, `theaterRenderPrimitives.tsx`)**:
   - Add scoped dark-mode overrides for `.theater-status-card` under `[data-modern-chrome="1"][data-adaptive-dark="1"]` and `[data-stage-theme="nocturne"]` (dark slate card/borders, light high-contrast text values/keys/counts, dark translucent tinted pills instead of bright cream/white badges) plus clean neutral modern tokens in light modern mode — without affecting `grimoire` `parchment`.
3. **Quick `A- / 字号 / A+` Controls in `视图 ▾` Popover & Comfortable Default Font Size (`TheaterTopBar.tsx`, `TheaterWindow.tsx`, `theaterTypography.ts`)**:
   - Raise default `baseFontSize` from `15.5` to `16.5` (and align `Ctrl+0` reset to `16.5`).
   - Add an inline `正文字号` row (`A-` / `${baseFontSize}px` reset / `A+`) inside the `视图 ▾` popover in `TheaterTopBar.tsx`.

### Verification Plan
- `npm --prefix E:\Elaina\elaina-rs\Web run build` (`tsc` + 14 gates + `vite build`)
- `node E:\Elaina\elaina-rs\Web\scripts\check-theater-stage.mjs`
- `node E:\Elaina\elaina-rs\Web\scripts\check-theater-compat-runtime.mjs` (incl. Playwright assertions for `card_html` default in `tavern_compat`, dark-mode `.theater-status-card` luminance contrast, and `视图 ▾` `A- / A+` font-size adjustment)
- `node E:\Elaina\elaina-rs\scripts\check-doc-links.mjs`
- Sync `Startup/elaina-tauri-debug.exe` via `deploy-debug.ps1 -NoRestart -SkipWeb` and update Result Record.

### Result Record (TavernCompat Native Status Panel Default, Dark-Mode `TheaterStatusCard` Contrast & Quick Font-Size Controls)
- **Changed**:
  - `Web/src/UI/Theater/TheaterWindow.tsx`: replaced static `"grimoire"` `leftDossierView` state with `dossierViewOverride` (auto-resetting to `null` on `activeSession?.id` / `activeCard?.id` / `effectiveRenderPipeline` change) + derived `leftDossierView = dossierViewOverride ?? (effectiveRenderPipeline === "tavern_compat" && cardHtmlWidgets.statusWidgets.length > 0 ? "card_html" : "grimoire")`, updated `handleOpenWideStatusFromToolbar` to default to `"card_html"` in `tavern_compat` unless the user explicitly selected `"grimoire"` (`grimoire` mode default unchanged), updated `handleAdjustFontSize("reset")` to `16.5` (preserving `.5` increments in `12..24`), and wired `onAdjustFontSize={handleAdjustFontSize}` to `TheaterTopBar`.
  - `Web/src/UI/Theater/renderers/theaterRenderPrimitives.tsx` & `Web/src/UI/Theater/TheaterFolio.css`: added semantic class hooks on `TheaterStatusCard` (`.theater-status-card-icon`, `.theater-status-card-title`, `.theater-status-field-key`, `.theater-status-field-value`, `.theater-status-pill[data-tone]`, etc.) and strictly scoped CSS rules for light modern (`[data-modern-chrome="1"]:not([data-adaptive-dark="1"])` -> `#F8F9FB` porcelain) and dark modern (`[data-modern-chrome="1"][data-adaptive-dark="1"]` & `[data-stage-theme="nocturne"]` -> `#1D2027` slate card, `#F3F4F6`/`#D1D5DB` ink, dark translucent tinted pills; `grimoire` `parchment` untouched).
  - `Web/src/UI/Theater/{theaterTypography.ts,TheaterTopBar.tsx}`: raised default `baseFontSize` from `15.5` to `16.5` (preserving existing saved `localStorage` values) and added a compact `正文字号` row (`A-` / `${baseFontSize}px` reset / `A+`, tooltip `Ctrl+= / Ctrl+- / Ctrl+0`) inside the `视图 ▾` popover.
  - `Web/scripts/{check-theater-stage.mjs,check-theater-compat-runtime.mjs}`: added Section 30 assertions and Playwright checks L7c–L7d verifying `card_html` default with MVU `statData` + `statusWidget`, dark `.theater-status-card` text & pill luminance (`bgLum < 0.25`, `textLum > 0.45`), and `视图 ▾` `A+` / `A-` live computed prose `fontSize` updates (`16.5px` -> `17.5px` -> `16.5px`).
- **Verified**:
  - `npm --prefix Web run build` (`tsc` + all 14 project gates + `vite build` `4.47s`): **PASSED**.
  - `node Web/scripts/check-theater-stage.mjs` (incl. Section 30): **PASSED**.
  - `node Web/scripts/check-theater-compat-runtime.mjs` (unit + budget `141.6 KB / 700 KB` + Playwright Scenarios A–M incl. L7c–L7d): **PASSED**.
  - `node scripts/check-doc-links.mjs`: **PASSED**.
- **Startup Sync Result**: Debug `Startup/elaina-tauri-debug.exe` (`58.8 MB`, SHA-256 `F405F32C551587FEF1D15F02582F21C850454253907BAE3E861933D18F4EC8F6`, deployed via `deploy-debug.ps1 -NoRestart -SkipWeb`).
- **Remaining Unverified Boundary**: Live interactive check in the deployed Debug build (`tavern_compat` defaulting to `卡内原版面板` on MVU+HTML cards like `林柔柔与林卿苒`, dark-mode `羊皮纸档案` `.theater-status-card` readability, and `视图 ▾` `A-/A+` font controls) awaits user acceptance before final commit/Release/push.
- **Commit**: `e82e4b93`.

---

## Theater Startup & Runtime Performance Optimization (Slim Catalog IPC, Warm Load, Parallel Mount & Deferred Heavy Work)

### Scope & Goals
Eliminate the measured multi-second open latency of 《妮可冒险谭》 (Theater) diagnosed via end-to-end backend/frontend profiling (`44.59 MB` `theater_state` IPC on every open/mutation, synchronous `55 MB` cold load + redundant re-serialization hashing, disk `proxy_cache/` deletion on close, serial `getState` -> `getSession` waterfall, eager multi-MB regex/gallery scans, and uncapped historical stream rendering):
1. **Slim `theater_state` + On-Demand `theater_card` IPC (`crates/core/src/runtime/theater/`, `Web/src/Service/theaterApi.ts`)**:
   - Extend `theater_state` with optional `{ slim?: boolean, activeCardId?: string | null }` (default `slim: false` for full backward compatibility): when `slim: true`, return full data for `activeCardId` (`isSummary: false`) and lightweight summaries (`isSummary: true`, `lorebookCount`, `regexCount`, `tavernHelperScriptCount`, `alternateGreetingCount`, `hasTavernFrontend`, `summaryPreview`) for all other cards (~35 KB vs 44.5 MB, >97% IPC reduction).
   - Add read command `theater_card` (`{ cardId }`) returning a single full `CharacterCard` on demand.
2. **Fast Cold `load_catalog` + Cached Session Summaries + Idle Pre-Warm (`crates/core/src/runtime/theater/mod.rs`, `crates/tauri/src/lib.rs`)**:
   - Eliminate redundant 55 MB `serde_json::to_writer` re-serialization hashing during `load_catalog` (avoiding re-serializing every loaded card/session/preset just to seed `SplitStorageTracker`).
   - Cache per-session summary metadata (`greeting_index`, `opening_preview`) so `snapshot()` does not re-run regex stripping across all 32 sessions on every call.
   - Pre-warm `TheaterManager` catalog load on a low-priority background `spawn_blocking` task shortly after companion startup settles (~1.5s delay) so first Theater open hits RAM immediately.
3. **Preserve Persistent `proxy_cache/` Disk Cache on Close (`crates/tauri/src/sandbox_protocol.rs`, `window_manager.rs`)**:
   - Split `SandboxProxyCache::purge_memory()` (called on Theater close) from full disk purge so cached external card fonts/images stay warm on disk across reopens.
4. **Parallel Mount Waterfall, Warm Module Cache & Lazy Heavy Work (`Web/src/UI/Theater/`)**:
   - Persist `lastCardId` alongside `lastSessionId` in `theaterReadingMemory` and fire `getState({ slim: true, activeCardId })` + `getSession(lastSessionId)` in parallel on mount, hydrating immediately from a module-level warm cache on reopen while refreshing silently in background.
   - Add `ensureFullCard(cardId)` on-demand hydration when switching cards or opening Opening Picker / Codex / Card Workshop; render `CatalogDrawer` badges/counts directly from slim summary fields.
   - Defer `collectCardGalleryItems` off first paint (idle/lazy on modal open), gate closed-modal memos (`bookcaseData`, `chapterIndexEntries`, `classifiedActiveOpenings`), deduplicate `cardHtmlWidgets` from `preparedActiveTavernPage`, defer `TheaterSessionScriptHost` iframe mount past first paint with cached script transforms, skip redundant empty-gallery `elaina_sandbox_patch_state`, and cap initial `TheaterCanvasStreamHistory` to 6 recent floors with "加载更早幕次".

### Verification Plan
- `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-core --lib -- theater prompt_assembler` (incl. new slim `theater_state` payload size & `theater_card` tests + storage dirty-hash round-trip test)
- `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-tauri --lib` & `cargo check --workspace`
- `npm --prefix E:\Elaina\elaina-rs\Web run build` (`tsc` + 14 gates + `vite build`)
- `node E:\Elaina\elaina-rs\Web\scripts\check-theater-stage.mjs` & `check-theater-compat-runtime.mjs` (incl. Playwright slim-catalog hydration + `TheaterCanvasStreamHistory` cap tests)
- `node E:\Elaina\elaina-rs\scripts\check-doc-links.mjs`
- Sync `Startup/elaina-tauri-debug.exe` via `deploy-debug.ps1 -NoRestart -SkipWeb` and update Result Record with measured before/after payload & timing numbers.

### Result Record (Theater Startup & Runtime Performance Optimization)
- **Changed**:
  - **Rust Backend (`crates/core/src/runtime/{mod.rs,settings/mod.rs,theater/{dispatch.rs,mod.rs,helpers.rs,models.rs,tests.rs}}`, `crates/tauri/src/{lib.rs,sandbox_protocol.rs,window_manager.rs}`)**:
    - Extended `theater_state` with `{ slim?: bool, activeCardId?: Option<String> }` (`active_card_id` alias) returning full JSON (`isSummary: false`) for `activeCardId` and slim summary JSON (`isSummary: true`, `lorebookCount`, `regexCount`, `tavernHelperScriptCount`, `alternateGreetingCount`, `hasTavernFrontend`, `summaryPreview`, `galleryDir`) for all other cards (~34.6 KB card index vs 44.51 MB full cards, ~99.9% inactive-card IPC reduction), and added `theater_card` (`{ cardId }` -> `{ ok: true, card }`).
    - Replaced `hash_json_streaming` on `load_catalog` with direct `fnv1a_bytes(&bytes)` over the bytes already read from disk (eliminating ~55 MB of redundant `serde_json::to_writer` re-serialization on load), and added `session_summary_cache` keyed by `(updated_at, greeting_index, turns.len(), opening_text_len)` so `snapshot_with_options` skips repeated per-session regex preview scans.
    - Added `TheaterManager::prewarm_catalog()` / `AppRuntime::prewarm_theater_catalog()` triggered 1500 ms after companion startup via background `spawn_blocking` (skipped under `--low-memory-sleep`), and offloaded `theater_state` / `theater_card` / `theater_session` / `theater_preset_storage` / `theater_card_gallery_files` reads in `handle_settings_read_async` onto `tokio::task::spawn_blocking`.
    - Added `SandboxProxyCache::purge_memory()` (clearing RAM LRU only while keeping `Data/Theater/proxy_cache/` disk files intact) and switched Theater close/switch in `window_manager.rs` from `purge()` to `purge_memory()`.
  - **Frontend (`Web/src/Service/{commandBus.ts,theaterApi.ts}`, `Web/src/UI/Theater/{TheaterWindow.tsx,theaterReadingHelpers.ts,cardCompatibility.ts,TheaterSessionScriptHost.tsx,TheaterHtmlWidget.tsx,TheaterManuscriptStage.tsx,TheaterStageOverlays.tsx,TheaterCardWorkshop.tsx}`, `Web/src/UI/Theater/overlays/TheaterCatalogDrawer.tsx`, `Web/src/UI/Theater/hooks/useTheaterGalleryCache.ts`, `Web/src/UI/Theater/renderers/TheaterCanvasStreamView.tsx`, `Web/scripts/{check-theater-stage.mjs,check-theater-compat-runtime.mjs}`)**:
    - Wired `theaterApi.getState({ slim: true, activeCardId })` + `theaterApi.getCard(cardId)`, added `lastCardId` reading memory persistence, parallelized `loadState()` (`Promise.all([getState, getSession])`) and `handleSelectSession`, added module-level `theaterWarmCache` + deduplicated `ensureFullCard(cardId)` hydration (clearing cached non-active cards in `refreshTheaterCatalog`), added O(1) `card.isSummary` fast-path in `analyzeCardCompatibility`, and updated `TheaterCatalogDrawer` to display `lorebookCount` / `alternateGreetingCount` / `hasTavernFrontend`.
    - Derived `cardHtmlWidgets` directly from `preparedActiveTavernPage` (removing duplicate display-regex pass), gated `bookcaseData`, `chapterIndexEntries`, `classifiedActiveOpenings`, and synchronous `collectCardGalleryItems` (idle-cached badge count), added 48-entry LRU `scriptTransformCache` + post-paint deferred iframe mount in `TheaterSessionScriptHost`, normalized empty `localGallery` in `TheaterHtmlWidget` `heavySig`, and capped initial `TheaterCanvasStreamHistory` to 6 historical floors with `↑ 加载更早 N 幕` (`+10`/click, reset per session).
- **Verified**:
  - `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-core --lib -- theater prompt_assembler`: **66 passed; 0 failed** (incl. `snapshot_slim_mode_strips_inactive_cards_preserves_active_and_get_card_hydrates` & `load_catalog_raw_byte_hashing_preserves_dirty_tracking_without_rewriting_untouched_files`).
  - `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-tauri --lib`: **39 passed; 0 failed** (incl. `proxy_purge_memory_clears_ram_while_preserving_disk_cache`).
  - `ELAINA_SKIP_WEB_BUILD=1 cargo check --workspace`: **PASSED**.
  - `npm --prefix Web run build` (`tsc` + all 14 project gates + `vite build` `4.45s`): **PASSED**.
  - `node Web/scripts/check-theater-stage.mjs` (incl. Section 31): **PASSED**.
  - `node Web/scripts/check-theater-compat-runtime.mjs` (unit + budget `141.6 KB / 700 KB` + Playwright Scenarios A–M incl. L3b slim catalog, L7 `theater_card` hydration, L7e 6-floor stream history cap + `加载更早 3 幕` expansion): **PASSED**.
  - `node scripts/check-doc-links.mjs`: **PASSED**.
- **Startup Sync Result**: Debug `Startup/elaina-tauri-debug.exe` (`59.0 MB`, SHA-256 `43F71E97DA65E92A27829027D74D2ED6FEBA45B2FFFF568EDCA0AD64317C454F`, deployed via `deploy-debug.ps1 -NoRestart -SkipWeb`).
- **Remaining Unverified Boundary**: Real-device interactive latency measurement on cold first open vs warm reopen of 《妮可冒险谭》 across the user's 66-card / 32-session library (including Catalog Drawer hydration, Workshop/Codex edits, and `proxy_cache/` disk hit across close/reopen) awaits live Debug acceptance before final Git commit / Release build / push.
- **Commit**: `e82e4b93`.

---

## Local Uncensored Chinese TTS (`Kokoro-82M-v1.1-zh` Pure Rust `ort`) & Theater Reader UI

### Scope & Goals
Add a 100% local, zero-moderation, zero-Python Chinese TTS engine and full Theater narrative reading experience:
1. **Ready-to-Run Kokoro-v1.1-zh Bundle (`Voice/Engines/KokoroZh/`)**:
   - Download official pre-exported `kokoro-multi-lang-v1_1.tar.bz2` (`model.onnx`, `voices.bin`, `tokens.txt`, `lexicon-zh.txt`, `lexicon-us-en.txt`) — no local PyTorch/conversion tools.
2. **Pure Rust `ort` Kokoro Chinese Engine + RP Prosody & Voice Blending (`crates/tts-native/src/kokoro_zh.rs`, `crates/core/src/service/speech/tts.rs`)**:
   - Reuse existing dynamic `onnxruntime.dll` (`ort = 2.0.0-rc.11`, CPU execution, zero GPU VRAM contention, idle unload).
   - Custom RP/novel Chinese G2P frontend (longest-match `lexicon-zh.txt` + `lexicon-us-en.txt`, numeral reader, natural pause mapping for `……`/`——`/`~`/dialogue cadence, safe auto-chunking under 510 tokens with crossfade).
   - Support all 103 speakers (`zf_*`/`zm_*`/EN) plus linear **Voice Blending** recipes (e.g., `zf_001*0.65+zf_003*0.35`).
   - Register `kokoro-zh-native` in `TtsService` (24 kHz WAV cached in `Data/tts_cache/`, mixed ZH+EN preflight support, `theater_tts_voices` read command).
3. **Theater Reader Engine & Bespoke 1.5px SVG UI (`Web/src/UI/Theater/`)**:
   - Add `theaterReadingSegments.ts` (clean prose extraction skipping `<think>`/HTML/`<details>`, dialogue vs narration dual-track splitting, 15–80 char smart chunking) and `useTheaterReader.ts` (lookahead-2 prefetch queue, `generationId` cancellation, `AudioSurfaceLease`, `all`/`dialogue` scope, dual narrator/dialogue voices, playback speed, optional `autoReadNewTurn`, long-text selection reading).
   - Add bespoke 1.5px stroke SVG icons (no crude `▶`/`🔊` glyphs): chapter-bar waveform trigger, subtle hover-revealed paragraph left-gutter waveform trigger, slim floating `TheaterReaderBar` above composer (light/dark adaptive), and gentle active-paragraph hairline highlight.

### Verification Plan
- `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-tts-native --features ort-runtime` (incl. G2P, voice blend, and real `KokoroZh` WAV synthesis test when bundle is present)
- `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-core --lib -- theater tts`
- `ELAINA_SKIP_WEB_BUILD=1 cargo check --workspace`
- `npm --prefix E:\Elaina\elaina-rs\Web run build` (`tsc` + 14 gates + `vite build`)
- `node E:\Elaina\elaina-rs\Web\scripts\check-theater-stage.mjs` & `check-theater-compat-runtime.mjs` (incl. Playwright reader controls, segmentation, voice picker & dark/light adaptive bar checks)
- `node E:\Elaina\elaina-rs\scripts\check-doc-links.mjs`
- Sync `Startup/elaina-tauri-debug.exe` and update Result Record.

### Result Record (Local Uncensored Chinese TTS `Kokoro-82M-v1.1-zh` & Theater Reader UI)
- **Changed**:
  - **Local Ready-to-Run ONNX Bundle (`E:\Elaina\Voice\Engines\KokoroZh\`)**: installed pre-exported `model.onnx` (`325.6 MB`), `voices.bin` (`53,790,720 B` = exact `103 × 510 × 256 × f32`), `tokens.txt` (`1,111 B`), `lexicon-zh.txt` (`2.12 MB`, 68,036 entries), and `lexicon-us-en.txt` (`5.96 MB`), deleting temporary `.tar.bz2` (zero Python/PyTorch).
  - **Pure-Rust Kokoro Engine (`crates/tts-native/src/{kokoro_zh.rs,ort_backend.rs,lib.rs}`)**: shared process-wide `init_ort_shared`, CPU ExecutionProvider (2–6 intra threads, zero GPU VRAM contention, `unload()` release), RP/novel ZH+EN G2P frontend (longest-match lexicons, Chinese numeral/decimal/percent verbalizer, expressive pause padding for `……`/`——`/`。！？`/`；`/long `，`, safe `<= 420`-token chunking with smooth crossfade), 103-speaker `KokoroVoiceBank` + normalized linear voice blending (`zf_001*0.55+zf_003*0.45`) + 10 curated narration/dialogue presets.
  - **`elaina-core` Integration (`crates/core/src/infra/providers/{tts_kokoro_zh.rs,mod.rs}`, `crates/core/src/service/speech/{tts.rs,tts_preflight.rs}`, `crates/core/src/runtime/{theater/dispatch.rs,settings/mod.rs}`)**: defined `KOKORO_ZH_PROVIDER_ID = "kokoro-zh-native"` in `infra/providers/tts_kokoro_zh.rs` (re-exported from `service::speech::tts` so `check:core-boundaries` passes with 0 violations), automatic routing for `kokoro-zh-native`/`kokoro-zh`/`kokoro` or `language == "zh"` with empty/`elaina-native-tts` provider, mixed ZH+EN `validate_kokoro_zh_text` preflight, cache key distinction by `(provider, voice_expr, speed, text)`, idle `unload()` in `release_idle_managed_services`, `get_tts_provider_matrix()` / `get_tts_service_status()`, and `theater_tts_voices` read command (offloaded via `spawn_blocking`).
  - **Frontend Reader Engine & Bespoke 1.5px Linear SVG UI (`Web/src/Service/{commandBus.ts,theaterApi.ts}`, `Web/src/UI/Theater/{theaterReadingSegments.ts,hooks/useTheaterReader.ts,TheaterReaderBar.tsx,TheaterChapterBar.tsx,TheaterManuscriptStage.tsx,TheaterWindow.tsx,TheaterFolio.css,renderers/{TavernCompatRenderer.tsx,GrimoirePageRenderer.tsx}}`, `Web/scripts/{check-theater-stage.mjs,check-theater-compat-runtime.mjs}`)**:
    - Forwarded `speed` in `commandBus.prepareCachedSpeech`, added `theaterApi.getTtsVoices()`.
    - Built clean prose segmenter (`extractTheaterReadingSegments`, `extractSelectionReadingSegments`, exact 1-to-1 paragraph extraction), lookahead-2 prefetch engine (`useTheaterReader` with lazy voice fetch, `generationId` cancellation, `AudioSurfaceLease`, `localStorage` prefs, `autoReadNewTurn`, live preview), and bespoke 1.5px linear SVG UI (zero `▶`/`⏸`/`⏹`/`🔊`/`⏭`/`⏮` glyphs): `TheaterChapterBar` `朗读` waveform button, whisper-subtle paragraph left-gutter hover triggers (`data-reader-para`) + active `2px` accent hairline, floating `TheaterReaderBar` above composer (light modern, dark adaptive `#1E2128`, parchment) with `全文`/`仅对白`, dual-track `声线` popover (presets + 103 voices + blend input + `试听`), speed cycle, and uncapped selection reading.
- **Verified**:
  - **Live Kokoro-82M-v1.1-zh CPU ONNX smoke**: cold single-speaker (`zf_001`, `1.0×`) `4,232 ms` -> `6,816 ms` 24 kHz WAV (RMS `0.0671`); warm voice blend (`zf_001*0.55+zf_003*0.45`, `1.05×`) `2,444 ms` -> `7,098 ms` 24 kHz WAV (**RTF `0.344`, ~2.9× real-time on CPU in Debug**, RMS `0.0736`).
  - `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-tts-native --features ort-runtime`: **23 passed; 0 failed** (2 ignored SBV2 GPU smoke).
  - `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-core --lib -- theater service::speech::tts`: **61 passed; 0 failed**.
  - `ELAINA_SKIP_WEB_BUILD=1 cargo check --workspace`: **PASSED** (0 new warnings).
  - `npm --prefix Web run build` (`tsc` + all 14 project gates incl. `check:core-boundaries` 0 violations + `vite build` `2.21s`): **PASSED**.
  - `node Web/scripts/check-theater-stage.mjs` (incl. Section 32 segmenter, zero-Unicode-glyph & lookahead-2 checks): **PASSED**.
  - `node Web/scripts/check-theater-compat-runtime.mjs` (unit + budget `141.6 KB / 700 KB` + Playwright Scenarios A–M incl. L3c light adaptive Reader Engine & L7f dark adaptive ReaderBar contrast & dismiss): **PASSED**.
  - `node scripts/check-doc-links.mjs`: **PASSED**.
- **Startup Sync Result**: Debug `Startup/elaina-tauri-debug.exe` (`59.1 MB`, SHA-256 `48E90FAEA172538926DA43F67EBA57B754D13FECFE9E13CAE135546148A4173D`, deployed via `deploy-debug.ps1 -NoRestart -SkipWeb`).
- **Remaining Unverified Boundary**: Live audible listening check in the deployed Debug build (voice naturalness/prosody on real RP prose, dual-track narrator vs dialogue timbre blending, lookahead gapless continuity across paragraphs, and paragraph-gutter hover visual refinement) awaits user acceptance before final Git commit / Release build / push.
- **Commit**: `e82e4b93`.

---

## Theater Maximized Corners, Sub-UI Mutual Exclusion, Companion Layout Lock & Kokoro Dialogue Prosody Fix

### Scope & Goals
1. **Fix Maximized Theater 4-Corner Cutouts (`Web/src/UI/Theater/TheaterWindow.tsx`, `TheaterTopBar.tsx`)**:
   - Lift `isMaximized` state from `TheaterTopBar` to `TheaterWindow`; when maximized, drop `.theater-stage-root` rounded corners (`rounded-none border-0`) so the transparent Tauri window never shows 4 corner gaps.
2. **Centralize Theater Sub-UI Mutual Exclusion (`Web/src/UI/Theater/TheaterWindow.tsx`, `TheaterTopBar.tsx`, `TheaterStageOverlays.tsx`)**:
   - Replace ad-hoc independent booleans with unified `closeAllSubPanels(except?)` / `toggleSubPanel` covering every top-bar drawer, modal, and dropdown so clicking any panel immediately dismisses conflicting panels and brings the clicked UI to the front.
3. **Fix Kokoro Dialogue Prosody & Voice Picker UX (`crates/tts-native/src/kokoro_zh.rs`, `Web/src/UI/Theater/TheaterReaderBar.tsx`)**:
   - Keep full sentences intact (no 2-char splitting on `…`/`。`/`！`/`？`), strip quote tokens from Chinese phoneme input, add colloquial neutral-tone (`的/了/吗/呀/嘛/吧/呢`) + `一`/`不`/3rd-tone sandhi, default dialogue voice to clean single voice `"zf_003"`; localize `TheaterReaderBar` voice labels (`中文女声 #001`, `中文男声 #009`), fix `1.0×` truncation, and wrap preset chips cleanly.
4. **Lock Companion Layout Against Startup/Modal Pollution & Move `.previous.exe` to `Startup/.backup/` (`Web/src/UI/CompanionStage.tsx`, `Web/src/App.tsx`, `scripts/deploy-debug.ps1`)**:
   - Freeze `viewportSize` updates, `elaina_layout_viewport` persistence, and 220ms off-screen recovery while `theaterOpen || showSettings || !isWindowReady || desktopGeometryChanging()`; add `elaina_layout_schema_version = 2` one-time stale offset reset; move `*.previous.exe` into `Startup/.backup/`.

### Verification Plan
- `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-tts-native --features ort-runtime`
- `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-core --lib -- theater service::speech::tts`
- `npm --prefix E:\Elaina\elaina-rs\Web run build` (`tsc` + 14 gates + `vite build`)
- `node E:\Elaina\elaina-rs\Web\scripts\check-theater-stage.mjs` & `check-theater-compat-runtime.mjs`
- `node E:\Elaina\elaina-rs\scripts\check-doc-links.mjs`
- Sync `Startup/elaina-tauri-debug.exe` via `deploy-debug.ps1 -NoRestart -SkipWeb` and update Result Record.

### Result Record (Theater Maximized Corners, Sub-UI Mutual Exclusion, Companion Layout Lock & Kokoro Dialogue Prosody Fix)
- **Changed**:
  - **Kokoro-v1.1-zh Dialogue Prosody & `deploy-debug.ps1` (`crates/tts-native/src/kokoro_zh.rs`, `crates/core/src/runtime/theater/tests.rs`, `scripts/deploy-debug.ps1`)**:
    - Kept short dialogue and full paragraphs intact as ONE coherent ONNX inference call in `split_rp_prosody_clauses` (only splitting on `\n` or approaching `~88–118` speakable chars), stripped quote punctuation (`“”""「」『』()`) from Chinese phoneme input, seeded 18 missing colloquial words (`一下`, `好了`, `好的`, `进来`, `放松`, `怎么了`, `别动`, etc.), added contiguous Han-run neutral-tone particle (`的/了/吗/嘛/呀/哇/呢/吧/啊/哦/啦/着/过` -> tone `5`), `一`/`不` tone sandhi, and adjacent 3rd-tone sandhi (`3+3 -> 2+3`), and set default dialogue voice & `dialogue_gentle` preset to clean single voice `"zf_003"`.
    - Updated `elaina-rs/scripts/deploy-debug.ps1` to store backups in `Startup\.backup\elaina-tauri-debug.previous.exe` (and removed stray `Startup\elaina-tauri-debug.previous.exe`).
  - **Maximized Corners, Sub-UI Mutual Exclusion, ReaderBar Polish & Companion Layout Lock (`Web/src/UI/Theater/{TheaterWindow.tsx,TheaterTopBar.tsx,TheaterStageOverlays.tsx,TheaterReaderBar.tsx,hooks/useTheaterReader.ts,overlays/TheaterCatalogDrawer.tsx}`, `Web/src/Service/theaterApi.ts`, `Web/src/UI/CompanionStage.tsx`, `Web/src/App.tsx`, `Web/scripts/{check-theater-stage.mjs,check-theater-compat-runtime.mjs}`)**:
    - Lifted `isWindowMaximized` into `TheaterWindow.tsx` (`data-window-maximized`, `rounded-none border-0` + hidden inner rounded frame when maximized).
    - Added centralized `closeAllSubPanels(except?)` + `toggleSubPanel(panel)` covering all 12 drawers/modals and all transient popovers/menus, aligned `TheaterCatalogDrawer`/`TheaterBranchTree` to `top-[52px]` with `TheaterTopBar` at `z-[45]` for uninterrupted 1-click panel switching.
    - Fixed `formatReaderSpeedLabel` (`1.0×` instead of clipped `1.×`) with `whitespace-nowrap shrink-0`, added localized `formatKokoroVoiceLabel` + `<optgroup>` grouping (`中文女声` / `中文男声` / `英文声线`), widened voice popover (`w-[356px] max-w-[92vw]`) with wrapping chips, and aligned fallback dialogue voice to `"zf_003"`.
    - Passed `isWindowReady` into `CompanionStageModel`, gated resize/viewport persistence/220ms recovery behind `layoutLocked = theaterOpen || showSettings || !isWindowReady || desktopGeometryChanging()`, and added one-time `elaina_layout_schema_version = "2"` migration clearing stale pre-Part-B offsets/position/viewport once on first launch.
- **Verified**:
  - **Live Kokoro ONNX CPU synthesis**: cold single-speaker `3,353 ms` (`5,727 ms` WAV, RMS `0.0626`); warm blend `1,930 ms` (`5,956 ms` WAV, **RTF `0.324`**, RMS `0.0703`).
  - `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-tts-native --features ort-runtime`: **23 passed; 0 failed** (2 ignored SBV2 GPU smoke).
  - `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-core --lib -- theater service::speech::tts`: **61 passed; 0 failed**.
  - `ELAINA_SKIP_WEB_BUILD=1 cargo check --workspace`: **PASSED** (0 new warnings).
  - `npm --prefix Web run build` (`tsc` + all 14 project gates + `vite build` `2.20s`): **PASSED**.
  - `node Web/scripts/check-theater-stage.mjs` (Sections 1–33): **PASSED**.
  - `node Web/scripts/check-theater-compat-runtime.mjs` (unit + budget `141.6 KB / 700 KB` + Playwright Scenarios A–M incl. maximized `borderRadius === "0px"` + restore, `藏书阁 -> 目录 -> 分支树 -> 调优台` mutual exclusion + `Esc`, `1.0×` speed pill & localized optgroups): **PASSED**.
  - `node scripts/check-doc-links.mjs`: **PASSED**.
- **Startup Sync Result**: Debug `Startup/elaina-tauri-debug.exe` (`59.1 MB`, SHA-256 `8565837E78DA1256191C14CFB4F2803F68D36B4BFB653963CEB4F6CD87400F4B`, deployed via `deploy-debug.ps1 -NoRestart -SkipWeb`, previous backup verified in `Startup\.backup\elaina-tauri-debug.previous.exe`).
- **Remaining Unverified Boundary**: Live desktop acceptance in Debug (flush maximized Theater corners, 1-click top-bar switching across all drawers/modals, audible Mandarin dialogue prosody/sandhi with `zf_003`, clean `1.0×` / localized voice picker, and Companion layout persistence after schema v2 one-time reset across startup & Theater open/close) awaits user check before final commit/Release/push.
- **Commit**: `e82e4b93`.

---

## IndexTTS-2.5 Slim Mixed-Precision FP16 Cloud Export (Colab) & Pure-Rust `ort` CUDA Integration

### Scope & Goals
Deliver an uncensored, high-emotion, zero-shot voice-cloning Chinese/Multilingual TTS engine targeting the user's `RTX 4070 Laptop (8 GB VRAM / ~6.2 GB free)` without ever running local Python/PyTorch conversion:
1. **Phase A — Cloud-Only Colab Export, Mixed-Precision FP16 Optimization & Parity Gate**:
   - Provision Colab GPU rotating `G4 -> L4 -> A100` across `colab` / `colab2`.
   - Start from verified `IndexTTS-2.5` ONNX graph decomposition (`yunfengwang/IndexTTS-2.5-onnx` / `IndexTeam/IndexTTS-2.5`), omitting the 1.2 GB Qwen text-emotion LLM while retaining `campplus`, `emo_vec` + 8-dim emotion vectors, `w2v-bert`, `semantic_codec_decode`, `gpt_prefill`, `gpt_step`, `length_regulator`, `cfm_estimator`, `bigvgan`, tokenizer & speaker projection.
   - Convert heavy subgraphs to overflow-safe mixed-precision FP16 (no dynamic INT8 on GPT) and verify stage-by-stage FP32 vs FP16 ORT CUDA parity (cosine >= 0.995, zero NaN/Inf, VRAM peak <= 4.8 GB).
   - Download finalized, validated artifacts + `manifest.json` to `E:\Elaina\Voice\Engines\IndexTts25\` and stop the Colab VM cleanly.
2. **Phase B — Pure-Rust `ort` CUDA Engine & Theater Dual-Track Integration (`crates/tts-native`, `crates/core`, `Web/src/UI/Theater`)**:
   - Implement `crates/tts-native/src/indextts25.rs` using existing `ort = 2.0.0-rc.11` CUDA EP with automatic L2 idle VRAM unload.
   - Register `indextts25-native` in `TtsService` and wire Theater dual-track reading (Kokoro CPU narration + IndexTTS-2.5 zero-shot cloned/emotional dialogue with 5s `refAudioPath` & 8-dim emotion sliders).

### Verification Plan
- Phase A: Colab CUDA ORT stage-by-stage parity report, VRAM peak <= 4.8 GB, audible sample WAV RMS > 0, local artifact manifest & integrity check, Colab VM stopped.
- Phase B: `cargo test -p elaina-tts-native --features ort-runtime`, `cargo test -p elaina-core --lib -- theater service::speech::tts`, Web build + Playwright tests, Debug sync & live listening test.

### Result Record (IndexTTS-2.5 Phase A Colab Export + Phase B Pure-Rust CUDA Engine & Dual-Track Reader UI)
- **Phase A (Cloud-Only Colab T4 Export & Parity Gate)**:
  - Delivered 19 validated files (`3.780 GB` / `3,604.8 MiB` vs `11.19 GB` raw FP32; 18/18 SHA-256 verified against `manifest.json`, 1.2 GB Qwen LLM excluded) to `E:\Elaina\Voice\Engines\IndexTts25\` (incl. `manifest.json`, `pipeline_spec.json`, `emo_matrix.npz`, `spk_proj.npz`, `multilingual_zh_ja_yue_char_del.tiktoken`, `colab_parity_sample.wav`).
  - Colab T4 FP32 vs Mixed-FP16 CUDA ORT parity (0 NaN/Inf across all 9 subgraphs): `campplus` `1.000000`, `semantic_model` `0.999995`, `emo_vec` `0.999999`, `gpt_prefill` `0.999998` (top-1 `100%`), `gpt_step` teacher-forced `0.999999` (min `0.999997`, top-1 `99.07%`), `semantic_codec_decode` `0.999999`, `cfm_estimator` `0.999864`, `bigvgan` `31.17 dB` SNR / `0.999958` mel-cos; staged peak VRAM `3,365 MiB` (`3.29 GB`), warm resident `2,423 MiB` (`2.37 GB`); Colab VM terminated (`0` active sessions across `colab` & `colab2`).
- **Phase B Changed**:
  - **Rust Engine (`crates/tts-native/src/{indextts25.rs,kokoro_zh.rs,lib.rs}`, `crates/tts-native/Cargo.toml`)**: pure-Rust 1:1 `pipeline_spec.json` implementation (`.npz`/`.npy` ZIP loader, byte-level tiktoken BPE matching 24/24 Colab token IDs, RIFF WAV + sinc-Hann resampler + Radix-2 FFT + Slaney 22.05 kHz Mel + Kaldi 16 kHz fbank + SeamlessM4T feature extractor, autoregressive `gpt_prefill` + `gpt_step` with `with_memory_pattern(false)` & `ArenaExtendStrategy`, `semantic_codec_decode`, `length_regulator`, 25-step Euler `cfm_estimator` CFG 0.7, `bigvgan` -> 22.05 kHz WAV), staged Stage 1 ref-encode + 8-slot RAM speaker LRU (immediately dropping Stage 1 GPU sessions), `unload()` + 180s idle reaper, and shared CUDA-capable ORT DLL preference in `kokoro_zh.rs` so Kokoro CPU + IndexTTS-2.5 CUDA coexist in-process in any order.
  - **`elaina-core` Wiring (`crates/core/src/infra/providers/{tts_indextts25.rs,mod.rs}`, `crates/core/src/service/speech/tts.rs`, `crates/core/src/runtime/theater/dispatch.rs`)**: exported `INDEXTTS25_PROVIDER_ID = "indextts25-native"`, wired `ref_audio_path`/`emo_vector`/`emo_alpha`/`emo_audio_path`/`speed` routing + multilingual RP preflight + cache keying + `release_idle_managed_services()` `unload()`, and extended `theater_tts_voices` with `indexTts25` metadata (16 scanned `sampleRefAudios`, 8 `emotionLabels`, 6 `emotionPresets`).
  - **Frontend Dual-Track & Emotion UI (`Web/src/Service/{commandBus.ts,theaterApi.ts}`, `Web/src/UI/Theater/{hooks/useTheaterReader.ts,TheaterReaderBar.tsx}`, `Web/scripts/{check-theater-stage.mjs,check-theater-compat-runtime.mjs}`)**: forwarded `emo_vector`/`emo_alpha`/`emo_audio_path`, added persisted `engineMode` (`"dual" | "kokoro" | "indextts25"`, default `"dual"` when `indexTts25.ready`), serial lookahead-1 for CUDA IndexTTS-2.5 vs parallel lookahead-2 for Kokoro CPU, 3-way segmented engine picker + ref audio selector + 6 wrapping emotion preset pills + collapsible 8-dim emotion sliders + live `试听` (strictly 1.5px linear SVGs, zero crude Unicode playback glyphs).
- **Verified**:
  - **Local RTX 4070 CUDA single-utterance smoke (`"「别动……让我再看一会儿。」你耳朵怎么红成这样了？"`, 8-dim `[0.15,0,0,0,0,0,0.60,0]` @ `alpha=0.70`)**: cold `dur=4667ms`, `lat=23373ms`, `rms=0.05386`, `205,868 B` valid 22.05 kHz WAV; warm (RAM speaker cache hit, debug `opt-level=0`) `lat=7139ms` (`RTF 1.530`, `ep=cuda`, 0 NaN/Inf, `unload()` verified).
  - `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-tts-native --features ort-runtime`: **27 passed; 0 failed** (2 ignored SBV2 GPU smoke, running Kokoro CPU + IndexTTS-2.5 CUDA in the same process).
  - `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-core --lib -- theater service::speech::tts`: **62 passed; 0 failed**.
  - `ELAINA_SKIP_WEB_BUILD=1 cargo check --workspace`: **PASSED** (0 new warnings).
  - `npm --prefix Web run build` (`tsc` + all 14 project gates incl. `check:core-boundaries` 0 violations + `vite build` `3.63s`): **PASSED**.
  - `node Web/scripts/check-theater-stage.mjs` (Sections 1–34): **PASSED**.
  - `node Web/scripts/check-theater-compat-runtime.mjs` (unit + budget `141.6 KB / 700 KB` + Playwright Scenarios A–M incl. L3c dual-track narration->`kokoro-zh-native` + dialogue->`indextts25-native`, `俏皮挑逗` preset + `惊喜` slider `0.85` live preview, light/dark adaptive popover): **PASSED**.
  - `node scripts/check-doc-links.mjs`: **PASSED**.
- **Startup Sync Result**: Debug `Startup/elaina-tauri-debug.exe` (`59.6 MB`, SHA-256 `C2CF565B6D0BD25BDF377884DEC817159B0AE269E3385C96ED862C064DF2535D`, deployed via `deploy-debug.ps1 -NoRestart -SkipWeb`, previous backup in `Startup\.backup\elaina-tauri-debug.previous.exe`).
- **Remaining Unverified Boundary**: Live desktop audible listening check in Debug (IndexTTS-2.5 cloned timbre/emotion expressiveness on real RP dialogue, dual-track Kokoro narration -> IndexTTS-2.5 dialogue handoff latency, Release-build RTX 4070 RTF, and VRAM stability under extended dual-track sessions) awaits user confirmation before final Git commit / Release build / push.
- **Commit**: `e82e4b93`.

---

## Elaina Native Dynamic Persona Analyzer (RUBY Card & Template Compatible, Branch-Isolated & `@D2` KV-Cache Safe)

### Scope & Goals
Implement Phase 1 of an Elaina-native background dynamic persona analysis engine compatible with SillyTavern `RUBY Analyzer` (`data.extensions.RubyAnalyzer`) cards and JSON templates:
1. **Card & Template Compatibility (`crates/core/src/service/performance/chara_card.rs`, `crates/core/src/runtime/theater/{persona_analyzer.rs,mod.rs,models.rs}`)**:
   - Preserve `data.extensions.RubyAnalyzer` / `rubyAnalyzer` / `ruby` on PNG/JSON card import + one-time silent backfill from `Data/Theater/Avatars/*.png` (`.ruby_analyzer_backfill_v1.done`), exposing lightweight `hasRubyAnalyzer` on slim card summaries.
   - Support importing/exporting standard RUBY JSON templates plus a built-in universal dynamic persona template (auto-enabled on cards carrying RUBY config; opt-in 1-click enable on ordinary cards).
   - Optional idempotent format-protection anchor enforcement (`formatProtection.beforeTags` / `afterTags`) when configured on the card/session.
2. **Branch-Isolated Periodic Incremental Analysis & `@D2` KV-Cache-Safe Injection (`persona_analyzer.rs`, `helpers.rs`, `turn_engine.rs`, `dispatch.rs`)**:
   - Store per-branch dossier entries (`TheaterPersonaDossierEntry` with `group: "active" | "history" | "pinned"`) and per-task incremental bookmarks (`last_analyzed_node_id`) on `TheaterSession::branch_persona_dossiers` (nearest-ancestor branch lookup, zero cross-branch leakage).
   - Trigger due periodic tasks asynchronously after AI turn commit (`((ai_count - 1) % cycle_length) + 1`, with missed-floor catch-up) via configured Sidecar/override LLM + multi-key pool; support `promptKey` worldbook lookup, `readChatVars`, `readTagMode`/`readTags`, cross-task/self `{{outputVarName}}` chaining, and optional mechanical anti-cliché cleanup on analyzer output only (never touching story prose).
   - Inject enabled matching dossier entries at `@D2` (`order: 78`, `role: system`) by default (`use_kv_safe_depth = true`) to preserve prefix KV-Cache, with per-task template-depth override option.
   - Add commands: `theater_update_persona_analyzer`, `theater_run_persona_analyzer`, `theater_update_persona_dossier_entry`, emitting `theater-persona-analyzer-updated`.
3. **Integrated `备忘 -> 动态人设` Drawer Tab UI (`Web/src/Service/theaterApi.ts`, `Web/src/UI/Theater/TheaterPersonaAnalyzerPanel.tsx`, `overlays/TheaterNotesDrawer.tsx`, `TheaterWindow.tsx`, `TheaterTopBar.tsx`)**:
   - Add a 4th tab `动态人设` inside `TheaterNotesDrawer` (no floating ball clutter, full light/dark adaptive chrome & 12-panel mutual exclusion) with enable toggle, cycle/depth badges, 1-click `立即分析`, collapsible settings (model override, cycle length, `@D2 保护缓存`, `清洗分析八股`, RUBY JSON import/export, built-in template), group filters (`全部/在场/历史/固定`), inline dossier edit/enable/constant/delete, and per-entry 1-click re-run.
   - Subtle pulsing status dot beside `备忘` in `TheaterTopBar` only while background analysis is actively running.

### Verification Plan
- `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-core --lib -- theater persona_analyzer`
- `ELAINA_SKIP_WEB_BUILD=1 cargo check --workspace`
- `npm --prefix E:\Elaina\elaina-rs\Web run build` (`tsc` + 14 gates + `vite build`)
- `node E:\Elaina\elaina-rs\Web\scripts\check-theater-stage.mjs` & `check-theater-compat-runtime.mjs` (incl. Playwright `备忘 -> 动态人设` tab, RUBY JSON import, dossier edit/group/filter, and dark/light adaptive checks)
- `node E:\Elaina\elaina-rs\scripts\check-doc-links.mjs`
- Sync `Startup/elaina-tauri-debug.exe` and update Result Record.

### Result Record (Elaina Native Dynamic Persona Analyzer — RUBY Compatible, Branch-Isolated & `@D2` KV-Cache Safe)
- **Changed**:
  - **Rust Backend (`crates/core/src/domain/stage/{persona_analyzer.rs,mod.rs,character.rs}`, `crates/core/src/service/performance/chara_card.rs`, `crates/core/src/runtime/theater/{persona_analyzer.rs,models.rs,helpers.rs,turn_engine.rs,mod.rs,dispatch.rs,tests.rs}`, `crates/tauri/src/lib.rs`)**:
    - Defined `camelCase` structs (`TheaterPersonaAnalyzerTask`, `TheaterPersonaFormatProtection`, `TheaterPersonaAnalyzerConfig`, `TheaterPersonaDossierEntry`, `TheaterBranchPersonaState`), built-in `default_universal_persona_analyzer_config()` (`cycleLength=4`, `cyclePositions=[3]`, `@D2` KV-safe default, anti-cliché enabled), and `parse_ruby_analyzer_json` (supporting `data.extensions.RubyAnalyzer`/`rubyAnalyzer`/`ruby`, standalone `{ presets, activePresetId }`, and direct `{ cycleLength, tasks, formatProtection }` with `normalizeTask` variants).
    - Extracted `ruby_analyzer_config` on PNG/JSON card import, exposed `hasRubyAnalyzer` in slim & full `theater_state`, and added one-time silent PNG backfill guarded by `.ruby_analyzer_backfill_v1.done`.
    - Added idempotent `apply_format_protection` (wired into turn & continue commit `raw_output`), idempotent mechanical `sanitize_persona_cliches` (applied strictly to analyzer output, never story prose), branch-isolated `branch_persona_dossiers` + `resolve_branch_persona_state`, periodic `select_due_tasks` with missed-floor catch-up + incremental turn collector + non-streaming background Sidecar runner (`temperature=0.35`, `0 ms` foreground latency), KV-cache-safe `@D2` injection (`order: 78`, `role: system`), commands `theater_update_persona_analyzer` / `theater_run_persona_analyzer` / `theater_update_persona_dossier_entry`, and `theater-persona-analyzer-updated` Tauri event forwarding in `crates/tauri/src/lib.rs`.
  - **Frontend (`Web/src/Service/{commandBus.ts,theaterApi.ts}`, `Web/src/UI/Theater/{TheaterPersonaAnalyzerPanel.tsx,overlays/TheaterNotesDrawer.tsx,TheaterTopBar.tsx,TheaterStageOverlays.tsx,TheaterWindow.tsx,hooks/useTheaterEventStream.ts}`, `Web/scripts/{check-theater-stage.mjs,check-theater-compat-runtime.mjs}`)**:
    - Added full TypeScript types, `resolveActiveBranchPersonaState`, and `theaterApi` methods (`updatePersonaAnalyzer`, `runPersonaAnalyzer`, `updatePersonaDossierEntry`).
    - Built `TheaterPersonaAnalyzerPanel.tsx` (bespoke 1.5px linear SVGs, light/dark adaptive & parchment `.theater-subpanel` styling) with enable toggle, status stamps, `立即分析` spinner, collapsible settings (cycle length, sidecar model override, `@D2` KV protection, mechanical cliché sanitizer, RUBY JSON file/paste import & export, reset default, per-task toggles/1-click run), `全部/在场/历史/固定` group filters, inline edit/toggle/re-run/delete, 4th `动态人设` tab in `TheaterNotesDrawer`, and subtle pulsing status dot beside `备忘` in `TheaterTopBar` on `theater-persona-analyzer-updated` events.
- **Verified**:
  - `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-core --lib -- theater persona_analyzer`: **51 passed; 0 failed** (incl. RUBY parsing + card import + auto-enable, cycle scheduling + catch-up + branch isolation, `@D2` KV-cache prefix preservation, and idempotent cliché sanitizer + format protection).
  - `ELAINA_SKIP_WEB_BUILD=1 cargo check --workspace`: **PASSED** (0 new warnings).
  - `npm --prefix Web run build` (`tsc` + all 14 project gates incl. `check:core-boundaries` 0 violations + `vite build` `3.52s`): **PASSED**.
  - `node Web/scripts/check-theater-stage.mjs` (Sections 1–35): **PASSED**.
  - `node Web/scripts/check-theater-compat-runtime.mjs` (unit + budget `141.6 KB / 700 KB` + Playwright Scenarios A–M incl. L3d light-mode RUBY JSON import, manual run, `固定 (1)`/`全部 (2)` group filtering, inline edit & save, and L7g dark-mode `备忘 -> 动态人设` contrast): **PASSED**.
  - `node scripts/check-doc-links.mjs`: **PASSED**.
- **Startup Sync Result**: Debug `Startup/elaina-tauri-debug.exe` (`60.1 MB`, SHA-256 `DE9D867A3A651719002290D96CD606AFBF7B33B1BF52E35AAB4AE9DB18636F60`, deployed via `deploy-debug.ps1 -NoRestart -SkipWeb`, previous backup in `Startup\.backup\elaina-tauri-debug.previous.exe`).
- **Remaining Unverified Boundary**: Live desktop end-to-end check in Debug (auto-triggered background Sidecar LLM analysis on cycle floor, real RUBY card backfill/import, pulsing `备忘` dot + auto-refresh on completion, and `@D2` KV-cache hit retention on subsequent turns) awaits user confirmation before final Git commit / Release build / push.
- **Commit**: `e82e4b93`.

---

## Theater Dual-Track TTS Streaming Smoothness & Gapless Playback Pipeline

### Scope & Goals
Eliminate inter-segment stutters and narration-to-dialogue pauses in Dual-Track reading (`Kokoro-zh` CPU + `IndexTTS-2.5` CUDA):
1. **Rust TTS Optimization (`elaina-rs/Cargo.toml`, `crates/tts-native/src/indextts25.rs`, `crates/core/src/service/speech/tts.rs`)**:
   - Enable `[profile.dev.package.elaina-tts-native] opt-level = 3` in workspace `Cargo.toml` so even Debug builds execute FFT/Mel/Fbank/Euler/sampling loops at full `-O3` speed.
   - Lower default interactive `cfm_steps` in `indextts25.rs` from `25` to `16` (overridable via `ELAINA_INDEXTTS25_CFM_STEPS`, clamped `8..=32`) and verify concurrent Kokoro CPU + IndexTTS-2.5 CUDA synthesis never contend on a shared lock.
2. **Independent Serial Background GPU Prefetch Queue + Dual-Buffered Gapless `<audio>` (`Web/src/UI/Theater/hooks/useTheaterReader.ts`)**:
   - Decouple GPU prefetch from immediate `index + 1` checks: when playback starts or advances, scan up to `6` upcoming segments and feed the next up to `3` `indextts25-native` dialogue segments into a dedicated strictly-serial background GPU prefetch queue (running concurrently while Kokoro CPU plays narration, immediately cancelled on `generationId` change).
   - Pre-create and `preload="auto"` a standby `<audio>` element (`preloadedAudioRef`) as soon as `seg[index + 1]`'s WAV resolves, swapping directly on `onended` for `<15ms` gapless transitions.

### Verification Plan
- `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-tts-native --features ort-runtime` (logging before/after RTX 4070 warm latency & RTF with `opt-level=3` + 16 CFM steps)
- `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-core --lib -- theater service::speech::tts`
- `npm --prefix E:\Elaina\elaina-rs\Web run build` (`tsc` + 14 gates + `vite build`)
- `node E:\Elaina\elaina-rs\Web\scripts\check-theater-stage.mjs` & `check-theater-compat-runtime.mjs` (incl. Playwright verifying `seg[2]` GPU dialogue pre-warms immediately during `seg[0]` CPU narration & standby `<audio>` preload/cleanup)
- `node E:\Elaina\elaina-rs\scripts\check-doc-links.mjs`
- Sync `Startup/elaina-tauri-debug.exe` and update Result Record.

### Result Record (Theater Dual-Track TTS Streaming Smoothness & Gapless Playback Pipeline)
- **Changed**:
  - **Rust Engine (`crates/tts-native/src/indextts25.rs`, verified `elaina-rs/Cargo.toml` `[profile.dev.package.elaina-tts-native] opt-level = 3` & lock-free parallel `spawn_blocking` in `crates/core/src/service/speech/tts.rs`)**:
    - Lowered default interactive CFM Euler steps from `25` -> `16` (`resolve_default_cfm_steps()` reading `ELAINA_INDEXTTS25_CFM_STEPS`, clamped `8..=32`).
    - Eliminated per-step CPU `Vec<f32>` KV-cache cloning/re-uploading in `gpt_step` via zero-copy `ort::value::DynValue` pass-through, hoisted constant CFM conditioning tensors (`prompt_x`, `x_lens`, `style`, `cond`) outside the 16-step ODE loop, enabled CUDA `GraphOptimizationLevel::Level3` fusion, and kept `gpt_prefill` warm using the hybrid arena profile (`NextPowerOfTwo` + `with_memory_pattern(false)` on `gpt_step`; `SameAsRequested` + `with_conv_max_workspace(false)` on static-shape sessions).
  - **Frontend (`Web/src/UI/Theater/hooks/useTheaterReader.ts`, `Web/scripts/{check-theater-stage.mjs,check-theater-compat-runtime.mjs}`)**:
    - Added independent strictly-serial background GPU prefetch runner (`pumpGpuPrefetchQueue` guarded by `gpuPrefetchRunningRef` / `gpuPrefetchPendingRef` / `activeGpuPromiseRef`), scanning ahead up to 6 segments and warming up to 3 upcoming uncached `indextts25-native` dialogue segments one-at-a-time while Kokoro CPU plays narration (keeping parallel lookahead-2 for Kokoro CPU segments and immediately aborting on `generationId` change).
    - Added dual-buffered preloaded standby `<audio>` (`preloadedAudioRef`, `preloadStandbyAudio`, `clearPreloadedAudio`) eagerly loading `seg[index + 1]` (`preload="auto"`, `.load()`) as soon as its `wavPath` resolves and claiming it directly on advance, with full cleanup on `stop()` / skip / unmount.
- **Verified**:
  - **Before/After Local RTX 4070 CUDA Benchmark (`"「别动……让我再看一会儿。」你耳朵怎么红成这样了？"`, `4,667 ms` @ `22.05 kHz`)**:
    - Cold (incl. Stage 1 ref encode): `23,373 ms` (`RTF 5.008`) -> **`17,420 ms` (`RTF 3.733`, `-25.5%`)**.
    - Warm (RAM speaker cache hit, debug-test binary): `7,139 ms` (`RTF 1.530`) -> **`5,578 ms` (`RTF 1.195`, `-21.9%`)** (`prefill=35ms`, `gpt_step=2571ms`, `cfm=2647ms`, `bigvgan=310ms`, `rms=0.05621`, 0 NaN/Inf).
    - VRAM (`nvidia-smi` on 8 GB RTX 4070 Laptop): `1,192 MiB` -> `5,721 MiB` (**delta `4,529 MiB` / `4.42 GB` <= `4.8 GB`**) -> after `unload()`: `1,335 MiB` (**`4.28 GB` immediately reclaimed**).
    - Kokoro CPU (same process): `warm_blend = 1,593 ms` for `5,956 ms` audio (**`RTF 0.267`**).
  - `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-tts-native --features ort-runtime`: **28 passed; 0 failed** (2 ignored SBV2 GPU smoke).
  - `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-core --lib -- theater service::speech::tts`: **66 passed; 0 failed**.
  - `ELAINA_SKIP_WEB_BUILD=1 cargo check --workspace`: **PASSED** (0 new warnings).
  - `npm --prefix Web run build` (`tsc` + all 14 project gates + `vite build` `2.44s`): **PASSED**.
  - `node Web/scripts/check-theater-stage.mjs` (Sections 1–36): **PASSED**.
  - `node Web/scripts/check-theater-compat-runtime.mjs` (unit + budget `141.6 KB / 700 KB` + Playwright Scenarios A–M incl. L7f `[narration0, narration1, dialogue2, dialogue3]` verifying both `dialogue2` & `dialogue3` prefetch via `indextts25-native` while `narration0` is still playing, `maxConcurrentIndexTts === 1`, standby `<audio preload="auto">` preloading, and clean release on `stop()`): **PASSED**.
  - `node scripts/check-doc-links.mjs`: **PASSED**.
- **Startup Sync Result**:
  - Debug: `Startup/elaina-tauri-debug.exe` (`60.1 MB`, SHA-256 `64F2634B08C5D27B3A9E361E3C479D365F36AFA4BE90AC239EB98FCDB5FF1574`, deployed via `deploy-debug.ps1 -NoRestart -SkipWeb`, previous backup in `Startup\.backup\elaina-tauri-debug.previous.exe`).
  - Release: `Startup/elaina-tauri.exe` (`32.10 MB` / `33,658,368` bytes, SHA-256 `6269F87841500EA5CC5D66E7909E22CBD11BF868F32EEC5DDD29D47CA1030204`, built from `e82e4b93` in `7m 08s` with fresh `Web/dist` via `cargo build --release -p elaina-tauri`, atomically synced and verified, previous copy kept in `Startup\.backup\elaina-tauri.previous.exe`).
- **Remaining Unverified Boundary**: Live interactive launch & listening acceptance on the newly synced Release binary `Startup/elaina-tauri.exe` (including Release `-O3` RTX 4070 RTF and extended Dual-Track + Dynamic Persona Analyzer sessions) awaits user runtime testing.
- **Commit**: `e82e4b93` (`feat(theater,tts,companion): Kokoro-zh & IndexTTS-2.5 dual-track TTS, RUBY persona analyzer, slim IPC perf & UI/Win32 fixes`) + Release Startup sync record commit.

---

## Theater UI Review Fixes: Narrow Top Bar Overlap, Dark-Stage Sandbox White Backdrop & `NaNk` Context Label

Scope:
1. **Top bar overlap at the 960×620 minimum window (`Web/src/UI/Theater/TheaterTopBar.tsx`)**: the left cluster (crest, title, model pill, view pill, `调优台`, `SPreset`) does not shrink while the right navigation cluster is `shrink-0`, so below ~1100px the right cluster paints over `调优台`/`SPreset` and hides `备忘`/`图库`. Below a `1180px` viewport, collapse non-essential label text (hide the `《妮可冒险谭》` heading, icon-only `调优台` / `SPreset` with `aria-label`, shorter model-name truncation, tighter right-cluster gap). No behavior, contract or panel-exclusion change.
2. **Opaque white sandbox iframe on dark stages (`Web/sandbox/host.html`)**: Chromium paints an opaque canvas behind an iframe whose document color scheme differs from the owner element's used `color-scheme`. The dark stages set `color-scheme: dark`, while `host.html` declares none until the bridge applies the stage theme, so any delay or failure of the bridge (degraded protocol, slow vendor load, circuit breaker) shows a solid white block. Declare `<meta name="color-scheme" content="light dark">` and `:root { color-scheme: light dark; }` so the sandbox document follows the embedder from first paint; the bridge still sets the explicit scheme afterwards.
3. **`上下文NaNk` label in the Codex preset header (`Web/src/UI/Theater/TheaterCodexView.tsx`)**: `contextBudgetChars` can be absent on imported presets; render `—` when it is not a finite number.

Affected surfaces:
- `elaina-rs/Web/src/UI/Theater/TheaterTopBar.tsx`, `elaina-rs/Web/sandbox/host.html`, `elaina-rs/Web/src/UI/Theater/TheaterCodexView.tsx`, `elaina-rs/Web/scripts/check-theater-compat-runtime.mjs` (new narrow-viewport and dark-iframe assertions).

Path/OS compatibility check:
- Pure CSS/markup/formatting changes; no paths or OS-specific code. On WebKitGTK the `color-scheme` meta is a harmless no-op if unsupported.

Implementation steps:
1. Add responsive label collapsing to `TheaterTopBar.tsx`.
2. Add `color-scheme` declarations to `sandbox/host.html`.
3. Guard the `contextBudgetChars` display in `TheaterCodexView.tsx`.
4. Extend `check-theater-compat-runtime.mjs` Scenario L with a 960×620 top-bar non-overlap assertion.
5. Build, run Theater checks, re-capture review screenshots, deploy debug build.

Verification:
- `npm --prefix elaina-rs/Web run build` (`tsc` + gates + `vite build`)
- `node elaina-rs/Web/scripts/check-theater-stage.mjs` and `node elaina-rs/Web/scripts/check-theater-compat-runtime.mjs`
- Headless screenshot comparison at 960×620 / 1280×800 light and `暮夜墨` (Scenario L mock backend).

Real-run plan:
- Rendered Playwright checks against the built `Web/dist` with the Scenario L Tauri mock; debug binary rebuild via `deploy-debug.ps1 -NoRestart`.

Startup sync plan:
- `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart`.

Rollback/follow-up risks:
- Reverting the three files restores previous behavior. Broader items from the same review (token unification, drawer shell consistency, reading-column width, selected-state styling, small type) are deferred pending the user's parchment-vs-modern direction decision.

### Result Record (Theater UI Review Fixes: Narrow Top Bar, Dark-Stage Sandbox Backdrop & `NaNk` Label)
- **Changed**:
  - `TheaterTopBar.tsx`: below a `1180px` viewport, hide the `《妮可冒险谭》` heading, render `调优台` / `SPreset` icon-only (with `aria-label` + existing tooltips), shorten model-name truncation to `96px`, tighten the right-cluster gap.
  - `TheaterHtmlWidget.tsx` (replaces the planned `host.html` meta approach, which a frame probe showed ineffective: Chromium kept the `light dark` sandbox document light while the owner iframe inherited `dark`): the iframe owner stays `color-scheme: light` until the `elaina_sandbox_mount` handshake applies the stage theme, then adopts `resolveSmartThemeTokens(seed.stageTheme, seed.cardAccent).colorScheme`; `data-sandbox-theme-ready` marks the state. `sandbox/host.html` is unchanged.
  - `TheaterCodexView.tsx`: preset header shows `上下文—` when `contextBudgetChars` is not finite.
  - `check-theater-compat-runtime.mjs` Scenario L: L8 asserts 960×620 cluster gap ≥ 8px and every right-cluster button hit-testable; L9 asserts each sandbox iframe owner scheme equals its document's used scheme.
- **Verified**:
  - `npm --prefix Web run build` (`tsc` + gates + `vite build`): PASSED.
  - `node Web/scripts/check-theater-stage.mjs`: PASSED. `node Web/scripts/check-theater-compat-runtime.mjs` (Scenarios A–M incl. new L8/L9, Chrome via `ELAINA_TEST_BROWSER`): PASSED.
  - Headless Scenario-L-mock screenshots: 960×620 top bar no longer overlaps; `暮夜墨` stage no longer shows the opaque white iframe block (probe: owner `light`, document `normal`); Codex header shows `上下文—`.
- **Real-run result**: rendered Playwright checks against built `Web/dist` with mocked Tauri IPC; debug binary rebuilt. Real WebView2 appearance at 125%/150% DPI and the post-handshake dark-card transparency on live cards are unverified.
- **Startup sync result**: deployed (`deploy-debug.ps1 -NoRestart`, `Startup/elaina-tauri-debug.exe` SHA-256 verified; running release copy untouched).
- **Problems encountered**: first `color-scheme` meta fix in `host.html` did not change Chromium's used scheme inside the iframe; reverted in favor of the owner-side handshake gate.
- **Remaining risks/follow-up**: possible one-frame dark canvas between owner switch and sandbox theme application; deferred review items (token unification, drawer shells, reading column width, selected states, small type) await the parchment-vs-modern direction decision.
- **Commit**: not committed — `git` refuses the repository (`detected dubious ownership`, repo owner SID differs from the current user); awaiting the user to authorize `safe.directory` before committing.

---

## Sandbox Full-Screen Overlay Pinning To The Visible Slice (Card Modals Opening Off-Screen)

Scope:
- User report: clicking a portrait in a card gallery widget (`Living With Slaves YeHeH…`, regex `立绘展示页面`) shows only a blurred black screen. The card's `.modal { position: fixed; top: 0; height: 100% }` resolves against the sandbox iframe viewport, but `TheaterHtmlWidget` auto-sizes the iframe to its content (up to `16000px`), so the overlay spans the whole iframe and its flex-centered image lands thousands of pixels below the visible area.
- Add a host→sandbox message `elaina_sandbox_visible_viewport { top, height }` (iframe-local coordinates of the part currently visible inside the Theater scroll containers). `TheaterHtmlWidget` posts it after mount and on capture-phase scroll / window resize / iframe resize (rAF-throttled, deduplicated).
- In `Sandbox/host.ts`, when the iframe is taller than the visible slice, detect displayed `position: fixed` elements that cover the full iframe viewport (≥90% height, top ≈ 0, ≥60% width), mark them `data-elaina-pinned-overlay`, and pin `top`/`height` (`!important`) to the visible slice, with `--elaina-overlay-h`, `overflow-y: auto`, and media inside the overlay capped to 80% of the slice. Original inline values are restored when pinning is no longer needed. Scans are throttled and skipped entirely when the iframe fits the visible area.

Affected surfaces:
- `elaina-rs/Web/src/Sandbox/{types.ts,host.ts}`, `elaina-rs/Web/src/UI/Theater/TheaterHtmlWidget.tsx`, `elaina-rs/Web/scripts/check-theater-compat-runtime.mjs` (new fixed-modal scenario).

Path/OS compatibility check:
- DOM/postMessage only; no paths or OS-specific code.

Implementation steps:
1. Add the message type; handle it in `bootSandboxHost` with an overlay pinning pass driven by a document-level MutationObserver.
2. Compute and post the visible slice from `TheaterHtmlWidget`.
3. Add a Playwright scenario: tall card with a hidden fixed modal inside a scrolled container; after opening, the modal image must be inside the visible viewport.
4. Build, run Theater checks, deploy debug build.

Verification:
- `npm --prefix elaina-rs/Web run build`; `node elaina-rs/Web/scripts/check-theater-stage.mjs`; `node elaina-rs/Web/scripts/check-theater-compat-runtime.mjs`.

Real-run plan:
- Rendered Playwright scenario with a real sandbox iframe; debug rebuild via `deploy-debug.ps1 -NoRestart`. Live card behavior verified by the user.

Startup sync plan:
- `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart` (stops only a running `elaina-tauri-debug.exe`).

Rollback/follow-up risks:
- Cards that position overlays with their own JS, rely on overflow-visible overlays, or intentionally build overlays taller than the viewport may need case-by-case handling. Small fixed widgets (floating balls anchored to the iframe bottom) are not repositioned.

### Result Record (Sandbox Full-Screen Overlay Pinning)
- **Changed**: `Sandbox/types.ts` (`elaina_sandbox_visible_viewport`), `Sandbox/host.ts` (`createFixedOverlayPinner`: document-level MutationObserver, 120ms-throttled scan only while the iframe is taller than the visible slice, `data-elaina-pinned-overlay` + `top`/`height`/`max-height` pinning with original inline values restored, overlay media capped at 80% of the slice, identical-write skip to avoid observer loops), `TheaterHtmlWidget.tsx` (rAF-throttled visible-slice measurement through clipping ancestors on capture scroll / resize / iframe resize, 240px minimum slice), `check-theater-compat-runtime.mjs` Scenario N.
- **Verified**: `npm --prefix Web run build`: PASSED. `check-theater-stage.mjs`: PASSED. `check-theater-compat-runtime.mjs` incl. Scenario N (3000px iframe, slice 1200..1800: overlay pinned to `top 1200 / height 600`, centered content inside the slice; restored to full height with empty inline `top` once the slice covers the iframe): PASSED 4/4 consecutive runs.
- **Real-run result**: rendered Playwright with real sandbox iframes; the reported `立绘展示页面` card was not replayed in automation (remote images) — live check pending with the user.
- **Startup sync result**: deployed (`deploy-debug.ps1 -NoRestart`; stopped the running debug copy, SHA-256 verified).
- **Problems encountered**: first Scenario N fixture used an invalid inline GIF that rendered at 0×0; replaced with a `<canvas>`.
- **Remaining risks/follow-up**: see Rollback risks; overlays appear at the pinned slice after at most ~120ms + one frame.
- **Commit**: not committed — repository blocked by git `dubious ownership` pending user `safe.directory` authorization.


---

## Theater Themed Edit Context Menu For Text Fields (No Native Chromium Menu In Sub-Panels)

Scope:
- User report: right-click inside Theater sub-panels such as `藏书阁` still shows the standard Chromium menu. `main.tsx` suppresses the native menu everywhere except `input` / `textarea` / `contenteditable`, and the sub-panels are mostly form fields, so the native editing menu appears there.
- Add `hooks/useTheaterEditContextMenu.ts`: a window-level `contextmenu` listener (Theater window only) that, for text-entry targets, prevents the native menu and opens the existing `TheaterContextMenu` with `撤销 / 重做 / 剪切 / 复制 / 粘贴 / 全选` (disabled states from selection, `readOnly`, `disabled`). Actions restore focus and the saved selection, then use `execCommand` (`undo`/`redo`/`cut`/`copy`/`insertText`) with `navigator.clipboard` fallbacks; a denied clipboard read shows a notice asking for `Ctrl+V`. `Shift` + right-click keeps the native menu, matching the manuscript menu convention.
- Raise `TheaterContextMenu` to `z-[100]` so it renders above `调优台` (`z-[82]`) and other drawers.

Affected surfaces:
- `elaina-rs/Web/src/UI/Theater/hooks/useTheaterEditContextMenu.ts` (new), `TheaterWindow.tsx`, `TheaterInteractionOverlays.tsx`, `elaina-rs/Web/scripts/check-theater-compat-runtime.mjs` (Scenario L assertion).

Path/OS compatibility check:
- DOM only. Clipboard read permission behavior differs per WebView (WebView2 / WebKitGTK); failure path is a notice, not an error.

Verification:
- `npm --prefix elaina-rs/Web run build`; `node elaina-rs/Web/scripts/check-theater-stage.mjs`; `node elaina-rs/Web/scripts/check-theater-compat-runtime.mjs` (right-click a `藏书阁` text field → themed menu with the edit items, native default prevented; `复制` copies the selection).

Real-run plan / Startup sync plan:
- Rendered Playwright check with the Scenario L mock; `deploy-debug.ps1 -NoRestart`.

Rollback/follow-up risks:
- Paste through the menu depends on WebView clipboard-read permission (unverified in WebView2); `Ctrl+V` always works. Other windows (companion settings) still use the native editing menu.

### Result Record (Theater Themed Edit Context Menu)
- **Changed**: new `hooks/useTheaterEditContextMenu.ts` wired in `TheaterWindow.tsx`; `TheaterContextMenu` raised to `z-[100]`; `check-theater-compat-runtime.mjs` L7h (right-click the `藏书阁` preset filter → native default prevented, themed menu lists `撤销/剪切/复制/粘贴/全选`, `全选` selects `0..4` and keeps focus).
- **Verified**: `npm --prefix Web run build`: PASSED. `check-theater-stage.mjs`: PASSED. `check-theater-compat-runtime.mjs`: PASSED 4/4 consecutive runs after adding a 400ms settle wait (first version flaked once when the menu was checked before the filtered list settled).
- **Real-run result**: rendered Playwright with the Scenario L mock. Menu `粘贴` through `navigator.clipboard.readText` under WebView2 permission policy, and `撤销/剪切` via `execCommand` in the live app, are unverified.
- **Startup sync result**: deployed (same debug build as the overlay pinning update).
- **Problems encountered**: one unrelated intermittent L6 failure (`Send button must trigger theater_send_turn`, sendCalls 0 while the stop button appeared) seen once across 8 runs; the send path was not touched — likely an existing timing race between the async send dispatch and the immediate stop click.
- **Remaining risks/follow-up**: other windows (companion settings) still show the native editing menu; sandbox card iframes keep their own browser menu.
- **Commit**: not committed — repository blocked by git `dubious ownership` pending user `safe.directory` authorization.

---

## Theater Dual-UI Deduplication (Card Chrome Overlap & Duplicate Status Bars) & Unified Context Menu (Sandbox Iframes + Non-Text Inputs)

Scope:
1. **Eliminate card-UI vs Theater-chrome overlap and duplicate status surfaces**:
   - `TavernCompatRenderer.tsx`: move the inline widget mini-capsule (`w.name`, `↻`, `⤢`) out of the card canvas (`absolute right-2 top-1.5` overlapped card top-right buttons) into a slim non-overlapping external micro-bar above the widget container; pass `onRequestReload` / `onRequestExpand` into `TheaterHtmlWidget`.
   - `tavernCompatPipeline.ts`: do not synthesize phantom `<StatusPlaceHolderImpl/>` `statusWidgets` on pure full-page interactive card openings (`prose === "" && inlineWidgets.length > 0`, e.g., portrait galleries or custom openers).
   - `TheaterWindow.tsx`: deduplicate the inline `✦ 本幕状态档案` footer strip and the bottom composer `状态档案 (N)` button so only ONE status entry renders at a time: pure interactive widget pages and pages where the card already renders an inline `<details>` / HTML status panel suppress the footer strip and keep only the single quiet composer pill; normal prose pages showing the inline footer strip suppress the duplicate composer pill.
2. **Eliminate native browser right-click menu leaks across the entire complex UI**:
   - `main.tsx`: respect `event.shiftKey` (preserving Shift+Right-Click for dev tools) and restrict native-menu passthrough strictly to text-editable controls (`TEXTAREA`, `isContentEditable`, or text-type `<INPUT>`), stopping `checkbox` / `range` / `radio` / `color` / `file` inputs from leaking Chromium's default menu.
   - `Sandbox/types.ts`, `Service/theaterBridgeHost.ts`, `Sandbox/host.ts`, `TheaterHtmlWidget.tsx`: intercept unhandled `contextmenu` inside every sandbox `<iframe>` (still preserving `shiftKey` and card-handled `defaultPrevented`), forward viewport-translated coordinates and target metadata (`editable`, `selectedText`, `imageSrc`, `linkHref`) to the host via `elaina_sandbox_contextmenu`, and support `elaina_sandbox_edit_action` back into the iframe.
   - `hooks/useTheaterEditContextMenu.ts` + `TheaterInteractionOverlays.tsx`: handle Theater sub-panel text selections and images alongside editable inputs, handle `"elaina:theater-sandbox-contextmenu"` with the unified themed `TheaterContextMenu` (edit actions, copy selection, image lightbox/copy URL, reload/expand/fallback), and dismiss `TheaterContextMenu` on window `blur` when clicking back into an iframe.

Affected surfaces:
- `elaina-rs/Web/src/main.tsx`
- `elaina-rs/Web/src/Sandbox/{types.ts,host.ts}`
- `elaina-rs/Web/src/Service/theaterBridgeHost.ts`
- `elaina-rs/Web/src/UI/Theater/{TheaterWindow.tsx,TheaterHtmlWidget.tsx,TheaterInteractionOverlays.tsx,hooks/useTheaterEditContextMenu.ts,renderers/TavernCompatRenderer.tsx,renderers/tavernCompatPipeline.ts}`
- `elaina-rs/Web/scripts/check-theater-compat-runtime.mjs`

Path/OS compatibility check:
- Pure DOM/postMessage/CSS changes; no file paths or OS-specific code. Works across WebView2 and WebKitGTK.

Implementation steps:
1. Update `tavernCompatPipeline.ts`, `TavernCompatRenderer.tsx`, and `TheaterWindow.tsx` to remove overlapping widget chrome and duplicate status controls.
2. Update `main.tsx`, `Sandbox/{types.ts,host.ts}`, `theaterBridgeHost.ts`, `TheaterHtmlWidget.tsx`, `useTheaterEditContextMenu.ts`, and `TheaterInteractionOverlays.tsx` for unified right-click menus across main DOM, sub-panels, non-text inputs, and sandbox iframes.
3. Add Playwright assertions in `check-theater-compat-runtime.mjs` covering: (a) external non-overlapping widget bar + single status entry deduplication, (b) non-text `<input type="checkbox">` suppressing native context menu, and (c) right-clicking inside a sandbox iframe suppressing the native menu and emitting `elaina_sandbox_contextmenu` -> themed `TheaterContextMenu`.
4. Run `npm --prefix elaina-rs/Web run build`, `check-theater-stage.mjs`, `check-theater-compat-runtime.mjs`, `check-doc-links.mjs`, and deploy debug build to `Startup/`.

Verification:
- `npm --prefix elaina-rs/Web run build`
- `node elaina-rs/Web/scripts/check-theater-stage.mjs`
- `node elaina-rs/Web/scripts/check-theater-compat-runtime.mjs`
- `node elaina-rs/scripts/check-doc-links.mjs`

Real-run plan:
- Rendered Playwright checks against built `Web/dist` + live sandbox iframes; debug rebuild via `deploy-debug.ps1 -NoRestart`. Real card live verification with the user.

Startup sync plan:
- `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart`.

Rollback/follow-up risks:
- Cards that deliberately register their own `contextmenu` listener calling `e.preventDefault()` continue to work because `host.ts` checks `event.defaultPrevented`.
- Companion settings (`SettingsPanel`) text fields outside Theater still use native edit menus unless a shared app-wide edit menu is mounted later.

### Result Record (Theater Dual-UI Deduplication & Unified Context Menu)
- **Changed**:
  - `TavernCompatRenderer.tsx`: moved inline widget mini-capsule (`w.name`, `↻`, `⤢`) out of the card canvas into a non-overlapping external micro-bar (`data-testid="widget-external-bar"`) above the widget; forwarded `onRequestReload` / `onRequestExpand` to `TheaterHtmlWidget`.
  - `tavernCompatPipeline.ts`: tagged synthesized `<StatusPlaceHolderImpl/>` widgets with `isSyntheticStatus` and dropped them on pure full-page interactive openings (`prose === "" && inlineWidgets.length > 0`).
  - `TheaterWindow.tsx`: split `showInlineFooterStatusBar` vs `showToolbarStatusButton` so at most one status entry renders on screen (suppressing the duplicate composer pill when the inline `本幕状态档案` strip is shown, and suppressing the footer strip on pure interactive pages or cards that already render an inline `<details>` / HTML status block).
  - `main.tsx`: preserved `event.shiftKey` passthrough and restricted native-menu passthrough to text-editable inputs only (blocking native menus on `checkbox`/`range`/`radio`/`color`/`file`).
  - `Sandbox/{types.ts,host.ts}`, `theaterBridgeHost.ts`, `TheaterHtmlWidget.tsx`, `hooks/useTheaterEditContextMenu.ts`, `TheaterInteractionOverlays.tsx`: added cross-origin sandbox `contextmenu` interception (`elaina_sandbox_contextmenu`) and edit-action round-trip (`elaina_sandbox_edit_action`), listened on `document` in bubble phase so read-only selections & images in Theater sub-panels also use the themed `TheaterContextMenu` before `main.tsx`'s `window` fallback, and added `window` `blur` dismissal when clicking back into an iframe.
  - `check-theater-compat-runtime.mjs`: added assertions for external widget bar non-overlap, zero duplicate toolbar `状态档案` button, sandbox iframe `contextmenu` suppression + `Shift+Right-Click` passthrough + `elaina_sandbox_contextmenu` emission, and non-text `<input type="checkbox">` native-menu suppression.
- **Verified**: `npm --prefix Web run build` (PASSED), `check-theater-stage.mjs` (PASSED), `check-theater-compat-runtime.mjs` (PASSED 2/2 consecutive runs), `check-doc-links.mjs` (PASSED, 190 links in 52 files).
- **Real-run result**: rendered Playwright with built `Web/dist` and live sandbox iframes; live WebView2 card interaction (including `立绘展示页面` and `悬浮球` / third-party cards) and clipboard paste permissions await user verification in Debug.
- **Startup sync result**: deployed (`deploy-debug.ps1 -NoRestart -SkipWeb`, stopped PID 38692, `Startup/elaina-tauri-debug.exe` SHA-256 verified).
- **Problems encountered**: initial test assertion queried `iframe` inside a static Shadow DOM widget and `input[type="checkbox"]` in Codex (which uses custom buttons); updated assertions to check the actual widget body sibling and a mounted native checkbox element.
- **Remaining risks/follow-up**: `SettingsPanel` (`星相仪`) and other non-Theater windows still use native editing menus on text fields.
- **Commit**: not committed — `git` remains blocked by `dubious ownership` (`E:/Elaina` not yet in `C:/Users/20476/.gitconfig`).

---

## Theater Catalog Redesign: Full-Width Split Bookshelf & Reading Desk (`TheaterCatalogDrawer` + `TheaterFolio.css`)

Scope:
- User feedback: the 396px narrow accordion `目录` (`TheaterCatalogDrawer.tsx`) is too cramped to manage 30+ character cards and multi-session histories per card. User approved a full-width two-pane **Bookshelf + Reading Desk** form styled strictly with Elaina Theater's native UI design system (`parchment` sunlit grimoire, `adaptive`/`vellum` light porcelain, and `adaptive`-dark/`nocturne` obsidian slate).
- Left pane (`.theater-bookshelf-wall`): responsive standing `3:4` bound volumes (`.theater-book-volume`) grouped into physical shelf rows resting on themed `.theater-shelf-plank` ledges (2–4 books per shelf via `ResizeObserver`), with book-spine hinge groove, subtle page-edge rim, silk `.theater-bookmark-ribbon` pin/favorite (persisted in `localStorage`), real character cover portrait (`object-cover object-top`), slim `世界书 N · M 卷` metadata before hydration, single-click select to right desk, double-click / `继续` direct enter, plus high-density `列表` view toggle, filter pills (`全部` / `★ 置顶` / `有存档` / `前端卡`), dynamic tag strip, and sort selector (`最近翻阅` / `存档最多` / `角色名称` / `开场白多`).
- Right pane (Reading Desk): selected card frontispiece (cover, full name, tags, compatibility badges/warnings, opening picker, inline voice binding editor, 2-step card removal), active-session settings strip (memory scope, full-width preset selector, worldbook quick chips) shown only when inspecting the active card, and a spacious per-card conversations manager (`+ 新开一篇`, per-card session search when ≥4 sessions, batch multi-select delete toggle, inline rename, 2-step `确认删` with `stopPropagation`, and `继续阅读`).
- Preserve all existing contracts: `<aside className="parchment-page theater-subpanel ...">` root, deferred `bookcaseData` when closed, zero eager `theater_card` hydration for inactive slim cards, `收起` close button, `button[title*="<title>"]:has-text("继续")`, and 12-panel mutual exclusion.

Affected surfaces:
- `elaina-rs/Web/src/UI/Theater/TheaterFolio.css`
- `elaina-rs/Web/src/UI/Theater/overlays/TheaterCatalogDrawer.tsx`
- `elaina-rs/Web/scripts/check-theater-compat-runtime.mjs`

Path/OS compatibility check:
- Pure frontend React + CSS + `localStorage`; no paths or OS-specific code.

Implementation steps:
1. Add native-themed bookshelf CSS rules (`.theater-bookshelf-wall`, `.theater-shelf-plank`, `.theater-book-volume`, `.theater-bookmark-ribbon`) for `parchment`, modern light, and dark/`nocturne` surfaces in `TheaterFolio.css`.
2. Rewrite `TheaterCatalogDrawer.tsx` as the full-width split Bookshelf & Reading Desk using existing `GrimoireButton`, `grimoire-ledger-input`, `grimoire-folio-pane`, `grimoire-stamp`, and `.theater-subpanel` primitives.
3. Extend `check-theater-compat-runtime.mjs` to assert bookshelf plank rendering, two-pane card selection into the right desk, and shelf/list view toggle while preserving all L3b/L7 slim-hydration assertions.
4. Build (`npm --prefix Web run build`), run `check-theater-stage.mjs` and `check-theater-compat-runtime.mjs`, inspect real headless screenshots in light + dark + parchment themes, deploy debug build to `Startup/`.

Verification:
- `npm --prefix elaina-rs/Web run build`
- `node elaina-rs/Web/scripts/check-theater-stage.mjs`
- `node elaina-rs/Web/scripts/check-theater-compat-runtime.mjs`
- `node elaina-rs/scripts/check-doc-links.mjs`
- Visual inspection of rendered light & dark catalog screenshots.

Real-run plan / Startup sync plan:
- Rendered Playwright checks against built `Web/dist`; `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart`.

Rollback/follow-up risks:
- Pin/favorite and view/sort preferences are stored in `localStorage` (not synced to backend catalog JSON). Multi-session batch delete invokes `onDeleteSession` sequentially.

### Result Record (Theater Catalog Redesign: Full-Width Split Bookshelf & Reading Desk)
- **Changed**:
  - `TheaterFolio.css`: added native-themed bookshelf rules (`.theater-bookshelf-wall`, `.theater-bookshelf-desk`, `.theater-shelf-plank`, `.theater-book-volume`, `.theater-book-cover-plate`, `.theater-bookmark-ribbon`, `.theater-shelf-pill`, `.theater-book-fallback`) covering `parchment` (sunlit walnut-brass), modern light (`adaptive` light / `vellum`), and dark (`adaptive` dark / `nocturne`, incl. inverted screen-blended fallback lineart).
  - `TheaterCatalogDrawer.tsx`: rebuilt as a full-width two-pane Bookshelf + Reading Desk using existing `GrimoireButton`, `grimoire-ledger-input`, `grimoire-folio-pane`, `grimoire-stamp`, and `.theater-subpanel` primitives — responsive standing `3:4` volumes on physical shelf ledges (2–4 per row via `ResizeObserver`), silk bookmark pin/favorite (`localStorage`), shelf/list view toggle, filter pills (`全部`/`★ 置顶`/`有存档`/`前端卡`), dynamic tag strip, sort selector, and right-side reading desk with selected card frontispiece, active-session settings strip, per-card session search, batch multi-select session delete, inline rename, and 2-step delete confirm.
  - `check-theater-compat-runtime.mjs`: extended L3b with shelf-plank, reading-desk, and `书架`/`列表` toggle assertions while preserving slim zero-hydration (`getCardCalls === 0`) and `继续` switch checks.
- **Verified**: `npm --prefix Web run build` (PASSED), `check-theater-stage.mjs` (PASSED), `check-theater-compat-runtime.mjs` (PASSED), `check-doc-links.mjs` (PASSED, 190 links in 52 files). Visually self-inspected 4 rendered screenshots (`1280×800` adaptive light, `暮夜墨`, `羊皮纸`, and `960×620` narrow); fixed top-edge lift clipping (`pt-1` -> `pt-3`) and dark fallback lineart visibility, then rebuilt and re-verified. Independent blind visual review was not run.
- **Real-run result**: rendered Playwright checks against built `Web/dist`; live 30+-card scroll smoothness, real portrait cover crops, and batch session deletion await user verification in Debug.
- **Startup sync result**: deployed (`deploy-debug.ps1 -NoRestart -SkipWeb`, `Startup/elaina-tauri-debug.exe` SHA-256 verified).
- **Problems encountered**: initial screenshot pass showed 3px top-border clipping on lifted first-row books and faint multiply-blended fallback lineart in dark mode; both resolved in the same pass.
- **Remaining risks/follow-up**: pin/view preferences live in `localStorage`; custom user-created shelves/folders can be added later if needed.
- **Commit**: not committed — `git` remains blocked by `dubious ownership` (`E:/Elaina` not yet in `C:/Users/20476/.gitconfig`).

---

## Dynamic Persona Analyzer Proxy-HTML Guard, Unified Status Bar Entry, Simplified Notes/Analyzer UI & Bottom-Toolbar Script Shortcuts

Scope:
1. **Guard Dynamic Persona Analyzer against proxy empty-response HTML error cards (`crates/core/src/runtime/theater/persona_analyzer.rs`)**:
   - Detect third-party relay empty-response / HTML error banners (e.g. `<!-- 响应内容为空... --><div><style>...`, pure HTML/CSS error pages with no real prose) before writing a dossier entry; reject the poisoned reply, preserve any previous valid entry, record an actionable `last_error`, emit `"error"`, and add unit tests.
2. **Unified, prominent Status Bar entry & clear source distinction (`TheaterChapterBar.tsx`, `TheaterStatusDockWing.tsx`, `TheaterNotesDrawer.tsx`, `TheaterWindow.tsx`)**:
   - Add a persistent, theme-adaptive `状态栏` toggle button (`data-testid="chapter-status-dock-btn"`, bespoke 1.5px SVG icon) on the right side of `TheaterChapterBar` to toggle the unified side-by-side `TheaterStatusDockWing` (never covers prose).
   - Clarify `TheaterStatusDockWing` tab labels (`卡内原版` / `数值档案` / `剧场账簿`) and show a concise note inside `剧场账簿` (and inside `备忘 -> 记忆表册`) when the card already provides its own status bar, with a 1-click jump to open/view the card's status panel.
   - Rename `备忘` tab `◆ 人设 · 作者注` -> `◆ 我的人设 · 作者注` so player persona is unmistakably distinct from AI `动态人设`.
3. **De-clutter `动态人设` default surface (`TheaterPersonaAnalyzerPanel.tsx`)**:
   - Replace the 4 technical stamps (`每 N 幕自动分析` / `@D2 保护缓存` / `通用模板` / `机械去八股`) on the main header with one concise plain-language status line (keeping all technical toggles inside `设置 & 模板`), and render the `全部/在场/历史/固定` filter row only when `entries.length > 1`.
4. **Move `卡内脚本快捷栏` out of story top into the bottom composer toolbar (`TheaterSessionScriptHost.tsx`, `TheaterManuscriptStage.tsx`, `TheaterComposerToolbar.tsx`, `TheaterWindow.tsx`)**:
   - Remove the hardcoded-parchment full-width bar above story prose; expose card script buttons (`重新处理变量`, `重新读取初始变量`, etc.) via a compact, theme-adaptive `脚本 (N) ▾` pill popover in `TheaterComposerToolbar` with a quiet debug-viewport toggle inside.
5. **Non-overlapping theme-adaptive toast (`TheaterWindow.tsx`)**:
   - Move the editorial `notice` toast to `bottom-[96px] left-1/2 -translate-x-1/2` with `theater-subpanel` styling so it adapts to dark/light/parchment themes and never obscures drawer headings.
6. **Sandbox ready-handshake race fix (`TheaterHtmlWidget.tsx`, `Sandbox/host.ts`)**:
   - Attach the sandbox `message` listener in `useLayoutEffect` (instead of passive `useEffect`), keep `minHeight`/`maxHeight` in a ref so viewport expansion never tears down the listener or resets `mountedRef`, guard duplicate `elaina_sandbox_ready` events, and add a short bounded ready-retry timer in `host.ts` (cleared immediately upon `elaina_sandbox_mount`) so fast-cached local iframes can never lose their initial mount handshake.

Affected surfaces:
- `elaina-rs/crates/core/src/runtime/theater/persona_analyzer.rs`
- `elaina-rs/Web/src/UI/Theater/{TheaterWindow.tsx,TheaterChapterBar.tsx,TheaterStatusDockWing.tsx,TheaterPersonaAnalyzerPanel.tsx,TheaterSessionScriptHost.tsx,TheaterManuscriptStage.tsx,TheaterComposerToolbar.tsx,TheaterStageOverlays.tsx,TheaterHtmlWidget.tsx,overlays/TheaterNotesDrawer.tsx}`
- `elaina-rs/Web/src/Sandbox/host.ts`
- `elaina-rs/Web/scripts/check-theater-compat-runtime.mjs`

Path/OS compatibility check:
- Pure Rust text validation + React/CSS; no paths or OS-specific code.

Verification:
- `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-core --lib -- theater persona_analyzer`
- `ELAINA_SKIP_WEB_BUILD=1 cargo check --workspace`
- `npm --prefix elaina-rs/Web run build`
- `node elaina-rs/Web/scripts/check-theater-stage.mjs`
- `node elaina-rs/Web/scripts/check-theater-compat-runtime.mjs`
- `node elaina-rs/scripts/check-doc-links.mjs`

Real-run plan / Startup sync plan:
- Automated Rust unit tests + Playwright Theater runtime checks + `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart` (rebuilds Rust + embeds fresh Web bundle + syncs `Startup/elaina-tauri-debug.exe`).

Rollback/follow-up risks:
- All changes are UI ergonomics + defensive validation; existing saved dossiers, sessions, and card scripts remain fully compatible.

### Result Record (Dynamic Persona Analyzer Proxy-HTML Guard, Unified Status Bar Entry, Simplified Notes/Analyzer UI, Bottom-Toolbar Script Shortcuts & Sandbox Handshake Race Fix)
- **Changed**:
  - `crates/core/src/runtime/theater/persona_analyzer.rs`: added `detect_proxy_empty_or_html_error` guard before saving a dossier entry so third-party relay empty-response HTML/CSS error cards are rejected without overwriting valid entries or polluting `@D2`, plus 3 unit tests.
  - `TheaterChapterBar.tsx`, `TheaterStatusDockWing.tsx`, `overlays/TheaterNotesDrawer.tsx`, `TheaterStageOverlays.tsx`, `TheaterWindow.tsx`: added persistent theme-adaptive `状态栏` toggle (`data-testid="chapter-status-dock-btn"`) on `TheaterChapterBar`; clarified source labels & tabs in `TheaterStatusDockWing` (`卡内原版` / `数值明细` / `剧场账簿`) and added contextual tips in `剧场账簿` and `备忘 -> 记忆表册` (with 1-click `打开右侧状态栏 →`) when the card already provides its own status bar; renamed `◆ 人设 · 作者注` -> `◆ 我的人设 · 作者注`.
  - `TheaterPersonaAnalyzerPanel.tsx`: replaced the 4 header technical stamps with a single plain-language auto-run status line; moved `RUBY 模板`/`通用模板` badge inside `设置 & 模板`; hid group filter bar when `entries.length <= 1`.
  - `TheaterSessionScriptHost.tsx`, `TheaterManuscriptStage.tsx`, `TheaterComposerToolbar.tsx`, `TheaterWindow.tsx`: moved card script shortcut buttons out of the hardcoded-parchment top banner into a compact theme-adaptive `脚本 (N) ▾` pill popover (`data-testid="composer-script-shortcuts-btn"`) in `TheaterComposerToolbar` (with quiet debug-viewport toggle inside).
  - `TheaterWindow.tsx`: moved editorial `notice` toast to `bottom-[96px] left-1/2 -translate-x-1/2 z-[65]` with `theater-subpanel` styling so it adapts to all themes and never covers drawer titles.
  - `TheaterHtmlWidget.tsx`, `Sandbox/host.ts`: switched sandbox `message` listener to `useLayoutEffect`, moved `minHeight`/`maxHeight`/`sessionId` into refs so toggling script viewport or binding session never resets `mountedRef`, made `elaina_sandbox_ready` idempotent, and added a bounded ready-retry timer in `host.ts` (cleared immediately on `elaina_sandbox_mount`).
  - `check-theater-compat-runtime.mjs`: added Scenario `L7g-2` asserting `[data-testid="chapter-status-dock-btn"]` toggles `TheaterStatusDockWing` with both `卡内原版` and `剧场账簿` tabs.
- **Verified**: `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-core --lib -- theater persona_analyzer` (`54 passed; 0 failed`), `ELAINA_SKIP_WEB_BUILD=1 cargo check --workspace` (PASSED), `npm --prefix E:\Elaina\elaina-rs\Web run build` (`tsc` + 14 gates + `vite build`, PASSED), `check-theater-stage.mjs` (PASSED), `check-theater-compat-runtime.mjs` (PASSED 2/2 consecutive runs including L3d, L4, L7g-2), `check-doc-links.mjs` (PASSED, 190 links in 52 files).
- **Real-run result**: automated Rust unit tests and Playwright headless checks against built `Web/dist`; live WebView2 visual confirmation with real multi-script cards (e.g. `穿越女尊`), relay error recovery, and interactive status dock usage await user verification in Debug.
- **Startup sync result**: deployed (`deploy-debug.ps1 -NoRestart -SkipWeb`, `Startup/elaina-tauri-debug.exe` `60.2 MB`, SHA-256 `DBD57A5846BAFF9E0F67A64F32584BE01F54F114A99F257933EB7FB5DE97D5D2` verified).
- **Problems encountered**: (1) L3d expected `RUBY 模板` visible when `设置 & 模板` was open — fixed by rendering the template-source badge inside `设置 & 模板`; (2) intermittent L4 timeout revealed a real React passive-`useEffect` vs fast-cached iframe `elaina_sandbox_ready` race — fixed via `useLayoutEffect` + bounded ready-retry in `host.ts`, verified 2/2 consecutive runs; (3) lowercase `e:` drive letter in `npm --prefix` triggered Vite HTML inline-proxy path mismatch — uppercase `E:` builds cleanly.
- **Remaining risks/follow-up**: any already-saved poisoned dossier entry created before this fix stays in the branch until manually deleted or overwritten by the next valid `立即分析` run; Release binary (`Startup/elaina-tauri.exe`) not yet rebuilt.
- **Commit**: not committed — `git` remains blocked by `dubious ownership` (`E:/Elaina` not yet in `C:/Users/20476/.gitconfig`).

---

## Theater ComfyUI Workflow Adapter, Anima3 Prompt Templates, Negative Prompt & Auto-CG

Scope:
1. **ComfyUI image-generation protocol (`ProviderApiType::ComfyUi`) & HTTP workflow runner**:
   - Add `ProviderApiType::ComfyUi` (`"comfyui"`) across Rust config (`api_type.rs`), `model_catalog.rs` (skip background `/models` refresh just like `AzureOpenai`), `client_factory.rs` (exclude from LLM chat clients), and frontend `tts.ts` / `providerApiTypes.ts` (including local `http://127.0.0.1:8188` preset).
   - Implement `crates/core/src/infra/providers/comfyui_image.rs` wired through `image_generation.rs`:
     - Pure HTTP flow: `GET /system_stats` health probe, optional `POST /upload/image` for `%reference_image%`, JSON-tree-safe placeholder substitution (`%prompt%`, `%negative_prompt%`, `%width%`, `%height%`, `%seed%`, `%reference_image%`), `POST /prompt`, bounded `GET /history/{prompt_id}` polling with fast error detection, and `GET /view` raster fetch under the existing 16 MiB cap.
     - Portable workflow store under `<runtime_root>/Data/ComfyWorkflows/` with list/import/delete operations, smart auto-annotation for raw ComfyUI `Save (API Format)` JSON graphs (detecting positive/negative `CLIPTextEncode`, `KSampler`/`RandomNoise`, `Empty*LatentImage`), and an editable starter Anima3 DiT workflow template.
   - Extend `DrawingOptions` with optional `negative_prompt`, `comfy_workflow_json`, and `seed`; allow validated `WxH` dimensions (`256..=2048`, multiple of 8) for `ComfyUi` while preserving strict OpenAI/Gemini whitelists.
2. **Anima3 prompt distillation templates, negative prompt & per-turn auto-CG**:
   - Extend `TheaterDrawingConfig` & `TheaterGenerateCgOptions` (`models.rs`) with `#[serde(default)]` fields: `prompt_template` (`natural_prose` | `anima3_hybrid` | `danbooru_tags` | `custom`), `custom_distill_prompt`, `negative_prompt`, `comfy_workflow_id`, and `auto_cg` (default `false`).
   - Update `resolve_visual_prompt_for_turn` (`memory_ops.rs`) to format prompts per template (including Anima3 Danbooru-tag + natural-language hybrid) and pass negative prompt + ComfyUI workflow JSON into `SceneVisualService`.
   - Add `spawn_post_turn_auto_cg` (`memory_ops.rs` + `turn_engine.rs`) guarded by a per-session in-flight lock (`generating_cg_sessions`), emitting `cg_ready` / `cg_error` events handled by `useTheaterEventStream.ts`.
   - Register Theater commands: `theater_list_comfy_workflows`, `theater_import_comfy_workflow`, `theater_delete_comfy_workflow`, `theater_probe_comfyui`.
3. **Frontend CG Studio & Settings integration**:
   - Upgrade `TheaterCgStudioModal.tsx`, `TheaterWindow.tsx`, `theaterApi.ts`, `commandBus.ts`, and `useTheaterEventStream.ts` to select `ComfyUI` providers, manage/import/probe workflows, choose prompt templates (incl. Anima3), edit negative prompts with 1-click preset fill, pick anime-friendly aspect resolutions, and toggle `每幕自动绘插画`.

Affected surfaces:
- `elaina-rs/crates/core/src/infra/loader/config/api_type.rs`
- `elaina-rs/crates/core/src/infra/providers/{mod.rs,comfyui_image.rs,image_generation.rs,model_catalog.rs,client_factory.rs}`
- `elaina-rs/crates/core/src/runtime/settings/model_catalog.rs`
- `elaina-rs/crates/core/src/runtime/theater/{mod.rs,models.rs,memory_ops.rs,turn_engine.rs,dispatch.rs}`
- `elaina-rs/Web/src/Service/{tts.ts,commandBus.ts,theaterApi.ts,settings/providerApiTypes.ts}`
- `elaina-rs/Web/src/UI/Theater/{TheaterWindow.tsx,hooks/useTheaterEventStream.ts,overlays/TheaterCgStudioModal.tsx}`

Path/OS compatibility check:
- All workflow files live under `runtime_root.join("Data").join("ComfyWorkflows")` with sanitized IDs; ComfyUI HTTP calls use `reqwest` across Windows/Linux/macOS with no OS-specific assumptions.

Implementation steps:
1. Add `ProviderApiType::ComfyUi` and implement `comfyui_image.rs` (store, auto-mapper, placeholder substitution, HTTP prompt/history/view/upload/probe + mock HTTP unit tests).
2. Wire `ComfyUi` into `image_generation.rs`, `model_catalog.rs`, `client_factory.rs`, and `TheaterManager` (`models.rs`, `memory_ops.rs`, `turn_engine.rs`, `dispatch.rs`).
3. Update frontend protocol types, `theaterApi.ts`, `commandBus.ts`, `useTheaterEventStream.ts`, `TheaterWindow.tsx`, and `TheaterCgStudioModal.tsx`.
4. Verify with Rust unit tests (mock ComfyUI server round-trip + auto-mapper + prompt templates), `cargo check --workspace`, `npm --prefix E:\Elaina\elaina-rs\Web run build`, `check-theater-stage.mjs`, `check-theater-compat-runtime.mjs`, and `deploy-debug.ps1 -NoRestart`.

Verification:
- `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-core --lib -- comfyui image_generation theater`
- `ELAINA_SKIP_WEB_BUILD=1 cargo check --workspace`
- `npm --prefix E:\Elaina\elaina-rs\Web run build`
- `node E:\Elaina\elaina-rs\Web\scripts\check-theater-stage.mjs`
- `node E:\Elaina\elaina-rs\Web\scripts\check-theater-compat-runtime.mjs`
- `node E:\Elaina\elaina-rs\scripts\check-doc-links.mjs`

Real-run plan / Startup sync plan:
- Executable Rust unit tests against an in-process mock ComfyUI HTTP server + Playwright headless checks against built `Web/dist` + `powershell -ExecutionPolicy Bypass -File E:\Elaina\elaina-rs\scripts\deploy-debug.ps1 -NoRestart -SkipWeb`.

Rollback/follow-up risks:
- All new `TheaterDrawingConfig` fields are `#[serde(default)]`; existing OpenAI/Gemini/Vertex flows remain unchanged. Live generation quality and VRAM usage on the user's local RTX 4070 Laptop GPU (8 GB VRAM) with real ComfyUI + Anima3 weights await user verification.

### Result Record (Theater ComfyUI Workflow Adapter, Anima3 Prompt Templates, Negative Prompt & Auto-CG)
- **Changed**:
  - `crates/core/src/infra/loader/config/api_type.rs`, `infra/providers/{mod.rs,comfyui_image.rs,image_generation.rs,model_catalog.rs,client_factory.rs,openai_compat_client/protocol.rs}`, `runtime/settings/model_catalog.rs`: added `ProviderApiType::ComfyUi` (`"comfyui"`), skipped ComfyUI in LLM client factory and `/models` background catalog refresh, implemented `comfyui_image.rs` (pure HTTP `GET /system_stats`, optional `POST /upload/image` for `%reference_image%`, JSON-tree-safe placeholder substitution, `POST /prompt`, bounded `GET /history/{id}` polling with execution-error extraction, `GET /view` raster fetch under 16 MiB cap, portable `<runtime_root>/Data/ComfyWorkflows/` store, auto-annotation of raw API-format ComfyUI graphs, and starter Anima3 DiT workflow skeleton), and extended `DrawingOptions` with `negative_prompt`, `comfy_workflow_json`, `seed`, and validated `WxH` dimensions for ComfyUI.
  - `crates/core/src/runtime/theater/{mod.rs,models.rs,memory_ops.rs,turn_engine.rs,dispatch.rs,workshop_ops.rs}`: extended `TheaterDrawingConfig` & `TheaterGenerateCgOptions` (`prompt_template`, `custom_distill_prompt`, `negative_prompt`, `comfy_workflow_id`, `auto_cg`), implemented `natural_prose` / `anima3_hybrid` / `danbooru_tags` / `custom` distillation templates, wired single-flight per-session `spawn_post_turn_auto_cg` emitting `cg_ready` / `cg_error`, and added `theater_list_comfy_workflows`, `theater_import_comfy_workflow`, `theater_delete_comfy_workflow`, and `theater_probe_comfyui`.
  - `Web/src/Service/{tts.ts,commandBus.ts,theaterApi.ts,settings/providerApiTypes.ts}`, `Web/src/UI/Theater/{TheaterWindow.tsx,TheaterStageOverlays.tsx,hooks/useTheaterEventStream.ts,overlays/TheaterCgStudioModal.tsx}`: added ComfyUI provider option & local preset (`http://127.0.0.1:8188`), upgraded `TheaterCgStudioModal` with workflow selector/importer/auto-mapper/Anima3 starter/live connection probe, prompt template picker, negative prompt editor with 1-click anime preset, anime-friendly resolutions (`832x1216`, `1216x832`, etc.), and `每幕自动绘插画` toggle + `cg_ready`/`cg_error` stream listeners.
- **Verified**: `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-core --lib -- comfyui image_generation theater` (`70 passed; 0 failed`, incl. in-process mock ComfyUI HTTP server probe/upload/prompt/history/view round-trip & Anima3 graph auto-mapper), `cargo check --workspace` (PASSED), `npm --prefix E:\Elaina\elaina-rs\Web run build` (`tsc` + 14 gates + `vite build`, PASSED), `check-theater-stage.mjs` (PASSED), `check-theater-compat-runtime.mjs` (PASSED), `check-doc-links.mjs` (PASSED, 190 links in 52 files).
- **Real-run result**: executable in-process mock ComfyUI HTTP round-trip and headless Playwright Theater suite against built `Web/dist`; live generation against a real local ComfyUI instance with Anima3 FP8/GGUF weights on RTX 4070 Laptop (8 GB VRAM) awaits user verification in Debug.
- **Startup sync result**: deployed (`deploy-debug.ps1 -NoRestart -SkipWeb`, `Startup/elaina-tauri-debug.exe` `60.4 MB`, SHA-256 `C469A15DE0964177AE5BC0D64EB1AE31699BA2E62ED36482B2B953BDF85618F4` verified).
- **Problems encountered**: initial test run surfaced 2 exhaustive `ProviderApiType` matches in `protocol.rs` / `protocol/tests.rs` and 8 `DrawingOptions` struct literals missing `..Default::default()`, all fixed cleanly; one pre-existing intermittent L6 send-button race occurred on the first Playwright run and passed cleanly on rerun.
- **Remaining risks/follow-up**: starter Anima3 workflow uses placeholder local filenames (`anima3-preview-fp8.safetensors`, `qwen_3_06b_base.safetensors`, `qwen_image_vae.safetensors`) that users should either edit or replace by importing their own working ComfyUI `Save (API Format)` JSON.
- **Commit**: not committed — `git` remains blocked by `dubious ownership` (`E:/Elaina` not yet in `C:/Users/20476/.gitconfig`).

---

## Anima3 V89 / Moss Prompt Alignment, `st-chatu8` Preset Importer & Per-Paragraph Inline Multi-Illustrations

Scope:
1. **Align built-in single-CG distillation templates with real Anima3 V89 & Moss V22 specifications (`memory_ops.rs`)**:
   - Update `anima3_hybrid` to enforce real Anima3 V89 rules: single-line lowercase comma+space prompt, zero quality tags (`masterpiece`/`best quality`/`score_`), zero lighting/color-grade/optical tags, spaces instead of underscores in Danbooru tags, and NL-first slot order (`sfw/nsfw -> count/gender -> camera/shot -> focal -> leading NL for subjects & composition -> character groups -> environment at end`).
   - Add `moss_nl` (`Moss 自然语言`) template matching Moss V22 conventions (`character (series)`, lighting allowed, structural tags + cohesive English natural-language body).
2. **`st-chatu8` preset importer, macro/trigger compiler & `<images>` XML parser (`crates/core/src/service/performance/chatu8_preset.rs`)**:
   - Support importing real `st-chatu8` JSON presets (both `{ "<name>": { "entries": [...] } }` and `{ "entries": [...] }`, e.g. `st_chatu8_test_context_anima_V89.json`, `st_chatu8_test_context_Moss_V22.json`, `Mosslayout_V11.46.json`) into `<runtime_root>/Data/Theater/Chatu8Presets/`.
   - Compile enabled entries respecting `triggerMode: "always" | "trigger"` (`triggerWords` / `andTriggerWords`), `{@setvar::k::v@}` / `{@getvar::k@}`, `{{roll ...}}`, `{{正文}}`, and `{{用户需求}}`.
   - Parse `<images>` / `<image>` blocks (`<regex>`, `<title_styled>`, `<size>`, `<prompts>`), strip `sāfe&` prefixes and unresolved `${...}$` call tokens, and derive a single-line text fallback when `<prompts>` is a Moss Layout JSON.
3. **Per-turn inline illustrations lifecycle (`models.rs`, `memory_ops.rs`, `dispatch.rs`, `useTheaterEventStream.ts`)**:
   - Add `TheaterInlineIllustration` and `inline_illustrations: Vec<TheaterInlineIllustration>` (`#[serde(default)]`) to `TheaterTurn`, plus `chatu8_preset_id` / `chatu8_image_count` to `TheaterDrawingConfig`.
   - Expose Theater commands: `theater_list_chatu8_presets`, `theater_import_chatu8_preset`, `theater_delete_chatu8_preset`, `theater_plan_inline_illustrations`, `theater_render_inline_illustration`, `theater_delete_inline_illustration`.
   - Route `spawn_post_turn_auto_cg` through the `st-chatu8` multi-image planner+renderer when `chatu8_preset_id` is configured, emitting `inline_cg_updated` events incrementally.
4. **Inline paragraph illustration mounting & CG Studio preset controls (`TheaterInlineIllustrationCard.tsx`, `TavernCompatRenderer.tsx`, `GrimoirePageRenderer.tsx`, `TheaterManuscriptStage.tsx`, `TheaterCgStudioModal.tsx`, `TheaterWindow.tsx`)**:
   - Mount each `TheaterInlineIllustration` right beneath its `<regex>` matched paragraph (with unmatched fallback at page end), supporting lightbox preview, prompt inspection, 1-click render/redraw, and delete.
   - Add `st-chatu8` preset import/select/count/plan/render-all controls and the `Moss 自然语言` option inside `TheaterCgStudioModal.tsx`.

Affected surfaces:
- `elaina-rs/crates/core/src/service/performance/{mod.rs,chatu8_preset.rs}`
- `elaina-rs/crates/core/src/runtime/theater/{mod.rs,models.rs,memory_ops.rs,dispatch.rs}`
- `elaina-rs/Web/src/Service/{commandBus.ts,theaterApi.ts}`
- `elaina-rs/Web/src/UI/Theater/{TheaterWindow.tsx,TheaterManuscriptStage.tsx,TheaterStageOverlays.tsx,hooks/useTheaterEventStream.ts,renderers/TavernCompatRenderer.tsx,renderers/GrimoirePageRenderer.tsx,renderers/TheaterInlineIllustrationCard.tsx,overlays/TheaterCgStudioModal.tsx}`

Path/OS compatibility check:
- Presets persist under `project_root.join("Data").join("Theater").join("Chatu8Presets")` with sanitized IDs; no OS-specific assumptions or hard-coded paths in production code.

Implementation steps:
1. Implement `service/performance/chatu8_preset.rs` with unit tests covering real V89/V22/Mosslayout schemas, trigger filtering, macro expansion, `sāfe&` stripping, and Moss Layout JSON fallback.
2. Wire `TheaterInlineIllustration`, V89/Moss distillation prompt alignment, `st-chatu8` planning/rendering, and dispatch commands in `runtime/theater/`.
3. Add frontend `TheaterInlineIllustrationCard`, paragraph mounting in both `TavernCompatRenderer` and `GrimoirePageRenderer`, event refresh, and `st-chatu8` controls in `TheaterCgStudioModal`.
4. Verify with Rust unit tests (including parsing the user's real V89/V22/Mosslayout files), `cargo check --workspace`, `npm --prefix E:\Elaina\elaina-rs\Web run build`, `check-theater-stage.mjs`, `check-theater-compat-runtime.mjs`, and deploy Debug binary to `Startup/`.

Verification:
- `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-core --lib -- chatu8 comfyui theater`
- `ELAINA_SKIP_WEB_BUILD=1 cargo check --workspace`
- `npm --prefix E:\Elaina\elaina-rs\Web run build`
- `node E:\Elaina\elaina-rs\Web\scripts\check-theater-stage.mjs`
- `node E:\Elaina\elaina-rs\Web\scripts\check-theater-compat-runtime.mjs`
- `node E:\Elaina\elaina-rs\scripts\check-doc-links.mjs`

Real-run plan / Startup sync plan:
- Automated Rust tests (incl. real V89/V22/Mosslayout JSON import & compile check) + Playwright checks against built `Web/dist` + `powershell -ExecutionPolicy Bypass -File E:\Elaina\elaina-rs\scripts\deploy-debug.ps1 -NoRestart -SkipWeb`.

Rollback/follow-up risks:
- All new fields are `#[serde(default)]`; existing single-CG sessions remain unchanged. Live multi-image LLM planning quality and ComfyUI rendering speed depend on the chosen LLM and local/cloud ComfyUI instance.

### Result Record (Anima3 V89 / Moss Prompt Alignment, `st-chatu8` Preset Importer & Per-Paragraph Inline Multi-Illustrations)
- **Changed**:
  - `crates/core/src/service/performance/{mod.rs,chatu8_preset.rs}`: added portable `<runtime_root>/Data/Theater/Chatu8Presets/` store, `st-chatu8` JSON importer (`parse_chatu8_preset_json`), macro & trigger compiler (`compile_chatu8_messages` supporting `triggerMode: "always" | "trigger"`, `triggerWords`/`andTriggerWords`, `{@setvar}`/`{@getvar}`, `{{roll ...}}`, `{{正文}}`, `{{用户需求}}`), and `<images>` XML parser (`parse_chatu8_images_output` stripping `sāfe&` prefixes & unresolved `${...}$` tokens, normalizing `<size>`, and deriving a single-line fallback from Moss Layout JSON).
  - `crates/core/src/runtime/theater/{mod.rs,models.rs,memory_ops.rs,turn_engine.rs,dispatch.rs,tests.rs}`, `runtime/theater_bridge.rs`: aligned `anima3_hybrid` distillation prompt to Anima3 V89 protocol (lowercase, no quality/lighting tags, spaces not underscores, NL-first before character groups, environment at end), added `moss_nl` template, added `TheaterInlineIllustration` on `TheaterTurn` and `chatu8_preset_id` / `chatu8_image_count` on `TheaterDrawingConfig`, implemented `plan_inline_illustrations_for_turn`, `render_inline_illustration`, `render_all_inline_illustrations`, `delete_inline_illustration`, routed `spawn_post_turn_auto_cg` through `st-chatu8` when configured, and registered 6 Theater commands.
  - `Web/src/Service/{commandBus.ts,theaterApi.ts}`, `Web/src/UI/Theater/{TheaterWindow.tsx,TheaterManuscriptStage.tsx,TheaterStageOverlays.tsx,hooks/useTheaterEventStream.ts,renderers/TheaterInlineIllustrationCard.tsx,renderers/TavernCompatRenderer.tsx,renderers/GrimoirePageRenderer.tsx,overlays/TheaterCgStudioModal.tsx}`: added paragraph-anchored inline illustration mounting (with unmatched fallback at turn end, lightbox zoom, prompt inspector, per-card render/redraw/delete), `inline_cg_updated` stream refresh, `Moss V22` prompt option, and Section IV `st-chatu8` preset import/plan/render-all controls in `TheaterCgStudioModal`.
- **Verified**: `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-core --lib -- chatu8 comfyui theater` (`60 passed; 0 failed`), `cargo check --workspace` (PASSED), `npm --prefix E:\Elaina\elaina-rs\Web run build` (`tsc` + 14 gates + `vite build`, PASSED), `check-theater-stage.mjs` (PASSED), `check-theater-compat-runtime.mjs` (PASSED), `check-doc-links.mjs` (PASSED, 190 links in 52 files). Pre-imported the user's 3 real presets (`anima3_v89`: 182 entries, `moss_v22`: 189 entries, `moss_layout_v11_46`: 194 entries) into `Data/Theater/Chatu8Presets/`.
- **Real-run result**: Rust unit tests + Playwright Theater runtime suite against built `Web/dist`; live LLM multi-image planning output quality with `anima3_v89`/`moss_v22` and actual ComfyUI image rendering await user verification in Debug.
- **Startup sync result**: deployed (`deploy-debug.ps1 -NoRestart -SkipWeb`, `Startup/elaina-tauri-debug.exe` `60.8 MB`, SHA-256 `2182F559223A3674ED1B8EFBAF39E1C827D4F09950C53EA3F54BAB01C23396FF` verified).
- **Problems encountered**: fixed 2 missing `inline_illustrations` struct fields in `theater_bridge.rs` and 3 local variable/segment field mismatches in `TavernCompatRenderer.tsx` / `GrimoirePageRenderer.tsx`; all resolved cleanly.
- **Remaining risks/follow-up**: `st-chatu8` presets that use external `${...}$` character/clothing DNA lookup tables strip unresolved call tokens until an optional character/wardrobe replacement dictionary is added; Moss Layout JSON renders via its flattened caption fallback on standard backends unless a layout-aware ComfyUI workflow is supplied.
- **Commit**: not committed — `git` remains blocked by `dubious ownership` (`E:/Elaina` not yet in `C:/Users/20476/.gitconfig`).

---

## Managed Colab L4+ GPU Grabber & Zero-Tunnel ComfyUI Runtime (`colab_comfy.rs` + CG Studio Panel)

Scope:
1. **Managed Colab GPU allocation & lifecycle backend (`crates/core/src/runtime/theater/colab_comfy.rs`)**:
   - Portable PATH-based discovery of installed Colab CLI profiles (`colab`, `colab2`, or user-configured CLI commands) and OpenSSH (`ssh`), with zero hard-coded absolute user paths.
   - Manageable GPU grabbing queue persisted at `<project_root>/Data/Theater/colab_comfy_config.json`:
     - Toggleable accounts, reorderable/toggleable GPU tier priority (default `["L4", "G4", "A100", "H100"]`, never silently falling back to `T4` or local GPU), per-attempt timeout, max rotation rounds, optional continuous retry mode, idle auto-stop timer (default 30 min), and stop-on-exit toggle.
     - Live attempt ledger (`ColabGrabAttempt`: round, account, GPU, timestamps, outcome, detail), live cancel token (`取消抢卡`), account usage/sessions inspection (`<cli> usage` & `<cli> sessions`), attach-to-existing-session support, and remote session stop controls.
   - Zero-third-party-tunnel ComfyUI bootstrap & encrypted port forwarding:
     - Runs an idempotent ComfyUI + `circlestone-labs/Anima` bootstrap inside the Colab VM (`anima-aesthetic-v1.1.safetensors`, `anima-preview3-base.safetensors`, `anima-base-v1.0.safetensors`, or `anima-turbo-v1.2b.safetensors` + `qwen_3_06b_base.safetensors` + `qwen_image_vae.safetensors`), with optional Google Drive model cache mount and optional HF token.
     - Launches background OpenSSH `-N -L 127.0.0.1:<local_port>:127.0.0.1:8188` using `ProxyCommand="<cli> ssh --proxy-mode -s <session>"` (with `CREATE_NO_WINDOW` on Windows and OS-appropriate `UserKnownHostsFile`), probes `GET /system_stats` until ready, and enforces idle auto-stop + clean `Drop` teardown.
   - Auto-generates/updates the matching Anima ComfyUI workflow JSON (`colab_anima_managed`) and allows zero-config drawing via managed provider ID `"__colab_comfy__"` in `memory_ops.rs` (touching idle activity on every generation).
2. **Protocol & Frontend Colab GPU Management Console (`dispatch.rs`, `commandBus.ts`, `theaterApi.ts`, `TheaterCgStudioModal.tsx`, `TheaterWindow.tsx`, `useTheaterEventStream.ts`)**:
   - Register Theater commands: `theater_colab_get_state`, `theater_colab_save_config`, `theater_colab_refresh_accounts`, `theater_colab_start_grab`, `theater_colab_cancel_grab`, `theater_colab_attach_session`, `theater_colab_stop`.
   - Emit `colab_comfy_status` events on phase/attempt/log updates.
   - Add a collapsible **「☁ Colab 云端抢卡与实例管理」** panel inside `TheaterCgStudioModal.tsx` exposing account/usage cards, GPU priority reorder/toggle pills, Anima variant selector, Drive/HF cache options, idle auto-stop control, live grab-attempt table, cancel/start/stop/attach buttons, and 1-click selection of `☁ Colab 云端 ComfyUI（托管实例）` as the drawing provider.

Affected surfaces:
- `elaina-rs/crates/core/src/infra/providers/comfyui_image.rs`
- `elaina-rs/crates/core/src/runtime/theater/{mod.rs,colab_comfy.rs,memory_ops.rs,dispatch.rs}`
- `elaina-rs/Web/src/Service/{commandBus.ts,theaterApi.ts}`
- `elaina-rs/Web/src/UI/Theater/{TheaterWindow.tsx,hooks/useTheaterEventStream.ts,overlays/TheaterCgStudioModal.tsx}`

Path/OS compatibility check:
- All CLI executables (`colab`, `colab2`, `ssh`) resolve via `PATH` or user config; `CREATE_NO_WINDOW` and `UserKnownHostsFile` sit behind `#[cfg(windows)]` / `#[cfg(not(windows))]`; config persists under `project_root.join("Data").join("Theater")`.

Implementation steps:
1. Add variant-aware `starter_anima_workflow_json(variant)` to `comfyui_image.rs` using exact verified `circlestone-labs/Anima` filenames.
2. Implement `runtime/theater/colab_comfy.rs` (config persistence, PATH discovery, multi-account/multi-tier GPU grabber with cancel token & attempt ledger, VM bootstrap script generator, SSH tunnel spawner, idle watchdog, clean `Drop` teardown, and unit tests).
3. Wire `ColabComfyManager` into `TheaterManager`, `"__colab_comfy__"` virtual provider resolution in `memory_ops.rs`, and 7 commands in `dispatch.rs`.
4. Wire frontend APIs and build the Colab GPU management panel in `TheaterCgStudioModal.tsx` + `TheaterWindow.tsx`.
5. Run Rust tests, `cargo check --workspace`, `npm --prefix E:\Elaina\elaina-rs\Web run build`, Theater Playwright suites, and deploy Debug binary to `Startup/`.

Verification:
- `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-core --lib -- colab_comfy comfyui chatu8 theater`
- `ELAINA_SKIP_WEB_BUILD=1 cargo check --workspace`
- `npm --prefix E:\Elaina\elaina-rs\Web run build`
- `node E:\Elaina\elaina-rs\Web\scripts\check-theater-stage.mjs`
- `node E:\Elaina\elaina-rs\Web\scripts\check-theater-compat-runtime.mjs`
- `node E:\Elaina\elaina-rs\scripts\check-doc-links.mjs`

Real-run plan / Startup sync plan:
- Automated Rust unit tests (config persistence, grab queue ordering, bootstrap script generation, CLI discovery, usage/session parser) + Playwright Theater suite + `powershell -ExecutionPolicy Bypass -File E:\Elaina\elaina-rs\scripts\deploy-debug.ps1 -NoRestart -SkipWeb`.

Rollback/follow-up risks:
- Strictly additive; does not alter existing local ComfyUI or OpenAI/Gemini/Vertex flows. Real Colab GPU allocation timing and Hugging Face download speed on an actual Colab L4 runtime await live user execution (we do not consume user Compute Units during automated tests).

### Result Record (Managed Colab L4+ GPU Grabber & Zero-Tunnel ComfyUI Runtime)
- **Changed**:
  - `crates/core/src/infra/providers/comfyui_image.rs`: added variant-aware `starter_anima_workflow_json(variant_filename)` using exact verified `circlestone-labs/Anima` filenames (`anima-aesthetic-v1.1.safetensors` default, `anima-preview3-base.safetensors`, `anima-base-v1.0.safetensors`, `anima-turbo-v1.2b.safetensors` with Turbo `steps: 10 / cfg: 1.0` vs standard `steps: 28 / cfg: 4.5` + `qwen_3_06b_base.safetensors` + `qwen_image_vae.safetensors`).
  - `crates/core/src/runtime/theater/{colab_comfy.rs,mod.rs,memory_ops.rs,dispatch.rs}`: implemented `ColabComfyManager` with portable `PATH` CLI discovery (`colab`, `colab2`, custom commands) and OpenSSH `ProxyCommand="<cli> ssh --proxy-mode --force -s <session>"` local port forwarding (`127.0.0.1:<local_port> -> 127.0.0.1:8188`), L4-first cross-account GPU rotation (`L4 -> G4 -> A100 -> H100`, never silently falling back to `T4` or local GPU), live attempt ledger & cancel token, `<cli> usage` / `<cli> sessions` inspector, attach-to-existing-session & remote VM stop, idempotent remote ComfyUI + Anima bootstrap with optional Drive cache & HF token, idle auto-stop watchdog (default 30 min) + `Drop` teardown, virtual provider `"__colab_comfy__"` routing across single-CG, inline multi-CG, auto-CG, auto-backdrop, and probe endpoints, plus 7 protocol commands (`theater_colab_*`) and 4 unit tests.
  - `Web/src/Service/{commandBus.ts,theaterApi.ts}`, `Web/src/UI/Theater/{TheaterWindow.tsx,hooks/useTheaterEventStream.ts,overlays/TheaterColabGpuPanel.tsx,overlays/TheaterCgStudioModal.tsx}`: added `TheaterColabGpuPanel` inside `TheaterCgStudioModal` with live status strip & idle countdown, GPU priority reorder/toggle queue, per-attempt timeout / max rounds / retry interval / continuous retry controls, multi-account CLI pool with 1-click usage & session inspector (`挂载` / `停机`), Anima weight selector, Drive cache & HF token inputs, live grab-attempt table & terminal log tail, `colab_comfy_status` event streaming, and 1-click switching to the virtual `☁ Colab 云端托管（L4+ 自动抢卡）` drawing provider.
- **Verified**: `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-core --lib -- colab_comfy comfyui chatu8 theater` (`64 passed; 0 failed`), `cargo check --workspace` (PASSED, 0 warnings in `colab_comfy.rs`), `npm --prefix E:\Elaina\elaina-rs\Web run build` (`tsc` + all 13 boundary/gate checks + `vite build`, PASSED), `check-theater-stage.mjs` (PASSED), `check-theater-compat-runtime.mjs` (PASSED, Scenarios A–M).
- **Real-run result**: automated unit tests (queue ordering, session parser, bootstrap script, config persistence) + Playwright Theater suite against built `Web/dist`; live Colab L4+ GPU allocation, remote ComfyUI + `circlestone-labs/Anima` bootstrap, SSH tunnel port forward, and real image generation await user execution so Compute Units are not spent during automated checks.
- **Startup sync result**: deployed (`deploy-debug.ps1 -NoRestart -SkipWeb`, `Startup/elaina-tauri-debug.exe` `61.3 MB`, SHA-256 `10905FE6A7345E5274FC6F0E9DFF4866FA4FC21688F140D815A799AE29AEA1B1` verified).
- **Problems encountered**: fixed one `route_override` borrow-before-move ordering issue in `memory_ops.rs` (`render_inline_illustration`) and one unused `Value` import in `colab_comfy.rs`; all resolved cleanly.
- **Remaining risks/follow-up**: live Colab SSH/bootstrap behavior depends on the user's `colab`/`colab2` CLI login state and Google Colab compute quota; if Hugging Face download speed or Drive mount behavior needs tweaks on a specific Colab VM image, users can inspect the live log tail inside the panel or adjust Drive cache / HF token settings.
- **Commit**: not committed — `git` remains blocked by `dubious ownership` (`E:/Elaina` not yet in `C:/Users/20476/.gitconfig`).

---

## Newly Imported Presets Compatibility & Configuration Wave (`Hemini-1.1.5`, `Starlight-1.1`, `TRANS-AM-1.4.1.2`, `Ny-Gemini-1.4.6`)

Scope:
1. **Shared Page Stylesheet Propagation (`tavernCompatPipeline.ts`, `TheaterLightShadowWidget.tsx`, `TavernCompatRenderer.tsx`)**:
   - Support presets (such as `Hemini-1.1.5`) that inject a shared `<div hidden><style>...</style></div>` stylesheet at `^` to style separate HTML widgets on the same turn (`.hm-clock`, `.hm-slate`, `.hm-vo`, `.hm-vo-veil`, `.hm-log`, `.hm-options`, `.hm-past`).
   - Extract pure-stylesheet regex matches into `TavernCompatPreparedPage.sharedStyles` instead of creating an empty ghost widget, inject sanitized `sharedStyles` into every `TheaterLightShadowWidget` on the turn, and avoid asymmetrically stripping pure-stylesheet rules under `effectiveHidePresetHtmlSkins`.
2. **Safe Native Interactive Shims inside Shadow DOM (`TheaterLightShadowWidget.tsx`, `TavernCompatRenderer.tsx`)**:
   - Wire click + keyboard (`Enter`/`Space`) spoiler-reveal toggling for TRANS-AM masked inner thoughts (`[data-ta-inline-inner="1"]`).
   - Wire clickable option selection for Hemini guided action panels (`[data-hemini-options="1"] option`) forwarding selected option text to `onSetInput`.
3. **Native Sparks Extraction (`theaterRichText.ts`)**:
   - Extend `extractTheaterNativeSparks` to parse TRANS-AM `<ta_choices>` / `<tw_choices>` (`<ta_plot>`, `<ta_bond>`, `<ta_fun>`, `<ta_explore>`) and Ny-Gemini `<small>` blocks containing `1️⃣..4️⃣` choices.
4. **Preset Import & Hygiene Configuration (`Data/Theater/presets/`)**:
   - Import newly added `Hemini-1.1.5.json` and `starlight-preset-v1.1.json` into `Data/Theater/presets/` matching `import_sillytavern_preset_json` schema; keep SillyTavern host-DOM control-panel scripts (`Hemini 设置面板` 938 KB, `TRANS-AM 控制台/通信内核` 1.8 MB) disabled by default so native Elaina rendering & turn preparation remain fast without hidden iframe overhead.

Affected surfaces:
- `elaina-rs/Web/src/UI/Theater/renderers/{tavernCompatPipeline.ts,TheaterLightShadowWidget.tsx,TavernCompatRenderer.tsx}`
- `elaina-rs/Web/src/UI/Theater/theaterRichText.ts`
- `elaina-rs/Web/scripts/check-theater-stage.mjs`
- `Data/Theater/presets/` (runtime user preset files)

Path/OS compatibility check:
- Pure frontend TypeScript; no OS-specific logic or hard-coded user paths in production code.

Verification:
- `npm --prefix E:\Elaina\elaina-rs\Web run build`
- `node E:\Elaina\elaina-rs\Web\scripts\check-theater-stage.mjs`
- `node E:\Elaina\elaina-rs\Web\scripts\check-theater-compat-runtime.mjs`
- `powershell -ExecutionPolicy Bypass -File E:\Elaina\elaina-rs\scripts\deploy-debug.ps1 -NoRestart -SkipWeb`

Rollback/follow-up risks:
- Strictly additive to Shadow DOM rendering and sparks parsing; existing presets (`Meowssiah`, built-in presets) remain unaffected. `Ny-Gemini-1.4.6_SogonSigon` ships with `temperature: 2.0` tuned for Gemini; users running it on non-Gemini providers should override temperature via Model Profile or 调优台.

### Result Record (Newly Imported Presets Compatibility & Configuration Wave)
- **Changed**:
  - `Web/src/UI/Theater/renderers/tavernCompatPipeline.ts`: added `isPureStylesheetFragment` and `sharedStyles` hoisting on `TavernCompatPreparedPage` so shared-stylesheet presets like `Hemini-1.1.5` (`<div hidden><style>.hm-clock, .hm-vo, .hm-options { ... }</style></div>`) apply CSS across every isolated Shadow DOM widget on the same turn without creating an empty ghost widget; prevented `scriptProducesHtmlSkinWidget` from stripping pure shared-stylesheet helpers; fixed display regex capture substitution (`formatDisplayRegexCallbackArgs`) to format directly from `String.prototype.replace` callback args instead of re-running `singleRe` on isolated `fullMatch`, preserving lookahead (`(?=...)`) and lookbehind (`(?<!...)`) assertions for Hemini, TRANS-AM, Starlight, and Ny-Gemini.
  - `Web/src/UI/Theater/renderers/{TheaterLightShadowWidget.tsx,TavernCompatRenderer.tsx}`: injected sanitized `sharedStyles` into Shadow Roots and wired safe native interactive handlers for TRANS-AM masked inline inner thoughts (`[data-ta-inline-inner="1"]` click/Enter/Space toggle) and Hemini guided action panels (`[data-hemini-options="1"] option` -> `onSetInput`).
  - `Web/src/UI/Theater/theaterRichText.ts`: extended `extractTheaterNativeSparks` to parse TRANS-AM `<ta_choices>` / `<tw_choices>` (`<ta_plot>/<ta_bond>/<ta_fun>/<ta_explore>`) and Ny-Gemini `<small> 1️⃣..4️⃣</small>` choice blocks.
  - `Web/src/Sandbox/tavernBridge.ts`: exposed `window.STscript` / `window.stscript` aliases for `triggerSlash` so Ny-Gemini's interactive XiaoBaiX HTML frontends (`await STscript('/sendas ...'); await STscript('/trigger')`) execute cleanly through Elaina's existing `slash_engine.rs`.
  - `Web/scripts/check-theater-stage.mjs`: added regression assertions for Hemini shared-stylesheet hoisting (including zero-width lookahead `/^(?=[\s\S]*?<clock)/i`), TRANS-AM `<ta_choices>`, and Ny-Gemini `<small> 1️⃣..4️⃣` sparks extraction.
  - `Data/Theater/presets/`: imported `Hemini-1.1.5` (`preset_ac555b8cb1.json`, 45 prompts / 21 enabled, 18 regexes / 16 enabled, `Hemini 设置面板` archived with `enabled: false` for fast native execution) and `starlight-preset-v1.1` (`preset_e10d73e412.json`, 12 prompts / 12 enabled, 31 regexes / 31 enabled).
- **Verified**: `cargo test -p elaina-core --lib -- preset_importer regex_engine` (`12 passed; 0 failed`), `npm --prefix E:\Elaina\elaina-rs\Web run build` (`tsc` + 13 boundary/gate checks + `vite build`, PASSED), `check-theater-stage.mjs` (PASSED), `check-theater-compat-runtime.mjs` (PASSED, Scenarios A–M).
- **Real-run result**: automated frontend/Playwright + Rust unit suites verified; live multi-turn generation styling under `Hemini-1.1.5`, `starlight-preset-v1.1`, `Ny-Gemini-1.4.6_SogonSigon`, and `TRANS-AM-v1.4.1.2` awaits user verification in Debug.
- **Startup sync result**: deployed (`deploy-debug.ps1 -NoRestart -SkipWeb`, `Startup/elaina-tauri-debug.exe` `61.3 MB`, SHA-256 `8DA171775DA07785023DF76FCD91A302EF3230B87088A63C8A57663D7B6A74DA` verified).
- **Problems encountered**: initial Hemini regression test exposed a real display-regex lookahead bug (`applyDisplayRegexReplacement` re-running `singleRe` on isolated `fullMatch` dropped surrounding lookahead context for zero-width `^(?=...)` rules); resolved cleanly via `formatDisplayRegexCallbackArgs`.
- **Remaining risks/follow-up**: `Ny-Gemini-1.4.6_SogonSigon` defaults to `temperature: 2.0` (designed for Gemini); non-Gemini models should override temperature in Model Profile or 调优台. `Hemini 设置面板` (938 KB) and `TRANS-AM` host-DOM panels stay disabled by default because Elaina manages prompt/regex toggles natively in 调优台 / 藏书阁 without injecting scripts into host DOM.
- **Commit**: not committed — `git` remains blocked by `dubious ownership` (`E:/Elaina` not yet in `C:/Users/20476/.gitconfig`).

---

## Remaining Presets & Worldbooks Setup + Deep Bug-Hunt Hardening Wave

Scope:
1. **Import remaining SillyTavern presets & worldbooks into `Data/Theater/`**:
   - Import `Prime-1.18.json` (`命定之诗`) and `v1.0.0.json` (`命定·织梦`) into `Data/Theater/presets/` (keeping their lightweight 14.8 KB `消息后处理` script enabled for `<|命定_*|>` marker cleanup while archiving heavy host-DOM `思维链美化` & external CDN `预设助手` with `enabled: false`).
   - Import all 6 SillyTavern worldbooks (`c5d42ff65cf78f7a.json`, `洛丽塔细高跟.json`, `BetterSex_V1.2.json`, `cloth_lorebook520-522.json`, `female_m_lorebook590-592.json`, `NSFW_v3-GVU.json`) into `Data/Theater/worldbooks/` with `enabledGlobally: false` (ready to mount per-session in 藏书阁 without polluting unrelated chats).
2. **Fix SillyTavern Macro 2.0 block macros (`cbs_macros.rs`) required by `Prime-1.18` & `v1.0.0`**:
   - Support `{{#setvar key}}...{{/setvar}}` (and `setglobalvar` / `addvar` / `addglobalvar`), nested `{{#if cond}}...{{else}}...{{/if}}` with branch short-circuiting, `{{charIfNotGroup}}`, and `{{destined_prompt_noise}}` / `{{general_prompt_noise}}`.
3. **Fix 4 real bugs discovered in `colab_comfy.rs`**:
   - Encode remote bootstrap script as a zero-metacharacter, zero-space Base64 Python one-liner (`exec(__import__('base64').b64decode('...'))`) so `cmd /C colab2.cmd ssh -- ...` on Windows never truncates/corrupts newlines, `|`, `&`, `>`, or `%`.
   - Fix Windows OpenSSH `ProxyCommand` for `.cmd`/`.bat` CLI wrappers (`colab2.cmd`) by wrapping with `cmd.exe /c "<native_path>"` instead of passing a forward-slash `.cmd` path directly to `CreateProcess`.
   - Fix `stop_instance` so stopping a separate remote session (`explicit_session`) does not trip `cancel_flag` and cancel an unrelated active grab.
   - Pipe SSH tunnel stderr and check `tunnel_child.try_wait()` during the 90s probe loop so immediate SSH failures surface real stderr errors fast instead of hanging 90s.
4. **Extend native sparks (`theaterRichText.ts`)**:
   - Add `<action_options>` alongside `<options>` / `<ta_choices>` for `Prime-1.18` / `v1.0.0`.

Affected surfaces:
- `elaina-rs/crates/core/src/service/performance/cbs_macros.rs`
- `elaina-rs/crates/core/src/runtime/theater/colab_comfy.rs`
- `elaina-rs/Web/src/UI/Theater/theaterRichText.ts`
- `elaina-rs/Web/scripts/check-theater-stage.mjs`
- `Data/Theater/presets/` & `Data/Theater/worldbooks/`

Path/OS compatibility check:
- Windows `.cmd`/`.bat` `ProxyCommand` wrapping lives strictly behind `#[cfg(windows)]`; POSIX keeps direct quoted executable path. Base64 bootstrap transport is OS-agnostic.

Verification:
- `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-core --lib -- cbs_macros colab_comfy preset_importer theater`
- `ELAINA_SKIP_WEB_BUILD=1 cargo check --workspace`
- `npm --prefix E:\Elaina\elaina-rs\Web run build`
- `node E:\Elaina\elaina-rs\Web\scripts\check-theater-stage.mjs`
- `node E:\Elaina\elaina-rs\Web\scripts\check-theater-compat-runtime.mjs`
- `powershell -ExecutionPolicy Bypass -File E:\Elaina\elaina-rs\scripts\deploy-debug.ps1 -NoRestart -SkipWeb`

Rollback/follow-up risks:
- All fixes are backward-compatible and covered by deterministic unit tests; live `colab2.cmd` SSH tunnel and multi-turn `Prime-1.18` generation await user verification in Debug.

### Result Record (Remaining Presets & Worldbooks Setup + Deep Bug-Hunt Hardening Wave)
- **Changed**:
  - `Data/Theater/presets/`: imported `Prime-1.18` (`preset_b782bfc713.json`, 104 prompts / 49 enabled, 10 regexes, lightweight 14.8 KB `消息后处理` enabled, heavy DOM `思维链美化` & CDN `预设助手` disabled) and `v1.0.0` (`preset_eb08cffe81.json`, 110 prompts / 47 enabled, 10 regexes, same hygiene).
  - `Data/Theater/catalog_meta.json`: atomically imported the 2 new worldbooks (`禁止问句（针对4a）` `wb_f13f102338`, 1 entry; `洛丽塔细高跟` `wb_d649ddcbec`, 60 entries) with `enabledGlobally: false` (total 7 worldbooks now available in 藏书阁).
  - `crates/core/src/service/performance/cbs_macros.rs`: added SillyTavern Macro 2.0 block-macro evaluation (`{{#setvar key}}...{{/setvar}}`, `{{#setglobalvar}}`, `{{#addvar}}`, `{{#addglobalvar}}`, nested `{{#if cond}}...{{else}}...{{/if}}` with untaken-branch short-circuiting), `{{charIfNotGroup}}`, and `{{destined_prompt_noise}}` / `{{general_prompt_noise}}`, plus unit test `supports_block_setvar_nested_if_else_and_prime_extension_macros`.
  - `crates/core/src/runtime/theater/colab_comfy.rs`: fixed 4 Windows/runtime bugs — Base64 zero-metacharacter Python one-liner remote bootstrap (`build_colab_remote_bootstrap_exec_arg`), Windows `.cmd`/`.bat` `cmd.exe /c` wrapping in OpenSSH `ProxyCommand` (`build_ssh_proxy_command`), scoped `cancel_flag` in `stop_instance` so stopping a separate remote session does not cancel an active grab, and piped SSH stderr + `try_wait()` fast-fail inside the tunnel probe loop, plus 2 unit tests.
  - `Web/src/UI/Theater/theaterRichText.ts` & `Web/scripts/check-theater-stage.mjs`: added `<action_options>` native sparks extraction and regression assertion.
- **Verified**: `cargo test -p elaina-core --lib -- cbs_macros colab_comfy preset_importer theater` (`75 passed; 0 failed`), `cargo check --workspace` (PASSED), `npm --prefix E:\Elaina\elaina-rs\Web run build` (`tsc` + 13 gates + `vite build`, PASSED), `check-theater-stage.mjs` (PASSED), `check-theater-compat-runtime.mjs` (PASSED, Scenarios A–M).
- **Real-run result**: automated Rust & Playwright regression suites verified; live `colab2.cmd` SSH tunnel and multi-turn `Prime-1.18` / `v1.0.0` dialogue await user testing in Debug.
- **Startup sync result**: deployed (`deploy-debug.ps1 -NoRestart -SkipWeb`, `Startup/elaina-tauri-debug.exe` `61.3 MB`, SHA-256 `5C6FFABE4257C953FFDDB4D2765DDA4F3DC4E2F5BA21A4B40B9208F0AE9B3702` verified).
- **Problems encountered**: None.
- **Remaining risks/follow-up**: `Prime-1.18` & `v1.0.0` `消息后处理` (`14.8 KB`) runs inside `TheaterSessionScriptHost` to strip `<|命定_*|>` markers; if a user disables `tavern_compat` (switches to `书卷视图`), session scripts do not run.
- **Commit**: not committed — `git` remains blocked by `dubious ownership` (`E:/Elaina` not yet in `C:/Users/20476/.gitconfig`).

---

## Architecture Review Remediation Wave (Wave 1 + Wave 2: Security, Correctness, Performance, Preset/Worldbook Parity & UI/Media Closure)

Scope (verified findings from the 5-agent full architecture review):
1. **Security & Data Integrity (Wave 1)**:
   - Colab `hfToken` secret isolation (write-only secret store outside `colab_comfy_config.json`, `hasHfToken` status flag, `clear_hf_token` action, remote `curl -K -` stdin auth), strict `^[a-zA-Z0-9._-]{1,64}$` whitelist for `session_name` & `anima_variant`, Tauri `ExitRequested` synchronous stop wait (6–8s cap), watchdog `tunnel_child` liveness detection & `drivemount` error logging.
   - `chatu8_preset.rs` `extract_tag_inner` `to_ascii_lowercase()` fix against Unicode byte-index panic.
   - Card Workshop JPG/WebP -> PNG transcoding before `encode_chara_card_png`, explicit error on corrupted `regex.json` in `import_card_workspace_dir`, and ComfyUI/Colab cover generation support.
   - Bookshelf batch delete 2-step confirmation (`TheaterCatalogDrawer.tsx`).
   - Branch & memory consistency: fix `delete_node_with_mode` `grand` chronicle leakage & `branch_persona_dossiers` pruning, call `rebuild_active_turns()` in `rewind_to_turn`, store `memory_tables: None` on unchanged turns and replay Sidecar delta ops under lock with `save_single_session` & visible error logging.
2. **Preset & Worldbook Core Parity (Wave 1 + Wave 2)**:
   - Macro 2.0 block macros without `#` (`{{if}}` / `{{setvar}}`) and explicit `handled: bool` in `cbs_macros.rs`.
   - Decouple preset-level `TheaterSessionScriptHost` from `tavern_compat`, provide isolated virtual `window.parent` in `host.ts`, and implement `getLoadedPresetName()` / `getTavernVersion()` in `tavernBridge.ts`.
   - Complete all 12 missing ST fields in `theater_bridge.rs` lorebook CRUD, fix `set_entries` fallback routing, and unify cross-book worldbook retrieval in `helpers.rs` into a single pass before advancing `sticky`/`cooldown`.
   - Full-protocol `reasoning_effort` + `stop` import & mapping (`preset_importer.rs`, `protocol.rs`) with Anthropic `temperature`+`top_p` and `o*/gpt-5` guardrails; wire `RegexPlacement::Reasoning` & avoid `PromptOnly` double-run; align `ejsRuntime.ts` with Rust `ejs_template.rs` and CBS-before-EJS ordering; honor SPreset `forced_post_processing`; default new worldbooks to `use_semantic: false` and align semantic threshold & `test_worldbook`.
3. **Performance & Streaming Decoupling (Wave 2)**:
   - Entity-level dirty tracking in `mod.rs` replacing full-catalog `hash_json_streaming` & `guard.clone()`, routing single-session writes to `save_single_session`, and omitting derived `turns` & `last_prompt_trace` on disk.
   - Incremental `prose_delta` chunks (`incremental: true`, `deltaText`, `thinkingDelta`) + `useSyncExternalStore` leaf streaming store decoupling `TheaterWindow.tsx` (preventing 31 FPS full-tree re-renders and per-frame TTS interruption); remove duplicate `theater-persona-analyzer-updated` listener; unlock History RAG for external presets; lazy `continue` fallback assembly; `OnceLock` regexes in `persona_analyzer.rs` & token count caching / `spawn_blocking` in `prompt_assembler.rs`.
4. **UI Conflicts, Rendering & Media/Updater/Reader Closure (Wave 1 + Wave 2)**:
   - Remove `overflow-hidden` on collapsed `TheaterQuillComposer` bottom bar; fix `grimoire+nocturne` input/button contrast & dark-mode Portal styling; fix iframe right-click sticking open & Shadow DOM `composedPath()` context menu passthrough.
   - Propagate `sharedStyles` into `TheaterCanvasStreamView` & `TheaterHtmlWidget`; fix unfenced `<style>` prose swallowing; unify `TheaterHtmlWidget` callbacks across all mount points; unified Overlay Z-Index + single `Esc` stack + click-outside; hide misleading save bar on `NotesDrawer` analyzer tab; remove dead `enableCardHtmlWidgets`/`showLeftStatusPanel` controls; stabilize streaming->finalized transition & `host.ts` reflow.
   - ComfyUI 400 `node_errors` parsing, `%reference_image%` guard & `/history` transient retry; `TheaterInlineIllustrationCard` `.*?` wildcard anchor + advancing cursor & dynamic aspect mapping; `asset_updater.rs` DNS Pinning + `no_proxy()`, Bundle linked-ID persistence & child rollback UI; include `turn.inlineIllustrations` in `cardGallery.ts`; `useTheaterReader` single-segment fallback, cache invalidation & GPU preview lock.

Affected surfaces:
- Rust Core & Tauri: `crates/core/src/runtime/theater/{mod,models,turn_engine,helpers,colab_comfy,memory_ops,workshop_ops,dispatch}.rs`, `runtime/theater_bridge.rs`, `service/performance/{cbs_macros,preset_importer,prompt_assembler,lorebook,persona_analyzer,ejs_template,chatu8_preset,card_workshop,asset_updater,scene_visual}.rs`, `infra/providers/{comfyui_image,image_generation,openai_compat_client.rs,openai_compat_client/protocol.rs}`, `crates/tauri/src/lib.rs`
- Frontend: `Web/src/Service/{commandBus,theaterApi}.ts`, `Web/src/Sandbox/{host,tavernBridge,ejsRuntime}.ts`, `Web/src/UI/Theater/**`

Path/OS compatibility check:
- All Windows-specific process/path logic stays behind `#[cfg(windows)]`; secrets persist under portable `Data/Theater/` with no hard-coded user paths.

Verification:
- `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-core --lib` (full theater / performance / provider suites)
- `ELAINA_SKIP_WEB_BUILD=1 cargo check --workspace`
- `npm --prefix E:\Elaina\elaina-rs\Web run build`
- `node E:\Elaina\elaina-rs\Web\scripts\check-theater-stage.mjs`
- `node E:\Elaina\elaina-rs\Web\scripts\check-theater-compat-runtime.mjs`
- `node E:\Elaina\elaina-rs\scripts\check-doc-links.mjs`
- `powershell -ExecutionPolicy Bypass -File E:\Elaina\elaina-rs\scripts\deploy-debug.ps1 -NoRestart -SkipWeb`

Rollback/follow-up risks:
- Large multi-module hardening wave verified by full Rust unit tests, 13 frontend gates, and Playwright Scenarios A–M; live Colab L4 grab/exit-stop and real multi-turn Prime-1.18/Hemini sessions await user testing in Debug.

### Result Record (Architecture Review Remediation Wave — Wave 1 + Wave 2)
- **Changed**:
  - **Rust Core, Context, Presets & Worldbooks**: `crates/core/src/runtime/theater/{mod,models,turn_engine,helpers,persona_analyzer}.rs`, `runtime/theater_bridge.rs`, `domain/stage/codex.rs`, `service/performance/{cbs_macros,preset_importer,prompt_assembler,lorebook_retriever}.rs`, `infra/providers/{openai_compat_client.rs,openai_compat_client/protocol.rs,openai_compat_client/protocol/tests.rs}` — entity-level dirty tracking & `TheaterSessionDiskRef` omitting derived `turns`/`lastPromptTrace` on disk; fixed `delete_node_with_mode` emptied `grand` chronicles & `branch_persona_dossiers` cleanup + `rewind_to_turn` `rebuild_active_turns()`; left unchanged turn `memory_tables = None`; incremental `prose_delta` (`incremental: true`, `deltaText`/`thinkingDelta`); Macro 2.0 bare `{{if}}`/`{{setvar}}` block macros & explicit `handled_block_var: bool`; completed 12 missing ST lorebook bridge fields + unmatched-name guard + unified single-pass cross-book worldbook matching; unlocked History RAG for external presets + lazy `continue` fallback + `OnceLock` regexes + `DraftMessage` token caching + `spawn_blocking` prompt assembly; imported `reasoning_effort`/`stop` with full-protocol mapping and Anthropic/`o*`/`gpt-5` guardrails; wired `RegexPlacement::Reasoning`, skipped `PromptOnly` double-run, CBS-before-EJS ordering, `0.80` semantic threshold alignment & SPreset `forced_post_processing`.
  - **Rust Colab, ComfyUI, Sidecar, Workshop, Updater & Tauri Exit**: `crates/core/Cargo.toml` (`image` 0.25 `png`/`jpeg`/`webp`), `crates/core/src/runtime/theater/{colab_comfy,memory_ops,workshop_ops,dispatch}.rs`, `runtime/theater_updater.rs`, `service/performance/{chatu8_preset,card_workshop,asset_updater}.rs`, `infra/providers/comfyui_image.rs`, `crates/tauri/src/lib.rs` — isolated `hf_token` in `.colab_hf_secret` with redacted `hasHfToken`/`clear_hf_token` API & remote `curl -K -` stdin auth; strict `^[a-zA-Z0-9._-]{1,64}$` whitelist for `session_name`/`anima_variant` + command validation; Tauri `ExitRequested`/`Exit` bounded 7s synchronous Colab stop; watchdog `tunnel_child` liveness check + auto-reconnect + `drivemount` error logging; `chatu8_preset.rs:536` `to_ascii_lowercase()` panic fix; JPG/WebP -> PNG cover transcoding + ComfyUI/Colab cover gen + explicit error on corrupted `regex.json`; Sidecar `save_single_session` + locked delta replay & propagation + error event; `asset_updater` per-hop DNS Pinning + `.no_proxy()` + Bundle linked-ID writeback; ComfyUI HTTP 400 `node_errors` formatting, `%reference_image%` validation, `CLIPTextEncodeFlux` mapping & `/history` transient retry.
  - **Frontend Stage, Streaming, Sandbox, Renderers, Overlays, Gallery & Reader**: `Web/src/Service/{commandBus,theaterApi}.ts`, `Web/src/Sandbox/{host,tavernBridge,ejsRuntime}.ts`, `Web/src/UI/Theater/{TheaterWindow,TheaterManuscriptStage,TheaterQuillComposer,TheaterComposerToolbar,TheaterInteractionOverlays,TheaterSessionScriptHost,TheaterHtmlWidget,TheaterCodexView,TheaterCardWorkshop,TheaterUpdatesPanel,TheaterStageOverlays,TheaterFolio.css,cardGallery.ts,theaterRichText.ts}`, `hooks/{theaterStreamStore.ts,useTheaterEventStream.ts,useTheaterContextMenus.ts,useTheaterGalleryCache.ts,useTheaterReader.ts}`, `renderers/{tavernCompatPipeline.ts,TavernCompatRenderer.tsx,TheaterCanvasStreamView.tsx,TheaterLightShadowWidget.tsx,TheaterInlineIllustrationCard.tsx}`, `overlays/{TheaterCatalogDrawer,TheaterNotesDrawer,TheaterCgStudioModal,TheaterColabGpuPanel,TheaterWideStatusModal}.tsx`, `Web/scripts/check-theater-stage.mjs` — removed collapsed toolbar `overflow-hidden`; fixed `grimoire+nocturne` contrast & dark Portals; fixed iframe right-click dismissal & Shadow DOM `composedPath()` passthrough; decoupled preset `SessionScriptHost` from `tavern_compat`, added virtual `window.parent` & `getLoadedPresetName()`/`getTavernVersion()`; added `theaterStreamStore` leaf store + incremental `prose_delta` consumption + deleted duplicate persona-analyzer listener; propagated `sharedStyles` across Canvas Stream & iframes, fixed unfenced `<style>` prose swallowing, unified `TheaterHtmlWidget` callbacks & Overlay Z-Index/`Esc`/click-outside, removed dead switches; aligned JS `ejsRuntime` with Rust; added wildcard `.*?` paragraph anchor cursor, `inlineIllustrations` in gallery, reader Kokoro fallback/skip + cache invalidation + GPU preview lock; added bookshelf batch-delete 2-step confirmation + auto-hydration, masked Colab HF Token UX, hid misleading `NotesDrawer` analyzer save bar, exposed Bundle child rollbacks, defaulted new Codex worldbooks to `useSemantic: false`, and hid non-ComfyUI negative prompt controls in `TheaterCgStudioModal`.
- **Verified**:
  - `cargo test -p elaina-core --lib -- cbs_macros preset_importer prompt_assembler lorebook colab_comfy comfyui chatu8 card_workshop asset_updater theater`: **143 passed, 0 failed**.
  - `cargo test -p elaina-core --lib -- openai_compat_client`: **29 passed, 0 failed**.
  - `cargo check --workspace` (`ELAINA_SKIP_WEB_BUILD=1`): **PASSED** (0 new warnings).
  - `npm --prefix E:\Elaina\elaina-rs\Web run build`: `tsc` + all 13 boundary/gate checks + `vite build` — **PASSED** (`3.63s`).
  - `check-theater-stage.mjs` & `check-theater-compat-runtime.mjs` (Playwright Scenarios A–M): **PASSED**.
- **Real-run result**: automated Rust unit suites (172 tests across core/media/protocol), frontend static/gate checks, and headless Playwright Scenarios A–M verified; live Colab L4 grab/exit-stop, real ComfyUI rendering, and live multi-turn `Prime-1.18`/`Hemini-1.1.5` dialogues await user verification in Debug.
- **Startup sync result**: deployed (`deploy-debug.ps1 -NoRestart -SkipWeb`, `Startup/elaina-tauri-debug.exe` `63.0 MB`, SHA-256 `92E56A4B638554817B92CE0C50397CA3CC6F8CF7452FF02B28900BEAC2C4C78D` verified).
- **Problems encountered**: updated 1 stale source-regex assertion in `check-theater-stage.mjs` (for the removed duplicate `theater-persona-analyzer-updated` listener) and 1 stale Anthropic dual `temperature`+`top_p` assertion in `protocol/tests.rs` after enforcing the Anthropic sampling guardrail.
- **Remaining risks/follow-up**: Wave 3 architectural items (sinking ~40 drawer draft states out of `TheaterWindow.tsx`, replacing 480 lines of hex-prefix CSS overrides with root semantic tokens, Codex advanced ST lorebook fields & preset `tavernHelperScripts` toggles, and `auto_check` startup subscription checks) remain deferred for a dedicated follow-up wave.
- **Commit**: not committed — `git` remains blocked by `dubious ownership` (`E:/Elaina` not yet in `C:/Users/20476/.gitconfig`).

---

## Theater Visual Consistency & Dynamic Story-State Continuity Upgrade (Visual DNA + MVU/MemoryTable/Prev-Turn + `st-chatu8` `${name}$` & Sidecar Model Routing)

Scope:
1. **Persistent Character Visual DNA & Continuity Model (`models.rs`, `mod.rs`)**:
   - Extend `TheaterDrawingConfig` with `#[serde(default)]` backward-compatible fields: `visual_dna_map: BTreeMap<String, String>` (immutable per-character English appearance anchors), `use_visual_continuity: bool` (default `true`), and `distill_provider`/`distill_model` (optional dedicated cheap/sidecar model for CG prompt distillation, `st-chatu8` planning, and Visual DNA extraction).
   - Persist `cg_prompt: Option<String>` on `TheaterTurn` when Single-CG generation succeeds so subsequent turns can reference the immediately preceding scene's outfit/weather/setting without copying camera composition.
2. **Unified Visual Continuity Context Pack (`memory_ops.rs`)**:
   - Build `build_visual_continuity_context(...)` combining:
     - **Static Layer**: matched `visual_dna_map` entries, full appearance-rich `card.description`/`card.personality` (removing the 420-char truncation cap when uncached), and prose-matched embedded `card.lorebook` + active `worldbooks` appearance entries.
     - **Dynamic Layer**: latest MVU `stat_data` (prioritizing outfit/clothing/location/time/state/mood keys), active-branch 6-sheet `memory_tables` rows, and previous stage turn's `cg_prompt` (or latest inline illustration prompt).
     - **Priority Directive**: immutable physical traits follow Visual DNA; clothing, damage/wetness, pose, expression, and environment strictly follow the current turn prose + latest `stat_data`/Memory Tables (never reverting to default outfits).
   - Inject into both Single-CG distillation (`resolve_visual_prompt_for_turn_with_overrides`) and `st-chatu8` multi-image planning (`plan_inline_illustrations_for_turn`), routing both through `resolve_distill_client_and_model` (`drawing.distill_*` -> `compaction.summary_*` -> session/primary LLM).
3. **`st-chatu8` `${CharacterName}$` DNA Substitution & 1-Click Visual DNA Extractor (`chatu8_preset.rs`, `memory_ops.rs`, `dispatch.rs`)**:
   - Resolve `${CharacterName}$` and V89 JSON-style `${"name":"CharacterName",...}$` placeholders against `visual_dna_map` before stripping unresolved `${...}$` tokens, and fill `{{角色启用列表}}` + inject the Visual Continuity Context Pack right before the story prose message.
   - Add `theater_extract_visual_dna` (`extract_visual_dna_for_session`) to extract immutable per-character English Visual DNA JSON from the card, worldbooks, and recent prose and merge into `session.drawing.visual_dna_map`.
4. **Frontend Visual DNA & Distillation Model Controls (`commandBus.ts`, `theaterApi.ts`, `TheaterWindow.tsx`, `TheaterStageOverlays.tsx`, `TheaterCgStudioModal.tsx`)**:
   - Add a collapsible Visual Continuity & Visual DNA panel inside `TheaterCgStudioModal` with continuity toggle, 1-click `✦ AI 自动提取角色外观 DNA`, editable character DNA rows, and optional distillation/planning LLM selector.

Affected surfaces:
- `elaina-rs/crates/core/src/runtime/theater/{models,mod,memory_ops,dispatch}.rs`
- `elaina-rs/crates/core/src/service/performance/chatu8_preset.rs`
- `elaina-rs/Web/src/Service/{commandBus,theaterApi}.ts`
- `elaina-rs/Web/src/UI/Theater/{TheaterWindow,TheaterStageOverlays,overlays/TheaterCgStudioModal}.tsx`

Path/OS compatibility check:
- Pure cross-platform Rust/TypeScript data modeling, prompt assembly, and UI; no OS-specific logic or hard-coded user paths.

Verification:
- `ELAINA_SKIP_WEB_BUILD=1 cargo test --manifest-path E:\Elaina\elaina-rs\Cargo.toml -p elaina-core --lib -- chatu8 comfyui theater`
- `ELAINA_SKIP_WEB_BUILD=1 cargo check --manifest-path E:\Elaina\elaina-rs\Cargo.toml --workspace`
- `npm --prefix E:\Elaina\elaina-rs\Web run build`
- `node E:\Elaina\elaina-rs\Web\scripts\check-theater-stage.mjs`
- `node E:\Elaina\elaina-rs\Web\scripts\check-theater-compat-runtime.mjs`
- `node E:\Elaina\elaina-rs\scripts\check-doc-links.mjs`
- `powershell -ExecutionPolicy Bypass -File E:\Elaina\elaina-rs\scripts\deploy-debug.ps1 -NoRestart -SkipWeb`

Rollback/follow-up risks:
- All new schema fields default via `#[serde(default)]` and stay 100% backward-compatible with existing session JSONs and imported `st-chatu8` presets. Live visual consistency quality across multi-turn ComfyUI / Gemini / OpenAI image generation awaits user testing in Debug.

### Result Record (Theater Visual Consistency & Dynamic Story-State Continuity Upgrade)
- **Changed**:
  - `crates/core/src/runtime/theater/{models,mod,turn_engine}.rs`, `runtime/theater_bridge.rs`: added `#[serde(default)]` `cg_prompt: Option<String>` on `TheaterTurn` (persisted on CG generation and preserved across continue turns), plus `visual_dna_map: BTreeMap<String, String>`, `use_visual_continuity: bool` (default `true`), `distill_provider: Option<String>`, and `distill_model: Option<String>` on `TheaterDrawingConfig` with sanitization in `update_session_drawing`.
  - `crates/core/src/runtime/theater/{memory_ops,dispatch}.rs`: implemented `build_visual_continuity_context(...)` combining Layer 1 (persisted `visual_dna_map` + up to 1,600-char card bio + prose-matched embedded/linked worldbook appearance snippets), Layer 2 (current turn MVU `statData` prioritizing clothing/location/weather/state/mood keys + active-branch Memory Tables + immediately preceding stage turn `cg_prompt` / inline illustration prompt), and Layer 3 (explicit immutable-DNA vs dynamic-story-state priority rules). Implemented `resolve_distill_client_and_model` (`drawing.distill_*` -> `compaction.summary_*` -> session -> `reason_primary`) and wired both into Single-CG distillation (`resolve_visual_prompt_for_turn_with_overrides`) and `st-chatu8` planning (`plan_inline_illustrations_for_turn`). Added 1-click `theater_extract_visual_dna` (`extract_visual_dna_for_session`) and 2 unit tests (`visual_continuity_context_merges_dna_worldbook_stat_tables_and_prev_prompt`, `resolve_distill_client_prefers_drawing_distill_then_summary_then_primary`).
  - `crates/core/src/service/performance/chatu8_preset.rs`: added `compile_chatu8_messages_with_context` (injecting the Visual Continuity Context Pack before the story prose message and populating `{{角色启用列表}}` from `visual_dna_map`) and `parse_chatu8_images_output_with_dna` (resolving both `${CharacterName}$` and V89 JSON `${"name":"...",...}$` tokens against `visual_dna_map` before stripping unknown tokens), plus unit test `substitutes_character_visual_dna_tokens_and_injects_continuity_context`.
  - `Web/src/Service/{commandBus,theaterApi}.ts`, `Web/src/UI/Theater/{TheaterWindow,TheaterStageOverlays,overlays/TheaterCgStudioModal}.tsx`: added `extractVisualDna` API, continuity toggle, collapsible Character Visual DNA editor (`✦ AI 自动提取角色外观 DNA`, add/edit/delete rows), and optional distillation/planning LLM selector inside `TheaterCgStudioModal`.
- **Verified**:
  - `ELAINA_SKIP_WEB_BUILD=1 cargo test --manifest-path E:\Elaina\elaina-rs\Cargo.toml -p elaina-core --lib -- chatu8 comfyui theater`: **83 passed; 0 failed**.
  - `ELAINA_SKIP_WEB_BUILD=1 cargo check --manifest-path E:\Elaina\elaina-rs\Cargo.toml --workspace`: **PASSED** (0 new warnings).
  - `npm --prefix E:\Elaina\elaina-rs\Web run build`: `tsc` + all 13 gates + `vite build` (`2.96s`) — **PASSED**.
  - `check-theater-stage.mjs` & `check-theater-compat-runtime.mjs` (Playwright Scenarios A–M): **PASSED**.
- **Real-run result**: automated Rust unit tests (83 tests covering Visual DNA extraction parsing, multi-layer continuity context assembly, `st-chatu8` `${name}$` / V89 JSON substitution, and sidecar model fallback routing) + frontend static/gate checks + Playwright Scenarios A–M verified; live multi-turn image generation consistency across ComfyUI / Gemini / OpenAI awaits user trial in Debug.
- **Startup sync result**: deployed (`deploy-debug.ps1 -NoRestart -SkipWeb`, `Startup/elaina-tauri-debug.exe` `63.1 MB`, SHA-256 `D5D40D9D68849BC52CFB65835E82885658CAA691CDBC6625718E9FD0A2CEA9EB` verified).
- **Problems encountered**: fixed one borrow-lifetime return type in `resolve_turn_stat_data` (`Option<Value>` instead of `Option<&Value>`) and unit-test struct literal fields (`CharacterVisualKind`, `LorebookEntry`, `ProviderConfig`) during first compile.
- **Remaining risks/follow-up**: live multi-turn visual consistency quality depends on the chosen distillation LLM following the priority rules and the image model honoring the English DNA tags; users can inspect or fine-tune each character's Visual DNA tags inside `本幕插画工坊`.
- **Commit**: not committed — `git` remains blocked by `dubious ownership` (`E:/Elaina` not yet in `C:/Users/20476/.gitconfig`).

---

## Fix Proxy Empty-Response HTML Leakage & Reasoning-Model `max_tokens` Starvation Across Theater Sidecars

Scope:
1. **Prevent reasoning-model `MAX_TOKENS` empty replies (`memory_ops.rs`, `persona_analyzer.rs`)**:
   - Raise sidecar `max_tokens` ceilings (`resolve_visual_prompt_for_turn_with_overrides` `460 -> 2048`, `extract_visual_dna_for_session` `1024 -> 2048`, `generate_sparks` `480 -> 1536`, `summarize_session`/`archive_batch` `1024 -> 2048`, `consolidate_chronicles` `1280 -> 2560`, memory-table sidecar `1024 -> 2048`) so thinking models like `gemini-4-hydrogen` / `gemini-2.5-*` do not exhaust their entire token budget inside internal thoughts and return empty content.
2. **Global Theater Sidecar Relay HTML/Empty-Banner Guard (`memory_ops.rs`, `persona_analyzer.rs`)**:
   - Guard CG prompt distillation, Visual DNA extraction, `st-chatu8` multi-image planning, session summaries, chronicle archiving/consolidation, memory-table updates, sparks, and impersonation with `detect_proxy_empty_or_html_error` so third-party relay HTML banners (e.g. `<!-- 响应内容为空,本条免费——小忆API交流群... --><div><style>...`) are never saved or stamped as `AI 已提炼`.
   - When CG distillation hits a proxy empty/HTML banner, fall back cleanly to the local deterministic prompt (`usedLlm: false`) and return `warning` to the frontend.
3. **CG Studio Fallback Warning Banner (`theaterApi.ts`, `TheaterWindow.tsx`, `TheaterStageOverlays.tsx`, `TheaterCgStudioModal.tsx`)**:
   - Display the distillation fallback warning with a 1-click button to expand the distillation model selector.
4. **Fix Maximized Theater / Settings Window Always-On-Top Lockup (`App.tsx`, `useWindowLayerCoordinator.ts`, `TheaterWindow.tsx`, `crates/tauri/src/{window_manager,lib}.rs`)**:
   - Gate `useWindowShell({ alwaysOnTop })` in `App.tsx` on `!settingsWindowOpen && !theaterWindowOpen` so `runtimeConfig` refreshes never re-apply `WS_EX_TOPMOST` onto an active in-place Theater/Settings modal.
   - Make `useWindowLayerCoordinator` unconditionally demote `setAlwaysOnTop(false)` while `settingsOpen` (`settingsWindowOpen || theaterWindowOpen`) is true.
   - Enforce `main.set_always_on_top(false)` unconditionally on in-place modal presentation (`window_manager.rs`), inside the `in_place_modal_open` guard loop (`crates/tauri/src/lib.rs`), and in `TheaterWindow.tsx`'s `handleToggleMaximizeWindow` so maximized Theater never traps focus above other OS windows.

Affected surfaces:
- `elaina-rs/crates/core/src/runtime/theater/{memory_ops,persona_analyzer}.rs`
- `elaina-rs/crates/tauri/src/{window_manager,lib}.rs`
- `elaina-rs/Web/src/{App.tsx,Service/theaterApi.ts,Service/useWindowLayerCoordinator.ts}`
- `elaina-rs/Web/src/UI/Theater/{TheaterWindow,TheaterStageOverlays,overlays/TheaterCgStudioModal}.tsx`

Verification:
- `ELAINA_SKIP_WEB_BUILD=1 cargo test --manifest-path E:\Elaina\elaina-rs\Cargo.toml -p elaina-core --lib -- chatu8 comfyui theater persona_analyzer`
- `ELAINA_SKIP_WEB_BUILD=1 cargo check --manifest-path E:\Elaina\elaina-rs\Cargo.toml --workspace`
- `npm --prefix E:\Elaina\elaina-rs\Web run build`
- `node E:\Elaina\elaina-rs\Web\scripts\check-theater-stage.mjs`
- `node E:\Elaina\elaina-rs\Web\scripts\check-theater-compat-runtime.mjs`
- `powershell -ExecutionPolicy Bypass -File E:\Elaina\elaina-rs\scripts\deploy-debug.ps1 -NoRestart -SkipWeb`

### Result Record (Proxy Empty-Response HTML Guard, Reasoning Token Budget & Maximized Always-On-Top Fix)
- **Changed**:
  - `crates/core/src/runtime/theater/{memory_ops,persona_analyzer}.rs`: raised sidecar `max_tokens` (`resolve_visual_prompt_for_turn_with_overrides` `460->2048`, `extract_visual_dna_for_session` `1024->2048`, `generate_sparks` `480->1536`, `summarize_session`/`archive_batch` `1024->2048`, `consolidate_chronicles` `1280->2560`), wired `detect_proxy_empty_or_html_error` across all Theater sidecar LLM callers, added `sanitize_distilled_cg_prompt_reply` with deterministic fallback + explicit `warning` string and unit test `cg_prompt_sanitizer_blocks_relay_empty_html_banner_and_falls_back_cleanly`.
  - `Web/src/Service/theaterApi.ts`, `Web/src/UI/Theater/{TheaterWindow,TheaterStageOverlays,overlays/TheaterCgStudioModal}.tsx`: surfaced `cgPromptWarning` amber notice inside `TheaterCgStudioModal` with a 1-click jump to open the distillation model selector.
  - `Web/src/App.tsx`, `Web/src/Service/useWindowLayerCoordinator.ts`, `Web/src/UI/Theater/TheaterWindow.tsx`, `crates/tauri/src/{window_manager,lib}.rs`: gated `useWindowShell({ alwaysOnTop })` on `!settingsWindowOpen && !theaterWindowOpen`, made `useWindowLayerCoordinator` unconditionally call `setAlwaysOnTop(false)` while modals are active, enforced `set_always_on_top(false)` on every in-place modal open/maximize and inside the `in_place_modal_open` guard loop in `crates/tauri/src/lib.rs`.
- **Verified**:
  - `cargo test -p elaina-core --lib -- chatu8 comfyui theater persona_analyzer`: **84 passed; 0 failed**.
  - `cargo test -p elaina-tauri --lib window_manager`: **7 passed; 0 failed**.
  - `cargo check --workspace` (`ELAINA_SKIP_WEB_BUILD=1`): **PASSED** (0 new warnings).
  - `npm --prefix E:\Elaina\elaina-rs\Web run build` (`tsc` + all 13 gates incl. `check-window-shell` + `vite build`): **PASSED**.
  - `check-theater-stage.mjs` & `check-theater-compat-runtime.mjs` (Playwright Scenarios A–M): **PASSED**.
- **Startup sync result**: deployed (`deploy-debug.ps1 -NoRestart -SkipWeb`, `Startup/elaina-tauri-debug.exe` `63.2 MB`, SHA-256 `12B4ADD1BA867D0BFA5CD9C888549BD3343163E1E453368E12B6335FABB1383B` verified).
- **Remaining unverified boundary**: live Windows Alt+Tab / maximize layering behavior and live `[官Ais]gemini-4-hydrogen` CG prompt distillation await user check in Debug.
- **Commit**: not committed — `git` remains blocked by `dubious ownership` (`E:/Elaina` not yet in `C:/Users/20476/.gitconfig`).

---

## Theater Status Bar Fidelity, MVU Drift Prevention, 润色 Enter Save & Top/Bottom Typography Polish

Scope:
1. **Sandbox Status Bar Width Preservation (`Web/sandbox/host.html`)**:
   - Remove `max-width: 100% !important` on `#elaina-sandbox-root > div/section/main/article/form` (which forcibly stretched narrow `max-width: 380px` status bars like `穿越女尊` to full 1200px width) and enable smooth `overflow-x: auto` on `#elaina-sandbox-root` while preserving author `max-width` and clean centering in wide containers.
2. **MVU `<UpdateVariable>` Drift Guard + Stale-Turn Indicator (`helpers.rs`, `TheaterStatusDockWing.tsx`, `TavernCompatRenderer.tsx`)**:
   - In `helpers.rs` (`assemble_turn_prompt`): when an MVU card (`card.lorebook` defines `<UpdateVariable>` rules) has active `statData` and the immediately preceding stage turn omitted `<UpdateVariable>`, inject a concise `@D1` reminder (KV-cache friendly, never altering earlier prefix) so the model resumes updating `<UpdateVariable>` + `<StatusPlaceHolderImpl/>`.
   - In UI (`TheaterStatusDockWing.tsx` & `TavernCompatRenderer.tsx`): when a non-opening stage turn omitted `<UpdateVariable>`, show a quiet badge `本幕未更新（沿用旧值）` so users distinguish LLM omission from UI freeze.
3. **Status Dock Two-Row Header + Draggable Left Resize Handle (`TheaterStatusDockWing.tsx`, `TheaterWindow.tsx`, `TheaterFolio.css`)**:
   - Split the dock header into two compact rows so titles never truncate to `状...`.
   - Add a draggable left resize handle (`300px`–`62%` of stage width, double-click to reset, persisted per card in `localStorage` via `--theater-dock-width`) to accommodate wide RPG/dashboard status bars.
4. **Persona Analyzer Deep-Thinking Budget (`persona_analyzer.rs`)**:
   - Raise `sampling.max_tokens` from `2048` to `4096` for deep-thinking models like `[官Ais]gemini-4-hydrogen`.
5. **In-Place Edit (`润色`) Enter Shortcut (`TheaterManuscriptStage.tsx`)**:
   - Support `Enter` (when not IME composing and without `Shift`) and `Ctrl/Cmd+Enter` to save immediately (`Shift+Enter` inserts newline in the prose textarea; `Esc` cancels), with a subtle shortcut hint beside the save button.
6. **Top & Bottom UI Typography Upgrade Without Increasing Height (`TheaterFolio.css`, `TheaterTopBar.tsx`, `TheaterChapterBar.tsx`, `TheaterQuillComposer.tsx`, `TheaterComposerToolbar.tsx`)**:
   - Switch Theater top bar, chapter bar, and bottom composer/toolbar chrome from harsh system 黑体 (`--font-sans`) to our bundled refined literary font `var(--font-serif)` (`LXGW WenKai` / `Noto Serif SC`), stepping up font sizes (`11px -> 13px`, `12px -> 13.5px`, title `14px -> 16px`, composer textarea `13.5px -> 14.5px`) while tightening vertical padding & line-height so top/bottom bar footprint does not grow.

Affected surfaces:
- `elaina-rs/crates/core/src/runtime/theater/{helpers,persona_analyzer}.rs`
- `elaina-rs/Web/sandbox/host.html`
- `elaina-rs/Web/src/UI/Theater/{TheaterFolio.css,TheaterStatusDockWing.tsx,TheaterManuscriptStage.tsx,TheaterTopBar.tsx,TheaterChapterBar.tsx,TheaterQuillComposer.tsx,TheaterComposerToolbar.tsx,TheaterWindow.tsx,renderers/TavernCompatRenderer.tsx}`

Verification:
- `ELAINA_SKIP_WEB_BUILD=1 cargo test --manifest-path E:\Elaina\elaina-rs\Cargo.toml -p elaina-core --lib -- theater persona_analyzer`
- `ELAINA_SKIP_WEB_BUILD=1 cargo check --manifest-path E:\Elaina\elaina-rs\Cargo.toml --workspace`
- `npm --prefix E:\Elaina\elaina-rs\Web run build`
- `node E:\Elaina\elaina-rs\Web\scripts\check-theater-stage.mjs`
- `node E:\Elaina\elaina-rs\Web\scripts\check-theater-compat-runtime.mjs`
- `powershell -ExecutionPolicy Bypass -File E:\Elaina\elaina-rs\scripts\deploy-debug.ps1 -NoRestart -SkipWeb`

### Result Record (Status Bar Fidelity, MVU Drift Guard, 润色 Enter Save & Top/Bottom Typography Polish)
- **Changed**:
  - `Web/sandbox/host.html`: removed `max-width: 100% !important` on `#elaina-sandbox-root > div/section/main/article/form` and enabled `overflow-x: auto` on `#elaina-sandbox-root`, preserving author `max-width` (e.g. `380px`) without clipping wide cards.
  - `crates/core/src/runtime/theater/{helpers,persona_analyzer}.rs`: added `@D1` MVU `<UpdateVariable>` drift-prevention reminder (`maybe_build_mvu_drift_reminder`) when an MVU card's previous stage turn omitted `<UpdateVariable>`; raised `persona_analyzer.rs` `sampling.max_tokens` from `2048` to `4096`.
  - `Web/src/UI/Theater/{TheaterStatusDockWing,TheaterWindow,renderers/TavernCompatRenderer}.tsx`: redesigned right Status Dock header into 2 compact rows (no more `✦ 状...` truncation), added draggable left resize handle (`300px–62%`, per-card `localStorage` persistence via `--theater-dock-width`, double-click/button reset), and surfaced quiet `本幕未更新·沿用旧值` badges when a non-opening turn omitted `<UpdateVariable>`.
  - `Web/src/UI/Theater/TheaterManuscriptStage.tsx`: added `Enter` (no Shift, IME-safe) and `Ctrl/Cmd+Enter` save + `Esc` cancel shortcuts to the in-place `润色` editor with inline shortcut hint.
  - `Web/src/UI/Theater/{TheaterFolio.css,TheaterTopBar.tsx,TheaterChapterBar.tsx,TheaterQuillComposer.tsx}`: replaced harsh system 黑体 (`--font-sans`) on Theater top/chapter/bottom chrome with bundled `var(--font-serif)` (`LXGW WenKai` / `Noto Serif SC`) and stepped up font sizes (`11px->13px`, `12px->13.5px`, title `14px->16px`, composer `13.5px->14.5px`) while tightening vertical padding & line-height to preserve slim bar heights.
- **Verified**:
  - `cargo test -p elaina-core --lib -- theater persona_analyzer`: **73 passed; 0 failed**; `cargo check --workspace`: **PASSED**.
  - `npm --prefix E:\Elaina\elaina-rs\Web run build` (`tsc` + 13 gates + `vite build` `4.68s`), `check-theater-stage.mjs`, `check-theater-compat-runtime.mjs` (Playwright Scenarios A–M): **ALL PASSED**.
- **Startup sync result**: deployed (`deploy-debug.ps1 -NoRestart -SkipWeb`, `Startup/elaina-tauri-debug.exe` `63.2 MB`, SHA-256 `537D583680C2606EE37C4F57CA1514B4FFD40A92462131A9C59A965238B4535F` verified).
- **Remaining unverified boundary**: live visual inspection of top/bottom `LXGW WenKai` font legibility, draggable dock width on wide status-bar cards, `润色` Enter ergonomics, and live MVU `<UpdateVariable>` recovery on Turn 20+ await user check in Debug.
- **Commit**: not committed — `git` remains blocked by `dubious ownership` (`E:/Elaina` not yet in `C:/Users/20476/.gitconfig`).

---

## Adaptive Top Bar Anti-Overlap & Live Streaming Progress Indicator

Scope:
1. **Strictly Adaptive Top Bar (`TheaterTopBar.tsx`)**:
   - Constrain the left cluster with `flex-1 min-w-0` + flexible model-pill truncation (`min-w-0 shrink`) and keep the right navigation cluster `shrink-0` with progressive responsive compaction (`<=1380px`, `<=1240px`, `<=1120px`) so `SPreset` and `目录` can never overlap at `1280px` default width or any width down to `960px` (while keeping popovers unclipped!).
2. **Live Streaming Character/Stage Progress Indicator (`TheaterQuillComposer.tsx`)**:
   - Subscribe a tiny isolated leaf indicator inside `TheaterQuillComposer` to `theaterStreamStore` so while a long reply streams below the fold, the bottom bar live-updates (`生成中…… · 已收 N 字（Esc 停止）` / `思考推演中…… · 已收 N 字`) at zero parent re-render cost, eliminating false "frozen" impressions.

Affected surfaces:
- `elaina-rs/Web/src/UI/Theater/{TheaterTopBar.tsx,TheaterQuillComposer.tsx}`

Verification:
- `npm --prefix E:\Elaina\elaina-rs\Web run build`
- `node E:\Elaina\elaina-rs\Web\scripts\check-theater-stage.mjs`
- `node E:\Elaina\elaina-rs\Web\scripts\check-theater-compat-runtime.mjs`
- `powershell -ExecutionPolicy Bypass -File E:\Elaina\elaina-rs\scripts\deploy-debug.ps1 -NoRestart -SkipWeb`

### Result Record (Adaptive Top Bar Anti-Overlap & Live Streaming Progress Indicator)
- **Changed**:
  - `Web/src/UI/Theater/TheaterTopBar.tsx`: constrained left cluster with `flex-1 min-w-0` + flexible shrinking model pill (`min-w-0 max-w-[165px] max-[1380px]:max-w-[128px] max-[1120px]:max-w-[92px]`) and right nav cluster `shrink-0` with progressive compaction (`<=1380px` hides `视图 · ` prefix and collapses `·可归档` into an indicator dot; `<=1240px` hides title text; `<=1120px` collapses `调优台`/`SPreset` labels to icon-only pills) so top-bar controls never overlap at `1280px` default width or any width down to `960px`.
  - `Web/src/UI/Theater/TheaterQuillComposer.tsx`: added isolated leaf `TheaterStreamingFooterStatus` subscribed to `theaterStreamStore` displaying live pulsing streaming progress (`生成中 · 已收 N 字` / `推演中 N 字`) and stopping progress (`正在停止……（已收 N 字，等待收尾）`).
- **Verified**: `npm --prefix E:\Elaina\elaina-rs\Web run build` (`tsc` + 13 gates + `vite build` `2.63s`), `check-theater-stage.mjs`, `check-theater-compat-runtime.mjs` (Scenarios A–M): **ALL PASSED**.
- **Startup sync result**: deployed (`deploy-debug.ps1 -NoRestart -SkipWeb`, `Startup/elaina-tauri-debug.exe` `63.2 MB`, SHA-256 `24B7007E9DF11683175E97F38629B366F4D40C8A1A5BFEA075B6B14C1FA0A2A0` verified).
- **Remaining unverified boundary**: live visual check of top-bar spacing across `960px–1920px` widths and live streaming char counter on long replies await user check in Debug.
- **Commit**: not committed — `git` remains blocked by `dubious ownership` (`E:/Elaina` not yet in `C:/Users/20476/.gitconfig`).

---

## Native Zero-Eval `[cg:...]` Script Gallery Parser, Inline Carousel/Dual Renderer & Card Gallery Indexing

Scope:
1. **Zero-Eval Static Script Gallery Extractor (`Web/src/UI/Theater/scriptCgGallery.ts`)**:
   - Safely parse static `GALLERY` (`{ charName: { shortName?, title?, accent?, poses: { poseName: [urls] } } }`), `IMAGE_DB` (`{ role: { act: [urls] } }`), `CHAR_ALIASES`, and `POSE_ALIASES` JS object literals from a card's `tavernHelperScripts` using a strict balanced-brace + JSON-normalizing tokenizer (zero `eval`, zero `Function`, zero host-DOM access).
   - Provide `resolveScriptCgTag(rawTagBody, index)` supporting `[cg:角色_动作#轮播/双图|说明]` (with `_`, `/`, `-` separators, character/pose alias & substring fallback, and layout hint parsing).
   - Store the active card's compiled `ScriptCgGalleryIndex` alongside `cardGallery.ts` (subscribed via `subscribeScriptCgGalleryChanges`) so both Grimoire & TavernCompat renderers resolve `[cg:...]` tags at O(1) cost without prop-drilling regressions.
2. **Native Inline `[cg:...]` Carousel / Dual-Plate Renderer (`theaterRichText.ts`, `TheaterStyledRun.tsx`, `TheaterWindow.tsx`)**:
   - Recognize `[cg:...]` inline tags in `parseTheaterStyledRuns` (`cgTagRaw` on `TheaterTextRun`) when they appear in prose, and render `TheaterScriptCgCard` inside `TheaterStyledRun.tsx`:
     - Supports single image, multi-image interactive carousel (`‹ / ›` + thumbnail/dot counter), and side-by-side dual-image toggle (`轮播 / 双图`), caption (`note`), character/pose badge, click-to-lightbox (passing the full pose list or single image), local offline image-pack override (`resolveLocalGalleryOverride`), `no-referrer`, auto-cache, and retry/copy-URL fallback.
     - If `[cg:...]` does not match any active script gallery entry, falls back gracefully to showing the original text untouched.
3. **Automatic `图库` Indexing (`cardGallery.ts`)**:
   - Include all unique URLs extracted from enabled `tavernHelperScripts` `GALLERY` / `IMAGE_DB` maps in `collectCardGalleryItems` (grouped by `角色 · 动作`) so cards like `修女妈妈xx` (230 CGs) appear immediately in the `图库` modal and support 1-click offline downloading (`一键离线保存`).
4. **Adaptive & Dark-Stage Character Dialogue Highlight + Zero-Eval Card Prose Color Extraction (`themeTokens.ts`, `cardAccentExtractor.ts`, `useTheaterCardAccent.ts`, `theaterTypography.ts`, `theaterRichText.ts`, `TavernCompatRenderer.tsx`, `TheaterCanvasStreamView.tsx`)**:
   - Fix `TavernCompatRenderer` / `TheaterCanvasStreamView` flattening `dialogue` (`“...”` / `「...」`) to near-white `#F3F4F6` on dark/adaptive stages (indistinguishable from `#E5E7EB` narration).
   - Fix `tokenizeMarkdownSegment` in `theaterRichText.ts` so bold-wrapped Markdown dialogue (`**“...”**` / `**「...」**` / `**"..."**`, widely used by SillyTavern cards including `修女妈妈xx`) recurses into inner quote tokenization (`semantic: "dialogue", quote: true, bold: true`) instead of being swallowed as `narration`.
   - Statically extract card-authored SillyTavern prose CSS dialogue (`.mes_text q` / `--SmartThemeQuoteColor`, e.g. `#ff7a9c` in `修女妈妈_正文美化脚本`) and thought/action (`.mes_text em` / `--SmartThemeEmColor`) colors without `eval`.
   - Unify `resolveEffectiveTavernTypography` across `TavernCompatRenderer` and `TheaterCanvasStreamView` with perceptual HSL contrast adaptation so character dialogue always stands out unmistakably on dark (`nocturne` / dark `adaptive`) and light (`vellum` / light `adaptive`) surfaces.

Affected surfaces:
- `elaina-rs/Web/src/Sandbox/themeTokens.ts`
- `elaina-rs/Web/src/UI/Theater/{scriptCgGallery.ts,cardGallery.ts,cardAccentExtractor.ts,theaterRichText.ts,theaterTypography.ts,TheaterStyledRun.tsx}`
- `elaina-rs/Web/src/UI/Theater/hooks/{useTheaterGalleryCache.ts,useTheaterCardAccent.ts}`
- `elaina-rs/Web/src/UI/Theater/renderers/{theaterRenderPrimitives.tsx,TavernCompatRenderer.tsx,TheaterCanvasStreamView.tsx}`
- `elaina-rs/Web/scripts/check-theater-stage.mjs`

Verification:
- `npm --prefix E:\Elaina\elaina-rs\Web run build`
- `node E:\Elaina\elaina-rs\Web\scripts\check-theater-stage.mjs`
- `node E:\Elaina\elaina-rs\Web\scripts\check-theater-compat-runtime.mjs`
- `powershell -ExecutionPolicy Bypass -File E:\Elaina\elaina-rs\scripts\deploy-debug.ps1 -NoRestart -SkipWeb`

### Result Record (Native `[cg:...]` Script Gallery Parser & Adaptive/Dark Character Dialogue Highlight)
- **Changed**:
  - `Web/src/UI/Theater/scriptCgGallery.ts`: added zero-eval balanced-brace + recursive-descent static JS literal parser (`extractScriptCgGalleryFromCard`, `resolveScriptCgTag`, reactive active-card store `setActiveScriptCgGalleryForCard`) extracting `GALLERY` / `IMAGE_DB` / `CHAR_ALIASES` / `POSE_ALIASES` from enabled `tavernHelperScripts` without evaluating card JS.
  - `Web/src/UI/Theater/theaterRichText.ts` & `Web/src/UI/Theater/renderers/theaterRenderPrimitives.tsx`: tokenized `[cg:角色_动作#模式|说明]` into atomic `scriptCgTag` runs, counted atomic `inlineImage`/`scriptCgTag` runs as `1` char in `TheaterInkBleedText` so standalone CG beats render immediately, and updated `tokenizeMarkdownSegment` so `**...**` / `__...__` recurses into inner quote tokenization (fixing bold-wrapped dialogue `**“...”**` / `**「...」**` that previously collapsed to plain `narration`).
  - `Web/src/UI/Theater/TheaterStyledRun.tsx`: added `TheaterScriptCgCard` & `ScriptCgImageSlot` supporting single/carousel/dual-plate switching, dot pagination, caption, `referrerPolicy="no-referrer"`, local image-pack override, auto-cache, lightbox zoom, and retry/copy-URL fallback; also added `referrerPolicy="no-referrer"` to `TheaterInlineImagePlate`.
  - `Web/src/UI/Theater/cardGallery.ts` & `Web/src/UI/Theater/hooks/useTheaterGalleryCache.ts`: indexed all extracted script `GALLERY` URLs under `card_assets` (grouped by `角色 · 动作`) and resolved `[cg:...]` tags in active session turns under `session_unlocked`, syncing `activeCard` into `setActiveScriptCgGalleryForCard` and keying `galleryCacheKey` on `tavernHelperScripts.length`.
  - `Web/src/Sandbox/themeTokens.ts`, `Web/src/UI/Theater/cardAccentExtractor.ts`, `Web/src/UI/Theater/hooks/useTheaterCardAccent.ts`, `Web/src/UI/Theater/theaterTypography.ts`, `Web/src/UI/Theater/renderers/TavernCompatRenderer.tsx`, `Web/src/UI/Theater/renderers/TheaterCanvasStreamView.tsx`: added zero-eval `extractProseColorsFromCardScripts` (extracting `.mes_text q` / `--SmartThemeQuoteColor` and `.mes_text em` / `--SmartThemeEmColor` CSS colors) and unified `resolveEffectiveTavernTypography` with perceptual HSL contrast adaptation (`adaptHexColorForStageSurface`) so character dialogue (`“...”` / `「...」`) always renders with unmistakable chromatic contrast on dark (`nocturne` / dark `adaptive`) and light (`vellum` / light `adaptive`) surfaces instead of falling back to neutral `#F3F4F6` gray.
  - `Web/scripts/check-theater-stage.mjs`: added regression checks #37 (`scriptCgGallery` + `[cg:...]` tokenization + `cardGallery` indexing) and #38 (`extractProseColorsFromCardScripts` + `resolveEffectiveTavernTypography` dark/adaptive dialogue contrast + bold-wrapped `**“...”**` / `**「...」**` dialogue classification).
- **Verified**:
  - Real-card check on `E:\Elaina\Data\Theater\cards\card_xx_607f5e853c.json` (`修女妈妈xx`): extracted 5 characters, 229 unique CG URLs, resolved `46/46` `[cg:...]` tags across all 24 openings (`0` unresolved); extracted `.mes_text q` `#ff7a9c` -> resolved dark-stage dialogue `#f782a0` and action `#eac2d4`.
  - `npm --prefix E:\Elaina\elaina-rs\Web run build` (`tsc` + 13 gates + `vite build` `4.69s`): **PASSED**.
  - `node E:\Elaina\elaina-rs\Web\scripts\check-theater-stage.mjs` (38 checks) + `node E:\Elaina\elaina-rs\Web\scripts\check-theater-compat-runtime.mjs` (Playwright Scenarios A–M): **ALL PASSED**.
- **Startup sync result**: deployed both Debug (`deploy-debug.ps1 -NoRestart -SkipWeb`, `Startup/elaina-tauri-debug.exe` `63.2 MB`, SHA-256 `F9C1ACDA362F8E76B8C57E89758133430E2A54393E11F54A82547F1824EF0F6A` verified) and Release (`cargo build -p elaina-tauri --release`, `Startup/elaina-tauri.exe` `33.6 MB`, SHA-256 `7FBA35370B4578062A7FE54CF0636FE217E977C45786249E2DF3F4EF087D4C00` verified; previous copy backed up to `Startup/.backup/elaina-tauri.previous.exe`).
- **Remaining unverified boundary**: live `imgbox.com` network reachability inside WebView2 (if blocked by network, user can use `图库` → `一键离线保存` to cache locally) and live visual appearance of `修女妈妈xx` dialogue highlight & `[cg:...]` carousel/dual cards await user verification in Debug.
- **Commit**: not committed — `git` remains blocked by `dubious ownership` (`E:/Elaina` not yet in `C:/Users/20476/.gitconfig`).

---

## Chained-Regex Nested Widget Expansion, Session Script Audio/Button API & DeepSeek DSML Tag Guard

Scope:
1. **Expand Nested Widget Sentinels in Chained Display Regexes (`Web/src/UI/Theater/renderers/tavernCompatPipeline.ts`)**:
   - When multi-stage display regex cards (e.g. `携妻重生之仙妻为我戴绿帽 v1.2` `01..07_八卦仪v1.2`) convert inner sections into HTML widgets (`@@ELAINA_TAVERN_WIDGET_5@@` .. `@@ELAINA_TAVERN_WIDGET_26@@`) and a later regex wraps those sentinels inside a parent panel, recursively expand embedded sentinels back into their child HTML (`expandNestedWidgetSentinels`), recompute `isStaticLightHtml` on the expanded markup, and exclude consumed child slots from `prepared.inlineWidgets`.
2. **Fix Sandbox BGM Playback & `appendInexistentScriptButtons` (`Web/src/Sandbox/tavernBridge.ts`, `Web/src/UI/Theater/TheaterSessionScriptHost.tsx`, `Web/src/UI/Theater/TheaterHtmlWidget.tsx`)**:
   - Implement TavernHelper's `appendInexistentScriptButtons` (scoped per script in `createScopedScriptBridge` + `TheaterSessionScriptHost` + global `window` & `TavernHelper`) so scripts like `不能让姐姐知道的秘密契约`'s `悬浮手机` no longer crash with `ReferenceError` before mounting `<audio>` and registering `eventOn('mk_bgm_cmd', ...)`.
   - Add `allow="autoplay"` on `TheaterHtmlWidget` `<iframe>` so sibling-iframe `eventEmit('mk_bgm_cmd', 'toggle')` -> `<audio>.play()` succeeds under Chromium/WebView2 cross-origin autoplay policy.
3. **Strip Leaked DeepSeek DSML Wrapper Tags (`Web/src/UI/Theater/theaterRichText.ts`)**:
   - Strip stray `<｜DSML｜calls>`, `<｜DSML｜invoke ...>`, `<｜DSML｜parameter ...>`, `</｜DSML｜...>` (fullwidth `｜` and ASCII `|`) protocol wrapper tags in `stripRawVariableUpdateBlocks` and `parseTheaterInlineRuns` while preserving all inner story text.
4. **Propagate Opener-Form Custom Player Name to Session `user_name_override` (`Web/src/Sandbox/tavernBridge.ts`, `crates/core/src/runtime/theater_bridge.rs`)**:
   - Preserve `item.name` in `createChatMessages` (`messages.batch` `create`) and sync explicit non-generic user names (e.g. `白石傲天` entered in Liaison's opening form) into `session.user_name_override` so `{{user}}` across the character card, 44 worldbook entries, and prompt history immediately adopts the user's chosen name instead of keeping the default persona (`龙傲天`).

Affected surfaces:
- `elaina-rs/crates/core/src/runtime/theater_bridge.rs`
- `elaina-rs/Web/src/UI/Theater/renderers/tavernCompatPipeline.ts`
- `elaina-rs/Web/src/Sandbox/tavernBridge.ts`
- `elaina-rs/Web/src/UI/Theater/{TheaterSessionScriptHost.tsx,TheaterHtmlWidget.tsx,theaterRichText.ts}`
- `elaina-rs/Web/scripts/check-theater-stage.mjs`

Verification:
- Real-card check on `E:\Elaina\Data\Theater\cards\card_v1_2_f83ebe25f7.json` (`07_八卦仪v1.2`)
- `npm --prefix E:\Elaina\elaina-rs\Web run build`
- `node E:\Elaina\elaina-rs\Web\scripts\check-theater-stage.mjs`
- `node E:\Elaina\elaina-rs\Web\scripts\check-theater-compat-runtime.mjs`
- `powershell -ExecutionPolicy Bypass -File E:\Elaina\elaina-rs\scripts\deploy-debug.ps1 -NoRestart -SkipWeb` + Release build sync to `Startup/elaina-tauri.exe`

### Result Record (Chained-Regex Nested Widget Expansion, BGM Script Boot/Autoplay, DSML Guard & Opener Player Name)
- **Verified**: `cargo test -p elaina-core --lib -- theater_bridge` (`7 passed; 0 failed`), real-card `card_v1_2_f83ebe25f7.json` (`inlineCount: 1, leaked: 0`), `npm --prefix E:\Elaina\elaina-rs\Web run build` (`vite build` `4.24s`), `check-theater-stage.mjs` (39 checks), `check-theater-compat-runtime.mjs` (Scenarios A–M): **ALL PASSED**.
- **Startup sync result**: deployed Debug (`Startup/elaina-tauri-debug.exe` `63.2 MB`, SHA-256 `43D0F582EE9F47EA127FF476567E0F6D3AE1BBB49D5957551E36F8D354CF0D72`) and Release (`Startup/elaina-tauri.exe` `33.6 MB`, SHA-256 `CDB011A61B800CAD8E7A9774DC2450376FAE84E7C1AEFED6E68A0D1848714A48`).
- **Commit**: not committed — `git` remains blocked by `dubious ownership`.

---

## Systemic Architecture Refactor, 69-Card Corpus Compatibility & Structural Reorganization (`/goal`)

Empirical basis: 4-way swarm audit (`#42`, `#43`, `#45`, `#46`, `#47`) over all **69 local cards (44.36 MB) + 9 presets (2.47 MB)**.

### Wave 1 — Systemic Root-Cause Architecture Upgrades (4 Non-Overlapping Modules)
1. **Rust Core Truth-Source, Unified Output Sanitizer & Media Range Proxy (`crates/core/`, `crates/tauri/src/sandbox_protocol.rs`)**:
   - Create single-source-of-truth `crates/core/src/service/performance/output_sanitizer.rs` (`OutputSanitizer` + stateful `StreamSanitizer`) stripping DSML blocks (with inner `<｜DSML｜parameter>` bodies), `<tool_call>`/`<function_calls>`, `<antml:...>`, stop tokens (`<|im_end|>`, `<|eot_id|>`), orphan leading `...reasoning...</think>`, MVU/control tags, and rejecting proxy HTML/JSON error pages across main turns, history, and sidecars.
   - Align header-aware `<Option_List>` / `<options>` / `<sparks>` / `<ta_choices>` / `<tw_choices>` extraction in `prompt_assembler.rs`.
   - Fix branch state contamination in `models.rs` (`rebuild_active_turns` clears `variables`/`memory_tables` when ancestor has `None`), delta-merge `local_vars` in `turn_engine.rs`, fix `continue_node` seed & double-regex, prune `hidden_turn_ids` on `delete_node_with_mode`, lock-safe delta replay in `persona_analyzer.rs`, and keep `SessionInFlightGuard` alive across `defer_output_preprocess -> finalize_pending_turn`.
   - Unify persona & macro truth source: route `theater_bridge.rs` through `resolve_effective_persona`, persist `card_persona_prefs` on opener custom names, clean dangling `card_persona_prefs` in `delete_persona`, switch greeting expansion (`mod.rs`, `turn_engine.rs`, `theater_bridge.rs`) to stateful CBS with persisted initial vars.
   - Add HTTP `Range` (`206 Partial Content`) + `HEAD` + audio/video MIME support in `sandbox_protocol.rs`.
2. **Sandbox Cross-Iframe Peer Bus, Script Isolation/Observability & TavernHelper/MVU/Zod Parity (`Web/src/Sandbox/`, `Web/src/Service/theaterBridgeHost.ts`, `TheaterHtmlWidget.tsx`, `TheaterSessionScriptHost.tsx`)**:
   - Session-scoped cross-iframe bus (`sessionId` scoping, multi-arg `eventEmit` arity fix, safe peer `postMessage` & `CustomEvent` relay with origin/source/size/channel guards, `elaina_sandbox_scripts_ready` replay buffer, unified `variables_updated` + `mvu_variable_update_ended` + legacy `mag_variable_*` aliases).
   - Separate `<script>` tags per session script in `TheaterSessionScriptHost.tsx`, full FNV-1a `fastScriptHash`, string/comment-safe `import` transform, `window.__elainaReportScriptError` -> `diagnostics.recordScriptError` -> visible `onDiagnosticsChange` diagnostic badge in script bar.
   - Real `registerMvuSchema` / `Mvu.registerMvuSchema` execution (`.prefault()`/`.transform()`/`.min/.max` clamping against `stat_data`), upgraded `zodShim.ts` (`.min/.max/.int/.regex/.length`, `z.prettifyError`, `z.ZodObject`, `z.partialRecord`, `z.templateLiteral`, `z.NEVER`), `NLKASHEI/MVU-offline` import shim, missing `tavern_events` constants (`MESSAGE_UPDATED`, `MESSAGE_DELETED`, `CHARACTER_MESSAGE_RENDERED`, `GENERATION_STOPPED`, `STREAM_TOKEN_RECEIVED`, `CHAT_CREATED`, `WORLDINFO_UPDATED`, `GENERATION_AFTER_COMMANDS`, `CHAT_COMPLETION_SETTINGS_READY`), direct `SillyTavern.*` properties, `eventOnButton`, `getTavernHelperVersion`, `virtualParentWindow` forwarding, `setChatMessages` preserving `is_hidden`/`stat_data`, and full `substitudeMacros` (`<user>`, `<char>`, `getvar`, `getglobalvar`, `get_message_variable`, `format_message_variable`, `random`, `roll`, `trim`).
3. **3-Pass Display Regex Pipeline, Custom XML/Details/Inline AST & 4-Theme Contrast (`Web/src/UI/Theater/renderers/`, `theaterRichText.ts`, `theaterProtocolSanitizer.ts`, `TheaterStyledRun.tsx`, `theaterTypography.ts`, `cardAccentExtractor.ts`, `TheaterFolio.css`, `openingGreetings.ts`, `hooks/useTheaterCardAccent.ts`)**:
   - Decouple `tavernCompatPipeline.ts` into Pass 1 (full chained regex execution with `substituteRegex`, `trimStrings`, generous `256` budget instead of `24`, safe `hidePresetHtmlSkins` preserving prose) -> Pass 2 (balanced HTML/custom-XML structural partitioning, transparent unwrapping of unmatched `[A-Za-z][A-Za-z0-9_-]*` tags like `<Status_block>`, header-aware `<Option_List>` harvest & strip, auto-synthesized `<summary>` for summaryless `<details>`, Markdown/code-fence rendering inside static light HTML, styled `<hr>` divider) -> Pass 3 (accurate Shadow DOM vs sandbox routing).
   - Consolidate TS protocol/DSML/MVU/thinking sanitization into `theaterProtocolSanitizer.ts` (full DSML block stripping + `<tool_call>`/`<antml:...>`/`<|im_end|>`/orphan `</think>`), upgrade `theaterRichText.ts` inline tokenizer (`***...***`, `*“...”*`, `<font>`/`<u>` + quotes, `[A-Za-z][A-Za-z0-9_-]*`, `select-none` on CG/image chrome, clean TTS projection stripping `[cg:...]` and fixing `『...』`).
   - Fix 4-theme contrast (`nocturne` `filter: brightness(1.32)` removal, surface-aware author color adaptation, `useTheaterCardAccent` re-deriving guarded palette on theme flip, `GrimoirePageRenderer` surface-aware typography).
4. **69-Card + 9-Preset Automated Corpus Regression Harness (`Web/scripts/check-theater-corpus-compat.mjs`)**:
   - Build a permanent, zero-eval corpus verification script testing all 69 local cards & 9 presets through `prepareTavernCompatPageContent`, `parseTheaterInlineRuns`, `extractTheaterNativeSparks`, `extractScriptCgGalleryFromCard`, `extractProseColorsFromCardScripts`, and `collectCardGalleryItems` to assert 0 leaked sentinels, 0 leaked `<Status_block>`/`<Option_List>`/`<｜DSML｜>` tags, 0 truncated chained regexes, and 0 missing critical bridge APIs.

### Wave 2 — Structural Codebase Reorganization (`TheaterWindow.tsx` Decomposition & Deduplication)
- Retire redundant TS regex runners & tag strippers; decompose `TheaterWindow.tsx` (5,772L) by extracting cohesive hooks (`useTheaterSessionController`, `useTheaterPersonaState`, `useTheaterTurnRunner`) and fixing switch/reset lifecycle hygiene (synchronous gallery/CG reset by `cardId`, `sessionLoadSeqRef` race guard, session-scoped `theaterStreamStore` & `recentWidgetSendAtRef`, `playPreviewAudio` cancellation token, `handleWidgetCardUpdatedStable` warm-cache sync, `TheaterSessionScriptHost` `sessionId` + full hash mount key).

### Wave 3 — Full Verification & Dual Debug + Release Sync
- `cargo test -p elaina-core --lib` + `cargo test -p elaina-tauri`
- `npm --prefix E:\Elaina\elaina-rs\Web run build`
- `check-theater-stage.mjs` + `check-theater-compat-runtime.mjs` + `check-theater-corpus-compat.mjs` + `check-doc-links.mjs`
- `deploy-debug.ps1 -NoRestart -SkipWeb` + Release build synced to `Startup/elaina-tauri.exe` (SHA-256 verified).

### Result Record (Systemic Architecture Refactor, 69-Card Corpus Compatibility & Structural Reorganization)
- **Changed**:
  - **Rust Core & Media Proxy (`crates/core/`, `crates/tauri/src/sandbox_protocol.rs`)**:
    - Added single-source-of-truth `crates/core/src/service/performance/output_sanitizer.rs` (`OutputSanitizer` + stateful `StreamSanitizer`, zero layer violations) and wired it into `prompt_assembler.rs`, `turn_engine.rs`, `persona_analyzer.rs`, and `memory_ops.rs` (DSML metadata stripping with narrative-body preservation, `<tool_call>`/`<function_calls>`/`<antml:...>`/stop-token stripping, orphan `</think>` recovery, streaming partial-tag buffering, and proxy error-page/JSON-envelope rejection without false-positiving card HTML widgets); expanded header-aware `<Option_List>`/`<options>`/`<sparks>`/`<ta_choices>`/`<tw_choices>` parsing.
    - Enforced branch-pure resets in `models.rs` (`rebuild_active_turns`, `resolve_branch_variables`, `resolve_branch_memory_tables`), `local_vars` delta-merge + `continue_node` target-node seeding & delta-only regex + `hidden_turn_ids` pruning + `SessionInFlightGuard` retention across `defer_output_preprocess -> finalize_pending_turn` (90s TTL) in `turn_engine.rs`, and lock-safe delta replay in `persona_analyzer.rs`.
    - Unified persona & greeting CBS truth source (`theater_bridge.rs` via `resolve_effective_persona`, `card_persona_prefs` persistence on opener `createChatMessages`, `delete_persona` pref cleanup, stateful greeting CBS via `helpers.rs::expand_opening_greeting_stateful` across `mod.rs`, `turn_engine.rs`, and `theater_bridge.rs`).
    - Added HTTP `Range` (`206 Partial Content` / `416 Range Not Satisfiable`), `HEAD` (`Allow: GET, HEAD`), `Accept-Ranges: bytes`, and audio/video MIME normalization in `crates/tauri/src/sandbox_protocol.rs`.
  - **Sandbox Bus, Observability & API Parity (`Web/src/Sandbox/`, `Web/src/Service/theaterBridgeHost.ts`, `TheaterHtmlWidget.tsx`, `TheaterSessionScriptHost.tsx`)**:
    - Added session-scoped cross-iframe peer bus (`elaina_sandbox_peer_message`, multi-arg `eventEmit`, 5s/32-item `elaina_sandbox_scripts_ready` boot replay buffer), per-script `<script>` isolation + full FNV-1a hashing + visible script diagnostics badge, real `registerMvuSchema` + Zod v4 shim upgrades, full `substitudeMacros` + `registerMacro`/`unregisterMacro`, and zero-warning SillyTavern/TavernHelper API parity (`covered=131, missing/warn=0`).
  - **3-Pass Display Pipeline, Inline AST & 4-Theme Contrast (`Web/src/UI/Theater/renderers/`, `theaterProtocolSanitizer.ts`, `theaterRichText.ts`, `TheaterStyledRun.tsx`, `theaterTypography.ts`, `cardAccentExtractor.ts`, `TheaterFolio.css`, `openingGreetings.ts`, `hooks/useTheaterCardAccent.ts`)**:
    - Consolidated TS protocol sanitization (`theaterProtocolSanitizer.ts`), upgraded chained display regexes (`maxMatchesPerScript=256`, `substituteRegex`, zero sentinel leaks, `<Status_block>` unwrapping, header-aware `<Option_List>` harvest/strip, summary-less `<details>` synthesis, fenced Markdown inside `<details>`), upgraded inline AST nesting (`***...***`, `*“...”*`, `**“...”**`, HTML-crossing quotes, `<hr>` separator, `select-none` chrome, clean TTS projection), fixed linear `indexOf(".mes_text")` ReDoS on multi-MB scripts (`cardAccentExtractor.ts`), and unified 4-theme surface-aware contrast (removed `filter: brightness(1.32)` hack).
  - **Wave 2 & 2B `TheaterWindow.tsx` Decomposition & Lifecycle Hygiene (`TheaterWindow.tsx`, `hooks/`)**:
    - Reduced `TheaterWindow.tsx` from `5,773` to `4,375` lines (`-1,398` lines) by extracting `useTheaterPersonaState.ts` (`340L`), `useTheaterSessionController.ts` (`855L`), `useTheaterTurnRunner.ts` (`945L`), and `useTheaterDrawingController.ts` (`440L`); added monotonic `sessionLoadSeqRef`/`sessionRefreshSeq` guards, fixed dead `prefetchCacheRef.clear()`, synced `theaterWarmCache.fullCardsById` on live card updates, scoped `theaterStreamStore` & `recentWidgetSendAtRef` per session, synchronously reset local gallery & `[cg:...]` index on card switch, and added preview TTS cancellation tokens.
  - **69-Card + 9-Preset Corpus Harness (`Web/scripts/check-theater-corpus-compat.mjs`)**: added permanent zero-eval regression suite over all 69 local cards (283 openings) and 9 presets.
- **Verified (All 7 Gates)**:
  1. `cargo test -p elaina-core --lib --skip infra::database::postgres`: **575 passed; 0 failed; 9 ignored** (9 pre-existing PostgreSQL repo tests require `ELAINA_DATABASE_URL`).
  2. `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-tauri`: **42 passed; 0 failed** (incl. all 11 `sandbox_protocol` tests).
  3. `npm --prefix E:\Elaina\elaina-rs\Web run build`: **PASS** (`tsc`, all 13 pre-build contract checks incl. `check-core-boundaries` with `0` debt / `0` new violations, and `vite build` in `2.78s`).
  4. `node E:\Elaina\elaina-rs\Web\scripts\check-theater-stage.mjs` (Chrome): **PASS**.
  5. `node E:\Elaina\elaina-rs\Web\scripts\check-theater-compat-runtime.mjs` (Chrome): **PASS** (`141.6 KB / 700 KB` gzip; Playwright Scenarios A–M).
  6. `node E:\Elaina\elaina-rs\Web\scripts\check-theater-corpus-compat.mjs`: **PASS** (Synthetic `5/5`, Real Corpus 69 cards / 283 openings + 9 presets `9/9` invariants with `0` failures, Static Script API Audit `covered=131, missing/warn=0`).
  7. `node E:\Elaina\elaina-rs\scripts\check-doc-links.mjs`: **PASS** (`190` links across `52` files).
- **Startup Sync Result**:
  - Debug: `Startup/elaina-tauri-debug.exe` (`63.3 MB`, SHA-256 `6D3C9D1692CA0C2EE9B5773DB1C5B67D882D5ACE5E664E3154FFB56C009CCCF0`, deployed via `deploy-debug.ps1 -NoRestart -SkipWeb`; previous copy backed up to `Startup/.backup/elaina-tauri-debug.previous.exe`).
  - Release: `Startup/elaina-tauri.exe` (`33.7 MB`, SHA-256 `53719F57F1D32A81529A3D43869B97A3F1A38CD4AE9BA13B6EB4045D662363FF`, built via `cargo build -p elaina-tauri --release` and SHA-256 verified; previous copy backed up to `Startup/.backup/elaina-tauri.previous.exe`).
- **Remaining Unverified Boundary**: live interactive desktop UI smoke (audio/video seeking over `/proxy`, multi-iframe card interactions, 4-theme live visual check, and Release launch) awaits user verification in Startup; PostgreSQL integration tests require a live `ELAINA_DATABASE_URL`.
- **Commit**: not committed — `git` remains blocked by `dubious ownership` (`E:/Elaina` not in `C:/Users/20476/.gitconfig`).

---

## Live-Run Polish: Reasoning Stream Timeout, Auxiliary DSML/Options Filtering, MVU Timestamp Formatting & Compact Thinking Pill

Scope:
1. **Prevent 45s Mid-Reasoning Stream Timeouts (`crates/core/src/infra/providers/openai_compat_client.rs`)**:
   - Enforce a reasoning-safe streaming idle read timeout floor (`self.timeout_seconds_for(model).max(120)`) so thinking models (`gemini-4-hydrogen`, DeepSeek R1, Claude Thinking) pausing >45s on upstream relays do not abort with `Stream read timed out after 45s without new data`.
2. **Block Meowssiah Auxiliary DSML Parameters & Unmatched `<options>` From Prose (`output_sanitizer.rs`, `theaterRichText.ts`, `tavernCompatPipeline.ts`)**:
   - Reject auxiliary/meta DSML parameters (`summary_nya`, `after_nya`, `chat_nya`, `report_nya`, `think_nya`, `comment_nya`, `recap`, `ooc`, `options`, `sparks`, `status`, `variables`, `memory`) BEFORE the CJK length heuristic in both Rust `output_sanitizer.rs` and TS `theaterRichText.ts`, strip standalone `<summary_nya~?>` / `<after_nya~?>` / `<chat_nya~?>` / `<comment_nya~?>` blocks, and strip harvested `<options>`/`<choices>`/`<sparks>` blocks in `tavernCompatPipeline.ts` when `nativeSparks.length > 0`.
3. **Human-Readable MVU Timestamps & Compact Event Summaries (`theaterRichText.ts`)**:
   - Format 10/13-digit Unix epoch timestamps in `convertStatDataToStatusBlocks` as `YYYY-MM-DD HH:mm` (never raw `1722500000000` badges), strip leading epoch prefixes (`1722400000000-发现玉筒` -> `发现玉筒`), and condense event-record sub-objects into concise single-line summaries.
4. **Compact Inline `思绪折页` Chip & Clean Paragraph Wrapper (`TheaterManuscriptStage.tsx`, `GrimoirePageRenderer.tsx`, `TavernCompatRenderer.tsx`)**:
   - Compact collapsed `思绪折页` into a sleek inline chip sharing the header row beside `「用户台词」` (expanding to full width only when opened).
   - Place `.theater-para-read-btn` on an outer `div.group/para.theater-reader-para` wrapper outside `<p>` (and omit on blank paragraphs) so CSS `::first-letter` (`drop-cap`) and line-1 alignment are never disrupted and empty lines never show orphan `⦚` buttons.

Verification:
- `cargo test -p elaina-core --lib -- output_sanitizer openai_compat`
- `npm --prefix E:\Elaina\elaina-rs\Web run build`
- `check-theater-stage.mjs`, `check-theater-compat-runtime.mjs`, `check-theater-corpus-compat.mjs`, `check-doc-links.mjs`
- `deploy-debug.ps1 -NoRestart -SkipWeb` + Release sync to `Startup/elaina-tauri.exe`.

### Result Record (Live-Run Polish)
- **Verification Results**:
  - `cargo test -p elaina-core --lib -- output_sanitizer openai_compat`: **36 passed, 0 failed** (including new `dsml_strips_meowssiah_summary_after_and_standalone_nya_blocks`).
  - `npm --prefix E:\Elaina\elaina-rs\Web run build`: **PASS** (`tsc`, 14 `check:*` gates including `check:docs` with 190 links in 52 files, and `vite build`).
  - `node E:\Elaina\elaina-rs\Web\scripts\check-theater-stage.mjs`: **PASS** (all 40 checks including Check #40 for Meowssiah DSML/options filtering, MVU epoch timestamp formatting, condensed event records, compact thinking pill, and decoupled `.theater-para-read-btn`).
  - `node E:\Elaina\elaina-rs\Web\scripts\check-theater-compat-runtime.mjs`: **PASS** (sandbox unit & budget checks `141.6 KB / 700 KB` + Playwright Scenarios A–M).
  - `node E:\Elaina\elaina-rs\Web\scripts\check-theater-corpus-compat.mjs`: **PASS** (5/5 synthetic fixtures + 69 real cards / 283 openings + 9 presets, 0 leaks/failures, 131/131 script APIs covered).
- **Problems Found & Fixed During Verification**:
  - `AUX_NYA_BLOCK_RE` in Rust initially used `\1` backreference (unsupported by the `regex` crate); rewritten with explicit per-tag alternation.
  - `.tavern-prose-flow > .theater-reader-para` CSS selector order and `check-theater-compat-runtime.mjs` line 1742 descendant selector updated to match the outer `div.theater-reader-para` wrapper around `<p.theater-manuscript-para>`.
- **Startup Sync Result**:
  - Debug: `Startup/elaina-tauri-debug.exe` (`63.3 MB`, SHA-256 `0FAF2525E333C3207D78C91781B98FB15364F2763A74658D03E147E58F8C2E1A`, deployed via `deploy-debug.ps1 -NoRestart -SkipWeb`; previous copy backed up to `Startup/.backup/elaina-tauri-debug.previous.exe`).
  - Release: `Startup/elaina-tauri.exe` (SHA-256 `209E311813A782188D6531D042AD948507849AEE09FB15B59D900E3A87A6BFA2`, built via `cargo build -p elaina-tauri --release` and SHA-256 verified; previous copy backed up to `Startup/.backup/elaina-tauri.previous.exe`).
- **Remaining Risks / Unverified Boundary**:
  - Upstream third-party relays that genuinely drop TCP connections or exceed 120s without emitting any SSE byte will still surface a timeout error by design (prevents infinite hanging).
  - Live desktop interactive playback (re-running `gemini-4-hydrogen` / `deepseek-flash` + `Meowssiah-2.1.9-3` and visually inspecting the compact `思绪折页` chip and formatted `本幕状态档案`) awaits user verification after relaunching `Startup/elaina-tauri.exe`.
- **Commit (Live-Run Polish)**: not committed — `git` remains blocked by `dubious ownership` (`E:/Elaina` not in `C:/Users/20476/.gitconfig`).

---

## Full Remediation & Theater Experience Upgrade Program (Waves 1–3)

### Scope
1. **Wave 1 — Full Bug Remediation (All 13 P0 + 34 P1 + targeted P2) & Prompt/Memory/RAG/Flowback Core Upgrades**:
   - **Tauri Shell & Native Stage** (`crates/tauri/src/{lib.rs,window_manager.rs,native_stage.rs,sandbox_protocol.rs}`, `crates/companion-stage/src/embedded.rs`): `unmaximize()` before geometry restore, `ExitRequested` `prevent_exit()` during low-memory sleep + boot race, minimized tray/click-through handling, `open_window_visible` unminimize-before-snapshot, `CloseRequested` in-place modal intercept, `ManagedAppState` idle proactive gate, in-place wardrobe preview, deferred/lazy `SandboxProxyCache` after `configure_runtime_paths`, `native_stage` `modal_suppressed`/sleep/mount_epoch fixes, `embedded.rs` `last_error` reset, `/proxy` env-proxy DNS exemption + singleflight error broadcast + `no-store` on non-200 + path `+` decode + async `/gallery` & lightweight `HEAD`.
   - **Core Companion & Settings** (`crates/core/src/service/{dialogue,speech,memory}/`, `engine/multimodal_engine.rs`, `runtime/settings/`): `json_parser` UTF-8/reversed-brace panic fix, non-incremental `voice_language` + monotonic TTS sequence, `api_keys` `env_expand`, key-pool `model_catalog` primary key, `owned_stream` `speech_sink` guard, settings `.ok()?` error preservation, `semantic_retriever` poison recovery & char-count lore budget.
   - **Theater Storage, Colab, Sanitizer & Providers** (`crates/core/src/runtime/theater/{mod.rs,models.rs,workshop_ops.rs,colab_comfy.rs}`, `service/performance/{scene_visual.rs,output_sanitizer.rs}`, `infra/providers/`): `save_catalog` full-split + sync version bump + dirty rollback, `safe_entity_filename` `<=48` + Windows reserved names + unique `.tmp`, avatar path traversal fix, `scene_visual` RAII `Drop` + pre-unlock `notified()`, Colab cancel-stops-VM + UTF-8 `stderr` + `.cmd` process tree cleanup + stdin bootstrap + watchdog generation, `output_sanitizer` standalone `AUX_NYA_BLOCK_RE` + `StreamSanitizer` lock fix + bounded relay empty-card & Anthropic JSON error, `openai_compat_client` no 4xx/5xx `stream_options` replay + `streaming.rs` preserve buffered events on `max_tokens`, `comfyui_image` 4xx fail-fast & reserved workflow IDs.
   - **Prompt KV-Cache, History RAG, Typography/Token Budget, Flowback & Turn Engine** (`prompt_assembler.rs`, `slash_engine.rs`, `helpers.rs`, `turn_engine.rs`, `memory_ops.rs`, `preset_importer.rs`, `codex.rs`): stride-aligned status pruning watermark, `sink_green_light_to_tail = true` for builtin (keeping `story_summary` in prefix), History RAG exclude active window & `session.hidden_turn_ids`, fix inverted `inject_typography`, native `context_budget_tokens` (backward-compatible with `context_budget_chars`), purify Companion Memory Flowback before `record_memory_exchange`, `rewind_to_turn` prune `story_nodes`, `delete_node` reset session fields, async backdrop persist to `story_nodes`, interactive `/roll` in `slash_engine.rs`.
   - **Sandbox Security & Render Pipeline** (`TheaterLightShadowWidget.tsx`, `TavernCompatRenderer.tsx`, `GrimoirePageRenderer.tsx`, `tavernCompatPipeline.ts`, `theaterRichText.ts`, `TheaterSessionScriptHost.tsx`, `TheaterManuscriptStage.tsx`, `TheaterHtmlWidget.tsx`, `Sandbox/{presetRuntime,tavernBridge,zodShim,host}.ts`, `theaterPresetRuntimeHost.ts`, `theaterBridgeHost.ts`): allowlist Shadow DOM sanitizer, `TavernCompatRenderer` Hooks fix + `ErrorBoundary` + `stageTheme` Nocturne pass-through, $O(2^N)$ Markdown table ReDoS fix, `presetRuntime` & cross-iframe bus origin/session isolation, `tavernBridge`/`zodShim` state consistency & relative BGM fix, ESM regex-aware transform & non-JS `<script>` preservation, selective chained-regex sentinel expansion, content-hash `heavySig`.
   - **Frontend State, Companion Morph & Settings** (`App.tsx`, `MascotCanvas.tsx`, `commandBus.ts`, `useCompanion*.ts`, `Settings/`, `UI/Theater/hooks/*`, `TheaterWindow.tsx`, `TheaterStageOverlays.tsx`, `TheaterBranchTree.tsx`, `TheaterCatalogDrawer.tsx`, `TheaterGalleryModal.tsx`): stop-generation pre-execute race, deleted-card missing banner (no `cards[0]` fallback), `listTheaterAssetBackups` -> `settings_write`, `tavern_compat` chapter delete, cross-session `activeSessionIdRef` guards, batch session delete ref fix, `personaAnalyzerRunning` reset, `workshopOpen` shortcut guard, gallery `Escape` & notice/audio/draft fixes, Companion morph hover/interruption/camera-mic/shortcut/autosave/confirmable fixes.
2. **Wave 2 — Theater Workflow, Composer & Audio/Stage Upgrades**:
   - **Archive Trifecta**: Node Fork Session, SillyTavern `.jsonl` Import/Export, Light Novel Export (Markdown + standalone HTML with embedded CG/illustrations).
   - **Quill Composer & Budget UI**: Per-session debounced draft persistence, `/` & `{{` autocomplete + quick-wrap shortcuts + composer `/` routing through `theater_slash_execute` -> `runTurnWithSPreset` + interactive `/roll` badge & `@D0` injection, Multimodal image attachment input (disk-backed attachments + SPreset string-safety guard), segmented Token Budget visualization.
   - **Audio & Guest Cast**: `bgm_mood` procedural WebAudio ambient crossfader + optional local/card `.ogg/.mp3` + smooth `GainNode` Ducking + iframe BGM mute toggle, conservative Multi-Speaker Voice Casting (`speaker_voice_map` + Kokoro `zm_*`/`zf_*`), Primary Host Card + read-only Guest Cast (`guest_card_ids` bios/sprites/voices without breaking `tavern_compat` MVU/widgets).
3. **Wave 3 — Full Verification, Startup Debug+Release Deployment & Result Record**.

### Verification Plan
- `cargo test -p elaina-core --lib -- --skip infra::database::postgres` & `cargo test -p elaina-tauri --lib`
- `npm --prefix E:\Elaina\elaina-rs\Web run build`
- `check-theater-stage.mjs`, `check-theater-compat-runtime.mjs`, `check-theater-corpus-compat.mjs`, `check-doc-links.mjs`
- `deploy-debug.ps1 -NoRestart -SkipWeb` + Release `cargo build -p elaina-tauri --release` -> `Startup/elaina-tauri.exe` (SHA-256 verified).

### Result Record (Waves 1–3 + Worldbook Gloss Expand/Jump)
- **Additional UI Polish Included**:
  - **Interactive Worldbook / Entity Gloss Expand & Codex Jump** (`theaterRichText.ts`, `TheaterStyledRun.tsx`, `TheaterWindow.tsx`, `TheaterStageOverlays.tsx`, `TheaterCodexView.tsx`): hovering inline gloss terms displays the preview tooltip with expand/jump hint; clicking pins an expandable scrollable full-text popover (`role="dialog"`, light & dark surfaces, copy button, `Esc`/click-outside close) with one-click jump directly into Codex (`藏书阁` -> exact worldbook `card:<id>` or standalone `wb.id` & target `entryId`) or Theater Memory Tables (`剧场账本`).
  - **Multi-Line Inline Prompt Editor** (`TheaterManuscriptStage.tsx`): replaced the single-line `<input type="text">` for `editUserDraft` in inline edit (`润色`) mode with an auto-wrapping, resizable multi-line `<textarea>` supporting `Shift+Enter` newlines and `Enter` / `Ctrl+Enter` save, and added `whitespace-pre-wrap` to `displayedUserPrompt`.
  - **Scheme A+ Flexible & Detailed Left Frontispiece** (`TheaterLeftFolio.tsx`, `TheaterChapterBar.tsx`, `TheaterWindow.tsx`): replaced the centered sparse portrait void with an arch full-bleed top portrait (adjustable `紧凑 / 标准 / 舒展` height + `满幅裁切 / 等比完整` fit + one-click collapse/restore), a customizable lower 3-tab intel booklet (`本幕` with toggleable status overview / memory-table snapshot / live hit worldbook chips with inline full-text preview & Codex jump, `章回` vertical chapter navigator, and `角色` detailed dossier + guest cast), persisted in `localStorage` with full light/dark theme support.
- **Verification Results (7/7 PASS)**:
  - `cargo test -p elaina-core --lib -- --skip infra::database::postgres`: **614 passed, 0 failed** (9 ignored, 9 postgres-filtered)
  - `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-tauri --lib`: **47 passed, 0 failed**
  - `cargo test -p elaina-companion-stage --lib`: **27 passed, 0 failed**
  - `npm --prefix E:\Elaina\elaina-rs\Web run build`: **PASS** (`tsc` + 13/13 `check:*` gates including `check:docs` 190 links / 52 files & `check:core-boundaries` 10/10 + `vite build`)
  - `node E:\Elaina\elaina-rs\Web\scripts\check-theater-stage.mjs`: **PASS**
  - `node E:\Elaina\elaina-rs\Web\scripts\check-theater-compat-runtime.mjs`: **PASS** (vendor gzip 141.6 KB / 700 KB + Playwright Scenarios A–M)
  - `node E:\Elaina\elaina-rs\Web\scripts\check-theater-corpus-compat.mjs`: **PASS** (5/5 synthetic fixtures + 69 real cards / 283 openings + 9 presets, 9/9 invariants = 0 violations, 131/131 script APIs covered)
- **Problems Found & Resolved During Execution**:
  - Minor Rust test compile mismatches across parallel authors (`ProviderConfig::primary_api_key`, missing `use std::sync::Arc`, `GeneratedImage` `.err().expect(...)`, `theater_bridge.rs` test helper args) resolved via board handoffs before gate runs.
  - Three pre-Wave-1 regexes in `check-theater-stage.mjs` (lines 873, 1596, 1626) updated to match ref-safe `handleDeleteSession`, on-demand `chapterIndexEntries`, and content-hashed `computeHeavySeedSignature`.
- **Startup Sync Result (Final Build Including Scheme A+ Left Frontispiece, Gloss Expand/Jump & Multi-Line Inline Prompt Editor)**:
  - Debug: `Startup/elaina-tauri-debug.exe` (`64.0 MB`, SHA-256 `10D15492367E2AF570ED1D2A66698D0A52145BDE3B4A87231233B1BF2D933281`, deployed via `deploy-debug.ps1 -NoRestart -SkipWeb`; previous backed up to `Startup/.backup/elaina-tauri-debug.previous.exe`).
  - Release: `Startup/elaina-tauri.exe` (SHA-256 `394E4C6749183A43B76B4AAF1C666B6F4A1BECB26EB8A890C2DF7CD2D5F10CA3`, built via `cargo build -p elaina-tauri --release` and SHA-256 verified; previous running Release stopped & backed up to `Startup/.backup/elaina-tauri.previous.exe`).
- **Remaining Unverified Boundary**:
  - Live interactive desktop smoke (audible WebAudio ambient crossfader & Ducking, multi-speaker Kokoro/IndexTTS live playback, paste/drop multimodal image turn with a vision-capable provider, Fork/`.jsonl`/Light Novel file export UX, click-to-expand gloss popover & Codex jump, and low-memory sleep/minimize/maximize Win32 transitions) awaits user verification after launching `Startup/elaina-tauri.exe`.
  - PostgreSQL integration tests require a live `ELAINA_DATABASE_URL`.
- **Commit (Waves 1–3 + Gloss Expand/Jump)**: not committed — `git` remains blocked by `dubious ownership` (`E:/Elaina` not in `C:/Users/20476/.gitconfig`).

---

## Update Plan: Grimoire & Preset Pipeline Deep Remediation (Waves A–C)

- **Scope**: Fix all verified Elaina codebase and on-disk migration defects uncovered in the 4-way + cross-verified Grimoire & Preset Pipeline Deep Audit (8 P0, 18 P1, 6 P2 groups): Rust prompt assembler (`sink_green_light_to_tail` scoping, `PromptOnly` depth/dual-placement/`None`-depth bypass, `pre_history` insertion before `<<<|catgodml|historyStart>>>`, sticky `history_window_anchor_node_id`, `STATUS_PRUNE_STRIDE` non-resurrection, non-hiding chronicles, `has_stale_empty_d0_catgod_ledger` dynamic-D0 false wipe, multimodal SPreset re-attachment, regex/EJS/sanitizer parity), preset importer & startup migrations (builtin preset disk migration & realistic 64k-token budget + `blk_persona_desc` + NDJSON typography disable, stale `jailbreak -> postHistory` migration, ST `""` = `Native` handling, stringified ST numbers, `SPreset.RegexBinding.regexes`, `forbid_overrides`, follow-global session `preset_id: None` option), SPreset runtime & turn engine (`CHAT_COMPLETION_SETTINGS_READY` dispatch, `sessionId` scoping on `dispatchSessionPromptReady`, full sampling fields + explicit `reasoning_effort` deletion + numeric `injection_position`, branch/rewind/edit `chat_metadata` isolation, `continue` + SPreset fix, 90s finalization lock cleanup, partial-JSON tool-call cancel recovery, `formatOutput` `storageMutations`, deferred `storage_mutations`, single-frame tool-call TPS), and Grimoire renderer / Codex UI (`Hemini-1.1.5` `<clock>`/`<mind_log>`/`<mind>`/`<mind_veil>`, `TRANS-AM-v1.4.1.2` `<ta_record>`/`<ta_inner>`/`<ta_status>`, `命定` `<recorder_thinking>`/`<gametxt>`, display regex depth/trim/CBS & `preserve_raw`, live-stream unclosed-tag guard & `options?` fix, visible Grimoire `<options>` + historical access + `rawOutput` rendering + clean `<game>` inline edit, Global vs Session preset unpin + Codex `single_user`/unsaved-draft/preset-regex UI/TS types).
- **Affected surfaces**:
  - Rust Core: `crates/core/src/domain/stage/codex.rs`, `crates/core/src/service/performance/{prompt_assembler.rs, preset_importer.rs, chara_card.rs, regex_engine.rs, ejs_template.rs, output_sanitizer.rs}`, `crates/core/src/runtime/theater/{mod.rs, helpers.rs, archive_io.rs, turn_engine.rs, models.rs}`, `crates/core/src/infra/providers/openai_compat_client.rs`.
  - Web Frontend & Sandbox: `Web/src/Sandbox/{tavernBridge.ts, presetRuntime.ts}`, `Web/src/Service/{theaterBridgeHost.ts, theaterApi.ts}`, `Web/src/UI/Theater/{theaterRichText.ts, TheaterWindow.tsx, TheaterManuscriptStage.tsx, TheaterComposerToolbar.tsx, TheaterCodexView.tsx, TheaterCatalogDrawer.tsx}`, `Web/src/UI/Theater/renderers/{GrimoirePageRenderer.tsx, tavernCompatPipeline.ts}`, `Web/src/UI/Theater/hooks/{useTheaterTurnRunner.ts, useTheaterEventStream.ts}`.
- **Path/OS compatibility check**: All migrations and runtime helpers resolve paths through existing project-root/theater storage abstractions; no hard-coded drive letters or OS-specific separators in production code.
- **Implementation steps**:
  1. Wave A (4 disjoint parallel workers): `fix-preset-importer`, `fix-prompt-assembler`, `fix-bridge-runner`, `fix-grimoire-render`.
  2. Wave B (2 disjoint parallel workers after Wave A): `fix-spreset-engine`, `fix-codex-window`.
  3. Wave C (1 independent verifier & deployer): run all 7 automated gates, deploy Debug & Release binaries to `Startup/`, verify SHA-256 `src == dst`, and record the result block here.
- **Verification**:
  - `cargo test -p elaina-core --lib -- --skip infra::database::postgres`
  - `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-tauri --lib`
  - `cargo test -p elaina-companion-stage --lib`
  - `npm --prefix E:\Elaina\elaina-rs\Web run build`
  - `node E:\Elaina\elaina-rs\Web\scripts\check-theater-stage.mjs`
  - `node E:\Elaina\elaina-rs\Web\scripts\check-theater-compat-runtime.mjs`
  - `node E:\Elaina\elaina-rs\Web\scripts\check-theater-corpus-compat.mjs`
- **Real-run plan**: Verify executable migrations, Rust unit tests across all 9 on-disk preset shapes, Playwright stage/compat/69-card corpus suites, and background-silent artifact verification of deployed Startup executables.
- **Startup sync plan**: Deploy both Debug (`deploy-debug.ps1 -NoRestart -SkipWeb`) and Release (`cargo build -p elaina-tauri --release` -> atomic copy to `Startup\elaina-tauri.exe`) after all 7 gates pass.
- **Rollback/follow-up risks**: Startup preset migrations mutate existing disk JSONs idempotently; keep migrations strictly scoped to proven stale/broken fields and preserve user prompt edits. Visual layout ergonomics in live desktop WebView remain subject to user foreground inspection.

### Result Record: Grimoire & Preset Pipeline Deep Remediation (Waves A–C)

- **Changed**:
  - Rust Core: `codex.rs` (64k-token builtin defaults, `DirectorNdjson` typography off, ST `""`=`Native`, `forbid_overrides`, extra `ChatSquash` fields), `preset_importer.rs` & `chara_card.rs` (lenient stringified numbers, `prompt_order` fallback, `SPreset.RegexBinding.regexes`, `forbid_overrides`, ST `""`=`Native`), `runtime/theater/mod.rs` & `archive_io.rs` (idempotent startup migrations for builtin presets & stale `jailbreak -> postHistory`; follow-global `preset_id: None` default + clear), `prompt_assembler.rs` & `helpers.rs` (`sink_green_light_to_tail = preset.builtin`, `PromptOnly` chat-tail depth & dual-placement fix, `parse_direct_narrative_output` `Some(0)`, tool-call SPreset multimodal reattachment, `pre_history` insertion before `<<<|catgodml|historyStart>>>`, sticky anchor recovery, absolute-index `STATUS_PRUNE_STRIDE`, non-hiding chronicles, dynamic-`@D0` CatGod ledger filter), `regex_engine.rs` / `ejs_template.rs` / `output_sanitizer.rs` (ES flags, non-global empty flags, Boa `'u'`, `$100` guard, EJS comment skipping, `<recap>` preserved), `turn_engine.rs` / `models.rs` / `openai_compat_client.rs` (`hasSessionScripts` image stripping, full sampling + numeric `injection_position` + `reasoning_effort_cleared`, branch/rewind/edit/delete `chat_metadata` isolation, `continue` `<game>` merge, partial-JSON cancel recovery, single-frame tool-call TPS guard, deferred `storage_mutations`).
  - Web & Sandbox: `tavernBridge.ts` (`CHAT_COMPLETION_SETTINGS_READY` & `GENERATE_AFTER_DATA`), `presetRuntime.ts` (`formatOutput` `storageMutations`, `applyChatSquash`), `theaterBridgeHost.ts` & `useTheaterTurnRunner.ts` & `useTheaterEventStream.ts` (`sessionId` scoping, 90s lock cancel cleanup, Grimoire `<game>` wrapper-preserving edit, card helper scripts in Grimoire, root regen skip, thinking-delta stream wake), `theaterRichText.ts` / `tavernCompatPipeline.ts` / `GrimoirePageRenderer.tsx` / `TheaterManuscriptStage.tsx` / `TheaterComposerToolbar.tsx` (`Hemini` `<clock>`/`<mind*>` + `·` trim, `TRANS-AM` `<ta_record>` lookaround fix + `<ta_inner>` click-to-reveal spoiler + `<ta_status>` nested `<span>`, `命定` `<recorder_thinking>`/`<gametxt>`, depth/trim/CBS display regexes + `preserve_raw` guard, streaming unclosed-tag guard & `options?` fix, Grimoire + historical `<options>` rendering), `TheaterCodexView.tsx` / `TheaterWindow.tsx` / `TheaterCatalogDrawer.tsx` / `theaterApi.ts` (preset unpin `"跟随全局默认"`, `rawOutput` Grimoire feeding, `single_user`, unsaved-draft guard, Preset Regex editor/toggle UI, `contextBudgetTokens` clear, TS types).
- **Verified**: All 7 gates PASS — `cargo test -p elaina-core --lib -- --skip infra::database::postgres` (640 passed, 0 failed), `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-tauri --lib` (47 passed), `cargo test -p elaina-companion-stage --lib` (27 passed), `npm --prefix E:\Elaina\elaina-rs\Web run build` (PASS), `check-theater-stage.mjs` (PASS), `check-theater-compat-runtime.mjs` (PASS), `check-theater-corpus-compat.mjs` (PASS: 69 cards / 283 openings + 9 presets, 0 violations, 131/131 APIs).
- **Real-run result**: Verified via Rust unit/migration tests, Node smoke runs against live disk presets (`命定`, `Hemini`, `TRANS-AM`, `Ny-Gemini`, `Meowssiah`) and live `金枝雌奴` session roundtrip, and headless Playwright suites; foreground desktop visual ergonomics and live LLM provider behavior remain for user interactive confirmation.
- **Startup sync result**: deployed — both `Startup\elaina-tauri-debug.exe` and `Startup\elaina-tauri.exe` synced and SHA-256 verified (`src == dst`).
- **Problems encountered**: None blocking; `PromptBlock::forbid_overrides` test-literal additions were coordinated cleanly across Wave A workers.
- **Remaining risks/follow-up**: Upstream `Meowssiah-2.1.9-3` `regexScripts[7]` double-escaped regex and `Ortensia` Key #1 HTTP 403 quota exhaustion remain external to Elaina (users can now inspect/toggle preset regexes directly in Codex).
- **Commit**: not committed — `git` remains blocked by `dubious ownership` (`E:/Elaina` not in `C:/Users/20476/.gitconfig`).

---

## Update Plan: Tier 1 + Tier 2 Architecture Unification (Waves U1–U3)

- **Scope**: Unify Theater's duplicated internal processing pipelines while preserving strict UI skin isolation (`GrimoirePageRenderer` vs `TavernCompatRenderer`), external ST preset contracts, and the Companion Memora firewall:
  - **Tier 1**:
    1. Single ownership of `markdownOnly` display regexes (Frontend only; Rust `beats[].display_text` becomes clean plain prose without commit-time display-regex mutation; `raw_output` remains immutable).
    2. Unified Frontend Headless Turn Pipeline (`renderers/theaterDisplayRegex.ts` single cached engine with `widgetPolicy: "strip" | "capture"` + `renderers/theaterTurnPipeline.ts` `CanonicalTheaterTurn` IR with unified thinking, sparks, streaming hold, `editSpan`, and 1:1 `readableParagraphs`; delete dead `extractCardHtmlWidgets` in `TheaterHtmlWidget.tsx`).
    3. Explicit `PresetPromptCapabilities` struct (`inject_stage_protocol`, `wrap_marker_headers`, `prefer_raw_history`, `sink_dynamic_lore_to_tail`) replacing 9 scattered `if preset.builtin` behavioral branches (serde backward-compatible via `builtin` fallback) + Codex UI toggles.
    4. Wire `card_vars` into Rust `CbsRuntimeState` & `presetRuntime.ts`; deduplicate `StoryNode.stat_data` vs `stage_turn.stat_data` persistence; wire Companion TTS into `AudioSurfaceLease`.
  - **Tier 2**:
    5. Branch-scoped `chat_metadata` snapshots on `TheaterStoryNode` (restored on branch switch/rewind/delete/fork, replacing ad-hoc session-global CatGod invalidation patches).
    6. MVU-aware 6-Table Memory Ledger (pass read-only `stat_data` context to sidecar backfill & inline protocol to avoid `@D1` stat/inventory duplication).
    7. Shared skin-agnostic UI building blocks (`renderers/theaterTurnBlocks.tsx`: `TheaterEmptyOpeningGuard`, `TheaterStatusDossierFooter`, paragraph+reader+CG helper) reused by both `GrimoirePageRenderer` and `TavernCompatRenderer`.
- **Affected surfaces**:
  - Rust Core: `crates/core/src/domain/stage/codex.rs`, `crates/core/src/service/performance/{prompt_assembler.rs, regex_engine.rs, cbs_macros.rs, memory_table.rs}`, `crates/core/src/runtime/theater/{models.rs, helpers.rs, turn_engine.rs, archive_io.rs, mod.rs, memory_ops.rs, tests.rs}`, `crates/core/src/runtime/{mod.rs, multimodal_engine.rs}`.
  - Web Frontend & Sandbox: `Web/src/UI/Theater/renderers/{theaterDisplayRegex.ts, theaterTurnPipeline.ts, theaterTurnBlocks.tsx, tavernCompatPipeline.ts, GrimoirePageRenderer.tsx, TavernCompatRenderer.tsx, TheaterCanvasStreamView.tsx}`, `Web/src/UI/Theater/{theaterRichText.ts, TheaterHtmlWidget.tsx, theaterReadingSegments.ts, TheaterWindow.tsx, TheaterManuscriptStage.tsx, TheaterCodexView.tsx}`, `Web/src/Sandbox/presetRuntime.ts`, `Web/src/Service/theaterApi.ts`.
- **Path/OS compatibility check**: Pure domain/runtime/UI refactoring using existing portable path helpers; no hard-coded paths or OS lock-in introduced.
- **Implementation steps**:
  1. Wave U1 (3 disjoint parallel workers): `unify-rust-contracts`, `unify-frontend-core`, `unify-memory-mvu`.
  2. Wave U2 (3 disjoint parallel workers): `unify-rust-pipeline`, `unify-web-renderers`, `unify-web-stage-wiring`.
  3. Wave U3 (1 independent verifier & deployer): run all 7 gates, sync Debug & Release to `Startup/`, verify SHA-256 `src == dst`, and record results here.
- **Verification**: All 7 suites (`elaina-core`, `elaina-tauri`, `elaina-companion-stage`, `npm run build`, `check-theater-stage.mjs`, `check-theater-compat-runtime.mjs`, `check-theater-corpus-compat.mjs`).
- **Real-run plan**: Unit tests across capabilities/card_vars/branch chat_metadata/plain-prose `display_text`, Node tests across all 9 presets, Playwright Scenarios A–M + 69-card corpus 0 violations, and exact Startup binary SHA-256 verification.
- **Startup sync plan**: Deploy both Debug and Release executables to `Startup/` after 7/7 gates pass.
- **Rollback/follow-up risks**: Keep thin re-export facades in `theaterRichText.ts` and `tavernCompatPipeline.ts` so all existing scripts/tests stay compatible; keep `heuristicStatusExtraction: false` and zero-iframe streaming invariants strictly intact for `tavern_compat`.

### Result Record: Tier 1 + Tier 2 Architecture Unification (Waves U1–U3)

- **Changed**:
  - Rust Core: `domain/stage/codex.rs` (`PresetPromptCapabilities` + `effective_capabilities()`), `service/performance/{prompt_assembler.rs, regex_engine.rs, cbs_macros.rs, memory_table.rs, mod.rs}` (single display-regex ownership: Rust `beats[].display_text` stays clean plain prose without commit-time `markdownOnly` mutation; removed `is_html_ui_regex_script`; replaced 9 behavioral `if preset.builtin` checks with `effective_capabilities()`; wired `card_vars` into `CbsRuntimeState` with `local -> card -> global` precedence; MVU-aware `build_memory_table_update_protocol_with_mvu` & `format_mvu_readonly_context_for_ledger`), `runtime/theater/{models.rs, helpers.rs, turn_engine.rs, archive_io.rs, mod.rs, memory_ops.rs, tests.rs}` (`TheaterStoryNode.chat_metadata` branch snapshots restored across select/rewind/delete/fork; `TheaterStoryNodeDiskRef` `stat_data` single-source persistence + projection hydration; `cardVars` in `prepare_turn`; MVU-aware sidecar backfill), `runtime/mod.rs` + `engine/multimodal_engine.rs` + `infra/loader/bootstrap.rs` (Companion TTS wired into shared `AudioSurfaceLease`).
  - Web & Sandbox: created `renderers/theaterDisplayRegex.ts` (single 512-entry cached ES2018 lookbehind-safe engine w/ `widgetPolicy: "strip" | "capture"`), `renderers/theaterTurnPipeline.ts` (`CanonicalTheaterTurn` IR, unified thinking/sparks/wrapper/streaming/speech/`readableParagraphs`), `renderers/theaterTurnBlocks.tsx` (shared `TheaterEmptyOpeningGuard`, `TheaterStatusDossierFooter`, `TheaterParagraphInlineMedia`); deleted dead `extractCardHtmlWidgets` from `TheaterHtmlWidget.tsx` (-176 LOC); slimmed `theaterRichText.ts`, `tavernCompatPipeline.ts` (1,271 -> 104 LOC), `GrimoirePageRenderer.tsx`, `TavernCompatRenderer.tsx`, `TheaterCanvasStreamView.tsx`, `theaterReadingSegments.ts` (net -1,983 LOC in owned files); wired `CanonicalTheaterTurn` in `TheaterWindow.tsx` & `TheaterManuscriptStage.tsx`, `PresetPromptCapabilities` 4-toggle UI in `TheaterCodexView.tsx` & `theaterApi.ts`, and `cardVars` in `presetRuntime.ts`.
- **Verified**: All 7 gates PASS — `elaina-core --lib` (653 passed, 0 failed), `elaina-tauri --lib` (47 passed), `elaina-companion-stage --lib` (27 passed), `npm --prefix E:\Elaina\elaina-rs\Web run build` (PASS, incl. `check:core-boundaries` 0 violations), `check-theater-stage.mjs` (PASS), `check-theater-compat-runtime.mjs` (PASS, Scenarios A–M, 141.6/700 KB gzip), `check-theater-corpus-compat.mjs` (PASS: 69 cards / 283 openings + 9 presets, 0 violations, 131/131 APIs).
- **Real-run result**: Verified via Rust unit/actor/snapshot suites, Node ESM smoke runs (`cardVars` precedence, unified regex/IR matrix), and headless Playwright verification; foreground desktop visual ergonomics remain for user interactive confirmation.
- **Startup sync result**: deployed — both `Startup\elaina-tauri-debug.exe` and `Startup\elaina-tauri.exe` synced and SHA-256 verified (`src == dst`).
- **Problems encountered**: Fixed one `check:core-boundaries` violation during Wave U1 by moving a `RuntimeConfig` actor test from `engine/multimodal_engine.rs` to `infra/loader/bootstrap.rs`; updated manual `ts.transpileModule` blocks in `Web/scripts/check-theater-stage.mjs` to resolve the new `renderers/theaterDisplayRegex.mjs` and `renderers/theaterTurnPipeline.mjs` modules without weakening assertions.
- **Remaining risks/follow-up**: Keep `tavern_compat` `heuristicStatusExtraction: false` and zero-iframe streaming invariants protected by `check-theater-stage.mjs` and `check-theater-corpus-compat.mjs`.
- **Commit**: not committed — `git` remains blocked by `dubious ownership` (`E:/Elaina` not in `C:/Users/20476/.gitconfig`).

---

## Update Plan: Unobstructed Left Folio Portrait Framing (`TheaterLeftFolio.tsx`)

- **Scope**: Remove all visual obstructions over the left folio character portrait: remove `rounded-t-[82px]` top-corner arch clipping, move the scene badge & height/fit/collapse buttons into a dedicated header bar above the image, move the character name/subline/guest avatars below the image (removing the bottom gradient mask completely), and default `portraitFit` to `"contain"` so full character artwork renders 100% unobstructed.
- **Affected surfaces**: `elaina-rs/Web/src/UI/Theater/TheaterLeftFolio.tsx`.
- **Path/OS compatibility check**: Pure CSS/TSX layout adjustment; no path or OS dependencies.
- **Implementation steps**: Update outer folio framing, move top/bottom overlays outside the portrait container, default `portraitFit` to `"contain"`, verify Web build & stage checks, and sync Debug/Release binaries to `Startup/`.
- **Verification**: `npm --prefix E:\Elaina\elaina-rs\Web run build` and `node E:\Elaina\elaina-rs\Web\scripts\check-theater-stage.mjs`.
- **Real-run plan**: Verify clean build + stage checks, deploy to `Startup/`, and await user visual confirmation.
- **Startup sync plan**: Deploy both Debug (`deploy-debug.ps1 -NoRestart -SkipWeb`) and Release (`cargo build -p elaina-tauri --release` -> atomic copy to `Startup\elaina-tauri.exe`).
- **Rollback/follow-up risks**: Single-component layout edit; easy to revert or adjust height presets if user prefers different proportions.

### Result Record: Unobstructed Left Folio Portrait Framing (`TheaterLeftFolio.tsx`)

- **Changed**: Updated `Web/src/UI/Theater/TheaterLeftFolio.tsx` to remove `rounded-t-[82px]` arch corner clipping and all top/bottom overlays over the character portrait; moved scene label and fit/height/collapse controls into a dedicated top bar above the frame and character nameplate/guest badges below the frame; switched static portraits in default `"原比"` mode to natural edge-to-edge sizing (`w-full h-auto max-h-[385px]`, eliminating left/right pillarbox blank bars and cropping); expanded fallback worldbook chips (6 -> 12) and added a compact recent-chapters quick-jump card when no MVU status or memory tables are populated.
- **Verified**: `npm --prefix E:\Elaina\elaina-rs\Web run build` (PASS) and `node E:\Elaina\elaina-rs\Web\scripts\check-theater-stage.mjs` (PASS).
- **Real-run result**: Build and stage checks passed; live foreground visual framing awaits user confirmation after relaunching from `Startup/`.
- **Startup sync result**: deployed — both `Startup\elaina-tauri-debug.exe` and `Startup\elaina-tauri.exe` synced and SHA-256 verified (`src == dst`).
- **Problems encountered**: Initial revision used `object-contain` inside fixed `h-[280px]`, producing left/right pillarbox bars; immediately replaced with `w-full h-auto` natural-ratio edge-to-edge layout.
- **Remaining risks/follow-up**: None blocking.
- **Commit**: not committed — `git` remains blocked by `dubious ownership`.

---

## Update Plan: TavernCompat `<summary>`/`<comment>` Leak Fix, Sandbox `parent.innerWidth` Shim & Dedicated Asset Classification Badges

- **Scope**:
  1. **TavernCompat `<summary>`/`<comment>` foldout guard** (`renderers/theaterTurnPipeline.ts`): when `effectiveHidePresetHtmlSkins` suppresses preset HTML skin regexes (e.g. `Meowssiah` on cards with own frontend UI like `Living With Slaves`), fold remaining standalone `<summary>` and `<comment>` blocks into collapsed lightweight static `<details>` widgets (`inlineWidgets`) instead of leaking raw summaries and author comments into story prose/TTS.
  2. **Sandbox virtual `parent` window shim** (`Web/src/Sandbox/host.ts`): forward viewport/layout APIs (`innerWidth`, `innerHeight`, `outerWidth`, `outerHeight`, `devicePixelRatio`, `matchMedia`, `requestAnimationFrame`, `cancelAnimationFrame`) on `virtualParentWindow` and broaden `rewriteLegacyParentDomScript` to rewrite bare `parent.window` / `parent.innerWidth` / `(parent && ...)` references (fixing `Living With Slaves` `悬浮球` cross-origin `SecurityError`).
  3. **Dedicated Preset / Worldbook / Global Regex classification badges, editable `scopeTag`/`tags`, and GVU Regex Linking**: add `scope_tag` & `tags` to `TheaterPreset` and `Worldbook` (`codex.rs`, `theaterApi.ts`), create single classifier `Web/src/UI/Theater/theaterAssetBadges.ts`, surface dedicated badges/filters/editable scope tags & one-click GVU linked global regex toggle in `TheaterCodexView.tsx` and `TheaterCatalogDrawer.tsx`.
- **Affected surfaces**: `crates/core/src/domain/stage/codex.rs`, `crates/core/src/service/performance/preset_importer.rs`, `crates/core/src/runtime/{theater_bridge.rs, theater/mod.rs, theater/memory_ops.rs}`, `crates/core/src/service/asset_updater.rs`, `Web/src/Sandbox/host.ts`, `Web/src/Service/theaterApi.ts`, `Web/src/UI/Theater/{theaterAssetBadges.ts, renderers/theaterTurnPipeline.ts, TheaterCodexView.tsx, overlays/TheaterCatalogDrawer.tsx}`.
- **Path/OS compatibility check**: Pure domain/UI/sandbox logic; no hard-coded paths or OS lock-in.
- **Implementation steps**: Update Rust structs & literals -> create `theaterAssetBadges.ts` -> patch `theaterTurnPipeline.ts` & `host.ts` -> wire Codex & CatalogDrawer UI -> run Rust + Web + Playwright + 69-card corpus gates -> sync Debug & Release to `Startup/`.
- **Verification**: `elaina-core --lib`, `npm --prefix E:\Elaina\elaina-rs\Web run build`, `check-theater-stage.mjs`, `check-theater-compat-runtime.mjs`, `check-theater-corpus-compat.mjs`.
- **Real-run plan**: Verify via unit/build/Playwright/69-card corpus gates (incl. `Living With Slaves` + `Meowssiah` hidden-skin scenario) and SHA-256 Startup deploy.
- **Startup sync plan**: Deploy both Debug (`deploy-debug.ps1 -NoRestart -SkipWeb`) and Release (`cargo build -p elaina-tauri --release` -> atomic copy to `Startup\elaina-tauri.exe`).
- **Rollback/follow-up risks**: Serde fields use `#[serde(default, skip_serializing_if = ...)]` so existing disk JSONs stay 100% compatible.

### Result Record: TavernCompat `<summary>`/`<comment>` Leak Fix, Sandbox `parent.innerWidth` Shim & Dedicated Asset Classification Badges

- **Changed**:
  - `Web/src/UI/Theater/renderers/theaterTurnPipeline.ts`: folded standalone un-consumed preset `<summary>...</summary>` (outside `<details>`) and `<comment>...</comment>` blocks into collapsed lightweight static `<details class="elaina-preset-fold">` widgets (`inlineWidgets`) in `tavern_compat` finalized turns, preventing prose/TTS leakage when `effectiveHidePresetHtmlSkins` hides preset HTML skins.
  - `Web/src/Sandbox/host.ts`: added `sessionStorage`, viewport metrics (`innerWidth`/`innerHeight`/`outerWidth`/`outerHeight`/`devicePixelRatio`/`scrollX`/`scrollY`/`screen`), `navigator`/`location`/`matchMedia`/`requestAnimationFrame`/`cancelAnimationFrame`/`MutationObserver`/`ResizeObserver` to `virtualParentWindow`, and broadened `rewriteLegacyParentDomScript` to rewrite bare `parent.<prop>`, `(parent && ...)`, and `top.<prop>` references (fixes `Living With Slaves` `悬浮球` cross-origin `SecurityError`).
  - `crates/core/src/domain/stage/codex.rs` (+ 6 struct literal sites) & `Web/src/Service/theaterApi.ts`: added backward-compatible `scope_tag`/`tags` fields on `TheaterPreset` and `Worldbook`; created `Web/src/UI/Theater/theaterAssetBadges.ts` and wired dedicated badges, category filters, editable `scopeTag` with quick chips, GVU linked global regex 1-click toggle, and global regex attribution badges into `TheaterCodexView.tsx`, `TheaterCatalogDrawer.tsx`, and dark-mode contrast overrides in `TheaterFolio.css`.
- **Verified**: `cargo test -p elaina-core --lib -- --skip infra::database::postgres` (653 passed, 0 failed), `npm --prefix E:\Elaina\elaina-rs\Web run build` (PASS, incl. `tsc` + all 13 `check:*` gates + `vite build`), `check-theater-stage.mjs` (PASS), `check-theater-compat-runtime.mjs` (PASS, Scenarios A–M, 141.6/700 KB gzip), `check-theater-corpus-compat.mjs` (PASS: 69 cards / 283 openings + 9 presets, 0 violations, 131/131 APIs), and targeted Node verification covering standalone `<summary>`/`<comment>` folding (while preserving native `<details><summary>`), bare `parent.window`/`parent.innerWidth` rewriting, and classification across all 9 local presets / 8 worldbooks / 4 global GVU regexes.
- **Real-run result**: Automated unit, Playwright runtime, 69-card corpus, and targeted local-disk checks passed; live desktop visual confirmation in `Living With Slaves` and Codex awaits user relaunch from `Startup/`.
- **Startup sync result**: deployed — Debug `Startup\elaina-tauri-debug.exe` (`412BB962C8B7429645F4000E43A400BAD628A1A422F66A36ABFAA9EC214CB572`) and Release `Startup\elaina-tauri.exe` (`F34AC94D6E0325E4A30835C017657A55C71E4AF97CFA56720E02B9B01758E4AB`), both SHA-256 verified (`src == dst`).
- **Problems encountered**: Playwright dark Codex contrast gate caught renamed `✦ SPreset` / `工具 1` labels and new amber/emerald badge backgrounds; aligned badge labels and added dark-mode `.theater-subpanel` background overrides for `bg-[#FBF1...]` and `bg-[#EAF5...]` in `TheaterFolio.css`.
- **Remaining risks/follow-up**: None blocking.
- **Commit**: not committed — `git` remains blocked by `dubious ownership`.

---

## Update Plan: Systemic Sandbox Viewport/Modal Fixes, Dark-Card Detection, Host-Script Openers & Cover Import Robustness

- **Scope**:
  1. **Fix `100vh` + `min-height` sandbox iframe collapse (`云港市恋爱日记`)**: stop clobbering card-declared pixel `min-height` on `#elaina-sandbox-root > *` in `Web/src/Sandbox/host.ts`; rewrite non-keyframe `100vh`/`100dvh`/`100svh` in card `<style>` blocks to `var(--elaina-stage-vh, 680px)` driven by host visible stage height (`TheaterHtmlWidget.tsx` -> `elaina_sandbox_visible_viewport.stageHeight`), eliminating both 160px collapse and ResizeObserver growth loops; ensure wide-modal viewer gives full-viewport widgets comfortable height (`TavernCompatRenderer.tsx`).
  2. **Fix fixed-position modal clipping & double scrollbars (`蒸汽都市的侦探少女` `剧情总览`)**: update `ensurePinnedOverlayStyle()` in `host.ts` to cap direct children of pinned overlays to `calc(var(--elaina-overlay-h, 100%) - 24px)` with `align-items: safe center`, and skip passive `pointer-events: none` decorative layers (e.g. `云霓素心传` petals) in `createFixedOverlayPinner`.
  3. **Fix dark-card adaptive theme misclassification (`蒸汽都市的侦探少女`, `和学妹换身之后`)**: upgrade `Web/src/UI/Theater/cardAccentExtractor.ts` to resolve local CSS custom properties, recognize custom-prefixed root/wrap container selectors (`.gf-root`, `.sc-wrap`, etc.), exclude button/bar/badge/progress/tab-active decorative backgrounds from background-lightness voting, and factor in light container text alongside dark container surfaces.
  4. **Native sandbox mounting for host-script opening launchers (`[[GF_OPENING]]` in `蒸汽都市的侦探少女`)**: detect marker-driven `tavernHelperScripts` openers in `openingGreetings.ts`, classify them as `interactive_launcher`, and mount a visible sandboxed opening widget containing `#chat > .mes[mesid="0"] > .mes_text` + the matched script (`TheaterSessionScriptHost.tsx` + `TheaterWindow.tsx`).
  5. **Robust PNG/cover extraction on import + one-click cover setter (`淫符控仙录`)**: extend `crates/core/src/service/performance/chara_card.rs` to decode `data:image/...;base64,...` avatars on JSON/CHARX cards and accept bare relative/root cover paths inside `.charx`; add a quick `换封面` button on the bookshelf inspector in `TheaterCatalogDrawer.tsx`.
- **Affected surfaces**: `Web/src/Sandbox/{types.ts, host.ts}`, `Web/src/UI/Theater/{TheaterHtmlWidget.tsx, cardAccentExtractor.ts, openingGreetings.ts, TheaterSessionScriptHost.tsx, TheaterWindow.tsx, renderers/TavernCompatRenderer.tsx, overlays/TheaterCatalogDrawer.tsx}`, `crates/core/src/service/performance/chara_card.rs`.
- **Path/OS compatibility check**: Pure CSS/DOM/sandbox and pure-Rust ZIP/base64 decoding; zero OS lock-in.
- **Implementation steps**: Patch `Sandbox/{types,host}.ts` & `TheaterHtmlWidget.tsx` & `TavernCompatRenderer.tsx` -> upgrade `cardAccentExtractor.ts` -> add host-script opener support in `openingGreetings.ts` / `TheaterSessionScriptHost.tsx` / `TheaterWindow.tsx` -> upgrade `chara_card.rs` & `TheaterCatalogDrawer.tsx` -> verify across all 73 local cards, Rust tests, Web build, Playwright runtime, and corpus checks -> sync Debug & Release to `Startup/`.
- **Verification**: `cargo test -p elaina-core --lib`, `npm --prefix E:\Elaina\elaina-rs\Web run build`, `check-theater-stage.mjs`, `check-theater-compat-runtime.mjs`, `check-theater-corpus-compat.mjs`, plus targeted checks on all 5 reported cards (`云港市恋爱日记`, `云霓素心传`, `和学妹换身之后`, `蒸汽都市的侦探少女`, and `.charx`/JSON cover decoding).
- **Real-run plan**: Verify via unit, Playwright, 73-card corpus, and targeted DOM/CSS/classifier checks, then deploy Debug & Release to `Startup/` for live foreground visual verification.
- **Startup sync plan**: Deploy both Debug (`deploy-debug.ps1 -NoRestart -SkipWeb`) and Release (`cargo build -p elaina-tauri --release` -> atomic swap into `Startup\elaina-tauri.exe`) with SHA-256 verification.
- **Rollback/follow-up risks**: Verify dark/light detection across all 73 local cards so light cards (`云港市恋爱日记`, etc.) remain light while dark cards (`蒸汽都市的侦探少女`, `和学妹换身之后`, `Living With Slaves`, etc.) resolve dark.

### Result Record: Systemic Sandbox Viewport/Modal Fixes, Dark-Card Detection, Host-Script Openers & Cover Import Robustness

- **Changed**:
  - `Web/src/Sandbox/{types.ts, host.ts}`, `Web/src/UI/Theater/TheaterHtmlWidget.tsx`, `Web/src/UI/Theater/renderers/TavernCompatRenderer.tsx`: removed the destructive `#elaina-sandbox-root > * { min-height: 0 !important }` clamp that collapsed `100vh` + pixel `min-height` opening cards (`云港市恋爱日记`) to 160px; added `rewriteViewportHeightUnitsInCss` (preserving `@keyframes`) rewriting `100vh`/`100dvh`/`100svh`/`100lvh` to host-driven `--elaina-stage-vh` (`stageHeight` via `elaina_sandbox_visible_viewport`); upgraded `ensurePinnedOverlayStyle` with `align-items: safe center` and `[data-elaina-pinned-overlay] > * { max-height: calc(var(--elaina-overlay-h, 100%) - 24px) }` (fixing `蒸汽都市的侦探少女` `剧情总览` modal clipping & double scrollbars) while skipping passive `pointer-events: none` decorative layers (`云霓素心传` petals); raised wide-modal widget `minHeight` to `560px`.
  - `Web/src/UI/Theater/cardAccentExtractor.ts`: resolved local CSS custom properties, broadened container root/wrap selectors (`.gf-root`, `.sc-wrap`, etc.), excluded button/tab/progress/sticker decorative backgrounds from background-lightness voting, and factored in light container text alongside dark container surfaces (`darkCards` across the 73-card corpus rose from 14 -> 22, accurately turning `蒸汽都市的侦探少女` and `和学妹换身之后` dark while keeping `云港市恋爱日记` light).
  - `Web/src/UI/Theater/{openingGreetings.ts, TheaterSessionScriptHost.tsx, TheaterWindow.tsx}`: added `findMatchingHostOpeningScript` + `buildHostOpeningScriptWidgetHtml` so host-DOM script opening markers (`[[GF_OPENING]]` -> `灰雾开局选角器`) classify as `interactive_launcher` and mount visibly inside an isolated sandbox iframe containing `#chat > .mes[mesid="0"] > .mes_text`.
  - `crates/core/src/service/performance/chara_card.rs` & `Web/src/UI/Theater/overlays/TheaterCatalogDrawer.tsx`: added `data:image/...;base64,...` avatar decoding for JSON/CHARX imports, bare relative/root cover image discovery in `.charx`, a regression unit test, and a one-click `补封面 / 换封面` button on the bookshelf inspector.
- **Verified**: `cargo test -p elaina-core --lib -- --skip infra::database::postgres` (654 passed, 0 failed), `npm --prefix E:\Elaina\elaina-rs\Web run build` (PASS, incl. `tsc` + 13 gates + `vite build`), `check-theater-stage.mjs` (PASS), `check-theater-corpus-compat.mjs` (PASS: 73 cards / 329 openings + 9 presets, 0 violations, `darkCards=22`, 136/136 APIs), `check-theater-compat-runtime.mjs` (PASS, Scenarios A–M, 141.6/700 KB gzip), and targeted verification on `蒸汽都市的侦探少女`, `和学妹换身之后`, `云港市恋爱日记`, and `云霓素心传`.
- **Real-run result**: Automated unit, Playwright runtime, 73-card corpus, and targeted card checks all passed; live visual confirmation in the desktop window awaits user relaunch from `Startup/`.
- **Startup sync result**: deployed — Debug `Startup\elaina-tauri-debug.exe` (`E83BA0823C306399BE4CCECA32CEC50D34BA49A0B6605A771827C93F5F823A2D`) and Release `Startup\elaina-tauri.exe` (`F04C6ECEB6F3A7D28B0490B81D9CDC146F37AD24F9C68BBB9D0F4AC50AFE901B`), both SHA-256 verified (`src == dst`).
- **Problems encountered**: Fixed one missing `use base64::Engine;` in `chara_card.rs` and aligned `transformSessionScriptForScopedAsync` name in `TheaterSessionScriptHost.tsx`.
- **Remaining risks/follow-up**: External expired Discord CDN attachments inside `云霓素心传` (`cdn.discordapp.com/attachments/...`) remain expired upstream and cannot be recovered by the local proxy.
- **Commit**: not committed — `git` remains blocked by `dubious ownership`.

---

## Update Plan: Systemic Sandbox JS/ESM/Vendor Fixes, `/ruby` & Worldbook Bridge Parity, Host-Script Status Bars, New Cards/Presets Audit & Auto-Update Discovery

- **Scope**:
  1. **Rust `/ruby` Slash Command & Worldbook Lifecycle Parity** (`slash_engine.rs`, `theater_bridge.rs`, `persona_analyzer.rs`): implement `SlashCommandKind::Ruby` (`read`, `write`, `run`, `reload`, `RPC~read/write`) across branch persona entries, mounted worldbooks, and embedded `card.lorebook`; add `create_worldbook`, `rebind_chat_worldbook`, `get_chat_worldbook_name` to `bridge_lorebook_batch`; match `card.linked_worldbooks` alongside `card.name` when resolving embedded lorebooks; upsert newly added entries in `set_entries`.
  2. **Sandbox JS/ESM Rewrite, `atob` Vendor Detection & Viewport/Overlay Polish** (`Sandbox/host.ts`, `Sandbox/vendorLoader.ts`): mask strings/templates/regexes/comments in `rewriteLegacyParentDomScript` and guard parameter/arrow/catch/destructuring `parent` bindings with a strict Window/ST property allowlist; fix `hasTopLevelEsmSyntax` for minified ESM; add `getLiveMountRoot()` + `document.body` `MutationObserver` so `document.body.innerHTML = ...` widgets never trip the circuit breaker; decode `atob(...)` payloads in `detectRequiredVendors`; generalize `rewriteViewportHeightUnitsInCss` + inline styles for any `<N>(?:d|s|l)?vh`; respect author `onerror` hidden images without noisy warning bars.
  3. **TavernHelper Bridge API Parity** (`Sandbox/tavernBridge.ts`, `TheaterHtmlWidget.tsx`): add `registerMacroLike`/`unregisterMacroLike`, `registerMacro`/`unregisterMacro`, `Mvu.events.COMMAND_PARSED`, `registerVariableSchema`, `initializeGlobal`, `setVar`, `createWorldbook`/`deleteWorldbook`/`createOrReplaceWorldbook`/`rebindChatWorldbook`/`rebindCharWorldbooks`/`getChatWorldbookName`/`getGlobalWorldbookNames`, `setAudioSettings`/`getAudioSettings`, `TavernHelper.getContext`/`saveMetadata`/`getModelList`, `SillyTavern.getContext().triggerSlash`/`sendMessage`, `'latest'`/`'current'` scope support, and `linkedNames[0]` embedded lorebook naming.
  4. **Renderer, Display Regex & Host-Script Status Bars** (`TheaterSessionScriptHost.tsx`, `openingGreetings.ts`, `renderers/theaterDisplayRegex.ts`, `TheaterWindow.tsx`, `renderers/theaterRenderPrimitives.tsx`): fix minified/consecutive ESM transforms and add `zod/v4/core` + `klona` offline shims; stop expanding `$'`/`` $` `` and preserve literal `$&` inside `<script>` blocks; preserve prose on prose-capturing status regexes; unwrap `<ui>```html...```</ui>`; hoist `<style>` from static light HTML widgets into `sharedStyles`; promote host-DOM status bar `tavernHelperScripts` into `statusWidgets`; group dense MVU fallback status fields.
  5. **New Cards/Presets Audit & Auto-Update Discovery/Subscription Binding** (`asset_updater.rs`, `chara_card.rs`, `TheaterUpdatesPanel.tsx`, `TheaterCodexView.tsx`, `Web/scripts/check-theater-corpus-compat.mjs`): audit all newly imported cards & presets, expand auto-update URL discovery & one-click/automatic subscription binding for cards/presets with declared update endpoints, and extend the corpus regression gate to syntax-check all card scripts & widgets.
- **Affected surfaces**: `crates/core/src/service/performance/{slash_engine.rs, chara_card.rs, asset_updater.rs}`, `crates/core/src/runtime/{theater_bridge.rs, theater/persona_analyzer.rs, theater/mod.rs}`, `Web/src/Sandbox/{host.ts, vendorLoader.ts, tavernBridge.ts}`, `Web/src/UI/Theater/{TheaterHtmlWidget.tsx, TheaterSessionScriptHost.tsx, openingGreetings.ts, TheaterWindow.tsx, TheaterUpdatesPanel.tsx, renderers/theaterDisplayRegex.ts, renderers/theaterRenderPrimitives.tsx}`, `Web/scripts/check-theater-corpus-compat.mjs`.
- **Path/OS compatibility check**: Pure Rust/TypeScript sandbox, bridge, and HTTP metadata logic; no OS-specific assumptions.
- **Implementation steps**: Parallel Wave 1 across 4 disjoint implementation modules + 1 read-only scout for new cards/presets & auto-update -> Wave 2 auto-update & new-card/preset remediation + corpus JS syntax gate -> Wave 3 full Rust/Web/Playwright/corpus verification + Debug & Release Startup sync.
- **Verification**: `cargo test -p elaina-core --lib`, `cargo test -p elaina-tauri --lib`, `npm --prefix E:\Elaina\elaina-rs\Web run build`, `check-theater-stage.mjs`, `check-theater-compat-runtime.mjs`, `check-theater-corpus-compat.mjs` (upgraded with full-corpus JS syntax & ESM checks).
- **Real-run plan**: Verify via unit tests, Playwright runtime suite, full-corpus automated JS/ESM/rendering gate, and SHA-256 verified Debug + Release deployment to `Startup/`.
- **Startup sync plan**: Deploy both Debug (`deploy-debug.ps1 -NoRestart -SkipWeb`) and Release (`cargo build -p elaina-tauri --release` -> atomic copy to `Startup\elaina-tauri.exe`).
- **Rollback/follow-up risks**: Auto-update subscription binding must only register verified HTTPS update endpoints (strict SSRF/host guard in `asset_updater.rs`) and never overwrite user-edited cards silently without explicit update confirmation.

### Result Record: Systemic Sandbox JS/ESM/Vendor Fixes, `/ruby` & Worldbook Bridge Parity, Auto-Update Discovery, PNG Tolerance & Virtual Parent DOM Proxy

- **Changed**:
  - **Wave 1 (`#222`–`#224`, `#229`)**:
    - Rust `/ruby` & worldbook bridge (`crates/core/src/service/performance/slash_engine.rs`, `crates/core/src/runtime/theater_bridge.rs`, `crates/core/src/runtime/theater/persona_analyzer.rs`): implemented `SlashCommandKind::Ruby` (`read`/`write`/`run`/`reload`/`RPC~read`/`RPC~write`) over branch persona dossiers, mounted worldbooks, and embedded `card.lorebook`; added `create_worldbook`, `delete_worldbook`, `rebind_chat_worldbook`, `rebind_char_worldbooks`, and `get_chat_worldbook_name` to `bridge_lorebook_batch`; added `card.linked_worldbooks` embedded fallback and `set_entries` upsert semantics.
    - Sandbox host, vendor loader & bridge (`Web/src/Sandbox/{host.ts, vendorLoader.ts, tavernBridge.ts}`, `Web/src/UI/Theater/TheaterHtmlWidget.tsx`): masked literals/regex/comments in `rewriteLegacyParentDomScript` with local-binding guards and `window.parent` fast-path fixes; fixed minified ESM detection in `hasTopLevelEsmSyntax`; added `getLiveMountRoot()` + `document.body` `MutationObserver`; added `atob(...)` vendor decoding in `detectRequiredVendors`; generalized viewport `vh`/`dvh`/`svh`/`lvh` rewriting and quiet author `onerror` handling; added `registerMacroLike`/`registerMacro`, `Mvu.events.COMMAND_PARSED`, `registerVariableSchema`, `initializeGlobal`, `setVar`, `'latest'`/`'current'` scope resolution, worldbook lifecycle APIs, `setAudioSettings`/`getAudioSettings`, `TavernHelper.{getContext,saveMetadata,getModelList}`, `SillyTavern.getContext().{triggerSlash,sendMessage}`, and `linkedNames[0]` embedded lorebook naming.
    - Renderer & host-script status bars (`Web/src/UI/Theater/{TheaterSessionScriptHost.tsx, openingGreetings.ts, TheaterWindow.tsx, renderers/theaterDisplayRegex.ts, renderers/theaterRenderPrimitives.tsx}`): fixed minified/chained ESM transforms and added `zod/v4/core` + `klona` offline shims; prevented `$'`/`` $` `` expansion and preserved literal `$&` inside `<script>` tags; preserved prose on prose-capturing status regexes; unwrapped `<ui>```html...```</ui>`; hoisted static light-HTML `<style>` into `sharedStyles`; promoted matching host-DOM status scripts into `statusWidgets`; added entity-grouped collapsible sub-cards in `TheaterStatusCard`.
  - **Wave 2 (`#235`–`#238`)**:
    - CBS macros & plugin slash commands (`crates/core/src/service/performance/{cbs_macros.rs, slash_engine.rs}`, `crates/core/src/runtime/theater_bridge.rs`): added space/single-colon/double-colon `{{roll ...}}` with modifiers, `{{lastGenerationType}}`, and stray `{{else}}`/`{{/if}}` cleanup; added bounded `/profile`, `/qr`, `/bgm`/`/music`, `/inject`/`/flushinject`, and `/del`/`/cut` handlers with session-scoped ephemeral prompt injections.
    - Web plugin/ESM shims & SPreset guard (`Web/src/Sandbox/{tavernBridge.ts, host.ts, presetRuntime.ts}`, `Web/src/UI/Theater/TheaterSessionScriptHost.tsx`): added `localStorage`-backed `extensionSettings`/`powerUserSettings`/`chatMetadata`, `connectionManager` active profile seeding, `SlashCommandParser`/`registerSlashCommand`/`QuickReply`, `updateScriptButtonsWith`, `injectPrompts`/`uninjectPrompts`, offline ESM shims + dynamic `<script type="module">` hook (`pinia`, `async-wait-until`, `vue`, `zod`/`zod/v4/core`, `klona`, `/scripts/extensions.js`, `/script.js`), and SPreset `forcedPostProcessing` empty-mode no-op guard.
    - Auto-update discovery & corpus gate (`crates/core/src/domain/stage/codex.rs`, `crates/core/src/service/performance/{preset_importer.rs, chara_card.rs, asset_updater.rs}`, `crates/core/src/runtime/{theater_updater.rs, theater/dispatch.rs}`, `Web/src/Service/theaterApi.ts`, `Web/src/UI/Theater/TheaterUpdatesPanel.tsx`, `Web/scripts/{check-theater-corpus-compat.mjs, check-theater-stage.mjs}`): added preset `version`/`sourceUpdateUrl` metadata, flexible manifest parsing (`file`, array/string `changelog`), `"theater_discover_update_sources"` endpoint, one-click subscription binding + read-only reference links + 6h throttled silent auto-check UI, and permanent corpus Invariants #10 & #11.
  - **Post-Wave Fixes (`#265`–`#267`)**:
    - PNG container tolerance (`crates/core/src/infra/loader/character_card.rs`, `crates/core/src/service/performance/chara_card.rs`): replaced strict `chara`/`ccv3` keyword-vs-spec rejection with SillyTavern-compatible `ccv3`-preferred + `chara` fallback, cross-spec V1/V2/V3 normalization, and BOM/whitespace/unpadded-base64 decoding while retaining all security/size/CRC checks.
    - Discovery refiner (`crates/core/src/service/performance/asset_updater.rs`, `crates/core/src/runtime/theater_updater.rs`): suppressed bundled-JS vendor false positives (`肉炉鼎` 20 -> 0, `家规` 1 -> 0), detected 4 missed remote endpoints (`cdn.poem-of-destiny.com`, `pages.dev` portrait version manifests, active workshop `workers.dev`/`supabase.co`), surfaced 5 Discord release threads (`discord.com/channels/<guild>/<channel>`) as read-only references, and added `worldbooks` + `version.json`/`gitgud.io`/`gitee.com` support (live 111-asset audit: 18 hits = 1 Direct + 17 Reference, 0 false positives).
    - Full `virtualParentDoc` / `virtualParentWindow` Proxy & 11-card `#81`–`#91` fixes (`Web/src/Sandbox/{host.ts, tavernBridge.ts}`, `Web/src/UI/Theater/{TheaterSessionScriptHost.tsx, renderers/theaterDisplayRegex.ts}`, `Web/scripts/{check-theater-corpus-compat.mjs, check-theater-compat-runtime.mjs}`): replaced the 3-method `virtualParentDoc` stub with a transparent `Document` `Proxy` (fixing `TypeError: doc.createElement is not a function`), decoded HTML-encoded JS operators in fenced `<script>` blocks, added `birpc` offline no-op shim, added predicate-based `deleteLorebookEntries`/`deleteWorldbookEntries`, added `WORLD_INFO_ACTIVATED`, and added corpus Fixtures 8–9 + Playwright Scenario N.
- **Verified**:
  - `cargo test -p elaina-core --lib -- --skip infra::database::postgres`: **PASS** (`672 passed; 0 failed; 9 ignored; 9 filtered out; 3.87s`).
  - `cargo test -p elaina-tauri --lib`: **PASS** (`47 passed; 0 failed; 0.07s`).
  - `npm --prefix E:\Elaina\elaina-rs\Web run build` (`tsc`, all 14 repository checks, `vite build`) & `node E:\Elaina\elaina-rs\Web\scripts\check-theater-stage.mjs`: **PASS** (verified in `#267` against final Web sources).
  - `node E:\Elaina\elaina-rs\Web\scripts\check-theater-corpus-compat.mjs`: **PASS** (**9/9 synthetic fixtures**, **91 cards / 417 openings / 9 presets**, **11/11 invariants with 0 failures**; Invariant #10 `sessionScriptsChecked=137`, Invariant #11 `inlineScriptsChecked=271`, `atobWidgetsChecked=3`, Static Script API audit `covered=145`).
  - `node E:\Elaina\elaina-rs\Web\scripts\check-theater-compat-runtime.mjs`: **PASS** (unit + vendor gzip budget `141.6 KB / 700 KB` + headless Chromium Playwright **Scenarios A–N**).
  - `node E:\Elaina\elaina-rs\scripts\check-doc-links.mjs`: **PASS**.
- **Real-run result**: All deterministic Rust unit tests, Web build gates, full 91-card corpus JS/ESM/vendor invariants, and headless Chromium Playwright Scenarios A–N passed. Live interactive LLM `/ruby run` turns, live GitHub/external auto-update network fetches, and foreground WebView2 visual ergonomics remain unverified until user launch from `Startup/`.
- **Startup sync result**: deployed (app not launched) —
  - Debug: `Startup\elaina-tauri-debug.exe` (`64.8 MB`, via `deploy-debug.ps1 -NoRestart -SkipWeb`, previous kept as `Startup\.backup\elaina-tauri-debug.previous.exe`), SHA-256 verified (`target == Startup`): `59B335D02080E3FE6B6FCBB46DBE735B3AE610FCA25A9E097C0CE5D7C41CB544`.
  - Release: `Startup\elaina-tauri.exe` (`34.4 MB`, `cargo build -p elaina-tauri --release` + atomic `.tmp` deploy, previous backed up to `Startup\.backup\elaina-tauri.previous.exe`), SHA-256 verified (`target == Startup`): `AEC6665E0442BC94C82938E2E99B010DDAF21B5EA0C17006CB054F8ECCE8EE37`.
- **Problems encountered**:
  - Wave 3 caught two integration regressions before deploy, both fixed and re-verified: `check-theater-stage.mjs` missing `dispatchProtocolPayload` in its `commandBus.mjs` stub (`#248`), and `rewriteLegacyParentDomScript` fast-path regex `/(?<![.\w$])(?:parent|top)\b/` short-circuiting scripts referencing only `window.parent` (`#249`).
  - Pre-existing `crates/tauri/build.rs:72` invokes `npm.cmd` when `Web/dist` is stale, which fails on `mise` environments exposing `npm.exe`; building `Web/dist` first via `npm --prefix Web run build` avoids it.
- **Remaining risks/follow-up**:
  - When future `Direct` worldbook update sources appear, `Web/src/Service/theaterApi.ts` (`TheaterDiscoveredUpdateSource.assetKind`) and `TheaterUpdatesPanel.tsx` (`buildSubscriptionForDiscovered`/`isDiscoveredSourceSubscribed`) should extend `"card" | "preset"` to include `"worldbook"` (0 hits across current 8 worldbooks).
  - Pre-existing `crates/tauri/build.rs:72` `npm.cmd` vs `npm.exe` lookup on `mise` Windows setups remains a non-blocking dev-ergonomics follow-up.
- **Commit**: not committed — `git` remains blocked by `dubious ownership` (`fatal: detected dubious ownership in repository at 'E:/Elaina'`).
