# Wandering Witch UI & Zero-Latency Shell Plan

## Goal

Implement the 3-phase Wandering Witch ("Majo no Tabitabi") aesthetic overhaul and desktop shell latency refactoring across `crates/tauri` and `Web/src`:

1. **Phase 1 — Latency & Shell Surgery**:
   - Upgrade Windows click-through cursor polling from unconditional `35 ms` to `8 ms` (`120 Hz`) with stationary idle skip, periodic safety refresh ticks, and velocity-weighted `<= 28 px` pre-wake hit projection.
   - Replace `powershell.exe` spawning in `collect_system_stats_windows()` with native Win32 APIs (`GetSystemTimes`, `GlobalMemoryStatusEx`, `CreateToolhelp32Snapshot` + `K32GetProcessMemoryInfo`, plus direct non-PowerShell `nvidia-smi` fallback with `CREATE_NO_WINDOW`).
   - Add Windows DWM cloaking (`DWMWA_CLOAK` + `hide()`) in `WindowManager` for recyclable secondary windows (`theater`) while preserving terminal destruction in `close_all_windows()` / low-memory sleep and keeping `settings` close lifecycle intact.
   - Refactor `DraggableWrapper` in `CompanionStage.tsx` via `useDirectGpuDrag.ts` so `pointermove` applies imperative GPU `translate3d` transforms without per-frame React state updates or `localStorage` writes, committing once on `pointerup`.

2. **Phase 2 — Official Wandering Witch 65:20:10:5 Tokens & Diegetic Desktop Overlay**:
   - Update `Web/src/index.css` `@theme` and `:root` tokens to Linen Parchment (`#F5F0E8`), Warm Obsidian Robe (`#231F27` / `#1E1A22`), Ashen Silver (`#C8C4CE`), Walnut Ink (`#261F1D`), Antique Brooch Gold (`#C4A265` / `#DFC086`), Starlight Mauve (`#8E526B`), Crimson Ribbon (`#9E3B49`), and Ruri-iro Focus (`#3B66B8` / `#7CC2F0`).
   - Fix `--font-sans` vs `--font-serif` binding so UI chrome uses geometric sans and dialogue/diary prose uses literary serif, keeping all fonts offline/bundled.
   - Overhaul desktop overlay chrome (`SpeechBubble.tsx`, `UserSpeechBubble.tsx`, `MicroThoughtBubble.tsx`, `ChatPanel.tsx`, `ControlBar.tsx`, `WindowControls.tsx`, `HeaderBadges.css`) without heavy `backdrop-blur-xl` on transparent desktop overlay surfaces, and add `StarBroochArc.tsx` shoulder-mounted radial quick-action menu inside `CompanionStage.tsx`.

3. **Phase 3 — Grimoire Spread & Theater/Settings Visual Cohesion + Gate**:
   - Overhaul `LumosHandbook.css` and `LumosHandbook.tsx` to the warm parchment Grimoire spread with left spine trunk quick controls (privacy wax seal & direct Settings entry) while preserving `check:settings-boundary` ownership.
   - Harmonize `TheaterWindow.tsx` (double-gold passe-partout framing, warm parchment & obsidian contrast, cloak-friendly close via `commandBus.closeWindow("theater")`) and `SettingsPanel.tsx` / `UI/ui/Select.tsx` (Warm Obsidian Robe + Antique Gold + Crimson Ribbon without native `<select>` elements).
   - Add `Web/scripts/check-wandering-witch-ui.mjs` verification script.

4. **Visual Fidelity Revision (Dark Twilight Obsidian + Frameless Eyecatch Alignment)**:
   - Align Theater (`BackdropStage.tsx`, `TheaterWindow.tsx`) from sterile light beige to dark twilight obsidian vignette + floating hearth embers + double-gold `passe-partout` border + grounded larger character stage + transparent dark header pills.
   - Align Desktop Companion Overlay (`SpeechBubble.tsx`, `ChatPanel.tsx`, `StarBroochArc.tsx`, `ControlBar.tsx`, `WindowControls.tsx`, `HeaderBadges.css`, `UserSpeechBubble.tsx`, `MicroThoughtBubble.tsx`, `CompanionStage.tsx`) to the dark obsidian frameless Eyecatch scrim + crescent star filigree SVG + Quill lozenge whisper line + authentic star-brooch medallion SVG with astrolabe arc.
   - Frame `LumosHandbook.css` with warm dark leather cover borders and center gutter depth.

5. **Runtime Polish & Performance Fix (Zero Duplicate Companion, True Hover-Only Chrome, 120Hz Lock-Free Client Rect, Theater FPS)**:
   - Replace per-tick Tauri main-thread `inner_position()` / `inner_size()` calls in `crates/tauri/src/lib.rs` with lock-free Win32 `GetClientRect` + `ClientToScreen`, cache `app_context` and `scale_factor`, and emit `"companion-pointer-left"` on click-through entry so DOM hover state clears reliably.
   - Hide/unmount `CompanionStage` when `theaterOpen` is `true` to prevent duplicate characters and concurrent `MascotCanvas` loops, and remove the full-screen `onMouseMove` hover trap in `CompanionStage.tsx`.
   - De-duplicate `ControlBar.tsx` with `minimalWindowShell` (keeping only the 3-button window controls in desktop companion mode while full feature shortcuts live on hover-triggered `StarBroochArc.tsx`).
   - Throttle `BackdropStage.tsx` ambient weather particles to 30 fps at 1x DPR and set `TheaterWindow.tsx` `MascotCanvas` `renderScale={1.5}`.

6. **Synchronized Brooch Chrome & StarBroochArc Icon/Typography Overhaul**:
   - Lift `broochOpen` state into `CompanionStage.tsx` so `StarBroochArc`, `HeaderBadges`, and minimal `ControlBar` (`- □ ×`) expand and collapse together (leaving only the compact shoulder medallion visible on initial hover).
   - Replace the detached floating pills, CSS teardrop shapes, and mixed fonts in `StarBroochArc.tsx` with a unified dark-obsidian Astrolabe Command Card anchored to the brooch via an antique-gold bridge, unified `16x16` / `15x15` `1.55px`-stroke inline SVG icons, consistent `font-sans` typography, and a balanced 3-column utility footer.

## Affected Surfaces

- `elaina-rs/crates/tauri/Cargo.toml`
- `elaina-rs/crates/tauri/src/lib.rs`
- `elaina-rs/crates/tauri/src/window_manager.rs`
- `elaina-rs/Web/src/UI/useDirectGpuDrag.ts`
- `elaina-rs/Web/src/Service/useCompanionPresentation.ts`
- `elaina-rs/Web/src/UI/CompanionStage.tsx`
- `elaina-rs/Web/src/UI/StarBroochArc.tsx`
- `elaina-rs/Web/src/index.css`
- `elaina-rs/Web/src/UI/SpeechBubble.tsx`
- `elaina-rs/Web/src/UI/UserSpeechBubble.tsx`
- `elaina-rs/Web/src/UI/MicroThoughtBubble.tsx`
- `elaina-rs/Web/src/UI/ChatPanel.tsx`
- `elaina-rs/Web/src/UI/ControlBar.tsx`
- `elaina-rs/Web/src/UI/WindowControls.tsx`
- `elaina-rs/Web/src/UI/HeaderBadges.tsx`
- `elaina-rs/Web/src/UI/HeaderBadges.css`
- `elaina-rs/Web/src/UI/LumosHandbook.css`
- `elaina-rs/Web/src/UI/LumosHandbook.tsx`
- `elaina-rs/Web/src/UI/Theater/TheaterWindow.tsx`
- `elaina-rs/Web/src/UI/Theater/BackdropStage.tsx`
- `elaina-rs/Web/src/UI/SettingsPanel.tsx`
- `elaina-rs/Web/src/UI/ui/Select.tsx`
- `elaina-rs/Web/scripts/check-wandering-witch-ui.mjs`

## Compatibility & Risks

- **Windows crate features**: `Win32_Graphics_Dwm` (`windows`) and `Win32_System_SystemInformation` (`windows-sys`) must resolve cleanly against pinned versions in `Cargo.lock` without adding new crates.
- **Window shell & boundary gates**: Must keep `check:window-shell`, `check:settings-boundary`, `check:companion-window`, `check:window-controls-ui`, `check:settings-appearance`, and `check:lumos-ui` contracts intact (`340 px` bar fit, 6 exact `DraggableWrapper` IDs/z-indices, Settings navigation hook order, terminal Settings `destroy()`, zero `<select>` in `SettingsPanel` / `UI/Settings`).
- **Offline font hygiene**: Never reference external CDNs (`fonts.googleapis.com`, etc.).

## Verification Plan

1. `node elaina-rs/Web/scripts/check-wandering-witch-ui.mjs`
2. `npm --prefix elaina-rs/Web run build` (`tsc`, all static checks, `vite build`)
3. Playwright DOM gates: `check-companion-window.mjs`, `check-window-controls-ui.mjs`, `check-settings-appearance.mjs`
4. Sequential Rust checks/tests (`ELAINA_SKIP_WEB_BUILD=1`): `cargo check --workspace --all-targets`, `cargo test -p elaina-tauri`, `cargo test -p elaina-core --lib runtime::theater`
5. `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb`
6. `npm --prefix elaina-rs/Web run check:docs`

## Result Record

- **Implementation Status**: Completed Phases 1–3, Visual Fidelity Revision, Runtime Polish & Performance Fix, and Section 6 (`StarBroochArc.tsx` Astrolabe Command Card redesign with bespoke `1.55px` SVG line icons + `13px` sans typography, and synchronized `broochOpen` expand/collapse across `StarBroochArc`, `HeaderBadges`, and minimal `ControlBar` via `CompanionStage.tsx`).
- **Automated Checks & Tests Verified (latest run after Section 6 edits)**:
  - `npm --prefix elaina-rs/Web run build`: passed (`tsc`, `check:protocol`, `check:window-shell`, `check:render-sync`, `check:speech-lifecycle`, `check:mouth-signal`, `check:release-gate`, `check:docs` [165 links in 40 files], `check:linux-compat`, `check:core-boundaries`, `check:settings-boundary`, `check:model-catalog`, `check:media-routing`, `check:lumos`, and `vite build`).
  - `node elaina-rs/Web/scripts/check-wandering-witch-ui.mjs`: passed (exit code 0).
  - `node elaina-rs/Web/scripts/check-companion-window.mjs`: passed (`clicks: 1`, `drags: 0`, `alphaRegions: 9`, all 15 checks).
  - `node elaina-rs/Web/scripts/check-window-controls-ui.mjs`: passed (`340px` bar fit, inert hidden controls, hover ownership).
  - `node elaina-rs/Web/scripts/check-settings-appearance.mjs`: passed (`patches: 6`, 5 checks).
  - `node elaina-rs/Web/scripts/check-loading-readiness.mjs`: failed on pre-existing `LoadingScreen.tsx` assertion (`Star is not the single quick entry`; `LoadingScreen.tsx` was not modified in Section 6).
  - Isolated Playwright preview inspection: verified collapsed state (only shoulder medallion shown; `HeaderBadges` and `- □ ×` hidden) and expanded Astrolabe Command Card alignment, SVG icon crispness, and legibility over split light/dark surfaces.
  - Prior `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-tauri` passed (`24` lib + `2` bin); no Rust files changed in Section 6, and `cargo build -p elaina-tauri` succeeded inside `deploy-debug.ps1`.
- **Startup Sync**: `elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb` deployed `Startup/elaina-tauri-debug.exe` (`55.9 MB`, SHA-256 `B1F0BC903317D5D16540E1ED150A743E716532D6F541B6C7DF6155A66B6474A1`).
- **Remaining Risks / Unverified Live Boundaries**:
  - Playwright DOM checks use mocked Tauri IPC; live OS DWM cloaking timing (`DWMWA_CLOAK`), live 120 Hz click-through feel, live WebView2 GPU drag frame pacing, and live desktop interaction require visual verification in a restarted `Startup/elaina-tauri-debug.exe` process.
- **Commit**: `feat(stage-ui-settei): add Galgame/Theater stage, Wandering Witch UI, native TTS crate, and Elaina visual settei`.

