# Coverage-constrained test reduction

These tools collect **Rust production executable-line coverage** for the core
library and Tauri library/entry point with the LLVM
version bundled with the active Rust compiler. They do not measure whole-project
coverage. Python, connector cases, and frontend script runners are reported
separately. Do not count assertions as cases or change coverage exclusions to make
a candidate pass.

Use a disposable PostgreSQL database through `ELAINA_DATABASE_URL`. Install the
Python dependencies from `requirements.txt` into a separate environment; SciPy is
only needed for the optional optimizer. Install `llvm-tools-preview` for the Rust
toolchain, then compile `coverage_wrapper.rs` to a temporary executable.

1. Set `RUSTC_WORKSPACE_WRAPPER` to that executable. Run
   `cargo test --workspace --no-run --locked --message-format=json` in `elaina-rs`.
   Save each test `compiler-artifact` with a non-null executable as an entry in
   a JSON array: `{"target": "<target.name>", "path": "<executable>"}`.
2. Run `coverage_suite.py --build <artifacts.json> --output <baseline-dir>
   --llvm-bin <compiler-matched-llvm-dir> --rustc <rustc>`. The collector freezes
   source/executable hashes, excludes test-only source, runs every active case,
   and saves coverage for each. Existing completed results can be resumed only
   with identical sources and binaries. Ignored cases remain in the inventory.
3. Run `analyse.py <baseline-dir> --other-cases <unchanged-named-case-count>
   --loss-pp 1.9 --solve-seconds 120`. Review the generated selection for behavior
   and concurrent work, beyond line coverage. Preserve changed tests from other
   tasks and all baseline failures. Optimization is evidence, not authorization
   to discard important assertions.
4. Freeze exact original source bytes outside the tracked tree. Run
   `prepare_candidate.py --baseline <baseline-dir> --selection <selection.json>
   --output <candidate-dir>`. This writes reviewable copies, a deletion manifest,
   and an LF patch; it does not edit the repository. Apply copies only after
   checking every original hash. Test doc comments and vacant separators are
   removed with their corresponding function.
5. Recompile, save new artifacts, and collect into a **new** measurement directory.
   Run `verify.py --baseline <baseline-dir> --after <after-dir>
   --candidate <candidate-dir> --originals <original-source-root>
   --other-cases <baseline-other-count> --output <report.json>`.
   If another task adds non-Rust cases during collection, pass
   `--added-other-cases <new-count>` so net counts remain explicit.

Verification checks the compiled inventory, every retained active result, exact
source hashes, and that edits contain only the selected function deletions and
their attached comments/separators. It translates production line numbers using
the deleted byte ranges. A line absent from the rebuilt coverage map stays in the
original denominator and counts as uncovered. New test failures or an absolute
coverage change above 2 percentage points fail the gate. Baseline failures remain
visible even if they do not constitute new failures.

Keep raw evidence in an ignored runtime directory and record the summary, command
environment, baseline failures, concurrent additions, and platform limitations in
the planning record. Do not overwrite an existing baseline, launch the product,
or replace deployed Startup binaries as part of coverage collection.
