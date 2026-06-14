//! Cross-platform GPU + window platform adapter.
//!
//! This module is the narrow renderer-owned platform contract: it exposes a
//! [`PlatformWindow`] trait, capability discovery, session detection (Windows /
//! Linux X11 / Linux Wayland), and GPU device/adapter enumeration. It is
//! feature-gated behind `platform` so the core lifecycle surface stays light
//! when no real window is needed.
//!
//! Design rules (from the planning record):
//! - Platform behavior reports `supported` / `degraded` / `unsupported` /
//!   `unknown` rather than silently assuming a platform.
//! - Wayland safe `normal_window` behavior is mandatory; layer-shell overlay is
//!   optional and must remain a separate adapter validated per compositor.
//! - Windows prefers D3D12 through `wgpu`; Vulkan/GLES fallback only when
//!   required. Linux X11 prefers Vulkan; GLES where required.
//!
//! What is autonomously testable here: GPU adapter/backend discovery (headless),
//! session detection from environment, and the capability snapshot derivation.
//! Real transparent surface output, resize, device-loss recovery, and the
//! X11/Wayland visual matrix require the maintainer to observe actual pixels
//! per the Slice 4 acceptance matrix.

use std::collections::HashSet;

use elaina_render_protocol::event::{CapabilitySnapshot, SupportState};

/// Detected display session kind. Drives which platform behaviors are
/// `supported` vs `degraded`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplaySession {
    Windows,
    LinuxX11,
    LinuxWayland,
    /// Could not be determined; the adapter reports `unknown` for any
    /// capability it cannot probe.
    Unknown,
}

impl DisplaySession {
    /// Detect the active display session from process environment, without
    /// creating a window. This is a best-effort heuristic used to populate the
    /// capability snapshot; the real session is confirmed when a window is
    /// created.
    pub fn detect() -> Self {
        #[cfg(target_os = "windows")]
        {
            return DisplaySession::Windows;
        }
        #[cfg(target_os = "linux")]
        {
            if std::env::var("WAYLAND_DISPLAY").is_ok() {
                DisplaySession::LinuxWayland
            } else if std::env::var("DISPLAY").is_ok() {
                DisplaySession::LinuxX11
            } else {
                DisplaySession::Unknown
            }
        }
        #[cfg(not(any(target_os = "windows", target_os = "linux")))]
        {
            DisplaySession::Unknown
        }
    }
}

/// A description of a discovered GPU adapter and the backend it would use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdapterInfo {
    pub backend: GpuBackend,
    pub name: String,
    pub vendor: Option<String>,
}

/// The wgpu backend that would be selected. Mirrors the planning record's
/// backend preferences.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GpuBackend {
    D3d12,
    Vulkan,
    Metal,
    Gl,
    Unknown,
}

impl GpuBackend {
    pub fn as_str(self) -> &'static str {
        match self {
            GpuBackend::D3d12 => "d3d12",
            GpuBackend::Vulkan => "vulkan",
            GpuBackend::Metal => "metal",
            GpuBackend::Gl => "gles",
            GpuBackend::Unknown => "unknown",
        }
    }
}

/// Discover available GPU adapters/backends without creating a surface. This
/// runs headless and is the autonomously-testable part of Slice 4's GPU path.
///
/// Returns the set of backends `wgpu` reports as available on this machine,
/// mapped onto [`GpuBackend`]. The renderer later picks the preferred backend
/// per platform policy (D3D12 on Windows, Vulkan on Linux X11, etc.).
pub fn discover_adapters() -> Vec<AdapterInfo> {
    let descriptor = wgpu::InstanceDescriptor {
        backends: wgpu::Backends::all(),
        flags: wgpu::InstanceFlags::default(),
        ..Default::default()
    };
    let instance = wgpu::Instance::new(&descriptor);
    let adapters = instance.enumerate_adapters(wgpu::Backends::all());
    let mut seen: HashSet<(GpuBackend, String)> = HashSet::new();
    let mut out = Vec::new();
    for adapter in adapters {
        let info = adapter.get_info();
        let backend = map_backend(info.backend);
        let name = info.name.clone();
        let key = (backend, name.clone());
        if seen.insert(key) {
            out.push(AdapterInfo {
                backend,
                name,
                vendor: None,
            });
        }
    }
    out
}

fn map_backend(b: wgpu::Backend) -> GpuBackend {
    match b {
        wgpu::Backend::Dx12 => GpuBackend::D3d12,
        wgpu::Backend::Vulkan => GpuBackend::Vulkan,
        wgpu::Backend::Metal => GpuBackend::Metal,
        wgpu::Backend::Gl => GpuBackend::Gl,
        _ => GpuBackend::Unknown,
    }
}

/// Derive the capability snapshot for a given session + adapter combination.
///
/// Defaults are conservative: capabilities not yet proven on a session report
/// `Unknown`. The maintainer's Slice 4 acceptance matrix upgrades them to
/// `Supported`/`Degraded`/`Unsupported` per observed behavior.
pub fn derive_capability_snapshot(
    session: DisplaySession,
    preferred_backend: Option<GpuBackend>,
) -> CapabilitySnapshot {
    let (transparency, always_on_top, click_through, drag, layer_shell) = match session {
        DisplaySession::Windows => (
            SupportState::Supported,
            SupportState::Supported,
            SupportState::Supported,
            SupportState::Supported,
            SupportState::Unsupported,
        ),
        DisplaySession::LinuxX11 => (
            SupportState::Unknown,
            SupportState::Unknown,
            SupportState::Unknown,
            SupportState::Supported,
            SupportState::Unsupported,
        ),
        DisplaySession::LinuxWayland => (
            // Mandatory safe normal-window mode; overlay/alpha is compositor-
            // dependent and stays Unknown until per-compositor validation.
            SupportState::Degraded,
            SupportState::Degraded,
            SupportState::Degraded,
            SupportState::Supported,
            SupportState::Unsupported,
        ),
        DisplaySession::Unknown => (
            SupportState::Unknown,
            SupportState::Unknown,
            SupportState::Unknown,
            SupportState::Unknown,
            SupportState::Unknown,
        ),
    };
    CapabilitySnapshot {
        gpu_backend: preferred_backend
            .map(|b| b.as_str().to_string())
            .unwrap_or_else(|| "unknown".into()),
        window_mode: preferred_window_mode(session).to_string(),
        transparency,
        always_on_top,
        click_through,
        drag,
        // Audio playback and lip sync arrive in Slice 7.4; report Unknown here.
        audio_playback: SupportState::Unknown,
        lip_sync: SupportState::Unknown,
        layer_shell,
    }
}

fn preferred_window_mode(session: DisplaySession) -> &'static str {
    match session {
        DisplaySession::Windows => "overlay",
        DisplaySession::LinuxX11 => "overlay",
        // Wayland safe mode: normal window only. Layer-shell is optional and
        // validated separately per compositor.
        DisplaySession::LinuxWayland => "safe_normal",
        DisplaySession::Unknown => "unknown",
    }
}

/// Narrow renderer-owned platform window contract. Real implementations are
/// added per OS adapter; the trait makes the platform behavior explicit and
/// forces a `supported`/`degraded`/`unsupported`/`unknown` answer for every
/// operation.
pub trait PlatformWindow: Send + 'static {
    fn capability_snapshot(&self) -> CapabilitySnapshot;
    fn set_mode(&mut self, mode: &str) -> PlatformResult;
    fn set_visibility(&mut self, visible: bool) -> PlatformResult;
    fn set_position(&mut self, x: i32, y: i32) -> PlatformResult;
    fn set_size(&mut self, width: u32, height: u32) -> PlatformResult;
    fn set_always_on_top(&mut self, on_top: bool) -> PlatformResult;
    fn set_input_region(&mut self, click_through: bool) -> PlatformResult;
    fn begin_drag(&mut self) -> PlatformResult;
    fn monitor_work_area(&self) -> MonitorWorkAreaResult;
}

/// Result of a platform operation, with explicit support state.
#[derive(Debug, Clone)]
pub struct PlatformResult {
    pub state: SupportState,
    pub message: String,
}

impl PlatformResult {
    pub fn supported() -> Self {
        Self {
            state: SupportState::Supported,
            message: String::new(),
        }
    }
    pub fn unsupported(reason: impl Into<String>) -> Self {
        Self {
            state: SupportState::Unsupported,
            message: reason.into(),
        }
    }
    pub fn degraded(reason: impl Into<String>) -> Self {
        Self {
            state: SupportState::Degraded,
            message: reason.into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WorkArea {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// Result of [`PlatformWindow::monitor_work_area`].
#[derive(Debug, Clone)]
pub struct MonitorWorkAreaResult {
    pub state: SupportState,
    pub area: WorkArea,
    pub message: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_session_reports_overlay_supported() {
        let snap = derive_capability_snapshot(DisplaySession::Windows, Some(GpuBackend::D3d12));
        assert_eq!(snap.gpu_backend, "d3d12");
        assert_eq!(snap.window_mode, "overlay");
        assert_eq!(snap.transparency, SupportState::Supported);
        assert_eq!(snap.always_on_top, SupportState::Supported);
        assert_eq!(snap.click_through, SupportState::Supported);
        assert_eq!(snap.layer_shell, SupportState::Unsupported);
    }

    #[test]
    fn wayland_session_uses_safe_normal_mode() {
        let snap =
            derive_capability_snapshot(DisplaySession::LinuxWayland, Some(GpuBackend::Vulkan));
        assert_eq!(snap.window_mode, "safe_normal");
        assert_eq!(snap.transparency, SupportState::Degraded);
        assert_eq!(snap.layer_shell, SupportState::Unsupported);
    }

    #[test]
    fn unknown_session_reports_unknown_capabilities() {
        let snap = derive_capability_snapshot(DisplaySession::Unknown, None);
        assert_eq!(snap.transparency, SupportState::Unknown);
        assert_eq!(snap.window_mode, "unknown");
    }

    #[test]
    fn gpu_backend_str_is_stable() {
        assert_eq!(GpuBackend::D3d12.as_str(), "d3d12");
        assert_eq!(GpuBackend::Vulkan.as_str(), "vulkan");
        assert_eq!(GpuBackend::Gl.as_str(), "gles");
    }

    #[test]
    fn discover_adapters_runs_headless_without_panic() {
        // This is the autonomously-testable part of Slice 4's GPU path: wgpu
        // adapter discovery runs headless and either finds adapters (on a
        // machine with a GPU) or returns an empty list (in a headless CI
        // container). Either outcome is acceptable; a panic is not.
        let adapters = discover_adapters();
        for a in &adapters {
            assert!(!a.name.is_empty(), "adapter name must not be empty");
            assert_ne!(a.backend, GpuBackend::Unknown, "backend must be mapped");
        }
    }
}
