# Coverage-constrained test suite reduction

Date: 2026-09-26
Status: completed; accepted coverage snapshot and limitations recorded
Commit: `test: reduce redundant cases within the coverage budget`

## Request and acceptance

Reduce project-owned executable test cases by approximately 65–66%, while production
line coverage changes by no more than 2 percentage points. The user prioritized
coverage after the original 80% target proved infeasible. The user confirmed use
of an existing coverage metric, or line coverage if none exists. No existing
coverage configuration/report was found in the active workspace.

Count independently runnable named cases, with script-level regression runners
reported separately; do not count assertions as tests. Exclude vendor engines,
installed dependencies and historical archives from the owned suite. Preserve
ignored/hardware-only tests separately in the inventory. Do not disguise merging,
renaming, ignoring, filtering or disabling tests as deletion. Do not remove
production code from the coverage denominator to achieve the target.

## Scope and implementation

Inventory the Rust workspace test binaries and project-owned frontend/Python
runners. Freeze current production source, test inventory and measurement settings
before editing tests. Measure actual per-test production-line coverage and use
coverage contribution to identify redundancy, retaining critical regression
scenarios for authorization, persistence, cancellation and protocol boundaries.

Use compiler-matched LLVM coverage tooling for Windows Rust. Keep collection
outputs and temporary databases isolated from application persistence. Preserve
all concurrent working-tree changes. Record unchanged language suites separately;
never present a Rust-only percentage as a measured whole-project percentage.

Only delete cases after the retained selection meets the coverage constraint in
an executable trial. Recompile/re-run the resulting suite and compare the same
production-line universe, mapping source line shifts caused by test deletion.
Retain baseline evidence and a portable verification/reporting path. If 80% is
infeasible under the coverage/behavior constraints, document the measured limit
instead of claiming completion or weakening the required gate.

## Compatibility and verification

Derive paths from repository roots and toolchain/platform helpers. Instrumented
test artifacts have separate Cargo fingerprints and frozen evidence copies; they
do not replace the normal application or deployed Startup executable. Native Windows is the measured platform;
other OS results must be identified as unmeasured. Test-only changes do not alter
product behavior; compile affected test targets and run remaining cases, frontend
build gates and relevant Python runners. Functional tooling changes require an
executable fixture. If any production behavior changes, follow the engineering
Web/debug build and hidden exact-artifact Startup acceptance protocol.

## Risks and rollback

Line coverage alone cannot prove equivalent assertions or boundary behavior.
Keep meaningful negative/security/timeout/rollback regressions even if their
executed lines overlap a happy path. Baseline failures and nondeterministic cases
must be reported, not erased. Restore only this task's own edits if a measured
candidate violates the coverage gate. Do not blanket-revert this shared main.

Measurement refinement: use a Cargo workspace-only compiler wrapper to instrument
owned crates and reuse uninstrumented dependency builds. Cargo fingerprints the
wrapper separately; freeze emitted test binaries and per-test profile outputs in
an isolated evidence directory before collecting. Normal application/Startup
executables are not replaced. Production-line coverage excludes test-only source
and dependencies, with identical filters and source hashes before/after.

Baseline inventory: 1,175 compiled Rust cases (16 ignored), 66 owned Python cases
(20 ONNX, 21 GPT, 19 voice-tool integrity, 6 launcher), and 4 connector cases.
Report 22 frontend script runners separately. The manual PSD matching experiment
requires unrelated personal images and is not an automated regression suite.
The 1,245 named-case baseline requires removing 996 cases to reach 80 percent.

Instrumentation notes: tree-sitter 0.26.0 crashed while reading Rust attribute
text on Windows. Use 0.25.2 and byte-range source reads. Per-binary production
line universes are stored once, with immutable source/executable hashes and
atomic per-case results; interrupted collection resumes completed measurements
without retaining duplicate coverage universes in memory. This does not change
any production behavior or test assertions.

Baseline failure handling: retain failing Rust cases in the candidate set. The
standalone voice-mode UI fixture omits the service identity now required by the
production component; add that fixture field while preserving all nine existing
rendered-state assertions. This is test-fixture repair, not a production change
or removal of a failing assertion. Record other baseline failures separately.

## Confirmed scope adjustment

The user explicitly chose coverage priority after seeing the measured conflict:
reduce approximately 65–66% rather than 80%. The initial 2 pp optimization retained
332 active Rust cases (zero MIP gap), removing 827 / 1,245 named cases (66.426%).
Its fixed Rust production universe is 50,491 lines, with 31,282 initially covered
(61.955596%). Keeping only 163 active Rust cases to remove 80% of all named cases
would lose at least 1,584 exclusive lines, already exceeding the 1,009-line limit.
This is a Rust metric and a selection with other language suites unchanged, not
a fabricated whole-project coverage report.

Use a 1.9 pp selection target to leave room for execution variance under the
user's 2 pp acceptance limit. Remove AST-identified test functions only, preserving
production source, shared test helpers, ignored cases and referenced regressions.
Prepare a byte-preserving candidate plus manifest/patch before applying to main.
Recompile the actual reduced suite, collect fresh per-case coverage, and map
unchanged production lines back to the frozen baseline before reporting success.

Concurrent-edit review: retain all 17 changed/new source test cases from the other
ongoing task (including ignored cases); six would otherwise be deleted. The
reviewed selection therefore deletes 815 named cases (65.4618%), retaining 344
active Rust cases, 16 ignored Rust cases and all 70 non-Rust cases. Expected Rust
coverage loss is 1.8875 pp; fresh compiled measurement remains the acceptance gate.

Integration adjustments: the boundary gate pins four test-only occurrences by
exact source line. Update only their line coordinates after deletion; keep all
rules, source identities and counts unchanged. Another task added three Python
reference-audio cases during measurement; preserve them and report these additions
separately from the 815 cases removed against the 1,245-case frozen baseline.

First fresh candidate verification: 30,266 / 50,491 baseline production lines
covered, down 2.01224 pp; rejected. Restore the offline-gap restart regression
and the soak-readiness stability regression (80 previously missing lines between
them in the baseline profiles), then rebuild and recollect. Final candidate removes
813 baseline cases; including the other task's three additions, net reduction is
810 / 1,245 (65.0602%). The TTS matrix also referenced the former General location
for emotion-decoration controls; update its read to the actual Lumos Hub owner
while preserving its assertions and checking both surfaces for the legacy control.

The matrix had one pre-existing stale Rust filter that silently ran zero tests.
Point it to the retained non-social-interruption regression (covers polite stop,
synthesis replacement and timeout), and reject cargo success with zero passed
cases. Emotion style labels now come from the shared option table; verify both
that table and the Lumos Hub mapping, retaining all label/legacy-control checks.

## Verified result (frozen acceptance snapshot)

| Metric | Before | After |
| --- | ---: | ---: |
| Rust named cases | 1,175 | 362 |
| Active Rust cases | 1,159 | 346 |
| Ignored Rust cases | 16 | 16 |
| Other named cases | 70 | 73 |
| All named cases | 1,245 | 435 |
| Fixed Rust production executable lines | 50,491 | 50,491 |
| Covered lines on that denominator | 31,282 | 30,320 |
| Rust production line coverage | 61.955596% | 60.050306% |

Removed 813 original cases (65.3012%) and 15,525 lines from 145 Rust files.
Another task added three reference-audio Python cases before this snapshot, so
net case reduction is 810 / 1,245 = 65.0602%. The final coverage change is
**-1.905290 percentage points**, within the absolute 2 pp limit. No production
lines were removed or newly excluded to achieve this result. All original ignored
cases, baseline failures, and the 22 frontend runners remain.

Final Rust execution: 345 passed, one pre-existing failure, 16 ignored. The
remaining failure is `runtime::tests::idle_greeting_adapts_to_rhythm_and_absence`
(the expected `更温暖` phrase). Its assertion was not changed. The other two
initial failures passed standalone retries and both subsequent reduced-suite
collections. No new failures appeared in the accepted coverage run.

## Reproduction and verification evidence

Native Windows x86_64 MSVC, rustc 1.95.0, compiler-matched LLVM 22.1.2, workspace
coverage wrapper, one test thread per child process and four process workers for
both the baseline and accepted final run. Each run uses a disposable PostgreSQL
fixture isolated from application persistence. Commands run from the documented
workspace root with its Cargo configuration (incremental compilation disabled).

- `cargo test --workspace --no-run --locked --offline --message-format=json`
  with the workspace coverage wrapper: passed for the final candidate.
- `coverage_suite.py` collected all 346 active cases from freshly rebuilt, frozen
  binaries; `verify.py` passed against the original 50,491-line denominator.
- `cargo build -p elaina-core --locked --offline`: passed in normal debug mode.
- Frontend `npm run build`: passed including its architecture, lifecycle and
  release checks. The final four test-only line-coordinate updates also passed
  the standalone core boundary gate; no rule/exception scope was weakened.
- TTS regression matrix: all 21 filters executed passing Rust cases, then the
  playback lifecycle and settings/expression checks passed. Zero-case success
  now fails explicitly.
- Standalone voice mode UI: all nine states passed after adding the missing service
  identity to its fixture. Settings budgets, provider setup, TTS selection/export
  and offline journey runners passed.
- Python ONNX suite: 23 passed after the concurrent additions. Unchanged GPT
  suite: 21 cases, three environment skips; voice-tool integrity: 19 passed;
  launcher: six cases, five environment skips. Social connector: four passed.
- Coverage tools exercised with real Rust instrumentation and a small executable
  fixture proving exact line-shift mapping, fixed uncovered denominator and
  source-drift rejection. The matrix runner's zero-case rejection was also
  exercised with both zero-case and one-case subprocess results.

Tool usage is documented in `scripts/test_reduction/README.md`. Local raw evidence
is under the ignored `Data/Runtime/test_reduction/`: `baseline/`, rejected `after/`,
accepted `final/`, `candidate-final/`, `originals/`, and
`verified-final-report.json`. The full verified source bytes are preserved under
`final/source-snapshot/`, alongside frozen binaries and individual LLVM profiles.
This includes the concurrent working-tree state at measurement time; only this
task's test deletions and tooling/gate repairs belong to its commit.

## Limitations and deployment

Coverage is for the instrumented core/Tauri libraries and Tauri entry point, not
an invented combined frontend/Python/Rust percentage. Line coverage does not prove
assertion equivalence or branch coverage. Linux/macOS and hardware-only ignored
cases were not executed. Shared test support code remains; Rust may report unused
test-helper/import warnings after pruning. No warnings or failing assertions were
suppressed.

Another task changed `infra/providers/local_tts/tests.rs`,
`infra/providers/local_tts/text.rs`, and `service/speech/tts.rs` after the accepted
coverage run. Those subsequent edits are preserved and excluded from this commit.
The reported coverage belongs to the frozen acceptance snapshot; it is not a claim
about unmeasured later production edits. Exact drift hashes are recorded in
`post-verification-source-drift.json`.

Startup sync: not applicable. This change removes tests and updates measurement/
regression tooling, with no product behavior or Tauri application artifact change.
No deployed Startup executable was replaced. Only the disposable database service
started for these checks is stopped during cleanup.

Completed maintenance record retained here for the local planning/result guard. Temporary PostgreSQL fixture shutdown
is recorded in the local `elaina-test-reduction-pg-stop.log` verification log.

Final diff hygiene removed four trailing blank EOF lines left by case deletion.
This whitespace-only cleanup shifts no executable line and changes no test body.
