# Engineering Guide

This is the default engineering guide for the Rust/Tauri workspace. For an
ordinary code change, read this file and the local code you are editing. Do not
walk every roadmap unless the change crosses one of the boundaries below.

## Mandatory Change Protocol

These rules apply before every code change.

1. **No hard-coded paths**: path-related code must derive paths from runtime
   configuration, project-root discovery, app data directories, user-selected
   locations, or platform path helpers. Do not embed drive letters, usernames,
   absolute workspace paths, or OS-specific separators in production code.
2. **No single-OS lock-in**: OS-specific behavior must sit behind an explicit
   compatibility entry point, trait, helper, adapter, or `cfg` boundary with a
   deliberate fallback. Platform features must report `supported`, `degraded`,
   `unsupported`, or `unknown` instead of silently assuming Windows, Linux, or
   macOS semantics.
3. **Plan before implementation**: every update that changes code must have a
   written plan before code is edited. The plan must record scope, affected
   surfaces, compatibility concerns, verification commands, real-run plan, and
   rollback or follow-up risk. No plan, no code change.
4. **Commit small completed updates**: each small completed update must be
   committed before starting the next update so the next turn begins from a
   clean worktree. Do not mix unrelated changes in one commit.
5. **Update the plan after implementation**: after every update, synchronize the
   relevant planning document with what changed, what was verified, what failed,
   and what risks or follow-up issues remain.
6. **Build and run functional changes**: after any functional update, rebuild
   and verify the application through background-silent executable tests.
   Passing static checks is not enough. Prefer app-native harnesses, protocol
   integration tests, structured events or logs, persisted-state checks, and
   exact-artifact lifecycle smoke. Record the command, platform, scenario, and
   observed result. If no executable evidence route is available, stop and
   record the blocker rather than treating static checks as sufficient.
   Document-only updates may use documentation link checks and release gates
   instead.
7. **Sync built startup executable**: after a successful Windows Tauri build,
   copy or replace the built `.exe` in the repository-root `Startup` deployment
   directory so the project launcher runs the verified build. This is not the
   Windows shell login Startup folder: never deploy Elaina through
   `[Environment]::GetFolderPath("Startup")`, `$APPDATA/.../Programs/Startup`,
   `shell:startup`, or an equivalent OS autostart location unless a separate,
   explicit autostart feature plan requires it. Use the deployment script
   `elaina-rs/scripts/deploy-debug.ps1` (double-click `elaina-rs/build_debug.bat`),
   which resolves the repository Startup path from its own location; never
   hard-code a user profile path.

## Default Workflow

1. Classify the change.
2. Write or update the relevant plan before editing code.
3. Start from the owning module or UI surface.
4. Expand only when a public contract, persistence shape, capability boundary,
   platform behavior, or release gate changes.
5. Run the smallest automated gate that covers the touched surface.
6. For functional changes, rebuild and verify the app through the strongest
   available background-silent executable route.
7. For Windows Tauri changes, run `elaina-rs/build_debug.bat` (or
   `pwsh -File elaina-rs/scripts/deploy-debug.ps1`): it rebuilds a stale
   frontend with all gates, builds the debug client, verifies that the
   embedded UI is current, and syncs the `.exe` to the repository-root
   `Startup` directory, never the Windows shell login Startup folder.
8. Update the plan with results, problems, Startup sync status, and remaining
   risks.
9. Commit the completed small update before beginning the next one.

## Background-Silent Functional Verification Standard

Repository agents must verify functional changes without routine foreground
desktop interaction. Computer Use and equivalent desktop-control automation
must not be invoked as part of the default implementation, acceptance, release,
or Startup-sync workflow.

1. Build the current executable before accepting functional behavior.
2. Prefer app-native integration or smoke harnesses, executable protocol tests,
   structured runtime events and logs, persisted-state assertions, and
   provider-specific smoke commands.
3. Launch exact debug, release, or Startup artifacts in the background when
   lifecycle evidence is required. Use the documented project root as the
   working directory, keep the launch hidden or non-interactive, wait for the
   scenario's required duration, capture the exit or health result, and stop
   only the process started by the verification command.
4. Reproduce the user workflow through its executable behavior contract.
   Source inspection and static string assertions may support diagnosis but do
   not prove functional behavior.
5. Verify sustained and time-dependent states through deterministic harness
   clocks, event traces, structured logs, process lifecycle checks, or bounded
   polling. A process-alive check alone does not prove the behavior behind a
   control, animation, provider, or persistence boundary.
6. Preserve scenario-specific evidence such as command output, event traces,
   structured logs, test output, persisted records, process lifecycle results,
   or provider smoke records. The result record must name the method and its
   limitations.
7. Do not infer pixel layout, perceived animation quality, audible output,
   interaction ergonomics, or live-provider quality from background evidence.
   Mark those behaviors unverified unless the user explicitly requests a
   separate foreground visual or interactive acceptance pass.
8. Historical plans or result records that mention desktop-control automation
   describe past evidence only. They do not authorize invoking it under the
   current workflow.

## Local Planning Guard

This repository includes a versioned pre-commit hook at `.githooks/pre-commit`.
Enable it in a local checkout with:

```text
git config core.hooksPath .githooks
```

The hook rejects governed staged changes unless a planning record is staged in
the same commit. It is commit-time enforcement; it complements the pre-edit
requirement to read this guide and update the plan before implementation.

## When To Read More

| Change area | Read in addition to this guide |
|---|---|
| Core ownership, dependency direction, file split decisions | [reference/CORE_INTERNAL_BOUNDARY_STANDARD.md](./reference/CORE_INTERNAL_BOUNDARY_STANDARD.md) |
| Backend command payloads, settings scopes, protocol shape | [reference/BACKEND_PROTOCOL.md](./reference/BACKEND_PROTOCOL.md) |
| Capability names, security semantics, approval/audit behavior | [reference/CAPABILITY_INVENTORY.md](./reference/CAPABILITY_INVENTORY.md) |
| Lumos, Life OS, relationship, rhythm, narrative, LifeIntent | [reference/LIFE_OS_TECHNICAL.md](./reference/LIFE_OS_TECHNICAL.md), [archive/V5_ROADMAP.md](./archive/V5_ROADMAP.md) |
| Breathing Companion redesign, unified StageBeat core, perception, Presence | [programs/BREATHING_COMPANION_REDESIGN_PLAN.md](./programs/BREATHING_COMPANION_REDESIGN_PLAN.md) |
| Theater architecture, storage layout, IPC slimming, play modes & subsystem map | [reference/THEATER_ARCHITECTURE.md](./reference/THEATER_ARCHITECTURE.md) |
| Theater TavernCompat dual-pipeline rendering, `elaina-sandbox`, `TavernBridge`, `SlashEngine` | [programs/THEATER_TAVERN_COMPAT_RUNTIME_PLAN.md](./programs/THEATER_TAVERN_COMPAT_RUNTIME_PLAN.md), [programs/THEATER_SPRESET_AND_TAVERN_HELPER_RUNTIME_PLAN.md](./programs/THEATER_SPRESET_AND_TAVERN_HELPER_RUNTIME_PLAN.md) |
| Theater consciousness (`living_mind_four`), `MindJournal`, actor visibility & offstage agendas | [programs/THEATER_CONSCIOUSNESS_PLAN.md](./programs/THEATER_CONSCIOUSNESS_PLAN.md) |
| Theater episodic continuity (`@D1` fact cues), perspective contamination firewall & dossier monotonicity | [programs/THEATER_EPISODIC_CONTINUITY_PLAN.md](./programs/THEATER_EPISODIC_CONTINUITY_PLAN.md) |
| Theater world inference (W0–W2d) and Phase 5 branch-aware resource/agreement settlement | [programs/THEATER_WORLD_SYSTEM_PLAN.md](./programs/THEATER_WORLD_SYSTEM_PLAN.md) |
| Theater Android Tauri v2 client and PC/Android story-tree sync (LAN/Tailscale + WebDAV) | [programs/THEATER_ANDROID_AND_SYNC_PLAN.md](./programs/THEATER_ANDROID_AND_SYNC_PLAN.md) |
| Theater performance baselines, audit remediation & architecture governance | [programs/THEATER_GOVERNANCE_AND_LIGHTWEIGHT_PLAN.md](./programs/THEATER_GOVERNANCE_AND_LIGHTWEIGHT_PLAN.md), [programs/THEATER_AUDIT_REMEDIATION_PLAN.md](./programs/THEATER_AUDIT_REMEDIATION_PLAN.md) |
| 2.5D character avatars, Rig v4 manifest, shared FK skeleton, soft-cloth deformers, lip-sync contract | [reference/CHARACTER_RIG_SPEC.md](./reference/CHARACTER_RIG_SPEC.md), [programs/AVATAR_RIG_V4_REFACTOR_PLAN.md](./programs/AVATAR_RIG_V4_REFACTOR_PLAN.md) |
| Browser, World artifacts, page cache, managed window profile | [reference/ELAINA_BROWSER_DESIGN.md](./reference/ELAINA_BROWSER_DESIGN.md) |
| Linux, WebKitGTK, platform capability fallback, packaging | [reference/LINUX_COMPATIBILITY_PLAN.md](./reference/LINUX_COMPATIBILITY_PLAN.md) |
| Agent runtime loop, task planning, agent memory, command/code execution capabilities (maintenance) | [archive/V7_AGENT_RUNTIME_PLAN.md](./archive/V7_AGENT_RUNTIME_PLAN.md) |
| Historical retired/paused routes (Stardust Workbench, Activities, Coding Hub, ASR, Mobile/Social) | [archive/README.md](./archive/README.md) |
| Documentation structure or engineering-guide policy | [programs/DOCUMENTATION_GOVERNANCE_PLAN.md](./programs/DOCUMENTATION_GOVERNANCE_PLAN.md) |
| Release readiness, version, module status | [STATUS.md](./STATUS.md), [PRERELEASE_CHECKLIST.md](./PRERELEASE_CHECKLIST.md) |

If a change fits more than one row, read only the rows whose contracts you
actually touch.

## Core Engineering Rules

- **Own locally first**: implement behavior in the owning module before widening
  to runtime, interface, persistence, or UI layers.
- **Plan-gated changes**: code changes start only after the relevant planning
  document records the intended scope and verification path.
- **Portable paths only**: production code must use path helpers, runtime roots,
  app data directories, or user-configured locations instead of hard-coded
  absolute paths.
- **Keep contracts explicit**: public command payloads, settings scopes, events,
  capability IDs, and persistence schemas are contracts. Treat changes to them
  as cross-boundary work.
- **Do not split by size alone**: split files when responsibilities are mixed,
  local reasoning is blocked, tests become brittle, or unrelated changes keep
  landing in the same module. Files over 800 lines require investigation, not
  automatic splitting; preserve cohesive orchestration when extraction would
  create a more fragile cross-module contract.
- **Do not hide unsupported platform behavior**: platform features must report
  `supported`, `degraded`, `unsupported`, or `unknown` with actionable status.
- **Keep OS behavior behind compatibility entries**: platform-specific code
  needs an explicit adapter, helper, trait, or `cfg` boundary with a documented
  fallback path.
- **Do not bypass capability governance**: sensitive operations need registered
  capability names, authorization, auditability, and visible approval where
  policy requires it.
- **Keep UI state disposable**: durable state belongs in runtime/domain/storage
  contracts. UI controllers may adapt and validate, but should not become the
  source of truth for business behavior.
- **Prefer stable names over phase names**: code and current docs should name
  durable concepts such as Lumos, World, capability, protocol, runtime, and
  platform support. Phase names belong in archive or release evidence.

## Build Constraints

Every code change requires rebuilding the affected layer before the change can be
verified. The only automatic cross-layer step is the Tauri build script's
frontend refresh described below.

| Layer modified | Minimum build before verification |
|---|---|
| Rust only (`.rs`, `Cargo.toml`) | `cargo build` (debug) — rebuilds Rust crates, links binary |
| Frontend only (`.tsx`, `.ts`, `.css` in `Web/src/`) | `npm --prefix elaina-rs/Web run build` — regenerates `Web/dist/` |
| Both Rust and Frontend | `cargo build -p elaina-tauri` — its build script regenerates `Web/dist/` first when stale |

**Frontend bundle rule**: `elaina-tauri` embeds `Web/dist/` at compile time, and
plain `cargo build` never runs Tauri's `beforeBuildCommand`. The Tauri build
script (`crates/tauri/build.rs`) therefore compares `Web/dist/index.html` with
the frontend inputs (`Web/src`, `public`, `index.html`, `package*.json`, Vite
and TypeScript configs) and runs `npm --prefix Web run build`, including all of
its gates, whenever any input is newer. A failing gate fails the Cargo build
with the npm output. `ELAINA_SKIP_WEB_BUILD=1` opts out and prints a warning
if the embedded bundle is stale. `Web/node_modules` must exist (`npm --prefix
Web ci` once). `cargo build -p elaina-core` does not involve the frontend.
Confirm the embedded bundle with:
```bash
stat elaina-rs/Web/dist/index.html
```

For Rust-only changes, `cargo build -p elaina-core` is sufficient and avoids the
slow `npm run build` step (sub-second vs ~30s).

**Deployment rule**: Routine plan execution is debug-only. Produce and deploy the
debug build to the repository Startup directory after verification. Build or
replace the release artifact only when the user explicitly requests release
preparation or release verification:
```bash
elaina-rs\build_debug.bat                    # debug build + Startup deploy (Windows)
pwsh -File elaina-rs/scripts/deploy-debug.ps1 # same, from any shell
#   -NoRestart  do not relaunch a copy stopped for the deploy
#   -SkipWeb    leave the frontend to the Tauri build script
#   -NoSync     build and verify only;  -Sync  also copy on Linux/macOS

# Explicit release request only:
cargo build -p elaina-tauri --release
cp target/release/elaina-tauri.exe ../Startup/elaina-tauri.exe
```
The `Startup/` directory at the project root contains the supported Rust
launcher entry point (`启动Rust版本.bat`). Failing to deploy here means the
launcher runs a stale binary and the latest changes are invisible. The
deployment script stops a running Startup copy (Windows locks the file),
keeps the replaced binary as `elaina-tauri-debug.previous.exe`, copies through
a temporary file, verifies SHA-256, and relaunches the stopped copy with its
original arguments. Its background fixtures live in
`scripts/test_launch_entrypoints.py` (`DeployDebugTests`). The legacy
Python character workshop is retired; character definitions are maintained as
reviewed manifests under `Characters/<id>/`.

Do not copy Elaina executables into the Windows shell login Startup folder. The
repository-root `Startup` deployment directory and the OS autostart folder are
different concepts. An OS-login autostart feature requires a separate plan,
correct working-directory/root configuration, and explicit user acceptance.

## Gate Selection

| Touch area | Minimum gate |
|---|---|
| Rust core only | `cargo check --workspace` and relevant `cargo test -p elaina-core ...` |
| Frontend only | `npm --prefix Web run build` or the narrower check that covers the edited surface |
| Protocol/settings/capability/release marker | `npm --prefix Web run check:release-gate` |
| Tauri shell/window/platform behavior | `cargo check --workspace` plus the relevant background lifecycle or app-native smoke path |
| Functional behavior | Automated gate plus real app rebuild, Startup sync where applicable, and local run verification |
| Documentation only | `npm --prefix Web run check:docs` and any affected release gate |
| Release preparation | [PRERELEASE_CHECKLIST.md](./PRERELEASE_CHECKLIST.md) |

## Versioning

- The product version is defined once, in `elaina-rs/Cargo.toml`
  (`[workspace.package] version`). Both crates use `version.workspace = true`,
  `tauri.conf.json` sets no version, and `Web/package.json` plus the
  `package-lock.json` root entries must match. The release gate enforces this.
- Runtime surfaces report `env!("CARGO_PKG_VERSION")`; never hard-code a
  version string.
- Until 1.0.0, a milestone bumps the minor version and a fix bumps the patch
  version. Each release gets a `CHANGELOG.md` entry and an annotated `vX.Y.Z`
  tag; see [PRERELEASE_CHECKLIST.md](./PRERELEASE_CHECKLIST.md).
- New text names modules, not phases: Lumos, Stardust Workbench, Stardust
  Activities, Agent Runtime. Retired `object-architecture-vX` and V-numbered
  route names remain in archived records and in existing reference text until
  that text is next edited.

## Planning Records

Planning records must be close to the work they govern.

**Language**: All planning documents (`Docs/programs/*.md`) and reference documents
(`Docs/reference/*.md`) **must be written in English**. Code comments, commit messages,
and UI strings may use Chinese where appropriate, but architectural and planning
documentation is English-only. This ensures consistency, searchability, and
accessibility for all contributors.

| Update type | Planning record location |
|---|---|
| Existing active program | The relevant file under `programs/`. |
| Protocol, capability, boundary, platform, or subsystem contract | The relevant file under `reference/`. |
| Release work | [PRERELEASE_CHECKLIST.md](./PRERELEASE_CHECKLIST.md) and [STATUS.md](./STATUS.md). |
| Cross-cutting documentation governance | [programs/DOCUMENTATION_GOVERNANCE_PLAN.md](./programs/DOCUMENTATION_GOVERNANCE_PLAN.md). |
| Truly new product/platform route | A new file under `programs/`, never the top-level `Docs/` directory. |

Minimum planning record:

```text
Scope:
Affected surfaces:
Path/OS compatibility check:
Implementation steps:
Verification:
Real-run plan:
Startup sync plan:
Rollback/follow-up risks:
```

Minimum result record (at most 25 lines; record commands and pass/fail, not
hash lists, asset names or per-test counts beyond totals; keep detailed logs in
ignored `target/` paths; record Startup sync as `deployed` or `not applicable`):

```text
Changed:
Verified:
Real-run result:
Startup sync result:
Problems encountered:
Remaining risks/follow-up:
Commit:
```

For document-only updates, `Real-run result` and `Startup sync result` may be
`not applicable`; include the documentation checks and release gates that were
run.

## Documentation Policy

Documentation should reduce the number of files a maintainer must read.

- Put durable rules in this guide or a `reference/` document.
- Put temporary execution routes in `programs/`.
- Every update must have a planning record before implementation and a
  result record after verification.
- Move completed or obsolete plans to `archive/`. The planning hook does not
  accept records under `archive/`, so a completed one-off record stays in
  `programs/` until the next release sweep moves it.
- Keep an update record under about 80 lines and a `programs/` file under 800
  lines; when a file exceeds the cap, move its completed records to
  `archive/<NAME>_HISTORY.md`.
- Delete duplicated notes after their content is merged into a durable document.
- Do not add a new top-level document unless it is an entry point, status file,
  or release checklist.

For normal implementation work, the expected documentation path is:

```text
ENGINEERING_GUIDE.md -> one optional reference/program document -> local code
```
