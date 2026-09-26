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

## Update Record: README Refresh And Main-Only Branch Cleanup (2026-09-26)

Status: documentation and branch cleanup verified; publication follows the commit.

Scope:

- Refresh the root and Rust workspace READMEs to describe the current PSD/Web
  Canvas companion, Lumos, Stardust, agent runtime, settings and speech surfaces.
- Repair stale documentation links and clarify reproducible development commands,
  working directories, local dependencies and deployment boundaries.
- Publish the completed documentation update and existing main history; remove
  local and origin side branches after checking that their work is retained.

Affected surfaces: `README.md`, `elaina-rs/README.md`, this planning record and
Git branch references. Preserve unrelated staged and unstaged work.

Path/OS compatibility check: use repository-relative documentation links and
commands; distinguish Windows native Git/worktree paths from WSL paths. Existing
Windows worktrees must not be pruned as missing merely because WSL cannot resolve
Windows absolute paths. Preserve worktree files and detached commits if needed.

Implementation steps:

1. Inspect current documentation, version evidence, recent commits and branches.
2. Update README entry points without changing runtime behavior or release markers.
3. Check Markdown targets, release documentation contracts and whitespace.
4. Commit only the documentation scope through the planning guard.
5. Verify side-branch ancestry or patch equivalence, preserve any unique history,
   publish main without force, and remove obsolete local/origin branches.

Verification: repository-local Markdown target and anchor audit;
`npm --prefix elaina-rs/Web run check:release-gate`; scoped `git diff --check`;
planning guard; final local and remote branch enumeration and main SHA comparison.

Real-run plan: not applicable; documentation and branch maintenance only.
Startup sync plan: not applicable; no executable is built or deployed.
Rollback/follow-up risks: concurrent changes in the shared checkout must remain
untouched. Do not delete unique history or an active worktree. Remote publication
requires the configured Git credential path; never expose credential contents.

Changed:

- Refreshed both READMEs for the PSD/Web Canvas renderer, current product tracks,
  settings/speech surfaces, reproducible dependency installation and explicit
  build/test working directories. Repaired the archived V5 link and added current
  status, V6/V7 and configuration entry points. Kept the release marker unchanged.
- Audited all 11 local side branches: all 13 commits outside main ancestry have
  equivalent patches on main (`git cherry` reports only `-` entries).
- Saved and verified `.git/branch-cleanup-20260926-205146.bundle` plus its JSON
  reference map before deletion. The incremental bundle requires the retained
  main history and can restore the old side-branch tips if needed.
- Detached the clean companion worktree at its original `45dbf15` commit, keeping
  its checkout and files intact, then deleted the 11 redundant branch names.
- Native Windows Git fetch pruned the already-deleted `origin/codex/v3-framework`
  tracking ref. Remote `ls-remote --heads origin` confirmed only main exists.

Verified:

- Markdown audit: 138 documents, 246 local links and 4 anchors referenced by the
  edited documents; zero missing targets or anchors.
- `npm --prefix elaina-rs/Web run check:release-gate`: passed.
- Scoped `git diff --check`: passed.
- Recovery bundle validation passed. Local branch enumeration contains only main;
  the retained secondary worktree is detached. Remote heads contain only main.
- Commit is restricted to the two READMEs and this planning record; the configured
  planning hook runs on that commit. Publish main with ordinary `git push`, then
  compare its SHA with origin/main and the remote main head.

Real-run result: not applicable; no functional change.
Startup sync result: not applicable; no executable was produced.
Problems encountered: WSL Git lacked HTTPS credentials; the existing native
Windows Git credential setup successfully fetched origin. Windows worktree paths
were inspected using native Git rather than pruning valid Windows checkouts.
Remaining risks/follow-up: unrelated working-tree edits are retained and excluded
from this documentation commit. Existing main commits are included in publication;
this documentation verification does not rerun their functional acceptance.

Commit: `docs: refresh project overview and development guide`.

## Update Record: Retired Documentation And Configuration (2026-09-24)

Status: complete.

Scope and evidence:

- Remove the unconsumed legacy `Config/app.yaml`, `Config/modes.yaml`, and
  `Config/routing.yaml`. Tracked-source searches find no application readers;
  the memory-performance plan already identifies routing/degradation as dead
  configuration. Preserve local `Config/setting.yaml`, `.env`, dialogue prompts,
  character assets, engine settings, and ongoing E5 work.
- Remove the empty legacy `Web/tailwind.config.js` only after confirming the
  maintained Vite/CSS entry points do not load it; compare built CSS with the
  existing artifact. Keep active Python tooling configuration in `pyproject.toml`.
- Move completed/retired renderer, Python-runner, SQLite, workspace-selection,
  service-boundary, TTS-contract and Windows-startup records into `archive/`.
  Preserve evidence, rebase relative links, and update inbound references.
- Archive the obsolete root Conda recovery snapshot. Provide current configuration
  ownership guidance and point readers to maintained engine setup/dependency
  entry points without reviving the deleted Python app or unused voice engines.
- Remove retired programs from the active status index and explicitly distinguish
  historical baseline results from current scoped verification.

Affected surfaces: tracked legacy configuration, Web build configuration, root
and workspace documentation, documentation indexes and this planning record.
No command/schema/runtime setting or persisted user-data migration is intended.
Paths remain repository-relative; no new platform-specific runtime paths.

Verification: repository-local Markdown target/link audit before and after moves;
retired-path/config-reader searches; `git diff --check`; planning guard; full
`npm --prefix Web run build`; CSS artifact comparison; current config-loader
executable tests and Debug build in the isolated clean checkout. Run the release
and configuration gates, then synchronize the accepted Debug artifact to the
repository-root Startup directory if rebuilt. Never use the OS login Startup.

Real-run method: executable loader regressions use temporary settings/VFS fixtures;
frontend gates execute production policy modules. No live settings, providers,
database, environments or models will be modified.

Rollback/risk: recover retired files through Git history; archived plans are
historical evidence, not current operating instructions. External scripts outside
this repository might still refer to unused files and require explicit migration.
Keep active plans with unfinished product work. Document all observed verification
limits and commit the completed cleanup before starting unrelated work.

Implementation refinement: the release gate currently requires the obsolete
literal `417 passed, 7 ignored` in the active README. Replace that count assertion
with a contract requiring the maintained test command and a link to the status
page's verification records. Keep historical test results in the dated status
section. Validate the gate with positive and negative fixture cases before the
full frontend rebuild. This avoids forcing future docs to repeat stale totals.

Results:

- Deleted the three unconsumed runtime YAML files and empty legacy Tailwind
  configuration. No application reader or build import refers to those paths.
  Active local settings, environment secrets, dialogue prompts and Python tooling
  configuration were retained.
- Archived nine historical records (eight completed/retired program records plus
  the obsolete Conda recovery snapshot), with archive banners and updated inbound
  links. Corrected the native renderer reactivation claim and removed its row from
  the active-program list. Kept open memory/performance work in `programs/` and
  recorded the unused degradation configuration's retirement explicitly.
- Added `Config/README.md` and linked it from maintained entry points. Corrected
  active TTS engine names, the stale V7 proposal-only status and undated test totals.
- The release gate now requires a maintained test command linked to verification
  records instead of requiring a frozen test count. One positive and three negative
  executable fixture cases passed against the actual gate assertion.

Verification and real-run results:

- Markdown target audit: 129 maintained/history/config documents and 218 local
  links, zero missing targets after archive/rebase. The baseline had 128 documents
  and 182 local links, also with zero missing targets. Archived source-code paths
  in historical prose remain evidence of the old tree, not current API links.
- Retired configuration-reader scan: zero code references across maintained
  tracked Rust/TypeScript/Python/JS/shell/JSON/TOML files. Active YAML settings and
  dialogue prompts retain their existing loaders.
- Full `npm --prefix Web run build`: passed, including release, configuration,
  model-catalog, speech and dependency-boundary gates. CSS SHA-256 before/after:
  `9A7DE566D598591A5AC2A42EE0BA9A2DACE55B9AE60B3AEB4BD66E09E0AE1D0C`.
  Output CSS and frontend asset names are unchanged after removing the unused file.
- `cargo test -p elaina-core --lib infra::loader::config -- --test-threads=1`:
  31 passed, covering temporary native/VFS settings, scoped updates and policy
  round trips. `cargo build -p elaina-tauri`: Debug passed.
- `git diff --check`, release gate and staged planning guard: passed.
- Logs: `%TEMP%/elaina-doc-config-cleanup-{web,config-tests,build}.log`.

Problems and limits:

- The first Web build exposed the stale release assertion requiring the old
  `417 passed, 7 ignored` text. Updated its contract and reran the full build.
- Vite retains existing mixed-import and bundle-size warnings. No live engine,
  production database, visual/audio acceptance or E5 integration was exercised;
  this change does not alter application Rust/TypeScript behavior.
- External scripts outside the tracked repository are not covered by the reader
  scan; Git history retains deleted configuration if an external consumer needs
  migration. Historical absolute paths in archived recovery notes are explicitly
  marked non-operational.

Startup sync:

- Debug only, 44,584,960 bytes. Source and repository Startup SHA-256 match:
  `4A46C7CD015A08FF8C7690750FF8FB0E5BCA1CF1AC534DCD35CDCCAA1D6C8AD7`.
- Frontend CSS/JS assets are unchanged. No OS login Startup directory was touched.
  The isolated build excludes the user's pre-existing uncommitted E5 changes.

Commit: `chore(docs): archive retired plans and remove unused configuration`.


## Update Record: Background-Silent Functional Verification

Status: complete.

Scope:

- Remove foreground desktop automation and Computer Use from the default
  repository verification workflow.
- Make background-silent executable tests the standard autonomous acceptance
  route for functional changes.
- Preserve strict evidence boundaries for behavior that is inherently visual,
  audible, interactive, or dependent on a live provider.

Affected surfaces:

- `Docs/ENGINEERING_GUIDE.md`
- `Docs/programs/DOCUMENTATION_GOVERNANCE_PLAN.md`

Path/OS compatibility check:

- The policy is platform-neutral and does not change production paths or
  runtime behavior.
- Background launch commands must still use the documented project root,
  runtime configuration, and platform path helpers.

Implementation steps:

1. Replace the desktop-interaction-oriented real-run standard with a
   background-silent functional verification standard.
2. Define the preferred evidence order: app-native harnesses, executable
   protocol tests, structured events/logs, exact-artifact lifecycle smoke, and
   persisted-state checks.
3. Prohibit routine autonomous invocation of foreground desktop automation.
4. Retain an explicit exception for user-requested visual or interactive
   acceptance and forbid inferring those results from background evidence.

Verification:

- Run the maintained release documentation gate.
- Run `git diff --check`.
- Confirm the active engineering guide contains no instruction to invoke
  Computer Use or routine desktop automation.

Real-run plan:

- Not applicable; this is a documentation-only policy update.

Startup sync plan:

- Not applicable; no application artifact changes.

Rollback/follow-up risks:

- Background evidence cannot prove pixel layout, perceived audio, or
  interaction ergonomics. Those behaviors must remain explicitly unverified
  unless the user requests and observes a dedicated foreground acceptance
  pass.
- Existing historical result records may mention prior automation attempts;
  they are evidence history, not current authorization or workflow policy.

Changed:

- Replaced the desktop-oriented real-run standard with a background-silent
  functional verification standard.
- Made app-native harnesses, executable protocol tests, structured events and
  logs, persisted-state checks, and hidden exact-artifact lifecycle smoke the
  default evidence routes.
- Prohibited routine repository-agent invocation of Computer Use and equivalent
  foreground desktop-control automation.
- Kept user-requested visual or interactive acceptance as an explicit,
  separately reported exception.

Verified:

- `npm --prefix Web run check:release-gate`: passed.
- `node scripts/check-planning-record.mjs`: passed.
- `git diff --check`: passed with line-ending conversion warnings only.
- Active-guide search found no instruction to invoke Computer Use, desktop
  automation, direct interaction, or manual visual verification.

Real-run result:

- Not applicable; this was a documentation-only policy update.

Startup sync result:

- Not applicable; no application artifact changed.

Problems encountered:

- Active program history contains prior Computer Use evidence and old blocked
  attempts. The new guide explicitly classifies those entries as historical
  evidence rather than current authorization, avoiding destructive history
  rewrites.

Remaining risks/follow-up:

- Background verification cannot establish visual polish, perceived audio, or
  interaction ergonomics. Those claims remain unavailable unless the user
  explicitly requests a separate foreground acceptance pass.

Commit: `docs: default verification to background silent tests`.

## Update Record: Tool-Independent Desktop Acceptance

Scope:

- Remove Computer Use as a required or blocking dependency in repository
  verification policy.
- Preserve the requirement for executable, observable functional evidence.
- Close the companion response plan using its completed automated behavior
  matrix, rebuilt artifacts, and release startup smoke without claiming live
  provider audio that was not observed.

Affected surfaces:

- `Docs/ENGINEERING_GUIDE.md`
- `Docs/programs/COMPANION_RESPONSE_PRESENTATION_AND_SPEECH_RELIABILITY_PLAN.md`
- `Docs/programs/DOCUMENTATION_GOVERNANCE_PLAN.md`

Path/OS compatibility check:

- No production path handling or OS-specific runtime behavior changes.
- The replacement policy is tool-independent and applies on every supported
  desktop platform.

Implementation steps:

1. Replace the Computer Use-specific desktop standard with a tool-independent
   real-run evidence standard.
2. Define acceptable evidence combinations and retain explicit limits on what
   may be claimed.
3. Remove Computer Use as a blocker from the companion response plan and
   distinguish completed shared response behavior from live provider-audio
   acceptance owned by the TTS plan.
4. Synchronize the already-built and verified companion artifacts to the
   repository Startup directory after the revised acceptance gate passes.

Verification:

- Repository-local Markdown link check.
- `npm --prefix elaina-rs/Web run check:release-gate`.
- `git diff --check`.
- SHA-256 comparison between built and Startup debug/release executables.

Real-run plan:

- Use the already-recorded release startup smoke and executable behavior
  matrices. Do not require or retry Computer Use.

Startup sync plan:

- Synchronize the previously rebuilt and startup-smoked debug/release artifacts
  after this policy update removes the only remaining companion-plan blocker.

Rollback/follow-up risks:

- Tool-independent acceptance can become too permissive if evidence is vague.
  Every result record must name the scenario, command or interaction method,
  observed result, and any behavior that remains unverified.
- Live provider audio must remain explicitly unverified when providers are
  offline; it is not inferred from tests or process startup.

Result:

- Replaced the desktop verification standard with a tool-independent functional
  evidence policy. A missing or failed interaction plugin is no longer a
  repository acceptance blocker.
- Closed the shared companion response-presentation plan using its recorded
  executable behavior matrices, rebuilt debug/release artifacts, and release
  startup lifecycle smoke. Live-provider audio remains explicitly unverified
  under the active TTS plan.
- Repository-local Markdown link check passed for 70 Markdown files.
- `npm --prefix elaina-rs/Web run check:release-gate` passed.
- `git diff --check` passed with existing line-ending conversion notices.
- Startup synchronization completed and SHA-256 hashes match the built
  artifacts:
  - release:
    `929A39DB05FDC37F5EE3437480FC4B7F5A011A8B7E0BC5F8ACB79E8EBA5001BD`
  - debug:
    `D6CE18909DD0E97692B017440445843CD3434A02F1699FD2D51DC46C52E6C51C`
- No production code changed. The previously recorded release startup smoke is
  the exact-artifact lifecycle evidence for this policy update.

Problems:

- The unavailable desktop automation plugin is intentionally not retried
  because the revised policy does not require it.

Remaining risks:

- Live-provider audible-speech behavior remains unverified while the required
  providers are offline and must be accepted through the active TTS plan.

Commit: `docs: make desktop acceptance tool-independent`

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
