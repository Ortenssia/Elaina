//! Native renderer supervisor.
//!
//! This module owns the Tauri-side supervision of the native renderer host
//! process: host-binary discovery, target-triple-aware packaging, protocol
//! handshake framing, process health and restart backoff, scene snapshot
//! replay, metrics forwarding, backend selection and legacy fallback, and
//! shutdown coordination.
//!
//! **Slice 2 scope**: this module declares the supervisor surface and the
//! portable host-binary resolver, and is feature-gated behind
//! `native-renderer` so the default build (which keeps `legacy_web` as the
//! production backend) does not include it. Native rendering is therefore
//! disabled by default. Actual process spawning, IPC framing, restart
//! backoff, and legacy fallback are wired in Slice 8 against this surface.
//!
//! See:
//! - `Docs/programs/NATIVE_REALTIME_RENDERER_EXECUTION_PLAN.md` (Slices 2, 8)
//! - `Docs/reference/RENDERER_DEPENDENCY_POLICY.md`

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use elaina_render_protocol::envelope::ProtocolVersion;
use tokio::process::Command;

/// Selected renderer backend. Mirrors the planned
/// `companion.renderer_backend` setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RendererBackend {
    /// Current WebView + React + Canvas2D path. Production default until the
    /// native acceptance gates close.
    LegacyWeb,
    /// Native `wgpu` renderer in a supervised host process.
    NativeWgpu,
}

impl Default for RendererBackend {
    fn default() -> Self {
        // The default MUST remain LegacyWeb until Slice 10 closes all native
        // acceptance gates. Never change this default without an explicit
        // product-owner sign-off recorded in the planning record.
        RendererBackend::LegacyWeb
    }
}

/// Supervisor configuration. The host binary path is resolved at runtime from
/// the project root; it is never hard-coded.
#[derive(Debug, Clone)]
pub struct SupervisorConfig {
    /// Backend selected for this run.
    pub backend: RendererBackend,
    /// Maximum renderer restart attempts before falling back to legacy.
    pub max_restarts: u32,
    /// Protocol version the supervisor will offer during handshake.
    pub protocol_version: ProtocolVersion,
}

impl Default for SupervisorConfig {
    fn default() -> Self {
        Self {
            backend: RendererBackend::default(),
            max_restarts: 3,
            protocol_version: ProtocolVersion::CURRENT,
        }
    }
}

/// Resolve the native renderer host binary for the current target triple.
///
/// The host binary is packaged alongside the Tauri shell as a target-triple
/// specific artifact. The expected layout is:
///
/// ```text
/// <runtime_root>/renderer/elaina-renderer-<host-triple><exe-suffix>
/// ```
///
/// `<runtime_root>` is supplied by the caller (resolved through the runtime's
/// portable path helpers) and `<host-triple>` is derived from
/// [`host_triple`]. No absolute workspace path is embedded.
pub fn resolve_host_binary(runtime_root: &Path) -> PathBuf {
    let mut path = runtime_root.to_path_buf();
    path.push("renderer");
    let triple = host_triple();
    let exe = std::env::consts::EXE_SUFFIX;
    path.push(format!("elaina-renderer-{triple}{exe}"));
    path
}

/// Resolve the first runnable renderer host candidate.
///
/// Packaged builds use the target-triple-specific `renderer/` artifact.
/// Development builds fall back to the active Cargo profile under the
/// discovered project root.
pub fn resolve_existing_host_binary(runtime_root: &Path) -> Option<PathBuf> {
    host_binary_candidates(runtime_root)
        .into_iter()
        .find(|path| path.is_file())
}

fn host_binary_candidates(runtime_root: &Path) -> Vec<PathBuf> {
    let profile = if cfg!(debug_assertions) {
        "debug"
    } else {
        "release"
    };
    let executable = format!("elaina-renderer{}", std::env::consts::EXE_SUFFIX);
    vec![
        resolve_host_binary(runtime_root),
        runtime_root
            .join("elaina-rs")
            .join("target")
            .join(profile)
            .join(&executable),
        runtime_root.join("target").join(profile).join(&executable),
    ]
}

/// Return the host target triple this supervisor was built for, derived at
/// runtime from the compiled-in `std::env::consts` rather than from
/// `env!("TARGET")` (which is not reliably available to `env!` under every
/// cargo invocation). Used for target-triple-aware packaging so a Windows
/// supervisor never tries to launch a Linux renderer binary.
pub fn host_triple() -> &'static str {
    // Map the std platform constants onto the canonical Rust target triples
    // the build/packaging pipeline uses. Add rows here when new targets are
    // validated; do not silently fall back to a wrong triple.
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => "x86_64-pc-windows-msvc",
        ("windows", "aarch64") => "aarch64-pc-windows-msvc",
        ("linux", "x86_64") => "x86_64-unknown-linux-gnu",
        ("linux", "aarch64") => "aarch64-unknown-linux-gnu",
        ("macos", "x86_64") => "x86_64-apple-darwin",
        ("macos", "aarch64") => "aarch64-apple-darwin",
        _ => "unknown-target",
    }
}

/// Supervisor surface. Slice 8 fills in the spawn/restart/forward behavior.
pub struct RendererSupervisor {
    config: SupervisorConfig,
}

impl RendererSupervisor {
    pub fn new(config: SupervisorConfig) -> Self {
        Self { config }
    }

    /// Selected backend.
    pub fn backend(&self) -> RendererBackend {
        self.config.backend
    }

    /// Whether the supervisor is enabled (i.e. native rendering is selected
    /// and the feature is compiled in). The Tauri shell checks this before
    /// attempting to spawn the renderer host.
    pub fn is_enabled(&self) -> bool {
        matches!(self.config.backend, RendererBackend::NativeWgpu)
    }

    /// Return the runtime configuration.
    pub fn config(&self) -> &SupervisorConfig {
        &self.config
    }
}

/// Supervise the real native-window renderer until its restart budget is
/// exhausted or the owning Tauri runtime drops this task.
///
/// `kill_on_drop(true)` guarantees that exiting the shell does not orphan a
/// realtime renderer process. Protocol routing and snapshot replay are added
/// on top of this process lifecycle in the next integration sub-slice.
pub async fn supervise_native_window(
    config: SupervisorConfig,
    runtime_root: PathBuf,
    cache_dir: PathBuf,
) {
    if !matches!(config.backend, RendererBackend::NativeWgpu) {
        return;
    }

    let Some(host_binary) = resolve_existing_host_binary(&runtime_root) else {
        tracing::error!(
            runtime_root = %runtime_root.display(),
            "native renderer host binary not found"
        );
        return;
    };

    let mut restart_count = 0u32;
    loop {
        tracing::info!(
            host = %host_binary.display(),
            cache_dir = %cache_dir.display(),
            restart_count,
            "starting native renderer"
        );
        let child = Command::new(&host_binary)
            .arg("--native-window")
            .arg(&cache_dir)
            .current_dir(&runtime_root)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::inherit())
            .kill_on_drop(true)
            .spawn();

        let mut child = match child {
            Ok(child) => child,
            Err(error) => {
                tracing::error!(%error, "failed to spawn native renderer");
                return;
            }
        };

        let status = match child.wait().await {
            Ok(status) => status,
            Err(error) => {
                tracing::warn!(%error, "native renderer wait failed");
                if let Err(kill_error) = child.kill().await {
                    tracing::warn!(%kill_error, "failed to kill renderer after wait error");
                }
                break;
            }
        };

        if restart_count >= config.max_restarts {
            tracing::error!(
                ?status,
                restart_count,
                "native renderer restart budget exhausted; legacy fallback remains available"
            );
            break;
        }

        restart_count += 1;
        let delay_ms = 250u64.saturating_mul(1u64 << restart_count.min(4));
        tracing::warn!(
            ?status,
            restart_count,
            delay_ms,
            "native renderer exited; restarting within budget"
        );
        tokio::time::sleep(Duration::from_millis(delay_ms)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_backend_is_legacy_web() {
        assert_eq!(RendererBackend::default(), RendererBackend::LegacyWeb);
    }

    #[test]
    fn legacy_supervisor_is_disabled() {
        let sup = RendererSupervisor::new(SupervisorConfig::default());
        assert!(!sup.is_enabled());
    }

    #[test]
    fn native_supervisor_is_enabled() {
        let sup = RendererSupervisor::new(SupervisorConfig {
            backend: RendererBackend::NativeWgpu,
            ..SupervisorConfig::default()
        });
        assert!(sup.is_enabled());
    }

    #[test]
    fn host_binary_path_is_target_specific_and_relative() {
        let root = Path::new("/runtime");
        let bin = resolve_host_binary(root);
        let s = bin.to_string_lossy().to_string();
        // The path is built from the runtime root + renderer dir + target
        // triple, never a hard-coded workspace path.
        assert!(s.contains("renderer"));
        assert!(s.contains(host_triple()));
        // The binary name is target-specific.
        assert!(s.contains("elaina-renderer-"));
    }

    #[test]
    fn host_binary_candidates_include_packaged_and_development_paths() {
        let candidates = host_binary_candidates(Path::new("/runtime"));
        assert_eq!(candidates.len(), 3);
        assert!(candidates[0].to_string_lossy().contains("elaina-renderer-"));
        assert!(candidates[1].to_string_lossy().contains("target"));
        assert!(candidates[2].to_string_lossy().contains("target"));
    }
}
