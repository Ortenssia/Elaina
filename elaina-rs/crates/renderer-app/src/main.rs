//! `elaina-renderer`: the supervised renderer process binary.
//!
//! Reads length-prefixed JSON commands from stdin, writes length-prefixed
//! JSON events to stdout, and writes logs to stderr. Native rendering is
//! disabled by default; this binary is launched only when the Tauri
//! supervisor selects the `native_wgpu` backend (Slice 8).

use std::io::{self, stdin, stdout};
use std::process::ExitCode;

use elaina_renderer_app::{run, HostConfig};
use tracing_subscriber::EnvFilter;

fn main() -> ExitCode {
    // Initialize tracing to stderr only. Never stdout: stdout is the framed
    // transport and logs would corrupt it.
    tracing_subscriber::fmt()
        .with_writer(io::stderr)
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .with_target(false)
        .try_init()
        .ok();

    let config = HostConfig::default();
    let code = run(Box::new(stdin()), Box::new(stdout()), config);
    ExitCode::from(code as u8)
}
