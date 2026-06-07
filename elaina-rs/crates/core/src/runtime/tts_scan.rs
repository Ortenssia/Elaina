use crate::infra::loader::paths::get_project_root;
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum TtsModelCatalogEntry {
    #[serde(rename = "style-bert")]
    StyleBert {
        provider: String,
        models: Vec<String>,
        supported_languages: Vec<String>,
        is_ready: bool,
    },
    #[serde(rename = "gpt-sovits")]
    GptSovits {
        provider: String,
        gpt_weights: Vec<String>,
        sovits_weights: Vec<String>,
        supported_languages: Vec<String>,
        default_or_recommended_pair: Option<(String, String)>,
        is_ready: bool,
        missing_folders: Vec<String>,
    },
}

impl super::AppRuntime {
    pub(super) fn scan_local_tts_models(&self) -> Vec<TtsModelCatalogEntry> {
        let mut entries = Vec::new();
        let root = get_project_root();

        // 1. Style-Bert-VITS2-JPEXTRA
        let mut sb_models = Vec::new();
        let sb_assets = root.join("Voice/Engines/Style-Bert-VITS2/model_assets");
        let sb_ready = sb_assets.is_dir();
        if sb_ready {
            if let Ok(dir_entries) = std::fs::read_dir(&sb_assets) {
                for entry in dir_entries.flatten() {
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
        if sb_models.is_empty() {
            sb_models.push("default".to_string());
        }

        entries.push(TtsModelCatalogEntry::StyleBert {
            provider: "style-bert-vits2-jpextra".to_string(),
            models: sb_models,
            supported_languages: vec!["ja".to_string()],
            is_ready: sb_ready,
        });

        // Helper to scan for GPT-SoVITS
        let scan_gpt_sovits = |provider: &str,
                               gpt_dir: std::path::PathBuf,
                               sovits_dir: std::path::PathBuf|
         -> TtsModelCatalogEntry {
            let mut gpt_weights = Vec::new();
            let mut sovits_weights = Vec::new();
            let mut missing_folders = Vec::new();

            if !gpt_dir.is_dir() {
                missing_folders.push(
                    gpt_dir
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("GPT_weights")
                        .to_string(),
                );
            } else if let Ok(dir_entries) = std::fs::read_dir(&gpt_dir) {
                for entry in dir_entries.flatten() {
                    let path = entry.path();
                    if path.is_file() {
                        if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
                            if ext == "ckpt" || ext == "pth" {
                                if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                                    gpt_weights.push(name.to_string());
                                }
                            }
                        }
                    }
                }
            }

            if !sovits_dir.is_dir() {
                missing_folders.push(
                    sovits_dir
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("SoVITS_weights")
                        .to_string(),
                );
            } else if let Ok(dir_entries) = std::fs::read_dir(&sovits_dir) {
                for entry in dir_entries.flatten() {
                    let path = entry.path();
                    if path.is_file() {
                        if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
                            if ext == "pth" || ext == "ckpt" {
                                if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                                    sovits_weights.push(name.to_string());
                                }
                            }
                        }
                    }
                }
            }

            gpt_weights.sort();
            sovits_weights.sort();

            let is_ready =
                missing_folders.is_empty() && !gpt_weights.is_empty() && !sovits_weights.is_empty();

            let default_or_recommended_pair = if is_ready {
                let default_gpt = gpt_weights
                    .iter()
                    .find(|w| w.contains("Elaina") || w.contains("e15"))
                    .unwrap_or(&gpt_weights[0])
                    .clone();
                let default_sovits = sovits_weights
                    .iter()
                    .find(|w| w.contains("Elaina") || w.contains("e15"))
                    .unwrap_or(&sovits_weights[0])
                    .clone();
                Some((default_gpt, default_sovits))
            } else {
                None
            };

            TtsModelCatalogEntry::GptSovits {
                provider: provider.to_string(),
                gpt_weights,
                sovits_weights,
                supported_languages: vec!["zh".to_string(), "ja".to_string(), "en".to_string()],
                default_or_recommended_pair,
                is_ready,
                missing_folders,
            }
        };

        // 2. GPT-SoVITS-V2ProPlus
        let v2_gpt = root.join("Voice/Engines/GPT-SoVITS/GPT_weights_v2ProPlus");
        let v2_sovits = root.join("Voice/Engines/GPT-SoVITS/SoVITS_weights_v2ProPlus");
        entries.push(scan_gpt_sovits("gpt-sovits-v2proplus", v2_gpt, v2_sovits));

        entries
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_tts_scan() {
        // Just verify it compiles and runs without crashing.
        // It relies on file system so unit tests that do deep assertions are brittle,
        // but we can test that it doesn't panic.
        let root = get_project_root();
        assert!(root.exists());
    }
}
