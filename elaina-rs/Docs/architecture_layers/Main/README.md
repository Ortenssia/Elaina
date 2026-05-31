# Main Layer

The Main layer owns application bootstrapping, runtime lifecycle, object registration, command routing, and process-level state.

Current implementation:

- `Src/Core/loader/bootstrap.rs`
- `Src/Tauri/lib.rs`
- `Src/Core/mainlayer`

Planned migration:

- Introduce runtime orchestration under `Src/Core/mainlayer`.
- Move bootstrap orchestration behind `AppRuntime`.
- Make Tauri commands call runtime-level command routing instead of scattered state.
