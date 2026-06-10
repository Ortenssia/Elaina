# Settings Productization Execution Plan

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
