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
