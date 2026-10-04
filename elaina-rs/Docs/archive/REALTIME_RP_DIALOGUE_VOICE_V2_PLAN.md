# Real-Time RP Dialogue And Voice V2 Plan

Status: complete.

Date: 2026-08-08.

## Scope

Replace the main companion's monolithic bilingual response completion path with
a validated, sentence-first role-play beat stream. Add a governed RP context
composer, typed scene/director state, bounded world-book and style-example
selection, Character Card V2 safe import, response alternatives and branches,
and immediate incremental speech handoff. Remove the duplicate frontend-owned
free-chat prompt construction after the Rust product path reaches parity.

This update is debug-only. It must not build, replace, or verify a release
artifact.

## Affected Surfaces

- `crates/core/src/service/dialogue/`: beat protocol, streaming parser,
  conversation director, context assembly, reply lifecycle, and tests.
- `crates/core/src/engine/dialogue_engine.rs`: bounded work and priority
  cancellation semantics.
- `crates/core/src/engine/multimodal_engine.rs` and
  `crates/core/src/service/speech/`: incremental speech submission, reusable
  provider state, warm-up, and cancellation/backpressure.
- `crates/core/src/domain/` and `crates/core/src/interface/`: typed RP session,
  scene state, input mode, branch, alternative, beat, and event contracts.
- `crates/core/src/runtime/` and persistence adapters: RP settings and durable
  session/branch state without crossing into real-person memory.
- `crates/core/src/infra/database/sqlite_dialogue.rs`: bounded recent TF-IDF
  candidates while preserving exact FTS/LIKE matches outside the window.
- `Web/src/Service/` and `Web/src/UI/`: beat rendering, immediate voice state,
  IC/OOC/director input, alternatives/branches, prompt trace, and settings.
- `Web/src/dialogues/` and `Web/src/components/WorldBookSummonModal.tsx`:
  retire duplicate frontend prompt construction and constrain generated game
  cards to a non-executable schema.
- `Config/setting.yaml`, the embedded default setting template, and frontend
  settings types/defaults.

## Product Decisions

- The stable output unit is a versioned `beat` containing bounded Chinese
  narration/dialogue, configured-language speech, emotion, a validated motion
  hint, and pause metadata.
- A complete valid beat is displayed and enqueued for TTS immediately; the
  system does not wait for the complete assistant response.
- Narration is visible but not spoken by default. Only the character's spoken
  field reaches TTS.
- Companion and RP modes share one backend stream. RP state is explicitly
  namespaced and cannot become real-user memory without a separate explicit
  promotion operation.
- Imported character-card prompt overrides, post-history instructions,
  extensions, scripts, and regex content are quarantined and never execute as
  trusted instructions.
- The platform/output/security contract remains pinned and is not reorderable
  through settings or imported content.
- No permanent legacy dialogue protocol or duplicate frontend free-chat prompt
  engine remains after acceptance. Structured TRPG/狼人游戏 keep their separate
  game rules, but their card/state data is normalized into an untrusted JSON
  reference block before the fixed game contract.

## Path And OS Compatibility Check

- All RP packages, cards, examples, and scene data resolve from the configured
  project/runtime root or app-data paths; no drive letters or user paths are
  added to production code.
- Character-card import accepts only an in-memory, size-bounded JSON payload
  selected by the user. This version deliberately rejects legacy/unversioned
  cards and does not resolve or read card-referenced external assets.
- Core dialogue and RP behavior is platform-neutral. Speech provider warm-up
  reports supported/degraded/unsupported explicitly and has a no-op fallback.
- The final Windows artifact is a debug build synchronized only to the
  repository-root `Startup` directory.

## Implementation Steps

1. Introduce versioned RP settings, typed input/scene/director/branch contracts,
   the streaming beat decoder, validation, and deterministic trace metrics.
2. Replace the complete-response bilingual handoff with beat-by-beat display
   and TTS submission while preserving governed tool-call disposition.
3. Add a bounded dialogue work queue, priority cancellation control path,
   per-turn cancellation identity, and exactly one terminal outcome.
4. Add the deterministic conversation director, repetition ledger, adaptive
   response length/initiative policy, prompt budget, and stable-prefix context
   composer.
5. Add scoped World Book activation, reviewed style-example selection, scene
   delta validation, IC/OOC/director classification, and strict separation
   between RP continuity and real-user memory.
6. Add safe Character Card V2 import mapping and quarantine all executable or
   instruction-override fields.
7. Add alternatives, branch/checkpoint operations, prompt assembly trace, and
   Web controls. Only the selected alternative becomes canonical history.
8. Connect the Web renderer and audio queue to real-time beats, then remove the
   duplicate frontend free-chat prompt builder and obsolete six-section
   dialogue contract.
9. Update runtime setting defaults and the active `Config/setting.yaml` for
   natural RP, immediate beat display, Japanese spoken dialogue, bounded
   speech lookahead, and explicit semantic retrieval policy.
10. After all implementation edits are complete, run the unified debug-only
    verification and background functional acceptance once.

## Verification

No compilation is performed until all implementation and configuration edits
are complete, per the user-approved execution constraint. The final gate is:

```text
cargo fmt --all
cargo fmt --all -- --check
cargo test -p elaina-core realtime_rp -- --test-threads=1
cargo test -p elaina-core dialogue -- --test-threads=1
npm --prefix Web run build
cargo check -p elaina-tauri
cargo build -p elaina-tauri
git diff --check
node scripts/check-planning-record.mjs
```

Acceptance must prove:

- content-only turns use one foreground LLM stream;
- the first valid beat is delivered before the complete response;
- warm speech starts from the first beat without waiting for final output;
- narration never reaches TTS unless explicitly configured;
- interrupt acknowledgement and output cancellation bypass queued work;
- malformed/cross-language beats fail closed without contaminating history;
- RP state, card content, lore, and examples cannot become real-user memory;
- branch selection is deterministic and unselected alternatives stay outside
  canonical history;
- prompt traces identify every RP source, trust class, token estimate,
  activation reason, and inclusion decision without persisting raw prompts;
- missing or unsupported TTS warm-up degrades without blocking dialogue.

## Real-Run Plan

- Launch the exact final debug executable in a hidden/background process from
  the documented project root.
- Exercise one companion turn, one RP turn with two beats, one interrupt, one
  OOC director update, one branch selection, and one quarantined-card import
  through an app-native protocol/smoke harness.
- Capture structured timing events for first provider byte, first valid beat,
  first visible text, first TTS enqueue, first audio readiness, and terminal
  outcome.
- Verify no release executable is created or replaced.
- Audible naturalness and foreground visual quality remain a user acceptance
  pass; automated evidence proves ordering, state, and lifecycle only.

## Startup Sync Plan

- After the final debug build and background acceptance pass, synchronize
  `target/debug/elaina-tauri.exe` to
  `../Startup/elaina-tauri-debug.exe` through a resolved repository path.
- Verify source/destination SHA-256 equality.
- Do not touch `Startup/elaina-tauri.exe` or any release artifact.

## Rollback And Follow-Up Risks

- Streaming structured output depends on provider compliance. Malformed frames
  are isolated and the turn fails explicitly; the retired six-section protocol
  is not a silent fallback.
- Once speech playback begins, provider fallback cannot replay or replace the
  spoken content. A later stream failure terminates as a partial failed turn.
- Side-effecting tool calls cannot be rolled back by dialogue cancellation;
  their actual result is recorded and no later model/output step is started.
- Imported cards may lose unsupported executable behavior by design. The
  import report must enumerate every quarantined or rejected field.
- Full multi-character group scheduling and network multiplayer are outside
  this update; the contracts must not preclude them.
- The final debug build recreates `target/`; cleanup occurs only after evidence
  and Startup synchronization are recorded.

## Results

Changed:

- Replaced the main LLM response format with strict
  `elaina.rp-beat.v1` NDJSON. Complete objects publish immediately at their
  closing brace, before newline or stream completion; malformed, ambiguous,
  cross-language, over-budget, unsafe-motion, and invalid scene-delta frames
  fail closed.
- Added typed companion/RP input modes, director settings, scene ledger,
  repetition history, alternatives, active branches, prompt trace metadata,
  and a rollback-on-error JSON session store. Unknown cards, branches,
  alternatives, and non-current branch forks no longer report false success.
- Added bounded canonical selected-branch dialogue to RP context. Candidate
  generation rewinds to the target turn's pre-turn scene and excludes the
  superseded answer and later branch; switching a candidate also clears stale
  selected flags outside the active branch.
- Added Character Card V2 (`spec_version=2.0`) import with a 1 MiB limit,
  explicit review, bounded World Book/style-example extraction, and quarantine
  of system prompts, post-history instructions, extensions, scripts, and
  creator notes. Imported material is active only in continuous RP mode.
- Split trusted fixed contracts from memory/card/game references. Companion
  memory remains canonical untrusted JSON; continuous RP performs no real-user
  memory query or consolidation and uses only its scene ledger plus reviewed
  card/World Book data. Frontend TRPG/狼人 card and state interpolation is also
  wrapped as untrusted JSON before its fixed game contract.
- Added bounded dialogue work admission and a priority interrupt control plane;
  audio recognition/reply is cancellable, queue saturation is retryable, and
  custom game agents run in two isolated slots instead of blocking the main
  dialogue actor.
- Added first-beat TTS streaming with bounded synthesis lookahead, ordered Web
  playback, pause metadata, completion/cancellation convergence, reusable
  Style-Bert HTTP/style state, and background provider/model warm-up.
- Retired frontend-owned free-chat response generation. The RP theatre now
  sends tracked authoritative dialogue commands, consumes correlated beat and
  terminal events without polling, uses the configured companion session, and
  exposes candidate selection/branching.
- Removed the 673-line legacy six-section Rust bilingual parser and renamed the
  production reply entry points around validated beats. Only a small script
  language guard remains for prompt-history and Chinese-display validation.
- Replaced the World Book summon prompt with a strict output schema, exact
  runtime field validation, bounded untrusted JSON input, and no generated
  `systemPrompt`, `firstMessage`, or free-chat instruction fields.
- Bounded SQLite dialogue ranking to a recent TF-IDF candidate window while
  preserving exact FTS/LIKE matches outside that window.
- Updated the embedded defaults, Web fallbacks, settings UI, prompt catalog,
  and active ignored `Config/setting.yaml` for instant Chinese display,
  Japanese speech, natural director behavior, lookahead 2, queue capacity 4,
  TTS warm-up, and explicit Character Card V2 admission.

Verified:

- `cargo fmt --all -- --check` and `git diff --check` passed after the final
  source edits.
- `cargo test -p elaina-core realtime_rp -- --test-threads=1` passed 21/21.
- `cargo test -p elaina-core dialogue -- --test-threads=1` passed 124 tests;
  the pre-existing opt-in soak test remained ignored.
- `cargo test -p elaina-core multimodal_engine::tests -- --test-threads=1`
  passed 8/8, including scoped incremental speech identity and one-terminal
  cancellation behavior.
- `npm --prefix Web run build` passed TypeScript, protocol, window-shell,
  render-sync, speech-lifecycle, mouth-signal, release-gate, Linux-compatibility,
  architecture-boundary, and Vite production-build checks. The boundary gate
  reported only its 28 exact known-debt occurrences and no new violation.
- `cargo check -p elaina-tauri` and `cargo build -p elaina-tauri` passed in the
  Debug profile. No release or native-renderer build was run.
- The active ignored `Config/setting.yaml` was selectively verified without
  exposing provider credentials: Chinese instant display, Japanese speech,
  disabled reasoning on the active DeepSeek routes, streaming tools, explicit
  keyword-only memory retrieval, natural RP director, lookahead 2, warm-up,
  queue capacity 4, and Character Card V2 import are active.
- Both configured memory databases remain reset: dialogue, fact, lore,
  embedding, and milestone tables are empty; only the two intentional default
  character-state rows remain. No RP session store existed before this run.

Real-run result:

- `start_elaina.bat --check` passed against the final Debug executable and the
  configured project root.
- A live provider-backed RP exchange was not started automatically. It would
  consume the user's configured external model/TTS services and visual/audible
  quality still requires foreground user acceptance. Automated tests cover
  beat ordering, prompt trust, language validation, speech queue convergence,
  cancellation, alternatives, branches, and persistence boundaries.

Startup sync result:

- Synchronized `target/debug/elaina-tauri.exe` to
  `../Startup/elaina-tauri-debug.exe`.
- Source and destination are 43,730,944 bytes with matching SHA-256
  `28F708A86EAE5D5DB4C0A25EC2EB27AAA5310A1BBE1DB164BA0757B0732FB9D0`.
- `Startup/elaina-tauri.exe` and all release artifacts were left untouched.

Problems encountered:

- The first focused Rust compile exposed two stale `MemoryContext` paths and a
  non-exhaustive speech-completion match; both were corrected before tests.
- Prompt-order tests still asserted retired wording and a fixed two-beat
  heuristic. They were updated to validate the invariant rather than obsolete
  presentation text.
- The Web build found ES2021-only `replaceAll` use under the ES2020 target and
  an unsafely broad `GameMode`; both were narrowed without raising the runtime
  target.
- The architecture gate caught a new interface-to-domain event dependency and
  service-to-engine speech dependency. These were removed with an interface
  event DTO and `SpeechStreamSink` port instead of adding debt exemptions.
- The first Tauri check reached the 60-second command timeout while rebuilding
  an empty Debug cache. The same Debug check completed successfully on the
  continuation run; no compiler error caused the timeout.

Remaining risks/follow-up:

- The RP JSON store rolls in-memory mutations back on flush failure, but its
  direct file replacement is not yet crash-atomic. A temporary-file, fsync,
  rename implementation is the next durability improvement.
- The multimodal actor's internal command channel is still unbounded. RP beat
  count, speech lookahead, and dialogue admission are bounded, but the actor
  itself should move to bounded admission in a later isolated change.
- Custom-agent jobs execute in two isolated slots after admission, but their
  command still enters through the main actor queue before spawning.
- Style-Bert capability caching is keyed for the process lifetime and does not
  invalidate when a provider changes behavior without changing identity.
- The Web bundle remains a single roughly 818 kB minified chunk; lazy settings
  and game surfaces remain a separate structural optimization.
- The strict beat protocol deliberately has no legacy output fallback. A
  persistently non-compliant provider now fails visibly instead of silently
  contaminating language fields or memory.
- Existing activity/god warning debt and the 28 exact architecture-baseline
  occurrences remain outside this change; no new boundary violation was added.
- Foreground visual and audible naturalness, provider-specific first-beat
  latency, and interruption feel require the user's next live acceptance run.

Commit: `feat(dialogue): add real-time RP and speech streaming`.
