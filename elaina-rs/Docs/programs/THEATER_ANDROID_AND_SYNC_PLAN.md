# Android 《妮可冒险谭》 (Tauri v2 Mobile) & PC↔Android Story-Tree Sync Plan

## Scope & Goals

Build a lightweight, standalone offline Android edition of 《妮可冒险谭》 (Theater) without mobile TTS overhead, paired with conflict-free bidirectional PC↔Android progress sync and a GitHub Actions cloud APK build pipeline:

1. **Android-Ready `elaina-core` Feature Gating (`crates/core/Cargo.toml`, `crates/core/src/`)**:
   - Gate `elaina-tts-native` behind `feature = "local-tts"` and `tokio-postgres` behind `feature = "postgres"` (both enabled in `default` so Windows desktop builds are 100% unchanged).
   - Ensure `cargo check -p elaina-core --no-default-features` compiles cleanly with zero desktop/CUDA/Postgres dependencies.
2. **Conflict-Free Story-Tree Bidirectional Sync Engine (`crates/core/src/runtime/theater/sync.rs`, `mod.rs`, `dispatch.rs`)**:
   - Three-layer delta sync: config bundle (presets, worldbooks, global regexes, personas, optional API keys), story-tree sessions (CRDT set-union over `story_nodes` by `node.id` so offline edits on both PC and Android preserve both branches without data loss), and on-demand SHA-256 resources (stripping dead `tEXt` chunks from card avatars).
   - Dual pluggable transports: LAN/Tailscale direct PC sync (`push_pull_lan_peer`) and WebDAV cloud sync (`sync_webdav`, for when PC is powered off).
   - Commands: `theater_sync_status`, `theater_sync_config`, `theater_sync_now`.
3. **PC Embedded LAN/Tailscale Sync Server, Standalone Android Crate & Cloud APK Workflow (`crates/tauri/src/sync_server.rs`, `crates/theater-android/`, `.github/workflows/android-theater-apk.yml`)**:
   - PC desktop embeds an opt-in authenticated HTTP sync server (`0.0.0.0:17865`, Bearer pairing token, LAN + Tailscale IP discovery).
   - Lean standalone Tauri v2 mobile crate `elaina-rs/crates/theater-android/` (`elaina-core` with `default-features = false`, `elaina-sandbox` protocol, zero companion-stage/TTS bloat, compiles cleanly on both desktop host check and `aarch64-linux-android`).
   - GitHub Actions workflow `.github/workflows/android-theater-apk.yml` building `arm64-v8a` APK in Ubuntu cloud runners (zero local Android SDK/NDK setup required).
4. **Mobile Responsive `TheaterMobileShell` & PC/Android Sync Modal (`Web/src/UI/Theater/`, `Web/src/App.tsx`)**:
   - Detect mobile viewport / `__ELAINA_MOBILE__` / `?mobile=1`: open directly into full-screen Theater, hide companion & TTS reader UI, adapt header/composer/drawers into touch-friendly narrow-screen sheets with `safe-area-inset` handling, cap mobile live iframes to `2`, and guard wide frontend cards against horizontal overflow.
   - Add `TheaterSyncModal.tsx` (integrated into `TheaterTopBar` and 12-panel mutual exclusion) with PC LAN/Tailscale toggle + offline SVG QR pairing code, one-click bidirectional sync report, and WebDAV cloud sync settings.

## Affected Surfaces

- `elaina-rs/Cargo.toml`
- `elaina-rs/crates/core/Cargo.toml` & `crates/core/src/**` (`local-tts`/`postgres` gating + `runtime/theater/sync.rs`)
- `elaina-rs/crates/tauri/src/{sync_server.rs,lib.rs,commands/}`
- `elaina-rs/crates/theater-android/**`
- `.github/workflows/android-theater-apk.yml`
- `elaina-rs/Web/src/{App.tsx,Service/theaterApi.ts,UI/Theater/**}`
- `elaina-rs/Web/scripts/{check-theater-stage.mjs,check-theater-compat-runtime.mjs}`

## Verification Plan

- `ELAINA_SKIP_WEB_BUILD=1 cargo check -p elaina-core --no-default-features`
- `ELAINA_SKIP_WEB_BUILD=1 cargo check -p elaina-theater-android`
- `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-core --lib -- theater sync`
- `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-tauri --lib`
- `npm --prefix E:\Elaina\elaina-rs\Web run build` (`tsc` + 14 gates + `vite build`)
- `node E:\Elaina\elaina-rs\Web\scripts\check-theater-stage.mjs`
- `node E:\Elaina\elaina-rs\Web\scripts\check-theater-compat-runtime.mjs` (incl. `390x844` `?mobile=1` Playwright scenario & `TheaterSyncModal` checks)
- `node E:\Elaina\elaina-rs\scripts\check-doc-links.mjs`
- Sync `Startup/elaina-tauri-debug.exe` via `deploy-debug.ps1 -NoRestart -SkipWeb` and append Result Record.

## Result Record

- **Changed**:
  - **Track 1 — `elaina-core` Feature Gating & Story-Tree Sync Engine (`crates/core/Cargo.toml`, `crates/core/src/{lib.rs,infra/database/{mod.rs,memory_helpers.rs,postgres_memory/mod.rs,sqlite_memory.rs},infra/loader/{bootstrap.rs,config.rs},infra/providers/{tts_elaina_native.rs,tts_kokoro_zh.rs,tts_indextts25.rs},service/speech/tts.rs,runtime/{mod.rs,theater/{mod.rs,sync.rs,dispatch.rs,tests.rs}}}`)**:
    - Added `[features] default = ["local-tts", "postgres", "native-tls"]` gating `elaina-tts-native`, `tokio-postgres`, and `reqwest/default-tls` cleanly (switching `reqwest` base to `rustls-tls`) so `elaina-core --no-default-features` and `elaina-theater-android` build standalone with embedded SQLite, lightweight mobile TTS stubs, and **0 `openssl-sys` / 0 `native-tls`** dependencies on `aarch64-linux-android`.
    - Implemented `runtime/theater/sync.rs` (`TheaterSyncConfig` with password masking, `TheaterSyncManifest`, `TheaterSyncConfigBundle`, `TheaterSyncReport`, CRDT `merge_theater_session` preserving diverging offline branches + chronicles/dossiers/summaries, `read_stripped_avatar_png` / `strip_png_text_chunks`, `sync_with_lan_peer`, `sync_with_webdav`) and wired `theater_sync_status`, `theater_sync_config`, `theater_sync_now`.
  - **Track 2 — PC Sync Server, Standalone Android Crate & Cloud APK Workflow (`elaina-rs/Cargo.toml`, `crates/tauri/{Cargo.toml,src/{sync_server.rs,lib.rs,commands/protocol.rs}}`, `crates/theater-android/**`, `.github/workflows/android-theater-apk.yml`)**:
    - Built embedded `tokio::net::TcpListener` HTTP/1.1 LAN/Tailscale sync server (`sync_server.rs`, 32 MiB body cap, constant-time Bearer auth, LAN + Tailscale IP discovery, all 10 `/api/sync/*` routes, live start/stop/status interception in `protocol.rs`).
    - Added lean standalone Tauri v2 Android crate `crates/theater-android/` (`elaina-core` `default-features = false`, `window.__ELAINA_MOBILE__ = true`, `elaina-sandbox` protocol, `dispatch_app_command`, event forwarding) and GitHub Actions workflow `.github/workflows/android-theater-apk.yml` (`arm64-v8a` APK build with optional keystore signing or debug-signed installable fallback).
  - **Track 3 — Mobile Responsive Theater Shell & Sync/QR Modal (`Web/src/{App.tsx,Service/{commandBus.ts,theaterApi.ts,theaterBridgeHost.ts},UI/Theater/{utils/{mobileRuntime.ts,miniQrSvg.ts},overlays/TheaterSyncModal.tsx,TheaterTopBar.tsx,TheaterWindow.tsx,TheaterChapterBar.tsx,TheaterComposerToolbar.tsx,TheaterHtmlWidget.tsx,TheaterInteractionOverlays.tsx,TheaterStageOverlays.tsx,TheaterFolio.css,hooks/useTheaterKeyboardShortcuts.ts}}`, `Web/scripts/{check-theater-stage.mjs,check-theater-compat-runtime.mjs}`)**:
    - Direct full-screen `100dvh` mobile Theater entry (`isTheaterMobileRuntime`), full TTS/companion suppression on mobile runtime, compact `48px` narrow header + `菜单` sheet, safe-area insets, full-width mobile drawers, 2-iframe mobile sandbox cap, `TheaterSyncModal` with zero-dependency offline SVG QR code (`miniQrSvg.ts`) & WebDAV tab wired into 12-panel mutual exclusion.
- **Verified**:
  - `cargo tree -p elaina-theater-android --target aarch64-linux-android -i openssl-sys` & `-i native-tls`: **0 hits** (pure `rustls-tls` for Android NDK cross-compile).
  - `ELAINA_SKIP_WEB_BUILD=1 cargo check -p elaina-core --no-default-features`: **PASSED** (0 errors, `0.45s`).
  - `ELAINA_SKIP_WEB_BUILD=1 cargo check -p elaina-theater-android`: **PASSED** (0 errors, 0 warnings, `0.64s`).
  - `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-core --lib -- runtime::theater`: **108 passed; 0 failed** (incl. CRDT divergent branch merge, PNG `tEXt(chara)` stripping, password masking & manifest SHA-256).
  - `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-tauri --lib`: **49 passed; 0 failed** (incl. `constant_time_token_verification_and_pairing_uri_work` & end-to-end HTTP `lan_sync_server_rejects_unauthorized_and_merges_diverging_branches`).
  - `ELAINA_SKIP_WEB_BUILD=1 cargo check --workspace`: **PASSED** (0 errors, 0 new warnings).
  - `npm --prefix Web run build` (`tsc` + all 14 project gates incl. `check:release-gate` 1.0.0 & `check:core-boundaries` 0 violations + `vite build` `4.00s`): **PASSED**.
  - `node Web/scripts/check-theater-stage.mjs` (incl. Section 41 pure-TS QR matrix/SVG & mobile/sync contracts): **PASSED**.
  - `node Web/scripts/check-theater-compat-runtime.mjs` (unit + budget `141.6 KB / 700 KB` + Playwright Scenarios A–N + L3e desktop QR/WebDAV + Scenario M2 `390x844` `?mobile=1` zero overflow / hidden TTS / `elaina-sync://` auto-fill & merge summary): **PASSED**.
  - `node scripts/check-doc-links.mjs`: **PASSED**.
- **Startup Sync Result**:
  - Debug: `Startup/elaina-tauri-debug.exe` (`67.5 MB`, SHA-256 `FD22114EB5521ECE31B0C463B6C7D3BC2DC6FD191C8A98203510AE7323584084`).
  - Release: `Startup/elaina-tauri.exe` (`36.38 MB`, SHA-256 `D40282D07AA86263A58B6F2126A6C25B4310AA2495D21C96E0AF580CC6291F20`, previous backup in `Startup\.backup\elaina-tauri.previous.exe`).
  - Cloud Android APK (`android-v1.0.0`, GitHub Actions Run `51918972564`, `12m10s` PASS): `Elaina-Theater-arm64.apk` (`31.58 MB`, SHA-256 `d2c5a0888bfe12b5d6a128e6d3934df310526b709c9529ca1fbef034cd7973fc`, published to `https://github.com/Ortenssia/Elaina/releases/tag/android-v1.0.0`).
- **Real-Device Polish Pass (`android-v1.0.1`)**:
  - Fixed Android 15 Edge-to-Edge status bar / cutout / IME overlap by patching `MainActivity.kt` in `.github/workflows/android-theater-apk.yml` with `ViewCompat.setOnApplyWindowInsetsListener` (`systemBars | displayCutout | ime`) plus CSS `env(safe-area-inset-*)` guards on `TheaterPresetTuningDrawer` and `TheaterSyncModal`.
  - Fixed mobile topbar (`z-[45]`) overlapping `CatalogDrawer`, `NotesDrawer`, `CodexView`, `BranchTree`, and `CardWorkshop` by lifting mobile full-screen subpanels/overlays to `top: 0; bottom: 0; z-index: 60` (`TheaterFolio.css` + `TheaterStageOverlays.tsx`).
  - Fixed `TheaterCodexView` narrow-screen vertical 1-character tab wrapping via stacked mobile header + horizontally scrollable `whitespace-nowrap shrink-0` `<nav>` & `.grimoire-subtab-bar` and scrollable `grid-cols-1` body panes.
  - Hid remaining mobile TTS `声线` button/editor in `TheaterCatalogDrawer`, `多角色配音` pill in `TheaterComposerToolbar`, and `角色声线分配表` in `TheaterNotesDrawer`; improved mobile bookshelf/desk vertical scrolling.
  - Added Android launcher icon generation (`tauri icon icons/icon.png` in CI) so the APK uses Elaina's icon instead of Tauri's default icon.
  - Added Android live rear-camera QR scanner (`android.permission.CAMERA` in `AndroidManifest.xml` + `getUserMedia` + native `BarcodeDetector` + offline `jsqr` fallback) and photo/album QR image decoder (`选图识别`) inside `TheaterSyncModal`.
  - Hid `写卡工坊` (`TheaterCardWorkshop`) entry and lazy overlay on `isMobileRuntime` so Android stays focused purely on playing cards.
- **Remaining Unverified Boundary**: Physical Android phone re-test of `android-v1.0.1` APK and live PC↔phone Wi-Fi/Tailscale + WebDAV sync transfer await installation on user handset.
- **Commit**: `1801808e` (initial push); `7d08f93c` (preinstalled `sdkmanager`); `d25251d4` (Node 22 + `@tauri-apps/cli@^2`); `86bbc5c2` (`--apk` flag & release-optimized ARM64 APK signing, tagged `android-v1.0.0`); `72f5b8e2` (verification record); followed by this `android-v1.0.1` real-device mobile layout polish commit.
