//! Slice 2 host lifecycle integration test.
//!
//! Drives the process host against a synthetic stdin containing a valid
//! handshake followed by a shutdown, captures stdout, and asserts the host
//! emits the Ready + CapabilitySnapshot + ShutdownComplete event sequence and
//! exits cleanly. This is the in-process analog of the Slice 2 real-run
//! "launch Tauri with native renderer diagnostics enabled" scenario for the
//! parts that do not require a real GPU/window.

use std::io::{Cursor, Read, Write};
use std::sync::Mutex;

use elaina_render_protocol::envelope::ProtocolVersion;
use elaina_render_protocol::framing::{encode_frame, FrameReader, PollFrame};
use elaina_render_protocol::{Envelope, Event};
use elaina_renderer_app::{run, HostConfig};

/// A sink that captures written bytes for later framing inspection.
struct CapturingWriter {
    buf: Mutex<Vec<u8>>,
}

impl CapturingWriter {
    fn new() -> Self {
        Self {
            buf: Mutex::new(Vec::new()),
        }
    }
}

impl Write for CapturingWriter {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.buf.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn handshake_envelope() -> Envelope {
    Envelope::new(
        "test-session",
        "test-handshake",
        1,
        0,
        "handshake",
        serde_json::json!({
            "session_id": "test-session",
            "protocol_version": {
                "major": ProtocolVersion::CURRENT.major,
                "minor": ProtocolVersion::CURRENT.minor,
            },
            "host_name": "test",
            "host_version": "test",
        }),
    )
}

fn shutdown_envelope() -> Envelope {
    Envelope::new(
        "test-session",
        "test-shutdown",
        2,
        0,
        "shutdown",
        serde_json::json!({ "reason": "test_complete" }),
    )
}

#[test]
fn host_completes_handshake_ready_capabilities_shutdown() {
    let mut stdin_bytes = Vec::new();
    stdin_bytes.extend(encode_frame(&handshake_envelope()).unwrap());
    stdin_bytes.extend(encode_frame(&shutdown_envelope()).unwrap());

    let capture = std::sync::Arc::new(CapturingWriter::new());
    let capture_writer = CaptureClone {
        inner: capture.clone(),
    };

    let code = run(
        Box::new(Cursor::new(stdin_bytes)),
        Box::new(capture_writer),
        HostConfig::default(),
    );
    assert_eq!(code, 0, "host should exit cleanly on shutdown");

    // Drain captured stdout bytes and decode the event stream.
    let written = capture.buf.lock().unwrap().clone();
    let mut reader = FrameReader::new();
    reader.push(&written);
    let mut kinds = Vec::new();
    loop {
        match reader.poll() {
            PollFrame::Ready(env) => {
                let event: Event = serde_json::from_value(event_value(&env)).unwrap();
                kinds.push(event_kind(&event));
            }
            PollFrame::NeedMore => break,
            PollFrame::Error(e) => panic!("framing error: {e:?}"),
        }
    }

    // Expect at least Ready + CapabilitySnapshot + ShutdownComplete.
    let has_ready = kinds.iter().any(|k| *k == "ready");
    let has_cap = kinds.iter().any(|k| *k == "capability_snapshot");
    let has_shutdown = kinds.iter().any(|k| *k == "shutdown_complete");
    assert!(has_ready, "missing Ready event; got {kinds:?}");
    assert!(has_cap, "missing CapabilitySnapshot event; got {kinds:?}");
    assert!(
        has_shutdown,
        "missing ShutdownComplete event; got {kinds:?}"
    );
}

fn event_value(env: &Envelope) -> serde_json::Value {
    serde_json::json!({ "kind": env.kind, "payload": env.payload.clone() })
}

fn event_kind(event: &Event) -> &'static str {
    match event {
        Event::Ready(_) => "ready",
        Event::CapabilitySnapshot(_) => "capability_snapshot",
        Event::SceneApplied(_) => "scene_applied",
        Event::CharacterLoaded(_) => "character_loaded",
        Event::Hit(_) => "hit",
        Event::DragStarted(_) => "drag_started",
        Event::DragMoved(_) => "drag_moved",
        Event::DragFinished(_) => "drag_finished",
        Event::PresentationLayoutChanged(_) => "presentation_layout_changed",
        Event::SpeechStarted(_) => "speech_started",
        Event::SpeechSegmentStarted(_) => "speech_segment_started",
        Event::SpeechSegmentFinished(_) => "speech_segment_finished",
        Event::SpeechProgress(_) => "speech_progress",
        Event::SpeechFinished(_) => "speech_finished",
        Event::SpeechStopped(_) => "speech_stopped",
        Event::Metrics(_) => "metrics",
        Event::RecoverableFault(_) => "recoverable_fault",
        Event::FatalFault(_) => "fatal_fault",
        Event::ShutdownComplete(_) => "shutdown_complete",
    }
}

/// A Write adapter that forwards into a shared [`CapturingWriter`].
struct CaptureClone {
    inner: std::sync::Arc<CapturingWriter>,
}

impl Write for CaptureClone {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.inner.buf.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[test]
fn host_reports_handshake_failure_for_wrong_kind() {
    let bad = Envelope::new(
        "test-session",
        "bad",
        1,
        0,
        "ready", // wrong kind for a first message
        serde_json::json!({ "session_id": "test-session" }),
    );
    let mut stdin_bytes = Vec::new();
    stdin_bytes.extend(encode_frame(&bad).unwrap());

    let capture = std::sync::Arc::new(CapturingWriter::new());
    let capture_writer = CaptureClone {
        inner: capture.clone(),
    };
    let code = run(
        Box::new(Cursor::new(stdin_bytes)),
        Box::new(capture_writer),
        HostConfig::default(),
    );
    assert_eq!(code, 15, "wrong-kind handshake should exit 15");

    // Confirm a recoverable/fatal fault event was emitted before exit.
    let written = capture.buf.lock().unwrap().clone();
    let mut reader = FrameReader::new();
    reader.push(&written);
    let mut saw_fault = false;
    loop {
        match reader.poll() {
            PollFrame::Ready(env) => {
                if env.kind == "recoverable_fault" || env.kind == "fatal_fault" {
                    saw_fault = true;
                }
            }
            PollFrame::NeedMore => break,
            PollFrame::Error(e) => panic!("framing error: {e:?}"),
        }
    }
    assert!(saw_fault, "expected a fault event for bad handshake");
}

// Read trait is required by run(); ensure it's imported even if unused.
#[allow(dead_code)]
fn _assert_read_bound<R: Read>(_r: R) {}
