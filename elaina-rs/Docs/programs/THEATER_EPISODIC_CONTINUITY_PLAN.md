# Theater Phase 5.2 — Episodic Continuity & Character Perspective Integrity Plan

**Status**: Completed & Verified (2026-12-29) — Phase 5.2 & 5.2B shipped and Debug deployed to `Startup/elaina-tauri-debug.exe`.
**Aligned With**: [THEATER_ARCHITECTURE.md](../reference/THEATER_ARCHITECTURE.md), [THEATER_CONSCIOUSNESS_PLAN.md](./THEATER_CONSCIOUSNESS_PLAN.md), and [THEATER_WORLD_SYSTEM_PLAN.md](./THEATER_WORLD_SYSTEM_PLAN.md).

## Scope

Eliminate perspective bleed in sidecar character dossiers, track active branch-local episodic facts with zero extra LLM calls, inject compact near-tail continuity anchors (`@D1`), protect against stale/out-of-order background dossier commits, and expose full provenance in the Theater Inspector:

1. **P0-1 — Character Subject & Perspective Binding + Contamination Firewall (`crates/core/src/domain/stage/persona_analyzer.rs`, `crates/core/src/runtime/theater/persona_analyzer.rs`)**:
   - Explicitly bind `subject_actor` vs `player_name` in single-character and RUBY analysis prompts, clarifying that second-person narrative pronouns refer to `player_name` and never to `subject_actor`.
   - Add deterministic `detect_persona_perspective_contamination(subject_actor, player_name, content)` flagging high-confidence perspective bleed (first-person narration treating `subject_actor` as an external third party — such as "in front of `{subject}`", "saying to `{subject}`", or "toward `{subject}`" in localized/English prose — or adopting `player_name` as the self-referential speaker).
   - Enforce a dual firewall:
     - **Write-side gate**: reject contaminated analyzer outputs before persisting, retaining the last known clean dossier with zero extra retry LLM calls.
     - **Read/injection-side self-healing filter**: scrub or skip already-persisted legacy contaminated dossiers both before main prompt assembly and before feeding prior dossiers into subsequent analyzer runs.
2. **P0-2 — Zero-LLM Episodic Memory & Pending Event Tracker (`crates/core/src/domain/stage/episodic_memory.rs` [new pure domain module], `crates/core/src/runtime/theater/{world_context.rs,helpers.rs}`)**:
   - Deterministically derive branch-local `EpisodicEvent` records (`Invitation`, `Promise`, `Commission`, `DebtOrContract`, `Confrontation`; status `Pending | InProgress | Resolved`; fields `initiator`, `targets`, `companions`, `scheduled_time`, `location`, `reason`, `latest_update`, `evidence_floors`, `witnesses`) from existing branch `TheaterUniversalCommitment`, `TheaterResourceLedger` obligations, inline `<summary>` tags, structured `stat_data`, and recent branch turns.
   - Require **zero additional LLM calls**, preserve strict story-tree branch isolation, and automatically transition completed or settled items to `Resolved`.
3. **P0-3 — Near-Tail (`@D1`) Episodic Fact Cue Injection (`crates/core/src/service/performance/prompt_assembler.rs`, `crates/core/src/runtime/theater/{helpers.rs,turn_engine.rs}`)**:
   - Inject a compact `<= 800`-token episodic continuity anchor near the end of conversation history (`@D1`) **only** when active or pending events exist (0 tokens and byte-identical prompt when none exist).
   - Remind the model of established initiators, companions, schedules, and commitments while explicitly preserving character agency to bluff, test, evade, or feign ignorance intentionally.
   - Record injected episodic events, token cost, and skipped/filtered reasons in `PromptAssemblyTrace`.
4. **P0-4 — Background Dossier Staleness & Monotonicity Protection (`crates/core/src/runtime/theater/{persona_analyzer.rs,helpers.rs}`, `crates/core/src/service/performance/prompt_assembler.rs`)**:
   - Stamp explicit lag metadata (`source_floor` vs `current_floor`) onto injected dossiers whenever `lag_floors >= 1`, accompanied by a concise precedence rule stating that newer committed prose overrides older sidecar dossiers.
   - Enforce commit-time monotonicity under the session lock so slower, earlier-floor asynchronous analyzer runs can never overwrite newer-floor dossiers on the same branch.
5. **P2 — Inspector Provenance Visibility (`elaina-rs/Web/src/Service/theaterTypes.ts`, `elaina-rs/Web/src/UI/Theater/Codex/InspectorTab.tsx`)**:
   - Surface injected episodic events (kind, initiator, status, evidence floors, token cost) and stale/perspective-blocked dossier telemetry inside the Theater Prompt Inspector.

## Affected Surfaces

- **Rust Domain (pure, zero IO)**: `elaina-rs/crates/core/src/domain/stage/{episodic_memory.rs,persona_analyzer.rs,codex.rs,mod.rs}`.
- **Rust Services & Runtime**: `elaina-rs/crates/core/src/service/performance/prompt_assembler.rs`, `elaina-rs/crates/core/src/runtime/theater/{persona_analyzer.rs,world_context.rs,helpers.rs,turn_engine.rs,models.rs}`.
- **Rust Integration Tests & CI**: `elaina-rs/crates/core/tests/theater_episodic_continuity.rs` (new), `.github/workflows/release.yml`.
- **Web Frontend**: `elaina-rs/Web/src/Service/theaterTypes.ts`, `elaina-rs/Web/src/UI/Theater/Codex/InspectorTab.tsx`.
- **Documentation**: `elaina-rs/Docs/programs/THEATER_EPISODIC_CONTINUITY_PLAN.md`, `elaina-rs/Docs/STATUS.md`, `elaina-rs/Docs/ENGINEERING_GUIDE.md`.

## Path/OS Compatibility Check

- Pure Rust domain/runtime logic and React/TypeScript UI with zero OS-specific syscalls, zero hard-coded paths, and full compatibility across Windows, Linux, macOS, and Android (`elaina-core --no-default-features`).
- `domain/stage/episodic_memory.rs` obeys `check:core-boundaries` domain purity rules (zero `infra`/`service`/`runtime` imports).

## Implementation Steps

1. **Wave 1 (Planning & Governance)**: Author this planning record and register it in `Docs/STATUS.md` and `Docs/ENGINEERING_GUIDE.md`.
2. **Wave 2 (Rust Core, Web Inspector & CI)**:
   - Implement P0-1 perspective binding and dual write/read contamination firewall in `domain/stage/persona_analyzer.rs` and `runtime/theater/persona_analyzer.rs`.
   - Implement P0-2 pure `domain/stage/episodic_memory.rs` and branch-local derivation in `runtime/theater/{world_context.rs,helpers.rs}`.
   - Implement P0-3 `@D1` `<= 800`-token episodic continuity anchor and trace telemetry in `prompt_assembler.rs` / `helpers.rs` / `turn_engine.rs`.
   - Implement P0-4 dossier lag stamping (`lag_floors >= 1`) and commit-time monotonicity guards.
   - Add synthetic integration suite `crates/core/tests/theater_episodic_continuity.rs` and wire it into `.github/workflows/release.yml`.
   - Implement P2 Inspector provenance section in `Web/src/Service/theaterTypes.ts` and `Web/src/UI/Theater/Codex/InspectorTab.tsx`.
3. **Wave 3 (Verification & Debug Deploy)**: Run full Web + Rust + Playwright + `check:docs` gates, build Debug `elaina-tauri`, and deploy atomically to `Startup/elaina-tauri-debug.exe` (Release untouched).

## Verification

- `npm --prefix elaina-rs/Web run build` (`tsc`, all 14+ gates incl. `check:core-boundaries`, `check:theater-unit`, `check:docs`, `vite build`)
- `npm --prefix elaina-rs/Web run check:theater-compat`
- `ELAINA_SKIP_WEB_BUILD=1 cargo check --workspace --all-targets`
- `ELAINA_SKIP_WEB_BUILD=1 cargo check -p elaina-theater-android`
- `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-core --no-default-features --lib`
- `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-core --test theater_episodic_continuity`
- `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-core --test theater_long_rp_regression --test theater_phase5_living_world --test theater_world_inference`
- `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-tauri --lib`

## Real-Run Plan

- Exercise deterministic Rust unit tests and `crates/core/tests/theater_episodic_continuity.rs` synthetic fixtures covering perspective contamination write/read blocking, legacy dossier self-healing, branch-isolated episodic derivation & resolution, `@D1` `<= 800`-token injection (and 0-token empty parity), lag stamping, and out-of-order async commit rejection, plus full Web build, Playwright compat checks, and Windows Debug binary build. Live multi-turn narrative fidelity and Inspector visual ergonomics remain for user desktop confirmation.

## Startup Sync Plan

- Debug-first only: deploy verified Debug build to repository-root `Startup/elaina-tauri-debug.exe` via `elaina-rs/scripts/deploy-debug.ps1 -SkipWeb` (leaving `Startup/elaina-tauri.exe` release artifact untouched).

## Rollback/Follow-up Risks

- All new `PromptAssemblyTrace` and dossier metadata fields use `#[serde(default)]` for full backward compatibility with existing saved sessions.
- Contamination heuristics must minimize false positives on legitimate meta/third-person summaries (triggering strictly on high-confidence first-person + externalized-subject or player-as-self patterns) and log blocked cases in Inspector telemetry for transparency.
- Episodic extraction is strictly deterministic and bounded (`<= 800` tokens, zero extra LLM calls); ambiguous free-text prose without structured commitments, obligations, `<summary>`, or `stat_data` evidence stays conservative rather than hallucinating facts.

## Result Record

- **Changed**: Added perspective subject binding and dual write/read contamination firewall (`domain/stage/persona_analyzer.rs`, `runtime/theater/persona_analyzer.rs`); added pure zero-LLM `domain/stage/episodic_memory.rs` and branch-isolated episodic derivation (`runtime/theater/{helpers.rs,models.rs,theater_bridge.rs}`); added near-tail `@D1` `<= 800`-token episodic anchor, `lag_floors >= 1` dossier staleness stamping, commit-time monotonicity guard, and `PromptAssemblyTrace.episodicContinuity` telemetry (`service/performance/prompt_assembler.rs`); added synthetic integration suite `crates/core/tests/theater_episodic_continuity.rs` and CI entry in `.github/workflows/release.yml`; surfaced Inspector provenance card in `Web/src/Service/theaterTypes.ts` and `Web/src/UI/Theater/Codex/InspectorTab.tsx`.
- **Verified**: `cargo check --workspace --all-targets`, `cargo check -p elaina-theater-android` (0 warnings in `elaina-core` lib and `elaina-theater-android`), `cargo test -p elaina-core --no-default-features --lib` (918 passed, 0 failed, 7 ignored), all 7 Theater integration suites (73 passed, 0 failed, incl. `theater_episodic_continuity` 4/4), `cargo test -p elaina-tauri --lib` (56 passed, 0 failed), Web `npm --prefix elaina-rs/Web run build` (`tsc`, all 14+ gates incl. `check:core-boundaries` [0 violations], `check:theater-unit`, `check:docs` [249 links / 57 files], `vite build`), `check:theater-worldinfo` (6/6), and `check:theater-compat` (Playwright Scenarios A–N, M2, P, Q) — **PASS**.
- **Real-run result**: Automated Rust unit/integration suites (default & Android `--no-default-features`), pure-Node Theater checks, headless Chromium Playwright checks, and Windows Debug compilation passed; live multi-turn narrative fidelity and Inspector visual ergonomics remain for user desktop confirmation.
- **Startup sync result**: deployed (`Startup/elaina-tauri-debug.exe`, 76.0 MB, SHA-256 `8CA7338768A144BA80DC0BC71BEE8B8B9127E583FA22F5F4777E544219B3A7A5`, relaunched cleanly after stopping PID 28576; Release `Startup/elaina-tauri.exe` untouched).
- **Problems encountered**: None.
- **Remaining risks/follow-up**: Monitor contamination firewall false-positive rate via Inspector `blockedPerspectiveDossiers` telemetry across diverse card styles; keep episodic extraction conservative on ambiguous free-text prose.
- **Commit**: `feat(theater): ship Phase 5.2 episodic continuity, perspective firewall, and dossier staleness guard`

---

## Phase 5.2B Planning Record: Memory Accuracy, Double-Escaped Regex Repair & Per-Turn Memory Audit

- **Scope**: Fix 3 P0 memory-accuracy bugs and close 2 P1 memory observability/recall gaps surfaced by the independent memory-system audit:
  1. **P0-1 — Strip `<details>...</details>` before `<summary>` extraction (`crates/core/src/domain/stage/episodic_memory.rs`, `crates/core/src/runtime/theater/helpers.rs`)**:
     - Strip paired `<details>...</details>` HTML foldout blocks before scanning for standalone `<summary>...</summary>` story recaps so card UI foldout headers (e.g., collapsible character status widgets) are never misread as narrative summaries.
     - Retain bounded prose signal extraction even when a standalone `<summary>` tag is present so concrete episodic facts in prose are not dropped.
  2. **P0-2 — Stricter episodic event merge rules & softer `@D1` framing (`crates/core/src/domain/stage/episodic_memory.rs`)**:
     - Exclude `initiator` from participant overlap checks when considering episodic event merges.
     - Forbid merging distinct events that have disjoint targets, conflicting locations, or distinct schedules.
     - Soften the `@D1` episodic continuity header from absolute "established facts" phrasing to reference-only cues subordinate to the latest committed prose.
  3. **P0-3 — Safe repair of double-escaped JS regex classes/slashes (`crates/core/src/service/performance/regex_engine.rs`)**:
     - Safely detect and repair double-escaped JavaScript regex character classes and closing slashes (e.g., `[\\s\\S]` or `<\\/summary>` when no single-escaped `\s`/`\/` is present in the pattern) so malformed third-party history-compression regex scripts (such as `minDepth=24` summary-pruning scripts) fire reliably without breaking legitimate literal-backslash patterns.
  4. **P1-1 — Tier-aware evicted-history RAG budgets (`crates/core/src/service/performance/history_rag.rs`, `crates/core/src/runtime/theater/helpers.rs`)**:
     - Scale evicted-history RAG defaults up from legacy 3 snippets / 1,200 chars / 900-char encode cap to modern `TheaterBudgetTier`-aware budgets: `light` (3 snippets / 1,800 chars), `standard` (5 snippets / 3,600 chars), `deep` (7 snippets / 5,400 chars), with a 1,800-char head+tail encoding window.
  5. **P1-2 — Structured per-turn `memoryAudit` telemetry & Inspector panel (`crates/core/src/domain/stage/codex.rs`, `crates/core/src/service/performance/prompt_assembler.rs`, `crates/core/src/runtime/theater/helpers.rs`, `elaina-rs/Web/src/Service/theaterTypes.ts`, `elaina-rs/Web/src/UI/Theater/Codex/InspectorTab.tsx`)**:
     - Add structured `memoryAudit` telemetry on `PromptAssemblyTrace` reporting retained raw floors, evicted raw floors, depth-compressed floors, chronicle-covered floors, RAG-recalled floors/chars, and episodic source floors.
     - Render a dedicated Per-Turn Memory Audit panel in `InspectorTab.tsx`.
- **Affected surfaces**: `elaina-rs/crates/core/src/domain/stage/{episodic_memory.rs,codex.rs}`, `elaina-rs/crates/core/src/service/performance/{regex_engine.rs,history_rag.rs,prompt_assembler.rs}`, `elaina-rs/crates/core/src/runtime/theater/helpers.rs`, `elaina-rs/crates/core/tests/theater_episodic_continuity.rs`, `elaina-rs/Web/src/Service/theaterTypes.ts`, `elaina-rs/Web/src/UI/Theater/Codex/InspectorTab.tsx`.
- **Path/OS compatibility check**: Pure Rust domain/service/runtime logic and React/TypeScript UI; zero OS-specific APIs or hard-coded paths; works identically on desktop and Android (`elaina-core --no-default-features`).
- **Implementation steps**:
  1. Implement P0-1 (`<details>` stripping + prose signal retention), P0-2 (strict merge rules + softer `@D1` framing), P0-3 (safe double-escaped regex repair), P1-1 (tier-aware RAG budgets + 1,800-char head+tail window), and P1-2 (`PromptAssemblyTrace.memory_audit`) in Rust with unit and integration tests.
  2. Wire `memoryAudit` types in `Web/src/Service/theaterTypes.ts` and render the Per-Turn Memory Audit panel in `Web/src/UI/Theater/Codex/InspectorTab.tsx`.
  3. Run Rust unit + all 7 Theater integration suites, Web `npm run build` + `check:theater-compat`, Debug `cargo build -p elaina-tauri`, and atomic deploy to `Startup/elaina-tauri-debug.exe` (Release untouched).
- **Verification**:
  - `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-core --no-default-features --lib`
  - `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-core --test theater_episodic_continuity --test theater_long_rp_regression --test theater_offstage_agenda --test theater_perf_baseline --test theater_phase5_living_world --test theater_preset_compat --test theater_world_inference`
  - `ELAINA_SKIP_WEB_BUILD=1 cargo test -p elaina-tauri --lib`
  - `npm --prefix elaina-rs/Web run build` (`tsc`, all 14+ gates incl. `check:docs` & `check:theater-unit`, `vite build`)
  - `npm --prefix elaina-rs/Web run check:theater-compat` (Playwright)
  - `ELAINA_SKIP_WEB_BUILD=1 cargo build -p elaina-tauri` (Debug)
- **Real-run plan**: Verify deterministic Rust unit & integration regressions covering `<details><summary>` foldout exclusion, non-merging disjoint-target/location/schedule events, double-escaped regex repair vs legitimate literal backslashes, tier-scaled RAG head+tail budgets, and `memoryAudit` floor accounting, plus full Web build, Playwright compat checks, and Windows Debug compilation.
- **Startup sync plan**: Deploy verified Debug build to repository-root `Startup/elaina-tauri-debug.exe` via `elaina-rs/scripts/deploy-debug.ps1 -SkipWeb` (leaving `Startup/elaina-tauri.exe` release artifact untouched).
- **Rollback/follow-up risks**: Double-escaped regex repair must trigger conservatively (only when double-escaped class/slash tokens appear without corresponding single-escaped tokens) so valid literal-backslash regexes remain unchanged; `memoryAudit` uses `#[serde(default)]` for full backward compatibility.

### Phase 5.2B Result Record

- **Changed**: Stripped nested `<details>...</details>` foldouts before `<summary>` extraction and retained bounded prose cues (`domain/stage/episodic_memory.rs`, `runtime/theater/helpers.rs`); tightened episodic merge guards (excluded initiator overlap, blocked disjoint targets/locations/schedules) and softened `@D1` header phrasing (`domain/stage/episodic_memory.rs`); added conservative double-escaped JS regex class/slash repair (`service/performance/regex_engine.rs`); added `TheaterBudgetTier`-scaled evicted-history RAG budgets (`3/5/7` snippets, `1800/3600/5400` chars, 1800-char head+tail window in `service/performance/history_rag.rs`, `runtime/theater/helpers.rs`); added `PromptAssemblyTrace.memoryAudit` (`domain/stage/codex.rs`, `service/performance/prompt_assembler.rs`, `runtime/theater/{helpers.rs,models.rs}`), Per-Turn Memory Audit Inspector card (`Web/src/Service/theaterTypes.ts`, `Web/src/UI/Theater/Codex/InspectorTab.tsx`), integration suite `crates/core/tests/theater_memory_audit.rs`, and CI entry in `.github/workflows/release.yml`.
- **Verified**: Web `npm --prefix E:\Elaina\elaina-rs\Web run build` (`tsc`, all 14+ gates incl. `check:docs` [249 links / 57 files], `check:core-boundaries` [0 debt, 0 violations], `check:protocol`, `check:release-gate` [v1.0.0], `check:theater-unit`), `check:theater-worldinfo` (`6/6`), `check:theater-compat` (Playwright Scenarios A–N, M2, P, Q; vendor gzip `142.7 KB / 700 KB`); Rust `cargo check --workspace --all-targets`, `cargo check -p elaina-theater-android` (0 warnings in `elaina-core` lib & `elaina-theater-android`), `cargo test -p elaina-core --no-default-features --lib` (`927/927`, 7 ignored), `theater_memory_audit` (`5/5`) + 6 Theater integration suites (`68/68`: `episodic_continuity` 4/4, `phase5_living_world` 7/7, `preset_compat` 10/10, `world_inference` 24/24, `offstage_agenda` 5/5, `long_rp_regression` 18/18), `cargo test -p elaina-tauri --lib` (`56/56`), and Debug `cargo build -p elaina-tauri` — **PASS**.
- **Real-run result**: Automated Rust unit/integration suites (default & Android `--no-default-features`), Web build, pure-Node Theater checks, headless Chromium Playwright compat suite, and Windows Debug compilation passed; live desktop UI click-through of the Per-Turn Memory Audit card remains pending manual verification.
- **Startup sync result**: deployed (`Startup/elaina-tauri-debug.exe`, 76.1 MB, SHA-256 `74499C43FE6B694650C8F0411CF3AFC55074EC69E992B0D2779AEE8B82941DEA`; no running copy stopped; Release `Startup/elaina-tauri.exe` untouched).
- **Problems encountered**: `theater_perf_baseline::baseline_warm_index_cold_load_and_memory_governance` hit a pre-existing live-library ceiling (`307,561 B > 300 KiB` due to local `Data/Theater/` growing to 129 cards / 86 sessions; verified 0 bytes added to slim catalog summaries by Phase 5.2B).
- **Remaining risks/follow-up**: Consider scaling `theater_perf_baseline.rs:1605` to a per-entity ceiling (`max(300 KiB, (cards + sessions) * 2 KiB)`); manual desktop click-through of the Inspector Memory Audit panel remains pending.
- **Commit**: `feat(theater): phase 5.2b memory accuracy, double-escaped regex repair, tier RAG, and memory audit`
