# Grimoire Settings & Splash Redesign Plan

## Goal

Unify the desktop companion's `LoadingScreen` (`魔法扉页`) and `SettingsPanel` (`星相仪`) under a sunlit cotton-rag parchment grimoire aesthetic faithful to *Wandering Witch: The Journey of Elaina* (`魔女の旅々`), replacing the cold blue-white translucent loading card and dark purple Settings surface.

## Scope

1. **Canon Lineart & Prop Assets (`elaina-rs/Web/src/assets/grimoire/`)**:
   - Export compact lossless WebP plates derived from the official C2C reference and approved user references:
     - `elaina-lineart-face.webp` (eye-centered silky colored-pencil portrait with luminous violet iris glaze).
     - `elaina-lineart-robed.webp` (bottom-right witch-hat robed Elaina marginalia).
     - `elaina-lineart-bust.webp` (hatless Elaina marginalia).
     - `elaina-prop-hat.webp` (C2C S-wave mauve-lined witch hat with V-notch, lilac argyle band, hooked tip & 3-bead star medallion).
     - `elaina-prop-broom.webp` (canonical curved wooden branch with pale diagonal cut tip, charcoal-navy bell cloth hood with pale lavender piping, rose-pink neck ribbon + tails, ash-grey wispy bristles).
     - `elaina-prop-wand.webp` (Azure artbook canonical straight dark-espresso wand with antique-gold scalloped floral-crown pommel, straight stepped grip, narrow dark step collar, plain tapered tip).
2. **Typography, Parchment Tokens & Radix Select (`Web/src/index.css`, `Web/src/UI/ui/select.tsx`)**:
   - Switch `--font-display` from `ZCOOL XiaoWei` (missing `回`, renders tofu) to `LXGW WenKai` + serif fallbacks.
   - Add fine cotton-linen parchment weave utilities and switch `.elaina-settings` tokens and Radix `Select` surfaces to Sunlit Cotton-Rag Parchment (`#F9F4E8` / `#FBF7EE` / `#EFE7D6`, ink `#2F2722` / `#6F6256`, antique brass `#C5A265`, ruri-indigo `#38487E`, rose-mauve `#9B5A76`).
3. **LoadingScreen (`魔法扉页` — `LoadingScreen.tsx`, `LoadingAnimation.tsx`, `LoadingSteps.tsx`)**:
   - Opaque Sunlit Parchment book page with fine single brass frame & corner ticks (zero desktop `backdrop-blur` bleed-through).
   - Concentric Elaina Star-Brooch Halo (6-point star + ruby + 3 sapphire drops) framing the face-centered Elaina portrait (`.loading-avatar` always holds a valid loaded `<img>` so readiness checks never race).
   - Canon Witch Hat (upper-left), Canon Hooded Broomstick (lower-left), Canon Magic Wand (upper-right), and bottom-right Robed Elaina marginalia.
   - Five-stage journey progress track, poetic progress status, `[role="progressbar"]`, `.loading-progress [role="status"]`, and single keyboard-focusable `[data-skip-engine-loading]` `✦` button.
   - Compact responsive breakpoints so `520×520` minimum viewport fits with zero scrolling/overflow in both `prod` and `dev` modes.
4. **SettingsPanel (`星相仪`) & Tabs (`SettingsPanel.tsx`, `SettingsIcons.tsx`, `SettingsTabGeneral.tsx`, and sibling Settings tabs)**:
   - Single sunlit parchment book shell keeping `grid-cols-[230px_minmax(0,1fr)]`, `name="settings_developer_mode"`, and `useNavigationConfig(developerMode)` hook order.
   - Left spine with face-centered Elaina crest, separated Hat / Star Brooch / Hooded Broomstick backdrop, and parchment active highlight.
   - Right page with chapter-differentiated marginalia (robed / bust / hat / broom / wand) and harmonized sunlit parchment surfaces across all tabs while preserving every existing gate contract (`check-model-catalog`, `check-window-shell`, `check-settings-lumos-boundary`, `check-settings-appearance`, `check-release-gate`).

## Verification Plan

- `npm --prefix elaina-rs/Web run build` (TypeScript + Vite + all 14 build gates).
- Rendered Playwright suites: `check-loading-readiness.mjs`, `check-settings-appearance.mjs`, `check-companion-window.mjs`, `check-window-controls-ui.mjs`.
- Debug binary rebuild and repo-root Startup sync via `elaina-rs/scripts/deploy-debug.ps1 -SkipWeb` + SHA-256 verification.

## Verification Results

- `npm --prefix elaina-rs/Web run build`: **PASS** (`tsc`, Vite bundle `2.18s`, and all 14 build gates including `check:protocol`, `check:window-shell`, `check:render-sync`, `check:speech-lifecycle`, `check:mouth-signal`, `check:release-gate`, `check:docs`, `check:linux-compat`, `check:core-boundaries`, `check:settings-boundary`, `check:model-catalog`, `check:media-routing`, `check:lumos`).
- Rendered Playwright UI suites (headless Edge):
  - `check-loading-readiness.mjs`: **PASS** (`520×520` zero-overflow fit in `prod` and `dev`, instant `.loading-avatar img` readiness, single keyboard-focusable `✦` quick-entry button, reachable window controls, `>= 7:1` contrast on white desktop).
  - `check-settings-appearance.mjs`: **PASS** (voice sliders, defaults, patches, provider/status states intact).
  - `check-window-controls-ui.mjs`: **PASS** (`variant="parchment"` added for `LoadingScreen` while preserving `default` / `folio` behaviors).
  - `check-companion-window.mjs`: **PASS**.
- **Startup sync**: Rebuilt and deployed `e:\Elaina\Startup\elaina-tauri-debug.exe` via `elaina-rs/scripts/deploy-debug.ps1 -SkipWeb` (SHA-256 `D8AF1B1E8222B79695894DAADA07183ECA200EB649A7F7BC063BB9C0304D1D01`, verified).
- **Problems hit & resolved**:
  - `check-startup-opening.mjs` Node CJS loader rejected directory/asset imports (`EISDIR`); solved by serving the 5 decorative WebP plates statically from `Web/public/grimoire/` and exporting them plus the inlined face portrait from plain module `Web/src/assets/grimoireAssets.ts` (also guarantees 0 ms splash portrait readiness in `dom-fixture.mjs`).

## Remaining Risks & Limits

- Physical desktop visual acceptance (real WebView2 font rendering, Windows DPI scaling, live parchment tone across all sub-tabs) remains with the user in the synced `Startup/elaina-tauri-debug.exe` build.
- Commit name: `feat(web): sunlit parchment grimoire redesign for LoadingScreen and SettingsPanel` (uncommitted working tree pending user visual verification).

---

## Phase 2: Settings Spine Proportion & Theater Open-Folio Storybook Interactions

### Scope

1. **SettingsPanel (`星相仪`) Open-Book Proportion & Layout Fixes**:
   - Widen the left spine column in `SettingsPanel.tsx` from fixed `230px` to responsive `clamp(268px,26%,320px)` (`grid-cols-[clamp(268px,26%,320px)_minmax(0,1fr)]`) and update the corresponding two-column width assertion in `Web/scripts/check-window-shell.mjs` while keeping two-column layout strictly enforced.
   - Reposition `RightPageChapterArtwork` upper-right prop watermarks into the open chapter header band (`top-1.5 right-[118px]`) so opaque tab cards never clip them awkwardly.
   - Change `SettingsTabLumosHub.tsx` 4 sub-view buttons from `sm:grid-cols-2 xl:grid-cols-4` to `sm:grid-cols-4` so they remain a single horizontal ribbon at default `1120px` window width.
2. **TheaterWindow (`《妮可冒险谭》`) Open-Folio Storybook & Diegetic Interactions**:
   - Restyle `TheaterWindow.tsx` into a double-page sunlit cotton-rag parchment folio (`open-folio-tome` on a warm antique-oak desk frame) while preserving 100% of existing `theaterApi`, `listenObjectEvents`, `MascotCanvas` (`layered_rig`), `portrait_sprites`, `BackdropStage`, voice playback/lip-sync, CG generation, SillyTavern card import, and branch rewind functionality.
   - **Tilted Straightening Deckle-Edge Input Sheet & Floating Feather Quill**: Hand-torn deckle-edge ruled parchment composer resting at `-1.6deg` that straightens and lifts on `:focus-within`, accompanied by a cursor-tracking SVG feather quill with scribbling motion, upward-flick send gesture, and crimson wax-seal submit (`落墨封缄`).
   - **3D Page-Flip Motion & Woven Silk Bookmark Ribbons**: `perspective: 1600px` right-page 3D page-turn animation on chapter switch (`pageFlip`) and beat advance (`leafTurn`), paired with top-edge swallowtail silk bookmark ribbons for quick session switching and corner-tucked tarot character cards.
   - **Bleeding-Ink Text Entrance & Wet Dashed-Ink Branches**: Ink-bleed reveal (`TheaterInkBleedText`, blur-to-crisp antique-gold to walnut-ink bloom) with literary drop-cap opening and wet dashed-ink suggested action annotations (`✒`).
   - Replace heavy `backdrop-blur-2xl` obsidian drawers with crisp sunlit parchment folio drawers.

### Phase 2 Verification Plan

- `npm --prefix elaina-rs/Web run build` (TypeScript + Vite + all 14 build gates including `check:window-shell` and `check:theater-stage`).
- Rendered Playwright suites: `check-loading-readiness.mjs`, `check-settings-appearance.mjs`, `check-window-controls-ui.mjs`, `check-companion-window.mjs`.
- Debug binary rebuild & Startup sync via `elaina-rs/scripts/deploy-debug.ps1 -SkipWeb` + SHA-256 verification.

### Phase 2 Verification Results

- `npm --prefix elaina-rs/Web run build`: **PASS** (`tsc`, Vite bundle `2.38s`, all 14 build gates including updated `check-window-shell.mjs`).
- `node elaina-rs/Web/scripts/check-theater-stage.mjs`: **PASS** (Tavern compatibility, `preload.decode()`, `fadingPrevSrc`, `layered_rig`, `portrait_sprites`, `listenObjectEvents`, protocol-only IPC).
- Rendered Playwright UI suites: `check-loading-readiness.mjs`, `check-settings-appearance.mjs`, `check-window-controls-ui.mjs`, `check-companion-window.mjs` — all **PASS**.
- **Startup sync**: Rebuilt & deployed `e:\Elaina\Startup\elaina-tauri-debug.exe` via `elaina-rs/scripts/deploy-debug.ps1 -SkipWeb` (SHA-256 `360345D23AF0CDB5E3041F7AE75957908AE02B5F2F7788942FD9E3865AC28F63`, verified).
- **Remaining Risks & Limits**: Live desktop visual/motion inspection of the 3D page flip, feather quill caret tracking across varied Chinese/ASCII input widths, and `SettingsPanel` spine ratio on physical Windows WebView2 remains for user verification in the synced Startup build.
- Proposed commit name: `feat(web): sunlit parchment grimoire redesign and storybook theater interactions` (uncommitted pending user verification).

### Phase 2.1: Live-Desktop Theater Refinement (Post-Screenshot Fixes)

Addressed 4 visual defects observed on live Windows WebView2 screenshots of `TheaterWindow`:
1. **Live2D / Left-Page Integration**: Replaced the jarring dark-void stage box inside the sunlit parchment page with a `theme="parchment"` mode in `BackdropStage.tsx` so the transparent Live2D rig stands naturally on a sunlit watercolor parchment bookplate (with warm feathering when a scene CG backdrop is present), and hid the redundant corner portrait sticker when only one character card exists.
2. **Pixel-Accurate Quill Writing & Hidden Native Caret**: Hid the native blinking text caret (`caret-color: transparent` except under reduced motion) and replaced heuristic quill coordinates with a hidden font-matched mirror element so the SVG quill nib sits directly on the typing baseline without floating into elements above.
3. **Typography & Noise Cleanup**: Removed verbose tutorial micro-copy (`蘸墨续写残页…`, `Shift+Enter…`, `书页留白处浮现出未干的墨迹走向：`), replaced the fuzzy Unicode `✒` glyph with a crisp inline SVG diamond/nib ornament, and raised suggested choice legibility to upright warm walnut ink.
4. **Unified Sunlit Parchment Header**: Replaced the dark pill-bar header (and colliding single-chapter red bookmark tag) with a cohesive sunlit cotton-rag parchment book header matching `SettingsPanel` (`星相仪`), rendering top silk ribbons only when multiple chapters exist and keeping them clear of header controls.

- **Phase 2.1 Verification**: `npm --prefix elaina-rs/Web run build` (`vite build` 2.41s, all 14 gates) + `check-theater-stage.mjs` **PASS**; synced to `Startup/elaina-tauri-debug.exe` (SHA-256 `4BAE4681B45A992AB8CD3B8A6BCC1EC94B37CFADB45E260F26083401F800880F`, verified).

### Phase 2.2: Final Storybook Proportion, Unclipped Quill & Quiet Marginalia Controls

- **Unclipped Feather Quill Plume**: Separated the `clip-path` deckle-edge parchment background (`.theater-deckle-bg`) from the writing layer so the floating SVG feather quill rises freely above the torn top edge without clipping.
- **Balanced Narrative-First Spread Ratio**: Narrowed the left Live2D bookplate column from `44%` to `clamp(260px, 34%, 380px)`, giving ~66% of the open book to story prose, choices, and writing.
- **Quiet Etched Marginalia Controls**: Replaced the blue/gray boxed footer buttons (`语音开` / `自动` / `绘制插画`) with understated storybook etched text links, and decluttered the top header by removing redundant title/pill clutter and housing active-chapter memory scope & flowback toggles cleanly inside the `篇章目录` drawer.

- **Phase 2.2 Verification**: `npm --prefix elaina-rs/Web run build` (`vite build` 2.08s, all 14 gates) + `check-theater-stage.mjs` **PASS**; synced to `Startup/elaina-tauri-debug.exe` (SHA-256 `30B7A114132823FA6EDFE1E562F53FB83C462BD5C42A62E612496A38E7BBCA87`, verified).

---

## Phase 3: SillyTavern Rich-Text, Color Contrast Adaptation & Parchment Status Card (Plan A)

### Scope

1. **Rich-Text & Status Block Parser (`Web/src/UI/Theater/theaterRichText.ts`)**:
   - Extract common SillyTavern status blocks (`[STATUS]...[/STATUS]`, `<status>...</status>`, fenced ```` ```status ```` blocks, `【状态栏】` sections) out of prose into structured key-value / meter / badge fields without mutating backend state.
   - Tokenize safe Markdown (`**bold**`, `*italic/action*`, `~~strike~~`, inline code) and safe inline HTML color/emphasis tags (`<font color>`, `<span style="color:...">`, `<b>`, `<i>`, `<u>`, `<br>`) while stripping `<script>` / `<style>` blocks and unwrapping unknown HTML tags cleanly (zero `dangerouslySetInnerHTML`).
   - Adapt overly bright dark-theme colors (luminance > `0.48`) automatically for clear contrast on sunlit cotton-rag parchment.
2. **TheaterWindow Integration (`TheaterWindow.tsx`, `TheaterFolio.css`)**:
   - Upgrade `TheaterInkBleedText` to preserve ink-bleed reveal across styled rich-text runs.
   - Render extracted status blocks as a collapsible sunlit-parchment & antique-brass status card with slim meter bars for numeric/percentage/fraction values and tinted seal tags for status words.
   - Scroll to top on opening beat `0` (so long opening greetings start from the first line instead of jumping past the story to the status block), keep left-page footer single-line by removing overflowing multi-card buttons (switching remains in `目录`), and clamp long speaker/card names to one line.

### Phase 3 Verification Results

- `theaterRichText.ts` unit test (`[STATUS]`, `<status>`, fraction/numeric meters, tone classification, `**bold**`, `*italic*`, `<font color>`, `<span style>`, `<script>` stripping, parchment luminance contrast adaptation): **PASS**.
- `npm --prefix elaina-rs/Web run build` (`tsc`, all 14 build gates, `vite build` 2.19s) + `check-theater-stage.mjs`: **PASS**.
- **Startup sync**: Rebuilt & deployed `e:\Elaina\Startup\elaina-tauri-debug.exe` via `elaina-rs/scripts/deploy-debug.ps1 -SkipWeb` (SHA-256 `5CE14416D00354D34C16343740DCD745E138E8AD54A831120371650E8E52CAE3`, verified).
- **Remaining Limits**: Live visual verification on imported SillyTavern cards with varied markdown/status templates remains with the user in the synced debug build; card-specific `extensions.regex_scripts` (Phase B) are intentionally deferred unless requested later.

---

## Phase 4: 60fps Compositor Optimization, Direct Turn Page-Flipping & Tactile Storybook Foley

### Scope

1. **Eliminate Frame Drops (`TheaterFolio.css`, `TheaterWindow.tsx`)**:
   - Remove CPU-heavy `filter: blur()` from `.theater-ink-token` and `filter: brightness()` from 3D `@keyframes theaterChapterFlip` / `theaterLeafTurn`, keeping all animations strictly on GPU-composited `transform` and `opacity`.
   - Remove per-frame `filter: drop-shadow()` on the interactive tilted stationery container and apply `contain: layout style paint` on folio pages.
   - Extract `TheaterQuillComposer` into a `React.memo` component so keystrokes, caret mirror measurement, and quill tracking never re-render `TheaterWindow`, `BackdropStage`, or `MascotCanvas`.
   - Only run the `BackdropStage` weather `<canvas>` when `effectiveWeather !== "none"` instead of forcing a perpetual 30fps dust loop.
2. **Direct Book Page-Turning History (`TheaterWindow.tsx`)**:
   - Map each stage turn to a browsable folio page (`viewingTurnIndex`, `◀ 上一页 / 第 X / Y 页 / 下一页 ▶`, `ArrowLeft`/`ArrowRight` shortcuts, plus `回到最新页` jump), with forward & reverse GPU-composited 3D page-flip animations, instant text rendering on historical pages, and no accidental TTS replay when browsing past pages.
3. **Synthesized Tactile Storybook Foley (`Web/src/UI/Theater/theaterFoley.ts`)**:
   - Zero-asset Web Audio foley (isolated from TTS audio playback/leases) providing throttled feather-quill scratching on paper while typing, papery page-turn whoosh on page/chapter flips, crimson wax-seal thud + subtle brass chime on send, and delicate click/rustle feedback on choices, ribbons, drawers, and marginalia controls, paired with a quiet `器物音` toggle on the left footer.

### Phase 4 Verification Results

- `npm --prefix elaina-rs/Web run build` (`tsc`, all 14 build gates, `vite build` 2.42s) + `check-theater-stage.mjs`: **PASS**.
- **Startup sync**: Rebuilt & deployed `e:\Elaina\Startup\elaina-tauri-debug.exe` via `elaina-rs/scripts/deploy-debug.ps1 -SkipWeb` (SHA-256 `E95BE62FC16C5C37E5819B228617F0D2FE4C484C43B86071963A0A71BFB18C7B`, verified).
- **Remaining Limits**: Live frame pacing on physical Windows WebView2 and audible foley loudness balance remain for user verification in the synced Startup build.

### Phase 4.1: Remove Flat Pagination & Top Ribbons; Add Scroll-Boundary Page Flip & Right-Edge Bookmark Nodes

- Removed the flat `◀ 上页 / 下页 ▶` header pagination bar and the redundant top horizontal chapter ribbons (`I · ...`, `II · ...`) that compressed reading height and duplicated `目录`.
- Added vertical scroll-boundary page flipping (`onWheel` with intentional delta threshold + cooldown at top/bottom scroll bounds) so scrolling up/down at page edges naturally turns backward/forward through conversation history with 3D flip + paper rustle foley.
- Added a slim right-edge physical bookmark tab strip (zero vertical prose space consumed) showing Roman-numeral turn nodes with hover parchment excerpt tooltips for direct jump to any past conversation page.

- **Phase 4.1 Verification**: `npm --prefix elaina-rs/Web run build` (`vite build` 2.34s, all 14 gates) + `check-theater-stage.mjs` **PASS**; synced to `Startup/elaina-tauri-debug.exe` (SHA-256 `864C3E90976B0F743304D5DC203339C58641EE4A255D9382E78BEC623C52B3A7`, verified).

### Phase 4.2: Linear Silk-Thread Bookmark Rail & Calm Editorial Page-Turn Transition

- Replaced the chunky right-edge pentagon page tabs with a refined vertical linear antique-brass bookmark rail anchored directly along the **center spine gutter between the left and right pages** (like a real stitched book ribbon), featuring a draggable crimson-and-brass diamond bookmark cursor + silk tail that scrubs smoothly across all conversation pages with a live floating parchment preview opening to the right.
- Replaced the jarring whole-panel 3D `rotateY` page slam (which warped text and shook the bottom quill stationery) with a calm, high-readability editorial leaf transition (`translateX(±14px)` + `opacity` on the manuscript leaf only + a subtle sweeping parchment light-sheen overlay) while keeping the header and quill composer rock-steady.

- **Phase 4.2 Verification**: `npm --prefix elaina-rs/Web run build` (`vite build` 2.42s, all 14 gates) + `check-theater-stage.mjs` **PASS**; synced to `Startup/elaina-tauri-debug.exe` (SHA-256 `81776FC32B20EC690D059452CD25E87090733327EE4C4597AD90C4FF9FB59FF1`, verified).

---

## Phase 5: Branching Story Tree, Multi-Draft Regeneration, Inline Page Editing & Quill/Numpad Polish

### Scope

1. **Rust Story Tree & Multi-Version Drafts (`crates/core/src/runtime/theater.rs`)**:
   - Add backward-compatible `story_nodes: Vec<TheaterStoryNode>` and `active_leaf_id: Option<String>` to `TheaterSession` (auto-hydrating legacy linear sessions on load/write so existing `sessions.json` and `theater_rewind` stay 100% intact).
   - Add protocol write actions: `theater_edit_node` (in-place prose & user-prompt editing), `theater_select_node` (switch active timeline or pin branch point non-destructively), `theater_regenerate_node` (spawn a new sibling draft under the same parent using the shared streaming LLM/Lorebook pipeline or cycling alternate greetings for opening nodes), and `theater_delete_node` (prune a draft/subtree safely). Allow optional `parent_node_id` on `theater_send_turn` for seamless mid-tree branching.
   - Add Rust unit tests covering legacy hydration, sibling draft creation, in-place editing, branch switching, and subtree pruning.
2. **Protocol & API Bindings (`Web/src/Service/commandBus.ts`, `Web/src/Service/theaterApi.ts`)**:
   - Expose typed `editNode`, `selectNode`, `regenerateNode`, `deleteNode`, and optional `parentNodeId` on `sendTurn`.
3. **Storybook UI & Tactile Fixes (`Web/src/UI/Theater/TheaterWindow.tsx`, `TheaterBranchTree.tsx`, `TheaterFolio.css`)**:
   - **Feather Quill Resting Logic**: Park the idle feather quill neatly on the right margin above the wax seal away from the left placeholder; fade placeholder out on focus as the quill glides onto the writing baseline.
   - **Numpad & Arrow Page Turning**: Support `Numpad8`/`Numpad2`, `PageUp`/`PageDown`, `ArrowLeft`/`ArrowRight`, and boundary-aware `ArrowUp`/`ArrowDown` when not editing text.
   - **Per-Page Ink Marginalia & Multi-Draft Swipes**: Quiet hover-revealed `润色` (in-place manuscript editor), `重演` (sibling draft generation), `从此分岔` (branch here), and inline `‹ 稿 X/Y ›` sibling switcher on the chapter rubric row.
   - **Visual Story Branch Tree (`TheaterBranchTree.tsx`)**: Upgrade the `分支树` drawer with an interactive SVG-connected parchment story tree displaying all drafts & branches, highlighting the active path in crimson-gold, with one-click branch jump, branch-from-here, and draft pruning.

### Phase 5 Verification Results

- `cargo test -p elaina-core theater`: **PASS** (7 passed, 0 failed — including new `story_tree_supports_edit_branch_select_and_prune` covering hydration, in-place editing, sibling branch switching, and subtree pruning; 0 warnings in `elaina-core` lib).
- `npm --prefix elaina-rs/Web run build` (`tsc`, all 14 build gates, `vite build` 2.27s) + `check-theater-stage.mjs`: **PASS**.
- **Startup sync**: Rebuilt & deployed `e:\Elaina\Startup\elaina-tauri-debug.exe` via `elaina-rs/scripts/deploy-debug.ps1 -SkipWeb` (SHA-256 `8ED639BE4F117EF25E7AEFCFA513037EBAA6E08A688BCD0A110C9519C0C97ABD`, verified).
- **Remaining Limits**: Real LLM live regeneration streaming & multi-branch SVG graph ergonomics on deep sessions remain for desktop acceptance in the synced Startup build.

### Phase 5.1: LoadingScreen Central Star-Brooch Logo as Skip Trigger

- Converted the central `.loading-medallion` (Elaina Star-Brooch Halo + face portrait) into the single keyboard-focusable `<button data-skip-engine-loading>` with subtle hover scale/glow feedback and screen-reader `✦` label, removing the separate bottom-right `✦ 略过扉页 →` pill button and centering the progress status footer cleanly.

- **Phase 5.1 Verification**: `npm --prefix elaina-rs/Web run build` (`vite build` 2.35s, all 14 gates) + Playwright `check-loading-readiness.mjs` (13/13 checks at `520×520`) **PASS**; synced to `Startup/elaina-tauri-debug.exe` (SHA-256 `3406A24044617CE722C7D7EFECFD037780952353DF299B4C6E5736C97815A57F`, verified).

Commit:
- `feat(theater-grimoire): redesign Grimoire UI, add SillyTavern Codex, semantic typography, usage ledger, high-refresh stage, and Live2D prewarm`
