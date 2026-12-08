pub mod audio;
pub mod hud;
pub mod layout;
pub mod mask;
pub mod motion;
pub mod svg_assets;

#[cfg(target_os = "windows")]
pub mod d2d_hud;
#[cfg(target_os = "windows")]
pub mod d3d11_renderer;
#[cfg(target_os = "windows")]
pub mod embedded;
#[cfg(target_os = "windows")]
pub mod renderer;
#[cfg(target_os = "windows")]
pub mod win32_stage;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StageSurfaceSupport {
    Supported,
    Unsupported,
}

pub fn surface_backend_support() -> StageSurfaceSupport {
    #[cfg(target_os = "windows")]
    {
        StageSurfaceSupport::Supported
    }
    #[cfg(not(target_os = "windows"))]
    {
        StageSurfaceSupport::Unsupported
    }
}
