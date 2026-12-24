//! Pure-Rust in-process ONNX Runtime CUDA engine for `IndexTTS-2.5` (Mixed-FP16).
//!
//! Runs directly inside the Rust/Tauri process with zero Python, zero PyTorch, and zero
//! Qwen 1.2 GB text-emotion LLM:
//! - Pure-Rust `.npz`/`.npy` loader (`spk_proj.npz`, `emo_matrix.npz` 8-dim emotion steering)
//! - Pure-Rust Tiktoken BPE frontend (`multilingual_zh_ja_yue_char_del.tiktoken`, ZH/EN/JA/YUE)
//! - Pure-Rust WAV reader, sinc-Hann resampler, Librosa Slaney Mel, Kaldi fbank, and
//!   SeamlessM4T `w2v-bert-2.0` feature extractor
//! - VRAM-hygienic staging for 8 GB GPUs (RTX 4070 Laptop):
//!   - Stage 1 (`campplus`, `semantic_model`, `emo_vec`, `length_regulator`) runs ONLY on
//!     `(ref_audio_path, mtime, len)` cache miss, caches compact tensors in an 8-slot RAM LRU,
//!     and immediately drops Stage 1 GPU sessions (~3.3 GB peak -> ~0.13 GB).
//!   - Stage 2b + Stage 3 (`gpt_step` with `with_memory_pattern(false)`, `semantic_codec_decode`,
//!     `length_regulator`, `cfm_estimator`, `bigvgan`) stay warm (~2.4 GB VRAM) during active
//!     reading while `gpt_prefill` loads/drops cleanly on demand.
//!   - Automatic idle unload after 180s of inactivity + explicit `unload()`.

use std::collections::{HashMap, HashSet, VecDeque};
use std::f64::consts::PI;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use fancy_regex::Regex;
use flate2::read::DeflateDecoder;
use serde::{Deserialize, Serialize};

use crate::bundle::{discover_ort_dml_dylib_dir, discover_ort_dylib_dir};
use crate::chunk_ola::encode_pcm_f32_to_wav;
use crate::{NativeTtsError, Result};

pub const INDEXTTS25_SAMPLE_RATE: u32 = 22_050;
pub const INDEXTTS25_FEATURE_SAMPLE_RATE: u32 = 16_000;
pub const INDEXTTS25_MAX_REF_SECONDS: usize = 15;
pub const INDEXTTS25_NUM_LAYERS: usize = 24;
pub const INDEXTTS25_START_TEXT_TOKEN: i64 = 0;
pub const INDEXTTS25_STOP_TEXT_TOKEN: i64 = 1;
pub const INDEXTTS25_START_MEL_TOKEN: i64 = 8192;
pub const INDEXTTS25_STOP_MEL_TOKEN: i64 = 8193;
pub const INDEXTTS25_DEFAULT_CFM_STEPS: usize = 16;
pub const INDEXTTS25_MIN_CFM_STEPS: usize = 8;
pub const INDEXTTS25_MAX_CFM_STEPS: usize = 32;
pub const INDEXTTS25_DEFAULT_IDLE_UNLOAD_SECS: u64 = 180;
const SPEAKER_CACHE_CAPACITY: usize = 8;

/// Resolve default interactive CFM Euler steps from `ELAINA_INDEXTTS25_CFM_STEPS`
/// (clamped to `8..=32`, defaulting to `16` for low-latency interactive dialogue).
pub fn resolve_default_cfm_steps() -> usize {
    parse_cfm_steps_str(std::env::var("ELAINA_INDEXTTS25_CFM_STEPS").ok().as_deref())
}

fn parse_cfm_steps_str(raw: Option<&str>) -> usize {
    raw.and_then(|s| s.trim().parse::<usize>().ok())
        .map(|v| v.clamp(INDEXTTS25_MIN_CFM_STEPS, INDEXTTS25_MAX_CFM_STEPS))
        .unwrap_or(INDEXTTS25_DEFAULT_CFM_STEPS)
}

pub const INDEXTTS25_EMOTION_LABELS: [&str; 8] = [
    "开心", "愤怒", "悲伤", "恐惧", "厌恶", "低落", "惊喜", "平静",
];

/// Exact 99-language prefix table + extra dialect keys matching `index_tts_2_5_onnx/core/frontend.py`.
const LANGUAGES: [&str; 106] = [
    "en", "zh", "de", "es", "ru", "ko", "fr", "ja", "pt", "tr", "pl", "ca", "nl", "ar", "sv",
    "it", "id", "hi", "fi", "vi", "he", "uk", "el", "ms", "cs", "ro", "da", "hu", "ta", "no",
    "th", "ur", "hr", "bg", "lt", "la", "mi", "ml", "cy", "sk", "te", "fa", "lv", "bn", "sr",
    "az", "sl", "kn", "et", "mk", "br", "eu", "is", "hy", "ne", "mn", "bs", "kk", "sq", "sw",
    "gl", "mr", "pa", "si", "km", "sn", "yo", "so", "af", "oc", "ka", "be", "tg", "sd", "gu",
    "am", "yi", "lo", "uz", "fo", "ht", "ps", "tk", "nn", "mt", "sa", "lb", "my", "bo", "tl",
    "mg", "as", "tt", "haw", "ln", "ha", "ba", "jw", "su", "yue", "minnan", "wuyu", "dialect",
    "zh/en", "en/zh", "common",
];

const AUDIO_EVENTS: [&str; 10] = [
    "ASR", "AED", "SER", "Speech", "/Speech", "BGM", "/BGM", "Laughter", "/Laughter", "Applause",
];
const AUDIO_EVENTS_TAIL: [&str; 1] = ["/Applause"];
const EMOTION_TOKENS: [&str; 4] = ["HAPPY", "SAD", "ANGRY", "NEUTRAL"];
const TTS_VOCAL_HEAD: [&str; 7] = [
    "TTS/B", "TTS/O", "TTS/Q", "TTS/A", "TTS/CO", "TTS/CL", "TTS/H",
];

const TIKTOKEN_PAT_STR: &str =
    r"'s|'t|'re|'ve|'m|'ll|'d| ?\p{L}+| ?\p{N}+| ?[^\s\p{L}\p{N}]+|\s+(?!\S)|\s+";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IndexTts25BundlePaths {
    pub root_dir: PathBuf,
    pub campplus_onnx: PathBuf,
    pub semantic_model_onnx: PathBuf,
    pub emo_vec_onnx: PathBuf,
    pub gpt_prefill_onnx: PathBuf,
    pub gpt_step_onnx: PathBuf,
    pub semantic_codec_decode_onnx: PathBuf,
    pub length_regulator_onnx: PathBuf,
    pub cfm_estimator_onnx: PathBuf,
    pub bigvgan_onnx: PathBuf,
    pub spk_proj_npz: PathBuf,
    pub emo_matrix_npz: PathBuf,
    pub tiktoken_vocab: PathBuf,
    pub ort_dylib_dir: Option<PathBuf>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IndexTts25BundleStatus {
    pub ready: bool,
    pub searched_dirs: Vec<PathBuf>,
    pub missing_files: Vec<String>,
    pub paths: Option<IndexTts25BundlePaths>,
}

pub fn discover_indextts25_bundle(
    project_root: &Path,
    custom_dir: Option<&Path>,
) -> IndexTts25BundleStatus {
    let mut candidates = Vec::new();
    if let Some(dir) = custom_dir {
        candidates.push(dir.to_path_buf());
    }
    if let Some(env_dir) = std::env::var_os("ELAINA_INDEXTTS25_DIR") {
        let p = PathBuf::from(env_dir);
        if !p.as_os_str().is_empty() && !candidates.iter().any(|c| c == &p) {
            candidates.push(p);
        }
    }
    let default_dir = project_root.join("Voice").join("Engines").join("IndexTts25");
    if !candidates.iter().any(|c| c == &default_dir) {
        candidates.push(default_dir);
    }

    let required_rel: [&str; 14] = [
        "campplus.onnx",
        "semantic_model/semantic_model.onnx",
        "emo_vec.onnx",
        "gpt_prefill/gpt_prefill.onnx",
        "gpt_prefill/gpt_prefill.onnx.data",
        "gpt_step/gpt_step.onnx",
        "gpt_step/gpt_step.onnx.data",
        "semantic_codec_decode.onnx",
        "length_regulator.onnx",
        "cfm_estimator/cfm_estimator.onnx",
        "bigvgan.onnx",
        "spk_proj.npz",
        "emo_matrix.npz",
        "multilingual_zh_ja_yue_char_del.tiktoken",
    ];

    for dir in &candidates {
        let all_present = required_rel.iter().all(|rel| {
            let mut p = dir.clone();
            for part in rel.split('/') {
                p.push(part);
            }
            p.is_file()
        });
        if all_present {
            let ort_dylib_dir = discover_ort_dylib_dir(project_root, dir)
                .or_else(|| {
                    let sbv2_venv = project_root
                        .join("Voice")
                        .join("Engines")
                        .join("Style-Bert-VITS2")
                        .join("venv")
                        .join("Lib")
                        .join("site-packages")
                        .join("onnxruntime")
                        .join("capi");
                    sbv2_venv.join("onnxruntime.dll").is_file().then_some(sbv2_venv)
                })
                .or_else(|| discover_ort_dml_dylib_dir(project_root, dir));

            let root_dir = dir.clone();
            return IndexTts25BundleStatus {
                ready: true,
                searched_dirs: candidates,
                missing_files: Vec::new(),
                paths: Some(IndexTts25BundlePaths {
                    campplus_onnx: root_dir.join("campplus.onnx"),
                    semantic_model_onnx: root_dir.join("semantic_model").join("semantic_model.onnx"),
                    emo_vec_onnx: root_dir.join("emo_vec.onnx"),
                    gpt_prefill_onnx: root_dir.join("gpt_prefill").join("gpt_prefill.onnx"),
                    gpt_step_onnx: root_dir.join("gpt_step").join("gpt_step.onnx"),
                    semantic_codec_decode_onnx: root_dir.join("semantic_codec_decode.onnx"),
                    length_regulator_onnx: root_dir.join("length_regulator.onnx"),
                    cfm_estimator_onnx: root_dir.join("cfm_estimator").join("cfm_estimator.onnx"),
                    bigvgan_onnx: root_dir.join("bigvgan.onnx"),
                    spk_proj_npz: root_dir.join("spk_proj.npz"),
                    emo_matrix_npz: root_dir.join("emo_matrix.npz"),
                    tiktoken_vocab: root_dir.join("multilingual_zh_ja_yue_char_del.tiktoken"),
                    root_dir,
                    ort_dylib_dir,
                }),
            };
        }
    }

    let mut missing_files = Vec::new();
    if let Some(first) = candidates.first() {
        for rel in &required_rel {
            let mut p = first.clone();
            for part in rel.split('/') {
                p.push(part);
            }
            if !p.is_file() {
                missing_files.push((*rel).to_string());
            }
        }
    }
    IndexTts25BundleStatus {
        ready: false,
        searched_dirs: candidates,
        missing_files,
        paths: None,
    }
}

// ============================================================================
// Pure-Rust `.npz` / `.npy` loader (ZIP STORED/DEFLATE + NumPy v1/v2)
// ============================================================================

#[derive(Debug, Clone)]
pub struct NpyArrayF32 {
    pub shape: Vec<usize>,
    pub data: Vec<f32>,
}

#[derive(Debug, Clone)]
pub struct NpyArrayI32 {
    pub shape: Vec<usize>,
    pub data: Vec<i32>,
}

fn read_u16_le(bytes: &[u8], off: usize) -> Result<u16> {
    let slice = bytes
        .get(off..off + 2)
        .ok_or_else(|| NativeTtsError::Backend("Unexpected EOF reading u16".into()))?;
    Ok(u16::from_le_bytes([slice[0], slice[1]]))
}

fn read_u32_le(bytes: &[u8], off: usize) -> Result<u32> {
    let slice = bytes
        .get(off..off + 4)
        .ok_or_else(|| NativeTtsError::Backend("Unexpected EOF reading u32".into()))?;
    Ok(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

/// Parse a standard `.npz` (ZIP archive) into a map of member filename -> raw `.npy` bytes.
pub fn load_npz_archive(path: &Path) -> Result<HashMap<String, Vec<u8>>> {
    let bytes = std::fs::read(path)?;
    if bytes.len() < 22 {
        return Err(NativeTtsError::Backend(format!(
            "Invalid npz archive {}: too short",
            path.display()
        )));
    }
    // Find ZIP End of Central Directory (signature 0x06054b50) scanning backwards.
    let search_start = bytes.len().saturating_sub(65_557);
    let mut eocd_off = None;
    for pos in (search_start..=bytes.len() - 22).rev() {
        if &bytes[pos..pos + 4] == b"PK\x05\x06" {
            eocd_off = Some(pos);
            break;
        }
    }
    let eocd = eocd_off.ok_or_else(|| {
        NativeTtsError::Backend(format!("Missing ZIP EOCD in {}", path.display()))
    })?;
    let total_entries = read_u16_le(&bytes, eocd + 10)? as usize;
    let cd_offset = read_u32_le(&bytes, eocd + 16)? as usize;

    let mut members = HashMap::with_capacity(total_entries);
    let mut cursor = cd_offset;
    for _ in 0..total_entries {
        if bytes.get(cursor..cursor + 4) != Some(b"PK\x01\x02") {
            return Err(NativeTtsError::Backend(format!(
                "Corrupt ZIP central directory in {}",
                path.display()
            )));
        }
        let method = read_u16_le(&bytes, cursor + 10)?;
        let comp_size = read_u32_le(&bytes, cursor + 20)? as usize;
        let uncomp_size = read_u32_le(&bytes, cursor + 24)? as usize;
        let name_len = read_u16_le(&bytes, cursor + 28)? as usize;
        let extra_len = read_u16_le(&bytes, cursor + 30)? as usize;
        let comment_len = read_u16_le(&bytes, cursor + 32)? as usize;
        let local_off = read_u32_le(&bytes, cursor + 42)? as usize;
        let name_bytes = bytes
            .get(cursor + 46..cursor + 46 + name_len)
            .ok_or_else(|| NativeTtsError::Backend("Truncated ZIP entry name".into()))?;
        let name = String::from_utf8_lossy(name_bytes).to_string();
        cursor += 46 + name_len + extra_len + comment_len;

        if bytes.get(local_off..local_off + 4) != Some(b"PK\x03\x04") {
            return Err(NativeTtsError::Backend("Corrupt ZIP local header".into()));
        }
        let l_name_len = read_u16_le(&bytes, local_off + 26)? as usize;
        let l_extra_len = read_u16_le(&bytes, local_off + 28)? as usize;
        let data_start = local_off + 30 + l_name_len + l_extra_len;
        let comp_slice = bytes
            .get(data_start..data_start + comp_size)
            .ok_or_else(|| NativeTtsError::Backend("Truncated ZIP member data".into()))?;

        let raw = match method {
            0 => comp_slice.to_vec(),
            8 => {
                let mut dec = DeflateDecoder::new(comp_slice);
                let mut out = Vec::with_capacity(uncomp_size);
                dec.read_to_end(&mut out)?;
                out
            }
            other => {
                return Err(NativeTtsError::Backend(format!(
                    "Unsupported ZIP compression method {other} in {}",
                    path.display()
                )));
            }
        };
        members.insert(name, raw);
    }
    Ok(members)
}

fn parse_npy_header(bytes: &[u8]) -> Result<(String, Vec<usize>, usize)> {
    if bytes.len() < 10 || &bytes[0..6] != b"\x93NUMPY" {
        return Err(NativeTtsError::Backend("Invalid .npy magic header".into()));
    }
    let major = bytes[6];
    let (header_len, data_start) = match major {
        1 => {
            let len = read_u16_le(bytes, 8)? as usize;
            (len, 10 + len)
        }
        2 | 3 => {
            let len = read_u32_le(bytes, 8)? as usize;
            (len, 12 + len)
        }
        other => {
            return Err(NativeTtsError::Backend(format!(
                "Unsupported .npy version {other}"
            )));
        }
    };
    let hdr_slice = bytes
        .get(data_start - header_len..data_start)
        .ok_or_else(|| NativeTtsError::Backend("Truncated .npy header".into()))?;
    let hdr = std::str::from_utf8(hdr_slice)
        .map_err(|e| NativeTtsError::Backend(format!("Invalid UTF-8 in .npy header: {e}")))?;

    let descr = extract_py_quoted_value(hdr, "'descr'")
        .ok_or_else(|| NativeTtsError::Backend(format!("Missing descr in .npy header: {hdr}")))?;
    let shape_pos = hdr
        .find("'shape'")
        .ok_or_else(|| NativeTtsError::Backend(format!("Missing shape in .npy header: {hdr}")))?;
    let rest = &hdr[shape_pos..];
    let lparen = rest
        .find('(')
        .ok_or_else(|| NativeTtsError::Backend("Malformed .npy shape tuple".into()))?;
    let rparen = rest[lparen..]
        .find(')')
        .ok_or_else(|| NativeTtsError::Backend("Unterminated .npy shape tuple".into()))?;
    let tuple_str = &rest[lparen + 1..lparen + rparen];
    let mut shape = Vec::new();
    for part in tuple_str.split(',') {
        let t = part.trim();
        if !t.is_empty() {
            let dim = t.parse::<usize>().map_err(|e| {
                NativeTtsError::Backend(format!("Invalid .npy shape dim '{t}': {e}"))
            })?;
            shape.push(dim);
        }
    }
    Ok((descr, shape, data_start))
}

fn extract_py_quoted_value(hdr: &str, key: &str) -> Option<String> {
    let idx = hdr.find(key)?;
    let after = &hdr[idx + key.len()..];
    let colon = after.find(':')?;
    let val = after[colon + 1..].trim_start();
    let quote = val.chars().next()?;
    if quote != '\'' && quote != '"' {
        return None;
    }
    let inner = &val[1..];
    let end = inner.find(quote)?;
    Some(inner[..end].to_string())
}

pub fn parse_npy_f32(bytes: &[u8]) -> Result<NpyArrayF32> {
    let (descr, shape, data_start) = parse_npy_header(bytes)?;
    let n: usize = shape.iter().copied().product();
    let payload = bytes
        .get(data_start..)
        .ok_or_else(|| NativeTtsError::Backend("Truncated .npy payload".into()))?;
    let data = match descr.as_str() {
        "<f4" | "=f4" | "f4" => {
            if payload.len() < n * 4 {
                return Err(NativeTtsError::Backend("Truncated f32 .npy payload".into()));
            }
            payload[..n * 4]
                .chunks_exact(4)
                .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
                .collect()
        }
        "<f8" | "=f8" | "f8" => {
            if payload.len() < n * 8 {
                return Err(NativeTtsError::Backend("Truncated f64 .npy payload".into()));
            }
            payload[..n * 8]
                .chunks_exact(8)
                .map(|c| f64::from_le_bytes([c[0], c[1], c[2], c[3], c[4], c[5], c[6], c[7]]) as f32)
                .collect()
        }
        other => {
            return Err(NativeTtsError::Backend(format!(
                "Unsupported .npy float dtype '{other}'"
            )));
        }
    };
    Ok(NpyArrayF32 { shape, data })
}

pub fn parse_npy_i32(bytes: &[u8]) -> Result<NpyArrayI32> {
    let (descr, shape, data_start) = parse_npy_header(bytes)?;
    let n: usize = shape.iter().copied().product();
    let payload = bytes
        .get(data_start..)
        .ok_or_else(|| NativeTtsError::Backend("Truncated .npy payload".into()))?;
    let data = match descr.as_str() {
        "<i4" | "=i4" | "i4" => {
            if payload.len() < n * 4 {
                return Err(NativeTtsError::Backend("Truncated i32 .npy payload".into()));
            }
            payload[..n * 4]
                .chunks_exact(4)
                .map(|c| i32::from_le_bytes([c[0], c[1], c[2], c[3]]))
                .collect()
        }
        "<i8" | "=i8" | "i8" => {
            if payload.len() < n * 8 {
                return Err(NativeTtsError::Backend("Truncated i64 .npy payload".into()));
            }
            payload[..n * 8]
                .chunks_exact(8)
                .map(|c| {
                    i64::from_le_bytes([c[0], c[1], c[2], c[3], c[4], c[5], c[6], c[7]]) as i32
                })
                .collect()
        }
        other => {
            return Err(NativeTtsError::Backend(format!(
                "Unsupported .npy int dtype '{other}'"
            )));
        }
    };
    Ok(NpyArrayI32 { shape, data })
}

#[derive(Debug, Clone)]
pub struct SpeakerProjection {
    /// `[1280, 192]` row-major
    pub weight: Vec<f32>,
    /// `[1280]`
    pub bias: Vec<f32>,
}

impl SpeakerProjection {
    pub fn load(path: &Path) -> Result<Self> {
        let map = load_npz_archive(path)?;
        let w_bytes = map
            .get("weight.npy")
            .ok_or_else(|| NativeTtsError::Backend("spk_proj.npz missing weight.npy".into()))?;
        let b_bytes = map
            .get("bias.npy")
            .ok_or_else(|| NativeTtsError::Backend("spk_proj.npz missing bias.npy".into()))?;
        let w = parse_npy_f32(w_bytes)?;
        let b = parse_npy_f32(b_bytes)?;
        if w.shape != vec![1280, 192] || b.shape != vec![1280] {
            return Err(NativeTtsError::Backend(format!(
                "Unexpected spk_proj shapes: weight={:?}, bias={:?}",
                w.shape, b.shape
            )));
        }
        Ok(Self {
            weight: w.data,
            bias: b.data,
        })
    }

    /// Computes `style[192] @ weight.T[192, 1280] + bias[1280] -> [1280]`.
    pub fn project(&self, style: &[f32]) -> Vec<f32> {
        let mut out = vec![0.0f32; 1280];
        for row in 0..1280 {
            let row_slice = &self.weight[row * 192..(row + 1) * 192];
            let mut acc = self.bias[row] as f64;
            for col in 0..192 {
                acc += (style[col] as f64) * (row_slice[col] as f64);
            }
            out[row] = acc as f32;
        }
        out
    }
}

#[derive(Debug, Clone)]
pub struct IndexTts25EmotionMatrix {
    /// `[73, 192]` row-major
    pub spk_matrix: Vec<f32>,
    /// `[73, 1280]` row-major
    pub emo_matrix: Vec<f32>,
    /// `[8]` counts summing to 73 (`[3, 17, 2, 8, 4, 5, 10, 24]`)
    pub emo_num: [usize; 8],
}

impl IndexTts25EmotionMatrix {
    pub fn load(path: &Path) -> Result<Self> {
        let map = load_npz_archive(path)?;
        let s_bytes = map
            .get("spk_matrix.npy")
            .ok_or_else(|| NativeTtsError::Backend("emo_matrix.npz missing spk_matrix.npy".into()))?;
        let e_bytes = map
            .get("emo_matrix.npy")
            .ok_or_else(|| NativeTtsError::Backend("emo_matrix.npz missing emo_matrix.npy".into()))?;
        let n_bytes = map
            .get("emo_num.npy")
            .ok_or_else(|| NativeTtsError::Backend("emo_matrix.npz missing emo_num.npy".into()))?;
        let s = parse_npy_f32(s_bytes)?;
        let e = parse_npy_f32(e_bytes)?;
        let n = parse_npy_i32(n_bytes)?;
        if n.data.len() != 8 {
            return Err(NativeTtsError::Backend(format!(
                "emo_num must have 8 entries, got {}",
                n.data.len()
            )));
        }
        let mut emo_num = [0usize; 8];
        let mut sum = 0usize;
        for i in 0..8 {
            emo_num[i] = n.data[i].max(0) as usize;
            sum += emo_num[i];
        }
        if s.shape != vec![sum, 192] || e.shape != vec![sum, 1280] {
            return Err(NativeTtsError::Backend(format!(
                "Unexpected emo_matrix shapes: spk={:?}, emo={:?}, sum={sum}",
                s.shape, e.shape
            )));
        }
        Ok(Self {
            spk_matrix: s.data,
            emo_matrix: e.data,
            emo_num,
        })
    }
}

/// Official IndexTTS-2.5 Qwen-free 8-dim emotion vector steering:
/// `[happy, angry, sad, afraid, disgusted, melancholic, surprised, calm]`.
pub fn apply_emotion_vector(
    style: &[f32],
    emovec_ref: &[f32],
    matrix: &IndexTts25EmotionMatrix,
    emo_vector: &[f32; 8],
    emo_alpha: f32,
) -> Vec<f32> {
    let alpha = if emo_alpha.is_finite() {
        emo_alpha.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let mut w = [0.0f32; 8];
    let mut w_sum = 0.0f32;
    for i in 0..8 {
        let v = if emo_vector[i].is_finite() {
            emo_vector[i].clamp(0.0, 1.0) * alpha
        } else {
            0.0
        };
        w[i] = v;
        w_sum += v;
    }
    if w_sum <= 1e-6 {
        return emovec_ref.to_vec();
    }
    if w_sum > 0.8 {
        let scale = 0.8 / w_sum;
        for item in &mut w {
            *item *= scale;
        }
        w_sum = w.iter().sum();
    }

    let s_norm = style
        .iter()
        .map(|&v| (v as f64) * (v as f64))
        .sum::<f64>()
        .sqrt()
        + 1e-12;

    let mut emovec_mat = vec![0.0f64; 1280];
    let mut offset = 0usize;
    for g in 0..8 {
        let count = matrix.emo_num[g];
        let mut best_idx = 0usize;
        let mut best_sim = f64::NEG_INFINITY;
        for j in 0..count {
            let row = &matrix.spk_matrix[(offset + j) * 192..(offset + j + 1) * 192];
            let mut dot = 0.0f64;
            let mut r_norm_sq = 0.0f64;
            for k in 0..192 {
                let rk = row[k] as f64;
                dot += rk * (style[k] as f64);
                r_norm_sq += rk * rk;
            }
            let sim = dot / (r_norm_sq.sqrt() * s_norm + 1e-12);
            if sim > best_sim {
                best_sim = sim;
                best_idx = j;
            }
        }
        let emo_row = &matrix.emo_matrix[(offset + best_idx) * 1280..(offset + best_idx + 1) * 1280];
        let wg = w[g] as f64;
        for d in 0..1280 {
            emovec_mat[d] += wg * (emo_row[d] as f64);
        }
        offset += count;
    }

    let keep_ref = (1.0 - w_sum) as f64;
    let mut out = vec![0.0f32; 1280];
    for d in 0..1280 {
        out[d] = (emovec_mat[d] + keep_ref * (emovec_ref[d] as f64)) as f32;
    }
    out
}

// ============================================================================
// Pure-Rust Tiktoken BPE Frontend (`multilingual_zh_ja_yue_char_del.tiktoken`)
// ============================================================================

pub struct IndexTts25Tokenizer {
    ranks: HashMap<Vec<u8>, u32>,
    special_tokens: HashMap<String, u32>,
    special_re: regex::Regex,
    pat_re: Regex,
    text_pos_capacity: usize,
}

impl IndexTts25Tokenizer {
    pub fn load(vocab_path: &Path) -> Result<Self> {
        let raw = std::fs::read_to_string(vocab_path)?;
        let mut ranks = HashMap::with_capacity(60_000);
        for line in raw.lines() {
            let mut parts = line.split_whitespace();
            let Some(b64) = parts.next() else {
                continue;
            };
            let Some(rank_str) = parts.next() else {
                continue;
            };
            let token_bytes = if b64.trim_matches('=').is_empty() {
                Vec::new()
            } else {
                base64::engine::general_purpose::STANDARD
                    .decode(b64)
                    .map_err(|e| {
                        NativeTtsError::Backend(format!("Invalid base64 token in tiktoken: {e}"))
                    })?
            };
            let rank = rank_str.parse::<u32>().map_err(|e| {
                NativeTtsError::Backend(format!("Invalid rank '{rank_str}' in tiktoken: {e}"))
            })?;
            ranks.insert(token_bytes, rank);
        }

        // Exact special token registration order matching `index_tts_2_5_onnx/core/frontend.py`.
        let mut n_vocab = ranks.len() as u32;
        let mut specials: Vec<String> = Vec::with_capacity(1700);
        specials.push("<|endoftext|>".into());
        specials.push("<|startoftranscript|>".into());
        for lang in LANGUAGES.iter().take(99) {
            specials.push(format!("<|{lang}|>"));
        }
        for ae in AUDIO_EVENTS.iter().chain(AUDIO_EVENTS_TAIL.iter()) {
            specials.push(format!("<|{ae}|>"));
        }
        for em in EMOTION_TOKENS.iter() {
            specials.push(format!("<|{em}|>"));
        }
        for ctrl in [
            "<|translate|>",
            "<|transcribe|>",
            "<|startoflm|>",
            "<|startofprev|>",
            "<|nospeech|>",
            "<|notimestamps|>",
        ] {
            specials.push(ctrl.into());
        }
        for i in 1..=30 {
            specials.push(format!("<|SPECIAL_TOKEN_{i}|>"));
        }
        for head in TTS_VOCAL_HEAD.iter() {
            specials.push(format!("<|{head}|>"));
        }
        for i in 1..=13 {
            specials.push(format!("<|TTS/SP{i:02}|>"));
        }
        for i in 0..1501 {
            specials.push(format!("<|{:.2}|>", (i as f64) * 0.02));
        }

        let mut special_tokens = HashMap::with_capacity(specials.len());
        for tok in &specials {
            special_tokens.insert(tok.clone(), n_vocab);
            n_vocab += 1;
        }
        let escaped: Vec<String> = specials.iter().map(|s| regex::escape(s)).collect();
        let special_re = regex::Regex::new(&escaped.join("|")).map_err(|e| {
            NativeTtsError::Backend(format!("Failed compiling special token regex: {e}"))
        })?;
        let pat_re = Regex::new(TIKTOKEN_PAT_STR).map_err(|e| {
            NativeTtsError::Backend(format!("Failed compiling tiktoken PAT_STR: {e}"))
        })?;

        Ok(Self {
            ranks,
            special_tokens,
            special_re,
            pat_re,
            text_pos_capacity: 602,
        })
    }

    pub fn lang_to_token(lang: &str) -> i64 {
        let lower = lang.trim().to_ascii_lowercase();
        LANGUAGES
            .iter()
            .position(|&l| l == lower)
            .unwrap_or_else(|| LANGUAGES.iter().position(|&l| l == "common").unwrap_or(105))
            as i64
    }

    /// Encode text with `allowed_special = 'all'` matching `tiktoken.Encoding.encode`.
    pub fn encode(&self, text: &str) -> Vec<i64> {
        let mut out = Vec::new();
        let mut pos = 0usize;
        for m in self.special_re.find_iter(text) {
            if m.start() > pos {
                self.encode_ordinary(&text[pos..m.start()], &mut out);
            }
            if let Some(&id) = self.special_tokens.get(m.as_str()) {
                out.push(id as i64);
            }
            pos = m.end();
        }
        if pos < text.len() {
            self.encode_ordinary(&text[pos..], &mut out);
        }
        out
    }

    fn encode_ordinary(&self, text: &str, out: &mut Vec<i64>) {
        for mat in self.pat_re.find_iter(text).flatten() {
            let piece = mat.as_str().as_bytes();
            if let Some(&rank) = self.ranks.get(piece) {
                out.push(rank as i64);
            } else {
                self.byte_pair_encode(piece, out);
            }
        }
    }

    fn byte_pair_encode(&self, piece: &[u8], out: &mut Vec<i64>) {
        if piece.is_empty() {
            return;
        }
        if piece.len() == 1 {
            if let Some(&rank) = self.ranks.get(piece) {
                out.push(rank as i64);
            }
            return;
        }
        // Standard tiktoken BPE merge loop over byte offsets `parts[i] = (start_idx, merge_rank)`.
        let mut parts: Vec<(usize, u32)> = Vec::with_capacity(piece.len() + 1);
        let mut min_rank = (u32::MAX, usize::MAX);
        for i in 0..piece.len() - 1 {
            let r = self
                .ranks
                .get(&piece[i..i + 2])
                .copied()
                .unwrap_or(u32::MAX);
            if r < min_rank.0 {
                min_rank = (r, i);
            }
            parts.push((i, r));
        }
        parts.push((piece.len() - 1, u32::MAX));
        parts.push((piece.len(), u32::MAX));

        while min_rank.0 != u32::MAX {
            let i = min_rank.1;
            if i > 0 {
                let start = parts[i - 1].0;
                let end = parts[i + 2].0;
                parts[i - 1].1 = self
                    .ranks
                    .get(&piece[start..end])
                    .copied()
                    .unwrap_or(u32::MAX);
            }
            let start = parts[i].0;
            let end = if i + 3 < parts.len() {
                parts[i + 3].0
            } else {
                usize::MAX
            };
            parts[i].1 = if end != usize::MAX {
                self.ranks
                    .get(&piece[start..end])
                    .copied()
                    .unwrap_or(u32::MAX)
            } else {
                u32::MAX
            };
            parts.remove(i + 1);

            min_rank = (u32::MAX, usize::MAX);
            for (idx, &(_, r)) in parts.iter().take(parts.len().saturating_sub(2)).enumerate() {
                if r < min_rank.0 {
                    min_rank = (r, idx);
                }
            }
        }

        for w in parts.windows(2) {
            if let Some(&rank) = self.ranks.get(&piece[w[0].0..w[1].0]) {
                out.push(rank as i64);
            }
        }
    }

    fn clean_char_rep(text: &str) -> String {
        // Multi-char sequences first (exact CHAR_REP_MAP from frontend.py), then single chars.
        let s = text
            .replace("...", "…")
            .replace(",,,", "…")
            .replace("，，，", "…")
            .replace("……", "…");
        let mut out = String::with_capacity(s.len());
        for ch in s.chars() {
            match ch {
                '：' | '；' | ';' | '，' | '、' | ':' => out.push(','),
                '。' => out.push('.'),
                '！' => out.push('!'),
                '？' => out.push('?'),
                '\n' => out.push(' '),
                '·' | '—' | '～' | '~' => out.push('-'),
                '“' | '”' | '"' | '‘' | '’' | '（' | '）' | '(' | ')' | '《' | '》' | '【'
                | '】' | '[' | ']' | '「' | '」' => out.push('\''),
                other => out.push(other),
            }
        }
        out
    }

    fn token_len(&self, text: &str) -> usize {
        self.encode(text).len()
    }

    fn split_text_by_tokens(&self, text: &str, max_tokens: usize, lang_prefix: &str) -> Vec<String> {
        let budget = max_tokens
            .min(self.text_pos_capacity.saturating_sub(2))
            .saturating_sub(self.token_len(lang_prefix))
            .max(1);
        if self.token_len(text) <= budget {
            return vec![text.to_string()];
        }

        // Split on sentence/clause punctuation while keeping delimiters attached.
        let mut parts: Vec<String> = Vec::new();
        let mut cur = String::new();
        for ch in text.chars() {
            cur.push(ch);
            if matches!(
                ch,
                '，' | '。' | '！' | '？' | '、' | '；' | '：' | ',' | '.' | '!' | '?' | ';' | ':' | '\n'
            ) {
                if !cur.is_empty() {
                    parts.push(std::mem::take(&mut cur));
                }
            }
        }
        if !cur.is_empty() {
            parts.push(cur);
        }

        let mut chunks: Vec<String> = Vec::new();
        for part in parts {
            if self.token_len(&part) <= budget {
                chunks.push(part);
                continue;
            }
            let mut acc = String::new();
            for ch in part.chars() {
                let mut cand = acc.clone();
                cand.push(ch);
                if !acc.is_empty() && self.token_len(&cand) > budget {
                    chunks.push(acc);
                    acc = ch.to_string();
                } else {
                    acc.push(ch);
                }
            }
            if !acc.is_empty() {
                chunks.push(acc);
            }
        }

        let mut segments: Vec<String> = Vec::new();
        let mut current = String::new();
        for chunk in chunks {
            let mut cand = current.clone();
            cand.push_str(&chunk);
            if !current.is_empty() && self.token_len(&cand) > budget {
                segments.push(current);
                current = chunk;
            } else {
                current.push_str(&chunk);
            }
        }
        if !current.is_empty() {
            segments.push(current);
        }
        if segments.is_empty() {
            vec![text.to_string()]
        } else {
            segments
        }
    }

    /// Prepare per-segment token IDs matching `Frontend.prepare(..., use_normalization=False)`.
    pub fn prepare(&self, text: &str, lang: &str, max_text_tokens_per_segment: usize) -> Vec<Vec<i64>> {
        let lang_lower = lang.trim().to_ascii_lowercase();
        let lang_prefix = format!("<|{lang_lower}|> ");
        let mut cleaned = Self::clean_char_rep(text);
        if matches!(lang_lower.as_str(), "ja" | "zh" | "zhen" | "en") {
            cleaned = cleaned.to_lowercase();
        } else if lang_lower == "es" {
            cleaned = cleaned.to_uppercase();
        }

        // Uppercase any embedded `<|...|>` special tag inside text (preserving `<|lang|>` prefix later).
        let tag_re = regex::Regex::new(r"<\|([^|]+)\|>").expect("static tag regex");
        let normalized = tag_re
            .replace_all(&cleaned, |caps: &regex::Captures| {
                format!("<|{}|>", caps[1].to_uppercase())
            })
            .into_owned();

        let segments = self.split_text_by_tokens(&normalized, max_text_tokens_per_segment, &lang_prefix);
        segments
            .into_iter()
            .map(|seg| {
                let prefixed = format!("{lang_prefix}{seg}");
                self.encode(&prefixed)
                    .into_iter()
                    .filter(|&t| t > 1)
                    .collect::<Vec<i64>>()
            })
            .filter(|ids| !ids.is_empty())
            .collect()
    }
}

// ============================================================================
// Pure-Rust Audio DSP (WAV Reader, Sinc-Hann Resampler, FFT, Mel, Kaldi Fbank)
// ============================================================================

/// Read a RIFF/WAVE file into mono `f32` samples in `[-1.0, 1.0]` plus its sample rate.
pub fn read_wav_mono_f32(path: &Path) -> Result<(Vec<f32>, u32)> {
    let bytes = std::fs::read(path)?;
    if bytes.len() < 44 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err(NativeTtsError::Backend(format!(
            "Unsupported or corrupt WAV file: {}",
            path.display()
        )));
    }
    let mut audio_format = 1u16;
    let mut num_channels = 1u16;
    let mut sample_rate = 0u32;
    let mut bits_per_sample = 16u16;
    let mut data_slice: Option<&[u8]> = None;

    let mut pos = 12usize;
    while pos + 8 <= bytes.len() {
        let chunk_id = &bytes[pos..pos + 4];
        let chunk_size = read_u32_le(&bytes, pos + 4)? as usize;
        let body_start = pos + 8;
        let body_end = (body_start + chunk_size).min(bytes.len());
        if chunk_id == b"fmt " && body_end >= body_start + 16 {
            audio_format = read_u16_le(&bytes, body_start)?;
            num_channels = read_u16_le(&bytes, body_start + 2)?.max(1);
            sample_rate = read_u32_le(&bytes, body_start + 4)?;
            bits_per_sample = read_u16_le(&bytes, body_start + 14)?;
            if audio_format == 0xFFFE && body_end >= body_start + 40 {
                // WAVE_FORMAT_EXTENSIBLE: subformat GUID first 2 bytes hold real format tag (1=PCM, 3=Float).
                audio_format = read_u16_le(&bytes, body_start + 24)?;
            }
        } else if chunk_id == b"data" {
            data_slice = Some(&bytes[body_start..body_end]);
            break;
        }
        pos = body_start + chunk_size + (chunk_size & 1);
    }

    let raw = data_slice.ok_or_else(|| {
        NativeTtsError::Backend(format!("WAV file missing 'data' chunk: {}", path.display()))
    })?;
    if sample_rate == 0 {
        return Err(NativeTtsError::Backend(format!(
            "WAV file missing valid 'fmt ' chunk: {}",
            path.display()
        )));
    }

    let ch = num_channels as usize;
    let bytes_per_sample = (bits_per_sample as usize) / 8;
    if bytes_per_sample == 0 {
        return Err(NativeTtsError::Backend("Invalid WAV bits_per_sample".into()));
    }
    let frame_stride = ch * bytes_per_sample;
    let n_frames = raw.len() / frame_stride;
    let mut mono = Vec::with_capacity(n_frames);

    for f in 0..n_frames {
        let mut acc = 0.0f32;
        for c in 0..ch {
            let off = f * frame_stride + c * bytes_per_sample;
            let sample = match (audio_format, bits_per_sample) {
                (1, 8) => ((raw[off] as f32) - 128.0) / 128.0,
                (1, 16) => i16::from_le_bytes([raw[off], raw[off + 1]]) as f32 / 32768.0,
                (1, 24) => {
                    let b0 = raw[off] as i32;
                    let b1 = (raw[off + 1] as i32) << 8;
                    let b2 = ((raw[off + 2] as i8) as i32) << 16;
                    (b0 | b1 | b2) as f32 / 8_388_608.0
                }
                (1, 32) => {
                    i32::from_le_bytes([raw[off], raw[off + 1], raw[off + 2], raw[off + 3]]) as f32
                        / 2_147_483_648.0
                }
                (3, 32) => {
                    f32::from_le_bytes([raw[off], raw[off + 1], raw[off + 2], raw[off + 3]])
                }
                _ => {
                    return Err(NativeTtsError::Backend(format!(
                        "Unsupported WAV format={audio_format}, bits={bits_per_sample}"
                    )));
                }
            };
            acc += sample;
        }
        mono.push(acc / (ch as f32));
    }
    Ok((mono, sample_rate))
}

fn gcd_usize(mut a: usize, mut b: usize) -> usize {
    while b != 0 {
        let t = a % b;
        a = b;
        b = t;
    }
    a
}

/// Exact Rust port of `torchaudio.functional.resample(sinc_interp_hann)` from `dsp.py`.
pub fn resample_sinc_hann(y: &[f32], orig_freq: u32, new_freq: u32) -> Vec<f32> {
    if orig_freq == new_freq || y.is_empty() {
        return y.to_vec();
    }
    let lowpass_filter_width = 6.0f64;
    let rolloff = 0.99f64;
    let g = gcd_usize(orig_freq as usize, new_freq as usize);
    let orig = (orig_freq as usize) / g;
    let new = (new_freq as usize) / g;
    let base_freq = (orig.min(new) as f64) * rolloff;
    let width = (lowpass_filter_width * (orig as f64) / base_freq).ceil() as usize;

    let k_len = 2 * width + orig;
    let mut kernels = vec![0.0f32; new * k_len];
    let scale = (base_freq / (orig as f64)) as f32;
    for j in 0..new {
        let j_off = -(j as f64) / (new as f64);
        for m in 0..k_len {
            let idx = (m as isize - width as isize) as f64 / (orig as f64);
            let mut t = (j_off + idx) * base_freq;
            t = t.clamp(-lowpass_filter_width, lowpass_filter_width);
            let win = (t * PI / lowpass_filter_width / 2.0).cos().powi(2);
            let tp = t * PI;
            let sinc = if tp.abs() < 1e-12 { 1.0 } else { tp.sin() / tp };
            kernels[j * k_len + m] = (sinc * win) as f32 * scale;
        }
    }

    let mut yp = vec![0.0f32; width + y.len() + width + orig];
    yp[width..width + y.len()].copy_from_slice(y);
    let n_pos = (yp.len() - k_len) / orig + 1;
    let target_len = (new * y.len() + orig - 1) / orig;
    let mut out = Vec::with_capacity(n_pos * new);

    for p in 0..n_pos {
        let frame = &yp[p * orig..p * orig + k_len];
        for j in 0..new {
            let kern = &kernels[j * k_len..(j + 1) * k_len];
            let mut acc = 0.0f32;
            for m in 0..k_len {
                acc += frame[m] * kern[m];
            }
            out.push(acc);
        }
    }
    out.truncate(target_len);
    out
}

/// Iterative in-place Radix-2 Cooley-Tukey FFT (`n` must be a power of 2).
fn fft_radix2_inplace(re: &mut [f64], im: &mut [f64]) {
    let n = re.len();
    debug_assert!(n.is_power_of_two() && im.len() == n);
    // Bit-reversal permutation
    let mut j = 0usize;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2usize;
    while len <= n {
        let ang = -2.0 * PI / (len as f64);
        let wlen_re = ang.cos();
        let wlen_im = ang.sin();
        let half = len >> 1;
        for i in (0..n).step_by(len) {
            let mut w_re = 1.0f64;
            let mut w_im = 0.0f64;
            for k in 0..half {
                let u_re = re[i + k];
                let u_im = im[i + k];
                let v_re = re[i + k + half] * w_re - im[i + k + half] * w_im;
                let v_im = re[i + k + half] * w_im + im[i + k + half] * w_re;
                re[i + k] = u_re + v_re;
                im[i + k] = u_im + v_im;
                re[i + k + half] = u_re - v_re;
                im[i + k + half] = u_im - v_im;
                let next_re = w_re * wlen_re - w_im * wlen_im;
                w_im = w_re * wlen_im + w_im * wlen_re;
                w_re = next_re;
            }
        }
        len <<= 1;
    }
}

/// Librosa Slaney Mel scale (`htk=False`, `norm='slaney'`) matching `dsp.py::_mel_basis`.
fn build_slaney_mel_basis(sr: u32, n_fft: usize, n_mels: usize, fmin: f64, fmax: f64) -> Vec<f32> {
    let n_freqs = n_fft / 2 + 1;
    let hz_to_mel = |f: f64| -> f64 {
        let f_sp = 200.0 / 3.0;
        let min_log_hz = 1000.0;
        let min_log_mel = min_log_hz / f_sp;
        let logstep = (6.4f64).ln() / 27.0;
        if f >= min_log_hz {
            min_log_mel + (f / min_log_hz).ln() / logstep
        } else {
            f / f_sp
        }
    };
    let mel_to_hz = |m: f64| -> f64 {
        let f_sp = 200.0 / 3.0;
        let min_log_hz = 1000.0;
        let min_log_mel = min_log_hz / f_sp;
        let logstep = (6.4f64).ln() / 27.0;
        if m >= min_log_mel {
            min_log_hz * (logstep * (m - min_log_mel)).exp()
        } else {
            f_sp * m
        }
    };

    let mel_min = hz_to_mel(fmin);
    let mel_max = hz_to_mel(fmax);
    let mel_pts: Vec<f64> = (0..=n_mels + 1)
        .map(|i| mel_min + (mel_max - mel_min) * (i as f64) / ((n_mels + 1) as f64))
        .map(mel_to_hz)
        .collect();
    let fft_freqs: Vec<f64> = (0..n_freqs)
        .map(|k| (sr as f64) * (k as f64) / (n_fft as f64))
        .collect();

    let mut basis = vec![0.0f32; n_mels * n_freqs];
    for m in 0..n_mels {
        let f_left = mel_pts[m];
        let f_center = mel_pts[m + 1];
        let f_right = mel_pts[m + 2];
        let enorm = 2.0 / (f_right - f_left);
        for k in 0..n_freqs {
            let f = fft_freqs[k];
            let lower = (f - f_left) / (f_center - f_left);
            let upper = (f_right - f) / (f_right - f_center);
            let w = lower.min(upper).max(0.0) * enorm;
            basis[m * n_freqs + k] = w as f32;
        }
    }
    basis
}

/// Port of `dsp.py::mel_spectrogram`: `n_fft=1024, win=1024, hop=256, n_mels=80, sr=22050`.
/// Returns `(data [80 * n_frames] row-major [80, T], n_frames)`.
pub fn mel_spectrogram_22k(audio_22k: &[f32]) -> (Vec<f32>, usize) {
    let n_fft = 1024usize;
    let hop = 256usize;
    let n_mels = 80usize;
    let pad = (n_fft - hop) / 2; // 384

    // Reflect padding matching numpy.pad(y, (pad, pad), mode='reflect')
    let n = audio_22k.len();
    let mut padded = Vec::with_capacity(n + 2 * pad);
    for i in (1..=pad).rev() {
        let idx = if n > 1 { i.min(n - 1) } else { 0 };
        padded.push(audio_22k[idx]);
    }
    padded.extend_from_slice(audio_22k);
    for i in 1..=pad {
        let idx = if n > 1 { n - 1 - i.min(n - 1) } else { 0 };
        padded.push(audio_22k[idx]);
    }

    let n_frames = if padded.len() >= n_fft {
        1 + (padded.len() - n_fft) / hop
    } else {
        0
    };
    let hann: Vec<f64> = (0..n_fft)
        .map(|i| 0.5 - 0.5 * (2.0 * PI * (i as f64) / (n_fft as f64)).cos())
        .collect();
    let basis = build_slaney_mel_basis(INDEXTTS25_SAMPLE_RATE, n_fft, n_mels, 0.0, 11_025.0);
    let n_freqs = n_fft / 2 + 1;

    let mut mel_out = vec![0.0f32; n_mels * n_frames];
    let mut re = vec![0.0f64; n_fft];
    let mut im = vec![0.0f64; n_fft];
    let mut mag = vec![0.0f32; n_freqs];

    for t in 0..n_frames {
        let start = t * hop;
        for i in 0..n_fft {
            re[i] = (padded[start + i] as f64) * hann[i];
            im[i] = 0.0;
        }
        fft_radix2_inplace(&mut re, &mut im);
        for k in 0..n_freqs {
            mag[k] = (re[k] * re[k] + im[k] * im[k] + 1e-9).sqrt() as f32;
        }
        for m in 0..n_mels {
            let row = &basis[m * n_freqs..(m + 1) * n_freqs];
            let mut acc = 0.0f32;
            for k in 0..n_freqs {
                acc += row[k] * mag[k];
            }
            mel_out[m * n_frames + t] = acc.max(1e-5).ln();
        }
    }
    (mel_out, n_frames)
}

/// Kaldi triangular mel filterbank in Kaldi mel space (`1127 * ln(1 + f / 700)`).
fn build_kaldi_mel_basis(sr: u32, n_fft: usize, n_mels: usize, low_freq: f64, high_freq: f64) -> Vec<f32> {
    let n_freqs = n_fft / 2 + 1;
    let hi = if high_freq <= 0.0 {
        (sr as f64) * 0.5 + high_freq
    } else {
        high_freq
    };
    let mel = |f: f64| 1127.0 * (1.0 + f / 700.0).ln();
    let mel_low = mel(low_freq);
    let mel_high = mel(hi);
    let mel_delta = (mel_high - mel_low) / ((n_mels + 1) as f64);
    let fft_bin_width = (sr as f64) / (n_fft as f64);

    let mut basis = vec![0.0f32; n_mels * n_freqs];
    for m in 0..n_mels {
        let left_mel = mel_low + (m as f64) * mel_delta;
        let center_mel = mel_low + ((m + 1) as f64) * mel_delta;
        let right_mel = mel_low + ((m + 2) as f64) * mel_delta;
        for k in 0..n_freqs {
            let bin_mel = mel(fft_bin_width * (k as f64));
            let up = (bin_mel - left_mel) / (center_mel - left_mel);
            let down = (right_mel - bin_mel) / (right_mel - center_mel);
            basis[m * n_freqs + k] = up.min(down).max(0.0) as f32;
        }
    }
    basis
}

/// Exact Kaldi 80-bin log-fbank @ 16 kHz (`25ms` povey window, `10ms` shift, `preemph=0.97`,
/// `remove_dc_offset=true`, `low_freq=20`, `high_freq=8000`, `snip_edges=true`).
/// Returns `(data [n_frames * 80] row-major [T, 80], n_frames)`.
pub fn kaldi_fbank_16k(audio_16k: &[f32], scale: f32) -> (Vec<f32>, usize) {
    let frame_len = 400usize; // 25ms @ 16kHz
    let frame_shift = 160usize; // 10ms @ 16kHz
    let n_fft = 512usize;
    let n_mels = 80usize;
    let n_freqs = n_fft / 2 + 1;

    if audio_16k.len() < frame_len {
        return (Vec::new(), 0);
    }
    let n_frames = 1 + (audio_16k.len() - frame_len) / frame_shift;

    // Povey window: (0.5 - 0.5 * cos(2*pi*i/(N-1)))^0.85
    let povey: Vec<f64> = (0..frame_len)
        .map(|i| (0.5 - 0.5 * (2.0 * PI * (i as f64) / ((frame_len - 1) as f64)).cos()).powf(0.85))
        .collect();
    let basis = build_kaldi_mel_basis(INDEXTTS25_FEATURE_SAMPLE_RATE, n_fft, n_mels, 20.0, 0.0);

    let mut out = vec![0.0f32; n_frames * n_mels];
    let mut frame = vec![0.0f64; frame_len];
    let mut re = vec![0.0f64; n_fft];
    let mut im = vec![0.0f64; n_fft];
    let mut power = vec![0.0f32; n_freqs];

    for t in 0..n_frames {
        let start = t * frame_shift;
        let mut mean = 0.0f64;
        for i in 0..frame_len {
            let v = (audio_16k[start + i] * scale) as f64;
            frame[i] = v;
            mean += v;
        }
        mean /= frame_len as f64;
        for v in &mut frame {
            *v -= mean;
        }
        // Pre-emphasis (0.97) in reverse order so frame[i-1] is unmodified
        for i in (1..frame_len).rev() {
            frame[i] -= 0.97 * frame[i - 1];
        }
        frame[0] -= 0.97 * frame[0];

        for i in 0..frame_len {
            re[i] = frame[i] * povey[i];
            im[i] = 0.0;
        }
        for i in frame_len..n_fft {
            re[i] = 0.0;
            im[i] = 0.0;
        }
        fft_radix2_inplace(&mut re, &mut im);
        for k in 0..n_freqs {
            power[k] = (re[k] * re[k] + im[k] * im[k]) as f32;
        }
        for m in 0..n_mels {
            let row = &basis[m * n_freqs..(m + 1) * n_freqs];
            let mut acc = 0.0f32;
            for k in 0..n_freqs {
                acc += row[k] * power[k];
            }
            out[t * n_mels + m] = acc.max(f32::EPSILON).ln();
        }
    }
    (out, n_frames)
}

/// CAM++ input feature: unscaled 16 kHz Kaldi fbank with per-bin utterance mean subtraction.
pub fn extract_campplus_fbank(audio_16k: &[f32]) -> (Vec<f32>, usize) {
    let (mut feat, n_frames) = kaldi_fbank_16k(audio_16k, 1.0);
    if n_frames == 0 {
        return (feat, 0);
    }
    for m in 0..80 {
        let mut sum = 0.0f64;
        for t in 0..n_frames {
            sum += feat[t * 80 + m] as f64;
        }
        let mean = (sum / (n_frames as f64)) as f32;
        for t in 0..n_frames {
            feat[t * 80 + m] -= mean;
        }
    }
    (feat, n_frames)
}

/// `SeamlessM4TFeatureExtractor` (`w2v-bert-2.0`) pure-Rust implementation:
/// 16 kHz waveform * 32768.0 -> 80-bin Kaldi log-fbank -> per-mel-bin zero-mean unit-var ->
/// stride=2 frame stacking `[1, T/2, 160]`.
pub fn extract_w2v_bert_features(audio_16k: &[f32]) -> (Vec<f32>, Vec<i64>, usize) {
    let (mut fbank, n_frames) = kaldi_fbank_16k(audio_16k, 32_768.0);
    if n_frames < 2 {
        return (Vec::new(), Vec::new(), 0);
    }
    // Zero-mean unit-variance per mel bin (unbiased ddof=1 matching SeamlessM4TFeatureExtractor)
    let denom = ((n_frames - 1).max(1)) as f64;
    for m in 0..80 {
        let mut sum = 0.0f64;
        for t in 0..n_frames {
            sum += fbank[t * 80 + m] as f64;
        }
        let mean = sum / (n_frames as f64);
        let mut var_sum = 0.0f64;
        for t in 0..n_frames {
            let d = (fbank[t * 80 + m] as f64) - mean;
            var_sum += d * d;
        }
        let inv_std = 1.0 / (var_sum / denom + 1e-7).sqrt();
        for t in 0..n_frames {
            fbank[t * 80 + m] = (((fbank[t * 80 + m] as f64) - mean) * inv_std) as f32;
        }
    }
    let out_frames = n_frames / 2;
    let mut stacked = vec![0.0f32; out_frames * 160];
    for t in 0..out_frames {
        let dst = &mut stacked[t * 160..(t + 1) * 160];
        dst[..80].copy_from_slice(&fbank[(2 * t) * 80..(2 * t + 1) * 80]);
        dst[80..160].copy_from_slice(&fbank[(2 * t + 1) * 80..(2 * t + 2) * 80]);
    }
    let attention_mask = vec![1i64; out_frames];
    (stacked, attention_mask, out_frames)
}

// ============================================================================
// PRNG + GPT Sampling Helpers
// ============================================================================

struct XorShift64 {
    state: u64,
}

impl XorShift64 {
    fn new(seed: u64) -> Self {
        Self {
            state: if seed == 0 {
                0x9e37_79b9_7f4a_7c15
            } else {
                seed
            },
        }
    }

    fn next_u64(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.state = x;
        x.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn next_f64(&mut self) -> f64 {
        ((self.next_u64() >> 11) as f64) * (1.0 / ((1u64 << 53) as f64))
    }

    fn next_standard_normal(&mut self) -> f32 {
        let u1 = self.next_f64().max(1e-12);
        let u2 = self.next_f64();
        ((-2.0 * u1.ln()).sqrt() * (2.0 * PI * u2).cos()) as f32
    }
}

fn apply_repetition_penalty(logits: &mut [f32], seen: &HashSet<i64>, penalty: f32) {
    if (penalty - 1.0).abs() < 1e-6 || seen.is_empty() {
        return;
    }
    for &tid in seen {
        let idx = tid as usize;
        if let Some(v) = logits.get_mut(idx) {
            if *v < 0.0 {
                *v *= penalty;
            } else {
                *v /= penalty;
            }
        }
    }
}

fn sample_gpt_token(
    logits: &[f32],
    greedy: bool,
    temperature: f32,
    top_k: usize,
    top_p: f32,
    rng: &mut XorShift64,
) -> i64 {
    if greedy {
        let mut best_idx = 0usize;
        let mut best_val = f32::NEG_INFINITY;
        for (i, &v) in logits.iter().enumerate() {
            if v > best_val {
                best_val = v;
                best_idx = i;
            }
        }
        return best_idx as i64;
    }

    let inv_t = 1.0 / (temperature.max(1e-6) as f64);
    let mut pairs: Vec<(usize, f64)> = logits
        .iter()
        .enumerate()
        .map(|(i, &v)| (i, (v as f64) * inv_t))
        .collect();

    if top_k > 0 && top_k < pairs.len() {
        pairs.select_nth_unstable_by(top_k, |a, b| b.1.total_cmp(&a.1));
        pairs.truncate(top_k);
    }
    pairs.sort_by(|a, b| b.1.total_cmp(&a.1));

    let max_l = pairs.first().map(|p| p.1).unwrap_or(0.0);
    let mut probs: Vec<(usize, f64)> = pairs
        .into_iter()
        .map(|(i, l)| (i, (l - max_l).exp()))
        .collect();
    let sum: f64 = probs.iter().map(|p| p.1).sum();
    if sum <= 0.0 || !sum.is_finite() {
        return probs.first().map(|p| p.0 as i64).unwrap_or(INDEXTTS25_STOP_MEL_TOKEN);
    }
    for p in &mut probs {
        p.1 /= sum;
    }

    if top_p > 0.0 && top_p < 1.0 {
        let mut cum = 0.0f64;
        let mut keep = 0usize;
        for (idx, &(_, p)) in probs.iter().enumerate() {
            cum += p;
            keep = idx + 1;
            if cum >= top_p as f64 {
                break;
            }
        }
        probs.truncate(keep.max(1));
        let new_sum: f64 = probs.iter().map(|p| p.1).sum();
        if new_sum > 0.0 {
            for p in &mut probs {
                p.1 /= new_sum;
            }
        }
    }

    let u = rng.next_f64();
    let mut acc = 0.0f64;
    for &(idx, p) in &probs {
        acc += p;
        if u <= acc {
            return idx as i64;
        }
    }
    probs.last().map(|p| p.0 as i64).unwrap_or(INDEXTTS25_STOP_MEL_TOKEN)
}

// ============================================================================
// Engine Request / Output / Cached Speaker Context
// ============================================================================

#[derive(Debug, Clone)]
pub struct IndexTts25Request {
    pub text: String,
    pub lang: String,
    pub ref_audio_path: PathBuf,
    pub emo_audio_path: Option<PathBuf>,
    pub emo_vector: Option<[f32; 8]>,
    pub emo_alpha: f32,
    pub speed: f32,
    pub greedy: bool,
    pub seed: Option<u64>,
    pub top_k: usize,
    pub top_p: f32,
    pub temperature: f32,
    pub repetition_penalty: f32,
    pub max_mel_tokens: usize,
    pub n_timesteps: usize,
    pub cfg_rate: f32,
}

impl IndexTts25Request {
    pub fn new(text: impl Into<String>, ref_audio_path: PathBuf) -> Self {
        Self {
            text: text.into(),
            lang: "zh".into(),
            ref_audio_path,
            emo_audio_path: None,
            emo_vector: None,
            emo_alpha: 0.65,
            speed: 1.0,
            greedy: false,
            seed: None,
            top_k: 30,
            top_p: 0.8,
            temperature: 0.8,
            repetition_penalty: 10.0,
            max_mel_tokens: 1500,
            n_timesteps: resolve_default_cfm_steps(),
            cfg_rate: 0.7,
        }
    }
}

#[derive(Debug, Clone)]
pub struct IndexTts25SynthesisOutput {
    pub wav_bytes: Vec<u8>,
    pub sample_rate: u32,
    pub duration_ms: u32,
    pub rms: f32,
    pub execution_provider: String,
    pub prefill_ms: u32,
    pub gpt_step_ms: u32,
    pub cfm_ms: u32,
    pub bigvgan_ms: u32,
}

#[derive(Debug, Clone, Hash, PartialEq, Eq)]
struct RefCacheKey {
    canonical_path: PathBuf,
    mtime_secs: u64,
    file_len: u64,
}

impl RefCacheKey {
    fn from_path(path: &Path) -> Result<Self> {
        let canonical = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        let meta = std::fs::metadata(&canonical)?;
        let mtime_secs = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        Ok(Self {
            canonical_path: canonical,
            mtime_secs,
            file_len: meta.len(),
        })
    }
}

#[derive(Clone)]
struct CachedSpeakerContext {
    emovec: Vec<f32>,           // [1280]
    style: Vec<f32>,            // [192]
    spk_cond: Vec<f32>,         // [1280]
    prompt_condition: Vec<f32>, // [prompt_len * 512]
    prompt_len: usize,
    ref_mel: Vec<f32>,          // [80 * prompt_len]
}

struct SpeakerLruCache {
    order: VecDeque<RefCacheKey>,
    entries: HashMap<RefCacheKey, CachedSpeakerContext>,
}

impl SpeakerLruCache {
    fn new() -> Self {
        Self {
            order: VecDeque::new(),
            entries: HashMap::new(),
        }
    }

    fn get(&mut self, key: &RefCacheKey) -> Option<CachedSpeakerContext> {
        if let Some(ctx) = self.entries.get(key).cloned() {
            if let Some(pos) = self.order.iter().position(|k| k == key) {
                self.order.remove(pos);
            }
            self.order.push_back(key.clone());
            Some(ctx)
        } else {
            None
        }
    }

    fn insert(&mut self, key: RefCacheKey, ctx: CachedSpeakerContext) {
        if let Some(pos) = self.order.iter().position(|k| k == &key) {
            self.order.remove(pos);
        }
        self.entries.insert(key.clone(), ctx);
        self.order.push_back(key);
        while self.order.len() > SPEAKER_CACHE_CAPACITY {
            if let Some(evict) = self.order.pop_front() {
                self.entries.remove(&evict);
            }
        }
    }
}

struct StaticAssets {
    paths: IndexTts25BundlePaths,
    tokenizer: IndexTts25Tokenizer,
    spk_proj: SpeakerProjection,
    emo_matrix: IndexTts25EmotionMatrix,
}

#[cfg(feature = "ort-runtime")]
struct WarmSynthSessions {
    gpt_prefill: ort::session::Session,
    gpt_step: ort::session::Session,
    codec_decode: ort::session::Session,
    length_regulator: ort::session::Session,
    cfm_estimator: ort::session::Session,
    bigvgan: ort::session::Session,
    provider: &'static str,
}

struct EngineInner {
    assets: Option<StaticAssets>,
    speaker_cache: SpeakerLruCache,
    #[cfg(feature = "ort-runtime")]
    warm: Option<WarmSynthSessions>,
    watchdog_running: bool,
}

fn unix_now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Thread-safe, lazy-loading, VRAM-hygienic `IndexTTS-2.5` CUDA ORT engine.
pub struct IndexTts25Engine {
    project_root: PathBuf,
    custom_dir: Option<PathBuf>,
    idle_unload_secs: u64,
    last_used_secs: AtomicU64,
    inner: Mutex<EngineInner>,
}

impl IndexTts25Engine {
    pub fn new(project_root: PathBuf, custom_dir: Option<PathBuf>) -> Self {
        Self::with_idle_timeout(project_root, custom_dir, INDEXTTS25_DEFAULT_IDLE_UNLOAD_SECS)
    }

    pub fn with_idle_timeout(
        project_root: PathBuf,
        custom_dir: Option<PathBuf>,
        idle_unload_secs: u64,
    ) -> Self {
        Self {
            project_root,
            custom_dir,
            idle_unload_secs,
            last_used_secs: AtomicU64::new(0),
            inner: Mutex::new(EngineInner {
                assets: None,
                speaker_cache: SpeakerLruCache::new(),
                #[cfg(feature = "ort-runtime")]
                warm: None,
                watchdog_running: false,
            }),
        }
    }

    pub fn bundle_status(&self) -> IndexTts25BundleStatus {
        discover_indextts25_bundle(&self.project_root, self.custom_dir.as_deref())
    }

    pub fn is_loaded(&self) -> bool {
        #[cfg(feature = "ort-runtime")]
        {
            self.inner
                .lock()
                .map(|g| g.warm.is_some())
                .unwrap_or(false)
        }
        #[cfg(not(feature = "ort-runtime"))]
        {
            false
        }
    }

    /// Immediately drop all resident GPU ORT sessions and reclaim VRAM.
    /// Keeps the compact (~2 MB) CPU-RAM speaker cache & tokenizer so re-warming skips Stage 1.
    pub fn unload(&self) -> bool {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        #[cfg(feature = "ort-runtime")]
        let was_loaded = guard.warm.take().is_some();
        #[cfg(not(feature = "ort-runtime"))]
        let was_loaded = false;
        drop(guard);
        if was_loaded {
            trim_working_set_best_effort();
        }
        was_loaded
    }

    /// Start the lightweight 180s idle-unload watchdog if not already running.
    pub fn ensure_idle_watchdog(self: &Arc<Self>) {
        if self.idle_unload_secs == 0 {
            return;
        }
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if guard.watchdog_running {
            return;
        }
        guard.watchdog_running = true;
        drop(guard);

        let weak: Weak<Self> = Arc::downgrade(self);
        let timeout = self.idle_unload_secs;
        let _ = std::thread::Builder::new()
            .name("elaina-indextts25-idle".into())
            .spawn(move || loop {
                std::thread::sleep(Duration::from_secs(15));
                let Some(engine) = weak.upgrade() else {
                    break;
                };
                if !engine.is_loaded() {
                    let mut g = engine.inner.lock().unwrap_or_else(|e| e.into_inner());
                    if !engine.is_loaded_locked(&g) {
                        g.watchdog_running = false;
                        break;
                    }
                }
                let last = engine.last_used_secs.load(Ordering::Relaxed);
                if last > 0 && unix_now_secs().saturating_sub(last) >= timeout {
                    let mut g = engine.inner.lock().unwrap_or_else(|e| e.into_inner());
                    let last_now = engine.last_used_secs.load(Ordering::Relaxed);
                    if unix_now_secs().saturating_sub(last_now) >= timeout {
                        #[cfg(feature = "ort-runtime")]
                        {
                            g.warm = None;
                        }
                        g.watchdog_running = false;
                        drop(g);
                        trim_working_set_best_effort();
                        break;
                    }
                }
            });
    }

    fn is_loaded_locked(&self, inner: &EngineInner) -> bool {
        #[cfg(feature = "ort-runtime")]
        {
            inner.warm.is_some()
        }
        #[cfg(not(feature = "ort-runtime"))]
        {
            let _ = inner;
            false
        }
    }

    fn ensure_static_assets<'a>(&self, inner: &'a mut EngineInner) -> Result<&'a StaticAssets> {
        if inner.assets.is_none() {
            let status = self.bundle_status();
            let paths = status.paths.ok_or_else(|| {
                NativeTtsError::BundleUnavailable(format!(
                    "IndexTTS-2.5 bundle missing under {:?} (missing: {})",
                    status.searched_dirs,
                    status.missing_files.join(", ")
                ))
            })?;
            let tokenizer = IndexTts25Tokenizer::load(&paths.tiktoken_vocab)?;
            let spk_proj = SpeakerProjection::load(&paths.spk_proj_npz)?;
            let emo_matrix = IndexTts25EmotionMatrix::load(&paths.emo_matrix_npz)?;
            inner.assets = Some(StaticAssets {
                paths,
                tokenizer,
                spk_proj,
                emo_matrix,
            });
        }
        Ok(inner.assets.as_ref().expect("static assets initialized"))
    }

    #[cfg(feature = "ort-runtime")]
    fn build_session(path: &Path, dynamic_kv: bool) -> Result<(ort::session::Session, &'static str)> {
        use ort::execution_providers::{
            cuda::ConvAlgorithmSearch, ArenaExtendStrategy, CUDAExecutionProvider,
        };
        use ort::session::builder::GraphOptimizationLevel;
        use ort::session::Session;

        // CRITICAL (empirically verified on 8 GB RTX 4070 Laptop):
        // - `gpt_step` MUST use `NextPowerOfTwo` + `with_memory_pattern(false)` so growing KV-cache
        //   shapes reuse power-of-two BFC chunks instead of fragmenting (+1.5 GB & +1.8s slower under
        //   `SameAsRequested`).
        // - Static-shape models (`gpt_prefill`, `cfm_estimator`, `bigvgan`, `semantic_model`, etc.)
        //   use `SameAsRequested` + `with_conv_max_workspace(false)` so total warm VRAM stays ~4.4 GB
        //   (<= 4.8 GB) without triggering Windows WDDM shared-memory paging.
        let arena_strategy = if dynamic_kv {
            ArenaExtendStrategy::NextPowerOfTwo
        } else {
            ArenaExtendStrategy::SameAsRequested
        };
        let cuda_attempt = Session::builder()
            .and_then(|b| b.with_optimization_level(GraphOptimizationLevel::Level3))
            .and_then(|b| b.with_memory_pattern(false))
            .and_then(|b| b.with_intra_threads(4))
            .and_then(|b| b.with_inter_threads(1))
            .and_then(|b| {
                b.with_execution_providers([CUDAExecutionProvider::default()
                    .with_conv_algorithm_search(ConvAlgorithmSearch::Heuristic)
                    .with_conv_max_workspace(false)
                    .with_arena_extend_strategy(arena_strategy)
                    .build()
                    .error_on_failure()])
            })
            .and_then(|b| b.commit_from_file(path));

        match cuda_attempt {
            Ok(sess) => Ok((sess, "cuda")),
            Err(cuda_err) => {
                eprintln!(
                    "[elaina-tts-native/indextts25] CUDA EP unavailable for {} ({cuda_err}), falling back to CPU EP",
                    path.display()
                );
                let cpu_sess = Session::builder()
                    .and_then(|b| b.with_optimization_level(GraphOptimizationLevel::Level3))
                    .and_then(|b| b.with_memory_pattern(false))
                    .and_then(|b| b.with_intra_threads(4))
                    .and_then(|b| b.with_inter_threads(1))
                    .and_then(|b| b.commit_from_file(path))
                    .map_err(|e| {
                        NativeTtsError::Backend(format!(
                            "Failed loading CPU ONNX session {}: {e}",
                            path.display()
                        ))
                    })?;
                Ok((cpu_sess, "cpu"))
            }
        }
    }

    #[cfg(feature = "ort-runtime")]
    fn encode_speaker_stage1(
        paths: &IndexTts25BundlePaths,
        spk_proj: &SpeakerProjection,
        ref_audio_path: &Path,
    ) -> Result<CachedSpeakerContext> {
        use ort::value::Tensor;

        let (raw_mono, raw_sr) = read_wav_mono_f32(ref_audio_path)?;
        let mut audio_22k = resample_sinc_hann(&raw_mono, raw_sr, INDEXTTS25_SAMPLE_RATE);
        let max_22k = INDEXTTS25_MAX_REF_SECONDS * (INDEXTTS25_SAMPLE_RATE as usize);
        if audio_22k.len() > max_22k {
            audio_22k.truncate(max_22k);
        }
        let mut audio_16k =
            resample_sinc_hann(&audio_22k, INDEXTTS25_SAMPLE_RATE, INDEXTTS25_FEATURE_SAMPLE_RATE);
        let max_16k = INDEXTTS25_MAX_REF_SECONDS * (INDEXTTS25_FEATURE_SAMPLE_RATE as usize);
        if audio_16k.len() > max_16k {
            audio_16k.truncate(max_16k);
        }

        let (ref_mel, prompt_len) = mel_spectrogram_22k(&audio_22k);
        let (fbank, fbank_frames) = extract_campplus_fbank(&audio_16k);
        let (w2v_feat, w2v_mask, w2v_frames) = extract_w2v_bert_features(&audio_16k);
        if prompt_len == 0 || fbank_frames == 0 || w2v_frames == 0 {
            return Err(NativeTtsError::Backend(format!(
                "Reference audio too short for IndexTTS-2.5 feature extraction: {}",
                ref_audio_path.display()
            )));
        }

        // Run Stage 1 sessions one-by-one or grouped, then DROP ALL immediately before returning
        // so VRAM drops back from ~3.3 GB -> ~0.13 GB!
        let (mut s_sem, _) = Self::build_session(&paths.semantic_model_onnx, false)?;
        let sem_in = Tensor::from_array(([1usize, w2v_frames, 160usize], w2v_feat))
            .map_err(|e| NativeTtsError::Backend(format!("w2v input tensor: {e}")))?;
        let sem_mask = Tensor::from_array(([1usize, w2v_frames], w2v_mask))
            .map_err(|e| NativeTtsError::Backend(format!("w2v mask tensor: {e}")))?;
        let sem_outs = s_sem
            .run(ort::inputs![
                "input_features" => sem_in,
                "attention_mask" => sem_mask,
            ])
            .map_err(|e| NativeTtsError::Backend(format!("semantic_model run failed: {e}")))?;
        let (sem_frames, spk_cond_emb) = if let Ok((sh, sl)) = sem_outs[0].try_extract_tensor::<f32>() {
            (sh[1] as usize, sl.to_vec())
        } else {
            let (sh, sl) = sem_outs[0]
                .try_extract_tensor::<half::f16>()
                .map_err(|e| NativeTtsError::Backend(format!("semantic_model extract: {e}")))?;
            (sh[1] as usize, sl.iter().map(|v| v.to_f32()).collect())
        };
        drop(sem_outs);
        drop(s_sem);

        let (mut s_emo, _) = Self::build_session(&paths.emo_vec_onnx, false)?;
        let emo_in = Tensor::from_array(([1usize, sem_frames, 1024usize], spk_cond_emb.clone()))
            .map_err(|e| NativeTtsError::Backend(format!("emo_vec input tensor: {e}")))?;
        let ilens = Tensor::from_array(([1usize], vec![sem_frames as i64]))
            .map_err(|e| NativeTtsError::Backend(format!("emo_vec ilens tensor: {e}")))?;
        let emo_outs = s_emo
            .run(ort::inputs!["feat" => emo_in, "ilens" => ilens])
            .map_err(|e| NativeTtsError::Backend(format!("emo_vec run failed: {e}")))?;
        let (_emo_shape, emo_slice) = emo_outs[0]
            .try_extract_tensor::<f32>()
            .map_err(|e| NativeTtsError::Backend(format!("emo_vec extract: {e}")))?;
        let emovec = emo_slice.to_vec();
        drop(emo_outs);
        drop(s_emo);

        let (mut s_cam, _) = Self::build_session(&paths.campplus_onnx, false)?;
        let fb_in = Tensor::from_array(([1usize, fbank_frames, 80usize], fbank))
            .map_err(|e| NativeTtsError::Backend(format!("campplus fbank tensor: {e}")))?;
        let cam_outs = s_cam
            .run(ort::inputs!["fbank" => fb_in])
            .map_err(|e| NativeTtsError::Backend(format!("campplus run failed: {e}")))?;
        let (_cam_shape, cam_slice) = cam_outs[0]
            .try_extract_tensor::<f32>()
            .map_err(|e| NativeTtsError::Backend(format!("campplus extract: {e}")))?;
        let style = cam_slice.to_vec();
        drop(cam_outs);
        drop(s_cam);

        let spk_cond = spk_proj.project(&style);

        let (mut s_reg, _) = Self::build_session(&paths.length_regulator_onnx, false)?;
        let reg_x = Tensor::from_array(([1usize, sem_frames, 1024usize], spk_cond_emb))
            .map_err(|e| NativeTtsError::Backend(format!("regulator prompt x tensor: {e}")))?;
        let reg_tpl = Tensor::from_array(([1usize, prompt_len, 1usize], vec![0.0f32; prompt_len]))
            .map_err(|e| NativeTtsError::Backend(format!("regulator prompt template: {e}")))?;
        let reg_outs = s_reg
            .run(ort::inputs!["x" => reg_x, "template" => reg_tpl])
            .map_err(|e| NativeTtsError::Backend(format!("length_regulator prompt run: {e}")))?;
        let (_reg_shape, reg_slice) = reg_outs[0]
            .try_extract_tensor::<f32>()
            .map_err(|e| NativeTtsError::Backend(format!("length_regulator prompt extract: {e}")))?;
        let prompt_condition = reg_slice.to_vec();
        drop(reg_outs);
        drop(s_reg);

        Ok(CachedSpeakerContext {
            emovec,
            style,
            spk_cond,
            prompt_condition,
            prompt_len,
            ref_mel,
        })
    }

    #[cfg(feature = "ort-runtime")]
    fn ensure_warm_sessions<'a>(
        inner: &'a mut EngineInner,
    ) -> Result<&'a mut WarmSynthSessions> {
        if inner.warm.is_none() {
            let paths = &inner
                .assets
                .as_ref()
                .ok_or_else(|| NativeTtsError::Backend("IndexTTS-2.5 assets not loaded".into()))?
                .paths;
            let (gpt_prefill, _) = Self::build_session(&paths.gpt_prefill_onnx, false)?;
            let (gpt_step, ep_step) = Self::build_session(&paths.gpt_step_onnx, true)?;
            let (codec_decode, _) = Self::build_session(&paths.semantic_codec_decode_onnx, false)?;
            let (length_regulator, _) = Self::build_session(&paths.length_regulator_onnx, false)?;
            let (cfm_estimator, _) = Self::build_session(&paths.cfm_estimator_onnx, false)?;
            let (bigvgan, _) = Self::build_session(&paths.bigvgan_onnx, false)?;
            inner.warm = Some(WarmSynthSessions {
                gpt_prefill,
                gpt_step,
                codec_decode,
                length_regulator,
                cfm_estimator,
                bigvgan,
                provider: ep_step,
            });
        }
        Ok(inner.warm.as_mut().expect("warm sessions initialized"))
    }

    /// Synthesize Chinese/English/Japanese RP dialogue with zero-shot voice cloning & 8-dim emotion steering.
    #[cfg(feature = "ort-runtime")]
    pub fn synthesize(
        self: &Arc<Self>,
        req: &IndexTts25Request,
        cancellation_flag: Option<Arc<AtomicBool>>,
    ) -> Result<IndexTts25SynthesisOutput> {
        use ort::value::Tensor;

        let is_cancelled = || {
            cancellation_flag
                .as_ref()
                .is_some_and(|f| f.load(Ordering::Relaxed))
        };
        if is_cancelled() {
            return Err(NativeTtsError::Cancelled);
        }

        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let ort_dir = {
            let assets = self.ensure_static_assets(&mut guard)?;
            assets.paths.ort_dylib_dir.clone()
        };
        crate::ort_backend::init_ort_shared(ort_dir.as_deref(), true)?;

        // 1. Resolve SpeakerContext (and optional separate emo_audio_path) via RAM LRU cache.
        let spk_key = RefCacheKey::from_path(&req.ref_audio_path)?;
        let spk_ctx = if let Some(cached) = guard.speaker_cache.get(&spk_key) {
            cached
        } else {
            // Drop warm Stage 2/3 sessions before Stage 1 so peak VRAM never overlaps (>4 GB).
            guard.warm = None;
            let (paths, spk_proj) = {
                let assets = guard.assets.as_ref().expect("assets");
                (assets.paths.clone(), assets.spk_proj.clone())
            };
            let ctx = Self::encode_speaker_stage1(&paths, &spk_proj, &req.ref_audio_path)?;
            guard.speaker_cache.insert(spk_key, ctx.clone());
            ctx
        };

        let emo_audio_emovec = if let Some(ref emo_path) = req.emo_audio_path {
            let emo_key = RefCacheKey::from_path(emo_path)?;
            if let Some(cached) = guard.speaker_cache.get(&emo_key) {
                Some(cached.emovec)
            } else {
                guard.warm = None;
                let (paths, spk_proj) = {
                    let assets = guard.assets.as_ref().expect("assets");
                    (assets.paths.clone(), assets.spk_proj.clone())
                };
                let ctx = Self::encode_speaker_stage1(&paths, &spk_proj, emo_path)?;
                let ev = ctx.emovec.clone();
                guard.speaker_cache.insert(emo_key, ctx);
                Some(ev)
            }
        } else {
            None
        };

        if is_cancelled() {
            return Err(NativeTtsError::Cancelled);
        }

        // 2. Compute effective emotion vector (`[1, 1280]`) and GPT `conds` (`[1, 3, 1280]`).
        let (segments, lang_id, conds) = {
            let assets = guard.assets.as_ref().expect("assets");
            let base_emovec = if let Some(ref emo_ev) = emo_audio_emovec {
                let alpha = req.emo_alpha.clamp(0.0, 1.0);
                let mut blended = vec![0.0f32; 1280];
                for i in 0..1280 {
                    blended[i] = spk_ctx.emovec[i] * (1.0 - alpha) + emo_ev[i] * alpha;
                }
                blended
            } else {
                spk_ctx.emovec.clone()
            };

            let effective_emovec = if let Some(ref emo_vec) = req.emo_vector {
                apply_emotion_vector(
                    &spk_ctx.style,
                    &base_emovec,
                    &assets.emo_matrix,
                    emo_vec,
                    req.emo_alpha,
                )
            } else {
                base_emovec
            };

            let mut conds = vec![0.0f32; 3 * 1280];
            for i in 0..1280 {
                conds[i] = spk_ctx.spk_cond[i] + effective_emovec[i];
            }

            let segments = assets.tokenizer.prepare(&req.text, &req.lang, 120);
            let lang_id = IndexTts25Tokenizer::lang_to_token(&req.lang);
            (segments, lang_id, conds)
        };

        if segments.is_empty() {
            return Err(NativeTtsError::Backend(
                "No speakable IndexTTS-2.5 tokens produced for input text".into(),
            ));
        }

        // 3. Warm Stage 2 (`gpt_prefill`, `gpt_step`) + Stage 3 (`codec`, `regulator`, `cfm`, `bigvgan`).
        // With `SameAsRequested` arena on non-KV models, total resident VRAM stays ~3.4-3.8 GB on 8 GB GPUs
        // and eliminates multi-second per-utterance `gpt_prefill` reload overhead!
        let warm = Self::ensure_warm_sessions(&mut guard)?;
        let ep_used = warm.provider.to_string();

        struct PrefillResult {
            logits: Vec<f32>,
            kv_values: Vec<ort::value::DynValue>,
        }
        let mut prefill_ms_total = 0u64;
        let mut gpt_step_ms_total = 0u64;
        let mut cfm_ms_total = 0u64;
        let mut bigvgan_ms_total = 0u64;

        let t_pf_start = std::time::Instant::now();
        let mut prefills = Vec::with_capacity(segments.len());
        for seg in &segments {
            if is_cancelled() {
                return Err(NativeTtsError::Cancelled);
            }
            let text_t = Tensor::from_array(([1usize, seg.len()], seg.clone()))
                .map_err(|e| NativeTtsError::Backend(format!("gpt_prefill text_ids: {e}")))?;
            let conds_t = Tensor::from_array(([1usize, 3usize, 1280usize], conds.clone()))
                .map_err(|e| NativeTtsError::Backend(format!("gpt_prefill conds: {e}")))?;
            let lang_t = Tensor::from_array(([1usize], vec![lang_id]))
                .map_err(|e| NativeTtsError::Backend(format!("gpt_prefill lang_id: {e}")))?;
            let outs = warm
                .gpt_prefill
                .run(ort::inputs![
                    "text_ids" => text_t,
                    "conds" => conds_t,
                    "lang_id" => lang_t,
                ])
                .map_err(|e| NativeTtsError::Backend(format!("gpt_prefill run failed: {e}")))?;

            let mut out_iter = outs.into_iter();
            let (_lg_name, lg_val) = out_iter
                .next()
                .ok_or_else(|| NativeTtsError::Backend("gpt_prefill returned no logits".into()))?;
            let (_lg_shape, lg_slice) = lg_val
                .try_extract_tensor::<f32>()
                .map_err(|e| NativeTtsError::Backend(format!("gpt_prefill logits: {e}")))?;
            let logits = lg_slice.to_vec();
            let kv_values: Vec<ort::value::DynValue> = out_iter.map(|(_, v)| v).collect();
            if kv_values.len() != INDEXTTS25_NUM_LAYERS * 2 {
                return Err(NativeTtsError::Backend(format!(
                    "gpt_prefill expected {} KV outputs, got {}",
                    INDEXTTS25_NUM_LAYERS * 2,
                    kv_values.len()
                )));
            }
            prefills.push(PrefillResult { logits, kv_values });
        }
        prefill_ms_total += t_pf_start.elapsed().as_millis() as u64;

        let seed = req.seed.unwrap_or_else(|| {
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos() as u64)
                .unwrap_or(42);
            now ^ 0x517c_c1b7_2722_0a95
        });
        let mut rng = XorShift64::new(seed);
        let speed = if req.speed.is_finite() {
            req.speed.clamp(0.6, 1.6)
        } else {
            1.0
        };
        let duration_factor = (1.0 / speed).clamp(0.625, 1.667);

        let mut all_pcm: Vec<f32> = Vec::new();
        let silence_gap = vec![0.0f32; (INDEXTTS25_SAMPLE_RATE as usize * 180) / 1000];

        // Pre-build static past_kv input names to avoid per-step heap allocations.
        let past_kv_names: Vec<String> = (0..INDEXTTS25_NUM_LAYERS)
            .flat_map(|i| [format!("past_kv_{i}_k"), format!("past_kv_{i}_v")])
            .collect();

        for (seg_idx, prefill) in prefills.into_iter().enumerate() {
            if is_cancelled() {
                return Err(NativeTtsError::Cancelled);
            }

            // 4a. Autoregressive GPT decode loop (`gpt_step`)
            let t_gpt_start = std::time::Instant::now();
            let mut seen: HashSet<i64> = HashSet::with_capacity(256);
            seen.insert(INDEXTTS25_STOP_TEXT_TOKEN);
            seen.insert(INDEXTTS25_START_MEL_TOKEN);

            let mut cur_logits = prefill.logits;
            let mut kv_values = prefill.kv_values;
            let mut codes: Vec<i64> = Vec::with_capacity(256);

            for step_i in 0..req.max_mel_tokens {
                if is_cancelled() {
                    return Err(NativeTtsError::Cancelled);
                }
                apply_repetition_penalty(&mut cur_logits, &seen, req.repetition_penalty);
                let tok = sample_gpt_token(
                    &cur_logits,
                    req.greedy,
                    req.temperature,
                    req.top_k,
                    req.top_p,
                    &mut rng,
                );
                if tok == INDEXTTS25_STOP_MEL_TOKEN {
                    break;
                }
                codes.push(tok);
                seen.insert(tok);

                let mut inputs: Vec<(std::borrow::Cow<'_, str>, ort::session::SessionInputValue<'_>)> =
                    Vec::with_capacity(2 + INDEXTTS25_NUM_LAYERS * 2);
                let tok_t = Tensor::from_array(([1usize, 1usize], vec![tok]))
                    .map_err(|e| NativeTtsError::Backend(format!("gpt_step token: {e}")))?;
                let pos_t = Tensor::from_array(([1usize], vec![(step_i + 2) as i64]))
                    .map_err(|e| NativeTtsError::Backend(format!("gpt_step pos_idx: {e}")))?;
                inputs.push((std::borrow::Cow::Borrowed("token"), tok_t.into()));
                inputs.push((std::borrow::Cow::Borrowed("pos_idx"), pos_t.into()));
                for (k_idx, kv_val) in kv_values.into_iter().enumerate() {
                    inputs.push((
                        std::borrow::Cow::Borrowed(past_kv_names[k_idx].as_str()),
                        kv_val.into(),
                    ));
                }

                let outs = warm
                    .gpt_step
                    .run(inputs)
                    .map_err(|e| NativeTtsError::Backend(format!("gpt_step run failed: {e}")))?;
                let mut out_iter = outs.into_iter();
                let (_lg_name, lg_val) = out_iter
                    .next()
                    .ok_or_else(|| NativeTtsError::Backend("gpt_step returned no logits".into()))?;
                let (_lg_sh, lg_sl) = lg_val
                    .try_extract_tensor::<f32>()
                    .map_err(|e| NativeTtsError::Backend(format!("gpt_step logits: {e}")))?;
                cur_logits = lg_sl.to_vec();
                kv_values = out_iter.map(|(_, v)| v).collect();
            }

            gpt_step_ms_total += t_gpt_start.elapsed().as_millis() as u64;
            if codes.is_empty() {
                continue;
            }

            // 4b. `semantic_codec_decode`: codes `[1, T]` -> `s_infer [1, T', 1024]`
            let codes_len = codes.len();
            let codes_t = Tensor::from_array(([1usize, codes_len], codes))
                .map_err(|e| NativeTtsError::Backend(format!("codec codes tensor: {e}")))?;
            let codec_outs = warm
                .codec_decode
                .run(ort::inputs!["codes" => codes_t])
                .map_err(|e| NativeTtsError::Backend(format!("semantic_codec_decode run: {e}")))?;
            let (s_shape, s_slice) = codec_outs[0]
                .try_extract_tensor::<f32>()
                .map_err(|e| NativeTtsError::Backend(format!("codec extract: {e}")))?;
            let s_len = s_shape[1] as usize;
            let s_infer = s_slice.to_vec();
            drop(codec_outs);

            // 4c. `length_regulator`: `s_infer` -> `cond [1, target_len, 512]`
            let target_len = ((s_len as f32) * 1.72 * duration_factor).max(1.0) as usize;
            let reg_x = Tensor::from_array(([1usize, s_len, 1024usize], s_infer))
                .map_err(|e| NativeTtsError::Backend(format!("regulator x tensor: {e}")))?;
            let reg_tpl = Tensor::from_array(([1usize, target_len, 1usize], vec![0.0f32; target_len]))
                .map_err(|e| NativeTtsError::Backend(format!("regulator template: {e}")))?;
            let reg_outs = warm
                .length_regulator
                .run(ort::inputs!["x" => reg_x, "template" => reg_tpl])
                .map_err(|e| NativeTtsError::Backend(format!("length_regulator run: {e}")))?;
            let (_c_shape, c_slice) = reg_outs[0]
                .try_extract_tensor::<f32>()
                .map_err(|e| NativeTtsError::Backend(format!("regulator extract: {e}")))?;

            let prompt_len = spk_ctx.prompt_len;
            let total_t = prompt_len + target_len;
            let mut cat_cond = Vec::with_capacity(total_t * 512);
            cat_cond.extend_from_slice(&spk_ctx.prompt_condition);
            cat_cond.extend_from_slice(c_slice);
            drop(reg_outs);

            // 4d. Euler `cfm_estimator` (CFG=0.7, batch=2 stacked `[cond, uncond]`)
            let t_cfm_start = std::time::Instant::now();
            let mut x = vec![0.0f32; 80 * total_t];
            for ch in 0..80 {
                for t in prompt_len..total_t {
                    x[ch * total_t + t] = rng.next_standard_normal();
                }
            }
            let mut prompt_x = vec![0.0f32; 80 * total_t];
            for ch in 0..80 {
                prompt_x[ch * total_t..ch * total_t + prompt_len]
                    .copy_from_slice(&spk_ctx.ref_mel[ch * prompt_len..(ch + 1) * prompt_len]);
            }

            let mut prompt_x_2 = vec![0.0f32; 2 * 80 * total_t];
            prompt_x_2[..80 * total_t].copy_from_slice(&prompt_x);

            let mut style_2 = vec![0.0f32; 2 * 192];
            style_2[..192].copy_from_slice(&spk_ctx.style);

            let mut cond_2 = vec![0.0f32; 2 * total_t * 512];
            cond_2[..total_t * 512].copy_from_slice(&cat_cond);

            let n_steps = req.n_timesteps.clamp(INDEXTTS25_MIN_CFM_STEPS, INDEXTTS25_MAX_CFM_STEPS);
            let cfg_rate = req.cfg_rate;
            let mut x_2 = vec![0.0f32; 2 * 80 * total_t];

            // Hoist constant conditioning tensors outside the Euler ODE loop (zero per-step clone).
            let px_t = Tensor::from_array(([2usize, 80usize, total_t], prompt_x_2))
                .map_err(|e| NativeTtsError::Backend(format!("cfm prompt_x: {e}")))?;
            let xl_t = Tensor::from_array(([1usize], vec![total_t as i64]))
                .map_err(|e| NativeTtsError::Backend(format!("cfm x_lens: {e}")))?;
            let st_t = Tensor::from_array(([2usize, 192usize], style_2))
                .map_err(|e| NativeTtsError::Backend(format!("cfm style: {e}")))?;
            let cd_t = Tensor::from_array(([2usize, total_t, 512usize], cond_2))
                .map_err(|e| NativeTtsError::Backend(format!("cfm cond: {e}")))?;

            for step in 1..=n_steps {
                if is_cancelled() {
                    return Err(NativeTtsError::Cancelled);
                }
                let t_prev = (step - 1) as f32 / (n_steps as f32);
                let t_curr = step as f32 / (n_steps as f32);
                let dt = t_curr - t_prev;

                x_2[..80 * total_t].copy_from_slice(&x);
                x_2[80 * total_t..].copy_from_slice(&x);

                let x_t = Tensor::from_array(([2usize, 80usize, total_t], x_2.clone()))
                    .map_err(|e| NativeTtsError::Backend(format!("cfm x: {e}")))?;
                let tt_t = Tensor::from_array(([2usize], vec![t_prev, t_prev]))
                    .map_err(|e| NativeTtsError::Backend(format!("cfm t: {e}")))?;

                let cfm_outs = warm
                    .cfm_estimator
                    .run(ort::inputs![
                        "x" => x_t,
                        "prompt_x" => &px_t,
                        "x_lens" => &xl_t,
                        "t" => tt_t,
                        "style" => &st_t,
                        "cond" => &cd_t,
                    ])
                    .map_err(|e| NativeTtsError::Backend(format!("cfm_estimator run: {e}")))?;
                let (_v_sh, v_sl) = cfm_outs[0]
                    .try_extract_tensor::<f32>()
                    .map_err(|e| NativeTtsError::Backend(format!("cfm extract: {e}")))?;
                let half = 80 * total_t;
                let dphi = &v_sl[..half];
                let dphi_cfg = &v_sl[half..2 * half];
                for ch in 0..80 {
                    let row_off = ch * total_t;
                    for t_idx in 0..prompt_len {
                        x[row_off + t_idx] = 0.0;
                    }
                    for t_idx in prompt_len..total_t {
                        let idx = row_off + t_idx;
                        x[idx] += dt * ((1.0 + cfg_rate) * dphi[idx] - cfg_rate * dphi_cfg[idx]);
                    }
                }
            }

            cfm_ms_total += t_cfm_start.elapsed().as_millis() as u64;

            // Slice generated mel `x[:, :, prompt_len:]` -> `[1, 80, target_len]`
            let mut gen_mel = vec![0.0f32; 80 * target_len];
            for ch in 0..80 {
                gen_mel[ch * target_len..(ch + 1) * target_len]
                    .copy_from_slice(&x[ch * total_t + prompt_len..(ch + 1) * total_t]);
            }

            // 4e. `bigvgan`: `[1, 80, target_len]` -> `[1, 1, target_len * 256]` @ 22,050 Hz
            let t_bvg_start = std::time::Instant::now();
            let mel_t = Tensor::from_array(([1usize, 80usize, target_len], gen_mel))
                .map_err(|e| NativeTtsError::Backend(format!("bigvgan mel tensor: {e}")))?;
            let bvg_outs = warm
                .bigvgan
                .run(ort::inputs!["mel" => mel_t])
                .map_err(|e| NativeTtsError::Backend(format!("bigvgan run: {e}")))?;
            bigvgan_ms_total += t_bvg_start.elapsed().as_millis() as u64;
            let (_w_sh, w_sl) = bvg_outs[0]
                .try_extract_tensor::<f32>()
                .map_err(|e| NativeTtsError::Backend(format!("bigvgan extract: {e}")))?;
            let expected_samples = (target_len * 256).min(w_sl.len());

            if seg_idx > 0 && !all_pcm.is_empty() {
                all_pcm.extend_from_slice(&silence_gap);
            }
            for &s in &w_sl[..expected_samples] {
                if !s.is_finite() {
                    return Err(NativeTtsError::Backend(
                        "IndexTTS-2.5 BigVGAN emitted non-finite audio sample".into(),
                    ));
                }
                all_pcm.push(s.clamp(-1.0, 1.0));
            }
        }

        drop(guard);
        self.last_used_secs.store(unix_now_secs(), Ordering::Relaxed);
        self.ensure_idle_watchdog();

        if all_pcm.is_empty() {
            return Err(NativeTtsError::Backend(
                "IndexTTS-2.5 generated zero audio samples".into(),
            ));
        }

        let rms = (all_pcm
            .iter()
            .map(|&s| (s as f64) * (s as f64))
            .sum::<f64>()
            / (all_pcm.len() as f64))
            .sqrt() as f32;
        let duration_ms = ((all_pcm.len() as u64 * 1000) / INDEXTTS25_SAMPLE_RATE as u64) as u32;
        let wav_bytes = encode_pcm_f32_to_wav(&all_pcm, INDEXTTS25_SAMPLE_RATE);

        Ok(IndexTts25SynthesisOutput {
            wav_bytes,
            sample_rate: INDEXTTS25_SAMPLE_RATE,
            duration_ms,
            rms,
            execution_provider: ep_used,
            prefill_ms: prefill_ms_total as u32,
            gpt_step_ms: gpt_step_ms_total as u32,
            cfm_ms: cfm_ms_total as u32,
            bigvgan_ms: bigvgan_ms_total as u32,
        })
    }
}

#[cfg(windows)]
fn trim_working_set_best_effort() {
    use windows_sys::Win32::System::ProcessStatus::EmptyWorkingSet;
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    unsafe {
        let _ = EmptyWorkingSet(GetCurrentProcess());
    }
}

#[cfg(not(windows))]
fn trim_working_set_best_effort() {}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    fn workspace_project_root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(|p| p.parent())
            .and_then(|p| p.parent())
            .expect("workspace parent")
            .to_path_buf()
    }

    #[test]
    fn emotion_vector_math_clamps_sum_and_blends_cleanly() {
        // Synthetic 8-group matrix (emo_num = [1,1,1,1,1,1,1,1] -> 8 rows).
        let mut spk_matrix = vec![0.0f32; 8 * 192];
        let mut emo_matrix = vec![0.0f32; 8 * 1280];
        for g in 0..8 {
            spk_matrix[g * 192] = 1.0;
            emo_matrix[g * 1280 + g] = 1.0;
        }
        let mat = IndexTts25EmotionMatrix {
            spk_matrix,
            emo_matrix,
            emo_num: [1; 8],
        };
        let style = vec![1.0f32; 192];
        let emovec_ref = vec![0.25f32; 1280];

        // Alpha 0 -> exact passthrough of reference emotion vector.
        let neutral = apply_emotion_vector(&style, &emovec_ref, &mat, &[1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], 0.0);
        assert_eq!(neutral, emovec_ref);

        // Over-sum vector gets clamped to total sum 0.8 (leaving 0.2 * emovec_ref).
        let steered = apply_emotion_vector(&style, &emovec_ref, &mat, &[1.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], 1.0);
        // dims 0 and 1 each get 0.4 + 0.2 * 0.25 = 0.45
        assert!((steered[0] - 0.45).abs() < 1e-5, "got {}", steered[0]);
        assert!((steered[1] - 0.45).abs() < 1e-5, "got {}", steered[1]);
        assert!((steered[2] - 0.05).abs() < 1e-5, "got {}", steered[2]);
    }

    #[test]
    fn dsp_mel_and_fbank_shapes_match_pipeline_spec() {
        // 1.0 second of 440 Hz sine wave @ 22.05 kHz
        let n_22k = 22_050usize;
        let audio_22k: Vec<f32> = (0..n_22k)
            .map(|i| (2.0 * PI * 440.0 * (i as f64) / 22_050.0).sin() as f32 * 0.25)
            .collect();
        let (mel, mel_frames) = mel_spectrogram_22k(&audio_22k);
        assert_eq!(mel_frames, 1 + (n_22k + 768 - 1024) / 256);
        assert_eq!(mel.len(), 80 * mel_frames);
        assert!(mel.iter().all(|v| v.is_finite()));

        let audio_16k = resample_sinc_hann(&audio_22k, 22_050, 16_000);
        assert!((audio_16k.len() as isize - 16_000).abs() <= 2);

        let (fb, fb_frames) = extract_campplus_fbank(&audio_16k);
        assert_eq!(fb_frames, 1 + (audio_16k.len() - 400) / 160);
        assert_eq!(fb.len(), fb_frames * 80);
        assert!(fb.iter().all(|v| v.is_finite()));

        let (w2v, mask, w2v_frames) = extract_w2v_bert_features(&audio_16k);
        assert_eq!(w2v_frames, fb_frames / 2);
        assert_eq!(w2v.len(), w2v_frames * 160);
        assert_eq!(mask.len(), w2v_frames);
        assert!(w2v.iter().all(|v| v.is_finite()));
    }

    #[test]
    fn tiktoken_bpe_and_npz_loader_match_colab_ground_truth() {
        let root = workspace_project_root();
        let status = discover_indextts25_bundle(&root, None);
        if !status.ready {
            eprintln!("Skipping bundle-dependent test (IndexTts25 bundle absent)");
            return;
        }
        let paths = status.paths.expect("paths");

        // 1. Verify spk_proj.npz & emo_matrix.npz load with exact shapes
        let proj = SpeakerProjection::load(&paths.spk_proj_npz).expect("spk_proj.npz");
        assert_eq!(proj.weight.len(), 1280 * 192);
        assert_eq!(proj.bias.len(), 1280);
        let emo = IndexTts25EmotionMatrix::load(&paths.emo_matrix_npz).expect("emo_matrix.npz");
        assert_eq!(emo.emo_num, [3, 17, 2, 8, 4, 5, 10, 24]);
        assert_eq!(emo.spk_matrix.len(), 73 * 192);
        assert_eq!(emo.emo_matrix.len(), 73 * 1280);

        // 2. Verify Tiktoken BPE produces bit-exact token IDs matching Colab reference
        let tok = IndexTts25Tokenizer::load(&paths.tiktoken_vocab).expect("tiktoken");
        let segs = tok.prepare("「别动……让我再看一会儿。」你耳朵怎么红成这样了？", "zh", 120);
        assert_eq!(segs.len(), 1);
        assert_eq!(
            segs[0],
            vec![
                58839, 922, 49310, 49380, 1260, 56403, 51405, 49211, 53988, 48706, 48887, 49157,
                4399, 48934, 55090, 52100, 51159, 48756, 54840, 51404, 56987, 52254, 48789, 30
            ]
        );
    }

    #[test]
    fn cfm_steps_env_parser_defaults_to_16_and_clamps_range() {
        assert_eq!(parse_cfm_steps_str(None), 16);
        assert_eq!(parse_cfm_steps_str(Some("")), 16);
        assert_eq!(parse_cfm_steps_str(Some("bad")), 16);
        assert_eq!(parse_cfm_steps_str(Some("4")), 8);
        assert_eq!(parse_cfm_steps_str(Some("12")), 12);
        assert_eq!(parse_cfm_steps_str(Some("25")), 25);
        assert_eq!(parse_cfm_steps_str(Some("100")), 32);
    }

    #[cfg(feature = "ort-runtime")]
    #[test]
    fn local_cuda_single_utterance_smoke_and_unload() {
        let query_vram_mib = || -> Option<u64> {
            let out = std::process::Command::new("nvidia-smi")
                .args(["--query-gpu=memory.used", "--format=csv,noheader,nounits"])
                .output()
                .ok()?;
            String::from_utf8_lossy(&out.stdout)
                .lines()
                .next()
                .and_then(|l| l.trim().parse::<u64>().ok())
        };
        let root = workspace_project_root();
        let status = discover_indextts25_bundle(&root, None);
        if !status.ready {
            eprintln!("Skipping local CUDA smoke test (IndexTts25 bundle absent)");
            return;
        }
        let ref_wav = root
            .join("Characters")
            .join("Elaina")
            .join("Voice")
            .join("interactive")
            .join("badge_normal_2.wav");
        if !ref_wav.is_file() {
            eprintln!("Skipping local CUDA smoke test (ref wav absent)");
            return;
        }

        let vram_before = query_vram_mib();
        let engine = Arc::new(IndexTts25Engine::new(root.clone(), None));
        let mut req = IndexTts25Request::new(
            "「别动……让我再看一会儿。」你耳朵怎么红成这样了？",
            ref_wav,
        );
        req.greedy = true;
        req.seed = Some(42);
        req.emo_vector = Some([0.15, 0.0, 0.0, 0.0, 0.0, 0.0, 0.60, 0.0]);
        req.emo_alpha = 0.70;
        assert_eq!(req.n_timesteps, resolve_default_cfm_steps());

        let t0 = Instant::now();
        let out = engine
            .synthesize(&req, None)
            .expect("IndexTTS-2.5 local synthesis failed");
        let cold_ms = t0.elapsed().as_millis();
        let vram_cold = query_vram_mib();

        assert_eq!(out.sample_rate, INDEXTTS25_SAMPLE_RATE);
        assert!(out.duration_ms > 1_000, "audio too short: {}ms", out.duration_ms);
        assert!(out.rms > 0.005 && out.rms.is_finite(), "bad rms: {}", out.rms);
        assert!(out.wav_bytes.len() > 44 && &out.wav_bytes[0..4] == b"RIFF");
        println!(
            "INDEXTTS25 LOCAL SMOKE (cold+ref_encode, cfm={}): ep={} dur={}ms lat={}ms rtf={:.3} rms={:.5} bytes={} vram_before={:?}MiB vram_after={:?}MiB",
            req.n_timesteps,
            out.execution_provider,
            out.duration_ms,
            cold_ms,
            cold_ms as f64 / out.duration_ms as f64,
            out.rms,
            out.wav_bytes.len(),
            vram_before,
            vram_cold
        );

        // Warm second call (Stage 1 cached in RAM, Stage 2+3 already warm on GPU)
        let t1 = Instant::now();
        let out2 = engine
            .synthesize(&req, None)
            .expect("IndexTTS-2.5 warm synthesis failed");
        let warm_ms = t1.elapsed().as_millis();
        let vram_warm = query_vram_mib();
        assert!(out2.duration_ms > 1_000);
        println!(
            "INDEXTTS25 LOCAL SMOKE (warm, cfm={}): ep={} dur={}ms lat={}ms rtf={:.3} rms={:.5} [prefill={}ms gpt_step={}ms cfm={}ms bigvgan={}ms] vram_warm={:?}MiB",
            req.n_timesteps,
            out2.execution_provider,
            out2.duration_ms,
            warm_ms,
            warm_ms as f64 / out2.duration_ms as f64,
            out2.rms,
            out2.prefill_ms,
            out2.gpt_step_ms,
            out2.cfm_ms,
            out2.bigvgan_ms,
            vram_warm
        );

        assert!(engine.is_loaded());
        assert!(engine.unload());
        assert!(!engine.is_loaded());
        let vram_unloaded = query_vram_mib();
        println!("INDEXTTS25 LOCAL SMOKE (after unload): vram={:?}MiB", vram_unloaded);
    }
}
