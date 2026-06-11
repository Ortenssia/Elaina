import sys
import json
from pathlib import Path

def generate_cache(skin_path_relative: str, character_id: str = "Elaina"):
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
    
    # Regenerate if cache doesn't exist, OR if PSD file or script is newer than model_layout.json
    if cache_dir.exists() and layout_path.exists():
        try:
            psd_mtime = psd_path.stat().st_mtime
            layout_mtime = layout_path.stat().st_mtime
            script_mtime = Path(__file__).stat().st_mtime
            if psd_mtime <= layout_mtime and script_mtime <= layout_mtime:
                print(f"Cache directory is up-to-date at {cache_dir}")
                return
            else:
                print(f"Cache is stale (PSD mtime: {psd_mtime}, layout mtime: {layout_mtime}, script mtime: {script_mtime}). Regenerating...")
                # Clear out old png files to prevent leftover stale files from causing name collisions or confusion
                for f in cache_dir.glob("*.png"):
                    try:
                        f.unlink()
                    except Exception:
                        pass
                try:
                    layout_path.unlink()
                except Exception:
                    pass
        except Exception as te:
            print(f"Error checking cache mtimes: {te}. Regenerating...")
        
    print(f"Generating slice package for {psd_path.name} inside {cache_dir}...")
    cache_dir.mkdir(parents=True, exist_ok=True)
    
    try:
        from psd_tools import PSDImage
        
        psd = PSDImage.open(psd_path)
        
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

        # ── Pre-scan: detect orphan composite layers that duplicate split variants ──
        # When a PSD contains both a plain "bottomwear" layer AND "bottomwear-behind"
        # / "bottomwear-front" (or underscore variants), the plain layer is a composite
        # that would overlap and cause visual artifacts. Skip it.
        all_names = []
        for layer in psd:
            raw = layer.name.strip().replace('\x00', '')
            all_names.append(raw.lower().replace('_', '-'))

        skip_indices = set()
        for idx, layer in enumerate(psd):
            raw = layer.name.strip().replace('\x00', '')
            name_lower = raw.lower().replace('_', '-')
            if layer.width == 0 or layer.height == 0:
                continue
            # Check if this plain layer has behind/front split variants
            for prefix in ['bottomwear', 'topwear', 'legwear', 'handwear']:
                if name_lower == prefix and not any(
                    kw in name_lower for kw in ['behind', 'front']
                ):
                    has_behind = any(
                        n.startswith(f'{prefix}-behind')
                        for n in all_names
                    )
                    has_front = any(
                        n.startswith(f'{prefix}-front')
                        for n in all_names
                    )
                    if has_behind and has_front:
                        skip_indices.add(idx)
                        print(
                            f"  Skipping orphan composite layer: "
                            f"'{raw}' (has split variants behind+front)"
                        )
                        break

        manifest_layers = []
        for idx, layer in enumerate(psd):
            if idx in skip_indices:
                continue
            name_lower = layer.name.lower().strip()
            is_bg = "background" in name_lower or "reference" in name_lower or "画布" in name_lower
            if is_bg or layer.width == 0 or layer.height == 0:
                continue
                
            safe_name = "".join(c for c in layer.name if c.isalnum() or c in ('-', '_')).strip()
            filename = f"{idx:02d}_{safe_name}.png"
            out_path = cache_dir / filename
            
            layer_img = layer.topil().convert("RGBA")
            arr = np.array(layer_img)
            alpha = arr[..., 3]
            non_transparent = np.where(alpha > 40)
            
            if non_transparent[0].size > 0 and non_transparent[1].size > 0:
                ymin, ymax = non_transparent[0].min(), non_transparent[0].max()
                xmin, xmax = non_transparent[1].min(), non_transparent[1].max()
                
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
                "visible": layer.is_visible()
            })
            
        layout_data = {
            "model_name": psd_path.stem,
            "canvas_width": psd.width,
            "canvas_height": psd.height,
            "layers": manifest_layers
        }
        layout_path.write_text(json.dumps(layout_data, indent=2, ensure_ascii=False), encoding="utf-8")
        print("Slice package generated successfully.")

        # Generate full composite preview with transparency for wardrobe preview
        composite_path = cache_dir / "src_img.png"
        if not composite_path.exists() or psd_path.stat().st_mtime > composite_path.stat().st_mtime:
            print(f"Generating transparent composite preview...")
            composite = psd.composite(force=True)
            composite.save(composite_path, "PNG")
            print(f"Composite preview saved to {composite_path}")
        else:
            print(f"Composite preview is up-to-date at {composite_path}")

    except Exception as e:
        print(f"Failed to generate slice cache: {e}")
        sys.exit(1)

if __name__ == "__main__":
    if len(sys.argv) < 2:
        print("Usage: python generate_cache.py <skin_path_relative> [character_id]")
        sys.exit(1)
    generate_cache(sys.argv[1], sys.argv[2] if len(sys.argv) > 2 else "Elaina")
