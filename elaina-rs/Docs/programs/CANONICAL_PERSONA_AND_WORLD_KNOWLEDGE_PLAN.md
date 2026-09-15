# Canonical Persona And World Knowledge Plan

## Status

Superseded on 2026-08-09 by
`POSTGRESQL_PERSISTENCE_AND_CHARACTER_LAYOUT_PLAN.md`. The canonical persona and
World Book assets remain in scope, but the planned SQLite synchronization is
replaced by the PostgreSQL authority described there.

## Objective

- Make `Characters/Elaina/Persona/elaina.yaml` the single canonical source for
  Elaina's base persona instead of duplicating personality prose in
  `character.yaml` or Rust.
- Rebuild a small, reviewed World Book from the original novel corpus under
  `E:\Resources\Elaina\Parsed_Text`, cross-checked against official publisher
  and animation material.
- Restore that World Book through an explicit, versioned, source-controlled
  import without re-enabling automatic dialogue-to-lore promotion.
- Keep persona, response protocol, runtime authority, user memory, outfit lore,
  and RP knowledge as separate trust domains.

## Evidence And Cause

- `character.yaml` currently declares `persona_sources: []`, so
  `Persona/elaina.yaml` is intentionally not loaded.
- The current `elaina.yaml` is a legacy mixed-purpose file: it duplicates the
  character identity and embeds an obsolete bilingual output schema, tool
  claims, fixed catchphrases, and short response limits.
- The active memory database currently contains zero World Book rows.
- `DIALOGUE_PROMPT_TRUST_BOUNDARY_PLAN.md` records that the explicit memory
  reset deleted 145 active World Book rows and deliberately removed automatic
  `new_lore` persistence. The one-time migration seed cannot run again after
  its migration ID has already been recorded.
- Semantic lore retrieval is opt-in and currently disabled, but keyword
  retrieval remains available. The empty World Book, not the disabled
  embedding route, is why no novel lore is returned.
- The local corpus contains 1,604 parsed novel text files (920 Japanese, 684
  Chinese). Official material consistently describes Elaina as a young,
  highly capable travelling witch who is calm, severe/pragmatic, and curious.

## Trust Boundaries

1. `elaina.yaml` owns only stable character identity, values, social style,
   behavioural tendencies, and anti-repetition guidance.
2. `dialogue.yaml` and typed Rust contracts continue to own response fields,
   language ordering, tool truthfulness, and runtime authority.
3. Active outfit lore remains an overlay and may not redefine base identity or
   response protocol.
4. Canonical World Book data is reviewed reference material. It is still
   rendered inside the existing untrusted `elaina.dialogue-context.v1`
   envelope and cannot issue instructions.
5. User memory remains user-specific. Dialogue consolidation must not create or
   mutate canonical lore.
6. RP imported cards and RP scene state remain isolated from companion lore.

## Governed Files

- `.gitignore` (narrow allow-list for the canonical character assets only)
- `Characters/Elaina/character.yaml`
- `Characters/Elaina/Persona/elaina.yaml`
- `Characters/Elaina/World/Canon/world_book.yaml` (new)
- `crates/core/src/infra/loader/canonical_world_book.rs` (new)
- `crates/core/src/infra/loader/mod.rs`
- `crates/core/src/infra/loader/bootstrap.rs`
- `crates/core/src/infra/database/sqlite_lore.rs`
- `crates/core/src/infra/database/migrations.rs` (retire obsolete hard-coded
  lore seed)
- Focused tests in the owning Rust modules
- This planning record

## Implementation

1. Replace the legacy mixed persona with a concise canonical persona derived
   from recurring behaviour across the original Japanese/Chinese corpus and
   checked against official public character descriptions.
2. Make `character.yaml` explicitly load only `elaina.yaml` and remove its
   duplicate inline persona. Do not enable generated profiles, opening
   paradigms, or example-dialogue files.
3. Narrow the existing broad `Characters/Elaina/*` ignore rule so the one
   canonical persona and the `World/Canon` manifest are tracked, while runtime
   databases, diaries, caches, generated profiles, and clothing assets keep
   their current ignore behaviour.
4. Add a strict, versioned World Book manifest with bounded entries, explicit
   trigger aliases, concise Chinese reference values, and source notes kept out
   of the model prompt.
5. Parse and validate the manifest fail closed: reject unknown fields, missing
   versions, duplicate keys/triggers, invalid matching modes, unsafe sizes, and
   empty content.
6. At bootstrap, atomically synchronize only the manifest's managed source into
   SQLite. Preserve user/custom lore; reject key collisions with non-managed
   rows; delete only stale rows from the same managed source.
7. Remove the legacy one-time hard-coded World Book seed. It duplicates the
   canonical manifest, contains incorrect title/relationship data, and causes
   fresh databases and tests to return conflicting lore.
8. Log import counts and source identity. A cleared canonical World Book is
   restored at the next startup, while removal or corruption of the manifest
   fails startup instead of silently running with partial identity knowledge.
9. Keep embeddings optional. Canonical aliases are designed to work with the
   existing keyword and recent-history trigger path.

## Verification

- Character loader test: the production Elaina descriptor resolves exactly one
  declared persona source and does not retain the duplicate inline prompt.
- Manifest loader tests: valid load, duplicate/collision rejection, size and
  schema rejection, and source-note exclusion from runtime lore values.
- SQLite tests: first import, idempotent import, managed update/removal,
  non-managed preservation, and collision rollback.
- Memory-context test: a canonical alias triggers the expected lore without an
  embedding client.
- `cargo test -p elaina-core canonical_world_book --lib -- --nocapture`
- `cargo test -p elaina-core character::tests --lib -- --nocapture`
- `cargo build -p elaina-tauri` (Debug only)
- Relevant Web/static checks only if the implementation touches Web (not
  expected).
- `git diff --check`

## Real-Run And Startup Sync

- Build only the Debug Tauri executable after all changes and tests complete.
- If the application is not running, synchronize
  `target/debug/elaina-tauri.exe` to
  `Startup/elaina-tauri-debug.exe` and verify SHA-256 equality.
- Start the Debug runtime once, confirm the managed World Book row count is
  restored and a named-character query reports lore entries, then stop it.
- No Release build or Release artifact replacement is authorized.

## Risks

- Canon facts can contain spoilers. Entries are keyword-triggered rather than
  globally injected, and values should be concise enough to answer the user's
  direct topic without dumping plot summaries.
- A canonical key that collides with a user-created World Book key must abort
  the managed sync rather than overwrite user data.
- The corpus includes side stories and school-AU material. The first manifest
  uses only stable main-series facts; AU-only details are excluded.
- Persona quality is behavioural rather than quote-based. Do not copy extended
  novel passages or turn a small number of recurrent phrases into mandatory
  catchphrases.

## Results

- Canonical persona and World Book source assets were prepared and their
  focused loader tests passed.
- The SQLite synchronization implementation was not shipped. It is being
  replaced before commit by the PostgreSQL-only repository migration.
