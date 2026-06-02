# Elaina Documentation Index

This directory is organized by how a document should be used.

## Current Architecture Standards

Read these first when changing `crates/core`.

- [CORE_INTERNAL_BOUNDARY_STANDARD.md](./CORE_INTERNAL_BOUNDARY_STANDARD.md) — current ownership, dependency, locality, and layer-boundary rules.
- [CORE_ORGANIZATION_REFACTOR_PLAN.md](./CORE_ORGANIZATION_REFACTOR_PLAN.md) — completed root organization cleanup plan and residual audit notes.
- [CORE_BOUNDARY_CONVERGENCE_PLAN.md](./CORE_BOUNDARY_CONVERGENCE_PLAN.md) — phased plan to make code conform to the current boundary standard.
- [AGENT_CAPABILITY_GOVERNANCE_PLAN.md](./AGENT_CAPABILITY_GOVERNANCE_PLAN.md) — execution plan for unifying agent tools, runtime capabilities, security grants, and UI settings.
- [AGENT_CAPABILITY_GOVERNANCE_AUDIT_AND_FIX.md](./AGENT_CAPABILITY_GOVERNANCE_AUDIT_AND_FIX.md) — audit and concrete fix plan for making agent capability execution honor runtime policy.
- [architecture_layers/README.md](./architecture_layers/README.md) — layer documentation index.

## Protocol And Runtime References

- [BACKEND_PROTOCOL.md](./BACKEND_PROTOCOL.md) — backend command/settings protocol.
- [LIFE_OS_TECHNICAL.md](./LIFE_OS_TECHNICAL.md) — Life OS technical behavior and current surfaces.
- [DIALOGUE_STREAM_IDENTITY_FIX.md](./DIALOGUE_STREAM_IDENTITY_FIX.md) — diagnosis and fix for bilingual stream display and traveler identity injection.
- [ELAINA_BROWSER_DESIGN.md](./ELAINA_BROWSER_DESIGN.md) — two-layer browser design and World artifact behavior.
- [SILLYTAVERN_STYLE_PIPELINE_ROADMAP.md](./SILLYTAVERN_STYLE_PIPELINE_ROADMAP.md) — reply/pipeline design notes.

## Roadmaps

- [OBJECT_ARCHITECTURE_ROADMAP.md](./OBJECT_ARCHITECTURE_ROADMAP.md) — long-running architecture roadmap.
- [CODING_AGENT_ORCHESTRATION_PLAN.md](./CODING_AGENT_ORCHESTRATION_PLAN.md) — technical route for coordinating local Codex and Claude Code through governed, mobile-ready capabilities.
- [MOBILE_APP_CONTROL_PLANE_PLAN.md](./MOBILE_APP_CONTROL_PLANE_PLAN.md) — mobile app architecture, framework decision, pairing route, event transport, and QQ connector prototype plan.
- [V4_ROADMAP.md](./V4_ROADMAP.md) — v4 companion platform roadmap.
- [V5_ROADMAP.md](./V5_ROADMAP.md) — Life OS roadmap.
- [V3_TRANSITION_FRAMEWORK.md](./V3_TRANSITION_FRAMEWORK.md) — v3 transition framework.

## Release Status And Evidence

- [OBJECT_ARCHITECTURE_STATUS.md](./OBJECT_ARCHITECTURE_STATUS.md) — current and historical architecture status.
- [V3_RELEASE_EVIDENCE.md](./V3_RELEASE_EVIDENCE.md) — v3 evidence.
- [PRERELEASE_CHECKLIST.md](./PRERELEASE_CHECKLIST.md) — version bump and release checklist.

## Cleanup Rule

Do not add a new top-level doc without choosing one of these categories. If a document only describes an old layer name or historical migration step, fold it into the relevant current standard or roadmap instead of creating another standalone file.
