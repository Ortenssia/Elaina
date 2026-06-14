//! `elaina-renderer-app`: thin default process host for the Elaina native
//! renderer.
//!
//! This crate owns the renderer process lifecycle, the stdin/stdout
//! length-prefixed JSON transport, structured faults, heartbeat, shutdown,
//! and the diagnostic CLI. It depends on [`elaina-renderer`] (the
//! deployment-neutral core) and [`elaina-render-protocol`], but **not** on
//! Tauri, GPU crates, or platform-window crates. Those arrive behind adapters
//! in later slices.
//!
//! Transport: length-prefixed JSON over stdin/stdout. Logs go to stderr. The
//! protocol crate proves that stderr text cannot corrupt stdout framing.

pub mod host;
pub mod transport;

pub use host::{run, run_native_supervised, HostConfig};
pub use transport::{current_protocol_version, TransportHost, TransportReader, TransportWriter};
