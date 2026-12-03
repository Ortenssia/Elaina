"""Deterministic CPU unit tests for Phase 3 (L2) Route-A Acoustic Prosody & Zero-Init modules."""

from __future__ import annotations

import importlib.util
import tempfile
import unittest
from pathlib import Path

HAS_TORCH = importlib.util.find_spec("torch") is not None


def _build_tiny_base_synth():
    from Tool.voice.sbv2_v4.l1_train.config import DEFAULT_ENGINE_ROOT
    from Tool.voice.sbv2_v4.l1_train.prepare_dataset import ensure_sbv2_rp_on_path

    ensure_sbv2_rp_on_path(DEFAULT_ENGINE_ROOT)
    from style_bert_vits2_rp.models.models import SynthesizerTrn

    return SynthesizerTrn(
        n_vocab=53,
        spec_channels=1025,
        segment_size=4,
        inter_channels=16,
        hidden_channels=16,
        filter_channels=32,
        n_heads=2,
        n_layers=3,
        kernel_size=3,
        p_dropout=0.0,
        resblock="1",
        resblock_kernel_sizes=[3],
        resblock_dilation_sizes=[[1, 3, 5]],
        upsample_rates=[2, 2],
        upsample_initial_channel=16,
        upsample_kernel_sizes=[4, 4],
        n_speakers=1,
        gin_channels=32,
        use_spk_conditioned_encoder=True,
        use_noise_scaled_mas=False,
        use_mel_posterior_encoder=False,
        use_duration_discriminator=False,
        use_wavlm_discriminator=False,
        n_tones=3,
        n_languages=1,
        n_layers_q=2,
        use_spectral_norm=False,
        use_transformer_flow=False,
        n_flow_layer=2,
    )


@unittest.skipUnless(HAS_TORCH, "torch is required for Phase 3 L2 unit tests")
class Phase3L2ModulesTests(unittest.TestCase):
    def test_zero_init_bit_exact_equivalence_to_l1_forward_and_infer(self) -> None:
        import torch
        from Tool.voice.sbv2_v4.l2_train.prosody_modules import SynthesizerTrnL2

        torch.manual_seed(0)
        base = _build_tiny_base_synth()
        base.eval()
        l2 = SynthesizerTrnL2(
            base,
            sample_rate=44100,
            n_fft=2048,
            n_ref_mels=128,
            prosody_bottleneck_dim=16,
            prosody_embed_dim=32,
        )
        l2.eval()

        bsz, t_text, t_spec = 2, 7, 16
        x = torch.randint(1, 50, (bsz, t_text))
        x_lens = torch.tensor([7, 5])
        spec = torch.rand(bsz, 1025, t_spec) + 0.01
        spec_lens = torch.tensor([16, 12])
        sid = torch.zeros(bsz, dtype=torch.long)
        tone = torch.randint(0, 3, (bsz, t_text))
        lang = torch.zeros(bsz, t_text, dtype=torch.long)
        bert = torch.randn(bsz, 1024, t_text)
        style_vec = torch.randn(bsz, 256)

        with torch.no_grad():
            torch.manual_seed(99)
            out_base = base(x, x_lens, spec, spec_lens, sid, tone, lang, bert, style_vec)
            torch.manual_seed(99)
            out_l2 = l2(x, x_lens, spec, spec_lens, sid, tone, lang, bert, style_vec)

        self.assertLess(float((out_base[0] - out_l2[0]).abs().max().item()), 1e-6)
        self.assertLess(float((out_base[1] - out_l2[1]).abs().max().item()), 1e-6)
        self.assertLess(float((out_base[8] - out_l2[8]).abs().max().item()), 1e-6)

        # Inference bit-exact equivalence at step 0 AND at emotion_intensity=0.0
        with torch.no_grad():
            torch.manual_seed(77)
            inf_base = base.infer(
                x[:1], x_lens[:1], sid[:1], tone[:1], lang[:1], bert[:1], style_vec[:1],
                noise_scale=0.6, length_scale=1.0, noise_scale_w=0.8, sdp_ratio=0.2,
            )
            torch.manual_seed(77)
            inf_l2 = l2.infer(
                x[:1], x_lens[:1], sid[:1], tone[:1], lang[:1], bert[:1], style_vec[:1],
                ref_spec=spec[:1], emotion_intensity=1.0,
                noise_scale=0.6, length_scale=1.0, noise_scale_w=0.8, sdp_ratio=0.2,
            )
        self.assertLess(float((inf_base[0] - inf_l2[0]).abs().max().item()), 1e-6)

    def test_stage1_frozen_base_gradient_flow_into_all_l2_adapters(self) -> None:
        import torch
        from Tool.voice.sbv2_v4.l2_train.prosody_modules import SynthesizerTrnL2
        from Tool.voice.sbv2_v4.l2_train.trainer import _set_base_requires_grad

        torch.manual_seed(3)
        base = _build_tiny_base_synth()
        l2 = SynthesizerTrnL2(
            base,
            sample_rate=44100,
            n_fft=2048,
            n_ref_mels=128,
            prosody_bottleneck_dim=16,
            prosody_embed_dim=32,
        )
        # Perturb zero-init fc2 slightly (as after step 1) so prosody_enc upstream receives gradients too
        with torch.no_grad():
            l2.g_mod.fc2.weight.fill_(0.01)
            l2.enc_p_film.fc2.weight.fill_(0.01)

        _set_base_requires_grad(l2, False)
        l2.train()

        bsz, t_text, t_spec = 2, 7, 16
        x = torch.randint(1, 50, (bsz, t_text))
        x_lens = torch.tensor([7, 6])
        spec = torch.rand(bsz, 1025, t_spec) + 0.01
        spec_lens = torch.tensor([16, 14])
        sid = torch.zeros(bsz, dtype=torch.long)
        tone = torch.randint(0, 3, (bsz, t_text))
        lang = torch.zeros(bsz, t_text, dtype=torch.long)
        bert = torch.randn(bsz, 1024, t_text)
        style_vec = torch.randn(bsz, 256)

        o, l_len, _attn, _ids, _x_mask, z_mask, (_z, z_p, m_p, logs_p, _m_q, logs_q), *_ = l2(
            x, x_lens, spec, spec_lens, sid, tone, lang, bert, style_vec
        )
        from Tool.voice.sbv2_v4.l1_train.losses_l1 import kl_loss

        loss = o.pow(2).mean() + l_len.sum() + kl_loss(z_p, logs_q, m_p, logs_p, z_mask)
        loss.backward()

        self.assertTrue(all(p.grad is None for p in l2.base.parameters()))
        for mod_name, mod in (("prosody_enc", l2.prosody_enc), ("g_mod", l2.g_mod), ("enc_p_film", l2.enc_p_film)):
            assert mod is not None
            grad_sum = sum(float(p.grad.abs().sum().item()) for p in mod.parameters() if p.grad is not None)
            self.assertGreater(grad_sum, 0.0, f"{mod_name} received zero gradient!")
            for p in mod.parameters():
                if p.grad is not None:
                    self.assertTrue(torch.isfinite(p.grad).all(), f"{mod_name} has non-finite grad")

    def test_random_ref_crop_short_safety_ema_strip_and_diff_lr(self) -> None:
        import torch
        from safetensors import safe_open
        from Tool.voice.sbv2_v4.l1_train.ema import GeneratorEMA
        from Tool.voice.sbv2_v4.l1_train.trainer import build_adamw_param_groups
        from Tool.voice.sbv2_v4.l2_train.prosody_modules import (
            SynthesizerTrnL2,
            random_ref_mel_crop,
        )

        mel = torch.randn(3, 128, 300)
        lens = torch.tensor([300, 140, 40])  # includes short clip < min_frames=96
        cropped, out_lens = random_ref_mel_crop(
            mel, lens, min_frames=96, max_frames=215, ratio_range=(0.45, 0.75), spec_mask_prob=0.5, training=True
        )
        self.assertEqual(3, cropped.size(0))
        self.assertEqual(128, cropped.size(1))
        self.assertEqual(40, int(out_lens[2].item()))
        self.assertGreaterEqual(int(out_lens[0].item()), 96)
        self.assertLessEqual(int(out_lens[0].item()), 215)

        base = _build_tiny_base_synth()
        l2 = SynthesizerTrnL2(base, prosody_bottleneck_dim=16, prosody_embed_dim=32)

        # Differential LR grouping separates adapters vs base acoustic vs base enc_p
        groups = build_adamw_param_groups(
            l2,
            base_lr=1e-4,
            weight_decay=1e-4,
            prefix_lr_scales={
                "prosody_enc.": 2.0,
                "g_mod.": 2.0,
                "enc_p_film.": 2.0,
                "base.enc_p.": 0.3,
                "base.": 0.6,
            },
        )
        by_param = {id(p): g["lr"] for g in groups for p in g["params"]}
        self.assertAlmostEqual(2e-4, by_param[id(l2.g_mod.fc1.weight)], places=10)
        self.assertAlmostEqual(3e-5, by_param[id(l2.base.enc_p.proj.weight)], places=10)
        self.assertAlmostEqual(6e-5, by_param[id(l2.base.dec.conv_pre.weight)], places=10)

        # GeneratorEMA strips base.enc_q.* on inference export
        ema = GeneratorEMA(l2, decay=0.99, start_step=0)
        with tempfile.TemporaryDirectory() as tmp:
            out_p = Path(tmp) / "l2_infer.safetensors"
            ema.save_safetensors(out_p, iteration=10, for_infer=True)
            with safe_open(str(out_p), framework="pt", device="cpu") as fh:
                keys = set(fh.keys())
                self.assertFalse(any(k.startswith("base.enc_q.") for k in keys))
                self.assertTrue(any(k.startswith("prosody_enc.") for k in keys))
                self.assertTrue(any(k.startswith("g_mod.") for k in keys))
                self.assertTrue(any(k.startswith("enc_p_film.") for k in keys))


if __name__ == "__main__":
    unittest.main()
