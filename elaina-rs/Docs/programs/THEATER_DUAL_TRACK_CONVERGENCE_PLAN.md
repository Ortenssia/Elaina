# Theater Dual-Track Infrastructure Convergence Plan (Phases 1–3)

**Status**: Phases 1–3 Completed & Verified (2026-12-29); Debug & user-authorized Release deployed to `Startup/`.
**Aligned With**: [THEATER_ARCHITECTURE.md](../reference/THEATER_ARCHITECTURE.md), [THEATER_AUDIT_REMEDIATION_PLAN.md](./THEATER_AUDIT_REMEDIATION_PLAN.md), and [ENGINEERING_GUIDE.md](../ENGINEERING_GUIDE.md).

## Goal & Architectural Boundary

Converge the shared frontend infrastructure beneath TavernCompat (`tavern_compat`) and Grimoire (`grimoire`) into one semantic CSS token layer, one in-stage portal root and z-index ladder, one set of chrome primitives (`TheaterActionPill`, `TheaterPopoverSurface`), and one Markdown/paragraph/selection rendering core — while strictly preserving the deliberate widget-execution boundary (TavernCompat isolated `elaina-sandbox` iframe vs Grimoire zero-iframe rendering) and keeping parchment's tactile flourishes strictly as additive `[data-stage-theme="parchment"]` styling.

## Scope (Phases 1 + 2 + 3 Delivered Together)

1. **Phase 1 — Shared Foundation (`theaterTokens.css`, `theaterPortal.ts`, `sharedMarkdownCss.ts`, `theaterMarkdownCore.ts`, `TheaterActionPill.tsx`, `TheaterPopoverSurface.tsx`)**:
   - Define 25+ semantic `--th-*` surface, ink, border, accent, radius, and shadow tokens across `parchment`, `nocturne`, `vellum`, and `adaptive` (light + dark) themes.
   - Enforce a single z-index ladder (`dock 35 < drawer 45 < popover 60 < modal 80 < gloss 85 < lightbox 95 < contextmenu 100 < toast 105 < confirm 120`) and mount an in-stage `[data-theater-portal-root]` helper (`theaterPortal.ts`) so portaled modals, popovers, glosses, and script viewports inherit theme tokens automatically.
   - Extract unified Markdown bold/heading/Shadow-DOM-selection leaf helpers (`theaterMarkdownCore.ts`), one shared `.elaina-md-*` stylesheet builder (`sharedMarkdownCss.ts`), and unified chrome primitives (`TheaterActionPill.tsx`, `TheaterPopoverSurface.tsx`).
2. **Phase 2 — Chrome, Popovers, Portal & Contrast Convergence**:
   - Collapse all 8 duplicate button forks and 6 popovers in `TheaterComposerToolbar.tsx`; unify `TheaterTopBar.tsx` (3 popovers) and `TheaterQuillComposer.tsx` CTAs and collapsed bar (eliminating viewport clipping and overlap in narrow layouts).
   - Fix `TheaterReaderBar.tsx` (`grimoire + nocturne` dark-mode contrast bug), `TheaterChapterBar.tsx` (`CAPUT` leak and z-index collision), `TheaterLeftFolio.tsx` (Modern Light/Dark tokens), and `TheaterWindow.tsx` (portal root mount, drag-drop/missing-card banners, toast z-index).
   - Route all 7 portaled overlays onto the shared portal root and `--th-*` tokens: `TheaterSessionScriptHost.tsx`, `TheaterCardBioModal.tsx`, `TheaterStyledRun.tsx`, `TheaterCollapsibleSheet.tsx`, `TheaterConfirmDialogHost.tsx`, and `TheaterInteractionOverlays.tsx`.
3. **Phase 3 — Stage Rendering & CSS Convergence**:
   - Deduplicate `theaterRichText.ts` and `theaterDisplayRegex.ts` via `theaterMarkdownCore.ts`, fixing `### **heading**` double-wrap and full `#..######` heading parity.
   - Unify `TheaterLightShadowWidget.tsx` image-error fallback styling and `.elaina-md-*` rules via `sharedMarkdownCss.ts`.
   - Adopt an upgraded `TheaterReaderParagraphShell` across `GrimoirePageRenderer.tsx`, `TavernCompatRenderer.tsx` (preserving spoiler/ruby and native `<options>` fallback), and `TheaterCanvasStreamView.tsx` (restoring inline CGs and TTS `data-reader-para` hooks).
   - Wire Shadow-DOM-aware text selection into Theater context menus and slim `TheaterFolio.css` onto `--th-*` tokens without regressing Codex or Card Workshop subpanels.

## Affected Surfaces

- **New foundation modules**: `elaina-rs/Web/src/UI/Theater/{theaterTokens.css,theaterPortal.ts,sharedMarkdownCss.ts,theaterMarkdownCore.ts,TheaterActionPill.tsx,TheaterPopoverSurface.tsx}`.
- **Chrome, overlays & shell**: `elaina-rs/Web/src/UI/Theater/{TheaterWindow.tsx,TheaterFolio.css,TheaterComposerToolbar.tsx,TheaterTopBar.tsx,TheaterQuillComposer.tsx,TheaterReaderBar.tsx,TheaterChapterBar.tsx,TheaterLeftFolio.tsx,TheaterSessionScriptHost.tsx,TheaterStyledRun.tsx,TheaterInteractionOverlays.tsx}`, `elaina-rs/Web/src/UI/Theater/overlays/{TheaterCardBioModal.tsx,TheaterCollapsibleSheet.tsx,TheaterConfirmDialogHost.tsx}`.
- **Stage renderers & Markdown**: `elaina-rs/Web/src/UI/Theater/{theaterRichText.ts,renderers/{theaterDisplayRegex.ts,TheaterLightShadowWidget.tsx,GrimoirePageRenderer.tsx,TavernCompatRenderer.tsx,TheaterCanvasStreamView.tsx,theaterRenderPrimitives.tsx}}`.
- **Verification & docs**: `elaina-rs/Web/scripts/{check-theater-stage.mjs,check-theater-compat-runtime.mjs}`, `elaina-rs/Docs/{STATUS.md,programs/{THEATER_DUAL_TRACK_CONVERGENCE_PLAN.md,THEATER_AUDIT_REMEDIATION_PLAN.md}}`.

## Path/OS Compatibility Check

- Pure React, TypeScript, CSS custom properties, and standard DOM/Shadow-DOM APIs (`createPortal`, `getSelection` / `shadowRoot.getSelection`); zero OS-specific code, zero backend schema changes, and zero hard-coded paths; responsive across Windows, Linux, macOS, and Android WebViews.

## Implementation Steps

1. **Wave 1 (Foundation)**: Author `theaterTokens.css`, `theaterPortal.ts`, `sharedMarkdownCss.ts`, `theaterMarkdownCore.ts`, `TheaterActionPill.tsx`, and `TheaterPopoverSurface.tsx`.
2. **Wave 2 (Chrome & Portal Migration)**: Mount `[data-theater-portal-root]` in `TheaterWindow.tsx` and migrate toolbar, top bar, composer, reader/chapter bars, left folio, and all 7 portaled overlays onto `--th-*` tokens and unified primitives.
3. **Wave 3 (Renderers, CSS Slimming & Verification)**: Wire `theaterMarkdownCore.ts`, `sharedMarkdownCss.ts`, upgraded `TheaterReaderParagraphShell`, and Shadow-DOM-aware selection across renderers/context menus; slim `TheaterFolio.css` onto `--th-*`; run full Web, Playwright, and Debug build/deploy gates.

## Verification

- `npm --prefix elaina-rs/Web run build` (`tsc`, all 14+ gates incl. `check:docs`, `check:core-boundaries`, `check:protocol`, `check:theater-unit`, `vite build`)
- `npm --prefix elaina-rs/Web run check:theater-worldinfo`
- `npm --prefix elaina-rs/Web run check:theater-compat` (Playwright Scenarios A–N, M2, P, Q)
- `ELAINA_SKIP_WEB_BUILD=1 cargo build -p elaina-tauri` (Debug)

## Real-Run Plan

- Verify TypeScript compilation, static Theater stage/Markdown/boundary/protocol/docs gates, headless Chromium Playwright compat scenarios (desktop + `390x844` mobile), and Windows Debug compilation; visual polish across all 4 themes (`parchment`, `nocturne`, `vellum`, `adaptive` light/dark) and Codex/Workshop subpanels remains for user desktop confirmation.

## Startup Sync Plan

- Debug-first only: deploy verified Debug build atomically to repository-root `Startup/elaina-tauri-debug.exe` via `elaina-rs/scripts/deploy-debug.ps1 -SkipWeb` (never `--release`; Release `Startup/elaina-tauri.exe` untouched; no `git push`).

## Rollback/Follow-up Risks

- `TheaterFolio.css` `!important` override retirement must preserve contrast in Codex and Card Workshop subpanels that still contain legacy Tailwind hex utilities; retire override blocks incrementally only where `--th-*` coverage is confirmed.
- Portal mounting inside `[data-theater-portal-root]` must keep top-layer stacking clear of `overflow-hidden` ancestors (`fixed` positioning + z-index ladder) so lightboxes, menus, and confirm dialogs never clip.

## Result Record

- **Changed**: Added shared foundation (`theaterTokens.css` 25+ semantic `--th-*` tokens, `theaterPortal.ts` in-stage `[data-theater-portal-root]` & z-index ladder, `renderers/sharedMarkdownCss.ts`, `theaterMarkdownCore.ts`, `components/{TheaterActionPill.tsx,TheaterPopoverSurface.tsx}`); converged chrome, popovers, contrast, and all 7 portaled overlays (`TheaterWindow`, `TheaterComposerToolbar`, `TheaterTopBar`, `TheaterQuillComposer`, `TheaterReaderBar`, `TheaterChapterBar`, `TheaterLeftFolio`, `TheaterSessionScriptHost`, `TheaterStyledRun`, `TheaterInteractionOverlays`, `TheaterCollapsibleSheet`, `overlays/{TheaterCardBioModal,TheaterConfirmDialogHost}`); unified Markdown/paragraph/Shadow-DOM-selection rendering (`theaterRichText`, `theaterDisplayRegex`, `TheaterLightShadowWidget`, `GrimoirePageRenderer`, `TavernCompatRenderer`, `TheaterCanvasStreamView`, `theaterTurnBlocks`, `hooks/useTheater{ContextMenus,EditContextMenu}`, `TheaterFolio.css`); added Block 61 regression assertions (`check-theater-stage.mjs`) and Scenario Q `theaterPortal` stub (`check-theater-compat-runtime.mjs`).
- **Verified**: Web `npm --prefix E:\Elaina\elaina-rs\Web run build` (`tsc`, all 14+ gates incl. `check:docs` [254 links / 58 files], `check:core-boundaries` [0 debt, 0 violations], `check:protocol`, `check:release-gate` [v1.0.0], `check:theater-unit` [incl. Block 61], `vite build` — `TheaterWindow` `1,165.64 kB`, `index` `384.01 kB`, `sandbox/bridge.js` `203.62 kB`), `check:theater-worldinfo` (`6/6`), `check:theater-compat` (Playwright Scenarios A–N, M2, P, Q; vendor gzip `142.7 KB / 700 KB`); Rust `cargo check --workspace --all-targets` (0 warnings in `elaina-core` lib & `elaina-theater-android`), `cargo test -p elaina-core --test theater_memory_audit` (`8/8`), and BOTH Debug (`14.01s`) & user-authorized formal Release (`11m 35s`, fat-LTO) `cargo build -p elaina-tauri` — **PASS**.
- **Real-run result**: Automated Web build, Block 61 checks, Playwright Scenarios A–N/M2/P/Q, Rust workspace check, `theater_memory_audit`, and Windows Debug + Release compilation passed; live desktop visual confirmation across all 4 themes (`parchment`, `nocturne`, `vellum`, `adaptive` light/dark) and Codex/Card Workshop subpanels remains pending manual inspection.
- **Startup sync result**: deployed BOTH binaries atomically with SHA-256 verification (`Startup/elaina-tauri-debug.exe` 76.24 MB, SHA-256 `8FFD82A32C45E87B19FECD3343562965FC1497685B3C6D20FB3072ACBE10A031`; user-authorized Release `Startup/elaina-tauri.exe` 40.96 MB, SHA-256 `8E50A547F90FA9AD3565DC3782E979E8828631B25EAC1118B4025CC36FB2AFBC`; prior copies archived to `Startup/.backup/*.previous.exe`).
- **Problems encountered**: Caught and resolved 4 regressions during Playwright/gate runs: `.grimoire-sheet:not(.th-popover-surface)` cascade override, adaptive dark `#1b1d22` token value, `TheaterReaderBar.tsx:316` Tailwind v4 `oklab` `/95` modifier, and Scenario Q `theaterPortal.mjs` transpilation stub; all 4 verified green.
- **Remaining risks/follow-up**: Manual desktop visual verification across all 4 themes and Codex/Card Workshop subpanels remains pending; incremental retirement of legacy `!important` rules in `TheaterFolio.css` preserved subpanel contrast.
- **Commit**: `refactor(theater): converge dual-track tokens, chrome primitives, portal root, and rendering pipeline`

### Hotfix Note (Native Options Strictly in Sparks & StageDog Script-Host Compatibility)

- **Scope**:
  1. **Native `<options>` strictly in Sparks (`Web/src/UI/Theater/renderers/{TavernCompatRenderer.tsx,GrimoirePageRenderer.tsx,theaterTurnBlocks.tsx}`)**: Remove the redundant inline `<TheaterNativeOptionsCard>` from both TavernCompat and Grimoire stage renderers and prune unused `TheaterNativeOptionsCard` from `theaterTurnBlocks.tsx` so native `<options>` live strictly in the composer toolbar Sparks popover without cluttering the reading stage.
  2. **StageDog / JS-Slash-Runner script-host compatibility (`Web/src/Sandbox/tavernBridge.ts`, `Web/src/UI/Theater/TheaterSessionScriptHost.tsx`)**:
     - Add hidden World Info UI DOM stubs (`#world_info_sort_order` with `<option value="13">` and `#wiActivationSettings`) inside `buildSessionScriptHostHtml`.
     - Add `replaceScriptInfo` and per-script `scriptInfoById` string `getScriptInfo` across `rawTavernHelper`, `createScopedScriptBridge`, `window`, and `TheaterSessionScriptHost.tsx`.
     - Support both 1-arg and 2-arg `(scriptId, ...)` overloads on `*ScriptButtons*` and `*ScriptInfo*` APIs.
     - Expose `updateLorebookEntriesWith` as an alias to `updateWorldbookWith` on `rawTavernHelper` and `window`.
     - Initialize `SillyTavern.extensionSettings.character_allowed_regex = []` by default in `ensureDefaultExtensionSettings()`.
- **Verification & Startup sync**: Run `npm --prefix elaina-rs/Web run build` (`tsc`, all 14+ gates incl. `check:docs` & `check:theater-unit`), `check:theater-worldinfo`, `check:theater-compat` (Playwright), and Debug `cargo build -p elaina-tauri`; deploy Debug-only atomically to `Startup/elaina-tauri-debug.exe` (never `--release`; Release `Startup/elaina-tauri.exe` untouched).
### Hotfix Result Record

- **Changed**: Removed inline `<TheaterNativeOptionsCard>` from `TavernCompatRenderer.tsx` and `GrimoirePageRenderer.tsx` and pruned unused `TheaterNativeOptionsCard` from `theaterTurnBlocks.tsx` so native `<options>` live strictly in the composer Sparks popover; added 5 StageDog / JS-Slash-Runner script-host compatibility layers in `Sandbox/tavernBridge.ts` and `TheaterSessionScriptHost.tsx` (`#world_info_sort_order`/`#wiActivationSettings` DOM stubs, `replaceScriptInfo` + per-script `scriptInfoById`, 1-arg/2-arg `*ScriptButtons*`/`*ScriptInfo*` overloads, `updateLorebookEntriesWith` alias, and `SillyTavern.extensionSettings.character_allowed_regex = []`), plus Block 62 regression tests in `Web/scripts/check-theater-stage.mjs`.
- **Verified**: Web `npm --prefix E:\Elaina\elaina-rs\Web run build` (`tsc`, all 14+ gates incl. `check:docs` [254 links / 58 files], `check:core-boundaries` [0 debt, 0 violations], `check:protocol`, `check:release-gate` [v1.0.0], `check:theater-unit` [incl. Block 62], fresh `dist/sandbox/bridge.js` `205.16 kB`, `TheaterWindow` `1,162.55 kB`), `check:theater-worldinfo` (`6/6`), `check:theater-compat` (Playwright Scenarios A–N, M2, P, Q; vendor gzip `142.7 KB / 700 KB`), and Debug-only `cargo build -p elaina-tauri` (`46.70s`) — **PASS**.
- **Real-run result**: Automated Web build, Block 62 unit assertions, Playwright compat suite, and Windows Debug compilation passed; live desktop verification on the target StageDog card (`"仙侠雌竞-我是炉鼎体质"`) remains pending user interactive confirmation.
- **Startup sync result**: deployed Debug-only atomically (`Startup/elaina-tauri-debug.exe`, 76.23 MB, SHA-256 `BC0C07F318F097DECE19791B62920DED6E4E2664656EE267FF009B317174D7A7`, prior copy archived to `Startup/.backup/elaina-tauri-debug.previous.exe`; Release `Startup/elaina-tauri.exe` intentionally untouched per user direction).
- **Problems encountered**: None.
- **Commit**: `fix(theater): keep native options in sparks and add StageDog script-host compatibility`

### Update: Branch Tree Fork Clarity & Double-Tap `D` Quick Page Delete (Completed)

- **Scope**:
  1. **Separate true story forks from dead reroll drafts in `TheaterBranchTree`**: Extract pure layout/classification logic into `Web/src/UI/Theater/theaterBranchTreeLayout.ts` so identical-`userInput` leaf reroll drafts (`重演` swipes without descendants and not on the active path) are folded by default rather than creating spurious parallel dashed lanes across the entire tree; mark genuine fork points (`isForkPoint`, `forkBranchCount`) and branch starts (`isBranchStart`, `forkedFromDepth`), recycle finished SVG lanes, add readable `第 N 幕` headers, `仅看分叉点` filter, `定位分叉点` cycler, `重演草稿` toggle, and inline `+N 重演稿` expand/collapse per chapter.
  2. **Double-tap `D` quick single-page delete**: Bind single-key `D` (outside inputs/modals, guarded against key-repeat `e.repeat` and single-node root) in `useTheaterKeyboardShortcuts.ts` so the first press arms a 2.4s confirmation toast and the second press immediately calls `handleDeleteTreeNode(nodeId, "single")` to remove only the current page without pruning subsequent chapters; update shortcut help (`TheaterInteractionOverlays.tsx`) and chapter delete tooltip (`TheaterChapterBar.tsx`).
- **Affected surfaces**: `Web/src/UI/Theater/{theaterBranchTreeLayout.ts,TheaterBranchTree.tsx,TheaterWindow.tsx,TheaterChapterBar.tsx,TheaterInteractionOverlays.tsx,hooks/useTheaterKeyboardShortcuts.ts}`, `Web/scripts/check-theater-stage.mjs`.
- **Result**:
  - Changed: Created `theaterBranchTreeLayout.ts` (reroll-draft vs true-fork classifier + interval-based SVG lane recycler); upgraded `TheaterBranchTree.tsx` with `第 N 幕` labels, `⑂ 分叉点 · N线` / `支线 i/N` / clickable `自第X幕分叉` badges, `剧情脉络` / `⑂ 仅看分叉点` filter, `定位分叉点` cycler, `重演稿已折叠` toggle, and inline `+N 重演稿` expanders; wired double-tap `D` single-page delete in `useTheaterKeyboardShortcuts.ts` + `TheaterWindow.tsx` and updated help/tooltips in `TheaterInteractionOverlays.tsx` / `TheaterChapterBar.tsx`; added Block 67 tests in `check-theater-stage.mjs`.
  - Verified: `npm --prefix elaina-rs/Web run build` (`tsc`, all 14+ gates incl. `check:docs` [254 links / 58 files], `check:core-boundaries`, `check:theater-unit` [incl. Block 67], Vite dist) and Debug `cargo build -p elaina-tauri` (17.04s) — **PASS**.
  - Real-run result: Verified via Block 67 executable branch-layout unit tests and Debug desktop compilation; visual appearance in Nocturne/Parchment themes and live interactive `D` double-tap feel await user desktop verification.
  - Startup sync result: deployed (`Startup/elaina-tauri-debug.exe`, SHA-256 verified; Release untouched).
  - Problems encountered: None.
  - Remaining risks/follow-up: Dead reroll drafts are folded by default and recoverable via `重演稿已折叠` or per-chapter `+N 重演稿`; live multi-theme visual check remains for user confirmation.
  - Commit: `feat(theater): separate true story forks from reroll drafts and add double-tap D page delete`

### Update: Explicit-Only Fork Tracking & Clean Fork-Point Visual Redesign (Completed)

- **Scope**:
  1. **Explicit-only fork origin stamping in Rust (`turn_engine.rs`)**: Stamp `story_node.extra["elaina_branch_origin"] = "reroll"` on all `regenerate_node_with_override` paths (including edited-prompt regenerate and alternate-greeting switch) so `润色 + 再演` NEVER creates a fork point; stamp `"fork"` only when a normal non-regenerate turn is created under a parent that already has a non-reroll child (explicit `从此分岔` / `从此续写` or branching from history).
  2. **Zero-false-positive layout & clean fork-point UI (`theaterTokens.css`, `theaterBranchTreeLayout.ts`, `TheaterBranchTree.tsx`)**:
     - Add theme-aware `--th-fork-accent` / `--th-fork-soft` tokens to `theaterTokens.css` (eliminating broken Tailwind `dark:` classes inside Theater).
     - Classify `"reroll"` nodes and legacy off-active dead leaves (even with edited `userInput`) as drafts rather than fork branches; compute per-fork `forkBranches` summaries (`branchIndex`, `firstNode`, `chapterCount`, `onActivePath`).
     - Redesign `TheaterBranchTree.tsx` with clean Git-graph elbow SVG connectors (no dashed lines overlapping lane 0), variable row heights (`76px` normal / `114px` fork point), hover-quiet actions so prompts never truncate to 1 character, inline 1-click branch switcher pills directly on fork-point cards, and spacious Fork Overview Cards in `⑂ 仅看分叉点` mode.
- **Affected surfaces**: `crates/core/src/runtime/theater/turn_engine.rs`, `Web/src/UI/Theater/{theaterTokens.css,theaterBranchTreeLayout.ts,TheaterBranchTree.tsx}`, `Web/scripts/check-theater-stage.mjs`.
- **Result**:
  - Changed: Stamped `elaina_branch_origin` (`"reroll"` vs `"fork"`) in `turn_engine.rs`; added `--th-fork-accent` / `--th-fork-soft` tokens across all 5 theme blocks in `theaterTokens.css`; updated `theaterBranchTreeLayout.ts` to strictly exclude `"reroll"` and legacy off-active edited-prompt dead leaves from fork points and precompute `forkBranches` summaries; redesigned `TheaterBranchTree.tsx` with Git-graph elbow SVG connectors, variable-height virtualization, hover-revealed actions, inline branch switcher pills on fork points, and dedicated Fork Overview Cards in `⑂ 仅看分叉点` mode; expanded Block 67 tests in `check-theater-stage.mjs`.
  - Verified: `cargo check -p elaina-core --tests`, `npm --prefix elaina-rs/Web run build` (`tsc`, all 14+ gates incl. `check:docs` [254 links / 58 files], `check:core-boundaries`, `check:theater-unit` [Block 67], Vite dist), and Debug `cargo build -p elaina-tauri` (23.52s) — **PASS**.
  - Real-run result: Verified via Block 67 executable fork-origin/edited-reroll tests, Rust compilation check, and Debug desktop build; live multi-theme visual inspection and real-save verification await user desktop testing.
  - Startup sync result: deployed (`Startup/elaina-tauri-debug.exe`, SHA-256 verified; Release untouched).
  - Problems encountered: None.
  - Remaining risks/follow-up: Legacy archives without `elaina_branch_origin` stamps classify off-active 1-turn leaves as folded drafts; all new explicit forks and rerolls carry deterministic `elaina_branch_origin` stamps going forward.
  - Commit: `feat(theater): stamp explicit fork vs reroll origin and redesign branch tree fork UI`

### Update: Expose Live `window.message_id` & Emit `message_updated` on Sandbox Floor/MVU Patches (Completed)

- **Scope**: Fix historical-page MVU status-bar bleeding (where MVU cards such as 结月缘 read `window.message_id` and fell back to `getLastMessageId()`, showing the latest floor's MVU on every historical page) and delayed live re-renders on floor/branch switches by exposing a live `window.message_id` getter/setter backed by `currentMessageId` in `Web/src/Sandbox/tavernBridge.ts` and emitting `message_updated` (plus `mvu_variable_update_ended` / `mag_variable_update_ended`) in `patchState` whenever `currentMessageId`, active floor message content, or `statData` changes.
- **Affected surfaces**: `Web/src/Sandbox/tavernBridge.ts`, `Web/scripts/check-theater-stage.mjs`.
- **Result**:
  - Changed: Added live `Object.defineProperty(win, "message_id", ...)` backed by `currentMessageId` and updated `patchState` to emit `mvu_variable_update_ended` / `mag_variable_update_ended` and `message_updated` on floor/message/statData updates in `Web/src/Sandbox/tavernBridge.ts`; added Block 68 regression check in `Web/scripts/check-theater-stage.mjs`.
  - Verified: `npm --prefix elaina-rs/Web run build` (`tsc`, all 14+ gates incl. Block 68 & `check:docs` [254 links / 58 files], fresh `dist/sandbox/bridge.js` `215.76 kB`), `npm --prefix elaina-rs/Web run check:theater-compat` (Playwright Scenarios A–N, M2, P, Q), and Debug `cargo build -p elaina-tauri` (17.33s) — **PASS**.
  - Real-run result: Automated build, Block 68 check, Playwright compat suite, and Debug desktop compilation passed; live historical floor switching on the user's `结月缘` save awaits desktop playtest.
  - Startup sync result: deployed (`Startup/elaina-tauri-debug.exe`, SHA-256 verified; Release untouched).
  - Problems encountered: None.
  - Commit: `fix(theater): expose live window.message_id and emit message_updated on MVU/floor patches`
