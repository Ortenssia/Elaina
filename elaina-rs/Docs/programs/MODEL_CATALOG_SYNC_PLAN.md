# Model Catalog Sync Plan

## Purpose

Make one model list the single source of truth for both settings surfaces:

- `魔力源泉` (Providers tab): endpoint, key, and per-provider "获取模型列表".
- `思考回路` (Models tab): per-route binding of `reason_primary`,
  `reason_backup`, `vision_primary`, `asr_primary`, `tts_primary`.

Today a model list fetched in `魔力源泉` is not durably visible in
`思考回路`, and refreshing models requires leaving the tab that needs them.
This plan moves the model list into a backend-owned, persisted catalog and
gives `思考回路` its own sync affordances.

## Current Diagnosis

Evidence gathered from source inspection:

1. **Fetched models are ephemeral UI state.**
   `Web/src/Service/settings/modelSettings.ts:89` holds
   `fetchedModels` in `useState`. `handleFetchModels`
   (`modelSettings.ts:242`) writes only into that React state. Nothing is
   persisted, so every app restart falls back to hard-coded presets.

2. **Two independent controller instances exist.**
   `Web/src/App.tsx:253` (main window) and `Web/src/App.tsx:585` (settings
   window) each call `useSettingsController`. They do not share
   `fetchedModels`, so a refresh performed in one window is invisible to the
   other.

3. **No refresh entry point in `思考回路`.**
   The models branch of `UI/Settings/SettingsTabGeneral.tsx:615` renders route
   cards only. The single "获取模型列表" button lives in the providers branch
   (`SettingsTabGeneral.tsx:872`). The workflow is: switch tab, fetch per
   provider, switch back, select.

4. **Capability filtering silently drops new models.**
   `isVisionCapableModel` (`modelSettings.ts:44`) and `isAsrCapableModel`
   (`modelSettings.ts:57`) match hard-coded model-name prefixes and are applied
   in `routeModelOptions` (`modelSettings.ts:233`). A newly released model whose
   name does not match the hard-coded list is hidden from the vision and ASR
   dropdowns even after a successful fetch. This is the most likely reason a
   refreshed list "did not update" in `思考回路`.

5. **Presets are stale and name-keyed.**
   `MODEL_PRESETS` (`modelSettings.ts:20`) hard-codes vendor lists, resolved by
   provider display name through `MODEL_PRESET_ALIASES`. A renamed or custom
   provider gets no presets at all, and new upstream releases never appear.

6. **The model field is a closed `<select>`.**
   `RouteCard` (`SettingsTabGeneral.tsx:284`) renders a `<select>` over
   `modelOptions`. If a model is missing from the list, the user cannot type it.

7. **Backend fetch is stateless.**
   `crates/tauri/src/lib.rs:291` `fetch_models_from_provider` performs one HTTP
   `GET {base_url}/models`, returns bare `Vec<String>`, and persists nothing.
   It also discards any capability metadata a provider returns.

8. **Startup never refreshes provider models.**
   `Web/src/Service/useSettingsController.ts` reloads config, TTS catalog, and
   capabilities when settings open (effect around line 245), but never triggers
   a provider `/models` refresh.

## Scope

- Introduce a persisted, backend-owned model catalog keyed by provider.
- Give `思考回路` its own per-route and global refresh controls plus sync
  status (timestamp, count, degraded reason).
- Replace silent capability filtering with visible capability hints.
- Allow manual model entry so a missing model is never a dead end.
- Keep last-known-good models when a refresh fails or the machine is offline.

Out of scope for this update:

- Changing provider CRUD, key storage, or `setting.yaml` route schema.
- TTS engine activation flow; TTS catalog stays on its existing path.
- Automatic model selection or cost/quality ranking.
- Any change to dialogue, memory, or Lumos behavior.

## Affected Surfaces

- `crates/core/src/infra/providers/model_catalog.rs` (new store).
- `crates/core/src/infra/providers/mod.rs` (module export).
- `crates/tauri/src/lib.rs` (commands: read, refresh one, refresh all;
  keep `fetch_models_from_provider` until the frontend switch lands).
- `Web/src/Service/commandBus.ts` (new command wrappers).
- `Web/src/Service/settings/modelSettings.ts` (becomes a catalog adapter;
  drops `fetchedModels` as source of truth; capability filter becomes a hint).
- `Web/src/UI/Settings/SettingsTabGeneral.tsx` (models branch gains sync
  controls; providers card shows count/last-sync; model field becomes
  editable).
- `Web/src/Service/settings/settingsSectionTypes.ts` if section action types
  change.
- `Docs/reference/BACKEND_PROTOCOL.md` section 12: register the
  `model_catalog` read scope.
- `Data/Runtime/model_catalog.json` (new persisted artifact; runtime data, not
  source-controlled content).

## Path/OS Compatibility Check

- No hard-coded paths. The catalog path is derived from the same project-root
  helper used by `crates/core/src/runtime/mod.rs:158` for
  `Data/Runtime/rp_sessions.json`, producing
  `<project_root>/Data/Runtime/model_catalog.json`.
- No drive letters, usernames, or OS-specific separators in production code.
- Network reachability must be reported explicitly: `never`, `ok`, `stale`, or
  `error` with a reason. Never assume a provider is reachable because the
  platform is Windows.
- Refresh runs in the background with the existing 10-second timeout and a
  small concurrency limit; it must never block window creation or first paint.
- Offline behavior is degraded, not broken: keep last-known-good models and
  surface the reason.
- Successful Windows Tauri builds must sync the verified `.exe` to the
  repository-root `Startup` deployment directory through the documented
  deployment script. Never deploy through the Windows shell login Startup
  folder.

## Target Architecture

```
Provider /models  ──►  refresh_provider_models (core store)
                              │  merge + persist
                              ▼
                  Data/Runtime/model_catalog.json
                              │  read snapshot
              ┌───────────────┴────────────────┐
              ▼                                ▼
        魔力源泉 tab                       思考回路 tab
   (per-provider sync)              (per-route sync + status)
```

Catalog shape (`version: "model-catalog-v1"`):

```json
{
  "version": "model-catalog-v1",
  "providers": {
    "MultimodelAPI": {
      "host": "dashscope.aliyuncs.com",
      "status": "ok",
      "fetched_at": "2026-09-20T11:40:00Z",
      "last_error": null,
      "models": [
        {
          "id": "qwen3.7-max-2026-06-08",
          "source": "live",
          "capabilities": ["dialogue", "vision"],
          "confidence": "inferred",
          "first_seen_at": "2026-09-20T11:40:00Z",
          "last_seen_at": "2026-09-20T11:40:00Z"
        }
      ]
    }
  }
}
```

Rules:

- Merge is a union. A failed refresh never deletes models; it sets
  `status = "stale"` and records `last_error`.
- `source` is `live`, `preset`, or `manual`. Presets seed only when a provider
  has no live data.
- Capability classification lives in exactly one module. Unknown capability is
  `unknown`, never a hidden model.
- The file stores model ids and host only. API keys are never written.
- Provider rename/delete prunes or moves the matching catalog entry, mirroring
  `renameProvider` / `deleteProvider` in
  `Service/settings/providerSettings.ts`.

## Implementation Steps

### Phase A — Unblock the workflow (frontend, low risk)

1. Add sync controls to the models branch of `SettingsTabGeneral.tsx`:
   a per-route "同步" button and a "全部同步" button, plus a status line with
   model count and last-sync time.
2. Replace the hard capability filters in `routeModelOptions` with hints:
   keep every fetched model in the list and mark suspected mismatches
   (for example "⚠ 可能不支持视觉") instead of hiding them.
3. Convert the model field in `RouteCard` from a closed `<select>` to an
   editable combobox (input + datalist) so any model id can be typed.
4. Surface refresh failures in the models tab, not only as a toast in the
   providers tab.

### Phase B — Backend-owned persisted catalog

1. Add `infra/providers/model_catalog.rs`: load, merge, persist, prune, and
   status reporting behind a small store.
2. Add commands in `crates/tauri/src/lib.rs`:
   - `get_model_catalog`
   - `refresh_provider_models(provider)`
   - `refresh_all_provider_models`
3. Extend the `/models` fetch to keep optional capability hints returned by
   the provider and to reuse the existing 10-second timeout.
4. Switch `modelSettings.ts` to read the catalog snapshot and call the refresh
   commands; remove `fetchedModels` as a source of truth.
5. Background refresh on startup and when settings open: skip providers
   missing `base_url` or `api_key`, refresh at most every 24 hours, run with a
   concurrency limit, and never block the UI.
6. Register the `model_catalog` scope in `BACKEND_PROTOCOL.md` section 12.

### Phase C — Capability rules and cleanup

1. Move capability inference into one vendor/regex rule table in core, with
   `declared` / `inferred` / `unknown` confidence.
2. Demote `MODEL_PRESETS` to an offline seed and delete vendor lists that the
   live catalog covers.
3. Retire `fetch_models_from_provider` once no caller remains.
4. Re-run the settings acceptance matrix in
   `archive/SETTINGS_PRODUCTIZATION_EXECUTION_PLAN.md`.

## Implementation Status (2026-09-20)

Phases A, B, and C landed in one update.

- **Phase A**: `思考回路` has a catalog summary bar with `全部同步`, per-route
  `同步` buttons, and a per-model capability warning. The model field is an
  editable combobox (`input` + `datalist`) that records an unknown id as a
  manual catalog entry.
- **Phase B**: `crates/core/src/infra/providers/model_catalog.rs` owns load,
  merge, persist, prune, status, and capability classification. Persisted at
  `<project_root>/Data/Runtime/model_catalog.json`. The settings surface is
  `settings_read { scope: "model_catalog" }` plus the write actions documented
  in `Docs/reference/BACKEND_PROTOCOL.md` §12.1. Startup refresh runs in the
  background with a 24-hour window and a 10-minute retry floor after failure.
- **Phase C**: capability rules live in one backend table
  (`CAPABILITY_RULES`). `MODEL_PRESETS` is demoted to an offline seed pushed
  through `seed_provider_presets`. The obsolete
  `fetch_models_from_provider` Tauri command and its frontend wrapper are
  removed. `check-media-provider-routing.mjs` now asserts the new contract
  (canonical capability ids, route-to-capability map, backend-owned rule table)
  instead of the old hard-coded name prefixes.

Deliberate deviation from the original plan: capability is **ordering plus a
visible warning**, not a hard filter. A model whose capability is inferred as
missing stays selectable so a new upstream release can never be silently
unreachable. This is what `check-media-provider-routing.mjs` now enforces.

## Verification

| Touch area | Gate |
|---|---|
| Core store | `cargo check --workspace` plus new `cargo test -p elaina-core` merge/prune/classify tests |
| Frontend | `npm --prefix elaina-rs/Web run build` |
| Protocol scope change | `npm --prefix elaina-rs/Web run check:release-gate` |
| Functional | Debug build, background launch, persisted-state assertions below |

Executable assertions to add or run:

1. Catalog persistence: after a refresh, `Data/Runtime/model_catalog.json`
   exists and contains the fetched ids.
2. Restart survival: restart the app, open `思考回路`, and confirm the same
   models are listed without a manual fetch.
3. Degraded path: refresh with an unreachable base URL; previous models remain
   and `status` is `stale` with a recorded reason.
4. Capability visibility: a model id that matches no capability rule still
   appears in the vision and ASR lists with a warning.
5. Cross-window consistency: refresh in one window, confirm the other window
   shows the same list.

## Real-run Plan

1. Build the frontend and the debug Tauri binary.
2. Launch the debug binary hidden in the background from the project root.
3. Drive the settings surface through its executable contract: call the
   catalog commands, assert the persisted file, then restart and re-read.
4. Use a local mock server that serves `/models` with a deliberately unknown
   model id to prove propagation, persistence, and the capability warning
   without depending on a live vendor.
5. Capture command output, persisted JSON, and status transitions as evidence.
   Do not claim visual or ergonomic quality from background evidence; mark UI
   appearance as unverified unless a separate foreground pass is requested.

## Startup Sync Plan

After a successful Windows debug build, copy the verified binary to the
repository-root `Startup` directory through the documented deployment script
or project path, and record the result. No OS autostart folder is touched.

## Rollback / Follow-up Risks

- **Startup network calls**: a hung `/models` request could delay first paint.
  Mitigation: bounded timeout, concurrency limit, background task, and
  last-known-good data. Rollback: disable auto-refresh behind the existing
  manual buttons without touching persistence.
- **Catalog file corruption**: treat like `scheduler_state.json` handling —
  preserve the corrupt file beside a `.corrupt.<ts>` copy and start from
  presets rather than crashing.
- **Key leakage**: the catalog must never contain `api_key`; only host and
  model ids.
- **Provider rename drift**: renaming must move catalog entries, otherwise a
  refreshed list appears to disappear.
- **Preset removal risk**: removing `MODEL_PRESETS` too early removes the
  offline fallback. Only remove after the catalog covers those vendors.
- **Multi-window divergence**: fixed by the backend catalog, but until Phase B
  lands the two windows still hold independent state.

## Result Record

```text
Changed:
- crates/core/src/infra/providers/model_catalog.rs (new): persisted catalog
  store, live/preset/manual merge, last-known-good retention, capability rule
  table, `/models` fetch and payload normalizer.
- crates/core/src/infra/providers/mod.rs, crates/core/src/runtime/mod.rs:
  module export and `AppRuntime.model_catalog` wired to
  `<project_root>/Data/Runtime/model_catalog.json`.
- crates/core/src/runtime/settings/model_catalog.rs (new): `model_catalog`
  read scope and the six write actions; bounded parallel refresh; startup
  refresh target selection.
- crates/core/src/runtime/settings/{mod.rs,read.rs,write.rs},
  crates/core/src/runtime/helpers.rs: dispatch wiring and `payload_string_list`.
- crates/core/src/bin/model_catalog_smoke.rs (new): protocol smoke.
- crates/tauri/src/lib.rs: startup background refresh; obsolete
  `fetch_models_from_provider` command removed.
- Web/src/Service/commandBus.ts: catalog types plus seven catalog methods;
  `fetchModelsFromProvider` removed.
- Web/src/Service/settings/modelSettings.ts: catalog adapter, offline preset
  seeding, capability ordering and warnings, sync actions, TTS catalog kept.
- Web/src/Service/settings/{settingsSectionTypes.ts,providerSettings.ts},
  Web/src/Service/useSettingsController.ts, Web/src/UI/SettingsPanel.tsx:
  section contract, provider delete/rename catalog pruning, TTS catalog rename.
- Web/src/UI/Settings/SettingsTabGeneral.tsx: catalog summary bar with
  `全部同步`, per-route `同步`, editable model combobox, capability warning,
  provider card status/count/last-sync and failure detail.
- Web/scripts/check-media-provider-routing.mjs: gate now asserts the
  capability contract and the backend-owned rule table.
- Docs/reference/BACKEND_PROTOCOL.md §12.1, Docs/OBJECT_ARCHITECTURE_STATUS.md.

Verified:
- `cargo check --workspace` clean.
- `cargo test -p elaina-core --lib providers::model_catalog` 16/16 passed,
  including a real local HTTP `/models` fetch that reaches the catalog with an
  unknown model id and a 401 error path.
- `npm --prefix elaina-rs/Web run build` clean, including `check:protocol`,
  `check:release-gate`, `check:core-boundaries`, `check:settings-boundary`, and
  `check:media-routing`.
- `cargo build -p elaina-tauri` succeeded; `Web/dist` contains the new UI
  strings and the `model_catalog` scope.
- Full `cargo test -p elaina-core --lib` run: 972 passed, 27 failed. All 27
  failures are `ELAINA_DATABASE_URL is required for PostgreSQL repository
  tests`, an environment limitation unrelated to this change.

Real-run result:
- `ELAINA_ALLOW_LIVE_STATE_SMOKE=1 model_catalog_smoke` passed 6/6 checks
  against the live project root: read scope shape, manual model recorded,
  flushed to `Data/Runtime/model_catalog.json`, visible through the read scope,
  unknown provider reported `error` without failing the command, and the smoke
  entry cleaned up. Evidence:
  `Data/Runtime/model_catalog_smoke_20260920_121542.json`.
- Live desktop restart persistence and the visual combobox/warning presentation
  were not verified in a foreground session and remain unverified.

Startup sync result:
- `elaina-rs/target/debug/elaina-tauri.exe` copied to
  `Startup/elaina-tauri-debug.exe` (44,266,496 bytes).

Problems encountered:
- The first Tauri build attempt was blocked by the sandbox on a build-script
  binary; the rebuild outside the sandbox succeeded.
- A background launch inside the sandbox could not write
  `Data/Runtime/rp_sessions.json` (os error 5) and spawned no WebView2 child
  processes, so it is usable for protocol evidence but not for renderer
  memory evidence.

Remaining risks/follow-up:
- `Data/Runtime/model_catalog.json` has no corrupt-file quarantine path yet;
  the store falls back to an empty catalog and logs a warning.
- Presets are seeded per provider from the frontend, so a provider that is only
  ever used from a non-UI client gets no offline seed.
- The catalog file stores the provider host; a user who treats provider hosts
  as sensitive should know this file exists.
- Cross-window consistency now follows from the shared backend catalog, but no
  automated test asserts it yet.

Commit:
- `fe19ebc` feat(settings): share one persisted provider model catalog.
```

## Quality Review Round 3: Failure Retry Timing (2026-09-24)

This program is reopened for the failure cooldown defect found during the second
quality review. Implementation and verification use an isolated checkout of the
completed second-round commit; unrelated local E5 and character changes stay in
the main checkout.

### Plan

- Scope: make the ten-minute background retry floor start at the most recent
  failed refresh, including a first failure and a failure after old cached data.
  Preserve the last successful `fetched_at`, inventory, and explicit user refresh.
- Affected surfaces: the core model catalog store, its persisted provider record,
  and deterministic timing/persistence/HTTP tests. Runtime target selection already
  checks source identity before freshness, so a changed connection remains due.
- Compatibility: add an optional `last_failed_at` timestamp to version-1 provider
  records with a serde default. It is also an additive optional field in catalog
  JSON responses; existing clients use the existing status, error, and successful
  fetch fields. Old records without this field remain readable and failed entries
  are immediately eligible for one retry. Success and source changes clear the
  timestamp; rename retains it. Invalid or future timestamps permit recovery.
- Path/OS compatibility: no new paths, dependencies, platform assumptions, or
  secrets in persisted records; use the existing portable store and temp fixtures.
- Implementation steps: reproduce the missing cooldown, persist failure time in
  the same atomic mutation as the failure state, isolate the clock-dependent
  freshness decision, then test exact boundaries and lifecycle behavior.
- Verification: focused model-catalog Rust tests; `cargo check --workspace`;
  `cargo clippy --workspace --all-targets`; focused `rustfmt --check`;
  `check:model-catalog`, `check:core-boundaries`, `check:protocol`, and
  `check:release-gate` under `Web`.
- Real-run plan: build the Windows debug Tauri executable, then run the executable
  catalog tests against temporary persisted files and loopback HTTP servers.
  Use injected timestamps for the ten-minute and 24-hour boundaries, without
  waiting in real time or changing live provider state.
- Startup sync plan: copy the verified debug executable to the main repository's
  `Startup/elaina-tauri-debug.exe` and compare SHA-256 hashes. Release is unchanged.
- Rollback/follow-up risks: revert this completed commit to roll back; old readers
  ignore the additional timestamp. This change does not introduce periodic retry
  scheduling or coalesce concurrent explicit refresh requests. Live-provider and
  foreground presentation quality are outside the background timing checks.

### Results

Changed:
- Persist `last_failed_at` atomically with failure status and error. Background
  eligibility uses this timestamp for `error`/`stale`, and uses `fetched_at` only
  for successful inventories. Missing, invalid, and future timestamps permit
  recovery; a new failure starts a new cooldown.
- Successful refresh and connection replacement clear the failure timestamp;
  manual edits and rename preserve it. Explicit HTTP refresh bypasses background
  cooldown as before. Superseded responses cannot change the current record.
- Added six regression tests and strengthened existing failure, race, and timing
  assertions. The clock-dependent decision is now independently testable without
  sleeping or changing the system clock.

Verified:
- Before the production fix, the focused suite had 24 passes and three expected
  failures: first failure, failure with an old successful inventory, and reopen
  after failure. All three incorrectly remained immediately due for refresh.
- `cargo build -p elaina-tauri`: Windows debug build passed.
- After the build, `cargo test -p elaina-core --lib
  infra::providers::model_catalog::tests -- --test-threads=1`: 32 passed, zero
  failures, in 2.56 seconds. Includes exact 599.999/600-second boundaries, the
  24-hour success TTL, legacy-file migration, repeated failure, rename, credential
  change, clock anomalies, disk reopen, and explicit recovery over loopback HTTP.
- `cargo check --workspace` and `cargo clippy --workspace --all-targets
  --message-format=short`: passed without lint allowances. Clippy retains existing
  warnings (122 core-library, 168 core-test including duplicates, eight shell
  warnings); no warning references the changed model catalog file.
- `rustfmt --edition 2021 --check
  crates/core/src/infra/providers/model_catalog.rs` and `git diff --check`: passed.
- `npm --prefix Web run check:model-catalog`, `check:core-boundaries`,
  `check:protocol`, and `check:release-gate`: all passed.

Real-run result:
- The rebuilt Windows test executable exercised actual temporary catalog writes,
  close/reopen persistence, and a local HTTP 503 followed immediately by HTTP 200.
  A restarted store retained the cooldown, while an explicit refresh recovered
  and persisted the successful inventory with the failure timestamp cleared.
- Evidence logs are `%TEMP%/elaina-catalog-round3-{baseline,build,tests,check,clippy}.log`.
  No live provider requests, database access, or foreground UI interaction were
  used. Frontend code and assets did not change.

Startup sync result:
- Copied the verified debug build to the main repository's
  `Startup/elaina-tauri-debug.exe` (44,502,016 bytes).
- Source and deployed SHA-256 both equal
  `7056E7400D1FF64BD802C61C1C2FDA55798A20C4E22F5EC33AC47B84240E18FE`.
- Release deployment was not changed.

Problems encountered:
- No new build or gate failures after the fix. Existing workspace-wide Clippy
  warning debt remains outside this bounded timing fix.
- Validation used an isolated checkout based on completed round 2. The main
  checkout's unrelated local E5 and character edits were preserved and were not
  included in this build; the combined uncommitted worktree was not rebuilt.

Remaining risks/follow-up:
- Cooldown controls background eligibility; it does not create a periodic retry
  scheduler or suppress concurrent explicit requests.
- Old failed records without a timestamp deliberately permit one immediate retry.
  Live-provider behavior and foreground UI presentation remain unverified.

Commit:
- `fix(models): persist failed refresh cooldown`

## Quality Review Round 4: Manual Model Retention (2026-09-24)

### Plan

- Scope: prevent an explicitly added model from disappearing after the provider
  advertises the same ID and later omits it. Explicitly adding an existing live
  model must also retain it across subsequent inventories.
- Affected surfaces: core catalog manual registration and live merging, with
  persistence and loopback HTTP regression tests. The existing frontend manual
  add control and `source: "manual"` indicator consume the corrected behavior.
- Compatibility: keep version 1 and existing JSON fields. `manual` records the
  user's retention choice; fresh live capability metadata and observation times
  still update when that ID is advertised. Live-only models still disappear when
  omitted. A new endpoint or API key clears old-source manual entries as before.
- Path/OS compatibility: use existing portable path handling and temporary-file
  fixtures; introduce no platform branch, dependency, or hard-coded product path.
- Implementation steps: reproduce manual-to-live-to-absent loss and registration
  of an already-live ID; preserve manual origin while applying live metadata;
  verify reopen and a manual addition during an in-flight HTTP refresh.
- Verification: focused model-catalog tests, `cargo check --workspace`,
  `cargo clippy --workspace --all-targets --message-format=short`, targeted
  `rustfmt --check`, and the Web `check:model-catalog`, `check:core-boundaries`,
  `check:protocol`, and `check:release-gate` checks.
- Real-run plan: rebuild the Windows debug Tauri binary, then run the rebuilt
  catalog test executable against isolated temporary files and a loopback server.
  Use explicit request/release signals to exercise concurrency without sleeps.
- Startup sync plan: copy the verified debug binary to the main repository's
  `Startup/elaina-tauri-debug.exe` and compare SHA-256. Release is unchanged.
- Rollback/follow-up risks: revert the completed commit to roll back. Existing
  records whose manual origin was already overwritten cannot be reconstructed;
  explicitly re-adding those IDs restores retention. This round does not change
  preset seeding policy or add per-model deletion controls.
- Isolation: use a clean checkout of round 3; preserve the main checkout's ongoing
  E5 and character edits and exclude them from the verified build.

### Results

Changed:
- Explicit registration now marks an existing live model as manual without losing
  its first-seen timestamp or capability metadata. IDs remain deduplicated.
- Live refresh preserves manual origin while updating advertised metadata. A
  subsequent omission retains the manual model, including after a disk reopen.
- Added three regression tests for successive inventories, manual registration of
  an already-live ID, and manual registration during an in-flight HTTP request.

Verified:
- Before the fix, the focused suite had 32 passes and three expected failures:
  manual origin was not recorded for an existing live ID, and both sequential and
  in-flight registration scenarios lost the model on the next empty inventory.
- `cargo build -p elaina-tauri`: Windows debug build passed.
- After rebuilding, `cargo test -p elaina-core --lib
  infra::providers::model_catalog::tests -- --test-threads=1`: 35 passed, zero
  failures, in 2.02 seconds. Existing source-isolation, cooldown, response limits,
  inventory replacement, and late-response tests also passed.
- `cargo check --workspace`: passed.
- `cargo clippy --workspace --all-targets --message-format=short`: passed without
  lint allowances. Existing warnings remain (122 core-library, 168 core-test
  including duplicates, eight shell warnings); none reference the changed file.
- Targeted `rustfmt --edition 2021 --check` and `git diff --check`: passed.
- Web `check:model-catalog`, `check:core-boundaries`, `check:protocol`, and
  `check:release-gate`: all passed. No frontend source or asset rebuild was needed.

Real-run result:
- The rebuilt Windows test executable used temporary persisted files and a local
  two-response HTTP server. While the first request was deliberately paused, a
  manual model was added; that response then advertised the same ID. After
  reopening the store, a second empty response retained the manual model and
  removed the live-only model. The saved result survived another reopen.
- Live capability declarations still update manual models, and explicit manual
  registration preserves existing capabilities and the first-seen timestamp.
- Evidence logs are `%TEMP%/elaina-catalog-round4-{baseline,build,tests,check,clippy}.log`.
  Verification used no live provider, database, or foreground desktop interaction.

Startup sync result:
- Synced the debug binary to the main repository's
  `Startup/elaina-tauri-debug.exe` (44,503,040 bytes).
- Source and deployment SHA-256 match:
  `2BB818C4187199426C2520BB16129D61A2097B49BC2CAD39EEF08C45C144D0FB`.
- Release deployment remains unchanged.

Problems encountered:
- The three failures were intentional pre-fix regressions; the rebuilt functional
  suite and workspace check passed after the fix.
- Build/test evidence applies to the isolated completed-round-3 baseline plus
  this fix. Unrelated E5 and character edits in the main checkout were preserved
  and not included in the build.

Remaining risks/follow-up:
- Previously overwritten manual origins cannot be inferred from saved live
  entries. Explicitly adding the same ID again now restores the manual marker.
- No migration or JSON shape change is required. Foreground presentation and
  actual provider availability were not verified by these background tests.

Commit:
- `fix(models): preserve manual entries across live refreshes`

## Update: Auto-Prune Exhausted One-Time API Keys in Key Pool (Completed)

- **Scope** — Support disposable one-time-quota API key pools (such as Ortensia / New-API relays) by adding per-provider opt-in `auto_prune_exhausted_keys: bool` on `ProviderConfig`, explicit quota-exhaustion classification (`pre_consume_token_quota_failed`, `token quota is not enough`, `insufficient_quota`, etc., excluding transient RPM/TPM rate limits and 5xx overload), per-key consecutive quota strike tracking (threshold `3`, reset on any success), automatic persisted removal from `setting.yaml` (promoting backup key #2 to primary if primary is pruned) + live `RuntimeConfig` refresh without logging secrets, and a toggle in `ProviderKeyPoolEditor`.
- **Affected surfaces** — `crates/core/src/infra/loader/config.rs`, `crates/core/src/infra/providers/{key_pool.rs, openai_compat_client.rs, client_factory.rs}`, `crates/core/src/runtime/mod.rs`, `Web/src/Service/tts.ts`, `Web/src/UI/Settings/{ProviderKeyPoolEditor.tsx, SettingsTabGeneral.tsx, ProviderSetupWindow.tsx}` plus test `ProviderConfig` literals.
- **Result** — **PASS**:
  - Changed: Added `auto_prune_exhausted_keys: bool` + `prune_api_key` / `prune_exhausted_api_key_in_config` in `config.rs`; added `is_quota_exhausted_error`, `record_quota_exhausted_strike` (`threshold = 3`, reset on success), in-memory `pruned_keys` skipping, and `register_key_prune_handler` in `key_pool.rs`; wired `OpenAiCompatClient` + `client_factory.rs` + `AppRuntime::new_with_root` serialized VFS persistence; added `● 耗尽自动移除` toggle to `ProviderKeyPoolEditor.tsx`.
  - Verified: `infra::providers::key_pool` PASS (incl. Ortensia `pre_consume_token_quota_failed` classification, transient rate-limit exclusion, strike reset on success, and 3-strike prune), `infra::providers::client_factory` PASS, `infra::loader::config` 16/16 PASS, `Web npm run build` (`tsc` + 14 gates incl. `check:core-boundaries`, `check:settings-boundary`, `check:model-catalog`, `check:docs` + Vite dist) PASS.
  - Real-run result: Verified via unit tests and Debug desktop binary build; live Ortensia multi-key 3-strike pruning awaits user playtest with `auto_prune_exhausted_keys: true` enabled locally.
  - Startup sync result: deployed (`Startup/elaina-tauri-debug.exe`, SHA-256 verified; Release untouched).
  - Commit: `feat(providers): auto-prune exhausted one-time API keys after repeated quota failures`.
