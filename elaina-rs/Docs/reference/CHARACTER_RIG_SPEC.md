# Character Rig & Avatar Asset Specification

This document is the single authoritative contract for 2.5D character avatars,
rigging metadata, expressions, soft-cloth deformation, lip-sync, and offline
Agent asset tooling across Elaina's desktop companion stage (`companion-stage`
D3D11/wgpu) and Visual Novel Theater (`Web/src/UI/Theater`).

## 1. Design Philosophy & Scope

1. **Dual-Stage Unified Multi-Character Contract**: One avatar asset format
   serves Desktop Companion (`elaina-companion-stage` native D3D11 + cross-platform
   fallback), VN Theater (`TheaterWindow`), and Wardrobe previews across any
   character under `Characters/<character_id>/`.
2. **Runtime Strong Contract (Zero Guessing)**: Production renderers never
   infer bone bindings, eye/hair/cloth semantics, hit zones, or L/R chirality
   from filename substrings. All semantics are explicit in `manifest.json`.
3. **Agent-First Offline Authoring**: Low-friction asset onboarding lives in
   offline tooling (`Tool/avatar/`): an automated migrator/importer infers a
   complete `manifest.json` from layered art packs, and a validator + diagnostic
   renderer lets Agents verify schema compliance, bone pivots, hit masks, and
   expression composites before shipping.
4. **Rust as Single Runtime Source of Truth**: Rust parses and validates
   `manifest.json` + `expressions.json` once and emits a normalized
   `ResolvedAvatarRig` for both native D3D11/wgpu and WebView Canvas rendering.
   WebView contains zero manifest guessing or duplicate classifier logic.
5. **Pluggable Rendering Backends**: Each avatar declares `backend`
   (`"layered_2d"` by default; `"cubism_moc3"` reserved for future native
   flagship models). Adding a new backend routes at the avatar boundary without
   breaking existing layered outfits.

## 2. Directory & File Architecture

```text
Characters/
  <character_id>/
    Persona/
      elaina.yaml
    Voice/
      voice.yaml
    World/...
    Settei/...
    Avatars/
      expressions.json           # Git-tracked: character-level mood/expression curves
      <avatar_id>/               # e.g. classic, bookstore, school_uniform
        manifest.json            # Git-tracked: unified strong-contract avatar manifest
        assets/                  # .gitignore + Hugging Face backup (binary assets only)
          preview.png            # Full composite preview for Wardrobe UI
          layers/*.png           # Cropped RGBA layer sprites
          mouth/*.png            # Optional 8-state mouth variant sprites
          eye/*.png              # Optional mood eye variant sprites
```

### Ownership & Git/HF Boundary

- **Tracked in Git**: `Avatars/expressions.json` and `Avatars/<avatar_id>/manifest.json`
  (compact UTF-8 JSON containing lore, voice overrides, hit zones, skeleton,
  layer metadata, deformer config, and variant paths).
- **Gitignored & HF-Backed**: `Avatars/<avatar_id>/assets/**` (PNG sprites,
  previews, and future `.moc3`/texture atlases).
- **Retired Legacy Artifacts**: `Clothing/wardrobe.yaml`, per-outfit
  `skin_lore.yaml`, fake `Clothing/<name>/<name>.psd` identifiers, and
  `*_cache_v3/model_layout.json` are superseded by auto-discovered
  `Avatars/<avatar_id>/manifest.json` sorted by `order` (ascending) then `id`.

## 3. Coordinate System & Chirality Convention

- **Canvas Space**: Origin `(0, 0)` at top-left, `+X` right, `+Y` down, pixel
  units within `[0, canvas.width] x [0, canvas.height]`.
- **Canonical Left / Right (`side`)**: Strictly **character perspective**
  (anatomical left/right):
  - `"left"`: character's own left side (viewer's **right**, larger `x` in
    front-facing standing art).
  - `"right"`: character's own right side (viewer's **left**, smaller `x` in
    front-facing standing art).
  - `"center"`: midline/unpaired parts (`face`, `nose`, `mouth`, `torso`,
    `skirt`, `cloak`, etc.).
- Upstream art packs exported with `viewer_left_is_l` MUST be normalized to
  character perspective by the offline importer before writing `manifest.json`.

## 4. `manifest.json` Contract

Machine-readable JSON Schema:
[`Tool/avatar/schema/avatar_manifest.schema.json`](../../../Tool/avatar/schema/avatar_manifest.schema.json).

### 4.1 Top-Level Fields

| Field | Type | Required | Description |
| :--- | :--- | :--- | :--- |
| `id` | `string` | Yes | Stable ASCII slug matching directory name (e.g. `"classic"`). |
| `name` | `string` | Yes | English identifier (e.g. `"Classic"`). |
| `display_name` | `string` | Yes | Localized display name (e.g. `"经典"`). |
| `order` | `integer` | Yes | Wardrobe display sort priority (lower appears first). |
| `backend` | `"layered_2d"` \| `"cubism_moc3"` | Yes | Renderer backend selector. |
| `lore` | `object` | Yes | `{ summary, prompt, description, scope: string[] }`. |
| `voice` | `object` | Yes | `{ default_mood, speed, style_weight, rhythm_variation?, voice_variation?, pause_variation?, groups: Record<string, string[]> }`. |
| `hit_zones` | `array` | Yes | Interactive reaction definitions (`id`, `name`, `rect?`, `reaction_type`, `dialogue_keys?`). |
| `expression_overrides` | `object` | Yes | Optional per-avatar overrides keyed by mood name. |
| `canvas` | `object` | Yes | `{ width: integer, height: integer }` full reference canvas size. |
| `preview` | `string` | Yes | Relative path to composite preview (e.g. `"assets/preview.png"`). |
| `rig` | `object` | Yes (for `layered_2d`) | Explicit skeleton (`bones`) and ordered `layers`. |
| `variants` | `object` | Yes | Explicit `mouth`, `eye`, `blush`, `pose_groups`, and `toggles`. |

### 4.2 Universal Skeleton Tree (`rig.bones`)

`rig.bones` is a general parent-child DAG/tree evaluated via forward kinematics
(FK) from root to leaves. Every bone has:

```json
{
  "id": "shoulder_l",
  "parent": "torso",
  "pivot": [960.0, 710.0],
  "kind": "arm_left"
}
```

#### Standardized Humanoid Bone IDs (Phase 1 Core)

| Bone ID | Parent | `kind` | Purpose |
| :--- | :--- | :--- | :--- |
| `feet` | `null` | `"root"` | Ground contact pivot for whole-body sway. |
| `torso` | `"feet"` | `"torso"` | Upper-body breathing expansion and chest lift. |
| `waist` | `"torso"` | `"waist"` | Skirt and lower-cloak hip sway anchor. |
| `neck` | `"torso"` | `"neck"` | Unified head rotation pivot (zero head/neck detachment). |
| `head` | `"neck"` | `"head"` | Head parallax group (face, features, hair, headwear). |
| `shoulder_l` | `"torso"` | `"arm_left"` | Shared left-arm pivot; binds `arm_hand_l`, `sleeve_front_l`, and `sleeve_back_l` to one exact canvas point. |
| `shoulder_r` | `"torso"` | `"arm_right"` | Shared right-arm pivot; binds `arm_hand_r`, `sleeve_front_r`, and `sleeve_back_r` to one exact canvas point. |
| `elbow_l` *(opt)* | `"shoulder_l"` | `"forearm_left"` | Optional forearm/hand child bone when art splits elbow. |
| `elbow_r` *(opt)* | `"shoulder_r"` | `"forearm_right"` | Optional forearm/hand child bone when art splits elbow. |

Additional custom child bones (e.g. `hat_pendant`, `braid_l`, `prop_wand` with
`kind: "prop" | "accessory" | "custom"`) are valid in the schema and inherit
their parent bone's world transform automatically.

### 4.3 Explicit Layers (`rig.layers[]`)

Each layer declares every attribute needed by rendering, physics, and hit-mask
rasterization:

- `id`: unique layer identifier within the avatar.
- `filename`: relative path under the avatar directory (e.g. `"assets/layers/19_topwear_robe_front.png"`).
- `rect`: `[x, y, width, height]` trimmed canvas bounding box.
- `z_index`: integer draw order (ascending, back-to-front).
- `depth`: normalized parallax depth in `[0.0, 1.0]` (`0.0` nearest, `1.0` farthest).
- `visible`: default visibility boolean (`false` for artist blush overlays or inactive poses).
- `opacity`: `[0.0, 1.0]`.
- `blend_mode`: `"normal" | "multiply" | "screen"`.
- `role`: explicit semantic enum:
  `face`, `eyebrow`, `eyelash`, `eyewhite`, `iris`, `iris_highlight`, `nose`,
  `mouth`, `blush`, `ear`, `front_hair`, `back_hair`, `headwear`, `neck`,
  `torso`, `topwear`, `cloak`, `sleeve`, `arm`, `skirt`, `leg`, `footwear`,
  `prop`, `accessory`.
- `side`: `"left" | "right" | "center"`.
- `bone`: exact bone ID in `rig.bones`.
- `hit_zone`: `"head" | "cheek" | "chest" | "skirt" | "thigh" | "hand" | "foot" | "none"`.
- `deformer`: tagged union:
  - `{ "type": "none" }` — rigid quad transform.
  - `{ "type": "soft_strip", "channel": "hair_front" | "hair_back" | "skirt" | "cloak" | "sleeve" | "ribbon" | "headwear", "pin_top_v": 0.0..1.0, "sway_gain": number, "flutter_gain": number }` — partitioned soft-mesh vertex deformation. Vertices with `v <= pin_top_v` stay locked to the parent bone (e.g. shoulders/collar of a full-length cloak stay pinned while the waist-down hem flows cleanly).
  - `{ "type": "cage_mesh", "grid_cols": integer, "grid_rows": integer, "control_weights": [...] }` — reserved Phase 2 Agent-authored 2D cage deformer.

### 4.4 Variants (`variants`)

- `mouth`: optional map of canonical keys (`closed`, `a`, `i`, `u`, `e`, `o`,
  `smile`, `pout`) to relative PNG paths under `assets/`.
- `eye`: optional `{ "mode": "composite" | "iris_only", "presets": { "<mood_key>": { "left": "...", "right": "..." } } }`.
  - `"composite"`: swaps `role == "eyelash"` sprite at natural trimmed aspect
    ratio and hides `eyewhite`, `iris`, and `iris_highlight` (zero double-lash
    ghosting; suppresses blink squash on `"closed_smug"`).
  - `"iris_only"`: swaps `role == "iris"` texture only.
- `blush`: optional `{ "layer_id": "<id>", "max_opacity": 0.9 }` — drives an
  artist-drawn blush layer (`role: "blush"`) directly from `blush_intensity`;
  procedural cheek blush runs only when `variants.blush` is absent.
- `pose_groups`: optional `Record<string, string[]>` mapping pose name to
  visible layer IDs.
- `toggles`: optional `Record<string, { label: string, default_on: boolean, layer_ids: string[] }>`.

## 5. Character Expression Table (`Avatars/expressions.json`)

Each character ships `Characters/<character_id>/Avatars/expressions.json`
defining every mood preset (`Normal`, `Happy`, `Gentle`, `Proud`, `Smug`,
`Teasing`, `Deadpan`, `Angry`, `Annoyed`, `Sigh`, `Sad`, `Depressed`,
`Sulking`, `Surprised`, `Embarrassed`, `Confused`, `Curious`, `Excited`,
`Tired`) with:

- `brow_left_y`, `brow_right_y`, `brow_left_tilt`, `brow_right_tilt`
- `eye_left_open`, `eye_right_open`, `eye_variant`
- `mouth_smile`, `mouth_form_bias`
- `blush_target`, `manpu`, `hold_sec`

Per-avatar `expression_overrides` in `manifest.json` selectively override any
mood field for that outfit.

## 6. Low-Latency Lip-Sync Contract

1. **Authoritative Audio Channel**: Both `mouth_open` (`[0, 1]`) and
   `mouth_form` (`[-1, 1]`, driving `a/i/u/e/o` vowel selection) are carried
   all the way into `EmbeddedNativeStage` and `StageMotion`.
2. **Pre-Computed Native WAV Envelope Timeline**: For local TTS WAV outputs,
   `elaina-companion-stage::audio` extracts a 60 Hz `(open, form)` timeline
   directly from PCM16 audio and advances it against playback start time inside
   the native render loop (zero WebView2 per-frame IPC, zero double low-pass
   lag).
3. **Real-Time Web Audio Fallback**: For streaming/external audio without a
   local WAV path, WebView pushes `(mouth_open, mouth_form)` on `rAF` (60 Hz)
   with minimal Rust smoothing (`attack <= 14ms`, `release <= 28ms`).
4. **No Synthetic Text Preemption**: Synthetic text syllable fallback
   (`push_speech_text`) activates ONLY when no real audio playback is active or
   pending for the utterance.

## 7. Offline Agent Tooling

- `Tool/avatar/schema/avatar_manifest.schema.json`: JSON Schema for automated
  validation.
- `Tool/avatar/migrate_clothing_to_avatars.py`: Migrates legacy
  `Characters/<char>/Clothing/` outfits (and `expressions.yaml` / `wardrobe.yaml`)
  into `Characters/<char>/Avatars/` with auto-derived shared bone pivots,
  deformers, hit zones, and `expressions.json`.
- `Tool/avatar/validate_avatar.py`: Validates one or all avatars against the
  manifest schema, file integrity, chirality (`left.x > right.x` for paired front-facing
  parts), bone parent acyclicity, and optionally renders a diagnostic PNG sheet
  (skeleton pivots + 4 expressions) for Agent visual sign-off.
