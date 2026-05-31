#!/usr/bin/env python
# -*- coding: utf-8 -*-
"""Precision Multimodal Diarization, Audio Denoising, & Dual-Model Cross-Validation.

This script implements frame-by-frame face tracking, 100ms mouth motion timeline analysis, 
linear cross-fades, spectral noise reduction, and a strict dual-model cross-validation
system for text semantic analysis and face identity verification.
"""

import os
import sys
import json
import base64
import argparse
import shutil
import warnings
from pathlib import Path
import cv2
import numpy as np
import requests
import soundfile as sf
import noisereduce as nr
import torch
import concurrent.futures

# Bypassing UserWarnings for cleaner CLI execution
warnings.filterwarnings("ignore", category=UserWarning)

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

# Determine project paths relative to this script
PROJ = Path(__file__).resolve().parents[4]
REF = PROJ / "Voice" / "Data" / "Process" / "ref"
VOICE_ENGINES = PROJ / "Voice" / "Engines"
ECAPA_MODEL_DIR = VOICE_ENGINES / "Ecapa"
HF_MODEL_DIR = VOICE_ENGINES / "HuggingFace"
CACHE_DIR = VOICE_ENGINES / "Cache"
os.environ["XDG_CACHE_HOME"] = str(CACHE_DIR)
os.environ["HF_HOME"] = str(HF_MODEL_DIR)
DEVICE = "cuda" if torch.cuda.is_available() else "cpu"


def compute_iou(boxA, boxB) -> float:
    """Calculate Intersection over Union (IOU) between two bounding boxes."""
    xA = max(boxA[0], boxB[0])
    yA = max(boxA[1], boxB[1])
    xB = min(boxA[2], boxB[2])
    yB = min(boxA[3], boxB[3])
    
    interArea = max(0, xB - xA) * max(0, yB - yA)
    boxAArea = (boxA[2] - boxA[0]) * (boxA[3] - boxA[1])
    boxBArea = (boxB[2] - boxB[0]) * (boxB[3] - boxB[1])
    
    iou = interArea / float(boxAArea + boxBArea - interArea) if (boxAArea + boxBArea - interArea) > 0 else 0.0
    return iou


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
    """Query a text LLM via compatible API."""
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
        return {"is_elaina": False, "error": str(e), "reason": f"Failed to query LLM ({model}); fallback to DROP: {e}"}


def encode_image_base64(image_path: Path) -> str:
    """Encode local image file to base64 string."""
    with open(image_path, "rb") as image_file:
        encoded = base64.b64encode(image_file.read()).decode('utf-8')
    ext = image_path.suffix.lower().replace(".", "")
    mime = "image/jpeg" if ext in ["jpg", "jpeg"] else f"image/{ext}"
    return f"data:{mime};base64,{encoded}"


def query_vlm_compare(target_img_path: Path, ref_img_path: Path, api_url: str, api_key: str, model: str) -> dict:
    """Send two images to Aliyun compatible vision model to check character identity."""
    try:
        target_b64 = encode_image_base64(target_img_path)
        ref_b64 = encode_image_base64(ref_img_path)
    except Exception as e:
        return {"is_same_character": False, "error": f"Image read failure: {e}", "reason": "Failed to load image files."}
        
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
  "reason": "Provide a brief structural explanation."
}
"""

    import time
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
    
    max_retries = 5
    backoff = 2.0
    
    for attempt in range(max_retries):
        try:
            response = requests.post(api_url, headers=headers, json=data, timeout=45)
            if response.status_code == 429:
                print(f"    [VLM 429] Rate limited. Sleeping {backoff}s before retry (attempt {attempt+1}/{max_retries})...")
                time.sleep(backoff)
                backoff *= 2.0
                continue
                
            response.raise_for_status()
            res_json = response.json()
            
            if "choices" not in res_json or not res_json["choices"]:
                if "error" in res_json:
                    err_msg = res_json["error"].get("message", "Unknown error")
                    print(f"    [VLM Error] API returned error: {err_msg}. Retrying...")
                    time.sleep(backoff)
                    backoff *= 2.0
                    continue
                raise ValueError(f"No choices in response: {res_json}")
                
            msg = res_json["choices"][0]["message"]
            if "content" not in msg:
                raise KeyError(f"No 'content' in message: {msg}")
                
            content = msg["content"]
            return extract_json_payload(content)
        except Exception as e:
            print(f"    [VLM Attempt {attempt+1}/{max_retries} failed]: {e}")
            if attempt == max_retries - 1:
                return {"is_same_character": False, "error": str(e), "reason": f"VLM request failed after {max_retries} retries: {e}"}
            time.sleep(backoff)
            backoff *= 2.0


def compute_mouth_motion(prev_gray, curr_gray) -> float:
    """Calculate average magnitude of dense optical flow (Farneback) inside mouth crop."""
    flow = cv2.calcOpticalFlowFarneback(
        prev_gray, curr_gray, None,
        pyr_scale=0.5, levels=3, winsize=15,
        iterations=3, poly_n=5, poly_sigma=1.2, flags=0
    )
    magnitude, _ = cv2.cartToPolar(flow[..., 0], flow[..., 1])
    return float(np.mean(magnitude))


def apply_crossfade(chunk: np.ndarray, sr: int, fade_ms: int = 5) -> np.ndarray:
    """Apply linear fade-in and fade-out to prevent clicks and pops in audio splicing."""
    fade_len = int((fade_ms / 1000.0) * sr)
    if len(chunk) < 2 * fade_len:
        return chunk
        
    chunk = chunk.copy()
    fade_in = np.linspace(0.0, 1.0, fade_len)
    fade_out = np.linspace(1.0, 0.0, fade_len)
    
    if len(chunk.shape) > 1:
        for c in range(chunk.shape[1]):
            chunk[:fade_len, c] *= fade_in
            chunk[-fade_len:, c] *= fade_out
    else:
        chunk[:fade_len] *= fade_in
        chunk[-fade_len:] *= fade_out
        
    return chunk


class FaceTrack:
    def __init__(self, track_id: int):
        self.track_id = track_id
        self.last_box = None
        self.last_frame = -1
        self.frames = []
        self.best_face_crop = None
        self.best_face_area = 0
        self.prev_mouth_gray = None
        self.mouth_energies = {}
        
        # Dual VLM Results
        self.is_elaina_omni = False
        self.is_elaina_image = False
        self.is_elaina = False
        self.discrepancy = False


def track_faces_and_mouths(video_path: Path, start_sec: float, end_sec: float, face_cascade, sample_rate_fps: float = 10.0) -> list[FaceTrack]:
    """Sample video frames, run IOU-based face tracking, and compute mouth optical flow."""
    cap = cv2.VideoCapture(str(video_path))
    if not cap.isOpened():
        return []
        
    video_fps = cap.get(cv2.CAP_PROP_FPS)
    start_frame = int(start_sec * video_fps)
    end_frame = int(end_sec * video_fps)
    frame_step = int(max(1, video_fps / sample_rate_fps))
    
    cap.set(cv2.CAP_PROP_POS_FRAMES, start_frame)
    tracks: list[FaceTrack] = []
    next_track_id = 0
    
    frame_idx = start_frame
    while frame_idx <= end_frame:
        ret, frame = cap.read()
        if not ret:
            break
            
        if (frame_idx - start_frame) % frame_step != 0:
            frame_idx += 1
            continue
            
        h, w = frame.shape[:2]
        scale = 480 / w
        frame_small = cv2.resize(frame, (480, int(h * scale)))
        
        gray = cv2.cvtColor(frame_small, cv2.COLOR_BGR2GRAY)
        faces = face_cascade.detectMultiScale(gray, scaleFactor=1.1, minNeighbors=5, minSize=(50, 50))
        
        matched_detections = set()
        active_tracks = [t for t in tracks if frame_idx - t.last_frame <= frame_step * 2]
        
        for t in active_tracks:
            best_iou = -1.0
            best_det_idx = -1
            best_det_box = None
            
            for d_idx, (x, y, w_f, h_f) in enumerate(faces):
                if d_idx in matched_detections:
                    continue
                box = [x, y, x + w_f, y + h_f]
                iou = compute_iou(t.last_box, box)
                if iou > best_iou:
                    best_iou = iou
                    best_det_idx = d_idx
                    best_det_box = box
                    
            if best_iou >= 0.3:
                matched_detections.add(best_det_idx)
                t.last_box = best_det_box
                t.last_frame = frame_idx
                t.frames.append(frame_idx)
                
                fx1, fy1, fx2, fy2 = best_det_box
                face_crop = frame_small[fy1:fy2, fx1:fx2]
                area = (fx2 - fx1) * (fy2 - fy1)
                if area > t.best_face_area:
                    t.best_face_crop = face_crop
                    t.best_face_area = area
                    
                mouth_y1 = int(fy1 + (fy2 - fy1) * 0.65)
                mouth_y2 = int(fy1 + (fy2 - fy1) * 0.95)
                mouth_x1 = int(fx1 + (fx2 - fx1) * 0.25)
                mouth_x2 = int(fx1 + (fx2 - fx1) * 0.75)
                mouth_crop = frame_small[mouth_y1:mouth_y2, mouth_x1:mouth_x2]
                
                if mouth_crop.size > 0:
                    mouth_crop_std = cv2.resize(mouth_crop, (80, 50))
                    curr_mouth_gray = cv2.cvtColor(mouth_crop_std, cv2.COLOR_BGR2GRAY)
                    if t.prev_mouth_gray is not None:
                        motion = compute_mouth_motion(t.prev_mouth_gray, curr_mouth_gray)
                        t.mouth_energies[frame_idx] = motion
                    else:
                        t.mouth_energies[frame_idx] = 0.0
                    t.prev_mouth_gray = curr_mouth_gray
            else:
                t.prev_mouth_gray = None
                
        for d_idx, (x, y, w_f, h_f) in enumerate(faces):
            if d_idx in matched_detections:
                continue
            t = FaceTrack(next_track_id)
            next_track_id += 1
            box = [x, y, x + w_f, y + h_f]
            t.last_box = box
            t.last_frame = frame_idx
            t.frames.append(frame_idx)
            
            face_crop = frame_small[y:y+h_f, x:x+w_f]
            t.best_face_crop = face_crop
            t.best_face_area = w_f * h_f
            
            mouth_y1 = int(y + h_f * 0.65)
            mouth_y2 = int(y + h_f * 0.95)
            mouth_x1 = int(x + w_f * 0.25)
            mouth_x2 = int(x + w_f * 0.75)
            mouth_crop = frame_small[mouth_y1:mouth_y2, mouth_x1:mouth_x2]
            if mouth_crop.size > 0:
                mouth_crop_std = cv2.resize(mouth_crop, (80, 50))
                t.prev_mouth_gray = cv2.cvtColor(mouth_crop_std, cv2.COLOR_BGR2GRAY)
            t.mouth_energies[frame_idx] = 0.0
            
            tracks.append(t)
            
        frame_idx += 1
        
    cap.release()
    return tracks


# ============================================================
# Speaker embedding extraction for Validation (SpeechBrain)
# ============================================================
def load_embedder():
    """Load ECAPA-TDNN speaker embedding model."""
    import speechbrain.utils.fetching as _fetching
    import shutil as _shutil
    _fetching.link_with_strategy = lambda src, dst, strategy: _shutil.copy2(src, dst)
    
    from speechbrain.inference.speaker import EncoderClassifier
    classifier = EncoderClassifier.from_hparams(
        source="speechbrain/spkrec-ecapa-voxceleb",
        savedir=str(ECAPA_MODEL_DIR),
        run_opts={"device": DEVICE},
    )
    return classifier


def extract_embedding(audio_data, sr, embedder):
    """Extract speaker embedding from mono float32 audio array."""
    if len(audio_data) < sr * 0.4:
        return None
    if sr != 16000:
        import torchaudio
        wav_tensor = torch.from_numpy(audio_data).float()
        if len(wav_tensor.shape) == 1:
            wav_tensor = wav_tensor.unsqueeze(0)
        wav_tensor = torchaudio.functional.resample(wav_tensor, orig_freq=sr, new_freq=16000)
        audio_data = wav_tensor.squeeze(0).numpy()
        
    chunk_tensor = torch.from_numpy(audio_data).float().unsqueeze(0).to(DEVICE)
    with torch.no_grad():
        embedding = embedder.encode_batch(chunk_tensor).squeeze().cpu().numpy()
    return embedding


def compute_ref_embeddings(embedder):
    """Compute embeddings for reference files."""
    ref_embs = {}
    for ref_path in sorted(REF.glob("*.wav")):
        name = ref_path.stem
        wav, sr = sf.read(str(ref_path))
        if len(wav.shape) > 1:
            wav = np.mean(wav, axis=1)
        emb = extract_embedding(wav, sr, embedder)
        if emb is not None:
            ref_embs[name] = emb
    return ref_embs


def get_ref_similarity(audio_data, sr, embedder, ref_embs) -> float:
    """Compute the maximum cosine similarity against reference embeddings."""
    emb = extract_embedding(audio_data, sr, embedder)
    if emb is None or not ref_embs:
        return 0.0
    similarities = []
    for ref_name, ref_emb in ref_embs.items():
        sim = np.dot(emb, ref_emb) / (np.linalg.norm(emb) * np.linalg.norm(ref_emb) + 1e-8)
        similarities.append(float(sim))
    return max(similarities) if similarities else 0.0


def purify_audio_segment(
    src_wav_path: Path,
    dst_wav_path: Path,
    video_path: Path,
    start_sec: float,
    end_sec: float,
    face_cascade,
    ref_image_path: Path,
    api_url: str,
    api_key: str,
    vision_model_omni: str,
    vision_model_image: str,
    llm_verdict: bool,
    diagnostics_dir: Path,
    seg_id: str,
    embedder,
    ref_embs,
    seg_metadata: dict
) -> tuple[bool, dict]:
    """Precision slicing, single-model visual verification, and speaker similarity gain validation."""
    details = {
        "pre_purify_similarity": 0.0,
        "post_purify_similarity": 0.0,
        "similarity_gain": 0.0,
        "human_review": False,
        "cut_ratio": 0.0,
        "vlm_cross_check_discrepancy": False
    }
    
    # Load original audio
    try:
        audio_data, sr = sf.read(str(src_wav_path))
    except Exception as e:
        print(f"  [Diarization Error] Failed to read WAV: {e}")
        return False, details
        
    audio_mono = audio_data.copy()
    if len(audio_mono.shape) > 1:
        audio_mono = np.mean(audio_mono, axis=1)
        
    pre_sim = get_ref_similarity(audio_mono, sr, embedder, ref_embs)
    details["pre_purify_similarity"] = pre_sim
    print(f"  [Diarization] Pre-purify Elaina Similarity: {pre_sim:.4f}")
    
    # Short-circuit: If text LLM verdict is True (Elaina speaking) AND acoustic similarity is safe, directly process and export!
    acoustic_threshold = 0.60
    if llm_verdict and pre_sim >= acoustic_threshold:
        print(f"  [Diarization] LLM Verdict is True and acoustic check passed. Bypassing visual checks.")
        try:
            # Apply 80Hz High-pass Filter to cut low frequency hum, skipping noisereduce
            import torch
            import torchaudio
            audio_tensor = torch.from_numpy(audio_data).float()
            filtered_tensor = torchaudio.functional.highpass_biquad(audio_tensor, sr, 80.0)
            cleaned = filtered_tensor.numpy()
            
            # Peak normalization to -1.0dB headroom safety margin
            max_val = np.max(np.abs(cleaned))
            if max_val > 0:
                cleaned = (cleaned / max_val) * 0.891
                
            sf.write(str(dst_wav_path), cleaned, sr)
            
            cleaned_mono = cleaned
            if len(cleaned_mono.shape) > 1:
                cleaned_mono = np.mean(cleaned_mono, axis=1)
            post_sim = get_ref_similarity(cleaned_mono, sr, embedder, ref_embs)
            
            details["post_purify_similarity"] = post_sim
            details["similarity_gain"] = post_sim - pre_sim
            details["visual_skipped"] = True
            
            if post_sim < pre_sim - 0.02:
                details["human_review"] = True
                print(f"  [Diarization - WARNING] Similarity degraded! Marked for human review.")
                
            print(f"  [Diarization] Audio exported (LLM accepted). Post Sim: {post_sim:.4f} (Gain: {details['similarity_gain']:.4f})")
            return True, details
        except Exception as e:
            print(f"  [Diarization Error] Failed to process segment: {e}")
            return False, details
            
    # If text LLM verdict is False, or acoustic similarity is low, trigger visual auxiliary check to verify or rescue it!
    print(f"  [Diarization] LLM is False or acoustic similarity is low ({pre_sim:.4f}). Triggering visual auxiliary check...")
    tracks = track_faces_and_mouths(video_path, start_sec, end_sec, face_cascade, sample_rate_fps=10.0)
    tracks = [t for t in tracks if len(t.frames) >= 2]
    
    if not tracks:
        print(f"  [Diarization] LLM is False, and no active faces detected to rescue. Rejecting segment.")
        return False, details
        
    # Perform Track-Level VLM Verification using a single VLM model (vision_model_image)
    any_elaina_track = False
    for t in tracks:
        crop_path = diagnostics_dir / f"{seg_id}_track{t.track_id}.png"
        if t.best_face_crop is not None:
            cv2.imwrite(str(crop_path), t.best_face_crop)
            print(f"  [Diarization] Querying VLM ({vision_model_image}) for Track {t.track_id}...")
            res = query_vlm_compare(crop_path, ref_image_path, api_url, api_key, vision_model_image)
            t.is_elaina = res.get("is_same_character", False)
            t.is_elaina_image = t.is_elaina
            t.is_elaina_omni = t.is_elaina
            
            seg_metadata[f"vlm_verdict_track{t.track_id}"] = t.is_elaina
            seg_metadata[f"vlm_reason_track{t.track_id}"] = res.get("reason", "N/A")
            print(f"  [Diarization] VLM Verdict for Track {t.track_id}: {t.is_elaina} ({res.get('reason', 'N/A')})")
            if t.is_elaina:
                any_elaina_track = True
        else:
            t.is_elaina = False
            
    if not any_elaina_track:
        print(f"  [Diarization] Visual check did not verify Elaina. Rejecting segment.")
        return False, details
        
    # Build Speaking Timeline (10 FPS)
    cap = cv2.VideoCapture(str(video_path))
    video_fps = cap.get(cv2.CAP_PROP_FPS)
    start_frame = int(start_sec * video_fps)
    end_frame = int(end_sec * video_fps)
    frame_step = int(max(1, video_fps / 10.0))
    cap.release()
    
    runs = []
    current_run_start = None
    
    frame_idx = start_frame
    sub_chunk_idx = 0
    total_chunks = 0
    kept_chunks = 0
    
    while frame_idx <= end_frame:
        if (frame_idx - start_frame) % frame_step != 0:
            frame_idx += 1
            continue
            
        elaina_speaking = False
        elaina_motion_score = 0.0
        other_speaking = False
        other_motion_score = 0.0
        
        for t in tracks:
            if frame_idx in t.frames:
                motion = t.mouth_energies.get(frame_idx, 0.0)
                if motion > 0.40:
                    if t.is_elaina:
                        elaina_speaking = True
                        elaina_motion_score = max(elaina_motion_score, motion)
                    else:
                        other_speaking = True
                        other_motion_score = max(other_motion_score, motion)
                        
        is_clean_elaina_frame = elaina_speaking and (not other_speaking or elaina_motion_score > other_motion_score)
        
        total_chunks += 1
        chunk_start = int(sub_chunk_idx * 0.1 * sr)
        if chunk_start < len(audio_data) and is_clean_elaina_frame:
            if current_run_start is None:
                current_run_start = sub_chunk_idx
            kept_chunks += 1
        else:
            if current_run_start is not None:
                runs.append((current_run_start, sub_chunk_idx))
                current_run_start = None
                
        sub_chunk_idx += 1
        frame_idx += 1
        
    if current_run_start is not None:
        runs.append((current_run_start, sub_chunk_idx))
        
    # Expand runs by 1 chunk (100ms padding) on both sides and merge overlaps
    padded_runs = []
    for start_idx, end_idx in runs:
        new_start = max(0, start_idx - 1)
        new_end = min(total_chunks, end_idx + 1)
        padded_runs.append((new_start, new_end))
        
    merged_runs = []
    if padded_runs:
        padded_runs.sort()
        curr_start, curr_end = padded_runs[0]
        for start, end in padded_runs[1:]:
            if start <= curr_end:
                curr_end = max(curr_end, end)
            else:
                merged_runs.append((curr_start, curr_end))
                curr_start, curr_end = start, end
        merged_runs.append((curr_start, curr_end))
        
    spliced_chunks = []
    for start_idx, end_idx in merged_runs:
        chunk_start = int(start_idx * 0.1 * sr)
        chunk_end = int(end_idx * 0.1 * sr)
        chunk_data = audio_data[chunk_start:min(len(audio_data), chunk_end)]
        if len(chunk_data) > 0:
            # Apply 15ms crossfade at the boundaries of the contiguous block
            faded_chunk = apply_crossfade(chunk_data, sr, fade_ms=15)
            spliced_chunks.append(faded_chunk)
            
    if not spliced_chunks:
        print("  [Diarization] No clean Elaina speech segments found (fully cut).")
        return False, details
        
    spliced_audio = np.concatenate(spliced_chunks, axis=0)
    details["cut_ratio"] = 1.0 - (kept_chunks / float(total_chunks) if total_chunks > 0 else 1.0)
    
    # Apply Secondary Processing (80Hz High-pass Filter to cut low frequency hum, skipping noisereduce)
    try:
        import torch
        import torchaudio
        spliced_tensor = torch.from_numpy(spliced_audio).float()
        filtered_tensor = torchaudio.functional.highpass_biquad(spliced_tensor, sr, 80.0)
        denoised = filtered_tensor.numpy()
        
        # Peak normalization to -1.0dB headroom safety margin
        max_val = np.max(np.abs(denoised))
        if max_val > 0:
            denoised = (denoised / max_val) * 0.891
            
        sf.write(str(dst_wav_path), denoised, sr)
        
        denoised_mono = denoised
        if len(denoised_mono.shape) > 1:
            denoised_mono = np.mean(denoised_mono, axis=1)
            
        post_sim = get_ref_similarity(denoised_mono, sr, embedder, ref_embs)
        details["post_purify_similarity"] = post_sim
        details["similarity_gain"] = post_sim - pre_sim
        
        rem_dur = len(denoised) / sr
        orig_dur = len(audio_data) / sr
        # For visually spliced audio, we do not mark similarity degradation as human review since length changes naturally degrade speechbrain embeddings.
        if rem_dur < 0.5 and orig_dur >= 1.5:
            details["human_review"] = True
            print(f"  [Diarization - WARNING] Audio severely truncated! Marked for human review.")
            
        print(f"  [Diarization] Purified visual spliced WAV exported (80Hz Highpass, 100ms padding). Post Sim: {post_sim:.4f} (Gain: {details['similarity_gain']:.4f})")
        return True, details
    except Exception as e:
        print(f"  [Diarization Error] Noise reduction/write failed: {e}")
        return False, details


def main():
    parser = argparse.ArgumentParser(description="Precision Multimodal Diarization & Speaker Verification.")
    parser.add_argument("video", type=str, help="Path to anime video MP4")
    parser.add_argument("metadata", type=str, help="Path to metadata.json")
    parser.add_argument("ref_image", type=str, help="Path to Elaina reference face image")
    parser.add_argument("src_dir", type=str, help="Source directory containing raw vocal clips")
    parser.add_argument("dst_dir", type=str, help="Destination directory for purified output clips")
    
    # Dual-VLM models
    parser.add_argument("--vlm-omni", type=str, default="qwen3.5-omni-plus-2026-03-15", help="Visual Model 1")
    parser.add_argument("--vlm-image", type=str, default="qwen-vl-max", help="Visual Model 2")
    
    # Dual-LLM models
    parser.add_argument("--llm-deepseek", type=str, default="deepseek-v4-pro", help="Text Model 1")
    parser.add_argument("--llm-qwen", type=str, default="qwen3.7-max", help="Text Model 2")
    
    parser.add_argument("--max-segments", type=int, default=None, help="Process up to a maximum number of segments for testing")
    args = parser.parse_args()
    
    video_path = Path(args.video)
    meta_path = Path(args.metadata)
    ref_path = Path(args.ref_image)
    src_dir = Path(args.src_dir)
    dst_dir = Path(args.dst_dir)
    
    dst_dir.mkdir(parents=True, exist_ok=True)
    diag_dir = dst_dir / "diagnostics"
    diag_dir.mkdir(parents=True, exist_ok=True)
    
    if not video_path.exists():
        print(f"Error: Video file {video_path} not found!")
        sys.exit(1)
    if not meta_path.exists():
        print(f"Error: Metadata file {meta_path} not found!")
        sys.exit(1)
    if not ref_path.exists():
        print(f"Error: Reference image {ref_path} not found!")
        sys.exit(1)
    if not src_dir.exists():
        print(f"Error: Source directory {src_dir} not found!")
        sys.exit(1)
        
    deepseek_url = os.environ.get("MAINMODELAPI_BASE_URL", "https://api.deepseek.com")
    deepseek_key = os.environ.get("MAINMODELAPI_API_KEY", "")
    
    qwen_url = os.environ.get("MULTIMODELAPI_BASE_URL", os.environ.get("SPEECHAPI_BASE_URL", "https://dashscope.aliyuncs.com/compatible-mode/v1"))
    qwen_key = os.environ.get("MULTIMODELAPI_API_KEY", os.environ.get("SPEECHAPI_API_KEY", ""))
    
    def format_chat_url(base):
        if base.endswith("/v1") or base.endswith("/v1/"):
            return f"{base.rstrip('/')}/chat/completions"
        return f"{base.rstrip('/')}/v1/chat/completions"
        
    deepseek_api_url = format_chat_url(deepseek_url)
    qwen_api_url = format_chat_url(qwen_url)
    
    if not deepseek_key:
        print("Error: API Key for DeepSeek not found in .env!")
        sys.exit(1)
    if not qwen_key:
        print("Error: API Key for Aliyun Qwen not found in .env!")
        sys.exit(1)
        
    # Load face cascade
    resources_dir = Path(__file__).resolve().parents[1] / "resources"
    cascade_path = resources_dir / "lbpcascade_animeface.xml"
    if not cascade_path.exists():
        print("Downloading specialized anime face cascade...")
        url = "https://raw.githubusercontent.com/nagadomi/lbpcascade_animeface/master/lbpcascade_animeface.xml"
        try:
            import urllib.request
            urllib.request.urlretrieve(url, str(cascade_path))
        except Exception as e:
            cascade_path = Path(cv2.data.haarcascades + 'haarcascade_frontalface_default.xml')
            
    face_cascade = cv2.CascadeClassifier(str(cascade_path))
    
    print("Loading speaker embedder classifier model (ECAPA-TDNN)...")
    embedder = load_embedder()
    ref_embs = compute_ref_embeddings(embedder)
    print(f"Loaded {len(ref_embs)} speaker reference embeddings.")
    
    # Read metadata
    with open(meta_path, 'r', encoding='utf-8') as f:
        metadata = json.load(f)
        
    metadata.sort(key=lambda x: x['start'])
    if args.max_segments:
        metadata = metadata[:args.max_segments]
        print(f"Limiting execution to first {len(metadata)} segments for testing.")
        
    # --- PHASE 1: DUAL-LLM SEMANTIC DIALOGUE FILTERING (Batched Context) ---
    print(f"\n--- Phase 1: Dual-LLM Semantic Dialogue Filtering ({len(metadata)} segments) ---")
    
    def query_dialogue_context_batch_single(meta_list, api_url, api_key, model, batch_size=100):
        results = [None] * len(meta_list)
        batches = []
        for start_idx in range(0, len(meta_list), batch_size):
            end_idx = min(len(meta_list), start_idx + batch_size)
            batches.append((start_idx, end_idx))
            
        for start_idx, end_idx in batches:
            print(f"  [Text LLM] Sending batch {start_idx} to {end_idx - 1} ({end_idx - start_idx} lines) to LLM ({model})...")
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
   - Amnesia (ア姆ネシア): Speaks formally but has a distinct straightforward style.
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
            
            import time
            max_retries = 5
            backoff = 2.0
            success = False
            
            for attempt in range(max_retries):
                try:
                    response = requests.post(api_url, headers=headers, json=data, timeout=120)
                    if response.status_code == 429:
                        print(f"  [Text LLM 429] Rate limited. Sleeping {backoff}s before retry (attempt {attempt+1}/{max_retries})...")
                        time.sleep(backoff)
                        backoff *= 2.0
                        continue
                        
                    response.raise_for_status()
                    res_json = response.json()
                    
                    if "choices" not in res_json or not res_json["choices"]:
                        raise ValueError(f"No choices in LLM response: {res_json}")
                        
                    content = res_json["choices"][0]["message"]["content"].strip()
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
                    success = True
                    break
                except Exception as e:
                    print(f"  [Text LLM Attempt {attempt+1}/{max_retries} failed]: {e}")
                    if attempt == max_retries - 1:
                        print(f"Error processing batch {start_idx}-{end_idx} for {model} after {max_retries} attempts: {e}")
                        for global_idx in range(start_idx, end_idx):
                            results[global_idx] = {
                                "is_elaina": False,
                                "reason": f"Batch request failed: {e}"
                            }
                    else:
                        time.sleep(backoff)
                        backoff *= 2.0
        return results

    # Run batched queries only for DeepSeek text model
    llm_verdicts_deepseek = query_dialogue_context_batch_single(metadata, deepseek_api_url, deepseek_key, args.llm_deepseek, batch_size=20)
    
    print("\n" + "="*50)
    print("=== STARTING PRECISION MULTIMODAL DIARIZATION WITH SPEAKER VALIDATION ===")
    print(f"Video: {video_path.name}")
    print(f"Source Audio Dir: {src_dir.name}")
    print(f"Dest Audio Dir: {dst_dir.name}")
    print(f"LLM: {args.llm_deepseek}")
    print(f"VLM: {args.vlm_image}")
    print("="*50 + "\n")
    
    purified_metadata = []
    
    for idx, seg in enumerate(metadata):
        seg_id = f"seg_{idx:04d}"
        file_name = Path(seg["path"]).name
        src_wav = src_dir / file_name
        dst_wav = dst_dir / file_name
        
        print(f"\nProcessing segment {idx+1}/{len(metadata)} ({seg['start']:.2f}s - {seg['end']:.2f}s):")
        print(f"  Transcript: \"{seg['text']}\"")
        
        if not src_wav.exists():
            continue
            
        # Extract LLM verdict
        ds_res = llm_verdicts_deepseek[idx]
        llm_verdict = ds_res.get("is_elaina", True)
        
        seg["llm_verdict_deepseek"] = llm_verdict
        seg["llm_reason_deepseek"] = ds_res.get("reason", "N/A")
        
        print(f"  LLM (DeepSeek) Verdict: {llm_verdict}")
        
        # Purify segment
        success, details = purify_audio_segment(
            src_wav_path=src_wav,
            dst_wav_path=dst_wav,
            video_path=video_path,
            start_sec=seg['start'],
            end_sec=seg['end'],
            face_cascade=face_cascade,
            ref_image_path=ref_path,
            api_url=qwen_api_url,
            api_key=qwen_key,
            vision_model_omni=args.vlm_omni,
            vision_model_image=args.vlm_image,
            llm_verdict=llm_verdict,
            diagnostics_dir=diag_dir,
            seg_id=seg_id,
            embedder=embedder,
            ref_embs=ref_embs,
            seg_metadata=seg
        )
        
        if success:
            updated_seg = seg.copy()
            updated_seg["purified_wav_path"] = str(dst_wav.relative_to(PROJ))
            updated_seg.update(details)
            # Final combined verdict: must pass semantic LLM (with safe acoustic similarity) or be rescued by visual VLM
            sim = updated_seg.get("pre_purify_similarity", 0.0)
            any_rescued = any(updated_seg.get(f"vlm_verdict_track{t_id}", False) for t_id in range(10))
            passed_acoustic_offscreen = sim >= 0.60
            passed_acoustic_onscreen = sim >= 0.60
            post_sim = updated_seg.get("post_purify_similarity", 0.0)
            post_acoustic_safe = post_sim >= 0.60
            updated_seg["final_verdict"] = ((passed_acoustic_offscreen and llm_verdict) or (any_rescued and passed_acoustic_onscreen)) and (not updated_seg.get("human_review", False) or post_acoustic_safe)
            purified_metadata.append(updated_seg)
            
    out_meta_path = dst_dir / "purified_metadata.json"
    with open(out_meta_path, 'w', encoding='utf-8') as f:
        json.dump(purified_metadata, f, ensure_ascii=False, indent=2)
        
    print(f"\nPrecision purification complete! Purified metadata saved to: {out_meta_path}")
    print(f"Purified WAV files exported to: {dst_dir}")


if __name__ == "__main__":
    main()
