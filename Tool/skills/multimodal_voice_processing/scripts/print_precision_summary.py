import sys
import json
from pathlib import Path

# Reconfigure stdout/stderr for robust Windows terminal print execution
if sys.platform.startswith("win"):
    sys.stdout.reconfigure(encoding='utf-8', errors='replace')
    sys.stderr.reconfigure(encoding='utf-8', errors='replace')

def main():
    meta_path = Path("F:/Elaina/Voice/Elaina/purified_precision/ep01/purified_metadata.json")
    if not meta_path.exists():
        print(f"Error: {meta_path} not found")
        return
        
    with open(meta_path, 'r', encoding='utf-8') as f:
        data = json.load(f)
        
    print("=== PRECISION PURIFICATION & SPEECHBRAIN COGNITIVE SIMILARITY RESULTS ===")
    for idx, s in enumerate(data):
        print(f"\nSegment {idx+1}: \"{s['text']}\" ({s['start']:.2f}s - {s['end']:.2f}s)")
        print(f"  - Pre-purify Similarity:  {s.get('pre_purify_similarity', 0.0):.4f}")
        print(f"  - Post-purify Similarity: {s.get('post_purify_similarity', 0.0):.4f}")
        print(f"  - Similarity Gain:         {s.get('similarity_gain', 0.0):+.4f}")
        print(f"  - Cut Ratio:               {s.get('cut_ratio', 0.0)*100.0:.1f}%")
        print(f"  - Marked for Human Review: {s.get('human_review', False)}")

if __name__ == '__main__':
    main()
