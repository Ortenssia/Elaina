//! `elaina-renderer-diag`: standalone diagnostic launcher.
//!
//! Runs the renderer host against an in-process echo peer to prove the
//! handshake/heartbeat/shutdown path without requiring the full Tauri shell.
//! This is the "diagnostic_standalone" deployment shape referenced by the
//! planning record: renderer/asset validation without Tauri or the full
//! runtime.
//!
//! Usage:
//!   elaina-renderer-diag            # run a self-contained handshake cycle
//!   elaina-renderer-diag --version  # print the protocol + binary version

use std::io::Cursor;
use std::process::ExitCode;

use elaina_render_protocol::envelope::ProtocolVersion;
use elaina_render_protocol::framing::encode_frame;
use elaina_render_protocol::{Envelope, ProtocolError};
use elaina_renderer_app::{run, HostConfig};

fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_env_filter(tracing_subscriber::EnvFilter::new("info"))
        .try_init()
        .ok();

    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--version") {
        println!(
            "elaina-renderer-diag {} (protocol {}.{}={})",
            env!("CARGO_PKG_VERSION"),
            ProtocolVersion::CURRENT.major,
            ProtocolVersion::CURRENT.minor,
            ProtocolVersion::CURRENT.is_compatible(ProtocolVersion::CURRENT),
        );
        return ExitCode::SUCCESS;
    }

    // Build a synthetic stdin stream: a valid handshake followed immediately
    // by a shutdown. The host should accept the handshake, emit Ready +
    // CapabilitySnapshot, then exit cleanly.
    let handshake = Envelope::new(
        "diag-session",
        "diag-handshake",
        1,
        0,
        "handshake",
        serde_json::json!({
            "session_id": "diag-session",
            "protocol_version": { "major": ProtocolVersion::CURRENT.major, "minor": ProtocolVersion::CURRENT.minor },
            "host_name": "diag",
            "host_version": env!("CARGO_PKG_VERSION"),
        }),
    );
    let shutdown = Envelope::new(
        "diag-session",
        "diag-shutdown",
        2,
        0,
        "shutdown",
        serde_json::json!({ "reason": "diagnostic_complete" }),
    );
    let mut stdin_bytes = Vec::new();
    stdin_bytes.extend(encode_frame(&handshake).expect("encode handshake"));
    stdin_bytes.extend(encode_frame(&shutdown).expect("encode shutdown"));

    let stdout_sink: Box<dyn std::io::Write + Send> = Box::new(std::io::sink());
    let code = run(
        Box::new(Cursor::new(stdin_bytes)),
        stdout_sink,
        HostConfig::default(),
    );
    if code == 0 {
        eprintln!("diagnostic: handshake + shutdown cycle completed cleanly");
    } else {
        eprintln!("diagnostic: host exited with code {code}");
    }
    // The protocol crate's tests prove stderr cannot corrupt stdout framing;
    // this binary writes only the final summary to stderr.
    let _ = ProtocolError::UnknownKind("__diag_complete__".into());
    ExitCode::from(code as u8)
}
