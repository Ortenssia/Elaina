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
import re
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

from reference_integrity import DEFAULT_MANIFEST, load_verified_reference_paths
from voice_separation import (
    PROFILES as SEPARATION_PROFILES,
    SeparationError,
    profile_for_source,
    separate_audio,
)
from utterance_segmentation import (
    SegmentationConfig,
    SpeechIsland,
    allocate_complete_unit_bounds,
    assemble_speech_islands,
    semantic_review_reason,
    split_aligned_spans,
)
from asr_alignment import load_asr_backend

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
VAD_DEVICE = "cpu"
print(f"Using device: {DEVICE.upper()}")


# ============================================================
# 1. AI Vocal Demixing (Demucs)
# ============================================================
def demix_vocals(
    audio_path: Path,
    output_dir: Path,
    profile_name: str | None = None,
    force: bool = False,
) -> Path:
    """Separate vocals without silently falling back to mixed source audio."""
    source_name = output_dir.name
    profile = (
        SEPARATION_PROFILES[profile_name]
        if profile_name is not None
        else profile_for_source(source_name)
    )
    vocals, residual, manifest = separate_audio(
        audio_path,
        output_dir,
        profile,
        model_cache_dir=DEMUCS_MODEL_DIR,
        hf_cache_dir=HF_MODEL_DIR,
        force=force,
    )
    print(f"  [Demix] Vocals: {vocals}")
    print(f"  [Demix] Residual: {residual}")
    print(f"  [Demix] Manifest: {manifest}")
    return vocals


# ============================================================
# 2. Voice Activity Detection (Silero VAD)
# ============================================================
def load_vad():
    """Load Silero VAD from the project cache without a network lookup."""
    hub_dir = SILERO_VAD_MODEL_DIR / "Hub"
    local_repo = hub_dir / "snakers4_silero-vad_master"
    if not (local_repo / "hubconf.py").is_file():
        raise RuntimeError(
            f"Local Silero VAD repository is missing: {local_repo}. "
            "Populate the project model cache before running voice cleaning."
        )
    torch.hub.set_dir(str(hub_dir))
    model, utils = torch.hub.load(
        repo_or_dir=str(local_repo),
        model='silero_vad',
        source='local',
        force_reload=False,
        trust_repo=True,
    )
    get_speech_timestamps = utils[0]
    # Silero VAD is a small recurrent model evaluated frame by frame. Keeping
    # it on CPU avoids thousands of tiny CUDA synchronizations and leaves GPU
    # memory/bandwidth for Demucs and ASR.
    return model.to(VAD_DEVICE), get_speech_timestamps


class DetectedSpeechSegment:
    """Backward-compatible three-value segment with boundary evidence."""

    def __init__(self, start: float, end: float, chunk: np.ndarray, boundary):
        self.start = start
        self.end = end
        self.chunk = chunk
        self.boundary = boundary

    def __iter__(self):
        yield self.start
        yield self.end
        yield self.chunk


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
    max_segment_sec: float = 8.0,
    hard_max_segment_sec: float = 12.0,
    sentence_pause_ms: int = 650,
    head_pad_ms: int | None = None,
    tail_pad_ms: int | None = None,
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
        
    wav_tensor = torch.from_numpy(wav).float().to(VAD_DEVICE)
    
    with torch.no_grad():
        speech_ts = get_ts_fn(
            wav_tensor, vad_model,
            sampling_rate=sample_rate,
            threshold=vad_threshold,
            min_speech_duration_ms=min_speech_duration_ms,
            min_silence_duration_ms=min_silence_duration_ms,
            # Measure real inter-island gaps first. Padding is applied once at
            # the final utterance boundary, so it cannot erase pause evidence.
            speech_pad_ms=0,
        )
    config = SegmentationConfig(
        min_utterance_seconds=min_segment_sec,
        soft_max_seconds=max_segment_sec,
        hard_max_seconds=hard_max_segment_sec,
        sentence_pause_seconds=sentence_pause_ms / 1000.0,
        head_pad_seconds=(head_pad_ms if head_pad_ms is not None else speech_pad_ms) / 1000.0,
        tail_pad_seconds=(tail_pad_ms if tail_pad_ms is not None else speech_pad_ms) / 1000.0,
    )
    islands = [
        SpeechIsland(ts["start"] / sample_rate, ts["end"] / sample_rate)
        for ts in speech_ts
    ]
    boundaries = assemble_speech_islands(
        islands, config, audio_duration=len(wav) / sample_rate
    )
    segments = []
    for boundary in boundaries:
        start_idx = int(round(boundary.start * sample_rate))
        end_idx = int(round(boundary.end * sample_rate))
        chunk = wav[start_idx:end_idx]
        segments.append(
            DetectedSpeechSegment(boundary.start, boundary.end, chunk, boundary)
        )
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


def compute_reference_embeddings(embedder, reference_paths: list[Path]):
    """Compute embeddings for references approved by an enrollment manifest."""
    ref_embs = {}
    for ref_path in sorted(reference_paths):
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
def load_whisper(model_size="medium", backend_name="auto"):
    """Load a local Japanese ASR backend with aligned timing spans."""
    print(
        f"  [ASR] Loading backend={backend_name}, model={model_size} "
        f"on {DEVICE.upper()} from {WHISPERX_DIR}..."
    )
    backend = load_asr_backend(
        model_size,
        backend_name,
        device=DEVICE,
        model_root=WHISPERX_DIR,
        alignment_root=ALIGN_DIR,
        openai_model_root=WHISPER_MODEL_DIR,
    )
    print(f"  [ASR] Active backend: {backend.name}")
    return backend


def _finish_japanese_sentence(text: str) -> str:
    text = (
        text.strip()
        .replace("?", "？")
        .replace("!", "！")
        .replace(",", "、")
    )
    text = re.sub(r"([？！])。+$", r"\1", text)
    if text and text[-1] not in ("。", "？", "！", "、", "…"):
        text += "。"
    return text


def transcribe_and_align_segment(
    audio_chunk,
    asr_backend,
    absolute_seg_start,
    sample_rate=16000,
    segmentation_config: SegmentationConfig | None = None,
):
    """Transcribe a generous context and return word-safe transcript units."""
    config = segmentation_config or SegmentationConfig()
    chunk_duration = len(audio_chunk) / sample_rate
    with torch.no_grad():
        try:
            result = asr_backend.transcribe(audio_chunk)
        except Exception as e:
            print(f"  [ASR Warning] Transcription failed: {e}. Skipping chunk.")
            return []
            
        if not result.text or not result.spans:
            return []

        text = result.text

        try:
            units = split_aligned_spans(result.spans, config)
            allocated_bounds = allocate_complete_unit_bounds(units, chunk_duration)
            results = []
            for unit, (start_rel, end_rel) in zip(units, allocated_bounds):
                if end_rel <= start_rel:
                    continue
                results.append(
                    {
                        "text": _finish_japanese_sentence(unit.text),
                        "start": absolute_seg_start + start_rel,
                        "end": absolute_seg_start + end_rel,
                        "boundary_reason": unit.boundary_reason,
                        "boundary_confidence": unit.boundary_confidence,
                        "accepted": unit.accepted,
                        "quarantine_reason": unit.quarantine_reason,
                        "asr_backend": result.backend,
                    }
                )
            if results:
                return results
        except Exception as e:
            print(f"  [ASR] Alignment failed: {e}. Using VAD segment bounds.")

        text = _finish_japanese_sentence(text)
        return [
            {
                "text": text,
                "start": absolute_seg_start,
                "end": absolute_seg_start + chunk_duration,
                "boundary_reason": "alignment_fallback",
                "boundary_confidence": 0.0,
                "asr_backend": result.backend,
                "accepted": bool(text) and chunk_duration <= config.hard_max_seconds,
                "quarantine_reason": (
                    None
                    if text and chunk_duration <= config.hard_max_seconds
                    else "alignment_failed_or_overlong"
                ),
            }
        ]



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
    separation_profile: str | None = None,
    threshold_override=None,
    vad_threshold: float = 0.50,
    min_silence_duration_ms: int = 120,
    speech_pad_ms: int = 60,
    max_segment_sec: float = 8.0,
    hard_max_segment_sec: float = 12.0,
    sentence_pause_ms: int = 650,
    head_pad_ms: int | None = None,
    tail_pad_ms: int | None = None,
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
        source_audio_path = demix_vocals(
            raw_path, demix_dir, profile_name=separation_profile
        )
            
    # Phase 2: Speech Activity Detection using natural speech parameters
    print(f"  [{ep_tag}] VAD Speech Detection using natural speech parameters...")
    speech_segs, full_wav = detect_speech_segments(
        source_audio_path,
        vad_model,
        get_ts_fn,
        vad_threshold=vad_threshold,
        min_silence_duration_ms=min_silence_duration_ms,
        speech_pad_ms=speech_pad_ms,
        max_segment_sec=max_segment_sec,
        hard_max_segment_sec=hard_max_segment_sec,
        sentence_pause_ms=sentence_pause_ms,
        head_pad_ms=head_pad_ms,
        tail_pad_ms=tail_pad_ms,
    )
    boundary_quarantine = [
        {
            "start": segment.start,
            "end": segment.end,
            "reason": segment.boundary.quarantine_reason,
            "boundary_reason": segment.boundary.boundary_reason,
        }
        for segment in speech_segs
        if not segment.boundary.accepted
    ]
    speech_segs = [segment for segment in speech_segs if segment.boundary.accepted]
    print(
        f"  [{ep_tag}] VAD assembled {len(speech_segs)} utterance candidates; "
        f"quarantined {len(boundary_quarantine)} unsafe boundaries"
    )
    if not speech_segs:
        return []
        
    # Phase 3: Speaker Verification with Timbre Centroid (Strict SV Gate)
    if no_sv:
        print(f"  [{ep_tag}] Speaker Verification Disabled (--no-sv active). Keeping all VAD segments.")
        elaina_matches = []
        for segment in speech_segs:
            start, end, chunk = segment
            elaina_matches.append({
                'start': start,
                'end': end,
                'duration': end - start,
                'similarity': 1.0,
                'sim_max': 1.0,
                'ref_match': "none",
                'chunk': chunk,
                'embedding': None,
                'acoustic_boundary': segment.boundary,
            })
    else:
        print(f"  [{ep_tag}] Nearest-Neighbor Speaker Verification (SpeechBrain ECAPA-TDNN)...")
        # Build ref matrix
        ref_array = np.stack(list(ref_embs.values()))
        ref_keys = list(ref_embs.keys())
        # Also keep centroid for logging/fallback
        centroid_emb = np.mean(ref_array, axis=0)
        
        matches = []
        for segment in tqdm(speech_segs, desc="Extracting embeddings", leave=False):
            start, end, chunk = segment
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
                    'embedding': emb,
                    'acoustic_boundary': segment.boundary,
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
        
    # Phase 4: ASR/alignment refines the pause-assembled utterance candidates.
    print(f"  [{ep_tag}] Refining pause-assembled utterances with WhisperX alignment...")
    elaina_matches.sort(key=lambda x: x['start'])
    
    final_elaina_matches = elaina_matches
    print(f"  [{ep_tag}] {len(final_elaina_matches)} verified utterance contexts ready for alignment")
    if not final_elaina_matches:
        return []
        
    # Load original high-resolution audio for lossless slicing
    high_res_wav, high_res_sr = sf.read(str(source_audio_path))
    if len(high_res_wav.shape) > 1:
        high_res_wav = np.mean(high_res_wav, axis=1)
    print(f"  [{ep_tag}] Loaded high-resolution source for lossless slicing: {high_res_sr}Hz")
    
    ep_out = seg_dir / ep_tag
    if ep_out.exists():
        shutil.rmtree(str(ep_out))
    ep_out.mkdir(parents=True, exist_ok=True)
    
    final_metadata = []
    extracted_paths = []
    quarantine_metadata = list(boundary_quarantine)
    segmentation_config = SegmentationConfig(
        soft_max_seconds=max_segment_sec,
        hard_max_seconds=hard_max_segment_sec,
        sentence_pause_seconds=sentence_pause_ms / 1000.0,
        head_pad_seconds=(head_pad_ms if head_pad_ms is not None else speech_pad_ms) / 1000.0,
        tail_pad_seconds=(tail_pad_ms if tail_pad_ms is not None else speech_pad_ms) / 1000.0,
    )
    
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
            
        # WhisperX transcribes the generous acoustic context, then returns one
        # or more units split only at aligned gaps.
        transcript_units = transcribe_and_align_segment(
            normalized_chunk,
            whisper_model,
            absolute_seg_start=m['start'],
            segmentation_config=segmentation_config,
        )
        for unit in transcript_units:
            if not unit["accepted"]:
                quarantine_metadata.append(
                    {
                        "start": unit["start"],
                        "end": unit["end"],
                        "text": unit["text"],
                        "reason": unit["quarantine_reason"],
                        "boundary_reason": unit["boundary_reason"],
                    }
                )
                continue

            transcript = unit["text"]
            refined_start = float(unit["start"])
            refined_end = float(unit["end"])
            start_sample_hr = max(0, int(refined_start * high_res_sr))
            end_sample_hr = min(len(high_res_wav), int(refined_end * high_res_sr))
            high_res_chunk = high_res_wav[start_sample_hr:end_sample_hr].astype(np.float32)
            if len(high_res_chunk) == 0:
                continue

            # Preserve separated-vocal dynamics. Only protect against numeric
            # overflow instead of peak-normalizing every utterance.
            high_res_peak = float(np.max(np.abs(high_res_chunk)))
            if high_res_peak > 0.999:
                high_res_chunk = high_res_chunk * (0.999 / high_res_peak)

            import torchaudio
            chunk_tensor = torch.from_numpy(high_res_chunk).float()
            chunk_16k = torchaudio.functional.resample(
                chunk_tensor, orig_freq=high_res_sr, new_freq=16000
            ).numpy()

            if no_sv:
                refined_sim = m['similarity']
            else:
                strict_threshold = threshold_override if threshold_override is not None else 0.68
                refined_emb = extract_embedding(chunk_16k, embedder)
                if refined_emb is None:
                    continue
                sims_refined = [cosine_similarity(refined_emb, ref) for ref in ref_array]
                refined_sim = float(max(sims_refined))
                if refined_sim < strict_threshold:
                    continue

            if high_res_sr != DATASET_SR:
                output_audio = torchaudio.functional.resample(
                    chunk_tensor, orig_freq=high_res_sr, new_freq=DATASET_SR
                ).numpy()
                write_sr = DATASET_SR
            else:
                output_audio = high_res_chunk
                write_sr = high_res_sr

            out_path = ep_out / f"{ep_tag}_seg{seg_idx:04d}_sim{refined_sim:.2f}.wav"
            sf.write(str(out_path), output_audio, write_sr, subtype="PCM_16")

            acoustic = m["acoustic_boundary"]
            meta_item = {
                'start': refined_start,
                'end': refined_end,
                'duration': refined_end - refined_start,
                'similarity': float(refined_sim),
                'ref_match': m['ref_match'],
                'episode': m['episode'] if 'episode' in m else ep_tag,
                'path': str(out_path.relative_to(PROJ)),
                'text': transcript,
                'semantic_review_reason': semantic_review_reason(transcript),
                'boundary': {
                    'acoustic_reason': acoustic.boundary_reason,
                    'acoustic_confidence': acoustic.boundary_confidence,
                    'aligned_reason': unit['boundary_reason'],
                    'aligned_confidence': unit['boundary_confidence'],
                },
            }
            final_metadata.append(meta_item)
            extracted_paths.append(str(out_path))
            seg_idx += 1
        
    # Write metadata
    with open(ep_out / "metadata.json", 'w', encoding='utf-8') as f:
        json.dump(final_metadata, f, ensure_ascii=False, indent=2)
    with open(ep_out / "quarantine_metadata.json", 'w', encoding='utf-8') as f:
        json.dump(quarantine_metadata, f, ensure_ascii=False, indent=2)
        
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
    parser.add_argument(
        '--separation-profile', choices=sorted(SEPARATION_PROFILES), default=None,
        help='Named separation profile (default is source-aware)',
    )
    parser.add_argument('--whisper-model', type=str, default='medium', help='Whisper model (tiny, base, small, medium, large)')
    parser.add_argument(
        '--asr-backend',
        choices=['auto', 'whisperx', 'openai-whisper', 'faster-whisper'],
        default='auto',
        help='Local aligned ASR backend; auto falls back to faster-whisper',
    )
    parser.add_argument('--threshold', type=float, default=None, help='Speaker similarity threshold override (e.g. 0.43)')
    parser.add_argument('--vad-threshold', type=float, default=0.50, help='Silero VAD speech confidence threshold')
    parser.add_argument('--vad-min-silence-ms', type=int, default=120, help='Silence needed to split adjacent dialogue turns')
    parser.add_argument(
        '--vad-pad-ms', type=int, default=60,
        help='Backward-compatible final utterance head/tail padding',
    )
    parser.add_argument(
        '--max-segment-sec', type=float, default=8.0,
        help='Soft target; only split above it when a safe pause exists',
    )
    parser.add_argument(
        '--hard-max-segment-sec', type=float, default=12.0,
        help='Quarantine overlong speech when no safe split pause exists',
    )
    parser.add_argument(
        '--sentence-pause-ms', type=int, default=650,
        help='Acoustic pause treated as a strong sentence boundary',
    )
    parser.add_argument('--head-pad-ms', type=int, default=None)
    parser.add_argument('--tail-pad-ms', type=int, default=None)
    parser.add_argument(
        '--pyannote', action='store_true',
        help='Reserved; currently fails explicitly because diarization is not implemented',
    )
    parser.add_argument(
        '--reference-manifest', type=Path, default=DEFAULT_MANIFEST,
        help='Strict speaker enrollment manifest (legacy directory scanning is disabled)',
    )
    args = parser.parse_args()

    if args.pyannote:
        parser.error(
            "--pyannote is not implemented in this pipeline. Run an external "
            "diarization/overlap stage or omit the flag."
        )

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
    
    reference_paths: list[Path] = []
    if not args.no_sv:
        try:
            reference_paths = load_verified_reference_paths(args.reference_manifest)
        except (FileNotFoundError, ValueError, json.JSONDecodeError) as exc:
            parser.error(str(exc))

    # 1. Load Whisper
    whisper_model = load_whisper(args.whisper_model, args.asr_backend)
    
    # 2. Load VAD
    print("\nLoading Silero VAD speech activity detector...")
    vad_model, get_ts_fn = load_vad()
    
    # 3. Load ECAPA Speaker Embedding Matcher
    embedder = None
    if not args.no_sv:
        print("Loading SpeechBrain ECAPA-TDNN speaker embedder...")
        embedder = load_embedder()
    
    # 4. Extract Reference Embeddings
    ref_embs = {}
    if not args.no_sv:
        print("Pre-computing Elaina reference embeddings...")
        ref_embs = compute_reference_embeddings(embedder, reference_paths)
    if not args.no_sv and not ref_embs:
        print("ERROR: No approved reference embeddings could be computed.")
        sys.exit(1)
        
    # Process episodes
    total_extracted = 0
    demix_enabled = not args.no_demix
    
    for ep in episodes:
        try:
            extracted = process_episode(
                ep, embedder, ref_embs, vad_model, get_ts_fn,
                whisper_model,
                raw_dir=raw_dir,
                source_name=args.source,
                demix_enabled=demix_enabled,
                separation_profile=args.separation_profile,
                threshold_override=args.threshold,
                vad_threshold=args.vad_threshold,
                min_silence_duration_ms=args.vad_min_silence_ms,
                speech_pad_ms=args.vad_pad_ms,
                max_segment_sec=args.max_segment_sec,
                hard_max_segment_sec=args.hard_max_segment_sec,
                sentence_pause_ms=args.sentence_pause_ms,
                head_pad_ms=args.head_pad_ms,
                tail_pad_ms=args.tail_pad_ms,
                no_sv=args.no_sv,
            )
        except SeparationError as exc:
            print(f"ERROR: {exc}")
            return 1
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
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
