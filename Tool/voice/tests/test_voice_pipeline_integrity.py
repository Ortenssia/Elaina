from __future__ import annotations

import ast
import csv
import json
import sys
import tempfile
import unittest
import wave
from pathlib import Path
from unittest import mock

import numpy as np
import soundfile as sf

VOICE_DIR = Path(__file__).resolve().parents[1]
if str(VOICE_DIR) not in sys.path:
    sys.path.insert(0, str(VOICE_DIR))

import package_dataset
import reference_integrity
import voice_separation
import cleaning_acceptance
from utterance_segmentation import (
    AlignedSpan,
    SegmentationConfig,
    SpeechIsland,
    TranscriptUnit,
    allocate_complete_unit_bounds,
    assemble_speech_islands,
    semantic_review_reason,
    split_aligned_spans,
)


def write_silent_wav(path: Path, sample_rate: int = 16000) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    with wave.open(str(path), "wb") as output:
        output.setnchannels(1)
        output.setsampwidth(2)
        output.setframerate(sample_rate)
        output.writeframes(b"\x00\x00" * sample_rate)


class PackageDatasetIntegrityTests(unittest.TestCase):
    def test_source_episode_stem_join_preserves_colliding_stems(self) -> None:
        with tempfile.TemporaryDirectory() as temp_dir:
            root = Path(temp_dir)
            post = root / "postprocess"
            ecapa = root / "ecapa"
            post_manifest = post / "training_manifest.json"
            wav_a = post / "anime" / "ep01" / "ep01_seg0001_sim0.80.wav"
            wav_b = post / "dramaCD" / "ep01" / "ep01_seg0001_sim0.80.wav"
            write_silent_wav(wav_a)
            write_silent_wav(wav_b)

            for source, text in (("anime", "アニメです。"), ("dramaCD", "ドラマです。")):
                metadata_dir = ecapa / source / "ep01"
                metadata_dir.mkdir(parents=True, exist_ok=True)
                (metadata_dir / "metadata.json").write_text(
                    json.dumps(
                        [
                            {
                                "path": f"Voice/Data/Process/ecapa/{source}/ep01/{wav_a.name}",
                                "text": text,
                                "similarity": 0.8,
                                "ref_match": "external_ref",
                            }
                        ],
                        ensure_ascii=False,
                    ),
                    encoding="utf-8",
                )

            post_manifest.write_text(
                json.dumps(
                    [
                        {
                            "source": "anime",
                            "episode": "ep01",
                            "wav_path": str(wav_a),
                            "text": "アニメです。",
                            "similarity": 0.8,
                            "quality_tier": "gold",
                        },
                        {
                            "source": "dramaCD",
                            "episode": "ep01",
                            "wav_path": str(wav_b),
                            "text": "ドラマです。",
                            "similarity": 0.8,
                            "quality_tier": "silver",
                        },
                    ],
                    ensure_ascii=False,
                ),
                encoding="utf-8",
            )

            with (
                mock.patch.object(package_dataset, "PROJ", root),
                mock.patch.object(package_dataset, "POSTPROCESS_DIR", post),
                mock.patch.object(package_dataset, "ECAPA_DIR", ecapa),
                mock.patch.object(package_dataset, "POSTPROCESS_MANIFEST", post_manifest),
            ):
                segments = package_dataset.load_postprocess_segments(0.68)

            self.assertEqual(2, len(segments))
            by_source = {item["source"]: item for item in segments}
            self.assertEqual("アニメです。", by_source["anime"]["text"])
            self.assertEqual("gold", by_source["anime"]["quality_tier"])
            self.assertEqual("ドラマです。", by_source["dramaCD"]["text"])
            self.assertEqual("silver", by_source["dramaCD"]["quality_tier"])

    def test_dataset_identity_is_order_stable_and_content_sensitive(self) -> None:
        base = {
            "key": ("anime", "ep01", "segment"),
            "source_path": "Voice/Data/segment.wav",
            "original_path": "Voice/Data/original.wav",
            "audio_sha256": "a" * 64,
            "text": "旅をしましょう。",
            "similarity": 0.8,
            "quality_tier": "gold",
            "duration": 2.0,
            "sample_rate": 44100,
            "ref_match": "external_ref",
        }
        identity_a, _ = package_dataset.dataset_identity([dict(base)])
        identity_b, _ = package_dataset.dataset_identity([dict(base)])
        changed = dict(base, text="旅に出ましょう。")
        identity_c, _ = package_dataset.dataset_identity([changed])
        self.assertEqual(identity_a, identity_b)
        self.assertNotEqual(identity_a, identity_c)


class ReferenceIntegrityTests(unittest.TestCase):
    def test_only_approved_external_excluded_references_are_loaded(self) -> None:
        with tempfile.TemporaryDirectory() as temp_dir:
            root = Path(temp_dir)
            wav = root / "external.wav"
            write_silent_wav(wav)
            manifest = root / "enrollment_manifest.json"
            entry = {
                "path": wav.name,
                "sha256": reference_integrity.sha256_file(wav),
                "approved": True,
                "role": "speaker_verification_enrollment",
                "dataset_membership": "excluded",
                "origin": "manually-reviewed external release audio",
            }
            manifest.write_text(
                json.dumps({"schema_version": 1, "entries": [entry]}),
                encoding="utf-8",
            )
            self.assertEqual([wav.resolve()], reference_integrity.load_verified_reference_paths(manifest))

            entry["origin"] = "legacy_unknown"
            manifest.write_text(
                json.dumps({"schema_version": 1, "entries": [entry]}),
                encoding="utf-8",
            )
            with self.assertRaisesRegex(ValueError, "auditable external origin"):
                reference_integrity.load_verified_reference_paths(manifest)

    def test_reference_audit_detects_exact_audio_overlap(self) -> None:
        with tempfile.TemporaryDirectory() as temp_dir:
            root = Path(temp_dir)
            ref_dir = root / "refs"
            corpus_dir = root / "corpus"
            reference = ref_dir / "ref.wav"
            candidate = corpus_dir / "candidate.wav"
            write_silent_wav(reference)
            candidate.parent.mkdir(parents=True, exist_ok=True)
            candidate.write_bytes(reference.read_bytes())
            report = reference_integrity.audit_reference_directory(ref_dir, [corpus_dir])
            self.assertEqual(1, report["overlap_count"])


class ExtractionParameterTests(unittest.TestCase):
    def test_vad_cli_values_are_forwarded_to_detector(self) -> None:
        tree = ast.parse((VOICE_DIR / "demix_and_transcribe.py").read_text(encoding="utf-8"))
        process = next(
            node for node in tree.body if isinstance(node, ast.FunctionDef) and node.name == "process_episode"
        )
        call = next(
            node
            for node in ast.walk(process)
            if isinstance(node, ast.Call) and isinstance(node.func, ast.Name) and node.func.id == "detect_speech_segments"
        )
        keywords = {item.arg: item.value for item in call.keywords}
        expected = {
            "vad_threshold": "vad_threshold",
            "min_silence_duration_ms": "min_silence_duration_ms",
            "speech_pad_ms": "speech_pad_ms",
            "max_segment_sec": "max_segment_sec",
        }
        for keyword, variable in expected.items():
            self.assertIsInstance(keywords[keyword], ast.Name)
            self.assertEqual(variable, keywords[keyword].id)


class SeparationProfileTests(unittest.TestCase):
    def test_command_and_identity_include_quality_parameters(self) -> None:
        profile = voice_separation.PROFILES["anime_hq"]
        command = voice_separation.build_demucs_command(
            Path("episode.wav"), Path("output"), profile
        )
        self.assertIn("htdemucs_ft", command)
        self.assertEqual("2", command[command.index("--shifts") + 1])
        self.assertEqual("0.5", command[command.index("--overlap") + 1])
        identity = voice_separation.separation_identity("a" * 64, profile)
        changed = voice_separation.SeparationProfile(
            name=profile.name,
            model=profile.model,
            shifts=1,
            overlap=profile.overlap,
            segment_seconds=profile.segment_seconds,
        )
        self.assertNotEqual(
            identity,
            voice_separation.separation_identity("a" * 64, changed),
        )

    def test_missing_demucs_is_a_hard_failure(self) -> None:
        with tempfile.TemporaryDirectory() as temp_dir:
            root = Path(temp_dir)
            source = root / "source.wav"
            write_silent_wav(source)
            with mock.patch.object(voice_separation.importlib.util, "find_spec", return_value=None):
                with self.assertRaisesRegex(voice_separation.SeparationError, "not installed"):
                    voice_separation.separate_audio(
                        source,
                        root / "out",
                        voice_separation.PROFILES["diagnostic_fast"],
                        model_cache_dir=root / "models",
                        hf_cache_dir=root / "hf",
                    )


class UtteranceSegmentationTests(unittest.TestCase):
    def test_short_pauses_join_and_sentence_pause_splits(self) -> None:
        config = SegmentationConfig(head_pad_seconds=0.1, tail_pad_seconds=0.2)
        boundaries = assemble_speech_islands(
            [
                SpeechIsland(1.0, 2.0),
                SpeechIsland(2.2, 3.0),
                SpeechIsland(3.8, 5.0),
            ],
            config,
            audio_duration=10.0,
        )
        self.assertEqual(2, len(boundaries))
        self.assertEqual(2, boundaries[0].island_count)
        self.assertTrue(boundaries[0].boundary_reason.startswith("sentence_pause"))
        self.assertAlmostEqual(0.9, boundaries[0].start)
        self.assertAlmostEqual(3.2, boundaries[0].end)

    def test_continuous_overlong_speech_is_quarantined_not_cut(self) -> None:
        config = SegmentationConfig()
        boundaries = assemble_speech_islands(
            [SpeechIsland(0.0, 13.0)], config, audio_duration=13.0
        )
        self.assertEqual(1, len(boundaries))
        self.assertFalse(boundaries[0].accepted)
        self.assertEqual(
            "over_hard_limit_without_safe_pause",
            boundaries[0].quarantine_reason,
        )

    def test_text_reasoning_requires_aligned_acoustic_gap(self) -> None:
        config = SegmentationConfig()
        no_gap = split_aligned_spans(
            [AlignedSpan("これは", 0.0, 1.0), AlignedSpan("旅です。", 1.02, 2.0)],
            config,
            text_reasoning_decisions={0: "split"},
        )
        with_gap = split_aligned_spans(
            [AlignedSpan("これは", 0.0, 1.0), AlignedSpan("旅です。", 1.10, 2.0)],
            config,
            text_reasoning_decisions={0: "split"},
        )
        self.assertEqual(1, len(no_gap))
        self.assertEqual(2, len(with_gap))
        self.assertTrue(with_gap[0].boundary_reason.startswith("text_reasoning_with_pause"))

    def test_marginal_punctuation_pause_joins_but_strong_pause_splits(self) -> None:
        config = SegmentationConfig()
        marginal = split_aligned_spans(
            [AlignedSpan("本当？", 0.0, 1.0), AlignedSpan("はい。", 1.32, 2.0)],
            config,
        )
        strong = split_aligned_spans(
            [AlignedSpan("本当？", 0.0, 1.0), AlignedSpan("はい。", 1.42, 2.0)],
            config,
        )
        self.assertEqual(1, len(marginal))
        self.assertEqual(2, len(strong))

    def test_soft_limit_prefers_complete_unit_until_clear_pause(self) -> None:
        config = SegmentationConfig()
        joined = assemble_speech_islands(
            [SpeechIsland(0.0, 8.2), SpeechIsland(8.6, 10.0)],
            config,
            audio_duration=10.0,
        )
        split = assemble_speech_islands(
            [SpeechIsland(0.0, 8.2), SpeechIsland(8.75, 10.0)],
            config,
            audio_duration=10.0,
        )
        self.assertEqual(1, len(joined))
        self.assertEqual(2, len(split))
        self.assertTrue(split[0].boundary_reason.startswith("soft_limit_pause"))

    def test_aligned_units_share_one_cut_and_keep_outer_context(self) -> None:
        units = [
            TranscriptUnit("前です。", 0.2, 1.0, "pause", 1.0, True, None),
            TranscriptUnit("後です。", 1.24, 2.0, "end", 1.0, True, None),
        ]
        bounds = allocate_complete_unit_bounds(units, 2.4)
        self.assertEqual([(0.0, 1.12), (1.12, 2.4)], bounds)
        self.assertEqual(bounds[0][1], bounds[1][0])

    def test_semantic_review_flags_connective_but_not_complete_question(self) -> None:
        self.assertEqual(
            "connective_or_topic_ending",
            semantic_review_reason("私は懸命に努力し。"),
        )
        self.assertIsNone(semantic_review_reason("どうしたの？"))


class CleaningAcceptanceTests(unittest.TestCase):
    def test_fixed_suite_has_anime_and_drama_cd_windows(self) -> None:
        windows = cleaning_acceptance.load_windows(
            VOICE_DIR / "cleaning_acceptance_windows.json"
        )
        self.assertEqual(2, len(windows))
        self.assertEqual({"anime", "dramaCD"}, {item["source_kind"] for item in windows})

    def test_acoustic_quarantine_uses_common_reason_schema(self) -> None:
        acoustic = mock.Mock(
            start=1.25,
            end=1.75,
            boundary_reason="end_of_audio",
            boundary_confidence=1.0,
            quarantine_reason="too_short",
        )
        row = cleaning_acceptance._acoustic_quarantine_row(acoustic)
        self.assertEqual("quarantine", row["status"])
        self.assertEqual("too_short", row["quarantine_reason"])
        self.assertNotIn("reason", row)
        self.assertEqual(0.5, row["duration"])

    def test_paired_proxy_reports_exact_reconstruction(self) -> None:
        with tempfile.TemporaryDirectory() as temp_dir:
            root = Path(temp_dir)
            sample_rate = 16000
            timeline = np.arange(sample_rate, dtype=np.float32) / sample_rate
            vocal = 0.2 * np.sin(2 * np.pi * 220 * timeline)
            residual = 0.05 * np.sin(2 * np.pi * 80 * timeline)
            raw = vocal + residual
            paths = {}
            for name, audio in (("raw", raw), ("vocal", vocal), ("residual", residual)):
                path = root / f"{name}.wav"
                sf.write(str(path), audio, sample_rate, subtype="FLOAT")
                paths[name] = path
            report = cleaning_acceptance.paired_separation_proxies(
                paths["raw"], paths["vocal"], paths["residual"]
            )
            self.assertEqual("proxy_only_no_isolated_ground_truth", report["status"])
            reconstruction_db = report["reconstruction_error_db"]
            self.assertTrue(reconstruction_db is None or reconstruction_db < -120.0)

    def test_listening_stems_are_published_at_window_root(self) -> None:
        with tempfile.TemporaryDirectory() as temp_dir:
            root = Path(temp_dir)
            cache = root / "cache" / "model" / "hash" / "stem"
            cache.mkdir(parents=True)
            vocals = cache / "vocals.wav"
            residual = cache / "no_vocals.wav"
            vocals.write_bytes(b"vocal-stem")
            residual.write_bytes(b"background-stem")

            published_vocals, published_background = (
                cleaning_acceptance.publish_listening_stems(
                    vocals,
                    residual,
                    root / "window",
                )
            )

            self.assertEqual(root / "window" / "vocals.wav", published_vocals)
            self.assertEqual(
                root / "window" / "background.wav", published_background
            )
            self.assertEqual(vocals.read_bytes(), published_vocals.read_bytes())
            self.assertEqual(
                residual.read_bytes(), published_background.read_bytes()
            )

    def test_utterance_sheet_has_per_segment_echo_review_column(self) -> None:
        with tempfile.TemporaryDirectory() as temp_dir:
            destination = Path(temp_dir) / "utterance_listening_sheet.csv"
            cleaning_acceptance.write_utterance_listening_sheet([], destination)
            with destination.open(encoding="utf-8-sig", newline="") as handle:
                fields = next(csv.reader(handle))
            self.assertIn("echo_or_reverb_1_to_5", fields)
            self.assertIn("source_start_seconds", fields)
            self.assertIn("source_end_seconds", fields)


if __name__ == "__main__":
    unittest.main()
