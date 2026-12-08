"""Deterministic CPU unit tests for Phase 4 Unified Style-Prosody & Cumulative Rounding."""

from __future__ import annotations

import math
import tempfile
import unittest
from pathlib import Path

import numpy as np
import torch
from Tool.voice.sbv2_v4.export_trt.exporter import Engine1LatentZ192
from Tool.voice.sbv2_v4.l1_train.ema import GeneratorEMA
from Tool.voice.sbv2_v4.l1_train.losses_l1 import kl_loss
from Tool.voice.sbv2_v4.l1_train.prepare_dataset import ensure_sbv2_rp_on_path
from Tool.voice.sbv2_v4.l1_train.trainer import L1TextAudioDataset, _is_no_decay_param
from Tool.voice.sbv2_v4.text_hygiene import (
    sanitize_training_transcript,
    split_and_sanitize_inference_clauses,
    synthesize_clauses_with_pauses,
)
from Tool.voice.sbv2_v4.unified_train import (
    ACCEPTANCE_CATEGORY_ORDER,
    CANONICAL_ELAINA_ACCEPTANCE_SUITE,
    PROSODY_DIM,
    BiasFreeZeroInitAdapter,
    SynthesizerTrnUnified,
    UnifiedProsodyProjector,
    UnifiedTrainConfig,
    compute_durations_rounded,
    compute_expressive_sampling_weight,
    extract_physical_prosody_8d,
    render_acceptance_html,
    stitch_two_beat_clauses,
)
from Tool.voice.sbv2_v4.unified_train.prosody_features import (
    IDX_AROUSAL,
    IDX_DOMINANCE,
    IDX_SPEAKING_RATE,
    IDX_SPECTRAL_TILT,
    IDX_VALENCE,
)
from Tool.voice.sbv2_v4.unified_train.trainer import (
    ExpressiveBucketBatchSampler,
    _per_example_kl,
)


def _make_tiny_base_synthesizer() -> torch.nn.Module:
    cfg = UnifiedTrainConfig()
    ensure_sbv2_rp_on_path(cfg.sbv2_rp_root)
    from style_bert_vits2_rp.models.models import SynthesizerTrn

    base = SynthesizerTrn(
        n_vocab=53,
        spec_channels=65,
        segment_size=16,
        inter_channels=32,
        hidden_channels=32,
        filter_channels=64,
        n_heads=2,
        n_layers=3,
        kernel_size=3,
        p_dropout=0.0,
        resblock="1",
        resblock_kernel_sizes=[3, 7, 11],
        resblock_dilation_sizes=[[1, 3, 5], [1, 3, 5], [1, 3, 5]],
        upsample_rates=[8, 8, 2, 2],
        upsample_initial_channel=64,
        upsample_kernel_sizes=[16, 16, 4, 4],
        n_speakers=1,
        gin_channels=64,
        n_flow_layer=2,
        n_layers_trans_flow=3,
        n_tones=3,
        n_languages=1,
        use_spk_conditioned_encoder=True,
        use_noise_scaled_mas=False,
    )
    # Mimic pretrained G_0 / L1 weights where coupling `proj` / `post` layers are non-zero
    for mod_name, mod in base.named_modules():
        if mod_name.endswith((".proj", ".post")) and hasattr(mod, "weight"):
            torch.nn.init.normal_(mod.weight, mean=0.0, std=0.02)
    return base


class TestUnifiedStyleProsodyArchitecture(unittest.TestCase):
    def test_physical_prosody_8d_and_leak_free_projector(self) -> None:
        sr = 44100
        t = np.linspace(0.0, 1.0, sr, endpoint=False, dtype=np.float32)
        # Calm 240 Hz tone vs angry 380 Hz rich-harmonic tone
        calm = 0.15 * np.sin(2.0 * math.pi * 240.0 * t)
        angry = (
            0.45 * np.sin(2.0 * math.pi * 380.0 * t)
            + 0.35 * np.sin(2.0 * math.pi * 1520.0 * t)
            + 0.25 * np.sin(2.0 * math.pi * 3040.0 * t)
        ).astype(np.float32)

        p_calm = extract_physical_prosody_8d(calm, sr, phones=["_", "a", "_", "k", "a", "_"])
        p_angry = extract_physical_prosody_8d(
            angry, sr, phones=["_", "a", "k", "a", "s", "a", "t", "a", "n", "a", "!"]
        )
        self.assertGreater(p_angry.f0_median_st, p_calm.f0_median_st + 4.0)
        self.assertGreater(p_angry.spectral_tilt_db, p_calm.spectral_tilt_db + 10.0)
        self.assertGreater(p_angry.net_phonemes_per_sec, p_calm.net_phonemes_per_sec)

        rng = np.random.default_rng(42)
        ssl_tr = rng.normal(0.0, 1.0, size=(40, 128)).astype(np.float32)
        adv_tr = rng.normal(0.5, 0.2, size=(40, 3)).astype(np.float32)
        phys_tr = rng.normal(0.0, 1.0, size=(40, 8)).astype(np.float32)

        proj = UnifiedProsodyProjector(pca_dim=245).fit(ssl_tr, adv_tr, phys_tr)
        s_tr = proj.transform(ssl_tr, adv_tr, phys_tr)
        self.assertEqual(s_tr.shape, (40, PROSODY_DIM))
        # Train mean is centered near zero (neutral reference)
        self.assertLess(float(np.abs(s_tr.mean(axis=0)).max()), 0.15)

        with tempfile.TemporaryDirectory() as tmp:
            npz_p = Path(tmp) / "proj.npz"
            proj.save(npz_p)
            reloaded = UnifiedProsodyProjector.load(npz_p)
            s_re = reloaded.transform(ssl_tr[0], adv_tr[0], phys_tr[0])
            self.assertLess(float(np.max(np.abs(s_tr[0] - s_re))), 1e-6)

        # Verify angry expressive weight > calm expressive weight
        s_calm_vec = np.zeros(PROSODY_DIM, dtype=np.float32)
        s_angry_vec = np.zeros(PROSODY_DIM, dtype=np.float32)
        s_angry_vec[IDX_AROUSAL] = 2.2
        s_angry_vec[IDX_DOMINANCE] = 1.8
        s_angry_vec[IDX_VALENCE] = -2.0
        s_angry_vec[IDX_SPECTRAL_TILT] = 2.1
        self.assertEqual(compute_expressive_sampling_weight(s_calm_vec), 1.0)
        self.assertGreater(compute_expressive_sampling_weight(s_angry_vec), 3.2)

    def test_cumulative_rounding_beats_ceil_quantization_trap(self) -> None:
        # Alternating [blank(0), phone(10), blank(0), phone(12), ..., punct(44)]
        x = torch.tensor([[0, 10, 0, 12, 0, 15, 0, 44, 0]], dtype=torch.long)
        x_mask = torch.ones((1, 1, x.size(1)), dtype=torch.float32)
        # Typical durations: blanks=1.0, consonants=1.8, vowels=5.0, comma_pause=12.0
        w_raw = torch.tensor([[[1.0, 1.8, 1.0, 5.0, 1.0, 1.8, 1.0, 12.0, 1.0]]])

        # Old ceil at length_scale=0.75 keeps blanks at 1 and consonants at 2!
        w_ceil_fast = torch.ceil(w_raw * 0.75)
        w_round_norm = compute_durations_rounded(w_raw, x, x_mask, length_scale=1.0)
        w_round_fast = compute_durations_rounded(w_raw, x, x_mask, length_scale=0.72)

        # Every real phoneme (x != 0) MUST keep >= 1 frame (zero consonant swallowing)
        real_mask = x[0] != 0
        self.assertTrue(torch.all(w_round_fast[0, 0, real_mask] >= 1.0))
        # Interspersed blanks CAN drop to 0 frames for smooth fast coarticulation
        self.assertTrue(torch.any(w_round_fast[:, 0, x[0] == 0] == 0.0))
        # Total fast duration is substantially shorter than ceil-trapped fast duration
        self.assertLess(float(w_round_fast.sum().item()), float(w_ceil_fast.sum().item()) - 3.0)
        self.assertLess(float(w_round_fast.sum().item()), float(w_round_norm.sum().item()) * 0.78)

    def test_zero_init_identity_and_un_detached_step0_gradients(self) -> None:
        torch.manual_seed(123)
        base = _make_tiny_base_synthesizer().eval()
        unified = SynthesizerTrnUnified(base, adapter_hidden_dim=64).eval()
        unified.reset_base_style_proj_zero()

        bsz, t_x, t_y = 2, 11, 28
        x = torch.tensor(
            [[0, 5, 0, 10, 0, 14, 0, 20, 0, 44, 0], [0, 7, 0, 12, 0, 18, 0, 22, 0, 45, 0]],
            dtype=torch.long,
        )
        x_lengths = torch.tensor([11, 9], dtype=torch.long)
        tone = torch.zeros_like(x)
        lang = torch.zeros_like(x)
        bert = torch.randn(bsz, 1024, t_x)
        spec = torch.rand(bsz, 65, t_y) + 0.1
        y_lengths = torch.tensor([28, 24], dtype=torch.long)
        sid = torch.zeros(bsz, dtype=torch.long)
        zero_style = torch.zeros(bsz, PROSODY_DIM)
        diverse_style = torch.randn(bsz, PROSODY_DIM)

        # 1. Step-0 exact identity with base SynthesizerTrn (when style_proj=0 and adapters=0)
        torch.manual_seed(999)
        out_base = base(x, x_lengths, spec, y_lengths, sid, tone, lang, bert, zero_style)
        torch.manual_seed(999)
        out_uni = unified(x, x_lengths, spec, y_lengths, sid, tone, lang, bert, diverse_style)
        self.assertLess(float((out_base[0] - out_uni[0]).abs().max().item()), 1e-6)

        # 2. Step-0 backward: verify NON-ZERO gradients into ALL 5 conditioning sites
        # INCLUDING `sdp_style_cond` and `dp_style_cond` solely from `l_length` + `kl_loss`!
        unified.train()
        out = unified(x, x_lengths, spec, y_lengths, sid, tone, lang, bert, diverse_style)
        l_length = torch.sum(out[1].float())
        z_mask = out[5]
        (_z, z_p, m_p, logs_p, _m_q, logs_q) = out[6]
        l_kl = kl_loss(z_p, logs_q, m_p, logs_p, z_mask)
        (l_length + l_kl).backward()

        self.assertGreater(float(unified.sdp_style_cond.fc2.weight.grad.abs().sum().item()), 0.0)
        self.assertGreater(float(unified.dp_style_cond.fc2.weight.grad.abs().sum().item()), 0.0)
        self.assertGreater(float(unified.prior_film.fc2.weight.grad.abs().sum().item()), 0.0)
        self.assertGreater(float(unified.flow_style_adapter.fc2.weight.grad.abs().sum().item()), 0.0)
        self.assertGreater(float(unified.base.enc_p.style_proj.weight.grad.abs().sum().item()), 0.0)

        # 3. Bias-free guarantee: even after non-zero adapter weights, s_vec == 0 gives exact 0 delta
        adapter = BiasFreeZeroInitAdapter(in_dim=PROSODY_DIM, hidden_dim=32, out_dim=16)
        torch.nn.init.normal_(adapter.fc2.weight, std=0.5)
        z_zero = adapter(torch.zeros(3, PROSODY_DIM))
        self.assertEqual(float(z_zero.abs().max().item()), 0.0)

        # 4. EMA strips `base.enc_q.*` while keeping all unified style/duration/flow adapters
        ema = GeneratorEMA(unified, decay=0.99, start_step=0)
        ema.update(unified, step=1)
        infer_sd = ema.export_state_dict(for_infer=True)
        self.assertFalse(any(k.startswith("base.enc_q.") for k in infer_sd))
        self.assertIn("sdp_style_cond.fc2.weight", infer_sd)
        self.assertIn("dp_style_cond.fc2.weight", infer_sd)
        self.assertIn("flow_style_adapter.fc2.weight", infer_sd)

    def test_engine1_onnx_wrapper_matches_unified_infer_and_steers_rate(self) -> None:
        torch.manual_seed(77)
        base = _make_tiny_base_synthesizer().eval()
        unified = SynthesizerTrnUnified(base, adapter_hidden_dim=32).eval()
        # Activate non-zero adapter weights so style_vec & rate_z actively steer duration & flow
        torch.nn.init.normal_(unified.prior_film.fc2.weight, std=0.1)
        torch.nn.init.normal_(unified.dp_style_cond.fc2.weight, std=0.2)
        torch.nn.init.normal_(unified.flow_style_adapter.fc2.weight, std=0.1)

        x = torch.tensor([[0, 6, 0, 11, 0, 15, 0, 44, 0]], dtype=torch.long)
        x_lengths = torch.tensor([9], dtype=torch.long)
        sid = torch.tensor([0], dtype=torch.long)
        tone = torch.zeros_like(x)
        lang = torch.zeros_like(x)
        bert = torch.randn(1, 1024, 9)
        ja_bert_192 = unified.base.enc_p.bert_proj(bert)
        s_vec = torch.randn(1, PROSODY_DIM)

        e1 = Engine1LatentZ192(unified, use_cumulative_rounding=True).eval()
        self.assertTrue(e1.is_unified)

        # Deterministic check (sdp_ratio=0.0, noise_scale=0.0) -> exact latent `z` match!
        with torch.no_grad():
            _o, _attn, _ym, (z_py, *_rest) = unified.infer(
                x,
                x_lengths,
                sid,
                tone,
                lang,
                bert,
                s_vec,
                sdp_ratio=0.0,
                noise_scale=0.0,
                length_scale=0.82,
            )
            z_e1, g_spk_e1, y_lens_e1 = e1(
                x,
                x_lengths,
                sid,
                tone,
                lang,
                ja_bert_192,
                s_vec,
                torch.tensor([0.0]),
                torch.tensor([0.0]),
                torch.tensor([0.8]),
                torch.tensor([0.82]),
            )
        self.assertEqual(tuple(z_py.shape), tuple(z_e1.shape))
        self.assertEqual(int(y_lens_e1.item()), z_py.size(2))
        self.assertLess(float((z_py - z_e1).abs().max().item()), 1e-5)
        # g_spk emitted to Engine 2 is pure speaker embedding (unchanged by extreme s_vec!)
        g_expected = unified.base.emb_g(sid).unsqueeze(-1)
        self.assertLess(float((g_spk_e1 - g_expected).abs().max().item()), 1e-6)

        # Verify speaking_rate_z_offset modifies s_eff[IDX_SPEAKING_RATE] cleanly
        s_steered = unified.prepare_s_eff(s_vec, emotion_intensity=1.2, speaking_rate_z_offset=1.5)
        self.assertAlmostEqual(
            float(s_steered[0, IDX_SPEAKING_RATE].item()),
            float((1.2 * s_vec[0, IDX_SPEAKING_RATE] + 1.5).item()),
            places=5,
        )

    def test_expressive_bucket_batch_sampler_oversamples_rare_emotions(self) -> None:
        lengths = [100] * 18 + [120, 125]
        weights = [1.0] * 18 + [4.0, 3.5]
        sampler = ExpressiveBucketBatchSampler(lengths, weights, batch_size=4, drop_last=False, seed=7)
        sampler.set_epoch(1)
        flat = [idx for batch in sampler for idx in batch]
        self.assertGreaterEqual(flat.count(18), 4)
        self.assertGreaterEqual(flat.count(19), 3)
        self.assertEqual(flat.count(0), 1)

    def test_canonical_elaina_acceptance_suite_and_two_beat_stitching(self) -> None:
        categories = {item.category for item in CANONICAL_ELAINA_ACCEPTANCE_SUITE}
        expected_cats = {cat for cat, _title in ACCEPTANCE_CATEGORY_ORDER}
        self.assertEqual(categories, expected_cats)

        self_qa = [
            item for item in CANONICAL_ELAINA_ACCEPTANCE_SUITE if item.category == "self_qa_signature"
        ]
        self.assertGreaterEqual(len(self_qa), 5)
        for item in self_qa:
            self.assertIn("誰でしょう", item.text)
            self.assertTrue("私です" in item.text or "イレイナです" in item.text)
            self.assertIsNotNone(item.setup_clause)
            self.assertIsNotNone(item.punchline_clause)
            self.assertGreaterEqual(item.pause_ms, 500)

        sr = 44100
        a = np.full(4000, 0.2, dtype=np.float32)
        b = np.full(3000, 0.2, dtype=np.float32)
        stitched = stitch_two_beat_clauses(a, b, sample_rate=sr, pause_ms=500, edge_fade_ms=10.0)
        pause_samples = int(round(sr * 0.5))
        self.assertEqual(stitched.shape, (len(a) + pause_samples + len(b),))
        self.assertTrue(np.all(np.isfinite(stitched)))
        self.assertEqual(float(np.abs(stitched[len(a) : len(a) + pause_samples]).max()), 0.0)

        html_out = render_acceptance_html(
            title="Test Suite <Elaina>",
            metadata_summary={"best_epoch": 55},
            sections=[
                {
                    "heading": "Section 1 <Self-QA>",
                    "rows": [
                        {
                            "id": "Q01",
                            "title_zh": "Self Q&A",
                            "text": "一体誰でしょう？……そう、私です！",
                            "note": "Two-beat <test>",
                            "cols": [{"label": "Unified", "wav": "wavs/q01.wav", "dur": 2.34}],
                        }
                    ],
                }
            ],
        )
        self.assertIn("Test Suite &lt;Elaina&gt;", html_out)
        self.assertIn("Section 1 &lt;Self-QA&gt;", html_out)
        self.assertIn("wavs/q01.wav", html_out)

    def test_ellipsis_hygiene_clause_splitting_and_v71_prior_vocoder_grad(self) -> None:
        # 1. Zero raw ellipsis dots remain after training/inference sanitization
        self.assertEqual(
            sanitize_training_transcript("……そうですね……"),
            "そうですね。",
        )
        self.assertEqual(
            sanitize_training_transcript("たまたま……助けてもらおう……と。"),
            "たまたま、助けてもらおう、と。",
        )
        clauses_q01 = split_and_sanitize_inference_clauses(
            "一体誰でしょう？……そう、私です！", mid_pause_ms=420, punct_ellipsis_pause_ms=560
        )
        self.assertEqual(clauses_q01, [("一体誰でしょう？", 560), ("そう、私です！", 0)])
        clauses_m02 = split_and_sanitize_inference_clauses("……そうですね......気をつけます。")
        self.assertEqual(clauses_m02, [("そうですね", 420), ("気をつけます。", 0)])
        wav_out = synthesize_clauses_with_pauses(
            [("はい。", 300), ("そうです。", 0)],
            lambda _txt: np.full(2000, 0.25, dtype=np.float32),
            sample_rate=44100,
            edge_fade_ms=10.0,
        )
        pause_n = int(round(44100 * 0.300))
        self.assertEqual(wav_out.shape, (4000 + pause_n,))
        self.assertEqual(float(np.abs(wav_out[2000 : 2000 + pause_n]).max()), 0.0)

        # 2. Compact 48-PC projector zeros out [48:245] while preserving 256-D ABI
        rng = np.random.default_rng(7)
        ssl = rng.normal(0.0, 1.0, size=(60, 96)).astype(np.float32)
        adv = rng.normal(0.0, 1.0, size=(60, 3)).astype(np.float32)
        phys = rng.normal(0.0, 1.0, size=(60, 8)).astype(np.float32)
        proj = UnifiedProsodyProjector(pca_dim=245, active_pca_dim=48, whiten_power=0.65).fit(
            ssl, adv, phys
        )
        vec = proj.transform(ssl, adv, phys)
        self.assertEqual(vec.shape, (60, PROSODY_DIM))
        self.assertTrue(np.all(vec[:, 48:245] == 0.0))
        with tempfile.TemporaryDirectory() as tmp:
            p = Path(tmp) / "p48.npz"
            proj.save(p)
            reloaded = UnifiedProsodyProjector.load(p)
            self.assertEqual(reloaded.active_pca_dim, 48)
            self.assertLess(float(np.max(np.abs(vec - reloaded.transform(ssl, adv, phys)))), 1e-6)

        # 3. _is_no_decay_param no longer exempts 2D style/prosody Linear weights
        lin = torch.nn.Linear(8, 8, bias=True)
        self.assertFalse(_is_no_decay_param("prior_film.fc1.weight", lin.weight))
        self.assertFalse(_is_no_decay_param("base.enc_p.style_proj.weight", lin.weight))
        self.assertTrue(_is_no_decay_param("prior_film.fc1.bias", lin.bias))
        self.assertTrue(_is_no_decay_param("base.emb_g.weight", lin.weight))

        # 4. Grad-isolated prior-through-vocoder acoustic loss drives emotion adapters with 0 dec grad
        torch.manual_seed(11)
        base = _make_tiny_base_synthesizer()
        unified = SynthesizerTrnUnified(base, adapter_hidden_dim=32, token_bert_dropout=0.2).train()
        bsz, t_x, t_y = 2, 9, 28
        x = torch.tensor(
            [[0, 5, 0, 10, 0, 14, 0, 44, 0], [0, 7, 0, 12, 0, 18, 0, 45, 0]],
            dtype=torch.long,
        )
        x_lengths = torch.tensor([9, 9], dtype=torch.long)
        tone = torch.zeros_like(x)
        lang = torch.zeros_like(x)
        bert = torch.randn(bsz, 1024, t_x)
        spec = torch.rand(bsz, 65, t_y) + 0.1
        y_lengths = torch.tensor([28, 28], dtype=torch.long)
        sid = torch.zeros(bsz, dtype=torch.long)
        s_vec = torch.randn(bsz, PROSODY_DIM)
        out = unified(x, x_lengths, spec, y_lengths, sid, tone, lang, bert, s_vec)
        z_mask, g_spk = out[5], out[8]
        (_z, _z_p, m_p, logs_p, _m_q, _logs_q) = out[6]
        s_eff = unified.prepare_s_eff(s_vec, emotion_intensity=1.0)
        z_prior = unified.sample_prior_latent_aligned(
            m_p, logs_p, z_mask, g_spk.detach(), s_eff, noise_scale=0.55
        )
        for p in unified.base.dec.parameters():
            p.requires_grad_(False)
        o_prior = unified.base.dec(z_prior[:, :, :16], g=g_spk.detach())
        o_prior.pow(2).mean().backward()
        self.assertGreater(float(unified.prior_film.fc2.weight.grad.abs().sum().item()), 0.0)
        self.assertGreater(float(unified.flow_style_adapter.fc2.weight.grad.abs().sum().item()), 0.0)
        self.assertTrue(all(p.grad is None for p in unified.base.dec.parameters()))

        # 5. Stale short .spec.pt cache (e.g. 65 frames from seg=32768) is recomputed for seg=49152
        import soundfile as sf

        with tempfile.TemporaryDirectory() as tmp:
            tmp_p = Path(tmp)
            wav_p = tmp_p / "short.wav"
            sf.write(str(wav_p), np.zeros(30000, dtype=np.float32), 44100)
            spec_p = tmp_p / "short.spec.pt"
            torch.save(torch.zeros(1025, 65), spec_p)
            cleaned_p = tmp_p / "train.cleaned"
            cleaned_p.write_text(f"{wav_p}|Elaina|JP|あ|a|0|1\n", encoding="utf-8")
            ds = L1TextAudioDataset(
                cleaned_p,
                config=UnifiedTrainConfig(segment_size=49152),
                spk2id={"Elaina": 0},
                cache_spec=True,
            )
            spec_out, wav_out_ds = ds._load_audio_and_spec(wav_p)
            self.assertGreaterEqual(spec_out.size(1), 97)
            self.assertEqual(wav_out_ds.size(1), spec_out.size(1) * 512)
            self.assertGreaterEqual(torch.load(spec_p, weights_only=True).size(1), 97)

    def test_tag_centroid_and_auto_anchor_diagnostics(self) -> None:
        import json
        from unittest.mock import patch

        import soundfile as sf
        from Tool.voice.sbv2_v4.unified_train.prosody_features import (
            extract_dataset_unified_prosody,
        )

        class _FakeExtractor:
            target_sr = 16000

            def __init__(self, model_id: str, device: str = "cpu") -> None:
                self._rng = np.random.default_rng(123)

            def extract_batch(self, wavs: list[np.ndarray]) -> tuple[np.ndarray, np.ndarray]:
                n = len(wavs)
                ssl = self._rng.normal(0.0, 1.0, size=(n, 1024)).astype(np.float32)
                adv = self._rng.normal(0.0, 1.0, size=(n, 3)).astype(np.float32)
                return ssl, adv

        with tempfile.TemporaryDirectory() as tmp:
            ds_dir = Path(tmp)
            wav_dir = ds_dir / "wavs" / "Neutral"
            wav_dir.mkdir(parents=True, exist_ok=True)
            lines = []
            for idx in range(10):
                cid = f"clip_{idx:02d}"
                wp = wav_dir / f"{cid}.wav"
                t = np.linspace(0.0, 0.5, 22050, endpoint=False, dtype=np.float32)
                sf.write(str(wp), 0.2 * np.sin(2.0 * np.pi * (200 + 20 * idx) * t), 44100)
                lines.append(f"Neutral/{cid}.wav|Elaina|JP|テストです。")
            (ds_dir / "train.list").write_text("\n".join(lines) + "\n", encoding="utf-8")
            (ds_dir / "reference_anchors.json").write_text(
                json.dumps(
                    {
                        "anchors": [
                            {"clip_id": "clip_00", "tag": "激动", "text": "a"},
                            {"clip_id": "clip_01", "tag": "激动", "text": "b"},
                            {"clip_id": "clip_02", "tag": "untagged", "text": "c"},
                        ]
                    },
                    ensure_ascii=False,
                ),
                encoding="utf-8",
            )
            with patch(
                "Tool.voice.sbv2_v4.unified_train.prosody_features.AudeeringEmotionExtractor",
                _FakeExtractor,
            ):
                rep = extract_dataset_unified_prosody(
                    ds_dir, model_id="fake", device="cpu", batch_size=4, active_pca_dim=4
                )

            self.assertIn("auto_anchor_pairwise_cos_mean", rep)
            s2i = json.loads((ds_dir / "unified_style2id.json").read_text(encoding="utf-8"))
            self.assertIn("Tag_激动", s2i)
            self.assertNotIn("Tag_untagged", s2i)
            bank = json.loads((ds_dir / "unified_anchor_bank.json").read_text(encoding="utf-8"))
            tag_entry = next(e for e in bank if e["name"] == "Tag_激动")
            self.assertEqual(tag_entry["kind"], "user_tag_centroid")
            self.assertEqual(tag_entry["count"], 2)
            svecs = np.load(ds_dir / "unified_style_vectors.npy")
            v0 = svecs[s2i["Star_00_激动_clip_00"]]
            v1 = svecs[s2i["Star_01_激动_clip_01"]]
            expected_norm = float(np.median([np.linalg.norm(v0), np.linalg.norm(v1)]))
            self.assertAlmostEqual(float(np.linalg.norm(svecs[s2i["Tag_激动"]])), expected_norm, places=4)

    def test_forward_kl_contrast_preserves_clean_prior_defaults(self) -> None:
        cfg = UnifiedTrainConfig()
        self.assertEqual(cfg.c_mel_prior, 0.0)
        self.assertEqual(cfg.c_z_prior, 0.0)
        self.assertEqual(cfg.c_z_contrast, 0.0)
        self.assertEqual(cfg.c_wavlm_prior, 0.0)
        self.assertGreater(cfg.c_kl_contrast, 0.0)
        self.assertGreater(cfg.kl_contrast_margin, 0.0)

        torch.manual_seed(17)
        base = _make_tiny_base_synthesizer()
        unified = SynthesizerTrnUnified(base, adapter_hidden_dim=32).train()
        bsz, t_x, t_y = 2, 9, 28
        x = torch.tensor(
            [[0, 5, 0, 10, 0, 14, 0, 44, 0], [0, 7, 0, 12, 0, 18, 0, 45, 0]],
            dtype=torch.long,
        )
        x_lengths = torch.tensor([9, 9], dtype=torch.long)
        tone = torch.zeros_like(x)
        lang = torch.zeros_like(x)
        bert = torch.randn(bsz, 1024, t_x)
        spec = torch.rand(bsz, 65, t_y) + 0.1
        y_lengths = torch.tensor([28, 28], dtype=torch.long)
        sid = torch.zeros(bsz, dtype=torch.long)
        s_vec = torch.randn(bsz, PROSODY_DIM)
        out = unified(x, x_lengths, spec, y_lengths, sid, tone, lang, bert, s_vec)
        attn, z_mask, g_spk = out[2], out[5], out[8]
        (z_q, z_p, m_p, logs_p, _m_q, logs_q) = out[6]

        kl_true_ex = _per_example_kl(z_p, logs_q, m_p, logs_p, z_mask)
        self.assertEqual(tuple(kl_true_ex.shape), (bsz,))
        with torch.no_grad():
            s_shuf = torch.roll(s_vec, shifts=1, dims=0)
            _, m_p_s, logs_p_s, _ = unified.encode_text_styled(
                x, x_lengths, tone, lang, bert, s_shuf, g_spk.detach(), pre_fused_192=False
            )
            attn_sq = attn.detach().squeeze(1)
            m_p_s_exp = torch.matmul(attn_sq, m_p_s.transpose(1, 2)).transpose(1, 2)
            logs_p_s_exp = torch.matmul(attn_sq, logs_p_s.transpose(1, 2)).transpose(1, 2)
            g_flow_s = unified.compute_g_flow(g_spk.detach(), s_shuf)
            z_p_s = unified.base.flow(z_q.detach(), z_mask, g=g_flow_s)
            kl_shuf_ex = _per_example_kl(z_p_s, logs_q.detach(), m_p_s_exp, logs_p_s_exp, z_mask)

        loss_klc = torch.nn.functional.relu(cfg.kl_contrast_margin + kl_true_ex - kl_shuf_ex.detach()).mean()
        loss_klc.backward()
        self.assertTrue(torch.isfinite(loss_klc))
        self.assertGreater(float(unified.prior_film.fc2.weight.grad.abs().sum().item()), 0.0)
        self.assertGreater(float(unified.flow_style_adapter.fc2.weight.grad.abs().sum().item()), 0.0)


if __name__ == "__main__":
    unittest.main()
