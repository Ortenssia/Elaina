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
    /// Optional directory containing lightweight Windows `onnxruntime-directml` DLLs
    /// (`onnxruntime.dll` + `DirectML.dll`), isolated from CUDA/cuDNN DLL directories.
    #[serde(default)]
    pub ort_dml_dylib_dir: Option<PathBuf>,
    /// Optional overflow-safe mixed-precision FP16 acoustic ONNX companion (`<stem>_fp16.onnx`).
    #[serde(default)]
    pub acoustic_fp16_onnx: Option<PathBuf>,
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
            let ort_dml_dylib_dir = discover_ort_dml_dylib_dir(project_root, dir);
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
                    ort_dml_dylib_dir,
                    acoustic_fp16_onnx: None,
                    jpreprocess_dict_dir,
                }),
            };
        }
    }

    // Discover self-contained Style-Bert-VITS2 ONNX voice packs placed directly
    // in `custom_dir` or `Voice/Engines/ElainaNative/`.
    let mut self_contained_dirs = Vec::new();
    if let Some(dir) = custom_dir {
        self_contained_dirs.push(dir.to_path_buf());
    }
    self_contained_dirs.push(project_root.join("Voice").join("Engines").join("ElainaNative"));
    for dir in &self_contained_dirs {
        if let Some(paths) = discover_self_contained_sbv2_onnx_bundle(project_root, dir) {
            return BundleStatus {
                ready: true,
                searched_dirs: candidates,
                missing_files: Vec::new(),
                paths: Some(paths),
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

fn find_acoustic_onnx_in_dir(dir: &Path) -> Option<(PathBuf, Option<PathBuf>, String)> {
    let entries = std::fs::read_dir(dir).ok()?;
    let mut onnx_files: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.is_file()
                && path
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("onnx"))
        })
        .filter(|path| {
            let name = path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or_default()
                .to_ascii_lowercase();
            !name.starts_with("model_distill")
                && !name.starts_with("model_fp16")
                && !name.starts_with("deberta")
                && name != "wespeaker.onnx"
        })
        .collect();
    onnx_files.sort();
    if onnx_files.is_empty() {
        return None;
    }

    let primary = onnx_files
        .iter()
        .find(|p| {
            !p.file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or_default()
                .to_ascii_lowercase()
                .ends_with("_fp16")
        })
        .cloned()
        .unwrap_or_else(|| onnx_files[0].clone());
    let stem = primary
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("voice")
        .to_string();
    let fp16 = if stem.to_ascii_lowercase().ends_with("_fp16") {
        None
    } else {
        optional_file(dir.join(format!("{stem}_fp16.onnx")))
    };
    Some((primary, fp16, stem))
}

fn discover_self_contained_sbv2_onnx_bundle(
    project_root: &Path,
    bundle_root: &Path,
) -> Option<NativeBundlePaths> {
    if !bundle_root.is_dir() {
        return None;
    }

    let bert_dir = bundle_root.join("bert");
    let bert_onnx = [
        bert_dir.join("model_distill_fp16.onnx"),
        bert_dir.join("model_distill.onnx"),
        bert_dir.join("model_fp16.onnx"),
        bundle_root.join("model_distill_fp16.onnx"),
        bundle_root.join("model_distill.onnx"),
        bundle_root.join("model_fp16.onnx"),
    ]
    .into_iter()
    .find(|p| p.is_file())?;

    let vocab_txt = [
        bert_dir.join("vocab.txt"),
        bundle_root.join("vocab.txt"),
        bert_dir
            .join("deberta-v2-large-japanese-char-wwm")
            .join("vocab.txt"),
    ]
    .into_iter()
    .find(|p| p.is_file())?;

    let mut resolved_acoustic: Option<(PathBuf, Option<PathBuf>, PathBuf, String)> = None;

    if let Some(default_model) = std::fs::read_to_string(bundle_root.join("runtime-settings.json"))
        .ok()
        .and_then(|raw| serde_json::from_str::<RuntimeSettingsFile>(&raw).ok())
        .and_then(|s| s.default_model)
        .filter(|s| !s.trim().is_empty())
    {
        let mut parts = default_model.split('/');
        if let (Some(family), Some(stem), None) = (parts.next(), parts.next(), parts.next()) {
            let family = family.trim();
            let stem = stem.trim();
            if !family.is_empty() && !stem.is_empty() {
                for acoustic_dir in [
                    bundle_root.join("models").join(family),
                    bundle_root.join("model").join(family),
                    bundle_root.join("model"),
                ] {
                    let onnx = acoustic_dir.join(format!("{stem}.onnx"));
                    if onnx.is_file() {
                        let style = [
                            acoustic_dir.join("style_vectors.npy"),
                            bundle_root.join("model_assets").join(family).join("style_vectors.npy"),
                            bundle_root.join("style_vectors.npy"),
                        ]
                        .into_iter()
                        .find(|p| p.is_file());
                        if let Some(style_path) = style {
                            let fp16 = optional_file(acoustic_dir.join(format!("{stem}_fp16.onnx")));
                            resolved_acoustic = Some((onnx, fp16, style_path, default_model.clone()));
                            break;
                        }
                    }
                }
            }
        }
    }

    if resolved_acoustic.is_none() {
        let mut search_dirs = vec![bundle_root.join("model"), bundle_root.to_path_buf()];
        if let Ok(entries) = std::fs::read_dir(bundle_root.join("models")) {
            let mut subdirs: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_dir())
                .collect();
            subdirs.sort();
            search_dirs.extend(subdirs);
        }
        for dir in search_dirs {
            if let Some((onnx, fp16, stem)) = find_acoustic_onnx_in_dir(&dir) {
                let family = dir
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("voice");
                let style = [
                    dir.join("style_vectors.npy"),
                    bundle_root.join("model_assets").join(family).join("style_vectors.npy"),
                    bundle_root.join("style_vectors.npy"),
                ]
                .into_iter()
                .find(|p| p.is_file());
                if let Some(style_path) = style {
                    let label = if dir == bundle_root {
                        stem
                    } else {
                        format!("{family}/{stem}")
                    };
                    resolved_acoustic = Some((onnx, fp16, style_path, label));
                    break;
                }
            }
        }
    }

    let (acoustic_onnx, acoustic_fp16_onnx, style_vectors_npy, source_model) = resolved_acoustic?;
    let ort_dylib_dir = discover_ort_dylib_dir(project_root, bundle_root);
    let ort_dml_dylib_dir = discover_ort_dml_dylib_dir(project_root, bundle_root);
    let jpreprocess_dict_dir = discover_jpreprocess_dict_dir(project_root, bundle_root);

    Some(NativeBundlePaths {
        root_dir: bundle_root.to_path_buf(),
        deberta_onnx: bert_onnx,
        engine1_onnx: acoustic_onnx.clone(),
        engine2_onnx: acoustic_onnx.clone(),
        reference_anchors: None,
        tokenizer_json: None,
        lexicon_dic: None,
        manifest: ExportManifestMeta {
            source_model: Some(source_model),
            ..ExportManifestMeta::default()
        },
        acoustic_onnx: Some(acoustic_onnx),
        style_vectors_npy: Some(style_vectors_npy),
        vocab_txt: Some(vocab_txt),
        ort_dylib_dir,
        ort_dml_dylib_dir,
        acoustic_fp16_onnx,
        jpreprocess_dict_dir,
    })
}

fn discover_stock_sbv2_onnx_bundle(
    project_root: &Path,
    sbv2_root: &Path,
    onnx_root: &Path,
) -> Option<NativeBundlePaths> {
    let bert_dir = onnx_root.join("bert");
    let bert_onnx = [
        bert_dir.join("model_distill_fp16.onnx"),
        bert_dir.join("model_distill.onnx"),
        bert_dir.join("model_fp16.onnx"),
    ]
    .into_iter()
    .find(|p| p.is_file())?;
    let vocab_txt = sbv2_root
        .join("bert")
        .join("deberta-v2-large-japanese-char-wwm")
        .join("vocab.txt");
    if !vocab_txt.is_file() {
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

    let acoustic_dir = onnx_root.join("models").join(family);
    let acoustic_onnx = acoustic_dir.join(format!("{stem}.onnx"));
    let acoustic_fp16_onnx = optional_file(acoustic_dir.join(format!("{stem}_fp16.onnx")));
    let style_vectors_npy = sbv2_root
        .join("model_assets")
        .join(family)
        .join("style_vectors.npy");
    if !acoustic_onnx.is_file() || !style_vectors_npy.is_file() {
        return None;
    }

    let ort_dylib_dir = discover_ort_dylib_dir(project_root, onnx_root);
    let ort_dml_dylib_dir = discover_ort_dml_dylib_dir(project_root, onnx_root);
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
        ort_dml_dylib_dir,
        acoustic_fp16_onnx,
        jpreprocess_dict_dir,
    })
}

pub fn discover_ort_dml_dylib_dir(project_root: &Path, bundle_dir: &Path) -> Option<PathBuf> {
    if !cfg!(target_os = "windows") {
        return None;
    }
    let sbv2_onnx = project_root
        .join("Voice")
        .join("Engines")
        .join("Style-Bert-VITS2")
        .join("onnx-runtime");
    let candidates = [
        bundle_dir.join("ort-dml"),
        project_root
            .join("Voice")
            .join("Engines")
            .join("ElainaNative")
            .join("ort-dml"),
        sbv2_onnx.join("ort-dml"),
    ];
    for dir in candidates {
        if dir.join("onnxruntime.dll").is_file() {
            return Some(dir);
        }
    }
    None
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

    #[test]
    fn stock_bundle_prefers_distilled_fp16_bert_and_discovers_ort_dml() {
        let temp = std::env::temp_dir().join(format!(
            "elaina_native_stock_bundle_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&temp);

        let sbv2 = temp
            .join("Voice")
            .join("Engines")
            .join("Style-Bert-VITS2");
        let onnx_root = sbv2.join("onnx-runtime");
        let bert_dir = onnx_root.join("bert");
        let vocab_dir = sbv2
            .join("bert")
            .join("deberta-v2-large-japanese-char-wwm");
        let model_dir = onnx_root.join("models").join("TestFamily");
        let asset_dir = sbv2.join("model_assets").join("TestFamily");
        let dml_dir = onnx_root.join("ort-dml");

        for d in [&bert_dir, &vocab_dir, &model_dir, &asset_dir, &dml_dir] {
            std::fs::create_dir_all(d).unwrap();
        }
        std::fs::write(bert_dir.join("model_fp16.onnx"), b"legacy").unwrap();
        std::fs::write(bert_dir.join("model_distill_fp16.onnx"), b"distill").unwrap();
        std::fs::write(vocab_dir.join("vocab.txt"), b"[CLS]\n[SEP]\n").unwrap();
        std::fs::write(
            onnx_root.join("runtime-settings.json"),
            r#"{"default_model":"TestFamily/TestStem"}"#,
        )
        .unwrap();
        std::fs::write(model_dir.join("TestStem.onnx"), b"acoustic_fp32").unwrap();
        std::fs::write(model_dir.join("TestStem_fp16.onnx"), b"acoustic_fp16").unwrap();
        std::fs::write(asset_dir.join("style_vectors.npy"), b"npy").unwrap();
        std::fs::write(dml_dir.join("onnxruntime.dll"), b"dll").unwrap();

        let status = discover_bundle(&temp, None);
        assert!(status.ready);
        let paths = status.paths.unwrap();
        assert_eq!(
            paths.deberta_onnx.file_name().and_then(|s| s.to_str()),
            Some("model_distill_fp16.onnx")
        );
        assert_eq!(
            paths
                .acoustic_fp16_onnx
                .as_ref()
                .and_then(|p| p.file_name())
                .and_then(|s| s.to_str()),
            Some("TestStem_fp16.onnx")
        );
        if cfg!(target_os = "windows") {
            assert_eq!(paths.ort_dml_dylib_dir.as_deref(), Some(dml_dir.as_path()));
        } else {
            assert!(paths.ort_dml_dylib_dir.is_none());
        }

        let _ = std::fs::remove_dir_all(&temp);
    }

    #[test]
    fn self_contained_elaina_native_voice_pack_discovers_without_dev_tree() {
        let temp = std::env::temp_dir().join(format!(
            "elaina_native_self_contained_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&temp);

        let pack = temp.join("Voice").join("Engines").join("ElainaNative");
        let bert_dir = pack.join("bert");
        let model_dir = pack.join("model");
        let dict_dir = pack.join("jpreprocess-dict").join("naist-jdic");
        let dml_dir = pack.join("ort-dml");

        for d in [&bert_dir, &model_dir, &dict_dir, &dml_dir] {
            std::fs::create_dir_all(d).unwrap();
        }
        std::fs::write(bert_dir.join("model_distill_fp16.onnx"), b"distill").unwrap();
        std::fs::write(bert_dir.join("vocab.txt"), b"[CLS]\n[SEP]\n").unwrap();
        std::fs::write(model_dir.join("Elaina_Voice.onnx"), b"acoustic_fp32").unwrap();
        std::fs::write(model_dir.join("Elaina_Voice_fp16.onnx"), b"acoustic_fp16").unwrap();
        std::fs::write(model_dir.join("style_vectors.npy"), b"npy").unwrap();
        std::fs::write(dict_dir.join("char_def.bin"), b"dict").unwrap();
        std::fs::write(dml_dir.join("onnxruntime.dll"), b"dll").unwrap();

        let status = discover_bundle(&temp, None);
        assert!(status.ready);
        let paths = status.paths.unwrap();
        assert_eq!(paths.root_dir, pack);
        assert_eq!(
            paths.deberta_onnx.file_name().and_then(|s| s.to_str()),
            Some("model_distill_fp16.onnx")
        );
        assert_eq!(
            paths
                .acoustic_onnx
                .as_ref()
                .and_then(|p| p.file_name())
                .and_then(|s| s.to_str()),
            Some("Elaina_Voice.onnx")
        );
        assert_eq!(
            paths
                .acoustic_fp16_onnx
                .as_ref()
                .and_then(|p| p.file_name())
                .and_then(|s| s.to_str()),
            Some("Elaina_Voice_fp16.onnx")
        );
        assert_eq!(
            paths.style_vectors_npy.as_deref(),
            Some(model_dir.join("style_vectors.npy").as_path())
        );
        assert_eq!(paths.jpreprocess_dict_dir.as_deref(), Some(dict_dir.as_path()));
        if cfg!(target_os = "windows") {
            assert_eq!(paths.ort_dml_dylib_dir.as_deref(), Some(dml_dir.as_path()));
        }

        let _ = std::fs::remove_dir_all(&temp);
    }
}
