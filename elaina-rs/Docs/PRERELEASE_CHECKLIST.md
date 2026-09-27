# Pre-Release Checklist

This file codifies what must be verified and updated before every version bump. Run through every item; do not skip.

## Before Bumping Version

### 1. Compilation & Tests

- [ ] If `Web/dist` is absent, run `npm run build` from `Web/` before the workspace Tauri check
- [ ] `cargo check --workspace` passes with zero errors
- [ ] `cargo test -p elaina-core` passes (all non-ignored tests green)
- [ ] `cargo test --workspace` passes
- [ ] `cargo fmt --check` passes with zero diffs

### 2. Frontend

- [x] `npm run build` passes (tsc + check:protocol + check:window-shell + check:release-gate + vite build)
- [ ] `npm run check:protocol` passes standalone
- [ ] `npm run check:window-shell` passes standalone
- [ ] `npm run check:release-gate` passes standalone

### 2b. Linux Compatibility

- [ ] `npm run check:linux-compat` passes standalone
- [ ] Packaging: AppImage, deb, or rpm artifact builds successfully on Linux
- [ ] Launch smoke: packaged Linux binary boots successfully with no crashes
- [ ] Managed-window smoke: transparent window overlay or fallback normal window mode functions under X11/Wayland
- [ ] Diagnostics: platform compatibility telemetry reports expected degraded or supported statuses for local capture, volume, sensing, and TTS engines

### 3. Documentation (must be synchronized)

- [ ] `Docs/OBJECT_ARCHITECTURE_STATUS.md` — version string updated to the new version
- [ ] `Docs/programs/V6_ROADMAP.md` — active Stardust roadmap updated if the release changes conversation, room, agent, or activity scope
- [ ] `Docs/archive/V5_ROADMAP.md` — completed Lumos evidence remains immutable and linked
- [ ] `Docs/programs/` contains only routes with remaining work; completed plans are indexed under `Docs/archive/`
- [ ] `Docs/reference/BACKEND_PROTOCOL.md` and `Docs/reference/CAPABILITY_INVENTORY.md` — reviewed if protocol or capability surfaces changed
- [ ] `Docs/reference/CORE_INTERNAL_BOUNDARY_STANDARD.md` — review if core module ownership or dependency rules changed
- [ ] `Docs/PRERELEASE_CHECKLIST.md` — this file; review for any needed updates
- [ ] `elaina-rs/README.md` — review for accuracy (dependencies, structure, commands)
- [ ] `elaina-rs/crates/core/src/ops/release_gate.rs` — release-gate target and baseline strings updated if applicable

### 4. Version Strings to Update

Search for and update every occurrence of the old version string:
```
object-architecture-vX.Y.Z → object-architecture-v<NEXT>.<NEXT>.<NEXT>
```

Files that typically contain version strings:
- `Docs/OBJECT_ARCHITECTURE_STATUS.md`
- `Docs/programs/V6_ROADMAP.md`
- `Docs/archive/V5_ROADMAP.md`
- `crates/core/src/ops/release_gate.rs`
- `crates/core/src/runtime/readiness_gate.rs` (readiness gate `version` field)

### 5. Readiness Gate

- [ ] `settings_read { scope: "readiness_gate" }` reports the new version
- [ ] `readiness_gate.ready == true`
- [ ] Bootstrap test asserts readiness gate reports the new version

### 6. Release Gate

- [ ] current release-gate settings scope reports the new version
- [ ] `npm run check:release-gate` passes against the new version
- [ ] Release evidence can be written through the current release evidence action
- [ ] If preparing v3.4 or later, `npm run smoke:readiness` writes readiness smoke evidence or is explicitly deferred with rationale
- [ ] If preparing v3.8 or later, `npm run smoke:plugin-runtime` writes plugin runtime smoke evidence or is explicitly deferred with rationale
- [ ] If preparing v4.0, `settings_read { scope: "v4_release_gate" }` reports `ready == true` and `settings_write { action: "write_v4_release_evidence" }` writes final v4 evidence
- [x] V5.8: `npm run smoke:lumos-release` writes
  `lumos-v5.8-30day-release-evidence` with all invariants successful
- [x] V5.8: `npm run smoke:lumos-acceptance` proves governed ForceTick,
  ResetState confirmation, diary retry visibility, intent terminal history,
  and restart persistence in an isolated root
- [x] V5.8: debug and release Tauri builds complete, the exact release
  executable survives a 60-second process sample, and Startup SHA-256 matches
- [ ] Native UI click acceptance. Explicitly deferred for this delivery because
  the user prohibited Computer Use; no native interaction claim may be made

### 7. Responsibility Audit

- [ ] Files over 800 lines have a documented single-responsibility justification or a scoped split plan
- [ ] Large files are split only when they mix unrelated responsibilities, block local reasoning, make tests brittle, or force unrelated changes into the same module
- [ ] Files in the 500-800 range are reviewed for responsibility clarity when touched; size alone is not a release blocker

### 8. Git

- [ ] All changes committed with a descriptive message referencing the version
- [ ] `npm run build`, `cargo check --workspace`, and `cargo test --workspace` all pass on the commit
- [ ] Version tag created: `git tag object-architecture-vX.Y.Z`

## After Release

- [ ] Push to remote: `git push && git push --tags`
- [ ] Verify the release gate script in CI (if configured) passes against the tagged commit
