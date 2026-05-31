# Root Layout

The project root is kept as a map of major runtime surfaces, not a dumping ground.

## Active Runtime

- `Src/`: layered Python runtime code.
- `Config/`: runtime configuration loaded by the app.
- `Models/`: local character models, memory database, Live2D assets, and model-adjacent files.
- `Models/Data/`: lightweight runtime data such as fonts and fast replies.
- `Startup/`: packaged executables produced by the build step.
- `Startup/WebUI/`: bundled launcher and external UI entry points.

## Development And Operations

- `Tool/`: operator tools, launchers, offline voice/character/image pipelines, and local skills.
- `Tool/debug/`: automated tests, manual probes, and generated debug artifacts.
- `Tool/build/`: PyInstaller specs, packaging assets, caches, and temporary build work.
- `Tool/docs/`: architecture and project rules.
- `Tool/archive/`: old code and reference files kept out of active paths.

## External Or Heavy Assets

- `.conda/`: local Conda environments. Do not move without rebuilding all launch paths.
- `Voice/`: voice engines, datasets, training output, and voice-processing assets.
- `Vision/`: visual engines and SeeThrough assets.

## Tool Metadata And Caches

- `.antigravitycli/`, `.claude/`, `.cursor/`, `.codegraph/`: local assistant/editor metadata.
- `Tool/build/cache/pytest/`: pytest cache configured by `pyproject.toml`.
- `.pytest_cache/`, `__pycache__/`: legacy/generated caches; safe to delete when not locked by Windows.

Keep new root folders rare. Prefer placing new files under `Src`, `Config`, `Models`,
`Startup`, `Tool`, `Voice`, `Vision`, or the relevant asset surface.
