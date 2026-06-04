# Elaina (Rust Rewrite)

Elaina is a desktop AI companion — a Live2D mascot with voice interaction, memory, task scheduling, proactive behavior, and a dedicated browser/artifact space. This is the Rust/Tauri rewrite of the original Python codebase, currently at `object-architecture-v5.8.0`. The v5 line gives Elaina a **mind and life** through a Life Simulation Runtime: internal state ticks alongside the scheduler, persists in World, reacts to dialogue interaction, keeps a private internal monologue stream, adapts to local time, evolves relationship state, generates autonomous LifeIntent records, senses environmental presence, and provides interactive debug controls in the OS Console. See [Docs/V5_ROADMAP.md](Docs/V5_ROADMAP.md).

## Quick Start

```bash
# Prerequisites: Rust (1.80+), Node.js (20+), npm

# Backend
cd elaina-rs
cargo check --workspace
cargo test -p elaina-core

# Frontend
cd Web
npm install
npm run build

# Development (Tauri dev server)
cd ..
cargo tauri dev
```

## Project Structure

```
elaina-rs/
├── crates/
│   ├── core/                  # elaina-core: OS kernel
│   │   └── src/
│   │       ├── interface/     # Object protocol, command/event types, runtime
│   │       ├── engine/        # Dialogue engine, multimodal engine, expression resolver
│   │       ├── service/       # Dialogue, speech (TTS/ASR), vision, memory, agent, proactive_os
│   │       ├── loader/        # Character catalog, config, paths, persona, bootstrap
│   │       ├── renderer/      # Live2D state, layout, bubble/mascot/toolbar rendering
│   │       ├── database/      # SQLite repositories (memory, dialogue, lore)
│   │       ├── plugin/        # Plugin manifest, runtime discovery
│   │       ├── supervisor/    # External process lifecycle (Python TTS services)
│   │       ├── eventbus/      # Internal broadcast event bus
│   │       ├── vfs/           # Virtual filesystem mount
│   │       ├── ui/            # UI state models (settings, status, toolbar, bubble)
│   │       ├── mainlayer/     # Layer composition
│   │       └── shared/        # Shared types and IDs
│   └── tauri/                 # elaina-tauri: Tauri shell
│       └── src/
│           ├── commands/      # Tauri IPC commands (protocol, status, window)
│           └── window_manager.rs
├── Web/                       # React + TypeScript + PixiJS frontend
│   └── src/
│       ├── Service/           # Command bus, hooks (bootstrap, chat, audio, etc.)
│       ├── UI/                # Components (CompanionStage, SettingsPanel, etc.)
│       ├── Renderer/          # PixiJS Live2D renderer
│       └── scripts/           # Gate check scripts
├── Docs/                      # Architecture documentation
│   ├── OBJECT_ARCHITECTURE_STATUS.md
│   ├── V3_TRANSITION_FRAMEWORK.md
│   ├── V3_RELEASE_EVIDENCE.md
│   ├── ELAINA_BROWSER_DESIGN.md
│   ├── CODING_AGENT_ORCHESTRATION_PLAN.md
│   └── PRERELEASE_CHECKLIST.md
├── Cargo.toml                 # Workspace manifest
└── tauri.conf.json
```

## Architecture

Elaina uses an **object protocol** architecture: every feature surface (dialogue, TTS, vision, scheduler, plugins) is accessed through a unified `AppCommand` → `SecurityGuard` → `dispatch` → `CommandHandler` pipeline.

### Core Concepts

| Concept | Description |
|---------|-------------|
| `AppObject` | A registered runtime object with a unique ID (e.g. `runtime.elaina`, `service.tts`) |
| `Capability` | A protected operation surface (e.g. `capability.camera_capture`) |
| `AppCommand` | A typed command envelope with source, target, kind, and payload |
| `ObjectEvent` | A canonical lifecycle event with status, correlation, and causation IDs |
| `SecurityGuard` | Static ACL + persistent scope-based grants + audit log |
| `ObjectRegistry` | Central registry of all objects, capabilities, and providers |

### Request Flow

```
Frontend (commandBus.ts)
  → dispatch_app_command (Tauri IPC)
    → AppRuntime.dispatch()
      → SecurityGuard.authorize()
      → CommandHandler.handle_command()
        → ObjectEvent emitted on EventBus
          → Frontend event bus receives state updates
```

## Gate Commands

```bash
npm run build                    # Full frontend build (tsc + checks + vite; creates Web/dist for Tauri)
cargo check --workspace          # Compile check
cargo test -p elaina-core        # Core tests (303 passed, 6 ignored)
cargo test --workspace           # Full test suite
npm run check:protocol           # Frontend protocol boundary check
npm run check:window-shell       # Managed window protocol check
npm run check:release-gate       # Release consistency gate
```

## Responsibility Guidelines

See `Docs/OBJECT_ARCHITECTURE_STATUS.md#file-length-guidelines` for the formal policy. In brief:

- **Small files**: preferred when a responsibility naturally fits there.
- **Large files**: acceptable when they are cohesive and locally understandable.
- **Split required**: when a file mixes unrelated responsibilities, blocks local reasoning, makes tests brittle, or forces unrelated changes into the same module.

## Linux Compatibility

This project is progressively implementing cross-platform support. See [Docs/LINUX_COMPATIBILITY_PLAN.md](Docs/LINUX_COMPATIBILITY_PLAN.md) for the active `linux_compatibility` roadmap.

## License

Proprietary. All rights reserved.
