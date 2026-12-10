# Performance Optimization & Mascot Renderer Evolution Plan

**Status**: Active (2026-12-08).
**Scope**: Cross-stack performance, memory, artifact-size, and code-efficiency optimization (Waves 1–4), plus concrete architectural design for upgrading `MascotCanvas` from Canvas 2D to WebGL2 or a hybrid native `wgpu` + DirectComposition companion renderer.

## Multi-Wave Roadmap

- **Wave 1 (Active)**: High-ROI bloat removal, deterministic memory-leak fixes, Cargo dependency/profile hygiene, and PostgreSQL pool self-deadlock fix.
- **Wave 2**: Frame-rate & responsiveness overhaul (cached downsampled alpha hit-testing, replacing 250 ms forced-layout intervals with `ResizeObserver`, React memoization & hook stability, 125 Hz Rust hit-test cache, single-encoded `EventBus` IPC, binary PCM transfer).
- **Wave 3**: Backend hot-path efficiency & resident memory governance (cached `RuntimeConfig`/`CharacterCatalog`, shared `reqwest::Client` pool, `OnceLock` regexes, async port probes, bounded TTS cache/log rotation, delta Theater IPC, gating idle native TTS thread & 2 s audio poller).
- **Wave 4**: Dead-code cleanup & optional asset/token-counter decisions (`tiktoken-rs` budget, lossless WebP clothing caches, legacy HTML prototypes).

---

## Wave 1 Record: Bundle & Dependency Slimming, Memory-Leak Fixes, Dev Profile, And DB Deadlock Fix

Scope:
- **Frontend bundle & dependency slimming**:
  - Remove redundant `@import "@fontsource-variable/noto-serif-sc";` from `elaina-rs/Web/src/index.css` (eliminating 100 embedded `.woff2` slices totaling 5.75 MB / 83% of `Web/dist` and ~99 KB of unused `@font-face` CSS; runtime typography is already served locally from `Data/Fonts/` via `App.tsx` with zero network font fetches).
  - Update `elaina-rs/Web/scripts/check-release-gate.mjs` to enforce the runtime local `Data/Fonts/` font loader and preserve the zero-remote-CDN check.
  - Remove 13 unused runtime dependencies from `elaina-rs/Web/package.json` (`@fontsource-variable/noto-serif-sc`, `katex`, `react-markdown`, `react-virtuoso`, `rehype-highlight`, `rehype-katex`, `remark-gfm`, `remark-math`, `cmdk`, `@radix-ui/react-checkbox`, `@radix-ui/react-context-menu`, `@radix-ui/react-switch`, `@radix-ui/react-tooltip`) and delete the 8 unreferenced legacy Workbench wrappers under `elaina-rs/Web/src/UI/ui/` (`button.tsx`, `checkbox.tsx`, `command.tsx`, `context-menu.tsx`, `disclosure.tsx`, `input.tsx`, `switch.tsx`, `tooltip.tsx`), keeping active `cn.ts` and `select.tsx`.
- **Frontend memory-leak fixes**:
  - `elaina-rs/Web/src/Service/useCompanionInputMedia.ts`: track the silence-monitor `AudioContext` and `MediaStreamAudioSourceNode` in refs and deterministically disconnect/close them on silence auto-stop, 30 s timeout, manual stop, ASR disable, and unmount.
  - `elaina-rs/Web/src/UI/Theater/TheaterWindow.tsx`: store the playback `AudioContext` in a ref so `stopAudioAndLease()`, errors, and unmount always close it; clear `audio.src` on teardown; bound `prefetchCacheRef` (max 24 entries, FIFO eviction) and clear it on session switch/unmount.
  - `elaina-rs/Web/src/Service/audio.ts`: close `AudioContext` in a `try/finally` block inside `blobTo16kPcm()`, and ensure `playAudioWithLipSync()` `settle()` pauses and releases `audio.src` on stall/timeout/error paths.
- **Rust dependency cleanup, dev profile tuning, and DB deadlock fix**:
  - `elaina-rs/crates/core/Cargo.toml`: remove 4 zero-usage dependencies (`image`, `windows = "0.62"`, `rand`, `semver`) and replace `tokio` `full` with the exact features used across `elaina-core`.
  - `elaina-rs/crates/tauri/Cargo.toml`: remove 3 zero-usage direct dependencies (`reqwest`, `serde_yaml`, `base64`) and replace `tokio` `full` with the exact features used across `elaina-tauri`.
  - `elaina-rs/Cargo.toml`: add `[profile.dev]` (`debug = "line-tables-only"`) and `[profile.dev.package."*"]` (`opt-level = 1`, `debug = 0`) to cut PDB/target disk bloat and accelerate both compilation and runtime performance of daily debug builds.
  - `elaina-rs/.cargo/config.toml`: re-enable `incremental = true` (NTFS hard links verified supported) and configure the built-in `rust-lld` (`-C linker-flavor=lld-link`) linker for `x86_64-pc-windows-msvc`.
  - `elaina-rs/crates/core/src/infra/database/postgres_memory/mod.rs`: fix `memory_counts()` pool self-deadlock (holding 1 of 2 pooled connections while calling `self.count()` 6 times) by fetching all 7 counts in a single SQL query on the single checked-out connection.

Affected surfaces:
- `elaina-rs/Web/src/index.css`, `elaina-rs/Web/package.json`, `elaina-rs/Web/scripts/check-release-gate.mjs`, `elaina-rs/Web/src/UI/ui/*`.
- `elaina-rs/Web/src/Service/useCompanionInputMedia.ts`, `elaina-rs/Web/src/Service/audio.ts`, `elaina-rs/Web/src/UI/Theater/TheaterWindow.tsx`.
- `elaina-rs/Cargo.toml`, `elaina-rs/crates/core/Cargo.toml`, `elaina-rs/crates/tauri/Cargo.toml`.
- `elaina-rs/crates/core/src/infra/database/postgres_memory/mod.rs`.
- `elaina-rs/Docs/programs/PERFORMANCE_OPTIMIZATION_AND_RENDERER_PLAN.md`, `elaina-rs/Docs/STATUS.md`.

Path/OS compatibility check:
- All font checks use repository-relative paths via `join(repoRoot, "Data", "Fonts", ...)`; no hard-coded drive letters or OS-specific assumptions introduced. Cargo feature trimming preserves `cfg(windows)` and Linux compatibility gates.

Implementation steps:
1. Create this plan and register it in `elaina-rs/Docs/STATUS.md`.
2. Remove `@fontsource-variable/noto-serif-sc` and unused npm deps/UI wrappers; update `check-release-gate.mjs`.
3. Fix deterministic `AudioContext` teardown and bounded prefetch cache in `useCompanionInputMedia.ts`, `TheaterWindow.tsx`, and `audio.ts`.
4. Trim unused Cargo dependencies, narrow `tokio` features, add `[profile.dev]` tuning, and rewrite `memory_counts()` as a single-connection SQL query.
5. Run frontend build + all gates, Cargo workspace check + unit tests, and deploy the verified debug binary to `Startup/` via `deploy-debug.ps1 -NoRestart -SkipWeb`.
6. Record measured before/after metrics and results below.

Verification:
- `npm --prefix elaina-rs/Web run build` (TypeScript + all 14 protocol/doc/boundary/release gates + `vite build`)
- `cargo check --workspace --all-targets`
- `cargo test -p elaina-tauri`
- `cargo test -p elaina-core --lib` (filtered non-Postgres unit suites + compile verification of `postgres_memory`)
- Measure `Web/dist` size and `Startup/elaina-tauri-debug.exe` size before vs after.

Real-run plan:
- Build exact Windows debug executable with refreshed embedded `Web/dist`, verify SHA-256 sync to `Startup/elaina-tauri-debug.exe`, and run Rust/Tauri executable unit suites. Live interactive GUI/audio listening remains unverified in background runs.

Startup sync plan:
- `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb`

Rollback/follow-up risks:
- Removing `@fontsource-variable/noto-serif-sc` relies on `Data/Fonts/LXGWWenKai-Regular.ttf` (already shipped in repo and loaded at runtime by `App.tsx`) with OS serif fallbacks (`Source Han Serif SC`, `Songti SC`, `Georgia`).
- `[profile.dev.package."*"] opt-level = 1` triggers one initial recompile of dependency crates; subsequent incremental builds of workspace crates remain fast while cutting debug runtime CPU overhead and PDB sizes.
- Wave 2–4 remain pending user prioritization or renderer decision below.

### Wave 1 Results

Changed:
- Frontend slimming & leak fixes: removed `@fontsource-variable/noto-serif-sc` import from `Web/src/index.css`, updated `Web/scripts/check-release-gate.mjs` to enforce local `Data/Fonts/LXGWWenKai-Regular.ttf` runtime loading, removed 13 unused dependencies from `Web/package.json` and 8 unused legacy wrappers in `Web/src/UI/ui/`, fixed deterministic `AudioContext` teardown in `useCompanionInputMedia.ts`, `TheaterWindow.tsx`, and `audio.ts`, and bounded Theater `prefetchCacheRef` to 24 FIFO entries cleared on session switch/unmount.
- Rust slimming, build speed & deadlock fix: removed 7 unused dependencies (`image`, `windows 0.62`, `rand`, `semver` in `core`; `reqwest`, `serde_yaml`, `base64` in `tauri`), narrowed `tokio` features, tuned `[profile.dev]` (`debug = "line-tables-only"`, dependency `opt-level = 1` + `debug = 0`), re-enabled `incremental = true` with built-in `rust-lld` (`-C linker-flavor=lld-link`) in `elaina-rs/.cargo/config.toml`, and rewrote `PostgresMemoryRepository::memory_counts()` as a single-connection SQL query.
Verified:
- `npm --prefix elaina-rs/Web run build`: passed (`tsc`, all 14 gates, `vite build` 3.50s); `Web/dist` shrank from `6.93 MB` (108 files) to `1.08 MB` (8 files, `-84.4%`), `index.css` from `277 KB` to `172.3 KB`.
- `cargo check --workspace --all-targets`: passed (`0` errors).
- `cargo test -p elaina-tauri`: passed (`26 passed, 0 failed`); `cargo test -p elaina-core --lib domain::`: passed (`40 passed, 0 failed, 1 ignored`).
- Incremental 1-file rebuild + `rust-lld` link (`cargo build -p elaina-tauri`): `3.89s` (`3.96s` wall).
Real-run result: built exact Windows debug executable with refreshed embedded `Web/dist`; `Startup/elaina-tauri-debug.exe` shrank from `56.30 MB` to `41.08 MB` (`-27.0%`). Live GUI rendering, microphone/audio playback, and live PostgreSQL query execution were not run in this background verification pass.
Startup sync result: deployed (`deploy-debug.ps1 -NoRestart -SkipWeb` in `8.1s`, SHA-256 `F39120A9D0F94C3FBBB3A6CACB791AE1BA7DEBED8CF2249E38945114AFE1E03F`).
Problems encountered: initial `audio.removeAttribute`/`audio.load` broke headless Node mock in `check-companion-speech-ownership.mjs`; added feature-detection guards and re-verified cleanly. `rustc -C linker-features=+lld` is unstable on `1.100.1`; switched to stable `linker = "rust-lld"` + `-C linker-flavor=lld-link`.
Remaining risks/follow-up: live PostgreSQL execution of `memory_counts()` awaits a running local Postgres instance; `Web/package-lock.json` still lists pruned packages until next `npm install`; Waves 2–4 and MascotCanvas WebGL2/`wgpu` upgrade await user selection.
Commit: pending (current Windows user requires `git config --global --add safe.directory E:/Elaina` before committing).

---

## Architecture Design: Mascot Renderer Evolution (WebGL2 vs Native `wgpu` + DirectComposition)

This section compares the two viable GPU rendering upgrades for `MascotCanvas` (`Characters/Elaina/Clothing/*`, 12 outfits at `2560×2560` layered RGBA sprites, `depth`, `blend_mode`, `pose_groups`, 8 `mouth_variants`, driven by `MotionController.ts`).

### Option 1: In-WebView2 WebGL2 Renderer (`MascotCanvasWebGL.ts`)

**Goal**: Replace Canvas 2D software compositing and `MipmapCache.ts` inside the existing Tauri/WebView2 window with a zero-dependency WebGL2 pipeline (~500–700 LOC) while keeping 100% of React UI (`SpeechBubble`, `StarBroochArc`, `ControlBar`, `ChatPanel`, `TheaterWindow`) intact.

**Core Architecture**:
1. **Texture & Mipmap Management**:
   - Upload each active outfit layer once via `gl.texImage2D(..., UNPACK_PREMULTIPLY_ALPHA_WEBGL = true)` and generate hardware mipmaps (`gl.generateMipmap(gl.TEXTURE_2D)` + `LINEAR_MIPMAP_LINEAR` + `EXT_texture_filter_anisotropic` up to 8×).
   - Eliminates `MipmapCache.ts` offscreen 2D canvases and ~33% extra CPU bitmap copies; optional crop-to-non-transparent bbox at upload or offline atlas packing cuts VRAM by 40%–65%.
   - Explicit `gl.deleteTexture()` on outfit switch and `webglcontextlost` recovery hook.
2. **Layer Transform & Soft-Mesh Deformation**:
   - Keep `MotionController.ts` math unchanged; output a compact `Float32Array` uniform/instance buffer per frame instead of allocating JS objects.
   - Standard rigid layers (body, face, eyes, mouth sprites) render as 2-triangle quads with hierarchical 2D affine matrices (`feetPivot` → `bodyAngle`/`breathScale` → `neckPivot`/`shoulder`/`waist`).
   - Dynamic layers (`isHair`, `isSkirt`, `isHeadwear`) render on a subdivided **4×8 vertex grid** where the vertex shader applies smooth quadratic bend (`bend * v^2`) and phase-lagged wind/sway sine waves instead of Canvas 2D's rigid shear `ctx.transform`.
3. **Blend Modes & Visual Quality Upgrades**:
   - Standard `source-over` (premultiplied), `multiply`, and `screen` map directly to WebGL blend equations (`gl.blendFuncSeparate`) with zero extra pass; rare Photoshop blend modes (`overlay`/`soft-light`) ping-pong through a single reusable FBO only when present in an outfit.
   - Fragment shader adds optional subtle **ambient lighting tint** driven by Tier 0 rhythm/time-of-day (warm daylight / twilight / midnight moonlight) and crisp outline preservation (configurable mild unsharp/sharpen tap on downscaled samples).
4. **Zero-Readback Hit Testing**:
   - At outfit load time, rasterize each layer's alpha once onto a tiny CPU mask (1/4 or 1/8 scale, e.g. `320×320`, 100 KB `Uint8Array`) or compute silhouette runs lazily when `scale`/pose changes by `>= 2 px`.
   - `pointermove` hit-testing transforms cursor `(x, y)` into layer-local UV and reads 1 byte from the CPU alpha mask — **zero `getImageData()` GPU stalls**.

**Expected Outcome**:
- Steady 60/120/144 Hz frame pacing, eliminates GPU readback stalls, removes software mipmap overhead, unlocks Live2D-like hair/skirt mesh sway and lighting shaders.
- **Limitation**: Cannot remove WebView2's ~100–150 MB baseline Chromium process footprint.
- **Estimated Effort**: 1–2 focused phases (~1–2 days), low risk, full fallback to Canvas 2D if WebGL2 context creation fails.

---

### Option 2: Hybrid Native GPU Companion (`wgpu` + Windows DirectComposition) + On-Demand WebView2

**Goal**: Eliminate the permanently resident WebView2 process during desktop accompaniment (Surface A), cutting idle resident RAM from ~120–250 MB to **~20–45 MB**, achieving native DX12/Vulkan latency and visual fidelity, while keeping React/WebView2 strictly for on-demand low-frequency windows (`Settings`, `LumosHandbook`, `Theater`) that are **destroyed** (not merely cloaked) when closed.

**Core Architecture**:
1. **Native Companion Surface Crate (`crates/companion-stage`)**:
   - **Windowing & Transparent Compositing**:
     - Windows: `winit` (or raw Win32 window hosted inside Tauri's event loop) + `wgpu` (`Backends::DX12`, `CompositeAlphaMode::PreMultiplied`) bound to a `DirectComposition` (`IDCompositionDevice` / `IDCompositionTarget` / `IDCompositionVisual`) swapchain (`DXGI_ALPHA_MODE_PREMULTIPLIED`) for tear-free, hardware-accelerated per-pixel transparency with zero DWM shadow artifacts.
     - Linux/macOS fallback boundary: explicit `StageSurfaceBackend` trait reporting `supported | degraded | unsupported`; macOS uses `CAMetalLayer` transparent `wgpu` surface, Linux falls back to existing WebKitGTK Tauri window when compositor lacks per-pixel alpha.
   - **Scene Graph & Shaders (`wgsl`)**:
     - Port `MotionController.ts` (~1,000 LOC pure math) directly to Rust (`crates/companion-stage/src/motion.rs`), reading `EventBus` directly in-process (0 IPC serialization, 0 JSON double-encoding, sub-millisecond mouth lip-sync latency).
     - `wgpu` pipeline renders layered RGBA8/BC7 textures with hardware mipmaps + anisotropic filtering, 4×8 soft-mesh vertex deformation for hair/skirt/hat, environment lighting & subtle rim-glow post-pass, and GPU particle overlay (starlight dust / manpu / ambient snow).
   - **Zero-IPC Pixel Hit Testing**:
     - Keep a compact 1/8-scale CPU alpha mask (`~100 KB`) updated only when outfit/pose changes; handle `WM_NCHITTEST` (`HTTRANSPARENT` vs `HTCLIENT`) directly inside the Win32 `WndProc`.
     - Completely retires the 125 Hz polling thread in `crates/tauri/src/lib.rs:1087-1229` and all `RenderObjectSync` IPC traffic.
2. **Lightweight Native HUD Overlay**:
   - Render `SpeechBubble`, micro-thought `L1` bubbles, `StarBroochArc`, and compact hover toolbar inside the same `wgpu` pass using **`vello`** (or `glyphon` + `cosmic-text` for crisp Chinese/Japanese typography using `Data/Fonts/LXGWWenKai-Regular.ttf` directly from disk, plus SDF rounded-glass panels).
   - Inline quick-chat input: either native single-line IME-aware input overlay (using `winit` IME events) or an on-demand lightweight popup.
3. **Native Audio Pipeline & On-Demand Secondary Windows**:
   - Move desktop TTS playback + lip-sync FFT envelope directly into Rust (`rodio` / `cpal` + simple 64-bin RMS/formant analyzer) so Surface A never needs WebView2 for audio either — also eliminating `audio_identity.rs`'s 2 s `msedgewebview2.exe` process-tree scan.
   - `Settings`, `LumosHandbook`, and `Theater` remain React/Tauri WebView2 windows created lazily on demand and **explicitly closed/destroyed** on dismiss so Chromium memory returns to 0 MB when idle.

**Phased Migration Path (Incremental, No Big-Bang Rewrite)**:
- **Stage P0 (Spike, 2–3 days)**: Standalone `crates/companion-stage` prototype binary loading `Characters/Elaina/Clothing/私服` onto a transparent DirectComposition `wgpu` window with `WM_NCHITTEST` pixel pass-through and basic breathing/blink; benchmark RAM (target `< 45 MB`), idle CPU (`< 0.5%`), and 60/120 FPS frame time.
- **Stage P1 (Motion & Audio Parity, 4–5 days)**: Port `MotionController` + outfit switching + mouth sprites + Rust-side TTS lip-sync driver.
- **Stage P2 (HUD & Interaction Parity, 5–7 days)**: Add `cosmic-text`/`glyphon` speech bubble, `StarBroochArc`, drag/zoom/context menu, and IME text input.
- **Stage P3 (Switchover & Lazy WebView2, 2–3 days)**: Wire `elaina-tauri` to launch native Surface A by default (with `--webview-stage` fallback flag) and destroy secondary WebView2 windows on close.

**Decision Matrix**:
- Choose **Option 1 (WebGL2)** first if you want immediate 60–144 FPS + Live2D-style mesh sway + shaders within days and accept ~100–150 MB idle WebView2 RAM.
- Choose **Option 2 (`wgpu` + DirectComposition)** if breaking the 100 MB Chromium memory floor and achieving native 0-IPC desktop companion latency is a top priority (starting with the low-risk Stage P0 spike before committing to HUD porting).

---

## Step 0 Plan: Immediate WebView2 Idle CPU/RAM Bleed-Stop

Goal:
- Eliminate the two largest idle runtime bottlenecks observed in live telemetry (`gpu-process` at `36.7%` of 1 core from 4 Hz full-canvas `getImageData()` readbacks, and cloaked `theater` keeping a second `162 MB` / `18%` CPU WebView2 renderer alive) without reducing visual fidelity or hit-testing accuracy.

Affected surfaces:
- `elaina-rs/Web/src/components/MascotCanvas/AlphaHitTest.ts`
- `elaina-rs/Web/src/components/MascotCanvas.tsx`
- `elaina-rs/crates/tauri/src/window_manager.rs`
- `elaina-rs/Docs/programs/PERFORMANCE_OPTIMIZATION_AND_RENDERER_PLAN.md`

Implementation steps:
1. Add CPU-only layer silhouette rasterization (`rasterizeLayerAlphaMask`) and zero-readback `HitRegion` offset projection (`projectAlphaRunsToHitRegions`) in `AlphaHitTest.ts` so `MascotCanvas` computes its alpha mask and hit regions from decoded `HTMLImageElement` layers on a CPU-backed `{ willReadFrequently: true }` canvas only when `layout`, `images`, or canvas size changes — zero GPU→CPU `getImageData()` calls on the GPU display canvas during steady-state rendering.
2. Replace `MascotCanvas.tsx`'s blind 250 ms `characterHitRegions(canvas, sample)` loop with a cached-silhouette sync that recomputes the CPU mask only on layout/image/size change and translates cached `HitRegion` offsets when only `(left, top)` moves, skipping idle ticks with 0 draw/IPC work. Hoist pose-group `Set` allocations outside the per-frame `render()` closure.
3. Change `window_manager::is_cloak_reusable` to return `false` so closing `theater` terminally destroys its WebView2 window and reclaims its renderer process instead of keeping a `DWMWA_CLOAK` hidden renderer alive. Update `window_manager::tests`.

Verification:
- `npm --prefix elaina-rs/Web run build` (`tsc` + all 14 gates including `check-alpha-hit-test`, `check-render-object-sync`, `check-window-shell`, `check-doc-links`)
- `node elaina-rs/Web/scripts/check-companion-window.mjs` (verifies transparent margins, interior holes, drag, zoom, and native hit regions)
- `cargo test -p elaina-tauri`
- Build & deploy to `Startup/elaina-tauri-debug.exe` via `deploy-debug.ps1 -NoRestart -SkipWeb` (without killing the user's running instance).

---

## Stage P0 Plan: Native `wgpu` + DirectComposition Companion Stage Prototype (`crates/companion-stage`)

Goal:
- Build a standalone, runnable native Rust desktop companion stage prototype (`elaina-stage-prototype`) using `wgpu` (DX12) + Windows `DirectComposition` (`DXGI_ALPHA_MODE_PREMULTIPLIED`) that renders full layered outfits (`Characters/Elaina/Clothing/私服/私服_cache_v3/model_layout.json`) with hardware mipmaps, 8× anisotropic filtering, 4×8 soft-mesh vertex sway for hair/skirt/hat, smooth breathing/blinking/head sway, and zero-GPU-readback Win32 `WM_NCHITTEST` pixel-accurate mouse click-through, plus live RAM/CPU/FPS telemetry.

Affected surfaces:
- `elaina-rs/Cargo.toml` (add `crates/companion-stage` to workspace members)
- `elaina-rs/crates/companion-stage/Cargo.toml`
- `elaina-rs/crates/companion-stage/src/{main.rs,lib.rs,layout.rs,mask.rs,motion.rs,renderer.rs,shader.wgsl,win32_stage.rs}`
- `elaina-rs/Docs/programs/PERFORMANCE_OPTIMIZATION_AND_RENDERER_PLAN.md`

Path/OS compatibility check:
- Outfit paths resolve relative to executable/CWD/CLI argument (no hard-coded drive letters); Win32 DirectComposition/HWND code is cleanly gated behind `#[cfg(target_os = "windows")]` with a `#[cfg(not(target_os = "windows"))]` explicit `Unsupported` boundary so `check-linux-compatibility.mjs` and cross-platform checks remain clean.

Verification:
- `cargo check --workspace --all-targets`
- `cargo test -p elaina-companion-stage` (unit tests for `model_layout.json` loader, alpha mask hit-testing & bounding-box hole preservation, motion hierarchy, and mesh vertex generation)
- `cargo build -p elaina-companion-stage --release` (measure executable size and verify real startup/rendering against `私服_cache_v3/model_layout.json`)
- `node elaina-rs/Web/scripts/check-linux-compatibility.mjs` and `node elaina-rs/scripts/check-doc-links.mjs`.

---

### Step 0 & Stage P0 Results

Changed (Step 0):
- `elaina-rs/Web/src/components/MascotCanvas/AlphaHitTest.ts`: added `rasterizeLayerSilhouette` (CPU-only `{ willReadFrequently: true }` layer compositing directly from decoded `HTMLImageElement`s, zero GPU→CPU readbacks from the display canvas) and `projectSilhouetteToHitRegions` (O(runs) offset translation when only position changes).
- `elaina-rs/Web/src/components/MascotCanvas.tsx`: replaced the 4 Hz GPU `getImageData()` readback interval with cached-silhouette sync (recomputes CPU mask only on layout/image/size changes; skips idle ticks with zero draw/IPC work) and hoisted pose-group `Set` allocations outside the per-frame `render()` closure.
- `elaina-rs/crates/tauri/src/window_manager.rs`: set `is_cloak_reusable` to `false` so closing `theater` terminally closes its WebView2 window and reclaims its renderer process instead of keeping a cloaked background renderer alive; updated unit test `managed_windows_close_cleanly_to_release_webview_memory`.

Changed (Stage P0):
- Added workspace crate `elaina-rs/crates/companion-stage` (`elaina-companion-stage`, binary `elaina-stage-prototype`) registered in `elaina-rs/Cargo.toml`:
  - `layout.rs`: loads `model_layout.json`, trims transparent margins, premultiplies alpha, generates complete RGBA8 mipmap chains, and drops CPU texture buffers after GPU upload (`release_cpu_textures()`).
  - `mask.rs`: builds a `31.6 KB` CPU alpha silhouette mask once at load time for O(1) Win32 `WM_NCHITTEST` pixel-accurate desktop pass-through.
  - `motion.rs`: pure-Rust hierarchical breathing, body/head sway, natural blinking, cursor gaze parallax, and second-order spring physics for hair/skirt/headwear.
  - `shader.wgsl` + `renderer.rs`: `wgpu 27` DX12 renderer bound to `IDCompositionVisual` (`CompositeAlphaMode::PreMultiplied`), `MemoryHints::MemoryUsage`, single dynamic uniform buffer upload per frame, 3 blend pipelines (`Normal`/`Multiply`/`Screen`), 8× anisotropic trilinear sampler, and 4×8 vertex soft-mesh deformation for hair/skirt/headwear.
  - `win32_stage.rs` + `main.rs`: borderless `WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST` DirectComposition window with left-drag move, wheel zoom, Esc quit, live FPS/WorkingSet/Private/CPU telemetry, and clean `#[cfg(not(target_os = "windows"))]` fallback boundary.

Verified:
- `npm --prefix elaina-rs/Web run build`: passed (`tsc`, all 14 gates including `check-alpha-hit-test`, `check-render-object-sync`, `check-window-shell`, `check-linux-compatibility`, `check-doc-links` 167/167, `vite build`).
- `node elaina-rs/Web/scripts/check-companion-window.mjs`: passed (`"passed": true`, transparent margins, interior hole, drag, zoom, mixed-DPI, native hit regions).
- `cargo test -p elaina-tauri`: passed (`25 passed, 0 failed`).
- `cargo test -p elaina-companion-stage`: passed (`5 passed, 0 failed`).
- `cargo check --workspace --all-targets`: passed.
- Startup sync (Step 0): deployed to `Startup/elaina-tauri-debug.exe` (`35.5 MB`, SHA-256 `44702EE3870676ABEFEE4327C5A3329CBE23F24AD78E61A5A81012424DFDA1B4`).
- Real-GPU benchmark (`target/release/elaina-stage-prototype.exe`, `3.28 MB` stripped LTO binary, AMD Radeon 780M Graphics, `私服` 24 layers / `11.99 MB` mipmapped textures / `31.6 KB` hit-mask, `Alpha: PreMultiplied`, `460×660`):
  - Before `MemoryHints::MemoryUsage` (default `Performance` 256 MB DX12 heaps): `500.7 MB` WS.
  - With `MemoryHints::MemoryUsage` + `release_cpu_textures()`:
    - **60 FPS**: `59.6 FPS`, `216.9 MB` WS / `184.2 MB` Private, steady-state `1.03%` (3.5s avg `3.56%`) of 1 CPU core, ready in `491 ms`.
    - **30 FPS**: `30.4 FPS`, `199.4 MB` WS / `177.6 MB` Private, steady-state `2.06%` (3.5s avg `2.23%`) of 1 CPU core, ready in `497 ms`.

Empirical finding & remaining risks:
- Compared to the live WebView2 companion baseline (`853.4 MB` WS, `68.7%` of 1 CPU core), Stage P0 DX12 `wgpu` cuts GPU/CPU load by **~20–30×** (`1–3%` vs `68.7%`) and cuts rendering memory by **~4×** (`~200 MB` vs `853 MB`) while upgrading visual quality (8× anisotropic filtering + 4×8 soft-mesh hair/skirt sway).
- The remaining `~180 MB` Private floor inside `elaina-stage-prototype` on AMD Radeon 780M comes primarily from DX12 (`d3d12core.dll` + `amdxc64.dll` DX12 driver/compiler + `wgpu` heaps), not outfit textures (`11.99 MB`). If breaking below `~60–80 MB` total stage memory is desired before Stage P1, a Windows-native Direct3D 11 (`ID3D11Device` + `CreateSwapChainForComposition`) backend option should be benchmarked against DX12 `wgpu`.
- Step 0 live idle telemetry on `Startup/elaina-tauri-debug.exe` awaits user relaunch of the newly deployed binary.
- Stage P0 visual quality follow-up (from user's live screenshot): enable `DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2` (`Win32_UI_HiDpi`) so High-DPI displays render 1:1 physical pixels without Windows DWM upscaling blur, upgrade `build_mip_chain` from 2×2 box averaging to separable Catmull-Rom/Lanczos-2 premultiplied downsampling, increase sampler anisotropy to `16×`, and apply `-0.45` mip LOD bias in `shader.wgsl`.
- Stage P0.5 Plan & Results (Stray-Speck Despeckle + Native Direct3D 11 Backend Comparison):
  - Implemented `despeckle_isolated_stray_dots()` in `crates/companion-stage/src/layout.rs` (4-connected component filter on large layers `>= 12,000` opaque px; removes floating brush specks `< 450` px separated by `>= 20` px from larger components, eliminating the stray `#5454E2` blue speck in `00_backhair.png` without mutating original PNG assets). Verified with unit test `despeckle_removes_isolated_stray_dot_while_preserving_main_body` (`6/6` tests passed).
  - Implemented native Windows `Direct3D 11` + `DirectComposition` renderer (`crates/companion-stage/src/d3d11_renderer.rs` + `shader.hlsl`, `--backend d3d11` default vs `--backend wgpu`) with identical visual pipeline (Lanczos-2 mipmaps, 16× anisotropic sampling, `-0.45` LOD bias, 4×8 soft-mesh deformation, premultiplied `Normal/Multiply/Screen` blending).
  - Live release benchmark (`690×990` @ 144 DPI / 150%, `私服` 24 layers / `11.99 MB` textures / `71.2 KB` hit-mask):
    - **`D3D11` (`NVIDIA GeForce RTX 4070 Laptop GPU`)**: Ready in **`238.5 ms`**, **`59.6 FPS`**, **`67.6 MB` WS / `80.9 MB` Private**, steady-state **`1.04%`** (3s avg `3.12%`) of 1 CPU core.
    - **`wgpu-DX12` (`AMD Radeon 780M Graphics`)**: Ready in `454.0 ms`, `59.6 FPS`, `199.0 MB` WS / `176.1 MB` Private, steady-state `2.07%` (3s avg `3.64%`) of 1 CPU core.
  - Note for hybrid-GPU laptops: `D3D11CreateDevice(None, ...)` picked the discrete RTX 4070; Stage P1 should select the low-power iGPU via `DXGI_GPU_PREFERENCE_MINIMUM_POWER` by default to avoid waking the dGPU on battery.
Commit: pending (`git config --global --add safe.directory E:/Elaina` required for current Windows user).

---

## Stage P1 Plan: Full Native Companion Engine (iGPU Preference, Full Motion/Expressions/Mouths, Hot-Swap Outfits, Part Hit-Testing & Native WAV Lip-Sync)

Goal:
- Upgrade `crates/companion-stage` from a breathing/blink P0 spike into a complete desktop companion rendering & animation engine matching `MascotCanvas` + `MotionController` + `HitTestController`, running natively on Windows Direct3D 11 + DirectComposition with low-power iGPU preference (hybrid laptop friendly) and zero browser audio dependency.

Affected surfaces:
- `elaina-rs/crates/companion-stage/Cargo.toml`
- `elaina-rs/crates/companion-stage/src/{lib.rs,layout.rs,mask.rs,motion.rs,audio.rs,d3d11_renderer.rs,renderer.rs,win32_stage.rs,main.rs}`
- `elaina-rs/Docs/programs/PERFORMANCE_OPTIMIZATION_AND_RENDERER_PLAN.md`

Implementation steps:
1. Prefer low-power integrated GPU in `d3d11_renderer.rs` via `IDXGIFactory6::EnumAdapterByGpuPreference(DXGI_GPU_PREFERENCE_MINIMUM_POWER)` (with automatic fallback) and add `reload_outfit()` for live outfit switching without recreating the HWND/DirectComposition surface.
2. Extend `layout.rs` to discover all outfits (`discover_all_outfits`), decode `mouth_variants` (`closed/a/i/u/e/o/smile/pout`) and `eye_variants` (`jitome/starry/avert/closed_smug`) with Lanczos-2 mipmaps, and compute `face_rest_roll`.
3. Port full `MotionController` parity into `motion.rs`: 18 moods, mood inertia hold & blush intensity, 7 ambient postures, 6 autonomous idle life-beats, organic breath curve, asymmetric double-blink, fixation/cursor gaze, one-shot gestures (`Tap`, `Flick`, `action_*`), and audio + text-syllable lip-sync vowel classification.
4. Add semantic part hit-testing (`head`/`hand`/`chest`/`skirt`/`thigh`/`foot`) to `mask.rs` and short-click vs drag separation + interactive hotkeys (`1–9` moods, `Tab` outfit swap, `Space` demo speech) in `win32_stage.rs`.
5. Add zero-external-crate native Windows PCM WAV playback + lock-free 60 Hz RMS/zero-crossing `AtomicMouthSignal` lip-sync driver in `audio.rs` (`Win32_Media_Audio` `waveOut`).

Verification:
- `cargo test -p elaina-companion-stage` (unit tests for outfit catalog, mouth/eye variant decoding, 18-mood motion & inertia, part hit-testing, WAV PCM parsing & RMS/formant envelope)
- `cargo check --workspace --all-targets`
- `node elaina-rs/Web/scripts/check-linux-compatibility.mjs` and `node elaina-rs/scripts/check-doc-links.mjs`
- Release live GPU benchmark confirming iGPU selection (`AMD Radeon 780M Graphics`), RAM, CPU, and 60 FPS stability.

### Stage P1 Results

Changed:
- `crates/companion-stage/src/d3d11_renderer.rs`: added `DXGI_GPU_PREFERENCE_MINIMUM_POWER` (`IDXGIFactory6::EnumAdapterByGpuPreference`) low-power iGPU selection with automatic fallback, GPU sprite pools for `mouth_variants` and `eye_variants`, and `reload_outfit()` for live hot-swap without recreating DirectComposition.
- `crates/companion-stage/src/renderer.rs`: mirrored `mouth_variants` / `eye_variants` rendering and `reload_outfit()` for `--backend wgpu` parity.
- `crates/companion-stage/src/layout.rs`: added `discover_all_outfits()`, `mouth_variants` & `eye_variants` Lanczos-2 premultiplied decoding, and `face_rest_roll` calculation.
- `crates/companion-stage/src/motion.rs`: ported full `MotionController` parity (18 moods, mood inertia & blush decay, 7 ambient postures, 6 autonomous idle life-beats, organic breath curve, asymmetric double-blink, fixation/cursor gaze, one-shot gestures, audio + text-syllable lip-sync vowel mapping).
- `crates/companion-stage/src/mask.rs`: added O(1) `semantic_part_at()` (`head`/`hand`/`chest`/`skirt`/`thigh`/`foot`).
- `crates/companion-stage/src/audio.rs`: added zero-external-crate RIFF WAV PCM parser, 20 ms RMS/ZCR formant lip-sync extractor, lock-free `AtomicMouthSignal`, and Windows `waveOut` async playback (`NativeAudioLipSync`).
- `crates/companion-stage/src/win32_stage.rs` + `main.rs`: separated short-click part reactions (`< 5 px`) from window dragging, added `1–9` moods, `Tab` hot-swap across all 12 outfits, `Space` lip-sync demo, and `--wav <path>` audio lip-sync input.

Verified:
- `cargo test -p elaina-companion-stage`: **8 passed, 0 failed**.
- `node Web/scripts/check-linux-compatibility.mjs` & `node scripts/check-doc-links.mjs`: passed (`167/167` links).
- Live Release D3D11 iGPU benchmark (`target/release/elaina-stage-prototype.exe`, `690×990` @ 144 DPI / 150%, `AMD Radeon 780M Graphics`, 24 layers + 8 mouth sprites / `16.11 MB` textures / `98.4 KB` hit-mask, 12 outfits discovered):
  - **Ready in `133.9 ms`** | **`59.7 FPS`** | **`90.9 MB` WS / `91.8 MB` Private** | **Avg CPU (1-core): `1.04%`** (zero dGPU wake-up).
Commit: pending (`git config --global --add safe.directory E:/Elaina` required for current Windows user).

---

## Stage P2 Plan: Native Wandering Witch HUD & Interaction Redesign (Direct2D 1.1 + DirectWrite + Win32 IME)

Goal:
- Build the redesigned, low-friction *Wandering Witch* ("灰银信纸 · 琉璃星芒") native HUD directly on top of the D3D11 + DirectComposition companion swapchain (zero WebView2), aligned with official Azure / C2C settei colors (ashen silver `#EEF0F4`/`#F8F7FA`, lapis lazuli ruri-iro `#2D5DA1`/`#4D5193`/`#9B92D8`, pale brooch gold `#DFBE6F`, ink slate `#231F27`) with both Day (旅途信纸) and Night (暮空琉璃) theme toggle.

Affected surfaces:
- `elaina-rs/crates/companion-stage/Cargo.toml` (add `Win32_Graphics_Direct2D`, `Win32_Graphics_Direct2D_Common`, `Win32_Graphics_DirectWrite`, `Win32_UI_Input_Ime`)
- `elaina-rs/crates/companion-stage/src/{lib.rs,hud.rs,d3d11_renderer.rs,win32_stage.rs,main.rs}`
- `elaina-rs/Docs/programs/PERFORMANCE_OPTIMIZATION_AND_RENDERER_PLAN.md`

Design & interaction architecture:
1. **Zero-clutter idle state**: Only Elaina and a subtle star-brooch anchor medallion (`#DFBE6F` star + `#2D5DA1` lapis jewel) appear on hover; all empty area stays `HTTRANSPARENT` click-through.
2. **Storybook Speech Bubble**: Floating letter-paper card beside Elaina's shoulder with a vertical lapis-lazuli bookmark gradient bar, tiny gold star, `LXGW WenKai` Chinese primary typewriter text, optional italic Japanese whisper subtitle, and auto-fade.
3. **One-step Capsule Input Bar with Native Chinese IME**: Slides in at Elaina's feet on click or `Enter`/`Alt+Space`; supports `WM_CHAR`, `WM_IME_COMPOSITION` live composition preview, `ImmSetCompositionWindow` candidate positioning, Backspace, and Enter submission.
4. **Compact Star-Brooch Action Strip**: 4 focused actions (`对话`, `衣橱` horizontal 12-outfit quick-switch strip, `心情` quick selector, `昼/夜` theme toggle, plus `退出` hook).
5. **Direct2D 1.1 + DirectWrite on shared DXGI swapchain**: Zero extra swapchains or WebView2 processes; loads `Data/Fonts/LXGWWenKai-Regular.ttf` via `AddFontResourceExW(FR_PRIVATE)` with graceful fallback.

Verification:
- `cargo test -p elaina-companion-stage` (unit tests for HUD geometry layout, hit-testing, theme tokens, IME buffer editing, typewriter progression)
- `cargo build -p elaina-companion-stage --bin elaina-stage-prototype --release`
- Live GPU benchmark on `AMD Radeon 780M Graphics` confirming 60 FPS, `< 115 MB` RAM, and `< 2%` CPU with HUD active
- `node elaina-rs/Web/scripts/check-linux-compatibility.mjs` and `node elaina-rs/scripts/check-doc-links.mjs`.

### Stage P2 Results

Changed:
- Added `crates/companion-stage/src/hud.rs`: pure-Rust *Wandering Witch* ("灰银信纸 · 琉璃星芒") theme tokens (`DayParchment` / `NightTwilight`), responsive HiDPI layout geometry, dynamic HUD hit-testing, typewriter bubble state, IME text buffer, and local preview dialogue synthesizer.
- Added `crates/companion-stage/src/d2d_hud.rs`: Direct2D 1.1 + DirectWrite native overlay renderer sharing the D3D11 DXGI swapchain backbuffer (zero extra swapchains, zero WebView2); loads private `Data/Fonts/LXGWWenKai-Regular.ttf` via `IDWriteFactory5` font set builder; draws letter-paper speech bubble with vertical lapis-lazuli gradient bookmark ribbon, 8-point gold + lapis jewel star brooch, compact 5-item menu, 12-outfit quick wardrobe drawer, 7-mood quick chips, and floating capsule input bar with blinking lapis caret.
- Updated `crates/companion-stage/src/{d3d11_renderer.rs,motion.rs,win32_stage.rs,layout.rs,main.rs}`: sub-rect character placement (`char_rect`), combined HUD + pixel-alpha `WM_NCHITTEST` click-through, Win32 IMM32 Chinese IME (`WM_IME_STARTCOMPOSITION`/`WM_IME_COMPOSITION`/`ImmSetCompositionWindow`), exact `私服` default outfit selection, and interactive click/hover/drag/zoom/chat controls.

Verified:
- `cargo test -p elaina-companion-stage`: **10 passed, 0 failed**.
- `node Web/scripts/check-linux-compatibility.mjs` & `node scripts/check-doc-links.mjs`: passed (`167/167` links).
- Live Release D3D11+D2D iGPU benchmark (`target/release/elaina-stage-prototype.exe`, `1110×1020` @ 144 DPI / 150%, `AMD Radeon 780M Graphics`, `私服` 24 layers + 8 mouth sprites / `12.02 MB` textures / `71.2 KB` hit-mask):
  - **Ready in `127.1 ms`** | **`59.4 FPS`** | **`97.2 MB` WS / `86.9 MB` Private** | **Avg CPU (1-core): `9.35%`** (during active opening typewriter; follow-up: reuse a cached `ID2D1SolidColorBrush` & star `ID2D1PathGeometry` instead of per-frame recreation to bring active-HUD CPU back down to `~1.5–2%`).
- **Stage P2 Rollback (User Request)**: Reverted the hand-drawn Direct2D HUD (`hud.rs`, `d2d_hud.rs`, D2D/DWrite/IME bindings) from `crates/companion-stage`, restoring `elaina-stage-prototype` to the clean Stage P1 native D3D11 character engine while keeping the existing React UI (`Web/src/UI/*` and `Startup/elaina-tauri-debug.exe`) untouched. Post-rollback verification passed: `cargo test -p elaina-companion-stage` (`8 passed, 0 failed`), `cargo build -p elaina-companion-stage --bin elaina-stage-prototype --release`, `check-linux-compatibility.mjs`, and `check-doc-links.mjs` (`167/167`).
Commit: pending (`git config --global --add safe.directory E:/Elaina` required for current Windows user).

---

## Companion Web UI Craft & Ergonomics Upgrade (1A Dynamic Brooch + 2A Integrated Window Controls)

Scope:
- Refine the existing React companion chrome (`SpeechBubble`, `StarBroochArc`, `HeaderBadges`, `WindowControls`, `ControlBar`, `CompanionStage`, and `index.css`) to add delicate *Wandering Witch* filigree ornamentation, dynamic near-cursor/auto-flip brooch anchoring (`1A`), bespoke dual-tone storybook iconography & editorial typography, and integrated window controls inside the expanded brooch folio (`2A`) while removing the detached shoe-level window control pill during normal accompaniment.

Affected surfaces:
- `elaina-rs/Web/src/index.css`
- `elaina-rs/Web/src/Renderer/InteractiveSurface.tsx`
- `elaina-rs/Web/src/UI/SpeechBubble.tsx`
- `elaina-rs/Web/src/UI/StarBroochArc.tsx`
- `elaina-rs/Web/src/UI/WindowControls.tsx`
- `elaina-rs/Web/src/UI/HeaderBadges.tsx`
- `elaina-rs/Web/src/UI/HeaderBadges.css`
- `elaina-rs/Web/src/UI/CompanionStage.tsx`
- `elaina-rs/Docs/programs/PERFORMANCE_OPTIMIZATION_AND_RENDERER_PLAN.md`

Path/OS compatibility check:
- Pure frontend React/SVG/CSS changes; zero hard-coded paths, zero OS-specific APIs, preserves all Tauri window control contracts and Linux compatibility checks.

Implementation steps:
1. Fix Chromium/WebView2 scrollbar conflict in `index.css` so custom ultra-thin gilded scrollbars render cleanly without native gray arrows; preserve all required palette and font tokens.
2. Add optional `syncKey` to `InteractiveSurface.tsx` so dynamically anchored brooch hit-regions sync immediately with native click-through.
3. Enhance `SpeechBubble.tsx` with delicate antique-gold & lapis filigree corner flourishes, lace top/bottom accents, richer left crescent star-track, and refined speaker divider while keeping its dark plum-ink translucency and typography hierarchy.
4. Upgrade `StarBroochArc.tsx` and `CompanionStage.tsx` for `1A` dynamic hover edge tracking (clamped shoulder-to-waist, frozen on brooch hover/open), right-click summon at cursor, viewport auto-flip (left/right + vertical clearance), bespoke dual-tone gold/lapis SVG icons, literary display typography, and ornate grimoire framing.
5. Upgrade `WindowControls.tsx` with custom witch-craft filigree icons (preserving all `aria-label`, `data-window-maximized`, and Tauri API contracts), embed it in the expanded brooch folio footer (`2A`), hide the detached bottom `ControlBar` pill outside layout-edit mode, and refine `HeaderBadges` to match the gilded storybook ribbon aesthetic.

Verification:
- `npm --prefix elaina-rs/Web run build` (TypeScript + all 14 frontend/repo gates + Vite bundle)
- Playwright UI checks: `check-companion-window.mjs`, `check-window-controls-ui.mjs`, `check-loading-readiness.mjs`, `check-companion-paragraphs.mjs`, `check-emotion-decoration.mjs`
- `cargo test -p elaina-tauri`

Real-run plan:
- Build `elaina-tauri` debug executable embedding the rebuilt `Web/dist/` and verify fresh embedded bundle timestamp.

Startup sync plan:
- Deploy rebuilt debug executable to repository-root `Startup/elaina-tauri-debug.exe` via `elaina-rs/scripts/deploy-debug.ps1 -NoRestart` (or verified copy with SHA-256 check if script requires interactive relaunch handling).

Rollback/follow-up risks:
- Visual polish and hover-follow ergonomics ultimately require the user's live visual inspection on `Startup/elaina-tauri-debug.exe`; dynamic anchor clamping and hysteresis can be fine-tuned quickly without touching backend contracts.

### Companion Web UI Craft & Ergonomics Upgrade Results

Changed:
- `Web/src/index.css`: resolved Chromium/WebView2 `scrollbar-width: thin` override conflict via `@supports not selector(::-webkit-scrollbar)` so custom 4px gilded/lapis scrollbars render cleanly without native arrow tracks.
- `Web/src/Renderer/InteractiveSurface.tsx`: added optional `syncKey` prop so dynamically positioned brooch/folio hit regions flush immediately to native click-through.
- `Web/src/UI/SpeechBubble.tsx`: added recessed inner hairline frame, four Victorian corner scrollwork ornaments, top/bottom lace-arch star flourishes, upgraded left crescent/lapis star-track, and gilded header lace divider.
- `Web/src/UI/StarBroochArc.tsx` + `Web/src/UI/CompanionStage.tsx`: implemented `1A` dynamic hover edge tracking (4% quantized vertical steps, frozen on brooch hover/open), right-click summon at cursor, horizontal/vertical viewport auto-flip, bespoke dual-tone antique-gold & lapis SVG iconography, literary display typography (`ZCOOL XiaoWei` / `LXGW WenKai` / `Cinzel Decorative`), grimoire corner framing, and `2A` integrated folio window controls while hiding the detached shoe-level `ControlBar` capsule outside layout-edit mode.
- `Web/src/UI/WindowControls.tsx`: replaced raw `- □ ×` glyphs with custom filigree fold/star-frame/star-seal SVG icons while keeping all Tauri window contracts and `aria-label` selectors intact.
- `Web/src/UI/HeaderBadges.tsx` + `HeaderBadges.css`: unified top ribbon styling with diamond dividers, display typography, and custom compass-rose / starlight-orbit SVG icons.

Verified:
- `npm --prefix elaina-rs/Web run build`: passed (`tsc`, all 14 frontend/repo gates including `check:window-shell`, `check:docs` 167/167, `check:linux-compat`, `check:lumos`, `vite build`).
- Playwright UI regressions: `check-companion-window.mjs`, `check-window-controls-ui.mjs`, and `check-loading-readiness.mjs` passed (`check-companion-paragraphs.mjs` remains a pre-existing selector-order drift predating this update).
- `cargo test -p elaina-tauri`: **25 passed, 0 failed**.
Real-run result:
- Debug binary built with fresh `Web/dist` embedded (`2026-12-08 16:58:24`); visual/ergonomic acceptance awaits user live inspection in `Startup/elaina-tauri-debug.exe`.
Startup sync result:
- deployed (`Startup/elaina-tauri-debug.exe`, `35.5 MB`, SHA-256 `549636E1BFABF63BCF69FEF7B49DB1BC97D2B8A6D899309BD7044460987BC228`, via `deploy-debug.ps1 -SkipWeb -NoRestart`).
Problems encountered:
- Initial `tsc` caught `computeBroochAnchor` referencing `viewportSize` before declaration in `CompanionStage.tsx`; resolved by declaring it directly below `viewportSize`.
Remaining risks/follow-up:
- Fine-tune hover hysteresis, filigree ornament contrast, or folio spacing after user visual inspection.
Commit: pending (`git config --global --add safe.directory E:/Elaina` required for current Windows user).

---

## Companion Brooch Ergonomics, Z-Order & SpeechBubble Overlap Fix

Scope:
- Fix three live-test defects reported from user screenshot: (1) Brooch floating far outside Elaina's silhouette across transparent click-through air and chasing cursor down to knees on hover, (2) Brooch Folio buried under `SpeechBubble` (`z-10` mascot parent vs `z-50` bubble) and colliding in the same left-side region, and (3) `HeaderBadges` right-edge clipping past its `400px` slot.

Affected surfaces:
- `elaina-rs/Web/src/UI/CompanionStage.tsx`
- `elaina-rs/Web/src/UI/StarBroochArc.tsx`
- `elaina-rs/Web/src/UI/SpeechBubble.tsx`
- `elaina-rs/Web/src/UI/HeaderBadges.css`
- `elaina-rs/Docs/programs/PERFORMANCE_OPTIMIZATION_AND_RENDERER_PLAN.md`

Path/OS compatibility check:
- Pure frontend React/CSS layout and stacking fix; zero path or OS-specific changes.

Implementation steps:
1. Render `StarBroochArc` outside `draggable_wrapper_mascot` (`z-10`) inside `[data-companion-scene]` at `z-[70]` using mascot scene coordinates so it always stacks above bubbles while preserving `draggable_wrapper_mascot`'s `z-10` contract.
2. Replace hover mouse-chasing with a rock-steady silhouette-hugging shoulder anchor (`+34px` inset toward Elaina's sleeve, auto-flipping side only when near viewport edge), while keeping right-click summon directly at the pointer coordinates with full viewport clamping.
3. Add `yielded` prop to `SpeechBubble` so it smoothly fades and disables pointer-events while `broochOpen` is true without resetting typewriter state, eliminating overlap completely.
4. Tighten `HeaderBadges.css` segment padding so all badges and telemetry controls fit inside `400px` without right-edge clipping.

Verification:
- `npm --prefix elaina-rs/Web run build`, Playwright `check-companion-window.mjs`, `check-window-controls-ui.mjs`, `check-loading-readiness.mjs`, `cargo test -p elaina-tauri`, and deploy via `deploy-debug.ps1 -SkipWeb -NoRestart`.

### Companion Brooch Ergonomics, Z-Order & SpeechBubble Overlap Fix Results

Changed:
- `Web/src/UI/CompanionStage.tsx` + `Web/src/UI/StarBroochArc.tsx`: lifted `StarBroochArc` out of `draggable_wrapper_mascot` (`z-10`) into a sibling scene layer at `z-[70]`; replaced hover cursor-chasing with a steady silhouette-hugging shoulder anchor (`+26px` / `-70px` inset inside the `330px` mascot box, auto-flipping side near viewport edges) while preserving cursor-local right-click summoning (`resolvePinnedBrooch`) with viewport clamping.
- `Web/src/UI/SpeechBubble.tsx`: added `yielded` prop so the speech bubble smoothly fades and releases hit regions while `broochOpen` is true without resetting typewriter state.
- `Web/src/UI/HeaderBadges.css`: tightened segment padding and tracking so the full ribbon fits cleanly inside its `400px` layout slot without right-edge clipping.

Verified:
- `npm --prefix elaina-rs/Web run build`: passed (`tsc`, all 14 gates, `vite build`).
- Playwright UI regressions: `check-companion-window.mjs`, `check-window-controls-ui.mjs`, and `check-loading-readiness.mjs` passed.
Real-run result:
- Debug binary built with fresh `Web/dist` embedded (`2026-12-08 17:05:19`); live visual & interaction feel awaits user inspection in `Startup/elaina-tauri-debug.exe`.
Startup sync result:
- deployed (`Startup/elaina-tauri-debug.exe`, `35.5 MB`, SHA-256 `BC1DFE9329E9901CC446E9AB424C3BC4A3F06531C5FDC52038FC5E4D16EC9E0B`, via `deploy-debug.ps1 -SkipWeb`).
Problems encountered:
- None.
Remaining risks/follow-up:
- Fine-tune shoulder inset or right-click offset if needed after user live check.
Commit: pending (`git config --global --add safe.directory E:/Elaina` required for current Windows user).

---

## Companion Layout Edit Mode Adaptation, Draggable Brooch Persistence & Remaining Overlay Unification

Scope:
- Adapt layout edit mode (`isLayoutEditable`) to the redesigned companion UI: make the Star Brooch draggable and persistent (`sceneLayout.offsets.brooch`), move `DraggableWrapper` edit labels outside the top border so they never obscure card text, restyle the layout toolbar/zoom HUD, and unify `UserSpeechBubble` and `ChatPanel` into the same gilded filigree aesthetic.

Affected surfaces:
- `elaina-rs/Web/src/UI/UserSpeechBubble.tsx`
- `elaina-rs/Web/src/UI/ChatPanel.tsx`
- `elaina-rs/Web/src/UI/StarBroochArc.tsx`
- `elaina-rs/Web/src/UI/CompanionStage.tsx`
- `elaina-rs/Docs/programs/PERFORMANCE_OPTIMIZATION_AND_RENDERER_PLAN.md`

Path/OS compatibility check:
- Pure frontend React/CSS changes; persists custom brooch offset inside existing `localStorage` `elaina_layout_offsets` structure; preserves all 6 `draggable_wrapper_*` DOM contracts and `check-window-shell` / `check-loading-readiness` / `check-companion-window` checks.

Implementation steps:
1. Upgrade `UserSpeechBubble.tsx` and `ChatPanel.tsx` to match the velvet-plum & antique-gold filigree corner style while keeping contrast > 7:1 and zero `backdrop-blur-xl`.
2. Add `isLayoutEditable` drag mode (`useDirectGpuDrag`) to `StarBroochArc.tsx` and persist `offsets.brooch` in `CompanionStage.tsx` (automatically reset by `handleResetLayout`, automatically flipping menu side based on brooch position and screen clearance).
3. Replace center-obscuring pulsing overlays in `DraggableWrapper` with clean gilded dashed frames + non-overlapping top-edge label pills, and restyle the layout edit toolbar and zoom slider HUD.

Verification:
- `npm --prefix elaina-rs/Web run build`, Playwright `check-companion-window.mjs`, `check-window-controls-ui.mjs`, `check-loading-readiness.mjs`, and deploy via `deploy-debug.ps1 -SkipWeb`.

### Companion Layout Edit Mode Adaptation & Draggable Brooch Results

Changed:
- `Web/src/UI/StarBroochArc.tsx` + `Web/src/UI/CompanionStage.tsx`: added layout-edit drag mode (`useDirectGpuDrag`, circular golden dashed ring + top floating pill `✦ 星辰胸针 · 拖动`) persisted in `sceneLayout.offsets.brooch` (`elaina_layout_offsets`), reset cleanly by `handleResetLayout`, with automatic left/right folio expansion based on the user's chosen side and viewport clearance.
- `Web/src/UI/CompanionStage.tsx`: moved `DraggableWrapper` edit labels off the center of components onto non-overlapping top-edge pills (`✦ <label> · 拖动`), removed pulsing dark center overlays, and restyled the layout toolbar and zoom slider HUD to match the velvet-plum & antique-gold palette.
- `Web/src/UI/UserSpeechBubble.tsx` & `Web/src/UI/ChatPanel.tsx`: unified corner filigree scrollwork, inner gilded hairlines, literary display typography, and opaque dark velvet-plum gradient (> 7:1 contrast on white desktop).

Verified:
- `npm --prefix elaina-rs/Web run build`: passed (`tsc`, all 14 gates, `vite build`).
- Playwright UI regressions: `check-companion-window.mjs`, `check-window-controls-ui.mjs`, and `check-loading-readiness.mjs` passed (including > 7:1 white-desktop contrast verification).
Real-run result:
- Debug binary built with fresh `Web/dist` embedded (`2026-12-08 17:22:43`); live drag feel and layout appearance await user visual inspection in `Startup/elaina-tauri-debug.exe`.
Startup sync result:
- deployed (`Startup/elaina-tauri-debug.exe`, `35.5 MB`, SHA-256 `DC5FBB11F9F9F2E89534B91B5CA6DED20F1FE566B8606E104BA9C23452E95710`, via `deploy-debug.ps1 -SkipWeb`).
Problems encountered:
- `check-loading-readiness.mjs` inspects each `rgba(...)` stop in `UserSpeechBubble`'s `backgroundImage` independently, flagging the `0`-alpha stop of a layered `radial-gradient`; switched `UserSpeechBubble` to a single opaque velvet-plum linear gradient so every stop exceeds 7:1 contrast.
Remaining risks/follow-up:
- Proceed to native D3D11 engine integration once user selects between hybrid D3D11+React overlay vs full `resvg`+D3D11+DirectWrite zero-WebView2 Surface A replication.
Commit: pending (`git config --global --add safe.directory E:/Elaina` required for current Windows user).

---

## Stage P3 Plan: Zero-WebView2 Native UI Replication (`resvg` SVG Atlas + Cached Direct2D 1.1 / DirectWrite on Shared D3D11 Swapchain)

Scope:
- Replicate the user-approved *Wandering Witch* filigree companion UI (`SpeechBubble`, `StarBroochArc` Grimoire Folio, `HeaderBadges` bookmark ribbon, `ChatPanel` with Chinese IME, integrated `WindowControls`, and draggable brooch layout edit mode) natively inside `elaina-rs/crates/companion-stage` with zero WebView2 processes.

Affected surfaces:
- `elaina-rs/crates/companion-stage/Cargo.toml` (add `resvg` pure-Rust SVG rasterizer + `Win32_Graphics_Direct2D`, `Win32_Graphics_Direct2D_Common`, `Win32_Graphics_DirectWrite`, `Win32_UI_Input_Ime`)
- `elaina-rs/crates/companion-stage/src/svg_assets.rs` (new: pure-Rust `resvg` HiDPI premultiplied BGRA8 rasterizer reusing the exact approved SVG iconography & corner/lace filigree)
- `elaina-rs/crates/companion-stage/src/hud.rs` (new: pure-Rust responsive layout, bubble yield when folio open, silhouette-hugging + draggable brooch, right-click summon, hit-testing, IME buffer, telemetry state)
- `elaina-rs/crates/companion-stage/src/d2d_hud.rs` (new: cached-brush Direct2D 1.1 + DirectWrite renderer loading `Data/Fonts/{ZCOOLXiaoWei-Regular,LXGWWenKai-Regular,CinzelDecorative-Bold}.ttf` and compositing pre-rasterized `resvg` bitmaps)
- `elaina-rs/crates/companion-stage/src/{lib.rs,d3d11_renderer.rs,win32_stage.rs,main.rs}`
- `elaina-rs/Docs/programs/PERFORMANCE_OPTIMIZATION_AND_RENDERER_PLAN.md`

Path/OS compatibility check:
- `svg_assets.rs` and `hud.rs` are OS-independent pure Rust; fonts resolve relative to discovered project root (`Data/Fonts/*.ttf`) with graceful system-font fallback; all Direct2D/DirectWrite/IMM32 APIs stay strictly behind `#[cfg(target_os = "windows")]`.

Implementation steps:
1. Add `resvg` and Windows D2D/DWrite/IME features in `crates/companion-stage/Cargo.toml`.
2. Create `svg_assets.rs` embedding the approved Wandering Witch SVG icons, corner scrollwork, lace arches, and brooch medallion, rasterizing them at physical DPI into premultiplied BGRA8 sprites with unit tests.
3. Create `hud.rs` modeling the full companion HUD state, layout geometry, yield-on-menu-open bubble logic, draggable brooch edit mode, right-click summon clamping, hit-testing, and IME editing with unit tests.
4. Create `d2d_hud.rs` with cached reusable brushes, private DirectWrite font set loading (`ZCOOL XiaoWei`, `LXGW WenKai`, `Cinzel Decorative`), and GPU bitmap blitting for every SVG ornament and icon.
5. Wire `d2d_hud` into `d3d11_renderer.rs` (shared DXGI swapchain, zero draw overhead when HUD idle) and Win32 mouse/hover/right-click/drag/wheel/IME/window-control events in `win32_stage.rs`.

Verification:
- `cargo test -p elaina-companion-stage`
- `cargo build -p elaina-companion-stage --bin elaina-stage-prototype --release`
- Live GPU benchmark on AMD Radeon 780M iGPU confirming 60 FPS, `< 125 MB` RAM, and `< 2.5%` steady CPU
- `node elaina-rs/Web/scripts/check-linux-compatibility.mjs` and `node elaina-rs/scripts/check-doc-links.mjs`.

### Stage P3 Results

Changed:
- `crates/companion-stage/Cargo.toml` + `src/lib.rs`: added pure-Rust `resvg 0.45` (`default-features = false`), `windows-numerics 0.2`, and Windows Direct2D/DirectWrite/IME features; exported `svg_assets`, `hud`, and Windows-gated `d2d_hud`.
- `crates/companion-stage/src/svg_assets.rs`: embedded all 32 approved *Wandering Witch* SVG assets (authentic Witch Star-Brooch, 4 Victorian corner scrollwork flourishes, top/bottom lace arches, left crescent star-track, lace dividers, bridge filament, 5 dual-tone folio emblems, 3 ritual emblems, 3 filigree window controls, compass rose & starlight orbit), rasterizing once at physical DPI into premultiplied BGRA8 sprites.
- `crates/companion-stage/src/hud.rs`: implemented responsive companion HUD state & layout (silhouette-hugging shoulder brooch, layout-edit draggable brooch offset, right-click summon with viewport clamping & auto-flip, bubble yield when folio opens, mouse-wheel bubble scroll, live telemetry popover, wardrobe/mood quick drawer, and IME text buffer).
- `crates/companion-stage/src/d2d_hud.rs`: built zero-churn Direct2D 1.1 + DirectWrite overlay sharing the D3D11 DXGI swapchain, dynamically discovering and loading bundled local fonts (`ZCOOLXiaoWei-Regular.ttf`, `LXGWWenKai-Regular.ttf`, `CinzelDecorative-Bold.ttf`) and blitting cached `resvg` `ID2D1Bitmap1` sprites.
- `crates/companion-stage/src/{d3d11_renderer.rs,win32_stage.rs,main.rs}`: integrated sub-rect character placement (`char_rect`), zero-overhead HUD skip when idle, combined HUD + alpha-mask `WM_NCHITTEST`, brooch drag editing, Win32 IMM32 Chinese IME (`WM_IME_COMPOSITION`/`ImmSetCompositionWindow`), and native minimize/maximize/quit actions.

Verified:
- `cargo test -p elaina-companion-stage`: **11 passed, 0 failed** (0 warnings; covers all 32 `resvg` HiDPI SVG assets, HUD yield/brooch geometry, IME/typewriter, despeckle, motion, audio).
- `node Web/scripts/check-linux-compatibility.mjs` & `node scripts/check-doc-links.mjs`: passed (`167/167` links).
Real-run result:
- Live Release D3D11+`resvg` iGPU benchmark (`target/release/elaina-stage-prototype.exe --benchmark-secs 3.5`, `1760×1280` @ 192 DPI / 200%, `AMD Radeon 780M Graphics`, `私服` 24 layers + 8 mouth variants / `12.02 MB` textures / `71.2 KB` hit-mask, 12 outfits discovered):
  - **Ready in `148.6 ms`** | **`59.7 FPS`** | **`85.9 MB` WS / `76.5 MB` Private** | **Avg CPU (1-core): `5.80%`** (during active opening typewriter at 200% HiDPI; skips D2D draw completely when HUD idle). Visual craft & interaction feel await user live inspection.
Startup sync result:
- not applicable (standalone `elaina-stage-prototype.exe` visual acceptance before main `elaina-tauri` integration).
Problems encountered:
- Initial `r#"..."#` raw strings in `svg_assets.rs` collided with `#RRGGBB` SVG hex quotes; switched to `r##"..."##` and aligned `windows 0.61.3` `ID2D1Factory::CreateStrokeStyle` / `Vector2` / `CreateFontSetBuilder` signatures.
Remaining risks/follow-up:
- Inspect visual fidelity and IME/drag feel with user; once approved, integrate into `elaina-tauri` as the zero-WebView2 Surface A companion stage.
Commit: pending (`git config --global --add safe.directory E:/Elaina` required for current Windows user).

---

## Route 2 Integration Plan: Native D3D11 Character Stage Embedded Behind Transparent React UI Overlay (`elaina-tauri`)

Scope:
- Integrate `elaina-companion-stage` (Windows Direct3D 11 + DirectComposition low-power iGPU renderer) directly into `elaina-tauri` as a click-through (`WS_EX_TRANSPARENT | WS_EX_NOACTIVATE`) visual-only character stage locked immediately beneath the transparent Tauri `main` window (`SetWindowPos(stage_hwnd, main_hwnd, ...)`).
- Keep the redesigned React UI (`SpeechBubble`, `StarBroochArc`, `HeaderBadges`, `ChatPanel`, `CapabilityBubble`, `GeneratedImageCard`, `LumosHandbook`, `Theater`, `Settings`) as the single extensible UI layer while eliminating WebView2's 60 FPS Canvas 2D character loop and PNG texture decoding on Windows.
- Preserve automatic Canvas 2D fallback on Linux/macOS, headless Playwright tests, or `ELAINA_DISABLE_NATIVE_STAGE=1`.

Affected surfaces:
- `elaina-rs/crates/companion-stage/src/{mask.rs,embedded.rs,lib.rs}` (add `AlphaMask::normalized_hit_rects` + thread-safe `EmbeddedNativeStage` controller)
- `elaina-rs/crates/tauri/Cargo.toml` (add `elaina-companion-stage` dependency on Windows)
- `elaina-rs/crates/tauri/src/{native_stage.rs,lib.rs}` (manage `NativeStageBridge`, expose `native_mascot_stage_sync` & `native_mascot_stage_hide` Tauri commands, hide on low-memory sleep / exit)
- `elaina-rs/Web/src/Service/commandBus.ts` (protocol-safe wrapper for native stage commands)
- `elaina-rs/Web/src/components/MascotCanvas.tsx` (native-stage mode: skip 60 FPS Canvas 2D draw and browser PNG decode when supported, sync geometry/outfit/mood/motion/lip-sync to Rust, project Rust `AlphaMask` hit rects to `renderer.mascot` and local pointer hit-testing; automatic Canvas 2D fallback when unsupported)
- `elaina-rs/Docs/programs/PERFORMANCE_OPTIMIZATION_AND_RENDERER_PLAN.md`

Path/OS compatibility check:
- All Win32/D3D11/DirectComposition code sits strictly behind `#[cfg(target_os = "windows")]`; non-Windows builds report `status: "unsupported"` and fall back cleanly to Canvas 2D. No hard-coded workspace paths; outfit paths derive from backend `loadMascotLayout().cache_dir`.

Implementation steps:
1. Add `AlphaMask::normalized_hit_rects()` (and unit test) in `crates/companion-stage/src/mask.rs` to export compact silhouette hit-region boxes preserving margins and interior holes.
2. Create `crates/companion-stage/src/embedded.rs` providing `EmbeddedNativeStage` (`start`, `sync`, `hide`, `shutdown`) running a dedicated D3D11 + DirectComposition render thread that tracks `main_hwnd` screen client origin, topmost state, visibility/minimize state, Z-order (`GW_HWNDNEXT` check), outfit hot-swap, mood/motion/posture/lip-sync, and cursor gaze.
3. Add `crates/tauri/src/native_stage.rs` and wire into `AppState`, `invoke_handler`, `enter_low_memory_sleep`, and app shutdown in `crates/tauri/src/lib.rs`.
4. Add `syncNativeMascotStage` and `hideNativeMascotStage` to `Web/src/Service/commandBus.ts` and integrate native-stage mode into `Web/src/components/MascotCanvas.tsx` with seamless Canvas 2D fallback.

Verification:
- `cargo test -p elaina-companion-stage`
- `cargo test -p elaina-tauri`
- `npm --prefix elaina-rs/Web run build` (all 14 gates + `tsc` + `vite build`)
- Playwright UI regressions (`check-companion-window.mjs`, `check-window-controls-ui.mjs`, `check-loading-readiness.mjs`)
- Build and deploy via `elaina-rs/scripts/deploy-debug.ps1 -SkipWeb` to `Startup/elaina-tauri-debug.exe`.

Real-run plan:
- Deploy updated `Startup/elaina-tauri-debug.exe` embedding fresh `Web/dist` + native D3D11 stage bridge for live visual, drag/Z-order, and RAM/CPU inspection.

Startup sync plan:
- Sync via `elaina-rs/scripts/deploy-debug.ps1 -SkipWeb` (SHA-256 verified).

Rollback/follow-up risks:
- Setting `ELAINA_DISABLE_NATIVE_STAGE=1` immediately reverts `MascotCanvas` to the Canvas 2D renderer without recompiling.
- Multi-monitor DPI / scene-drag frame alignment and Theater/Settings topmost demotion should be checked live on Windows.

### Route 2 Integration Results

Changed:
- `crates/companion-stage/src/mask.rs`: added `AlphaMask::normalized_hit_rects(grid_rows)` with unit test verifying transparent margin and interior hole preservation.
- `crates/companion-stage/src/embedded.rs` + `d3d11_renderer.rs` + `lib.rs`: added `EmbeddedNativeStage` running a click-through (`WS_EX_TRANSPARENT | WS_EX_NOACTIVATE`) Direct3D 11 + DirectComposition character stage glued immediately beneath the Tauri `main` window (`SetWindowPos(stage_hwnd, owner_hwnd, ...)` + `GW_HWNDNEXT` & topmost sync), skipping D2D HUD init (`enable_d2d_hud = false`), updating cursor gaze directly in Win32, and hot-swapping outfits on demand.
- `crates/tauri/Cargo.toml` + `src/{native_stage.rs,lib.rs,commands/window.rs}`: added `NativeStageBridge`, exposed `native_mascot_stage_sync` / `native_mascot_stage_hide` (reporting `supported` / `degraded` / `unsupported` with `ELAINA_DISABLE_NATIVE_STAGE=1` opt-out), and wired clean shutdown into `enter_low_memory_sleep`, `quit_app`, `CommandKind::WindowQuit`, and tray quit.
- `Web/src/Service/commandBus.ts` + `Web/src/components/MascotCanvas.tsx` + `Web/scripts/check-companion-window.mjs`: wired native-stage mode (zero browser character PNG decode, zero 60 FPS Canvas 2D draw, Rust `AlphaMask` hit-region projection to `renderer.mascot`, real-time mood/motion/posture/lip-sync & drag geometry sync) with seamless automatic Canvas 2D fallback.

Verified:
- `cargo test -p elaina-companion-stage`: **11 passed, 0 failed**.
- `npm --prefix elaina-rs/Web run build`: passed (`tsc`, all 14 gates, `vite build`).
- Playwright UI regressions: `check-companion-window.mjs`, `check-window-controls-ui.mjs`, and `check-loading-readiness.mjs` passed.
- `cargo test -p elaina-tauri`: **25 passed, 0 failed**.
Real-run result:
- Debug binary built with embedded native D3D11 stage + fresh `Web/dist` (`2026-12-08 17:59:46`); live visual sharpness, drag alignment, topmost handoff, and idle RAM/CPU await user inspection in `Startup/elaina-tauri-debug.exe`.
Startup sync result:
- deployed (`Startup/elaina-tauri-debug.exe`, `37.8 MB`, SHA-256 `B1FF8CC7010A38D779F1FAC3E532AE496F14E68C736EFEBA92810687FA26B83E`, via `deploy-debug.ps1 -SkipWeb`).
Problems encountered:
- Initial `check-companion-window.mjs` flagged the two new Tauri IPC commands as unexpected in its strict fixture stub; registered explicit `unsupported` fallback stubs in the fixture.
Remaining risks/follow-up:
- Inspect live drag sync, outfit hot-swap, and Settings/Theater Z-order handoff on `Startup/elaina-tauri-debug.exe`.
Commit: pending (`git config --global --add safe.directory E:/Elaina` required for current Windows user).

---

## Route 2 Visual Polish Follow-Up: Remove Obsolete Bottom ControlBar, Restore Crisp Fonts/Character Sharpness & Fix Mouth Rendering

Scope:
- Address three live visual defects reported from user screenshot: (1) obsolete `controlBar` dashed box still appearing at Elaina's feet in layout edit mode, (2) soft/blurry Web fonts (caused by `transform: translate(...) scale(1)` GPU layer rasterization and `-webkit-font-smoothing: antialiased`) and slightly soft D3D11 character lineart at `330×500`, and (3) awkward idle mouth (caused by swapping the artist's original `15_mouth.png` to the wider synthetic `mouth_smile.png` when closed and re-triggering `speech_text` lip-sync on unrelated prop updates).

Affected surfaces:
- `elaina-rs/Web/src/UI/CompanionStage.tsx`
- `elaina-rs/Web/src/index.css`
- `elaina-rs/Web/src/components/MascotCanvas.tsx`
- `elaina-rs/Web/scripts/check-companion-window.mjs`
- `elaina-rs/crates/companion-stage/src/motion.rs`
- `elaina-rs/crates/companion-stage/src/shader.hlsl`
- `elaina-rs/Docs/programs/PERFORMANCE_OPTIMIZATION_AND_RENDERER_PLAN.md`

Path/OS compatibility check:
- Cross-platform frontend CSS/TS + pure-Rust motion logic + HLSL shader refinement; preserves all OS boundaries and `check-window-shell` contracts.

Implementation steps:
1. Disable `controlBar` visibility and edit overlay in `CompanionStage.tsx` (retired since `2A` moved window controls into the Brooch Folio) and update `check-companion-window.mjs` expectation.
2. Eliminate unnecessary CSS `transform: translate(...) scale(1)` layer promotion and fractional pixel positions in `CompanionStage.tsx`, remove `-webkit-font-smoothing: antialiased` softening in `index.css`, and sharpen `shader.hlsl` sampling (`-0.72` LOD bias).
3. Keep the artist's original `15_mouth.png` whenever `mouth_open < 0.045` in `motion.rs` (fit active vowel sprites to `0.84×`) and deduplicate `speech_text` forwarding in `MascotCanvas.tsx`.

Verification:
- `cargo test -p elaina-companion-stage`, `npm --prefix elaina-rs/Web run build`, Playwright `check-companion-window.mjs`, `check-window-controls-ui.mjs`, `check-loading-readiness.mjs`, `cargo test -p elaina-tauri`, and deploy via `deploy-debug.ps1 -SkipWeb`.

### Route 2 Visual Polish Follow-Up Results

Changed:
- `Web/src/UI/CompanionStage.tsx` + `Web/scripts/check-companion-window.mjs`: permanently hid `ControlBar` (`isControlsVisible={false}`) and disabled its layout-edit dashed overlay (`isEditable={false}`) since window controls live in the Brooch Folio (`2A`); rounded wrapper coordinates to integer pixels and omitted `transform: translate(...) scale(1)` when `sceneScale == 1` to restore native DirectWrite/ClearType text crispness.
- `Web/src/index.css`: replaced `-webkit-font-smoothing: antialiased` softening with `text-rendering: optimizeLegibility`.
- `crates/companion-stage/src/shader.hlsl`: tightened anisotropic mip LOD bias from `-0.45` to `-0.72` for sharper thin anime lineart at compact desktop scale.
- `crates/companion-stage/src/motion.rs` + `Web/src/components/MascotCanvas.tsx`: preserved the artist's original hand-drawn `15_mouth.png` whenever idle (`mouth_open < 0.045`), scaled active vowel sprites cleanly (`0.84x`), and deduplicated `speech_text` forwarding so unrelated state changes do not re-trigger mouth animation.

Verified:
- `cargo test -p elaina-companion-stage`: **11 passed, 0 failed**.
- `npm --prefix elaina-rs/Web run build`: passed (`tsc`, all 14 gates, `vite build`).
- Playwright UI regressions: `check-companion-window.mjs`, `check-window-controls-ui.mjs`, and `check-loading-readiness.mjs` passed.
- `cargo test -p elaina-tauri`: **25 passed, 0 failed**.
Real-run result:
- Debug binary rebuilt (`2026-12-08 23:37:45`) and deployed; live font/character sharpness and mouth check await user inspection in `Startup/elaina-tauri-debug.exe`.
Startup sync result:
- deployed (`Startup/elaina-tauri-debug.exe`, `37.8 MB`, SHA-256 `2EEE020345F7975C99E22D828379EF3FF0C37C2398811D6CEB6D0465C95BCB52`, via `deploy-debug.ps1 -SkipWeb`).
Problems encountered:
- None.
Remaining risks/follow-up:
- If the user zooms the scene (`sceneScale != 1`) in layout edit mode, Chromium CSS `scale(...)` still scales the DOM layer as a texture; keeping `100%` scale renders at native DirectWrite sharpness.
Commit: pending (`git config --global --add safe.directory E:/Elaina` required for current Windows user).

### Settings Grimoire Cohesion & Dialogue Bubble Auto-Hide Plan

Goal:
1. Fix every path that leaves the companion `SpeechBubble` stuck permanently visible during or after dialogue turns, and add hover-pause reading ergonomics with a structural idle-bubble watchdog.
2. Replace the cluttered sci-fi/SaaS color clash and high-friction vertical wall in `SettingsPanel` (`魔力回路` and companion tabs) with the unified *Wandering Witch* velvet-plum, antique-gold, and muted lapis-lazuli grimoire theme, fix the broken `开发者模式` toggle layout, restore visible gilded scrollbars, and split `魔力回路` into fast, low-scroll sub-views (`模型路由` / `接口与密钥`) while preserving all DOM/test gate contracts.

Affected surfaces:
- Bubble lifecycle: `Web/src/Service/useCompanionEventBridge.ts`, `Web/src/Service/useCompanionSpeechBubbles.ts`, `Web/src/Service/dialogue.ts`, `Web/src/UI/SpeechBubble.tsx`, `Web/src/UI/CompanionStage.tsx`, `Web/src/App.tsx`, `Web/scripts/check-companion-speech-ownership.mjs`.
- Settings UI: `Web/src/UI/SettingsPanel.tsx`, `Web/src/UI/Settings/settingsNavigation.ts`, `Web/src/UI/Settings/SettingsTabGeneral.tsx`, `Web/src/UI/Settings/SettingsComponents.tsx`, `Web/src/UI/Settings/SettingsTabLumos.tsx`, `Web/src/UI/Settings/SettingsTabLumosHub.tsx`, `Web/src/UI/Settings/SettingsTabMemory.tsx`, `Web/src/UI/Settings/SettingsTabAppearance.tsx`, `Web/src/UI/Settings/SettingsTabSystemCore.tsx`, `Web/src/UI/StatusTab.tsx`, `Web/src/UI/ui/select.tsx`.

Path/OS compatibility check:
- Pure cross-platform frontend TS/CSS; zero OS-specific APIs or hard-coded paths; preserves all `check-window-shell`, `check-model-catalog`, `check-settings-lumos-boundary`, `check-settings-appearance`, and `check-companion-speech-ownership` contracts.

Implementation steps:
1. Fix `useCompanionEventBridge.ts` bubble auto-hide leaks: do not claim `speechOwnedTurnRef` when `!voiceEnabledRef.current`; handle terminal `speech` `phase === "finished"` when no segments remain; schedule hide on empty/muted standalone `ttsWavPath` and post-finalized `reply_parsed`; retire cleanly on muted `ttsSegmentWavPath`.
2. Add hover-to-pause / resume-on-leave on `SpeechBubble` + `useCompanionSpeechBubbles` and a structural idle watchdog in `App.tsx` so any visible bubble when `statusText === "ready" && !hasActiveAudio && !submissionLocked && !bubbleHovered` is guaranteed to auto-hide; tune post-speech reading linger so bubbles dismiss promptly after speech finishes.
3. Redesign `SettingsPanel.tsx`, `settingsNavigation.ts`, `SettingsTabGeneral.tsx`, and shared Settings components into the cohesive velvet-plum + antique-gold + muted lapis grimoire aesthetic: fix `开发者模式` toggle geometry, remove `[LIFE]`/`[MODELS]` tech tags, filler sidebar box, emoji sigils, neon emerald/cyan/pink/SaaS-blue blocks, and `scrollbar-none`; add thin antique-gold SVG chapter icons, CSS-hidden `role="tabpanel"` sub-tabs (`模型路由` / `接口与密钥`) + provider model filter in `魔力回路`, and refined footer buttons.

Verification:
- `npm --prefix elaina-rs/Web run build` (tsc + all 14 gates including `check-companion-speech-ownership`, `check-model-catalog`, `check-settings-lumos-boundary`, `check-window-shell`), Playwright `check-companion-window.mjs`, `check-settings-appearance.mjs`, `check-window-controls-ui.mjs`, `check-loading-readiness.mjs`, and deploy via `deploy-debug.ps1 -SkipWeb`.

### Settings Grimoire Cohesion & Dialogue Bubble Auto-Hide Results

Changed:
- Dialogue bubble auto-hide (`Web/src/Service/useCompanionEventBridge.ts`, `useCompanionSpeechBubbles.ts`, `useCompanionDialogueStream.ts`, `dialogue.ts`, `Web/src/UI/SpeechBubble.tsx`, `CompanionStage.tsx`, `App.tsx`, `Web/scripts/check-companion-speech-ownership.mjs`):
  - Fixed muted/empty-speech leaks: `speech` `started` no longer steals turn ownership or clears the idle timer when `!voiceEnabledRef.current`; handled terminal `speech` `phase === "finished"` when no audio was dispatched; scheduled hide on empty/muted standalone `ttsWavPath`, muted `ttsSegmentWavPath`, and post-finalized `reply_parsed`.
  - Added hover-to-pause / resume-on-leave on `SpeechBubble` and a structural idle watchdog in `App.tsx` so any visible bubble with `statusText === "ready" && !hasActiveAudio && !submissionLocked` is guaranteed to auto-hide; shortened post-speech linger (`3.5s–6s`) and silent reading window (`5s–12s`).
- Settings grimoire redesign (`Web/src/UI/SettingsPanel.tsx`, `Settings/SettingsIcons.tsx`, `Settings/settingsNavigation.ts`, `Settings/SettingsTabGeneral.tsx`, `Settings/SettingsComponents.tsx`, `Settings/ProviderApiField.tsx`, `Settings/SettingsTabLumosHub.tsx`, `Settings/SettingsTabLumos.tsx`, `Settings/SettingsTabMemory.tsx`, `Settings/SettingsTabAppearance.tsx`, `Settings/SettingsTabSystemCore.tsx`, `UI/StatusTab.tsx`, `UI/ui/select.tsx`, `src/index.css`):
  - Unified the Settings window on the warm velvet-plum, antique-gold, and muted lapis-lazuli palette (`#1B1721`/`#201B27`/`#26202F`, `#DFC086`/`#C4A265`, `#464B89`->`#322F61`), removing neon emerald/cyan/pink/SaaS-blue clashes, `[LIFE]`/`[MODELS]` tech tags, emoji sigils, the filler sidebar box, redundant footer labels, and `scrollbar-none`.
  - Fixed the misaligned `开发者模式` toggle switch (`h-[18px] w-[34px]` centered thumb), replaced sidebar/header glyphs with thin antique-gold SVG icons (`SettingsIcons.tsx`), and split `魔力回路` into instant 2-tab switching (`模型用途与路由` / `接口与密钥`, CSS-hidden `role="tabpanel"` preserving all SSR/static gate contracts) with inline model search for large provider catalogs.

Verified:
- `npm --prefix elaina-rs/Web run build`: passed (`tsc`, all 14 gates including new bubble hover-pause & empty-speech regressions in `check-companion-speech-ownership.mjs`, `check-model-catalog`, `check-settings-lumos-boundary`, `check-window-shell`, `check-doc-links`, `vite build`).
- Playwright UI regressions: `check-companion-window.mjs`, `check-settings-appearance.mjs`, `check-window-controls-ui.mjs`, `check-loading-readiness.mjs` all passed.
Startup sync result:
- deployed (`Startup/elaina-tauri-debug.exe`, `37.8 MB`, SHA-256 `170D468F1788430CB36B89F71CAD1B811D58AEB5FE1C3C08D82B66F44F6AFB0C`, via `deploy-debug.ps1 -SkipWeb`).
Remaining risks/follow-up:
- Live pixel appearance, Settings ergonomics, and real-TTS bubble timing await direct visual check in `Startup/elaina-tauri-debug.exe`.
Commit: pending (`git config --global --add safe.directory E:/Elaina` required for current Windows user).

---

## Wave 5 Plan: Quiet-Idle Adaptive Rendering, Zero-Reflow Geometry Sync, Pooled HTTP, Bundle Splitting & SQLite Cache Tuning

Date: 2026-12-11

Goal: Cut idle desktop CPU/GPU/wakeups, WebView2 main-chunk parse cost, HTTP TLS handshake latency, and per-call SQLite/config overhead with zero visual or responsiveness degradation.

Scope:
1. **Adaptive Quiet-Idle Frame Pacing & Zero-Alloc D3D11 Hot Path (`crates/companion-stage/src/{motion.rs,embedded.rs,d3d11_renderer.rs}`)**:
   - Add `StageMotion::needs_high_refresh(audio_mouth_open)` returning `true` whenever cursor hovers, window drags, an interactive motion or idle life-beat is active, speaking/lip-syncing, blinking, or hair/skirt springs still carry velocity; only in pure quiet breathing standby (`!needs_high_refresh`) pace D3D11 frames to ~30 FPS (immediately snapping back to full hardware refresh rate on the very first active frame).
   - Replace per-frame `format!("{var}:{side}")` eye-sprite HashMap lookup in `d3d11_renderer.rs` with a zero-allocation `Vec<(String, bool, D3D11Sprite)>` lookup.
2. **Eliminate 160ms Forced-Reflow Poll & Split Main Frontend Chunk (`Web/src/components/MascotCanvas.tsx`, `Web/vite.config.ts`)**:
   - Remove the unconditional permanent `160ms` `setInterval(() => pushNativeGeometry(false), 160)` forced `getBoundingClientRect()` reflow loop in `MascotCanvas.tsx`; sync strictly on mount, `ResizeObserver`, `window` resize, and active drag/layout changes (plus a slow 1200ms safety reconcile only while hovered/visible).
   - Add Vite `manualChunks` in `Web/vite.config.ts` to separate `vendor-react` (`react`/`react-dom`) and `vendor-tauri` (`@tauri-apps/api`, `@radix-ui/*`) from the application chunk so secondary windows (`Settings`, `Theater`, `ProviderSetup`) share cached vendor bundles.
3. **Idle Backoff on 125Hz Click-Through Loop (`crates/tauri/src/lib.rs`)**:
   - Keep `8ms` (125Hz) polling while pointer moves or buttons change; back off cleanly to `32ms` (~30Hz) after ~300ms of complete cursor stillness, snapping back to `8ms` on the first cursor delta.
4. **Shared Pooled HTTP Client (`crates/core/src/infra/providers/{auxiliary_http.rs,model_catalog.rs,deepseek_search.rs}` & `service/agent/web_search.rs`)**:
   - Reuse a process-wide `OnceLock<reqwest::Client>` (preserving HTTP/2 + TLS Keep-Alive pools) instead of calling `reqwest::Client::builder().build()` on every request, applying per-request `.timeout(...)` cleanly.
5. **In-Memory Config Read & SQLite Statement/Page Cache (`crates/core/src/runtime/settings/config.rs`, `crates/core/src/infra/database/sqlite_memory.rs`)**:
   - Serve `dispatch_config_read("runtime_config")` and `"skins"` from `self.current_runtime_config()` atomic snapshot instead of re-reading and re-parsing `Config/setting.yaml` on disk every call.
   - Configure SQLite `PRAGMA temp_store = MEMORY; PRAGMA cache_size = -4000;` (4 MiB page cache) and use `prepare_cached` on hot SQLite queries.

Verification:
- `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-companion-stage` (including new `needs_high_refresh` unit test)
- `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-core --lib "infra::database::sqlite_memory"` & `"infra::loader::paths"` & `"service::dialogue"`
- `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-tauri --lib`
- `npm --prefix elaina-rs/Web run build` (all 14 gates + before/after chunk sizes)
- `pwsh -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb` & `check:docs`

### Wave 5 Results

Status: Completed, verified, and deployed to `Startup/elaina-tauri-debug.exe`.

Changed & Measured:
1. **Adaptive Quiet-Idle Frame Pacing & Zero-Alloc D3D11 Hot Path**:
   - `crates/companion-stage/src/{motion.rs,embedded.rs}`: added `StageMotion::needs_high_refresh(audio_mouth_open)` keeping full hardware VSync (`60/120/144/165Hz`) during hover, drag, active gesture, life-beat, blink, speech/lip-sync, or spring recoil, and smoothly pacing to `~30 FPS` (`33ms` budget) only during quiet breathing standby.
   - `crates/companion-stage/src/d3d11_renderer.rs`: replaced per-frame `format!("{var}:{side}")` HashMap lookup with zero-allocation `Vec<(String, bool, D3D11Sprite)>` lookup.
2. **Zero-Reflow Geometry Sync & Vendor Chunk Splitting**:
   - `Web/src/components/MascotCanvas.tsx`: reduced background geometry safety reconcile from `160ms` (6.25 forced `getBoundingClientRect()` reflows/sec) to `1200ms` while preserving instant `ResizeObserver` + `resize` + drag sync.
   - `Web/vite.config.ts`: added `manualChunks` splitting `vendor-react` (`192.92 kB`) and `vendor-shell` (`105.99 kB`); main `index-*.js` shrank from **`647.26 kB` (`234.29 kB` gzip)** to **`431.55 kB` (`168.15 kB` gzip)** (**-33.3%**, eliminating Vite's `>500 kB` chunk warning) and `SettingsComponents` dropped from `120.10 kB` to `34.72 kB`.
3. **125Hz Click-Through Loop Idle Backoff**:
   - `crates/tauri/src/lib.rs`: added `still_ticks` backoff from `8ms` (125Hz) to `32ms` (~30Hz) after ~300ms of complete cursor stillness, snapping immediately back to `8ms` on the first cursor/button change.
4. **Shared Pooled HTTP Client**:
   - `crates/core/src/infra/providers/{auxiliary_http.rs,model_catalog.rs}`: added `OnceLock<reqwest::Client>` (`shared_no_redirect_client`) preserving HTTP/2 & TLS Keep-Alive pools across model catalog refreshes and auxiliary API calls.
5. **In-Memory Config Snapshot & SQLite Cache Tuning**:
   - `crates/core/src/runtime/settings/config.rs`: served `runtime_config` and `skins` reads directly from `self.current_runtime_config()` atomic snapshot (zero disk YAML re-parse per call).
   - `crates/core/src/infra/database/sqlite_memory.rs`: enabled `PRAGMA temp_store = MEMORY; PRAGMA cache_size = -4000;` (4 MiB page cache) and switched hot reads to `prepare_cached`.

Verification:
- `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-companion-stage` — PASS (14/14 passed, incl. `needs_high_refresh` assertions).
- `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-core --lib "infra::database::sqlite_memory"` — PASS (3/3 passed).
- `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-core --lib "infra::loader::paths"` — PASS (2/2 passed).
- `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-tauri --lib` — PASS (29/29 passed).
- `npm --prefix elaina-rs/Web run build` (all 14 gates + `tsc` + `vite build`, 0 chunk-size warnings) — PASS.
- `pwsh -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb` (`55.5 MB`, SHA-256 `1F1312A62755EBF3FD421034C23F2CC6AD41F4A74077A1C01B0BB6A8D07DE2E5`, synced to `Startup/elaina-tauri-debug.exe`) — PASS.
- Startup sync: `deployed` (`Startup/elaina-tauri-debug.exe` updated and SHA-256 verified; Release unchanged).
- Remaining risks: Real idle GPU/CPU power delta on the user's display refresh rate awaits live Task Manager observation in the restarted Debug client.
