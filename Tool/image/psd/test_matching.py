import os
import numpy as np
from PIL import Image
from scipy.signal import correlate2d

dir_path = r"C:\Users\20476\Pictures\Elaina\Live2D"
立绘_path = os.path.join(dir_path, "立绘.png")
slice_dir = os.path.join(dir_path, "Slices_分层图")

def test():
    # Load 立绘
    print("Loading 立绘...")
    立绘_img = Image.open(立绘_path).convert('RGB')
    立绘_arr = np.array(立绘_img)
    
    # Get a list of slices
    slices = [f for f in os.listdir(slice_dir) if f.endswith('.png')]
    slices.sort(key=lambda x: os.path.getsize(os.path.join(slice_dir, x)), reverse=True)
    
    # Let's pick a medium-large slice to test matching
    test_slice_name = None
    for s in slices:
        # Find a slice that is not the largest one (which might be too large) but around area 5000-20000
        if "area_" in s:
            area = int(s.split("area_")[1].split(".png")[0])
            if 5000 < area < 30000:
                test_slice_name = s
                break
    
    if not test_slice_name:
        test_slice_name = slices[0]
        
    print(f"Testing matching with slice: {test_slice_name}")
    slice_img = Image.open(os.path.join(slice_dir, test_slice_name))
    
    # Get RGB and Alpha channels of slice
    slice_arr = np.array(slice_img)
    slice_rgb = slice_arr[..., :3]
    slice_alpha = slice_arr[..., 3]
    
    # We want to find a sub-region in 立绘 that matches slice_rgb where slice_alpha is 255.
    # To do this efficiently, we can use OpenCV's matchTemplate if cv2 is available, 
    # or write a simple normalized cross-correlation or sum of absolute differences (SAD) in NumPy.
    # Let's see if cv2 is available.
    try:
        import cv2
        print("Using OpenCV for template matching...")
        # Match using SQDIFF_NORMED or CCOEFF_NORMED
        # Since we have alpha mask, we can use mask in matchTemplate if OpenCV version supports it,
        # or we can just match RGB.
        res = cv2.matchTemplate(立绘_arr, slice_rgb, cv2.TM_CCOEFF_NORMED)
        min_val, max_val, min_loc, max_loc = cv2.minMaxLoc(res)
        print(f"Match result: Max Score={max_val:.4f} at location {max_loc}")
        
        # Let's double check by comparing the matched region
        x, y = max_loc
        h, w = slice_rgb.shape[:2]
        matched_region = 立绘_arr[y:y+h, x:x+w]
        
        # Calculate mean absolute error only on non-transparent pixels
        diff = np.abs(matched_region.astype(float) - slice_rgb.astype(float))
        mask_3d = np.repeat(slice_alpha[..., np.newaxis], 3, axis=2) > 0
        mae = np.mean(diff[mask_3d])
        print(f"Mean Absolute Error (MAE) on non-transparent pixels: {mae:.2f}")
    except Exception as e:
        print(f"Error or cv2 not available: {e}")
        # Simple sliding window search in NumPy (only for a small search space to test)
        # Let's do a fast search in NumPy
        print("Using numpy for search...")
        h_l, w_l = 立绘_arr.shape[:2]
        h_s, w_s = slice_rgb.shape[:2]
        
        # Let's downsample or just try a few positions to see if we get an exact match (MAE = 0)
        # To be fast, let's search where background matches
        # Actually, let's see if we can find exact matching pixels.
        pass

if __name__ == "__main__":
    test()
