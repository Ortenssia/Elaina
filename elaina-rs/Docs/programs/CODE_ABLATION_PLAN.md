# Code Ablation

Status: five passes completed (2026-10-09); batches 1-9 are verified.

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
