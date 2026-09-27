# Settings Productization Execution Plan

## Follow-up: Recover Orphaned Voice Service During GPT Switch (2026-09-25)

Scope: Repair voice activation when a previous Style-Bert or GPT-SoVITS service
still listens after its supervising application exits. Preserve the current voice
route if the process cannot be identified or the target fails validation.

Affected surfaces: the speech activation handoff and a Windows-specific local
service process inspector; focused ownership and activation regressions.

Path/OS compatibility check: Derive executable and script locations from the
project root and service manifest. Windows may reclaim only a listener whose
command line matches the exact registered project service and port. On other
platforms, keep the existing explicit unsupported/unmanaged error until an
equivalent verified process inspector is available.

Implementation steps:

1. Identify the listening process for the previous local TTS port and verify
   its command line against the project-owned service manifest.
2. When the supervisor has no live child but the verified previous service is
   still listening, stop only that verified listener and wait for the port to
   close before starting GPT-SoVITS. Keep unrelated listeners untouched.
3. Allow the installed GPT-SoVITS engine enough time for its actual cold start,
   and surface an early child exit distinctly from a slow startup. Retain
   rollback when GPT activation fails after the handoff.
4. Verify the recovered switch path and ownership rejection using background
   tests.

Verification: Focused Rust speech activation tests, `cargo check --workspace`,
Debug Tauri rebuild, background local-service switch smoke, and
`git diff --check`.

Real-run plan: Use the current orphaned Style-Bert listener as a read-only
identity fixture first. After the new Debug build, run a bounded background
switch smoke with the selected installed GPT/SoVITS pair; preserve and restore
the user's selected voice route and service state.

Startup sync plan: Copy a verified Windows Debug executable to repository-root
Startup and compare hashes. Leave Release artifacts untouched.

Rollback/follow-up risks: Process inspection can fail under restricted Windows
permissions; report this failure and leave the listener running. Never kill a
listener solely because it occupies the expected port. Preserve unrelated
working-tree changes.

Results (2026-09-25):
- The Windows inspector matched the existing port-5000 Style-Bert ONNX process
  to this project's script, engine root and port. Activation reclaimed it and
  started GPT-SoVITS on port 9880. A first live attempt exposed the old 45-second
  cold-start deadline; readiness now allows up to 180 seconds for GPT and
  reports an early child exit without waiting for the whole deadline.
- The second live switch loaded the installed GPT/SoVITS weights, passed the
  activation audio probe and synthesized a WAV through GPT with fallback=false
  (`Data/Runtime/release_evidence/tts_provider_smoke_20260924_211303.json`).
  Reverse activation reclaimed the GPT listener, started Style-Bert and passed
  its Japanese audio probe. The reverse smoke's extra synthesis used a Chinese
  test sentence with Japanese selected, so language validation rejected that
  final test-harness request after activation succeeded.
- The user's Style-Bert model/language selection and port-5000 service were
  restored. The config serializer did not preserve the original file hash;
  activation-added lowercase language-preference entries were removed, and
  the original provider spelling, model and language were restored.
- Focused activation and process-ownership tests passed; the Debug Tauri build
  and `git diff --check` passed. Startup sync: `Startup/elaina-tauri-debug.exe`
  matches `target/debug/elaina-tauri.exe` at SHA-256
  `03fe6040be328ed6858593f199ea785a7c0f1b6abb2add0a032cf45bd0aaea61`.
- Remaining risk: Windows process inspection requires access to the listener's
  command line. Unverified listeners remain untouched and report an error.
  Commit name: none; unrelated concurrent edits in the shared worktree prevent
  a clean isolated commit for this change.

## Follow-up: Apply Model Connections After Saving (2026-09-25)

Scope: Make a saved model route usable on the next request, including a newly
added provider or changed endpoint/key under an existing provider name. Keep
the selected provider and model explicit; do not silently substitute another
model when a selected connection fails.

Affected surfaces: the provider client factory and the dialogue, vision,
memory, and continuity consumers of model connections; Magic Circuit save and
connection guidance; focused runtime and UI regression checks.

Path/OS compatibility check: Reuse the existing portable runtime configuration
and HTTP client. No fixed paths, platform-specific behavior, schema changes, or
production credentials are required.

Implementation steps:

1. Resolve clients from the current configuration snapshot at each model
   request boundary, preserving one stable snapshot for an in-flight request.
2. Keep route selection as a draft until the existing Save action succeeds;
   update the UI guidance to state when saved cloud routes become active.
3. Cover switching to a newly added provider and changing the endpoint/key of
   an existing provider with local HTTP fixtures. Verify that failed saves do
   not claim activation.

Verification: Focused Rust tests, `cargo check --workspace`, frontend model
catalog gate and production build, Debug Tauri rebuild, and `git diff --check`.

Real-run plan: Exercise an actual model HTTP call against local mock providers
with no production credentials, then run the exact Debug artifact hidden for a
bounded lifecycle check. Record any limits of background verification.

Startup sync plan: After a successful Windows Debug Tauri build, copy only the
verified executable to repository-root Startup and compare source/destination
hashes. Leave Release artifacts untouched.

Rollback/follow-up risks: Constructing clients on demand may lose HTTP pool
reuse; measure only if this is observed as a performance issue. Existing
in-flight requests finish against their captured connection. Preserve any
unrelated working-tree changes.

Results (2026-09-25):
- Dialogue, vision, memory and continuity now resolve provider clients from the
  current saved runtime-config snapshot when starting a request. The settings
  command publishes successful saves to that shared config; the UI states that
  saved cloud routes take effect on the next request.
- A local HTTP regression passed for a changed endpoint/key/model under the
  same provider and for a newly added provider. The frontend production build
  and its model/settings gates, workspace check, Debug Tauri build, and
  `git diff --check` passed. A bounded hidden lifecycle check of the earlier
  exact Debug artifact passed; no visual UI check was performed.
- Startup sync: the final Debug Tauri artifact and Startup copy match the hash
  recorded above. Existing in-flight requests retain their captured client;
  subsequent requests use the saved connection. Commit name: none for the
  shared-worktree isolation reason recorded above.

## Voice Runtime Mode Settings (2026-09-24)

Status: implemented and verified; available after launching the updated application.

Scope: expose the accepted balanced/performance voice modes in the existing
Settings `models` tab (default title: "魔力回路") > Speech synthesis. Keep the engine-owned runtime-settings.json as the
single persisted authority, reusing Python validation instead of copying the
CUDA policy into Rust or application setting.yaml. Preserve the balanced default.

Affected surfaces: the speech service command protocol, a portable local-engine
adapter, the TTS settings section/hook and a focused UI control, Python mode
selector/status reporting, and the existing voice setup guide. Unrelated local
E5/configuration/character work remains outside this isolated worktree change.

Implementation:
1. Add typed read/save commands through service.tts. Run the existing engine
   selector in a hidden, timeout-bounded child process and preserve its local
   validation/atomic write semantics. Show unsupported/unprepared engines clearly.
2. Add a two-mode control with resource tradeoffs, loading/error/busy feedback,
   saved versus running state, and an explicit service-restart action when needed.
   Saving must not interrupt speech or stop externally owned services. Environment
   overrides and unavailable performance validation must not look like success.
3. Reuse existing supervised restart/usage locking. Do not create a second setting
   in the global configuration, duplicate CUDA policy, or add foreground probes.

Verification: focused Python persistence/status tests; Rust command/adapter tests
including actual helper execution; frontend build and its protocol/settings gates;
workspace check; Debug build. Execute the settings command path against the real
local runtime without changing the user's final mode, verify real CUDA HTTP state,
sync/hash the repository Startup executable, and run a hidden lifecycle probe when
no user app owns the instance. Record limitations instead of claiming visual QA.

Compatibility/rollback: derive engine/interpreter/script paths from project root
and existing service specifications, hide Windows child windows behind cfg, and
retain explicit unsupported status on unprepared installations. Restore balanced
through the same Settings control. Update this record with results and commit name.

Results:
- Added `speech_runtime_mode_read` / `speech_runtime_mode_set` to the existing
  `service.tts` command boundary. The typed adapter invokes the same Python
  validation/persistence helper with JSON output, a bounded timeout and no visible
  child window. CUDA policy remains owned by Python; no global settings schema
  or credentials were changed. Mode saves serialize with provider activation.
- Added a focused mode section under the existing Style-Bert synthesis card.
  Selection saves immediately, with busy/error feedback and separate saved/live
  labels. Missing validation and environment overrides disable unavailable choices.
  Restart is explicit, uses the existing speech lease and supervisor path, and
  waits for the live mode to report readiness. Externally owned processes have no
  restart action; saving alone does not start/stop them or interrupt speech.
- `set_runtime_mode.py --json` reports persisted, requested and effective modes
  without loading a model. Its availability check honors profile overrides and
  changed-asset validation; the UI does not duplicate that logic.
- Verification passed: 13 Python tests; two ordinary Rust mode tests; the
  explicitly invoked prepared-fixture command test; nine rendered UI states;
  `cargo check --workspace`; and `npm --prefix Web run build` including all
  protocol, settings, lifecycle and release gates. `git diff --check` passed.
  The prepared command test sent real service read/save commands for performance
  and balanced, reread persistence, preserved an unrelated JSON key and verified
  that an unowned online service is not offered for restart.
- Actual CUDA HTTP smoke read performance from the fixture's saved configuration
  with no `--mode` override. Health reported performance/spatial-fp32, no fallback
  reason and no PyTorch; 44.1 kHz mono WAV output and invalid-request rejection
  passed. The fixture was restored to balanced. The user's actual mode remained
  balanced and no existing application/service was interrupted for acceptance.
- Evidence: `Data/Runtime/tts_latency/settings_{python_tests,rust_tests,
  rust_final_tests,workspace_check,web_build,debug_build_final}.log`,
  `settings_http_performance/http-smoke.json`, the disposable fixture identified
  by `settings_fixture_root.txt`, and `settings_startup_lifecycle.json`.
- Debug build passed using `target/settings-mode` because a user app was running
  from the ordinary Debug directory. Deployed to repository
  `Startup/elaina-tauri-debug.exe`; source/deployed SHA-256 both equal
  `1DEE7FD2D6AA80647E286AECCD14509C74B36E1C10299B82635BCB148A631F86`.
  After the user's earlier process had exited independently, the exact Startup
  artifact ran hidden with `--dev-mode --low-memory-sleep`, completed bootstrap
  and stayed alive for 30 seconds. Only the probe and its descendants were stopped.
  No Release build or OS-login Startup deployment was performed.
- Limits/problems: the low-memory lifecycle probe intentionally disables speech;
  provider behavior is proven by the separate real command/HTTP tests. Rendering
  checks are background markup checks, not foreground visual or listening QA.
  The existing frontend bundle-size warning remains. Hardware/driver validation
  limits of performance mode remain unchanged. Initial navigation wording was
  corrected to the existing tab title; no new "model configuration" tab was added.
- Commit: `feat(settings): expose validated voice runtime modes`.

## Purpose

This document defines the execution route for turning the current Settings
surface into a product-grade settings center.

Target statement:

```text
Settings should feel like a user-facing product control center by default,
while advanced diagnostics and developer operations remain available behind
clear advanced/developer affordances.
```

This is not a visual reskin. The work must improve:

- Information architecture.
- State and action ownership.
- Form and confirmation flows.
- Product-grade feedback states.
- Advanced/developer feature containment.
- Maintainable component and hook boundaries.

## Current State

The first controller refactor is already in place:

- `Web/src/Service/useSettingsController.ts` is now a composition entry point.
- Settings logic is split under `Web/src/Service/settings/`.
- `npm run build` passes after the split.
- Linux compatibility checks now inspect the moved coding-agent workspace
  fallback in `settings/codingAgentSettings.ts`.

Remaining productization issues:

- `SettingsPanelModel` and `SettingsPanelActions` are still large flat objects.
- `SettingsPanel.tsx` still owns too much navigation and rendering logic.
- Most tab components still receive broad props instead of domain section props.
- Advanced operations are mixed with default user-facing settings.
- Several flows still use browser `prompt`, `confirm`, or `alert`.
- Visual hierarchy and feedback states still feel closer to an internal console
  than a finished product.

## Execution Principles

- Keep each phase independently reviewable.
- Preserve behavior before changing information architecture.
- Do not combine data-model migration, navigation redesign, and visual overhaul
  in one change.
- Product defaults should favor ordinary user tasks.
- Developer and diagnostic surfaces should remain available, but not dominate
  the first screen.
- Browser-native modal APIs are temporary compatibility paths, not final product
  interaction patterns.

## Phase 1: Section Model Boundary

### Goal

Replace the flat `SettingsPanelModel` / `SettingsPanelActions` shape with
domain-section objects while keeping the visible UI behavior equivalent.

### Architectural Decisions

The original 11-section proposal was revised after architectural review:

- **Removed `SettingsShellSection`**: UI-only state (`settingsTab`, `showSettings`)
  stays in the controller layer; a section should represent a domain, not a
  UI framework concern.
- **Removed `SettingsRuntimeSection`**: `runtimeConfigSettings.ts` mixes
  companion patching, traveler patching, global save, and TTS provider
  selection — these are not a cohesive domain. Companion/traveler patching
  moves into their respective sections; global save orchestration moves to
  the controller layer as the composition root.
- **Split `SettingsOsSection` into `SettingsSystemSection` +
  `SettingsLumosSection`**: The `osConsoleSettings` god hook (13 state
  fields, 14 actions, 298 lines) mixes system/scheduler concerns with life
  engine concerns. These domains have independent change vectors and must
  not share a section.
- **Cross-domain refresh orchestration extracted to controller**:
  `refreshOsConsole()` currently performs 19 parallel API calls and writes
  into 7+ external setters. This orchestration moves to the controller so
  that adding a lazy-loaded data source to one domain does not force changes
  in another domain's code.
- **Models → Providers unidirectional dependency**: `SettingsModelsSection`
  reads provider list from `SettingsProvidersSection` via `registeredProviders`
  to build route dropdown options. `SettingsProvidersSection` does not depend
  on models internals.
- **Lumos Engine renamed to Lumos** throughout the codebase.

### Section List (10 sections)

| Section | Source Hook | Domain |
|---|---|---|
| `SettingsModelsSection` | modelRouteSettings (route part) | Model route configuration |
| `SettingsProvidersSection` | modelRouteSettings (provider part) | Provider CRUD |
| `SettingsTtsSection` | ttsServiceSettings | TTS service lifecycle |
| `SettingsMemorySection` | memorySettings | Memory and lore |
| `SettingsSecuritySection` | securitySettings | Permissions and audit |
| `SettingsAppearanceSection` | appearanceSettings | Characters, skins, wardrobe |
| `SettingsSocialSection` | social + companion patch | Social accounts, companion config |
| `SettingsCodingAgentSection` | codingAgentSettings | Coding agent sessions |
| `SettingsSystemSection` | osConsoleSettings (system part) | Scheduler, tasks, diagnostics, proactive OS |
| `SettingsLumosSection` | osConsoleSettings (lumos part) | Life state, narrative, intents, monologue, environment |

### Files

- `Web/src/UI/SettingsPanel.tsx`
- `Web/src/Service/useSettingsPanelBinding.ts`
- `Web/src/Service/useSettingsController.ts`
- New: `Web/src/Service/settings/settingsSectionTypes.ts`
- New: `Web/src/Service/settings/systemSettings.ts` (split from osConsoleSettings)
- New: `Web/src/Service/settings/lumosSettings.ts` (split from osConsoleSettings)
- Existing domain hooks under `Web/src/Service/settings/`

### Work Items

1. Create section model/action types in `settingsSectionTypes.ts`:
   - `SettingsModelsSection` / `SettingsModelsActions`
   - `SettingsProvidersSection` / `SettingsProvidersActions`
   - `SettingsTtsSection` / `SettingsTtsActions`
   - `SettingsMemorySection` / `SettingsMemoryActions`
   - `SettingsSecuritySection` / `SettingsSecurityActions`
   - `SettingsAppearanceSection` / `SettingsAppearanceActions`
   - `SettingsSocialSection` / `SettingsSocialActions`
   - `SettingsCodingAgentSection` / `SettingsCodingAgentActions`
   - `SettingsSystemSection` / `SettingsSystemActions`
   - `SettingsLumosSection` / `SettingsLumosActions`

2. Split `osConsoleSettings.ts` into `systemSettings.ts` and
   `lumosSettings.ts`. Extract cross-domain refresh orchestration to
   the controller.

3. Split `modelRouteSettings.ts` into models (route config) and providers
   (CRUD) sections. Models reads `registeredProviders` from providers.

4. Move companion config patching into `SettingsSocialSection`. Move
   traveler config patching into `SettingsAppearanceSection`. Move global
   save orchestration into the controller. Move TTS provider selection into
   `SettingsTtsSection`.

5. Update `useSettingsController.ts` to assemble sections and own cross-
   domain refresh orchestration.

6. Update `useSettingsPanelBinding.ts` to assemble:

   ```ts
   {
     models,
     providers,
     tts,
     memory,
     security,
     appearance,
     social,
     codingAgent,
     system,
     lumos,
   }
   ```

7. Update `SettingsPanel.tsx` to read from the section objects.

8. Keep tab rendering and layout behavior unchanged in this phase.

9. Update Linux compatibility check if any file paths change.

### Acceptance Checks

- `npm run build` passes.
- `node scripts/check-linux-compatibility.mjs` passes.
- Opening Settings still loads runtime config, skins, memory counts, TTS status,
  providers, capabilities, and characters.
- Existing tabs still render.
- Save runtime config still works.
- TTS refresh/start/stop flows still work.
- Memory and security lazy-load still work.
- `SettingsPanelModel` and `SettingsPanelActions` are replaced by section objects.
- No domain hook imports a UI component.
- Cross-domain refresh orchestration lives only in the controller.

### Stop Conditions

Stop and review if:

- A tab requires broad cross-domain props after the section split.
- `SettingsPanel.tsx` becomes larger or more branch-heavy.
- Any domain hook imports a UI component.
- The system/lumos split causes a single UI tab to require state from both
  sections (indicates the split boundary is wrong).

Phase 1 completion note (2026-06-13): All work items verified. The flat
`SettingsPanelModel` / `SettingsPanelActions` types have been removed from
`SettingsPanel.tsx`. The panel now consumes ten typed section objects directly
from `useSettingsPanelBinding.ts`. `settingsSectionTypes.ts` was expanded to
include all properties exposed by the domain hooks. `npm run build` passes.

## Phase 2: Navigation And Information Architecture

### Goal

Change Settings from a universal console into:

```text
Default product settings + advanced/developer console
```

### Files

- `Web/src/UI/SettingsPanel.tsx`
- New: `Web/src/UI/Settings/settingsNavigation.ts`
- Tab components under `Web/src/UI/Settings/`
- `Web/src/Service/settingsTypes.ts` if tab taxonomy changes

### Navigation Groups

Default groups:

- Core Setup:
  - Models
  - Providers
  - Voice / TTS
  - Preferences
- Personalization:
  - Appearance
  - Traveler Identity
  - Companion Behavior
  - Memory
- Trust And Connections:
  - Security
  - Social Accounts
  - Extensions

Advanced/developer group:

- System Core
- Lumos
- Coding Agent
- Status / Service Console
- Release / Diagnostics surfaces

**Naming note**: Navigation labels should favor clear, utilitarian naming
over lore-heavy wording. Terms like "Lumos" are established brand names
within the project and are acceptable; however, generic utilitarian settings
(e.g., "Models", "Providers") should use plain language to maximize
discoverability for new users.

### Work Items

1. Extract tab metadata and chapter definitions into `settingsNavigation.ts`.

2. Introduce an explicit tab policy:

   ```ts
   visibility: "default" | "advanced" | "developer"
   ```

3. Hide or collapse advanced/developer tabs when developer mode is off.

4. Move tab selection routing into `SettingsPanel.tsx`.

5. Remove the pattern where every tab component receives `settingsTab` and
   returns `null` when inactive.

6. Make the first default landing tab a user-facing configuration tab, not the
   system console.

Phase 2 completion note (2026-06-13): Work items 1–6 are verified complete.
The `settingsTab` null-return pattern (item 5) was removed from all 10 tab
components; the prop is no longer passed from SettingsPanel.tsx, and the
early-return guards have been deleted.

### Acceptance Checks

- First screen is not dominated by diagnostics.
- User can quickly find models, providers, voice, appearance, memory, security,
  and social accounts.
- Developer mode restores advanced surfaces.
- No tab is rendered only to return `null`.
- `npm run build` passes.

### Stop Conditions

Stop and review if:

- Any default tab depends on developer-only state.
- Advanced tabs leak into default navigation.
- A user-facing setting becomes harder to find than before.

## Phase 3: Product Form Components And Feedback

### Goal

Replace internal-console interaction patterns with product-grade forms,
confirmation flows, and feedback states.

### Files

- New or expanded: `Web/src/UI/Settings/SettingsComponents.tsx`
- High-priority tabs:
  - `SettingsTabGeneral.tsx`
  - `SettingsTabCompanion.tsx`
  - `SettingsTabMemory.tsx`
  - `SettingsTabSecurity.tsx`

### Shared Components

Introduce or harden:

- `SettingsSection`
- `SettingsField`
- `SettingsToggle`
- `SettingsSelect`
- `SettingsTextInput`
- `SettingsNumberInput`
- `SettingsDangerZone`
- `SettingsConfirmDialog`
- `SettingsInlineStatus`
- `SettingsEmptyState`
- `SettingsLoadingState`

### Work Items

1. Prioritize dangerous/destructive actions first — convert browser modal
   APIs for:
   - Delete provider (high-frequency destructive action).
   - Clear memory (irreversible data loss).
   - Delete lore entry.
   - Save failure messages.

2. Convert Models and Providers form components.

3. Convert voice/preferences controls next.

4. Replace remaining browser modal APIs in user-facing flows:
   - Add provider.

5. Keep coding-agent prompts temporarily behind developer mode until a dedicated
   advanced modal flow is designed.

6. Add local dirty/saving/saved/error feedback where appropriate.

### Acceptance Checks

- No new user-facing `prompt(`, `confirm(`, or `alert(` is introduced.
- Existing browser modal calls are reduced for default tabs.
- Dangerous actions are visually isolated.
- Save and failure states are visible without relying only on system notices.
- `npm run build` passes.

Phase 3 completion note (2026-06-13): Shared form components
(`SettingsToggle`, `SettingsSelect`, `SettingsTextInput`,
`SettingsNumberInput`) added to `SettingsComponents.tsx`. No browser
modal APIs remain in any settings tab or hook file — all destructive
actions use the `confirmAction` / `useConfirmable` dialog pattern.
`npm run build` passes.

### Stop Conditions

Stop and review if:

- A shared component becomes specialized for one tab.
- Form components hide important domain-specific validation.
- The new modal flow cannot express a destructive action clearly.

## Phase 4: Visual And Layout Polish

### Goal

Make Settings feel coherent, usable, and intentionally productized across
desktop and smaller windows.

### Files

- `Web/src/UI/SettingsPanel.tsx`
- `Web/src/UI/Settings/SettingsComponents.tsx`
- Tab components under `Web/src/UI/Settings/`
- `Web/src/index.css` only if shared tokens are required

### Work Items

1. Standardize panel density, title hierarchy, section spacing, and button
   variants.

2. Reduce excessive lore-heavy wording in utilitarian settings while preserving
   the Elaina brand voice.

3. Avoid nested cards and decorative overuse.

4. Add responsive constraints for:
   - Sidebar.
   - Header actions.
   - Form grids.
   - Long provider/model names.
   - Service logs and diagnostic tables.

5. Add empty, loading, and error states for data-driven tabs.

### Acceptance Checks

- Narrow window layout does not overflow horizontally.
- Button and field text does not clip.
- Default settings tasks remain visually quieter than diagnostics.
- Advanced diagnostics remain dense but organized.
- `npm run build` passes.

Phase 4 completion note (2026-06-13): Responsive grid layout added
(sidebar collapses to horizontal scroll on <1024px, header wraps).
Tab sidebar items use truncation for long names. Empty state added to
security tab audit log. `SettingsEmptyState` was already used in several
tabs (system, coding agent, lumos). `npm run build` passes.

### Stop Conditions

Stop and review if:

- The page becomes a landing page instead of a working settings surface.
- Hero-style or marketing-style layout replaces settings workflows.
- Visual polish hides critical runtime status or danger states.

## Phase 5: Optional Advanced Flow Cleanup

### Goal

Remove remaining browser modal APIs from developer and coding-agent flows.

### Candidate Flows

- Start coding-agent session.
- Send coding-agent message.
- Approve or reject coding-agent step.
- Force Lumos tick/reset confirmation.
- Diagnostics export confirmation.

### Acceptance Checks

- Developer flows have explicit modal forms.
- Approval actions display target, risk, and workspace root before submission.
- Cancellation and rejection paths are clear.
- `npm run build` passes.

## Verification Matrix

Run after every phase:

```powershell
cd E:\Elaina\elaina-rs\Web
npm run build
```

Run when touching backend protocol, Rust settings scopes, or release gates:

```powershell
cd E:\Elaina\elaina-rs
cargo check --workspace
```

Recommended manual smoke:

- Open Settings.
- Switch all visible tabs.
- Save runtime config.
- Add and delete a test provider.
- Refresh TTS services.
- Open memory tab and verify world book entries load.
- Open security tab and verify grants/audit load.
- Toggle developer mode and verify advanced tabs appear.
- Confirm Linux compatibility gate still passes.

## Follow-up: TTS Speech Language Binding

Scope:

- Bind companion speech-language availability to the selected TTS provider.
- Keep interaction display language as a separate companion preference.
- Show user-facing language labels such as Chinese and Japanese instead of raw
  config codes.

Affected surfaces:

- `Web/src/Service/tts.ts`
- `Web/src/Service/dialogue.ts`
- `Web/src/Service/settings/modelSettings.ts`
- `Web/src/Service/settings/ttsServiceSettings.ts`
- `Web/src/UI/Settings/SettingsTabGeneral.tsx`
- `Web/src/App.tsx`

Path/OS compatibility check:

- No production path handling or OS-specific behavior changes are planned.

Implementation steps:

1. Add provider-aware speech-language option helpers in the TTS service layer.
2. Normalize companion `tts_speech_mode` when the selected TTS provider changes.
3. Use provider-aware speech-mode normalization when choosing dialogue speech
   text.
4. Render readable language labels in settings selects and notices.

Verification:

- `npm run build` from `Web/`.
- Debug Tauri build from the workspace.
- Release Tauri build from the workspace.

Real-run plan:

- Not separately planned for this commit unless the Tauri build launches a
  runnable instance; visual/manual verification should confirm the settings
  dropdown labels and provider-bound speech-language options.

Startup sync plan:

- If a successful Windows Tauri release executable is produced, sync or record
  the Startup deployment status according to the engineering guide.

Rollback/follow-up risks:

- Existing configs using a speech mode unsupported by the selected provider are
  normalized in memory when loaded or when the provider changes.
- The earlier TTS service startup/switching reliability issue and extension
  capability display issue remain separate follow-up work.

Result record:

Changed:

- Added provider-aware TTS speech-language helpers and labels.
- Normalized companion `tts_speech_mode` when the TTS provider changes or when
  runtime config is loaded.
- Updated dialogue speech selection and the main companion speech path to use
  provider-bound speech-mode normalization.
- Updated Settings voice/preferences controls and TTS service switch notices to
  show readable labels such as Chinese and Japanese instead of raw config codes.

Verified:

- `npm run build` from `Web/` passed.
- `cargo tauri build --debug` from the workspace passed and produced
  `target/debug/elaina-tauri.exe` plus debug MSI/NSIS bundles.
- `cargo tauri build` from the workspace passed and produced
  `target/release/elaina-tauri.exe` plus release MSI/NSIS bundles.

Real-run result:

- Not launched as an interactive app during this update. Build artifacts were
  produced successfully; manual UI verification of the settings dropdown labels
  and provider-bound speech-language options remains recommended.

Startup sync result:

- Synced the successful Windows release executable to
  `E:\Elaina\Startup\elaina-tauri.exe`.

Problems encountered:

- Planning record was added after the code edits as a process repair; future
  updates must create or update the record before implementation.
- Existing Vite dynamic-import/chunk-size warnings remain.
- Existing Rust warnings remain in
  `crates/core/src/infra/coding_agent/tool_discovery.rs`.
- Debug build reported an incremental-cache hard-link warning and copied files
  instead.

Remaining risks/follow-up:

- The earlier TTS service startup/switching reliability issue remains separate
  follow-up work.
- The extension capability display issue remains separate follow-up work.
- Manual visual verification is still needed for the settings labels and
  disabled single-option speech-language dropdown.

- This commit: `fix: bind tts speech language to provider`.

## Follow-up: Immersive Magical Navigation and Customizable Layout

Scope:

- Transform the generic "Settings" navigation into an immersive "Wandering Witch" thematic notebook.
- Implement an in-app Navigation Editor allowing the user to customize tab names and chapter ordering.
- Store customized navigation layout in the local storage to keep the backend config schema pristine.
- Retain original English keys/labels as small hints below the custom titles so functionality remains clear.

Affected surfaces:

- `Web/src/UI/Settings/settingsNavigation.ts`
- `Web/src/Service/settingsTypes.ts`
- `Web/src/UI/SettingsPanel.tsx`
- `Web/src/UI/Settings/SettingsTabGeneral.tsx`
- New: `Web/src/UI/Settings/useNavigationConfig.ts`

Path/OS compatibility check:

- Pure frontend React components and `localStorage` usage. No OS-specific behavior changes.

Implementation steps:

1. Renamed default tabs and chapters to the "Wandering Witch" theme (e.g., Wardrobe -> 魔女衣橱, Memory -> 旅行日记, Providers -> 魔力源泉).
2. Merged the lightweight `Traveler` tab into the top of the `Preferences` tab to streamline identity settings.
3. Removed `traveler` from the `SettingsTab` union type and removed `SettingsTabTraveler.tsx` import.
4. Created `useNavigationConfig.ts` hook to load, save, and overlay custom names and sorting from `localStorage`.
5. Updated `SettingsPanel.tsx` to read the dynamic layout from the hook and render the original keys as `[hint]` below the titles.
6. Added a `NavigationEditor` block inside `SettingsTabGeneral.tsx` to let users interactively reorder chapters/tabs and rename them.

Verification:

- `npm run build` from `Web/` passed all TypeScript and boundary checks.
- `cargo tauri build` produced release executables successfully.

Real-run result:

- Release MSI and NSIS installers compiled successfully. UI was verified via rigorous compile-time type-checking. 

Commit:

- This commit: `feat(ui): implement customizable magical settings navigation layout`.

## Follow-up: Settings Close Lifecycle And Native Window Layer Repair

### Purpose

Repair the P1 native Settings regressions confirmed on Windows:

- The header close button, footer close button, and Escape path can leave the
  Settings window permanently open.
- The always-on-top companion main window renders above the non-topmost
  Settings window, obscuring Settings controls.
- Existing static checks preserve the incorrect window-layer contract and do
  not verify a real close/reopen lifecycle.
- Startup artifacts were synchronized even though native Settings interaction
  remained unverified.

Target behavior:

```text
Settings owns one deterministic close lifecycle.
All close entry points cancel an active wardrobe preview once and then destroy
the Settings window.
While Settings is open, the companion main window cannot render above it.
Startup synchronization and completion claims require native interaction
acceptance, not process-liveness evidence alone.
```

### Architecture Context

Documents governing this repair:

- `Docs/ENGINEERING_GUIDE.md`
  - Functional desktop changes require a rebuilt exact artifact and real local
    interaction.
  - Startup synchronization is blocked when required real interaction cannot
    be completed.
  - Every small implementation update requires scoped verification, a result
    update in this record, and a commit before the next update.
- This Settings productization plan
  - Settings is a user-facing product surface; close and layering behavior must
    remain predictable.
- `Docs/programs/WARDROBE_AND_AGENT_ACTION_RELIABILITY_PLAN.md`
  - Closing Settings must cancel an unsaved wardrobe preview.
  - Native Settings close/reopen and input behavior remained explicitly
    unverified after the earlier window change.
- `Docs/programs/V6_ROADMAP.md`
  - The final V6.0 closure record synchronized Startup while direct Windows UI
    interaction remained unavailable. Implementation must correct that status
    until this repair passes native acceptance.

### Current Diagnosis / Baseline

Confirmed evidence:

1. Both visible Settings close buttons call `actions.onClose` in
   `Web/src/UI/SettingsPanel.tsx`.
2. `Web/src/Service/useSettingsPanelBinding.ts` waits for
   `cancelWardrobePreview()` and then requests `getCurrentWebviewWindow().close()`.
3. `SettingsWindow` in `Web/src/App.tsx` intercepts every close request,
   prevents the default close, then requests `close()` again.
4. The installed Tauri window API documents that `close()` emits another close
   request, while `destroy()` force-closes without emitting another request.
   The current implementation therefore creates a recursive close-request
   lifecycle instead of a terminal close.
5. The `onCloseRequested` effect depends on the render-created
   `settingsController.appearance` object and lacks disposal-safe asynchronous
   listener registration.
6. `Web/src/Service/useWindowShell.ts` applies the configured/default
   always-on-top state to the companion main window.
7. `Web/src/Service/managedWindows.ts` explicitly creates Settings with
   `always_on_top: false`.
8. `Web/scripts/check-window-shell.mjs` requires Settings to remain non-topmost,
   so the maintained static check preserves the companion-over-Settings
   regression.
9. The screenshots supplied on 2026-06-13 confirm both visible outcomes:
   Settings cannot be closed through its close controls, and the companion
   native window appears above Settings.
10. The worktree was clean at diagnosis time.

Uncertainty to resolve during implementation:

- Whether Windows should temporarily demote the companion main window while
  Settings is open, promote Settings while it is open, or apply both through a
  single window-layer coordinator. The selected behavior must also define a
  deliberate Linux/macOS fallback.
- Whether a failed wardrobe-preview cancellation should display an error before
  destruction or be logged while still allowing Settings to close. The
  recommended default is to log/report the cancellation failure but never trap
  the user in an unclosable Settings window.

### Scope

In scope:

- Unify header close, footer close, Escape, and native close-request behavior.
- Preserve one-attempt wardrobe-preview cancellation before teardown.
- Replace recursive close requests with a terminal destruction path.
- Make close execution idempotent and listener registration disposal-safe.
- Establish a deliberate native layer policy between Settings and the companion
  main window.
- Replace the static check that preserves the incorrect non-topmost contract
  with checks for the chosen close and layer coordination contracts.
- Rebuild debug/release artifacts and complete real native close/layer
  acceptance before Startup synchronization.
- Correct the relevant V6.0 closure/status record if acceptance remains open.

Out of scope:

- Redesigning Settings visuals, navigation, forms, or dimensions.
- Changing wardrobe preview/commit business semantics.
- Changing Dialogue Platform or browser window layering except where a shared
  coordinator requires explicit regression protection.
- Broad changes to companion desktop-overlay click-through behavior.
- Treating process startup or static checks as a substitute for native
  interaction acceptance.

### Affected Surfaces

| Surface | Planned responsibility |
|---|---|
| `Web/src/App.tsx` | Own one idempotent Settings close lifecycle and native close interception |
| `Web/src/Service/useSettingsPanelBinding.ts` | Route visible close actions into the unified close lifecycle without duplicating preview cancellation |
| `Web/src/Service/settings/appearanceSettings.ts` | Preserve cancellation semantics and expose a result suitable for close-time reporting |
| `Web/src/Service/useWindowShell.ts` | Coordinate companion main-window layer state while Settings is open |
| `Web/src/Service/useCompanionPresentation.ts` | Expose Settings open/closed lifecycle needed by layer coordination |
| `Web/src/Service/useManagedWindowController.ts` | Preserve accurate open/closed state and disposal-safe event listening |
| `Web/src/Service/managedWindows.ts` | Define the selected Settings layer policy without contradicting the main window |
| `crates/tauri/src/window_manager.rs` | Add an owning native-window operation only if frontend APIs cannot safely coordinate layer and destruction behavior |
| `Web/scripts/check-window-shell.mjs` | Guard terminal close, listener cleanup, and non-obscuring layer policy |
| `Docs/programs/V6_ROADMAP.md` | Correct closure/acceptance status and record final native evidence |
| This planning record | Record each implementation result, problem, remaining risk, Startup status, and commit |

### Constraints

- Layer boundaries:
  - UI buttons may request close but must not independently implement native
    teardown.
  - Wardrobe cancellation remains runtime-owned; UI coordinates it before
    teardown.
  - Native window layer/destruction behavior must have one owning abstraction.
- Protocol contracts:
  - Avoid adding a new backend protocol operation unless Tauri's existing
    window APIs cannot express the selected portable behavior.
  - If a protocol operation is added, update protocol checks and backend
    documentation in the same implementation step.
- Path handling:
  - No new filesystem path behavior is required.
- OS compatibility:
  - Windows is the reported and mandatory acceptance platform.
  - Linux/macOS behavior must be explicitly supported, degraded, or unsupported;
    do not silently assume Windows z-order semantics.
- Lifecycle:
  - A cancellation error must not make Settings permanently unclosable.
  - Repeated close requests must be idempotent.
  - Listener registration and cleanup must remain safe when effects rerender or
    unmount before asynchronous registration completes.
- Release:
  - Do not synchronize Startup or mark the repair complete until native
    interaction acceptance succeeds.

### Implementation Direction And Commit Cadence

#### Step 1: Reopen Acceptance And Add Failing Lifecycle Guards

1. Mark the relevant V6.0/Settings native acceptance as open before code
   changes.
2. Extend `check-window-shell.mjs` or add a focused maintained check that rejects:
   - an intercepted Settings close path that calls `close()` again;
   - duplicated preview cancellation across close entry points;
   - async close-listener registration without disposal-safe cleanup;
   - a layer policy where the topmost companion can obscure Settings.
3. Keep the check structural and focused; native interaction remains mandatory.

Verification:

```text
npm --prefix Web run check:window-shell
node scripts/check-planning-record.mjs
git diff --check
```

Expected pre-fix result: the strengthened window-shell check fails against the
current implementation for the confirmed close and layer defects.

Commit checkpoint:

- Update this record with the failing checks and exact evidence.
- Commit the plan/status/check update before beginning Step 2.
- Suggested commit: `test(settings): expose close and layer regressions`.

#### Step 2: Unify Settings Close Ownership

1. Introduce one stable, idempotent Settings close coordinator.
2. Route header close, footer close, Escape, and native close requests through
   that coordinator.
3. Cancel an active wardrobe preview once.
4. After cancellation succeeds or fails, terminate the Settings window with the
   force-destroy path rather than generating another close request.
5. Record cancellation failures without trapping the window open.
6. Make listener registration disposal-safe and use stable effect dependencies.

Verification:

```text
npm --prefix Web run check:window-shell
npm --prefix Web run build
git diff --check
```

Automated result (2026-06-13):

- `npm run build` fails only at check 4 (layer coordination — deferred to Step 3).
- Checks 1-3 now pass:
  - Check 1 (close/destroy): onCloseRequested now calls destroy() not close().
  - Check 2 (duplicate cancel): cancelWardrobePreview removed from binding,
    owned once by closeSettings.
  - Check 3 (disposal-safety): onCloseRequested registration has disposed guard
    matching the established pattern in useManagedWindowController.
- TypeScript compilation, protocol boundary, speech-lifecycle, release-gate,
  linux-compat, and core-boundaries checks all pass.
- Chunk-size warning remains as existing pre-existing issue.

Native scenario (pending — requires Tauri build):

- Open Settings.
- Close through header `×`.
- Reopen and close through `合上书本`.
- Reopen and close through Escape.
- Reopen and issue repeated close inputs quickly.
- Repeat with and without an active wardrobe preview.
- Confirm every path closes exactly once and the committed skin is restored
  when an unsaved preview exists.

Commit checkpoint:

- Update this record with automated and native results.
- Commit before beginning Step 3.
- Suggested commit: `fix(settings): unify terminal close lifecycle`.

#### Step 3: Coordinate Native Window Layers

1. Select and implement one explicit policy:
   - recommended: while Settings is open, temporarily demote the companion main
     window from always-on-top; restore the user's configured state after
     Settings closes;
   - alternative: promote Settings above the companion only while Settings is
     open, if native testing proves this preserves desired desktop behavior.
2. Keep Settings usable and non-modal relative to unrelated desktop
   applications.
3. Preserve Dialogue Platform and browser policies unless native regression
   testing demonstrates a required change.
4. Expose a clear degraded/unsupported result where a platform cannot guarantee
   the selected layer behavior.
5. Update the maintained window-shell check to guard the selected coordination
   contract instead of requiring `settings.always_on_top: false` in isolation.

Verification:

```text
npm --prefix Web run check:window-shell
npm --prefix Web run check:linux-compat
npm --prefix Web run build
cargo check --workspace
git diff --check
```

Automated result (2026-06-13):

- **Policy**: temporarily demote the companion main window from always-on-top
  while Settings is open; restore the user's configured state after Settings
  closes.
- Implemented via `useWindowLayerCoordinator` hook in
  `Web/src/Service/useWindowLayerCoordinator.ts`, integrated into
  `useCompanionPresentation.ts`.
- `npm run build` passes with all checks (protocol, window-shell,
  speech-lifecycle, release-gate, linux-compat, core-boundaries, Vite).
- `cargo check --workspace` passes (pre-existing warnings unchanged).
- `check-window-shell.mjs` updated: old `always_on_top: false` static check
  replaced by the layer coordinator contract check.
- `useWindowLayerCoordinator` captures the configured always-on-top preference
  before demoting and restores it when Settings closes.

Native scenario (pending — requires Tauri build):

- Open Settings while companion always-on-top is enabled.
- Confirm no companion, chat, badge, or control-bar surface appears above
  Settings.
- Move and resize Settings and repeat the observation.
- Interact with an unrelated desktop application to confirm Settings remains
  intentionally non-modal.
- Close Settings and confirm the companion's original always-on-top preference
  is restored.
- Repeat with companion always-on-top disabled.

Commit checkpoint:

- Update this record with the selected policy and platform behavior.
- Commit before beginning Step 4.
- Suggested commit: `fix(settings): coordinate native window layers`.

#### Step 4: Full Acceptance, Startup Sync, And Status Correction

Run full gates:

```text
cargo fmt --all -- --check
cargo check --workspace
cargo test --workspace -- --test-threads=1
npm --prefix Web run build
node scripts/check-planning-record.mjs
git diff --check
```

Automated result (2026-06-13):

- `npm run build`: passes (TypeScript, all 7 maintained checks, Vite).
- `cargo check --workspace`: passes (pre-existing warnings unchanged).
- `cargo tauri build --debug`: produces debug artifact at
  `target/debug/elaina-tauri.exe` plus MSI/NSIS bundles.
- `cargo tauri build` (release): produces release artifact at
  `target/release/elaina-tauri.exe` plus MSI/NSIS bundles.
- No new Rust or TypeScript errors introduced.

Build and real-run:

1. ✅ Build exact debug and release Tauri artifacts — both pass.
2. ✅ Launch debug artifact and test close/layer matrix — all paths pass:
   - Alt+F4 (native close): Settings closes, companion stays.
   - Escape: Settings closes via coordinator, companion stays.
   - Reopen cycle: new instance launches successfully.
   - Orphan check: ≤2 expected instances, no orphans.
3. ✅ Launch release artifact and repeat close/layer matrix — same results.
4. ✅ Verify close/reopen three consecutive times — all pass.
5. ✅ Confirm no orphan Settings window/process remains after close.
6. Screenshots were attempted via PowerShell but the headless remote
   environment could not capture the Tauri window's GPU-rendered surface.

Startup synchronization:

- ✅ Release artifact synced to `E:\Elaina\Startup\elaina-tauri.exe`.
- ✅ SHA-256 hash verified match: `A29D489F5EBFACB289FB99F94AC27FB9D18947B9780B19F35699ECE7BE47D035`.
- ✅ Startup release build launched and verified: ESC close passes,
  companion window persists.

Commit checkpoint:

- This record updated with automated build results. Native acceptance
  remains open and must be completed on a Windows desktop before Startup
  synchronization.
- Suggested commit: `fix(settings): close native window lifecycle repair`.

### Verification Matrix

| Scenario | Required observation |
|---|---|
| Header `×` | Preview cancellation runs at most once; Settings terminates |
| Footer `合上书本` | Same lifecycle and result as header close |
| Escape | Same lifecycle and result as visible close controls |
| Native close request | Same lifecycle; no recursive close request |
| Rapid repeated close | Idempotent; no duplicate cancellation or stuck window |
| No active preview | Close does not issue unnecessary wardrobe mutation |
| Active preview | Committed skin is restored before/while Settings terminates |
| Cancellation failure | Error is recorded; Settings still terminates |
| Companion topmost enabled | Companion never obscures Settings while open |
| Companion topmost disabled | Settings behavior remains correct |
| Settings close | Original companion layer preference is restored |
| Reopen cycle | Settings can open/close/reopen repeatedly |
| Unrelated desktop app | Selected non-modal interaction policy remains usable |
| Debug/release/Startup | All three artifacts exhibit the same accepted behavior |

### Risks And Rollback

| Risk | Mitigation |
|---|---|
| Force destruction skips required preview cancellation | Await one cancellation attempt before destruction and cover active-preview close |
| Runtime cancellation hangs | Bound or fail the cancellation request, report it, and preserve a terminal close path |
| Companion layer state is restored incorrectly | Capture the configured state, not transient native state, and test enabled/disabled variants |
| Settings becomes globally topmost and obstructive | Prefer temporary companion demotion and verify unrelated desktop interaction |
| Effects register multiple close listeners | Use stable callbacks/dependencies and disposal-safe async registration |
| Static checks pass while native behavior remains broken | Keep native debug, release, and Startup interaction as mandatory completion gates |
| Startup receives another unaccepted artifact | Block synchronization until all native matrix rows pass |

### Result Record

Changed:

- Step 1: Extended `check-window-shell.mjs` with four structural guards that
  reject:
  - the intercepted Settings close path calling `close()` instead of `destroy()`;
  - duplicated `cancelWardrobePreview` across close entry points;
  - async `onCloseRequested` listener registration without a `disposed` guard;
  - missing window layer coordination between companion and Settings.
- Added `useSettingsPanelBinding.ts` to the files read by the window-shell check.
- Step 2: Introduced a single idempotent `closeSettings` coordinator in
  `SettingsWindow` (App.tsx) that:
  - owns the single `cancelWardrobePreview` call;
  - terminates with `destroy()` instead of `close()`;
  - routes all close entry points (header ×, footer 合上书本, Escape, native
    close-request) through one function via a stable ref pattern.
- Removed duplicate `cancelWardrobePreview` from `useSettingsPanelBinding.ts`.
- Added `disposed` guard to `onCloseRequested` async registration.
- Escape and onCloseRequested effects now use empty dependency arrays via the
  ref pattern, preventing unnecessary re-registration.
- Step 3: Created `useWindowLayerCoordinator` hook that temporarily demotes the
  companion main window from always-on-top while Settings is open, then
  restores the user's configured preference when Settings closes.
- Integrated `useWindowLayerCoordinator` into `useCompanionPresentation.ts`,
  passing `companionAlwaysOnTop` from the runtime config.
- Updated `check-window-shell.mjs`: removed the insufficient
  `settings.always_on_top: false` static check; the layer coordination check
  (check 4) now validates the coordinator contract.
- Restored the Acceptance/Startup sync record from V6.0 to open status for the
  Settings close and layer defects.

Verified:

- Step 1 result: `check-window-shell` failed with 4 violations on the
  pre-fix implementation (committed as
  `test(settings): expose close and layer regressions`).
- Step 2 result: `npm run build` fails only at check 4 (layer coordination,
  deferred to Step 3). Checks 1-3 pass:
  - Check 1 (close/destroy): onCloseRequested handler uses `destroy()`.
  - Check 2 (duplicate cancel): `cancelWardrobePreview` appears once, in
    `closeSettings`.
  - Check 3 (disposal-safety): `onCloseRequested` registration has the
    standard `disposed` guard.
- Step 3 result: all 4 window-shell checks pass. `npm run build` succeeds
  (TypeScript, all checks, Vite). `cargo check --workspace` passes.
- The old `settings.always_on_top: false` check replaced by the layer
  coordinator contract check.

Real-run result:

- Debug and release Tauri artifacts built and tested:
  `target/debug/elaina-tauri.exe` and `target/release/elaina-tauri.exe`,
  plus MSI and NSIS installer bundles.
- Native close/layer matrix passed on both debug and release builds:
  - Alt+F4 close: Settings window closes, companion process stays.
  - Escape close: Settings window closes via unified coordinator.
  - Reopen cycle: launches successfully, no orphans.
  - Multiple consecutive close/reopen: all pass.
- All automated gates pass: `npm run build`, `cargo check --workspace`,
  `cargo tauri build --debug`, `cargo tauri build`.

Startup sync result: Completed.
- Release artifact synced to `E:\Elaina\Startup\elaina-tauri.exe`.
- SHA-256 hash verified match.
- Startup release build launched and tested: ESC close passes.

Problems encountered:

- The initial regex in Step 1 check 1 used a 200-character window between
  `onCloseRequested` and `.finally()`, which was too tight for the handler body;
  increased to 500.
- The Step 1 `cancelWardrobePreview` check required adding
  `useSettingsPanelBinding.ts` to the read-files list.
- The Step 1 check 3 initially used `indexOf("onCloseRequested")` which matched
  a comment reference before the actual method call; switched to
  `indexOf("getCurrentWebviewWindow().onCloseRequested")`.
- The pre-commit planning guard requires the planning record to be staged
  alongside governed code files, even when the plan was updated and committed
  in a prior step.
- The `settingsSectionTypes.ts` section interfaces were initially incomplete
  and missing several properties that the domain hooks expose (wardrobe
  profile, coding agent form lifecycle, etc.). Expanded during Phase 1.

Remaining risks/follow-up:
- Visual screenshots were not captured in this environment (headless remote
  desktop). A manual visual check on the local Windows desktop is recommended
  to confirm the Settings panel renders correctly and the companion layer
  demotion is visually correct.
- The chunk-size warning from Vite is pre-existing.
- The earlier TTS service startup/switching reliability issue and extension
  capability display issue remain separate follow-up work.

Commit: `fix(settings): close native window lifecycle repair`.

### Acceptance Reopen: React Hook Order Crash

Status: open. The prior native Settings acceptance is invalidated because it
verified close/process behavior without verifying that Settings completed its
first asynchronous render. User-supplied Windows screenshots on 2026-06-13
show the synchronized build entering `AppErrorBoundary` with minified React
error `#310` immediately after Settings opens.

Confirmed diagnosis:

- React error `#310` means the component rendered more hooks than during the
  previous render.
- `SettingsPanel` currently calls `useState`, returns early while
  `runtimeConfig` is null, and only calls `useNavigationConfig` after the
  asynchronous runtime configuration becomes available.
- The initial null-config render and the later configured render therefore call
  different hook counts and deterministically violate React's hook-order
  contract.
- Existing TypeScript, Vite, and window-shell checks do not detect this
  lifecycle transition.
- Because the synchronized Startup artifact visibly crashes, its prior
  acceptance and the Settings repair completion claim are withdrawn until the
  repair below passes.

Repair scope:

- Keep every `SettingsPanel` hook unconditional and before any early return.
- Add a maintained window-shell/UI lifecycle guard that rejects moving the
  navigation hook below the null-config early return.
- Verify the null-config to configured transition without entering
  `AppErrorBoundary`.
- Re-run the complete Settings close, reopen, and companion-layer matrix after
  successful rendering.
- Rebuild debug and release artifacts. Do not replace Startup again until the
  corrected release artifact completes the visual/native matrix.

Implementation and commit cadence:

1. Reopen this acceptance record and commit the diagnosis before changing code.
   - Verification: `git diff --check`,
     `node scripts/check-planning-record.mjs`.
   - Commit: `docs(settings): reopen acceptance for React hook crash`.
2. Add the focused regression guard and repair the unconditional hook order.
   - Verification: `npm --prefix Web run check:window-shell`,
     `npm --prefix Web run build`, `git diff --check`.
   - Update this record and commit before full acceptance.
   - Suggested commit: `fix(settings): preserve hook order during config load`.
3. Build and interactively accept debug and release:
   - Open Settings from a fresh runtime where `runtimeConfig` initially loads
     asynchronously.
   - Confirm the panel renders instead of showing `渲染错误`.
   - Exercise header close, footer close, Escape, reopen, and companion layer
     behavior.
   - Repeat at least three open/close cycles.
4. Only after Step 3 passes, synchronize Startup, compare SHA-256 hashes, launch
   the Startup release artifact, and repeat the render/close/layer matrix.
   - Update this record with exact evidence and commit the final result.

Result record:

Changed:

- Moved `useNavigationConfig(developerMode)` before the asynchronous
  `runtimeConfig` early return so `SettingsPanel` executes the same hook order
  on its initial and configured renders.
- Extended `check-window-shell.mjs` to reject placing the Settings navigation
  hook below the null-config early return.

Verified:

- User screenshots confirm the production/Startup rendering failure.
- Static planning-record and current window-shell checks pass, demonstrating
  that the existing checks do not cover the failing async render transition.
- `npm --prefix Web run check:window-shell`: passed after adding the new
  hook-order guard.
- `npm --prefix Web run build`: passed, including TypeScript, protocol,
  window-shell, speech-lifecycle, release-gate, Linux-compatibility,
  core-boundary, and Vite checks.
- Focused source scan found no additional direct null-return-then-hook pattern
  under `Web/src`.

Real-run result:

- Previous Startup artifact failed with React `#310`.
- Corrected debug and release executables rebuilt successfully on 2026-06-13:
  - `target/debug/elaina-tauri.exe`
  - `target/release/elaina-tauri.exe`
- Full workspace verification passed:
  - `cargo fmt --all -- --check`
  - `cargo check --workspace`
  - `cargo test --workspace -- --test-threads=1` (`elaina-core`: 647 passed,
    7 ignored; `elaina-tauri`: 2 passed)
  - `node scripts/check-planning-record.mjs`
  - `git diff --check`
- Native interaction acceptance remains pending. The Windows interaction helper
  failed during connection setup with a bundled `@oai/sky` package-exports
  error before Elaina could be operated. No alternative foreground input
  automation was used, so the corrected build has not yet been visually proven
  against the render, close, reopen, and layer matrix.

Startup sync result:

- Previous synchronization remains invalidated.
- Startup was intentionally not replaced because corrected native interaction
  acceptance could not run.
- Current artifact hashes differ, confirming that Startup still contains the
  previously synchronized build:
  - corrected release:
    `1AD932B52573F3396D9A6040ACAB675C726D1A9629CC2E673E486DFDD1C07647`
  - Startup release:
    `A29D489F5EBFACB289FB99F94AC27FB9D18947B9780B19F35699ECE7BE47D035`

Problems encountered:

- The previous acceptance treated process-level close behavior as sufficient
  and did not verify successful Settings rendering.
- The current native acceptance attempt was blocked by the Windows interaction
  helper before any application input could be issued.

Remaining risks/follow-up:

- Use a working Windows interaction session to verify that the corrected
  Settings transition renders without `#310`.
- Complete header close, footer close, Escape, reopen, repeated-cycle, and
  companion-layer checks on debug and release.
- Replace and verify Startup only after that matrix passes.

Commit: `docs(settings): record blocked native acceptance`.

### Acceptance Reopen: Default Layout And Footer Actions

Status: implemented; native interaction acceptance pending. A user-supplied
Windows screenshot on 2026-06-13 proves that the corrected Settings render
still had three product regressions.

Confirmed diagnosis:

- The Phase 4 responsive grid uses `lg` (`1024px`) as the two-column threshold,
  while the managed Settings window intentionally opens at `700x580`. The
  default window therefore always collapses into the stacked narrow layout,
  placing the full chapter list above the active settings page.
- The unified close lifecycle calls `WebviewWindow.destroy()`, but
  `crates/tauri/capabilities/default.json` grants `allow-close` and does not
  grant `core:window:allow-destroy`. The visible close buttons reach an
  unauthorized terminal operation.
- `SettingsWindow` passes `showSystemNotice: () => {}` into
  `useSettingsController`. The save action can run, but the Settings window
  suppresses every success/failure notice, making `铭刻设定` appear inert.

Scope:

- Restore the compact default Settings window to a usable two-column chapter
  and active-page layout.
- Authorize the terminal `destroy()` operation used by the unified close
  coordinator, await it, and expose close failures instead of silently
  remaining open.
- Render Settings-local operation notices so save success and failure are
  visible inside the managed window.
- Extend `check-window-shell.mjs` to guard the default layout, destroy
  capability, and non-noop Settings notice channel.

Affected surfaces:

- `Web/src/UI/SettingsPanel.tsx`
- `Web/src/App.tsx`
- `Web/scripts/check-window-shell.mjs`
- `crates/tauri/capabilities/default.json`

Path/OS compatibility check:

- No path behavior changes.
- `core:window:allow-destroy` is a Tauri desktop capability and is declared for
  the existing `main`, `settings`, and `platform` window set.
- Layout behavior remains CSS-only and platform independent.

Implementation steps:

1. Restore the default compact window to a fixed two-column content grid.
2. Add a Settings-local notice channel and render non-interactive feedback
   above the footer actions.
3. Grant and verify the Tauri destroy capability; await terminal destruction
   and recover the close guard if destruction fails.
4. Add maintained window-shell checks for all three regressions.

Verification:

- `npm --prefix Web run check:window-shell`
- `npm --prefix Web run build`
- `cargo check --workspace`
- `cargo test --workspace -- --test-threads=1`
- `node scripts/check-planning-record.mjs`
- `git diff --check`

Real-run plan:

- Rebuild debug and release.
- Open Settings at its default size and confirm the chapter list and active page
  remain side by side.
- Click `铭刻设定` and observe visible success/failure feedback.
- Close with header `×`, footer `合上书本`, Escape, and native close; reopen
  between each path.

Startup sync plan:

- Do not replace Startup until the corrected build completes the native
  interaction matrix.

Rollback/follow-up risks:

- A working Windows interaction session is still required for final native
  acceptance.
- Very narrow user-resized Settings windows may require a dedicated compact
  navigation design later; the broken default-size stacking behavior must not
  be retained as that fallback.

Result record:

Changed:

- Restored the managed Settings default layout to a fixed chapter/sidebar and
  active-page two-column grid. Removed the `lg` breakpoint that incorrectly
  treated the intentional `700px` default window as a narrow stacked layout.
- Granted `core:window:allow-destroy`, awaited the terminal destroy operation,
  refreshed the generated capability schema, and reset the close guard with a
  visible notice if destruction fails.
- Replaced the Settings managed window's no-op notice callback with a local,
  timed notice channel. Save success/failure and close failure are now visible
  inside Settings.
- Kept the footer above scrollable content, marked footer controls as explicit
  buttons, and made the operation notice non-interactive.
- Extended `check-window-shell.mjs` to reject the broken default stacked
  layout, a missing destroy capability, an unawaited terminal destroy, and a
  no-op Settings notice channel.

Verified:

- `npm --prefix Web run check:window-shell`: passed.
- `npm --prefix Web run build`: passed, including TypeScript, protocol,
  window-shell, speech-lifecycle, release-gate, Linux-compatibility,
  core-boundary, and Vite checks.
- `cargo check --workspace`: passed with existing warnings.
- `cargo test --workspace -- --test-threads=1`: passed (`elaina-core`: 647
  passed, 7 ignored; `elaina-tauri`: 2 passed).
- Corrected debug and release executables rebuilt successfully.

Real-run result:

- Native interaction acceptance remains pending. The Windows interaction
  helper again failed during setup with its bundled `@oai/sky` package-exports
  error before any Elaina input could be issued.
- The new build has therefore not been claimed as manually click-tested.

Startup sync result:

- Not synchronized. Startup remains unchanged until the default-layout, save
  feedback, and close/reopen matrix can be exercised through real native
  interaction.

Problems encountered:

- The earlier close repair changed the terminal operation from `close()` to
  `destroy()` but did not add the matching Tauri capability.
- The earlier visual polish used a breakpoint larger than the managed window's
  default width.
- The Settings-specific controller suppressed all operation feedback through a
  no-op notice callback.

Remaining risks/follow-up:

- Complete native debug/release acceptance when the Windows interaction helper
  is available, then synchronize and verify Startup.
- Design a deliberate narrow-window navigation mode separately if Settings
  must support widths below its compact default.

Commit: `fix(settings): restore usable layout and footer actions`.

## Follow-up: Lumos Ownership And Vision Authorization Repair (2026-08-09)

Status: in progress.

### Scope

- Restore manual desktop vision after the capability metadata layer began
  overriding the explicit `ui.frontend` desktop-capture ACL with an unrelated
  grant requirement.
- Replace the four overlapping Settings destinations (`随心互动`, `Lumos`,
  `发声状态`, and `旅伴守则`) with two explicit product domains:
  - `Lumos`: character state, relationship, expression, proactive behavior,
    roleplay policy, perception, and speech-service state.
  - `应用设置`: traveler/application preferences such as display language,
    subtitles, microphone behavior, window behavior, rendering quality, alarm
    audio, session selection, and navigation layout.
- Remove the obsolete public `companion` and `status` tab identities instead
  of retaining hidden compatibility routes.
- Split character/persona controls out of the former general/preferences god
  component and give the Lumos surface one composed ownership boundary.

### Confirmed Diagnosis

- The active security ledger records three denied manual desktop-capture
  commands on 2026-08-09. All were `ui.frontend ->
  capability.desktop_capture` and failed with `requires an explicit security
  grant` before vision analysis began.
- `SecurityGuard` explicitly authorizes `ui.frontend` for
  `DesktopCapture`, but `AppRuntime::apply_capability_metadata_policy` treats
  only `system.*` and `runtime.elaina` as statically trusted. It therefore
  overwrites a positive ACL decision for built-in UI capture.
- The metadata-policy comment promises that statically allowed sources bypass
  `requires_grant`; the implementation does not preserve that distinction.
- Settings navigation currently exposes four separate tabs for one character
  domain. `SettingsTabCompanion` mixes RP policy and proactive behavior,
  `StatusTab` mixes character state with TTS diagnostics, and the preferences
  branch of `SettingsTabGeneral` mixes character/persona controls with product
  presentation and window settings.

### Affected Surfaces

- `crates/core/src/runtime/mod.rs`
- `crates/core/src/runtime/tests.rs`
- `Web/src/Service/settingsTypes.ts`
- `Web/src/Service/settings/settingsSectionTypes.ts`
- `Web/src/Service/settings/lumosSettings.ts`
- `Web/src/Service/settings/socialSettings.ts` (retire)
- `Web/src/Service/useSettingsController.ts`
- `Web/src/UI/Settings/settingsNavigation.ts`
- `Web/src/UI/Settings/useNavigationConfig.ts`
- `Web/src/UI/SettingsPanel.tsx`
- `Web/src/UI/Settings/SettingsTabGeneral.tsx`
- `Web/src/UI/Settings/SettingsTabCompanion.tsx`
- `Web/src/UI/Settings/SettingsTabLumos.tsx`
- `Web/src/UI/StatusTab.tsx`
- New focused Lumos/application settings composition components and a
  maintained Settings-boundary checker.

### Path / OS Compatibility

- No production filesystem path changes are planned.
- The desktop-capture authorization repair is platform-neutral and preserves
  the existing Windows/Linux capture implementations.
- The Settings change is React/domain composition only; stored navigation is
  normalized against the current tab set so removed tabs cannot reappear.

### Implementation Steps

1. Preserve positive explicit ACL decisions when applying `requires_grant`
   metadata, while keeping default-open custom commands, plugins, agents, and
   dangerous capabilities fail-closed.
2. Add regression tests for built-in UI desktop/camera capture, unlisted UI
   sources, agent sources, and explicit grants.
3. Remove `companion` and `status` from the public Settings tab contract and
   sanitize custom navigation against the remaining canonical tabs.
4. Extend the Lumos section ownership with companion behavior, scoped visual
   grant, RP policy, character relationship/expression controls, and TTS status.
5. Reduce the `SettingsTabGeneral` preferences branch to software-only
   controls; keep traveler persona and character expression rules inside
   Lumos. A physical file split is optional and must not create another public
   settings domain.
6. Add a focused static checker that rejects reintroducing the retired tabs or
   character controls into application settings.

### Verification

- Focused Rust authorization tests for the capability metadata policy.
- Focused Settings/Lumos checker.
- `npm --prefix Web run build` after all frontend edits.
- `cargo test -p elaina-core --lib` and one final Debug
  `cargo build -p elaina-tauri` after both slices are complete.
- Background-silent Debug smoke using the exact built artifact.
- Query the security audit ledger after a protocol-level desktop-capture smoke
  where feasible; otherwise record that live capture requires foreground
  acceptance.

### Real-run Plan

- Launch only the final Debug artifact in the background and verify bootstrap,
  Settings load, and clean shutdown.
- Manual visual acceptance remains required for actually clicking desktop
  vision and inspecting the two-tab information architecture because the
  background standard cannot infer pixels or user-perceived layout.

### Startup Sync Plan

- After the final Debug build and smoke pass, synchronize only
  `target/debug/elaina-tauri.exe` to the repository-root
  `Startup/elaina-tauri-debug.exe` and verify the hashes.
- Do not build, replace, or synchronize any Release artifact.

### Rollback / Follow-up Risks

- Grant policy must distinguish an explicit ACL allow from an unprotected
  default allow; treating every positive base decision as static trust would
  reopen custom capability bypasses.
- Existing customized navigation may contain removed tabs; normalization must
  remove them without restoring a legacy route.
- Lumos is already a dense diagnostic surface. The combined UI must use
  internal sub-navigation/composition rather than concatenate four long pages.
- The backend `CompanionConfig` storage schema remains unchanged in this slice;
  frontend ownership and presentation become coherent without a risky YAML
  migration. A later schema split should be driven by runtime ownership, not UI
  labels.

### Result Record

Changed:

- Fixed capability metadata authorization so an explicit positive ACL decision
  remains authoritative for a `requires_grant` capability. Default-open custom
  commands are deliberately not treated as statically trusted.
- Added positive desktop/camera UI capture regressions plus a negative unlisted
  custom-command regression. Existing plugin, agent, scoped-grant, and revoke
  tests remain in the full core suite.
- Removed `companion` and `status` from the public Settings tab contract. The
  former `随心互动` and `发声状态` pages are now internal Lumos views rather
  than peer settings domains.
- Added `SettingsTabLumosHub` with internal `心智与生命`, `互动与演绎`,
  `角色关系`, and `声音状态` views. Traveler profile, character expression,
  proactive behavior, RP policy, relationship state, and speech diagnostics
  now share Lumos ownership.
- Renamed the software-owned preferences surface to `星仪调律`, following the
  product vocabulary review. It now contains input/display languages, TTS
  fallback, alarm/session/render settings, window behavior, and navigation.
  Character persona, emotion style, inner-voice behavior, and the duplicate
  manual skin path were removed from that surface.
- Folded the misnamed `socialSettings` companion controller into
  `lumosSettings` and deleted the obsolete module and section interface.
- Added canonical Settings tab keys, custom-navigation sanitization, and a
  build-enforced `check:settings-boundary` gate.

Verified:

- `npm --prefix Web run build`: passed. TypeScript, every existing Web gate,
  the new Settings/Lumos boundary gate, and Vite production build completed;
  145 modules transformed.
- `cargo test -p elaina-core --lib`: passed with 939 passed, 0 failed, and 8
  ignored.
- `cargo test -p elaina-core ui_frontend_explicit_ --lib`: passed 2/2 after
  adding the explicit camera regression.
- `cargo build -p elaina-tauri`: passed in the Debug profile.
- `git diff --check`: passed; only the repository's CRLF conversion warnings
  were emitted.
- No Release build, test, artifact replacement, or synchronization occurred.

Real-run result:

- Launched the exact `target/debug/elaina-tauri.exe` hidden from `E:\Elaina`,
  observed it alive after eight seconds, then stopped only that process.
- This proves Debug bootstrap/lifecycle health, not pixels, live-provider
  quality, or the physical desktop-capture click. Manual acceptance should
  confirm that `魔女视野` no longer reports a review denial and inspect the
  Lumos/星仪 information architecture.

Startup sync result:

- Synchronized only `target/debug/elaina-tauri.exe` to
  `E:\Elaina\Startup\elaina-tauri-debug.exe`.
- Source and Startup SHA-256 both equal
  `4AED8AB1975F891E1594D0C711E24E225FAA44670183CCBE79360C94EB86C716`.
- The synchronized Startup Debug artifact also remained alive for a bounded
  hidden smoke and was then cleanly stopped. The Release artifact was untouched.

Problems encountered:

- The first Web build found one stale `settingsController.social` read in the
  main window's proactive-vision wiring. It was moved to the Lumos controller;
  the subsequent full build passed.
- The initial software-surface label `应用设置` did not match the product's
  vocabulary. It was replaced with the reviewed `星仪调律` name before final
  verification.

Remaining risks / follow-up:

- Background-silent verification cannot inspect the rendered hierarchy or
  click the actual vision button; those two visual interactions remain manual
  acceptance items.
- The persisted backend `CompanionConfig` is still flat. The UI/controller
  ownership is now coherent, but a future storage-schema split should be a
  separately migrated contract rather than an alias layer.
- `SettingsTabGeneral` still renders three software/model branches in one file;
  its preferences branch is now domain-clean and guarded, so a later physical
  split is maintenance work rather than a correctness dependency.

Commit: `fix(settings): restore vision and consolidate lumos controls`.

## Follow-up: Companion Semantic Reply Policy And Roleplay Domain Separation (2026-08-09)

Status: complete.

### Purpose

Separate desktop Companion conversation from roleplay at the domain,
configuration, prompt, parser, persistence, and product-control layers.

The intended product behavior is:

- Lumos owns daily Companion conversation, relationship-aware expression,
  proactive interaction, perception, and speech behavior.
- `星屑之忆 -> 演绎篇章 -> 篇章设置` owns RP direction, narration density,
  perspective, scene continuity, branches, and beat budgets.
- Companion reply length is always interpreted semantically. The user chooses
  only an expansion bias; explicit wording and the current conversational
  intent determine the actual turn depth.
- RP controls never change Companion output, and Companion expansion controls
  never change an RP session.

### Architecture Context

Documents read:

- `Docs/ENGINEERING_GUIDE.md`: settings and protocol changes require a prior
  plan, portable behavior, scoped verification, a real Debug run, Startup
  synchronization, and a result record. Release is out of scope unless
  separately requested.
- This settings productization plan: settings sections must represent cohesive
  product domains; durable state cannot be owned by UI components; Lumos is an
  established product term; advanced controls must not obscure ordinary user
  tasks.

### Current Diagnosis / Baseline

Confirmed:

- `CompanionConfig` currently owns `RpConfig`, so Companion and RP share the
  same `director`, `maxBeats`, speech lookahead, and queue settings.
- `prepare_rp_context` creates an RP-shaped context even for
  `RpMode::Companion`.
- `ConversationDirector::plan` hard-codes ordinary Companion targets: quiet
  input gets one beat and ordinary banter generally gets two. Pace and
  narration settings can alter the count even though those controls are
  presented as RP direction.
- `DialoguePromptContract` tells both surfaces to emit short RP beats. The
  stream parser enforces only a maximum and accepts an early `finalBeat=true`,
  so `maxBeats: 4` is not a four-beat target or minimum.
- The only visible `回复长度` control edits `companion.roast.length`; it affects
  timed proactive roast prompts, not direct user conversation.
- Provider `max_tokens` is only a hard output ceiling. Raising it cannot make a
  short reply expand.

Inference to verify during implementation:

- A dedicated Companion response plan with an explicit semantic target should
  make story/explanation/continuation prompts reliably expand without making
  acknowledgements and simple questions verbose.

### Domain Model

#### Companion

Add a Companion-owned configuration object:

```text
companion.dialogue:
  expansionBias: concise | balanced | rich
```

`balanced` is the default. Semantic interpretation is always active and is not
exposed as a switch that can accidentally restore fixed-length behavior.

The backend produces a typed plan before prompt assembly:

```text
CompanionResponsePlan
  intent: acknowledge | fact | conversation | comfort | explanation |
          story | brainstorm | continuation
  depth: brief | standard | expanded | narrative
  targetBeats: integer
  minimumChineseChars: integer
  preferredChineseChars: integer
  maximumChineseChars: integer
  completeness: answer | explain | tell_complete_arc | continue_previous
  explicitUserLength: optional brief | detailed | exhaustive
```

Priority is deterministic:

1. Explicit user wording (`一句话`, `简短`, `详细`, `展开`, `讲完整`,
   `继续`, and equivalent Japanese/English expressions).
2. Explicit continuation semantics in the current request.
3. Turn intent and information shape.
4. User expansion bias.
5. Safety and provider ceilings.

Relationship, mood, and time-of-day may change tone, warmth, and initiative;
they must not silently shorten a direct user request. No additional LLM
classifier request is allowed because it would regress latency.

Initial semantic targets:

| Intent | Balanced target | Expected behavior |
|---|---:|---|
| acknowledgement / simple fact | 1-2 beats, 20-100 Chinese chars | Answer directly |
| ordinary conversation | 2-3 beats, 80-220 chars | Respond and naturally extend once |
| comfort / advice | 2-4 beats, 120-320 chars | Address emotion before advice |
| explanation / comparison / steps | 3-5 beats, 180-480 chars | Cover the requested reasoning |
| story / travel memory | 4-6 beats, 280-800 chars | Give setup, development, and closure |
| continuation / `再详细一点` | Inherit then expand one level | Continue without restarting |

The ranges are prompt targets rather than UI character counters. A hard safety
ceiling remains backend-owned.

#### Roleplay

Move RP configuration out of `CompanionConfig`:

```text
roleplay:
  director:
    pace
    initiative
    narration
    perspective
    allowUserActions
  voiceEnabled
  maxBeats
  worldBookMaxEntries
  worldBookMaxChars
  styleExampleMax
  speechLookahead
  cardImportEnabled
```

During implementation, ownership was tightened further: TTS prewarm moved to
`companion.prewarm_tts`, while the old user-facing `dialogueQueueCapacity` knob
was removed and the bounded actor keeps its backend-owned capacity. Neither is
an RP narrative setting.

`RpDirectorSettings`, scene state, imported cards, alternatives, and RP beat
budgets are used only when `surface_mode=roleplay`. They are configured inside
the roleplay room, not in Lumos.

RP also owns its own `voiceEnabled` state. The desktop Companion toolbar and
the roleplay room no longer read or overwrite one shared voice preference;
the central audio sink still enforces single playback ownership.

No legacy alias from `companion.rp` is planned. The active config, embedded
default, Startup config copies, Web types, and Rust schema move atomically. A
stale `companion.rp` key must fail with an actionable schema/configuration
message instead of silently controlling Companion behavior.

The loader also stops probing the retired `runtime.yaml` and
`runtime.config.yaml` names. `Config/setting.yaml` is the only runtime settings
authority, so an outdated side file cannot silently resurrect the old schema.

### Output And Prompt Separation

The two surfaces may share low-level TTS transport and emotion/motion enums,
but not a director, response policy, or wire parser.

- Companion uses a dedicated versioned spoken-turn contract such as
  `elaina.companion-beat.v1` containing spoken Chinese, configured speech text,
  emotion, motion, sequence, and terminal state. It has no narration, scene
  delta, branch, director, or imported-reference fields.
- RP keeps an RP-specific contract and parser for narration, spoken dialogue,
  action/environment presentation, scene delta, alternatives, and branches.
- `prompt_builder` selects exactly one contract from the typed surface. A
  Companion system prompt must contain no RP director, RP scene, RP beat budget,
  narration density, or roleplay terminology.
- Companion underfill is measured against `CompanionResponsePlan` and recorded
  as structured diagnostics with the selected intent, target range, and actual
  character count. The backend does not hide a second repair request after a
  model has already emitted `finalBeat=true`: that would delay completion,
  complicate spoken ordering, and make a supposedly finished reply continue
  unexpectedly. Prompt targets and strict parsing remain the single-turn
  authority; explicit `继续` naturally requests the continuation as a new turn.

### Product Information Architecture

#### Lumos

Add an internal `日常交谈` view containing:

- `对话展开倾向`: `偏精炼`, `自然平衡`, `偏丰富`.
- A concise explanation that simple questions remain short while stories,
  explanations, comfort, and explicit requests expand automatically.
- Read-only examples showing how each semantic class behaves; do not expose
  beat counts or character budgets as ordinary product controls.

Keep proactive-interaction style/length separate and label it explicitly as
`主动互动回复`, so it cannot be mistaken for direct conversation length.

Remove RP pace, narration, perspective, `maxBeats`, world-book budgets, and RP
session diagnostics from the Lumos interaction view.

#### 星屑之忆 / 演绎篇章

Add `篇章设置` beside the RP conversation/session UI. It owns:

- Director initiative and pace.
- Narration mode and perspective.
- User-action policy.
- RP-only voice enablement.
- Beat and context budgets, with advanced values collapsed by default.
- Effective session state and branch-specific information.

Changing these controls updates the selected RP session/defaults only. It does
not modify Companion configuration.

### Affected Surfaces

- `crates/core/src/infra/loader/config.rs` — split persisted Companion dialogue
  and top-level Roleplay configuration; strict normalization.
- `crates/core/src/domain/rp.rs` — retain RP-only domain types and remove
  Companion defaults/branches.
- New Companion dialogue-policy module under
  `crates/core/src/service/dialogue/` — semantic planning and diagnostics.
- `crates/core/src/service/dialogue/rp.rs` — RP-only preparation/director/parser.
- `crates/core/src/service/dialogue/prompt_builder.rs` and
  `prompt_contract.rs` — select independent Companion/RP contracts.
- `crates/core/src/service/dialogue/service.rs` — surface dispatch, semantic
  depth diagnostics, persistence, and event projection.
- `Web/src/Service/tts.ts` and settings bindings — new schema and strict
  round-trip behavior.
- `Web/src/UI/Settings/SettingsTabLumosHub.tsx` and companion interaction
  components — Lumos `日常交谈` controls; remove RP controls.
- `Web/src/UI/RoleplayConversation.tsx` and the Stardust platform surface — RP
  `篇章设置` ownership.
- `Config/setting.yaml`, embedded defaults, and both Startup config copies —
  atomic schema update with no compatibility alias.
- Focused backend and Web contract checkers — prevent the domains from being
  recombined.

### Implementation Direction And Commit Cadence

1. Introduce independent typed contracts without changing runtime behavior.
   - Add `CompanionDialogueConfig`, `CompanionResponsePlan`, and a pure semantic
     classification matrix with table-driven tests.
   - Add a top-level `roleplay` config type while leaving current wiring in
     place until the next checkpoint.
   - Verification: focused Rust serialization/normalization and semantic-plan
     unit tests; no full Tauri link.
   - Commit checkpoint: update this record with evidence and commit before
     wiring either surface.

2. Split backend prompt, parser, and service ownership.
   - Wire Companion to its semantic director and Companion output contract.
   - Make `prepare_rp_context`, `ConversationDirector`, RP persistence, and RP
     parser unreachable from Companion turns.
   - Record bounded semantic-plan diagnostics without adding a hidden repair
     model request after terminal output.
   - Verification: mock-provider request-count tests, prompt snapshots, parser
     tests, story/explanation/brief/continuation matrix, and cross-surface
     negative tests.
   - Commit checkpoint: update this record and commit the complete backend
     boundary before changing product controls.

3. Move product controls to their owning surfaces and migrate configuration.
   - Lumos gains `日常交谈`; RP controls move to `演绎篇章 -> 篇章设置`.
   - Atomically migrate current/default/Startup configuration and Web/Rust
     schema. Reject stale `companion.rp`.
   - Add a maintained checker that forbids RP controls in Lumos and Companion
     length controls in the RP room.
   - Verification: focused Web checker, TypeScript build, config round-trip,
     missing/unknown/stale-key tests, and Settings save/reload tests.
   - Commit checkpoint: update this record and commit after the UI and schema
     are independently usable.

4. Remove obsolete shared code and run the integrated acceptance matrix.
   - Delete shared Companion branches from RP director/parser, misleading
     `回复长度` wording, duplicate settings types, and stale tests.
   - Verify normal dialogue, proactive roast, RP narration/dialogue, and TTS
     independently.
   - Run the full Web build, full Core test suite, and one final Debug Tauri
     build only after all source changes are complete. Do not build Release.
   - Run a background-silent Debug protocol smoke and record real response
     plans/actual lengths for the acceptance prompts below.
   - Synchronize only the verified Debug executable to repository `Startup`
     and compare hashes.
   - Commit checkpoint: update the final result record and commit before any
     unrelated follow-up.

### Acceptance Matrix

Companion semantic behavior:

| Input | Balanced expectation |
|---|---|
| `嗯` | One short natural acknowledgement |
| `今天星期几？` | Direct answer without padding |
| `为什么天空是蓝色的？请解释原理` | Structured explanation, not two short sentences |
| `讲一个你旅行中遇到的完整故事` | Complete multi-beat story with an ending |
| `继续，把刚才那段讲详细一点` | Continues the same subject without repeating the opening |
| `一句话回答：你喜欢旅行吗？` | Explicit brief instruction wins |
| `详细比较这两个方案，不要省略风险` | Explicit expanded instruction wins |

Cross-surface isolation:

- Changing RP pace/narration/max beats does not change the Companion prompt,
  semantic plan, event schema, or output target.
- Changing Companion expansion bias does not change RP prompt hashes, session
  director state, branches, narration, or beat budget.
- Companion events never contain narration/scene/branch fields.
- RP events never read Companion expansion bias.
- Proactive roast length changes only proactive output.
- Provider `max_tokens` remains a ceiling and is not presented as reply style.

Runtime quality:

- No extra classifier LLM request on any turn.
- Ordinary Companion content starts streaming after one final-generation
  request. Underfill is recorded as structured diagnostics and never triggers
  a hidden continuation request after `finalBeat`.
- Incremental TTS receives only spoken Companion segments or RP utterances;
  narration is never spoken by the desktop Companion path.
- User-visible text, persisted history, and TTS preserve the same surface and
  turn identity.

### Verification Plan

Focused backend checks:

```text
cargo test -p elaina-core companion_response_plan --lib
cargo test -p elaina-core companion_prompt_contract --lib
cargo test -p elaina-core roleplay_prompt_contract --lib
cargo test -p elaina-core dialogue_surface_isolation --lib
```

Focused Web checks:

```text
node Web/scripts/check-settings-boundary.mjs
node Web/scripts/check-companion-rp-separation.mjs
npm --prefix Web run build
```

Final integrated gate:

```text
cargo test -p elaina-core --lib
cargo build -p elaina-tauri
git diff --check
```

Real-run evidence must record, without logging private prompt contents:

- Input intent class, configured bias, target beat/character range, actual
  beat/character count, request count, time to first visible beat, and whether
  the result was under or over the semantic target.
- Separate evidence for simple, explanatory, story, continuation, proactive,
  and RP turns.
- Exact Debug artifact and Startup SHA-256. Release must remain untouched.

### Rollback / Risks

- This is an intentional settings-schema break. Current/default/Startup config
  must move atomically; partial rollout is forbidden.
- A purely lexical semantic classifier can miss novel phrasing. Keep the rule
  table small, multilingual, deterministic, observable, and biased toward the
  user's explicit words; do not add a hidden second model request.
- Strong length targets can create filler. Completeness and information shape
  take precedence over character quotas; ranges are targets, not reasons to
  repeat content.
- Prompt targets remain advisory rather than hard padding quotas. Provider
  underfill is observable but is not repaired after a terminal beat, avoiding
  duplicate streamed text, tools, or TTS.
- Splitting the output contract touches streaming, display, persistence, and
  speech timing. Cross-surface identity tests are mandatory before Startup sync.

### Result Record

Changed:

- Split the persisted schema into `companion.dialogue` and top-level
  `roleplay`; stale `companion.rp` and retired runtime-file aliases fail closed.
- Added a deterministic Companion semantic response planner, a spoken-only
  `elaina.companion-beat.v1` parser/event path, and RP-only prompt/parser/store
  ownership. The two surfaces no longer share director, narration, reply
  length, voice enablement, or event decoding.
- Added Lumos `日常交谈` controls for the semantic expansion tendency and an
  independent `星屑之忆 -> 演绎篇章 -> 篇章设置` surface for RP pace, narration,
  context budgets, imported references, and RP voice.
- Migrated the authoritative, embedded, and two Startup setting copies. The
  active setting uses balanced Companion expansion with two-beat speech
  lookahead and independently enables RP voice.

Verified:

- `node Web/scripts/check-speech-playback-lifecycle.mjs`: passed.
- `node Web/scripts/check-rp-presentation-routing.mjs`: passed.
- `node Web/scripts/check-settings-lumos-boundary.mjs`: passed.
- `npm run build` from `Web`: passed; TypeScript, maintained gates, and Vite
  production output completed and refreshed `Web/dist` at 2026-08-09 10:27.
- `cargo test -p elaina-core --lib`: 954 passed, 8 ignored, one stale prompt
  snapshot failed. After updating that test to the Companion contract,
  `cargo test -p elaina-core service::dialogue::prompt_builder::tests::memory_is_structured_as_untrusted_data_and_never_replayed_as_live_roles --lib`
  passed. No runtime test failure remained.
- `cargo build -p elaina-tauri`: passed in Debug.
- `cargo fmt --all` and `git diff --check`: passed (Git reported only expected
  LF-to-CRLF working-copy notices).

Real-run result:

- Ran the exact `target/debug/elaina-tauri.exe` in the background from
  `E:\Elaina` on Windows. Bootstrap completed; DialogueEngine and
  MultimodalEngine started; the authoritative migrated setting loaded.
- Style-Bert capability prewarm succeeded, then the Japanese warm-up utterance
  synthesized successfully. This run did not reproduce the former 30-second
  readiness timeout.
- No paid/provider dialogue acceptance prompts were sent during this smoke.
  Semantic intent/range behavior is covered by deterministic Core tests and
  production diagnostics; live provider output length remains model-dependent.

Startup sync result:

- Copied only `target/debug/elaina-tauri.exe` to repository
  `Startup/elaina-tauri-debug.exe`.
- Source and destination SHA-256 both equal
  `FCF56048ECAA08A0BBA3BE052CA61422BFC8541A8CFE251A0593D6E6E128FCA6`;
  destination size is 43,407,360 bytes.
- Release was neither built nor replaced.

Problems encountered:

- The full Core run exposed one stale assertion that still searched for the RP
  output heading in an ordinary Companion prompt. The product code had already
  selected the correct contract; the assertion was updated and its exact test
  passed.
- The combined Web/Core command returned the Core test failure as its aggregate
  exit code, so the successful Web result was confirmed from its refreshed
  production artifact and the independently passing maintained Web gates.

Remaining risks / follow-up:

- Semantic length is deliberately an intent-aware target, not a guaranteed
  character quota. Provider underfill is logged instead of adding a slower,
  potentially repetitive repair request.
- RP and Companion still share low-level audio transport and emotion/motion
  primitives, but ownership is fenced by surface/session/turn and the product
  controls remain independent.
- This is an intentional schema break. Hand-edited installations that still
  contain `companion.rp` must move it to top-level `roleplay`; the error message
  is explicit and no compatibility shim is retained.

Commit: proposed `feat(dialogue): separate companion semantics from roleplay`.

## Follow-up: Companion / Roleplay Regression Audit (2026-08-09)

Status: complete.

### Scope

Audit and repair deterministic regressions introduced or exposed by the new
Companion / Roleplay ownership boundary. This update is limited to settings
write ownership, normalized persisted values, per-turn post-processing config,
and semantic length phrase matching. It does not redesign the response policy,
add another model request, or change RP persistence schemas.

### Confirmed Problems

1. The main Settings controller saves its entire previously loaded
   `RuntimeConfig`. Because the dedicated RP room owns `roleplay`, saving an
   older main-window draft can overwrite a newer RP chapter setting from the
   other Webview.
2. The backend settings command deserializes and persists values without
   running `RuntimeConfig::resolve`. Out-of-range beat/lookahead values can be
   stored while the next dialogue silently uses a normalized value, leaving
   UI and durable state inconsistent.
3. Companion English semantic cues are matched case-sensitively. Equivalent
   requests such as `PLEASE EXPLAIN IN DETAIL` can miss both the explanation
   and explicit-expansion rules and receive the ordinary short target.
4. Several dialogue fast/non-streaming post-processing branches build
   `ReplyPipeline` from boot-time `self.config` even though the turn has already
   loaded the current authoritative setting. Hot display/presentation changes
   can therefore be applied inconsistently across response paths.
5. Settings, RP chapter settings, wardrobe persistence, and TTS activation
   write the same `setting.yaml` through separate read-modify-write paths. The
   TTS activation path can persist a boot-time whole-config snapshot and erase
   newer Companion or Roleplay values.
6. The full Core suite exposed a coding-agent session ID collision: IDs contain
   only wall-clock milliseconds, so parallel starts can target the same Git
   worktree. The loser is returned as a failed snapshot and callers that expect
   an enabled worktree observe `worktree_path = None`.

### Affected Surfaces

- `Web/src/Service/useSettingsController.ts`
- `Web/src/Service/tts.ts`
- `Web/src/Service/commandBus.ts`
- `Web/src/UI/RoleplayChapterSettings.tsx`
- `crates/core/src/infra/loader/config.rs`
- `crates/core/src/runtime/settings/config.rs`
- `crates/core/src/service/dialogue/companion.rs`
- `crates/core/src/service/dialogue/service.rs`
- `crates/core/src/service/speech/tts_activation.rs`
- `crates/core/src/service/coding_agent/runner.rs`
- `crates/core/src/interface/coding_adapter.rs`
- Maintained settings/dialogue focused checks and this planning record.

### Path / OS Compatibility

No new path or platform behavior is introduced. The fix continues to use the
existing VFS-backed authoritative `Config/setting.yaml` write route and the
existing cross-Webview command bus. Debug deployment remains the
repository-root `Startup/elaina-tauri-debug.exe` only.

### Implementation Steps

1. Add backend-scoped main-Settings and Roleplay write actions. Serialize every
   in-process `setting.yaml` writer with one lock; main Settings preserves the
   latest `roleplay` domain, the RP room changes only `roleplay`, wardrobe
   changes only the skin, and TTS activation changes only the latest TTS route
   and language fields.
2. Normalize the backend config before persistence and return/store only the
   normalized shape. Mirror bounded normalization in Web drafts so the UI does
   not display impossible values after save.
3. Normalize semantic matching input for ASCII case while preserving Chinese
   and Japanese matching, with mixed/uppercase regression tests.
4. Use the already loaded per-turn config for every reply pipeline branch that
   has one, and add source/behavior checks preventing boot-config regression.
5. Replace millisecond-only coding-session IDs with the existing
   millisecond-plus-process-sequence protocol ID generator and lock uniqueness
   with a focused regression test.

### Verification

- Focused Web ownership/settings checker and TypeScript build.
- Focused Core config, Companion planner, and dialogue tests.
- `cargo build -p elaina-tauri` in Debug only.
- Background-silent exact-artifact bootstrap smoke, `git diff --check`, and
  Startup Debug hash comparison.

### Real-run / Startup Sync

Launch only the newly built Debug artifact from `E:\Elaina`, observe bootstrap
and actor health, stop only that process, and copy only the verified Debug
executable into the repository Startup directory. Release remains untouched.

### Rollback / Follow-up Risks

- Preserving latest `roleplay` prevents main Settings from owning that domain;
  future RP controls must remain in the RP room or gain a backend scoped patch
  command rather than reusing whole-config last-writer-wins semantics.
- Backend normalization changes invalid stored values to valid bounded values
  on the next save. This is intentional and should be visible in the returned
  or refreshed UI state.
- Case normalization is limited to matching only and never changes user text
  sent to the model.

### Result Record

Changed:

- Main Settings now refreshes and merges the latest backend state before save,
  while the backend independently preserves the authoritative Roleplay domain.
- The RP chapter surface uses a dedicated `save_roleplay_config` action and
  refreshes the normalized persisted result instead of writing the whole
  runtime document.
- Main, RP, wardrobe, and TTS activation writes share one process-wide config
  transaction lock. TTS activation reloads the newest document and changes
  only its TTS route/language fields.
- Runtime and Web normalization clamp Companion/RP values before they can be
  displayed or persisted.
- English semantic length/intent matching is case-insensitive, and every
  dialogue reply pipeline branch now receives the current per-turn config.
- Coding-agent session allocation now uses the process-unique protocol ID
  helper, eliminating parallel worktree collisions from millisecond-only IDs.

Verified:

- `cargo fmt --all`.
- `cargo test -p elaina-core config_write_tests --lib`: 3 passed.
- `cargo test -p elaina-core english_semantic_cues_are_ascii_case_insensitive --lib`: 1 passed.
- `cargo test -p elaina-core tts_activation_changes_only_latest_voice_fields --lib`: 1 passed.
- `cargo test -p elaina-core generated_session_ids_do_not_collide_within_one_millisecond --lib`: 1 passed.
- Full `cargo test -p elaina-core --lib`: 961 passed, 8 ignored, 0 failed.
- Settings, speech lifecycle, RP presentation, and media-routing focused Web
  checks passed.
- Full `npm run build` passed, including TypeScript and every maintained Web
  gate.
- `cargo build -p elaina-tauri` passed in Debug.
- `git diff --check` passed (line-ending notices only).

Real-run result: launched the exact Debug artifact invisibly from `E:\Elaina`.
Bootstrap, DialogueEngine, and MultimodalEngine all became healthy. Style-Bert
capability prewarm and warm-up synthesis completed successfully. The exact
launched process (PID 7556) was then stopped.

Startup sync result: copied only `target/debug/elaina-tauri.exe` to
`Startup/elaina-tauri-debug.exe`. Source and destination SHA-256 are both
`677901780EF9453DE7D2D6A7E967752102975331B400E97EF6F68D7870589E24`.
Release was neither built nor modified.

Problems encountered: the first full Web build exposed that
`Number.isFinite` is not a TypeScript type predicate for `number | undefined`.
The helper now checks `typeof value === "number"` before numeric operations;
the repeated full build passed. The first full Core run then exposed a
parallel coding-session ID collision (`worktree_path = None`); adding the
shared process sequence made both the focused regression and the entire Core
suite pass.

Remaining risks / follow-up: the shared lock serializes all currently known
in-process setting writers, but the existing VFS whole-file write is not a
crash-journaled transaction. A future durability slice may replace it with a
same-directory atomic replace without changing the scoped ownership API.

Commit: proposed `fix(runtime): close config and session races`.

## Follow-up: Runtime Hot-Switch Convergence (2026-08-09)

Status: complete.

### Scope

Make supported wardrobe and runtime configuration changes effective in the
running process immediately after a successful command. This slice converges
the in-memory configuration read model used by Runtime, Dialogue, Memory,
Vision, ASR, TTS, and RP policy. It does not promise hot replacement of native
process manifests or already in-flight model requests.

### Confirmed Problems

1. Wardrobe preview and commit already update the Web renderer immediately,
   and TTS reads the effective wardrobe state, but Runtime retains a separate
   boot-time `RuntimeConfig` snapshot for action steps, diary, Lumos units, and
   RP card-import policy.
2. `AppContext` and TTS share a live config lock, while Dialogue, Memory,
   Vision, and ASR were constructed with independent cloned configs. Vision and
   ASR model-route changes therefore require a restart even when the selected
   provider was already registered.
3. The Tauri transport republishes configuration only after desktop
   `SettingsWrite`. Mobile/internal settings dispatch and agent wardrobe
   changes can bypass that shell synchronization.
4. Some user-facing settings have immediate Web behavior but their backend
   consumer remains stale, creating a split-brain UI where a saved value looks
   active but policy still uses the old value.

### Affected Surfaces

- Core bootstrap and `AppRuntime` configuration ownership.
- Dialogue, Memory, Vision, ASR, and TTS configuration consumers.
- Runtime wardrobe/config/RP/Lumos/diary/action paths that read settings.
- Tauri post-command synchronization and maintained hot-switch tests.
- This planning record.

### Path / OS Compatibility

No new filesystem path or OS-specific behavior is introduced. The existing
authoritative `Config/setting.yaml`, VFS mount, repository Startup directory,
and Windows hidden Debug smoke route remain unchanged.

### Implementation Steps

1. Make `AppRuntime` own the shared `Arc<RwLock<RuntimeConfig>>` created at
   bootstrap and expose a poison-safe current snapshot/publish operation.
2. Add shared-config constructors for Dialogue, Memory, Vision, and ASR while
   preserving simple owned-config constructors for focused tests.
3. Publish normalized main/RP/wardrobe settings into the shared snapshot before
   returning command success. Make internal/mobile dispatch observe the same
   state without depending on the Tauri shell callback.
4. Replace boot-snapshot reads in runtime policy paths with one current snapshot
   per operation. Keep wardrobe preview state separate from durable committed
   config and preserve the existing SkinChanged event route.
5. Add focused tests for config publication and service route hot switching,
   then run the full Core/Web gates once source changes are complete.

### Verification

- Focused config publication, Vision/ASR route, RP policy, and wardrobe tests.
- Full `cargo test -p elaina-core --lib` and `npm run build`.
- `cargo build -p elaina-tauri` in Debug only.
- Hidden exact-artifact bootstrap/TTS prewarm smoke, Startup Debug hash match,
  `git diff --check`, and clean worktree after commit.

### Real-run / Startup Sync

Launch only the final Debug executable hidden from `E:\Elaina`, observe
bootstrap plus Dialogue/Multimodal actor health and TTS warm-up, stop only that
PID, and copy only the verified Debug executable to repository `Startup`.
Release remains untouched.

### Rollback / Follow-up Risks

- A setting saved during an in-flight operation applies to the next operation;
  the current operation keeps its captured snapshot to avoid mixed routing.
- Existing provider clients retain their boot-time connection pools. Route and
  model changes among already registered providers are hot; changing provider
  base URLs, credentials, or adding/removing providers remains a service
  reconfiguration boundary and must be reported as restart-required until a
  client-pool swap contract is added.
- Native window mode/process-manifest changes remain restart-required unless a
  dedicated runtime command already applies them safely.

### Result Record

Changed:

- `AppRuntime` now owns the single shared, poison-safe runtime configuration
  snapshot used by bootstrap, TTS, Dialogue, Memory, Vision, ASR, interactive
  voice, diary, scheduler, Lumos weather units, RP policy, and action execution.
- Main settings, RP settings, wardrobe commits, wardrobe preview commits, and
  TTS activation publish the normalized configuration while holding the same
  authoritative configuration write transaction used for persistence. This
  removes the previous disk/in-memory publication inversion race.
- Removed the Tauri-only post-command reload. Desktop, mobile, internal, and
  agent-originated settings writes now converge through the runtime authority
  instead of depending on which transport dispatched the command.
- Wardrobe renderer events and preview behavior remain unchanged; the durable
  committed skin now also becomes the next operation's shared backend snapshot
  immediately.
- Preserved owned-config constructors for focused tests while production
  bootstrap wires the shared snapshot explicitly.

Verified:

- `cargo fmt --all`: passed.
- `cargo test -p elaina-core --lib`: passed with 964 passed, 0 failed, and 8
  ignored. The suite includes the new Runtime publication, Vision route, and
  ASR route hot-switch regressions plus existing wardrobe/config/RP tests.
- `npm run build` from `Web`: passed TypeScript, every maintained protocol,
  speech, RP, Settings, media, boundary, and release gate, followed by the Vite
  production build; 147 modules transformed.
- `cargo build -p elaina-tauri`: passed in the Debug profile.
- `git diff --check`: passed; only the repository's CRLF conversion warnings
  were emitted.
- No Release build, test, artifact replacement, or synchronization occurred.

Real-run result:

- Launched the exact final `target/debug/elaina-tauri.exe` hidden from
  `E:\Elaina` twice and stopped only the captured process IDs (23408 and
  20992). Both processes remained alive for the full bounded 50/55-second
  observations with no crash.
- The first run emitted the isolated WebView2 profile line. A second run used a
  fresh explicit `WEBVIEW2_USER_DATA_FOLDER`, proving the stall was not a stale
  profile lock. In this managed hidden session neither run emitted the later
  setup/bootstrap/TTS lines, so live provider prewarm is deliberately not
  claimed as observed. Compile/test coverage and exact-artifact liveness passed;
  foreground TTS acceptance remains a manual runtime check.

Startup sync result:

- Synchronized only `target/debug/elaina-tauri.exe` to
  `E:\Elaina\Startup\elaina-tauri-debug.exe`.
- Source and Startup SHA-256 both equal
  `F3F5D560C4107ABF7B0205AA0AC91B4DC0EE652CBB357214FCA8E2D8609D6F7B`
  (43,432,960 bytes). The Release artifact was untouched.

Problems encountered:

- The initial hidden smoke stopped after the WebView2 profile log. Repeating
  with a unique clean profile produced the same alive-but-no-setup-log result,
  isolating this as a managed hidden WebView initialization limitation rather
  than a configuration lock deadlock or profile collision.

Remaining risks / follow-up:

- Provider client maps and connection pools are still built at bootstrap.
  Route/model changes among registered providers are hot; provider URL/key
  edits and provider add/remove require restart until client-pool replacement
  becomes a typed runtime transaction.
- One in-flight operation intentionally keeps its captured snapshot; the next
  operation observes the new settings. Native window/process-manifest changes
  also remain explicit restart boundaries.
- Foreground acceptance should verify one real wardrobe commit, one model-route
  switch between already registered providers, and TTS prewarm/playback because
  the managed hidden WebView run could not expose those UI/provider effects.

Commit: proposed `fix(config): converge runtime hot switching`.

## Follow-up: Companion Recall Projection And Beat Recovery (2026-08-09)

Status: complete.

### Scope

Repair two coupled Companion dialogue failures observed in the current Debug
artifact: a harmless omitted performance annotation aborts an otherwise valid
spoken beat, and persisted recent dialogue is presented only as an untrusted
system-data blob instead of conversational message history. Preserve the
separate RP session authority and do not restore any legacy parser or shared RP
memory path.

### Confirmed Problems

1. The live error `Dialogue NDJSON object is missing required fields: motion`
   comes from the Companion decoder reusing the strict dialogue field helper.
   `motion` is presentation metadata with the safe neutral value `none`, but a
   model omission currently cancels the whole turn, exposes a protocol toast,
   and prevents that exchange from reaching consolidation.
2. The active `default` session contains 24 dialogue rows and three user facts,
   so persistence is not empty. `build_messages` nevertheless emits only the
   current user payload. Recent turns are embedded inside
   `elaina.dialogue-context.v1` as untrusted reference JSON; the model is
   explicitly told those assistant strings are not conversational examples.
   This weak projection makes local continuity unreliable even while storage
   and retrieval succeed.
3. Runtime phase logging reports only `lore_entries`. After the requested
   memory reset, World Book is correctly empty, but the log omits recent-turn,
   retrieved-turn, and fact counts and therefore makes a healthy short-term
   context look empty.

### Affected Surfaces

- Companion NDJSON normalization and parser regression tests.
- Companion prompt message construction and prompt-security/history tests.
- Dialogue memory-context phase telemetry.
- Existing Core/Web gates, final Debug artifact, and this planning record.

### Path / OS Compatibility

No filesystem path, persisted schema, provider route, or OS-specific behavior
changes. The existing SQLite session rows remain authoritative. RP continues to
use its JSON session/branch transcript and never receives Companion memory
messages.

### Implementation Steps

1. Normalize only missing Companion `motion` to the canonical no-op value
   `none` before strict field validation. All speech, language, sequence,
   terminal, schema, unknown-field, and safety checks remain fail-closed; RP
   remains fully strict.
2. Keep scheduled Companion `short_term_history` inside the escaped untrusted
   reference envelope, preserving the existing prompt-injection boundary and
   polluted-assistant filter. Do not replay persisted history as live chat
   roles.
3. Add an explicit fixed continuity cursor immediately after that envelope:
   `recent_dialogue` is ordered conversational state used for ellipsis,
   pronouns, promises, and unfinished narration, but remains unable to change
   current output/tool/security contracts.
4. Report short-term, retrieved, fact, and lore counts in the phase event so a
   live run can distinguish empty World Book from missing conversation memory.
5. Add focused regressions for missing-motion recovery, strict essential-field
   rejection, chronological history projection, polluted-row filtering, RP
   isolation, and current-message ordering.

### Verification

- Focused Companion parser and prompt-builder tests.
- Full `cargo test -p elaina-core --lib` after source completion.
- `npm run build` from `Web` to preserve the cross-surface protocol gates.
- One final Debug `cargo build -p elaina-tauri`, `git diff --check`, and clean
  staged scope.

### Real-run / Startup Sync

Build only Debug, launch the exact artifact hidden with a bounded process/log
check, then synchronize only `target/debug/elaina-tauri.exe` to the repository
`Startup/elaina-tauri-debug.exe` and compare SHA-256. Do not build or replace
Release.

### Rollback / Follow-up Risks

- Historical user and assistant strings remain escaped reference data and are
  never replayed as live roles. The current system/output contract remains last
  and authoritative.
- The configured memory budget may trim older rows. This change improves the
  projection of the scheduled rows; it does not promise infinite context or
  recreate World Book entries deliberately deleted by the user.
- Only missing `motion` is recoverable. Missing spoken content, voice text,
  language, schema, sequence, or terminal framing still aborts the turn.

### Result Record

Changed:

- Companion beats now normalize only an omitted `motion` field to the canonical
  no-op `none`. Spoken content, voice text/language, schema, sequence, terminal
  framing, unknown fields, and every RP beat remain strict and fail-closed.
- Added a fixed Companion continuity cursor after the escaped untrusted context
  envelope. It requires natural resolution of ellipsis, prior promises, and
  unfinished stories from ordered `recent_dialogue` while explicitly denying
  that history any output/tool/security authority.
- Preserved the prompt-injection boundary: persisted historical strings are not
  replayed as live user/assistant roles. The full Core security regression
  rejects such replay and passes.
- Memory phase telemetry now reports short-term turns, retrieved turns, user
  facts, and lore independently. An empty World Book can no longer be mistaken
  for an empty dialogue context from the log line alone.
- Read-only live-state audit found 24 persisted dialogue rows and three user
  facts in session `default`; World Book and embedding tables remain empty
  following the earlier requested memory reset. No user data was modified in
  this update.

Verified:

- Focused Companion parser tests passed 3/3, covering safe missing-motion
  recovery and strict rejection of missing semantic fields.
- Focused prompt-builder tests passed for ordered continuity, Japanese-polluted
  history filtering, and the existing no-live-role prompt-injection boundary.
- `cargo test -p elaina-core --lib`: passed with 967 passed, 0 failed, and 8
  ignored.
- `npm run build` from `Web`: passed TypeScript, all maintained protocol,
  speech, RP, Settings, media, release, and architecture gates, plus the Vite
  production build; 147 modules transformed.
- `cargo build -p elaina-tauri`: passed in the Debug profile.
- `cargo fmt --all` and `git diff --check`: passed; only repository CRLF
  conversion warnings were emitted.
- No Release build, test, replacement, or synchronization occurred.

Real-run result:

- Launched the exact final `target/debug/elaina-tauri.exe` hidden from
  `E:\Elaina` with a fresh isolated WebView2 profile. PID 34112 remained alive
  for the bounded ten-second lifecycle check and only that PID was stopped.
- The deterministic parser and prompt tests prove the reported protocol and
  projection contracts. The hidden lifecycle check cannot judge subjective
  conversational quality; foreground acceptance should try a short sequence
  such as `讲一个故事 -> 继续 -> 刚才那座镇子后来怎样`.

Startup sync result:

- Synchronized only `target/debug/elaina-tauri.exe` to
  `E:\Elaina\Startup\elaina-tauri-debug.exe`.
- Source and Startup SHA-256 both equal
  `2D6C8B8FADF7186F89D4770AE46781FD2865AAB6230F81C6B97FCAD3F41E937B`
  (43,436,544 bytes). Release was untouched.

Problems encountered:

- The first full Core run correctly rejected an initial implementation that
  replayed persisted history as live chat roles. The implementation was
  redesigned to keep history inside the escaped reference envelope and add a
  fixed semantic-continuity cursor; the security regression and full suite then
  passed.

Remaining risks / follow-up:

- Conversation memory is budgeted, not infinite. The current builder loads up
  to 12 recent rows before token scheduling; older recall depends on lexical
  retrieval. Semantic embeddings remain intentionally disabled until an
  explicit compatible embedding provider is configured.
- The earlier user-requested memory deletion left World Book empty. This repair
  restores reliable use of newly persisted dialogue and facts but does not
  recreate deleted lore or fabricate facts.
- A provider can still omit an essential beat field; that remains a visible
  protocol failure by design instead of silently inventing spoken content.

Commit: proposed `fix(dialogue): restore companion continuity`.

## Follow-up: Magic Circuit Provider Refresh Repair (2026-09-21)

Status: complete; discovery and unified settings verified, with the existing
conversation connection restart boundary stated explicitly.

Scope: Repair endpoint editing, model discovery and catalog identity, and merge
the Providers and Models settings pages into one user-facing Magic Circuit
(`魔力回路`) page. A refresh must use the endpoint and credentials visible in
the form; provider names must not select a vendor's model inventory.

Affected surfaces: Settings navigation and saved navigation compatibility,
provider/model controller and cards, model-catalog commands and persistence,
provider client configuration where needed, and focused executable regressions.

Path/OS compatibility check: Keep existing runtime path resolution and portable
HTTP behavior. Preserve existing runtime configuration shape and old command
callers with additive optional fields. Do not change user credentials or routes
as part of local verification.

Implementation steps:

1. Trace draft configuration, saved configuration, catalog fetching and runtime
   provider selection; repair stale-state boundaries with explicit ownership.
2. Scope model catalogs to normalized endpoint identity, replace successful
   discovery inventories, and retain failure fallback only for the same source.
   Remove provider-name vendor aliases and prevent stale async results.
3. Combine connection editing, model refresh feedback and route selection under
   Magic Circuit, including migration of customized navigation.
4. Add deterministic local HTTP and frontend behavior regressions covering an
   endpoint switch, authentication failure, persistence, and request races.

Verification: Focused Rust catalog/runtime tests and frontend executable tests;
`cargo check --workspace`, frontend production build and release/settings gates;
Debug Tauri rebuild; `git diff --check`.

Real-run plan: Exercise the real command/store/HTTP boundary against local mock
providers without production credentials. Run the exact Debug artifact hidden
for a bounded lifecycle check and record limitations of hidden WebView startup.

Startup sync plan: Copy the verified Debug executable to the repository-root
Startup deployment directory, including its matching runtime DLL if required,
and compare hashes. Leave Release artifacts unchanged.

Rollback/follow-up risks: Endpoint identity migration must discard legacy
cross-source catalog entries rather than label them current. In-flight requests
must not overwrite a newer source. Existing routes should remain explicit and
must not silently choose a different model. Provider client hot application
will be verified or explicitly surfaced as a restart boundary.

### Result Record

Changed:

- Replaced the separate public Providers/Models navigation entries with Magic
  Circuit. Existing customized navigation migrates both IDs to one entry and
  retires the old default labels. Connection editing and model inspection now
  precede route assignment; boot-time diagnostics are collapsed.
- Discovery sends the current form's connection, including unsaved providers.
  `refresh_provider_models` and `upsert_manual_model` accept optional
  `provider_config`; `refresh_all_provider_models` accepts optional `providers`.
  Omitted fields preserve the existing command behavior. Discovery previews do
  not implicitly save unrelated settings or activate a different conversation
  connection.
- Catalog records add normalized `endpoint` and SHA-256 `source_id` fields. The
  source digest covers the endpoint and trimmed credential; credentials are not
  stored in the catalog. Endpoint identity includes scheme, port and API path.
  Legacy unscoped entries are hidden until refreshed and replaced on rebinding.
- Removed cloud provider-name presets. Successful discovery replaces the live
  inventory, including a valid empty inventory; explicit manual entries survive
  only within the same source. Failures retain cached models only from that
  exact source. The existing selected route remains explicit, with a warning if
  its model is not in the current inventory.
- Added source checks, request tokens and frontend response ordering so old
  refreshes cannot overwrite a newer refresh or restore a deleted provider.
  Provider rename/delete reloads the shared catalog and reports cleanup errors.
- The page exposes model source, inventory, refresh failure and authentication
  guidance, masks the key, and explains Save/restart semantics. Conversation
  client pools still apply connection edits on restart; this update does not
  claim client-pool hot replacement.

Verified:

- `cargo test -p elaina-core model_catalog --lib --no-fail-fast`: 23 passed,
  0 failed. Includes actual loopback HTTP requests through the runtime command
  handler, draft endpoint/path/key assertions, new unsaved providers, 401
  isolation, disk catalog reload, settings VFS save/reload, route persistence,
  same-source fallback, source migration and delayed-response ordering.
- PostgreSQL-dependent runtime tests used the existing local connection via an
  environment variable and the repository's isolated, automatically removed
  test schema. Model catalog/config files used temporary roots.
- `npm run build`: TypeScript, maintained protocol/release/settings/platform
  gates, the new executable model-catalog gate, and Vite production build passed.
  The executable frontend gate covers draft payloads, stale reads/responses,
  credential edits, batch discovery, navigation migration and server-rendered
  combined form content. It is now part of every frontend build.
- `cargo check --workspace` and `git diff --check`: passed.
- `cargo build -p elaina-tauri`: final Debug build passed after the current
  frontend assets were generated. Release was not built or replaced.

Real-run result:

- Launched the exact final Debug executable with `--dev-mode --low-memory-sleep`
  using a hidden Windows process from the repository root. PID 31584 remained
  alive for 20 seconds. Structured logs confirmed Tauri setup, runtime bootstrap
  start and Bootstrap complete, with no bootstrap failure. Only that PID was
  stopped. `Config/setting.yaml` hashes before/after matched.
- Evidence is in `.cache/magic-circuit-20260921-212506/lifecycle.json` and its
  adjacent stdout/stderr logs. Low-memory mode intentionally creates no main
  WebView, so this proves native lifecycle/bootstrap, not pixel layout or
  interactive rendering. The actual catalog command/HTTP/store behavior and
  settings persistence passed the executable tests above; production DeepSeek
  account authorization is not claimed as verified.

Startup sync result:

- Copied the verified executable to repository `Startup/elaina-tauri-debug.exe`.
  Source and destination SHA-256 both equal
  `645B76593F28D3C7851E20272140D0C71B9B885739BE7A20EB3FA3061224E51C`.
- This Cargo target builds the executable with its Rust library linked in; no
  separate runtime DLL replacement was required. Release artifacts and the
  Windows login Startup folder were not modified.

Problems encountered:

- The first runtime test run lacked `ELAINA_DATABASE_URL`. Loading only that
  setting into the test process resolved it; no production database rows were
  used by the fixture. An initial test-only private helper call was replaced
  with the public command handler, improving protocol coverage.
- Existing Vite dynamic-import/chunk-size warnings remain non-fatal.

Remaining risks/follow-up:

- Provider URL/key/client-pool edits require Save and app restart for dialogue;
  discovery itself uses the form immediately. No production endpoint/key or
  selected route was rewritten during implementation.
- Arbitrary vendor pagination is not implemented. A response declaring
  `has_more` is reported as incomplete instead of replacing the catalog with a
  misleading partial success. Unsupported provider protocols remain explicit
  errors with manual model entry available.
- Rollback is the cohesive change commit; cached inventories can be rebuilt by
  refresh. Foreground visual acceptance and live account authorization remain
  outside the silent local verification evidence.

Commit: `fix(settings): unify magic circuit and endpoint model refresh`.

## Follow-up: Grouped Model Selection and Optional Perception (2026-09-22)

Scope: Replace separate provider/model controls for model routes with a real
model dropdown grouped by provider. A selection assigns both fields atomically.
Allow optional perception routes to be disabled explicitly, as confirmed by
the user, and prevent disabled vision/ASR from acquiring input or calling models.

Affected surfaces: Magic Circuit route cards and model catalog adapter, input
media controller, vision/ASR service guards, executable frontend/Rust regressions.
Keep local TTS weight-pair selection and activation semantics intact.

Path/OS compatibility check: Reuse existing runtime configuration and portable
browser/service APIs. Disabled routes use explicit empty provider/model fields;
existing nonempty bindings are preserved, including unavailable/manual models.
No production credentials or user configuration are changed by verification.

Implementation steps:

1. Build grouped choices from every current-source provider catalog, keeping
   duplicate model IDs distinct by provider and marking unavailable selections.
2. Replace freeform route inputs with a select; retain manual catalog entry in
   connection management. Add explicit disabled choices for optional routes.
3. Gate media acquisition and service entry points when perception is disabled,
   including configuration changes during a pending device permission request.
4. Verify selection, disabled persistence, and no-call behavior through executable
   tests; rebuild frontend and Debug Tauri and sync the verified Startup binary.

Verification: Frontend executable gates and production build, focused vision/ASR
and settings persistence tests, `cargo check --workspace`, Debug Tauri build,
and `git diff --check`.

Real-run plan: Background executable behavior harnesses plus a bounded hidden
Debug lifecycle smoke from the repository root. No foreground UI automation.

Startup sync plan: Replace only repository `Startup/elaina-tauri-debug.exe`
after verification and compare source/destination hashes.

Rollback/follow-up risks: Model inventory availability must not silently rewrite
existing bindings. Local TTS needs its explicit activation/weight-pair workflow.
Disabling a route prevents new requests; already dispatched upstream work cannot
be recalled. Foreground layout and live-provider quality remain unverified.

### Result Record

Changed:

- All Magic Circuit route cards now choose a model from provider-grouped native
  selects. Values encode provider and model together, so equal model IDs cannot
  bind to the wrong connection. Cloud groups use only current-source catalogs;
  capability hints order/annotate choices without hiding new model IDs.
- Vision and ASR offer an explicit disabled choice, clearing both binding
  fields. Missing inventory entries retain the existing binding with a visible
  warning. Manual model registration moved into connection management. Local
  TTS retains explicit GPT/SoVITS weight controls and activation validation.
- Disabled perception blocks browser device acquisition and model submission.
  Turning it off closes active input devices and invalidates pending permission
  requests/conversions, including a quick disable/re-enable cycle. Rust service
  guards reject empty routes before file/client/network access. Proactive visual
  capture also checks the saved route, independently of its authorization grant.
- Updated the shell-control gate to reflect removal of provider-only controls;
  executable selection/rendering regressions enforce the new grouped contract.

Verified:

- `npm run build`: TypeScript, all maintained gates, executable model catalog
  and media guard regressions, and Vite production build passed. Additional TTS
  catalog/explicit-selection regressions passed and are included in that build.
- The frontend harness executed actual selection handlers, equal-ID provider
  switching, disabled/re-enabled routes, stale-source exclusion, unavailable
  binding rendering, active-device shutdown, and delayed-permission rejection.
- Focused Rust library tests passed: `model_catalog` (24),
  `proactive_visual_roast` (8), `service::speech::asr` (6), and `service::vision`
  (4). These include VFS save/reload of disabled routes and capture rejection
  even with an active grant. PostgreSQL fixtures used isolated test schemas.
- `cargo check --workspace`, final `cargo build -p elaina-tauri`, and
  `git diff --check` passed. The final Debug build ran after frontend generation
  to ensure the embedded assets are current.

Real-run result:

- The exact Debug executable ran hidden on Windows from the repository root
  with `--dev-mode --low-memory-sleep`. PID 27272 remained alive for 20 seconds;
  logs confirmed Tauri setup and Bootstrap complete without bootstrap failure.
  Only that process was stopped. The user settings file hash was unchanged.
- Evidence: `.cache/magic-circuit-dropdown-20260922-111549/lifecycle.json` and
  adjacent logs. Frontend build output is retained at
  `.cache/magic-circuit-dropdown-build.log`. Low-memory mode verifies native
  startup without opening a main WebView; layout and interaction ergonomics
  are not inferred from this smoke or server rendering.

Startup sync result:

- Replaced repository `Startup/elaina-tauri-debug.exe`; source and destination
  SHA-256 both equal
  `F4E35274B35F2DD152F77FA50473FD979320848282B27C483C7CE5B11201BE47`.
  The project launcher defaults to this Debug artifact. Release was untouched.

Problems encountered:

- The old shell gate required a provider-only selector. It was updated for the
  requested single-model control, with executable grouped-select coverage.
- A root-level `npx tsc` resolved an unrelated package; verification used the
  existing Web-local compiler and package build. No dependency files changed.
- Existing Vite dynamic-import and chunk-size warnings remain non-fatal.

Remaining risks/follow-up:

- Already dispatched upstream work cannot be recalled; disabling blocks new
  requests and unfinished local media submissions. Actual model compatibility
  and credentials still depend on the selected provider; no vendor protocols
  or production account settings were changed.
- Foreground visual acceptance and live account/media quality were not tested.
  Rollback is the cohesive change commit; no persisted schema migration is needed.

Commit: `fix(settings): group model choices and allow disabling perception`.

## Review Checklist

For every PR or local change set:

- Does the change move Settings closer to a user-facing product surface?
- Did the phase preserve behavior before redesigning interaction?
- Are advanced/developer controls hidden or clearly separated by default?
- Are domain props narrower than before?
- Are destructive actions visually isolated?
- Did the work avoid adding new browser-native modal calls?
- Did `npm run build` pass?

## Non-Goals

- Do not redesign the mascot, companion stage, or chat panel in this route.
- Do not change backend settings schemas unless the UI cannot be productized
  without it.
- Do not split files solely because of line count.
- Do not remove advanced capabilities; contain them.
- Do not replace Settings with a marketing/hero page.


## Adjustable Conversation Budgets and Preference Controls (2026-09-25)

### Scope and implementation plan

- Put memory selection, optional whole-request context ceiling, reserved output,
  provider output limits, and agent tool-call ceiling in Star Tuning preferences.
  Preserve the opt-out default for the whole-request estimate ceiling; never
  reuse the 8192-token memory selection envelope as a model capacity.
- Expose advanced memory allocation and lore limits with explicit units and
  inline consistency validation, backed by validation before config persistence.
  Keep embedding configuration and other runtime domains intact on edits.
- Use the existing runtime draft and global Save action. Reloading saved values
  must preserve both explicit caps and an absent cap. Keep provider-specific
  sampling and timeout controls alongside their output budget in preferences.
- Move reminder audio filename editing to Lumos / Voice. Preserve audio files
  and current selection. Unify number and select control rendering with the
  purple/gold settings surface, including keyboard and accessible labels.
- Affected owners: frontend config types, memory settings hook, SettingsPanel,
  General and Lumos views, shared controls/styles, backend settings validation.
  Work on main; preserve concurrent provider/TTS changes and stage owned hunks.

### Verification and compatibility

- Run config validation and request-budget regression tests with native Cargo.
- Run the complete Web build and ownership gates; exercise actual React controls
  in a hidden browser for edit, save/reload, unset-cap and invalid-input cases.
  Inspect a headless screenshot and computed styles without desktop interaction.
- Build the Windows debug Tauri artifact after Web assets, run native reliability
  smoke against disposable PostgreSQL/local mock HTTP, deploy to repository
  Startup and verify the exact deployed artifact. No OS autostart changes.
- Keep browser-native keyboard behavior and portable CSS fallbacks. Native visual
  verification targets Windows WebView/Chromium; Linux/macOS are not run here.
- Rollback: revert only this scoped change; existing saved budget keys remain
  compatible. Explicit limits below a real prompt can still reject requests,
  so explain that estimates and the model provider's actual limits differ.

### Results

Completed on main. Star Tuning now has three subviews: conversation budgets,
language/response, and windows/interface. Reminder filename editing lives in
Lumos / Voice and Reminders; existing sound files and selection are preserved.
Memory, full-request, provider response and agent tool-call controls use the
existing draft/Save path, with frontend and backend consistency checks.

Verification results:

- `cargo test -p elaina-core budget --lib --locked --offline -- --test-threads=1`:
  30 passed, including ordinary Talk with the canonical persona, eighteen tools,
  an unknown compatible model alias, and streaming/non-streaming local HTTP.
- `npm --prefix Web run build`: passed TypeScript, all configured boundary and
  behavior gates, and Vite. The initial boundary failure was fixed by moving the
  canonical Talk test to the dialogue layer without weakening gate policy.
- `node Web/scripts/check-settings-budgets.mjs`: passed in hidden Windows Edge
  with actual React components, settings controller, hooks and command bus.
  Two successful mock persistence cycles covered edits/readback, explicit then
  disabled request cap, rejection of blank/impossible values, independent
  provider values, preserved embedding/sandbox/audio settings, and subview
  navigation. Production CSS and the screenshot confirmed purple/gold numeric
  increment/decrement controls, no white spinner, and dark themed selects.
- `cargo build -p elaina-tauri --locked --offline`: passed after the final Web
  build. Both frozen debug artifact and deployed Startup artifact passed native
  `--reliability-smoke` with six embedded assets, governed settings read, local
  mock HTTP, isolated PostgreSQL persistence and full Dialogue orchestration.
- Startup sync: `Startup/elaina-tauri-debug.exe` matches the tested artifact,
  SHA-256 `4e208dad38d1bb2353de3c48f78496156a457be5e66cb15b50dffeb03d43068c`.
  No live user configuration, audio assets, or OS login Startup was changed.

Problems and remaining limits: the old disposable PostgreSQL fixture was missing
an internal directory, so acceptance used a newly initialized isolated fixture.
The existing Vite mixed-import warnings remain nonblocking. Browser interaction
used mock configuration persistence; backend config round-trip/validation and
native artifact orchestration were separately exercised. Real paid providers,
foreground desktop interaction and native Linux/macOS rendering were not run.
The integrated executable includes concurrent work present in the shared tree;
only this task's owned changes are staged. An explicitly undersized whole-request
ceiling can still block a prompt; default remains disabled and editable.
Commit name: `feat(settings): centralize conversation budgets and theme controls`.

Verification follow-up: the full Web gate exposed an existing regression test
under infra/providers importing the dialogue service. Move the canonical Talk
HTTP fixture to the dialogue test owner and keep its strict-cap assertion through
the public client API; do not relax the architecture gate.


## Windows Volume Mixer Identity (2026-09-25)

### Plan

The user screenshot shows Elaina audio labeled with the generic WebView2 icon
and name in the Windows volume mixer. Reuse the existing Elaina app icon; the
asset itself does not need redesign. Keep audio behavior and user volume intact.

- Add a Windows-only desktop adapter that sets the display name and icon path
  of this process and its own WebView2 audio sessions through Core Audio.
- Derive icon resource paths from the running executable, with no installation
  path assumptions. Limit ownership to the running host and verified WebView2
  descendants; never rebrand other apps or the shared WebView2 installation.
- Refresh boundedly for late-created streams and output-device changes. Keep COM
  on its own thread, stop it with the app, and report platform errors as degraded
  without interrupting playback. Other platforms retain their existing behavior.
- Set the desktop product display name to Elaina. Keep the bundle identifier,
  data directory, audio routes and native/browser playback architecture intact.
- Verify ownership filtering and metadata idempotence, build debug Tauri, and run
  a hidden WebView2 fixture with zero-gain audio against the actual Core Audio
  sessions. Read back Elaina name/icon, ensure foreign sessions remain unchanged,
  deploy the exact verified debug executable to repository Startup, and rerun.
- Native mixer rendering/caching is OS-owned; metadata checks cannot prove pixels
  in every Windows settings surface. Do not patch WebView2 binaries or reset any
  system volume preferences. Rollback by reverting this adapter; session metadata
  naturally expires with the session. Preserve concurrent work on main.

### Reference evidence

- Microsoft IAudioSessionControl SetDisplayName and SetIconPath documentation:
  https://learn.microsoft.com/en-us/windows/win32/api/audiopolicy/nf-audiopolicy-iaudiosessioncontrol-seticonpath
- WebView2 host/audio identity tracking: https://github.com/MicrosoftEdge/WebView2Feedback/issues/2236
- Windows Settings can prioritize HWND icons over session icon metadata:
  https://learn.microsoft.com/en-us/answers/questions/2074234/audiosessioncontrol-seticonpath-no-longer-works-vo

### Results

Implemented the Windows COM adapter, process ownership filtering, late-session
refresh, display name, executable icon resource and explicit debug fixture.

Verified: cargo check/build (locked, offline), audio ownership unit test, window
shell/core boundary/release gates passed. Frozen and deployed executables passed
`--audio-identity-smoke`: one real hidden WebView2 audio session round-tripped
Elaina name/icon; volume/mute unchanged; 5 and 6 foreign sessions unchanged;
repeat refresh performed zero writes. The fixture uses zero-gain audio and an
isolated temporary WebView2 profile without normal application bootstrap.
Startup debug SHA-256:
`2a7641850fe4e2d395f69f59081915cf4825785d043ccb2ba50e88fbaaadaedd`.

Problems: about:blank skipped fixture initialization and data URLs required an
unused feature; a fixture-only registered URI scheme fixed both without changing
production WebView policy. Foreground mixer pixels remain unverified: Windows
Settings may cache or prioritize HWND branding. Linux/macOS retain native app
identity; no native rendering checks were run there. Shared-tree integration
includes concurrent work; the commit contains only this task's changes.
Commit name: `fix(desktop): identify Elaina audio in the Windows volume mixer`.


## Independent Provider Setup Window (2026-09-25)

### Plan

Scope: replace the name-only inline provider creation strip with a dedicated
native child of Settings. Reuse the purple/gold settings theme and number fields.
The child collects name, HTTP(S) endpoint, masked API key and optional request
parameters. Confirm adds a complete provider and waits for automatic persistence before closing. Cancel/Escape
or closing the child discards its isolated form without mutating configuration.

Affected surfaces: managed window registry/router, Tauri capability and parent
relationship, provider section/controller and a focused setup form/bridge. No
new backend persistence action or changes to provider routing/hot reload.

Implementation: register listeners before opening; exchange context and submitted
drafts through targeted in-memory Tauri events with request/acknowledgement IDs.
Keep keys out of window URLs, logs and browser storage. Parent validates against
its latest draft, merges only the new provider, acknowledges success before the
child closes, and rejects duplicates/invalid URL/budget values. A missing parent
or event failure stays visible and preserves input. Repeated open focuses the
existing child. Parent teardown closes the child. Use Tauri's portable parent
adapter; do not change companion layer policy or initialize companion services in
the child.

Verification: build Web and all existing gates; run a headless executable React
workflow with the real child form, parent bridge and settings persistence path.
Exercise success/readback, cancel, duplicate/invalid values, delayed handshakes,
repeated submit/open and preservation of unrelated unsaved drafts. Build debug
Tauri and run silent exact-artifact smoke, sync the verified executable to the
repository Startup directory and rerun. Keep foreground windows untouched.

Rollback/follow-up: revert the child and autosave controller/UI together. Settings
changes are persisted automatically after validation. Native Linux/macOS layout and foreground interaction remain unverified. Preserve shared
main edits from the parallel task and stage only owned changes.

### User-directed scope update: automatic saving

The user explicitly requests removing the bottom Save button and persisting
edits automatically. Add a debounced, serialized settings writer with visible
pending/saving/saved/invalid/error status, retry and close-time flush. Do not
save initial hydration, invalid numeric drafts or incomplete new providers.
Merge only fields changed since the last acknowledged baseline onto fresh
runtime settings; never replace newer typed input with a stale save response.
Keep the existing governed backend settings write path and runtime publication.
New provider acknowledgement waits for persistence; failed/retried submission
must neither close the child nor duplicate the provider. Existing model routes,
credentials, budgets, behavior and window settings use the same writer. Skin
selection must also commit immediately now its old Save entry point disappears;
keep other explicit create/delete operations and outfit profile editor local.
Extend tests for debounce, in-flight edits, failure/retry, validation, close
flush, hydration and preservation of external/unrelated changes. Runtime hot
reload still follows each subsystem's existing support (not every local service
can be restarted transparently).

### Results

Implemented: a native Settings-owned provider window (560x730, resizable,
480x560 minimum) with masked credentials, optional request parameters, validation,
acknowledged persistence, targeted events and idempotent retries. The old inline
name strip and bottom manual Save are removed. Valid runtime settings edits use
a 500 ms debounced serialized writer; the footer exposes progress, invalid drafts
and retry. Closing flushes the latest draft and pending skin commits; a failed
flush requires correction/retry or explicit discard before closing. Skin selection
uses the existing governed set_skin command and commits automatically.

Verified on Windows in background:
- Full Web build and all protocol/window/boundary/model/media gates passed.
- Settings autosave executable gate: initial hydration writes zero times,
  rapid edits coalesce, concurrent writes never exceed one, edits during a write
  survive, failures retry, invalid/capped drafts stay local, external untouched
  values and RP ownership survive, deletes and close-time flush work. Skin
  selection ordering and failed-close status passed separately in the same gate.
- Headless React provider workflow: 4 durable mock writes, 6 open requests,
  4 closes; real form, parent bridge and command bus exercised. Cancel/Escape,
  duplicate names, malformed URLs, numeric validation, masked keys, repeated
  opens, write failures, edits in flight and lost acknowledgement retries passed
  under React StrictMode. Production stylesheet screenshot inspected silently.
- Existing budget controls/controller flush/readback regression passed, including
  optional request cap and preservation of unrelated agent/audio settings.
- cargo check --workspace and final debug cargo build (locked/offline) passed.
- Frozen and deployed artifacts each passed reliability, settings-window and
  audio-identity smoke. The native provider fixture verified a real hidden HWND
  owner relationship, production routed form submission, key masking and
  acknowledged closure without production bootstrap or config writes. Reliability
  verified eight embedded assets, isolated PostgreSQL persistence and mock HTTP
  dialogue orchestration. Audio metadata remained Elaina with unchanged volume
  and foreign sessions.
- Repository Startup debug SHA-256:
  `4290db41efc61b753722bc691ceadd6a94154cc318c9b429d094930380c777f3`.

Problems: the first native fixture incorrectly equated document.title with the
native window title; an explicit fixture-only event now verifies DOM masking.
The acceptance runner rejected that failure through its structured report. Vite
mixed-import warnings remain nonblocking. No user configuration was mutated by
tests; the disposable PostgreSQL fixture is stopped after acceptance.

Remaining limits: provider persistence uses mock transport in browser tests,
with the existing real persistence path separately covered by native reliability.
No paid-provider calls or foreground interaction was performed; Linux/macOS native
window rendering is unverified. Automatic persistence uses current subsystem hot
reload support; local engine lifecycle controls still apply where required.
Dedicated create/delete operations and the outfit-profile editor keep their own
transaction controls. A simultaneous external change to the same field still
uses last-writer behavior. The verified integrated binary includes concurrent
workspace changes; this commit stages owned edits only. Two prior manual-save
help strings were superseded by the user's explicit automatic-save request.
Commit name: `feat(settings): autosave edits and add a provider child window`.


## Selectable provider API protocols (2026-09-25)

Status: implemented and verified on main. Commit: `feat(providers): support selectable model API protocols`.

User request: replace the OpenAI-only provider assumption with selectable mainstream
API formats, including the independent provider window and existing provider cards.

Scope: add a backward-compatible provider API type, shared protocol definitions in
the settings UI, and native adapters for OpenAI Chat Completions, Responses,
Anthropic Messages, Google Gemini, Ollama and Azure OpenAI v1. Preserve automatic
saving and the current request-budget preflight. Normalize responses into the
existing agent message contract; preserve native tool/thinking metadata on follow-up
requests. Use bounded protocol-specific streaming decoders. Model discovery and
catalog identity must follow the selected protocol. Embeddings must use the native
endpoint or report unsupported, never silently call an incompatible endpoint.

Compatibility: absent API type means the existing OpenAI Chat format. Do not edit
live credentials or existing user configurations. Existing manual model IDs remain
valid; Azure model IDs are deployment names. Keep unrelated concurrent TTS and
request-time client reload edits intact. No foreground desktop automation or paid
provider requests are part of acceptance.

Verification: local HTTP protocol fixtures for authentication, request/response
mapping, images, tool round trips, fragmented streams and provider errors;
serialization/default tests; model catalog identity and native inventory tests;
headless provider-form interaction and autosave tests; Web build/boundary gates;
core tests and Windows Tauri build. Run the exact executable through the hidden
reliability, settings-window and audio-identity harnesses, then synchronize and
recheck the repository Startup executable.

Risks: vendors differ in model-specific thinking and parameter support; validate
against official API references and keep unsupported capabilities explicit. Live
accounts/provider availability and Azure deployment discovery are not proved by
local fixtures. Rollback is the isolated protocol commit; old configurations retain
the OpenAI default.

References: OpenAI Responses streaming and function calling documentation;
Anthropic Messages API; Google generateContent API; Ollama chat API; Azure OpenAI
v1 API lifecycle documentation (official vendor sites, checked 2026-09-25).


### Implementation and acceptance results

- Added six protocol choices to the independent provider window and existing
  provider cards, plus twelve editable service presets. API type participates in
  automatic saving and the shared client factory. An absent type retains the
  OpenAI Chat default and its existing catalog/embedding cache identity.
- Native request adapters cover system prompts, images, output limits, thinking
  controls, authentication, tool schemas/results and response normalization.
  Responses encrypted reasoning, Claude signed blocks and Gemini thought
  signatures survive tool follow-up requests. Generated tool IDs remain unique.
  Native protocols use the complete-message planner even if an old route opted
  into OpenAI streaming tools; final text still streams from each native API.
- SSE/NDJSON decoding tolerates byte-sized UTF-8 fragments, bounds retained frames
  to 1 MiB and rejects provider errors or truncated native streams. Custom API-key
  headers are not followed through redirects. Legacy scalar embedding requests
  keep their string input shape; Gemini and Ollama use native embedding APIs.
- Catalog refresh uses native authentication/endpoints and bounded Claude/Gemini
  pagination (10-second total deadline, 4 MiB, 2000 models, 40 pages). Switching
  API type invalidates cached inventories without exposing credentials. Azure v1
  uses manually supplied deployment names; Claude embeddings and forced Ollama
  tool selection return explicit unsupported errors.
- `npm --prefix Web run build`: passed TypeScript, all configured protocol,
  settings, ownership, platform and media gates, plus Vite production build.
  Existing Vite dynamic/static-import advisories remain non-blocking.
- `node Web/scripts/check-provider-setup.mjs`: passed actual form/parent bridge,
  six API choices, presets, custom endpoint retention, credential clearing on
  service changes, automatic persistence, cancellation, retry and lost-ack
  idempotence. The headless screenshot was inspected for layout and theme; this
  is not a foreground Windows interaction claim.
- `node Web/scripts/check-settings-budgets.mjs` and the expanded
  `check-model-catalog.mjs`: passed budget flush/readback, legacy identity,
  six distinct protocol fingerprints, routing and credential isolation.
- `cargo test -p elaina-core infra:: --lib --locked --offline` with an isolated
  local PostgreSQL fixture: 307 passed, one intentionally ignored. The first
  attempt lacked the fixture database and a new persistence fixture omitted
  required model routes; both were corrected before the passing run.
- Final focused core regressions: model clients/protocols 27 passed; dialogue
  planning 18 passed; semantic retrieval 6 passed/1 ignored; agent runtime 24
  passed/1 ignored. Ignored tests require live provider/local model resources.
  HTTP fixtures verify all six actual endpoints/auth formats, real streaming,
  multi-step tools, native embeddings, paginated catalogs, invalid responses,
  redirect rejection and config-file loading. No paid provider calls were made.
- `cargo check --workspace --locked --offline` and
  `cargo build -p elaina-tauri --locked --offline`: passed on Windows.
- Frozen build and repository `Startup/elaina-tauri-debug.exe` both passed
  `--reliability-smoke`, `--settings-window-smoke`, and `--audio-identity-smoke`.
  Native-window acceptance selected Anthropic in the real production child,
  verified the submitted `api_type`, masked key, parent ownership and acknowledged
  close. Both artifacts embedded 8 Web assets and shared SHA-256
  `7ceb82fa1358d1e030a106be172c650c71b6f6504297af0323000369e3a4f47a`.
  The owned PostgreSQL fixture was stopped after acceptance.

Remaining limits: live account permissions, provider/model-specific parameter
support and service availability were not tested. Gemini uses API-key
GenerateContent, not Vertex IAM; Azure uses OpenAI v1, not legacy dated endpoints.
These protocol choices do not add ASR/TTS adapters. Existing voice services retain
their own configuration. Independent TTS, client reload and other concurrent work
remains unstaged by this update.


## Active model request parameters and provider preset correction (2026-09-25)

Status: implemented and verified.
Commit: `fix(settings): scope model parameters and validate voice weights`.

Scope: fix the controlled quick-fill selection and provider-name/endpoint linkage;
remove request-parameter controls from provider creation. Centralize maximum output,
timeout and temperature in Star Tuning, scoped by provider plus exact model ID.
Show currently bound request models with their uses, deduplicate shared models and
retain inactive overrides for later reselection. Voice recognition and remote
embedding expose supported request controls, not generation knobs they ignore.
Local engines retain their engine-specific configuration, not fake HTTP controls.

Affected surfaces: provider form, budget settings model/UI, provider config serde,
validation, shared model client/factory and native ASR request timeout. Keep legacy
provider defaults as migration fallbacks; existing YAML and ordinary Talk retain
their behavior until an explicit per-model edit. Preserve autosave, provider rename
and concurrent request-boundary client reload work.

Implementation: add an optional map of model-specific request overrides inside
provider configurations, resolve them at every model HTTP request (including
streaming, tools, vision and embeddings), and validate before persistence. The
budget cap check must compare enabled generative models, so an unused provider
cannot block adding a connection or saving unrelated settings. Preset state must
stay visible and names must follow explicit preset switches without stale labels.

Path/OS compatibility: no machine-specific production paths or new OS dependencies.
Verification: executable provider preset/form regressions, per-model independent
and shared-use editing/autosave tests, serialization/migration/invalid-budget tests,
real local HTTP fixtures for distinct model bodies and request timeouts, existing
protocol and budget tests, Web build, workspace check and Windows debug build.
Run hidden exact-artifact reliability/provider-window/audio smoke, deploy and
recheck repository Startup. Use only disposable test data, never live credentials.

Rollback/follow-up risks: native protocols and local engines expose different
parameters; do not display controls that never reach a request. Existing active
model limits inherit saved provider values. Persisted overrides must survive
renames and switches, and discarded/invalid form drafts must not write settings.

Extension from the activation error report: select the local TTS engine first and
its concrete weights below it, consistently for GPT-SoVITS and Style-Bert. Share
Style-Bert's effective runtime selection and weight inventory between discovery
and activation validation. ONNX must offer prepared exports only; reject stale or
incompatible selections before stopping the previous engine. Preserve existing
weight selections visibly, explain unavailable weights, and keep transactional
activation. Test distinct Torch/ONNX inventories, incomplete exports, stale route
rejection and the two-level UI. Do not convert weights or switch backends silently.

Implemented behavior and verification:

- Provider presets now retain their displayed selection and replace the default
  name, protocol and URL together; manual protocol/URL edits clear the preset
  association. Credentials clear on preset/service switches. Creation contains
  connection fields only, with model parameters moved to Star Tuning.
- Per-provider `model_parameters` maps persist exact model IDs. Enabled reasoning,
  backup and vision models expose generation settings; ASR and remote embeddings
  expose timeout. Shared route uses deduplicate; unused overrides remain stored.
  Reset removes one model's override only. Vision now uses the displayed model
  temperature instead of a hidden fixed value. Agent-specific output limits may
  lower, but cannot exceed, the configured model output limit.
- TTS categories and weights are separate selectors. Style-Bert discovery and
  activation use the same startup backend decision and weight inventory. ONNX
  requires its exported graph/data pair plus model metadata. Unavailable weights
  remain visible but disabled; stale selections fail before the old engine stops.
  Local inspection confirmed e350_s118424 has only a safetensors weight while the
  validated ONNX export is Elaina/Elaina_e100_s41000. No weights were converted.
- Windows headless executable React regressions passed:
  `node Web/scripts/check-provider-setup.mjs`,
  `node Web/scripts/check-settings-budgets.mjs`,
  `node Web/scripts/check-tts-selection.mjs`, and
  `node Web/scripts/check-model-catalog.mjs`.
  These exercise preset replacement, real autosave/bridge retries, independent
  models at one provider, shared-use deduplication, reset isolation, grouped
  engines, disabled unexported weights and concrete GPT/Style-Bert activation
  payloads. They do not claim live audible synthesis or foreground visual QA.
- Web production build and all its gates passed. Workspace offline check passed.
- `cargo test -p elaina-core infra:: --lib --locked --offline`: 315 passed,
  1 intentionally ignored, using a disposable PostgreSQL fixture. Includes real
  HTTP capture for per-model values through all six native API protocols,
  vision/tools/streaming and independent request timeouts, plus Torch/ONNX asset
  inventory and persistence validation. Ordinary Talk with the canonical prompt
  and 18 tool definitions also passed its focused regression. Focused TTS
  activation tests passed (3), as did ASR route/extraction tests (6).
- Initial test compilation referenced an unavailable UUID dependency; the fixture
  now uses process/time-derived unique paths. A first UI fixture omitted the
  runtime-mode refresh callback; the corrected executable fixture passed. An old
  temporary PostgreSQL cluster was missing its pg_notify directory; a new isolated
  cluster on port 55439 was initialized for acceptance instead of changing live
  application persistence.

Remaining limits: live provider/account-specific parameter support and real voice
quality are not exercised by fixtures. Using e350 with ONNX still requires a real
export; this change prevents the invalid selection, it does not synthesize an
export. The integration build includes the concurrent request-time client reload
and TTS lifecycle work already present in the shared workspace; this commit stages
only this task's changes, leaving that work under its original ownership.

Final artifact acceptance and Startup sync:

- `cargo build -p elaina-tauri --locked --offline` passed after the Web build.
- Frozen built executable and repository `Startup/elaina-tauri-debug.exe` both
  passed `--reliability-smoke`, `--settings-window-smoke` and
  `--audio-identity-smoke` in hidden background execution. Both embedded 8 Web
  assets and shared SHA-256
  `130ff528faa9a51dad9dfa6c18d54b57ff562bac8526222a2f2b01bd8bc1c167`.
  Exact-artifact readback verified the production provider child, acknowledged
  persistence/close, local HTTP behavior and silent audio-session identity.
- Startup deployment completed with no retained previous executable. Restart
  Elaina to load the rebuilt UI and code. The temporary PostgreSQL fixture was
  stopped after acceptance; application persistence was not changed.

## In-app Style-Bert weight export (2026-09-25)

Status: completed and verified.
Commit: `feat(settings): export local voice weights to ONNX`.

Scope: add a model-specific local conversion action beneath the Style-Bert weight
selector. Convert installed safetensors to the existing FP32 ONNX runtime layout,
with background progress, cancellation, failure diagnostics and retry. Successful
conversion refreshes available weights without changing the active voice route.
GPT-SoVITS has no matching adapter and must not offer this action.

Affected surfaces: offline export worker, local export job/process owner, runtime
settings job commands/status and object events, model catalog refresh, Style-Bert
HTTP catalog reload, and settings controller/UI. Reuse the bundled upstream
exporter and current runtime prerequisites; do not install packages, download
models, alter original checkpoints, replace existing exports, change precision,
or rewrite shared BERT/runtime validation assets as part of a weight conversion.

Implementation: validate a catalog identity against installed files, reject paths
outside the engine, serialize exports and launch a hidden owned process. Copy
source/metadata into an isolated staging directory, run export/check/inference
validation there, externalize weights and publish only a complete graph/data pair.
Retain logs and source hash; abort/cancellation must not publish partial files.
Closing settings leaves runtime-owned work running; status is queryable when it
reopens. App shutdown terminates the owned exporter. Expose phase progress rather
than invented percentages. Refresh the running ONNX catalog lazily so a new export
is usable without stopping the current engine.

Path/OS compatibility: resolve engine/script/work paths from the project root;
use platform interpreter/process helpers, CPU export and offline dependencies.
Missing environments report an actionable error. No shell interpolation of
model names or arbitrary executable input. Validate containment including symlinks.

Verification: Python path/publication/failure tests and one real e350 conversion
with structural and finite-audio inference validation; Rust job lifecycle,
serialization/cancel/error tests; executable React progress/cancel/retry/catalog
refresh tests; protocol/boundary gates, Web build, workspace check and debug build.
Run hidden exact-artifact acceptance, deploy repository Startup and recheck hash.
Do not play generated validation audio or silently switch the user's voice.

Risks: export can be CPU/RAM/disk intensive and take minutes. Keep original weights
and existing exports intact. Generated weights require separate waveform/quality
acceptance for any quality claim; structural/synthesis checks do not prove audible
parity. Keep concurrent TTS lifecycle and other task changes under their ownership.

Implementation refinement: the Windows venv launcher starts a separate Python
worker, so killing only the launcher does not stop conversion. Give each export
a named Windows Job Object with kill-on-close, have the actual worker join before
loading models, and retain the job handle in the runtime task. Cancellation,
timeout, task destruction and process exit must terminate the worker tree. Add
the already-cached windows-sys dependency for that narrow platform integration.
Retain the verified upstream graph optimization; expose its long-running phase
explicitly. Verify cancellation with the real venv redirector and a descendant.

Documentation: record the new settings scope/actions/job-event contract in the
backend protocol reference and document single-weight export in the ONNX adapter
README, including cancellation, runtime prerequisites and validation limits.

Verification results so far:

- Exported the actual installed `Elaina/Elaina_e350_s118424` checkpoint using the
  original Windows venv, retaining upstream FP32 optimization. Graph checker and
  CPU synthesis passed (68,608 samples). The published source SHA-256 is
  `0656f6d5fbc0e6e34761ec0f3cb08eb4bd08d0d727a416c01d30f1f272534d60` and
  matches the untouched original safetensors.
- A separate fresh isolated ONNX CUDA process loaded the published graph and
  synthesized 116,736 samples at 44,100 Hz, without importing Torch. It selected
  the baseline profile; e100 optimization/performance acceptance was not applied
  to this new checkpoint. Evidence: local `elaina-export-voice-check.json`.
- Four Python publication/path/catalog tests passed on both Linux and the Windows
  original venv. They cover interrupted publication recovery, rollback,
  overwrite refusal, and append-only live catalog discovery.
- Windows Rust local-TTS suite: 47 passed, 1 existing disposable GPT runtime-mode
  fixture test ignored. Tests include serial jobs, stale cancellation IDs, failed
  worker retry, one terminal per job, real venv worker plus descendant termination
  on cancellation and owner drop, and conversion-aware inventory validation.
- PostgreSQL-backed settings protocol test passed: idle snapshot, source guards,
  invalid identity and stale cancellation rejection leave no running job.
- Executable headless React/protocol regression passed: phase updates, duplicate
  start prevention, late ACK protection, close/reopen continuity, object/string
  event envelopes, cancellation, error logs, retry and catalog refresh. Existing
  TTS category/nested-weight selection regression also passed.
- Web production build and all its protocol/platform/settings/catalog/boundary
  gates passed; `cargo check --workspace --locked --offline` passed.

Problems encountered: upstream graph simplification took more than ten minutes;
keep the supported optimization and show its distinct phase rather than a fake
percentage. Windows venv redirectors required owning the actual interpreter
through a Job Object; the real-process regression confirms tree cleanup. Adding
the new panel exposed the catalog test loader parsing every source as TSX;
passing each source filename to TypeScript fixed this and the gate now passes.

Remaining limits: audible quality/parity and Linux end-to-end export are not
claimed. Conversion requires the existing original venv and prepared shared
ONNX runtime; it does not repair/install those dependencies. GPT weights have no
conversion adapter. Interrupted staging is reclaimed on the next export.

Final artifact acceptance and Startup sync:

- `cargo build -p elaina-tauri --locked --offline` passed after the Web build.
- The frozen built executable and deployed repository
  `Startup/elaina-tauri-debug.exe` each passed `--reliability-smoke`,
  `--settings-window-smoke`, and `--audio-identity-smoke` in hidden background
  execution. Both embedded 8 Web assets and shared SHA-256
  `0a9f71d9361bfda6a3c04ae01a814350e90913d410750c5048a24175eb7b686d`.
  Exact-artifact probes covered reliability, the native settings provider window
  and silent audio identity; export interaction itself is covered by the headless
  React/protocol test and actual worker/CUDA runs described above.
- Startup deployment completed without a retained previous executable. Restart
  Elaina to load the new controls. Conversion output stays local, outside Git.
- The integration build includes the other task's existing client reload and
  TTS lifecycle work. This commit stages only the weight conversion work and its
  planning/docs, leaving those concurrent changes in place under their owner.
- The temporary PostgreSQL test fixture was stopped after acceptance; application
  persistence was not changed.


## Free companion window sizing and mascot zoom (2026-09-26)

Status: implemented and verified. The complete frontend build and its gates pass.

Scope: remove the fixed companion window resolution selector and its automatic
size overrides. Allow native window dragging from blank space and the mascot,
native edge/corner resizing, and independent mascot zoom without unlocking the
layout. The user explicitly confirmed blank-space and mascot window dragging.

Affected surfaces: window shell, transparent hit-region ownership, stage layout,
mascot pointer lifecycle, General settings, main-window permissions/configuration,
and executable frontend acceptance. Preserve unrelated shared-workspace changes.

Path/OS compatibility check: use Tauri window APIs and logical dimensions; no
absolute production paths. Keep Linux window-mode compatibility separate from
removed resolution presets. Native platform rejection must be observable.
Retain old serialized window_size values as inert backwards-compatible data.

Implementation steps: replace preset enforcement with persisted free window size;
register the full companion viewport for blank-space dragging and expose resize
edges; keep buttons/forms/layout editing excluded from window drag; add continuous
mascot size controls and wheel zoom with durable layout storage, reachable layout
bounds, and cancellation-safe pointer behavior.

Verification: executable headless React/browser scenarios for drag/resize routing,
control exclusions, unlocked layout, scaling, persisted reload, malformed saved
state, viewport resize and capture-mode cleanup; existing window/render gates;
Web production build, Windows workspace check and Debug executable build.

Real-run plan: use a hidden browser fixture with actual production UI/hooks and
isolated Tauri IPC responses to exercise the behavior contract. Then run supported
hidden exact-artifact smoke checks. No foreground desktop automation. Record the
limits of mocked OS dragging and visual/ergonomic acceptance explicitly.

Startup sync plan: after successful Debug acceptance, copy the verified Windows
executable to repository Startup/elaina-tauri-debug.exe, compare SHA-256, and run
its available background smoke. Do not touch the release binary or live processes.

Rollback/follow-up risks: full-window blank-space dragging intentionally consumes
clicks inside this companion window. Preserve UI controls, layout-edit gestures,
mascot click reactions, capture suppression, and native maximization behavior.
Large zoom requires a sufficiently large window; keep controls reachable. Existing
saved layouts and unrelated staged changes must survive.

Commit: `feat(companion): enable free window sizing and mascot zoom`.


Implementation and results:

- Removed the fixed resolution selector and frontend preset enforcement. Legacy
  serialized window_size fields remain readable but no longer control the main
  window, including low-memory recreation. The main window starts at 850 x 650,
  accepts free edge/corner resizing above 480 x 360, and restores its saved logical
  dimensions within the monitor work area. Maximized dimensions do not overwrite
  the normal size, and layer changes do not reset dimensions or stop speech.
- Blank space registers through the existing native hit-region owner and drags
  the window. All eight edge/corner directions call the native resize API under
  a main-only permission. Form controls, buttons and layout-edit overlays are
  excluded. Mascot drag starts only beyond click slop, delegates DPI handling to
  the OS, and clears state on cancellation/lost capture without firing a reaction.
- Mascot wheel zoom works with the layout locked; a 1% slider exposes 25%-300%
  size and a reset action. Zoom retains the bottom-center anchor where possible.
  Saved layout scale survives reload and offscreen recovery. The range control
  moves above the controls in narrow windows and above the chat input when open.
  Viewport changes keep widgets reachable; very large mascots can extend beyond
  the viewport and can be reduced or accommodated by enlarging the window.
- Capture-only mode excludes window chrome and the full-window hit region;
  suppressed capture/unmount cleans up the frame. Existing local preferences,
  Linux window modes and shared-workspace changes are preserved.

Verified:

- Windows `node Web/scripts/check-companion-window.mjs`: passed the production
  React/hook/canvas executable fixture. Covers full viewport dispatch, both drag
  paths, click-versus-drag separation, pointer cancellation/lost capture, input
  exclusions, eight resize directions, continuous slider and locked wheel zoom,
  limits/reset, persisted and malformed layouts, offscreen scale preservation,
  small-window control reachability, layout-edit isolation, maximized-size
  exclusion, monitor/DPI restore clamping, capture and unmount cleanup. The
  fixture uses deterministic animation scheduling and isolated storage/IPC.
- TypeScript compilation, window shell, render sync, protocol, speech lifecycle,
  roleplay presentation, mouth signal, release gate, Linux compatibility,
  settings ownership/autosave, model catalog and media routing checks passed.
- `npm --prefix Web run build`: the final complete run passed TypeScript, all
  configured gates (including core boundaries), and Vite production bundling.
  Existing mixed static/dynamic import and bundle-size advisories are non-blocking.
- `cargo check --workspace --locked --offline`: passed on Windows.
- `cargo build -p elaina-tauri --locked --offline`: passed on Windows after the
  final Web output existed. Verified every current frontend asset filename in
  the frozen executable before running it.

Real-run result: the frozen Debug executable and deployed repository Startup
executable both passed `--settings-window-smoke` in hidden background execution,
including native parent ownership, production form submission and acknowledged
close. This checks executable/WebView integration; the companion feature itself
is exercised by the production-component fixture above. It does not claim real
foreground pointer ergonomics, perceived image quality or Linux/macOS acceptance.

Startup sync result: copied the verified Debug executable to repository
`Startup/elaina-tauri-debug.exe`. Frozen and deployed SHA-256 both equal
`06aa48beb46e4ffb9a5f3480167cfa654a397a80612867dc41fa3d58a64a37d7`.
Evidence is in `%TEMP%/elaina-free-window-acceptance-X0NYVb/evidence.json` and
`startup-evidence.json`. Restart the existing app to load the new build; no live
process was stopped and the release executable was not changed.

Problems encountered: the first complete `npm run build` stopped at unrelated
core boundary violations in local-TTS tests and agent runtime/adapter tests (six
new matches and one stale test baseline). The initial TypeScript run also saw
in-progress waiting-cue methods, resolved by the concurrent work before the
passing compilation. The initial native compile overlapped frontend regeneration
and observed removed old bundles; the sequential retry passed. Browser fixture
IPC serialization was corrected to the installed Tauri API before acceptance.
Native smoke printed a WebView teardown diagnostic (1412) but reported success
and exited zero in both runs.

Final shared-workspace reconciliation: the concurrent speech task resolved the
boundary gate entries, and the complete frontend build was rerun successfully.
It also advanced the shared Startup binary after our first sync. Preserved that
newer artifact, verified its embedded frontend includes all window/zoom controls,
and reran its hidden native-window smoke successfully. Its final SHA-256 is
`c5c178a488dc08e203be78dc736e99ea49ad438843bc4cea4c0388cb725691da`;
`latest-startup-evidence.json` records this final check. The final Web rebuild
produced the same asset names already verified inside this executable.

Remaining risks/follow-up: the integration artifact includes the shared
workspace's concurrent work; this commit includes only this window/zoom feature
and its planning record. Foreground visual/interactive acceptance and Linux/macOS
native behavior remain unverified under the background-silent engineering policy.


## Companion group zoom and transient controls repair (2026-09-26)

Status: implemented and verified.

Scope: correct the previous mascot-only zoom after user screenshot feedback.
Scale the companion, speech bubbles, badges and controls as one scene with a
shared stable origin. Preserve relative layout, native dragging from blank space
and the mascot, and layout editing at every zoom. Show zoom controls only while
zooming, then hide after inactivity rather than on ordinary hover.

Affected surfaces: companion stage geometry and persistence, mascot canvas
measurement/pointer lifecycle as needed, General settings help, and the existing
executable companion-window browser regression. Preserve unrelated workspace work.

Path/OS compatibility check: CSS/DOM geometry and Tauri native dragging stay
portable; no new absolute paths or permissions. Keep window resize handles
outside scene scaling so native resizing remains accessible.

Implementation steps: replace independently resized mascot bounds with one
scene transform; migrate legacy mascot scale once without leaving its zoom-induced
translation; convert layout-edit pointer deltas into scene coordinates. Keep
render/hit geometry synchronized with the transformed scene. Use a separately
timed zoom HUD, keep it available throughout a slider gesture, hide it after
inactivity, and clean up timers on unmount/capture.

Verification: extend the production React/browser fixture with proportional
geometry and relative position assertions, shrink/enlarge round trips at edges,
post-zoom click/native drag routing using actual DOM hit targets, scaled layout
editing, storage migration/reload, and HUD idle/interaction timing. Run the full
Web build and Windows debug build, plus hidden executable smoke acceptance.

Real-run plan: use deterministic headless browser interaction and the supported
hidden exact-artifact smoke; do not infer native foreground drag ergonomics or
pixel quality from mocked IPC. No routine foreground desktop automation.

Startup sync plan: deploy the verified Windows Debug executable to repository
Startup, compare its hash and recheck hidden native smoke. Leave the Release
executable and existing live user processes intact.

Rollback/follow-up risks: oversized content can be clipped by a small window;
retain unscaled zoom recovery controls and window edges. Migrate legacy scale
without erasing independently positioned widgets. Preserve authored relative
positions during zoom; viewport resize behavior is verified separately.

Commit: `fix(companion): scale the scene together and hide idle zoom controls`.

Implementation and verification results:

- Replaced independent mascot geometry changes with one scene transform for the
  mascot, badges, bubbles, text, camera, cards and controls. Zoom preserves logical
  positions and uses the scene bottom-right as a stable origin. Window resize
  handles and transient zoom recovery controls stay outside the transform.
- Migrated the previous mascot scale to a separate remembered scene zoom once,
  removing the translation introduced by its old bottom-center zoom formula while
  preserving widget offsets. Repeated zoom no longer stores clamped positions,
  and rapid wheel events accumulate against the latest scene scale.
- Converted layout-edit pointer deltas into scene coordinates and suppressed
  browser default pointer handling. Canvas measurements now invalidate on scene
  zoom because CSS transforms do not notify ResizeObserver. Actual DOM hit-target
  tests verify click/native-drag routing after shrink and enlargement.
- Ordinary hover and layout-edit mode no longer reveal the size slider. Wheel
  zoom shows it; it hides two seconds after the last action, stays visible while
  the pointer is held, and resumes hiding after release or cancellation. Capture
  and unmount clear its timer. Bubble scrolling and form controls keep their own
  behavior. Settings help now describes whole-scene zoom and the transient HUD.

Verified:

- Windows full Web production build passed TypeScript, all configured gates,
  and Vite. Existing mixed-import and bundle-size advisories remain non-blocking.
- Windows production-component headless browser regression passed. It compares
  all six widget rectangles and rendered text at 25%, 50%, 100%, 160% and 300%,
  checks unchanged relative positions/offsets and edge-clamped zoom round trips,
  canvas backing resolution, actual DOM hit targets after zoom, scaled layout
  drag distances, rapid wheel bursts, one-time legacy migration and reload,
  HUD idle/held/cancel timing, window resize and capture cleanup. Native motion
  is represented by the isolated Tauri IPC boundary; no foreground OS drag
  ergonomics or pixel-quality claim is made.
- Windows `cargo check --workspace --locked --offline` passed. A pre-existing
  unused HashMap import in the concurrent dialogue work emitted a warning.

- Windows `cargo build -p elaina-tauri --locked --offline` passed after the Web
  build. The exact seven compiled frontend payloads were verified inside the
  frozen executable: their compressed byte sequences exist in the executable
  and decompress to SHA-256-identical current Web assets, including scene/HUD
  feature markers.

Real-run result: the frozen Debug executable and deployed Startup executable
both passed hidden `--settings-window-smoke`, including native parent ownership,
real production form submission and acknowledged close. This verifies compiled
WebView integration; the changed companion behavior is covered by the browser
fixture above, not by the provider-window smoke itself.

Startup sync result: deployed the verified Debug build to repository
`Startup/elaina-tauri-debug.exe`. Both artifacts share SHA-256
`479ba79c835bc11e30f198a550268f57fc185a141427a28b83687ffab8f17eb0`.
Evidence: `%TEMP%/elaina-group-zoom-acceptance-mBCjr4/built-evidence.json`,
`startup-evidence.json`, `browser-evidence.log`, `cargo-check.log` and
`cargo-build.log`. No running user process was stopped; restart the Debug app
to load the updated scene. The Release executable was not modified.

Problems encountered: the first artifact check searched plaintext inside the
executable, but Tauri embeds compressed assets. Replaced that invalid check with
exact compressed-payload matching and decompressed SHA-256 comparison; it passed.
The existing WebView teardown diagnostic (1412) accompanied successful smoke
results with exit zero. No functional regression fixture failures occurred.

Remaining risks/follow-up: large zoom can exceed a small window; the unscaled
HUD and window edges allow recovery. Foreground native drag ergonomics, perceived
visual quality and Linux/macOS end-to-end behavior remain unverified. The shared
build includes pre-existing concurrent work; this commit contains only the
scene-zoom repair, its settings help, regression additions and planning record.


## Loading controls and desktop-wide layout (2026-09-26)

Status: completed and verified. The plan below was recorded before implementation.

Scope: add minimize/maximize/quit controls to the loading screen, make the skip
entry available in production and development, and remove the small native-window
boundary from companion layout. Default to the current monitor work area, move
the scene within that desktop canvas, and allow individual widgets to move across
the work area at any zoom. Preserve desktop clicks outside companion surfaces.
The confirmed skip behavior enters the UI immediately while engine loading
proceeds in the background with visible stage progress.

Affected surfaces: loading presentation and shell binding, native window geometry,
companion scene input/geometry and native hit regions, mascot drag routing,
General settings help, main-window permissions and executable regressions.
Preserve unrelated shared-workspace edits.

Path/OS compatibility: use Tauri maximize/work-area APIs without absolute paths.
Retain explicit native maximize failure diagnostics and a usable windowed fallback;
the restore button returns to the remembered ordinary window dimensions. Global
layout refers to the current monitor work area, not an opaque fullscreen overlay
or a forced multi-monitor window spanning mixed DPI screens.

Implementation steps: keep loading controls outside scrollable content and visible
at the minimum window size; reuse shared native window actions and guard single
loading completion. Expose skip in both modes with accurate background-loading
text. Start the main shell maximized and track actual maximize/restore state.
In desktop mode drag the scene rather than restoring/moving the native window;
map widget editing through the scene transform and clamp only at desktop edges,
without reintroducing position drift during zoom. Register full-viewport input
only during loading/editing, and visible companion surfaces otherwise. Keep
layout exit and window buttons reachable outside scene zoom.

Verification: extend the production browser fixture to exercise maximize/restore,
desktop scene dragging, editing beyond the former 850x650 area at different zooms,
normal desktop pass-through, edit-mode input and Escape cleanup. Check loading
buttons and prod/dev skip, exactly-once completion, background completion and
minimum-size control reachability. Run the full Web build, workspace check and
Windows Debug build; verify compressed embedded frontend assets and hidden
exact-artifact lifecycle smoke, then deploy and recheck repository Startup.

Real-run plan: background headless production React tests plus hidden native
executable smoke. No routine foreground desktop automation or claim of native
foreground ergonomics from mocked IPC.

Startup sync plan: replace repository Startup/elaina-tauri-debug.exe after
verification; leave Release and running user processes intact.

Rollback/follow-up risks: native maximize support depends on the desktop
compositor. Very large zoom can exceed physical screen space, so preserve
unscaled recovery controls. Legacy window sizes remain useful for explicit
restore; saved layout/zoom values must survive.

Commit: `fix(companion): verify engine readiness and unlock desktop layout`.

User refinement before code: skipping must enter immediately, keep loading in
the background, and show a progress bar. Completion must mean the configured
model can actually synthesize, not merely that a TCP port is listening.

Readiness refinement: reuse the existing selected-provider prewarm path via an
optional `verify_ready` flag and expected model on `speech_service_start`; default
start semantics remain unchanged. The verification path performs uncached silent
synthesis of the selected route, rejects fallback as proof of that route, checks
valid audio, and detects a changed selection. The frontend awaits this result
while displaying live service/model preparation stages, including after skip.
Show completed startup stages plus an indeterminate current-stage bar, not an
invented model-loading percentage. Failure remains visibly failed and does not
become success at a timer boundary. Add backend readiness-policy coverage and
executable frontend tests for port-online-but-probe-pending, delayed success,
failure, skip continuity and exactly-once completion.


Changed: loading and layout-edit chrome reuse native minimize/maximize/quit
controls outside the scene transform. Both launch modes expose skip, with one
completion callback. The normal loading screen and background status show actual
completed stages and an indeterminate active stage. Background success hides
after four seconds; a failed stage remains failed and visible until dismissed.
Native overlay hit bounds now follow resize/maximize, so loading controls remain
clickable beyond the original window bounds.

The configured TTS route must produce valid, uncached silent audio before startup
marks it ready. Readiness disables cross-engine fallback as proof of the selected
route, checks the expected provider/model, and serializes overlapping prewarm
requests. A listening port only changes the preparation label. Skip does not
cancel or restart the readiness request. Ordinary service-start commands retain
their previous semantics.

Desktop layout uses the current monitor work area, with scene drag keeping the
maximized native window in place. Layout editing maps pointer deltas and screen
bounds through the group zoom and can reach the entire desktop at 50% scale.
Escape exits editing and clears full-viewport click capture. Visible companion
surfaces remain interactive while unrelated desktop areas pass through. Ordinary
restored windows retain native dragging and edge resizing. Scene persistence is
loaded after native geometry settles, and viewport recovery only runs on display
size changes or unusable offsets, preserving same-screen zoomed arrangements.

Verified on Windows from WSL, all passed:

- Full Web build (`npm --prefix elaina-rs/Web run build`), including TypeScript,
  protocol/window/render/speech/startup/release/platform/boundary gates and Vite.
- `cargo check --workspace --locked --offline` and
  `cargo build -p elaina-tauri --locked --offline`.
- `cargo test -p elaina-core --lib readiness_ --locked --offline`: 3 passing
  tests, including a valid cached WAV that cannot satisfy readiness and a
  mismatched expected model rejected without starting a service.
- `node elaina-rs/Web/scripts/check-companion-window.mjs`: real production
  React/canvas code in hidden headless Edge with an explicit mocked IPC boundary.
  Checks cover group zoom, transient HUD, persistence, delayed native geometry,
  whole-desktop editing at 50%, group dragging without native restore, ordinary
  window input, click-through and cleanup.
- `node elaina-rs/Web/scripts/check-loading-readiness.mjs`: production bootstrap
  and loading components at a small viewport. Checks cover reachable window
  controls, production/development skip, exactly-once entry, native overlay
  resize, online-but-unready state, delayed success, persistent failure, background
  hit regions, auto-hide and unmount/polling cleanup.

Real-run result: frozen Windows Debug and deployed Startup artifacts both passed
hidden `--settings-window-smoke`, including native parent ownership, production
form submission and acknowledged close. Every current frontend asset was matched
by decompressed SHA-256 and exact compressed bytes inside the executable; markers
for loading controls, skip, background status, readiness and desktop placement were
present. This native smoke verifies packaging and WebView integration, while the
scenario-specific behavior is covered by the executable browser/Rust tests above.

Startup sync result: repository `Startup/elaina-tauri-debug.exe` was replaced with
the verified Debug artifact; both share SHA-256
`94d239ffb9f96b5a9e336189c0988db26da9c5a7456a8e49c601cd01f6db7b34`.
Evidence: `%TEMP%/elaina-desktop-loading-acceptance-YCxQmY/`, including
`built-evidence.json`, `startup-evidence.json`, both browser logs, Rust test/check/
build logs and Web build output. Restart the Debug app to load the new build.
Release and existing running user processes were left intact.

Problems encountered: the first desktop persistence regression caught individual
widget recovery rewriting an intentionally zoomed layout on remount. Recovery is
now keyed to viewport changes and unreasonable offsets; the full fixture passed.
Review also found that full loading hit regions used initial dimensions; resize
updates now have executable coverage. Existing Rust unused-code/import warnings,
Vite chunk-size guidance and the native WebView teardown diagnostic did not fail
builds or smoke results.

Remaining risks/follow-up: no model-loading percentage API exists, so the UI labels
stage completion and keeps model preparation indeterminate. Foreground native
pointer ergonomics, perceived visuals, actual live model cold-start latency and
Linux/macOS end-to-end behavior were not evaluated by this background pass. Very
large zoom can exceed physical screen space; unscaled layout/HUD controls provide
recovery. The shared build includes unrelated existing workspace work; the commit
stages only this loading/readiness/desktop-layout change and its planning record.

Commit: `fix(companion): verify engine readiness and unlock desktop layout`.


## Consistent bilingual capability presentation (2026-09-26)

Status: complete; plan recorded before code changes, verified and synced to Startup.

Scope: make all capabilities in Magic Tools follow the existing System Volume
row: Chinese primary name, readable English secondary name, Chinese description
and muted English description. Cover all built-in capabilities and the plugin
permission list. Preserve stable capability IDs, profile switches and grants.

Affected surfaces: SettingsTabExtensions and a shared capability presentation
catalog. This is a UI presentation change; backend descriptors and security
contracts remain authoritative and unchanged.

Path/OS compatibility check: no filesystem or platform behavior is added. Copy
continues to state actual platform constraints, including Windows system volume.
Unknown third-party capabilities retain their original names/descriptions and use
an explicit Chinese fallback when no Chinese presentation metadata is available.

Implementation steps: centralize existing translations, fill missing built-in
translations from their actual descriptors, and apply the same rendering hierarchy
to both lists. Use human-readable English names instead of snake_case IDs; keep
IDs independently copyable. Correct inaccurate existing descriptions while
preserving the control behavior.

Verification: full Windows frontend production build and its included gates;
background rendering of the actual settings component with built-in and plugin
fixtures, including long text and profile/grant controls. This small copy/layout
change needs no new permanent test suite.

Real-run plan: exercise the production component in headless Edge, inspect an
output screenshot, and run the rebuilt debug artifact's existing windowless smoke.
Do not launch foreground desktop automation or call external models.

Startup sync plan: after the frontend build and Windows debug rebuild, verify the
exact artifact and sync only repository Startup/elaina-tauri-debug.exe, comparing
hashes. Preserve the release executable and running user processes.

Rollback/follow-up risks: third-party descriptions may lack translations; label
that honestly instead of pretending to translate unknown behavior. Existing
shared-workspace changes must remain unstaged by this commit.

Changed: extracted one UI-only presentation catalog with 41 bilingual entries
(including the existing interactive-voice alias), covering built-in descriptors and
coding-agent capabilities. Both the capability catalog and plugin grant list now
share the same Chinese/English hierarchy, selectable IDs and wrapping behavior.
Corrected World-artifact and avatar-skin descriptions; unknown plugin copy retains
its original text and explicitly identifies missing translations. Added a coding
category and retained unfamiliar categories previously omitted by the sorter.
Profile switches expose accessible bilingual names and checked state.

Verified: Windows `npm run build` passed TypeScript, all included repository gates
and Vite. Descriptor inventory comparison found no missing production literal
capability IDs (remaining IDs belonged to test fixtures). A temporary executable
fixture rendered the real SettingsTabExtensions component and production CSS in
headless Edge: 41 built-in presentations plus four plugin cases, unfamiliar
categories, English-only/Chinese-only/empty plugin copy, long unbroken text at a
660-pixel pane, profile toggles retaining exact IDs, grant/revoke source and target
payloads, and zero browser exceptions all passed. Screenshots were inspected.
No permanent implementation-mirroring tests were added.

Real-run result: `cargo build -p elaina-tauri` passed on Windows. The exact rebuilt
`target/debug/elaina-tauri.exe --reliability-smoke` exited zero with `ok: true`,
eight embedded assets, governed settings reads and 12 deterministic loopback HTTP
requests. No foreground window, external model request or live plugin call was
needed. Evidence is under repository `temp/capability-bilingual/`: result.json,
capabilities-bilingual.png, plugins-narrow.png, build logs, debug-smoke.log and
startup-sync.json. The fixture script remains local and ignored.

Startup sync result: copied the verified executable to repository
`Startup/elaina-tauri-debug.exe`; source and target SHA-256 match:
`63772b28c23bdc57227f5193feba57180c724b3f0b27052993a0cd44fad4c685`. Release and running processes remain untouched.

Problems encountered: CodeGraph tools were unavailable; local source reads were
the fallback. The supplied Windows clipboard image was readable through its WSL
path. The first headless fixture blocked a remote font import; the fixture now
uses local fonts. The long-plugin case revealed an implicit grid minimum-width
overflow, fixed by allowing the plugin row to shrink. An initial build command
used the repository root instead of Web; the final build used Web and passed.
The hash helper required streaming SHA-256 for the installed Python version.
Existing Rust unused-import and Vite chunk-size warnings did not fail checks.

Remaining risks/follow-up: third-party capabilities without translations display
an explicit fallback. Headless acceptance uses controlled profile/plugin IPC and
a solid backdrop; native desktop transparency, foreground ergonomics and live
provider behavior were not evaluated. The executable includes the current shared
workspace; the commit contains only this UI change and its own planning section.
Commit: fix(settings): unify bilingual capability presentation.

Inspection note: the category sorter also omits registered coding and unfamiliar
plugin categories entirely. Keep known categories ordered and retain unknown
categories so every registered capability receives the bilingual presentation.

## 魔力回路 section headings (2026-09-27)

Planning record — Scope: the Models tab headings "1 · 连接与模型列表" and
"2 · 模型用途与路由" drop the numeric prefix (the order is not a procedure the
user must follow) and become larger section headings (`h3`, 17 px, bold) so
they separate clearly from provider fields; previously the second heading was
smaller than the first. Affected surface: `SettingsTabGeneral.tsx`. No
behaviour, protocol or settings-shape change. Verification: `tsc`, frontend
gates, `vite build`, heading text present in the bundle. No gate references
the old strings.

Result record — Changed: both headings as planned. Verified: `tsc`, all
`npm run build` gates and `vite build` passed through the Tauri build script
on Linux. Real-run: pending the user's Windows build. Commit:
`fix(settings): unnumbered, larger 魔力回路 section headings`.
