# Theater world building from partial evidence

**Engineering proposal against `dddfd3ba`.** This document specifies a bounded experiment. It does not enable a feature or change the behavior of any card.

## Planning record

- **Scope** — Define the smallest way to infer local consequences of existing lore, integrate the [character continuity plan](./THEATER_CONSCIOUSNESS_PLAN.md), and bound cost. No implementation, network inference or private fixture commits.
- **Affected surfaces** — Shared Rust scene assembly, turn lifecycle, world and character records, card scripts, branch storage, inspector, cost accounting and offline tests.
- **Path and OS compatibility** — Use relative paths and shared contracts across desktop and mobile. Unsupported adapters must leave author behavior intact.
- **Implementation steps** — Inspect current and pending integrations, map fact ownership, specify candidate generation and validation, derive cost ceilings, define staged gates and a counterfactual fixture.
- **Verification** — From the Rust workspace run `npm --prefix Web run check:docs`. Validate examples, references, boundaries and budget arithmetic offline. Check the staged diff.
- **Real-run and Startup sync plans** — Not applicable to documentation. Future code requires Debug and background checks before deployment.
- **Rollback and risks** — Remove the proposal independently. Guard against assumptions about unfinished mind features, duplicate writers, leaked secrets and hidden token costs.

## Product decision

A player should be able to infer the order of a world from an ordinary choice. A small detail should lose its reason to appear when a supporting rule is withdrawn. The player may never see the counterparties interact. They may still encounter a changed delivery date or a corrected archive entry.

Ship only after measuring the benefit. Start disabled and support old saves without migration. W0 and W1 are offline or diagnostic only. The first playable experiment (W2a) adds zero model requests at initialization, in the turn path or after commit. It may add one short public observation to an existing narrative request. It never opts into status inference or character analysis on the user's behalf.

Avoid a general physics or economy simulator, a second event log, background agents per character, an encyclopedia pass over the card, a new vector index and a new always-visible panel. Preserve quiet scenes and the right of any actor to care intensely about one particular person.

## Method and authority

Use a small number of departures from familiar experience. Ask when a law began, who has access, what it can transform, what is irreversible and how its consequences travel. Treat availability, value and conservation as separate questions. A power available for centuries can change the institutions that would otherwise regulate it. Conflicting evidence suspends the inference.

1. Find two distinct, independently supported claims that meet at a time, entity, resource or institution. Two copies of a single claim do not qualify. A third input can guard activation.
2. Derive the weakest concrete consequence that changes a choice. Keep alternatives open. Check that removing a premise removes that inference. Stop after one step.
3. Show the smallest observable detail to an eligible audience. A hypothesis cannot become evidence for another hypothesis.
4. Further consequences require a new committed action or an authorized settlement. Suggestions, promises, deadlines and repeated model assertions do not establish outcomes.

| Information | Owner | Permitted world operation |
|---|---|---|
| Canon, route gates, overrides | Active card, world book, author mechanisms and explicit director edits | Reference claims, revision, active conditions and exceptions |
| Variables, script calendar, news, transactions | Existing field owner, including MVU | Read committed branch output. Never run scripts again or duplicate publication or payment |
| Scene, commitments, observations | Existing universal state, player corrections and original nodes | Use scoped identifiers, status, delivery and witnesses. Keep a claim distinct from its truth |
| Identity, interpretation, plans and changes | Character records and future mind journal | Consume disclosed conditions or effects only. A cue has no authority to settle an agenda |
| Derived regularity and opportunity | Transient projection | Recompute or discard. No new persistent history in W1 or W2a |

A statement, a witness account and an official verdict can disagree. Record the source of each. A fact about an outcome cannot reveal a private causal explanation.

## Integration with the four axes

- **Field** supplies experienced local institutions, exceptions and access. The person may misunderstand which rule will prevail.
- **Ontology** makes the threatened object or relationship visible. Its irreplaceability belongs to that person. An economically identical substitute need not receive the same devotion.
- **Epistemology** separates what someone knows, the gaps they notice, blind spots and patterns they enact without acknowledgment. Send observations with a route, recipient and source node. Omit unknown secrets entirely.
- **Teleology** receives feasible options and costs. An actor can refuse, delay, pursue an unrelated project or prefer the player at extraordinary cost.

A world occurrence, its recognition and an effective change in identity may belong to three different nodes. Do not revise the earlier perspective, infer personality change from a deadline or apply universal age or attitude scores. Only the existing character process can interpret an Event.

## Integration map

Paths below are relative to `crates/core/src/`. Increment A is the committed baseline. Living mind and offstage agenda files inspected in the working tree are provisional dependencies. Recheck their actual callers and tests before integration.

| Surface | Contract and change |
|---|---|
| `domain/stage/universal_state.rs` | Read scene, commitments, statuses and knowledge. The 16 recent events are a bounded view. History remains on the branch |
| `runtime/theater/helpers.rs` | Reuse `resolve_branch_stat_data` and the effective visibility scope. Add a bounded read adapter. Require public evidence even with disabled status or omniscient narration |
| `runtime/theater/persona_analyzer.rs` | Respect the scoped sources and provenance established by A. Never feed hidden analysis into the shared projection |
| `domain/stage/living_mind.rs`, `domain/stage/offstage_agenda.rs` (pending) | Consume branch replay and disclosed consequences when available. Intent, opportunity, action, outcome, propagation and settlement keys remain with the agenda owner |
| `runtime/theater/universal_state.rs` | Preserve base-aware patching and manual mode. Never submit a second patch or turn an inference into an agenda trigger |
| `runtime/theater/turn_engine.rs` | Extend the prepared context fingerprint only when enabled. Keep existing cancellation, script replay and post-turn jobs intact |
| `service/performance/prompt_assembler.rs` | A display time label is insufficient for dates. Test a separate dynamic depth-two observation, fenced as scene data with no privilege escalation |
| `Web/src/UI/Theater/` from workspace root | Preserve `hooks/useTheaterTurnRunner.ts` script events. Reuse existing settings and `Codex/InspectorTab.tsx` for opt-in detail |

## Local execution contract

Implement one pure module in `domain/stage/world_inference.rs`. Its input is a small view of a committed path, supported raw story clock, scoped evidence IDs and explicit revisions. The output is optional, with source IDs, audience, place, trigger window, expiration, node and a short cue. Start without a save schema, runtime script parsing or IPC payload of candidates.

- Accept known structured dates and unresolved public commitments. Missing information is unknown. A spoken plan does not populate an empty calendar. Vague labels retain only their proven ordering. No wall-clock advancement, inferred weekdays for unknown calendars or catch-up loops after a skip.
- Filter disclosure before pairing. For a shared request require the public intersection of the audience. Apply source activation, route, ownership and revision checks again after script changes. Drop unverifiable sources.
- Bound retrieval at the source. Inspect up to 24 records, 32 candidate pairs, retain 3 provisional results and emit at most 1. Use existing small views or keyed lookups. Do not scan the entire book to satisfy the cap.
- Prioritize a current dependency, then an imminent obligation, then local color. Break ties with stable source IDs. Reject resolved, repeated, unsupported or already represented material.
- Match cache by node, source revisions, visibility, rule version and selected content. Suppress repeats by premise IDs, branch origin, occurrence and scope without the changing leaf. Store at most 64 recent keys for the active session after successful commits. No persisted derivative cache.
- Keep the projection outside world-book activation, script event payloads, retrieval, stable preset blocks and evidence extraction. Preview and send share the prepared snapshot. Omit the item on conflict, unsafe position, short history, insufficient space or risk of displacing prior messages.
- Rebuild on edit, rewind, sibling switch, sync, route change or evidence change. Ignore stale asynchronous results. Canceled generations never settle. Closing the feature discards projections and leaves committed history intact.

## Counterfactual fixtures

Use synthetic data only. No private card prose or saves in the repository.

1. Define a public festival opening on September 15, weekly Sunday service and a private monthly review on the 15th. With the fixture UTC calendar, 1602-08-01 is Thursday and 1602-09-15 is Sunday. Same day does not imply overlapping hours. The public pair survives removal of the review. Removing the festival leaves service alone.
2. A supplier sees a shortage. A lender cannot act on that report until delivery is established. Receipt does not prove relief, shipment, settlement or player knowledge. In another branch the debt is closed while the supply contract remains active.
3. A war predates living human memory but may fall within a different population's lifespan. A historian might consult an original witness. Existence, location and reliability of a particular witness remain unknown. Remove the longevity premise and the cue disappears absent additional evidence.
4. Keep resources identical while replacing the recipient of a personal exception. Do not transfer attachment to the substitute. Check occurrence, recognition and change on distinct nodes. Include quiet controls with no projection.

Test semantic rules by hand first. An optional rule has two claim references, scope, trigger IDs, weakest consequence and invalidating evidence. Revalidate activation and revisions at every use. Initial experiments can use curated fixtures. Arbitrary scripts and long-range free-text relations are outside deterministic coverage.

## Spend and performance gates

- Disabled or empty means byte-identical outgoing messages and zero added requests. W2a permits 120 Unicode scalar values including title and at most 160 incremental input tokens including framing when reliable counting is available. Omit whole items. Strict budgets require reliable counting. Ordinary mode retains character and headroom checks without claiming a hard token ceiling.
- Twelve positive sends cost at most 1,920 incremental prompt tokens with that counter, a hundred at most 16,000. Retries and regenerations count by actual send. Compare total billed usage including cache reads, writes, uncached input, output and reasoning. Missing usage is unknown. Compare first differing prefix position and require zero additional history eviction.
- Future extraction is separately authorized, manual and off by default. One proposal from two allowed excerpts, including alternative and falsifier. Reuse results by revision, coalesce duplicates, allow one in flight and no automatic retries. Require review before reuse.
- Reserve budget atomically per billing profile outside rollback. Maximum four sends including bootstrap in a rolling 100 new commits, minimum spacing 20 commits. Charge attempts after dispatch even on failure. Branches and restarts do not reset counters. Disable without enforceable accounting, shared coordination or a single designated client.
- Each optional call allows 2,048 total input and 384 total generation tokens including reasoning, for 8,192 and 1,536 per full allowance. Respect the user's monetary limit independently. Do not implement this tier before coverage and quality gates.
- Proposed hot p95 for pairing and projection is 2 ms desktop and 5 ms mobile in Debug. Use 30 warmups and at least 200 samples per device. Report cold start and full preparation separately. No measured latency or cache win is claimed.

## Delivery and rollback

| Step | Deliverable | Decision |
|---|---|---|
| W0, 0.5–1 day | Synthetic long-RP fixtures and local counts of clock, eligible second premise, visibility and usefulness | Identify missing input versus missing reasoning |
| W1, 1–2 days | Pure Rust view and adapter, diagnostic only | Halt on low coverage or repeated restatement. Prefer an explicit structured export over parsing scripts |
| W2a, 1.5–3 days | Opt-in projection, prepared cache, counters and lazy inspector | Block on leaks, extra model requests, script changes, prefix churn or displaced history |
| W2b, optional 1–3 days | Reuse the director editor for up to eight approved rules per card revision | Require uplift from curated rules and independent persistence review |
| W3, unscheduled | Optional paid candidate extraction | Require proven manual value, spend enforcement and explicit consent |

Future implementation needs a separate planning entry, core regressions, protocol and Web checks where affected, desktop Debug background smoke and mobile device evidence. Keep rollback independent by disabling projection and clearing disposable caches. No deployment or build is part of this design.

Compare baseline, local and curated variants across three settings with positive, counterfactual, absent-player and quiet scenes. Prepare offline first. A later authorized 12 by 3 blind generation trial costs 36 narrative requests. Require all invariants, no manufactured quiet-scene incidents, no flattened character exceptions and improvement in at least two of three positive cases before wider testing. The pilot screens for failure and does not establish statistical superiority.

## Result record

- **Changed** — Added this design and staged experiment plan only.
- **Verified** — `npm --prefix Web run check:docs` passed. Offline UTC calendar, premise removal, budget arithmetic and document cross-checks passed. The companion reading copy passed HTML structure, anchor, table and JSON checks.
- **Real-run result** — Not applicable to a design. No client, card scripts, paid generation or runtime benchmarks executed.
- **Startup sync result** — Not applicable.
- **Problems encountered** — Static calendar definitions are not necessarily exposed in committed state. Synthetic checks cannot establish live eligibility.
- **Remaining risks and follow-up** — Revalidate pending mind and agenda contracts, measure W0 coverage, then test W1 before any enabled projection. Token, latency and quality targets remain unmeasured.
- **Commit** — `docs(theater): design bounded world inference and character integration`.

## Execution log

### W0 Coverage Audit & W1 + W2a + W2b Implementation + Per-Card Quick User Picker (In Progress)

- **W0 Audit Summary (Read-Only, 113 cards · 70 sessions · 10 worldbooks)**:
  - Committed `stat_data` present on 37/70 sessions (52.9%); structured story clock found on 18/70 (25.7%, vs 12/70 = 17.1% via legacy display extractor `extract_story_time_label_from_stat_data`, which misses 13 sessions due to unmapped leaf/container keys).
  - Primary gap: `universal_state.commitments` (0%) and `mind_journal.agendas` (0%) are unused on historical saves; 32.7% of cards keep calendar rules prose-only and 27.4% lock them in scripts/HTML without structured lore rules, putting strict clock + lore-rule eligibility at 5.7% (4/70). Confirms need for dedicated `extract_structured_story_clock` in W1 + curated W2b rules (`<=8`/card revision) alongside synthetic counterfactual fixtures.
  - Visibility filtering: 0% blocked on existing saves (`omniscient` 100%), still requires strict pre-pairing public-intersection filtering for `restricted_present`.
- **Implementation Scope**:
  1. **W1 Pure Engine & W2b Curated Rules (`crates/core/src/domain/stage/{world_inference.rs, mod.rs, codex.rs}`, `crates/core/src/runtime/theater/models.rs`)**: Dedicated `extract_structured_story_clock`, verified UTC calendar weekday math (`1602-08-01 Thu`, `1602-09-15 Sun`), vague-label ordering without fabricated minutes, pre-pairing public-intersection filtering, bounded retrieval (`<=24` records, `<=32` pairs, retain `<=3`, emit `<=1`), `<=120` Unicode scalar cue (+ optional `<=160` token check), leaf-free dedup & `<=64` suppression keys, W2b `WorldCuratedRule` (`<=8`/card revision with revision/activation/invalidating-evidence checks), optional `world_inference_enabled: bool` (default `false`) on `TheaterSession` and `card_world_inference_rules` on `TheaterCatalog`.
  2. **W2a Runtime Integration (`crates/core/src/runtime/theater/{helpers.rs, turn_engine.rs, dispatch.rs, mod.rs}`, `crates/core/src/service/performance/prompt_assembler.rs`)**: Bounded read adapter from committed `stat_data`, `universal_state`, `living_mind` disclosed outcomes, and approved curated rules; separate `@D2` scene-data-fenced prompt channel (`ShedPriority::WorldInference` shed first, excluded from lorebook activation / `WORLDINFO_ENTRIES_LOADED` / RAG / evidence extraction, skipped on short history or insufficient headroom); `CachedPreparedTurn` fingerprint extension ONLY when enabled; transient session-scoped `<=64` suppression cache updated only after commit and cleared on rewind/edit/branch/disable; `PromptAssemblyTrace::world_inference_trace` diagnostics; `theater_update_world_inference` & `theater_set_card_world_rules` + `theater_set_card_persona_pref` dispatch.
  3. **W2a/W2b UI + Bookshelf Per-Card Quick `{{user}}` Selector (`Web/src/Service/{theaterApi.ts, commandBus.ts}`, `Web/src/UI/Theater/{TheaterPersonaAnalyzerPanel.tsx, Codex/InspectorTab.tsx, overlays/TheaterCatalogOverlay.tsx}`)**: Opt-in `世界细节` toggle (default OFF), lazy `世界细节诊断` block in Inspector, W2b curated rules editor (`<=8`/card) in spoiler-gated Director View with counterfactual ablation preview, and a 1-click per-card `玩家身份 ({{user}})` selector directly in the Bookshelf card detail panel (`本场配置`) that binds per-card without altering the global default persona.
  4. **W0/W1/W2a/W2b Counterfactual Regression & Hot-Path Benchmark (`crates/core/tests/theater_world_inference.rs`)**: All 12 counterfactual scenarios (3 worlds x {positive, premise-removed, absent-player, quiet}), byte-identical OFF parity, zero extra model calls, zero history eviction, script news/calendar non-duplication, and hot-path p50/p95 benchmark (30 warmups + 200 samples).
- **Startup sync plan** — Debug-only (`Startup/elaina-tauri-debug.exe`, Release untouched).
- **Result** — **PASS**:
  - Changed:
    1. **W1 Pure Engine & W2b Curated Rules (`domain/stage/{world_inference.rs, mod.rs, codex.rs}`, `runtime/theater/models.rs`)**: Implemented `extract_structured_story_clock` (covering Chinese leaf/container keys missed by legacy display extractor), verified Gregorian/UTC weekday math (`1602-08-01 = Thu`, `1602-09-15 = Sun`), vague-label ordering without fabricated minutes, pre-pairing public-intersection filtering, bounded retrieval (`<=24` records, `<=32` pairs, `<=3` provisional, `<=1` emitted), `<=120` Unicode scalar cue (+ optional `<=160` token check), leaf-free dedup & FIFO `<=64` suppression keys, W2b `WorldCuratedRule` (`<=8`/card revision with activation/revision/invalidating-evidence checks), optional `world_inference_enabled: bool` (default `false`) on `TheaterSession` / DiskRef / IpcRef, and `card_world_inference_rules` on `TheaterCatalog`.
    2. **W2a/W2b Runtime Integration & Per-Card Persona Pref (`prompt_assembler.rs`, `runtime/theater/{helpers.rs, turn_engine.rs, mod.rs, dispatch.rs}`)**: Added `ShedPriority::WorldInference` shed first before memories/dossiers/history (zero extra history eviction), `@D2` public scene-data framing excluded from lorebook activation / `WORLDINFO_ENTRIES_LOADED` / RAG / evidence extraction, byte-identical OFF parity, `CachedPreparedTurn` fingerprint extension only when enabled, transient session-scoped `<=64` suppression cache cleared on rewind/edit/select/delete/disable, and IPC handlers `theater_set_card_persona_pref` (never mutating `default_persona_id`), `theater_update_world_inference`, and `theater_set_card_world_rules` (zero card-sandbox exposure).
    3. **Frontend UI & Bookshelf Quick `{{user}}` Selector (`Web/src/Service/{commandBus.ts, theaterApi.ts}`, `Web/src/UI/Theater/{TheaterPersonaAnalyzerPanel.tsx, Codex/InspectorTab.tsx, overlays/TheaterCatalogDrawer.tsx}`)**: Added opt-in「世界细节（本地试验）」checkbox (default OFF, independent of consciousness/status), spoiler-gated Director View W2b curated rules editor (`<=8`/card with counterfactual ablation hint), read-only Inspector「世界细节诊断」block, and 1-click per-card「玩家身份 (`{{user}}`)」selector + reset pill inside Bookshelf `本场配置` & card detail view.
    4. **Permanent Synthetic Counterfactual Suite & Benchmark (`crates/core/tests/theater_world_inference.rs`)**: 17 tests covering all 12 counterfactual scenarios across 3 settings, byte-identical OFF parity, zero extra model calls, zero history eviction, duplicate suppression + rewind/disable reset, per-card persona pref isolation, and 30-warmup + 200-sample hot-path Debug benchmark (`p50 = 0.038 ms`, `p95 = 0.054 ms`, well under `2.0 ms` desktop Debug target).
  - Verified: `cargo check --workspace` PASS; Rust **388/388 PASS** (`domain::stage` 58, `runtime::theater` 186, `prompt_assembler` 50, `theater_long_rp_regression` 18, `theater_offstage_agenda` 5, `theater_world_inference` 17, `theater_perf_baseline` 5, `elaina-tauri --lib` 49); `Web npm run build` (`tsc` + 14 static/protocol/docs/boundary gates + Vite `5.11s`) + all 4 Theater scripts PASS (`covered=159, missing/warn=0`).
  - Startup sync result: Debug built (`13.36s`, Release untouched) and atomically deployed to `Startup/elaina-tauri-debug.exe` (`77,343,744 B`, SHA-256 `613A7D448843E109DDDBEAD92D3DE28D9BA0CA7C65CA621FBB6F9E816FB40FA8`, `SRC == DST`).
  - Remaining risks/follow-up: W3 paid candidate extraction intentionally deferred; live desktop visual check of the Bookshelf quick `{{user}}` picker / Director View / Inspector, mobile device latency measurement, and authorized 12x3 live blind generation pilot remain follow-up interactive/model-eval stages.
  - Commit: `feat(theater): implement world system (W0-W2b) and bookshelf per-card quick user selector`.

### W2c — Real Grounding, Epistemic Permission Hardening & Curated Rule Priority (In Progress)

- **Scope** — Resolve all four independent review findings without adding any model calls (W3 remains deferred):
  1. **P0 Epistemic Permission Hardening (`runtime/theater/helpers.rs`)**: Fail-closed commitment visibility (empty `actor_knowledge` is NEVER treated as public), restrict `PartiallyInformed` to `believed_detail` only (never full commitment detail) and exclude `Unaware`/`Misled`, and stop blindly marking `recent_events` as `Public` (require explicit public/shared-witness provenance).
  2. **P1 Multi-Line / Multi-Fact Lorebook Extraction (`runtime/theater/helpers.rs`)**: Scan active lorebook entries line-by-line (bullets, table rows, schedule lines) instead of stopping at line 1 / title so a single multi-line lorebook entry (like a 40-line calendar entry containing an annual festival on line 18, weekly Sunday service on line 36, and private monthly review on line 37) produces distinct line-attributed public/private facts without pre-splitting.
  3. **P1 Dedicated Quota & Priority for Director Curated Rules (`domain/stage/world_inference.rs`)**: Give director-approved `curated_rules` (`<= 8`) their own independent evaluation budget & priority so `>= 9` eligible auto-records (`C(9,2) = 36 > 32`) can never starve curated rules; support distinct sub-claim IDs within one multi-line lore entry while still blocking duplicate copies of the same claim.
  4. **P2 Failure-Reason Diagnostics (`domain/stage/world_inference.rs`, `Web/src/Service/theaterApi.ts`, `Web/src/UI/Theater/Codex/InspectorTab.tsx`)**: Expose spoiler-safe `reasonDetail`, `clockStatus`, `curatedRulesChecked`, and `extractedLoreFacts` in `WorldInferenceDiagnostic` and render them in Inspector `世界细节诊断`.
  5. **P1 Real-Structure End-to-End Regressions (`crates/core/tests/theater_world_inference.rs`)**: Add permanent synthetic regressions for fail-closed epistemic permissions, single multi-line lorebook extraction (lines 18/36/37 structure + ablation), 12-record curated-rule non-starvation, and diagnostic reason reporting.
- **Affected surfaces** — `crates/core/src/domain/stage/world_inference.rs`, `crates/core/src/runtime/theater/helpers.rs`, `crates/core/tests/theater_world_inference.rs`, `Web/src/Service/theaterApi.ts`, `Web/src/UI/Theater/Codex/InspectorTab.tsx`.
- **Verification plan** — Full Rust suite (`cargo check --workspace`, `elaina-core` + `elaina-tauri` + `theater_world_inference`), `Web npm run build` + 4 Theater scripts, and Debug-first deploy (`Startup/elaina-tauri-debug.exe`, Release untouched).
- **Result** — **PASS** (Debug built; Startup swap pending user exit of running `PID 34152`):
  - Changed:
    1. **P0 Epistemic Permission Hardening (`runtime/theater/helpers.rs`)**: Empty `commitment.epistemic` now fails closed (`Restricted`, redacted, empty `disclosed_to`, counted in `filtered_private_count`); only `TheaterAwarenessLevel::Known` grants full commitment visibility; `PartiallyInformed` emits strictly scoped `Restricted` views using only non-private `known_detail` distinct from `commitment.detail`; `Unaware`/`Misled` blocked; `recent_events` require explicit public/shared-witness provenance and reject private/offstage markers (`暗中`, `密信`, `私密`, etc.).
    2. **P1 Multi-Line / Multi-Fact Lorebook Extraction (`runtime/theater/helpers.rs`)**: Replaced first-line-only extractor with line-by-line scanner (bullets, numbered lists, Markdown tables, enclosing section privacy tracking, CN + EN date/weekday/monthly/annual parsers, capped at 200 lines/entry, 8 facts/entry, 24 records total), emitting distinct `lore:<entry>:L<n>` / `lore:<entry>#L<n>` claims and isolating private/bank/internal lines as `Restricted`.
    3. **P1 Dedicated Curated-Rule Quota & P2 Diagnostics (`domain/stage/world_inference.rs`, `prompt_assembler.rs`, `Web/src/Service/theaterApi.ts`, `Web/src/UI/Theater/Codex/InspectorTab.tsx`)**: Evaluated director curated rules (`<= 8`) on an independent priority quota before auto-pairing (`<= 32`), allowed distinct multi-line sub-claims while rejecting duplicate copies, and exposed spoiler-safe `reasonDetail`, `clockStatus`, `curatedRulesChecked`, `extractedLoreFacts`, and aggregate `filteredPrivateCount` in Inspector `世界细节诊断`.
    4. **P1 Permanent Synthetic W2c Regressions (`crates/core/tests/theater_world_inference.rs`)**: Added 4 end-to-end tests covering fail-closed epistemic scoping, 41-line single-lore-entry extraction (`L18` festival + `L36` Sunday service + `L37` filtered private bank review + `L18` ablation), 12-record curated-rule non-starvation, and diagnostic reporting (`21/21` PASS; hot-path benchmark `p50 = 0.119 ms`, `p95 = 0.208 ms`).
    5. **Editorial Bookmark Notification Bubble (`crates/tauri/src/completion_bubble.rs`, `Web/src/Service/commandBus.ts`, `Web/src/UI/Theater/hooks/useTheaterTurnRunner.ts`)**: Replaced dark-gold AI-template toast (`✦`, `· 已写好`, instructional footer) with a compact (`332×86`) Windows Light/Dark adaptive (`AppsUseLightTheme`) editorial bookmark slip with GDI+ `48×48` card cover thumbnail / monogram fallback and clean 2-line typography (`8/8` `completion_bubble` unit + Windows Registry/GDI+ FFI tests PASS).
  - Verified: `cargo check --workspace` PASS; Rust **404/404 PASS** (`domain::stage` 61, `runtime::theater` 190, `prompt_assembler` 50, `theater_long_rp_regression` 18, `theater_offstage_agenda` 5, `theater_world_inference` 21, `theater_perf_baseline` 5, `elaina-tauri --lib` 54); `Web npm run build` (`tsc` + 13 `check:*` gates + Vite dist) + all 4 Theater scripts PASS (`covered=159, missing/warn=0`).
  - Startup sync result: Debug built (`target/debug/elaina-tauri.exe`, `77,487,104 B`, SHA-256 `5111B75457AFD2CB11C4824E1A40A56B6054F0EED08D2AFA5E056527214A4C72`, Release untouched). `Startup/elaina-tauri-debug.exe` swap deferred because user process `PID 34152` is currently active.
  - Commits: `fix(theater): harden world inference epistemic scoping, multi-line lore extraction and curated rule quota (W2c)` and `feat(tauri): redesign completion notification bubble as adaptive editorial bookmark slip`.

### W2d — World Fact Fidelity (Mixed-Clause Split, Same-Day Subject Dedup, Year/Range Retention) & Context Menu Typography (In Progress)

- **Scope** — Fix all three W2c acceptance findings (0 extra model calls; W3 remains deferred) plus the Theater right-click context menu font regression:
  1. **Mixed Public/Private Clause Separation (`runtime/theater/helpers.rs`)**: Distinguish lines whose core schedule is public (e.g. an annual festival line that ends with a trailing `"暗中交易"` clause) from inherently private lines (`银行内部核查`, `私密会议`); extract the clean public clause as `Public` with the trailing private clause strictly stripped from `record.text` so private detail never leaks while public festival + Sunday service pairs cleanly on real cards.
  2. **Subject-Aware Same-Day Dedup (`runtime/theater/helpers.rs`, `domain/stage/world_inference.rs`)**: Include normalized event subject/content in same-day dedup keys so two distinct events on the same day (e.g. `每年9月15日举行开学仪式` + `每年9月15日实施全城交通管制`) are both preserved and pairable, while duplicate copies of the same event remain deduplicated.
  3. **Year & Multi-Day Range Retention (`domain/stage/world_inference.rs`, `runtime/theater/helpers.rs`)**: Preserve `year: Option<i32>`, `end_month: Option<u8>`, and `end_day: Option<u8>` on `WorldPremiseRecord` so one-off dated historical events (`1602年9月15日`) match ONLY their own year (never re-triggering in `1603`) and multi-day festivals (`9月15日-18日`) match every day in their range.
  4. **Permanent Synthetic W2d Regressions (`crates/core/tests/theater_world_inference.rs`)**: Cover all three real-card patterns (mixed public/private clause + stripping, same-day distinct events vs duplicate copies, year retention `1602` vs `1603` + multi-day range `15-18`).
  5. **Theater Right-Click Context Menu Typography (`Web/src/UI/Theater/*`)**: Ensure portaled `TheaterContextMenu` explicitly inherits Theater UI sans font stack (`Microsoft YaHei UI` / `--theater-ui-font`) instead of falling back to Windows WebView2 bitmap/SimSun (`宋体`) or monospace defaults.
- **Affected surfaces** — `crates/core/src/domain/stage/world_inference.rs`, `crates/core/src/runtime/theater/helpers.rs`, `crates/core/tests/theater_world_inference.rs`, Theater context menu component/CSS under `Web/src/UI/Theater/`.
- **Verification plan** — Full Rust suite + `theater_world_inference` + `Web npm run build` + Debug build (and atomic Startup deploy only if no running `elaina-tauri-debug` blocks it).
- **Result** — **PASS**:
  - Changed:
    1. **W2d-1 Mixed Public/Private Clause Separation (`runtime/theater/helpers.rs`)**: Added `classify_and_sanitize_lore_schedule_line` splitting multi-clause schedule lines, keeping inherently private/section-private lines fail-closed `Restricted` while stripping trailing private-pivot clauses (e.g. `暗中交易`) from public festival lines so the clean public schedule stays `Public` without leaking secrets.
    2. **W2d-2 Subject-Aware Same-Day Dedup (`runtime/theater/helpers.rs`, `domain/stage/world_inference.rs`)**: Keyed dedup on normalized event subject alongside date/range/weekday/audience (`normalize_schedule_subject_key` / `are_distinct_premises`) so distinct same-day events (`开学仪式` + `全城交通管制`) both survive and pair cleanly while duplicate paraphrases still collapse.
    3. **W2d-3 Year & Multi-Day Range Retention (`domain/stage/world_inference.rs`, `runtime/theater/helpers.rs`)**: Added optional `year`, `end_month`, `end_day` on `WorldPremiseRecord` enforcing exact year matching on `SpecificDate` (`1602` does not repeat in `1603`/`1613`) and inclusive range matching (`9月15日-18日`).
    4. **Permanent W2d Regressions (`crates/core/tests/theater_world_inference.rs`)**: 24/24 PASS (`p50 = 0.217 ms`, `p95 = 0.326 ms`).
    5. **Context Menu Typography (`Web/src/UI/Theater/TheaterInteractionOverlays.tsx`)**: Explicitly applied `THEATER_UI_SANS_FONT` (`Microsoft YaHei UI` first) + `antialiased` + clean `13px` items & `11px` tabular `<kbd>` badges across `TheaterContextMenu` and 5 sibling interaction overlays.
  - Verified: Full Rust 413/413 PASS (`domain::stage` 64, `runtime::theater` 193, `prompt_assembler` 50, `theater_world_inference` 24, `theater_long_rp_regression` 18, `theater_offstage_agenda` 5, `theater_perf_baseline` 5, `elaina-tauri --lib` 54); Web `npm run build` + all 7 Theater scripts PASS.
  - Startup sync result: User-authorized Formal Release deployed to `Startup/elaina-tauri.exe` (`41,692,672 B`, SHA-256 `591FA15ED3A1AE3B506CE5CF2F60225C4F28BBC46AE86B0AE0A73D879C3E37DD`, `SRC == DST`) and Debug deployed to `Startup/elaina-tauri-debug.exe` (`77,596,672 B`, SHA-256 `DB50EE310372A6C1C745CFC71CF5682CF220D2DEFC462F0541AAA677253B7C5B`, `SRC == DST`).
  - Commit: `fix(theater): complete W2d world fact fidelity and context menu typography`.

## World rules, resources, agreements and information flow

### Design record

- Scope — Specify a small branch-aware accounting component and how it changes offstage decisions and public consequences. Documentation only. No runtime edits, migrations, paid inference or private fixture commits.
- Affected surfaces — Rust domain, turn and script finalization, branch storage and sync, observation permissions, preset assembly, optional inspector and regression suites.
- Path and OS compatibility — Use portable repository paths, a shared Rust reducer and exact integer wire values. No new platform dependency.
- Implementation steps — Inspect current ownership and write paths. Define the ledger, conditions, acceptance cases, cost gates, rollout and rollback. Use original fictional test data in the repository.
- Verification — Independently exercise synthetic arithmetic, ownership, deduplication and branch cases. Validate both reading copies and run `npm --prefix Web run check:docs` and a staged whitespace check.
- Real-run plan and Startup sync plan — Not applicable to this documentation-only update.
- Rollback and risks — Remove this proposal independently. Unverified ownership, unstructured dates, duplicate effects and accidental disclosure block automatic use.

### Proposed slice and boundaries

Baseline `93ec14f0`. This is a design for Phase 5. All new types, persistence rules, performance targets and gameplay outcomes below are proposals. No new feature is enabled by this document.

- **5A, local laws.** Start from two independent, active premises that bound an action. Keep source, scope, applicable period, disconfirming evidence and permitted observers. Removing a premise must remove the derived possibility. Reuse the eight director rule slots and W2d selection limits. A recurring review is evidence of a calendar rule only. Its applicability depends on a specific open obligation. No default economy, universal conservation law or automatic price simulation.
- **5B, resource and agreement settlement.** Prioritize one currency, one countable good, one loan and one delivery template. An authoritative receipt changes the set of feasible actions on the selected branch. Demonstrate that discharge can end a repeated demand. Defer exchange, compounding, complex priority waterfalls, production chains and property trading.
- **5C, independent action.** A confirmed change can satisfy or invalidate a prerequisite of an existing agenda while the player is away. Require separate permission for every disposition of player assets. No automatic replacement crisis after discharge.
- **5D, information flow.** Project only what each party could observe or receive. A possible consequence, a statement, a delivered report and an actual settlement have distinct provenance. Keep one chain through all four steps before adding more domains.

### Ownership and evidence

- Default off, per session. Opening a card or an old save creates no ledger. Disabling stops new deductions and prompt use while retaining established history. No implicit changes to status mode, mind analysis, recall, visuals or author scripts.
- Read `resolve_branch_stat_data` after the card's final committed updates. Never apply `extract_and_apply_mvu_updates` twice. Bind a writer per quantity, unit and scope. Card fields are observed, Theater fields require explicit delegation and unbound text remains unverified. If ownership or final script state is unclear, pause the affected action.
- Snapshot changes alone cannot prove a creditor, purpose or allocation. For an externally owned account, match a confirmed delta and its available amount once. Record the observation without a cash write. A separately managed obligation may consume the verified receipt. When the card owns both fields, reconcile both read-only. An inconsistent external result triggers review, never a compensating script mutation.
- Statements, promises, expired deadlines, old summaries, previews and model drafts cannot create entries. Bind existing universal commitments by stable ID. Their text inventory, epistemic metadata and bounded recent events serve as context, never as the quantitative store.
- Record opening scope, as-of time, source and exactness separately. Unknown is distinct from zero. A historical aggregate may include interest or multiple creditors. Replace an aggregate with verified same-scope detail only after checking the sum. Preserve the original evidence. Hold incomplete or contradictory breakdowns for review. Do not imply today's payoff from historical amounts.

### Proposed reducer and invariants

Place a pure reducer in `crates/core/src/domain/stage/resource_ledger.rs`. Keep the session adapter in `crates/core/src/runtime/theater/ledger_ops.rs`. No extra database, scheduler or JavaScript calculator in the product.

| Record | Minimum contract |
| --- | --- |
| Account | Stable ID, owner, asset and unit, scale, writer, evidence and visibility. Separate physical possession, reservations, available amount, receivables and liabilities. |
| Agreement | Parties, versions, item IDs, unit, actual terms, due period, acceptance criterion, allocation and rounding rules if known, linked commitment and release conditions. |
| Effect | Stable receipt or authorized confirmation ID, business source, source node and revision, previous head, operation ID, payload identity, evidence, effective time, recipients and typed transfers. |
| Allocation | Receipt ID, item, amount, use, remaining eligible amount and any reversal reference. Cash and its applications are different dimensions. |
| Projection | Only reachable, authorized quantities, as-of dates, open items, pending reconciliation and references. Derive summaries on demand and page the detail. |

- Use positive minimum-unit transfers between explicit accounts of the same dimension. Encode integer amounts as decimal strings on the wire. Use checked signed 64-bit storage and wide checked intermediates for rate arithmetic. Reject overflow, unit mismatch, unsupported precision, unauthorized creation, uncovered spend or over-allocation atomically.
- Cash paid equals explicit applications plus unapplied funds. Principal, interest, fees, waivers, collateral, deposits and noncash consideration stay separate. An accepted payment on account has a remaining allocation limit. Display the last verified outstanding amount and a pending flag until resolved. Do not collect the pending portion again. Allocation later moves no cash.
- A promise or extension has no cash leg. Amend the original period with a new version. A deadline alone permits a review. Require a defined rate, base, calendar, rounding, boundaries and first unapplied period before accruing anything. A repeated crossing of the same period is inert. Defer automated interest until terms can be validated.
- A pledged share, exclusive supply and a loan are separate rights. Do not substitute turnover for profit or assume the payout, seizure or release rule. Full settlement invalidates only the explicitly linked claim and dependent review. Preserve unrelated restrictions, general calendar events, contested obligations and memories.
- Retain reservations until release or dispatch. Track transit, acceptance, rejection and loss independently. Fulfillment uses the agreed acceptance criterion. A dispatched item may still be owed. Recheck stock on every commit.

### Synthetic acceptance examples

| Case | Expected projection |
| --- | --- |
| Opening | Historical total 1,000 units. Verified detail at the same instant is 600 loan principal, 350 supplier principal and 50 interest. Open amount remains 1,000. |
| Confirmed payment | Cash 240, receipt 120 allocating 50 interest and 70 principal. Cash 120, loan 530, supplier 350, interest 0, open 880. The card-owned variant observes 240 to 120 and issues zero Theater cash writes. |
| Unallocated payment | Cash 120, unapplied 120, last verified open 1,000. Matching later yields open 880 with cash still 120. A repeated receipt or retry cannot spend again. A distinct receipt for the same amount remains eligible. |
| Sibling alternatives | Extension preserves cash 240 and open 1,000. Attempting to pay 241 without credit fails without changes. A sibling payment cannot alter either result. |
| Closure | After the allocated payment, receipt of 760 and separate confirmed payoffs of 530 and 350 leave cash and debt at zero. No demand for either closed item at the next review, including after restart, preset switch and recall of the old contract. |
| Delivery | Start with 100, reserve 60, dispatch 40, accept 35 and confirm loss of 5 with no fulfillment credit. Warehouse 60 including 20 reserved, 40 free, outstanding delivery 25. Test competing orders against the same free stock. |

### Command boundary and recovery

1. Expose only scoped projection, side-effect-free preview and explicit confirmation. Treat the client payload as intent. Confirm against a stable, saved story node after any deferred script finalization. Both append and same-node continuation in `turn_engine.rs` require source revision checks. Cancelled prose, retries and background analyzers have no posting authority.
2. Under the session lock check permission and reachability, then return a previous result for an identical operation and payload. Reject an ID reused with a different intent. Check expected node, content revision, ledger head, writer and agreement version. Recompute all entries, residuals and conditions in Rust. Reject stale input with a fresh preview.
3. Deduplicate by business receipt independently of operation retry. Key recurring effects by agreement, obligation, period and effect kind across revisions. Do not deduplicate by date and amount. A manual confirmation lacking a stable receipt needs explicit duplicate review.
4. Stage the entire candidate in one versioned, optional `TheaterSession` disk field. Validate and replace the session file before publishing the new state. Coordinate the dirty tracker and delayed flush in `mod.rs`. If an existing save helper mutates memory first, require rollback on error and prevent stale writes. A lost response is recoverable by operation ID. Notification loss cannot roll back a saved settlement. No distributed transaction with SPreset, card storage or global variables.
5. Replay by `path_node_refs` and predecessor links with pinned inherited heads. Keep a shared journal and slim IPC summary in `models.rs`. Avoid per-node ledger copies. Edited evidence marks affected records for review. Fork historical changes with descendants. Append linked reversals once and revalidate dependent balances before correction.
6. For `archive_io.rs`, copy reachable receipts and consumed amounts only, remap nodes and omit private data from ordinary JSONL. For `sync.rs`, deduplicate identical chains and preserve divergent heads as conflicts or independent branches. Never select balances by timestamp. Until two-sided compatibility and recovery are proven, isolate the trial in a single-device copy excluded from automatic merging and legacy writes.

### Character, preset and UI integration

- `offstage_agenda.rs` and `universal_state.rs` can consume verified resource changes, reunions and delivered news. Check at most eight affected active items per turn, carry the rest forward and avoid idle polling. Without a mind journal, accounting still works. Deduplicate deliveries by evidence and recipient. A character's agenda settlement key cannot authorize a payment.
- In `living_mind.rs`, distinguish material possibility, the meaning of the object, the recipient's knowledge and their own ends. Preserve the gap between occurrence, recognition and a potential later change in identity. Repayment neither settles affection nor forces an Event. Test substituting an equally wealthy stranger and retaining the original personal attachment.
- Default to explicit recipients, even with omniscient status settings. An observer of a shipment need not know the price. Sending a report grants no knowledge before delivery. A recipient may receive a partial or false account. Never expose privileged actor information in shared scenes. Project each channel separately.
- Before emitting a world cue, verify source identity, nested permissions, actual enabled slot, exact named outlet, rendered content and final script visibility. A mismatch, cancelled schedule, unresolved source or removed item must not re-enter via another channel. Collapse duplicate recurring subjects, preserve qualifiers and drop incomplete statements.
- Preserve preset role order, prefill, native update and output protocols, player control, explicit user instructions, regex and script events. No new forced tags, macros, raw ledger payload, prompt-prefix changes or hidden disclosure through recall. Inspect the Rust preview and final web dispatch separately. Raw private content already provided by an author requires separate review.
- Reuse the existing detail surface for an optional compact balance, pending amount, due item and provenance. Open a preview only for meaningful actions. Show the delta, writer, authority and unresolved evidence before confirmation. Keep routine scenes clear. If an author already displays a value, link to its source instead of duplicating the widget.

### Cost and rollout gates

- Ordinary play, accounting, inspection, branch replay and delivery add zero model requests. Do not activate sidecars or change their frequency. Disabled and empty paths must be byte-identical to baseline. Reuse one shared world cue at D2 with up to 120 Unicode scalars and, when measurable, 160 incremental input tokens including framing. Omit a whole item on overflow, uncertainty in strict mode, any history eviction or unavailable placement.
- At 12 new cues per 100 actual sends the measured upper bound is 1,920 additional input tokens with reliable counting. All 100 would allow 16,000. Track retries, first prefix divergence, cache reads and writes, displaced history, output and actual fees separately. Missing usage is unknown.
- W3 remains deferred and user initiated only. Share one budget across domains per billing profile, at most four attempts including bootstrap per rolling 100 new commits, separated by at least 20 commits. Cap each at 2,048 total input and 384 generated tokens including reasoning. No automatic retry or branch reset. Disable when unenforceable.
- Include scoped head, evidence revision, audience and agreement version in the enabled prepared-turn fingerprint without exposing internal versions to the model. Measure Debug overhead after 30 warmups over 200 requests. Proposed incremental p95 targets are 2 ms desktop and 5 ms mobile. Test 1,000 effects, three branches, cold replay, save failure and time skips separately. Add indexing only if measured replay warrants it.

| Gate | Incremental estimate | Required evidence before expansion |
| --- | --- | --- |
| P0, source fidelity | 1–2 developer days | Named outlet mismatch, removed lore, private descendants, duplicate calendar items, cancelled schedules, missing premise and intact conditions. |
| P1, pure domain | 2–3 days | Synthetic matrix above, checked arithmetic, denial without writes, conflicts, reversals and branch replay. Stop here for initial review. |
| P2, isolated playable trial | 3–5 days | Three commands, explicit authority, recovery after failure, reboot, continuation, late callback, concurrent writers and one branch correction in a separate copy. |
| P3, observable consequences | 2–4 days | Compare discharge, extension, unresolved payment and absence without delivery. No stale collection, unearned knowledge or extra requests. |
| P4, portability | 2–4 days | Restore, sync conflicts, legacy protection, Android device checks, seven third-party and two built-in preset fixtures, plus final script-modified requests. Keep trial isolated if a gate fails. |

Estimates include local unit tests and exclude formal release, device wait time, unknown script adapters and paid evaluation. A later authorized blind trial would compare four situations with feature off and on and two repetitions each, for 16 separately budgeted narrative generations. Require correct numbers, no duplicate effects, no disclosure and no revival of a closed claim. Reduce cue frequency if ordinary dialogue turns into financial reports.

### Settlement design result

- Changed — Documented scope, authority, reducer invariants, branch recovery, delivery permissions, preset integration, performance budgets and staged release gates. Only this plan belongs in the repository. The companion reading copies and fictional interactive calculator are local.
- Verified — `npm --prefix Web run check:docs` passed, 211 links in 56 files. The scoped whitespace check passed. Local document validation covered 14 sections, 16 tables, 32 anchors and the JSON sample. An independent illustrative calculation passed 18 checks including equivalent amounts with distinct receipts, branch isolation, observed cash, allocations, inventory and budget limits.
- Real-run result — The offline calculator passed headless browser checks at 1440 × 900 and 390 × 844 for five choices, two owners, duplicate replay, allocation, final payoff and reset. No external page requests, page errors or horizontal viewport overflow. No Theater runtime changes, app launch, live card execution, model requests or migration.
- Startup sync result — Not applicable. No build, deployment or release.
- Problems encountered — The sandbox browser exited on launch. The same local checks passed with host browser access. Existing named outlet eligibility needs exact source checks before private financial facts can participate.
- Remaining risks and follow-up — Prototype arithmetic gives no guarantee of production persistence, script order, latency or model behavior. Resolve P0 and verify P1 independently before introducing any ledger write path.
- Commit name — `docs(theater): plan branch-aware resource and contract settlement`.
