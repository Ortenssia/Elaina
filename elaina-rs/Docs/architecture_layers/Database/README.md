# Database Layer

The Database layer persists state through repositories.

Current implementation:

- `Src/Core/database/sqlite_memory.rs`
- `Src/Core/database/migrations.rs`
- `Src/Core/database/models.rs`

Planned migration:

- Split SQLite access into repositories:
  - dialogue turn repository
  - user fact repository
  - character state repository
  - world book repository
  - memory stats repository

