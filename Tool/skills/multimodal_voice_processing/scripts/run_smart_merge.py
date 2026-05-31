#!/usr/bin/env python
# -*- coding: utf-8 -*-
"""Smart voice segment merger for Elaina dataset.

Groups adjacent short clips of Elaina chronologically, merges them if the gap
is less than 1.5 seconds, inserts silence in the audio to represent natural pauses,
adds appropriate punctuation (、 or 。) in the text, and names the outputs
distinctly to show if they are 'single' or 'merged'.
"""

import os
import json
import shutil
from pathlib import Path
import soundfile as sf
import numpy as np

def merge_dataset(metadata_path, final_dst_dir, is_anime=True):
    proj_dir = Path("F:/Elaina")
    metadata_path = Path(metadata_path)
    final_dst_dir = Path(final_dst_dir)
    
    if not metadata_path.exists():
        print(f"Error: metadata.json not found at {metadata_path}")
        return []
        
    print(f"\nProcessing {'Anime' if is_anime else 'Drama CD'} metadata...")
    with open(metadata_path, 'r', encoding='utf-8') as f:
        metadata = json.load(f)
        
    # Group segments by episode
    episodes = {}
    for seg in metadata:
        ep = seg.get("episode", "unknown")
        if ep not in episodes:
            episodes[ep] = []
        episodes[ep].append(seg)
        
    if final_dst_dir.exists():
        print(f"Clearing destination directory: {final_dst_dir}")
        shutil.rmtree(final_dst_dir)
    final_dst_dir.mkdir(parents=True, exist_ok=True)
    
    final_metadata = []
    
    single_count = 0
    merged_count = 0
    total_original_clips = len(metadata)
    
    for ep, segs in sorted(episodes.items()):
        # Sort chronologically
        segs.sort(key=lambda x: x["start"])
        
        merged_blocks = []
        current_block = []
        
        for seg in segs:
            if not current_block:
                current_block.append(seg)
            else:
                prev = current_block[-1]
                gap = seg["start"] - prev["end"]
                
                # Check merge criteria:
                # 1. Gap is <= 1.5 seconds
                # 2. Total duration of merged segments is <= 8.5 seconds (to keep VITS training stable)
                current_duration = sum(s["duration"] for s in current_block) + gap
                if gap <= 1.5 and current_duration + seg["duration"] <= 8.5:
                    current_block.append(seg)
                else:
                    merged_blocks.append(current_block)
                    current_block = [seg]
                    
        if current_block:
            merged_blocks.append(current_block)
            
        # Process and write each block
        for block_idx, block in enumerate(merged_blocks):
            if len(block) == 1:
                # 1. SINGLE SEGMENT (NO MERGE)
                seg = block[0]
                src_wav_rel = seg.get("purified_wav_path", seg.get("path"))
                src_wav_path = proj_dir / src_wav_rel
                
                filename = f"{'anime' if is_anime else 'drama'}_{ep}_single_{block_idx:04d}.wav"
                dst_wav_path = final_dst_dir / filename
                
                if src_wav_path.exists():
                    shutil.copy2(src_wav_path, dst_wav_path)
                    
                    seg_copy = seg.copy()
                    seg_copy["final_path"] = str(dst_wav_path.relative_to(proj_dir))
                    seg_copy["is_merged"] = False
                    seg_copy["merged_components"] = 1
                    final_metadata.append(seg_copy)
                    single_count += 1
                else:
                    print(f"Warning: Original file {src_wav_path} not found!")
                    
            else:
                # 2. MERGED SEGMENTS (CONCATENATING MULTIPLE SEGMENTS)
                concatenated_audio = []
                concatenated_text = []
                sr = None
                
                # We want to keep track of start, end, and individual source segments
                block_start = block[0]["start"]
                block_end = block[-1]["end"]
                components_list = []
                
                for i, seg in enumerate(block):
                    src_wav_rel = seg.get("purified_wav_path", seg.get("path"))
                    src_wav_path = proj_dir / src_wav_rel
                    
                    components_list.append(src_wav_path.name)
                    
                    if not src_wav_path.exists():
                        print(f"Warning: Component file {src_wav_path} not found during merge!")
                        continue
                        
                    data, current_sr = sf.read(str(src_wav_path))
                    if sr is None:
                        sr = current_sr
                        
                    # Standardize mono
                    if len(data.shape) > 1:
                        data = np.mean(data, axis=1)
                        
                    # Peak normalization
                    max_val = np.max(np.abs(data))
                    if max_val > 0:
                        data = (data / max_val) * 0.891
                        
                    concatenated_audio.append(data)
                    concatenated_text.append(seg["text"].strip())
                    
                    # If there's a next segment in this block, add silence in between!
                    if i < len(block) - 1:
                        next_seg = block[i+1]
                        gap_sec = next_seg["start"] - seg["end"]
                        
                        # Sanitize gap: cap at 1.0s, minimum 0.1s
                        gap_sec = max(0.1, min(1.0, gap_sec))
                        
                        # Join texts with appropriate punctuation based on pause length
                        # Short pause gets "、", longer pause gets "。"
                        if gap_sec < 0.8:
                            concatenated_text.append("、")
                        else:
                            concatenated_text.append("。")
                            
                        # Generate silence array
                        silence_samples = int(gap_sec * sr)
                        silence = np.zeros(silence_samples)
                        concatenated_audio.append(silence)
                        
                if not concatenated_audio or sr is None:
                    continue
                    
                # Concatenate all waveforms
                full_waveform = np.concatenate(concatenated_audio, axis=0)
                full_text = "".join(concatenated_text)
                
                # Distinct step-based merged name format: anime_epXX_merged_start_end.wav
                filename = f"{'anime' if is_anime else 'drama'}_{ep}_merged_{block_idx:04d}.wav"
                dst_wav_path = final_dst_dir / filename
                
                # Save merged wav file
                sf.write(str(dst_wav_path), full_waveform, sr)
                
                merged_info = {
                    "start": block_start,
                    "end": block_end,
                    "duration": len(full_waveform) / sr,
                    "episode": ep,
                    "text": full_text,
                    "is_merged": True,
                    "merged_components": len(block),
                    "original_components": components_list,
                    "final_path": str(dst_wav_path.relative_to(proj_dir))
                }
                final_metadata.append(merged_info)
                merged_count += 1
                
    # Save the consolidated metadata and training filelist
    global_meta_path = final_dst_dir / "metadata.json"
    with open(global_meta_path, 'w', encoding='utf-8') as f:
        json.dump(final_metadata, f, ensure_ascii=False, indent=2)
        
    training_filelist_path = final_dst_dir / "filelist.txt"
    with open(training_filelist_path, 'w', encoding='utf-8') as f:
        for seg in final_metadata:
            relative_path = seg["final_path"].replace("\\", "/")
            text = seg["text"]
            f.write(f"{relative_path}|{text}\n")
            
    print(f"\nProcessing Complete for {'Anime' if is_anime else 'Drama CD'}!")
    print(f"  Original Clips: {total_original_clips} segments")
    print(f"  Kept as Single: {single_count} clips")
    print(f"  Merged Clips:   {merged_count} clips (each distinctly labeled with 'merged')")
    print(f"  Total Saved:    {single_count + merged_count} files exported to {final_dst_dir}")
    
    return final_metadata

def main():
    proj_dir = Path("F:/Elaina")
    
    # 1. Process Anime
    anime_src_meta = proj_dir / "Voice/Data/Process/segment/anime/metadata.json"
    anime_dst_dir = proj_dir / "Voice/Data/Process/segment_purified/anime"
    merge_dataset(anime_src_meta, anime_dst_dir, is_anime=True)
    
    # 2. Process Drama CD
    drama_src_meta = proj_dir / "Voice/Data/Process/segment/dramaCD/metadata.json"
    drama_dst_dir = proj_dir / "Voice/Data/Process/segment_purified/dramaCD"
    merge_dataset(drama_src_meta, drama_dst_dir, is_anime=False)
    
    # 3. Create combined training list!
    print("\n" + "="*50)
    print("=== ASSEMBLING COMBINED PRE-TRAINING LIST ===")
    print("="*50)
    
    combined_filelist_path = proj_dir / "Voice/Data/Process/segment_purified/combined_filelist.txt"
    
    all_lines = []
    
    # Load anime filelist lines
    anime_fl = anime_dst_dir / "filelist.txt"
    if anime_fl.exists():
        with open(anime_fl, 'r', encoding='utf-8') as f:
            all_lines.extend(f.readlines())
            
    # Load drama filelist lines
    drama_fl = drama_dst_dir / "filelist.txt"
    if drama_fl.exists():
        with open(drama_fl, 'r', encoding='utf-8') as f:
            all_lines.extend(f.readlines())
            
    with open(combined_filelist_path, 'w', encoding='utf-8') as f:
        f.writelines(all_lines)
        
    print(f"\nSUCCESS: Combined purified filelist with {len(all_lines)} items saved to: {combined_filelist_path}")

if __name__ == "__main__":
    main()
