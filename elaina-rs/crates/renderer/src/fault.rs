//! Structured renderer faults.

use elaina_render_protocol::event::SupportState;

/// Severity of a renderer fault. Determines whether the host retries within
/// budget, resyncs via a fresh scene snapshot, or tears the renderer down.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FaultSeverity {
    /// Retry within budget, then resync.
    Recoverable,
    /// Restart or fall back to the legacy web renderer.
    Fatal,
}

/// Stable fault codes. These map 1:1 to the protocol `RecoverableFault` /
/// `FatalFault` event payloads so diagnostics are stable across versions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FaultCode {
    /// Handshake version or capability negotiation failed.
    HandshakeFailed,
    /// GPU device or surface was lost and may recover.
    DeviceLost,
    /// A platform window capability is unavailable (transparency,
    /// always-on-top, click-through, drag). Carries a support state.
    PlatformUnsupported(SupportState),
    /// An asset failed to load or validate.
    AssetLoadFailed,
    /// An audio device vanished mid-playback.
    AudioDeviceLost,
    /// Restart storm: the supervisor exhausted its retry budget.
    RestartBudgetExhausted,
    /// Anything not covered by a stable code. The message carries detail.
    Other,
}

/// A structured fault reported to the host.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Fault {
    pub severity: FaultSeverity,
    pub code: FaultCode,
    pub message: String,
}

impl Fault {
    pub fn recoverable(code: FaultCode, message: impl Into<String>) -> Self {
        Self {
            severity: FaultSeverity::Recoverable,
            code,
            message: message.into(),
        }
    }

    pub fn fatal(code: FaultCode, message: impl Into<String>) -> Self {
        Self {
            severity: FaultSeverity::Fatal,
            code,
            message: message.into(),
        }
    }
}
