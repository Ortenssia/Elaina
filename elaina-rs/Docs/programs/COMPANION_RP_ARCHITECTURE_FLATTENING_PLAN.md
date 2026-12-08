# Companion & RP Core Architecture Flattening Plan

**Status**: Active (2026-12-08).
**Owner Mandate**: Heavily refactor and shrink the codebase around **Emotional Companion (Surface A)** and **Multimodal Visual Novel RP Theater (Surface B)**, cutting legacy "AI OS / Workbench / sidecar plugin / Python runtime" bloat and flattening heavy multi-layer protocol scaffolding into direct, lean Rust/Tauri architecture.

## Retained Product Core (User-Confirmed)

1. **Emotional Companion (Surface A)**:
   - Full Lumos emotional core (life/rhythm/mood/intimacy/monologue/handbook/diary/offline journey).
   - Memora PostgreSQL memory + hybrid keyword/embedding retrieval (remote API + future native ONNX).
   - Tier 0–2 ambient desktop perception & L0–L3 Presence.
   - Desktop vision observation & proactive visual roast (screen/camera).
   - Voice input ASR (microphone transcription).
   - Remote TTS API + native Rust ONNX (`elaina-tts-native`) speech synthesis with lip-sync.
   - Web search & live weather (`web_search`, `weather`).
   - Elaina embedded browser (`Elaina Browser`).
   - AI image generation, Elaina Visual Settei multi-reference pipeline, and layered 2560px mascot outfits.
2. **Multimodal VN RP Theater (Surface B)**:
   - Unified `StageBeat` streaming, 4-layer theater stage, SillyTavern Chara Card v2 & Lorebook import, Memory Firewall, branching/backlog, CG/background generation.

## 5-Stage Heavy Refactoring Roadmap

- **Stage 1 (Active)**: Strip non-companion/RP "AI OS" subsystems — sidecar `plugin/` runtime, `file_ops`, `autonomous_discovery`, `agent_memory`, historical simulation/soak/reliability harnesses, redundant `bin/*_smoke` & Tauri smoke harnesses, `SettingsTabExtensions`, and legacy task/action-plan/agent-profile orchestration. (Expected: `-10,000` to `-14,000` LOC).
- **Stage 2**: Rewrite & collapse speech synthesis around Remote TTS API + `elaina-tts-native` ONNX — delete `ExternalProcessSupervisor`, `tts_activation.rs`, residual `local_tts` server/adapter modules, and retired frontend export/runtime-mode UI. (Expected: `-4,500` to `-6,000` LOC).
- **Stage 3**: Collapse heavy Agent tool framework & slim giant orchestrators — replace multi-file Agent capability/adapter/schema/review machinery with direct companion tool dispatch (`web_search`, `weather`, `image_generation`, `vision`, `wardrobe`, `volume`), and trim `dialogue/service.rs` & `multimodal_engine.rs`. (Expected: `-5,000` to `-7,000` LOC).
- **Stage 4**: Flatten the 6-layer object/command/security/mirror-bus protocol — remove `ObjectRegistry`, `AppCommand`, `bus_mirror`, `SecurityGuard`/`SecurityLedger` enterprise ledger (replaced by a simple persisted boolean grant for desktop vision/roast), and migrate Web + Tauri to direct typed Tauri commands + single typed `app-event` stream with rewritten lean gates. (Expected: `-10,000` to `-15,000` Rust LOC + `-3,000` Web LOC).
- **Stage 5**: Apply Wave 2/3 runtime performance optimizations (cached alpha hit-testing, React memoization, shared `reqwest::Client`, cached config/catalog, binary PCM IPC) and final footprint/FPS benchmark.

---

## Stage 1A Record: Strip Sidecar Plugins, File Ops, Autonomous Discovery, Agent KV Memory, And Legacy Smoke/Simulation Harnesses

Scope:
- **Delete sidecar plugin subsystem**:
  - Delete `crates/core/src/plugin/` (4 files, 1,423 LOC) and `crates/core/tests/typescript_tools.rs` (227 LOC).
  - Remove plugin scanning from `infra/loader/bootstrap.rs`, plugin checks from `runtime/readiness_gate.rs`, and `handle_plugin_invoke` from `runtime/settings/mod.rs` / `runtime/executor.rs`.
  - Delete `Web/src/UI/Settings/SettingsTabExtensions.tsx` (574 LOC) and remove `"extensions"` tab wiring from `SettingsPanel.tsx`, `settingsNavigation.ts`, and `settingsTypes.ts`.
- **Delete non-companion local file tools, autonomous discovery, and duplicate agent KV memory**:
  - Delete `crates/core/src/service/agent/file_ops.rs` (998 LOC).
  - Delete `crates/core/src/service/agent/autonomous_discovery.rs` (1,650 LOC), `crates/core/src/service/agent/agent_memory.rs` (268 LOC), and `crates/core/src/infra/database/agent_memory.rs`.
  - Clean wiring in `infra/loader/bootstrap.rs`, `service/dialogue/service.rs`, `crates/tauri/src/lib.rs`, `infra/agent_profile_store.rs`, `Web/src/UI/Settings/capabilityPresentation.ts`.
  - Preserve `service/agent/continuity.rs` only if actively used for Lumos startup offline story / idle beat; otherwise simplify/remove unused discovery hooks cleanly (checked during implementation).
- **Delete historical simulation/reliability/soak harnesses and redundant smoke binaries**:
  - Delete `crates/core/src/ops/{lumos_simulation.rs, lumos_acceptance.rs, reliability.rs, soak_tests.rs, multimodal_scheduling_tests.rs}` (~2,000 LOC), keeping `ops/diagnostics.rs`.
  - Delete all 8 standalone smoke binaries under `crates/core/src/bin/` (759 LOC).
  - Delete `crates/tauri/src/{reliability_smoke.rs, render_memory_smoke.rs, settings_window_smoke.rs, companion_layout_smoke.rs}` (~437 LOC) and their CLI flags in `crates/tauri/src/{lib.rs, main.rs}`.
  - Update `Web/package.json` (remove deleted `smoke:*` scripts) and `Web/scripts/check-release-gate.mjs` (remove assertions on deleted `lumos_acceptance_smoke` / `tts_provider_smoke` files while keeping core version, protocol, Lumos confirmation, and offline font checks).

Affected surfaces:
- `elaina-rs/crates/core/src/{lib.rs,plugin/**,ops/**,bin/**,infra/loader/bootstrap.rs,infra/database/{mod.rs,agent_memory.rs},infra/agent_profile_store.rs,runtime/{readiness_gate.rs,executor.rs,settings/mod.rs},service/agent/{mod.rs,file_ops.rs,autonomous_discovery.rs,agent_memory.rs,continuity.rs},service/dialogue/service.rs}`
- `elaina-rs/crates/core/tests/typescript_tools.rs`
- `elaina-rs/crates/tauri/src/{lib.rs,main.rs,reliability_smoke.rs,render_memory_smoke.rs,settings_window_smoke.rs,companion_layout_smoke.rs}`
- `elaina-rs/Web/{package.json,scripts/check-release-gate.mjs,src/UI/SettingsPanel.tsx,src/UI/Settings/settingsNavigation.ts,src/UI/Settings/SettingsTabExtensions.tsx,src/UI/Settings/capabilityPresentation.ts,src/Service/settingsTypes.ts}`
- `elaina-rs/Docs/{STATUS.md,programs/COMPANION_RP_ARCHITECTURE_FLATTENING_PLAN.md}`

Path/OS compatibility check:
- All retained companion/RP features preserve portable path discovery and OS compatibility boundaries (`check:linux-compat`, `check:core-boundaries`).

Implementation steps:
1. Delete retired Rust & Web files/directories for plugins, `file_ops`, `autonomous_discovery`, `agent_memory`, historical `ops/` harnesses, `core/src/bin/`, and Tauri smoke binaries.
2. Clean wiring across `core`, `tauri`, `Web`, and `check-release-gate.mjs`.
3. Run `npm --prefix elaina-rs/Web run build`, `cargo check --workspace --all-targets`, `cargo check -p elaina-core --lib`, `cargo test -p elaina-tauri`, `cargo test -p elaina-core --lib` (`domain::`, `interface::`, `service::performance`), and `deploy-debug.ps1 -NoRestart -SkipWeb`.
4. Record measured line/binary deltas and proceed to Stage 1B / Stage 2.

Verification:
- `npm --prefix elaina-rs/Web run build` (TypeScript + all 14 gates + `vite build`)
- `cargo check --workspace --all-targets` & `cargo check -p elaina-core --lib` (`0` warnings)
- `cargo test -p elaina-tauri` & `cargo test -p elaina-core --lib domain::` & `interface::` & `service::performance`

Real-run plan:
- Build exact Windows debug binary with updated embedded `Web/dist`, deploy via `deploy-debug.ps1 -NoRestart -SkipWeb`, and run executable Rust/Tauri test suites. Live GUI/audio remains unverified in background runs.

Startup sync plan:
- `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb`

Rollback/follow-up risks:
- Existing PostgreSQL `agent_memory` table is never dropped (`DROP TABLE` never executed).
- Stage 1B will follow immediately to strip generic `TaskStore`/`ActionPlanStore`/`AgentProfileStore` orchestration, followed by Stage 2 (Speech rewrite), Stage 3 (Agent/Dialogue collapse), and Stage 4 (Protocol flattening).

### Stage 1A Results

Changed:
- Deleted sidecar plugin runtime (`crates/core/src/plugin/**`, `crates/core/tests/typescript_tools.rs`, `Web/src/UI/Settings/SettingsTabExtensions.tsx`, `"extensions"` tab wiring, `handle_plugin_invoke`), local file tools (`service/agent/file_ops.rs`), autonomous discovery (`service/agent/autonomous_discovery.rs`), duplicate agent KV memory (`service/agent/agent_memory.rs`, `infra/database/agent_memory.rs`), historical `ops/` harnesses (`lumos_simulation`, `lumos_acceptance`, `reliability`, `soak_tests`, `multimodal_scheduling_tests`), all 8 `crates/core/src/bin/` smoke binaries, and 4 Tauri debug smoke harnesses (`reliability_smoke`, `render_memory_smoke`, `settings_window_smoke`, `companion_layout_smoke`).
- Retained all user-confirmed emotional companion & RP features (`continuity.rs` offline story/idle planner decoupled cleanly from `agent_memory`, full Lumos + handbook/diary, Memora, Tier 0–2 perception & Presence, vision/roast, ASR, image/Settei/CG, web_search/weather, Elaina Browser, VN Theater).
- Net reduction in Stage 1A: `-25` Rust files (`-8,373` lines, `elaina-rs/crates` now `291` files / `82,838` lines) and `-1` Web TSX file (`-586` lines, `Web` `.ts/.tsx` now `29,847` lines).
Verified:
- `npm --prefix elaina-rs/Web run build`: passed (`tsc`, all 14 gates with `0` boundary debt, `vite build`; `Web/dist` `1.03 MB`, `8` files).
- `cargo check --workspace --all-targets` & `cargo check -p elaina-core --lib`: passed (`0` errors, `0` warnings on `elaina-core --lib`).
- `cargo test -p elaina-tauri`, `cargo test -p elaina-core --lib` (`domain::` 40/40, `interface::` 17/17, `service::performance` 16/16): all passed.
Real-run result: built exact Windows debug executable (`37.21 MB`, down from initial `56.30 MB`, `-33.9%`; build `4.83s`). Live GUI/audio and online PostgreSQL paths were not run in this background pass.
Startup sync result: deployed (`deploy-debug.ps1 -NoRestart -SkipWeb` in `6.5s`, SHA-256 `1E29FC5027CB0AD5DE73CC532627CCA3173D1BF3DB814318B2A09F6D19329ED5`).
Problems encountered: removed residual `settingsTab === "extensions"` check in `Web/src/Service/useSettingsController.ts` caught by `tsc`.
Remaining risks/follow-up: proceed next to Stage 1B (strip `TaskStore`/`ActionPlanStore`/`AgentProfileStore`), Stage 2 (speech rewrite), Stage 3 (Agent/Dialogue collapse), and Stage 4 (protocol flattening to direct Tauri commands).
Commit: pending (`git config --global --add safe.directory E:/Elaina` required for current Windows user).

---

## Stage 1B Record: Strip Generic Task / ActionPlan / AgentProfile Settings Orchestration

Scope:
- **Delete generic OS task & action-plan machinery**:
  - Delete `crates/core/src/domain/task.rs` (`TaskRecord`, `ActionPlan`, `ActionStep`, `TaskStore`, `ActionPlanStore`, 618 LOC).
  - Delete `crates/core/src/runtime/executor.rs` (339 LOC) and `crates/core/src/runtime/settings/tasks.rs` (240 LOC; relocate active `"world_artifacts"` read scope directly into `runtime/settings/read.rs` for Elaina Browser & Diary).
  - Delete `TaskLedger` trait from `crates/core/src/infra/database/mod.rs` and `impl TaskLedger` from `crates/core/src/infra/database/postgres_memory/mod.rs` (never `DROP TABLE` on user PostgreSQL databases).
  - Remove `tasks` and `action_plans` stores from `AppRuntime`, `task_status_to_operation`/`action_plan_operation_status` from `runtime/helpers.rs`, `task_action_ledger` check from `runtime/readiness_gate.rs`, and task/plan metrics from `ops/diagnostics.rs` and `service/proactive_os.rs`.
  - Simplify `infra/scheduler.rs` (`SchedulerJob` no longer carries `ActionStep` arrays or `last_task_id`/`last_plan_id`) and rewrite `runtime/scheduler_bridge.rs` to execute scheduler jobs (`idle_proactive_greeting`, `startup_self_check`, `daily_memory_consolidation`) and Lumos `LifeIntent` wake resumption directly without wrapper `TaskRecord`/`ActionPlan` ledgers.
  - Replace `self.tasks.list()` in `runtime/diary.rs` with recent memory milestones so diary generation stays companion-grounded.
- **Delete unused AgentProfile settings RPC surface**:
  - Delete `crates/core/src/runtime/settings/agent_profiles.rs` and remove its wiring from `runtime/settings/{mod.rs,read.rs,write.rs}` and dead `upsertAgentProfile`/`deleteAgentProfile`/`setActiveAgentProfile` methods from `Web/src/Service/commandBus.ts` (core `AgentProfile` struct/store will be collapsed alongside `service/agent/` in Stage 3).
- **Clean Web settings & gates**:
  - Remove `TaskRecord`, `TaskStatus`, `ActionStep`, `ActionPlan`, `listTasks`, `listActionPlans` from `Web/src/Service/commandBus.ts`, `Web/src/Service/settings/systemSettings.ts`, `Web/src/UI/SettingsPanel.tsx`, and `Web/src/UI/Settings/SettingsTabSystemCore.tsx`.
  - Remove deleted `domain-task-concrete-layer` rule from `Web/scripts/check-core-boundaries.mjs` and update `Web/scripts/check-release-gate.mjs` LifeIntent bridge check to match direct `LifeIntent` queueing.

Affected surfaces:
- `elaina-rs/crates/core/src/domain/{mod.rs,task.rs,life/intent.rs}`
- `elaina-rs/crates/core/src/engine/life/mod.rs`
- `elaina-rs/crates/core/src/infra/{scheduler.rs,database/mod.rs,database/postgres_memory/mod.rs}`
- `elaina-rs/crates/core/src/ops/diagnostics.rs`
- `elaina-rs/crates/core/src/service/proactive_os.rs`
- `elaina-rs/crates/core/src/runtime/{mod.rs,diary.rs,executor.rs,helpers.rs,readiness_gate.rs,scheduler_bridge.rs,tests.rs,settings/{mod.rs,read.rs,write.rs,tasks.rs,agent_profiles.rs}}`
- `elaina-rs/Web/src/{Service/commandBus.ts,Service/settings/systemSettings.ts,UI/SettingsPanel.tsx,UI/Settings/SettingsTabSystemCore.tsx}`
- `elaina-rs/Web/scripts/{check-core-boundaries.mjs,check-release-gate.mjs}`
- `elaina-rs/Docs/programs/COMPANION_RP_ARCHITECTURE_FLATTENING_PLAN.md`

Path/OS compatibility check:
- All retained scheduler persistence (`Characters/Elaina/World/Runtime/scheduler_state.json`) and Lumos persistence stay portable with zero OS lock-in.

Implementation steps:
1. Delete `domain/task.rs`, `runtime/executor.rs`, `runtime/settings/tasks.rs`, and `runtime/settings/agent_profiles.rs`.
2. Simplify `infra/scheduler.rs`, `runtime/scheduler_bridge.rs`, `domain/life/intent.rs`, `engine/life/mod.rs`, `runtime/{mod.rs,diary.rs,helpers.rs,readiness_gate.rs,settings/*}`, `infra/database/{mod.rs,postgres_memory/mod.rs}`, `ops/diagnostics.rs`, `service/proactive_os.rs`, and update `runtime/tests.rs`.
3. Clean Web `commandBus.ts`, `systemSettings.ts`, `SettingsPanel.tsx`, `SettingsTabSystemCore.tsx`, `check-core-boundaries.mjs`, and `check-release-gate.mjs`.
4. Verify with `npm --prefix elaina-rs/Web run build`, `cargo check --workspace --all-targets`, `cargo check -p elaina-core --lib`, `cargo test -p elaina-tauri`, targeted `cargo test -p elaina-core --lib`, `check-doc-links.mjs`, and `deploy-debug.ps1 -NoRestart -SkipWeb`.

Verification:
- `npm --prefix elaina-rs/Web run build`
- `cargo check --workspace --all-targets` & `cargo check -p elaina-core --lib` (`0` warnings)
- `cargo test -p elaina-tauri` & targeted `cargo test -p elaina-core --lib` (`domain::`, `interface::`, `infra::scheduler`, `runtime::scheduler_bridge`, `service::performance`)

Real-run plan:
- Build exact Windows debug binary with embedded `Web/dist`, run automated Rust/Tauri/Web tests, and deploy to `Startup/`. Live GUI/audio and online PostgreSQL remain unverified in background runs.

Startup sync plan:
- `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb`

Rollback/follow-up risks:
- Existing PostgreSQL `task_records` and `action_plans` tables remain untouched (`DROP TABLE` never executed).
- `LifeIntent` retains `#[serde(default)]` optional fields so existing `life_state.json` files deserialize cleanly.

### Stage 1B Results

Changed:
- Deleted generic OS task/action-plan orchestration (`domain/task.rs`, `runtime/executor.rs`, `runtime/settings/tasks.rs`, `TaskLedger` trait & `postgres_memory` impl, `AppRuntime::{tasks,action_plans}`, task/plan metrics in `ops/diagnostics.rs`, `service/proactive_os.rs`, `runtime/readiness_gate.rs`, and `SettingsTabSystemCore` Tasks/Action Plans panel) plus unused `runtime/settings/agent_profiles.rs` and 4 dead `commandBus` `*AgentProfileViaProtocol` methods.
- Relocated active `"world_artifacts"` scope directly into `runtime/settings/read.rs` (preserving Elaina Browser & Diary), replaced `self.tasks.list()` in `runtime/diary.rs` with recent memory milestones, simplified `infra/scheduler.rs` (`SchedulerJob` without `ActionStep`), and rewrote `runtime/scheduler_bridge.rs` to execute scheduler jobs (`idle_proactive_greeting`, `startup_self_check`, `daily_memory_consolidation`) and Lumos wake `LifeIntent`s directly.
- Removed unused `tracing-subscriber` dependency from `crates/core/Cargo.toml`.
- Net reduction in Stage 1B: `-5` Rust files (`-2,368` lines, `elaina-rs/crates` now `286` files / `80,470` lines) and `-310` Web lines (`Web/src` now `151` files / `29,537` lines).
Verified:
- `npm --prefix elaina-rs/Web run build`: passed (`tsc`, all 14 gates with `0` boundary debt, `vite build`).
- `cargo check --workspace --all-targets`, `cargo check -p elaina-core --lib`, `cargo test -p elaina-tauri`, `cargo test -p elaina-core --lib` (`infra::scheduler`, `runtime::scheduler_bridge`, `domain::`, `interface::`): all passed.
Real-run result: built exact Windows debug executable (`36.8 MB`, `4.04s` incremental build). Live GUI/audio and online PostgreSQL paths were not run in this background pass.
Startup sync result: deployed (`deploy-debug.ps1 -NoRestart -SkipWeb` in `5s`, SHA-256 `9689EE20240BA7FC4B8EEC0E1A4BF23A86AEC22BABBAFCFCD0763FFABC5E0857`).
Problems encountered: updated `check-release-gate.mjs` (`world_artifacts` moved to `read.rs`) and shifted 4 test-only line offsets in `check-core-boundaries.mjs` for `engine/life/mod.rs`.
Remaining risks/follow-up: proceed directly to Stage 2 (collapse speech layer to Remote TTS API + `elaina-tts-native` ONNX).
Commit: pending (`git config --global --add safe.directory E:/Elaina` required for current Windows user).

---

## Stage 2 Record: Collapse Speech Layer To Remote TTS API + Native Rust ONNX (`elaina-tts-native`)

Scope:
- **Delete external process supervisor and retired Python local-TTS modules (~4,800+ Rust LOC)**:
  - Delete `crates/core/src/infra/supervisor/` (`mod.rs`, 506 LOC) and remove `process_supervisor` from `AppContext` (`infra/loader/bootstrap.rs`) and `crates/tauri/src/lib.rs`.
  - Delete `crates/core/src/infra/providers/local_tts/` (all 13 files, 1,669 LOC) and `crates/core/src/infra/providers/{tts_gpt_sovits.rs, tts_style_bert.rs}` (136 LOC); keep `tts_elaina_native.rs` in `infra/providers/catalog.rs`.
  - Delete `crates/core/src/service/speech/{tts_activation.rs, tts_memory_tests.rs, tts_usage.rs}` (1,364 LOC).
  - Delete `crates/core/src/runtime/{tts_scan.rs, settings/tts_export.rs, tests/tts_export.rs}` and remove `tts_exports` from `AppRuntime` and `tts_models`/`tts_export` settings scopes.
  - Remove `TtsActivationState` event mirror wiring from `interface/{event_types.rs, bus_mirror.rs}`.
- **Rewrite `crates/core/src/service/speech/tts.rs` (1,933 LOC → ~480 LOC)**:
  - Route synthesis strictly to:
    1. **Native Rust ONNX (`elaina-native-tts`)** via registered `TtsElainaNative` provider (`ja`), and
    2. **Remote OpenAI-compatible HTTP TTS API** via any configured provider in `config.providers` (`POST {base_url}/audio/speech`, `response_format: "wav"`, supporting `zh`/`ja`/`en`).
  - Reject retired local Python providers (`style-bert-vits2-jpextra`, `gpt-sovits-v5dev`, `gpt-sovits-v5turbo`) with an explicit migration error rather than spawning local servers.
  - Preserve `publish_cache_atomically`, `resolve_outfit_delivery`, `resolve_scoped_ref_audio_override`, `preflight_voice_text_for_synthesis`, `owned_stream.rs`, and `tts_incremental_planner.rs`; add bounded `tts_cache` pruning (`<=256` files / `<=128 MiB`) and `tts_synthesis.log` rotation (`<=2 MiB`).
- **Clean Web retired local-TTS UI & gate scripts**:
  - Delete `Web/src/UI/Settings/{TtsExportPanel.tsx, VoiceRuntimeModeSettings.tsx}` and `Web/src/Service/settings/{ttsExport.ts, voiceRuntimeModeSettings.ts}`.
  - Remove retired Supervisor process controls from `SettingsTabSystemCore.tsx`, retired `TtsExportPanel`/`VoiceRuntimeModeSettings`/`ttsActivationState` from `SettingsTabGeneral.tsx` & `SettingsPanel.tsx` & `ttsServiceSettings.ts` & `useSettingsController.ts` & `commandBus.ts`, and update `modelSettings.ts` / `tts.ts` to expose `elaina-native-tts` + configured remote TTS API providers.
  - Delete obsolete local-Python gate scripts (`check-voice-runtime-mode.mjs`, `check-tts-export.mjs`, `check-tts-selection.mjs`, `check-tts-regression-matrix.mjs`) and update `Web/package.json`, `check-core-boundaries.mjs`, `check-media-provider-routing.mjs`, `check-release-gate.mjs`, `check-model-catalog.mjs`, and `check-speech-playback-lifecycle.mjs`.

Affected surfaces:
- `elaina-rs/crates/core/src/infra/{mod.rs,supervisor/**,loader/bootstrap.rs,providers/{mod.rs,catalog.rs,tts_gpt_sovits.rs,tts_style_bert.rs,local_tts/**}}`
- `elaina-rs/crates/core/src/service/speech/{mod.rs,tts.rs,tts_activation.rs,tts_memory_tests.rs,tts_usage.rs}`
- `elaina-rs/crates/core/src/interface/{event_types.rs,bus_mirror.rs}`
- `elaina-rs/crates/core/src/runtime/{mod.rs,tts_scan.rs,readiness_gate.rs,tests.rs,tests/tts_export.rs,settings/{mod.rs,read.rs,write.rs,config.rs,tts_export.rs}}`
- `elaina-rs/crates/core/src/ops/diagnostics.rs`
- `elaina-rs/crates/tauri/src/{lib.rs,memory_release.rs,commands/protocol.rs}`
- `elaina-rs/Web/src/{Service/{commandBus.ts,tts.ts,eventBus.ts,runtimeSnapshot.ts,useRuntimeSnapshot.ts,useCompanionEventBridge.ts,useSettingsController.ts,settings/{ttsServiceSettings.ts,modelSettings.ts,settingsSectionTypes.ts,ttsExport.ts,voiceRuntimeModeSettings.ts}},UI/{SettingsPanel.tsx,Settings/{SettingsTabGeneral.tsx,SettingsTabSystemCore.tsx,TtsExportPanel.tsx,VoiceRuntimeModeSettings.tsx}}}`
- `elaina-rs/Web/{package.json,scripts/{check-core-boundaries.mjs,check-media-provider-routing.mjs,check-release-gate.mjs,check-model-catalog.mjs,check-speech-playback-lifecycle.mjs,check-voice-runtime-mode.mjs,check-tts-export.mjs,check-tts-selection.mjs,check-tts-regression-matrix.mjs}}`
- `elaina-rs/Docs/programs/COMPANION_RP_ARCHITECTURE_FLATTENING_PLAN.md`

Path/OS compatibility check:
- Zero external process spawning or Python paths remain; audio cache and ONNX bundle discovery remain portable across OS targets.

Implementation steps:
1. Delete retired supervisor, local_tts, python TTS providers, tts_activation/usage/memory_tests, tts_scan/tts_export Rust files, and retired Web export/runtime-mode files + scripts.
2. Rewrite `service/speech/tts.rs` for Remote HTTP TTS API + `elaina-native-tts` ONNX with bounded cache and rotated log, and update `bootstrap.rs`, `catalog.rs`, `runtime/`, `tauri/`, and `ops/diagnostics.rs`.
3. Clean Web settings UI, `modelSettings.ts`, `tts.ts`, `commandBus.ts`, and verification scripts.
4. Verify with `npm --prefix elaina-rs/Web run build`, `cargo check --workspace --all-targets`, `cargo check -p elaina-core --lib`, `cargo test -p elaina-tauri`, targeted `cargo test -p elaina-core --lib`, `check-doc-links.mjs`, and `deploy-debug.ps1 -NoRestart -SkipWeb`.

Verification:
- `npm --prefix elaina-rs/Web run build`
- `cargo check --workspace --all-targets` & `cargo check -p elaina-core --lib`
- `cargo test -p elaina-tauri` & `cargo test -p elaina-core --lib service::speech` & `domain::` & `interface::`

Real-run plan:
- Build exact Windows debug binary with embedded `Web/dist`, run automated Web/Rust/Tauri test suites, and deploy to `Startup/`. Live remote TTS API synthesis and audio playback remain unverified in background runs.

Startup sync plan:
- `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb`

Rollback/follow-up risks:
- Users with legacy `setting.yaml` referencing `style-bert-vits2-jpextra` or `gpt-sovits-v5*` will see an actionable error instructing them to pick a configured remote TTS API provider or `elaina-native-tts`.
- Residual `CommandKind::SpeechService*` enum variants will be deleted together with the protocol layer in Stage 4.

### Stage 2 Results

Changed:
- Deleted external process supervisor (`infra/supervisor/mod.rs`, 506 LOC), all 13 `infra/providers/local_tts/` modules (1,669 LOC), Python TTS providers (`tts_gpt_sovits.rs`, `tts_style_bert.rs`), local-TTS process activation/reaper/usage modules (`service/speech/{tts_activation.rs, tts_memory_tests.rs, tts_usage.rs}`, 1,364 LOC), local checkpoint scanner & Python export jobs (`runtime/{tts_scan.rs, settings/tts_export.rs, tests/tts_export.rs}`), `TtsActivationState` event mirror, and retired Web export/runtime-mode/supervisor UI (`TtsExportPanel.tsx`, `VoiceRuntimeModeSettings.tsx`, `ttsExport.ts`, `voiceRuntimeModeSettings.ts`, Supervisor panel in `SettingsTabSystemCore.tsx`, 4 obsolete local-TTS gate scripts).
- Rewrote `service/speech/tts.rs` (1,933 LOC → 595 LOC) to route synthesis cleanly to **Remote OpenAI-compatible HTTP TTS API** (`POST {base_url}/audio/speech`) and **Native Rust ONNX (`elaina-native-tts`)**, with bounded `tts_cache` pruning (`<=256` files / `<=128 MiB`), rotated `tts_synthesis.log` (`<=2 MiB`), and explicit migration error for retired local Python providers.
- Simplified `useRuntimeBootstrap.ts` (zero blocking Python server poll/probe on boot), `ttsServiceSettings.ts`, `modelSettings.ts`, `SettingsTabGeneral.tsx`, and `Config/README.md`.
- Net reduction in Stage 2: `-22` Rust files (`-5,277` lines, `elaina-rs/crates` now `264` files / `75,193` lines) and `-4` Web files (`-1,089` lines, `Web/src` now `147` files / `28,448` lines).
Verified:
- `npm --prefix elaina-rs/Web run build`: passed (`tsc`, all 14 gates with `0` boundary debt, `check-doc-links` 167/167, `vite build`; `Web/dist` `1.00 MB`).
- `cargo check --workspace --all-targets`, `cargo check -p elaina-core --lib` (`0` warnings), `cargo test -p elaina-tauri`, `cargo test -p elaina-core --lib` (`service::speech`, `domain::`, `interface::`): all passed.
Real-run result: built exact Windows debug executable (`36.0 MB`, `3.87s` incremental build). Live remote TTS API synthesis and audio playback remain unverified in background runs.
Startup sync result: deployed (`deploy-debug.ps1 -NoRestart -SkipWeb` in `5s`, SHA-256 `B778E95AB4B5D80103D17A069A8DE97B7FE3F7057435D1B31ACECC3C3904823E`).
Problems encountered: updated `Config/README.md` link (`local_tts/service.rs` → `service/speech/tts.rs`), `check-window-shell.mjs` (removed GPT-SoVITS weight selector names), `check-companion-speech-ownership.mjs` (`elaina-native-tts` fixture), and `check-startup-opening.mjs` (instant non-blocking TTS boot check).
Remaining risks/follow-up: proceed next to Stage 3 (slim `service/agent/` & `service/dialogue/`), Stage 4 (extreme protocol flattening), and Stage 5 (Wave 2/3 runtime performance polish).
Commit: pending (`git config --global --add safe.directory E:/Elaina` required for current Windows user).

---

## Stage 3 Record: Slim Agent Tool Framework, Remove Multi-Agent Profile Store & Redundant Action Review, And Trim Dead Dialogue Paths

Scope:
- **Delete legacy OS agent harnesses, redundant action-review LLM loop, and dead dialogue paths**:
  - Delete `crates/core/src/service/agent/runtime/intent_acceptance.rs` (889 LOC) and remove its 2 `TEST_ONLY_MATCHES` entries from `Web/scripts/check-core-boundaries.mjs`.
  - Delete `crates/core/src/service/agent/runtime/action_review.rs` (292 LOC) and remove redundant `review_companion_actions` round-trips from `service/agent/runtime.rs` and `service/agent/runtime/streaming.rs`.
  - Delete dead `crates/core/src/service/dialogue/task_router.rs` (78 LOC) and unused non-streaming `LumosDialogueService::{reply, reply_stream}` methods in `service/dialogue/service.rs`.
- **Delete non-companion OS tools (`manage_todos`, `read_file`)**:
  - Remove `TodoManageHandler` / `TodoManageCapability` and `FileReadHandler` / `FileReadCapability` from `service/agent/capabilities.rs`, `manage_todos` and `read_file` from `service/agent/tools.rs`, their bootstrap registrations from `infra/loader/bootstrap.rs`, and their labels from `Web/src/Service/capabilityLabels.ts` and `Web/src/UI/Settings/capabilityPresentation.ts`.
  - Retain all user-confirmed companion/RP capabilities (`web_search`, `read_web_page`, `extract_web_links`, `clip_web_page_to_world`, `open_elaina_browser`, `close_elaina_browser`, `clear_browser_page_cache`, `world_artifact_*`, `generate_image`, `change_avatar_skin`, `set_system_volume`, `get_system_time`, `vision`, `asr`, `tts`).
- **Delete multi-agent `AgentProfileStore` JSON file store**:
  - Delete `crates/core/src/infra/agent_profile_store.rs` (293 LOC) and `crates/core/src/interface/agent_profile.rs` (81 LOC).
  - Replace `AgentProfile` / `JsonAgentProfileStore` in `runtime/mod.rs`, `infra/loader/bootstrap.rs`, `service/agent/tool_adapter.rs`, and `service/dialogue/service.rs` with a single direct companion capability allowlist (`COMPANION_ALLOWED_CAPABILITIES`) and lightweight `AgentToolExecutionContext`.

Affected surfaces:
- `elaina-rs/crates/core/src/infra/{mod.rs,agent_profile_store.rs,loader/bootstrap.rs,loader/config.rs}`
- `elaina-rs/crates/core/src/interface/{mod.rs,agent_profile.rs}`
- `elaina-rs/crates/core/src/runtime/mod.rs`
- `elaina-rs/crates/core/src/service/agent/{capabilities.rs,tools.rs,tool_adapter.rs,runtime.rs,runtime/{streaming.rs,action_review.rs,intent_acceptance.rs}}`
- `elaina-rs/crates/core/src/service/dialogue/{mod.rs,service.rs,stream_runner.rs,turn_policy.rs,task_router.rs}`
- `elaina-rs/Web/src/{Service/capabilityLabels.ts,UI/Settings/capabilityPresentation.ts}`
- `elaina-rs/Web/scripts/check-core-boundaries.mjs`
- `elaina-rs/Docs/programs/COMPANION_RP_ARCHITECTURE_FLATTENING_PLAN.md`

Path/OS compatibility check:
- All retained companion capabilities and Elaina Browser / World artifact paths remain portable and OS-checked.

Implementation steps:
1. Delete `intent_acceptance.rs`, `action_review.rs`, `task_router.rs`, `agent_profile_store.rs`, and `interface/agent_profile.rs`.
2. Simplify `tool_adapter.rs`, `service/agent/{capabilities.rs,tools.rs,runtime.rs,runtime/streaming.rs}`, `service/dialogue/{mod.rs,service.rs,stream_runner.rs,turn_policy.rs}`, `runtime/mod.rs`, `infra/loader/bootstrap.rs`, and Web capability labels.
3. Update `Web/scripts/check-core-boundaries.mjs` (remove deleted `intent_acceptance.rs` test-only lines and verify `tool_adapter.rs` test line).
4. Verify with `npm --prefix elaina-rs/Web run build`, `cargo check --workspace --all-targets`, `cargo check -p elaina-core --lib`, `cargo test -p elaina-tauri`, targeted `cargo test -p elaina-core --lib`, and `deploy-debug.ps1 -NoRestart -SkipWeb`.

Verification:
- `npm --prefix elaina-rs/Web run build`
- `cargo check --workspace --all-targets` & `cargo check -p elaina-core --lib` (`0` warnings)
- `cargo test -p elaina-tauri` & `cargo test -p elaina-core --lib service::agent` & `service::dialogue` & `domain::` & `interface::`

Real-run plan:
- Build exact Windows debug binary with embedded `Web/dist`, run automated Web/Rust/Tauri test suites, and deploy to `Startup/`. Live LLM tool-calling turns remain unverified in background runs.

Startup sync plan:
- `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb`

Rollback/follow-up risks:
- Existing `Config/agent_profiles.json` on disk is simply ignored (never deleted).
- Next stage (Stage 4) will flatten `ObjectRegistry` / `AppCommand` / `SecurityGuard` / `bus_mirror` into direct typed Tauri commands and a single typed event stream.

### Stage 3 Results

Changed:
- Deleted legacy OS agent acceptance harness (`service/agent/runtime/intent_acceptance.rs`, 889 LOC), redundant LLM action-review loop (`service/agent/runtime/action_review.rs`, 292 LOC, plus `review_companion_actions` round-trips in `runtime.rs` & `streaming.rs`), dead dialogue router (`service/dialogue/task_router.rs`, 78 LOC), unused non-streaming `LumosDialogueService::{reply, reply_stream}` methods, non-companion OS tools (`TodoManageCapability` / `manage_todos`, `FileReadCapability` / `read_file`), and multi-agent JSON profile store (`infra/agent_profile_store.rs`, 293 LOC; `interface/agent_profile.rs`, 81 LOC).
- Replaced `AgentProfile` / `JsonAgentProfileStore` with a single static `COMPANION_ALLOWED_CAPABILITIES` list and lightweight `AgentToolExecutionContext` in `service/agent/tool_adapter.rs` and `service/dialogue/service.rs`.
- Removed all 3 `service-concrete-layer` test-only exceptions from `Web/scripts/check-core-boundaries.mjs` (0 known debt, 0 service boundary exceptions).
- Net reduction in Stage 3: `-5` Rust files (`-2,327` lines, `elaina-rs/crates` now `259` files / `72,866` lines) and `-23` Web lines (`Web/src` now `147` files / `28,425` lines).
Verified:
- `npm --prefix elaina-rs/Web run build`: passed (`tsc`, all 14 gates with `0` boundary debt, `check-doc-links` 167/167, `vite build`).
- `cargo check --workspace --all-targets`, `cargo check -p elaina-core --lib` (`0` warnings), `cargo test -p elaina-tauri`, `cargo test -p elaina-core --lib` (`service::agent`, `domain::`, `interface::`, plus `60/60` non-DB tests in `service::dialogue`; the 2 DB-backed tests require `ELAINA_DATABASE_URL`).
Real-run result: built exact Windows debug executable (`35.8 MB`, `4.06s` incremental build). Live LLM tool-calling turns and online PostgreSQL tests were not run in this background pass.
Startup sync result: deployed (`deploy-debug.ps1 -NoRestart -SkipWeb` in `5s`, SHA-256 `F9FEF929AD5412CB7E66D58382236272EDBD6ECDE12CA20FE6E1C0CBEB1012F3`).
Problems encountered: added the 4 `AgentRuntimePort` trait methods to test stub `RecordingRuntime` in `tool_adapter.rs`.
Remaining risks/follow-up: proceed next to Stage 4 (flatten `ObjectRegistry` / `AppCommand` / `SecurityGuard` / `bus_mirror` into direct typed Tauri commands & single typed event stream) and Stage 5 (Wave 2/3 frontend/backend runtime performance polish).
Commit: pending (`git config --global --add safe.directory E:/Elaina` required for current Windows user).

---

### Stage 4A Plan — Security Ledger, OS Diagnostics, Readiness Gate & Proactive OS Flattening

Goal:
- Remove legacy OS governance scaffolding (`SecurityGuard`, `SecurityLedger` SQL audit/grants, `ops/diagnostics`, `runtime/readiness_gate`, `service/proactive_os`, `SettingsTabSecurity`, and OS Console Readiness/Security/Diagnostics cards) while preserving fail-closed proactive visual-roast privacy gating, `ProactiveModeId` scheduling/intent semantics, scheduler controls, platform compatibility, memory profile, and self memory release.

Scope:
- **Delete Rust OS-governance modules**:
  - `crates/core/src/interface/security.rs` (`SecurityGuard`, `SecurityDecision`).
  - `crates/core/src/ops/{mod.rs,diagnostics.rs}` (`DiagnosticsBundle`, `BackupRestorePlan`, `SupervisorRecoveryPolicy`) and remove `pub mod ops;` from `crates/core/src/lib.rs`.
  - `crates/core/src/runtime/readiness_gate.rs` (20-check OS readiness gate + `proactive_os_snapshot` + `diagnostics_bundle`).
  - `crates/core/src/runtime/settings/diagnostics.rs` (`readiness_gate`/`diagnostics_bundle`/`proactive_os` reads and security grant / diagnostics bundle writes).
  - `crates/core/src/service/proactive_os.rs` (relocate minimal `ProactiveModeId` enum + `proactive_policy_allows_auto_execute` onto `crates/core/src/runtime/mod.rs` / `scheduler_bridge.rs`).
- **Database & memory layer cleanup (no `DROP TABLE`)**:
  - Remove `SecurityLedger` trait from `crates/core/src/infra/database/mod.rs`, `SecurityGrant` from `crates/core/src/infra/database/models.rs`, `impl SecurityLedger` and `security_audit_log`/`security_grants` reads from `crates/core/src/infra/database/postgres_memory/mod.rs` (existing PostgreSQL tables remain untouched), `security_audit_log` from `service/memory/profile_builder.rs`, and `security_audit_log`/`security_grants` scopes from `runtime/settings/memory.rs`.
- **Replace proactive visual-roast `SecurityGrant` with persisted config boolean**:
  - Add `#[serde(default)] pub proactive_visual_roast_granted: bool` (defaults to `false`) to `CompanionConfig` in `crates/core/src/infra/loader/config.rs`, preserved in `merge_main_settings_for_write` (`runtime/settings/config.rs`) so general settings saves never clobber the dedicated toggle.
  - Update `runtime/settings/proactive.rs` so `set_proactive_visual_roast_grant` persists via `save_runtime_config_vfs` (when `/config` is mounted) and `dispatch_proactive_visual_roast_capture` explicitly enforces `proactive_visual_roast_grant_active()` fail-closed alongside `PrivacyGuard` in `dispatch_gated_glance`.
  - Expose lightweight `"proactive_mode"` read scope (and keep `"set_proactive_mode"` write action) in `runtime/settings/life.rs`.
  - Simplify `AppRuntime::dispatch` and `crates/tauri/src/commands/protocol.rs` by removing `SecurityGuard` ACL checks, capability-grant DB lookups, `EventKind::SecurityAudit`, and `dispatch_authorized`.
- **Web cleanup**:
  - Delete `Web/src/UI/Settings/SettingsTabSecurity.tsx` and `Web/src/Service/settings/securitySettings.ts`.
  - Remove `"security"` tab and security section wiring from `settingsTypes.ts`, `settingsNavigation.ts`, `SettingsPanel.tsx`, `useSettingsController.ts`, `useSettingsPanelBinding.ts`, and `settingsSectionTypes.ts`.
  - Trim `SettingsTabSystemCore.tsx` and `Web/src/Service/settings/systemSettings.ts` to drop Readiness Gate, Security, Proactive OS snapshot, and Diagnostics Bundle cards while keeping Scheduler, Platform Compatibility, Memory Profile, and Self Memory Release.
  - Switch `useCompanionInteractions.ts` and `useCompanionEventBridge.ts` from `getProactiveOs()` to lightweight `getProactiveMode()`, and remove retired security/readiness/diagnostics/proactive-OS types and methods from `Web/src/Service/commandBus.ts`.
  - Update `Web/scripts/check-release-gate.mjs` to remove assertions on the retired `readiness_gate.rs`, `proactive_os.rs`, and `ops/diagnostics.rs` files.

Affected surfaces:
- `elaina-rs/crates/core/src/{lib.rs,ops/**,interface/{mod.rs,event.rs,bus_mirror.rs,security.rs},service/{mod.rs,proactive_os.rs,memory/profile_builder.rs}}`
- `elaina-rs/crates/core/src/infra/{loader/{config.rs,bootstrap.rs},database/{mod.rs,models.rs,postgres_memory/mod.rs}}`
- `elaina-rs/crates/core/src/runtime/{mod.rs,helpers.rs,readiness_gate.rs,scheduler_bridge.rs,tests.rs,settings/{mod.rs,read.rs,write.rs,config.rs,diagnostics.rs,life.rs,memory.rs,proactive.rs}}`
- `elaina-rs/crates/tauri/src/{lib.rs,commands/protocol.rs}`
- `elaina-rs/Web/src/{Service/{commandBus.ts,settingsTypes.ts,useSettingsController.ts,useSettingsPanelBinding.ts,useCompanionEventBridge.ts,useCompanionInteractions.ts,tts.ts,settings/{securitySettings.ts,settingsSectionTypes.ts,systemSettings.ts}},UI/{SettingsPanel.tsx,Settings/{SettingsTabSecurity.tsx,SettingsTabSystemCore.tsx,settingsNavigation.ts}}}`
- `elaina-rs/Web/scripts/check-release-gate.mjs`
- `elaina-rs/Docs/programs/COMPANION_RP_ARCHITECTURE_FLATTENING_PLAN.md`

Path/OS compatibility check:
- No hard-coded paths or single-OS lock-in; `proactive_visual_roast_granted` persists through the cross-OS `VfsMount` config writer.

Implementation steps:
1. Delete retired Rust files (`interface/security.rs`, `ops/{mod.rs,diagnostics.rs}`, `runtime/readiness_gate.rs`, `runtime/settings/diagnostics.rs`, `service/proactive_os.rs`) and retired Web files (`SettingsTabSecurity.tsx`, `securitySettings.ts`).
2. Update Rust core (`lib.rs`, `interface/*`, `infra/*`, `service/*`, `runtime/*`) and Tauri (`lib.rs`, `commands/protocol.rs`) to remove `SecurityGuard`/`SecurityLedger`/diagnostics/readiness gate, relocate `ProactiveModeId`, and wire `CompanionConfig.proactive_visual_roast_granted`.
3. Update Web settings/hooks/commandBus and `Web/scripts/check-release-gate.mjs`.
4. Verify with `npm --prefix elaina-rs/Web run build`, `cargo check --workspace --all-targets`, `cargo check -p elaina-core --lib`, `cargo test -p elaina-tauri`, targeted `cargo test -p elaina-core --lib`, and `deploy-debug.ps1 -NoRestart -SkipWeb`.

Verification:
- `npm --prefix elaina-rs/Web run build`
- `cargo check --workspace --all-targets` & `cargo check -p elaina-core --lib` (`0` warnings)
- `cargo test -p elaina-tauri` & `cargo test -p elaina-core --lib` (`domain::`, `interface::`, `service::agent`, non-DB `service::dialogue`)

Real-run plan:
- Build Windows debug binary with embedded `Web/dist`, run automated Web/Rust/Tauri suites, and sync to `Startup/`. Live GUI/DB/desktop-capture tests remain unverified in background runs.

Startup sync plan:
- `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb`

Rollback/follow-up risks:
- Existing PostgreSQL `security_audit_log` and `security_grants` tables remain untouched on disk (no `DROP TABLE`).
- Users who previously enabled visual roast via `security_grants` will see the toggle default safely to `false` until re-enabled once in Lumos settings (fail-closed).
- Stage 4B will unify the dual event stream (`bus_mirror.rs`) and replace the 125 Hz `ObjectRegistry` click-through loop.

### Stage 4A Results

Changed:
- Deleted legacy OS governance modules: `crates/core/src/interface/security.rs`, `crates/core/src/ops/{mod.rs,diagnostics.rs}`, `crates/core/src/runtime/readiness_gate.rs`, `crates/core/src/runtime/settings/diagnostics.rs`, `crates/core/src/service/proactive_os.rs`, `Web/src/UI/Settings/SettingsTabSecurity.tsx`, and `Web/src/Service/settings/securitySettings.ts`.
- Removed `SecurityLedger` trait / `SecurityGrant` / `impl SecurityLedger` from `infra/database/{mod.rs,models.rs,postgres_memory/mod.rs}` (existing PostgreSQL tables untouched; no `DROP TABLE`) and `SecurityGuard` / `EventKind::SecurityAudit` / `dispatch_authorized` from `AppRuntime` and `crates/tauri/src/commands/protocol.rs`.
- Relocated minimal `ProactiveModeId` onto `crates/core/src/runtime/mod.rs` and `proactive_policy_allows_auto_execute` onto `scheduler_bridge.rs`; replaced the proactive visual-roast DB grant with fail-closed `CompanionConfig.proactive_visual_roast_granted` (preserved across general config writes).
- Removed the `"security"` tab and Readiness/Security/Diagnostics cards from `SettingsPanel.tsx` / `SettingsTabSystemCore.tsx`; switched `useCompanionInteractions.ts` & `useCompanionEventBridge.ts` to lightweight `getProactiveMode()`.
- Net reduction in Stage 4A: `-6` Rust files (`-1,758` lines, `crates/` now `253` files / `71,108` lines) and `-2` Web files (`-747` lines, `Web/src` now `145` files / `27,678` lines).
Verified:
- `npm --prefix elaina-rs/Web run build`: passed (`tsc`, all 14 gates with `0` boundary debt, `check-doc-links` 167/167, `vite build`).
- `cargo check --workspace --all-targets`, `cargo check -p elaina-core --lib` (`0` warnings), `cargo test -p elaina-tauri`, `cargo test -p elaina-core --lib` (`domain::`, `interface::`, `service::agent::`, `runtime::scheduler_bridge::`).
Real-run result: built exact Windows debug executable (`35.56 MB`, `4.41s` incremental build). Live GUI, desktop capture, and online PostgreSQL DB tests were not run in this background pass.
Startup sync result: deployed (`deploy-debug.ps1 -NoRestart -SkipWeb` in `6s`, SHA-256 `93BFCCAB31B87FBC9431B611B807772CE9024C025FA3E642EB6FF673B5109045`).
Problems encountered: updated `runtime/settings/handbook.rs` (dropped removed `authorize_command_with_audit`), removed unused `use helpers::*;` in `runtime/mod.rs`, and pointed `check-release-gate.mjs` window-command check at `interface/command.rs`.
Remaining risks/follow-up: proceed next to Stage 4B (remove `bus_mirror.rs` dual event emission and replace 125 Hz `ObjectRegistry` click-through loop with cached hit-test rects).
Commit: pending (`git config --global --add safe.directory E:/Elaina` required for current Windows user).

---

### Stage 4B Plan — Single Typed IPC Event Stream & Lock-Free 125 Hz Hit-Test Loop

Goal:
- Eliminate redundant dual IPC event emissions and double-JSON string serialization between Tauri and WebView2, multiplex all frontend `"object-event"` subscribers onto a single shared Tauri listener, and eliminate the 125 Hz `ObjectRegistry` lock + 35-object metadata clone storm in the desktop click-through loop.

Scope:
- **Single IPC event transport & zero double-JSON encoding**:
  - In `crates/tauri/src/lib.rs`, forward only `AppEvent::Object` (`"object-event"`) and `AppEvent::Semantic` (`"semantic-event"`) over Tauri IPC — stop emitting dead legacy `"dialogue-event"`, `"multimodal-event"`, and `"ui-event"` channels (all `Dialogue`/`Multimodal`/`Ui` events are already mirrored onto `AppEvent::Object`).
  - Pass `&o` and `&s` directly to `app_handle.emit(...)` instead of pre-serializing with `serde_json::to_string`, eliminating double-JSON encoding on Rust and `JSON.parse` on JS for every streamed token.
  - Remove retired `LEGACY_*_EVENT_CHANNEL` constants from `crates/core/src/interface/protocol.rs`.
- **Frontend single `"object-event"` multiplexer**:
  - In `Web/src/Service/eventBus.ts`, replace per-caller `safeListen("object-event", ...)` registrations with a module-level ref-counted singleton listener + `Set<Handler>` subscriber fan-out.
  - Remove dead `"dialogue-event"`, `"multimodal-event"`, and `"ui-event"` listeners and unused legacy handler props (`onZhToken`..`onAsrResult`); route `listenForSkinChanges`, `listenForWardrobeConflict`, and `wireCompanionEventBus` UI events (`skin_changed`, `skin_cache_refreshed`, `browser_open`, `browser_close`, `wardrobe_conflict`, `character_changed`, `external_process_crashed`) through the single `"object-event"` stream (`payload.domain === "ui"`).
  - Switch `Web/src/UI/Theater/TheaterWindow.tsx` from raw `safeListen("object-event", ...)` to shared `listenObjectEvents`.
- **Zero-allocation, lock-free steady-state 125 Hz click-through loop**:
  - Store `pub hit_test_sources: Vec<Arc<dyn crate::interface::renderer::HitTestSource>>` directly on `AppContext` in `crates/core/src/infra/loader/bootstrap.rs` (holding the 3 renderable surfaces: `RenderableMascot`, `RenderableBubble`, `RenderableToolbar`).
  - Remove write-only dead field `last_pointer_position` from `AppState` in `crates/tauri/src/lib.rs`, and replace `webview_css_pixel_ratio: Option<f64>` with an `AtomicU64` (`0` = unset, else `f64::to_bits()`) read in `crates/tauri/src/lib.rs` and updated in `crates/tauri/src/commands/window.rs`.
  - In the 125 Hz click-through task, iterate directly over the 3 cached `hit_test_sources` with zero `ManagedAppState` lock and zero `ObjectRegistry` lock/clones on steady-state pointer moves.

Affected surfaces:
- `elaina-rs/crates/core/src/infra/loader/bootstrap.rs`
- `elaina-rs/crates/core/src/interface/protocol.rs`
- `elaina-rs/crates/tauri/src/{lib.rs,commands/window.rs}`
- `elaina-rs/Web/src/{Service/eventBus.ts,UI/Theater/TheaterWindow.tsx}`
- `elaina-rs/Docs/programs/COMPANION_RP_ARCHITECTURE_FLATTENING_PLAN.md`

Path/OS compatibility check:
- All changes are cross-platform (Windows/Linux/macOS); click-through hit-test uses platform-neutral `HitTestSource` trait and `std::sync::atomic::AtomicU64`.

Implementation steps:
1. Add `hit_test_sources` to `AppContext` in `bootstrap.rs` and remove retired legacy channel constants from `protocol.rs`.
2. Update `crates/tauri/src/lib.rs` and `crates/tauri/src/commands/window.rs`: atomic `webview_css_pixel_ratio`, remove dead `last_pointer_position`, lock-free cached `hit_test_sources` loop, direct typed Tauri `emit` for `object-event` & `semantic-event`.
3. Consolidate `Web/src/Service/eventBus.ts` onto a single ref-counted `"object-event"` multiplexer and update `TheaterWindow.tsx`.
4. Verify with `npm --prefix elaina-rs/Web run build`, `cargo check --workspace --all-targets`, `cargo check -p elaina-core --lib`, `cargo test -p elaina-tauri`, `cargo test -p elaina-core --lib interface::`, and `deploy-debug.ps1 -NoRestart -SkipWeb`.

Verification:
- `npm --prefix elaina-rs/Web run build`
- `cargo check --workspace --all-targets` & `cargo check -p elaina-core --lib` (`0` warnings)
- `cargo test -p elaina-tauri` & `cargo test -p elaina-core --lib interface::`

Real-run plan:
- Build Windows debug binary with embedded `Web/dist`, run automated Web/Rust/Tauri suites, and deploy to `Startup/`. Live pointer click-through and live streaming UI playback remain unverified in background runs.

Startup sync plan:
- `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb`

Rollback/follow-up risks:
- `EventBus::emit` still preserves raw + mirrored events internally for Rust core tests; external Tauri IPC only forwards `object-event` and `semantic-event`.
- Stage 4C will flatten `ObjectRegistry` / `AppCommand` / `commandBus.ts` into direct typed Tauri commands.

### Stage 4B Results

Changed:
- Cached the 3 interactive overlay `HitTestSource` instances (`RenderableMascot`, `RenderableBubble`, `RenderableToolbar`) directly on `AppContext.hit_test_sources` (`infra/loader/bootstrap.rs`).
- Removed dead write-only `last_pointer_position` from `AppState`, converted `webview_css_pixel_ratio` to an `AtomicU64` (`crates/tauri/src/{lib.rs,commands/window.rs}`), and eliminated both `ManagedAppState` locking and `ObjectRegistry::list_objects()` / 35-object cloning from the steady-state 125 Hz click-through loop.
- Stopped emitting dead legacy `"dialogue-event"`, `"multimodal-event"`, and `"ui-event"` Tauri IPC channels and eliminated double-JSON string serialization by emitting typed `&ObjectEvent` and `&SemanticEvent` structs directly (`crates/tauri/src/lib.rs`, `interface/protocol.rs`).
- Consolidated `Web/src/Service/eventBus.ts` onto a single ref-counted `"object-event"` multiplexer routing UI events (`domain: "ui"`) alongside object events, removed dead legacy dialogue/multimodal handlers, and switched `TheaterWindow.tsx` to `listenObjectEvents`.
- Codebase state after Stage 4B: Rust `253` files / `71,113` lines; Web `145` files / `27,648` lines (`-30` Web lines).
Verified:
- `npm --prefix elaina-rs/Web run build`: passed (`tsc`, all 14 gates with `0` boundary debt, `check-doc-links` 167/167, `vite build`).
- `cargo check --workspace --all-targets`, `cargo check -p elaina-core --lib` (`0` warnings), `cargo test -p elaina-tauri`, `cargo test -p elaina-core --lib interface::` (`11/11` passed).
Real-run result: built exact Windows debug executable (`35.54 MB`, `3.86s` incremental build). Live desktop click-through and streaming playback were not run in this background pass.
Startup sync result: deployed (`deploy-debug.ps1 -NoRestart -SkipWeb` in `5s`, SHA-256 `2275C07D2B2FEFD59DABBFBF61C324D8FD467A3FFC8A982B7C84AFC0913C076F`).
Problems encountered: none.
Remaining risks/follow-up: proceed next to Stage 4C (prune dead protocol `CommandKind` variants / unused lifecycle & registry wrappers) and Stage 5 (Wave 2/3 frontend & backend runtime performance polish).
Commit: pending (`git config --global --add safe.directory E:/Elaina` required for current Windows user).

---

### Stage 4C Plan — Prune Retired Protocol Commands, Lifecycle Trait & Dead Custom-Agent Paths

Goal:
- Remove remaining retired protocol/plugin/Python-supervisor/Stardust-room command variants, unused `Lifecycle` trait, and dead `CustomAgent` / `chat_custom` execution paths across `crates/core` and `Web/src/Service/commandBus.ts`, while keeping the tested `dispatch_app_command` transport contract intact for all active companion, settings, and theater workflows.

Scope:
- **Delete unused trait**:
  - Delete `crates/core/src/interface/lifecycle.rs`, remove `pub mod lifecycle; pub use lifecycle::*;` from `crates/core/src/interface/mod.rs`, and remove `as_lifecycle` + `ObjectType::Plugin` from `crates/core/src/interface/object.rs`.
- **Prune 13 retired `CommandKind` variants**:
  - Remove `DialogueCustomAgent`, `SpeechRuntimeModeRead`, `SpeechRuntimeModeSet`, `SpeechServiceStart`, `SpeechServiceStartAll`, `SpeechServiceStop`, `SpeechServiceRestart`, `SpeechServiceLogs`, `SpeechServiceRecover`, `SpeechServiceActivate`, `PluginEnable`, `PluginDisable`, and `PluginInvoke` from `crates/core/src/interface/command.rs` and the matching union members + unused `ServiceLogTail` from `Web/src/Service/commandBus.ts`.
  - Simplify `TtsService::handle_command` (`crates/core/src/service/speech/tts.rs`) to handle only active commands (`SpeechSynthesize`, `SpeechServiceStatus`, `SpeechProviderMatrix`).
- **Delete dead `CustomAgent` / `chat_custom` execution path**:
  - Remove `DialogueCommand::CustomAgent` and `DialogueExecutor::custom` from `crates/core/src/engine/dialogue_engine.rs` (plus unused `oneshot` import).
  - Remove `CommandKind::DialogueCustomAgent` from `crates/core/src/interface/dialogue_ownership.rs`.
  - Remove dead `LumosDialogueService::chat_custom` from `crates/core/src/service/dialogue/service.rs` and dead `custom_chat` / `extract_custom_reply` from `crates/core/src/service/model_execution.rs`.

Affected surfaces:
- `elaina-rs/crates/core/src/interface/{mod.rs,lifecycle.rs,object.rs,command.rs,dialogue_ownership.rs}`
- `elaina-rs/crates/core/src/engine/dialogue_engine.rs`
- `elaina-rs/crates/core/src/service/{speech/tts.rs,dialogue/service.rs,model_execution.rs}`
- `elaina-rs/Web/src/Service/commandBus.ts`
- `elaina-rs/Docs/programs/COMPANION_RP_ARCHITECTURE_FLATTENING_PLAN.md`

Path/OS compatibility check:
- Pure protocol/type pruning with no OS-specific behavior.

Implementation steps:
1. Delete `crates/core/src/interface/lifecycle.rs`.
2. Edit `interface/{mod.rs,object.rs,command.rs,dialogue_ownership.rs}`, `engine/dialogue_engine.rs`, `service/{speech/tts.rs,dialogue/service.rs,model_execution.rs}`, and `Web/src/Service/commandBus.ts`.
3. Verify with `npm --prefix elaina-rs/Web run build`, `cargo check --workspace --all-targets`, `cargo check -p elaina-core --lib`, `cargo test -p elaina-tauri`, `cargo test -p elaina-core --lib engine::dialogue_engine` & `interface::` & `service::speech::tts::`, and `deploy-debug.ps1 -NoRestart -SkipWeb`.

Verification:
- `npm --prefix elaina-rs/Web run build`
- `cargo check --workspace --all-targets` & `cargo check -p elaina-core --lib` (`0` warnings)
- `cargo test -p elaina-tauri` & targeted `cargo test -p elaina-core --lib`

Real-run plan:
- Build Windows debug binary with embedded `Web/dist`, run automated Web/Rust/Tauri suites, and deploy to `Startup/`.

Startup sync plan:
- `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb`

Rollback/follow-up risks:
- Retired wire strings (e.g., `plugin_invoke`, `speech_service_restart`) now deserialize into `CommandKind::Custom(...)` and are rejected as unsupported by handlers rather than having dedicated enum variants.
- Proceed next to Stage 5 (Wave 2/3 frontend & backend runtime performance optimization).

### Stage 4C Results

Changed:
- Deleted unused `crates/core/src/interface/lifecycle.rs` (`Lifecycle` trait), `as_lifecycle`, and `ObjectType::Plugin` from `interface/{mod.rs,object.rs}`.
- Removed 13 retired `CommandKind` variants (`DialogueCustomAgent`, `SpeechRuntimeModeRead/Set`, `SpeechServiceStart/StartAll/Stop/Restart/Logs/Recover/Activate`, `PluginEnable/Disable/Invoke`) from `interface/command.rs`, `service/speech/tts.rs`, `interface/dialogue_ownership.rs`, and `Web/src/Service/commandBus.ts` (plus unused `ServiceLogTail`).
- Removed dead `DialogueCommand::CustomAgent`, `DialogueExecutor::custom`, `RequestCancellation` (`engine/dialogue_engine.rs`), `LumosDialogueService::chat_custom` (`service/dialogue/service.rs`), and `custom_chat` / `extract_custom_reply` (`service/model_execution.rs`).
- Net reduction in Stage 4C: `-1` Rust file (`-348` lines, `crates/` now `252` files / `70,765` lines) and `-17` Web lines (`Web/src` now `145` files / `27,631` lines).
Verified:
- `npm --prefix elaina-rs/Web run build`: passed (`tsc`, all 14 gates with `0` boundary debt, `check-doc-links` 167/167, `vite build`).
- `cargo check --workspace --all-targets`, `cargo check -p elaina-core --lib` (`0` warnings), `cargo test -p elaina-tauri`, `cargo test -p elaina-core --lib` (`engine::dialogue_engine`, `interface::`, `service::speech::tts::`).
Real-run result: built exact Windows debug executable (`35.48 MB`). Live GUI/API runs were not executed in this background pass.
Startup sync result: deployed (`deploy-debug.ps1 -NoRestart -SkipWeb`, SHA-256 `2CBEAFABEEDCD3D857D237351112C357683729FA7B7318977AC96A2EC80C284C`).
Problems encountered: removed `RequestCancellation` dead-code warning left after deleting `CustomAgent` in `dialogue_engine.rs`.
Remaining risks/follow-up: proceed next to Stage 5A (backend hot-path pooling/caching/static regexes) and Stage 5B (frontend render/listener/bundle optimizations).
Commit: pending (`git config --global --add safe.directory E:/Elaina` required for current Windows user).

---

### Stage 5A Plan — Backend Hot-Path Pooling, Config/Persona Caching, Static Regexes & Idle Thread Removal

Goal:
- Eliminate per-turn TLS/HTTP2 client teardown, per-turn YAML config & persona disk reloads, hot-loop regex recompilation, and idle OS thread spawning for unavailable native TTS backends.

Scope:
- **Shared HTTP/2 + TLS connection pool** (`crates/core/src/infra/providers/openai_compat_client.rs`):
  - Replace per-instance `HttpClient::builder()...build()` in `OpenAiCompatClient::new` with a process-wide `OnceLock<HttpClient>` (`pool_idle_timeout(90s)`, `tcp_keepalive(30s)`, `redirect(Policy::none())`) and apply `default_timeout_seconds` / per-model timeout per request in `request_for_model`.
- **Eliminate per-turn disk config & persona reloads**:
  - Switch `LumosDialogueService::current_config` (`service/dialogue/service.rs`) and `AppRuntime::execute_life_intent` (`runtime/scheduler_bridge.rs`) from `load_runtime_config(&get_config_dir())` to the atomically updated in-memory `Arc<RwLock<RuntimeConfig>>`.
  - Cache `(skin, persona_prompt)` in a `Mutex<Option<(String, String)>>` on `LumosDialogueService` so `effective_persona_prompt` only reads disk when `skin` actually changes.
- **Static compiled regexes & shared search client**:
  - Hoist constant `Regex::new(...)` calls into `std::sync::OnceLock<Regex>` across `infra/public_page.rs`, `service/agent/web_search.rs` (plus shared `OnceLock<reqwest::Client>` in `search_brave`), `service/speech/asr_provider.rs`, `runtime/diary.rs`, and `service/agent/continuity.rs`.
- **Skip idle OS thread for unavailable native TTS backend** (`crates/tts-native/src/lifecycle.rs`):
  - When `!backend.capability().available`, return a lightweight handle (`tx: None`) that answers `status()`, `demote_l1()`, `unload_l2()`, `interrupt()`, and returns `NativeTtsError::BackendUnavailable` on `prewarm()`/`synthesize()` without spawning an idle `elaina-tts-native-actor` OS thread.

Affected surfaces:
- `elaina-rs/crates/core/src/infra/{providers/openai_compat_client.rs,public_page.rs}`
- `elaina-rs/crates/core/src/service/{dialogue/service.rs,agent/{web_search.rs,continuity.rs},speech/asr_provider.rs}`
- `elaina-rs/crates/core/src/runtime/{diary.rs,scheduler_bridge.rs}`
- `elaina-rs/crates/tts-native/src/lifecycle.rs`
- `elaina-rs/Docs/programs/COMPANION_RP_ARCHITECTURE_FLATTENING_PLAN.md`

Path/OS compatibility check:
- All changes use standard cross-platform Rust primitives (`std::sync::OnceLock`, `reqwest::Client`).

Implementation steps:
1. Update `openai_compat_client.rs`, `service/dialogue/service.rs`, `runtime/scheduler_bridge.rs`, `public_page.rs`, `web_search.rs`, `asr_provider.rs`, `diary.rs`, `continuity.rs`, and `crates/tts-native/src/lifecycle.rs`.
2. Verify with `cargo check --workspace --all-targets`, `cargo check -p elaina-core --lib`, `cargo test -p elaina-tts-native`, `cargo test -p elaina-tauri`, targeted `cargo test -p elaina-core --lib` (`infra::providers::`, `infra::public_page`, `service::agent::`, non-DB `service::dialogue::`), and `deploy-debug.ps1 -NoRestart -SkipWeb`.

Verification:
- `cargo check --workspace --all-targets` & `cargo check -p elaina-core --lib` (`0` warnings)
- `cargo test -p elaina-tts-native` & `cargo test -p elaina-tauri`
- `cargo test -p elaina-core --lib` (providers, public_page, agent, dialogue non-DB)

Real-run plan:
- Build Windows debug binary with embedded `Web/dist`, run automated Rust test suites, and sync to `Startup/`. Live remote LLM latency measurements are not run in this background pass.

Startup sync plan:
- `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb`

Rollback/follow-up risks:
- Manual out-of-band edits to `Config/setting.yaml` on disk while the app is running now require a settings save or restart (in-app settings writes already update `shared_config` atomically).
- Proceed next to Stage 5B (frontend render/listener/bundle optimizations).

### Stage 5A Results

Changed:
- Shared a process-wide `OnceLock<reqwest::Client>` connection pool (`pool_idle_timeout(90s)`, `tcp_keepalive(30s)`) in `infra/providers/openai_compat_client.rs` with per-request model/provider timeout in `request_for_model`, eliminating per-turn TLS/HTTP2 pool teardown.
- Switched `LumosDialogueService::current_config` (`service/dialogue/service.rs`) and `AppRuntime::execute_life_intent` (`runtime/scheduler_bridge.rs`) from per-turn disk YAML reloads to in-memory `Arc<RwLock<RuntimeConfig>>`, and cached `(skin, persona_prompt)` in `LumosDialogueService`.
- Hoisted hot-path constant `Regex::new` calls to `OnceLock<Regex>` in `infra/public_page.rs`, `service/agent/web_search.rs` (plus shared `OnceLock<reqwest::Client>`), `service/speech/asr_provider.rs`, `runtime/diary.rs`, and `service/agent/continuity.rs`.
- Updated `TtsActorHandle::spawn` (`crates/tts-native/src/lifecycle.rs`) to skip spawning the idle `elaina-tts-native-actor` OS thread when `backend.capability().status == CapabilityStatus::Unsupported`.
Verified:
- `cargo check --workspace --all-targets`, `cargo check -p elaina-core --lib` (`0` warnings), `cargo test -p elaina-tts-native`, `cargo test -p elaina-tauri`, `cargo test -p elaina-core --lib` (`infra::providers::`, `infra::public_page`, `service::agent::` `31/31` non-network tests passed).
Real-run result: Rust workspace and unit suites passed; Startup sync deferred until Stage 5B bundle build completes in the next step. Live remote LLM latency measurements were not run in this background pass.
Problems encountered: none.
Remaining risks/follow-up: proceed immediately to Stage 5B (frontend render/listener/bundle optimizations) and final Startup sync.
Commit: pending (`git config --global --add safe.directory E:/Elaina` required for current Windows user).

---

### Stage 5B Plan — Frontend Render Sync, Hit-Test Mask Cache, Hook Memoization & Bundle Splitting

Goal:
- Eliminate GPU→CPU `getImageData` stalls on every mascot `pointermove`/`wheel` event, replace 250 ms polling intervals with event-driven / `ResizeObserver` updates, stabilize hot hook return identities, isolate the 42 Hz `TheaterWindow` typewriter loop, decouple `MainWindow` from `useSettingsController`, and lazy-load `LumosHandbook` & `SetupWizard` to shrink the main JS bundle.

Scope:
- **Cached downsampled alpha mask (`Web/src/components/MascotCanvas/AlphaHitTest.ts` & `MascotCanvas.tsx`)**:
  - Cache `{ width, height, data }` in a `WeakMap<HTMLCanvasElement, CachedAlphaMask>` inside `characterHitRegions` and read directly from RAM inside `isCharacterPixel` (falling back to `getImageData` only when uncached so direct canvas tests remain identical); clear cache on `MascotCanvas` cleanup.
- **Event-driven render sync (`HitRegionRegistry.ts`, `useToolbarRenderSync.ts`, `SpeechBubble.tsx`)**:
  - Add subscriber notifications to `HitRegionRegistry` and subscribe in `useToolbarRenderSync` alongside `window` `resize` and a low-frequency 1000 ms safety fallback (4× fewer idle wakeups).
  - Replace the 250 ms `setInterval` in `SpeechBubble.tsx` with `ResizeObserver` + `window` `resize` (0 Hz idle polling).
- **Hook identity memoization (`useCompanionAudio.ts`, `useCompanionDialogueStream.ts`)**:
  - Wrap return objects in `useMemo` (and `getCurrentTurnId` in `useCallback`) so downstream effects do not reset timers or re-subscribe on unrelated renders.
- **MainWindow decoupling & lazy splitting (`App.tsx`, `CompanionStage.tsx`)**:
  - Replace `useSettingsController` in `MainWindow` (`App.tsx`) with lightweight `useTtsServiceSettings` + a single `getProactiveVisualRoastGrant()` read so `MainWindow` no longer mounts 6 unused settings domain hooks.
  - Lazy-load `SetupWizard` (`App.tsx`) and `LumosHandbook` (`CompanionStage.tsx`) with `React.lazy` + `Suspense`, mounting `LumosHandbook` only while open.
- **Isolate 42 Hz Theater typewriter (`TheaterWindow.tsx`)**:
  - Extract a self-contained `<TheaterTypewriterText>` child component owning the 24 ms reveal timer so `TheaterWindow` root re-renders once per beat instead of 42 times per second.

Affected surfaces:
- `elaina-rs/Web/src/components/{MascotCanvas/AlphaHitTest.ts,MascotCanvas.tsx}`
- `elaina-rs/Web/src/Renderer/{HitRegionRegistry.ts,useToolbarRenderSync.ts}`
- `elaina-rs/Web/src/UI/{SpeechBubble.tsx,CompanionStage.tsx,Theater/TheaterWindow.tsx}`
- `elaina-rs/Web/src/Service/{useCompanionAudio.ts,useCompanionDialogueStream.ts}`
- `elaina-rs/Web/src/App.tsx`
- `elaina-rs/Docs/programs/COMPANION_RP_ARCHITECTURE_FLATTENING_PLAN.md`

Path/OS compatibility check:
- Standard browser DOM APIs (`WeakMap`, `ResizeObserver`, `React.lazy`); fully cross-platform across WebView2 / WebKitGTK / WKWebView.

Implementation steps:
1. Update `AlphaHitTest.ts`, `MascotCanvas.tsx`, `HitRegionRegistry.ts`, `useToolbarRenderSync.ts`, `SpeechBubble.tsx`.
2. Update `useCompanionAudio.ts`, `useCompanionDialogueStream.ts`, `App.tsx`, `CompanionStage.tsx`, and `TheaterWindow.tsx`.
3. Verify with `npm --prefix elaina-rs/Web run build`, `cargo check --workspace --all-targets`, and `deploy-debug.ps1 -NoRestart -SkipWeb`.

Verification:
- `npm --prefix elaina-rs/Web run build` (`tsc`, all 14 gates including `check:render-sync`, `check:speech-lifecycle`, `check:window-shell`, `check:lumos`, `vite build`)
- `cargo check --workspace --all-targets` & `deploy-debug.ps1 -NoRestart -SkipWeb`

Real-run plan:
- Build production `Web/dist`, embed into Windows debug binary, run all automated Web & Rust gates, and sync to `Startup/`. Live FPS/memory profiling in WebView2 remains unverified in background runs.

Startup sync plan:
- `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb`

Rollback/follow-up risks:
- `MascotCanvas` WebGL2 or native `wgpu` + DirectComposition Stage P0 spike remains an optional next-phase investment documented in `PERFORMANCE_OPTIMIZATION_AND_RENDERER_PLAN.md`.

### Stage 5B Results

Changed:
- Added a `WeakMap` downsampled alpha-mask cache in `Web/src/components/MascotCanvas/AlphaHitTest.ts` (cleared on `MascotCanvas` unmount) so `isCharacterPixel` reads alpha directly from RAM on `pointermove`/`wheel` instead of stalling GPU→CPU with `getImageData(x, y, 1, 1)`.
- Added event-driven subscriber notifications to `HitRegionRegistry.ts`, switched `useToolbarRenderSync.ts` from 250 ms polling to registry-driven + `resize` + 1000 ms fallback, and replaced the 250 ms `setInterval` in `SpeechBubble.tsx` with `ResizeObserver` + `window` `resize`.
- Memoized return objects in `useCompanionAudio.ts` and `useCompanionDialogueStream.ts` (`useMemo` + stable `getCurrentTurnId`).
- Decoupled `MainWindow` (`App.tsx`) from mounting the full `useSettingsController` (replaced with `useTtsServiceSettings` + lightweight `getProactiveVisualRoastGrant` read), lazy-loaded `SetupWizard` (`App.tsx`) and `LumosHandbook` (`CompanionStage.tsx`, mounted only while open), and isolated the 24 ms typewriter loop in `TheaterWindow.tsx` into `<TheaterTypewriterText>`.
- Final totals after Stages 1A–5B: Rust `252` files / `70,846` lines (down from `333` files / `98,349` lines, `-27,503` LOC / `-28.0%`); Web `145` files / `27,789` lines (down from `175` files / `33,535` lines, `-5,746` LOC / `-17.1%`); `Web/dist` `0.98 MB` (`12` files, down from `6.93 MB`, `-85.9%`; main `index-*.js` reduced from `567.88 kB` to `533.22 kB` / `176.35 kB` gzip).
Verified:
- `npm --prefix elaina-rs/Web run build`: passed (`tsc`, all 14 gates with `0` boundary debt, `check-doc-links` 167/167, `vite build` in `1.81s`).
- `cargo check --workspace --all-targets`, `cargo check -p elaina-core --lib` (`0` warnings), `cargo test -p elaina-tts-native`, `cargo test -p elaina-tauri`, targeted `cargo test -p elaina-core --lib`.
Real-run result: built exact Windows debug executable (`35.5 MB`, `3.60s` incremental build). Live GUI/audio/FPS/WebView2 profiling, live LLM/TTS API calls, and online PostgreSQL DB tests were not run in this background pass.
Startup sync result: deployed (`deploy-debug.ps1 -NoRestart -SkipWeb` in `5s`, SHA-256 `DADF8B5C0C640FE06E47C205E5CBFA8092844289B14CDF6D2690126F1397C6CF`).
Problems encountered: fixed `runtime.setTtsServiceBusy` prop binding in `App.tsx` during `MainWindow` decoupling.
Remaining risks/follow-up: optional next phase is `MascotCanvas` WebGL2 or native `wgpu` + DirectComposition renderer spike (`PERFORMANCE_OPTIMIZATION_AND_RENDERER_PLAN.md`), plus running `git config --global --add safe.directory E:/Elaina` to commit the verified working tree.
Commit: pending (`git config --global --add safe.directory E:/Elaina` required for current Windows user).

---

### Live PostgreSQL & Runtime Verification Follow-Up Plan

Goal:
- Run the full PostgreSQL-backed `elaina-core` test suite against isolated temporary schemas and fix the stale provider count expectation (`+ 2` → `+ 1` for `TtsElainaNative` after Stage 2 retired the two Python TTS providers) in `crates/core/src/infra/loader/bootstrap.rs`, plus run real-browser Playwright UI checks and collect live process telemetry on the user's running `elaina-tauri-debug.exe`.

Affected surfaces:
- `elaina-rs/crates/core/src/infra/loader/bootstrap.rs`
- `elaina-rs/Web/scripts/check-theater-stage.mjs`
- `elaina-rs/Web/scripts/check-loading-readiness.mjs`
- `elaina-rs/Web/scripts/check-settings-appearance.mjs`
- `elaina-rs/Docs/programs/COMPANION_RP_ARCHITECTURE_FLATTENING_PLAN.md`

Verification:
- `cargo test -p elaina-core --lib` (with `ELAINA_DATABASE_URL` loaded from `.env`, isolated schemas)
- Real-browser Playwright UI checks (`check:lumos-ui` scripts + `check-theater-stage.mjs` + `check-startup-opening.mjs`)
- Live process telemetry inspection (`elaina-tauri-debug.exe` PID, RAM, CPU, WebView2 children, Python=0, PostgreSQL sockets)

#### Live PostgreSQL & Runtime Verification Results

What changed:
- Fixed stale built-in provider count assertion in `elaina-rs/crates/core/src/infra/loader/bootstrap.rs` (`providers.len() + 2` → `+ 1` for `TtsElainaNative` after Stage 2 retired the two local Python TTS providers).
- Updated 3 Stage 2/4B-affected test scripts to match the current architecture without weakening behavior checks:
  - `elaina-rs/Web/scripts/check-theater-stage.mjs` (check `listenObjectEvents(` multiplexer instead of raw `safeListen<string>("object-event"`).
  - `elaina-rs/Web/scripts/check-loading-readiness.mjs` (gate controllable readiness probe on `speech_service_status` instead of retired `speech_service_start`, accept `✦` star glyph, and evaluate gradient stops for the 7:1 contrast check).
  - `elaina-rs/Web/scripts/check-settings-appearance.mjs` (use `elaina-native-tts` instead of retired `style-bert-vits2-jpextra`/`gpt-sovits-v5dev`).

Verified:
- Full PostgreSQL-backed `elaina-core` library suite (`cargo test -p elaina-core --lib -- --test-threads=4` against isolated temporary schemas via `.env` `ELAINA_DATABASE_URL`): **366 passed, 0 failed, 9 ignored** in `5.31s`.
- Live process telemetry on user's running `Startup/elaina-tauri-debug.exe` (`PID 7136`, SHA-256 `DADF8B5C0C640FE06E47C205E5CBFA8092844289B14CDF6D2690126F1397C6CF`):
  - **Python child processes**: `0`.
  - **PostgreSQL**: running (12 processes), `PID 7136` holding 2 established TCP sockets to `127.0.0.1:5432`; `life_state.json` and `scheduler_state.json` actively ticking.
  - **Rust host (`PID 7136`)**: Working Set `90.1 MB` (Private `47.3 MB`), 34 threads, `9.38%` of 1 core idle CPU (2s sample).
  - **WebView2 children (8 processes)**: `853.4 MB` total Working Set and `~68.7%` of 1 core idle CPU (`gpu-process` `203.3 MB` / `36.72%`, `renderer` x2 `211.4 MB` / `13.28%` and `167.2 MB` / `17.97%`, `wv2-browser` `155.4 MB` / `0.78%`, utility processes `~116 MB` / `0%`).
- Real-browser Playwright UI checks: **11/14 passed** (`check-companion-window.mjs`, `check-emotion-decoration.mjs`, `check-window-controls-ui.mjs`, `check-loading-readiness.mjs`, `check-journey-reminder.mjs`, `check-offline-journey-ui.mjs`, `check-image-generation-ui.mjs`, `check-settings-budgets.mjs`, `check-settings-appearance.mjs`, `check-theater-stage.mjs`, `check-startup-opening.mjs`); **0 regressions** attributable to Stages 1A–5B.
- Remaining 3 UI scripts failed solely due to pre-existing UI redesigns predating this refactor:
  - `check-lumos-handbook-ui.mjs`: expects old editable `Lumos 旅途手记` dialog (`aria-label` is now read-only/auto-recorded `灰之魔女手记`).
  - `check-companion-paragraphs.mjs`: assumes primary `<p>` precedes subtitle `<p>` without typewriter delay (`SpeechBubble.tsx` renders subtitle `<p>` above primary `<p>` with 36 ms/char reveal).
  - `check-companion-shortcuts.mjs`: looks for button `name: '诉说'` (renamed in earlier companion toolbar redesign).
- `npm --prefix elaina-rs/Web run build`: re-verified green after test-script updates.

Startup sync result: no rebuild/redeploy required (`bootstrap.rs` change is test-only and script changes are under `Web/scripts/`); running `Startup/elaina-tauri-debug.exe` matches all production code.
Remaining risks/follow-up:
- WebView2 (`853 MB` WS, `~68.7%` of 1 core idle CPU) is now the dominant runtime cost; next optimization target is throttling/pausing `MascotCanvas` 60fps 2D Canvas compositing and 4 Hz full-canvas `characterHitRegions` readback when idle, or migrating to WebGL2 / native `wgpu` + DirectComposition.
- Live LLM/TTS API round-trips and real-microphone ASR were not triggered in this automated pass (no external API spend executed).
Commit: pending (`git config --global --add safe.directory E:/Elaina` required for current Windows user).
