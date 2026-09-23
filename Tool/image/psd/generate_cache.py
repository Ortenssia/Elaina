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
