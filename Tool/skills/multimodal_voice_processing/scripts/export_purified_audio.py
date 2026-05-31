#!/usr/bin/env python
# -*- coding: utf-8 -*-
"""Export purified Elaina anime voice dataset.

Reads enriched metadata, filters for segments where final_verdict is True,
and copies the verified WAV files to the 'purified' output folder.
"""

import os
import json
import shutil
import argparse
from pathlib import Path

def main():
    parser = argparse.ArgumentParser(description="Export purified Elaina anime voice clips.")
    parser.add_argument("metadata", type=str, help="Path to metadata_multimodal_enriched.json")
    parser.add_argument("src_dir", type=str, help="Source directory containing source WAV clips")
    parser.add_argument("dst_dir", type=str, help="Destination directory for purified WAV files")
    args = parser.parse_args()
    
    meta_path = Path(args.metadata)
    src_dir = Path(args.src_dir)
    dst_dir = Path(args.dst_dir)
    
    if not meta_path.exists():
        print(f"Error: Enriched metadata {meta_path} not found!")
        return
        
    if not src_dir.exists():
        print(f"Error: Source directory {src_dir} not found!")
        return
        
    print(f"Reading enriched metadata: {meta_path}")
    with open(meta_path, 'r', encoding='utf-8') as f:
        metadata = json.load(f)
        
    # Recreate destination directory
    if dst_dir.exists():
        print(f"Clearing existing destination directory: {dst_dir}")
        shutil.rmtree(dst_dir)
    dst_dir.mkdir(parents=True, exist_ok=True)
    
    kept_count = 0
    dropped_count = 0
    total_kept_duration = 0.0
    total_dropped_duration = 0.0
    
    copied_files = []
    
    for seg in metadata:
        file_name = Path(seg["path"]).name
        src_file = src_dir / file_name
        
        duration = seg.get("duration", seg.get("end", 0.0) - seg.get("start", 0.0))
        
        if seg.get("final_verdict", False):
            if src_file.exists():
                shutil.copy2(src_file, dst_dir / file_name)
                kept_count += 1
                total_kept_duration += duration
                copied_files.append(file_name)
            else:
                print(f"Warning: Source file {src_file.name} not found despite final_verdict=True!")
        else:
            dropped_count += 1
            total_dropped_duration += duration
            
    print("\n" + "="*50)
    print("=== EXPORT PURIFICATION SUMMARY ===")
    print(f"Source Dir: {src_dir.name}")
    print(f"Dest Dir: {dst_dir.name}")
    print(f"Total Segments: {len(metadata)}")
    print(f"Kept Segments: {kept_count} ({total_kept_duration/60.0:.2f} minutes)")
    print(f"Dropped Segments: {dropped_count} ({total_dropped_duration/60.0:.2f} minutes)")
    print(f"Retention Rate: {kept_count / len(metadata) * 100.0:.1f}%")
    print("="*50 + "\n")
    
    # Save a simple manifest list
    manifest_path = dst_dir / "purified_files.json"
    with open(manifest_path, 'w', encoding='utf-8') as f:
        json.dump(copied_files, f, ensure_ascii=False, indent=2)
    print(f"Purified file manifest saved to: {manifest_path}")

if __name__ == "__main__":
    main()
