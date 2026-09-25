//! The selectable weights must match the backend chosen by service startup.
use std::path::Path;

pub struct StyleBertInventory {
    pub runtime: &'static str,
    pub models: Vec<String>,
    pub unavailable_models: Vec<String>,
    pub convertible_models: Vec<String>,
}

pub fn inventory(root: &Path) -> Result<StyleBertInventory, String> {
    let engine = root.join("Voice/Engines/Style-Bert-VITS2");
    let mode = std::env::var("ELAINA_STYLE_BERT_RUNTIME").unwrap_or_else(|_| "auto".into());
    let onnx = super::service::style_bert_onnx_command(root, &engine, &mode)?.is_some();
    Ok(scan_weights(&engine, onnx))
}

fn scan_weights(engine: &Path, onnx: bool) -> StyleBertInventory {
    let assets = engine.join("model_assets");
    let scan = |base: &Path, exports: bool| {
        let mut models = Vec::new();
        if let Ok(dirs) = std::fs::read_dir(base) {
            for dir in dirs.flatten().filter(|d| d.path().is_dir()) {
                let family = dir.file_name().to_string_lossy().into_owned();
                if family.starts_with('.')
                    || !assets.join(&family).join("config.json").is_file()
                    || !assets.join(&family).join("style_vectors.npy").is_file()
                {
                    continue;
                }
                if let Ok(files) = std::fs::read_dir(dir.path()) {
                    for file in files.flatten() {
                        let path = file.path();
                        let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("");
                        let supported = if exports {
                            ext == "onnx" && path.with_extension("onnx.data").is_file()
                        } else {
                            matches!(ext, "safetensors" | "pth")
                        };
                        if supported && path.is_file() {
                            if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                                models.push(format!("{family}/{stem}"));
                            }
                        }
                    }
                }
            }
        }
        models.sort();
        models.dedup();
        models
    };
    let torch_models = scan(&assets, false);
    let exported = scan(&engine.join("onnx-runtime/models"), true);
    let convertible_models = torch_models
        .iter()
        .filter(|m| !exported.contains(m) && assets.join(format!("{m}.safetensors")).is_file())
        .cloned()
        .collect();
    let models = if onnx { exported } else { torch_models.clone() };
    let unavailable_models = if onnx {
        torch_models
            .into_iter()
            .filter(|m| !models.contains(m))
            .collect()
    } else {
        vec![]
    };
    StyleBertInventory {
        runtime: if onnx { "onnx" } else { "torch" },
        models,
        unavailable_models,
        convertible_models,
    }
}

impl StyleBertInventory {
    pub fn validate_model(&self, model: &str) -> Result<(), String> {
        // Legacy default selects the runtime's first model; new UI uses explicit weights.
        if (model == "default" && !self.models.is_empty())
            || self.models.iter().any(|id| id == model)
        {
            return Ok(());
        }
        let reason = if self.runtime == "onnx" {
            "当前 ONNX 后端没有此权重的完整导出，请选择已导出的权重。"
        } else {
            "当前 PyTorch 后端没有此权重或配套配置，请刷新权重列表。"
        };
        Err(format!("语音权重 {model} 不可用：{reason}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn catalog_and_activation_exclude_unexported_and_incomplete_weights() {
        let root = std::env::temp_dir().join(format!(
            "elaina-voice-catalog-{}",
            format!(
                "{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            )
        ));
        let write = |name: &str| {
            let path = root.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, b"fixture").unwrap();
        };
        for name in [
            "model_assets/Elaina/config.json",
            "model_assets/Elaina/style_vectors.npy",
            "model_assets/Elaina/ready.safetensors",
            "model_assets/Elaina/unexported.safetensors",
            "onnx-runtime/models/Elaina/ready.onnx",
            "onnx-runtime/models/Elaina/ready.onnx.data",
            "onnx-runtime/models/Elaina/incomplete.onnx",
        ] {
            write(name);
        }
        let onnx = scan_weights(&root, true);
        assert_eq!(onnx.models, ["Elaina/ready"]);
        assert_eq!(onnx.unavailable_models, ["Elaina/unexported"]);
        assert_eq!(onnx.convertible_models, ["Elaina/unexported"]);
        assert!(onnx.validate_model("Elaina/ready").is_ok());
        assert!(onnx
            .validate_model("Elaina/unexported")
            .unwrap_err()
            .contains("ONNX"));
        assert!(onnx.validate_model("Elaina/incomplete").is_err());
        let torch = scan_weights(&root, false);
        assert_eq!(torch.models, ["Elaina/ready", "Elaina/unexported"]);
        assert!(torch.validate_model("Elaina/unexported").is_ok());
        assert_eq!(torch.convertible_models, ["Elaina/unexported"]);
        write("onnx-runtime/models/Elaina/unexported.onnx");
        write("onnx-runtime/models/Elaina/unexported.onnx.data");
        assert!(scan_weights(&root, true).convertible_models.is_empty());
        assert!(scan_weights(&root, true)
            .validate_model("Elaina/unexported")
            .is_ok());
        std::fs::remove_file(root.join("model_assets/Elaina/config.json")).unwrap();
        assert!(scan_weights(&root, true).models.is_empty());
        std::fs::remove_dir_all(root).unwrap();
    }
}
