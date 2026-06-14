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

use elaina_render_protocol::envelope::ProtocolVersion;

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
}
