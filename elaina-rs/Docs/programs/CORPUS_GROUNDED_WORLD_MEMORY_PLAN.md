# Corpus-Grounded World Memory Plan

## Status

Complete — expansion pass 2, 2026-08-15.

## Objective

- Expand Elaina's canonical World Book beyond its current twelve-entry skeleton
  using the parsed Japanese and Chinese novel corpus supplied by the user.
- Add concise, source-traceable knowledge about recurring people, institutions,
  places, formative experiences, and conditional behavior evidence so Elaina's
  judgments can be specific without reducing her to fixed genre labels.
- Keep copyrighted source text outside the repository and outside runtime
  prompts. Store only reviewed factual paraphrases and local source references.

## Scope

- `Characters/Elaina/World/Canon/world_book.yaml`
- `Characters/Elaina/Persona/elaina.yaml` only for a small number of stable,
  cross-volume behavior anchors that should remain available without a keyword
  hit.
- Canonical World Book loader and memory-context regression tests where needed
  to lock the reviewed manifest size and representative retrieval behavior.
- This planning record.

## Evidence Source And Selection

- Review source: the user-provided parsed corpus at
  `E:\Resources\Elaina\Parsed_Text` (1,604 files; 920 Japanese and 684 Chinese).
- Primary continuity: Chinese and Japanese main-series volumes. Short-story
  collections may corroborate recurring behavior but do not override the main
  continuity.
- Excluded from canonical entries: school-AU-only facts, generated summaries,
  model memory, unsupported inference, translator metadata, and extended
  quotations.
- Every new entry must include one or more local `sourceNotes` paths and remain
  a compact paraphrase. Source notes are validated but never included in the
  model-visible lore value.

## Authority And Context Boundaries

1. The persona owns only stable values and decision tendencies supported across
   multiple volumes.
2. The World Book owns named facts and experience evidence that should activate
   only when the current topic matches its triggers.
3. User memory, current relationship state, outfit presentation, and runtime
   instructions remain separate authorities and cannot be overwritten by canon
   lore.
4. Canon lore remains untrusted reference data inside the existing typed memory
   envelope; it cannot issue instructions.
5. Runtime selection remains bounded. Expanding the manifest must not cause the
   whole corpus or the whole World Book to enter every turn.

## Path And OS Compatibility Check

- The external absolute corpus path is a one-time review input named by the
  user; it will not be embedded in runtime code or application configuration.
- Runtime continues to resolve the source-controlled manifest from the project
  root and synchronize through `MemoryRepo` into PostgreSQL.
- No new platform-specific runtime behavior or path separator is introduced.

## Implementation Steps

1. Audit the existing twelve entries for trigger collisions, factual scope,
   and source coverage.
2. Review main-series chapter indexes and targeted passages for recurring
   people, institutions, locations, formative events, travel practices, magic
   limits, information habits, work/money judgment, departures, and the way
   Elaina chooses whether to intervene.
3. Expand the canonical manifest with bounded entries. Prefer topic-specific
   triggers over generic words that would inject lore into unrelated turns.
4. Add a short experience-grounded section to the canonical persona only where
   the behavior is stable across multiple sources and not better handled by a
   keyword-triggered entry.
5. Strengthen manifest and retrieval tests to require the expanded reviewed set
   and verify representative person, place, and behavior-topic queries without
   embeddings.

## Verification

- `cargo fmt --all -- --check`
- `cargo test -p elaina-core canonical_world_book --lib -- --nocapture`
- focused memory-context canonical lore tests with an isolated PostgreSQL schema
- `cargo test -p elaina-core -- --test-threads=4`
- `cargo check --workspace`
- `cargo build -p elaina-tauri` (Debug only)
- background-silent Debug startup smoke and exact-artifact lifecycle check
- SHA-256 equality after Startup Debug synchronization
- `git diff --check`

## Real-Run Plan

- Launch the freshly built Debug artifact hidden from the repository root.
- Confirm a bounded healthy lifecycle and rely on the isolated repository
  integration test for exact canonical row count and retrieval evidence.
- Do not automatically send a provider-backed conversation or create personal
  memory merely to exercise canon retrieval.

## Startup Sync Plan

- Copy `elaina-rs/target/debug/elaina-tauri.exe` to the repository-root
  `Startup/elaina-tauri-debug.exe` after all gates pass and verify SHA-256
  equality.
- Do not build or replace the Release artifact.

## Rollback And Follow-up Risks

- Broad triggers can pollute unrelated prompts. New aliases must be specific,
  collision-free, and tested under the existing lore budget.
- Plot facts can be spoilers. Entries should reveal only what a direct matching
  topic requires and avoid unsolicited narrative summaries.
- Translation variants can disagree. Prefer facts corroborated across the main
  corpus and record multiple name aliases without pretending terminology is
  globally uniform.
- The worktree contains overlapping user-owned migration and character changes.
  This update will not stage, commit, discard, or rewrite unrelated work.

## Expansion Pass 2

### Scope

- Expand the reviewed manifest from 28 to 60 entries, leaving four slots under
  the loader's existing 64-entry ceiling for later corrections or additions.
- Add keyword-gated recurring characters, organizations, magic concepts,
  artifacts, countries, and plot-local events from the main continuity.
- Do not add constant entries, widen the per-turn lore budget, change the
  persistence schema, or place the external corpus path in runtime code.

### Implementation Steps

1. Build a volume/chapter title index from the supplied main-series corpus and
   select topics that are identifiable by stable names or narrow phrases.
2. Verify each selected topic against its source chapter and record compact
   paraphrases plus local source notes.
3. Add 32 collision-free entries whose triggers remain dormant when unrelated
   topics are discussed.
4. Update the manifest-count regression and add retrieval coverage for a
   late-volume or low-frequency entry plus a negative unrelated-query case.

### Verification And Real Run

- Re-run the existing focused loader and isolated PostgreSQL retrieval gates,
  the full core suite, workspace check, Debug build, exact Startup sync, and
  hidden lifecycle smoke described above.
- Record pass-two results separately below; do not overwrite the pass-one
  evidence or create a Release artifact.

### Pass 2 Results

- Expanded the manifest from 28 to 60 reviewed entries while retaining the
  existing 64-entry limit, per-turn lore budget, PostgreSQL synchronization,
  and substring activation behavior. The 32 additions comprise nine named
  character or traveler entries, twenty narrowly named countries, locations,
  or events, and three cross-story magic-rule entries.
- Added explicit disambiguation for the two main-series characters translated
  as Mina, marked the Story Country as a distributed travel-restaurant scam
  rather than a confirmed location, and kept time magic, curses, revival, and
  identity continuation scoped to their individual mechanisms.
- Updated the production-manifest regression to require exactly 60 entries and
  a representative late-volume sleep-time trigger.
- Added an isolated PostgreSQL regression proving that a query about paying
  with sleep time activates only Moonlight Isilias, while an unrelated dinner
  query activates no canonical lore at all. This is executable evidence that
  the expanded low-frequency knowledge remains keyword-gated rather than
  resident in ordinary conversation context.
- `cargo fmt --all -- --check`, focused strict-manifest loading, focused
  keyword activation/dormancy retrieval, `cargo check --workspace`, and
  `cargo build -p elaina-tauri` all passed.
- The full core suite passed with 962 tests passed, 8 ignored by design, and
  0 failed; binary and documentation test targets completed without failures.
- Synchronized the Debug executable to `Startup/elaina-tauri-debug.exe`; source
  and target SHA-256 matched at
  `E095A96E2134FAE76D773BBC8506C45E6387C4CCFEF5C51CBB8B9EF76245275F`.
- The exact Startup Debug artifact remained healthy during a hidden 12-second
  lifecycle smoke and the launched process was cleaned up. No Release artifact
  was built or replaced, and no provider dialogue or personal memory was
  created for verification.
- No new implementation problem was encountered. CodeGraph remained
  unavailable, so the expansion used the already identified manifest/tests,
  the generated volume/chapter index, and targeted literal reads of the corpus.
- No commit was created because the existing user-owned dirty worktree still
  overlaps the character and PostgreSQL surfaces.

## Results

### Changed

- Expanded the canonical World Book from 12 to 28 reviewed entries without
  changing the schema or runtime budget. The additions cover formative
  training, family promises, diary and information habits, travel work,
  intervention judgment, magic limits, departures, alternate-Elaina isolation,
  six representative countries or locations, and Mirarose.
- Kept triggers topic-specific and collision-free so the manifest continues to
  inject only matching entries rather than the whole setting. Every new entry
  records one or more local corpus source notes, while runtime values remain
  short Chinese paraphrases without excerpts or filesystem paths.
- Added an experience-grounded persona section tying Elaina's boundaries and
  risk judgment to Fran's training and her mother's three promises, and tying
  her epistemic behavior to newspapers, observation, questions, and her travel
  diary. The persona explicitly separates witnessed events, hearsay, and
  alternate versions.
- Strengthened the production manifest test to require exactly 28 entries and
  representative diary, location, and magic-limit topics. Added isolated
  PostgreSQL context tests proving diary, resurrection-limit, and Rostolf alias
  queries retrieve only the matching canonical entry without embeddings.

### Verified

- `cargo fmt --all -- --check` passed after formatting the new test assertions.
- The focused production-manifest loader test passed with all strict schema,
  duplicate-trigger, entry-count, and source-note visibility checks active.
- The focused canonical behavior/place retrieval test passed against an
  isolated PostgreSQL repository.
- `cargo test -p elaina-core -- --test-threads=4` passed: 961 tests passed,
  8 were ignored by design, and 0 failed; all binary tests and doc tests also
  completed without failures.
- `cargo check --workspace` passed.
- `cargo build -p elaina-tauri` passed for the Debug profile.
- Final `git diff --check` and formatting checks passed.

### Real-run Result

- Launched the exact synchronized Startup Debug executable hidden from the
  repository root. It remained healthy for the full 12-second smoke interval
  and the test process was then cleaned up successfully.
- No provider-backed dialogue was sent and no personal memory was created for
  verification.

### Startup Sync Result

- Synchronized `elaina-rs/target/debug/elaina-tauri.exe` to
  `Startup/elaina-tauri-debug.exe`.
- Source and target SHA-256 matched:
  `DC9BE417EE1AD5B94F4E6168A4FD6CFB2F750AD37359EAA0CC6ECCCEE805CC31`.
- No Release build or Release artifact was created or replaced.

### Problems Encountered

- The configured CodeGraph MCP tool was not exposed in this session, so exact
  known-file reads and literal corpus searches were used after the relevant
  loader and context files had already been identified.
- The first hidden-smoke wrapper returned a nonzero PowerShell status because
  its expected "no existing process" probe produced a suppressed non-terminating
  process lookup error. The launched application itself remained healthy for
  12 seconds and was cleaned up. Re-running with an error-free process probe
  produced an explicit zero exit code, the same healthy interval, and no
  leftover process.

### Remaining Risks / Follow-up

- The 60 entries are a reviewed representative set, not an exhaustive index of
  all 1,604 corpus files. Additional countries and later-volume people should
  be added only through the same source review instead of broad automatic
  ingestion.
- Retrieval remains deliberate substring matching when embeddings are absent.
  Unrecorded translation aliases may not trigger until reviewed and added;
  overly generic aliases remain intentionally excluded to prevent context
  pollution.
- Matching plot-specific topics can reveal concise spoilers. Entries are
  scoped to direct aliases and avoid unsolicited chapter summaries, but a
  future UI-level spoiler preference could provide finer control.

### Commit

Not created. An isolated commit is not currently safe because existing
user-owned changes overlap the same character and PostgreSQL surfaces.
