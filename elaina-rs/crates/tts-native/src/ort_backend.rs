//! Pure-Rust in-process ONNX Runtime backend for stock official Style-Bert-VITS2
//! 2.7.0-JP-Extra (`bert/model_distill_fp16.onnx` or `model_fp16.onnx` + `<model>.onnx` + `style_vectors.npy`).
//!
//! Runs directly inside the Rust/Tauri process with zero Python and zero PyTorch.
//! Uses `ort` (`load-dynamic`) with explicit `DirectML` (Windows low-RAM GPU, zero CUDA/cuDNN DLLs),
//! `CUDA`, or `CPU` execution providers.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

use ort::execution_providers::{
    cuda::ConvAlgorithmSearch, ArenaExtendStrategy, CUDAExecutionProvider,
};
use ort::session::builder::GraphOptimizationLevel;
use ort::session::Session;
use ort::value::Tensor;
use serde::{Deserialize, Serialize};

use crate::backend::{BackendCapability, CapabilityStatus, NativeTtsBackend};
use crate::bundle::NativeBundlePaths;
use crate::jp_g2p::{DebertaCharTokenizer, JpG2pEngine};
use crate::prosody::ResolvedProsody;
use crate::text_frontend::ClauseWindow;
use crate::{NativeTtsError, Result};

static ORT_INIT_RESULT: OnceLock<std::result::Result<(), String>> = OnceLock::new();

/// Process-wide idempotent ONNX Runtime dynamic-library initializer shared by all
/// in-process native TTS engines (Japanese SBV2 & Chinese Kokoro-82M-v1.1-zh).
pub(crate) fn init_ort_shared(
    chosen_dir: Option<&Path>,
    include_nvidia_dirs: bool,
) -> Result<()> {
    let res = ORT_INIT_RESULT.get_or_init(|| {
        if let Some(dir) = chosen_dir {
            register_runtime_dll_dirs(dir, include_nvidia_dirs);
            let lib_path = dir.join(ort_lib_filename());
            if lib_path.is_file() {
                ort::init_from(&lib_path)
                    .map_err(|e| format!("ort::init_from({}) failed: {e}", lib_path.display()))?
                    .commit();
                return Ok(());
            }
        }
        ort::init_from(ort_lib_filename())
            .map_err(|e| format!("ort::init_from default failed: {e}"))?
            .commit();
        Ok(())
    });
    res.clone().map_err(NativeTtsError::RuntimeUnsupported)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionProviderPreference {
    /// Prefer Windows DirectML GPU when `ort-dml` is present, else CUDA, else CPU.
    Auto,
    /// Prefer Windows DirectML GPU (`ort-dml`, zero CUDA/cuDNN DLLs); falls back to CPU if unavailable.
    DirectMl,
    /// Prefer NVIDIA CUDA EP; falls back to CPU if unavailable.
    Cuda,
    /// Force CPU EP only (never loads CUDA/cuDNN or DirectML GPU providers).
    CpuOnly,
}

impl ExecutionProviderPreference {
    pub fn from_config_str(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "directml" | "dml" => Self::DirectMl,
            "cuda" | "gpu" => Self::Cuda,
            "cpu" | "cpu_only" | "cpu-only" => Self::CpuOnly,
            _ => Self::Auto,
        }
    }
}

pub struct OrtStockSbv2Backend {
    capability: BackendCapability,
    dylib_dir: Option<PathBuf>,
    dml_dylib_dir: Option<PathBuf>,
    preference: ExecutionProviderPreference,
    dml_device_id: i32,
    prefer_fp16_acoustic: bool,
    g2p: Option<JpG2pEngine>,
    tokenizer: Option<DebertaCharTokenizer>,
    style_vecs: Vec<Vec<f32>>,
    bert_session: Option<Session>,
    bert_expects_token_type_ids: bool,
    acoustic_session: Option<Session>,
    active_provider: &'static str,
}

impl OrtStockSbv2Backend {
    pub fn new(dylib_dir: Option<PathBuf>, prefer_cuda: bool) -> Self {
        let preference = if prefer_cuda {
            ExecutionProviderPreference::Cuda
        } else {
            ExecutionProviderPreference::CpuOnly
        };
        Self::with_preference(dylib_dir, None, preference, 0, false)
    }

    pub fn with_preference(
        dylib_dir: Option<PathBuf>,
        dml_dylib_dir: Option<PathBuf>,
        preference: ExecutionProviderPreference,
        dml_device_id: i32,
        prefer_fp16_acoustic: bool,
    ) -> Self {
        let (status, reason) = match preference {
            ExecutionProviderPreference::DirectMl => (
                if cfg!(target_os = "windows") {
                    CapabilityStatus::Supported
                } else {
                    CapabilityStatus::Degraded
                },
                if cfg!(target_os = "windows") {
                    "Pure-Rust in-process ONNX Runtime (DirectML GPU) ready".into()
                } else {
                    "DirectML unavailable on this OS; CPU fallback ready".into()
                },
            ),
            ExecutionProviderPreference::Auto => (
                CapabilityStatus::Supported,
                if cfg!(target_os = "windows") && dml_dylib_dir.is_some() {
                    "Pure-Rust in-process ONNX Runtime (DirectML GPU auto) ready".into()
                } else {
                    "Pure-Rust in-process ONNX Runtime (CUDA auto) ready".into()
                },
            ),
            ExecutionProviderPreference::Cuda => (
                CapabilityStatus::Supported,
                "Pure-Rust in-process ONNX Runtime (CUDA) ready".into(),
            ),
            ExecutionProviderPreference::CpuOnly => (
                CapabilityStatus::Degraded,
                "Pure-Rust in-process ONNX Runtime (CPU-only) ready".into(),
            ),
        };
        let capability = BackendCapability {
            backend_id: "elaina-native-ort-sbv2".into(),
            status,
            reason,
        };
        Self {
            capability,
            dylib_dir,
            dml_dylib_dir,
            preference,
            dml_device_id,
            prefer_fp16_acoustic,
            g2p: None,
            tokenizer: None,
            style_vecs: Vec::new(),
            bert_session: None,
            bert_expects_token_type_ids: false,
            acoustic_session: None,
            active_provider: "unloaded",
        }
    }

    fn should_use_directml(&self) -> bool {
        if !cfg!(target_os = "windows") {
            return false;
        }
        match self.preference {
            ExecutionProviderPreference::DirectMl => true,
            ExecutionProviderPreference::Auto => self.dml_dylib_dir.is_some(),
            ExecutionProviderPreference::Cuda | ExecutionProviderPreference::CpuOnly => false,
        }
    }

    fn should_try_cuda(&self) -> bool {
        match self.preference {
            ExecutionProviderPreference::Cuda => true,
            ExecutionProviderPreference::Auto => !self.should_use_directml(),
            ExecutionProviderPreference::DirectMl | ExecutionProviderPreference::CpuOnly => false,
        }
    }

    fn ensure_ort_initialized(&self) -> Result<()> {
        let use_dml = self.should_use_directml();
        let include_nvidia_dirs = self.should_try_cuda();
        let chosen_dir = if use_dml {
            self.dml_dylib_dir.clone().or_else(|| self.dylib_dir.clone())
        } else if self.preference == ExecutionProviderPreference::CpuOnly {
            self.dml_dylib_dir.clone().or_else(|| self.dylib_dir.clone())
        } else {
            self.dylib_dir.clone()
        };

        init_ort_shared(chosen_dir.as_deref(), include_nvidia_dirs)
    }

    fn build_cpu_session(&self, model_path: &Path) -> Result<Session> {
        Session::builder()
            .and_then(|b| b.with_optimization_level(GraphOptimizationLevel::Level3))
            .and_then(|b| b.with_memory_pattern(false))
            .and_then(|b| b.with_intra_threads(4))
            .and_then(|b| b.with_inter_threads(1))
            .and_then(|b| b.commit_from_file(model_path))
            .map_err(|e| {
                NativeTtsError::Backend(format!(
                    "Failed to load CPU ONNX session {}: {e}",
                    model_path.display()
                ))
            })
    }

    fn build_session(&self, model_path: &Path) -> Result<(Session, &'static str)> {
        #[cfg(target_os = "windows")]
        if self.should_use_directml() {
            // DirectML requires sequential execution + disabled memory pattern.
            let dml_attempt = Session::builder()
                .and_then(|b| b.with_optimization_level(GraphOptimizationLevel::Level1))
                .and_then(|b| b.with_memory_pattern(false))
                .and_then(|b| b.with_parallel_execution(false))
                .and_then(|b| b.with_intra_threads(2))
                .and_then(|b| b.with_inter_threads(1))
                .and_then(|b| {
                    b.with_execution_providers([ort::ep::DirectML::default()
                        .with_device_id(self.dml_device_id)
                        .build()
                        .error_on_failure()])
                })
                .and_then(|b| b.commit_from_file(model_path));

            match dml_attempt {
                Ok(sess) => return Ok((sess, "directml")),
                Err(dml_err) => {
                    eprintln!(
                        "[elaina-tts-native] DirectML EP unavailable ({dml_err}), falling back to CPU EP"
                    );
                }
            }
        }

        if self.should_try_cuda() {
            // Prefer CUDA EP with SameAsRequested arena + disabled memory pattern so
            // dynamic utterance lengths do not permanently reserve multi-GB arenas.
            let cuda_attempt = Session::builder()
                .and_then(|b| b.with_optimization_level(GraphOptimizationLevel::Level1))
                .and_then(|b| b.with_memory_pattern(false))
                .and_then(|b| b.with_intra_threads(2))
                .and_then(|b| b.with_inter_threads(1))
                .and_then(|b| {
                    b.with_execution_providers([CUDAExecutionProvider::default()
                        .with_conv_algorithm_search(ConvAlgorithmSearch::Heuristic)
                        .with_conv_max_workspace(false)
                        .with_arena_extend_strategy(ArenaExtendStrategy::SameAsRequested)
                        .build()
                        .error_on_failure()])
                })
                .and_then(|b| b.commit_from_file(model_path));

            match cuda_attempt {
                Ok(sess) => return Ok((sess, "cuda")),
                Err(cuda_err) => {
                    eprintln!(
                        "[elaina-tts-native] CUDA EP unavailable ({cuda_err}), falling back to CPU EP"
                    );
                }
            }
        }

        let cpu_sess = self.build_cpu_session(model_path)?;
        Ok((cpu_sess, "cpu"))
    }
}

impl NativeTtsBackend for OrtStockSbv2Backend {
    fn capability(&self) -> BackendCapability {
        self.capability.clone()
    }

    fn load_l0(&mut self, bundle: &NativeBundlePaths) -> Result<()> {
        if self.bert_session.is_some() && self.acoustic_session.is_some() {
            return Ok(());
        }
        let acoustic_path = if self.prefer_fp16_acoustic {
            bundle
                .acoustic_fp16_onnx
                .as_ref()
                .or(bundle.acoustic_onnx.as_ref())
        } else {
            bundle.acoustic_onnx.as_ref()
        }
        .ok_or_else(|| {
            NativeTtsError::BundleUnavailable("Stock SBV2 acoustic_onnx not found in bundle".into())
        })?;
        let style_path = bundle.style_vectors_npy.as_ref().ok_or_else(|| {
            NativeTtsError::BundleUnavailable("style_vectors.npy not found in bundle".into())
        })?;
        let vocab_path = bundle.vocab_txt.as_ref().ok_or_else(|| {
            NativeTtsError::BundleUnavailable("DeBERTa vocab.txt not found in bundle".into())
        })?;

        if self.dylib_dir.is_none() {
            self.dylib_dir = bundle.ort_dylib_dir.clone();
        }
        if self.dml_dylib_dir.is_none() {
            self.dml_dylib_dir = bundle.ort_dml_dylib_dir.clone();
        }
        self.ensure_ort_initialized()?;

        if self.g2p.is_none() {
            let dict_dir = bundle.jpreprocess_dict_dir.as_ref().ok_or_else(|| {
                NativeTtsError::BundleUnavailable(
                    "jpreprocess naist-jdic dictionary not found in onnx-runtime/jpreprocess-dict"
                        .into(),
                )
            })?;
            self.g2p = Some(JpG2pEngine::new(dict_dir)?);
        }
        if self.tokenizer.is_none() {
            self.tokenizer = Some(DebertaCharTokenizer::from_vocab_file(vocab_path)?);
        }
        if self.style_vecs.is_empty() {
            self.style_vecs = load_style_vectors_npy(style_path)?;
        }

        let (bert_sess, bert_ep) = self.build_session(&bundle.deberta_onnx)?;
        let bert_expects_token_type_ids = bert_sess
            .inputs()
            .iter()
            .any(|input| input.name() == "token_type_ids");
        let (acoustic_sess, acoustic_ep) = self.build_session(acoustic_path)?;
        self.active_provider = if bert_ep == acoustic_ep {
            bert_ep
        } else {
            "mixed"
        };
        let (status, reason) = match self.active_provider {
            "directml" => (
                CapabilityStatus::Supported,
                "Pure-Rust in-process ONNX Runtime (DirectML GPU active)".into(),
            ),
            "cuda" => (
                CapabilityStatus::Supported,
                "Pure-Rust in-process ONNX Runtime (CUDA active)".into(),
            ),
            "mixed" => (
                CapabilityStatus::Degraded,
                format!("Pure-Rust in-process ONNX Runtime (BERT={bert_ep}, Acoustic={acoustic_ep})"),
            ),
            _ => (
                CapabilityStatus::Degraded,
                "Pure-Rust in-process ONNX Runtime (CPU fallback active)".into(),
            ),
        };
        self.capability = BackendCapability {
            backend_id: "elaina-native-ort-sbv2".into(),
            status,
            reason,
        };
        self.bert_expects_token_type_ids = bert_expects_token_type_ids;
        self.bert_session = Some(bert_sess);
        self.acoustic_session = Some(acoustic_sess);
        // Keep active working-set pages (SQLite cache, Tokio heaps, jpreprocess G2P dict)
        // resident across warm load_l0(); EmptyWorkingSet runs strictly on unload_l2().
        Ok(())
    }

    fn unload_l2(&mut self) -> Result<()> {
        self.bert_session = None;
        self.acoustic_session = None;
        self.bert_expects_token_type_ids = false;
        self.active_provider = "unloaded";
        self.g2p = None;
        self.tokenizer = None;
        self.style_vecs.clear();
        self.style_vecs.shrink_to_fit();
        trim_process_working_set_best_effort();
        Ok(())
    }
    fn synthesize_clause(
        &mut self,
        clause: &ClauseWindow,
        prosody: &ResolvedProsody,
        _assist_text: Option<&str>,
        epoch: &Arc<AtomicU64>,
        expected_epoch: u64,
    ) -> Result<Vec<f32>> {
        if epoch.load(Ordering::Acquire) != expected_epoch {
            return Err(NativeTtsError::Cancelled);
        }

        let g2p = self
            .g2p
            .as_ref()
            .ok_or_else(|| NativeTtsError::Backend("G2P engine not loaded".into()))?;
        let tokenizer = self
            .tokenizer
            .as_ref()
            .ok_or_else(|| NativeTtsError::Backend("Tokenizer not loaded".into()))?;
        let style_vec = self
            .style_vecs
            .first()
            .ok_or_else(|| NativeTtsError::Backend("style_vectors.npy not loaded".into()))?;

        let prep = g2p.prepare_with_context(clause, tokenizer)?;
        let seq_len = prep.bert_input_ids.len();
        let phone_len = prep.phones.len();

        // 1. Run DeBERTa ONNX over full context window: [1, L_full] -> [L_full, 1024]
        let attention_mask = vec![1i64; seq_len];
        let input_ids_t = Tensor::from_array(([1usize, seq_len], prep.bert_input_ids))
            .map_err(|e| NativeTtsError::Backend(format!("bert input_ids tensor: {e}")))?;
        let attn_mask_t = Tensor::from_array(([1usize, seq_len], attention_mask))
            .map_err(|e| NativeTtsError::Backend(format!("bert attention_mask tensor: {e}")))?;

        let bert_sess = self
            .bert_session
            .as_mut()
            .ok_or_else(|| NativeTtsError::Backend("BERT ONNX session not loaded".into()))?;
        let bert_outputs = if self.bert_expects_token_type_ids {
            let token_type_ids = vec![0i64; seq_len];
            let token_type_t = Tensor::from_array(([1usize, seq_len], token_type_ids))
                .map_err(|e| NativeTtsError::Backend(format!("bert token_type_ids tensor: {e}")))?;
            bert_sess.run(ort::inputs![
                "input_ids" => input_ids_t,
                "attention_mask" => attn_mask_t,
                "token_type_ids" => token_type_t,
            ])
        } else {
            bert_sess.run(ort::inputs![
                "input_ids" => input_ids_t,
                "attention_mask" => attn_mask_t,
            ])
        }
        .map_err(|e| NativeTtsError::Backend(format!("BERT ONNX run failed: {e}")))?;
        let (bert_shape, bert_data) = bert_outputs[0]
            .try_extract_tensor::<f32>()
            .map_err(|e| NativeTtsError::Backend(format!("BERT output extract failed: {e}")))?;
        let hidden_dim = *bert_shape.last().unwrap_or(&1024) as usize;
        if hidden_dim != 1024 {
            return Err(NativeTtsError::Backend(format!(
                "Unexpected BERT hidden dim: {hidden_dim}"
            )));
        }

        if epoch.load(Ordering::Acquire) != expected_epoch {
            return Err(NativeTtsError::Cancelled);
        }

        // Slice `[CLS] + target_clause + [SEP]` hidden rows out of the full context window,
        // then expand by morpheme-accurate `word2ph` into [1, 1024, T] (channel-first).
        let mut bert_expanded = vec![0.0f32; 1024 * phone_len];
        let mut col = 0usize;
        let max_rows = bert_data.len() / 1024;
        let total_target_entries = prep.word2ph.len();
        for (tok_idx, &repeat) in prep.word2ph.iter().enumerate() {
            let src_row_idx = if tok_idx == 0 {
                0
            } else if tok_idx + 1 == total_target_entries {
                max_rows.saturating_sub(1)
            } else {
                (prep.bert_left_ctx_tokens + tok_idx).min(max_rows.saturating_sub(1))
            };
            let row = &bert_data[src_row_idx * 1024..(src_row_idx + 1) * 1024];
            for _ in 0..repeat {
                if col >= phone_len {
                    break;
                }
                for d in 0..1024 {
                    bert_expanded[d * phone_len + col] = row[d];
                }
                col += 1;
            }
        }
        drop(bert_outputs);

        // 2. Run stock official SBV2 JP-Extra acoustic ONNX with clamped mood-responsive prosody.
        let x_tst = Tensor::from_array(([1usize, phone_len], prep.phones))
            .map_err(|e| NativeTtsError::Backend(format!("x_tst tensor: {e}")))?;
        let x_tst_lengths = Tensor::from_array(([1usize], vec![phone_len as i64]))
            .map_err(|e| NativeTtsError::Backend(format!("x_tst_lengths tensor: {e}")))?;
        let sid = Tensor::from_array(([1usize], vec![0i64]))
            .map_err(|e| NativeTtsError::Backend(format!("sid tensor: {e}")))?;
        let tones = Tensor::from_array(([1usize, phone_len], prep.tones))
            .map_err(|e| NativeTtsError::Backend(format!("tones tensor: {e}")))?;
        let language = Tensor::from_array(([1usize, phone_len], prep.languages))
            .map_err(|e| NativeTtsError::Backend(format!("language tensor: {e}")))?;
        let bert = Tensor::from_array(([1usize, 1024usize, phone_len], bert_expanded))
            .map_err(|e| NativeTtsError::Backend(format!("bert tensor: {e}")))?;
        let style_t = Tensor::from_array(([1usize, 256usize], style_vec.clone()))
            .map_err(|e| NativeTtsError::Backend(format!("style_vec tensor: {e}")))?;

        let safe_length = prosody.length_scale.clamp(0.80, 1.28);
        let safe_sdp = prosody.sdp_ratio.clamp(0.15, 0.45);
        let safe_noise = prosody.noise_scale.clamp(0.45, 0.68);
        let safe_noise_w = prosody.noise_scale_w.clamp(0.65, 0.85);

        let length_scale = Tensor::from_array(([] as [usize; 0], vec![safe_length]))
            .map_err(|e| NativeTtsError::Backend(format!("length_scale tensor: {e}")))?;
        let sdp_ratio = Tensor::from_array(([] as [usize; 0], vec![safe_sdp]))
            .map_err(|e| NativeTtsError::Backend(format!("sdp_ratio tensor: {e}")))?;
        let noise_scale = Tensor::from_array(([] as [usize; 0], vec![safe_noise]))
            .map_err(|e| NativeTtsError::Backend(format!("noise_scale tensor: {e}")))?;
        let noise_scale_w = Tensor::from_array(([] as [usize; 0], vec![safe_noise_w]))
            .map_err(|e| NativeTtsError::Backend(format!("noise_scale_w tensor: {e}")))?;
        let acoustic_sess = self
            .acoustic_session
            .as_mut()
            .ok_or_else(|| NativeTtsError::Backend("Acoustic ONNX session not loaded".into()))?;
        let outputs = acoustic_sess
            .run(ort::inputs![
                "x_tst" => x_tst,
                "x_tst_lengths" => x_tst_lengths,
                "sid" => sid,
                "tones" => tones,
                "language" => language,
                "bert" => bert,
                "style_vec" => style_t,
                "length_scale" => length_scale,
                "sdp_ratio" => sdp_ratio,
                "noise_scale" => noise_scale,
                "noise_scale_w" => noise_scale_w,
            ])
            .map_err(|e| NativeTtsError::Backend(format!("Acoustic ONNX run failed: {e}")))?;

        let (_out_shape, pcm_slice) = outputs[0]
            .try_extract_tensor::<f32>()
            .map_err(|e| NativeTtsError::Backend(format!("Acoustic output extract failed: {e}")))?;
        Ok(pcm_slice.to_vec())
    }
}

/// Minimal pure-Rust NumPy `.npy` (v1/v2/v3, little-endian `<f4`) reader for all 256-dim style rows.
pub fn load_style_vectors_npy(path: &Path) -> Result<Vec<Vec<f32>>> {
    let bytes = std::fs::read(path)?;
    if bytes.len() < 16 || &bytes[0..6] != b"\x93NUMPY" {
        return Err(NativeTtsError::Backend(format!(
            "Invalid .npy magic in {}",
            path.display()
        )));
    }
    let major = bytes[6];
    let (header_len, data_offset) = if major == 1 {
        let len = u16::from_le_bytes([bytes[8], bytes[9]]) as usize;
        (len, 10 + len)
    } else {
        let len = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]) as usize;
        (len, 12 + len)
    };
    if data_offset + 256 * 4 > bytes.len() || header_len == 0 {
        return Err(NativeTtsError::Backend(format!(
            "Truncated style_vectors.npy in {}",
            path.display()
        )));
    }
    let total_floats = (bytes.len() - data_offset) / 4;
    let num_rows = (total_floats / 256).max(1);
    let mut rows = Vec::with_capacity(num_rows);
    for r in 0..num_rows {
        let mut vec = Vec::with_capacity(256);
        for i in 0..256 {
            let off = data_offset + (r * 256 + i) * 4;
            vec.push(f32::from_le_bytes([
                bytes[off],
                bytes[off + 1],
                bytes[off + 2],
                bytes[off + 3],
            ]));
        }
        rows.push(vec);
    }
    Ok(rows)
}

/// Backward-compatible loader returning row 0 (256-dim Neutral).
pub fn load_first_style_vector_npy(path: &Path) -> Result<Vec<f32>> {
    load_style_vectors_npy(path)?
        .into_iter()
        .next()
        .ok_or_else(|| NativeTtsError::Backend("Empty style_vectors.npy".into()))
}

fn ort_lib_filename() -> &'static str {
    if cfg!(target_os = "windows") {
        "onnxruntime.dll"
    } else if cfg!(target_os = "macos") {
        "libonnxruntime.dylib"
    } else {
        "libonnxruntime.so"
    }
}

/// Register ORT (and optionally sibling NVIDIA CUDA/cuDNN) DLL directories for the current process only.
#[cfg(windows)]
fn register_runtime_dll_dirs(ort_capi_dir: &Path, include_nvidia_dirs: bool) {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::System::LibraryLoader::{
        AddDllDirectory, SetDefaultDllDirectories, LOAD_LIBRARY_SEARCH_DEFAULT_DIRS,
        LOAD_LIBRARY_SEARCH_USER_DIRS,
    };

    let mut dirs: Vec<PathBuf> = vec![ort_capi_dir.to_path_buf()];
    // Only register sibling `nvidia/*/bin` directories when CUDA EP is enabled;
    // DirectML and CPU-only modes stay completely isolated from the ~2.4 GB CUDA/cuDNN DLL tree.
    if include_nvidia_dirs {
        if let Some(site_packages) = ort_capi_dir.parent().and_then(|p| p.parent()) {
            let nvidia = site_packages.join("nvidia");
            if let Ok(entries) = std::fs::read_dir(&nvidia) {
                for entry in entries.flatten() {
                    let bin = entry.path().join("bin");
                    if bin.is_dir() {
                        dirs.push(bin);
                    }
                }
            }
        }
    }

    unsafe {
        let _ = SetDefaultDllDirectories(
            LOAD_LIBRARY_SEARCH_DEFAULT_DIRS | LOAD_LIBRARY_SEARCH_USER_DIRS,
        );
        for d in &dirs {
            let wide: Vec<u16> = OsStr::new(d)
                .encode_wide()
                .chain(std::iter::once(0))
                .collect();
            let _ = AddDllDirectory(wide.as_ptr());
        }
    }

    // Also prepend to process-local PATH so delay-loaded provider DLLs resolve cleanly.
    let mut joined = std::ffi::OsString::new();
    for d in &dirs {
        joined.push(d.as_os_str());
        joined.push(";");
    }
    if let Some(existing) = std::env::var_os("PATH") {
        joined.push(existing);
    }
    std::env::set_var("PATH", joined);
}

#[cfg(not(windows))]
fn register_runtime_dll_dirs(_ort_capi_dir: &Path, _include_nvidia_dirs: bool) {}

#[cfg(windows)]
fn trim_process_working_set_best_effort() {
    use windows_sys::Win32::System::ProcessStatus::EmptyWorkingSet;
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    unsafe {
        let _ = EmptyWorkingSet(GetCurrentProcess());
    }
}

#[cfg(not(windows))]
fn trim_process_working_set_best_effort() {}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{discover_bundle, NativeTtsConfig, SynthesisRequest, TtsActorHandle};
    use std::time::Instant;

    #[test]
    fn execution_provider_preference_parses_and_isolates_cuda_vs_directml() {
        assert_eq!(
            ExecutionProviderPreference::from_config_str("directml"),
            ExecutionProviderPreference::DirectMl
        );
        assert_eq!(
            ExecutionProviderPreference::from_config_str("DML"),
            ExecutionProviderPreference::DirectMl
        );
        assert_eq!(
            ExecutionProviderPreference::from_config_str("cuda"),
            ExecutionProviderPreference::Cuda
        );
        assert_eq!(
            ExecutionProviderPreference::from_config_str("cpu"),
            ExecutionProviderPreference::CpuOnly
        );
        assert_eq!(
            ExecutionProviderPreference::from_config_str("auto"),
            ExecutionProviderPreference::Auto
        );

        let dml = OrtStockSbv2Backend::with_preference(
            Some(PathBuf::from("cuda_dir")),
            Some(PathBuf::from("dml_dir")),
            ExecutionProviderPreference::DirectMl,
            0,
            true,
        );
        assert!(!dml.should_try_cuda());
        assert_eq!(dml.should_use_directml(), cfg!(target_os = "windows"));

        let cpu = OrtStockSbv2Backend::new(Some(PathBuf::from("cuda_dir")), false);
        assert!(!cpu.should_try_cuda());
        assert!(!cpu.should_use_directml());

        let auto_with_dml = OrtStockSbv2Backend::with_preference(
            Some(PathBuf::from("cuda_dir")),
            Some(PathBuf::from("dml_dir")),
            ExecutionProviderPreference::Auto,
            0,
            true,
        );
        assert_eq!(
            auto_with_dml.should_use_directml(),
            cfg!(target_os = "windows")
        );
        assert_eq!(
            auto_with_dml.should_try_cuda(),
            !cfg!(target_os = "windows")
        );
    }

    #[test]
    #[ignore = "Requires local ONNX bundle, jpreprocess-dict, and onnxruntime-directml shared library"]
    fn live_pure_rust_onnx_directml_synthesis_smoke() {
        let project_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(|p| p.parent())
            .and_then(|p| p.parent())
            .expect("workspace parent")
            .to_path_buf();
        let bundle = discover_bundle(&project_root, None);
        assert!(bundle.ready, "bundle not ready: {:?}", bundle.missing_files);
        let paths = bundle.paths.as_ref().expect("bundle paths");
        let bert_path = paths.deberta_onnx.clone();
        assert!(
            paths.ort_dml_dylib_dir.is_some(),
            "missing Voice/Engines/Style-Bert-VITS2/onnx-runtime/ort-dml"
        );

        let backend = OrtStockSbv2Backend::with_preference(
            paths.ort_dylib_dir.clone(),
            paths.ort_dml_dylib_dir.clone(),
            ExecutionProviderPreference::DirectMl,
            0,
            true,
        );
        let actor = TtsActorHandle::spawn(NativeTtsConfig::default(), bundle, backend);

        let t_load = Instant::now();
        actor.prewarm().expect("DirectML prewarm failed");
        let load_ms = t_load.elapsed().as_millis();
        let st = actor.status().expect("status");
        println!(
            "RUST NATIVE DIRECTML PREWARM: {}ms | power={:?} | cap={:?} | bert={} | ram={}",
            load_ms,
            st.power_state,
            st.capability,
            bert_path.display(),
            format_process_ram_mb()
        );

        let req = SynthesisRequest {
            text: "旅を続けながら、この美しい世界を気ままに巡る才色兼備の魔女は、一体誰でしょう？そう、わたしです。".into(),
            mood: "Neutral".into(),
            assist_text: None,
            prosody_anchor: None,
            style_weight: None,
            speed: Some(1.0),
            tuning: None,
        };
        let t1 = Instant::now();
        let out = actor.synthesize(req, None).expect("DirectML synth 1 failed");
        let lat_ms = t1.elapsed().as_millis();
        assert_eq!(out.sample_rate, 44_100);
        assert!(out.duration_ms > 2_000, "too short: {}ms", out.duration_ms);
        println!(
            "RUST NATIVE DIRECTML SYNTH 1 (cold): {} bytes | dur={}ms | lat={}ms | rtf={:.4} | ram={}",
            out.wav_bytes.len(),
            out.duration_ms,
            lat_ms,
            lat_ms as f64 / out.duration_ms as f64,
            format_process_ram_mb()
        );

        let req2 = SynthesisRequest {
            text: "あら、もうこんな時間ですか。お茶でも淹れますから、少し休んでいきましょう。".into(),
            mood: "Neutral".into(),
            assist_text: None,
            prosody_anchor: None,
            style_weight: None,
            speed: Some(1.0),
            tuning: None,
        };
        let t2 = Instant::now();
        let out2 = actor.synthesize(req2, None).expect("DirectML synth 2 failed");
        let lat2_ms = t2.elapsed().as_millis();
        assert_eq!(out2.sample_rate, 44_100);
        assert!(out2.duration_ms > 1_500, "too short: {}ms", out2.duration_ms);
        println!(
            "RUST NATIVE DIRECTML SYNTH 2 (warm): {} bytes | dur={}ms | lat={}ms | rtf={:.4} | ram={}",
            out2.wav_bytes.len(),
            out2.duration_ms,
            lat2_ms,
            lat2_ms as f64 / out2.duration_ms as f64,
            format_process_ram_mb()
        );

        if let Ok(out_wav) = std::env::var("ELAINA_RUST_TTS_SMOKE_WAV") {
            std::fs::write(&out_wav, &out.wav_bytes).expect("write smoke wav");
            println!("WROTE DIRECTML SMOKE WAV: {out_wav}");
        }
    }

    #[cfg(windows)]
    fn format_process_ram_mb() -> String {
        use std::mem::size_of;
        use windows_sys::Win32::System::ProcessStatus::{
            GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
        };
        use windows_sys::Win32::System::Threading::GetCurrentProcess;
        let mut pmc: PROCESS_MEMORY_COUNTERS = unsafe { std::mem::zeroed() };
        pmc.cb = size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
        let ok = unsafe { GetProcessMemoryInfo(GetCurrentProcess(), &mut pmc, pmc.cb) };
        if ok != 0 {
            format!(
                "WS={:.1}MB Private={:.1}MB PeakWS={:.1}MB",
                pmc.WorkingSetSize as f64 / 1_048_576.0,
                pmc.PagefileUsage as f64 / 1_048_576.0,
                pmc.PeakWorkingSetSize as f64 / 1_048_576.0
            )
        } else {
            "unknown".into()
        }
    }

    #[cfg(not(windows))]
    fn format_process_ram_mb() -> String {
        "n/a".into()
    }

    #[test]
    #[ignore = "Requires local ONNX bundle, jpreprocess-dict, and onnxruntime shared library"]
    fn live_pure_rust_onnx_cuda_synthesis_smoke() {
        let project_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(|p| p.parent())
            .and_then(|p| p.parent())
            .expect("workspace parent")
            .to_path_buf();
        let bundle = discover_bundle(&project_root, None);
        assert!(bundle.ready, "bundle not ready: {:?}", bundle.missing_files);
        let paths = bundle.paths.as_ref().expect("bundle paths");
        assert!(paths.acoustic_onnx.is_some(), "missing acoustic_onnx");
        assert!(
            paths.jpreprocess_dict_dir.is_some(),
            "missing jpreprocess_dict_dir"
        );

        let backend = OrtStockSbv2Backend::new(paths.ort_dylib_dir.clone(), true);
        let actor = TtsActorHandle::spawn(NativeTtsConfig::default(), bundle, backend);

        let t_load = Instant::now();
        actor.prewarm().expect("prewarm failed");
        let load_ms = t_load.elapsed().as_millis();
        let st = actor.status().expect("status");
        println!(
            "RUST NATIVE PREWARM: {}ms | power={:?} | cap={:?}",
            load_ms, st.power_state, st.capability
        );

        let req1 = SynthesisRequest {
            text: "旅を続けながら、この美しい世界を気ままに巡る才色兼備の魔女は、一体誰でしょう？そう、わたしです。".into(),
            mood: "Neutral".into(),
            assist_text: None,
            prosody_anchor: None,
            style_weight: None,
            speed: Some(1.0),
            tuning: None,
        };
        let t1 = Instant::now();
        let out1 = actor.synthesize(req1, None).expect("synth 1 failed");
        let lat1 = t1.elapsed().as_millis();
        assert_eq!(out1.sample_rate, 44_100);
        assert!(out1.duration_ms > 2_000, "too short: {}ms", out1.duration_ms);
        assert!(out1.wav_bytes.len() > 44);
        println!(
            "RUST NATIVE SYNTH 1: {} bytes | dur={}ms | lat={}ms | rtf={:.4}",
            out1.wav_bytes.len(),
            out1.duration_ms,
            lat1,
            lat1 as f64 / out1.duration_ms as f64
        );

        let req2 = SynthesisRequest {
            text: "あら、もうこんな時間ですか。お茶でも淹れますから、少し休んでいきましょう。".into(),
            mood: "Neutral".into(),
            assist_text: None,
            prosody_anchor: None,
            style_weight: None,
            speed: Some(1.0),
            tuning: None,
        };
        let t2 = Instant::now();
        let out2 = actor.synthesize(req2, None).expect("synth 2 failed");
        let lat2 = t2.elapsed().as_millis();
        assert_eq!(out2.sample_rate, 44_100);
        assert!(out2.duration_ms > 1_500, "too short: {}ms", out2.duration_ms);
        println!(
            "RUST NATIVE SYNTH 2 (warm): {} bytes | dur={}ms | lat={}ms | rtf={:.4}",
            out2.wav_bytes.len(),
            out2.duration_ms,
            lat2,
            lat2 as f64 / out2.duration_ms as f64
        );

        if let Ok(out_wav) = std::env::var("ELAINA_RUST_TTS_SMOKE_WAV") {
            std::fs::write(&out_wav, &out1.wav_bytes).expect("write smoke wav");
            println!("WROTE SMOKE WAV: {out_wav}");
        }
    }
}
