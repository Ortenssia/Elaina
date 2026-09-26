# Elaina Rust Workspace

This workspace contains the Rust/Tauri implementation of Elaina's desktop
companion runtime. It is the current production line for the object-protocol
architecture, with the release gate at `object-architecture-v5.8.0`.

Elaina is modeled as a governed companion runtime rather than a collection of
feature scripts. Dialogue, memory, Lumos, task orchestration, desktop
integration, browser artifacts, settings, and coding-agent control all cross
the same command, capability, event, and readiness surfaces.

## Scope

The Rust workspace owns:

- the core object runtime and capability registry;
- the Tauri shell, windows, IPC commands, and platform adapters;
- the React operator surface for settings, OS Console, browser, and companion
  interaction;
- release gates, protocol checks, and architecture documentation.

Assets, local voice engines, character packs, and user data remain project-level
resources outside this workspace. PostgreSQL is required for relational memory.
See the [project quickstart](../README.md#quickstart--快速开始) for setup and
[configuration ownership](../Config/README.md) for local settings and engine files.

The active desktop renderer is PSD-based Web Canvas. The native renderer experiment
is retired. Companion window resizing, scene zoom, dialogue, ASR and speech playback
share the application's readiness and object-state boundaries.

## System Model

| Surface | Contract |
|---|---|
| Object protocol | Frontend and shell requests enter through `AppCommand`, authorization, dispatch, and canonical `ObjectEvent` reporting. |
| Runtime state | Long-lived state belongs to runtime objects, domain models, repositories, or World storage, not ad hoc UI state. |
| Capabilities | Sensitive operations are registered, described, authorized, audited, and exposed through stable capability names. |
| Lumos | The completed V5 life-simulation runtime: needs, emotion, rhythm, relationship, narrative, environment, and LifeIntent surfaces evolve together. See [Docs/archive/V5_ROADMAP.md](Docs/archive/V5_ROADMAP.md). |
| Stardust | The active V6 route for a discrete-event LLM game framework, Activity runtime, governed prompt assembly, and native packages. See [Docs/programs/V6_ROADMAP.md](Docs/programs/V6_ROADMAP.md). |
| Agent runtime | Shared agent loop, task planning, governed capability execution and agent memory; follow-on work lives in [Docs/programs/V7_AGENT_RUNTIME_PLAN.md](Docs/programs/V7_AGENT_RUNTIME_PLAN.md). |
| Platform support | Desktop features report `supported`, `degraded`, `unsupported`, or `unknown` instead of pretending every OS has equal semantics. The `linux_compatibility` gate records this policy. |
| Documentation | Current engineering authority lives in [Docs/README.md](Docs/README.md); historical plans live under `Docs/archive/`. |

## Workspace Layout

| Path | Responsibility |
|---|---|
| `crates/core/` | Object runtime, domain logic, services, repositories, plugin/capability surfaces, release gates. |
| `crates/tauri/` | Tauri shell, IPC boundary, managed windows, startup integration, platform-specific shell behavior. |
| `Web/` | React/TypeScript operator UI, command bus, settings surfaces, OS Console, browser/workspace panels. |
| `Docs/` | Architecture standards, protocols, active execution programs, release evidence, and archived decision history. |
| `start_elaina.*`, `build_release.*` | Local launch and packaging helpers for supported host platforms. |

## Development Gates

Run commands from `elaina-rs/` unless noted otherwise. Install the locked frontend
dependencies with `npm --prefix Web ci`. Repository tests need
`ELAINA_DATABASE_URL` configured for a disposable PostgreSQL database.
The project setup, resource requirements and Windows deployment entry point are
documented in the [root README](../README.md).

```bash
cargo check --workspace
cargo test -p elaina-core        # Use a disposable PostgreSQL database
cargo test --workspace
npm --prefix Web run check:protocol
npm --prefix Web run check:window-shell
npm --prefix Web run check:release-gate
npm --prefix Web run build
```

Test counts depend on the checkout and configured services. Consult the
[verification records](Docs/OBJECT_ARCHITECTURE_STATUS.md#verification-records)
for dated scope, results and limitations rather than treating old totals as a
current acceptance result.

The release gate intentionally checks both code and documentation markers. When
changing architecture, protocol, readiness, Lumos, Linux compatibility, or
release behavior, update the corresponding document in the same change.

## Build And Launch

Run from `elaina-rs/` after configuring resources and providers:

```bash
npm --prefix Web run build
cargo run -p elaina-tauri
```

For a routine Debug artifact, use `cargo build -p elaina-tauri`. Rebuild Web assets
whenever frontend source changes. After verifying a Windows build, synchronize
`target/debug/elaina-tauri.exe` to `../Startup/elaina-tauri-debug.exe` for the
repository launcher. Release builds are reserved for explicit release preparation.

## Documentation Map

Start with [Docs/ENGINEERING_GUIDE.md](Docs/ENGINEERING_GUIDE.md). It contains
the mandatory pre-change protocol: no hard-coded paths, no single-OS lock-in,
plan before implementation, commit each small completed update, update the plan
afterward, and rebuild plus run the real app for functional changes. Specialized
documents are read only when their contracts are touched.

| Document | Use |
|---|---|
| [Docs/OBJECT_ARCHITECTURE_STATUS.md](Docs/OBJECT_ARCHITECTURE_STATUS.md) | Current version, verified gates, completed transitions, and maturity status. |
| [Docs/ENGINEERING_GUIDE.md](Docs/ENGINEERING_GUIDE.md) | Mandatory change protocol, daily engineering rules, and specialized-doc reading matrix. |
| [Docs/reference/CORE_INTERNAL_BOUNDARY_STANDARD.md](Docs/reference/CORE_INTERNAL_BOUNDARY_STANDARD.md) | Ownership and dependency rules for `crates/core`. |
| [Docs/reference/BACKEND_PROTOCOL.md](Docs/reference/BACKEND_PROTOCOL.md) | Backend command/settings protocol and payload shape. |
| [Docs/archive/V5_ROADMAP.md](Docs/archive/V5_ROADMAP.md) | Completed Lumos/Life OS release record and acceptance evidence. |
| [Docs/programs/V6_ROADMAP.md](Docs/programs/V6_ROADMAP.md) | Active Stardust route for Activity runtime, game cartridges, prompt assembly, and native packages. |
| [Docs/reference/LIFE_OS_TECHNICAL.md](Docs/reference/LIFE_OS_TECHNICAL.md) | Runtime behavior of Lumos and Life OS surfaces. |
| [Docs/reference/LINUX_COMPATIBILITY_PLAN.md](Docs/reference/LINUX_COMPATIBILITY_PLAN.md) | Linux platform policy, WebKitGTK notes, and compatibility evidence. |
| [Docs/programs/DOCUMENTATION_GOVERNANCE_PLAN.md](Docs/programs/DOCUMENTATION_GOVERNANCE_PLAN.md) | Planning and results for documentation-system changes. |

## Responsibility Policy

See [Docs/ENGINEERING_GUIDE.md](Docs/ENGINEERING_GUIDE.md) and
[Docs/OBJECT_ARCHITECTURE_STATUS.md#file-organization-guidelines](Docs/OBJECT_ARCHITECTURE_STATUS.md#file-organization-guidelines)
for the formal rule. In brief:

- small files are preferred when a responsibility naturally fits there;
- large files are acceptable when cohesive and locally understandable;
- splitting is required when unrelated responsibilities force unrelated changes
  into the same module or make local reasoning brittle.

## License

GPL-3.0. See [../LICENSE](../LICENSE).
