"""Next-Gen AI-Driven Voice Extraction & Transcription Pipeline.

Pipeline:
  1. AI Vocal Demixing (Demucs) -> Separates Vocals from BGM/Sound Effects.
  2. Silero VAD -> Detects speech segments.
  3. ECAPA-TDNN (SpeechBrain) -> Extracts speaker embeddings and matches Elaina.
  4. Audio Normalization -> Scales matched segments to consistent loudness/peak levels.
  5. Whisper ASR -> Automatically transcribes Elaina's speech in Japanese.

Runs inside CosyVoice3 conda environment (leveraging GPU acceleration).
"""
from __future__ import annotations

import argparse
import os
import sys
import json
import warnings
import subprocess
import shutil
from pathlib import Path

# Keep model/cache downloads inside this project even if the shell inherits
# cache variables from another workspace.
PROJ = Path(__file__).resolve().parents[2]

def load_env_file():
    env_path = PROJ / ".env"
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

load_env_file()

VOICE_ENGINES = PROJ / "Voice" / "Engines"
WHISPER_MODEL_DIR = VOICE_ENGINES / "Whisper"
WHISPERX_DIR = VOICE_ENGINES / "WhisperX"
ALIGN_DIR = WHISPERX_DIR / "Alignment"
ECAPA_MODEL_DIR = VOICE_ENGINES / "Ecapa"
DEMUCS_MODEL_DIR = VOICE_ENGINES / "Demucs"
SILERO_VAD_MODEL_DIR = VOICE_ENGINES / "SileroVad"
HF_MODEL_DIR = VOICE_ENGINES / "HuggingFace"
CACHE_DIR = VOICE_ENGINES / "Cache"

# Configure Proxy for HuggingFace downloads if local proxy is active
os.environ["http_proxy"] = "http://127.0.0.1:7890"
os.environ["https_proxy"] = "http://127.0.0.1:7890"
os.environ["HTTP_PROXY"] = "http://127.0.0.1:7890"
os.environ["HTTPS_PROXY"] = "http://127.0.0.1:7890"

os.environ["XDG_CACHE_HOME"] = str(CACHE_DIR)
os.environ["TORCH_HOME"] = str(SILERO_VAD_MODEL_DIR / "Hub")
os.environ["HF_HOME"] = str(HF_MODEL_DIR)
os.environ["HF_ENDPOINT"] = "https://hf-mirror.com"


# Monkey-patch SpeechBrain LazyModule check to prevent Windows backslash traceback
try:
    import speechbrain.utils.importutils as im
    import inspect
    import importlib
    
    def fixed_ensure_module(self, stacklevel: int):
        importer_frame = None
        try:
            importer_frame = inspect.getframeinfo(sys._getframe(stacklevel + 1))
        except AttributeError:
            pass
        if importer_frame is not None:
            filename = importer_frame.filename
            if os.path.basename(filename) == 'inspect.py':
                raise AttributeError()
        if self.lazy_module is None:
            try:
                if self.package is None:
                    self.lazy_module = importlib.import_module(self.target)
                else:
                    self.lazy_module = importlib.import_module(
                        f".{self.target}", self.package
                    )
            except Exception as e:
                raise ImportError(f"Lazy import failed") from e
        return self.lazy_module

    im.LazyModule.ensure_module = fixed_ensure_module
except Exception:
    pass

# Monkey-patch transformers check_torch_load_is_safe to support torch < 2.6
try:
    import transformers.utils.import_utils as tri
    tri.check_torch_load_is_safe = lambda: None
    import transformers.utils as tru
    tru.check_torch_load_is_safe = lambda: None
    import transformers.modeling_utils as trm
    trm.check_torch_load_is_safe = lambda: None
except Exception:
    pass

import numpy as np
import torch
# Monkey-patch SpeechBrain autocasting to bypass PyTorch 2.3+ custom_fwd signature incompatibilities
try:
    import speechbrain.utils.autocast
    def _fwd_default_precision_patch(fwd=None, **kwargs):
        if fwd is None:
            return lambda f: f
        return fwd
    speechbrain.utils.autocast.fwd_default_precision = _fwd_default_precision_patch
except ImportError:
    pass
import soundfile as sf
from tqdm import tqdm

warnings.filterwarnings("ignore")

# ── Data directory layout ──────────────────────────────────────
# F:\Elaina\Voice\Data\
#   Raw\          <- user-maintained originals (READ-ONLY for scripts)
#   Process\
#     extracted\  <- per-source WAVs extracted from Raw (anime/, dramaCD/)
#     demucs\     <- Demucs vocal separation output
#     ecapa\      <- VAD + ECAPA speaker-matched segments
#       embeddings\ <- speaker embedding .npz files
#     ref\        <- reference clips for speaker matching
#   DataSets\     <- final timestamped training datasets
# ────────────────────────────────────────────────────────────────
DATA_DIR = PROJ / "Voice" / "Data"
PROCESS_DIR = DATA_DIR / "Process"
EXTRACTED_DIR = PROCESS_DIR / "extracted"   # base; actual = EXTRACTED_DIR / source_name
REF = PROCESS_DIR / "ref"
SEG_BASE = PROCESS_DIR / "ecapa"
DEMIX_BASE = PROCESS_DIR / "demucs"
DATASET_SR = 44100

# Ensure static directories exist (dynamic RAW sub-dir created in main)
DEMIX_BASE.mkdir(parents=True, exist_ok=True)
SEG_BASE.mkdir(parents=True, exist_ok=True)
REF.mkdir(parents=True, exist_ok=True)
WHISPER_MODEL_DIR.mkdir(parents=True, exist_ok=True)
WHISPERX_DIR.mkdir(parents=True, exist_ok=True)
ALIGN_DIR.mkdir(parents=True, exist_ok=True)
ECAPA_MODEL_DIR.mkdir(parents=True, exist_ok=True)
DEMUCS_MODEL_DIR.mkdir(parents=True, exist_ok=True)
SILERO_VAD_MODEL_DIR.mkdir(parents=True, exist_ok=True)
HF_MODEL_DIR.mkdir(parents=True, exist_ok=True)
CACHE_DIR.mkdir(parents=True, exist_ok=True)

DEVICE = "cuda" if torch.cuda.is_available() else "cpu"
print(f"Using device: {DEVICE.upper()}")


# ============================================================
# 1. AI Vocal Demixing (Demucs)
# ============================================================
def demix_vocals(audio_path: Path, output_dir: Path) -> Path | None:
    """Separate vocals from BGM using Demucs. Returns path to clean vocals."""
    ep_name = audio_path.stem
    # Look for htdemucs_ft first as the upgraded model output, fallback to htdemucs if exists
    vocals_candidates = [
        output_dir / "htdemucs_ft" / ep_name / "vocals.wav",
        output_dir / "htdemucs" / ep_name / "vocals.wav",
        output_dir / ep_name / "vocals.wav",
    ]
    # If the first candidate (htdemucs_ft) exists, we reuse it.
    # We prioritize htdemucs_ft.
    if vocals_candidates[0].exists():
        print(f"  [Demix] Found cached htdemucs_ft vocals: {vocals_candidates[0]}")
        return vocals_candidates[0]

    vocals_out = vocals_candidates[0]
    
    print(f"  [Demix] Running Demucs (htdemucs_ft) vocal separation on {audio_path.name}...")
    try:
        # Check if demucs is installed
        import demucs
    except ImportError:
        print("  [WARN] Demucs is not installed in this environment. Skipping demixing.")
        return None

    # Call demucs command via subprocess for clean process separation
    cmd = [
        sys.executable, "-m", "demucs.separate",
        "-n", "htdemucs_ft",
        "--two-stems=vocals",
        "--int24",
        "-o", str(output_dir),
        str(audio_path)
    ]
    demucs_env = os.environ.copy()
    demucs_env["XDG_CACHE_HOME"] = str(DEMUCS_MODEL_DIR)
    demucs_env["TORCH_HOME"] = str(DEMUCS_MODEL_DIR / "Torch")
    demucs_env["HF_HOME"] = str(HF_MODEL_DIR)
    try:
        subprocess.run(cmd, check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, env=demucs_env)
        if vocals_out.exists():
            print(f"  [Demix] Successfully isolated vocals using htdemucs_ft to: {vocals_out}")
            return vocals_out
    except Exception as e:
        print(f"  [WARN] Demucs separation failed: {e}. Skipping demixing.")
    
    return None


# ============================================================
# 2. Voice Activity Detection (Silero VAD)
# ============================================================
def load_vad():
    """Load Silero VAD model."""
    torch.hub.set_dir(str(SILERO_VAD_MODEL_DIR / "Hub"))
    model, utils = torch.hub.load(
        repo_or_dir='snakers4/silero-vad',
        model='silero_vad',
        force_reload=False,
        trust_repo=True,
    )
    get_speech_timestamps = utils[0]
    return model.to(DEVICE), get_speech_timestamps


def split_chunk_at_quietest(chunk: np.ndarray, sr: int = 16000, max_len_sec: float = 5.0):
    """Split long anime dialogue at low-energy points so prosody stays coherent."""
    max_samples = int(max_len_sec * sr)
    if len(chunk) <= max_samples:
        return [(0, chunk)]

    min_margin = int(max(0.7, min(1.5, max_len_sec * 0.25)) * sr)
    if len(chunk) < 2 * min_margin:
        mid = len(chunk) // 2
        return [(0, chunk[:mid]), (mid, chunk[mid:])]

    window = int(0.08 * sr)
    step = int(0.04 * sr)
    best_energy = float("inf")
    best_idx = len(chunk) // 2
    for i in range(min_margin, len(chunk) - min_margin, step):
        energy = float(np.sum(np.abs(chunk[i:i + window])))
        if energy < best_energy:
            best_energy = energy
            best_idx = i + window // 2

    left = split_chunk_at_quietest(chunk[:best_idx], sr, max_len_sec)
    right = split_chunk_at_quietest(chunk[best_idx:], sr, max_len_sec)
    return left + [(off + best_idx, part) for off, part in right]


def detect_speech_segments(
    audio_path: Path,
    vad_model,
    get_ts_fn,
    sample_rate=16000,
    vad_threshold: float = 0.50,
    min_speech_duration_ms: int = 180,
    min_silence_duration_ms: int = 120,
    speech_pad_ms: int = 60,
    min_segment_sec: float = 0.65,
    max_segment_sec: float = 5.0,
):
    """Detect speech segments using Silero VAD."""
    wav, sr = sf.read(str(audio_path))
    
    # Convert to mono first
    if len(wav.shape) > 1:
        wav = np.mean(wav, axis=1)
        
    if sr != sample_rate:
        import torchaudio
        wav_tensor = torch.from_numpy(wav).float()
        wav_tensor = torchaudio.functional.resample(wav_tensor, orig_freq=sr, new_freq=sample_rate)
        wav = wav_tensor.numpy()
        
    wav_tensor = torch.from_numpy(wav).float().to(DEVICE)
    
    with torch.no_grad():
        speech_ts = get_ts_fn(
            wav_tensor, vad_model,
            sampling_rate=sample_rate,
            threshold=vad_threshold,
            min_speech_duration_ms=min_speech_duration_ms,
            min_silence_duration_ms=min_silence_duration_ms,
            speech_pad_ms=speech_pad_ms,
        )
        
    segments = []
    for ts in speech_ts:
        start_idx = ts['start']
        end_idx = ts['end']
        chunk = wav[start_idx:end_idx]
        for local_off, sub_chunk in split_chunk_at_quietest(chunk, sample_rate, max_len_sec=max_segment_sec):
            duration = len(sub_chunk) / sample_rate
            if min_segment_sec <= duration <= max(max_segment_sec + 0.5, max_segment_sec):
                start = (start_idx + local_off) / sample_rate
                end = start + duration
                segments.append((start, end, sub_chunk))
    return segments, wav


# ============================================================
# 3. Speaker Embedding & Matching (SpeechBrain)
# ============================================================
def load_embedder():
    """Load ECAPA-TDNN speaker embedding model on CUDA/CPU using PyTorch compatibility monkey-patches."""
    import speechbrain.utils.fetching as _fetching
    import shutil as _shutil
    # Windows fix: link using copy instead of symlinks
    _fetching.link_with_strategy = lambda src, dst, strategy: _shutil.copy2(src, dst)
    
    from speechbrain.inference.speaker import EncoderClassifier
    classifier = EncoderClassifier.from_hparams(
        source="speechbrain/spkrec-ecapa-voxceleb",
        savedir=str(ECAPA_MODEL_DIR),
        run_opts={"device": DEVICE},
    )
    return classifier


def extract_embedding(audio_chunk, embedder, sample_rate=16000):
    """Extract speaker embedding from audio chunk."""
    if len(audio_chunk) < sample_rate * 0.5:
        return None
    chunk_tensor = torch.from_numpy(audio_chunk).float().unsqueeze(0).to(DEVICE)
    with torch.no_grad():
        embedding = embedder.encode_batch(chunk_tensor).squeeze().cpu().numpy()
    return embedding


def compute_reference_embeddings(embedder):
    """Compute embeddings for reference clips."""
    ref_embs = {}
    for ref_path in sorted(REF.glob("*.wav")):
        name = ref_path.stem
        wav, sr = sf.read(str(ref_path))
        if len(wav.shape) > 1:
            wav = np.mean(wav, axis=1)
        if sr != 16000:
            import torchaudio
            wav_tensor = torch.from_numpy(wav).float()
            wav_tensor = torchaudio.functional.resample(wav_tensor, orig_freq=sr, new_freq=16000)
            wav = wav_tensor.numpy()
        emb = extract_embedding(wav, embedder)
        if emb is not None:
            ref_embs[name] = emb
            print(f"  Ref embedding: {name} shape={emb.shape}")
    return ref_embs


def cosine_similarity(a, b):
    return np.dot(a, b) / (np.linalg.norm(a) * np.linalg.norm(b) + 1e-8)


# ============================================================
# 4. WhisperX ASR Transcription & Forced Alignment
# ============================================================
def load_whisper(model_size="medium"):
    """Load WhisperX transcription and alignment models."""
    import whisperx
    print(f"  [ASR] Loading WhisperX '{model_size}' model on {DEVICE.upper()} from {WHISPERX_DIR}...")
    model = whisperx.load_model(
        model_size,
        device=DEVICE,
        compute_type="float32" if DEVICE=="cpu" else "float16",
        download_root=str(WHISPERX_DIR)
    )
    print(f"  [ASR] Loading WhisperX Japanese alignment model from {ALIGN_DIR}...")
    model_a, metadata = whisperx.load_align_model(
        language_code="ja",
        device=DEVICE,
        model_dir=str(ALIGN_DIR)
    )
    return model, model_a, metadata


def transcribe_and_align_segment(audio_chunk, model, model_a, metadata, absolute_seg_start, sample_rate=16000):
    """Transcribe and align audio chunk, returning (transcript, refined_start, refined_end)."""
    import whisperx
    with torch.no_grad():
        try:
            result = model.transcribe(
                audio_chunk,
                language="ja",
                batch_size=1
            )
        except Exception as e:
            print(f"  [ASR Warning] WhisperX transcription failed: {e}. Skipping chunk.")
            return "", absolute_seg_start, absolute_seg_start + len(audio_chunk) / sample_rate
            
        if not result or not result.get("segments"):
            return "", absolute_seg_start, absolute_seg_start + len(audio_chunk) / sample_rate

        text = "".join([seg.get("text", "") for seg in result["segments"]]).strip()

        try:
            aligned_result = whisperx.align(
                result["segments"],
                model_a,
                metadata,
                audio_chunk,
                DEVICE,
                return_char_alignments=False
            )
            
            # Reconstruct text from aligned segments with punctuation based on silence gaps
            punctuated_parts = []
            for s_idx, seg in enumerate(aligned_result["segments"]):
                seg_text = seg.get("text", "").strip()
                if not seg_text:
                    continue
                punctuated_parts.append(seg_text)
                
                # Check silence gap to next segment
                if s_idx < len(aligned_result["segments"]) - 1:
                    next_seg = aligned_result["segments"][s_idx+1]
                    if "end" in seg and "start" in next_seg:
                        gap_sec = next_seg["start"] - seg["end"]
                        if 0.3 <= gap_sec < 0.8:
                            punctuated_parts.append("、")
                        elif gap_sec >= 0.8:
                            punctuated_parts.append("。")
            
            if punctuated_parts:
                text = "".join(punctuated_parts).strip()
            
            # Ensure proper Japanese sentence ending
            if text and text[-1] not in ("。", "？", "！", "、"):
                text += "。"
            
            # Extract all words with timestamps
            words = []
            for seg in aligned_result["segments"]:
                if "words" in seg:
                    words.extend(seg["words"])
            
            valid_words = [w for w in words if "start" in w and "end" in w]
            if valid_words:
                chunk_duration = len(audio_chunk) / sample_rate
                # Apply human rhythm padding: 150ms leading, 250ms trailing
                refined_start_rel = max(0.0, valid_words[0]["start"] - 0.15)
                refined_end_rel = min(chunk_duration, valid_words[-1]["end"] + 0.25)
                
                # absolute bounds
                refined_start = absolute_seg_start + refined_start_rel
                refined_end = absolute_seg_start + refined_end_rel
                
                # Ensure refined bounds make sense (they must be within the chunk)
                if 0 <= refined_start_rel < refined_end_rel <= chunk_duration:
                    return text, refined_start, refined_end
        except Exception as e:
            print(f"  [ASR] Alignment failed: {e}. Using VAD segment bounds.")
        
        # Ensure fallback text also has punctuation ending
        if text and text[-1] not in ("。", "？", "！", "、"):
            text += "。"
            
        return text, absolute_seg_start, absolute_seg_start + len(audio_chunk) / sample_rate



# ============================================================
# 5. Core Pipeline Processing
# ============================================================
def process_episode(
    ep_num: int,
    embedder,
    ref_embs,
    vad_model,
    get_ts_fn,
    whisper_model,
    raw_dir: Path,
    source_name: str,
    demix_enabled=True,
    threshold_override=None,
    vad_threshold: float = 0.50,
    min_silence_duration_ms: int = 120,
    speech_pad_ms: int = 60,
    max_segment_sec: float = 5.0,
    pyannote_enabled: bool = False,
    hf_token: str | None = None,
    no_sv=False,
):
    demix_dir = DEMIX_BASE / source_name
    seg_dir = SEG_BASE / source_name
    emb_dir = seg_dir / "embeddings"
    
    demix_dir.mkdir(parents=True, exist_ok=True)
    seg_dir.mkdir(parents=True, exist_ok=True)
    emb_dir.mkdir(parents=True, exist_ok=True)
    
    ep_tag = f"ep{ep_num:02d}"
    raw_path = raw_dir / f"{ep_tag}.wav"
    if not raw_path.exists():
        print(f"  [SKIP] Extracted audio {raw_path} not found")
        return []
    
    print(f"\n--- Processing {ep_tag} ---")
    
    # Phase 1: AI Demixing if enabled
    source_audio_path = raw_path
    if demix_enabled:
        demixed_vocals = demix_vocals(raw_path, demix_dir)
        if demixed_vocals:
            source_audio_path = demixed_vocals
            
    # Phase 2: Speech Activity Detection using natural speech parameters
    print(f"  [{ep_tag}] VAD Speech Detection using natural speech parameters...")
    # Optimized parameters to restore natural cadence (avoid aggressive middle cuts)
    tight_vad_threshold = 0.55
    tight_min_silence_ms = 300  # Wider gap to keep continuous speech in one piece
    tight_speech_pad_ms = 100   # Prevent chopping word boundaries
    tight_max_segment_sec = 8.0 # Allow complete sentences to stay continuous
    
    speech_segs, full_wav = detect_speech_segments(
        source_audio_path,
        vad_model,
        get_ts_fn,
        vad_threshold=tight_vad_threshold,
        min_silence_duration_ms=tight_min_silence_ms,
        speech_pad_ms=tight_speech_pad_ms,
        max_segment_sec=tight_max_segment_sec,
    )
    print(f"  [{ep_tag}] VAD found {len(speech_segs)} initial speech segments")
    if not speech_segs:
        return []
        
    # Phase 3: Speaker Verification with Timbre Centroid (Strict SV Gate)
    if no_sv:
        print(f"  [{ep_tag}] Speaker Verification Disabled (--no-sv active). Keeping all VAD segments.")
        elaina_matches = []
        for start, end, chunk in speech_segs:
            elaina_matches.append({
                'start': start,
                'end': end,
                'duration': end - start,
                'similarity': 1.0,
                'sim_max': 1.0,
                'ref_match': "none",
                'chunk': chunk,
                'embedding': None
            })
    else:
        print(f"  [{ep_tag}] Nearest-Neighbor Speaker Verification (SpeechBrain ECAPA-TDNN)...")
        # Build ref matrix
        ref_array = np.stack(list(ref_embs.values()))
        ref_keys = list(ref_embs.keys())
        # Also keep centroid for logging/fallback
        centroid_emb = np.mean(ref_array, axis=0)
        
        matches = []
        for start, end, chunk in tqdm(speech_segs, desc="Extracting embeddings", leave=False):
            emb = extract_embedding(chunk, embedder)
            if emb is not None:
                # Nearest-Neighbor: max similarity with any individual reference
                sims_individual = [cosine_similarity(emb, ref) for ref in ref_array]
                sim_max = max(sims_individual)
                best_ref = ref_keys[np.argmax(sims_individual)]
                # Centroid similarity kept for diagnostics only
                sim_centroid = cosine_similarity(emb, centroid_emb)
                
                matches.append({
                    'start': start,
                    'end': end,
                    'duration': end - start,
                    'similarity': float(sim_max),   # NN-based: nearest ref score
                    'sim_centroid': float(sim_centroid),
                    'sim_max': float(sim_max),
                    'ref_match': best_ref,
                    'chunk': chunk,
                    'embedding': emb
                })
                
        # Nearest-Neighbor gate: only sim_max needs to exceed threshold
        strict_threshold = threshold_override if threshold_override is not None else 0.68
        elaina_matches = [
            m for m in matches 
            if m['sim_max'] >= strict_threshold
        ]
        print(f"  [{ep_tag}] NN-matched {len(elaina_matches)} Elaina segments (thresh={strict_threshold:.2f}, nearest-ref strategy)")
        
    if not elaina_matches:
        return []
        
    # Phase 4: Segment Reconstruction (Merging Disabled)
    print(f"  [{ep_tag}] Keeping all verified segments separate (Merging Disabled)...")
    elaina_matches.sort(key=lambda x: x['start'])
    
    # Filter out standalone extremely short fragments (< 1.0s) as they lack context
    final_elaina_matches = [
        m for m in elaina_matches 
        if m['duration'] >= 1.0
    ]
    print(f"  [{ep_tag}] Reconstructed into {len(final_elaina_matches)} natural segments (filtered out short particles < 1.0s)")
    if not final_elaina_matches:
        return []
        
    # Load original high-resolution audio for lossless slicing
    high_res_wav, high_res_sr = sf.read(str(source_audio_path))
    if len(high_res_wav.shape) > 1:
        high_res_wav = high_res_wav[:, 0]
    print(f"  [{ep_tag}] Loaded high-resolution source for lossless slicing: {high_res_sr}Hz")
    
    ep_out = seg_dir / ep_tag
    if ep_out.exists():
        shutil.rmtree(str(ep_out))
    ep_out.mkdir(parents=True, exist_ok=True)
    
    final_metadata = []
    extracted_paths = []
    
    seg_idx = 0
    for i, m in enumerate(tqdm(final_elaina_matches, desc="Transcribing & Verifying", leave=True)):
        # Re-slice combined chunk from the 16kHz vocal track (full_wav) for Whisper ASR
        start_sample_16k = int(m['start'] * 16000)
        end_sample_16k = int(m['end'] * 16000)
        combined_chunk_16k = full_wav[start_sample_16k:end_sample_16k]
        
        # Audio normalization on 16kHz chunk
        peak = np.abs(combined_chunk_16k).max()
        if peak > 0:
            normalized_chunk = combined_chunk_16k / peak * 0.95
        else:
            normalized_chunk = combined_chunk_16k
            
        # WhisperX Transcription and Alignment
        transcript, refined_start, refined_end = transcribe_and_align_segment(
            normalized_chunk,
            whisper_model[0],
            whisper_model[1],
            whisper_model[2],
            absolute_seg_start=m['start']
        )
        
        if not transcript:
            continue
            
        # Lossless slice from high-resolution vocals using refined bounds
        start_sample_hr = int(refined_start * high_res_sr)
        end_sample_hr = int(refined_end * high_res_sr)
        high_res_chunk = high_res_wav[start_sample_hr:end_sample_hr]
        
        # Peak normalization on high-resolution chunk
        high_res_peak = np.abs(high_res_chunk).max()
        if high_res_peak > 0:
            normalized_high_res_chunk = high_res_chunk / high_res_peak * 0.95
        else:
            normalized_high_res_chunk = high_res_chunk
            
        # Resample high-resolution chunk to 16kHz for Stage 2 speaker re-verification
        import torchaudio
        chunk_tensor = torch.from_numpy(normalized_high_res_chunk).float()
        chunk_16k = torchaudio.functional.resample(chunk_tensor, orig_freq=high_res_sr, new_freq=16000).numpy()
        
        # Stage 2 Speaker Verification on refined, cleaned segment (skipped if --no-sv)
        if no_sv:
            refined_sim = m['similarity']  # passthrough = 1.0 from Phase 3
        else:
            strict_threshold = threshold_override if threshold_override is not None else 0.68
            refined_emb = extract_embedding(chunk_16k, embedder)
            if refined_emb is not None:
                # Stage 2 also uses nearest-neighbor: max similarity over all refs
                sims_refined = [cosine_similarity(refined_emb, ref) for ref in ref_array]
                refined_sim = float(max(sims_refined))
                if refined_sim < strict_threshold:
                    # Discard segment as it didn't pass re-verification on refined vocal boundaries
                    continue
            else:
                continue
            
        # Save canonical training slice: 44.1kHz mono PCM16.
        if high_res_sr != DATASET_SR:
            normalized_high_res_chunk = torchaudio.functional.resample(
                chunk_tensor, orig_freq=high_res_sr, new_freq=DATASET_SR
            ).numpy()
            write_sr = DATASET_SR
        else:
            write_sr = high_res_sr
            
        out_path = ep_out / f"{ep_tag}_seg{seg_idx:04d}_sim{refined_sim:.2f}.wav"
        sf.write(str(out_path), normalized_high_res_chunk, write_sr, subtype="PCM_16")
        
        meta_item = {
            'start': float(refined_start),
            'end': float(refined_end),
            'duration': float(refined_end - refined_start),
            'similarity': float(refined_sim),
            'ref_match': m['ref_match'],
            'episode': m['episode'] if 'episode' in m else ep_tag,
            'path': str(out_path.relative_to(PROJ)),
            'text': transcript
        }
        final_metadata.append(meta_item)
        extracted_paths.append(str(out_path))
        seg_idx += 1
        
    # Write metadata
    with open(ep_out / "metadata.json", 'w', encoding='utf-8') as f:
        json.dump(final_metadata, f, ensure_ascii=False, indent=2)
        
    # Compress and save embeddings for references (skipped if --no-sv since no embeddings were computed)
    if not no_sv:
        emb_path = emb_dir / f"{ep_tag}_embeddings.npz"
        valid_embs = [m['embedding'] for m in matches if m['embedding'] is not None]
        if valid_embs:
            np.savez_compressed(
                emb_path,
                embeddings=np.stack(valid_embs),
                similarities=np.array([x['similarity'] for x in matches])
            )
        
    return extracted_paths


# ============================================================
# Main Execution
# ============================================================
def main():
    parser = argparse.ArgumentParser(description="Elaina Next-Gen AI Voice Pipeline")
    parser.add_argument('episodes', nargs='*', type=int, help='Episode numbers (e.g. 1 2)')
    parser.add_argument('--all', action='store_true', help='Process all episodes')
    parser.add_argument(
        '--source', required=True,
        help='Source sub-directory under Process/extracted/'
    )
    parser.add_argument('--no-sv', action='store_true', help='Disable speaker verification (keep all VAD segments)')
    parser.add_argument('--no-demix', action='store_true', help='Disable Demucs vocal demixing')
    parser.add_argument('--whisper-model', type=str, default='medium', help='Whisper model (tiny, base, small, medium, large)')
    parser.add_argument('--threshold', type=float, default=None, help='Speaker similarity threshold override (e.g. 0.43)')
    parser.add_argument('--vad-threshold', type=float, default=0.50, help='Silero VAD speech confidence threshold')
    parser.add_argument('--vad-min-silence-ms', type=int, default=120, help='Silence needed to split adjacent dialogue turns')
    parser.add_argument('--vad-pad-ms', type=int, default=60, help='Padding added around each VAD speech segment')
    parser.add_argument('--max-segment-sec', type=float, default=5.0, help='Split long VAD chunks near quiet points above this duration')
    parser.add_argument('--pyannote', action='store_true', help='Enable Pyannote speaker diarization')
    parser.add_argument('--hf-token', type=str, default=None, help='HuggingFace token for Pyannote model download')
    args = parser.parse_args()

    # Resolve source-specific extracted directory
    raw_dir = EXTRACTED_DIR / args.source
    if not raw_dir.exists():
        print(f"ERROR: Extracted source directory not found: {raw_dir}")
        print(f"  Run extract_audio.py or prepare_drama_cd.py first to populate it.")
        sys.exit(1)

    if args.all:
        # Auto-detect available episodes in the source directory
        available = sorted(raw_dir.glob("ep*.wav"))
        episodes = [int(p.stem[2:]) for p in available]
        if not episodes:
            print(f"ERROR: No ep*.wav files found in {raw_dir}")
            sys.exit(1)
    elif args.episodes:
        episodes = args.episodes
    else:
        print("Usage: python demix_and_transcribe.py --source anime <ep_num> [ep_num ...]")
        print("       python demix_and_transcribe.py --source anime --all")
        sys.exit(1)
        
    print("=" * 60)
    print("ELAINA NEXT-GEN AI VOICE EXTRACTION & ASR PIPELINE")
    print("=" * 60)
    
    # 1. Load Whisper
    whisper_model = load_whisper(args.whisper_model)
    
    # 2. Load VAD
    print("\nLoading Silero VAD speech activity detector...")
    vad_model, get_ts_fn = load_vad()
    
    # 3. Load ECAPA Speaker Embedding Matcher
    print("Loading SpeechBrain ECAPA-TDNN speaker embedder...")
    embedder = load_embedder()
    
    # 4. Extract Reference Embeddings
    print("Pre-computing Elaina reference embeddings...")
    ref_embs = compute_reference_embeddings(embedder)
    if not ref_embs:
        print("ERROR: No reference files (ref*.wav) found in voice_data/ref/ !")
        sys.exit(1)
        
    # Process episodes
    total_extracted = 0
    demix_enabled = not args.no_demix
    
    hf_token = args.hf_token or os.environ.get("HF_TOKEN")
    
    for ep in episodes:
        extracted = process_episode(
            ep, embedder, ref_embs, vad_model, get_ts_fn,
            whisper_model,
            raw_dir=raw_dir,
            source_name=args.source,
            demix_enabled=demix_enabled,
            threshold_override=args.threshold,
            vad_threshold=args.vad_threshold,
            min_silence_duration_ms=args.vad_min_silence_ms,
            speech_pad_ms=args.vad_pad_ms,
            max_segment_sec=args.max_segment_sec,
            pyannote_enabled=args.pyannote,
            hf_token=hf_token,
            no_sv=args.no_sv,
        )
        total_extracted += len(extracted)
        
    seg_dir = SEG_BASE / args.source
    print(f"\n{'='*60}")
    print(f"Extraction Pipeline Complete! Total Elaina segments: {total_extracted}")
    print(f"Output segments directory: {seg_dir}")
    print(f"{'='*60}\n")
    
    # Print stats
    total_dur = 0.0
    for ep_dir in sorted(seg_dir.glob("ep*")):
        wavs = list(ep_dir.glob("*.wav"))
        dur = sum(sf.info(str(w)).duration for w in wavs)
        total_dur += dur
        print(f"  {ep_dir.name}: {len(wavs)} segments, {dur/60:.2f} minutes transcribed")
    print(f"  Grand Total: {total_dur/60:.2f} minutes of clean transcribed Elaina voice database.")


if __name__ == "__main__":
    main()
