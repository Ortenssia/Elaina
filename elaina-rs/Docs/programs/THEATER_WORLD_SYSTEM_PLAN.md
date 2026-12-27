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
