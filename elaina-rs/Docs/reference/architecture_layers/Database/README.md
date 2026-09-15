# Database Layer

The Database layer persists relational state through repository boundaries.

## Authority

- Native PostgreSQL is the only relational authority.
- `ELAINA_DATABASE_URL` is mandatory. Missing, malformed, or unreachable
  configuration fails bootstrap; there is no SQLite or in-memory fallback.
- Versioned SQL lives under `crates/core/migrations/postgres/`.
- `infra/database/postgres.rs` owns the bounded `r2d2` pool and applies
  migrations before repositories become visible.
- `postgres_memory`, `postgres_activity`, and `agent_memory` implement the
  stable repository contracts. Services do not issue SQL directly.
- Tests that exercise SQL use a unique temporary PostgreSQL schema and drop it
  after the repository owner is released.

## Ownership Boundaries

- PostgreSQL persists dialogue, user facts, milestones, mutable lore, character
  relational state, embedding caches, tasks/action plans, security and social
  ledgers, activity state, and agent working memory.
- Reviewed character canon remains declarative at
  `Characters/Elaina/World/Canon/world_book.yaml`. Bootstrap transactionally
  synchronizes its managed rows into PostgreSQL; model output cannot promote
  itself into canon.
- `Tool/build_lorebook.py` only writes ignored, review-pending drafts. It never
  writes PostgreSQL or the canonical manifest.
- Life OS state remains character-local JSON at
  `Characters/Elaina/World/Life/life_state.json`.
- Scheduler state remains character-local JSON at
  `Characters/Elaina/World/Runtime/scheduler_state.json`.
- RP session JSON remains outside this relational migration.

## Operations

- Native service setup is user-managed; repository scripts do not download or
  install PostgreSQL.
- `Tool/postgres/initialize.ps1` creates the application role/database and
  stores only the application URL in ignored `.env`.
- `Tool/postgres/health.ps1` is the non-mutating readiness check.
- Backups use `pg_dump --format=custom`; restores use `pg_restore` while the
  application is stopped.
- Diagnostics must expose server version and applied migration count without
  exposing credentials or the full connection URL.
