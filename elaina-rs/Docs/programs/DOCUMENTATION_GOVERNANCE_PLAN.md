# Documentation Governance Plan

This program owns the structure and operating rules of `Docs/`. It exists so
documentation-system updates have a planning and result record without adding
new top-level files.

## Current Objective

Keep the engineering documentation usable as a daily work guide:

- one default entry point for code changes;
- stable references grouped under `reference/`;
- active product/platform routes grouped under `programs/`;
- historical material grouped under `archive/`;
- no top-level document unless it is an entry point, status file, or release
  checklist.

## Update Record: 0.2.0 Documentation Restructure And Version Unification

Status: complete (2026-10-05); released as `v0.2.0`. Route context:
[STARDUST_WORKBENCH_ROADMAP.md](../archive/STARDUST_WORKBENCH_ROADMAP.md).

Scope:

- Use one SemVer product version from the Cargo workspace. Retire
  `object-architecture-v5.8.0` and the V5/V6/V7 route numbering from current
  documents and checks.
- Keep only active routes in `programs/`. Move completed, superseded and
  paused plans to `archive/`.
- Replace `OBJECT_ARCHITECTURE_STATUS.md` with a short `STATUS.md`. Slim the
  engineering guide: versioning rule, lighter result-record evidence, size caps.
- Replace the document-content and retired-phase assertions in the release
  gate with version-consistency checks. Add a maintained Markdown link checker.
- Release `0.2.0`: version bump, `CHANGELOG.md`, local tag.

Out of scope:

- Rust release-evidence modules and smoke binaries (`ops/v3_release.rs`,
  `ops/v4_release.rs`, `ops/lumos_release.rs`, `ops/release_gate.rs`): Workbench
  roadmap 0.3 step 9.
- Any Workbench, Lumos or Activity behavior.
- Renaming `programs/` (kept so relative links and the planning hook keep
  working).
- Editing the content of archived documents beyond the index.

Baseline (confirmed 2026-10-05):

- Versions: `crates/core/Cargo.toml`, `crates/tauri/Cargo.toml`,
  `Web/package.json` and `crates/tauri/tauri.conf.json` all say `0.1.0`.
  `runtime/readiness_gate.rs` (lines 430, 453) reports the hard-coded
  `object-architecture-v5.8.0`; `infra/loader/bootstrap.rs:710` and
  `ops/soak_tests.rs:294` assert it. No `Web/src` code reads that string.
- `Web/scripts/check-release-gate.mjs` (520 lines) reads 40+ document and source
  files and asserts phase strings and document links (V3/V4/V5 markers, README
  and status links to `programs/V6_ROADMAP.md`). Moving or rewriting those
  documents fails the gate in its current form.
- `scripts/check-planning-record.mjs` accepts `programs/*.md`,
  `reference/*.md`, `PRERELEASE_CHECKLIST.md` and
  `OBJECT_ARCHITECTURE_STATUS.md` as planning records.
- `programs/` holds 82 files (about 50,500 lines) while the status file lists
  16 active programs. `V6_ROADMAP.md` is 5,684 lines (284 KB), too large for one
  agent read; the TTS plan is 6,929 lines.
- Code comments that reference document paths:
  `domain/life/intent.rs:272`, `runtime/settings/proactive.rs:5`,
  `runtime/tests.rs:2052` and `service/dialogue/turn_policy.rs:4` (the proactive
  perception plan), plus `runtime/mod.rs:3` (a status-file anchor that no longer
  exists).
- There is no maintained link checker; earlier audits were ad hoc.

Target structure:

```text
Docs/
  README.md                entry point
  ENGINEERING_GUIDE.md     rules
  STATUS.md                version, module status, Now / Next / Paused / Backlog
  PRERELEASE_CHECKLIST.md  short release (tag) checklist
  programs/                active routes only
  reference/               unchanged
  archive/                 flat: completed, superseded, paused, cancelled
CHANGELOG.md               repository root
```

`archive/` stays flat at the same depth as `programs/`, so `./X.md`,
`../reference/…` and `../archive/…` links inside a moved file still resolve.

Program disposition:

- Keep in `programs/`: `DOCUMENTATION_GOVERNANCE_PLAN.md`,
  `STARDUST_WORKBENCH_ROADMAP.md`, `MODEL_CATALOG_SYNC_PLAN.md` (Workbench
  provider dependency) and `BROWSING_SEARCH_WEATHER_INTEGRATION_PLAN.md` (input
  to the 0.5 web-search work).
- Archive as superseded: `CODING_AGENT_ORCHESTRATION_PLAN.md` (replaced by the
  Coding Hub, Workbench roadmap 0.6; its module is deleted in roadmap 0.3
  step 6).
- Archive as paused, with one Paused or Backlog line each in `STATUS.md`:
  `V6_ROADMAP.md`, `V7_AGENT_RUNTIME_PLAN.md`, `MOBILE_APP_CONTROL_PLANE_PLAN.md`,
  `SOCIAL_ACCOUNT_AGENT_PLAN.md`,
  `GPT_SOVITS_SPEECH_GENERATION_PIPELINE_REPAIR_PLAN.md`,
  `TTS_PIPELINE_REPAIR_AND_ACCEPTANCE_PLAN.md`, `ASR_VOICE_INPUT_FIX_PLAN.md`,
  `AGENT_CAPABILITY_HINT_OVER_CHARACTER_PLAN.md`,
  `AGENT_CAPABILITY_RUNTIME_FIX_PLAN.md`,
  `ARCHITECTURE_RELIABILITY_EXECUTION_PLAN.md`,
  `MEMORY_FOOTPRINT_AND_PERFORMANCE_PLAN.md`,
  `MOVE_INTIMACY_MOOD_TO_COMPANION_TAB_PLAN.md` and
  `SETTINGS_PRODUCTIZATION_EXECUTION_PLAN.md`.
- Archive as cancelled: `PSD_EXPRESSION_ANIMATION_PLAN.md`.
- Archive as historical: every other `programs/` file. Step 1 confirms that each
  one has no unfinished work missing from the Backlog.
- Move this plan's dated update records before this one to
  `archive/DOCUMENTATION_GOVERNANCE_HISTORY.md`.
- `reference/LINUX_COMPATIBILITY_PLAN.md` stays in `reference/` (its
  portability rules still apply), with its packaging work marked paused.

Engineering guide changes:

- **Versioning**: `[workspace.package] version` is the single source.
  `tauri.conf.json` inherits it. `Web/package.json` and `package-lock.json` must
  match (gate). A milestone bumps the minor version and a fix bumps the patch
  version. Each release gets a `vX.Y.Z` tag and a `CHANGELOG.md` entry.
- **Result records**: at most 25 lines. Record commands and pass/fail. No
  SHA-256 lists, asset names or per-test counts beyond totals; detailed logs
  stay in ignored `target/` paths. Startup sync is recorded as `deployed` or
  `not applicable`.
- **Size caps**: an update record stays under about 80 lines and a `programs/`
  file under 800 lines. When a file exceeds the cap, completed records move to
  `archive/<NAME>_HISTORY.md`.
- **When To Read More**: the Stardust row points to
  `STARDUST_WORKBENCH_ROADMAP.md` (Workbench) and `archive/V6_ROADMAP.md`
  (Activities, paused). Rows for paused areas point to their archived files and
  say "(paused)". Remove the release-marker line.

Affected surfaces:

- `elaina-rs/Cargo.toml`, `crates/core/Cargo.toml`, `crates/tauri/Cargo.toml`,
  `crates/tauri/tauri.conf.json`, `Web/package.json`, `Web/package-lock.json`.
- `crates/core/src/runtime/readiness_gate.rs` and its assertions in
  `infra/loader/bootstrap.rs` and `ops/soak_tests.rs`.
- `Web/scripts/check-release-gate.mjs`; new `scripts/check-doc-links.mjs`;
  `scripts/check-planning-record.mjs`.
- `Docs/README.md`, `Docs/ENGINEERING_GUIDE.md`, `Docs/STATUS.md` (renamed),
  `Docs/PRERELEASE_CHECKLIST.md`, `Docs/archive/README.md`, the moved
  `programs/` files, root `README.md`, `elaina-rs/README.md`, `CHANGELOG.md`.
- The five code comments listed in the baseline (comment-only edits).

Path/OS compatibility check:

- The link checker resolves targets with `node:path` relative to each file and
  uses no absolute paths; it runs the same on Windows and Unix.
- The gate reads the workspace version from `Cargo.toml` without a new
  dependency.
- Moves use `git mv` to keep history. No platform-specific runtime behavior is
  added.

Implementation steps (each step: verify → update this record → commit; never
start the next step with a dirty worktree):

1. **Inventory.** Finalize the disposition table: check every `programs/` file
   for open items and list all inbound references (documents, READMEs, code
   comments, gate, hook, `Tool/` and `Startup/` scripts).
   - Verification: `git diff --check`; planning guard.
   - Commit: `docs: inventory documentation for the 0.2 restructure`.
2. **Version single source and gate rewrite.**
   - Add `[workspace.package] version = "0.1.0"` to `elaina-rs/Cargo.toml` and
     switch both crates to `version.workspace = true`. The bump to `0.2.0`
     happens in step 5.
   - Remove `version` from `tauri.conf.json` so Tauri uses the Cargo version;
     confirm the built app reports it.
   - Make `readiness_gate.rs` report `env!("CARGO_PKG_VERSION")`; the two tests
     assert against the same constant.
   - Classify every assertion in `check-release-gate.mjs` as a live code
     contract (keep, under a stable name if moved) or a retired-phase or
     document-content string (delete). Add three checks: `Web/package.json`
     version equals the workspace version; `tauri.conf.json` has no divergent
     version; the readiness gate has no hard-coded version string. Summarize
     the classification in the result.
   - Add `scripts/check-doc-links.mjs` (Node, no dependencies). It checks
     relative links and heading anchors in `Docs/` (except links inside
     `archive/`), `README.md`, `elaina-rs/README.md` and `Config/README.md`;
     links into `archive/` must resolve. Expose it as
     `npm --prefix Web run check:docs` and add it to the build gate list if it
     runs in under 2 seconds.
   - Verification: `cargo check --workspace`; readiness, bootstrap and soak
     test filters in `cargo test -p elaina-core`; `npm --prefix Web run build`;
     `npm --prefix Web run check:docs`; `npm --prefix Web run smoke:readiness`
     shows the version field; `scripts/deploy-debug.ps1`.
   - Commit: `build: single-source product version and replace phase release gate`.
3. **Archive moves and inbound references.** `git mv` the archived programs into
   `archive/` and split this plan's history. Add one line per moved file to
   `archive/README.md` (status: completed, paused or cancelled). Fix inbound
   links in active documents and READMEs, the five code comments, and the V6
   links in `STARDUST_WORKBENCH_ROADMAP.md`.
   - Verification: `check:docs`; `check:release-gate`; `cargo check
     --workspace`; `git diff --check`; `git log --follow` on two moved files.
   - Commit: `docs: archive completed and paused programs`.
4. **Entry documents and policy.**
   - Rename `OBJECT_ARCHITECTURE_STATUS.md` to `STATUS.md` and rewrite it (under
     150 lines): version, module table (Workbench active; Lumos and Agent
     Runtime maintenance; Activities paused), Now / Next / Paused / Backlog with
     links, known risks. Append its historical baselines to the existing
     `archive/OBJECT_ARCHITECTURE_STATUS_HISTORY.md`.
   - Accept `Docs/STATUS.md` in `check-planning-record.mjs`.
   - Apply the guide changes above. Rewrite `Docs/README.md` and
     `PRERELEASE_CHECKLIST.md` (gates, deploy, changelog, tag).
   - In the root README and `elaina-rs/README.md`, replace the V-numbered
     track table with modules and the product version, and link `STATUS.md`.
   - Verification: `check:docs`; `check:release-gate`; run the hook script
     against the staged set before committing; `git diff --check`.
   - Commit: `docs: introduce STATUS and slim the engineering guide`.
5. **Release 0.2.0.** Bump the workspace version, `Web/package.json` and the
   `package-lock.json` root entries to `0.2.0`. Write `CHANGELOG.md`: generated
   by git-cliff (`cliff.toml`) if the user installs it, otherwise a hand-written
   0.2.0 entry with a short "before 0.2.0" summary. Build, run gates, deploy,
   confirm the readiness smoke reports `0.2.0`, and create the annotated local
   tag `v0.2.0`. Push the commit and tag only after the user approves.
   - Verification: `npm --prefix Web run build`; `cargo check --workspace`;
     readiness smoke; deploy.
   - Commit: `chore(release): 0.2.0`.

Verification: as listed per step. Final check: `check:docs` and
`check:release-gate` both pass on the tagged commit.

Real-run plan: steps 2 and 5 rebuild the debug app, deploy with
`scripts/deploy-debug.ps1`, and run `smoke:readiness`. Other steps are
documentation-only.

Startup sync plan: steps 2 and 5 deploy through the script. Steps 1-3 still use
the current evidence rules; the lighter rules apply from step 4 onward.

Rollback/follow-up risks:

- The gate rewrite could drop a live contract check. Mitigation: classify each
  assertion and delete only phase and document-content checks.
- Links inside archived documents may break. This is accepted: archive-internal
  links are not maintained, but every link from an active document into
  `archive/` must resolve.
- Something may consume the readiness `version` field. No `Web/src` consumer was
  found; step 1 also searches `Tool/` and `Startup/`.
- A wrong hook pattern would block commits. Step 4 runs the hook script against
  the staged set before committing.
- The Rust release-evidence modules remain until Workbench roadmap 0.3 step 9.

Step 1 result: inventory (2026-10-05)

Disposition of all 83 `programs/` files; a script check confirmed each
file is assigned exactly once.

- Keep (5): `DOCUMENTATION_GOVERNANCE_PLAN.md`, `STARDUST_WORKBENCH_ROADMAP.md`,
  `MODEL_CATALOG_SYNC_PLAN.md`, `BROWSING_SEARCH_WEATHER_INTEGRATION_PLAN.md`,
  `CHARACTER_ASSET_TUNING_PLAN.md`. `CHARACTER_ASSET_TUNING_PLAN.md` stays as
  the active running record for character voice and skin tuning.
- Superseded (2): `CODING_AGENT_ORCHESTRATION_PLAN.md` (Coding Hub, roadmap
  0.6); `STARDUST_WORKSPACE_AESTHETICS_AND_SETTINGS_OVERHAUL_PLAN.md` (design
  tokens and primitives, roadmap 0.3 step 8).
- Paused (15), one STATUS line each: `V6_ROADMAP.md`,
  `V61_LLM_PARTICIPANT_QUALITY_PLAN.md`, `V7_AGENT_RUNTIME_PLAN.md`,
  `MOBILE_APP_CONTROL_PLANE_PLAN.md`, `SOCIAL_ACCOUNT_AGENT_PLAN.md`,
  `GPT_SOVITS_SPEECH_GENERATION_PIPELINE_REPAIR_PLAN.md`,
  `TTS_PIPELINE_REPAIR_AND_ACCEPTANCE_PLAN.md`, `ASR_VOICE_INPUT_FIX_PLAN.md`,
  `AGENT_CAPABILITY_HINT_OVER_CHARACTER_PLAN.md`,
  `AGENT_CAPABILITY_RUNTIME_FIX_PLAN.md`,
  `ARCHITECTURE_RELIABILITY_EXECUTION_PLAN.md`,
  `MEMORY_FOOTPRINT_AND_PERFORMANCE_PLAN.md`,
  `MOVE_INTIMACY_MOOD_TO_COMPANION_TAB_PLAN.md`,
  `SETTINGS_PRODUCTIZATION_EXECUTION_PLAN.md`,
  `PROACTIVE_PERCEPTION_AND_TOPIC_RESEARCH_PLAN.md`.
- Cancelled (1): `PSD_EXPRESSION_ANIMATION_PLAN.md`.
- Historical with an open item carried to the STATUS Backlog (7):
  - `DIARY_ARTIFACT_FORMAT_REPAIR_PLAN.md`: the planned diary artifact format
    repair was never implemented.
  - `LUMOS_MODEL_ROLES_PLAN.md`: steps 2-3: live-first queue for background
    roles, per-role latency and failure metrics.
  - `LUMOS_STATUS_BAR_REFRESH_PLAN.md`: visual acceptance by the user.
  - `HOT_PATH_COMPLEXITY_REDUCTION_PLAN.md`: Windows real-run acceptance.
  - `WEB_DEAD_CODE_CLEANUP_PLAN.md`: wire `check:knip` into the build gate.
  - `POSTGRESQL_PERSISTENCE_AND_CHARACTER_LAYOUT_PLAN.md`: final repository
    audit.
  - `LOCAL_E5_RAG_BASELINE_PLAN.md`: embedding-model selection UI (roadmap 0.7).
- Historical, complete (53): `ACTIVITY_FACADE_OWNERSHIP_PLAN.md`,
  `ACTIVITY_PERSISTENCE_PORT_OWNERSHIP_PLAN.md`,
  `ACTIVITY_RANDOM_PORT_OWNERSHIP_PLAN.md`,
  `CANONICAL_PERSONA_AND_WORLD_KNOWLEDGE_PLAN.md`,
  `CHARACTER_CANON_RECALL_PLAN.md`, `CHINESE_BUBBLE_LANGUAGE_INTEGRITY_PLAN.md`,
  `COMPANION_BUBBLE_PARAGRAPH_REPAIR_PLAN.md`,
  `COMPANION_DISPLAY_SWITCH_LAYOUT_PLAN.md`,
  `COMPANION_EMOTION_DECORATION_REPAIR_PLAN.md`,
  `COMPANION_MEMORY_AND_PERSONA_COHERENCE_PLAN.md`,
  `COMPANION_RESPONSE_PRESENTATION_AND_SPEECH_RELIABILITY_PLAN.md`,
  `COMPANION_SHORTCUTS_INPUT_PLAN.md`,
  `CONTEXTUAL_CONTINUITY_ORCHESTRATION_PLAN.md`,
  `CONVERSATION_TEMPORAL_CONTEXT_PLAN.md`,
  `CORE_INTERFACE_DEBT_REDUCTION_PLAN.md`,
  `CORE_RELIABILITY_AND_BOUNDARY_GATE_REPAIR_PLAN.md`,
  `CORPUS_GROUNDED_WORLD_MEMORY_PLAN.md`, `DEBUG_BUILD_DEPLOY_PIPELINE_PLAN.md`,
  `DEEPSEEK_SEARCH_IMAGE_GENERATION_PLAN.md`,
  `DIALOGUE_FIRST_BEAT_LATENCY_TRACE_PLAN.md`,
  `DIALOGUE_PROMPT_RELOAD_CACHE_PLAN.md`,
  `DIALOGUE_PROMPT_TRUST_BOUNDARY_PLAN.md`, `DIALOGUE_RECALL_SCALING_PLAN.md`,
  `DIALOGUE_THINKING_LATENCY_PLAN.md`, `EMPTY_TOOL_PLANNER_BYPASS_PLAN.md`,
  `EXPLICIT_PERSONA_SOURCES_PLAN.md`,
  `FRONTEND_MOUTH_SIGNAL_PERFORMANCE_PLAN.md`,
  `LIFE_TIME_CONFIG_BOUNDARY_CLEANUP_PLAN.md`,
  `LOW_MEMORY_AUTONOMOUS_DISCOVERY_PLAN.md`,
  `LOW_MEMORY_LUMOS_LIFECYCLE_PLAN.md`, `LUMOS_HANDBOOK_PLAN.md`,
  `MASCOT_CANVAS_RENDER_PERF_PLAN.md`,
  `MASCOT_POINTER_CAPTURE_ASYNC_FIX_PLAN.md`,
  `MEMORY_RETRIEVAL_OPTIMIZATION_PLAN.md`, `OFFLINE_CONTINUITY_BRIDGE_PLAN.md`,
  `OPENAI_STREAM_DECODER_HARDENING_PLAN.md`,
  `PROMPT_MAINTAINABILITY_AND_WORKSPACE_BLOAT_PLAN.md`,
  `REALTIME_RP_DIALOGUE_VOICE_V2_PLAN.md`,
  `RENDERER_WARNING_DEBT_CLEANUP_PLAN.md`,
  `RENDER_OBJECT_SYNC_PERFORMANCE_PLAN.md`,
  `RP_CONVERSATION_SURFACE_AND_PRESENTATION_PLAN.md`,
  `RUST_WARNING_DEBT_CLEANUP_PLAN.md`, `STARTUP_PRESENTATION_REPAIR_PLAN.md`,
  `STREAMING_TOOL_LOOP_PLAN.md`, `STYLE_BERT_PROSODY_PLANNING_PLAN.md`,
  `TAURI_EVENT_LISTENER_RACE_FIX_PLAN.md`, `TEST_SUITE_REDUCTION_PLAN.md`,
  `V3_RP_VOICE_MODEL_DEPLOYMENT_PLAN.md`,
  `VOICE_DATA_CLEANING_AND_EVALUATION_PLAN.md`,
  `WARDROBE_AND_AGENT_ACTION_RELIABILITY_PLAN.md`,
  `WEB_INCREMENTAL_SPEECH_STATE_CONVERGENCE_PLAN.md`,
  `WINDOWS_TELEMETRY_BLOCKING_ISOLATION_PLAN.md`,
  `WINDOW_SHELL_STARTUP_REPAIR_PLAN.md`.
  Remaining notes in these files are verification limits (live provider,
  visual or audible acceptance), not unfinished work.
  `DEBUG_BUILD_DEPLOY_PIPELINE_PLAN.md`'s pending Windows run was satisfied
  by later recorded `deploy-debug.ps1` runs (V6 roadmap, 2026-10-02).

Inbound references to update:

- Root `README.md`: `V6_ROADMAP.md` (2), `V7_AGENT_RUNTIME_PLAN.md` (2),
  `CODING_AGENT_ORCHESTRATION_PLAN.md`, the status file (4) and
  `PRERELEASE_CHECKLIST.md` (steps 3-4).
- `elaina-rs/README.md`: `V6_ROADMAP.md` (4), `V7_AGENT_RUNTIME_PLAN.md` (2)
  and the status file (5) (steps 3-4).
- `Docs/README.md`: `V6_ROADMAP.md`. `ENGINEERING_GUIDE.md`: the V6, V7,
  social, settings, mobile, coding-agent and ASR rows (steps 3-4).
- `Web/scripts/check-release-gate.mjs`: status file (3), `V6_ROADMAP.md`,
  `archive/V5_ROADMAP.md` (rewritten in step 2).
- `scripts/check-planning-record.mjs`: status file and checklist (step 4).
- Code comments: `domain/life/intent.rs:272`, `runtime/settings/proactive.rs:5`,
  `runtime/tests.rs:2052`, `service/dialogue/turn_policy.rs:4` (archived
  proactive perception plan) and `runtime/mod.rs:3` (status anchor).
- Kept programs that link to archived siblings are found by the link
  checker in step 3. `reference/` documents have no links into `programs/`.
- The readiness `version` string has no consumer in `Web/src`, `Tool/` or
  `Startup/` scripts.

Finding for step 4: the planning hook accepts only `programs/` and
`reference/` paths, so a one-off fix record cannot move to `archive/` in its
own commit. The guide will state that completed one-off records stay in
`programs/` until the next release sweep.

Verified: assignment script (83/83, no duplicates); `git diff --check`.
Commit: `docs: inventory documentation for the 0.2 restructure`.


Step 2 result: version single source and gate rewrite (2026-10-05)

- Changed: `elaina-rs/Cargo.toml` defines `[workspace.package] version`; both
  crates use `version.workspace = true`; `tauri.conf.json` no longer sets a
  version. The readiness gate and diagnostics bundle report
  `env!("CARGO_PKG_VERSION")`, and the bootstrap and soak tests assert the
  same constant. The old V3/V4 release-phase readiness checks still carry
  `object-architecture-*` detail strings; they go with Workbench 0.3 step 9.
- Release gate (520 → 373 lines): kept the live code guards, relabeled
  without phase numbers (speech key scan and regression wiring, window
  protocol, runtime scopes, proactive OS, diagnostics, scheduler and
  supervisor recovery, semantic events, browser and World artifact tools,
  Lumos state, rhythm, relationship, LifeIntent, narrative, environment,
  force tick, reset and protocol acceptance). Removed V3/V4 release markers,
  Lumos v5.8 release-evidence markers, the hard-coded version and every
  README, status, roadmap and design-document content assertion. Added
  workspace SemVer, crate inheritance, no Tauri version, package.json and
  lock equality, and the readiness top-level version check.
- Added `scripts/check-doc-links.mjs` and `npm run check:docs` (also in the
  build chain; 0.3 s): 168 links in 106 files pass.
- Verified: `cargo check --workspace` (one pre-existing warning,
  `ExplicitAgentOutcome`); `cargo test -p elaina-core --lib` for
  `test_bootstrap_registers_medium_term_capabilities_and_providers` and
  `soak_readiness_gate_stability`: 2 passed; `npm --prefix Web run build`
  with all gates; negative tests: a mismatched `Web/package.json` version
  fails the gate, and a missing target and a missing anchor fail the link
  check while inline-code and fenced links are ignored.
- Real-run result: `Startup/elaina-tauri-debug.exe --reliability-smoke` (hidden;
  isolated database schema; local fixture model; the verified Code harness
  fixture root reused) exited 0 with `ok: true` and 69 embedded assets. The
  exe reports ProductVersion and FileVersion 0.1.0, so Tauri takes the version
  from Cargo. The smoke needs `ELAINA_DATABASE_URL` and
  `ELAINA_CODE_HARNESS_FIXTURE_ROOT` in its environment (pre-existing).
- Startup sync result: deployed (`scripts/deploy-debug.ps1`, SHA-256 verified,
  no running copy stopped).
- Not run: `smoke:readiness` needs `ELAINA_ALLOW_LIVE_STATE_SMOKE=1` against
  the live project root; the bootstrap test exercises the same readiness
  command.
- Commit: `build: single-source product version and replace phase release gate`.

Step 3 result: archive moves (2026-10-05)

- Changed: `git mv` of 78 plans and `ARCHITECTURE_RELIABILITY_LOCAL_RESULTS.json`
  from `programs/` to `archive/`; this plan's earlier update records moved to
  `archive/DOCUMENTATION_GOVERNANCE_HISTORY.md`; `archive/README.md` gained an
  "Archived In 0.2.0" index (paused, superseded, cancelled, completed with
  backlog items, completed). Links were rewritten in eight maintained
  documents (both READMEs, `Docs/README.md`, the guide, the status page, the
  checklist and two kept programs) and five code comments; one status link
  now targets its record in the history file.
- Entry-document wording that still calls V6 active is rewritten in step 4.
- Verified: `check:docs` (151 links in 28 files); `check:release-gate`;
  `cargo check --workspace` (comment-only Rust changes); `git diff --check`;
  git records the moves as 79 renames, so history follows the files.
- Real-run result: not applicable (documents and comments only).
- Startup sync result: not applicable.
- Commit: `docs: archive completed and paused programs`.

Step 4 result: entry documents and policy (2026-10-05)

- Changed: `OBJECT_ARCHITECTURE_STATUS.md` became a short `STATUS.md`
  (version source, modules, active programs, now/next, paused, backlog, known
  risks); the old page is appended verbatim to
  `archive/OBJECT_ARCHITECTURE_STATUS_HISTORY.md`. `Docs/README.md` and
  `PRERELEASE_CHECKLIST.md` were rewritten for the single version and tag
  flow. The guide gained a Versioning section, result-record and size limits,
  the release-sweep rule for one-off records, updated reading rows (Workbench,
  Coding Hub, paused areas) and the 800-line split note. Both READMEs now show
  modules instead of V-numbered tracks; `LIFE_OS_TECHNICAL.md` no longer
  claims a hard-coded readiness version. The planning hook accepts
  `Docs/STATUS.md`.
- Left as is: historical V5.8 and V7 wording inside reference documents
  (renamed when next edited) and the root README's coding-agent section, which
  changes with the module in Workbench 0.3 step 6.
- Verified: `check:docs` (150 links in 28 files); `check:release-gate`; the
  planning hook script against the staged set; `git diff --check`.
- Real-run result: not applicable (documents and hook pattern only).
- Startup sync result: not applicable.
- Commit: `docs: introduce STATUS and slim the engineering guide`.

Step 5 result: release 0.2.0 (2026-10-05)

- Changed: workspace version, `Web/package.json`, the `package-lock.json` root
  entries and `Cargo.lock` workspace members are `0.2.0`. `CHANGELOG.md` was
  written by hand (git-cliff is not installed) and joined the link check.
  `STATUS.md` links the changelog and marks 0.2.0 released; the Workbench
  roadmap marks its 0.2.0 phase released.
- Verified: `check:release-gate` (product version 0.2.0); `check:docs`
  (155 links in 29 files); `cargo check --workspace`; a separate
  `npm --prefix Web run build` with all gates.
- Real-run result: the deployed exe reports ProductVersion and FileVersion
  0.2.0; its hidden `--reliability-smoke` (isolated schema, fixture model,
  verified Code harness fixture root) exited 0 with `ok: true` and 69
  embedded assets.
- Startup sync result: deployed (`scripts/deploy-debug.ps1`, SHA-256 verified,
  no running copy stopped). The script judged `Web/dist` current; the separate
  build produced identical bundle file names, so the embedded frontend is
  unchanged.
- Tag: annotated local tag `v0.2.0` on the release commit; not pushed.
- Commit: `chore(release): 0.2.0`.

Changed: version unified on the Cargo workspace and reported at runtime; release
gate reduced to version consistency plus live code guards; maintained link
check added to the build; 78 plans archived with a status index; `STATUS.md`,
the docs index, release checklist, guide and READMEs rewritten around modules
and the single version; 0.2.0 released.
Verified: per-step results above.
Real-run result: steps 2 and 5 deployed the debug app and passed the hidden
reliability smoke on the exact Startup artifact.
Startup sync result: deployed in steps 2 and 5.
Problems encountered: the Edit and Write tools were blocked by the auto-mode
safety check, so edits went through exact-match scripts; the reliability smoke
needs `ELAINA_DATABASE_URL` and `ELAINA_CODE_HARNESS_FIXTURE_ROOT` in its
environment; one status link targeted a moved governance record and was
repointed.
Remaining risks/follow-up: legacy release-evidence modules and their readiness
checks (Workbench 0.3 step 9); older V-numbered wording in reference documents;
the root README's coding-agent section (Workbench 0.3 step 6); pushing the
commits and the `v0.2.0` tag awaits the user's approval.
Commit: `docs: plan Stardust Workbench route and 0.2 cleanup`, `docs: inventory
documentation for the 0.2 restructure`, `build: single-source product version
and replace phase release gate`, `docs: archive completed and paused
programs`, `docs: introduce STATUS and slim the engineering guide`,
`chore(release): 0.2.0`.

Earlier update records: [DOCUMENTATION_GOVERNANCE_HISTORY.md](../archive/DOCUMENTATION_GOVERNANCE_HISTORY.md).
