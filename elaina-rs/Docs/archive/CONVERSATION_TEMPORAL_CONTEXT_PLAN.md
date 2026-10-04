# Conversation Temporal Context Repair Plan

## Scope

Stop old daily Talk topics from resurfacing after long pauses while preserving
natural follow-up within an active exchange and deliberate recall of older
conversation. Make the current local clock and the age of recalled messages
explicit to the dialogue model.

## Affected surfaces

- `service/memory/context_builder.rs`: recent-turn session boundary, historical
  recall admission, and user-fact relevance.
- `domain/memory/models.rs`: last interaction timestamp separate from selected
  prompt history.
- `service/dialogue/prompt_builder.rs`: time-aware reference metadata and
  continuity guidance.
- Focused unit and PostgreSQL-backed memory/prompt tests. No persistence schema
  or frontend protocol changes.

## Path and OS compatibility

Use UTC timestamps already stored in dialogue rows and the existing
`TimeContext` UTC offset for local display. No filesystem paths, OS-specific
APIs, or migration are added. Respect configured simulated hour when present.

## Implementation steps

1. Select at most three recent exchanges from a contiguous active conversation;
   stop at an inactivity gap and omit the short-term cursor after a long pause.
2. Admit older dialogue retrieval only when the current request explicitly
   refers to previous conversation. Preserve recall when the user asks for it.
3. Remove unrelated user-fact fallback and require meaningful topic overlap for
   ordinary turns. Preserve explicit profile/memory queries.
4. Carry the latest interaction time even when short-term history is omitted.
   Include current local date/time and timestamped reference ages in the prompt.
   Clarify that old dialogue is historical evidence, not an active topic.

## Verification

- Run deterministic tests for afternoon-to-night and cross-midnight gaps,
  within-session follow-up, explicit old-topic recall, irrelevant user facts,
  local clock formatting, and prompt reference timestamps.
- Run focused `elaina-core` tests and `cargo check --workspace` with the local
  PostgreSQL test URL where required.

## Real-run plan

Rebuild the debug Tauri executable on Windows and run a background-silent
startup smoke from the project root. Use deterministic core tests to prove the
cross-time conversational scenario; the executable smoke checks that the exact
build still reaches database bootstrap and remains healthy.

## Startup sync plan

After the verified Windows debug build, copy its exact executable to the
repository-root `Startup/elaina-tauri-debug.exe` and compare SHA-256 hashes.

## Rollback and follow-up risks

The shorter active window may omit a slow conversation that the user expected
to continue; explicit references such as “continue” and “earlier” still allow
historical recall. Lexical matching can miss paraphrased long-term preferences;
this pass favors avoiding unsolicited callbacks. The large existing worktree
contains unrelated user-owned changes; stage and commit only this repair.

## Result

Changed: Daily Talk now selects at most six turns from a contiguous active
exchange and clears that cursor after 60 minutes of inactivity. Historical
dialogue is searched only for explicit recall, and unrelated user facts are
omitted. The prompt receives local date/time, the last-interaction gap, and
UTC timestamps and ages for supplied dialogue. Its continuity rule keeps the
current user request central while preserving natural within-session follow-up.

Verified: Windows `cargo check --workspace --offline` passed. The PostgreSQL
context-builder group passed 20/20 tests, including afternoon-to-midnight
expiry, explicit historical recall, and irrelevant-fact exclusion. The prompt
builder group passed 17/17 tests, including local midnight time and historical
age metadata. `rustfmt --check` and scoped `git diff --check` passed.

Real-run result: Windows `cargo build -p elaina-tauri --offline` produced the
debug executable. A hidden low-memory launch from the project root ran for 15
seconds and logged successful PostgreSQL readiness, world-book synchronization,
dialogue engine startup, and `Bootstrap complete`. The spawned application
process was then stopped by the smoke runner. This smoke does not exercise a
live provider response; deterministic core tests cover the time-boundary
behavior.

Startup sync result: Copied the verified debug executable to
`Startup/elaina-tauri-debug.exe`; source and destination SHA-256 both equal
`fb9626b3d68242c7337a173107786c88b05c5ef4575211200e5ca849e9b47bcb`.

Problems encountered: The first test compilation lacked the PostgreSQL
executor trait import; it was fixed. Running Windows tests directly from WSL
does not forward the database environment variable, so the database group was
launched through PowerShell with the URL read from the local `.env`. The smoke
wrapper lingered after stopping its child because of redirected process
handles and was terminated; the application's successful bootstrap and child
termination were observed before that cleanup issue.

Remaining risks/follow-up: The 60-minute boundary and lexical prior-reference
detection are conservative defaults and may require tuning from real dialogue
feedback. A genuine live-model conversation at multiple times of day remains
unverified because the smoke intentionally avoided provider calls.

Commit: This result record and implementation are in the same scoped Git commit.
