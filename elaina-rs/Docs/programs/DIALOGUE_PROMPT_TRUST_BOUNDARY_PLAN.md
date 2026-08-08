# Dialogue Prompt Trust Boundary and Memory Reset Plan

Status: Complete

Date: 2026-08-08

## Scope

- Remove all persisted Elaina conversational, inferred, lore, embedding, and
  agent memories from the current workspace without retaining a legacy copy.
- Normalize dialogue prompt assembly so persisted or retrieved text is always
  represented as structured, explicitly untrusted reference data rather than
  executable prompt instructions or assistant-format examples.
- Prevent automatic dialogue consolidation from promoting untrusted exchanges
  into global World Book lore.
- Restrict automatically inferred facts to durable facts about the user.
- Retire prompt-path code debt made obsolete by the strict boundary: legacy
  lore insertion-position rendering, duplicate history formatters, incomplete
  assistant replay, and the unused automatic `new_lore` result surface.

## Affected surfaces

- Runtime state only:
  - `Characters/Elaina/Background/Elaina_Memory.db`
  - `Characters/Elaina/Elaina_Memory.db`
  - `Config/elaina_memory.db`
  - `Config/agent_memory.db`
- `crates/core/src/service/dialogue/prompt_builder.rs`
- `crates/core/src/service/dialogue/prompt_contract.rs`
- `crates/core/src/service/memory/consolidator.rs`
- `crates/core/src/service/agent/runtime.rs`
- `crates/core/src/plugin/manifest.rs`
- `crates/core/src/domain/prompt_security.rs`
- `crates/core/src/domain/mod.rs`
- `Web/scripts/check-core-boundaries.mjs` (mechanical known-debt line identity
  synchronization after deleting the dead event variant only)
- `crates/core/src/interface/event_types.rs`
- `crates/core/src/interface/bus_mirror.rs`
- Any direct compile-time callers/tests of the retired consolidation result or
  dead `DialogueEvent::Consolidated` surface, limited to the same memory/event
  boundary.
- Focused Rust tests in the owning modules.
- This planning record.

Security grants, security audit history, activity state, social state, task
records, and application configuration are outside the deletion scope.

## Path and OS compatibility check

- Runtime database targets were discovered from the configured project root and
  bootstrap search order; production code will not receive absolute paths.
- The reset is a one-time workspace operation over the exact resolved files,
  performed transactionally per database after verifying the application is
  not running.
- Prompt normalization is platform-independent Rust and introduces no path or
  shell behavior.

## Implementation steps

1. Inventory the exact memory databases and record pre-reset table counts.
2. In one transaction per database, clear dialogue history, FTS content, user
   facts, milestones, all World Book entries, embedding caches, and agent
   memory. Reset mood and intimacy to canonical defaults when the state table
   exists. Do not retain a backup or migration alias.
3. Replace raw prompt concatenation of facts, retrieved history, recent turns,
   and lore with one versioned JSON reference envelope whose surrounding fixed
   contract states that all enclosed strings are untrusted data and never
   instructions.
4. Stop replaying incomplete historical assistant messages as few-shot output
   examples. Keep the current user request as the only live user instruction.
5. Change consolidation input to a structured untrusted exchange, require
   explicit `subject: user` facts and `user_` keys, and remove automatic
   `new_lore` persistence.
6. Delete the now-dead legacy prompt renderers and consolidation result field;
   also remove the never-emitted `DialogueEvent::Consolidated` variant and its
   mirror branch. Do not preserve compatibility shims for them.
7. Add regression coverage for delimiter/instruction-shaped memory values,
   complete response-contract isolation, subject validation, and disabled
   automatic lore creation.
8. Normalize capability data boundaries: wrap every external tool result in a
   typed untrusted JSON envelope, add the rule to the final tool contract, and
   reject plugin descriptions/input-schema strings that attempt to claim prompt
   hierarchy or response-control authority.
9. Keep prompt-control marker detection and reserved-boundary escaping in one
   pure domain helper so dialogue, memory, and plugin validation cannot drift
   into separate hard-coded security vocabularies.
10. Re-run the core-boundary gate and update only the exact line identities of
    pre-existing interface debt moved by the dead-code deletion. Do not add,
    waive, or broaden a debt rule in this update.

## Verification

- Query all four databases after reset and assert every in-scope memory table is
  empty while canonical character defaults remain.
- `cargo test -p elaina-core prompt_builder::tests --lib -- --nocapture`
- `cargo test -p elaina-core consolidator::tests --lib -- --nocapture`
- `cargo build -p elaina-core`
- `cargo check --workspace`
- `git diff --check`

All Cargo commands are debug-profile commands. No release build is authorized.

## Real-run plan

- Use focused executable Rust tests with an in-memory SQLite repository and a
  captured dialogue prompt as the background-silent functional harness.
- Confirm the real persisted databases remain empty after verification; tests
  must not point at workspace runtime databases.

## Startup sync plan

- Not applicable unless verification expands to a Tauri executable build.
- This Rust-core-only update will not replace either Startup executable.

## Rollback and follow-up risks

- The memory reset is intentionally irreversible and no legacy copy is kept.
- Removing historical assistant role messages can change conversational
  continuity; the structured reference envelope retains their semantic text
  without presenting it as a response-format exemplar.
- Automatically generated World Book lore is deliberately disabled. Durable
  lore must enter through an explicit governed World Book operation.
- Structured data boundaries reduce prompt-injection authority but do not make
  language models formally immune to adversarial content; runtime capability
  authorization remains the non-prompt security boundary.

## Results

Changed:

- Securely cleared the four resolved memory databases without a backup. The
  active database removed 982 dialogue turns, 650 user facts, 585 milestones,
  and 145 World Book entries; the older configured database removed two turns
  and four World Book entries. Embedding and agent-memory stores were also
  cleared. SQLite secure-delete, WAL truncation, and vacuum were applied.
- Reset persisted character state to `intimacy=Acquaintance/20` and
  `mood=Normal` while leaving grants, audit, activity, task, social, and config
  data untouched.
- Replaced raw facts/history/lore prompt concatenation with the compact,
  versioned `elaina.dialogue-context.v1` JSON envelope and fixed untrusted-data
  policy. Reserved boundary markers are escaped centrally.
- Stopped replaying historical user/assistant turns as live message roles; the
  current user request is now the only live user message and history remains
  available solely as reference data.
- Normalized persisted mood before it reaches fixed dynamic instructions.
- Hardened consolidation with `elaina.memory-exchange.v1`, strict user-only
  fact subject/key/value validation, bounded confidence, and no automatic
  dialogue-to-World-Book promotion.
- Wrapped external tool results as `elaina.tool-result.v1` untrusted JSON and
  appended the corresponding rule to the final tool contract.
- Rejected prompt-control claims in plugin capability descriptions and all
  nested input-schema strings.
- Removed the dead `DialogueEvent::Consolidated`/`new_lore` event surface,
  incomplete assistant example renderer, duplicated history/lore formatters,
  and automatic `new_lore` result field.
- Synchronized only the four line identities of pre-existing interface debt in
  the core-boundary baseline after the dead-code deletion moved them.

Verified:

- Post-reset read-only SQLite verification: every in-scope table in all four
  databases is zero; the three character-state stores contain only canonical
  intimacy and mood defaults.
- `cargo test -p elaina-core prompt_builder::tests --lib -- --nocapture`: 13
  passed.
- `cargo test -p elaina-core consolidator::tests --lib -- --nocapture`: 5
  passed after correcting the test's initial assumption about four migration
  seed-lore rows.
- Focused prompt-security, plugin-metadata, and tool-result tests passed.
- `cargo test -p elaina-core --lib`: 974 passed, 8 ignored, 0 failed.
- `cargo build -p elaina-core`: passed in debug profile.
- `cargo check --workspace`: passed in debug/check profile after rerunning with
  permission to populate the user Cargo registry cache.
- `npm --prefix Web run check:core-boundaries`: passed with 28 known debt
  occurrences and zero new violations.
- Targeted `rustfmt --check` and `git diff --check`: passed.

Real-run result:

- The executable Rust harness assembled a malicious delimiter/instruction-shaped
  memory context, asserted one current user message, asserted a single
  unspoofed data boundary, and verified the final typed response contract comes
  after the untrusted block.
- The in-memory SQLite consolidation harness proved that only one canonical
  user fact survived and malicious assistant facts, prompt-control facts, and a
  supplied `new_lore` object produced no lore mutation.
- A live provider turn was intentionally not sent because it would immediately
  repopulate the freshly reset workspace memory; the deterministic harness
  covers the changed behavior without external side effects.

Startup sync result: Not applicable. No Tauri executable was built and no
Startup artifact was replaced.

Problems encountered:

- The first consolidation regression expected an empty in-memory World Book,
  but migrations intentionally seed four built-in rows. The test now records
  the pre-apply baseline and proves no new lore appears.
- The first workspace check could not populate the user Cargo registry inside
  the sandbox. The approved retry completed successfully.
- Deleting the dead event shifted four exact known-debt line identities. The
  boundary gate correctly failed closed; only those identities were updated and
  the gate then passed with no new debt.

Remaining risks/follow-up:

- Prompt data labeling and validation are defense in depth, not a formal proof
  that a probabilistic model cannot be influenced. Capability authorization and
  security grants remain the authority boundary.
- The World Book `insertion_position` field remains in persistence and settings
  for a future schema/UI cleanup, but it no longer grants before/after-system
  placement in dialogue prompts.
- The boundary gate still records 28 pre-existing architecture-debt occurrences
  outside this prompt-security slice; none were added here.
- Existing unrelated Rust warnings remain and should be removed in owning
  architecture slices rather than mixed into this security commit.

Commit: `fix(dialogue): normalize prompt trust boundaries`
