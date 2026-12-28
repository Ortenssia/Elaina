# Theater Card Workshop ("写卡工坊") Program Plan

## Scope & Goals
Integrate an end-to-end SillyTavern-compatible Character Card Authoring Workbench directly into Elaina Theater (`elaina-rs`), forming a complete **Author → Preview → Hot-Playtest → Lint → Export PNG/JSON/Workspace** loop with a built-in AI Card Copilot (reviewable Diff proposals, never silent overwrites) and external Agent source-directory interoperability.

### Phase 1 + Phase 2 Deliverables (Implemented Together)
1. **Rust Card Workshop Engine (`crates/core/src/service/performance/card_workshop.rs`)**:
   - **Standard V2/V3 Card JSON & PNG Encoder**:
     - `export_chara_card_json` (`chara_card_v2` & `chara_card_v3`, including `character_book`, `alternate_greetings`, `extensions.regex_scripts`, `extensions.world`, `extensions.extra_worlds`).
     - `encode_chara_card_png` (pure Rust using existing `crc32fast`, `flate2`, `base64`; embeds both `chara` V2 and `ccv3` V3 `tEXt` chunks before `IEND`, strips stale chunks, synthesizes a valid fallback parchment PNG when no cover is set, round-trip verified with `parse_imported_card_bytes`).
   - **Real-BPE Token Budget & Static Linter (`lint_character_card`)**:
     - Computes per-field BPE token breakdown (`description`, `personality`, `scenario`, `systemPrompt`, `postHistoryInstructions`, `mesExample`, `firstMes`, `constantLorebook`, `selectiveLorebook`, `alwaysOnTotal`).
     - Checks missing required fields, heavy always-on token load, unclosed `{{...}}` CBS macros, dead lorebook entries (enabled non-constant with 0 keys), invalid `fancy_regex` syntax in card regex scripts, and remote external image links inside HTML widgets.
   - **Built-in AI Card Copilot Protocol (`build_card_copilot_messages`, `parse_card_copilot_reply`)**:
     - Produces conversational guidance plus structured reviewable proposals (`set_field`, `set_tags`, `add_greeting`, `update_greeting`, `upsert_lorebook`, `delete_lorebook`, `upsert_regex`).
   - **Source Workspace Directory Interop (`export_card_workspace_dir`, `import_card_workspace_dir`)**:
     - Exports/imports human- and external-Agent-friendly card source files (`card.json`, `description.md`, `scenario.md`, `greetings/*.md`, `worldbook/*.md`, `regex.json`) using caller-selected directory paths (no hard-coded paths).
2. **Rust Theater Runtime & IPC (`crates/core/src/runtime/theater.rs`, `commandBus.ts`, `theaterApi.ts`)**:
   - Commands: `theater_save_card`, `theater_duplicate_card`, `theater_lint_card`, `theater_export_card`, `theater_copilot_chat`, `theater_generate_card_cover`, `theater_export_card_workspace`, `theater_import_card_workspace`.
3. **Frontend 3-Column Card Workshop Studio (`Web/src/UI/Theater/TheaterCardWorkshop.tsx`, `TheaterWindow.tsx`)**:
   - Accessible from the Theater header (`工坊`), harmonized with Elaina's Grimoire aesthetic.
   - Left rail: Card switcher (`+ 新建` / `复刻二创`), 6 section tabs (`基础设定` / `开场白` / `世界书` / `正则与轻前端` / `立绘与封面` / `体检与导出`), live always-on BPE Token budget meter + lint badge.
   - Center canvas: Full structured editors, inline AI micro-actions (`扩写` / `去套话` / `拆进世界书`), 3 one-click light-frontend templates (SMS bubbles / Parchment letter / Compact stat bar) with live zero-iframe `TheaterLightShadowWidget` preview, local `.txt`/`.md` material import, cover upload + AI cover generation, static lint report + PNG/JSON download + workspace directory sync.
   - Right rail: Built-in **AI 写卡副驾驶** chat with structured Diff cards (`采纳写入` / `忽略` / `全部采纳`) + 1-click **`一键热试玩`** launching a live Theater session on the current card draft.

## Affected Surfaces
- `elaina-rs/crates/core/src/service/performance/card_workshop.rs` (new)
- `elaina-rs/crates/core/src/service/performance/mod.rs`
- `elaina-rs/crates/core/src/runtime/theater.rs`
- `elaina-rs/Web/src/Service/commandBus.ts`
- `elaina-rs/Web/src/Service/theaterApi.ts`
- `elaina-rs/Web/src/UI/Theater/TheaterCardWorkshop.tsx` (new)
- `elaina-rs/Web/src/UI/Theater/TheaterWindow.tsx`
- `elaina-rs/Web/scripts/check-theater-stage.mjs`
- `elaina-rs/Docs/STATUS.md`

## Path & OS Compatibility Check
- Zero hard-coded paths; workspace directory import/export uses explicit user-provided paths and `std::path::Path`.
- PNG encoding, linting, and BPE counting are 100% pure Rust, cross-platform across Windows/Linux/macOS.

## Verification Plan
- `cargo test --manifest-path E:\Elaina\elaina-rs\Cargo.toml -p elaina-core --lib card_workshop`
- `cargo test --manifest-path E:\Elaina\elaina-rs\Cargo.toml -p elaina-core --lib runtime::theater`
- `npm --prefix E:\Elaina\elaina-rs\Web run build` (`tsc` + 14 gates including `check:docs` + `vite build`)
- `node E:\Elaina\elaina-rs\Web\scripts\check-theater-stage.mjs`
- Sync `Startup/elaina-tauri-debug.exe` via `deploy-debug.ps1 -NoRestart -SkipWeb`.

## Rollback & Follow-up Risks
- Built-in AI Copilot proposal quality depends on the configured LLM; strict JSON/fence fallback parsing ensures malformed tool output degrades cleanly to plain text advice without mutating user drafts.
- Live visual ergonomics, PNG import into external SillyTavern instances, and AI cover generation latency require user interactive inspection after automated verification.

## Verification Results (2026-12-23)
- **Automated Checks**:
  - `cargo test --manifest-path E:\Elaina\elaina-rs\Cargo.toml -p elaina-core --lib card_workshop`: **PASS** (V2/V3 PNG encode + `parse_imported_card_bytes` round-trip, static linter + real-BPE token breakdown, Copilot JSON/fallback parser, lossless source workspace directory export & reload).
  - `cargo test --manifest-path E:\Elaina\elaina-rs\Cargo.toml -p elaina-core --lib runtime::theater`: **PASS** (22/22 tests passed).
  - `npm --prefix E:\Elaina\elaina-rs\Web run build`: **PASS** (`tsc`, all 14 gates including `check:docs`, and `vite build` 2.93s).
  - `node E:\Elaina\elaina-rs\Web\scripts\check-theater-stage.mjs`: **PASS** (18/18 suites including lazy `TheaterCardWorkshop` mount, Shadow DOM preview, reviewable proposal adoption, and export/workspace IPC wiring).
- **Real-run & Startup Sync Result**:
  - Debug: `Startup/elaina-tauri-debug.exe` (`57.5 MB`, SHA-256 `598A4DE809A770A20EDE2FE46DF181C910C428858668154D4E2C2F561ACA936C`, deployed via `deploy-debug.ps1 -NoRestart -SkipWeb` in 32s).
  - Live desktop UI ergonomics, external SillyTavern PNG import verification, AI Copilot live generation quality, and AI cover drawing latency await interactive user testing; Release build (`Startup/elaina-tauri.exe`) pending user confirmation.
- **Problems Encountered**: Fixed `RegexPlacement` enum match variants in `card_workshop.rs` before final green build.
- **Commit**: Pending user review / workspace commit.
