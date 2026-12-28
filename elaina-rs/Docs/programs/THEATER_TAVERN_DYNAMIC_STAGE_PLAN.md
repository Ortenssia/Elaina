# Theater Tavern Card Compatibility & Dynamic Stage Refactoring Plan

**Status**: Historical wave log archived (2026-12-29); core contract consolidated into [THEATER_ARCHITECTURE.md](../reference/THEATER_ARCHITECTURE.md).
**Aligned With**: [GALGAME_NATIVE_STAGE_AND_VOICE_ARCHITECTURE_PLAN.md](../archive/GALGAME_NATIVE_STAGE_AND_VOICE_ARCHITECTURE_PLAN.md) and [ENGINEERING_GUIDE.md](../ENGINEERING_GUIDE.md).

## Scope

Upgrade Surface B (Multimodal Visual Novel RP Theater) inside `elaina-rs` without bundling external SillyTavern code or Node runtime processes:

1. **Protocol-Only Tavern Card V2/V3/`.charx`, Lorebook & CBS Macro Engine (`crates/core`)**:
   - Extend `CharacterCard`, `LorebookEntry`, and `VoiceBinding` with `post_history_instructions`, `alternate_greetings`, `use_regex`, `scan_depth`, `extensions`, and `ref_audio_path`.
   - Support regex keys and `scan_depth`-windowed history scanning in `domain/stage/lorebook.rs` and `service/performance/lorebook_retriever.rs`.
   - Implement pure-Rust single-pass `expand_cbs_macros` (`{{char}}`, `{{user}}`, `{{pick::...}}`, `{{random::...}}`, `{{roll:NdM}}`, comments) in `service/performance/cbs_macros.rs`.
   - Unify card decoding (`infra/loader/character_card` + `service/performance/chara_card.rs`) for PNG `tEXt`/`zTXt`/`iTXt`, JPEG EXIF, WebP, JSON, and hardened pure-Rust `.charx` (ZIP) unpacking for `card.json` and embedded expression sprites.
2. **Non-Blocking Streaming `send_turn`, Empty-Stage Scene Compiler & Multi-Speaker TTS Override (`crates/core`)**:
   - `service/performance/scene_compiler.rs` handles 0 ms weather/atmosphere inference, environment-probe scene fallback, uninhabited backdrop prompt compilation, and opening speech cleanup.
   - `service/speech/tts.rs` supports validated `ref_audio_path` overrides confined to project `Data/`, `Characters/`, or `Voice/`.
   - `crates/core/src/runtime/theater/` streams `StageBeat` / `ObjectEvent` deltas, manages background backdrop/CG tasks, updates per-card `VoiceBinding`, and coordinates `AudioSurfaceLease`.
3. **Dynamic Theater Frontend Stage, Three-Mode Sprites & Multi-Speaker Voice Routing (`Web/`)**:
   - `Web/src/Service/{commandBus.ts,theaterApi.ts}` protocol bindings.
   - `Web/src/UI/Theater/BackdropStage.tsx` dual-buffer image cross-fade, camera parallax, and ambient weather particles.
   - `Web/src/UI/Theater/TheaterWindow.tsx` and modular renderers/overlays subscribing to `runtime.theater` events, driving three-mode portraits, lip-sync, and dual-pipeline card rendering.

## Affected Surfaces

- `elaina-rs/crates/core/src/domain/stage/{character,lorebook}.rs`
- `elaina-rs/crates/core/src/service/performance/{mod,chara_card,cbs_macros,lorebook_retriever,scene_compiler}.rs`
- `elaina-rs/crates/core/src/service/speech/tts.rs`
- `elaina-rs/crates/core/src/runtime/theater/**`
- `elaina-rs/Web/src/Service/{commandBus,theaterApi}.ts`
- `elaina-rs/Web/src/UI/Theater/**`
- `elaina-rs/Web/scripts/check-theater-stage.mjs`

## Path/OS Compatibility Check

- All extracted card avatars (`Data/Theater/Avatars/`) and `.charx` sprite assets (`Data/Theater/Assets/{card_id}/`) resolve relative to the runtime project root.
- `.charx` archive extraction validates archive size, entry count, per-entry uncompressed size, CRC32 integrity, image extensions, and rejects path traversal (`..`, drive letters, NUL bytes).
- `TtsService` `ref_audio_path` overrides canonicalize and restrict paths to `Data/`, `Characters/`, or `Voice/` under the project root.

## Scope Discipline & Follow-Up Ownership

All completed waves from 2026-12-05 through 2026-12-26 have been archived verbatim. Do not append unrelated Companion, TTS, or infrastructure records here; log new work under its owning active program (see [STATUS.md](../STATUS.md#active-programs) and [THEATER_AUDIT_REMEDIATION_PLAN.md](./THEATER_AUDIT_REMEDIATION_PLAN.md)).

## Execution History

- Full verbatim execution history (initial stage refactor plus 60+ completed compatibility, rendering, sandbox, media, and polish waves): [archive/THEATER_TAVERN_DYNAMIC_STAGE_HISTORY.md](../archive/THEATER_TAVERN_DYNAMIC_STAGE_HISTORY.md).
- Current durable subsystem contract: [reference/THEATER_ARCHITECTURE.md](../reference/THEATER_ARCHITECTURE.md).
