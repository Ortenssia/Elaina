# Galgame Stage, Prompt Prefix Cache & Native Split-Graph TTS Architecture Plan

**Status**: Implemented (Architecture Ready; Live GPU/ONNX Weights Pending Training Completion, 2026-12-04).
**Aligned With**: [BREATHING_COMPANION_REDESIGN_PLAN.md](../programs/BREATHING_COMPANION_REDESIGN_PLAN.md) and [SBV2_RP_V4_UPGRADE_PLAN.md](../programs/SBV2_RP_V4_UPGRADE_PLAN.md).

## Scope

Implement the `elaina-rs` architectural upgrades across four coordinated tracks so that cloud prompt prefix caching, speech-first streaming, `assistText` / prosody-anchor routing, and Galgame stage staging work immediately while preparing the native in-process split-graph TTS runtime (`crates/tts-native`) to load the exported 3-ONNX bundle (`deberta_fused_192.onnx`, `engine1_latent_z.onnx`, `engine2_vocoder_64f.onnx`) and 256-D prosody anchor bank as soon as model training completes:

1. **Prompt Prefix Cache & Speech-First Streaming Beat Contract (`crates/core`)**:
   - Split `LumosPromptContract` into a byte-identical static prefix (`append_static_prefix_to`) and a compact per-turn closing authority tail (`append_turn_tail_to` ending with `REQUEST_INTERPRETATION_POLICY`), preserving `companion_selection_context()` and anti-injection invariants.
   - Reorganize `prompt_builder.rs` into immutable static prefix -> `DYNAMIC_TURN_BOUNDARY` -> semi-static handbook / dynamic turn context / shared context / untrusted JSON -> compact closing anchor.
   - Extend `CompanionBeat` / `CompanionBeatEvent` with optional `assistText`, `prosodyAnchor`, `styleWeight`, `camera`, expand supported `emotion` values, add `poll_early_speech()` incremental JSON extraction in `CompanionBeatStreamParser`, and route early speech + prosody metadata through `DialogueTurnStreamEmitter` -> `OwnedSpeechStream` -> `SpeechStreamSink` -> `MultimodalEngine`.
2. **Native In-Process Split-Graph TTS Crate (`crates/tts-native`) & Provider Integration**:
   - Add workspace crate `elaina-tts-native` (`crates/tts-native`) with portable ONNX bundle discovery, runtime capability probing (`nvinfer_lean` / `onnxruntime`), 256-D `slerp` prosody anchor bank & mood resolver, Japanese EN-to-Katakana + v4 punctuation + cross-clause context chunker, 64-frame (+16 context) sliding-chunk raised-cosine OLA & 60 Hz lip-sync frame extractor, WAV encoder, and single-OS-thread `TtsActorHandle` with `L0Active` / `L1WarmStandby` / `L2DeepSleep` power states and `AtomicU64` epoch barge-in.
   - Wire `TtsElainaNative` (`provider.elaina-native-tts`) into `crates/core` provider catalog, `local_tts/identity.rs`, `service/speech/tts.rs` (in-process skip of Python process supervision), `local_tts/text.rs` / `style_bert.rs` (`assist_text` query forwarding and expanded mood mapping), plus speculative `prewarm_tts` command (`crates/tauri` + `Web/`).
3. **Galgame Stage Architecture (`load_layout.rs`, `MascotCanvas`, `waitingSpeech.ts`)**:
   - Extend `MascotLayout` (`load_layout.rs` and `MascotDrawing.ts`) with auto-discovered `eye_variants` and `pose_groups`.
   - Upgrade `MotionController.ts` with `MoodInertiaState` (20-35s mood hold, exponential blush decay, camera zoom damping, active manpu), expanded `EXPRESSIONS` offsets, and dramatic one-shot actions (`action_puff_proud`, `action_head_tilt`, `action_sigh_sink`, `action_flinch`, `action_closeup_lean`).
   - Add Canvas 2D vector `drawCheekBlush`, `drawManpuEffect`, and `drawProceduralEyeAccent` in `MascotDrawing.ts`, wire eye/pose/camera/manpu/blush rendering in `MascotCanvas.tsx`, propagate optional beat fields through `companionBeatEvents.ts` / `objectRuntimeState.ts` / `useCompanionEventBridge.ts` / `App.tsx` / `CompanionStage.tsx`, and add opt-in `FAST_NATIVE_CUE_EARLIEST_MS` + `MICRO_BREATH_PHRASES` in `waitingSpeech.ts`.

## Affected Surfaces

- `elaina-rs/Cargo.toml` and `elaina-rs/crates/tts-native/**`
- `elaina-rs/crates/core/Cargo.toml` and `elaina-rs/crates/core/src/{interface,infra/providers,renderer,service,engine}/**`
- `elaina-rs/crates/tauri/src/commands/**` and `elaina-rs/crates/tauri/src/lib.rs`
- `elaina-rs/Web/src/{App.tsx,components,Service,UI}/**`
- `elaina-rs/Web/scripts/check-galgame-stage.mjs` and `elaina-rs/Web/scripts/check-core-boundaries.mjs` (if test lines shift)

## Path/OS Compatibility Check

- All bundle paths (`Voice/Engines/ElainaNative`, `Voice/Training/sbv2-rp-v4/phase5_onnx`) and cache paths resolve relative to runtime project root or `app_local_data_dir()` with zero hard-coded drive letters or user paths.
- Runtime library probes (`nvinfer_lean`, `onnxruntime`) use `#[cfg(target_os = ...)]` boundaries and report explicit `supported` / `degraded` / `unsupported` status without compile-time CUDA/TensorRT SDK lock-in.

## Implementation Steps

1. Create this planning record before editing any source files.
2. Implement prompt prefix caching split (`prompt_contract.rs`, `prompt_builder.rs`) and speech-first streaming beat contract + prosody propagation (`companion_stream.rs`, `event_types.rs`, `speech_stream.rs`, `owned_stream.rs`, `multimodal_engine.rs`, `service.rs`).
3. Create `crates/tts-native` with full unit test coverage and wire `TtsElainaNative`, `assist_text` context, `style_from_mood` expansion, and `prewarm_tts` into `crates/core`, `crates/tauri`, and `Web/`.
4. Implement Galgame layered layout, `MoodInertiaState`, manpu/blush/eye/camera rendering, beat event propagation, and fast waiting cue options across `load_layout.rs` and `Web/src/`.
5. Run all Rust, Node, and frontend build gates, deploy debug binary to `Startup/`, and record verified results below.

## Verification

- `cargo check --workspace --all-targets`
- `cargo test -p elaina-tts-native`
- `cargo test -p elaina-core --lib prompt_builder`
- `cargo test -p elaina-core --lib prompt_contract`
- `cargo test -p elaina-core --lib companion_stream`
- `cargo test -p elaina-core --lib local_tts`
- `cargo test -p elaina-core --lib load_layout`
- `cargo test -p elaina-core --lib service::dialogue`
- `cargo test -p elaina-tauri`
- `node elaina-rs/Web/scripts/check-galgame-stage.mjs`
- `npm --prefix elaina-rs/Web run build`

## Real-Run Plan

- Build exact Windows debug binary via `deploy-debug.ps1`, execute all Rust unit/protocol tests and Node gate harnesses against deterministic fixtures and local bundle discovery. Perceived visual motion, audio output quality, and live cloud LLM caching remain unverified by background tests until live GPU/ONNX acceptance runs.

## Startup Sync Plan

- Deploy verified debug executable to repository `Startup/` via `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb` and verify SHA-256 + `Web/dist/index.html` currency.

## Rollback/Follow-Up Risks

- All new `CompanionBeat` fields (`assistText`, `prosodyAnchor`, `styleWeight`, `camera`) and `MascotLayout` fields (`eye_variants`, `pose_groups`) are optional and backward-compatible.
- `crates/tts-native` provides the complete runtime orchestration, OLA, prosody, frontend chunking, and actor lifecycle; actual TensorRT/ORT FFI tensor execution plugs into `NativeTtsBackend` once the exported `.onnx` model training run finishes and `libnvinfer_lean` / `onnxruntime` binaries are placed in runtime paths.

## Result Record

- **Changed**:
  - `elaina-rs/crates/core/src/service/dialogue/{prompt_contract,prompt_builder,companion_stream,service}.rs`, `interface/{event_types,speech_stream,provider}.rs`, `service/speech/owned_stream.rs`, `engine/multimodal_engine.rs`: prompt prefix split (`append_static_prefix_to` + `DYNAMIC_TURN_BOUNDARY` + `append_turn_tail_to`), speech-first incremental `poll_early_speech()`, and optional `assistText` / `prosodyAnchor` / `styleWeight` / `camera` propagation.
  - `elaina-rs/Cargo.toml`, `elaina-rs/crates/tts-native/**`: new in-process native split-graph TTS runtime (`bundle`, `prosody`, `text_frontend`, `chunk_ola`, `backend`, `lifecycle` with `L0Active`/`L1WarmStandby`/`L2DeepSleep` actor and `AtomicU64` epoch barge-in).
  - `elaina-rs/crates/core/Cargo.toml`, `crates/core/src/infra/providers/{mod,catalog,tts_elaina_native,local_tts/{identity,text,style_bert,tests}}.rs`, `crates/core/src/service/speech/{tts,tts_activation}.rs`, `crates/core/src/ops/soak_tests.rs`, `crates/tauri/src/{lib,commands/protocol}.rs`, `Web/src/Service/{commandBus,useCompanionChatController}.ts`: wired `provider.elaina-native-tts`, `assist_text` / `prosody_anchor` context forwarding, expanded `style_from_mood`, and `prewarm_tts` command.
  - `elaina-rs/crates/core/src/renderer/load_layout.rs`, `Web/src/components/MascotCanvas/{MascotDrawing.ts,MotionController.ts}`, `Web/src/components/MascotCanvas.tsx`, `Web/src/Service/{companionBeatEvents,objectRuntimeState,useCompanionEventBridge,waitingSpeech}.ts`, `Web/src/{App.tsx,UI/CompanionStage.tsx}`, `Web/scripts/check-galgame-stage.mjs`: `eye_variants` / `pose_groups` layout discovery, `MoodInertiaState`, vector blush/manpu/procedural eye accents, camera zoom/shake, beat field routing, and fast cue options.
- **Verified**:
  - `cargo check --workspace --all-targets`: exit 0.
  - `cargo test -p elaina-tts-native`: 12 passed, 0 failed.
  - `cargo test -p elaina-core --lib renderer::load_layout`: 1 passed, 0 failed.
  - `cargo test -p elaina-core --lib service::speech`: 32 passed, 0 failed, 3 ignored.
  - `cargo test -p elaina-core --lib local_tts`: 26 passed, 0 failed, 2 ignored.
  - `cargo test -p elaina-core --lib service::dialogue`: 61 passed, 2 failed strictly due to `ELAINA_DATABASE_URL is required for PostgreSQL repository tests` (`direct_reply_persistence_failure_stops_before_semantic_events`, `direct_reply_preserves_event_order_fields_and_raw_exchange`).
  - `cargo test -p elaina-tauri`: 21 lib + 2 bin tests passed, 0 failed.
  - `node elaina-rs/Web/scripts/check-galgame-stage.mjs`: passed.
  - `npm --prefix elaina-rs/Web run build`: passed (`tsc`, all 14 project gates including `check:core-boundaries` at 0 debt, and `vite build`).
- **Real-run result**: Deterministic Rust unit/protocol tests, Node verification gates, and debug binary compilation passed locally. Live GPU TensorRT/ONNX inference execution, real audio playback quality, perceived visual stage rendering, and live cloud prompt prefix cache hit ratios remain unverified pending training completion and live acceptance.
- **Startup sync result**: `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb` exited 0 and deployed `Startup/elaina-tauri-debug.exe` (`55.4 MB`, SHA-256 `A43CA8AC5F3F8E7A4A109EEA6A5BD11E67034C6188C1FE424347937EE9753623`); `elaina-rs/Web/dist/index.html` refreshed by `npm run build`.
- **Problems encountered**: `tts_memory_tests` caught a legacy cache-seed hash mismatch when `assist_text` / `prosody_anchor` were `None`; fixed in `crates/core/src/service/speech/tts.rs` by appending `|assist=...` / `|anchor=...` only when present so existing WAV cache keys remain intact.
- **Remaining risks/follow-up**: Once `Elaina_RP_v7_Unified` finishes training and exports `deberta_fused_192.onnx`, `engine1_latent_z.onnx`, `engine2_vocoder_64f.onnx`, and the 256-D prosody anchor bank into `Voice/Engines/ElainaNative`, implement concrete TensorRT/ORT FFI tensor execution inside `crates/tts-native/src/backend.rs` and run live GPU audio and visual stage acceptance.
- **Commit**: `feat(stage-ui-settei): add Galgame/Theater stage, Wandering Witch UI, native TTS crate, and Elaina visual settei`.
