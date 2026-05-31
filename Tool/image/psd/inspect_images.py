import os
from PIL import Image

dir_path = r"C:\Users\20476\Pictures\Elaina\Live2D"
files = ["分层图.png", "立绘.png", "设定图.png"]

print("Starting image inspection...")
for file in files:
    full_path = os.path.join(dir_path, file)
    if os.path.exists(full_path):
        try:
            with Image.open(full_path) as img:
                print(f"File: {file}")
                print(f"  Format: {img.format}")
                print(f"  Size: {img.size}")
                print(f"  Mode: {img.mode}")
                # check if transparent (alpha channel has non-255 values)
                if img.mode in ('RGBA', 'LA') or (img.mode == 'P' and 'transparency' in img.info):
                    has_alpha = True
                    # Let's count some transparent pixels to see if it has actual transparency
                    alpha = img.convert('RGBA').split()[-1]
                    extrema = alpha.getextrema()
                    print(f"  Alpha channel extrema (min, max): {extrema}")
                    if extrema[0] < 255:
                        print("  Contains transparency!")
                    else:
                        print("  Alpha channel is completely opaque (no transparent pixels).")
                else:
                    print("  No alpha channel (completely opaque).")
        except Exception as e:
            print(f"Error opening {file}: {e}")
    else:
        print(f"File not found: {full_path}")
