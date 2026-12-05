"""Ellipsis & punctuation hygiene for SBV2-RP training transcripts and clause-split synthesis.

Prevents Style-Bert-VITS2's Japanese normalizer from expanding `……` / `......` into 6+ consecutive
`.` punctuation tokens (12+ tokens after blank interspersion), which otherwise absorb Whisper-aligned
breaths/sighs/room tone during MAS and emit prolonged groaning artifacts during inference.
"""

from __future__ import annotations

import math
import re
from collections.abc import Callable

import numpy as np

# Match 2+ ASCII periods, 1+ Unicode ellipsis (…), or 2+ katakana/middle dots
_ELLIPSIS_RUN_RE = r"(?:…+|\.{2,}|・{2,}|·{2,})"
_LEADING_NOISE_RE = re.compile(rf"^(?:{_ELLIPSIS_RUN_RE}|[。、,\s])+")
_TRAILING_ELLIPSIS_RE = re.compile(rf"(?:{_ELLIPSIS_RUN_RE}|。{{2,}})\s*([！？!?]*)$")
_MID_PUNCT_THEN_ELLIPSIS_RE = re.compile(rf"([！？!?。、,])\s*{_ELLIPSIS_RUN_RE}(?=\s*\S)")
_MID_PLAIN_ELLIPSIS_RE = re.compile(rf"\s*{_ELLIPSIS_RUN_RE}\s*(?=\S)")
_INFERENCE_SPLIT_RE = re.compile(rf"([！？!?。]?)\s*{_ELLIPSIS_RUN_RE}\s*")


def sanitize_training_transcript(text: str) -> str:
    """Normalize leading, mid-utterance, and trailing ellipses for clean MAS alignment."""
    s = str(text or "").strip()
    if not s:
        return ""

    # Strip leading ellipses / punctuation that would align leading breaths
    s = _LEADING_NOISE_RE.sub("", s).strip()
    if not s:
        return ""

    # Preserve terminal ? / ! when replacing trailing ellipsis; otherwise normalize to 。
    def _trail_repl(match: re.Match[str]) -> str:
        end_p = match.group(1)
        return end_p if end_p else "。"

    s = _TRAILING_ELLIPSIS_RE.sub(_trail_repl, s)

    # Punctuation immediately followed by mid-utterance ellipsis drops redundant ellipsis dots
    s = _MID_PUNCT_THEN_ELLIPSIS_RE.sub(r"\1", s)
    # Bare mid-utterance ellipsis becomes a single pause comma
    s = _MID_PLAIN_ELLIPSIS_RE.sub("、", s)

    # Collapse stacked commas / periods without touching ? / !
    s = re.sub(r"[、,]{2,}", "、", s)
    s = re.sub(r"。{2,}", "。", s)
    s = re.sub(r"\.{2,}", ".", s)
    return s.strip()


def split_and_sanitize_inference_clauses(
    text: str,
    *,
    mid_pause_ms: int = 420,
    punct_ellipsis_pause_ms: int = 560,
) -> list[tuple[str, int]]:
    """Split dramatic ellipses into clean clauses paired with digital-zero pause durations (ms)."""
    s = _LEADING_NOISE_RE.sub("", str(text or "").strip()).strip()
    if not s:
        return []

    raw_clauses: list[tuple[str, int]] = []
    cursor = 0
    for match in _INFERENCE_SPLIT_RE.finditer(s):
        end_idx = match.start()
        preceding_punct = match.group(1) or ""
        chunk = (s[cursor:end_idx] + preceding_punct).strip()
        cursor = match.end()
        cleaned = sanitize_training_transcript(chunk)
        if not cleaned:
            continue
        pause = int(punct_ellipsis_pause_ms if preceding_punct else mid_pause_ms)
        raw_clauses.append((cleaned, max(0, pause)))

    tail = sanitize_training_transcript(s[cursor:].strip())
    if tail:
        raw_clauses.append((tail, 0))
    elif raw_clauses:
        last_txt, _ = raw_clauses[-1]
        raw_clauses[-1] = (last_txt, 0)

    return raw_clauses


def _active_rms(wav: np.ndarray) -> float:
    x = np.asarray(wav, dtype=np.float32).reshape(-1)
    if x.size == 0:
        return 0.0
    p95 = float(np.percentile(np.abs(x), 95))
    thresh = max(1e-4, p95 * 0.1)
    active = x[np.abs(x) >= thresh]
    if active.size == 0:
        active = x
    return float(np.sqrt(np.mean(active * active) + 1e-12))


def synthesize_clauses_with_pauses(
    clauses: list[tuple[str, int]],
    synth_fn: Callable[[str], np.ndarray],
    *,
    sample_rate: int = 44100,
    edge_fade_ms: float = 12.0,
    match_rms: bool = False,
) -> np.ndarray:
    """Synthesize ellipsis-split clauses cleanly and stitch with digital-zero silences."""
    if not clauses:
        return np.zeros(0, dtype=np.float32)

    pieces: list[np.ndarray] = []
    ref_rms: float | None = None
    fade_n = max(1, int(round(float(sample_rate) * float(edge_fade_ms) / 1000.0)))

    for idx, (clause_text, pause_ms) in enumerate(clauses):
        wav = np.asarray(synth_fn(clause_text), dtype=np.float32).reshape(-1).copy()
        if wav.size == 0:
            continue
        if match_rms:
            cur_rms = _active_rms(wav)
            if ref_rms is None:
                if cur_rms > 1e-5:
                    ref_rms = cur_rms
            elif cur_rms > 1e-5:
                ratio = min(1.35, max(0.74, ref_rms / cur_rms))
                wav = np.clip(wav * ratio, -0.98, 0.98).astype(np.float32)

        fb = min(fade_n, wav.size)
        if idx > 0:
            t_in = np.linspace(0.0, math.pi, num=fb, dtype=np.float32)
            wav[:fb] *= 0.5 * (1.0 - np.cos(t_in))
        if idx + 1 < len(clauses) and pause_ms > 0:
            fa = min(fade_n, wav.size)
            t_out = np.linspace(0.0, math.pi, num=fa, dtype=np.float32)
            wav[-fa:] *= 0.5 * (1.0 + np.cos(t_out))

        pieces.append(wav)
        if idx + 1 < len(clauses) and pause_ms > 0:
            pause_n = max(0, int(round(float(sample_rate) * float(pause_ms) / 1000.0)))
            if pause_n > 0:
                pieces.append(np.zeros(pause_n, dtype=np.float32))

    if not pieces:
        return np.zeros(0, dtype=np.float32)
    return np.concatenate(pieces).astype(np.float32)
