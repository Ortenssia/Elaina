# Changelog

Notable changes to Elaina. The product version is defined once in
`elaina-rs/Cargo.toml`; the rules are in the
[engineering guide](elaina-rs/Docs/ENGINEERING_GUIDE.md#versioning) and the
current state is on the [status page](elaina-rs/Docs/STATUS.md).

## 0.2.0 — 2026-10-05

Documentation and version cleanup. Runtime behavior is unchanged except for the
readiness and diagnostics `version` field.

### Changed

- One product version: the Cargo workspace defines it, both crates inherit it,
  the Tauri app reads it from the crate, and `Web/package.json` must match.
  Readiness and diagnostics report the product version instead of
  `object-architecture-v5.8.0`.
- The release gate checks version consistency and static guards for live
  runtime contracts. Retired V3/V4/V5 evidence markers and
  documentation-content assertions were removed.
- `Docs/STATUS.md` replaces `OBJECT_ARCHITECTURE_STATUS.md`. `Docs/programs/`
  keeps only active routes; 78 completed, superseded and paused plans moved to
  `Docs/archive/`.
- The engineering guide gained versioning rules, shorter result records, size
  caps and a release sweep for one-off records. Both READMEs describe modules
  instead of V-numbered tracks.

### Added

- `npm --prefix Web run check:docs`: a maintained Markdown link and anchor
  check, part of the frontend build.
- The [Stardust Workbench roadmap](elaina-rs/Docs/archive/STARDUST_WORKBENCH_ROADMAP.md)
  from 0.2.0 to 1.0.0, including the Coding Hub (archived in favor of the Breathing Companion redesign).

### Paused

- Stardust Activities (Werewolf, Thorn Ruins, roleplay chapters), the mobile
  control plane, social connectors and Linux/macOS packaging. See the status
  page for the full Paused and Backlog lists.

## Before 0.2.0

Earlier development used the `object-architecture-vX` marker (last:
`object-architecture-v5.8.0`) and parallel V3-V7 route numbers. That history
lives in git and in the [documentation archive](elaina-rs/Docs/archive/README.md).
