import os
import numpy as np
from PIL import Image
from scipy.ndimage import label, find_objects

# Paths
dir_path = r"C:\Users\20476\Pictures\Elaina\Live2D"
src_file = os.path.join(dir_path, "分层图.png")
output_dir = os.path.join(dir_path, "Slices_分层图")

def main():
    if not os.path.exists(src_file):
        print(f"Source file not found: {src_file}")
        return

    print(f"Loading {src_file}...")
    img = Image.open(src_file).convert('RGB')
    width, height = img.size
    pixels = np.array(img)

    # Estimate background color from edges
    edge_pixels = []
    for x in range(width):
        edge_pixels.append(pixels[0, x])
        edge_pixels.append(pixels[height - 1, x])
    for y in range(1, height - 1):
        edge_pixels.append(pixels[y, 0])
        edge_pixels.append(pixels[y, width - 1])

    from collections import Counter
    bg_color = Counter(map(tuple, edge_pixels)).most_common(1)[0][0]
    print(f"Detected background color: {bg_color}")

    # Threshold to find non-background pixels
    # Using Euclidean distance in RGB space
    diff = np.sqrt(np.sum((pixels - bg_color) ** 2, axis=2))
    non_bg_mask = diff >= 15  # Tolerance threshold

    print("Labeling connected components (this might take a few seconds)...")
    labeled, num_features = label(non_bg_mask)
    print(f"Detected {num_features} total components.")

    # Find bounding boxes of all components
    slices = find_objects(labeled)

    if not os.path.exists(output_dir):
        os.makedirs(output_dir)
        print(f"Created output directory: {output_dir}")

    min_area = 100  # Ignore components smaller than 100 pixels (noise)
    saved_count = 0

    print("Extracting and saving valid components...")
    for idx, s in enumerate(slices):
        if s is None:
            continue
        
        # Check size of bounding box
        h_slice, w_slice = s
        h_start, h_stop = h_slice.start, h_slice.stop
        w_start, w_stop = w_slice.start, w_slice.stop
        
        w_box = w_stop - w_start
        h_box = h_stop - h_start
        
        # Calculate actual pixels belonging to this feature within the bounding box
        label_id = idx + 1
        feature_mask = labeled[h_slice, w_slice] == label_id
        area = np.sum(feature_mask)
        
        if area < min_area:
            continue  # Filter out noise
            
        # Create transparent image for this component
        comp_pixels = np.zeros((h_box, w_box, 4), dtype=np.uint8)
        
        # Copy RGB values where feature mask is True
        rgb_crop = pixels[h_slice, w_slice]
        comp_pixels[..., :3] = rgb_crop
        comp_pixels[..., 3] = feature_mask.astype(np.uint8) * 255  # Alpha channel (0 or 255)
        
        # Convert to PIL Image and save
        comp_img = Image.fromarray(comp_pixels, 'RGBA')
        slice_name = f"slice_{saved_count + 1:03d}_area_{area}.png"
        comp_img.save(os.path.join(output_dir, slice_name))
        saved_count += 1
        
        if saved_count % 50 == 0 or saved_count == 1:
            print(f"  Saved {saved_count} slices... (Current: {slice_name}, size={w_box}x{h_box})")

    print(f"\nFinished! Sliced {saved_count} parts and saved to: {output_dir}")
    print("These PNGs can be loaded directly as layers in Photoshop using 'File -> Scripts -> Load Files into Stack...'")

if __name__ == "__main__":
    main()
