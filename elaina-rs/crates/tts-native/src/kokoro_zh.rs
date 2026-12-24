//! Pure-Rust in-process Kokoro-82M-v1.1-zh local Chinese/English TTS engine.
//!
//! Runs directly on CPU via `ort` (zero Python, zero PyTorch, zero GPU VRAM contention,
//! zero cloud moderation), with:
//! - Custom RP/novel Chinese G2P frontend (greedy longest-match `lexicon-zh.txt` +
//!   `lexicon-us-en.txt` + Chinese numeral/decimal/percentage verbalizer)
//! - RP/novel prosody modulation (`……` / `——` / `~` / clause-boundary breath pauses)
//! - Full 103-speaker `voices.bin` bank + linear 256-D voice-blending expressions
//!   (e.g. `"zf_001*0.55+zf_003*0.45"`).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};

use crate::bundle::{discover_ort_dml_dylib_dir, discover_ort_dylib_dir};
use crate::chunk_ola::{encode_pcm_f32_to_wav, stitch_chunk_waveforms};
use crate::{NativeTtsError, Result};

pub const KOKORO_ZH_SAMPLE_RATE: u32 = 24_000;
pub const KOKORO_MAX_PHONEME_TOKENS: usize = 510;
pub const KOKORO_SAFE_CHUNK_TOKENS: usize = 420;
pub const KOKORO_STYLE_DIM: usize = 256;
pub const KOKORO_NUM_SPEAKERS: usize = 103;
pub const KOKORO_DEFAULT_NARRATOR_VOICE: &str = "zf_001";
pub const KOKORO_DEFAULT_DIALOGUE_VOICE: &str = "zf_003";

/// Exact 103-speaker ordering matching `kokoro-multi-lang-v1_1` `voices.bin`
/// (`[103, 510, 1, 256]` little-endian `f32`, verified against `model.onnx` `speaker_names`).
pub const KOKORO_SPEAKER_NAMES: [&str; KOKORO_NUM_SPEAKERS] = [
    "af_maple", "af_sol", "bf_vale",
    "zf_001", "zf_002", "zf_003", "zf_004", "zf_005", "zf_006", "zf_007", "zf_008",
    "zf_017", "zf_018", "zf_019", "zf_021", "zf_022", "zf_023", "zf_024", "zf_026",
    "zf_027", "zf_028", "zf_032", "zf_036", "zf_038", "zf_039", "zf_040", "zf_042",
    "zf_043", "zf_044", "zf_046", "zf_047", "zf_048", "zf_049", "zf_051", "zf_059",
    "zf_060", "zf_067", "zf_070", "zf_071", "zf_072", "zf_073", "zf_074", "zf_075",
    "zf_076", "zf_077", "zf_078", "zf_079", "zf_083", "zf_084", "zf_085", "zf_086",
    "zf_087", "zf_088", "zf_090", "zf_092", "zf_093", "zf_094", "zf_099",
    "zm_009", "zm_010", "zm_011", "zm_012", "zm_013", "zm_014", "zm_015", "zm_016",
    "zm_020", "zm_025", "zm_029", "zm_030", "zm_031", "zm_033", "zm_034", "zm_035",
    "zm_037", "zm_041", "zm_045", "zm_050", "zm_052", "zm_053", "zm_054", "zm_055",
    "zm_056", "zm_057", "zm_058", "zm_061", "zm_062", "zm_063", "zm_064", "zm_065",
    "zm_066", "zm_068", "zm_069", "zm_080", "zm_081", "zm_082", "zm_089", "zm_091",
    "zm_095", "zm_096", "zm_097", "zm_098", "zm_100",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct KokoroVoicePreset {
    pub id: &'static str,
    pub label: &'static str,
    pub group: &'static str,
    pub expr: &'static str,
}

pub const KOKORO_CURATED_PRESETS: &[KokoroVoicePreset] = &[
    KokoroVoicePreset {
        id: "narrator_clear",
        label: "清润旁白",
        group: "narration",
        expr: "zf_001",
    },
    KokoroVoicePreset {
        id: "narrator_warm",
        label: "温雅说书",
        group: "narration",
        expr: "zf_001*0.60+zf_004*0.40",
    },
    KokoroVoicePreset {
        id: "narrator_mellow",
        label: "夜雨低吟",
        group: "narration",
        expr: "zf_002*0.55+zf_008*0.45",
    },
    KokoroVoicePreset {
        id: "narrator_calm_male",
        label: "沉稳男旁白",
        group: "narration",
        expr: "zm_010",
    },
    KokoroVoicePreset {
        id: "dialogue_gentle",
        label: "温柔少女",
        group: "dialogue",
        expr: "zf_003",
    },
    KokoroVoicePreset {
        id: "dialogue_cool",
        label: "清冷御姐",
        group: "dialogue",
        expr: "zf_004*0.65+zf_007*0.35",
    },
    KokoroVoicePreset {
        id: "dialogue_sweet",
        label: "软甜轻语",
        group: "dialogue",
        expr: "zf_003*0.60+zf_005*0.40",
    },
    KokoroVoicePreset {
        id: "dialogue_lively",
        label: "灵动明快",
        group: "dialogue",
        expr: "zf_006",
    },
    KokoroVoicePreset {
        id: "dialogue_deep_male",
        label: "沉稳男声",
        group: "dialogue",
        expr: "zm_010*0.60+zm_011*0.40",
    },
    KokoroVoicePreset {
        id: "dialogue_youth_male",
        label: "清朗少年",
        group: "dialogue",
        expr: "zm_009*0.55+zm_015*0.45",
    },
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KokoroBundlePaths {
    pub root_dir: PathBuf,
    pub model_onnx: PathBuf,
    pub voices_bin: PathBuf,
    pub tokens_txt: PathBuf,
    pub lexicon_zh_txt: PathBuf,
    pub lexicon_us_en_txt: PathBuf,
    pub ort_dylib_dir: Option<PathBuf>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KokoroBundleStatus {
    pub ready: bool,
    pub searched_dirs: Vec<PathBuf>,
    pub missing_files: Vec<String>,
    pub paths: Option<KokoroBundlePaths>,
}

pub fn discover_kokoro_zh_bundle(
    project_root: &Path,
    custom_dir: Option<&Path>,
) -> KokoroBundleStatus {
    let mut candidates = Vec::new();
    if let Some(dir) = custom_dir {
        candidates.push(dir.to_path_buf());
    }
    if let Some(env_dir) = std::env::var_os("ELAINA_KOKORO_ZH_DIR") {
        let p = PathBuf::from(env_dir);
        if !p.as_os_str().is_empty() && !candidates.iter().any(|c| c == &p) {
            candidates.push(p);
        }
    }
    let default_dir = project_root.join("Voice").join("Engines").join("KokoroZh");
    if !candidates.iter().any(|c| c == &default_dir) {
        candidates.push(default_dir);
    }

    for dir in &candidates {
        let model_onnx = dir.join("model.onnx");
        let voices_bin = dir.join("voices.bin");
        let tokens_txt = dir.join("tokens.txt");
        let lexicon_zh_txt = dir.join("lexicon-zh.txt");
        let lexicon_us_en_txt = dir.join("lexicon-us-en.txt");

        if model_onnx.is_file()
            && voices_bin.is_file()
            && tokens_txt.is_file()
            && lexicon_zh_txt.is_file()
            && lexicon_us_en_txt.is_file()
        {
            // Kokoro itself runs strictly on CPU EP (0 VRAM), but ORT's shared library is loaded
            // once per process: when the local IndexTTS-2.5 CUDA bundle is also present, prefer
            // the CUDA-capable ORT DLL so Dual-Track narration -> dialogue never locks the
            // process to a CUDA-less DirectML-only onnxruntime.dll.
            let has_indextts25 = crate::indextts25::discover_indextts25_bundle(project_root, None).ready;
            let ort_dylib_dir = if has_indextts25 {
                discover_ort_dylib_dir(project_root, dir)
                    .or_else(|| discover_ort_dml_dylib_dir(project_root, dir))
            } else {
                discover_ort_dml_dylib_dir(project_root, dir)
                    .or_else(|| discover_ort_dylib_dir(project_root, dir))
            };
            let root_dir = dir.clone();
            return KokoroBundleStatus {
                ready: true,
                searched_dirs: candidates,
                missing_files: Vec::new(),
                paths: Some(KokoroBundlePaths {
                    root_dir,
                    model_onnx,
                    voices_bin,
                    tokens_txt,
                    lexicon_zh_txt,
                    lexicon_us_en_txt,
                    ort_dylib_dir,
                }),
            };
        }
    }

    let mut missing_files = Vec::new();
    if let Some(first) = candidates.first() {
        for name in [
            "model.onnx",
            "voices.bin",
            "tokens.txt",
            "lexicon-zh.txt",
            "lexicon-us-en.txt",
        ] {
            if !first.join(name).is_file() {
                missing_files.push(name.to_string());
            }
        }
    }
    KokoroBundleStatus {
        ready: false,
        searched_dirs: candidates,
        missing_files,
        paths: None,
    }
}

/// Look up a speaker's 0-based index in `KOKORO_SPEAKER_NAMES` by name (case-insensitive)
/// or numeric index (`"0"`..`"102"`).
pub fn resolve_kokoro_speaker_index(token: &str) -> Option<usize> {
    let trimmed = token.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Ok(idx) = trimmed.parse::<usize>() {
        if idx < KOKORO_NUM_SPEAKERS {
            return Some(idx);
        }
    }
    let lower = trimmed.to_ascii_lowercase();
    KOKORO_SPEAKER_NAMES
        .iter()
        .position(|&name| name.eq_ignore_ascii_case(&lower))
}

/// Parse a speaker ID, curated preset ID, or linear blend expression
/// (e.g. `"zf_001*0.55+zf_003*0.45"`, `"zf_001+zf_003"`, `"dialogue_gentle"`)
/// into normalized `(speaker_index, weight)` pairs whose weights sum to `1.0`.
pub fn parse_kokoro_voice_expression(raw_expr: &str) -> Vec<(usize, f32)> {
    let trimmed = raw_expr.trim();
    let expanded = KOKORO_CURATED_PRESETS
        .iter()
        .find(|p| p.id.eq_ignore_ascii_case(trimmed) || p.label == trimmed)
        .map(|p| p.expr)
        .unwrap_or(trimmed);

    let mut acc: Vec<(usize, f32)> = Vec::new();
    for term in expanded.split('+') {
        let term = term.trim();
        if term.is_empty() {
            continue;
        }
        let (name_part, weight) = if let Some((lhs, rhs)) = term.split_once('*') {
            let w = rhs.trim().parse::<f32>().ok().unwrap_or(1.0);
            (lhs.trim(), w)
        } else if let Some((lhs, rhs)) = term.split_once(':') {
            let w = rhs.trim().parse::<f32>().ok().unwrap_or(1.0);
            (lhs.trim(), w)
        } else {
            (term, 1.0)
        };
        if !weight.is_finite() || weight <= 0.0 {
            continue;
        }
        if let Some(idx) = resolve_kokoro_speaker_index(name_part) {
            if let Some(existing) = acc.iter_mut().find(|(i, _)| *i == idx) {
                existing.1 += weight;
            } else {
                acc.push((idx, weight));
            }
        }
    }

    if acc.is_empty() {
        let fallback_idx = resolve_kokoro_speaker_index(KOKORO_DEFAULT_NARRATOR_VOICE).unwrap_or(3);
        return vec![(fallback_idx, 1.0)];
    }

    let total: f32 = acc.iter().map(|(_, w)| *w).sum();
    if total > 0.0 {
        for (_, w) in &mut acc {
            *w /= total;
        }
    }
    acc
}

/// In-memory 103-speaker style embedding bank (`[103, 510, 256]` f32).
pub struct KokoroVoiceBank {
    data: Vec<f32>,
    num_speakers: usize,
    max_len_slots: usize,
}

impl KokoroVoiceBank {
    pub fn load_from_file(path: &Path) -> Result<Self> {
        let bytes = std::fs::read(path)?;
        Self::from_le_bytes(&bytes)
    }

    pub fn from_le_bytes(bytes: &[u8]) -> Result<Self> {
        let slot_floats = KOKORO_MAX_PHONEME_TOKENS * KOKORO_STYLE_DIM;
        let expected_bytes = KOKORO_NUM_SPEAKERS * slot_floats * 4;
        if bytes.len() < slot_floats * 4 || bytes.len() % (slot_floats * 4) != 0 {
            return Err(NativeTtsError::Backend(format!(
                "Unexpected Kokoro voices.bin size {} bytes (expected {} bytes for {}x{}x{} f32)",
                bytes.len(),
                expected_bytes,
                KOKORO_NUM_SPEAKERS,
                KOKORO_MAX_PHONEME_TOKENS,
                KOKORO_STYLE_DIM
            )));
        }
        let num_speakers = bytes.len() / (slot_floats * 4);
        let mut data = Vec::with_capacity(bytes.len() / 4);
        for chunk in bytes.chunks_exact(4) {
            data.push(f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]));
        }
        Ok(Self {
            data,
            num_speakers,
            max_len_slots: KOKORO_MAX_PHONEME_TOKENS,
        })
    }

    pub fn speaker_count(&self) -> usize {
        self.num_speakers
    }

    /// Resolve a single or linearly blended 256-D style vector at the given phoneme token length.
    pub fn resolve_style_vector(&self, voice_expr: &str, token_count: usize) -> [f32; KOKORO_STYLE_DIM] {
        let components = parse_kokoro_voice_expression(voice_expr);
        let len_idx = token_count.min(self.max_len_slots.saturating_sub(1));
        let mut out = [0.0f32; KOKORO_STYLE_DIM];
        let mut applied_weight = 0.0f32;

        for (speaker_idx, weight) in components {
            if speaker_idx >= self.num_speakers {
                continue;
            }
            let base = (speaker_idx * self.max_len_slots + len_idx) * KOKORO_STYLE_DIM;
            let slice = &self.data[base..base + KOKORO_STYLE_DIM];
            for (dst, &src) in out.iter_mut().zip(slice.iter()) {
                *dst += src * weight;
            }
            applied_weight += weight;
        }

        if applied_weight <= 0.0 && self.num_speakers > 0 {
            let fallback_idx = 3usize.min(self.num_speakers - 1);
            let base = (fallback_idx * self.max_len_slots + len_idx) * KOKORO_STYLE_DIM;
            out.copy_from_slice(&self.data[base..base + KOKORO_STYLE_DIM]);
        } else if (applied_weight - 1.0).abs() > 1e-4 && applied_weight > 0.0 {
            for v in &mut out {
                *v /= applied_weight;
            }
        }
        out
    }
}

/// Planned prosody chunk for Kokoro synthesis.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KokoroPhonemeChunk {
    pub token_ids: Vec<i64>,
    pub pause_after_ms: u32,
}

/// Common colloquial Mandarin words absent from stock `lexicon-zh.txt`, with natural
/// conversational tone sandhi & neutral tones.
const COLLOQUIAL_ZH_OVERRIDES: &[(&str, &str)] = &[
    ("一下", "ㄧ 2 ㄒ 压 4"),
    ("好了", "ㄏ ㄠ 3 ㄌ ㄜ 5"),
    ("好的", "ㄏ ㄠ 3 ㄉ ㄜ 5"),
    ("进来", "ㄐ 阴 4 ㄌ ㄞ 5"),
    ("放松", "ㄈ ㄤ 4 ㄙ 中 1"),
    ("怎么了", "ㄗ ㄣ 3 ㄇ ㄜ 5 ㄌ ㄜ 5"),
    ("别动", "ㄅ ㄝ 2 ㄉ 中 4"),
    ("快点", "ㄎ 外 4 ㄉ 言 3"),
    ("一点点", "ㄧ 4 ㄉ 言 2 ㄉ 言 3"),
    ("行吧", "ㄒ 应 2 ㄅ ㄚ 5"),
    ("好啦", "ㄏ ㄠ 3 ㄌ ㄚ 5"),
    ("好乖", "ㄏ ㄠ 3 ㄍ 外 1"),
    ("对呀", "ㄉ 为 4 压 5"),
    ("对嘛", "ㄉ 为 4 ㄇ ㄚ 5"),
    ("够了", "ㄍ ㄡ 4 ㄌ ㄜ 5"),
    ("来吧", "ㄌ ㄞ 2 ㄅ ㄚ 5"),
    ("是吗", "ㄕ 十 4 ㄇ ㄚ 5"),
    ("真的吗", "ㄓ ㄣ 1 ㄉ ㄜ 5 ㄇ ㄚ 5"),
];

const NEUTRAL_TONE_PARTICLES: &[char] = &[
    '的', '了', '吗', '嘛', '呀', '哇', '呢', '吧', '啊', '哦', '啦', '着', '过',
];

#[derive(Debug, Clone)]
struct HanSyllable {
    standalone_char: Option<char>,
    phonemes: Vec<i64>,
    tone: Option<u8>,
}

/// Pure-Rust Chinese + English G2P lexicon loaded from Kokoro's `tokens.txt`,
/// `lexicon-zh.txt`, and `lexicon-us-en.txt`.
pub struct KokoroLexicon {
    token_to_id: HashMap<String, i64>,
    zh_words: HashMap<String, Vec<i64>>,
    zh_max_word_chars: usize,
    en_words: HashMap<String, Vec<i64>>,
    space_id: i64,
    tone_ids: [i64; 5],
}

impl KokoroLexicon {
    pub fn load_from_files(
        tokens_path: &Path,
        lexicon_zh_path: &Path,
        lexicon_en_path: &Path,
    ) -> Result<Self> {
        let tokens_raw = std::fs::read_to_string(tokens_path)?;
        let zh_raw = std::fs::read_to_string(lexicon_zh_path)?;
        let en_raw = std::fs::read_to_string(lexicon_en_path)?;
        Self::from_sources(&tokens_raw, &zh_raw, &en_raw)
    }

    pub fn from_sources(tokens_raw: &str, zh_raw: &str, en_raw: &str) -> Result<Self> {
        let mut token_to_id = HashMap::with_capacity(256);
        for line in tokens_raw.lines() {
            if line.is_empty() {
                continue;
            }
            // Use `rsplit_once(' ')` so the literal space token line (`"  16"`) parses as
            // token = `" "`, id = `16` instead of being discarded by `split_whitespace`.
            if let Some((tok, id_str)) = line.rsplit_once(' ') {
                if let Ok(id) = id_str.trim().parse::<i64>() {
                    if !tok.is_empty() {
                        token_to_id.insert(tok.to_string(), id);
                    }
                }
            }
        }
        if token_to_id.is_empty() {
            return Err(NativeTtsError::Backend("Kokoro tokens.txt is empty".into()));
        }
        let space_id = token_to_id.get(" ").copied().unwrap_or(16);
        let tone_ids = [
            token_to_id.get("1").copied().unwrap_or(171),
            token_to_id.get("2").copied().unwrap_or(172),
            token_to_id.get("3").copied().unwrap_or(169),
            token_to_id.get("4").copied().unwrap_or(173),
            token_to_id.get("5").copied().unwrap_or(170),
        ];

        let mut zh_words = HashMap::with_capacity(72_000);
        let mut zh_max_word_chars = 1usize;
        for line in zh_raw.lines() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            let Some((word, rest)) = line.split_once(' ') else {
                continue;
            };
            let word = word.trim();
            if word.is_empty() {
                continue;
            }
            let mut ids = Vec::with_capacity(8);
            for sym in rest.split_whitespace() {
                if let Some(&id) = token_to_id.get(sym) {
                    ids.push(id);
                }
            }
            if !ids.is_empty() {
                let char_len = word.chars().count();
                if char_len > zh_max_word_chars {
                    zh_max_word_chars = char_len;
                }
                zh_words.entry(word.to_string()).or_insert(ids);
            }
        }
        // Seed common colloquial words missing from `lexicon-zh.txt` when all required
        // phoneme symbols are present in `tokens.txt`.
        for &(word, syms) in COLLOQUIAL_ZH_OVERRIDES {
            if zh_words.contains_key(word) {
                continue;
            }
            let mut ids = Vec::with_capacity(12);
            let mut all_found = true;
            for sym in syms.split_whitespace() {
                if let Some(&id) = token_to_id.get(sym) {
                    ids.push(id);
                } else {
                    all_found = false;
                    break;
                }
            }
            if all_found && !ids.is_empty() {
                let char_len = word.chars().count();
                if char_len > zh_max_word_chars {
                    zh_max_word_chars = char_len;
                }
                zh_words.insert(word.to_string(), ids);
            }
        }

        let mut en_words = HashMap::with_capacity(140_000);
        for line in en_raw.lines() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            let Some((word, rest)) = line.split_once(' ') else {
                continue;
            };
            let key = word.trim().to_ascii_lowercase();
            if key.is_empty() {
                continue;
            }
            let mut ids = Vec::with_capacity(12);
            for sym in rest.split_whitespace() {
                if let Some(&id) = token_to_id.get(sym) {
                    ids.push(id);
                }
            }
            if !ids.is_empty() {
                en_words.entry(key).or_insert(ids);
            }
        }

        Ok(Self {
            token_to_id,
            zh_words,
            zh_max_word_chars: zh_max_word_chars.min(12),
            en_words,
            space_id,
            tone_ids,
        })
    }

    pub fn token_id(&self, sym: &str) -> Option<i64> {
        self.token_to_id.get(sym).copied()
    }

    /// Convert RP/novel Chinese + English text into prosody-paced phoneme chunks,
    /// each safely bounded under `KOKORO_SAFE_CHUNK_TOKENS` (`420 < 510`).
    pub fn text_to_chunks(&self, raw_text: &str) -> Vec<KokoroPhonemeChunk> {
        let verbalized = verbalize_numbers_and_normalize_rp(raw_text);
        let raw_clauses = split_rp_prosody_clauses(&verbalized);
        let mut chunks = Vec::new();
        let total_clauses = raw_clauses.len();

        for (idx, (clause_text, pause_ms)) in raw_clauses.into_iter().enumerate() {
            let ids = self.phonemize_clause(&clause_text);
            if ids.is_empty() {
                continue;
            }
            let effective_pause = if idx + 1 == total_clauses { 0 } else { pause_ms };
            if ids.len() <= KOKORO_SAFE_CHUNK_TOKENS {
                chunks.push(KokoroPhonemeChunk {
                    token_ids: ids,
                    pause_after_ms: effective_pause,
                });
            } else {
                let split_parts = self.split_oversized_tokens(&ids, KOKORO_SAFE_CHUNK_TOKENS);
                let n = split_parts.len();
                for (p_idx, part) in split_parts.into_iter().enumerate() {
                    if !part.is_empty() {
                        chunks.push(KokoroPhonemeChunk {
                            token_ids: part,
                            pause_after_ms: if p_idx + 1 == n {
                                effective_pause
                            } else {
                                120
                            },
                        });
                    }
                }
            }
        }
        chunks
    }

    fn split_oversized_tokens(&self, ids: &[i64], max_len: usize) -> Vec<Vec<i64>> {
        let mut parts = Vec::new();
        let mut start = 0usize;
        let punct_ids: [i64; 8] = [
            self.token_id(",").unwrap_or(3),
            self.token_id(".").unwrap_or(4),
            self.token_id("!").unwrap_or(5),
            self.token_id("?").unwrap_or(6),
            self.token_id(";").unwrap_or(1),
            self.token_id(":").unwrap_or(2),
            self.token_id("—").unwrap_or(9),
            self.token_id("…").unwrap_or(10),
        ];

        while start < ids.len() {
            let hard_end = (start + max_len).min(ids.len());
            if hard_end == ids.len() {
                parts.push(ids[start..hard_end].to_vec());
                break;
            }
            let min_cut = start + (max_len / 2);
            let cut = (min_cut..hard_end)
                .rev()
                .find(|&i| punct_ids.contains(&ids[i]) || ids[i] == self.space_id)
                .map(|i| i + 1)
                .unwrap_or(hard_end);
            parts.push(ids[start..cut].to_vec());
            start = cut;
        }
        parts
    }

    fn tone_num_from_id(&self, id: i64) -> Option<u8> {
        self.tone_ids
            .iter()
            .position(|&tid| tid == id)
            .map(|idx| (idx + 1) as u8)
    }

    fn tone_id_from_num(&self, tone: u8) -> i64 {
        let idx = tone.clamp(1, 5) as usize - 1;
        self.tone_ids[idx]
    }

    fn decode_zh_entry_syllables(
        &self,
        ids: &[i64],
        standalone_char: Option<char>,
    ) -> Vec<HanSyllable> {
        let mut syls = Vec::new();
        let mut cur_phonemes = Vec::new();
        for &id in ids {
            if let Some(tone) = self.tone_num_from_id(id) {
                syls.push(HanSyllable {
                    standalone_char,
                    phonemes: std::mem::take(&mut cur_phonemes),
                    tone: Some(tone),
                });
            } else {
                cur_phonemes.push(id);
            }
        }
        if !cur_phonemes.is_empty() {
            syls.push(HanSyllable {
                standalone_char,
                phonemes: cur_phonemes,
                tone: None,
            });
        }
        syls
    }

    /// Apply Mandarin colloquial prosody rules across a contiguous Han run:
    /// 1. Standalone 1-char particles (`的/了/吗/嘛/呀/哇/呢/吧/啊/哦/啦/着/过`) -> neutral tone 5;
    /// 2. Standalone `一`/`不` tone sandhi before following Han syllable (`不`+4 -> 2; `一`+4 -> 2, `一`+1/2/3 -> 4);
    /// 3. Adjacent 3rd-tone sandhi (`3 + 3 -> 2 + 3`).
    fn flush_han_run(&self, run: &mut Vec<HanSyllable>, out: &mut Vec<i64>) {
        if run.is_empty() {
            return;
        }
        // 1. Standalone particle neutral tone (tone 5).
        for syl in run.iter_mut() {
            if let Some(ch) = syl.standalone_char {
                if NEUTRAL_TONE_PARTICLES.contains(&ch) && syl.tone.is_some() {
                    syl.tone = Some(5);
                }
            }
        }
        // 2. Standalone `一` / `不` tone sandhi.
        for idx in 0..run.len().saturating_sub(1) {
            let Some(ch) = run[idx].standalone_char else {
                continue;
            };
            let Some(next_tone) = run[idx + 1].tone else {
                continue;
            };
            if ch == '不' && next_tone == 4 {
                run[idx].tone = Some(2);
            } else if ch == '一' {
                let prev_is_ordinal_or_digit = idx > 0
                    && run[idx - 1].standalone_char.is_some_and(|p| {
                        matches!(
                            p,
                            '第' | '零' | '一' | '二' | '三' | '四' | '五' | '六' | '七' | '八' | '九' | '十' | '百' | '千' | '万'
                        )
                    });
                if !prev_is_ordinal_or_digit {
                    match next_tone {
                        4 => run[idx].tone = Some(2),
                        1..=3 => run[idx].tone = Some(4),
                        _ => {}
                    }
                }
            }
        }
        // 3. Adjacent 3rd-tone sandhi (`3 + 3 -> 2 + 3`).
        for idx in 0..run.len().saturating_sub(1) {
            if run[idx].tone == Some(3) && run[idx + 1].tone == Some(3) {
                run[idx].tone = Some(2);
            }
        }
        // Emit syllables into output token IDs.
        for syl in run.drain(..) {
            out.extend_from_slice(&syl.phonemes);
            if let Some(tone) = syl.tone {
                out.push(self.tone_id_from_num(tone));
            }
        }
    }

    fn phonemize_clause(&self, text: &str) -> Vec<i64> {
        let chars: Vec<char> = text.chars().collect();
        let mut out: Vec<i64> = Vec::with_capacity(chars.len() * 3);
        let mut han_run: Vec<HanSyllable> = Vec::new();
        let mut i = 0usize;
        let mut last_was_en = false;
        let mut last_was_zh = false;

        while i < chars.len() {
            let ch = chars[i];
            if ch.is_whitespace() {
                self.flush_han_run(&mut han_run, &mut out);
                if !out.is_empty() && out.last().copied() != Some(self.space_id) && last_was_en {
                    out.push(self.space_id);
                }
                i += 1;
                continue;
            }

            // 1. Chinese Han characters: greedy longest-match over `lexicon-zh.txt`,
            // buffered into `han_run` for tone sandhi & neutral-tone particle adjustment.
            if is_han_char(ch) {
                if last_was_en && out.last().copied() != Some(self.space_id) {
                    out.push(self.space_id);
                }
                let max_span = self.zh_max_word_chars.min(chars.len() - i);
                let mut matched = false;
                for span in (1..=max_span).rev() {
                    if !chars[i..i + span].iter().all(|&c| is_han_char(c)) {
                        continue;
                    }
                    let slice: String = chars[i..i + span].iter().collect();
                    if let Some(ids) = self.zh_words.get(&slice) {
                        let standalone = (span == 1).then_some(ch);
                        let syls = self.decode_zh_entry_syllables(ids, standalone);
                        han_run.extend(syls);
                        i += span;
                        matched = true;
                        break;
                    }
                }
                if !matched {
                    i += 1;
                }
                last_was_en = false;
                last_was_zh = true;
                continue;
            }

            self.flush_han_run(&mut han_run, &mut out);

            // 2. English Latin word runs: lookup in `lexicon-us-en.txt`.
            if ch.is_ascii_alphabetic() {
                let start = i;
                while i < chars.len()
                    && (chars[i].is_ascii_alphabetic()
                        || (chars[i] == '\''
                            && i + 1 < chars.len()
                            && chars[i + 1].is_ascii_alphabetic()))
                {
                    i += 1;
                }
                let word: String = chars[start..i].iter().collect();
                let lower = word.to_ascii_lowercase();
                if (last_was_zh || last_was_en)
                    && !out.is_empty()
                    && out.last().copied() != Some(self.space_id)
                {
                    out.push(self.space_id);
                }
                if let Some(ids) = self.lookup_en_word(&lower) {
                    out.extend_from_slice(&ids);
                    last_was_en = true;
                    last_was_zh = false;
                } else {
                    // Letter-by-letter fallback for unknown acronyms/names (e.g. "UI", "CG", "AI").
                    let mut emitted = false;
                    for c in lower.chars() {
                        if !c.is_ascii_alphabetic() {
                            continue;
                        }
                        let key = c.to_string();
                        if let Some(ids) = self.en_words.get(&key) {
                            if emitted && out.last().copied() != Some(self.space_id) {
                                out.push(self.space_id);
                            }
                            out.extend_from_slice(ids);
                            emitted = true;
                        }
                    }
                    if emitted {
                        last_was_en = true;
                        last_was_zh = false;
                    }
                }
                continue;
            }

            // 3. Punctuation & RP prosody markers mapped directly to Kokoro tokens.
            if let Some(pid) = self.map_punct_char(ch) {
                // Avoid stacking duplicate consecutive punctuation marks.
                if out.last().copied() != Some(pid) {
                    out.push(pid);
                }
                last_was_en = false;
                last_was_zh = false;
            }
            i += 1;
        }

        self.flush_han_run(&mut han_run, &mut out);

        // Trim leading/trailing bare spaces.
        while out.first().copied() == Some(self.space_id) {
            out.remove(0);
        }
        while out.last().copied() == Some(self.space_id) {
            out.pop();
        }
        out
    }

    fn lookup_en_word(&self, lower: &str) -> Option<Vec<i64>> {
        if let Some(ids) = self.en_words.get(lower) {
            return Some(ids.clone());
        }
        // Simple possessive / plural fallback (e.g. "elaina's", "wizards")
        if let Some(stem) = lower.strip_suffix("'s") {
            if let Some(mut ids) = self.en_words.get(stem).cloned() {
                if let Some(z_id) = self.token_id("z") {
                    ids.push(z_id);
                }
                return Some(ids);
            }
        }
        if lower.len() > 3 {
            if let Some(stem) = lower.strip_suffix('s') {
                if let Some(mut ids) = self.en_words.get(stem).cloned() {
                    if let Some(z_id) = self.token_id("z") {
                        ids.push(z_id);
                    }
                    return Some(ids);
                }
            }
        }
        None
    }

    fn map_punct_char(&self, ch: char) -> Option<i64> {
        // Keep ONLY natural pause/prosody punctuation (`, . ! ? ; : — …`).
        // Strip quote marks (`“”""「」『』`) and brackets so they never inject English/noise
        // tokens into Chinese dialogue acoustics.
        let sym = match ch {
            ',' | '，' | '、' | '~' | '～' => ",",
            '.' | '。' => ".",
            '!' | '！' => "!",
            '?' | '？' => "?",
            ';' | '；' => ";",
            ':' | '：' => ":",
            '—' | '─' | '–' => "—",
            '…' => "…",
            _ => return None,
        };
        self.token_id(sym)
    }
}

fn is_han_char(ch: char) -> bool {
    matches!(
        ch,
        '\u{4e00}'..='\u{9fff}'
            | '\u{3400}'..='\u{4dbf}'
            | '\u{f900}'..='\u{faff}'
    )
}

/// Normalize RP punctuation (`……` / `...` -> `…`, `——` / `--` -> `—`, `~`/`～` soft breath)
/// and verbalize Arabic numerals, decimals, and percentages into natural Chinese.
pub fn verbalize_numbers_and_normalize_rp(raw: &str) -> String {
    let mut normalized = raw
        .replace("\r\n", "\n")
        .replace("……", "…")
        .replace("...", "…")
        .replace("。。", "…")
        .replace("——", "—")
        .replace("--", "—")
        .replace("──", "—");
    // Collapse runs of multiple `…` or `—`.
    while normalized.contains("……") {
        normalized = normalized.replace("……", "…");
    }
    while normalized.contains("——") {
        normalized = normalized.replace("——", "—");
    }

    let chars: Vec<char> = normalized.chars().collect();
    let mut out = String::with_capacity(normalized.len() + 32);
    let mut i = 0usize;

    while i < chars.len() {
        let ch = chars[i];
        // Handle optional minus sign directly before a digit when not glued to a Latin word.
        let is_negative = ch == '-'
            && i + 1 < chars.len()
            && chars[i + 1].is_ascii_digit()
            && (i == 0 || !chars[i - 1].is_ascii_alphanumeric());

        if is_negative || ch.is_ascii_digit() {
            let neg = is_negative;
            if neg {
                i += 1;
            }
            let int_start = i;
            while i < chars.len() && chars[i].is_ascii_digit() {
                i += 1;
            }
            let int_part: String = chars[int_start..i].iter().collect();

            // Optional decimal fraction `.123`
            let frac_part = if i + 1 < chars.len()
                && chars[i] == '.'
                && chars[i + 1].is_ascii_digit()
            {
                i += 1;
                let frac_start = i;
                while i < chars.len() && chars[i].is_ascii_digit() {
                    i += 1;
                }
                Some(chars[frac_start..i].iter().collect::<String>())
            } else {
                None
            };

            // Optional percentage suffix `%` or `％`
            let is_percent = i < chars.len() && matches!(chars[i], '%' | '％');
            if is_percent {
                i += 1;
            }

            if is_percent {
                out.push_str("百分之");
            }
            if neg {
                out.push('负');
            }

            let next_is_year = i < chars.len() && chars[i] == '年';
            if (next_is_year && int_part.len() == 4 && frac_part.is_none())
                || (int_part.len() >= 5 && frac_part.is_none() && int_part.starts_with('0'))
                || int_part.len() > 9
            {
                out.push_str(&digits_to_zh_literal(&int_part));
            } else if let Ok(val) = int_part.parse::<u64>() {
                out.push_str(&u64_to_zh_cardinal(val));
            } else {
                out.push_str(&digits_to_zh_literal(&int_part));
            }

            if let Some(frac) = frac_part {
                out.push('点');
                out.push_str(&digits_to_zh_literal(&frac));
            }
            continue;
        }

        out.push(ch);
        i += 1;
    }

    out
}

fn digit_char_to_zh(ch: char) -> char {
    match ch {
        '0' => '零',
        '1' => '一',
        '2' => '二',
        '3' => '三',
        '4' => '四',
        '5' => '五',
        '6' => '六',
        '7' => '七',
        '8' => '八',
        '9' => '九',
        _ => ch,
    }
}

fn digits_to_zh_literal(digits: &str) -> String {
    digits.chars().map(digit_char_to_zh).collect()
}

fn u64_to_zh_cardinal(n: u64) -> String {
    const DIGITS: [char; 10] = ['零', '一', '二', '三', '四', '五', '六', '七', '八', '九'];
    if n == 0 {
        return "零".into();
    }
    if n < 10 {
        return DIGITS[n as usize].to_string();
    }
    if n < 20 {
        let rem = (n % 10) as usize;
        return if rem == 0 {
            "十".into()
        } else {
            format!("十{}", DIGITS[rem])
        };
    }

    fn section_to_zh(sec: u64, leading: bool) -> String {
        const DIGITS: [char; 10] = ['零', '一', '二', '三', '四', '五', '六', '七', '八', '九'];
        const UNITS: [&str; 4] = ["", "十", "百", "千"];
        let mut parts = Vec::new();
        let mut zero_pending = false;
        let mut s = sec;
        let mut unit_idx = 0usize;
        while s > 0 {
            let d = (s % 10) as usize;
            if d == 0 {
                if !parts.is_empty() {
                    zero_pending = true;
                }
            } else {
                if zero_pending {
                    parts.push("零".to_string());
                    zero_pending = false;
                }
                if !(leading && unit_idx == 1 && d == 1 && s < 10) {
                    parts.push(format!("{}{}", DIGITS[d], UNITS[unit_idx]));
                } else {
                    parts.push("十".to_string());
                }
            }
            s /= 10;
            unit_idx += 1;
        }
        parts.reverse();
        parts.concat()
    }

    let mut out = String::new();
    let yi = n / 100_000_000;
    let wan = (n % 100_000_000) / 10_000;
    let rem = n % 10_000;

    if yi > 0 {
        out.push_str(&u64_to_zh_cardinal(yi));
        out.push('亿');
    }
    if wan > 0 {
        if yi > 0 && wan < 1000 {
            out.push('零');
        }
        out.push_str(&section_to_zh(wan, yi == 0));
        out.push('万');
    }
    if rem > 0 {
        if (yi > 0 || wan > 0) && rem < 1000 {
            out.push('零');
        }
        out.push_str(&section_to_zh(rem, yi == 0 && wan == 0));
    }
    out
}

/// Split normalized text into coherent paragraph/long-sentence chunks for Kokoro.
/// Kokoro natively handles up to 420 phoneme tokens (~110+ Han chars) with built-in
/// `, . ! ? ; : — …` prosody tokens, so short sentences & dialogue lines stay together
/// as ONE coherent ONNX inference call (preventing 2-4 char pitch jumps). Splits only on
/// explicit `\n` paragraph breaks or when approaching ~110 speakable characters.
pub fn split_rp_prosody_clauses(text: &str) -> Vec<(String, u32)> {
    const SOFT_SPLIT_SPEAKABLE: usize = 88;
    const COMMA_SPLIT_SPEAKABLE: usize = 104;
    const HARD_SPLIT_SPEAKABLE: usize = 118;

    let mut clauses: Vec<(String, u32)> = Vec::new();
    let mut buf = String::new();
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0usize;

    let flush_buf = |buf: &mut String, pause_ms: u32, clauses: &mut Vec<(String, u32)>| {
        let trimmed = buf.trim().to_string();
        buf.clear();
        if trimmed.chars().any(|c| c.is_alphanumeric()) {
            clauses.push((trimmed, pause_ms));
        } else if !trimmed.is_empty() {
            if let Some(last) = clauses.last_mut() {
                last.0.push_str(&trimmed);
                last.1 = last.1.max(pause_ms);
            }
        }
    };

    while i < chars.len() {
        let ch = chars[i];
        if ch == '\n' {
            flush_buf(&mut buf, 220, &mut clauses);
            i += 1;
            continue;
        }
        buf.push(ch);

        // Consume immediately following closing quotes so they stay with the clause.
        while i + 1 < chars.len() && matches!(chars[i + 1], '”' | '」' | '』' | '"' | '）' | ')') {
            i += 1;
            buf.push(chars[i]);
        }

        let buf_speakable = buf.chars().filter(|c| c.is_alphanumeric()).count();
        let pause_opt = match ch {
            '…' if buf_speakable >= SOFT_SPLIT_SPEAKABLE => Some(220u32),
            '—' if buf_speakable >= SOFT_SPLIT_SPEAKABLE => Some(180u32),
            '。' | '！' | '？' | '!' | '?' if buf_speakable >= SOFT_SPLIT_SPEAKABLE => Some(180u32),
            '.' if buf_speakable >= SOFT_SPLIT_SPEAKABLE
                && !chars
                    .get(i + 1)
                    .is_some_and(|n| n.is_ascii_alphanumeric()) =>
            {
                Some(180u32)
            }
            '；' | ';' if buf_speakable >= SOFT_SPLIT_SPEAKABLE => Some(140u32),
            '，' | ',' | '：' | ':' | '～' | '~' if buf_speakable >= COMMA_SPLIT_SPEAKABLE => {
                Some(120u32)
            }
            _ if buf_speakable >= HARD_SPLIT_SPEAKABLE => Some(100u32),
            _ => None,
        };

        if let Some(pause_ms) = pause_opt {
            flush_buf(&mut buf, pause_ms, &mut clauses);
        }
        i += 1;
    }

    flush_buf(&mut buf, 0, &mut clauses);
    clauses
}

/// Output from a Kokoro-82M-v1.1-zh synthesis call.
#[derive(Debug, Clone)]
pub struct KokoroSynthesisOutput {
    pub wav_bytes: Vec<u8>,
    pub sample_rate: u32,
    pub duration_ms: u32,
    pub rms: f32,
}

#[cfg(feature = "ort-runtime")]
struct LoadedKokoroState {
    lexicon: KokoroLexicon,
    voices: KokoroVoiceBank,
    session: ort::session::Session,
}

#[cfg(not(feature = "ort-runtime"))]
struct LoadedKokoroState {
    lexicon: KokoroLexicon,
    voices: KokoroVoiceBank,
}

/// Lazy-loading, thread-safe Kokoro-82M-v1.1-zh engine with CPU ORT session and `unload()`.
pub struct KokoroZhEngine {
    project_root: PathBuf,
    custom_dir: Option<PathBuf>,
    state: Mutex<Option<LoadedKokoroState>>,
}

impl KokoroZhEngine {
    pub fn new(project_root: PathBuf, custom_dir: Option<PathBuf>) -> Self {
        Self {
            project_root,
            custom_dir,
            state: Mutex::new(None),
        }
    }

    pub fn bundle_status(&self) -> KokoroBundleStatus {
        discover_kokoro_zh_bundle(&self.project_root, self.custom_dir.as_deref())
    }

    pub fn is_loaded(&self) -> bool {
        self.state
            .lock()
            .map(|g| g.is_some())
            .unwrap_or(false)
    }

    /// Release loaded ONNX session, voice bank (~54 MB), and lexicons to reclaim RAM.
    pub fn unload(&self) -> bool {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let was_loaded = guard.take().is_some();
        drop(guard);
        if was_loaded {
            trim_working_set_best_effort();
        }
        was_loaded
    }

    #[cfg(feature = "ort-runtime")]
    fn ensure_loaded<'a>(
        &self,
        slot: &'a mut Option<LoadedKokoroState>,
    ) -> Result<&'a mut LoadedKokoroState> {
        if slot.is_none() {
            let status = self.bundle_status();
            let paths = status.paths.ok_or_else(|| {
                NativeTtsError::BundleUnavailable(format!(
                    "Kokoro-82M-v1.1-zh bundle missing under {:?} (missing: {})",
                    status.searched_dirs,
                    status.missing_files.join(", ")
                ))
            })?;

            let include_nvidia_dirs =
                crate::indextts25::discover_indextts25_bundle(&self.project_root, None).ready;
            crate::ort_backend::init_ort_shared(paths.ort_dylib_dir.as_deref(), include_nvidia_dirs)?;

            let lexicon = KokoroLexicon::load_from_files(
                &paths.tokens_txt,
                &paths.lexicon_zh_txt,
                &paths.lexicon_us_en_txt,
            )?;
            let voices = KokoroVoiceBank::load_from_file(&paths.voices_bin)?;
            let intra_threads = std::thread::available_parallelism()
                .map(|n| n.get().clamp(2, 6))
                .unwrap_or(4);
            let session = ort::session::Session::builder()
                .and_then(|b| {
                    b.with_optimization_level(
                        ort::session::builder::GraphOptimizationLevel::Level3,
                    )
                })
                .and_then(|b| b.with_memory_pattern(false))
                .and_then(|b| b.with_intra_threads(intra_threads))
                .and_then(|b| b.with_inter_threads(1))
                .and_then(|b| b.commit_from_file(&paths.model_onnx))
                .map_err(|e| {
                    NativeTtsError::Backend(format!(
                        "Failed to load Kokoro CPU ONNX session {}: {e}",
                        paths.model_onnx.display()
                    ))
                })?;

            *slot = Some(LoadedKokoroState {
                lexicon,
                voices,
                session,
            });
        }
        Ok(slot.as_mut().expect("kokoro state initialized"))
    }

    /// Synthesize Chinese/English RP text into 24 kHz 16-bit mono PCM WAV bytes.
    #[cfg(feature = "ort-runtime")]
    pub fn synthesize(
        &self,
        text: &str,
        voice_expr: &str,
        speed: f32,
        cancellation_flag: Option<Arc<AtomicBool>>,
    ) -> Result<KokoroSynthesisOutput> {
        if cancellation_flag
            .as_ref()
            .is_some_and(|f| f.load(Ordering::Relaxed))
        {
            return Err(NativeTtsError::Cancelled);
        }

        let effective_speed = if speed.is_finite() {
            speed.clamp(0.6, 1.6)
        } else {
            1.0
        };
        let effective_voice = if voice_expr.trim().is_empty() {
            KOKORO_DEFAULT_NARRATOR_VOICE
        } else {
            voice_expr.trim()
        };

        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let loaded = self.ensure_loaded(&mut guard)?;
        let chunks = loaded.lexicon.text_to_chunks(text);
        if chunks.is_empty() {
            return Err(NativeTtsError::Backend(
                "No speakable Kokoro phoneme tokens produced for input text".into(),
            ));
        }

        let mut pcm_segments: Vec<(Vec<f32>, u32)> = Vec::with_capacity(chunks.len());
        for chunk in &chunks {
            if cancellation_flag
                .as_ref()
                .is_some_and(|f| f.load(Ordering::Relaxed))
            {
                return Err(NativeTtsError::Cancelled);
            }
            let style = loaded
                .voices
                .resolve_style_vector(effective_voice, chunk.token_ids.len());
            let mut padded = Vec::with_capacity(chunk.token_ids.len() + 2);
            padded.push(0i64);
            padded.extend_from_slice(&chunk.token_ids);
            padded.push(0i64);

            let tokens_tensor =
                ort::value::Tensor::from_array(([1usize, padded.len()], padded)).map_err(|e| {
                    NativeTtsError::Backend(format!("Kokoro tokens tensor error: {e}"))
                })?;
            let style_tensor =
                ort::value::Tensor::from_array(([1usize, KOKORO_STYLE_DIM], style.to_vec()))
                    .map_err(|e| {
                        NativeTtsError::Backend(format!("Kokoro style tensor error: {e}"))
                    })?;
            let speed_tensor =
                ort::value::Tensor::from_array(([1usize], vec![effective_speed])).map_err(|e| {
                    NativeTtsError::Backend(format!("Kokoro speed tensor error: {e}"))
                })?;

            let outputs = loaded
                .session
                .run(ort::inputs![
                    "tokens" => tokens_tensor,
                    "style" => style_tensor,
                    "speed" => speed_tensor,
                ])
                .map_err(|e| NativeTtsError::Backend(format!("Kokoro inference failed: {e}")))?;

            let audio_val = outputs
                .get("audio")
                .ok_or_else(|| NativeTtsError::Backend("Kokoro returned no 'audio' output".into()))?;
            let (_shape, samples) = audio_val.try_extract_tensor::<f32>().map_err(|e| {
                NativeTtsError::Backend(format!("Kokoro audio extract failed: {e}"))
            })?;
            if !samples.is_empty() {
                let mut trimmed = trim_edge_silence(samples, KOKORO_ZH_SAMPLE_RATE);
                apply_micro_edge_fade(&mut trimmed, 192);
                pcm_segments.push((trimmed, chunk.pause_after_ms));
            }
        }

        let final_pcm = stitch_kokoro_segments(&pcm_segments, KOKORO_ZH_SAMPLE_RATE);
        if final_pcm.is_empty() {
            return Err(NativeTtsError::Backend(
                "Kokoro produced empty audio waveform".into(),
            ));
        }

        let rms = compute_rms(&final_pcm);
        let duration_ms = ((final_pcm.len() as u64 * 1000) / KOKORO_ZH_SAMPLE_RATE as u64) as u32;
        let wav_bytes = encode_pcm_f32_to_wav(&final_pcm, KOKORO_ZH_SAMPLE_RATE);
        Ok(KokoroSynthesisOutput {
            wav_bytes,
            sample_rate: KOKORO_ZH_SAMPLE_RATE,
            duration_ms,
            rms,
        })
    }

    #[cfg(not(feature = "ort-runtime"))]
    pub fn synthesize(
        &self,
        _text: &str,
        _voice_expr: &str,
        _speed: f32,
        _cancellation_flag: Option<Arc<AtomicBool>>,
    ) -> Result<KokoroSynthesisOutput> {
        Err(NativeTtsError::RuntimeUnsupported(
            "elaina-tts-native built without 'ort-runtime' feature".into(),
        ))
    }
}

fn trim_edge_silence(samples: &[f32], sample_rate: u32) -> Vec<f32> {
    let thresh = 0.0025f32;
    let pad = ((sample_rate as usize) * 20) / 1000; // 20 ms natural breathing margin
    let first = samples.iter().position(|&s| s.abs() > thresh);
    let last = samples.iter().rposition(|&s| s.abs() > thresh);
    match (first, last) {
        (Some(s), Some(e)) if e >= s => {
            let start = s.saturating_sub(pad);
            let end = (e + 1 + pad).min(samples.len());
            samples[start..end].to_vec()
        }
        _ => samples.to_vec(),
    }
}

fn apply_micro_edge_fade(samples: &mut [f32], fade_len: usize) {
    let n = fade_len.min(samples.len() / 2);
    if n == 0 {
        return;
    }
    for i in 0..n {
        let g = (i as f32 + 1.0) / (n as f32 + 1.0);
        samples[i] *= g;
        let tail = samples.len() - 1 - i;
        samples[tail] *= g;
    }
}

fn stitch_kokoro_segments(segments: &[(Vec<f32>, u32)], sample_rate: u32) -> Vec<f32> {
    if segments.is_empty() {
        return Vec::new();
    }
    if segments.len() == 1 {
        return segments[0].0.clone();
    }
    let crossfade_samples = ((sample_rate as usize) * 18) / 1000; // 18ms smooth OLA when pause == 0
    let mut out = segments[0].0.clone();
    let mut pending_pause_ms = segments[0].1;

    for (seg, next_pause_ms) in &segments[1..] {
        if seg.is_empty() {
            pending_pause_ms = pending_pause_ms.max(*next_pause_ms);
            continue;
        }
        if pending_pause_ms > 0 {
            let silence_samples = ((sample_rate as u64 * pending_pause_ms as u64) / 1000) as usize;
            out.resize(out.len() + silence_samples, 0.0);
            out.extend_from_slice(seg);
        } else {
            out = stitch_chunk_waveforms(&[out.as_slice(), seg.as_slice()], crossfade_samples);
        }
        pending_pause_ms = *next_pause_ms;
    }
    out
}

fn compute_rms(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum_sq: f64 = samples.iter().map(|&s| (s as f64) * (s as f64)).sum();
    (sum_sq / samples.len() as f64).sqrt() as f32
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

    #[test]
    fn numeral_verbalizer_and_rp_prosody_chunks_keep_short_dialogue_coherent() {
        assert_eq!(
            verbalize_numbers_and_normalize_rp("还有123步，成功率50%，温度18.5度。"),
            "还有一百二十三步，成功率百分之五十，温度十八点五度。"
        );
        assert_eq!(
            verbalize_numbers_and_normalize_rp("2026年，-5度，0.5秒"),
            "二零二六年，负五度，零点五秒"
        );
        assert_eq!(
            verbalize_numbers_and_normalize_rp("「别动……让我再看一会儿——好吗？」"),
            "「别动…让我再看一会儿—好吗？」"
        );

        // Short RP dialogue with ellipses/dashes/questions MUST stay ONE coherent inference chunk.
        let short_dialogue = split_rp_prosody_clauses(&verbalize_numbers_and_normalize_rp(
            "「唔……怎么样呀……表弟？」",
        ));
        assert_eq!(
            short_dialogue.len(),
            1,
            "short dialogue must not split into 2-4 char fragments: {short_dialogue:?}"
        );
        let medium_line = split_rp_prosody_clauses(&verbalize_numbers_and_normalize_rp(
            "「别动……让我再看一会儿——好吗？」她轻声说道。",
        ));
        assert_eq!(
            medium_line.len(),
            1,
            "single short paragraph should stay one coherent Kokoro inference: {medium_line:?}"
        );

        // Explicit newline paragraph break splits cleanly with 220ms pause.
        let two_paras = split_rp_prosody_clauses("进来吧。\n别站在门口。");
        assert_eq!(two_paras.len(), 2);
        assert_eq!(two_paras[0].1, 220);

        // Long paragraph >110 chars splits cleanly at sentence boundary.
        let long_text = format!("{}{}", "雨夜的灯火在石板路上轻轻摇曳，远处传来钟楼低沉的回响。".repeat(4), "她停下脚步回头望去。");
        let long_clauses = split_rp_prosody_clauses(&long_text);
        assert!(long_clauses.len() >= 2, "long paragraph should split safely: {long_clauses:?}");
    }

    #[test]
    fn voice_expression_parser_and_linear_blending_normalize_weights_accurately() {
        assert_eq!(KOKORO_SPEAKER_NAMES.len(), 103);
        assert_eq!(KOKORO_DEFAULT_DIALOGUE_VOICE, "zf_003");
        let parsed = parse_kokoro_voice_expression("zf_001*0.55+zf_003*0.45");
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].0, 3);
        assert_eq!(parsed[1].0, 5);
        assert!((parsed[0].1 - 0.55).abs() < 1e-5);
        assert!((parsed[1].1 - 0.45).abs() < 1e-5);

        // Unnormalized weights must normalize cleanly to sum = 1.0
        let unnorm = parse_kokoro_voice_expression("zf_001*2+zf_003*2");
        assert!((unnorm[0].1 - 0.5).abs() < 1e-5);
        assert!((unnorm[1].1 - 0.5).abs() < 1e-5);

        // Synthetic 6-speaker voice bank for exact linear blend math verification
        let slot_floats = KOKORO_MAX_PHONEME_TOKENS * KOKORO_STYLE_DIM;
        let mut floats = vec![0.0f32; 6 * slot_floats];
        let tok_len = 42usize;
        let base3 = (3 * KOKORO_MAX_PHONEME_TOKENS + tok_len) * KOKORO_STYLE_DIM;
        let base5 = (5 * KOKORO_MAX_PHONEME_TOKENS + tok_len) * KOKORO_STYLE_DIM;
        for d in 0..KOKORO_STYLE_DIM {
            floats[base3 + d] = 10.0;
            floats[base5 + d] = 20.0;
        }
        let mut bytes = Vec::with_capacity(floats.len() * 4);
        for f in floats {
            bytes.extend_from_slice(&f.to_le_bytes());
        }
        let bank = KokoroVoiceBank::from_le_bytes(&bytes).unwrap();
        let blended = bank.resolve_style_vector("zf_001*0.55+zf_003*0.45", tok_len);
        // 10 * 0.55 + 20 * 0.45 = 5.5 + 9.0 = 14.5
        for &v in &blended {
            assert!((v - 14.5).abs() < 1e-4, "expected 14.5, got {v}");
        }
    }

    #[test]
    fn lexicon_strips_quotes_and_applies_sandhi_and_neutral_particles() {
        let tokens = ", 3\n. 4\n! 5\n? 6\n— 9\n… 10\n\" 11\n“ 14\n” 15\n  16\n\
            ㄋ 73\nㄧ 127\nㄏ 88\nㄠ 108\nㄣ 121\nㄐ 89\n阴 151\nㄅ 30\nㄨ 134\nㄉ 40\n中 155\n\
            ㄍ 79\n我 168\nㄌ 74\nㄜ 140\nㄒ 93\n压 145\n1 171\n2 172\n3 169\n4 173\n5 170\n\
            h 50\nə 83\nl 54\nO 31\n";
        let zh = "你 ㄋ ㄧ 3\n好 ㄏ ㄠ 3\n很 ㄏ ㄣ 3\n紧 ㄐ 阴 3\n不 ㄅ ㄨ 4\n动 ㄉ 中 4\n一 ㄧ 1\n下 ㄒ 压 4\n过 ㄍ 我 4\n了 ㄌ ㄜ 4\n";
        let en = "hello h ə l O\n";
        let lex = KokoroLexicon::from_sources(tokens, zh, en).unwrap();
        assert_eq!(lex.space_id, 16);

        // 1. Quotes (`「」“”"`) must be stripped completely (no 11/14/15 tokens), keeping single chunk + `…`.
        let chunks = lex.text_to_chunks("「你好……hello.」");
        assert_eq!(chunks.len(), 1);
        let ids = &chunks[0].token_ids;
        assert!(!ids.contains(&11) && !ids.contains(&14) && !ids.contains(&15), "quotes must be stripped: {ids:?}");
        assert!(ids.contains(&10), "ellipsis token must be preserved");
        assert!(ids.contains(&50) && ids.contains(&4));

        // 2. 3rd-tone sandhi: `很(3)紧(3)` -> `很(2)紧(3)` (172 then 169).
        let hj = lex.text_to_chunks("很紧");
        assert_eq!(hj[0].token_ids, vec![88, 121, 172, 89, 151, 169]);

        // 3. `不` tone sandhi: `不(4)动(4)` -> `不(2)动(4)` (172 then 173).
        let bd = lex.text_to_chunks("不动");
        assert_eq!(bd[0].token_ids, vec![30, 134, 172, 40, 155, 173]);

        // 4. `一` tone sandhi: `一(1)下(4)` -> `一(2)下(4)` (172 then 173); `一(1)好(3)` -> `一(4)好(3)` (173 then 169).
        let yx = lex.text_to_chunks("一下");
        assert_eq!(yx[0].token_ids, vec![127, 172, 93, 145, 173]);
        let yh = lex.text_to_chunks("一好");
        assert_eq!(yh[0].token_ids, vec![127, 173, 88, 108, 169]);

        // 5. Standalone particles (`过`, `了`) convert trailing tone to neutral tone 5 (`170`).
        let gl = lex.text_to_chunks("动过了");
        // `动(4)` + `过(5)` + `了(5)`
        assert_eq!(gl[0].token_ids, vec![40, 155, 173, 79, 168, 170, 74, 140, 170]);
    }

    #[cfg(feature = "ort-runtime")]
    #[test]
    fn live_kokoro_zh_onnx_synthesizes_rp_chinese_and_voice_blend_when_bundle_present() {
        let project_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(|p| p.parent())
            .and_then(|p| p.parent())
            .expect("workspace parent")
            .to_path_buf();
        let status = discover_kokoro_zh_bundle(&project_root, None);
        if !status.ready {
            eprintln!(
                "[skip] KokoroZh bundle not present at {:?} (missing {:?})",
                status.searched_dirs, status.missing_files
            );
            return;
        }

        let engine = KokoroZhEngine::new(project_root, None);
        let text = "「别动……让我再看一会儿。」窗外的细雨还在下，温度大概只有18.5度，OK？";

        let t0 = std::time::Instant::now();
        let out_single = engine
            .synthesize(text, "zf_001", 1.0, None)
            .expect("Kokoro single-speaker synthesis failed");
        let cold_ms = t0.elapsed().as_millis();
        assert_eq!(out_single.sample_rate, 24_000);
        assert!(
            out_single.duration_ms > 500,
            "expected > 500ms WAV, got {}ms",
            out_single.duration_ms
        );
        assert!(
            out_single.rms > 0.005,
            "expected non-zero RMS amplitude, got {}",
            out_single.rms
        );
        assert_eq!(&out_single.wav_bytes[0..4], b"RIFF");
        assert_eq!(&out_single.wav_bytes[8..12], b"WAVE");

        let t1 = std::time::Instant::now();
        let out_blend = engine
            .synthesize(text, "zf_001*0.55+zf_003*0.45", 1.05, None)
            .expect("Kokoro voice-blend synthesis failed");
        let warm_ms = t1.elapsed().as_millis();
        let rtf = warm_ms as f64 / out_blend.duration_ms.max(1) as f64;
        assert_eq!(out_blend.sample_rate, 24_000);
        assert!(out_blend.duration_ms > 500);
        assert!(out_blend.rms > 0.005);
        assert_ne!(
            out_single.wav_bytes, out_blend.wav_bytes,
            "voice blend + speed should produce distinct audio"
        );
        println!(
            "KOKORO-ZH LIVE SMOKE: cold={}ms (dur={}ms, rms={:.4}) | warm_blend={}ms (dur={}ms, rtf={:.3}, rms={:.4}, wav_bytes={})",
            cold_ms,
            out_single.duration_ms,
            out_single.rms,
            warm_ms,
            out_blend.duration_ms,
            rtf,
            out_blend.rms,
            out_blend.wav_bytes.len()
        );

        assert!(engine.unload(), "unload should release loaded Kokoro session");
        assert!(!engine.is_loaded());
    }
}
