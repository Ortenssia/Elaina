//! Versioned envelope carried by every command and event.

use serde::{Deserialize, Serialize};

use crate::error::{ProtocolError, Result};

/// The protocol version.
///
/// The renderer protocol is additive: a minor-version bump may add commands,
/// events, or optional fields; a major-version bump is incompatible and must
/// fail the handshake with a structured diagnostic. Unknown compatible fields
/// are ignored; incompatible major versions are rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ProtocolVersion {
    pub major: u32,
    pub minor: u32,
}

impl ProtocolVersion {
    /// The current protocol version emitted by this crate.
    pub const CURRENT: Self = Self { major: 1, minor: 0 };

    /// Returns `Ok(())` when `self` can communicate with `other`.
    ///
    /// Major versions must match. A peer with a higher minor version is
    /// accepted because later minor versions only add optional fields or kinds.
    pub fn is_compatible(self, other: Self) -> bool {
        self.major == other.major
    }
}

impl Default for ProtocolVersion {
    fn default() -> Self {
        Self::CURRENT
    }
}

/// Common envelope carried by every [`crate::Command`] and [`crate::Event`].
///
/// `session_id` ties a stream of messages to a single renderer session.
/// `message_id` is a unique identifier for the message (caller-assigned).
/// `sequence` is a monotonically increasing per-stream counter used to detect
/// gaps, reordering, and duplicates. `timestamp` is a Unix-millis clock; it is
/// advisory and must not be the sole basis for ordering or lifecycle decisions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Envelope {
    pub protocol_version: ProtocolVersion,
    pub session_id: String,
    pub message_id: String,
    pub sequence: u64,
    pub timestamp: u64,
    pub kind: String,
    pub payload: serde_json::Value,
}

impl Envelope {
    /// Construct an envelope with the current protocol version and the given
    /// header fields. `payload` is the serialized kind-specific body.
    pub fn new(
        session_id: impl Into<String>,
        message_id: impl Into<String>,
        sequence: u64,
        timestamp: u64,
        kind: impl Into<String>,
        payload: serde_json::Value,
    ) -> Self {
        Self {
            protocol_version: ProtocolVersion::CURRENT,
            session_id: session_id.into(),
            message_id: message_id.into(),
            sequence,
            timestamp,
            kind: kind.into(),
            payload,
        }
    }

    /// Reject an envelope whose protocol version is incompatible with the
    /// current build. Used during handshake acceptance.
    pub fn require_compatible(&self) -> Result<()> {
        if self
            .protocol_version
            .is_compatible(ProtocolVersion::CURRENT)
        {
            Ok(())
        } else {
            Err(ProtocolError::IncompatibleVersion {
                local: ProtocolVersion::CURRENT,
                remote: self.protocol_version,
            })
        }
    }

    /// Deserialize the envelope payload as the expected typed body.
    pub fn payload_as<T: for<'de> Deserialize<'de>>(&self) -> Result<T> {
        Ok(serde_json::from_value(self.payload.clone())?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn current_is_v1_0() {
        assert_eq!(ProtocolVersion::CURRENT.major, 1);
        assert_eq!(ProtocolVersion::CURRENT.minor, 0);
    }

    #[test]
    fn same_major_is_compatible_across_minor() {
        let v1_0 = ProtocolVersion { major: 1, minor: 0 };
        let v1_5 = ProtocolVersion { major: 1, minor: 5 };
        assert!(v1_0.is_compatible(v1_5));
        assert!(v1_5.is_compatible(v1_0));
    }

    #[test]
    fn different_major_is_incompatible() {
        let v1 = ProtocolVersion { major: 1, minor: 9 };
        let v2 = ProtocolVersion { major: 2, minor: 0 };
        assert!(!v1.is_compatible(v2));
        assert!(!v2.is_compatible(v1));
    }

    #[test]
    fn require_compatible_rejects_other_major() {
        let env = Envelope {
            protocol_version: ProtocolVersion { major: 2, minor: 0 },
            session_id: "s".into(),
            message_id: "m".into(),
            sequence: 0,
            timestamp: 0,
            kind: "Handshake".into(),
            payload: serde_json::Value::Null,
        };
        assert!(env.require_compatible().is_err());
    }
}
