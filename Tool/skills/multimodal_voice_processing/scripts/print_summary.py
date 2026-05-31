import sys
import json
from pathlib import Path

# Reconfigure stdout/stderr for robust Windows terminal print execution
if sys.platform.startswith("win"):
    sys.stdout.reconfigure(encoding='utf-8', errors='replace')
    sys.stderr.reconfigure(encoding='utf-8', errors='replace')

def main():
    meta_path = Path("F:/Elaina/Voice/Elaina/segments/ep01/metadata_multimodal_enriched.json")
    if not meta_path.exists():
        print(f"Error: {meta_path} not found")
        return
        
    with open(meta_path, 'r', encoding='utf-8') as f:
        data = json.load(f)
        
    dropped = [s for s in data if not s.get('final_verdict', False)]
    kept = [s for s in data if s.get('final_verdict', False)]
    
    print("=== TOP DROPPED SEGMENTS (EXAMPLES) ===")
    for s in dropped[:10]:
        reason = s.get("llm_reason")
        if not s.get("llm_verdict", True):
            reason = f"[Text Rejection] {s.get('llm_reason')}"
        elif not s.get("vlm_verdict", True):
            reason = f"[Visual Rejection] {s.get('vlm_reason')}"
        print(f"- Text: \"{s['text']}\" | Start: {s['start']:.2f}s | Reason: {reason}")
        
    print("\n=== TOP KEPT SEGMENTS (EXAMPLES) ===")
    for s in kept[:8]:
        print(f"- Text: \"{s['text']}\" | Start: {s['start']:.2f}s | Reason: {s['llm_reason']}")

if __name__ == '__main__':
    main()
