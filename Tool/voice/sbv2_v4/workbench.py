#!/usr/bin/env python3
"""Local interactive Web Audio dataset curation workbench for SBV2-RP v4.

Features:
- Real waveform visualization & millisecond head/tail trimming (Web Audio API)
- Tail audition mode (play last 1.5s) + sorting by tail-bleed risk (MinSub / WeSpk)
- Non-destructive auto-saved curation_edits.json
- One-click curated bundle export (10 ms edge fades, 44.1 kHz PCM_16, leak-free splits,
  duplicate-free style_vectors.npy & style2id.json)
"""

from __future__ import annotations

import argparse
import json
import shutil
import threading
import urllib.parse
from collections import defaultdict
from datetime import UTC, datetime
from http import HTTPStatus
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from typing import Any

import numpy as np
import soundfile as sf

from .config import Phase1Config
from .dataset_export import compute_style_vectors_table
from .separation import load_mono_float, sha256_file

VALID_STYLES = ("Neutral", "Happy", "Angry", "Smug", "Sad", "Whisper")
VALID_STATUSES = ("unreviewed", "kept", "rejected")
DEFAULT_MIN_TRIMMED_SEC = 0.45
DEFAULT_REF_TAGS: tuple[str, ...] = (
    "自恋自问自答",
    "得意轻笑",
    "冷冽怒斥",
    "气急反问",
    "慌张吐槽",
    "疑惑反问",
    "认真严肃",
    "温柔安慰",
    "轻声耳语",
    "慵懒毒舌",
    "平静独白",
)
BGM_NOTE_MARKERS: tuple[str, ...] = (
    "待去背景声",
    "背景声偏大",
    "背景音偏大",
    "有背景声",
    "含残余bgm",
    "bgm",
)


def _is_ep12_clip(row: dict[str, Any]) -> bool:
    """Detect clips from Episode 12 (contains alternate-world Elaina voices)."""
    hay = " ".join(
        str(row.get(k, "") or "") for k in ("episode_id", "source_asset_id", "clip_id", "bundle_wav")
    ).lower()
    return ("ep12" in hay) or ("ep_12" in hay) or ("anime_12" in hay)


def trim_and_condition_wav(
    src_wav: Path,
    dst_wav: Path,
    *,
    trim_start_sec: float | None = None,
    trim_end_sec: float | None = None,
    target_sr: int = 44100,
    target_peak_dbfs: float = -1.0,
    edge_fade_ms: float = 10.0,
    min_duration_sec: float = DEFAULT_MIN_TRIMMED_SEC,
    preserve_dynamics: bool = False,
) -> dict[str, Any]:
    """Slice [trim_start_sec, trim_end_sec], apply smooth edge fades, and export 44.1 kHz PCM_16."""
    mono, sr = load_mono_float(src_wav)
    if sr != target_sr:
        from scipy.signal import resample_poly

        mono = resample_poly(mono, target_sr, sr).astype(np.float32)
        sr = target_sr

    total_samples = int(mono.size)
    total_sec = float(total_samples) / float(sr) if total_samples > 0 else 0.0

    start_sec = 0.0 if trim_start_sec is None else max(0.0, float(trim_start_sec))
    end_sec = total_sec if trim_end_sec is None else min(total_sec, float(trim_end_sec))
    if end_sec <= start_sec:
        raise ValueError(f"Invalid trim range [{start_sec:.3f}, {end_sec:.3f}] for {src_wav.name}")

    start_idx = max(0, min(total_samples, int(round(start_sec * sr))))
    end_idx = max(start_idx, min(total_samples, int(round(end_sec * sr))))
    sliced = mono[start_idx:end_idx].copy()

    trimmed_dur = float(sliced.size) / float(sr)
    if trimmed_dur < min_duration_sec:
        raise ValueError(
            f"Trimmed clip {src_wav.name} is too short ({trimmed_dur:.3f}s < {min_duration_sec:.2f}s)"
        )

    was_trimmed = (start_idx > 0) or (end_idx < total_samples)
    if was_trimmed and edge_fade_ms > 0:
        fade_samples = min(int(round(edge_fade_ms * 0.001 * sr)), sliced.size // 4)
        if fade_samples > 1:
            ramp = 0.5 * (1.0 - np.cos(np.linspace(0.0, np.pi, fade_samples, dtype=np.float32)))
            if start_idx > 0:
                sliced[:fade_samples] *= ramp
            if end_idx < total_samples:
                sliced[-fade_samples:] *= ramp[::-1]

    # Remove DC offset and enforce peak ceiling without hard clipping
    sliced = sliced - float(np.mean(sliced))
    peak = float(np.max(np.abs(sliced))) if sliced.size else 0.0
    ceiling = float(10.0 ** (target_peak_dbfs / 20.0))
    if peak > 1e-6:
        if preserve_dynamics:
            gain = (ceiling / peak) if peak > ceiling else 1.0
        else:
            gain = min(ceiling / peak, 4.0)
        sliced = np.clip(sliced * gain, -ceiling, ceiling).astype(np.float32)

    dst_wav.parent.mkdir(parents=True, exist_ok=True)
    sf.write(str(dst_wav), sliced, sr, subtype="PCM_16")
    return {
        "path": str(dst_wav),
        "sample_rate": sr,
        "duration_sec": round(float(sliced.size) / float(sr), 4),
        "sha256": sha256_file(dst_wav),
        "trimmed": was_trimmed,
        "trim_start_sec": round(float(start_idx) / float(sr), 4),
        "trim_end_sec": round(float(end_idx) / float(sr), 4),
        "preserve_dynamics": bool(preserve_dynamics),
    }


def _format_esd_line(rel_wav_posix: str, speaker: str, text: str) -> str:
    clean_text = text.replace("|", " ").replace("\n", " ").strip()
    return f"{rel_wav_posix}|{speaker}|JP|{clean_text}"


class CurationStore:
    """Thread-safe non-destructive curation state for a Phase 1 clean bundle."""

    def __init__(
        self,
        bundle_dir: Path,
        *,
        edits_path: Path | None = None,
        output_dir: Path | None = None,
        single_style: bool = False,
        preserve_dynamics: bool = False,
    ) -> None:
        self.bundle_dir = bundle_dir.resolve()
        self.edits_path = (edits_path or (self.bundle_dir / "curation_edits.json")).resolve()
        self.output_dir = (
            output_dir or (self.bundle_dir.parent / f"{self.bundle_dir.name}_curated")
        ).resolve()
        self.single_style = bool(single_style)
        self.preserve_dynamics = bool(preserve_dynamics)
        self._lock = threading.Lock()

        meta_path = self.bundle_dir / "metadata.jsonl"
        if not meta_path.is_file():
            raise FileNotFoundError(f"metadata.jsonl not found under {self.bundle_dir}")

        self.base_records: list[dict[str, Any]] = []
        self.by_clip_id: dict[str, dict[str, Any]] = {}
        for line in meta_path.read_text(encoding="utf-8").splitlines():
            if not line.strip():
                continue
            row = json.loads(line)
            clip_id = str(row["clip_id"])
            self.base_records.append(row)
            self.by_clip_id[clip_id] = row

        manifest_path = self.bundle_dir / "dataset_manifest.json"
        self.manifest: dict[str, Any] = (
            json.loads(manifest_path.read_text(encoding="utf-8"))
            if manifest_path.is_file()
            else {}
        )
        self.custom_ref_tags: list[str] = []
        self.edits: dict[str, dict[str, Any]] = self._load_edits()

    def _register_ref_tag_unlocked(self, tag: str) -> bool:
        clean = str(tag or "").strip()
        if not clean or clean in DEFAULT_REF_TAGS or clean in self.custom_ref_tags:
            return False
        self.custom_ref_tags.append(clean)
        return True

    def _load_edits(self) -> dict[str, dict[str, Any]]:
        if not self.edits_path.is_file():
            return {}
        payload = json.loads(self.edits_path.read_text(encoding="utf-8"))
        for t in payload.get("custom_ref_tags", []) or []:
            self._register_ref_tag_unlocked(str(t))
        raw = payload.get("edits", {})
        edits = raw if isinstance(raw, dict) else {}
        for ed in edits.values():
            if not isinstance(ed, dict):
                continue
            self._register_ref_tag_unlocked(str(ed.get("ref_tag") or ""))
            for seg in ed.get("segments") or []:
                if isinstance(seg, dict):
                    self._register_ref_tag_unlocked(str(seg.get("ref_tag") or ""))
        return edits

    def _save_edits_unlocked(self) -> None:
        payload = {
            "schema_version": 1,
            "bundle_dir": str(self.bundle_dir),
            "updated_at_utc": datetime.now(UTC).isoformat(),
            "custom_ref_tags": self.custom_ref_tags,
            "edits": self.edits,
        }
        self.edits_path.parent.mkdir(parents=True, exist_ok=True)
        tmp = self.edits_path.with_suffix(".json.tmp")
        tmp.write_text(json.dumps(payload, ensure_ascii=False, indent=2), encoding="utf-8")
        tmp.replace(self.edits_path)

    def add_custom_ref_tag(self, tag: str) -> dict[str, Any]:
        """Register a custom featured-utterance tag permanently without limit."""
        clean = str(tag or "").strip()
        if not clean:
            raise ValueError("ref_tag cannot be empty")
        with self._lock:
            changed = self._register_ref_tag_unlocked(clean)
            if changed or not self.edits_path.is_file():
                self._save_edits_unlocked()
        return {"tag": clean, "summary": self.list_items_and_stats()}

    def seed_initial_edits(
        self,
        *,
        reject_ids: dict[str, str] | None = None,
        notes: dict[str, str] | None = None,
    ) -> int:
        """Seed initial audit findings without overwriting existing user edits."""
        changed = 0
        with self._lock:
            for cid, reason in (reject_ids or {}).items():
                if cid in self.by_clip_id and cid not in self.edits:
                    self.edits[cid] = {
                        "status": "rejected",
                        "reject_reason": reason,
                        "trim_start": None,
                        "trim_end": None,
                        "style": None,
                        "text": None,
                        "note": f"Pre-flagged from Gate 2 audit ({reason})",
                    }
                    changed += 1
            for cid, note in (notes or {}).items():
                if cid in self.by_clip_id and cid not in self.edits:
                    self.edits[cid] = {
                        "status": "unreviewed",
                        "reject_reason": "",
                        "trim_start": None,
                        "trim_end": None,
                        "style": None,
                        "text": None,
                        "note": note,
                    }
                    changed += 1
            if changed:
                self._save_edits_unlocked()
        return changed

    def resolve_wav_path(self, clip_id: str) -> Path:
        row = self.by_clip_id.get(clip_id)
        if row is None:
            raise KeyError(f"Unknown clip_id: {clip_id}")
        rel = row.get("bundle_wav")
        if rel:
            cand = (self.bundle_dir / str(rel)).resolve()
            if cand.is_file():
                return cand
        fallback = Path(str(row.get("wav_path", "")))
        if fallback.is_file():
            return fallback
        raise FileNotFoundError(f"Audio file missing for clip_id={clip_id}")

    def _normalize_segments(
        self,
        raw_segments: Any,
        *,
        orig_dur: float,
        orig_style: str,
        status: str,
    ) -> list[dict[str, Any]]:
        """Validate, clamp, and chronologically sort multi-segment definitions."""
        if not isinstance(raw_segments, list) or not raw_segments:
            raise ValueError("segments must be a non-empty list")

        cleaned: list[dict[str, Any]] = []
        for idx, raw in enumerate(raw_segments):
            if not isinstance(raw, dict):
                raise ValueError(f"segment #{idx + 1} must be an object")
            if raw.get("start") is None or raw.get("end") is None:
                raise ValueError(f"segment #{idx + 1} requires numeric start and end")
            s = round(max(0.0, min(orig_dur, float(raw["start"]))), 4)
            e = round(max(0.0, min(orig_dur, float(raw["end"]))), 4)
            if e <= s:
                raise ValueError(f"segment #{idx + 1} has invalid range [{s:.3f}, {e:.3f}]")
            if (e - s) < DEFAULT_MIN_TRIMMED_SEC and status != "rejected":
                raise ValueError(
                    f"Segment #{idx + 1} duration must be >= {DEFAULT_MIN_TRIMMED_SEC}s "
                    f"(got {e - s:.2f}s)"
                )

            st_raw = raw.get("style")
            if st_raw in (None, ""):
                seg_style = None
            elif str(st_raw) in VALID_STYLES:
                seg_style = None if str(st_raw) == orig_style else str(st_raw)
            else:
                raise ValueError(f"Invalid style in segment #{idx + 1}: {st_raw}")

            txt_raw = raw.get("text")
            seg_text = str(txt_raw).strip() if txt_raw is not None and str(txt_raw).strip() else None
            seg_tag = str(raw.get("ref_tag") or "").strip()
            seg_starred = bool(raw.get("starred", False)) or bool(seg_tag)
            if seg_tag:
                self._register_ref_tag_unlocked(seg_tag)
            seg_entry: dict[str, Any] = {
                "start": s,
                "end": e,
                "style": seg_style,
                "text": seg_text,
            }
            if seg_starred:
                seg_entry["starred"] = True
            if seg_tag:
                seg_entry["ref_tag"] = seg_tag
            cleaned.append(seg_entry)

        cleaned.sort(key=lambda seg: (seg["start"], seg["end"]))
        for prev, nxt in zip(cleaned, cleaned[1:], strict=False):
            if nxt["start"] < prev["end"] - 0.01:
                raise ValueError(
                    f"Segments must not overlap ([{prev['start']:.2f}, {prev['end']:.2f}] "
                    f"vs [{nxt['start']:.2f}, {nxt['end']:.2f}])"
                )
            if nxt["start"] < prev["end"]:
                nxt["start"] = prev["end"]
        return cleaned

    def _resolved_segments(self, row: dict[str, Any], ed: dict[str, Any]) -> list[dict[str, Any]]:
        orig_dur = float(row.get("duration_sec", 0.0))
        eff_style = str(ed.get("style") or row.get("style", "Neutral"))
        eff_text = str(ed["text"]) if ed.get("text") is not None else str(row.get("text", ""))

        raw_segs = ed.get("segments")
        if isinstance(raw_segs, list) and len(raw_segs) >= 2:
            resolved: list[dict[str, Any]] = []
            for seg in raw_segs:
                s = round(max(0.0, min(orig_dur, float(seg["start"]))), 4)
                e = round(max(s, min(orig_dur, float(seg["end"]))), 4)
                seg_text = seg.get("text")
                has_custom_text = seg_text is not None and bool(str(seg_text).strip())
                seg_tag = str(seg.get("ref_tag") or "").strip()
                resolved.append(
                    {
                        "start": s,
                        "end": e,
                        "style": str(seg.get("style") or eff_style),
                        "text": str(seg_text).strip() if has_custom_text else "",
                        "has_custom_text": has_custom_text,
                        "starred": bool(seg.get("starred", False)) or bool(seg_tag),
                        "ref_tag": seg_tag,
                    }
                )
            return resolved

        trim_s = ed.get("trim_start")
        trim_e = ed.get("trim_end")
        eff_start = round(0.0 if trim_s is None else float(trim_s), 4)
        eff_end = round(orig_dur if trim_e is None else float(trim_e), 4)
        return [
            {
                "start": eff_start,
                "end": max(eff_start, eff_end),
                "style": eff_style,
                "text": eff_text,
                "has_custom_text": ed.get("text") is not None,
                "starred": bool(ed.get("starred", False)),
                "ref_tag": str(ed.get("ref_tag") or "").strip(),
            }
        ]

    def _has_bgm_hint(self, row: dict[str, Any], note: str) -> bool:
        if bool(row.get("needs_bgm_cleanup", False)):
            return True
        low = str(note or "").lower()
        return any(marker in low for marker in BGM_NOTE_MARKERS)

    def _merged_item(self, row: dict[str, Any]) -> dict[str, Any]:
        cid = str(row["clip_id"])
        ed = self.edits.get(cid, {})
        orig_dur = float(row.get("duration_sec", 0.0))
        segments = self._resolved_segments(row, ed)
        is_split = len(segments) >= 2
        trim_s = None if is_split else ed.get("trim_start")
        trim_e = None if is_split else ed.get("trim_end")
        eff_start = segments[0]["start"]
        eff_end = segments[-1]["end"]
        eff_dur = sum(max(0.0, seg["end"] - seg["start"]) for seg in segments)
        is_trimmed = is_split or (
            (trim_s is not None and eff_start > 0.005)
            or (trim_e is not None and eff_end < orig_dur - 0.005)
        )
        note_str = str(ed.get("note", ""))
        needs_bgm_cleanup = (
            bool(ed["needs_bgm_cleanup"])
            if "needs_bgm_cleanup" in ed and ed["needs_bgm_cleanup"] is not None
            else self._has_bgm_hint(row, note_str)
        )
        any_seg_starred = is_split and any(bool(s.get("starred")) for s in segments)
        starred = bool(ed.get("starred", False)) or any_seg_starred
        starred_anchor_count = (
            sum(1 for s in segments if s.get("starred"))
            if any_seg_starred
            else (len(segments) if bool(ed.get("starred", False)) else 0)
        )
        return {
            "clip_id": cid,
            "split": str(row.get("split", "train")),
            "source_kind": str(row.get("source_kind", "")),
            "episode_id": str(row.get("episode_id", "")),
            "tier": str(row.get("tier", "gold")),
            "orig_style": str(row.get("style", "Neutral")),
            "style": str(ed.get("style") or row.get("style", "Neutral")),
            "orig_text": str(row.get("text", "")),
            "text": str(ed["text"]) if ed.get("text") is not None else str(row.get("text", "")),
            "orig_duration_sec": round(orig_dur, 4),
            "effective_duration_sec": round(eff_dur, 4),
            "trim_start": None if trim_s is None else round(float(trim_s), 4),
            "trim_end": None if trim_e is None else round(float(trim_e), 4),
            "segments": segments,
            "is_split": is_split,
            "split_count": len(segments),
            "is_trimmed": is_trimmed,
            "status": str(ed.get("status", "unreviewed")),
            "reject_reason": str(ed.get("reject_reason", "")),
            "note": note_str,
            "needs_bgm_cleanup": needs_bgm_cleanup,
            "starred": starred,
            "starred_anchor_count": starred_anchor_count,
            "ref_tag": str(ed.get("ref_tag", "")),
            "is_ep12": _is_ep12_clip(row),
            "wespeaker_sim": row.get("wespeaker_sim"),
            "ecapa_sim": row.get("ecapa_sim"),
            "min_subwindow_sim": row.get("min_subwindow_sim"),
            "emotion_confidence": row.get("emotion_confidence"),
            "emotion_reason": row.get("emotion_reason", ""),
            "snr_proxy_db": row.get("snr_proxy_db"),
        }

    def list_items_and_stats(self) -> dict[str, Any]:
        with self._lock:
            items = [self._merged_item(row) for row in self.base_records]
            ref_tags = list(DEFAULT_REF_TAGS)
            for tag in self.custom_ref_tags:
                if tag and tag not in ref_tags:
                    ref_tags.append(tag)

        counts = {
            "total": len(items),
            "unreviewed": 0,
            "kept": 0,
            "rejected": 0,
            "trimmed": 0,
            "split": 0,
            "split_segments": 0,
            "starred": 0,
            "starred_anchors": 0,
            "bgm_cleanup": 0,
            "ep12": 0,
        }
        kept_or_pending_sec = 0.0
        bucket_secs: dict[str, float] = defaultdict(float)
        bucket_counts: dict[str, int] = defaultdict(int)
        ref_tag_counts: dict[str, int] = defaultdict(int)

        for it in items:
            st = it["status"]
            if st in counts:
                counts[st] += 1
            if it["is_trimmed"]:
                counts["trimmed"] += 1
            if it["is_split"]:
                counts["split"] += 1
                counts["split_segments"] += int(it["split_count"])
            if it["starred"]:
                counts["starred"] += 1
            if st != "rejected":
                counts["starred_anchors"] += int(it["starred_anchor_count"])
            if it["needs_bgm_cleanup"]:
                counts["bgm_cleanup"] += 1
            if it["is_ep12"]:
                counts["ep12"] += 1

            clip_tag = str(it.get("ref_tag") or "").strip()
            if clip_tag and clip_tag not in ref_tags:
                ref_tags.append(clip_tag)
            for seg in it["segments"]:
                st_tag = str(seg.get("ref_tag") or "").strip()
                if st_tag and st_tag not in ref_tags:
                    ref_tags.append(st_tag)

            if st != "rejected":
                kept_or_pending_sec += float(it["effective_duration_sec"])
                if it["is_split"]:
                    any_seg_star = any(bool(s.get("starred")) for s in it["segments"])
                    for seg in it["segments"]:
                        seg_star = bool(seg.get("starred")) if any_seg_star else bool(it["starred"])
                        seg_tag = str(seg.get("ref_tag") or clip_tag or "").strip()
                        if seg_star and seg_tag:
                            ref_tag_counts[seg_tag] += 1
                elif it["starred"] and clip_tag:
                    ref_tag_counts[clip_tag] += 1
                if it["split"] in {"train", "val"}:
                    for seg in it["segments"]:
                        seg_style = "Neutral" if self.single_style else str(seg["style"])
                        bucket_secs[seg_style] += max(0.0, float(seg["end"]) - float(seg["start"]))
                        bucket_counts[seg_style] += 1

        return {
            "bundle_dir": str(self.bundle_dir),
            "output_dir": str(self.output_dir),
            "edits_path": str(self.edits_path),
            "single_style": self.single_style,
            "preserve_dynamics": self.preserve_dynamics,
            "styles": ["Neutral"] if self.single_style else list(VALID_STYLES),
            "ref_tags": ref_tags,
            "ref_tag_counts": dict(ref_tag_counts),
            "counts": counts,
            "active_total_minutes": round(kept_or_pending_sec / 60.0, 2),
            "buckets_train_val": {
                k: {"clips": bucket_counts[k], "minutes": round(bucket_secs[k] / 60.0, 2)}
                for k in sorted(bucket_counts)
            },
            "items": items,
        }

    def update_edit(self, clip_id: str, patch: dict[str, Any]) -> dict[str, Any]:
        with self._lock:
            if clip_id not in self.by_clip_id:
                raise KeyError(f"Unknown clip_id: {clip_id}")
            orig = self.by_clip_id[clip_id]
            orig_dur = float(orig.get("duration_sec", 0.0))
            orig_style = str(orig.get("style", "Neutral"))
            orig_text = str(orig.get("text", ""))

            cur = dict(
                self.edits.get(
                    clip_id,
                    {
                        "status": "unreviewed",
                        "reject_reason": "",
                        "trim_start": None,
                        "trim_end": None,
                        "segments": None,
                        "style": None,
                        "text": None,
                        "note": "",
                        "needs_bgm_cleanup": None,
                        "starred": False,
                        "ref_tag": "",
                    },
                )
            )
            cur.setdefault("segments", None)
            cur.setdefault("starred", False)
            cur.setdefault("ref_tag", "")
            cur.setdefault("needs_bgm_cleanup", None)

            if "add_ref_tag" in patch:
                self._register_ref_tag_unlocked(str(patch.get("add_ref_tag") or ""))

            if "status" in patch:
                status = str(patch["status"])
                if status not in VALID_STATUSES:
                    raise ValueError(f"Invalid status: {status}")
                cur["status"] = status
                if status != "rejected":
                    cur["reject_reason"] = ""
            if "reject_reason" in patch:
                cur["reject_reason"] = str(patch["reject_reason"] or "").strip()
            if "style" in patch:
                st = patch["style"]
                if st in (None, "", orig_style):
                    cur["style"] = None
                elif str(st) in VALID_STYLES:
                    cur["style"] = str(st)
                else:
                    raise ValueError(f"Invalid style: {st}")
            if "text" in patch:
                txt = patch["text"]
                if txt is None or str(txt).strip() == orig_text.strip():
                    cur["text"] = None
                else:
                    cur["text"] = str(txt).strip()
            if "note" in patch:
                cur["note"] = str(patch["note"] or "").strip()
            if "needs_bgm_cleanup" in patch:
                raw_bgm = patch["needs_bgm_cleanup"]
                cur["needs_bgm_cleanup"] = None if raw_bgm is None else bool(raw_bgm)
            if "starred" in patch:
                cur["starred"] = bool(patch["starred"])
            if "ref_tag" in patch:
                tag_str = str(patch["ref_tag"] or "").strip()
                cur["ref_tag"] = tag_str
                if tag_str:
                    cur["starred"] = True
                    self._register_ref_tag_unlocked(tag_str)

            if "segments" in patch:
                raw_segs = patch["segments"]
                if raw_segs is None or (isinstance(raw_segs, list) and len(raw_segs) == 0):
                    cur["segments"] = None
                else:
                    norm_segs = self._normalize_segments(
                        raw_segs,
                        orig_dur=orig_dur,
                        orig_style=orig_style,
                        status=cur["status"],
                    )
                    if len(norm_segs) == 1:
                        # Collapse back into standard single-clip edit seamlessly
                        only = norm_segs[0]
                        cur["segments"] = None
                        cur["trim_start"] = None if only["start"] <= 0.005 else only["start"]
                        cur["trim_end"] = None if only["end"] >= orig_dur - 0.005 else only["end"]
                        if only["style"] is not None:
                            cur["style"] = only["style"]
                        if only["text"] is not None and only["text"] != orig_text.strip():
                            cur["text"] = only["text"]
                        if only.get("starred"):
                            cur["starred"] = True
                        if only.get("ref_tag"):
                            cur["ref_tag"] = only["ref_tag"]
                    else:
                        cur["segments"] = norm_segs
                        cur["trim_start"] = None
                        cur["trim_end"] = None

            if "trim_start" in patch and cur["segments"] is None:
                val = patch["trim_start"]
                cur["trim_start"] = None if val is None else max(0.0, min(orig_dur, float(val)))
            if "trim_end" in patch and cur["segments"] is None:
                val = patch["trim_end"]
                cur["trim_end"] = None if val is None else max(0.0, min(orig_dur, float(val)))

            # Validate active timing window(s)
            if cur["segments"] is not None:
                cur["segments"] = self._normalize_segments(
                    cur["segments"],
                    orig_dur=orig_dur,
                    orig_style=orig_style,
                    status=cur["status"],
                )
            else:
                eff_s = 0.0 if cur["trim_start"] is None else float(cur["trim_start"])
                eff_e = orig_dur if cur["trim_end"] is None else float(cur["trim_end"])
                if eff_e - eff_s < DEFAULT_MIN_TRIMMED_SEC and cur["status"] != "rejected":
                    raise ValueError(
                        f"Trimmed duration must be >= {DEFAULT_MIN_TRIMMED_SEC}s "
                        f"(got {eff_e - eff_s:.2f}s)"
                    )

            has_bgm_hint = self._has_bgm_hint(orig, cur["note"])
            explicit_bgm = cur.get("needs_bgm_cleanup")
            keep_bgm_field = (explicit_bgm is True) or (explicit_bgm is False and has_bgm_hint)
            if not keep_bgm_field:
                cur.pop("needs_bgm_cleanup", None)

            # Drop no-op edit records to keep curation_edits.json tidy
            is_default = (
                cur["status"] == "unreviewed"
                and not cur["reject_reason"]
                and cur["trim_start"] is None
                and cur["trim_end"] is None
                and cur["segments"] is None
                and cur["style"] is None
                and cur["text"] is None
                and not cur["note"]
                and not keep_bgm_field
                and not cur["starred"]
                and not cur["ref_tag"]
            )
            if is_default:
                self.edits.pop(clip_id, None)
            else:
                if cur["segments"] is None:
                    cur.pop("segments", None)
                if not cur["starred"]:
                    cur.pop("starred", None)
                if not cur["ref_tag"]:
                    cur.pop("ref_tag", None)
                self.edits[clip_id] = cur

            self._save_edits_unlocked()
            updated = self._merged_item(orig)

        return {"item": updated, "summary": self.list_items_and_stats()}

    def export_curated_bundle(
        self,
        *,
        output_dir: Path | None = None,
        include_unreviewed: bool = True,
    ) -> dict[str, Any]:
        """Export a brand-new leak-free clean bundle applying trims, multi-splits, and rejections."""
        out_dir = (output_dir or self.output_dir).resolve()
        if out_dir == self.bundle_dir:
            raise ValueError("Refusing to overwrite source bundle directory in-place.")

        with self._lock:
            items = [(row, self._merged_item(row)) for row in self.base_records]

        if out_dir.exists():
            shutil.rmtree(out_dir)
        out_dir.mkdir(parents=True, exist_ok=True)
        wavs_root = out_dir / "wavs"
        wavs_root.mkdir(parents=True, exist_ok=True)

        speaker = str(self.manifest.get("speaker") or Phase1Config().speaker_name)
        target_sr = int(self.manifest.get("sample_rate") or 44100)

        split_lines: dict[str, list[str]] = {"train": [], "val": [], "eval_30": []}
        exported_records: list[dict[str, Any]] = []
        rejected_records: list[dict[str, Any]] = []
        reference_anchors: list[dict[str, Any]] = []
        bgm_cleanup_clips: list[dict[str, Any]] = []
        embeddings_by_clip_id: dict[str, np.ndarray] = {}
        trimmed_count = 0
        split_parent_count = 0
        split_clip_count = 0

        for orig_row, merged in items:
            cid = merged["clip_id"]
            status = merged["status"]
            if status == "rejected" or (not include_unreviewed and status == "unreviewed"):
                rej = dict(orig_row)
                rej["curation_status"] = status
                rej["curation_reject_reason"] = merged["reject_reason"] or "manual_reject"
                rej["curation_note"] = merged["note"]
                rejected_records.append(rej)
                continue

            src_wav = self.resolve_wav_path(cid)
            src_npy = Path(f"{src_wav}.npy")
            parent_emb = (
                np.load(src_npy).astype(np.float32).reshape(-1) if src_npy.is_file() else None
            )
            split_name = merged["split"]
            if split_name not in split_lines:
                split_name = "train"

            if merged["is_split"]:
                split_parent_count += 1
                segs = merged["segments"]
                any_seg_star = any(bool(s.get("starred")) for s in segs)
                for seg_idx, seg in enumerate(segs, start=1):
                    seg_cid = f"{cid}_p{seg_idx:02d}"
                    seg_style = "Neutral" if self.single_style else str(seg["style"])
                    has_custom_text = bool(seg.get("has_custom_text"))
                    seg_text = str(seg["text"]).strip() if has_custom_text else str(merged["text"])

                    rel_wav = Path(seg_style) / f"{seg_cid}.wav"
                    dst_wav = wavs_root / rel_wav
                    cond = trim_and_condition_wav(
                        src_wav,
                        dst_wav,
                        trim_start_sec=float(seg["start"]),
                        trim_end_sec=float(seg["end"]),
                        target_sr=target_sr,
                        preserve_dynamics=self.preserve_dynamics,
                    )
                    trimmed_count += 1
                    split_clip_count += 1

                    if parent_emb is not None:
                        np.save(f"{dst_wav}.npy", parent_emb)
                        embeddings_by_clip_id[seg_cid] = parent_emb

                    rel_posix = rel_wav.as_posix()
                    split_lines[split_name].append(_format_esd_line(rel_posix, speaker, seg_text))

                    out_row = dict(orig_row)
                    out_row["clip_id"] = seg_cid
                    out_row["parent_clip_id"] = cid
                    out_row["style"] = seg_style
                    out_row["text"] = seg_text
                    out_row["split"] = split_name
                    out_row["bundle_wav"] = f"wavs/{rel_posix}"
                    out_row["bundle_wav_sha256"] = cond["sha256"]
                    out_row["duration_sec"] = cond["duration_sec"]
                    out_row["curation_status"] = status
                    out_row["curation_trimmed"] = True
                    out_row["curation_split"] = True
                    out_row["curation_segment_index"] = seg_idx
                    out_row["curation_segment_count"] = len(segs)
                    out_row["curation_trim_range"] = [cond["trim_start_sec"], cond["trim_end_sec"]]
                    out_row["needs_style_reembed"] = True
                    out_row["needs_retranscribe"] = not has_custom_text
                    if merged["note"]:
                        out_row["curation_note"] = merged["note"]
                    if merged["needs_bgm_cleanup"]:
                        out_row["needs_bgm_cleanup"] = True
                        bgm_cleanup_clips.append(
                            {
                                "clip_id": seg_cid,
                                "parent_clip_id": cid,
                                "bundle_wav": f"wavs/{rel_posix}",
                                "text": seg_text,
                                "note": merged["note"],
                                "duration_sec": cond["duration_sec"],
                                "split": split_name,
                            }
                        )
                    seg_is_starred = bool(seg.get("starred")) if any_seg_star else bool(merged["starred"])
                    if seg_is_starred:
                        seg_tag = str(seg.get("ref_tag") or merged["ref_tag"] or "untagged")
                        out_row["l2_ref_starred"] = True
                        out_row["l2_ref_tag"] = seg_tag
                        reference_anchors.append(
                            {
                                "clip_id": seg_cid,
                                "tag": seg_tag,
                                "bundle_wav": f"wavs/{rel_posix}",
                                "text": seg_text,
                                "duration_sec": cond["duration_sec"],
                                "split": split_name,
                            }
                        )
                    exported_records.append(out_row)
                continue

            style = "Neutral" if self.single_style else merged["style"]
            rel_wav = Path(style) / f"{cid}.wav"
            dst_wav = wavs_root / rel_wav
            cond = trim_and_condition_wav(
                src_wav,
                dst_wav,
                trim_start_sec=merged["trim_start"],
                trim_end_sec=merged["trim_end"],
                target_sr=target_sr,
                preserve_dynamics=self.preserve_dynamics,
            )
            if cond["trimmed"]:
                trimmed_count += 1

            # Preserve matching WeSpeaker embedding beside WAV (`*.wav.npy`)
            if parent_emb is not None:
                np.save(f"{dst_wav}.npy", parent_emb)
                embeddings_by_clip_id[cid] = parent_emb

            rel_posix = rel_wav.as_posix()
            split_lines[split_name].append(_format_esd_line(rel_posix, speaker, merged["text"]))

            out_row = dict(orig_row)
            out_row["style"] = style
            out_row["text"] = merged["text"]
            out_row["split"] = split_name
            out_row["bundle_wav"] = f"wavs/{rel_posix}"
            out_row["bundle_wav_sha256"] = cond["sha256"]
            out_row["duration_sec"] = cond["duration_sec"]
            out_row["curation_status"] = status
            out_row["curation_trimmed"] = cond["trimmed"]
            if cond["trimmed"]:
                out_row["curation_trim_range"] = [cond["trim_start_sec"], cond["trim_end_sec"]]
                out_row["needs_style_reembed"] = True
            if merged["note"]:
                out_row["curation_note"] = merged["note"]
            if merged["needs_bgm_cleanup"]:
                out_row["needs_bgm_cleanup"] = True
                bgm_cleanup_clips.append(
                    {
                        "clip_id": cid,
                        "parent_clip_id": None,
                        "bundle_wav": f"wavs/{rel_posix}",
                        "text": merged["text"],
                        "note": merged["note"],
                        "duration_sec": cond["duration_sec"],
                        "split": split_name,
                    }
                )
            if merged["starred"]:
                clip_tag = str(merged["ref_tag"] or "untagged")
                out_row["l2_ref_starred"] = True
                out_row["l2_ref_tag"] = clip_tag
                reference_anchors.append(
                    {
                        "clip_id": cid,
                        "tag": clip_tag,
                        "bundle_wav": f"wavs/{rel_posix}",
                        "text": merged["text"],
                        "duration_sec": cond["duration_sec"],
                        "split": split_name,
                    }
                )
            exported_records.append(out_row)

        if not exported_records:
            raise RuntimeError("No clips remaining to export after curation.")

        # Write split lists
        (out_dir / "train.list").write_text("\n".join(split_lines["train"]) + "\n", encoding="utf-8")
        (out_dir / "val.list").write_text("\n".join(split_lines["val"]) + "\n", encoding="utf-8")
        (out_dir / "eval_30.list").write_text(
            "\n".join(split_lines["eval_30"]) + "\n", encoding="utf-8"
        )
        esd_lines = split_lines["train"] + split_lines["val"]
        (out_dir / "esd.list").write_text("\n".join(esd_lines) + "\n", encoding="utf-8")

        # Rebuild duplicate-free style_vectors.npy & style2id.json from train+val only
        train_val_rows = [r for r in exported_records if r["split"] in {"train", "val"}]
        style_table_info: dict[str, Any] = {"style2id": {}, "shape": None}
        if embeddings_by_clip_id and train_val_rows:
            style_vecs, style2id = compute_style_vectors_table(
                train_val_rows,
                embeddings_by_clip_id,
                default_style="Neutral",
            )
            np.save(out_dir / "style_vectors.npy", style_vecs)
            (out_dir / "style2id.json").write_text(
                json.dumps(style2id, ensure_ascii=False, indent=2),
                encoding="utf-8",
            )
            style_table_info = {"style2id": style2id, "shape": list(style_vecs.shape)}

        # Write metadata & quarantine (preserve original quarantine + append newly rejected)
        with (out_dir / "metadata.jsonl").open("w", encoding="utf-8") as handle:
            for row in exported_records:
                handle.write(json.dumps(row, ensure_ascii=False) + "\n")

        orig_quarantine_path = self.bundle_dir / "quarantine.jsonl"
        orig_q_lines = (
            [
                line
                for line in orig_quarantine_path.read_text(encoding="utf-8").splitlines()
                if line.strip()
            ]
            if orig_quarantine_path.is_file()
            else []
        )
        with (out_dir / "quarantine.jsonl").open("w", encoding="utf-8") as handle:
            for line in orig_q_lines:
                handle.write(line + "\n")
            for row in rejected_records:
                handle.write(json.dumps(row, ensure_ascii=False) + "\n")

        orig_rej_path = self.bundle_dir / "rejected_summary.json"
        rej_summary: dict[str, int] = (
            json.loads(orig_rej_path.read_text(encoding="utf-8"))
            if orig_rej_path.is_file()
            else {}
        )
        for row in rejected_records:
            reason = f"manual_{row.get('curation_reject_reason', 'reject')}"
            rej_summary[reason] = int(rej_summary.get(reason, 0)) + 1
        (out_dir / "rejected_summary.json").write_text(
            json.dumps(rej_summary, ensure_ascii=False, indent=2),
            encoding="utf-8",
        )

        # Save snapshot of curation edits & starred L2 reference anchors beside exported bundle
        if self.edits_path.is_file():
            shutil.copy2(self.edits_path, out_dir / "curation_edits.json")
        (out_dir / "reference_anchors.json").write_text(
            json.dumps(
                {
                    "schema_version": 1,
                    "speaker": speaker,
                    "count": len(reference_anchors),
                    "anchors": reference_anchors,
                },
                ensure_ascii=False,
                indent=2,
            ),
            encoding="utf-8",
        )
        (out_dir / "needs_bgm_cleanup.json").write_text(
            json.dumps(
                {
                    "schema_version": 1,
                    "speaker": speaker,
                    "count": len(bgm_cleanup_clips),
                    "clips": bgm_cleanup_clips,
                },
                ensure_ascii=False,
                indent=2,
            ),
            encoding="utf-8",
        )

        bucket_stats: dict[str, dict[str, Any]] = defaultdict(lambda: {"clips": 0, "seconds": 0.0})
        for row in train_val_rows:
            st = str(row["style"])
            bucket_stats[st]["clips"] += 1
            bucket_stats[st]["seconds"] += float(row["duration_sec"])
        for st in bucket_stats:
            bucket_stats[st]["seconds"] = round(float(bucket_stats[st]["seconds"]), 2)

        new_manifest = dict(self.manifest)
        new_manifest.update(
            {
                "schema_version": 1,
                "curated_at_utc": datetime.now(UTC).isoformat(),
                "source_bundle_dir": str(self.bundle_dir),
                "single_style": self.single_style,
                "preserve_dynamics": self.preserve_dynamics,
                "speaker": speaker,
                "sample_rate": target_sr,
                "counts": {
                    "train": len(split_lines["train"]),
                    "val": len(split_lines["val"]),
                    "eval_30": len(split_lines["eval_30"]),
                    "manual_rejected": len(rejected_records),
                    "manual_trimmed": trimmed_count,
                    "manual_split_parents": split_parent_count,
                    "manual_split_clips": split_clip_count,
                    "reference_anchors": len(reference_anchors),
                    "needs_bgm_cleanup": len(bgm_cleanup_clips),
                    "quarantine": len(orig_q_lines) + len(rejected_records),
                    "rejected_total": sum(rej_summary.values()),
                },
                "total_train_val_seconds": round(
                    sum(float(r["duration_sec"]) for r in train_val_rows), 2
                ),
                "buckets_train_val": dict(sorted(bucket_stats.items())),
                "style_vectors": style_table_info,
                "rejected_reasons": rej_summary,
            }
        )
        (out_dir / "dataset_manifest.json").write_text(
            json.dumps(new_manifest, ensure_ascii=False, indent=2),
            encoding="utf-8",
        )
        return {
            "output_dir": str(out_dir),
            "counts": new_manifest["counts"],
            "total_train_val_minutes": round(new_manifest["total_train_val_seconds"] / 60.0, 2),
            "buckets_train_val": new_manifest["buckets_train_val"],
            "style2id": style_table_info["style2id"],
        }


WORKBENCH_HTML = r"""<!doctype html>
<html lang="zh-CN">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Elaina SBV2 v4 数据集精修工作台</title>
<style>
  :root {
    --bg: #0e1117;
    --panel: #161b24;
    --panel2: #1d2432;
    --border: #2a3346;
    --text: #e6ebf5;
    --muted: #8e9bb5;
    --accent: #5ea1ff;
    --green: #38c976;
    --orange: #f59e0b;
    --red: #ef5350;
    --purple: #a78bfa;
  }
  * { box-sizing: border-box; }
  html, body { height: 100%; margin: 0; background: var(--bg); color: var(--text); font-family: "Segoe UI", system-ui, -apple-system, sans-serif; }
  .app { display: grid; grid-template-columns: 360px 1fr; grid-template-rows: 54px 1fr; height: 100vh; }
  header {
    grid-column: 1 / -1; display: flex; align-items: center; justify-content: space-between;
    padding: 0 18px; background: var(--panel); border-bottom: 1px solid var(--border); gap: 16px;
  }
  .brand { font-weight: 700; font-size: 15px; letter-spacing: 0.2px; display: flex; align-items: center; gap: 10px; }
  .stats { display: flex; gap: 12px; font-size: 12.5px; color: var(--muted); flex-wrap: wrap; }
  .stats b { color: var(--text); }
  .stats .ok { color: var(--green); }
  .stats .rej { color: var(--red); }
  .stats .trm { color: var(--orange); }
  .stats .spl { color: #38bdf8; }
  .stats .star { color: #facc15; }
  .header-actions { display: flex; gap: 8px; align-items: center; }

  button {
    background: var(--panel2); color: var(--text); border: 1px solid var(--border);
    border-radius: 7px; padding: 6px 11px; font-size: 12.5px; cursor: pointer;
    transition: background .12s, border-color .12s;
  }
  button:hover { background: #263044; border-color: #3e4c68; }
  button:disabled { opacity: 0.45; cursor: not-allowed; }
  button.primary { background: #2563eb; border-color: #3b82f6; color: #fff; font-weight: 600; }
  button.primary:hover { background: #1d4ed8; }
  button.good { background: #15803d; border-color: #22c55e; color: #fff; font-weight: 600; }
  button.good:hover { background: #166534; }
  button.danger { background: #991b1b; border-color: #ef4444; color: #fff; font-weight: 600; }
  button.danger:hover { background: #7f1d1d; }
  button.warn { background: #78350f; border-color: #f59e0b; color: #fde68a; }
  button.cyan { background: #0c4a6e; border-color: #38bdf8; color: #e0f2fe; font-weight: 600; }
  button.cyan:hover { background: #075985; }
  button.star-on { background: #713f12; border-color: #facc15; color: #fef08a; font-weight: 600; }
  button.bgm-on { background: #155e75; border-color: #22d3ee; color: #ecfeff; font-weight: 600; }
  button.good-warn { background: #0f766e; border-color: #2dd4bf; color: #f0fdfa; font-weight: 600; }
  button.good-warn:hover { background: #115e59; }
  button.punct-btn { padding: 2px 8px; font-size: 12.5px; font-weight: 600; }
  button.chip { padding: 2px 8px; font-size: 11.5px; border-radius: 99px; color: #cbd5e1; }
  .pill.star { background: #422006; color: #fde047; }
  .pill.bgm { background: #164e63; color: #67e8f9; border: 1px solid #0891b2; font-weight: 600; }
  .punct-bar { display: flex; flex-wrap: wrap; gap: 5px; align-items: center; margin-bottom: 6px; }
  .note-chips { display: flex; flex-wrap: wrap; gap: 5px; margin: 6px 0; }
  .ref-chips { display: flex; flex-wrap: wrap; gap: 5px; margin-top: 6px; max-height: 156px; overflow-y: auto; padding: 2px 0; }
  button.active { background: #1e3a8a; border-color: var(--accent); color: #fff; }
  select, input[type="text"], textarea {
    background: #0d1118; color: var(--text); border: 1px solid var(--border);
    border-radius: 6px; padding: 6px 8px; font-size: 12.5px; outline: none;
  }
  select:focus, input:focus, textarea:focus { border-color: var(--accent); }

  /* Left Queue */
  aside {
    background: var(--panel); border-right: 1px solid var(--border);
    display: flex; flex-direction: column; min-height: 0;
  }
  .filters { padding: 10px; border-bottom: 1px solid var(--border); display: grid; gap: 6px; }
  .filter-row { display: grid; grid-template-columns: 1fr 1fr; gap: 6px; }
  .queue { flex: 1; overflow-y: auto; padding: 6px; }
  .q-item {
    padding: 8px 10px; border-radius: 7px; border: 1px solid transparent; margin-bottom: 4px;
    cursor: pointer; background: rgba(255,255,255,0.015);
  }
  .q-item:hover { background: rgba(255,255,255,0.045); }
  .q-item.selected { background: #1b2840; border-color: var(--accent); }
  .q-item.st-kept { border-left: 3px solid var(--green); }
  .q-item.st-rejected { border-left: 3px solid var(--red); opacity: 0.62; }
  .q-top { display: flex; justify-content: space-between; align-items: center; gap: 6px; font-size: 12px; }
  .q-id { font-family: ui-monospace, Consolas, monospace; font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .q-txt { font-size: 12px; color: #cfd8ea; margin-top: 3px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .q-meta { display: flex; gap: 6px; margin-top: 4px; font-size: 11px; color: var(--muted); flex-wrap: wrap; }
  .pill { padding: 1px 6px; border-radius: 99px; background: #222b3d; font-size: 10.5px; }
  .pill.risk { background: #451a03; color: #fdba74; }
  .pill.trim { background: #3b2a06; color: #fbbf24; }
  .pill.split { background: #0c4a6e; color: #7dd3fc; }
  .pill.kept { background: #052e16; color: #86efac; }
  .pill.rej { background: #450a0a; color: #fca5a5; }
  .pill.style { background: #1e1b4b; color: #c4b5fd; }
  .pill.ep12 { background: #581c87; color: #f5d0fe; font-weight: 600; }
  .ep12-banner {
    margin-top: 10px; padding: 8px 12px; border-radius: 7px; font-size: 12.5px;
    background: #3b0764; border: 1px solid #a855f7; color: #f3e8ff; display: none;
  }

  /* Main Studio */
  main { padding: 16px 20px; overflow-y: auto; display: flex; flex-direction: column; gap: 14px; min-height: 0; }
  .card { background: var(--panel); border: 1px solid var(--border); border-radius: 10px; padding: 14px 16px; }
  .clip-head { display: flex; justify-content: space-between; align-items: flex-start; flex-wrap: wrap; gap: 10px; }
  .clip-title { font-family: ui-monospace, Consolas, monospace; font-size: 17px; font-weight: 700; }
  .metrics { display: flex; gap: 10px; flex-wrap: wrap; margin-top: 6px; font-size: 12.5px; color: var(--muted); }
  .metrics span b { color: var(--text); }

  /* Waveform & Multi-Segment Strip */
  .wave-wrap { position: relative; user-select: none; }
  canvas#wave {
    width: 100%; height: 220px; display: block; border-radius: 8px;
    background: #0a0d13; border: 1px solid #263147; cursor: crosshair;
  }
  .time-row { display: flex; justify-content: space-between; font-family: ui-monospace, Consolas, monospace; font-size: 12px; color: var(--muted); margin-top: 6px; }
  .seg-strip {
    display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 8px;
    margin-top: 10px; padding: 8px 10px; border-radius: 8px;
    background: #111622; border: 1px solid #243047;
  }
  .seg-pills { display: flex; flex-wrap: wrap; gap: 6px; align-items: center; }
  .seg-pill {
    padding: 4px 10px; border-radius: 99px; font-size: 12px;
    font-family: ui-monospace, Consolas, monospace;
    background: #1a2234; border: 1px solid #334155; color: #cbd5e1; cursor: pointer;
  }
  .seg-pill:hover { border-color: #38bdf8; color: #f8fafc; }
  .seg-pill.active { background: #1e3a8a; border-color: #60a5fa; color: #fff; font-weight: 600; }
  .seg-actions { display: flex; flex-wrap: wrap; gap: 6px; align-items: center; }
  .transport { display: flex; flex-wrap: wrap; gap: 8px; align-items: center; margin-top: 10px; }
  .sep { width: 1px; height: 22px; background: var(--border); margin: 0 2px; }

  .controls-grid { display: grid; grid-template-columns: 1.4fr 1fr; gap: 14px; }
  @media (max-width: 1100px) { .controls-grid { grid-template-columns: 1fr; } }
  .field-label { font-size: 12px; color: var(--muted); margin-bottom: 5px; display: block; }
  textarea#transcript { width: 100%; min-height: 76px; font-size: 15px; line-height: 1.5; resize: vertical; }
  input#noteInput { width: 100%; }
  .style-bar { display: flex; flex-wrap: wrap; gap: 6px; margin-top: 4px; }
  .decision-bar { display: flex; flex-wrap: wrap; gap: 8px; align-items: center; margin-top: 10px; }
  .kbd {
    display: inline-block; padding: 0 5px; border-radius: 4px; font-size: 11px;
    background: rgba(255,255,255,0.08); border: 1px solid rgba(255,255,255,0.14);
    font-family: ui-monospace, Consolas, monospace; margin-left: 4px;
  }
  .shortcuts { font-size: 11.5px; color: var(--muted); line-height: 1.7; }
  .toast {
    position: fixed; right: 20px; bottom: 20px; background: #1e293b; color: #f8fafc;
    border: 1px solid #475569; border-radius: 8px; padding: 10px 14px; font-size: 13px;
    box-shadow: 0 8px 24px rgba(0,0,0,0.45); display: none; max-width: 460px; z-index: 99;
  }
</style>
</head>
<body>
<div class="app">
  <header>
    <div class="brand">
      <span>Elaina SBV2 v4 精修工作台</span>
      <span class="pill" id="queueCountPill">0 / 0</span>
    </div>
    <div class="stats" id="statsBar">加载中...</div>
    <div class="header-actions">
      <button class="primary" id="btnExport">导出精修数据集</button>
    </div>
  </header>

  <aside>
    <div class="filters">
      <input type="text" id="searchInput" placeholder="搜索 clip_id / 台词 / 备注...">
      <div class="filter-row">
        <select id="statusFilter">
          <option value="all">状态: 全部</option>
          <option value="unreviewed">未审核</option>
          <option value="kept">已保留</option>
          <option value="rejected">已剔除</option>
          <option value="trimmed">已裁切</option>
          <option value="split">已拆分 (多段)</option>
          <option value="starred">★ 精选标杆语句</option>
          <option value="bgm_cleanup">🔊 待去背景声</option>
          <option value="ep12">⚠️ EP12 异变复核</option>
        </select>
        <select id="styleFilter">
          <option value="all">情感桶: 全部</option>
          <option value="Neutral">Neutral</option>
          <option value="Happy">Happy</option>
          <option value="Angry">Angry</option>
          <option value="Smug">Smug</option>
          <option value="Sad">Sad</option>
          <option value="Whisper">Whisper</option>
        </select>
      </div>
      <div class="filter-row">
        <select id="sortSelect">
          <option value="tail_risk">排序: 尾音串声风险↑</option>
          <option value="wesp_asc">排序: WeSpk 分数↑</option>
          <option value="dur_desc">排序: 时长从长到短↓</option>
          <option value="clip_id">排序: 按集数/编号</option>
        </select>
        <select id="splitFilter">
          <option value="all">划分: 全部</option>
          <option value="train">train</option>
          <option value="val">val</option>
          <option value="eval_30">eval_30</option>
        </select>
      </div>
    </div>
    <div class="queue" id="queueList"></div>
  </aside>

  <main>
    <div class="card">
      <div class="clip-head">
        <div>
          <div class="clip-title" id="clipTitle">—</div>
          <div class="metrics" id="clipMetrics"></div>
        </div>
        <div style="display:flex; gap:6px;">
          <button id="btnPrev">← 上一条 <span class="kbd">↑</span></button>
          <button id="btnNext">下一条 → <span class="kbd">↓</span></button>
        </div>
      </div>
      <div class="ep12-banner" id="ep12Banner">
        ⚠️ <b>EP12（第 12 话）异变声线重点复核</b>：本集包含多位平行世界伊蕾娜（暴躁 / 幼年 / 阴郁等声线）。请重点试听音色是否偏离本体，若明显异变请选 <code>alt_voice</code> 并按 <span class="kbd">D</span> 剔除。
      </div>
    </div>

    <div class="card">
      <div class="wave-wrap">
        <canvas id="wave"></canvas>
      </div>
      <div class="time-row">
        <span id="timeStartLbl">起点: 0.000s</span>
        <span id="timeCursorLbl">当前: 0.000s | 选区时长: 0.000s</span>
        <span id="timeEndLbl">终点: 0.000s</span>
      </div>
      <div class="seg-strip">
        <div class="seg-pills" id="segPills"></div>
        <div class="seg-actions">
          <button class="cyan" id="btnSplitAtCursor" title="红线在选区内时一分为二；红线在空白处时从红线新增一段选区">✂ 红线拆分/新增段 <span class="kbd">X</span></button>
          <button id="btnAddSegment" title="在最大空白处自动新增一段选区">+ 新增选区</button>
          <button id="btnDelSegment" title="删除当前激活分段">🗑 删当前段</button>
          <button id="btnPlayAllSegs" title="按顺序连续试听所有保留段">▶ 串播全部段 <span class="kbd">P</span></button>
        </div>
      </div>
      <div class="transport">
        <button class="primary" id="btnPlay">▶ 播放/暂停 <span class="kbd">Space</span></button>
        <button id="btnPlaySel">↺ 从头播当前段 <span class="kbd">S</span></button>
        <button class="warn" id="btnPlayTail">▶ 听尾音 1.5s <span class="kbd">T</span></button>
        <button id="btnPlayHead">▶ 听开头 1.5s <span class="kbd">H</span></button>
        <button id="btnStop">■ 停止 <span class="kbd">Esc</span></button>
        <div class="sep"></div>
        <button id="btnSetStart">⌈ 当前设为起点 <span class="kbd">[</span></button>
        <button id="btnSetEnd">⌉ 当前设为终点 <span class="kbd">]</span></button>
        <button id="btnCutTail200">尾裁 -0.2s <span class="kbd">-</span></button>
        <button id="btnCutTail500">尾裁 -0.5s</button>
        <button id="btnResetTrim">重置裁切/拆分 <span class="kbd">U</span></button>
      </div>
    </div>

    <div class="controls-grid">
      <div class="card">
        <div class="punct-bar">
          <label class="field-label" id="transcriptLabel" for="transcript" style="margin:0; flex:1;">台词文本（检查疑问「？」/感叹「！」/停顿「、」，失焦自动保存）</label>
          <span style="font-size:11px; color:var(--muted);">快插标点:</span>
          <button type="button" class="punct-btn" data-p="？">？</button>
          <button type="button" class="punct-btn" data-p="！">！</button>
          <button type="button" class="punct-btn" data-p="、">、</button>
          <button type="button" class="punct-btn" data-p="。">。</button>
          <button type="button" class="punct-btn" data-p="……">……</button>
        </div>
        <textarea id="transcript"></textarea>
        <div style="margin-top:10px;">
          <div style="display:flex; align-items:center; justify-content:space-between; gap:8px;">
            <label class="field-label" for="noteInput" style="margin:0;">备注 / 后续处理标注（失焦或按 Enter 保存）</label>
            <button type="button" id="btnBgmFlag" title="标记/取消待去背景声（不自动翻页，快捷键 G）">🔊 待去背景声 <span class="kbd">G</span></button>
          </div>
          <div class="note-chips" id="notePresets"></div>
          <input type="text" id="noteInput" placeholder="例如：伊蕾娜-路人-伊蕾娜已拆成两段 / 背景声偏大待后续去噪...">
        </div>
      </div>

      <div class="card">
        <div id="legacyStyleSection">
          <div class="field-label" id="styleLabel">情感桶（快捷键 1–6）</div>
          <div class="style-bar" id="styleBar"></div>
        </div>

        <div id="refAnchorSection" style="margin-top:4px;">
          <div style="display:flex; align-items:center; justify-content:space-between; gap:8px; margin-bottom:5px;">
            <div class="field-label" style="margin:0;">L2 精选标杆语句（已收藏 <b id="starredCountLbl">0</b> 条 · 标签与条数均无上限；按 <span class="kbd">F</span> 收藏）</div>
            <button type="button" class="chip" id="btnFilterStarred" title="切换仅查看已收藏的精选语句">仅看精选</button>
          </div>
          <div style="display:flex; gap:6px; align-items:center;">
            <button id="btnStarRef">☆ 收藏为精选语句 <span class="kbd">F</span></button>
            <input type="text" id="refTagInput" style="flex:1;" placeholder="输入任意语气标签按 Enter 或点『+添加』，无数量上限">
            <button type="button" class="cyan" id="btnAddRefTag">+ 添加并收藏</button>
          </div>
          <div class="ref-chips" id="refChips"></div>
        </div>

        <div class="field-label" style="margin-top:14px;">审核决策</div>
        <div class="decision-bar">
          <button class="good" id="btnKeep">✓ 保留并下一条 <span class="kbd">A</span></button>
          <button class="good-warn" id="btnKeepBgm" title="保留本条并标注「待去背景声」，自动跳到下一条（快捷键 B）">✓🔊 保留(待去背景声) <span class="kbd">B</span></button>
          <button class="danger" id="btnReject">✕ 剔除并下一条 <span class="kbd">D</span></button>
        </div>
        <div style="margin-top:8px; display:flex; gap:8px; align-items:center;">
          <span style="font-size:12px; color:var(--muted);">剔除原因:</span>
          <select id="rejectReason" style="flex:1;">
            <option value="other_speaker">other_speaker（其他人声）</option>
            <option value="alt_voice">alt_voice（EP12 异变/偏离本体声线）</option>
            <option value="tail_bleed">tail_bleed（尾音串声难裁切）</option>
            <option value="bgm_bleed">bgm_bleed（背景音/音效残留）</option>
            <option value="bad_audio">bad_audio（截断/失真/杂音）</option>
            <option value="bad_text">bad_text（文本严重错乱）</option>
          </select>
        </div>
      </div>
    </div>

    <div class="card shortcuts">
      <b>操作说明（支持“伊蕾娜-其他-伊蕾娜”多段拆分）：</b>
      <b>单击波形</b>定位红线（点进其他分段会自动切换当前段），<b>双击波形</b>从该处试听，拖拽绿色 <b>S</b> / 橙色 <b>E</b> 调整当前段首尾；
      <span class="kbd">X</span> 在红线处拆成两段（或红线在空白区时从该处新增一段，轻松跳过中间他人声）·
      <span class="kbd">Q</span> 切换分段 ·
      <span class="kbd">P</span> 串播全部保留段 ·
      <span class="kbd">Space</span> 播放/原地暂停 ·
      <span class="kbd">S</span> 从头播当前段 ·
      <span class="kbd">T</span> 听尾音 1.5s ·
      <span class="kbd">←</span>/<span class="kbd">→</span> 微调红线 ±0.05s（Shift ±0.25s）·
      <span class="kbd">[</span>/<span class="kbd">]</span> 设起点/终点 ·
      <span class="kbd">-</span> 尾裁 0.2s ·
      <span class="kbd">A</span> 保留下一条 ·
      <span class="kbd">B</span> 保留并标「待去背景声」下一条 ·
      <span class="kbd">G</span> 仅标/消「待去背景声」 ·
      <span class="kbd">F</span> 收藏精选（自定义标签按 Enter 无限添加）·
      <span class="kbd">D</span> 剔除下一条 ·
      <span class="kbd">↑</span>/<span class="kbd">↓</span> 切换片段。分段最短支持 0.45s，导出自动生成 <code>_p01.wav</code>、<code>_p02.wav</code> 及 <code>needs_bgm_cleanup.json</code>。
    </div>
  </main>
</div>

<div class="toast" id="toast"></div>

<script>
const STYLES = ["Neutral", "Happy", "Angry", "Smug", "Sad", "Whisper"];
const DEFAULT_REF_TAGS = ["自恋自问自答", "得意轻笑", "冷冽怒斥", "气急反问", "慌张吐槽", "疑惑反问", "认真严肃", "温柔安慰", "轻声耳语", "慵懒毒舌", "平静独白"];
const NOTE_PRESETS = [
  { text: "待去背景声（后续去噪）", bgm: true },
  { text: "含残余BGM", bgm: true },
  { text: "含动作/环境音效", bgm: true },
  { text: "呼吸/叹气明显", bgm: false },
  { text: "首尾微瑕待复查", bgm: false },
  { text: "台词待核对", bgm: false }
];
const MIN_SEG_SEC = 0.45;
let singleStyleMode = false;
let availableRefTags = [...DEFAULT_REF_TAGS];
let refTagCounts = {};
let allItems = [];
let filteredItems = [];
let currentClipId = null;
let activeSegIdx = 0;
let audioCtx = null;
let currentBuffer = null;
let activeSource = null;
let playOriginCtxTime = 0;
let playOriginAudioTime = 0;
let playEndAudioTime = 0;
let isPlaying = false;
let cursorSec = 0;
let dragMode = null; // "start" | "end" | null
let rafId = null;
let playQueue = [];
let playQueueTimer = null;
const bufferCache = new Map();

function toast(msg, ms = 2800) {
  const el = document.getElementById("toast");
  el.textContent = msg;
  el.style.display = "block";
  clearTimeout(el._timer);
  el._timer = setTimeout(() => { el.style.display = "none"; }, ms);
}

function getCtx() {
  if (!audioCtx) audioCtx = new (window.AudioContext || window.webkitAudioContext)();
  if (audioCtx.state === "suspended") audioCtx.resume();
  return audioCtx;
}

function currentItem() {
  return allItems.find(x => x.clip_id === currentClipId) || null;
}

function getSegments(it) {
  if (Array.isArray(it.segments) && it.segments.length > 0) return it.segments;
  const s = it.trim_start == null ? 0 : it.trim_start;
  const e = it.trim_end == null ? it.orig_duration_sec : it.trim_end;
  return [{ start: s, end: e, style: it.style, text: it.text, has_custom_text: false }];
}

function clampActiveSegIdx(it) {
  const segs = getSegments(it);
  if (activeSegIdx < 0 || activeSegIdx >= segs.length) activeSegIdx = 0;
  return segs;
}

function activeSeg(it) {
  const segs = clampActiveSegIdx(it);
  return segs[activeSegIdx];
}

function effectiveStart(it) { return activeSeg(it).start; }
function effectiveEnd(it) { return activeSeg(it).end; }

function cloneSegmentsForPayload(segs) {
  return segs.map(s => ({
    start: Number(s.start.toFixed(4)),
    end: Number(s.end.toFixed(4)),
    style: s.style || null,
    text: (s.text && String(s.text).trim()) ? String(s.text).trim() : null,
    starred: Boolean(s.starred),
    ref_tag: (s.ref_tag && String(s.ref_tag).trim()) ? String(s.ref_tag).trim() : "",
  }));
}

function syncTagState(summary) {
  const seen = new Set();
  const merged = [];
  const push = (t) => {
    const clean = String(t || "").trim();
    if (clean && !seen.has(clean)) { seen.add(clean); merged.push(clean); }
  };
  DEFAULT_REF_TAGS.forEach(push);
  (availableRefTags || []).forEach(push);
  if (summary && Array.isArray(summary.ref_tags)) summary.ref_tags.forEach(push);
  allItems.forEach((it) => {
    push(it.ref_tag);
    getSegments(it).forEach((s) => push(s.ref_tag));
  });
  availableRefTags = merged;
  if (summary && summary.ref_tag_counts) refTagCounts = summary.ref_tag_counts;
}

function renderStats(data) {
  syncTagState(data);
  const c = data.counts;
  const buckets = singleStyleMode
    ? `单桶模式（无粗分桶）`
    : Object.entries(data.buckets_train_val || {})
        .map(([k, v]) => `${k}: ${v.clips}条(${v.minutes}m)`).join(" · ");
  const splitTxt = c.split ? ` · 已拆分 <b class="spl">${c.split}→${c.split_segments}段</b>` : "";
  const starTotal = c.starred_anchors != null ? c.starred_anchors : (c.starred || 0);
  const starTxt = starTotal ? ` · ★精选 <b class="star">${starTotal}</b>` : "";
  const bgmTxt = c.bgm_cleanup ? ` · 🔊待去噪 <b class="spl">${c.bgm_cleanup}</b>` : "";
  const ep12Txt = c.ep12 ? ` · <span class="pill ep12">⚠EP12:${c.ep12}</span>` : "";
  document.getElementById("statsBar").innerHTML =
    `总计 <b>${c.total}</b> · 已保留 <b class="ok">${c.kept}</b> · 未审 <b>${c.unreviewed}</b> · ` +
    `已剔除 <b class="rej">${c.rejected}</b> · 已裁切 <b class="trm">${c.trimmed}</b>${splitTxt}${starTxt}${bgmTxt}${ep12Txt} · ` +
    `有效时长 <b>${data.active_total_minutes} min</b> (${buckets})`;
  const starLbl = document.getElementById("starredCountLbl");
  if (starLbl) starLbl.textContent = String(starTotal);
}

function applyFilters(preserveSelection = true) {
  const q = document.getElementById("searchInput").value.trim().toLowerCase();
  const stF = document.getElementById("statusFilter").value;
  const styleF = document.getElementById("styleFilter").value;
  const splitF = document.getElementById("splitFilter").value;
  const sortMode = document.getElementById("sortSelect").value;
  const SPECIAL_FILTERS = new Set(["all", "trimmed", "split", "starred", "ep12", "bgm_cleanup"]);

  const fsBtn = document.getElementById("btnFilterStarred");
  if (fsBtn) fsBtn.className = "chip" + (stF === "starred" ? " star-on" : "");

  filteredItems = allItems.filter(it => {
    if (stF === "trimmed" && !it.is_trimmed) return false;
    else if (stF === "split" && !it.is_split) return false;
    else if (stF === "starred" && !it.starred) return false;
    else if (stF === "bgm_cleanup" && !it.needs_bgm_cleanup) return false;
    else if (stF === "ep12" && !it.is_ep12) return false;
    else if (!SPECIAL_FILTERS.has(stF) && it.status !== stF) return false;
    if (!singleStyleMode && styleF !== "all") {
      const segStyles = getSegments(it).map(s => s.style);
      if (it.style !== styleF && !segStyles.includes(styleF)) return false;
    }
    if (splitF !== "all" && it.split !== splitF) return false;
    if (q) {
      const segTexts = getSegments(it).map(s => `${s.text || ""} ${s.ref_tag || ""}`).join(" ");
      const hay = `${it.clip_id} ${it.text} ${segTexts} ${it.note} ${it.ref_tag || ""} ${it.reject_reason}`.toLowerCase();
      if (!hay.includes(q)) return false;
    }
    return true;
  });

  filteredItems.sort((a, b) => {
    if (sortMode === "tail_risk") {
      const ra = a.min_subwindow_sim != null ? a.min_subwindow_sim : (a.wespeaker_sim ?? 1.0);
      const rb = b.min_subwindow_sim != null ? b.min_subwindow_sim : (b.wespeaker_sim ?? 1.0);
      if (ra !== rb) return ra - rb;
      return (a.wespeaker_sim ?? 1) - (b.wespeaker_sim ?? 1);
    }
    if (sortMode === "wesp_asc") return (a.wespeaker_sim ?? 1) - (b.wespeaker_sim ?? 1);
    if (sortMode === "dur_desc") return b.orig_duration_sec - a.orig_duration_sec;
    return a.clip_id.localeCompare(b.clip_id);
  });

  document.getElementById("queueCountPill").textContent = `${filteredItems.length} / ${allItems.length}`;
  renderQueue();

  if (!preserveSelection || !filteredItems.some(x => x.clip_id === currentClipId)) {
    if (filteredItems.length > 0) selectClip(filteredItems[0].clip_id);
  }
}

function renderQueue() {
  const box = document.getElementById("queueList");
  const frag = document.createDocumentFragment();
  for (const it of filteredItems) {
    const div = document.createElement("div");
    div.className = `q-item st-${it.status}` + (it.clip_id === currentClipId ? " selected" : "");
    div.dataset.id = it.clip_id;
    const minSubTxt = it.min_subwindow_sim != null ? `Sub:${it.min_subwindow_sim.toFixed(2)}` : "Sub:-";
    const riskCls = (it.wespeaker_sim != null && it.wespeaker_sim < 0.66) || (it.min_subwindow_sim != null && it.min_subwindow_sim < 0.55) ? " risk" : "";
    const statusPill = it.status === "kept" ? `<span class="pill kept">✓</span>`
      : it.status === "rejected" ? `<span class="pill rej">✕ ${it.reject_reason || "剔除"}</span>` : "";
    const trimPill = it.is_split
      ? `<span class="pill split">⑂ ${it.split_count}段 ${it.effective_duration_sec.toFixed(2)}s</span>`
      : (it.is_trimmed ? `<span class="pill trim">✂ ${it.effective_duration_sec.toFixed(2)}s</span>` : "");
    const segTags = getSegments(it).filter(s => s.starred && s.ref_tag).map(s => s.ref_tag);
    const starLabel = it.ref_tag || segTags[0] || "精选";
    const starCountSuffix = (it.is_split && it.starred_anchor_count > 1) ? ` ×${it.starred_anchor_count}` : "";
    const starPill = it.starred
      ? `<span class="pill star">★ ${escapeHtml(starLabel)}${starCountSuffix}</span>` : "";
    const bgmPill = it.needs_bgm_cleanup ? `<span class="pill bgm">🔊 待去背景声</span>` : "";
    const ep12Pill = it.is_ep12 ? `<span class="pill ep12">⚠ EP12</span>` : "";
    const stylePill = singleStyleMode ? "" : `<span class="pill style">${it.style}</span>`;
    div.innerHTML = `
      <div class="q-top">
        <span class="q-id">${it.clip_id}</span>
        <span>${it.orig_duration_sec.toFixed(2)}s</span>
      </div>
      <div class="q-txt">${escapeHtml(it.text)}</div>
      <div class="q-meta">
        ${stylePill}
        ${ep12Pill}
        <span class="pill${riskCls}">WeSpk:${it.wespeaker_sim != null ? it.wespeaker_sim.toFixed(3) : "-"}</span>
        <span class="pill${riskCls}">${minSubTxt}</span>
        ${bgmPill}${trimPill}${starPill}${statusPill}
      </div>`;
    div.onclick = () => selectClip(it.clip_id);
    frag.appendChild(div);
  }
  box.innerHTML = "";
  box.appendChild(frag);
}

function escapeHtml(s) {
  return String(s || "").replace(/[&<>"]/g, c => ({ "&":"&amp;","<":"&lt;",">":"&gt;",'"':"&quot;" }[c]));
}

async function selectClip(clipId) {
  stopPlayback();
  currentClipId = clipId;
  activeSegIdx = 0;
  const it = currentItem();
  if (!it) return;

  document.querySelectorAll(".q-item.selected").forEach(el => el.classList.remove("selected"));
  const activeEl = document.querySelector(`.q-item[data-id="${CSS.escape(clipId)}"]`);
  if (activeEl) {
    activeEl.classList.add("selected");
    activeEl.scrollIntoView({ block: "nearest" });
  }

  renderEditorMeta(it);
  cursorSec = effectiveStart(it);

  try {
    let buf = bufferCache.get(clipId);
    if (!buf) {
      const resp = await fetch(`/api/audio/${encodeURIComponent(clipId)}`);
      const arr = await resp.arrayBuffer();
      buf = await getCtx().decodeAudioData(arr);
      if (bufferCache.size > 40) bufferCache.delete(bufferCache.keys().next().value);
      bufferCache.set(clipId, buf);
    }
    if (currentClipId === clipId) {
      currentBuffer = buf;
      drawWaveform();
    }
  } catch (err) {
    toast("音频解码失败: " + err);
  }
}

function selectSegment(idx) {
  const it = currentItem();
  if (!it) return;
  const segs = getSegments(it);
  if (idx < 0 || idx >= segs.length) return;
  activeSegIdx = idx;
  cursorSec = segs[idx].start;
  renderEditorMeta(it);
  drawWaveform();
}

function renderSegmentStrip(it) {
  const segs = clampActiveSegIdx(it);
  const pillsEl = document.getElementById("segPills");
  pillsEl.innerHTML = "";
  segs.forEach((seg, idx) => {
    const dur = Math.max(0, seg.end - seg.start);
    const btn = document.createElement("button");
    btn.className = "seg-pill" + (idx === activeSegIdx ? " active" : "");
    const starPrefix = seg.starred ? "★ " : "";
    btn.textContent = singleStyleMode
      ? `${starPrefix}#${idx + 1} ${seg.start.toFixed(2)}–${seg.end.toFixed(2)}s (${dur.toFixed(2)}s)`
      : `${starPrefix}#${idx + 1} ${seg.start.toFixed(2)}–${seg.end.toFixed(2)}s (${dur.toFixed(2)}s · ${seg.style})`;
    btn.onclick = () => selectSegment(idx);
    pillsEl.appendChild(btn);
  });
  document.getElementById("btnDelSegment").disabled = segs.length <= 1;
}

function toggleNotePreset(preset) {
  const it = currentItem();
  if (!it) return;
  const parts = String(it.note || "").split(" / ").map(s => s.trim()).filter(Boolean);
  const idx = parts.indexOf(preset.text);
  const patch = {};
  if (idx >= 0) {
    parts.splice(idx, 1);
  } else {
    parts.push(preset.text);
    if (preset.bgm) patch.needs_bgm_cleanup = true;
  }
  patch.note = parts.join(" / ");
  savePatch(patch);
}

function starActiveTarget(nextStarred, nextTag) {
  const it = currentItem();
  if (!it) return;
  const cleanTag = String(nextTag || "").trim();
  const segs = clampActiveSegIdx(it);
  if (segs.length >= 2) {
    const nextSegs = cloneSegmentsForPayload(segs);
    nextSegs[activeSegIdx].starred = Boolean(nextStarred || cleanTag);
    nextSegs[activeSegIdx].ref_tag = nextSegs[activeSegIdx].starred ? cleanTag : "";
    const patch = { segments: nextSegs };
    if (cleanTag) patch.add_ref_tag = cleanTag;
    return savePatch(patch, false, activeSegIdx);
  }
  return savePatch({
    starred: Boolean(nextStarred || cleanTag),
    ref_tag: Boolean(nextStarred || cleanTag) ? cleanTag : "",
  });
}

function renderEditorMeta(it) {
  const segs = clampActiveSegIdx(it);
  const seg = segs[activeSegIdx];
  const isSplit = segs.length >= 2;

  document.getElementById("clipTitle").textContent = isSplit
    ? `${it.clip_id}  [已拆 ${segs.length} 段 · 共 ${it.effective_duration_sec.toFixed(2)}s]`
    : it.clip_id;
  document.getElementById("ep12Banner").style.display = it.is_ep12 ? "block" : "none";
  const minSub = it.min_subwindow_sim != null ? it.min_subwindow_sim.toFixed(4) : "-";
  const ecapa = it.ecapa_sim != null ? it.ecapa_sim.toFixed(4) : "-";
  const wesp = it.wespeaker_sim != null ? it.wespeaker_sim.toFixed(4) : "-";
  document.getElementById("clipMetrics").innerHTML =
    `<span>划分: <b>${it.split}</b></span>` +
    `<span>等级: <b>${it.tier}</b></span>` +
    `<span>WeSpk: <b>${wesp}</b></span>` +
    `<span>ECAPA: <b>${ecapa}</b></span>` +
    `<span>MinSub: <b>${minSub}</b></span>` +
    `<span>状态: <b>${it.status}</b>${it.reject_reason ? " (" + escapeHtml(it.reject_reason) + ")" : ""}</span>`;

  renderSegmentStrip(it);

  const txLabel = document.getElementById("transcriptLabel");
  const txBox = document.getElementById("transcript");
  if (isSplit) {
    txLabel.textContent = `当前分段 #${activeSegIdx + 1} 台词文本（可留空，导出时自动标记重新转写；失焦自动保存）`;
    txBox.placeholder = `原整段台词参考：${it.orig_text}`;
    txBox.value = seg.text || "";
  } else {
    txLabel.textContent = "台词文本（裁切掉尾字后可直接修改，失焦自动保存）";
    txBox.placeholder = "";
    txBox.value = it.text;
  }

  document.getElementById("noteInput").value = it.note || "";
  const bgmBtn = document.getElementById("btnBgmFlag");
  bgmBtn.className = it.needs_bgm_cleanup ? "bgm-on" : "";
  bgmBtn.innerHTML = (it.needs_bgm_cleanup ? "🔊 已标待去背景声" : "🔊 待去背景声") + ' <span class="kbd">G</span>';

  const notePresetsEl = document.getElementById("notePresets");
  notePresetsEl.innerHTML = "";
  NOTE_PRESETS.forEach((p) => {
    const b = document.createElement("button");
    b.type = "button";
    const active = String(it.note || "").includes(p.text);
    b.className = "chip" + (active ? (p.bgm ? " bgm-on" : " active") : "");
    b.textContent = p.text;
    b.onclick = () => toggleNotePreset(p);
    notePresetsEl.appendChild(b);
  });

  if (it.reject_reason) document.getElementById("rejectReason").value = it.reject_reason;

  const targetStarred = isSplit ? (Boolean(seg.starred) || Boolean(it.starred && !segs.some(s => s.starred))) : Boolean(it.starred);
  const targetTag = isSplit ? (seg.ref_tag || it.ref_tag || "") : (it.ref_tag || "");
  const starBtn = document.getElementById("btnStarRef");
  starBtn.className = targetStarred ? "star-on" : "";
  starBtn.innerHTML = (targetStarred ? (isSplit ? `★ 已收藏段 #${activeSegIdx + 1}` : "★ 已收藏为精选语句") : (isSplit ? `☆ 收藏段 #${activeSegIdx + 1}` : "☆ 收藏为精选语句")) + ' <span class="kbd">F</span>';
  document.getElementById("refTagInput").value = targetTag;

  const chipsEl = document.getElementById("refChips");
  chipsEl.innerHTML = "";
  availableRefTags.forEach((tag) => {
    const b = document.createElement("button");
    b.type = "button";
    const cnt = refTagCounts[tag] || 0;
    b.className = "chip" + (targetStarred && targetTag === tag ? " star-on" : "");
    b.textContent = cnt > 0 ? `${tag} (${cnt})` : tag;
    b.onclick = () => starActiveTarget(true, tag);
    chipsEl.appendChild(b);
  });

  document.getElementById("legacyStyleSection").style.display = singleStyleMode ? "none" : "block";
  if (!singleStyleMode) {
    document.getElementById("styleLabel").textContent = isSplit
      ? `当前分段 #${activeSegIdx + 1} 情感桶（快捷键 1–6）`
      : "情感桶（快捷键 1–6）";

    const activeStyle = isSplit ? seg.style : it.style;
    const styleBar = document.getElementById("styleBar");
    styleBar.innerHTML = "";
    STYLES.forEach((st, idx) => {
      const btn = document.createElement("button");
      btn.className = (activeStyle === st ? "active" : "");
      btn.innerHTML = `${st} <span class="kbd">${idx + 1}</span>`;
      btn.onclick = () => setActiveStyle(st);
      styleBar.appendChild(btn);
    });
  }
  updateTimeLabels();
}

function updateTimeLabels() {
  const it = currentItem();
  if (!it) return;
  const segs = clampActiveSegIdx(it);
  const seg = segs[activeSegIdx];
  const s = seg.start;
  const e = seg.end;
  const segPrefix = segs.length >= 2 ? `[#${activeSegIdx + 1}/${segs.length}] ` : "";
  const totalTxt = segs.length >= 2 ? ` | 总保留: ${it.effective_duration_sec.toFixed(2)}s` : "";
  document.getElementById("timeStartLbl").textContent = `${segPrefix}起点: ${s.toFixed(3)}s`;
  document.getElementById("timeEndLbl").textContent = `终点: ${e.toFixed(3)}s / 原长 ${it.orig_duration_sec.toFixed(3)}s`;
  document.getElementById("timeCursorLbl").textContent =
    `当前: ${cursorSec.toFixed(3)}s | 当前段时长: ${(e - s).toFixed(3)}s${totalTxt}`;
}

function drawWaveform() {
  const canvas = document.getElementById("wave");
  const dpr = window.devicePixelRatio || 1;
  const rect = canvas.getBoundingClientRect();
  const W = Math.max(300, Math.floor(rect.width));
  const H = Math.max(120, Math.floor(rect.height));
  if (canvas.width !== W * dpr || canvas.height !== H * dpr) {
    canvas.width = W * dpr;
    canvas.height = H * dpr;
  }
  const ctx = canvas.getContext("2d");
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  ctx.clearRect(0, 0, W, H);

  // Subtle horizontal grid
  ctx.strokeStyle = "#1a2232";
  ctx.lineWidth = 1;
  for (const frac of [0.25, 0.5, 0.75]) {
    ctx.beginPath();
    ctx.moveTo(0, H * frac);
    ctx.lineTo(W, H * frac);
    ctx.stroke();
  }

  const it = currentItem();
  if (!currentBuffer || !it) return;
  const data = currentBuffer.getChannelData(0);
  const dur = currentBuffer.duration;
  const mid = H / 2;
  const step = Math.max(1, Math.floor(data.length / W));

  // Draw waveform peaks
  ctx.fillStyle = "#5ea1ff";
  for (let x = 0; x < W; x++) {
    const startIdx = Math.floor((x / W) * data.length);
    const endIdx = Math.min(data.length, startIdx + step);
    let minV = 1.0, maxV = -1.0;
    for (let i = startIdx; i < endIdx; i++) {
      const v = data[i];
      if (v < minV) minV = v;
      if (v > maxV) maxV = v;
    }
    const yTop = mid - maxV * (mid * 0.9);
    const yBot = mid - minV * (mid * 0.9);
    ctx.fillRect(x, yTop, 1, Math.max(1, yBot - yTop));
  }

  // Time ticks every 0.5s or 1.0s
  const tickSec = dur > 6 ? 1.0 : 0.5;
  ctx.font = "10.5px ui-monospace, Consolas, monospace";
  for (let t = tickSec; t < dur; t += tickSec) {
    const tx = (t / dur) * W;
    ctx.fillStyle = "rgba(148,163,184,0.18)";
    ctx.fillRect(tx, 0, 1, H);
    ctx.fillStyle = "#94a3b8";
    ctx.fillText(t.toFixed(1) + "s", tx + 3, 12);
  }

  const segs = clampActiveSegIdx(it);

  // Darken only unkept complement gaps so every kept segment shines cleanly
  ctx.fillStyle = "rgba(0, 0, 0, 0.62)";
  let prevX = 0;
  for (const seg of segs) {
    const sx = (seg.start / dur) * W;
    const ex = (seg.end / dur) * W;
    if (sx > prevX) ctx.fillRect(prevX, 0, sx - prevX, H);
    prevX = Math.max(prevX, ex);
  }
  if (prevX < W) ctx.fillRect(prevX, 0, W - prevX, H);

  // Draw inactive kept segments first
  segs.forEach((seg, idx) => {
    const sx = (seg.start / dur) * W;
    const ex = (seg.end / dur) * W;
    if (idx === activeSegIdx) return;
    ctx.fillStyle = "rgba(56, 189, 248, 0.13)";
    ctx.fillRect(sx, 0, Math.max(1, ex - sx), H);
    ctx.strokeStyle = "rgba(56, 189, 248, 0.72)";
    ctx.lineWidth = 1.5;
    ctx.strokeRect(sx + 0.75, 0.75, Math.max(1, ex - sx - 1.5), H - 1.5);
    ctx.fillStyle = "#0ea5e9";
    ctx.fillRect(sx, H - 18, 24, 18);
    ctx.fillStyle = "#082f49";
    ctx.font = "bold 10.5px ui-monospace, Consolas, monospace";
    ctx.fillText(`#${idx + 1}`, sx + 4, H - 5);
  });

  // Draw active segment tint + S/E handles
  const curSeg = segs[activeSegIdx];
  const sx = (curSeg.start / dur) * W;
  const ex = (curSeg.end / dur) * W;
  if (segs.length >= 2) {
    ctx.fillStyle = "rgba(94, 161, 255, 0.09)";
    ctx.fillRect(sx, 0, Math.max(1, ex - sx), H);
    ctx.fillStyle = "#2563eb";
    ctx.fillRect(sx + 14, 0, 26, 16);
    ctx.fillStyle = "#ffffff";
    ctx.font = "bold 10px ui-monospace, Consolas, monospace";
    ctx.fillText(`#${activeSegIdx + 1}`, sx + 19, 12);
  }

  // Start handle (green)
  ctx.fillStyle = "#38c976";
  ctx.fillRect(sx - 1.5, 0, 3, H);
  ctx.fillRect(sx - 1.5, 0, 14, 16);
  ctx.fillStyle = "#052e16";
  ctx.font = "bold 10px sans-serif";
  ctx.fillText("S", sx + 2, 12);

  // End handle (orange)
  ctx.fillStyle = "#f59e0b";
  ctx.fillRect(ex - 1.5, 0, 3, H);
  ctx.fillRect(ex - 12.5, 0, 14, 16);
  ctx.fillStyle = "#451a03";
  ctx.fillText("E", ex - 9, 12);

  // Playhead (red)
  const cx = (Math.max(0, Math.min(dur, cursorSec)) / dur) * W;
  ctx.fillStyle = "#ef4444";
  ctx.fillRect(cx - 1, 0, 2, H);
}

function stopPlayback(updateCursorNow = true, keepQueue = false) {
  if (!keepQueue) {
    playQueue = [];
    if (playQueueTimer) { clearTimeout(playQueueTimer); playQueueTimer = null; }
  }
  if (isPlaying && updateCursorNow && audioCtx) {
    cursorSec = Math.min(playEndAudioTime, playOriginAudioTime + (audioCtx.currentTime - playOriginCtxTime));
  }
  if (activeSource) {
    try { activeSource.onended = null; activeSource.stop(); } catch (_) {}
    try { activeSource.disconnect(); } catch (_) {}
    activeSource = null;
  }
  isPlaying = false;
  if (rafId) { cancelAnimationFrame(rafId); rafId = null; }
  drawWaveform();
  updateTimeLabels();
}

function playRange(startSec, endSec, onFinish = null, keepQueue = false) {
  if (!currentBuffer) return;
  stopPlayback(false, keepQueue);
  const ctx = getCtx();
  const dur = currentBuffer.duration;
  const s = Math.max(0, Math.min(dur - 0.02, startSec));
  const e = Math.max(s + 0.02, Math.min(dur, endSec));
  const src = ctx.createBufferSource();
  src.buffer = currentBuffer;
  src.connect(ctx.destination);
  playOriginCtxTime = ctx.currentTime;
  playOriginAudioTime = s;
  playEndAudioTime = e;
  cursorSec = s;
  isPlaying = true;
  activeSource = src;
  src.onended = () => {
    if (activeSource === src) {
      isPlaying = false;
      cursorSec = playEndAudioTime;
      drawWaveform();
      updateTimeLabels();
      if (onFinish) onFinish();
    }
  };
  src.start(0, s, e - s);
  animatePlayhead();
}

function playAllSegments() {
  const it = currentItem();
  if (!it || !currentBuffer) return;
  const segs = getSegments(it);
  stopPlayback();
  playQueue = segs.map((seg, idx) => ({ idx, start: seg.start, end: seg.end }));
  const nextStep = () => {
    if (!playQueue.length) return;
    const itemNow = currentItem();
    if (!itemNow || itemNow.clip_id !== it.clip_id) { playQueue = []; return; }
    const step = playQueue.shift();
    activeSegIdx = step.idx;
    renderEditorMeta(itemNow);
    playRange(step.start, step.end, () => {
      if (playQueue.length) {
        playQueueTimer = setTimeout(nextStep, 180);
      }
    }, true);
  };
  nextStep();
}

function animatePlayhead() {
  if (!isPlaying) return;
  const ctx = getCtx();
  cursorSec = Math.min(playEndAudioTime, playOriginAudioTime + (ctx.currentTime - playOriginCtxTime));
  drawWaveform();
  updateTimeLabels();
  rafId = requestAnimationFrame(animatePlayhead);
}

// Canvas mouse interaction (drag S/E handles, switch segment, or park playhead)
const waveCanvas = document.getElementById("wave");
function canvasTimeFromEvent(ev) {
  const rect = waveCanvas.getBoundingClientRect();
  const frac = Math.max(0, Math.min(1, (ev.clientX - rect.left) / rect.width));
  return currentBuffer ? frac * currentBuffer.duration : 0;
}

waveCanvas.addEventListener("mousedown", (ev) => {
  const it = currentItem();
  if (!it || !currentBuffer) return;
  const rect = waveCanvas.getBoundingClientRect();
  const x = ev.clientX - rect.left;
  const segs = clampActiveSegIdx(it);
  const curSeg = segs[activeSegIdx];
  const sx = (curSeg.start / currentBuffer.duration) * rect.width;
  const ex = (curSeg.end / currentBuffer.duration) * rect.width;
  if (Math.abs(x - sx) <= 12) {
    dragMode = "start";
  } else if (Math.abs(x - ex) <= 12) {
    dragMode = "end";
  } else {
    stopPlayback(false);
    const t = Number(canvasTimeFromEvent(ev).toFixed(3));
    cursorSec = t;
    // If clicked inside another segment, switch active segment seamlessly
    const hitIdx = segs.findIndex(seg => t >= seg.start && t <= seg.end);
    if (hitIdx >= 0 && hitIdx !== activeSegIdx) {
      activeSegIdx = hitIdx;
      renderEditorMeta(it);
    }
    drawWaveform();
    updateTimeLabels();
  }
});

waveCanvas.addEventListener("dblclick", (ev) => {
  const it = currentItem();
  if (!it || !currentBuffer) return;
  const t = Number(canvasTimeFromEvent(ev).toFixed(3));
  cursorSec = t;
  const e = effectiveEnd(it);
  playRange(t, t < e - 0.05 ? e : currentBuffer.duration);
});

window.addEventListener("mousemove", (ev) => {
  if (!dragMode || !currentBuffer) return;
  const it = currentItem();
  if (!it) return;
  const segs = clampActiveSegIdx(it);
  const curSeg = segs[activeSegIdx];
  const prevEnd = activeSegIdx > 0 ? segs[activeSegIdx - 1].end : 0;
  const nextStart = activeSegIdx + 1 < segs.length ? segs[activeSegIdx + 1].start : currentBuffer.duration;
  const t = canvasTimeFromEvent(ev);
  if (dragMode === "start") {
    const maxS = curSeg.end - MIN_SEG_SEC;
    curSeg.start = Math.max(prevEnd, Math.min(maxS, Number(t.toFixed(3))));
    if (segs.length === 1) it.trim_start = curSeg.start;
  } else if (dragMode === "end") {
    const minE = curSeg.start + MIN_SEG_SEC;
    curSeg.end = Math.min(nextStart, Math.max(minE, Number(t.toFixed(3))));
    if (segs.length === 1) it.trim_end = curSeg.end;
  }
  drawWaveform();
  updateTimeLabels();
});

window.addEventListener("mouseup", async () => {
  if (!dragMode) return;
  const mode = dragMode;
  dragMode = null;
  const it = currentItem();
  if (!it) return;
  const segs = clampActiveSegIdx(it);
  if (segs.length >= 2) {
    await savePatch({ segments: cloneSegmentsForPayload(segs) });
  } else {
    if (mode === "start") await savePatch({ trim_start: segs[0].start });
    if (mode === "end") await savePatch({ trim_end: segs[0].end });
  }
});

async function savePatch(patch, advanceAfter = false, preferredSegIdx = null) {
  const it = currentItem();
  if (!it) return;
  const resp = await fetch(`/api/edit/${encodeURIComponent(it.clip_id)}`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(patch),
  });
  const data = await resp.json();
  if (!resp.ok) {
    toast("保存失败: " + (data.error || resp.statusText));
    return;
  }
  const idx = allItems.findIndex(x => x.clip_id === it.clip_id);
  if (idx >= 0) allItems[idx] = data.item;
  if (preferredSegIdx !== null) activeSegIdx = preferredSegIdx;
  clampActiveSegIdx(data.item);
  renderStats(data.summary);

  const curIdxInFiltered = filteredItems.findIndex(x => x.clip_id === it.clip_id);
  const nextClipId = (advanceAfter && curIdxInFiltered >= 0 && curIdxInFiltered + 1 < filteredItems.length)
    ? filteredItems[curIdxInFiltered + 1].clip_id : null;

  applyFilters(true);
  if (advanceAfter && nextClipId) {
    selectClip(nextClipId);
  } else {
    renderEditorMeta(data.item);
    drawWaveform();
  }
}

function setActiveStyle(st) {
  const it = currentItem();
  if (!it) return;
  const segs = clampActiveSegIdx(it);
  if (segs.length >= 2) {
    const nextSegs = cloneSegmentsForPayload(segs);
    nextSegs[activeSegIdx].style = st;
    savePatch({ segments: nextSegs }, false, activeSegIdx);
  } else {
    savePatch({ style: st });
  }
}

function findLargestGap(segs, dur) {
  let best = null;
  let prev = 0;
  for (const seg of segs) {
    if (seg.start - prev >= MIN_SEG_SEC && (!best || (seg.start - prev) > (best.end - best.start))) {
      best = { start: prev, end: seg.start };
    }
    prev = Math.max(prev, seg.end);
  }
  if (dur - prev >= MIN_SEG_SEC && (!best || (dur - prev) > (best.end - best.start))) {
    best = { start: prev, end: dur };
  }
  return best;
}

function addSegmentAtTime(it, startSec, endSec) {
  const segs = getSegments(it);
  const wasSingle = segs.length === 1;
  const baseSegs = cloneSegmentsForPayload(segs);
  if (wasSingle) {
    // Clear inherited full-clip text when splitting into multiple sub-clips
    baseSegs[0].text = null;
  }
  const newSeg = {
    start: Number(startSec.toFixed(3)),
    end: Number(endSec.toFixed(3)),
    style: it.style,
    text: null,
  };
  baseSegs.push(newSeg);
  baseSegs.sort((a, b) => a.start - b.start);
  const newIdx = baseSegs.findIndex(s => Math.abs(s.start - newSeg.start) < 0.002 && Math.abs(s.end - newSeg.end) < 0.002);
  cursorSec = newSeg.start;
  savePatch({ segments: baseSegs }, false, newIdx >= 0 ? newIdx : baseSegs.length - 1);
  toast(`已新增第 #${(newIdx >= 0 ? newIdx : baseSegs.length - 1) + 1} 段 (${newSeg.start.toFixed(2)}–${newSeg.end.toFixed(2)}s)`);
}

function splitOrAddAtCursor() {
  const it = currentItem();
  if (!it) return;
  const dur = currentBuffer ? currentBuffer.duration : it.orig_duration_sec;
  const segs = clampActiveSegIdx(it);
  const t = Number(cursorSec.toFixed(3));

  // Case 1: Red playhead is inside an existing segment with enough room on both sides -> split it in two!
  const insideIdx = segs.findIndex(s => t >= s.start + MIN_SEG_SEC && t <= s.end - MIN_SEG_SEC);
  if (insideIdx >= 0) {
    const target = segs[insideIdx];
    const wasSingle = segs.length === 1;
    const baseSegs = cloneSegmentsForPayload(segs);
    const leftGap = (t - target.start >= MIN_SEG_SEC + 0.05 && target.end - t >= MIN_SEG_SEC + 0.05) ? 0.03 : 0.0;
    const leftSeg = {
      start: target.start,
      end: Number((t - leftGap).toFixed(3)),
      style: target.style,
      text: wasSingle ? null : baseSegs[insideIdx].text,
    };
    const rightSeg = {
      start: Number((t + leftGap).toFixed(3)),
      end: target.end,
      style: target.style,
      text: null,
    };
    baseSegs.splice(insideIdx, 1, leftSeg, rightSeg);
    cursorSec = rightSeg.start;
    savePatch({ segments: baseSegs }, false, insideIdx + 1);
    toast(`已在 ${t.toFixed(2)}s 拆成两段，当前已切到 #${insideIdx + 2}（可用 [ 跳过中间他人声）`);
    return;
  }

  // Case 2: Red playhead is in an unkept gap -> add a new segment from red playhead to next boundary!
  const isInAnySeg = segs.some(s => t >= s.start && t <= s.end);
  if (!isInAnySeg) {
    let gapStart = 0;
    let gapEnd = dur;
    for (const s of segs) {
      if (s.end <= t) gapStart = Math.max(gapStart, s.end);
      if (s.start >= t) { gapEnd = Math.min(gapEnd, s.start); break; }
    }
    if (gapEnd - t >= MIN_SEG_SEC) {
      addSegmentAtTime(it, t, gapEnd);
      return;
    }
    if (gapEnd - gapStart >= MIN_SEG_SEC) {
      addSegmentAtTime(it, gapStart, gapEnd);
      return;
    }
  }

  // Case 3: Fallback to largest unused gap
  const gap = findLargestGap(segs, dur);
  if (gap) {
    addSegmentAtTime(it, gap.start, gap.end);
    return;
  }
  toast("红线离端点太近（每段需 ≥0.45s），请先把红线移到要拆分的位置或先裁出空白区再按 X", 3600);
}

function addSegmentInGap() {
  const it = currentItem();
  if (!it) return;
  const dur = currentBuffer ? currentBuffer.duration : it.orig_duration_sec;
  const segs = clampActiveSegIdx(it);
  const gap = findLargestGap(segs, dur);
  if (!gap) {
    toast("当前没有 ≥0.45s 的空白区：请先拖动 E 缩回第一段，或把红线移到中间按 X 直接拆分", 3600);
    return;
  }
  addSegmentAtTime(it, gap.start, gap.end);
}

function deleteActiveSegment() {
  const it = currentItem();
  if (!it) return;
  const segs = clampActiveSegIdx(it);
  if (segs.length <= 1) return;
  const nextSegs = cloneSegmentsForPayload(segs);
  nextSegs.splice(activeSegIdx, 1);
  const nextIdx = Math.max(0, activeSegIdx - 1);
  savePatch({ segments: nextSegs }, false, nextIdx);
  toast(nextSegs.length === 1 ? "已恢复为单段模式" : `已删除分段，剩余 ${nextSegs.length} 段`);
}

function stepClip(delta) {
  const idx = filteredItems.findIndex(x => x.clip_id === currentClipId);
  if (idx < 0) return;
  const nextIdx = Math.max(0, Math.min(filteredItems.length - 1, idx + delta));
  if (nextIdx !== idx) selectClip(filteredItems[nextIdx].clip_id);
}

// Button wiring
document.getElementById("btnPrev").onclick = () => stepClip(-1);
document.getElementById("btnNext").onclick = () => stepClip(1);
document.getElementById("btnSplitAtCursor").onclick = splitOrAddAtCursor;
document.getElementById("btnAddSegment").onclick = addSegmentInGap;
document.getElementById("btnDelSegment").onclick = deleteActiveSegment;
document.getElementById("btnPlayAllSegs").onclick = playAllSegments;

document.getElementById("btnPlay").onclick = () => {
  const it = currentItem();
  if (!it) return;
  if (isPlaying) {
    stopPlayback(true);
  } else {
    const s = effectiveStart(it);
    const e = effectiveEnd(it);
    const startFrom = (cursorSec >= s && cursorSec < e - 0.05) ? cursorSec : s;
    playRange(startFrom, e);
  }
};
document.getElementById("btnPlaySel").onclick = () => {
  const it = currentItem();
  if (!it) return;
  playRange(effectiveStart(it), effectiveEnd(it));
};
document.getElementById("btnPlayTail").onclick = () => {
  const it = currentItem();
  if (!it) return;
  const e = effectiveEnd(it);
  playRange(Math.max(effectiveStart(it), e - 1.5), e);
};
document.getElementById("btnPlayHead").onclick = () => {
  const it = currentItem();
  if (!it) return;
  const s = effectiveStart(it);
  playRange(s, Math.min(effectiveEnd(it), s + 1.5));
};
document.getElementById("btnStop").onclick = () => stopPlayback(true);

document.getElementById("btnSetStart").onclick = () => {
  const it = currentItem();
  if (!it) return;
  const segs = clampActiveSegIdx(it);
  const t = Number(cursorSec.toFixed(3));
  if (segs.length >= 2) {
    const prevEnd = activeSegIdx > 0 ? segs[activeSegIdx - 1].end : 0;
    const clamped = Math.max(prevEnd, Math.min(segs[activeSegIdx].end - MIN_SEG_SEC, t));
    const nextSegs = cloneSegmentsForPayload(segs);
    nextSegs[activeSegIdx].start = Number(clamped.toFixed(3));
    savePatch({ segments: nextSegs }, false, activeSegIdx);
    toast(`#${activeSegIdx + 1} 起点已设为 ${clamped.toFixed(3)}s`);
  } else {
    savePatch({ trim_start: t });
    toast(`起点已设为 ${t.toFixed(3)}s`);
  }
};
document.getElementById("btnSetEnd").onclick = () => {
  const it = currentItem();
  if (!it) return;
  const segs = clampActiveSegIdx(it);
  const dur = currentBuffer ? currentBuffer.duration : it.orig_duration_sec;
  const t = Number(cursorSec.toFixed(3));
  if (segs.length >= 2) {
    const nextStart = activeSegIdx + 1 < segs.length ? segs[activeSegIdx + 1].start : dur;
    const clamped = Math.min(nextStart, Math.max(segs[activeSegIdx].start + MIN_SEG_SEC, t));
    const nextSegs = cloneSegmentsForPayload(segs);
    nextSegs[activeSegIdx].end = Number(clamped.toFixed(3));
    savePatch({ segments: nextSegs }, false, activeSegIdx);
    toast(`#${activeSegIdx + 1} 终点已设为 ${clamped.toFixed(3)}s`);
  } else {
    savePatch({ trim_end: t });
    toast(`终点已设为 ${t.toFixed(3)}s`);
  }
};
function cutActiveTail(deltaSec) {
  const it = currentItem();
  if (!it) return;
  const segs = clampActiveSegIdx(it);
  const ne = Number(Math.max(segs[activeSegIdx].start + MIN_SEG_SEC, segs[activeSegIdx].end - deltaSec).toFixed(3));
  if (segs.length >= 2) {
    const nextSegs = cloneSegmentsForPayload(segs);
    nextSegs[activeSegIdx].end = ne;
    savePatch({ segments: nextSegs }, false, activeSegIdx);
  } else {
    savePatch({ trim_end: ne });
  }
}
document.getElementById("btnCutTail200").onclick = () => cutActiveTail(0.2);
document.getElementById("btnCutTail500").onclick = () => cutActiveTail(0.5);
document.getElementById("btnResetTrim").onclick = () => {
  activeSegIdx = 0;
  savePatch({ segments: null, trim_start: null, trim_end: null }, false, 0);
};
document.getElementById("btnKeep").onclick = () => savePatch({ status: "kept" }, true);
document.getElementById("btnKeepBgm").onclick = async () => {
  await savePatch({ status: "kept", needs_bgm_cleanup: true }, true);
  toast("✓🔊 已保留并标为「待去背景声」", 1800);
};
document.getElementById("btnBgmFlag").onclick = async () => {
  const it = currentItem();
  if (!it) return;
  const nextBgm = !it.needs_bgm_cleanup;
  await savePatch({ needs_bgm_cleanup: nextBgm });
  toast(nextBgm ? "🔊 已标为「待去背景声」（后续可集中去噪）" : "已取消「待去背景声」标记", 2000);
};
document.getElementById("btnReject").onclick = () => savePatch({
  status: "rejected",
  reject_reason: document.getElementById("rejectReason").value,
}, true);

document.getElementById("transcript").addEventListener("blur", (e) => {
  const it = currentItem();
  if (!it) return;
  const segs = clampActiveSegIdx(it);
  if (segs.length >= 2) {
    const nextSegs = cloneSegmentsForPayload(segs);
    nextSegs[activeSegIdx].text = e.target.value.trim() || null;
    savePatch({ segments: nextSegs }, false, activeSegIdx);
  } else {
    savePatch({ text: e.target.value });
  }
});
document.querySelectorAll(".punct-btn").forEach((btn) => {
  btn.onclick = () => {
    const p = btn.dataset.p || "";
    const box = document.getElementById("transcript");
    const pos = box.selectionStart != null ? box.selectionStart : box.value.length;
    const end = box.selectionEnd != null ? box.selectionEnd : pos;
    box.value = box.value.slice(0, pos) + p + box.value.slice(end);
    box.focus();
    box.setSelectionRange(pos + p.length, pos + p.length);
  };
});
document.getElementById("btnStarRef").onclick = async () => {
  const it = currentItem();
  if (!it) return;
  const segs = clampActiveSegIdx(it);
  const isSplit = segs.length >= 2;
  const targetStar = isSplit ? (Boolean(segs[activeSegIdx].starred) || Boolean(it.starred && !segs.some(s => s.starred))) : Boolean(it.starred);
  const targetTag = isSplit ? (segs[activeSegIdx].ref_tag || it.ref_tag || "") : (it.ref_tag || "");
  const nextStar = !targetStar;
  await starActiveTarget(nextStar, nextStar ? targetTag : "");
  const totalStars = allItems.reduce((acc, x) => acc + (x.status !== "rejected" ? (x.starred_anchor_count || (x.starred ? 1 : 0)) : 0), 0);
  toast(nextStar ? `★ 已加入精选语句（当前共 ${totalStars} 条，无上限）` : `已取消本条收藏（当前共 ${totalStars} 条）`);
};
async function submitRefTagFromInput() {
  const inputEl = document.getElementById("refTagInput");
  const val = inputEl.value.trim();
  const it = currentItem();
  if (!it) return;
  if (!val) {
    await starActiveTarget(true, "");
    toast("★ 已收藏为精选语句（无标签）");
    return;
  }
  await starActiveTarget(true, val);
  const totalStars = allItems.reduce((acc, x) => acc + (x.status !== "rejected" ? (x.starred_anchor_count || (x.starred ? 1 : 0)) : 0), 0);
  toast(`★ 已添加标签「${val}」并收藏（当前共 ${totalStars} 条 / ${availableRefTags.length} 个可用标签）`);
}
document.getElementById("btnAddRefTag").onclick = submitRefTagFromInput;
document.getElementById("refTagInput").addEventListener("keydown", (e) => {
  if (e.key === "Enter") {
    e.preventDefault();
    submitRefTagFromInput();
  }
});
document.getElementById("refTagInput").addEventListener("blur", (e) => {
  const val = e.target.value.trim();
  const it = currentItem();
  if (!it) return;
  const segs = clampActiveSegIdx(it);
  const curTag = segs.length >= 2 ? (segs[activeSegIdx].ref_tag || "") : (it.ref_tag || "");
  const curStar = segs.length >= 2 ? Boolean(segs[activeSegIdx].starred) : Boolean(it.starred);
  if (val !== curTag) {
    starActiveTarget(val ? true : curStar, val);
  }
});
document.getElementById("btnFilterStarred").onclick = () => {
  const sf = document.getElementById("statusFilter");
  sf.value = (sf.value === "starred") ? "all" : "starred";
  applyFilters(true);
};
document.getElementById("noteInput").addEventListener("keydown", (e) => {
  if (e.key === "Enter") {
    e.preventDefault();
    e.target.blur();
    toast("备注已保存", 1600);
  }
});
document.getElementById("noteInput").addEventListener("blur", (e) => savePatch({ note: e.target.value }));

for (const id of ["searchInput", "statusFilter", "styleFilter", "splitFilter", "sortSelect"]) {
  document.getElementById(id).addEventListener("input", () => applyFilters(true));
  document.getElementById(id).addEventListener("change", () => applyFilters(true));
}

document.getElementById("btnExport").onclick = async () => {
  const btn = document.getElementById("btnExport");
  btn.disabled = true;
  btn.textContent = "正在导出...";
  try {
    const resp = await fetch("/api/export", { method: "POST", headers: { "Content-Type": "application/json" }, body: "{}" });
    const data = await resp.json();
    if (!resp.ok) throw new Error(data.error || resp.statusText);
    const splitSummary = data.counts.manual_split_parents
      ? `，拆分 ${data.counts.manual_split_parents}→${data.counts.manual_split_clips} 条`
      : "";
    const bgmSummary = data.counts.needs_bgm_cleanup
      ? `，待去背景声 ${data.counts.needs_bgm_cleanup} 条`
      : "";
    const starSummary = data.counts.reference_anchors
      ? `，★精选 ${data.counts.reference_anchors} 条`
      : "";
    toast(`导出完成！共 ${data.counts.train + data.counts.val} 条训练/验证 (${data.total_train_val_minutes} min)，裁切 ${data.counts.manual_trimmed} 条${splitSummary}${bgmSummary}${starSummary}，剔除 ${data.counts.manual_rejected} 条 -> ${data.output_dir}`, 6500);
  } catch (err) {
    toast("导出失败: " + err, 5000);
  } finally {
    btn.disabled = false;
    btn.textContent = "导出精修数据集";
  }
};

// Keyboard shortcuts (disabled while typing inside input/textarea)
window.addEventListener("keydown", (ev) => {
  const tag = (ev.target && ev.target.tagName || "").toLowerCase();
  if (tag === "input" || tag === "textarea" || tag === "select") return;
  const k = ev.key;
  if (k === " ") { ev.preventDefault(); document.getElementById("btnPlay").click(); }
  else if (k === "s" || k === "S") { ev.preventDefault(); document.getElementById("btnPlaySel").click(); }
  else if (k === "t" || k === "T") { ev.preventDefault(); document.getElementById("btnPlayTail").click(); }
  else if (k === "h" || k === "H") { ev.preventDefault(); document.getElementById("btnPlayHead").click(); }
  else if (k === "x" || k === "X") { ev.preventDefault(); splitOrAddAtCursor(); }
  else if (k === "p" || k === "P") { ev.preventDefault(); playAllSegments(); }
  else if (k === "q" || k === "Q") {
    ev.preventDefault();
    const it = currentItem();
    if (!it) return;
    const segs = getSegments(it);
    if (segs.length >= 2) selectSegment((activeSegIdx + 1) % segs.length);
  }
  else if (k === "Escape") { stopPlayback(true); }
  else if (k === "ArrowLeft" || k === "ArrowRight") {
    ev.preventDefault();
    if (!currentBuffer) return;
    stopPlayback(true);
    const delta = (ev.shiftKey ? 0.25 : 0.05) * (k === "ArrowLeft" ? -1 : 1);
    cursorSec = Math.max(0, Math.min(currentBuffer.duration, Number((cursorSec + delta).toFixed(3))));
    drawWaveform();
    updateTimeLabels();
  }
  else if (k === "[") { document.getElementById("btnSetStart").click(); }
  else if (k === "]") { document.getElementById("btnSetEnd").click(); }
  else if (k === "-") { document.getElementById("btnCutTail200").click(); }
  else if (k === "u" || k === "U") { document.getElementById("btnResetTrim").click(); }
  else if (k === "a" || k === "A") { document.getElementById("btnKeep").click(); }
  else if (k === "b" || k === "B") { ev.preventDefault(); document.getElementById("btnKeepBgm").click(); }
  else if (k === "g" || k === "G") { ev.preventDefault(); document.getElementById("btnBgmFlag").click(); }
  else if (k === "d" || k === "D") { document.getElementById("btnReject").click(); }
  else if (k === "f" || k === "F") { ev.preventDefault(); document.getElementById("btnStarRef").click(); }
  else if (k === "ArrowUp") { ev.preventDefault(); stepClip(-1); }
  else if (k === "ArrowDown") { ev.preventDefault(); stepClip(1); }
  else if (!singleStyleMode && k >= "1" && k <= "6") {
    const st = STYLES[Number(k) - 1];
    if (st) setActiveStyle(st);
  }
});

window.addEventListener("resize", drawWaveform);

async function init() {
  const resp = await fetch("/api/items");
  const data = await resp.json();
  singleStyleMode = Boolean(data.single_style);
  if (singleStyleMode) {
    const sf = document.getElementById("styleFilter");
    if (sf) sf.style.display = "none";
  }
  allItems = data.items;
  renderStats(data);
  applyFilters(false);
}
init();
</script>
</body>
</html>
"""


def create_workbench_server(
    store: CurationStore,
    *,
    host: str = "127.0.0.1",
    port: int = 8765,
) -> ThreadingHTTPServer:
    """Create a local ThreadingHTTPServer serving the curation workbench API & UI."""

    class Handler(BaseHTTPRequestHandler):
        def log_message(self, format: str, *args: Any) -> None:  # noqa: A002
            return

        def _send_json(self, payload: dict[str, Any], status: int = HTTPStatus.OK) -> None:
            raw = json.dumps(payload, ensure_ascii=False).encode("utf-8")
            self.send_response(status)
            self.send_header("Content-Type", "application/json; charset=utf-8")
            self.send_header("Content-Length", str(len(raw)))
            self.send_header("Cache-Control", "no-store")
            self.end_headers()
            self.wfile.write(raw)

        def _read_json_body(self) -> dict[str, Any]:
            length = int(self.headers.get("Content-Length", "0"))
            if length <= 0:
                return {}
            body = self.rfile.read(length).decode("utf-8")
            return json.loads(body) if body.strip() else {}

        def do_GET(self) -> None:  # noqa: N802
            parsed = urllib.parse.urlparse(self.path)
            path = parsed.path

            if path in {"/", "/index.html"}:
                raw = WORKBENCH_HTML.encode("utf-8")
                self.send_response(HTTPStatus.OK)
                self.send_header("Content-Type", "text/html; charset=utf-8")
                self.send_header("Content-Length", str(len(raw)))
                self.end_headers()
                self.wfile.write(raw)
                return

            if path == "/api/items":
                self._send_json(store.list_items_and_stats())
                return

            if path.startswith("/api/audio/"):
                clip_id = urllib.parse.unquote(path[len("/api/audio/") :])
                try:
                    wav_path = store.resolve_wav_path(clip_id)
                except (KeyError, FileNotFoundError) as exc:
                    self._send_json({"error": str(exc)}, status=HTTPStatus.NOT_FOUND)
                    return
                raw = wav_path.read_bytes()
                self.send_response(HTTPStatus.OK)
                self.send_header("Content-Type", "audio/wav")
                self.send_header("Content-Length", str(len(raw)))
                self.send_header("Cache-Control", "public, max-age=3600")
                self.end_headers()
                self.wfile.write(raw)
                return

            self._send_json({"error": f"Not found: {path}"}, status=HTTPStatus.NOT_FOUND)

        def do_POST(self) -> None:  # noqa: N802
            parsed = urllib.parse.urlparse(self.path)
            path = parsed.path

            if path.startswith("/api/edit/"):
                clip_id = urllib.parse.unquote(path[len("/api/edit/") :])
                try:
                    patch = self._read_json_body()
                    res = store.update_edit(clip_id, patch)
                    self._send_json(res)
                except (KeyError, ValueError, json.JSONDecodeError) as exc:
                    self._send_json({"error": str(exc)}, status=HTTPStatus.BAD_REQUEST)
                return

            if path == "/api/ref_tags":
                try:
                    body = self._read_json_body()
                    res = store.add_custom_ref_tag(str(body.get("tag", "")))
                    self._send_json(res)
                except (ValueError, json.JSONDecodeError) as exc:
                    self._send_json({"error": str(exc)}, status=HTTPStatus.BAD_REQUEST)
                return

            if path == "/api/export":
                try:
                    body = self._read_json_body()
                    include_unreviewed = bool(body.get("include_unreviewed", True))
                    res = store.export_curated_bundle(include_unreviewed=include_unreviewed)
                    self._send_json(res)
                except Exception as exc:
                    self._send_json({"error": str(exc)}, status=HTTPStatus.BAD_REQUEST)
                return

            self._send_json({"error": f"Not found: {path}"}, status=HTTPStatus.NOT_FOUND)

    return ThreadingHTTPServer((host, port), Handler)


def _build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description="Local interactive SBV2-RP v4 curation workbench")
    parser.add_argument("--bundle-dir", type=Path, required=True, help="Source clean bundle directory")
    parser.add_argument("--output-dir", type=Path, default=None, help="Exported curated bundle directory")
    parser.add_argument("--host", type=str, default="127.0.0.1")
    parser.add_argument("--port", type=int, default=8765)
    parser.add_argument(
        "--pre-reject",
        type=str,
        default="",
        help="Optional comma-separated clip_id:reason seeds (only applied if clip has no edit yet)",
    )
    parser.add_argument(
        "--pre-note",
        type=str,
        default="",
        help="Optional comma-separated clip_id:note seeds (only applied if clip has no edit yet)",
    )
    parser.add_argument(
        "--single-style",
        action="store_true",
        help="Disable coarse emotion bucketing (export single Neutral bucket + L2 starred reference_anchors.json)",
    )
    parser.add_argument(
        "--preserve-dynamics",
        action="store_true",
        help="Attenuate only peaks above -1.0 dBFS without boosting quiet whispers on export",
    )
    return parser


def main(argv: list[str] | None = None) -> int:
    args = _build_parser().parse_args(argv)
    store = CurationStore(
        args.bundle_dir,
        output_dir=args.output_dir,
        single_style=bool(args.single_style),
        preserve_dynamics=bool(args.preserve_dynamics),
    )

    reject_map: dict[str, str] = {}
    if args.pre_reject:
        for item in args.pre_reject.split(","):
            if ":" in item:
                cid, reason = item.split(":", 1)
                reject_map[cid.strip()] = reason.strip()
            elif item.strip():
                reject_map[item.strip()] = "other_speaker"

    note_map: dict[str, str] = {}
    if args.pre_note:
        for item in args.pre_note.split(","):
            if ":" in item:
                cid, note = item.split(":", 1)
                note_map[cid.strip()] = note.strip()

    seeded = store.seed_initial_edits(reject_ids=reject_map, notes=note_map)
    server = create_workbench_server(store, host=args.host, port=args.port)
    url = f"http://{args.host}:{args.port}/"
    print(
        f"SBV2 v4 Curation Workbench ready at {url}\n"
        f"  Source bundle : {store.bundle_dir}\n"
        f"  Edits file    : {store.edits_path}\n"
        f"  Export target : {store.output_dir}\n"
        f"  Seeded entries: {seeded}",
        flush=True,
    )
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass
    finally:
        server.server_close()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
