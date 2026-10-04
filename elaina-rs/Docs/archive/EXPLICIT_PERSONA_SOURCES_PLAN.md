# Explicit Persona Sources Plan

Status: **Complete**

## Scope

Add an explicit, ordered `persona_sources` field to `character.yaml` loading so
character authors can control exactly which Persona fragments extend the base
system prompt. When the field is present, including as an empty list, the loader
must never discover or inject undeclared files. Preserve legacy directory
discovery only when the field is absent, with a clear one-time deprecation
warning.

This update changes only versioned Rust types, loader behavior, tests, and this
planning record. It does not edit ignored runtime character assets, dialogue
prompt contracts, Persona contents, settings loading, or release artifacts.

## Affected Surfaces

- `crates/core/src/interface/character_types.rs`
- `crates/core/src/infra/loader/character.rs`
- Focused unit tests in `character.rs`

## Path And OS Compatibility Check

- Persona sources remain relative to each character's `Persona/` directory.
- Allow nested relative entries only when their canonical target remains under
  the `Persona/` root; reject absolute paths, drive/prefix components, `.` and
  `..`, unsupported extensions, empty names, and duplicates.
- Accept only portable `.md`, `.yaml`, and `.yml` source files; continue to
  exclude generated output files.
- Resolve validated names with `Path::join` only after validation, preserving
  platform-neutral behavior and preventing escape from the Persona root.

## Boundary Check

`CharacterDescriptor` is the existing shared character configuration DTO, so
the optional declaration belongs in `interface/character_types.rs`. Filesystem
validation, compatibility discovery, warning policy, and prompt assembly remain
owned by `infra/loader/character.rs`. No new dependency direction is introduced.

## Implementation Steps

1. Add an optional `persona_sources` declaration that distinguishes a missing
   field from an explicitly empty list and rejects an explicitly null value.
2. Validate and normalize explicit entries while preserving author order.
3. Load only declared entries when the field exists; an empty list uses only
   the base `system_prompt`.
4. Retain sorted legacy discovery only when the field is absent and emit one
   process-wide deprecation warning.
5. Keep `persona_files` as the runtime diagnostic list of accepted/loaded
   sources rather than an input field.
6. Add focused tests for the missing/empty/null states, ordering,
   undeclared-file exclusion, safe nesting, missing/invalid/empty explicit
   content, unsafe path rejection, duplicate rejection, and legacy
   compatibility.

## Verification

- Run targeted `rustfmt` on only the changed Rust files.
- `cargo fmt -p elaina-core -- --check` is intentionally not requested because
  the parent task will run Cargo verification serially; inspect targeted
  formatting directly instead.
- Run `git diff --check` and inspect the scoped diff.
- Do not run Cargo tests or builds in this parallel track.

## Real-Run Plan

No real application run in this parallel track. The parent task will execute
the focused Rust tests and debug build serially after merging parallel edits.

## Startup Sync Plan

No sync. This track does not build a Tauri executable and must not modify the
repository-root `Startup` deployment.

## Rollback And Follow-Up Risks

- Existing character directories without `persona_sources` continue to load
  through deprecated discovery, so reproducibility is improved only as each
  character manifest adopts the field.
- Explicit declarations that reference missing or invalid files should fail
  descriptor loading clearly instead of silently changing persona behavior.
- The ignored local Elaina assets are deliberately left untouched; migration
  of their manifest and content requires a separately authorized update.
- A later migration should remove legacy discovery after maintained character
  manifests have adopted explicit declarations.

## Result Record

Changed: Added an optional ordered `persona_sources` manifest field, normalized
and root-confined explicit source resolution, explicit-only loading (including
base-only empty lists), rejection of present-null declarations, strict errors
for missing, malformed, or empty explicit sources, one-time legacy discovery
deprecation warning, and focused compatibility/safety tests.

Verified: Direct `rustfmt --edition 2021 --check` passed for both changed Rust
files. Scoped and workspace-wide `git diff --check` passed (with only Git's
existing LF-to-CRLF working-copy notice).
`cargo test -p elaina-core persona --lib -- --nocapture` passed all 14 matching
tests after the null-value correction. `cargo build -p elaina-core` passed in
the debug profile; the existing unrelated activity/god warnings remain.

Real-run result: Not run in this parallel track.

Startup sync result: No sync; no Tauri build.

Problems encountered: Review found that plain `Option<Vec<String>>` serde
handling treated a present null value as a missing field, which could re-enable
legacy discovery. The first custom deserializer still allowed YAML null through
`Vec::deserialize` as an empty sequence; the broader focused test exposed that
edge. The final deserializer first parses `Option<Vec<String>>` and explicitly
rejects `None`, reserving the field default for a genuinely missing key while
preserving an explicit empty list. Review also found that explicit empty
fragments were silently accepted; they now fail while legacy discovery retains
its skip behavior. Existing unrelated SQLite dialogue changes and their
planning record were preserved without modification.

Remaining risks/follow-up: Versioned/default and ignored runtime character
manifests still use deprecated discovery until explicitly migrated. The
process-wide warning identifies only the first legacy character encountered.
The real symlink-escape test is Unix-gated because creating Windows symlinks is
privilege-dependent; the canonical-root enforcement itself is platform-neutral.
Canonical aliases or hard links can still cause the same physical file to be
loaded more than once under distinct declarations; this does not escape the
Persona root but can duplicate prompt content.

Commit: `refactor(character): support explicit persona sources`.
