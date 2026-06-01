use crate::infra::loader::paths::get_project_root;

impl super::AppRuntime {
    pub(super) fn scan_local_tts_models(&self) -> std::collections::HashMap<String, Vec<String>> {
        let mut map = std::collections::HashMap::new();
        let root = get_project_root();

        // 1. Style-Bert-VITS2-JPEXTRA
        let mut sb_models = Vec::new();
        let sb_assets = root.join("Voice/Engines/Style-Bert-VITS2/model_assets");
        if sb_assets.is_dir() {
            if let Ok(entries) = std::fs::read_dir(sb_assets) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.is_dir() {
                        let dir_name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
                        if dir_name.is_empty() || dir_name.starts_with('.') {
                            continue;
                        }
                        if let Ok(files) = std::fs::read_dir(&path) {
                            for f_entry in files.flatten() {
                                let f_path = f_entry.path();
                                if f_path.is_file() {
                                    if let Some(ext) = f_path.extension().and_then(|e| e.to_str()) {
                                        let ext_l = ext.to_lowercase();
                                        if ext_l == "safetensors"
                                            || ext_l == "onnx"
                                            || ext_l == "pth"
                                        {
                                            if let Some(stem) =
                                                f_path.file_stem().and_then(|s| s.to_str())
                                            {
                                                sb_models.push(format!("{}/{}", dir_name, stem));
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        // Sort: let's ensure Elaina/Elaina_e100_s41000 is first
        sb_models.sort_by(|a, b| {
            if a == "Elaina/Elaina_e100_s41000" {
                std::cmp::Ordering::Less
            } else if b == "Elaina/Elaina_e100_s41000" {
                std::cmp::Ordering::Greater
            } else {
                a.cmp(b)
            }
        });

        // Add default fallback
        sb_models.push("default".to_string());

        map.insert("Style-Bert-VITS2-JPEXTRA".to_string(), sb_models);

        // Helper to scan combinations for GPT-SoVITS
        let scan_gpt_sovits = |gpt_dir: std::path::PathBuf,
                               sovits_dir: std::path::PathBuf|
         -> Vec<String> {
            let mut gpt_files = Vec::new();
            let mut sovits_files = Vec::new();

            if gpt_dir.is_dir() {
                if let Ok(entries) = std::fs::read_dir(gpt_dir) {
                    for entry in entries.flatten() {
                        let path = entry.path();
                        if path.is_file() {
                            if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
                                if ext == "ckpt" || ext == "pth" {
                                    if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                                        gpt_files.push(name.to_string());
                                    }
                                }
                            }
                        }
                    }
                }
            }

            if sovits_dir.is_dir() {
                if let Ok(entries) = std::fs::read_dir(sovits_dir) {
                    for entry in entries.flatten() {
                        let path = entry.path();
                        if path.is_file() {
                            if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
                                if ext == "pth" || ext == "ckpt" {
                                    if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                                        sovits_files.push(name.to_string());
                                    }
                                }
                            }
                        }
                    }
                }
            }

            if gpt_files.is_empty() || sovits_files.is_empty() {
                return vec!["default".to_string()];
            }

            gpt_files.sort();
            sovits_files.sort();

            let mut combos = Vec::new();
            combos.push("default".to_string());
            for g in &gpt_files {
                for s in &sovits_files {
                    combos.push(format!("{} | {}", g, s));
                }
            }
            combos
        };

        // 2. GPT-SoVITS-V2ProPlus
        let v2_gpt = root.join("Voice/Engines/GPT-SoVITS/GPT_weights_v2ProPlus");
        let v2_sovits = root.join("Voice/Engines/GPT-SoVITS/SoVITS_weights_v2ProPlus");
        map.insert(
            "GPT-SoVITS-V2ProPlus".to_string(),
            scan_gpt_sovits(v2_gpt, v2_sovits),
        );

        // 3. GPT-SoVITS-V4
        let v4_gpt = root.join("Voice/Engines/GPT-SoVITS/GPT_weights_v4");
        let v4_sovits = root.join("Voice/Engines/GPT-SoVITS/SoVITS_weights_v4");
        map.insert(
            "GPT-SoVITS-V4".to_string(),
            scan_gpt_sovits(v4_gpt, v4_sovits),
        );

        // 4. CosyVoice3
        map.insert(
            "CosyVoice3".to_string(),
            vec!["Fun-CosyVoice3-0.5B".to_string(), "default".to_string()],
        );

        map
    }
}
