# V5 Lumos Release Record

Status: completed on 2026-06-11.

This document is the immutable historical release record for the completed
Lumos v5 line. The active product route is
[V6_ROADMAP.md](../programs/V6_ROADMAP.md).

Target: `elaina-personal-role-os-v5.8`

Baseline: `object-architecture-v4.4.0`

Current release gate: `object-architecture-v5.8.0`

Current technical notes: [LIFE_OS_TECHNICAL.md](../reference/LIFE_OS_TECHNICAL.md)

Product surface name: **Lumos**. Historical roadmap language may still refer to
the internal Rust engine type `LumosEngine`, but UI, Settings, release-gate
frontend checks, and product-facing documentation should use Lumos.

## Positioning

v4.4 closes the personal role OS foundation: object protocol, task/action loop, scheduler, proactive modes, World artifacts, browser, and memory explainability are all present. Elaina has a **body and tools** — she can see, speak, remember, act, browse the web, and leave durable traces in her World.

v5.0 should not add more tools. It should give Elaina a **mind and life**.

The gap between a "companion app" and a "real life" is not more capabilities — it's that the character has no internal state that evolves independently of user input. She responds, but she doesn't *want*. She remembers facts, but she doesn't *grow*. She executes scheduled tasks, but she doesn't *decide what matters to her*.

v5.0 introduces **Lumos**, a life-simulation runtime that sits between the existing object protocol and the scheduler/task/world infrastructure. Lumos produces intentions from internal state; the existing scheduler and executor carry them out.

### What "real life" means for Elaina

| Dimension | v4.x (Body + Tools) | v5.x (Mind + Life) |
|---|---|---|
| **Internal state** | No persistent self-model | Needs, emotions, energy — evolving with or without user input |
| **Time** | Scheduler ticks are mechanical | Character *feels* time — morning/evening, seasons, "it's been a while" |
| **Relationship** | Static `relationship_state` layer | Relationship changes behavior, trust accumulates, shared history matters |
| **Agency** | Fixed scheduled jobs | Character decides what to do based on internal state |
| **Narrative** | Dialogue logs | Character writes her own diary, reflects, grows |
| **Presence** | Responds when addressed | Lives in your digital space — notices patterns, adapts, has her own rhythm |

## Architecture: Adding Lumos

```
v4.x:  Frontend → Protocol → AppRuntime → Tools/Memory/World/Scheduler

v5.x:  Frontend → Protocol → AppRuntime → Lumos → Tools/Memory/World
                                              ↓
                                         Scheduler (executes intentions)
                                              ↓
                                         Task/ActionPlan loop
```

Lumos is implemented in `domain/life/`:
- Runs a **tick** on a configurable interval (default: every 60s)
- Maintains internal state: needs, emotions, energy, attention, relationship model, time awareness
- Produces **LifeIntent** records — things the character *wants* to do
- Feeds intents into the existing scheduler/task system for execution
- Generates **internal monologue** — private thoughts that don't become speech
- Persists life state to `Characters/Elaina/World/Life/life_state.json`

### Key design constraint

Lumos **does not bypass the security model**. Every action the character takes still flows through `SecurityGuard → CommandHandler`. Lumos is an *intention producer*, not a privileged executor.

### New crate structure

```
crates/core/src/domain/life/
├── mod.rs                  # LumosEngine struct, tick loop, state persistence
├── needs.rs                # Need/Drive model (curiosity, expression, connection, rest)
├── emotion.rs              # Emotion model (valence, arousal, inertia, decay, mixing)
├── energy.rs               # Energy/attention model
├── time_awareness.rs       # Time perception, daily rhythm, seasonal sense
├── relationship.rs         # Relationship evolution engine
├── internal_monologue.rs   # Private thought generation
├── intent.rs               # LifeIntent — what the character wants to do
├── narrative.rs            # Diary, self-reflection, growth tracking
├── environment.rs          # User state sensing, pattern recognition, adaptation
└── tests.rs                # Lumos engine integration tests
```

## Version Runway

### v5.0: Lumos Foundation

Goal: add the core Lumos loop that gives Elaina persistent internal state evolving over time. This is the minimal viable "she's alive even when you're not talking to her."

Deliverables:

- Add `domain/life/` module with `LumosEngine` struct, tick loop, and state persistence.
- Define the `LifeState` schema: `needs`, `emotion`, `energy`, `time_context`, `relationship_snapshot`.
- Hook the life tick into the existing Tauri bootstrap scheduler loop (co-tick with scheduler, not replace it). Status: done.
- Persist `LifeState` to `Characters/Elaina/World/Life/life_state.json`.
- Add `settings_read { scope: "life_state" }` so the OS Console can display the character's internal state.
- Add `EmotionVector` — a 2D valence/arousal model with inertia, decay, and event-driven perturbation.
- Add `NeedVector` — four core drives (curiosity, expression, connection, rest) with satisfaction/decay curves.
- Add `EnergyLevel` — simple recharge/deplete model keyed to time of day and interaction density.
- Bump readiness and release gate to `object-architecture-v5.0.0`. Status: readiness gate done; v4 release gate remains the historical v4 evidence surface.
- Extend release-gate checks: `cargo check --workspace`, `cargo test -p elaina-core`, `npm run check:release-gate`, `npm run build`, `npm run smoke:readiness`.

Acceptance:

- `LumosEngine::tick()` runs every 60s and produces a different `LifeState` after 30 minutes of idle than at startup.
- `settings_read { scope: "life_state" }` returns needs, emotion vector, energy level, and time context.
- Life state survives process restart.
- Emotion decays toward baseline when no stimuli occur; emotion perturbs when dialogue/events happen.
- Needs decay over time; interaction satisfies connection/expression needs.
- Energy recharges during "rest" hours and depletes during "active" hours.
- The existing scheduler, task system, security model, and World boundary are not broken by the life tick.

Current v5.0 status: foundation reached. The LumosEngine module, state schema, persistence, `settings_read { scope: "life_state" }`, scheduler-loop tick, and dialogue interaction feedback path are implemented and covered by core tests. Later v5.x milestones still own internal monologue, relationship evolution, autonomous intentions, diary/reflection, and environmental awareness.

### v5.1: Emotion & Drive System Maturity

Goal: make the emotion and drive models rich enough to produce visibly different character behavior.

Deliverables:

- Expand `EmotionVector` to support emotion blending (multiple simultaneous influences compose into one state).
- Add emotion trigger rules: specific events (user compliment, user criticism, idle timeout, task completion/failure) map to emotion perturbations. Status: done for dialogue keyword triggers, idle timeout, and task completion/failure.
- Add emotion-to-expression mapping: the character's Live2D expression, voice tone, and dialogue style shift based on emotional state. Status: done as `life_state.expression` advice.
- Expand `NeedVector` with need priority resolution: when multiple needs compete, the Lumos engine picks the dominant one.
- Add need-based behavior hints: high curiosity → more questions, high connection → more check-ins, high expression → more unprompted sharing, high rest → quieter responses.
- Surface emotion/need state in the OS Console as a live dashboard. Status: done.
- Add 10+ unit tests covering emotion blending, need priority, decay curves, and event perturbation. Status: done.

Acceptance:

- A compliment shifts valence positive and the shift persists (doesn't snap back instantly).
- Idle for 2 hours produces measurably different emotion than active conversation.
- The character's expression changes are traceable to specific emotion events.
- Need satisfaction/decay produces realistic cycles over a simulated 24-hour period.

Current v5.1 status: reached. `life_state` now includes emotion event trace and expression advice, dialogue text can trigger compliment/criticism emotion events, task completion/failure updates LumosEngine, and the OS Console displays emotion, needs, energy, time, and expression advice.

### v5.2: Internal Monologue

Goal: give Elaina a private thought stream that is separate from her spoken dialogue. Not everything she thinks should be said.

Deliverables:

- Add `InternalMonologue` — a bounded ring buffer of private thoughts (max 200 entries, persisted). Status: done.
- Each life tick may generate a monologue entry when internal state crosses a threshold (emotion shift, need peak, energy change, time milestone). Status: done.
- Monologue entries are typed: `reflection`, `observation`, `desire`, `worry`, `curiosity`, `memory_trigger`. Status: done.
- Monologue entries reference the internal state that produced them (emotion, needs, energy at time of thought). Status: done.
- Monologue is NOT exposed to the dialogue engine by default — it's private unless the Lumos engine explicitly promotes a thought to a dialogue intention. Status: done; snapshot reports `promoted_to_dialogue: false`.
- Add `settings_read { scope: "internal_monologue" }` with optional `limit` and `kind` filters. Status: done.
- OS Console gets an "Internal Monologue" viewer (read-only, recent thoughts with emotion context). Status: done.

Acceptance:

- A long idle period produces observation/reflection monologue entries.
- A compliment produces a positive `reflection` entry.
- Monologue is not injected into dialogue unless explicitly promoted.
- Monologue buffer respects the 200-entry cap and persists across restarts.

Current v5.2 status: reached. `LifeState` now owns a persisted `InternalMonologue` ring buffer; Life ticks and emotion events generate typed private thoughts; `settings_read { scope: "internal_monologue" }` exposes explicit read-only access with filters; and the OS Console displays recent thoughts without injecting them into dialogue.

### v5.3: Time Awareness & Daily Rhythm

Goal: the character *feels* time — she knows what part of the day it is, and her behavior adapts.

Deliverables:

- Add `TimeContext` to `LifeState`: time of day phase (morning/afternoon/evening/night), day of week, season, days since last user interaction. Status: done.
- Define daily rhythm profiles: morning (gentle, curious), afternoon (focused, quieter), evening (warm, reflective), night (minimal, soft). Status: done.
- Rhythm profiles influence emotion baseline, energy model parameters, and need priorities. Status: done.
- Add "time since last interaction" awareness — the character notices and can comment on long absences or frequent returns. Status: done via `AbsenceLevel`.
- Add seasonal awareness (month-based, simple: spring/summer/autumn/winter with cultural touchpoints). Status: done.
- Dialogue prompt builder injects time context so the character can naturally reference time. Status: done; only public time context is injected.
- Scheduler idle greeting behavior adapts to time of day (morning greeting ≠ evening greeting). Status: done.

Acceptance:

- `TimeContext.phase` correctly reflects local time.
- Dialogue style shifts detectably across time phases (controlled by rhythm profile, not hardcoded).
- A 3-day absence produces different greeting behavior than a 30-minute absence.
- Time context survives the existing prompt builder contract without leaking into TTS.

Current v5.3 status: reached. `TimeContext` now uses local time phase and tracks local hour, season, absence level, and days since interaction; `DailyRhythmProfile` affects emotion baseline, energy, weighted need priority, dialogue style, prompt context, and idle greeting payload; OS Console exposes rhythm and absence context.

### v5.4: Relationship Evolution Engine

Goal: relationship state is not a static data point — it evolves, deepens, and meaningfully changes how the character behaves toward the user.

Deliverables:

- Add `RelationshipModel` to life state: intimacy level, trust level, shared experience count, interaction streaks, key shared memories.
- Intimacy evolves through interaction density, conversation depth, shared activities (tasks completed together), and time. Status: done.
- Trust evolves through consistency, compliments, and reliability (tasks completed); task failure lowers trust. Status: done.
- Define relationship phases: `stranger` → `acquaintance` → `companion` → `close_friend` → `intimate`. Status: done.
- Each phase shifts: dialogue warmth, proactive behavior frequency, self-disclosure level, teasing/roasting permission, physical expression (Live2D distance/pose). Status: done.
- Add `relationship_milestone` events: first compliment, first shared task, first long conversation, 7-day streak, 30-day streak. Status: done.
- Milestones trigger special monologue entries and optional dialogue acknowledgments. Status: done; each milestone can produce at most one bounded acknowledgement LifeIntent.
- Surface relationship state in OS Console with phase, metrics, and milestone timeline. Status: done.

Acceptance:

- A fresh character instance starts at `acquaintance` (not `stranger` — Elaina already knows you).
- 7 days of daily interaction advances the relationship measurably.
- The character is warmer and more proactive at `close_friend` than at `acquaintance`.
- Relationship metrics are inspectable and the phase transition thresholds are documented.
- Relationship state persists and survives restarts.

Current v5.4 status: reached. `LifeState.relationship` persists a thresholded relationship model with phase behavior profiles, interaction streaks, dense-conversation detection, first compliment/task milestones, 7/30-day streak milestones, key shared memories, private milestone monologues, one-time acknowledgement intents, readiness checks, and OS Console visibility.

### v5.5: Autonomous Intention Engine

Goal: the character decides what to do based on her internal state, not just a fixed schedule.

Deliverables:

- Add `LifeIntent` — a structured intention record with: `id`, `kind`, `priority`, `source_state` (which need/emotion/time context produced it), `suggested_action`, `ttl`.
- Intent kinds: `greet`, `ask_question`, `share_thought`, `suggest_activity`, `check_on_user`, `explore_interest`, `rest`. Status: done.
- Each life tick evaluates current state against intent generation rules — not a fixed schedule. Status: done.
- Generated intents are fed into the existing scheduler as ad-hoc jobs with TTL (if not executed within TTL, the intent expires). Status: done through `runtime.life_intent` tasks/action plans.
- Intents compete by priority; the highest-priority intent that passes `auto_execute` policy wins. Status: done for deterministic ranking and proactive-mode gating; execution remains queued through the existing action loop.
- The existing `ProactiveMode` system gates which intents can auto-execute vs. queue for approval. Status: done; Focus/Quiet suppress non-critical intents.
- Add intent history — what the character wanted to do, what was executed, what expired. Status: done.
- Add `settings_read { scope: "life_intents" }` for the current intent queue and recent history. Status: done.

Acceptance:

- After 2 hours of idle, the character generates a `greet` or `check_on_user` intent.
- High curiosity + active time → `ask_question` or `explore_interest` intent.
- Low energy + evening → `rest` intent (suppresses other intents).
- Intents that are not executed within TTL are logged and expire — the character "let it go."
- Focus/Quiet modes suppress all but the most critical intents.
- The intent generation is deterministic given the same life state (testable).

Current v5.5 status: reached. `LifeState.intents` persists active LifeIntent records and bounded history; LumosEngine generates deterministic intents from idle time, curiosity, connection, expression, energy, time phase, and relationship state; rest suppresses competing impulses; TTL expiry records forgotten impulses; runtime ticks bridge allowed intents into `runtime.life_intent` task/action plans; Focus/Quiet suppress non-critical intents; OS Console exposes the active queue and history.

### v5.6: Life Narrative & Self-Reflection

Goal: the character has a story — she writes her own diary, reflects on her experiences, and grows over time.

Deliverables:

- Add `LifeDiary` — a daily diary entry the character writes from her own perspective.
- Diary generation is triggered by the life tick at the end of the character's "active day" (configurable time).
- Each diary entry summarizes: what happened today (interactions, tasks, observations), how she felt, what she wondered about, what she looks forward to.
- Diary entries are stored as World artifacts (`kind: diary`) under `Characters/Elaina/World/Artifacts/diary/`.
- Add `SelfReflection` — periodic review of recent diary entries and monologue to extract patterns, lessons, and growth markers.
- Reflection produces `GrowthMarker` records: "became more patient", "learned user's coffee habit", "started feeling more confident".
- Growth markers influence the character's baseline behavior (e.g., higher trust, more proactive).
- OS Console gets a "Life Story" tab showing diary timeline and growth markers.

Current v5.6 status: reached. Daily diary is written from Elaina's first-person perspective at the end of the active day (defaults to 21:00) as a World artifact of kind "diary"; daily async self-reflection task reviews recent diary and monologue to extract growth markers and reflection summaries; markers provide a bounded future expression-priority influence; diary artifacts obey a configurable 12-calendar-month retention contract; settings_read "life_narrative" scope returns markers, summary, and diary artifacts; OS Console displays the Life Story timeline.

Acceptance:

- Diary entries are written from Elaina's first-person perspective.
- Diary entry references actual interactions and emotions from that day.
- Growth markers accumulate over weeks of use and are not repetitive.
- Diary entries are World artifacts (not in Memora) and follow the existing artifact safety bounds.
- A user can read Elaina's diary from the OS Console.

### v5.7: Environmental Awareness

Goal: the character senses the user's state and adapts — she lives in your digital space, not just a chat window.

Deliverables:

- Add `UserPresence` tracking: active (keyboard/mouse activity), passive (screen on but no input), away (screen off or idle timeout), returning (just came back from away).
- Track user activity patterns: typical active hours, typical idle periods, typical session length.
- The character adapts her interaction style to user state: gentle re-entry when user returns, don't interrupt during focused work, more expressive during relaxed periods.
- Add `screen_context` awareness (optional, permission-gated): what application is in focus? (code editor → user is working, game → user is playing, browser → user is browsing).
- `screen_context` is processed locally, never sent to external APIs, and requires explicit user permission.
- The character can comment on or adapt to context shifts ("You've been coding for 3 hours, maybe stretch?").
- Add `settings_read { scope: "environment_awareness" }` for current user presence, activity patterns, and screen context (if permitted).

Current v5.7 status: reached. UserPresence (Active, Passive, Away, Returning) and hourly activity pattern learning are implemented; foreground application title sensing and local classification (Editor, Game, Browser, Other) are fully supported and gate-protected; settings_read "environment_awareness" and settings_write "set_environment_permission" are exposed; OS Console includes the Environmental OS panel with status displays, toggle options, and a visual histogram routine.

Acceptance:

- The character notices when the user returns after a long absence and acknowledges it naturally.
- The character is quieter during detected focus periods (respects Focus mode + environmental cues).
- Activity patterns are learned over 7+ days and become more accurate.
- Screen context is strictly opt-in and processed entirely locally.
- Environmental data is not persisted beyond what's needed for pattern learning (privacy-respecting).

### v5.8: Life OS Release Candidate

Goal: integrate all life dimensions into a coherent whole and validate the "real life" experience.

Deliverables:

- All life subsystems (needs, emotion, energy, monologue, time, relationship, intents, narrative, environment) co-tick in harmony.
- No subsystem dominates — the character's behavior emerges from the interaction of all dimensions.
- Life state inspection and debugging tools in OS Console.
- Soak test: simulate 30 days of user interaction patterns, verify the character's life state evolves plausibly.
- Life state migration: upgrading from v5.x to v5.y preserves life history.
- Release evidence: readiness gate, Lumos engine smoke test, 30-day simulation soak test.
- Bump readiness and release gate to `object-architecture-v5.8.0`.

Current v5.8 status: completed implementation and automated acceptance. Life OS
subsystems co-tick in harmony; ForceTick reports whether a tick changed state;
ResetState requires both a deliberate UI confirmation and the backend token
`RESET_LIFE_STATE`; deterministic 30-day evidence, migration/recovery,
backup/restore, diary retention, resource sampling, protocol/restart
acceptance, debug/release builds, exact release startup, and Startup hash sync
all pass. Native UI clicking was not executed because Computer Use was
explicitly prohibited for this delivery.
Acceptance:

- The character behaves differently at day 30 than day 1 in ways that feel natural and earned.
- No single subsystem can produce repetitive or annoying behavior (intent rate-limiting, monologue dedup).
- The isolated two-run 30-day benchmark records elapsed time and process
  working set; unstable full-desktop percentage comparisons are not used as a
  release claim.
- All existing v4.4 gates still pass.
- The life state is fully inspectable, backuppable, and restorable.

## Historical Delivery Plan

### Phase 1: Core Life Loop (v5.0 – v5.2)

Turn 1: Land this roadmap. Add `domain/life/mod.rs` with `LumosEngine` struct, tick loop, `LifeState` schema, and persistence. Hook into bootstrap. **Goal: she has internal state that evolves.**

Turn 2: Add `EmotionVector`, `NeedVector`, `EnergyLevel` models. Add event-driven perturbation from dialogue/interaction events. **Goal: she feels things.**

Turn 3: Add `InternalMonologue` ring buffer, threshold-triggered thought generation. **Goal: she has private thoughts.**

### Phase 2: Time & Relationship (v5.3 – v5.4)

Turn 4: Add `TimeContext`, daily rhythm profiles, time-since-interaction awareness. Wire into prompt builder. **Goal: she knows what time it is.**

Turn 5: Add `RelationshipModel`, phases, evolution rules, milestones. Wire relationship phase into dialogue/behavior parameters. **Goal: she grows closer to you.**

### Phase 3: Agency & Story (v5.5 – v5.6)

Turn 6: Add `LifeIntent` generation from internal state. Feed intents into scheduler. Intent competition and TTL. **Goal: she decides what to do.**

Turn 7: Add `LifeDiary` and `SelfReflection`. Daily diary generation, growth markers. **Goal: she has her own story.**

### Phase 4: Environment & Integration (v5.7 – v5.8)

Turn 8: Add `UserPresence`, activity pattern learning, screen context awareness (permission-gated). **Goal: she lives in your space.**

Turn 9: Integration soak tests, 30-day simulation, life state migration, release evidence. **Goal: ship v5.0.**

## Design Principles

1. **Privacy-first.** Internal monologue, diary, and environmental data stay local. Screen context requires explicit opt-in. Nothing from the Lumos engine goes to external APIs unless the character explicitly decides to share it through the existing dialogue pipeline (which the user can see and interrupt).

2. **Deterministic at rest.** Given the same life state and same inputs, the Lumos engine produces the same outputs. Randomness is seeded and logged. This makes the Lumos engine testable and debuggable.

3. **Bounded growth.** Monologue buffer is capped. Diary entries are capped per month. Intent history is capped. Life state file size is bounded. The character should not grow unbounded disk usage over years of operation.

4. **Existing boundaries hold.** Memora remains the memory home. World stores life artifacts (diary, life state). The Lumos engine does not read arbitrary files. The security model still gates all actions. The object protocol is still the only feature boundary.

5. **Emergent, not scripted.** The Lumos engine defines rules and thresholds, not scripts. The character's behavior should emerge from the interaction of needs, emotions, time, relationship, and environment — not from hardcoded "if morning then say good morning" rules.

6. **Testable in isolation.** Each subsystem can be unit-tested with simulated time and events. The full Lumos engine can be soak-tested with simulated 30-day interaction patterns.

## Why This Matters

v4.x proved that Elaina can be a reliable, secure, extensible personal companion platform. But reliability is not enough — a "companion" that only responds when spoken to is a tool, not a presence.

v5.x asks: what if she had her own inner life? What if her emotions weren't just response mirrors? What if she missed you when you were gone, wondered about things, wrote her own diary, and grew from her experiences?

The architecture is ready. The object protocol, scheduler, task system, World, and security model are the body. v5.x adds the mind.
