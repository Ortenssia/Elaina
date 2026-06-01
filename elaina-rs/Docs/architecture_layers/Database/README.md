# Database Layer

The Database layer persists state through repositories.

Current implementation:

- `crates/core/src/infra/database/sqlite_memory/`
- `crates/core/src/infra/database/migrations.rs`
- `crates/core/src/infra/database/models.rs`
- task/action-plan ledger tables for runtime work history
- security audit and security grant persistence
- memory profile source data for Memora-backed reads

Persistence boundaries:

- Database persists durable memory, task/action ledgers, security records, and repository-owned state.
- Life OS state persists as character-local JSON under `Characters/Elaina/World/Life/life_state.json`.
- Scheduler runtime state persists under `Characters/Elaina/World/Runtime/scheduler_state.json`.

Planned migration:

- Keep SQLite access behind repository traits and runtime helper methods.
- Avoid letting service modules write SQL directly.
- Keep character-local World JSON state separate from global repository tables unless a feature needs queryable history.
- The broader core cleanup has moved this layer under `infra/database`; keep the public repository traits stable across future internal reshuffles.
