# Theater Audit Remediation Plan (Waves 1–3)

**Status**: Tracks 1–25 Completed & Verified (2026-12-30); Debug deployed to `Startup/elaina-tauri-debug.exe`. Follow-up dual-track UI/rendering convergence is tracked in [THEATER_DUAL_TRACK_CONVERGENCE_PLAN.md](./THEATER_DUAL_TRACK_CONVERGENCE_PLAN.md).

## Scope

Execute a coordinated 4-track remediation across documentation, Rust core/runtime/infra, Web frontend/sandbox, and CI/hygiene/Android packaging to resolve all verified P0/P1 audit findings:

1. **Track 1 — Documentation Governance (`elaina-rs/Docs/**`)**:
   - Archive completed standalone Theater/stage plans (`GALGAME_NATIVE_STAGE_AND_VOICE_ARCHITECTURE_PLAN.md`, `WANDERING_WITCH_UI_AND_LATENCY_PLAN.md`, `THEATER_CARD_WORKSHOP_PLAN.md`) to `Docs/archive/` and index them in `Docs/archive/README.md`.
   - Trim the four over-cap (`>800` lines) Theater plans by moving completed historical execution records verbatim to `Docs/archive/<NAME>_HISTORY.md`:
     - `THEATER_TAVERN_DYNAMIC_STAGE_PLAN.md` (3,713 lines -> `archive/THEATER_TAVERN_DYNAMIC_STAGE_HISTORY.md`)
     - `BREATHING_COMPANION_REDESIGN_PLAN.md` (2,328 lines -> `archive/BREATHING_COMPANION_REDESIGN_HISTORY.md`)
     - `THEATER_GOVERNANCE_AND_LIGHTWEIGHT_PLAN.md` (1,057 lines -> `archive/THEATER_GOVERNANCE_AND_LIGHTWEIGHT_HISTORY.md`)
     - `THEATER_PRESET_WORLDBOOK_CODEX_PLAN.md` (1,010 lines -> `archive/THEATER_PRESET_WORLDBOOK_CODEX_HISTORY.md`)
   - Sync `Docs/STATUS.md` (retire stale Phase 1 Stardust removal text, update chunk sizes to actual `index-*.js` ~374 KB / `TheaterWindow-*.js` ~1,111 KB, remove stale 52-warning and drawing/Hub Playwright claims, reconcile `Active Programs` with actual `programs/*.md`).
   - Update `Docs/ENGINEERING_GUIDE.md` ("When To Read More" Theater subsystem routing), update `Docs/README.md`, create concise `Docs/reference/THEATER_ARCHITECTURE.md`, and clean up stale status headers/paths in `THEATER_CONSCIOUSNESS_PLAN.md`, `THEATER_WORLD_SYSTEM_PLAN.md`, and `THEATER_SPRESET_AND_TAVERN_HELPER_RUNTIME_PLAN.md`.
2. **Track 2 — Rust Core, Runtime & Infra Hardening (`elaina-rs/crates/**`)**:
   - Extract shared `crates/core/src/runtime/theater/sidecar_llm.rs` and fix `universal_state.rs` missing `sidecar_thinking_mode_for` (`None` -> proper thinking mode guard).
   - Add explicit Android/mobile `AppError::Unsupported` guards for `open_card_gallery_dir` (`runtime/theater/mod.rs`) and `theater_colab_*` dispatch actions (`runtime/theater/dispatch.rs` / `colab_comfy.rs`).
   - Extract shared SSRF/HTTP guard into `crates/core/src/infra/net_ssrf.rs` and unify `infra/sandbox_protocol.rs` and `service/performance/asset_updater.rs` (preserving RFC 2544 TUN Fake-IP support and embedded-credentials rejection while fixing `service` vs `infra` boundary duplication).
   - Move `MANUAL_MEMORY_TABLE_EDITS` and `MANUAL_UNIVERSAL_EDITS` out of process-global `OnceLock` maps onto `TheaterManager` and deduplicate `*_local` 3-way patcher helpers across `universal_state.rs` and `memory_ops.rs`.
   - Fix `delete_card()` data lifecycle leaks: unlink unreferenced card avatar PNGs and add `MediaDiskCache::delete_by_card()` (with an index on `entries(card_id)`).
   - Gate `PostgresMemoryRepository` test modules behind `#[cfg(feature = "postgres")]` so `cargo test -p elaina-core --no-default-features` compiles cleanly.
   - Clear the 3 live compiler warnings and extract `crates/core/src/service/performance/output_parser.rs` (from `prompt_assembler.rs`) and `crates/core/src/runtime/theater/world_context.rs` (from `helpers.rs`).
   - Add a hermetic temp-SQLite `ELAINA_DATABASE_URL` RAII env guard (`ScopedEnvSqliteDb`) in `crates/core/src/infra/loader/bootstrap.rs` tests, and preserve both `[primary_provider/primary_model]` and `fallback [fb_provider/fb_model]` errors in `crates/core/src/runtime/theater/persona_analyzer.rs::invoke_persona_analyzer_llm`.
3. **Track 3 — Web Frontend & Sandbox Consolidation (`elaina-rs/Web/src/**`)**:
   - Add `"slash_command"` to `RegexPlacement` across `theaterApi.ts`, `TheaterCardWorkshop.tsx`, and `Codex/RegexTab.tsx`.
   - Unify `isMvuVariableUpdateDebugScriptLike` (aligning `theaterApi.ts` with `theaterDisplayRegex.ts`) and `inferUniversalStatusTheme` (aligning with Rust `domain/stage/universal_state.rs`).
   - Fix user-facing cap label mismatch in `TheaterPersonaAnalyzerPanel.tsx` (`8` -> `16` matching `{worldRules.length}/16`).
   - Wire `sandbox_proxy_cache_stats` and disk-cache purge (`includeDisk: true`) in `commandBus.ts` and Theater UI.
   - Fix synchronous render-time mutation of module-global `boundHandlers` in `stores/theaterSessionStore.ts` (and sibling `stores/`).
   - Deduplicate HTML entity helper in `theaterRichText.ts`, split `theaterApi.ts` (types + helpers with re-exports), split `TheaterPersonaAnalyzerPanel.tsx` subviews, extract pure helper modules from `Sandbox/host.ts`, and prune verified unused exports.
4. **Track 4 — CI, Hygiene & Android Packaging (`.github/`, `elaina-rs/scripts/`, `elaina-rs/Web/scripts/`, `crates/theater-android/`, root config)**:
   - Fix `.github/workflows/android-theater-apk.yml` dead-variable `USE_RELEASE` signing branch so `build_profile=auto` without keystore secrets uses debug signing instead of random ad-hoc release keys.
   - Tighten `crates/theater-android/tauri.conf.json` `assetProtocol.scope` (replacing wide-open `["**"]`).
   - Wire pure-Node Theater checks into `elaina-rs/Web/package.json` (`check:theater-unit` invoked by `build`) and add Theater Rust test coverage to `.github/workflows/release.yml` and `.github/workflows/android-theater-apk.yml`.
   - Harden `elaina-rs/scripts/check-planning-record.mjs` (`--diff-filter=ACDMR`), `Web/scripts/check-release-gate.mjs` (check all 5 workspace crates + `crates/theater-android/tauri.conf.json`), `Web/scripts/check-core-boundaries.mjs` (lock `domain/stage` purity), and `Web/scripts/check-theater-worldinfo-event.mjs` (replace hard-coded local card path/title with env-var opt-in or synthetic fixture).
   - Add `elaina-rs/Web/knip.json`, tighten `.gitignore` and `.ignore` (`.oil-ui/`, `.venv/`, `.ruff_cache/`, `elaina-rs/crates/theater-android/gen/android/`), and align root `build.ps1` with `build.py` (`elaina-rs/scripts/deploy-debug.ps1`). Do not delete user `.oil-ui/` or existing local backup files.

## Affected Surfaces

- **Docs**: `elaina-rs/Docs/{README.md,STATUS.md,ENGINEERING_GUIDE.md}`, `elaina-rs/Docs/reference/THEATER_ARCHITECTURE.md` (new), `elaina-rs/Docs/programs/{THEATER_*,BREATHING_COMPANION_REDESIGN_PLAN.md,GALGAME_NATIVE_STAGE_AND_VOICE_ARCHITECTURE_PLAN.md,WANDERING_WITCH_UI_AND_LATENCY_PLAN.md}`, `elaina-rs/Docs/archive/{README.md,*_HISTORY.md,*}`.
- **Rust**: `elaina-rs/crates/core/src/{infra/{net_ssrf.rs,sandbox_protocol.rs,media_disk_cache.rs,database/mod.rs,loader/bootstrap.rs},service/performance/{asset_updater.rs,prompt_assembler.rs,output_parser.rs},runtime/theater/{mod.rs,dispatch.rs,helpers.rs,world_context.rs,sidecar_llm.rs,persona_analyzer.rs,universal_state.rs,memory_ops.rs,colab_comfy.rs}}`, `postgres`-dependent `#[cfg(test)]` modules across `crates/core/src/` & `crates/core/tests/lumos_handbook.rs`.
- **Web**: `elaina-rs/Web/src/{Service/{commandBus.ts,theaterApi.ts,theaterApi*},Sandbox/host.ts,UI/Theater/{TheaterPersonaAnalyzerPanel.tsx,TheaterCardWorkshop.tsx,theaterRichText.ts,Codex/RegexTab.tsx,stores/*}}`, `elaina-rs/Web/{package.json,knip.json}`.
- **CI/Scripts/Android/Root**: `.github/workflows/{android-theater-apk.yml,release.yml}`, `elaina-rs/crates/theater-android/tauri.conf.json`, `elaina-rs/scripts/check-planning-record.mjs`, `elaina-rs/Web/scripts/{check-release-gate.mjs,check-core-boundaries.mjs,check-theater-worldinfo-event.mjs}`, `.gitignore`, `.ignore`, `build.ps1`.

## Path/OS Compatibility Check

- Zero hard-coded drive letters, user directories, or OS-specific path separators; all file paths resolve via runtime helpers, relative workspace paths, or explicit environment opt-ins.
- Android/mobile unsupported desktop operations (`open_card_gallery_dir`, `colab_comfy`) return explicit `AppError::Unsupported` behind `#[cfg]` / platform boundaries instead of failing at runtime via `xdg-open` or silent no-ops.
- SSRF/proxy validation works identically across Windows, Linux, macOS, and Android, preserving Clash/Mihomo RFC 2544 TUN Fake-IP handling.

## Implementation Steps

1. **Wave 1 (Planning Gate)**: Author and verify this planning record (`THEATER_AUDIT_REMEDIATION_PLAN.md`) before any code, script, CI, or governance edit starts.
2. **Wave 2 (Parallel Execution across 4 Non-Overlapping Tracks)**:
   - Track 1 (`docs-auditor`): Archive completed standalone plans, trim >800-line plans to `archive/<NAME>_HISTORY.md`, sync `STATUS.md` / `ENGINEERING_GUIDE.md` / `Docs/README.md`, author `Docs/reference/THEATER_ARCHITECTURE.md`, and run `check:docs`.
   - Track 2 (Rust): Implement shared `sidecar_llm.rs`, Android `Unsupported` guards, shared `infra/net_ssrf.rs`, `TheaterManager`-scoped manual edit maps + deduplicated 3-way patchers, `delete_card()` avatar/disk-cache cleanup, `feature = "postgres"` test gating, warning cleanup, and `output_parser.rs` / `world_context.rs` extractions.
   - Track 3 (Web): Fix Rust-to-TS drift (`RegexPlacement`, MVU debug detector, theme inference, rule-cap label), wire disk-cache stats/purge, remove render-time store mutations, deduplicate HTML entity decoding, split `theaterApi.ts` / `TheaterPersonaAnalyzerPanel.tsx` / `Sandbox/host.ts`, and prune verified unused exports.
   - Track 4 (CI/Hygiene/Android): Fix Android CI signing branch and `assetProtocol.scope`, wire pure-Node Theater checks into `Web/package.json` and Rust Theater tests into CI workflows, harden planning/release/boundary/worldinfo scripts, add `Web/knip.json`, update `.gitignore`/`.ignore`, and align `build.ps1`.
3. **Wave 3 (Integrated Verification & Debug-First Deploy)**: Run full Rust, Web, Theater unit/runtime/corpus, and docs/release gates, rebuild Debug `elaina-tauri` (Release untouched), and sync `Startup/elaina-tauri-debug.exe` when unlocked.

## Verification

- Documentation: `npm --prefix elaina-rs/Web run check:docs`
- Rust (default & Android profile):
  - `ELAINA_SKIP_WEB_BUILD=1 cargo check --workspace --all-targets`
  - `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-core --lib`
  - `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-core --no-default-features --lib`
  - `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-core --tests` (relevant `theater_*` integration suites)
  - `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-tauri --lib`
  - `ELAINA_SKIP_WEB_BUILD=1 cargo check -p elaina-theater-android`
- Web & Theater gates:
  - `npm --prefix elaina-rs/Web run build` (including `tsc`, `check:theater-unit`, `check:release-gate`, `check:core-boundaries`, `check:docs`, and `vite build`)
  - `node elaina-rs/Web/scripts/check-theater-stage.mjs`
  - `node elaina-rs/Web/scripts/check-theater-compat-runtime.mjs`
  - `node elaina-rs/Web/scripts/check-theater-corpus-compat.mjs`

## Real-Run Plan

- Execute all automated Rust unit/integration suites (including `--no-default-features` Android profile), pure-Node Theater checks, headless Playwright sandbox checks (`check-theater-compat-runtime.mjs`), and a Debug Tauri build (`cargo build -p elaina-tauri`) with background verification. Live desktop visual ergonomics, Android physical device installation, and live upstream provider latency remain for user interactive verification.

## Startup Sync Plan

- Debug-first only: deploy verified Debug build to repository-root `Startup/elaina-tauri-debug.exe` via `elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb` (leaving `Startup/elaina-tauri.exe` release artifact untouched).

## Rollback/Follow-up Risks

- Each track modifies disjoint surfaces and can be reverted independently without schema migration or user data loss.
- Moving completed history to `archive/<NAME>_HISTORY.md` preserves every historical verification record verbatim while restoring `<800`-line compliance on active `programs/*.md` files.
- Splitting `theaterApi.ts` and `TheaterPersonaAnalyzerPanel.tsx` uses barrel re-exports to preserve all existing caller imports and test script expectations.
- `MediaDiskCache::delete_by_card()` and avatar unlinking must verify no remaining card references the same avatar path before removing files on disk.

---

## Track 5 Planning Record: Sidecar Cancellation & Consecutive-Failure Circuit Breaker

- **Scope**: Prevent long-running or failing multi-task Theater persona analyzer queues (for example, 29-task RUBY sidecar suites) from burning retries or hanging turns without user control:
  1. **Rust cancellation & circuit breaker (`crates/core/src/runtime/theater/`)**:
     - Track per-session `tokio::sync::watch` cancellation channels on `TheaterManager` and expose the `theater_cancel_persona_analyzer` write command in `dispatch.rs`.
     - Abort in-flight `call_sidecar_llm_streaming_with_timeout` streams immediately via `tokio::select!` on cancellation.
     - Check cancellation before each queued task and retry, preserving already-completed task progress and emitting a `"cancelled"` analyzer status event.
     - Add a 2-consecutive-failure circuit breaker that halts remaining multi-task analyzer queues early instead of retrying all remaining tasks after repeated provider/proxy failures.
  2. **Web abort control & event handling (`elaina-rs/Web/src/`)**:
     - Expose `cancelPersonaAnalyzer(sessionId)` in `Service/commandBus.ts` and `Service/theaterApi.ts` (within `check:protocol`).
     - Render a prominent abort button in `UI/Theater/TheaterPersonaAnalyzerPanel.tsx` (localized stop/abort action label) while analyzer execution is active, and handle `"cancelled"` runtime events cleanly without losing completed task output.
- **Affected surfaces**: `elaina-rs/crates/core/src/runtime/theater/{mod.rs,dispatch.rs,sidecar_llm.rs,persona_analyzer.rs}`, `elaina-rs/Web/src/Service/{commandBus.ts,theaterApi.ts,theaterApi*}`, `elaina-rs/Web/src/UI/Theater/{TheaterPersonaAnalyzerPanel.tsx,TheaterWindow.tsx}`, `elaina-rs/Web/scripts/check-theater-stage.mjs`.
- **Path/OS compatibility check**: Pure async Rust (`tokio::sync::watch` + `tokio::select!`) and React/TypeScript IPC; zero OS-specific code or hard-coded paths; works identically on desktop and Android.
- **Implementation steps**:
  1. Add per-session cancellation registry on `TheaterManager`, wire `theater_cancel_persona_analyzer` in `dispatch.rs`, plumb cancellation into `sidecar_llm.rs` (`tokio::select!`) and `persona_analyzer.rs` (pre-task/pre-retry checks, progress preservation, `"cancelled"` event, and 2-consecutive-failure circuit breaker), plus focused Rust unit tests.
  2. Wire `cancelPersonaAnalyzer(sessionId)` in `commandBus.ts` / `theaterApi.ts`, add the running-state abort button in `TheaterPersonaAnalyzerPanel.tsx`, handle `"cancelled"` events, and update protocol/stage checks.
  3. Run full Web + Rust verification, rebuild Debug `elaina-tauri`, and deploy atomically to `Startup/elaina-tauri-debug.exe` (Release untouched).
- **Verification**:
  - `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-core --no-default-features --lib runtime::theater`
  - `ELAINA_SKIP_WEB_BUILD=1 cargo check --workspace --all-targets`
  - `npm --prefix elaina-rs/Web run build` (including `tsc`, `check:protocol`, `check:theater-unit`, `check:docs`, `vite build`)
  - `node elaina-rs/Web/scripts/check-theater-stage.mjs`
- **Real-run plan**: Deterministic Rust unit tests covering mid-stream `tokio::select!` abort, multi-task cancellation preserving prior progress + `"cancelled"` event, and 2-consecutive-failure circuit breaker halt, plus full Web build and Windows Debug executable compilation; interactive live abort button ergonomics remain for user desktop confirmation.
- **Startup sync plan**: Build Debug `elaina-tauri` and atomically deploy to repository-root `Startup/elaina-tauri-debug.exe` via `elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb` (leaving `Startup/elaina-tauri.exe` release artifact untouched).
- **Rollback/follow-up risks**: Cancellation tokens must be scoped/cleaned up per session run (generation ID or fresh sender per run) so a prior cancel signal never aborts a subsequent fresh analysis run; circuit breaker must reset its consecutive-failure counter upon any successful task.

---

## Track 6 Planning Record: Phase 5.1 Closure (P0–P1 Review Findings)

- **Scope**: Close 3 P0 and 2 P1 findings from the independent Phase 5.1 verification review across Rust prompt assembly, consciousness sidecar budgeting, world-laws telemetry, and Theater UI:
  1. **P0-1 — Budget-tier world cue caps in final prompt assembly (`crates/core/src/service/performance/prompt_assembler.rs`, `domain/stage/budget.rs`, `runtime/theater/helpers.rs`)**:
     - Replace hard-coded 120-char / 160-token `WORLD_INFERENCE_MAX_CUE_CHARS` / `WORLD_INFERENCE_MAX_CUE_TOKENS` rejection in `prompt_assembler.rs` with the active `TheaterBudgetTier` limits from `domain/stage/budget.rs` (`light` 360c / 256t, `standard` 768c / 512t, `deep` 1536c / 1024t) so longer tier-permitted cues are not silently dropped at final assembly.
  2. **P0-2 — Honest Play Mode & native RUBY runtime status display (`Web/src/UI/Theater/TheaterPersonaAnalyzerPanel.tsx`)**:
     - Surface real runtime status in the Play Mode panel (world-inference state, world-laws count, preserved native RUBY task count, four-part consciousness active vs deferred to native RUBY, and active context budget) and remove the misleading zero-extra-calls claim on Original Mode when card-native RUBY tasks are active.
  3. **P0-3 — Hard total input token cap on consciousness sidecar requests (`crates/core/src/runtime/theater/persona_analyzer.rs`)**:
     - Enforce `consciousness_total_input_tokens` (`16K` / `64K` / `128K`) deterministically on final assembled sidecar `messages` before dispatching the LLM request, trimming lowest-priority older context while preserving system instructions and latest delta turns.
  4. **P1-1 — Full vs truncated lorebook coverage metrics (`crates/core/src/domain/stage/world_laws.rs`, `runtime/theater/world_laws_ops.rs`, `Web/src/Service/theaterTypes.ts`, `Web/src/UI/Theater/persona/WorldLawsAndObligationsSection.tsx`)**:
     - Add `fullEntryCount`, `truncatedEntryCount`, and `fullCoveragePct` to `WorldLawsDistillationPreview` so users can distinguish wholly included lorebook entries from truncated ones.
  5. **P1-2 — Resource account creation UI & contract links to World Laws / Offstage Agendas (`crates/core/src/runtime/theater/{dispatch.rs,world_laws_ops.rs,mod.rs}`, `Web/src/Service/{commandBus.ts,theaterApi.ts}`, `Web/src/UI/Theater/persona/WorldLawsAndObligationsSection.tsx`)**:
     - Wire `theater_upsert_resource_account` (and `linkedWorldLawIds`/`linkedAgendaIds` serde aliases on obligation upsert) and add concise account creation controls plus `linkedWorldLawIds` and `linkedAgendaIds` selectors on contract creation so settling an obligation can debit accounts and extinguish linked offstage agendas end-to-end.
  6. **Completion Notification Bubble Chime (`crates/tauri/src/completion_bubble.rs`)**:
     - Play a gentle, synthesized in-memory 16-bit PCM WAV chime via Win32 `PlaySoundW` (`SND_MEMORY | SND_ASYNC | SND_NODEFAULT`, cached `'static` buffer; clean no-op on non-Windows) strictly when the desktop completion or error bubble actually displays (after foreground suppression), using a warm rising two-note chime for completion and a muted descending two-note tone for errors.
     - Add optional `play_sound` (`playSound`) boolean flag on `TheaterTurnReadyPayload` (default `true`) and pure-Rust unit tests verifying WAV `RIFF`/`WAVE`/`fmt `/`data` headers, expected size/duration, and bounded PCM amplitude without playing audio during tests.
- **Affected surfaces**: `elaina-rs/crates/core/src/domain/stage/{budget.rs,world_laws.rs}`, `elaina-rs/crates/core/src/service/performance/prompt_assembler.rs`, `elaina-rs/crates/core/src/runtime/theater/{persona_analyzer.rs,helpers.rs,world_laws_ops.rs,dispatch.rs,mod.rs}`, `elaina-rs/crates/tauri/src/completion_bubble.rs`, `elaina-rs/Web/src/Service/{commandBus.ts,theaterApi.ts,theaterTypes.ts}`, `elaina-rs/Web/src/UI/Theater/{TheaterPersonaAnalyzerPanel.tsx,persona/WorldLawsAndObligationsSection.tsx}`, `elaina-rs/crates/core/tests/{theater_phase5_living_world.rs,theater_world_inference.rs}`.
- **Path/OS compatibility check**: Pure Rust domain/runtime logic and React/TypeScript UI with zero hard-coded paths; Win32 `PlaySoundW` chime sits behind an explicit `#[cfg(target_os = "windows")]` boundary with a clean non-Windows no-op fallback.
- **Implementation steps**:
  1. Rust: Thread `TheaterBudgetTier` cue caps into `prompt_assembler.rs`, enforce final `consciousness_total_input_tokens` trimming in `persona_analyzer.rs`, add `full_entry_count` / `truncated_entry_count` to `WorldLawsDistillationPreview`, verify/wire account upsert IPC, and add unit/integration regressions.
  2. Web: Update Play Mode / native RUBY runtime status display in `TheaterPersonaAnalyzerPanel.tsx`, expose `fullEntryCount` / `truncatedEntryCount` in `theaterTypes.ts` and `WorldLawsAndObligationsSection.tsx`, and add concise account creation + `linkedWorldLawIds` / `linkedAgendaIds` selectors on contract creation.
  3. Run full Web + Rust verification, rebuild Debug `elaina-tauri`, and deploy atomically to `Startup/elaina-tauri-debug.exe` (Release untouched).
- **Verification**:
  - `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-core --no-default-features --lib`
  - `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-core --test theater_phase5_living_world --test theater_world_inference --test theater_long_rp_regression`
  - `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-tauri --lib completion_bubble`
  - `ELAINA_SKIP_WEB_BUILD=1 cargo check --workspace --all-targets`
  - `npm --prefix elaina-rs/Web run build` (`tsc`, all 14+ gates incl. `check:theater-unit` & `check:docs`, `vite build`)
- **Real-run plan**: Verify deterministic Rust unit/integration tests covering tier-scaled world cues (`360c/256t`, `768c/512t`, `1536c/1024t`), deterministic total-input token trimming, full/truncated coverage metrics, and account debit + linked agenda settlement, plus full Web build and Windows Debug compilation.
- **Startup sync plan**: Build Debug `elaina-tauri` and atomically deploy to repository-root `Startup/elaina-tauri-debug.exe` via `elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb` (leaving `Startup/elaina-tauri.exe` release artifact untouched).
- **Rollback/follow-up risks**: Preserving `#[serde(default)]` on new preview/account/contract fields keeps existing saves backward compatible; trimming sidecar input must always retain system instructions and latest delta turns before dropping older history/lore context.

---

## Result Record

- **Changed**:
  - Track 1 (Docs): Archived 3 completed standalone plans, extracted verbatim execution histories from 4 over-cap plans to `Docs/archive/*_HISTORY.md` (all active Theater plans now 38–577 lines), synced `STATUS.md`/`ENGINEERING_GUIDE.md`/`Docs/README.md`/`archive/README.md`, created `Docs/reference/THEATER_ARCHITECTURE.md`, and cleaned stale headers/paths.
  - Track 2 (Rust): Added `runtime/theater/sidecar_llm.rs`, Android `Unsupported` guards (`open_card_gallery_dir`, `colab_comfy`), shared `infra/net_ssrf.rs`, `TheaterManager`-scoped manual edit maps & deduplicated 3-way patchers, `delete_card()` avatar & `MediaDiskCache::delete_by_card()` cleanup, `feature = "postgres"` test gating, warning cleanup, `output_parser.rs` & `world_context.rs` extractions, hermetic `ScopedEnvSqliteDb` in `infra/loader/bootstrap.rs`, and dual `[primary/fallback]` error preservation in `persona_analyzer.rs`.
  - Track 3 (Web): Added `"slash_command"` to `RegexPlacement`, unified MVU debug detector & universal theme inference with Rust, fixed `TheaterPersonaAnalyzerPanel` cap label (`8` -> `16`), wired `sandbox_proxy_cache_stats` & disk purge (`includeDisk`), removed render-time store mutations, deduplicated HTML entity decoding, split `theaterApi.ts` / `TheaterPersonaAnalyzerPanel.tsx` / `Sandbox/host.ts`, and pruned unused exports.
  - Track 4 (CI/Hygiene/Android): Fixed Android CI `USE_RELEASE` signing branch, tightened Android `assetProtocol.scope`, wired `check:theater-unit` into `Web/package.json` `build` & Rust Theater tests into CI workflows, hardened planning/release/boundary/worldinfo gate scripts, added `Web/knip.json`, tightened `.gitignore`/`.ignore`, and aligned root `build.ps1`.
  - Track 5 (Sidecar Cancel & Circuit Breaker): Added per-session `tokio::sync::watch` cancellation registry & `theater_cancel_persona_analyzer`, immediate `tokio::select!` stream abort in `sidecar_llm.rs`, 2-consecutive-failure circuit breaker in `persona_analyzer.rs`, plus `cancelPersonaAnalyzer` IPC, `"cancelled"` handling, and abort controls across Panel/TopBar/Composer.
  - Track 6 (Phase 5.1 Closure & Bubble Chime): Threaded budget-tier world cue caps into `prompt_assembler.rs`, enforced hard `consciousness_total_input_tokens` trimming in `persona_analyzer.rs`, added `fullEntryCount`/`truncatedEntryCount`/`fullCoveragePct` coverage metrics, added honest Play Mode/RUBY runtime status & account creation + world-law/agenda contract link UI, and added synthesized Win32 `PlaySoundW` completion/error chimes (guarded by foreground suppression & `play_sound`, non-Windows no-op) in `crates/tauri/src/completion_bubble.rs`.
- **Verified**:
  - Web: `npm --prefix elaina-rs/Web run build` (`tsc`, all 14+ gates incl. `check:theater-unit`, `check:release-gate` [v1.0.0], `check:core-boundaries` [0 violations], `check:docs` [241 links / 55 files], `vite build`), `check:theater-worldinfo` (`6/6`), `check:theater-compat` (Playwright Scenarios A–N, M2, P, Q; vendor gzip `142.7 KB / 700 KB`) — **PASS**.
  - Rust: `cargo check --workspace --all-targets`, `cargo check -p elaina-theater-android` (0 warnings in `elaina-core` lib & `elaina-theater-android`), `cargo test -p elaina-core --no-default-features --lib` (913 passed, 0 failed, 7 ignored), all 6 Theater integration suites (69 passed, 0 failed), `cargo test -p elaina-tauri --lib` (56 passed, 0 failed, incl. chime WAV tests), and Debug `cargo build -p elaina-tauri` — **PASS**.
- **Real-run result**: Automated Rust unit/integration suites (default & Android `--no-default-features`), pure-Node Theater checks, headless Chromium Playwright sandbox checks, and Windows Debug binary compilation passed; foreground desktop visual ergonomics, audible chime feel, live LLM round-trips, and physical Android APK testing remain for user interactive verification.
- **Startup sync result**: deployed (`Startup/elaina-tauri-debug.exe`, 75.6 MB, SHA-256 `EACCE4693C7D805EEB72BCBFE13326EC480D741121BB8992E248950A20F59C15`, relaunched cleanly after stopping PID 11036; Release `Startup/elaina-tauri.exe` untouched).
- **Problems encountered**: `infra::loader::bootstrap::tests` leaked ambient `ELAINA_DATABASE_URL` under `--no-default-features` and `invoke_persona_analyzer_llm` overwrote primary errors on fallback failure; both fixed and regression-tested before final verification.
- **Remaining risks/follow-up**: Two pre-existing non-Theater unused Web files (`OfflineJourneyCard.tsx`, `capabilityPresentation.ts`) and 3 pre-existing `elaina-tauri` dead-code warnings remain outside this remediation scope.
- **Commit**: `refactor(theater): complete full audit remediation, sidecar cancel/breaker, Phase 5.1 closure, and bubble chime`

---

## Track 7 Planning Record: Image Lightbox & Sandbox Zoom Centering

- **Scope**: Fix both Theater image-zoom centering bugs across the host Lightbox and sandboxed card `<iframe>` widgets:
  1. **Host `TheaterLightboxOverlay` zoom centering & pointer pan (`Web/src/UI/Theater/overlays/TheaterGalleryModal.tsx`)**:
     - Replace `items-center justify-center` on the `overflow-auto` lightbox stage with `m-auto shrink-0` on media and fallback elements so zoomed images exceeding the viewport never clip into unreachable negative scroll coordinates.
     - Auto-center `scrollLeft` and `scrollTop` whenever entering zoomed view, and add click-vs-drag pointer panning while zoomed.
  2. **Sandbox `<iframe>` image zoom promotion & `overlayPinner` centering (`Web/src/Sandbox/{types.ts,overlayPinner.ts,host.ts}`, `Web/src/UI/Theater/TheaterHtmlWidget.tsx`)**:
     - Add an `elaina_sandbox_open_lightbox` message from sandbox frames to `TheaterHtmlWidget`, forwarding directly to `dispatchOpenTheaterLightbox` (top-level centered `z-[95]` host Lightbox, escaping iframe viewport bounds).
     - Promote image viewing to the host Lightbox on: (a) unhandled bubble-phase clicks on standalone display `<img>` elements (`naturalWidth >= 140`, `naturalHeight >= 100`, not inside buttons, links, or form inputs), (b) `dblclick` on any display `<img>`, and (c) pure-image card-script `position: fixed` lightboxes detected by `overlayPinner` (single large `<img>`, zero form controls, minimal text — forward `src` to host Lightbox and cleanly dismiss the in-iframe overlay so card JS state resets).
     - Extend `overlayPinner.ts` to vertically center non-fullscreen `position: fixed` modal/dialog popups inside tall iframes within the visible viewport slice.
- **Affected surfaces**: `elaina-rs/Web/src/UI/Theater/overlays/TheaterGalleryModal.tsx`, `elaina-rs/Web/src/UI/Theater/TheaterHtmlWidget.tsx`, `elaina-rs/Web/src/Sandbox/{types.ts,overlayPinner.ts,host.ts}`, `elaina-rs/Web/scripts/{check-theater-stage.mjs,check-theater-compat-runtime.mjs}`.
- **Path/OS compatibility check**: Pure React/TypeScript/DOM/CSS logic inside the existing `elaina-sandbox` `postMessage` boundary; zero OS-specific APIs or hard-coded paths; works identically on Windows, Linux, macOS, and Android.
- **Implementation steps**:
  1. Update `TheaterLightboxOverlay` in `TheaterGalleryModal.tsx` (`m-auto shrink-0`, auto-center scroll on zoom entry, click-vs-drag pointer panning).
  2. Wire `elaina_sandbox_open_lightbox` across `Sandbox/types.ts`, `Sandbox/host.ts`, `Sandbox/overlayPinner.ts`, and `TheaterHtmlWidget.tsx` (standalone image click/`dblclick` promotion, pure-image fixed-overlay promotion + clean dismiss, and tall-iframe fixed modal vertical centering).
  3. Add regression checks, run full Web + Playwright compat checks, rebuild Debug `elaina-tauri`, and deploy atomically to `Startup/elaina-tauri-debug.exe` (Release untouched).
- **Verification**:
  - `npm --prefix elaina-rs/Web run build` (`tsc`, all 14+ gates incl. `check:theater-unit` & `check:docs`, `vite build`)
  - `npm --prefix elaina-rs/Web run check:theater-compat`
  - `ELAINA_SKIP_WEB_BUILD=1 cargo build -p elaina-tauri` (Debug)
- **Real-run plan**: Verify headless Chromium Playwright sandbox checks (`check:theater-compat`) covering zoomed lightbox scroll centering, sandbox `elaina_sandbox_open_lightbox` promotion, pure-image overlay dismiss, and tall-iframe modal vertical centering, plus Debug executable build; foreground desktop drag/zoom ergonomics remain for user visual confirmation.
- **Startup sync plan**: Deploy verified Debug build to repository-root `Startup/elaina-tauri-debug.exe` via `elaina-rs/scripts/deploy-debug.ps1 -SkipWeb` (leaving `Startup/elaina-tauri.exe` release artifact untouched).
- **Rollback/follow-up risks**: Standalone `<img>` promotion must strictly ignore images inside `<button>`, `<a>`, `<label>`, or interactive controls and honor `event.defaultPrevented` so card-authored click handlers continue working; pure-image overlay dismissal must avoid looping if a card script immediately re-opens on click.

### Track 7 Result Record

- **Changed**: Fixed `TheaterLightboxOverlay` zoomed scroll clipping (`m-auto shrink-0`, auto-center scroll on zoom/load, click-vs-drag pointer pan in `TheaterGalleryModal.tsx`); added `elaina_sandbox_open_lightbox` promotion (`Sandbox/{types,overlayPinner,host}.ts`, `Service/theaterBridgeHost.ts`, `TheaterHtmlWidget.tsx`, `cardGallery.ts`, `useTheaterGalleryCache.ts`) for standalone `<img>` click/`dblclick` and pure-image in-iframe lightboxes (with clean dismissal and 400 ms cooldown) plus tall-iframe fixed modal vertical centering.
- **Verified**: `npm --prefix elaina-rs/Web run build` (`tsc`, all 14+ gates incl. `check:docs` [241 links / 55 files], `check:protocol`, `check:core-boundaries`, `check:release-gate`, `check:theater-unit`, fresh `dist/sandbox/bridge.js` 203.62 kB), `npm --prefix elaina-rs/Web run check:theater-compat` (Playwright Scenarios A–N, M2, P, Q; vendor gzip `142.7 KB / 700 KB`), and Debug `cargo build -p elaina-tauri` — **PASS**.
- **Real-run result**: Automated Web build, pure-Node Theater checks, headless Chromium Playwright compat suite, and Windows Debug compilation passed; live desktop drag/zoom visual ergonomics remain for user interactive confirmation.
- **Startup sync result**: deployed (`Startup/elaina-tauri-debug.exe`, 75.6 MB, SHA-256 `7A03224A4A01999DE76B5B3DB184FC352E029362D70770D847E305CB4EA7548F`, relaunched cleanly after stopping PID 22416; Release `Startup/elaina-tauri.exe` untouched).
- **Problems encountered**: None.
- **Remaining risks/follow-up**: Monitor third-party card scripts that re-open custom overlays immediately on backdrop click; 400 ms promotion cooldown prevents loops.
- **Commit**: `fix(theater): center sandbox card image zoom and host Lightbox magnification`

---

## Track 8 Planning Record: MVU `[InitVar]` & `stat_data` Macro Expansion

- **Scope**: Eliminate unexpanded `{{user}}`/`<user>` and `{{char}}`/`<char>` placeholders in MVU `[InitVar]` initialization and already-persisted `stat_data` saves without requiring users to restart sessions:
  1. **Rust initialization & read-time expansion (`crates/core/src/service/performance/mvu_engine.rs`, `crates/core/src/runtime/theater/{mod.rs,helpers.rs}`, `crates/core/src/runtime/theater_bridge.rs`)**:
     - Add recursive `expand_stat_data_macros(&mut Value, char_name, user_name)` and `extract_init_stat_data_with_macros(...)` in `mvu_engine.rs` so new sessions and greeting initializations expand `{{user}}`/`<user>` and `{{char}}`/`<char>` (case-insensitive) across nested JSON objects and arrays at `[InitVar]` load time.
     - Apply non-destructive read-time macro expansion when formatting/injecting `stat_data` into prompts (`helpers.rs`) and when returning `stat_data` through `TavernBridge` `getVariables` (`theater_bridge.rs`) so existing saves self-heal immediately without mutating historical nodes or restarting sessions.
  2. **Web read-time display expansion (`elaina-rs/Web/src/UI/Theater/renderers/theaterDisplayRegex.ts`, `elaina-rs/Web/src/UI/Theater/TheaterHtmlWidget.tsx`)**:
     - Apply lightweight read-time `{{user}}`/`<user>` and `{{char}}`/`<char>` expansion to `statData` string values forwarded into sandbox status widgets and `expandMvuCbsMacros` so already-loaded sessions render resolved character and player names immediately.
- **Affected surfaces**: `elaina-rs/crates/core/src/service/performance/{mvu_engine.rs,mod.rs}`, `elaina-rs/crates/core/src/runtime/theater/{mod.rs,helpers.rs}`, `elaina-rs/crates/core/src/runtime/theater_bridge.rs`, `elaina-rs/Web/src/UI/Theater/renderers/theaterDisplayRegex.ts`, `elaina-rs/Web/src/UI/Theater/TheaterHtmlWidget.tsx`.
- **Path/OS compatibility check**: Pure Rust JSON value traversal and TypeScript string replacement; zero OS-specific code or hard-coded paths; identical behavior on desktop and Android.
- **Implementation steps**:
  1. Implement `expand_stat_data_macros` and `extract_init_stat_data_with_macros` in `mvu_engine.rs`, wire them into `[InitVar]` loading in `runtime/theater/mod.rs`, and apply read-time expansion in `runtime/theater/helpers.rs` and `runtime/theater_bridge.rs` with unit tests.
  2. Add lightweight read-time `statData` macro expansion in `theaterDisplayRegex.ts` and `TheaterHtmlWidget.tsx` before sandbox widget hydration and `expandMvuCbsMacros`.
  3. Run Rust unit tests (`mvu_engine`, `runtime::theater`, `theater_bridge`), Web `npm run build` + `check:theater-compat`, Debug `cargo build -p elaina-tauri`, and atomic deploy to `Startup/elaina-tauri-debug.exe` (Release untouched).
- **Verification**:
  - `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-core --no-default-features --lib service::performance::mvu_engine`
  - `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-core --no-default-features --lib runtime::theater`
  - `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-core --no-default-features --lib runtime::theater_bridge`
  - `npm --prefix elaina-rs/Web run build` (`tsc`, all 14+ gates incl. `check:theater-unit` & `check:docs`, `vite build`)
  - `npm --prefix elaina-rs/Web run check:theater-compat`
  - `ELAINA_SKIP_WEB_BUILD=1 cargo build -p elaina-tauri` (Debug)
- **Real-run plan**: Deterministic Rust unit tests verifying recursive `[InitVar]` expansion (nested objects/arrays, case-insensitive `{{user}}`/`<user>`/`{{char}}`/`<char>`), read-time prompt & `TavernBridge` `getVariables` self-healing on legacy saves, plus Web build, Playwright compat checks, and Windows Debug compilation.
- **Startup sync plan**: Deploy verified Debug build to repository-root `Startup/elaina-tauri-debug.exe` via `elaina-rs/scripts/deploy-debug.ps1 -SkipWeb` (leaving `Startup/elaina-tauri.exe` release artifact untouched).
- **Rollback/follow-up risks**: Recursive expansion should transform string values only (never rewriting object keys that card scripts may address by literal path) and preserve non-macro tokens unchanged.

### Track 8 Result Record

- **Changed**: Added `expand_stat_data_macros` and `extract_init_stat_data_with_macros` in `crates/core/src/service/performance/{mvu_engine.rs,mod.rs}`, wired them across all 4 `[InitVar]` initialization sites (`runtime/theater/{mod.rs,turn_engine.rs}`, `runtime/theater_bridge.rs`), and added non-destructive read-time expansion for prompt assembly, SPreset context, and `TavernBridge` (`runtime/theater/{helpers.rs,turn_engine.rs}`, `runtime/theater_bridge.rs`); added read-time frontend `statData` macro expansion in `Web/src/UI/Theater/{TheaterHtmlWidget.tsx,renderers/theaterDisplayRegex.ts,renderers/theaterTurnPipeline.ts}`.
- **Verified**: `npm --prefix elaina-rs/Web run build` (`tsc`, all 14+ gates incl. `check:docs` [249 links / 57 files], `check:protocol`, `check:core-boundaries` [0 violations], `check:release-gate` [v1.0.0], `check:theater-unit`), `npm --prefix elaina-rs/Web run check:theater-compat` (Playwright Scenarios A–N, M2, P, Q; vendor gzip `142.7 KB / 700 KB`), `cargo check --workspace --all-targets` (0 warnings in `elaina-core` lib & `elaina-theater-android`), `cargo test -p elaina-core --no-default-features --lib` (920 passed, 0 failed, 7 ignored), Theater integration suites (`theater_episodic_continuity` 4/4, `theater_long_rp_regression` 18/18, `theater_preset_compat` 10/10), and Debug `cargo build -p elaina-tauri` — **PASS**.
- **Real-run result**: Automated Rust unit/integration suites (incl. `[InitVar]` & legacy `stat_data` self-healing tests), Web build, pure-Node checks, headless Chromium Playwright compat suite, and Windows Debug compilation passed; live desktop verification of existing saved sessions remains for user confirmation.
- **Startup sync result**: deployed (`Startup/elaina-tauri-debug.exe`, 76.0 MB, SHA-256 `29DC85EC3208D874A4A2CDCC30DC2E6627FC9E9CD150B7F942E3FDF463850673`; no running copy stopped; Release `Startup/elaina-tauri.exe` untouched).
- **Problems encountered**: None.
- **Remaining risks/follow-up**: Monitor cards that use dynamic keys containing macro placeholders; non-destructive read-time expansion preserves historical nodes untouched while rendering resolved names.
- **Commit**: `fix(theater): expand {{user}} and {{char}} macros in MVU InitVar and legacy stat_data`

---

## Track 9 Planning Record: Light-HTML `<details>` Block-Level Markdown Rendering

- **Scope**: Fix missing block-level Markdown rendering inside light-HTML `<details>` blocks so raw horizontal rules (`---`), headings (`###`/`####`), lists (`- ` / `1.`), and bare prose lines render cleanly with proper vertical structure instead of collapsing onto one inline run:
  1. **Light-HTML block-level Markdown converter (`elaina-rs/Web/src/UI/Theater/renderers/theaterDisplayRegex.ts`)**:
     - Extend `hasLightHtmlMarkdownTokens` and `convertMarkdownInsideLightHtmlBody` while strictly preserving `<style>`, `<script>`, `<pre>`, `<code>`, `<summary>`, and existing HTML tags/attributes untouched.
     - Convert Markdown horizontal rules (`---`, `***`, `___`) -> `<hr class="elaina-md-hr">`, ATX headings (`#`..`######`) -> `<h1..h6 class="elaina-md-heading elaina-md-hN">`, unordered lists (`-`, `*`, `+`) -> `<ul class="elaina-md-list">`, ordered lists (`1.`) -> `<ol class="elaina-md-list elaina-md-olist">`, and bare Markdown prose lines inside `<details>` bodies -> structured paragraphs (`<p class="elaina-md-p">`).
  2. **Shadow DOM theme styling (`elaina-rs/Web/src/UI/Theater/renderers/TheaterLightShadowWidget.tsx`)**:
     - Add light and dark theme CSS rules for `.elaina-md-hr`, `.elaina-md-heading` / `.elaina-md-h1..h6`, `.elaina-md-list` / `.elaina-md-olist`, and `.elaina-md-p` alongside `.elaina-md-blockquote`.
- **Affected surfaces**: `elaina-rs/Web/src/UI/Theater/renderers/{theaterDisplayRegex.ts,TheaterLightShadowWidget.tsx}`, `elaina-rs/Web/scripts/{check-theater-stage.mjs,check-theater-compat-runtime.mjs}`.
- **Path/OS compatibility check**: Pure TypeScript/HTML/CSS transformation inside the existing Shadow DOM renderer; zero OS-specific APIs or hard-coded paths; works identically across desktop and Android WebViews.
- **Implementation steps**:
  1. Extend `hasLightHtmlMarkdownTokens` and `convertMarkdownInsideLightHtmlBody` in `theaterDisplayRegex.ts` with protected-tag masking (`<style>`/`<script>`/`<pre>`/`<code>`/`<summary>` + existing HTML tags) and block-level Markdown conversions (`hr`, `h1..h6`, `ul`/`ol`, `p`).
  2. Add matching light/dark styles for `.elaina-md-hr`, `.elaina-md-heading` / `.elaina-md-h1..h6`, `.elaina-md-list` / `.elaina-md-olist`, and `.elaina-md-p` in `TheaterLightShadowWidget.tsx`.
  3. Add unit/stage regression tests, run full Web build + Playwright compat checks, rebuild Debug `elaina-tauri`, and deploy atomically to `Startup/elaina-tauri-debug.exe` (Release untouched).
- **Verification**:
  - `npm --prefix elaina-rs/Web run build` (`tsc`, all 14+ gates incl. `check:docs` & `check:theater-unit`, `vite build`)
  - `npm --prefix elaina-rs/Web run check:theater-compat` (Playwright)
  - `ELAINA_SKIP_WEB_BUILD=1 cargo build -p elaina-tauri` (Debug)
- **Real-run plan**: Verify deterministic stage tests covering `<details>` bodies containing `---`, `###`/`####`, unordered/ordered lists, bare prose, and mixed raw HTML/`<style>`/`<pre>` preservation, plus full Web build, Playwright compat checks, and Windows Debug compilation; visual typography polish remains for user desktop inspection.
- **Startup sync plan**: Deploy verified Debug build to repository-root `Startup/elaina-tauri-debug.exe` via `elaina-rs/scripts/deploy-debug.ps1 -SkipWeb` (leaving `Startup/elaina-tauri.exe` release artifact untouched).
- **Rollback/follow-up risks**: Converter must leave multi-line HTML elements, CSS declarations inside `<style>`, and indented code blocks inside `<pre>`/`<code>` untouched so card-authored light-HTML widgets never break.

### Track 9 Result Record

- **Changed**: Extended `hasLightHtmlMarkdownTokens` and replaced `convertBlockquoteLinesInLightHtml` with tag-aware, container-depth-aware `convertBlockMarkdownLinesInLightHtml` in `Web/src/UI/Theater/renderers/theaterDisplayRegex.ts` (converting `---`/`***`/`___` -> `<hr class="elaina-md-hr">`, ATX `#{1,6}` -> `<hN class="elaina-md-heading elaina-md-hN">`, `-`/`*`/`+` -> `<ul class="elaina-md-list">`, `1.` -> `<ol class="elaina-md-list elaina-md-olist">`, `> ` -> `<blockquote class="elaina-md-blockquote">`, and bare `<details>` prose -> `<p class="elaina-md-p">` while stashing `<style>`/`<script>`/`<pre>`/`<code>`/`<summary>` and preserving card-authored HTML layouts); added matching light/dark Shadow DOM `baseReset` styles in `Web/src/UI/Theater/renderers/TheaterLightShadowWidget.tsx`.
- **Verified**: `npm --prefix E:\Elaina\elaina-rs\Web run build` (`tsc`, all 14+ gates incl. `check:docs` [249 links / 57 files], `check:protocol`, `check:core-boundaries` [0 violations], `check:release-gate` [v1.0.0], `check:theater-unit`, fresh `TheaterWindow` `1,156.14 kB`), `npm --prefix E:\Elaina\elaina-rs\Web run check:theater-compat` (Playwright Scenarios A–N, M2, P, Q; vendor gzip `142.7 KB / 700 KB`), targeted 4/4 Node converter checks, and Debug `cargo build -p elaina-tauri` — **PASS**.
- **Real-run result**: Automated Web build, pure-Node stage/converter checks, headless Chromium Playwright compat suite, and Windows Debug compilation passed; live desktop visual typography polish inside `<details>` foldouts remains for user confirmation.
- **Startup sync result**: deployed (`Startup/elaina-tauri-debug.exe`, 76.0 MB, SHA-256 `D378C27F1443E49A585FF4AF6B323D461D8C9B3FAFA7CDD501A136FCD522B5CD`; no running copy stopped; Release `Startup/elaina-tauri.exe` untouched).
- **Problems encountered**: None.
- **Remaining risks/follow-up**: Monitor third-party card widgets mixing unclosed HTML containers with Markdown lines; `htmlContainerDepth === 0` scoping protects nested card `<div>`/`<table>` layouts.
- **Commit**: `fix(theater): render block-level Markdown inside light-HTML details foldouts`

---

## Track 10 Planning Record: Character Card Bio & Creator Notes Viewer

- **Scope**: Add a pure-frontend, read-only Character Card Bio & Creator Notes viewer accessible from both the Catalog bookshelf and Worldbooks inspection view while preserving slim catalog IPC performance:
  1. **New `elaina-rs/Web/src/UI/Theater/overlays/TheaterCardBioModal.tsx`**:
     - Read-only modal fetching full card details on demand via existing `theaterApi.getCard(cardId)` (`theater_card` IPC), keeping slim catalog snapshot payloads unchanged.
     - Display `creatorNotes` prioritized at the top with safe Markdown / light-HTML rendering, followed by `description`, `personality`, `scenario`, `tags`, and card metadata/stats.
     - Support one-click text copy, Escape-to-close / backdrop close, light and dark Theater themes, and responsive mobile layout (`390x844` zero horizontal overflow).
  2. **Catalog Bookshelf Entry (`elaina-rs/Web/src/UI/Theater/overlays/TheaterCatalogDrawer.tsx`)**:
     - Make the 2-line card preview clickable and add a clear "View Bio" action button on the selected card detail panel to open `TheaterCardBioModal`.
  3. **Worldbooks Inspection Strip (`elaina-rs/Web/src/UI/Theater/Codex/WorldbooksTab.tsx`)**:
     - Add a compact collapsible "Card Bio / Creator Notes" strip at the top when inspecting a card's embedded worldbook, paired with a quick action button to open the full `TheaterCardBioModal`.
- **Affected surfaces**: `elaina-rs/Web/src/UI/Theater/overlays/{TheaterCardBioModal.tsx,TheaterCatalogDrawer.tsx}`, `elaina-rs/Web/src/UI/Theater/Codex/WorldbooksTab.tsx`, `elaina-rs/Web/scripts/{check-theater-stage.mjs,check-theater-compat-runtime.mjs}`.
- **Path/OS compatibility check**: Pure React/TypeScript frontend UI consuming existing `theaterApi.getCard(cardId)` IPC; zero OS-specific APIs, zero backend schema changes, zero hard-coded paths; works identically on desktop and Android.
- **Implementation steps**:
  1. Implement `TheaterCardBioModal.tsx` with on-demand `theaterApi.getCard(cardId)` hydration, stale-request cancellation, safe Markdown/light-HTML rendering for `creatorNotes`, copy-text action, Escape-to-close, and light/dark + mobile responsive styling.
  2. Wire clickable preview + "View Bio" button in `TheaterCatalogDrawer.tsx` and collapsible bio/creator-notes strip + modal trigger in `Codex/WorldbooksTab.tsx`.
  3. Run full Web build (`tsc`, all 14+ gates incl. `check:docs` & `check:theater-unit`), Playwright `check:theater-compat`, Debug `cargo build -p elaina-tauri`, and atomic deploy to `Startup/elaina-tauri-debug.exe` (Release untouched).
- **Verification**:
  - `npm --prefix elaina-rs/Web run build` (`tsc`, all 14+ gates incl. `check:docs` & `check:theater-unit`, `vite build`)
  - `npm --prefix elaina-rs/Web run check:theater-compat` (Playwright)
  - `ELAINA_SKIP_WEB_BUILD=1 cargo build -p elaina-tauri` (Debug)
- **Real-run plan**: Verify TypeScript compilation, static stage/protocol/docs gates, headless Chromium Playwright compat suite (desktop & mobile), and Windows Debug binary compilation; visual layout and long `creatorNotes` scrolling ergonomics remain for user desktop confirmation.
- **Startup sync plan**: Deploy verified Debug build to repository-root `Startup/elaina-tauri-debug.exe` via `elaina-rs/scripts/deploy-debug.ps1 -SkipWeb` (leaving `Startup/elaina-tauri.exe` release artifact untouched).
- **Rollback/follow-up risks**: Untrusted HTML inside third-party card `creatorNotes` must be sanitized / rendered safely without executing inline `<script>` or `on*` handlers; rapid card switching must discard stale `getCard(cardId)` responses cleanly.

### Track 10 Result Record

- **Changed**: Added `Web/src/UI/Theater/overlays/TheaterCardBioModal.tsx` (portal-rendered read-only modal with bounded 64-entry LRU cache `fetchFullCardCached` over existing `theaterApi.getCard(cardId)` IPC, 4 tabs prioritizing `creatorNotes` -> `description` -> `personality`/`scenario` -> full overview, script-free rich Markdown/light-HTML rendering via `TheaterLightShadowWidget`, one-click copy, Escape-to-close, light/dark + mobile-safe layout); wired clickable 2-line preview and "View Bio" button in `Web/src/UI/Theater/overlays/TheaterCatalogDrawer.tsx`; added collapsible card bio/creator-notes strip with full-modal trigger in `Web/src/UI/Theater/Codex/WorldbooksTab.tsx`.
- **Verified**: `npm --prefix E:\Elaina\elaina-rs\Web run build` (`tsc`, all 14+ gates incl. `check:docs` [249 links / 57 files], `check:protocol`, `check:core-boundaries` [0 violations], `check:release-gate` [v1.0.0], `check:theater-unit`, new chunk `TheaterCardBioModal` `12.07 kB`), `npm --prefix E:\Elaina\elaina-rs\Web run check:theater-compat` (Playwright Scenarios A–N, M2, P, Q; vendor gzip `142.7 KB / 700 KB`), and Debug `cargo build -p elaina-tauri` — **PASS**.
- **Real-run result**: Automated Web build, pure-Node stage/protocol/docs gates, headless Chromium Playwright compat suite, and Windows Debug compilation passed; live desktop visual layout and long `creatorNotes` scrolling ergonomics remain for user confirmation.
- **Startup sync result**: deployed (`Startup/elaina-tauri-debug.exe`, 76.0 MB, SHA-256 `B5128A3B3E4194ED12538E7DC325D8299CB38888624F94BCAEF9A9CC7FB71D3E`, relaunched cleanly after stopping PID 12244; Release `Startup/elaina-tauri.exe` untouched).
- **Problems encountered**: None.
- **Remaining risks/follow-up**: Monitor third-party card `creatorNotes` edge-case HTML formatting; `TheaterLightShadowWidget` keeps untrusted markup script-free.
- **Commit**: `feat(theater): add full card bio and creator notes viewer in catalog and worldbooks`
- **Track 10 Live-Test Polish (2026-12-29)**:
  - **Changed**: Fixed cover avatar URL normalization via `convertFileSrc` (with monogram `onError` fallback) across `TheaterCardBioModal.tsx`, `TheaterCatalogDrawer.tsx`, and `Codex/WorldbooksTab.tsx`; added Opening (`firstMes` + `alternateGreetings`) and Worldbook Overview (`lorebook`, excluding `[InitVar]`) tabs with fallback default-tab priority (`creatorNotes` -> `description` -> `persona` -> `opening` -> `lorebook` -> `overview`) and `firstMes` strip fallback in `WorldbooksTab.tsx`; added `stripHiddenCbsComments` (`{{//...}}` stripping) across tab non-empty detection, rendering, copy text, and worldbook bio excerpts so watermark-only fields skip cleanly.
  - **Verified**: `npm --prefix E:\Elaina\elaina-rs\Web run build` (`tsc`, all 14+ gates incl. `check:docs` [249 links / 57 files], `check:protocol`, `check:core-boundaries` [0 violations], `check:release-gate` [v1.0.0], `check:theater-unit`, `TheaterCardBioModal` `20.55 kB`), `npm --prefix E:\Elaina\elaina-rs\Web run check:theater-compat` (Playwright Scenarios A–N, M2, P, Q; vendor gzip `142.7 KB / 700 KB`), and Debug `cargo build -p elaina-tauri` — **PASS**.
  - **Startup sync result**: deployed (`Startup/elaina-tauri-debug.exe`, 76.0 MB, SHA-256 `7AB2AF7926F4C9FA16298C29AA84BC04114B7A946129AD8360E9E8C55A787A4C`, relaunched cleanly after stopping PID 18932; Release `Startup/elaina-tauri.exe` untouched).
  - **Commit**: `fix(theater): fix bio modal avatar URL and add opening and lorebook tabs for worldbook-driven cards`

---

## Track 11 Planning Record: Composer Toolbar Icon Parity, Bold Tolerance, Parchment Foldouts & Footer Wrap

- **Scope**: Pure-frontend UI and Markdown polish across four Theater surfaces:
  1. **Composer Toolbar Icon Parity (`elaina-rs/Web/src/UI/Theater/TheaterComposerToolbar.tsx`)**: Unify linear SVG icons from `TheaterIcons.tsx` across both `isModernTavernSurface` (`theater-modern-pill`) and parchment (`GrimoireButton`) branches (Settings `SlidersIcon`, Director `PencilIcon`, Status Ledger `FileTextIcon`, Sparks `SparklesIcon`, Soundscape `MusicIcon`, Multi-Voice TTS `MicIcon`).
  2. **Bounded Bold Whitespace Tolerance (`elaina-rs/Web/src/UI/Theater/renderers/theaterDisplayRegex.ts`, `elaina-rs/Web/src/UI/Theater/theaterRichText.ts`)**: Normalize single-line LLM bold typos with stray inner horizontal spaces (e.g., `** \`...\`**`, `** Heading**`, `**Heading **`, `** \`Heading\` **`) while strictly preserving code spans, multi-line isolation, and math exponentiation (`2 ** 3 ** 4` / `a ** b ** c`).
  3. **Parchment `<details>` Foldout Markdown Rendering (`elaina-rs/Web/src/UI/Theater/renderers/GrimoirePageRenderer.tsx`, `theaterDisplayRegex.ts`)**: Render non-truncated `inlineFoldBlocks` bodies via safe sanitized block+inline Markdown HTML (reusing the light-HTML Markdown converter with parchment/nocturne styling) instead of raw `whitespace-pre-wrap` text so `###`, `---`, `- **...**`, `` `...` ``, and `> ...` format cleanly in Grimoire/parchment mode just like TavernCompat mode.
  4. **Composer Footer Overflow/Overlap Fix (`elaina-rs/Web/src/UI/Theater/TheaterQuillComposer.tsx`, `TheaterComposerToolbar.tsx`)**: Remove rigid `sm:flex-nowrap` overflow in `TheaterComposerToolbar` and enable clean `flex-wrap` / `gap-y-1` in `TheaterQuillComposer`'s footer row so left toolbar pills and speed metrics (`t/s`) never overlap action insertion buttons or right-side controls in narrower parchment layouts.
- **Affected surfaces**: `elaina-rs/Web/src/UI/Theater/{TheaterComposerToolbar.tsx,TheaterQuillComposer.tsx,theaterRichText.ts,renderers/theaterDisplayRegex.ts,renderers/GrimoirePageRenderer.tsx}`, `elaina-rs/Web/scripts/check-theater-stage.mjs`.
- **Path/OS compatibility check**: Pure React/TypeScript UI, CSS flexbox wrap, and sanitized text-tokenization logic; zero OS-specific APIs or hard-coded paths; identical on desktop and Android.
- **Implementation steps**: Align icon props across both toolbar branches and enable clean footer wrapping (`TheaterComposerToolbar.tsx`, `TheaterQuillComposer.tsx`), add bounded single-line bold whitespace normalization with negative math/code-span/multi-line guards (`theaterDisplayRegex.ts`, `theaterRichText.ts`), render `GrimoirePageRenderer` `inlineFoldBlocks` through the sanitized Markdown HTML path, and add regression assertions.
- **Verification**: `npm --prefix elaina-rs/Web run build` (`tsc`, all 14+ gates incl. `check:docs` & `check:theater-unit`, `vite build`), `check:theater-worldinfo`, `check:theater-compat` (Playwright), and Debug `cargo build -p elaina-tauri`.
- **Real-run plan**: Automated Web build, pure-Node stage/Markdown assertions (positive bold typos + negative math/code-span/multi-line guards), Playwright compat suite, and Windows Debug compilation; toolbar visual alignment remains for user desktop confirmation.
- **Startup sync plan**: Atomic Debug deploy to `Startup/elaina-tauri-debug.exe` via `elaina-rs/scripts/deploy-debug.ps1 -SkipWeb` (Release `Startup/elaina-tauri.exe` untouched).
- **Rollback/follow-up risks**: Whitespace normalization must stay strictly single-line and never rewrite `a ** b ** c` expressions or inline code contents; rollback is a clean revert commit.

### Track 11 Result Record

- **Changed**: Unified linear SVG toolbar icons across modern and parchment branches (`TheaterComposerToolbar.tsx`); added bounded single-line bold whitespace tolerance preserving code spans, multi-line isolation, and math exponentiation (`theaterDisplayRegex.ts`, `theaterRichText.ts`); rendered non-truncated Grimoire/parchment `inlineFoldBlocks` through sanitized Markdown HTML with parchment/nocturne styling (`GrimoirePageRenderer.tsx`, `TheaterFolio.css`, `theaterDisplayRegex.ts`); removed rigid footer nowrap overflow in `TheaterComposerToolbar.tsx` and `TheaterQuillComposer.tsx`; added Block 60 regression tests in `Web/scripts/check-theater-stage.mjs`.
- **Verified**: Web `npm --prefix E:\Elaina\elaina-rs\Web run build` (`tsc`, all 14+ gates incl. `check:docs` [249 links / 57 files], `check:core-boundaries` [0 debt, 0 violations], `check:protocol`, `check:release-gate` [v1.0.0], `check:theater-unit` [incl. Block 60], `vite build`), `check:theater-worldinfo` (`6/6`), `check:theater-compat` (Playwright Scenarios A–N, M2, P, Q; vendor gzip `142.7 KB / 700 KB`), and Debug `cargo build -p elaina-tauri` — **PASS**.
- **Real-run result**: Automated Web build, Block 60 bold/foldout/icon/wrap checks, Playwright compat suite, and Windows Debug compilation passed; live desktop visual alignment of parchment toolbar icons, foldout typography, and narrow-width footer wrapping remains pending manual confirmation.
- **Startup sync result**: deployed (`Startup/elaina-tauri-debug.exe`, 76.2 MB, SHA-256 `A0579605666E07EE64E6FE3BE54EE1390986D884BA09B3E50FE720AB03DC138A`; no running copy stopped; Release `Startup/elaina-tauri.exe` untouched).
- **Problems encountered**: None.
- **Remaining risks/follow-up**: Manual desktop visual confirmation of toolbar icon alignment, parchment foldout rendering, and narrow-width footer wrapping remains pending.
- **Commit**: `fix(theater): align toolbar icons, tolerate stray bold spaces, render parchment foldout markdown, and fix footer overlap`

---

## Track 12 Planning Record: Sandbox Dynamic Image Proxy & Rust TLS Handshake / Proxy Resilience

- **Scope**: Close two root-cause reliability defects confirmed in read-only audits (`#262`, `#263`) across the sandbox image pipeline and Rust HTTP/TLS transport layer:
  1. **Sandbox Synchronous Dynamic Image Proxy & Height/Recovery (`elaina-rs/Web/src/Sandbox/{proxyRouter.ts,host.ts}`, `elaina-rs/Web/scripts/check-theater-stage.mjs`)**:
     - Intercept `HTMLImageElement.prototype.src`, `Element.prototype.setAttribute("src"|"style")`, `Element.prototype.innerHTML`, and `Element.prototype.insertAdjacentHTML` (using inert `<template>` HTML5 parsing with zero script/network side effects) whenever `proxyAvailable` is true so dynamic script-rendered `<img>` tags route through `/proxy?url=...` -> `Data/Theater/proxy_cache/` and strip `loading="lazy"` on proxied/gallery images.
     - Rescan `scanSandboxMediaSubtree` after inline scripts + `DOMContentLoaded`/`load` (`host.ts`), invoke `reportHeight(rpc)` on `img.load`, and restore previously hidden author-fallback images when rewritten to `/proxy?`.
  2. **Rust LLM Streaming TLS Handshake Resilience (`elaina-rs/crates/core/src/infra/providers/openai_compat_client.rs`)**:
     - Fix `is_transient_pre_send_connect_error` to inspect `crate::format_reqwest_error(err)` (full `Error::source()` cause chain), reduce `pool_idle_timeout` from `90s` -> `30s`, and add an adaptive `.use_rustls_tls()` fallback client across 3 idempotent pre-send connect/handshake retries (`250ms` refreshed default -> `600ms` rustls -> `1200ms` fresh rustls; zero billing risk; post-200 stream errors remain unretried).
  3. **Rust Sandbox Proxy TLS / Body-EOF Retry & GitHub CDN Fallback (`elaina-rs/crates/core/src/infra/sandbox_protocol.rs`)**:
     - Build proxy clients with `.use_rustls_tls()` and `pool_idle_timeout(30s)`, retry transient transport errors and `200 OK` mid-stream body EOF errors, and add GET-only public query-free `raw.githubusercontent.com` -> `fastly.jsdelivr.net` fallback on transport exhaustion (SSRF-validated, cached under the original canonical `raw.githubusercontent.com` key).
- **Affected surfaces**: `elaina-rs/Web/src/Sandbox/{proxyRouter.ts,host.ts}`, `elaina-rs/Web/scripts/check-theater-stage.mjs`, `elaina-rs/crates/core/src/infra/{providers/openai_compat_client.rs,sandbox_protocol.rs}`.
- **Path/OS compatibility check**: Uses pure DOM/HTML5 `<template>` interception and portable Rust `reqwest` (`rustls-tls` + existing SSRF validators); zero OS-specific APIs or hard-coded paths; works identically on Windows, Linux, macOS, and Android.
- **Verification**: `npm --prefix elaina-rs/Web run build` (rebuilding `sandbox/` bundles + `check:docs` + `check:theater-unit` incl. Block 63), `check:theater-worldinfo`, `check:theater-compat` (Playwright), `ELAINA_SKIP_WEB_BUILD=1 cargo check --workspace --all-targets`, `cargo check -p elaina-theater-android`, `cargo test -p elaina-core --no-default-features --lib`, and Debug `cargo build -p elaina-tauri`.
- **Real-run plan**: Deterministic Rust mock-server tests (cause-chain handshake retry, body-EOF retry, `raw.githubusercontent.com` -> `fastly.jsdelivr.net` mapping & query rejection), Web Block 63 + Playwright sandbox tests, and Windows Debug compilation; live upstream proxy-switch/relay behavior remains for user confirmation.
- **Startup sync plan**: Debug-only atomic deploy to `Startup/elaina-tauri-debug.exe` via `elaina-rs/scripts/deploy-debug.ps1 -SkipWeb` (NO `--release`, Release `Startup/elaina-tauri.exe` untouched, NO `git push`).
- **Rollback/follow-up risks**: Pre-send retries strictly exclude HTTP 4xx/5xx and post-200 LLM stream reads to guarantee zero duplicate billing; `<template>` interception skips `<script>`/`<style>`/`<textarea>`/`<svg>` and falls back to original HTML on any exception.

### Track 12 Result Record

- **Changed**: Added synchronous DOM/HTML5 `<template>` proxy interception (`HTMLImageElement.prototype.src`, `Element.prototype.setAttribute`, `innerHTML`, `insertAdjacentHTML`) with `loading="lazy"` stripping and hidden-fallback recovery in `Web/src/Sandbox/proxyRouter.ts`, plus post-script `scanSandboxMediaSubtree` rescan and `img.load` height reporting in `Web/src/Sandbox/host.ts` and Block 63 regression assertions in `Web/scripts/check-theater-stage.mjs`; fixed full cause-chain pre-send connect/handshake detection, `30s` idle pool timeout, and adaptive `.use_rustls_tls()` 3-step pre-send retry ladder in `crates/core/src/infra/providers/openai_compat_client.rs`; switched proxy clients to `.use_rustls_tls()` + `30s` pool timeout with mid-stream `200 OK` body-EOF retry and SSRF-validated GET-only public query-free `raw.githubusercontent.com` -> `fastly.jsdelivr.net` fallback in `crates/core/src/infra/sandbox_protocol.rs`.
- **Verified**: Web `npm --prefix E:\Elaina\elaina-rs\Web run build` (`tsc`, all 14+ gates incl. `check:docs` [254 links / 58 files], `check:core-boundaries` [0 debt, 0 violations], `check:protocol`, `check:release-gate` [v1.0.0], `check:theater-unit` [incl. Block 63], fresh `dist/sandbox/bridge.js` `209.69 kB`), `check:theater-worldinfo` (`6/6`), `check:theater-compat` (Playwright Scenarios A–N, M2, P, Q; vendor gzip `142.7 KB / 700 KB`); Rust `cargo check --workspace --all-targets` (0 warnings in `elaina-core` lib & `elaina-theater-android`), `cargo test -p elaina-core --no-default-features --lib` (`933/933`, 7 ignored), `infra::providers::openai_compat_client` (`42/42`), `infra::sandbox_protocol` (`21/21`), `cargo test -p elaina-tauri --lib` (`56/56`), and Debug-only `cargo build -p elaina-tauri` (`19.90s`) — **PASS**.
- **Real-run result**: Automated Web build, Block 63 interceptor checks, Playwright compat suite, Rust unit/mock-server retry & fallback tests, and Windows Debug compilation passed; live desktop verification on `"海棠重置版"` (`"制服"`/`"赤裸"` dynamic outfit portraits) and live `api.chr1.com` relay handshakes remains pending user confirmation.
- **Startup sync result**: deployed Debug-only atomically (`Startup/elaina-tauri-debug.exe`, 76.27 MB, SHA-256 `1022D18028BBE5CFB834F335B5C995D78A547FB8A3F872AC20958E3CB2DC9690`, prior copy archived to `Startup/.backup/elaina-tauri-debug.previous.exe`; Release `Startup/elaina-tauri.exe` intentionally untouched).
- **Problems encountered**: None.
- **Remaining risks/follow-up**: Monitor third-party card scripts that mutate images via exotic DOM APIs outside `src`/`setAttribute`/`innerHTML`/`insertAdjacentHTML` (`scanSandboxMediaSubtree` post-script rescan acts as fallback); live `api.chr1.com` handshake telemetry remains for user observation.
- **Commit**: `fix(theater): intercept dynamic sandbox images into proxy disk cache and add rustls TLS handshake retry`

---

## Track 13 Planning Record: Sparks Anti-Omniscience, Conditional Empty Widgets & `/ruby` Slash Bridge

- **Scope**: Fix three gameplay and SillyTavern-compatibility defects across Rust core and the Web sandbox runtime (Debug-only, zero `--release`):
  1. **Sparks & Main-Turn `<options>` Anti-Omniscience Guardrail (`crates/core/src/runtime/theater/memory_ops.rs`, `crates/core/src/service/performance/prompt_assembler.rs`)**:
     - In sidecar `generate_sparks`, stop injecting `card.description` and omniscient `<summary>` blocks, strip `<background>`/`<think>`/`<think_nya>`/`<cot>`/`<comment>`/`<details>` so only visible scene prose and player inputs are fed, and tighten `sys_prompt` to enforce the protagonist's finite-knowledge boundary (forbidding leaks of undisclosed secrets, locked containers, unopened bags, NPC inner thoughts, or offstage updates) while preserving 1 plot-advancement spark.
     - For main-turn `<options>`, when an assembled prompt requests `<options>`, inject a concise near-end `@D1` player-epistemic-boundary guardrail so generated choices never leak omniscient `<summary>`/`<background>`/worldbook secrets across any preset.
  2. **Conditional Empty-Render Widget Handling (`elaina-rs/Web/src/UI/Theater/TheaterHtmlWidget.tsx`)**:
     - Distinguish clean zero-error conditional empty renders (`emptyRender === true && scriptErrorCount === 0 && failedUrls.length === 0`, e.g., conditional NSFW illustration widgets matching zero variants) from broken/crashed widgets without breaking existing Playwright circuit-breaker scenarios, rendering a quiet collapsible/muted notice instead of a red crash/circuit-breaker banner.
  3. **End-to-End `/ruby` Slash Command Bridge (`crates/core/src/runtime/theater/{persona_analyzer.rs,dispatch.rs}`, `elaina-rs/Web/src/Service/{commandBus.ts,theaterApi.ts}`, `elaina-rs/Web/src/Sandbox/tavernBridge.ts`, `elaina-rs/Web/src/UI/Theater/TheaterHtmlWidget.tsx`)**:
     - Wire `/ruby key="..." json=true read` (`theater_ruby_read`) and `/ruby task="..." json=true run` (`theater_ruby_run`), resolving native card RUBY tasks even when the session auto-analyzer uses four-part consciousness (`living_mind_four`), executing single-task analysis via the existing persona-analyzer runner, persisting into `branchPersonaDossiers`, and returning `{ key, content }` JSON to the card's `triggerSlash` / `executeSlashCommands` promise.
- **Affected surfaces**: `elaina-rs/crates/core/src/runtime/theater/{memory_ops.rs,persona_analyzer.rs,dispatch.rs}`, `elaina-rs/crates/core/src/service/performance/prompt_assembler.rs`, `elaina-rs/Web/src/Service/{commandBus.ts,theaterApi.ts}`, `elaina-rs/Web/src/Sandbox/tavernBridge.ts`, `elaina-rs/Web/src/UI/Theater/TheaterHtmlWidget.tsx`.
- **Path/OS compatibility check**: Pure Rust runtime/prompt logic and React/TypeScript sandbox JSON-RPC; zero OS-specific APIs or hard-coded paths; identical on desktop and Android (`elaina-core --no-default-features`).
- **Verification**: `npm --prefix elaina-rs/Web run build` (rebuilding `sandbox/bridge.js` + `tsc` + all 14+ gates incl. `check:docs`, `check:protocol`, `check:theater-unit`), `check:theater-worldinfo`, `check:theater-compat` (Playwright), `ELAINA_SKIP_WEB_BUILD=1 cargo check --workspace --all-targets`, `cargo test -p elaina-core --no-default-features --lib`, `cargo test -p elaina-tauri --lib`, and Debug `cargo build -p elaina-tauri`.
- **Real-run plan**: Deterministic Rust unit tests covering visible-only `generate_sparks` scrubbing, `<options>` `@D1` epistemic guardrail injection, and `theater_ruby_read`/`theater_ruby_run` native-task fallback, plus Web/Playwright tests covering zero-error empty widget notice vs real crash circuit-breaker and `/ruby` slash promise resolution.
- **Startup sync plan**: Debug-only atomic deploy to `Startup/elaina-tauri-debug.exe` via `elaina-rs/scripts/deploy-debug.ps1 -SkipWeb` (NEVER `--release`, Release `Startup/elaina-tauri.exe` untouched, NO `git push`).
- **Rollback/follow-up risks**: Preserving existing Playwright empty-render crash/circuit-breaker checks ensures broken widgets with script/URL failures still surface errors; `/ruby run` honors existing per-session cancellation and error reporting.

### Track 13 Result Record

- **Changed**: Enforced visible-prose-only scrubbing (`card.description`, `<summary>`, `<background>`, `<think>`, `<cot>`, `<comment>`, `<details>` stripped) and protagonist finite-knowledge guardrail in sidecar `generate_sparks` (`crates/core/src/runtime/theater/memory_ops.rs`) plus near-end `@D1` anti-omniscience `<options>` guardrail (`crates/core/src/service/performance/prompt_assembler.rs`); distinguished clean zero-error conditional empty widgets from broken crash widgets (`Web/src/UI/Theater/TheaterHtmlWidget.tsx`); wired end-to-end `/ruby read` & `/ruby run` slash commands (`theater_ruby_read`, `theater_ruby_run` with native-task fallback under `living_mind_four` in `runtime/theater/{persona_analyzer.rs,dispatch.rs}`, `Web/src/Service/{commandBus.ts,theaterApi.ts}`, `Web/src/Sandbox/tavernBridge.ts`, `TheaterHtmlWidget.tsx`), plus Block 64 regression assertions in `Web/scripts/check-theater-stage.mjs`.
- **Verified**: Web `npm --prefix E:\Elaina\elaina-rs\Web run build` (`tsc`, all 14+ gates incl. `check:docs` [254 links / 58 files], `check:core-boundaries` [0 debt, 0 violations], `check:protocol`, `check:release-gate` [v1.0.0], `check:theater-unit` [incl. Block 64], fresh `dist/sandbox/bridge.js` `212.39 kB`), `check:theater-worldinfo` (`6/6`), `check:theater-compat` (Playwright Scenarios A–N, M2, P, Q; vendor gzip `142.7 KB / 700 KB`); Rust `cargo check --workspace --all-targets` (0 warnings in `elaina-core` lib & `elaina-theater-android`), `cargo test -p elaina-core --no-default-features --lib` (`937/937`, 7 ignored), 3 Theater integration suites (`22/22`: `theater_memory_audit` 8/8, `theater_episodic_continuity` 4/4, `theater_preset_compat` 10/10), `cargo test -p elaina-tauri --lib` (`56/56`), and Debug-only `cargo build -p elaina-tauri` (`14.65s`) — **PASS**.
- **Real-run result**: Automated Web build, Block 64 checks, Playwright compat suite, Rust unit/integration suites, and Windows Debug compilation passed; live desktop verification on `"海棠重置版"` (`"分析"`/`"分析从属"` `/ruby` actions, `"插图nsfw"` empty-render handling, and live Sparks anti-omniscience quality) remains pending user confirmation.
- **Startup sync result**: deployed Debug-only atomically (`Startup/elaina-tauri-debug.exe`, 76.35 MB, SHA-256 `B7F070CCD520C93085F5ABAA8C8227ADA83543B6772E85FBE66BE0FD9B06A83B`, stopped locked PID 35960, prior copy archived to `Startup/.backup/elaina-tauri-debug.previous.exe`; Release `Startup/elaina-tauri.exe` intentionally untouched).
- **Problems encountered**: None.
- **Remaining risks/follow-up**: Monitor third-party card `/ruby` flag variations and verify live Sparks anti-omniscience + `"插图nsfw"` UX on desktop.
- **Commit**: `fix(theater): enforce sparks anti-omniscience, quiet zero-error empty widgets, and wire /ruby card slash commands`

---

## Track 14 Planning Record: Popover, Status Ledger & Consciousness Drawer Visual Craft & Readability Overhaul

- **Scope**: Pure-frontend visual craft, readability, and plain-language copy polish across three Theater surfaces (zero data-model or backend schema changes; Debug-only deploy):
  1. **Director Popover & Footer Popovers Typography/Spacing (`Web/src/UI/Theater/{TheaterComposerToolbar.tsx,components/TheaterPopoverSurface.tsx}`)**: Lift cramped `10px–11px` micro-copy to readable `12.5px–13.5px` (`leading-[1.6]`), widen the Director popover (`w-[420px]`), remove nested box-in-box clutter, and add crisp section icons with generous spacing across single-turn notes, pinned scene constraints, and quick prompts.
  2. **Status Ledger / Memory Table Structured Reading Cards (`Web/src/UI/Theater/{TheaterMemoryLedgerPanel.tsx,TheaterStatusDockWing.tsx}`)**: Replace cramped 2-column semicolon-joined walls of text with icon-led vertical field sections, automatic semicolon/prefix bullet-and-pill splitting (known / unfulfilled / unexposed / unclear / admitted status prefixes), collapsible long-field overflow (`> 4` items or `> 220` chars), and comfortable `13px` (`leading-[1.68]`) typography.
  3. **Consciousness Drawer Plain-Language & Progressive Disclosure (`Web/src/UI/Theater/{TheaterPersonaAnalyzerPanel.tsx,persona/WorldLawsAndObligationsSection.tsx}`)**: Replace dense engineering jargon (`@D2`, internal hypothesis/proposal terms) with clear player-facing Chinese copy, collapse empty contracts/obligations sections (`0` obligations and `0` accounts) into a compact 1-line disclosure bar by default (auto-expanding when populated), and lift typography and spacing across the drawer.
- **Affected surfaces**: `elaina-rs/Web/src/UI/Theater/{TheaterComposerToolbar.tsx,components/TheaterPopoverSurface.tsx,TheaterMemoryLedgerPanel.tsx,TheaterStatusDockWing.tsx,TheaterPersonaAnalyzerPanel.tsx,persona/WorldLawsAndObligationsSection.tsx}`, `elaina-rs/Web/scripts/check-theater-stage.mjs`.
- **Path/OS compatibility check**: Pure React/TypeScript/CSS visual polish using existing `--th-*` tokens; zero OS-specific APIs, zero hard-coded paths, and responsive across desktop and mobile viewports.
- **Verification**: `npm --prefix elaina-rs/Web run build` (`tsc`, all 14+ gates incl. `check:docs`, `check:theater-unit`, `vite build`), `check:theater-worldinfo`, `check:theater-compat` (Playwright), and Debug `cargo build -p elaina-tauri`.
- **Real-run plan**: Automated Web build, static stage checks, Playwright compat suite (desktop & mobile zero overflow), and Windows Debug compilation; live visual spacing, legibility, and copy tone across all 4 themes remain for user desktop confirmation.
- **Startup sync plan**: Debug-only atomic deploy to `Startup/elaina-tauri-debug.exe` via `elaina-rs/scripts/deploy-debug.ps1 -SkipWeb` (NEVER `--release`, Release `Startup/elaina-tauri.exe` untouched, NO `git push`).
- **Rollback/follow-up risks**: Preserve existing `data-testid` attributes and interactive controls (`play-mode-runtime-status`, `new-resource-account-form`, `persona-analyzer-cancel-btn`, etc.) so all automated tests remain intact; rollback is a clean revert commit.

### Track 14 Result Record

- **Changed**: Lifted popover typography (`12.5px–13.5px`, `leading-[1.6]`), widened Director popover (`w-[420px]`), and simplified layout spacing (`TheaterPopoverSurface.tsx`, `TheaterComposerToolbar.tsx`); redesigned Status Ledger & dock wing into icon-led vertical reading cards with semicolon/status-prefix bullet pills and collapsible long-field overflow (`TheaterMemoryLedgerPanel.tsx`, `TheaterStatusDockWing.tsx`); replaced engineering jargon with plain player-facing copy, added compact 1-line disclosure for empty contracts/accounts, and lifted typography/spacing across the Consciousness drawer (`TheaterPersonaAnalyzerPanel.tsx`, `persona/WorldLawsAndObligationsSection.tsx`, `overlays/TheaterConsciousnessDrawer.tsx`).
- **Verified**: Web `npm run build` (`tsc`, all 14 gates incl. `check:docs` [254 links / 58 files], `check:core-boundaries` [12/12 PASS, 0 debt], `check:protocol`, `check:release-gate` [v1.0.0], `check:theater-unit`, `vite build` 6.91s), `check:theater-worldinfo` (`6/6`), `check:theater-compat` (Playwright Scenarios A–N, M2, P, Q; vendor gzip `142.7 KB / 700 KB`), and Debug-only `cargo build -p elaina-tauri` (`40.95s`, 0 new warnings) — **PASS**.
- **Real-run result**: Automated Web build, Playwright compat suite (zero `oklab`/luminance or selector regressions), and Windows Debug compilation passed; live desktop visual legibility and spacing across all 4 themes remain pending user confirmation.
- **Startup sync result**: deployed Debug-only atomically (`Startup/elaina-tauri-debug.exe`, 76.36 MB, SHA-256 `675404F3D779F6A7902A571332A957D3288F5DC50320C2FE316945CC5A3F426E`, stopped locked PID 32696, prior copy archived to `Startup/.backup/elaina-tauri-debug.previous.exe`; Release `Startup/elaina-tauri.exe` untouched).
- **Problems encountered**: None.
- **Commit**: `polish(theater): overhaul popover, status ledger, and consciousness drawer readability and copy`

---

### Track 15 Planning Record: Chronicle Timeline Precedence & Resolved-Hook Reconciliation

- **Problem**: Immutable historical chronicles freeze pending hooks as of the end of each archived batch, causing stale hooks from earlier chapters to conflict with later turns once injected into main-turn system prompts or persona/memory sidecars (especially after later resolving turns leave raw history). Zero extra LLM calls; 100% KV-cache prefix preserving; zero schema changes.
- **Scope & Affected Surfaces**:
  1. `elaina-rs/crates/core/src/service/performance/prompt_assembler.rs`: Add a static, KV-cache-preserving timeline-precedence directive directly beneath the long-term story summary heading stating that pending hooks in older chronicles are superseded whenever later chronicles, memory ledgers, or raw turns resolve them.
  2. `elaina-rs/crates/core/src/runtime/theater/persona_analyzer.rs`: Add timeline-precedence framing to `build_story_memory_context` and analyzer context across all 4 pipelines (single RUBY, unified ontology, combined deep, `living_mind_four`) so resolved earlier hooks are never resurrected.
  3. `elaina-rs/crates/core/src/runtime/theater/memory_ops.rs`: In `archive_chronicle_batch_for_leaf`, pass compact read-only prior branch chronicles (`end_chapter < start_chapter`, capped `<= 1,500` chars) before the batch transcript and update `default_sys_prompt` to time-bound pending hooks to batch end and explicitly record settled prior hooks; update `consolidate_chronicles_for_leaf` and `summarize_story_for_leaf` prompts to reconcile/drop resolved hooks from the pending ledger into settled plot overview; add compact timeline-precedence note in `compose_branch_chronicles_for_memory_backfill`.
- **Path/OS compatibility check**: Pure Rust prompt formatting and in-memory branch filtering; zero OS-specific APIs or hard-coded paths; identical across desktop and Android.
- **Verification**: Targeted `cargo test -p elaina-core` unit tests across `prompt_assembler`, `persona_analyzer`, and `memory_ops`, `npm --prefix elaina-rs/Web run check:docs`, and Debug-only `cargo build -p elaina-tauri`.
- **Real-run & Startup sync plan**: Deterministic Rust unit tests verifying KV-cache-static precedence framing, prior-chronicle injection cap (`<= 1,500` chars), and prompt reconciliation instructions, followed by atomic Debug-only deploy to `Startup/elaina-tauri-debug.exe` (NEVER `--release`; Release untouched).
- **Rollback/follow-up risks**: Keep existing test anchor substrings (`prompt_assembler.rs` & `persona_analyzer.rs`) intact; rollback is a clean revert commit with zero data migration.

### Track 15 Result Record

- **Changed**: Added static, KV-cache-preserving timeline-precedence directive beneath long-term story summary heading (`service/performance/prompt_assembler.rs`); added chronicle timeline-precedence framing to `build_story_memory_context` across all 4 analyzer pipelines (`runtime/theater/persona_analyzer.rs`); injected compact read-only prior branch chronicles (`<= 1,500` chars) and resolved-hook reconciliation rules into `archive_chronicle_batch_for_leaf`, `consolidate_chronicles_for_leaf`, `summarize_story_for_leaf`, and `compose_branch_chronicles_for_memory_backfill` (`runtime/theater/memory_ops.rs`), with new unit tests across all three modules.
- **Verified**: **105 targeted Rust tests PASS** (`service::performance::prompt_assembler` 64/64, `runtime::theater::persona_analyzer` 20/20, `runtime::theater::memory_ops` 13/13, `--test theater_memory_audit` 8/8), `npm --prefix E:\Elaina\elaina-rs\Web run check:docs` (`254 links in 58 files`), and Debug-only `cargo build -p elaina-tauri` (`27.97s`, 0 warnings in `elaina-core` lib) — **PASS**.
- **Real-run result**: Deterministic Rust unit/integration tests verifying KV-static precedence framing, `<= 1,500`-char prior-chronicle filtering, and reconciliation prompts passed; live multi-chapter LLM hook-retirement behavior remains pending user desktop playtest.
- **Startup sync result**: deployed Debug-only atomically (`Startup/elaina-tauri-debug.exe`, 76.38 MB, SHA-256 `8C89FBADD24EB96FAC4E65E42DBA2E5F928E4A9AE5F49D6C091D8F57E4A933F0`, prior copy archived to `Startup/.backup/elaina-tauri-debug.previous.exe`; Release `Startup/elaina-tauri.exe` untouched).
- **Problems encountered**: None.
- **Commit**: `fix(theater): enforce chronicle timeline precedence and resolved-hook reconciliation`

---

### Track 16 Planning Record: Card-Agnostic Multi-Role Inline Promotion & Cross-Origin Overlay rAF Deadlock Fix

- **Problems** (verified across 130 local cards, zero card-specific names/selectors):
  1. **Cross-origin `rAF` deadlock (27 cards)**: In Tauri (`tauri.localhost` -> `elaina-sandbox.localhost`), Blink suspends `requestAnimationFrame` inside zero-painted (`opacity: 0; clip-path: inset(100%)`) cross-origin iframes, permanently latching `sessionOverlayRafPending = true` in `Sandbox/host.ts` so `elaina_session_overlay_state` is never emitted and floating overlays (FABs/phones/orbs) stay permanently hidden.
  2. **Multi-role status+inline engine exclusion (11 cards)**: `TavernCompatRenderer.tsx` excludes `dedicatedStatusScriptIds` from `tryPromoteInlineSlot`, preventing multi-role engine scripts from promoting interactive inline card widgets into live sandboxes (leaving them as dead static Shadow DOM HTML without click listeners), while pure-display dialogue bubbles must remain lightweight static fragments.
- **Scope & Affected Surfaces**:
  1. `elaina-rs/Web/src/Sandbox/host.ts`: Pair `rAF` with a `setTimeout` fallback (cleared on flush and teardown) in `scheduleSessionOverlayScan` and any other cross-origin-throttlable `rAF` latches; emit synchronous `emitSessionOverlayStateNow()` immediately after session script boot.
  2. `elaina-rs/Web/src/UI/Theater/renderers/{TavernCompatRenderer.tsx,hostMountRouter.ts}`: Allow eligible interactive widget slots to match multi-role scripts even when also mounted as `host_status_*`, while keeping pure-display prose dialogue bubbles unpromoted; add card-agnostic `suppressHostStatusChrome` marking initial `.mes_text` children (`data-elaina-slot-origin="1"`) to hide duplicate appended status chrome inside inline promoted slots.
  3. `elaina-rs/Web/scripts/{check-theater-compat-runtime.mjs,check-theater-stage.mjs}`: Add true cross-origin (`localhost` -> `127.0.0.1`) hidden-overlay unclipping Playwright regression and multi-role inline slot promotion + status-chrome suppression + dialogue-bubble exclusion assertions.
- **Path/OS compatibility check**: Pure TypeScript/DOM/CSS sandbox scheduling and rendering; zero OS-specific APIs or hard-coded paths; identical on desktop and Android.
- **Verification & Startup sync**: `npm --prefix elaina-rs/Web run build`, `check:theater-worldinfo`, `check:theater-compat`, `ELAINA_SKIP_WEB_BUILD=1 cargo build -p elaina-tauri` (Debug ONLY), and atomic deploy to `Startup/elaina-tauri-debug.exe` (NEVER `--release`; Release untouched).
- **Rollback/follow-up risks**: Ensure `setTimeout` fallback timers clear on flush/unmount to avoid duplicate emissions and preserve platform live-iframe concurrency caps (`<= 2` desktop / `<= 1` mobile).

### Track 16 Result Record

- **Changed**: Paired `rAF` with a `setTimeout` fallback (cleared on flush/teardown) and immediate post-boot `emitSessionOverlayStateNow()` in `Web/src/Sandbox/host.ts` + `overlayPinner.ts` to eliminate cross-origin Blink `rAF` deadlock on hidden overlays; enabled card-agnostic multi-role inline widget promotion with `suppressHostStatusChrome` (`data-elaina-slot-origin="1"`) while preserving pure-display dialogue bubble exclusion (`Web/src/UI/Theater/renderers/{TavernCompatRenderer.tsx,hostMountRouter.ts}`); added true cross-origin (`localhost` -> `127.0.0.1`) Scenario Q4 Playwright regression (`check-theater-compat-runtime.mjs`) and Block 65 assertions (`check-theater-stage.mjs`).
- **Verified**: Web `npm run build` (`tsc`, all 14 gates incl. `check:docs` [254 links / 58 files], `check:core-boundaries` [12/12 PASS, 0 debt], `check:protocol`, `check:release-gate` [v1.0.0], `check:theater-unit` [Blocks 1–65 PASS], `vite build` 5.84s, `bridge.js` `213.52 kB`), `check:theater-worldinfo` (`6/6`), `check:theater-compat` (Playwright Scenarios A–N, M2, P, Q incl. Scenario Q4 cross-origin unclipping; vendor gzip `142.7 KB / 700 KB`), and Debug-only `cargo build -p elaina-tauri` (`10.97s`, 0 new warnings) — **PASS**.
- **Real-run result**: Automated Web build, Block 65 assertions, true cross-origin Scenario Q4 Playwright verification, and Windows Debug compilation passed; live desktop confirmation across multi-role/floating-overlay cards remains pending user playtest.
- **Startup sync result**: deployed Debug-only atomically (`Startup/elaina-tauri-debug.exe`, 76.38 MB, SHA-256 `54941BC5DDA1146C4BEED20DA57CAB683A7BA77A1385AF5F0253D4ECDC2B7412`, stopped locked PID 36144, prior copy archived to `Startup/.backup/elaina-tauri-debug.previous.exe`; Release `Startup/elaina-tauri.exe` untouched).
- **Problems encountered**: One pre-existing transient Playwright `L3107` Stop-button timing flake on run 1 passed cleanly on idle-CPU retry (zero Track 16 changes to turn cancel path).
- **Commit**: `fix(theater): fix cross-origin overlay rAF deadlock and promote multi-role inline widgets`

---

### Track 17 Planning Record: Four-Mind Analyzer Prose Clamping, Field-Limit Alignment & Drawer Error/Toast Polish

- **Problem**: `parse_living_mind_analyzer_json` forwarded unclamped LLM prose fields into `validate_and_apply_analyzer_delta`, where descriptive fields such as `claim basis` were rejected at `160` chars (`MAX_MIND_SHORT_TEXT_CHARS`), discarding valid analysis runs and exposing raw English validator messages in the Consciousness drawer; meanwhile, the floating stage notice toast overlapped the top of the right-hand Consciousness drawer header.
- **Scope & Affected Surfaces**:
  1. `elaina-rs/crates/core/src/domain/stage/living_mind.rs`: Raise descriptive prose limits (`claim basis`, `claim conditions`, `belief source`, `noOp reason`) from `MAX_MIND_SHORT_TEXT_CHARS` (`160`) to `MAX_MIND_TEXT_CHARS` (`360`, keeping ID fields at `160`); add graceful char/punctuation-boundary clamping (`...`) for LLM prose fields and list/op count caps inside `parse_living_mind_analyzer_json` while keeping `validate_and_apply_analyzer_delta`'s strict invariants intact for direct API/security callers; add unit tests for overlong LLM clamping and strict validator preservation.
  2. `elaina-rs/Web/src/UI/Theater/{TheaterPersonaAnalyzerPanel.tsx,TheaterWindow.tsx}`: Map common raw English mind-journal validation errors to concise plain-Chinese explanations and adjust floating notice toast placement so it does not cover the Consciousness drawer header.
- **Path/OS compatibility check**: Pure Rust domain parsing and React/TypeScript UI styling; zero OS-specific APIs or hard-coded paths; identical on desktop and Android.
- **Verification & Startup sync**: `cargo test -p elaina-core --lib domain::stage::living_mind`, `npm --prefix elaina-rs/Web run build`, `ELAINA_SKIP_WEB_BUILD=1 cargo build -p elaina-tauri` (Debug ONLY), and atomic deploy to `Startup/elaina-tauri-debug.exe` (NEVER `--release`; Release untouched).
- **Rollback/follow-up risks**: Preserve 100% of direct-validator security tests in `living_mind.rs` and avoid breaking existing toast z-index/layout contracts in `TheaterWindow.tsx`.

### Track 17 Result Record

- **Changed**: Raised descriptive prose limits (`claim basis`, `claim conditions`, `belief source`, `noOp reason`) to `360` chars and added graceful punctuation/char-boundary clamping plus list/op count caps inside `parse_living_mind_analyzer_json` while keeping `validate_and_apply_analyzer_delta` strict (`crates/core/src/domain/stage/living_mind.rs`, with new regression test); mapped raw English mind-journal validation errors to concise player-facing Chinese explanations (`Web/src/UI/Theater/TheaterPersonaAnalyzerPanel.tsx`); adjusted stage notice toast placement so it never overlaps the right-hand Consciousness drawer header (`Web/src/UI/Theater/TheaterWindow.tsx`).
- **Verified**: Web `npm run build` (`tsc`, all 14 gates incl. `check:docs` [254 links / 58 files], `check:core-boundaries` [12/12 PASS, 0 debt], `check:protocol`, `check:release-gate` [v1.0.0], `check:theater-unit`, `vite build` 6.52s), Rust `domain::stage::living_mind` (`8/8`) + `runtime::theater::persona_analyzer` (`20/20`), and Debug-only `cargo build -p elaina-tauri` (`23.94s`, 0 new warnings) — **PASS**.
- **Real-run result**: Automated Rust unit tests (overlong LLM clamping + strict direct-validator preservation), full Web build/gates, and Windows Debug compilation passed; live desktop confirmation of Consciousness drawer errors and toast clearance remains pending user playtest.
- **Startup sync result**: deployed Debug-only atomically (`Startup/elaina-tauri-debug.exe`, 76.39 MB, SHA-256 `3DD8901D1A880CE9C9F6A3AC39678163BB095885B7B3D8ADFB3470C7AD0554F9`, stopped locked PID 33788, prior copy archived to `Startup/.backup/elaina-tauri-debug.previous.exe`; Release `Startup/elaina-tauri.exe` untouched).
- **Problems encountered**: None.
- **Commit**: `fix(theater): clamp living-mind analyzer prose, localize drawer errors, and avoid drawer toast overlap`

---

### Track 18 Planning Record: Clean Prose Footer & `TheaterStatusCard` / Status Dossier Readability Overhaul

- **Problem**: The auto-generated `TheaterStatusDossierFooter` strip appended below prose duplicates the top status-bar dock entry and clutters clean reading, while `TheaterStatusCard` suffers from hardcoded parchment colors (`#FAF4E8`/`#5C4426`/`#C5A265`), cramped `10px–11px` 3-column truncated grids, all-expanded 8-section walls of raw `key: value` text, and missing section navigation or semantic icons.
- **Scope & Affected Surfaces**:
  1. `elaina-rs/Web/src/UI/Theater/renderers/{TavernCompatRenderer.tsx,GrimoirePageRenderer.tsx}`: Remove the auto-appended `TheaterStatusDossierFooter` strip below prose while leaving native card HTML status widgets untouched (MVU status remains accessible via the top status-bar dock button and wide status modal).
  2. `elaina-rs/Web/src/UI/Theater/{renderers/theaterRenderPrimitives.tsx,TheaterFolio.css,TheaterStatusDockWing.tsx,overlays/TheaterWideStatusModal.tsx}`: Redesign `TheaterStatusCard` and add a shared `TheaterStatusDossierCollection` section navigator ("All" + per-section pills with counts when `> 2` sections), token-driven `--th-*` surfaces across all 5 themes (zero Tailwind v4 `[var(--th-...)]/N` opacity modifiers), crisp `12.5px–13.5px` typography, responsive 1–2 column metric/KPI cards without aggressive truncation, semantic icons, and structured sub-item splitting + collapsible long text fields reusing `parseLedgerFieldDisplayItems`.
- **Path/OS compatibility check**: Pure React/TypeScript/CSS styling using existing `--th-*` tokens; zero OS-specific APIs or hard-coded paths; responsive across desktop and mobile viewports.
- **Verification & Startup sync**: `npm --prefix elaina-rs/Web run build` (`tsc`, all 14 gates incl. `check:docs` & `check:theater-unit`), `check:theater-worldinfo`, `check:theater-compat`, `ELAINA_SKIP_WEB_BUILD=1 cargo build -p elaina-tauri` (Debug ONLY), and atomic deploy to `Startup/elaina-tauri-debug.exe` (NEVER `--release`; Release untouched).
- **Rollback/follow-up risks**: Update any stage test assertions referencing `TheaterStatusDossierFooter` intentionally while preserving native card HTML status rendering and wide status modal accessibility.

### Track 18 Result Record

- **Changed**: Removed auto-appended `TheaterStatusDossierFooter` below prose (`GrimoirePageRenderer.tsx`, `TavernCompatRenderer.tsx`, `theaterTurnBlocks.tsx`) while preserving native card HTML status widgets and top status-bar/modal access; overhauled `TheaterStatusCard` and added shared `TheaterStatusDossierCollection` section navigator with `--th-*` token surfaces across all 5 themes, `12.5px–13.5px` typography, responsive 1–2 column metric cards, semantic icons, and structured sub-item splitting + collapsible long text (`theaterRenderPrimitives.tsx`, `TheaterFolio.css`, `TheaterStatusDockWing.tsx`, `overlays/TheaterWideStatusModal.tsx`).
- **Verified**: Web `npm run build` (`tsc`, all 14 gates incl. `check:docs` [254 links / 58 files], `check:core-boundaries` [12/12 PASS, 0 debt], `check:protocol`, `check:release-gate` [v1.0.0], `check:theater-unit`, `vite build` 4.46s), `check:theater-worldinfo` (`6/6`), `check:theater-compat` (first-run clean; vendor gzip `142.7 KB / 700 KB`; Playwright Scenarios A–N, M2, P, Q incl. Scenario L7c dark `.theater-status-card` contrast & panel switching), and Debug-only `cargo build -p elaina-tauri` (`10.34s`, 0 new warnings) — **PASS**.
- **Real-run result**: Automated Web build, Playwright compat suite (incl. Scenario L7c with zero `oklab`/luminance regressions), and Windows Debug compilation passed; live desktop visual confirmation of the redesigned status dock wing and wide status modal remains pending user playtest.
- **Startup sync result**: deployed Debug-only atomically (`Startup/elaina-tauri-debug.exe`, 76.39 MB, SHA-256 `81762BF44854AF874C636D5317FAB20FFBD36E9325877F30C4C64E4D517F198E`, stopped locked PID 33348, prior copy archived to `Startup/.backup/elaina-tauri-debug.previous.exe`; Release `Startup/elaina-tauri.exe` untouched).
- **Problems encountered**: None.
- **Commit**: `polish(theater): remove redundant prose status footer and overhaul TheaterStatusCard readability`

---

### Track 19 Planning Record: Empty Protocol Wrapper Cleanup, Closed-Tag Guard & Sandbox `body` Flex/Grid Forwarding

- **Problems** (100% card-agnostic):
  1. In Grimoire mode (`theaterRichText.ts`), extracting fenced status blocks inside nested custom wrappers (e.g., `<StatusBlock><status1>...</status1><status2>...</status2></StatusBlock>`) left empty closed wrapper shells behind, and Step 8 (unclosed protocol block guard) did not verify whether `</TagName>` existed in the matched body, falsely flagging closed wrappers as unclosed protocol blocks.
  2. In `elaina-sandbox` (`sandbox/host.html` + `Sandbox/host.ts`), the intermediate `<div id="elaina-sandbox-root">` (`display: flow-root; width: 100%`) intercepted card `body { display: flex; justify-content: center; }` / `body { display: grid; place-items: center; }` layouts, forcing centered card widgets flush-left.
- **Scope & Affected Surfaces**:
  1. `elaina-rs/Web/src/UI/Theater/theaterRichText.ts` & `elaina-rs/Web/scripts/check-theater-stage.mjs`: Strip leftover empty closed custom non-HTML wrapper shells after status/HTML extraction, require actual absence of `</TagName>` before flagging an unclosed protocol block, and add regression assertions.
  2. `elaina-rs/Web/src/Sandbox/host.ts` & `elaina-rs/Web/scripts/check-theater-compat-runtime.mjs`: Forward `body` flex/grid container layout properties (`display`, `flexDirection`, `flexWrap`, `justifyContent`, `alignItems`, `alignContent`, `justifyItems`, `gap`, grid tracks/flow) onto `#elaina-sandbox-root` (resetting cleanly on teardown) and add a Playwright centering regression test.
- **Path/OS compatibility check**: Pure TypeScript/DOM/CSS parsing and layout forwarding; zero OS-specific APIs or hard-coded paths; identical on desktop and Android.
- **Verification & Startup sync**: `npm --prefix elaina-rs/Web run build` (`tsc`, all 14 gates incl. `check:docs` & `check:theater-unit`), `check:theater-worldinfo`, `check:theater-compat`, `ELAINA_SKIP_WEB_BUILD=1 cargo build -p elaina-tauri` (Debug ONLY), and atomic deploy to `Startup/elaina-tauri-debug.exe` (NEVER `--release`; Release untouched).
- **Rollback/follow-up risks**: Keep `#elaina-sandbox-root` `width: 100%` and reset forwarded layout styles on root teardown so subsequent card mounts never inherit prior flex/grid properties.

### Track 19 Result Record

- **Changed**: Stripped empty closed custom non-HTML protocol wrapper shells after status/HTML extraction and required true absence of `</TagName>` before flagging unclosed protocol blocks (`Web/src/UI/Theater/theaterRichText.ts`, Block 66 regressions in `Web/scripts/check-theater-stage.mjs`); forwarded card `body` flex/grid container layout properties onto `#elaina-sandbox-root` with clean teardown reset (`Web/src/Sandbox/host.ts`, Scenario Q5 Playwright regression in `Web/scripts/check-theater-compat-runtime.mjs`).
- **Verified**: Web `npm run build` (`tsc`, all 14 gates incl. `check:docs` [254 links / 58 files], `check:core-boundaries` [12/12 PASS, 0 debt], `check:protocol`, `check:release-gate` [v1.0.0], `check:theater-unit` [Blocks 1–66 PASS], `vite build` 4.92s, `bridge.js` `214.99 kB`), `check:theater-worldinfo` (`6/6`), `check:theater-compat` (first-run clean; vendor gzip `142.7 KB / 700 KB`; Playwright Scenarios A–N, M2, P, Q incl. Scenario Q5 `body` flex & grid horizontal centering), and Debug-only `cargo build -p elaina-tauri` (`6.96s`, 0 new warnings) — **PASS**.
- **Real-run result**: Automated Web build, Block 66 assertions, Scenario Q5 Playwright centering verification, and Windows Debug compilation passed; live desktop visual confirmation across custom-wrapper and centered-widget cards remains pending user playtest.
- **Startup sync result**: deployed Debug-only atomically (`Startup/elaina-tauri-debug.exe`, 76.39 MB, SHA-256 `0E5B342EA7A5E69ABFD171BF377AB2E373E71E87D28AD79BCA375B90F6BA79F7`, prior copy archived to `Startup/.backup/elaina-tauri-debug.previous.exe`; Release `Startup/elaina-tauri.exe` untouched).
- **Problems encountered**: None.
- **Commit**: `fix(theater): strip empty protocol wrappers, guard closed tags, and forward sandbox body flex/grid layout`

---

### Track 20 Planning Record: Revert Consciousness Drawer Track 14C Layout to Compact `487f09e9` Design

- **Problem**: Track 14C (`5728c4ee`) over-padded the Consciousness Drawer (`TheaterPersonaAnalyzerPanel.tsx`, `persona/WorldLawsAndObligationsSection.tsx`, `overlays/TheaterConsciousnessDrawer.tsx`), introducing excessive vertical scatter, a duplicate subtitle row, and truncated or awkwardly wrapped controls.
- **Scope & Affected Surfaces**: Restore `elaina-rs/Web/src/UI/Theater/{TheaterPersonaAnalyzerPanel.tsx,persona/WorldLawsAndObligationsSection.tsx,overlays/TheaterConsciousnessDrawer.tsx}` cleanly to their compact pre-14C design at `487f09e9` while preserving Track 17B's (`882db3e2`) `formatPersonaAnalyzerError` Chinese error-mapping helper in `TheaterPersonaAnalyzerPanel.tsx`.
- **Path/OS compatibility check**: Pure React/TypeScript UI layout restoration; zero OS-specific APIs or hard-coded paths; identical across desktop and Android.
- **Verification & Startup sync**: `npm --prefix elaina-rs/Web run build` (`tsc`, all 14 gates incl. `check:docs` & `check:theater-unit`), `check:theater-compat`, `ELAINA_SKIP_WEB_BUILD=1 cargo build -p elaina-tauri` (Debug ONLY), and atomic deploy to `Startup/elaina-tauri-debug.exe` (NEVER `--release`; Release untouched).
- **Rollback/follow-up risks**: Confirm `formatPersonaAnalyzerError` remains wired on analyzer error surfaces and all existing `data-testid` selectors stay intact.

### Track 20 Result Record

- **Changed**: Restored compact pre-14C (`487f09e9`) Consciousness Drawer layout across `TheaterPersonaAnalyzerPanel.tsx`, `persona/WorldLawsAndObligationsSection.tsx`, and `overlays/TheaterConsciousnessDrawer.tsx` while preserving Track 17B's (`882db3e2`) `formatPersonaAnalyzerError` Chinese error-mapping helper.
- **Verified**: Web `npm run build` (`tsc`, all 14 gates incl. `check:docs` [254 links / 58 files], `check:core-boundaries` [12/12 PASS, 0 debt], `check:protocol`, `check:release-gate` [v1.0.0], `check:theater-unit`, `vite build` 9.02s, `TheaterConsciousnessDrawer` `116.87 kB`), `check:theater-compat` (first-run clean; vendor gzip `142.7 KB / 700 KB`; Playwright Scenarios A–N, M2, P, Q), and Debug-only `cargo build -p elaina-tauri` (`51.18s`, 0 new warnings) — **PASS**.
- **Real-run result**: Automated Web build, Playwright compat suite, and Windows Debug compilation passed; live desktop visual inspection of the restored compact Consciousness Drawer remains pending user confirmation.
- **Startup sync result**: deployed Debug-only atomically (`Startup/elaina-tauri-debug.exe`, 76.39 MB, SHA-256 `17F03AEA07289402911BB7D64DEE21E867A4B915C35F39A35B2F15F108809989`, stopped locked PID 31028, prior copy archived to `Startup/.backup/elaina-tauri-debug.previous.exe`; Release `Startup/elaina-tauri.exe` untouched).
- **Commit**: `fix(theater): restore compact consciousness drawer layout while preserving localized error mapping`

---

### Track 21 Planning Record: Consciousness Drawer Compact-Preserving Readability & Zero-Truncation Fix

- **Problem**: Even in the compact `487f09e9` Consciousness Drawer, `sm:grid-cols-4` inside a `480px` panel squeezed the 4-mode buttons (such as Four-Part Consciousness + Trial badge) into ~100px with ellipsis truncation, and many labels/descriptions used unreadable `9.5px–11px` micro-fonts.
- **Scope & Affected Surfaces**: Update `elaina-rs/Web/src/UI/Theater/{overlays/TheaterConsciousnessDrawer.tsx,TheaterPersonaAnalyzerPanel.tsx,persona/WorldLawsAndObligationsSection.tsx}` — widen drawer `w-[480px]` -> `w-[540px]`, strictly preserve compact spacing/structure (zero added boxes, zero bloated vertical gaps, zero duplicate subtitles), switch the 4-mode selector from `sm:grid-cols-4` + `truncate` to `grid-cols-2` with full untruncated labels + `whitespace-nowrap` on cadence/budget buttons, and lift all `9.5px–11.5px` micro-text to crisp `12px–13px`.
- **Path/OS compatibility check**: Pure React/TypeScript/Tailwind CSS refinement; zero OS-specific APIs or hard-coded paths; responsive on desktop and mobile (`max-w-[96vw]`).
- **Verification & Startup sync**: `npm --prefix elaina-rs/Web run build` (`tsc`, all 14 gates incl. `check:docs` & `check:theater-unit`), `check:theater-compat`, `ELAINA_SKIP_WEB_BUILD=1 cargo build -p elaina-tauri` (Debug ONLY), and atomic deploy to `Startup/elaina-tauri-debug.exe` (NEVER `--release`; Release untouched).
- **Rollback/follow-up risks**: Keep all existing `data-testid` hooks and `formatPersonaAnalyzerError` wiring untouched; confirm zero horizontal overflow on `390x844` mobile viewport.

### Track 21 Result Record

- **Changed**: Widened `TheaterConsciousnessDrawer.tsx` (`w-[480px]` -> `w-[540px]`, preserving compact layout and `max-w-[96vw]`); switched 4-mode selector from `sm:grid-cols-4` + `truncate` to `grid-cols-2` with full untruncated labels + `whitespace-nowrap` on cadence/budget buttons, and lifted `9.5px–11.5px` micro-fonts to `12px–13px` across `TheaterPersonaAnalyzerPanel.tsx` and `persona/WorldLawsAndObligationsSection.tsx`.
- **Verified**: Web `npm run build` (`tsc`, all 14 gates incl. `check:docs` [254 links / 58 files], `check:core-boundaries` [12/12 PASS, 0 debt], `check:protocol`, `check:release-gate` [v1.0.0], `check:theater-unit`, `vite build` 6.48s, `TheaterConsciousnessDrawer` `116.95 kB`), `check:theater-compat` (PASS on idle-CPU retry after 1 pre-existing `L3107` timing flake; vendor gzip `142.7 KB / 700 KB`; Playwright Scenarios A–N, M2, P, Q), and Debug-only `cargo build -p elaina-tauri` (`11.47s`, 0 new warnings) — **PASS**.
- **Real-run result**: Automated Web build, Playwright compat suite, and Windows Debug compilation passed; live desktop visual check of drawer width, zero-truncation 4-mode pills, and lifted typography remains pending user confirmation.
- **Startup sync result**: deployed Debug-only atomically (`Startup/elaina-tauri-debug.exe`, 76.39 MB, SHA-256 `3FAA50A2325579793E0E956623278C1E82F39249A5C480CB068A23BDD49864F3`, stopped locked PID 38500, prior copy archived to `Startup/.backup/elaina-tauri-debug.previous.exe`; Release `Startup/elaina-tauri.exe` untouched).
- **Commit**: `polish(theater): widen consciousness drawer, remove 4-mode truncation, and lift micro-fonts`

---

### Track 22 Planning Record: Consciousness Drawer 2x2 Tile Boundaries & `13px–14px` Font Lift

- **Problem**: Unselected buttons in the 2x2 consciousness mode selector used `border-transparent bg-transparent`, leaving them floating without clear tile boundaries, and `12px` drawer text still appeared small next to main reading prose.
- **Scope & Affected Surfaces**: Update `elaina-rs/Web/src/UI/Theater/{TheaterPersonaAnalyzerPanel.tsx,persona/WorldLawsAndObligationsSection.tsx,overlays/TheaterConsciousnessDrawer.tsx}` to give all 4 mode buttons crisp individual tile borders/surfaces (plus subtle dividers/borders on cadence and budget controls) and lift typography to `13.5px–14px` for mode/section titles & buttons and `13px` for descriptions/status lines (`12px` for compact badges) while preserving compact spacing.
- **Path/OS compatibility check**: Pure React/TypeScript/Tailwind CSS refinement; zero OS-specific APIs or hard-coded paths; responsive on desktop and mobile.
- **Verification & Startup sync**: `npm --prefix elaina-rs/Web run build`, `check:theater-compat`, `ELAINA_SKIP_WEB_BUILD=1 cargo build -p elaina-tauri` (Debug ONLY), and atomic deploy to `Startup/elaina-tauri-debug.exe` (NEVER `--release`; Release untouched).

### Track 22 Result Record

- **Changed**: Added crisp tile borders/surfaces to all 4 mode buttons (plus dividers/borders on cadence and budget controls) and lifted Consciousness Drawer typography to `13.5px–14px` for titles/buttons and `13px` for descriptions/status lines (`12px` for compact badges) across `TheaterPersonaAnalyzerPanel.tsx`, `persona/WorldLawsAndObligationsSection.tsx`, and `overlays/TheaterConsciousnessDrawer.tsx`.
- **Verified**: Web `npm run build` (`tsc`, all 14 gates incl. `check:docs` [254 links / 58 files], `check:core-boundaries` [12/12 PASS, 0 debt], `check:protocol`, `check:release-gate` [v1.0.0], `check:theater-unit`, `vite build` 6.13s, `TheaterConsciousnessDrawer` `117.91 kB`), `check:theater-compat` (PASS on idle-CPU retry after 1 pre-existing `L3107` timing flake; vendor gzip `142.7 KB / 700 KB`; Playwright Scenarios A–N, M2, P, Q), and Debug-only `cargo build -p elaina-tauri` (`9.18s`, 0 new warnings) — **PASS**.
- **Real-run result**: Automated Web build, Playwright compat suite, and Windows Debug compilation passed; live desktop visual check of 2x2 tile boundaries and `13px–14px` legibility remains pending user confirmation.
- **Startup sync result**: deployed Debug-only atomically (`Startup/elaina-tauri-debug.exe`, 76.39 MB, SHA-256 `33992F4844F210C2F4188B5F8DBEA51839F2B52DDF7F9ECB2B5D96A5D4F0F25A`, stopped locked PID 39424, prior copy archived to `Startup/.backup/elaina-tauri-debug.previous.exe`; Release `Startup/elaina-tauri.exe` untouched).
- **Commit**: `polish(theater): add 2x2 consciousness tile borders and lift drawer typography to 13-14px`

---

### Track 23 Planning Record: Sandbox Decorative-Canvas Height Lock, Interactive Iframe Scroll Anchoring, World Laws Default & Bubble Margin

- **Problems**:
  1. `Sandbox/host.ts`: `maybePromoteCollapsedPercentHeightRoot` locked `#elaina-sandbox-root` to fixed `height: var(--elaina-stage-vh)` (`body { overflow: hidden }`) when a script-rendered card had a decorative `aria-hidden="true"` / `pointer-events: none` ambient `<canvas>` before inline scripts populated the DOM, slicing tall pages in half with blank space below.
  2. `WorldLawsAndObligationsSection.tsx`: World Laws lacked an explicit collapse/expand toggle label and defaulted to expanded even with 11+ cached laws, crowding the Consciousness drawer.
  3. `crates/tauri/src/completion_bubble.rs`: `compute_bubble_work_area_rect` used `margin_y = 20.0 * scale`, overlapping transparent/floating Windows taskbars.
  4. `TheaterHtmlWidget.tsx` & `TheaterWindow.tsx`: `elaina:theater-iframe-resized` fired inside `setFrameHeight` before DOM commit, and `reapplyGraceScroll` hard-returned after the `850ms` stream window, leaving interactively expanded bottom card flyouts/docks clipped below `.theater-manuscript-leaf`.
- **Scope & Affected Surfaces**:
  1. `elaina-rs/Web/src/Sandbox/host.ts` & `elaina-rs/Web/scripts/check-theater-compat-runtime.mjs`: Auto-demote `elainaPercentRootPromoted` when `root.scrollHeight > root.clientHeight + 8`, skip decorative `aria-hidden="true"` / `pointer-events: none` canvases in `maybePromoteCollapsedPercentHeightRoot`, and add Scenario Q6 Playwright regression.
  2. `elaina-rs/Web/src/UI/Theater/persona/WorldLawsAndObligationsSection.tsx`: Add explicit collapse/expand chevron label and default collapsed when cached laws exist (auto-expanding on user-initiated distill or click).
  3. `elaina-rs/crates/tauri/src/completion_bubble.rs`: Raise `margin_y` from `20.0 * scale` to `72.0 * scale` and update unit tests so the completion bubble sits clearly above Windows taskbars.
  4. `elaina-rs/Web/src/UI/Theater/{TheaterHtmlWidget.tsx,TheaterWindow.tsx}`: Dispatch `elaina:theater-iframe-resized` in `useLayoutEffect` after `frameHeight` DOM commit with `{ delta, iframeEl }`, and allow post-stream positive interactive iframe growth (`delta > 0`) when the user was near bottom or the visible iframe overflows below `leafRect.bottom` to scroll `.theater-manuscript-leaf` down (capped so `iframeRect.top` never scrolls past `leafRect.top`).
- **Path/OS compatibility check**: Pure DOM/React/CSS sandbox logic plus portable DPI-scaled work-area geometry in `completion_bubble.rs` (zero hard-coded paths).
- **Verification & Startup sync**: `cargo test -p elaina-tauri --lib completion_bubble`, `npm --prefix elaina-rs/Web run build`, `check:theater-compat`, `ELAINA_SKIP_WEB_BUILD=1 cargo build -p elaina-tauri` (Debug ONLY), and atomic deploy to `Startup/elaina-tauri-debug.exe` (NEVER `--release`; Release untouched).

### Track 23 Result Record

- **Changed**: Skipped decorative `aria-hidden="true"` / `pointer-events: none` canvases and auto-demoted `elainaPercentRootPromoted` on `scrollHeight > clientHeight + 8` (`Web/src/Sandbox/host.ts`, Scenario Q6 Playwright regression in `check-theater-compat-runtime.mjs`); dispatched `elaina:theater-iframe-resized` post-commit in `useLayoutEffect` with `{ delta, iframeEl }` and anchored post-stream positive interactive iframe growth inside `.theater-manuscript-leaf` (`TheaterHtmlWidget.tsx`, `TheaterWindow.tsx`); added explicit collapse/expand toggle defaulting World Laws collapsed when cached (`persona/WorldLawsAndObligationsSection.tsx`); raised Win32 completion bubble `margin_y` to `72.0 * scale` (`crates/tauri/src/completion_bubble.rs`).
- **Verified**: Web `npm run build` (`tsc`, all 14 gates incl. `check:docs` [254 links / 58 files], `check:core-boundaries` [12/12 PASS, 0 debt], `check:protocol`, `check:release-gate` [v1.0.0], `check:theater-unit`, `vite build` 7.84s, `bridge.js` `215.32 kB`), `check:theater-worldinfo` (`6/6`), `check:theater-compat` (first-run clean; vendor gzip `142.7 KB / 700 KB`; Playwright Scenarios A–N, M2, P, Q incl. Scenario Q6), Rust `elaina-tauri --lib completion_bubble` (`10/10`), and Debug-only `cargo build -p elaina-tauri` (`9.68s`, 0 new warnings) — **PASS**.
- **Real-run result**: Automated Web build, Scenario Q6 Playwright height-lock verification, `completion_bubble` geometry tests, and Windows Debug compilation passed; live desktop verification of interactive bottom-dock scroll anchoring and taskbar bubble clearance remains pending user playtest.
- **Startup sync result**: deployed Debug-only atomically (`Startup/elaina-tauri-debug.exe`, 76.39 MB, SHA-256 `71DFD0DE7230117A411CAECAF34EC9C437B0078E4195782EC0DD1986BC898357`, stopped locked PID 15416, prior copy archived to `Startup/.backup/elaina-tauri-debug.previous.exe`; Release `Startup/elaina-tauri.exe` untouched).
- **Commit**: `fix(theater): unblock decorative-canvas height lock, anchor interactive iframe growth, collapse world laws, and raise bubble margin`

---

### Track 24 Planning Record: Four-Mind Safe JSON Syntax Repair & Friendly Background Toast Error

- **Problem**: `parse_living_mind_analyzer_json` rejected otherwise valid LLM JSON responses on minor syntax flaws (trailing commas `,}` / `,]`, raw unescaped control chars inside string literals, or bare ASCII identifier keys), and the background failure toast surfaced raw English `serde_json` parse errors verbatim.
- **Scope & Affected Surfaces**:
  1. `elaina-rs/crates/core/src/domain/stage/living_mind.rs`: Add deterministic two-pass syntax-only repair on `{...}` JSON objects (strict `serde_json::from_str` first; on `Err`, strip trailing commas outside strings, escape raw `\n`/`\r`/`\t` inside string literals, and quote bare ASCII identifier keys after `{`/`,` outside strings; retry `serde_json::from_str`) while strictly preserving non-JSON free-text rejection + unit tests.
  2. `elaina-rs/Web/src/UI/Theater/TheaterPersonaAnalyzerPanel.tsx` & background persona error toast emitter (`hooks/useTheaterEventStream.ts` / `hooks/useTheaterPersonaState.ts`): Map `invalid living_mind_four JSON` / `serde_json` parse errors to plain Chinese via `formatPersonaAnalyzerError` in both the Consciousness drawer and background toast.
- **Path/OS compatibility check**: Pure Rust parser and React/TypeScript UI error formatter; zero OS-specific APIs or hard-coded paths.
- **Verification & Startup sync**: `cargo test -p elaina-core --lib domain::stage::living_mind`, `npm --prefix elaina-rs/Web run build`, `ELAINA_SKIP_WEB_BUILD=1 cargo build -p elaina-tauri` (Debug ONLY), and atomic deploy to `Startup/elaina-tauri-debug.exe` (NEVER `--release`; Release untouched).

### Track 24 Result Record

- **Changed**: Added deterministic two-pass JSON syntax repair (trailing comma stripping, raw control-char escaping inside string literals, bare ASCII key quoting) to `parse_living_mind_analyzer_json` while strictly rejecting invalid/free-text responses (`crates/core/src/domain/stage/living_mind.rs`, with new unit test); extracted `persona/formatPersonaAnalyzerError.ts` and wired Chinese `invalid living_mind_four JSON` / `serde_json` parse error mapping across `TheaterPersonaAnalyzerPanel.tsx`, `hooks/useTheaterEventStream.ts`, and `hooks/useTheaterPersonaState.ts` (preserving `TheaterConsciousnessDrawer` lazy splitting) plus Case 6 regression test in `Web/scripts/check-theater-event-stream-recovery.mjs`.
- **Verified**: Web `npm run build` (`tsc`, all 14 gates incl. `check:docs` [254 links / 58 files], `check:core-boundaries` [12/12 PASS, 0 debt], `check:protocol`, `check:release-gate` [v1.0.0], `check:theater-unit` [incl. Case 6], `vite build` 6.51s, 0 lazy-chunk regressions on `TheaterConsciousnessDrawer` `116.91 kB`), Rust `domain::stage::living_mind` (`9/9`) + `runtime::theater::persona_analyzer` (`20/20`), and Debug-only `cargo build -p elaina-tauri` (`1m 09s`, 0 new warnings) — **PASS**.
- **Real-run result**: Automated Rust unit tests (syntax-slip recovery + strict free-text rejection), Web build + Case 6 error-formatting assertions, and Windows Debug compilation passed; live desktop verification of background failure toasts remains pending user playtest.
- **Startup sync result**: deployed Debug-only atomically (`Startup/elaina-tauri-debug.exe`, 76.40 MB, SHA-256 `6CA585ACB3C5DBDD1F7B5934268540751A26FAB74174802B6E887C055EAF687A`, prior copy archived to `Startup/.backup/elaina-tauri-debug.previous.exe`; Release `Startup/elaina-tauri.exe` untouched).
- **Commit**: `fix(theater): add safe four-mind JSON syntax repair and localize background analyzer errors`

---

### Track 25 Planning Record: Four-Mind Inner-Quote / Duplicate-Comma JSON Repair, Prompt Quote Guard & Column Diagnostics

- **Problem**: LLM outputs still occasionally produced single-line JSON failing with `key must be a string` (from unescaped ASCII `"` embedded inside dialogue strings, duplicate commas `,,`, single-quoted object keys, or outside-string `//` comments), and unrecoverable parse errors omitted a near-column diagnostic snippet.
- **Scope & Affected Surfaces**:
  1. `elaina-rs/crates/core/src/runtime/theater/persona_analyzer.rs`: Strengthen `living_mind_four` JSON output discipline to forbid unescaped ASCII `"` inside string values (preferring corner quotation marks for dialogue quotes) and log parse failures via `tracing::warn!`.
  2. `elaina-rs/crates/core/src/domain/stage/living_mind.rs`: Extend Pass-2 `repair_living_mind_json_syntax` to escape lookahead-verified inner ASCII `"` inside string values, drop duplicate commas `,,`, quote single-quoted object keys, strip outside-string `//` comments, and attach a compact UTF-8-safe `| near:` (+/-40 char) snippet on unrecoverable parse errors (+ unit tests).
- **Path/OS compatibility check**: Pure Rust domain parser and prompt string formatting; zero OS-specific APIs or hard-coded paths.
- **Verification & Startup sync**: `cargo test -p elaina-core --lib domain::stage::living_mind`, `cargo test -p elaina-core --lib runtime::theater::persona_analyzer`, `npm --prefix elaina-rs/Web run check:docs`, `ELAINA_SKIP_WEB_BUILD=1 cargo build -p elaina-tauri` (Debug ONLY), and atomic deploy to `Startup/elaina-tauri-debug.exe` (NEVER `--release`; Release untouched).

### Track 25 Result Record

- **Changed**: Extended Pass-2 `repair_living_mind_json_syntax` to escape lookahead-verified inner ASCII `"` inside string values, drop duplicate commas `,,`, quote single-quoted object keys, strip outside-string `//` comments, and attach UTF-8-safe `| near:` (`+/-40` char) error snippets (`crates/core/src/domain/stage/living_mind.rs`, with new unit test); tightened `living_mind_four` JSON quote discipline and added `tracing::warn!` logging on parse failures (`crates/core/src/runtime/theater/persona_analyzer.rs`).
- **Verified**: Rust `domain::stage::living_mind` (`10/10`) + `runtime::theater::persona_analyzer` (`20/20`), `npm --prefix E:\Elaina\elaina-rs\Web run check:docs` (`254 links in 58 files`), and Debug-only `cargo build -p elaina-tauri` (`39.69s`, 0 warnings in `elaina-core` lib) — **PASS**.
- **Real-run result**: Deterministic Rust unit tests covering inner quotes, duplicate commas, single-quoted keys, `//` comments, and `| near:` error snippets plus Windows Debug compilation passed; live multi-turn LLM output recovery remains pending user desktop playtest.
- **Startup sync result**: deployed Debug-only atomically (`Startup/elaina-tauri-debug.exe`, 76.41 MB, SHA-256 `3BBDC71B378202AA476DFB3E22B0BCB7127CD713326E0174083A5AB72580A28E`, stopped locked PID 16304, prior copy archived to `Startup/.backup/elaina-tauri-debug.previous.exe`; Release `Startup/elaina-tauri.exe` untouched).
- **Commit**: `fix(theater): repair inner-quote/duplicate-comma four-mind JSON and add near-column diagnostics`
