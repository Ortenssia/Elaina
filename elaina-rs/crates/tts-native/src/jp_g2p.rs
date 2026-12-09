//! Pure-Rust Japanese G2P and DeBERTa-v2-large character tokenizer matching
//! Style-Bert-VITS2 2.7.0-JP-Extra (`use_jp_extra=true`, `add_blank=true`).

use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use std::sync::OnceLock;

use jpreprocess::{DefaultTokenizer, JPreprocess, SystemDictionaryConfig};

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

    /// Encode text into `[CLS] + char tokens + [SEP]`.
    pub fn encode(&self, text: &str) -> Vec<i64> {
        let mut ids = Vec::with_capacity(text.chars().count() + 2);
        ids.push(self.cls_id);
        for ch in text.chars() {
            if ch.is_whitespace() {
                continue;
            }
            let s = ch.to_string();
            let id = self.vocab.get(&s).copied().unwrap_or(self.unk_id);
            ids.push(id);
        }
        ids.push(self.sep_id);
        ids
    }
}

#[derive(Debug, Clone)]
pub struct PreparedJpInputs {
    pub norm_text: String,
    pub bert_input_ids: Vec<i64>,
    pub phones: Vec<i64>,
    pub tones: Vec<i64>,
    pub languages: Vec<i64>,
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
        let norm_text = normalize_jp_for_sbv2(raw_text);
        let labels: Vec<String> = self
            .jpp
            .extract_fullcontext(&norm_text)
            .map_err(|e| NativeTtsError::Backend(format!("jpreprocess extract_fullcontext failed: {e}")))?
            .into_iter()
            .map(|l| l.to_string())
            .collect();

        let mut phone_tones = extract_phone_tones_from_labels(&labels);
        // Wrap with start/end `_` matching Style-Bert-VITS2 `g2p()`
        let mut full_pt = Vec::with_capacity(phone_tones.len() + 2);
        full_pt.push(("_".to_string(), 0i64));
        full_pt.append(&mut phone_tones);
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

        let bert_input_ids = tokenizer.encode(&norm_text);
        // Distribute inner phone count across inner BERT tokens (`len - 2`), plus 1 for [CLS] and 1 for [SEP].
        let inner_tokens = bert_input_ids.len().saturating_sub(2).max(1);
        let inner_phones = raw_phones.len().saturating_sub(2);
        let mut word2ph = Vec::with_capacity(bert_input_ids.len());
        word2ph.push(1usize);
        if bert_input_ids.len() > 2 {
            word2ph.extend(distribute_phone(inner_phones, inner_tokens));
        }
        word2ph.push(1usize);

        // Apply add_blank scaling: word2ph[i] *= 2; word2ph[0] += 1;
        for w in &mut word2ph {
            *w *= 2;
        }
        if let Some(first) = word2ph.first_mut() {
            *first += 1;
        }
        // Guarantee exact sum == phones.len() even for degenerate 1-char/empty inputs
        let sum: usize = word2ph.iter().sum();
        if sum != phones.len() {
            if let Some(last) = word2ph.last_mut() {
                if phones.len() > sum {
                    *last += phones.len() - sum;
                } else {
                    let diff = sum - phones.len();
                    *last = last.saturating_sub(diff);
                }
            }
        }

        Ok(PreparedJpInputs {
            norm_text,
            bert_input_ids,
            phones,
            tones,
            languages,
            word2ph,
        })
    }
}

fn normalize_jp_for_sbv2(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '！' => out.push('!'),
            '？' => out.push('?'),
            '、' | '，' => out.push(','),
            '。' | '．' => out.push('.'),
            '…' => out.push('…'),
            '「' | '」' | '『' | '』' | '（' | '）' | '(' | ')' | '"' | '\'' => {}
            _ => out.push(ch),
        }
    }
    let trimmed = out.trim();
    if trimmed.is_empty() {
        ".".to_string()
    } else {
        trimmed.to_string()
    }
}

/// Convert OpenJTalk full-context labels to `(phone, tone)` pairs matching
/// Style-Bert-VITS2's `__pyopenjtalk_g2p_prosody` + `__g2phone_tone_wo_punct`.
fn extract_phone_tones_from_labels(labels: &[String]) -> Vec<(String, i64)> {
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
                let e3 = parse_signed_between(lab, "/E:", "_").unwrap_or(0);
                // Actually e3 is the 3rd field in /E:e1_e2!e3_e4-e5
                let is_q = parse_e3(lab).unwrap_or(0) == 1 || e3 == 999999;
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

    // Convert prosody tokens (`[`, `]`, `#`, `_`, `^`, `$`, `?`) into `(phone, tone)` with 0/1 tones.
    let mut result: Vec<(String, i64)> = Vec::new();
    let mut current_phrase: Vec<(String, i64)> = Vec::new();
    let mut current_tone: i64 = 0;

    for tok in prosody {
        match tok.as_str() {
            "^" => {}
            "$" => {}
            "?" => {
                flush_phrase(&mut current_phrase, &mut result);
                result.push(("?".to_string(), 0));
                current_tone = 0;
            }
            "_" => {
                flush_phrase(&mut current_phrase, &mut result);
                result.push((",".to_string(), 0));
                current_tone = 0;
            }
            "#" => {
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
}
