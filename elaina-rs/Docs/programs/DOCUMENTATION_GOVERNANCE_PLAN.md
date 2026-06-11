# Documentation Governance Plan

This program owns the structure and operating rules of `Docs/`. It exists so
documentation-system updates have a planning and result record without adding
new top-level files.

## Current Objective

Keep the engineering documentation usable as a daily work guide:

- one default entry point for code changes;
- stable references grouped under `reference/`;
- active product/platform routes grouped under `programs/`;
- historical material grouped under `archive/`;
- no top-level document unless it is an entry point, status file, or release
  checklist.

## Update Record: Agent Docs And Planning Guard

Scope:

- Add repository-level instructions so coding agents must read the engineering
  docs and update a planning record before editing governed files.
- Add a local pre-commit guard that rejects governed changes unless a planning
  record is staged in the same commit.

Affected surfaces:

- `AGENTS.md`
- `.gitattributes`
- `.githooks/pre-commit`
- `elaina-rs/scripts/check-planning-record.mjs`
- `Docs/ENGINEERING_GUIDE.md`
- `Docs/programs/DOCUMENTATION_GOVERNANCE_PLAN.md`

Path/OS compatibility check:

- The guard derives the Git root through `git rev-parse --show-toplevel`.
- The hook calls the script through a repository-relative path and uses `node`
  from `PATH`.
- No production app path handling or OS-specific runtime behavior changes.

Implementation steps:

1. Add a top-level `AGENTS.md` that requires docs-first and plan-first work for
   future agent edits.
2. Add a Node-based staged-file checker that detects governed changes and
   requires a staged planning record.
3. Add a versioned Git pre-commit hook that invokes the checker.
4. Configure this local checkout to use the versioned hook path.

Verification:

- Run the planning-record checker directly.
- Run the pre-commit hook directly.
- Run a temporary-index negative check to verify governed changes without a
  planning record fail.
- Run `npm --prefix elaina-rs/Web run check:release-gate`.

Real-run plan:

- Not applicable; this is documentation/process tooling, not app runtime
  behavior.

Startup sync plan:

- Not applicable; no Tauri build is planned for this process-tooling update.

Rollback/follow-up risks:

- The guard is commit-time enforcement; it cannot prove docs were read before
  edits, so `AGENTS.md` remains the pre-edit instruction layer.
- Very small commits will still need a concise planning/result record.
- Contributors must have Node available for the local hook.

Result:

- Added top-level `AGENTS.md` with docs-first and plan-first instructions for
  future coding agents.
- Added `.gitattributes` entries to keep the versioned hook and local `.mjs`
  process scripts on LF line endings.
- Added `.githooks/pre-commit` and
  `elaina-rs/scripts/check-planning-record.mjs`.
- Updated `ENGINEERING_GUIDE.md` with the local planning guard instructions.
- Configured this checkout with `git config core.hooksPath .githooks`.
- `node elaina-rs/scripts/check-planning-record.mjs` passed with no staged
  changes.
- `sh .githooks/pre-commit` passed with no staged changes.
- A temporary-index negative check with only `AGENTS.md` staged failed as
  expected because no planning record was staged.
- `git diff --cached --check` passed.
- `node elaina-rs/scripts/check-planning-record.mjs` passed with the real
  staged change set.
- `sh .githooks/pre-commit` passed with the real staged change set.
- `npm --prefix elaina-rs/Web run check:release-gate` passed.
- Real-run result: not applicable; this was documentation/process tooling.
- Startup sync result: not applicable; no Tauri build was produced.
- Remaining risk: the hook enforces plan records at commit time; agents still
  rely on `AGENTS.md` and the engineering guide for the pre-edit reading step.
- Commit: `chore: enforce planning records for governed changes`.

## Update Record: Startup Build Sync Rule

Scope:

- Add a mandatory post-build rule so verified Windows Tauri `.exe` artifacts are
  synchronized to the configured Startup launch location.

Affected surfaces:

- `Docs/ENGINEERING_GUIDE.md`

Path/OS compatibility check:

- The rule explicitly forbids hard-coded user profile paths.
- The rule requires platform path helpers or a documented deployment script for
  Windows Startup resolution.
- Linux and macOS must use equivalent autostart/launch entries or record the
  feature as `unsupported` or `degraded`.

Implementation steps:

1. Add the Startup sync rule to the mandatory change protocol.
2. Add Startup sync to the default workflow and functional verification gate.
3. Add `Startup sync plan` and `Startup sync result` to planning/result
   templates.

Verification:

- `npm --prefix Web run check:release-gate`.

Real-run plan:

- Not applicable; this is a documentation-only update.

Startup sync plan:

- Not applicable; this update does not produce a new application build.

Rollback/follow-up risks:

- Future build scripts must implement the rule through platform-aware helpers
  rather than copying to a hard-coded Windows path.
- The current rule records the requirement; script automation may still need a
  separate implementation pass if no existing deployment script covers Startup
  synchronization.

Result:

- `ENGINEERING_GUIDE.md` now requires successful Windows Tauri builds to sync
  the verified `.exe` to the configured Startup launch location through
  platform-aware path resolution.
- Planning/result templates now include Startup sync plan/result fields.
- `npm --prefix Web run check:release-gate` passed.
- Real-run result: not applicable; this was a documentation-only update.
- Startup sync result: not applicable; this update did not produce a new
  application build.

## Update Record: Mandatory Change Protocol Audit

Scope:

- Strengthen `ENGINEERING_GUIDE.md` so the pre-change protocol is enforceable,
  not merely advisory.

Affected surfaces:

- `Docs/ENGINEERING_GUIDE.md`
- `Docs/README.md`
- `elaina-rs/README.md`

Path/OS compatibility check:

- No production path or OS behavior changed.
- Documentation now requires portable path helpers and explicit OS
  compatibility entries before future code changes.

Implementation steps:

1. Audit the existing mandatory protocol wording.
2. Replace advisory commit wording with mandatory language.
3. Define where planning records live.
4. Define minimum planning and result record templates.
5. Define real-run evidence requirements for functional updates.

Verification:

- Maintained Markdown local link check.
- `npm run check:release-gate`.

Real-run plan:

- Not applicable; this is a documentation-only update.

Rollback/follow-up risks:

- The rules are intentionally stricter and may slow very small fixes.
- Future work should keep planning records concise so the process does not
  become paperwork instead of engineering control.

Result:

- `ENGINEERING_GUIDE.md` now defines planning record locations, minimum
  planning/result templates, mandatory commit wording, and real-run evidence
  requirements.
- `Docs/README.md` and `elaina-rs/README.md` point documentation-system changes
  to this governance plan.
- Maintained Markdown local link check passed.
- `npm run check:release-gate` passed.
- Real-run result: not applicable; this was a documentation-only update.
- Remaining risk: the protocol is strict. Future updates must keep planning
  records concise so the process controls engineering risk without becoming
  ceremony.

### 2026-06-11: Deployment Rule

Added to `ENGINEERING_GUIDE.md` Build Constraints section: after every plan execution,
build both debug and release Tauri binaries and copy them to `startup/` at the project
root. This ensures the launcher (`启动Rust版本.bat`, `魔女の工房.bat`) runs the latest
build. Previously this step was implicit and easy to forget, causing stale binaries.

## Update Record: 2026-06-11 Program Archive Sweep

Scope:

- Separate active execution routes from completed one-off repair records.
- Preserve the existing long-form architecture status as historical evidence.
- Replace the current status page with a concise, verifiable snapshot.
- Refresh archive and entry-point indexes.
- Synchronize the release documentation test-count contract with the latest
  verified core test baseline.

Affected surfaces:

- `Docs/README.md`
- `Docs/OBJECT_ARCHITECTURE_STATUS.md`
- `Docs/PRERELEASE_CHECKLIST.md`
- `Docs/programs/*.md`
- `Docs/archive/*.md`
- `Web/scripts/check-release-gate.mjs`
- `README.md`

Path/OS compatibility check:

- Documentation paths remain repository-relative.
- No runtime path, deployment behavior, or platform capability changes.
- Archived links must continue to resolve on Windows and POSIX checkouts.

Implementation steps:

1. Keep programs with unimplemented work, blocked acceptance, or durable
   product/platform scope under `Docs/programs/`.
2. Move completed, superseded, or one-off repair records to `Docs/archive/`.
3. Move the long-form architecture status into the archive and write a concise
   current status page.
4. Update inbound links and the archive/entry-point indexes.
5. Update the release-gate documentation baseline from the stale 303-test
   snapshot to the verified 389-test snapshot.

Verification:

- Run a repository-local Markdown link check.
- Run `npm run check:release-gate`.
- Run `npm run build`.
- Run `git diff --check`.

Real-run plan:

- Not applicable; this update changes documentation and its consistency gate,
  not application runtime behavior.

Startup sync plan:

- Not applicable; no Tauri executable is produced by this update.

Rollback/follow-up risks:

- A plan with hidden unfinished work could be archived prematurely. Preserve
  records with explicit pending implementation, blocked real-run acceptance,
  or long-horizon product work.
- Historical links may break after moves. Verify every local Markdown target
  after updating references.

Result:

- Moved 19 completed or superseded one-off repair plans from `programs/` to
  `archive/`.
- Reduced the active program set to 13 records with explicit remaining work or
  durable product/platform scope.
- Preserved the previous 764-line architecture chronology as
  `archive/OBJECT_ARCHITECTURE_STATUS_HISTORY.md`.
- Replaced the current architecture status with a 121-line release snapshot
  covering the verified baseline, active programs, current risks, and durable
  architecture summary.
- Rebuilt `archive/README.md` as a categorized index and linked the active
  program index from `Docs/README.md`.
- Updated moved-document references and repaired repository-relative links in
  the archived status and repair records.
- Updated the release documentation baseline from 303 passed / 6 ignored to
  389 passed / 7 ignored in `README.md`, the current status, and the release
  gate.
- Added an archive-lifecycle item to `PRERELEASE_CHECKLIST.md`.
- Markdown local link check: passed.
- `npm run check:release-gate`: passed.
- `npm run build`: passed, including protocol, window-shell, speech lifecycle,
  release, Linux compatibility, core-boundary, TypeScript, and Vite checks.
- `git diff --check`: passed.
- Real-run result: not applicable; no runtime behavior changed.
- Startup sync result: not applicable; no Tauri artifact was produced.
- Remaining risk: the existing approximately 722 KB frontend chunk warning
  remains unchanged.
- Commit: `docs: archive completed plans and refresh project status`.
