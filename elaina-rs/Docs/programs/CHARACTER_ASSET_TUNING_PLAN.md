# Character Asset Tuning Log

**Status**: Active. A running record of character skin/voice parameter
adjustments that are content edits, not code changes. Each entry records what
was tuned and why, so small asset tweaks stay traceable without ad-hoc
planning documents.

**Date**: 2026-06-15

**Primary owner**: Character assets

## Scope

Low-risk parameter adjustments to character outfit definitions
(`Characters/**/skin_lore.yaml`): voice speed/style weight/rhythm/variation
values, skin prompt wording, and description text. No schema changes, no code
surfaces.

## Entries

### 2026-06-15 — 私服 voice parameters

Changed:

- `Characters/Elaina/Clothing/私服/skin_lore.yaml`
  - `speed`: 0.98 → 0.95 (slightly slower pacing)
  - `style_weight`: 0.95 → 1.0 (full style fidelity)
  - added `rhythm_variation: 0.4`, `voice_variation: 0.6`,
    `pause_variation: 0.9`

Reason: tune the casual 私服 outfit's voice for a more natural, expressive
delivery. The new variation parameters expand the prosody range that the TTS
runtime applies for this outfit.

Verified: parameter-only change consumed by the runtime voice profile loader;
no build or runtime gate applies to YAML voice fields.

Commit: `chore(character): tune 私服 voice parameters`

## Rollback/Follow-Up Risks

- Voice parameters are subjective; if the result regresses, revert the
  specific entry in this log and the YAML values.
- This log is append-only for past entries; new tunings add a new dated entry.
