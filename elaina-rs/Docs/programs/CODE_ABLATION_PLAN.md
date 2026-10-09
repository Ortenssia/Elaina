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
