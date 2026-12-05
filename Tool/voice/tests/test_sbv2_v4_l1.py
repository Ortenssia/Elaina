"""Deterministic CPU unit tests for Phase 2 (L1) SBV2-RP v4 training modules."""

from __future__ import annotations

import importlib.util
import tempfile
import unittest
from pathlib import Path

HAS_TORCH = importlib.util.find_spec("torch") is not None


@unittest.skipUnless(HAS_TORCH, "torch is required for Phase 2 L1 unit tests")
class Phase2L1ModulesTests(unittest.TestCase):
    def test_mrd_forward_backward_44k_shapes_and_finite_grads(self) -> None:
        import torch
        from Tool.voice.sbv2_v4.l1_train.discriminators import MultiResolutionDiscriminator
        from Tool.voice.sbv2_v4.l1_train.losses_l1 import (
            discriminator_loss,
            feature_matching_loss,
            generator_loss,
        )

        torch.manual_seed(0)
        mrd = MultiResolutionDiscriminator(
            resolutions=((512, 50, 240), (1024, 120, 600), (2048, 240, 1200)),
            channels=8,
        )
        y = torch.randn(2, 1, 16384)
        y_hat = torch.randn(2, 1, 16384, requires_grad=True)

        y_d_r, y_d_g, fmap_r, fmap_g = mrd(y, y_hat)
        self.assertEqual(3, len(y_d_r))
        self.assertEqual(3, len(y_d_g))
        self.assertEqual(3, len(fmap_r))
        self.assertEqual(3, len(fmap_g))

        loss_d, r_list, g_list = discriminator_loss(y_d_r, [t.detach() for t in y_d_g])
        self.assertTrue(torch.isfinite(loss_d))
        self.assertEqual(3, len(r_list))
        self.assertEqual(3, len(g_list))

        loss_g, _ = generator_loss(y_d_g)
        loss_fm = feature_matching_loss(fmap_r, fmap_g)
        total = loss_g + loss_fm
        self.assertTrue(torch.isfinite(total))
        total.backward()
        self.assertIsNotNone(y_hat.grad)
        self.assertTrue(torch.isfinite(y_hat.grad).all())

    def test_multi_scale_mel_loss_zero_on_identical_and_differentiable(self) -> None:
        import torch
        from Tool.voice.sbv2_v4.l1_train.losses_l1 import MultiScaleMelLoss

        torch.manual_seed(1)
        mel_loss = MultiScaleMelLoss(sample_rate=44100)
        y = 0.25 * torch.randn(2, 1, 16384)

        zero_loss, scales_zero = mel_loss(y, y.clone())
        self.assertLess(float(zero_loss.item()), 1e-6)
        self.assertEqual({"mel_512_64", "mel_1024_80", "mel_2048_128"}, set(scales_zero.keys()))

        y_hat = (y + 0.1 * torch.randn_like(y)).detach().requires_grad_(True)
        loss, scales = mel_loss(y, y_hat)
        self.assertGreater(float(loss.item()), 0.0)
        self.assertTrue(all(v > 0.0 for v in scales.values()))
        loss.backward()
        self.assertIsNotNone(y_hat.grad)
        self.assertTrue(torch.isfinite(y_hat.grad).all())
        self.assertGreater(float(y_hat.grad.abs().sum().item()), 0.0)

    def test_masked_duration_losses_ignore_padded_positions(self) -> None:
        import torch
        from Tool.voice.sbv2_v4.l1_train.losses_l1 import (
            masked_duration_disc_loss,
            masked_duration_gen_loss,
            warmup_weight,
        )

        # x_mask is [B=1, 1, T=4]; last 2 positions are padded
        x_mask = torch.tensor([[[1.0, 1.0, 0.0, 0.0]]])
        dr_a = torch.tensor([[[0.8], [0.9], [0.01], [0.02]]])
        dr_b = torch.tensor([[[0.8], [0.9], [0.99], [0.98]]])
        dg = torch.tensor([[[0.2], [0.3], [0.95], [0.90]]], requires_grad=True)

        loss_a = masked_duration_disc_loss([dr_a], [dg], x_mask)
        loss_b = masked_duration_disc_loss([dr_b], [dg], x_mask)
        self.assertAlmostEqual(float(loss_a.item()), float(loss_b.item()), places=6)

        gen_loss = masked_duration_gen_loss([dg], x_mask)
        gen_loss.backward()
        assert dg.grad is not None
        self.assertAlmostEqual(0.0, float(dg.grad[0, 2, 0].item()), places=7)
        self.assertAlmostEqual(0.0, float(dg.grad[0, 3, 0].item()), places=7)
        self.assertNotEqual(0.0, float(dg.grad[0, 0, 0].item()))

        self.assertEqual(0.0, warmup_weight(0, 200))
        self.assertAlmostEqual(0.5, warmup_weight(100, 200))
        self.assertEqual(1.0, warmup_weight(500, 200))

    def test_generator_ema_tracking_apply_restore_and_infer_export(self) -> None:
        import torch
        from safetensors import safe_open
        from Tool.voice.sbv2_v4.l1_train.ema import GeneratorEMA
        from torch import nn

        class DummyGen(nn.Module):
            def __init__(self) -> None:
                super().__init__()
                self.enc_p = nn.Linear(4, 4, bias=False)
                self.enc_q = nn.Linear(4, 4, bias=False)
                self.dec = nn.Linear(4, 4, bias=False)

        model = DummyGen()
        with torch.no_grad():
            model.enc_p.weight.fill_(1.0)
            model.enc_q.weight.fill_(2.0)
            model.dec.weight.fill_(3.0)

        ema = GeneratorEMA(model, decay=0.9, start_step=2)

        # Step <= start_step: direct copy
        with torch.no_grad():
            model.dec.weight.fill_(5.0)
        d1 = ema.update(model, step=1)
        self.assertEqual(0.0, d1)
        self.assertAlmostEqual(5.0, float(ema.shadow["dec.weight"].mean().item()), places=5)

        # Step > start_step: smooth blend
        with torch.no_grad():
            model.dec.weight.fill_(9.0)
        d3 = ema.update(model, step=3)
        self.assertGreater(d3, 0.0)
        ema_val = float(ema.shadow["dec.weight"].mean().item())
        self.assertGreater(ema_val, 5.0)
        self.assertLess(ema_val, 9.0)

        # Context manager swaps in EMA and restores training weights on exit
        with ema.apply_to(model):
            self.assertAlmostEqual(ema_val, float(model.dec.weight.mean().item()), places=5)
        self.assertAlmostEqual(9.0, float(model.dec.weight.mean().item()), places=5)

        # Inference export excludes enc_q.* and saves valid safetensors with iteration
        with tempfile.TemporaryDirectory() as tmp:
            out_path = Path(tmp) / "test_ema.safetensors"
            ema.save_safetensors(out_path, iteration=40, for_infer=True)
            with safe_open(str(out_path), framework="pt", device="cpu") as f:
                keys = set(f.keys())
                self.assertIn("enc_p.weight", keys)
                self.assertIn("dec.weight", keys)
                self.assertIn("iteration", keys)
                self.assertNotIn("enc_q.weight", keys)
                self.assertEqual(40, int(f.get_tensor("iteration").item()))

    def test_v2_g0_to_rp_v3_conversion_and_config_builder(self) -> None:
        import torch
        from Tool.voice.sbv2_v4.l1_train.config import (
            DEFAULT_ENGINE_ROOT,
            Phase2L1Config,
            build_rp_v3_config_dict,
        )
        from Tool.voice.sbv2_v4.l1_train.prepare_dataset import (
            convert_v2_g0_to_rp_v3,
            ensure_sbv2_rp_on_path,
        )

        ensure_sbv2_rp_on_path(DEFAULT_ENGINE_ROOT)
        from style_bert_vits2_rp.nlp.symbols import SYMBOLS_V2, SYMBOLS_V3

        torch.manual_seed(7)
        hidden = 16
        gin = 32
        tone = torch.randn(12, hidden)
        lang = torch.randn(3, hidden)
        emb_g = torch.randn(64, gin)
        g0_v2 = {
            "enc_p.emb.weight": torch.randn(len(SYMBOLS_V2), hidden),
            "enc_p.tone_emb.weight": tone,
            "enc_p.language_emb.weight": lang,
            "emb_g.weight": emb_g,
            "iteration": torch.LongTensor([0]),
        }

        converted = convert_v2_g0_to_rp_v3(g0_v2, n_speakers=1, sbv2_rp_root=DEFAULT_ENGINE_ROOT)
        self.assertEqual((len(SYMBOLS_V3), hidden), tuple(converted["enc_p.emb.weight"].shape))
        self.assertEqual((3, hidden), tuple(converted["enc_p.tone_emb.weight"].shape))
        self.assertEqual((1, hidden), tuple(converted["enc_p.language_emb.weight"].shape))
        self.assertEqual((1, gin), tuple(converted["emb_g.weight"].shape))
        self.assertNotIn("iteration", converted)

        # Verify exact blank-tone preservation formula: tone[0] + lang[0] - lang[1]
        expected_blank = tone[0] + lang[0] - lang[1]
        self.assertTrue(torch.allclose(converted["enc_p.tone_emb.weight"][2], expected_blank))

        # Verify single-speaker emb_g norm matches median source speaker norm
        expected_norm = float(torch.median(torch.linalg.norm(emb_g, dim=-1)).item())
        actual_norm = float(torch.linalg.norm(converted["emb_g.weight"][0]).item())
        self.assertAlmostEqual(expected_norm, actual_norm, places=4)

        cfg = Phase2L1Config()
        rp_dict = build_rp_v3_config_dict(
            cfg,
            train_list_path="train.cleaned",
            val_list_path="val.cleaned",
            style2id={"Neutral": 0, "Angry": 1, "Happy": 2},
        )
        self.assertEqual("3.0.0-RP-JP-Extra", rp_dict["version"])
        self.assertEqual(2, rp_dict["data"]["blank_tone_id"])
        self.assertEqual(3, rp_dict["model"]["n_tones"])
        self.assertEqual(1, rp_dict["model"]["n_languages"])
        self.assertEqual(3, rp_dict["data"]["num_styles"])

        with self.assertRaises(ValueError):
            build_rp_v3_config_dict(
                cfg,
                train_list_path="train.cleaned",
                val_list_path="val.cleaned",
                style2id={"Angry": 0, "Neutral": 1},
            )

    def test_param_groups_cosine_schedule_bucket_sampler_and_32k_segment(self) -> None:
        import torch
        from Tool.voice.sbv2_v4.l1_train.discriminators import MultiResolutionDiscriminator
        from Tool.voice.sbv2_v4.l1_train.losses_l1 import MultiScaleMelLoss
        from Tool.voice.sbv2_v4.l1_train.trainer import (
            LengthBucketBatchSampler,
            _make_adamw,
            _make_lr_lambda,
            build_adamw_param_groups,
        )
        from torch import nn

        class DummySynth(nn.Module):
            def __init__(self) -> None:
                super().__init__()
                self.enc_p = nn.ModuleDict(
                    {
                        "emb": nn.Embedding(16, 8),
                        "proj": nn.Linear(8, 8, bias=True),
                        "norm": nn.LayerNorm(8),
                    }
                )
                self.dp = nn.Linear(8, 4, bias=True)
                self.dec = nn.Linear(8, 8, bias=True)
                self.style_proj = nn.Linear(8, 8, bias=False)

        model = DummySynth()
        groups = build_adamw_param_groups(
            model,
            base_lr=1e-4,
            weight_decay=1e-4,
            prefix_lr_scales={"enc_p.": 0.5, "dp.": 0.5},
        )
        by_param = {
            id(p): (g["lr"], g["weight_decay"])
            for g in groups
            for p in g["params"]
        }
        # enc_p.proj.weight -> 0.5x lr, with weight decay
        self.assertAlmostEqual(5e-5, by_param[id(model.enc_p["proj"].weight)][0], places=10)
        self.assertAlmostEqual(1e-4, by_param[id(model.enc_p["proj"].weight)][1], places=10)
        # enc_p.emb / norm / bias -> zero weight decay; style_proj 2D Linear -> regularized
        self.assertEqual(0.0, by_param[id(model.enc_p["emb"].weight)][1])
        self.assertEqual(0.0, by_param[id(model.enc_p["norm"].weight)][1])
        self.assertEqual(0.0, by_param[id(model.enc_p["proj"].bias)][1])
        self.assertAlmostEqual(1e-4, by_param[id(model.style_proj.weight)][1], places=10)
        # dec.weight -> 1.0x lr, with weight decay
        self.assertAlmostEqual(1e-4, by_param[id(model.dec.weight)][0], places=10)
        self.assertAlmostEqual(1e-4, by_param[id(model.dec.weight)][1], places=10)

        # CPU fallback for use_fused=True works cleanly
        opt = _make_adamw(
            groups,
            betas=(0.8, 0.99),
            eps=1e-9,
            device=torch.device("cpu"),
            use_fused=True,
        )
        self.assertIsInstance(opt, torch.optim.AdamW)

        # Cosine schedule: warmup 5 -> 1.0 -> cosine down to 0.1 at final epoch
        cos_fn = _make_lr_lambda(
            warmup_epochs=5,
            lr_decay=0.9985,
            total_epochs=200,
            lr_schedule="cosine",
            min_lr_ratio=0.1,
        )
        self.assertAlmostEqual(0.2, cos_fn(0), places=6)
        self.assertAlmostEqual(1.0, cos_fn(4), places=6)
        self.assertGreater(cos_fn(5), 0.99)
        self.assertLess(cos_fn(100), 0.6)
        self.assertAlmostEqual(0.1, cos_fn(199), places=4)

        # Exp fallback preserved
        exp_fn = _make_lr_lambda(warmup_epochs=5, lr_decay=0.99, total_epochs=100, lr_schedule="exp")
        self.assertAlmostEqual(0.99**10, exp_fn(15), places=6)

        # LengthBucketBatchSampler covers unique items and groups similar lengths
        lengths = [100 + i * 10 for i in range(40)]
        sampler = LengthBucketBatchSampler(lengths, batch_size=8, drop_last=True, jitter=0.05, seed=7)
        self.assertEqual(5, len(sampler))
        batches = list(sampler)
        flat = [idx for b in batches for idx in b]
        self.assertEqual(40, len(flat))
        self.assertEqual(40, len(set(flat)))
        # Intra-batch length spread is much tighter than full-dataset spread (390)
        avg_spread = sum(max(lengths[i] for i in b) - min(lengths[i] for i in b) for b in batches) / len(batches)
        self.assertLess(avg_spread, 120.0)

        # 32768-sample (0.74s) segment forward/backward works cleanly on MRD + MultiScaleMelLoss
        mrd = MultiResolutionDiscriminator(
            resolutions=((512, 50, 240), (1024, 120, 600), (2048, 240, 1200)),
            channels=4,
        )
        mel = MultiScaleMelLoss(sample_rate=44100)
        y32 = 0.2 * torch.randn(1, 1, 32768)
        yhat32 = (y32 + 0.05 * torch.randn_like(y32)).detach().requires_grad_(True)
        _, m_g, _, _ = mrd(y32, yhat32)
        loss32, _ = mel(y32, yhat32)
        total32 = loss32 + sum(t.mean() for t in m_g)
        self.assertTrue(torch.isfinite(total32))
        total32.backward()
        self.assertIsNotNone(yhat32.grad)
        self.assertTrue(torch.isfinite(yhat32.grad).all())

    def test_deterministic_val_eval_rng_and_min_best_epoch_guard(self) -> None:
        import torch
        from Tool.voice.sbv2_v4.l1_train.config import DEFAULT_ENGINE_ROOT, Phase2L1Config
        from Tool.voice.sbv2_v4.l1_train.eval_l1 import evaluate_validation_mel
        from Tool.voice.sbv2_v4.l1_train.losses_l1 import MultiScaleMelLoss
        from Tool.voice.sbv2_v4.l1_train.prepare_dataset import ensure_sbv2_rp_on_path
        from torch import nn

        ensure_sbv2_rp_on_path(DEFAULT_ENGINE_ROOT)

        # min_best_epoch guard rules
        self.assertEqual(48, Phase2L1Config(epochs=120).effective_min_best_epoch())
        self.assertEqual(64, Phase2L1Config(epochs=160).effective_min_best_epoch())
        self.assertEqual(1, Phase2L1Config(epochs=10).effective_min_best_epoch())
        self.assertEqual(80, Phase2L1Config(epochs=120, min_best_epoch=80).effective_min_best_epoch())
        self.assertEqual(50, Phase2L1Config(epochs=50, min_best_epoch=99).effective_min_best_epoch())

        # Deterministic validation slice RNG without mutating outer training RNG
        class StochasticSliceGen(nn.Module):
            def forward(self, x, x_len, spec, spec_len, spk, tone, lang, bert, style):
                bsz = y_total.shape[0]
                ids = torch.randint(0, 16, (bsz,), device=spec.device)
                noise = 0.05 * torch.randn(bsz, 1, 4096, device=spec.device)
                return (noise, None, None, ids)

        y_total = 0.2 * torch.randn(2, 1, 16384)
        dummy = torch.zeros(2, 1)
        batch = (dummy, dummy, dummy, dummy, y_total, dummy, dummy, dummy, dummy, dummy, dummy)
        mel = MultiScaleMelLoss(sample_rate=44100)
        gen = StochasticSliceGen()

        # Baseline outer RNG sequence
        torch.manual_seed(999)
        expected_outer = torch.rand(5)

        torch.manual_seed(999)
        r1 = evaluate_validation_mel(
            net_g=gen,
            val_loader=[batch],
            mel_loss_fn=mel,
            segment_size=4096,
            hop_length=512,
            device=torch.device("cpu"),
            eval_seed=12345,
        )
        outer_after = torch.rand(5)
        self.assertTrue(torch.allclose(expected_outer, outer_after))

        # Advance outer RNG wildly; eval_seed=12345 still yields identical Mel L1
        _ = torch.randn(500)
        r2 = evaluate_validation_mel(
            net_g=gen,
            val_loader=[batch],
            mel_loss_fn=mel,
            segment_size=4096,
            hop_length=512,
            device=torch.device("cpu"),
            eval_seed=12345,
        )
        self.assertEqual(r1, r2)


if __name__ == "__main__":
    unittest.main()
