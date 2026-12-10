# Elaina Rust Workspace

This workspace contains the Rust/Tauri v2 implementation of Elaina's desktop
companion and Multimodal Visual Novel RP Theater (`《妮可冒险谭》`) runtime.
The single product version is defined once in `Cargo.toml`
(`[workspace.package]`) and must match `Web/package.json` (enforced by the release gate).

Elaina runs with **zero runtime Python subprocesses**: dialogue, PostgreSQL memory,
Lumos life simulation, pure-Rust ONNX TTS, native Windows D3D11 companion rendering,
and the SillyTavern-compatible VN RP Theater (dual-pipeline Grimoire / isolated
`elaina-sandbox` runtime, `TavernBridge`, `SlashEngine`, branch-isolated memory/RAG,
and native Codex Updates Center) all cross the same versioned object protocol.

## Scope

The Rust workspace owns:

- the core object runtime, capability registry, Lumos life engine, and VN RP Theater engine (`crates/core`);
- the Tauri v2 desktop shell, windows, tray, global shortcuts, and isolated `elaina-sandbox` custom protocol + SSRF-hardened `/proxy` (`crates/tauri`);
- pure-Rust ONNX local voice synthesis (`crates/tts-native`);
- the Windows native D3D11 layered companion renderer (`crates/companion-stage`);
- the React 19 + TypeScript + Vite 7 UI and separately bundled sandbox host/bridge (`Web`);
- release gates, protocol checks, Playwright runtime checks, and architecture documentation (`Docs`).

Character art packs, optional ONNX voice weights, and user data remain project-level
resources outside this workspace (`Characters/`, `Voice/`, `Config/`, `Data/`).
PostgreSQL is required for companion relational memory. See the
[project installation & quickstart](../README.md#installation--quickstart--安装与快速开始)
for setup and [configuration ownership](../Config/README.md) for local settings.

## System Model

| Surface | Contract |
|---|---|
| Object protocol | Frontend and shell requests enter through `AppCommand`, authorization, dispatch, and canonical `ObjectEvent` reporting. See [Docs/reference/BACKEND_PROTOCOL.md](Docs/reference/BACKEND_PROTOCOL.md). |
| Runtime state | Long-lived state belongs to runtime objects, domain models, PostgreSQL repositories, or `Data/Theater/catalog.json`, not ad hoc UI state. |
| Breathing Companion & Lumos | Unified `StageBeat`/voice/visual core, native D3D11 stage (with Web Canvas fallback), and Lumos life simulation (`needs`, `emotions`, `energy`, `monologue`, `relationship`, `diary`). See [Docs/programs/BREATHING_COMPANION_REDESIGN_PLAN.md](Docs/programs/BREATHING_COMPANION_REDESIGN_PLAN.md) and [Docs/reference/LIFE_OS_TECHNICAL.md](Docs/reference/LIFE_OS_TECHNICAL.md). |
| Multimodal VN RP Theater | SillyTavern-compatible cards/presets/worldbooks/EJS/regexes, dual-pipeline rendering (`Grimoire` vs isolated `TavernCompat`), `TavernBridge` JSON-RPC, `SlashEngine`, branch-isolated memory/chronicles/RAG/sidecar ledger, and native Codex Updates Center. See [Docs/programs/THEATER_PRESET_WORLDBOOK_CODEX_PLAN.md](Docs/programs/THEATER_PRESET_WORLDBOOK_CODEX_PLAN.md) and [Docs/programs/THEATER_TAVERN_COMPAT_RUNTIME_PLAN.md](Docs/programs/THEATER_TAVERN_COMPAT_RUNTIME_PLAN.md). |
| Platform support | Desktop features report `supported`, `degraded`, `unsupported`, or `unknown` instead of assuming single-OS behavior (`check:linux-compat` enforces this policy). |
| Documentation | Current engineering authority lives in [Docs/README.md](Docs/README.md); historical plans live under `Docs/archive/`. |

## Workspace Layout

| Path | Responsibility |
|---|---|
| `crates/core/` | Object runtime, domain models, Lumos, PostgreSQL memory, multi-provider LLM clients, and Theater RP engine (`prompt_assembler`, `ejs_template`, `mvu_engine`, `lorebook`, `history_rag`, `asset_updater`, `slash_engine`, `theater_bridge`, `theater_updater`). |
| `crates/tauri/` | Tauri v2 shell, IPC commands, managed windows, tray, shortcuts, and `sandbox_protocol.rs` (`elaina-sandbox` custom protocol + SSRF proxy). |
| `crates/tts-native/` | Pure-Rust ONNX TTS inference backend (zero Python subprocesses). |
| `crates/companion-stage/` | Windows native D3D11 layered companion stage renderer. |
| `Web/` | React 19 / TypeScript UI (`UI/Theater/`, `UI/Grimoire/`, `Service/commandBus.ts`, `Service/theaterApi.ts`) + isolated `src/Sandbox/` bundle (`dist/sandbox/host.html`, `dist/sandbox/bridge.js`, lazy local vendors). |
| `Docs/` | Architecture standards, protocols, active execution programs, status, and archived history. |
| `scripts/` | Build/deploy helpers (`deploy-debug.ps1`), doc link checker (`check-doc-links.mjs`), Linux prereqs (`linux/install-prereqs-ubuntu.sh`), and offline ONNX/measurement tools. |

## Development Gates

Run commands from `elaina-rs/` unless noted otherwise. Install locked frontend
dependencies with `npm --prefix Web ci`. Full database-backed tests require
`ELAINA_DATABASE_URL` pointing to a disposable PostgreSQL database.

```bash
cargo check --workspace
cargo test -p elaina-core --lib "domain::stage::lorebook"
cargo test -p elaina-core --lib "service::performance"
cargo test -p elaina-core --lib "runtime::theater"
cargo test --workspace            # Requires disposable ELAINA_DATABASE_URL

npm --prefix Web run build        # Runs tsc + 14 static/contract gates + vite build
node Web/scripts/check-theater-stage.mjs
node Web/scripts/check-theater-compat-runtime.mjs
npm --prefix Web run check:docs
```

When changing architecture, protocol, readiness, Lumos, Theater contracts, Linux
compatibility, or release behavior, update the corresponding planning record and
maintained documentation in the same change.

## Build And Launch

### Windows (One-Command Debug Deploy)

From the repository root (`E:\Elaina`):

```powershell
pwsh -File elaina-rs/scripts/deploy-debug.ps1
# Add -NoRestart to sync Startup/elaina-tauri-debug.exe without restarting a running app
# Add -SkipWeb when only Rust crates changed
```

### Manual Dev / Release Build

From `elaina-rs/`:

```bash
npm --prefix Web run build
cargo run -p elaina-tauri

# Explicit release build only when preparing a release:
cargo build -p elaina-tauri --release
```

## Documentation Map

Start with [Docs/ENGINEERING_GUIDE.md](Docs/ENGINEERING_GUIDE.md). It holds the
mandatory pre-change protocol (no hard-coded paths, no single-OS lock-in,
plan before implementation, verify after edits, sync Startup on Windows).

| Document | Use |
|---|---|
| [Docs/STATUS.md](Docs/STATUS.md) | Version source, module state, active programs, paused work, and known risks. |
| [Docs/ENGINEERING_GUIDE.md](Docs/ENGINEERING_GUIDE.md) | Mandatory change protocol, daily engineering rules, and specialized-doc reading matrix. |
| [Docs/reference/CORE_INTERNAL_BOUNDARY_STANDARD.md](Docs/reference/CORE_INTERNAL_BOUNDARY_STANDARD.md) | Ownership and dependency rules for `crates/core`. |
| [Docs/reference/BACKEND_PROTOCOL.md](Docs/reference/BACKEND_PROTOCOL.md) | Backend command/settings protocol and payload shape. |
| [Docs/programs/BREATHING_COMPANION_REDESIGN_PLAN.md](Docs/programs/BREATHING_COMPANION_REDESIGN_PLAN.md) | Active main route: Breathing Companion & Multimodal VN Theater. |
| [Docs/programs/THEATER_PRESET_WORLDBOOK_CODEX_PLAN.md](Docs/programs/THEATER_PRESET_WORLDBOOK_CODEX_PLAN.md) | Theater SillyTavern core fidelity, memory/RAG, Codex, and Updates Center record. |
| [Docs/programs/THEATER_TAVERN_COMPAT_RUNTIME_PLAN.md](Docs/programs/THEATER_TAVERN_COMPAT_RUNTIME_PLAN.md) | Dual-pipeline renderer, `elaina-sandbox` protocol, `TavernBridge`, and `SlashEngine`. |
| [Docs/reference/LIFE_OS_TECHNICAL.md](Docs/reference/LIFE_OS_TECHNICAL.md) | Runtime behavior of Lumos life simulation. |
| [Docs/reference/LINUX_COMPATIBILITY_PLAN.md](Docs/reference/LINUX_COMPATIBILITY_PLAN.md) | Linux platform policy, WebKitGTK notes, and compatibility evidence. |
| [Docs/archive/README.md](Docs/archive/README.md) | Archived plans and release evidence. |

## License

GPL-3.0. See [../LICENSE](../LICENSE).
