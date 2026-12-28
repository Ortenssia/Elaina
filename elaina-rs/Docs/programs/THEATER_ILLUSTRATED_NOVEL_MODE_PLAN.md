# Theater Illustrated Novel Reading Mode v1 Plan

**Status**: Completed & Verified (2026-12-29) — Illustrated Novel Reading Mode v1 shipped and Debug deployed to `Startup/elaina-tauri-debug.exe`.
**Aligned With**: [THEATER_ARCHITECTURE.md](../reference/THEATER_ARCHITECTURE.md) and [ENGINEERING_GUIDE.md](../ENGINEERING_GUIDE.md).

## Scope

Upgrade inline illustrations and narrative visual cards inside Theater into a pure-frontend **Illustrated Novel Reading Mode** without modifying backend schemas, card/preset contracts, or LLM prompts:

1. **Layout Variants & Alternating CSS Float Wrapping**:
   - Floating inset illustrations (`float: left` / `float: right`) alternating automatically across paragraphs on desktop viewports (`>= 640px`) so story prose wraps naturally around the artwork and resumes full column width below; degrade cleanly to full-width block presentation on narrow/mobile viewports (`< 640px`).
   - Wide banner illustrations (auto-selected when `width / height >= 1.45` or user-toggled) and full-span spread CG layouts.
   - One-click **pure-text reading toggle** (`text_only`) that cleanly hides inline illustrations during reading without mutating saved turn records.
2. **7 Theme-Adaptive Frame Styles + Auto Genre Matching**:
   - `auto`: resolves dynamically from active card genre/theme metadata.
   - `polaroid`: taped white photo border, slight rotation, and handwritten-style caption/date for campus and slice-of-life stories.
   - `editorial`: clean magazine photography presentation for modern and urban narratives.
   - `parchment`: aged parchment matte with antique brass hairline border for fantasy settings.
   - `ink`: rice-paper wash with ink border styling for xianxia and eastern classical settings.
   - `dossier`: casefile photograph with index stamp and annotation styling for mystery and suspense.
   - `holo`: hairline cyan frame with subtle telemetry badge for sci-fi narratives.
   - `minimal`: restrained, borderless presentation.
3. **Zero Layout Shift (CLS-Safe), Per-Illustration Override & High-Res Lightbox**:
   - Reserve explicit `aspect-ratio` containers parsed from `item.size` (falling back to a deterministic default ratio) prior to image decode, fading images in smoothly on load.
   - Open the top-level centered host `TheaterLightboxOverlay` on click.
   - Support per-illustration quick layout overrides (`Float L`, `Float R`, `Banner`, `Spread`) persisted locally in frontend storage without changing backend persistence schemas.
4. **Strict Non-Goals for v1**:
   - Zero changes to character card, preset, or LLM output protocols.
   - Zero extra model calls and zero changes to automatic image-generation triggers.

## Affected Surfaces

- `elaina-rs/Web/src/UI/Theater/TheaterInlineIllustrationCard.tsx`
- `elaina-rs/Web/src/UI/Theater/renderers/{GrimoirePageRenderer.tsx,TavernCompatRenderer.tsx}`
- `elaina-rs/Web/src/UI/Theater/{TheaterManuscriptStage.tsx,TheaterFolio.css,theaterTypography.ts,TheaterTopBar.tsx}`
- `elaina-rs/Web/src/UI/Theater/Codex/TypographyTab.tsx`
- `elaina-rs/Web/scripts/{check-theater-stage.mjs,check-theater-compat-runtime.mjs}`
- `elaina-rs/Docs/programs/THEATER_ILLUSTRATED_NOVEL_MODE_PLAN.md`
- `elaina-rs/Docs/STATUS.md`

## Path/OS Compatibility Check

- Pure React, TypeScript, CSS (`float`, `aspect-ratio`, media queries), and frontend `localStorage` preferences; zero OS-specific code or hard-coded paths; responsive across desktop WebView2/WebKitGTK/WKWebView and mobile Android WebView (`390x844` zero horizontal overflow).

## Implementation Steps

1. **Wave 1 (Planning & Registration)**: Author this planning record and register it in `elaina-rs/Docs/STATUS.md`.
2. **Wave 2 (Frontend Implementation)**:
   - Extend `theaterTypography.ts` and `Codex/TypographyTab.tsx` with reading layout preferences (`illustrated` vs `text_only`), frame style selector (`auto` + 7 curated styles), and local per-illustration layout override storage.
   - Upgrade `TheaterInlineIllustrationCard.tsx` and `TheaterFolio.css` with alternating desktop `float: left` / `float: right` wrapping (`>= 640px`), narrow-screen block fallback, wide-banner aspect auto-detection (`>= 1.45`), spread CG framing, 7 theme-adaptive frame treatments, CLS-safe `aspect-ratio` reservation, smooth fade-in, quick layout override pills, and host `TheaterLightboxOverlay` click promotion.
   - Wire `GrimoirePageRenderer.tsx`, `TavernCompatRenderer.tsx`, `TheaterManuscriptStage.tsx`, and `TheaterTopBar.tsx` / reader controls with the 1-click pure-text reading toggle and genre-to-frame `auto` resolver.
   - Add regression assertions to Theater verification scripts.
3. **Wave 3 (Verification & Debug Deploy)**: Run full Web build, Playwright compat checks (desktop + `390x844` mobile), Debug `cargo build -p elaina-tauri`, and atomic deploy to `Startup/elaina-tauri-debug.exe` (Release untouched).

## Verification

- `npm --prefix elaina-rs/Web run build` (`tsc`, all 14+ gates incl. `check:docs`, `check:theater-unit`, `vite build`)
- `npm --prefix elaina-rs/Web run check:theater-compat` (desktop + mobile `390x844` zero horizontal overflow)
- `ELAINA_SKIP_WEB_BUILD=1 cargo build -p elaina-tauri` (Debug)

## Real-Run Plan

- Verify TypeScript compilation, static Theater stage contracts, and headless Chromium Playwright compat scenarios (both desktop and `390x844` mobile zero-overflow checks), plus Windows Debug Tauri compilation. Perceived visual aesthetic across all 7 frame styles and interactive desktop float-wrap ergonomics remain for user visual confirmation.

## Startup Sync Plan

- Debug-first only: deploy verified Debug build to repository-root `Startup/elaina-tauri-debug.exe` via `elaina-rs/scripts/deploy-debug.ps1 -SkipWeb` (leaving `Startup/elaina-tauri.exe` release artifact untouched).

## Rollback/Follow-up Risks

- Because `text_only` and per-illustration layout overrides are strictly frontend display state, toggling or reverting leaves all persisted `Data/Theater/` session turns and illustrations untouched.
- CSS floats must clear cleanly at section/speaker boundaries and interactive widget blocks (`flow-root` / clearfix) so subsequent status cards, buttons, or sandbox iframes never collide with floated artwork.

## Result Record

- **Changed**: Added `renderers/illustratedNovelStyle.ts` (`auto` genre-to-frame resolver + 7 theme-adaptive frame styles: `polaroid`, `editorial`, `parchment`, `ink`, `dossier`, `holo`, `minimal`, plus wide-banner auto-detection `>= 1.45` and CLS-safe `aspect-ratio` parsing); upgraded `renderers/TheaterInlineIllustrationCard.tsx`, `renderers/theaterTurnBlocks.tsx`, `renderers/GrimoirePageRenderer.tsx`, `renderers/TavernCompatRenderer.tsx`, `TheaterManuscriptStage.tsx`, `TheaterFolio.css`, `theaterTypography.ts`, and `Codex/TypographyTab.tsx` with alternating desktop CSS float wrapping (`>= 640px`), mobile full-width fallback, 1-click `text_only` toggle, local per-illustration layout overrides (`Float L` / `Float R` / `Banner` / `Spread`), and host `TheaterLightboxOverlay` click promotion.
- **Verified**: `npm --prefix elaina-rs/Web run build` (`tsc`, all 14+ gates incl. `check:docs` [249 links / 57 files], `check:theater-unit`, `vite build` — `TypographyTab` 21.70 kB, `TheaterWindow` 1,151.09 kB), `npm --prefix elaina-rs/Web run check:theater-compat` (Playwright desktop + `390x844` mobile zero horizontal overflow; vendor gzip `142.7 KB / 700 KB`), and Debug `cargo build -p elaina-tauri` — **PASS**.
- **Real-run result**: Automated Web build, pure-Node checks, headless Chromium Playwright desktop + `390x844` mobile zero-overflow checks, and Windows Debug compilation passed; perceived aesthetic across all 7 frame styles and interactive desktop float-wrap ergonomics remain for user visual confirmation.
- **Startup sync result**: deployed (`Startup/elaina-tauri-debug.exe`, 76.0 MB, SHA-256 `8CA7338768A144BA80DC0BC71BEE8B8B9127E583FA22F5F4777E544219B3A7A5`, relaunched cleanly after stopping PID 28576; Release `Startup/elaina-tauri.exe` untouched).
- **Problems encountered**: None.
- **Remaining risks/follow-up**: Monitor CSS float clearing around custom card widgets on varied viewport widths; all layout overrides remain purely frontend display state with zero impact on persisted session turns.
- **Commit**: `feat(theater): add pure-frontend Illustrated Novel reading mode with CSS float wrap and 7 genre frames`
