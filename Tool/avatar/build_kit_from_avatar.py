#!/usr/bin/env python3
"""
Build a clean, non-templated `<id>.elaina-kit.zip` directly from a native
layered avatar directory (`Characters/<Name>/Avatars/<avatar_id>/`).

All visual references (HD face anchor, hairless/clotheless neutral porcelain
proportion mannequin, pure hair anchor, canonical full composite, isolated
headwear & brooch details, and pixel-sampled color palette card) are composited
directly from the avatar's master PNG layers — zero third-party AI template
sheets and zero stiff A-pose boilerplate.
"""

from __future__ import annotations

import argparse
import io
import json
import os
import re
import sys
import zipfile
from pathlib import Path
from typing import Any

import numpy as np
from PIL import Image, ImageDraw, ImageFilter, ImageFont


def slugify(text: str, fallback: str = "character") -> str:
    s = re.sub(r"[^a-z0-9_-]+", "_", text.strip().lower()).strip("_-")
    return s or fallback


def composite_layers(
    avatar_dir: Path,
    manifest: dict[str, Any],
    predicate,
    bg_rgba: tuple[int, int, int, int] = (255, 255, 255, 255),
) -> tuple[Image.Image, dict[str, tuple[int, int, int, int]]]:
    w = int(manifest["canvas"]["width"])
    h = int(manifest["canvas"]["height"])
    canvas = Image.new("RGBA", (w, h), bg_rgba)
    boxes: dict[str, tuple[int, int, int, int]] = {}

    layers = sorted(manifest["rig"]["layers"], key=lambda item: item.get("z_index", 0))
    for layer in layers:
        if not predicate(layer):
            continue
        rel = layer.get("filename")
        if not rel:
            continue
        fpath = avatar_dir / Path(rel)
        if not fpath.exists():
            continue
        im = Image.open(fpath).convert("RGBA")
        rect = layer.get("rect") or [0, 0, im.width, im.height]
        x, y = int(round(rect[0])), int(round(rect[1]))
        canvas.alpha_composite(im, (x, y))
        boxes[layer["id"]] = (x, y, x + im.width, y + im.height)
    return canvas, boxes


def build_mannequin_proportion_anchor(
    avatar_dir: Path,
    manifest: dict[str, Any],
    target_size: tuple[int, int] = (1024, 1536),
) -> Image.Image:
    """
    Create a hairless, clotheless neutral light-gray porcelain artist mannequin
    proportion silhouette directly from the avatar's anatomical body layers.
    """
    base_roles = {"leg", "arm", "torso", "neck", "face", "ear"}
    raw, _ = composite_layers(
        avatar_dir,
        manifest,
        lambda layer: layer.get("role") in base_roles and layer.get("visible", True) is not False,
        bg_rgba=(0, 0, 0, 0),
    )

    arr = np.array(raw)
    alpha = arr[:, :, 3]
    mask_img = Image.fromarray((alpha > 32).astype(np.uint8) * 255, mode="L")
    # Smooth small seam gaps between anatomical body segments
    mask_smooth = (
        mask_img.filter(ImageFilter.MaxFilter(5))
        .filter(ImageFilter.MinFilter(3))
        .filter(ImageFilter.GaussianBlur(1.2))
    )
    m_arr = (np.array(mask_smooth) > 120).astype(np.uint8)

    # Compute subtle 3px inner contour edge for clean artist-mannequin silhouette readability
    eroded = np.array(
        Image.fromarray(m_arr * 255, mode="L").filter(ImageFilter.MinFilter(7))
    ) > 120
    border = (m_arr > 0) & (~eroded)

    h, w = m_arr.shape
    out = np.full((h, w, 3), 255, dtype=np.uint8)
    # Soft neutral porcelain gray fill (#DFDCE3) + subtle outline (#9E98A8)
    out[m_arr > 0] = (223, 220, 227)
    out[border] = (158, 152, 168)

    img = Image.fromarray(out, mode="RGB")
    return img.resize(target_size, Image.Resampling.LANCZOS)


def crop_tight_centered(
    rgba_img: Image.Image,
    out_size: tuple[int, int],
    padding_ratio: float = 0.14,
) -> Image.Image | None:
    bbox = rgba_img.getbbox()
    if not bbox:
        return None
    crop = rgba_img.crop(bbox)
    cw, ch = crop.size
    ow, oh = out_size
    inner_w = int(ow * (1 - 2 * padding_ratio))
    inner_h = int(oh * (1 - 2 * padding_ratio))
    scale = min(inner_w / max(1, cw), inner_h / max(1, ch))
    nw = max(1, int(round(cw * scale)))
    nh = max(1, int(round(ch * scale)))
    resized = crop.resize((nw, nh), Image.Resampling.LANCZOS)

    bg = Image.new("RGBA", (ow, oh), (255, 255, 255, 255))
    bg.alpha_composite(resized, ((ow - nw) // 2, (oh - nh) // 2))
    return bg.convert("RGB")


def sample_layer_hex(
    avatar_dir: Path,
    manifest: dict[str, Any],
    layer_id: str,
    quantile: float = 0.5,
) -> str | None:
    for layer in manifest["rig"]["layers"]:
        if layer.get("id") == layer_id and layer.get("filename"):
            fpath = avatar_dir / Path(layer["filename"])
            if not fpath.exists():
                return None
            arr = np.array(Image.open(fpath).convert("RGBA"))
            mask = arr[:, :, 3] > 200
            if mask.sum() == 0:
                return None
            med = np.quantile(arr[mask][:, :3], quantile, axis=0).astype(int)
            return f"#{int(med[0]):02X}{int(med[1]):02X}{int(med[2]):02X}"
    return None


def build_palette_card(swatches: list[tuple[str, str]]) -> Image.Image:
    n = max(1, len(swatches))
    pad = 24
    gap = 14
    card_w = 880
    card_h = 210
    sw_w = (card_w - 2 * pad - gap * (n - 1)) // n
    sw_h = 108

    im = Image.new("RGB", (card_w, card_h), (250, 247, 242))
    draw = ImageDraw.Draw(im)
    try:
        font_sm = ImageFont.truetype("arial.ttf", 13)
        font_xs = ImageFont.truetype("arial.ttf", 11)
    except Exception:
        font_sm = ImageFont.load_default()
        font_xs = ImageFont.load_default()

    draw.text((pad, 14), "CANONICAL MASTER PALETTE (SAMPLED DIRECTLY FROM CLASSIC LAYERS)", fill=(62, 52, 68), font=font_sm)

    for idx, (label, hx) in enumerate(swatches):
        x0 = pad + idx * (sw_w + gap)
        y0 = 42
        r = int(hx[1:3], 16)
        g = int(hx[3:5], 16)
        b = int(hx[5:7], 16)
        draw.rounded_rectangle(
            [x0, y0, x0 + sw_w, y0 + sw_h],
            radius=10,
            fill=(r, g, b),
            outline=(196, 162, 101),
            width=2,
        )
        draw.text((x0 + 2, y0 + sw_h + 8), label, fill=(42, 34, 51), font=font_sm)
        draw.text((x0 + 2, y0 + sw_h + 26), hx, fill=(116, 102, 118), font=font_xs)

    return im


def to_png_bytes(im: Image.Image) -> bytes:
    buf = io.BytesIO()
    im.save(buf, format="PNG", optimize=True)
    return buf.getvalue()


def build_kit_from_avatar(avatar_dir: Path, out_zip: Path, kit_id: str | None = None) -> None:
    manifest_path = avatar_dir / "manifest.json"
    if not manifest_path.exists():
        raise FileNotFoundError(f"manifest.json not found in {avatar_dir}")
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))

    w = int(manifest["canvas"]["width"])
    h = int(manifest["canvas"]["height"])
    resolved_id = slugify(kit_id or f"elaina_{manifest.get('id', avatar_dir.name)}", "elaina_classic")

    files: dict[str, bytes] = {}
    references: list[dict[str, Any]] = []

    # 1. HD Face Anchor (unobstructed face/eyes/brows/mouth/bangs — NO hat, NO clothes)
    face_roles = {
        "back_hair",
        "neck",
        "face",
        "ear",
        "nose",
        "mouth",
        "eyewhite",
        "iris",
        "iris_highlight",
        "eyelash",
        "eyebrow",
        "front_hair",
    }
    head_canvas, head_boxes = composite_layers(
        avatar_dir,
        manifest,
        lambda layer: layer.get("role") in face_roles and layer.get("visible", True) is not False,
        bg_rgba=(255, 255, 255, 255),
    )
    face_box = head_boxes.get("face") or (w // 3, h // 8, 2 * w // 3, h // 3)
    cx = (face_box[0] + face_box[2]) // 2
    cy = (face_box[1] + face_box[3]) // 2 - 30
    half = 340
    face_crop = head_canvas.crop(
        (max(0, cx - half), max(0, cy - half), min(w, cx + half), min(h, cy + half))
    ).convert("RGB")
    files["references/face_anchor.png"] = to_png_bytes(face_crop)
    references.append(
        {
            "id": "face_anchor",
            "file": "references/face_anchor.png",
            "label": "高清面部与画风主锚（原版无帽）",
            "role": "identity_face",
            "default_enabled": True,
            "instruction": (
                "Primary native high-resolution facial identity, eye color, and rendering style anchor. "
                "Faithfully preserve her soft almond eye shape, low-saturation ash-violet-blue irises (#403C7B gradient), "
                "delicate warm plum-charcoal fine eyelashes/lineart (#24181C), airy flat cel shading, and ash-silver hair tone (#EBE4EE). "
                "NEVER drift to oversaturated cobalt/royal blue eyes or heavy thick black outlines."
            ),
            "width": face_crop.width,
            "height": face_crop.height,
        }
    )

    # 2. Hairless, Clotheless Neutral Porcelain Mannequin Proportion Anchor (NO pose forcing!)
    mannequin = build_mannequin_proportion_anchor(avatar_dir, manifest, target_size=(1024, 1536))
    files["references/body_proportion_anchor.png"] = to_png_bytes(mannequin)
    references.append(
        {
            "id": "body_proportion_anchor",
            "file": "references/body_proportion_anchor.png",
            "label": "全身素体比例锚（仅锁体型）",
            "role": "identity_body",
            "default_enabled": True,
            "instruction": (
                "Hairless, clotheless neutral porcelain proportion guide ONLY. "
                "Use this strictly for petite slender head-to-body ratio, narrow shoulders, slim waist, and natural limb length. "
                "DO NOT copy its stiff neutral standing pose — freely follow the requested pose, head tilt, weight shift, and hand gestures."
            ),
            "width": mannequin.width,
            "height": mannequin.height,
        }
    )

    # 3. Pure Classic Hair Structure Reference (no hat, no clothes)
    hair_rgba, _ = composite_layers(
        avatar_dir,
        manifest,
        lambda layer: layer.get("role") in face_roles and layer.get("visible", True) is not False,
        bg_rgba=(0, 0, 0, 0),
    )
    hair_img = crop_tight_centered(hair_rgba, (1024, 1280), padding_ratio=0.08)
    if hair_img:
        files["references/hair_classic.png"] = to_png_bytes(hair_img)
        references.append(
            {
                "id": "hair_classic",
                "file": "references/hair_classic.png",
                "label": "原版长发与侧麻花辫锚",
                "role": "identity_hair",
                "default_enabled": False,
                "instruction": (
                    "Canonical hairstyle geometry reference (long flowing ash-silver hair, airy split bangs, top ahoge, and side braid with small bows). "
                    "Use only when keeping her classic long hair; ignore if a different hairstyle is requested."
                ),
                "width": hair_img.width,
                "height": hair_img.height,
            }
        )

    # 4. Complete Canonical Classic Full-Body Composite
    full_rgba, _ = composite_layers(
        avatar_dir,
        manifest,
        lambda layer: layer.get("visible", True) is not False,
        bg_rgba=(255, 255, 255, 255),
    )
    full_img = full_rgba.convert("RGB").resize((1024, 1536), Image.Resampling.LANCZOS)
    files["references/classic_full.png"] = to_png_bytes(full_img)
    references.append(
        {
            "id": "classic_full",
            "file": "references/classic_full.png",
            "label": "经典魔女完整立绘（原版底模）",
            "role": "canon_detail",
            "default_enabled": False,
            "instruction": (
                "Canonical full-body classic traveling witch outfit and shading reference from the master layered avatar. "
                "Enable only when reproducing or referencing her classic witch attire; keep disabled for unrelated outfits."
            ),
            "width": full_img.width,
            "height": full_img.height,
        }
    )

    # 5. Isolated Classic Witch Hat Detail
    hat_rgba, _ = composite_layers(
        avatar_dir,
        manifest,
        lambda layer: layer.get("role") == "headwear" and layer.get("visible", True) is not False,
        bg_rgba=(0, 0, 0, 0),
    )
    hat_img = crop_tight_centered(hat_rgba, (768, 768), padding_ratio=0.10)
    if hat_img:
        files["references/classic_hat.png"] = to_png_bytes(hat_img)
        references.append(
            {
                "id": "classic_hat",
                "file": "references/classic_hat.png",
                "label": "经典宽檐尖顶魔女帽",
                "role": "canon_detail",
                "default_enabled": False,
                "instruction": (
                    "Exact geometry and ornament reference for her wide-brimmed dark plum-black pointed witch hat with blush-pink ribbon and gold pendant. "
                    "Use ONLY when the prompt requests wearing the witch hat."
                ),
                "width": hat_img.width,
                "height": hat_img.height,
            }
        )

    # 6. Isolated Classic Witch Brooch Detail
    brooch_rgba, _ = composite_layers(
        avatar_dir,
        manifest,
        lambda layer: layer.get("id") == "topwear_brooch",
        bg_rgba=(0, 0, 0, 0),
    )
    brooch_img = crop_tight_centered(brooch_rgba, (512, 512), padding_ratio=0.18)
    if brooch_img:
        files["references/classic_brooch.png"] = to_png_bytes(brooch_img)
        references.append(
            {
                "id": "classic_brooch",
                "file": "references/classic_brooch.png",
                "label": "星形魔女胸针细节",
                "role": "canon_detail",
                "default_enabled": False,
                "instruction": (
                    "Exact geometry reference for Elaina's antique-gold star witch brooch with dangling blue gem teardrops. "
                    "Use ONLY when the prompt requests wearing the brooch."
                ),
                "width": brooch_img.width,
                "height": brooch_img.height,
            }
        )

    # 7. Pixel-Sampled Master Palette Card
    hair_hex = sample_layer_hex(avatar_dir, manifest, "front_hair_bangs_center", 0.55) or "#EBE4EE"
    iris_hex = sample_layer_hex(avatar_dir, manifest, "irides-l", 0.50) or "#403C7B"
    skin_hex = sample_layer_hex(avatar_dir, manifest, "face", 0.55) or "#FFE5DC"
    line_hex = sample_layer_hex(avatar_dir, manifest, "eyelash-l", 0.20) or "#24181C"
    robe_hex = sample_layer_hex(avatar_dir, manifest, "topwear_robe_front", 0.50) or "#4E3D54"
    lining_hex = sample_layer_hex(avatar_dir, manifest, "topwear_robe_back_lining", 0.55) or "#876F8D"
    gold_hex = sample_layer_hex(avatar_dir, manifest, "topwear_ribbon_bow", 0.55) or "#E3B679"
    pink_hex = sample_layer_hex(avatar_dir, manifest, "hat_front_ribbons", 0.55) or "#EFCADD"

    palette_img = build_palette_card(
        [
            ("Hair", hair_hex),
            ("Iris", iris_hex),
            ("Skin", skin_hex),
            ("Lineart", line_hex),
            ("Plum", robe_hex),
            ("Lilac", lining_hex),
            ("Gold", gold_hex),
            ("Blush", pink_hex),
        ]
    )
    files["references/classic_palette.png"] = to_png_bytes(palette_img)
    references.append(
        {
            "id": "classic_palette",
            "file": "references/classic_palette.png",
            "label": "原版像素实采色卡",
            "role": "palette",
            "default_enabled": False,
            "instruction": (
                f"True color palette sampled directly from the master avatar: ash-silver hair {hair_hex}, "
                f"low-saturation violet-blue iris {iris_hex}, warm fair skin {skin_hex}, plum-charcoal lineart {line_hex}, "
                f"and muted plum/lilac/honey-gold/blush accents. Keep saturation soft and refined."
            ),
            "width": palette_img.width,
            "height": palette_img.height,
        }
    )

    kit_manifest: dict[str, Any] = {
        "id": resolved_id,
        "display_name": "伊蕾娜（原版经典母版）",
        "series": "Majo no Tabitabi",
        "notes": (
            "直接基于 Characters/Elaina/Avatars/classic 1664x2496 原生 48 层底模构建的纯净设定包，"
            "不含第三方 AI 模板图与僵硬 A-pose 束缚。"
        ),
        "identity": {
            "prompt_zh": (
                "角色为《魔女之旅》的伊蕾娜（Elaina），与高清面部主锚完全同一人物。"
                f"柔和灰白带极淡冷银紫调发色（{hair_hex}），低饱和深琉璃紫蓝渐变虹膜（{iris_hex}），"
                f"通透暖白肤色（{skin_hex}）与克制细腻的暖深褐灰线稿（{line_hex}）。"
                "娇小纤细少女骨架、窄肩自然比例；气质聪慧从容、略带一丝旅人魔女的轻盈俏皮。"
                "服装、发型、姿势、表情与配饰完全以本次下方各项细粒度设定为准，不生硬套用旧装扮。"
            ),
            "prompt_en": (
                f"Elaina from Majo no Tabitabi, matching the native high-resolution face anchor strictly: "
                f"soft ash-silver hair with cool lavender tint ({hair_hex}), low-saturation ash-violet-blue irises ({iris_hex}), "
                f"delicate warm plum-charcoal fine lineart ({line_hex}), airy pastel anime cel shading, petite slender teenage frame. "
                "Freely follow the user's requested pose, expression, hairstyle, and outfit without stiff symmetrical mannequin posture."
            ),
            "negative": (
                "【避免】高饱和钴蓝或荧光蓝瞳、粗黑生硬上眼线、通用模板银发脸、僵硬对称木偶站姿、油腻重厚涂、"
                "异常手指或多余肢体、裁切头部或脚部、文字水印、伪透明棋盘格。"
            ),
            "editable_traits": [
                "eyes",
                "hair_color",
                "art_style",
                "pose",
                "expression",
                "hairstyle",
                "outfit",
                "bottom_footwear",
                "accessories",
            ],
            "proportions_hint": "娇小纤细少女比例（严格对齐原版素体头身比，不拉长腿部）",
            "traits": {
                "eyes": (
                    f"低饱和灰紫蓝/深琉璃紫蓝渐变虹膜（基准 {iris_hex}）、通透柔和眼底微光、柔和杏仁眼型与暖深灰褐细睫毛（{line_hex}），"
                    "严格贴合高清面部主锚原色，禁止漂移为高饱和钴蓝或粗黑眼线"
                ),
                "hair_color": f"柔和灰白色微带极淡冷银紫调（基准 {hair_hex}），细碎轻盈自然发丝层次与克制高光",
                "art_style": (
                    f"贴合原版经典底模的精致日系轻盈平涂画风，暖深灰褐细腻线稿（{line_hex}）、低对比柔和阴影与通透肤色，拒绝生硬厚涂"
                ),
                "body_frame": "娇小纤细少女比例，窄肩自然紧凑头身比，姿态轻盈自然而非僵硬立正",
            },
        },
        "references": references,
        "modules": {
            "hairstyles": [
                {
                    "id": "classic_braid_long",
                    "label": "原版灰白长发与侧麻花辫",
                    "prompt": "轻盈垂落至腰际的微卷长发，额前自然空气分缝刘海与头顶轻翘呆毛，一侧肩前垂下一束纤细麻花辫点缀小巧淡粉蝴蝶结，发梢带柔和微卷动态。",
                    "default": True,
                    "linked_refs": ["hair_classic"],
                },
                {
                    "id": "free_loose_waves",
                    "label": "自然披肩微卷长发（无辫）",
                    "prompt": "柔顺披肩长发随重心轻盈散开，空气感中分微斜刘海与柔和呆毛，耳侧留出修饰脸颊的碎发，发尾呈现自然的轻盈波浪层次。",
                },
                {
                    "id": "high_ponytail",
                    "label": "利落高马尾",
                    "prompt": "清爽优雅的高马尾，柔和缎带轻束，马尾发丝轻盈飘逸带自然层次，保留空气刘海、耳侧碎发与纤细呆毛。",
                },
                {
                    "id": "half_up_ribbon",
                    "label": "半扎公主头",
                    "prompt": "两侧鬓发轻拢于脑后用细缎带半扎成公主头，其余长发自然垂落肩背，灵动温婉且修饰肩颈线条。",
                },
                {
                    "id": "low_twintails",
                    "label": "低双马尾",
                    "prompt": "耳下轻束的蓬松低双马尾配细巧蝴蝶结，垂于双肩前侧，发梢微卷轻盈，保留柔软空气刘海。",
                },
                {
                    "id": "shoulder_bob",
                    "label": "齐肩内扣微卷短发",
                    "prompt": "轻盈灵动的齐肩中短发，发尾自然内扣带空气碎发层次，保留熟悉的分缝刘海与呆毛，整体清爽有少年少女的轻快感。",
                },
                {
                    "id": "soft_updo",
                    "label": "慵懒低盘发",
                    "prompt": "优雅松软的低丸子盘发配纤细发簪或发带，颈侧与鬓角自然垂落几缕轻盈卷曲碎发，露出清晰修长的脖颈线条。",
                },
            ],
            "outfits": [
                {
                    "id": "classic_witch",
                    "label": "经典灰之魔女旅行装",
                    "prompt": (
                        f"原版灰之魔女旅行装：深紫黑长袖魔女外袍（{robe_hex}）配淡烟熏紫翻折内衬（{lining_hex}）与宽袖口，"
                        f"内搭洁白翻领衬衫、暖金黄色领结（{gold_hex}）与深色百褶短裙，脚穿修身深色中筒皮靴，布料层次利落自然。"
                    ),
                    "default": True,
                    "linked_refs": ["classic_full"],
                },
                {
                    "id": "travel_trench",
                    "label": "秋日旅人轻风衣",
                    "prompt": "雾感浅燕麦与灰紫拼接的轻盈短款双排扣风衣，内搭柔和米白针织高领与细格纹短裙，细节克制耐看，带复古旅行手账的文艺气息。",
                },
                {
                    "id": "starlight_academy",
                    "label": "星象学院轻礼服",
                    "prompt": "修身灰紫细呢短款学院西装外套配浅金细滚边，内搭轻盈荷叶立领白衬衫与深蓝紫丝带领结，搭配层次分明的深紫百褶裙与小皮鞋。",
                },
                {
                    "id": "afternoon_cafe",
                    "label": "午后咖啡馆针织私服",
                    "prompt": "柔软低饱和薰衣草灰宽松落肩针织开衫，内搭象牙白蕾丝边衬衫与细丝带，配高腰亚麻感A字短裙，日常松弛有生活气息。",
                },
                {
                    "id": "botanical_dress",
                    "label": "花房轻纱连衣裙",
                    "prompt": "轻盈通透的浅丁香紫与奶白拼接多层雪纺连衣裙，泡泡短袖配细腰带与淡雅植物刺绣下摆，层次柔美但不繁杂。",
                },
                {
                    "id": "antique_bookstore",
                    "label": "古董书店文艺穿搭",
                    "prompt": "深可可灰格纹马甲叠穿宽松灯笼袖米白衬衫，细巧复古领饰与垂感百褶中裙，知性克制、色彩温润协调。",
                },
                {
                    "id": "blank_custom",
                    "label": "留空（自由输入或 AI Roll）",
                    "prompt": "",
                },
            ],
            "accessories": [
                {
                    "id": "witch_hat",
                    "label": "经典宽檐魔女帽",
                    "prompt": f"佩戴原版宽檐深紫黑尖顶魔女帽，帽檐微斜自然服帖，绕有淡樱粉缎带（{pink_hex}）与精致小金色吊饰。",
                    "default_enabled": False,
                    "linked_refs": ["classic_hat"],
                },
                {
                    "id": "witch_brooch",
                    "label": "星形魔女胸针",
                    "prompt": "左胸领口别着原版古铜金色镂空星形魔女胸针，下方垂有三枚清澈蓝色水滴宝石吊坠。",
                    "default_enabled": False,
                    "linked_refs": ["classic_brooch"],
                },
            ],
        },
        "presets": [
            {
                "id": "free_dressup_base",
                "label": "自由换装基底（去模板）",
                "hairstyle_id": "free_loose_waves",
                "outfit_id": "blank_custom",
                "accessory_ids": [],
                "reference_ids": ["face_anchor", "body_proportion_anchor"],
                "use_live2d_framing": True,
            },
            {
                "id": "classic_witch_canon",
                "label": "经典魔女（原版复刻）",
                "hairstyle_id": "classic_braid_long",
                "outfit_id": "classic_witch",
                "accessory_ids": ["witch_hat", "witch_brooch"],
                "reference_ids": [
                    "face_anchor",
                    "body_proportion_anchor",
                    "classic_full",
                    "classic_hat",
                    "classic_brooch",
                ],
                "use_live2d_framing": True,
            },
            {
                "id": "free_illustration_canvas",
                "label": "自由插画模式（解除站姿）",
                "hairstyle_id": "free_loose_waves",
                "outfit_id": "blank_custom",
                "accessory_ids": [],
                "reference_ids": ["face_anchor", "body_proportion_anchor", "classic_palette"],
                "use_live2d_framing": False,
            },
        ],
    }

    out_zip.parent.mkdir(parents=True, exist_ok=True)
    tmp_zip = out_zip.with_suffix(".zip.tmp")
    with zipfile.ZipFile(tmp_zip, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=6) as zout:
        zout.writestr("kit.json", json.dumps(kit_manifest, ensure_ascii=False, indent=2))
        for rel, data in files.items():
            zout.writestr(rel, data)
    os.replace(tmp_zip, out_zip)

    print(
        f"[OK] Built native Character Identity Kit: {out_zip} "
        f"(refs={len(references)}, hairstyles={len(kit_manifest['modules']['hairstyles'])}, "
        f"outfits={len(kit_manifest['modules']['outfits'])}, accessories={len(kit_manifest['modules']['accessories'])})"
    )


def main() -> int:
    parser = argparse.ArgumentParser(
        description="Build a native, non-templated .elaina-kit.zip from a layered avatar directory."
    )
    parser.add_argument("avatar_dir", help="Path to Characters/<Char>/Avatars/<avatar_id>")
    parser.add_argument("-o", "--output", required=True, help="Output .elaina-kit.zip path")
    parser.add_argument("--id", dest="kit_id", default=None, help="Optional kit id override")
    args = parser.parse_args()

    build_kit_from_avatar(Path(args.avatar_dir), Path(args.output), kit_id=args.kit_id)
    return 0


if __name__ == "__main__":
    sys.exit(main())
