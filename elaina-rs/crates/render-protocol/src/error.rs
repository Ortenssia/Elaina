//! Protocol error type.

use thiserror::Error;

/// A result alias for protocol operations.
pub type Result<T> = std::result::Result<T, ProtocolError>;

/// Errors produced by protocol parsing, framing, and compatibility checks.
///
/// Every fault that crosses the protocol boundary is mapped to one of these
/// variants so the host can produce a structured diagnostic and decide between
/// recoverable retry, resync via a fresh [`crate::snapshot::SceneSnapshot`],
/// or shutdown.
#[derive(Debug, Error)]
pub enum ProtocolError {
    /// The frame length prefix was missing, oversized, or non-UTF-8.
    #[error("malformed frame: {0}")]
    MalformedFrame(String),
    /// The frame payload could not be deserialized as a protocol envelope.
    #[error("invalid payload: {0}")]
    InvalidPayload(String),
    /// The peer declared an incompatible major protocol version.
    #[error("incompatible protocol version: local={local:?} remote={remote:?}")]
    IncompatibleVersion {
        local: crate::envelope::ProtocolVersion,
        remote: crate::envelope::ProtocolVersion,
    },
    /// A command/event arrived with a `kind` that is unknown to this build.
    ///
    /// Unknown compatible fields are ignored; an entirely unknown kind is
    /// rejected so the host can resync rather than silently dropping state.
    #[error("unknown kind: {0}")]
    UnknownKind(String),
    /// A frame arrived out of order, duplicated, or with a stale sequence.
    #[error("sequence error: {0}")]
    Sequence(String),
    /// A frame exceeded the maximum allowed size.
    #[error("frame too large: {size} bytes (limit {limit} bytes)")]
    FrameTooLarge { size: u64, limit: u64 },
    /// A JSON (de)serialization failure escaped a more specific variant.
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
}
