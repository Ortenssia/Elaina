//! Length-prefixed JSON framing.
//!
//! The initial transport is length-prefixed JSON over child stdin/stdout.
//! Renderer logs use stderr. This framing guarantees that stderr log text can
//! never be mistaken for a framed stdout message and that truncated or
//! oversized frames are rejected rather than corrupting the stream.
//!
//! Frame layout (network byte order, little-endian length prefix):
//!
//! ```text
//! [4 bytes LE length][JSON envelope bytes]
//! ```
//!
//! The length prefix is the byte count of the JSON body, not including the
//! prefix itself.

use crate::error::{ProtocolError, Result};
use crate::Envelope;

/// Read a 4-byte little-endian length prefix from the start of `buf`.
fn read_u32_le(buf: &[u8; 4]) -> u32 {
    u32::from_le_bytes(*buf)
}

/// Write a 4-byte little-endian length prefix.
fn write_u32_le(value: u32) -> [u8; 4] {
    value.to_le_bytes()
}

/// Maximum frame body size. The semantic control protocol must never approach
/// this; rejecting oversized frames protects the host from a runaway peer.
pub const MAX_FRAME_BYTES: u64 = 8 * 1024 * 1024;

/// Serialize an envelope as a length-prefixed JSON frame ready to write to
/// stdout.
pub fn encode_frame(envelope: &Envelope) -> Result<Vec<u8>> {
    let json = serde_json::to_vec(envelope)?;
    let len = json.len() as u64;
    if len > MAX_FRAME_BYTES {
        return Err(ProtocolError::FrameTooLarge {
            size: len,
            limit: MAX_FRAME_BYTES,
        });
    }
    let mut out = Vec::with_capacity(4 + json.len());
    out.extend_from_slice(&write_u32_le(json.len() as u32));
    out.extend_from_slice(&json);
    Ok(out)
}

/// Decode a single length-prefixed frame from the given byte slice. Returns the
/// parsed envelope and the number of bytes consumed.
///
/// Use [`FrameReader`] for streaming reads; this function is for self-contained
/// buffers and tests.
pub fn decode_frame(buf: &[u8]) -> Result<(Envelope, usize)> {
    if buf.len() < 4 {
        return Err(ProtocolError::MalformedFrame(
            "missing length prefix".into(),
        ));
    }
    let mut prefix = [0u8; 4];
    prefix.copy_from_slice(&buf[..4]);
    let len = read_u32_le(&prefix) as usize;
    if len as u64 > MAX_FRAME_BYTES {
        return Err(ProtocolError::FrameTooLarge {
            size: len as u64,
            limit: MAX_FRAME_BYTES,
        });
    }
    let needed = 4usize
        .checked_add(len)
        .ok_or_else(|| ProtocolError::MalformedFrame("length prefix overflow".into()))?;
    if buf.len() < needed {
        return Err(ProtocolError::MalformedFrame(format!(
            "truncated frame: have {have} bytes, need {needed}",
            have = buf.len()
        )));
    }
    let body = &buf[4..needed];
    let envelope: Envelope = serde_json::from_slice(body)
        .map_err(|e| ProtocolError::InvalidPayload(format!("envelope json: {e}")))?;
    Ok((envelope, needed))
}

/// A streaming reader that accumulates bytes and yields complete envelopes.
///
/// Use this against the host's or renderer's stdout. It never blocks; feed it
/// bytes as they arrive and call [`FrameReader::poll`] until it returns
/// [`PollFrame::NeedMore`].
pub struct FrameReader {
    buf: Vec<u8>,
}

impl Default for FrameReader {
    fn default() -> Self {
        Self::new()
    }
}

impl FrameReader {
    pub fn new() -> Self {
        Self { buf: Vec::new() }
    }

    /// Append freshly-read bytes.
    pub fn push(&mut self, bytes: &[u8]) {
        self.buf.extend_from_slice(bytes);
    }

    /// Attempt to decode the next complete frame.
    pub fn poll(&mut self) -> PollFrame {
        match decode_frame(&self.buf) {
            Ok((envelope, consumed)) => {
                self.buf.drain(..consumed);
                PollFrame::Ready(envelope)
            }
            Err(ProtocolError::MalformedFrame(reason)) if reason.starts_with("truncated frame") => {
                // Need more bytes to complete the frame.
                PollFrame::NeedMore
            }
            Err(ProtocolError::MalformedFrame(reason)) if reason == "missing length prefix" => {
                PollFrame::NeedMore
            }
            Err(e) => {
                // Non-recoverable framing error; drop the buffer to avoid
                // re-reading garbage. The host should resync via a fresh
                // scene snapshot or restart the renderer.
                self.buf.clear();
                PollFrame::Error(e)
            }
        }
    }
}

#[derive(Debug)]
pub enum PollFrame {
    Ready(Envelope),
    NeedMore,
    Error(ProtocolError),
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::envelope::ProtocolVersion;

    fn sample_envelope(seq: u64) -> Envelope {
        Envelope::new(
            "session-1",
            format!("msg-{seq}"),
            seq,
            1_700_000_000_000 + seq,
            "handshake",
            serde_json::json!({ "host_name": "elaina-tauri" }),
        )
    }

    #[test]
    fn encode_then_decode_round_trips() {
        let env = sample_envelope(3);
        let frame = encode_frame(&env).unwrap();
        let (back, consumed) = decode_frame(&frame).unwrap();
        assert_eq!(consumed, frame.len());
        assert_eq!(back, env);
        assert_eq!(back.protocol_version, ProtocolVersion::CURRENT);
    }

    #[test]
    fn decode_rejects_truncated_frame() {
        let env = sample_envelope(1);
        let frame = encode_frame(&env).unwrap();
        let (truncated, _) = frame.split_at(frame.len() - 5);
        let err = decode_frame(truncated).unwrap_err();
        assert!(matches!(err, ProtocolError::MalformedFrame(_)));
    }

    #[test]
    fn decode_rejects_oversized_length() {
        // Forge a length prefix above the limit.
        let mut bad = Vec::new();
        bad.extend_from_slice(&write_u32_le((MAX_FRAME_BYTES + 1) as u32));
        bad.extend_from_slice(b"{}");
        let err = decode_frame(&bad).unwrap_err();
        assert!(matches!(err, ProtocolError::FrameTooLarge { .. }));
    }

    #[test]
    fn decode_rejects_invalid_payload() {
        let mut bad = Vec::new();
        let body = b"not json at all";
        bad.extend_from_slice(&write_u32_le(body.len() as u32));
        bad.extend_from_slice(body);
        let err = decode_frame(&bad).unwrap_err();
        assert!(matches!(err, ProtocolError::InvalidPayload(_)));
    }

    #[test]
    fn frame_reader_yields_envelopes_in_order() {
        let mut reader = FrameReader::new();
        let mut combined = Vec::new();
        for seq in 0..3u64 {
            combined.extend(encode_frame(&sample_envelope(seq)).unwrap());
        }
        reader.push(&combined);
        let mut got = Vec::new();
        loop {
            match reader.poll() {
                PollFrame::Ready(env) => got.push(env),
                PollFrame::NeedMore => break,
                PollFrame::Error(e) => panic!("unexpected error: {e:?}"),
            }
        }
        assert_eq!(got.len(), 3);
        assert_eq!(got[0].sequence, 0);
        assert_eq!(got[1].sequence, 1);
        assert_eq!(got[2].sequence, 2);
    }

    #[test]
    fn frame_reader_handles_partial_arrival() {
        let mut reader = FrameReader::new();
        let frame = encode_frame(&sample_envelope(9)).unwrap();
        let (a, b) = frame.split_at(frame.len() / 2);
        reader.push(a);
        match reader.poll() {
            PollFrame::NeedMore => {}
            other => panic!("expected NeedMore, got {other:?}"),
        }
        reader.push(b);
        match reader.poll() {
            PollFrame::Ready(env) => assert_eq!(env.sequence, 9),
            other => panic!("expected Ready, got {other:?}"),
        }
        match reader.poll() {
            PollFrame::NeedMore => {}
            other => panic!("expected NeedMore after drain, got {other:?}"),
        }
    }
}
