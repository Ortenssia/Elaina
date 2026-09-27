# Active Workspace Default Members Plan

> Archived on 2026-09-24. This record preserves past implementation evidence;
> use [current engineering guidance](../README.md) for active work.
> The four native-renderer crates described below were subsequently removed;
> the maintained workspace now contains only Core and Tauri.

Status: complete

## Scope

Keep all six Rust crates in the workspace and in explicit full-workspace gates,
while making an unqualified Cargo command from the workspace root target only
the active product crates: `elaina-core` and `elaina-tauri`. The shelved native
renderer crates remain directly buildable and testable by package name or
`--workspace`; no source, dependency, feature, or reactivation path is removed.

Also make the Linux launcher's final Cargo fallback name the Tauri package
explicitly so it remains unambiguous when the default set contains more than
one package.

## Affected Surfaces

- Root `Cargo.toml`
- `start_elaina.sh`

No Rust source, lockfile dependency, renderer feature, frontend, runtime
configuration, packaged executable, or release artifact is in scope.

## Path And OS Compatibility Check

- Cargo member paths use existing workspace-relative forward-slash paths.
- The shell launcher retains POSIX syntax and invokes the existing Tauri binary
  target through an explicit package selector.
- Windows launch scripts and repository-root Startup artifacts are untouched.

## Boundary And Dependency Check

`default-members` changes only the package selection of root Cargo commands
that omit both `-p` and `--workspace`. Explicit CI/full-workspace gates continue
to cover all six members. Tauri's optional `native-renderer` feature remains
disabled by default and does not pull the GPU platform stack; the shelved
`renderer-app` remains the explicit owner that enables `elaina-renderer`'s
`platform` feature and therefore wgpu/winit.

## Implementation Steps

1. Add `default-members = ["crates/core", "crates/tauri"]` while preserving the
   complete existing `members` list.
2. Change the launch fallback to `cargo run -p elaina-tauri --bin elaina-tauri`.
3. Document and verify that bare metadata selects two active packages, while
   explicit `--workspace` and `-p elaina-renderer-app` still see/build the
   shelved renderer crates.

## Verification

- Parse `cargo metadata --no-deps --format-version 1` and assert six workspace
  members plus exactly the core and Tauri default members.
- Run `cargo check` from the workspace root to exercise the active default set.
- Run `cargo check --workspace` to prove the explicit complete gate remains
  intact. Both are debug/check profile only.
- Run `bash -n start_elaina.sh` where Bash is available.
- Run `git diff --check` and inspect the scoped diff.

## Real-Run Plan

No application launch is required. Cargo metadata plus both selection-mode
checks are the executable acceptance routes; the shell script receives syntax
validation only and must not start the app.

## Startup Sync Plan

No sync. This change must not run a release build or replace either
repository-root Startup executable.

## Rollback And Follow-Up Risks

- Roll back if explicit `--workspace` no longer includes all renderer crates or
  if the Tauri package is omitted from the default set.
- Native renderer reactivation now relies on the already-correct explicit
  commands: `cargo build -p elaina-renderer-app` and
  `cargo build -p elaina-tauri --features native-renderer`.
- This reduces accidental local builds only. Existing `--workspace` CI and
  prerelease gates intentionally retain their full compile cost; splitting
  active and shelved CI lanes would require a separate policy change.

## Result Record

Changed: Preserved all six workspace members and set only `crates/core` and
`crates/tauri` as default members. Made the POSIX launcher's final Cargo
fallback select both the `elaina-tauri` package and binary explicitly.

Verified:

- Parsed `cargo metadata --no-deps --format-version 1`: six workspace members
  remain, and the two default packages are exactly `elaina-core` and
  `elaina-tauri`.
- Root `cargo check` passed in the debug/check profile and selected the active
  core/Tauri set without the wgpu/winit renderer-app chain.
- `cargo check --workspace` passed and explicitly compiled
  `elaina-render-protocol`, `elaina-render-bundle`, `elaina-renderer`, and
  `elaina-renderer-app`, including wgpu/winit. The full gate therefore remains
  intact.
- Cargo metadata confirmed the explicit `elaina-tauri` package/bin pair used by
  the launcher exists.
- `git diff --check` passed with only existing LF-to-CRLF working-copy notices.
  Existing unrelated core, Tauri, and renderer warnings remain unchanged.

Real-run result: Cargo exercised both default and full workspace selection
modes successfully. The application was intentionally not launched.

Startup sync result: no sync; no release build or executable copy was run.

Problems encountered: The installed `bash` entry is an unavailable WSL bridge
that failed with `E_ACCESSDENIED`, and Git Bash is not installed, so `bash -n`
could not run on this host. The shell change is a single argument-only command
edit; it received static diff review and Cargo metadata verified the named
package/bin target.

Remaining risks/follow-up: Unversioned external CI that uses bare `cargo test`
will now cover the active two-package set rather than all six packages; full CI
must use the repository's documented `--workspace` gate. The change does not
shrink Cargo.lock, IDE indexing, explicit full-workspace builds, or existing
target artifacts. Native renderer reactivation must build its host explicitly.

Commit: `build: narrow default workspace to active crates`.
