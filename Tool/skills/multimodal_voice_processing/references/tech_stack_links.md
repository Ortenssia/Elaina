# Multimodal Diarization Tech Stack References

This index provides links, repositories, and documentation resources for building a robust multimodal active speaker diarization pipeline.

---

## 1. Audio Processing & Voice Separation

* **Demucs Vocal Separation**:
  * GitHub Repository: [facebookresearch/demucs](https://github.com/facebookresearch/demucs)
  * Paper: [Hybrid Spectrogram and Waveform Source Separation](https://arxiv.org/abs/2111.03600)
* **Speech Activity Detection (VAD)**:
  * Silero VAD Hub Repository: [snakers4/silero-vad](https://github.com/snakers4/silero-vad)
  * Documentation: [Silero VAD Wiki](https://silero.ai/)
* **Speaker Embeddings**:
  * SpeechBrain ECAPA-TDNN Model: [speechbrain/spkrec-ecapa-voxceleb](https://huggingface.co/speechbrain/spkrec-ecapa-voxceleb)
  * Documentation: [SpeechBrain Official Docs](https://speechbrain.github.io/)

---

## 2. Visual Detection & Active Speaker Detection (ASD)

* **Anime Face Detection**:
  * Anime-Face Haar Cascade: [nagadomi/lbpcascade_animeface](https://github.com/nagadomi/lbpcascade_animeface) (A lightweight cascade XML for anime faces, highly recommended as a fast alternative to deep networks).
  * RetinaFace-Anime: [hysts/anime-face-detector](https://github.com/hysts/anime-face-detector) (A ResNet/MobileNet based detector optimized for anime features).
* **Active Speaker Detection**:
  * TalkNet-ASD: [TaoRuijie/TalkNet-ASD](https://github.com/TaoRuijie/TalkNet-ASD) (An audio-visual active speaker detection system mapping temporal mouth movements to speech signals).
  * SyncNet (Lip Sync Classifier): [joonson/syncnet_python](https://github.com/joonson/syncnet_python) (Classifies synchronization between audio waveforms and mouth video crops).

---

## 3. Textual & Semantic Parsing

* **OpenAI Whisper (ASR)**:
  * GitHub Repository: [openai/whisper](https://github.com/openai/whisper)
  * Paper: [Robust Speech Recognition via Large-Scale Weak Supervision](https://arxiv.org/abs/2212.04356)
* **Ollama (Local LLM Execution)**:
  * Homepage: [Ollama.com](https://ollama.com/)
  * API Reference: [Ollama API Documentation](https://github.com/ollama/ollama/blob/main/docs/api.md)
