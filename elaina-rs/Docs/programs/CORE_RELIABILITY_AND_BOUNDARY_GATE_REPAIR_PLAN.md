# Core Reliability And Boundary Gate Repair Plan

Status: complete

## Scope

Deliver two small, separately committed repairs discovered by the 2026-08-07
performance and structure audit:

1. remove the deterministic nested-lock deadlock in the SQLite memory snapshot
   path; and
2. make the core dependency-boundary gate execute reliably on Windows without
   hiding pre-existing architectural debt.

This update does not move ownership between core layers, change public protocol
payloads, tune dialogue behavior, or perform release work.

## Affected Surfaces

- `crates/core/src/infra/database/sqlite_memory/mod.rs`
- focused SQLite memory repository tests in the same module
- `Web/scripts/check-core-boundaries.mjs`
- this planning record

The two repairs will be committed independently. The planning record will be
updated and staged with each governed commit.

## Path And OS Compatibility Check

- The SQLite repair is platform-neutral and does not change database paths or
  schema.
- The boundary gate must invoke `rg` with an argument array and no shell-specific
  quoting so the same glob works on Windows, Linux, and macOS.
- The gate must distinguish ripgrep exit status `1` (no matches) from execution
  failures and must fail closed when `rg` cannot run.
- Any test fixture or self-test data must use the OS temporary directory and must
  not embed a workspace drive or username.

## Implementation Steps

### Update A: SQLite memory snapshot deadlock

1. Extract a count helper that accepts the already-locked `&Connection`.
2. Reuse that helper from both `get_memory_counts()` and
   `get_memory_snapshot()` so snapshot assembly takes the connection mutex only
   once.
3. Add regression coverage proving a snapshot returns its counts and that the
   repository remains usable for a subsequent operation.
4. Verify, update this record, and commit Update A before editing the boundary
   gate.

### Update B: portable core-boundary gate

1. Replace shell-string execution with `spawnSync` argument arrays.
2. Preserve file and line identity, correctly exclude test-only matches, and
   make file filters operate on paths instead of matched source text.
3. Broaden the existing rules where necessary so fully qualified `crate::...`
   references are not invisible.
4. Record current production violations as explicit, exact baseline debt. The
   gate must report that debt and fail on any unrecognized violation rather than
   claiming the tree is fully clean.
5. Add a deterministic self-test proving that a new violation is detected and
   that an invalid `rg` execution fails closed.
6. Verify, update this record, and commit Update B separately.

## Verification

Update A:

```powershell
cargo test -p elaina-core memory_snapshot -- --nocapture
cargo build -p elaina-core
```

Update B:

```powershell
node Web/scripts/check-core-boundaries.mjs --self-test
npm --prefix Web run check:core-boundaries
npm --prefix Web run build
```

Shared checks:

```powershell
git diff --check
git status --short
```

All Rust builds are debug builds. No release command is authorized by this
plan.

## Real-Run Plan

- Update A uses an in-memory SQLite repository as an executable regression
  harness. It must complete normally instead of relying on a timeout that could
  leave a blocked test thread behind.
- Update B uses the production script plus its isolated self-test. A full Web
  build must exercise the same boundary gate that runs in routine development.
- No foreground desktop interaction is required for either repair.

## Startup Sync Plan

Not applicable unless a Windows Tauri executable is built. Update A only
requires the core debug build, and Update B only requires the Web build. No
release or Startup executable will be replaced.

## Rollback And Follow-Up Risks

- The memory helper must preserve the exact existing count keys and snapshot
  JSON shape.
- The boundary checker currently masks known dependency inversions. Turning the
  gate on without an explicit baseline would break every Web build before those
  separate architectural migrations are planned.
- Exact baseline entries are temporary debt, not exemptions from the boundary
  standard. A later ownership migration should remove them one by one.
- Large dependency moves, dialogue latency changes, renderer optimizations, and
  legacy-code removal remain outside this plan.

## Results

### Update A

Changed: extracted a connection-reusing memory-count helper, removed the
nested connection lock from snapshot assembly, and added a regression test
covering the complete snapshot/count shape plus a post-snapshot write.

Verified: `cargo test -p elaina-core memory_snapshot -- --nocapture` passed
(1 passed, 924 filtered); `cargo build -p elaina-core` passed as a debug build;
targeted rustfmt and `git diff --check` passed.

Real-run result: the in-memory SQLite harness returned all seven snapshot
sections and all seven count keys, then accepted a second dialogue turn and
reported the updated count. This exercises the formerly blocking path without
desktop interaction.

Startup sync result: not applicable; no Tauri executable was built and no
Startup artifact was replaced.

Problems encountered: the intentionally clean Cargo target required a full
debug dependency compile. Existing unrelated compiler warnings remained; no
new warning was introduced by this update.

Remaining risks/follow-up: snapshot assembly still intentionally holds one
connection guard across all component queries so the returned view stays
internally consistent. Query-volume optimization is a separate follow-up.

Commit: `fix(memory): avoid nested snapshot lock`.

### Update B

Changed: replaced shell-string boundary scans with fail-closed `spawnSync`
argument arrays and ripgrep JSON parsing; made paths, lines, submatches, file
targets, grouped imports, and alias imports explicit; added exact production
and test-only baselines; and added the missing service-to-runtime/engine family
of boundary rules. The gate now reports 28 known production debt occurrences
instead of claiming the tree is clean, while rejecting any new, moved, removed,
or duplicated occurrence.

Verified: `node Web/scripts/check-core-boundaries.mjs --self-test` passed;
`npm --prefix Web run check:core-boundaries` passed with 28 known debt
occurrences and zero new violations; `npm --prefix Web run build` passed all
TypeScript, protocol, window-shell, speech-lifecycle, release-gate,
Linux-compatibility, core-boundary, and Vite gates (153 modules); and
`git diff --check` passed. An independent read-only review found no remaining
blocker after the final changes.

Real-run result: on Windows, the production gate executed ripgrep without a
shell, identified five interface, one domain/life, five engine-to-infra, and
seventeen service-to-runtime/engine production debt occurrences, excluded
sixteen exact test-only occurrences, and completed with zero unrecognized
violations. Its isolated self-test also proved direct, grouped, and alias import
detection; line-bound debt movement; duplicate counting; stale baselines;
ripgrep status 1; and missing-ripgrep failure behavior.

Startup sync result: not applicable; the Web build did not produce a Tauri
executable and no Startup artifact was replaced.

Problems encountered: the first portable scan exposed previously hidden
architecture debt. Review also found that the initial revision omitted the
service boundary, did not bind production debt to lines, and missed grouped and
alias imports. Those gaps were corrected before acceptance. The implementation
was reduced from an over-complex Rust test-module parser to explicit,
fail-closed test fingerprints, keeping the gate dependency-free.

Remaining risks/follow-up: the 28 production entries remain architectural debt
and should be removed through separate ownership migrations. The lexical
grouped-import rule may conservatively flag a comment or nested same-name path;
because no grouped violation is baselined, that case fails closed for review.
The Web build still reports the pre-existing single-chunk and mixed
static/dynamic-import warnings; bundle splitting remains outside this update.

Commit: `fix(tooling): make core boundary gate portable`.
