# Changelog

Notable changes to Elaina. The product version is defined once in
`elaina-rs/Cargo.toml`; the rules are in the
[engineering guide](elaina-rs/Docs/ENGINEERING_GUIDE.md#versioning) and the
current state is on the [status page](elaina-rs/Docs/STATUS.md).

## 1.0.0 — 2026-12-12

First formal desktop release of Elaina as a Breathing Desktop Companion and
SillyTavern-compatible Multimodal VN RP Theater (`《妮可冒险谭》`) with zero
runtime Python dependencies, zero external database prerequisites, and a
bundled out-of-the-box original companion avatar.

### Added

- **Bundled Original Default Avatar (`casual` / 私服)**: Ships out of the box
  in Git and the Windows NSIS installer with 41 layered sprites, 8 lip-sync
  mouth variants, 4 paired eye expression presets (`jitome`, `starry`, `avert`,
  `closed_smug`), FK skeleton, and `soft_strip` cloth/hair physics.
- **Zero-Config Embedded SQLite & Path Decoupling**: Automatically initializes
  WAL-mode SQLite under `<data_root>/Data/elaina_memory.sqlite` when
  `ELAINA_DATABASE_URL` is unset (preserving full PostgreSQL 18 parity), with
  read-only `resource_root` seeding into `%APPDATA%\com.elaina.rust\` for
  installed Windows builds.
- **3-Step Grimoire Setup Wizard (`初次启程手记`)**: Configure LLM provider
  presets, test connectivity, and select Text-Only / Remote TTS / Native ONNX
  TTS directly into `Config/setting.yaml` without editing `.env`.
- **Single-Directory Pluggable ONNX Voice Packs**: Drop any self-contained
  Style-Bert-VITS2 ONNX voice pack into `Voice/Engines/ElainaNative/`
  (`bert/`, `model/`, `jpreprocess-dict/`, `ort-dml/`) for pure-Rust
  in-process DirectML/CUDA/CPU Japanese synthesis, alongside generic OpenAI
  `/audio/speech` remote TTS support.
- **Native Avatar Package Importer & Grimoire Atelier (`Workshop/`)**: Import
  `.elaina-avatar.zip` outfits in-app via Wardrobe settings, plus a standalone
  cross-platform Live2D splitting and expression studio under `Workshop/`.
- **Multimodal VN RP Theater (`《妮可冒险谭》`)**: Dual-pipeline renderer
  (`Grimoire` + sandbox-isolated `TavernCompat` via `elaina-sandbox`), full
  SillyTavern card/preset/worldbook/CBS/EJS/regex/slash support, branch-isolated
  memory ledger & chronicles, and Native Codex Updates Center.
- **Windows Native D3D11 Companion Stage (`elaina-companion-stage`)**:
  Pixel-accurate 7-zone interaction physics, adaptive quiet-idle 30 FPS pacing,
  lip-sync envelope playback, and automatic Web Canvas fallback.

### Changed

- **Zero Runtime Python Subprocesses**: Removed legacy local Python TTS servers,
  runtime PSD conversion, and local Python embedding workers; default
  configuration now starts cleanly in Text-Only mode until a remote TTS API or
  local ONNX voice pack is configured.
- **Unified Avatar Contract**: Consolidated character outfits under
  `Characters/Elaina/Avatars/` with a clean version-free `manifest.json` schema
  and promoted `casual` (`order: 0`) to the default bundled skin.
- **Sunlit Cotton-Rag Grimoire UI**: Redesigned Splash (`魔法扉页`), Settings
  (`星相仪`), Setup Wizard, and Theater Codex surfaces.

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
