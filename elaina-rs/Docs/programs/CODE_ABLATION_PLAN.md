# Code Ablation

Status: four passes completed (2026-10-09); batches 1-8 are verified.

## Scope And Contract

The user requested a project-wide reduction of defensive code and code volume,
and confirmed that existing functionality and critical boundaries must remain.
Inspect first-party Rust, Web, native adapters and supporting scripts. Vendor
engines, installed dependencies, generated schemas, assets and historical
documents are not code-reduction targets.

Delete unreachable code, unused internal surfaces, duplicate decisions and
forwarding layers when their callers and invariants establish equivalence.
Keep boundary validation, authorization, atomic persistence, cancellation,
concurrency ownership and deliberate platform fallbacks. Do not remove tests,
compress formatting or replace readable code with macros to improve metrics.
Public protocol fields, persistence schemas and user workflows remain unchanged.

## Baseline

Baseline commit: `8b341b3` (clean main checkout).
Tracked source physical lines, including comments, blanks and inline tests:

| Area | Files | Lines |
|---|---:|---:|
| Core source | 437 | 145123 |
| Web source | 238 | 38166 |
| Tauri source | 24 | 6890 |
| Web acceptance scripts | 56 | 10977 |

Record production and test changes separately in each result. A file merely
moved or reformatted does not count as an ablation. Existing 0.8 acceptance is
the behavioral baseline; its skipped real-bootstrap/live-provider tests remain
explicit limits rather than silently counted coverage.

## Execution

Affected surfaces: this record and STATUS first; exact source candidates are
recorded before edits after structural inspection and call-site review.
Path/OS compatibility: retain runtime-selected paths and OS compatibility
helpers; use disposable roots, local endpoints and isolated database fixtures.

1. Inventory all first-party areas in parallel using CodeGraph, existing dead
   code analysis and targeted source inspection. Record accepted and rejected
   candidates with the invariant that makes a deletion safe.
2. Implement small coherent batches. For each batch, identify file ownership,
   failure-behavior equivalence, focused tests and rollback before editing.
3. Build and verify the changed layer, run relevant existing executable tests,
   update this record, deploy debug and commit the completed batch before the
   next one. Retain behavioral test assertions.
4. Review the aggregate diff and actual line reduction, run applicable broad
   gates, synchronize status and report any remaining candidates honestly.

Verification: focused Rust/Web/script tests; workspace check, Web build gates,
core-boundary gate and final isolated core regression as appropriate. No paid
provider calls, user repository mutations or foreground desktop automation.
Real-run plan: existing rendered behavior suites and exact deployed Startup
reliability/lifecycle smoke for affected paths.
Startup sync plan: `scripts/deploy-debug.ps1 -NoRestart` after functional batches.
Rollback/follow-up risks: each batch is independently revertible. Static
unused reports are candidates, not proof for dynamic/plugin/test entry points.
Critical failures must remain visible and cannot become successful defaults.

## Inventory And Batch Records

### Batch 1: Retired Internal Surfaces

Status: complete (2026-10-09).

Scope: remove internal UI/native paths that the current application cannot
reach, plus obsolete one-shot maintenance scripts whose targets no longer exist.
Affected surfaces: Web loading/resize components, retired plan preview in
SettingsComponents, unused voice-preference subscription/event, unused platform
projection in useShellPanelsBinding/App; native legacy window and character
command registrations; two retired Tool scripts. No active route is removed.
Invariants established by structural review and existing gates:
- App loads the managed platform view directly and consumes only the loading
  projection from useShellPanelsBinding. Loading/readiness guards remain.
- Current windows and character changes use authorized protocol/settings
  dispatch; Web gates prohibit the old direct native window command route.
- Removed components and voice-preference event have no product consumers;
  persisted voice settings and native window resize behavior remain intact.
- Retired maintenance/PSD launch scripts reference deleted Python runtime
  targets; current Rust launchers and supported PSD tools remain.
Implementation: delete these surfaces and stale imports/registrations; adapt
only obsolete fixture parameters, retaining executable behavioral assertions.
Verification: TypeScript/full Web build, existing startup/loading/window and
Workbench/Quick Ask/Companion rendered suites; workspace check and native tests.
Real-run: deploy debug, run exact Startup reliability, shortcut and Quick Ask
smokes in hidden isolated fixtures.
Startup sync: deploy-debug. Rollback: revert this batch if a maintained caller
is discovered; dynamic/public entry points without sufficient evidence stay.

Result (2026-10-09):
- Changed: removed unreachable UI projections/components, unused preference
  events, four retired native entry points and two obsolete maintenance scripts.
  Net reduction: 286 application lines and 259 retired script lines; tests +1.
- Verified: `cargo check --workspace --offline`, full Web build through the
  Tauri build script, TypeScript and protocol/settings/release/docs gates passed.
  Existing startup, speech ownership, loading, Companion, Workbench and Quick
  Ask rendered suites passed; 15 focused native tests passed.
- Real-run: exact Startup `--quick-ask-smoke`, `--shortcut-smoke` and
  `--reliability-smoke` passed with hidden windows and isolated data.
- Startup sync: deployed with `scripts/deploy-debug.ps1 -NoRestart`.
  Logs: `target/code-ablation/batch1-*`.
- Problems addressed: the existing window ACL gate omitted Quick Ask; it now
  requires exactly the two existing window labels and three existing grants.
- Remaining risks: visual ergonomics and live providers are not inferred from
  these tests. Native discovery commands and active protocol routes remain.
- Commit: `refactor: remove retired desktop and frontend entry points`.

Other inventory findings: backup/restore, blob ownership and resource/CAS
checks often protect different boundaries or lock epochs and are retained.
Provider forwarding layers and duplicated runtime decisions are candidates
for a subsequent batch, after this one is verified and committed.

### Batch 2: Redundant Forwarding And Checks

Status: complete (2026-10-09).

Scope: remove redundant internal transport/assembly layers and checks whose
invariants are already guaranteed by the exact lower-level implementation.
Affected surfaces: Web commandBus/types, Companion stage binding/App/window
shell; core model client/model_execution and their existing protocol/budget
fixtures; Memory semantic retriever; runtime helpers/settings/task dispatch.
Implementation and equivalence evidence:
- Use existing CompanionStageModel/Actions types for the binding input instead
  of duplicating every field and rebuilding the actions. Retain its refs,
  toolbar synchronization, visibility calculation and all event callbacks.
- Remove 19 Web command methods with no consumers, their exclusive types and
  the now-unused closePlatform facade. Keep backend protocol actions intact.
- Call the final model-client methods with the same explicit default arguments;
  delete pure forwarding methods and update existing tests without changing
  assertions. Preserve the tested scalar embeddings wire contract.
- Delete the unused Memory single-embedding path and two result-count checks.
  The concrete remote parser and local E5 worker reject count mismatches before
  returning; retain those checks, dimensions/index checks and unresolved errors.
- Remove the runtime command-kind forwarding chain and settings body facades;
  use the existing serde Option parser and as_str semantics for redundant null
  branches. Retain missing versus null patch semantics and exact error behavior.
- Remove the unreachable world_artifacts fallback: task dispatch always returns
  Some for that scope. Point its existing gate at the actual owning dispatcher.
Path/OS compatibility: no path, platform, persistence schema or public wire
changes; all boundary guards and cancellation/lifecycle owners remain.
Verification: all-target compilation, full Web build/gates, focused provider
protocol/budget/memory/runtime tests and Companion/Workbench/Quick Ask rendered
suites. Run the broad core suite with isolated PostgreSQL schemas and a temporary
root containing only required static character fixtures; preserve the two
non-isolated bootstrap exclusions recorded by 0.8 acceptance.
Real-run: deploy debug and run exact Startup reliability and window smokes.
Startup sync: deploy-debug. Rollback: revert this batch if a hidden caller is
discovered; do not delete externally tested compatibility paths to meet a quota.

Result (2026-10-09):
- Changed: collapsed unused client/runtime forwarding methods, redundant null
  and embedding-count decisions, Web facades and duplicated Companion assembly.
  Net reduction: 461 application lines; test/support changes add 25 lines.
- Verified: `cargo check --workspace --all-targets --offline`, full Web build,
  TypeScript, protocol/settings/release gates and Companion/Workbench/Quick Ask
  rendered suites passed. Independent Web review found no behavior differences.
- Core regression: 751 passed, 0 failed, 29 ignored and 2 filtered out, using
  isolated PostgreSQL schemas and a temporary root with static character data.
  The two real-bootstrap exclusions remain as documented in 0.8 acceptance.
- Real-run: exact Startup Quick Ask, shortcut and reliability smokes passed
  on Windows with hidden processes and isolated fixtures.
- Startup sync: deployed with `scripts/deploy-debug.ps1 -NoRestart`.
- Problems addressed: the first compile found five macro-contained calls to
  the removed command-kind wrapper; all now use the existing enum constructor.
  The final all-target check and core regression passed after this correction.
- Remaining risks: ignored live-provider/bootstrap coverage and visual quality
  are not inferred from these tests; public wire contracts remain intact.
- Evidence: `target/code-ablation/batch2-*`.
- Commit: `refactor: collapse redundant client and runtime layers`.

### Batch 3: Shared Rendered-Fixture Execution

Status: complete (2026-10-09).

Scope: remove repeated browser execution infrastructure from ten existing
rendered acceptance scripts; retain every scenario and behavioral assertion.
Affected surfaces: `Web/scripts/check-{companion-window,loading-readiness,
settings-budgets,tts-export,tts-selection,provider-setup,stardust-message,
stardust-drawing,stardust-workbench,stardust-hub}.mjs` and one script helper.
Implementation: extract fixture Vite build, loopback server, disposable browser
profile, headless dump-DOM process, evidence parsing and cleanup into
`Web/scripts/lib/dom-fixture.mjs`. Call sites keep their fixture HTML/TSX,
production stylesheet selection, scenario browser arguments, result metadata
and assertions. Keep the current browser selector, resolver isolation, viewport,
virtual-time budgets, screenshot environment variables and per-suite timeout.
Do not replace the browser execution model with a different test framework.
Path/OS compatibility: derive Web/config roots from the module location; retain
ELAINA_TEST_BROWSER, platform-specific browser defaults, windowsHide, portable
temporary paths, HTTP file containment and bounded profile cleanup retries.
Verification: all ten existing rendered suites plus temporary negative fixtures
for spawn failure, timeout, absent evidence and malformed evidence. Check timer,
server and temporary-directory cleanup without adding a general test framework.
Real-run: actual hidden headless-browser executions of all ten scenarios.
Startup sync: not applicable; production source and embedded bundle are unchanged
after Batch 2, whose deployed artifact and lifecycle evidence remain current.
Rollback/follow-up risks: revert the helper extraction if a suite loses timing,
CSS or evidence semantics. Do not reduce assertions to make the refactor pass.

Result (2026-10-09):
- Changed: ten scripts share one fixture runner; acceptance infrastructure is
  net 80 lines smaller. Production source and fixture behavior are unchanged.
- Verified: all ten existing rendered suites passed. Static comparison found
  identical fixture HTML/TSX, assertions, CSS order, metadata, browser selection,
  flags, screenshot options, viewports and scenario timing. Syntax checks passed.
- Negative execution: missing executable, absent evidence, malformed JSON,
  ordinary timeout and ignored-first-termination timeout all rejected correctly.
  Owned processes, server ports, directories and timers were cleaned up; runners
  exited naturally. Final cleanup changes also passed a real loading suite.
- Problems addressed: review found that waiting for browser close after timeout
  could hang. A bounded one-second termination grace now guarantees rejection
  even if the first termination is ineffective; the specific negative case passed.
- Real-run: hidden headless-browser fixtures on Windows; mocked native IPC.
- Startup sync: not applicable; Batch 2's deployed production artifact is current.
- Remaining risks: no physical desktop or Linux/macOS execution is claimed;
  forced-termination behavior was exercised using an owned controlled child.
- Evidence: `target/code-ablation/batch3-*`; final docs/release gates passed.
- Commit: `refactor(test): share rendered fixture browser execution`.

## Inventory Coverage And Retained Boundaries

The inventory used structural call/ownership inspection, unused-surface reports
and contract-focused source sampling across first-party areas. It is not a
claim that every source line was manually reviewed.

| Area | Disposition |
|---|---|
| Web and native shell | Removed retired entry points and unused adapters; retained authorized window dispatch, startup readiness, rendering and speech ownership. |
| Runtime and providers | Removed pure forwarding and guaranteed duplicate decisions; retained missing/null update semantics, provider wire compatibility and error propagation. |
| Infra, storage and Workbench services | Kept backup/restore, blob ownership, resource bounds and CAS checks: they protect different input or lock boundaries. |
| Memory and character loading | Removed the unused embedding route and redundant count checks; kept dimension/index validation and Persona fallback when directory discovery fails. |
| Domain and engines | Sampled Activity, Life, Memory, Expression, prompt security, Hub, Dialogue, Multimodal and Lumos; retained rule validation, queues, cancellation and restore ownership. |
| Plugin and interface | Kept public traits/discovery and manifest checks across load, mutable public objects and registration; absence of local callers does not establish retirement. |
| Renderer | Kept bubble/toolbar public types and tested mascot cache/hit-test behavior; merging similar implementations would introduce a new abstraction without proven net simplification. |
| Social connector and agent-tool SDK | Kept whitelist, replay, clock, rate, identity and payload checks; these are separate protocol boundaries. A repeated SDK parse offers no material line reduction. |
| Supporting scripts | Removed two launch/repair scripts with deleted targets; consolidated only duplicated test execution plumbing while retaining behavioral coverage. |

No vendor engine, dependency, generated schema or asset was removed to inflate
the code reduction. Existing live-provider and physical desktop limitations
remain explicit in the batch results.

## First-Pass Reduction

Compared with baseline `8b341b3`, source changes add 375 lines and remove 1435:
**1060 fewer lines overall**, excluding documentation. Counts include physical
source lines (comments and blanks); the categories separate test changes.

| Category | Net lines removed |
|---|---:|
| Application code (Rust, native shell and Web) | 747 |
| Retired maintenance/launch scripts | 259 |
| Tests and acceptance infrastructure | 54 |
| Total | 1060 |

No behavioral test assertion was removed. This is a completed pass over
identified equivalent deletions, not a claim that no further simplification is
possible. Detailed evidence and metric output remain under ignored
`target/code-ablation/`; the three commits are individually revertible.

## Second Pass

Requested by the user after the first pass was pushed. Baseline: `82d4951`,
clean `main`, synchronized with `origin/main`.

Scope: deeper inspection of remaining first-party production code for duplicate
assembly, unused internal adapters, forwarding-only layers and decisions already
guaranteed by the owning implementation. Reuse the contract and verification
rules above; do not trade readability or boundary protection for a line target.
Affected surfaces: this record and STATUS during inventory; each accepted source
change receives an explicit batch scope and equivalence rationale before edits.
Path/OS compatibility: retain runtime paths, provider error behavior and explicit
platform handling. Keep fixtures isolated and real execution background-silent.
Implementation: inspect Web, runtime/native and core service/infra in parallel;
reject candidates lacking caller or invariant evidence, then complete, verify,
deploy and commit each coherent batch before the next.
Verification: source-specific existing tests and rendered suites, relevant build
and boundary gates, workspace compilation and exact Startup lifecycle smoke.
Real-run plan: use the existing executable evidence routes for the touched code.
Startup sync plan: deploy-debug after production changes and test that artifact.
Rollback/follow-up: retain public/plugin contracts without retirement evidence;
record production and test deltas separately against this pass's baseline.

### Batch 4: Web Types And Unconsumed Adapters

Status: complete (2026-10-09).

Scope: remove duplicated settings type/field assembly and unused Companion
adapters while preserving all active settings and interaction behavior.
Affected surfaces under `Web/src`: `Service/settings/settingsSectionTypes.ts`,
`UI/SettingsPanel.tsx`, `Service/useSettingsPanelBinding.ts`,
`UI/Settings/SettingsTabMemory.tsx`, `UI/Settings/SettingsTabAppearance.tsx`,
`Service/useCompanionExpressionController.ts`, `App.tsx`,
`Service/useCompanionInteractions.ts` and `dialogues.ts`; the obsolete mock
field in `Web/scripts/check-startup-opening.mjs` may be removed.
Implementation and equivalence evidence:
- Derive eight settings section types from the owning hooks. Keep the explicit
  VoiceRuntimeMode interface to avoid recursive inference, and retain Tts and
  Appearance field boundaries with Omit. Actual TypeScript checker comparison
  found each hook result assignable to its existing consumer interface.
- Reuse the owning commandBus DTOs and RuntimeSnapshot instead of duplicate
  declarations and eleven repeated snapshot fields; modelPresets remains the
  binding's additional field. Snapshot fields were checked in both directions.
- Inline the expression hook's two states at the same App hook position and
  remove its unconsumed callback and wrapper. Keep Normal/Idle initialization.
- Remove the unused short-hover greeting route and its exclusive dialogue
  selector/data. Keep long-hover, part-click and welcome interactions intact.
Path/OS compatibility: no path, native platform or protocol changes; imports
used only for derived types are erased from the runtime bundle.
Verification: TypeScript and full Web build/gates; settings budgets, provider
setup and TTS selection/export rendered suites; Companion, loading, startup,
Workbench and Quick Ask executable fixtures. Retain behavioral assertions.
Real-run: hidden rendered fixtures plus exact Startup lifecycle/window smokes.
Startup sync: deploy-debug after the frontend build; verify the deployed copy.
Rollback/follow-up: revert this batch if an active dynamic consumer is found;
do not merge the separate long-hover or voice-runtime contracts for line savings.

Result (2026-10-09):
- Changed: derived settings consumer types from their owners, reused DTOs and
  snapshot data, and removed unused expression/short-hover adapters.
  Net reduction: 284 production lines and one obsolete test mock field.
- Verified: TypeScript, full Web build and all build gates passed; eight rendered
  suites passed across settings/TTS, Companion/loading, Workbench and Quick Ask.
  Startup-opening and speech-lifecycle executable checks also passed.
- Independent review: the actual snapshot producer/reducer retains exactly the
  original eleven fields; all eight settings section field sets match, with
  internal owner methods still omitted. State order and active gestures match.
- Real-run: exact Startup Quick Ask, shortcut and reliability smokes passed
  on Windows using hidden processes and isolated fixtures.
- Startup sync: deployed with `scripts/deploy-debug.ps1 -NoRestart`.
- Problems encountered: the restricted process environment crashed Edge before
  assertions; rerunning the same fixtures with executable-launch permission
  passed. No scenario, assertion or production workaround was changed.
- Remaining risks: native/provider mocks do not establish physical desktop,
  audible output or live-provider quality; no Rust behavior changed in this batch.
- Evidence: `target/code-ablation/batch4-*`; docs and release gates passed.
- Commit: `refactor(web): derive settings types and remove unused adapters`.

### Batch 5: Core Assembly And Duplicate Decisions

Status: complete (2026-10-09), after Batch 4 was verified, committed and pushed.

Scope: remove equivalent internal assembly/decision layers while preserving
public types, serialized defaults, parser-specific limits and side-effect order.
Affected surfaces: core `service/dialogue/{service,companion_stream}.rs`,
`service/stardust/conversation/{context,service}.rs` (existing inline tests),
`service/model_execution.rs`,
`runtime/{mod,tests}.rs`, Tauri `commands/window.rs`, and the default-only types
in core `domain/activity/{package,participant}.rs`, `infra/loader/{config,
dialogue_prompts}.rs`, `infra/supervisor/mod.rs`, `interface/{reply,
social_account}.rs` and `service/proactive_os.rs`.
Implementation and equivalence evidence:
- Replace the private single-variant DialogueBeat parser/batch/output wrappers
  with their existing Companion types; remove the always-empty final batch.
  Fold the sole final-reply adapter into its caller without changing paragraph
  joins, speech joins, action deduplication/order, mood fallback or metadata.
- Scan leading whitespace once per parser iteration, preserving separator state
  across empty chunks. Stardust's private parse_line receives complete objects
  starting with `{`, so its empty-line/Markdown branches and Option are redundant.
  Keep the complete-object 16 KiB check there. Companion's existing limit only
  covers incomplete objects; preserve that difference and multi-object chunks.
- Construct optional schema tools/choice once and issue the shared custom_chat
  call once with identical arguments, limits, cancellation and error behavior.
- Reuse one local capability-event constructor, generating a new ID each time;
  keep started/terminal order, correlation semantics, payloads and failure error.
  Remove the post-validation speech-ID filter; the same canonical predicate has
  already rejected invalid IDs before state changes. Merge equal timeout errors.
- Share WindowOpen/WindowClose manager acquisition while keeping validation
  before acquisition, byte-identical errors and releasing the state lock before
  any native operation or await. Do not change bootstrap/status dispatch.
- Replace twelve compiler-confirmed manual Default implementations with standard
  derivation: ten enum variants plus LumosConfig and DialoguePromptCacheState.
  Give the cache's test-only source enum its same EmbeddedFallback default.
  Reuse TurnOrigin::default for serde's existing Unknown fallback; retain every
  non-default constructor, public type, enum wire value and security default.
Path/OS compatibility: no persistence, provider protocol or native-platform
change; all tests use existing isolated roots/DB schemas and loopback providers.
Verification: focused dialogue/parser/provider/runtime tests; expand existing
fixtures for whitespace/chunk limits, reply metadata, schema cancellation and
capability event success/failure. Add a small window missing/poison error check.
Verification adjustment before finalization: withdraw only that newly proposed
window fixture. Constructing AppState pulls TaskDialogIndirect into the test
executable, whose absent Common Controls v6 manifest prevents all native tests
from starting. Keep existing tests, independently review unchanged lock/error
semantics, and verify native behavior through the manifested Startup executable;
do not expand this ablation into test-manifest/build configuration work.
Run the isolated core library regression with the same two real-bootstrap
exclusions, native window/shortcut/Quick Ask tests, workspace all-target check,
and docs/release/boundary gates. Record test additions separately from reductions.
Real-run: build/deploy debug and execute hidden exact Startup window, shortcut
and reliability smokes. Startup sync: deploy-debug, then verify the copied file.
Rollback/follow-up: revert the batch if error order or lifecycle evidence changes;
do not repair parser-limit differences or introduce generalized factories here.

Result (2026-10-09):
- Changed: removed single-variant dialogue wrappers, duplicate reply/event/
  window assembly, parser decisions and twelve manual Default implementations.
- Size: 253 fewer production lines; tests gained 261 lines, so this batch adds
  8 source lines overall. Existing behavioral assertions remain intact.
- Verified: isolated core library regression passed 755 tests, with 29 existing
  ignored cases and the same two real-bootstrap exclusions; workspace
  all-target check and 16 native window/Quick Ask/shortcut tests passed.
- Core-boundary, docs and release gates passed; independent review found no
  behavior difference in defaults, parser limits, reply fields or requests.
- Real-run: Windows debug deployed with `deploy-debug.ps1 -NoRestart`; exact
  Startup Quick Ask, shortcut and reliability smokes exited 0 with `ok: true`.
  Startup sync: copied hash matched the built executable:
  `19F3D48E5F5910F737C6B2A37A99790EA335FCB4217598B4D7D105801C746504`.
- Problems: corrected the proposed native fixture's EventBus path, then
  withdrew that new fixture after PE evidence proved its manifest dependency
  prevented test startup. Original native tests passed after withdrawal.
  Whole-file rustfmt still reports pre-existing style in untouched lines.
- Remaining risks: missing/poisoned window-state equivalence is source-reviewed;
  physical desktop, audible output and live-provider quality remain unverified.
- Evidence: `target/code-ablation/batch5-*`, including failed attempts and the
  independent source/test counts and native entrypoint diagnosis.
- Commit: `refactor(core): simplify parsing and runtime assembly`.

### Second-Pass Reduction

Compared with `82d4951`, source changes add 533 lines and remove 810:
**277 fewer source lines overall**, excluding documentation. Production and
test code are counted separately, including conditional test-only items.

| Category | Net line change |
|---|---:|
| Production code | -537 |
| Tests and acceptance infrastructure | +260 |
| Total | -277 |

This pass simplifies settings type ownership, unused Web adapters, dialogue
and event assembly, parser decisions and default implementations. It retains
the critical boundaries recorded above. No existing behavioral assertion was
removed; the attempted native fixture was new to this pass and was withdrawn
without changing the existing test suite or production manifest.

Across both passes, tracked source is **1337 lines smaller** than `8b341b3`:
1284 fewer application lines, 259 retired script lines and 206 additional test/
acceptance lines. This is the result of the accepted equivalent changes, not a
claim that every remaining source line is necessary.

## Third Pass: Expanded First-Party Scope

Requested after the second pass was pushed. Baseline: `d5c122c`, clean `main`,
synchronized with `origin/main`.

Scope: expand inspection into application services, persistence/provider
adapters, engine/domain glue, Web controllers/components/styles, first-party
tools and remaining executable acceptance infrastructure. Preserve existing
features, external contracts, security/lifecycle boundaries and deliberate
platform behavior. Do not delete a paused product area merely because it is
not on the main roadmap, or count vendors/generated assets as ablation.
Affected surfaces: this record and STATUS during inventory; each accepted
batch will identify exact files and equivalence evidence before implementation.
Implementation: inspect independent areas in parallel using structural graph
queries, compiler/dead-code evidence and clone candidates. Favor removing a
whole unused internal surface or consolidating meaningful duplication over
isolated syntax edits; reject abstractions that make ownership less clear.
Path/OS compatibility: preserve runtime path resolution and OS adapters; use
isolated fixtures, local provider servers and background-silent verification.
Verification: use relevant existing tests and focused behavioral extensions,
build the affected layer, run workspace/boundary gates, and deploy/verify the
exact Startup artifact after production changes. Count tests separately.
Rollback/follow-up: finish, verify, document, commit and push each coherent
batch before implementing the next; preserve unrelated user changes. Record
rejected candidates and remaining coverage limits without claiming exhaustion.

### Batch 6: Orphaned Test Scaffolding

Status: completed (2026-10-09).

Scope: remove 21 empty private test modules and three private test modules
containing only uncalled fixture helpers. These modules contain no registered
tests. Preserve every executable test, test attribute, assertion in reachable
tests and all production source. No public API or product feature is retired.
Affected core files (only their trailing `#[cfg(test)] mod tests` blocks):
- `domain/activity/package.rs`; `domain/life/{emotion,energy,environment,needs,
  interruption}.rs`; `domain/prompt_security.rs`.
- `infra/database/postgres/deadline.rs`, `infra/database/postgres_memory/
  query_terms.rs`; `infra/loader/{paths,persona}.rs`, `infra/loader/config/
  api_type.rs`; `infra/providers/catalog.rs`.
- `interface/{event,protocol,registry}.rs`; `ops/diagnostics.rs`;
  `runtime/settings/mod.rs`, `runtime/tts_scan.rs`.
- `service/activity/builtin.rs`, `service/dialogue/companion.rs`,
  `service/god/parser.rs`, `service/language_guard.rs`, `service/proactive_os.rs`.
Equivalence: existing compiler warnings identify the unused imports/helpers;
the complete modules have no test functions, external visibility or active
consumers. Do not delete unused-looking helpers inside otherwise live test
modules in this batch, where conditional callers require separate analysis.
Path/OS compatibility: no runtime paths, platform adapters or test environment
semantics change. Preserve the existing ignored and bootstrap exclusions.
Verification: capture the current test executable's complete test-name list;
compare it byte-for-byte after rebuilding, and run the isolated core library
regression. Check unchanged production prefixes for all 24 files, build core,
and run workspace all-target, docs, release and core-boundary checks.
Real-run: use the rebuilt test executable with isolated data roots and local
fixtures. Startup sync: not applicable to test-only source; no Tauri application
build or deployment is needed for this batch.
Rollback/follow-up: restore a module if its test inventory or production prefix
changes. Count all reductions as test infrastructure, not production savings.

Verification adjustment: the boundary gate correctly found the removed
`service/activity/builtin.rs` test import still in its exact test-only baseline.
Remove that one obsolete entry from `Web/scripts/check-core-boundaries.mjs`;
keep all detection rules and remaining baseline entries unchanged, and rerun
the gate and its existing self-test before committing this batch.

### Batch 6 Result

- Changed: removed 24 empty/helper-only private test modules and their one
  obsolete boundary-gate exemption. Production prefixes are unchanged.
- Size: 236 fewer test/acceptance infrastructure lines; no production savings.
- Verified: all 786 registered test names match the baseline byte-for-byte;
  isolated core regression passed 755 tests with 29 existing ignored cases
  and the same two real-bootstrap exclusions. No executable test was removed.
- Core build, workspace all-target check, docs/release/core-boundary gates,
  boundary-gate self-test and diff check passed; independent review agreed.
- Problems: the first boundary gate detected the stale test-only exemption;
  removing only that entry resolved it without weakening detection rules.
- Real-run: rebuilt test executable ran against isolated roots/local fixtures.
  Startup sync: not applicable; this batch changes test infrastructure only.
- Remaining risks: existing ignored/bootstrap coverage limits remain; this
  batch does not establish live-provider or physical desktop acceptance.
- Evidence: `target/code-ablation/batch6-*` includes test inventories, source
  prefix checks and build/regression logs.
- Commit: `refactor(test): remove orphaned test scaffolding`.

### Batch 7: Repeated Production Assembly

Status: completed (2026-10-09).
Baseline: completed Batch 6.

Scope: consolidate duplicate TTS route cards and shared control CSS; remove
six unreferenced animation definitions. Consolidate fixed Agent output/schema
metadata values, remove six transparent internal forwarding functions and an
unused private name resolver. Capture dialogue event context once per queued
operation and merge identical command-metadata match arms.
Affected files: `Web/src/UI/Settings/SettingsTabGeneral.tsx`,
`Web/src/index.css`, `Web/scripts/check-tts-selection.mjs`;
`crates/core/src/service/agent/{capabilities,tools,tool_adapter}.rs`,
`crates/core/src/engine/dialogue_engine.rs` and
`crates/core/src/ops/dialogue_ownership_tests.rs`.
Equivalence: keep each TTS engine's weight validation, missing-folder feedback,
activation/draft persistence, export entry, language fallbacks and layout;
ordinary model routes remain unchanged. Keep CSS specificity and checked/hover
ordering, including checkbox-only grayscale. Preserve capability identifiers,
schemas and permission metadata, runtime dispatch/audit checks and original
tool implementation validation. Event IDs remain fresh per emission; routing,
payload/error fields, cancellation timing, queue ordering and ownership stay.
Path/OS compatibility: do not change paths, provider adapters, deployment
configuration or native manifest. Local browser fixtures run hidden; database
tests use the existing isolated roots and schemas. No new external dependency.
Verification: extend the existing rendered TTS selection suite for language
differences, engine-specific weight/feedback branches, export entry and ordinary
routes; retain TTS export lifecycle coverage. Compare baseline and candidate
computed checkbox/radio styles across checked/disabled/hover combinations.
Add one independently expected descriptor-table test and extend the existing
queued-cancellation test to check exact normal/cancelled lifecycle envelopes
and unique IDs. Preserve every existing test assertion.
Build Web with its full gates, run isolated Core regression and workspace
all-target checks; independently review semantic diffs and separate production
and test line counts. Deploy Windows debug with `-NoRestart`, compare the
Startup artifact hash and run exact-artifact Quick Ask/shortcut/reliability
smokes. Startup sync is required because this batch changes production code.
Rollback/follow-up: revert an individual consolidation if equivalence fails;
finish verification and commit/push this batch before expanding again. Defer
wardrobe preview consolidation and database/LLM/TTS adapter abstractions whose
lock, error or persistence differences make the small reduction unjustified.

Verification adjustment: deleting the unused resolver shifts the existing
`tool_adapter.rs` test-only AppRuntime import from line 302 to 293. Update only
that exact occurrence in `Web/scripts/check-core-boundaries.mjs`; retain the
same rule, path, source text and exemption count, then rerun the gate/self-test
and the complete Web build. Do not replace line matching with a broad allowlist.

### Batch 7 Result

- Changed: unified TTS card assembly and control CSS, removed six unused
  animations and six Agent bridges, shared descriptor values and event context.
- Size: 383 fewer production lines; 358 additional test/acceptance lines;
  source is 25 lines smaller overall. Existing executable tests remain intact.
- Verified: isolated Core regression passed 756 tests, with 29 existing ignored
  cases and the same two real-bootstrap exclusions; complete inventory adds one
  descriptor test. Workspace all-target check and full Web build/gates passed.
- Two rendered TTS suites and 16 control-state comparisons including `::after`
  passed; hover used DevTools-forced pseudo states with independent assertions.
  Boundary self-test, diff check and independent semantic/line review passed.
- Real-run: debug deployed with `-NoRestart`; exact Startup Quick Ask, shortcut
  and reliability smokes all exited 0 with `ok: true`. Startup sync hash:
  `FB3EC766D2BFDB34BA0AC302D2AEFF69951C6B9158EEFA6D01A5641E58A7EEB3`.
- Problems: corrected a hover merge during review and shifted one exact test
  exemption line. Restricted Edge launches failed before assertions; hidden
  unrestricted runs passed. Native headless hover required forced pseudo states.
- Remaining risks: real mouse hover delivery, physical desktop/audible output
  and live-provider quality are not established by these fixtures.
- Evidence: `target/code-ablation/batch7-*` includes failed attempts, computed
  styles, independent source counts, inventories and exact-artifact smoke logs.
- Commit: `refactor: simplify settings and runtime assembly`.

### Third-Pass Reduction

Compared with `d5c122c`, tracked source adds 623 lines and removes 884:
**261 fewer source lines overall**, excluding documentation and generated data.

| Category | Net line change |
|---|---:|
| Production code | -383 |
| Tests and acceptance infrastructure | +122 |
| Total | -261 |

The test total combines 236 removed orphaned infrastructure lines with 358
added regression/acceptance lines. No registered test was removed; the complete
inventory grew from 786 to 787. Independent review checked original production
prefixes, descriptor values, forwarding targets, event timing and UI semantics.

Expanded inspection also covered first-party tool restore scripts, runtime-mode
adapters and persistence/provider helpers. Their cleanup, encoding, locking or
error differences did not justify a shared abstraction or retirement. Paused
features and critical validation/ownership boundaries remain in place.

Across all three passes, tracked source is **1598 lines smaller** than `8b341b3`:
1667 fewer application lines, 259 retired script lines and 328 additional test/
acceptance lines. These are accepted equivalent reductions, not an exhaustion
claim about the remaining codebase.

## Fourth Pass: Remaining First-Party Duplication

Baseline: `341690c`, clean `main` synchronized with `origin/main`.
Scope: continue the requested reduction across first-party application code
and tools, preserving existing features and all critical boundaries. Inspect
new Web/service/runtime areas and supporting tool pipelines; do not repeat
previously rejected consolidations without new equivalence evidence.
Affected surfaces during inventory: this record and STATUS. Record exact files
and executable verification before implementing an accepted coherent batch.
Implementation: use structural graph exploration, caller analysis and literal
clone evidence; prefer meaningful repeated assembly or unused internal layers.
Avoid formatting compression, generic frameworks and deletion of manual entry
points based only on a lack of callers. Preserve every reachable test assertion.
Path/OS compatibility: retain runtime roots and explicit platform adapters.
Verification: use isolated fixtures and relevant existing executable suites,
build the affected layer, run boundary/workspace gates and independently review
equivalence and production/test counts. Deploy and smoke the exact Startup
debug artifact after application changes, without foreground interaction.
Rollback/follow-up: finish, record, commit and push each accepted batch before
starting the next. Retain uncertain candidates and document remaining risks.

### Batch 8: Local UI And Tool Helpers

Status: completed (2026-10-09).
Scope: share five appearance-slider renderings and repeated companion wrapper
properties within their current modules. Share identical environment loading,
JSON extraction, image encoding and dialogue prompts among four voice-tool
scripts, retaining original helper names and script entry points. Remove only
uncalled Counter/consistency/intent fixtures from the internal activity test
cartridges; preserve the live Effects fixture and its registered test.
Affected surfaces:
- `Web/src/UI/Settings/SettingsTabAppearance.tsx`,
  `Web/src/UI/CompanionStage.tsx`, `Web/package.json`,
  `Web/scripts/check-settings-appearance.mjs` (new), and
  `Web/scripts/check-companion-window.mjs`.
- `Tool/skills/multimodal_voice_processing/scripts/{context_llm_filter,
  multimodal_vlm_verify,precision_diarization_pipeline,run_multimodal_pipeline}.py`,
  new sibling `_multimodal_common.py`, and new
  `Tool/skills/multimodal_voice_processing/tests/test_multimodal_common.py`.
- `crates/core/src/engine/activity/test_cartridges.rs` and its retained exact
  test-import location in `Web/scripts/check-core-boundaries.mjs`.
Equivalence: preserve slider labels/ranges/defaults/patch keys/provider visibility
and loading/saving behavior, including the editable GPT style-weight control.
Keep all companion child ordering, per-item interaction conditions and explicit
mascot edit/layer overrides. Tool helper bodies and prompt bytes must match the
originals; preserve environment search depth/precedence, explicit loading time,
JSON recovery and errors, supported direct/package imports, HTTP/retry/TLS and
failure policy. Never import a real model or read live credentials in fixtures.
Path/OS compatibility: keep helpers beside callers so environment discovery
starts in the same directory; use runtime file paths and stdlib only. Keep
Windows stream handling and platform adapters unchanged.
Implementation: small local UI helpers; one side-effect-free Python module with
aliases for legacy names; remove compiler- and reference-proven dead test-only
items. Do not remove production CounterCartridge or any registered test.
Verification: full Web build; new rendered appearance fixture plus extended
companion-window and existing autosave checks. Python unittest covers standalone
helper behavior, baseline prompt equality, caller wiring, direct/package import
and loopback provider response/error behavior; optional dependency shims are
test-only and do not establish GPU/audio pipeline acceptance. Compare complete
Core test inventories, run isolated Core regression, workspace all-target check,
boundary gate/self-test, docs/release gates and independent source/test counts.
Real-run/Startup: deploy rebuilt Windows debug with `-NoRestart`; run exact
Startup Quick Ask/shortcut/reliability smokes and compare the deployed hash.
Rollback/follow-up: restore any group that fails equivalence; retain differing
HTTP policies and other candidates. Record fixture limitations, then commit/push
this completed batch before beginning another.

Verification adjustment: `Web/scripts/check-window-shell.mjs` recognizes the
old inline controlBar ID. Migrate that exact assertion to the local property
factory call while retaining the `isControlsVisible` condition and checking
the factory's ID forwarding. Preserve all other window-shell checks and rerun
the complete Web build and companion executable fixture.

### Batch 8 Result

- Changed: shared appearance slider and companion wrapper assembly, extracted
  four identical voice-tool helpers and removed unused activity test fixtures.
- Size: 259 fewer production lines; 173 additional test/acceptance lines;
  source is 86 lines smaller overall. Every registered Core test is retained.
- Verified: `cargo check --workspace --all-targets --offline` and
  `npm --prefix Web run build` passed. Isolated Core regression passed 756 tests,
  with 29 existing ignored cases and the same two real-bootstrap exclusions;
  the complete 787-test inventory is identical to the baseline.
- Python unittest passed all nine cases, including direct/package entry points
  and loopback HTTP responses. Rendered appearance/companion fixtures, autosave,
  boundary gate/self-test, docs/release gates and independent review passed.
- Real-run: `scripts/deploy-debug.ps1 -NoRestart` rebuilt Windows debug; exact
  Startup Quick Ask, shortcut and reliability smokes exited 0 with `ok: true`.
  Startup sync result: deployed; source and deployment SHA-256 match.
- Problems: updated the exact window-shell assembly assertion and one shifted
  test-import exemption. Restricted Python temporary-file/socket attempts failed;
  the unrestricted isolated run passed without changing production behavior.
- Remaining risks: fixtures use optional-dependency shims and native API mocks;
  GPU/audio pipelines, physical desktop behavior and live-provider quality were
  not exercised. Existing unrelated build warnings remain.
- Evidence: `target/code-ablation/batch8-*` holds semantic comparisons, counts,
  inventories, build/test logs and exact-artifact deployment/smoke results.
- Commit: `refactor: share local UI and voice-tool helpers`.

### Fourth-Pass Reduction

Compared with `341690c`, source adds 560 lines and removes 646:
**86 fewer source lines overall**, excluding documentation and generated data.

| Category | Net line change |
|---|---:|
| Production code | -259 |
| Tests and acceptance infrastructure | +173 |
| Total | -86 |

Independent review confirmed unchanged tool helper bodies/prompt bytes,
preserved live activity fixture/test bodies and the original UI behavior guards.
Across all four passes, source is **1684 lines smaller** than `8b341b3`.
Remaining candidates with differing transport, persistence or ownership behavior
remain separate; this result does not claim the codebase has no further waste.
