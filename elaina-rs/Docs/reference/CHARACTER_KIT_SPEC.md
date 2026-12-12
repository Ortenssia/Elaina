# Character Identity Kit Specification

> Upstream asset contract for Grimoire Atelier (`Workshop/`) illustration generation.
> Downstream rigged avatar package contract: [CHARACTER_RIG_SPEC.md](CHARACTER_RIG_SPEC.md).

## 1. Design Philosophy

A **Character Identity Kit** (`<id>.elaina-kit.zip`) captures the **immutable visual identity** of a character (face, hair color, eye color, body frame, reference anchors) plus **optional composable styling modules** (hairstyles, outfits, accessories, presets) so image generators produce consistent, Live2D-ready character illustrations across outfits without identity drift.

Principles:
1. **Single source of truth**: One `kit.json` manifest at archive root (or inside a single top-level folder) + flat or grouped images under `references/`. No duplicate reference manifests, no scattered numbered `.txt` files, no version tag fields.
2. **Character-agnostic**: Never hardcode character-specific concepts (e.g., witch hat, brooch, ahoge) into top-level schema keys. Express optional signature items as generic `modules.accessories[]` entries.
3. **Explicit reference roles & priority**: Every reference image declares a semantic `role` (`identity_face`, `identity_body`, `identity_hair`, `canon_detail`, `style`, `palette`), `default_enabled`, and a concise `instruction` injected immediately before the image in multimodal API requests so style references never overwrite facial identity.
4. **Separation of identity vs. pipeline**: Live2D standing-pose framing, white-background matting, and layer-splitting workflows belong to Grimoire Atelier's pipeline settings, not to a character's identity definition.

## 2. Package Layout

```text
<id>.elaina-kit.zip
├── kit.json                    # Validated against Tool/avatar/schema/character_kit.schema.json
└── references/
    ├── face_anchor.png
    ├── fullbody_anchor.png
    ├── hair_anchor.png
    ├── detail_prop.webp
    └── style_sheet.png
```

## 3. `kit.json` Structure

- `id` (`^[a-z0-9][a-z0-9_-]*$`): Stable ASCII identifier (e.g., `elaina`).
- `display_name`: Human-readable character name.
- `series` (optional): Source series or universe label.
- `identity`:
  - `prompt_zh` (required), `prompt_en` (optional): Core identity description (hair color, eye color, facial proportions, body frame, temperament, reference priority rule).
  - `negative` (optional): Character-specific negative constraints (e.g., wrong eye/hair hue, model-tall proportions, wrong emblem geometry).
  - `editable_traits` (optional): Traits allowed to vary freely per generation (`hairstyle`, `outfit`, `accessories`, `pose`, `expression`).
  - `proportions_hint` (optional): Drawing proportion target (e.g., `6–6.5 heads`).
- `references[]`:
  - `id`: Unique ASCII slug.
  - `file`: Relative path under `references/` (`.png`, `.jpg`, `.jpeg`, `.webp`).
  - `label`: Display label shown in Grimoire Atelier.
  - `role`:
    - `identity_face`: Primary facial identity anchor (highest priority for face/eyes/jawline).
    - `identity_body`: Full-body frame & silhouette anchor.
    - `identity_hair`: Default hairstyle structure anchor.
    - `canon_detail`: Specific emblem/prop/costume geometry anchor.
    - `style`: Fabric/color/aesthetic style reference (explicitly prohibited from altering face).
    - `palette`: Color palette swatch sheet.
  - `default_enabled`: Whether checked automatically upon kit import.
  - `instruction`: Explicit prompt annotation sent right before this image in multimodal calls.
- `modules`:
  - `hairstyles[]`: `{ id, label, prompt, default?, linked_refs? }`
  - `outfits[]`: `{ id, label, prompt, default?, linked_refs? }`
  - `accessories[]`: `{ id, label, prompt, default_enabled, linked_refs? }`
  - When a user selects a hairstyle, outfit, or toggles on an accessory with `linked_refs`, Grimoire Atelier automatically enables the referenced detail/style images.
- `presets[]` (optional): Ready-to-use recipes referencing `{ hairstyle_id, outfit_id, accessory_ids, reference_ids, custom_prompt?, use_live2d_framing? }`.

## 4. Prompt Composition Order

Grimoire Atelier assembles the final generation prompt in deterministic order:
1. Per-image role & instruction annotations interleaved directly ahead of each attached reference image;
2. `identity.prompt_zh` (or `prompt_en`);
3. Selected `hairstyle.prompt` (or custom hairstyle note);
4. Selected `outfit.prompt` (or custom outfit note);
5. Each enabled `accessory.prompt`;
6. User custom extra notes;
7. Live2D standing-pose & clean-background framing suffix (when toggled on in Atelier);
8. `identity.negative`.

## 5. Validation & Legacy Conversion Tooling

```sh
# Convert a legacy multi-txt character kit into canonical <id>.elaina-kit.zip and validate it
python Tool/avatar/convert_character_kit.py input.zip -o output.elaina-kit.zip

# Validate an existing canonical kit
python Tool/avatar/convert_character_kit.py --validate output.elaina-kit.zip
```
