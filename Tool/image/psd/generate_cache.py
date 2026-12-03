import sys
import json
import shutil
from pathlib import Path


def authored_mouth_bounds(non_transparent, layer_width: int, layer_height: int):
    """Ignore detached alpha specks only when they make a mouth crop implausibly large."""
    ys, xs = non_transparent
    if len(xs) == 0 or len(xs) > 10000:
        return None
    span = max(int(xs.max() - xs.min()), int(ys.max() - ys.min()))
    if span <= max(128, int(max(layer_width, layer_height) * 0.25)):
        return None

    remaining = set(zip(xs.tolist(), ys.tolist()))
    largest = []
    while remaining:
        pending = [remaining.pop()]
        component = []
        while pending:
            x, y = pending.pop()
            component.append((x, y))
            for dx in (-1, 0, 1):
                for dy in (-1, 0, 1):
                    neighbor = (x + dx, y + dy)
                    if neighbor in remaining:
                        remaining.remove(neighbor)
                        pending.append(neighbor)
        if len(component) > len(largest):
            largest = component

    if len(largest) < len(xs) * 0.9:
        return None
    return (
        min(x for x, _ in largest), min(y for _, y in largest),
        max(x for x, _ in largest), max(y for _, y in largest),
    )


def split_collar_around_neck(psd_path: Path, build_dir: Path, manifest_layers: list):
    """Split a high-collar topwear layer into collar-back (behind neck) and front (above neck)
    using sibling depth maps when available, avoiding skin-on-skin open-chest outfits."""
    import numpy as np
    from PIL import Image

    raw_dir = psd_path.parent / psd_path.stem
    top_depth_path = raw_dir / "topwear_depth.png"
    neck_depth_path = raw_dir / "neck_depth.png"
    if not (top_depth_path.exists() and neck_depth_path.exists()):
        return

    neck_idx = next(
        (i for i, l in enumerate(manifest_layers) if l["name"].lower().strip() == "neck"),
        None,
    )
    if neck_idx is None:
        return
    neck = manifest_layers[neck_idx]

    # Skip if the PSD already has a topwear layer placed behind the neck.
    has_top_behind_neck = any(
        l["name"].lower().strip() == "topwear" and l["z_index"] < neck["z_index"]
        for l in manifest_layers
    )
    if has_top_behind_neck:
        return

    top_idx = next(
        (
            i
            for i, l in enumerate(manifest_layers)
            if l["name"].lower().strip() == "topwear" and l["z_index"] > neck["z_index"]
        ),
        None,
    )
    if top_idx is None:
        return
    top = manifest_layers[top_idx]

    x0 = max(int(neck["x"]) - 2, int(top["x"]))
    x1 = min(int(neck["x"]) + int(neck["width"]) + 2, int(top["x"]) + int(top["width"]))
    y0 = max(int(neck["y"]), int(top["y"]))
    y1 = min(int(neck["y"]) + int(neck["height"]), int(top["y"]) + int(top["height"]))
    if x1 <= x0 or y1 <= y0:
        return

    td = np.array(Image.open(top_depth_path).convert("L"))
    nd = np.array(Image.open(neck_depth_path).convert("L"))
    t_arr = np.array(Image.open(build_dir / top["filename"]).convert("RGBA"))
    n_arr = np.array(Image.open(build_dir / neck["filename"]).convert("RGBA"))

    th, tw = t_arr.shape[:2]
    nh, nw = n_arr.shape[:2]
    dh, dw = td.shape[:2]
    raw_mask = np.zeros((th, tw), dtype=np.float32)

    cx0 = max(0, x0)
    cx1 = min(dw, x1)
    cy0 = max(0, y0)
    cy1 = min(dh, y1)
    if cx1 <= cx0 or cy1 <= cy0:
        return

    for cy in range(cy0, cy1):
        ty = cy - int(top["y"])
        ny = cy - int(neck["y"])
        if not (0 <= ty < th and 0 <= ny < nh):
            continue
        for cx in range(cx0, cx1):
            tx = cx - int(top["x"])
            nx = cx - int(neck["x"])
            if not (0 <= tx < tw and 0 <= nx < nw):
                continue
            if t_arr[ty, tx, 3] > 0 and n_arr[ny, nx, 3] > 8:
                if int(td[cy, cx]) >= int(nd[cy, cx]) - 2:
                    raw_mask[ty, tx] = 1.0

    behind_pts = raw_mask > 0.5
    if int(behind_pts.sum()) < 30:
        return

    # Guard against bare open-chest outfits where topwear behind neck is skin-colored.
    neck_opaque = n_arr[..., 3] > 128
    if int(neck_opaque.sum()) == 0:
        return
    neck_median_rgb = np.median(n_arr[neck_opaque][:, :3], axis=0)
    behind_rgb = np.median(t_arr[behind_pts][:, :3], axis=0)
    rgb_dist = float(np.linalg.norm(behind_rgb - neck_median_rgb))
    if rgb_dist < 75.0:
        return

    # 3x3 box feather so the front collar rim transitions cleanly with zero 1px fringe.
    padded = np.pad(raw_mask, 1, mode="edge")
    soft_mask = (
        padded[:-2, :-2] + padded[:-2, 1:-1] + padded[:-2, 2:]
        + padded[1:-1, :-2] + padded[1:-1, 1:-1] + padded[1:-1, 2:]
        + padded[2:, :-2] + padded[2:, 1:-1] + padded[2:, 2:]
    ) / 9.0

    back_arr = t_arr.copy()
    front_arr = t_arr.copy()
    back_arr[..., 3] = np.clip(np.round(t_arr[..., 3].astype(np.float32) * soft_mask), 0, 255).astype(np.uint8)
    front_arr[..., 3] = np.clip(np.round(t_arr[..., 3].astype(np.float32) * (1.0 - soft_mask)), 0, 255).astype(np.uint8)

    # Crop tight bounding box for collar-back slice (with 4px padding).
    by, bx = np.where(back_arr[..., 3] > 0)
    if by.size == 0:
        return
    by0 = max(0, int(by.min()) - 4)
    by1 = min(th - 1, int(by.max()) + 4)
    bx0 = max(0, int(bx.min()) - 4)
    bx1 = min(tw - 1, int(bx.max()) + 4)

    back_crop = back_arr[by0 : by1 + 1, bx0 : bx1 + 1]
    back_filename = f"collar_behind_{top['filename']}"
    Image.fromarray(back_crop, "RGBA").save(build_dir / back_filename, "PNG")
    Image.fromarray(front_arr, "RGBA").save(build_dir / top["filename"], "PNG")

    insert_z = neck["z_index"]
    for layer_entry in manifest_layers:
        if layer_entry["z_index"] >= insert_z:
            layer_entry["z_index"] += 1

    manifest_layers.insert(
        neck_idx,
        {
            "name": "topwear-behind",
            "filename": back_filename,
            "width": int(bx1 - bx0 + 1),
            "height": int(by1 - by0 + 1),
            "x": int(top["x"]) + bx0,
            "y": int(top["y"]) + by0,
            "z_index": insert_z,
            "depth": max(float(neck.get("depth", 0.6)) + 0.02, float(top.get("depth", 0.5))),
            "visible": top.get("visible", True),
            "opacity": top.get("opacity", 1.0),
            "blend_mode": top.get("blend_mode", "normal"),
        },
    )


def restore_washed_mouth(psd_path: Path, build_dir: Path, manifest_layers: list):
    """Restore contrast on thin closed-mouth slices whose alpha was underestimated during
    AI PSD matting (max alpha < 245) by sampling the original source illustration against face."""
    import numpy as np
    from PIL import Image

    src_path = psd_path.parent / psd_path.stem / "src_img.png"
    if not src_path.exists():
        return

    mouth = next((l for l in manifest_layers if l["name"].lower().strip() == "mouth"), None)
    face = next((l for l in manifest_layers if l["name"].lower().strip() == "face"), None)
    if mouth is None or face is None:
        return

    mouth_path = build_dir / mouth["filename"]
    face_path = build_dir / face["filename"]
    if not (mouth_path.exists() and face_path.exists()):
        return

    m_arr = np.array(Image.open(mouth_path).convert("RGBA"))
    if int(m_arr[..., 3].max()) >= 245:
        return

    f_arr = np.array(Image.open(face_path).convert("RGBA"))
    s_arr = np.array(Image.open(src_path).convert("RGBA"))
    mh, mw = m_arr.shape[:2]
    fh, fw = f_arr.shape[:2]
    sh, sw = s_arr.shape[:2]

    # Build a 3px-dilated safe gate around existing mouth alpha so we never touch chin/hair.
    orig_a = m_arr[..., 3].astype(np.float32) / 255.0
    gate = np.zeros((mh, mw), dtype=np.float32)
    for dy in range(-3, 4):
        for dx in range(-3, 4):
            wgt = max(0.0, 1.0 - float(np.hypot(dx, dy)) / 3.8)
            if wgt <= 0.0:
                continue
            y0_src = max(0, -dy)
            y1_src = min(mh, mh - dy)
            x0_src = max(0, -dx)
            x1_src = min(mw, mw - dx)
            y0_dst = max(0, dy)
            y1_dst = min(mh, mh + dy)
            x0_dst = max(0, dx)
            x1_dst = min(mw, mw + dx)
            if y1_dst > y0_dst and x1_dst > x0_dst:
                gate[y0_dst:y1_dst, x0_dst:x1_dst] = np.maximum(
                    gate[y0_dst:y1_dst, x0_dst:x1_dst],
                    orig_a[y0_src:y1_src, x0_src:x1_src] * wgt,
                )
    gate = np.clip(gate * 3.5, 0.0, 1.0)

    out_arr = np.zeros_like(m_arr)
    mx0, my0 = int(mouth["x"]), int(mouth["y"])
    fx0, fy0 = int(face["x"]), int(face["y"])
    for y in range(mh):
        cy = my0 + y
        fy = cy - fy0
        if not (0 <= cy < sh and 0 <= fy < fh):
            continue
        for x in range(mw):
            g_val = float(gate[y, x])
            if g_val <= 0.01:
                continue
            cx = mx0 + x
            fx = cx - fx0
            if not (0 <= cx < sw and 0 <= fx < fw):
                continue
            sc = s_arr[cy, cx, :3].astype(np.float32)
            fc = f_arr[fy, fx, :3].astype(np.float32)
            diff = float(np.linalg.norm(fc - sc))
            diff_alpha = min(1.0, max(0.0, (diff - 3.0) / 15.0))
            alpha = max(float(orig_a[y, x]), diff_alpha) * g_val
            if alpha > 0.01:
                out_arr[y, x, :3] = s_arr[cy, cx, :3]
                out_arr[y, x, 3] = int(round(alpha * 255.0))

    Image.fromarray(out_arr, "RGBA").save(mouth_path, "PNG")


def _prefer_above_front_hair(psd_path: Path, build_dir: Path, target: dict, front_hair: dict) -> bool:
    """Compare overlap pixels against sibling src_img.png to determine whether an accessory
    (such as headwear) belongs in front of or behind front hair."""
    import numpy as np
    from PIL import Image

    src_path = psd_path.parent / psd_path.stem / "src_img.png"
    t_path = build_dir / target["filename"]
    fh_path = build_dir / front_hair["filename"]
    if not (src_path.exists() and t_path.exists() and fh_path.exists()):
        return False

    s_arr = np.array(Image.open(src_path).convert("RGBA"))
    t_arr = np.array(Image.open(t_path).convert("RGBA"))
    fh_arr = np.array(Image.open(fh_path).convert("RGBA"))

    x0 = max(0, int(target["x"]), int(front_hair["x"]))
    x1 = min(s_arr.shape[1], int(target["x"]) + int(target["width"]), int(front_hair["x"]) + int(front_hair["width"]))
    y0 = max(0, int(target["y"]), int(front_hair["y"]))
    y1 = min(s_arr.shape[0], int(target["y"]) + int(target["height"]), int(front_hair["y"]) + int(front_hair["height"]))
    if x1 <= x0 or y1 <= y0:
        return False

    s_crop = s_arr[y0:y1, x0:x1, :3].astype(np.float32)
    t_crop = t_arr[y0 - int(target["y"]) : y1 - int(target["y"]), x0 - int(target["x"]) : x1 - int(target["x"])]
    fh_crop = fh_arr[y0 - int(front_hair["y"]) : y1 - int(front_hair["y"]), x0 - int(front_hair["x"]) : x1 - int(front_hair["x"])]
    overlap = (t_crop[..., 3] > 120) & (fh_crop[..., 3] > 120)
    if int(overlap.sum()) <= 5:
        return False

    err_top = float(np.abs(s_crop[overlap] - t_crop[overlap, :3].astype(np.float32)).mean())
    err_below = float(np.abs(s_crop[overlap] - fh_crop[overlap, :3].astype(np.float32)).mean())
    return err_top < err_below


def enforce_anatomical_layer_order(psd_path: Path, build_dir: Path, manifest_layers: list):
    """Repair common AI depth-sorting Z-order inversions so facial features, glasses,
    eyebrows, necklaces, and headwear render in anatomically faithful order."""
    manifest_layers.sort(key=lambda l: l["z_index"])

    def key_of(layer: dict) -> str:
        return layer["name"].lower().strip()

    # 1. Normalize base back hair blend_mode at bottom of stack.
    for layer in manifest_layers:
        if key_of(layer) == "back hair" and layer.get("blend_mode") == "multiply":
            layer["blend_mode"] = "normal"

    # 2. Keep neckwear (necklaces/ribbons) strictly above neck and topwear, below face/front hair.
    neckwear_layers = [l for l in manifest_layers if key_of(l) == "neckwear"]
    if neckwear_layers:
        anchor_indices = [
            i for i, l in enumerate(manifest_layers) if key_of(l) in {"neck", "topwear"}
        ]
        if anchor_indices:
            for nw in neckwear_layers:
                nw_idx = manifest_layers.index(nw)
                max_anchor = max(
                    i for i, l in enumerate(manifest_layers) if key_of(l) in {"neck", "topwear"}
                )
                if nw_idx < max_anchor:
                    manifest_layers.remove(nw)
                    max_anchor = max(
                        i for i, l in enumerate(manifest_layers) if key_of(l) in {"neck", "topwear"}
                    )
                    manifest_layers.insert(max_anchor + 1, nw)

    # 3. Enforce face feature stack strictly above face and below front hair:
    #    face < nose, mouth < eyewhite < irides < eyelash < eyewear
    face_layer = next((l for l in manifest_layers if key_of(l) == "face"), None)
    if face_layer is not None:
        face_stack_order = (
            "nose", "mouth",
            "eyewhite-r", "eyewhite-l",
            "irides-r", "irides-l",
            "eyelash-r", "eyelash-l",
            "eyewear",
        )
        extracted = []
        for target_name in face_stack_order:
            matched = [l for l in manifest_layers if key_of(l) == target_name]
            for item in matched:
                manifest_layers.remove(item)
                extracted.append(item)
        insert_pos = manifest_layers.index(face_layer) + 1
        for offset, item in enumerate(extracted):
            manifest_layers.insert(insert_pos + offset, item)

    # 4. Place anime eyebrows (soft alpha) gently above front hair so bangs never erase expressions.
    front_hair = next((l for l in manifest_layers if key_of(l) == "front hair"), None)
    eyebrows = [l for l in manifest_layers if key_of(l) in {"eyebrow-r", "eyebrow-l", "eyebrow"}]
    if eyebrows:
        for brow in eyebrows:
            manifest_layers.remove(brow)
        anchor = front_hair if front_hair is not None else face_layer
        if anchor is not None:
            insert_pos = manifest_layers.index(anchor) + 1
            for offset, brow in enumerate(eyebrows):
                manifest_layers.insert(insert_pos + offset, brow)
        else:
            manifest_layers.extend(eyebrows)

    # 5. Lift headwear buried behind face (place above front hair when src_img confirms).
    if face_layer is not None:
        headwear_layers = [l for l in manifest_layers if key_of(l) == "headwear"]
        for hw in headwear_layers:
            if manifest_layers.index(hw) < manifest_layers.index(face_layer):
                manifest_layers.remove(hw)
                if front_hair is not None:
                    fh_pos = manifest_layers.index(front_hair)
                    if _prefer_above_front_hair(psd_path, build_dir, hw, front_hair):
                        manifest_layers.insert(fh_pos + 1, hw)
                    else:
                        manifest_layers.insert(fh_pos, hw)
                else:
                    manifest_layers.append(hw)

    # Re-assign contiguous integer z_index values.
    for new_z, layer in enumerate(manifest_layers):
        layer["z_index"] = new_z


def blend_legwear_footwear_seam(psd_path: Path, build_dir: Path, manifest_layers: list):
    """Eliminate hard AI cut seams across the ankle overlap between legwear and footwear by
    harmonizing unoccluded overlap RGB pixels directly from sibling src_img.png."""
    import numpy as np
    from PIL import Image

    src_path = psd_path.parent / psd_path.stem / "src_img.png"
    if not src_path.exists():
        return

    fw = next((l for l in manifest_layers if l["name"].lower().strip() == "footwear"), None)
    lw = next((l for l in manifest_layers if l["name"].lower().strip() == "legwear"), None)
    if fw is None or lw is None:
        return

    fw_path = build_dir / fw["filename"]
    lw_path = build_dir / lw["filename"]
    if not (fw_path.exists() and lw_path.exists()):
        return

    s_arr = np.array(Image.open(src_path).convert("RGBA"))
    fw_arr = np.array(Image.open(fw_path).convert("RGBA"))
    lw_arr = np.array(Image.open(lw_path).convert("RGBA"))
    sh, sw = s_arr.shape[:2]

    x0 = max(0, max(int(fw["x"]), int(lw["x"])) - 3)
    x1 = min(sw, min(int(fw["x"]) + int(fw["width"]), int(lw["x"]) + int(lw["width"])) + 3)
    y0 = max(0, max(int(fw["y"]), int(lw["y"])) - 3)
    y1 = min(sh, min(int(fw["y"]) + int(fw["height"]), int(lw["y"]) + int(lw["height"])) + 3)
    if x1 <= x0 or y1 <= y0:
        return

    max_z = max(int(fw["z_index"]), int(lw["z_index"]))
    above_layers = []
    for layer in manifest_layers:
        if layer.get("visible", True) and int(layer["z_index"]) > max_z:
            p = build_dir / layer["filename"]
            if p.exists():
                above_layers.append((layer, np.array(Image.open(p).convert("RGBA"))))

    changed = False
    for cy in range(y0, y1):
        fy = cy - int(fw["y"])
        ly = cy - int(lw["y"])
        if not (0 <= fy < fw_arr.shape[0] and 0 <= ly < lw_arr.shape[0]):
            continue
        for cx in range(x0, x1):
            fx = cx - int(fw["x"])
            lx = cx - int(lw["x"])
            if not (0 <= fx < fw_arr.shape[1] and 0 <= lx < lw_arr.shape[1]):
                continue
            if fw_arr[fy, fx, 3] == 0 or lw_arr[ly, lx, 3] == 0:
                continue
            if s_arr[cy, cx, 3] <= 200:
                continue

            occluded = False
            for ab_layer, ab_arr in above_layers:
                ax = cx - int(ab_layer["x"])
                ay = cy - int(ab_layer["y"])
                if 0 <= ax < ab_arr.shape[1] and 0 <= ay < ab_arr.shape[0] and ab_arr[ay, ax, 3] > 20:
                    occluded = True
                    break
            if occluded:
                continue

            fw_arr[fy, fx, :3] = s_arr[cy, cx, :3]
            lw_arr[ly, lx, :3] = s_arr[cy, cx, :3]
            changed = True

    if changed:
        Image.fromarray(fw_arr, "RGBA").save(fw_path, "PNG")
        Image.fromarray(lw_arr, "RGBA").save(lw_path, "PNG")


def publish_cache(build_dir: Path, cache_dir: Path):
    backup_dir = cache_dir.with_name(f"{cache_dir.name}_previous")
    if backup_dir.exists():
        shutil.rmtree(backup_dir)
    if cache_dir.exists():
        cache_dir.rename(backup_dir)
    try:
        build_dir.rename(cache_dir)
    except Exception:
        if backup_dir.exists() and not cache_dir.exists():
            backup_dir.rename(cache_dir)
        raise
    if backup_dir.exists():
        shutil.rmtree(backup_dir)


def generate_cache(skin_path_relative: str, character_id: str = "Elaina", force: bool = False):
    if not skin_path_relative:
        print("Error: No skin path specified")
        sys.exit(1)

    if not character_id or character_id in {".", ".."} or "/" in character_id or "\\" in character_id:
        print("Error: Invalid character id")
        sys.exit(1)

    project_root = Path(__file__).resolve().parent.parent.parent.parent
    psd_path = project_root / "Characters" / character_id / skin_path_relative
    if not psd_path.exists():
        print(f"Error: PSD file not found at {psd_path}")
        sys.exit(1)
        
    cache_dir = psd_path.parent / f"{psd_path.stem}_cache_v3"
    layout_path = cache_dir / "model_layout.json"
    
    # Regenerate if forced, the cache is incomplete, or the PSD/script is newer.
    if cache_dir.exists() and layout_path.exists() and not force:
        try:
            psd_mtime = psd_path.stat().st_mtime
            layout_mtime = layout_path.stat().st_mtime
            script_mtime = Path(__file__).stat().st_mtime
            if psd_mtime <= layout_mtime and script_mtime <= layout_mtime:
                print(f"Cache directory is up-to-date at {cache_dir}")
                return
            else:
                print(f"Cache is stale (PSD mtime: {psd_mtime}, layout mtime: {layout_mtime}, script mtime: {script_mtime}). Regenerating...")
        except Exception as te:
            print(f"Error checking cache mtimes: {te}. Regenerating...")

    if force:
        print(f"Forced cache refresh requested for {psd_path.name}.")

    # Build beside the live cache and publish only after every output succeeds.
    # This prevents a failed forced refresh from destroying the last good cache.
    build_dir = cache_dir.with_name(f"{cache_dir.name}_building")
    if build_dir.exists():
        shutil.rmtree(build_dir)
    print(f"Generating slice package for {psd_path.name} inside {build_dir}...")
    build_dir.mkdir(parents=True, exist_ok=True)
    
    try:
        from psd_tools import PSDImage
        
        psd = PSDImage.open(psd_path)

        supported_blend_modes = {
            "normal", "multiply", "screen", "overlay", "darken", "lighten",
            "color-dodge", "color-burn", "hard-light", "soft-light",
            "difference", "exclusion", "hue", "saturation", "color",
            "luminosity",
        }
        unsupported_layers = []
        for layer in psd:
            blend_mode = layer.blend_mode.name.lower().replace("_", "-")
            if layer.is_group():
                unsupported_layers.append(f"{layer.name}: grouped layers")
            if layer.clipping:
                unsupported_layers.append(f"{layer.name}: clipping layer")
            if blend_mode not in supported_blend_modes:
                unsupported_layers.append(f"{layer.name}: blend mode {blend_mode}")
        if unsupported_layers:
            raise ValueError(
                "PSD contains layer semantics that the Canvas renderer cannot "
                f"faithfully reproduce: {unsupported_layers}"
            )
        
        # Read depth configuration if available
        json_path = psd_path.with_suffix(".psd.json")
        parts = {}
        if json_path.exists():
            try:
                p_data = json.loads(json_path.read_text(encoding="utf-8"))
                parts = p_data.get("parts", {})
            except Exception as je:
                print(f"Error parsing JSON layout: {je}")
                
        import numpy as np

        manifest_layers = []
        for idx, layer in enumerate(psd):
            name_lower = layer.name.replace("\x00", "").lower().strip()
            is_bg = "background" in name_lower or "reference" in name_lower or "画布" in name_lower
            if is_bg or layer.width == 0 or layer.height == 0:
                continue
                
            safe_name = "".join(c for c in layer.name if c.isalnum() or c in ('-', '_')).strip()
            filename = f"{idx:02d}_{safe_name}.png"
            out_path = build_dir / filename
            
            layer_img = layer.topil().convert("RGBA")
            arr = np.array(layer_img)
            alpha = arr[..., 3]
            non_transparent = np.where(alpha > 40)
            
            if non_transparent[0].size > 0 and non_transparent[1].size > 0:
                ymin, ymax = non_transparent[0].min(), non_transparent[0].max()
                xmin, xmax = non_transparent[1].min(), non_transparent[1].max()

                if name_lower == "mouth":
                    mouth_bounds = authored_mouth_bounds(non_transparent, layer.width, layer.height)
                    if mouth_bounds is not None:
                        xmin, ymin, xmax, ymax = mouth_bounds
                
                # Expand bounding box by 15 pixels to protect anti-aliasing and soft edges
                ymin = max(0, ymin - 15)
                ymax = min(layer_img.height - 1, ymax + 15)
                xmin = max(0, xmin - 15)
                xmax = min(layer_img.width - 1, xmax + 15)
                
                layer_img = layer_img.crop((xmin, ymin, xmax + 1, ymax + 1))
                layer_left = int(layer.left + xmin)
                layer_top = int(layer.top + ymin)
                layer_width = int(xmax - xmin + 1)
                layer_height = int(ymax - ymin + 1)
            else:
                layer_left = int(layer.left)
                layer_top = int(layer.top)
                layer_width = int(layer.width)
                layer_height = int(layer.height)
                
            layer_img.save(out_path, "PNG")
            
            # Match layout parts to map depth_median
            depth_val = 0.5
            for p_name, p_val in parts.items():
                if p_name.lower() == name_lower or p_name.lower() in name_lower or name_lower in p_name.lower():
                    depth_val = p_val.get("depth_median", 0.5)
                    break
                    
            manifest_layers.append({
                "name": layer.name.replace("\u0000", "").replace("\x00", "").strip(),
                "filename": filename,
                "width": layer_width,
                "height": layer_height,
                "x": layer_left,
                "y": layer_top,
                "z_index": idx,
                "depth": depth_val,
                "visible": layer.is_visible(),
                "opacity": layer.opacity / 255.0,
                "blend_mode": layer.blend_mode.name.lower().replace("_", "-")
            })
            
        split_collar_around_neck(psd_path, build_dir, manifest_layers)
        restore_washed_mouth(psd_path, build_dir, manifest_layers)
        enforce_anatomical_layer_order(psd_path, build_dir, manifest_layers)
        blend_legwear_footwear_seam(psd_path, build_dir, manifest_layers)

        layout_data = {
            "model_name": psd_path.stem,
            "canvas_width": psd.width,
            "canvas_height": psd.height,
            "layers": manifest_layers
        }
        build_layout_path = build_dir / "model_layout.json"
        build_layout_path.write_text(json.dumps(layout_data, indent=2, ensure_ascii=False), encoding="utf-8")
        print("Slice package generated successfully.")

        # Always rebuild the full composite preview together with the layer package.
        composite_path = build_dir / "src_img.png"
        print(f"Generating transparent composite preview...")
        composite = psd.composite(force=True)
        composite.save(composite_path, "PNG")
        print(f"Composite preview saved to {composite_path}")
        publish_cache(build_dir, cache_dir)
        print(f"Published refreshed cache to {cache_dir}")

    except Exception as e:
        if build_dir.exists():
            shutil.rmtree(build_dir, ignore_errors=True)
        print(f"Failed to generate slice cache: {e}")
        sys.exit(1)

if __name__ == "__main__":
    if len(sys.argv) < 2:
        print("Usage: python generate_cache.py <skin_path_relative> [character_id] [--force]")
        sys.exit(1)
    force_refresh = "--force" in sys.argv[2:]
    positional = [arg for arg in sys.argv[2:] if arg != "--force"]
    generate_cache(sys.argv[1], positional[0] if positional else "Elaina", force_refresh)
