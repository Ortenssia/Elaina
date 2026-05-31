# Debug Layout

`Tool/debug` is the development verification area.

- `unit/agent/`: model tool loops and agent tool safety tests.
- `unit/dialogue/`: dialogue parsing and prompt-building tests.
- `unit/loader/`: bootstrap, config, healthcheck, and path/model loading tests.
- `unit/memory/`: memory querying, consolidation, lore, maintenance, and rules tests.
- `unit/persona/`: persona and skin prompt loading tests.
- `unit/service/`: provider factories and shared service helpers.
- `manual/`: manual probes that may need audio, UI, or local servers.
- `artifacts/`: generated logs, captures, and temporary outputs from manual probes.

Pytest discovers tests from `Tool/debug/`, so new automated tests should live under
`Tool/debug/unit/<area>/test_*.py`.
