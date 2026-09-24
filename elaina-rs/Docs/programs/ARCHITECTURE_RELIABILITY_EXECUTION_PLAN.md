# Architecture Reliability Execution Plan

Status: active, authorized implementation on main (2026-09-25).

## Scope and ownership

Implement the architecture review's concrete reliability and delivery fixes in
small, verified commits. Preserve the modular monolith, public capability policy,
existing user settings and unrelated working-tree changes. This record is the
current engineering entry reopening this cross-cutting work.

Affected surfaces: configuration bootstrap/persistence; agent tool execution;
PostgreSQL connection ownership; memory consolidation and prompt scheduling;
desktop frontend loading and repository launch scripts.

## Ordered updates

1. Preserve invalid/unreadable existing settings; create defaults only for a
   missing file; replace local settings atomically, including the local VFS path.
2. Carry typed tool outcomes through both agent loops and propagate the turn
   correlation ID. Failures must not count as successful tool execution.
3. Replace dead PostgreSQL connections without replaying writes; bound connection
   startup and statement execution. Verify recovery against a disposable database.
4. Persist and serialize consolidation work, with transactional raw exchanges,
   retryable jobs, atomic/idempotent application and startup recovery. Bound the
   scheduled memory budget and avoid stale intimacy read/modify/write races.
5. Correct launcher root discovery and dependency diagnostics, explicitly document
   deployment requirements, and defer heavyweight frontend views until needed.
6. Rebuild the debug desktop artifact, run relevant gates and executable tests,
   and sync the verified binary to the repository Startup directory.

## Compatibility and verification

Paths derive from runtime roots or temporary fixtures. Atomic replacement uses
same-directory files and OS rename, preserving existing file permissions. No
release build, OS-login Startup deployment, or foreground desktop automation.
Windows is the available executable acceptance platform; Linux launcher behavior
is tested using shell fixtures. Native Linux/macOS rendering remains unverified.

Per update: cargo build/check and focused cargo tests for Rust; the complete npm
build for frontend; shell syntax and executable fixtures for launchers. Database
tests use a disposable server/schema, never live user rows. Test local failure
cases deterministically without invoking paid model or voice providers. Do not
claim end-to-end model quality, visual or audible acceptance from these tests.

After a successful Windows Tauri debug build, copy target/debug/elaina-tauri.exe
to repository Startup/elaina-tauri-debug.exe and compare hashes. Use the existing
debug artifact lifecycle harness if available. Record individual update results,
limitations and commit titles below before each commit.

## Rollback and follow-up risks

Revert individual commits if required. Persistence migrations must be additive;
do not delete pending memory jobs or existing user data. A query interrupted by a
connection failure must report failure without automatic replay. Hard context
budgets use the project's estimator and do not claim exact provider token counts.
Large product refactors (protocol code generation, new deployment platforms and
distributed services) require separate measured requirements; this execution
addresses the review's concrete defects and establishes those boundaries.

## Results

Existing unrelated edits include character template
deletions, a diary plan update and line-ending changes; they are excluded from
implementation commits. The unused isolated checkout was removed at the user's
request to work directly on main.

### Update 1: configuration protection

Changed: bootstrap initializes missing settings only; malformed YAML, obsolete
fields and I/O errors preserve the original. Native and local-VFS saves publish
synced temporary files with atomic rename and cleanup. Corrected the stale test
expectation for the already-configured local E5 embedding default.

Verified: Windows `cargo build -p elaina-core --lib --locked --offline` passed;
`cargo test -p elaina-core infra::loader::config::tests --lib --locked --offline`
passed all 33 tests. Executable fixtures cover first run, invalid YAML, obsolete
fields, an unreadable directory target, failed replacement and native/VFS scoped
updates. Workspace check is included in the final cross-cutting gate.

Problems: a concurrent life-state edit temporarily failed compilation, then was
completed by its owner; no life-state changes are included here. The first test
run exposed the outdated E5 assertion, corrected above.

Startup sync: deferred to the final desktop debug build (core-library build only).
Remaining risks: remote VFS backends retain their own write semantics; sudden
power loss and external concurrent editors were not simulated.
Commit: `fix(config): preserve existing settings and publish atomic updates`.

### Update 2: agent execution outcomes

Changed: both agent loops use typed dispatch results and emit an untrusted JSON
result envelope with explicit success/error fields. Failed authorization,
malformed arguments, failed command results and explicit failure payloads do not
count as success. Dialogue correlation IDs reach audited capability dispatch;
deterministic wardrobe/volume routes also propagate dispatch errors.

Verified: Windows executable agent suite passed 92 tests (4 live-provider tests
remain intentionally ignored), chat-runner suite passed 17, and missing runtime,
profile and registry fixtures passed 3. The shared batch executor explicitly
checks a denied call followed by a successful call, including budget accounting
and result envelopes. SSE fixtures cover the streaming dispatch path. Database
fixtures used the disposable local PostgreSQL instance, with isolated schemas.
`cargo build -p elaina-core --lib --locked --offline` passed.
Startup sync: final desktop build pending. No real external tool action or paid
model call was performed. Error content remains untrusted data.
Commit: `fix(agent): preserve tool failures and correlate audited dispatch`.

### Memory execution detail (planned before update 4)

Use an additive PostgreSQL queue referencing the two raw dialogue rows. Enqueue
both turns and the job in one transaction. Process the oldest unfinished job
first with a lease and fencing attempt, a bounded provider call, backoff and
retained failed jobs. Startup resumes pending work and retries retained failures.
Apply facts, mood, a bounded intimacy delta and milestone in one transaction;
consume the job in that transaction so duplicate/stale workers cannot apply it.
Memory deletion cancels queued/in-flight derivation to prevent deleted facts
being recreated. Health diagnostics expose pending/failed counts. No external
queue service, global in-memory task fanout or provider network call in a DB
transaction. Keep database operations off the worker's async executor where
possible; the wider synchronous repository API remains a follow-up boundary.

### Update 3: PostgreSQL recovery

Changed: the bounded pool reserves replacement slots, reconnects outside its
mutex, discards broken clients (including the backend-termination notification
race) and preserves capacity across failed reconnects. Closed pools reject new
checkouts. Handshake cancellation is bounded to 5 seconds. Default server limits
are 30 seconds per statement and 5 seconds waiting for a database lock; explicit
connection options can override these defaults. No failed statement is replayed.

Verified: Windows core debug rebuild and all 6 PostgreSQL executable tests passed
against the disposable PostgreSQL 18 server. Tests terminate three test backends,
exercise failed and restored reconnects, cancel a sleeping query, reuse its
connection, and bound a deliberately stalled handshake. A failed first run found
the termination notification race and drove the reusable-client marker fix.
Startup sync: final desktop build pending.
Remaining limits: server statement limits do not bound a blackholed network's
response-delivery time; synchronous repository calls remain a wider performance
boundary. No user database was restarted or changed by these tests.
Commit: `fix(database): recover broken PostgreSQL connections and bound statements`.
