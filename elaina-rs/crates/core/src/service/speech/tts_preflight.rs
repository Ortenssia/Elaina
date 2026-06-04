use crate::interface::platform::CapabilitySupportStatus;
use super::tts_service_manager::{TTS_SERVICES, TtsServiceSpec, PythonEnv};
use crate::infra::loader::paths::get_project_root;

pub fn check_tts_engines_preflight() -> CapabilitySupportStatus {
    let mut details = Vec::new();
    let mut supported_count = 0;
    let mut total_count = 0;

    for spec in TTS_SERVICES {
        total_count += 1;
        match check_single_engine(spec) {
            Ok(_) => {
                supported_count += 1;
                details.push(format!("{}: OK", spec.label));
            }
            Err(err) => {
                details.push(format!("{}: Failed ({})", spec.label, err));
            }
        }
    }

    if supported_count == total_count {
        CapabilitySupportStatus {
            status: "supported".to_string(),
            detail: format!("All local TTS engines passed preflight: {}", details.join("; ")),
        }
    } else if supported_count > 0 {
        CapabilitySupportStatus {
            status: "degraded".to_string(),
            detail: format!("Some engines missing: {}", details.join("; ")),
        }
    } else {
        CapabilitySupportStatus {
            status: "unsupported".to_string(),
            detail: format!("No local TTS engines available: {}", details.join("; ")),
        }
    }
}

fn check_single_engine(spec: &TtsServiceSpec) -> Result<(), String> {
    let root = get_project_root();
    let engine_dir = root.join(spec.working_dir_rel);
    if !engine_dir.is_dir() {
        return Err("Engine directory not found".into());
    }

    // Resolve python path
    let python_path = match &spec.env_type {
        PythonEnv::LocalVenv { relative_dir } => {
            #[cfg(target_os = "windows")]
            { engine_dir.join(format!("{}/Scripts/python.exe", relative_dir)) }
            #[cfg(not(target_os = "windows"))]
            { engine_dir.join(format!("{}/bin/python", relative_dir)) }
        }
        PythonEnv::SharedConda { env_name } => {
            #[cfg(target_os = "windows")]
            { root.join(format!(".conda/envs/{}/python.exe", env_name)) }
            #[cfg(not(target_os = "windows"))]
            { root.join(format!(".conda/envs/{}/bin/python", env_name)) }
        }
    };

    if !python_path.exists() {
        return Err(format!("Python executable not found at {}", python_path.display()));
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(metadata) = std::fs::metadata(&python_path) {
            if metadata.permissions().mode() & 0o111 == 0 {
                return Err("Python executable lacks execution permissions".into());
            }
        }
    }

    // Check model files
    match spec.id {
        "style-bert-vits2-jpextra" => {
            let sb_assets = engine_dir.join("model_assets");
            if !sb_assets.is_dir() {
                return Err("model_assets folder missing".into());
            }
        }
        "gpt-sovits-v2proplus" => {
            let v2_gpt = engine_dir.join("GPT_weights_v2ProPlus");
            let v2_sovits = engine_dir.join("SoVITS_weights_v2ProPlus");
            if !v2_gpt.is_dir() || !v2_sovits.is_dir() {
                return Err("Weights folder(s) for GPT-SoVITS V2 Pro Plus missing".into());
            }
        }
        "gpt-sovits-v4" => {
            let v4_gpt = engine_dir.join("GPT_weights_v4");
            let v4_sovits = engine_dir.join("SoVITS_weights_v4");
            if !v4_gpt.is_dir() || !v4_sovits.is_dir() {
                return Err("Weights folder(s) for GPT-SoVITS V4 missing".into());
            }
        }
        _ => {}
    }

    Ok(())
}
