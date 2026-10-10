# Code Ablation

Status: eighth pass completed (2026-10-10); batches 1-12 are verified.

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

## Completed Passes 1-4

Passes 1-4 comprise eight verified batches through `3d5e781`. Source is
1684 lines smaller than `8b341b3`, excluding documentation/generated data.
Their plans, evidence summaries and retained-boundary findings are preserved
in [Code Ablation History](../archive/CODE_ABLATION_PLAN_HISTORY.md).

## Fifth Pass: Remaining Local Assembly

Baseline: `3d5e781`, clean `main` synchronized with `origin/main`.
Scope: inspect remaining first-party Rust, Web and tool assembly for equivalent
reductions; retain features, public contracts and critical boundaries.
Affected surfaces: this record and STATUS during inventory; record exact source
files and verification before implementation. Move completed passes 1-4 verbatim
to `archive/CODE_ABLATION_PLAN_HISTORY.md` to keep the active record under 800
lines; retain this entry point, a cumulative summary and an archive index link.
Implementation: structural graph/caller review followed by focused equivalence
checks; accept coherent local consolidations with executable evidence.
Path/OS compatibility: retain runtime roots, platform adapters and isolation.
Verification: build affected layers, run relevant executable regressions and
boundary/docs/release gates; independently review semantic differences/counts.
Real-run/Startup: after application changes deploy Windows debug with
`-NoRestart`, compare the deployed artifact and run background Startup smokes.
Rollback/follow-up: finish each accepted batch, record limitations and commit/
push before expanding. No unsupported deletion or formatting-only reduction.

### Batch 9: Direct Reply And Display Assembly

Status: completed (2026-10-09).
Scope: share the identical finalization of fast, wardrobe and volume replies
inside `crates/core/src/service/dialogue/service.rs`. Consolidate repeated text
rendering and remove unconsumed types/state in
`Web/src/Service/useCompanionDialogueStream.ts`; extend its existing executable
`Web/scripts/check-companion-paragraphs.mjs` fixture to verify captured display
settings remain fixed during a turn and new settings apply on the next turn.
Equivalence: keep route admission, capability/profile checks, tool execution,
cancellation, result wording and configuration unchanged. Retain the four
initial dialogue events, awaited raw-exchange persistence and early error,
reply construction, pipeline processing, voice validation and semantic event
order. Preserve per-route tool flags and turn origin. The Web helper must read
current refs at invocation; retain all stream/segment/reveal/owner behavior.
Implementation: one private reply-finalization method with explicit arguments;
one local display-text helper, and only reference-proven unused Web items.
Keep every existing test and assertion; do not add a generic runtime framework.
Path/OS compatibility: no path, platform, transport or public-contract changes.
Verification: compare original Rust blocks and unchanged routing statements;
exercise actual finalization against an isolated repository and assert event
order, payloads and persisted text. Run Web streaming/paragraph regressions,
full Web build, isolated Core regression and workspace all-target check;
boundary gate/self-test, documentation/release gates and independent diff/count
review must pass. Keep fixtures isolated from live providers and configuration.
Real-run/Startup: rebuild/deploy debug with `scripts/deploy-debug.ps1 -NoRestart`,
verify the Startup artifact hash and run Quick Ask/shortcut/reliability smokes.
Rollback/follow-up: revert an extraction if behavior equivalence fails. Record
coverage limits and separate production/test line totals, then commit and push.

### Batch 9 Result

- Changed: unified three direct-reply endings and four display-text renderings;
  removed a duplicate interface and unconsumed reveal state. Archived the first
  four passes verbatim; the active plan retains their cumulative summary/link.
- Size: 86 fewer production lines and 180 additional test/acceptance lines;
  total source grows by 94 lines. Existing tests and assertions are retained.
- Verified: `cargo test -p elaina-core --lib --offline --no-run` rebuilt the
  test executable; both new direct-reply regressions passed. Isolated full Core
  regression passed 758 tests, with 29 existing ignored cases and the same two
  real-bootstrap exclusions. The complete inventory grows from 787 to 789.
- `cargo check --workspace --all-targets --offline`, `npm --prefix Web run build`,
  paragraph/emotion/speech-ownership fixtures, boundary self-test, docs/release
  gates and independent semantic/count/hash review passed.
- Real-run: isolated PostgreSQL tests verify raw exchange persistence and event
  order, plus rollback/no semantic events/no queued work after a forced failure.
  `scripts/deploy-debug.ps1 -NoRestart` rebuilt and deployed Windows debug;
  exact Startup Quick Ask/shortcut/reliability smokes exited 0 with `ok: true`.
  Startup sync result: deployed; built/deployed hashes match.
- Problems: no behavioral test failures; existing Rust and bundle-size warnings
  remain. Restored unrelated pre-existing formatting after file-local rustfmt.
- Remaining risks: native APIs/transport are mocked in Web fixtures; physical
  desktop behavior, audible output and live-provider quality remain unverified.
- Evidence: `target/code-ablation/batch9-*` contains builds, test results,
  inventories, semantic comparisons, independent counts and artifact smoke logs.
- Commit: `refactor: share direct reply and display assembly`.

### Fifth-Pass Accounting

Compared with `3d5e781`, source adds 302 lines and removes 208, excluding
documentation and generated data. The private production helpers reduce repeated
assembly; the additional executable coverage makes this pass a net source increase.

| Category | Net line change |
|---|---:|
| Production code | -86 |
| Tests and acceptance infrastructure | +180 |
| Total | +94 |

Across all five passes, source is **1590 lines smaller** than `8b341b3`.
Tool inventory found only small remaining exact duplicates; resampling, ASR,
TTS smoke and restore helpers retain different failure/numeric/lifecycle policies,
so those candidates remain separate. The result is not an exhaustion claim.

## Sixth Pass: Local Duplication And Unconsumed State

Baseline: `a5df407`, clean `main` synchronized with `origin/main`.
Scope: inspect remaining first-party application assembly and unused internal
state; select a coherent reduction only after caller and equivalence review.
Affected surfaces: this record and STATUS during inventory; exact code files
and executable verification are recorded before implementation.
Implementation: structural graph exploration and focused literal-clone checks;
preserve existing features, public contracts and critical failure boundaries.
Path/OS compatibility: retain runtime roots and explicit platform adapters.
Verification: build the affected layer and run its existing executable suites,
boundary/docs/release gates and source/test preservation and count checks.
Real-run/Startup: deploy debug with `-NoRestart` after application changes,
compare artifact hashes and execute background Startup lifecycle smokes.
Rollback/follow-up: retain candidates with meaningful policy differences;
finish, record, commit and push the accepted batch before expanding again.

### Batch 10: Persona And Environment Assembly

Status: completed (2026-10-10).
Scope: remove equivalent assembly in `crates/core/src/infra/loader/persona.rs`
and `crates/core/src/runtime/settings/life.rs`; keep helpers private to each owner.
Implementation: share descriptor/outfit prompt selection with an explicit
character directory, and share the environment snapshot used by read, permission
write and forced tick responses. Preserve matching order, prompt bytes, lore-file
precedence, descriptor/YAML fallback, and catalog versus legacy directory names.
Retain write-lock ownership, persistence errors and rollback, default read behavior,
the separate environment and tick-count reads, diary work and all response fields.
Path/OS compatibility: retain runtime-root joins and original path normalization;
no transport, schema, capability or platform contract changes.
Verification: compare original assembly and unchanged surrounding statements;
run hermetic behavioral cases where needed, rebuild Core tests, run the complete
isolated Core regression and workspace all-target check. Run boundary self-test,
documentation/release gates and verify existing test inventories remain intact.
Real-run/Startup: rebuild and deploy debug with `-NoRestart`, verify the deployed
artifact hash and run existing background Quick Ask/shortcut/reliability smokes.
Rollback/follow-up: revert if equivalence fails; retain policy-specific default
profiles and other non-equivalent clones. Record actual source reduction and
coverage limits, update STATUS, then commit and push the completed batch.

### Batch 10 Result

- Changed: shared descriptor/outfit prompt assembly and the six-field environment
  response; retained catalog/legacy paths, fallback order, write rollback and ticks.
- Size: 43 fewer production lines; tracked tests and acceptance files unchanged.
- Verified: rebuilt Core test executable; isolated regression passed 758 tests,
  with 29 existing ignored cases and the same two real-bootstrap exclusions.
  The 789-test inventory is unchanged. Eleven hermetic public-loader cases compare
  old/new prompt bytes and expected matching, file precedence and fallback behavior.
- `cargo check --workspace --all-targets --offline`, boundary gate/self-test and
  docs/release gates passed. Token comparisons preserve literals and confirm the
  extracted assembly and surrounding statements; independent Git/physical counts agree.
- Real-run: debug application rebuilt; exact deployed Startup Quick Ask, shortcut
  and reliability smokes exited 0 with `ok: true`. Startup sync result: deployed;
  built/deployed hashes match. Background fixtures use isolated PostgreSQL schemas.
- Problems: sandbox loopback restrictions and a missing smoke database setting
  required corrected reruns; a probe fixture needed required voice fields.
  Completed runs pass; existing compiler warnings remain.
- Remaining risks: physical desktop interaction, audible output and live-provider
  quality remain unverified; this pass does not claim all remaining code is minimal.
- Evidence: `target/code-ablation/batch10-*` holds builds, regression/probe logs,
  unchanged test inventories, equivalence/count checks and deployed-artifact smokes.
- Commit: `refactor: share persona and environment assembly`.

### Sixth-Pass Accounting

Compared with `a5df407`, source adds 56 lines and removes 99, excluding
documentation and ignored verification evidence.

| Category | Net line change |
|---|---:|
| Production code | -43 |
| Tests and acceptance infrastructure | 0 |
| Total | -43 |

Across all six passes, source is **1633 lines smaller** than `8b341b3`.
Remaining profile defaults, persistence operations and tool fallbacks have
different policies; their apparent duplication is retained.

## Seventh Pass: Repeated Capability Adapters

Baseline: `4a1347e`, clean `main` synchronized with `origin/main`.
Scope: target a complete repeated adapter layer rather than small local helpers.
Selected reference: `CORE_INTERNAL_BOUNDARY_STANDARD.md`, service ownership,
typed runtime ports and capability registry boundaries.

### Batch 11: Built-In Agent Capability Assembly

Status: completed (2026-10-10).
Scope: `crates/core/src/service/agent/capabilities.rs`, this record and STATUS.
Implementation: consolidate 16 repeated metadata/descriptor/trait adapters into
one generic capability wrapper with typed tool handlers. Keep existing public
constructor names and arguments through type aliases and specialized constructors;
retain `Default` for the same stateless tools only. Keep every original descriptor,
metadata name (including TODO capitalization), execution body and dependency type.
Retain registration order, runtime admission/audit paths, grant/sensitivity fields,
input defaults, error propagation, EventBus cloning and weak runtime ownership.
Path/OS compatibility: preserve all tool paths and platform behavior; no schema,
wire protocol, platform port or bootstrap registration changes.
Verification: compare all old/new metadata and complete descriptors with actual
constructors; compare execution bodies and retain existing tests. Exercise shared
trait dispatch with isolated safe tool cases and dependency/error paths. Rebuild
Core tests, run isolated regression and workspace all-target check, then boundary
self-test and documentation/release gates. Count real production and test changes
separately; reject a refactor that merely moves duplication or changes contracts.
Real-run/Startup: deploy debug with `-NoRestart`, compare deployed/build hashes and
run background Startup Quick Ask, shortcut and reliability smokes with fixtures.
Rollback/follow-up: revert if contracts or behavior differ. Record actual reduction,
verification problems, remaining coverage limits and Startup status; commit and
push the completed batch before expanding scope.

### Batch 11 Result

- Changed: one generic registry adapter for 16 typed built-in Agent handlers;
  existing constructor names/arguments, stateless defaults and registration remain.
- Size: 236 fewer production lines; existing tests/acceptance files unchanged.
- Verified: actual old/new constructors produce identical complete metadata and
  descriptors for all 16 tools; 12 defaults retain their constructor contracts.
  Sixteen safe trait-dispatch cases and a poisoned-config-lock case passed.
  Event comparisons retain both UI and Object payloads, excluding generated IDs/time.
- Source proof: descriptors, metadata names, dependency types and execution tokens
  preserved; only rustfmt's equivalent error-closure block is normalized.
  Existing test block and the 789-test inventory are unchanged.
- Rebuilt Core tests: isolated regression passed 758, ignored 29 and excluded the
  same two real-bootstrap cases. Workspace all-target offline check passed.
  Core boundary gate/self-test and documentation/release gates passed.
- Real-run: rebuilt debug client; deployed Startup Quick Ask, shortcut and
  reliability smokes exited 0 with `ok: true`. Startup sync status: deployed;
  built/deployed SHA-256 hashes match. PostgreSQL fixtures use isolated schemas.
- Problems: corrected private-helper visibility and dual-event probe fixtures;
  all comparisons passed. Existing compiler warnings remain; adapter adds none.
- Remaining risks: physical desktop interaction, audible volume output and live
  external-provider quality remain unverified; safe cases avoid those side effects.
- Evidence: ignored `target/code-ablation/batch11-*` records builds, regressions,
  contract/dispatch comparisons, count checks and exact deployed-artifact smokes.
- Commit: `refactor: unify built-in agent capability adapters`.

### Seventh-Pass Accounting

Compared with `4a1347e`, source adds 609 lines and removes 845, excluding
documentation and ignored verification evidence.

| Category | Net line change |
|---|---:|
| Production code | -236 |
| Tests and acceptance infrastructure | 0 |
| Total | -236 |

Across all seven passes, source is **1869 lines smaller** than `8b341b3`.
Independent Git and physical counts agree for every changed source file, including
tool scripts. This pass removes a repeated adapter layer rather than tool features.

## Eighth Pass: Complete The Agent Adapter Layer

Baseline: `5b1691d`, clean `main` synchronized with `origin/main`.
Selected reference: `CORE_INTERNAL_BOUNDARY_STANDARD.md`, service locality,
typed runtime ports and capability registration boundaries.

### Batch 12: Remaining Agent Capability Adapters

Status: completed (2026-10-10).
Scope: `service/agent/{capabilities,file_ops,agent_memory,exec}.rs`, this record
and STATUS. Reuse the existing generic adapter for the six sibling capabilities;
keep the handler protocol and construction helper visible only to this owner.
Implementation: preserve public constructor names and arguments, the same five
stateless defaults, every descriptor and metadata name, and typed memory-store
ownership. Retain execution bodies, filesystem helpers, principal/namespace
validation, output caps, timeouts, cleanup and all existing tests. Keep process
execution unregistered pending its existing containment acceptance requirement;
preserve bootstrap order, dangerous grants and runtime audit/admission paths.
Path/OS compatibility: keep canonical-root and symlink checks, `.git` rejection,
platform shell/Python selection and explicit project-root joins unchanged.
Verification: compare actual old/new constructor metadata and full descriptors,
execution/helper tokens and existing test blocks. Exercise trait dispatch through
isolated file and memory cases plus safe execution validation; rebuild Core tests,
run the complete isolated regression and workspace all-target offline check.
Run boundary gate/self-test and docs/release gates; independently count production
and test changes. Reject reductions that change policy or merely relocate clones.
Real-run/Startup: rebuild and deploy debug with `-NoRestart`, compare deployed and
built hashes, then run background Quick Ask, shortcut and reliability smokes.
Rollback/follow-up: revert failed equivalence; record results, problems, remaining
risks, Startup sync status and commit name, then commit and push this batch.

### Batch 12 Result

- Changed: six more tools reuse the adapter (22 total); original APIs and ownership remain.
- Size: source -118 lines (production -124; test-only import support +6).
  Existing test blocks are byte-identical; no test or acceptance case was removed.
- Contracts: six actual old/new metadata and complete descriptor snapshots match;
  five stateless defaults match. Typed memory-store ownership is unchanged.
- Dispatch: 42 isolated file, memory and command/code cases match, including file
  side effects and principal/namespace isolation. Generated memory timestamps are
  excluded from comparisons; their presence/type remains checked.
- Source proof preserves execution, descriptor and helper/comment tokens; only
  the shared handler protocol and construction helper gain owner-local visibility.
- Rebuilt Core tests: 758 passed, 29 ignored and the same two existing exclusions;
  the 789-test inventory and compiler warning inventory remain unchanged.
- Workspace all-target offline check, boundary gate/self-test and docs/release
  gates passed. Independent Git and physical source counts agree.
- Real-run: debug rebuilt; exact Startup Quick Ask, shortcut and reliability
  smokes exited 0 with `ok: true`. Startup sync status: deployed; hashes match.
- Problems: corrected gate working directory and Windows probe stdout newline
  expectation. Completed checks pass; existing compiler warnings remain.
- Remaining risks: process-tree containment acceptance remains outstanding and
  execution tools stay unregistered. Physical desktop/live-provider quality is unverified.
- Evidence: ignored `target/code-ablation/batch12-*` holds verification artifacts.
- Commit: `refactor: complete agent capability adapter consolidation`.

### Eighth-Pass Accounting

Compared with `5b1691d`, source adds 335 lines and removes 453, excluding
documentation and ignored verification evidence.

| Category | Net line change |
|---|---:|
| Production code | -124 |
| Test-only import support | +6 |
| Total | -118 |

Across all eight passes, source is **1987 lines smaller** than `8b341b3`.
The two adapter passes together remove 354 lines while preserving all 22 tools;
existing tests remain intact and policy-specific storage/containment code is retained.
