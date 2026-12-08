//! Pure hybrid keyword + recursive + semantic vector Lorebook matcher with strict budgets.

use super::{LorebookEntry, LorebookPosition, PromptRole};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LorebookBudget {
    pub max_entries: usize,
    pub max_chars: usize,
    pub semantic_threshold: f32,
    pub recursive_depth: usize,
}

impl Default for LorebookBudget {
    fn default() -> Self {
        Self {
            max_entries: 12,
            max_chars: 4800,
            semantic_threshold: 0.42,
            recursive_depth: 2,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct LorebookMatch {
    pub id: String,
    pub name: String,
    pub content: String,
    pub priority: i32,
    pub order: i32,
    pub position: LorebookPosition,
    pub depth: usize,
    pub role: PromptRole,
    pub score: f32,
    pub matched_by_keyword: bool,
    pub matched_by_semantic: bool,
    pub matched_by_recursion: bool,
    pub constant: bool,
}

/// Rank and budget Lorebook entries using constant flags, keyword/regex/selective keys,
/// bounded recursive triggering, and optional precomputed semantic similarity scores.
pub fn match_lorebook_entries(
    entries: &[LorebookEntry],
    haystack: &str,
    semantic_scores: &HashMap<String, f32>,
    budget: LorebookBudget,
) -> Vec<LorebookMatch> {
    match_lorebook_entries_with_turns(entries, &[], haystack, semantic_scores, budget)
}

/// Rank and budget Lorebook entries while honoring each entry's optional `scan_depth`
/// against ordered history turns plus the active turn text, followed by bounded recursion.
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
    let mut candidates: Vec<LorebookMatch> = Vec::new();
    let mut matched_ids: HashSet<String> = HashSet::new();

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
        let keyword_hit = entry_keys_match(entry, window_raw, window_lower);
        let sem_score = semantic_scores.get(&entry.id).copied().unwrap_or(0.0);
        let semantic_hit = sem_score >= budget.semantic_threshold;

        if !entry.constant && !keyword_hit && !semantic_hit {
            continue;
        }

        let score = (if entry.constant { 2.0 } else { 0.0 })
            + (if keyword_hit { 1.0 } else { 0.0 })
            + sem_score.max(0.0);

        matched_ids.insert(entry.id.clone());
        candidates.push(LorebookMatch {
            id: entry.id.clone(),
            name: if entry.name.trim().is_empty() {
                entry.id.clone()
            } else {
                entry.name.trim().to_string()
            },
            content: entry.content.trim().to_string(),
            priority: entry.priority,
            order: entry.order,
            position: entry.position,
            depth: entry.depth,
            role: entry.role,
            score,
            matched_by_keyword: keyword_hit,
            matched_by_semantic: semantic_hit,
            matched_by_recursion: false,
            constant: entry.constant,
        });
    }

    // Bounded recursive scan: newly matched entries (unless prevent_recursion) can trigger others.
    let mut recursion_frontier: Vec<String> = candidates
        .iter()
        .filter_map(|m| {
            entries
                .iter()
                .find(|e| e.id == m.id)
                .filter(|e| !e.prevent_recursion)
                .map(|_| m.content.clone())
        })
        .collect();

    for _step in 0..budget.recursive_depth.min(4) {
        if recursion_frontier.is_empty() {
            break;
        }
        let rec_raw = recursion_frontier.join("\n");
        let rec_lower = rec_raw.to_lowercase();
        let mut next_frontier = Vec::new();
        for entry in entries {
            if !entry.enabled
                || entry.content.trim().is_empty()
                || matched_ids.contains(&entry.id)
                || entry.prevent_recursion
            {
                continue;
            }
            if entry_keys_match(entry, &rec_raw, &rec_lower) {
                matched_ids.insert(entry.id.clone());
                let content = entry.content.trim().to_string();
                next_frontier.push(content.clone());
                candidates.push(LorebookMatch {
                    id: entry.id.clone(),
                    name: if entry.name.trim().is_empty() {
                        entry.id.clone()
                    } else {
                        entry.name.trim().to_string()
                    },
                    content,
                    priority: entry.priority,
                    order: entry.order,
                    position: entry.position,
                    depth: entry.depth,
                    role: entry.role,
                    score: 0.85,
                    matched_by_keyword: false,
                    matched_by_semantic: false,
                    matched_by_recursion: true,
                    constant: entry.constant,
                });
            }
        }
        recursion_frontier = next_frontier;
    }

    // Budget selection sorts by constant -> priority -> score -> id.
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

fn entry_keys_match(entry: &LorebookEntry, window_raw: &str, window_lower: &str) -> bool {
    let primary_hit = entry
        .keys
        .iter()
        .map(|key| key.trim())
        .filter(|key| !key.is_empty())
        .any(|key| {
            key_matches(
                key,
                entry.use_regex,
                entry.case_sensitive,
                entry.match_whole_words,
                window_raw,
                window_lower,
            )
        });
    let secondary_ok = !entry.selective
        || entry.secondary_keys.is_empty()
        || entry
            .secondary_keys
            .iter()
            .map(|key| key.trim())
            .filter(|key| !key.is_empty())
            .any(|key| {
                key_matches(
                    key,
                    entry.use_regex,
                    entry.case_sensitive,
                    entry.match_whole_words,
                    window_raw,
                    window_lower,
                )
            });
    primary_hit && secondary_ok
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

fn key_matches(
    key: &str,
    force_regex: bool,
    case_sensitive: bool,
    match_whole_words: bool,
    haystack_raw: &str,
    haystack_lower: &str,
) -> bool {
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
            .case_insensitive(!case_sensitive)
            .build()
        {
            return re.is_match(haystack_raw);
        }
    }
    if match_whole_words {
        let escaped = regex::escape(key);
        let pat = format!(r"\b{escaped}\b");
        if let Ok(re) = regex::RegexBuilder::new(&pat)
            .size_limit(64 * 1024)
            .case_insensitive(!case_sensitive)
            .build()
        {
            return re.is_match(haystack_raw);
        }
    }
    if case_sensitive {
        haystack_raw.contains(key)
    } else {
        haystack_lower.contains(&key.to_lowercase())
    }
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
    let case_insensitive = flags.contains('i');
    Some((pattern, case_insensitive))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, keys: &[&str], content: &str, priority: i32) -> LorebookEntry {
        LorebookEntry {
            id: id.into(),
            name: id.into(),
            keys: keys.iter().map(|s| (*s).into()).collect(),
            secondary_keys: Vec::new(),
            content: content.into(),
            priority,
            order: 100,
            position: LorebookPosition::AfterChar,
            depth: 4,
            role: PromptRole::System,
            enabled: true,
            constant: false,
            selective: false,
            use_regex: false,
            recursive: true,
            prevent_recursion: false,
            case_sensitive: false,
            match_whole_words: false,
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
                recursive_depth: 1,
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
                recursive_depth: 0,
            },
        );
        let ids: Vec<&str> = matched.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, vec!["a", "c"]);
    }

    #[test]
    fn supports_regex_keys_scan_depth_and_recursive_triggering() {
        let mut regex_entry = entry(
            "dragon",
            &[r"/ancient\s+wyrm/i"],
            "Wyrms guard the Obsidian Spire.",
            30,
        );
        regex_entry.use_regex = true;
        regex_entry.scan_depth = Some(1);

        let chained = entry("spire", &["Obsidian Spire"], "The Obsidian Spire floats above ash.", 15);
        let deep_entry = entry("old_lore", &["brooch"], "The stardust brooch glows near witches.", 10);

        let turns = vec![
            "She pinned on the stardust brooch.".to_string(),
            "We crossed the quiet bridge.".to_string(),
        ];
        let matched = match_lorebook_entries_with_turns(
            &[regex_entry, chained, deep_entry],
            &turns,
            "An ANCIENT   WYRM stirred in the crater.",
            &HashMap::new(),
            LorebookBudget::default(),
        );
        let ids: Vec<&str> = matched.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, vec!["dragon", "spire", "old_lore"]);
        assert!(matched[1].matched_by_recursion);

        let mut shallow_limited = entry("shallow", &["brooch"], "Shallow scan should miss older turn.", 20);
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
