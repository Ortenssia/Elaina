//! Pure hybrid keyword + semantic vector Lorebook matcher with strict budgets.

use super::LorebookEntry;
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LorebookBudget {
    pub max_entries: usize,
    pub max_chars: usize,
    pub semantic_threshold: f32,
}

impl Default for LorebookBudget {
    fn default() -> Self {
        Self {
            max_entries: 6,
            max_chars: 2400,
            semantic_threshold: 0.42,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct LorebookMatch {
    pub id: String,
    pub content: String,
    pub priority: i32,
    pub score: f32,
    pub matched_by_keyword: bool,
    pub matched_by_semantic: bool,
    pub constant: bool,
}

/// Rank and budget Lorebook entries using constant flags, keyword/regex/selective keys,
/// and optional precomputed semantic similarity scores (`entry.id -> cosine score`).
pub fn match_lorebook_entries(
    entries: &[LorebookEntry],
    haystack: &str,
    semantic_scores: &HashMap<String, f32>,
    budget: LorebookBudget,
) -> Vec<LorebookMatch> {
    match_lorebook_entries_with_turns(entries, &[], haystack, semantic_scores, budget)
}

/// Rank and budget Lorebook entries while honoring each entry's optional `scan_depth`
/// against ordered history turns plus the active turn text.
pub fn match_lorebook_entries_with_turns(
    entries: &[LorebookEntry],
    turn_texts: &[String],
    current_user_text: &str,
    semantic_scores: &HashMap<String, f32>,
    budget: LorebookBudget,
) -> Vec<LorebookMatch> {
    if budget.max_entries == 0 || budget.max_chars == 0 || entries.is_empty() {
        return Vec::new();
    }
    let full_window = compose_scan_window(turn_texts, current_user_text, None);
    let mut window_cache: HashMap<usize, (String, String)> = HashMap::new();
    let mut candidates = Vec::new();

    for entry in entries {
        if !entry.enabled || entry.content.trim().is_empty() {
            continue;
        }
        let (window_raw, window_lower) = match entry.scan_depth.filter(|&d| d > 0) {
            Some(depth) => window_cache
                .entry(depth)
                .or_insert_with(|| compose_scan_window(turn_texts, current_user_text, Some(depth))),
            None => &full_window,
        };
        let primary_hit = entry
            .keys
            .iter()
            .map(|key| key.trim())
            .filter(|key| !key.is_empty())
            .any(|key| key_matches(key, entry.use_regex, window_raw, window_lower));
        let secondary_ok = !entry.selective
            || entry.secondary_keys.is_empty()
            || entry
                .secondary_keys
                .iter()
                .map(|key| key.trim())
                .filter(|key| !key.is_empty())
                .any(|key| key_matches(key, entry.use_regex, window_raw, window_lower));
        let keyword_hit = primary_hit && secondary_ok;

        let sem_score = semantic_scores.get(&entry.id).copied().unwrap_or(0.0);
        let semantic_hit = sem_score >= budget.semantic_threshold;

        if !entry.constant && !keyword_hit && !semantic_hit {
            continue;
        }

        let score = (if entry.constant { 2.0 } else { 0.0 })
            + (if keyword_hit { 1.0 } else { 0.0 })
            + sem_score.max(0.0);

        candidates.push(LorebookMatch {
            id: entry.id.clone(),
            content: entry.content.trim().to_string(),
            priority: entry.priority,
            score,
            matched_by_keyword: keyword_hit,
            matched_by_semantic: semantic_hit,
            constant: entry.constant,
        });
    }

    candidates.sort_by(|a, b| {
        b.constant
            .cmp(&a.constant)
            .then_with(|| b.priority.cmp(&a.priority))
            .then_with(|| b.score.total_cmp(&a.score))
            .then_with(|| a.id.cmp(&b.id))
    });

    let mut selected = Vec::new();
    let mut used_chars = 0usize;
    for candidate in candidates {
        if selected.len() >= budget.max_entries {
            break;
        }
        let len = candidate.content.chars().count();
        if used_chars + len > budget.max_chars {
            continue;
        }
        used_chars += len;
        selected.push(candidate);
    }
    selected
}

fn compose_scan_window(
    turn_texts: &[String],
    current_user_text: &str,
    scan_depth: Option<usize>,
) -> (String, String) {
    let slice = match scan_depth {
        Some(depth) if depth < turn_texts.len() => &turn_texts[turn_texts.len() - depth..],
        _ => turn_texts,
    };
    let mut raw = String::new();
    for part in slice {
        let trimmed = part.trim();
        if trimmed.is_empty() {
            continue;
        }
        if !raw.is_empty() {
            raw.push('\n');
        }
        raw.push_str(trimmed);
    }
    let user_trimmed = current_user_text.trim();
    if !user_trimmed.is_empty() {
        if !raw.is_empty() {
            raw.push('\n');
        }
        raw.push_str(user_trimmed);
    }
    let lower = raw.to_lowercase();
    (raw, lower)
}

fn key_matches(key: &str, force_regex: bool, haystack_raw: &str, haystack_lower: &str) -> bool {
    if let Some((pattern, case_insensitive)) = parse_js_regex_literal(key) {
        if let Ok(re) = regex::RegexBuilder::new(pattern)
            .size_limit(64 * 1024)
            .case_insensitive(case_insensitive)
            .build()
        {
            return re.is_match(haystack_raw);
        }
    } else if force_regex {
        if let Ok(re) = regex::RegexBuilder::new(key)
            .size_limit(64 * 1024)
            .case_insensitive(true)
            .build()
        {
            return re.is_match(haystack_raw);
        }
    }
    haystack_lower.contains(&key.to_lowercase())
}

fn parse_js_regex_literal(key: &str) -> Option<(&str, bool)> {
    let after_first = key.strip_prefix('/')?;
    let last_slash = after_first.rfind('/')?;
    if last_slash == 0 {
        return None;
    }
    let pattern = &after_first[..last_slash];
    let flags = &after_first[last_slash + 1..];
    if !flags.bytes().all(|b| matches!(b, b'i' | b'g' | b'm' | b'u' | b's')) {
        return None;
    }
    // Tavern regex keys without explicit `i` or with `i` default to case-insensitive unless lowercase/uppercase specificity requested?
    // Per JS regex semantics: `/pat/i` -> case-insensitive; `/pat/` -> case-sensitive unless `i` flag set.
    let case_insensitive = flags.contains('i');
    Some((pattern, case_insensitive))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, keys: &[&str], content: &str, priority: i32) -> LorebookEntry {
        LorebookEntry {
            id: id.into(),
            keys: keys.iter().map(|s| (*s).into()).collect(),
            secondary_keys: Vec::new(),
            content: content.into(),
            priority,
            enabled: true,
            constant: false,
            selective: false,
            use_regex: false,
            scan_depth: None,
            extensions: None,
        }
    }

    #[test]
    fn matches_constant_keyword_and_semantic_entries_within_budget() {
        let mut constant = entry("const", &[], "World rule: magic obeys conservation.", 5);
        constant.constant = true;
        let kw = entry("guild", &["魔法协会", "guild"], "The Magic Guild sits on the hill.", 20);
        let sem = entry("harbor", &["unmatched_key"], "Harbor fog rises at dusk.", 15);
        let mut selective = entry("secret", &["key"], "Hidden vault behind the clock.", 30);
        selective.selective = true;
        selective.secondary_keys = vec!["midnight".into()];

        let mut scores = HashMap::new();
        scores.insert("harbor".into(), 0.78);

        let matched = match_lorebook_entries(
            &[kw, sem, constant, selective],
            "We visited the Magic Guild with a key at noon.",
            &scores,
            LorebookBudget {
                max_entries: 4,
                max_chars: 500,
                semantic_threshold: 0.45,
            },
        );
        let ids: Vec<&str> = matched.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, vec!["const", "guild", "harbor"]);
        assert!(matched[0].constant);
        assert!(matched[1].matched_by_keyword);
        assert!(matched[2].matched_by_semantic);
    }

    #[test]
    fn enforces_max_chars_and_max_entries_budgets() {
        let entries = vec![
            entry("a", &["rain"], &"x".repeat(80), 20),
            entry("b", &["rain"], &"y".repeat(80), 10),
            entry("c", &["rain"], &"z".repeat(40), 5),
        ];
        let matched = match_lorebook_entries(
            &entries,
            "rain",
            &HashMap::new(),
            LorebookBudget {
                max_entries: 2,
                max_chars: 130,
                semantic_threshold: 0.5,
            },
        );
        let ids: Vec<&str> = matched.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, vec!["a", "c"]);
    }

    #[test]
    fn supports_regex_keys_and_scan_depth_windows() {
        let mut regex_entry = entry("dragon", &[r"/ancient\s+wyrm/i"], "Wyrms sleep beneath ash.", 30);
        regex_entry.use_regex = true;
        regex_entry.scan_depth = Some(1);

        let deep_entry = entry("old_lore", &["brooch"], "The stardust brooch glows near witches.", 10);

        let turns = vec![
            "She pinned on the stardust brooch.".to_string(),
            "We crossed the quiet bridge.".to_string(),
        ];
        let matched = match_lorebook_entries_with_turns(
            &[regex_entry, deep_entry],
            &turns,
            "An ANCIENT   WYRM stirred in the crater.",
            &HashMap::new(),
            LorebookBudget::default(),
        );
        let ids: Vec<&str> = matched.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, vec!["dragon", "old_lore"]);

        let shallow_only = entry("shallow", &["brooch"], "Shallow scan should miss older turn.", 20);
        let mut shallow_limited = shallow_only;
        shallow_limited.scan_depth = Some(1);
        let missed = match_lorebook_entries_with_turns(
            &[shallow_limited],
            &turns,
            "Nothing here.",
            &HashMap::new(),
            LorebookBudget::default(),
        );
        assert!(missed.is_empty());
    }
}
