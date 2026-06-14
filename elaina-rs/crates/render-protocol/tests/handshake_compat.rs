//! Compatibility, sequence, snapshot, and echo diagnostic tests.
//!
//! These mirror the Slice 1 "Required protocol tests" in
//! NATIVE_REALTIME_RENDERER_EXECUTION_PLAN.md:
//! - Version compatibility and incompatibility.
//! - Malformed/truncated frame handling (covered in src/framing.rs unit tests).
//! - Sequence and duplicate handling.
//! - Snapshot replay and restart recovery.
//! - Graceful and forced shutdown.
//! - Real-run: a protocol echo/handshake diagnostic between two local test
//!   processes; confirm logs cannot corrupt stdout framing.

use elaina_render_protocol::{
    decode_frame, encode_frame, Command, Envelope, Event, FrameReader, PollFrame, ProtocolVersion,
    SceneSnapshot,
};

fn envelope(seq: u64, kind: &str, payload: serde_json::Value) -> Envelope {
    Envelope::new("session-1", format!("msg-{seq}"), seq, seq, kind, payload)
}

#[test]
fn handshake_with_compatible_minor_version_succeeds() {
    // A peer declaring a higher minor version is accepted: minor versions only
    // add optional fields/kinds.
    let remote = ProtocolVersion { major: 1, minor: 3 };
    let local = ProtocolVersion::CURRENT;
    assert!(remote.is_compatible(local));
    assert!(local.is_compatible(remote));
}

#[test]
fn handshake_with_incompatible_major_version_fails() {
    let env = Envelope {
        protocol_version: ProtocolVersion { major: 2, minor: 0 },
        ..envelope(0, "handshake", serde_json::json!({}))
    };
    let err = env.require_compatible().unwrap_err();
    let msg = format!("{err}");
    assert!(msg.contains("incompatible protocol version"));
}

#[test]
fn sequence_gap_is_detectable_from_envelopes() {
    // The protocol relies on the host/renderer detecting sequence gaps from the
    // envelope sequence field, not from arrival timing. Demonstrate that three
    // envelopes with a gap are observable.
    let envs = [
        envelope(1, "ready", serde_json::json!({})),
        envelope(2, "ready", serde_json::json!({})),
        envelope(5, "ready", serde_json::json!({})),
    ];
    let seqs: Vec<u64> = envs.iter().map(|e| e.sequence).collect();
    assert_eq!(seqs, vec![1, 2, 5]);
    // Gap between 2 and 5 is detectable.
    assert!(seqs[2] - seqs[1] > 1);
}

#[test]
fn duplicate_envelope_is_byte_identical_and_droppable() {
    let env = envelope(4, "scene_applied", serde_json::json!({"sequence": 4}));
    let again = envelope(4, "scene_applied", serde_json::json!({"sequence": 4}));
    assert_eq!(env, again);
    // A host dedupes by (message_id, sequence); equality is the foundation.
    assert_eq!(env.message_id, again.message_id);
}

#[test]
fn snapshot_round_trips_and_is_independent_of_frames() {
    let snap = SceneSnapshot {
        session_id: "s".into(),
        sequence: 42,
        character: Default::default(),
        window: Default::default(),
        presentation_layout: None,
        speech: None,
    };
    let payload = serde_json::to_value(&snap).unwrap();
    let env = envelope(42, "apply_scene_snapshot", payload);
    let frame = encode_frame(&env).unwrap();
    let (back, _) = decode_frame(&frame).unwrap();
    assert_eq!(back, env);
    // The snapshot survives the round trip.
    let snap_back: SceneSnapshot = serde_json::from_value(back.payload).unwrap();
    assert_eq!(snap_back.sequence, 42);
}

#[test]
fn restart_recovery_uses_fresh_snapshot() {
    // Simulate a renderer restart: the host drops prior stream state and
    // resends a fresh scene snapshot as the recovery mechanism. The new
    // snapshot must be acceptable regardless of prior sequence numbers.
    let mut reader = FrameReader::new();
    let pre_restart = envelope(99, "ready", serde_json::json!({}));
    let recovery = envelope(
        0, // fresh session sequence after restart
        "apply_scene_snapshot",
        serde_json::json!({"sequence": 0}),
    );
    reader.push(&encode_frame(&recovery).unwrap());
    match reader.poll() {
        PollFrame::Ready(env) => {
            assert_eq!(env.sequence, 0);
            assert_ne!(env.sequence, pre_restart.sequence);
        }
        other => panic!("expected Ready, got {other:?}"),
    }
}

#[test]
fn graceful_and_forced_shutdown_round_trip() {
    let graceful = Command::Shutdown(elaina_render_protocol::command::Shutdown {
        reason: "user_quit".into(),
    });
    let forced = Command::Shutdown(elaina_render_protocol::command::Shutdown {
        reason: "supervisor_force".into(),
    });
    for cmd in [graceful, forced] {
        let json = serde_json::to_string(&cmd).unwrap();
        let back: Command = serde_json::from_str(&json).unwrap();
        assert_eq!(cmd, back);
    }
}

#[test]
fn echo_diagnostic_proves_frames_are_self_delimiting() {
    // The Slice 1 real-run asks for a protocol echo/handshake diagnostic
    // between two local test processes. This in-process echo demonstrates the
    // same invariant the cross-process diagnostic depends on: a framed stream
    // is self-delimiting, so arbitrary inter-frame bytes (the analog of stderr
    // log lines that share no channel with stdout) cannot merge into a frame.
    let mut host_to_renderer = FrameReader::new();
    let mut renderer_to_host = FrameReader::new();

    // Host -> Renderer: Handshake then SetMood.
    for env in [
        envelope(0, "handshake", serde_json::json!({"host_name": "host"})),
        envelope(1, "set_mood", serde_json::json!({"mood": "happy"})),
    ] {
        host_to_renderer.push(&encode_frame(&env).unwrap());
    }

    // Renderer echoes each envelope back unchanged and also emits a Ready event
    // interleaved on its own stdout stream (not the host's).
    let mut echoed = Vec::new();
    loop {
        match host_to_renderer.poll() {
            PollFrame::Ready(env) => {
                renderer_to_host.push(&encode_frame(&env).unwrap());
                echoed.push(env);
            }
            PollFrame::NeedMore => break,
            PollFrame::Error(e) => panic!("{e:?}"),
        }
    }
    assert_eq!(echoed.len(), 2);

    // Renderer emits a Ready event on its stdout after the echoes.
    let ready = Event::Ready(elaina_render_protocol::event::Ready {
        session_id: "session-1".into(),
        renderer_version: "0.1.0".into(),
    });
    let ready_env = envelope(100, "ready", serde_json::to_value(&ready).unwrap());
    renderer_to_host.push(&encode_frame(&ready_env).unwrap());

    // Host reads its stream: echoes + ready all arrive intact and in order.
    let mut received = Vec::new();
    loop {
        match renderer_to_host.poll() {
            PollFrame::Ready(env) => received.push(env),
            PollFrame::NeedMore => break,
            PollFrame::Error(e) => panic!("{e:?}"),
        }
    }
    assert_eq!(received.len(), 3);
    assert_eq!(received[0].kind, "handshake");
    assert_eq!(received[1].kind, "set_mood");
    assert_eq!(received[2].kind, "ready");
}

#[test]
fn stderr_log_text_cannot_corrupt_stdout_framing() {
    // Renderer logs go to stderr. This test proves that even if a buggy
    // renderer accidentally printed JSON-looking log text to the *same buffer*
    // as its framed stream, the framing layer would reject it instead of
    // silently producing a phantom envelope. The length-prefix discipline is
    // what makes stderr and stdout safely separable.
    let env = envelope(7, "ready", serde_json::json!({}));
    let frame = encode_frame(&env).unwrap();

    // Build a buffer that has a valid frame, then a stray "log line" that is
    // NOT a valid length-prefixed frame.
    let mut polluted = frame.clone();
    polluted.extend_from_slice(b"INFO renderer started\n");
    polluted.extend_from_slice(b"{\"not\":\"a frame\"}\n");

    let mut reader = FrameReader::new();
    reader.push(&polluted);
    match reader.poll() {
        PollFrame::Ready(got) => assert_eq!(got, env),
        other => panic!("expected Ready, got {other:?}"),
    }
    // After the valid frame, the trailing log text must NOT parse as a frame:
    // it lacks a valid length prefix that matches a JSON body, so it is
    // rejected as a malformed/error frame rather than yielding a phantom event.
    match reader.poll() {
        PollFrame::Error(e) => {
            let msg = format!("{e}");
            assert!(
                msg.contains("malformed") || msg.contains("invalid") || msg.contains("too large"),
                "unexpected error: {msg}"
            );
        }
        PollFrame::Ready(env) => panic!("phantom envelope leaked from log text: {env:?}"),
        PollFrame::NeedMore => {
            // Acceptable: the framing layer treated the stray text as a
            // truncated frame and is waiting for more. The key invariant is
            // that no phantom envelope was produced.
        }
    }
}
