# Offline Continuity Bridge Plan

## Scope

Carry Elaina's lived rhythm across a process shutdown without presenting the
unobserved interval as a continuous chat. On restart, reconcile coarse
time-dependent state once and generate a small, persistent, clearly typed
fictional travel bridge for subsequent daily Talk. The user explicitly wants
Elaina's own journey to continue naturally through otherwise blank time.

## Affected surfaces

- `domain/life/state.rs` and `engine/life/mod.rs`: persist the last unobserved
  interval and reconcile emotion, energy, and time at boot without replaying
  autonomous actions, diary entries, or internal monologues.
- `infra/loader/bootstrap.rs`, `service/dialogue/service.rs`,
  `domain/memory/models.rs`, and `service/dialogue/prompt_builder.rs`: pass the
  boot bridge into the daily Talk prompt as contextual evidence and guidance.
- Focused deterministic life-engine and prompt tests.

## Path and OS compatibility

Use the existing portable LifeState file path, UTC timestamps, and local time
conversion. Preserve backward compatibility with older life-state-v1 JSON via
an optional field. Do not create an OS-specific startup source or migration.

## Implementation steps

1. Derive an unobserved interval from the last persisted life tick to startup
   when a valid state exists and the elapsed time exceeds a short restart gap.
2. Reconcile time, emotion, and day/night energy in bounded coarse steps. Do
   not replay ticks, proactive actions, diary generation, or user interactions.
3. Build one bounded, persistent travel vignette from canonical everyday
   travel motifs and the elapsed time-of-day transition. Rarely add a small
   friend thread grounded in known relationships, such as a letter from Saya
   or a remembered piece of advice from Fran. Label all of this as narrative
   interpolation, not an observed runtime event or a factual claim about the
   user; avoid invented named locations, completed quests, or major canon
   changes.
4. Pass this bridge to daily Talk for the first 12 hours after restart so the
   character can allude to it naturally when relevant without repeatedly
   volunteering it or reviving old topics.
5. Add a compact backend context-source trace to identify whether prompt
   content came from recent dialogue, facts, historical retrieval, or lore.

## Verification

- Deterministic tests: same-day and cross-midnight restart, no prior state,
  backward-compatible JSON, no replayed monologues or intents, prompt bridge
  rendering, and source itemization.
- Windows `cargo check --workspace --offline`, focused `elaina-core` tests,
  `cargo build -p elaina-tauri --offline`, and formatting/diff checks.

## Real-run plan

Launch the exact debug executable hidden in low-memory mode from the project
root and confirm PostgreSQL readiness and completed bootstrap in structured
logs. Use deterministic tests for the offline time passage itself.

## Startup sync plan

Copy the verified Windows debug executable to the repository-root
`Startup/elaina-tauri-debug.exe` and compare SHA-256 hashes.

## Rollback and follow-up risks

The last persisted tick only approximates the last observed runtime moment;
an abrupt shutdown can leave up to one tick interval uncertain. The fictional
travel and friend threads are persistent within LifeState for continuity, but
are not recorded diaries, canonical events, or evidence that runtime actions
occurred while the app was absent. Distinguishing stable personal facts from
dated one-off events remains a separate persistence-model change.

## Verification result

- `cargo check --workspace --offline` passed after concurrent dialogue-tool
  call sites were updated to their new signature.
- `cargo test -p elaina-core engine::life::tests --offline`: 26 passed.
- `cargo test -p elaina-core service::dialogue::prompt_builder::tests --offline`:
  18 passed.
- `cargo build -p elaina-tauri --offline` passed. A hidden 12-second
  `--dev-mode --low-memory-sleep` run reached PostgreSQL readiness, persisted a
  24-minute unobserved travel bridge, and logged `Bootstrap complete`.
- Copied the verified executable to `Startup/elaina-tauri-debug.exe`; source
  and Startup SHA-256 were both
  `2cee06c2634b4df129b7ff3d944736992f6b798f7627f6fde58115ddb88854a1`.

No live model-provider generation was invoked in this verification. The prompt
test confirms the friend line is typed context and cannot become a forged
recent dialogue turn.
