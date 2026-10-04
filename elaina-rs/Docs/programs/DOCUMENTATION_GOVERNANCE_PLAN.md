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

Status: in progress; steps 1-2 complete (2026-10-05). Route context:
[STARDUST_WORKBENCH_ROADMAP.md](./STARDUST_WORKBENCH_ROADMAP.md).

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

Changed: Pending implementation.
Verified: Pending implementation.
Real-run result: Pending implementation.
Startup sync result: Pending implementation.
Problems encountered: Pending implementation.
Remaining risks/follow-up: Pending implementation.
Commit: Pending implementation.

## Update Record: README Refresh And Main-Only Branch Cleanup (2026-09-26)

Status: documentation and branch cleanup verified; publication follows the commit.

Scope:

- Refresh the root and Rust workspace READMEs to describe the current PSD/Web
  Canvas companion, Lumos, Stardust, agent runtime, settings and speech surfaces.
- Repair stale documentation links and clarify reproducible development commands,
  working directories, local dependencies and deployment boundaries.
- Publish the completed documentation update and existing main history; remove
  local and origin side branches after checking that their work is retained.

Affected surfaces: `README.md`, `elaina-rs/README.md`, this planning record and
Git branch references. Preserve unrelated staged and unstaged work.

Path/OS compatibility check: use repository-relative documentation links and
commands; distinguish Windows native Git/worktree paths from WSL paths. Existing
Windows worktrees must not be pruned as missing merely because WSL cannot resolve
Windows absolute paths. Preserve worktree files and detached commits if needed.

Implementation steps:

1. Inspect current documentation, version evidence, recent commits and branches.
2. Update README entry points without changing runtime behavior or release markers.
3. Check Markdown targets, release documentation contracts and whitespace.
4. Commit only the documentation scope through the planning guard.
5. Verify side-branch ancestry or patch equivalence, preserve any unique history,
   publish main without force, and remove obsolete local/origin branches.

Verification: repository-local Markdown target and anchor audit;
`npm --prefix elaina-rs/Web run check:release-gate`; scoped `git diff --check`;
planning guard; final local and remote branch enumeration and main SHA comparison.

Real-run plan: not applicable; documentation and branch maintenance only.
Startup sync plan: not applicable; no executable is built or deployed.
Rollback/follow-up risks: concurrent changes in the shared checkout must remain
untouched. Do not delete unique history or an active worktree. Remote publication
requires the configured Git credential path; never expose credential contents.

Changed:

- Refreshed both READMEs for the PSD/Web Canvas renderer, current product tracks,
  settings/speech surfaces, reproducible dependency installation and explicit
  build/test working directories. Repaired the archived V5 link and added current
  status, V6/V7 and configuration entry points. Kept the release marker unchanged.
- Audited all 11 local side branches: all 13 commits outside main ancestry have
  equivalent patches on main (`git cherry` reports only `-` entries).
- Saved and verified `.git/branch-cleanup-20260926-205146.bundle` plus its JSON
  reference map before deletion. The incremental bundle requires the retained
  main history and can restore the old side-branch tips if needed.
- Detached the clean companion worktree at its original `45dbf15` commit, keeping
  its checkout and files intact, then deleted the 11 redundant branch names.
- Native Windows Git fetch pruned the already-deleted `origin/codex/v3-framework`
  tracking ref. Remote `ls-remote --heads origin` confirmed only main exists.

Verified:

- Markdown audit: 138 documents, 246 local links and 4 anchors referenced by the
  edited documents; zero missing targets or anchors.
- `npm --prefix elaina-rs/Web run check:release-gate`: passed.
- Scoped `git diff --check`: passed.
- Recovery bundle validation passed. Local branch enumeration contains only main;
  the retained secondary worktree is detached. Remote heads contain only main.
- Commit is restricted to the two READMEs and this planning record; the configured
  planning hook runs on that commit. Publish main with ordinary `git push`, then
  compare its SHA with origin/main and the remote main head.

Real-run result: not applicable; no functional change.
Startup sync result: not applicable; no executable was produced.
Problems encountered: WSL Git lacked HTTPS credentials; the existing native
Windows Git credential setup successfully fetched origin. Windows worktree paths
were inspected using native Git rather than pruning valid Windows checkouts.
Remaining risks/follow-up: unrelated working-tree edits are retained and excluded
from this documentation commit. Existing main commits are included in publication;
this documentation verification does not rerun their functional acceptance.

Commit: `docs: refresh project overview and development guide`.

## Update Record: Retired Documentation And Configuration (2026-09-24)

Status: complete.

Scope and evidence:

- Remove the unconsumed legacy `Config/app.yaml`, `Config/modes.yaml`, and
  `Config/routing.yaml`. Tracked-source searches find no application readers;
  the memory-performance plan already identifies routing/degradation as dead
  configuration. Preserve local `Config/setting.yaml`, `.env`, dialogue prompts,
  character assets, engine settings, and ongoing E5 work.
- Remove the empty legacy `Web/tailwind.config.js` only after confirming the
  maintained Vite/CSS entry points do not load it; compare built CSS with the
  existing artifact. Keep active Python tooling configuration in `pyproject.toml`.
- Move completed/retired renderer, Python-runner, SQLite, workspace-selection,
  service-boundary, TTS-contract and Windows-startup records into `archive/`.
  Preserve evidence, rebase relative links, and update inbound references.
- Archive the obsolete root Conda recovery snapshot. Provide current configuration
  ownership guidance and point readers to maintained engine setup/dependency
  entry points without reviving the deleted Python app or unused voice engines.
- Remove retired programs from the active status index and explicitly distinguish
  historical baseline results from current scoped verification.

Affected surfaces: tracked legacy configuration, Web build configuration, root
and workspace documentation, documentation indexes and this planning record.
No command/schema/runtime setting or persisted user-data migration is intended.
Paths remain repository-relative; no new platform-specific runtime paths.

Verification: repository-local Markdown target/link audit before and after moves;
retired-path/config-reader searches; `git diff --check`; planning guard; full
`npm --prefix Web run build`; CSS artifact comparison; current config-loader
executable tests and Debug build in the isolated clean checkout. Run the release
and configuration gates, then synchronize the accepted Debug artifact to the
repository-root Startup directory if rebuilt. Never use the OS login Startup.

Real-run method: executable loader regressions use temporary settings/VFS fixtures;
frontend gates execute production policy modules. No live settings, providers,
database, environments or models will be modified.

Rollback/risk: recover retired files through Git history; archived plans are
historical evidence, not current operating instructions. External scripts outside
this repository might still refer to unused files and require explicit migration.
Keep active plans with unfinished product work. Document all observed verification
limits and commit the completed cleanup before starting unrelated work.

Implementation refinement: the release gate currently requires the obsolete
literal `417 passed, 7 ignored` in the active README. Replace that count assertion
with a contract requiring the maintained test command and a link to the status
page's verification records. Keep historical test results in the dated status
section. Validate the gate with positive and negative fixture cases before the
full frontend rebuild. This avoids forcing future docs to repeat stale totals.

Results:

- Deleted the three unconsumed runtime YAML files and empty legacy Tailwind
  configuration. No application reader or build import refers to those paths.
  Active local settings, environment secrets, dialogue prompts and Python tooling
  configuration were retained.
- Archived nine historical records (eight completed/retired program records plus
  the obsolete Conda recovery snapshot), with archive banners and updated inbound
  links. Corrected the native renderer reactivation claim and removed its row from
  the active-program list. Kept open memory/performance work in `programs/` and
  recorded the unused degradation configuration's retirement explicitly.
- Added `Config/README.md` and linked it from maintained entry points. Corrected
  active TTS engine names, the stale V7 proposal-only status and undated test totals.
- The release gate now requires a maintained test command linked to verification
  records instead of requiring a frozen test count. One positive and three negative
  executable fixture cases passed against the actual gate assertion.

Verification and real-run results:

- Markdown target audit: 129 maintained/history/config documents and 218 local
  links, zero missing targets after archive/rebase. The baseline had 128 documents
  and 182 local links, also with zero missing targets. Archived source-code paths
  in historical prose remain evidence of the old tree, not current API links.
- Retired configuration-reader scan: zero code references across maintained
  tracked Rust/TypeScript/Python/JS/shell/JSON/TOML files. Active YAML settings and
  dialogue prompts retain their existing loaders.
- Full `npm --prefix Web run build`: passed, including release, configuration,
  model-catalog, speech and dependency-boundary gates. CSS SHA-256 before/after:
  `9A7DE566D598591A5AC2A42EE0BA9A2DACE55B9AE60B3AEB4BD66E09E0AE1D0C`.
  Output CSS and frontend asset names are unchanged after removing the unused file.
- `cargo test -p elaina-core --lib infra::loader::config -- --test-threads=1`:
  31 passed, covering temporary native/VFS settings, scoped updates and policy
  round trips. `cargo build -p elaina-tauri`: Debug passed.
- `git diff --check`, release gate and staged planning guard: passed.
- Logs: `%TEMP%/elaina-doc-config-cleanup-{web,config-tests,build}.log`.

Problems and limits:

- The first Web build exposed the stale release assertion requiring the old
  `417 passed, 7 ignored` text. Updated its contract and reran the full build.
- Vite retains existing mixed-import and bundle-size warnings. No live engine,
  production database, visual/audio acceptance or E5 integration was exercised;
  this change does not alter application Rust/TypeScript behavior.
- External scripts outside the tracked repository are not covered by the reader
  scan; Git history retains deleted configuration if an external consumer needs
  migration. Historical absolute paths in archived recovery notes are explicitly
  marked non-operational.

Startup sync:

- Debug only, 44,584,960 bytes. Source and repository Startup SHA-256 match:
  `4A46C7CD015A08FF8C7690750FF8FB0E5BCA1CF1AC534DCD35CDCCAA1D6C8AD7`.
- Frontend CSS/JS assets are unchanged. No OS login Startup directory was touched.
  The isolated build excludes the user's pre-existing uncommitted E5 changes.

Commit: `chore(docs): archive retired plans and remove unused configuration`.


## Update Record: Background-Silent Functional Verification

Status: complete.

Scope:

- Remove foreground desktop automation and Computer Use from the default
  repository verification workflow.
- Make background-silent executable tests the standard autonomous acceptance
  route for functional changes.
- Preserve strict evidence boundaries for behavior that is inherently visual,
  audible, interactive, or dependent on a live provider.

Affected surfaces:

- `Docs/ENGINEERING_GUIDE.md`
- `Docs/programs/DOCUMENTATION_GOVERNANCE_PLAN.md`

Path/OS compatibility check:

- The policy is platform-neutral and does not change production paths or
  runtime behavior.
- Background launch commands must still use the documented project root,
  runtime configuration, and platform path helpers.

Implementation steps:

1. Replace the desktop-interaction-oriented real-run standard with a
   background-silent functional verification standard.
2. Define the preferred evidence order: app-native harnesses, executable
   protocol tests, structured events/logs, exact-artifact lifecycle smoke, and
   persisted-state checks.
3. Prohibit routine autonomous invocation of foreground desktop automation.
4. Retain an explicit exception for user-requested visual or interactive
   acceptance and forbid inferring those results from background evidence.

Verification:

- Run the maintained release documentation gate.
- Run `git diff --check`.
- Confirm the active engineering guide contains no instruction to invoke
  Computer Use or routine desktop automation.

Real-run plan:

- Not applicable; this is a documentation-only policy update.

Startup sync plan:

- Not applicable; no application artifact changes.

Rollback/follow-up risks:

- Background evidence cannot prove pixel layout, perceived audio, or
  interaction ergonomics. Those behaviors must remain explicitly unverified
  unless the user requests and observes a dedicated foreground acceptance
  pass.
- Existing historical result records may mention prior automation attempts;
  they are evidence history, not current authorization or workflow policy.

Changed:

- Replaced the desktop-oriented real-run standard with a background-silent
  functional verification standard.
- Made app-native harnesses, executable protocol tests, structured events and
  logs, persisted-state checks, and hidden exact-artifact lifecycle smoke the
  default evidence routes.
- Prohibited routine repository-agent invocation of Computer Use and equivalent
  foreground desktop-control automation.
- Kept user-requested visual or interactive acceptance as an explicit,
  separately reported exception.

Verified:

- `npm --prefix Web run check:release-gate`: passed.
- `node scripts/check-planning-record.mjs`: passed.
- `git diff --check`: passed with line-ending conversion warnings only.
- Active-guide search found no instruction to invoke Computer Use, desktop
  automation, direct interaction, or manual visual verification.

Real-run result:

- Not applicable; this was a documentation-only policy update.

Startup sync result:

- Not applicable; no application artifact changed.

Problems encountered:

- Active program history contains prior Computer Use evidence and old blocked
  attempts. The new guide explicitly classifies those entries as historical
  evidence rather than current authorization, avoiding destructive history
  rewrites.

Remaining risks/follow-up:

- Background verification cannot establish visual polish, perceived audio, or
  interaction ergonomics. Those claims remain unavailable unless the user
  explicitly requests a separate foreground acceptance pass.

Commit: `docs: default verification to background silent tests`.

## Update Record: Tool-Independent Desktop Acceptance

Scope:

- Remove Computer Use as a required or blocking dependency in repository
  verification policy.
- Preserve the requirement for executable, observable functional evidence.
- Close the companion response plan using its completed automated behavior
  matrix, rebuilt artifacts, and release startup smoke without claiming live
  provider audio that was not observed.

Affected surfaces:

- `Docs/ENGINEERING_GUIDE.md`
- `Docs/programs/COMPANION_RESPONSE_PRESENTATION_AND_SPEECH_RELIABILITY_PLAN.md`
- `Docs/programs/DOCUMENTATION_GOVERNANCE_PLAN.md`

Path/OS compatibility check:

- No production path handling or OS-specific runtime behavior changes.
- The replacement policy is tool-independent and applies on every supported
  desktop platform.

Implementation steps:

1. Replace the Computer Use-specific desktop standard with a tool-independent
   real-run evidence standard.
2. Define acceptable evidence combinations and retain explicit limits on what
   may be claimed.
3. Remove Computer Use as a blocker from the companion response plan and
   distinguish completed shared response behavior from live provider-audio
   acceptance owned by the TTS plan.
4. Synchronize the already-built and verified companion artifacts to the
   repository Startup directory after the revised acceptance gate passes.

Verification:

- Repository-local Markdown link check.
- `npm --prefix elaina-rs/Web run check:release-gate`.
- `git diff --check`.
- SHA-256 comparison between built and Startup debug/release executables.

Real-run plan:

- Use the already-recorded release startup smoke and executable behavior
  matrices. Do not require or retry Computer Use.

Startup sync plan:

- Synchronize the previously rebuilt and startup-smoked debug/release artifacts
  after this policy update removes the only remaining companion-plan blocker.

Rollback/follow-up risks:

- Tool-independent acceptance can become too permissive if evidence is vague.
  Every result record must name the scenario, command or interaction method,
  observed result, and any behavior that remains unverified.
- Live provider audio must remain explicitly unverified when providers are
  offline; it is not inferred from tests or process startup.

Result:

- Replaced the desktop verification standard with a tool-independent functional
  evidence policy. A missing or failed interaction plugin is no longer a
  repository acceptance blocker.
- Closed the shared companion response-presentation plan using its recorded
  executable behavior matrices, rebuilt debug/release artifacts, and release
  startup lifecycle smoke. Live-provider audio remains explicitly unverified
  under the active TTS plan.
- Repository-local Markdown link check passed for 70 Markdown files.
- `npm --prefix elaina-rs/Web run check:release-gate` passed.
- `git diff --check` passed with existing line-ending conversion notices.
- Startup synchronization completed and SHA-256 hashes match the built
  artifacts:
  - release:
    `929A39DB05FDC37F5EE3437480FC4B7F5A011A8B7E0BC5F8ACB79E8EBA5001BD`
  - debug:
    `D6CE18909DD0E97692B017440445843CD3434A02F1699FD2D51DC46C52E6C51C`
- No production code changed. The previously recorded release startup smoke is
  the exact-artifact lifecycle evidence for this policy update.

Problems:

- The unavailable desktop automation plugin is intentionally not retried
  because the revised policy does not require it.

Remaining risks:

- Live-provider audible-speech behavior remains unverified while the required
  providers are offline and must be accepted through the active TTS plan.

Commit: `docs: make desktop acceptance tool-independent`

## Update Record: Agent Docs And Planning Guard

Scope:

- Add repository-level instructions so coding agents must read the engineering
  docs and update a planning record before editing governed files.
- Add a local pre-commit guard that rejects governed changes unless a planning
  record is staged in the same commit.

Affected surfaces:

- `AGENTS.md`
- `.gitattributes`
- `.githooks/pre-commit`
- `elaina-rs/scripts/check-planning-record.mjs`
- `Docs/ENGINEERING_GUIDE.md`
- `Docs/programs/DOCUMENTATION_GOVERNANCE_PLAN.md`

Path/OS compatibility check:

- The guard derives the Git root through `git rev-parse --show-toplevel`.
- The hook calls the script through a repository-relative path and uses `node`
  from `PATH`.
- No production app path handling or OS-specific runtime behavior changes.

Implementation steps:

1. Add a top-level `AGENTS.md` that requires docs-first and plan-first work for
   future agent edits.
2. Add a Node-based staged-file checker that detects governed changes and
   requires a staged planning record.
3. Add a versioned Git pre-commit hook that invokes the checker.
4. Configure this local checkout to use the versioned hook path.

Verification:

- Run the planning-record checker directly.
- Run the pre-commit hook directly.
- Run a temporary-index negative check to verify governed changes without a
  planning record fail.
- Run `npm --prefix elaina-rs/Web run check:release-gate`.

Real-run plan:

- Not applicable; this is documentation/process tooling, not app runtime
  behavior.

Startup sync plan:

- Not applicable; no Tauri build is planned for this process-tooling update.

Rollback/follow-up risks:

- The guard is commit-time enforcement; it cannot prove docs were read before
  edits, so `AGENTS.md` remains the pre-edit instruction layer.
- Very small commits will still need a concise planning/result record.
- Contributors must have Node available for the local hook.

Result:

- Added top-level `AGENTS.md` with docs-first and plan-first instructions for
  future coding agents.
- Added `.gitattributes` entries to keep the versioned hook and local `.mjs`
  process scripts on LF line endings.
- Added `.githooks/pre-commit` and
  `elaina-rs/scripts/check-planning-record.mjs`.
- Updated `ENGINEERING_GUIDE.md` with the local planning guard instructions.
- Configured this checkout with `git config core.hooksPath .githooks`.
- `node elaina-rs/scripts/check-planning-record.mjs` passed with no staged
  changes.
- `sh .githooks/pre-commit` passed with no staged changes.
- A temporary-index negative check with only `AGENTS.md` staged failed as
  expected because no planning record was staged.
- `git diff --cached --check` passed.
- `node elaina-rs/scripts/check-planning-record.mjs` passed with the real
  staged change set.
- `sh .githooks/pre-commit` passed with the real staged change set.
- `npm --prefix elaina-rs/Web run check:release-gate` passed.
- Real-run result: not applicable; this was documentation/process tooling.
- Startup sync result: not applicable; no Tauri build was produced.
- Remaining risk: the hook enforces plan records at commit time; agents still
  rely on `AGENTS.md` and the engineering guide for the pre-edit reading step.
- Commit: `chore: enforce planning records for governed changes`.

## Update Record: Startup Build Sync Rule

Scope:

- Add a mandatory post-build rule so verified Windows Tauri `.exe` artifacts are
  synchronized to the configured Startup launch location.

Affected surfaces:

- `Docs/ENGINEERING_GUIDE.md`

Path/OS compatibility check:

- The rule explicitly forbids hard-coded user profile paths.
- The rule requires platform path helpers or a documented deployment script for
  Windows Startup resolution.
- Linux and macOS must use equivalent autostart/launch entries or record the
  feature as `unsupported` or `degraded`.

Implementation steps:

1. Add the Startup sync rule to the mandatory change protocol.
2. Add Startup sync to the default workflow and functional verification gate.
3. Add `Startup sync plan` and `Startup sync result` to planning/result
   templates.

Verification:

- `npm --prefix Web run check:release-gate`.

Real-run plan:

- Not applicable; this is a documentation-only update.

Startup sync plan:

- Not applicable; this update does not produce a new application build.

Rollback/follow-up risks:

- Future build scripts must implement the rule through platform-aware helpers
  rather than copying to a hard-coded Windows path.
- The current rule records the requirement; script automation may still need a
  separate implementation pass if no existing deployment script covers Startup
  synchronization.

Result:

- `ENGINEERING_GUIDE.md` now requires successful Windows Tauri builds to sync
  the verified `.exe` to the configured Startup launch location through
  platform-aware path resolution.
- Planning/result templates now include Startup sync plan/result fields.
- `npm --prefix Web run check:release-gate` passed.
- Real-run result: not applicable; this was a documentation-only update.
- Startup sync result: not applicable; this update did not produce a new
  application build.

## Update Record: Mandatory Change Protocol Audit

Scope:

- Strengthen `ENGINEERING_GUIDE.md` so the pre-change protocol is enforceable,
  not merely advisory.

Affected surfaces:

- `Docs/ENGINEERING_GUIDE.md`
- `Docs/README.md`
- `elaina-rs/README.md`

Path/OS compatibility check:

- No production path or OS behavior changed.
- Documentation now requires portable path helpers and explicit OS
  compatibility entries before future code changes.

Implementation steps:

1. Audit the existing mandatory protocol wording.
2. Replace advisory commit wording with mandatory language.
3. Define where planning records live.
4. Define minimum planning and result record templates.
5. Define real-run evidence requirements for functional updates.

Verification:

- Maintained Markdown local link check.
- `npm run check:release-gate`.

Real-run plan:

- Not applicable; this is a documentation-only update.

Rollback/follow-up risks:

- The rules are intentionally stricter and may slow very small fixes.
- Future work should keep planning records concise so the process does not
  become paperwork instead of engineering control.

Result:

- `ENGINEERING_GUIDE.md` now defines planning record locations, minimum
  planning/result templates, mandatory commit wording, and real-run evidence
  requirements.
- `Docs/README.md` and `elaina-rs/README.md` point documentation-system changes
  to this governance plan.
- Maintained Markdown local link check passed.
- `npm run check:release-gate` passed.
- Real-run result: not applicable; this was a documentation-only update.
- Remaining risk: the protocol is strict. Future updates must keep planning
  records concise so the process controls engineering risk without becoming
  ceremony.

### 2026-06-11: Deployment Rule

Added to `ENGINEERING_GUIDE.md` Build Constraints section: after every plan execution,
build both debug and release Tauri binaries and copy them to `startup/` at the project
root. This ensures the launcher (`启动Rust版本.bat`, `魔女の工房.bat`) runs the latest
build. Previously this step was implicit and easy to forget, causing stale binaries.

## Update Record: 2026-06-11 Program Archive Sweep

Scope:

- Separate active execution routes from completed one-off repair records.
- Preserve the existing long-form architecture status as historical evidence.
- Replace the current status page with a concise, verifiable snapshot.
- Refresh archive and entry-point indexes.
- Synchronize the release documentation test-count contract with the latest
  verified core test baseline.

Affected surfaces:

- `Docs/README.md`
- `Docs/OBJECT_ARCHITECTURE_STATUS.md`
- `Docs/PRERELEASE_CHECKLIST.md`
- `Docs/programs/*.md`
- `Docs/archive/*.md`
- `Web/scripts/check-release-gate.mjs`
- `README.md`

Path/OS compatibility check:

- Documentation paths remain repository-relative.
- No runtime path, deployment behavior, or platform capability changes.
- Archived links must continue to resolve on Windows and POSIX checkouts.

Implementation steps:

1. Keep programs with unimplemented work, blocked acceptance, or durable
   product/platform scope under `Docs/programs/`.
2. Move completed, superseded, or one-off repair records to `Docs/archive/`.
3. Move the long-form architecture status into the archive and write a concise
   current status page.
4. Update inbound links and the archive/entry-point indexes.
5. Update the release-gate documentation baseline from the stale 303-test
   snapshot to the verified 389-test snapshot.

Verification:

- Run a repository-local Markdown link check.
- Run `npm run check:release-gate`.
- Run `npm run build`.
- Run `git diff --check`.

Real-run plan:

- Not applicable; this update changes documentation and its consistency gate,
  not application runtime behavior.

Startup sync plan:

- Not applicable; no Tauri executable is produced by this update.

Rollback/follow-up risks:

- A plan with hidden unfinished work could be archived prematurely. Preserve
  records with explicit pending implementation, blocked real-run acceptance,
  or long-horizon product work.
- Historical links may break after moves. Verify every local Markdown target
  after updating references.

Result:

- Moved 19 completed or superseded one-off repair plans from `programs/` to
  `archive/`.
- Reduced the active program set to 13 records with explicit remaining work or
  durable product/platform scope.
- Preserved the previous 764-line architecture chronology as
  `archive/OBJECT_ARCHITECTURE_STATUS_HISTORY.md`.
- Replaced the current architecture status with a 121-line release snapshot
  covering the verified baseline, active programs, current risks, and durable
  architecture summary.
- Rebuilt `archive/README.md` as a categorized index and linked the active
  program index from `Docs/README.md`.
- Updated moved-document references and repaired repository-relative links in
  the archived status and repair records.
- Updated the release documentation baseline from 303 passed / 6 ignored to
  389 passed / 7 ignored in `README.md`, the current status, and the release
  gate.
- Added an archive-lifecycle item to `PRERELEASE_CHECKLIST.md`.
- Markdown local link check: passed.
- `npm run check:release-gate`: passed.
- `npm run build`: passed, including protocol, window-shell, speech lifecycle,
  release, Linux compatibility, core-boundary, TypeScript, and Vite checks.
- `git diff --check`: passed.
- Real-run result: not applicable; no runtime behavior changed.
- Startup sync result: not applicable; no Tauri artifact was produced.
- Remaining risk: the existing approximately 722 KB frontend chunk warning
  remains unchanged.
- Commit: `docs: archive completed plans and refresh project status`.
