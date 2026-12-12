#!/usr/bin/env python3
"""Validate `<id>.elaina-kit.zip` packages and convert legacy multi-txt Character Kits."""

from __future__ import annotations

import argparse
import json
import re
import sys
import zipfile
from pathlib import Path
from typing import Any

VALID_SLUG_RE = re.compile(r"^[a-z0-9][a-z0-9_-]*$")
VALID_REF_FILE_RE = re.compile(r"^references/[a-zA-Z0-9._/-]+\.(png|jpg|jpeg|webp)$")
VALID_ROLES = {
    "identity_face",
    "identity_body",
    "identity_hair",
    "canon_detail",
    "style",
    "palette",
}


def slugify(raw: str, fallback: str = "item") -> str:
    cleaned = re.sub(r"[^a-z0-9_-]+", "_", raw.lower())
    cleaned = re.sub(r"^[^a-z0-9]+", "", cleaned)
    cleaned = re.sub(r"_+", "_", cleaned).strip("_")
    return cleaned or fallback


def strip_single_prefix(names: list[str]) -> tuple[str, dict[str, str]]:
    """Return (prefix, {normalized_rel_path: original_zip_name})."""
    files = [
        n
        for n in names
        if not n.endswith("/")
        and not n.startswith("__MACOSX/")
        and not n.endswith("/.DS_Store")
        and n != ".DS_Store"
    ]
    if "kit.json" in files or "character_profile.json" in files:
        return "", {n: n for n in files}

    prefixes = {n.split("/", 1)[0] for n in files if "/" in n}
    if len(prefixes) == 1:
        prefix = f"{next(iter(prefixes))}/"
        return prefix, {n[len(prefix) :]: n for n in files if n.startswith(prefix)}
    return "", {n: n for n in files}


def parse_bullet_variants(text: str, prefix: str) -> list[dict[str, Any]]:
    """Parse `- 名称：描述` bullet lines from legacy variant prompt files."""
    items: list[dict[str, Any]] = []
    idx = 1
    for raw_line in text.splitlines():
        line = raw_line.strip()
        if not line.startswith("-"):
            continue
        body = line.lstrip("-").strip()
        m = re.match(r"^([^：:]+)[：:]\s*(.+)$", body)
        if not m:
            continue
        label = m.group(1).strip()
        prompt = m.group(2).strip()
        if not label or not prompt:
            continue
        items.append(
            {
                "id": f"{prefix}_{idx}",
                "label": label,
                "prompt": prompt,
            }
        )
        idx += 1
    return items


def infer_reference_spec(rel_path: str, purpose: str) -> tuple[str, str, bool, str]:
    low = rel_path.lower()
    stem = Path(rel_path).stem
    if "face_anchor" in low or ("face" in low and "identity" in low):
        return (
            "identity_face",
            "面部身份锚",
            True,
            "Primary facial identity anchor. Preserve eye shape, eye spacing, iris color, hair hue, nose, mouth, and jawline strictly from this image.",
        )
    if "front" in low and "identity" in low:
        return (
            "identity_body",
            "正面全身比例锚",
            True,
            "Primary full-body silhouette and rendering style anchor. Preserve petite frame, head-to-body ratio, and cel-shaded illustration quality.",
        )
    if "hair_anchor" in low or ("hair" in low and "identity" in low):
        return (
            "identity_hair",
            "经典发型结构锚",
            False,
            "Reference for default hairstyle structure, bangs, ahoge, and hair shading. Follow user hairstyle text if a different hairstyle is requested.",
        )
    if "badge" in low or "brooch" in low or "emblem" in low:
        return (
            "canon_detail",
            "徽章实物几何准则",
            False,
            "Authoritative geometry reference for the witch brooch/emblem ONLY when the outfit includes it. Override emblem shapes from any other reference image.",
        )
    if "anime" in low and "face" in low:
        return (
            "canon_detail",
            "原作五官发型补充",
            False,
            "Supplementary canon face and hair detail reference. Do not override the primary face anchor rendering style.",
        )
    if "anime" in low or "canon" in low:
        return (
            "canon_detail",
            "原作经典造型参考",
            False,
            "Canon costume geometry reference for classic outfit silhouette, hat brim, robe trim, and boots.",
        )
    if "style" in low or "modern" in low or "sheet" in low:
        return (
            "style",
            "现代服装风格参考",
            False,
            "Clothing aesthetic, fabric, and color-palette reference ONLY. NEVER copy or alter facial identity from this image.",
        )
    return (
        "canon_detail",
        stem.replace("_", " "),
        False,
        purpose or "Supplementary visual reference.",
    )


def convert_legacy_zip(input_zip: Path, output_zip: Path) -> dict[str, Any]:
    with zipfile.ZipFile(input_zip, "r") as zin:
        _, mapping = strip_single_prefix(zin.namelist())

        def read_text(rel: str) -> str:
            orig = mapping.get(rel)
            if not orig:
                return ""
            return zin.read(orig).decode("utf-8", errors="replace").strip()

        profile_raw = read_text("character_profile.json")
        profile = json.loads(profile_raw) if profile_raw else {}

        char_name = str(profile.get("name") or input_zip.stem.split("_")[0] or "character")
        char_id = slugify(char_name, "character")
        display_name = "伊蕾娜" if char_id == "elaina" else char_name

        # Collect references from profile or references/manifest.json
        raw_refs: list[dict[str, Any]] = []
        if isinstance(profile.get("references"), list) and profile["references"]:
            raw_refs = profile["references"]
        else:
            manifest_raw = read_text("references/manifest.json")
            if manifest_raw:
                parsed = json.loads(manifest_raw)
                if isinstance(parsed, list):
                    raw_refs = parsed

        references: list[dict[str, Any]] = []
        ref_bytes: dict[str, bytes] = {}
        used_ref_ids: set[str] = set()

        for ref in raw_refs:
            orig_rel = str(ref.get("file") or "").replace("\\", "/")
            zip_entry = mapping.get(orig_rel)
            if not zip_entry:
                continue
            ext = Path(orig_rel).suffix.lower()
            if ext not in {".png", ".jpg", ".jpeg", ".webp"}:
                continue
            role, label, default_enabled, instruction = infer_reference_spec(
                orig_rel, str(ref.get("purpose") or "")
            )
            base_id = slugify(Path(orig_rel).stem, "ref")
            ref_id = base_id
            n = 2
            while ref_id in used_ref_ids:
                ref_id = f"{base_id}_{n}"
                n += 1
            used_ref_ids.add(ref_id)

            new_rel = f"references/{ref_id}{ext}"
            ref_bytes[new_rel] = zin.read(zip_entry)

            entry: dict[str, Any] = {
                "id": ref_id,
                "file": new_rel,
                "label": label,
                "role": role,
                "default_enabled": default_enabled,
                "instruction": instruction,
            }
            if isinstance(ref.get("width"), int) and ref["width"] > 0:
                entry["width"] = ref["width"]
            if isinstance(ref.get("height"), int) and ref["height"] > 0:
                entry["height"] = ref["height"]
            references.append(entry)

        ref_id_by_hint = {r["id"]: r["id"] for r in references}

        def find_ref_ids(*keywords: str) -> list[str]:
            found = []
            for r in references:
                low = r["id"].lower()
                if any(k in low for k in keywords):
                    found.append(r["id"])
            return found

        hair_anchor_refs = find_ref_ids("hair_anchor")
        badge_refs = find_ref_ids("badge", "brooch")
        canon_fullbody_refs = find_ref_ids("anime_fullbody", "classic_front")
        modern_style_refs = find_ref_ids("modern_urban", "style")

        # Modular prompts
        identity_zh = read_text("prompts/01_identity_zh.txt") or f"{display_name} 固定角色身份。"
        identity_en = read_text("prompts/02_identity_en.txt")
        negative = read_text("prompts/08_negative.txt")

        hairstyles: list[dict[str, Any]] = []
        classic_hair = read_text("prompts/03_classic_hair.txt")
        if classic_hair:
            hairstyles.append(
                {
                    "id": "classic_long",
                    "label": "经典长发（左辫粉结 · 右金环）",
                    "prompt": classic_hair,
                    "default": True,
                    **({"linked_refs": hair_anchor_refs} if hair_anchor_refs else {}),
                }
            )
        hairstyles.extend(parse_bullet_variants(read_text("prompts/10_hair_variants.txt"), "hair"))

        outfits: list[dict[str, Any]] = []
        classic_outfit = read_text("prompts/05_classic_outfit.txt")
        if classic_outfit:
            outfits.append(
                {
                    "id": "classic_witch",
                    "label": "经典魔女旅人服",
                    "prompt": classic_outfit,
                    "default": True,
                    **({"linked_refs": canon_fullbody_refs} if canon_fullbody_refs else {}),
                }
            )
        modern_outfit = read_text("prompts/06_modern_outfit.txt")
        if modern_outfit:
            outfits.append(
                {
                    "id": "modern_urban",
                    "label": "现代都市私服",
                    "prompt": modern_outfit,
                    **({"linked_refs": modern_style_refs} if modern_style_refs else {}),
                }
            )
        outfits.extend(parse_bullet_variants(read_text("prompts/11_outfit_variants.txt"), "outfit"))

        accessories: list[dict[str, Any]] = []
        witch_badge = read_text("prompts/04_witch_badge.txt")
        if witch_badge:
            accessories.append(
                {
                    "id": "witch_badge",
                    "label": "魔女六芒星胸针徽章",
                    "prompt": witch_badge,
                    "default_enabled": False,
                    **({"linked_refs": badge_refs} if badge_refs else {}),
                }
            )

        # Curated presets replacing ad-hoc examples/*.txt
        default_identity_refs = [r["id"] for r in references if r["default_enabled"]]
        presets: list[dict[str, Any]] = []
        if classic_outfit:
            presets.append(
                {
                    "id": "classic_live2d",
                    "label": "经典魔女 Live2D 立绘",
                    "hairstyle_id": hairstyles[0]["id"] if hairstyles else None,
                    "outfit_id": "classic_witch",
                    "accessory_ids": ["witch_badge"] if accessories else [],
                    "reference_ids": sorted(
                        set(default_identity_refs + hair_anchor_refs + canon_fullbody_refs + badge_refs)
                    ),
                    "use_live2d_framing": True,
                }
            )
        if modern_outfit:
            presets.append(
                {
                    "id": "modern_urban_live2d",
                    "label": "现代都市私服 Live2D",
                    "hairstyle_id": hairstyles[0]["id"] if hairstyles else None,
                    "outfit_id": "modern_urban",
                    "accessory_ids": [],
                    "reference_ids": sorted(set(default_identity_refs + modern_style_refs)),
                    "use_live2d_framing": True,
                }
            )
        short_hair = next((h for h in hairstyles if "短发" in h["label"]), None)
        if short_hair and modern_outfit:
            presets.append(
                {
                    "id": "short_hair_urban",
                    "label": "齐肩短发 · 现代都市",
                    "hairstyle_id": short_hair["id"],
                    "outfit_id": "modern_urban",
                    "accessory_ids": [],
                    "reference_ids": sorted(set(default_identity_refs + modern_style_refs)),
                    "use_live2d_framing": True,
                }
            )
        lolita_outfit = next((o for o in outfits if "洛丽塔" in o["label"]), None)
        if lolita_outfit:
            presets.append(
                {
                    "id": "classic_lolita",
                    "label": "古典洛丽塔洋装",
                    "hairstyle_id": hairstyles[0]["id"] if hairstyles else None,
                    "outfit_id": lolita_outfit["id"],
                    "accessory_ids": [],
                    "reference_ids": default_identity_refs,
                    "use_live2d_framing": True,
                }
            )
        if modern_outfit:
            presets.append(
                {
                    "id": "modern_design_sheet",
                    "label": "现代都市三视图设定页",
                    "hairstyle_id": hairstyles[0]["id"] if hairstyles else None,
                    "outfit_id": "modern_urban",
                    "accessory_ids": [],
                    "reference_ids": sorted(set(default_identity_refs + modern_style_refs)),
                    "custom_prompt": "一张完整角色设定图：全身主图、正侧背三视图、面部表情、服饰拆解、发型结构和配色参考。各视图五官、衣物结构、发饰位置和比例一致，简洁浅色版式。",
                    "use_live2d_framing": False,
                }
            )

        kit: dict[str, Any] = {
            "id": char_id,
            "display_name": display_name,
            "identity": {
                "prompt_zh": identity_zh,
                **({"prompt_en": identity_en} if identity_en else {}),
                **({"negative": negative} if negative else {}),
                **(
                    {"editable_traits": profile["editable"]}
                    if isinstance(profile.get("editable"), list)
                    else {}
                ),
                **(
                    {"proportions_hint": str(profile["drawing_targets"]["head_to_body_ratio"])}
                    if isinstance(profile.get("drawing_targets"), dict)
                    and profile["drawing_targets"].get("head_to_body_ratio")
                    else {}
                ),
            },
            "references": references,
            "modules": {
                "hairstyles": hairstyles,
                "outfits": outfits,
                "accessories": accessories,
            },
            "presets": presets,
        }
        if profile.get("series"):
            kit["series"] = str(profile["series"])

        _ = ref_id_by_hint

    output_zip.parent.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(output_zip, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=6) as zout:
        zout.writestr("kit.json", json.dumps(kit, ensure_ascii=False, indent=2))
        for rel, data in ref_bytes.items():
            zout.writestr(rel, data)

    return kit


def validate_kit_zip(zip_path: Path) -> list[str]:
    errors: list[str] = []
    with zipfile.ZipFile(zip_path, "r") as zf:
        _, mapping = strip_single_prefix(zf.namelist())
        if "kit.json" not in mapping:
            return ["Missing root kit.json"]
        try:
            kit = json.loads(zf.read(mapping["kit.json"]).decode("utf-8"))
        except Exception as exc:
            return [f"Invalid kit.json JSON: {exc}"]

        if "schema_version" in kit:
            errors.append("kit.json must not contain schema_version")
        if not isinstance(kit.get("id"), str) or not VALID_SLUG_RE.match(kit["id"]):
            errors.append(f"Invalid kit id: {kit.get('id')!r}")
        if not isinstance(kit.get("display_name"), str) or not kit["display_name"].strip():
            errors.append("display_name must be non-empty")

        identity = kit.get("identity")
        if not isinstance(identity, dict) or not str(identity.get("prompt_zh") or "").strip():
            errors.append("identity.prompt_zh must be non-empty")

        refs = kit.get("references")
        ref_ids: set[str] = set()
        if not isinstance(refs, list) or not refs:
            errors.append("references must be a non-empty array")
        else:
            for r in refs:
                rid = r.get("id")
                if not isinstance(rid, str) or not VALID_SLUG_RE.match(rid):
                    errors.append(f"Invalid reference id: {rid!r}")
                elif rid in ref_ids:
                    errors.append(f"Duplicate reference id: {rid}")
                else:
                    ref_ids.add(rid)
                f = str(r.get("file") or "")
                if not VALID_REF_FILE_RE.match(f):
                    errors.append(f"Invalid reference file path: {f!r}")
                elif f not in mapping:
                    errors.append(f"Missing reference file in archive: {f}")
                if r.get("role") not in VALID_ROLES:
                    errors.append(f"Invalid reference role on {rid}: {r.get('role')!r}")
                if not isinstance(r.get("default_enabled"), bool):
                    errors.append(f"default_enabled must be bool on {rid}")
                if not str(r.get("instruction") or "").strip():
                    errors.append(f"instruction must be non-empty on {rid}")

        modules = kit.get("modules")
        hair_ids: set[str] = set()
        outfit_ids: set[str] = set()
        acc_ids: set[str] = set()
        if not isinstance(modules, dict):
            errors.append("modules object missing")
        else:
            for key, bucket in (
                ("hairstyles", hair_ids),
                ("outfits", outfit_ids),
                ("accessories", acc_ids),
            ):
                arr = modules.get(key)
                if not isinstance(arr, list):
                    errors.append(f"modules.{key} must be a list")
                    continue
                for item in arr:
                    mid = item.get("id")
                    if not isinstance(mid, str) or not VALID_SLUG_RE.match(mid):
                        errors.append(f"Invalid modules.{key} id: {mid!r}")
                    elif mid in bucket:
                        errors.append(f"Duplicate modules.{key} id: {mid}")
                    else:
                        bucket.add(mid)
                    for lref in item.get("linked_refs") or []:
                        if lref not in ref_ids:
                            errors.append(f"modules.{key}[{mid}] references unknown ref '{lref}'")

        for preset in kit.get("presets") or []:
            pid = preset.get("id")
            if not isinstance(pid, str) or not VALID_SLUG_RE.match(pid):
                errors.append(f"Invalid preset id: {pid!r}")
            hid = preset.get("hairstyle_id")
            if hid is not None and hid not in hair_ids:
                errors.append(f"preset[{pid}] unknown hairstyle_id '{hid}'")
            oid = preset.get("outfit_id")
            if oid is not None and oid not in outfit_ids:
                errors.append(f"preset[{pid}] unknown outfit_id '{oid}'")
            for aid in preset.get("accessory_ids") or []:
                if aid not in acc_ids:
                    errors.append(f"preset[{pid}] unknown accessory_id '{aid}'")
            for rid in preset.get("reference_ids") or []:
                if rid not in ref_ids:
                    errors.append(f"preset[{pid}] unknown reference_id '{rid}'")

    return errors


def main() -> int:
    parser = argparse.ArgumentParser(description="Convert and validate Elaina Character Identity Kits.")
    parser.add_argument("input", type=Path, help="Input .zip file")
    parser.add_argument("-o", "--output", type=Path, help="Output canonical .elaina-kit.zip path")
    parser.add_argument("--validate", action="store_true", help="Validate an existing canonical kit")
    args = parser.parse_args()

    if args.validate:
        errors = validate_kit_zip(args.input)
        if errors:
            for err in errors:
                print(f"[FAIL] {err}", file=sys.stderr)
            return 1
        print(f"[PASS] {args.input} passed Character Identity Kit validation.")
        return 0

    output = args.output or args.input.with_name(f"{slugify(args.input.stem.split('_')[0])}.elaina-kit.zip")
    kit = convert_legacy_zip(args.input, output)
    errors = validate_kit_zip(output)
    if errors:
        for err in errors:
            print(f"[FAIL] {err}", file=sys.stderr)
        return 1
    print(
        f"[OK] Converted {args.input.name} -> {output} "
        f"(id={kit['id']}, refs={len(kit['references'])}, "
        f"hairstyles={len(kit['modules']['hairstyles'])}, "
        f"outfits={len(kit['modules']['outfits'])}, "
        f"accessories={len(kit['modules']['accessories'])}, "
        f"presets={len(kit['presets'])})"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
