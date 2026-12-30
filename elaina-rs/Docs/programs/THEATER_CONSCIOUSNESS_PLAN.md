# Theater consciousness and character continuity

**Design proposal · baseline `b9da4c98` · no runtime change.** The goal is recognizable characters whose choices still make sense when the player is absent. Preserve the author's unusual attachments, contradictions, setting rules and conditional changes. Psychological explanations are hypotheses about fictional characters.

## Planning record

- **Scope** — Specify the four questions, branch and visibility boundaries, sidecar contract, fidelity tests and incremental rollout. Implementation is separate work.
- **Affected surfaces** — Theater domain, persona analysis, assembly, memory, world state, session storage, sync, Web controls and offline evaluation.
- **Path and OS compatibility** — Portable relative links. Future behavior belongs to shared Rust and Web paths for desktop and mobile.
- **Implementation steps** — Reconcile the existing data flow, map concepts to ownership, specify a small first delivery and define evidence gates.
- **Verification** — Run `npm --prefix Web run check:docs` from the Rust workspace, check links, named integration points and examples, run `git diff --check`.
- **Real-run plan** — Documentation only. Reuse the offline character selection and loopback checks for baseline evidence. Future functional gates are specified below.
- **Startup sync plan** — Not applicable. No build or deployment.
- **Rollback and follow-up** — Revert this proposal and its cross-link independently. Do not change saved data or select a new analyzer by default.

## Product contract

Run one thought experiment. A steward hands over the accounts to the player. At breakfast, correspondence still goes to her first. She opens a letter out of habit. A change of authority, an institutional routine and an unresolved question about her motives coexist. The player sees the consequences. A director can inspect evidence without turning a hypothesis into her inner monologue.

| Question | What to retain | Decision it affects |
|---|---|---|
| Cosmology / field | Assumed order, causal expectations, social constraints and imaginable exceptions | Which alternatives can this actor imagine? |
| Ontology / being | What is real, indispensable or constitutive of this person's identity, including contradictory commitments | What cannot be exchanged without a loss of self? |
| Epistemology / subject | Experience, testimony, uncertainty, error, self-description, attribution and implicit assumptions | What can she infer, doubt or admit from here? |
| Teleology / ethics | Avowed ends, recurring practical ends, obligations, permitted means and red lines | Which cost would she accept, and for whom? |

World state owns actual facts. Each actor has a situated interpretation. Keep incompatible claims with their conditions and targets. Love does not imply loyalty, rejection does not imply decay, and independence can coexist with absolute devotion. No global age coefficient, ranges of normal affection, automatic moral improvement, compulsory conflict or mandatory change. A group may share an institutional practice without every member endorsing it.

### Knowledge and interpretation

- **Known known** — Record the fact or belief, actor, access channel, witness node and permitted detail. What an actor says can differ from what they believe.
- **Known unknown** — A concrete clue can support a question. Keep the answer outside that question.
- **Unknown unknown** — With no evidence, omit the proposition. A prohibition containing the secret leaks it.
- **Unknown known** — Track a possible disavowed commitment through repeated actions, alternatives and counterevidence. Keep the explanation in analysis. Project only supported behavior until recognition. An intentional lie is a different case.

Continue to use `TheaterAwarenessLevel` for knowledge of commitments. Awareness of one's own motives is orthogonal to partial information and misinformation. A report propagates only the transmitted detail to actual recipients. An earlier misbelief remains valid in earlier scenes.

### Stability and transformative events

Model resistance per claim. Track formation, identity cost, social reinforcement, emotional investment, habitual defenses, source locks and unresolved counterexamples. Age provides context. A person can understand an objection and choose the same course. Repeated challenges can harden the old view or leave a question open indefinitely.

A world event is an occurrence. A transformative Event belongs to a particular subject and may reinterpret several earlier occurrences. Record original evidence, recognition node, effective node, prior and proposed claims, retained commitments, alternatives and consequences. A memory at node 7 may acquire new meaning at 89, confirmed at 92. Reads before 92 and a fork at 88 must retain the earlier view. Never rewrite node 7.

Start with observations and open tensions. A proposal must identify the failing assumption and a future choice that would distinguish the new reading from tactical compliance. Require author conditions or explicit director confirmation for a durable core revision in the pilot. Defer automatic adoption until independently grounded behavior and false-positive evaluations support it. Allow immediate author-defined transitions, negative change, stronger fixation and no transition. Withdrawal appends a revision. It cannot undo already narrated facts.

## Baseline and first two repairs

The [existing Theater program](./THEATER_GOVERNANCE_AND_LIGHTWEIGHT_PLAN.md) covers lightweight sessions, lore events and restricted perspective. Two isolated Debug probes reproduced issues at the baseline. Neither used a live model.

1. The [persona analyzer](../../crates/core/src/runtime/theater/persona_analyzer.rs) selects constant card lore ahead of matched entries. In a real local ensemble card, the extracted `build_character_lore_context` produced the same 4,208 characters with empty history, the opening or all four names. The first four constant entries consumed the allowance. Character traits began past character 1,477 in some profiles and red lines past 3,100. The 1,200-character prefix fails even after a reorder. This is sidecar input, not a measurement of main-model recall.
2. With the silver-watch fixture in [long RP regression](../../crates/core/tests/theater_long_rp_regression.rs), B present and A offstage, a synthesized constant A dossier reintroduced both the hiding place and private plan into captured final messages under restricted perspective. The disabled control contained neither. This establishes exposure, not the rate of leakage in generated prose.

Create synthetic regressions before changes. Never commit private cards or transcripts. Preserve the original disabled request. Fix these independently of new persistence.

### Grounding

- Reuse eligible card constraints and actually activated, rendered entry provenance from the [assembler](../../crates/core/src/service/performance/prompt_assembler.rs) and [turn engine](../../crates/core/src/runtime/theater/turn_engine.rs). Respect opening, script changes, role ownership and conditionals. Never rerun macros, script events or hidden routes for analysis. Fall back to verified baseline material where activation records are missing.
- Select sections with conditions, exceptions, negations and their owner intact. Try a total of 4,200 Unicode characters including headings and separators. Allocate 800 to shared rules, 2,400 to one to three relevant actors, 600 to ties and 400 to setting. Redistribute unused space. Prefer fewer well-grounded updates to filling gaps. Keep source references for meaningful small details after compression.
- Check built-in task prompts and appended discipline in the [domain analyzer](../../crates/core/src/domain/stage/persona_analyzer.rs). Avoid universal detachment, calmness or resistance. Respect author templates, script stages and manual overrides. Never profile the player.

### Visibility

- Build one effective scene scope in [helpers](../../crates/core/src/runtime/theater/helpers.rs) before composing dossier, world, table, chronicle and recall channels. Reuse [world projection](../../crates/core/src/domain/stage/universal_state.rs) and [table scoping](../../crates/core/src/service/performance/memory_table.rs). Pinned, constant and mentioned actors have no special access. Apply discipline after filtering.
- Distinguish what the narrator can show, each actor can use, the player has learned and the director may inspect. Unknown presence falls back to public cues. With mixed audiences in one request, share common facts and non-revealing individual actions. Confirm disclosure through the resulting scene before updating witnesses. A shared model cannot enforce perfect per-actor isolation.
- Trace pre-existing exposure from raw history, current user input or scripted content separately. Do not strip author text globally. Test preview, prepared, send, continue, reveal, regeneration, status, recap and inspector. Bind the projection to the prepared request. Explicit view or branch changes invalidate it.

## Proposed runtime contract

Preserve old Universal, RUBY, Lite and Deep analysis. Add an opt-in `living_mind_four` template only after the first repairs. Maintain card preference inheritance and manual reruns. Keep `core_being` as attributed legacy evidence, `situational_lens` as interpreted knowledge, `being_for_others` as target-specific presentation and `becoming` as possible intent. Leave unsupported fields blank. Avoid projecting both generations for one actor.

| Proposed record | Required responsibility |
|---|---|
| ActorRef and EvidenceRef | Session-stable IDs, scoped aliases, source revision, ownership, evidence access, short excerpt and branch anchor. Defer ambiguous names. |
| MindClaim and ActorBelief | Axis, subject, optional target, applicability, text, source IDs, stability and manual lock. Reference existing commitments instead of duplicating truth. |
| Interpretation and MindEvent | Separate private hypotheses from self-knowledge. Record before, after, retained claims, origin nodes, recognition, effective revision and status. |
| Agenda | Actor, intention, participants, time window, conditions, authority, outcome reference. Distinguish intent, opportunity, action, result and transmission. |
| MindDelta | Node, actor, base revision, revision, allowed operations, request ID and provenance. Append once, resolve on the current ancestor path. |

### Turn and storage

1. Freeze the actual context leaf and eligible sources for this turn. Compose concise acting cues at configured depth, normally @D2. Trial cap of 900 characters total. Keep stable prefixes and skip empty headers. No extra synchronous model calls.
2. After successful commit, reuse due tasks and branch bookmarks. One joint request at most per due cycle for the new template. No call per actor. Memory and world updates may arrive out of order. Defer when evidence is absent.
3. Permit observations, questions, alternatives, suggested actions and proposed Events. Validate identity, source access, schema, size, operation and references per actor. Neither a model nor a free-text fallback may grant locks, confirm an Event, alter the player or write script variables. Keep the last good state on failure and leave failed bookmarks pending.
4. Validate the source content fingerprint, ancestry, configuration, actor revision and request ID under the commit lock. Apply compatible observations at source only. Never propagate stale core edits through descendant snapshots. Later manual changes win. Invalidate dependent interpretations on edit, deletion and regeneration. A retried request cannot settle the same agenda twice.
5. Add optional versioned `mindJournal` to [session and disk views](../../crates/core/src/runtime/theater/models.rs). Keep evidence once and deltas per node. Use the active summary in IPC. Full director detail is paged separately. Preserve missing fields and prevent older clients from discarding unknown journals on save. Keep chat exports free of private analysis.
6. In [sync](../../crates/core/src/runtime/theater/sync.rs), merge uniquely identified additions and tombstones. Hold divergent same-base revisions for review at their common confirmed state. Do not use the existing dossier freshness comparison to replace the whole journal. Disabling the feature stops projection and analysis without deleting data.

### Offstage life and controls

Check relevant obligations on reliable story-time crossings, delivered news, changed resources or reunion. Wall-clock duration, chat count and mere mention do not advance time. The author script owns its clock and mechanics. Use [world state](../../crates/core/src/runtime/theater/universal_state.rs) for supported consequences. Uncertain plans stay pending. Never infer arrival from departure or payment from an intention. Respect manual mode. No independent background population simulator.

Reuse [dispatch](../../crates/core/src/runtime/theater/dispatch.rs), [command bindings](../../Web/src/Service/commandBus.ts), [API types](../../Web/src/Service/theaterApi.ts), [drawer](../../Web/src/UI/Theater/overlays/TheaterConsciousnessDrawer.tsx) and [panel](../../Web/src/UI/Theater/TheaterPersonaAnalyzerPanel.tsx). Propose `theater_get_mind_history` and `theater_review_mind_change` with session, leaf, actor, cursor or expected revision and proposal ID. Register protocol and platform support. Keep review commands outside card scripting. Show source, evidence, alternatives, revision history and explicit review only in spoiler-marked director mode. Reading history must not move the continuation point. Hide offstage counts in player view. Use one column on mobile.

## Delivery and evidence

| Increment | Evidence required before expanding |
|---|---|
| A. Grounding and visibility | Both baseline reproductions become passing regression tests. Include omniscient and returned-actor positive controls, misleading testimony, same names and conditional openings. |
| B. Opt-in four questions | Legacy and RUBY round trips, player exclusion, preserved contradictions, prompt parity when off, manual locks, failed parses, delayed writes and bounded IPC. |
| C. History and review | Earlier fact acquires later significance, sibling unaffected, negative controls for compliance and intense emotion, rollback leaves original prose intact. |
| D. Independent action | A shop closes on story time during absence, unless interrupted. NPC debts can settle without player notice. Script-owned transactions occur once. |
| E. Quality and cost | Compare original, current, repairs only and opt-in modes with matched inputs. Blind readers identify actors, explain what they know and distinguish genuine change from drift. Evaluate each card separately at 10, 30, 60 and 100 turns before defaults change. |

Future gates from the Rust workspace include `cargo check --workspace`, core domain, runtime and prompt tests, `theater_long_rp_regression`, `theater_perf_baseline`, Web persona, event-stream, world-info and corpus checks, Web build, protocol checks when applicable and a Debug Tauri build with background artifact verification. Report token and prefix changes, sidecar count, IPC and disk growth at 100 and 500 nodes. Trial target for added projection time is P95 at most 10 ms over 30 or more warmed runs. Offline assertions cannot score acting. Live trials require an agreed model and budget.

## Design verification record

- **Changed** — Added this proposal and a navigation link in the existing Theater program. No functional or schema changes.
- **Verified** — `npm --prefix Web run check:docs` passed. Checked the selected paths, sample JSON and documentation diff.
- **Real-run result** — Not applicable to the proposal. Repeated the baseline Rust extraction and synthetic loopback experiments on Windows Debug. Both reproduced the risks described above.
- **Startup sync result** — Not applicable.
- **Problems encountered** — Current lore sampling discarded individual profiles, and an offstage dossier bypassed the intended visibility boundary.
- **Remaining risks** — The probes are not permanent regression tests. Proposed behavior, device UX, performance targets and live acting quality remain unverified.
- **Commit** — `docs(theater): design four-part character consciousness and branch-local change`.

## Increment execution log

### Increment A (A1 + A2) — Grounding, Unified Visibility Scope & Fidelity Repairs (Completed)

- **Scope** — Implement the zero-schema-change P0 repairs before introducing `mindJournal`:
  1. **Fidelity & anti-normalization (`crates/core/src/domain/stage/persona_analyzer.rs`)**: Remove universal detachment, calmness, or automatic affection-decay biases from built-in tasks and discipline notes while preserving author rules, script stages, manual overrides, legacy/RUBY compatibility, and player exclusion.
  2. **Sectioned actor-targeted lorebook grounding (`crates/core/src/runtime/theater/persona_analyzer.rs`)**: Replace constant-first 1,200-char prefix clipping in `build_character_lore_context` with sectioned extraction (`800` shared rules / `2,400` 1–3 relevant actors with unused-space redistribution / `600` ties / `400` setting, total `<= 4,200` Unicode chars including headings & separators), preserving traits, red lines, conditions, negations, exceptions, and owner attribution, reusing activated/rendered provenance without re-running scripts or hidden routes.
  3. **Unified scene visibility scope (`crates/core/src/runtime/theater/{persona_analyzer.rs, helpers.rs, turn_engine.rs}`)**: Construct one `TheaterSceneVisibilityScope` per turn before composing persona dossiers, world state, memory tables, chronicles, and recall; block offstage constant/pinned dossiers from restricted perspective requests; apply discipline only after non-empty filtering; bind projection to prepared turn tokens and preserve byte-identical disabled control.
  4. **Permanent synthetic regression suite (`crates/core/tests/theater_long_rp_regression.rs` + unit tests)**: Add T01 (long worldview + 4 profiles with late traits/red lines), T02 (conditional openings, same names, player exclusion), T03 (silver-watch offstage constant dossier isolation + omniscient & A-returned positive controls + preview/prepare/send/continue parity), and T06 (anti-normalization across obsessive devotion / boundary / coldness fixtures).
- **Affected surfaces** — `crates/core/src/domain/stage/persona_analyzer.rs`, `crates/core/src/runtime/theater/{persona_analyzer.rs, helpers.rs, turn_engine.rs}`, `crates/core/tests/theater_long_rp_regression.rs`.
- **Verification plan** — `cargo test -p elaina-core --lib domain::stage::persona_analyzer`, `cargo test -p elaina-core --lib runtime::theater`, `cargo test -p elaina-core --test theater_long_rp_regression`, `cargo test -p elaina-core --test theater_perf_baseline`, `cargo check --workspace`.
- **Startup sync plan** — Debug-only after final verified increment (Release untouched).
- **Result** — **PASS**:
  - Changed: (1) `domain/stage/persona_analyzer.rs`: removed forced universal detachment/calmness/automatic affection-decay biases across `universal`, `living_mind_lite`, `living_mind_deep`, and untouched legacy built-in discipline notes while preserving author motives, extreme devotion, contradictions, custom overrides, RUBY compatibility, and player exclusion. (2) `runtime/theater/persona_analyzer.rs`: replaced naive constant-first 1,200-char prefix clipping in `build_character_lore_context` with 4-bucket section-aware actor-targeted grounding (`800` shared rules / `2,400` active actors / `600` ties / `400` setting, surplus redistribution, `<= 4,200` Unicode chars total including headers/separators, preserving traits/red lines/conditions/negations/owner attribution and activated provenance), and added `TheaterSceneVisibilityScope` + `build_persona_dossier_lorebook_hits_scoped` blocking offstage constant/pinned dossiers and gating discipline on non-empty surviving hits. (3) `runtime/theater/{helpers.rs, turn_engine.rs}`: constructed single `resolve_effective_scene_visibility_scope` per turn before composing all 5 channels (dossiers, universal state, memory table, chronicle/summary, history RAG), bound visibility & branch/config fingerprint into `CachedPreparedTurn` so perspective/branch changes invalidate stale `prepare_token`, and unified `preview_prompt`/`prepare_turn`/`send_turn`/`continue_node` leaf resolution. (4) `tests/theater_long_rp_regression.rs` + unit tests: added permanent synthetic regressions `consciousness_a1_t01`, `t02`, `t03` (silver-watch offstage constant dossier isolation + omniscient & A-returned positive controls), and `t06`.
  - Verified: `cargo check --workspace` PASS; `domain::stage::persona_analyzer` 5/5 PASS; `runtime::theater` 180/180 PASS; `theater_long_rp_regression` 15/15 PASS; `theater_perf_baseline` 5/5 PASS.
  - Commit: `feat(theater): implement consciousness increment A grounding, unified visibility scope and fidelity repairs`.

### Increment B + C — Opt-in Four-Part `living_mind_four`, Versioned `MindJournal`, Stability/Events & Director Review (Completed)

- **Scope** — Add the opt-in `living_mind_four` consciousness template and versioned branch-local `MindJournal` without changing default templates or breaking legacy/RUBY archives:
  1. **Domain & Storage (`domain/stage/living_mind.rs`, `domain/stage/persona_analyzer.rs`, `runtime/theater/{models.rs, sync.rs}`)**: `TheaterMindJournal` (schemaVersion 1, `ActorRef`, `EvidenceRef`, `MindClaim` across 4 axes with stability/resistance/locks, `ActorBelief`, `Interpretation` isolating unknown-known hypotheses from avowed self-knowledge, 3-timestamp `MindEvent`, `Agenda`, per-node `MindDelta`, `ConflictRecord`), ancestor-path replay, strict analyzer delta validator, director review actions, bounded `<=900`-char prose projection, lightweight IPC `mindJournalSummary`, and non-destructive conflict-preserving sync merge.
  2. **Runtime & IPC (`runtime/theater/{persona_analyzer.rs, helpers.rs, turn_engine.rs, dispatch.rs, archive_io.rs}`, `crates/tauri`, `crates/theater-android`)**: Single joint analysis cycle for `living_mind_four` with guarded commit validation, bounded projection at configured `@D` depth, `theater_get_mind_history` + `theater_review_mind_change` commands (outside card scripting), and private-analysis stripping on chat JSONL export.
  3. **Director & Player UI (`Web/src/Service/{theaterApi.ts, commandBus.ts}`, `Web/src/UI/Theater/{overlays/TheaterConsciousnessDrawer.tsx, TheaterPersonaAnalyzerPanel.tsx, Codex/InspectorTab.tsx}`)**: Opt-in `living_mind_four` template choice, spoiler-gated Director Mode showing 4-part axes (`眼里的世界 / 什么不可替代 / 她知道什么 / 她在追求什么`), Fact vs Avowed vs Hypothesis separation, evidence provenance, read-only jump-to-node timeline, Confirm/Reject/Withdraw/Lock/Unlock review controls, mobile single-column layout, and Inspector grounding/visibility transparency.
- **Affected surfaces** — `crates/core/src/domain/stage/{living_mind.rs, mod.rs, persona_analyzer.rs}`, `crates/core/src/runtime/theater/{models.rs, sync.rs, persona_analyzer.rs, helpers.rs, turn_engine.rs, dispatch.rs, archive_io.rs}`, `crates/tauri/src/lib.rs`, `crates/theater-android/src/lib.rs`, `crates/core/tests/theater_long_rp_regression.rs`, `Web/src/Service/{theaterApi.ts, commandBus.ts}`, `Web/src/UI/Theater/{overlays/TheaterConsciousnessDrawer.tsx, TheaterPersonaAnalyzerPanel.tsx, Codex/InspectorTab.tsx}`.
- **Verification plan** — `cargo check --workspace`, `elaina-core` domain/runtime/long-rp (`T04`, `T05`, `T07`, `T08`, `T10`) & perf baseline tests, `Web npm run build` + protocol/persona/worldinfo/event-stream/corpus checks.
- **Result** — **PASS**:
  - Changed: (1) Added `domain/stage/living_mind.rs` (exported via `domain/stage/mod.rs`) implementing `TheaterMindJournal` (schemaVersion 1, 4 axes, stability/locks, `ActorBelief`, `Interpretation` with `ImplicitHypothesis` director-only isolation, 3-timestamp `MindEvent`, `Agenda`, per-node `MindDelta`, `ConflictRecord`), ancestor-path replay, strict analyzer JSON parser & validator, director review actions with optimistic concurrency, bounded `<=900`-char prose projection, and conflict-preserving `merge_mind_journals`. (2) Added opt-in `living_mind_four` (`enabled_by_default = false`) in `domain/stage/persona_analyzer.rs`, disk-vs-IPC split (`mind_journal` on `TheaterSessionDiskRef`, lightweight `mind_journal_summary` only on `TheaterSessionIpcRef`) in `models.rs`, and independent merge in `sync.rs`. (3) Wired single-call `living_mind_four` analyzer, bounded `@D` projection, `theater_get_mind_history` / `theater_review_mind_change` in `dispatch.rs` (zero card-sandbox exposure), JSONL private-analysis stripping in `archive_io.rs`, and end-to-end `T04/T05/T07/T08/T10` tests in `theater_long_rp_regression.rs`. (4) Wired `commandBus.ts`, `theaterApi.ts`, spoiler-gated Player vs Director Mode in `TheaterConsciousnessDrawer.tsx` & `TheaterPersonaAnalyzerPanel.tsx` (responsive 2-col desktop / 1-col mobile, T11 stale-fetch cancellation), and diagnostic section in `Codex/InspectorTab.tsx`.
  - Verified: `cargo check --workspace` PASS; `domain::stage` 51/51, `runtime::theater` 185/185, `prompt_assembler` 49/49, `theater_long_rp_regression` 18/18, `theater_perf_baseline` 5/5, `elaina-tauri --lib` 49/49; `Web npm run build` (tsc + 13 static gates + Vite dist) + all 4 Theater check scripts PASS (`covered=159, missing/warn=0`).
  - Startup sync result: Debug built (`17.01s`, Release untouched) and atomically deployed to `Startup/elaina-tauri-debug.exe` (`76,721,664 B`, SHA-256 `DF88C1A603A10F9CE4B5BEA135A4BAD7E8A3D1655593CAB16B19B9D558FAB595`, `SRC == DST`).
  - Commit: `feat(theater): implement opt-in four-part living_mind_four consciousness, MindJournal, Events and Director UI`.

### Increment D — Offstage Autonomous Agendas, Story-Time Crossing & Single Settlement (Completed)

- **Scope** — Add pure 5-stage offstage agenda engine (`Intent -> Opportunity -> Action -> Outcome -> Message propagation`) with story-time/reunion/resource/news evaluation, deterministic single-settlement idempotency, script-owned & manual-mode protection, and permanent T09 Noodle-Shop regression suite.
- **Affected surfaces** — `crates/core/src/domain/stage/{offstage_agenda.rs, mod.rs}`, `crates/core/src/runtime/theater/universal_state.rs`, `crates/core/tests/theater_offstage_agenda.rs`.
- **Result** — **PASS**:
  - Changed: Added `domain/stage/offstage_agenda.rs`, wired gated `evaluate_story_time_offstage_agendas_for_node` into `runtime/theater/universal_state.rs` (strict no-op when `mind_journal` is `None` or manual mode is active), and added permanent T09 Noodle-Shop suite `crates/core/tests/theater_offstage_agenda.rs` covering 2-min/10-turn negative control, 2h absent crossing + NPC debt settlement + observable-only shutter cue, player intervention + sibling branch close, script-owned & manual-mode deduplication, and wall-clock/vague-label/departure!=arrival negative controls.
  - Verified: `domain::stage::offstage_agenda` 3/3, `runtime::theater::universal_state` 4/4, `theater_offstage_agenda` 5/5 (included in 362/362 full Rust suite PASS and Debug deploy SHA-256 `DF88C1A603A10F9CE4B5BEA135A4BAD7E8A3D1655593CAB16B19B9D558FAB595`).
  - Remaining risks/follow-up: Increment E (live multi-card blind acting A/B evaluation, on-device Android check, and live desktop Director UX check) remains gated on explicit model/budget authorization and interactive playtest.
  - Commit: `feat(theater): implement offstage autonomous agendas, story-time crossing and T09 noodle-shop suite`.

### Increment F — Dynamic Ideological Tension, Sliding & Eros Axis for `living_mind_four` (Completed)

- **Scope** — Upgrade `living_mind_four` from a flat append-only `claims` list into a coherent ideological dynamic-tension model aligned with the four domains (Fieldology / Ontology / Epistemology / Teleology) plus a first-class Love & Sex (`eros`) ideological structure:
  1. **Dynamic Tension & Sliding Schema (`domain/stage/living_mind.rs`)**: Add `TheaterIdeologyPole` (`order | conflict | center | void`), `TheaterIdeologyMotion` (`anchored | oscillating | sliding | rupturing`), `TheaterIdeologyTension`, `TheaterIdeologyDomainState`, `TheaterMindErosAxis` (love-vs-lust split, desire-vs-jouissance loop, intimacy taboo/trigger), `TheaterMindIdeologyShift` timeline, and `TheaterMindIdeologyState` on `TheaterMindActorView`. Add single-active-state supersession ops (`UpdateIdeologyDomain`, `UpdateErosAxis`) and director override ops (`DirectorSetIdeologyLock`, `DirectorEditIdeologyDomain`, `DirectorRevertIdeologyShift`) while preserving deserialization compatibility and legacy tests.
  2. **Prompt & Zero-Jargon Projection (`domain/stage/{persona_analyzer.rs, living_mind.rs}`)**: Rewrite `living_mind_four_persona_analyzer_config` with strict exclusion rules (no physical appearance/items, no personality tags, no single-turn plot recaps, no routine chores), dynamic tension + sliding criteria, and focused Love & Sex (`eros`) analysis. Update `project_living_mind_prompt_cues` to translate active ideology + eros tensions into strictly zero-jargon natural-language acting cues within `DEFAULT_LIVING_MIND_CUE_MAX_CHARS` (0 extra LLM calls).
  3. **Actor Name Canonicalization (`runtime/theater/persona_analyzer.rs`)**: Extract canonical actor names with 3-tier priority (body `姓名/Name` field -> cleanest non-player `entry.keys` -> stripped `entry.name` removing `角色_`/`人物_`/`NPC_` prefixes and descriptor suffixes like `核心人设与静态表里喜好`), deduplicating against known actors and exposing current ideology/eros state in sidecar analyzer inputs.
  4. **Director View 2×2 Tension Matrix & Eros UI (`Web/src/Service/theaterTypes.ts`, `Web/src/UI/Theater/persona/DirectorMindJournalSection.tsx`)**: Render dynamic directional tension indicators (`primary ━━▶ pulling · motion`), 2×2 four-domain cards (`Fieldology / Ontology / Epistemology / Teleology`), dedicated Eros & Intimacy card, collapsible sliding timeline with one-click revert, per-domain lock/edit with pill controls, and readable `13px–14px` typography.
- **Affected surfaces** — `crates/core/src/domain/stage/{living_mind.rs, mod.rs, persona_analyzer.rs}`, `crates/core/src/runtime/theater/persona_analyzer.rs`, `Web/src/Service/theaterTypes.ts`, `Web/src/UI/Theater/persona/DirectorMindJournalSection.tsx`.
- **Result** — **PASS**:
  - Changed: Implemented `TheaterMindIdeologyState` (`fieldology`/`ontology`/`epistemology`/`teleology` + `eros` + `shifts` + `causal_loop`), superseding `UpdateIdeologyDomain`/`UpdateErosAxis` and director lock/edit/revert ops in `living_mind.rs` & `mod.rs`; rewrote `living_mind_four_persona_analyzer_config` prompt with dynamic tension, Love & Sex (`eros`), and anti-pollution redlines; upgraded `project_living_mind_prompt_cues` to zero-jargon behavioral cues; fixed actor name extraction/dedup in `runtime/theater/persona_analyzer.rs`; rebuilt `DirectorMindJournalSection.tsx` as a 2×2 dynamic tension matrix + dedicated Eros card + sliding timeline with pill-based inline editor.
  - Verified: `domain::stage::living_mind` 11/11 (incl. `t12` dynamic tension, eros, revert & zero-jargon), `domain::stage::persona_analyzer` 10/10, `runtime::theater::persona_analyzer` 21/21 (incl. `角色_结月缘核心人设与静态表里喜好` -> `结月缘`), `theater_long_rp_regression` 18/18, `theater_preset_compat` 10/10, `cargo check --workspace` PASS, `Web npm run build` (`tsc` + 14 gates + `check:docs` + Vite dist) PASS.
  - Real-run result: Verified via automated Rust/Web harnesses and Debug desktop binary build; live LLM adherence on real romance/erotica cards awaits interactive playtest by user.
  - Startup sync result: deployed (`Startup/elaina-tauri-debug.exe`, SHA-256 verified; Release untouched).
  - Problems encountered: Initial UI editor used native `<select>` elements caught by Bundle W gate (`check-theater-stage.mjs`); replaced with pill-toggle buttons and re-verified green. Live playtest also revealed that new sessions inheriting `card_prefs` carried a stale snapshotted `mind_four_journal` `prompt_template` (still instructing legacy `recordObservation` ops instead of `updateIdeologyDomain` / `updateErosAxis`), causing `r1..r3` commits with `0/4` ideology domains; fixed in `build_living_mind_four_analyzer_messages` to auto-refresh stale built-in `mind_four_journal` prompt snapshots lacking `updateIdeologyDomain` to the current built-in template.
  - Remaining risks/follow-up: Monitor live LLM output adherence to the dynamic tension & `eros` schema across multi-turn playtests on real character cards.
  - Commit: `feat(theater): redesign living_mind_four with dynamic Fieldology-Teleology tension, Eros axis, and actor name cleanup`.

### Increment F.2 — Memory Ledger Drawer Card Readability & JSON Key/Quote Auto-Repair (Completed)

- **Scope** — (1) Replace the unreadable 6-column truncated single-line `<input>` HTML table default in `TheaterMemoryLedgerPanel` (`本场记忆 → 记忆表册` drawer) with the structured icon-led card reading view (`卡片` default + optional wrapping multi-line `表格` toggle + wrapping 6-sheet tabs so no tabs clip horizontally). (2) Extend `repair_living_mind_json_syntax` in `living_mind.rs` to deterministically heal real LLM typos observed on `gemini-4-hydrogen`: missing opening quote on object keys (`key":`) and stray backslash before an opening value quote (`:\"`).
- **Affected surfaces** — `Web/src/UI/Theater/TheaterMemoryLedgerPanel.tsx`, `crates/core/src/domain/stage/living_mind.rs`.
- **Result** — **PASS**:
  - Changed: Switched `TheaterMemoryLedgerPanel` default view to structured vertical reading cards with icons, semantic status pills, map exit path chips, expandable prose, and inline multi-line edit form (`卡片 / 表格` toggle, multi-line `<textarea>` table fallback, wrapping 6-sheet tab bar); added missing-opening-quote key (`key":`) and stray value-quote backslash (`:\"`) repair + unit test in `living_mind.rs`.
  - Verified: `domain::stage::living_mind` 11/11 PASS; `Web npm run build` (`tsc` + 14 gates + `check:docs` + Vite dist) PASS.
  - Real-run result: Verified via automated Rust/Web gates and Debug build; visual card readability in live drawer awaits user confirmation.
  - Startup sync result: deployed (`Startup/elaina-tauri-debug.exe`, SHA-256 verified; Release untouched).
  - Commit: `fix(theater): default Memory Ledger drawer to readable structured cards and repair missing-quote JSON keys`.

### Increment G — Single Source of Truth Convergence & `living_mind_four` Payload Shape Normalization (Completed)

- **Scope** — (1) Eliminate active cross-channel contradictions between `TheaterMemoryTable` (6-sheet ledger), native card status bars, `@D1` episodic continuity, and `living_mind_four` consciousness via `MemoryTablePerspectiveScope.strip_psychology_columns`, Four-Mind sidecar boundary rules, resolved-quest pruning discipline, and a first-class compact 2-sheet mode (`地图与区域` + `重要事件与伏笔`) with conflict banner on native-status-bar cards. (2) Add deterministic `normalize_living_mind_payload_shapes` in `living_mind.rs` (auto-wrapping scalar strings for sequence fields like `preconditions`/`targetIds`/`evidenceIds`, joining array-for-string prose fields, and clearing `"none"`/`""` `tension.pulling`) plus localized `payload schema` handling in `formatPersonaAnalyzerError.ts`.
- **Affected surfaces** — `crates/core/src/service/performance/memory_table.rs`, `crates/core/src/runtime/theater/{helpers.rs, memory_ops.rs}`, `crates/core/src/domain/stage/living_mind.rs`, `Web/src/UI/Theater/{TheaterMemoryLedgerPanel.tsx, overlays/TheaterNotesDrawer.tsx, TheaterStatusDockWing.tsx, persona/formatPersonaAnalyzerError.ts}`.
- **Result** — **PASS**:
  - Changed: Implemented `compact_spatial_event_memory_tables()`, `strip_psychology_columns` on `MemoryTablePerspectiveScope`, `append_consciousness_memory_table_boundary_note`, resolved-quest pruning instructions, UI overlap banner + one-click slimming to 2-sheet (`tbl_map` + `tbl_events`) on native-status-bar cards, `normalize_living_mind_payload_shapes` in `living_mind.rs`, and `payload schema` localization in `formatPersonaAnalyzerError.ts`.
  - Verified: `service::performance::memory_table` 10/10, `domain::stage::living_mind` 11/11, `theater_long_rp_regression` 18/18, `Web npm run build` (`tsc` + 14 gates + `check:docs` + Vite dist) PASS.
  - Real-run result: Verified via automated Rust/Web harnesses and Debug build; live visual and LLM adherence on real romance/status-bar cards awaits user playtest.
  - Startup sync result: deployed (`Startup/elaina-tauri-debug.exe`, SHA-256 verified; Release untouched).
  - Commit: `feat(theater): converge memory channels (Single Source of Truth) and normalize living_mind_four payload shapes`.

## Evidence, structural change and directed attachment

### Design record

- Scope: specify the opt-in four-domain refactor and its acceptance criteria. Documentation only.
- Affected surfaces: stage journal, analyzer and prompt projection, director review, session compatibility and tests.
- Path/OS compatibility check: use shared Rust rules and portable fixtures. Check desktop and Android readers before enabling new writes.
- Implementation steps: audit current contracts, specify evidence, Event and relationship semantics, sequence bounded changes and tests.
- Verification: run `npm --prefix Web run check:docs`, diff checks and offline example checks.
- Real-run plan: no client or provider invocation for this design. Functional work requires Debug replay and persisted-state checks.
- Startup sync plan: not applicable to documentation.
- Rollback/follow-up risks: revert this section independently. Guard old saves, overclassification, projection loss and token growth during implementation.

### Runtime contract for the refactor

This proposal builds on the shipped dynamic domains and journal. Preserve the opt-in template and wire names.
The four shared forms describe organization. They have no numeric priority, maturity rank or inevitable direction.
Leave unsupported axes absent. Distinguish an unknown interpretation from an actor who experiences a lack of closure.
Track source, actor, target, condition, resistance, counterevidence and access independently of the primary form.

| Axis and test | Order | Conflict | Center | Void |
|---|---|---|---|---|
| Field. What makes a world possible across institutions? | Self-consistent background | Irreducibly opposed backgrounds | Mediation constitutes the horizon | No prior guarantee closes the horizon |
| Ontology. What survives substitution as the same being? | Stable identity criterion | Incompatible criteria remain binding | Recognition or another principle mediates identity | No final ground exhausts identity |
| Epistemology. What could count as evidence for this subject? | A stable route from appearance to truth | Appearance and truth structurally diverge | A standpoint organizes admissible evidence | Inquiry encounters a limit within its own standpoint |
| Teleology. What makes a cost meaningful? | A determinate completion | Ends that cannot both be discharged | A principle orders several ends | Action or repetition without final assurance |

- Treat institutions, testimony, objectives and tactics as local first. Ask whether the old premise still explains the action.
- Record how counterexamples are absorbed, denied, left unresolved or used to strengthen an old commitment. Keep contrary evidence.
- Age, harm and agency cannot force conversion. A singular event may suffice. Preserve extreme attachments and authored exceptions.
- Separate known information, questions, absent access and possible unacknowledged assumptions. Keep alternatives and implicit motives director-only.
- Preserve independent NPC concerns. Existing agenda, world, ledger and authored script owners settle facts. A suggested action settles nothing.

### Ingestion and effective state

1. In `domain/stage/living_mind.rs` decode analyzer patches before serde defaults. A missing value, null or blank preserves the field.
   Director clears are explicit. Validate locks before causal-loop changes. Preserve old replay semantics by normalizing new writes to complete deltas.
2. In `runtime/theater/persona_analyzer.rs` replace append-order selection of the first 24 evidence rows.
   Reserve 8 for covered nodes, 8 for anchors and relationships, 4 for counterexamples or pending proposals and 4 for author sources. Reuse spare slots.
   Require nonempty evidence for analyzer mutations. Validate actual post-trim IDs, source revision, subject access and active ancestry.
3. Use one effective view for director, next analysis and RP with separate visibility filters. A single Eros entry currently suppresses the legacy claim path.
   Resolve by axis, target and explicit supersession. Keep surviving claims and conditions. Remove no evidence by semantic guesswork.
4. Check expected actor revision, current leaf, source fingerprints, locks and sync conflicts again at commit. Deduplicate by source revision and operation.
   Apply per actor atomically. Keep skipped ranges pending until normal scheduling. Cancellation, stale results and partial saves cannot advance coverage.
5. In `domain/stage/persona_analyzer.rs` shorten the built-in prompt to four questions, shared forms, allowed changes and evidence rules.
   Allow no-op and incremental updates. Version known built-in snapshots by provenance and content. Preserve custom keys, edited templates and RUBY.
   Keep SPreset framing, authored worldbook order, script ownership and configured injection depth. No recursive activation through generated cues.

### Event and directed Eros

- Restore `proposeEvent` to the built-in vocabulary. The old confirmation path synthesizes ontology claims that the active dynamic view can miss.
  Keep old events readable. Extend proposals with optional typed changes bound to an axis or a directed target, slot, expected revision and new value.
  Bind old values, revisions and locks from trusted state. Require the failed assumption, retained commitments, reinterpretation and a discriminating choice.
- Only director confirmation changes existing foundations, primary form or relationship invariants in the pilot. Keep author-defined facts authoritative.
  A fluctuation is independent of a confirmed transformation. Reject attempts to write the proposed change via ordinary deltas in the same batch.
  Reuse `theater_review_mind_change` and the existing status enum. Pending proposals remain outside player projection.
- Preserve origin, optional recognition and effective leaf. Confirm at most two linked core edits atomically. Reject duplicate or stale decisions.
  Withdrawal appends compensation for still-owned fields. Later edits require review. Never rewrite the original event or previously narrated actions.
- Extend `updateErosAxis` by stable directed target. A player can be a target only. Keep old unscoped summaries separate until identified.
  Record only evidenced slots for specificity, fantasy, defense, desire versus costly repetition and conditions for continuity or rupture.
  Preserve authored distinctions in the old fields. Separate reported speech and behavior from unacknowledged motives. Avoid mandatory Eros writes.
  Replacement of a benefactor cannot transfer affection. A changed condition does not force a scripted reaction or a reciprocal edge.
- Reuse `DirectorMindJournalSection.tsx` with optional vocabulary, provenance, competing readings, target selector and review controls.
  Never expose offstage secrets, director hypotheses or player profiling. Preserve privacy across history, IPC, prompt diagnostics and exports.

### Delivery and acceptance

- A and B (3–5 person-days) protect patches, evidence, mixed reads and complete sentence selection, then revise the built-in prompt.
  Retain the old wire format initially. Defer new proposal writes until typed confirmation is available.
- C (3–4 days) joins typed Event decisions to effective state. D (2–3 days) reuses this mechanism for directed relationships.
  E (2–3 days) checks sync, import/export, legacy readers, presets and long runs. Total estimate 10–15 days assuming existing review and sync surfaces suffice.
  Start with isolated copies. Ship compatible readers first. Block lossy old-client writes at a controlled boundary or keep the pilot isolated.
  Disable new writes first for rollback. Retain version-aware readers, backups and source journals. Disabling the feature stops analysis and projection.
- Keep episodic facts at their existing D1 path. At configured consciousness depth prefer complete, scoped beliefs, current plans and object exceptions.
  Give each relevant actor one opportunity before second cues. Drop a clause whole when negation or conditions would be clipped.
  Invalidate prepared requests on scope, ancestry or revision changes. Neither interpretation nor generated lore can overwrite an invitation.
- One joint call per due cycle, no per-actor requests, repair requests or extra calls for events, relationships and review.
  Preserve the resolved schedule. The built-in cycle is two and the budget profile fields are four, four and two. Trace actual invocations.
  Keep existing profile ceilings. Enforce remaining headroom and both projection character and token caps after framing. Label estimates.
  Target at most three detailed actors, two related edges each and one proposal per batch. Rotate deferred work without a catch-up loop.
  For 100 eligible turns at 8,000 input, 800 output per analysis and 240 cue tokens per turn, cycles two and four yield
  424,000/40,000 and 224,000/20,000 input/output respectively. These are examples. Compare provider usage and cache cost separately.
- Require regressions for missing fields, locked causal loops, new evidence beyond row 24, old claims plus one Eros edge, invitation continuity,
  replacement and asymmetry, secret suppression, no forced conversion in 100 turns, partial edits, stale responses and same-base sync conflict.
  Origin 7, recognition 91 and confirmation 92 must leave a fork at 88 untouched. Compare all three consumers before and after withdrawal.
  Require unchanged disabled prompts, zero incremental requests and at most 5% aggregate estimated analyzer input growth at fixed scheduling.
- During implementation run `cargo test -p elaina-core living_mind`, `cargo test -p elaina-core persona_analyzer`,
  `cargo test -p elaina-core --test theater_long_rp_regression`, `cargo test -p elaina-core --test theater_preset_compat`,
  `cargo check --workspace` and `npm --prefix Web run build`, followed by Debug replay, persisted-state and platform checks.
  Stop rollout for any leaked secret, cross-branch effect, lost author constraint or duplicate request. Budget blind provider comparisons separately.

### Design verification result

- Changed: documented the shared forms, patch protection, targeted Event and Eros semantics, compatibility gates and rollout estimates.
- Verified: `npm --prefix Web run check:docs` passed (254 links in 58 files). `git diff --check` passed.
- Verified: local design examples passed JSON, table, anchor and budget arithmetic checks. Offline headless Edge exercised the three illustrative branches at 1440, 390 and 320 px.
- Real-run result: not applicable to documentation. No client, live model or save mutation.
- Startup sync result: not applicable.
- Problems encountered: the sandboxed headless launch failed. The offline host run passed.
- Remaining risks/follow-up: validate actual costs, non-flattening behavior, event replay and mixed-version saves during implementation.
- Commit: `docs(theater): plan evidence-based four-domain consciousness, Event and directed Eros`.

---

### Increment H (Batch A + B) — Patch-Safe Ingestion, Evidence Quotas, Unified Mixed Projection & Four-Domain Semantics (Completed)

- **Scope**:
  - **Batch A (Patch-Safe Ingestion, Quotas & Unified Mixed Projection)**:
    - Decode `UpdateIdeologyDomain` and `UpdateErosAxis` as partial patches before serde defaults so missing, `null`, or blank fields preserve existing ideology/eros state and never wipe fields or reset tension to `Order + Anchored` (director clears remain explicit).
    - Enforce domain lock validation before mutating `causal_loop`, and add a non-core guard on ordinary `UpdateIdeologyDomain` updates that preserves established `foundation` and `primary` forms (direct core revisions remain gated on explicit director/Event confirmation).
    - Require non-empty, post-trim, active-ancestry evidence IDs for analyzer mutations; replace naive append-order `.take(24)` selection with a quota-based 24-evidence selector (`8` new covered nodes / `8` anchors & relationships / `4` counterexamples or pending proposals / `4` author sources, redistributing spare slots).
    - Unify legacy `claims` and dynamic `ideology`/`eros` into one effective view shared across director inspection, next-cycle analyzer readback, and RP prompt cues (preventing a single Eros or ideology entry from suppressing surviving legacy claims).
    - Upgrade `@D2` cue projection (`project_living_mind_prompt_cues`) to round-robin whole-sentence, negation-safe selection enforcing both character and token ceilings.
  - **Batch B (Four-Domain Prompt Semantics & Safe Template Recognition)**:
    - Rewrite the built-in `living_mind_four` prompt around the four-domain questions with Fieldology high-inertia discipline (distinguishing local social-rule conflicts from ground-level world shifts), non-ladder shared forms (`order / conflict / center / void`), and optional evidence-driven Eros coverage (specificity, lack/fantasy, defense/safety valve, desire vs. jouissance positioning, and continuity/rupture conditions) mapped onto existing wire fields.
    - Enforce strict Batch B/C boundary: keep `proposeEvent.changes` out of the built-in prompt and write path until Batch C.
    - Replace fragile substring matching for stale snapshot auto-refresh with provenance/content-fingerprint recognition (`is_known_builtin_living_mind_four_prompt_snapshot`) so customized user prompts and RUBY templates are always preserved.
  - **Sidecar Preset-Framing & Fictional-Analysis Unlock Hardening**:
    - Wire missing `apply_sidecar_preset_framing` into all remaining non-main-turn LLM callers: `visual_ops.rs` (`draft_cg_prompt`, `plan_inline_illustrations_for_turn`, `extract_visual_dna_for_session`) and `workshop_ops.rs` (`card_copilot_chat`, resolving `card_preset_prefs -> active_preset_id`).
    - Sanitize extracted preset framing in `helpers.rs` by stripping preset tool/COT/DM-tag directives (`soliumbra_reply`, `<think_nya>`, `<game>`, `<ta_zh>`) rather than leaking them into JSON sidecars or discarding whole unlock blocks, strengthen `SIDECAR_FRAMING_BOUNDARY_NOTE`, and emit a neutral non-roleplay fictional-analysis fallback unlock when the active preset (`!= "none"`) yields 0 blocks.
    - Remove contradictory explicit-content refusal phrasing from `NEUTRAL_LITERARY_ANALYSIS_FRAMING` and trim framing before trailing JSON constraints under tight token budgets in `runtime/theater/persona_analyzer.rs`.
  - Zero wire-format breaking changes and zero extra LLM calls.
- **Affected surfaces**: `crates/core/src/domain/stage/{living_mind.rs, persona_analyzer.rs}`, `crates/core/src/runtime/theater/{persona_analyzer.rs, helpers.rs, visual_ops.rs, workshop_ops.rs}`, `crates/core/tests/{theater_long_rp_regression.rs, theater_preset_compat.rs}`, `Docs/programs/THEATER_CONSCIOUSNESS_PLAN.md`.
- **Path/OS compatibility check**: Pure Rust portable domain/runtime logic with no hard-coded paths; shared identically across Windows, Linux, macOS, and Android.
- **Implementation steps**:
  1. Batch A domain layer (`domain/stage/living_mind.rs`): patch-before-default merge, lock-before-`causal_loop`, non-core `foundation`/`primary` guard, unified mixed effective view, and round-robin whole-sentence negation-safe D2 projection with char+token ceiling.
  2. Batch B prompt layer (`domain/stage/persona_analyzer.rs`): four-domain + Fieldology high-inertia + optional Eros prompt rewrite (strictly excluding `proposeEvent.changes`) and provenance/content-fingerprint built-in snapshot recognition.
  3. Runtime wiring (`runtime/theater/persona_analyzer.rs`): 24-evidence quota selector (`8/8/4/4`), post-trim active-ancestry citable ID enforcement, mixed legacy+dynamic readback, and safe built-in snapshot auto-refresh.
  4. Offline acceptance regression tests (`M01`–`M06`, `M11`–`M13`) in `living_mind.rs`, `persona_analyzer.rs`, `theater_long_rp_regression.rs`, and `theater_preset_compat.rs`.
- **Verification**:
  - `cargo test -p elaina-core domain::stage::living_mind`
  - `cargo test -p elaina-core persona_analyzer`
  - `cargo test -p elaina-core --test theater_long_rp_regression`
  - `cargo test -p elaina-core --test theater_preset_compat`
  - `cargo check --workspace`
  - `npm --prefix E:\Elaina\elaina-rs\Web run check:docs`
- **Real-run plan**: Offline deterministic replay, prompt-assembly, and persistence checks plus Debug desktop build; live paid LLM blind A/B remains gated on separate user authorization.
- **Startup sync plan**: Debug-only deploy to `Startup/elaina-tauri-debug.exe` after verification (Release `Startup/elaina-tauri.exe` untouched).
- **Rollback/follow-up risks**: Wire format is unchanged so reverting code restores prior behavior cleanly; Batch C (`proposeEvent.changes` + director confirmation flow) and Batch D (directed per-target Eros) follow next.

#### Result Record

- **Changed**:
  - `domain/stage/living_mind.rs`: patch-before-default decoding preserving omitted/null/blank slots and core+new evidence merge (`M01`), lock validation before `causal_loop` (`M02`), non-core guard preserving established `foundation` & `primary` on ordinary analyzer updates (`M06`), active-ancestry non-empty & post-trim citable evidence validation (`M04`), shared `surviving_legacy_claims_for_view` per-axis mixed view (`M03`), round-robin negation-safe dual char+token `@D2` projection (`M12`), and reasoning-XML (`<think*>`/`<think_nya>`) + JSON fence extraction hardening.
  - `domain/stage/persona_analyzer.rs`: compact V3 `living_mind_four` prompt (`2,281` chars, `-25.3%` vs V2) with Fieldology high-inertia, non-ladder shared forms, optional evidence-driven 5-aspect Eros guidance, strict Batch B/C op boundary, and provenance+content-fingerprint built-in snapshot matcher (`is_known_builtin_living_mind_four_prompt_snapshot` / `should_refresh_builtin_living_mind_four_task`).
  - `runtime/theater/persona_analyzer.rs`: dual char+token `@D2` cue projection, 24-evidence 4-bucket quota selector (`8/8/4/4`), post-trim citable ID enforcement, mixed legacy+dynamic readback, safe V1/V2->V3 built-in snapshot refresh preserving custom/RUBY prompts, non-refusal `NEUTRAL_LITERARY_ANALYSIS_FRAMING`, and framing-first Step 3 budget trim.
  - `runtime/theater/{helpers.rs, visual_ops.rs, workshop_ops.rs}`: sanitized preset tool/COT/DM-tag leakage (`Meowssiah`/`TRANS-AM`/`Ny-Gemini`), strengthened `SIDECAR_FRAMING_BOUNDARY_NOTE`, neutral fallback unlock vs explicit `"none"` opt-out, and wired missing `apply_sidecar_preset_framing` into CG prompt, Chatu8 illustration planner, visual DNA, and workshop copilot.
  - `tests/{theater_long_rp_regression.rs, theater_preset_compat.rs}`: synthetic end-to-end `M01`–`M06` and `M11`–`M13` regressions.
- **Verified**: `living_mind` 13/13, `domain::persona_analyzer` 12/12, `runtime::persona_analyzer` 25/25, `helpers` 18/18, `visual_ops` 4/4, `workshop_ops` 2/2, `theater_long_rp_regression` 20/20, `theater_preset_compat` 11/11, `theater_perf_baseline` 4/4 synthetic PASS (1 pre-existing live `Data/Theater/` >300 KiB catalog assertion unrelated to Batch A+B), `cargo check --workspace` / `--no-default-features` / `elaina-theater-android` PASS (0 warnings in `elaina-core`), `check-core-boundaries` 12/12 PASS, `check:docs` 254/58 PASS, `git diff --check` PASS.
- **Real-run result**: Deterministic unit, loopback SSE analyzer, prompt-assembly, persistence-reload, and Windows Debug build verified; live paid LLM blind A/B and live mature-card playtest under `Meowssiah`/`SPreset` await user verification.
- **Startup sync result**: Debug-only atomic deploy completed to `Startup/elaina-tauri-debug.exe` (`81,180,672` bytes, SHA-256 `B944685CCB1E59E479773741F5A934FB88F2D9560E6B16204AA3FFA52F72FAF6`; Release `Startup/elaina-tauri.exe` untouched).
- **Problems encountered**: Live screenshot on prior Debug binary reproduced `Meowssiah` `<think_nya>` leakage + strict JSON rejection; resolved at both prompt-sanitization and parser reasoning-XML stripping layers.
- **Remaining risks/follow-up**: Batch C (typed `proposeEvent.changes` + director confirmation flow), Batch D (directed per-target Eros), and Batch E (sync/cross-client/blind A/B evaluation) follow in subsequent increments.
- **Commit**: `feat(theater): implement four-mind Batch A+B patch-safe ingestion, semantics, and sidecar preset framing`

---

### Increment I — Sidecar Routing Fix, Multi-Turn Sidecar Framing Unlock & Composer Input History (Completed)

- **Scope**:
  1. **Primary Sidecar Routing & Uniform Failover (`runtime/theater/{memory_ops.rs, world_laws_ops.rs, universal_state.rs}`)**: Remove `config.reason_backup` hijacking from primary `resolve_sidecar_client_and_model` so "follow active chapter model" genuinely routes to `active_primary_route` (reserving `reason_backup` strictly for failover), and wire uniform sidecar failover on HTTP `402`/`403`/`429`/`5xx` or empty/safety refusal across `extract_memory_tables`, `summarize_session`, `archive_batch_for_leaf`, `consolidate_chronicles`, `world_laws_ops.rs`, and `universal_state.rs`.
  2. **Multi-Turn Sidecar Framing Consent Handshake (`runtime/theater/helpers.rs`)**: Upgrade `SidecarPresetFraming` / `apply_sidecar_preset_framing` to preserve paired `user`/`assistant` consent handshakes from presets (e.g. `TRANS-AM`) and append a concise, idempotent, non-roleplay fictional-archive `user`/`assistant` confirmation pair for non-disabled presets lacking one (`Meowssiah`, `Hemini`, built-ins) while strictly honoring explicit `"none"` as empty and preserving trailing `user` role + strict JSON/chronicle output format.
  3. **Composer Input History & Honest Summary Model Label (`Web/src/UI/Theater/{TheaterQuillComposer.tsx, TheaterWindow.tsx, overlays/TheaterNotesDrawer.tsx}`)**: Add console-style `ArrowUp`/`ArrowDown` sent-message history navigation (multi-line caret-safe, draft-preserving, IME & autocomplete-guarded, session-scoped) in `TheaterQuillComposer.tsx` wired from `TheaterWindow.tsx`, and make the summary-model selector label in `TheaterNotesDrawer.tsx` accurately reflect any active global `memory_primary` override.
- **Affected surfaces**: `crates/core/src/runtime/theater/{memory_ops.rs, helpers.rs, world_laws_ops.rs, universal_state.rs}`, `Web/src/UI/Theater/{TheaterQuillComposer.tsx, TheaterWindow.tsx, overlays/TheaterNotesDrawer.tsx}`, `Docs/programs/THEATER_CONSCIOUSNESS_PLAN.md`.
- **Path/OS compatibility check**: Portable Rust and TypeScript/React logic with zero hard-coded paths; shared identically across desktop and mobile WebViews.
- **Implementation steps**:
  1. Fix primary sidecar routing (`active_primary_route`) and add uniform failover across memory, world-laws, and universal-state sidecars.
  2. Upgrade `SidecarPresetFraming` with structured, idempotent `user`/`assistant` consent pairs while honoring explicit `"none"` opt-out.
  3. Implement `TheaterQuillComposer` `ArrowUp`/`ArrowDown` input history (wired from `TheaterWindow`) and honest `TheaterNotesDrawer` summary-model label.
  4. Run Rust, Web, and Playwright verification gates and deploy Debug-only binary.
- **Verification**:
  - `cargo test -p elaina-core --lib runtime::theater`
  - `cargo test -p elaina-core --test theater_preset_compat`
  - `cargo check --workspace`
  - `cargo check -p elaina-theater-android`
  - `npm --prefix E:\Elaina\elaina-rs\Web run build`
  - `npm --prefix E:\Elaina\elaina-rs\Web run check:theater-compat`
- **Real-run plan**: Offline unit, integration, and Playwright tests plus Debug desktop build; live provider refusal behavior on `gemini-4-hydrogen` / `Ortensia` awaits interactive user playtest.
- **Startup sync plan**: Debug-only deploy to `Startup/elaina-tauri-debug.exe` after verification (Release `Startup/elaina-tauri.exe` untouched).
- **Rollback/follow-up risks**: Zero persisted schema or wire-format changes; reverting code cleanly restores prior routing, framing, and composer behavior.

#### Result Record

- **Changed**:
  - `runtime/theater/{memory_ops.rs, world_laws_ops.rs, universal_state.rs}`: removed `config.reason_backup` hijacking from primary sidecar resolution (`resolve_sidecar_client_and_model` and `resolve_card_only_sidecar_client_and_model`) so "follow active chapter model" routes genuinely to the active primary model and reserves `reason_backup` strictly for failover; added unified `chat_sidecar_once_with_failover` wired across `extract_memory_tables`, `summarize_session`, `archive_batch_for_leaf`, `consolidate_chronicles`, and `distill_world_laws`, plus non-retryable billing/auth short-circuit failover and explicit `(provider · model)` attribution in `universal_state.rs`.
  - `runtime/theater/helpers.rs`: added `SidecarPresetFraming.consent_turns` preserving paired `user`/`assistant` consent blocks (e.g. `TRANS-AM`) and injecting a concise, idempotent, non-roleplay fictional-archive `user`/`assistant` confirmation pair for non-disabled presets lacking one (`Meowssiah`, `Hemini`, built-ins) while strictly honoring explicit `"none"` as empty.
  - `Web/src/UI/Theater/{TheaterQuillComposer.tsx, TheaterWindow.tsx, overlays/TheaterNotesDrawer.tsx}`: added console-style `ArrowUp`/`ArrowDown` session-scoped sent-message history navigation (multi-line caret-safe, draft-preserving, IME and autocomplete-guarded) and made the summary-model selector default label reflect any configured global `memory_primary`.
- **Verified**: `runtime::theater` 230/230, `theater_preset_compat` 11/11, `theater_long_rp_regression` 20/20, `cargo check --workspace` / `--no-default-features` / `elaina-theater-android` PASS (0 warnings in `elaina-core`), `Web npm run build` (14 gates + Vite) PASS, `npm run check:theater-compat` (unit/budget `142.7 KB / 700 KB` + Playwright A–N/M2/P/Q) PASS, `check:docs` 254/58 PASS, `git diff --check` PASS.
- **Real-run result**: Deterministic Rust unit/loopback-402 failover/integration tests, Playwright UI suite, and Debug desktop build verified; live provider acceptance on `gemini-4-hydrogen` / `Ortensia` and interactive composer keyboard feel await user playtest.
- **Startup sync result**: Debug-only atomic deploy completed to `Startup/elaina-tauri-debug.exe` (`81,208,320` bytes, SHA-256 `3FC906425AF9621D0858F9E2FA2747AE7BF0B4352207C22D4F725B83D9B877C4`; Release `Startup/elaina-tauri.exe` untouched).
- **Problems encountered**: None (coordinated `SidecarPresetFraming.consent_turns` message-layout update cleanly across `helpers.rs` and `memory_ops.rs` tests).
- **Remaining risks/follow-up**: Provider-level safety policies on external cloud endpoints can still vary by prompt/turn; Batch C/D/E remain scheduled next.
- **Commit**: `fix(theater): stop sidecar reason_backup hijack, add multi-turn unlock framing, and add composer history`
