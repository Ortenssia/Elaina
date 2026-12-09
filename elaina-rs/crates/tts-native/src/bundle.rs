use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

use crate::{CapabilityStatus, DEFAULT_CONTEXT_FRAMES, DEFAULT_CORE_FRAMES, DEFAULT_HOP_LENGTH};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportManifestMeta {
    #[serde(default = "default_core_frames")]
    pub core_frames: usize,
    #[serde(default = "default_context_frames")]
    pub context_frames: usize,
    #[serde(default = "default_hop_length")]
    pub hop_length: usize,
    #[serde(default)]
    pub source_model: Option<String>,
}

fn default_core_frames() -> usize {
    DEFAULT_CORE_FRAMES
}

fn default_context_frames() -> usize {
    DEFAULT_CONTEXT_FRAMES
}

fn default_hop_length() -> usize {
    DEFAULT_HOP_LENGTH
}

impl Default for ExportManifestMeta {
    fn default() -> Self {
        Self {
            core_frames: DEFAULT_CORE_FRAMES,
            context_frames: DEFAULT_CONTEXT_FRAMES,
            hop_length: DEFAULT_HOP_LENGTH,
            source_model: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NativeBundlePaths {
    pub root_dir: PathBuf,
    pub deberta_onnx: PathBuf,
    pub engine1_onnx: PathBuf,
    pub engine2_onnx: PathBuf,
    pub reference_anchors: Option<PathBuf>,
    pub tokenizer_json: Option<PathBuf>,
    pub lexicon_dic: Option<PathBuf>,
    pub manifest: ExportManifestMeta,
    /// Optional single-graph stock official Style-Bert-VITS2 2.7.0-JP-Extra ONNX acoustic model.
    #[serde(default)]
    pub acoustic_onnx: Option<PathBuf>,
    /// Optional `style_vectors.npy` accompanying `acoustic_onnx`.
    #[serde(default)]
    pub style_vectors_npy: Option<PathBuf>,
    /// Optional DeBERTa `vocab.txt` for character-level tokenization.
    #[serde(default)]
    pub vocab_txt: Option<PathBuf>,
    /// Optional directory containing `onnxruntime.dll` / `libonnxruntime.so`.
    #[serde(default)]
    pub ort_dylib_dir: Option<PathBuf>,
    /// Optional prebuilt jpreprocess Lindera NAIST-JDIC dictionary directory.
    #[serde(default)]
    pub jpreprocess_dict_dir: Option<PathBuf>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BundleStatus {
    pub ready: bool,
    pub searched_dirs: Vec<PathBuf>,
    pub missing_files: Vec<String>,
    pub paths: Option<NativeBundlePaths>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuntimeProbe {
    pub status: CapabilityStatus,
    pub tensorrt_lean_found: bool,
    pub onnxruntime_found: bool,
    pub detail: String,
}

/// Discover exported split-graph ONNX artifacts relative to the project root
/// or an explicit user-configured directory. Never relies on hard-coded drive letters.
pub fn discover_bundle(project_root: &Path, custom_dir: Option<&Path>) -> BundleStatus {
    let mut candidates = Vec::new();
    if let Some(dir) = custom_dir {
        candidates.push(dir.to_path_buf());
    }
    candidates.push(project_root.join("Voice").join("Engines").join("ElainaNative"));
    candidates.push(
        project_root
            .join("Voice")
            .join("Training")
            .join("sbv2-rp-v4")
            .join("phase5_onnx"),
    );

    for dir in &candidates {
        let deberta_primary = dir.join("deberta_fused_192.onnx");
        let deberta_fast = dir.join("deberta_base6_fast_fused_192.onnx");
        let deberta_onnx = if deberta_primary.is_file() {
            Some(deberta_primary)
        } else if deberta_fast.is_file() {
            Some(deberta_fast)
        } else {
            None
        };
        let engine1 = dir.join("engine1_latent_z.onnx");
        let engine2 = dir.join("engine2_vocoder_64f.onnx");

        if let (Some(deberta_onnx), true, true) = (deberta_onnx, engine1.is_file(), engine2.is_file())
        {
            let manifest = load_export_manifest(dir);
            let reference_anchors = optional_file(dir.join("reference_anchors.json"));
            let tokenizer_json = optional_file(dir.join("tokenizer.json"));
            let lexicon_dic = optional_file(dir.join("elaina.dic"));
            let vocab_txt = optional_file(dir.join("vocab.txt"));
            let ort_dylib_dir = discover_ort_dylib_dir(project_root, dir);
            let jpreprocess_dict_dir = discover_jpreprocess_dict_dir(project_root, dir);
            let root_dir = dir.clone();
            return BundleStatus {
                ready: true,
                searched_dirs: candidates,
                missing_files: Vec::new(),
                paths: Some(NativeBundlePaths {
                    root_dir,
                    deberta_onnx,
                    engine1_onnx: engine1,
                    engine2_onnx: engine2,
                    reference_anchors,
                    tokenizer_json,
                    lexicon_dic,
                    manifest,
                    acoustic_onnx: None,
                    style_vectors_npy: None,
                    vocab_txt,
                    ort_dylib_dir,
                    jpreprocess_dict_dir,
                }),
            };
        }
    }

    // Also discover stock official Style-Bert-VITS2 ONNX runtime bundle under
    // `Voice/Engines/Style-Bert-VITS2/onnx-runtime/` when present.
    let sbv2_root = project_root
        .join("Voice")
        .join("Engines")
        .join("Style-Bert-VITS2");
    let sbv2_onnx_root = sbv2_root.join("onnx-runtime");
    if let Some(stock_paths) = discover_stock_sbv2_onnx_bundle(project_root, &sbv2_root, &sbv2_onnx_root) {
        candidates.push(sbv2_onnx_root);
        return BundleStatus {
            ready: true,
            searched_dirs: candidates,
            missing_files: Vec::new(),
            paths: Some(stock_paths),
        };
    }

    let mut missing_files = Vec::new();
    if let Some(first) = candidates.first() {
        if !first.join("deberta_fused_192.onnx").is_file()
            && !first.join("deberta_base6_fast_fused_192.onnx").is_file()
        {
            missing_files.push("deberta_fused_192.onnx".into());
        }
        if !first.join("engine1_latent_z.onnx").is_file() {
            missing_files.push("engine1_latent_z.onnx".into());
        }
        if !first.join("engine2_vocoder_64f.onnx").is_file() {
            missing_files.push("engine2_vocoder_64f.onnx".into());
        }
    }

    BundleStatus {
        ready: false,
        searched_dirs: candidates,
        missing_files,
        paths: None,
    }
}

fn optional_file(path: PathBuf) -> Option<PathBuf> {
    path.is_file().then_some(path)
}

#[derive(Debug, Deserialize)]
struct RuntimeSettingsFile {
    default_model: Option<String>,
}

fn discover_stock_sbv2_onnx_bundle(
    project_root: &Path,
    sbv2_root: &Path,
    onnx_root: &Path,
) -> Option<NativeBundlePaths> {
    let bert_onnx = onnx_root.join("bert").join("model_fp16.onnx");
    let vocab_txt = sbv2_root
        .join("bert")
        .join("deberta-v2-large-japanese-char-wwm")
        .join("vocab.txt");
    if !bert_onnx.is_file() || !vocab_txt.is_file() {
        return None;
    }

    let settings_path = onnx_root.join("runtime-settings.json");
    let default_model = std::fs::read_to_string(&settings_path)
        .ok()
        .and_then(|raw| serde_json::from_str::<RuntimeSettingsFile>(&raw).ok())
        .and_then(|s| s.default_model)
        .filter(|s| !s.trim().is_empty())?;

    let mut parts = default_model.split('/');
    let family = parts.next()?.trim();
    let stem = parts.next()?.trim();
    if family.is_empty() || stem.is_empty() || parts.next().is_some() {
        return None;
    }

    let acoustic_onnx = onnx_root
        .join("models")
        .join(family)
        .join(format!("{stem}.onnx"));
    let style_vectors_npy = sbv2_root
        .join("model_assets")
        .join(family)
        .join("style_vectors.npy");
    if !acoustic_onnx.is_file() || !style_vectors_npy.is_file() {
        return None;
    }

    let ort_dylib_dir = discover_ort_dylib_dir(project_root, onnx_root);
    let jpreprocess_dict_dir = discover_jpreprocess_dict_dir(project_root, onnx_root);
    Some(NativeBundlePaths {
        root_dir: onnx_root.to_path_buf(),
        deberta_onnx: bert_onnx,
        engine1_onnx: acoustic_onnx.clone(),
        engine2_onnx: acoustic_onnx.clone(),
        reference_anchors: None,
        tokenizer_json: None,
        lexicon_dic: None,
        manifest: ExportManifestMeta {
            source_model: Some(default_model),
            ..ExportManifestMeta::default()
        },
        acoustic_onnx: Some(acoustic_onnx),
        style_vectors_npy: Some(style_vectors_npy),
        vocab_txt: Some(vocab_txt),
        ort_dylib_dir,
        jpreprocess_dict_dir,
    })
}

pub fn discover_jpreprocess_dict_dir(project_root: &Path, bundle_dir: &Path) -> Option<PathBuf> {
    let sbv2_onnx = project_root
        .join("Voice")
        .join("Engines")
        .join("Style-Bert-VITS2")
        .join("onnx-runtime");
    let candidates = [
        bundle_dir.join("jpreprocess-dict").join("naist-jdic"),
        bundle_dir.join("jpreprocess-dict"),
        sbv2_onnx.join("jpreprocess-dict").join("naist-jdic"),
        sbv2_onnx.join("jpreprocess-dict"),
    ];
    for dir in candidates {
        if dir.join("dict.da").is_file() || dir.join("char_def.bin").is_file() {
            return Some(dir);
        }
    }
    None
}

pub fn discover_ort_dylib_dir(project_root: &Path, bundle_dir: &Path) -> Option<PathBuf> {
    let lib_name = if cfg!(target_os = "windows") {
        "onnxruntime.dll"
    } else if cfg!(target_os = "macos") {
        "libonnxruntime.dylib"
    } else {
        "libonnxruntime.so"
    };

    let sbv2 = project_root
        .join("Voice")
        .join("Engines")
        .join("Style-Bert-VITS2");
    let candidates = [
        bundle_dir.to_path_buf(),
        project_root.join("Voice").join("Engines").join("ElainaNative"),
        sbv2.join("venv-onnx-rp")
            .join("Lib")
            .join("site-packages")
            .join("onnxruntime")
            .join("capi"),
        sbv2.join("venv-onnx")
            .join("Lib")
            .join("site-packages")
            .join("onnxruntime")
            .join("capi"),
        sbv2.join("venv-onnx-rp")
            .join("lib")
            .join("python3.12")
            .join("site-packages")
            .join("onnxruntime")
            .join("capi"),
    ];
    for dir in candidates {
        if dir.join(lib_name).is_file() {
            return Some(dir);
        }
    }
    None
}

fn load_export_manifest(dir: &Path) -> ExportManifestMeta {
    for name in ["v6_phase5_export_manifest.json", "phase5_export_manifest.json"] {
        let candidate = dir.join(name);
        if let Ok(raw) = std::fs::read_to_string(candidate) {
            if let Ok(meta) = serde_json::from_str::<ExportManifestMeta>(&raw) {
                return meta;
            }
        }
    }
    ExportManifestMeta::default()
}

/// Fingerprint cached TensorRT `.engine` files strictly by GPU architecture and TRT version
/// so compiled plans are never copied or shared across incompatible GPU generations.
pub fn engine_cache_filename(
    model_stem: &str,
    gpu_name: &str,
    sm_major: u32,
    sm_minor: u32,
    trt_version: &str,
) -> String {
    let sanitize = |value: &str| -> String {
        value
            .chars()
            .map(|ch| {
                if ch.is_ascii_alphanumeric() {
                    ch.to_ascii_lowercase()
                } else {
                    '_'
                }
            })
            .collect::<String>()
            .trim_matches('_')
            .to_string()
    };
    format!(
        "{}_{}_sm{}{}_{}.engine",
        sanitize(model_stem),
        sanitize(gpu_name),
        sm_major,
        sm_minor,
        sanitize(trt_version)
    )
}

/// Probe OS dynamic library availability for TensorRT Lean and ONNX Runtime without
/// requiring compile-time CUDA/TRT SDK headers or waking an Optimus dGPU.
pub fn probe_runtime_capability(search_dirs: &[&Path]) -> RuntimeProbe {
    let (trt_names, ort_names): (&[&str], &[&str]) = if cfg!(target_os = "windows") {
        (&["nvinfer_lean.dll", "nvinfer_10.dll"], &["onnxruntime.dll"])
    } else if cfg!(target_os = "macos") {
        (&[], &["libonnxruntime.dylib"])
    } else {
        (&["libnvinfer_lean.so", "libnvinfer_lean.so.10"], &["libonnxruntime.so"])
    };

    let trt_found = library_exists_in_dirs_or_path(trt_names, search_dirs);
    let ort_found = library_exists_in_dirs_or_path(ort_names, search_dirs);

    if trt_found {
        RuntimeProbe {
            status: CapabilityStatus::Supported,
            tensorrt_lean_found: true,
            onnxruntime_found: ort_found,
            detail: "TensorRT lean runtime detected".into(),
        }
    } else if ort_found {
        RuntimeProbe {
            status: CapabilityStatus::Degraded,
            tensorrt_lean_found: false,
            onnxruntime_found: true,
            detail: "ONNX Runtime fallback detected (TensorRT lean absent)".into(),
        }
    } else {
        RuntimeProbe {
            status: CapabilityStatus::Unsupported,
            tensorrt_lean_found: false,
            onnxruntime_found: false,
            detail: "Neither TensorRT lean nor ONNX Runtime shared library was found".into(),
        }
    }
}

fn library_exists_in_dirs_or_path(names: &[&str], search_dirs: &[&Path]) -> bool {
    if names.is_empty() {
        return false;
    }
    for dir in search_dirs {
        for name in names {
            if dir.join(name).is_file() {
                return true;
            }
        }
    }
    if let Some(path_var) = std::env::var_os("PATH") {
        for entry in std::env::split_paths(&path_var) {
            for name in names {
                if entry.join(name).is_file() {
                    return true;
                }
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engine_cache_filename_isolates_gpu_and_sm() {
        let a = engine_cache_filename("vocoder_64f", "RTX 4070 Laptop", 8, 9, "10.7");
        let b = engine_cache_filename("vocoder_64f", "RTX PRO 6000", 12, 0, "10.7");
        assert_ne!(a, b);
        assert!(a.ends_with(".engine"));
        assert!(a.contains("sm89"));
        assert!(b.contains("sm120"));
    }

    #[test]
    fn discover_bundle_reports_missing_files_cleanly_and_detects_complete_bundle() {
        let temp = std::env::temp_dir().join(format!(
            "elaina_native_bundle_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&temp);
        std::fs::create_dir_all(&temp).unwrap();

        let empty = discover_bundle(&temp, Some(&temp));
        assert!(!empty.ready);
        assert_eq!(empty.missing_files.len(), 3);

        std::fs::write(temp.join("deberta_fused_192.onnx"), b"stub").unwrap();
        std::fs::write(temp.join("engine1_latent_z.onnx"), b"stub").unwrap();
        std::fs::write(temp.join("engine2_vocoder_64f.onnx"), b"stub").unwrap();
        std::fs::write(
            temp.join("phase5_export_manifest.json"),
            r#"{"core_frames":64,"context_frames":16,"hop_length":512}"#,
        )
        .unwrap();

        let ready = discover_bundle(&temp, Some(&temp));
        assert!(ready.ready);
        let paths = ready.paths.unwrap();
        assert_eq!(paths.manifest.core_frames, 64);
        assert_eq!(paths.manifest.context_frames, 16);
        assert_eq!(paths.manifest.hop_length, 512);

        let _ = std::fs::remove_dir_all(&temp);
    }
}
