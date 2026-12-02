//! Pure Tier 0–1 ambient perception contracts: OS signals, privacy redaction,
//! zero-token local `MomentDetector`, and rolling `SharedContextStream`.

pub mod moment;
pub mod privacy;
pub mod shared_context;
pub mod signal;

pub use moment::{MomentDetector, MomentEvent, MomentKind};
pub use privacy::{sanitize_sample, PrivacyGuard};
pub use shared_context::{OpenThread, SharedContextStream};
pub use signal::{ActivityKind, AmbientSignal, MediaTrackInfo, RawEnvironmentSample, SensorSupport};
