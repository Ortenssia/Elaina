# Object Architecture Status

## Current Version

`object-architecture-v5.8.0`

This page records current release-relevant truth. Historical version-by-version
notes are preserved in
[OBJECT_ARCHITECTURE_STATUS_HISTORY.md](./archive/OBJECT_ARCHITECTURE_STATUS_HISTORY.md).

## Verified Baseline

Latest full project-health verification: 2026-06-11.

- `npm run build`: passed, including protocol, window-shell, speech lifecycle,
  release, Linux compatibility, and core-boundary gates.
- `cargo fmt --check`: passed.
- `cargo check --workspace`: passed.
- `cargo test -p elaina-core`: 389 passed, 7 ignored.
- `cargo test --workspace`: passed, including 2 Tauri tests.
- Debug and release Tauri builds: passed.
- Release executable remained alive and responsive beyond 60 seconds.
- Startup release/debug artifacts matched their source SHA-256 hashes.
- Native settings interaction remains unverified because the Computer Use
  plugin could not initialize.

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
- Current Life OS direction remains in
  [V5_ROADMAP.md](./programs/V5_ROADMAP.md).

### Coding Agents And Control Surfaces

- Coding-agent sessions use adapter boundaries, isolated worktrees, persisted
  session state, approval records, and governed runtime capabilities.
- PC-side orchestration is implemented.
- Remaining work is MCP server extraction, stronger isolation, mobile
  productization, pairing/event transport, and external social-channel smoke.

### Speech And Multimodal

- The active TTS contract uses explicit provider/model identity, activation
  probes, synthesis validation, turn correlation, and late-result rejection.
- Current supported product engines are tracked by their formal IDs:
  `Style-Bert-VITS2-JPEXTRA`, `GPT-SoVITS-V2ProPlus`, and `GPT-SoVITS-V4`.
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
| [AGENT_CAPABILITY_HINT_OVER_CHARACTER_PLAN.md](./programs/AGENT_CAPABILITY_HINT_OVER_CHARACTER_PLAN.md) | Runtime event-shape and visual acceptance for capability hints. |
| [AGENT_CAPABILITY_RUNTIME_FIX_PLAN.md](./programs/AGENT_CAPABILITY_RUNTIME_FIX_PLAN.md) | Close capability execution and dialogue/TTS runtime acceptance. |
| [ASR_VOICE_INPUT_FIX_PLAN.md](./programs/ASR_VOICE_INPUT_FIX_PLAN.md) | Complete real microphone acceptance. |
| [BROWSING_SEARCH_WEATHER_INTEGRATION_PLAN.md](./programs/BROWSING_SEARCH_WEATHER_INTEGRATION_PLAN.md) | Implement config-backed search and weather routing. |
| [CODING_AGENT_ORCHESTRATION_PLAN.md](./programs/CODING_AGENT_ORCHESTRATION_PLAN.md) | MCP extraction and stronger session isolation. |
| [DOCUMENTATION_GOVERNANCE_PLAN.md](./programs/DOCUMENTATION_GOVERNANCE_PLAN.md) | Own documentation lifecycle and enforcement. |
| [GPT_SOVITS_SPEECH_GENERATION_PIPELINE_REPAIR_PLAN.md](./programs/GPT_SOVITS_SPEECH_GENERATION_PIPELINE_REPAIR_PLAN.md) | Complete remaining multilingual GPT-SoVITS phases. |
| [MOBILE_APP_CONTROL_PLANE_PLAN.md](./programs/MOBILE_APP_CONTROL_PLANE_PLAN.md) | Build pairing, event transport, and a dedicated mobile client. |
| [MOVE_INTIMACY_MOOD_TO_COMPANION_TAB_PLAN.md](./programs/MOVE_INTIMACY_MOOD_TO_COMPANION_TAB_PLAN.md) | Pending UI relocation. |
| [SETTINGS_PRODUCTIZATION_EXECUTION_PLAN.md](./programs/SETTINGS_PRODUCTIZATION_EXECUTION_PLAN.md) | Continue settings information architecture and product polish. |
| [SOCIAL_ACCOUNT_AGENT_PLAN.md](./programs/SOCIAL_ACCOUNT_AGENT_PLAN.md) | Complete external QQ/social credential smoke and productization. |
| [TTS_PIPELINE_REPAIR_AND_ACCEPTANCE_PLAN.md](./programs/TTS_PIPELINE_REPAIR_AND_ACCEPTANCE_PLAN.md) | Own the still-open end-to-end TTS acceptance matrix. |
| [V5_ROADMAP.md](./programs/V5_ROADMAP.md) | Current Life OS release route. |

## Known Release Risks

- Full native desktop UI acceptance is blocked until Computer Use initializes
  reliably.
- The frontend main JavaScript chunk remains approximately 722 KB.
- CodeGraph currently uses the slower WASM SQLite backend.
- Windows incremental compilation falls back from hard links to copies.
- Linux packaged artifact and launch verification remain incomplete.

## Historical Records

- [OBJECT_ARCHITECTURE_STATUS_HISTORY.md](./archive/OBJECT_ARCHITECTURE_STATUS_HISTORY.md)
  preserves the previous long-form status chronology.
- [V3_TRANSITION_FRAMEWORK.md](./archive/V3_TRANSITION_FRAMEWORK.md) and
  [V3_RELEASE_EVIDENCE.md](./archive/V3_RELEASE_EVIDENCE.md) preserve the v3
  transition.
- [V4_ROADMAP.md](./archive/V4_ROADMAP.md) preserves the closed v4 route.
- Completed one-off fixes and superseded plans are indexed by
  [archive/README.md](./archive/README.md).

## File Organization Guidelines

Split files by responsibility, dependency direction, and testability rather
than line count alone. Files over 800 lines require investigation, not automatic
splitting. Preserve cohesive orchestration when extraction would create a more
fragile cross-module contract.
