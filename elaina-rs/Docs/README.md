# Elaina Rust Documentation

The default engineering entry point is
[ENGINEERING_GUIDE.md](./ENGINEERING_GUIDE.md). For any code change, start
there first: it contains the mandatory change protocol for planning, portable
paths, OS compatibility, verification, plan updates, and per-update commits.
Then follow its "When To Read More" table instead of opening every roadmap.

This directory is organized to keep daily engineering guidance small:

| Area | Purpose |
|---|---|
| [ENGINEERING_GUIDE.md](./ENGINEERING_GUIDE.md) | Mandatory pre-change protocol and default rules for implementation work. |
| [reference/](./reference/) | Stable contracts: protocol, capability, architecture boundaries, platform behavior, and subsystem references. |
| [programs/](./programs/) | Active execution programs with remaining product or platform work. |
| [OBJECT_ARCHITECTURE_STATUS.md](./OBJECT_ARCHITECTURE_STATUS.md) | Current version, verified gates, completed transitions, and release-relevant status. |
| [PRERELEASE_CHECKLIST.md](./PRERELEASE_CHECKLIST.md) | Release preparation checklist. |
| [archive/](./archive/) | Historical plans, release evidence, and obsolete migration notes. |
| [Configuration ownership](../../Config/README.md) | Active local settings, versioned defaults, prompt templates, and engine configuration. |

The authoritative active-program list is maintained in
[OBJECT_ARCHITECTURE_STATUS.md#active-programs](./OBJECT_ARCHITECTURE_STATUS.md#active-programs).
If a plan is not listed there, treat it as historical unless a current
engineering record explicitly reopens it.

Current product route:
[V6 Stardust](./programs/V6_ROADMAP.md). The completed Lumos V5 route is
preserved in [archive/V5_ROADMAP.md](./archive/V5_ROADMAP.md).

## Reading Policy

Do not treat this folder as a mandatory reading list. A maintainer should need:

```text
ENGINEERING_GUIDE.md
+ at most one specialized reference/program document
+ local code
```

Read broader history only when investigating a regression, release gate failure,
or architectural decision that is not explained by the current guide.

Documentation-structure changes are governed by
[programs/DOCUMENTATION_GOVERNANCE_PLAN.md](./programs/DOCUMENTATION_GOVERNANCE_PLAN.md).

## Document Classes

| Class | Location | Authority |
|---|---|---|
| Daily engineering rulebook | [ENGINEERING_GUIDE.md](./ENGINEERING_GUIDE.md) | First stop for code changes. |
| Current status | [OBJECT_ARCHITECTURE_STATUS.md](./OBJECT_ARCHITECTURE_STATUS.md) | Current truth for version, gates, and completion. |
| Stable reference | [reference/](./reference/) | Durable contracts for subsystems and boundaries. |
| Active program | [programs/](./programs/) | Product/platform route with remaining work. |
| Historical record | [archive/](./archive/) | Context only; not current requirements. |

## Lifecycle Rule

A top-level document must be an entry point, status file, or release checklist.
Everything else belongs in `reference/`, `programs/`, or `archive/`.

Move completed migration plans, obsolete roadmaps, exploratory notes, and
incident reports into [archive/](./archive/). Delete only when the content has
no remaining explanatory value and no inbound reference.
