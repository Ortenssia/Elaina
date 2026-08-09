#!/usr/bin/env python3
"""Pause- and alignment-aware utterance segmentation primitives."""
from __future__ import annotations

import re
from dataclasses import dataclass


TERMINAL_PUNCTUATION = ("。", "？", "！", "?", "!")
SEMANTIC_REVIEW_PATTERN = re.compile(
    r"(?:が|し|て|で|ので|から|けど|を|に|は|ながら|つつ)[。？！…]*$"
)


def semantic_review_reason(text: str) -> str | None:
    """Flag potentially incomplete text for review without changing timing."""
    if SEMANTIC_REVIEW_PATTERN.search(text.strip()):
        return "connective_or_topic_ending"
    return None


@dataclass(frozen=True)
class SegmentationConfig:
    min_utterance_seconds: float = 0.65
    soft_max_seconds: float = 8.0
    hard_max_seconds: float = 12.0
    sentence_pause_seconds: float = 0.65
    soft_split_pause_seconds: float = 0.32
    hard_split_pause_seconds: float = 0.18
    punctuation_pause_seconds: float = 0.10
    text_reasoning_pause_seconds: float = 0.08
    head_pad_seconds: float = 0.12
    tail_pad_seconds: float = 0.20

    def validate(self) -> None:
        if self.min_utterance_seconds <= 0:
            raise ValueError("minimum utterance duration must be positive")
        if not self.min_utterance_seconds < self.soft_max_seconds < self.hard_max_seconds:
            raise ValueError("duration limits must satisfy min < soft < hard")
        if self.hard_split_pause_seconds < 0:
            raise ValueError("pause thresholds cannot be negative")


@dataclass(frozen=True)
class SpeechIsland:
    start: float
    end: float
    confidence: float | None = None

    @property
    def duration(self) -> float:
        return self.end - self.start


@dataclass(frozen=True)
class UtteranceBoundary:
    start: float
    end: float
    speech_start: float
    speech_end: float
    boundary_reason: str
    boundary_confidence: float
    accepted: bool
    quarantine_reason: str | None
    island_count: int

    @property
    def duration(self) -> float:
        return self.end - self.start


@dataclass(frozen=True)
class AlignedSpan:
    text: str
    start: float
    end: float


@dataclass(frozen=True)
class TranscriptUnit:
    text: str
    start: float
    end: float
    boundary_reason: str
    boundary_confidence: float
    accepted: bool
    quarantine_reason: str | None


def _validate_islands(islands: list[SpeechIsland]) -> list[SpeechIsland]:
    ordered = sorted(islands, key=lambda item: (item.start, item.end))
    previous_end = -1.0
    for island in ordered:
        if island.start < 0 or island.end <= island.start:
            raise ValueError(f"invalid speech island: {island}")
        if island.start < previous_end:
            raise ValueError("speech islands overlap or are out of order")
        previous_end = island.end
    return ordered


def _pause_confidence(gap: float, strong_pause: float) -> float:
    if strong_pause <= 0:
        return 1.0
    return round(min(1.0, max(0.0, gap / strong_pause)), 4)


def _make_boundary(
    group: list[SpeechIsland],
    reason: str,
    confidence: float,
    config: SegmentationConfig,
    audio_duration: float | None,
) -> UtteranceBoundary:
    speech_start = group[0].start
    speech_end = group[-1].end
    speech_duration = speech_end - speech_start
    start = max(0.0, speech_start - config.head_pad_seconds)
    end = speech_end + config.tail_pad_seconds
    if audio_duration is not None:
        end = min(audio_duration, end)
    quarantine_reason = None
    if speech_duration < config.min_utterance_seconds:
        quarantine_reason = "too_short"
    elif speech_duration > config.hard_max_seconds:
        quarantine_reason = "over_hard_limit_without_safe_pause"
    return UtteranceBoundary(
        start=round(start, 6),
        end=round(end, 6),
        speech_start=round(speech_start, 6),
        speech_end=round(speech_end, 6),
        boundary_reason=reason,
        boundary_confidence=round(confidence, 4),
        accepted=quarantine_reason is None,
        quarantine_reason=quarantine_reason,
        island_count=len(group),
    )


def assemble_speech_islands(
    islands: list[SpeechIsland],
    config: SegmentationConfig,
    *,
    audio_duration: float | None = None,
) -> list[UtteranceBoundary]:
    """Assemble short VAD islands without cutting through continuous speech."""
    config.validate()
    ordered = _validate_islands(islands)
    if not ordered:
        return []

    results: list[UtteranceBoundary] = []
    group = [ordered[0]]
    for next_island in ordered[1:]:
        gap = max(0.0, next_island.start - group[-1].end)
        current_duration = group[-1].end - group[0].start
        proposed_duration = next_island.end - group[0].start
        reason: str | None = None

        if gap >= config.sentence_pause_seconds:
            reason = f"sentence_pause:{gap:.3f}"
        elif (
            current_duration >= config.soft_max_seconds
            and gap >= config.soft_split_pause_seconds
        ):
            reason = f"soft_limit_pause:{gap:.3f}"
        elif (
            proposed_duration > config.hard_max_seconds
            and gap >= config.hard_split_pause_seconds
        ):
            reason = f"hard_limit_pause:{gap:.3f}"

        if reason is None:
            group.append(next_island)
            continue

        results.append(
            _make_boundary(
                group,
                reason,
                _pause_confidence(gap, config.sentence_pause_seconds),
                config,
                audio_duration,
            )
        )
        group = [next_island]

    results.append(
        _make_boundary(group, "end_of_audio", 1.0, config, audio_duration)
    )
    return results


def split_aligned_spans(
    spans: list[AlignedSpan],
    config: SegmentationConfig,
    *,
    text_reasoning_decisions: dict[int, str] | None = None,
) -> list[TranscriptUnit]:
    """Split aligned text only at timing gaps between aligned spans.

    ``text_reasoning_decisions`` maps a boundary index (between span ``i`` and
    ``i + 1``) to ``split`` or ``join``.  A text-requested split is ignored when
    there is no acoustic gap, so text inference cannot cut through an aligned
    word or continuous voiced region.
    """
    config.validate()
    ordered = sorted(spans, key=lambda item: (item.start, item.end))
    if not ordered:
        return []
    decisions = text_reasoning_decisions or {}
    units: list[TranscriptUnit] = []
    group = [ordered[0]]
    group_reason = "end_of_alignment"
    group_confidence = 1.0

    def emit(reason: str, confidence: float) -> None:
        text = "".join(item.text.strip() for item in group).strip()
        duration = group[-1].end - group[0].start
        quarantine = None
        if duration < config.min_utterance_seconds:
            quarantine = "too_short"
        elif duration > config.hard_max_seconds:
            quarantine = "over_hard_limit_without_safe_aligned_gap"
        units.append(
            TranscriptUnit(
                text=text,
                start=group[0].start,
                end=group[-1].end,
                boundary_reason=reason,
                boundary_confidence=round(confidence, 4),
                accepted=quarantine is None and bool(text),
                quarantine_reason=quarantine if text else "empty_text",
            )
        )

    for index, next_span in enumerate(ordered[1:]):
        previous = group[-1]
        gap = max(0.0, next_span.start - previous.end)
        proposed_duration = next_span.end - group[0].start
        decision = decisions.get(index)
        reason: str | None = None

        if gap >= config.sentence_pause_seconds:
            reason = f"aligned_sentence_pause:{gap:.3f}"
        elif (
            decision == "split"
            and gap >= config.text_reasoning_pause_seconds
        ):
            reason = f"text_reasoning_with_pause:{gap:.3f}"
        elif (
            decision != "join"
            and previous.text.rstrip().endswith(TERMINAL_PUNCTUATION)
            and gap >= config.punctuation_pause_seconds
        ):
            reason = f"terminal_punctuation_with_pause:{gap:.3f}"
        elif (
            proposed_duration > config.hard_max_seconds
            and gap >= config.hard_split_pause_seconds
        ):
            reason = f"aligned_hard_limit_pause:{gap:.3f}"

        if reason is None:
            group.append(next_span)
            continue
        confidence = _pause_confidence(gap, config.sentence_pause_seconds)
        emit(reason, confidence)
        group = [next_span]
        group_reason = "end_of_alignment"
        group_confidence = 1.0

    emit(group_reason, group_confidence)
    return units
