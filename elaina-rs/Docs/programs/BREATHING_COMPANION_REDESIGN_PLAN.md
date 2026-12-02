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
