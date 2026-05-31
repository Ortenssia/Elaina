import os
import argparse
import cv2
import numpy as np
from PIL import Image
from psd_tools import PSDImage

# Paths
dir_path = r"C:\Users\20476\Pictures\Elaina\Live2D"
立绘_path = os.path.join(dir_path, "立绘.png")
slice_dir = os.path.join(dir_path, "Slices_分层图")
output_psd_path = os.path.join(dir_path, "伊蕾娜_自动对齐分层.psd")

def main():
    global 立绘_path, slice_dir, output_psd_path
    parser = argparse.ArgumentParser(description="Align see-through slices and create PSD.")
    parser.add_argument("--source", default=立绘_path, help="Source full-body character image.")
    parser.add_argument("--slices", default=slice_dir, help="Directory containing transparent PNG slices.")
    parser.add_argument("--output", default=output_psd_path, help="Output PSD path.")
    args = parser.parse_args()
    立绘_path = args.source
    slice_dir = args.slices
    output_psd_path = args.output

    if not os.path.exists(立绘_path):
        print(f"立绘 not found: {立绘_path}")
        raise SystemExit(1)
    if not os.path.exists(slice_dir):
        print(f"Slice directory not found: {slice_dir}")
        raise SystemExit(1)

    print("Loading target 立绘...")
    立绘_img = Image.open(立绘_path).convert('RGB')
    立绘_arr = np.array(立绘_img)
    w_canvas, h_canvas = 立绘_img.size

    # Convert 立绘 to BGR for OpenCV
    立绘_bgr = cv2.cvtColor(立绘_arr, cv2.COLOR_RGB2BGR)

    # Get list of slice PNGs
    slices = [f for f in os.listdir(slice_dir) if f.endswith('.png')]
    # Sort slices: we can do it by area or by name
    slices.sort()
    
    print(f"Found {len(slices)} slices to align. Creating PSD template...")
    # Create new PSD
    psd = PSDImage.new(mode='RGB', size=(w_canvas, h_canvas))
    
    # 1. Add target 立绘 as a reference background layer at the very bottom (opacity 100 or 50)
    print("Adding reference background layer...")
    bg_layer = psd.create_pixel_layer(立绘_img, name="reference_background", top=0, left=0, opacity=100)
    psd.append(bg_layer)

    matched_count = 0
    low_score_count = 0

    print("Starting automated template matching & alignment...")
    for idx, s_name in enumerate(slices):
        slice_path = os.path.join(slice_dir, s_name)
        slice_img = Image.open(slice_path).convert('RGBA')
        s_w, s_h = slice_img.size

        # If slice is larger than target canvas (unlikely, but safety check)
        if s_w > w_canvas or s_h > h_canvas:
            print(f"  [Skip] Slice {s_name} is larger than canvas.")
            continue

        slice_arr = np.array(slice_img)
        slice_rgb = slice_arr[..., :3]
        slice_alpha = slice_arr[..., 3]

        # Convert slice to BGR for OpenCV
        slice_bgr = cv2.cvtColor(slice_rgb, cv2.COLOR_RGB2BGR)

        # We will use TM_CCORR_NORMED with mask (alpha channel)
        # Using mask allows us to match only the non-transparent part of the slice
        # The mask must be uint8 or float32 and have the same dimensions as the template
        mask = slice_alpha.copy()
        
        # If mask has too few pixels, match without mask or skip
        if np.sum(mask > 0) < 10:
            print(f"  [Skip] Slice {s_name} has almost no visible pixels.")
            continue

        try:
            # OpenCV Template Matching with mask
            res = cv2.matchTemplate(立绘_bgr, slice_bgr, cv2.TM_CCORR_NORMED, mask=mask)
            min_val, max_val, min_loc, max_loc = cv2.minMaxLoc(res)
            
            x, y = max_loc
            score = max_val
            
            # Label layers nicely
            layer_name = s_name.replace(".png", "")
            
            if score < 0.85:
                # If match score is relatively low, it might be a hidden/modified part.
                # We still place it at the best match but log it.
                print(f"  [{idx+1}/{len(slices)}] {s_name} matched at ({x}, {y}) with lower score: {score:.3f}")
                low_score_count += 1
            else:
                print(f"  [{idx+1}/{len(slices)}] {s_name} aligned successfully at ({x}, {y}) [Score: {score:.3f}]")
                matched_count += 1
            
            # Create pixel layer in PSD at matched position (left=x, top=y)
            layer = psd.create_pixel_layer(slice_img, name=layer_name, top=y, left=x, opacity=255)
            psd.append(layer)
            
        except Exception as e:
            print(f"  [Error] Failed to align {s_name}: {e}")

    print("\nSaving the PSD file (this may take a bit for 150+ layers)...")
    os.makedirs(os.path.dirname(output_psd_path), exist_ok=True)
    psd.save(output_psd_path)
    print(f"Successfully generated: {output_psd_path}")
    print(f"Summary: Aligned {matched_count} high-confidence layers, {low_score_count} low-confidence layers.")

if __name__ == "__main__":
    main()
