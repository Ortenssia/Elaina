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
   written plan before code is edited. The plan can be an active `programs/`
   document section, a focused update note, or a checklist in the relevant
   planning document. No plan, no code change.
4. **Commit small completed updates**: each small completed update should be
   committed before starting the next update so the next turn begins from a
   clean worktree. Do not mix unrelated changes in one commit.
5. **Update the plan after implementation**: after every update, synchronize the
   relevant planning document with what changed, what was verified, what failed,
   and what risks or follow-up issues remain.
6. **Build and run functional changes**: after any functional update, rebuild
   and run the application on a real local instance to verify behavior. Passing
   static checks is not enough. Document-only updates may use documentation link
   checks and release gates instead.

## Default Workflow

1. Classify the change.
2. Write or update the relevant plan before editing code.
3. Start from the owning module or UI surface.
4. Expand only when a public contract, persistence shape, capability boundary,
   platform behavior, or release gate changes.
5. Run the smallest automated gate that covers the touched surface.
6. For functional changes, rebuild and run the app to verify the behavior in
   practice.
7. Update the plan with results, problems, and remaining risks.
8. Commit the completed small update before beginning the next one.

## When To Read More

| Change area | Read in addition to this guide |
|---|---|
| Core ownership, dependency direction, file split decisions | [reference/CORE_INTERNAL_BOUNDARY_STANDARD.md](./reference/CORE_INTERNAL_BOUNDARY_STANDARD.md) |
| Backend command payloads, settings scopes, protocol shape | [reference/BACKEND_PROTOCOL.md](./reference/BACKEND_PROTOCOL.md) |
| Capability names, security semantics, approval/audit behavior | [reference/CAPABILITY_INVENTORY.md](./reference/CAPABILITY_INVENTORY.md) |
| Lumos, Life OS, relationship, rhythm, narrative, LifeIntent | [reference/LIFE_OS_TECHNICAL.md](./reference/LIFE_OS_TECHNICAL.md), [programs/V5_ROADMAP.md](./programs/V5_ROADMAP.md) |
| Browser, World artifacts, page cache, managed window profile | [reference/ELAINA_BROWSER_DESIGN.md](./reference/ELAINA_BROWSER_DESIGN.md) |
| Linux, WebKitGTK, platform capability fallback, packaging | [reference/LINUX_COMPATIBILITY_PLAN.md](./reference/LINUX_COMPATIBILITY_PLAN.md) |
| Settings productization and section-model architecture | [programs/SETTINGS_PRODUCTIZATION_EXECUTION_PLAN.md](./programs/SETTINGS_PRODUCTIZATION_EXECUTION_PLAN.md) |
| Coding-agent orchestration, worktrees, approvals, MCP bridge | [programs/CODING_AGENT_ORCHESTRATION_PLAN.md](./programs/CODING_AGENT_ORCHESTRATION_PLAN.md) |
| Mobile control plane, pairing, event transport | [programs/MOBILE_APP_CONTROL_PLANE_PLAN.md](./programs/MOBILE_APP_CONTROL_PLANE_PLAN.md) |
| Social connector or QQ/message-channel integration | [programs/SOCIAL_ACCOUNT_AGENT_PLAN.md](./programs/SOCIAL_ACCOUNT_AGENT_PLAN.md) |
| Release readiness, version evidence, public status | [OBJECT_ARCHITECTURE_STATUS.md](./OBJECT_ARCHITECTURE_STATUS.md), [PRERELEASE_CHECKLIST.md](./PRERELEASE_CHECKLIST.md) |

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
  landing in the same module.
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

## Gate Selection

| Touch area | Minimum gate |
|---|---|
| Rust core only | `cargo check --workspace` and relevant `cargo test -p elaina-core ...` |
| Frontend only | `npm --prefix Web run build` or the narrower check that covers the edited surface |
| Protocol/settings/capability/release marker | `npm --prefix Web run check:release-gate` |
| Tauri shell/window/platform behavior | `cargo check --workspace` plus the relevant manual or smoke path |
| Functional behavior | Automated gate plus real app rebuild and local run verification |
| Documentation only | Maintained Markdown link check and any affected release gate |
| Release preparation | [PRERELEASE_CHECKLIST.md](./PRERELEASE_CHECKLIST.md) |

Current release marker: `object-architecture-v5.8.0`.

## Documentation Policy

Documentation should reduce the number of files a maintainer must read.

- Put durable rules in this guide or a `reference/` document.
- Put temporary execution routes in `programs/`.
- Every code update must have a planning record before implementation and a
  result record after verification.
- Move completed or obsolete plans to `archive/`.
- Delete duplicated notes after their content is merged into a durable document.
- Do not add a new top-level document unless it is an entry point, status file,
  or release checklist.

For normal implementation work, the expected documentation path is:

```text
ENGINEERING_GUIDE.md -> one optional reference/program document -> local code
```
