# Companion Memory And Persona Coherence Plan

## 2026-09-24 Follow-up: Natural Daily Talk

Scope: Remove the per-turn semantic category and numeric Chinese-character/beat
targets that make ordinary companion replies formulaic. Respect an explicit
request for brevity or detail while leaving answer length and conversational
shape to the model. This follow-up does not change roleplay or Stardust world
books.

Affected surfaces: `service/dialogue/companion.rs`, the companion branch of
`service/dialogue/prompt_contract.rs`, companion diagnostics in
`service/dialogue/service.rs`, and focused prompt/parser tests.

Path/OS compatibility check: No paths, persisted schemas, platform APIs, or
frontend protocol fields change. The existing NDJSON speech and display fields,
sequence, final-beat, and tool-truthfulness boundaries remain authoritative.

Implementation steps: Replace keyword-based intent/length quotas with optional
brevity/detail guidance; use a generous safety cap for ordinary spoken beats
and a smaller cap only for explicit brevity. Keep continuation handling in the
existing recent-dialogue context. Update diagnostics and focused tests.

Verification: Run focused Rust dialogue tests, `cargo check --workspace`, and
build the debug Tauri executable. Exercise the compiled prompt/beat path with
an executable test covering a short comfort utterance, a continuation, and an
explicitly concise request. Verify the built executable through a bounded,
background-silent startup lifecycle smoke.

Real-run plan: Launch only the newly built debug artifact hidden from the
repository root, collect process/lifecycle evidence, and stop that process.
Provider-dependent conversational quality remains subject to later live
acceptance.

Startup sync plan: After the Windows debug Tauri build and executable checks,
sync that exact artifact to repository-root `Startup/elaina-tauri-debug.exe`.

Rollback/follow-up risks: More flexible length can lead to overly terse or
long answers with some providers; retain parser bounds and inspect real
dialogue traces before tuning any softer style guidance. Existing unrelated
uncommitted PSD/UI work must remain untouched.

Result (2026-09-24):

- Changed: Removed keyword-derived reply categories, target character ranges,
  and target beat counts from daily Companion prompts. The existing user
  brevity/detail cues and durable expansion preference now supply only soft
  pacing guidance. Ordinary replies may finish after one beat; the six-beat
  parser safety cap, NDJSON shape, speech fields, and tool authority remain.
- Verified: Four focused pacing tests, seven prompt-contract tests, and all
  128 dialogue-module tests passed. `cargo check --workspace`,
  `cargo build -p elaina-tauri`, focused `rustfmt --check`, and scoped
  `git diff --check` passed on Windows. A repository-wide format check found
  pre-existing differences outside the changed files, so only the touched
  Rust files were formatted.
- Real-run result: The exact debug executable was launched hidden from the
  repository root for 12 seconds. It remained running and logged PostgreSQL
  authority ready, canonical World Book synchronization, DialogueEngine actor
  started, and Bootstrap complete. The verification process was then stopped.
- Startup sync result: The verified debug executable was copied to
  `Startup/elaina-tauri-debug.exe`; source and target SHA-256 hashes matched.
- Problems encountered: No failure in the scoped build or runtime smoke.
- Remaining risks/follow-up: Live provider prose quality and audible pacing
  were not assessed by the background-silent checks. Existing unrelated UI
  and PSD changes remain outside this update.
- Commit: `fix(dialogue): let daily Talk answer naturally`.

## Status

Completed — 2026-08-15.

## Objective

- Make raw companion dialogue durable before a reply path completes, while
  keeping provider-backed fact and mood extraction asynchronous.
- Retrieve complete historical exchanges instead of detached individual
  utterances and select durable facts for the current topic.
- Remove every user-facing and backend-supported direct intimacy setter.
  Relationship values may change only through governed interaction rules.
- Keep Elaina's canonical personality stable across outfits and relationship
  phases; presentation assets may modulate surface tone but may not replace the
  character with a genre stereotype.
- Make the repository launcher default to the verified Debug artifact. Release
  build or deployment remains out of scope unless separately authorized.

## Scope

- Companion memory recording, consolidation, retrieval, scheduling, and prompt
  assembly.
- Companion-visible relationship state commands and settings UI.
- Life OS relationship event rules only where they define the governed,
  non-user-editable mutation boundary.
- Canonical dialogue relationship prompts and outfit persona extensions.
- Repository-root Rust launcher selection.

## Affected Surfaces

- `crates/core/src/service/memory/`
- `crates/core/src/infra/database/postgres_memory/`
- `crates/core/src/domain/memory/`
- `crates/core/src/runtime/settings/`
- `crates/core/src/service/dialogue/`
- `Web/src/UI/StatusTab.tsx` and its settings bindings
- `Web/src/Service/commandBus.ts`
- `Config/prompts/dialogue.yaml`
- `Characters/Elaina/Clothing/*/skin_lore.yaml`
- `Startup/启动Rust版本.bat`

## Authority Decisions

1. The user cannot submit an arbitrary intimacy value or choose a relationship
   tier. UI removal is backed by a backend rejection; this is not a cosmetic
   restriction.
2. Governed interaction events may evolve relationship state through code-owned
   rules. The dialogue model may classify bounded evidence, but untrusted model
   output never supplies an absolute relationship value.
3. Raw dialogue persistence is independent from consolidation-provider health.
   A provider failure may delay derived facts or mood, but cannot erase the
   exchange itself.
4. Historical recall returns coherent exchanges in chronological order.
5. Outfit data describes visible presentation and bounded delivery tone. Base
   values, judgment, relational boundaries, and decision patterns remain owned
   by the canonical persona.

## Path And OS Compatibility Check

- No new absolute production paths or platform-specific separators.
- PostgreSQL access remains behind `MemoryRepo`.
- The launcher change is intentionally Windows-only and stays in the existing
  repository-root Windows batch entry point.
- Startup synchronization targets only the repository `Startup` directory.

## Implementation Steps

1. Delete the manual intimacy controls and remove intimacy from the public
   `force_state` payload. Reject legacy direct intimacy writes in the backend;
   retain mood forcing only if still used by the settings surface.
2. Record the user/assistant exchange synchronously before spawning derived
   consolidation. Log derived consolidation failures with bounded metadata.
3. Make historical search return adjacent user/assistant exchange context,
   deduplicate it against recent history, and rank facts against the current
   query before scheduling.
4. Add regression tests for immediate durability, failed-provider durability,
   exchange-pair recall, fact relevance, and direct-intimacy rejection.
5. Rewrite relationship prompt tiers around familiarity, boundaries, and
   disclosure rather than fixed archetypes. Add a stable-persona authority
   wrapper for outfit extensions and remove stereotype directives from tracked
   outfit sidecars.
6. Change the launcher default to Debug without building or replacing Release.

## Verification

- `cargo test -p elaina-core service::memory -- --test-threads=4`
- `cargo test -p elaina-core infra::database::postgres_memory -- --test-threads=4`
- focused runtime settings and dialogue prompt tests
- `cargo check --workspace`
- `npm --prefix Web run build`
- `cargo build -p elaina-tauri` (Debug only)
- background-silent Debug bootstrap and bounded lifecycle smoke
- PostgreSQL before/after assertions using an isolated test schema; production
  personal-memory rows are not fabricated for verification
- `git diff --check`

## Real-Run Plan

- Launch the freshly built Debug executable hidden from the repository root.
- Confirm PostgreSQL bootstrap, canonical persona loading, and a bounded healthy
  process lifecycle through structured output or process status.
- Do not send a live provider-backed personal conversation automatically; that
  would create user-visible dialogue and durable personal state without a user
  request.

## Startup Sync Plan

- After the Debug build and focused gates pass, copy
  `target/debug/elaina-tauri.exe` to
  `Startup/elaina-tauri-debug.exe` and verify SHA-256 equality.
- Do not build or replace `Startup/elaina-tauri.exe`.

## Rollback And Follow-up Risks

- Removing direct intimacy setters can break stale clients; the backend should
  return a clear unsupported/permission error rather than silently ignoring the
  value.
- Exchange-level recall may consume more prompt budget; selection must remain
  bounded and deterministic.
- Existing relationship state has two persisted projections (companion memory
  state and Life OS state). This update closes user mutation but does not silently
  rewrite historical values.
- The worktree already contains user-owned uncommitted PostgreSQL and character
  layout work. This update will not stage, commit, discard, or rewrite unrelated
  changes without explicit authorization.

## Results

### Changed

- Removed relationship-tier buttons and all public arbitrary-intimacy payloads.
  The UI now presents intimacy as read-only, `force_state` accepts mood only,
  and the backend rejects both a non-null intimacy value and the legacy
  `update_intimacy` action. Mascot clicks report typed `head` or `body` events;
  their deltas are owned by backend code.
- Split raw exchange recording from derived consolidation. The user and Elaina
  turns are now committed before the reply path returns, while provider-backed
  fact, mood, milestone, and bounded relationship extraction remains an
  observable background task.
- Changed PostgreSQL recall to rank matching turn IDs and then return the
  adjacent turn from the same session, preserving a complete chronological
  exchange. Recent-history deduplication now uses full turn identity, and
  durable facts are ranked against the current query with a small confidence
  fallback.
- Rewrote relationship phases around familiarity, evidence, disclosure, and
  boundaries rather than cold/tsundere/sweet archetypes. Static mascot lines,
  camera instructions, and diary instructions follow the same rule.
- Added an explicit outfit-presentation authority wrapper. Tracked outfit
  sidecars and wardrobe fallbacks now describe visible presentation without
  changing stable personality, relationship, consent, occupation, or location.
  Outfit voice tuning no longer overrides an explicit turn mood.
- Changed `Startup/启动Rust版本.bat` to default to the verified Debug artifact.
  Release remained untouched.

### Verified

- `npm run build` in `Web`: passed TypeScript, protocol, shell, render, speech,
  routing, boundary, and Vite production-build gates. Vite retained its existing
  large-chunk and mixed dynamic/static import warnings.
- `cargo fmt --all -- --check`: passed.
- `cargo test -p elaina-core -- --test-threads=4`: 960 passed, 0 failed, 8
  ignored; the ignored tests require explicit soak or live-provider conditions.
- Focused loader and prompt reruns after fixture corrections: 64/64 and 16/16
  passed respectively.
- `cargo check --workspace`: passed.
- `cargo build -p elaina-tauri`: passed in the Debug profile.
- `git diff --check`: no whitespace errors; Git reported only repository line
  ending conversion warnings.
- PostgreSQL memory tests used isolated schemas. No live personal dialogue or
  production personal-memory rows were fabricated for verification.

### Real-run Result

- Launched `Startup/elaina-tauri-debug.exe --dev-mode` hidden from the
  repository root. The process remained healthy for the bounded 12-second
  window and was then stopped by its captured PID. No Elaina process remained.
- No live provider-backed conversation was sent, so the smoke test did not
  invent a personal exchange or relationship event. No application log file
  was emitted in the checked repository log locations during this short run;
  process lifecycle was the bounded health signal.

### Startup Sync Result

- Copied `elaina-rs/target/debug/elaina-tauri.exe` to
  `Startup/elaina-tauri-debug.exe`.
- Source and destination SHA-256:
  `706D9765838F96444E7FF6B60E21196AF26954A6512373F1A31E2B6A562A1F2B`.
- Destination size: 43,020,800 bytes. `Startup/elaina-tauri.exe` was neither
  built nor replaced.

### Problems Encountered

- The first full core run exposed a required `traveler_name` placeholder in the
  acquaintance relationship label and stereotype-absence tests that correctly
  rejected a prohibited word even inside a negated instruction. The template
  retained the required placeholder, the sidecar removed the word entirely,
  and all failed groups plus the full suite passed on rerun.
- The local `psql` CLI is not installed, so no redundant command-line query was
  added after the isolated repository tests. Existing production personal data
  was left untouched.

### Remaining Risks / Follow-up

- Companion memory state and Life OS relationship state remain separate
  persisted projections. This change closes direct user mutation and aligns
  presentation semantics, but does not migrate or merge historical values.
- Natural dialogue classification and typed companion interactions still
  influence the relationship by design. They are bounded, evidence/event based,
  and cannot submit an absolute tier or arbitrary delta.
- A real provider conversation was intentionally not automated because it
  would create durable personal state. Human conversational acceptance should
  evaluate continuity and character nuance with an actual user-authored turn.

### Commit

Not created. Existing user-owned PostgreSQL migration and character-layout
changes overlap the verified files, so staging or committing them without the
owner's explicit selection would not be isolated or safe.
