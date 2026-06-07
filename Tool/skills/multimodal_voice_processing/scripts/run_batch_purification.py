import os
import sys
import json
import shutil
import subprocess
from pathlib import Path

def main():
    proj_dir = Path("F:/Elaina")
    ref_image = proj_dir / "Characters/Elaina/Clothing/私服/私服/src_head.png"
    
    # Define directories
    anime_video_dir = proj_dir / "Voice/Data/Raw/魔女の旅々 动漫"
    anime_meta_dir = proj_dir / "Voice/Data/Process/ecapa/anime"
    anime_post_dir = proj_dir / "Voice/Data/Process/postprocess/anime"
    
    drama_meta_dir = proj_dir / "Voice/Data/Process/ecapa/dramaCD"
    drama_post_dir = proj_dir / "Voice/Data/Process/postprocess/dramaCD"
    
    # Final destination directories
    final_anime_dir = proj_dir / "Voice/Data/Process/segment/anime"
    final_drama_dir = proj_dir / "Voice/Data/Process/segment/dramaCD"
    
    if final_anime_dir.exists():
        shutil.rmtree(final_anime_dir)
    if final_drama_dir.exists():
        shutil.rmtree(final_drama_dir)
        
    final_anime_dir.mkdir(parents=True, exist_ok=True)
    final_drama_dir.mkdir(parents=True, exist_ok=True)
    
    python_exe = "F:/Elaina/.conda/envs/Elaina/python.exe"
    if not Path(python_exe).exists():
        python_exe = "python" # fallback
        
    scripts_dir = Path(__file__).resolve().parent
    precision_script = scripts_dir / "precision_diarization_pipeline.py"
    context_script = scripts_dir / "context_llm_filter.py"
    
    # 1. PROCESS ANIME EPISODES (01 to 12)
    print("\n" + "="*60)
    print("=== PROCESSING ANIME EPISODES (1 to 12) ===")
    print("="*60)
    
    for i in range(1, 13):
        ep_str = f"ep{i:02d}"
        video_name = f"魔女の旅 {i:02d}.mp4"
        video_path = anime_video_dir / video_name
        meta_path = anime_meta_dir / ep_str / "metadata.json"
        src_dir = anime_meta_dir / ep_str
        dst_dir = anime_post_dir / ep_str
        
        if not video_path.exists() or not meta_path.exists():
            print(f"Skipping Anime {ep_str}: video or metadata not found.")
            continue
            
        print(f"\n---> Running Precision Diarization for Anime {ep_str}...")
        cmd = [
            python_exe, str(precision_script),
            str(video_path), str(meta_path), str(ref_image),
            str(src_dir), str(dst_dir),
            "--llm-deepseek", "deepseek-chat",
            "--vlm-image", "qwen-vl-max"
        ]
        
        # Run it synchronously
        subprocess.run(cmd, check=True)
        
    # 2. PROCESS DRAMA CDS (01 to 38)
    print("\n" + "="*60)
    print("=== PROCESSING DRAMA CDS (1 to 38) ===")
    print("="*60)
    
    for i in range(1, 39):
        ep_str = f"ep{i:02d}"
        meta_path = drama_meta_dir / ep_str / "metadata.json"
        dst_dir = drama_post_dir / ep_str
        dst_dir.mkdir(parents=True, exist_ok=True)
        output_meta = dst_dir / "metadata_llm_filtered.json"
        
        if not meta_path.exists():
            print(f"Skipping Drama CD {ep_str}: metadata not found.")
            continue
            
        print(f"\n---> Running Context LLM Filter for Drama CD {ep_str}...")
        # Since it is audio only, we run the context text filter using DeepSeek (provider)
        cmd = [
            python_exe, str(context_script), str(meta_path),
            "--output", str(output_meta),
            "--provider", "deepseek",
            "--model", "deepseek-v4-flash"
        ]
        subprocess.run(cmd, check=True)
        
    # 3. CONSOLIDATE AND EXPORT FINAL DATASET
    print("\n" + "="*60)
    print("=== EXPORTING FINAL PURIFIED DATASET ===")
    print("="*60)
    
    # Export Anime segments
    print("\nConsolidating Anime segments...")
    final_metadata_anime = []
    copied_count_anime = 0
    for i in range(1, 13):
        ep_str = f"ep{i:02d}"
        purified_meta_path = anime_post_dir / ep_str / "purified_metadata.json"
        src_wav_dir = anime_post_dir / ep_str
        
        if not purified_meta_path.exists():
            continue
            
        with open(purified_meta_path, 'r', encoding='utf-8') as f:
            meta = json.load(f)
            
        for seg in meta:
            # Check if it passed visual + text filter
            if seg.get("final_verdict", False):
                filename = Path(seg["path"]).name
                src_file = src_wav_dir / filename
                dst_file = final_anime_dir / f"anime_{ep_str}_{filename}"
                
                if src_file.exists():
                    shutil.copy2(src_file, dst_file)
                    seg_copy = seg.copy()
                    seg_copy["final_path"] = str(dst_file.relative_to(proj_dir))
                    final_metadata_anime.append(seg_copy)
                    copied_count_anime += 1
                    
    # Export Drama CD segments
    print("\nConsolidating Drama CD segments...")
    final_metadata_drama = []
    copied_count_drama = 0
    for i in range(1, 39):
        ep_str = f"ep{i:02d}"
        filtered_meta_path = drama_post_dir / ep_str / "metadata_llm_filtered.json"
        src_wav_dir = drama_meta_dir / ep_str
        
        if not filtered_meta_path.exists():
            continue
            
        with open(filtered_meta_path, 'r', encoding='utf-8') as f:
            meta = json.load(f)
            
        for seg in meta:
            # For dramaCD, everything in filtered metadata passed the LLM check
            filename = Path(seg["path"]).name
            src_file = src_wav_dir / filename
            dst_file = final_drama_dir / f"drama_{ep_str}_{filename}"
            
            if src_file.exists():
                shutil.copy2(src_file, dst_file)
                seg_copy = seg.copy()
                seg_copy["final_path"] = str(dst_file.relative_to(proj_dir))
                final_metadata_drama.append(seg_copy)
                copied_count_drama += 1
                
    # Save Anime metadata & filelist
    global_meta_path_anime = final_anime_dir / "metadata.json"
    with open(global_meta_path_anime, 'w', encoding='utf-8') as f:
        json.dump(final_metadata_anime, f, ensure_ascii=False, indent=2)
        
    training_filelist_path_anime = final_anime_dir / "filelist.txt"
    with open(training_filelist_path_anime, 'w', encoding='utf-8') as f:
        for seg in final_metadata_anime:
            relative_path = seg["final_path"].replace("\\", "/")
            text = seg["text"]
            f.write(f"{relative_path}|{text}\n")
            
    # Save Drama CD metadata & filelist
    global_meta_path_drama = final_drama_dir / "metadata.json"
    with open(global_meta_path_drama, 'w', encoding='utf-8') as f:
        json.dump(final_metadata_drama, f, ensure_ascii=False, indent=2)
        
    training_filelist_path_drama = final_drama_dir / "filelist.txt"
    with open(training_filelist_path_drama, 'w', encoding='utf-8') as f:
        for seg in final_metadata_drama:
            relative_path = seg["final_path"].replace("\\", "/")
            text = seg["text"]
            f.write(f"{relative_path}|{text}\n")
            
    print(f"\nPurification complete!")
    print(f"  Anime: Consolidated {copied_count_anime} purified voice clips into {final_anime_dir}")
    print(f"  Drama CD: Consolidated {copied_count_drama} purified voice clips into {final_drama_dir}")

if __name__ == "__main__":
    main()
