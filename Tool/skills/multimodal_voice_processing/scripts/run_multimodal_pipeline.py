#!/usr/bin/env python
# -*- coding: utf-8 -*-
"""Unified Multimodal Speaker Verification Pipeline.

Combines:
1. LLM dialogue context filtering (via DeepSeek text model)
2. Active speaker detection (OpenCV face/mouth detection + optical flow motion)
3. VLM character identity verification (via Aliyun compatible vision/image models)
"""

import os
import sys
import json
import base64
import argparse
from pathlib import Path
import cv2
import numpy as np
import requests
import concurrent.futures

# Reconfigure stdout/stderr for robust Windows terminal print execution
if sys.platform.startswith("win"):
    sys.stdout.reconfigure(encoding='utf-8', errors='replace')
    sys.stderr.reconfigure(encoding='utf-8', errors='replace')


def load_env_file():
    """Manually parse .env file to avoid external package dependencies."""
    curr = Path(__file__).resolve().parent
    for _ in range(6):
        env_path = curr / ".env"
        if env_path.exists():
            with open(env_path, 'r', encoding='utf-8') as f:
                for line in f:
                    line = line.strip()
                    if not line or line.startswith("#"):
                        continue
                    if "=" in line:
                        k, v = line.split("=", 1)
                        v = v.strip().strip('"').strip("'")
                        os.environ[k.strip()] = v
            break
        curr = curr.parent


# Load environment configuration
load_env_file()


def extract_json_payload(text: str) -> dict:
    """Robustly extract and parse JSON from LLM/VLM text response."""
    text = text.strip()
    try:
        return json.loads(text)
    except Exception:
        pass
        
    start = text.find('{')
    end = text.rfind('}')
    if start != -1 and end != -1 and end > start:
        json_str = text[start:end+1]
        try:
            return json.loads(json_str)
        except Exception:
            pass
            
    raise ValueError(f"Failed to find valid JSON block in content: {text[:100]}...")


def construct_text_prompt(context_lines: list[dict], target_idx: int) -> str:
    """Build a roleplay dialogue context prompt for the LLM."""
    target_line = context_lines[target_idx]
    dialogue_str = ""
    for idx, item in enumerate(context_lines):
        speaker_marker = f"[Line {idx}]"
        if idx == target_idx:
            speaker_marker = f"👉 [Line {idx} (Target)]"
        dialogue_str += f"{speaker_marker}: {item['text']}\n"
        
    prompt = f"""You are an expert script analyzer for the anime "Wandering Witch: The Journey of Elaina" (魔女の旅々).
Your task is to analyze the following dialogue transcript segment and determine if the target line (indicated by 👉) is spoken by the main character, Elaina (イレイナ), or by someone else.

Character Profiles for Context:
1. Elaina (イレイナ) [Standard Translation: 伊蕾娜]:
   - Self-Reference pronoun: Almost always refers to herself using "私" (わたし - Watashi).
   - Highly Flexible Speech Styles:
     a) Public / Formal Speech: Speaks politely and formally (uses desu/masu form: 〜です, 〜ます, 〜ですね, 〜でしょうか) when interacting with strangers, villagers, or customers.
     b) Private / Casual Speech: Speaks informally (using plain verb endings, 〜だ, 〜ね, 〜よ) when talking to close friends/mentors (like Saya or Fran), or when showing annoyance, panic, or raw emotion.
     c) Inner Monologue / Narration: Very frequent voiceover/monologue segments. The tone is calm, highly analytical, literary, often sarcastic, and frequently narcissistic (e.g., complimenting her own beauty and talent: "そう、私です！"). These monologues usually use plain or narrative registers.
   - Core Personality: Calm, intelligent, proud, sharp-tongued, occasionally cynical, but deep down empathetic and curious.
   - Voiced by: Kaede Hondo (本渡楓).
2. Other Characters:
   - Saya (サヤ): Speaks enthusiastically, often using informal, hyperactive, or highly emotional tones. Highly attached to Elaina (often refers to Elaina with high affection).
   - Fran (フラン): Elaina's teacher. Speaks gently, often using relaxed, slightly teasing, maternal or mysterious tones.
   - Amnesia (アムネシア): Speaks formally but has a distinct straightforward style.
   - Various villagers/side characters: Speak informally, coarsely, or in distinct non-polite registers.

--- Dialogue Window ---
{dialogue_str}
----------------------

Analyze the target line: "{target_line['text']}"
Consider the dialogue flow: What was said before, what was said after, and the speech style of the target line.
Does it match Elaina's multi-faceted persona, self-referencing pronoun (私) if present, and her public formal / private casual / narrative speech patterns?

You must output your decision in strict JSON format. Do not write any markdown codeblock or extra text.
Format:
{{
  "is_elaina": true or false,
  "reason": "A brief explanation of why this line matches or does not match Elaina's diverse speech patterns."
}}
"""
    return prompt


def query_text_llm(prompt: str, api_url: str, api_key: str, model: str) -> dict:
    """Query the primary text LLM via compatible API."""
    headers = {
        "Content-Type": "application/json",
        "Authorization": f"Bearer {api_key}"
    }
    data = {
        "model": model,
        "messages": [
            {"role": "system", "content": "You are a precise script analysis assistant. You output strict JSON only."},
            {"role": "user", "content": prompt}
        ],
        "temperature": 0.1,
        "response_format": {"type": "json_object"}
    }
    try:
        response = requests.post(api_url, headers=headers, json=data, timeout=30)
        response.raise_for_status()
        content = response.json()["choices"][0]["message"]["content"]
        return extract_json_payload(content)
    except Exception as e:
        return {"is_elaina": False, "error": str(e), "reason": "Failed to query text LLM, fallback to DROP."}


def encode_image_base64(image_path: Path) -> str:
    """Encode local image file to base64 string."""
    with open(image_path, "rb") as image_file:
        encoded = base64.b64encode(image_file.read()).decode('utf-8')
    ext = image_path.suffix.lower().replace(".", "")
    mime = "image/jpeg" if ext in ["jpg", "jpeg"] else f"image/{ext}"
    return f"data:{mime};base64,{encoded}"


def query_vision_compare(target_img_path: Path, ref_img_path: Path, api_url: str, api_key: str, model: str) -> dict:
    """Send two images to Aliyun vision model to verify character identity."""
    try:
        target_b64 = encode_image_base64(target_img_path)
        ref_b64 = encode_image_base64(ref_img_path)
    except Exception as e:
        return {"is_same_character": False, "error": f"Image read error: {e}", "reason": "Failed to load image files."}
        
    prompt = """Compare these two anime character face crops.
Image 1 is a face crop from a dialogue scene.
Image 2 is the reference face of the main character, Elaina (イレイナ) - characterized by long ash-gray hair, purple eyes, and her witch hat or school uniform.

Determine if the character in Image 1 is the same character as in Image 2 (Elaina).
Consider hair color, eye shape/color, and facial features.

You must output your decision in strict JSON format. Do not write any markdown codeblock or extra text.
Format:
{
  "is_same_character": true or false,
  "confidence": 0.0 to 1.0,
  "reason": "Provide a brief structural explanation (e.g. matching hair/eye color, hair style differences)."
}
"""

    headers = {
        "Content-Type": "application/json",
        "Authorization": f"Bearer {api_key}"
    }
    data = {
        "model": model,
        "messages": [
            {
                "role": "user",
                "content": [
                    {"type": "text", "text": prompt},
                    {"type": "image_url", "image_url": {"url": target_b64}},
                    {"type": "image_url", "image_url": {"url": ref_b64}}
                ]
            }
        ],
        "temperature": 0.1,
        "response_format": {"type": "json_object"}
    }
    try:
        response = requests.post(api_url, headers=headers, json=data, timeout=40)
        response.raise_for_status()
        content = response.json()["choices"][0]["message"]["content"]
        return extract_json_payload(content)
    except Exception as e:
        return {"is_same_character": False, "error": str(e), "reason": f"VLM request failed: {e}"}


def detect_face_and_mouth(frame: np.ndarray, face_cascade):
    """Detect anime face, crop full face, and crop estimated mouth region."""
    gray = cv2.cvtColor(frame, cv2.COLOR_BGR2GRAY)
    faces = face_cascade.detectMultiScale(gray, scaleFactor=1.1, minNeighbors=5, minSize=(60, 60))
    if len(faces) == 0:
        return None, None
    # Use largest face
    faces = sorted(faces, key=lambda f: f[2] * f[3], reverse=True)
    x, y, w, h = faces[0]
    
    face_crop = frame[y:y+h, x:x+w]
    
    # Mouth is bottom 35% of the face, centered horizontally
    mouth_y1 = int(y + h * 0.65)
    mouth_y2 = int(y + h * 0.95)
    mouth_x1 = int(x + w * 0.25)
    mouth_x2 = int(x + w * 0.75)
    mouth_crop = frame[mouth_y1:mouth_y2, mouth_x1:mouth_x2]
    
    return face_crop, mouth_crop


def compute_motion_energy(prev_gray: np.ndarray, curr_gray: np.ndarray) -> float:
    """Calculate average magnitude of dense optical flow (Farneback) inside mouth crop."""
    flow = cv2.calcOpticalFlowFarneback(
        prev_gray, curr_gray, None,
        pyr_scale=0.5, levels=3, winsize=15,
        iterations=3, poly_n=5, poly_sigma=1.2, flags=0
    )
    magnitude, _ = cv2.cartToPolar(flow[..., 0], flow[..., 1])
    return float(np.mean(magnitude))


def evaluate_visuals(video_path: Path, start_sec: float, end_sec: float, face_cascade, output_dir: Path, segment_id: str) -> tuple[float, bool, Path | None]:
    """Calculate mouth movement and extract a diagnostic face crop if actively speaking."""
    cap = cv2.VideoCapture(str(video_path))
    if not cap.isOpened():
        return 0.0, False, None
        
    fps = cap.get(cv2.CAP_PROP_FPS)
    start_frame = int(start_sec * fps)
    end_frame = int(end_sec * fps)
    
    cap.set(cv2.CAP_PROP_POS_FRAMES, start_frame)
    
    prev_mouth_gray = None
    motion_scores = []
    
    frame_idx = start_frame
    frame_skip = 3
    
    best_face_crop = None
    best_face_idx = -1
    
    while frame_idx <= end_frame:
        ret, frame = cap.read()
        if not ret:
            break
            
        if (frame_idx - start_frame) % frame_skip != 0:
            frame_idx += 1
            continue
            
        h, w = frame.shape[:2]
        scale = 480 / w
        frame_small = cv2.resize(frame, (480, int(h * scale)))
        
        face_crop, mouth_crop = detect_face_and_mouth(frame_small, face_cascade)
        if face_crop is not None and mouth_crop is not None:
            mouth_crop_std = cv2.resize(mouth_crop, (80, 50))
            curr_gray = cv2.cvtColor(mouth_crop_std, cv2.COLOR_BGR2GRAY)
            
            if prev_mouth_gray is not None:
                energy = compute_motion_energy(prev_mouth_gray, curr_gray)
                motion_scores.append(energy)
                
            prev_mouth_gray = curr_gray
            
            # Keep middle frame or first face crop
            if best_face_crop is None or frame_idx == (start_frame + end_frame) // 2:
                best_face_crop = face_crop
                best_face_idx = frame_idx
                
        frame_idx += 1
        
    cap.release()
    
    if not motion_scores:
        return 0.0, False, None
        
    avg_energy = float(np.mean(motion_scores))
    is_actively_speaking = avg_energy > 0.45
    
    face_path = None
    if is_actively_speaking and best_face_crop is not None:
        face_path = output_dir / f"{segment_id}_face.png"
        cv2.imwrite(str(face_path), best_face_crop)
        
    return avg_energy, is_actively_speaking, face_path


def main():
    parser = argparse.ArgumentParser(description="Unified Multimodal Speaker Verification Pipeline.")
    parser.add_argument("video", type=str, help="Path to anime video MP4")
    parser.add_argument("metadata", type=str, help="Path to initial segment metadata.json")
    parser.add_argument("ref_image", type=str, help="Path to Elaina reference face image")
    
    # Model Configurations
    parser.add_argument("--text-provider", type=str, default="deepseek", choices=["deepseek", "aliyun"], help="Text LLM provider")
    parser.add_argument("--text-model", type=str, default="deepseek-v4-pro", help="Text LLM model name")
    parser.add_argument("--vision-model", type=str, default="qwen3.5-omni-plus-2026-03-15", help="Aliyun visual model name")
    
    parser.add_argument("--output", type=str, default=None, help="Path to save enriched output metadata.json")
    parser.add_argument("--output-dir", type=str, default="diagnostics", help="Directory for diagnostic visual crops")
    parser.add_argument("--max-segments", type=int, default=None, help="Process up to a maximum number of segments for testing")
    args = parser.parse_args()
    
    video_path = Path(args.video)
    meta_path = Path(args.metadata)
    ref_path = Path(args.ref_image)
    out_dir = Path(args.output_dir)
    out_dir.mkdir(parents=True, exist_ok=True)
    
    if not video_path.exists():
        print(f"Error: Video file {video_path} not found!")
        sys.exit(1)
    if not meta_path.exists():
        print(f"Error: Metadata file {meta_path} not found!")
        sys.exit(1)
    if not ref_path.exists():
        print(f"Error: Reference image {ref_path} not found!")
        sys.exit(1)
        
    # Set up endpoints
    if args.text_provider == "deepseek":
        text_url = os.environ.get("MAINMODELAPI_BASE_URL", "https://api.deepseek.com")
        text_key = os.environ.get("MAINMODELAPI_API_KEY", "")
    else:
        text_url = os.environ.get("MULTIMODELAPI_BASE_URL", os.environ.get("SPEECHAPI_BASE_URL", "https://dashscope.aliyuncs.com/compatible-mode/v1"))
        text_key = os.environ.get("MULTIMODELAPI_API_KEY", os.environ.get("SPEECHAPI_API_KEY", ""))
        
    vision_url = os.environ.get("MULTIMODELAPI_BASE_URL", os.environ.get("SPEECHAPI_BASE_URL", "https://dashscope.aliyuncs.com/compatible-mode/v1"))
    vision_key = os.environ.get("MULTIMODELAPI_API_KEY", os.environ.get("SPEECHAPI_API_KEY", ""))
    
    # Correct suffixes for completions
    def format_chat_url(base):
        if base.endswith("/v1") or base.endswith("/v1/"):
            return f"{base.rstrip('/')}/chat/completions"
        return f"{base.rstrip('/')}/v1/chat/completions"
        
    text_api_url = format_chat_url(text_url)
    vision_api_url = format_chat_url(vision_url)
    
    if not text_key:
        print(f"Error: API Key for text provider '{args.text_provider}' not found in environment!")
        sys.exit(1)
    if not vision_key:
        print("Error: API Key for vision provider (Aliyun) not found in environment!")
        sys.exit(1)
        
    print("\n" + "="*50)
    print("=== STARTING UNIFIED MULTIMODAL SPEAKER DIARIZATION ===")
    print(f"Video: {video_path.name}")
    print(f"Metadata: {meta_path.name}")
    print(f"Text Model: {args.text_provider.upper()} | {args.text_model}")
    print(f"Vision Model: ALIYUN | {args.vision_model}")
    print(f"Reference Image: {ref_path.name}")
    print("="*50 + "\n")
    
    # Load anime face cascade
    resources_dir = Path(__file__).resolve().parents[1] / "resources"
    cascade_path = resources_dir / "lbpcascade_animeface.xml"
    if not cascade_path.exists():
        print("Downloading specialized anime face cascade...")
        url = "https://raw.githubusercontent.com/nagadomi/lbpcascade_animeface/master/lbpcascade_animeface.xml"
        try:
            import urllib.request
            urllib.request.urlretrieve(url, str(cascade_path))
        except Exception as e:
            print(f"Download failed: {e}. Falling back to default frontal face cascade.")
            cascade_path = Path(cv2.data.haarcascades + 'haarcascade_frontalface_default.xml')
            
    face_cascade = cv2.CascadeClassifier(str(cascade_path))
    
    with open(meta_path, 'r', encoding='utf-8') as f:
        metadata = json.load(f)
        
    # Sort segments chronologically
    metadata.sort(key=lambda x: x['start'])
    if args.max_segments:
        metadata = metadata[:args.max_segments]
        print(f"Limiting execution to first {len(metadata)} segments for testing.")
        
    # --- PHASE 1: TEXT-BASED DIALOGUE FILTERING (Batched Context) ---
    print(f"\n--- Phase 1: Text-Based Dialogue Filtering ({len(metadata)} segments) ---")
    
    def query_dialogue_context_batch_multimodal(meta_list, api_url, api_key, model, batch_size=100):
        results = [None] * len(meta_list)
        batches = []
        for start_idx in range(0, len(meta_list), batch_size):
            end_idx = min(len(meta_list), start_idx + batch_size)
            batches.append((start_idx, end_idx))
            
        for start_idx, end_idx in batches:
            print(f"  [Text LLM] Sending batch {start_idx} to {end_idx - 1} ({end_idx - start_idx} lines) to LLM...")
            batch_items = meta_list[start_idx:end_idx]
            
            dialogue_lines = []
            for local_idx, item in enumerate(batch_items):
                global_idx = start_idx + local_idx
                
                def fmt_time(sec):
                    m = int(sec // 60)
                    s = sec % 60
                    return f"{m:02d}:{s:05.2f}"
                    
                start_str = fmt_time(item.get("start", 0.0))
                end_str = fmt_time(item.get("end", 0.0))
                sim = item.get("similarity", 0.0)
                ref_match = item.get("ref_match", "unknown")
                
                line_prefix = f"[Line ID {global_idx}] [Time: {start_str} - {end_str}] [Voice similarity: {sim:.3f} (Ref: {ref_match})]"
                dialogue_lines.append(f"{line_prefix}: {item['text']}")
            dialogue_str = "\n".join(dialogue_lines)
            prompt = f"""You are an expert script analyzer for the anime "Wandering Witch: The Journey of Elaina" (魔女の旅々).
Your task is to analyze the following chronological dialogue transcript of a scene/episode and identify which lines are spoken by the main character, Elaina (イレイナ).

Character Profiles for Context:
1. Elaina (イレイナ) [Standard Translation: 伊蕾娜]:
   - Self-Reference pronoun: Almost always refers to herself using "私" (わたし - Watashi).
   - Highly Flexible Speech Styles:
     a) Public / Formal Speech: Speaks politely and formally (uses desu/masu form: 〜です, 〜ます, 〜ですね, 〜でしょうか) when interacting with strangers, villagers, or customers.
     b) Private / Casual Speech: Speaks informally (using plain verb endings, 〜だ, 〜ね, 〜よ) when talking to close friends/mentors (like Saya or Fran), or when showing annoyance, panic, or raw emotion.
     c) Inner Monologue / Narration: Very frequent voiceover/monologue segments. The tone is calm, highly analytical, literary, often sarcastic, and frequently narcissistic (e.g., complimenting her own beauty and talent: "そう、私です！"). These monologues usually use plain or narrative registers.
   - Core Personality: Calm, intelligent, proud, sharp-tongued, occasionally cynical, but deep down empathetic and curious.
   - Voiced by: Kaede Hondo (本渡楓).
2. Other Characters:
   - Saya (サヤ): Speaks enthusiastically, often using informal, hyperactive, or highly emotional tones. Highly attached to Elaina.
   - Fran (フラン): Elaina's teacher. Speaks gently, often using relaxed, teasing, maternal or mysterious tones.
   - Amnesia (アムネシア): Speaks formally but has a distinct straightforward style.
   - Various villagers/side characters: Speak informally, coarsely, or in distinct non-polite registers.

--- CHRONOLOGICAL DIALOGUE TRANSCRIPT ---
{dialogue_str}
----------------------------------------

For each Line ID from {start_idx} to {end_idx - 1}, determine if the speaker is Elaina (イレイナ) or not.
Analyze the dialogue flow: consider who spoke before/after, character personalities, self-reference pronouns (like '私'), and speech patterns.

You must output your decisions in strict JSON format. Do not write any markdown codeblock, explanation, or extra text outside the JSON.
Response Format:
{{
  "results": [
    {{
      "line_id": {start_idx},
      "is_elaina": true,
      "reason": "Explain why this matches Elaina's tone or style."
    }},
    ...
  ]
}}
"""
            headers = {
                "Content-Type": "application/json",
                "Authorization": f"Bearer {api_key}"
            }
            data = {
                "model": model,
                "messages": [
                    {"role": "system", "content": "You are a precise script analysis assistant. You output strict JSON only matching the requested schema."},
                    {"role": "user", "content": prompt}
                ],
                "temperature": 0.1,
                "response_format": {"type": "json_object"}
            }
            
            try:
                response = requests.post(api_url, headers=headers, json=data, timeout=120)
                response.raise_for_status()
                content = response.json()["choices"][0]["message"]["content"].strip()
                if content.startswith("```json"):
                    content = content.split("```json")[1].split("```")[0].strip()
                elif content.startswith("```"):
                    content = content.split("```")[1].split("```")[0].strip()
                    
                parsed = json.loads(content)
                batch_results = parsed.get("results", [])
                
                results_map = {int(item["line_id"]): item for item in batch_results if "line_id" in item}
                for global_idx in range(start_idx, end_idx):
                    if global_idx in results_map:
                        results[global_idx] = {
                            "is_elaina": bool(results_map[global_idx].get("is_elaina", False)),
                            "reason": str(results_map[global_idx].get("reason", "Parsed from batch."))
                        }
                    else:
                        results[global_idx] = {
                            "is_elaina": False,
                            "reason": f"Line {global_idx} was missing in batch response."
                        }
            except Exception as e:
                print(f"Error processing batch {start_idx}-{end_idx}: {e}")
                for global_idx in range(start_idx, end_idx):
                    results[global_idx] = {
                        "is_elaina": False,
                        "reason": f"Batch request failed: {e}"
                    }
        return results

    llm_verdicts = query_dialogue_context_batch_multimodal(
        metadata, text_api_url, text_key, args.text_model, batch_size=20
    )
            
    # --- PHASE 2 & 3: VISUAL MOUTH MOTION & VLM FACE COMPARISON ---
    print("\n--- Phase 2 & 3: Visual Active Speaker & Image Comparison ---")
    
    final_metadata = []
    
    for idx, seg in enumerate(metadata):
        seg_id = f"seg_{idx:04d}"
        print(f"\nProcessing segment {idx+1}/{len(metadata)} ({seg['start']:.2f}s - {seg['end']:.2f}s):")
        print(f"  Transcript: \"{seg['text']}\"")
        
        # 1. Add Text LLM Verdict
        llm_verdict = llm_verdicts[idx]
        seg["llm_verdict"] = llm_verdict.get("is_elaina", True)
        seg["llm_reason"] = llm_verdict.get("reason", "No context details.")
        print(f"  LLM Dialogue Verdict: {seg['llm_verdict']} ({seg['llm_reason']})")
        
        # 2. Evaluate Visual Motion
        motion_energy, is_speaking, face_path = evaluate_visuals(
            video_path, seg['start'], seg['end'], face_cascade, out_dir, seg_id
        )
        seg["visual_motion_energy"] = motion_energy
        seg["is_actively_speaking"] = is_speaking
        print(f"  Mouth Motion Energy: {motion_energy:.4f} (Active: {is_speaking})")
        
        # 3. VLM Image Comparison (routed to visual model)
        vlm_verdict = False
        vlm_reason = "No active face or mouth movement detected."
        vlm_confidence = 0.0
        
        if is_speaking and face_path is not None:
            print(f"  Active speaker face detected. Comparing visual features against Elaina...")
            vlm_res = query_vision_compare(
                face_path, ref_path, vision_api_url, vision_key, args.vision_model
            )
            vlm_verdict = vlm_res.get("is_same_character", False)
            vlm_confidence = vlm_res.get("confidence", 0.0)
            vlm_reason = vlm_res.get("reason", "VLM comparison complete.")
            print(f"  VLM Comparison Verdict: {vlm_verdict} (Confidence: {vlm_confidence:.2f}, Reason: {vlm_reason})")
        else:
            print("  Skipping VLM Image Comparison (no active face detected on screen).")
            
        seg["vlm_verdict"] = vlm_verdict
        seg["vlm_confidence"] = vlm_confidence
        seg["vlm_reason"] = vlm_reason
        
        # 4. Late Fusion Final decision
        # If faces are active on screen, the VLM comparison MUST match Elaina.
        # If no face is active, we fall back to the text dialogue filter (off-screen speech).
        # To prevent off-screen speaker mismatch (imposters), we enforce a soft acoustic similarity threshold.
        # Since similarity is now computed as average cosine similarity, 0.52 is a robust safety margin.
        acoustic_threshold = 0.52
        passed_acoustic = seg.get("similarity", 0.0) >= acoustic_threshold
        
        if is_speaking:
            # If speaking on screen, VLM is the gold standard (rescues extreme emotions even if acoustic similarity is low).
            seg["final_verdict"] = seg["llm_verdict"] and vlm_verdict
        else:
            # For off-screen speech, require both text semantic match AND the sound to pass the soft acoustic threshold.
            seg["final_verdict"] = seg["llm_verdict"] and passed_acoustic
            
        print(f"  ==> FINAL MULTIMODAL VERDICT: {seg['final_verdict']}")
        final_metadata.append(seg)
        
    # Save enriched output
    out_path = Path(args.output) if args.output else meta_path.parent / "metadata_multimodal_enriched.json"
    with open(out_path, 'w', encoding='utf-8') as f:
        json.dump(final_metadata, f, ensure_ascii=False, indent=2)
        
    print(f"\nPipeline execution complete! Enriched metadata saved to: {out_path}")


if __name__ == "__main__":
    main()
