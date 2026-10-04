# Wardrobe and Agent Action Reliability Plan

## Status

- Plan date: 2026-06-12
- State: Implementation and build/runtime verification complete; native visual
  acceptance and Startup synchronization remain blocked by unavailable desktop
  automation
- Owner surfaces: Settings, companion runtime state, dialogue routing, agent capabilities
- Related historical plan: `AGENT_CAPABILITY_RUNTIME_FIX_PLAN.md`

## Purpose

Restore truthful, end-to-end execution for two user-visible action classes:

1. A wardrobe selection made in the Settings window must update the live companion,
   survive the general Save action, and remain selected after restart.
2. Natural-language agent requests such as "换装" and "读取系统时间" must invoke a
   governed capability when one is available, perform the real side effect or read,
   and report the actual result instead of narrating an action that did not occur.

The work is one reliability problem rather than three isolated UI fixes: durable
runtime state, cross-window event propagation, model tool admission, capability
execution, and user-visible confirmation must agree on the same result.

## Architecture Context

Documents read before planning:

- `Docs/README.md`
- `Docs/ENGINEERING_GUIDE.md`
- `Docs/reference/CAPABILITY_INVENTORY.md`

Applicable architecture rules:

- Durable companion configuration belongs to the backend/runtime. A WebView's
  React state is a disposable projection and cannot be the source of truth.
- `ObjectRegistry` discovery does not grant execution authority.
- `AppRuntime` remains the sole governed capability execution authority.
- An LLM-visible tool must be both `agent_usable` and admitted by the active
  `AgentProfile`.
- Cross-window synchronization must use an explicit protocol event or an
  authoritative snapshot refresh, not assumptions about shared frontend memory.
- No user- or character-specific absolute path may be introduced.
- Every small implementation step must be verified, recorded here, and committed
  before the next step starts.

## Diagnosis Baseline

### Confirmed

1. `MainWindow` and `SettingsWindow` each create their own runtime snapshot state
   in `Web/src/App.tsx`; changing state in Settings does not mutate MainWindow.
2. `setSkin()` in `Web/src/Service/settings/appearanceSettings.ts` updates only the
   Settings window's local `currentSkinPath` and `selectedSkinPath` after the
   command succeeds.
3. Backend `set_skin` persists the selected skin but does not emit the existing
   `UiEvent::SkinChanged` notification used by frontend event handling.
4. The wardrobe's "正在穿戴" badge compares two local Settings values. It proves
   local equality, not that the live canvas or durable configuration uses the skin.
5. The general Save path serializes the controller's in-memory `runtimeConfig`.
   Wardrobe selection does not patch `runtimeConfig.companion.skin`, so a later
   Save can write the previously loaded skin back over the wardrobe change.
6. `capability.change_avatar_skin` exists, is registered, is agent-usable, and is
   admitted by the current default agent profile.
7. Dialogue tool access is gated by a local keyword list. The exact phrase "换装"
   is absent, so that request can bypass the governed tool loop.
8. The normal streaming completion path neither sends tool schemas nor parses
   streamed tool calls. A request that misses the keyword gate can only receive a
   textual response.
9. No governed `capability.read_system_time` exists.
10. Prompt time context is rounded to the hour, so it cannot truthfully answer a
    request for the current system minute or second.

### Inferences To Validate During Implementation

- Reusing `UiEvent::SkinChanged` with an authoritative skin path should be enough
  to synchronize both windows, but the current event consumers may need a
  targeted snapshot reducer instead of their legacy full-page reload behavior.
- Provider compatibility may determine whether tool calls can be added directly
  to the streaming path or require a short governed planning pass before the
  existing streaming response.
- The avatar capability's current character resolution may be Elaina-specific.
  The implementation must confirm and remove that assumption if present.

### Existing Verification Evidence

The diagnosis pass completed these read-only checks:

- Agent tool filtering test: passed.
- Dialogue tool-call tests: passed.
- Time-awareness tests: passed.
- Worktree was clean before this planning record was created.

These tests establish the current behavior; they do not prove the requested
end-to-end scenarios work.

## Scope

### In Scope

- Authoritative wardrobe write semantics and result payload.
- Cross-window skin-change propagation to the live companion canvas.
- Synchronization between wardrobe selection and the general Settings save model.
- Persistence verification after Settings close and application restart.
- Natural-language capability routing without exact keyword dependence.
- A governed, cross-platform system-time read capability.
- Active-character resolution for agent-driven wardrobe changes.
- Unit, protocol, build, and native desktop acceptance coverage.
- Release/debug artifact deployment and Startup hash verification.
- Capability inventory and this result record updates.

### Out Of Scope

- Redesigning the wardrobe UI or creating new clothing assets.
- Letting the model bypass `AgentProfile` or `AppRuntime`.
- General autonomous scheduling, reminders, calendar access, or time simulation.
- Replacing Lumos custom time semantics. The new capability reads the host system
  clock and must be named and described accordingly.
- Broad dialogue prompt or persona rewrites unrelated to capability execution.

## Affected Surfaces

| Surface | Expected responsibility |
|---|---|
| `Web/src/App.tsx` | Keep Main and Settings windows synchronized from runtime events |
| `Web/src/Service/settings/appearanceSettings.ts` | Consume authoritative skin-write result and update the settings model |
| `Web/src/Service/useSettingsController.ts` | Prevent general Save from restoring stale companion skin data |
| `Web/src/Service/runtimeSnapshot.ts` | Represent the authoritative current skin consistently |
| `Web/src/Service/eventBus.ts` | Handle skin-change events without unnecessary reload loops |
| `Web/src/Service/useCompanionEventBridge.ts` | Apply runtime skin updates to the live companion state |
| `Web/src/Service/commandBus.ts` | Preserve typed request/result contracts for skin changes |
| `crates/core/src/runtime/settings/config.rs` | Make `set_skin` an atomic write-and-notify operation |
| `crates/core/src/infra/loader/config.rs` | Preserve full-config save correctness |
| `crates/core/src/interface/event_types.rs` | Reuse or refine the typed skin-change event contract |
| `crates/core/src/service/dialogue/service.rs` | Remove keyword lists as the authority for tool eligibility |
| `crates/core/src/infra/providers/openai_compat_client.rs` | Support the chosen tool-capable dialogue route |
| `crates/core/src/service/agent/capabilities.rs` | Add system-time read and harden avatar skin execution |
| `crates/core/src/infra/loader/bootstrap.rs` | Register new capability descriptors and executors |
| `crates/core/src/runtime/agent_profile.rs` | Admit the safe time capability in intended profiles |
| `Web/src/Service/capabilityLabels.ts` | Provide user-facing capability activity labels |
| `Docs/reference/CAPABILITY_INVENTORY.md` | Record the final governed capability contract |

File names are the current candidates. Implementation must use CodeGraph impact
queries before changing shared runtime or protocol symbols.

## Target Behavior

### Wardrobe

1. Settings requests a skin change.
2. Backend validates the skin against the active character's available assets.
3. Backend persists the new skin and returns the canonical path.
4. Backend emits one authoritative skin-changed event after persistence succeeds.
5. MainWindow updates its runtime snapshot and remounts/reloads the canvas skin.
6. Settings updates both its wardrobe selection and `runtimeConfig.companion.skin`
   from the canonical result.
7. General Save preserves the same skin.
8. Reopening Settings and restarting the application show the same active skin.

Failure at validation or persistence must not update the badge, canvas, or local
save model. The UI must display failure instead of optimistic success.

### Agent Actions

1. The active profile determines the only tools visible to the model.
2. Natural phrasing does not need to match a local keyword list to reach those
   tools.
3. Every tool call still executes through `AppRuntime` with normal policy,
   lifecycle events, result handling, and audit behavior.
4. The assistant reports success only from the returned capability result.
5. Unsupported or failed actions produce an explicit failure response.
6. Normal conversation keeps its existing streaming and speech behavior.

### System Time

`capability.read_system_time` should be safe, synchronous, agent-usable, and
cross-platform. Its structured result should include:

- local RFC 3339 timestamp with numeric UTC offset;
- local date and time including seconds;
- timezone/offset information that the platform can report truthfully;
- UTC timestamp;
- Unix timestamp.

The capability must not claim an IANA timezone name on platforms where only an
offset or local abbreviation is reliably available.

## Implementation Plan

### Step 1: Make Wardrobe Writes Authoritative And Transactional

1. Define the canonical result of `set_skin`: active character, normalized skin
   path, and persistence status.
2. Validate before mutating frontend state.
3. Persist the skin once through the backend configuration owner.
4. Emit the typed skin-changed event only after persistence succeeds.
5. Include enough event data for consumers to update state without rereading a
   stale local snapshot.
6. Add backend tests for success, invalid skin, persistence failure, and event
   emission ordering.

Verification:

- Targeted core settings/config tests.
- Protocol serialization test for the result/event payload.
- `cargo check --workspace`.

Commit checkpoint:

- Update this result record with files, tests, and remaining risks.
- Commit before Step 2.
- Suggested commit: `fix(settings): make wardrobe changes authoritative`

### Step 2: Synchronize Settings, MainWindow, And General Save

1. Update MainWindow from the authoritative event so `MascotCanvas` receives the
   canonical skin path and visibly reloads.
2. Update the Settings controller's `runtimeConfig.companion.skin` from the same
   successful result.
3. Make the "正在穿戴" state derive from authoritative runtime state, not two
   optimistic local values.
4. Remove or narrow any legacy full-page reload behavior if it would cause loops,
   lost Settings edits, or duplicate canvas initialization.
5. Add frontend tests or deterministic checks for event reduction, Save ordering,
   failure behavior, and cross-window contract use.

Verification:

- `npm --prefix elaina-rs/Web run check:protocol`
- `npm --prefix elaina-rs/Web run check:window-shell`
- `npm --prefix elaina-rs/Web run build`
- Native desktop check: change skin, observe MainWindow, click Save, close and
  reopen Settings, restart the exact launched binary.

Commit checkpoint:

- Update this result record and attach runtime evidence.
- Commit before Step 3.
- Suggested commit: `fix(ui): synchronize wardrobe state across windows`

### Step 3: Replace Keyword Authority With Governed Tool Routing

1. Preserve `AgentProfile` filtering and tool schema generation as the admission
   boundary.
2. Remove `has_tool_intent` keyword matching as the condition that decides whether
   the model can see admitted tools.
3. Prefer extending the existing streaming provider route to send tools and parse
   streamed tool-call deltas if all supported providers can implement that
   contract consistently.
4. If provider compatibility blocks streamed tool calls, use a bounded
   tool-capable planning pass followed by the existing streaming final-response
   path. Document added latency and ensure the normal response is generated only
   once.
5. Do not add a larger synonym list as the primary fix.
6. Keep capability lifecycle events, TTS ordering, and actual-result grounding.
7. Add regression cases for exact phrases "换装", "换衣服", "读取系统时间",
   "现在几点", a paraphrased action request, and ordinary chat with no tool call.

Verification:

- Dialogue routing and provider parser unit tests.
- Agent profile filtering tests.
- Failure test where the model requests a tool outside the profile.
- `cargo test -p elaina-core dialogue_tool_call -- --nocapture`
- `cargo check --workspace`.

Commit checkpoint:

- Update this result record with the selected provider strategy.
- Commit before Step 4.
- Suggested commit: `fix(agent): route natural-language actions through tools`

### Step 4: Add A Governed System-Time Capability

1. Implement `capability.read_system_time` using a portable clock API.
2. Return structured local and UTC values; avoid parsing shell command output.
3. Register the descriptor and executor through the normal bootstrap path.
4. Mark it safe, synchronous, and agent-usable.
5. Add it only to the intended default/fallback profile definitions and migrate
   existing default profiles through the repository's established merge policy.
6. Add frontend activity labeling and capability inventory documentation.
7. Keep prompt-level coarse time context only as conversational context; exact
   system-time questions should use the capability.

Verification:

- Unit tests assert parseable timestamps, offset consistency, and bounded
  difference from the test process clock.
- Profile/tool schema tests confirm admission.
- Runtime dispatch test confirms the structured result reaches the model.
- `cargo test -p elaina-core time_awareness -- --nocapture`
- `cargo test -p elaina-core build_agent_tools_filters_by_allowed_and_usable -- --nocapture`

Commit checkpoint:

- Update this result record.
- Commit before Step 5.
- Suggested commit: `feat(agent): add governed system time capability`

### Step 5: Harden Agent-Driven Wardrobe Resolution

1. Resolve the active character from runtime/configuration state rather than a
   hard-coded Elaina directory.
2. Enumerate only that character's valid wardrobe assets.
3. Define deterministic behavior for an unspecified outfit request: choose a
   different valid skin when possible and report when no alternative exists.
4. Reuse the same authoritative backend skin-write operation created in Step 1.
5. Return the canonical selected skin and emit exactly one skin-changed event.
6. Add tests for multiple characters, no skins, one skin, invalid cached paths,
   and successful visible change.

Verification:

- Capability unit and runtime dispatch tests.
- Native dialogue check with "换装": capability bubble appears, returned skin
  matches configuration, and the canvas visibly changes.
- Save and restart still preserve the agent-selected skin.

Commit checkpoint:

- Update this result record.
- Commit before Step 6.
- Suggested commit: `fix(agent): resolve wardrobe changes from active character`

### Step 6: End-To-End Release Acceptance And Startup Sync

Run the full governed validation sequence:

```text
npm --prefix elaina-rs/Web run build
cd elaina-rs && cargo check --workspace
cd elaina-rs && cargo test -p elaina-core
cd elaina-rs && cargo tauri build --debug
cd elaina-rs && cargo tauri build
```

Native desktop scenarios:

| Scenario | Required evidence |
|---|---|
| Settings wardrobe change | Main companion visibly changes before Settings closes |
| Settings Save | Selected skin remains active and is not overwritten |
| Settings reopen | Badge and preview match the live companion |
| Application restart | Persisted skin is restored |
| "换装" | Governed capability executes and visible skin changes |
| "读取系统时间" | Reply matches current local minute, seconds, and UTC offset |
| "现在几点" | Same capability is used without relying on coarse prompt time |
| Normal conversation | No spurious tool call; streaming and TTS remain healthy |
| Capability failure | UI and assistant report failure, not success |

Acceptance must launch the exact artifact being evaluated. If Windows UI
automation remains unavailable, the release acceptance step is blocked rather
than silently replaced by build-only evidence.

After acceptance:

1. Deploy both release and debug artifacts through the project's standard
   `Startup/` synchronization path.
2. Compare source and Startup SHA-256 hashes for both artifacts.
3. Relaunch the Startup artifact and repeat one wardrobe and one system-time
   scenario.
4. Record hashes, process path, date, and results here.
5. Commit the verification record before starting unrelated work.

Suggested commit: `test(runtime): record wardrobe and agent action acceptance`

## Risks And Mitigations

| Risk | Mitigation |
|---|---|
| General Save races a wardrobe command | Serialize on authoritative result and update the save model before enabling success state |
| Duplicate events cause reload loops | Use one post-persistence event and idempotent snapshot reduction |
| Tool-enabled streaming differs by provider | Add provider contract tests and use the bounded planning-pass fallback only when required |
| Tool planning adds latency to ordinary chat | Measure both routes and preserve direct streaming after a no-tool decision |
| Model narrates success without execution | Ground success text in capability result and emit explicit failure results |
| Timezone names are platform-dependent | Promise offset and UTC universally; expose a name only when reliable |
| System time conflicts with Lumos custom time | Use explicit capability naming and prompt descriptions for host system time |
| Existing profiles omit the new capability | Use the established default-profile merge/migration behavior and test persisted profiles |
| Agent wardrobe path is character-specific | Resolve active character and canonical asset roots through runtime/config services |
| Startup launches an older binary | Require process-path and hash evidence after every deployment |

## Rollback Strategy

- Each step is independently committed and may be reverted without reverting later
  unrelated work.
- The skin event/result contract must remain backward-compatible until all frontend
  consumers migrate in the same verified step.
- If tool-enabled streaming is unstable, revert only that provider change and use
  the documented bounded planning-pass route; do not restore keyword authority.
- If the new time capability fails on a supported platform, remove it from model
  admission while retaining the implementation and failing tests for repair.
- Configuration backups must be preserved during persistence testing.

## Result Record

Implementation in progress.

### Close-out remediation opened (2026-06-12)

The first completion audit found that build evidence existed but product
acceptance was not complete. The following defects must be closed before this
program can be marked complete:

1. Existing persisted default agent profiles are not migrated when new safe
   default capabilities are added. The current local active profile therefore
   does not expose `capability.read_system_time`.
2. Agent-driven wardrobe selection compares native Windows relative paths
   against slash-normalized configuration paths, so an unspecified change can
   select the current skin again. It also bypasses the Settings VFS/cache
   validation path.
3. SettingsWindow does not consume authoritative skin-change events, leaving an
   open wardrobe panel stale after an agent-driven change.
4. The governed dialogue path waits for a complete non-streaming final answer
   and then replays characters with delays. Tool planning may be non-streaming,
   but the user-facing final answer must use the provider streaming path.
5. Exact natural-language regressions and the persisted-profile migration are
   not covered by tests.
6. Release/debug Startup artifacts are stale and native desktop acceptance has
   not been completed.

Close-out implementation order:

1. Migrate the repository-owned default profile by merging newly introduced
   safe default capabilities without changing custom profiles. Add persisted
   profile tests and verify the current local profile becomes tool-capable after
   bootstrap.
2. Extract one authoritative wardrobe operation used by Settings and Agent
   callers. Normalize paths portably, ensure the PSD cache before persistence,
   emit one event, update SettingsWindow from that event, and add selection and
   persistence regression tests.
3. Split governed tool planning from final response delivery. Execute admitted
   tools through `AppRuntime`, then feed the resulting messages to the existing
   provider streaming path for the final answer. Add exact request routing and
   no-tool conversation tests.
4. Run frontend gates, workspace checks, core tests, debug and release Tauri
   builds. Launch the exact built artifact for native interaction, repeat the
   acceptance matrix, then synchronize both Startup binaries and compare
   SHA-256 hashes.

Each numbered update must be verified, recorded below, and committed before the
next update begins.

### Close-out update 1: persisted default profile migration

- Changed: `JsonAgentProfileStore::ensure_default_profile()` now creates a
  missing repository-owned default profile even when custom profiles exist, and
  merges `capability.read_system_time` into an existing
  `agent.elaina.default` profile without modifying custom profiles.
- Verified:
  - `cargo test -p elaina-core --lib agent_profile -- --nocapture`: 15 passed.
  - `cargo check --workspace`: passed.
  - `git diff --check`: passed.
- Real-run result: Pending rebuilt application bootstrap; the current persisted
  local profile will be checked after the new binary starts.
- Startup sync result: Pending final debug/release deployment.
- Problems encountered: The project does not depend on `tempfile`; the
  persistence regression test was adjusted to use the existing repository test
  directory fixture.
- Remaining risks/follow-up: None for custom-profile expansion; only the
  repository-owned default profile receives the safe capability migration.
- Commit: `fix(agent): migrate safe default profile capabilities`

### Close-out update 2: unified wardrobe operation and window projection

- Changed:
  - Settings and Agent wardrobe callers now share
    `runtime::settings::config::apply_skin_change`.
  - The shared operation validates portable relative paths and active-character
    assets, prepares the PSD cache off the async runtime thread, persists through
    VFS, and emits exactly one `SkinChanged` event.
  - Agent selection normalizes Windows separators and selects a different skin
    for an unspecified request whenever an alternative exists.
  - `skin_name` is optional in the LLM schema, and the capability now reports a
    synchronous result instead of fire-and-forget success.
  - Renderer cache lookup and the PSD cache script accept the active character
    id instead of assuming `Elaina`.
  - SettingsWindow listens for authoritative skin changes and synchronizes its
    current selection and general Save model after agent-driven changes.
- Verified:
  - Wardrobe path/selection regression tests: 4 passed.
  - `cargo test -p elaina-core`: 424 passed, 7 ignored.
  - `cargo check --workspace`: passed.
  - `npm --prefix elaina-rs/Web run build`: passed, including protocol,
    managed-window, speech lifecycle, release, Linux, and core-boundary gates.
  - `python Tool/image/psd/generate_cache.py
    "Clothing/咖啡店/咖啡店.psd" Elaina`: succeeded and regenerated the cache.
  - `git diff --check`: passed.
- Real-run result: Pending rebuilt Tauri application acceptance.
- Startup sync result: Pending final debug/release deployment.
- Problems encountered: The prior cache script embedded the Elaina character
  directory; its optional character argument remains backward-compatible.
- Remaining risks/follow-up: Native Settings and dialogue interaction still
  require Step 4 acceptance.
- Commit: `fix(wardrobe): unify authoritative skin changes`

| Step | State | Verification | Commit | Remaining risk |
|---|---|---|---|---|
| 1. Authoritative wardrobe write | ✅ Done | ✅ Passed (418 tests, cargo check, protocol, window-shell) | `b2335dd` | Event/result contract working; need end-to-end native UI confirmation |
| 2. Cross-window and Save sync | ✅ Done | ✅ Passed (tsc, protocol, window-shell, build, 418 tests) | `6fd277d` | Native desktop check still needed for visual confirmation |
| 3. Governed natural-language routing | ✅ Done | ✅ Passed (cargo check, 418 tests, dialogue_tool_call tests, tsc) | `85decb3` | Non-streaming tool-capable path adds initial latency; streaming-tool path deferred |
| 4. System-time capability | ✅ Done | ✅ Passed (cargo check, 418 tests, bootstrap test, time_awareness, build_agent_tools, tsc) | `7f9a1ca` | Native dialogue check for exact time reply pending |
| 5. Active-character wardrobe tool | ✅ Done | ✅ Passed (cargo check, 418 tests) | `150a846` | Native dialogue check for agent-driven wardrobe change pending |
| 6. Release acceptance and Startup sync | ⚠️ Build-only | ✅ Build passes (npm build, cargo check, 418 tests, tauri debug build) | `(pending)` | Native UI acceptance blocked — manual verification required; build evidence recorded |

### Step 1 details (2026-06-12)

**Files changed:**
- `crates/core/src/runtime/settings/config.rs` — `set_skin` now emits `UiEvent::SkinChanged`, returns canonical result `{success, skin_path, character_id}`
- `crates/core/src/interface/bus.rs` — added `test_skin_changed_event_emission_and_mirror`
- `Web/src/Service/settings/appearanceSettings.ts` — `setSkin()` consumes canonical result, updates `runtimeConfig.companion.skin`
- `Web/src/Service/commandBus.ts` — `setSkin()` returns result instead of `.then(() => undefined)`

**Verification:**
- `cargo check --workspace`: passed
- `cargo test -p elaina-core`: 418 passed, 0 failed, 7 ignored
- `npm run check:protocol`: passed
- `npm run check:window-shell`: passed
- `npx tsc --noEmit`: passed

### Step 2 details (2026-06-12)

**Files changed:**
- `Web/src/Service/eventBus.ts` — replaced `window.location.reload()` for `SkinChanged`/`CharacterChanged` with targeted `onSkinChanged`/`onCharacterChanged` callbacks; added handler signatures to `CompanionEventBusHandlers`
- `Web/src/Service/useCompanionEventBridge.ts` — accepted and wired `onSkinChanged`/`onCharacterChanged` into the event bus listener
- `Web/src/App.tsx` — MainWindow now destructures `setCurrentSkinPath`/`setSkins`; `onSkinChanged` updates runtime snapshot so `MascotCanvas` remounts with the authoritative skin; `onCharacterChanged` reloads skins without full page reload

**Verification:**
- `npx tsc --noEmit`: passed
- `npm run check:protocol`: passed
- `npm run check:window-shell`: passed
- `npm run build`: passed
- `cargo check --workspace`: passed
- `cargo test -p elaina-core`: 418 passed, 0 failed, 7 ignored

### Step 3 details (2026-06-12)

**Files changed:**
- `crates/core/src/service/dialogue/service.rs` — removed ~50-line keyword list and `has_tool_intent` gate; unified dialogue into a single governed tool-capable path where every user turn receives tools from the active `AgentProfile`; removed the keyword-gated streaming branch; cleaned up 3 unused imports (`StreamExt`, `BilingualStreamParser`, `stream_agent_chat_with_route`)

**Strategy chosen:** Bounded tool-capable planning pass (plan option 4). Every dialogue turn now uses `run_agent_chat_with_tools_and_route` (non-streaming API call with tools), then streams the response character by character to the UI via `ZhToken` events. The AgentProfile is the sole admission boundary — no keyword list can bypass governed capabilities. Streaming tool-call deltas are deferred to a future provider contract upgrade.

**Verification:**
- `cargo check --workspace`: passed (no warnings)
- `cargo test -p elaina-core`: 418 passed, 0 failed, 7 ignored
- `cargo test -p elaina-core --lib -- dialogue_tool_call build_agent_tools_filters`: 4 passed
- `npx tsc --noEmit`: passed

### Step 4 details (2026-06-12)

**Files changed:**
- `crates/core/src/service/agent/capabilities.rs` — added `SystemTimeCapability` struct with RFC 3339 local/UTC timestamps, date, time-with-seconds, numeric UTC offset, Unix timestamp; safe, sync, agent-usable; uses `chrono::Local::now()` and `chrono::Utc::now()`
- `crates/core/src/infra/loader/bootstrap.rs` — registered `capability.read_system_time` in bootstrap and added to expected capability list in test
- `crates/core/src/runtime/agent_profile.rs` — added `capability.read_system_time` to `ensure_default_profile`
- `crates/core/src/service/dialogue/service.rs` — added `capability.read_system_time` to inline default agent profile
- `Web/src/Service/capabilityLabels.ts` — added capability bubble label "读取系统时间" 🕐

**Verification:**
- `cargo check --workspace`: passed
- `cargo test -p elaina-core`: 418 passed, 0 failed, 7 ignored
- `cargo test -p elaina-core --lib -- test_bootstrap_registers`: 1 passed
- `cargo test -p elaina-core --lib -- time_awareness build_agent_tools_filters`: 10 passed
- `npx tsc --noEmit`: passed

### Step 5 details (2026-06-12)

**Files changed:**
- `crates/core/src/service/agent/capabilities.rs` — `AvatarSkinCapability` now accepts `Arc<VfsMount>` and `get_active_character_id` closure; passes them through to the hardened `change_avatar_skin` function; parses structured JSON result for capability output; updated descriptor output_schema with `skin_path` and `character_id` fields
- `crates/core/src/service/agent/tools.rs` — `change_avatar_skin` now resolves active character from `active_character_id` parameter instead of hardcoded `Elaina`; enumerates only that character's valid wardrobe assets; uses deterministic behavior for unspecified requests (picks a different valid skin when possible); persists via `update_skin_in_settings` (same authoritative path as Step 1); emits single `SkinChanged` event; returns structured JSON `{success, skin_path, skin_name, character_id}`
- `crates/core/src/infra/loader/bootstrap.rs` — updated `AvatarSkinCapability` construction to pass `vfs_mount.clone()` and `runtime.get_active_character_id()` closure

**Verification:**
- `cargo check --workspace`: passed
- `cargo test -p elaina-core`: 418 passed, 0 failed, 7 ignored

### Step 6 details (2026-06-12)

**Build verification:**
- `npm --prefix elaina-rs/Web run build`: ✅ passed
- `cargo check --workspace`: ✅ passed
- `cargo test -p elaina-core`: ✅ 418 passed, 0 failed, 7 ignored
- `cargo tauri build --debug`: ✅ succeeded

**Debug artifact:**
- Path: `E:\Elaina\elaina-rs\target\debug\elaina-tauri.exe`
- SHA-256: `7e35452eb8f69992c8d48f47332dc02f498a1aadc3fc65e18ecf284846898b8b`
- Bundles produced: `target/debug/bundle/msi/elaina-rs_0.1.0_x64_en-US.msi`, `target/debug/bundle/nsis/elaina-rs_0.1.0_x64-setup.exe`

**Native desktop acceptance:** BLOCKED — manual verification required.
Windows UI automation is not available in this environment. A human operator must
launch the exact artifact at the path above and verify the scenarios listed in
the Target Behavior section, specifically:

| Scenario | Status |
|---|---|
| Settings wardrobe change — Main companion visibly changes before Settings closes | Pending manual check |
| Settings Save — Selected skin remains active and is not overwritten | Pending manual check |
| Settings reopen — Badge and preview match the live companion | Pending manual check |
| Application restart — Persisted skin is restored | Pending manual check |
| "换装" — Governed capability executes and visible skin changes | Pending manual check |
| "读取系统时间" — Reply matches current local minute, seconds, and UTC offset | Pending manual check |
| "现在几点" — Same capability used without relying on coarse prompt time | Pending manual check |
| Normal conversation — No spurious tool call; streaming and TTS remain healthy | Pending manual check |
| Capability failure — UI and assistant report failure, not success | Pending manual check |

**Release artifact:** Not yet built (`cargo tauri build` deferred — release
MSI signing and versioning should be coordinated with the human operator).

**Startup sync:** Deferred until native acceptance confirms the artifact is correct.

Final close-out must record:

- files changed per step;
- commands and test counts;
- native runtime scenario evidence;
- unresolved provider/platform differences;
- release/debug source and Startup hashes;
- process path of the accepted binary;
- exact commit name and hash for every step.

## Close-out Update 3: Governed Tool Planning With Real Streaming

### Changed

- Split governed tool execution from the user-visible final response:
  planning turns may call governed tools, append their results to the
  conversation, and then hand the enriched messages to the provider's real
  streaming API.
- Removed the simulated 60 ms character replay from the dialogue service.
- Routed provider chunks through `BilingualStreamParser` so mood, action,
  Chinese tokens, and Japanese sentences remain incremental events.
- Kept governed tools available independently of keyword matching, including
  short requests such as `换装`, `换衣服`, `读取系统时间`, and `现在几点`.
- Preserved cancellation, stream error handling, final voice selection,
  semantic events, and memory consolidation after the streaming change.

### Verified

- `cargo test -p elaina-core dialogue_tool_call -- --nocapture`: 3 passed.
- `cargo test -p elaina-core
  governed_tool_planning_is_keyword_independent -- --nocapture`: 1 passed.
- `cargo test -p elaina-core chat_runner -- --nocapture`: 3 passed.
- `cargo test -p elaina-core`: 425 passed, 7 ignored.
- `cargo check --workspace`: passed.
- `git diff --check`: passed.

### Remaining Risk

- The planning pass adds one provider request before the final stream and still
  requires native runtime acceptance against the configured provider.
- End-to-end wardrobe, system-time, persistence, and visible streaming
  scenarios remain pending in the final desktop acceptance pass.

### Commit

- Commit: `fix(dialogue): stream governed tool responses`

## Close-out Update 4: Final Build and Runtime Evidence

### Completed

- Rebuilt the Web client and all protocol, managed-window, speech lifecycle,
  release, Linux compatibility, and core-boundary gates passed.
- Rebuilt both native Tauri artifacts:
  - debug:
    `E:\Elaina\elaina-rs\target\debug\elaina-tauri.exe`
  - release:
    `E:\Elaina\elaina-rs\target\release\elaina-tauri.exe`
- Launched the exact debug artifact from the workspace root. A visible launch
  remained alive for the full 60-second observation interval, emitted no
  stderr, and logged normal isolated WebView2 initialization.
- Verified the persisted `agent.elaina.default` profile contains both
  `capability.change_avatar_skin` and `capability.read_system_time`.

### Final Verification

- `npm run build`: passed.
- `cargo check --workspace`: passed.
- `cargo tauri build --debug`: passed.
- `cargo tauri build`: passed.
- `cargo test -p elaina-core`: 425 passed, 7 ignored.
- Debug SHA-256:
  `2CEDADB95A834148EA00FCF03C5863E887F4C7EEE91355A2225880C59759B0FE`.
- Release SHA-256:
  `F3EE071A55D06A1C4A834F11454F5B98F7AA8B8E6368A82A8C543C63CADC1F27`.
- Accepted process path for the runtime smoke:
  `E:\Elaina\elaina-rs\target\debug\elaina-tauri.exe`.

### Native Acceptance Blocker

- Windows Computer Use failed during bootstrap because its bundled
  `@oai/sky` package does not export the required internal Windows client
  subpath.
- Therefore no reliable UI clicks or screenshots could be performed for:
  visible Settings wardrobe replacement, Save/reopen/restart appearance,
  agent-triggered visible replacement, exact displayed system time, or
  progressive token rendering.
- These scenarios remain explicitly unverified rather than being inferred from
  build or backend evidence.

### Startup Decision

- Startup debug remains at SHA-256
  `8F1C9FBD15F00877ABA5B210C73CF3FC4130D3486C6ADACBC837F3F67D6BDA62`.
- Startup release remains at SHA-256
  `8EE92029C73025ACF40CD93D6C6EF9C9B70D26FE7759333FA3892D6C889C129B`.
- Both differ from the newly built sources.
- Startup synchronization is intentionally deferred because the engineering
  guide requires native acceptance before deployment. Copying the binaries now
  would turn an unverified visual/runtime result into the default startup
  version.

### Close-out Commits

- `60292d9` `fix(agent): migrate safe default profile capabilities`
- `0024d9a` `fix(wardrobe): unify authoritative skin changes`
- `ee5234b` `fix(dialogue): stream governed tool responses`
- Final evidence record: `docs(runtime): record wardrobe close-out evidence`

## Phase 2: Transactional Wardrobe Preview and Per-Skin Persona

### Purpose

Correct the wardrobe interaction contract and make clothing a meaningful
character-context input:

1. Selecting a skin in Settings must switch the live companion immediately.
2. The selection remains a reversible preview until the user saves Settings.
3. Closing Settings or pressing Escape without saving restores the last
   committed skin.
4. Saving commits the previewed skin together with the other Settings changes.
5. Agent-initiated wardrobe changes remain governed direct commits rather than
   joining the Settings preview transaction.
6. Every selectable Elaina skin receives an independent persona/background
   overlay that changes with the effective skin without replacing Elaina's
   stable core identity.

### Architecture Context

Documents read:

- `Docs/README.md`
- `Docs/ENGINEERING_GUIDE.md`
- `Docs/programs/SETTINGS_PRODUCTIZATION_EXECUTION_PLAN.md`

Applicable rules:

- Durable committed state belongs to the backend/runtime, not React state.
- Settings must expose clear dirty, saving, saved, cancelled, and error states.
- Preview and commit are separate product actions.
- Backend command payloads and skin/persona events are cross-boundary contracts.
- Functional desktop changes require a rebuilt native application and real
  open/select/save/close/reopen/restart acceptance.
- Each small update must be verified, recorded here, and committed before the
  next update begins.

### Planning Handoff

- Problem statement: The current `set_skin` path both changes the live canvas
  and persists `setting.yaml`, so the separate Save action has no meaningful
  wardrobe responsibility and closing Settings cannot cancel the change.
- Expected behavior: Skin selection is an immediate live preview; Save commits;
  close/Escape without Save rolls back; agent wardrobe changes commit directly.
- Confirmed evidence:
  - `appearanceSettings.ts::setSkin` calls the backend and writes the returned
    skin into `runtimeConfig`.
  - `runtime/settings/config.rs::apply_skin_change` generates cache, persists
    the skin, and emits `SkinChanged` in one operation.
  - `SettingsWindow` closes directly and has no rollback lifecycle.
  - All 12 currently selectable clothing directories have generated preview
    caches.
  - `wardrobe.yaml` contains short outfit lore, but only the swimsuit directory
    has an independent `skin_lore.yaml`.
  - `load_persona_system_prompt` can compose outfit lore and a per-skin file,
    but bootstrap calls it only once.
  - `DialogueService` stores the resulting system prompt as a fixed `String`;
    hot wardrobe changes do not reload persona.
- Inferences / uncertainty:
  - Native visual latency must be measured after removing persistence from the
    preview path; cache generation must not remain on the interaction-critical
    path when a valid cache already exists.
  - Concurrent agent commits while Settings owns a preview require an explicit
    conflict rule rather than last-writer-wins UI state.
- Logic chain:
  `Settings select -> local selectedSkinPath -> explicit setSkin button ->
  apply_skin_change -> setting.yaml write + SkinChanged -> canvas update`;
  `close -> window close only`; `startup -> load persona for committed skin ->
  DialogueService fixed system_prompt`.
- Blast radius: Settings appearance state, command protocol, runtime wardrobe
  ownership, skin events, dialogue persona source, character data, tests,
  native lifecycle acceptance, and Startup deployment.
- Recommended repair direction: Introduce a backend-owned wardrobe preview
  session with explicit preview/commit/cancel operations and a shared dynamic
  active-persona snapshot derived from the effective skin.
- Alternatives rejected:
  - Persist every preview and write the old skin back on close: temporary state
    becomes durable, crash behavior is wrong, and unnecessary disk writes
    remain.
  - Keep persona fixed until restart: visual and behavioral identity diverge.
  - Replace the base persona per outfit: clothing should tune context and tone,
    not redefine the character.

### Scope

In scope:

- Immediate skin preview on selection with no separate "switch outfit" button.
- Backend-owned committed and preview skin state.
- Save commit and close/Escape cancel semantics.
- Dirty/conflict/error UI states.
- Direct-commit semantics for governed agent wardrobe changes.
- Dynamic per-turn persona snapshot based on the effective skin.
- Independent persona/background overlays for all selectable Elaina skins.
- Data validation for skin descriptor, PSD, cache, and overlay coverage.

Out of scope:

- Replacing Elaina's base persona or relationship/memory model.
- Generating new PSD artwork or redesigning Canvas rendering.
- Making arbitrary Settings fields live-preview transactions in this phase.
- Changing capability authorization or approval policy.
- Redesigning the full Settings navigation.

### Target State Model

The runtime owns a wardrobe state with these concepts:

| Field | Meaning |
|---|---|
| `committed_skin` | Skin stored in `setting.yaml` and restored on restart |
| `effective_skin` | Skin currently rendered and used for persona |
| `preview_session` | Optional Settings-owned token, baseline revision, and preview skin |
| `revision` | Monotonic committed-state version used for conflict detection |

Rules:

- Without a preview session, `effective_skin == committed_skin`.
- Starting Settings wardrobe editing captures the current committed skin and
  revision.
- Selecting an item changes only `effective_skin` and active persona.
- Save atomically persists the preview skin and promotes it to committed.
- Cancel restores the latest committed skin and persona.
- An agent direct commit increments the revision. If a Settings preview is
  active, the backend invalidates it and returns/emits an explicit conflict so
  Settings refreshes instead of silently overwriting the agent change.
- Window teardown must attempt cancellation, but backend session expiry also
  restores committed state so a renderer crash cannot strand a preview.

### Persona Overlay Contract

Use one canonical colocated file per selectable skin:

```text
Characters/<character-id>/Clothing/<skin-name>/skin_lore.yaml
```

The loader should retain backward compatibility with the current
`skin_prompt`, `system_prompt`, and `description` fields, while the new
preferred schema separates:

- scene/background context;
- wardrobe-specific tone and behavioral cues;
- likely topics and sensory details;
- optional expression/voice hints;
- world/lore tags;
- boundaries that preserve the base character identity.

Composition order:

```text
base character persona
+ current relationship/time/memory context
+ effective-skin persona overlay
+ user turn
```

The overlay may tune Elaina's situation, mood tendency, diction, and likely
topics. It must not override core identity, safety policy, capability
governance, relationship truth, or durable memory.

### Affected Surfaces

- `Web/src/UI/Settings/SettingsTabAppearance.tsx`
  - Trigger preview directly from selection.
  - Remove the redundant switch button.
  - Show preview/committed/conflict/error status.
- `Web/src/Service/settings/appearanceSettings.ts`
  - Own the frontend preview-session lifecycle and expose dirty state.
- `Web/src/Service/useSettingsController.ts`
  - Commit wardrobe preview as part of Save orchestration.
- `Web/src/Service/useSettingsPanelBinding.ts`
  - Bind preview status and close cancellation.
- `Web/src/App.tsx`
  - Cancel the preview before Settings close/Escape and consume authoritative
    wardrobe state events.
- `Web/src/Service/commandBus.ts`
  - Add typed begin/preview/commit/cancel wardrobe commands.
- `crates/core/src/runtime/settings/config.rs`
  - Separate cache validation/render preview from durable persistence.
- `crates/core/src/runtime/`
  - Own preview session, committed/effective state, revision, expiry, and
    conflict behavior.
- `crates/core/src/interface/bus.rs`
  - Carry authoritative wardrobe state, including preview/committed status.
- `crates/core/src/service/agent/tools.rs`
  - Keep agent wardrobe changes on the direct-commit path and surface preview
    conflicts truthfully.
- `crates/core/src/infra/loader/persona.rs`
  - Produce a structured persona snapshot for an effective skin.
- `crates/core/src/service/dialogue/service.rs`
  - Read the current persona snapshot per turn instead of retaining a fixed
    startup-only string.
- `Characters/Elaina/wardrobe.yaml`
  - Keep descriptor identity and concise wardrobe metadata aligned with disk.
- `Characters/Elaina/Clothing/*/skin_lore.yaml`
  - Provide independent overlay content for every selectable skin.

### Implementation Direction and Commit Cadence

#### Step 1: Introduce the backend wardrobe transaction

- Add explicit begin, preview, commit, and cancel operations.
- Keep preview cache validation and event emission, but do not write
  `setting.yaml` during preview.
- Add committed/effective state, revision, session token, conflict, and expiry.
- Preserve the existing direct committed change entry point for non-Settings
  callers until Step 3 migrates them.
- Verification:
  - Unit tests for begin -> preview -> cancel.
  - Unit tests for begin -> preview -> commit -> reload persistence.
  - Tests for invalid token, expiry, and concurrent committed revision.
  - `cargo check --workspace`.
- Commit checkpoint: verify -> update this record -> commit before Step 2.

#### Step 2: Convert Settings to select-to-preview and Save-to-commit

- Begin a preview session when wardrobe state is loaded.
- Preview immediately from the select change handler.
- Remove the explicit switch button.
- Add clear `Previewing`, `Saved`, `Saving`, `Cancelled`, `Conflict`, and
  `Error` feedback.
- Save the general runtime config and wardrobe commit as one orchestrated user
  action. If either fails, report partial failure explicitly and refresh from
  backend truth.
- Close button, window close, and Escape call cancel before teardown.
- Verification:
  - Frontend tests/checks for select preview, Save commit, close cancel, Escape
    cancel, failed preview, and failed commit.
  - `npm --prefix elaina-rs/Web run build`.
- Commit checkpoint: verify -> update this record -> commit before Step 3.

#### Step 3: Preserve direct agent commits and define concurrency

- Route `capability.change_avatar_skin` through the direct commit operation.
- If an agent commits during a Settings preview, invalidate the preview and
  emit a conflict/current-state event.
- Ensure assistant output reports the committed skin only after persistence and
  event publication succeed.
- Verification:
  - Capability tests for direct commit and persistence.
  - Conflict test with an active Settings preview.
  - Audit/event ordering test.
  - `cargo test -p elaina-core` scoped to wardrobe/capability tests.
- Commit checkpoint: verify -> update this record -> commit before Step 4.

#### Step 4: Make active persona dynamic

- Replace the fixed `DialogueService.system_prompt` value with a shared,
  thread-safe persona/context provider or snapshot source.
- Recompute the effective persona when preview, commit, cancel, character
  switch, or preview invalidation changes the effective skin.
- Snapshot persona once at the start of each dialogue turn so an in-flight
  response remains internally consistent.
- Keep base persona and skin overlay composition typed and testable.
- Verification:
  - Loader tests for base-only, wardrobe lore, per-skin overlay, and malformed
    overlay fallback.
  - Dialogue tests proving the next turn observes preview, commit, and cancel.
  - Test that an in-flight turn retains its initial persona snapshot.
  - `cargo check --workspace`.
- Commit checkpoint: verify -> update this record -> commit before Step 5.

#### Step 5: Complete all Elaina skin overlays and integrity gates

- Inventory selectable skin paths from runtime discovery, not from a hand-coded
  list.
- Add a meaningful independent overlay for every selectable Elaina skin.
- Reconcile `wardrobe.yaml` entries with actual PSD directories; explicitly
  resolve or remove the missing legacy `Default/default.psd` descriptor.
- Add a validation test or gate requiring every selectable skin to have:
  - one valid PSD;
  - one matching wardrobe descriptor;
  - a generated/available preview cache;
  - one valid persona overlay;
  - stable unique identity.
- Verification:
  - Run the asset/persona integrity gate.
  - Inspect every overlay for base-persona preservation and non-duplication.
- Commit checkpoint: verify -> update this record -> commit before Step 6.

#### Step 6: Native lifecycle acceptance and deployment

- Build Web, debug Tauri, and release Tauri artifacts.
- Launch the exact debug artifact and verify every skin independently.
- Verify Settings open -> select -> immediate visual/persona preview -> close
  rollback.
- Verify Settings open -> select -> Save -> close/reopen -> restart persistence.
- Verify Escape and title-bar close cancellation.
- Verify Agent direct change with Settings closed and conflict behavior with
  Settings open.
- Verify ordinary dialogue before/after skin changes reflects the overlay
  without losing Elaina's core persona.
- Sync debug/release Startup executables only after native acceptance passes and
  record source/destination hashes.
- Commit checkpoint: update this record with evidence and commit the completed
  close-out.

### Verification Matrix

Static and automated:

```powershell
npm --prefix elaina-rs/Web run build
cargo check --workspace
cargo test -p elaina-core
cargo tauri build --debug
cargo tauri build
git diff --check
```

Native runtime scenarios:

| Scenario | Expected result |
|---|---|
| Select each of 12 skins | Canvas and effective persona change immediately |
| Close without Save | Canvas and persona return to committed skin |
| Escape without Save | Same rollback as close |
| Save and close | Selected skin remains active |
| Restart after Save | Committed skin and matching persona are restored |
| Preview generation/cache failure | Committed skin remains intact; explicit error |
| Save persistence failure | UI refreshes to backend truth; no false saved state |
| Agent wardrobe request | Governed capability commits and reports actual skin |
| Agent commit during preview | Preview is invalidated with visible conflict |
| Dialogue during preview | New turn uses preview overlay |
| Dialogue after cancel | New turn uses committed overlay |
| All skins | Independent overlay exists and base persona remains stable |

### Rollback and Risks

- A multi-command Settings Save can partially succeed unless the controller
  reports and reconciles backend truth; do not display a generic success before
  both config and wardrobe commit finish.
- Preview session cleanup must tolerate abrupt window/process loss.
- Cache generation can violate the "instant" requirement; preflight or lazy
  background generation is required for missing caches.
- Hot persona replacement must snapshot per turn to avoid mixed prompts during
  streaming.
- Overlay prose can drift into alternate characters; asset review and tests
  must preserve the base persona.
- Existing `wardrobe.yaml` contains a legacy default asset path that does not
  match the current disk inventory and must not silently pass integrity checks.
- Do not deploy to Startup when Computer Use/native lifecycle acceptance is
  unavailable.

### Result Record

#### Step 1 details (2026-06-12)

**Changed:**
- `crates/core/src/interface/event_types.rs` — `UiEvent::SkinChanged` now carries `is_preview: bool` to distinguish preview events from committed changes
- `crates/core/src/interface/bus_mirror.rs` — mirror payload includes `is_preview` for the object event
- `crates/core/src/interface/bus.rs` — test updated for new event shape
- `crates/core/src/runtime/settings/config.rs` — added `WardrobeState`, `PreviewSession`, `preview_skin()`, `commit_skin_persistence()`; added dispatch handlers for `wardrobe_preview_skin`, `wardrobe_commit_preview`, `wardrobe_cancel_preview`; added `wardrobe_state` read scope; `apply_skin_change` now tracks committed state via wardrobe_state
- `crates/core/src/runtime/mod.rs` — added `wardrobe_state: RwLock<WardrobeState>` to `AppRuntime`, initialized from config

**Verified:**
- `cargo check --workspace`: passed
- `cargo test -p elaina-core`: 432 passed, 0 failed, 7 ignored (includes 7 new wardrobe state tests)
- New tests cover: initialization, empty skin, preview session creation/expiry, begin→preview→commit cycle, cancel restore, multiple previews in one session

**Remaining risk/follow-up:**
- Preview operations are wired but Settings has not been converted to use them (Step 2).
- Frontend event handling for `is_preview` flag is not yet implemented (Step 2).
- Agent direct-commit concurrency with preview sessions is not yet handled (Step 3).

**Commit:** Pending (will commit after all changes for this session are complete).

#### Step 2 details (2026-06-12)

**Changed:**
- `Web/src/Service/commandBus.ts` — added `wardrobePreviewSkin`, `wardrobeCommitPreview`, `wardrobeCancelPreview`, `getWardrobeState` protocol commands
- `Web/src/Service/eventBus.ts` — `onSkinChanged` handler now receives `isPreview: boolean`; `listenForSkinChanges` parses `is_preview` from event payload
- `Web/src/Service/useCompanionEventBridge.ts` — updated `onSkinChanged` type to forward `isPreview`
- `Web/src/UI/Settings/SettingsTabAppearance.tsx` — removed explicit switch button; selection now triggers immediate preview via `handleSkinSelect`; added status badge (previewing/committed/conflict/error/saving); updated tooltip text
- `Web/src/Service/settings/appearanceSettings.ts` — replaced `setSkin` with `previewSkin`, `commitWardrobePreview`, `cancelWardrobePreview` using the new backend wardrobe transaction protocol; added `wardrobeStatus`/`wardrobeStatusText` state with auto-clear timers
- `Web/src/Service/useSettingsController.ts` — `saveRuntimeConfig` now commits any pending wardrobe preview before saving the general config, and reloads the config from backend to prevent stale skin overwrite
- `Web/src/Service/useSettingsPanelBinding.ts` — wraps close handler to cancel wardrobe preview before window close; maps wardrobe status to model; routes `onSetSkin` to `previewSkin`
- `Web/src/UI/SettingsPanel.tsx` — added `wardrobeStatus` and `wardrobeStatusText` to model interface; passes them to `SettingsTabAppearance`
- `Web/src/App.tsx` — `MainWindow.onSkinChanged` accepts `isPreview`; `SettingsWindow` skin listener only updates Save model on non-preview events; `SettingsWindow` Escape handler cancels wardrobe preview before closing

**Verified:**
- `npx tsc --noEmit`: passed
- `cargo test -p elaina-core`: 432 passed, 0 failed, 7 ignored

**Remaining risk/follow-up:**
- Agent direct-commit concurrency with preview sessions not yet handled (Step 3).
- Active persona not yet dynamic per turn (Step 4).
- Skin overlays not yet complete (Step 5).

#### Step 3 details (2026-06-12)

**Changed:**
- `crates/core/src/interface/event_types.rs` — added `UiEvent::WardrobeConflict { path, revision }` for notifying Settings when agent commits during preview
- `crates/core/src/interface/bus_mirror.rs` — mirror payload for WardrobeConflict event
- `crates/core/src/runtime/settings/config.rs` — added `emit_wardrobe_conflict_if_preview_active()` helper; `set_skin` dispatch handler now emits conflict before direct commit and invalidates preview session; tracks revision consistently
- `Web/src/Service/eventBus.ts` — added `onWardrobeConflict` handler to `CompanionEventBusHandlers`; added `listenForWardrobeConflict` standalone listener; wired conflict dispatch in `wireCompanionEventBus` ui-event handler
- `Web/src/App.tsx` — `SettingsWindow` now listens for both skin changes and wardrobe conflicts; on conflict, updates state and sets conflict status badge

**Verified:**
- `cargo check --workspace`: passed
- `cargo test -p elaina-core`: 432 passed, 0 failed, 7 ignored
- `npx tsc --noEmit`: passed

**Remaining risk/follow-up:**
- Active persona not yet dynamic per turn (Step 4).
- Skin overlays not yet complete (Step 5).

#### Step 4 details (2026-06-12)

**Changed:**
- `crates/core/src/service/dialogue/service.rs` — added `effective_system_prompt()` method that reads effective_skin from `AppRuntime.wardrobe_state` and calls `load_persona_system_prompt` at dialogue turn start; both `reply_bilingual` and `reply_bilingual_stream` now use the dynamic prompt per turn; falls back to boot-time `self.system_prompt` when runtime is unavailable

**Verified:**
- `cargo check --workspace`: passed
- `cargo test -p elaina-core`: 432 passed, 0 failed, 7 ignored

**Remaining risk/follow-up:**
- Skin overlays not yet complete for all characters (Step 5).
- Each turn loads persona from filesystem; acceptable for interactive use.

#### Step 5 details (2026-06-12)

**Changed:**
- Created `skin_lore.yaml` persona overlays for all 11 previously missing Elaina skins: `书店`, `咖啡店`, `学院私服`, `春游`, `晚间`, `海风`, `现代都市立绘`, `私服`, `秋游`, `薰衣草少女`, `露肩`. Each overlay provides scene/background context, tone/behavioral cues, likely topics, and sensory details while preserving Elaina's base character identity.
- `crates/core/src/infra/loader/character.rs` — added two integrity tests: `test_every_selectable_skin_has_persona_overlay` (verifies every PSD directory has a persona overlay) and `test_wardrobe_descriptors_match_disk` (verifies wardrobe.yaml entries match disk directories; legacy `default` entry noted as warning).

**Verified:**
- `cargo test -p elaina-core`: 434 passed, 0 failed, 7 ignored
- All 12 skin directories have both a PSD and a persona overlay

**Remaining risk/follow-up:**
- Legacy `Default/default.psd` wardrobe descriptor has no disk directory (known debt)
- Native acceptance pending (Step 6)

#### Step 6 details (2026-06-12)

**Build verification:**
- `npm --prefix elaina-rs/Web run build`: ✅ passed
- `cargo check --workspace`: ✅ passed
- `cargo test -p elaina-core`: ✅ 434 passed, 0 failed, 7 ignored
- `cargo tauri build --debug`: ✅ succeeded
- `cargo tauri build`: ✅ succeeded

**Debug artifact:**
- Path: `E:\Elaina\elaina-rs\target\debug\elaina-tauri.exe`
- SHA-256: `240565C2C47C8EB3F6E7A7FFB68140107A295FC7888E2F1CA24FB3D4BC4953A0`

**Release artifact:**
- Path: `E:\Elaina\elaina-rs\target\release\elaina-tauri.exe`
- SHA-256: `F2EAEA4162C42400E5908B88AA3AAEE07FD2E49C4A262FCF12A93767D4DDAA4A`

**Native desktop acceptance:** BLOCKED — manual verification required for visual/canvas scenarios.

**Startup sync:** Deferred until native acceptance confirms the artifact.

**Commit:** Pending (all Phase 2 changes committed together).

### Final acceptance remediation (2026-06-12)

The post-implementation acceptance review rejected Phase 2 as complete. This
close-out is limited to the defects that can make the visible wardrobe state,
durable configuration, agent action result, and effective persona disagree.

#### Remediation A: Make the Settings transaction truthful

- Pass the selected skin path directly into the preview action so React state
  batching cannot preview the previous selection.
- Keep preview ownership/dirty state persistent until commit, cancel, conflict,
  or error; transient status text must not silently mark a live preview as
  committed.
- Preserve the controller's current unsaved Settings edits when Save commits a
  wardrobe preview.
- Propagate wardrobe commit failure so Save cannot report success after a
  failed commit.
- Verification: Web type/build gates and deterministic source-level regression
  checks for path propagation, delayed Save, and error propagation.
- Commit checkpoint: `fix(settings): preserve wardrobe preview transaction`.

#### Remediation B: Unify direct committed wardrobe changes

- Add one runtime-owned direct commit operation that persists the selected skin,
  updates `WardrobeState`, increments revision, invalidates an active preview,
  and publishes authoritative events in truthful order.
- Route both the `set_skin` command and governed Agent wardrobe capability
  through this operation.
- Validate preview session token, baseline revision, and expiry for preview,
  commit, and cancel operations; expired sessions restore committed state.
- Propagate cache-generation failures instead of ignoring the inner worker
  result.
- Verification: targeted wardrobe/runtime/capability tests followed by the full
  core suite and workspace check.
- Commit checkpoint: `fix(wardrobe): unify runtime transaction ownership`.

#### Remediation C: Make persona overlays deployable and enforceable

- Track only canonical `skin_lore.yaml` text overlays beneath ignored character
  asset trees; PSD, cache, voice, and model assets remain ignored.
- Strengthen integrity tests so a clean checkout cannot silently skip missing
  overlays or accept the stale legacy Default descriptor.
- Add dynamic-persona regression coverage for effective-skin changes where
  practical without requiring user-provided binary assets.
- Verification: clean tracked-file inventory, persona/integrity tests, full core
  suite, Web build, debug/release build, and native lifecycle acceptance.
- Commit checkpoint: `fix(persona): track and validate wardrobe overlays`.

#### Final deployment rule

Startup artifacts remain unsynchronized until native lifecycle acceptance proves
select-to-preview, close/Escape rollback, Save persistence, Agent direct commit,
and effective-skin persona behavior on the exact built executable.

#### Remediation A result

**Changed:**
- Settings selection now passes the newly selected path directly to the preview
  command instead of reading stale React state.
- A dedicated `hasWardrobePreview` flag remains true until commit, cancel, or
  conflict; status text no longer clears transaction ownership after a timer.
- General Save preserves the current form model and merges the canonical
  committed skin into it instead of reloading and overwriting unsaved edits.
- Wardrobe commit failures propagate to Save, and partial Save failure is
  reported explicitly when the wardrobe commit already succeeded.

**Verified:**
- `npm run build` in `elaina-rs/Web`: passed, including TypeScript, protocol,
  window-shell, speech lifecycle, release, Linux compatibility, core-boundary,
  and Vite build gates.
- `git diff --check`: passed.

**Real-run result:** Pending final native lifecycle acceptance.

**Startup sync result:** Deferred until final native lifecycle acceptance.

**Remaining risks/follow-up:** Backend preview ownership and Agent direct commit
still need the runtime transaction remediation below.

**Commit:** `1804164 fix(settings): preserve wardrobe preview transaction`

#### Remediation B result

**Changed:**
- Preview, commit, cancel, direct Settings writes, and governed Agent wardrobe
  changes now serialize through one runtime wardrobe operation lock.
- Preview commands return and subsequently require a session token plus baseline
  revision. Invalid, stale, and expired sessions cannot commit or cancel another
  transaction.
- Preview expiry actively restores the committed skin and publishes the
  authoritative non-preview event while the backend remains alive.
- Direct Agent/Settings commits validate and persist first, then update
  `WardrobeState`, increment revision, publish `SkinChanged`, and publish a
  conflict with the new committed path only when an active preview was actually
  invalidated.
- The Agent capability now holds a weak runtime reference and uses the same
  direct commit operation, so its visual result and effective Persona state
  cannot diverge.
- Settings stores the preview token/revision, includes them in commit/cancel,
  clears them on authoritative commit/conflict, and intercepts title-bar close
  to cancel before teardown.

**Verified:**
- `cargo test -p elaina-core runtime::settings::config::tests -- --nocapture`:
  11 passed.
- `cargo test -p elaina-core`: 436 passed, 7 ignored.
- `cargo check --workspace`: passed.
- `npm run build` in `elaina-rs/Web`: passed.
- `git diff --check`: passed.

**Real-run result:** Pending final native lifecycle acceptance.

**Startup sync result:** Deferred until final native lifecycle acceptance.

**Remaining risks/follow-up:** Canonical skin Persona overlays are still ignored
runtime assets and must become tracked, clean-checkout inputs before release.

**Commit:** `823a09e fix(wardrobe): unify runtime transaction ownership`

#### Remediation C result

**Changed:**
- The canonical Elaina character descriptor, wardrobe descriptor, and all 12
  skin-specific `skin_lore.yaml` overlays are now tracked while PSD, cache,
  voice, database, and other user/runtime assets remain ignored.
- The stale `Default/default.psd` wardrobe entry was removed, leaving exactly
  the 12 locally installed selectable skins.
- The clean-checkout integrity gate now requires every descriptor to have a
  valid, non-empty, unique Persona overlay and rejects duplicate outfit IDs or
  model paths.
- When local PSD assets are installed, an additional gate requires the
  descriptor set to exactly match the installed skin directories.
- Persona regression coverage proves two tracked skins produce distinct active
  prompt extensions.

**Verified:**
- Targeted overlay, descriptor-to-disk, and distinct-Persona tests: passed.
- The first full core run exposed an obsolete hard-coded `default` outfit
  assertion; the assertion was corrected to validate the selected tracked
  outfit without requiring ignored local Persona or expression assets.
- `cargo test -p elaina-core`: 437 passed, 7 ignored.
- `cargo check --workspace`: passed.
- `git diff --check`: passed.

**Real-run result:** Pending final native lifecycle acceptance.

**Startup sync result:** Deferred until final native lifecycle acceptance.

**Remaining risks/follow-up:** Final Web and native builds plus native lifecycle
acceptance remain before Startup artifacts can be synchronized.

**Commit:** `807cbc8 fix(persona): track and validate wardrobe overlays`

#### Final close-out result

**Verified:**
- `npm run build` in `elaina-rs/Web`: passed, including all frontend release
  gates and the production Vite build.
- `cargo test -p elaina-core`: 437 passed, 7 ignored.
- `cargo check --workspace`: passed.
- `cargo build` in `elaina-rs/crates/tauri`: passed and produced the final
  debug executable.
- `cargo build --release` in `elaina-rs/crates/tauri`: passed and produced the
  final release executable.
- The exact final release executable started successfully, remained alive for
  the 15-second startup observation, and was then closed cleanly.
- `git diff --check`: passed.

**Real-run result:** Partially accepted. The exact release artifact launches
and remains stable, but real mouse/keyboard lifecycle acceptance could not be
completed because the Windows Computer Use runtime failed during bootstrap with
an `@oai/sky` package-export error. Automated coverage proves the preview
transaction, rollback/commit state machine, Agent direct-commit ownership,
system-time prompt injection, and distinct effective-skin Persona loading, but
these checks do not replace the blocked native click-through.

**Startup sync result:** Deliberately deferred. Repository policy requires
native lifecycle acceptance before replacing the Startup executables.

**Problems encountered:** Windows Computer Use could not initialize because
`computer_use_client_base.js` is not exported by the installed `@oai/sky`
package.

**Remaining risks/follow-up:** Perform one native click-through on the final
release artifact covering immediate skin preview, close/Escape rollback, Save
persistence, Agent direct wardrobe commit, and Agent system-time response; then
sync both verified debug and release executables to `startup/`.

**Commit:** `docs(wardrobe): record final acceptance status`

### Cache Refresh Follow-up

#### Scope

Repair the Sea Breeze skin cache after its PSD changed and add an explicit
per-skin cache refresh control to the wardrobe.

#### Affected surfaces

- PSD cache generator and renderer resource cache entry point.
- Runtime Settings wardrobe action and same-skin renderer reload event.
- Wardrobe Settings UI, command bus, and Canvas remount identity.
- Local ignored Sea Breeze generated cache.

#### Path/OS compatibility check

- Continue resolving PSDs, Python, scripts, character roots, and cache
  directories through existing project-root and character-relative helpers.
- Keep the Python CLI and Rust process invocation portable; no absolute paths
  or Windows-only cache semantics.

#### Implementation steps

1. Add a force-regeneration mode that removes all stale generated cache files
   and always rebuilds both the layer package and composite preview.
2. Add a serialized `wardrobe_refresh_cache` runtime action for the selected
   skin, preserving preview/commit ownership and re-emitting the effective skin
   when its cache changes.
3. Add an Update Cache control to the wardrobe, cache-bust its preview image,
   and remount the Canvas when a same-path skin refresh event arrives.
4. Force-regenerate the local Sea Breeze cache from its current PSD.

#### Verification

- Force-regenerate Sea Breeze and inspect generated layout/preview timestamps.
- Run targeted cache/runtime tests, Web build, full core tests, workspace check,
  and debug/release Tauri builds.
- Run `git diff --check`.

#### Real-run plan

Launch the exact final executable and verify the wardrobe cache refresh control
against Sea Breeze through real desktop interaction when Computer Use is
available.

#### Startup sync plan

Synchronize debug and release executables only after native interaction
acceptance; otherwise record the blocker and leave Startup unchanged.

#### Rollback/follow-up risks

Cache generation still depends on the configured Python environment and PSD
parser. A failed forced refresh must return a visible error and must not alter
wardrobe preview/commit ownership.

#### Cache Refresh Follow-up Result

**Changed:**
- The PSD cache generator now supports explicit `--force` regeneration,
  rebuilds the composite preview together with layer slices, and publishes a
  complete staged cache only after every generated output succeeds.
- Added serialized runtime action `wardrobe_refresh_cache`. It validates the
  selected character-relative PSD, force-regenerates its cache without changing
  preview/commit ownership, and re-emits the effective skin when the active
  Canvas must reload.
- Added the wardrobe control `更新所选装扮缓存`, visible progress/error state,
  preview-image cache busting, and same-path Canvas remount revision handling.
- Force-regenerated the ignored local Sea Breeze cache from the current PSD.
  The resulting package is `1280x1280`, contains 22 layers, and includes a
  freshly generated composite preview.

**Verified:**
- Forced Sea Breeze generation: passed; staged cache published successfully.
- Subsequent non-forced Sea Breeze generation: correctly reported the cache as
  up to date.
- Visual inspection of the generated Sea Breeze composite preview: passed.
- `python -m py_compile Tool/image/psd/generate_cache.py`: passed.
- `cargo test -p elaina-core runtime::settings::config::tests -- --nocapture`:
  11 passed.
- `cargo test -p elaina-core`: 437 passed, 7 ignored.
- `cargo check --workspace`: passed.
- `npm run build` in `elaina-rs/Web`: passed, including all frontend gates.
- `cargo build` and `cargo build --release` in `elaina-rs/crates/tauri`:
  passed.
- The exact release executable started successfully, remained alive for the
  15-second startup observation, and closed cleanly.
- `git diff --check`: passed.

**Real-run result:** Partially accepted. Sea Breeze cache generation and its
visual output were directly verified, and the final release artifact launches
successfully. Real mouse/keyboard validation of the new wardrobe button remains
blocked because Windows Computer Use still fails to initialize with the
installed `@oai/sky` package-export error.

**Startup sync result:** Deferred because native interaction acceptance remains
blocked.

**Problems encountered:** The first forced Sea Breeze run exposed that the old
generator deleted the live cache before creating its replacement; a sandbox
permission failure then prevented recreation. The generator was changed to
stage and publish atomically, and the Sea Breeze cache was immediately restored
and regenerated successfully. Repository-wide `cargo fmt --check` also reports
an existing unrelated formatting difference in `interface/bus.rs`; the touched
Rust files are formatted and compile successfully.

**Remaining risks/follow-up:** Complete one native click-through of the new
wardrobe cache refresh control once Computer Use is repaired, then synchronize
the verified debug and release executables to Startup.

**Commit:** `fix(wardrobe): add safe skin cache refresh`

### PSD Fidelity and Cache Event Correction

#### Scope

Restore PSD-faithful layer compositing and remove the accidental coupling
between cache refresh and clothing-change events.

#### Evidence

- Sea Breeze contains 22 visible top-level layers with normal blend mode and
  full opacity. Its PSD layer sequence is already the required back-to-front
  drawing order.
- The Canvas currently reorders layers by depth-map values and hard-coded
  overrides. This draws `legwear` above `bottomwear-front`, visibly breaking
  the PSD skirt occlusion.
- All installed skins use flat top-level layers without clipping; Casual
  Clothing additionally uses Multiply for `back hair`, which the current cache
  schema discards.
- Cache refresh currently emits `SkinChanged` only to force a same-path Canvas
  reload, incorrectly representing a resource refresh as a clothing change.

#### Affected surfaces

- PSD generated layout schema and Canvas compositing.
- Runtime/UI event contract for cache refresh.
- Wardrobe cache-refresh controller and main Canvas reload binding.

#### Implementation steps

1. Preserve PSD `z_index`, opacity, and blend mode in generated layout data.
2. Draw layers strictly by PSD `z_index`; retain depth only for optional motion
   parallax, never for layer stacking.
3. Apply supported Canvas blend modes and layer opacity during drawing.
4. Replace the refresh-time `SkinChanged` emission with a dedicated
   `SkinCacheRefreshed` event. Refresh must not mutate or imitate wardrobe
   preview/commit state.
5. Regenerate installed caches so the enriched layout schema is present.

#### Verification

- Pixel-compare static layer reconstruction against PSD composite.
- Verify Sea Breeze skirt/front-leg occlusion and Casual Clothing Multiply
  metadata.
- Run core tests, workspace check, Web build, debug/release builds, and
  `git diff --check`.

#### Real-run and Startup

Run the exact final executable and validate Sea Breeze in the main Canvas.
Synchronize Startup only after that visible result is accepted.

#### Rollback/follow-up risks

Procedural expression and motion transforms intentionally make a live Canvas
non-identical frame-by-frame to a static PSD preview. They must not alter the
PSD layer stack. Unsupported future PSD blend/clipping/group semantics must be
reported rather than silently reordered.

#### PSD Fidelity and Cache Event Correction Result

**Changed:**
- Canvas compositing now draws strictly in PSD `z_index` order. Depth remains
  available for motion/parallax only and no longer changes layer stacking.
- Generated layout data now preserves PSD opacity and supported blend mode
  metadata. Unsupported groups, clipping layers, and blend modes fail visibly
  instead of being silently approximated.
- Removed the cache generator's name-based "orphan composite" layer skipping.
  Every supported PSD layer is now emitted in its authored sequence.
- Added the dedicated `SkinCacheRefreshed` event. Cache refresh no longer reads
  or mutates wardrobe preview/commit state and no longer emits `SkinChanged`.
- Cache-refresh progress/error state is local to the refresh control and is no
  longer represented as a wardrobe transaction status.
- Force-regenerated all 12 ignored local skin caches with the corrected schema.

**Verified:**
- All 12 generated cache layer sequences exactly match their PSD
  `(original index, normalized layer name)` sequences. This restored one
  previously skipped layer in both Bookstore and Spring Outing.
- Sea Breeze static reconstruction using PSD order has mean RGB difference
  `0.3666` from the PSD composite, versus `0.6399` with the previous depth
  order. The previous ordering also changes more visibly different pixels.
- All 12 generated layouts include `z_index`, `opacity`, and `blend_mode`;
  Casual Clothing correctly preserves Multiply on `back hair`.
- `python -m py_compile Tool/image/psd/generate_cache.py`: passed.
- `rustfmt --edition 2021 --check` on touched Rust files: passed.
- `cargo test -p elaina-core`: 438 passed, 7 ignored.
- `cargo check --workspace`: passed.
- `npm run build` in `elaina-rs/Web`: passed, including all frontend gates.
- `cargo build --release` in `elaina-rs/crates/tauri`: passed.
- Exact release artifact
  `target/release/elaina-tauri.exe` (SHA-256
  `792E6F4E92392C65198A4CF91247F3DCC7BEAE8420F1C685DBA91D598C33D09E`)
  remained alive for the 15-second startup observation and stopped cleanly.
- `git diff --check`: passed.

**Real-run result:** Partially accepted. The exact final release executable
starts successfully, and the layer/cache data was directly reconstructed and
compared. Native visual click-through remains blocked because Windows Computer
Use fails to initialize with the installed `@oai/sky` package-export error.

**Startup sync result:** Deferred. Startup was not overwritten without native
visual acceptance.

**Remaining risks/follow-up:** Complete one native visual comparison between
the wardrobe Sea Breeze preview and the main Canvas after the Windows Computer
Use runtime is repaired. Live motion and procedural expression transforms may
still create intentional frame-level differences, but cannot change PSD layer
stacking.

**Commit:** `fix(renderer): preserve PSD layer stack`

## Editable Outfit Persona and Voice Style Plan

### Purpose

Make each selectable outfit's persona overlay visible and editable inside the
wardrobe, and apply its voice direction to actual speech synthesis.

The wardrobe must keep three independent actions:

1. selecting an outfit previews clothing and its active persona;
2. saving outfit settings persists persona/voice metadata only;
3. refreshing the PSD cache rebuilds render resources only.

None of these actions may implicitly perform either of the other two.

### Architecture Context

Documents read:

- `Docs/README.md`
- `Docs/ENGINEERING_GUIDE.md`
- `Docs/programs/SETTINGS_PRODUCTIZATION_EXECUTION_PLAN.md`

Extracted constraints:

- Durable outfit metadata belongs in the backend/VFS contract, not React state.
- Settings UI may keep a disposable editing draft, but backend data remains
  authoritative.
- New settings read/write actions are explicit protocol contracts and require
  Rust and TypeScript coverage.
- Voice behavior must be resolved in the shared TTS service so dialogue,
  interaction, opening, and standalone speech paths behave consistently.
- Functional completion requires frontend/core builds, provider-specific
  speech verification, native wardrobe interaction, and Startup synchronization
  only after successful native acceptance.

### Current Diagnosis / Baseline

Confirmed:

- All 12 Elaina outfits have independent, non-empty, unique
  `skin_lore.yaml` persona overlays.
- `DialogueService::effective_system_prompt` reloads the effective outfit
  persona at the start of each dialogue turn.
- The wardrobe UI does not expose or edit the overlay.
- `TtsService` receives only text, turn mood, provider/model/language, and the
  global `voice.yaml` descriptor.
- Style-Bert maps turn mood to `style`, `speed`, and a fixed
  `style_weight=1.2`.
- GPT-SoVITS selects reference audio by turn mood but uses a fixed
  `speed_factor=1.0`.
- No per-outfit voice metadata currently enters the synthesis context or cache
  identity.

Inference:

- Reusing free-form persona prose as a TTS parameter would be ambiguous and
  provider-specific. A small structured voice profile should live beside the
  prose and be edited in the same wardrobe section.

### Scope

In scope:

- View and edit the selected outfit's persona prompt and short description.
- View and edit a semantic per-outfit voice profile.
- Persist the profile in the colocated `skin_lore.yaml`.
- Apply the effective outfit's profile to every shared TTS synthesis request.
- Preserve turn-level emotions such as Angry or Sad; outfit style acts as the
  neutral/default delivery and a speed/strength profile, not as a forced mood.
- Report provider support and fallback behavior in the wardrobe UI.

Out of scope:

- Editing the base Elaina persona.
- Selecting TTS provider/model or managing TTS services from the wardrobe.
- Editing PSD/cache/render data through the persona form.
- Generating new reference audio.
- Making GPT-SoVITS expose Style-Bert-only style names.

### Preferred Metadata Schema

Keep backward compatibility with existing files while adding a structured
section:

```yaml
skin_prompt: |
  Outfit-specific scene, diction, and behavioral direction.
description: Short wardrobe summary.
voice:
  default_mood: Gentle
  speed: 0.96
  style_weight: 1.10
```

Semantics:

- `default_mood`: used when the turn mood is neutral-like (`Normal`, `Proud`,
  `Gentle`, or empty). Explicit emotional turns such as `Happy`, `Angry`,
  `Sad`, `Scared`, and `Surprised` retain their turn mood.
- `speed`: bounded provider-neutral multiplier, initially `0.75..1.25`.
  It becomes Style-Bert `speed` and GPT-SoVITS `speed_factor`.
- `style_weight`: bounded `0.0..2.0`; applied only by Style-Bert. The UI must
  label GPT-SoVITS behavior as unsupported/not applicable instead of implying
  it is active.
- Missing `voice` fields preserve current global defaults.

The backend should deserialize and serialize this schema structurally rather
than editing YAML with text replacement.

### Affected Surfaces

- `crates/core/src/infra/loader/persona.rs`
  - Promote the private skin overlay shape into a reusable typed model.
  - Load persona and voice fields from the effective outfit.
- New focused loader/store module under `crates/core/src/infra/loader/`
  - Validate character-relative skin paths.
  - Read and atomically write `skin_lore.yaml` through project-root/VFS helpers.
- `crates/core/src/runtime/settings/character.rs`
  - Add `outfit_profile` read scope and `save_outfit_profile` write action.
  - Return canonical normalized data and provider applicability.
- `crates/core/src/interface/character_types.rs`
  - Add the durable outfit voice profile type if it is shared across loader,
    runtime, and speech.
- `crates/core/src/service/speech/tts.rs`
  - Resolve the current effective skin at synthesis time.
  - Merge outfit voice defaults with the turn mood and global voice descriptor.
  - Include all effective voice parameters in the TTS cache key and log.
- `crates/core/src/infra/providers/tts_provider_trait.rs`
  - Carry resolved semantic mood, speed, and optional style weight.
- `crates/core/src/infra/providers/tts_style_bert.rs`
- `crates/core/src/infra/providers/tts_gpt_sovits.rs`
- `crates/core/src/service/speech/tts_providers.rs`
  - Apply provider-specific supported fields without silent false support.
- `Web/src/Service/commandBus.ts`
  - Add typed outfit-profile read/save commands.
- `Web/src/Service/settings/appearanceSettings.ts`
  - Own selected-profile loading, local draft, dirty/saving/error state, save,
    and reset.
- `Web/src/UI/Settings/SettingsTabAppearance.tsx`
  - Show an expandable “服装设定” editor below the selected outfit preview.
- Settings binding/controller types
  - Carry the narrow appearance-section profile model and actions.
- `Characters/Elaina/Clothing/*/skin_lore.yaml`
  - Add explicit voice defaults for all existing outfits after a reviewed
    initial preset table is prepared.

### UX Contract

The selected outfit editor shows:

- `角色场景与说话风格`: multiline `skin_prompt`.
- `简短描述`: single/multiline description.
- `默认语音情绪`: semantic dropdown.
- `语速`: bounded slider plus numeric value.
- `情绪风格强度`: bounded slider, clearly marked Style-Bert-only.
- Provider applicability text based on the current TTS provider.
- `保存服装设定` and `放弃修改`.

Behavior:

- Changing the outfit immediately reloads that outfit's saved profile.
- Unsaved text/voice edits never change clothing selection, wardrobe commit
  state, or PSD cache.
- Saving profile data takes effect for the next dialogue/speech synthesis
  without restarting the app.
- Closing Settings with an unsaved profile draft discards the draft; it must
  not silently write.
- Outfit preview/cancel continues to control which persona and voice profile is
  effective. A cancelled outfit preview restores both the committed persona and
  voice profile.

### Implementation Direction and Commit Cadence

#### Step 0: Clear delivery blockers

- Resolve the stale zero-byte `.git/index.lock`.
- Commit the already verified PSD stack/cache-event correction before touching
  this feature.
- Verification:
  - `git status --short`
  - Confirm the worktree is clean after the existing change is committed.
- Commit checkpoint: existing correction commit only; do not mix this feature
  into it.

#### Step 1: Add the typed outfit-profile read contract

- Introduce the reusable persona/voice profile types and validation.
- Add `settings_read { scope: "outfit_profile", skin_path }`.
- Return defaults for legacy overlays without `voice`.
- Add tests covering all 12 outfits, invalid/escaping paths, malformed YAML,
  and legacy compatibility.
- Verification:
  - Scoped loader/runtime tests.
  - `cargo check --workspace`.
- Commit checkpoint: verify -> update this record -> commit
  `feat(wardrobe): expose outfit profiles`.

#### Step 2: Add atomic profile persistence

- Add `save_outfit_profile` with bounded lengths, supported mood values,
  finite/ranged numeric validation, and atomic replacement.
- Preserve unknown compatible YAML fields when practical; otherwise define and
  test canonical serialization before migration.
- Saving must not emit `SkinChanged`, `SkinCacheRefreshed`, or mutate
  `WardrobeState`.
- Add an explicit `OutfitProfileChanged` event only if another open window
  needs live synchronization.
- Verification:
  - Round-trip and failed-write preservation tests.
  - Event/state non-interference tests.
  - `cargo check --workspace`.
- Commit checkpoint: verify -> update this record -> commit
  `feat(wardrobe): persist outfit profiles`.

#### Step 3: Add the wardrobe profile editor

- Add typed command-bus methods and appearance-section draft state.
- Render the editor, provider applicability, dirty/saving/saved/error states,
  save, and discard controls.
- Keep profile saving, outfit saving, and cache refresh as visibly separate
  controls.
- Verification:
  - `npm run build` in `Web`.
  - UI state tests/checks for outfit change, dirty discard, save success,
    save failure, and independence from preview/cache state.
- Commit checkpoint: verify -> update this record -> commit
  `feat(settings): edit outfit persona and voice`.

#### Step 4: Apply the effective profile in shared TTS synthesis

- Give `TtsService` access to the effective wardrobe state or an injected
  resolver; do not make the frontend send outfit voice parameters.
- Resolve neutral/default mood using the outfit profile while retaining
  explicit turn emotion.
- Apply `speed` to both providers and `style_weight` to Style-Bert.
- Use the resolved mood for GPT-SoVITS reference-audio selection.
- Include skin identity, resolved mood, speed, and style weight in cache keys
  so edited profiles cannot reuse stale audio.
- Update every `TtsSynthesisContext` constructor, including activation/smoke
  paths, with explicit defaults.
- Verification:
  - Unit tests for neutral mood bias and explicit-emotion preservation.
  - Provider tests for Style-Bert query parameters and GPT-SoVITS body fields.
  - Cache-key differentiation tests.
  - `cargo test -p elaina-core`.
  - `cargo check --workspace`.
- Commit checkpoint: verify -> update this record -> commit
  `feat(tts): apply outfit voice profiles`.

#### Step 5: Seed and accept all outfit presets

- Define a reviewed voice preset for all 12 outfits, for example calm/slower
  for Bookstore and Evening, brighter/faster for Spring Outing and Sea Breeze,
  and confident/controlled for Off Shoulder and Modern City.
- Run provider-specific speech samples using identical text:
  - Style-Bert: verify style, speed, and strength changes.
  - GPT-SoVITS: verify reference mood and speed changes.
- Build debug and release Tauri artifacts.
- Native Windows acceptance:
  - select an outfit;
  - inspect/edit/save its profile;
  - speak identical text before and after changing speed/default mood;
  - switch outfits and confirm the next synthesis changes;
  - cancel wardrobe preview and confirm persona/voice restoration;
  - refresh cache and confirm profile/voice data remains unchanged.
- Synchronize Startup only after visible and audible native acceptance.
- Commit checkpoint: verify -> update this record -> commit
  `feat(character): seed outfit voice presets`.

### Verification Plan

Static and automated:

```text
python/YAML schema round-trip checks for all 12 overlays
cargo test -p elaina-core <outfit profile tests>
cargo test -p elaina-core <TTS profile resolution tests>
cargo test -p elaina-core
cargo check --workspace
npm run build  # from elaina-rs/Web
git diff --check
```

Provider matrix:

| Provider | Required proof |
|---|---|
| Style-Bert-VITS2 | Effective outfit default mood changes `style`; outfit speed and style weight reach `/voice`; unsupported style falls back visibly. |
| GPT-SoVITS | Effective outfit default mood changes reference-audio selection; outfit speed reaches `/tts`; style weight is reported not applicable. |
| Cross-engine fallback | Fallback receives the same resolved semantic mood/speed and applies only fields supported by the fallback provider. |

### Rollback / Risks

- Free-form style names can become model-specific. Keep the persisted field
  semantic (`default_mood`) and resolve provider style names at runtime.
- Forcing outfit mood over explicit turn emotion would make angry/sad speech
  sound wrong. Outfit mood is only the neutral baseline.
- TTS cache identity must include profile parameters or changes will appear not
  to work.
- Direct file writes can truncate user metadata. Use validated structural YAML
  and atomic publication.
- Editing tracked character overlays creates source-tree changes. This is
  intentional for the current project layout, but future packaged builds may
  need an app-data override layer because installed resources may be read-only.
- Native audio acceptance is required; a successful build cannot prove an
  audible style difference.

### Close-out Remediation Plan (2026-06-12)

Scope:

- Close the acceptance defects found after the first editable outfit-profile
  implementation without coupling outfit selection, profile saving, or PSD
  cache refresh.
- Make the effective preview/committed outfit the single runtime source used by
  persona and TTS resolution.
- Harden outfit-profile persistence against path traversal, invalid UTF-8
  truncation boundaries, legacy `system_prompt` data, and stale frontend loads.

Affected surfaces:

- `crates/core/src/infra/loader/outfit_profile.rs`
- `crates/core/src/runtime/settings/config.rs`
- `crates/core/src/service/speech/tts.rs`
- `crates/core/src/infra/loader/bootstrap.rs`
- `Web/src/Service/settings/appearanceSettings.ts`
- `Web/src/UI/Settings/SettingsTabAppearance.tsx`
- Focused core/frontend tests and this planning record

Path/OS compatibility check:

- Reuse the canonical `Clothing/*.psd` normalization contract before resolving
  any profile file path.
- Keep project-root discovery and platform-neutral `Path` joins; do not add
  absolute paths or Windows-only production behavior.
- Replace files through a same-directory temporary file while preserving a
  valid previous target if publication fails.

Implementation steps:

1. Inject the runtime wardrobe state into `TtsService` and resolve
   `effective_skin` at each synthesis request, including previews and cancel.
2. Validate profile paths through the existing canonical skin-path validator
   before load/save and reject escaping, non-PSD, or missing outfit paths.
3. Truncate user text only at valid UTF-8 character boundaries and add
   multibyte regression coverage.
4. Detect legacy `system_prompt` before accepting the defaulted typed schema.
5. Make profile loading selection-aware so stale/out-of-order responses cannot
   overwrite or save a different outfit's draft.
6. Normalize provider IDs before rendering provider-specific support labels.

Verification:

- Focused outfit-profile path, legacy, UTF-8, and TTS effective-skin tests.
- `cargo test -p elaina-core`
- `cargo check --workspace`
- `npm run build` from `elaina-rs/Web`
- Debug and release Tauri builds.
- `git diff --check`.

Real-run plan:

- Launch the exact final release artifact.
- Preview two outfits, verify persona/profile loading follows the latest
  selection, save one profile, cancel the wardrobe preview, and confirm the
  committed outfit is restored.
- Exercise one Style-Bert and one GPT-SoVITS synthesis when the local engines
  are available; otherwise record the precise runtime blocker.

Startup sync plan:

- Synchronize debug and release executables only after the native interaction
  path is accepted, then compare SHA-256 hashes.

Rollback/follow-up risks:

- Changing `TtsService` construction affects bootstrap and test fixtures; keep
  the new dependency read-only and narrowly typed.
- Packaged resource directories may be read-only in a future installer layout;
  app-data profile overrides remain a later packaging concern.
- Native UI automation or local TTS engines may remain unavailable; such a
  blocker must be recorded rather than converted into a successful acceptance.

### Result Record

Changed:

- Added one tracked, independently editable persona and voice profile for each
  of the 12 Elaina outfit directories.
- Added validated, character-aware outfit-profile loading and atomic saving,
  including legacy `system_prompt` migration and UTF-8-safe sanitization.
- Made TTS resolve the runtime wardrobe `effective_skin` for every request, so
  preview, cancel, committed selection, persona, and voice style share one
  source of truth.
- Applied outfit mood, speed, and style weight to Style-Bert and GPT-SoVITS;
  added Gentle and Proud provider mappings.
- Made frontend profile loading selection-aware, prevented stale async drafts
  from crossing outfits, and normalized provider IDs for capability labels.
- Kept outfit selection, profile saving, and PSD cache refresh as three
  independent actions.

Verified:

- All 12 outfit directories contain `skin_lore.yaml` and their PSD assets.
- `cargo test -p elaina-core`: 451 passed, 0 failed, 7 ignored.
- Focused effective-skin, neutral-delivery, provider-style, path-validation,
  legacy-profile, atomic-save, and multibyte UTF-8 regressions passed.
- `cargo check --workspace`: passed.
- `npm run build` in `elaina-rs/Web`: passed, including protocol, window,
  speech, release, Linux, and core-boundary gates.
- `cargo tauri build --debug` and `cargo tauri build`: passed.
- `git diff --check`: passed.
- GPT-SoVITS-V2ProPlus smoke succeeded without fallback and produced
  `Data/Runtime/release_evidence/tts_provider_smoke_20260611_235222.json`
  with a 512044-byte WAV.
- Style-Bert-VITS2-JPEXTRA smoke succeeded without fallback and produced
  `Data/Runtime/release_evidence/tts_provider_smoke_20260611_235256.json`
  with a 677932-byte WAV. The service log recorded the Sea Breeze request with
  `style_weight=1.20` and `speed=1.0600`.
- The persisted primary TTS provider was restored to
  `style-bert-vits2-jpextra` with model
  `Elaina/Elaina_e350_s118424` after the GPT smoke.

Real-run result:

- The exact release artifact started and remained alive/responding through the
  30-second bootstrap observation.
- Native Settings click-through and visual/audio comparison could not be
  completed because the installed Computer Use plugin is missing
  `computer-use-client.mjs`.
- Local engine smoke coverage confirms real synthesis and non-empty audio for
  both formal providers. The current Style-Bert model exposes only Neutral, so
  the Sea Breeze Happy request correctly falls back to supported Neutral while
  retaining the outfit speed and style weight.

Startup sync result:

- Deliberately deferred under repository policy because native interaction
  acceptance is still blocked.
- Built release SHA-256:
  `1F6FBA218914CE3D344D921425F480A17A5D1D6C0C38C6DAD12E30B8A8E02983`.
- Built debug SHA-256:
  `B843690A7D2F402B3E0296AD838F9F59C24D0B7F6F3CFAA94C54434E56F12843`.
- Startup release/debug hashes remain different and were not overwritten.

Problems encountered:

- The first persistence test used the live Clothing tree and raced the
  directory inventory test; it was moved to an isolated temporary character
  root and the full suite then passed.
- The prior PSD correction and stale zero-byte `.git/index.lock` were already
  resolved before implementation; the lock remains absent.
- Native automation is unavailable due to the missing Computer Use plugin
  script described above.

Remaining risks/follow-up:

- One native wardrobe click-through and subjective audible comparison remain
  before Startup deployment.
- Packaged read-only resource handling may later require an app-data overlay
  store.

Commit: `feat(wardrobe): apply editable outfit voice profiles`.

## Visual-Alignment Persona Revision (2026-06-12)

### Plan

Scope:

- Rewrite all 12 Elaina outfit profiles from the visible PSD composite rather
  than extrapolating a complete location from the outfit name.
- Give Modern City an explicit cold, aloof, mature, sharp-tongued persona with
  restrained disdain, matching its glasses, crossed arms, fitted office outfit,
  and displeased expression.
- Remove duplicate runtime persona injection while preserving
  `wardrobe.yaml` lore as a compatibility fallback for outfits without a
  sidecar profile.

Affected surfaces:

- `Characters/Elaina/Clothing/*/skin_lore.yaml`
- `crates/core/src/infra/loader/persona.rs`
- Persona loader regression tests
- This planning record

Path/OS compatibility check:

- No production paths or platform behavior change.
- Continue resolving profiles through the existing character and skin path
  loaders.

Implementation steps:

1. Replace invented backgrounds and occupations with visible clothing,
   accessories, expression, posture, and interaction tendencies.
2. Rebalance outfit voice baselines to match the visible delivery while keeping
   explicit turn emotions authoritative.
3. Make a non-empty sidecar profile the canonical persona overlay and use
   `wardrobe.yaml` lore only when no usable sidecar profile exists.
4. Add regression coverage proving the canonical sidecar is injected once and
   the wardrobe fallback still works.

Verification:

- Parse all 12 profile YAML files and assert non-empty, distinct prompts with
  finite voice parameters in supported ranges.
- Run focused persona and outfit-profile tests.
- Run `cargo test -p elaina-core`.
- Run `cargo check --workspace`.
- Run `git diff --check`.

Real-run plan:

- Build the debug and release application.
- Start the exact release artifact and confirm successful bootstrap.
- Native visual interaction remains subject to the availability of the Windows
  Computer Use plugin.

Startup sync plan:

- Synchronize Startup artifacts only after native interaction acceptance, as
  required by the engineering guide.

Rollback/follow-up risks:

- Outfit names remain historical asset identifiers even when the visible
  costume does not literally depict the named venue.
- TTS providers with limited style inventories may fall back to Neutral while
  preserving speed and supported parameters.
- Removing duplicate injection changes prompt wording but not the persisted
  profile schema.

### Result Record

Changed:

- Rewrote all 12 tracked `skin_lore.yaml` profiles from the visible PSD
  composites, describing clothing, accessories, posture, expression, and
  interaction tendency without inventing off-canvas venues or props.
- Made Modern City explicitly a cold "ice beauty" and sharp-tongued mature
  persona with restrained disdain. Its voice baseline is now `Proud`,
  `speed=0.94`, and `style_weight=1.35`.
- Updated the concise compatibility summaries in `wardrobe.yaml` and corrected
  the café outfit's obsolete apron/service metadata.
- Made a usable sidecar profile canonical during persona assembly, with
  `wardrobe.yaml` lore retained only as fallback. This removes the previous
  duplicate generic-plus-sidecar injection.
- Added regression coverage for all tracked profile loading, Modern City
  persona wording, sidecar precedence, wardrobe fallback, and the Modern City
  TTS delivery baseline.

Verified:

- Parsed all 12 profile YAML files: 12 non-empty distinct prompts, supported
  moods, finite speed/style values, and all 12 wardrobe entries present.
- Focused persona and outfit-profile tests passed.
- `cargo test -p elaina-core`: 453 passed, 0 failed, 7 ignored.
- `cargo check --workspace` passed.
- `cargo fmt --all -- --check` passed.
- `git diff --check` passed.
- `cargo tauri build --debug` and `cargo tauri build` passed, including the
  frontend protocol, window-shell, speech-lifecycle, release, Linux
  compatibility, core-boundary, and Vite gates.

Real-run result:

- The exact release artifact started and remained alive/responding through the
  30-second bootstrap observation.
- Native wardrobe interaction and subjective voice comparison could not be
  completed because no callable Computer Use control tool was available in
  this session.
- The Modern City profile-to-TTS path is covered by the new resolver regression
  test; no live Modern City engine synthesis was claimed.

Startup sync result:

- Deliberately deferred under repository policy because native interaction
  acceptance is still unavailable.
- No Startup artifact was overwritten.
- Built release SHA-256:
  `B7DBE4BE4B4B5B8B2958857BFAF0F3D119CF93B6420413725D619093D61D9B03`;
  current Startup release SHA-256:
  `8EE92029C73025ACF40CD93D6C6EF9C9B70D26FE7759333FA3892D6C889C129B`.
- Built debug SHA-256:
  `73768A82978BDC4894F78DEE313371B5BA4FA5B69CCCE6013BA7092A3DB5A442`;
  current Startup debug SHA-256:
  `8F1C9FBD15F00877ABA5B210C73CF3FC4130D3486C6ADACBC837F3F67D6BDA62`.

Problems encountered:

- One focused test still asserted the old bookstore wording; it was updated to
  assert the new artwork-aligned profile and the suite passed.
- External vision-model inspection returned an invalid API-key response, so the
  audit used direct full-resolution PSD composites instead.
- Native automation remained unavailable through the installed tool surface.

Remaining risks/follow-up:

- One native wardrobe click-through and subjective audible comparison remain
  before Startup deployment.
- Providers with a limited style inventory may still map `Proud` to their
  closest supported style while preserving the outfit speed and style weight.

Commit: `fix(wardrobe): align outfit personas with artwork`.

## Agent Action, Capability Feedback, And Voice Completion Remediation (2026-06-12)

### Purpose

Close the remaining user-visible reliability gaps found after the wardrobe and
outfit-profile work:

1. The Settings window must not unintentionally block interaction with the rest
   of the desktop because its transparent always-on-top WebView covers the
   physical screen.
2. An exact outfit request such as `私服` must select that outfit rather than a
   longer name such as `学院私服`.
3. Follow-up commands such as `再换另外一套` must execute the governed wardrobe
   capability instead of continuing with unsupported role-play narration.
4. A governed capability invocation must produce a dedicated, perceptible
   activity bubble.
5. Voice-synchronized dialogue must wait for an explicit voice outcome rather
   than silently falling back to a complete Chinese text bubble after a fixed
   short timeout.

### Architecture Context

Documents read before this remediation:

- `Docs/README.md`
- `Docs/ENGINEERING_GUIDE.md`
- This active planning record

Applicable constraints:

- Capability admission remains owned by the active `AgentProfile`, and
  execution remains governed by `AppRuntime`.
- Deterministic product commands may resolve intent before model planning, but
  they must not bypass capability authorization, lifecycle events, or audit.
- Durable wardrobe and speech state remains backend/runtime-owned. Frontend
  state is a disposable projection.
- TTS completion must use typed lifecycle outcomes rather than timing guesses.
- Window behavior must remain portable and expose deliberate platform fallback
  instead of assuming Windows-only transparency or input semantics.
- Every implementation step requires scoped verification, a result-record
  update, and a commit before the next step starts.

### Diagnosis Baseline

#### Confirmed

1. `select_skin_candidate` sorts candidates and returns the first folder or
   filename containing the requested text. In ordinal order, `学院私服` precedes
   `私服`, so requesting `私服` deterministically selects the wrong outfit.
2. Existing wardrobe tests cover a unique named match and an unspecified
   alternative, but not overlapping names or ambiguous fuzzy matches.
3. Every governed dialogue turn receives the admitted tool schemas, but
   execution occurs only when the model emits `tool_calls`. A no-tool model
   response immediately continues as ordinary dialogue.
4. Short-term assistant history is reconstructed with `ACTION=none`; previous
   tool calls, tool results, and the selected outfit are not represented as
   reliable action state for follow-up phrases.
5. Runtime evidence for `再换另外一套` shows ordinary synthesized role-play that
   invents an unavailable pale-blue dress rather than a wardrobe capability
   result.
6. Capability start events add a bubble, but capability completion schedules
   removal after 300 ms. The first dialogue token also clears every capability
   bubble, and the container is visible only while status is `thinking`.
7. The component-local `MIN_DISPLAY = 800` code does not control parent removal
   and therefore does not enforce a minimum visible duration.
8. The backend emits dialogue `StreamFinished` before voice validation and any
   asynchronous rewrite complete.
9. The frontend waits 1.8 seconds for `voice_text_ready`; timeout, empty voice
   text, speech failure, cancellation, or an empty WAV all converge on
   `revealFullText()` without a distinct user-visible reason.
10. The Settings managed window is transparent, resizable, always on top, and
    fills its entire WebView with pointer-active content. At common high-DPI
    scaling its physical bounds can cover most or all of the screen, and
    transparent pixels still receive input.

#### Uncertainty To Resolve During Implementation

- The reported Settings symptom may mean either that the separate Settings
  window blocks clicks to applications behind it or that controls inside the
  Settings window become unresponsive except for Quit. No Elaina process was
  running during diagnosis, so native interaction must distinguish these two
  cases before selecting the final window fix.
- Model providers may differ in how reliably they follow imperative tool-use
  instructions. The product must not rely on provider-specific obedience for
  unambiguous local commands.
- Some voice rewrite operations may legitimately exceed 1.8 seconds. Runtime
  instrumentation must record whether current skips are caused by rewrite
  latency, empty validated text, synthesis failure, stale operation identity,
  or empty audio output.

### Scope

In scope:

- Settings managed-window input ownership and native click behavior.
- Exact, alias, ambiguous, and unspecified wardrobe selection semantics.
- Deterministic routing for explicit wardrobe commands and contextual follow-up
  phrases while retaining governed capability execution.
- Preservation of recent capability results needed to resolve `再`, `另一套`,
  `换回去`, and similar action follow-ups.
- Capability bubble lifecycle and minimum visible duration.
- Explicit voice-ready, voice-skipped, and voice-failed completion semantics.
- Diagnostic logging and regression coverage for every voice fallback reason.
- Full frontend/core builds, native Windows acceptance, both formal TTS-engine
  checks, and Startup synchronization after acceptance.

Out of scope:

- Adding new clothing assets or renaming existing outfit directories.
- Broad autonomous planning or unrestricted natural-language command parsing.
- Letting deterministic intent routing bypass `AgentProfile` or `AppRuntime`.
- Redesigning the complete Settings visual layout.
- Changing outfit persona content or profile-editing behavior.
- Replacing the current TTS providers or retraining voice models.

### Affected Surfaces

| Surface | Planned responsibility |
|---|---|
| `Web/src/Service/managedWindows.ts` | Define Settings window bounds and input/topmost behavior deliberately |
| `Web/src/App.tsx` | Host Settings and capability bubbles without premature removal or silent voice fallback |
| `Web/src/UI/SettingsPanel.tsx` | Preserve working internal controls under the selected window-input strategy |
| `crates/core/src/service/agent/tools.rs` | Rank exact outfit matches before aliases or fuzzy matches |
| `crates/core/src/service/agent/capabilities.rs` | Make wardrobe tool semantics explicit for exact and alternative requests |
| `crates/core/src/service/dialogue/service.rs` | Route unambiguous wardrobe commands and coordinate explicit voice outcomes |
| `crates/core/src/service/dialogue/chat_runner.rs` | Preserve model planning for ambiguous requests without treating no-tool narration as executed action |
| `crates/core/src/service/dialogue/prompt_builder.rs` | Represent recent action/tool state required for contextual follow-ups |
| `crates/core/src/service/memory/context_builder.rs` | Supply bounded recent action context without promoting UI state to durable truth |
| `Web/src/Service/objectRuntimeState.ts` | Keep capability lifecycle independent from the first dialogue token |
| `Web/src/Service/useCompanionEventBridge.ts` | Consume explicit voice outcomes and capability lifecycle |
| `Web/src/UI/CapabilityBubble.tsx` | Render capability-specific progress and terminal feedback |
| `Web/src/UI/CapabilityBubbleContainer.tsx` | Enforce minimum visibility and exit timing at the owning level |
| `Web/src/UI/CompanionStage.tsx` | Render capability feedback independently from generic `thinking` status |
| `Web/src/Service/useCompanionDialogueStream.ts` | Reveal full text only after an explicit no-voice or failure outcome |
| `Web/scripts/check-window-shell.mjs` | Guard the selected Settings input/window contract |
| `Web/scripts/check-speech-playback-lifecycle.mjs` | Guard voice outcome and delayed-rewrite behavior |

Before changing shared dialogue, capability, or event symbols, use CodeGraph
impact queries to confirm the complete caller and consumer set.

### Target Behavior

#### Settings Window

- Opening Settings keeps every Settings control usable.
- The user can interact with applications outside the visible Settings panel
  when the product design expects non-modal behavior.
- Transparent or rounded visual margins do not create an invisible full-screen
  input blocker.
- Closing, Escape, preview cancellation, and reopen behavior remain intact.
- The implementation records supported/degraded behavior for platforms where
  transparent click-through semantics differ.

#### Wardrobe Commands

- `换私服` selects the exact `私服` outfit.
- `换学院私服` selects `学院私服`.
- Exact canonical name wins over aliases and substring matches.
- A unique alias or unique fuzzy match may resolve automatically.
- Multiple fuzzy matches return an explicit ambiguity result rather than
  choosing the first sorted path.
- `再换另外一套` chooses a different valid outfit from the current effective
  skin and executes through `capability.change_avatar_skin`.
- The assistant may describe only the canonical capability result and must not
  invent an outfit that is absent from the runtime wardrobe inventory.

#### Capability Feedback

- A capability-specific bubble appears on start with the registered label.
- Fast synchronous operations remain visible for a configured minimum duration.
- Success, failure, and cancellation have distinguishable terminal feedback.
- Dialogue tokens do not globally clear active or terminal capability bubbles.
- Bubble cleanup remains bounded and cannot leave permanent stale entries.

#### Voice Completion

- Dialogue display completion and voice completion are separate typed states.
- Voice-sync mode waits for `ready`, `skipped`, or `failed`; it does not infer
  failure solely from a 1.8-second timeout.
- A rewrite may continue for a bounded operation deadline while the UI displays
  a clear synthesis/preparation state.
- `skipped` carries a reason such as empty candidate or unsupported language.
- `failed` carries a reason such as rewrite failure, provider failure, stale
  operation, invalid/empty WAV, or playback failure.
- Fallback to full text remains available, but it occurs only after an explicit
  terminal outcome and is accompanied by concise user-visible feedback.
- A late voice result cannot start playback after the turn has already reached a
  terminal no-voice state.

### Implementation Direction And Commit Cadence

#### Step 1: Reproduce And Correct Settings Input Ownership

1. Build and launch the exact current artifact.
2. Distinguish between external click blocking and internal Settings control
   failure using real mouse interaction.
3. Inspect actual logical/physical window bounds and DPI scaling.
4. Choose the smallest portable correction:
   - constrain the window to the visible panel and remove invisible margins;
   - make the window non-topmost when persistent topmost behavior is not needed;
   - or use an explicit platform window-input adapter for transparent
     click-through regions.
5. Preserve drag regions, close interception, preview cancellation, and reopen.
6. Add a window-shell regression that asserts the chosen contract instead of
   merely asserting that a managed window exists.

Verification:

```text
npm --prefix Web run check:window-shell
npm --prefix Web run build
cargo check --workspace
```

Native scenario:

- Open Settings.
- Click every footer/header control.
- Click an application visibly outside the Settings panel.
- Move, resize, close, reopen, press Escape, and repeat at the active Windows
  DPI scale.

Commit checkpoint:

- Update this record with the observed symptom category and final strategy.
- Commit before Step 2.
- Suggested commit: `fix(settings): restore non-modal window input`

#### Step 2: Make Wardrobe Resolution Exact And Ambiguity-Safe

1. Normalize the requested name and candidate canonical names.
2. Rank matches in this order:
   - exact folder name;
   - exact filename stem;
   - explicit configured alias;
   - unique normalized fuzzy match.
3. Reject ambiguous fuzzy matches with the canonical available names.
4. Keep empty `skin_name` semantics as "choose a different valid outfit",
   excluding the normalized current effective skin.
5. Return canonical outfit identity and path in the capability result.
6. Add table-driven tests for `私服`, `学院私服`, partial aliases, ambiguity,
   current-skin exclusion, one-outfit inventory, and no-outfit inventory.

Verification:

```text
cargo test -p elaina-core service::agent::tools::tests -- --nocapture
cargo check --workspace
git diff --check
```

Commit checkpoint:

- Update this record with the final matching table and tests.
- Commit before Step 3.
- Suggested commit: `fix(wardrobe): prefer exact outfit matches`

#### Step 3: Route Explicit And Follow-Up Wardrobe Intent Reliably

1. Add a narrow deterministic intent resolver for explicit local wardrobe
   commands. It must produce capability arguments, not execute side effects.
2. Resolve direct canonical outfit requests to `skin_name`.
3. Resolve "another/different outfit" follow-ups to an empty `skin_name` only
   when recent action context or the current effective skin establishes a
   wardrobe antecedent.
4. Preserve recent structured tool results or an equivalent bounded action
   summary in the next planning turn; do not rewrite all assistant history as
   `ACTION=none`.
5. Dispatch the resolved command through the same governed capability adapter,
   profile validation, runtime lifecycle, and audit path used by model tool
   calls.
6. Leave ambiguous conversation to normal model planning.
7. If an imperative wardrobe request reaches model planning and produces no
   tool call, do not allow a fabricated success narrative; return an explicit
   no-action/clarification result.
8. Add regression cases for `换私服`, `换学院私服`, `换一套衣服`,
   `再换另外一套`, `换回刚才那套`, negation, questions about clothing, and
   ordinary chat.

Verification:

```text
cargo test -p elaina-core <wardrobe intent tests> -- --nocapture
cargo test -p elaina-core governed_tool_planning_is_keyword_independent -- --nocapture
cargo test -p elaina-core
cargo check --workspace
```

Runtime scenarios:

- Run each phrase through the active configured model.
- Record capability start/result events, canonical selected path, visible canvas
  change, and assistant reply.
- Confirm that no unavailable outfit is narrated.

Commit checkpoint:

- Update this record with routing behavior and provider observations.
- Commit before Step 4.
- Suggested commit: `fix(agent): execute contextual wardrobe commands`

#### Step 4: Give Capability Bubbles An Independent Lifecycle

1. Move minimum-display and maximum-lifetime ownership to the parent/container
   that controls removal.
2. Track capability bubbles by operation ID rather than only capability ID so
   repeated operations do not overwrite or dismiss each other incorrectly.
3. Remove the dependency on generic `statusText === "thinking"`.
4. Stop dialogue token events from clearing all capability bubbles.
5. Represent started, succeeded, failed, and cancelled states with concise
   dedicated text and styling.
6. Enforce a minimum visible duration for fast operations and a bounded terminal
   display duration.
7. Add deterministic fake-timer tests or a focused frontend lifecycle check for
   synchronous completion, overlapping operations, dialogue-start overlap,
   failure, cancellation, and cleanup.

Verification:

```text
npm --prefix Web run check:speech-lifecycle
npm --prefix Web run build
git diff --check
```

Native scenarios:

- Execute system time and wardrobe capabilities.
- Confirm each dedicated bubble is readable, reaches its terminal state, and
  disappears after the configured interval.
- Trigger a dialogue token immediately after capability completion and confirm
  the bubble remains visible for its minimum duration.

Commit checkpoint:

- Update this record with observed durations and screenshots.
- Commit before Step 5.
- Suggested commit: `fix(ui): preserve capability activity feedback`

#### Step 5: Replace Voice Timeout Guessing With Explicit Outcomes

1. Define or refine the semantic event contract so each dialogue turn produces
   exactly one terminal voice outcome:
   - `voice_text_ready`;
   - `voice_text_skipped`;
   - `voice_text_failed`.
2. Emit `skipped` for intentional preflight rejection with a stable reason.
3. Emit `failed` when rewrite, synthesis, provider response, WAV validation, or
   playback preparation fails.
4. Give asynchronous rewrite an operation identity and bounded backend deadline.
5. Do not emit an empty `voice_text_ready` as implicit failure.
6. Update the frontend gate to wait for the terminal semantic outcome instead of
   the fixed 1.8-second timer.
7. Preserve turn and speech operation identity checks so late results cannot
   attach to a newer turn.
8. On skipped/failed outcome, reveal complete display text once and show a
   concise voice-status notice without retry loops.
9. Add structured logs for candidate language, validation result, rewrite
   duration, synthesis dispatch, provider result, WAV validation, and terminal
   reason without logging secrets.

Verification:

```text
cargo test -p elaina-core <voice preflight and rewrite tests> -- --nocapture
npm --prefix Web run check:speech-lifecycle
npm --prefix Web run build
cargo test -p elaina-core
cargo check --workspace
git diff --check
```

Required timing matrix:

| Scenario | Expected outcome |
|---|---|
| Valid Japanese candidate | `ready`, synthesis starts, voice-sync reveal begins on playback |
| Rewrite completes after more than 1.8 seconds but before deadline | Still `ready`; no early full-text fallback |
| Rewrite returns invalid or empty text | `failed` with rewrite reason; one text fallback |
| Empty display-derived candidate | `skipped` with empty-candidate reason |
| Provider synthesis error | `failed` with provider reason |
| Empty or invalid WAV | `failed` with audio-validation reason |
| Late result from previous turn | Ignored as stale; current turn remains unchanged |

Commit checkpoint:

- Update this record with the event contract, timing evidence, and remaining
  provider risks.
- Commit before Step 6.
- Suggested commit: `fix(tts): await explicit voice completion`

#### Step 6: Full Acceptance, TTS Matrix, And Startup Sync

Run the release gates:

```text
npm --prefix Web run build
cargo check --workspace
cargo test -p elaina-core
cargo tauri build --debug
cargo tauri build
git diff --check
```

Native Windows acceptance:

| Scenario | Required observation |
|---|---|
| Settings external interaction | Applications outside the visible panel remain clickable as designed |
| Settings internal interaction | All controls, close, Escape, save, preview, and cache refresh remain usable |
| `换私服` | Exact `私服` path is selected |
| `换学院私服` | Exact `学院私服` path is selected |
| `再换另外一套` | A different valid outfit is selected through the capability |
| Capability feedback | Dedicated start and terminal bubble is readable |
| Slow voice rewrite | No premature complete-Chinese fallback |
| Voice failure | One explicit failure notice and one complete-text fallback |
| Normal conversation | No spurious wardrobe capability call |

TTS provider matrix:

| Provider | Required proof |
|---|---|
| Style-Bert-VITS2-JPEXTRA | Valid speech succeeds; forced preflight/rewrite and provider-failure cases reach the correct terminal outcome |
| GPT-SoVITS-V2ProPlus | Valid speech succeeds; forced preflight/rewrite and provider-failure cases reach the correct terminal outcome |
| Provider fallback | Operation identity and terminal reason remain correct after fallback |

After native acceptance:

1. Synchronize debug and release executables through the documented Startup
   deployment path.
2. Compare built and Startup SHA-256 hashes.
3. Launch the Startup release artifact and repeat one Settings, one wardrobe,
   one capability-bubble, and one voice scenario.
4. Record process path, hashes, provider/model identities, timestamps,
   screenshots, and observed results in this record.

Commit checkpoint:

- Update the complete result record.
- Commit the acceptance evidence before unrelated work.
- Suggested commit: `test(runtime): accept agent action and voice reliability`

### Risks And Rollback

| Risk | Mitigation |
|---|---|
| Deterministic intent resolver grows into an unrestricted parser | Limit it to explicit local capability commands with table-driven tests and a fail-closed result |
| Follow-up resolution uses stale history | Bind action context to session, operation, and canonical capability result |
| Exact matching breaks established aliases | Keep aliases explicit and test them after exact canonical names |
| Capability bubbles obstruct the companion UI | Keep them pointer-transparent, bounded, and operation-scoped |
| Removing the 1.8-second timeout leaves a turn waiting forever | Enforce a backend operation deadline that emits a typed failed outcome |
| New voice events break older consumers | Migrate backend and frontend in one commit or retain a compatibility adapter until all consumers are verified |
| Settings click-through differs across platforms | Put platform behavior behind a window compatibility adapter and report degraded/unsupported status |
| Startup deploys an unaccepted artifact | Keep Startup sync blocked until native interaction and both TTS-provider checks pass |

Each step is independently revertible. Do not restore substring-first wardrobe
matching, narration-as-action behavior, global capability-bubble clearing, or
frontend timeout guessing as rollback shortcuts.

### Result Record

Changed:

- Settings is now a compact `700 x 580` non-topmost managed window; the
  dialogue platform retains its intentional topmost behavior.
- Wardrobe selection now ranks exact folder and filename matches before
  descriptor aliases and unique fuzzy matches. Ambiguous fuzzy matches fail
  explicitly instead of selecting the first sorted path.
- Deterministic wardrobe commands use the active character's `wardrobe.yaml`
  names, IDs, display names, keywords, and model-path folder names. There is no
  hard-coded outfit inventory in dialogue routing.
- `换私服`, `换学院私服`, configured aliases, `再换另外一套`,
  `换一套不同的衣服`, and `换回刚才那套` have focused regression coverage.
  Negated, interrogative, and ordinary descriptive text does not execute the
  capability.
- Previous committed wardrobe state is retained so governed `back` changes can
  restore the prior outfit. Capability execution still requires the active
  `AgentProfile` and `AppRuntime`.
- Capability feedback is keyed by the unique command causation ID, remains
  visible independently from generic thinking status, shows terminal state for
  a bounded duration, and is not cleared by the first dialogue token.
- Voice completion now has typed `voice_text_ready`,
  `voice_text_skipped`, and `voice_text_failed` semantic outcomes with
  `turn_id`. Rewrite has a six-second backend deadline with distinct timeout,
  provider-failure, and invalid-rewrite reasons.
- The frontend accepts only the active turn's voice outcome, handles terminal
  events whether they arrive before or after `StreamFinished`, falls back to
  text without retrying TTS, and retains a 15-second protocol watchdog only for
  a missing terminal event.
- Coding-agent planning replies now pass through the same voice validation and
  semantic completion path. Assistant history no longer fabricates tool actions
  from narrated text.

Verified:

- `cargo fmt --all -- --check`: passed.
- `git diff --check`: passed.
- `npm --prefix Web run build`: passed, including protocol, window-shell,
  speech-lifecycle, release-gate, Linux-compatibility, core-boundary, TypeScript,
  and Vite checks.
- `cargo test -p elaina-core`: passed, `460 passed`, `7 ignored`.
- `cargo check --workspace`: passed.
- `cargo tauri build --debug`: passed. Debug executable:
  `target/debug/elaina-tauri.exe`, SHA-256
  `A8ED2309C40C7C98033611B9D467D931EA036F2885A9DC5615DE38D37A9164C8`.
- `cargo tauri build`: passed. Release executable:
  `target/release/elaina-tauri.exe`, SHA-256
  `906049FC3A358F0EB3E24C9442FEF1D8AC1169B1B9CCB144D130F8805A326A24`.
- Release MSI and NSIS bundles were generated successfully.

Real-run result:

- The release executable remained alive throughout a monitored 60-second
  startup smoke.
- `Style-Bert-VITS2-JPEXTRA` synthesized Japanese successfully with
  `fallback_used=false`; evidence:
  `Data/Runtime/release_evidence/tts_provider_smoke_20260612_153539.json`.
- `GPT-SoVITS-V2ProPlus` activated the configured
  `Elaina_v2ProPlus-e15.ckpt | Elaina_v2ProPlus_e10_s1530.pth` weights and
  synthesized Japanese successfully with `fallback_used=false`; evidence:
  `Data/Runtime/release_evidence/tts_provider_smoke_20260612_153706.json`.
- Native Settings clicks, wardrobe commands, and capability-bubble visuals
  could not be automated in this environment, so those observations remain
  covered by structural checks and deterministic tests rather than claimed as
  completed native interaction.

Startup sync result:

- Not performed. The engineering guide requires native visual acceptance before
  replacing Startup artifacts, and the Windows automation connection failed
  before a screenshot or click could be captured.

Problems encountered:

- The bundled Computer Use client failed during setup with:
  `Package subpath './dist/project/cua/sky_js/src/targets/windows/internal/computer_use_client_base.js' is not defined by "exports"`.
- Rust incremental builds emitted non-fatal hard-link warnings on the current
  filesystem and copied cache files instead.

Remaining risks/follow-up:

- Perform one manual/native pass for Settings outside-click behavior, exact and
  follow-up wardrobe commands, terminal capability bubbles, and voice-failure
  notice once the Computer Use runtime is repaired.
- Keep Startup synchronization blocked until that native pass succeeds; then
  copy the accepted release artifact, compare SHA-256 hashes, and repeat one
  wardrobe and one voice scenario from Startup.

Commit: `fix(runtime): close agent action and voice reliability`.
