# Elaina Documentation

Start with [ENGINEERING_GUIDE.md](./ENGINEERING_GUIDE.md) for any change. It
holds the mandatory change protocol (plan first, portable paths, OS
compatibility, verification, commits) and a "When To Read More" table for
choosing at most one specialized document.

| Area | Purpose |
|---|---|
| [ENGINEERING_GUIDE.md](./ENGINEERING_GUIDE.md) | Mandatory change protocol and daily engineering rules. |
| [STATUS.md](./STATUS.md) | Version source, module state, active programs, paused work, backlog and known risks. |
| [PRERELEASE_CHECKLIST.md](./PRERELEASE_CHECKLIST.md) | Steps for cutting a release. |
| [reference/](./reference/) | Stable contracts: protocol, capabilities, boundaries, platform behavior and subsystems. |
| [programs/](./programs/) | Active routes with remaining work, listed in [STATUS.md](./STATUS.md#active-programs). |
| [archive/](./archive/) | Historical plans and release evidence, indexed by [archive/README.md](./archive/README.md). |
| [Configuration ownership](../../Config/README.md) | Active local settings, versioned defaults, prompt templates and engine configuration. |

Main route: [Breathing Companion & VN Theater Redesign](./programs/BREATHING_COMPANION_REDESIGN_PLAN.md).
Theater architecture reference: [reference/THEATER_ARCHITECTURE.md](./reference/THEATER_ARCHITECTURE.md).

## Reading Policy

Do not treat this folder as a reading list. A maintainer should need:

```text
ENGINEERING_GUIDE.md
+ at most one specialized reference/program document
+ local code
```

Read history only when investigating a regression or a decision the guide does
not explain. Documentation-structure changes are governed by
[programs/DOCUMENTATION_GOVERNANCE_PLAN.md](./programs/DOCUMENTATION_GOVERNANCE_PLAN.md).
`npm --prefix Web run check:docs` checks the links in maintained documents.

## Lifecycle Rule

A top-level document must be an entry point, status file, or release checklist.
Everything else belongs in `reference/`, `programs/`, or `archive/`.
Completed, superseded and paused plans move to `archive/` at each release
sweep. Delete a document only when it has no remaining explanatory value and no
inbound reference.
