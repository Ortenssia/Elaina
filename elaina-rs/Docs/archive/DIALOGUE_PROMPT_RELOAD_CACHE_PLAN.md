# Dialogue Prompt Reload Cache Plan

Status: complete

## Scope

Replace the per-turn read, parse, and validation of
`Config/prompts/dialogue.yaml` with a reloadable in-process cache. Preserve the
existing next-turn hot-reload behavior and embedded fallback contract. This
update does not change persona discovery, runtime settings loading, prompt
wording, protocol payloads, or model-call behavior.

## Affected Surfaces

- `crates/core/src/infra/loader/dialogue_prompts.rs`
- Focused unit tests in the same module
- `crates/core/src/service/dialogue/prompt_builder.rs` only if required for an
  `Arc<DialoguePromptCatalog>` return type

## Path And OS Compatibility Check

- Continue resolving the runtime catalog through `get_project_root()` and
  relative `Config/prompts/dialogue.yaml`; add no absolute or OS-specific paths.
- Use portable `std::fs::metadata`, file length, and modification time as the
  fast unchanged-file stamp.
- Keep cache instances path-scoped so tests and alternate roots cannot share
  state accidentally.

## Implementation Steps

1. Add a constructible, path-owned reload cache around the existing catalog
   parser and validator.
2. Return the cached catalog through `Arc` so unchanged calls perform only a
   metadata check and cheap clone.
3. Serialize cache misses and refreshes so concurrent callers parse at most
   once per stamp.
4. Atomically publish valid refreshes. When a previously successful cache sees
   an invalid or partially written update, retain the last-known-good catalog
   and remember the failed stamp so it is not repeatedly parsed or warned.
5. Preserve embedded fallback when the first load is missing or invalid.
6. Add focused tests for unchanged parse-once behavior, valid refresh, invalid
   last-known-good behavior, path isolation, and concurrent single refresh.

## Verification

- Targeted `rustfmt --check` for the changed Rust source
- Focused debug tests for the dialogue prompt loader
- `cargo build -p elaina-core` (debug only)
- Inspect `git diff --check` and the scoped diff

## Real-Run Plan

The cache behavior is deterministic and filesystem-driven, so focused Rust
tests with temporary files and concurrent callers provide the executable
evidence. No foreground application run is required for this core-only,
behavior-preserving optimization.

## Startup Sync Plan

No sync. This update builds only `elaina-core` and does not produce a Tauri
executable, so there is no verified executable to copy into repository-root
`Startup`.

## Rollback And Follow-Up Risks

- Filesystem timestamp granularity can make metadata-only invalidation miss a
  deliberately rewritten file whose length and modification time are both
  preserved. Normal editor writes change at least one stamp field; explicit
  invalidation or a low-frequency content audit can be added later if needed.
- A file can change while it is being read. A failed or unstable refresh must
  never replace a previously valid catalog.
- Cache state must not leak across test paths or project roots.
- Persona and runtime settings reload behavior remain intentionally out of
  scope.

## Result Record

Changed: added a path-owned, mutex-serialized prompt catalog loader and a
production path registry. Catalogs are returned as `Arc`, unchanged files do
only metadata checks, valid changes publish atomically, invalid content keeps
the last known good catalog, and identical invalid stamps are not reparsed or
relogged. Present-file transient read failures retry on the next turn while
deduplicating their warning.

Verified: `cargo test -p elaina-core dialogue_prompt_ --lib -- --nocapture`
passed all 16 focused tests; `cargo build -p elaina-core` passed in the debug
profile; targeted `rustfmt --check` and `git diff --check` passed. Existing
unrelated activity/god warnings remain unchanged. An independent read-only
review was repeated after the error-classification correction and found no
remaining blocker.

Real-run result: filesystem tests proved unchanged `Arc` reuse, valid hot
reload, invalid-edit last-known-good behavior, missing-to-created recovery,
same-stamp `PermissionDenied` recovery, path isolation, and a concurrent
refresh with one parse and one shared published `Arc`.

Startup sync result: not run; this was a core-only debug build and produced no
eligible Tauri executable.

Problems encountered: the first implementation cached every failed stamp,
which would have made a transient Windows sharing violation permanent until
the file metadata changed. Stable content/UTF-8 failures and transient I/O are
now classified separately. The first reader function item also required a
closure wrapper to satisfy Rust's lifetime generalization; focused compilation
caught and corrected it before acceptance.

Remaining risks/follow-up: `(length, modified time)` can miss a deliberately
rewritten file that preserves both values. The production registry does not
evict alternate root spellings, although normal operation has one stable
project root. A permanently wrong object at the configured file path (for
example, a directory) retries once per turn but warns only once per stamp.
Persona discovery and runtime settings reload remain separate work.

Commit: `perf(dialogue): cache reloadable prompt catalog`.
