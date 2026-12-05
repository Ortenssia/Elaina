"""Unit tests for the local SBV2-RP v4 interactive dataset curation workbench."""

from __future__ import annotations

import json
import math
import tempfile
import threading
import unittest
import urllib.request
from pathlib import Path

import numpy as np
import soundfile as sf
from Tool.voice.sbv2_v4.workbench import (
    CurationStore,
    create_workbench_server,
    trim_and_condition_wav,
)


def _write_tone(
    path: Path,
    *,
    duration_sec: float = 2.4,
    freq_hz: float = 330.0,
    sr: int = 44100,
    amplitude: float = 0.3,
) -> Path:
    path.parent.mkdir(parents=True, exist_ok=True)
    t = np.arange(int(round(duration_sec * sr)), dtype=np.float32) / float(sr)
    wav = (amplitude * np.sin(2.0 * math.pi * freq_hz * t)).astype(np.float32)
    sf.write(str(path), wav, sr, subtype="PCM_16")
    return path


def _make_synthetic_bundle(root: Path) -> Path:
    bundle = root / "bundle_src"
    rows = []
    specs = [
        ("clip_train_1", "train", "Neutral", "そう、私です。", 2.4, 0.78, 0.72),
        ("clip_train_2", "train", "Happy", "ふふ、楽しいですね。", 2.6, 0.63, 0.46),
        ("clip_val_1", "val", "Neutral", "検証用の台詞です。", 2.0, 0.81, 0.79),
        ("clip_eval_1", "eval_30", "Neutral", "評価用の固定台詞です。", 2.2, 0.85, 0.82),
    ]
    for idx, (cid, split, style, text, dur, wesp, min_sub) in enumerate(specs):
        rel = f"wavs/{style}/{cid}.wav"
        wav_p = _write_tone(bundle / rel, duration_sec=dur, freq_hz=260.0 + idx * 30.0)
        vec = np.zeros(256, dtype=np.float32)
        vec[idx % 3] = 1.0
        np.save(f"{wav_p}.npy", vec)
        rows.append(
            {
                "clip_id": cid,
                "split": split,
                "source_kind": "anime",
                "episode_id": "ep01",
                "tier": "gold" if wesp >= 0.68 else "silver",
                "style": style,
                "text": text,
                "duration_sec": dur,
                "bundle_wav": rel,
                "wespeaker_sim": wesp,
                "ecapa_sim": 0.70,
                "min_subwindow_sim": min_sub,
            }
        )

    with (bundle / "metadata.jsonl").open("w", encoding="utf-8") as fh:
        for r in rows:
            fh.write(json.dumps(r, ensure_ascii=False) + "\n")
    (bundle / "quarantine.jsonl").write_text("", encoding="utf-8")
    (bundle / "rejected_summary.json").write_text(json.dumps({"non_target_speaker": 5}), encoding="utf-8")
    (bundle / "dataset_manifest.json").write_text(
        json.dumps({"schema_version": 1, "speaker": "Elaina", "sample_rate": 44100}),
        encoding="utf-8",
    )
    return bundle


class WorkbenchTests(unittest.TestCase):
    def test_trim_and_condition_applies_edge_fades_and_rejects_short_slices(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            src = _write_tone(root / "src.wav", duration_sec=2.5)
            dst = root / "trimmed.wav"

            meta = trim_and_condition_wav(
                src,
                dst,
                trim_start_sec=0.2,
                trim_end_sec=1.7,
                edge_fade_ms=10.0,
            )
            self.assertTrue(meta["trimmed"])
            self.assertAlmostEqual(1.5, meta["duration_sec"], places=2)
            audio, sr = sf.read(str(dst), dtype="float32")
            self.assertEqual(44100, sr)
            # First and last sample must be faded smoothly near zero (no click)
            self.assertLess(abs(float(audio[0])), 0.01)
            self.assertLess(abs(float(audio[-1])), 0.01)

            with self.assertRaises(ValueError):
                trim_and_condition_wav(src, root / "too_short.wav", trim_start_sec=1.0, trim_end_sec=1.2)

    def test_store_edits_export_and_http_roundtrip(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            bundle = _make_synthetic_bundle(root)
            out_dir = root / "bundle_v3"
            store = CurationStore(bundle, output_dir=out_dir)

            seeded = store.seed_initial_edits(
                reject_ids={"clip_train_2": "other_speaker"},
                notes={"clip_train_1": "check tail"},
            )
            self.assertEqual(2, seeded)

            # Start real local HTTP server on ephemeral port 0
            server = create_workbench_server(store, host="127.0.0.1", port=0)
            port = server.server_address[1]
            thread = threading.Thread(target=server.serve_forever, daemon=True)
            thread.start()
            try:
                base = f"http://127.0.0.1:{port}"
                html_body = urllib.request.urlopen(f"{base}/").read().decode("utf-8")
                self.assertIn("Elaina SBV2 v4 精修工作台", html_body)

                items_resp = json.loads(urllib.request.urlopen(f"{base}/api/items").read().decode("utf-8"))
                self.assertEqual(4, items_resp["counts"]["total"])
                self.assertEqual(1, items_resp["counts"]["rejected"])

                # Fetch raw WAV bytes
                wav_bytes = urllib.request.urlopen(f"{base}/api/audio/clip_train_1").read()
                self.assertTrue(wav_bytes.startswith(b"RIFF"))

                # Trim tail of clip_train_1 + change style + update text + mark kept
                req = urllib.request.Request(
                    f"{base}/api/edit/clip_train_1",
                    data=json.dumps(
                        {
                            "status": "kept",
                            "trim_start": 0.1,
                            "trim_end": 1.6,
                            "style": "Angry",
                            "text": "そう、私です！",
                        }
                    ).encode("utf-8"),
                    headers={"Content-Type": "application/json"},
                    method="POST",
                )
                edit_resp = json.loads(urllib.request.urlopen(req).read().decode("utf-8"))
                self.assertTrue(edit_resp["item"]["is_trimmed"])
                self.assertEqual("Angry", edit_resp["item"]["style"])
                self.assertEqual("kept", edit_resp["item"]["status"])

                # Export curated v3 bundle
                exp_req = urllib.request.Request(
                    f"{base}/api/export",
                    data=b"{}",
                    headers={"Content-Type": "application/json"},
                    method="POST",
                )
                exp_resp = json.loads(urllib.request.urlopen(exp_req).read().decode("utf-8"))
                self.assertEqual(1, exp_resp["counts"]["train"])
                self.assertEqual(1, exp_resp["counts"]["val"])
                self.assertEqual(1, exp_resp["counts"]["eval_30"])
                self.assertEqual(1, exp_resp["counts"]["manual_rejected"])
                self.assertEqual(1, exp_resp["counts"]["manual_trimmed"])
                self.assertEqual({"Neutral": 0, "Angry": 1}, exp_resp["style2id"])

                # Verify exported WAV is actually 1.5s trimmed and style_vectors.npy has shape (2, 256)
                exported_wav = out_dir / "wavs" / "Angry" / "clip_train_1.wav"
                self.assertTrue(exported_wav.is_file())
                self.assertAlmostEqual(1.5, sf.info(str(exported_wav)).duration, places=2)
                self.assertEqual((2, 256), np.load(out_dir / "style_vectors.npy").shape)
                self.assertIn("そう、私です！", (out_dir / "train.list").read_text(encoding="utf-8"))

                # Verify rejected clip was appended to quarantine.jsonl
                q_lines = [
                    json.loads(line)
                    for line in (out_dir / "quarantine.jsonl").read_text(encoding="utf-8").splitlines()
                    if line.strip()
                ]
                self.assertEqual(1, len(q_lines))
                self.assertEqual("clip_train_2", q_lines[0]["clip_id"])
            finally:
                server.shutdown()
                server.server_close()

    def test_multi_segment_split_elaina_other_elaina_export_and_collapse(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            bundle = _make_synthetic_bundle(root)
            # Replace clip_train_1 with a 6.0s clip simulating Elaina(0.1-2.0) - Other(2.0-3.5) - Elaina(3.6-5.6)
            wav_p = _write_tone(bundle / "wavs" / "Neutral" / "clip_train_1.wav", duration_sec=6.0)
            rows = [
                json.loads(line)
                for line in (bundle / "metadata.jsonl").read_text(encoding="utf-8").splitlines()
                if line.strip()
            ]
            for row in rows:
                if row["clip_id"] == "clip_train_1":
                    row["duration_sec"] = 6.0
            (bundle / "metadata.jsonl").write_text(
                "\n".join(json.dumps(r, ensure_ascii=False) for r in rows) + "\n",
                encoding="utf-8",
            )
            self.assertAlmostEqual(6.0, sf.info(str(wav_p)).duration, places=2)

            out_dir = root / "bundle_split"
            store = CurationStore(bundle, output_dir=out_dir)

            # Overlapping segments must be rejected
            with self.assertRaises(ValueError):
                store.update_edit(
                    "clip_train_1",
                    {
                        "segments": [
                            {"start": 0.1, "end": 2.5, "style": "Neutral", "text": None},
                            {"start": 2.0, "end": 4.5, "style": "Happy", "text": None},
                        ]
                    },
                )

            # Valid two-segment split (Elaina - Other - Elaina) with mixed custom & auto text
            res = store.update_edit(
                "clip_train_1",
                {
                    "status": "kept",
                    "segments": [
                        {"start": 3.6, "end": 5.6, "style": "Happy", "text": None},
                        {"start": 0.1, "end": 2.0, "style": "Neutral", "text": "前半の台詞です。"},
                    ],
                },
            )
            item = res["item"]
            self.assertTrue(item["is_split"])
            self.assertEqual(2, item["split_count"])
            self.assertAlmostEqual(3.9, item["effective_duration_sec"], places=2)
            # Must be sorted chronologically regardless of input order
            self.assertAlmostEqual(0.1, item["segments"][0]["start"], places=2)
            self.assertAlmostEqual(3.6, item["segments"][1]["start"], places=2)
            self.assertEqual(1, res["summary"]["counts"]["split"])
            self.assertEqual(2, res["summary"]["counts"]["split_segments"])

            exp = store.export_curated_bundle()
            # clip_train_1 -> 2 train clips + clip_train_2 -> 1 train clip = 3 train clips
            self.assertEqual(3, exp["counts"]["train"])
            self.assertEqual(1, exp["counts"]["manual_split_parents"])
            self.assertEqual(2, exp["counts"]["manual_split_clips"])

            p1 = out_dir / "wavs" / "Neutral" / "clip_train_1_p01.wav"
            p2 = out_dir / "wavs" / "Happy" / "clip_train_1_p02.wav"
            self.assertTrue(p1.is_file())
            self.assertTrue(p2.is_file())
            self.assertAlmostEqual(1.9, sf.info(str(p1)).duration, places=2)
            self.assertAlmostEqual(2.0, sf.info(str(p2)).duration, places=2)
            # Edge fades applied to split outputs
            a2, _ = sf.read(str(p2), dtype="float32")
            self.assertLess(abs(float(a2[0])), 0.01)
            self.assertLess(abs(float(a2[-1])), 0.01)

            exported_meta = {
                row["clip_id"]: row
                for row in (
                    json.loads(line)
                    for line in (out_dir / "metadata.jsonl").read_text(encoding="utf-8").splitlines()
                    if line.strip()
                )
            }
            self.assertEqual("clip_train_1", exported_meta["clip_train_1_p01"]["parent_clip_id"])
            self.assertFalse(exported_meta["clip_train_1_p01"]["needs_retranscribe"])
            self.assertTrue(exported_meta["clip_train_1_p02"]["needs_retranscribe"])
            self.assertEqual("train", exported_meta["clip_train_1_p02"]["split"])

            # Deleting back down to 1 segment collapses cleanly into legacy single-clip mode
            collapsed = store.update_edit(
                "clip_train_1",
                {"segments": [{"start": 0.1, "end": 2.0, "style": "Neutral", "text": "前半の台詞です。"}]},
            )
            self.assertFalse(collapsed["item"]["is_split"])
            self.assertEqual(1, collapsed["item"]["split_count"])
            self.assertAlmostEqual(0.1, collapsed["item"]["trim_start"], places=2)
            self.assertAlmostEqual(2.0, collapsed["item"]["trim_end"], places=2)

    def test_single_style_mode_and_starred_l2_reference_anchors(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            bundle = _make_synthetic_bundle(root)
            out_dir = root / "bundle_single"
            store = CurationStore(bundle, output_dir=out_dir, single_style=True)

            stats = store.list_items_and_stats()
            self.assertTrue(stats["single_style"])
            self.assertEqual(["Neutral"], stats["styles"])

            res = store.update_edit(
                "clip_train_2",
                {"status": "kept", "starred": True, "ref_tag": "疑惑反问"},
            )
            self.assertTrue(res["item"]["starred"])
            self.assertEqual("疑惑反问", res["item"]["ref_tag"])
            self.assertEqual(1, res["summary"]["counts"]["starred"])

            exp = store.export_curated_bundle()
            self.assertEqual({"Neutral": 0}, exp["style2id"])
            self.assertEqual(1, exp["counts"]["reference_anchors"])
            # Previously 'Happy' clip_train_2 must be exported under single Neutral bucket
            self.assertTrue((out_dir / "wavs" / "Neutral" / "clip_train_2.wav").is_file())
            anchors = json.loads((out_dir / "reference_anchors.json").read_text(encoding="utf-8"))
            self.assertEqual(1, anchors["count"])
            self.assertEqual("clip_train_2", anchors["anchors"][0]["clip_id"])
            self.assertEqual("疑惑反问", anchors["anchors"][0]["tag"])

    def test_ep12_alternate_persona_flag_and_count(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            bundle = _make_synthetic_bundle(root)
            rows = [
                json.loads(line)
                for line in (bundle / "metadata.jsonl").read_text(encoding="utf-8").splitlines()
                if line.strip()
            ]
            rows[0]["episode_id"] = "anime_ep12"
            (bundle / "metadata.jsonl").write_text(
                "\n".join(json.dumps(r, ensure_ascii=False) for r in rows) + "\n",
                encoding="utf-8",
            )
            store = CurationStore(bundle, output_dir=root / "out_ep12", single_style=True)
            stats = store.list_items_and_stats()
            self.assertEqual(1, stats["counts"]["ep12"])
            by_id = {it["clip_id"]: it for it in stats["items"]}
            self.assertTrue(by_id["clip_train_1"]["is_ep12"])
            self.assertFalse(by_id["clip_train_2"]["is_ep12"])

    def test_bgm_cleanup_flag_legacy_note_detection_and_export_manifest(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            bundle = _make_synthetic_bundle(root)
            out_dir = root / "out_bgm"
            store = CurationStore(bundle, output_dir=out_dir, single_style=True)

            # 1) Direct BGM cleanup flag + kept status
            res1 = store.update_edit(
                "clip_train_1",
                {"status": "kept", "needs_bgm_cleanup": True, "note": "待去背景声（后续去噪）"},
            )
            self.assertTrue(res1["item"]["needs_bgm_cleanup"])
            self.assertEqual(1, res1["summary"]["counts"]["bgm_cleanup"])

            # 2) Legacy Chinese note detection -> auto-flagged until explicitly toggled False
            res2 = store.update_edit("clip_train_2", {"note": "有背景声"})
            self.assertTrue(res2["item"]["needs_bgm_cleanup"])
            self.assertEqual(2, res2["summary"]["counts"]["bgm_cleanup"])

            res2_off = store.update_edit("clip_train_2", {"needs_bgm_cleanup": False})
            self.assertFalse(res2_off["item"]["needs_bgm_cleanup"])
            self.assertEqual(1, res2_off["summary"]["counts"]["bgm_cleanup"])

            # Reload from disk and verify explicit False persists
            reloaded = CurationStore(bundle, output_dir=out_dir, single_style=True)
            by_id = {it["clip_id"]: it for it in reloaded.list_items_and_stats()["items"]}
            self.assertTrue(by_id["clip_train_1"]["needs_bgm_cleanup"])
            self.assertFalse(by_id["clip_train_2"]["needs_bgm_cleanup"])

            exp = reloaded.export_curated_bundle()
            self.assertEqual(1, exp["counts"]["needs_bgm_cleanup"])
            cleanup_manifest = json.loads((out_dir / "needs_bgm_cleanup.json").read_text(encoding="utf-8"))
            self.assertEqual(1, cleanup_manifest["count"])
            self.assertEqual("clip_train_1", cleanup_manifest["clips"][0]["clip_id"])
            meta_by_id = {
                row["clip_id"]: row
                for row in (
                    json.loads(line)
                    for line in (out_dir / "metadata.jsonl").read_text(encoding="utf-8").splitlines()
                    if line.strip()
                )
            }
            self.assertTrue(meta_by_id["clip_train_1"].get("needs_bgm_cleanup"))
            self.assertNotIn("needs_bgm_cleanup", meta_by_id["clip_train_2"])

    def test_unlimited_featured_utterances_and_custom_ref_tags_beyond_eight(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            bundle = root / "bundle_many"
            rows = []
            for idx in range(12):
                cid = f"clip_{idx:02d}"
                split = "val" if idx == 11 else "train"
                dur = 6.0 if idx == 0 else 2.2
                rel = f"wavs/Neutral/{cid}.wav"
                wav_p = _write_tone(bundle / rel, duration_sec=dur, freq_hz=260.0 + idx * 15.0)
                vec = np.zeros(256, dtype=np.float32)
                vec[idx % 4] = 1.0
                np.save(f"{wav_p}.npy", vec)
                rows.append(
                    {
                        "clip_id": cid,
                        "split": split,
                        "source_kind": "dramaCD",
                        "episode_id": "cd01",
                        "tier": "gold",
                        "style": "Neutral",
                        "text": f"台詞その{idx}",
                        "duration_sec": dur,
                        "bundle_wav": rel,
                        "wespeaker_sim": 0.85,
                    }
                )
            (bundle / "metadata.jsonl").write_text(
                "\n".join(json.dumps(r, ensure_ascii=False) for r in rows) + "\n",
                encoding="utf-8",
            )
            (bundle / "dataset_manifest.json").write_text(
                json.dumps({"schema_version": 1, "speaker": "Elaina", "sample_rate": 44100}),
                encoding="utf-8",
            )

            out_dir = root / "out_many"
            store = CurationStore(bundle, output_dir=out_dir, single_style=True)
            custom_tags = [f"自定义语气_{idx:02d}" for idx in range(12)]

            server = create_workbench_server(store, host="127.0.0.1", port=0)
            port = server.server_address[1]
            thread = threading.Thread(target=server.serve_forever, daemon=True)
            thread.start()
            try:
                base = f"http://127.0.0.1:{port}"
                # Add a standalone custom tag via POST /api/ref_tags
                tag_req = urllib.request.Request(
                    f"{base}/api/ref_tags",
                    data=json.dumps({"tag": "额外预存标签"}).encode("utf-8"),
                    headers={"Content-Type": "application/json"},
                    method="POST",
                )
                tag_resp = json.loads(urllib.request.urlopen(tag_req).read().decode("utf-8"))
                self.assertIn("额外预存标签", tag_resp["summary"]["ref_tags"])

                # Split clip_00 into 0.50s segments with per-segment starred tags (>=0.45s supported)
                split_req = urllib.request.Request(
                    f"{base}/api/edit/clip_00",
                    data=json.dumps(
                        {
                            "status": "kept",
                            "segments": [
                                {"start": 0.1, "end": 0.6, "starred": True, "ref_tag": custom_tags[0]},
                                {"start": 1.0, "end": 1.5, "starred": False, "ref_tag": ""},
                                {"start": 2.0, "end": 2.6, "starred": True, "ref_tag": "段级精选额外标签"},
                            ],
                        }
                    ).encode("utf-8"),
                    headers={"Content-Type": "application/json"},
                    method="POST",
                )
                split_resp = json.loads(urllib.request.urlopen(split_req).read().decode("utf-8"))
                self.assertEqual(2, split_resp["item"]["starred_anchor_count"])

                # Star remaining 11 clips with 11 more distinct custom tags (total > 8 starred & > 8 custom tags)
                for idx in range(1, 12):
                    req = urllib.request.Request(
                        f"{base}/api/edit/clip_{idx:02d}",
                        data=json.dumps(
                            {"status": "kept", "starred": True, "ref_tag": custom_tags[idx]}
                        ).encode("utf-8"),
                        headers={"Content-Type": "application/json"},
                        method="POST",
                    )
                    urllib.request.urlopen(req).read()

                items_resp = json.loads(urllib.request.urlopen(f"{base}/api/items").read().decode("utf-8"))
                self.assertEqual(12, items_resp["counts"]["starred"])
                self.assertEqual(13, items_resp["counts"]["starred_anchors"])
                for tag in custom_tags + ["额外预存标签", "段级精选额外标签"]:
                    self.assertIn(tag, items_resp["ref_tags"])

                exp = store.export_curated_bundle()
                self.assertEqual(13, exp["counts"]["reference_anchors"])
                anchors = json.loads((out_dir / "reference_anchors.json").read_text(encoding="utf-8"))
                self.assertEqual(13, anchors["count"])
                exported_ids = {a["clip_id"] for a in anchors["anchors"]}
                self.assertIn("clip_00_p01", exported_ids)
                self.assertNotIn("clip_00_p02", exported_ids)
                self.assertIn("clip_00_p03", exported_ids)
            finally:
                server.shutdown()
                server.server_close()

    def test_preserve_dynamics_clamps_peaks_without_boosting_whispers(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            whisper_src = _write_tone(root / "whisper.wav", duration_sec=1.5, amplitude=0.04)
            shout_src = _write_tone(root / "shout.wav", duration_sec=1.5, amplitude=0.98)

            whisper_dst = root / "whisper_preserved.wav"
            shout_dst = root / "shout_preserved.wav"
            trim_and_condition_wav(whisper_src, whisper_dst, preserve_dynamics=True)
            trim_and_condition_wav(shout_src, shout_dst, preserve_dynamics=True)

            w_audio, _ = sf.read(str(whisper_dst), dtype="float32")
            s_audio, _ = sf.read(str(shout_dst), dtype="float32")
            # Quiet whisper (~0.04) must remain un-boosted (<0.06), whereas peak 0.98 clamps to <=0.892 (-1 dBFS)
            self.assertLess(float(np.max(np.abs(w_audio))), 0.06)
            self.assertGreater(float(np.max(np.abs(w_audio))), 0.03)
            self.assertLessEqual(float(np.max(np.abs(s_audio))), 0.895)


if __name__ == "__main__":
    unittest.main()
