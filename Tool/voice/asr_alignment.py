#!/usr/bin/env python3
"""Local Japanese ASR/alignment backends used by voice cleaning."""
from __future__ import annotations

import importlib.util
from dataclasses import dataclass
from pathlib import Path

import numpy as np

from utterance_segmentation import AlignedSpan


@dataclass(frozen=True)
class AlignedTranscript:
    text: str
    spans: list[AlignedSpan]
    backend: str


class FasterWhisperBackend:
    name = "faster-whisper-cpu-int8"

    def __init__(self, model):
        self.model = model

    def transcribe(self, audio: np.ndarray) -> AlignedTranscript:
        segments, _ = self.model.transcribe(
            audio.astype(np.float32),
            language="ja",
            beam_size=5,
            condition_on_previous_text=False,
            word_timestamps=True,
            vad_filter=False,
        )
        spans = []
        for segment in segments:
            text = str(segment.text or "").strip()
            if not text:
                continue
            words = [
                word
                for word in (segment.words or [])
                if word.start is not None and word.end is not None
            ]
            start = float(words[0].start) if words else float(segment.start)
            end = float(words[-1].end) if words else float(segment.end)
            if end > start:
                spans.append(AlignedSpan(text=text, start=start, end=end))
        return AlignedTranscript(
            text="".join(span.text for span in spans).strip(),
            spans=spans,
            backend=self.name,
        )


class OpenAIWhisperBackend:
    name = "openai-whisper"

    def __init__(self, model):
        self.model = model

    def transcribe(self, audio: np.ndarray) -> AlignedTranscript:
        result = self.model.transcribe(
            audio.astype(np.float32),
            language="ja",
            condition_on_previous_text=False,
            word_timestamps=True,
            verbose=False,
        )
        spans = []
        for segment in result.get("segments", []):
            text = str(segment.get("text", "")).strip()
            if not text:
                continue
            words = [
                word
                for word in segment.get("words", [])
                if "start" in word and "end" in word
            ]
            start = float(words[0]["start"]) if words else float(segment["start"])
            end = float(words[-1]["end"]) if words else float(segment["end"])
            if end > start:
                spans.append(AlignedSpan(text=text, start=start, end=end))
        return AlignedTranscript(
            text="".join(span.text for span in spans).strip(),
            spans=spans,
            backend=self.name,
        )


class WhisperXBackend:
    name = "whisperx"

    def __init__(self, model, align_model, metadata, device: str):
        self.model = model
        self.align_model = align_model
        self.metadata = metadata
        self.device = device

    def transcribe(self, audio: np.ndarray) -> AlignedTranscript:
        import whisperx

        result = self.model.transcribe(audio, language="ja", batch_size=1)
        if not result or not result.get("segments"):
            return AlignedTranscript(text="", spans=[], backend=self.name)
        aligned = whisperx.align(
            result["segments"],
            self.align_model,
            self.metadata,
            audio,
            self.device,
            return_char_alignments=False,
        )
        spans = [
            AlignedSpan(
                text=str(segment.get("text", "")).strip(),
                start=float(segment["start"]),
                end=float(segment["end"]),
            )
            for segment in aligned.get("segments", [])
            if segment.get("text") and "start" in segment and "end" in segment
        ]
        return AlignedTranscript(
            text="".join(span.text for span in spans).strip(),
            spans=spans,
            backend=self.name,
        )


def _local_faster_whisper_model(model_root: Path, model_size: str) -> Path | None:
    snapshots = (
        model_root
        / f"models--Systran--faster-whisper-{model_size}"
        / "snapshots"
    )
    candidates = sorted(path for path in snapshots.glob("*") if path.is_dir())
    return candidates[-1] if candidates else None


def load_asr_backend(
    model_size: str,
    backend_name: str,
    *,
    device: str,
    model_root: Path,
    alignment_root: Path,
    openai_model_root: Path,
):
    """Load a local backend; ``auto`` prefers WhisperX then faster-whisper."""
    if backend_name not in {"auto", "whisperx", "openai-whisper", "faster-whisper"}:
        raise ValueError(f"unsupported ASR backend: {backend_name}")
    if backend_name in {"auto", "whisperx"} and importlib.util.find_spec("whisperx"):
        import whisperx

        model = whisperx.load_model(
            model_size,
            device=device,
            compute_type="float32" if device == "cpu" else "float16",
            download_root=str(model_root),
        )
        align_model, metadata = whisperx.load_align_model(
            language_code="ja", device=device, model_dir=str(alignment_root)
        )
        return WhisperXBackend(model, align_model, metadata, device)
    if backend_name == "whisperx":
        raise RuntimeError("WhisperX was requested but is not installed")

    if backend_name in {"auto", "openai-whisper"} and importlib.util.find_spec("whisper"):
        import whisper

        checkpoint = openai_model_root / f"{model_size}.pt"
        if checkpoint.is_file():
            model = whisper.load_model(
                model_size,
                device=device,
                download_root=str(openai_model_root),
            )
            return OpenAIWhisperBackend(model)
        if backend_name == "openai-whisper":
            raise RuntimeError(f"OpenAI Whisper checkpoint is missing: {checkpoint}")
    elif backend_name == "openai-whisper":
        raise RuntimeError("OpenAI Whisper was requested but is not installed")

    if importlib.util.find_spec("faster_whisper") is None:
        raise RuntimeError("No supported local ASR backend is available")
    from faster_whisper import WhisperModel

    local_model = _local_faster_whisper_model(model_root, model_size)
    if local_model is None:
        raise RuntimeError(
            f"Local faster-whisper model '{model_size}' not found under {model_root}"
        )
    model = WhisperModel(
        str(local_model),
        # The bundled CTranslate2 build can target a different CUDA major than
        # the active PyTorch runtime. CPU int8 is deterministic and sufficient
        # for text/boundary evidence while Demucs keeps the GPU.
        device="cpu",
        compute_type="int8",
        local_files_only=True,
    )
    return FasterWhisperBackend(model)
