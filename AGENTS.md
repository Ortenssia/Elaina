# Repository Agent Rules

These rules apply to the whole `E:\Elaina` workspace.

## Docs-First Change Protocol

Before editing any governed file, a coding agent must:

1. Read `elaina-rs/Docs/README.md`.
2. Read `elaina-rs/Docs/ENGINEERING_GUIDE.md`.
3. Use the guide's "When To Read More" table to choose at most one relevant
   `elaina-rs/Docs/reference/` or `elaina-rs/Docs/programs/` document.
4. Create or update the relevant planning record before changing code,
   scripts, hooks, configuration, or product documentation.
5. After verification, update the same planning record with results, problems,
   remaining risks, Startup sync status when applicable, and the commit name.

No plan, no code change.

## Local Enforcement

This repository has a versioned pre-commit hook under `.githooks/`. It checks
staged changes and rejects governed commits unless a planning record is staged
with the same commit.

Enable it in a local checkout with:

```sh
git config core.hooksPath .githooks
```

The hook is commit-time enforcement. It complements, but does not replace, the
pre-edit docs reading requirement above.

## Structural Code Search

When CodeGraph is available, use it for structural questions such as symbol
definitions, callers, callees, impact analysis, or architecture tracing. Use
literal text search only for concrete strings, comments, logs, or when the exact
file is already known.
