//! `elaina-renderer`: the supervised renderer process binary.
//!
//! Reads length-prefixed JSON commands from stdin, writes length-prefixed
//! JSON events to stdout, and writes logs to stderr. Native rendering is
//! disabled by default; this binary is launched only when the Tauri
//! supervisor selects the `native_wgpu` backend (Slice 8).

#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

use std::io::{self, stdin, stdout};
use std::path::PathBuf;
use std::process::ExitCode;

use elaina_renderer_app::{run, run_native_supervised, HostConfig};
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

    let mut args = std::env::args_os().skip(1);
    if let Some(mode) = args.next() {
        if mode == "--native-window" {
            let Some(cache_dir) = args.next().map(PathBuf::from) else {
                eprintln!("usage: elaina-renderer --native-window <cache-v3-root>");
                return ExitCode::from(2);
            };
            return match elaina_renderer::native_window::run(&cache_dir) {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => {
                    eprintln!("native renderer failed: {error}");
                    ExitCode::from(1)
                }
            };
        }
        if mode == "--native-host" {
            let Some(cache_dir) = args.next().map(PathBuf::from) else {
                eprintln!("usage: elaina-renderer --native-host <cache-v3-root>");
                return ExitCode::from(2);
            };
            let code = run_native_supervised(
                Box::new(stdin()),
                Box::new(stdout()),
                cache_dir,
                runtime_font_path(),
                HostConfig::default(),
            );
            return ExitCode::from(code as u8);
        }
        eprintln!("unknown renderer mode: {}", mode.to_string_lossy());
        return ExitCode::from(2);
    }

    let config = HostConfig::default();
    let code = run(Box::new(stdin()), Box::new(stdout()), config);
    ExitCode::from(code as u8)
}

fn runtime_font_path() -> PathBuf {
    std::env::current_dir()
        .unwrap_or_default()
        .join("Data")
        .join("Fonts")
        .join("LXGWWenKai-Regular.ttf")
}
