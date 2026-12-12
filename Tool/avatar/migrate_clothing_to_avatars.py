"""Offline migrator: converts legacy Characters/<char>/Clothing/ into strong-contract
Characters/<char>/Avatars/ packages per elaina-rs/Docs/reference/CHARACTER_RIG_SPEC.md.

Usage:
    uv run --no-project --python 3.11 --with pyyaml python Tool/avatar/migrate_clothing_to_avatars.py
"""

from __future__ import annotations

import argparse
import json
import re
import shutil
from pathlib import Path
from typing import Any

import yaml

# Canonical character-level expression curves matching existing MotionController / StageMotion tuning.
DEFAULT_EXPRESSIONS: dict[str, dict[str, Any]] = {
    "Normal": {
        "brow_left_y": 0.0,
        "brow_right_y": 0.0,
        "brow_left_tilt": 0.0,
        "brow_right_tilt": 0.0,
        "eye_left_open": 1.0,
        "eye_right_open": 1.0,
        "eye_variant": "normal",
        "mouth_smile": 0.18,
        "mouth_form_bias": 0.0,
        "blush_target": 0.0,
        "manpu": "none",
        "hold_sec": 0.0,
    },
    "Happy": {
        "brow_left_y": -0.022,
        "brow_right_y": -0.022,
        "brow_left_tilt": 0.0,
        "brow_right_tilt": 0.0,
        "eye_left_open": 0.94,
        "eye_right_open": 0.94,
        "eye_variant": "normal",
        "mouth_smile": 0.84,
        "mouth_form_bias": 0.24,
        "blush_target": 0.30,
        "manpu": "none",
        "hold_sec": 20.0,
    },
    "Gentle": {
        "brow_left_y": -0.014,
        "brow_right_y": -0.014,
        "brow_left_tilt": 0.0,
        "brow_right_tilt": 0.0,
        "eye_left_open": 0.92,
        "eye_right_open": 0.92,
        "eye_variant": "normal",
        "mouth_smile": 0.78,
        "mouth_form_bias": 0.16,
        "blush_target": 0.30,
        "manpu": "none",
        "hold_sec": 20.0,
    },
    "Proud": {
        "brow_left_y": -0.024,
        "brow_right_y": -0.006,
        "brow_left_tilt": -0.095,
        "brow_right_tilt": 0.0,
        "eye_left_open": 0.90,
        "eye_right_open": 1.0,
        "eye_variant": "normal",
        "mouth_smile": 0.74,
        "mouth_form_bias": 0.18,
        "blush_target": 0.0,
        "manpu": "sparkle",
        "hold_sec": 25.0,
    },
    "Smug": {
        "brow_left_y": -0.028,
        "brow_right_y": 0.008,
        "brow_left_tilt": -0.115,
        "brow_right_tilt": 0.0,
        "eye_left_open": 0.82,
        "eye_right_open": 0.86,
        "eye_variant": "closed_smug",
        "mouth_smile": 0.78,
        "mouth_form_bias": 0.28,
        "blush_target": 0.0,
        "manpu": "sparkle",
        "hold_sec": 25.0,
    },
    "Teasing": {
        "brow_left_y": -0.026,
        "brow_right_y": 0.006,
        "brow_left_tilt": -0.105,
        "brow_right_tilt": 0.0,
        "eye_left_open": 0.84,
        "eye_right_open": 1.0,
        "eye_variant": "normal",
        "mouth_smile": 0.76,
        "mouth_form_bias": 0.22,
        "blush_target": 0.30,
        "manpu": "none",
        "hold_sec": 25.0,
    },
    "Deadpan": {
        "brow_left_y": 0.010,
        "brow_right_y": 0.010,
        "brow_left_tilt": 0.032,
        "brow_right_tilt": -0.032,
        "eye_left_open": 0.64,
        "eye_right_open": 0.64,
        "eye_variant": "jitome",
        "mouth_smile": -0.32,
        "mouth_form_bias": 0.08,
        "blush_target": 0.0,
        "manpu": "dark_lines",
        "hold_sec": 30.0,
    },
    "Angry": {
        "brow_left_y": 0.018,
        "brow_right_y": 0.018,
        "brow_left_tilt": 0.145,
        "brow_right_tilt": -0.145,
        "eye_left_open": 0.88,
        "eye_right_open": 0.88,
        "eye_variant": "normal",
        "mouth_smile": -0.72,
        "mouth_form_bias": 0.0,
        "blush_target": 0.0,
        "manpu": "anger_vein",
        "hold_sec": 20.0,
    },
    "Annoyed": {
        "brow_left_y": 0.014,
        "brow_right_y": 0.014,
        "brow_left_tilt": 0.095,
        "brow_right_tilt": -0.095,
        "eye_left_open": 0.68,
        "eye_right_open": 0.68,
        "eye_variant": "jitome",
        "mouth_smile": -0.52,
        "mouth_form_bias": 0.0,
        "blush_target": 0.0,
        "manpu": "sweat_drop",
        "hold_sec": 30.0,
    },
    "Sigh": {
        "brow_left_y": -0.010,
        "brow_right_y": -0.010,
        "brow_left_tilt": -0.075,
        "brow_right_tilt": 0.075,
        "eye_left_open": 0.58,
        "eye_right_open": 0.58,
        "eye_variant": "normal",
        "mouth_smile": -0.25,
        "mouth_form_bias": -0.24,
        "blush_target": 0.0,
        "manpu": "sweat_drop",
        "hold_sec": 20.0,
    },
    "Sad": {
        "brow_left_y": -0.014,
        "brow_right_y": -0.014,
        "brow_left_tilt": -0.115,
        "brow_right_tilt": 0.115,
        "eye_left_open": 0.86,
        "eye_right_open": 0.86,
        "eye_variant": "normal",
        "mouth_smile": -0.58,
        "mouth_form_bias": -0.16,
        "blush_target": 0.0,
        "manpu": "none",
        "hold_sec": 20.0,
    },
    "Depressed": {
        "brow_left_y": 0.012,
        "brow_right_y": 0.012,
        "brow_left_tilt": 0.0,
        "brow_right_tilt": 0.0,
        "eye_left_open": 0.76,
        "eye_right_open": 0.76,
        "eye_variant": "normal",
        "mouth_smile": -0.62,
        "mouth_form_bias": 0.0,
        "blush_target": 0.0,
        "manpu": "dark_lines",
        "hold_sec": 20.0,
    },
    "Sulking": {
        "brow_left_y": 0.012,
        "brow_right_y": 0.012,
        "brow_left_tilt": 0.0,
        "brow_right_tilt": 0.0,
        "eye_left_open": 0.78,
        "eye_right_open": 0.78,
        "eye_variant": "jitome",
        "mouth_smile": -0.56,
        "mouth_form_bias": -0.30,
        "blush_target": 0.0,
        "manpu": "dark_lines",
        "hold_sec": 20.0,
    },
    "Surprised": {
        "brow_left_y": -0.036,
        "brow_right_y": -0.036,
        "brow_left_tilt": 0.0,
        "brow_right_tilt": 0.0,
        "eye_left_open": 1.06,
        "eye_right_open": 1.06,
        "eye_variant": "normal",
        "mouth_smile": -0.05,
        "mouth_form_bias": -0.48,
        "blush_target": 0.0,
        "manpu": "none",
        "hold_sec": 20.0,
    },
    "Embarrassed": {
        "brow_left_y": -0.012,
        "brow_right_y": -0.012,
        "brow_left_tilt": -0.110,
        "brow_right_tilt": 0.110,
        "eye_left_open": 0.88,
        "eye_right_open": 0.88,
        "eye_variant": "avert",
        "mouth_smile": -0.18,
        "mouth_form_bias": 0.0,
        "blush_target": 0.75,
        "manpu": "sweat_drop",
        "hold_sec": 35.0,
    },
    "Confused": {
        "brow_left_y": -0.024,
        "brow_right_y": 0.008,
        "brow_left_tilt": -0.090,
        "brow_right_tilt": 0.0,
        "eye_left_open": 0.98,
        "eye_right_open": 0.86,
        "eye_variant": "normal",
        "mouth_smile": -0.18,
        "mouth_form_bias": 0.0,
        "blush_target": 0.0,
        "manpu": "none",
        "hold_sec": 20.0,
    },
    "Curious": {
        "brow_left_y": -0.026,
        "brow_right_y": -0.016,
        "brow_left_tilt": 0.0,
        "brow_right_tilt": 0.0,
        "eye_left_open": 1.05,
        "eye_right_open": 1.05,
        "eye_variant": "starry",
        "mouth_smile": 0.20,
        "mouth_form_bias": -0.22,
        "blush_target": 0.0,
        "manpu": "sparkle",
        "hold_sec": 20.0,
    },
    "Excited": {
        "brow_left_y": -0.030,
        "brow_right_y": -0.030,
        "brow_left_tilt": 0.0,
        "brow_right_tilt": 0.0,
        "eye_left_open": 1.06,
        "eye_right_open": 1.06,
        "eye_variant": "starry",
        "mouth_smile": 0.86,
        "mouth_form_bias": 0.26,
        "blush_target": 0.0,
        "manpu": "sparkle",
        "hold_sec": 20.0,
    },
    "Tired": {
        "brow_left_y": 0.012,
        "brow_right_y": 0.012,
        "brow_left_tilt": 0.0,
        "brow_right_tilt": 0.0,
        "eye_left_open": 0.74,
        "eye_right_open": 0.74,
        "eye_variant": "normal",
        "mouth_smile": -0.22,
        "mouth_form_bias": 0.0,
        "blush_target": 0.0,
        "manpu": "none",
        "hold_sec": 20.0,
    },
}


def slugify_layer_id(raw: str, seen: set[str]) -> str:
    cleaned = re.sub(r"[^a-z0-9_-]+", "_", raw.strip().lower()).strip("_")
    if not cleaned:
        cleaned = "layer"
    candidate = cleaned
    n = 2
    while candidate in seen:
        candidate = f"{cleaned}_{n}"
        n += 1
    seen.add(candidate)
    return candidate


def detect_side(name: str) -> str:
    low = name.strip().lower()
    if low.endswith("-l") or low.endswith("_l") or "左" in low:
        return "left"
    if low.endswith("-r") or low.endswith("_r") or "右" in low:
        return "right"
    return "center"


def classify_legacy_layer(name: str, rect: list[float], canvas_h: int) -> tuple[str, str, str, dict[str, Any]]:
    """Offline one-time semantic derivation: returns (role, bone, hit_zone, deformer)."""
    low = name.strip().lower()
    side = detect_side(low)
    _, _, _, lh = rect

    # 1. Facial features & head
    if low == "face" or low == "脸":
        return "face", "head", "cheek", {"type": "none"}
    if "eyebrow" in low or "眉" in low:
        return "eyebrow", "head", "head", {"type": "none"}
    if "eyelash" in low or "睫" in low:
        return "eyelash", "head", "cheek", {"type": "none"}
    if "eyewhite" in low or "眼白" in low:
        return "eyewhite", "head", "cheek", {"type": "none"}
    if "highlight" in low and ("iris" in low or "irides" in low):
        return "iris_highlight", "head", "cheek", {"type": "none"}
    if "irides" in low or "iris" in low or "瞳" in low:
        return "iris", "head", "cheek", {"type": "none"}
    if "mouth" in low or "嘴" in low:
        return "mouth", "head", "cheek", {"type": "none"}
    if "nose" in low or "鼻" in low:
        return "nose", "head", "cheek", {"type": "none"}
    if "blush" in low or "cheek" in low or "颊" in low:
        return "blush", "head", "cheek", {"type": "none"}
    if "eyewear" in low or "glass" in low or "镜" in low:
        return "accessory", "head", "cheek", {"type": "none"}
    if "earwear" in low or "earring" in low or "耳饰" in low or "耳环" in low:
        return (
            "accessory",
            "head",
            "cheek",
            {
                "type": "soft_strip",
                "channel": "ribbon",
                "pin_top_v": 0.15,
                "sway_gain": 0.65,
                "flutter_gain": 0.50,
            },
        )
    if re.search(r"(?:^|[^a-z])ears?(?:$|[^a-z])", low) or "耳" in low:
        return "ear", "head", "cheek", {"type": "none"}

    # 2. Hair & headwear
    if "hat" in low or "headwear" in low or "帽" in low:
        deformer = {
            "type": "soft_strip",
            "channel": "ribbon" if "ribbon" in low or "pendant" in low else "headwear",
            "pin_top_v": 0.15 if "ribbon" in low or "pendant" in low else 0.55,
            "sway_gain": 1.0 if "ribbon" in low or "pendant" in low else 0.55,
            "flutter_gain": 0.9 if "ribbon" in low or "pendant" in low else 0.25,
        }
        return "headwear", "head", "head", deformer
    if "front hair" in low or "fronthair" in low or "前发" in low:
        is_ribbon = "bow" in low or "ribbon" in low
        return (
            "front_hair",
            "head",
            "head",
            {
                "type": "soft_strip",
                "channel": "ribbon" if is_ribbon else "hair_front",
                "pin_top_v": 0.08,
                "sway_gain": 1.10,
                "flutter_gain": 0.65,
            },
        )
    if "hair" in low or "发" in low or "髪" in low:
        return (
            "back_hair",
            "head",
            "head",
            {
                "type": "soft_strip",
                "channel": "hair_back",
                "pin_top_v": 0.10,
                "sway_gain": 1.25,
                "flutter_gain": 0.85,
            },
        )

    # 3. Arms & sleeves -> shared shoulder_l / shoulder_r bone!
    if "sleeve" in low:
        bone = "shoulder_l" if side == "left" else ("shoulder_r" if side == "right" else "torso")
        return (
            "sleeve",
            bone,
            "hand",
            {
                "type": "soft_strip",
                "channel": "sleeve",
                "pin_top_v": 0.35 if "front" in low else 0.15,
                "sway_gain": 0.45,
                "flutter_gain": 0.35,
            },
        )
    if "handwear" in low or "arm" in low or "hand" in low or "手" in low:
        bone = "shoulder_l" if side == "left" else ("shoulder_r" if side == "right" else "torso")
        return "arm", bone, "hand", {"type": "none"}

    # 4. Cloak / robe (full-length flowing coat vs chest topwear)
    if "robe" in low or "cloak" in low or "cape" in low:
        is_back = "back" in low or "lining" in low
        return (
            "cloak",
            "torso",
            "chest",
            {
                "type": "soft_strip",
                "channel": "cloak",
                "pin_top_v": 0.12 if is_back else 0.34,
                "sway_gain": 1.05 if is_back else 0.90,
                "flutter_gain": 0.95 if is_back else 0.80,
            },
        )

    # 5. Lower body & clothing
    if "footwear" in low or "boot" in low or "shoe" in low or "鞋" in low or "脚" in low:
        return "footwear", "feet", "foot", {"type": "none"}
    if "legwear" in low or "leg" in low or "thigh" in low or "腿" in low or "袜" in low:
        return "leg", "feet", "thigh", {"type": "none"}
    if "bottomwear" in low or "skirt" in low or "裙" in low:
        return (
            "skirt",
            "waist",
            "skirt",
            {
                "type": "soft_strip",
                "channel": "skirt",
                "pin_top_v": 0.10,
                "sway_gain": 0.85,
                "flutter_gain": 0.65,
            },
        )
    if "neckwear" in low or "scarf" in low or "choker" in low or "围巾" in low or "领带" in low:
        return "accessory", "torso", "chest", {"type": "none"}
    if "neck" in low or "脖" in low or "颈" in low:
        return "neck", "torso", "chest", {"type": "none"}
    if "objects" in low or "prop" in low or "物" in low:
        return "prop", "torso", "hand", {"type": "none"}
    if "ribbon" in low or "bow" in low:
        return (
            "accessory",
            "torso",
            "chest",
            {
                "type": "soft_strip",
                "channel": "ribbon",
                "pin_top_v": 0.15,
                "sway_gain": 0.75,
                "flutter_gain": 0.70,
            },
        )
    if "brooch" in low or "badge" in low:
        return "accessory", "torso", "chest", {"type": "none"}
    if "topwear" in low or "shirt" in low or "collar" in low or "衣" in low:
        # Tall coat-like topwear (>48% canvas height) gets subtle lower-hem cloak flow
        if lh > canvas_h * 0.48:
            return (
                "cloak",
                "torso",
                "chest",
                {
                    "type": "soft_strip",
                    "channel": "cloak",
                    "pin_top_v": 0.42,
                    "sway_gain": 0.72,
                    "flutter_gain": 0.60,
                },
            )
        return "topwear", "torso", "chest", {"type": "none"}
    if "torso" in low or "body" in low or "身体" in low:
        return "torso", "torso", "chest", {"type": "none"}

    return "accessory", "torso", "none", {"type": "none"}


def compute_skeleton_bones(layers: list[dict[str, Any]], canvas_w: int, canvas_h: int) -> list[dict[str, Any]]:
    visible = [item for item in layers if item["visible"]]
    if not visible:
        visible = layers

    min_x = min(item["rect"][0] for item in visible)
    min_y = min(item["rect"][1] for item in visible)
    max_x = max(item["rect"][0] + item["rect"][2] for item in visible)
    max_y = max(item["rect"][1] + item["rect"][3] for item in visible)
    cx = (min_x + max_x) * 0.5
    ch = max(1.0, max_y - min_y)

    face = next((item for item in visible if item["role"] == "face"), None)
    if face:
        fx, fy, fw, fh = face["rect"]
        neck_pivot = [round(fx + fw * 0.5, 2), round(fy + fh * 0.96, 2)]
    else:
        fx, fy, fw, fh = cx - canvas_w * 0.08, min_y + ch * 0.1, canvas_w * 0.16, ch * 0.14
        neck_pivot = [round(cx, 2), round(min_y + ch * 0.24, 2)]

    torso_layer = next(
        (item for item in visible if item["role"] in ("torso", "topwear", "cloak")),
        None,
    )
    if torso_layer:
        tx, ty, tw, th = torso_layer["rect"]
        torso_pivot = [round(tx + tw * 0.5, 2), round(ty + th * 0.35, 2)]
    else:
        torso_pivot = [round(cx, 2), round(min_y + ch * 0.36, 2)]

    skirt_layer = next((item for item in visible if item["role"] == "skirt"), None)
    if skirt_layer:
        sx, sy, sw, sh = skirt_layer["rect"]
        waist_pivot = [round(sx + sw * 0.5, 2), round(sy + sh * 0.08, 2)]
    else:
        waist_pivot = [round(cx, 2), round(min_y + ch * 0.48, 2)]

    def pick_shoulder(side: str) -> list[float]:
        # Prefer primary arm layer (tallest role=='arm'), fallback to tallest sleeve on that side.
        arm_candidates = [item for item in visible if item["role"] == "arm" and item["side"] == side]
        if not arm_candidates:
            arm_candidates = [item for item in visible if item["role"] == "sleeve" and item["side"] == side]
        if arm_candidates:
            primary = max(arm_candidates, key=lambda item: item["rect"][3])
            ax, ay, aw, ah = primary["rect"]
            px = ax + aw * (0.18 if side == "left" else 0.82)
            py = ay + ah * 0.09
            return [round(px, 2), round(py, 2)]
        offset = fw * 0.65 if side == "left" else -fw * 0.65
        return [round(neck_pivot[0] + offset, 2), round(neck_pivot[1] + fh * 0.28, 2)]

    shoulder_l = pick_shoulder("left")
    shoulder_r = pick_shoulder("right")

    return [
        {"id": "feet", "parent": None, "pivot": [round(cx, 2), round(max_y, 2)], "kind": "root"},
        {"id": "torso", "parent": "feet", "pivot": torso_pivot, "kind": "torso"},
        {"id": "waist", "parent": "torso", "pivot": waist_pivot, "kind": "waist"},
        {"id": "neck", "parent": "torso", "pivot": neck_pivot, "kind": "neck"},
        {"id": "head", "parent": "neck", "pivot": neck_pivot, "kind": "head"},
        {"id": "shoulder_l", "parent": "torso", "pivot": shoulder_l, "kind": "arm_left"},
        {"id": "shoulder_r", "parent": "torso", "pivot": shoulder_r, "kind": "arm_right"},
    ]


def normalize_blend_mode(raw: str | None) -> str:
    val = (raw or "normal").strip().lower()
    return val if val in ("normal", "multiply", "screen") else "normal"


def migrate_character(char_dir: Path, overwrite: bool = True) -> list[Path]:
    clothing_dir = char_dir / "Clothing"
    wardrobe_path = clothing_dir / "wardrobe.yaml"
    if not wardrobe_path.is_file():
        raise FileNotFoundError(f"Missing {wardrobe_path}")

    wardrobe = yaml.safe_load(wardrobe_path.read_text(encoding="utf-8")) or []
    avatars_dir = char_dir / "Avatars"
    avatars_dir.mkdir(parents=True, exist_ok=True)

    # Write character-level expressions.json
    expressions_doc = {
        "expressions": DEFAULT_EXPRESSIONS,
    }
    (avatars_dir / "expressions.json").write_text(
        json.dumps(expressions_doc, indent=2, ensure_ascii=False) + "\n",
        encoding="utf-8",
    )

    migrated: list[Path] = []
    for order_idx, entry in enumerate(wardrobe):
        avatar_id = str(entry["id"]).strip().lower()
        name = str(entry.get("name") or avatar_id)
        display_name = str(entry.get("display_name") or name)
        model_path = str(entry["render_config"]["model_path"]).replace("\\", "/")

        # Resolve legacy Clothing/<folder>/<stem>_cache_v3
        parts = model_path.split("/")
        rel_parts = parts[2:] if len(parts) >= 3 and parts[0] == "Characters" else parts
        folder_name = rel_parts[1]
        stem = Path(rel_parts[-1]).stem
        legacy_skin_dir = clothing_dir / folder_name
        legacy_cache_dir = legacy_skin_dir / f"{stem}_cache_v3"
        legacy_layout_path = legacy_cache_dir / "model_layout.json"
        if not legacy_layout_path.is_file():
            raise FileNotFoundError(f"Missing legacy layout for {avatar_id}: {legacy_layout_path}")

        legacy_layout = json.loads(legacy_layout_path.read_text(encoding="utf-8"))
        skin_lore_path = legacy_skin_dir / "skin_lore.yaml"
        skin_lore_data: dict[str, Any] = {}
        if skin_lore_path.is_file():
            skin_lore_data = yaml.safe_load(skin_lore_path.read_text(encoding="utf-8")) or {}

        target_dir = avatars_dir / avatar_id
        assets_dir = target_dir / "assets"
        if target_dir.exists() and overwrite:
            shutil.rmtree(target_dir)
        (assets_dir / "layers").mkdir(parents=True, exist_ok=True)

        # Copy preview
        src_preview = legacy_cache_dir / "src_img.png"
        if not src_preview.is_file():
            raise FileNotFoundError(f"Missing preview src_img.png in {legacy_cache_dir}")
        shutil.copy2(src_preview, assets_dir / "preview.png")

        canvas_w = int(legacy_layout["canvas_width"])
        canvas_h = int(legacy_layout["canvas_height"])

        seen_ids: set[str] = set()
        avatar_layers: list[dict[str, Any]] = []
        blush_layer_id: str | None = None

        for raw_layer in sorted(legacy_layout["layers"], key=lambda item: int(item["z_index"])):
            raw_fname = str(raw_layer["filename"]).replace("\\", "/")
            src_png = legacy_cache_dir / raw_fname
            if not src_png.is_file():
                continue
            dst_name = Path(raw_fname).name
            dst_png = assets_dir / "layers" / dst_name
            shutil.copy2(src_png, dst_png)

            rect = [
                float(raw_layer["x"]),
                float(raw_layer["y"]),
                float(raw_layer["width"]),
                float(raw_layer["height"]),
            ]
            layer_name = str(raw_layer["name"]).strip()
            layer_id = slugify_layer_id(layer_name, seen_ids)
            role, bone, hit_zone, deformer = classify_legacy_layer(layer_name, rect, canvas_h)
            side = detect_side(layer_name)

            if role == "blush" and blush_layer_id is None:
                blush_layer_id = layer_id

            depth = float(raw_layer.get("depth", 0.5))
            depth = max(0.0, min(1.0, depth))

            avatar_layers.append(
                {
                    "id": layer_id,
                    "filename": f"assets/layers/{dst_name}",
                    "rect": rect,
                    "z_index": int(raw_layer["z_index"]),
                    "depth": round(depth, 4),
                    "visible": bool(raw_layer.get("visible", True)),
                    "opacity": round(max(0.0, min(1.0, float(raw_layer.get("opacity", 1.0)))), 4),
                    "blend_mode": normalize_blend_mode(raw_layer.get("blend_mode")),
                    "role": role,
                    "side": side,
                    "bone": bone,
                    "hit_zone": hit_zone,
                    "deformer": deformer,
                }
            )

        # Hide tiny stray PSD corner specks mistakenly tagged as facial features (e.g. a 12x20
        # painting dot in the bottom-right corner of a 2560x2560 canvas) so they cannot distort
        # character bounds or fail anatomical validation.
        face_ref = next((item for item in avatar_layers if item["role"] == "face" and item["visible"]), None)
        if face_ref is not None:
            fx, fy, fw, fh = face_ref["rect"]
            facial_roles = {
                "eyebrow",
                "eyelash",
                "eyewhite",
                "iris",
                "iris_highlight",
                "nose",
                "mouth",
                "ear",
            }
            for item in avatar_layers:
                if item["visible"] and item["role"] in facial_roles:
                    lx, ly, lw, lh = item["rect"]
                    cx, cy = lx + lw * 0.5, ly + lh * 0.5
                    far_from_face = abs(cx - (fx + fw * 0.5)) > fw * 3.0 or abs(cy - (fy + fh * 0.5)) > fh * 3.0
                    if far_from_face and lw <= 32.0 and lh <= 32.0:
                        item["visible"] = False

        bones = compute_skeleton_bones(avatar_layers, canvas_w, canvas_h)

        # Mouth variants
        mouth_out: dict[str, str] | None = None
        raw_mouth = legacy_layout.get("mouth_variants") or {}
        if isinstance(raw_mouth, dict) and raw_mouth:
            (assets_dir / "mouth").mkdir(parents=True, exist_ok=True)
            mouth_out = {}
            for key, rel_file in raw_mouth.items():
                src_m = legacy_cache_dir / str(rel_file).replace("\\", "/")
                if src_m.is_file():
                    dst_m = assets_dir / "mouth" / f"{key}.png"
                    shutil.copy2(src_m, dst_m)
                    mouth_out[key] = f"assets/mouth/{key}.png"
            if not mouth_out:
                mouth_out = None

        # Eye variants
        eye_out: dict[str, Any] | None = None
        raw_eye = legacy_layout.get("eye_variants") or {}
        if isinstance(raw_eye, dict) and raw_eye:
            (assets_dir / "eye").mkdir(parents=True, exist_ok=True)
            presets: dict[str, dict[str, str]] = {}
            for variant_key, pair in raw_eye.items():
                if not isinstance(pair, dict):
                    continue
                l_rel = pair.get("left")
                r_rel = pair.get("right")
                if not (l_rel and r_rel):
                    continue
                src_l = legacy_cache_dir / str(l_rel).replace("\\", "/")
                src_r = legacy_cache_dir / str(r_rel).replace("\\", "/")
                if src_l.is_file() and src_r.is_file():
                    dst_l = assets_dir / "eye" / f"{variant_key}_left.png"
                    dst_r = assets_dir / "eye" / f"{variant_key}_right.png"
                    shutil.copy2(src_l, dst_l)
                    shutil.copy2(src_r, dst_r)
                    presets[variant_key] = {
                        "left": f"assets/eye/{variant_key}_left.png",
                        "right": f"assets/eye/{variant_key}_right.png",
                    }
            if presets:
                eye_out = {"mode": "composite", "presets": presets}

        blush_out = (
            {"layer_id": blush_layer_id, "max_opacity": 0.9}
            if blush_layer_id is not None
            else None
        )

        voice_cfg = skin_lore_data.get("voice") if isinstance(skin_lore_data.get("voice"), dict) else {}
        voice_block: dict[str, Any] = {
            "default_mood": str(voice_cfg.get("default_mood") or "Normal"),
            "speed": float(voice_cfg.get("speed", 1.0)),
            "style_weight": float(voice_cfg.get("style_weight", 1.0)),
            "groups": entry.get("voice_groups") or {},
        }
        for opt_k in ("rhythm_variation", "voice_variation", "pause_variation"):
            if opt_k in voice_cfg and voice_cfg[opt_k] is not None:
                voice_block[opt_k] = float(voice_cfg[opt_k])

        legacy_rel = f"Clothing/{folder_name}/{stem}.psd"
        manifest: dict[str, Any] = {
            "id": avatar_id,
            "name": name,
            "display_name": display_name,
            "order": order_idx,
            "backend": "layered_2d",
            "legacy_aliases": [legacy_rel, f"Characters/{char_dir.name}/{legacy_rel}", folder_name],
            "lore": {
                "summary": str(entry.get("skin_lore") or "").strip(),
                "prompt": str(skin_lore_data.get("skin_prompt") or entry.get("skin_lore") or "").strip(),
                "description": str(skin_lore_data.get("description") or display_name).strip(),
                "scope": list(entry.get("lore_scope") or []),
            },
            "voice": voice_block,
            "hit_zones": entry.get("hit_zones") or [],
            "expression_overrides": entry.get("expression_overrides") or {},
            "canvas": {"width": canvas_w, "height": canvas_h},
            "preview": "assets/preview.png",
            "rig": {
                "bones": bones,
                "layers": avatar_layers,
            },
            "variants": {
                "mouth": mouth_out,
                "eye": eye_out,
                "blush": blush_out,
                "pose_groups": legacy_layout.get("pose_groups") or None,
                "toggles": None,
            },
        }

        manifest_path = target_dir / "manifest.json"
        manifest_path.write_text(
            json.dumps(manifest, indent=2, ensure_ascii=False) + "\n",
            encoding="utf-8",
        )
        migrated.append(manifest_path)

    return migrated


def main() -> None:
    parser = argparse.ArgumentParser(description="Migrate Clothing/* outfits into Avatars/* format.")
    parser.add_argument(
        "--character-dir",
        type=Path,
        default=Path("Characters/Elaina"),
        help="Path to character directory (default: Characters/Elaina)",
    )
    args = parser.parse_args()
    migrated = migrate_character(args.character_dir)
    print(f"Migrated {len(migrated)} avatars into {args.character_dir / 'Avatars'}:")
    for path in migrated:
        print(f"  - {path.parent.name}: {path}")


if __name__ == "__main__":
    main()
