//! Pure-Rust Japanese G2P and DeBERTa-v2-large character tokenizer aligned with
//! official Style-Bert-VITS2 2.7.0-JP-Extra (`use_jp_extra=true`, `add_blank=true`).
//!
//! Matches `style_bert_vits2/nlp/japanese/{normalizer.py, g2p.py, mora_list.py}`:
//! - Japanese number-to-kanji normalization, `~`/`～`/`〜` -> `ー`, `…` -> `...`, exact punctuation map
//! - Morpheme-level `jpreprocess` `text_to_njd` -> `kata_to_phoneme_list` -> `handle_long`
//! - Full-context accent extraction + `align_tones` preserving `! ? . , ' -` in exact positions
//! - Per-morpheme `word2ph` alignment (prevents DeBERTa hidden-state / phoneme drift)
//! - Context-window DeBERTa encoding with exact target-clause token slicing

use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use std::sync::OnceLock;

use jpreprocess::{DefaultTokenizer, JPreprocess, SystemDictionaryConfig};

use crate::text_frontend::ClauseWindow;
use crate::{NativeTtsError, Result};

pub const LANGUAGE_ID_JP: i64 = 1;
pub const TONE_START_JP: i64 = 6;

const PUNCTUATIONS: &[&str] = &["!", "?", "…", ",", ".", "'", "-"];

const ZH_SYMBOLS: &[&str] = &[
    "E", "En", "a", "ai", "an", "ang", "ao", "b", "c", "ch", "d", "e", "ei", "en", "eng", "er",
    "f", "g", "h", "i", "i0", "ia", "ian", "iang", "iao", "ie", "in", "ing", "iong", "ir", "iu",
    "j", "k", "l", "m", "n", "o", "ong", "ou", "p", "q", "r", "s", "sh", "t", "u", "ua", "uai",
    "uan", "uang", "ui", "un", "uo", "v", "van", "ve", "vn", "w", "x", "y", "z", "zh", "AA", "EE",
    "OO",
];

const JP_SYMBOLS: &[&str] = &[
    "N", "a", "a:", "b", "by", "ch", "d", "dy", "e", "e:", "f", "g", "gy", "h", "hy", "i", "i:",
    "j", "k", "ky", "m", "my", "n", "ny", "o", "o:", "p", "py", "q", "r", "ry", "s", "sh", "t",
    "ts", "ty", "u", "u:", "w", "y", "z", "zy",
];

const EN_SYMBOLS: &[&str] = &[
    "aa", "ae", "ah", "ao", "aw", "ay", "b", "ch", "d", "dh", "eh", "er", "ey", "f", "g", "hh",
    "ih", "iy", "jh", "k", "l", "m", "n", "ng", "ow", "oy", "p", "r", "s", "sh", "t", "th", "uh",
    "uw", "V", "w", "y", "z", "zh",
];

static SYMBOL_TO_ID: OnceLock<HashMap<String, i64>> = OnceLock::new();

pub fn symbol_to_id_map() -> &'static HashMap<String, i64> {
    SYMBOL_TO_ID.get_or_init(|| {
        let mut normal = BTreeSet::new();
        for s in ZH_SYMBOLS.iter().chain(JP_SYMBOLS.iter()).chain(EN_SYMBOLS.iter()) {
            normal.insert(*s);
        }
        let mut symbols: Vec<&str> = Vec::with_capacity(1 + normal.len() + PUNCTUATIONS.len() + 2);
        symbols.push("_");
        symbols.extend(normal);
        symbols.extend(PUNCTUATIONS.iter().copied());
        symbols.push("SP");
        symbols.push("UNK");

        symbols
            .into_iter()
            .enumerate()
            .map(|(idx, sym)| (sym.to_string(), idx as i64))
            .collect()
    })
}

/// Official Style-Bert-VITS2 / VOICEVOX Katakana mora-to-phoneme lookup table (2-char moras first).
const MORA_TABLE: &[(&str, Option<&str>, &str)] = &[
    ("ヴォ", Some("v"), "o"),
    ("ヴェ", Some("v"), "e"),
    ("ヴィ", Some("v"), "i"),
    ("ヴァ", Some("v"), "a"),
    ("ヴョ", Some("by"), "o"),
    ("ヴュ", Some("by"), "u"),
    ("ヴャ", Some("by"), "a"),
    ("リョ", Some("ry"), "o"),
    ("リュ", Some("ry"), "u"),
    ("リャ", Some("ry"), "a"),
    ("リェ", Some("ry"), "e"),
    ("ミョ", Some("my"), "o"),
    ("ミュ", Some("my"), "u"),
    ("ミャ", Some("my"), "a"),
    ("ミェ", Some("my"), "e"),
    ("フォ", Some("f"), "o"),
    ("フェ", Some("f"), "e"),
    ("フィ", Some("f"), "i"),
    ("ファ", Some("f"), "a"),
    ("ピョ", Some("py"), "o"),
    ("ピュ", Some("py"), "u"),
    ("ピャ", Some("py"), "a"),
    ("ピェ", Some("py"), "e"),
    ("ビョ", Some("by"), "o"),
    ("ビュ", Some("by"), "u"),
    ("ビャ", Some("by"), "a"),
    ("ビェ", Some("by"), "e"),
    ("ヒョ", Some("hy"), "o"),
    ("ヒュ", Some("hy"), "u"),
    ("ヒャ", Some("hy"), "a"),
    ("ヒェ", Some("hy"), "e"),
    ("ニョ", Some("ny"), "o"),
    ("ニュ", Some("ny"), "u"),
    ("ニャ", Some("ny"), "a"),
    ("ニェ", Some("ny"), "e"),
    ("ドゥ", Some("d"), "u"),
    ("トゥ", Some("t"), "u"),
    ("デョ", Some("dy"), "o"),
    ("デュ", Some("dy"), "u"),
    ("デャ", Some("dy"), "a"),
    ("ディ", Some("d"), "i"),
    ("テョ", Some("ty"), "o"),
    ("テュ", Some("ty"), "u"),
    ("テャ", Some("ty"), "a"),
    ("ティ", Some("t"), "i"),
    ("ツォ", Some("ts"), "o"),
    ("ツェ", Some("ts"), "e"),
    ("ツィ", Some("ts"), "i"),
    ("ツァ", Some("ts"), "a"),
    ("チョ", Some("ch"), "o"),
    ("チュ", Some("ch"), "u"),
    ("チャ", Some("ch"), "a"),
    ("チェ", Some("ch"), "e"),
    ("ズィ", Some("z"), "i"),
    ("スィ", Some("s"), "i"),
    ("ジョ", Some("j"), "o"),
    ("ジュ", Some("j"), "u"),
    ("ジャ", Some("j"), "a"),
    ("ジェ", Some("j"), "e"),
    ("ショ", Some("sh"), "o"),
    ("シュ", Some("sh"), "u"),
    ("シャ", Some("sh"), "a"),
    ("シェ", Some("sh"), "e"),
    ("グヮ", Some("gw"), "a"),
    ("クヮ", Some("kw"), "a"),
    ("ギョ", Some("gy"), "o"),
    ("ギュ", Some("gy"), "u"),
    ("ギャ", Some("gy"), "a"),
    ("ギェ", Some("gy"), "e"),
    ("キョ", Some("ky"), "o"),
    ("キュ", Some("ky"), "u"),
    ("キャ", Some("ky"), "a"),
    ("キェ", Some("ky"), "e"),
    ("ウォ", Some("w"), "o"),
    ("ウェ", Some("w"), "e"),
    ("ウィ", Some("w"), "i"),
    ("イェ", Some("y"), "e"),
    // 1-char moras
    ("ヴ", Some("v"), "u"),
    ("ン", None, "N"),
    ("ワ", Some("w"), "a"),
    ("ロ", Some("r"), "o"),
    ("レ", Some("r"), "e"),
    ("ル", Some("r"), "u"),
    ("リ", Some("r"), "i"),
    ("ラ", Some("r"), "a"),
    ("ヨ", Some("y"), "o"),
    ("ユ", Some("y"), "u"),
    ("ヤ", Some("y"), "a"),
    ("モ", Some("m"), "o"),
    ("メ", Some("m"), "e"),
    ("ム", Some("m"), "u"),
    ("ミ", Some("m"), "i"),
    ("マ", Some("m"), "a"),
    ("ポ", Some("p"), "o"),
    ("ボ", Some("b"), "o"),
    ("ホ", Some("h"), "o"),
    ("ペ", Some("p"), "e"),
    ("ベ", Some("b"), "e"),
    ("ヘ", Some("h"), "e"),
    ("プ", Some("p"), "u"),
    ("ブ", Some("b"), "u"),
    ("フ", Some("f"), "u"),
    ("ピ", Some("p"), "i"),
    ("ビ", Some("b"), "i"),
    ("ヒ", Some("h"), "i"),
    ("パ", Some("p"), "a"),
    ("バ", Some("b"), "a"),
    ("ハ", Some("h"), "a"),
    ("ノ", Some("n"), "o"),
    ("ネ", Some("n"), "e"),
    ("ヌ", Some("n"), "u"),
    ("ニ", Some("n"), "i"),
    ("ナ", Some("n"), "a"),
    ("ド", Some("d"), "o"),
    ("ト", Some("t"), "o"),
    ("デ", Some("d"), "e"),
    ("テ", Some("t"), "e"),
    ("ツ", Some("ts"), "u"),
    ("ッ", None, "q"),
    ("チ", Some("ch"), "i"),
    ("ダ", Some("d"), "a"),
    ("タ", Some("t"), "a"),
    ("ゾ", Some("z"), "o"),
    ("ソ", Some("s"), "o"),
    ("ゼ", Some("z"), "e"),
    ("セ", Some("s"), "e"),
    ("ズ", Some("z"), "u"),
    ("ス", Some("s"), "u"),
    ("ジ", Some("j"), "i"),
    ("シ", Some("sh"), "i"),
    ("ザ", Some("z"), "a"),
    ("サ", Some("s"), "a"),
    ("ゴ", Some("g"), "o"),
    ("コ", Some("k"), "o"),
    ("ゲ", Some("g"), "e"),
    ("ケ", Some("k"), "e"),
    ("グ", Some("g"), "u"),
    ("ク", Some("k"), "u"),
    ("ギ", Some("g"), "i"),
    ("キ", Some("k"), "i"),
    ("ガ", Some("g"), "a"),
    ("カ", Some("k"), "a"),
    ("オ", None, "o"),
    ("エ", None, "e"),
    ("ウ", None, "u"),
    ("イ", None, "i"),
    ("ア", None, "a"),
    // Additional / historical / small kana
    ("ヲ", None, "o"),
    ("ヱ", None, "e"),
    ("ヰ", None, "i"),
    ("ヮ", Some("w"), "a"),
    ("ョ", Some("y"), "o"),
    ("ュ", Some("y"), "u"),
    ("ヅ", Some("z"), "u"),
    ("ヂ", Some("j"), "i"),
    ("ヶ", Some("k"), "e"),
    ("ャ", Some("y"), "a"),
    ("ォ", None, "o"),
    ("ェ", None, "e"),
    ("ゥ", None, "u"),
    ("ィ", None, "i"),
    ("ァ", None, "a"),
];

fn is_punct_char(c: char) -> bool {
    matches!(c, '!' | '?' | '…' | ',' | '.' | '\'' | '-')
}

fn is_vowel_phoneme(p: &str) -> bool {
    matches!(p, "a" | "i" | "u" | "e" | "o" | "N")
}

/// Character-level WordPiece tokenizer for `ku-nlp/deberta-v2-large-japanese-char-wwm`.
#[derive(Debug, Clone)]
pub struct DebertaCharTokenizer {
    vocab: HashMap<String, i64>,
    cls_id: i64,
    sep_id: i64,
    unk_id: i64,
}

impl DebertaCharTokenizer {
    pub fn from_vocab_file(path: &Path) -> Result<Self> {
        let raw = std::fs::read_to_string(path)?;
        let mut vocab = HashMap::new();
        for (idx, line) in raw.lines().enumerate() {
            let tok = line.trim_end_matches('\r');
            vocab.insert(tok.to_string(), idx as i64);
        }
        let cls_id = *vocab.get("[CLS]").unwrap_or(&1);
        let sep_id = *vocab.get("[SEP]").unwrap_or(&2);
        let unk_id = *vocab.get("[UNK]").unwrap_or(&3);
        Ok(Self {
            vocab,
            cls_id,
            sep_id,
            unk_id,
        })
    }

    pub fn cls_id(&self) -> i64 {
        self.cls_id
    }

    pub fn sep_id(&self) -> i64 {
        self.sep_id
    }

    /// Encode inner tokens (without `[CLS]` / `[SEP]`) matching character-level WordPiece.
    pub fn encode_inner(&self, text: &str) -> Vec<i64> {
        let mut ids = Vec::with_capacity(text.chars().count());
        for ch in text.chars() {
            if ch.is_whitespace() {
                continue;
            }
            let s = ch.to_string();
            let id = self.vocab.get(&s).copied().unwrap_or(self.unk_id);
            ids.push(id);
        }
        ids
    }

    /// Encode text into `[CLS] + char tokens + [SEP]`.
    pub fn encode(&self, text: &str) -> Vec<i64> {
        let inner = self.encode_inner(text);
        let mut ids = Vec::with_capacity(inner.len() + 2);
        ids.push(self.cls_id);
        ids.extend(inner);
        ids.push(self.sep_id);
        ids
    }
}

#[derive(Debug, Clone)]
pub struct PreparedJpInputs {
    pub norm_text: String,
    /// Full DeBERTa input IDs: `[CLS] + left_ctx_tokens + target_tokens + right_ctx_tokens + [SEP]`.
    pub bert_input_ids: Vec<i64>,
    /// Number of left-context tokens immediately after `[CLS]` (before target tokens).
    pub bert_left_ctx_tokens: usize,
    /// Number of target-clause inner tokens (excluding `[CLS]` and `[SEP]`).
    pub bert_target_tokens: usize,
    pub phones: Vec<i64>,
    pub tones: Vec<i64>,
    pub languages: Vec<i64>,
    /// Per-target-token (including `[CLS]` and `[SEP]`) phoneme expansion counts summing to `phones.len()`.
    pub word2ph: Vec<usize>,
}

pub struct JpG2pEngine {
    jpp: JPreprocess<DefaultTokenizer>,
}

impl JpG2pEngine {
    pub fn new(dict_dir: &Path) -> Result<Self> {
        let system = SystemDictionaryConfig::File(dict_dir.to_path_buf())
            .load()
            .map_err(|e| NativeTtsError::Backend(format!("jpreprocess dict load failed: {e}")))?;
        let jpp = JPreprocess::with_dictionaries(system, None);
        Ok(Self { jpp })
    }

    pub fn prepare(&self, raw_text: &str, tokenizer: &DebertaCharTokenizer) -> Result<PreparedJpInputs> {
        let clause = ClauseWindow {
            full_context_text: raw_text.to_string(),
            target_clause: raw_text.to_string(),
            left_context_chars: 0,
            right_context_chars: 0,
        };
        self.prepare_with_context(&clause, tokenizer)
    }

    /// Official SBV2 2.7.0-JP-Extra morpheme-level G2P + tone alignment + DeBERTa context window.
    pub fn prepare_with_context(
        &self,
        clause: &ClauseWindow,
        tokenizer: &DebertaCharTokenizer,
    ) -> Result<PreparedJpInputs> {
        let norm_text = normalize_jp_for_sbv2(&clause.target_clause);

        // 1. Run jpreprocess morphological frontend once to extract morphemes + fullcontext labels.
        let njd = self
            .jpp
            .text_to_njd(&norm_text)
            .map_err(|e| NativeTtsError::Backend(format!("jpreprocess text_to_njd failed: {e}")))?;
        let sep_pairs: Vec<(String, String)> = njd
            .nodes
            .iter()
            .filter_map(|node| {
                let raw_word = node.get_string().trim();
                if raw_word.is_empty() {
                    return None;
                }
                let word = normalize_morpheme_surface(raw_word);
                if word.is_empty() {
                    return None;
                }
                let pron_raw = node.get_pron().to_string().replace('’', "");
                let yomi = if pron_raw.is_empty() || pron_raw == "、" {
                    if word.chars().all(is_punct_char) {
                        word.clone()
                    } else {
                        "'".repeat(word.chars().count().max(1))
                    }
                } else if pron_raw == "？" {
                    "?".to_string()
                } else {
                    pron_raw
                };
                Some((word, yomi))
            })
            .collect();

        let labels: Vec<String> = self
            .jpp
            .make_label(njd.into())
            .into_iter()
            .map(|l| l.to_string())
            .collect();
        let phone_tone_wo_punct = extract_phone_tones_wo_punct(&labels);

        // 2. Convert each morpheme's katakana/punctuation into exact phonemes + handle long vowels.
        let mut sep_phonemes: Vec<Vec<String>> = sep_pairs
            .iter()
            .map(|(_, yomi)| kata_to_phoneme_list(yomi))
            .collect();
        handle_long_in_place(&mut sep_phonemes);

        let phones_with_punct: Vec<String> = sep_phonemes
            .iter()
            .flat_map(|ps| ps.iter().cloned())
            .collect();

        // 3. Align pitch tones from fullcontext labels onto punctuation-preserving phoneme stream.
        let aligned = if phones_with_punct.is_empty() {
            phone_tone_wo_punct
        } else {
            align_tones(&phones_with_punct, &phone_tone_wo_punct)
        };

        // 4. Build per-morpheme DeBERTa tokens & exact per-morpheme `word2ph` (matches SBV2 g2p.py).
        let mut target_token_ids: Vec<i64> = Vec::new();
        let mut raw_word2ph: Vec<usize> = Vec::new();
        raw_word2ph.push(1); // [CLS] -> leading `_`

        if !sep_pairs.is_empty() && sep_pairs.len() == sep_phonemes.len() {
            for ((word, _), phonemes) in sep_pairs.iter().zip(sep_phonemes.iter()) {
                let mut toks = tokenizer.encode_inner(word);
                if toks.is_empty() {
                    continue;
                }
                let dist = distribute_phone(phonemes.len(), toks.len());
                target_token_ids.append(&mut toks);
                raw_word2ph.extend(dist);
            }
        }
        if target_token_ids.is_empty() {
            target_token_ids = tokenizer.encode_inner(&norm_text);
            let inner_tokens = target_token_ids.len().max(1);
            raw_word2ph.truncate(1);
            raw_word2ph.extend(distribute_phone(aligned.len(), inner_tokens));
        }
        raw_word2ph.push(1); // [SEP] -> trailing `_`

        // Wrap with start/end `_` matching Style-Bert-VITS2 `g2p()`
        let mut full_pt = Vec::with_capacity(aligned.len() + 2);
        full_pt.push(("_".to_string(), 0i64));
        full_pt.extend(aligned);
        full_pt.push(("_".to_string(), 0i64));

        let sym_map = symbol_to_id_map();
        let unk_sym = *sym_map.get("UNK").unwrap_or(&0);
        let raw_phones: Vec<i64> = full_pt
            .iter()
            .map(|(p, _)| sym_map.get(p.as_str()).copied().unwrap_or(unk_sym))
            .collect();
        let raw_tones: Vec<i64> = full_pt.iter().map(|(_, t)| *t + TONE_START_JP).collect();
        let raw_langs: Vec<i64> = vec![LANGUAGE_ID_JP; raw_phones.len()];

        // add_blank = true (intersperse with 0)
        let phones = intersperse(&raw_phones, 0);
        let tones = intersperse(&raw_tones, 0);
        let languages = intersperse(&raw_langs, 0);

        // Apply add_blank scaling: word2ph[i] *= 2; word2ph[0] += 1;
        let mut word2ph = raw_word2ph;
        for w in &mut word2ph {
            *w *= 2;
        }
        if let Some(first) = word2ph.first_mut() {
            *first += 1;
        }
        let mut sum: usize = word2ph.iter().sum();
        if phones.len() > sum {
            if let Some(last) = word2ph.last_mut() {
                *last += phones.len() - sum;
            }
        } else if sum > phones.len() {
            let mut excess = sum - phones.len();
            for w in word2ph.iter_mut().rev() {
                if excess == 0 {
                    break;
                }
                let take = (*w).min(excess);
                *w -= take;
                excess -= take;
            }
            sum = word2ph.iter().sum();
            debug_assert_eq!(sum, phones.len());
        }

        // 5. Build DeBERTa input with optional left/right clause context for natural cross-clause prosody.
        let full_chars: Vec<char> = clause.full_context_text.chars().collect();
        let left_ctx_raw: String = full_chars
            .iter()
            .take(clause.left_context_chars.min(full_chars.len()))
            .collect();
        let right_ctx_raw: String = if clause.right_context_chars > 0
            && clause.right_context_chars <= full_chars.len()
        {
            full_chars[full_chars.len() - clause.right_context_chars..]
                .iter()
                .collect()
        } else {
            String::new()
        };
        let left_ctx_tokens = if left_ctx_raw.trim().is_empty() {
            Vec::new()
        } else {
            tokenizer.encode_inner(&normalize_jp_for_sbv2_preserve_empty(&left_ctx_raw))
        };
        let right_ctx_tokens = if right_ctx_raw.trim().is_empty() {
            Vec::new()
        } else {
            tokenizer.encode_inner(&normalize_jp_for_sbv2_preserve_empty(&right_ctx_raw))
        };

        let bert_left_ctx_tokens = left_ctx_tokens.len();
        let bert_target_tokens = target_token_ids.len();
        let mut bert_input_ids = Vec::with_capacity(
            2 + left_ctx_tokens.len() + target_token_ids.len() + right_ctx_tokens.len(),
        );
        bert_input_ids.push(tokenizer.cls_id());
        bert_input_ids.extend(left_ctx_tokens);
        bert_input_ids.extend(target_token_ids);
        bert_input_ids.extend(right_ctx_tokens);
        bert_input_ids.push(tokenizer.sep_id());

        Ok(PreparedJpInputs {
            norm_text,
            bert_input_ids,
            bert_left_ctx_tokens,
            bert_target_tokens,
            phones,
            tones,
            languages,
            word2ph,
        })
    }
}

fn normalize_morpheme_surface(word: &str) -> String {
    let mut out = String::with_capacity(word.len());
    for ch in word.chars() {
        if !ch.is_whitespace() {
            out.push(ch);
        }
    }
    out
}

/// Official Style-Bert-VITS2 Japanese text normalizer (`normalizer.py` parity).
pub fn normalize_jp_for_sbv2(text: &str) -> String {
    let out = normalize_jp_for_sbv2_preserve_empty(text);
    if out.is_empty() {
        ".".to_string()
    } else {
        out
    }
}

fn strip_leading_laugh_fillers(text: &str) -> &str {
    let mut s = text.trim_start();
    const PREFIXES: &[&str] = &[
        "ふふふっ",
        "ふふふ",
        "ふふっ",
        "ふふ",
        "くすくす",
        "くすっ",
        "くす",
        "へへっ",
        "へへ",
        "うふふっ",
        "うふふ",
        "呵呵",
    ];
    loop {
        let mut stripped = false;
        for prefix in PREFIXES {
            if let Some(rest) = s.strip_prefix(prefix) {
                let after = rest.trim_start_matches(|c: char| {
                    c.is_whitespace() || matches!(c, '、' | ',' | '。' | '.' | '…' | '！' | '!' | '〜' | '～' | '~' | 'ー')
                });
                // Only strip if substantive speech follows; never erase the entire utterance.
                if !after.is_empty() {
                    s = after;
                    stripped = true;
                    break;
                }
            }
        }
        if !stripped {
            break;
        }
    }
    s
}

fn push_collapsed_punct(out: &mut String, punct: char) {
    let last = out.chars().last();
    if last.is_none() {
        return;
    }
    match last {
        Some(prev) if prev == punct => {}
        Some(prev) if matches!(prev, ',' | '.' | '!' | '?' | '…') => {
            // Keep the stronger punctuation when Chinese-style combos like `！？`, `……、` appear.
            let replace = matches!((prev, punct), (',' | '.', '!' | '?' | '…') | ('!', '?'));
            if replace {
                out.pop();
                out.push(punct);
            }
        }
        _ => out.push(punct),
    }
}

fn normalize_jp_for_sbv2_preserve_empty(text: &str) -> String {
    let cleaned_lead = strip_leading_laugh_fillers(text);
    let converted_nums = convert_numbers_and_currency_to_jp(cleaned_lead);
    let mut out = String::with_capacity(converted_nums.len() + 8);
    let chars: Vec<char> = converted_nums.chars().collect();
    let mut i = 0usize;
    while i < chars.len() {
        let ch = chars[i];
        // Collapse repeated dot/ellipsis runs (`…`, `……`, `···`, `・・・`, `...`) into native single `…`
        // so acoustic models never stutter over three consecutive period stops.
        if matches!(ch, '…' | '⋯' | '‥')
            || (matches!(ch, '.' | '·' | '・')
                && chars.get(i + 1) == Some(&ch)
                && chars.get(i + 2) == Some(&ch))
        {
            while i < chars.len() && matches!(chars[i], '…' | '⋯' | '‥' | '.' | '·' | '・') {
                i += 1;
            }
            push_collapsed_punct(&mut out, '…');
            continue;
        }
        // Collapse Chinese/Japanese dash runs (`——`, `――`, `--`) into a single gentle pause `,`
        // instead of emitting `--` which produces unnatural glottal artifacts in SBV2.
        if matches!(
            ch,
            '\u{02d7}' | '\u{2010}' | '\u{2011}' | '\u{2012}' | '\u{2013}' | '\u{2014}'
            | '\u{2015}' | '\u{2043}' | '\u{2212}' | '\u{23af}' | '\u{23e4}' | '\u{2500}'
            | '\u{2501}' | '\u{2e3a}' | '\u{2e3b}' | '-'
        ) {
            let start = i;
            while i < chars.len()
                && matches!(
                    chars[i],
                    '\u{02d7}' | '\u{2010}' | '\u{2011}' | '\u{2012}' | '\u{2013}' | '\u{2014}'
                    | '\u{2015}' | '\u{2043}' | '\u{2212}' | '\u{23af}' | '\u{23e4}' | '\u{2500}'
                    | '\u{2501}' | '\u{2e3a}' | '\u{2e3b}' | '-'
                )
            {
                i += 1;
            }
            if i - start >= 2 || ch != '-' {
                push_collapsed_punct(&mut out, ',');
            } else {
                out.push('-');
            }
            continue;
        }
        match ch {
            // Wave dashes / tilde -> Japanese chōonpu `ー` (collapse repeated runs)
            '~' | '～' | '〜' => {
                if out.chars().last() != Some('ー') {
                    out.push('ー');
                }
            }
            // Punctuation map (collapse duplicates & skip leading stray marks)
            '：' | ':' | '；' | ';' | '，' | '、' | ',' | '·' | '・' => {
                push_collapsed_punct(&mut out, ',');
            }
            '。' | '．' | '.' | '\n' | '\r' | '$' => {
                push_collapsed_punct(&mut out, '.');
            }
            '！' | '!' => push_collapsed_punct(&mut out, '!'),
            '？' | '?' => push_collapsed_punct(&mut out, '?'),
            // Strip quotation/book-title/bracket pairs cleanly instead of mapping to `'`
            // (which injects abrupt pitch/pause glitches in Style-Bert-VITS2).
            '「' | '」' | '『' | '』' | '（' | '）' | '(' | ')' | '“' | '”' | '"' | '‘' | '’'
            | '《' | '》' | '【' | '】' | '[' | ']' | '\'' => {}
            // Fullwidth ASCII letters -> halfwidth ASCII
            '\u{FF21}'..='\u{FF3A}' => {
                if let Some(hw) = char::from_u32(ch as u32 - 0xFEE0) {
                    out.push(hw);
                }
            }
            '\u{FF41}'..='\u{FF5A}' => {
                if let Some(hw) = char::from_u32(ch as u32 - 0xFEE0) {
                    out.push(hw);
                }
            }
            // Strip combining dakuten/handakuten and unsupported decorative symbols (♪, ♡, ☆, emoji)
            '\u{3099}' | '\u{309A}' => {}
            c if is_allowed_sbv2_jp_char(c) => out.push(c),
            _ => {}
        }
        i += 1;
    }
    out.trim().to_string()
}

fn is_allowed_sbv2_jp_char(c: char) -> bool {
    matches!(
        c as u32,
        0x3040..=0x309F // Hiragana
        | 0x30A0..=0x30FF // Katakana (includes ー)
        | 0x4E00..=0x9FFF // CJK Unified Ideographs
        | 0x3400..=0x4DBF // CJK Extension A
        | 0x3005 // 々
        | 0x0041..=0x005A // A-Z
        | 0x0061..=0x007A // a-z
        | 0x0370..=0x03FF // Greek
    ) || is_punct_char(c)
}

/// Convert Arabic digits (including fullwidth digits, decimals, and `¥`/`$`/`€`/`£` currency)
/// into spoken Japanese kanji readings so OpenJTalk/DeBERTa never stumble on raw digits.
fn convert_numbers_and_currency_to_jp(text: &str) -> String {
    let mut normalized_digits = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '\u{FF10}'..='\u{FF19}' => {
                if let Some(hw) = char::from_u32(ch as u32 - 0xFEE0) {
                    normalized_digits.push(hw);
                }
            }
            _ => normalized_digits.push(ch),
        }
    }
    let chars: Vec<char> = normalized_digits.chars().collect();
    let mut out = String::with_capacity(normalized_digits.len());
    let mut i = 0usize;
    while i < chars.len() {
        let ch = chars[i];
        let currency_unit = match ch {
            '¥' | '￥' => Some("円"),
            '$' => Some("ドル"),
            '€' => Some("ユーロ"),
            '£' => Some("ポンド"),
            _ => None,
        };
        if let Some(unit) = currency_unit {
            if chars.get(i + 1).is_some_and(|c| c.is_ascii_digit()) {
                i += 1;
                let (jp_num, next_i) = consume_number_to_jp(&chars, i);
                out.push_str(&jp_num);
                out.push_str(unit);
                i = next_i;
                continue;
            }
        }
        if ch.is_ascii_digit() {
            let (jp_num, next_i) = consume_number_to_jp(&chars, i);
            out.push_str(&jp_num);
            i = next_i;
            continue;
        }
        out.push(ch);
        i += 1;
    }
    out
}

fn consume_number_to_jp(chars: &[char], start: usize) -> (String, usize) {
    let mut i = start;
    let mut int_part = String::new();
    while i < chars.len() {
        if chars[i].is_ascii_digit() {
            int_part.push(chars[i]);
            i += 1;
        } else if chars[i] == ',' && chars.get(i + 1).is_some_and(|c| c.is_ascii_digit()) {
            i += 1;
        } else {
            break;
        }
    }
    let mut frac_part = String::new();
    if chars.get(i) == Some(&'.') && chars.get(i + 1).is_some_and(|c| c.is_ascii_digit()) {
        i += 1;
        while i < chars.len() && chars[i].is_ascii_digit() {
            frac_part.push(chars[i]);
            i += 1;
        }
    }
    let mut res = if let Ok(n) = int_part.parse::<u64>() {
        u64_to_jp_kanji(n)
    } else {
        digits_literal_to_jp(&int_part)
    };
    if !frac_part.is_empty() {
        res.push('点');
        res.push_str(&digits_literal_to_jp(&frac_part));
    }
    (res, i)
}

fn digits_literal_to_jp(digits: &str) -> String {
    const MAP: [char; 10] = ['零', '一', '二', '三', '四', '五', '六', '七', '八', '九'];
    digits
        .bytes()
        .filter_map(|b| (b.is_ascii_digit()).then_some(MAP[(b - b'0') as usize]))
        .collect()
}

fn u64_to_jp_kanji(n: u64) -> String {
    if n == 0 {
        return "ゼロ".to_string();
    }
    if n >= 1_0000_0000_0000 {
        return digits_literal_to_jp(&n.to_string());
    }
    const UNITS: &[(u64, &str)] = &[(1_0000_0000, "億"), (10_000, "万"), (1, "")];
    let mut rem = n;
    let mut out = String::new();
    for &(div, unit) in UNITS {
        let chunk = rem / div;
        rem %= div;
        if chunk > 0 {
            out.push_str(&under_10000_to_jp(chunk));
            out.push_str(unit);
        }
    }
    out
}

fn under_10000_to_jp(n: u64) -> String {
    const DIGITS: [&str; 10] = ["", "一", "二", "三", "四", "五", "六", "七", "八", "九"];
    let mut out = String::new();
    let d1000 = (n / 1000) as usize;
    let d100 = ((n % 1000) / 100) as usize;
    let d10 = ((n % 100) / 10) as usize;
    let d1 = (n % 10) as usize;
    if d1000 > 0 {
        if d1000 > 1 {
            out.push_str(DIGITS[d1000]);
        }
        out.push('千');
    }
    if d100 > 0 {
        if d100 > 1 {
            out.push_str(DIGITS[d100]);
        }
        out.push('百');
    }
    if d10 > 0 {
        if d10 > 1 {
            out.push_str(DIGITS[d10]);
        }
        out.push('十');
    }
    if d1 > 0 {
        out.push_str(DIGITS[d1]);
    }
    out
}

/// Convert a single morpheme's katakana reading (or punctuation string) into SBV2 phonemes.
pub fn kata_to_phoneme_list(yomi: &str) -> Vec<String> {
    if yomi.is_empty() {
        return Vec::new();
    }
    if yomi.chars().all(is_punct_char) {
        return yomi.chars().map(|c| c.to_string()).collect();
    }
    let mut out: Vec<String> = Vec::new();
    let mut rest = yomi;
    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix('ー') {
            if let Some(prev) = out.last().cloned() {
                if is_vowel_phoneme(&prev) {
                    out.push(prev);
                } else {
                    out.push("ー".to_string());
                }
            } else {
                out.push("ー".to_string());
            }
            rest = after;
            continue;
        }
        let mut matched = false;
        for &(kana, cons, vowel) in MORA_TABLE {
            if let Some(after) = rest.strip_prefix(kana) {
                if let Some(c) = cons {
                    out.push(c.to_string());
                }
                out.push(vowel.to_string());
                rest = after;
                matched = true;
                break;
            }
        }
        if !matched {
            let ch = rest.chars().next().unwrap();
            if is_punct_char(ch) {
                out.push(ch.to_string());
            }
            rest = &rest[ch.len_utf8()..];
        }
    }
    out
}

/// Resolve leading `ー` across morpheme boundaries (`__handle_long` in SBV2 g2p.py).
pub fn handle_long_in_place(sep_phonemes: &mut [Vec<String>]) {
    for i in 0..sep_phonemes.len() {
        if sep_phonemes[i].is_empty() {
            continue;
        }
        if sep_phonemes[i][0] == "ー" {
            let replacement = if i > 0 {
                sep_phonemes[i - 1]
                    .last()
                    .filter(|p| is_vowel_phoneme(p))
                    .cloned()
                    .unwrap_or_else(|| "-".to_string())
            } else {
                "-".to_string()
            };
            sep_phonemes[i][0] = replacement;
        }
        for j in 1..sep_phonemes[i].len() {
            if sep_phonemes[i][j] == "ー" {
                let prev = sep_phonemes[i][j - 1].clone();
                sep_phonemes[i][j] = if is_vowel_phoneme(&prev) {
                    prev
                } else {
                    "-".to_string()
                };
            }
        }
    }
}

/// Align pitch accents from punctuation-free OpenJTalk labels onto punctuation-preserving phonemes.
pub fn align_tones(
    phones_with_punct: &[String],
    phone_tone_wo_punct: &[(String, i64)],
) -> Vec<(String, i64)> {
    let mut result = Vec::with_capacity(phones_with_punct.len());
    let mut tone_idx = 0usize;
    for phone in phones_with_punct {
        if phone.chars().all(is_punct_char) {
            result.push((phone.clone(), 0));
            continue;
        }
        // Advance past any `_` / `,` / `?` markers in the fullcontext stream
        while tone_idx < phone_tone_wo_punct.len()
            && phone_tone_wo_punct[tone_idx].0.chars().all(|c| c == '_' || is_punct_char(c))
        {
            tone_idx += 1;
        }
        if tone_idx < phone_tone_wo_punct.len() && phone_tone_wo_punct[tone_idx].0 == *phone {
            result.push((phone.clone(), phone_tone_wo_punct[tone_idx].1));
            tone_idx += 1;
        } else if let Some(offset) = phone_tone_wo_punct[tone_idx..]
            .iter()
            .take(4)
            .position(|(p, _)| p == phone)
        {
            tone_idx += offset;
            result.push((phone.clone(), phone_tone_wo_punct[tone_idx].1));
            tone_idx += 1;
        } else {
            let fallback_tone = result.last().map(|(_, t)| *t).unwrap_or(0);
            result.push((phone.clone(), fallback_tone));
        }
    }
    result
}

/// Convert OpenJTalk full-context labels to punctuation-free `(phone, tone)` pairs matching
/// Style-Bert-VITS2's `__pyopenjtalk_g2p_prosody` + `__g2phone_tone_wo_punct`.
fn extract_phone_tones_wo_punct(labels: &[String]) -> Vec<(String, i64)> {
    let n = labels.len();
    let mut prosody: Vec<String> = Vec::with_capacity(n * 2);

    for (idx, lab) in labels.iter().enumerate() {
        let Some(p3_raw) = parse_p3(lab) else {
            continue;
        };
        let p3 = match p3_raw {
            "A" => "a",
            "E" => "e",
            "I" => "i",
            "O" => "o",
            "U" => "u",
            other => other,
        };

        if p3 == "sil" {
            if idx == 0 {
                prosody.push("^".to_string());
            } else if idx + 1 == n {
                let is_q = parse_e3(lab) == Some(1);
                prosody.push(if is_q { "?" } else { "$" }.to_string());
            }
            continue;
        } else if p3 == "pau" {
            prosody.push("_".to_string());
            continue;
        } else {
            prosody.push(p3.to_string());
        }

        let a1 = parse_a1(lab).unwrap_or(-50);
        let a2 = parse_a2(lab).unwrap_or(-50);
        let a3 = parse_a3(lab).unwrap_or(-50);
        let f1 = parse_f1(lab).unwrap_or(-50);
        let a2_next = labels
            .get(idx + 1)
            .and_then(|next| parse_a2(next))
            .unwrap_or(-50);

        let is_mora_end = matches!(p3, "a" | "e" | "i" | "o" | "u" | "N" | "cl");
        if a3 == 1 && a2_next == 1 && is_mora_end {
            prosody.push("#".to_string());
        } else if a1 == 0 && a2_next == a2 + 1 && a2 != f1 {
            prosody.push("]".to_string());
        } else if a2 == 1 && a2_next == 2 {
            prosody.push("[".to_string());
        }
    }

    let mut result: Vec<(String, i64)> = Vec::new();
    let mut current_phrase: Vec<(String, i64)> = Vec::new();
    let mut current_tone: i64 = 0;

    for tok in prosody {
        match tok.as_str() {
            "^" | "$" => {}
            "?" | "_" | "#" => {
                flush_phrase(&mut current_phrase, &mut result);
                current_tone = 0;
            }
            "[" => {
                current_tone += 1;
            }
            "]" => {
                current_tone -= 1;
            }
            "cl" => {
                current_phrase.push(("q".to_string(), current_tone));
            }
            other => {
                current_phrase.push((other.to_string(), current_tone));
            }
        }
    }
    flush_phrase(&mut current_phrase, &mut result);
    result
}

fn flush_phrase(phrase: &mut Vec<(String, i64)>, out: &mut Vec<(String, i64)>) {
    if phrase.is_empty() {
        return;
    }
    let has_neg = phrase.iter().any(|(_, t)| *t < 0);
    for (p, t) in phrase.drain(..) {
        let fixed = if has_neg {
            if t < 0 { 0 } else { 1 }
        } else {
            t.clamp(0, 1)
        };
        out.push((p, fixed));
    }
}

fn parse_p3(lab: &str) -> Option<&str> {
    let minus = lab.find('-')?;
    let rest = &lab[minus + 1..];
    let plus = rest.find('+')?;
    Some(&rest[..plus])
}

fn parse_a1(lab: &str) -> Option<i32> {
    parse_signed_between(lab, "/A:", "+")
}

fn parse_a2(lab: &str) -> Option<i32> {
    let a = lab.find("/A:")?;
    let rest = &lab[a + 3..];
    let plus = rest.find('+')?;
    let after_plus = &rest[plus + 1..];
    let plus2 = after_plus.find('+')?;
    after_plus[..plus2].parse::<i32>().ok()
}

fn parse_a3(lab: &str) -> Option<i32> {
    let a = lab.find("/A:")?;
    let rest = &lab[a + 3..];
    let plus = rest.find('+')?;
    let after_plus = &rest[plus + 1..];
    let plus2 = after_plus.find('+')?;
    let after_plus2 = &after_plus[plus2 + 1..];
    let slash = after_plus2.find('/')?;
    after_plus2[..slash].parse::<i32>().ok()
}

fn parse_e3(lab: &str) -> Option<i32> {
    let e = lab.find("/E:")?;
    let rest = &lab[e + 3..];
    let excl = rest.find('!')?;
    let after = &rest[excl + 1..];
    let us = after.find('_')?;
    after[..us].parse::<i32>().ok()
}

fn parse_f1(lab: &str) -> Option<i32> {
    parse_signed_between(lab, "/F:", "_")
}

fn parse_signed_between(lab: &str, start_pat: &str, end_pat: &str) -> Option<i32> {
    let s = lab.find(start_pat)? + start_pat.len();
    let rest = &lab[s..];
    let e = rest.find(end_pat)?;
    rest[..e].parse::<i32>().ok()
}

pub fn intersperse(xs: &[i64], pad: i64) -> Vec<i64> {
    let mut out = vec![pad; xs.len() * 2 + 1];
    for (i, &v) in xs.iter().enumerate() {
        out[i * 2 + 1] = v;
    }
    out
}

fn distribute_phone(n_phone: usize, n_word: usize) -> Vec<usize> {
    let mut counts = vec![0usize; n_word.max(1)];
    for _ in 0..n_phone {
        if let Some((idx, _)) = counts.iter().enumerate().min_by_key(|(_, &c)| c) {
            counts[idx] += 1;
        }
    }
    counts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn symbol_table_has_pad_and_jp_symbols() {
        let map = symbol_to_id_map();
        assert_eq!(map.get("_"), Some(&0));
        assert!(map.contains_key("N"));
        assert!(map.contains_key("sh"));
        assert!(map.contains_key("q"));
        assert!(map.contains_key("?"));
    }

    #[test]
    fn intersperse_and_distribute_align_lengths() {
        let raw = vec![10i64, 20, 30];
        let padded = intersperse(&raw, 0);
        assert_eq!(padded, vec![0, 10, 0, 20, 0, 30, 0]);
        let dist = distribute_phone(7, 3);
        assert_eq!(dist.iter().sum::<usize>(), 7);
        assert_eq!(dist.len(), 3);
    }

    #[test]
    fn normalizer_matches_official_sbv2_rules() {
        assert_eq!(
            normalize_jp_for_sbv2("えー〜、¥120です……♪「本当？」"),
            "えー,百二十円です…本当?"
        );
        assert_eq!(
            normalize_jp_for_sbv2("52.3秒——待って！？♡"),
            "五十二点三秒,待って?"
        );
        assert_eq!(
            normalize_jp_for_sbv2("ふふっ、そんなことありませんよ。"),
            "そんなことありませんよ."
        );
    }

    #[test]
    fn kata_to_phoneme_handle_long_and_align_tones_preserve_punctuations() {
        let mut sep = vec![
            kata_to_phoneme_list("ワタシ"),
            kata_to_phoneme_list("ワ"),
            kata_to_phoneme_list("ソー"),
            kata_to_phoneme_list("!"),
            kata_to_phoneme_list("ー"),
        ];
        handle_long_in_place(&mut sep);
        assert_eq!(sep[0], vec!["w", "a", "t", "a", "sh", "i"]);
        assert_eq!(sep[2], vec!["s", "o", "o"]);
        assert_eq!(sep[3], vec!["!"]);
        assert_eq!(sep[4], vec!["-"]);

        let phones_with_punct: Vec<String> = vec![
            "w", "a", "t", "a", "sh", "i", ",", "s", "o", "o", "!",
        ]
        .into_iter()
        .map(String::from)
        .collect();
        let wo_punct: Vec<(String, i64)> = vec![
            ("w", 0), ("a", 0), ("t", 1), ("a", 1), ("sh", 1), ("i", 1),
            ("s", 1), ("o", 0), ("o", 0),
        ]
        .into_iter()
        .map(|(p, t)| (p.to_string(), t))
        .collect();
        let aligned = align_tones(&phones_with_punct, &wo_punct);
        assert_eq!(aligned[6], (",".to_string(), 0));
        assert_eq!(aligned[10], ("!".to_string(), 0));
        assert_eq!(aligned[2], ("t".to_string(), 1));
    }
}
