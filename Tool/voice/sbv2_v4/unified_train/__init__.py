"""Single-stage Unified Style-Prosody & Cumulative-Rounding Tempo package for SBV2-RP v4+."""

from .acceptance_suite import (
    ACCEPTANCE_CATEGORY_ORDER,
    CANONICAL_ELAINA_ACCEPTANCE_SUITE,
    AcceptanceItem,
    render_acceptance_html,
    stitch_two_beat_clauses,
)
from .config import UnifiedTrainConfig
from .model_unified import (
    BiasFreeZeroInitAdapter,
    SynthesizerTrnUnified,
    compute_durations_rounded,
)
from .prosody_features import (
    ACOUSTIC_FEATURE_NAMES,
    ADV_FEATURE_NAMES,
    PROSODY_DIM,
    PhysicalProsody8D,
    UnifiedProsodyProjector,
    compute_expressive_sampling_weight,
    extract_physical_prosody_8d,
)

__all__ = [
    "ACCEPTANCE_CATEGORY_ORDER",
    "ACOUSTIC_FEATURE_NAMES",
    "ADV_FEATURE_NAMES",
    "CANONICAL_ELAINA_ACCEPTANCE_SUITE",
    "PROSODY_DIM",
    "AcceptanceItem",
    "BiasFreeZeroInitAdapter",
    "PhysicalProsody8D",
    "SynthesizerTrnUnified",
    "UnifiedProsodyProjector",
    "UnifiedTrainConfig",
    "compute_durations_rounded",
    "compute_expressive_sampling_weight",
    "extract_physical_prosody_8d",
    "render_acceptance_html",
    "stitch_two_beat_clauses",
]
