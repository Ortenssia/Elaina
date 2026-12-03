"""Phase 2 (L1) inference-compatible training upgrades for Style-Bert-VITS2-RP v4."""

from .config import Phase2L1Config, build_rp_v3_config_dict
from .discriminators import MultiResolutionDiscriminator, SpectrogramDiscriminator
from .ema import GeneratorEMA
from .losses_l1 import (
    MultiScaleMelLoss,
    discriminator_loss,
    feature_matching_loss,
    generator_loss,
    kl_loss,
    masked_duration_disc_loss,
    masked_duration_gen_loss,
    warmup_weight,
)

__all__ = [
    "GeneratorEMA",
    "MultiResolutionDiscriminator",
    "MultiScaleMelLoss",
    "Phase2L1Config",
    "SpectrogramDiscriminator",
    "build_rp_v3_config_dict",
    "discriminator_loss",
    "feature_matching_loss",
    "generator_loss",
    "kl_loss",
    "masked_duration_disc_loss",
    "masked_duration_gen_loss",
    "warmup_weight",
]
