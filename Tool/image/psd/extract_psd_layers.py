import os
import json
from psd_tools import PSDImage

# Paths
PSD_PATH = r"C:\Users\20476\Pictures\Elaina\seethrough_00001_psd_vjemn_1779222953\seethrough_00001.psd"
OUTPUT_DIR = r"F:\Elaina\Vision\Live2D\Elaina_Assets"

def extract_live2d_assets(psd_path, output_dir):
    if not os.path.exists(psd_path):
        print(f"Error: PSD file not found at {psd_path}")
        return

    os.makedirs(output_dir, exist_ok=True)
    print(f"Loading PSD: {psd_path}...")
    psd = PSDImage.open(psd_path)
    
    metadata = {
        "model_name": "Elaina",
        "canvas_width": psd.width,
        "canvas_height": psd.height,
        "layers": []
    }
    
    print("Extracting layers...")
    for idx, layer in enumerate(psd):
        if not layer.is_visible() or layer.width == 0 or layer.height == 0:
            continue
            
        # Clean layer name
        safe_name = "".join(c for c in layer.name if c.isalnum() or c in ('-', '_')).strip()
        filename = f"{idx:02d}_{safe_name}.png"
        out_path = os.path.join(output_dir, filename)
        
        # Export as PNG preserving Alpha
        layer_img = layer.topil()
        layer_img.save(out_path)
        
        # Save positional metadata for Live2D rigging
        metadata["layers"].append({
            "name": layer.name,
            "filename": filename,
            "width": layer.width,
            "height": layer.height,
            "x": layer.left,
            "y": layer.top,
            "z_index": idx
        })
        print(f"  -> Saved {filename} (x={layer.left}, y={layer.top})")
        
    # Save metadata for automatic rigging
    meta_path = os.path.join(output_dir, "model_layout.json")
    with open(meta_path, 'w', encoding='utf-8') as f:
        json.dump(metadata, f, indent=2, ensure_ascii=False)
        
    print(f"\nSuccessfully extracted {len(metadata['layers'])} transparent layers to {output_dir}")
    print(f"Layout metadata saved to {meta_path}")

if __name__ == "__main__":
    extract_live2d_assets(PSD_PATH, OUTPUT_DIR)
