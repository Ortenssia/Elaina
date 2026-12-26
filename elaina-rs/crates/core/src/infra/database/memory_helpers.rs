//! Shared pure-Rust helpers used by both embedded SQLite and PostgreSQL memory repositories.

use std::collections::{HashMap, HashSet};

use crate::infra::database::models::{DialogueTurn, LoreEntry};

pub(crate) fn parse_dt(value: &str) -> chrono::NaiveDateTime {
    chrono::DateTime::parse_from_rfc3339(value)
        .map(|v| v.naive_utc())
        .or_else(|_| chrono::NaiveDateTime::parse_from_str(value, "%Y-%m-%d %H:%M:%S%.f"))
        .unwrap_or_else(|_| chrono::Utc::now().naive_utc())
}

pub(crate) fn time_decay(confidence: f64, updated: &str) -> f64 {
    let days = (chrono::Utc::now().naive_utc() - parse_dt(updated)).num_hours() as f64 / 24.0;
    (confidence - 0.05 * days).max(0.1)
}

pub(crate) fn escape_like_pattern(input: &str) -> String {
    input
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

pub(crate) fn query_patterns(query: &str) -> Vec<String> {
    let query: String = query.chars().take(512).collect();
    let mut terms = vec![query.clone()];
    // Keep short named subjects (e.g. 京都) after common recall framing. The
    // two-character probe is intentionally bounded but may need a DB scan.
    let mut subject = query
        .trim()
        .trim_end_matches(|c: char| !c.is_alphanumeric());
    for prefix in ["以前提到的", "之前提到的", "上次提到的", "还记得", "记得"] {
        if let Some(rest) = subject.strip_prefix(prefix) {
            subject = rest.trim();
            break;
        }
    }
    for suffix in ["吗", "呢"] {
        if let Some(rest) = subject.strip_suffix(suffix) {
            subject = rest.trim();
            break;
        }
    }
    if subject.chars().count() >= 2 {
        terms.push(subject.to_owned());
    }
    for word in query.split(|c: char| !c.is_alphanumeric()) {
        let chars: Vec<_> = word.chars().collect();
        if word.is_ascii() {
            if chars.len() >= 3 {
                terms.push(word.to_owned());
            }
        } else {
            for trigram in chars.windows(3) {
                terms.push(trigram.iter().collect());
            }
        }
    }
    // Longer lexical probes are more selective. Stable sorting preserves query
    // order for equal-length CJK trigrams; cap work before database admission.
    terms.sort_by_key(|term| std::cmp::Reverse(term.chars().count()));
    let mut seen = HashSet::new();
    terms
        .into_iter()
        .filter(|term| !term.trim().is_empty() && seen.insert(term.clone()))
        .take(16)
        .map(|term| format!("%{}%", escape_like_pattern(&term)))
        .collect()
}

pub(crate) fn clean_dialogue_query(query: &str) -> String {
    query
        .split_whitespace()
        .map(|token| {
            token
                .trim_matches(|ch| matches!(ch, '"' | '\'' | '*'))
                .to_lowercase()
        })
        .filter(|token| !token.is_empty() && token != "and" && token != "or")
        .collect::<Vec<_>>()
        .join(" ")
}

pub(crate) fn rank_dialogue_turn_ids(
    clean: &str,
    limit: usize,
    all: &[(i64, DialogueTurn)],
    keyword: Vec<i64>,
) -> Vec<i64> {
    let docs = all
        .iter()
        .map(|(id, t)| (*id, format!("{} {}", t.zh_text, t.ja_text)))
        .collect::<Vec<_>>();
    let ranked = tfidf_search(clean, &docs);
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for id in ranked.into_iter().map(|v| v.0).chain(keyword) {
        if seen.insert(id) {
            out.push(id);
        }
    }
    out.truncate(limit);
    out
}

fn tfidf_search(query: &str, documents: &[(i64, String)]) -> Vec<(i64, f64)> {
    let qg = ngrams(query);
    if qg.is_empty() {
        return vec![];
    }
    let qtf = counter(&qg);
    let mut dvs = Vec::new();
    let mut df = HashMap::new();
    let mut terms = qtf.keys().cloned().collect::<HashSet<_>>();
    for (_, text) in documents {
        let tf = counter(&ngrams(text));
        for term in tf.keys() {
            *df.entry(term.clone()).or_insert(0usize) += 1;
        }
        terms.extend(tf.keys().cloned());
        dvs.push(tf);
    }
    let n = documents.len() as f64;
    let idf = terms
        .into_iter()
        .map(|t| {
            let d = *df.get(&t).unwrap_or(&0) as f64;
            let v = ((n + 1.0) / (d + 1.0)).ln() + 1.0;
            (t, v)
        })
        .collect::<HashMap<_, _>>();
    let (qv, qn) = normalize(&qtf, &idf);
    if qn == 0.0 {
        return vec![];
    }
    let mut r = documents
        .iter()
        .zip(dvs.iter())
        .map(|((id, _), dv)| {
            let dot = qv
                .iter()
                .filter_map(|(t, q)| dv.get(t).map(|d| q * d * idf.get(t).unwrap_or(&1.0)))
                .sum::<f64>();
            let dn = dv
                .iter()
                .map(|(t, d)| (d * idf.get(t).unwrap_or(&1.0)).powi(2))
                .sum::<f64>()
                .sqrt();
            (*id, if dn > 0.0 { dot / (qn * dn) } else { 0.0 })
        })
        .filter(|(_, s)| *s > 0.05)
        .collect::<Vec<_>>();
    r.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    r
}

fn ngrams(text: &str) -> Vec<String> {
    let c = text.to_lowercase().chars().collect::<Vec<_>>();
    let mut g = c.iter().map(ToString::to_string).collect::<Vec<_>>();
    g.extend(c.windows(2).map(|w| format!("{}{}", w[0], w[1])));
    g
}

fn counter(g: &[String]) -> HashMap<String, f64> {
    let mut m = HashMap::new();
    for v in g {
        *m.entry(v.clone()).or_insert(0.0) += 1.0;
    }
    m
}

fn normalize(tf: &HashMap<String, f64>, idf: &HashMap<String, f64>) -> (HashMap<String, f64>, f64) {
    let mut v = HashMap::new();
    let mut n = 0.0;
    for (t, c) in tf {
        let w = c * idf.get(t).unwrap_or(&1.0);
        v.insert(t.clone(), w);
        n += w * w;
    }
    (v, n.sqrt())
}

fn cached_lore_regex(pattern: &str) -> Option<regex::Regex> {
    use std::sync::{Mutex, OnceLock};

    const MAX_CACHED_LORE_REGEXES: usize = 256;
    static REGEX_CACHE: OnceLock<Mutex<HashMap<String, regex::Regex>>> = OnceLock::new();

    let cache = REGEX_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = cache.lock() {
        if let Some(re) = guard.get(pattern) {
            return Some(re.clone());
        }
    }

    let compiled = regex::Regex::new(pattern).ok()?;
    if let Ok(mut guard) = cache.lock() {
        if guard.len() >= MAX_CACHED_LORE_REGEXES {
            guard.clear();
        }
        guard.insert(pattern.to_string(), compiled.clone());
    }
    Some(compiled)
}

pub(crate) fn is_lore_triggered(entry: &LoreEntry, text: &str) -> bool {
    let keys = entry
        .key
        .split(',')
        .map(str::trim)
        .filter(|k| !k.is_empty())
        .collect::<Vec<_>>();
    let primary = match entry.match_mode.as_str() {
        "word" => keys.iter().any(|k| {
            let pat = format!(r"(?i)\b{}\b", regex::escape(k));
            cached_lore_regex(&pat)
                .map(|r| r.is_match(text))
                .unwrap_or(false)
        }),
        "regex" => keys.iter().any(|k| {
            let pat = format!("{}{}", if entry.case_sensitive { "" } else { "(?i)" }, k);
            cached_lore_regex(&pat)
                .map(|r| r.is_match(text))
                .unwrap_or(false)
        }),
        "exact" => keys.iter().any(|k| {
            if entry.case_sensitive {
                text == *k
            } else {
                text.to_lowercase() == k.to_lowercase()
            }
        }),
        _ => {
            let hay = if entry.case_sensitive {
                text.to_string()
            } else {
                text.to_lowercase()
            };
            keys.iter().any(|k| {
                hay.contains(&if entry.case_sensitive {
                    (*k).to_string()
                } else {
                    k.to_lowercase()
                })
            })
        }
    };
    if !primary {
        return false;
    }
    let secondary = entry
        .secondary_keys
        .split(',')
        .map(str::trim)
        .filter(|k| !k.is_empty());
    if entry.case_sensitive {
        secondary.into_iter().all(|k| text.contains(k))
    } else {
        let lower = text.to_lowercase();
        secondary
            .into_iter()
            .all(|k| lower.contains(&k.to_lowercase()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lore_entry(key: &str, match_mode: &str, case_sensitive: bool, secondary: &str) -> LoreEntry {
        LoreEntry {
            key: key.into(),
            value: "lore value".into(),
            is_active: true,
            source: "test".into(),
            secondary_keys: secondary.into(),
            priority: 10,
            insertion_position: "after_char".into(),
            scan_depth: 4,
            scope: "global".into(),
            match_mode: match_mode.into(),
            case_sensitive,
        }
    }

    #[test]
    fn is_lore_triggered_caches_word_and_regex_modes_safely_within_cap() {
        let word_entry = lore_entry("cat, dog", "word", false, "");
        assert!(is_lore_triggered(&word_entry, "A CAT sat on the mat"));
        assert!(!is_lore_triggered(&word_entry, "category"));

        let regex_ci = lore_entry(r"ancient\s+wyrm", "regex", false, "spire");
        assert!(is_lore_triggered(&regex_ci, "An ANCIENT   WYRM near the Spire"));
        assert!(!is_lore_triggered(&regex_ci, "An ANCIENT   WYRM alone"));

        let regex_cs = lore_entry(r"Obsidian", "regex", true, "");
        assert!(is_lore_triggered(&regex_cs, "Obsidian gate"));
        assert!(!is_lore_triggered(&regex_cs, "obsidian gate"));

        let invalid_regex = lore_entry(r"[unclosed(", "regex", false, "");
        assert!(!is_lore_triggered(&invalid_regex, "anything"));

        // Exercise >256 unique patterns to verify bounded cache clearing works without issues.
        for i in 0..270 {
            let e = lore_entry(&format!("token_{i}"), "word", false, "");
            assert!(is_lore_triggered(&e, &format!("prefix token_{i} suffix")));
        }
        // Re-verify earlier entry still works after cache eviction.
        assert!(is_lore_triggered(&word_entry, "the dog ran"));
    }
}
