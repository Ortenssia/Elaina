---
name: Multimodal Voice Processing and Speaker Diarization
description: Establishes an advanced AI pipeline for vocal isolation, visual anime-face tracking, active speaker detection, and LLM-assisted semantic dialog alignment.
---

# Multimodal Voice Processing & Speaker Diarization (MVED)

This skill documents and implements the architecture, technology stack, and step-by-step procedures to build a high-fidelity vocal dataset for anime characters. By integrating audio, visual, and textual modalities, it solves the problem of overlapping voices,声线相似 (similar voice prints), and emotional voice drift in character dialogue turns.

---

## 1. Pipeline Architecture

To achieve pristine character dataset isolation, we combine three layers of analysis. This allows the system to determine character identity even when the character is screaming, whispering, or talking over background music:

1. **Audio Layer**: Uses AI demixing to remove BGM/effects, applies Voice Activity Detection (VAD) to locate speech, and computes speaker embeddings (ECAPA-TDNN) to verify speaker identity.
2. **Visual Layer**: Extracts video frames, detects and clusters anime faces, and tracks lips/mouth movement patterns (Active Speaker Detection) to match voice pitch energy.
3. **Textual Layer**: Transcribes speech via Whisper ASR and uses an LLM to parse conversation context and persona traits (e.g. self-referring pronouns, speech style) to resolve identity.

```mermaid
graph TD
    V[Anime Video] -->|Demux| A[Raw Audio]
    V -->|Frame Splitting| F[Video Frames]
    
    A -->|Demucs| DA[Clean Vocals]
    DA -->|VAD Slicing| VA[Speech Segments]
    VA -->|ECAPA-TDNN| AE[Speaker Embeddings]
    
    F -->|Anime-RetinaFace| FD[Face Tracks]
    FD -->|DBSCAN Clustering| FC[Character Cluster ID]
    FC -->|TalkNet-ASD| ASD[Active Speaker Lip Sync]
    
    VA -->|Whisper ASR| TX[Japanese Text]
    TX -->|Context Prompting| LLM[LLM Dialogue Reasoning]
    
    AE -->|P_audio| Fusion[Late Fusion Decision Layer]
    ASD -->|P_visual| Fusion
    LLM -->|P_text| Fusion
    
    Fusion -->|44.1kHz Crop| DS[Final Pristine Dataset]
```

---

## 2. Dataset & Directory Layout

The multimodal pipeline reads and writes to structured directories inside the workspace and resource paths:

*   **Anime Video Source**: [魔女の旅々 动漫](file:///F:/Elaina/Voice/Data/Raw/%E9%AD%94%E5%A5%B3%E3%81%AE%E6%97%85%E3%80%85%20%E5%8A%A8%E6%BC%AB) (contains original MP4 files `魔女の旅 01.mp4` to `魔女の旅 12.mp4`).
*   **Drama CD Source**: [魔女の旅々 特装版ドラマCD](file:///F:/Elaina/Voice/Data/Raw/%E9%AD%94%E5%A5%B3%E3%81%AE%E6%97%85%E3%80%85%20%E7%89%B9%E8%A3%85%E7%89%88%E3%83%89%E3%83%A9%E3%83%9ECD) (contains external MP3 source audio copied into the project workspace).
*   **Extracted Raw WAVs**: [raw](file:///F:/Elaina/Voice/Elaina/raw) (contains extracted full-length episode audios `ep01.wav` to `ep12.wav`).
*   **Voice-print Reference Clips**: [ref](file:///F:/Elaina/Voice/Elaina/ref) (contains `ref01.wav`, `ref02.wav` used to compute reference speaker embeddings).
*   **Demucs Vocal/Background Separation**: [demucs](file:///F:/Elaina/Voice/Elaina/demucs) (stores Demucs `vocals.wav` / `no_vocals.wav` outputs grouped by episode).
*   **Pristine 44.1kHz Training Slices**: [segments](file:///F:/Elaina/Voice/Elaina/segments) and [processed_44100](file:///F:/Elaina/Voice/Elaina/processed_44100) (stores final mono PCM16 training clips plus metadata/filelists).
*   **Voice Processing Models**: [Engines](file:///F:/Elaina/Voice/Engines) stores model/cache directories with capitalized names: `Whisper`, `Ecapa`, `Demucs`, `SileroVad`, and `HuggingFace`.
*   **Skill Resources**: [resources](file:///F:/Elaina/Tool/skills/multimodal_voice_processing/resources) (holds dependencies like `lbpcascade_animeface.xml`).
*   **Diagnostic Visual Outputs**: [diagnostics](file:///F:/Elaina/Tool/skills/multimodal_voice_processing/diagnostics) (temporary directory holding diagnostic mouth crops and face tracking crops).

---

## 3. Environment Setup

All processing scripts run under the isolated `Elaina` Conda environment to avoid cross-boundary conflicts with inference engines.

### Prerequisites

Initialize the `Elaina` Conda environment with the required dependencies:

```powershell
# 1. Install GPU-accelerated PyTorch & Torchaudio (CUDA 12.1)
& "F:\Elaina\.conda\envs\Elaina\python.exe" -m pip install torch torchaudio --index-url https://download.pytorch.org/whl/cu121

# 2. Install Audio Processing Libraries
& "F:\Elaina\.conda\envs\Elaina\python.exe" -m pip install demucs speechbrain soundfile openai-whisper noisereduce pyannote.audio

# 3. Install Visual & Face Processing Libraries
& "F:\Elaina\.conda\envs\Elaina\python.exe" -m pip install opencv-python opencv-contrib-python gdown insightface-anime albumentations

# 4. Install LLM Interface Client
& "F:\Elaina\.conda\envs\Elaina\python.exe" -m pip install openai requests
```

---

## 4. Step-by-Step Implementation Guide

The pipeline operates in four logical phases:

### Phase 1: High-Resolution Audio Extraction & VAD
Run VAD-based slicing on the isolated vocal track.
1. Run vocal isolation using Demucs (already configured in [demix_and_transcribe.py](file:///F:/Elaina/Tool/voice/demix_and_transcribe.py), with outputs under `F:/Elaina/Voice/Elaina/demucs`).
2. Slide directly from the 44.1kHz lossless audio track using VAD boundaries to preserve full studio quality.
3. Save timestamps and initial audio similarity indices inside `metadata.json` for each episode.

### Phase 2: LLM Context Dialogue Filtering
Correct voice-print drift by auditing the conversational flow.
1. Group transcribed lines chronologically to reconstruct scene dialogues.
2. Feed the conversation window (current line + 3 preceding + 3 succeeding lines) to an LLM.
3. Ask the LLM to identify the speaker based on character personalities, speech registers (e.g., formal vs. casual), and specific grammatical habits (e.g. Elaina's polite自称 `私` vs. other characters).
4. Filter out any voice segment flagged by the LLM as not belonging to the target speaker.

### Phase 3: Visual Active Speaker Detection (ASD)
Align audio timestamps with facial mouth actions.
1. For speech segments with low or ambiguous voice print similarities, extract the corresponding video frame range using OpenCV.
2. Locate the anime face using Haar Cascades or an anime face detector.
3. Track the mouth bounding box and compute the mouth aspect ratio (MAR) or optical flow energy.
4. Verify if mouth movement matches the vocal energy. If the mouth is closed or another character is speaking, drop the segment.

### Phase 4: Dual-Model Cross-Validation & Fallback Verification
To achieve absolute dataset purity, we implement a strict dual-model verification protocol across all AI decision nodes. Disagreements between the models automatically trigger a rollback, marking the segment for manual human review:

1. **Dialogue Semantic Filter (Dual-LLM Check)**:
   - Query **DeepSeek-V4-Pro** and **Qwen-3.7-Max** independently with the chronologically ordered context window.
   - If `llm_verdict_deepseek != llm_verdict_qwen`, the pipeline flags a semantic discrepancy and marks `human_review = True`.
2. **Visual Identity Classifier (Dual-VLM Face Match)**:
   - If a face track is active during speech, extract its representative frame and query **Qwen-3.5-Omni** and **Qwen-Image-2.0-Pro** independently against Elaina's reference image `src_head.png`.
   - If `vlm_verdict_omni != vlm_verdict_image`, the pipeline flags a visual discrepancy and marks `human_review = True`.
3. **Voice-Print Consistency Check (ECAPA-TDNN Speaker Embedding Validation)**:
   - Extract the speaker embeddings of the WAV segment *before* and *after* precision purification.
   - Compute the cosine similarity against Elaina's reference embeddings.
   - If the similarity degrades by more than `0.02` ($\Delta < -0.02$) or if the spliced audio is severely truncated, the pipeline automatically flags `human_review = True`.

---


## 5. Code Recipes & Prototypes

The following scripts represent concrete prototypes for execution:

* **Unified Pipeline Orchestrator**: [run_multimodal_pipeline.py](file:///F:/Elaina/Tool/skills/multimodal_voice_processing/scripts/run_multimodal_pipeline.py) runs the complete late-fusion pipeline, automatically routing dialogue text reasoning to DeepSeek (`deepseek-v4-pro`) and face-image comparison/verification to Aliyun compatible visual models (`qwen3.5-omni-plus-2026-03-15` or `qwen-image-2.0-pro`).
* **Precision Diarization & Denoising Orchestrator**: [precision_diarization_pipeline.py](file:///F:/Elaina/Tool/skills/multimodal_voice_processing/scripts/precision_diarization_pipeline.py) performs frame-by-frame face tracking, track-level VLM check, 100ms mouth motion timeline analysis, and precision audio slicing/splicing with cross-fades, followed by spectral noise reduction to strip background music and other speaker voices.
* **Text/LLM Filtering**: [context_llm_filter.py](file:///F:/Elaina/Tool/skills/multimodal_voice_processing/scripts/context_llm_filter.py) uses the project's default `.env` API endpoints to filter out non-Elaina voice lines based on dialogue context.
* **Visual Bounding/Mouth Crop**: [extract_mouth_crops.py](file:///F:/Elaina/Tool/skills/multimodal_voice_processing/scripts/extract_mouth_crops.py) utilizes OpenCV (along with the automatically downloaded `lbpcascade_animeface.xml`) to extract mouth crops and evaluate motion energy via optical flow.
* **Visual VLM Image Comparison**: [multimodal_vlm_verify.py](file:///F:/Elaina/Tool/skills/multimodal_voice_processing/scripts/multimodal_vlm_verify.py) queries Aliyun DashScope's Omni-Vision models (like `qwen3.5-omni-plus-2026-03-15` or `qwen-image-2.0-pro`) to compare cropped face images with a reference image of Elaina to verify character identity visually.


---

## 6. Troubleshooting & Tips

* **Model Routing Rules for Image Comparison**:
  * Pure text reasoning must use DeepSeek models (e.g. `deepseek-v4-pro`, `deepseek-v4-flash`).
  * Image comparison/visual tasks must route to Aliyun vision models (e.g. `qwen3.5-omni-plus-2026-03-15`, `qwen-image-2.0-pro`) because DeepSeek models do not support visual inputs.
* **Issue: Whisper ASR transcribes BGM as phantom text.**
  * *Fix*: Raise the Silero VAD threshold to `0.45` or `0.50` to ignore low-energy speech, or filter out segments containing only punctuation/common hallucinations (like "ご視聴ありがとうございました").
* **Issue: Local LLM API timeout during batch processing.**
  * *Fix*: Implement batch queries in [context_llm_filter.py](file:///F:/Elaina/Tool/skills/multimodal_voice_processing/scripts/context_llm_filter.py) or use smaller context windows. Cache responses locally so failed runs can resume without duplicating API requests.
* **Issue: Character is speaking off-camera.**
  * *Fix*: In your fusion weights, configure the visual check to be bypassed when no faces are detected in the frame. Only apply visual filtering when multiple faces are active.
