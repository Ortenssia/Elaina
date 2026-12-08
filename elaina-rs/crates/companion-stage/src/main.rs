use elaina_companion_stage::layout::{discover_default_layout_path, load_outfit};
use std::path::PathBuf;

fn main() {
    let mut layout_path: Option<PathBuf> = None;
    let mut width: u32 = 880;
    let mut height: u32 = 640;
    let mut target_fps: u32 = 60;
    let mut benchmark_secs: Option<f32> = None;
    let mut backend_arg = String::from("d3d11");
    let mut wav_path: Option<PathBuf> = None;

    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--layout" => {
                if let Some(p) = args.next() {
                    layout_path = Some(PathBuf::from(p));
                }
            }
            "--width" => {
                if let Some(v) = args.next().and_then(|s| s.parse().ok()) {
                    width = v;
                }
            }
            "--height" => {
                if let Some(v) = args.next().and_then(|s| s.parse().ok()) {
                    height = v;
                }
            }
            "--fps" => {
                if let Some(v) = args.next().and_then(|s| s.parse().ok()) {
                    target_fps = v;
                }
            }
            "--benchmark-secs" => {
                if let Some(v) = args.next().and_then(|s| s.parse().ok()) {
                    benchmark_secs = Some(v);
                }
            }
            "--backend" => {
                if let Some(v) = args.next() {
                    backend_arg = v.to_ascii_lowercase();
                }
            }
            "--wav" => {
                if let Some(p) = args.next() {
                    wav_path = Some(PathBuf::from(p));
                }
            }
            "--help" | "-h" => {
                println!(
                    "elaina-stage-prototype [--backend d3d11|wgpu] [--layout <model_layout.json>] [--wav <audio.wav>] [--width 460] [--height 660] [--fps 60] [--benchmark-secs <N>]"
                );
                return;
            }
            _ => {}
        }
    }

    let resolved = layout_path.or_else(discover_default_layout_path);
    let Some(path) = resolved else {
        eprintln!(
            "Could not locate default Characters/Elaina/Clothing/私服/私服_cache_v3/model_layout.json; pass --layout <path>."
        );
        std::process::exit(1);
    };

    let outfit = match load_outfit(&path) {
        Ok(o) => o,
        Err(err) => {
            eprintln!("Failed to load outfit: {err}");
            std::process::exit(1);
        }
    };

    #[cfg(target_os = "windows")]
    {
        use elaina_companion_stage::win32_stage::{
            run_native_stage, RenderBackend, StageLaunchConfig,
        };
        let backend = match backend_arg.as_str() {
            "wgpu" | "dx12" => RenderBackend::WgpuDx12,
            _ => RenderBackend::D3D11,
        };
        let cfg = StageLaunchConfig {
            width,
            height,
            target_fps,
            benchmark_secs,
            backend,
            wav_path,
        };
        if let Err(err) = run_native_stage(outfit, cfg) {
            eprintln!("Native stage failed: {err}");
            std::process::exit(1);
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = (outfit, width, height, target_fps, benchmark_secs, backend_arg, wav_path);
        eprintln!(
            "Native DirectComposition companion stage is currently Windows-only (backend status: {:?}).",
            elaina_companion_stage::surface_backend_support()
        );
        std::process::exit(2);
    }
}
