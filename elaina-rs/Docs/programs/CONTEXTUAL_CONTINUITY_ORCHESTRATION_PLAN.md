# Contextual Continuity Orchestration Plan

## Scope

Replace the fixed idle greeting and time-hash offline vignettes with two
contextual decisions. While Elaina is running, a bounded private model decision
chooses silence, a follow-up to a recent conversation, or a new topic; only a
new-topic turn may use the existing governed web-research budget. After a
shutdown, a background model inference organizes one plausible travel episode
from the unobserved interval, recent dialogue, and Life state. Its output is
fictional continuity, not an assertion that the process performed actions
while stopped.

## Affected surfaces

- LifeState offline bridge, startup reconciliation, and dialogue prompt.
- A core continuity planner using the configured reasoning route and recent
  same-session dialogue; startup bootstrap and the Tauri scheduler loop.
- Idle scheduler admission and per-turn capability narrowing.
- The active local companion research budget: allow one governed search and
  at most one governed page read for a selected new-topic turn.
- Focused deterministic tests for selection, parsing, persistence, stale-topic
  limits, silence, and research gating.

## Path and OS compatibility

Use the existing project-root LifeState path, repository dialogue store, and
configured model routes. The background planner performs no OS-specific work.
Web reading stays behind existing capabilities and source-attributed discovery
adapters; there is no automatic browser-window launch.

## Implementation steps

1. Add a typed, bounded offline episode outline and remove time-hash friend
   selection. Restore coarse rhythm immediately; organize the episode
   asynchronously after bootstrap using recent conversation only as dated
   context. Under 15 minutes, retain only time/rhythm continuity. Longer gaps
   have a beat budget that scales with elapsed hours; one brief magical action
   is plausible in a short gap, but it must stay one focused event. Give the model explicit
   local start/end times and reject obvious time-of-day contradictions. Persist
   once and share it with subsequent daily Talk prompts.
2. Add a bounded idle decision with explicit `silent`, `follow_up`, and
   `new_topic` outcomes. Require recent dialogue, a minimum quiet interval,
   cooldown, active companion mode, and an available configured model. On
   provider failure, stay silent.
3. Feed approved speaking decisions through the existing scheduler dialogue
   action. Follow-ups use no web tools. New topics may receive only the
   configured proactive search/read budget, with governed auditing and truthful
   degraded behavior if retrieval fails.
4. Keep real website notes source-attributed and distinct from fictional
   travel. Never imply that shutdown-time web visits occurred. Do not turn
   assistant-generated proactive speech into a new user interaction.

## Verification

- `cargo check --workspace --offline`; focused core tests for continuity,
  life reconciliation, scheduler policy, and prompt rendering.
- `cargo build -p elaina-tauri --offline` and a hidden background run with
  structured startup/scheduler logs. Provider-free tests exercise the planner
  parser and policy; a live model or web result must not be claimed unless run.

## Real-run plan

Start the exact debug executable hidden from the repository root, confirm
PostgreSQL readiness and bootstrap, and observe a bounded planner attempt or
clean no-provider degradation without delaying UI boot. Deterministic clock
tests verify quiet-time and offline-window behavior.

## Startup sync plan

Copy the verified Windows debug executable to the repository-root
`Startup/elaina-tauri-debug.exe`, then compare SHA-256.

## Rollback and follow-up risks

The model may be unavailable, so both paths need quiet, honest fallbacks. A
short episode outline is not a canonical life diary. No arbitrary website
content, user-private browsing data, or downloaded pages should be treated as
trusted instructions. Rate limits and provider latency must not block startup
or repeatedly interrupt the user.

## Results (2026-09-25)

- Implemented contextual idle admission and asynchronous offline episode
  planning. A speaking decision must be explicit; model/data failures stay
  silent. Proactive output is stored as assistant speech, not as a fabricated
  user turn. The active local research budget is two governed calls.
- Replaced the time-hash friend event with a model outline bound to the actual
  unobserved interval. The input includes local and UTC endpoints; the parser
  bounds episode size and rejects obvious short-night time contradictions.
  One brief magical act remains valid for a short interval. Old bridge data
  continues to deserialize.
- `cargo check --workspace --offline`, focused continuity tests (3 passing),
  and `cargo build -p elaina-tauri --offline` passed. Earlier targeted life,
  prompt, scheduler, policy, and config suites also passed.
- Hidden run of the exact debug executable from the project root reached
  PostgreSQL readiness and `Bootstrap complete`. The 9-minute unobserved gap
  correctly produced no invented story, clearing an earlier test-generated
  outline that contradicted local time. A prior 28-minute live run exercised
  the provider, persistence, and shared bridge; its flawed output prompted the
  tighter local-time, beat-budget, and magic guidance. The updated provider
  output for a longer gap and the 30-minute idle path were not live-observed;
  their policy boundaries are covered by deterministic tests.
- Synchronized `target/debug/elaina-tauri.exe` to the repository-root
  `Startup/elaina-tauri-debug.exe`; both SHA-256 values are
  `b206e68045244ce6d2879c0185b5a84c07c689a8947de3849f08239e8142b903`.

## Remaining risk

The planner can still choose an unconvincing fictional premise within the
allowed time window. The output is presented as an inference, not an observed
event, and malformed or contradictory output leaves only the time bridge.
Web research remains dependent on the configured provider and existing site
adapters; no public web result is claimed by the hidden startup smoke.

## Interactive startup journey update — plan (2026-09-25)

### Scope and behavior

For an unobserved interval of at least six hours, finish the bounded story
planner before the runtime reports bootstrap readiness. Keep shorter-gap
planning asynchronous. A provider timeout or rejected outline must finish the
loading phase with a time-only bridge, never trap the loading screen. Show a
long-gap outline as an optional, interactive journey card after loading: the
user can move among its beats, dismiss it, reopen it, and ask Elaina about the
selected scene through an explicit dialogue action. Present the story as a
possibility rather than an observed fact.

### Affected surfaces

- Core LifeState read snapshot and frontend DTO for the current offline bridge.
- Tauri startup barrier and frontend runtime-bootstrap wait/step labeling.
- Main-window journey card, its session-local visibility, and welcome-bubble
  coordination. Do not make browser/UI state the durable story source.
- Protocol and Life OS reference text for the added read-only snapshot field.

### Path and OS compatibility

Use the existing LifeState persistence and `settings_read` transport. No new
file paths or platform APIs are required; the Tauri barrier uses the same
cross-platform async planner. Keep the UI inside the current WebView window.

### Implementation steps

1. Add a pure long-gap readiness predicate and expose the existing bridge in
   the LifeState snapshot without changing persisted JSON shape.
2. Await only qualifying long-gap story planning before publishing the app
   context. Retain the 20-second model timeout and a clean no-story fallback.
   Increase frontend status retry coverage and add a visible journey step.
3. Fetch the snapshot during frontend loading, then offer a dismissible,
   reopenable beat card. Only a user click sends a question about a selected
   beat. Suppress the automatic opening bubble while the card is first shown.
4. Update the read contract and verify short-gap/long-gap/no-provider paths.

### Verification and real-run plan

Run frontend build and focused UI logic tests, `cargo check --workspace
--offline`, focused core tests, and a Windows Tauri debug build. Start the
exact executable hidden from the project root, observe bootstrap logs and a
LifeState snapshot. Use deterministic tests for the six-hour boundary and
frontend card navigation; provider failure must reach ready state.

### Startup sync and rollback risk

Sync the verified debug executable to repository-root `Startup` and compare
SHA-256. The loading barrier can add up to 20 seconds for long gaps; the UI
retry window must exceed that. A failed model yields no card, and an old or
short bridge must not reopen one. Interactive visual quality cannot be proven
by the background smoke alone.

### Implementation and verification result

- The six-hour predicate gates a bounded story plan before Tauri publishes
  `app_context`; shorter gaps retain asynchronous planning. The planner only
  returns a domain outline. Tauri persists it and publishes the shared bridge
  after a successful save, preserving the service/runtime boundary.
- `life_state` now exposes the current offline bridge. The frontend waits for
  backend readiness, reads the bridge during loading, and presents a long-gap
  story in a navigable card with explicit question, close, and reopen actions.
  The usual welcome bubble is suppressed while the card first opens.
- Frontend build and its protocol/architecture/release gates passed. The
  standalone startup-selection check passed; focused core continuity tests
  passed (4). `cargo check --workspace --offline` passed before an unrelated
  dependency update changed the shared Cargo lock. A clean isolated checkout
  with this change passed focused core tests and Windows Tauri debug build.
- The first isolated-root smoke could not bootstrap because the test root
  lacked `.env`. After supplying its local configuration, a hidden run of the
  exact debug executable reconciled a 420-minute gap, persisted a two-beat
  outline, logged `Contextual offline travel story organized`, and then logged
  `Bootstrap complete` in that order. The isolated root lacked optional E5,
  outfit, and voice assets, so those degraded; they did not prevent planning.
- The shared workspace has a concurrent provider dependency change. Windows
  Cargo initially failed to download its new crates via Schannel; missing
  archives were fetched from the official crate host and SHA-256 checked
  against Cargo.lock. The final artifact was rebuilt from commit `2fde9d0`
  with that commit's frontend bundle and synced to repository-root
  `Startup/elaina-tauri-debug.exe`. Both executable SHA-256 values are
  `03fe6040be328ed6858593f199ea785a7c0f1b6abb2add0a032cf45bd0aaea61`.
  A fresh hidden run of this exact artifact organized and persisted a two-beat
  story for a 421-minute gap before `Bootstrap complete`; story planning took
  about 6.6 seconds. The process exited after about 20 seconds in the
  stripped-down verification root. Visual layout and click ergonomics remain
  unverified by background evidence.

## Journey notification interaction repair — plan (2026-09-26)

Scope: Replace the automatically expanded startup journey with a compact,
click-to-expand notification. Make both collapsed and expanded surfaces work
with native desktop-overlay hit testing and keep them beside the character.

Affected surfaces: OfflineJourneyCard, main-window startup visibility, companion
stage layout integration, and focused executable frontend interaction coverage.
The story generation and persistence contract stays as implemented.

Path/OS compatibility check: Use CSS viewport coordinates and the existing
HitRegionRegistry transport. No platform-specific input workaround or absolute
production paths. Browser-only verification must distinguish DOM interaction
from native window delivery.

Implementation steps:
1. Keep the story collapsed until the user opens it. Position the compact
   reminder and bounded reader using the actual companion layout, with viewport
   clamping and a non-overlapping side placement where space permits.
2. Register only visible reminder/reader rectangles as native interactive
   regions, updating with layout and expansion. Remove them when hidden.
3. Exercise open, navigation, question, collapse/reopen, keyboard behavior,
   changed geometry and cleanup with an executable UI harness.

Verification: Build Web, run focused selection/layout/interaction checks and
existing build gates. Build Windows Tauri debug using the rebuilt frontend.

Real-run plan: Use background-silent component execution for click and region
contracts, then a bounded hidden run of the exact executable with startup logs.
Do not infer native click ergonomics or perceived visual quality from logs.

Startup sync plan: Sync the verified debug executable to repository-root Startup
and compare SHA-256; leave any already running user process alone.

Rollback/follow-up risks: Narrow windows may not fit a full-width reader beside
an enlarged character; use available space and a compact scrollable reader.
Preserve unrelated dirty changes and only commit the focused repair.

### Shared interaction entry follow-up (2026-09-26)

The user identified the architectural cause: rendering a component must not
require a separate, easily forgotten native-region registration. Introduce a
shared InteractiveSurface that owns its DOM node and native registry lifecycle.
Migrate the journey notification, window controls and the stage's draggable
interaction wrapper to it. Keep the registry's low-level provider API for
non-DOM/specialized sources. Existing explicit active states and child-region
queries remain supported; do not capture the transparent viewport. Update the
window-shell gate to enforce this entry and exercise the shared surface through
the journey UI/protocol harness. Repeat the frontend/native builds after this
change. The native artifact smoke can use the existing isolated reliability
fixture instead of starting another live companion against user LifeState.

### Repair results (2026-09-26)

Changed:
- Removed automatic startup expansion. The reminder opens a bounded reader only
  after a user click, retains its selected scene across collapse/reopen, and
  stays outside the character rectangle where a suitable free area exists.
  The stage supplies current character position/scale and viewport dimensions;
  camera-only/suppressed capture also suppresses the reminder.
- Added InteractiveSurface as the shared DOM/native interaction entry and
  migrated journey surfaces, window controls and draggable stage wrappers.
  It registers live bounds, excludes hidden/offscreen areas, supports active
  states and selected child surfaces, and unregisters on unmount. Documented
  this entry in the renderer README and updated the window-shell gate.
- Scoped arrow/Escape handling to the reader, preserved keyboard focus, and
  handled busy/failed questions without an unhandled promise rejection.

Verified:
- Windows Node 24 frontend `npm run build` passed all existing gates and Vite.
- `node --experimental-strip-types scripts/check-offline-journey.mjs` passed.
- `node scripts/check-offline-journey-ui.mjs` with bundled Playwright supplied
  through NODE_PATH passed in headless Chromium: initially collapsed, explicit
  open, previous/next boundaries, scene tabs, close/reopen, selected-scene
  question success/busy/failure, scoped keys/focus, registry cleanup, shared
  surface active/hidden/unmount lifecycle, and non-overlap at four layouts
  (1280x900, 960x680, 850x650, 720x900). Before clicks the harness asserts that
  the actual command bus emitted an interactive rectangle covering the target.
  Only the Tauri IPC receiver is mocked. A headless fixture screenshot was
  inspected; it uses a placeholder character rectangle, not the live costume.
- Windows `cargo build -p elaina-tauri --offline` passed with rebuilt Web assets.

Real-run result:
- Hidden exact-debug-executable `--reliability-smoke` passed with its isolated
  configuration/database fixture and deterministic loopback provider. Its
  successful report confirmed eight embedded assets, current JS/CSS references,
  and the governed settings command. This is artifact/core evidence, not an
  assertion of physical native pointer delivery or live foreground ergonomics.
- The first artifact smoke lacked ELAINA_DATABASE_URL. The final command loaded
  only the configured connection into the diagnostic child without logging it;
  production LifeState and the running user process were left alone.

Startup sync result: Replaced repository-root Startup/elaina-tauri-debug.exe
with the verified debug executable; SHA-256 matches
`b150aef947d01125ca079485b1e05649e7ef6af735c0ede07b2a916c7360db7f`.

Problems encountered: WSL-to-Windows executable arguments and NODE_PATH needed
Windows path/environment forwarding. The initial test attempted to advance
past the final scene; the corrected scenario resets to the first scene before
checking each new viewport.

Remaining risks/follow-up: No foreground native click/visual acceptance was
performed. A viewport almost entirely occupied by an enlarged character has
no non-overlapping reading area; the current fallback clamps the small reader
to the viewport. Specialized non-DOM sources still use the low-level registry;
new companion DOM surfaces must use InteractiveSurface.

Commit: `fix(ui): unify interactive surfaces and collapse journey reminders`.
