# Wardrobe and Agent Action Reliability Plan

## Status

- Plan date: 2026-06-12
- State: Implementation and build complete; native visual acceptance blocked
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
