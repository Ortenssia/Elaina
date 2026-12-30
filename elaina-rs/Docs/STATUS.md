# Status

Current release truth: version, module state, active programs, paused work,
backlog and known risks. Keep this page short; history belongs in `archive/`.

## Version

- The product version is defined once, in `elaina-rs/Cargo.toml`
  (`[workspace.package] version`). Both crates inherit it, the Tauri app reads
  it from the crate, and `Web/package.json` must match (release gate).
- Release notes: [CHANGELOG.md](../../CHANGELOG.md). Each release is tagged
  `vX.Y.Z`.
- From `1.0.0`, SemVer governs product releases (`MAJOR.MINOR.PATCH`). The
  active redesign and release route is defined in
  [BREATHING_COMPANION_REDESIGN_PLAN.md](./programs/BREATHING_COMPANION_REDESIGN_PLAN.md)
  and [PORTABLE_DISTRIBUTION_AND_SQLITE_PLAN.md](./programs/PORTABLE_DISTRIBUTION_AND_SQLITE_PLAN.md).
- The former `object-architecture-vX` marker and V3-V7 route numbers are
  retired; they remain in archived records and in older reference text.

## Modules

| Module | State | Owning route or reference |
|---|---|---|
| Breathing Companion & VN Theater (Lumos v2 + unified StageBeat core + Multimodal VN RP) | Active main line (`1.0.0` shipped) | [BREATHING_COMPANION_REDESIGN_PLAN.md](./programs/BREATHING_COMPANION_REDESIGN_PLAN.md), [THEATER_ARCHITECTURE.md](./reference/THEATER_ARCHITECTURE.md) |
| Lumos (desktop companion: life simulation, dialogue, memory, speech) | Active | [LIFE_OS_TECHNICAL.md](./reference/LIFE_OS_TECHNICAL.md) |
| Agent Runtime (shared tool loop) | Maintenance | [archive/V7_AGENT_RUNTIME_PLAN.md](./archive/V7_AGENT_RUNTIME_PLAN.md) |
| Stardust Workbench & Activities (Werewolf, Thorn Ruins, Coding Hub) | Retired (removed in Redesign Phase 1A–1C; legacy DB tables preserved untouched) | [archive/STARDUST_WORKBENCH_ROADMAP.md](./archive/STARDUST_WORKBENCH_ROADMAP.md), [archive/V6_ROADMAP.md](./archive/V6_ROADMAP.md) |

Platform: Windows is the verified desktop runtime. Linux compatibility rules
remain in force ([LINUX_COMPATIBILITY_PLAN.md](./reference/LINUX_COMPATIBILITY_PLAN.md));
packaging and packaged launch on Linux and macOS are paused.

## Active Programs

This table is the authoritative list. A plan not listed here is historical.

| Program | Purpose |
|---|---|
| [THEATER_DUAL_TRACK_CONVERGENCE_PLAN.md](./programs/THEATER_DUAL_TRACK_CONVERGENCE_PLAN.md) | Phases 1–3 dual-track infrastructure convergence beneath TavernCompat & Grimoire (Completed): single `--th-*` token layer, in-stage portal root & z-index ladder, unified chrome primitives, and shared Markdown/paragraph/selection core. |
| [THEATER_ILLUSTRATED_NOVEL_MODE_PLAN.md](./programs/THEATER_ILLUSTRATED_NOVEL_MODE_PLAN.md) | Pure-frontend Illustrated Novel Reading Mode v1: alternating desktop float-wrapped illustrations, wide banner/spread layouts, 7 theme-adaptive frame styles + auto genre matching, CLS-safe aspect reservation, and 1-click pure-text toggle. |
| [THEATER_EPISODIC_CONTINUITY_PLAN.md](./programs/THEATER_EPISODIC_CONTINUITY_PLAN.md) | Phase 5.2 (5.2A–5.2C): character subject/perspective binding & contamination firewall, zero-LLM branch-local episodic/directive tracking, pinned scene constraints, `@D1` continuity cues, tier RAG, dossier staleness/monotonicity guards, and Inspector memory audit. |
| [THEATER_AUDIT_REMEDIATION_PLAN.md](./programs/THEATER_AUDIT_REMEDIATION_PLAN.md) | Completed audit remediation & polish tracks (Tracks 1–25 across Docs, Rust, Web, CI/Android, sidecar cancel/breaker, Phase 5.1 closure, MVU/Markdown/toolbar polish) alongside completed Consciousness Increments A–I (Batch A+B, sidecar routing/framing, composer history), Android one-scan sync + remote PC TTS, and Pre-Release Performance Optimization Sprint. |
| [BREATHING_COMPANION_REDESIGN_PLAN.md](./programs/BREATHING_COMPANION_REDESIGN_PLAN.md) | Main product route (Phases 0–6.32 completed & history archived): pure desktop companion + unified StageBeat/voice/visual core + Multimodal VN RP Theater. |
| [THEATER_GOVERNANCE_AND_LIGHTWEIGHT_PLAN.md](./programs/THEATER_GOVERNANCE_AND_LIGHTWEIGHT_PLAN.md) | Theater performance baseline, IPC lightweighting, story-tree indexing, cross-platform sandbox consolidation, and Codex/Window architecture governance (Steps 1–9 completed; history archived). |
| [THEATER_PRESET_WORLDBOOK_CODEX_PLAN.md](./programs/THEATER_PRESET_WORLDBOOK_CODEX_PLAN.md) | SillyTavern-compatible Theater presets, multi-turn prompt stack (`@D` depth & prefill), standalone/card Worldbooks, CBS macros, regex scripts, branch memory/RAG, Codex UI, and Updates Center (Phases 1–47 history archived). |
| [THEATER_TAVERN_DYNAMIC_STAGE_PLAN.md](./programs/THEATER_TAVERN_DYNAMIC_STAGE_PLAN.md) | Protocol-only Tavern Card V2/V3/`.charx` compatibility and dynamic stage contract (historical wave log archived). |
| [THEATER_TAVERN_COMPAT_RUNTIME_PLAN.md](./programs/THEATER_TAVERN_COMPAT_RUNTIME_PLAN.md) | Performance-bounded dual-pipeline Theater rendering (`Grimoire` vs `TavernCompat`), isolated `elaina-sandbox` protocol with lazy local vendor runtimes, standardized `TavernBridge` RPC + worldbook/floor/variable CRUD, and ST `SlashEngine`. |
| [THEATER_SPRESET_AND_TAVERN_HELPER_RUNTIME_PLAN.md](./programs/THEATER_SPRESET_AND_TAVERN_HELPER_RUNTIME_PLAN.md) | Isolated V8 sandbox runtime for SillyTavern preset extensions (`SPreset` Phase 1 shipped; preset-level `TavernHelper` Phase 2 deferred). |
| [THEATER_CONSCIOUSNESS_PLAN.md](./programs/THEATER_CONSCIOUSNESS_PLAN.md) | Character continuity, actor-targeted lorebook grounding, unified visibility scope, opt-in four-part `living_mind_four` `MindJournal`, and offstage autonomous agendas (Increments A–D implemented; Increment E live eval pending). |
| [THEATER_WORLD_SYSTEM_PLAN.md](./programs/THEATER_WORLD_SYSTEM_PLAN.md) | Bounded world inference (W0–W2d implemented) and Phase 5 branch-aware resource/agreement settlement design. |
| [THEATER_ANDROID_AND_SYNC_PLAN.md](./programs/THEATER_ANDROID_AND_SYNC_PLAN.md) | Standalone offline Android Theater (Tauri v2 mobile, zero mobile TTS), conflict-free story-tree bidirectional sync (LAN/Tailscale + WebDAV), mobile responsive shell, and GitHub Actions APK pipeline. |
| [COMPANION_RP_ARCHITECTURE_FLATTENING_PLAN.md](./programs/COMPANION_RP_ARCHITECTURE_FLATTENING_PLAN.md) | Five-stage refactoring to converge the codebase strictly on Emotional Companion and VN RP Theater and flatten legacy OS/protocol layers. |
| [PERFORMANCE_OPTIMIZATION_AND_RENDERER_PLAN.md](./programs/PERFORMANCE_OPTIMIZATION_AND_RENDERER_PLAN.md) | Cross-stack performance, memory, bundle/binary size, and code-efficiency optimization (Waves 1–4) plus Mascot renderer evolution (WebGL2 vs native `wgpu` + DirectComposition). |
| [CODE_ABLATION_PLAN.md](./programs/CODE_ABLATION_PLAN.md) | Verified passes of first-party code reduction and zero-Python runtime cleanup. |
| [DOCUMENTATION_GOVERNANCE_PLAN.md](./programs/DOCUMENTATION_GOVERNANCE_PLAN.md) | Documentation structure and governance lifecycle rules. |
| [MODEL_CATALOG_SYNC_PLAN.md](./programs/MODEL_CATALOG_SYNC_PLAN.md) | Single persisted provider model catalog across settings and Theater model pickers. |
| [BROWSING_SEARCH_WEATHER_INTEGRATION_PLAN.md](./programs/BROWSING_SEARCH_WEATHER_INTEGRATION_PLAN.md) | Config-backed search and weather routing for Lumos. |
| [GRIMOIRE_SETTINGS_AND_SPLASH_REDESIGN_PLAN.md](./programs/GRIMOIRE_SETTINGS_AND_SPLASH_REDESIGN_PLAN.md) | Sunlit cotton-rag parchment Grimoire redesign for `LoadingScreen` and `SettingsPanel` with canonical Elaina lineart and props. |
| [CHARACTER_ASSET_TUNING_PLAN.md](./programs/CHARACTER_ASSET_TUNING_PLAN.md) | Running record of character voice and skin tuning. |
| [AVATAR_RIG_V4_REFACTOR_PLAN.md](./programs/AVATAR_RIG_V4_REFACTOR_PLAN.md) | Strong-contract `Avatars/` directory refactor, unified Rig manifest (`CHARACTER_RIG_SPEC.md`), shared FK skeleton, partitioned cloth soft-mesh, and zero-lag lip-sync. |
| [AVATAR_WORKSHOP_PLAN.md](./programs/AVATAR_WORKSHOP_PLAN.md) | Wardrobe one-click `.elaina-avatar.zip` package importer (`elaina-core` + `Web`) and standalone cross-platform Grimoire Atelier (`Workshop/`). |
| [PORTABLE_DISTRIBUTION_AND_SQLITE_PLAN.md](./programs/PORTABLE_DISTRIBUTION_AND_SQLITE_PLAN.md) | Path decoupling (read-only resources vs writable user data), zero-config embedded SQLite memory backend alongside PostgreSQL, and installer/asset-pack distribution. |

## Now And Next

- **Released (`1.0.0`, 2026-12-12)**: First formal Windows NSIS
  installer release with bundled original `casual` (`私服`) 41-layer +
  16-expression-variant avatar, zero-config embedded SQLite, 3-step Grimoire
  Setup Wizard, clean Text-Only default with pluggable OpenAI `/audio/speech`
  or single-directory `Voice/Engines/ElainaNative/` ONNX voice packs, native
  D3D11 companion stage, and full SillyTavern-compatible Multimodal VN RP
  Theater (`《妮可冒险谭》`).
- **Previous Release**: `0.2.0`, documentation and version cleanup (2026-10-05).
- **Done on main, releases deferred by the user**: Workbench 0.3.0
  foundation (PostgreSQL storage, module registry, design system, coding
  detached from the companion), 0.4.0 conversation core (topics, message
  tree and branches, `@` models, search and palette, usage, shortcuts) and
  0.5.0 tools (tool calls in chat, approvals and grants, plugin and MCP tool
  sources, per-turn tool choice; the Agent workspace merged into chat) and
  0.6.0 Coding Hub (tasks run by external coding agents in their own
  worktrees, four pinned presets and custom ACP plugins, the Hub view in
  place of the Code workspace, hub tools with a conductor assistant,
  companion notices) and 0.7.0 knowledge (hybrid keyword and local E5
  retrieval, background indexing with visible progress, citations that
  open their source), and 0.8.0 polish (backup archives, confirmed empty-target
  restore, optional schedules and retention, shared shortcut status, Quick Ask
  with independent topics and reliable Workbench handoff).
- **Code ablation**: eleven passes (15 batches) are complete; Batches 13–15 (plus Wave 1 dead UI wrapper cleanup) removed `Data/*.html` prototypes, `social-connector/`, Social Account & Mobile Control Plane (`axum`), post-Stardust dead modules, and all 5 runtime Python subprocess paths (local E5 worker, runtime PSD→PNG conversion, managed local Python TTS servers/mode-probes/exporters), reducing first-party source/prototypes by `~20,500` lines (`elaina-core --lib` at `0` warnings, `0` runtime Python spawns) while keeping remote APIs and native ONNX (`elaina-tts-native`) intact.
  See the [ablation record](./programs/CODE_ABLATION_PLAN.md).
- **Next**: Complete live interactive acceptance of [THEATER_CONSCIOUSNESS_PLAN.md](./programs/THEATER_CONSCIOUSNESS_PLAN.md) Increments H–I (Batch A+B four-domain semantics, sidecar routing/multi-turn framing, composer history) and on-device Android APK testing ([THEATER_ANDROID_AND_SYNC_PLAN.md](./programs/THEATER_ANDROID_AND_SYNC_PLAN.md)), followed by Consciousness Batches C–E (typed Event confirmation, directed per-target Eros, and blind live evaluation).

## Paused

Archived plans with remaining work. Resume by moving the plan back to
`programs/` with a new planning record.

- [V6_ROADMAP.md](./archive/V6_ROADMAP.md): Stardust Activities: TRPG natural-language actions and dynamic content, rooms, SillyTavern import (former V6.2-V6.5).
- [V61_LLM_PARTICIPANT_QUALITY_PLAN.md](./archive/V61_LLM_PARTICIPANT_QUALITY_PLAN.md): Werewolf LLM participant quality.
- [V7_AGENT_RUNTIME_PLAN.md](./archive/V7_AGENT_RUNTIME_PLAN.md): Agent Runtime: process execution registration pending process-tree containment evidence; planning and delegation follow-ups.
- [PROACTIVE_PERCEPTION_AND_TOPIC_RESEARCH_PLAN.md](./archive/PROACTIVE_PERCEPTION_AND_TOPIC_RESEARCH_PLAN.md): Lumos proactive perception: product steps after backend steps 1-3.
- [MOBILE_APP_CONTROL_PLANE_PLAN.md](./archive/MOBILE_APP_CONTROL_PLANE_PLAN.md): Pairing, event transport and a mobile client.
- [SOCIAL_ACCOUNT_AGENT_PLAN.md](./archive/SOCIAL_ACCOUNT_AGENT_PLAN.md): External QQ/social credential smoke and productization.
- [GPT_SOVITS_SPEECH_GENERATION_PIPELINE_REPAIR_PLAN.md](./archive/GPT_SOVITS_SPEECH_GENERATION_PIPELINE_REPAIR_PLAN.md): Remaining multilingual GPT-SoVITS phases.
- [TTS_PIPELINE_REPAIR_AND_ACCEPTANCE_PLAN.md](./archive/TTS_PIPELINE_REPAIR_AND_ACCEPTANCE_PLAN.md): End-to-end TTS acceptance matrix.
- [ASR_VOICE_INPUT_FIX_PLAN.md](./archive/ASR_VOICE_INPUT_FIX_PLAN.md): Real microphone acceptance.
- [AGENT_CAPABILITY_HINT_OVER_CHARACTER_PLAN.md](./archive/AGENT_CAPABILITY_HINT_OVER_CHARACTER_PLAN.md): Runtime event-shape and visual acceptance for capability hints.
- [AGENT_CAPABILITY_RUNTIME_FIX_PLAN.md](./archive/AGENT_CAPABILITY_RUNTIME_FIX_PLAN.md): Capability execution and dialogue/TTS runtime acceptance.
- [ARCHITECTURE_RELIABILITY_EXECUTION_PLAN.md](./archive/ARCHITECTURE_RELIABILITY_EXECUTION_PLAN.md): Configuration protection, typed tool outcomes, persistence recovery, delivery verification follow-ups.
- [MEMORY_FOOTPRINT_AND_PERFORMANCE_PLAN.md](./archive/MEMORY_FOOTPRINT_AND_PERFORMANCE_PLAN.md): Default resident footprint and measured resource/cost controls.
- [MOVE_INTIMACY_MOOD_TO_COMPANION_TAB_PLAN.md](./archive/MOVE_INTIMACY_MOOD_TO_COMPANION_TAB_PLAN.md): Relocate intimacy and mood UI to the companion tab.
- [SETTINGS_PRODUCTIZATION_EXECUTION_PLAN.md](./archive/SETTINGS_PRODUCTIZATION_EXECUTION_PLAN.md): Companion settings information architecture and polish.

## Backlog

Open items from archived plans that are not on the current route.

- [DIARY_ARTIFACT_FORMAT_REPAIR_PLAN.md](./archive/DIARY_ARTIFACT_FORMAT_REPAIR_PLAN.md): The planned diary artifact format repair was never implemented.
- [LUMOS_MODEL_ROLES_PLAN.md](./archive/LUMOS_MODEL_ROLES_PLAN.md): Steps 2-3: live-first queue for background roles; per-role latency and failure metrics.
- [LUMOS_STATUS_BAR_REFRESH_PLAN.md](./archive/LUMOS_STATUS_BAR_REFRESH_PLAN.md): Visual acceptance by the user.
- [HOT_PATH_COMPLEXITY_REDUCTION_PLAN.md](./archive/HOT_PATH_COMPLEXITY_REDUCTION_PLAN.md): Windows real-run acceptance.
- [WEB_DEAD_CODE_CLEANUP_PLAN.md](./archive/WEB_DEAD_CODE_CLEANUP_PLAN.md): Wire `check:knip` into the build gate.
- [POSTGRESQL_PERSISTENCE_AND_CHARACTER_LAYOUT_PLAN.md](./archive/POSTGRESQL_PERSISTENCE_AND_CHARACTER_LAYOUT_PLAN.md): Final repository audit.

## Known Risks

- Visual layout, animation quality, audible output and live-provider quality
  are judged by the user; background verification does not prove them.
- In `Web/dist/assets/`, the lazy `TheaterWindow-*.js` main chunk is about 1,013 kB (317 kB gzip) after splitting 8 conditional panels/drawers into lazy chunks; further Theater performance governance is tracked in
  [THEATER_GOVERNANCE_AND_LIGHTWEIGHT_PLAN.md](./programs/THEATER_GOVERNANCE_AND_LIGHTWEIGHT_PLAN.md).
- All remaining Playwright rendered checks share
  `Web/scripts/lib/playwright-browser.mjs`; pure-Node Theater unit and contract checks are wired and active in `Web/package.json` (`npm run build` / `check:theater-unit`) alongside `npm run check:theater-compat`.
- Windows incremental compilation falls back from hard links to copies on the
  repository volume.
- Headless Edge prints no DOM while its own update waits for a restart; run
  the rendered checks with `ELAINA_TEST_BROWSER` set to another Chromium
  build (for example the installed Chrome).

## History

- [archive/README.md](./archive/README.md) indexes archived plans and release
  evidence.
- [archive/OBJECT_ARCHITECTURE_STATUS_HISTORY.md](./archive/OBJECT_ARCHITECTURE_STATUS_HISTORY.md)
  preserves the previous long-form status pages, including the last
  pre-0.2.0 verification baselines.
