import os
from PIL import Image
import numpy as np

dir_path = r"C:\Users\20476\Pictures\Elaina\Live2D"
files = ["分层图.png", "立绘.png", "设定图.png"]

for file in files:
    full_path = os.path.join(dir_path, file)
    if not os.path.exists(full_path):
        continue
    
    print(f"\n--- Analyzing {file} ---")
    with Image.open(full_path) as img:
        img_rgb = img.convert('RGB')
        width, height = img_rgb.size
        
        # Get pixels along the edges to estimate background color
        edge_pixels = []
        # Top and bottom edges
        for x in range(width):
            edge_pixels.append(img_rgb.getpixel((x, 0)))
            edge_pixels.append(img_rgb.getpixel((x, height - 1)))
        # Left and right edges
        for y in range(1, height - 1):
            edge_pixels.append(img_rgb.getpixel((0, y)))
            edge_pixels.append(img_rgb.getpixel((width - 1, y)))
            
        # Find most common color in edges
        from collections import Counter
        counter = Counter(edge_pixels)
        bg_color, bg_count = counter.most_common(1)[0]
        percentage = (bg_count / len(edge_pixels)) * 100
        print(f"Estimated Background Color (from edges): {bg_color} ({percentage:.2f}% of edges match)")
        
        # Let's count how many pixels in the entire image match this background color (with some tolerance)
        pixels = np.array(img_rgb)
        # tolerance of 10 in Euclidean distance
        diff = np.sqrt(np.sum((pixels - bg_color) ** 2, axis=2))
        bg_mask = diff < 15
        bg_pixels_count = np.sum(bg_mask)
        total_pixels = width * height
        bg_total_percentage = (bg_pixels_count / total_pixels) * 100
        print(f"Opaque background pixels in entire image: {bg_pixels_count} ({bg_total_percentage:.2f}%)")
        
        # Let's do a simple connected component bounding box detection
        # non-background mask
        non_bg_mask = ~bg_mask
        
        # If the non-background pixels are grouped, let's find some simple stats
        # We can use scipy or a simple scan if scipy isn't installed. Let's see if we can import scipy or cv2.
        has_cv2 = False
        has_scipy = False
        try:
            import cv2
            has_cv2 = True
        except ImportError:
            pass
            
        try:
            from scipy.ndimage import label
            has_scipy = True
        except ImportError:
            pass
            
        if has_cv2:
            print("OpenCV is available. Finding components...")
            # Convert non_bg_mask to uint8
            binary = (non_bg_mask * 255).astype(np.uint8)
            # Find contours
            contours, _ = cv2.findContours(binary, cv2.RETR_EXTERNAL, cv2.CHAIN_APPROX_SIMPLE)
            print(f"Detected {len(contours)} separate parts/contours.")
            # Let's print sizes of top 10 largest contours
            contours_sorted = sorted(contours, key=cv2.contourArea, reverse=True)
            for idx, c in enumerate(contours_sorted[:10]):
                x, y, w, h = cv2.boundingRect(c)
                area = cv2.contourArea(c)
                print(f"  Part {idx+1}: Box: x={x}, y={y}, w={w}, h={h}, Area={area:.1f} pixels")
        elif has_scipy:
            print("Scipy is available. Finding components...")
            labeled, num_features = label(non_bg_mask)
            print(f"Detected {num_features} separate parts/features.")
            # find bounding boxes
            from scipy.ndimage import find_objects
            slices = find_objects(labeled)
            # sort by slice area
            slices_with_area = []
            for s in slices:
                if s is not None:
                    h_slice, w_slice = s
                    area = (h_slice.stop - h_slice.start) * (w_slice.stop - w_slice.start)
                    slices_with_area.append((s, area))
            slices_sorted = sorted(slices_with_area, key=lambda x: x[1], reverse=True)
            for idx, (s, area) in enumerate(slices_sorted[:10]):
                h_slice, w_slice = s
                print(f"  Part {idx+1}: Box: y=[{h_slice.start}:{h_slice.stop}], x=[{w_slice.start}:{w_slice.stop}], Area={area} pixels")
        else:
            print("No OpenCV or Scipy available. Let's find global bounding box of non-background.")
            rows = np.any(non_bg_mask, axis=1)
            cols = np.any(non_bg_mask, axis=0)
            if np.any(rows) and np.any(cols):
                ymin, ymax = np.where(rows)[0][[0, -1]]
                xmin, xmax = np.where(cols)[0][[0, -1]]
                print(f"  Global non-background Box: x=[{xmin}:{xmax}], y=[{ymin}:{ymax}] (w={xmax-xmin}, h={ymax-ymin})")
            else:
                print("  No non-background pixels detected!")
