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
