# Architecture Reliability Execution Plan

Status: authorized follow-up items 1-5 completed on main (2026-09-25), including
the reported Talk-budget regression correction. Cross-platform and live-provider
acceptance (items 6-7) remain deferred by the user.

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

### Performance and delivery detail (planned before subsequent updates)

Bound the scheduler's estimated memory payload even with oversized recent turns,
overlapping ratio allocations or a reservation larger than the available budget.
Preserve fact relevance order established by retrieval. Batch persisted embedding
lookups in bounded groups for both local E5 and remote embeddings, preserving
namespace separation and result order; measure cold-cache lookup against the
single-row path on a disposable database. Do not impose an arbitrary candidate
cutoff without retrieval-quality evidence.

Load settings and dialogue-platform view modules lazily and compare emitted bundle
sizes against the review's 753.93 kB main bundle. Correct shell launcher roots,
Python interpreter resolution, mobile-port export and debug-binary discovery;
exercise the launcher from a foreign working directory using temporary fixtures.
Replace the retired workshop build entry with an actionable migration diagnostic
and remove its obsolete root Python dependency/test configuration. Document
external resources, database migration/backup requirements and actual platform
verification status rather than implying a self-contained installer.

### Update 4: durable memory consolidation

Changed: additive migration 0002, atomic exchange enqueue, one ordered leased
worker, unique fencing tokens, a 120-second extraction deadline, retry backoff,
atomic derivation application and startup recovery. Queue entries reference raw
turns instead of duplicating conversation text. Concurrent intimacy changes use
the latest locked value; deltas are bounded to +/-5. Health snapshots include
pending/failed counts. Memory-clear operations cancel all outstanding derivation
conservatively, including filtered clears, so delayed results cannot recreate
removed data. Failed head jobs block newer jobs to preserve chronology; after
five attempts they remain visible and restart requeues them with fresh tokens.

Verified: Windows core debug build passed. All 10 consolidation-focused tests,
all 15 PostgreSQL-memory tests, and 37 memory-service tests passed (one existing
provisioned-E5 acceptance test ignored). Executable evidence covers schema upgrade
with existing dialogue, second-insert rollback, partial-apply rollback, concurrent
intimacy increments, lease recovery, stale/duplicate completion, retry exhaustion,
restart requeue, FIFO blocking and cancellation after a memory clear. Existing
retrieval, scoped-room and safe-fact tests also passed. No live model calls.

Problems: concurrently edited bootstrap briefly moved the provider map before
its new use; its owner fixed that code. The global boundary gate currently also
reports the other in-progress continuity service's concrete runtime dependency
and moved life-test line baselines; these are excluded from this commit and
will be reevaluated for the final build.
Startup sync: final desktop build pending.
Remaining risks: a permanently failing oldest job needs provider correction and
restart before later derivation resumes; raw dialogue remains available. The
lease/restart tests simulate process loss by reconstructing services and expiring
leases; they do not kill a live user application.
Commit: `fix(memory): persist ordered consolidation and apply updates atomically`.

### Update 5: memory budgets and cache lookup cost

Changed: fact relevance order survives scheduling; facts/lore share a capped
allocation with a bounded dialogue reservation. Oversized recent turns no longer
bypass the estimated memory budget. Unused relevant-history allocation can be
reused by recent dialogue. Local E5 and remote retrieval now share namespace-
aware batched persistent-cache resolution, with dimension checks and 256-hash
query batches. Debug metrics report cache hits, batch count and lookup time.

Verified: Windows core debug build and 73 memory-related executable tests passed;
two explicit acceptance/benchmark tests were initially ignored. Then the isolated
cache benchmark was run explicitly and passed: 512 vectors x 384 dimensions,
3 rounds, mean single-row lookup 428.11 ms, mean batched lookup 84.87 ms (about
80% less elapsed time in this local fixture; 512 SQL lookups become 2). Equality,
input order, duplicates, namespace isolation and invalid dimensions are checked.
Oversized CJK turns and overlapping budgets were exercised at 0/64/500/1000/3000
estimated-token limits. No provider request was made by the benchmark.
Startup sync: final desktop build pending.
Remaining limits: this bounds scheduled memory using a heuristic estimator, not
the provider's exact tokenizer or the entire assembled system/tool prompt.
Retrieval candidate indexing/capping and whole-turn latency need quality/load
baselines; the cache result alone is not an end-to-end speedup claim.
Commit: `perf(memory): enforce budgets and batch persistent embedding lookups`.

### Update 6: launcher and deployment clarity

Changed: Unix launcher derives resource paths from its own location/ELAINA_ROOT,
uses the correct absolute voice interpreter path, loads the connector environment
from the Rust workspace, normalizes CRLF/quotes, exports the mobile port and
forwards client arguments. Debug artifacts are preferred. A non-mutating --check
reports missing resources, database configuration and native binaries. The retired
Python workshop entry fails with current build instructions; root Python metadata
no longer installs the obsolete desktop stack or points tests at removed Tool/debug.
README now states required external resources, database backup/upgrade boundaries,
the locked Vite Node requirement and actual platform verification limits.

Verified: six executable Python/bash fixtures passed under WSL, including a real
mock-interpreter invocation from a root containing spaces. No app or model was
started. Shell syntax, Python TOML parsing, Linux compatibility and release gates
passed. The legacy build entry exits 2 with actionable commands.
Startup sync: not applicable to these interpreted entrypoints; final desktop
artifact deployment is pending.
Remaining limits: --check verifies paths/configuration presence, not connectivity;
the Unix launcher retains its legacy optional voice prestart behavior. Native
Linux/macOS Tauri, voice output, installer completeness and a backup/restore drill
are not certified by these fixtures. The backup instructions are operational
requirements, not a claim that a user database backup was taken.
Commit: `fix(launch): resolve portable roots and clarify deployment requirements`.


### Update 7: frontend view loading

Changed: settings and the dialogue platform load through React.lazy with a shared
Suspense loading state. The main companion window keeps its existing loading path.

Verified: TypeScript and all frontend gates except core-boundaries passed. The
remaining settings ownership, model-catalog executable regressions and media
routing gates were run separately after the full build stopped at that gate.
Windows `cargo check --workspace --locked --offline` passed after the concurrent
continuity commit. Vite built the frontend into a separate temporary output
folder, leaving the deployable Web/dist untouched. Compared with the review's
753.93 kB / 220.22 kB gzip main entry, the new main entry is 472.13 kB / 150.17 kB
gzip (about 37% / 32% smaller). Deferred settings and platform modules are
199.77 kB / 48.31 kB gzip and 82.32 kB / 23.67 kB gzip, respectively. This reduces
initial entry bytes; it does not claim reduced aggregate bytes across all views.

Real-run result: Windows Edge headless, isolated temporary profiles and local HTTP
fixtures exercised the emitted production modules. Recorded JavaScript requests:
main = index only; settings = index + SettingsPanel; platform = index +
DialoguePlatform. All three executable request assertions passed. The fixture
rejects real Tauri IPC and provider calls, so this proves deferred module loading,
not populated settings behavior, backend integration, visual or audible quality.
Initial harness failures came from a port-property typo and differing Windows
temporary-directory roots; both were corrected before the passing run.

Problems: the full npm build still stops at core-boundaries: the concurrent
continuity service imports concrete runtime::AppRuntime, and four life-test
filesystem calls moved away from their exact test-only baseline lines. The user
confirmed the other task is still modifying this feature. Its source files and
the boundary gate were not changed to bypass this failure. Vite also retains
existing mixed static/dynamic-import warnings for commandBus and webviewWindow.
Startup sync: not performed; no integrated Windows Tauri debug build was accepted.
Commit: `perf(web): defer settings and dialogue platform modules`.

## Final integration handoff

The seven implementation batches above are committed independently on main.
Focused executable evidence is recorded per batch. The disposable PostgreSQL
server used for the tests was stopped; no user database was used or deployed.
Unrelated edits, including the other task's continuation changes, remain outside
these commits.

Pending: after the continuity owner completes its changes and resolves the
boundary gate, run the complete Web build, Windows Tauri debug build, appropriate
background artifact lifecycle verification, and repository Startup executable
copy/hash check. The plan remains active until those integration and deployment
steps pass. Do not deploy the temporary diagnostic frontend output or describe
this state as a fully verified desktop release. Native Linux/macOS packaging,
real model/voice acceptance, full-request token accounting, transport-level SQL
deadlines and a database backup/restore drill remain the follow-up limits stated
above.


## Follow-up execution: remaining items 1-5

Scope: close integrated build/deployment, operational memory-job recovery,
complete LLM-request budgeting, client-side database deadlines and async call
boundaries, and reproducible local performance/scale evidence. Cross-platform
packaging and live model/voice/foreground acceptance are deferred by the user.
Work on main, preserving unrelated changes and the continuity task's ownership.

Implementation sequence:
1. Add bounded database operation/pool-wait deadlines and move blocking memory
   retrieval out of async executor threads. Expired operations invalidate their
   connection and report failure; never replay writes or claim rollback certainty.
2. Expose safe memory-job inspection/retry/disposition with durable states and
   stale-worker fencing. Preserve chronological application and all raw dialogue;
   ensure a failed job can be resolved without restarting the application.
3. Enforce a complete request budget at the common provider request boundary,
   including system/messages/tools and output reservation. Preserve current user
   input and tool-call/result integrity; remove optional oldest history first and
   reject irreducible oversized requests before network I/O. Use an accurate
   supported tokenizer where available and an explicit conservative fallback for
   other models, never pretend arbitrary providers share one exact tokenizer.
4. Measure local turn orchestration/retrieval latency and process-memory growth
   with deterministic provider fixtures and increasing stored-history sizes.
   Preserve retrieval-quality cases and record p50/p95, scale and limitations.
5. Resolve the remaining architecture boundary failures once continuity ownership
   permits a safe integration change; run the complete Web and debug desktop
   builds, background artifact checks, and repository Startup copy/hash check.

Affected surfaces: database adapter, memory repository/service and operation
facade, provider request preparation, targeted diagnostics/tests, continuity
integration seam and boundary-test baseline if still needed. Existing public
payloads remain compatible; new operational actions must retain authorization.
Compatibility: portable clocks, temporary roots and loopback fixtures; no fixed
production paths or OS-only behavior without explicit adapters.
Verification: focused executable failure/recovery tests on disposable PostgreSQL,
local HTTP request-capture fixtures, deterministic performance/scale harness,
workspace checks, full frontend gates, debug binary and background lifecycle.
Per batch: rebuild affected code, record results here, commit only owned changes.
Rollback/risk: additive persistence only; preserve failed jobs and raw dialogue;
budget exhaustion must be visible, not silent loss of mandatory instructions;
local fixture timings do not certify paid-provider or audio quality. Integration
must not overwrite ongoing edits from another task. Startup deployment remains
pending until the current sources and frontend pass together.


### Request-budget implementation detail (before editing)

Keep the configured MemoryConfig.context_window_tokens as the request ceiling.
The provider adapter must budget after constructing each chat/agent/stream/vision
body, including tools, tool choice, all messages and output reservation. A pinned
tiktoken-rs dependency provides model-specific BPE text counts for recognized
models; unknown encodings use a labeled conservative UTF-8 byte estimate. Add
explicit envelope overhead/safety allowance; neither method claims the provider's
private multimodal/chat template is exactly reproduced. Image data must have a
bounded, documented accounting rule, and unsupported media must fail explicitly.
Evict only complete oldest conversation groups before the latest user turn.
Never remove system/developer instructions, the current user request, or only one
side of a tool-call/result exchange. Irreducible oversize is a typed preflight
error and performs no HTTP request. Streaming and non-streaming share this path.
Verify local captured requests, low-budget rejection/no network, CJK/tool payloads,
current-turn retention, output reservation, recognized tokenizer and fallback.
Keep counting off async executor threads, cap input bytes before serialization,
and avoid repeatedly tokenizing the entire history while dropping one message.


### Update 8: database client response deadlines

Changed: all query/execute/batch/transaction-start/commit operations now share a
client-side response deadline, independent of server statement cancellation.
Default 35 seconds, configurable via ELAINA_DATABASE_OPERATION_TIMEOUT_MS
(100..=300000). One process-wide timer runtime avoids a thread per query. A timed
out connection is marked unusable, its socket driver is aborted, and the pool
retains a replacement slot. Further commands/commit on that checkout fail. Pool
checkout and handshake retain their existing five-second limits. Writes are not
replayed; timeout errors explicitly state that the write outcome may be unknown.

Verified: Windows core debug library build passed. All nine PostgreSQL adapter
executable tests passed on Windows with
an isolated PostgreSQL 18 server. The new loopback proxy completes connection
startup, then discards server responses; the client returns within its 200 ms
fixture deadline despite a live peer. Other tests cover stalled future/handshake,
transaction timeout fencing, connection replacement and server cancellation.
An initial proxy fixture appended a second port to Config; corrected by building
an explicit proxy configuration before the passing run. Concurrent provider
refactoring briefly prevented crate compilation and was corrected by its owner.
Startup sync: deferred to the integrated debug desktop build.
Remaining: move blocking memory work off async executor threads in a subsequent
batch after the overlapping task's MemoryService edits stabilize.
Commit: `fix(database): enforce client response deadlines and discard timed-out sockets`.


### Update 9: complete provider request budgets

Changed: one preflight covers chat, tool-agent, SSE and vision request bodies.
It counts system/developer/user/tool messages, tool schemas, tool choice and
output reservation against the configured context_window_tokens. Old complete
conversation groups may be removed; current user input, instructions and tool
call/result pairs are retained. Invalid tool history and irreducible oversize
return structured errors before HTTP. Counting runs on at most two blocking
workers; payload size is capped and large fields use byte accounting to avoid
pathological tokenization cost. Provider construction receives the existing
memory context/output settings, including the concurrent dynamic-client path.

Verified: Windows core debug build passed; 15 provider executable tests passed,
including captured HTTP after truncation and zero accepted connections for
oversized chat/agent/stream requests. Existing agent suite passed 96 tests,
with four explicitly live-provider tests ignored. No paid provider was called.
The pinned tiktoken-rs 0.12.0 official packages were fetched through verified TLS
and checked against registry SHA-256 after Windows Cargo TLS retries failed.
Unrelated dependency versions were preserved.

Counting limits: recognized models use their BPE text encoder with JSON/envelope
allowances; unknown models and very large fields use labeled conservative UTF-8
byte counts. This is a request admission budget, not a claim of exact provider
billing/template counts. Inline image bytes and an image reservation are counted;
remote image URLs/unsupported media fail explicitly. Large vision requests may
require configuring an appropriate context limit. No new claim of live vision
quality or cross-provider multimodal-token equality is made.
Reference: https://docs.rs/tiktoken-rs/0.12.0/tiktoken_rs/
Startup sync: pending integrated desktop acceptance.
Commit: `fix(providers): enforce complete request context budgets before sending`.


### Online memory recovery detail (before editing)

Add migration 0003 with a durable skipped disposition and operator reason/time.
Keep original dialogue rows and failed-job error information. List jobs through
an existing authenticated settings-read scope; retry/skip through settings-write
admission and audit. Retry is allowed only for a failed active job, resets attempts
and invalidates its lease. Skip is also failed-only, records the reason, and
excludes that job from the ordered queue; a skipped old job cannot be retried
later because applying it out of chronology would overwrite newer state. Users
see pending/failed/skipped counts, errors, retry and explicit skip controls in
memory settings. The existing worker observes changes without process restart.
Use transaction/advisory locks and fencing on all operator transitions; test
stale-worker rejection, preserved raw rows, repeated/invalid actions, skip then
next-job progress, and retry with the same running service. Do not change the
other task's dynamic provider implementation or continuity planning code.


### Update 10: online memory-job recovery

Changed: additive migration 0003 retains skipped jobs with operator, reason and
time. Authenticated settings commands inspect, retry or skip failed work in the
running process. Queue claims exclude skipped work; stale leases cannot apply
results after an operator decision. Raw dialogue is never deleted. Memory settings
show counts, errors, retry and a confirmed skip action with periodic refresh.

Verified: 17 repository/consolidation tests passed on disposable PostgreSQL 18,
including migration, FIFO, stale-worker fencing, retry, durable skip and raw-row
preservation. The runtime command test passed for same-process recovery and
mobile write denial with audit evidence. An isolated Edge headless fixture ran
the actual panel/hook/command facade: retry submitted the correct action, cancel
submitted none, and confirmed skip submitted the correct action and refreshed.
The complete Web build passed all gates and TypeScript; main JS is 477.26 kB.
The other task repaired the continuity boundary, so that gate now reports zero
known debt and no new violations. No other task's implementation is committed
in this batch. Startup sync remains pending the integrated desktop build.
Commit: `feat(memory): recover failed consolidation jobs without restarting`.


### Blocking-memory isolation detail (before editing)

Keep the synchronous repository contract for synchronous consumers, and isolate
async memory entry points on bounded Tokio blocking workers. Share a four-slot
admission limit with a five-second queue deadline; retain each permit until its
blocking closure actually exits even if its caller is cancelled. Context building,
lore indexing, maintenance, capability search, dialogue persistence and scoped
room reads/writes use this boundary. Network awaits within mixed context work
use the current runtime handle; no block_in_place/current-thread assumption.
Preserve the other task's dynamic provider construction, and stage only this
change's transformations. Test an actual PostgreSQL lock under a single-thread
async runtime plus cancellation/backpressure behavior, then rebuild core.


### Update 11: bounded asynchronous memory entry points

Changed: context construction (including synchronous database/cache reads), lore
indexing, maintenance and world-book capability search run off the async executor.
Dialogue persistence and scoped-room memory use awaited blocking adapters. Shared
cache/worker state survives cheap service snapshots. Four admitted workers and a
five-second queue deadline bound contention; cancelled callers retain worker slots
until the actual work completes. The synchronous repository API remains available
to synchronous callers; this does not claim every legacy runtime DB path is async.

Verified: rebuilt Windows core test executable; memory suite passed 40 tests with
two explicitly environment/performance-dependent cases ignored. A real exclusive
PostgreSQL world-book lock held for 350 ms did not stall the current-thread Tokio
heartbeat. A cancelled blocking task retained its single fixture slot, rejected
queued work at its deadline, and released the slot after exit. Existing context,
raw persistence, worker recovery and cache tests passed. Core boundary gate passed.
An unused test import warning was removed. Other task's provider edits are retained
in the working tree and excluded from this commit. Startup sync pending desktop.
Commit: `fix(memory): isolate blocking work with bounded async admission`.


### Local scale and sustained-run detail (before editing)

Add an explicit diagnostic executable using temporary configuration, an
automatically removed PostgreSQL schema and a loopback HTTP model fixture. Measure
retrieval and complete DialogueService reply orchestration (prompt construction,
request budgeting, HTTP, response parsing and raw persistence) at 1k/10k/100k
history rows. Assert old targeted recall and session isolation. Warm the tokenizer
and clients, record p50/p95 over 20 turns per scale, then run 500 further turns
and sample current-process memory and queue drain. The synthetic model has no
paid network calls or audio. Windows memory counters have an explicit platform
adapter; unsupported measurements are null, not zero. This bounded local run
does not certify 24-hour stability, external provider latency or perceptual quality.
Keep the fixture executable reproducible and store aggregate results here.


Scale fixture finding (before corrective edit): the first 1k-row run failed the
old-recall assertion. Current SQL requires the entire natural query as a substring
while TF-IDF only sees the latest bounded candidates. Thus an older named topic
outside that window is lost when surrounded by recall phrasing. Add bounded
indexed candidate probes for lexical words and CJK trigrams, retaining literal
escaping, full-query scoring, session predicates and adjacent exchange assembly.
Keep at most 16 probe patterns and 64 extra candidates. Cover old English/CJK
topics beyond the recent window and matching text in another session. Re-run the
unchanged quality assertion and scale fixture; do not weaken it to make timings pass.


### Update 12: scale acceptance and older-topic recall

Changed: added `cargo run -p elaina-core --bin reliability_bench --locked --offline`
with disposable ELAINA_DATABASE_URL, temporary settings, loopback model and owned
auto-drop schemas. Natural questions now add bounded lexical/CJK candidate probes
to the indexed full-phrase path before full-query ranking. Complete exchanges and
session isolation are retained. Short Chinese named subjects support common recall
framing; two-character probes may require a scan and do not promise constant time.

Observed on Windows debug, 20 measured turns after three warmups per history size:

| Seed history rows | Retrieval p50 / p95 ms | Complete turn p50 / p95 ms |
| --- | --- | --- |
| 1,000 | 50.13 / 59.03 | 74.10 / 96.25 |
| 10,000 | 58.98 / 66.70 | 78.02 / 94.82 |
| 100,000 | 181.49 / 211.49 | 207.65 / 223.52 |

All three old-recall/session-isolation assertions passed. Another 500 complete
turns at 100k history took 129.86 seconds; final raw count was exactly 101,048.
All derivation jobs drained (zero pending/failed). Warm process private bytes rose
from 44,412,928 to 44,920,832 (+0.48 MiB), with sampled peak 44,974,080; final RSS
was 61,423,616 bytes. These are core-process measurements, excluding WebView, model
weights and PostgreSQL server memory. No paid provider, microphone or desktop
window was used. Two-minute synthetic stability is not 24-hour/live-provider
acceptance; 100k retrieval remains measurably slower than 1k.
Raw aggregate evidence: [ARCHITECTURE_RELIABILITY_LOCAL_RESULTS.json](./ARCHITECTURE_RELIABILITY_LOCAL_RESULTS.json).

The initial fixture failed old recall and exposed the corrected whole-query
candidate bug. Nineteen database regressions then passed. An initial compile
missed the PgExecutor trait import; fixed before measured runs. Fixture dates
were corrected to RFC3339 before final measurement. Final focused regressions
are recorded with integration below. Startup sync pending the desktop artifact.
Commit: `fix(memory): preserve older topic recall and measure local scale`.

Final batch regressions: three query-term-related tests passed, including the
additional short Chinese place-name case, and all 131 dialogue tests passed.


### Integrated desktop acceptance detail (before editing)

Add a debug-only --reliability-smoke entry before the normal single-instance
guard. It runs the native Tauri event loop with no configured windows/tray,
verifies embedded index/bundle assets, executes the same isolated local memory
and dialogue fixture plus a governed settings-read command, and exits with a
structured result. It cannot reuse the live application root or paid providers.
This checks the exact linked executable and event-loop lifecycle without claiming
normal-window visual/audio quality or full live bootstrap acceptance.
Run complete Web gates, cargo check --workspace and a debug Tauri build; keep
concurrent owners' edits. Normalize the lockfile for already-committed Tauri chrono
dependency without upgrading package versions. Run the built artifact, copy it
into repository Startup, verify SHA-256 and run that copied artifact too. Do not
stop unrelated processes or deploy into OS login Startup.


### Urgent Talk-budget regression correction (before editing)

User reproduced an ordinary Talk failure on deepseek-flash. The screenshot shows
a 15,351-character system prompt and 18 tools; the local preflight incorrectly
reused memory.contextWindowTokens=8192 as the entire provider request ceiling.
Unknown-model UTF-8 byte accounting then magnified Chinese text. Provider output
max_tokens=3000 further reduced the assumed space. The earlier short-prompt tests
did not cover the real Talk prompt/tool envelope. This was an introduced regression.

Separate the existing memory-selection budget from an optional explicit full
request ceiling, memory.requestContextWindowTokens. Default the latter to absent;
do not infer a provider limit from a model alias or from the recall budget. Continue
full-request estimation/size bounds/tool-integrity checks, but trim/reject against
a token ceiling only when one is explicitly configured. Preserve old settings and
provider keys, prompt instructions, current input and tools. Existing strict-budget
API fixtures retain explicit limits. Unconfigured media must not acquire new local
rejections from an uncalibrated estimate. Add actual canonical persona/prompt and
18-tool streaming/non-streaming local HTTP regressions using the deepseek-flash
route, proving requests reach the fixture unchanged. Rebuild/debug-deploy only
after the regression passes; no paid-provider request or user-process termination.


### Update 13: restore ordinary Talk by separating request admission

Changed: memory.contextWindowTokens retains recall-selection semantics (8192 in
the user's config). Optional memory.requestContextWindowTokens controls complete
request admission independently and defaults to absent. Without an explicit
ceiling, byte/token estimates are diagnostic and do not trim/reject ordinary
Talk or previously accepted media. The 16 MiB local payload cap and tool-pair
integrity checks remain. Explicit ceilings retain full-body/output accounting,
complete-history trimming and early oversize errors. No provider capacity is
inferred from the deepseek-flash alias. The existing 3000-token output setting
and all user configuration were left intact.

Verified: all 17 provider tests passed on Windows. The new production-shaped
regression builds the canonical character persona and Talk prompt, adds 18 tool
schemas and a short Chinese message, then captures both ordinary and streaming
HTTP requests using the deepseek-flash route. Both reach the loopback server with
prompt, input and tools intact; the test also proves that the previous 8192 hard
ceiling rejects the same body. Explicit strict limits still reject before HTTP.
This corrects the introduced regression; earlier short-fixture acceptance did not
prove real Talk compatibility. No paid model call was made. Native rebuild and
Startup synchronization follow in the integration result.
Commit: `fix(providers): separate recall budget from explicit request limits`.


### Update 14: integrated debug artifact and Startup acceptance

Verified: full Web build passed every configured gate and TypeScript; workspace
cargo check --workspace --locked --offline passed after the Talk fix. Windows
cargo build -p elaina-tauri --locked --offline produced the debug executable.
The new debug-only --reliability-smoke ran on an immutable copy of that exact
artifact and then on the deployed Startup executable. Both native Tauri event
loops exited 0, checked six embedded assets and all frontend entry references,
dispatched the governed memory-jobs settings read, and completed isolated local
dialogue/retrieval/persistence/queue-drain checks. No window or tray was created.

Deployment: repository Startup/elaina-tauri-debug.exe was replaced and its SHA-256
matched the frozen verified build before and after execution:
`e13c6b88116fb400d0283131ec59180119af622c4c759a6dcf03b7c5086444eb`.
No unrelated process was stopped and no OS-login Startup location was touched.
An already-running Elaina process needs one restart to load the replacement.
The lockfile now records the already-committed Tauri chrono dependency and
normal Cargo ordering; no dependency package version changed in this batch.

Closure: client response deadlines, bounded asynchronous hot memory paths, online
failed-job recovery, complete-request accounting with an explicit independent
admission limit, local scale/sustained evidence, full build and repository Startup
sync are complete. Request token ceilings remain opt-in because provider aliases
do not establish their actual context capacity; the old 8192 recall budget is
never reused as that capacity. Unknown tokenizer counts remain estimates. Native
smoke checks do not certify normal-window rendering, live bootstrap state, audio,
paid-provider quality or other operating systems. The user deferred items 6-7.
Concurrent provider/settings changes remain owned by the other task and preserved
in the working tree; source acceptance includes their current integrated form.
Commit: `test(desktop): verify and deploy the integrated debug artifact`.
