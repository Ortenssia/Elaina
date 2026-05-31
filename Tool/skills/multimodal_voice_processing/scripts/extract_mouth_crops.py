#!/usr/bin/env python
# -*- coding: utf-8 -*-
"""Visual Active Speaker Crop and Optical Flow Evaluator.

This script opens a video file, navigates to target speech timestamps,
detects faces using OpenCV, crops the mouth area, and computes the motion energy
(optical flow / frame difference) in the mouth box to evaluate active speaker likelihood.
"""
import os
import sys
import json
import argparse
from pathlib import Path
import cv2
import numpy as np


def detect_and_crop_mouth(frame: np.ndarray, face_cascade) -> np.ndarray | None:
    """Detect face, estimate mouth region, and crop."""
    gray = cv2.cvtColor(frame, cv2.COLOR_BGR2GRAY)
    faces = face_cascade.detectMultiScale(gray, scaleFactor=1.1, minNeighbors=5, minSize=(60, 60))
    
    if len(faces) == 0:
        return None
        
    # Assume the largest detected face is the target
    faces = sorted(faces, key=lambda f: f[2] * f[3], reverse=True)
    x, y, w, h = faces[0]
    
    # Estimate mouth region: bottom 35% of the face, centered horizontally
    mouth_y1 = int(y + h * 0.65)
    mouth_y2 = int(y + h * 0.95)
    mouth_x1 = int(x + w * 0.25)
    mouth_x2 = int(x + w * 0.75)
    
    mouth_crop = frame[mouth_y1:mouth_y2, mouth_x1:mouth_x2]
    return mouth_crop


def compute_motion_energy(prev_gray: np.ndarray, curr_gray: np.ndarray) -> float:
    """Calculate average magnitude of dense optical flow (Farneback) inside mouth crop."""
    flow = cv2.calcOpticalFlowFarneback(
        prev_gray, curr_gray, None,
        pyr_scale=0.5, levels=3, winsize=15,
        iterations=3, poly_n=5, poly_sigma=1.2, flags=0
    )
    magnitude, angle = cv2.cartToPolar(flow[..., 0], flow[..., 1])
    return float(np.mean(magnitude))


def evaluate_segment_speaking(video_path: Path, start_sec: float, end_sec: float, face_cascade, output_dir: Path, segment_id: str) -> float:
    """Assess active speaker score (average mouth optical flow energy) for a timestamp range."""
    cap = cv2.VideoCapture(str(video_path))
    if not cap.isOpened():
        print(f"Error opening video: {video_path}")
        return 0.0
        
    fps = cap.get(cv2.CAP_PROP_FPS)
    start_frame = int(start_sec * fps)
    end_frame = int(end_sec * fps)
    
    cap.set(cv2.CAP_PROP_POS_FRAMES, start_frame)
    
    prev_mouth_gray = None
    motion_scores = []
    
    frame_idx = start_frame
    frame_skip = 3  # Process every 3rd frame for speed (approx 8-10 FPS)
    
    while frame_idx <= end_frame:
        ret, frame = cap.read()
        if not ret:
            break
            
        if (frame_idx - start_frame) % frame_skip != 0:
            frame_idx += 1
            continue
            
        # Downscale frame for major speedup in face detection
        h, w = frame.shape[:2]
        scale = 480 / w
        frame_small = cv2.resize(frame, (480, int(h * scale)))
            
        mouth_crop = detect_and_crop_mouth(frame_small, face_cascade)
        if mouth_crop is not None:
            # Resize to standardized size for consistent flow magnitude scale
            mouth_crop_std = cv2.resize(mouth_crop, (80, 50))
            curr_gray = cv2.cvtColor(mouth_crop_std, cv2.COLOR_BGR2GRAY)
            
            if prev_mouth_gray is not None:
                energy = compute_motion_energy(prev_mouth_gray, curr_gray)
                motion_scores.append(energy)
                
            prev_mouth_gray = curr_gray
            
            # Save a diagnostic visual sample for the middle frame
            if frame_idx == (start_frame + end_frame) // 2 or (frame_idx - start_frame) <= frame_skip:
                diag_path = output_dir / f"{segment_id}_mouth.png"
                cv2.imwrite(str(diag_path), mouth_crop)
                
        frame_idx += 1
        
    cap.release()
    
    if not motion_scores:
        return 0.0
        
    # Return average motion energy across the active speech window
    return float(np.mean(motion_scores))


def process_video_diarization(video_path: Path, metadata_path: Path, output_dir: Path):
    """Iterate through segments in metadata, compute speaker scores, and write diagnostic crops."""
    output_dir.mkdir(parents=True, exist_ok=True)
    
    # Locate or download specialized anime face cascade
    resources_dir = Path(__file__).resolve().parents[1] / "resources"
    resources_dir.mkdir(parents=True, exist_ok=True)
    cascade_path = resources_dir / "lbpcascade_animeface.xml"
    
    if not cascade_path.exists():
        print(f"Downloading specialized anime face cascade from GitHub to {cascade_path}...")
        url = "https://raw.githubusercontent.com/nagadomi/lbpcascade_animeface/master/lbpcascade_animeface.xml"
        try:
            import urllib.request
            urllib.request.urlretrieve(url, str(cascade_path))
            print("Successfully downloaded lbpcascade_animeface.xml!")
        except Exception as e:
            print(f"Warning: Could not download anime face cascade: {e}")
            print("Falling back to standard OpenCV frontal face cascade.")
            cascade_path = Path(cv2.data.haarcascades + 'haarcascade_frontalface_default.xml')
            
    face_cascade = cv2.CascadeClassifier(str(cascade_path))
    if face_cascade.empty():
        print("Error: Could not load face cascade model!")
        sys.exit(1)
        
    print(f"Analyzing video active speaker patterns for: {video_path.name}")
    with open(metadata_path, 'r', encoding='utf-8') as f:
        metadata = json.load(f)
        
    updated_metadata = []
    
    for idx, seg in enumerate(metadata):
        seg_id = f"seg_{idx:04d}"
        print(f"Processing segment {seg_id} ({seg['start']:.2f}s - {seg['end']:.2f}s)...")
        
        # Calculate mouth movement energy
        motion_energy = evaluate_segment_speaking(
            video_path,
            seg['start'],
            seg['end'],
            face_cascade,
            output_dir,
            seg_id
        )
        
        updated_seg = seg.copy()
        updated_seg["visual_motion_energy"] = motion_energy
        # Simple thresholding: if there's motion above baseline, indicate likely speaking
        updated_seg["is_actively_speaking"] = motion_energy > 0.45
        
        print(f"  Mouth Motion Energy: {motion_energy:.4f} (Active: {updated_seg['is_actively_speaking']})")
        updated_metadata.append(updated_seg)
        
    # Save enriched metadata
    out_meta_path = metadata_path.parent / "metadata_visual_enriched.json"
    with open(out_meta_path, 'w', encoding='utf-8') as f:
        json.dump(updated_metadata, f, ensure_ascii=False, indent=2)
    print(f"Enriched metadata saved to: {out_meta_path}")


def main():
    parser = argparse.ArgumentParser(description="Extract active speaker mouth frames and evaluate optical flow.")
    parser.add_argument("video", type=str, help="Path to anime video MP4")
    parser.add_argument("metadata", type=str, help="Path to segment metadata.json")
    parser.add_argument("--output-dir", type=str, default="diagnostics", help="Directory for diagnostic mouth crops")
    args = parser.parse_args()
    
    video_path = Path(args.video)
    meta_path = Path(args.metadata)
    out_dir = Path(args.output_dir)
    
    if not video_path.exists():
        print(f"Error: Video {video_path} not found!")
        sys.exit(1)
    if not meta_path.exists():
        print(f"Error: Metadata {meta_path} not found!")
        sys.exit(1)
        
    process_video_diarization(video_path, meta_path, out_dir)


if __name__ == "__main__":
    main()
