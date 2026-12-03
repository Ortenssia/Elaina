"""Self-contained HTML listening sheets for separation acceptance and bucket/quarantine review."""

from __future__ import annotations

import html
import os
from collections import defaultdict
from pathlib import Path
from typing import Any

from .separation import SeparationWindowReport


def _rel_audio_src(html_dir: Path, target_path: str | Path) -> str:
    target = Path(target_path)
    try:
        rel = os.path.relpath(target.resolve(), html_dir.resolve())
        return Path(rel).as_posix()
    except ValueError:
        return target.as_posix()


def render_acceptance_review_html(
    reports: list[SeparationWindowReport],
    output_html: Path,
) -> Path:
    """Generate Gate 1 HTML page comparing source / vocals / vocals+dereverb / residual."""
    output_html.parent.mkdir(parents=True, exist_ok=True)
    cards: list[str] = []
    for rep in reports:
        src_url = _rel_audio_src(output_html.parent, rep.source_wav)
        voc_url = _rel_audio_src(output_html.parent, rep.vocals_wav)
        res_url = _rel_audio_src(output_html.parent, rep.residual_wav)
        drv_block = ""
        if rep.dereverb_wav:
            drv_url = _rel_audio_src(output_html.parent, rep.dereverb_wav)
            drv_block = f"""
            <div class="stem">
              <div class="label">Vocals + De-Reverb (HF retention: {rep.dereverb_high_band_retention})</div>
              <audio controls preload="none" src="{html.escape(drv_url)}"></audio>
            </div>"""

        cards.append(
            f"""
        <section class="card">
          <h2>{html.escape(rep.window_id)} <span class="badge">{html.escape(rep.source_kind)}</span></h2>
          <p class="meta">
            Recommendation: <strong>{html.escape(rep.recommendation)}</strong> |
            Source RMS: {rep.source_rms_dbfs} dBFS |
            Vocals RMS: {rep.vocals_rms_dbfs} dBFS |
            Residual Ratio: {rep.residual_energy_ratio} |
            HF Retention: {rep.high_band_retention} |
            Clipping: {rep.vocals_clipping_ratio}
          </p>
          <div class="grid">
            <div class="stem">
              <div class="label">Original Source</div>
              <audio controls preload="none" src="{html.escape(src_url)}"></audio>
            </div>
            <div class="stem">
              <div class="label">BS-RoFormer Vocals</div>
              <audio controls preload="none" src="{html.escape(voc_url)}"></audio>
            </div>
            {drv_block}
            <div class="stem">
              <div class="label">Removed Residual (check no voice leakage)</div>
              <audio controls preload="none" src="{html.escape(res_url)}"></audio>
            </div>
          </div>
        </section>"""
        )

    doc = f"""<!DOCTYPE html>
<html lang="zh-CN">
<head>
  <meta charset="utf-8" />
  <title>Elaina SBV2 v4 Gate 1: Separation &amp; De-Reverb Acceptance</title>
  <style>
    body {{ font-family: system-ui, -apple-system, sans-serif; margin: 24px; background: #0f1117; color: #e8ecf1; }}
    h1 {{ font-size: 1.4rem; margin-bottom: 8px; }}
    .hint {{ color: #a7b1c2; margin-bottom: 20px; }}
    .card {{ background: #181c26; border: 1px solid #2b3245; border-radius: 10px; padding: 16px; margin-bottom: 18px; }}
    .badge {{ font-size: 0.78rem; background: #2c3e66; padding: 2px 8px; border-radius: 999px; vertical-align: middle; }}
    .meta {{ font-size: 0.88rem; color: #b8c2d6; }}
    .grid {{ display: grid; grid-template-columns: repeat(auto-fit, minmax(260px, 1fr)); gap: 12px; }}
    .stem {{ background: #121620; padding: 10px; border-radius: 8px; }}
    .label {{ font-size: 0.85rem; margin-bottom: 6px; color: #d5def0; }}
    audio {{ width: 100%; }}
  </style>
</head>
<body>
  <h1>Gate 1: BS-RoFormer Separation &amp; De-Reverb Listening Acceptance</h1>
  <p class="hint">Check breath, fricatives (s/sh/ch), and whispers on Vocals vs Vocals+De-Reverb, and verify no Elaina speech leaked into Residual before running full corpus.</p>
  {"".join(cards)}
</body>
</html>
"""
    output_html.write_text(doc, encoding="utf-8")
    return output_html


def render_bucket_and_quarantine_html(
    *,
    accepted_records: list[dict[str, Any]],
    quarantine_records: list[dict[str, Any]],
    output_html: Path,
    top_n_per_bucket: int = 20,
    max_quarantine_samples: int = 40,
) -> Path:
    """Generate Gate 2 HTML review sheet: Top-N clips per emotion bucket + quarantine audit."""
    output_html.parent.mkdir(parents=True, exist_ok=True)
    by_style: dict[str, list[dict[str, Any]]] = defaultdict(list)
    for row in accepted_records:
        by_style[str(row["style"])].append(row)

    sections: list[str] = []
    for style in sorted(by_style.keys(), key=lambda s: (s != "Neutral", s)):
        items = sorted(
            by_style[style],
            key=lambda r: (
                -float(r.get("emotion_confidence", 0.0)),
                -float(r.get("wespeaker_sim", 0.0)),
            ),
        )[:top_n_per_bucket]
        total_sec = sum(float(r.get("duration_sec", 0.0)) for r in by_style[style])
        rows_html = []
        for row in items:
            wav_ref = row.get("bundle_wav_abs") or row.get("wav_path", "")
            audio_src = _rel_audio_src(output_html.parent, wav_ref) if wav_ref else ""
            rows_html.append(
                f"""
            <tr>
              <td><code>{html.escape(str(row.get("clip_id", "")))}</code><br/>
                  <span class="sub">{html.escape(str(row.get("tier", "")))} · {row.get("duration_sec", 0)}s</span></td>
              <td><audio controls preload="none" src="{html.escape(audio_src)}"></audio></td>
              <td>{html.escape(str(row.get("text", "")))}</td>
              <td class="num">WeSpk: {row.get("wespeaker_sim", 0):.3f}<br/>
                  MinSub: {row.get("min_subwindow_sim") if row.get("min_subwindow_sim") is not None else "-"}<br/>
                  Emo: {row.get("emotion_confidence", 0):.2f} ({html.escape(str(row.get("emotion_reason", "")))})</td>
            </tr>"""
            )
        sections.append(
            f"""
        <section class="card">
          <h2>Bucket: {html.escape(style)} <span class="badge">{len(by_style[style])} clips · {total_sec/60.0:.1f} min</span></h2>
          <table>
            <thead><tr><th>Clip</th><th>Audio</th><th>Transcript</th><th>Scores</th></tr></thead>
            <tbody>{"".join(rows_html)}</tbody>
          </table>
        </section>"""
        )

    # Quarantine & borderline speaker audit
    q_items = sorted(
        quarantine_records,
        key=lambda r: -float(r.get("wespeaker_sim", 0.0)),
    )[:max_quarantine_samples]
    q_rows = []
    for row in q_items:
        wav_ref = row.get("wav_path", "")
        audio_src = _rel_audio_src(output_html.parent, wav_ref) if wav_ref else ""
        reasons = ", ".join(row.get("purify_reasons", ()))
        q_rows.append(
            f"""
        <tr>
          <td><code>{html.escape(str(row.get("clip_id", "")))}</code></td>
          <td><audio controls preload="none" src="{html.escape(audio_src)}"></audio></td>
          <td>{html.escape(str(row.get("text", "")))}</td>
          <td>WeSpk: {row.get("wespeaker_sim", 0):.3f}<br/><span class="warn">{html.escape(reasons)}</span></td>
        </tr>"""
        )

    sections.append(
        f"""
      <section class="card">
        <h2>Quarantine / Borderline Audit <span class="badge">{len(quarantine_records)} total (showing top {len(q_items)})</span></h2>
        <table>
          <thead><tr><th>Clip</th><th>Audio</th><th>Transcript</th><th>Quarantine Reasons</th></tr></thead>
          <tbody>{"".join(q_rows)}</tbody>
        </table>
      </section>"""
    )

    doc = f"""<!DOCTYPE html>
<html lang="zh-CN">
<head>
  <meta charset="utf-8" />
  <title>Elaina SBV2 v4 Gate 2: Emotion Buckets &amp; Speaker Quarantine Review</title>
  <style>
    body {{ font-family: system-ui, -apple-system, sans-serif; margin: 24px; background: #0f1117; color: #e8ecf1; }}
    h1 {{ font-size: 1.4rem; margin-bottom: 8px; }}
    .hint {{ color: #a7b1c2; margin-bottom: 20px; }}
    .card {{ background: #181c26; border: 1px solid #2b3245; border-radius: 10px; padding: 16px; margin-bottom: 20px; }}
    .badge {{ font-size: 0.8rem; background: #2c3e66; padding: 2px 8px; border-radius: 999px; }}
    table {{ width: 100%; border-collapse: collapse; margin-top: 10px; font-size: 0.88rem; }}
    th, td {{ border-bottom: 1px solid #252c3d; padding: 8px; text-align: left; vertical-align: middle; }}
    th {{ color: #9fb0d0; }}
    .sub {{ color: #94a3b8; font-size: 0.8rem; }}
    .warn {{ color: #fbbf24; font-size: 0.8rem; }}
    .num {{ white-space: nowrap; font-size: 0.82rem; color: #c7d2fe; }}
    audio {{ width: 240px; height: 32px; }}
  </style>
</head>
<body>
  <h1>Gate 2: Top-{top_n_per_bucket} Per Emotion Bucket &amp; Speaker Quarantine Audit</h1>
  <p class="hint">Verify (1) zero non-Elaina voices leaked into any style bucket, (2) emotion labels match delivery, and (3) quarantine thresholds are calibrated before uploading to HF.</p>
  {"".join(sections)}
</body>
</html>
"""
    output_html.write_text(doc, encoding="utf-8")
    return output_html
