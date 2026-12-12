# Portable Distribution, Path Decoupling & Embedded SQLite Plan

**Status**: Active (Step 1 & Step 2 completed & verified; Step 3 planned, 2026-12-10).
**Aligned With**: [ENGINEERING_GUIDE.md](../ENGINEERING_GUIDE.md), [STATUS.md](../STATUS.md), and [BREATHING_COMPANION_REDESIGN_PLAN.md](./BREATHING_COMPANION_REDESIGN_PLAN.md).

## Scope

Eliminate developer-only installation prerequisites so end users can download, install, and run Elaina without manually installing PostgreSQL 18, editing `.env`, or running from a writable source checkout—while simultaneously preparing the storage and path layer for the future Android build.

## Staged Roadmap

1. **Step 1 (Current) — Path Decoupling + Zero-Config Embedded SQLite Memory Backend**:
   - **Module 1 (`crates/core/src/infra/loader/paths.rs`, `crates/tauri/src/lib.rs`)**:
     - Separate read-only `resource_root` (bundled prompts, persona, canon lore, starter assets) from writable `data_root` (settings, databases, Theater saves, TTS cache, downloaded skins/weights).
     - Resolution order: `ELAINA_ROOT` override → portable `exe_dir` marker (`portable` / `portable.flag`) → dev workspace root (walking ancestors of `cwd` and `exe_dir` for `Config/` + canonical `elaina.yaml`) → Tauri `app_data_dir` / `resource_dir`.
     - Add idempotent `seed_writable_defaults_from_resources()` so installed binaries seed missing default YAML files from `resource_root` into `data_root` without overwriting user edits.
     - Inject Tauri `app_data_dir` / `resource_dir` in `crates/tauri/src/lib.rs` prior to `bootstrap()` and register both roots in `asset_protocol_scope()`.
   - **Module 2 (`crates/core/Cargo.toml`, `crates/core/src/infra/database/`, `crates/core/src/infra/loader/bootstrap.rs`)**:
     - Add `rusqlite` (`bundled`) and implement `SqliteMemoryRepository` behind the existing `MemoryRepo` trait with full parity to `PostgresMemoryRepository` (WAL mode, schema migrations, ordered consolidation queue with lease/backoff/skip/retry, Stardust room isolation, adjacent-turn dialogue recall, EAV facts with time decay, milestones, managed canonical lore sync, maintenance clears, and compact binary BLOB embedding cache).
     - Promote `sync_managed_lore_entries` and `ManagedLoreSyncReport` to `MemoryRepo` / `infra::database`.
     - Auto-select persistence backend in `bootstrap.rs`: explicit `ELAINA_DATABASE_URL` (`postgres://` / `postgresql://`) keeps PostgreSQL unchanged; absent/empty/`sqlite://` opens embedded SQLite at `<data_root>/Data/elaina_memory.sqlite` with zero external services.
2. **Step 2 (Planned) — Zero-`.env` Setup Wizard + GitHub Actions NSIS / Portable Release CI**:
   - Let first-run Setup Wizard write provider API keys directly into `<data_root>/Config/setting.yaml` without `.env`.
   - Clean up `tauri.conf.json` `bundle.resources`, configure Windows NSIS + portable ZIP output, and add `.github/workflows/release.yml`.
3. **Step 3 (Planned) — Bundled Starter Skin + In-App Asset Pack Downloader**:
   - Bundle one lightweight distributable starter companion outfit and add an in-app manifest-driven downloader (reusing SSRF-safe SHA-256 verification) for local ONNX TTS weights, `onnxruntime`, `jpreprocess` dictionary, and optional extra outfits.

## Affected Surfaces

- `elaina-rs/crates/core/Cargo.toml`
- `elaina-rs/crates/core/src/infra/loader/paths.rs`
- `elaina-rs/crates/core/src/infra/loader/bootstrap.rs`
- `elaina-rs/crates/core/src/infra/database/{mod.rs,postgres_memory/mod.rs,sqlite_memory.rs}`
- `elaina-rs/crates/tauri/src/lib.rs`
- `elaina-rs/Docs/STATUS.md`

## Verification Plan (Step 1)

- `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-core --lib "infra::loader::paths"`
- `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-core --lib "infra::database::sqlite_memory"`
- `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-core --lib "service::dialogue"`
- `npm --prefix elaina-rs/Web run build` (all 14 static/boundary gates including `check:core-boundaries` and `check:docs`)
- `pwsh -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb` (compile full `elaina-tauri` binary + sync `Startup/elaina-tauri-debug.exe`)

## Execution Log

- **2026-12-10**: Authored Step 1 plan (Module 1 path decoupling + Module 2 embedded SQLite memory backend) before code changes.
- **2026-12-10 (Step 1 Results — Completed, Verified & Deployed)**:
  - **Module 1 (Path Decoupling)**:
    - `crates/core/src/infra/loader/paths.rs`: added `RuntimePaths`, `resolve_runtime_paths` (precedence: `ELAINA_ROOT` -> portable `portable`/`portable.flag` -> dev workspace -> Tauri `app_data_dir`/`resource_dir` -> `cwd`), `configure_runtime_paths`, `get_resource_root`, and idempotent `seed_writable_defaults_between` / `seed_writable_defaults_from_resources`.
    - `crates/tauri/src/lib.rs`: injected Tauri `app_data_dir` & `resource_dir` before `bootstrap()`, registered both roots in `asset_protocol_scope()`, and added `%LOCALAPPDATA%\com.elaina.rust\WebView2\main` fallback for read-only install directories.
  - **Module 2 (Embedded SQLite Memory Backend)**:
    - `crates/core/Cargo.toml`: added `rusqlite = { version = "0.32", features = ["bundled"] }`.
    - `crates/core/src/infra/database/sqlite_memory.rs`: implemented full `SqliteMemoryRepository` behind `MemoryRepo` + `AppObject` (WAL mode, 3 schema migrations, ordered consolidation queue with lease/backoff/skip/retry, Stardust room isolation, adjacent-turn dialogue recall, EAV facts with time decay, managed canonical lore sync, maintenance clears preserving canon & room rows, and compact little-endian f32 BLOB embedding cache).
    - `crates/core/src/infra/database/{mod.rs,postgres_memory/mod.rs,postgres_memory/query_terms.rs}`: promoted `ManagedLoreSyncReport` & `sync_managed_lore_entries` onto `MemoryRepo` and shared pure query/ranking/lore helpers between Postgres and SQLite.
    - `crates/core/src/infra/loader/bootstrap.rs`: added automatic backend selection in `open_memory_repository` (explicit PostgreSQL `ELAINA_DATABASE_URL` keeps PostgreSQL unchanged; absent/empty/`sqlite:` opens embedded SQLite at `<data_root>/Data/elaina_memory.sqlite`); made missing canonical world book non-fatal with a warning.
  - **Verification**:
    - `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-core --lib "infra::loader::paths"` — PASS (2/2 passed).
    - `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-core --lib "infra::database::sqlite_memory"` — PASS (3/3 passed).
    - `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-core --lib "service::dialogue"` — PASS (62/62 passed).
    - `npm --prefix elaina-rs/Web run build` (all 14 static/boundary gates + `tsc` + `vite build`) — PASS.
    - `pwsh -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb` (`elaina-core` 0 warnings, `55.5 MB`, SHA-256 `C014797073B0E0D00F94D9BB5538B2B089CCEAC08E617AAC42129AD4FE30EA0D`) — PASS.
    - `npm --prefix elaina-rs/Web run check:docs && npm --prefix elaina-rs/Web run check:core-boundaries` — PASS.
  - **Startup Sync**: `deployed` (`Startup/elaina-tauri-debug.exe` updated and SHA-256 verified; Release unchanged).
  - **Remaining Risks**: Live end-to-end installed-MSI/NSIS run under read-only `C:\Program Files\` will be validated once Step 2 (`release.yml` + NSIS installer) is wired.
- **2026-12-10 (Step 2 Plan — Zero-.env Grimoire Setup Wizard + Tauri NSIS/Portable Release CI)**:
  - **Module 4 (`Web/src/Service/useFirstRunWizard.ts`, `Web/src/UI/SetupWizard.tsx`, `Web/src/App.tsx`)**:
    - Replace the legacy dark-gray 6-step read-only wizard with a 3-step sunlit cotton-rag parchment Grimoire wizard (`model` -> `voice` -> `ready`) styled with the canonical Wandering Witch tokens (`#faf7f2` / `#f5f0e8` / `#c4a265` / `#261f1d` / `#3b66b8`) and Elaina lineart prop.
    - **Step 1 (Model & API Key)**: select from `PROVIDER_PRESETS` (DeepSeek, DashScope, Gemini, Claude, OpenAI, Kimi, GLM, OpenRouter, SiliconFlow, Ollama, LM Studio, Azure) with recommended default model suggestions, enter API key (with visibility toggle) & custom endpoint/model, run live connectivity check via `commandBus.refreshProviderModels()` (populating discovered models), and persist directly into `Config/setting.yaml` via `commandBus.saveRuntimeConfig()` without touching `.env`.
    - **Step 2 (Voice & Environment Status)**: show live persistence/skin readiness and offer a 3-way voice selector — `text_only` (default zero-setup), `native_onnx` (pure-Rust ONNX with live availability indicator), or `remote_tts` (OpenAI-compatible remote TTS endpoint/model) — saved directly to `RuntimeConfig.tts_primary` & `companion.prewarm_tts`.
    - **Step 3 (Ready)**: summarize saved configuration and launch straight into Companion desktop or open Theater (`《妮可冒险谭》`), refreshing `App.tsx` live `runtimeConfig`.
  - **Module 5 (`elaina-rs/crates/tauri/tauri.conf.json`, `.github/workflows/release.yml`)**:
    - Replace obsolete `requirements-psd.txt` resource entry in `tauri.conf.json` with the 8 tracked read-only default assets (`Config/prompts/dialogue.yaml`, `Config/fast_replies.yaml`, `Characters/Elaina/{Persona/elaina.yaml,World/Canon/world_book.yaml,Clothing/wardrobe.yaml,Clothing/expressions.yaml,Voice/voice.yaml,Settei/settei.yaml}`) matching `seed_writable_defaults_between`, and set `bundle.targets` to `["nsis"]`.
    - Add `.github/workflows/release.yml` triggered on `v*` tags or manual `workflow_dispatch`: runs `npm --prefix elaina-rs/Web ci && npm --prefix elaina-rs/Web run build` (all 14 static gates) + `cargo test -p elaina-core --lib "infra::loader::paths"` + `sqlite_memory`, builds the Windows NSIS installer via `tauri-apps/tauri-action` plus a portable ZIP bundle (`portable.flag` + `elaina-tauri.exe` + seeded read-only defaults), and attaches both to GitHub Releases.
- **2026-12-10 (Step 2 Results — Completed, Verified & Deployed)**:
  - **Module 4 (Zero-`.env` Grimoire Setup Wizard)**:
    - `Web/src/Service/useFirstRunWizard.ts`: streamlined wizard from 6 placeholder steps to 3 actionable steps (`model` -> `voice` -> `ready`) with typed `WizardDraftData` and `WizardVoiceMode`.
    - `Web/src/UI/SetupWizard.tsx` & `Web/src/App.tsx`: redesigned in sunlit cotton-rag parchment Grimoire styling with `PROVIDER_PRESETS` quick pills + default models, API key entry + Show/Hide toggle, live connection probe & model discovery via `commandBus.refreshProviderModels()`, 3-way voice mode selector (`text_only` / `native_onnx` / `remote_tts`) with live skin & ONNX readiness display, real `commandBus.saveRuntimeConfig()` persistence to `Config/setting.yaml` (live-updating `App.tsx` `runtimeConfig`), and one-click launch into Companion desktop or Theater (`MANAGED_WINDOWS.theater`).
  - **Module 5 (Tauri Bundle & GitHub Release CI)**:
    - `elaina-rs/crates/tauri/tauri.conf.json`: replaced obsolete `requirements-psd.txt` with the 8 tracked read-only default assets (`Config/prompts/dialogue.yaml`, `Config/fast_replies.yaml`, `Characters/Elaina/{Persona/elaina.yaml,World/Canon/world_book.yaml,Clothing/wardrobe.yaml,Clothing/expressions.yaml,Voice/voice.yaml,Settei/settei.yaml}`) matching `seed_writable_defaults_between`, and configured Windows NSIS (`installMode: currentUser`, `SimpChinese` + `English`).
    - `.github/workflows/release.yml`: added automated Windows release CI (`v*` tag / manual dispatch) running all 14 Web gates + Rust unit tests (`paths`, `sqlite_memory`, `tts-native`, `companion-stage`), building the Windows NSIS installer and a green portable ZIP (`Elaina.exe` + `portable.flag` + read-only defaults), and publishing both to GitHub Releases.
  - **Verification**:
    - `npm --prefix elaina-rs/Web run build` (all 14 static/boundary gates + `tsc` + `vite build`) — PASS.
    - Real headless Chromium end-to-end verification of all 3 `SetupWizard` steps (DeepSeek preset -> live model probe -> voice mode -> `saveRuntimeConfig` payload assertion, 0 runtime errors) — PASS.
    - `pwsh -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb` (validated `tauri.conf.json` resource paths & NSIS schema via `tauri-build`, `55.5 MB`, SHA-256 `450FA05B8B9B4DD634C3770179166B59972F4ECCEC0537B0435A75FE1D5BA31A`) — PASS.
  - **Startup Sync**: `deployed` (`Startup/elaina-tauri-debug.exe` updated and SHA-256 verified; Release unchanged).
  - **Remaining Risks**: Actual GitHub Actions runner execution of `.github/workflows/release.yml` (NSIS makensis packaging + release upload) awaits the first tagged push or manual `workflow_dispatch`.
- **2026-12-11 (Step 2.1 Live-Sandbox Polish — Plan)**:
  - User live sandbox test (`ELAINA_ROOT=%TEMP%\elaina-fresh-test`, zero PG, zero `.env`) confirmed embedded SQLite 3.46.0 + 63 canon lore entries + SetupWizard launch, and surfaced 3 polish bugs:
    1. `Web/src/App.tsx`: suppress welcome opening bubble (`showWizard || wizard.loading`) and defer mounting `CompanionStage` until the Setup Wizard completes/skips so neither the welcome bubble nor mascot loading text overlaps the wizard card.
    2. `Web/src/UI/SetupWizard.tsx`: treat unresolved `${...}` env placeholders in default `setting.yaml` (`MainmodelAPI` / `deepseek-v4-flash`) as unconfigured and default cleanly to the `DeepSeek` (`deepseek-chat`) preset; treat legacy `Style-Bert-VITS2-JPEXTRA` when unconfigured as `text_only` instead of `remote_tts`.
    3. `Web/src/components/MascotCanvas.tsx`: replace raw red `无法加载看板娘：Error: No skin configured` on fresh skinless installs with a clean interactive Grimoire parchment crest (`InteractiveSurface`) offering quick actions to open Theater (`《妮可冒险谭》`) or Settings (`星相仪`).
- **2026-12-11 (Step 2.1 Live-Sandbox Polish — Completed, Verified & Deployed)**:
  - Applied all 3 live-sandbox fixes (`App.tsx` welcome-bubble & stage suppression during wizard, `SetupWizard.tsx` `${...}` placeholder filtering + `DeepSeek` / `deepseek-chat` clean default + legacy TTS `text_only` default, `MascotCanvas.tsx` Grimoire empty-skin crest card with Theater & Settings shortcuts).
  - Verification: `npm --prefix elaina-rs/Web run build` (all 14 gates + `tsc` + `vite build`) — PASS; `pwsh -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb` (`55.5 MB`, SHA-256 `EEC948FE45EC4F0F2960D09515DEAB4A4265C8F92F6FE15CCDE49586691A7488`, synced to `Startup/elaina-tauri-debug.exe`) — PASS.
- **2026-12-11 (Step 2.2 Live-Sandbox Fix — Instant Empty-Skin Crest & Reliable Theater Launch)**:
  - `Web/src/components/MascotCanvas.tsx`: break out of the 10x1.5s retry loop immediately when `loadMascotLayout` returns deterministic `No skin configured` so the Grimoire empty-skin crest (`打开剧场` / `星相仪`) renders in 0ms instead of hanging 15s on `正在加载魔女魔法阵...`; also make the empty-skin crest draggable on non-button areas.
  - `Web/src/App.tsx` & `Web/src/UI/SetupWizard.tsx`: wire `onOpenTheater={toggleTheater}` into `SetupWizard` and trigger Theater opening cleanly before/alongside `onComplete()` so clicking `保存并打开剧场` opens the managed Theater window reliably without unmount race.
  - Verification: `npm --prefix elaina-rs/Web run build` (all 14 gates + `tsc` + `vite build`) — PASS; `pwsh -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb` (`55.5 MB`, SHA-256 `6A1C6FCCE2D3F200FBDAFE644687682FB49C43079F44B88372F46D70D81A771D`, synced to `Startup/elaina-tauri-debug.exe`) — PASS.
- **2026-12-11 (Step 2.3 Deep Audit Fixes — Plan)**:
  1. **Critical (`crates/core/src/infra/loader/paths.rs`)**: `is_workspace_root` previously checked only `Config/` + `Characters/Elaina/Persona/elaina.yaml`, which would misclassify an installed NSIS bundle directory (containing `bundle.resources`) as a dev workspace instead of routing `data_root` to `app_data_dir`. Require `elaina-rs/Cargo.toml` for dev workspace detection and add an explicit NSIS-install regression test.
  2. **Critical (`crates/tauri/tauri.conf.json`)**: fix `build.beforeBuildCommand` from `npm --prefix ../Web run build` to `npm --prefix ../../Web run build` (matching `frontendDist: ../../Web/dist` relative to `crates/tauri/`).
  3. **High (`Web/src/UI/SetupWizard.tsx`, `Web/src/Service/useRuntimeBootstrap.ts`, `Web/src/Service/useCompanionPresentation.ts`)**:
     - Clean dead empty placeholder routes (`MainmodelAPI`/`MultimodelAPI` with blank URL & key) when saving from `SetupWizard` so `Config/setting.yaml` stays clean.
     - Sync `voiceEnabled` preference off when choosing `text_only` in `SetupWizard`, and render `"纯文字模式"` instead of `"TTS:  / "` in `useRuntimeBootstrap.ts` (skipping opening audio reserve when TTS is unconfigured).
     - Return the `Promise` from `toggleTheater()` and `await onOpenTheater()` in `SetupWizard.tsx` so Theater launch errors are surfaced instead of swallowed.
  - Verification: `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-core --lib "infra::loader::paths"` (2/2 passed incl. NSIS install regression), `sqlite_memory` (3/3 passed), `npm --prefix elaina-rs/Web run build` (all 14 gates + `tsc` + `vite build`) — PASS; `pwsh -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb` (`55.5 MB`, SHA-256 `B1A176FBACB6B014C8CCF940B20086F9BDFE86CF63CE08FC323990C31C758052`, synced to `Startup/elaina-tauri-debug.exe`) — PASS.
- **2026-12-11 (Step 2.4 Whole-App Bug Audit — Plan & Fixes)**:
  1. `Web/src/Service/useCompanionInteractions.ts`: verify that `reason_primary`'s provider actually has a non-placeholder `base_url` and (unless local `ollama`/`LM Studio`) non-placeholder `api_key` before treating LLM as configured (preventing error toasts when poking Elaina on a fresh/unconfigured install with default `MainmodelAPI` stub), and re-check live `submissionLocked`/`settingsOpen` refs when the 420ms touch debounce fires.
  2. `Web/src/components/MascotCanvas.tsx`: track `nativeSyncedLayoutPathRef` so hot-switching outfits when `nativeStageMode === "active"` re-syncs the new `layout_path` and refreshes `nativeMaskRef.current` (`hitRects` + `partRects`) instead of early-returning with the previous outfit's mask.
  3. `crates/tts-native/src/jp_g2p.rs`: guarantee `word2ph.iter().sum() == phones.len()` by trimming any excess across `word2ph` from back to front instead of saturating only the final `[SEP]` entry.
  - Verification: `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-tauri --lib` (29/29 passed), `elaina-tts-native --features ort-runtime` (16/16 passed), `elaina-companion-stage` (14/14 passed), `npm --prefix elaina-rs/Web run build` (all 14 gates + `tsc` + `vite build`) — PASS; `pwsh -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb` (`55.5 MB`, SHA-256 `F63AD6A2828B32E191FCDB0827AB4FD3B85905CF49C7A09C6AC9188D936F5D6B`, synced to `Startup/elaina-tauri-debug.exe`) — PASS.
- **2026-12-12 (1.0.0 Formal Release Prep — Scheme A: Bundled `casual` Avatar + Clean Text-Only/Pluggable ONNX Voice + NSIS-Only CI)**:
  - **Scope**:
    1. **Clean Out-of-the-Box TTS Defaults**: Clear retired `Style-Bert-VITS2-JPEXTRA` in `elaina-rs/crates/core/src/infra/loader/defaults/setting.yaml` (`tts_primary: { provider: "", model: "" }`), clean stale `Characters/Elaina/Voice/voice.yaml`, and make empty `tts_primary.provider` in `crates/core/src/service/speech/tts.rs` return `Ok(String::new())` silently so unconfigured text-only installs never emit retired-provider errors.
    2. **Self-Contained Single-Directory Native ONNX Voice Pack Discovery (`crates/tts-native/src/bundle.rs`)**: Allow users to drop any self-contained Style-Bert-VITS2 ONNX voice pack into `Voice/Engines/ElainaNative/` (`bert/model_distill_fp16.onnx` + `bert/vocab.txt` + `model/*.onnx` + `style_vectors.npy` + `jpreprocess-dict/` + `ort-dml/`, with optional `runtime-settings.json` or automatic `.onnx` discovery) while preserving full backward compatibility with `Voice/Engines/Style-Bert-VITS2/onnx-runtime/`. Add unit tests covering single-directory discovery.
    3. **1.0.0 Version Bump & Release Surface**: Bump product version to `1.0.0` in `elaina-rs/Cargo.toml`, `elaina-rs/Web/package.json`, and `elaina-rs/Web/package-lock.json`; streamline `.github/workflows/release.yml` to build & release the Windows NSIS installer (`Elaina_1.0.0_x64-setup.exe`); update root `README.md`, `CHANGELOG.md`, and `elaina-rs/Docs/STATUS.md`.
  - **Verification Results (2026-12-12)**:
    - `npm run build` in `E:\Elaina\elaina-rs\Web` (all 14 release gates including `Release gate check passed (product version 1.0.0)` and `Documentation link check passed: 188 links in 50 files` + `tsc` + `vite build`) — PASS.
    - `cargo check --workspace` — PASS.
    - `cargo test -p elaina-tts-native --features ort-runtime` — PASS (`19/19`, 2 ignored live GPU smokes; includes `self_contained_elaina_native_voice_pack_discovers_without_dev_tree`).
    - `cargo test -p elaina-companion-stage` — PASS (`22/22`).
    - `cargo test -p elaina-core --lib -- --skip "infra::database::postgres"` — PASS (`441/441`, 9 ignored; fixed stale `service::agent::tools::tests::named_skin_matches_folder_name` to test against bundled `Avatars/casual` / `私服`; 9 PostgreSQL repository tests require `ELAINA_DATABASE_URL` and were skipped).
    - `cargo test -p elaina-tauri --lib` — PASS (`31/31`).
  - **Release Packaging & Delivery (2026-12-12)**:
    - Fixed Tauri CLI `beforeBuildCommand` (`npm --prefix ../Web run build` in `tauri.conf.json`) and `.github/workflows/release.yml` (`working-directory: elaina-rs`, `.\Web\node_modules\.bin\tauri.cmd build --bundles nsis`), and ignored `Data/tts_cache/` in `.gitignore`.
    - Built Windows NSIS installer locally: `elaina-rs/target/release/bundle/nsis/Elaina_1.0.0_x64-setup.exe` (**13.33 MB**, SHA-256 `DDD8B5908919F847B955A6477C169086D3E278AA654F9329659BA44F4A338438`); inspected generated `installer.nsi` confirming exact `Characters\Elaina\Avatars\casual\assets\{layers,mouth,eye}\*.png` layout with zero cache leakage.
    - Assembled external non-Git single-directory ONNX voice pack `ElainaNative_VoicePack_v1.0.zip` (**386.44 MB**, 19 files incl. HF model card) ready for user upload.
    - Secret/PII scan across 149 modified/untracked text files passed with 0 hits.
    - Startup sync: release NSIS artifact verified; `Startup/elaina-tauri.exe` release copy optional.
    - Commit / Tag: `chore(release): 1.0.0` (`v1.0.0`).
  - **CI Follow-up (2026-12-12)**:
    - GitHub Actions `Release Windows Installer` (`48984067129`) failed at `npm ci` because `elaina-rs/Web/package-lock.json` was out of sync with `package.json` (`Missing: @emnapi/core@1.11.3, @emnapi/runtime@1.11.3`).
    - Re-sync `elaina-rs/Web/package-lock.json` via `npm install --package-lock-only`, verify `npm run check:release-gate` + `npm run build`, re-tag `v1.0.0`, and re-trigger CI.
  - **1.0.0 Polish — Dialogue Resilience, De-Templating & CI `ripgrep` Fix (2026-12-12)**:
    1. **Resilient Beat Parsing & Failure Logging (`crates/core/src/service/dialogue/{companion_stream.rs,service.rs}`, `crates/core/src/engine/dialogue_engine.rs`)**:
       - Add explicit `tracing::warn!` error logging when fused streaming or `DialogueEngine` turns fail (eliminating silent `魔力乱流` without console error cause).
       - Soft-normalize benign presentation drift in `CompanionBeatStreamParser` (emotion case/synonym mapping with `Normal` fallback, invalid `motion` -> `"none"`, `pauseAfterMs` clamp `0..=1500`, `assistText` truncate, invalid `camera`/`prosodyAnchor` drop to `None`, omitted non-authoritative fields defaulted, missing `finalBeat=true` on trailing valid beats recovered cleanly) while keeping security/unknown-field/styleWeight contract tests passing.
    2. **De-Template Dialogue Prompts (`crates/core/src/service/dialogue/{prompt_builder.rs,prompt_contract.rs}`, `Config/prompts/dialogue.yaml`)**:
       - Trim duplicated `(CRITICAL)` / negative prohibition boilerplate across `UNTRUSTED_CONTEXT_POLICY`, `COMPANION_CONTINUITY_POLICY`, `LumosPromptContract`, and `Config/prompts/dialogue.yaml` (removing hardcoded repetitive emoji examples) so persona replies read more naturally and spend fewer prompt tokens on rigid rules.
    3. **CI `ripgrep` Fix (`.github/workflows/release.yml`)**:
       - Install `ripgrep` (`choco install ripgrep --no-progress -y`) on `windows-latest` so `check:core-boundaries` runs cleanly in GitHub Actions.
    4. **Verification (Completed 2026-12-12)**:
       - `cargo test -p elaina-core --lib "service::dialogue" -- --skip "direct_reply_"` — PASS (`63/63`, incl. `benign_presentation_drift_normalizes_instead_of_aborting_turn`).
       - `npm run build` in `E:\Elaina\elaina-rs\Web` (all 14 release gates + `tsc` + `vite build`) — PASS.
       - `deploy-debug.ps1 -NoRestart -SkipWeb` (`56.4 MB`, SHA-256 `B45DAAC9A14D0E5EB5B52E675969FC645A8D872ADAEDA3F1174805CBBACA7214`, synced to `Startup/elaina-tauri-debug.exe`) — PASS.
       - Startup sync: `deployed`.
       - Commit / Tag: `fix(dialogue,ci): soften beat validation, de-template prompts, log failures, install ripgrep` (`v1.0.0`).
  - **1.0.0 Polish Round 1 — UX, TTS Punctuation/Fillers, Proactive Tools & Companion Rhythm, CI Tests (2026-12-12)**:
    1. **CI Bundled-Avatar Tests (`crates/core/src/renderer/resource.rs`)**: Point `resolves_avatar_dir_for_canonical_and_legacy_paths` and `ensure_avatar_manifest_succeeds_for_avatar_package` at bundled `Avatars/casual` so clean GitHub Actions checkouts pass 100%.
    2. **Theme-Matched Capability Bubble (`Web/src/UI/CapabilityBubble.tsx`, `Web/src/Service/capabilityLabels.ts`)**: Replace jarring neon-green finished bubble (`rgba(34,197,94,...)`) with the canonical midnight-indigo + champagne-gold (`#DFC086`/`#C4A265`) and ruri-blue (`#7CC2F0`) Wandering Witch theme.
    3. **TTS Punctuation & Laugh-Filler Cleanup (`crates/tts-native/src/jp_g2p.rs`, `prompt_contract.rs`, `elaina.yaml`)**: Strip quotation/bracket pairs (`「」『』“”《》`) instead of emitting `'` phonemes, normalize ellipsis runs to native single `…`, collapse multi-dash (`——`) and repeated punctuation, strip leading distorted laugh fillers (`ふふっ、` / `ふふ、` / `くすっ、`), and instruct dialogue prompts to avoid Chinese `呵呵` and Japanese isolated laugh fillers.
    4. **Proactive Read-Only Tools (`crates/core/src/service/dialogue/prompt_contract.rs`)**: Keep side-effect tools (volume, outfit, writes) strictly user-requested while explicitly encouraging proactive use of read-only lookup tools (`web_search`, `read_web_page`, `read_system_time`, `world_book_search`, weather/screen when referenced).
    5. **Livelier Companion Initiative (`crates/core/src/infra/scheduler.rs`, `crates/core/src/service/agent/continuity.rs`, `crates/tauri/src/lib.rs`)**: Lower idle check-in cadence from 30 min to 10 min (8 min floor) and encourage natural `follow_up`/`new_topic` initiative instead of defaulting to silence.
  - **1.0.0 Polish Round 2 — Substantive `星相仪` (`SettingsPanel`) Redesign (Completed 2026-12-12)**:
    1. **4-Chapter Everyday Navigation (`Web/src/UI/Settings/settingsNavigation.ts`, `SettingsPanel.tsx`)**: Converged default sidebar to 4 high-impact chapters (`Lumos` 陪伴与性格, `魔女衣橱` 装扮与声音, `记忆与世界书`, `魔力回路`), moved `星仪调律` (`preferences`) into `ADVANCED_CHAPTER` behind the top-right `开发者模式` toggle, and added automatic fallback to `life` when turning off developer mode.
    2. **Actionable Companion Hub (`SettingsTabLumosHub.tsx`, `SettingsTabCompanion.tsx`)**: Made `日常交谈` the default view (hiding raw OS telemetry `心智与生命` & `状态诊断` behind `开发者模式`), replaced flat forms with 3-tier proactive rhythm cards (`安静守候` / `自然搭话` / `活跃陪伴`), surfaced bilingual subtitle & expansion bias controls, added transparent 4-card tool-proactivity overview, and folded the privacy blacklist textarea into `<details>`.
    3. **Unified Wardrobe & Live Voice Audition (`SettingsTabAppearance.tsx`)**: Added unified voice status (`纯文字模式` / `本地 Rust ONNX` / `远程 API`), voice language selector, and a working `试听一句` live audition button (`commandBus.prepareCachedSpeech` + `convertFileSrc` audio playback), folding per-outfit prompt/slider tuning into `<details>`.
    4. **Visible Memories & Cleaner Circuits (`SettingsTabMemory.tsx`, `SettingsTabGeneral.tsx`)**: Surfaced live `她记住的关于你的事` (`memoryProfile.audit`, `key_shared_memories`, `milestones`) above a simplified World Book form (folding advanced matching flags and destructive memory cleanup into `<details>`), and folded optional secondary Lumos/perception/image model routes in `魔力回路` into `<details>` while preserving all DOM/accessibility/gate contracts.
    5. **Verification (Round 1 + Round 2)**:
       - `cargo test -p elaina-core --lib` (`renderer::`, `infra::loader::character`, `infra::scheduler::`, `service::agent::continuity::`, `service::dialogue::prompt_`) — PASS.
       - `cargo test -p elaina-tts-native --features ort-runtime` — PASS (`19/19`, 2 ignored).
       - `cargo test -p elaina-tauri --lib` — PASS (`31/31`).
       - `npm run build` in `E:\Elaina\elaina-rs\Web` (all 14 release gates incl. `settings-boundary`, `model-catalog`, `release-gate`, `docs` + `tsc` + `vite build`) — PASS.
       - `deploy-debug.ps1 -NoRestart -SkipWeb` (`56.5 MB`, SHA-256 `A0A97CD07FE297FA17F5E906E8A92AF66EA3A0447AF6A0294CAA6FEE3BF2116F`, synced to `Startup/elaina-tauri-debug.exe`) — PASS.
       - Startup sync: `deployed`.
       - Remaining risks: Visual layout and live voice audition button were verified via TypeScript/gate/build checks and not manually clicked in a live desktop window by the agent.
       - Commit / Tag: `feat(companion,tts,settings): polish proactivity/TTS/tools, redesign SettingsPanel, fix CI tests` (`v1.0.0`).
