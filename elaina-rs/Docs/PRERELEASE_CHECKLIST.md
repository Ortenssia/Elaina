# Pre-Release Checklist

This file codifies what must be verified and updated before every version bump. Run through every item; do not skip.

## Before Bumping Version

### 1. Compilation & Tests

- [ ] `cargo check --workspace` passes with zero errors
- [ ] `cargo test -p elaina-core` passes (all non-ignored tests green)
- [ ] `cargo test --workspace` passes
- [ ] `cargo fmt --check` passes with zero diffs

### 2. Frontend

- [ ] `npm run build` passes (tsc + check:protocol + check:window-shell + check:release-gate + vite build)
- [ ] `npm run check:protocol` passes standalone
- [ ] `npm run check:window-shell` passes standalone
- [ ] `npm run check:release-gate` passes standalone

### 3. Documentation (must be synchronized)

- [ ] `Docs/OBJECT_ARCHITECTURE_STATUS.md` — version string updated to the new version
- [ ] `Docs/V3_RELEASE_EVIDENCE.md` — evidence section updated with new version achievements
- [ ] `Docs/V4_ROADMAP.md` — runway status updated if the release changes v3.4-v4.0 scope
- [ ] `Docs/CORE_INTERNAL_BOUNDARY_STANDARD.md` — review if core module ownership or dependency rules changed
- [ ] `Docs/PRERELEASE_CHECKLIST.md` — this file; review for any needed updates
- [ ] `elaina-rs/README.md` — review for accuracy (dependencies, structure, commands)
- [ ] `elaina-rs/crates/core/src/ops/release_gate.rs` — `v3_transition_framework()` target and baseline strings updated if applicable

### 4. Version Strings to Update

Search for and update every occurrence of the old version string:
```
object-architecture-vX.Y.Z → object-architecture-v<NEXT>.<NEXT>.<NEXT>
```

Files that typically contain version strings:
- `Docs/OBJECT_ARCHITECTURE_STATUS.md`
- `Docs/V3_RELEASE_EVIDENCE.md`
- `Docs/V3_TRANSITION_FRAMEWORK.md`
- `crates/core/src/ops/release_gate.rs`
- `crates/core/src/runtime/readiness_gate.rs` (readiness gate `version` field)

### 5. Readiness Gate

- [ ] `settings_read { scope: "readiness_gate" }` reports the new version
- [ ] `readiness_gate.ready == true`
- [ ] Bootstrap test asserts readiness gate reports the new version

### 6. Release Gate

- [ ] `settings_read { scope: "v3_release_gate" }` reports the new version
- [ ] `npm run check:release-gate` passes against the new version
- [ ] Release evidence can be written: `settings_write { action: "write_v3_release_evidence" }`
- [ ] If preparing v3.4 or later, `npm run smoke:readiness` writes readiness smoke evidence or is explicitly deferred with rationale
- [ ] If preparing v3.8 or later, `npm run smoke:plugin-runtime` writes plugin runtime smoke evidence or is explicitly deferred with rationale
- [ ] If preparing v4.0, `settings_read { scope: "v4_release_gate" }` reports `ready == true` and `settings_write { action: "write_v4_release_evidence" }` writes final v4 evidence

### 7. File-Length Audit

- [ ] No source file exceeds 800 lines (🔴 must-split threshold)
- [ ] Files in 500–800 range have documented single-responsibility justification

### 8. Git

- [ ] All changes committed with a descriptive message referencing the version
- [ ] `cargo check --workspace && cargo test --workspace && npm run build` all pass on the commit
- [ ] Version tag created: `git tag object-architecture-vX.Y.Z`

## After Release

- [ ] Push to remote: `git push && git push --tags`
- [ ] Verify the release gate script in CI (if configured) passes against the tagged commit
