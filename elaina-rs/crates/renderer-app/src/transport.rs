//! Process transport: length-prefixed JSON over stdin/stdout, logs on stderr.
//!
//! This module is the only place in the renderer-app that touches stdio. The
//! `RendererCore` lives in `elaina-renderer` and never performs IO; it calls
//! the [`TransportHost`] callback, which writes framed envelopes to stdout
//! under a mutex. Logs go through `tracing` to stderr, so they can never
//! corrupt the stdout framing stream (proven by the protocol crate's
//! `stderr_log_text_cannot_corrupt_stdout_framing` test).

use std::io::{self, BufReader, Read, Write};
use std::sync::Mutex;

use elaina_render_protocol::envelope::ProtocolVersion;
use elaina_render_protocol::event::{CapabilitySnapshot, Event, Metrics, ShutdownComplete};
use elaina_render_protocol::framing::{encode_frame, FrameReader, PollFrame};
use elaina_render_protocol::{Envelope, EventKind};
use elaina_renderer::fault::Fault;
use elaina_renderer::host::HostCallback;
use tracing::{info, warn};

/// Writer side of the transport. Owns the stdout lock so frames are never
/// interleaved.
pub struct TransportWriter {
    stdout: Mutex<Box<dyn Write + Send>>,
}

impl TransportWriter {
    pub fn new(stdout: Box<dyn Write + Send>) -> Self {
        Self {
            stdout: Mutex::new(stdout),
        }
    }

    /// Send a typed event as a framed envelope.
    pub fn send_event(&self, seq: u64, session_id: &str, event: &Event) -> io::Result<()> {
        let (kind, payload) = event_to_envelope(event);
        let env = Envelope::new(
            session_id,
            format!("evt-{seq}"),
            seq,
            now_ms(),
            kind,
            payload,
        );
        let frame = match encode_frame(&env) {
            Ok(f) => f,
            Err(e) => {
                warn!(error = %e, "failed to encode event frame");
                return Err(io::Error::new(io::ErrorKind::InvalidData, e.to_string()));
            }
        };
        let mut out = self.stdout.lock().unwrap();
        out.write_all(&frame)?;
        out.flush()?;
        Ok(())
    }
}

/// [`HostCallback`] that forwards core notifications to the process transport.
/// This is how the deployment-neutral `RendererCore` reaches the host without
/// depending on transport itself.
pub struct TransportHost {
    writer: std::sync::Arc<TransportWriter>,
    session_id: String,
    sequence: Mutex<u64>,
}

impl TransportHost {
    pub fn new(writer: std::sync::Arc<TransportWriter>, session_id: String) -> Self {
        Self {
            writer,
            session_id,
            sequence: Mutex::new(0),
        }
    }

    fn next_seq(&self) -> u64 {
        let mut s = self.sequence.lock().unwrap();
        *s += 1;
        *s
    }

    fn emit(&self, event: Event) {
        let seq = self.next_seq();
        if let Err(e) = self.writer.send_event(seq, &self.session_id, &event) {
            warn!(error = %e, "failed to emit event");
        }
    }

    /// Emit a typed renderer event from a host-owned platform adapter.
    pub fn emit_event(&self, event: Event) {
        self.emit(event);
    }
}

impl HostCallback for TransportHost {
    fn on_ready(&self, session_id: &str, renderer_version: &str) {
        info!(session_id, renderer_version, "renderer ready");
        self.emit(Event::Ready(elaina_render_protocol::event::Ready {
            session_id: session_id.to_string(),
            renderer_version: renderer_version.to_string(),
        }));
    }

    fn on_capability_snapshot(&self, snapshot: &CapabilitySnapshot) {
        self.emit(Event::CapabilitySnapshot(snapshot.clone()));
    }

    fn on_metrics(&self, metrics: &Metrics) {
        self.emit(Event::Metrics(metrics.clone()));
    }

    fn on_fault(&self, fault: &Fault) {
        let event = Event::RecoverableFault(elaina_render_protocol::event::Fault {
            code: format!("{:?}", fault.code),
            message: fault.message.clone(),
            recoverable: matches!(
                fault.severity,
                elaina_renderer::fault::FaultSeverity::Recoverable
            ),
        });
        self.emit(event);
    }

    fn on_shutdown(&self, reason: &str) {
        info!(reason, "renderer shutdown");
        self.emit(Event::ShutdownComplete(ShutdownComplete {
            reason: reason.to_string(),
        }));
    }
}

/// Reader side of the transport. Reads framed envelopes from a `Read` (the
/// child's stdin pipe from the host's perspective; the renderer's stdin).
pub struct TransportReader<R: Read> {
    reader: BufReader<R>,
    frame_reader: FrameReader,
}

impl<R: Read> TransportReader<R> {
    pub fn new(reader: R) -> Self {
        Self {
            reader: BufReader::new(reader),
            frame_reader: FrameReader::new(),
        }
    }

    /// Block until one envelope arrives or the stream ends.
    pub fn read_envelope(&mut self) -> io::Result<Option<Envelope>> {
        let mut buf = [0u8; 8192];
        loop {
            // First, try to decode from the buffer we already have.
            match self.frame_reader.poll() {
                PollFrame::Ready(env) => return Ok(Some(env)),
                PollFrame::NeedMore => {}
                PollFrame::Error(e) => {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        format!("framing error: {e}"),
                    ));
                }
            }
            let n = self.reader.read(&mut buf)?;
            if n == 0 {
                // Stream ended; surface any leftover as EOF.
                return Ok(None);
            }
            self.frame_reader.push(&buf[..n]);
        }
    }
}

/// Map a typed [`Event`] to its envelope `(kind, payload)` pair.
fn event_to_envelope(event: &Event) -> (EventKind, serde_json::Value) {
    // Serialize the internally-tagged enum, then split kind/payload so the
    // envelope carries them as separate fields.
    let value: serde_json::Value = serde_json::to_value(event).expect("event serializable");
    let obj = value.as_object().expect("event is object");
    let kind = obj
        .get("kind")
        .and_then(|v| v.as_str())
        .unwrap_or("unknown");
    let payload = obj
        .get("payload")
        .cloned()
        .unwrap_or(serde_json::Value::Null);
    // Map the serde tag back to the static kind label. For the events emitted
    // by the transport host this is always one of the known labels.
    let static_kind: EventKind = match kind {
        "ready" => elaina_render_protocol::event::kind::READY,
        "capability_snapshot" => elaina_render_protocol::event::kind::CAPABILITY_SNAPSHOT,
        "scene_applied" => elaina_render_protocol::event::kind::SCENE_APPLIED,
        "character_loaded" => elaina_render_protocol::event::kind::CHARACTER_LOADED,
        "hit" => elaina_render_protocol::event::kind::HIT,
        "drag_started" => elaina_render_protocol::event::kind::DRAG_STARTED,
        "drag_moved" => elaina_render_protocol::event::kind::DRAG_MOVED,
        "drag_finished" => elaina_render_protocol::event::kind::DRAG_FINISHED,
        "speech_started" => elaina_render_protocol::event::kind::SPEECH_STARTED,
        "speech_segment_started" => elaina_render_protocol::event::kind::SPEECH_SEGMENT_STARTED,
        "speech_segment_finished" => elaina_render_protocol::event::kind::SPEECH_SEGMENT_FINISHED,
        "speech_progress" => elaina_render_protocol::event::kind::SPEECH_PROGRESS,
        "speech_finished" => elaina_render_protocol::event::kind::SPEECH_FINISHED,
        "speech_stopped" => elaina_render_protocol::event::kind::SPEECH_STOPPED,
        "metrics" => elaina_render_protocol::event::kind::METRICS,
        "recoverable_fault" => elaina_render_protocol::event::kind::RECOVERABLE_FAULT,
        "fatal_fault" => elaina_render_protocol::event::kind::FATAL_FAULT,
        "shutdown_complete" => elaina_render_protocol::event::kind::SHUTDOWN_COMPLETE,
        _ => "unknown",
    };
    (static_kind, payload)
}

fn now_ms() -> u64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Validate a handshake envelope. Returns the session id to use.
pub fn validate_handshake(env: &Envelope) -> Result<String, String> {
    env.require_compatible()
        .map_err(|e| format!("handshake: {e}"))?;
    if env.kind != "handshake" {
        return Err(format!("expected handshake, got kind={}", env.kind));
    }
    let session_id = env
        .payload
        .get("session_id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "handshake missing session_id".to_string())?
        .to_string();
    Ok(session_id)
}

/// Re-export the protocol version for the host's handshake construction.
pub fn current_protocol_version() -> ProtocolVersion {
    ProtocolVersion::CURRENT
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn reader_writes_round_trip_through_bytes() {
        // Build a handshake envelope, frame it, feed it to a reader, decode it.
        let env = Envelope::new(
            "s1",
            "m1",
            1,
            123,
            "handshake",
            serde_json::json!({"session_id": "s1"}),
        );
        let frame = encode_frame(&env).unwrap();
        let mut reader = TransportReader::new(Cursor::new(frame));
        let back = reader.read_envelope().unwrap().expect("an envelope");
        assert_eq!(back, env);
    }

    #[test]
    fn validate_handshake_rejects_wrong_kind() {
        let env = Envelope::new(
            "s1",
            "m1",
            1,
            1,
            "ready",
            serde_json::json!({"session_id": "s1"}),
        );
        assert!(validate_handshake(&env).is_err());
    }

    #[test]
    fn validate_handshake_rejects_missing_session_id() {
        let env = Envelope::new("s1", "m1", 1, 1, "handshake", serde_json::json!({}));
        assert!(validate_handshake(&env).is_err());
    }
}
