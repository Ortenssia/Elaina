# Breathing Companion & Multimodal VN Theater Redesign Plan

**Status**: Active main route (2026-12-03).
**Supersedes**: [STARDUST_WORKBENCH_ROADMAP.md](../archive/STARDUST_WORKBENCH_ROADMAP.md) (retired productivity route) and [V6_ROADMAP.md](../archive/V6_ROADMAP.md) (paused board-game activity route).

## Vision: One Core, Two Surfaces

Elaina pivots back to a pure, living AI companion built on the existing Rust/Tauri, Memora (PostgreSQL + local E5), TTS/ASR, image generation, and `SecurityGrant` infrastructure.

1. **One Shared Performance & Experience Core**:
   - Unified `StageBeat` NDJSON streaming protocol (`speaker_id`, `display_text`, `speech_text`, `speech_language`, `emotion`, `motion/posture`, `pause_after_ms`, `presence_level`, optional theater `camera` and `scene_directive`).
   - Unified multi-speaker voice queue with Beat `N+1` prefetch synthesis and interrupt/skip controls.
   - Unified visual asset and async cached scene-image engine (instant layered portraits/sprites + non-blocking cached scene backgrounds + on-demand event CGs).
   - Memory Firewall (`MemoryScope::Isolated` vs `MemoryScope::CompanionShared`) and hybrid keyword + local E5 Lorebook retrieval.
2. **Surface A — Breathing Desktop Companion**:
   - **Tier 0** zero-token local perception (`EnvironmentSensor` trait; Windows foreground activity semantics, focus duration, SMTC/audio-session media & meeting detection, idle/late-night rhythm, sensitive-app blacklist, global "close eyes" privacy toggle).
   - **Tier 1** local `MomentDetector` (`FocusStretch`, `FocusBreak`, `SceneShift`, `MusicChanged`, `LateNightDrift`, `ReturnAfterAway`) feeding a rolling 20-30 min `SharedContextStream` directly into dialogue prompts and Memora cross-day Open Threads.
   - **Tier 2** `Gated Glance` on-demand screen perception via existing `SecurityGrant` (`agent_usable: false`, immediate temporary capture deletion).
   - **L0-L3 Graduated Presence** (`engine/presence`): `L0` continuous silent body/posture resonance, `L1` non-intrusive 2-3s micro-thought bubbles, `L2` natural-gap light remarks with attention budget, `L3` full streaming dialogue and voice.
3. **Surface B — Multimodal Visual Novel RP Theater**:
   - Dedicated clutter-free Galgame stage window with 4 synchronized layers (cached async backgrounds, multi-character portraits with speaker focus & lip-sync, on-demand event CGs, and beat-synced voice/BGM).
   - Free-text dialogue/action input plus optional 2-3 lightweight action sparks, backlog, branch rewind, and one-click "draw this moment".
   - Drag-and-drop SillyTavern Chara Card v2 (PNG/JSON) and simplified Lorebook import with explicit Memory Firewall isolation by default.

## Data & Compatibility Redlines

- Never drop existing PostgreSQL tables (`stardust_*`, `activity_*`) automatically during code removal; preserve user database history and `Characters/` assets untouched.
- Keep all OS-specific sensors behind portable trait/adapter boundaries with explicit `supported | degraded | unsupported | unknown` reporting.
- Keep all production paths portable (no hard-coded drive letters or usernames).

## Phased Execution Roadmap

- **Phase 0**: Governance switch — register this plan as main route, archive `STARDUST_WORKBENCH_ROADMAP.md`, update status/entry links.
- **Phase 1A**: Strip Stardust Workbench, Quick Ask, and Activities from `Web/` and `crates/tauri/`, update frontend build gates.
- **Phase 1B**: Strip Stardust Workbench & Coding Hub modules from `crates/core/`.
- **Phase 1C**: Strip V6 Activities modules from `crates/core/`, align release/boundary gates and reference docs, deploy clean companion baseline to `Startup/`.
- **Phase 2**: Build unified `StageBeat`, multi-speaker voice prefetch, cached async scene-image engine, character registry, and Memory Firewall + hybrid Lorebook core.
- **Phase 3**: Build Surface A Part 1 — Tier 0 `EnvironmentSensor` (Windows activity + SMTC + privacy blacklist/hotkey), `MomentDetector`, `SharedContextStream` dialogue injection, and prompt de-cluttering.
- **Phase 4**: Build Surface A Part 2 — `engine/presence`, upgraded `MascotCanvas`/`MotionController` continuous L0 postures, L1 micro-thoughts, L2 attention-budgeted remarks, and Tier 2 Gated Glance.
- **Phase 5**: Build Surface B — Multimodal Visual Novel RP Theater window, 4-layer synced stage, branching/backlog UX, and SillyTavern Chara Card v2 + Lorebook import.
- **Phase 6**: Pure companion settings overhaul, resource footprint verification, and live `Startup/` feel tuning.

---

## Phase 0 Record: Governance Switch To Breathing Companion Route

Scope:
- Create `elaina-rs/Docs/programs/BREATHING_COMPANION_REDESIGN_PLAN.md` as the active main route.
- Archive `elaina-rs/Docs/programs/STARDUST_WORKBENCH_ROADMAP.md` to `elaina-rs/Docs/archive/STARDUST_WORKBENCH_ROADMAP.md`.
- Update maintained links in `Docs/README.md`, `Docs/STATUS.md`, `Docs/ENGINEERING_GUIDE.md`, `Docs/archive/README.md`, `Docs/programs/DOCUMENTATION_GOVERNANCE_PLAN.md`, and `elaina-rs/README.md`.

Affected surfaces:
- Maintained Markdown documentation only (no code or runtime changes).

Path/OS compatibility check:
- Relative Markdown links only; verified with `npm --prefix elaina-rs/Web run check:docs`.

Implementation steps:
1. Move `STARDUST_WORKBENCH_ROADMAP.md` into `Docs/archive/`.
2. Write this redesign plan and update all inbound documentation references.
3. Run `npm --prefix elaina-rs/Web run check:docs` and `npm --prefix elaina-rs/Web run check:release-gate`.
4. Commit Phase 0 cleanly without touching unrelated pre-existing user worktree edits.

Verification:
- `npm --prefix elaina-rs/Web run check:docs`
- `npm --prefix elaina-rs/Web run check:release-gate`

Real-run plan:
- Not applicable (documentation-only governance switch).

Startup sync plan:
- Not applicable (documentation-only governance switch).

Rollback/follow-up risks:
- Reverting the single Phase 0 commit restores the previous documentation routing.
- Phase 1A-1C will remove Stardust code and update protocol/release gates accordingly.

### Phase 0 Results

Changed: created `BREATHING_COMPANION_REDESIGN_PLAN.md`, moved `STARDUST_WORKBENCH_ROADMAP.md` to `Docs/archive/`, and updated inbound links in `Docs/README.md`, `Docs/STATUS.md`, `Docs/ENGINEERING_GUIDE.md`, `Docs/archive/README.md`, `Docs/programs/DOCUMENTATION_GOVERNANCE_PLAN.md`, `elaina-rs/README.md`, root `README.md`, and `CHANGELOG.md`.
Verified: `npm --prefix elaina-rs/Web run check:docs` (passed: 161 links in 37 files) and `npm --prefix elaina-rs/Web run check:release-gate` (passed: product version 0.2.0).
Real-run result: not applicable (documentation-only governance switch).
Startup sync result: not applicable.
Problems encountered: initial link check flagged three additional references in root `README.md` and `CHANGELOG.md`; updated and re-verified cleanly.
Remaining risks/follow-up: begin Phase 1A (strip Stardust Workbench, Quick Ask, and Activities from `Web/` and `crates/tauri/`).
Commit: docs(redesign): switch main route to Breathing Companion and VN Theater.

---

## Phase 1A Record: Strip Stardust Workbench, Quick Ask, And Activities From Web And Tauri

Scope:
- Remove Stardust Workbench, Coding Hub, Quick Ask, and Stardust Activities UI components, hooks, types, and `check-stardust-*.mjs` scripts from `elaina-rs/Web/`.
- Remove Tauri shell Stardust/Quick Ask/Workbench-restore modules (`stardust_files.rs`, `quick_ask.rs`, `quick_ask/smoke.rs`, `workbench_restore.rs`, `capabilities/platform-window-controls.json`) and window/protocol hooks in `crates/tauri/`.
- Keep `RuntimeConfig.stardust` as an optional opaque passthrough on the frontend until Phase 1B removes it from `crates/core/`.
- Update frontend build gates (`package.json`, `check-window-shell.mjs`, `check-companion-speech-ownership.mjs`, `check-speech-playback-lifecycle.mjs`, `check-settings-lumos-boundary.mjs`) to verify the pure companion shell.

Affected surfaces:
- `elaina-rs/Web/src/` (remove `*Stardust*`, `DialoguePlatform`, `Werewolf/ThornRuins`, `activityProtocol`, `hubNotices`, `knowledgeIndex`, `quickAskTypes`, `audioSurfaceLease`, `conversationBeatEvents`, `conversationSession`; simplify `App.tsx`, `managedWindows.ts`, `useWindowShell.ts`, `ChatPanel.tsx`, `CompanionStage.tsx`, `commandBus.ts`, `useCompanionAudio.ts`, `useCompanionInteractions.ts`, `hoverGreetingPolicy.ts`, `useCompanionEventBridge.ts`, `eventBus.ts`, `index.css`).
- `elaina-rs/Web/scripts/` and `elaina-rs/Web/package.json`.
- `elaina-rs/crates/tauri/src/` and `elaina-rs/crates/tauri/capabilities/`.

Path/OS compatibility check:
- Portable path discovery and OS compatibility boundaries (`global_shortcuts`, `window_manager`, `linux-compat`) remain intact; no hard-coded paths introduced.

Implementation steps:
1. Delete retired Web UI/Service files and `check-stardust-*.mjs` scripts.
2. Clean up imports/wiring across retained Web Companion files and update Web build/gate scripts.
3. Delete retired Tauri modules/capabilities and clean up `lib.rs`, `main.rs`, `commands/`, `window_manager.rs`, `global_shortcuts.rs`, `reliability_smoke.rs`.
4. Run `npm --prefix elaina-rs/Web run build`, `cargo check --workspace`, and `cargo test -p elaina-tauri`.
5. Run `pwsh -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart` to build and sync the verified debug executable to `Startup/`.

Verification:
- `npm --prefix elaina-rs/Web run build`
- `cargo check --workspace`
- `cargo test -p elaina-tauri`

Real-run plan:
- Build exact Windows debug binary via `deploy-debug.ps1 -NoRestart` and verify Tauri unit/shell tests plus embedded frontend bundle freshness.

Startup sync plan:
- Deploy verified debug executable to repository `Startup/` via `pwsh -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart`.

Rollback/follow-up risks:
- Legacy PostgreSQL tables and `Characters/` assets are untouched.
- Rust Core still carries retired Stardust/Activity modules until Phase 1B and 1C remove them.

### Phase 1A Results

Changed: removed 95 retired Stardust Workbench, Quick Ask, Coding Hub, and Activities files across `elaina-rs/Web/` and `elaina-rs/crates/tauri/`; cleaned up retained Web Companion shell/services/gates and Tauri capabilities/window/shortcut/protocol wiring.
Verified: `npm --prefix elaina-rs/Web run build` passed (`tsc`, 14 active gates, `vite build`); `cargo check --workspace` passed; `cargo test -p elaina-tauri` passed (23/23 tests).
Real-run result: built exact Windows debug executable (`elaina-tauri.exe`, embedded fresh `Web/dist`) and verified Tauri unit/shell suites. Perceived UI/audio behavior remains unverified by background tests.
Startup sync result: deployed (`deploy-debug.ps1 -NoRestart -SkipWeb`, SHA-256 verified, no running copy stopped).
Problems encountered: local Windows environment lacked Rustup and MSVC Build Tools; user installed MSVC Build Tools and Rust 1.100.1 stable toolchain was configured.
Remaining risks/follow-up: Rust Core still holds retired Stardust Workbench, Hub, and V6 Activity modules until Phase 1B and 1C remove them.
Commit: refactor(phase-1a): strip Stardust Workbench, Quick Ask, and Activities from Web and Tauri.

---

## Phase 1B/1C Record: Strip Stardust Platform And V6 Activities From Rust Core

Scope:
- Combine Phase 1B and 1C because `StardustPlatform` owns Workbench, Coding Hub, MCP, legacy Stardust Conversation, and V6 Activities together and `runtime/settings/activity.rs` couples directly to `engine.stardust.conversation`.
- Delete all retired Rust Core modules (`domain/stardust`, `domain/activity`, `engine/activity`, `service/stardust`, `service/activity`, `infra/database/postgres_workbench`, `infra/database/postgres_activity.rs`, `infra/database/json_conversation.rs`, `infra/blob_store.rs`, `infra/hub_worker`, `infra/mcp*`, `infra/loader/config/{workbench,stardust_prompts}.rs`, `interface/{stardust_*,hub_worker,activity_store}.rs`, `ops/{stardust_*,hub_worker_presets}.rs`, `runtime/{stardust,stardust_tools}.rs`, `runtime/settings/{activity,backup,conversation,drawing,hub,mcp,resources,stardust_export,workbench,workspaces}*`).
- Preserve backwards-compatible loading of existing `Config/setting.yaml` by keeping an ignored `#[serde(default, rename = "stardust")]` field on `ConfigFile` while removing `StardustConfig` from `RuntimeConfig`.
- Stop registering retired `0004_workbench_*`..`0019_workbench_*` migrations for fresh databases without ever executing `DROP TABLE` against existing PostgreSQL user databases.
- Remove unused Stardust-only dependencies (`rmcp`, `process-wrap`, `lopdf`, `zip`, `quick-xml`) from `crates/core/Cargo.toml`, remove retired fixture flags from `crates/tauri/src/main.rs`, and remove remaining `StardustConfig` / retired activity allowlist entries from `Web/src/Service/tts.ts`, `Web/scripts/check-core-boundaries.mjs`, and `Web/scripts/check-settings-autosave.mjs`.

Affected surfaces:
- `elaina-rs/crates/core/Cargo.toml` and `elaina-rs/crates/core/src/**`.
- `elaina-rs/crates/tauri/src/main.rs`.
- `elaina-rs/Web/src/Service/tts.ts`, `elaina-rs/Web/scripts/check-core-boundaries.mjs`, `elaina-rs/Web/scripts/check-settings-autosave.mjs`.

Path/OS compatibility check:
- Portable path discovery, OS compatibility adapters, and Linux compatibility gate remain intact. No hard-coded paths introduced.

Implementation steps:
1. Delete retired Stardust and V6 Activity source files and directories in `crates/core/src/`.
2. Clean up `Cargo.toml`, `domain/`, `engine/`, `infra/`, `interface/`, `ops/`, `plugin/`, `runtime/`, `service/`, `bin/`, `crates/tauri/src/main.rs`, and remaining Web `StardustConfig`/gate references.
3. Run `cargo check --workspace`, `cargo test -p elaina-core --lib`, `cargo test -p elaina-tauri`, and `npm --prefix elaina-rs/Web run build`.
4. Deploy verified Windows debug binary to `Startup/` via `deploy-debug.ps1 -NoRestart -SkipWeb`.
5. Update this record and commit cleanly.

Verification:
- `cargo check --workspace`
- `cargo test -p elaina-core --lib`
- `cargo test -p elaina-tauri`
- `npm --prefix elaina-rs/Web run build`

Real-run plan:
- Build and execute core unit tests, Tauri unit tests, and exact Windows debug binary sync via `deploy-debug.ps1`.

Startup sync plan:
- Deploy verified debug executable to `Startup/` via `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb`.

Rollback/follow-up risks:
- Existing PostgreSQL user databases retain historical tables untouched (`DROP TABLE` is never run).
- `elaina-rs/social-connector/` and `elaina-rs/agent-tool-sdk/` remain untouched until confirmed separately by the user.

### Phase 1B/1C Results

Changed:
- Deleted retired Rust Core modules for Stardust Workbench, Coding Hub, MCP, legacy Stardust Conversation, and V6 Activities (`domain/stardust`, `domain/activity`, `engine/activity`, `service/stardust`, `service/activity`, `service/god`, `infra/database/postgres_workbench`, `infra/database/postgres_activity.rs`, `infra/database/json_conversation.rs`, `infra/blob_store.rs`, `infra/hub_worker`, `infra/mcp*`, `infra/loader/config/{workbench,stardust_prompts}.rs`, `interface/{stardust_*,hub_worker,activity_store}.rs`, `ops/{stardust_*,hub_worker_presets,dialogue_ownership_tests}.rs`, `runtime/{stardust,stardust_tools}.rs`, `runtime/settings/{activity,backup,conversation,drawing,hub,mcp,resources,stardust_export*,workbench,workspaces*}`).
- Removed unused Cargo dependencies (`rmcp`, `process-wrap`, `lopdf`, `zip`, `quick-xml`) from `crates/core/Cargo.toml` while retaining `windows`, `image`, `crc32fast`, and `flate2`.
- Retained database migrations `0001`–`0003` only (no `DROP TABLE`) and kept ignored `_legacy_stardust` deserialization field on `ConfigFile` so existing `Config/setting.yaml` loads without error.
- Removed `StardustConfig` and retired activity/hub gate entries from Web (`Web/src/Service/tts.ts`, `Web/scripts/check-core-boundaries.mjs`, `Web/scripts/check-linux-compatibility.mjs`, `Web/scripts/check-settings-autosave.mjs`, `Web/scripts/check-settings-budgets.mjs`, `Web/scripts/check-provider-setup.mjs`, `Web/scripts/check-loading-readiness.mjs`).
- Updated `AppRuntime::new_with_root` callers across core/tauri/tests and trimmed retired Stardust/Activity-only tests from `crates/core/src/runtime/tests.rs`.

Verified:
- `npm --prefix elaina-rs/Web run build`: passed (`tsc`, all 14 frontend/protocol/doc/core-boundary/settings-boundary/linux-compat gates with 0 known boundary debt, and `vite build`).
- `cargo check --workspace --all-targets`: passed with 0 errors.
- `cargo test -p elaina-tauri`: 23 passed, 0 failed.
- `cargo test -p elaina-core --lib`: 374 passed, 27 ignored; 68 failed exclusively due to offline local services on this environment (65 PostgreSQL connection/config failures because local Postgres server is not running; 3 `local_e5` worker readiness timeouts).

Real-run result:
- Debug binary built (`53.8 MB`), linked, and verified on Windows. Live GUI / PostgreSQL / local E5 / TTS runtime feel was not executed in this step.

Startup sync result:
- `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb` succeeded and deployed SHA-256 verified `Startup/elaina-tauri-debug.exe` (`CB6557EE8308E1BAF0356744E4C6EE437A20BFFBE1C0A0BD10D5B13CFDE26722`).

Problems encountered:
- `Web/scripts/check-linux-compatibility.mjs` checked deleted `infra/hub_worker/{process,platform}.rs` and `Web/scripts/check-core-boundaries.mjs` held retired activity exceptions plus shifted line numbers; both gates were updated and passed.

Remaining risks/follow-up:
- `elaina-rs/crates/core` has 28 dead-code warnings (mostly in `service/agent/runtime/explicit.rs` and `runtime/approvals.rs`) that can be trimmed or reused as needed in later phases.
- Re-run PostgreSQL-backed `elaina-core` tests once local PostgreSQL is started on this machine.
- Proceed to Phase 2 (Unified StageBeat, Voice Prefetch, Visual/Scene Cache, and Memory Firewall Core).

Commit: `refactor(phase-1bc): strip Stardust Workbench, Hub, MCP, and Activities from Rust Core`

---

## Phase 2 Record: Unified StageBeat, Voice Prefetch, Visual/Scene Cache, And Memory Firewall Core

Scope:
- Introduce pure domain contracts under `crates/core/src/domain/stage/` shared by Surface A (Desktop Companion) and Surface B (Multimodal Visual Novel RP Theater):
  - `StageBeat`, `StageSurface` (`Companion | Theater`), `PresenceLevel` (`L0Silent | L1MicroThought | L2LightRemark | L3Dialogue`), `CameraCue`, and `SceneDirective`.
  - `CharacterCard`, `CharacterVisualKind` (`LayeredRig | PortraitSprites | CardAvatar`), `VoiceBinding`, `LorebookEntry`, and `MemoryScope` (`Isolated | CompanionShared`).
  - Memory Firewall policy (`resolve_memory_write_target`, `can_read_companion_memory`, `can_flow_back_to_companion`) ensuring imported RP sessions stay isolated from main companion Memora state by default.
  - Pure hybrid keyword + semantic vector Lorebook matcher (`match_lorebook_entries`) using `domain::memory::semantic::cosine_similarity` with strict entry and character budgets.
  - Deterministic `SceneCacheKey`, `SceneCacheEntry`, and `SceneCacheManifest` using `stable_text_hash`.
- Introduce orchestration services under `crates/core/src/service/performance/`:
  - `StageBeatStreamParser` (`elaina.stage-beat.v1` strict streaming NDJSON parser supporting Companion and Theater surfaces, multi-speaker `speakerId`, optional `camera`/`sceneDirective`, plus lossless adapter from `CompanionBeat`).
  - SillyTavern Chara Card v2 parser (`chara_card.rs`) supporting JSON v1/v2 and PNG `tEXt`/`iTXt` (`chara` / `ccv3`) chunk extraction plus embedded `character_book` Lorebook parsing with `MemoryScope::Isolated` default.
  - Generalized `AudioSurfaceLease` (`companion | theater`) and `BeatVoicePrefetchQueue` (multi-speaker lookahead voice prefetch planner with epoch cancellation on skip/rewind).
  - `SceneVisualService` wrapping `infra/providers/image_generation.rs` with local `Data/Theater/SceneCache/` persistence, manifest caching, in-flight deduplication, and non-blocking degraded fallback when no image route is configured.
  - `HybridLorebookRetriever` combining keyword matching with optional `LocalE5Embedder` vector scoring when E5 is ready.
- Keep `check:core-boundaries` at 0 known debt and 0 new violations (strict `domain/` -> `service/` -> `infra/` layering).

Affected surfaces:
- `elaina-rs/crates/core/src/domain/mod.rs` and `elaina-rs/crates/core/src/domain/stage/*`.
- `elaina-rs/crates/core/src/service/mod.rs` and `elaina-rs/crates/core/src/service/performance/*`.
- `elaina-rs/Docs/programs/BREATHING_COMPANION_REDESIGN_PLAN.md`.

Path/OS compatibility check:
- All cache directories are passed relative to runtime root (`Path`/`PathBuf`); no hard-coded paths or OS-specific assumptions.

Implementation steps:
1. Create `domain/stage/` (`mod.rs`, `beat.rs`, `character.rs`, `memory_firewall.rs`, `lorebook.rs`, `scene_cache.rs`) with unit tests.
2. Create `service/performance/` (`mod.rs`, `beat_stream.rs`, `chara_card.rs`, `voice_prefetch.rs`, `scene_visual.rs`, `lorebook_retriever.rs`) with unit tests covering NDJSON streaming, PNG/JSON Chara Card v2 import, Memory Firewall boundaries, audio lease/prefetch lookahead & cancellation, scene cache hit/miss/degraded behavior, and hybrid Lorebook matching.
3. Run `cargo check --workspace --all-targets`, targeted `cargo test -p elaina-core --lib`, and `npm --prefix elaina-rs/Web run build` (including `check:core-boundaries`).
4. Update Phase 2 Results and commit cleanly.

Verification:
- `cargo check --workspace --all-targets`
- `cargo test -p elaina-core --lib domain::stage`
- `cargo test -p elaina-core --lib service::performance`
- `npm --prefix elaina-rs/Web run build`

Real-run plan:
- Verify all unit tests (including mock HTTP image server for `SceneVisualService` cache miss -> hit round-trip and PNG binary chunk extraction for Chara Card v2) in background-silent automated tests.

Startup sync plan:
- Not applicable until Phase 3/4/5 wires new runtime/Tauri entry points; core library changes are verified via `cargo check --workspace --all-targets` and unit tests.

Rollback/follow-up risks:
- Phase 2 adds additive, well-isolated core modules without altering live Companion dialogue behavior yet; reverting the single Phase 2 commit is zero-risk.

### Phase 2 Results

Changed:
- Added pure domain contracts in `crates/core/src/domain/stage/` (`mod.rs`, `beat.rs`, `character.rs`, `memory_firewall.rs`, `lorebook.rs`, `scene_cache.rs`) and exported `domain::stage`.
- Added multimodal performance services in `crates/core/src/service/performance/` (`mod.rs`, `beat_stream.rs`, `chara_card.rs`, `voice_prefetch.rs`, `scene_visual.rs`, `lorebook_retriever.rs`) and exported `service::performance`.

Verified:
- `cargo check --workspace --all-targets`: passed with 0 errors and 0 warnings in new Phase 2 modules.
- `cargo test -p elaina-core --lib domain::stage`: 9 passed, 0 failed.
- `cargo test -p elaina-core --lib service::performance`: 9 passed, 0 failed (covers multi-speaker `StageBeat` streaming, Companion surface directive rejection, PNG `tEXt` SillyTavern Chara Card v2 + Lorebook import with `MemoryScope::Isolated`, `AudioSurfaceLease` mutual exclusion, multi-speaker lookahead voice prefetch + epoch cancellation, `SceneVisualService` degraded unconfigured fallback and mock-HTTP generate -> disk cache hit, and keyword fallback Lorebook retrieval).
- `npm --prefix elaina-rs/Web run check:core-boundaries`: passed with 0 known debt and 0 new violations.

Real-run result:
- Automated background unit tests executed against in-memory PNG fixtures and a local TCP mock OpenAI Images server; live external LLM/TTS/Image/E5 provider calls were not executed in this step.

Startup sync result:
- Not applicable (core library foundation only; runtime/UI wiring begins in Phases 3–5).

Problems encountered: none.
Remaining risks/follow-up: proceed to Phase 3 (Surface A Part 1: Tier 0-1 Perception Bus, Privacy Blacklist, MomentDetector, and SharedContextStream).
Commit: `feat(phase-2): add unified StageBeat, voice prefetch, scene cache, and memory firewall core`

---

## Phase 3 Record: Surface A Part 1 — Tier 0–1 Ambient Perception, Privacy Guard, MomentDetector, And SharedContextStream

Scope:
- Add pure Tier 0–1 perception domain modules under `crates/core/src/domain/perception/`:
  - `signal.rs`: `SensorSupport` (`supported | degraded | unsupported | unknown`), `ActivityKind`, `MediaTrackInfo`, `RawEnvironmentSample`, and `AmbientSignal`.
  - `privacy.rs`: `PrivacyGuard` with built-in sensitive app/window blacklist (password managers, banking/payments, incognito/private browsers, crypto wallets/authenticators), custom user blacklist, one-key `close_eyes` toggle, URL/email/secret stripping, and backwards-compatible legacy category mapping (`Editor | Game | Browser | Other`).
  - `moment.rs`: zero-token local `MomentDetector` detecting `FocusStretch`, `FocusBreak`, `SceneShift`, `MusicChanged`, `LateNightDrift`, and `ReturnAfterAway` with per-key cooldowns and switch-burst gating.
  - `shared_context.rs`: rolling 25-minute bounded `SharedContextStream` plus cross-day `OpenThread` tracking and compact prompt JSON serialization (`elaina.shared-context.v1`).
- Add cross-OS `infra/environment_sensor.rs`:
  - Windows Tier-0 sensor extracting idle duration, foreground process executable name (`QueryFullProcessImageNameW`), window title, and meeting/call heuristics without blocking the UI thread.
  - Non-Windows honest `degraded` / `unsupported` reporting.
- Wire `PerceptionHub` into `AppRuntime` (`tick_lumos_impl`), `AgentRuntimePort::shared_context_snapshot`, `DialoguePrompt::with_shared_context`, and `DialogueService` live dialogue assembly.
- Expose `settings_read` scope `ambient_perception` and `settings_write` actions `set_close_eyes`, `update_privacy_blacklist`, `upsert_open_thread`, and `resolve_open_thread`.
- Refine `Config/prompts/dialogue.yaml` relationship tone from overly defensive phrasing toward natural, grounded companion warmth while keeping consent and boundary respect intact.

Affected surfaces:
- `elaina-rs/crates/core/src/domain/mod.rs` and `elaina-rs/crates/core/src/domain/perception/*`.
- `elaina-rs/crates/core/src/infra/mod.rs` and `elaina-rs/crates/core/src/infra/environment_sensor.rs`.
- `elaina-rs/crates/core/src/interface/agent_runtime.rs`.
- `elaina-rs/crates/core/src/service/dialogue/{prompt_builder,service}.rs`.
- `elaina-rs/crates/core/src/runtime/{mod,settings/read,settings/write}.rs`.
- `Config/prompts/dialogue.yaml`.
- `elaina-rs/Docs/programs/BREATHING_COMPANION_REDESIGN_PLAN.md`.

Path/OS compatibility check:
- `EnvironmentSensor` uses `#[cfg(target_os = "windows")]` and `#[cfg(not(target_os = "windows"))]` with explicit `SensorSupport::{Supported, Degraded, Unsupported, Unknown}`; no hard-coded paths.

Implementation steps:
1. Create `domain/perception/` (`mod.rs`, `signal.rs`, `privacy.rs`, `moment.rs`, `shared_context.rs`) with thorough unit tests.
2. Create `infra/environment_sensor.rs` and wire `PerceptionHub` into `AppRuntime` + `tick_lumos_impl` + settings read/write endpoints.
3. Add `AgentRuntimePort::shared_context_snapshot` and `DialoguePrompt::with_shared_context`, wire into `DialogueService`, and refine `Config/prompts/dialogue.yaml`.
4. Verify with `cargo check --workspace --all-targets`, `cargo test -p elaina-core --lib domain::perception`, `cargo test -p elaina-core --lib service::dialogue::prompt_builder`, `cargo test -p elaina-tauri`, and `npm --prefix elaina-rs/Web run build`.
5. Update Phase 3 Results and commit cleanly.

Verification:
- `cargo check --workspace --all-targets`
- `cargo test -p elaina-core --lib domain::perception`
- `cargo test -p elaina-core --lib service::dialogue::prompt_builder`
- `cargo test -p elaina-tauri`
- `npm --prefix elaina-rs/Web run build`

Real-run plan:
- Verify all unit tests (privacy blacklist redaction, close-eyes isolation, moment detection cooldowns, shared context prompt injection & marker escaping, Windows sensor sampling) in background-silent tests.

Startup sync plan:
- Defer `deploy-debug.ps1` sync to end of Phase 4 (when Surface A L0–L3 Presence + MascotCanvas + Close-Eyes UI are wired together).

Rollback/follow-up risks:
- Existing Lumos `EnvironmentState` (`Editor | Game | Browser | Other`) continues to be populated so existing focus-mode suppression rules keep working seamlessly.
- Windows SMTC media track reading can be upgraded via WinRT `GlobalSystemMediaTransportControlsSessionManager` in Phase 4 alongside the L0 music-sway posture.

### Phase 3 Results

Changed:
- Added pure Tier 0–1 perception modules in `crates/core/src/domain/perception/` (`mod.rs`, `signal.rs`, `privacy.rs`, `moment.rs`, `shared_context.rs`) covering `SensorSupport`, `ActivityKind`, `PrivacyGuard` (built-in sensitive blacklist + custom blacklist + `close_eyes` mode + path/URL/secret stripping), zero-token `MomentDetector`, and rolling 25-minute `SharedContextStream` with `OpenThread` tracking.
- Added cross-OS `crates/core/src/infra/environment_sensor.rs` (Windows Win32 `GetLastInputInfo` + `GetForegroundWindow` + `QueryFullProcessImageNameW` + meeting heuristics; non-Windows honest `degraded`/`unsupported`).
- Added `crates/core/src/runtime/perception.rs` (`PerceptionHub`) and wired it into `AppRuntime::tick_lumos_impl`, `AgentRuntimePort::shared_context_snapshot`, `runtime/settings/{read,write}.rs` (`ambient_perception`, `set_close_eyes`, `update_privacy_blacklist`, `upsert_open_thread`, `resolve_open_thread`), `DialoguePrompt::with_shared_context`, and `DialogueService`.
- Refined `Config/prompts/dialogue.yaml` relationship tone from overly defensive phrasing toward grounded companion warmth.

Verified:
- `cargo check --workspace --all-targets`: passed with 0 errors.
- `cargo test -p elaina-core --lib domain::perception`: passed.
- `cargo test -p elaina-core --lib infra::environment_sensor`: passed (Windows `SensorSupport::Supported` verified live).
- `cargo test -p elaina-core --lib service::dialogue::prompt_builder`: passed (including `shared_context_is_escaped_and_precedes_fixed_response_contract`).
- `cargo test -p elaina-tauri`: 23 passed, 0 failed.
- `npm --prefix elaina-rs/Web run check:core-boundaries`: passed with 0 known debt and 0 new violations.

Real-run result:
- Automated background unit tests and live Windows Win32 sensor probe passed; live LLM dialogue feel with injected `SharedContextStream` was not executed in this step.

Startup sync result:
- Deferred to end of Phase 4 (after Surface A L0–L3 Presence Engine + MascotCanvas posture/micro-thought UI + Close-Eyes control are integrated).

Problems encountered: none.
Remaining risks/follow-up: proceed to Phase 4 (Surface A Part 2: L0–L3 Presence Engine, MascotCanvas L0 posture/micro-thought UI, Close-Eyes UI control, and Tier 2 Gated Glance).
Commit: `feat(phase-3): add Tier 0-1 perception bus, privacy guard, MomentDetector, and SharedContextStream`

---

## Phase 4 Record: Surface A Part 2 — L0–L3 Presence Engine, MascotCanvas L0 Posture/Micro-Thought UI, Close-Eyes Control, And Tier 2 Gated Glance

Scope:
- Add pure `crates/core/src/engine/presence.rs` implementing the L0–L3 Presence Engine:
  - `CompanionPosture` (`idle_calm`, `focused_accompany`, `music_sway`, `late_night_drowsy`, `eyes_closed`, `listening`, `curiously_watching`).
  - `AttentionBudget` enforcing the ~90% silent / ~10% natural-gap companionship rule (hourly L1/L2 caps, hard suppression during `MeetingOrCall`, `EyesClosed`, `privacy_redacted`, and within 8 minutes of active dialogue).
  - Zero-token L1 poetic micro-thought cues and L2 natural-gap remark triggers.
- Wire `PresenceEngine` into `AppRuntime::tick_lumos_impl` and `set_close_eyes`, emitting `ObjectEvent(EventKind::StateChanged)` from `engine.presence` whenever posture or micro-thought changes.
- Add Tier 2 `Gated Glance` (`dispatch_gated_glance` in `runtime/settings/proactive.rs`): enforces `close_eyes` and `privacy_redacted` fail-closed blocks, reuses scoped `SecurityGrant` (`agent_usable: false`), and immediately deletes the temporary screenshot file after reading.
- Upgrade `Web/src/components/MascotCanvas/MotionController.ts` and `MascotCanvas.tsx` with continuous L0 `ambientPosture` physics (`eyes_closed`, `late_night_drowsy`, `music_sway`, `focused_accompany`, `curiously_watching`).
- Add non-intrusive `Web/src/UI/MicroThoughtBubble.tsx` (auto-fading 3s floating micro-thought pill, `pointer-events-none`, suppressed when main speech bubble is visible) and a one-key Close-Eyes toggle in `ControlBar.tsx` + `commandBus.ts` + `App.tsx` + `CompanionStage.tsx`.
- Rebuild and sync the updated Windows debug executable to `Startup/elaina-tauri-debug.exe` via `deploy-debug.ps1`.

Affected surfaces:
- `elaina-rs/crates/core/src/engine/{mod.rs,presence.rs}`.
- `elaina-rs/crates/core/src/runtime/{mod.rs,perception.rs,settings/proactive.rs}`.
- `elaina-rs/Web/src/components/MascotCanvas/{MotionController.ts}` and `MascotCanvas.tsx`.
- `elaina-rs/Web/src/UI/{MicroThoughtBubble.tsx,ControlBar.tsx,CompanionStage.tsx}`.
- `elaina-rs/Web/src/Service/commandBus.ts` and `Web/src/App.tsx`.
- `elaina-rs/Docs/programs/BREATHING_COMPANION_REDESIGN_PLAN.md`.

Path/OS compatibility check:
- `engine/presence.rs` has zero OS/infra/FS dependencies (passes `check:core-boundaries`).
- `Gated Glance` cleans up the captured path reported by `capability.desktop_capture` without assuming hard-coded paths.

Implementation steps:
1. Create `crates/core/src/engine/presence.rs` with unit tests for L0 posture mapping, AttentionBudget suppression (meeting/close-eyes/recent dialogue/hourly caps), and L1/L2 decisions.
2. Wire `PresenceEngine` into `AppRuntime` (`tick_lumos_impl` + `set_close_eyes` + `ambient_perception` read snapshot) and add `dispatch_gated_glance` in `runtime/settings/proactive.rs`.
3. Update `MotionController.ts`, `MascotCanvas.tsx`, `MicroThoughtBubble.tsx`, `ControlBar.tsx`, `CompanionStage.tsx`, `commandBus.ts`, and `App.tsx`.
4. Verify with `npm --prefix elaina-rs/Web run build`, `cargo check --workspace --all-targets`, `cargo test -p elaina-core --lib engine::presence`, `cargo test -p elaina-tauri`, and `deploy-debug.ps1 -NoRestart -SkipWeb`.
5. Update Phase 4 Results and commit cleanly.

Verification:
- `npm --prefix elaina-rs/Web run build`
- `cargo check --workspace --all-targets`
- `cargo test -p elaina-core --lib engine::presence`
- `cargo test -p elaina-tauri`
- `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb`

Real-run plan:
- Verify Rust Presence engine unit tests, all 14 Web gates + `vite build`, Tauri unit tests, and Windows debug binary build & SHA-256 deployment to `Startup/`. Visual animation feel requires live user observation on desktop.

Startup sync plan:
- Sync verified debug executable to `Startup/elaina-tauri-debug.exe` via `deploy-debug.ps1 -NoRestart -SkipWeb`.

Rollback/follow-up risks:
- All new Web props (`ambientPosture`, `microThought`, `closeEyes`, `onToggleCloseEyes`) are optional with defaults so existing companion UI tests and layouts stay unaffected.

### Phase 4 Results

Changed:
- Added pure `crates/core/src/engine/presence.rs` (`CompanionPosture`, `AttentionBudget`, `PresenceDecision`, `PresenceEngine`) enforcing the ~90% silent / ~10% natural-gap companionship ratio with hard suppression during meetings, close-eyes, privacy-redacted apps, and dialogue afterglow.
- Wired `PresenceEngine` into `AppRuntime` (`tick_lumos_impl`, `record_life_dialogue_turn`, `set_close_eyes`, `ambient_perception`) emitting `ObjectEvent(EventKind::StateChanged)` from `engine.presence`.
- Added Tier 2 `dispatch_gated_glance` in `crates/core/src/runtime/settings/proactive.rs`, enforcing `close_eyes` and `privacy_redacted` fail-closed guards on top of the existing scoped `SecurityGrant` (`agent_usable: false`).
- Upgraded `Web/src/components/MascotCanvas/MotionController.ts` and `MascotCanvas.tsx` with continuous L0 `ambientPosture` animations (`eyes_closed`, `late_night_drowsy`, `music_sway`, `focused_accompany`, `curiously_watching`).
- Added `Web/src/UI/MicroThoughtBubble.tsx` (auto-fading non-intrusive L1 micro-thought & Close-Eyes status pill), one-key Close-Eyes toggle in `ControlBar.tsx`, protocol helpers in `commandBus.ts`, and `engine.presence` subscription in `App.tsx` + `CompanionStage.tsx`.

Verified:
- `npm --prefix elaina-rs/Web run build`: passed (`tsc`, all 14 frontend/protocol/doc/core-boundary/settings-boundary/linux-compat gates with 0 known boundary debt, and `vite build`).
- `cargo check --workspace --all-targets`: passed with 0 errors.
- `cargo test -p elaina-core --lib engine::presence`: 3 passed, 0 failed.
- `cargo test -p elaina-tauri`: 23 passed, 0 failed.

Real-run result:
- Debug binary built (`54.0 MB`), linked, and verified on Windows. Live desktop visual feel of L0 posture transitions and micro-thoughts awaits user observation.

Startup sync result:
- `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb` succeeded and deployed SHA-256 verified `Startup/elaina-tauri-debug.exe` (`93AA91DA5A29D8CBEAED075A45F7B7C03457E918FA6FA7983DF6956C81B51359`).

Problems encountered:
- Fixed unused `React` import in `MicroThoughtBubble.tsx` and matched `AppError::PermissionDenied` in `proactive.rs`.

Remaining risks/follow-up: proceed to Phase 5 (Surface B: Multimodal Visual Novel RP Theater window, 4-layer synchronized stage, SillyTavern Chara Card v2 drag-drop import, Memory Firewall toggle).
Commit: `feat(phase-4): add L0-L3 Presence engine, MascotCanvas postures, micro-thought bubble, and Gated Glance`

---

## Phase 5 Record: Surface B — Multimodal Visual Novel RP Theater

Scope:
- Implement Rust Theater runtime orchestration (`crates/core/src/runtime/theater.rs`) backed by Phase 2 core modules (`domain::stage`, `service::performance::{StageBeatStreamParser, parse_chara_card_bytes, SceneVisualService, HybridLorebookRetriever, AudioSurfaceLease}`):
  - Local persistence under `Data/Theater/` (`cards.json`, `sessions.json`, `Avatars/`, `SceneCache/`) with a built-in Elaina companion preset (`CompanionShared`, `flowbackOptIn: false`).
  - SillyTavern Chara Card v2 PNG/JSON import (`theater_import_card`) extracting embedded Lorebook and avatar image, strictly defaulting to `MemoryScope::Isolated`.
  - Session lifecycle (`theater_create_session`, `theater_delete_session`, `theater_update_settings`, `theater_rewind`) with explicit Memory Firewall enforcement.
  - Multimodal turn runner (`theater_send_turn`): hybrid Lorebook retrieval, VN Director `StageBeat` NDJSON generation via `reason_primary`, graceful single-beat prose fallback, and non-blocking async scene background resolution/caching via `SceneVisualService`.
  - On-demand Event CG generation (`theater_generate_cg`) cached under `Data/Theater/SceneCache/`.
  - Exposed through `settings_read` (`theater_state`, `theater_session`) and `settings_write` (`theater_*` actions).
- Register dedicated managed window `theater` (`1280x760`, `min_width: 960`, `min_height: 620`) in `MANAGED_WINDOWS`, `crates/tauri/capabilities/default.json`, `App.tsx`, and a launch button in `ControlBar.tsx` via `useManagedWindowController("theater")`.
- Build zero-clutter 4-layer Galgame UI (`Web/src/UI/Theater/TheaterWindow.tsx` + `Web/src/Service/theaterApi.ts`):
  - Layered scene backdrop + portrait stage with camera cues + Event CG overlay + translucent Galgame dialogue box (typewriter, click/Space advance, Auto, Beat `N+1` voice prefetch & playback, Backlog with branch rewind, "绘制这一刻" CG trigger, free text + action sparks, drag-and-drop PNG/JSON Chara Card v2 import, and explicit Memory Firewall indicator/toggle).

Affected surfaces:
- `elaina-rs/crates/core/src/runtime/{mod.rs,theater.rs,settings/read.rs,settings/write.rs}`.
- `elaina-rs/crates/tauri/capabilities/default.json`.
- `elaina-rs/Web/src/Service/{managedWindows.ts,commandBus.ts,theaterApi.ts}`.
- `elaina-rs/Web/src/UI/{Theater/TheaterWindow.tsx,ControlBar.tsx,CompanionStage.tsx}`.
- `elaina-rs/Web/src/App.tsx`.
- `elaina-rs/Docs/programs/BREATHING_COMPANION_REDESIGN_PLAN.md`.

Path/OS compatibility check:
- All Theater data (`Data/Theater/...`) is resolved relative to `project_root`; frontend image URLs use Tauri `convertFileSrc`; no hard-coded paths.

Implementation steps:
1. Create `crates/core/src/runtime/theater.rs` with unit tests for card import, Memory Firewall isolation, session creation, and branch rewind; wire into `runtime/mod.rs` and `runtime/settings/{read,write}.rs`.
2. Register `"theater"` in `crates/tauri/capabilities/default.json`, `Web/src/Service/managedWindows.ts`, `ControlBar.tsx`, `CompanionStage.tsx`, and `App.tsx`.
3. Create `Web/src/Service/theaterApi.ts` and `Web/src/UI/Theater/TheaterWindow.tsx` (lazy-loaded from `App.tsx` so main companion startup stays lean).
4. Verify with `npm --prefix elaina-rs/Web run build`, `cargo check --workspace --all-targets`, `cargo test -p elaina-core --lib runtime::theater`, `cargo test -p elaina-tauri`, and `deploy-debug.ps1 -NoRestart -SkipWeb`.
5. Update Phase 5 Results and commit cleanly.

Verification:
- `npm --prefix elaina-rs/Web run build`
- `cargo check --workspace --all-targets`
- `cargo test -p elaina-core --lib runtime::theater`
- `cargo test -p elaina-tauri`
- `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb`

Real-run plan:
- Verify Rust Theater store/card/rewind/firewall unit tests, all 14 Web build gates (`check-window-shell`, `check-protocol-boundary`, `check-core-boundaries`, etc.), `vite build` code-split bundle, Tauri unit tests, and SHA-256 debug deployment to `Startup/`.

Startup sync plan:
- Sync verified debug executable to `Startup/elaina-tauri-debug.exe` via `deploy-debug.ps1 -NoRestart -SkipWeb`.

Rollback/follow-up risks:
- Theater is lazy-loaded (`React.lazy`) and isolated in its own managed window, adding minimal resident memory overhead to the Desktop Companion window when closed.
- Live LLM/TTS/Image feel inside the Theater window requires user testing with configured providers.

### Phase 5 Results

Changed:
- Added `crates/core/src/runtime/theater.rs` (`TheaterManager`, `TheaterSession`, `TheaterTurn`) with local `Data/Theater/` persistence, built-in Elaina companion preset (`CompanionShared`, `flowbackOptIn: false`), SillyTavern Chara Card v2 PNG/JSON import (`MemoryScope::Isolated` enforced by default), hybrid E5/keyword Lorebook retrieval, unified `StageBeat` NDJSON turn runner with plain-prose fallback, branch rewind, async scene background cache integration, and on-demand Event CG generation (`theater_generate_cg`).
- Wired `theater_state`, `theater_session`, and `theater_*` write actions through `runtime/mod.rs` and `runtime/settings/{read,write}.rs`.
- Registered managed window `"theater"` (`1280x760`, `min_width: 960`, `min_height: 620`) in `crates/tauri/capabilities/default.json`, `Web/src/Service/managedWindows.ts`, `useCompanionPresentation.ts` (including companion always-on-top layer demotion while Theater is open), `ControlBar.tsx`, `CompanionStage.tsx`, and lazy-loaded route in `App.tsx`.
- Added `Web/src/Service/theaterApi.ts` and `Web/src/UI/Theater/TheaterWindow.tsx` implementing the 4-layer Galgame theater UI (cached scene backdrop + portrait stage with camera cues + Event CG lightbox + translucent dialogue box with typewriter, click/Space advance, Auto, Beat `N+1` voice prefetch via `prepareCachedSpeech`, Backlog & branch rewind, Action Sparks + free input, drag-and-drop Chara Card v2 import, and explicit Memory Firewall indicator/toggles).

Verified:
- `npm --prefix elaina-rs/Web run build`: passed (`tsc`, all 14 frontend/protocol/window-shell/doc/core-boundary/settings-boundary/linux-compat gates with 0 known boundary debt, and `vite build`).
- `cargo check --workspace --all-targets`: passed with 0 errors.
- `cargo test -p elaina-core --lib runtime::theater`: passed (built-in preset, Chara Card v2 import, Memory Firewall enforcement, branch rewind, NDJSON + sparks parsing and plain-prose fallback).
- `cargo test -p elaina-tauri`: 23 passed, 0 failed.

Real-run result:
- Debug binary built (`54.8 MB`), linked, and verified on Windows. Live LLM/TTS/Image/CG generation inside the Theater window awaits user verification with configured providers.

Startup sync result:
- `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb` succeeded and deployed SHA-256 verified `Startup/elaina-tauri-debug.exe` (`B1BBBAFDD00D9DA21B288AF466BFD932B5F9A37F1286E0EA4BF91DD35E3367F4`).

Problems encountered:
- Matched `commandBus.prepareCachedSpeech` in `TheaterWindow.tsx` and `MemoryRepo::get_all_user_facts` (`UserFact::{key, value}`) in `runtime/theater.rs`.

Remaining risks/follow-up: proceed to Phase 6 (Pure Companion Settings controls for Ambient Privacy Blacklist / Close-Eyes / Open Threads and final full verification).
Commit: `feat(phase-5): add Multimodal Visual Novel RP Theater window, Chara Card v2 import, and scene/CG pipeline`

---

## Phase 6 Record: Pure Companion Settings Polish And Final Verification

Scope:
- Add an **Ambient Presence & Privacy** control section inside `Web/src/UI/Settings/SettingsTabCompanion.tsx`:
  - Displays live companion posture (`currentPosture`) and built-in sensitive window redaction summary.
  - Exposes the one-key `closeEyes` toggle synced with `engine.presence`.
  - Exposes custom privacy blacklist management (`updatePrivacyBlacklist`) for user-specified apps or window title substrings.
- Run the complete final verification suite across Web, Rust Core, Tauri, Docs, Release Gate, Core Boundaries, and Windows debug deployment to `Startup/`.

Affected surfaces:
- `elaina-rs/Web/src/UI/Settings/SettingsTabCompanion.tsx`.
- `elaina-rs/Docs/programs/BREATHING_COMPANION_REDESIGN_PLAN.md`.

Path/OS compatibility check:
- All controls dispatch through `commandBus` protocol commands without touching OS-specific paths.

Implementation steps:
1. Add the Ambient Presence & Privacy section to `SettingsTabCompanion.tsx` (using zero native `<select>` elements and respecting `check-settings-lumos-boundary.mjs`).
2. Run full verification: `npm --prefix elaina-rs/Web run build`, `cargo check --workspace --all-targets`, targeted `elaina-core` unit tests across all redesign modules (`domain::stage`, `service::performance`, `domain::perception`, `infra::environment_sensor`, `engine::presence`, `runtime::theater`, `service::dialogue::prompt_builder`), `cargo test -p elaina-tauri`, and `deploy-debug.ps1 -NoRestart -SkipWeb`.
3. Update Phase 6 Results and commit cleanly.

Verification:
- `npm --prefix elaina-rs/Web run build`
- `cargo check --workspace --all-targets`
- `cargo test -p elaina-core --lib` (all redesign modules)
- `cargo test -p elaina-tauri`
- `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb`

Real-run plan:
- Verify all automated Web gates, Rust unit tests, and Windows debug binary SHA-256 sync to `Startup/elaina-tauri-debug.exe`. Live desktop feel (posture transitions, micro-thoughts, live LLM/TTS/CG inside Theater) is ready for user testing.

Startup sync plan:
- Deploy final verified debug executable to `Startup/elaina-tauri-debug.exe` via `deploy-debug.ps1 -NoRestart -SkipWeb`.

Rollback/follow-up risks:
- PostgreSQL-backed `elaina-core` tests remain to be re-run once local PostgreSQL is started on this machine.
- `elaina-rs/social-connector/` and `elaina-rs/agent-tool-sdk/` remain untouched until user confirmation.

### Phase 6 Results

Changed:
- Added the **呼吸陪伴与隐私边界 (Ambient Presence & Privacy)** control section to `Web/src/UI/Settings/SettingsTabCompanion.tsx`, exposing live companion posture display, one-key `closeEyes` toggle, and custom privacy blacklist management via `commandBus`.

Verified:
- `npm --prefix elaina-rs/Web run build`: passed (`tsc`, all 14 frontend/protocol/window-shell/render-sync/speech-lifecycle/mouth-signal/release-gate/docs/linux-compat/core-boundaries/settings-boundary/model-catalog/media-routing/lumos gates with 0 known boundary debt, and `vite build`).
- `cargo check --workspace --all-targets`: passed with 0 errors.
- `cargo test -p elaina-core --lib` across all redesign suites (`domain::stage`, `service::performance`, `domain::perception`, `infra::environment_sensor`, `engine::presence`, `runtime::theater`, `service::dialogue::prompt_builder`): all passed, 0 failed.
- `cargo test -p elaina-tauri`: 23 passed, 0 failed.

Real-run result:
- Final Windows debug binary built (`54.8 MB`), linked, and verified. Live interactive visual/audio/LLM/TTS/CG feel on desktop awaits user testing.

Startup sync result:
- `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb` succeeded and deployed SHA-256 verified `Startup/elaina-tauri-debug.exe` (`D307D86FD897EEFCD55C951FA4FDF10A37C513B978E857991D1D7E80EAD1AFB5`).

Problems encountered: none.
Remaining risks/follow-up:
- Re-run PostgreSQL-backed `elaina-core` tests once local PostgreSQL is started on this machine.
- `elaina-rs/social-connector/` and `elaina-rs/agent-tool-sdk/` remain untouched until user confirms whether to keep or retire them.
Commit: `feat(phase-6): add ambient presence and privacy blacklist controls in companion settings`

---

## Phase 6.5 Record: Warm Editorial UI Overhaul, Hierarchical Spring Mascot Animation, Dock Overflow Fix, And Canon Naming

Scope:
- **Mascot Animation Overhaul** (`Web/src/components/MascotCanvas/MotionController.ts`, `Web/src/components/MascotCanvas.tsx`):
  - Replace raw pixel head translation (`dx += headX`) with neck-pivoted hierarchical rotation + subtle arc motion so the head never detaches from the collar/neck.
  - Anchor torso breathing to the lower body/feet pivot with an organic asymmetric breath curve (inhale ~38%, gentle hold, exhale ~62%) so shoes stay grounded.
  - Add second-order spring-damper physics for front/back hair follow-through driven by head angular velocity + gentle multi-harmonic ambient drift.
  - Fix smeared flat eye squashing on blink / `eyes_closed`: smoothly fade iris and eyewhite opacity as eyelids close (`close > 0.55`), compress eyelash naturally, and draw crisp closed-eyelash arcs matching the illustration linework.
  - Replace mechanical sine eye drift with natural fixation + micro-saccade gaze behavior and frame-rate-independent exponential smoothing.
- **Claude-Style Warm Editorial Paper UI** (`Web/src/index.css`, `SpeechBubble.tsx`, `UserSpeechBubble.tsx`, `HeaderBadges.css`, `ControlBar.tsx`, `WindowControls.tsx`, `ChatPanel.tsx`, `OfflineJourneyCard.css`, `MicroThoughtBubble.tsx`, `TheaterWindow.tsx`):
  - Establish clear typography contrast: geometric sans (`--font-sans`) for all UI chrome/buttons/badges/controls, literary serif (`--font-serif`) strictly for Elaina's spoken lines, story narration, and editorial headings, monospace (`--font-mono`) for tabular telemetry.
  - Replace heavy dark-purple/black-gold gaming surfaces with warm alabaster/parchment glass (`#FAF8F4` / `#F3EFE8`), warm charcoal ink (`#23201D`), muted stone secondary ink (`#6E675F`), refined terracotta accent (`#C96442`), hairline borders (`rgba(35,32,29,0.11)`), and diffused paper shadows readable over both light and dark desktop windows.
- **Layout & Overflow Fixes** (`CompanionStage.tsx`, `ControlBar.tsx`, `SpeechBubble.tsx`, `App.tsx`):
  - Expand and rebalance `controlBar` (`width: 432`, `height: 50`, compact `34px` controls, no bloated `scale-[1.15]` / `animate-goldPulse`, hairline divider before `WindowControls`) so zero buttons ever overflow the dock.
  - Prevent `OfflineJourneyCard` collapsed reminder from overlapping an active `SpeechBubble`, and move `SpeechBubble` hide/stop actions cleanly inside the bubble header so text never clips or collides with floating badges.
- **Wandering Witch Canon Naming** (`managedWindows.ts`, `ControlBar.tsx`, `TheaterWindow.tsx`, `runtime/theater.rs`):
  - Rename the RP surface from generic `"视觉小说剧场"` to **「妮可冒险谭」** (`Niké's Chronicles`, canon storybook from *Wandering Witch: The Journey of Elaina*).

Affected surfaces:
- `elaina-rs/Web/src/components/MascotCanvas/{MotionController.ts}` and `MascotCanvas.tsx`.
- `elaina-rs/Web/src/index.css`.
- `elaina-rs/Web/src/UI/{SpeechBubble.tsx,UserSpeechBubble.tsx,HeaderBadges.css,ControlBar.tsx,WindowControls.tsx,ChatPanel.tsx,CompanionStage.tsx,OfflineJourneyCard.css,MicroThoughtBubble.tsx,LoadingScreen.tsx,Theater/TheaterWindow.tsx}`.
- `elaina-rs/Web/src/Service/managedWindows.ts` and `Web/src/App.tsx`.
- `elaina-rs/crates/core/src/runtime/theater.rs`.
- `elaina-rs/Docs/programs/BREATHING_COMPANION_REDESIGN_PLAN.md`.

Path/OS compatibility check:
- Pure CSS/Canvas/React + string updates; no OS-specific or hard-coded paths.

Implementation steps:
1. Overhaul `MotionController.ts` and `MascotCanvas.tsx` with neck-pivoted head kinematics, feet-anchored organic breathing, hair spring physics, gaze micro-saccades, and clean closed-eyelid rendering.
2. Overhaul `index.css` and all Surface A companion overlays (`SpeechBubble`, `UserSpeechBubble`, `HeaderBadges.css`, `ControlBar`, `WindowControls`, `ChatPanel`, `OfflineJourneyCard.css`, `MicroThoughtBubble`, `LoadingScreen`, `CompanionStage`, `App.tsx`) to the warm Claude-style editorial paper aesthetic with zero dock overflow and zero bubble overlap.
3. Overhaul Surface B (`TheaterWindow.tsx`, `managedWindows.ts`, `runtime/theater.rs`) to the warm editorial paper aesthetic and canon name **「妮可冒险谭」**.
4. Verify with `npm --prefix elaina-rs/Web run build`, `cargo check --workspace --all-targets`, `cargo test -p elaina-core --lib runtime::theater`, `cargo test -p elaina-tauri`, and `deploy-debug.ps1 -NoRestart -SkipWeb`.
5. Update Phase 6.5 Results and commit cleanly.

Verification:
- `npm --prefix elaina-rs/Web run build`
- `cargo check --workspace --all-targets`
- `cargo test -p elaina-core --lib runtime::theater`
- `cargo test -p elaina-tauri`
- `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb`

Real-run plan:
- Build and sync `Startup/elaina-tauri-debug.exe` via `deploy-debug.ps1 -NoRestart -SkipWeb` for immediate live visual verification by the user.

Startup sync plan:
- Sync verified debug executable to `Startup/elaina-tauri-debug.exe`.

Rollback/follow-up risks:
- Existing Settings window (`SettingsPanel.tsx`) retains its scoped warm-charcoal editorial dark theme (`.elaina-settings`) until separately unified to light paper if requested, while all main desktop companion overlays, splash screen, and 「妮可冒险谭」 adopt the warm alabaster editorial paper theme.

### Phase 6.5 Results

Changed:
- Overhauled mascot animation kinematics in `Web/src/components/MascotCanvas/MotionController.ts` and `Web/src/components/MascotCanvas.tsx`: frame-rate-independent exponential smoothing, asymmetric human breath wave anchored to the feet pivot, neck-pivoted unified head rotation (eliminating head/neck detachment), crown-anchored second-order spring-damper hair sway, natural fixation + micro-saccade gaze, and clean closed-eyelid rendering (fading iris/eyewhite alpha to zero while drawing crisp curved closed-eyelash arcs instead of squashing bitmaps).
- Overhauled Surface A desktop companion styling and typography (`Web/src/index.css`, `SpeechBubble.tsx`, `UserSpeechBubble.tsx`, `HeaderBadges.css`, `ControlBar.tsx`, `WindowControls.tsx`, `ChatPanel.tsx`, `OfflineJourneyCard.css`, `MicroThoughtBubble.tsx`, `LoadingScreen.tsx`, `CompanionStage.tsx`, `App.tsx`) to a Claude-style warm alabaster paper palette (`#FAF8F4` / `#F2EDE4` / `#23201D` ink / `#C96442` terracotta) with distinct sans UI chrome (`--font-sans`), serif dialogue/story prose (`--font-serif`), and monospace telemetry (`--font-mono`).
- Fixed bottom `ControlBar` overflow (`controlBar` rect widened to `448x52`, `w-max` pill, compact `32px` action buttons + `28px` window controls separated by a vertical hairline, removed `scale-[1.15]` / `animate-goldPulse`) and prevented `OfflineJourneyCard` from overlapping an active `SpeechBubble` (plus moved hide/stop actions cleanly inside the bubble header).
- Renamed Surface B RP theater to the *Wandering Witch* canon title **「妮可冒险谭」** (*Niké's Chronicles*) across `managedWindows.ts`, `ControlBar.tsx`, `TheaterWindow.tsx`, and `crates/core/src/runtime/theater.rs`, and restyled `TheaterWindow.tsx` into the warm illustrated-book paper aesthetic.

Verified:
- `npm --prefix elaina-rs/Web run build`: passed (`tsc`, all 14 frontend/protocol/window-shell/render-sync/speech-lifecycle/mouth-signal/release-gate/docs/linux-compat/core-boundaries/settings-boundary/model-catalog/media-routing/lumos gates with 0 known boundary debt, and `vite build`).
- `cargo check --workspace --all-targets`: passed with 0 errors.
- `cargo test -p elaina-core --lib runtime::theater`: 2 passed, 0 failed.
- `cargo test -p elaina-tauri`: 23 passed (21 lib + 2 bin), 0 failed.

Real-run result:
- Debug binary built (`54.8 MB`), linked, and verified on Windows. Live desktop visual feel of the warm editorial UI, bottom dock fit, and spring mascot animation awaits user observation after restarting `Startup/elaina-tauri-debug.exe`.

Startup sync result:
- `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb` succeeded and deployed SHA-256 verified `Startup/elaina-tauri-debug.exe` (`8AEEE07964C241406970B6564472450893DC1F91AB87FD5C9F696B07D9DE4DA4`).

Problems encountered:
- Removed an unused `now` local variable flagged by `tsc` in `MascotCanvas.tsx` before re-running full verification.

Remaining risks/follow-up:
- `SettingsPanel` currently uses a scoped warm-charcoal editorial dark theme (`.elaina-settings`) to preserve contrast on legacy settings tabs; can be unified to warm alabaster paper in a follow-up if desired.
- Separate pre-existing `style-bert-vits2-jpextra` exit code 103 observed in the user's screenshot belongs to `Tool/voice/` (user-owned dirty working tree) and was left untouched.
Commit: `style(phase-6.5): warm editorial UI overhaul, hierarchical mascot spring animation, and Nike's Chronicles naming`

---

## Phase 6.6 Record: Surface A Ashen-Silver & Ruri-iro Translucent Glass Theme And Zero-Overlap Overlay Layout

Scope:
- Preserve Surface B (`TheaterWindow.tsx` / 「妮可冒险谭」) in its approved warm illustrated-book paper design.
- Restyle Surface A (main desktop companion overlays & splash screen) from opaque warm alabaster/terracotta into Elaina's signature **Ashen Silver-Grey + Ruri-iro (琉璃蓝) translucent frosted glass** (`0.64–0.76` opacity + `backdrop-filter: blur(22px) saturate(1.45)`, specular glass edge, deep slate ink `#1A2130`, translucent lapis-azure `#3B6CC4` accents) while keeping the clear sans / serif / mono typography hierarchy.
- Eliminate the live overlap between `ChatPanel` and `ControlBar` (and bound `SpeechBubble` / `UserSpeechBubble` heights) so no desktop companion panels collide horizontally or vertically.

Affected surfaces:
- `elaina-rs/Web/src/index.css`
- `elaina-rs/Web/src/UI/CompanionStage.tsx`
- `elaina-rs/Web/src/UI/ControlBar.tsx`
- `elaina-rs/Web/src/UI/WindowControls.tsx`
- `elaina-rs/Web/src/UI/ChatPanel.tsx`
- `elaina-rs/Web/src/UI/SpeechBubble.tsx`
- `elaina-rs/Web/src/UI/UserSpeechBubble.tsx`
- `elaina-rs/Web/src/UI/HeaderBadges.css`
- `elaina-rs/Web/src/UI/OfflineJourneyCard.css`
- `elaina-rs/Web/src/UI/MicroThoughtBubble.tsx`
- `elaina-rs/Web/src/UI/LoadingScreen.tsx`
- `elaina-rs/Docs/programs/BREATHING_COMPANION_REDESIGN_PLAN.md`

Path/OS compatibility check:
- Pure CSS/React layout and styling updates; no OS-specific or hard-coded paths.

Implementation steps:
1. Update `DEFAULT_LAYOUT_RECTS` in `CompanionStage.tsx` so `controlBar`, `chatPanel`, `userBubble`, `bubble`, `mascot`, and `badges` occupy strictly disjoint vertical/horizontal bands (moving `chatPanel` above `controlBar` with `12px` clearance, capping `SpeechBubble` and `UserSpeechBubble` max heights, and replacing legacy purple layout-edit indicators with ruri-iro).
2. Retheme all Surface A glass overlays and `LoadingScreen.tsx` to translucent Ashen Silver-Grey + Ruri-iro glass while keeping `TheaterWindow.tsx` untouched.
3. Verify with `npm --prefix elaina-rs/Web run build`, `cargo check --workspace --all-targets`, `cargo test -p elaina-tauri`, and `deploy-debug.ps1 -NoRestart -SkipWeb`.
4. Update Phase 6.6 Results and commit cleanly.

Verification:
- `npm --prefix elaina-rs/Web run build`
- `cargo check --workspace --all-targets`
- `cargo test -p elaina-tauri`
- `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb`

Real-run plan:
- Build and sync `Startup/elaina-tauri-debug.exe` via `deploy-debug.ps1 -NoRestart -SkipWeb` for user live observation.

Startup sync plan:
- Deploy SHA-256 verified debug executable to `Startup/elaina-tauri-debug.exe`.

Rollback/follow-up risks:
- Users who previously dragged panels in Layout Edit Mode retain their saved `elaina_layout_offsets`; default layout offsets (`{}`) immediately inherit the zero-overlap coordinates.

### Phase 6.6 Results

Changed:
- Preserved Surface B (`Web/src/UI/Theater/TheaterWindow.tsx` / 「妮可冒险谭」) in its approved warm illustrated-book paper design.
- Rethemed Surface A desktop companion overlays and splash screen (`Web/src/index.css`, `CompanionStage.tsx`, `ControlBar.tsx`, `WindowControls.tsx`, `ChatPanel.tsx`, `SpeechBubble.tsx`, `UserSpeechBubble.tsx`, `HeaderBadges.css`, `OfflineJourneyCard.css`, `MicroThoughtBubble.tsx`, `LoadingScreen.tsx`) into Elaina's signature **Ashen Silver-Grey + Ruri-iro (琉璃蓝) translucent frosted glass** (`0.64–0.74` opacity + `backdrop-filter: blur(22px) saturate(1.45)`, specular white glass rim, deep slate ink `#1A2130`, glazed ruri accent `#3B6CC4`) while keeping sans/serif/mono typography separation.
- Eliminated the `ChatPanel` / `ControlBar` overlap in `CompanionStage.tsx` (`DEFAULT_LAYOUT_RECTS`): `controlBar` sits along the bottom-right (`width: 396, height: 48, top: vh - 60`), `chatPanel` sits cleanly above it and left of `mascot` (`top: vh - 182, bottom: vh - 72`, `12px` vertical clearance above `controlBar` and `24px` horizontal clearance left of `mascot`), and `SpeechBubble` (`max-h-[240px]`) / `UserSpeechBubble` (`max-h-[76px]`) are height-bounded in disjoint bands above `chatPanel`.

Verified:
- `npm --prefix elaina-rs/Web run build`: passed (`tsc`, all 14 frontend/protocol/window-shell/render-sync/speech-lifecycle/mouth-signal/release-gate/docs/linux-compat/core-boundaries/settings-boundary/model-catalog/media-routing/lumos gates with 0 known boundary debt, and `vite build`).
- `cargo check --workspace --all-targets`: passed with 0 errors.
- `cargo test -p elaina-tauri`: passed (23/23).

Real-run result:
- Debug binary built (`54.8 MB`), linked, and verified on Windows. Live desktop translucency and panel separation await user observation after restarting `Startup/elaina-tauri-debug.exe`.

Startup sync result:
- `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb` succeeded and deployed SHA-256 verified `Startup/elaina-tauri-debug.exe` (`E57AA3AB3F1D3F76B72CC7387DC01E1D40F33633B2C5840563D091E5A6508ED6`).

Problems encountered: none.
Remaining risks/follow-up: if the user previously dragged overlays in Layout Edit Mode, clicking the layout reset button clears saved `elaina_layout_offsets` so all panels snap to the new disjoint bands.
Commit: `style(phase-6.6): switch Surface A companion overlays to translucent ash-silver and ruri-iro glass with zero-overlap layout`

---

## Phase 6.7 Record: High-Legibility Text Cards Over Transparent WebView2 And LXGW WenKai Open-Source Typography

Scope:
- Fix unreadable desktop bleed-through on text cards (`SpeechBubble`, `UserSpeechBubble`, `ChatPanel`, `OfflineJourneyCard`, `MicroThoughtBubble`, dropdown popovers): because Windows transparent WebView2 overlays do not blur external desktop windows behind them, raise text-card backing opacity to `0.96–0.98` in Elaina's Ashen-Silver + Ruri-iro palette while keeping light frosted translucency (`0.86–0.88`) on compact chrome capsules (`HeaderBadges`, `ControlBar`). Also enlarge `SpeechBubble` height budget to `272px` (`bubble.top = Math.max(72, vh - 568)`) so Chinese + Japanese opening greetings display without clipping.
- Wire the repository's open-source **`Data/Fonts/LXGWWenKai-Regular.ttf`** (霞鹜文楷) into the app at runtime via `capability.renderer_resource` (`resource: "font_path"`) + Tauri `convertFileSrc` + browser `FontFace` API (zero binary bloat; keeps bundled `@fontsource-variable/noto-serif-sc` in `index.css` as immediate fallback and display serif).

Affected surfaces:
- `elaina-rs/crates/core/src/renderer/resource.rs`
- `elaina-rs/Web/src/Service/commandBus.ts`
- `elaina-rs/Web/src/App.tsx`
- `elaina-rs/Web/src/index.css`
- `elaina-rs/Web/src/UI/{CompanionStage.tsx,SpeechBubble.tsx,UserSpeechBubble.tsx,ChatPanel.tsx,ControlBar.tsx,HeaderBadges.css,OfflineJourneyCard.css,MicroThoughtBubble.tsx}`
- `elaina-rs/Docs/programs/BREATHING_COMPANION_REDESIGN_PLAN.md`

Path/OS compatibility check:
- `get_font_path()` resolves `Data/Fonts/LXGWWenKai-Regular.ttf` relative to `get_project_root()` via `PathBuf::join`; frontend converts via `convertFileSrc` and gracefully falls back to bundled `Noto Serif SC Variable` if absent.

Implementation steps:
1. Expose `"font_path"` in `RendererResourceCapability` (`crates/core/src/renderer/resource.rs`) and `commandBus.getFontPath()` (`Web/src/Service/commandBus.ts`).
2. Load `"LXGW WenKai"` once at app startup in `Web/src/App.tsx` via `FontFace` and put `"LXGW WenKai"` + `"Noto Serif SC Variable"` first in `Web/src/index.css` typography stacks (eliminating system Microsoft YaHei fallback).
3. Raise Surface A text-card opacity to `0.96–0.98` Ash-Silver + Ruri-iro (`SpeechBubble`, `UserSpeechBubble`, `ChatPanel`, `OfflineJourneyCard.css`, `MicroThoughtBubble`, dropdowns, `systemNotice`) while keeping `HeaderBadges` and `ControlBar` lightly translucent (`0.86–0.88`), and give `SpeechBubble` `272px` height budget with zero overlap.
4. Verify with `npm --prefix elaina-rs/Web run build`, `cargo check --workspace --all-targets`, `cargo test -p elaina-core --lib renderer::resource`, `cargo test -p elaina-tauri`, and `deploy-debug.ps1 -NoRestart -SkipWeb`.
5. Update Phase 6.7 Results and commit cleanly.

Verification:
- `npm --prefix elaina-rs/Web run build`
- `cargo check --workspace --all-targets`
- `cargo test -p elaina-tauri`
- `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb`

Real-run plan:
- Build and sync `Startup/elaina-tauri-debug.exe` via `deploy-debug.ps1 -NoRestart -SkipWeb` for user live confirmation of text legibility and LXGW WenKai rendering.

Startup sync plan:
- Deploy SHA-256 verified debug executable to `Startup/elaina-tauri-debug.exe`.

Rollback/follow-up risks:
- If `Data/Fonts/LXGWWenKai-Regular.ttf` is removed on a user machine, typography cleanly falls back to bundled `Noto Serif SC Variable`.

### Phase 6.7 Results

Changed:
- Exposed `"font_path"` (`Data/Fonts/LXGWWenKai-Regular.ttf`) through `RendererResourceCapability` (`crates/core/src/renderer/resource.rs`) and `commandBus.getFontPath()` (`Web/src/Service/commandBus.ts`), loaded `"LXGW WenKai"` at runtime via Tauri `convertFileSrc` + `FontFace` (`weight: "100 900"`) in `Web/src/App.tsx` (zero binary bloat), and updated `Web/src/index.css` `--font-sans` / `--font-serif` stacks to prioritize `"LXGW WenKai"` followed by bundled `"Noto Serif SC Variable"`.
- Eliminated desktop bleed-through on Surface A text-bearing surfaces (`SpeechBubble.tsx`, `UserSpeechBubble.tsx`, `ChatPanel.tsx`, `OfflineJourneyCard.css`, `MicroThoughtBubble.tsx`, `CompanionStage.tsx` notice, `ControlBar.tsx` voice menu, `HeaderBadges.css` telemetry popover) by raising their Ashen-Silver + Ruri-iro backing opacity to `0.96–0.98`, while keeping light frosted translucency (`0.85–0.88`) on compact chrome capsules (`HeaderBadges`, `ControlBar`).
- Increased `SpeechBubble` height budget to `272px` (`bubble.top = Math.max(72, vh - 568)`) with clear dark slate ink (`#161E2E`) and readable Japanese subtitle (`#3E4E68`) so opening greetings display cleanly without clipping or overlapping `userBubble`.

Verified:
- `npm --prefix elaina-rs/Web run build`: passed (`tsc`, all 14 frontend/protocol/window-shell/render-sync/speech-lifecycle/mouth-signal/release-gate/docs/linux-compat/core-boundaries/settings-boundary/model-catalog/media-routing/lumos gates with 0 known boundary debt, and `vite build`).
- `cargo check --workspace --all-targets`: passed with 0 errors.
- `cargo test -p elaina-tauri`: passed (23/23).

Real-run result:
- Debug binary built (`54.8 MB`, unchanged binary size), linked, and verified on Windows. Live rendering of `LXGW WenKai` and text-card contrast over dark terminals awaits user confirmation after restarting `Startup/elaina-tauri-debug.exe`.

Startup sync result:
- `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb` succeeded and deployed SHA-256 verified `Startup/elaina-tauri-debug.exe` (`DBAF719F2215FDEDB067F88B96B30FC0AEE514DEA56D2589D553D414F0849073`).

Problems encountered: none.
Remaining risks/follow-up: if `Data/Fonts/LXGWWenKai-Regular.ttf` is absent, typography falls back automatically to bundled `Noto Serif SC Variable`.
Commit: `style(phase-6.7): wire LXGW WenKai runtime font and high-legibility Ash-Ruri text cards`

---

## Phase 6.8 Record: Opaque Slate-Ash & Ruri-iro Settings Window And Full-Rig Autonomous Mascot Animation

Scope:
- **Opaque Settings & Lumos Handbook** (`Web/src/UI/SettingsPanel.tsx`, `Web/src/UI/Settings/SettingsTabSecurity.tsx`, `Web/src/UI/LumosHandbook.css`, `Web/src/index.css`):
  - Replace the semi-transparent purple backdrop on `SettingsPanel` (`rgba(20,13,33,0.88)` / `bg-[#120d20]/55` / `bg-[#0f1428]/45`) with a **100% opaque Slate-Ash & Ruri-iro palette** (`#141821` / `#1A1F2B` / `#3B6CC4` / `#7AA6EC`) so terminal logs and desktop windows behind Settings never bleed through.
  - Align `.elaina-settings`, `@theme`, sliders, checkboxes, radios, security banner, and `LumosHandbook.css` to the same opaque Slate-Ash & Ruri-iro palette and `var(--font-sans)` (`LXGW WenKai`).
- **Expressive Full-Rig Autonomous Mascot Animation** (`Web/src/components/MascotCanvas/MotionController.ts`, `Web/src/components/MascotCanvas.tsx`):
  - Drive all separated PSD puppet layers instead of only head tilt and breathing:
    - **`handwear-l` / `handwear-r`**: shoulder-pivoted natural asymmetric arm sway, breathing shoulder lift, speaking emphasis gestures, and click/wave reactions.
    - **`bottomwear` / `bottomwear-front` / `bottomwear-behind`**: waist-anchored second-order skirt spring sway & subtle hem shear coupled to body weight shift and ambient breeze.
    - **`headwear` & `objects`**: include `headwear` in head kinematics and add gentle pendulum secondary sway for held props (`objects`).
    - **2.5D Live2D-style face parallax (`headTurnX` / `headTurnY`)**: inner facial features lead slightly while ears and back hair counter-shift for genuine depth during head turns.
    - **Independent left/right eyelids (`blinkLeft`, `blinkRight`) + mood-aware eyelid arc curvature**: enables playful single-eye winks (`wink_tease`, `Smug`/`Teasing`) and happy curved smile-blinks (`Happy`/`Gentle`).
    - **Autonomous Idle Life-Beat Choreographer**: every 5.5–11s smoothly blends organic micro-behaviors (`head_tilt_curious`, `gentle_sigh_settle`, `look_around_glance`, `happy_sway_hum`, `arm_adjust`, `wink_tease`), plus **speech-driven head/brow/arm emphasis** whenever Elaina is talking.

Affected surfaces:
- `elaina-rs/Web/src/UI/SettingsPanel.tsx`
- `elaina-rs/Web/src/UI/Settings/SettingsTabSecurity.tsx`
- `elaina-rs/Web/src/UI/LumosHandbook.css`
- `elaina-rs/Web/src/index.css`
- `elaina-rs/Web/src/components/MascotCanvas/MotionController.ts`
- `elaina-rs/Web/src/components/MascotCanvas.tsx`
- `elaina-rs/Docs/programs/BREATHING_COMPANION_REDESIGN_PLAN.md`

Path/OS compatibility check:
- Pure CSS/Canvas/TypeScript changes; no OS-specific paths.

Implementation steps:
1. Make `SettingsPanel.tsx`, `SettingsTabSecurity.tsx`, `LumosHandbook.css`, and `index.css` `.elaina-settings` 100% opaque Slate-Ash & Ruri-iro with zero purple/orange leftovers and zero bleed-through.
2. Upgrade `MotionController.ts` with autonomous idle life-beat choreography, speech-driven gestures, shoulder-pivoted arm curves, waist-anchored skirt spring physics, 2.5D face turn parallax, and independent left/right eyelids with happy-arc curve support.
3. Upgrade `MascotCanvas.tsx` to classify and animate `handwear-l`/`handwear-r`, `bottomwear*`, `objects`, `headwear`, 2.5D face parallax, and independent left/right eyelids cleanly without seam detachment.
4. Verify with `npm --prefix elaina-rs/Web run build`, `cargo check --workspace --all-targets`, `cargo test -p elaina-tauri`, and `deploy-debug.ps1 -NoRestart -SkipWeb`.
5. Update Phase 6.8 Results and commit cleanly.

Verification:
- `npm --prefix elaina-rs/Web run build`
- `cargo check --workspace --all-targets`
- `cargo test -p elaina-tauri`
- `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb`

Real-run plan:
- Build and sync `Startup/elaina-tauri-debug.exe` via `deploy-debug.ps1 -NoRestart -SkipWeb` for user live observation of Settings opacity and full-rig mascot animation richness.

Startup sync plan:
- Deploy SHA-256 verified debug executable to `Startup/elaina-tauri-debug.exe`.

Rollback/follow-up risks:
- All arm (`±0.025..0.068 rad`), skirt (`±0.022 rad`), and 2.5D face parallax (`±3.5px`) ranges are tightly clamped to preserve PSD layer seams across all outfits (`书店`, `咖啡店`, `学院私服`, `春游`, `晚间`, etc.).

### Phase 6.8 Results

Changed:
- Replaced the semi-transparent purple backdrop on `SettingsPanel.tsx`, `SettingsTabSecurity.tsx`, `LumosHandbook.css`, and `index.css` (`@theme`, `.elaina-settings`, sliders, checkboxes, radios, select chevrons) with a **100% opaque Slate-Ash & Ruri-iro palette** (`#141821` / `#1A1F2B` / `#3B6CC4` / `#7AA6EC`) so terminal logs and desktop windows behind Settings never bleed through.
- Upgraded `MotionController.ts` and `MascotCanvas.tsx` from single-axis idle breathing into full-rig autonomous character animation across all separated PSD layers:
  - Added an **Autonomous Idle Life-Beat Choreographer** cycling naturally every 4.2–8.6s through 6 eased micro-behaviors (`head_tilt_curious`, `gentle_sigh_settle`, `look_around_glance`, `happy_sway_hum`, `arm_adjust`, `wink_tease`).
  - Added **speech-driven body language** (head accents, eyebrow lift, counter-phase conversational arm gestures driven by `mouthVisual` energy) and richer click/wave reactions.
  - Wired **shoulder-pivoted asymmetric arm motion** (`handwear-l`/`handwear-r`), **waist-anchored second-order skirt spring sway** (`bottomwear*`), **held prop pendulum** (`objects`), **`headwear` crown tracking**, **2.5D Live2D-style face turn parallax** (`headTurnX`/`headTurnY`), and **independent left/right eyelids** (`blinkLeft`/`blinkRight`) with mood-aware happy smile-eye arcs.

Verified:
- `npm --prefix elaina-rs/Web run build`: passed (`tsc`, all 14 frontend/protocol/window-shell/render-sync/speech-lifecycle/mouth-signal/release-gate/docs/linux-compat/core-boundaries/settings-boundary/model-catalog/media-routing/lumos gates with 0 known boundary debt, and `vite build`).
- `cargo check --workspace --all-targets`: passed with 0 errors.
- `cargo test -p elaina-tauri`: passed (23/23).

Real-run result:
- Debug binary built (`54.8 MB`), linked, and verified on Windows. Live visual feel of Settings opacity and the full-rig autonomous idle beats awaits user observation after restarting `Startup/elaina-tauri-debug.exe`.

Startup sync result:
- `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb` succeeded and deployed SHA-256 verified `Startup/elaina-tauri-debug.exe` (`0C541C5E558C5656CC90D4532E383320E27B9574831C8A6BEAA00ABA948B6ABA`).

Problems encountered: none.
Remaining risks/follow-up: if any specific outfit's shoulder or waist seam looks slightly too wide during an arm/skirt beat, amplitude clamps in `MotionController.ts` (`armLeftAngle`/`armRightAngle`, `skirtSway`) can be fine-tuned per taste.
Commit: `feat(phase-6.8): make Settings opaque slate-ruri and upgrade mascot to full-rig autonomous animation`

---

## Phase 6.9 Record: Depth-Guided Collar Split Around Neck For Layered PSD Caches

Scope:
- Fix the neck-occlusion bug in `Characters/Elaina/Clothing/私服` (and any future single-layer high-collar PSD outfits):
  - In `私服`, the PSD contains `04_neck.png` (`z=4`) behind `07_topwear.png` (`z=7`), where `07_topwear.png` includes both the front ruffled stand collar and the shaded inner back rim of the collar in a single layer. Consequently, the inner collar back rim covered Elaina's neck all the way up to her chin.
  - Use the outfit's existing per-pixel depth maps (`<outfit>/topwear_depth.png` vs `<outfit>/neck_depth.png`) with a non-skin color guard (so open-chest outfits like `书店`, `晚间`, `薰衣草少女`, `露肩` are untouched) and a 3×3 soft alpha feather to split the collar back rim into a separate `topwear-behind` layer placed strictly behind `neck`, leaving the ruffled collar front in front of `neck` (`topwear-behind < neck < topwear`).
- Persist this split logic in `Tool/image/psd/generate_cache.py` so future cache refreshes keep the fix automatically, and immediately apply it to the local `私服_cache_v3` (and `咖啡店_cache_v3` where applicable) runtime caches.

Affected surfaces:
- `Tool/image/psd/generate_cache.py`
- Local gitignored runtime caches under `Characters/Elaina/Clothing/{私服,咖啡店}/*_cache_v3/`
- `elaina-rs/Docs/programs/BREATHING_COMPANION_REDESIGN_PLAN.md`

Path/OS compatibility check:
- Uses `pathlib.Path` relative to `psd_path`; skips gracefully when sibling `topwear_depth.png` / `neck_depth.png` maps are absent.

Implementation steps:
1. Add `split_collar_around_neck(...)` to `Tool/image/psd/generate_cache.py` (with non-skin RGB distance guard >= 30 against median neck skin color, 3×3 feathered alpha transition, integer `z_index` preservation, and safe no-op when a `topwear` layer already sits behind `neck`).
2. Apply the feathered depth-guided collar split to `Characters/Elaina/Clothing/私服/私服_cache_v3/` (and `咖啡店_cache_v3/` if non-skin collar back rim is detected) and visually inspect the resulting composites against `src_img.png`.
3. Verify Python syntax (`Tool/image/psd/generate_cache.py`), `check-doc-links.mjs`, and `npm --prefix elaina-rs/Web run build`.
4. Update Phase 6.9 Results and commit cleanly.

Verification:
- Visual composite inspection of `私服_cache_v3` against `私服/src_img.png`
- `node elaina-rs/scripts/check-doc-links.mjs`
- `npm --prefix elaina-rs/Web run build`

Real-run plan:
- Runtime mascot renderer loads `model_layout.json` and slice PNGs directly from `Characters/Elaina/Clothing/私服/私服_cache_v3/`, so the fix takes effect immediately upon relaunching `Startup/elaina-tauri-debug.exe` without rebuilding the Rust binary.

Startup sync plan:
- Not required (no Rust or Web bundle source changed; `Startup/elaina-tauri-debug.exe` stays current at `0C541C5E558C5656CC90D4532E383320E27B9574831C8A6BEAA00ABA948B6ABA`).

Rollback/follow-up risks:
- Backup copies of the previous `07_topwear.png` and `model_layout.json` are not left inside `_cache_v3` to avoid stray files; `generate_cache.py --force` can cleanly rebuild any outfit cache from its `.psd` at any time.

### Phase 6.9 Results

Changed:
- Added `split_collar_around_neck(...)` to `Tool/image/psd/generate_cache.py` using sibling `topwear_depth.png` / `neck_depth.png` depth maps, a non-skin color distance guard (`rgb_dist >= 75.0` against median neck skin color so open-chest outfits are untouched), and a 3×3 feathered alpha edge to split single-layer high-collar back walls into `topwear-behind` strictly behind `neck` (`topwear-behind < neck < topwear`).
- Applied the feathered depth-guided collar split to the local runtime caches `Characters/Elaina/Clothing/私服/私服_cache_v3/` (`collar_behind_07_topwear.png` at `z=4`, `04_neck.png` at `z=5`, `07_topwear.png` front at `z=8`; `rgbDist=86.4`) and `Characters/Elaina/Clothing/咖啡店/咖啡店_cache_v3/` (`collar_behind_06_topwear.png` at `z=2`, `02_neck.png` at `z=3`, `06_topwear.png` front at `z=7`; `rgbDist=102.0`), while keeping all other outfits (`书店`, `晚间`, `海风`, `薰衣草少女`, `露肩`, `学院私服`, `现代都市立绘`, `春游`, `泳装`, `秋游`) clean and untouched.

Verified:
- Visual composite verification of live `私服_cache_v3` and `咖啡店_cache_v3` directly from disk (`model_layout.json` + slices) confirmed Elaina's neck cleanly emerges from the center of the collar, matching `src_img.png` with smooth anti-aliased edges.
- `node elaina-rs/scripts/check-doc-links.mjs` and `npm --prefix elaina-rs/Web run check:release-gate`: passed.

Real-run result:
- `MascotCanvas` loads `model_layout.json` and slice PNGs from disk at runtime; restarting `Startup/elaina-tauri-debug.exe` (or switching outfits) immediately renders the corrected `私服` / `咖啡店` collar-neck sandwich without needing a binary rebuild.

Startup sync result:
- Not required (no Rust or Web bundle source changed; `Startup/elaina-tauri-debug.exe` stays current at `0C541C5E558C5656CC90D4532E383320E27B9574831C8A6BEAA00ABA948B6ABA`).

Problems encountered:
- Initial `rgb_dist >= 30.0` threshold split open-chest skin layers on 4 outfits (`书店`, `晚间`, `海风`, `薰衣草少女`); tightened threshold to `>= 75.0` (clean margin between max open-chest `61.9` and min high-collar `86.4`) and restored pristine `topwear` slices for those 4 outfits from their source `topwear.png`.

Remaining risks/follow-up: awaiting live confirmation in `Startup/elaina-tauri-debug.exe`.
Commit: `fix(phase-6.9): split high-collar topwear back rim behind neck using PSD depth maps`

---

## Phase 6.10 Record: Restore Washed-Out Mouth Alpha Slices From Original Source Illustration

Scope:
- Fix faint / nearly invisible closed mouths on `私服` (`maxA=177`), `书店` (`maxA=161`), `春游` (`maxA=203`), and `学院私服` (`maxA=206`):
  - The AI PSD alpha-matting splitter exported thin closed-mouth slices with underestimated opacity (`maxA = 161..206`) and lightened RGB, so compositing over bright inpainted `face` skin washed out ~50% of the mouth's contrast (e.g. `私服` darkest mouth luminance washed from `168` in `src_img.png` up to `207`, disappearing at desktop display scale).
  - Add `restore_washed_mouth(...)` in `Tool/image/psd/generate_cache.py` so whenever a `mouth` slice has `maxA < 245` and sibling `<outfit>/src_img.png` exists, the slice pixels within a 3px-dilated safe mouth mask are restored directly from `src_img.png` with opacity ramped smoothly from `||face - src_img||`, matching the original illustration pixel-for-pixel when closed while remaining cleanly articulated during speech.
- Immediately apply the restoration to the 4 affected local runtime caches (`私服`, `学院私服`, `书店`, `春游`).

Affected surfaces:
- `Tool/image/psd/generate_cache.py`
- Local gitignored runtime caches under `Characters/Elaina/Clothing/{私服,学院私服,书店,春游}/*_cache_v3/*_mouth.png`
- `elaina-rs/Docs/programs/BREATHING_COMPANION_REDESIGN_PLAN.md`

Path/OS compatibility check:
- Uses `pathlib.Path` relative to `psd_path`; skips gracefully when `<outfit>/src_img.png` is absent or `mouth` already has `maxA >= 245`.

Implementation steps:
1. Add `restore_washed_mouth(...)` to `Tool/image/psd/generate_cache.py` and call it right after `split_collar_around_neck(...)`.
2. Apply the exact restoration to the 4 affected local runtime mouth slices (`私服`, `学院私服`, `书店`, `春游`) and verify `maxA == 255` and composite contrast matches `src_img.png`.
3. Verify with `node elaina-rs/scripts/check-doc-links.mjs` and `npm --prefix elaina-rs/Web run check:release-gate`.
4. Update Phase 6.10 Results and commit cleanly.

Verification:
- 4× zoomed visual composite check of all 4 restored mouths against `src_img.png`
- Post-write pixel audit verifying `maxA == 255` and matching darkest luminance on all 4 live cache slices
- `node elaina-rs/scripts/check-doc-links.mjs`
- `npm --prefix elaina-rs/Web run check:release-gate`

Real-run plan:
- Runtime mascot renderer loads `*_mouth.png` directly from disk; restarting `Startup/elaina-tauri-debug.exe` (or re-selecting the outfit) immediately shows the restored mouth without rebuilding the Rust binary.

Startup sync plan:
- Not required (runtime slice cache + PSD generator update only).

Rollback/follow-up risks:
- `generate_cache.py --force` can cleanly rebuild any outfit cache from its `.psd` at any time.

### Phase 6.10 Results

Changed:
- Added `restore_washed_mouth(...)` to `Tool/image/psd/generate_cache.py` right after `split_collar_around_neck(...)`: whenever an exported `mouth` slice has underestimated matting alpha (`maxA < 245`) and sibling `<outfit>/src_img.png` exists, restores crisp authored mouth pixels inside a 3px-dilated safe mouth mask from `src_img.png` with opacity ramped from `||face - src_img||`.
- Applied the exact restoration to all 4 affected local runtime caches:
  - `私服_cache_v3/15_mouth.png`: `maxA` `177 -> 255`, darkest luminance `207 -> 168` (exact match to `src_img.png`).
  - `学院私服_cache_v3/15_mouth.png`: `maxA` `206 -> 255`, darkest luminance `202 -> 148` (exact match to `src_img.png`).
  - `书店_cache_v3/14_mouth.png`: `maxA` `161 -> 255`, darkest luminance `109`.
  - `春游_cache_v3/18_mouth.png`: `maxA` `203 -> 255`, darkest luminance `141`.

Verified:
- 4× zoomed side-by-side visual inspection of `BEFORE` vs `RESTORED` vs `src_img.png` across all 4 outfits confirmed pixel-accurate restoration with zero chin/hair bleed.
- Post-write audit confirmed `maxA == 255` and exact source contrast on all 4 live slices; all other 8 outfits' mouths and all 12 outfits' noses already had `maxA >= 245`.
- `node elaina-rs/scripts/check-doc-links.mjs` and `npm --prefix elaina-rs/Web run check:release-gate`: passed.

Real-run result:
- Runtime mascot renderer loads `*_mouth.png` directly from disk; restarting `Startup/elaina-tauri-debug.exe` (or switching outfits once) immediately displays the restored mouth without rebuilding the Rust binary.

Startup sync result: not required (runtime slice cache + PSD generator update only).
Problems encountered: none.
Remaining risks/follow-up: awaiting live confirmation in `Startup/elaina-tauri-debug.exe`.
Commit: `fix(phase-6.10): restore washed-out closed-mouth alpha slices from source illustrations`

---

## Phase 6.11 Record: Enforce Anatomical Z-Order Across All 12 Outfits To Repair AI PSD Layer-Splitting Artifacts

Scope:
- Systematic audit across all 12 cached outfits (`书店`, `咖啡店`, `学院私服`, `春游`, `晚间`, `泳装`, `海风`, `现代都市立绘`, `私服`, `秋游`, `薰衣草少女`, `露肩`) uncovered widespread Z-order inversions caused by raw AI median-depth sorting:
  - **Eyebrows (`eyebrow-l`, `eyebrow-r`) buried behind `face`** in all 12 outfits, hiding eyebrows and rendering eyebrow animations invisible; in the authored anime illustrations (`src_img.png`), soft-alpha eyebrows sit gently over `front hair`.
  - **Eye stack inverted** in 8 outfits (`春游` eyelashes behind `face`, `海风` eyewhites behind `face`, and `eyelash` behind `irides`/`eyewhite` across `书店`, `咖啡店`, `学院私服`, `春游`, `晚间`, `海风`, `秋游`, `露肩`).
  - **Glasses (`eyewear`) buried behind `face`** in `学院私服`.
  - **Necklaces (`neckwear`) buried behind `neck` and `topwear`** in `晚间`, `私服`, `薰衣草少女`, and `露肩`.
  - **Headwear (`headwear`) buried behind `face`** in `春游`, `泳装`, `薰衣草少女`, and `露肩` (with `露肩` belonging above `front hair` per `src_img.png` pixel error).
  - **`back hair` at `z=0` carrying `blend_mode: "multiply"`** in `私服`.
- Add `enforce_anatomical_layer_order(...)` to `Tool/image/psd/generate_cache.py` enforcing:
  - `neckwear` strictly above `max(neck, topwear)` and below `face` / `front hair`;
  - Face stack strictly after `face` and before `front hair`: `face < nose, mouth < eyewhite < irides < eyelash < eyewear < front hair < eyebrow`;
  - `headwear` strictly above `face` (placed above or below `front hair` using `src_img.png` overlap MSE when available, defaulting below `front hair`);
  - Normalize `back hair` at `z=0` to `"normal"` blend mode;
  - Re-index contiguous integer `z_index` (`0..N-1`).
- Apply the exact same anatomical Z-order repair across all 12 local `*_cache_v3/model_layout.json` caches immediately.

Affected surfaces:
- `Tool/image/psd/generate_cache.py`
- Local gitignored runtime caches `Characters/Elaina/Clothing/*/*_cache_v3/model_layout.json` (all 12 outfits)
- `elaina-rs/Docs/programs/BREATHING_COMPANION_REDESIGN_PLAN.md`

Path/OS compatibility check:
- Pure Python / JSON layer-order pass relative to `psd_path`; no OS-specific paths.

Implementation steps:
1. Add `enforce_anatomical_layer_order(...)` to `Tool/image/psd/generate_cache.py` and invoke it before writing `model_layout.json`.
2. Apply the anatomical Z-order repair to all 12 local `*_cache_v3/model_layout.json` files.
3. Re-run the 12-outfit anatomical Z-order audit (expecting 0 violations across all 12 outfits) and visually inspect the remaining 6 outfits (`咖啡店`, `泳装`, `现代都市立绘`, `秋游`, `薰衣草少女`, `露肩`) against `src_img.png`.
4. Verify with `node elaina-rs/scripts/check-doc-links.mjs` and `npm --prefix elaina-rs/Web run check:release-gate`, update Phase 6.11 Results, and commit cleanly.

Verification:
- Automated 12-outfit anatomical Z-order audit (0 violations)
- Visual side-by-side contact sheets against `src_img.png` covering all 12 outfits
- `node elaina-rs/scripts/check-doc-links.mjs`
- `npm --prefix elaina-rs/Web run check:release-gate`

Real-run plan:
- Runtime mascot renderer loads `model_layout.json` directly from disk; restarting `Startup/elaina-tauri-debug.exe` (or switching outfits) immediately renders the repaired eyebrows, glasses, eyelashes, eyewhites, necklaces, and headwear without rebuilding the Rust binary.

Startup sync plan:
- Not required (runtime layout caches + PSD generator update only).

Rollback/follow-up risks:
- `generate_cache.py --force` reproduces identical corrected layouts directly from the source `.psd` files.

### Phase 6.11 Results

Changed:
- Added `enforce_anatomical_layer_order(...)` (and `_prefer_above_front_hair(...)` overlap error helper) to `Tool/image/psd/generate_cache.py` right after `split_collar_around_neck(...)` and `restore_washed_mouth(...)`, enforcing:
  - `neckwear` strictly above `neck` and `topwear`, below `face`/`front hair`;
  - Face stack strictly after `face` and before `front hair`: `face < nose, mouth < eyewhite < irides < eyelash < eyewear`;
  - Soft-alpha anime `eyebrow` layers placed above `front hair` so bangs never erase facial expressions;
  - `headwear` lifted above `face` (and above `front hair` when `src_img.png` overlap error confirms, e.g. `露肩`);
  - Base `back hair` normalized from `multiply` to `normal`;
  - Contiguous integer `z_index` re-indexing (`0..N-1`).
- Applied the anatomical Z-order repair across all 12 local `Characters/Elaina/Clothing/*/*_cache_v3/model_layout.json` caches (`书店`, `咖啡店`, `学院私服`, `春游`, `晚间`, `泳装`, `海风`, `现代都市立绘`, `私服`, `秋游`, `薰衣草少女`, `露肩`).

Verified:
- Post-fix automated Z-order audit across all 12 outfits reported **0 violations** (down from 77 combined layer-order/blend findings).
- Side-by-side visual composite contact sheets verified all 12 outfits against their original `src_img.png` illustrations — confirming recovered gold glasses in `学院私服`, recovered eyelashes in `春游`, recovered eyewhites in `海风`, recovered necklaces in `晚间`/`私服`/`薰衣草少女`/`露肩`, recovered eyebrows across all 12 outfits, and clean body-layer invariants (`back hair`, `bottomwear`, `legwear`, `footwear`, `handwear`, `objects`).
- `node elaina-rs/scripts/check-doc-links.mjs` and `npm --prefix elaina-rs/Web run check:release-gate`: passed.

Real-run result:
- Runtime mascot renderer loads `model_layout.json` directly from disk; restarting `Startup/elaina-tauri-debug.exe` (or switching outfits) immediately shows all repaired layers without rebuilding the Rust binary.

Startup sync result: not required (runtime layout caches + PSD generator update only).
Problems encountered: none.
Remaining risks/follow-up: awaiting live visual confirmation across outfits in `Startup/elaina-tauri-debug.exe`.
Commit: `fix(phase-6.11): enforce anatomical Z-order across all 12 PSD outfits to fix AI layer inversions`

---

## Phase 6.12 Record: Eliminate Legwear/Footwear Ankle Seam In PSD Caches And Lock Lower-Body Kinematics

Scope:
- Fix the visible horizontal ankle seam between `legwear` and `footwear` (observed on `私服` tights and confirmed across all 12 outfits):
  - **Root cause 1 (AI PSD split edge)**: In the `legwear`/`footwear` overlap band, the AI splitter painted mismatched RGB and a sharp cut rim across the ankles/insteps (`badPx > 12`: `100` on `私服`, `1891` on `学院私服`, `1365` on `薰衣草少女`, etc.).
  - **Root cause 2 (Kinematics mismatch in `MascotCanvas.tsx`)**: `legwear` previously received `bodyAngle` rotation, chest `breathScaleY`, and `bodyY` translation while `footwear` was exempted (`!isFootwear`), visibly shearing the ankle seam on every breath and sway.
- **Fixes**:
  1. In `Web/src/components/MascotCanvas.tsx`, group `legwear` and `footwear` into `isLowerBody`: both rotate identically around `feetPivot` (`motion.bodyAngle`, keeping shoe soles planted at `feetPivotY`) and neither receives chest `breathScaleY` or `bodyY` offset, eliminating relative shear across the ankle joint.
  2. Add `blend_legwear_footwear_seam(...)` to `Tool/image/psd/generate_cache.py`: across unoccluded `legwear`/`footwear` overlap pixels where sibling `src_img.png` is opaque (`A > 200`), harmonize both layers' RGB directly from `src_img.png` so `upper * a + lower * (1 - a) == src_img` with zero seam line.
  3. Apply the seam blend atomically across all 12 local `*_cache_v3` outfits.

Affected surfaces:
- `elaina-rs/Web/src/components/MascotCanvas.tsx`
- `Tool/image/psd/generate_cache.py`
- Local gitignored runtime caches `Characters/Elaina/Clothing/*/*_cache_v3/{*_legwear.png,*_footwear.png}`
- `elaina-rs/Docs/programs/BREATHING_COMPANION_REDESIGN_PLAN.md`

Path/OS compatibility check:
- Pure Canvas/TypeScript and Python `pathlib.Path` updates; no OS-specific paths.

Implementation steps:
1. Lock `legwear` and `footwear` transforms together in `Web/src/components/MascotCanvas.tsx` (`isLowerBody`, excluding chest breath scale and `bodyY` offset from both while keeping both rigidly on `feetPivot`).
2. Add `blend_legwear_footwear_seam(...)` to `Tool/image/psd/generate_cache.py` and apply it atomically to all 12 local outfit caches.
3. Verify with `npm --prefix elaina-rs/Web run build`, `cargo check --workspace --all-targets`, `cargo test -p elaina-tauri`, and `deploy-debug.ps1 -NoRestart -SkipWeb`.
4. Update Phase 6.12 Results and commit cleanly.

Verification:
- Visual side-by-side ankle inspection against `src_img.png` (`私服`, `学院私服`, `薰衣草少女`, `海风`) + post-blend error audit across all 12 outfits
- `npm --prefix elaina-rs/Web run build`
- `cargo check --workspace --all-targets`
- `cargo test -p elaina-tauri`
- `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb`

Real-run plan:
- Build and sync `Startup/elaina-tauri-debug.exe` via `deploy-debug.ps1 -NoRestart -SkipWeb` so the locked lower-body kinematics and seamless ankle slices run together.

Startup sync plan:
- Deploy SHA-256 verified debug executable to `Startup/elaina-tauri-debug.exe`.

Rollback/follow-up risks:
- `generate_cache.py --force` reproduces all blended slices cleanly from `.psd` and sibling `src_img.png`.

### Phase 6.12 Results

Changed:
- Locked `legwear` and `footwear` transforms together in `elaina-rs/Web/src/components/MascotCanvas.tsx` (`isLegwear`, `isLowerBody = isFootwear || isLegwear`): both now rotate identically around `feetPivot` (`motion.bodyAngle`) and neither receives chest `breathScaleY` or `bodyY` translation, preventing relative shear across the ankle seam during breathing and body sway.
- Added `blend_legwear_footwear_seam(...)` to `Tool/image/psd/generate_cache.py` (invoked after `enforce_anatomical_layer_order(...)`), harmonizing unoccluded `legwear`/`footwear` overlap pixels directly from sibling `src_img.png` where `src.A > 200` so the composite matches the source illustration seamlessly.
- Atomically blended all 12 local runtime caches (`书店` 1706px, `咖啡店` 1902px, `学院私服` 5151px, `春游` 1167px, `晚间` 795px, `泳装` 1171px, `海风` 769px, `现代都市立绘` 1984px, `私服` 2146px, `秋游` 5466px, `薰衣草少女` 2743px, `露肩` 1874px).

Verified:
- Pre-apply visual ankle comparison against `src_img.png` (`私服`, `学院私服`, `薰衣草少女`, `海风`) confirmed seamless tights and restored shoe/sandal detail with zero hard ankle cut line.
- `npm --prefix elaina-rs/Web run build`: passed (`tsc`, all 14 frontend/protocol/window-shell/render-sync/speech-lifecycle/mouth-signal/release-gate/docs/linux-compat/core-boundaries/settings-boundary/model-catalog/media-routing/lumos gates with 0 known boundary debt, and `vite build` in 3.07s).
- `cargo check --workspace --all-targets`: passed with 0 errors.
- `cargo test -p elaina-tauri`: passed (23/23: 21 lib + 2 bin).

Real-run result:
- Debug binary built (`54.8 MB`), linked, and verified on Windows. Live animated ankle continuity across outfits awaits user observation after restarting `Startup/elaina-tauri-debug.exe`.

Startup sync result:
- `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb` succeeded and deployed SHA-256 verified `Startup/elaina-tauri-debug.exe` (`1E09CE845A1CA7A6E34748E85014AD53BA55413164E41B17530C205A626D6DAD`).

Problems encountered: none.
Remaining risks/follow-up: awaiting live visual confirmation after restarting `Startup/elaina-tauri-debug.exe`.
Commit: `fix(phase-6.12): lock legwear/footwear ankle kinematics and blend PSD ankle seams`

---

## Phase 6.13 Record: Hybrid Expressive Mouth Animation (Scheme C) With Spectral Lip-Sync And Sprite Variant Extension

Scope:
- Upgrade mascot mouth rendering from static closed-line vertical stretching (`authoredMouthBounds` 1.42x on a `12x5 px` slice) into **Scheme C (Hybrid Expressive Mouth Animation)**:
  1. **Spectral Vowel Lip-Sync (`Web/src/Service/mouthSignal.ts`, `audio.ts`, `useCompanionAudio.ts`)**:
     - Extend `MouthSignal` backward-compatibly with `readShape?: () => MouthShapeFrame` (`open`, `form` in `-1..+1`, and `vowel: "closed" | "a" | "i" | "u" | "e" | "o"`).
     - Compute low/mid/high spectral band balance from Web Audio `AnalyserNode.getByteFrequencyData` (gracefully guarded for test stubs) alongside time-domain RMS so spoken audio drives distinct wide (`i/e`), open (`a`), and rounded (`o/u`) mouth shapes.
  2. **Expressive Mouth Kinematics & Silent Text-Pace Fallback (`MotionController.ts`, `CompanionStage.tsx`, `MascotCanvas.tsx`)**:
     - Blend mood-aware corner curvature (`mouthSmile`: lifted for `Happy/Gentle/Proud/Smug/Teasing`, downturned for `Angry/Annoyed/Sad/Sulking/Depressed`, rounded bias for `Surprised/Curious`) and subtle idle breath parting (`gentle_sigh_settle`).
     - When TTS audio is active (`mouthSignal.read() > 0.02`), real audio drives lip-sync with 100% priority; when audio is unavailable/muted and Elaina streams or outputs a new text bubble, synthesize a natural, punctuation-aware syllable rhythm from the updated text so her mouth moves naturally in text-only sessions too.
  3. **Hybrid Anime Vector Mouth + Optional PNG Sprite Override (`MascotDrawing.ts`, `MascotCanvas.tsx`)**:
     - When closed (`open < 0.045`), preserve the authored PSD `mouth` slice at 100% fidelity.
     - Support optional `mouth_variants` (`closed/a/i/u/e/o/smile/pout`) in `model_layout.json` / `MascotLayout`: if an outfit provides authored mouth PNG sprites, crossfade directly to them.
     - Otherwise, smoothly crossfade from the authored closed mouth into a high-DPI anime Canvas mouth calibrated to Elaina's facial proportions (delicate upper lip line, muted plum-rose cavity gradient, subtle upper teeth edge on open/wide vowels, soft pink tongue highlight, and whisper-light lower lip shadow).

Affected surfaces:
- `elaina-rs/crates/core/src/renderer/load_layout.rs`
- `elaina-rs/Web/src/Service/mouthSignal.ts`
- `elaina-rs/Web/src/Service/audio.ts`
- `elaina-rs/Web/src/Service/useCompanionAudio.ts`
- `elaina-rs/Web/src/components/MascotCanvas/MotionController.ts`
- `elaina-rs/Web/src/components/MascotCanvas/MascotDrawing.ts`
- `elaina-rs/Web/src/components/MascotCanvas.tsx`
- `elaina-rs/Web/src/UI/CompanionStage.tsx`
- `elaina-rs/Web/scripts/check-mouth-signal.mjs`
- `elaina-rs/Docs/programs/BREATHING_COMPANION_REDESIGN_PLAN.md`

Path/OS compatibility check:
- Pure TypeScript / Web Audio / Canvas 2D updates; optional `mouth_variants` filenames resolve through the same `cache_dir` path helper as existing PSD layers.

Implementation steps:
1. Extend `mouthSignal.ts`, `audio.ts`, `useCompanionAudio.ts`, and `check-mouth-signal.mjs` with spectral `form` / `vowel` lip-sync while keeping all existing `read()`/`publish(v)`/`reset()` contracts intact.
2. Add mood/vowel/text-pace mouth kinematics in `MotionController.ts` and wire `speechText` from `CompanionStage.tsx` to `MascotCanvas.tsx`.
3. Add `MouthVariantMap`, `resolveMouthVariantKey`, and `drawAnimeMouth` in `MascotDrawing.ts`, and integrate hybrid sprite-override / vector-mouth crossfading in `MascotCanvas.tsx`.
4. Verify with `npm --prefix elaina-rs/Web run build`, `cargo check --workspace --all-targets`, `cargo test -p elaina-tauri`, and `deploy-debug.ps1 -NoRestart -SkipWeb`.
5. Update Phase 6.13 Results and commit cleanly.

Verification:
- `npm --prefix elaina-rs/Web run build` (including extended `check:mouth-signal` and `check:speech-lifecycle` gates)
- `cargo check --workspace --all-targets`
- `cargo test -p elaina-tauri`
- `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb`

Real-run plan:
- Build and sync `Startup/elaina-tauri-debug.exe` via `deploy-debug.ps1 -NoRestart -SkipWeb` so the hybrid mouth animations run live across all 12 outfits.

Startup sync plan:
- Deploy SHA-256 verified debug executable to `Startup/elaina-tauri-debug.exe`.

Rollback/follow-up risks:
- Vector mouth proportions and color tones are parameterized in `drawAnimeMouth` and can be fine-tuned easily, or overridden per outfit at any time via `mouth_variants` in `model_layout.json`.

### Phase 6.13 Results

Changed:
- **Spectral vowel lip-sync signal** (`Web/src/Service/mouthSignal.ts`, `Web/src/Service/audio.ts`, `Web/src/Service/useCompanionAudio.ts`, `Web/scripts/check-mouth-signal.mjs`): extended `MouthSignal` backward-compatibly with `readShape()` (`open`, `form` in `-1..+1`, and `vowel: "closed" | "a" | "i" | "u" | "e" | "o"`) driven by Web Audio `AnalyserNode.getByteFrequencyData` low/mid/high band balance alongside RMS volume (with safe guard for unit-test stubs).
- **Expressive mouth kinematics & silent text-pace fallback** (`Web/src/components/MascotCanvas/MotionController.ts`, `Web/src/UI/CompanionStage.tsx`): added mood-driven corner curvature (`mouthSmile`), vowel bias (`mouthForm`), subtle sigh/startle parting (`gentle_sigh_settle`, `Surprised`, `Tap`), and punctuation-aware syllable rhythm when no TTS audio is playing (`!hasActiveAudio`) while giving live audio 100% priority whenever active.
- **Hybrid anime vector mouth + sprite variant override** (`crates/core/src/renderer/load_layout.rs`, `Web/src/components/MascotCanvas/MascotDrawing.ts`, `Web/src/components/MascotCanvas.tsx`):
  - Closed state (`open < 0.045`) renders the authored PSD `mouth` slice at 100% fidelity.
  - Open state smoothly crossfades into optional `mouth_variants` PNG sprites (either explicitly listed in `model_layout.json` or auto-discovered from `mouth_{closed,a,i,u,e,o,smile,pout}.png` in the outfit's `*_cache_v3` folder by `load_layout.rs`).
  - When no PNG sprite override exists, renders `drawAnimeMouth` (cel-shaded plum-rose cavity gradient, subtle upper teeth rim on open/wide vowels, soft pink tongue highlight, warm mauve-brown upper lip contour, and light lower lip shadow calibrated to `faceHeight`).

Verified:
- `npm --prefix elaina-rs/Web run build`: passed (`tsc`, all 14 frontend/protocol/window-shell/render-sync/speech-lifecycle/extended `check:mouth-signal`/release-gate/docs/linux-compat/core-boundaries/settings-boundary/model-catalog/media-routing/lumos gates with 0 known boundary debt, and `vite build` in 2.61s).
- `cargo check --workspace --all-targets`: passed with 0 errors.
- `cargo test -p elaina-tauri`: passed (23/23: 21 lib + 2 bin).

Real-run result:
- Debug binary built (`54.8 MB`), linked, and verified on Windows. Live visual feel of mouth open/vowel proportions, color harmony, and speaking cadence awaits user observation after restarting `Startup/elaina-tauri-debug.exe`.

Startup sync result:
- `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb` succeeded and deployed SHA-256 verified `Startup/elaina-tauri-debug.exe` (`9B2CD5BDAF8E85C70B8D6D9AC60C2AB944ABC093B5D1FE7C672C9B51FED24254`).

Problems encountered: none.
Remaining risks/follow-up: if the vector mouth opening height, lip stroke weight, or interior rose saturation feels slightly too strong or subtle on desktop scale, all proportions and colors are centralized in `drawAnimeMouth` (`MascotDrawing.ts`) for rapid tuning, or can be overridden per outfit by dropping `mouth_{a,i,u,e,o,smile,pout}.png` into `*_cache_v3/`.
Commit: `feat(phase-6.13): add hybrid anime mouth animation with spectral vowel lip-sync and sprite variant override`

---

## Phase 6.14 Record: Recalibrate Anime Mouth Palette, Scale, Eye-Roll Alignment, And Kuchi-Paku Cadence

Scope:
- Fix the uncanny / sticker-like vector mouth seen in live feedback (`media_1796269709485_0b4c5a1b.jpg`):
  - **Root causes**:
    1. Previous vector mouth was ~1.8–2× oversized relative to Elaina's authored `12×5 px` closed mouth (`faceHeight = 137px`) and used heavy high-contrast dark plum outlines (`#5b3b44` / `#753c49`, Lum ~68) plus a stark white teeth bar (`#fff9f7`) over `#FDECE6` porcelain skin whose authored lip lineart is soft warm taupe-rose (`#B7A39E`, Lum ~168).
    2. Horizontal mouth geometry ignored each outfit's authored head-tilt roll (e.g. `私服` tilts ~`-8°`).
    3. Idle sigh / tap / surprised states opened the mouth while not speaking, and text-pace fallback lingered wide open (`0.54..0.74`) instead of crisp anime *kuchi-paku* syllables.
- **Fixes**:
  1. Recalibrate `drawAnimeMouth` in `MascotDrawing.ts` to match Elaina's exact pastel watercolor palette (`#C87E82 -> #E5A2A5 -> #F3C2C3` soft coral-rose interior, soft tongue glow, thin warm taupe-rose upper lip arc `rgba(162, 118, 118, 0.80)`, whisper-soft lower lip edge, zero stark white teeth bar, and dainty anime proportions `baseWidth = faceUnit * 0.072`, `ry` up to `0.031 * faceUnit`).
  2. Automatically derive each outfit's authored `faceRestRoll` from left/right eye centers (`irides`/`eyelash`) in `MascotCanvas.tsx` (clamped to `±0.26 rad`) and rotate `drawAnimeMouth` around the mouth anchor so tilted poses stay naturally aligned with the eyes and chin.
  3. Restrict mouth opening strictly to active speech (real TTS audio or silent text-pace *kuchi-paku* cadence), removing involuntary idle/tap/mood mouth opening and tightening syllable envelopes (`Math.pow(sin(π*p), 1.35)`, `open: 0.24..0.58`) for natural Japanese anime *kuchi-paku* pacing.

Affected surfaces:
- `elaina-rs/Web/src/components/MascotCanvas/MascotDrawing.ts`
- `elaina-rs/Web/src/components/MascotCanvas/MotionController.ts`
- `elaina-rs/Web/src/components/MascotCanvas.tsx`
- `elaina-rs/Docs/programs/BREATHING_COMPANION_REDESIGN_PLAN.md`

Path/OS compatibility check:
- Pure Canvas 2D / TypeScript changes; no OS-specific paths.

Implementation steps:
1. Update `drawAnimeMouth` in `MascotDrawing.ts` with the face-sampled pastel palette, dainty anime scale, zero white teeth bar, and optional `roll` angle support.
2. Compute `faceRestRoll` from eye centers in `MascotCanvas.tsx` and pass it to `drawAnimeMouth`.
3. Refine `MotionController.ts` to remove involuntary idle/tap/mood mouth openings and tighten *kuchi-paku* speaking cadence.
4. Verify with `npm --prefix elaina-rs/Web run build`, `cargo check --workspace --all-targets`, `cargo test -p elaina-tauri`, and `deploy-debug.ps1 -NoRestart -SkipWeb`.
5. Update Phase 6.14 Results and commit cleanly.

Verification:
- 5-frame 2× zoomed visual preview rendered directly onto `私服` face (`Closed`, `Soft 0.28`, `Speak a 0.55`, `Round o 0.55`, `Wide e 0.45`)
- `npm --prefix elaina-rs/Web run build`
- `cargo check --workspace --all-targets`
- `cargo test -p elaina-tauri`
- `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb`

Real-run plan:
- Build and sync `Startup/elaina-tauri-debug.exe` via `deploy-debug.ps1 -NoRestart -SkipWeb` for user live confirmation.

Startup sync plan:
- Deploy SHA-256 verified debug executable to `Startup/elaina-tauri-debug.exe`.

Rollback/follow-up risks:
- All palette and scale parameters remain centralized in `drawAnimeMouth` (`MascotDrawing.ts`) and per-outfit PNG sprite overrides remain active via `mouth_variants`.

### Phase 6.14 Results

Changed:
- **Face-sampled pastel anime palette & dainty scale** (`Web/src/components/MascotCanvas/MascotDrawing.ts`): sampled `私服` porcelain skin (`#FDECE6`) and authored lip line (`#B7A39E`), removed the dark plum cavity and stark white teeth bar, halved the vector mouth footprint (`baseWidth = faceUnit * 0.072`, `ry` up to `0.031 * faceUnit`), and switched to a luminous coral-rose gradient (`rgba(198,126,130)` -> `rgba(241,184,186)`) with a thin warm taupe-rose upper lip line (`rgba(162,118,118,0.82)`) and whisper-soft lower lip edge.
- **Automatic head-roll alignment** (`Web/src/components/MascotCanvas.tsx`): derived `faceRestRoll` from left/right eye centers (`irides`/`eyelash`, clamped to `±0.26 rad`) and passed `roll` into `drawAnimeMouth` so tilted illustrations align naturally with Elaina's eyes and chin.
- **Strict speech-only kuchi-paku cadence** (`Web/src/components/MascotCanvas/MotionController.ts`): removed involuntary mouth opening during idle sighs, taps, and mood holds; tightened silent text-pace syllable envelopes (`Math.pow(sin(π*p), 1.35)`, `open: 0.28..0.56`) and softened audio peak mapping (`<= 0.85`).

Verified:
- 5-frame 2× zoomed visual preview composited directly onto `私服` face (`Closed`, `Soft 0.28`, `Speak a 0.55`, `Round o 0.55`, `Wide e 0.45`) confirmed delicate anime proportions and color harmony matching the original illustration.
- `npm --prefix elaina-rs/Web run build`: passed (`tsc`, all 14 frontend/protocol/window-shell/render-sync/speech-lifecycle/mouth-signal/release-gate/docs/linux-compat/core-boundaries/settings-boundary/model-catalog/media-routing/lumos gates with 0 known boundary debt, and `vite build`).
- `cargo check --workspace --all-targets`: passed with 0 errors.
- `cargo test -p elaina-tauri`: passed (23/23).

Real-run result:
- Debug binary built (`54.8 MB`), linked, and verified on Windows. Live speaking appearance awaits user confirmation after restarting `Startup/elaina-tauri-debug.exe`.

Startup sync result:
- `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb` succeeded and deployed SHA-256 verified `Startup/elaina-tauri-debug.exe` (`F10D7D40E318FA22D242CCF6F1B5D827588C80C3AEDF63607A9359BE929A66B6`).

Problems encountered: none.
Remaining risks/follow-up: awaiting live visual confirmation after restarting `Startup/elaina-tauri-debug.exe`.
Commit: `fix(phase-6.14): recalibrate anime mouth palette, dainty scale, eye-roll alignment, and kuchi-paku cadence`

---

## Phase 6.15 Record: Redesign Elaina's Chronicle Handbook (Light Ash-Silver Grimoire), Remove Intrusive Desktop Card, And Add 4-Tier Open-Source Fantasy Typography

Scope:
- **Eliminate desktop clutter**: Remove the shoulder-pinned `OfflineJourneyCard` floating reminder from `App.tsx` so offline journey summaries no longer intrude over the user's desktop; surface unread status strictly via a subtle Ruri-iro indicator dot on the top `✦ 手记` button in `HeaderBadges.tsx`.
- **4-Tier Open-Source (SIL OFL 1.1) Chuunibyou / Grimoire Typography (`Data/Fonts/`, `App.tsx`, `index.css`)**:
  - Add three official SIL OFL 1.1 open-source fonts alongside `LXGWWenKai-Regular.ttf` in `Data/Fonts/` and load all four at runtime via `FontFace` with zero executable bloat:
    - `CinzelDecorative-Bold.ttf` (`--font-grimoire`): engraved classical fantasy lettering for Latin grimoire eyebrows, Roman chapter numerals (`I · II · III · IV`), and bond numerals.
    - `ZCOOLXiaoWei-Regular.ttf` (`--font-serif`): refined light-novel/grimoire Chinese display typeface for panel titles, chapter headings, and speech headers.
    - `MaShanZheng-Regular.ttf` (`--font-calligraphy`): expressive brush calligraphy for chuunibyou witch epigraphs, monologue pull-quotes, and wax-seal stamps.
    - `LXGWWenKai-Regular.ttf` (`--font-sans`): clean readable body prose.
- **Redesign `LumosHandbook` into a 100% Opaque Light Ash-Silver + Ruri-iro Living Chronicle (`lumosHandbook.ts`, `LumosHandbook.tsx`, `LumosHandbook.css`)**:
  - Replace the 6-tab dark developer CRUD admin layout with 4 auto-populated, Elaina-centered chapters:
    1. **`I · 此刻` (`now`)**: Live bond/mood/activity/energy/desire hero banner + real-time **Inner Monologue stream (`internal_monologue`)** + **Self-Reflection (`life_narrative.reflection_summary`)**.
    2. **`II · 记忆` (`memory`)**: Directly surfaces real Memora facts & shared experiences (`sources`) alongside curated/pinned memories with category filters (`全部 / 关于你 / 共同经历 / 约定 / 已星标`), one-click star curation, quick-add note, and `"聊聊这件事"` prompt handoff.
    3. **`III · 见闻` (`journey`)**: Unified chronicle combining Elaina's **Diaries (`life_narrative.diaries`)**, **Growth Markers (`life_narrative.growth_markers`)**, and **Offline Journeys (`document.journeys`)**, with one-click `"全部标为已读"` and `"和伊蕾娜聊聊这一篇"`.
    4. **`IV · 藏品` (`collection`)**: Visual **Illustration Gallery (`document.drawings`)** + compact **Satchel & World Notes (`item` / `setting` / `place`)** with inline creation, lock/edit, and illustration generation.
  - 100% opaque light Ashen-Silver paper (`#F2F5FA` / `#E6ECF5`) + Ruri-iro (`#3B6CC4` / `#2854A3`) + crisp dark slate ink (`#172033`), matching Surface A speech bubbles with zero desktop bleed-through.

Affected surfaces:
- `Data/Fonts/{CinzelDecorative-Bold.ttf,ZCOOLXiaoWei-Regular.ttf,MaShanZheng-Regular.ttf}`
- `elaina-rs/Web/src/App.tsx`
- `elaina-rs/Web/src/index.css`
- `elaina-rs/Web/src/Service/lumosHandbook.ts`
- `elaina-rs/Web/src/Service/useCompanionStageBinding.ts`
- `elaina-rs/Web/src/UI/HeaderBadges.tsx`
- `elaina-rs/Web/src/UI/HeaderBadges.css`
- `elaina-rs/Web/src/UI/CompanionStage.tsx`
- `elaina-rs/Web/src/UI/SpeechBubble.tsx`
- `elaina-rs/Web/src/UI/LumosHandbook.tsx`
- `elaina-rs/Web/src/UI/LumosHandbook.css`
- `elaina-rs/Docs/programs/BREATHING_COMPANION_REDESIGN_PLAN.md`

Path/OS compatibility check:
- All 4 runtime fonts resolve dynamically from `commandBus.getFontPath()`'s directory using forward/backslash-safe regex and `convertFileSrc`; all backend data uses existing `settings_read` scopes (`lumos_handbook`, `internal_monologue`, `life_narrative`).

Implementation steps:
1. Load all 4 SIL OFL fonts in `App.tsx` and define `--font-grimoire`, `--font-serif`, `--font-calligraphy`, and `--font-sans` in `index.css` (and apply subtle display styling to `SpeechBubble.tsx` and `HeaderBadges.css`).
2. Remove desktop `OfflineJourneyCard` render in `App.tsx`, pass `unreadJourneyCount` + `onAskAboutJournal` into `CompanionStage` -> `HeaderBadges` & `LumosHandbook`.
3. Add `readInternalMonologue` and `readLifeNarrative` helpers to `Service/lumosHandbook.ts`.
4. Rebuild `LumosHandbook.tsx` and `LumosHandbook.css` into the 100% opaque Light Ash-Silver + Ruri-iro 4-chapter Grimoire Chronicle.
5. Verify with `npm --prefix elaina-rs/Web run build`, `cargo check --workspace --all-targets`, `cargo test -p elaina-tauri`, and `deploy-debug.ps1 -NoRestart -SkipWeb`.
6. Update Phase 6.15 Results and commit cleanly.

Verification:
- `npm --prefix elaina-rs/Web run build`
- `cargo check --workspace --all-targets`
- `cargo test -p elaina-tauri`
- `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb`

Real-run plan:
- Build and sync `Startup/elaina-tauri-debug.exe` via `deploy-debug.ps1 -NoRestart -SkipWeb` for user live confirmation of the redesigned Grimoire panel and new fantasy typography.

Startup sync plan:
- Deploy SHA-256 verified debug executable to `Startup/elaina-tauri-debug.exe`.

Rollback/follow-up risks:
- `OfflineJourneyCard.tsx` and `offlineJourney.ts` remain in source (preserving `check:lumos` startup selection test and allowing future opt-in re-enabling if desired); all existing `handbook_*` storage schemas remain 100% compatible.

### Phase 6.15 Results

Changed:
- **Removed intrusive desktop card**: Removed the shoulder-pinned `OfflineJourneyCard` render from `Web/src/App.tsx`; replaced it with a subtle Ruri-iro unread dot on the top-bar `✦ 手记` button (`HeaderBadges.tsx`, `HeaderBadges.css`, `CompanionStage.tsx`).
- **Added 4-tier open-source (SIL OFL 1.1) Grimoire typography**:
  - Added `Data/Fonts/CinzelDecorative-Bold.ttf` (`62 KB`), `Data/Fonts/ZCOOLXiaoWei-Regular.ttf` (`6.3 MB`), and `Data/Fonts/MaShanZheng-Regular.ttf` (`5.9 MB`) alongside `LXGWWenKai-Regular.ttf`.
  - Loaded all 4 fonts in parallel at runtime in `Web/src/App.tsx` via `FontFace` (zero executable bloat, binary size stayed `54.8 MB`) and wired `--font-display`, `--font-grimoire`, `--font-calligraphy`, and `--font-sans` in `Web/src/index.css`, `SpeechBubble.tsx`, `HeaderBadges.css`, and `LumosHandbook.css`.
- **Rebuilt `LumosHandbook` as a 100% opaque Light Ash-Silver + Ruri-iro 4-Chapter Elaina Chronicle** (`Web/src/Service/lumosHandbook.ts`, `Web/src/UI/LumosHandbook.tsx`, `Web/src/UI/LumosHandbook.css`):
  - **`I · 此刻`**: Live bond tier/mood/activity/energy banner + `internal_monologue` real-time inner thoughts stream + `life_narrative.reflection_summary` calligraphy quote.
  - **`II · 记忆`**: Directly auto-surfaces live Memora user facts & shared experiences (`sources`) alongside curated starred memories with category chips (`全部 / 关于你 / 共同经历 / 重要约定 / 已星标`), one-click `✦ 星标收藏`, quick-add note, and `聊聊 →`.
  - **`III · 见闻`**: Unified chronological book merging Elaina's diaries (`life_narrative.diaries`), growth markers (`life_narrative.growth_markers`), and offline journey pages (`document.journeys`), with one-click `全部标为已读` and `和伊蕾娜聊聊这一篇`.
  - **`IV · 藏品`**: Visual illustration gallery (`document.drawings`) + compact satchel/world notes (`item` / `setting` / `place`) with inline creation and per-entry illustration generation.

Verified:
- `npm --prefix elaina-rs/Web run build`: passed (`tsc`, all 14 frontend/protocol/window-shell/render-sync/speech-lifecycle/mouth-signal/release-gate/docs/linux-compat/core-boundaries/settings-boundary/model-catalog/media-routing/lumos gates with 0 known boundary debt, and `vite build`).
- `cargo check --workspace --all-targets`: passed with 0 errors.
- `cargo test -p elaina-tauri`: passed (23/23).

Real-run result:
- Debug binary built (`54.8 MB`), linked, and verified on Windows. Live visual feel of the 4-tier fantasy fonts and Light Ash-Silver Grimoire Chronicle awaits user confirmation after restarting `Startup/elaina-tauri-debug.exe`.

Startup sync result:
- `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb` succeeded and deployed SHA-256 verified `Startup/elaina-tauri-debug.exe` (`C01479B845323394986DF0A3F933C35CE39E8C26534917D8F376DCA0D59F93FA`).

Problems encountered: none.
Remaining risks/follow-up: awaiting live visual confirmation in `Startup/elaina-tauri-debug.exe`; if any chapter layout, font sizing, or calligraphy weight needs adjustment, CSS tokens are centralized in `index.css` and `LumosHandbook.css`.
Commit: `feat(phase-6.15): redesign Elaina Grimoire Handbook, remove desktop journey card, and add 4-tier SIL OFL fantasy fonts`

---

## Phase 6.16 Record: Automatic Chronicle & Satchel Item Maintenance + Centered Spacious Open-Book Grimoire Spread

Scope:
- Address direct user feedback on the handbook UX & maintenance model:
  1. **Automatic maintenance (including satchel items, places, promises & world notes)**:
     - Extend the background post-turn memory consolidation pipeline (`interface/memory_types.rs`, `service/memory/consolidator.rs`, `service/memory/consolidation_worker.rs`, `service/memory/mod.rs`, `infra/loader/bootstrap.rs`) to extract optional `handbook_updates` (`item` with `quantity_delta`, `place`, `promise`, `setting`) in the same background LLM pass at zero extra API cost.
     - Add `Handbook::apply_auto_updates(...)` and `Handbook::ensure_elaina_canon_belongings()` in `domain/handbook.rs` (wired in `runtime/settings/handbook.rs` and `consolidation_worker.rs`) so Elaina starts with her authentic canonical belongings (`魔女胸针`, `《妮可的冒险谭》`, `旅途魔杖与飞天扫帚`, `旅人钱袋与记事羽毛笔`) and automatically adds, updates, or depletes items, places, promises, and notes as conversations unfold (respecting any `locked` entries and emitting `handbook_auto_updated`).
  2. **Centered Spacious Open-Book Grimoire Layout (`Web/src/UI/LumosHandbook.tsx`, `Web/src/UI/LumosHandbook.css`)**:
     - Replace the cramped `540px` corner sidebar with a **centered, spacious open-book spread** (`860×640` default) over a soft dismissible veil, featuring a dedicated left Grimoire spine (`188px`) with bond crest + 4 chapters (`I · 此刻`, `II · 记忆`, `III · 行囊与画册`, `IV · 日记与见闻`) and an airy, single-scroll right reading page.
     - Remove manual CRUD forms and admin buttons (`＋ 记一笔`, `＋ 新增藏品`, `修订`, `锁定`, `收起`, `已收起`) from the primary reading view; replace them with clean editorial cards, 2-column satchel/memory grids, subtle `✦ 对话后自动记录` status indicator, and natural reader actions (`聊聊` / `绘制插图` / `全部标为已读`).

Affected surfaces:
- `elaina-rs/crates/core/src/interface/memory_types.rs`
- `elaina-rs/crates/core/src/domain/handbook.rs`
- `elaina-rs/crates/core/src/service/memory/consolidator.rs`
- `elaina-rs/crates/core/src/service/memory/consolidation_worker.rs`
- `elaina-rs/crates/core/src/service/memory/mod.rs`
- `elaina-rs/crates/core/src/infra/database/postgres_memory/consolidation.rs`
- `elaina-rs/crates/core/src/infra/loader/bootstrap.rs`
- `elaina-rs/crates/core/src/runtime/settings/handbook.rs`
- `elaina-rs/Web/src/UI/LumosHandbook.tsx`
- `elaina-rs/Web/src/UI/LumosHandbook.css`
- `elaina-rs/Docs/programs/BREATHING_COMPANION_REDESIGN_PLAN.md`

Path/OS compatibility check:
- Uses existing `HandbookStore`, `EventBus`, and `MemoryService` abstractions; no OS-specific paths.

Implementation steps:
1. Add `HandbookAutoUpdate` to `interface/memory_types.rs` and `apply_auto_updates` / `ensure_elaina_canon_belongings` (plus unit tests) to `domain/handbook.rs`.
2. Extend `consolidator.rs` prompt/parser and wire `HandbookStore` + `EventBus` into `MemoryService` / `consolidation_worker.rs` / `bootstrap.rs` and `runtime/settings/handbook.rs`.
3. Redesign `LumosHandbook.tsx` and `LumosHandbook.css` into a centered, wide, zero-manual-clutter open-book Grimoire spread.
4. Verify with `npm --prefix elaina-rs/Web run build`, `cargo check --workspace --all-targets`, Rust unit & integration tests (`domain::handbook`, `service::memory::consolidator`, `elaina-tauri`), and `deploy-debug.ps1 -NoRestart -SkipWeb`.
5. Update Phase 6.16 Results and commit cleanly.

Verification:
- `npm --prefix elaina-rs/Web run build`
- `cargo check --workspace --all-targets`
- `cargo test -p elaina-core --lib domain::handbook`
- `cargo test -p elaina-core --lib service::memory::consolidator`
- `cargo test -p elaina-tauri`
- `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb`

Real-run plan:
- Build and sync `Startup/elaina-tauri-debug.exe` via `deploy-debug.ps1 -NoRestart -SkipWeb` for user live confirmation of the centered open-book layout, automatic satchel items, and zero manual maintenance UX.

Startup sync plan:
- Deploy SHA-256 verified debug executable to `Startup/elaina-tauri-debug.exe`.

Rollback/follow-up risks:
- All existing `save_handbook_entry` / `flag_handbook_entry` / `illustrate_handbook` backend protocols remain 100% intact for backward compatibility and tests; `ensure_elaina_canon_belongings` runs idempotently only when Elaina has zero items and no prior canon seed.

### Phase 6.16 Results

Changed:
- **Automatic chronicle & satchel item maintenance in Rust core**:
  - Added `HandbookAutoUpdate` to `crates/core/src/interface/memory_types.rs` (`MemoryDelta.handbook_updates`).
  - Extended `CONSOLIDATION_SYSTEM_PROMPT` and `parse_consolidation_data` in `crates/core/src/service/memory/consolidator.rs` to extract up to 3 durable `handbook_updates` (`item` with `quantity_delta`, `place`, `promise`, `setting`) in the existing post-turn background LLM consolidation pass at zero extra API cost.
  - Added `Handbook::ensure_elaina_canon_belongings()` (idempotently seeding Elaina's 4 canonical satchel belongings: `星徽魔女胸针`, `《妮可的冒险谭》`, `飞天扫帚与魔杖`, `旅人钱袋与羽毛笔` when empty) and `Handbook::apply_auto_updates(...)` (deduplicating by title, updating/depleting item quantities, and never overwriting `locked` entries) in `crates/core/src/domain/handbook.rs`.
  - Wired `HandbookStore` + `EventBus` into `MemoryService` (`crates/core/src/service/memory/{mod.rs,consolidation_worker.rs}`, `crates/core/src/infra/loader/bootstrap.rs`, `crates/core/src/runtime/settings/handbook.rs`) so post-turn item/place/promise updates persist atomically and emit `handbook_auto_updated`.
- **Centered spacious open-book Grimoire UI (`Web/src/UI/LumosHandbook.tsx`, `Web/src/UI/LumosHandbook.css`)**:
  - Replaced the narrow `540px` corner drawer with a **centered `880×640` open-book 2-column spread** over a soft click-to-dismiss veil (`100%` opaque Light Ash-Silver paper + Ruri-iro).
  - Moved the bond crest, 4 chapters (`I · 此刻状态`, `II · 行囊与画册`, `III · 铭记的记忆`, `IV · 日记与见闻`), live counts, and `✦ 对话后自动记录` badge onto a dedicated `204px` left spine, leaving a single-scroll spacious right reading page with 2-column satchel/memory/monologue card grids and zero manual CRUD forms.

Verified:
- `npm --prefix elaina-rs/Web run build`: passed (`tsc`, all 14 frontend/protocol/window-shell/render-sync/speech-lifecycle/mouth-signal/release-gate/docs/linux-compat/core-boundaries with 0 known debt/settings-boundary/model-catalog/media-routing/lumos gates, and `vite build`).
- `cargo check --workspace --all-targets`: passed with 0 errors.
- `cargo test -p elaina-core --lib domain::handbook`: passed (7/7, including canon seed, item quantity increment/depletion, and locked-entry protection).
- `cargo test -p elaina-core --lib parse_consolidation_data_extracts_safe_handbook_updates`: passed (1/1).
- `cargo test -p elaina-tauri`: passed (23/23: 21 lib + 2 bin).

Real-run result:
- Debug binary built (`54.8 MB`), linked, and verified on Windows. Live visual feel of the centered open-book spread and post-conversation automatic item/promise updates awaits user observation after restarting `Startup/elaina-tauri-debug.exe`.

Startup sync result:
- `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb` succeeded and deployed SHA-256 verified `Startup/elaina-tauri-debug.exe` (`499EB56D5A9827A6C7D468DD78F1293D619E392DD53D9251377F21F9FCECAA64`).

Problems encountered:
- Initial compile caught `EventBus` passed by value (already internally `Arc`) and `EventBus::emit_object` signature + `MemoryDelta` test literal in `postgres_memory/consolidation.rs`; all fixed cleanly.
Remaining risks/follow-up: PostgreSQL-backed `consolidator` integration tests require `ELAINA_DATABASE_URL` in env and were not run against live Postgres in this pass; pure in-memory parsing and `domain::handbook` state-machine tests passed.
Commit: `feat(phase-6.16): auto-maintain chronicle items/places/promises post-turn and redesign centered open-book Grimoire UI`

---

## Phase 6.17 Record: Hydrate Full Diary Prose (HTML/Markdown), Hide Raw Memory Keys, Enforce Chinese Memory Extraction, And Fix Spine Wrapping

Scope:
- Fix three live issues reported from user screenshots (`media_1796294269851_b52431c4.jpg`, `media_1796294275465_98cb8cc6.jpg`):
  1. **Diary body appeared empty (`（这一页只留下一缕淡淡的墨香。）`)**: `life_narrative` in `crates/core/src/runtime/settings/life.rs` listed diary artifacts via `build_world_artifact_context` (which only returns metadata `{path, title, modified}` without file contents). Hydrate each diary's actual file via `read_world_artifact(path)`, cleanly extract readable multi-paragraph prose from `<article class="diary-body">` / `<body>` HTML or Markdown (with unit test), and extract `elaina-artifact-created-at` date metadata.
  2. **Raw English database keys (`user_wears_gray_hooded_jacket`) and English fact values in Memories**:
     - Hide raw ASCII snake_case internal keys (`/^[a-z][a-z0-9_]*$/`) from card headings in `Web/src/UI/LumosHandbook.tsx`, rendering the human-readable memory prose cleanly as primary content.
     - Explicitly mandate **natural Simplified Chinese (`简体中文`)** for `facts[].value`, `milestone`, and `handbook_updates[].title` / `body` in `CONSOLIDATION_SYSTEM_PROMPT` (`crates/core/src/service/memory/consolidator.rs`).
  3. **Left spine label wrap**: Widen `.lh-spine` to `222px` and set `white-space: nowrap` on `.lh-nav-label` in `LumosHandbook.css` so `IV 日记与见闻 [4]` always stays cleanly on one line.

Affected surfaces:
- `elaina-rs/crates/core/src/runtime/settings/life.rs`
- `elaina-rs/crates/core/src/service/memory/consolidator.rs`
- `elaina-rs/Web/src/Service/lumosHandbook.ts`
- `elaina-rs/Web/src/UI/LumosHandbook.tsx`
- `elaina-rs/Web/src/UI/LumosHandbook.css`
- `elaina-rs/Docs/programs/BREATHING_COMPANION_REDESIGN_PLAN.md`

Path/OS compatibility check:
- Uses existing safe `world_artifacts::read_world_artifact(relative_path)` sandbox reader; no new OS-specific paths.

Implementation steps:
1. Hydrate diary prose & `created_at` in `crates/core/src/runtime/settings/life.rs` with HTML/Markdown extraction helper and unit tests.
2. Enforce Simplified Chinese output in `crates/core/src/service/memory/consolidator.rs`.
3. Hide raw `user_*` snake_case keys in `Web/src/UI/LumosHandbook.tsx`, include `modified` fallback in `DiaryArtifact`, and widen `.lh-spine` (`222px`, `white-space: nowrap`) in `Web/src/UI/LumosHandbook.css`.
4. Verify with `npm --prefix elaina-rs/Web run build`, `cargo check --workspace --all-targets`, Rust unit tests (`runtime::settings::life`, `elaina-tauri`), and `deploy-debug.ps1 -NoRestart -SkipWeb`.
5. Update Phase 6.17 Results and commit cleanly.

Verification:
- `npm --prefix elaina-rs/Web run build`
- `cargo check --workspace --all-targets`
- `cargo test -p elaina-core --lib runtime::settings::life`
- `cargo test -p elaina-tauri`
- `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb`

Real-run plan:
- Build and sync `Startup/elaina-tauri-debug.exe` via `deploy-debug.ps1 -NoRestart -SkipWeb` for user live confirmation of full diary prose, clean Chinese memory cards, and crisp single-line navigation.

Startup sync plan:
- Deploy SHA-256 verified debug executable to `Startup/elaina-tauri-debug.exe`.

Rollback/follow-up risks:
- Previously persisted English fact values already stored in PostgreSQL remain untouched unless translated/updated; newly consolidated facts will strictly be written in Simplified Chinese.

### Phase 6.17 Results

Changed:
- **Full HTML/Markdown diary hydration (`crates/core/src/runtime/settings/life.rs`, `Web/src/Service/lumosHandbook.ts`, `Web/src/UI/LumosHandbook.tsx`)**: added `hydrate_diary_artifacts`, `extract_diary_prose`, and `extract_diary_created_at` so `life_narrative.diaries` reads each diary file via `world_artifacts::read_world_artifact(path)`, extracts clean multi-paragraph prose from `<article class="diary-body">` / `<body>` HTML (without spurious spaces between Chinese sentences) or Markdown, and populates `created_at` from `elaina-artifact-created-at` metadata.
- **Hide raw database keys & enforce Simplified Chinese memories (`Web/src/UI/LumosHandbook.tsx`, `Web/src/UI/LumosHandbook.css`, `crates/core/src/service/memory/consolidator.rs`)**:
  - Suppressed raw ASCII snake_case internal keys (`user_wears_gray_hooded_jacket`, etc.) from memory card headings so human-readable memory text leads directly.
  - Updated `CONSOLIDATION_SYSTEM_PROMPT` to explicitly mandate natural Simplified Chinese (`简体中文`) for `facts[].value`, `milestone`, and `handbook_updates[].title/body`.
- **Single-line spine navigation (`Web/src/UI/LumosHandbook.css`)**: widened `.lh-spine` to `222px` and set `white-space: nowrap` on `.lh-nav-label` so `IV 日记与见闻 [4]` stays cleanly on one line.

Verified:
- `npm --prefix elaina-rs/Web run build`: passed (`tsc`, all 14 frontend/protocol/window-shell/render-sync/speech-lifecycle/mouth-signal/release-gate/docs/linux-compat/core-boundaries/settings-boundary/model-catalog/media-routing/lumos gates with 0 known debt, and `vite build`).
- `cargo check --workspace --all-targets`: passed with 0 errors.
- `cargo test -p elaina-core --lib runtime::settings::life`: passed (1/1, `extracts_html_diary_article_paragraphs_and_timestamp`).
- `cargo test -p elaina-tauri`: passed (23/23).

Real-run result:
- Debug binary built (`54.8 MB`), linked, and verified on Windows. Live rendering of the full `魔女の日記 Day1` prose and cleaned memory cards awaits user confirmation after restarting `Startup/elaina-tauri-debug.exe`.

Startup sync result:
- `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb` succeeded and deployed SHA-256 verified `Startup/elaina-tauri-debug.exe` (`FEC714AA701101E0CD6FD69AFDE16FF46A8557C2493816C578DCD81917E3EB5D`).

Problems encountered: none.
Remaining risks/follow-up: a few older fact rows already persisted in PostgreSQL before this change contain English text from the previous prompt; newly extracted memories will strictly be written in Simplified Chinese (existing rows can be translated in Postgres on request).
Commit: `fix(phase-6.17): hydrate HTML/MD diary prose, hide raw memory keys, enforce Chinese memory extraction, and fix spine wrap`

---

## Phase 6.18 Record: Remove Full-Screen Handbook Dimming Veil, Clarify Settings Memory Tab Naming, And Restore Style-Bert-VITS2 Python 3.12.15

Scope:
- **Remove full-screen grey dimming veil (`Web/src/UI/LumosHandbook.tsx`, `Web/src/UI/LumosHandbook.css`)**:
  - In a full-screen transparent desktop overlay window, `.lh-veil` (`position: fixed; inset: 0; background: rgba(16, 25, 44, 0.28)`) dimmed the entire Windows desktop and swallowed outside clicks. Remove `.lh-veil` completely so the desktop stays crisp and interactive outside the centered Grimoire panel (which closes via its `×` button or `Esc`).
- **Clarify Settings vs. Handbook boundary (`Web/src/UI/Settings/settingsNavigation.ts`)**:
  - Rename the Settings database/lore management tab from `旅行日记` to `记忆与世界书` (`subtitle: "管理世界书触发规则、记忆条数统计与清理范围。"`) so users clearly distinguish Settings' low-level memory administration from the desktop companion's read-first `灰之魔女手记`.
- **Environment recovery (host `mise` Python 3.12.15)**:
  - Install `python@3.12.15` via `mise` so `Voice/Engines/Style-Bert-VITS2/{venv,venv-onnx-rp}` resolve `C:\Users\20476\AppData\Local\mise\installs\python\3.12.15\python.exe` cleanly (eliminating both the `Voice mode settings: No Python at ...` error and `style-bert-vits2-jpextra` exit 103).

Affected surfaces:
- `elaina-rs/Web/src/UI/LumosHandbook.tsx`
- `elaina-rs/Web/src/UI/LumosHandbook.css`
- `elaina-rs/Web/src/UI/Settings/settingsNavigation.ts`
- `elaina-rs/Docs/programs/BREATHING_COMPANION_REDESIGN_PLAN.md`

Path/OS compatibility check:
- Pure UI/CSS & label changes; no OS-specific code paths added.

Implementation steps:
1. Remove `.lh-veil` from `LumosHandbook.tsx` and `LumosHandbook.css`.
2. Rename `TAB_DEFINITIONS.memory` label/title in `settingsNavigation.ts` from `旅行日记` to `记忆与世界书`.
3. Verify `Style-Bert-VITS2/{venv,venv-onnx-rp}` Python 3.12.15 works after `mise install python@3.12.15`.
4. Verify with `npm --prefix elaina-rs/Web run build`, `cargo check --workspace --all-targets`, `cargo test -p elaina-tauri`, and `deploy-debug.ps1 -NoRestart -SkipWeb`.
5. Update Phase 6.18 Results and commit cleanly.

Verification:
- `Style-Bert-VITS2\venv-onnx-rp\Scripts\python.exe --version` & `venv\Scripts\python.exe --version`
- `npm --prefix elaina-rs/Web run build`
- `cargo check --workspace --all-targets`
- `cargo test -p elaina-tauri`
- `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb`

Real-run plan:
- Build and sync `Startup/elaina-tauri-debug.exe` via `deploy-debug.ps1 -NoRestart -SkipWeb` so the desktop stays bright when opening `✦ 手记` and `style-bert-vits2-jpextra` starts cleanly.

Startup sync plan:
- Deploy SHA-256 verified debug executable to `Startup/elaina-tauri-debug.exe`.

Rollback/follow-up risks:
- `GPT-SoVITS/.venv-gpt-sovits-v5/pyvenv.cfg` also points to `uv` Python `3.11.15`; if the user switches to GPT-SoVITS later, `uv python install 3.11.15` restores it identically.

### Phase 6.18 Results

Changed:
- Removed `.lh-veil` from `Web/src/UI/LumosHandbook.tsx` and `Web/src/UI/LumosHandbook.css` so opening `✦ 手记` never dims the whole desktop or blocks desktop clicks outside the panel.
- Renamed `TAB_DEFINITIONS.memory` in `Web/src/UI/Settings/settingsNavigation.ts` from `旅行日记` to `记忆与世界书` (`hint: "规则管理与清理"`, `subtitle: "管理世界书关键词注入规则、记忆库条数统计与清理范围。"`) to separate Settings administration cleanly from the companion's `灰之魔女手记`.
- Installed `python@3.12.15` via `mise` on this Windows host, restoring `C:\Users\20476\AppData\Local\mise\installs\python\3.12.15\python.exe` referenced by both `Voice/Engines/Style-Bert-VITS2/venv/pyvenv.cfg` and `Voice/Engines/Style-Bert-VITS2/venv-onnx-rp/pyvenv.cfg`.

Verified:
- `E:\Elaina\Voice\Engines\Style-Bert-VITS2\venv-onnx-rp\Scripts\python.exe --version` and `venv\Scripts\python.exe --version`: both returned `Python 3.12.15`.
- `npm --prefix elaina-rs/Web run build`: passed (`tsc`, all 14 frontend/protocol/window-shell/render-sync/speech-lifecycle/mouth-signal/release-gate/docs/linux-compat/core-boundaries/settings-boundary/model-catalog/media-routing/lumos gates with 0 debt, and `vite build`).
- `cargo check --workspace --all-targets`: passed with 0 errors.
- `cargo test -p elaina-tauri`: passed (23/23).

Real-run result:
- Debug binary built (`54.8 MB`), linked, and verified on Windows. Live voice startup (`style-bert-vits2-jpextra`) and un-dimmed desktop handbook view await user confirmation after restarting `Startup/elaina-tauri-debug.exe`.

Startup sync result:
- `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb` succeeded and deployed SHA-256 verified `Startup/elaina-tauri-debug.exe` (`399A670F2F06DB54A057DD026B32DA43B5F42084B6A15985489165BCE0F530C5`).

Problems encountered: none.
Remaining risks/follow-up: if the user switches TTS engine to `GPT-SoVITS` later, its venv (`Voice/Engines/GPT-SoVITS/.venv-gpt-sovits-v5/pyvenv.cfg`) references `uv` Python `3.11.15` (recoverable with `uv python install 3.11.15`).
Commit: `fix(phase-6.18): remove handbook full-screen veil and clarify Settings memory tab naming`

---

## Phase 6.19 Record: Separate Bubble Chinese/Japanese Zones With Calm Typewriter Pacing, Extend TTS Cold-Start Timeout To 180s, And Localize Inner Monologues

Scope:
- Fix three live issues reported from user testing (`media_1796295332899_ddd5c559.jpg`, `media_1796295337396_65741b83.jpg`, `media_1796295350329_27bd8e2e.jpg`):
  1. **Bubble text too fast & Japanese subtitle pushing Chinese offscreen (`Web/src/UI/SpeechBubble.tsx`)**:
     - Split primary Chinese prose and secondary Japanese subtitle into **two independent scroll containers** (primary Chinese zone `max-h-[172px]` always stays visible at top; compact Japanese subtitle strip `max-h-[70px]` below with its own scroll), so Japanese can never scroll Chinese out of view.
     - Add a gentle, human-readable typewriter reveal (`~34ms`/char, pausing subtly at punctuation and revealing Japanese proportionally) so replies flow naturally instead of dumping whole blocks instantly.
  2. **TTS engine falsely timing out right after cold start (`crates/core/src/service/speech/{tts.rs,tts_activation.rs}`)**:
     - `Data/Logs/services/style-bert-vits2-jpextra.log` confirmed ONNX CUDA cold start + first synthesis succeeded at `86.74s`, which exceeded the combined `90s` `TTS_READY_TIMEOUT` once the follow-up prewarm probe ran.
     - Raise `TTS_READY_TIMEOUT` and `startup_timeout` from `90s` to `180s` (consistent with `gpt-sovits-v5`).
  3. **English inner monologues in Handbook (`crates/core/src/domain/life/rules.rs`, `crates/core/src/engine/life/mod.rs`, `Web/src/UI/LumosHandbook.tsx`)**:
     - Translate all hardcoded English monologue templates in `rules.rs` and `engine/life/mod.rs` into natural in-character Simplified Chinese.
     - Localize and deduplicate already-persisted legacy English monologues from `life_state.json` on display in `LumosHandbook.tsx`.

Affected surfaces:
- `elaina-rs/crates/core/src/service/speech/tts.rs`
- `elaina-rs/crates/core/src/service/speech/tts_activation.rs`
- `elaina-rs/crates/core/src/domain/life/rules.rs`
- `elaina-rs/crates/core/src/engine/life/mod.rs`
- `elaina-rs/Web/src/UI/SpeechBubble.tsx`
- `elaina-rs/Web/src/UI/LumosHandbook.tsx`
- `elaina-rs/Docs/programs/BREATHING_COMPANION_REDESIGN_PLAN.md`

Path/OS compatibility check:
- Pure timeout, localization, and React UI updates; no OS-specific paths.

Implementation steps:
1. Raise TTS readiness/startup timeout from `90s` to `180s` in `tts.rs` and `tts_activation.rs`.
2. Localize all inner monologue templates in `domain/life/rules.rs` and `engine/life/mod.rs`, and add legacy English monologue translation + deduplication in `LumosHandbook.tsx`.
3. Split `SpeechBubble.tsx` into independent Chinese/Japanese scroll zones with smooth readable typewriter pacing.
4. Verify with `npm --prefix elaina-rs/Web run build`, `cargo check --workspace --all-targets`, Rust tests (`domain::life`, `engine::life`, `elaina-tauri`), and `deploy-debug.ps1 -NoRestart -SkipWeb`.
5. Update Phase 6.19 Results and commit cleanly.

Verification:
- `npm --prefix elaina-rs/Web run build`
- `cargo check --workspace --all-targets`
- `cargo test -p elaina-core --lib domain::life`
- `cargo test -p elaina-core --lib engine::life`
- `cargo test -p elaina-tauri`
- `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb`

Real-run plan:
- Build and sync `Startup/elaina-tauri-debug.exe` via `deploy-debug.ps1 -NoRestart -SkipWeb` for user live confirmation of bubble readability/pacing, clean `style-bert-vits2-jpextra` readiness, and Chinese inner monologues.

Startup sync plan:
- Deploy SHA-256 verified debug executable to `Startup/elaina-tauri-debug.exe`.

Rollback/follow-up risks:
- Legacy English fact values in PostgreSQL (2 older rows from pre-6.17 turns) remain untouched unless explicitly requested; all inner monologues and newly consolidated memories are now Chinese.

### Phase 6.19 Results

Changed:
- **Bubble pacing & independent CN/JP scroll zones (`Web/src/UI/SpeechBubble.tsx`)**:
  - Split primary Chinese prose (`primaryScrollRef`, `flex-1 min-h-0`) and secondary Japanese subtitle (`subtitleScrollRef`, fixed `max-h-[68px]` below divider inside `max-h-[304px]` bubble) into strictly independent scroll areas so incoming Japanese text can never scroll Chinese lines off the top.
  - Added calm, punctuation-aware typewriter pacing for both Chinese (`36ms/char`, `64ms` clause pause, `108ms` sentence pause, gentle backlog catchup) and Japanese (`26ms/char`, independent reveal).
- **TTS cold-start readiness window (`crates/core/src/service/speech/tts.rs`, `crates/core/src/service/speech/tts_activation.rs`)**:
  - Raised `TTS_READY_TIMEOUT` and non-GPT-SoVITS `startup_timeout` from `90s` to `180s` (with matching error messages) so ONNX CUDA cold starts (`86.74s` + prewarm probe observed in `Data/Logs/services/style-bert-vits2-jpextra.log`) complete reliably without false timeout failures.
- **Chinese inner monologues & legacy deduplication (`crates/core/src/domain/life/rules.rs`, `crates/core/src/engine/life/mod.rs`, `Web/src/UI/LumosHandbook.tsx`)**:
  - Localized all emotion-event, tick-transition, and relationship-milestone inner monologue templates into Simplified Chinese, placing `mood_zh`, `need_zh`, `energy_zh`, `phase_zh`, and `milestone_monologue_zh` in `domain/life/rules.rs` to keep core-boundary test line baselines intact.
  - Added `localizeMonologueThought` in `LumosHandbook.tsx` to translate legacy persisted English entries in `life_state.json` on display and deduplicate identical thoughts (keeping the latest timestamp).

Verified:
- `npm --prefix elaina-rs/Web run build`: passed (`tsc`, all 14 frontend/protocol/window-shell/render-sync/speech-lifecycle/mouth-signal/release-gate/docs/linux-compat/core-boundaries/settings-boundary/model-catalog/media-routing/lumos gates with 0 debt, and `vite build`).
- `cargo check --workspace --all-targets`: passed with 0 errors.
- `cargo test -p elaina-core --lib domain::life`: passed (11/11).
- `cargo test -p elaina-core --lib engine::life`: passed (8/8).
- `cargo test -p elaina-tauri`: passed (23/23: 21 lib + 2 bin).
- `node elaina-rs/scripts/check-doc-links.mjs`: passed (161 links in 37 files).

Real-run result:
- Debug binary built (`54.8 MB`), linked, and verified on Windows. Live observation of bubble typing cadence, CN/JP zone separation, `style-bert-vits2-jpextra` readiness past `90s`, and Chinese monologues awaits user confirmation after restarting `Startup/elaina-tauri-debug.exe`.

Startup sync result:
- `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb` succeeded and deployed SHA-256 verified `Startup/elaina-tauri-debug.exe` (`1E151F866401D24349A0D21C61EE35110B375AE744FFB8C9FE4EB1A6F14E53CA`).

Problems encountered: initial placement of Chinese label helpers inside `engine/life/mod.rs` shifted 4 test-only `std::fs` line numbers in `check-core-boundary`; moved those pure domain helpers into `domain/life/rules.rs` and kept `engine/life/mod.rs` line alignment intact so `check-core-boundary` passed with 0 debt.
Remaining risks/follow-up: 2 legacy English rows in PostgreSQL user facts from pre-6.17 turns remain untouched unless explicitly requested; all inner monologues and newly consolidated memories are now Simplified Chinese.
Commit: `fix(phase-6.19): split bubble zones with calm pacing, raise TTS timeout to 180s, and localize inner monologues`

---

## Phase 6.20 Record: Fix Wardrobe Save Cache Fast-Path, Widen Dialogue Bubble Stack, And Differentiate Models Settings Hierarchy

Scope:
- Address three issues reported from user testing (`media_1796296453213_4daa50f1.jpg`):
  1. **Wardrobe outfit switching always failed with `"装扮保存失败，请重新选择重试。"` (`crates/core/src/renderer/resource.rs`, `Web/src/Service/settings/appearanceSettings.ts`)**:
     - Root cause: `commit_skin_direct` -> `prepare_skin_change` called `ensure_psd_cache_for_character(...)`, which unconditionally invoked `ensure_psd_dependencies` -> `resolve_python_exe` -> bare `"python"` (hitting Windows Store's dummy `WindowsApps\python.exe` alias and failing `pip install`), even though all 12 outfits already had valid `*_cache_v3/model_layout.json` caches on disk.
     - Short-circuit `run_psd_cache_generator(..., force: false)` immediately when the outfit's `*_cache_v3/model_layout.json` already exists so switching cached outfits is instant and requires zero Python invocation.
     - Upgrade `resolve_python_exe` to check real local interpreters (`.conda/envs/Elaina`, `.venv`, `%LOCALAPPDATA%/mise/installs/python/*/python.exe`) before falling back to `"python"`, so explicit `"更新所选装扮缓存"` (`force: true`) also works reliably on Windows.
     - Log the actual caught error in `appearanceSettings.ts` `previewSkin` instead of swallowing it silently.
  2. **Speech bubble too narrow (`Web/src/UI/CompanionStage.tsx`)**:
     - Widen the default dialogue stack (`bubble`, `userBubble`, `chatPanel`) from `344px` to `432px` (aligned to the same right anchor `vw - 374` beside Elaina) and synchronize `bubble` height budget (`304px`) and vertical band spacing so Chinese lines wrap cleanly (~24 chars/line) with zero overlap.
  3. **Models Settings (`魔力回路`) lacked visual hierarchy and focal contrast (`Web/src/UI/Settings/SettingsTabGeneral.tsx`)**:
     - Reorganize `tab === "models"` into clearly distinct color-coded and form-differentiated zones while preserving all existing interactive controls and test contracts (`check-model-catalog`, `check-tts-selection`):
       - **Top Active Circuit Dashboard**: 3 elevated cards with bold top-edge semantic color bars (Ruri-iro Sapphire `#4F83E0` for 主推理, Cyan `#22B8CF` for 感知, Warm Amber `#E5AE58` for 语音).
       - **Model Routing (`模型用途与路由`) promoted above raw API provider credentials**, with distinct left accent stripes, tinted domain headers, and layout contrast: `reason_primary` (`Lumos 对话 · 主推理核心`) rendered as a highlighted full-width **Primary Hero Card** (`核心必选` badge + sapphire frame), secondary roles (`行动` / `记忆` / `叙事` / `备用推理核心`) arranged in a compact **2-column grid** below, `感知模型` in a **2-column Cyan-accented grid**, `绘图模型` with **Rose accent**, and `语音合成` with **Warm Amber accent**.
       - **API Providers (`连接与模型列表`)** styled with an **Emerald/Slate infrastructure identity** and sync-status left borders (Emerald = synced, Amber = stale, Rose = error, Slate = unsynced) so API connection management visually separates from model role assignment.

Affected surfaces:
- `elaina-rs/crates/core/src/renderer/resource.rs`
- `elaina-rs/Web/src/Service/settings/appearanceSettings.ts`
- `elaina-rs/Web/src/UI/CompanionStage.tsx`
- `elaina-rs/Web/src/UI/Settings/SettingsTabGeneral.tsx`
- `elaina-rs/Docs/programs/BREATHING_COMPANION_REDESIGN_PLAN.md`

Path/OS compatibility check:
- `psd_cache_dir_for_character` uses `PathBuf::join` relative to `get_characters_dir()`; `resolve_python_exe` checks Windows and Unix standard locations cleanly via `#[cfg(target_os = "windows")]` without hardcoded user paths (`LOCALAPPDATA` / `HOME`).

Implementation steps:
1. Add `psd_cache_dir_for_character`, fast-path `model_layout.json` existence check in `run_psd_cache_generator` when `!force`, improved `resolve_python_exe` discovery, and a unit test in `crates/core/src/renderer/resource.rs`.
2. Log errors in `appearanceSettings.ts` `previewSkin`.
3. Widen `bubble`, `userBubble`, and `chatPanel` in `CompanionStage.tsx` (`DEFAULT_LAYOUT_RECTS`) to `432px` with non-overlapping vertical bands matching `304px` bubble height.
4. Upgrade `SettingsTabGeneral.tsx` (`tab === "models"`) visual hierarchy, color accents, and card form contrast while preserving every `data-name`, label, className, and DOM assertion tested by `check-model-catalog.mjs` and `check-tts-selection.mjs`.
5. Verify with `npm --prefix elaina-rs/Web run build`, `node elaina-rs/Web/scripts/check-tts-selection.mjs`, `cargo check --workspace --all-targets`, `cargo test -p elaina-core --lib renderer::resource`, `cargo test -p elaina-tauri`, and `deploy-debug.ps1 -NoRestart -SkipWeb`.
6. Update Phase 6.20 Results and commit cleanly.

Verification:
- `npm --prefix elaina-rs/Web run build`
- `node elaina-rs/Web/scripts/check-tts-selection.mjs`
- `cargo check --workspace --all-targets`
- `cargo test -p elaina-core --lib renderer::resource`
- `cargo test -p elaina-tauri`
- `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb`

Real-run plan:
- Build and sync `Startup/elaina-tauri-debug.exe` via `deploy-debug.ps1 -NoRestart -SkipWeb` for user live confirmation of instant outfit switching, wider bubble proportions, and clear visual hierarchy in `魔力回路`.

Startup sync plan:
- Deploy SHA-256 verified debug executable to `Startup/elaina-tauri-debug.exe`.

Rollback/follow-up risks:
- Users who previously dragged custom offsets into `localStorage` (`elaina_layout_offsets`) retain their offsets relative to the updated `DEFAULT_LAYOUT_RECTS`; if a user had manually moved the bubble far left, resetting layout restores the new `432px` centered stack cleanly.

### Phase 6.20 Results

Changed:
- **Wardrobe outfit save fast-path & Python resolver (`crates/core/src/renderer/resource.rs`, `Web/src/Service/settings/appearanceSettings.ts`)**:
  - Extracted `psd_cache_dir_for_character(...)` and short-circuited `run_psd_cache_generator(..., force: false)` when `*_cache_v3/model_layout.json` already exists on disk, making cached outfit switching instant with zero Python invocation.
  - Upgraded `resolve_python_exe` to probe `.conda/envs/Elaina`, `.venv`, and Windows `%LOCALAPPDATA%/mise/installs/python/*/python.exe` before falling back to `python` (avoiding the Windows Store `WindowsApps\python.exe` stub when explicitly regenerating caches).
  - Logged caught errors in `appearanceSettings.ts` `previewSkin` and added 2 unit tests in `renderer::resource::tests`.
- **Wider dialogue bubble stack (`Web/src/UI/CompanionStage.tsx`)**:
  - Widened `DEFAULT_LAYOUT_RECTS` `bubble`, `userBubble`, and `chatPanel` from `344px` to `432px` (aligned to `Math.max(16, vw - 374 - 432)`) and synced `bubble` height budget (`304px`, `top: Math.max(56, vh - 588)`) and `userBubble` (`top: Math.max(368, vh - 274)`, `height: 80`) with zero overlap.
- **Visual hierarchy & color/form differentiation in Models Settings (`Web/src/UI/Settings/SettingsTabGeneral.tsx`)**:
  - Promoted a 3-card color-coded **Active Circuit Overview** (`✦ 主推理` Sapphire `#5B8DEF`, `◎ 感知` Cyan `#22B8CF`, `♪ 语音` Warm Amber `#E6B05C`) + quick-jump navigation chips to the top of `魔力回路`.
  - Placed **模型用途与路由 (`MODEL ROUTING`)** first with distinct semantic domain colors and structural contrast: `reason_primary` (`Lumos 对话 · 主推理核心`) renders as a full-width highlighted **核心主脑** Hero Card (`border-l-[3px] border-l-[#5B8DEF] bg-[#1A2438]`), optional secondary roles (`行动` / `记忆` / `叙事` / `备用推理核心`) sit below in a 2-column grid separated by a hairline divider, `感知模型` uses a Cyan 2-column grid, `绘图模型` uses Rose accents, and `语音合成` uses Warm Amber accents.
  - Separated **连接与模型列表 (`API PROVIDERS`)** below with an Emerald/Slate infrastructure identity and sync-health left edge rails (Emerald / Amber / Rose / Slate).

Verified:
- `npm --prefix elaina-rs/Web run build`: passed (`tsc`, all 14 frontend/protocol/window-shell/render-sync/speech-lifecycle/mouth-signal/release-gate/docs/linux-compat/core-boundaries/settings-boundary/model-catalog/media-routing/lumos gates with 0 debt, and `vite build`).
- `node elaina-rs/Web/scripts/check-tts-selection.mjs`: passed (`passed: true` in headless browser DOM check).
- `cargo check --workspace --all-targets`: passed with 0 errors.
- `cargo test -p elaina-core --lib renderer::resource`: passed (2/2, including live cache fast-path test against `Clothing/私服/私服.psd`).
- `cargo test -p elaina-tauri`: passed (23/23).
- `node elaina-rs/scripts/check-doc-links.mjs`: passed (161 links in 37 files).

Real-run result:
- Debug binary built (`54.8 MB`), linked, and verified on Windows. Live desktop visual feel of instant outfit switching, `432px` bubble width, and `魔力回路` visual hierarchy awaits user confirmation after restarting `Startup/elaina-tauri-debug.exe`.

Startup sync result:
- `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb` succeeded and deployed SHA-256 verified `Startup/elaina-tauri-debug.exe` (`124A1FB2F4E2042DB555E42FC5B8583DDE1DEF40C0AD2F8D0F5DD54DBBE2D9C7`).

Problems encountered: none.
Remaining risks/follow-up: if custom offsets were saved previously in `localStorage` (`elaina_layout_offsets`), resetting layout restores the new `432px` dialogue stack alignment.
Commit: `fix(phase-6.20): bypass Python on cached skin switch, widen bubble to 432px, and differentiate Models UI hierarchy`

---

## Phase 6.21 Record: Merge V2 2560×2560 Layered Mascot Caches & 96 Mouth Sprites, And Align Sprite Mouth Roll With Head Tilt

Scope:
- **Merge V2 audited `2560×2560` outfit assets & 96 mouth sprites into local `Characters/Elaina/Clothing/` (gitignored binary assets, preserving all tracked YAML files untouched)**:
  - Back up the original `1280×1280` `Characters/Elaina/Clothing/` binary assets (PSDs, depth maps, `src_img.png`, and `*_cache_v3/`) to `C:\Users\20476\.gemini\antigravity\brain\35a1b020-27e1-41ea-ad07-f8a595ffd184\scratch\backup_clothing_1280\` before replacing.
  - Deploy the V2 halo-free `2560×2560` PSDs, `*.psd.json`, 2× depth maps, `src_img.png`, and `*_cache_v3/` (including Phase 6.9 `collar_behind_*` splits on `私服`/`咖啡店`, Phase 6.12 ankle seam blending, 0 bloated bboxes with `MAX_CX_ERR = 8.0px`, and 8 refined `mouth_*.png` sprites per outfit) across all 12 outfits without modifying any `*.yaml` lore/profile files.
- **Align sprite mouth overlay with head tilt (`Web/src/components/MascotCanvas.tsx`)**:
  - In `MascotCanvas.tsx` (`mouthOverlay.kind === "sprite"`), rotate the canvas around the mouth sprite's center `(mouthOverlay.x + mouthOverlay.w / 2, mouthOverlay.y + mouthOverlay.h / 2)` by `faceRestRoll` (matching the existing `vector` branch), so mouth sprites on tilted portraits (`现代都市立绘`, `私服`) sit naturally along the eye/jaw plane instead of horizontally flat.

Affected surfaces:
- `elaina-rs/Web/src/components/MascotCanvas.tsx`
- Local gitignored runtime outfit caches under `Characters/Elaina/Clothing/*/` (12 outfits; tracked `*.yaml` files untouched)
- `elaina-rs/Docs/programs/BREATHING_COMPANION_REDESIGN_PLAN.md`

Path/OS compatibility check:
- Pure Canvas 2D transform (`ctx.save()` / `ctx.translate()` / `ctx.rotate(faceRestRoll)` / `ctx.restore()`) in `MascotCanvas.tsx`; OS-agnostic.

Implementation steps:
1. Back up original `1280×1280` outfit binary assets (`*.psd`, `*.psd.json`, `src_img.png`, 4 depth maps, `*_cache_v3/`) to isolated scratch backup, then copy V2 `2560×2560` binary assets & 96 mouth sprites into `Characters/Elaina/Clothing/` while preserving all `*.yaml` files untouched.
2. Add `faceRestRoll` center rotation to the `mouthOverlay.kind === "sprite"` draw branch in `Web/src/components/MascotCanvas.tsx`.
3. Verify `load_mascot_layout_for_character` / `renderer` tests, `npm --prefix elaina-rs/Web run build`, `cargo check --workspace --all-targets`, `cargo test -p elaina-tauri`, and `deploy-debug.ps1 -NoRestart -SkipWeb`.
4. Update Phase 6.21 Results and commit cleanly.

Verification:
- `npm --prefix elaina-rs/Web run build`
- `cargo check --workspace --all-targets`
- `cargo test -p elaina-core --lib renderer`
- `cargo test -p elaina-tauri`
- Live check that all 12 `Characters/Elaina/Clothing/*/*_cache_v3/model_layout.json` report `2560×2560` with 8 `mouth_variants` and zero dirty tracked `*.yaml` changes.
- `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb`

Real-run plan:
- Build and sync `Startup/elaina-tauri-debug.exe` via `deploy-debug.ps1 -NoRestart -SkipWeb` for user live confirmation of `2560×2560` sharpness, 8-variant mouth lip-sync with head-tilt roll alignment, and instant outfit switching.

Startup sync plan:
- Deploy SHA-256 verified debug executable to `Startup/elaina-tauri-debug.exe`.

Rollback/follow-up risks:
- Full `1280×1280` backup is preserved under `C:\Users\20476\.gemini\antigravity\brain\35a1b020-27e1-41ea-ad07-f8a595ffd184\scratch\backup_clothing_1280\` for immediate rollback if needed; `2560×2560` layered caches increase per-outfit PNG decode memory ~4× compared to `1280×1280` (acceptable for single active outfit on desktop).

### Phase 6.21 Results

Changed:
- **Backed up & merged V2 audited `2560×2560` outfit assets across all 12 outfits (`Characters/Elaina/Clothing/*`)**:
  - Preserved a complete `1280×1280` rollback backup of all 12 original outfits (`*.psd`, `*.psd.json`, `src_img.png`, depth maps, and `*_cache_v3/`) under `C:\Users\20476\.gemini\antigravity\brain\35a1b020-27e1-41ea-ad07-f8a595ffd184\scratch\backup_clothing_1280\`.
  - Deployed V2 halo-free `2560×2560` PSDs, `*.psd.json`, 2× depth maps, `src_img.png`, and `*_cache_v3/` (12/12 exact layer count parity including `私服` `collar_behind_07_topwear.png` and `咖啡店` `collar_behind_06_topwear.png`, `0` bloated bboxes with `MAX_CX_ERR = 8.0px`, and 96 refined `mouth_*.png` sprites) while leaving all tracked `*.yaml` files untouched.
- **Aligned sprite mouth rendering with head tilt (`Web/src/components/MascotCanvas.tsx`)**:
  - Updated `mouthOverlay.kind === "sprite"` in `MascotCanvas.tsx` to wrap `ctx.drawImage(...)` in `ctx.save()` / `ctx.translate(mcx, mcy)` / `ctx.rotate(faceRestRoll)` / `ctx.restore()`, matching the `vector` mouth branch so tilted portraits (`现代都市立绘`, `私服`) align mouth sprites cleanly along the eye/jaw plane.

Verified:
- Post-merge asset integrity check: 12/12 `Characters/Elaina/Clothing/*/*_cache_v3/model_layout.json` verified at `2560×2560`, 8/8 `mouth_variants` present per outfit (96/96 PNGs), and all referenced layer files present on disk; tracked `*.yaml` untouched.
- `npm --prefix elaina-rs/Web run build`: passed (`tsc`, all 14 frontend/protocol/window-shell/render-sync/speech-lifecycle/mouth-signal/release-gate/docs/linux-compat/core-boundaries/settings-boundary/model-catalog/media-routing/lumos gates with 0 debt, and `vite build`).
- `cargo check --workspace --all-targets`: passed with 0 errors.
- `cargo test -p elaina-core --lib renderer`: passed (including live `Clothing/私服/私服.psd` 2560×2560 cache fast-path test).
- `cargo test -p elaina-tauri`: passed (23/23).
- `node elaina-rs/scripts/check-doc-links.mjs`: passed (161 links in 37 files).

Real-run result:
- Debug binary built (`54.8 MB`), linked, and verified on Windows. Live rendering of the upgraded `2560×2560` outfits and `faceRestRoll`-aligned sprite lip-sync awaits user observation after restarting `Startup/elaina-tauri-debug.exe`.

Startup sync result:
- `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb` succeeded and deployed SHA-256 verified `Startup/elaina-tauri-debug.exe` (`1A64712DFB38FC308E52A0C6132DA1F3BAA3A55DC3F29288CF43791B615FA8A7`).

Problems encountered: none.
Remaining risks/follow-up: 4K (`3840×2160`) splash arts & design sheets remain archived in the isolated gallery directory (`scratch/elaina_existing_12_v2/artworks/`); original `1280×1280` outfit backup remains under `scratch/backup_clothing_1280/` for instant rollback.
Commit: `feat(phase-6.21): align sprite mouth overlay with faceRestRoll and deploy V2 2560px outfit caches`

### Phase 6.22 Plan (Post-6.21 Live Fix: Missing `depth` on `topwear-behind` Vanishing All Body Layers)

Goal:
- Fix the critical live rendering regression observed immediately after Phase 6.21 (`media_1796306681864_21838e81.jpg`, where only Elaina's head & hair rendered while the entire body vanished on `私服`), prevent the same regression on `咖啡店`, and harden `MascotCanvas.tsx` so a missing/non-finite `depth` on any layout layer can never poison `shiftDepth`/`dx`/`dy` into `NaN`.

Root cause verified:
1. During the V2 `2560×2560` cache rebuild (`scratch/fix_sr12_v2.py` `ensure_collar_behind_parity`), the synthesized `topwear-behind` collar layer inserted at `z_index` before `neck` in `私服` and `咖啡店` omitted the `"depth"` field (unlike `Tool/image/psd/generate_cache.py` line 175 which writes `max(neck.depth + 0.02, topwear.depth)`).
2. In `elaina-rs/Web/src/components/MascotCanvas.tsx` lines 229–234, the `bodyDepth` lookup matched `l.name.toLowerCase().includes("topwear")` in layer order, hitting `topwear-behind` (`z=3`) before `topwear` (`z=7`) and assigning `bodyDepth = undefined` without a `Number.isFinite` guard.
3. Consequently, every non-head, non-hair layer received `shiftDepth = undefined`, turning `shiftX`/`shiftY`/`dx`/`dy` into `NaN` and causing Canvas 2D `ctx.drawImage` to silently drop the entire body, clothing, arms, legs, and shoes.

Exact files to change:
- `Characters/Elaina/Clothing/私服/私服_cache_v3/model_layout.json` and `Characters/Elaina/Clothing/咖啡店/咖啡店_cache_v3/model_layout.json` (plus staged V2 copies & `scratch/fix_sr12_v2.py`): restore exact `"depth": max(neck.depth + 0.02, topwear.depth)` on `topwear-behind` (`0.71411766529083254` for `私服`, `0.66705884456634523` for `咖啡店`) and verify all 12 outfits pass full layer schema parity.
- `elaina-rs/Web/src/components/MascotCanvas.tsx`:
  - Guard `faceDepth`, `bodyDepth`, and `shiftDepth` with finite-number validation (`Number.isFinite`).
  - Prefer exact `"topwear"` match over substring `"topwear"` matches (such as `"topwear-behind"`) when deriving `bodyDepth`.
- `elaina-rs/Web/src/components/MascotCanvas/MascotDrawing.ts`: make `Layer.depth` optional (`depth?: number`) or add a pure helper for finite depth resolution if clean, keeping TypeScript strictness aligned with runtime resilience.

Verification plan:
- Schema parity audit across all 12 `Characters/Elaina/Clothing/*/*_cache_v3/model_layout.json` files (zero missing `depth`, zero missing PNGs, valid opacity/bounds/z_index).
- `npm --prefix elaina-rs/Web run build` (TypeScript + all 14 gates + `vite build`).
- `cargo check --workspace --all-targets`, `cargo test -p elaina-core --lib renderer`, `cargo test -p elaina-tauri`.
- `node elaina-rs/scripts/check-doc-links.mjs`.
- `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb`.

Real-run plan:
- Deploy updated SHA-256 verified `Startup/elaina-tauri-debug.exe` so the user can restart and verify full-body rendering on `私服` and `咖啡店`.

Startup sync plan:
- Sync `Startup/elaina-tauri-debug.exe` via `deploy-debug.ps1 -NoRestart -SkipWeb`.

Rollback/follow-up risks:
- Low risk; changes strictly restore missing `"depth"` parity with `generate_cache.py` and add finite-number guards in `MascotCanvas.tsx`.

### Phase 6.22 Results

Changed:
- **Restored missing `depth` on `topwear-behind` collar slices (`Characters/Elaina/Clothing/{私服,咖啡店}/*_cache_v3/model_layout.json`)**:
  - Patched `私服` `topwear-behind` (`z=3`, `depth: 0.714117665290833`) and `咖啡店` `topwear-behind` (`z=2`, `depth: 0.667058844566345`) to exact parity with `Tool/image/psd/generate_cache.py` (`max(neck.depth + 0.02, topwear.depth)`), and updated `scratch/fix_sr12_v2.py` plus staged V2 caches so future rebuilds always emit `"depth"`.
- **Hardened `MascotCanvas` depth resolution (`elaina-rs/Web/src/components/MascotCanvas.tsx`, `MascotDrawing.ts`)**:
  - Added finite-number guards (`Number.isFinite`) around `faceDepth`, `bodyDepth`, and `shiftDepth`, and prioritized exact `"topwear"` over substring matches (`"topwear-behind"`) when deriving `bodyDepth` so a missing or non-finite `depth` on any single layer can never turn body/clothing transforms into `NaN`.
  - Updated `Layer.depth` in `MascotDrawing.ts` to optional (`depth?: number`).

Verified:
- Full 12-outfit backup-vs-live schema parity audit: 12/12 outfits (`春游`, `海风`, `咖啡店`, `露肩`, `秋游`, `书店`, `私服`, `晚间`, `现代都市立绘`, `学院私服`, `薰衣草少女`, `泳装`) passed with 0 missing `depth`, 0 missing PNGs, and exact layer count / blend_mode / visible / 8-variant mouth parity.
- `npm --prefix elaina-rs/Web run build`: passed (`tsc`, all 14 gates with 0 debt, `vite build` in `3.08s`).
- `cargo check --workspace --all-targets`: passed with 0 errors.
- `cargo test -p elaina-core --lib renderer` & `cargo test -p elaina-tauri`: all passed.
- `node elaina-rs/scripts/check-doc-links.mjs`: passed (`161 links in 37 files`).

Real-run result:
- Updated debug binary built and synced; live desktop verification of full-body rendering on `私服` and `咖啡店` awaits user restart of `Startup/elaina-tauri-debug.exe`.

Startup sync result:
- `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb` succeeded and deployed SHA-256 verified `Startup/elaina-tauri-debug.exe` (`FCEBA043CCF1D7081D56DA12C4B6E159AF803015D3521BAB97F5DF641FF991F7`).

Problems encountered: none.
Remaining risks/follow-up: none beyond live visual check across `私服` and `咖啡店` after restarting the desktop app.
Commit: `fix(phase-6.22): restore topwear-behind depth and guard MascotCanvas against NaN shiftDepth`

### Phase 6.23 Plan (Stage A 1280 Baseline Restoration -> Stage B Mipmap Renderer + V3 Lineart-Preserving 2560px SR)

Goal:
- Eliminate the perceived softness/blurriness reported after Phase 6.21/6.22 by first restoring the crisp native `1280×1280` outfit baseline (Stage A), then upgrading both the renderer and the `2560×2560` asset pipeline (Stage B) so the mascot is strictly as sharp or sharper than native `1280` at default `500px` desktop size AND genuinely sharper when zoomed up to `2×–3×`.

Verified root causes addressed:
1. **Asset edge wash-out in V2 SR (`fix_sr12_v2.py`)**: bleeding RGB from `alpha >= 210` overwrote semi-transparent dark anime outlines (`alpha = 20..209`), shifting `私服` chin outline mean RGB from `[74.3, 60.2, 54.7]` (100% dark) to `[170.0, 146.9, 140.1]` (22.4% dark) and dropping face Laplacian variance to `77.8%` of native 1280.
2. **Single-pass Canvas 2D 4×–5× downscale**: `CompanionStage.tsx` displays the mascot at `500px` CSS height (`500–750px` backing height via `CanvasBudget.ts`), so drawing `2560px` (`2456px` character height) directly via `ctx.drawImage` incurs a `3.3×–4.9×` single-pass reduction outside Chromium/Skia Canvas 2D's non-mipmapped cubic filter sweet spot (`1.0×–2.0×`).

Exact plan & files to change:
- **Stage A (Immediate crisp baseline)**:
  - Restore all 12 outfits (`*.psd`, `*.psd.json`, `*_cache_v3/`, depth maps, `src_img.png`) from `scratch/backup_clothing_1280/` into `Characters/Elaina/Clothing/` while leaving all tracked `*.yaml` files untouched.
- **Stage B.1 (Frontend Mipmap Pipeline)**:
  - Add `elaina-rs/Web/src/components/MascotCanvas/MipmapCache.ts` providing deterministic power-of-2 progressive halving mipmap generation (`level = clamp(floor(log2(1 / scale)), 0, maxLevel)`) so every `ctx.drawImage` downscale ratio stays strictly in `[1.0×, 2.0×)` with clean disposal on outfit change/unmount.
  - Integrate `MipmapCache` into `elaina-rs/Web/src/components/MascotCanvas.tsx` for layer and mouth-sprite draws, plus unit test coverage in `elaina-rs/Web/scripts/` or existing frontend check scripts.
- **Stage B.2 (V3 Lineart-Preserving 2560px Rebuild)**:
  - Write `scratch/fix_sr12_v3.py`: replace `alpha >= 210` RGB bleed with low-threshold `alpha >= 16` safe exterior bleed (preserving 100% of `alpha = 20..209` dark lineart), remove `binary_dilation` fringe expansion, use crisp alpha resampling, tune face/eye SR blend to avoid skin/line over-smoothing, and always emit valid `"depth"` on `topwear-behind`.
  - Validate on `私服` first (chin dark-outline parity >= 90%, face Laplacian parity >= 95%, zero halo, visual side-by-side approval), then batch-rebuild all 12 outfits (preserving 96 refined 2560px `mouth_*.png` sprites) and deploy into `Characters/Elaina/Clothing/`.

Verification plan:
- Quantified pixel audit on `私服` (V3 2560 vs native 1280: chin outline RGB/dark fraction, per-layer Laplacian sharpness, multi-step mipmap composite visual check).
- Full 12-outfit backup-vs-live schema parity audit (layer counts, `depth`, `blend_mode`, `visible`, 8 `mouth_variants`, zero missing PNGs, tracked `*.yaml` untouched).
- `npm --prefix elaina-rs/Web run build` (TypeScript + all gates + `vite build`).
- `cargo check --workspace --all-targets`, `cargo test -p elaina-core --lib renderer`, `cargo test -p elaina-tauri`.
- `node elaina-rs/scripts/check-doc-links.mjs`.
- `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb`.

Real-run & Startup sync plan:
- Sync SHA-256 verified `Startup/elaina-tauri-debug.exe` so the user can verify sharp full-body rendering at both default desktop `500px` and zoomed sizes.

Rollback/follow-up risks:
- Full `1280×1280` backup remains untouched under `scratch/backup_clothing_1280/` for instant rollback; mipmap offscreen canvases add ~33% (1/4 + 1/16) bitmap memory per active outfit and are explicitly cleared (`width = 1; height = 1`) on outfit switch and unmount.

### Phase 6.23 Results

Changed:
- **Stage A (Baseline restoration)**: Restored all 12 outfits cleanly from `scratch/backup_clothing_1280/` (`1280×1280` native lineart baseline) before executing Stage B.
- **Stage B.1 (Canvas 2D Mipmap Pipeline)**:
  - Added `elaina-rs/Web/src/components/MascotCanvas/MipmapCache.ts` (`selectMipLevel` + progressive 2× offscreen halving `MipmapCache` with explicit `.dispose()` cleanup), keeping every `ctx.drawImage` downscale ratio strictly within `[1.0×, 2.0×)`.
  - Wired `MipmapCache` into `elaina-rs/Web/src/components/MascotCanvas.tsx` for both layer draws and sprite mouth overlays, standardized initial `ctx.imageSmoothingQuality = "high"`, and disposed cached mipmaps on outfit change/unmount.
  - Added `selectMipLevel` invariant and pathological-input regression checks to `elaina-rs/Web/scripts/check-mascot-residency.mjs`.
- **Stage B.2 (V3 Lineart-Preserving `2560×2560` Rebuild & Merge)**:
  - Rebuilt all 12 outfits from pristine `1280×1280` backup via `scratch/fix_sr12_v3.py` on local RTX 4070 (`RealESRGAN_x4plus_anime_6B`), fixing V2's `alpha >= 210` outline wash-out by bleeding strictly from `alpha >= 12` exterior pixels, removing `binary_dilation` fringe expansion on LANCZOS-upscaled alpha, tuning face/eye `sr_blend=0.72` vs `0.85` on hair/clothing, writing valid `"depth"` on `topwear-behind`, and carrying forward all 96 refined `2560px` `mouth_*.png` sprites.
  - Merged all 12 V3 `2560×2560` outfits into `Characters/Elaina/Clothing/` with all tracked `*.yaml` untouched.

Verified:
- Quantitative & visual audit on `私服` (`scratch/verify_v3_sifu.py`, `cmp_v3_1280scale.png`, `cmp_v3_desktop500_mip.png`):
  - Chin outline (`20 < alpha < 200`): restored from V2's washed-out `RGB [170.0, 146.9, 140.1]` (`22.4%` dark) to `RGB [61.8, 49.4, 46.3]` (`100.0%` dark, matching native 1280's `100.0%` dark `[74.3, 60.2, 54.7]`).
  - 1280-scale per-layer Laplacian sharpness vs native 1280: `face 169.1%` (up from V2 `77.8%`), `front hair 215.0%`, `back hair 235.7%`, `eyelash-l/r 190.1%/146.3%`, `irides-l 177.6%`, `topwear 287.3%`, `bottomwear 237.2%`.
  - Simulated desktop `500px` mipmap render sharpness: `119.8%` of native `1280` with zero halo and zero dotted edge artifacts.
- Full 12-outfit V3 post-merge audit: `12/12` outfits verified `2560×2560`, exact layer count / name / `blend_mode` / `visible` parity with 1280 backup, `0` missing `depth`, `0` missing PNGs, `8/8` `mouth_variants` (`96/96` files).
- `npm --prefix elaina-rs/Web run build`: passed (`tsc`, all 14 gates including new mipmap selection tests with 0 debt, `vite build` in `3.21s`).
- `cargo check --workspace --all-targets`, `cargo test -p elaina-core --lib renderer`, `cargo test -p elaina-tauri`: all passed.
- `node elaina-rs/scripts/check-doc-links.mjs`: passed (`161 links in 37 files`).

Real-run result:
- Debug binary built (`54.8 MB`) and deployed; live desktop visual confirmation of sharp rendering at both default `500px` and zoomed sizes awaits user restart of `Startup/elaina-tauri-debug.exe`.

Startup sync result:
- `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb` succeeded and deployed SHA-256 verified `Startup/elaina-tauri-debug.exe` (`224853DD731C6F84B23049248184EA1E76D3E6BC45C2F7A8114BE11802D29B16`).

Problems encountered: none.
Remaining risks/follow-up: pristine `1280×1280` backup remains untouched under `scratch/backup_clothing_1280/` for instant rollback if needed.
Commit: `feat(phase-6.23): add MascotCanvas mipmap pyramid and deploy V3 lineart-preserving 2560px caches`

---

### Phase 6.24 Plan — Elaina Single-Character Canon, Official Settei & Multi-Reference Image Pipeline

Goal: Establish Elaina's single-character visual Settei (`Characters/Elaina/Settei/`), converge appearance/signature attire canon across `Characters/Elaina/Persona/elaina.yaml` and `Characters/Elaina/World/Canon/world_book.yaml`, add Elaina + world CSS design tokens to `elaina-rs/Web`, and wire multi-reference `/v1/images/edits` (with `/v1/images/generations` fallback) + Settei compilation into `elaina-core` (`infra/loader/settei.rs`, `infra/providers/image_generation.rs`, `service/performance/scene_visual.rs`, `service/agent/image_generation.rs`).

Implementation scope:
1. Official Assets (`Characters/Elaina/Settei/`):
   - Extract `elaina_official_color_mapping_card.png` and Elaina/World palette JSON from `elaina-official-settei-suite.zip`.
   - Download official open `majotabi.jp` visual assets (`c1.png`, `top-main/*/vis.jpg`, `top-main/*/chara-a.png`, `assets/story/*`), visually inspect via read-only `research` subagent, and assemble clean 5-slot Elaina + Kazumasa Uchio world backdrop sheets under `Characters/Elaina/Settei/refs/` alongside `SLOT_MANIFEST.md`.
   - Author `Characters/Elaina/Settei/settei.yaml` (`elaina.visual-settei.v4`) covering canonical `travel_robed` & `indoor_hatless_sleeveless` states plus 12 on-demand `desktop_skin_overlays` matching `Characters/Elaina/Clothing/wardrobe.yaml`, excluding non-Elaina characters.
2. Canon & Tokens:
   - Add `# 外貌与随身衣装` into `Characters/Elaina/Persona/elaina.yaml`.
   - Append `elaina_appearance_canon` and `elaina_signature_attire` into `Characters/Elaina/World/Canon/world_book.yaml` with globally unique case-insensitive triggers.
   - Add `elaina-rs/Web/src/styles/elaina_settei_tokens.css` imported by `elaina-rs/Web/src/index.css`.
3. Rust Integration (`elaina-core`):
   - `infra/providers/image_generation.rs`: add `ReferenceImageInput`, `edits_endpoint`, `generate_with_references`, `generate_primary_with_references` with `b64_json` + `url` download (`MAX_IMAGE_BYTES`) and HTTP `404`/`405`/`501` fallback to `/v1/images/generations`, plus shared response parsing.
   - `infra/loader/settei.rs` & `infra/loader/mod.rs`: implement `ElainaSetteiCompiler` with `try_load_from_root`, `try_load_default`, `compile_empty_backdrop`, pure-landscape guard (`纯风景`/`空镜`/`无人`/etc.), and dual-state + 12-skin routing.
   - `service/performance/scene_visual.rs`: store `runtime_root`, branch by `SceneVisualKind::{Background, EventCg}` & lighting when `Settei/settei.yaml` exists, falling back cleanly otherwise.
   - `service/agent/image_generation.rs`: add optional `wardrobe` input schema field and compile via `ElainaSetteiCompiler` + `generate_primary_with_references`.
4. Verification & Artifact:
   - Run `cargo test -p elaina-core --lib` for `settei`, `canonical_world_book`, `image_generation`, `scene_visual`, `character`, `cargo check --workspace --all-targets`, `npm --prefix elaina-rs/Web run build`, `check:docs`, `deploy-debug.ps1`, and present reviewable canon + visual artifact `elaina_canon_and_settei_spec.md`.

### Phase 6.24 Results

Status: Completed and verified (`Startup/elaina-tauri-debug.exe` deployed).

Files added/modified:
- Official Settei & Palettes:
  - `Characters/Elaina/Settei/settei.yaml` (`elaina.visual-settei.v4`: canonical `travel_robed` & `indoor_hatless_sleeveless`, 12 on-demand `desktop_skin_overlays` matching `wardrobe.yaml`, 15 Elaina swatches, `world_style_profile` for Kazumasa Uchio backdrops).
  - `Characters/Elaina/Settei/palettes/elaina_official_palette.json` (Elaina + world backdrop swatches only).
  - `Characters/Elaina/Settei/refs/{official_c2c_robed_standing.png,official_c2c_expressions.jpg,official_elaina_wardrobe_details.jpg,official_uchio_daylight_backdrop.jpg,official_uchio_twilight_backdrop.jpg,elaina_official_color_mapping_card.png,SLOT_MANIFEST.md}`.
- Canon & Frontend Tokens:
  - `Characters/Elaina/Persona/elaina.yaml` (added `# 外貌与随身衣装`).
  - `Characters/Elaina/World/Canon/world_book.yaml` (appended `elaina_appearance_canon` & `elaina_signature_attire`).
  - `elaina-rs/Web/src/styles/elaina_settei_tokens.css` imported in `elaina-rs/Web/src/index.css`.
- Rust Core (`elaina-core`):
  - `crates/core/src/infra/loader/{mod.rs,settei.rs}` (`ElainaSetteiCompiler`).
  - `crates/core/src/infra/providers/image_generation.rs` (`ReferenceImageInput`, `edits_endpoint`, `generate_with_references`, `generate_primary_with_references`, shared `parse_image_response`, HTTP `404`/`405`/`501` fallback to `/v1/images/generations`, and unit tests).
  - `crates/core/src/service/performance/scene_visual.rs` & `crates/core/src/service/agent/image_generation.rs`.

Verification results:
- `cargo test -p elaina-core --lib` (`settei`, `canonical_world_book`, `image_generation`, `scene_visual`, `character`) + `cargo check --workspace --all-targets`: exited `0`.
- `cmd /c "npm --prefix elaina-rs/Web run build"`: exited `0` (all protocol/boundary/UI gates including `check:core-boundaries` with `0` violations and `check:docs`).
- Startup sync result: `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb` succeeded and deployed SHA-256 verified `Startup/elaina-tauri-debug.exe` (`8825F00971A5248E1694E6F3132CBFAF31E7FBF80537CB06367CC92907493999`).

Problems encountered & resolved:
- `key.lighting` in `SceneCacheKey` is `String` rather than `Option<String>`; updated callsite to `Some(key.lighting.as_str())`.
- Multi-sheet visual QA (`research` subagent) caught a cliff carving in `top_main_1_vis.jpg` (`x~0.87..0.96`) and Fran adjacency in `top_main_5_chara_a.png`; tightened crop bounds and verified zero non-Elaina figures remain in final sheets.
Remaining risks/follow-up: multi-reference `/v1/images/edits` upload + 404 fallback was verified against a local TCP mock server; live upstream image gateway `/v1/images/edits` behavior awaits user runtime API key test.
Commit: `feat(stage-ui-settei): add Galgame/Theater stage, Wandering Witch UI, native TTS crate, and Elaina visual settei`

### Phase 6.25 Plan — Native ONNX TTS OOD Root-Cause Fix (Phase A) & Multi-Zone Companion Interactions, Spring Physics & Dynamic LLM Reactions (Phase B)

Status: Planned (2026-12-10).

Scope:
1. **Phase A — Native ONNX TTS OOD Root-Cause Fix (`crates/tts-native`, `crates/core`)**:
   - `crates/tts-native/src/jp_g2p.rs`: align pure-Rust Japanese G2P 100% with official Style-Bert-VITS2 2.7.0-JP-Extra (`normalizer.py` + `g2p.py` + `mora_list.py`): Japanese digit-to-kanji reading, `~`/`～`/`〜` -> `ー`, `…` -> `...`, exact punctuation preservation (`!`, `?`, `.`, `,`, `'`, `-`), morpheme-level `jpreprocess` `text_to_njd` -> `kata_to_phoneme_list` -> `handle_long` -> `align_tones`, and **per-morpheme `word2ph` alignment** (eliminating global uniform phoneme distribution misalignment); fix `e3` question detection.
   - `crates/tts-native/src/text_frontend.rs`: expand case-insensitive English-to-Katakana table and prevent splitting tiny `<4`-char orphan clauses that trigger VITS duration-predictor OOD stretching.
   - `crates/tts-native/src/ort_backend.rs`: encode DeBERTa over `clause.full_context_text` and slice target-clause hidden states; load multi-row `style_vectors.npy` safely; pass clamped mood-driven `prosody.sdp_ratio` (`0.15..0.45`), `noise_scale` (`0.45..0.68`), `noise_scale_w` (`0.65..0.85`), and `length_scale` (`0.80..1.28`) instead of hardcoded constants.
   - `crates/core/src/service/dialogue/prompt_contract.rs`: tighten Japanese `speech` TTS hygiene constraints (pure spoken Japanese, Katakana loanwords, no decorative `♪`/`♡`/mixed Chinese idioms/tiny 1–2 char beats) and remove unused `assistText` prompt bait.
2. **Phase B — Multi-Zone Companion Interactions, Physical Motion & Dynamic LLM Reactions (`crates/companion-stage`, `crates/tauri`, `Web/src`)**:
   - Expand native D3D11 (`MascotCanvas.tsx` `hitTestNativeMask`) and Web Canvas (`HitTestController.ts`) hit classification to 7 distinct zones (`head`, `cheek`, `chest`, `skirt`, `thigh`, `hand`, `foot`), add continuous hover/rub gesture detection + rolling per-zone combo escalation (`1`, `2`, `3+`), and forward live cursor gaze coordinates to the native D3D11 stage while hovering.
   - Add 7 zone-specific physical animations (`touch_head`, `touch_head_rub`, `touch_cheek`, `touch_chest`, `touch_skirt`, `touch_thigh`, `touch_hand`, `touch_foot`) with direct hair/skirt spring impulses, arm choreography, blush, and eye expressions across both `crates/companion-stage/src/motion.rs` and `Web/src/components/MascotCanvas/MotionController.ts`.
   - Remove the `head`/`body`-only filter in `Web/src/Service/useCompanionInteractions.ts`, rewrite `Web/src/dialogues.ts` with authentic Elaina personality lines across all 7 zones x familiarity bands x combo escalation (zero preachy customer-service tone, non-repeating rotation), and wire 0ms instant tactile feedback + debounced dynamic Lumos LLM touch responses (coalescing rapid clicks into combo context).
3. **Verification Commands**:
   - `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-tts-native`
   - `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-companion-stage`
   - `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-core --lib "service::dialogue"`
   - `npm --prefix elaina-rs/Web run build`
   - `pwsh -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb`
4. **Startup Sync Plan**: Deploy verified Debug build to `Startup/elaina-tauri-debug.exe` (`-NoRestart`); keep Release untouched.
5. **Rollback/Follow-up Risks**: Live audible voice quality of the fixed SBV2 G2P/DeBERTa alignment and visual feel of the 7-zone D3D11 physics await real-time user confirmation in the restarted Debug client.

### Phase 6.25 Results

Status: Completed, verified (including live CUDA ONNX synthesis smoke), and deployed to `Startup/elaina-tauri-debug.exe`.

Changed:
- **Phase A — Native ONNX TTS OOD Root-Cause Fix**:
  - `crates/tts-native/src/jp_g2p.rs`: implemented official Style-Bert-VITS2 2.7.0-JP-Extra parity (`normalizer.py` + `g2p.py` + `mora_list.py`) — Japanese digit/currency-to-kanji conversion, `~`/`～`/`〜` -> `ー`, `…` -> `...`, exact punctuation preservation (`! ? . , ' -`), `jpreprocess` `text_to_njd` -> `kata_to_phoneme_list` -> `handle_long_in_place` -> `align_tones`, **per-morpheme `word2ph` alignment** (eliminating global uniform DeBERTa-phoneme drift), fixed `parse_e3` question detection, and added `prepare_with_context`.
  - `crates/tts-native/src/text_frontend.rs`: expanded UTF-8-safe case-insensitive `EN_KATAKANA_MAP` (50 entries) and merged `<4`-char trailing fragments in `split_clauses_with_context` to prevent VITS duration-predictor OOD stretching.
  - `crates/tts-native/src/ort_backend.rs`: switched DeBERTa inference to `clause.full_context_text` with exact target-clause hidden-state slicing, loaded all `style_vectors.npy` rows (`load_style_vectors_npy`), and passed clamped mood-responsive prosody parameters (`sdp_ratio` `0.15..0.45`, `noise_scale` `0.45..0.68`, `noise_scale_w` `0.65..0.85`, `length_scale` `0.80..1.28`) instead of hardcoded constants.
  - `crates/core/src/service/dialogue/prompt_contract.rs`: tightened Japanese `speech` TTS hygiene rules and removed unused `assistText` prompt field.
- **Phase B — Multi-Zone Companion Interactions, Spring Physics & Dynamic LLM Reactions**:
  - `Web/src/components/MascotCanvas.tsx` & `HitTestController.ts`: expanded native D3D11 mask & Web Canvas hit zones to 7 distinct regions (`head`, `cheek`, `chest`, `skirt`, `thigh`, `hand`, `foot`) and added continuous hover rub/pet gesture detection (`head:rub`, `cheek:rub`, `hand:rub`) without interfering with drag.
  - `crates/companion-stage/src/motion.rs` & `Web/src/components/MascotCanvas/MotionController.ts`: added 7 zone-specific physical animations (`touch_head`, `touch_head_rub`, `touch_cheek`, `touch_chest`, `touch_skirt`, `touch_thigh`, `touch_hand`, `touch_foot`) with monotonic `#seq` re-trigger support and direct `hair_vel` / `skirt_vel` / `residual_blush` spring impulses.
  - `Web/src/dialogues.ts` & `Web/src/Service/useCompanionInteractions.ts`: removed the `head`/`body`-only filter, added per-zone rolling combo escalation (`1`/`2`/`3+`), rewrote all 7-zone × 4-band + combo fallback lines in authentic Elaina voice with TTS-friendly Japanese and non-repeating rotation, and wired 0ms instant physical reaction + 650ms debounced dynamic Lumos LLM touch replies (with 5s cooldown).

Verification results:
- `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-tts-native --features ort-runtime` — PASS (16/16 unit tests passed).
- `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-tts-native --features ort-runtime live_pure_rust_onnx_cuda_synthesis_smoke -- --ignored --nocapture` — PASS (real CUDA ONNX synthesis, warm `rtf=0.3973`, `493,544` bytes WAV).
- `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-companion-stage` — PASS (12/12 passed, including `zone_touch_motions_inject_distinct_spring_impulses_and_retrigger_with_nonce`).
- `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-core --lib "service::dialogue"` — PASS (62/62 passed).
- `npm --prefix elaina-rs/Web run build` (all 14 frontend gates + `tsc` + `vite build`) — PASS.
- `pwsh -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb` (`elaina-tts-native`, `elaina-companion-stage`, `elaina-core` 0 warnings, `54.0 MB`, SHA-256 `22440F9D649126E960A2B544B789DA92F7C1317AC5159E8F83743A2C9E99C965`) — PASS.
- Startup sync: `deployed` (`Startup/elaina-tauri-debug.exe` updated and SHA-256 verified; release `Startup/elaina-tauri.exe` unchanged).
- Remaining risks: Live audible perception of the fixed Japanese G2P/DeBERTa alignment and real-time feel of the 7-zone D3D11 physics + LLM touch banter remain for user confirmation after restarting Debug client.

### Phase 6.26 Plan — Pixel-Accurate Layer-Driven 7-Zone Semantic Hit Mask

Status: Planned (2026-12-10).

Problem (user-observed in live Debug client):
- Clicking Elaina's plaid skirt on `学院私服` (`bottomwear` sits at `v = 0.32..0.54` across full-body 7.5-head anime proportions) triggered `"cheek"` because `hitTestNativeMask` / `semanticPartFromPoint` used bust-style hardcoded thresholds (`v < 0.33 => cheek`, `0.51..0.68 => skirt`) instead of actual rendered PSD layer geometry.

Change:
1. `crates/companion-stage/src/mask.rs`: rasterize a 1-byte-per-pixel semantic part buffer alongside `AlphaMask::from_outfit` using painter's-order PSD layer semantics (`head`, `cheek`, `chest`, `skirt`, `thigh`, `hand`, `foot`), preventing dangling hair strands below `face_rect` from stealing chest/skirt hits; export `normalized_hit_part_rects(grid_rows)` (`[u0, v0, u1, v1, part_code]`) and calibrate fallback full-body proportions (`0.11 / 0.19 / 0.33 / 0.56 / 0.85`).
2. `crates/companion-stage/src/embedded.rs`, `crates/tauri/src/native_stage.rs`, `Web/src/Service/commandBus.ts`: include optional `hit_part_rects` alongside `hit_rects` on outfit-revision sync replies (zero per-frame overhead).
3. `Web/src/components/MascotCanvas.tsx` & `HitTestController.ts`: resolve native hit-test and hover-rub zones from exact `hit_part_rects` (with calibrated full-body fallback), and fix Web Canvas `triggerPartAtClientPoint` so exact layer hit takes precedence over bounding-box fallback.
4. Verification: Rust `elaina-companion-stage` tests (including real multi-layer `学院私服`-proportioned 7-zone test), `npm --prefix elaina-rs/Web run build`, `deploy-debug.ps1 -NoRestart -SkipWeb`, and `check:docs`.

### Phase 6.26 Results

Status: Completed, verified, and deployed to `Startup/elaina-tauri-debug.exe`.

Changed:
- `crates/companion-stage/src/mask.rs`: added per-pixel painter's-order `parts: Vec<u8>` semantic rasterization (`head`, `cheek`, `chest`, `skirt`, `thigh`, `hand`, `foot`) in `AlphaMask::from_outfit` using real PSD layer geometry + chin cutoff so dangling hair locks don't steal chest/skirt hits; exported `normalized_hit_part_rects(grid_rows)` (`[u0, v0, u1, v1, part_code]`); calibrated fallback full-body proportions (`0.11 / 0.19 / 0.33 / 0.56 / 0.85`); added multi-layer `layer_driven_semantic_mask_identifies_all_seven_zones_accurately` unit test.
- `crates/companion-stage/src/embedded.rs`, `crates/tauri/src/native_stage.rs`, `Web/src/Service/commandBus.ts`: added optional `hit_part_rects` to outfit-revision sync replies (zero per-frame overhead).
- `Web/src/components/MascotCanvas.tsx` & `Web/src/components/MascotCanvas/HitTestController.ts`: resolved native D3D11 click & hover-rub zones from exact `hit_part_rects` (with calibrated full-body fallback), and prioritized exact PSD layer hits over bounding-box fallback in Web Canvas mode.

Verification results:
- `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-companion-stage` — PASS (13/13 passed).
- `npm --prefix elaina-rs/Web run build` (all 14 frontend gates + `tsc` + `vite build`) — PASS.
- `pwsh -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb` (`54.0 MB`, SHA-256 `4CBCD38B5DC4D74AE139E4587D033757BC53C2A47F74B5591F878AE6E2779802`) — PASS.
- Startup sync: `deployed` (`Startup/elaina-tauri-debug.exe` updated and SHA-256 verified; release `Startup/elaina-tauri.exe` unchanged).
- Remaining risks: Live click feel across all 12 outfits awaits confirmation in the restarted Debug client.

### Phase 6.27 Plan — Touch Fast-Lane (Tool-Free Dynamic Replies), Continuous Living Physics & Rule-Based English-to-Katakana Fallback

Status: Planned (2026-12-10).

Scope:
1. **Item 1 — Tool-Free Touch Fast-Lane & Eliminate Cooldown Hardcoded Clobber (`Web/src/Service/useCompanionInteractions.ts`)**:
   - Pass `turnContext: { origin: "direct", tool_policy: { allowed_capabilities: [], max_tool_calls: 0 } }` on companion touch prompts so `chat_runner::run_agent_loop` skips the 16-tool planning round-trip (~650-800ms saved) and streams the reply directly.
   - Shrink touch LLM cooldown from `5000ms` to `1800ms` and coalescing debounce from `650ms` to `420ms`.
   - When a model route is configured (`isModelRouteEnabled(reason_primary)`) and the user pokes again during cooldown or while a reply is already streaming, **never overwrite the active bubble or interrupt speech with hardcoded `dialogues.ts` fallback lines** — only re-trigger 0ms physical springs, blush, and combo count; reserve `dialogues.ts` fallback strictly for offline / unconfigured-model mode.
2. **Item 2 — Continuous Living Physics & Post-Touch Lingering Posture (`crates/companion-stage/src/{motion.rs,embedded.rs}`)**:
   - **Cursor-velocity micro-breeze**: compute native cursor velocity inside `embedded.rs` (zero JS IPC) and call `motion.apply_cursor_brush(vx, vy, norm_v)` so sweeping the mouse across hair (`v < 0.34`) or skirt (`0.30..0.60`) gently perturbs `hair_vel` and `skirt_vel`.
   - **Window drag inertia & landing settle**: track `stage_hwnd` origin velocity `(dx/dt, dy/dt)` in `embedded.rs` and call `motion.apply_drag_velocity(vx, vy)` to drive inertial hair/skirt swing, body tilt, and subtle landing crouch settle on release.
   - **Post-touch lingering posture (`TouchAfterglow`)**: sustain a smoothly decaying 7-second emotional posture after tactile interactions (`ShyGuarded` after chest/skirt/thigh with gaze aversion, closer arms, blush & shy tilt; `PoutySulking` after cheek pokes; `WarmContent` after head/rub/hand with soft smile & warm lean) instead of snapping back to neutral idle after 1.2s.
3. **Item 4 — Rule-Based Unknown English / Acronym-to-Katakana Fallback (`crates/tts-native/src/text_frontend.rs`)**:
   - Keep exact `EN_KATAKANA_MAP` overrides first, then transcode any remaining `[A-Za-z]{2,}` Latin token deterministically (all-caps 2-4 letter acronyms spelled out letter-by-letter; regular words mapped via digraph/vowel/consonant Katakana rules) so unknown English words never pass raw ASCII into `jpreprocess` / SBV2 G2P as OOD.
4. **Verification**: `cargo test -p elaina-tts-native --features ort-runtime`, `cargo test -p elaina-companion-stage`, `npm --prefix elaina-rs/Web run build`, `deploy-debug.ps1 -NoRestart -SkipWeb`, and `npm --prefix elaina-rs/Web run check:docs`.

### Phase 6.27 Results

Status: Completed, verified, and deployed to `Startup/elaina-tauri-debug.exe`.

Changed:
- **Item 1 — Tool-Free Touch Fast-Lane & No Cooldown Hardcoded Clobber (`Web/src/Service/useCompanionInteractions.ts`)**:
  - Attached `turnContext: { origin: "direct", tool_policy: { allowed_capabilities: [], max_tool_calls: 0 } }` to touch interaction prompts so `chat_runner::run_agent_loop` skips the 16-tool planner round-trip and streams replies directly.
  - Tightened touch debounce (`650ms` -> `420ms`) and cooldown (`5000ms` -> `1800ms`).
  - Restricted local `dialogues.ts` bubble/speech fallback strictly to `!hasConfiguredLlm` (offline / unconfigured route) so rapid clicks during cooldown or active streaming only trigger 0ms physical springs/blush and never overwrite an active LLM reply.
- **Item 2 — Continuous Living Physics & Post-Touch Lingering Posture (`crates/companion-stage/src/{motion.rs,embedded.rs}`)**:
  - Added `TouchAfterglow` (`ShyGuarded`, `PoutySulking`, `WarmContent`, 6–7.5s smooth cubic ease-out decay) in `StageMotion` for sustained gaze aversion, blush floor, shy arm guard, pout, or warm smile after tactile interactions.
  - Added `apply_cursor_brush(vx, vy, norm_v)` and `apply_drag_velocity(vx, vy, dt)` (inertial body/head sway, hair & skirt velocity coupling, and soft landing crouch settle upon drag release), driven directly from Win32 `GetCursorPos` + stage origin deltas inside `embedded.rs` with zero JS IPC.
  - Added `living_physics_supports_cursor_brush_drag_inertia_and_post_touch_afterglow` unit test.
- **Item 4 — Rule-Based Unknown English & Acronym-to-Katakana Fallback (`crates/tts-native/src/text_frontend.rs`)**:
  - Added `english_word_to_katakana` (acronyms + plural `s` spelled out letter-by-letter + English grapheme/digraph/CV-syllable Katakana rules) as deterministic fallback after `EN_KATAKANA_MAP`, ensuring zero raw ASCII Latin tokens reach OpenJTalk / Style-Bert-VITS2.

Verification results:
- `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-tts-native --features ort-runtime` — PASS (16/16 passed).
- `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-companion-stage` — PASS (14/14 passed).
- `npm --prefix elaina-rs/Web run build` (all 14 frontend gates + `tsc` + `vite build`) — PASS.
- `pwsh -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb` (`54.0 MB`, SHA-256 `0595FB06A8DFA3402742C1B730B608550AEEE5E7CF10FEB1D1194613964967E7`) — PASS.
- Startup sync: `deployed` (`Startup/elaina-tauri-debug.exe` updated and SHA-256 verified; release `Startup/elaina-tauri.exe` unchanged).
- Remaining risks: Live visual feel of drag inertia, cursor breeze sensitivity, and tool-free touch reply latency await confirmation in the restarted Debug client.

### Phase 6.28 Plan — Fix Silent TTS Drop on Multi-Touch/Hover-Rub & Stuck Speech Bubble Auto-Hide

Status: Planned (2026-12-11).

Root Causes (verified from live screenshot + `Data/tts_cache/elaina_rs_8ba7329ef26c818a.wav` + source trace):
1. `Web/src/Service/useCompanionInteractions.ts`: `handlePartClick` unconditionally called `audio.beginPlaybackIntent()` (which calls `stopAudio("replacement")` and bumps `intentEpoch`) on EVERY click and hover-rub (`cheek:rub`/`head:rub`), even when in cooldown or while the previous dynamic LLM reply's TTS was actively synthesizing. When the synthesized WAV arrived, `useCompanionAudio.processQueue` rejected it (`intentEpoch` mismatch) and silently dropped audio playback; simultaneously `completeIncrementalPlayback` returned early on `!isPlaybackIntentCurrent`, leaving `statusText` stuck and preventing bubble auto-hide.
2. `Web/src/Service/useCompanionPresentation.ts` & `useCompanionSpeechBubbles.ts`: `"companion-pointer-left"` / `"blur"` cleared `windowHovered` and `controlBarHovered`, but did NOT clear `bubbleHoveredRef` in `useCompanionSpeechBubbles`. Moving the pointer off `SpeechBubble` quickly before WebView2 fired `mouseleave` left `bubbleHoveredRef = true` permanently, deferring `armBubbleHideTimer` indefinitely.

Fix:
1. `Web/src/Service/useCompanionInteractions.ts`: remove unconditional `audio.beginPlaybackIntent()` from top of `handlePartClick`; only invoke it in the offline `!hasConfiguredLlm` branch (`submitUserPrompt` already owns playback intent for new LLM turns).
2. `Web/src/Service/useCompanionEventBridge.ts`: in `completeIncrementalPlayback`, if an incremental batch finishes after its `intentEpoch` was superseded while no newer turn is streaming, still release `activeSpeechOperationIdRef`, restore `statusText = "ready"`, and schedule bubble hide so bubbles can never wedge.
3. `Web/src/Service/useCompanionPresentation.ts` & `Web/src/App.tsx`: invoke `onPointerLeft` (`speechBubbles.setBubbleHovered(false)`) whenever `"companion-pointer-left"` or window `"blur"` fires so click-through transitions can never leave `bubbleHoveredRef` stuck `true`.
4. Verification: `npm --prefix elaina-rs/Web run build` (all 14 gates incl. `check-companion-speech-ownership.mjs` + `check-speech-playback-lifecycle.mjs`), `deploy-debug.ps1 -NoRestart -SkipWeb`, and `check:docs`.

### Phase 6.28 Results

Status: Completed, verified, and deployed to `Startup/elaina-tauri-debug.exe`.

Changed:
- `Web/src/Service/useCompanionInteractions.ts`: removed unconditional `audio.beginPlaybackIntent()` at the top of `handlePartClick` (kept strictly in the offline `!hasConfiguredLlm` branch) so follow-up taps or hover-rubs (`cheek:rub`/`head:rub`/`hand:rub`) during TTS synthesis never bump `intentEpoch` and silently drop the arriving WAV.
- `Web/src/Service/useCompanionEventBridge.ts`: hardened `completeIncrementalPlayback` so even if a playback intent was superseded while no newer stream took over, `activeSpeechOperationIdRef` is cleared, `statusText` returns to `"ready"`, and `scheduleBubbleHide()` arms reliably.
- `Web/src/Service/useCompanionSpeechBubbles.ts`: subscribed to `"companion-pointer-left"` and `"blur"` (SSR-guarded) to clear `bubbleHoveredRef` whenever the transparent overlay restores click-through without firing DOM `mouseleave`.

Verification:
- `npm --prefix elaina-rs/Web run build` (all 14 gates incl. `check-speech-playback-lifecycle.mjs` + `check-companion-speech-ownership.mjs`, `tsc`, `vite build`) — PASS.
- `pwsh -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb` (`55.5 MB`, SHA-256 `F681927931AB120384568D9840C6D86D9BF81AFB960007910EC477A0E13C6F93`, synced to `Startup/elaina-tauri-debug.exe`) — PASS.
- Startup sync: `deployed`.

### Phase 6.29 Plan — Auto-Hide Companion Behind Settings/Theater & Live Preview on Wardrobe Tab

Status: Planned (2026-12-11).

Problem:
- Opening Settings ("星象仪") frequently got occluded or click-blocked by the Elaina companion window + native D3D11 `stage_hwnd` overlay due to: (1) async frontend-only `setAlwaysOnTop(false)` racing with `open_window`, (2) tray opens bypassing frontend layer coordination, and (3) the 125Hz click-through loop capturing mouse events inside overlapping regions of Settings.

Design (User-chosen Plan B + Wardrobe live preview):
1. **Rust-Owned Companion Modal Visibility (`crates/tauri/src/window_manager.rs`)**:
   - Add pure state predicate `should_hide_companion_for_state(settings_open, theater_open, wardrobe_preview_active)` (`theater_open || (settings_open && !wardrobe_preview_active)`).
   - Immediately hide `main` (which automatically hides D3D11 `stage_hwnd` and drops its render thread to 0 FPS via `IsWindowVisible(owner_hwnd)`) whenever `settings` or `theater` opens—before the modal window even appears—and restore `main` (with configured `always_on_top`) when both close, without waking low-memory sleep.
   - Track `companion_hidden_for_modal` and `wardrobe_preview_active` so switching to the `wardrobe` tab inside Settings temporarily reveals `main` (demoted to `always_on_top(false)`, with Settings re-focused above it) for live outfit preview, and hides it again when switching to any other Settings tab.
2. **Wardrobe Preview Event & Click-Through Modal Guard (`crates/tauri/src/lib.rs`, `Web/src/App.tsx`)**:
   - Listen for `"settings-wardrobe-preview"` in `crates/tauri/src/lib.rs` and forward to `WindowManager::set_wardrobe_preview_active`.
   - Emit `"settings-wardrobe-preview"` (`{ active: settingsPanel.settingsTab === "wardrobe" }`) from `SettingsWindow` in `Web/src/App.tsx`.
   - In the 125Hz click-through loop (`crates/tauri/src/lib.rs`), sleep cleanly while `main` is hidden and treat cursor positions inside visible `"settings"` / `"provider_setup"` / `"theater"` bounds as non-hit so even during live Wardrobe preview, `main` can never intercept a click inside Settings.

Verification:
- `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-tauri --lib` (incl. new unit tests for `should_hide_companion_for_state`)
- `npm --prefix elaina-rs/Web run build` (all 14 gates incl. `check-window-shell.mjs` & `check-protocol-boundary.mjs`)
- `pwsh -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb` & `check:docs`

### Phase 6.29 Results

Status: Completed, verified, and deployed to `Startup/elaina-tauri-debug.exe`.

Changed:
- `crates/tauri/src/window_manager.rs`: added `should_hide_companion_for_state(settings_open, theater_open, wardrobe_preview_active)`, `sync_companion_visibility_with`, and `set_wardrobe_preview_active`. Opening `settings` or `theater` immediately hides `main` (which automatically hides D3D11 `stage_hwnd` and drops its render loop to 0 FPS); switching to the `wardrobe` tab temporarily shows `main` demoted (`always_on_top(false)`) with Settings re-focused above it for live outfit preview; closing Settings/Theater restores `main` and its configured `always_on_top` (without waking low-memory sleep).
- `crates/tauri/src/lib.rs`: subscribed to `"settings-wardrobe-preview"` events forwarding to `WindowManager::set_wardrobe_preview_active`; skipped 125Hz hit-test polling while `main` is hidden; guarded hit-testing so cursor positions over visible `settings` / `provider_setup` / `theater` windows always keep `main` click-through even during live Wardrobe preview.
- `Web/src/App.tsx`: emitted `"settings-wardrobe-preview"` from `SettingsWindow` whenever `settingsPanel.settingsTab === "wardrobe"` (and `{ active: false }` on leave/unmount).

Verification:
- `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-tauri --lib` — PASS (30/30 passed, incl. `companion_hides_for_settings_and_theater_except_during_wardrobe_preview`).
- `npm --prefix elaina-rs/Web run build` (all 14 gates incl. `check-window-shell.mjs` & `check-protocol-boundary.mjs`, `tsc`, `vite build`) — PASS.
- `pwsh -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb` (`55.2 MB`, SHA-256 `CC491E7FDC7E6CDE9B5E1DF0C1EDE54D9AD7E78EB9E68E2CD8309D38132AE90B`, synced to `Startup/elaina-tauri-debug.exe`) — PASS.
- Startup sync: `deployed`.

### Phase 6.30 Plan — Fix Companion Interaction Freeze (Self-Healing Native D3D11 Hit-Test + Maximize-Safe In-Place Modal Restore + Non-Wiping `MascotCanvas` Geometry Sync)

Status: Planned (2026-12-11).

Root Causes (reproduced & verified):
1. **`MascotCanvas` Wiped `renderer.mascot` Hit Regions on Modal Hide (`Web/src/components/MascotCanvas.tsx`)**: The native-stage geometry `useEffect` included `renderActive` in its dependency array and ran cleanup `syncRenderObject("renderer.mascot", false, 10, null, [])` whenever `CompanionStage` was hidden (`settingsWindowOpen || theaterWindowOpen`) or `IntersectionObserver` flickered; on restore, `"companion-restored"` could fire before DOM un-hid (`rect = 0×0`), leaving `renderer.mascot` permanently at 0 hit regions while D3D11 Elaina reappeared and played Win32-cursor animations.
2. **Maximized Window Morph Without `unmaximize()`/`maximize()` (`crates/tauri/src/window_manager.rs`, `Web/src/Service/useFreeWindowSize.ts`)**: Companion `main` runs maximized on desktop; morphing to `1120×780`/`1280×760` without `unmaximize()` and restoring without `maximize()` could corrupt Windows maximized geometry and caused `useFreeWindowSize`'s `resize` listener to delete `elaina_desktop_layout` from `localStorage`.
3. **Fragile JS-Only Hit-Test Dependency (`crates/companion-stage/src/embedded.rs`, `crates/tauri/src/{native_stage.rs,lib.rs}`)**: Even when Rust itself is rendering D3D11 Elaina on screen with exact `AlphaMask` `hit_rects`, the 125Hz click-through loop depended solely on JS round-tripping `renderer.mascot` regions back to Rust.

Changes:
1. **Self-Healing Native D3D11 Hit-Test in Rust (`crates/companion-stage/src/embedded.rs`, `crates/tauri/src/{native_stage.rs,lib.rs}`)**:
   - Track `stage_screen_rect: Option<(i32, i32, u32, u32)>` in `SharedControl` (set when `stage_hwnd` is shown/positioned, cleared when hidden) and implement `EmbeddedNativeStage::hit_test_screen_point(cx, cy)` using exact letterboxed `hit_rects`.
   - Expose `NativeStageBridge::hit_test_screen_point(cx, cy)` and OR it into the 125Hz click-through `hit` check in `lib.rs` (plus reset `last_ignore = None` on exit from `in_place_modal_open`).
2. **Maximize-Safe In-Place Modal Morph (`crates/tauri/src/window_manager.rs`, `Web/src/Service/useFreeWindowSize.ts`)**:
   - Record `was_maximized` in `SavedMainGeometry`; call `main.unmaximize()` before morphing to Settings/Theater and `main.maximize()` when restoring a maximized companion window.
   - Guard `useFreeWindowSize.ts` against saving modal window dimensions when `"in-place-modal-changed"` marks a modal open.
3. **Non-Wiping `MascotCanvas` Geometry Sync (`Web/src/components/MascotCanvas.tsx`, `Web/src/App.tsx`)**:
   - Remove `renderActive` from the native-stage geometry `useEffect` dependency array so transient hides never wipe `renderer.mascot`.
   - Subscribe to `"companion-restored"` / `"in-place-modal-changed"` inside the geometry effect to invalidate `nativeLastRectRef` and force `pushNativeGeometry(true)` across `rAF -> rAF` + `180ms` + `500ms`.
   - Replace `display: contents` wrapper in `App.tsx` with `absolute inset-0 pointer-events-none`.

Verification:
- `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-companion-stage` (incl. `hit_test_screen_point` unit test)
- `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-tauri --lib`
- `npm --prefix elaina-rs/Web run build` (all 14 gates + `tsc` + `vite build`)
- Deploy `Startup/elaina-tauri-debug.exe` and run live DPI-aware cursor hover probe confirming `WS_EX_TRANSPARENT = false` and `44×44` StarBrooch badge sync.

### Phase 6.30 Results

Status: Completed, verified (including live DPI-aware hover/click-through probe on deployed `Startup/elaina-tauri-debug.exe`), and deployed.

Changed & Measured:
1. **Self-Healing Native D3D11 Hit-Test (`crates/companion-stage/src/embedded.rs`, `crates/tauri/src/{native_stage.rs,lib.rs}`)**:
   - Tracked live `stage_screen_rect: Option<(i32, i32, u32, u32)>` on `SharedControl` and implemented `EmbeddedNativeStage::hit_test_screen_point` / `hit_test_normalized_letterbox` + `NativeStageBridge::hit_test_screen_point`.
   - Wired `NativeStageBridge::hit_test_screen_point(cx, cy)` as a self-healing hit-test authority in the 125Hz click-through loop alongside `cached_hit_sources`, and reset `last_ignore` / `capture` on exit from `in_place_modal_open`.
2. **Maximize-Safe In-Place Modal Morph (`crates/tauri/src/window_manager.rs`, `Web/src/Service/useFreeWindowSize.ts`)**:
   - Recorded `was_maximized` in `SavedMainGeometry`; called `main.unmaximize()` before morphing to Settings/Theater and `main.maximize()` when restoring a maximized companion window.
   - Guarded `useFreeWindowSize.ts` against saving modal dimensions via `"in-place-modal-changed"` listener.
3. **Non-Wiping `MascotCanvas` Geometry Sync (`Web/src/components/MascotCanvas.tsx`, `Web/src/App.tsx`)**:
   - Removed `renderActive` from the native-stage geometry `useEffect` dependency array so hiding/showing `CompanionStage` never wipes `renderer.mascot` hit regions; added multi-tick (`rAF->rAF`, `180ms`, `500ms`) forced geometry re-sync on `"companion-restored"` and `"in-place-modal-changed"` (`open: false`).
   - Replaced `display: contents` wrapper in `App.tsx` with `absolute inset-0 pointer-events-none`.

Verification:
- `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-companion-stage` — PASS (15/15 passed, incl. `screen_hit_test_matches_letterboxed_silhouette_and_rejects_transparent_margins`).
- `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-tauri --lib` — PASS (31/31 passed).
- `npm --prefix elaina-rs/Web run build` (all 14 gates + `tsc` + `vite build`) — PASS.
- `pwsh -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb` (`55.2 MB`, SHA-256 `A10B28015BC1E7EF266C42D3FF03A3A8E7E25A627DEB8736DEF9095BD767CD2D`, synced to `Startup/elaina-tauri-debug.exe`) — PASS.
- Live DPI-aware probe against `Startup/elaina-tauri-debug.exe`: `Blank(100,100) trans=True`, 5/5 Elaina body points (`frac=0.12..0.88`) `trans=False`, `ExitBlank(100,100) trans=True`, `Elaina.exe` resident Working Set **`38.6 MB`** — PASS.
- Startup sync: `deployed`.

### Phase 6.31 Plan — Classic (`经典`) Layered Outfit Integration, Cache-v3 Skin Discovery, and Full-Eye `eye_variants` Rendering

Status: Planned (2026-12-11).

Scope & Root Causes:
1. **Cache-v3-Only Skin Discovery (`crates/core/src/infra/loader/paths.rs`)**: `list_available_skins()` previously required a physical `*.psd` file inside `Characters/Elaina/Clothing/<dir>/`, even though runtime PSD parsing was removed and outfits load strictly from `<dir>_cache_v3/model_layout.json`. Extend `list_available_skins()` to discover outfit folders that have either `<dir>.psd` or `<dir>_cache_v3/model_layout.json` (emitting the canonical `Clothing/<dir>/<dir>.psd` path).
2. **`iris` Eye-Layer Classification & Full-Eye `eye_variants` Compositing (`crates/companion-stage/src/{layout.rs,motion.rs}`, `Web/src/components/MascotCanvas.tsx`)**:
   - Include `"iris"` in `is_eye` (excluding `"eyebrow"`) so separate highlight layers (`iris_highlight-*` / `irides_highlight-*`) participate in blink fade and eye-variant hiding.
   - Support full-eye composite `eye_variants` sprites (eyelash + sclera + iris, e.g. `jitome`, `starry`, `avert`, `closed_smug`) without double-eyelash ghosting or aspect-ratio stretching: when an outfit provides a loaded `eye_variants` sprite for the active mood, swap the `is_eyelash` layer to that sprite centered at its natural trimmed scale (suppressing blink squash on `closed_smug`) and hide `is_eye_white` / `is_iris` (`alpha = 0`). Outfits without `eye_variants` preserve existing behavior unchanged.
3. **Classic (`经典`) Outfit Asset Conversion & Registration (`Characters/Elaina/Clothing/经典/`, `Characters/Elaina/Clothing/wardrobe.yaml`)**:
   - Convert the 48-layer Ash Witch package (`Elaina_Witch_cache_v3.zip`) into `Characters/Elaina/Clothing/经典/经典_cache_v3/` with compliant `model_layout.json` (`model_name`, `filename`, string `mouth_variants`, `{left,right}` `eye_variants`), flipped to Elaina's character-perspective `L/R` convention (`viewer_right_is_l` so shoulder pivots and asymmetric expressions align), and `irides_highlight-l/r` naming.
   - Add `Characters/Elaina/Clothing/经典/skin_lore.yaml` and register `id: classic` (`display_name: 经典`) in `Characters/Elaina/Clothing/wardrobe.yaml`.

Compatibility & Risk:
- Cross-platform: all path discovery uses `Path` / `PathBuf` relative helpers with zero hard-coded paths or OS-specific APIs.
- Regression risk: existing 12 outfits have `eye_variants: None` and keep identical rendering; `list_available_skins()` deduplicates per folder so existing `.psd` + `_cache_v3` outfits still appear once.

Verification Plan:
- `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-core` (incl. cache-v3-only `list_available_skins` test and `wardrobe.yaml` loader test)
- `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-companion-stage` (incl. `iris_highlight` classification, full-eye `eye_variants` compositing/hiding, and real `经典_cache_v3` `load_outfit` + `AlphaMask` test)
- `npm --prefix elaina-rs/Web run build` (all gates + `tsc` + `vite build`)
- `npm --prefix elaina-rs/Web run check:docs`
- `pwsh -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb` to sync `Startup/elaina-tauri-debug.exe`
- Note: subjective visual/animation quality of `经典` in the live desktop window remains to be verified visually by the user.

### Phase 6.31 Results

Status: Completed, verified (Rust unit & real-asset load tests, Web 14-gate build, docs link check, offline multi-expression composite check), and deployed to `Startup/elaina-tauri-debug.exe`.

Changed:
- `Characters/Elaina/Clothing/经典/经典_cache_v3/` (untracked local asset): converted 48 layers + 8 `mouth_variants` + 4×2 `eye_variants` + `src_img.png` from `Elaina_Witch_cache_v3.zip` into compliant `model_layout.json` (`model_name: "经典"`, `filename`, string `mouth_variants`, `{left,right}` `eye_variants`, character-perspective `L/R` swap matching `motion.rs` shoulder pivots, `irides_highlight-l/r`).
- `Characters/Elaina/Clothing/经典/skin_lore.yaml` & `Characters/Elaina/Clothing/wardrobe.yaml`: registered `id: classic` (`display_name: 经典`, `model_path: Characters/Elaina/Clothing/经典/经典.psd`).
- `crates/core/src/infra/loader/paths.rs`: extended `list_available_skins()` via `list_available_skins_in()` to discover cache-v3-only outfit directories (`<dir>_cache_v3/model_layout.json`) without duplicates or requiring a raw `.psd` file.
- `crates/companion-stage/src/{layout.rs,motion.rs}` & `Web/src/components/MascotCanvas.tsx`: added `"iris"` to `is_eye` (excluding `"eyebrow"`); upgraded `eye_variants` compositing so full-eye variant sprites swap onto `is_eyelash` at natural trimmed aspect ratio (suppressing blink squash on `closed_smug`) while hiding `is_eye_white` and `is_iris` (`alpha = 0`), leaving outfits without `eye_variants` unchanged.

Verification:
- `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-companion-stage` — PASS (17/17 passed, incl. `full_eye_variants_swap_eyelash_and_hide_sclera_and_iris_without_ghosting` and real-asset `loads_classic_outfit_with_mouth_and_eye_variants_when_present` covering 48 layers, 8 mouth variants, 8 eye variants, and `AlphaMask` hit/part rects).
- `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-core paths::tests` — PASS (3/3 passed, incl. `list_available_skins_discovers_cache_v3_only_outfits_without_duplicates`).
- `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-core renderer::` — PASS (8/8 passed) and `character::tests` — PASS (1/1 passed).
- `npm --prefix elaina-rs/Web run build` (all 14 gates + `tsc` + `vite build`) & `npm --prefix elaina-rs/Web run check:docs` (172 links in 46 files) — PASS.
- `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb` (`55.3 MB`, SHA-256 `43EAA17251BBFC21A0F145357D7DC38938D3CCDC7728F40694474B91005CCBFB`) — PASS.
- Offline 4-expression composite check (`Normal`, `jitome + pout`, `starry + a`, `closed_smug + smile`) rendered cleanly from the converted `经典_cache_v3/model_layout.json` with zero double-eyelash ghosting or L/R inversion.
- Startup sync: `deployed`.
- Remaining visual check: live desktop D3D11 animation motion (arm/hair/skirt sway and real-time blink/expression transitions) awaits user inspection in the running app; uncommitted in worktree alongside prior changes.

### Phase 6.31 Follow-up Plan — Cache-v3-Only Skin Validation Across Settings, Outfit Profile, and Agent `change_skin`

Status: Planned (2026-12-11).

Root Cause (reproduced by user switching to `经典` in Wardrobe):
- Switching to `经典` failed with `Skin asset does not exist: elaina/Clothing/经典/经典.psd` because three backend call sites still required a physical `.psd` file on disk instead of accepting `<stem>_cache_v3/model_layout.json`:
  1. `crates/core/src/runtime/settings/config.rs` (`validate_skin_asset`)
  2. `crates/core/src/infra/loader/outfit_profile.rs` (`resolve_skin_dir_for_character_at`, `resolve_skin_dir_at`)
  3. `crates/core/src/service/agent/tools.rs` (`change_skin` candidate enumeration)

Changes:
- Accept either the `.psd` file OR `<stem>_cache_v3/model_layout.json` in all three sites, add unit tests covering cache-v3-only skin validation and `load_outfit_profile_for_character("Elaina", "Clothing/经典/经典.psd")`, re-run `cargo test -p elaina-core`, and redeploy `Startup/elaina-tauri-debug.exe`.

### Phase 6.31 Follow-up Results

Status: Completed, verified, and deployed (`Startup/elaina-tauri-debug.exe`).

Verification:
- `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-core outfit_profile::tests` — PASS (incl. `test_cache_v3_only_outfit_resolves_without_psd_file`).
- `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-core runtime::settings::config::tests` — PASS (incl. `validate_skin_asset_accepts_cache_v3_only_skin_without_raw_psd`).
- `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-core service::agent::tools::tests` — PASS (3/3 passed).
- `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb` (`55.3 MB`, SHA-256 `890AE2EBEBD718260DEB22C6F7A4DB6BEDE769781BC3E7DB47AC864911948232`) — PASS.
- Startup sync: `deployed`.

### Phase 6.32 Plan — Mirror `WS_EX_TOPMOST` Promotion on Native D3D11 Stage & Hot-Reload Existing `cache_v3` on Refresh

Status: Planned (2026-12-11).

Root Causes (reproduced in user screenshots):
1. **D3D11 Stage Buried Behind Normal Windows While WebView2 Overlay Stays On Top (`crates/companion-stage/src/embedded.rs`)**:
   - `run_embedded_stage_loop()` demoted `stage_hwnd` to `HWND_NOTOPMOST` when `!owner_topmost && stage_topmost` (e.g., when Settings/Wardrobe demotes `main`), and created `stage_hwnd` without `WS_EX_TOPMOST`, but had **no symmetric `owner_topmost && !stage_topmost` promotion via `HWND_TOPMOST`**.
   - On Windows, `SetWindowPos(non_topmost, topmost_owner)` does NOT promote a non-topmost window into the topmost Z-band; it only places it at the top of the non-topmost band. As soon as the user focused another app (such as Antigravity), that app jumped above `stage_hwnd` and hid Elaina while topmost `owner_hwnd` (speech bubble + StarBrooch) remained visible above it.
2. **Legacy Cache Refresh Button Error on Pre-Exported `cache_v3` Outfits (`crates/core/src/renderer/resource.rs`)**:
   - `regenerate_psd_cache_for_character()` rejected `force = true` with `Runtime Python PSD conversion has been removed...` even when `<stem>_cache_v3/model_layout.json` was already present and valid on disk, preventing the Wardrobe refresh button from hot-reloading disk `cache_v3` assets.

Changes:
- `crates/companion-stage/src/embedded.rs`: import `HWND_TOPMOST`; promote `stage_hwnd` to `HWND_TOPMOST` whenever `owner_topmost && !stage_topmost` before gluing it immediately beneath `owner_hwnd` via `SetWindowPos(stage_hwnd, Some(owner_hwnd), ...)`.
- `crates/core/src/renderer/resource.rs`: when `<stem>_cache_v3/model_layout.json` exists on disk, allow `regenerate_psd_cache_for_character()` to succeed so `wardrobe_refresh_cache` reloads the on-disk `cache_v3` layout cleanly (returning `Unsupported` only when no pre-exported cache exists).
- Verification: `cargo test -p elaina-companion-stage`, `cargo test -p elaina-core renderer::`, and `deploy-debug.ps1 -NoRestart -SkipWeb`.

### Phase 6.32 Results

Status: Completed, verified, and deployed (`Startup/elaina-tauri-debug.exe`).

Verification:
- `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-companion-stage` — PASS (17/17 passed).
- `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-core renderer::` — PASS (8/8 passed, 2 local timing fixtures ignored).
- `npm --prefix elaina-rs/Web run check:docs` — PASS (172 links in 46 files).
- `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb` (`55.3 MB`, SHA-256 `E0ADFF9CB56585754CFA72811CC95A64BA41A6937EE79219DE8A7A26FADF9389`) — PASS.
- Startup sync: `deployed`.
- Remaining visual check: confirm in live desktop session that focusing Antigravity or other windows no longer covers the D3D11 character stage after closing Settings/Wardrobe.
