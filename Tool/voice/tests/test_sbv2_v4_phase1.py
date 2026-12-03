from __future__ import annotations

import json
import math
import tempfile
import unittest
from pathlib import Path

import numpy as np
import soundfile as sf
from Tool.voice.sbv2_v4.config import Phase1Config, discover_raw_assets
from Tool.voice.sbv2_v4.dataset_export import (
    build_leak_free_splits,
    compute_style_vectors_table,
    export_clean_bundle,
)
from Tool.voice.sbv2_v4.emotion_bucket import (
    AcousticProsody,
    assign_emotion_bucket,
    enforce_bucket_minimums,
    extract_acoustic_prosody,
    normalize_emotion2vec_scores,
)
from Tool.voice.sbv2_v4.review_html import (
    render_acceptance_review_html,
    render_bucket_and_quarantine_html,
)
from Tool.voice.sbv2_v4.separation import (
    AudioQualityMetrics,
    SeparationWindowReport,
    compute_audio_metrics,
    evaluate_separation_pair,
)
from Tool.voice.sbv2_v4.speaker_purify import (
    AsrQualitySignals,
    SpeakerVerificationScores,
    build_enrollment_manifest,
    compute_subwindow_slices,
    evaluate_speaker_candidate,
    load_enrollment_manifest,
)


def _write_sine_wav(
    path: Path,
    *,
    freq_hz: float = 260.0,
    duration_sec: float = 2.5,
    sr: int = 44100,
    amplitude: float = 0.25,
) -> Path:
    path.parent.mkdir(parents=True, exist_ok=True)
    t = np.arange(int(round(duration_sec * sr)), dtype=np.float32) / float(sr)
    wave = (amplitude * np.sin(2.0 * math.pi * freq_hz * t)).astype(np.float32)
    sf.write(str(path), wave, sr, subtype="FLOAT")
    return path


class AssetDiscoveryTests(unittest.TestCase):
    def test_discovers_anime_dramacd_and_flags_voice_changer_tracks(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            raw = Path(tmp)
            (raw / "魔女の旅々 动漫").mkdir()
            (raw / "魔女の旅々 动漫" / "魔女の旅 01.mp4").write_bytes(b"ep01")
            (raw / "魔女の旅々 动漫" / "魔女の旅 12.mp4").write_bytes(b"ep12")
            (raw / "魔女の旅々 特装版ドラマCD").mkdir()
            (
                raw
                / "魔女の旅々 特装版ドラマCD"
                / "魔女の旅々 特装版ドラマCD 合集 - 18.17-02.変声機と師匠たち(Av123,P18).mp3"
            ).write_bytes(b"cd18")
            (raw / "魔女の旅々 花絮").mkdir()
            (raw / "魔女の旅々 花絮" / "新作PV.mp3").write_bytes(b"pv")

            assets = discover_raw_assets(raw)
            by_id = {a.asset_id: a for a in assets}

            self.assertEqual(4, len(assets))
            self.assertEqual("anime", by_id["anime_ep01"].source_kind)
            self.assertIn("multi_persona_episode_review", by_id["anime_ep12"].special_flags)
            self.assertTrue(by_id["dramaCD_cd18"].is_voice_changer)
            self.assertIn("bonus_promo_review", by_id["bonus_bonus_01"].special_flags)


class MultiSpeakerPurificationTests(unittest.TestCase):
    def setUp(self) -> None:
        self.cfg = Phase1Config()
        self.clean_audio = AudioQualityMetrics(
            duration_sec=3.2,
            sample_rate=44100,
            channels=1,
            rms_dbfs=-20.0,
            peak_dbfs=-4.0,
            clipping_ratio=0.0,
            snr_proxy_db=24.0,
            high_band_ratio=0.03,
        )
        self.clean_asr = AsrQualitySignals(
            text="そう、私です。灰の魔女イレイナですよ。",
            avg_logprob=-0.25,
            compression_ratio=1.2,
        )

    def test_accepts_pure_elaina_gold_clip(self) -> None:
        decision = evaluate_speaker_candidate(
            scores=SpeakerVerificationScores(
                wespeaker_sim=0.81,
                ecapa_sim=0.74,
                subwindow_sims=(0.79, 0.82, 0.78),
                max_negative_sim=0.35,
                overlap_ratio=0.0,
                overlap_detector_mode="pyannote",
            ),
            audio_metrics=self.clean_audio,
            asr_signals=self.clean_asr,
            config=self.cfg,
        )
        self.assertTrue(decision.accepted)
        self.assertEqual("gold", decision.tier)

    def test_rejects_non_target_speaker(self) -> None:
        decision = evaluate_speaker_candidate(
            scores=SpeakerVerificationScores(wespeaker_sim=0.41, ecapa_sim=0.33),
            audio_metrics=self.clean_audio,
            asr_signals=self.clean_asr,
            config=self.cfg,
        )
        self.assertFalse(decision.accepted)
        self.assertEqual("reject", decision.tier)
        self.assertIn("non_target_speaker", decision.reasons)

    def test_rejects_intra_clip_speaker_turn_change(self) -> None:
        # Whole-clip average looks passable (0.69), but one sub-window drops to 0.32 (another character interrupted)
        decision = evaluate_speaker_candidate(
            scores=SpeakerVerificationScores(
                wespeaker_sim=0.69,
                ecapa_sim=0.64,
                subwindow_sims=(0.78, 0.75, 0.32),
            ),
            audio_metrics=self.clean_audio,
            asr_signals=self.clean_asr,
            config=self.cfg,
        )
        self.assertFalse(decision.accepted)
        self.assertEqual("reject", decision.tier)
        self.assertIn("intra_clip_speaker_switch", decision.reasons)

        # Milder dip (0.42) triggers quarantine for human review rather than silent acceptance
        drift_decision = evaluate_speaker_candidate(
            scores=SpeakerVerificationScores(
                wespeaker_sim=0.69,
                ecapa_sim=0.64,
                subwindow_sims=(0.78, 0.75, 0.42),
            ),
            audio_metrics=self.clean_audio,
            asr_signals=self.clean_asr,
            config=self.cfg,
        )
        self.assertFalse(drift_decision.accepted)
        self.assertEqual("quarantine", drift_decision.tier)
        self.assertIn("intra_clip_speaker_drift", drift_decision.reasons)

    def test_rejects_overlapped_speech_and_negative_margin(self) -> None:
        overlap_dec = evaluate_speaker_candidate(
            scores=SpeakerVerificationScores(
                wespeaker_sim=0.76,
                ecapa_sim=0.70,
                overlap_ratio=0.18,
                overlap_detector_mode="pyannote",
            ),
            audio_metrics=self.clean_audio,
            asr_signals=self.clean_asr,
            config=self.cfg,
        )
        self.assertEqual("reject", overlap_dec.tier)
        self.assertIn("overlapped_speech", overlap_dec.reasons)

        margin_dec = evaluate_speaker_candidate(
            scores=SpeakerVerificationScores(
                wespeaker_sim=0.70,
                ecapa_sim=0.68,
                max_negative_sim=0.67,
            ),
            audio_metrics=self.clean_audio,
            asr_signals=self.clean_asr,
            config=self.cfg,
        )
        self.assertEqual("reject", margin_dec.tier)
        self.assertIn("non_target_speaker_margin", margin_dec.reasons)

    def test_quarantines_voice_changer_track_even_if_similar(self) -> None:
        decision = evaluate_speaker_candidate(
            scores=SpeakerVerificationScores(wespeaker_sim=0.75, ecapa_sim=0.71),
            audio_metrics=self.clean_audio,
            asr_signals=self.clean_asr,
            config=self.cfg,
            special_flags=("voice_changer_review",),
        )
        self.assertFalse(decision.accepted)
        self.assertEqual("quarantine", decision.tier)
        self.assertIn("voice_changer_track", decision.reasons)

    def test_subwindow_slices_cover_tail_of_clip(self) -> None:
        slices = compute_subwindow_slices(
            num_samples=int(4.1 * 44100),
            sample_rate=44100,
            window_sec=1.5,
            hop_sec=0.5,
            min_clip_sec=2.4,
        )
        self.assertGreaterEqual(len(slices), 5)
        self.assertEqual(int(4.1 * 44100), slices[-1][1])


class EmotionBucketingAndExportTests(unittest.TestCase):
    def test_assigns_smug_angry_whisper_and_folds_sparse_buckets(self) -> None:
        prosody_mid = AcousticProsody(
            rms_dbfs=-21.0,
            pitch_median_hz=260.0,
            pitch_iqr_hz=38.0,
            voiced_ratio=0.70,
            high_band_ratio=0.04,
            chars_per_sec=5.5,
        )
        smug = assign_emotion_bucket(
            normalize_emotion2vec_scores(["开心/happy", "中立/neutral"], [0.42, 0.48]),
            prosody_mid,
            "ふふ、そう、私です。",
        )
        self.assertEqual("Smug", smug.bucket)

        angry = assign_emotion_bucket(
            {"angry": 0.68, "neutral": 0.15},
            prosody_mid,
            "ちょっと、何してるんですか！",
        )
        self.assertEqual("Angry", angry.bucket)

        whisper_prosody = AcousticProsody(
            rms_dbfs=-31.0,
            pitch_median_hz=210.0,
            pitch_iqr_hz=15.0,
            voiced_ratio=0.30,
            high_band_ratio=0.12,
            chars_per_sec=4.0,
        )
        whisper = assign_emotion_bucket(
            {"neutral": 0.72},
            whisper_prosody,
            "しっ、内緒ですよ。",
        )
        self.assertEqual("Whisper", whisper.bucket)

        records = [
            {"clip_id": f"n{i}", "style": "Neutral", "duration_sec": 5.0} for i in range(40)
        ] + [
            {"clip_id": f"w{i}", "style": "Whisper", "duration_sec": 3.0} for i in range(5)
        ]
        folded, report = enforce_bucket_minimums(
            records,
            min_bucket_seconds=150.0,
            min_bucket_clips=30,
        )
        self.assertIn("Whisper", report["folded_buckets"])
        self.assertTrue(all(r["style"] == "Neutral" for r in folded))

    def test_end_to_end_export_leak_free_style_vectors_and_review_html(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            ref_dir = root / "ref"
            enroll_wav = _write_sine_wav(ref_dir / "Neutral_Soft_01.wav", freq_hz=240.0, duration_sec=2.0)
            manifest_path = root / "enrollment_manifest.json"
            build_enrollment_manifest(ref_dir, manifest_path)
            paths, enroll_hashes = load_enrollment_manifest(manifest_path)
            self.assertEqual([enroll_wav.resolve()], paths)

            # Build synthetic clean utterances across Neutral, Smug, Happy + 1 leaked enrollment clip
            accepted: list[dict] = []
            embeddings: dict[str, np.ndarray] = {}
            styles = ["Neutral", "Smug", "Happy"]
            for idx in range(24):
                style = styles[idx % len(styles)]
                clip_id = f"anime_ep01_seg{idx:04d}"
                wav_path = _write_sine_wav(
                    root / "segs" / f"{clip_id}.wav",
                    freq_hz=220.0 + idx * 5.0,
                    duration_sec=2.5,
                )
                audio, sr = sf.read(str(wav_path), dtype="float32")
                metrics = compute_audio_metrics(audio, sr)
                pros = extract_acoustic_prosody(audio, sr, "イレイナです。")
                self.assertGreater(metrics.duration_sec, 2.0)
                self.assertGreater(pros.pitch_median_hz, 150.0)

                accepted.append(
                    {
                        "clip_id": clip_id,
                        "wav_path": str(wav_path),
                        "audio_sha256": f"hash_{idx:04d}",
                        "duration_sec": 2.5,
                        "text": f"イレイナのテスト台詞{idx}です。",
                        "tier": "gold",
                        "style": style,
                        "wespeaker_sim": 0.80,
                        "min_subwindow_sim": 0.76,
                        "emotion_confidence": 0.85,
                        "emotion_reason": "test",
                    }
                )
                vec = np.zeros(256, dtype=np.float32)
                vec[idx % len(styles)] = 1.0
                embeddings[clip_id] = vec

            # Inject a leaked clip sharing the enrollment SHA-256
            leaked_hash = next(iter(enroll_hashes))
            accepted.append(
                {
                    "clip_id": "leaked_clip",
                    "wav_path": str(enroll_wav),
                    "audio_sha256": leaked_hash,
                    "duration_sec": 2.0,
                    "text": "漏洩テスト。",
                    "tier": "gold",
                    "style": "Neutral",
                    "wespeaker_sim": 0.99,
                }
            )
            embeddings["leaked_clip"] = np.ones(256, dtype=np.float32)

            splits = build_leak_free_splits(
                accepted,
                enrollment_hashes=enroll_hashes,
                eval_fixed_count=6,
                val_ratio=0.1,
                seed=42,
            )
            all_ids = {
                r["clip_id"]
                for name in ("train", "val", "eval_30")
                for r in splits[name]
            }
            self.assertNotIn("leaked_clip", all_ids)
            self.assertEqual(24, len(all_ids))
            # Zero overlap across train/val/eval
            train_ids = {r["clip_id"] for r in splits["train"]}
            val_ids = {r["clip_id"] for r in splits["val"]}
            eval_ids = {r["clip_id"] for r in splits["eval_30"]}
            self.assertTrue(train_ids.isdisjoint(val_ids))
            self.assertTrue(train_ids.isdisjoint(eval_ids))
            self.assertTrue(val_ids.isdisjoint(eval_ids))

            cfg = Phase1Config(work_root=root / "work", eval_fixed_count=6)
            bundle_dir = root / "bundle"
            manifest = export_clean_bundle(
                accepted_records=accepted,
                quarantine_records=[
                    {
                        "clip_id": "q01",
                        "wav_path": str(enroll_wav),
                        "text": "境界テスト",
                        "wespeaker_sim": 0.61,
                        "purify_reasons": ["voice_changer_track"],
                    }
                ],
                rejected_summary={"non_target_speaker": 12, "overlapped_speech": 3},
                embeddings_by_clip_id=embeddings,
                enrollment_hashes=enroll_hashes,
                fold_report={"active_buckets": ["Neutral", "Happy", "Smug"], "folded_buckets": {}},
                bundle_dir=bundle_dir,
                config=cfg,
            )

            # Duplicate-free style2id with Neutral at index 0
            style2id = json.loads((bundle_dir / "style2id.json").read_text(encoding="utf-8"))
            self.assertEqual(0, style2id["Neutral"])
            self.assertEqual({"Neutral", "Happy", "Smug"}, set(style2id.keys()))
            style_vecs = np.load(bundle_dir / "style_vectors.npy")
            self.assertEqual((3, 256), style_vecs.shape)
            self.assertEqual(manifest["counts"]["train"] + manifest["counts"]["val"], len((bundle_dir / "esd.list").read_text(encoding="utf-8").splitlines()))

            # HTML review sheets render cleanly
            review_html = render_bucket_and_quarantine_html(
                accepted_records=accepted[:-1],
                quarantine_records=[
                    {
                        "clip_id": "q01",
                        "wav_path": str(enroll_wav),
                        "text": "境界テスト",
                        "wespeaker_sim": 0.61,
                        "purify_reasons": ["voice_changer_track"],
                    }
                ],
                output_html=root / "review" / "bucket_review.html",
            )
            self.assertTrue(review_html.is_file())
            self.assertIn("Bucket: Smug", review_html.read_text(encoding="utf-8"))

            # Acceptance pair evaluation + HTML
            src_wav = _write_sine_wav(root / "acc" / "source.wav", amplitude=0.3)
            voc_wav = _write_sine_wav(root / "acc" / "vocals.wav", amplitude=0.29)
            res_wav = _write_sine_wav(root / "acc" / "residual.wav", amplitude=0.02)
            pair_rep = evaluate_separation_pair(
                window_id="dramacd_test",
                source_kind="dramaCD",
                source_wav=src_wav,
                vocals_wav=voc_wav,
                residual_wav=res_wav,
            )
            self.assertIsInstance(pair_rep, SeparationWindowReport)
            self.assertEqual("raw_preferred_pending_listening", pair_rep.recommendation)
            acc_html = render_acceptance_review_html([pair_rep], root / "review" / "acc.html")
            self.assertTrue(acc_html.is_file())

    def test_compute_style_vectors_table_deduplicates_neutral(self) -> None:
        rows = [
            {"clip_id": "a", "style": "Neutral"},
            {"clip_id": "b", "style": "Angry"},
        ]
        embs = {
            "a": np.array([1.0, 0.0], dtype=np.float32),
            "b": np.array([0.0, 1.0], dtype=np.float32),
        }
        vecs, style2id = compute_style_vectors_table(rows, embs)
        self.assertEqual({"Neutral": 0, "Angry": 1}, style2id)
        self.assertEqual((2, 2), vecs.shape)


if __name__ == "__main__":
    unittest.main()
