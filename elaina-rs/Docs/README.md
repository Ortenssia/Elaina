# Elaina Documentation Index

This directory is the active documentation surface. Historical plans, release
evidence, and one-off fix notes live under [archive/README.md](./archive/README.md).

## Start Here

- [OBJECT_ARCHITECTURE_STATUS.md](./OBJECT_ARCHITECTURE_STATUS.md) — current version, verified gates, and implementation status.
- [CORE_INTERNAL_BOUNDARY_STANDARD.md](./CORE_INTERNAL_BOUNDARY_STANDARD.md) — current `crates/core` ownership and dependency rules.
- [BACKEND_PROTOCOL.md](./BACKEND_PROTOCOL.md) — backend command/settings protocol.

## Architecture References

- [architecture_layers/README.md](./architecture_layers/README.md) — concise per-layer ownership notes.
- [CAPABILITY_INVENTORY.md](./CAPABILITY_INVENTORY.md) — current capability governance and registered capability surface.
- [LIFE_OS_TECHNICAL.md](./LIFE_OS_TECHNICAL.md) — Life OS technical behavior and runtime surfaces.
- [ELAINA_BROWSER_DESIGN.md](./ELAINA_BROWSER_DESIGN.md) — two-layer browser design and World artifact behavior.

## Active Roadmaps

- [OBJECT_ARCHITECTURE_ROADMAP.md](./OBJECT_ARCHITECTURE_ROADMAP.md) — long-running object architecture route.
- [V5_ROADMAP.md](./V5_ROADMAP.md) — Life OS roadmap.
- [CODING_AGENT_ORCHESTRATION_PLAN.md](./CODING_AGENT_ORCHESTRATION_PLAN.md) — Codex/Claude Code orchestration route.
- [MOBILE_APP_CONTROL_PLANE_PLAN.md](./MOBILE_APP_CONTROL_PLANE_PLAN.md) — mobile app, pairing, event transport, and QQ connector plan.
- [SOCIAL_ACCOUNT_AGENT_PLAN.md](./SOCIAL_ACCOUNT_AGENT_PLAN.md) — social account connector, QQ bot prototype, outbound approval, and agent-coding bridge route.
- [LINUX_COMPATIBILITY_PLAN.md](./LINUX_COMPATIBILITY_PLAN.md) — Linux build, runtime, desktop integration, packaging, and degraded-capability route.
- [SETTINGS_PRODUCTIZATION_EXECUTION_PLAN.md](./SETTINGS_PRODUCTIZATION_EXECUTION_PLAN.md) — Settings productization, section-model split, navigation, form feedback, and advanced-console containment route.

## Release

- [PRERELEASE_CHECKLIST.md](./PRERELEASE_CHECKLIST.md) — version bump and release checklist.

## Archive Rule

Do not add a new top-level doc unless it is a current standard, protocol,
active roadmap, technical reference, or release checklist. Completed migration
plans, historical release evidence, incident reports, and exploratory notes
belong under [archive/](./archive/).
