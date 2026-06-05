# Documentation Governance Plan

This program owns the structure and operating rules of `Docs/`. It exists so
documentation-system updates have a planning and result record without adding
new top-level files.

## Current Objective

Keep the engineering documentation usable as a daily work guide:

- one default entry point for code changes;
- stable references grouped under `reference/`;
- active product/platform routes grouped under `programs/`;
- historical material grouped under `archive/`;
- no top-level document unless it is an entry point, status file, or release
  checklist.

## Update Record: Mandatory Change Protocol Audit

Scope:

- Strengthen `ENGINEERING_GUIDE.md` so the pre-change protocol is enforceable,
  not merely advisory.

Affected surfaces:

- `Docs/ENGINEERING_GUIDE.md`
- `Docs/README.md`
- `elaina-rs/README.md`

Path/OS compatibility check:

- No production path or OS behavior changed.
- Documentation now requires portable path helpers and explicit OS
  compatibility entries before future code changes.

Implementation steps:

1. Audit the existing mandatory protocol wording.
2. Replace advisory commit wording with mandatory language.
3. Define where planning records live.
4. Define minimum planning and result record templates.
5. Define real-run evidence requirements for functional updates.

Verification:

- Maintained Markdown local link check.
- `npm run check:release-gate`.

Real-run plan:

- Not applicable; this is a documentation-only update.

Rollback/follow-up risks:

- The rules are intentionally stricter and may slow very small fixes.
- Future work should keep planning records concise so the process does not
  become paperwork instead of engineering control.

Result:

- `ENGINEERING_GUIDE.md` now defines planning record locations, minimum
  planning/result templates, mandatory commit wording, and real-run evidence
  requirements.
- `Docs/README.md` and `elaina-rs/README.md` point documentation-system changes
  to this governance plan.
- Maintained Markdown local link check passed.
- `npm run check:release-gate` passed.
- Real-run result: not applicable; this was a documentation-only update.
- Remaining risk: the protocol is strict. Future updates must keep planning
  records concise so the process controls engineering risk without becoming
  ceremony.
