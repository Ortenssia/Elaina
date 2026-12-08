# Code Ablation

Status: eighth pass completed (2026-10-10); batches 1-12 are verified.

## Scope And Contract

The user requested a project-wide reduction of defensive code and code volume,
and confirmed that existing functionality and critical boundaries must remain.
Inspect first-party Rust, Web, native adapters and supporting scripts. Vendor
engines, installed dependencies, generated schemas, assets and historical
documents are not code-reduction targets.

Delete unreachable code, unused internal surfaces, duplicate decisions and
forwarding layers when their callers and invariants establish equivalence.
Keep boundary validation, authorization, atomic persistence, cancellation,
concurrency ownership and deliberate platform fallbacks. Do not remove tests,
compress formatting or replace readable code with macros to improve metrics.
Public protocol fields, persistence schemas and user workflows remain unchanged.

## Baseline

Baseline commit: `8b341b3` (clean main checkout).
Tracked source physical lines, including comments, blanks and inline tests:

| Area | Files | Lines |
|---|---:|---:|
| Core source | 437 | 145123 |
| Web source | 238 | 38166 |
| Tauri source | 24 | 6890 |
| Web acceptance scripts | 56 | 10977 |

Record production and test changes separately in each result. A file merely
moved or reformatted does not count as an ablation. Existing 0.8 acceptance is
the behavioral baseline; its skipped real-bootstrap/live-provider tests remain
explicit limits rather than silently counted coverage.

## Execution

Affected surfaces: this record and STATUS first; exact source candidates are
recorded before edits after structural inspection and call-site review.
Path/OS compatibility: retain runtime-selected paths and OS compatibility
helpers; use disposable roots, local endpoints and isolated database fixtures.

1. Inventory all first-party areas in parallel using CodeGraph, existing dead
   code analysis and targeted source inspection. Record accepted and rejected
   candidates with the invariant that makes a deletion safe.
2. Implement small coherent batches. For each batch, identify file ownership,
   failure-behavior equivalence, focused tests and rollback before editing.
3. Build and verify the changed layer, run relevant existing executable tests,
   update this record, deploy debug and commit the completed batch before the
   next one. Retain behavioral test assertions.
4. Review the aggregate diff and actual line reduction, run applicable broad
   gates, synchronize status and report any remaining candidates honestly.

Verification: focused Rust/Web/script tests; workspace check, Web build gates,
core-boundary gate and final isolated core regression as appropriate. No paid
provider calls, user repository mutations or foreground desktop automation.
Real-run plan: existing rendered behavior suites and exact deployed Startup
reliability/lifecycle smoke for affected paths.
Startup sync plan: `scripts/deploy-debug.ps1 -NoRestart` after functional batches.
Rollback/follow-up risks: each batch is independently revertible. Static
unused reports are candidates, not proof for dynamic/plugin/test entry points.
Critical failures must remain visible and cannot become successful defaults.

## Completed Passes 1-4

Passes 1-4 comprise eight verified batches through `3d5e781`. Source is
1684 lines smaller than `8b341b3`, excluding documentation/generated data.
Their plans, evidence summaries and retained-boundary findings are preserved
in [Code Ablation History](../archive/CODE_ABLATION_PLAN_HISTORY.md).

## Fifth Pass: Remaining Local Assembly

Baseline: `3d5e781`, clean `main` synchronized with `origin/main`.
Scope: inspect remaining first-party Rust, Web and tool assembly for equivalent
reductions; retain features, public contracts and critical boundaries.
Affected surfaces: this record and STATUS during inventory; record exact source
files and verification before implementation. Move completed passes 1-4 verbatim
to `archive/CODE_ABLATION_PLAN_HISTORY.md` to keep the active record under 800
lines; retain this entry point, a cumulative summary and an archive index link.
Implementation: structural graph/caller review followed by focused equivalence
checks; accept coherent local consolidations with executable evidence.
Path/OS compatibility: retain runtime roots, platform adapters and isolation.
Verification: build affected layers, run relevant executable regressions and
boundary/docs/release gates; independently review semantic differences/counts.
Real-run/Startup: after application changes deploy Windows debug with
`-NoRestart`, compare the deployed artifact and run background Startup smokes.
Rollback/follow-up: finish each accepted batch, record limitations and commit/
push before expanding. No unsupported deletion or formatting-only reduction.

### Batch 9: Direct Reply And Display Assembly

Status: completed (2026-10-09).
Scope: share the identical finalization of fast, wardrobe and volume replies
inside `crates/core/src/service/dialogue/service.rs`. Consolidate repeated text
rendering and remove unconsumed types/state in
`Web/src/Service/useCompanionDialogueStream.ts`; extend its existing executable
`Web/scripts/check-companion-paragraphs.mjs` fixture to verify captured display
settings remain fixed during a turn and new settings apply on the next turn.
Equivalence: keep route admission, capability/profile checks, tool execution,
cancellation, result wording and configuration unchanged. Retain the four
initial dialogue events, awaited raw-exchange persistence and early error,
reply construction, pipeline processing, voice validation and semantic event
order. Preserve per-route tool flags and turn origin. The Web helper must read
current refs at invocation; retain all stream/segment/reveal/owner behavior.
Implementation: one private reply-finalization method with explicit arguments;
one local display-text helper, and only reference-proven unused Web items.
Keep every existing test and assertion; do not add a generic runtime framework.
Path/OS compatibility: no path, platform, transport or public-contract changes.
Verification: compare original Rust blocks and unchanged routing statements;
exercise actual finalization against an isolated repository and assert event
order, payloads and persisted text. Run Web streaming/paragraph regressions,
full Web build, isolated Core regression and workspace all-target check;
boundary gate/self-test, documentation/release gates and independent diff/count
review must pass. Keep fixtures isolated from live providers and configuration.
Real-run/Startup: rebuild/deploy debug with `scripts/deploy-debug.ps1 -NoRestart`,
verify the Startup artifact hash and run Quick Ask/shortcut/reliability smokes.
Rollback/follow-up: revert an extraction if behavior equivalence fails. Record
coverage limits and separate production/test line totals, then commit and push.

### Batch 9 Result

- Changed: unified three direct-reply endings and four display-text renderings;
  removed a duplicate interface and unconsumed reveal state. Archived the first
  four passes verbatim; the active plan retains their cumulative summary/link.
- Size: 86 fewer production lines and 180 additional test/acceptance lines;
  total source grows by 94 lines. Existing tests and assertions are retained.
- Verified: `cargo test -p elaina-core --lib --offline --no-run` rebuilt the
  test executable; both new direct-reply regressions passed. Isolated full Core
  regression passed 758 tests, with 29 existing ignored cases and the same two
  real-bootstrap exclusions. The complete inventory grows from 787 to 789.
- `cargo check --workspace --all-targets --offline`, `npm --prefix Web run build`,
  paragraph/emotion/speech-ownership fixtures, boundary self-test, docs/release
  gates and independent semantic/count/hash review passed.
- Real-run: isolated PostgreSQL tests verify raw exchange persistence and event
  order, plus rollback/no semantic events/no queued work after a forced failure.
  `scripts/deploy-debug.ps1 -NoRestart` rebuilt and deployed Windows debug;
  exact Startup Quick Ask/shortcut/reliability smokes exited 0 with `ok: true`.
  Startup sync result: deployed; built/deployed hashes match.
- Problems: no behavioral test failures; existing Rust and bundle-size warnings
  remain. Restored unrelated pre-existing formatting after file-local rustfmt.
- Remaining risks: native APIs/transport are mocked in Web fixtures; physical
  desktop behavior, audible output and live-provider quality remain unverified.
- Evidence: `target/code-ablation/batch9-*` contains builds, test results,
  inventories, semantic comparisons, independent counts and artifact smoke logs.
- Commit: `refactor: share direct reply and display assembly`.

### Fifth-Pass Accounting

Compared with `3d5e781`, source adds 302 lines and removes 208, excluding
documentation and generated data. The private production helpers reduce repeated
assembly; the additional executable coverage makes this pass a net source increase.

| Category | Net line change |
|---|---:|
| Production code | -86 |
| Tests and acceptance infrastructure | +180 |
| Total | +94 |

Across all five passes, source is **1590 lines smaller** than `8b341b3`.
Tool inventory found only small remaining exact duplicates; resampling, ASR,
TTS smoke and restore helpers retain different failure/numeric/lifecycle policies,
so those candidates remain separate. The result is not an exhaustion claim.

## Sixth Pass: Local Duplication And Unconsumed State

Baseline: `a5df407`, clean `main` synchronized with `origin/main`.
Scope: inspect remaining first-party application assembly and unused internal
state; select a coherent reduction only after caller and equivalence review.
Affected surfaces: this record and STATUS during inventory; exact code files
and executable verification are recorded before implementation.
Implementation: structural graph exploration and focused literal-clone checks;
preserve existing features, public contracts and critical failure boundaries.
Path/OS compatibility: retain runtime roots and explicit platform adapters.
Verification: build the affected layer and run its existing executable suites,
boundary/docs/release gates and source/test preservation and count checks.
Real-run/Startup: deploy debug with `-NoRestart` after application changes,
compare artifact hashes and execute background Startup lifecycle smokes.
Rollback/follow-up: retain candidates with meaningful policy differences;
finish, record, commit and push the accepted batch before expanding again.

### Batch 10: Persona And Environment Assembly

Status: completed (2026-10-10).
Scope: remove equivalent assembly in `crates/core/src/infra/loader/persona.rs`
and `crates/core/src/runtime/settings/life.rs`; keep helpers private to each owner.
Implementation: share descriptor/outfit prompt selection with an explicit
character directory, and share the environment snapshot used by read, permission
write and forced tick responses. Preserve matching order, prompt bytes, lore-file
precedence, descriptor/YAML fallback, and catalog versus legacy directory names.
Retain write-lock ownership, persistence errors and rollback, default read behavior,
the separate environment and tick-count reads, diary work and all response fields.
Path/OS compatibility: retain runtime-root joins and original path normalization;
no transport, schema, capability or platform contract changes.
Verification: compare original assembly and unchanged surrounding statements;
run hermetic behavioral cases where needed, rebuild Core tests, run the complete
isolated Core regression and workspace all-target check. Run boundary self-test,
documentation/release gates and verify existing test inventories remain intact.
Real-run/Startup: rebuild and deploy debug with `-NoRestart`, verify the deployed
artifact hash and run existing background Quick Ask/shortcut/reliability smokes.
Rollback/follow-up: revert if equivalence fails; retain policy-specific default
profiles and other non-equivalent clones. Record actual source reduction and
coverage limits, update STATUS, then commit and push the completed batch.

### Batch 10 Result

- Changed: shared descriptor/outfit prompt assembly and the six-field environment
  response; retained catalog/legacy paths, fallback order, write rollback and ticks.
- Size: 43 fewer production lines; tracked tests and acceptance files unchanged.
- Verified: rebuilt Core test executable; isolated regression passed 758 tests,
  with 29 existing ignored cases and the same two real-bootstrap exclusions.
  The 789-test inventory is unchanged. Eleven hermetic public-loader cases compare
  old/new prompt bytes and expected matching, file precedence and fallback behavior.
- `cargo check --workspace --all-targets --offline`, boundary gate/self-test and
  docs/release gates passed. Token comparisons preserve literals and confirm the
  extracted assembly and surrounding statements; independent Git/physical counts agree.
- Real-run: debug application rebuilt; exact deployed Startup Quick Ask, shortcut
  and reliability smokes exited 0 with `ok: true`. Startup sync result: deployed;
  built/deployed hashes match. Background fixtures use isolated PostgreSQL schemas.
- Problems: sandbox loopback restrictions and a missing smoke database setting
  required corrected reruns; a probe fixture needed required voice fields.
  Completed runs pass; existing compiler warnings remain.
- Remaining risks: physical desktop interaction, audible output and live-provider
  quality remain unverified; this pass does not claim all remaining code is minimal.
- Evidence: `target/code-ablation/batch10-*` holds builds, regression/probe logs,
  unchanged test inventories, equivalence/count checks and deployed-artifact smokes.
- Commit: `refactor: share persona and environment assembly`.

### Sixth-Pass Accounting

Compared with `a5df407`, source adds 56 lines and removes 99, excluding
documentation and ignored verification evidence.

| Category | Net line change |
|---|---:|
| Production code | -43 |
| Tests and acceptance infrastructure | 0 |
| Total | -43 |

Across all six passes, source is **1633 lines smaller** than `8b341b3`.
Remaining profile defaults, persistence operations and tool fallbacks have
different policies; their apparent duplication is retained.

## Seventh Pass: Repeated Capability Adapters

Baseline: `4a1347e`, clean `main` synchronized with `origin/main`.
Scope: target a complete repeated adapter layer rather than small local helpers.
Selected reference: `CORE_INTERNAL_BOUNDARY_STANDARD.md`, service ownership,
typed runtime ports and capability registry boundaries.

### Batch 11: Built-In Agent Capability Assembly

Status: completed (2026-10-10).
Scope: `crates/core/src/service/agent/capabilities.rs`, this record and STATUS.
Implementation: consolidate 16 repeated metadata/descriptor/trait adapters into
one generic capability wrapper with typed tool handlers. Keep existing public
constructor names and arguments through type aliases and specialized constructors;
retain `Default` for the same stateless tools only. Keep every original descriptor,
metadata name (including TODO capitalization), execution body and dependency type.
Retain registration order, runtime admission/audit paths, grant/sensitivity fields,
input defaults, error propagation, EventBus cloning and weak runtime ownership.
Path/OS compatibility: preserve all tool paths and platform behavior; no schema,
wire protocol, platform port or bootstrap registration changes.
Verification: compare all old/new metadata and complete descriptors with actual
constructors; compare execution bodies and retain existing tests. Exercise shared
trait dispatch with isolated safe tool cases and dependency/error paths. Rebuild
Core tests, run isolated regression and workspace all-target check, then boundary
self-test and documentation/release gates. Count real production and test changes
separately; reject a refactor that merely moves duplication or changes contracts.
Real-run/Startup: deploy debug with `-NoRestart`, compare deployed/build hashes and
run background Startup Quick Ask, shortcut and reliability smokes with fixtures.
Rollback/follow-up: revert if contracts or behavior differ. Record actual reduction,
verification problems, remaining coverage limits and Startup status; commit and
push the completed batch before expanding scope.

### Batch 11 Result

- Changed: one generic registry adapter for 16 typed built-in Agent handlers;
  existing constructor names/arguments, stateless defaults and registration remain.
- Size: 236 fewer production lines; existing tests/acceptance files unchanged.
- Verified: actual old/new constructors produce identical complete metadata and
  descriptors for all 16 tools; 12 defaults retain their constructor contracts.
  Sixteen safe trait-dispatch cases and a poisoned-config-lock case passed.
  Event comparisons retain both UI and Object payloads, excluding generated IDs/time.
- Source proof: descriptors, metadata names, dependency types and execution tokens
  preserved; only rustfmt's equivalent error-closure block is normalized.
  Existing test block and the 789-test inventory are unchanged.
- Rebuilt Core tests: isolated regression passed 758, ignored 29 and excluded the
  same two real-bootstrap cases. Workspace all-target offline check passed.
  Core boundary gate/self-test and documentation/release gates passed.
- Real-run: rebuilt debug client; deployed Startup Quick Ask, shortcut and
  reliability smokes exited 0 with `ok: true`. Startup sync status: deployed;
  built/deployed SHA-256 hashes match. PostgreSQL fixtures use isolated schemas.
- Problems: corrected private-helper visibility and dual-event probe fixtures;
  all comparisons passed. Existing compiler warnings remain; adapter adds none.
- Remaining risks: physical desktop interaction, audible volume output and live
  external-provider quality remain unverified; safe cases avoid those side effects.
- Evidence: ignored `target/code-ablation/batch11-*` records builds, regressions,
  contract/dispatch comparisons, count checks and exact deployed-artifact smokes.
- Commit: `refactor: unify built-in agent capability adapters`.

### Seventh-Pass Accounting

Compared with `4a1347e`, source adds 609 lines and removes 845, excluding
documentation and ignored verification evidence.

| Category | Net line change |
|---|---:|
| Production code | -236 |
| Tests and acceptance infrastructure | 0 |
| Total | -236 |

Across all seven passes, source is **1869 lines smaller** than `8b341b3`.
Independent Git and physical counts agree for every changed source file, including
tool scripts. This pass removes a repeated adapter layer rather than tool features.

## Eighth Pass: Complete The Agent Adapter Layer

Baseline: `5b1691d`, clean `main` synchronized with `origin/main`.
Selected reference: `CORE_INTERNAL_BOUNDARY_STANDARD.md`, service locality,
typed runtime ports and capability registration boundaries.

### Batch 12: Remaining Agent Capability Adapters

Status: completed (2026-10-10).
Scope: `service/agent/{capabilities,file_ops,agent_memory,exec}.rs`, this record
and STATUS. Reuse the existing generic adapter for the six sibling capabilities;
keep the handler protocol and construction helper visible only to this owner.
Implementation: preserve public constructor names and arguments, the same five
stateless defaults, every descriptor and metadata name, and typed memory-store
ownership. Retain execution bodies, filesystem helpers, principal/namespace
validation, output caps, timeouts, cleanup and all existing tests. Keep process
execution unregistered pending its existing containment acceptance requirement;
preserve bootstrap order, dangerous grants and runtime audit/admission paths.
Path/OS compatibility: keep canonical-root and symlink checks, `.git` rejection,
platform shell/Python selection and explicit project-root joins unchanged.
Verification: compare actual old/new constructor metadata and full descriptors,
execution/helper tokens and existing test blocks. Exercise trait dispatch through
isolated file and memory cases plus safe execution validation; rebuild Core tests,
run the complete isolated regression and workspace all-target offline check.
Run boundary gate/self-test and docs/release gates; independently count production
and test changes. Reject reductions that change policy or merely relocate clones.
Real-run/Startup: rebuild and deploy debug with `-NoRestart`, compare deployed and
built hashes, then run background Quick Ask, shortcut and reliability smokes.
Rollback/follow-up: revert failed equivalence; record results, problems, remaining
risks, Startup sync status and commit name, then commit and push this batch.

### Batch 12 Result

- Changed: six more tools reuse the adapter (22 total); original APIs and ownership remain.
- Size: source -118 lines (production -124; test-only import support +6).
  Existing test blocks are byte-identical; no test or acceptance case was removed.
- Contracts: six actual old/new metadata and complete descriptor snapshots match;
  five stateless defaults match. Typed memory-store ownership is unchanged.
- Dispatch: 42 isolated file, memory and command/code cases match, including file
  side effects and principal/namespace isolation. Generated memory timestamps are
  excluded from comparisons; their presence/type remains checked.
- Source proof preserves execution, descriptor and helper/comment tokens; only
  the shared handler protocol and construction helper gain owner-local visibility.
- Rebuilt Core tests: 758 passed, 29 ignored and the same two existing exclusions;
  the 789-test inventory and compiler warning inventory remain unchanged.
- Workspace all-target offline check, boundary gate/self-test and docs/release
  gates passed. Independent Git and physical source counts agree.
- Real-run: debug rebuilt; exact Startup Quick Ask, shortcut and reliability
  smokes exited 0 with `ok: true`. Startup sync status: deployed; hashes match.
- Problems: corrected gate working directory and Windows probe stdout newline
  expectation. Completed checks pass; existing compiler warnings remain.
- Remaining risks: process-tree containment acceptance remains outstanding and
  execution tools stay unregistered. Physical desktop/live-provider quality is unverified.
- Evidence: ignored `target/code-ablation/batch12-*` holds verification artifacts.
- Commit: `refactor: complete agent capability adapter consolidation`.

### Eighth-Pass Accounting

Compared with `5b1691d`, source adds 335 lines and removes 453, excluding
documentation and ignored verification evidence.

| Category | Net line change |
|---|---:|
| Production code | -124 |
| Test-only import support | +6 |
| Total | -118 |

Across all eight passes, source is **1987 lines smaller** than `8b341b3`.
The two adapter passes together remove 354 lines while preserving all 22 tools;
existing tests remain intact and policy-specific storage/containment code is retained.

---

## Ninth Pass (Batch 13): Post-Stardust Dead Modules, Unused Surfaces, And Zero-Warning Cleanup

Scope:
- Remove verified zero-caller Rust modules and retired Stardust/explicit-agent remnants left behind after the Phase 1A–1C Workbench/Activities removal:
  - Delete orphaned `crates/core/src/ops/stardust_backup/schedule.rs` (undeclared in `ops/mod.rs`).
  - Delete unregistered, zero-caller `crates/core/src/service/agent/exec.rs` and remove `pub mod exec;` from `service/agent/mod.rs`.
  - Delete zero-production-caller explicit-agent loop files `crates/core/src/service/agent/runtime/{explicit.rs, explicit/tests.rs, journal.rs}`, and remove dead `failure_feedback` / `with_failure_feedback` / re-exports in `service/agent/runtime.rs` (retaining active `validate_native_calls`, `append_skipped_tool_results`, `streaming`, and `action_review`).
  - Delete zero-caller `crates/core/src/runtime/approvals.rs` (`approve_once` / `withdraw_approval` / `approval_required` have zero production callers, so `SingleUseApprovals` is always empty) and remove the dead field/call in `runtime/mod.rs`.
  - Remove dead `check_schema` / `check` from `crates/core/src/service/agent/tool_schema.rs` (retaining active `validate_arguments` and its runtime validation tests).
  - Remove retired Stardust event variants `ConversationBeatEvent`, `DialogueEvent::ConversationBeat`, and `DialogueEvent::ConversationOutputFinalized` from `crates/core/src/interface/{event_types.rs, bus_mirror.rs, bus.rs}`.
  - Remove unused test helpers/methods (`resolve_route` in `chat_runner.rs`, `TEST_AUTH_TOKEN` in `social_account/tests.rs`, `reject` in `crates/tauri/src/global_shortcuts/registry.rs`).
- Remove verified zero-caller Web files, dead CSS animations, and dead `commandBus` methods:
  - Delete `Web/src/Service/conversationCharacterCardFile.ts` and `Web/src/Service/useGlobalShortcuts.ts`.
  - Remove unused CSS keyframes (`starShimmer`, `cosmicAura`, `goldPulse`) from `Web/src/index.css`.
  - Remove 6 unreferenced legacy methods (`upsertProviderConfig`, `seedProviderPresets`, `startDialogueTextTracked`, `getDialogueHistory`, `createTask`, `sendCustomAgentMessage`) and their dead DTO interfaces (`CreateTaskPayload`, `CustomAgentRequest`) from `Web/src/Service/commandBus.ts`.

Affected surfaces:
- `elaina-rs/crates/core/src/{ops,service/agent,service/dialogue,service/social_account,runtime,interface}/**`
- `elaina-rs/crates/tauri/src/global_shortcuts/registry.rs`
- `elaina-rs/Web/src/{index.css,Service/commandBus.ts,Service/conversationCharacterCardFile.ts,Service/useGlobalShortcuts.ts}`
- `elaina-rs/Docs/programs/CODE_ABLATION_PLAN.md`

Path/OS compatibility check:
- No path resolution, platform adapter, or OS compatibility boundary is altered; Linux compatibility and core-boundary gates remain strictly enforced.

Implementation steps:
1. Delete the verified zero-caller Rust and Web files listed above.
2. Clean module declarations, dead fields, dead variants, dead CSS keyframes, and dead `commandBus` methods.
3. Run `npm --prefix elaina-rs/Web run build`, `cargo check --workspace --all-targets`, `cargo test -p elaina-tauri`, and non-Postgres `cargo test -p elaina-core --lib` suites; confirm `elaina-core` compiler dead-code warnings drop to zero.
4. Deploy verified debug binary to `Startup/` via `deploy-debug.ps1 -NoRestart -SkipWeb` and record exact line-count reduction below.

Verification:
- `npm --prefix elaina-rs/Web run build` (TypeScript + all 14 gates + `vite build`)
- `cargo check --workspace --all-targets`
- `cargo test -p elaina-tauri`
- `cargo test -p elaina-core --lib service::agent` and `cargo test -p elaina-core --lib interface::` and `cargo test -p elaina-core --lib domain::`
- `npx knip` in `elaina-rs/Web`

Real-run plan:
- Build exact Windows debug binary with updated embedded `Web/dist`, deploy via `deploy-debug.ps1 -NoRestart -SkipWeb`, and run Tauri/core executable test suites. Live GUI/audio feel remains unverified by background checks.

Startup sync plan:
- `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb`

Rollback/follow-up risks:
- All deletions are independently revertible via version control; active companion, Theater, Memora, TTS, Agent tool execution, and security grant admission remain unchanged.
- `crates/tts-native` (1,512 LOC placeholder), `Data/*.html` prototypes (7,367 LOC), `elaina-rs/social-connector/`, and `Tool/voice/` remain untouched pending explicit user confirmation.

### Batch 13 Results

Changed:
- Deleted 6 zero-caller Rust files (`ops/stardust_backup/schedule.rs`, `service/agent/exec.rs`, `service/agent/runtime/{explicit.rs,explicit/tests.rs,journal.rs}`, `runtime/approvals.rs`) and 2 zero-caller Web files (`Web/src/Service/{conversationCharacterCardFile.ts,useGlobalShortcuts.ts}`).
- Removed dead module declarations, `failure_feedback`/`with_failure_feedback`, `SingleUseApprovals` wiring, `tool_schema::check_schema`, retired `ConversationBeat`/`ConversationOutputFinalized` variants, unused test helpers (`resolve_route`, `TEST_AUTH_TOKEN`, `Registry::reject` + retired `quick_ask` reject test), 3 unused CSS keyframes, and 6 unreferenced `commandBus` methods + dead DTOs.
- Net source reduction across Wave 1 + Batch 13: `-16` files and `-3,017` lines (`elaina-rs` `.rs` `-2,726`, `.ts` `-90`, `.tsx` `-171`, `.css` `-30`); `elaina-core` library dead-code warnings dropped from `28` to `0`.
Verified:
- `npm --prefix elaina-rs/Web run build`: passed (`tsc`, all 14 gates, `vite build`).
- `npx knip --include files`: only `src/UI/OfflineJourneyCard.tsx` remains (actively imported by UI verification scripts).
- `cargo check --workspace --all-targets` & `cargo check -p elaina-core --lib`: passed (`0` errors, `0` warnings on `elaina-core --lib`).
- `cargo test -p elaina-tauri` (25 passed, 0 failed), `cargo test -p elaina-core --lib` (`tool_schema`, `interface::`, `domain::` all passed; `service::agent` 46 passed with 7 expected offline-Postgres failures lacking `ELAINA_DATABASE_URL`).
Real-run result: built exact Windows debug executable (`41.06 MB`, incremental build `3.89s`). Live GUI/audio and online PostgreSQL paths were not run in this background pass.
Startup sync result: deployed (`deploy-debug.ps1 -NoRestart -SkipWeb` in `5.3s`, SHA-256 `B0FDC64BD6FD20CF831B307CDA068833EE374205211B8310206A3DF77C64EE16`).
Problems encountered: `crates/tauri/src/global_shortcuts/registry.rs` contained a retired `quick_ask` unit test calling the removed `reject()` method; removed the retired test and re-verified cleanly.
Remaining risks/follow-up: larger optional ablations (`crates/tts-native`, `social-connector/`, `Data/*.html` prototypes, `Tool/` scripts, and test-only warning cleanup) await explicit user confirmation.
Commit: pending (`git config --global --add safe.directory E:/Elaina` required for current Windows user).

---

## Tenth Pass (Batch 14): Remove Legacy Data HTML Prototypes, Social-Account Subsystem, And Mobile Control Plane

Scope:
- Confirmed by the user:
  - Delete 6 unreferenced historical prototype HTML files under `Data/` (`code_artifact.html`, `elaina_rs.html`, `elaina_rs_galgame.html`, `elaina_rs_ui_prototype.html`, `tensorrt_tts_react_tauri_v2.html`, `tts_rtx_4070_laptop.html`; 7,367 lines / 7.4 MB).
  - Delete the paused `elaina-rs/social-connector/` subproject (14 files, 2,869 lines).
  - Remove the paused Social Account subsystem across `crates/core` (`infra/database/social_account_ledger.rs`, `interface/social_account.rs`, `runtime/settings/{social_account_read,social_account_write}.rs`, `service/social_account/*`, `impl SocialAccountLedger` + social-only helpers in `postgres_memory/mod.rs`, `MemoryRepo` supertrait bound, settings read/write hooks) and `Web/` (`SettingsTabSocialAccounts.tsx`, `"social"` tab in `SettingsPanel.tsx`/`settingsNavigation.ts`/`settingsTypes.ts`, 7 social methods in `commandBus.ts`, and the retired test-only exception in `Web/scripts/check-core-boundaries.mjs`). Existing PostgreSQL tables remain untouched (never `DROP TABLE`).
  - Remove the paused Mobile Control Plane (`crates/tauri/src/mobile_server.rs`, `dispatch_mobile_command` in `crates/tauri/src/commands/protocol.rs`, `MobileCommandEnvelope` / `validate_mobile_*` in `crates/core/src/interface/command.rs`, and the unused `axum` dependency from `crates/tauri/Cargo.toml`).

Affected surfaces:
- `Data/*.html` (6 files deleted).
- `elaina-rs/social-connector/**` (directory deleted).
- `elaina-rs/crates/core/src/{infra/database,interface,runtime/settings,service}/**`.
- `elaina-rs/crates/tauri/{Cargo.toml,src/lib.rs,src/mobile_server.rs,src/commands/protocol.rs}`.
- `elaina-rs/Web/src/{UI/SettingsPanel.tsx,UI/Settings/settingsNavigation.ts,UI/Settings/SettingsTabSocialAccounts.tsx,Service/commandBus.ts,Service/settingsTypes.ts}` and `elaina-rs/Web/scripts/check-core-boundaries.mjs`.
- `elaina-rs/Docs/programs/CODE_ABLATION_PLAN.md`, `elaina-rs/Docs/STATUS.md`.

Path/OS compatibility check:
- No path helpers or OS compatibility boundaries are weakened; Linux compatibility and core-boundary gates remain strictly enforced (and one legacy `service/social_account/tests.rs` exception is removed from `check-core-boundaries.mjs`).

Implementation steps:
1. Delete the 6 `Data/*.html` files, `elaina-rs/social-connector/`, and the social/mobile Rust and Web files.
2. Remove wiring in `crates/core`, `crates/tauri` (including `axum`), `Web/`, and `check-core-boundaries.mjs`.
3. Run `npm --prefix elaina-rs/Web run build`, `cargo check --workspace --all-targets`, `cargo check -p elaina-core --lib`, `cargo test -p elaina-tauri`, `cargo test -p elaina-core --lib domain::`, and `deploy-debug.ps1 -NoRestart -SkipWeb`.
4. Record measured line/artifact reductions and present the Python-to-API/ONNX removal map for user sign-off.

Verification:
- `npm --prefix elaina-rs/Web run build` (TypeScript + all 14 gates + `vite build`)
- `cargo check --workspace --all-targets` & `cargo check -p elaina-core --lib`
- `cargo test -p elaina-tauri` & `cargo test -p elaina-core --lib domain::`

Real-run plan:
- Build verified Windows debug binary without `axum` and with refreshed `Web/dist`, deploy via `deploy-debug.ps1 -NoRestart -SkipWeb`, and run executable Rust/Tauri tests. Live GUI/audio remains unverified in background runs.

Startup sync plan:
- `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb`

Rollback/follow-up risks:
- Existing PostgreSQL `social_*` tables are preserved untouched (`DROP TABLE` is never run).
- `crates/tts-native` is intentionally preserved as the foundation for the user's API + native ONNX direction. Python-backed services (`Tool/voice/`, `Tool/embedding/`, `local_tts`) will be handled in a separate confirmed pass.

### Batch 14 Results

Changed:
- Deleted 6 unreferenced `Data/*.html` prototypes (`-7,367` lines / `-7.4 MB`) and the entire `elaina-rs/social-connector/` subproject (`14` files, `-2,869` lines).
- Removed the paused Social Account subsystem across `crates/core` (`infra/database/social_account_ledger.rs`, `interface/social_account.rs`, `runtime/settings/{social_account_read,social_account_write}.rs`, `service/social_account/*`, `impl SocialAccountLedger` + social-only helpers in `postgres_memory/mod.rs`) and `Web/` (`SettingsTabSocialAccounts.tsx`, `"social"` tab wiring, 7 `commandBus` methods, and the retired `service/social_account/tests.rs` exception in `check-core-boundaries.mjs`).
- Removed the paused Mobile Control Plane (`crates/tauri/src/mobile_server.rs`, `dispatch_mobile_command`, `MobileCommandEnvelope`/`validate_mobile_*`, and the `axum` dependency from `crates/tauri/Cargo.toml`).
- Net reduction in Batch 14: `elaina-rs` `.rs` `-2,124` (`-7` files), `.ts` `-2,313` (`-9` files), `.tsx` `-518` (`-1` file), `Data/*.html` `-7,367` (`-6` files), plus `social-connector` config/lockfile (`~13,000` lines total).
Verified:
- `npm --prefix elaina-rs/Web run build`: passed (`tsc`, all 14 gates with `0` boundary debt, `vite build`; `Web/dist` `1.06 MB`, `8` files).
- `cargo check --workspace --all-targets` & `cargo check -p elaina-core --lib`: passed (`0` errors, `0` warnings on `elaina-core --lib`).
- `cargo test -p elaina-tauri` (25 passed, 0 failed), `cargo test -p elaina-core --lib domain::` (40 passed, 0 failed, 1 ignored), `cargo test -p elaina-core --lib interface::` (17 passed, 0 failed).
Real-run result: built exact Windows debug executable without `axum` (`39.29 MB`, down from initial `56.30 MB`, `-30.2%`; incremental build `3.60s`). Live GUI/audio and online PostgreSQL paths were not run in this background pass.
Startup sync result: deployed (`deploy-debug.ps1 -NoRestart -SkipWeb`, SHA-256 verified).
Problems encountered: removed two residual unused imports/bindings (`new_protocol_id` in `command.rs`, `scheduler_runtime` in `tauri/src/lib.rs`) after initial compile check.
Remaining risks/follow-up: existing PostgreSQL `social_*` tables remain untouched (`DROP TABLE` never run). Next confirmed pass covers removing local Python model services in favor of API + native ONNX (`elaina-tts-native` + ONNX E5).
Commit: pending (`git config --global --add safe.directory E:/Elaina` required for current Windows user).

---

## Eleventh Pass (Batch 15): Eliminate All Runtime Python Model Processes (Zero-Python Runtime)

Scope:
- Confirmed by the user ("eliminate high-memory runtime Python model services; keep remote API + native ONNX only"):
  - **Local E5 Embedding Worker**: strip the `python -u Tool/embedding/local_e5_worker.py` subprocess lifecycle from `crates/core/src/infra/embedding/local_e5.rs` (`~647` -> `~75` LOC). Preserve `LocalE5Embedder` / `TextEmbedder` public contract and explicitly report `EmbedderState::Unavailable` (zero Python subprocesses, zero RAM overhead; Memora and Theater Lorebook route cleanly to configured remote Embedding API or keyword fallback until native ONNX `ort` E5 is wired). Remove the retired Python-worker probe `crates/tauri/src/e5_memory_smoke.rs` and its `--e5-memory-smoke` flag in `crates/tauri/src/{lib.rs,main.rs}`.
  - **Runtime PSD-to-PNG Python Conversion**: strip `resolve_python_exe`, `ensure_psd_dependencies` (`pip install`), and `Command::new(&python_exe)` from `crates/core/src/renderer/resource.rs`. Existing pre-exported `*_cache_v3/model_layout.json` outfits load directly; raw unexported `.psd` paths return explicit `AppError::Unsupported`.
  - **Local Python TTS Servers, Mode Probes, Exporters & Orphan Killers**:
    - `crates/core/src/infra/providers/local_tts/service.rs`: remove Python executable discovery, `style_bert_onnx_command`, `gpt_sovits_command`, `register_spawned_pid`/`cleanup_spawned_services`, and make `get_manifest()` return explicit unsupported status so `ExternalProcessSupervisor` never launches local Python GPT-SoVITS or Style-Bert-VITS2 servers; make `is_port_online()` return `false` without blocking Tokio threads for 450 ms per port.
    - `crates/core/src/infra/providers/local_tts/orphan_process.rs`: strip Windows `powershell.exe` WMI/`taskkill` Python orphan process scanning and return explicit unsupported status.
    - `crates/core/src/infra/providers/local_tts/runtime_mode.rs`: strip `Command::new(python)` running `set_runtime_mode.py`, returning explicit `VoiceRuntimeModeStatus::unavailable(...)`.
    - `crates/core/src/infra/providers/local_tts/export_job.rs` + delete `export_process.rs`: strip `Command::new(python)` running `export_model.py` and Win32 JobObject wrapper; keep `ExportJobs` protocol contract returning explicit `AppError::Unsupported`.
    - `crates/core/src/infra/providers/local_tts/style_bert_catalog.rs`: remove Python ONNX probe, returning empty local Python inventory.
    - `crates/core/src/service/speech/tts_preflight.rs`: remove `get_python_executable` check; preserve `check_tts_engines_preflight()` reporting explicit `unsupported` for retired local Python TTS.
    - Delete standalone Python launcher binary `crates/core/src/bin/tts_service_launcher.rs`.
  - Offline directories (`Voice/`, `Tool/`) remain untouched on disk; remote HTTP/OpenAI-compatible TTS/Embedding APIs and `crates/tts-native` (native ONNX) remain intact.

Affected surfaces:
- `elaina-rs/crates/core/src/infra/embedding/local_e5.rs`
- `elaina-rs/crates/core/src/renderer/resource.rs`
- `elaina-rs/crates/core/src/infra/providers/local_tts/{mod.rs,service.rs,orphan_process.rs,runtime_mode.rs,export_job.rs,export_process.rs,style_bert_catalog.rs}`
- `elaina-rs/crates/core/src/service/speech/tts_preflight.rs`
- `elaina-rs/crates/core/src/bin/tts_service_launcher.rs`
- `elaina-rs/crates/tauri/src/{lib.rs,main.rs,e5_memory_smoke.rs}`
- `elaina-rs/Docs/programs/CODE_ABLATION_PLAN.md`, `elaina-rs/Docs/STATUS.md`

Path/OS compatibility check:
- All retired Python runtimes report explicit `unsupported` / `Unavailable` status across Windows, Linux, and macOS. `check-linux-compatibility.mjs`, `check-media-provider-routing.mjs`, and `check-core-boundaries.mjs` remain intact.

Implementation steps:
1. Rewrite `local_e5.rs`, `renderer/resource.rs`, `local_tts/{service,orphan_process,runtime_mode,export_job,style_bert_catalog}.rs`, and `tts_preflight.rs` to remove all runtime Python subprocess launches.
2. Delete `export_process.rs`, `bin/tts_service_launcher.rs`, and `crates/tauri/src/e5_memory_smoke.rs` (plus `tauri` hooks).
3. Verify zero `Command::new` Python calls remain anywhere under `elaina-rs/crates/`.
4. Run `npm --prefix elaina-rs/Web run build`, `cargo check --workspace --all-targets`, `cargo check -p elaina-core --lib`, `cargo test -p elaina-tauri`, non-Postgres `cargo test -p elaina-core --lib` suites, and `deploy-debug.ps1 -NoRestart -SkipWeb`.

Verification:
- `npm --prefix elaina-rs/Web run build` (TypeScript + all 14 gates + `vite build`)
- `cargo check --workspace --all-targets` & `cargo check -p elaina-core --lib` (`0` warnings)
- `cargo test -p elaina-tauri` & `cargo test -p elaina-core --lib` (`local_e5`, `resource`, `local_tts`, `domain::`, `interface::`)
- Static grep confirming `0` runtime Python `Command::new` invocations in `elaina-rs/crates/`.

Real-run plan:
- Build exact Windows debug binary, verify SHA-256 sync to `Startup/elaina-tauri-debug.exe`, and execute Rust/Tauri unit suites. Live GUI/API TTS playback remains unverified in background checks.

Startup sync plan:
- `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb`

Rollback/follow-up risks:
- Users relying on previously managed local Python GPT-SoVITS/Style-Bert-VITS2 or Python E5 must configure a remote TTS/Embedding API or wait for native ONNX backends (`elaina-tts-native` / `ort` E5).
- `crates/core/src/infra/providers/local_tts/{gpt_sovits,style_bert,assets,connection,identity,text}.rs` remain intact for now so existing HTTP/API transport helpers and regression tests stay green; they can be pruned once remote-API + native ONNX TTS settings are streamlined.

### Batch 15 Results

Changed:
- Removed all 5 runtime Python subprocess paths across `elaina-rs/crates/`:
  - Replaced Python `local_e5_worker.py` subprocess lifecycle in `crates/core/src/infra/embedding/local_e5.rs` (`-577` LOC) with a zero-Python `Unavailable` boundary (remote Embedding API + keyword fallback active; ready for native `ort` ONNX E5) and deleted `crates/tauri/src/e5_memory_smoke.rs` + `--e5-memory-smoke` hooks.
  - Stripped `resolve_python_exe`, `ensure_psd_dependencies` (`pip install`), and `generate_cache.py` subprocess calls from `crates/core/src/renderer/resource.rs` (`-148` LOC); existing `*_cache_v3` PNG outfits load directly.
  - Retired managed local Python TTS subprocesses across `local_tts/{service,orphan_process,runtime_mode,export_job,style_bert_catalog}.rs` and `service/speech/tts_preflight.rs`, deleted `local_tts/export_process.rs` and `bin/tts_service_launcher.rs`, and eliminated the blocking 450 ms `is_port_online` TCP probe.
- Net reduction in Batch 15: `-2,288` Rust lines (`-4` files, `elaina-rs/crates` now `316` files / `91,211` lines); `PYTHON_COMMAND_SPAWNS=0` verified across all Rust crates.
Verified:
- `npm --prefix elaina-rs/Web run build`: passed (`tsc`, all 14 gates including `check:linux-compat`, `check:core-boundaries`, `check:media-routing`, `check:lumos`, `vite build`).
- `cargo check --workspace --all-targets` & `cargo check -p elaina-core --lib`: passed (`0` errors, `0` warnings on `elaina-core --lib`).
- `cargo test -p elaina-tauri` and `cargo test -p elaina-core --lib` (`local_e5`, `renderer::resource`, `local_tts`, `tts_preflight`, `domain::`): all passed (`0` failures).
Real-run result: built exact Windows debug executable (`38.77 MB`, down from initial `56.30 MB`, `-31.1%`; build `5.12s`). Live GUI/remote API TTS playback was not executed in this background pass.
Startup sync result: deployed (`deploy-debug.ps1 -NoRestart -SkipWeb` in `7.0s`, SHA-256 `9AC2050CFF9905B9F3D212596A7CA344BA1F1ADAB3A8CFC1DE6068115524A06F`).
Problems encountered: initial stub of `StyleBertInventory` omitted `validate_model`; restored method returning explicit retired-Python guidance and re-verified cleanly.
Remaining risks/follow-up: offline `Voice/` and `Tool/` directories remain untouched on disk; next optional steps are Wave 2 frame-rate/rendering fixes or wiring native Rust ONNX (`ort`) into `elaina-tts-native` and `local_e5`.
Commit: pending (`git config --global --add safe.directory E:/Elaina` required for current Windows user).
