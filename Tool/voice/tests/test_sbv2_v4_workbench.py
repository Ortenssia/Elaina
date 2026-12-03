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


def _write_tone(path: Path, *, duration_sec: float = 2.4, freq_hz: float = 330.0, sr: int = 44100) -> Path:
    path.parent.mkdir(parents=True, exist_ok=True)
    t = np.arange(int(round(duration_sec * sr)), dtype=np.float32) / float(sr)
    wav = (0.3 * np.sin(2.0 * math.pi * freq_hz * t)).astype(np.float32)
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


if __name__ == "__main__":
    unittest.main()
