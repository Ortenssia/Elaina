"""Strong-contract Avatar validator & Agent visual diagnostic renderer.

Validates:
- JSON Schema compliance against Tool/avatar/schema/avatar_manifest.schema.json
- All referenced files exist and are readable PNGs
- Bone DAG acyclicity, unique IDs, valid parent references, and all layer bones exist
- Chirality sanity checks (character-perspective left.x > right.x for paired eyes/brows/arms)
- Optional diagnostic PNG sheet (skeleton pivot overlay + 4-expression face strip)

Usage:
    uv run --no-project --python 3.11 --with jsonschema --with pillow python Tool/avatar/validate_avatar.py --all
"""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path
from typing import Any

from jsonschema import Draft202012Validator
from PIL import Image, ImageDraw

SCHEMA_PATH = Path(__file__).resolve().parent / "schema" / "avatar_manifest.schema.json"


def check_bone_dag(bones: list[dict[str, Any]]) -> list[str]:
    errors: list[str] = []
    by_id: dict[str, dict[str, Any]] = {}
    for b in bones:
        bid = b["id"]
        if bid in by_id:
            errors.append(f"Duplicate bone id: {bid}")
        by_id[bid] = b

    for bid, b in by_id.items():
        parent = b["parent"]
        if parent is not None and parent not in by_id:
            errors.append(f"Bone '{bid}' references missing parent '{parent}'")
            continue
        visited = {bid}
        cur = parent
        while cur is not None:
            if cur in visited:
                errors.append(f"Cycle detected in bone hierarchy involving '{bid}'")
                break
            visited.add(cur)
            cur = by_id.get(cur, {}).get("parent")
    return errors


def validate_one(avatar_dir: Path, validator: Draft202012Validator, strict: bool = False) -> tuple[list[str], list[str]]:
    errors: list[str] = []
    warnings: list[str] = []
    manifest_path = avatar_dir / "manifest.json"
    if not manifest_path.is_file():
        return [f"Missing manifest.json in {avatar_dir}"], []

    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    for err in sorted(validator.iter_errors(manifest), key=lambda e: list(e.path)):
        loc = ".".join(str(p) for p in err.path) or "<root>"
        errors.append(f"Schema error at {loc}: {err.message}")

    if errors:
        return errors, warnings

    if manifest["id"] != avatar_dir.name:
        errors.append(f"manifest.id '{manifest['id']}' != directory name '{avatar_dir.name}'")

    preview_path = avatar_dir / manifest["preview"]
    if not preview_path.is_file():
        errors.append(f"Missing preview file: {manifest['preview']}")

    bones = manifest["rig"]["bones"]
    errors.extend(check_bone_dag(bones))
    bone_ids = {b["id"] for b in bones}

    layers = manifest["rig"]["layers"]
    layer_ids: set[str] = set()
    has_face = False
    for layer in layers:
        lid = layer["id"]
        if lid in layer_ids:
            errors.append(f"Duplicate layer id: {lid}")
        layer_ids.add(lid)
        if layer["role"] == "face":
            has_face = True
        if layer["bone"] not in bone_ids:
            errors.append(f"Layer '{lid}' binds unknown bone '{layer['bone']}'")
        png_path = avatar_dir / layer["filename"]
        if not png_path.is_file():
            errors.append(f"Layer '{lid}' missing PNG: {layer['filename']}")

    if not has_face:
        warnings.append("No layer with role == 'face' found")

    # Spatial anatomical sanity checks against the face bounding box so misclassified garments
    # (e.g. a skirt/robe accidentally bound to 'head' or tagged 'ear') are rejected immediately.
    face_layer = next((item for item in layers if item["role"] == "face" and item["visible"]), None)
    if face_layer is not None:
        fx, fy, fw, fh = face_layer["rect"]
        facial_roles = {
            "eyebrow",
            "eyelash",
            "eyewhite",
            "iris",
            "iris_highlight",
            "nose",
            "mouth",
            "blush",
            "ear",
        }
        for layer in layers:
            if not layer["visible"] and layer["role"] != "blush":
                continue
            lid = layer["id"]
            role = layer["role"]
            bone = layer["bone"]
            lx, ly, lw, lh = layer["rect"]
            cx = lx + lw * 0.5
            cy = ly + lh * 0.5

            if role in facial_roles:
                if not (fx - fw * 0.9 <= cx <= fx + fw * 1.9 and fy - fh * 0.5 <= cy <= fy + fh * 1.4):
                    errors.append(
                        f"Spatial mismatch: facial layer '{lid}' (role='{role}') center=({cx:.0f},{cy:.0f}) "
                        f"lies outside face bounds ({fx:.0f},{fy:.0f},{fw:.0f}x{fh:.0f})"
                    )
                if lh > fh * 1.6:
                    errors.append(
                        f"Spatial mismatch: facial layer '{lid}' (role='{role}') height={lh:.0f} "
                        f"far exceeds face height={fh:.0f}"
                    )

            if bone == "head" and role not in ("back_hair", "front_hair", "headwear") and cy > fy + fh * 1.65:
                errors.append(
                    f"Spatial mismatch: head-bound layer '{lid}' (role='{role}') center_y={cy:.0f} "
                    f"lies well below face bottom ({fy + fh:.0f})"
                )

            if role in ("footwear", "leg") and cy < fy + fh:
                errors.append(
                    f"Spatial mismatch: lower-body layer '{lid}' (role='{role}') center_y={cy:.0f} "
                    f"lies above face bottom ({fy + fh:.0f})"
                )

            if role in ("skirt", "cloak") and bone in ("head", "neck"):
                errors.append(
                    f"Rig mismatch: garment layer '{lid}' (role='{role}') must not bind to '{bone}'"
                )

    # Chirality check: character-perspective left (viewer-right) must have larger center-X than right.
    for role in ("eyelash", "eyebrow", "iris", "arm"):
        lefts = [item for item in layers if item["role"] == role and item["side"] == "left" and item["visible"]]
        rights = [item for item in layers if item["role"] == role and item["side"] == "right" and item["visible"]]
        if lefts and rights:
            lx = sum(item["rect"][0] + item["rect"][2] * 0.5 for item in lefts) / len(lefts)
            rx = sum(item["rect"][0] + item["rect"][2] * 0.5 for item in rights) / len(rights)
            if lx <= rx:
                msg = f"Chirality mismatch for role '{role}': left_cx={lx:.1f} <= right_cx={rx:.1f} (expected viewer-right left > right)"
                if strict:
                    errors.append(msg)
                else:
                    warnings.append(msg)

    # Variant integrity
    variants = manifest["variants"]
    mouth = variants.get("mouth")
    if mouth:
        for k, rel in mouth.items():
            if not (avatar_dir / rel).is_file():
                errors.append(f"Missing mouth variant '{k}': {rel}")
    eye = variants.get("eye")
    if eye:
        for preset, pair in eye["presets"].items():
            for side in ("left", "right"):
                if not (avatar_dir / pair[side]).is_file():
                    errors.append(f"Missing eye variant '{preset}.{side}': {pair[side]}")
    blush = variants.get("blush")
    if blush and blush["layer_id"] not in layer_ids:
        errors.append(f"variants.blush.layer_id '{blush['layer_id']}' not found in rig.layers")

    return errors, warnings


def render_diagnostic_sheet(avatar_dir: Path, out_path: Path) -> None:
    """Render an Agent-inspectable diagnostic PNG: skeleton pivot overlay + 4 expression crops."""
    manifest = json.loads((avatar_dir / "manifest.json").read_text(encoding="utf-8"))
    cw, ch = manifest["canvas"]["width"], manifest["canvas"]["height"]
    layers = sorted(manifest["rig"]["layers"], key=lambda item: item["z_index"])
    bones = {b["id"]: b for b in manifest["rig"]["bones"]}
    variants = manifest["variants"]

    def compose(eye_preset: str | None = None, mouth_key: str | None = None, blush_alpha: float = 0.0) -> Image.Image:
        canvas = Image.new("RGBA", (cw, ch), (245, 240, 245, 255))
        eye_cfg = variants.get("eye")
        has_composite_eye = (
            eye_preset is not None
            and eye_cfg is not None
            and eye_cfg.get("mode") == "composite"
            and eye_preset in eye_cfg.get("presets", {})
        )
        blush_cfg = variants.get("blush")
        blush_id = blush_cfg["layer_id"] if blush_cfg else None

        for layer in layers:
            role = layer["role"]
            lid = layer["id"]
            if lid == blush_id:
                if blush_alpha <= 0.01:
                    continue
                im = Image.open(avatar_dir / layer["filename"]).convert("RGBA")
                r, g, b, a = im.split()
                a = a.point(lambda px: int(px * blush_alpha))
                im = Image.merge("RGBA", (r, g, b, a))
                canvas.alpha_composite(im, (int(layer["rect"][0]), int(layer["rect"][1])))
                continue
            if not layer["visible"]:
                continue
            if has_composite_eye and role in ("eyewhite", "iris", "iris_highlight"):
                continue
            if has_composite_eye and role == "eyelash" and layer["side"] in ("left", "right"):
                v_rel = eye_cfg["presets"][eye_preset][layer["side"]]
                vim = Image.open(avatar_dir / v_rel).convert("RGBA")
                cx = int(layer["rect"][0] + layer["rect"][2] * 0.5)
                cy = int(layer["rect"][1] + layer["rect"][3] * 0.5)
                canvas.alpha_composite(vim, (cx - vim.width // 2, cy - vim.height // 2))
                continue
            if mouth_key and role == "mouth" and variants.get("mouth") and mouth_key in variants["mouth"]:
                mim = Image.open(avatar_dir / variants["mouth"][mouth_key]).convert("RGBA")
                cx = int(layer["rect"][0] + layer["rect"][2] * 0.5)
                cy = int(layer["rect"][1] + layer["rect"][3] * 0.5)
                canvas.alpha_composite(mim, (cx - mim.width // 2, cy - mim.height // 2))
                continue
            im = Image.open(avatar_dir / layer["filename"]).convert("RGBA")
            canvas.alpha_composite(im, (int(layer["rect"][0]), int(layer["rect"][1])))
        return canvas

    # Left panel: full body + skeleton bone pivots
    full = compose()
    draw = ImageDraw.Draw(full)
    for b in bones.values():
        px, py = b["pivot"]
        if b["parent"] and b["parent"] in bones:
            ppx, ppy = bones[b["parent"]]["pivot"]
            draw.line([(ppx, ppy), (px, py)], fill=(255, 60, 120, 255), width=6)
        r = 16
        draw.ellipse([(px - r, py - r), (px + r, py + r)], fill=(20, 210, 140, 255), outline=(10, 10, 10, 255), width=4)
    panel_h = 720
    panel_w = max(240, int(cw * (panel_h / ch)))
    full_small = full.resize((panel_w, panel_h), Image.Resampling.LANCZOS)

    # Right 2x2 grid: 4 expression face crops
    face = next((item for item in layers if item["role"] == "face"), None)
    if face:
        fx, fy, fw, fh = face["rect"]
        pad_x, pad_y = int(fw * 0.45), int(fh * 0.40)
        box = (
            max(0, int(fx - pad_x)),
            max(0, int(fy - pad_y)),
            min(cw, int(fx + fw + pad_x)),
            min(ch, int(fy + fh + pad_y)),
        )
    else:
        box = (0, 0, cw, ch // 2)

    cell = 360
    sheet = Image.new("RGBA", (panel_w + cell * 2, panel_h), (240, 236, 242, 255))
    sheet.paste(full_small, (0, 0))
    combos = [
        ("normal", None, None, 0.0),
        ("jitome+pout", "jitome", "pout", 0.0),
        ("starry+a+blush", "starry", "a", 0.75),
        ("closed_smug+smile", "closed_smug", "smile", 0.45),
    ]
    sdraw = ImageDraw.Draw(sheet)
    for idx, (label, ev, mv, ba) in enumerate(combos):
        crop = compose(ev, mv, ba).crop(box).resize((cell, cell), Image.Resampling.LANCZOS)
        gx = panel_w + (idx % 2) * cell
        gy = (idx // 2) * cell
        sheet.paste(crop, (gx, gy))
        sdraw.rectangle([(gx, gy), (gx + 170, gy + 24)], fill=(25, 22, 34, 210))
        sdraw.text((gx + 8, gy + 5), label, fill=(255, 255, 255, 255))

    out_path.parent.mkdir(parents=True, exist_ok=True)
    sheet.save(out_path)


def main() -> None:
    parser = argparse.ArgumentParser(description="Validate Avatar manifests and optionally render diagnostics.")
    parser.add_argument("--avatars-dir", type=Path, default=Path("Characters/Elaina/Avatars"))
    parser.add_argument("--avatar", type=str, default=None, help="Single avatar id to validate")
    parser.add_argument("--all", action="store_true", help="Validate all avatars under --avatars-dir")
    parser.add_argument("--strict", action="store_true", help="Treat warnings (e.g. chirality) as errors")
    parser.add_argument("--diagnostic-out", type=Path, default=None, help="Write diagnostic PNG for --avatar")
    args = parser.parse_args()

    schema = json.loads(SCHEMA_PATH.read_text(encoding="utf-8"))
    validator = Draft202012Validator(schema)

    targets: list[Path] = []
    if args.avatar:
        targets.append(args.avatars_dir / args.avatar)
    elif args.all:
        targets = sorted(p for p in args.avatars_dir.iterdir() if p.is_dir())
    else:
        parser.error("Specify --all or --avatar <id>")

    # Also validate character-level expressions.json if present
    expr_path = args.avatars_dir / "expressions.json"
    if not expr_path.is_file():
        print(f"ERROR: missing {expr_path}")
        sys.exit(1)
    expr_doc = json.loads(expr_path.read_text(encoding="utf-8"))
    if "Normal" not in expr_doc.get("expressions", {}):
        print(f"ERROR: invalid {expr_path}")
        sys.exit(1)

    total_errors = 0
    for target in targets:
        errs, warns = validate_one(target, validator, strict=args.strict)
        status = "PASS" if not errs else "FAIL"
        print(f"[{status}] {target.name}: {len(errs)} errors, {len(warns)} warnings")
        for w in warns:
            print(f"  WARN: {w}")
        for e in errs:
            print(f"  ERR:  {e}")
        total_errors += len(errs)

    if args.diagnostic_out and args.avatar and total_errors == 0:
        render_diagnostic_sheet(args.avatars_dir / args.avatar, args.diagnostic_out)
        print(f"Diagnostic sheet saved: {args.diagnostic_out}")

    sys.exit(1 if total_errors else 0)


if __name__ == "__main__":
    main()
