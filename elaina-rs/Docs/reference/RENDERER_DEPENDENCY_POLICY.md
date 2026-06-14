# Renderer Dependency Policy

## Purpose

This document is the durable license, footprint, and ownership policy for every
runtime dependency introduced by the native realtime renderer program
([NATIVE_REALTIME_RENDERER_EXECUTION_PLAN.md](../programs/NATIVE_REALTIME_RENDERER_EXECUTION_PLAN.md))
and the renderer-related crates under `elaina-rs/crates/`:

- `render-protocol`
- `renderer` (the embeddable `RendererCore`)
- `renderer-app` (the thin process host)
- `render-bundle` (open schema, validator, compiler)

It is read alongside
[ENGINEERING_GUIDE.md](../ENGINEERING_GUIDE.md) whenever a renderer slice adds,
upgrades, or removes a dependency. The pre-edit requirement is unchanged:
classify the change, read the guide, and update the relevant planning record
before staging.

## Hard Constraints

These constraints are non-negotiable. A slice that violates any of them must
not ship.

1. **Open license only at runtime**
   - Every runtime dependency of the renderer crates must use an
     OSI-/OSI-equivalent-approved open-source license that permits
     redistribution under Elaina's distribution terms.
   - Accepted license families: MIT, Apache-2.0 (with the required
     `LICENSE-notice` and patent provisions), BSD-2/3-Clause, ISC, MPL-2.0
     (file-level copyleft only), Zlib, Unicode-DFS-2016, and any license
     already accepted by an existing workspace dependency.
   - Rejected at runtime: GPL/AGPL/LGPL (unless explicitly approved in writing
     as a dynamic/optional adapter with no static linking into the shipped
     binary), proprietary/EULA licenses, source-available licenses, evaluation
     licenses, and any license that requires a license server, per-user fee,
     call-home, or redistribution agreement.
2. **No proprietary character-expression runtime**
   - Live2D Cubism, Rive, Spine, and any equivalent proprietary runtime, editor,
     file format, license server, or redistribution agreement must not become a
     runtime, authoring, or distribution requirement. They may be studied as
     design references and may exist only as optional importers that convert
     into Elaina's open bundle and are not required at runtime.
3. **No general-purpose engine**
   - Unity, Unreal, Godot, or another general-purpose engine must not become the
     production character runtime. The shipped renderer must remain a focused,
     bounded runtime; architecture and algorithms may be studied, but the binary
     stays small.
4. **No core contamination**
   - `elaina-core` must not gain `wgpu`, `winit`, a platform-window crate, or a
     renderer-protocol transport dependency. Renderer GPU and platform code
     stays in `crates/renderer` and `crates/renderer-app`.
   - `crates/renderer` must not depend on Tauri, the renderer-protocol
     transport, child-process APIs, or a proprietary runtime. Host lifecycle and
     transport belong in `crates/renderer-app` or the embedding host.
5. **No hard-coded paths**
   - Renderer asset and provider paths must resolve through approved project
     roots, app-data directories, or user configuration. Protocol messages must
     not carry hard-coded workspace paths. (See
     [ENGINEERING_GUIDE.md](../ENGINEERING_GUIDE.md) Mandatory Change Protocol
     rule 1.)
6. **No single-OS lock-in**
   - Platform behavior sits behind an explicit `PlatformWindow` trait or `cfg`
     boundary with `supported`/`degraded`/`unsupported`/`unknown` status. (See
     rule 2 of the Mandatory Change Protocol and
     [LINUX_COMPATIBILITY_PLAN.md](./LINUX_COMPATIBILITY_PLAN.md).)

## Pre-Add Dependency Justification Template

Every slice that adds or upgrades a runtime dependency in a renderer crate
records the following in the planning record before staging the change. If any
field cannot be filled honestly, the dependency is not added.

```text
Crate:
Dependency name:
Version (pinned):
License (exact SPDX):
License file location (in vendor cache or upstream):
Runtime vs build-only:
Purpose (one paragraph: what capability this unlocks and why an existing
  dependency cannot provide it):
Footprint:
  - Crate size (download):
  - Compile time contribution (qualitative):
  - Binary size contribution:
  - Transitive dependency count (cargo tree -p <crate> --depth 2):
Maintenance:
  - Upstream activity (last release date):
  - Maintainer reputation:
  - Known security advisories (cargo audit):
Alternatives considered (named, with rejection reason):
Acceptance against hard constraints: [ ] license [ ] no-prop-runtime
  [ ] no-engine [ ] no-core-contamination [ ] portable paths [ ] cfg boundary
```

## Footprint And Maintenance Budget

The renderer must remain a focused low-occupancy runtime. Slices that propose a
new dependency must additionally satisfy the following before pinning.

- The dependency ships native binaries or source that builds on Windows 10/11
  (MSVC) and at least one Linux target without introducing a separately
  approved system dependency.
- The dependency does not spawn background work or a long-lived service in the
  default idle configuration.
- The dependency does not require network access at runtime for character
  rendering or speech playback (provider adapters may access networks because
  they are governed providers, not renderer-core dependencies).
- The dependency's binary-size and dependency-count contribution is recorded in
  the slice result record against the budgets captured in the Slice 0 baseline.
- A `cargo tree` snapshot for the renderer crates is recorded at each
  dependency-changing slice.

## Audit Command

Run before pinning any renderer dependency and before each renderer slice that
changes the dependency graph:

```sh
cargo tree -p elaina-renderer --depth 2
cargo tree -p elaina-renderer-app --depth 2
cargo tree -p elaina-render-bundle --depth 2
cargo tree -p elaina-render-protocol --depth 2
```

The protocol crate's dependency tree must remain free of GPU, window, Tauri, and
platform crates. The renderer core's tree must remain free of Tauri, renderer
protocol transport, and proprietary runtimes.

## Reversal

A dependency that fails its acceptance criteria is removed, not relaxed. A
proposed capability that requires a disallowed dependency is redesigned around
an open implementation or deferred, not accepted under an exception.
