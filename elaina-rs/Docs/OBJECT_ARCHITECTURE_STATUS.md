# Object Architecture Status

## Current Version

`object-architecture-v5.8.0`

This page records current release-relevant truth. Historical version-by-version
notes are preserved in
[OBJECT_ARCHITECTURE_STATUS_HISTORY.md](./archive/OBJECT_ARCHITECTURE_STATUS_HISTORY.md).

## Verification Records

The full-project snapshots below are historical, beginning on 2026-06-15; their
counts and artifact hashes do not describe the current checkout. Recent scoped
configuration, provider and settings verification is recorded in
[Structure and Configuration Refactoring](./reference/CORE_INTERNAL_BOUNDARY_STANDARD.md#structure-and-configuration-refactoring-2026-09-24).
Documentation/configuration retirement is recorded in
[Documentation Governance](./programs/DOCUMENTATION_GOVERNANCE_PLAN.md#update-record-retired-documentation-and-configuration-2026-09-24).

### Historical Full-Project Baselines (2026-06-15 and V6.1)

- `npm run build`: passed, including protocol, window-shell, speech lifecycle,
  release, Linux compatibility, and core-boundary gates.
- `cargo fmt --check`: passed.
- `cargo check --workspace`: passed.
- `cargo test -p elaina-core`: 417 passed, 7 ignored.
- `cargo test --workspace`: passed, including 2 Tauri tests.
- Debug and release Tauri builds: passed.
- Exact release executable remained alive through a 60-second process sample
  at approximately 34.6 MB working set; production LifeState stayed unchanged.
- Startup release artifact matched source SHA-256
  `47DA42BE159E2537221CBD472AD327F12626F509A85A55A4DFB198D9F972C75F`.
- Native settings clicking was not executed because the user explicitly
  prohibited Computer Use. The same flows passed through the governed
  protocol acceptance smoke.
- V6.1 Authoritative Werewolf verification passed the frontend release build,
  workspace check, 11 focused Werewolf tests, 163 Activity tests, deterministic
  restart/migration runtime coverage, debug/release builds, and Startup hash
  synchronization. Full workspace tests remain at 788 passed, 1 pre-existing
  unrelated TTS `Instant` overflow failure, and 7 ignored.

## Current Architecture

### Object Runtime

- `AppRuntime::dispatch` is the governed command boundary.
- Object events carry correlation, operation status, and terminal outcomes.
- Capability execution remains registration-, policy-, and audit-driven.
- Runtime, domain, engine, service, interface, infra, renderer, and plugin
  ownership follow
  [CORE_INTERNAL_BOUNDARY_STANDARD.md](./reference/CORE_INTERNAL_BOUNDARY_STANDARD.md).

### Life OS

- `v5.1.0` introduced emotion and drive maturity with **Expression Advice** for
  mood, expression, motion, voice tone, and dialogue style.
- **v5.4 Relationship Evolution Engine** persists intimacy, trust, shared
  experience, milestones, and phases through `close_friend` and `intimate`.
- **v5.5 Autonomous Intention Engine** generates bounded LifeIntents and applies
  proactive-mode policy; **Focus/Quiet** suppress non-critical intentions.
- Daily rhythm, internal monologue, narrative, environment awareness, and
  relationship state co-tick under the Lumos engine.
- Deterministic 30-day evidence passed all 11 invariants with stable hash
  `0471A88E8B7EB78D`.
- Protocol acceptance passed environment permission, truthful/idempotent
  ForceTick, diary retry visibility, LifeIntent terminal history, restart
  persistence, and confirmed ResetState.
- Lumos v5 is complete and preserved in
  [V5_ROADMAP.md](./archive/V5_ROADMAP.md).
- The active product route is
  [V6_ROADMAP.md](./programs/V6_ROADMAP.md): V6.0 Activity Runtime Foundation
  and V6.1 Authoritative Werewolf Cartridge are complete. V6.2 Authoritative
  TRPG And Content Runtime is the next milestone. Stardust Activity adds a
  discrete-event LLM game framework, governed Activity runtime, native
  prompt/packaging, and game cartridge system without replacing Lumos.
- Lumos and Stardust now have separate backend ownership, execution, model/persona
  settings and cancellation lifecycles. Lumos owns daily Life/relationship/memory
  effects; the single Stardust platform owns Conversation and Activity.
- Active RP business modules, modes, contracts and loaders are retired. Saved
  conversation content/settings migrate offline into Stardust with verified
  backups; the runtime reads only the Stardust format. Windows debug Startup
  synchronization and exact-artifact background acceptance passed; see the
  [V6 ownership result](./programs/V6_ROADMAP.md#implementation-result-record--2026-10-01).

### Coding Agents And Control Surfaces

- Coding-agent sessions use adapter boundaries, isolated worktrees, persisted
  session state, approval records, and governed runtime capabilities.
- PC-side orchestration is implemented.
- Remaining work is MCP server extraction, stronger isolation, mobile
  productization, pairing/event transport, and external social-channel smoke.
- **[V7 Agent Runtime](./programs/V7_AGENT_RUNTIME_PLAN.md)** — parallel platform
  track for unified agent loop, new capabilities (execute_command, execute_code,
  write_file, agent_memory), task planning, and sub-agent delegation. The shared
  agent runtime is active; the plan records implementation and follow-on work.

### Speech And Multimodal

- The active TTS contract uses explicit provider/model identity, activation
  probes, synthesis validation, turn correlation, and late-result rejection.
- Current supported product engines are tracked by their formal IDs:
  `Style-Bert-VITS2-JPEXTRA` and `GPT-SoVITS-V2ProPlus`.
- TTS desktop acceptance remains open where native UI interaction or live
  provider availability was blocked.
- ASR uses explicit transcript fields and routes completed transcription
  through the normal user-prompt path.

### Platform Compatibility

- The `linux_compatibility` phase is integrated into the release gate.
- Production paths derive from project-root discovery, platform directories, or
  persisted configuration rather than drive-specific defaults.
- Windows is the currently verified desktop runtime.
- Linux packaging and packaged launch acceptance remain release-checklist work.

## Active Programs

| Program | Remaining purpose |
|---|---|
| [ARCHITECTURE_RELIABILITY_EXECUTION_PLAN.md](./programs/ARCHITECTURE_RELIABILITY_EXECUTION_PLAN.md) | Configuration protection, typed tool outcomes, persistence recovery, memory consistency and delivery verification. |
| [AGENT_CAPABILITY_HINT_OVER_CHARACTER_PLAN.md](./programs/AGENT_CAPABILITY_HINT_OVER_CHARACTER_PLAN.md) | Runtime event-shape and visual acceptance for capability hints. |
| [AGENT_CAPABILITY_RUNTIME_FIX_PLAN.md](./programs/AGENT_CAPABILITY_RUNTIME_FIX_PLAN.md) | Close capability execution and dialogue/TTS runtime acceptance. |
| [ASR_VOICE_INPUT_FIX_PLAN.md](./programs/ASR_VOICE_INPUT_FIX_PLAN.md) | Complete real microphone acceptance. |
| [BROWSING_SEARCH_WEATHER_INTEGRATION_PLAN.md](./programs/BROWSING_SEARCH_WEATHER_INTEGRATION_PLAN.md) | Implement config-backed search and weather routing. |
| [CODING_AGENT_ORCHESTRATION_PLAN.md](./programs/CODING_AGENT_ORCHESTRATION_PLAN.md) | MCP extraction and stronger session isolation. |
| [DOCUMENTATION_GOVERNANCE_PLAN.md](./programs/DOCUMENTATION_GOVERNANCE_PLAN.md) | Own documentation lifecycle and enforcement. |
| [GPT_SOVITS_SPEECH_GENERATION_PIPELINE_REPAIR_PLAN.md](./programs/GPT_SOVITS_SPEECH_GENERATION_PIPELINE_REPAIR_PLAN.md) | Complete remaining multilingual GPT-SoVITS phases. |
| [MOBILE_APP_CONTROL_PLANE_PLAN.md](./programs/MOBILE_APP_CONTROL_PLANE_PLAN.md) | Build pairing, event transport, and a dedicated mobile client. |
| [MOVE_INTIMACY_MOOD_TO_COMPANION_TAB_PLAN.md](./programs/MOVE_INTIMACY_MOOD_TO_COMPANION_TAB_PLAN.md) | Pending UI relocation. |
| [MEMORY_FOOTPRINT_AND_PERFORMANCE_PLAN.md](./programs/MEMORY_FOOTPRINT_AND_PERFORMANCE_PLAN.md) | Reduce the default resident footprint and finish measured resource/cost controls; unused legacy degradation configuration has been removed. |
| [MODEL_CATALOG_SYNC_PLAN.md](./programs/MODEL_CATALOG_SYNC_PLAN.md) | One persisted provider model catalog shared by the Providers and Models surfaces. |
| [PSD_EXPRESSION_ANIMATION_PLAN.md](./programs/PSD_EXPRESSION_ANIMATION_PLAN.md) | Improve expression and idle animation for the active PSD-based Web Canvas renderer. |
| [SETTINGS_PRODUCTIZATION_EXECUTION_PLAN.md](./programs/SETTINGS_PRODUCTIZATION_EXECUTION_PLAN.md) | Continue settings information architecture and product polish. |
| [SOCIAL_ACCOUNT_AGENT_PLAN.md](./programs/SOCIAL_ACCOUNT_AGENT_PLAN.md) | Complete external QQ/social credential smoke and productization. |
| [STARDUST_WORKBENCH_ROADMAP.md](./programs/STARDUST_WORKBENCH_ROADMAP.md) | Main product route (2026-10-05) from 0.2.0 to 1.0.0: PostgreSQL Workbench storage, conversation core, MCP tools, Coding Hub, knowledge retrieval, daily-use acceptance. |
| [TTS_PIPELINE_REPAIR_AND_ACCEPTANCE_PLAN.md](./programs/TTS_PIPELINE_REPAIR_AND_ACCEPTANCE_PLAN.md) | Own the still-open end-to-end TTS acceptance matrix. |
| [V6_ROADMAP.md](./programs/V6_ROADMAP.md) | Activities paused 2026-10-05 after V6.2 slice 2; Workbench work continues in STARDUST_WORKBENCH_ROADMAP.md. Archived during the 0.2.0 cleanup. |

## Known Release Risks

- V6.1 exact native process launch and manual renderer clicking remain
  unverified because the environment rejected GUI-process escalation after its
  approval usage limit was reached.
- The frontend main JavaScript chunk remains approximately 778 KB.
- CodeGraph structural reads were healthy during V6.1 implementation.
- Windows incremental compilation falls back from hard links to copies.
- Linux packaged artifact and launch verification remain incomplete.

## Historical Records

- [Native renderer experiment](./archive/NATIVE_REALTIME_RENDERER_EXECUTION_PLAN.md)
  and [generation retirement](./archive/OBSOLETE_GENERATION_RETIREMENT_PLAN.md)
  preserve the shelved work and its removal; Web Canvas is the sole renderer.

- [OBJECT_ARCHITECTURE_STATUS_HISTORY.md](./archive/OBJECT_ARCHITECTURE_STATUS_HISTORY.md)
  preserves the previous long-form status chronology.
- [V3_TRANSITION_FRAMEWORK.md](./archive/V3_TRANSITION_FRAMEWORK.md) and
  [V3_RELEASE_EVIDENCE.md](./archive/V3_RELEASE_EVIDENCE.md) preserve the v3
  transition.
- [V4_ROADMAP.md](./archive/V4_ROADMAP.md) preserves the closed v4 route.
- [V5_ROADMAP.md](./archive/V5_ROADMAP.md) preserves the completed Lumos release
  route and evidence.
- [LUMOS_RELIABILITY_AND_V58_COMPLETION_PLAN.md](./archive/LUMOS_RELIABILITY_AND_V58_COMPLETION_PLAN.md)
  preserves the V5 reliability and release execution record.
- Completed one-off fixes and superseded plans are indexed by
  [archive/README.md](./archive/README.md).

## File Organization Guidelines

Split files by responsibility, dependency direction, and testability rather
than line count alone. Files over 800 lines require investigation, not automatic
splitting. Preserve cohesive orchestration when extraction would create a more
fragile cross-module contract.
