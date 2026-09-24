# Local E5 RAG Baseline Plan

## Scope

Enable a first local semantic-retrieval baseline for daily Companion Talk with
`intfloat/multilingual-e5-small`. Keep canonical lore keyword matching and
history retrieval intact. Imported world books and Stardust activity binding
remain a separate follow-up.

## Affected Surfaces

- Core memory configuration and repository runtime configuration.
- `service/memory/semantic_retriever.rs` and its context-builder integration.
- A bounded local embedding worker backed by the already installed Python,
  Transformers, and Torch runtime; no new Cargo dependency.
- Focused retrieval tests and a background-silent executable smoke.

## Path/OS Compatibility Check

Use the existing project-root resolver for a portable model cache under Data.
Do not embed an absolute path or depend on Windows-specific code. Local model
load or network failure must be reported as degraded semantic retrieval while
keyword retrieval remains available on every supported OS.

## Implementation Steps

1. Add a named local E5 route without changing the remote embedding provider
   contract. Configure it as the initial project default.
2. Initialize a persistent local Python worker off the dialogue path, with
   bounded CPU thread use and a project-root model cache outside version
   control. Pre-index the active lore in the background after model load so
   the first full corpus encode does not delay Talk. The worker must report
   readiness or failure explicitly.
3. Encode queries with `query: ` and lore with `passage: `; use a distinct cache
   namespace so future model or prefix changes do not reuse stale vectors.
4. Reuse the current similarity merge and context budget. Keep local inference
   failures and first-load state fail-open to lexical lore retrieval.
5. Add tests for route selection, prefix/cache isolation, and keyword fallback.

## Verification

Run targeted memory and dialogue tests, `cargo check --workspace`, and the
debug Tauri build. Exercise a real local model on a small Chinese/Japanese
retrieval fixture, then run the exact executable hidden for a bounded lifecycle
smoke. Check that semantic loading does not block startup or a Talk turn.

## Real-Run Plan

Use a deterministic core smoke to compare a paraphrased query with the
canonical/fixture lore and record timing. Launch the newly built debug Tauri
artifact hidden from the project root, capture bootstrap status, and stop only
the process launched by the smoke.

## Startup Sync Plan

After successful Windows debug build and executable verification, copy the
exact binary to repository-root `Startup/elaina-tauri-debug.exe` and compare
hashes. Never use the OS login Startup directory.

## Rollback/Follow-up Risks

The initial model download is large and may fail without network access; Talk
must still work through keywords. CPU inference may add latency on the first
uncached query; measure it before widening semantic retrieval. Local vectors
must be reindexed after any model/prefix change. Stardust-scoped imported books
and embedding-model selection UI remain follow-up work.

Implementation note: The existing Cargo TLS stack cannot fetch new crates in
this environment. Use the installed Python/Torch/Transformers runtime for this
baseline, with a portable interpreter resolver and fail-open keyword fallback.

## Results (2026-09-25)

- Added a pinned `multilingual-e5-small` installer and persistent CPU worker.
  Model files live under ignored `Data/Models` and are present on this machine.
- Daily Talk now pre-indexes active world-book lore in the background after
  loading the model. It retrieves with E5 `query:`/`passage:` prefixes and a
  versioned local cache namespace. Keyword lore continues while loading or on
  inference failure. Remote `/embeddings` routes remain available.
- The existing local `Config/setting.yaml` and versioned defaults now select
  `local_e5_small` and `intfloat/multilingual-e5-small`.
- Verified `cargo check --workspace --offline`, `cargo build -p elaina-tauri
  --offline`, 34 focused memory tests, and an explicit ignored end-to-end test
  against PostgreSQL and the actual local model. Python scripts compiled.
- Measured 384-dimensional output, 0.65 seconds for 61 short texts and 3.42
  seconds for the actual 61-entry canonical world book. The longer batch caused
  a correction: pre-index at startup with a 10-second worker request bound.
- Hidden debug executable smoke remained alive after 28 seconds. Logs show
  `Bootstrap complete`, `Local E5 semantic retrieval is ready`, and
  `Local E5 lore index is ready entries=61`. Synced the exact debug binary to
  `Startup/elaina-tauri-debug.exe`; SHA-256 matched
  `263C1DF0FEEC3C030C03FFADDDFA1F97CEFA188F648DAA82686CC29D5A8C2B04`.
- Initial memory tests lacked `ELAINA_DATABASE_URL`; rerunning with the local
  `.env` value passed. No source change was needed for this test setup issue.
- Remaining risks: first startup still needs roughly 10-15 seconds for model
  load and initial index; keyword retrieval covers this period. Very large
  future imported lore collections may exceed the 10-second batch bound and
  need incremental indexing. Personal-memory vector search and Stardust-only
  imported world books are outside this baseline.
- Commit name: `Add local E5 semantic lore retrieval baseline`.
