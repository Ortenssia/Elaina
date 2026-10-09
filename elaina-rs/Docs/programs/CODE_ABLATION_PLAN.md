# Code Ablation

Status: inventory in progress (2026-10-09).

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
