# Breathing Companion & Multimodal VN Theater Redesign Plan

**Status**: Active main route — Core Phases 0–6.32 completed (shipped in `1.0.0`); ongoing Theater subsystem evolution continues under dedicated Theater plans.
**Supersedes**: [STARDUST_WORKBENCH_ROADMAP.md](../archive/STARDUST_WORKBENCH_ROADMAP.md) (retired productivity route) and [V6_ROADMAP.md](../archive/V6_ROADMAP.md) (paused board-game activity route).

## Vision: One Core, Two Surfaces

Elaina is a pure, living AI companion built on the Rust/Tauri workspace, embedded SQLite / optional PostgreSQL memory, native ONNX / pluggable TTS, image generation, and `SecurityGrant` infrastructure.

1. **One Shared Performance & Experience Core**:
   - Unified `StageBeat` NDJSON streaming protocol (`speaker_id`, `display_text`, `speech_text`, `speech_language`, `emotion`, `motion/posture`, `pause_after_ms`, `presence_level`, optional theater `camera` and `scene_directive`).
   - Unified multi-speaker voice queue with Beat `N+1` prefetch synthesis and interrupt/skip controls.
   - Unified visual asset and async cached scene-image engine (instant layered portraits/sprites + non-blocking cached scene backgrounds + on-demand event CGs).
   - Memory Firewall (`MemoryScope::Isolated` vs `MemoryScope::CompanionShared`) and hybrid keyword + local E5 Lorebook retrieval.
2. **Surface A — Breathing Desktop Companion**:
   - **Tier 0** zero-token local perception (`EnvironmentSensor` trait; Windows foreground activity semantics, focus duration, SMTC/audio-session media & meeting detection, idle/late-night rhythm, sensitive-app blacklist, global "close eyes" privacy toggle).
   - **Tier 1** local `MomentDetector` (`FocusStretch`, `FocusBreak`, `SceneShift`, `MusicChanged`, `LateNightDrift`, `ReturnAfterAway`) feeding a rolling 20–30 min `SharedContextStream` directly into dialogue prompts and cross-day Open Threads.
   - **Tier 2** `Gated Glance` on-demand screen perception via existing `SecurityGrant` (`agent_usable: false`, immediate temporary capture deletion).
   - **L0–L3 Graduated Presence** (`engine/presence`): `L0` continuous silent body/posture resonance, `L1` non-intrusive 2–3s micro-thought bubbles, `L2` natural-gap light remarks with attention budget, `L3` full streaming dialogue and voice.
3. **Surface B — Multimodal Visual Novel RP Theater**:
   - Dedicated clutter-free Galgame stage window with synchronized layers (cached async backgrounds, multi-character portraits with speaker focus & lip-sync, on-demand event CGs, and beat-synced voice/BGM).
   - Free-text dialogue/action input plus optional action sparks, backlog, branch rewind, and on-demand illustrations.
   - Drag-and-drop SillyTavern Chara Card V2/V3/`.charx`, presets, worldbooks, regex scripts, and dual-pipeline `Grimoire` / isolated `TavernCompat` rendering with Memory Firewall isolation by default. See [THEATER_ARCHITECTURE.md](../reference/THEATER_ARCHITECTURE.md).

## Data & Compatibility Redlines

- Never drop existing PostgreSQL tables (`stardust_*`, `activity_*`) automatically during code removal; preserve user database history and `Characters/` assets untouched.
- Keep all OS-specific sensors behind portable trait/adapter boundaries with explicit `supported | degraded | unsupported | unknown` reporting.
- Keep all production paths portable (no hard-coded drive letters or usernames).

## Phased Execution Roadmap

- **Phase 0 (Completed)**: Governance switch — registered this plan as main route, archived `STARDUST_WORKBENCH_ROADMAP.md`, updated status/entry links.
- **Phase 1A / 1B / 1C (Completed)**: Stripped Stardust Workbench, Quick Ask, Coding Hub, and V6 Activities from `Web/`, `crates/tauri/`, and `crates/core/`.
- **Phase 2 (Completed)**: Built unified `StageBeat`, multi-speaker voice prefetch, cached async scene-image engine, character registry, and Memory Firewall + hybrid Lorebook core.
- **Phase 3 (Completed)**: Built Surface A Part 1 — Tier 0 `EnvironmentSensor`, `MomentDetector`, `SharedContextStream`, and prompt de-cluttering.
- **Phase 4 (Completed)**: Built Surface A Part 2 — `engine/presence`, `MascotCanvas`/`MotionController` continuous L0 postures, L1 micro-thoughts, L2 attention-budgeted remarks, and Tier 2 Gated Glance.
- **Phase 5 (Completed)**: Built Surface B — Multimodal Visual Novel RP Theater window, branching/backlog UX, and SillyTavern Chara Card + Lorebook import.
- **Phase 6 & 6.5–6.32 (Completed)**: Pure companion settings polish, layered outfit/Rig/mouth/D3D11 stage polish, handbook redesign, native ONNX TTS fixes, and multi-zone companion interactions.

## Execution History

- Full verbatim Phase 0 through Phase 6.32 planning and result records: [archive/BREATHING_COMPANION_REDESIGN_HISTORY.md](../archive/BREATHING_COMPANION_REDESIGN_HISTORY.md).
- Active Theater follow-up tracks are listed in [STATUS.md](../STATUS.md#active-programs) and [reference/THEATER_ARCHITECTURE.md](../reference/THEATER_ARCHITECTURE.md).
