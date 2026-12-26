//! Pure hybrid keyword + recursive + semantic vector Lorebook matcher with strict budgets.

use super::{LorebookEntry, LorebookPosition, LorebookSelectiveLogic, PromptRole};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

/// Minimum cosine similarity floor for opt-in E5 semantic-only Lorebook activation.
pub const MIN_SEMANTIC_ACTIVATION_THRESHOLD: f32 = 0.80;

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
            max_entries: 32,
            max_chars: 24_000,
            semantic_threshold: MIN_SEMANTIC_ACTIVATION_THRESHOLD,
            recursive_depth: 2,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LorebookEntryTemporal {
    /// Inclusive branch turn index until which this entry remains sticky-active.
    #[serde(default)]
    pub sticky_until_turn: usize,
    /// Inclusive branch turn index until which this entry is on cooldown.
    #[serde(default)]
    pub cooldown_until_turn: usize,
}

/// Branch-isolated sticky & cooldown timers persisted per story node.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LorebookTemporalState {
    #[serde(default)]
    pub entries: BTreeMap<String, LorebookEntryTemporal>,
}

impl LorebookTemporalState {
    /// Migrate legacy un-namespaced (bare `orig_id`) temporal entries to `card::{orig_id}`
    /// ONLY when the embedded card lorebook is the sole active owner of `orig_id` and no
    /// namespaced `card::{orig_id}` key already exists. Standalone worldbooks are intentionally
    /// never migrated from bare keys so toggling one book off cannot bleed its legacy timer
    /// onto another book that shares the same `orig_id`.
    pub fn migrate_legacy_bare_card_keys(
        &mut self,
        card_entry_ids: &[&str],
        standalone_entry_ids: &HashSet<&str>,
    ) {
        if self.entries.is_empty() || card_entry_ids.is_empty() {
            return;
        }
        let mut seen_card_ids: HashSet<&str> = HashSet::new();
        for &orig_id in card_entry_ids {
            if orig_id.is_empty()
                || orig_id.contains("::")
                || !seen_card_ids.insert(orig_id)
                || standalone_entry_ids.contains(orig_id)
            {
                continue;
            }
            let namespaced = format!("card::{orig_id}");
            if self.entries.contains_key(&namespaced) {
                continue;
            }
            if let Some(legacy) = self.entries.remove(orig_id) {
                self.entries.insert(namespaced, legacy);
            }
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct LorebookMatchOptions {
    /// 1-based branch turn index for `delay`, `sticky`, and `cooldown` checks (`0` = stateless).
    pub current_turn: usize,
    /// Global default scan depth when an entry does not specify `scan_depth`.
    pub default_scan_depth: Option<usize>,
    /// Seed for `use_probability` and `group_weight` draws.
    pub roll_seed: u64,
    /// Opt-in semantic similarity fallback. Defaults to `false` (strictly deterministic
    /// keyword/regex/recursive/sticky/constant matching with zero semantic-only activations).
    pub use_semantic: bool,
    /// Optional character name for expanding `{{char}}` inside lorebook keys/secondary_keys.
    pub char_name: Option<String>,
    /// Optional user persona name for expanding `{{user}}` inside lorebook keys/secondary_keys.
    pub user_name: Option<String>,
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
    pub outlet_name: Option<String>,
    pub score: f32,
    pub matched_by_keyword: bool,
    pub matched_by_semantic: bool,
    pub matched_by_recursion: bool,
    pub matched_by_sticky: bool,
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
    match_lorebook_entries_with_options(
        entries,
        turn_texts,
        current_user_text,
        semantic_scores,
        budget,
        LorebookMatchOptions::default(),
        None,
    )
}

/// Full SillyTavern-compatible Lorebook matcher honoring global/per-entry `scan_depth`,
/// `selective_logic` (`AndAny`/`NotAll`/`NotAny`/`AndAll`), separate `prevent_recursion` vs
/// `exclude_recursion`, `delay`, `sticky`, `cooldown`, `use_probability`, and mutual-exclusion
/// `group` / `group_weight`.
pub fn match_lorebook_entries_with_options(
    entries: &[LorebookEntry],
    turn_texts: &[String],
    current_user_text: &str,
    semantic_scores: &HashMap<String, f32>,
    budget: LorebookBudget,
    options: LorebookMatchOptions,
    mut temporal_state: Option<&mut LorebookTemporalState>,
) -> Vec<LorebookMatch> {
    if budget.max_entries == 0 || budget.max_chars == 0 || entries.is_empty() {
        return Vec::new();
    }
    let default_depth = options.default_scan_depth.filter(|&d| d > 0);
    let default_window = compose_scan_window(turn_texts, current_user_text, default_depth);
    let mut window_cache: HashMap<usize, (String, String)> = HashMap::new();
    let mut candidates: Vec<LorebookMatch> = Vec::new();
    let mut matched_ids: HashSet<String> = HashSet::new();
    let entry_by_id: HashMap<&str, &LorebookEntry> =
        entries.iter().map(|e| (e.id.as_str(), e)).collect();

    let is_sticky_active = |entry_id: &str, state: &Option<&mut LorebookTemporalState>| -> bool {
        if options.current_turn == 0 {
            return false;
        }
        state
            .as_deref()
            .and_then(|st| st.entries.get(entry_id))
            .is_some_and(|t| t.sticky_until_turn >= options.current_turn)
    };
    let is_on_cooldown = |entry_id: &str, state: &Option<&mut LorebookTemporalState>| -> bool {
        if options.current_turn == 0 {
            return false;
        }
        state
            .as_deref()
            .and_then(|st| st.entries.get(entry_id))
            .is_some_and(|t| t.cooldown_until_turn >= options.current_turn)
    };
    let is_delayed = |entry: &LorebookEntry| -> bool {
        options.current_turn > 0
            && entry
                .delay
                .is_some_and(|d| d > 0 && options.current_turn < d)
    };
    let passes_probability = |entry: &LorebookEntry| -> bool {
        if !entry.use_probability || entry.probability >= 100 {
            return true;
        }
        if entry.probability == 0 {
            return false;
        }
        stable_roll_pct(options.roll_seed, &entry.id, options.current_turn) < entry.probability
    };

    for entry in entries {
        if !entry.enabled || entry.content.trim().is_empty() {
            continue;
        }
        let sticky_hit = is_sticky_active(&entry.id, &temporal_state);
        if !entry.constant && !sticky_hit {
            if is_delayed(entry)
                || is_on_cooldown(&entry.id, &temporal_state)
                || entry.delay_until_recursion.is_some_and(|lvl| lvl > 0)
            {
                continue;
            }
        }

        let (window_raw, window_lower) = match entry.scan_depth.filter(|&d| d > 0) {
            Some(depth) => window_cache
                .entry(depth)
                .or_insert_with(|| compose_scan_window(turn_texts, current_user_text, Some(depth))),
            None => &default_window,
        };
        let keyword_hit = entry_keys_match(entry, window_raw, window_lower, &options);
        let sem_score = if options.use_semantic {
            semantic_scores.get(&entry.id).copied().unwrap_or(0.0)
        } else {
            0.0
        };
        let effective_semantic_threshold = budget
            .semantic_threshold
            .max(MIN_SEMANTIC_ACTIVATION_THRESHOLD);
        let semantic_hit = options.use_semantic && sem_score >= effective_semantic_threshold;

        if !entry.constant && !sticky_hit && !keyword_hit && !semantic_hit {
            continue;
        }
        if !entry.constant && !sticky_hit && !passes_probability(entry) {
            continue;
        }

        let score = (if entry.constant { 2.0 } else { 0.0 })
            + (if sticky_hit { 1.5 } else { 0.0 })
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
            outlet_name: entry.outlet_name.clone(),
            score,
            matched_by_keyword: keyword_hit,
            matched_by_semantic: semantic_hit,
            matched_by_recursion: false,
            matched_by_sticky: sticky_hit,
            constant: entry.constant,
        });
    }

    // Resolve mutual-exclusion inclusion groups BEFORE building `recursion_frontier` so
    // dropped group losers cannot leak recursive child entries into the prompt.
    candidates = resolve_inclusion_groups(candidates, &entry_by_id, &options);

    // Bounded recursive scan:
    // - `prevent_recursion`: this matched entry's content does NOT trigger further entries.
    // - `exclude_recursion`: this entry CANNOT be triggered by recursion from other entries.
    let mut recursion_frontier: Vec<String> = candidates
        .iter()
        .filter_map(|m| {
            entry_by_id
                .get(m.id.as_str())
                .filter(|e| !e.prevent_recursion)
                .map(|_| m.content.clone())
        })
        .collect();

    for step in 0..budget.recursive_depth.min(4) {
        if recursion_frontier.is_empty() {
            break;
        }
        let recursion_level = (step as u32) + 1;
        let rec_raw = recursion_frontier.join("\n");
        let rec_lower = rec_raw.to_lowercase();
        let mut step_hits: Vec<LorebookMatch> = Vec::new();
        let mut step_has_grouped = false;
        for entry in entries {
            if !entry.enabled
                || entry.content.trim().is_empty()
                || matched_ids.contains(&entry.id)
                || entry.exclude_recursion
                || entry
                    .delay_until_recursion
                    .is_some_and(|req_lvl| req_lvl > recursion_level)
                || is_delayed(entry)
                || is_on_cooldown(&entry.id, &temporal_state)
            {
                continue;
            }
            if entry_keys_match(entry, &rec_raw, &rec_lower, &options) && passes_probability(entry) {
                matched_ids.insert(entry.id.clone());
                if !entry.group.trim().is_empty() {
                    step_has_grouped = true;
                }
                let content = entry.content.trim().to_string();
                step_hits.push(LorebookMatch {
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
                    outlet_name: entry.outlet_name.clone(),
                    score: 0.85,
                    matched_by_keyword: false,
                    matched_by_semantic: false,
                    matched_by_recursion: true,
                    matched_by_sticky: false,
                    constant: entry.constant,
                });
            }
        }
        if step_hits.is_empty() {
            break;
        }
        let step_hit_ids: HashSet<String> = step_hits.iter().map(|m| m.id.clone()).collect();
        candidates.extend(step_hits);
        if step_has_grouped {
            candidates = resolve_inclusion_groups(candidates, &entry_by_id, &options);
        }
        recursion_frontier = candidates
            .iter()
            .filter_map(|m| {
                if !step_hit_ids.contains(&m.id) {
                    return None;
                }
                entry_by_id
                    .get(m.id.as_str())
                    .filter(|e| !e.prevent_recursion)
                    .map(|_| m.content.clone())
            })
            .collect();
    }

    // Budget selection sorts by:
    // constant -> sticky -> deterministic (keyword/regex/recursion) -> semantic-only -> priority -> score -> id.
    let is_deterministic = |m: &LorebookMatch| {
        m.constant || m.matched_by_sticky || m.matched_by_keyword || m.matched_by_recursion
    };
    candidates.sort_by(|a, b| {
        b.constant
            .cmp(&a.constant)
            .then_with(|| b.matched_by_sticky.cmp(&a.matched_by_sticky))
            .then_with(|| is_deterministic(b).cmp(&is_deterministic(a)))
            .then_with(|| b.priority.cmp(&a.priority))
            .then_with(|| b.score.total_cmp(&a.score))
            .then_with(|| a.id.cmp(&b.id))
    });

    // Constant core lore entries are protected up to a generous safety ceiling so
    // dedicated worldbooks do not drop essential rules when dynamic keyword budgets are small.
    let const_entry_ceiling = budget.max_entries.saturating_mul(4).max(64);
    let const_char_ceiling = budget.max_chars.saturating_mul(4).max(32_000);
    let mut selected = Vec::new();
    let mut used_const_chars = 0usize;
    let mut dynamic_entries = 0usize;
    let mut dynamic_chars = 0usize;
    for candidate in candidates {
        let len = candidate.content.chars().count();
        if candidate.constant {
            if selected.len() >= const_entry_ceiling || used_const_chars + len > const_char_ceiling {
                continue;
            }
            used_const_chars += len;
            selected.push(candidate);
        } else {
            if dynamic_entries >= budget.max_entries || dynamic_chars + len > budget.max_chars {
                continue;
            }
            dynamic_entries += 1;
            dynamic_chars += len;
            selected.push(candidate);
        }
    }

    // Update branch-isolated sticky / cooldown timers for newly activated entries.
    if let Some(state) = temporal_state.as_deref_mut() {
        if options.current_turn > 0 {
            for hit in &selected {
                if hit.constant || hit.matched_by_sticky {
                    continue;
                }
                let Some(entry) = entry_by_id.get(hit.id.as_str()) else {
                    continue;
                };
                let sticky_turns = entry.sticky.unwrap_or(0);
                let cooldown_turns = entry.cooldown.unwrap_or(0);
                if sticky_turns == 0 && cooldown_turns == 0 {
                    continue;
                }
                let sticky_end = options.current_turn.saturating_add(sticky_turns);
                let sticky_until_turn = if sticky_turns > 0 { sticky_end } else { 0 };
                let cooldown_until_turn = if cooldown_turns > 0 {
                    sticky_end.saturating_add(cooldown_turns)
                } else {
                    0
                };
                state.entries.insert(
                    hit.id.clone(),
                    LorebookEntryTemporal {
                        sticky_until_turn,
                        cooldown_until_turn,
                    },
                );
            }
            state.entries.retain(|_, t| {
                t.sticky_until_turn >= options.current_turn
                    || t.cooldown_until_turn >= options.current_turn
            });
        }
    }

    selected
}

fn stable_mix_u64(seed: u64, key: &str, turn: usize) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325 ^ seed ^ (turn as u64).wrapping_mul(0x9e3779b97f4a7c15);
    for b in key.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h ^= h >> 33;
    h = h.wrapping_mul(0xff51afd7ed558ccd);
    h ^= h >> 33;
    h
}

fn stable_roll_pct(seed: u64, entry_id: &str, turn: usize) -> u8 {
    (stable_mix_u64(seed, entry_id, turn) % 100) as u8
}

fn resolve_inclusion_groups(
    candidates: Vec<LorebookMatch>,
    entry_by_id: &HashMap<&str, &LorebookEntry>,
    options: &LorebookMatchOptions,
) -> Vec<LorebookMatch> {
    let mut grouped_indices: HashMap<String, Vec<usize>> = HashMap::new();
    for (idx, cand) in candidates.iter().enumerate() {
        if let Some(entry) = entry_by_id.get(cand.id.as_str()) {
            let g = entry.group.trim().to_ascii_lowercase();
            if !g.is_empty() {
                grouped_indices.entry(g).or_default().push(idx);
            }
        }
    }
    let mut dropped_indices: HashSet<usize> = HashSet::new();
    for (group_key, idxs) in grouped_indices {
        if idxs.len() < 2 {
            continue;
        }
        // Constant or sticky-active entries take precedence within a group.
        let winner = idxs
            .iter()
            .copied()
            .filter(|&i| candidates[i].constant || candidates[i].matched_by_sticky)
            .max_by(|&a, &b| {
                candidates[a]
                    .constant
                    .cmp(&candidates[b].constant)
                    .then_with(|| candidates[a].priority.cmp(&candidates[b].priority))
                    .then_with(|| candidates[b].id.cmp(&candidates[a].id))
            })
            .unwrap_or_else(|| {
                let weights: Vec<(usize, u32)> = idxs
                    .iter()
                    .copied()
                    .map(|i| {
                        let w = entry_by_id
                            .get(candidates[i].id.as_str())
                            .map(|e| e.group_weight)
                            .unwrap_or(100);
                        (i, w)
                    })
                    .collect();
                pick_group_winner(&weights, options.roll_seed, &group_key, options.current_turn)
            });
        for i in idxs {
            if i != winner {
                dropped_indices.insert(i);
            }
        }
    }
    if dropped_indices.is_empty() {
        candidates
    } else {
        candidates
            .into_iter()
            .enumerate()
            .filter_map(|(i, c)| (!dropped_indices.contains(&i)).then_some(c))
            .collect()
    }
}

fn pick_group_winner(weights: &[(usize, u32)], seed: u64, group_key: &str, turn: usize) -> usize {
    let total_pos: u64 = weights.iter().map(|(_, w)| *w as u64).sum();
    if total_pos == 0 {
        let pick = (stable_mix_u64(seed, group_key, turn) as usize) % weights.len();
        return weights[pick].0;
    }
    let target = stable_mix_u64(seed, group_key, turn) % total_pos;
    let mut acc = 0u64;
    for &(idx, w) in weights {
        if w == 0 {
            continue;
        }
        acc += w as u64;
        if target < acc {
            return idx;
        }
    }
    weights[0].0
}

fn expand_lorebook_key_macros<'a>(
    key: &'a str,
    escape_for_regex: bool,
    options: &LorebookMatchOptions,
) -> std::borrow::Cow<'a, str> {
    if !key.contains("{{") {
        return std::borrow::Cow::Borrowed(key);
    }
    let mut out = String::with_capacity(key.len());
    let mut rest = key;
    let mut changed = false;
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let Some(end) = after.find("}}") else {
            out.push_str(&rest[start..]);
            rest = "";
            break;
        };
        let tok = after[..end].trim();
        let replacement = if tok.eq_ignore_ascii_case("char") {
            options
                .char_name
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
        } else if tok.eq_ignore_ascii_case("user") {
            options
                .user_name
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
        } else {
            None
        };
        if let Some(val) = replacement {
            changed = true;
            if escape_for_regex {
                out.push_str(&regex::escape(val));
            } else {
                out.push_str(val);
            }
        } else {
            out.push_str("{{");
            out.push_str(&after[..end]);
            out.push_str("}}");
        }
        rest = &after[end + 2..];
    }
    out.push_str(rest);
    if changed {
        std::borrow::Cow::Owned(out)
    } else {
        std::borrow::Cow::Borrowed(key)
    }
}

fn entry_keys_match(
    entry: &LorebookEntry,
    window_raw: &str,
    window_lower: &str,
    options: &LorebookMatchOptions,
) -> bool {
    let match_key = |raw_key: &str| {
        let is_regex_key = entry.use_regex || parse_js_regex_literal(raw_key).is_some();
        let expanded = expand_lorebook_key_macros(raw_key, is_regex_key, options);
        key_matches(
            expanded.as_ref(),
            entry.use_regex,
            entry.case_sensitive,
            entry.match_whole_words,
            window_raw,
            window_lower,
        )
    };
    let primary_hit = entry
        .keys
        .iter()
        .map(|key| key.trim())
        .filter(|key| !key.is_empty())
        .any(match_key);
    if !primary_hit {
        return false;
    }
    if !entry.selective {
        return true;
    }
    let sec_keys: Vec<&str> = entry
        .secondary_keys
        .iter()
        .map(|key| key.trim())
        .filter(|key| !key.is_empty())
        .collect();
    if sec_keys.is_empty() {
        return true;
    }
    match entry.selective_logic {
        LorebookSelectiveLogic::AndAny => sec_keys.iter().any(|k| match_key(k)),
        LorebookSelectiveLogic::AndAll => sec_keys.iter().all(|k| match_key(k)),
        LorebookSelectiveLogic::NotAny => !sec_keys.iter().any(|k| match_key(k)),
        LorebookSelectiveLogic::NotAll => !sec_keys.iter().all(|k| match_key(k)),
    }
}

fn compose_scan_window(
    turn_texts: &[String],
    current_user_text: &str,
    scan_depth: Option<usize>,
) -> (String, String) {
    let user_trimmed = current_user_text.trim();
    let history_limit = scan_depth.map(|depth| {
        if user_trimmed.is_empty() {
            depth
        } else {
            depth.saturating_sub(1)
        }
    });
    let slice = match history_limit {
        Some(0) => &[][..],
        Some(limit) if limit < turn_texts.len() => &turn_texts[turn_texts.len() - limit..],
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
    if !user_trimmed.is_empty() {
        if !raw.is_empty() {
            raw.push('\n');
        }
        raw.push_str(user_trimmed);
    }
    let lower = raw.to_lowercase();
    (raw, lower)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
struct LorebookRegexFlags {
    case_insensitive: bool,
    multi_line: bool,
    dot_matches_new_line: bool,
}

enum CompiledLorebookRegex {
    Linear(regex::Regex),
    Fancy(fancy_regex::Regex),
}

impl CompiledLorebookRegex {
    fn is_match(&self, text: &str) -> bool {
        match self {
            Self::Linear(re) => re.is_match(text),
            Self::Fancy(re) => re.is_match(text).unwrap_or(false),
        }
    }
}

fn cached_lorebook_regex(
    pattern: &str,
    flags: LorebookRegexFlags,
) -> Option<std::sync::Arc<CompiledLorebookRegex>> {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex, OnceLock};

    static CACHE: OnceLock<
        Mutex<HashMap<(String, LorebookRegexFlags), Option<Arc<CompiledLorebookRegex>>>>,
    > = OnceLock::new();
    const MAX_ENTRIES: usize = 512;
    const FANCY_BACKTRACK_LIMIT: usize = 100_000;

    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let key = (pattern.to_string(), flags);
    if let Ok(guard) = cache.lock() {
        if let Some(hit) = guard.get(&key) {
            return hit.clone();
        }
    }

    let compiled = regex::RegexBuilder::new(pattern)
        .size_limit(64 * 1024)
        .case_insensitive(flags.case_insensitive)
        .multi_line(flags.multi_line)
        .dot_matches_new_line(flags.dot_matches_new_line)
        .build()
        .ok()
        .map(CompiledLorebookRegex::Linear)
        .or_else(|| {
            let mut inline_flags = String::new();
            if flags.case_insensitive {
                inline_flags.push('i');
            }
            if flags.multi_line {
                inline_flags.push('m');
            }
            if flags.dot_matches_new_line {
                inline_flags.push('s');
            }
            let fancy_pat = if inline_flags.is_empty() {
                pattern.to_string()
            } else {
                format!("(?{inline_flags}){pattern}")
            };
            fancy_regex::RegexBuilder::new(&fancy_pat)
                .backtrack_limit(FANCY_BACKTRACK_LIMIT)
                .delegate_size_limit(64 * 1024)
                .build()
                .ok()
                .map(CompiledLorebookRegex::Fancy)
        })
        .map(Arc::new);

    if let Ok(mut guard) = cache.lock() {
        if guard.len() >= MAX_ENTRIES {
            guard.clear();
        }
        guard.insert(key, compiled.clone());
    }
    compiled
}

fn is_ascii_word_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

fn key_matches(
    key: &str,
    force_regex: bool,
    case_sensitive: bool,
    match_whole_words: bool,
    haystack_raw: &str,
    haystack_lower: &str,
) -> bool {
    if let Some((pattern, flags)) = parse_js_regex_literal(key) {
        if let Some(re) = cached_lorebook_regex(pattern, flags) {
            return re.is_match(haystack_raw);
        }
    } else if force_regex {
        let flags = LorebookRegexFlags {
            case_insensitive: !case_sensitive,
            ..Default::default()
        };
        if let Some(re) = cached_lorebook_regex(key, flags) {
            return re.is_match(haystack_raw);
        }
    }
    if match_whole_words {
        let left_ascii_word = key.chars().next().is_some_and(is_ascii_word_char);
        let right_ascii_word = key.chars().last().is_some_and(is_ascii_word_char);
        if left_ascii_word || right_ascii_word {
            let escaped = regex::escape(key);
            let prefix = if left_ascii_word { r"(?-u:\b)" } else { "" };
            let suffix = if right_ascii_word { r"(?-u:\b)" } else { "" };
            let pat = format!("{prefix}{escaped}{suffix}");
            let flags = LorebookRegexFlags {
                case_insensitive: !case_sensitive,
                ..Default::default()
            };
            if let Some(re) = cached_lorebook_regex(&pat, flags) {
                return re.is_match(haystack_raw);
            }
        }
    }
    if case_sensitive {
        haystack_raw.contains(key)
    } else {
        haystack_lower.contains(&key.to_lowercase())
    }
}

fn parse_js_regex_literal(key: &str) -> Option<(&str, LorebookRegexFlags)> {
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
    Some((
        pattern,
        LorebookRegexFlags {
            case_insensitive: flags.contains('i'),
            multi_line: flags.contains('m'),
            dot_matches_new_line: flags.contains('s'),
        },
    ))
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
            selective_logic: LorebookSelectiveLogic::AndAny,
            exclude_recursion: false,
            sticky: None,
            cooldown: None,
            delay: None,
            use_probability: false,
            probability: 100,
            group: String::new(),
            group_weight: 100,
            outlet_name: None,
            delay_until_recursion: None,
            extensions: None,
        }
    }

    #[test]
    fn default_deterministic_matching_never_activates_semantic_only_entries() {
        let mut constant = entry("const", &[], "World rule: magic obeys conservation.", 5);
        constant.constant = true;
        let kw = entry("guild", &["魔法协会", "guild"], "The Magic Guild sits on the hill.", 20);
        let sem = entry("harbor", &["unmatched_key"], "Harbor fog rises at dusk.", 99);
        let mut selective = entry("secret", &["key"], "Hidden vault behind the clock.", 30);
        selective.selective = true;
        selective.secondary_keys = vec!["midnight".into()];

        let mut scores = HashMap::new();
        scores.insert("harbor".into(), 0.96);

        let matched = match_lorebook_entries(
            &[kw, sem, constant, selective],
            "We visited the Magic Guild with a key at noon.",
            &scores,
            LorebookBudget {
                max_entries: 4,
                max_chars: 500,
                semantic_threshold: 0.42,
                recursive_depth: 1,
            },
        );
        let ids: Vec<&str> = matched.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, vec!["const", "guild"]);
        assert!(matched[0].constant);
        assert!(matched[1].matched_by_keyword);
        assert!(matched.iter().all(|m| !m.matched_by_semantic));
    }

    #[test]
    fn opt_in_semantic_enforces_080_floor_and_prioritizes_deterministic_hits_first() {
        let kw_low_prio = entry("kw_low", &["lantern"], "Lantern lore.", 5);
        let rec_low_prio = entry("rec_low", &["Lantern lore"], "Recursive lantern lore.", 1);
        let sem_below_floor = entry("sem_noisy", &["never_hit"], "Noisy false positive.", 100);
        let sem_high = entry("sem_strong", &["also_never_hit"], "Strong semantic match.", 100);

        let mut scores = HashMap::new();
        scores.insert("sem_noisy".into(), 0.78);
        scores.insert("sem_strong".into(), 0.85);

        let opts = LorebookMatchOptions {
            use_semantic: true,
            ..Default::default()
        };

        // Even with legacy 0.42 threshold in budget, 0.78 must NOT activate;
        // and deterministic keyword + recursive hits (priority 5 & 1) must beat
        // semantic-only hit (priority 100) for budget ordering.
        let matched = match_lorebook_entries_with_options(
            &[
                sem_noisy_clone(&sem_below_floor),
                sem_high.clone(),
                kw_low_prio.clone(),
                rec_low_prio.clone(),
            ],
            &[],
            "She lit the lantern.",
            &scores,
            LorebookBudget {
                max_entries: 3,
                max_chars: 500,
                semantic_threshold: 0.42,
                recursive_depth: 1,
            },
            opts.clone(),
            None,
        );
        let ids: Vec<&str> = matched.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, vec!["kw_low", "rec_low", "sem_strong"]);
        assert!(matched[0].matched_by_keyword);
        assert!(matched[1].matched_by_recursion);
        assert!(matched[2].matched_by_semantic);

        // With max_entries = 2, semantic-only entry (priority 100) must NOT crowd out
        // either deterministic keyword or recursive hits (priority 5 & 1).
        let tight = match_lorebook_entries_with_options(
            &[sem_below_floor, sem_high, kw_low_prio, rec_low_prio],
            &[],
            "She lit the lantern.",
            &scores,
            LorebookBudget {
                max_entries: 2,
                max_chars: 500,
                semantic_threshold: 0.42,
                recursive_depth: 1,
            },
            opts,
            None,
        );
        let tight_ids: Vec<&str> = tight.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(tight_ids, vec!["kw_low", "rec_low"]);
    }

    fn sem_noisy_clone(e: &LorebookEntry) -> LorebookEntry {
        e.clone()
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

    #[test]
    fn protects_constant_entries_without_starving_dynamic_keyword_budget() {
        let mut const_a = entry("const_a", &[], &"C".repeat(600), 10);
        const_a.constant = true;
        let mut const_b = entry("const_b", &[], &"D".repeat(600), 10);
        const_b.constant = true;
        let kw = entry("kw_hit", &["灯塔"], "港湾灯塔在黄昏时点亮。", 20);

        let matched = match_lorebook_entries(
            &[const_a, const_b, kw],
            "她望向港湾灯塔。",
            &HashMap::new(),
            LorebookBudget {
                max_entries: 1,
                max_chars: 500,
                semantic_threshold: 0.5,
                recursive_depth: 0,
            },
        );
        let ids: Vec<&str> = matched.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, vec!["const_a", "const_b", "kw_hit"]);
    }

    #[test]
    fn supports_selective_logic_variants_and_separate_recursion_guards() {
        let mut and_all = entry("and_all", &["castle"], "Needs both night and key.", 10);
        and_all.selective = true;
        and_all.selective_logic = LorebookSelectiveLogic::AndAll;
        and_all.secondary_keys = vec!["night".into(), "key".into()];

        let mut not_any = entry("not_any", &["castle"], "Only when not sunny.", 10);
        not_any.selective = true;
        not_any.selective_logic = LorebookSelectiveLogic::NotAny;
        not_any.secondary_keys = vec!["sunny".into(), "noon".into()];

        let mut not_all = entry("not_all", &["castle"], "Active unless both rain and fog.", 10);
        not_all.selective = true;
        not_all.selective_logic = LorebookSelectiveLogic::NotAll;
        not_all.secondary_keys = vec!["rain".into(), "fog".into()];

        let matched = match_lorebook_entries(
            &[and_all.clone(), not_any.clone(), not_all.clone()],
            "castle at night with rain",
            &HashMap::new(),
            LorebookBudget::default(),
        );
        let ids: Vec<&str> = matched.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, vec!["not_all", "not_any"]);

        // Separate prevent_recursion vs exclude_recursion:
        // - `src_prevent` matches directly, but `prevent_recursion` stops it from triggering `child_from_prevent`.
        // - `src_ok` triggers `child_ok`, but `child_excluded` (`exclude_recursion`) refuses recursive trigger.
        let mut src_prevent = entry("src_prevent", &["alpha"], "mentions beta_token", 20);
        src_prevent.prevent_recursion = true;
        let child_from_prevent = entry("child_from_prevent", &["beta_token"], "should not trigger", 10);
        let src_ok = entry("src_ok", &["alpha"], "mentions gamma_token", 20);
        let child_ok = entry("child_ok", &["gamma_token"], "recursively triggered", 10);
        let mut child_excluded = entry("child_excluded", &["gamma_token"], "excluded from recursion", 10);
        child_excluded.exclude_recursion = true;

        let rec = match_lorebook_entries(
            &[src_prevent, child_from_prevent, src_ok, child_ok, child_excluded],
            "alpha",
            &HashMap::new(),
            LorebookBudget::default(),
        );
        let rec_ids: Vec<&str> = rec.iter().map(|m| m.id.as_str()).collect();
        assert!(rec_ids.contains(&"src_prevent"));
        assert!(rec_ids.contains(&"src_ok"));
        assert!(rec_ids.contains(&"child_ok"));
        assert!(!rec_ids.contains(&"child_from_prevent"));
        assert!(!rec_ids.contains(&"child_excluded"));
    }

    #[test]
    fn supports_delay_sticky_cooldown_probability_group_and_default_scan_depth() {
        let mut delayed = entry("delayed_lore", &["portal"], "Opens from turn 3.", 20);
        delayed.delay = Some(3);

        let mut sticky_cd = entry("sticky_cd", &["relic"], "Glows for 2 extra turns, cools 2.", 20);
        sticky_cd.sticky = Some(2);
        sticky_cd.cooldown = Some(2);

        let mut zero_prob = entry("zero_prob", &["relic"], "Never triggers.", 20);
        zero_prob.use_probability = true;
        zero_prob.probability = 0;

        let mut grp_low = entry("grp_low", &["guild"], "Low weight branch", 20);
        grp_low.group = "faction".into();
        grp_low.group_weight = 0;
        let mut grp_high = entry("grp_high", &["guild"], "High weight branch", 15);
        grp_high.group = "faction".into();
        grp_high.group_weight = 100;

        let mut temporal = LorebookTemporalState::default();
        // Turn 1: `delayed` blocked (<3), `sticky_cd` activates (sticky until 3, cooldown until 5),
        // `zero_prob` skipped, `grp_high` beats `grp_low`.
        let t1 = match_lorebook_entries_with_options(
            &[delayed.clone(), sticky_cd.clone(), zero_prob.clone(), grp_low.clone(), grp_high.clone()],
            &[],
            "portal relic guild",
            &HashMap::new(),
            LorebookBudget::default(),
            LorebookMatchOptions {
                current_turn: 1,
                default_scan_depth: Some(4),
                roll_seed: 42,
                use_semantic: false,
                ..Default::default()
            },
            Some(&mut temporal),
        );
        let t1_ids: Vec<&str> = t1.iter().map(|m| m.id.as_str()).collect();
        assert!(t1_ids.contains(&"sticky_cd"));
        assert!(t1_ids.contains(&"grp_high"));
        assert!(!t1_ids.contains(&"grp_low"));
        assert!(!t1_ids.contains(&"delayed_lore"));
        assert!(!t1_ids.contains(&"zero_prob"));

        // Turn 3: `delayed_lore` unlocks; `sticky_cd` stays active WITHOUT keyword!
        let t3 = match_lorebook_entries_with_options(
            &[delayed.clone(), sticky_cd.clone()],
            &[],
            "portal only",
            &HashMap::new(),
            LorebookBudget::default(),
            LorebookMatchOptions {
                current_turn: 3,
                default_scan_depth: Some(4),
                roll_seed: 42,
                use_semantic: false,
                ..Default::default()
            },
            Some(&mut temporal),
        );
        assert!(t3.iter().any(|m| m.id == "delayed_lore"));
        assert!(t3.iter().any(|m| m.id == "sticky_cd" && m.matched_by_sticky));

        // Turn 4: `sticky_cd` is on cooldown (until 5), so even with "relic" keyword it must NOT fire.
        let t4 = match_lorebook_entries_with_options(
            &[sticky_cd.clone()],
            &[],
            "relic again",
            &HashMap::new(),
            LorebookBudget::default(),
            LorebookMatchOptions {
                current_turn: 4,
                default_scan_depth: Some(4),
                roll_seed: 42,
                use_semantic: false,
                ..Default::default()
            },
            Some(&mut temporal),
        );
        assert!(t4.is_empty());

        // Turn 6: cooldown expired, `sticky_cd` can fire again.
        let t6 = match_lorebook_entries_with_options(
            &[sticky_cd],
            &[],
            "relic returns",
            &HashMap::new(),
            LorebookBudget::default(),
            LorebookMatchOptions {
                current_turn: 6,
                default_scan_depth: Some(4),
                roll_seed: 42,
                use_semantic: false,
                ..Default::default()
            },
            Some(&mut temporal),
        );
        assert_eq!(t6.len(), 1);
        assert!(!t6[0].matched_by_sticky);

        // Default scan depth limits old turn scanning when entry.scan_depth is None.
        let old_turns: Vec<String> = vec![
            "ancient_sigil".into(),
            "turn2".into(),
            "turn3".into(),
            "turn4".into(),
            "turn5".into(),
        ];
        let sigil = entry("sigil", &["ancient_sigil"], "Old sigil lore", 10);
        let capped = match_lorebook_entries_with_options(
            &[sigil],
            &old_turns,
            "nothing new",
            &HashMap::new(),
            LorebookBudget::default(),
            LorebookMatchOptions {
                current_turn: 5,
                default_scan_depth: Some(4),
                roll_seed: 1,
                use_semantic: false,
                ..Default::default()
            },
            None,
        );
        assert!(capped.is_empty(), "default_scan_depth=4 must ignore turn 1 of 5");
    }

    #[test]
    fn expands_char_and_user_macros_inside_lorebook_keys() {
        let mut room = entry("user_room", &["{{user}}的房间"], "房间里挂着旅途地图。", 20);
        room.selective = true;
        room.secondary_keys = vec!["{{char}}".into()];

        let matched = match_lorebook_entries_with_options(
            &[room],
            &[],
            "顾清澜走进了龙傲天的房间。",
            &HashMap::new(),
            LorebookBudget::default(),
            LorebookMatchOptions {
                char_name: Some("顾清澜".into()),
                user_name: Some("龙傲天".into()),
                ..Default::default()
            },
            None,
        );
        assert_eq!(matched.len(), 1);
        assert_eq!(matched[0].id, "user_room");
        assert!(matched[0].matched_by_keyword);
    }

    #[test]
    fn delay_until_recursion_gates_initial_and_stepped_recursion() {
        let root = entry("root_trigger", &["lantern"], "mentions spire_key", 30);
        let mut rec1 = entry("rec_lvl1", &["spire_key"], "mentions vault_key", 20);
        rec1.delay_until_recursion = Some(1);
        let mut rec2 = entry("rec_lvl2", &["vault_key"], "Deepest vault secret.", 10);
        rec2.delay_until_recursion = Some(2);
        let mut direct_delayed = entry("direct_delayed", &["lantern"], "Should not fire on pass 0", 25);
        direct_delayed.delay_until_recursion = Some(1);

        // Even though `direct_delayed` matches "lantern" directly, delay_until_recursion=1 blocks pass 0.
        // `root_trigger` fires on pass 0 -> triggers `rec_lvl1` on recursion level 1 -> triggers `rec_lvl2` on level 2.
        let matched = match_lorebook_entries(
            &[root, rec1, rec2, direct_delayed],
            "She lit the lantern.",
            &HashMap::new(),
            LorebookBudget {
                max_entries: 8,
                max_chars: 4000,
                semantic_threshold: 0.8,
                recursive_depth: 2,
            },
        );
        let ids: Vec<&str> = matched.iter().map(|m| m.id.as_str()).collect();
        assert!(ids.contains(&"root_trigger"));
        assert!(ids.contains(&"rec_lvl1"));
        assert!(ids.contains(&"rec_lvl2"));
        assert!(!ids.contains(&"direct_delayed"));

        // Verify serde compat: bool `true` -> Some(1), `false` -> None, integer `2` -> Some(2).
        let e_true: LorebookEntry = serde_json::from_value(serde_json::json!({
            "id": "d_true",
            "content": "x",
            "delayUntilRecursion": true
        }))
        .unwrap();
        assert_eq!(e_true.delay_until_recursion, Some(1));
        let e_false: LorebookEntry = serde_json::from_value(serde_json::json!({
            "id": "d_false",
            "content": "x",
            "delayUntilRecursion": false
        }))
        .unwrap();
        assert_eq!(e_false.delay_until_recursion, None);
        let e_num: LorebookEntry = serde_json::from_value(serde_json::json!({
            "id": "d_num",
            "content": "x",
            "delayUntilRecursion": 2
        }))
        .unwrap();
        assert_eq!(e_num.delay_until_recursion, Some(2));
    }

    #[test]
    fn migrate_legacy_bare_card_keys_preserves_unique_card_state_without_cross_book_bleed() {
        let mut state = LorebookTemporalState::default();
        state.entries.insert(
            "card_unique".into(),
            LorebookEntryTemporal {
                sticky_until_turn: 4,
                cooldown_until_turn: 6,
            },
        );
        state.entries.insert(
            "shared_id".into(),
            LorebookEntryTemporal {
                sticky_until_turn: 5,
                cooldown_until_turn: 8,
            },
        );
        state.entries.insert(
            "already_migrated".into(),
            LorebookEntryTemporal {
                sticky_until_turn: 2,
                cooldown_until_turn: 2,
            },
        );
        state.entries.insert(
            "card::already_migrated".into(),
            LorebookEntryTemporal {
                sticky_until_turn: 9,
                cooldown_until_turn: 11,
            },
        );
        state.entries.insert(
            "wb_only_bare".into(),
            LorebookEntryTemporal {
                sticky_until_turn: 3,
                cooldown_until_turn: 5,
            },
        );

        let card_ids = ["card_unique", "shared_id", "already_migrated"];
        let standalone_ids: HashSet<&str> = ["shared_id", "wb_only_bare"].into_iter().collect();

        state.migrate_legacy_bare_card_keys(&card_ids, &standalone_ids);

        // Unique card entry migrated cleanly and bare key removed.
        assert!(!state.entries.contains_key("card_unique"));
        assert_eq!(
            state.entries.get("card::card_unique"),
            Some(&LorebookEntryTemporal {
                sticky_until_turn: 4,
                cooldown_until_turn: 6,
            })
        );
        // Existing namespaced key is never overwritten by a stale bare key.
        assert_eq!(
            state.entries.get("card::already_migrated"),
            Some(&LorebookEntryTemporal {
                sticky_until_turn: 9,
                cooldown_until_turn: 11,
            })
        );
        // Shared ID across card + standalone is NOT blindly migrated.
        assert!(!state.entries.contains_key("card::shared_id"));
        assert!(state.entries.contains_key("shared_id"));
        // Standalone-only bare key is never migrated to a book namespace.
        assert!(!state.entries.contains_key("card::wb_only_bare"));
        assert!(state.entries.contains_key("wb_only_bare"));
    }

    #[test]
    fn match_whole_words_supports_cjk_and_punctuation_keys_while_preserving_ascii_boundaries() {
        let mut cjk = entry("cjk_sword", &["银月剑"], "Silver Moon Blade lore.", 20);
        cjk.match_whole_words = true;

        let mut cpp = entry("cpp_lang", &["C++"], "C++ systems language.", 15);
        cpp.match_whole_words = true;

        let mut ascii = entry("cat_word", &["cat"], "A small feline.", 10);
        ascii.match_whole_words = true;

        // CJK key matches inside continuous Chinese prose; C++ matches with trailing punctuation;
        // ASCII `cat` must NOT match `category`.
        let m1 = match_lorebook_entries(
            &[cjk.clone(), cpp.clone(), ascii.clone()],
            "她拔出银月剑，用C++记录category信息。",
            &HashMap::new(),
            LorebookBudget::default(),
        );
        let ids1: Vec<&str> = m1.iter().map(|m| m.id.as_str()).collect();
        assert!(ids1.contains(&"cjk_sword"), "CJK whole-word key must match: {ids1:?}");
        assert!(ids1.contains(&"cpp_lang"), "Punctuation key `C++` must match: {ids1:?}");
        assert!(!ids1.contains(&"cat_word"), "ASCII `cat` must not match `category`: {ids1:?}");

        // ASCII `cat` matches standalone and next to CJK; `AC++` must not match `C++`.
        let m2 = match_lorebook_entries(
            &[cpp, ascii],
            "她的cat不会写AC++。",
            &HashMap::new(),
            LorebookBudget::default(),
        );
        let ids2: Vec<&str> = m2.iter().map(|m| m.id.as_str()).collect();
        assert!(ids2.contains(&"cat_word"), "ASCII `cat` next to CJK should match: {ids2:?}");
        assert!(!ids2.contains(&"cpp_lang"), "`AC++` must not match `C++`: {ids2:?}");
    }

    #[test]
    fn js_regex_literals_support_m_s_flags_and_bounded_lookarounds() {
        let lookbehind = entry("like_pos", &[r"/(?<!不)喜欢/"], "Positive affection.", 30);
        let lookahead = entry("sword_only", &[r"/剑(?!鞘)/"], "Naked blade.", 25);
        let multiline = entry("line_start", &[r"/^第二章/m"], "Chapter 2 lore.", 20);
        let dotall = entry("cross_line", &[r"/密室.*钥匙/s"], "Vault key lore.", 15);

        let hit = match_lorebook_entries(
            &[
                lookbehind.clone(),
                lookahead.clone(),
                multiline.clone(),
                dotall.clone(),
            ],
            "开篇\n第二章\n她很喜欢那把银月剑，密室\n里藏着钥匙。",
            &HashMap::new(),
            LorebookBudget::default(),
        );
        let hit_ids: Vec<&str> = hit.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(
            hit_ids,
            vec!["like_pos", "sword_only", "line_start", "cross_line"]
        );

        // Negative lookbehind & lookahead reject negated forms; multiline/dotall respect boundaries.
        let miss = match_lorebook_entries(
            &[lookbehind, lookahead, multiline, dotall],
            "序章：她不喜欢抚摸剑鞘，这里不是第二章，密室里没有门。",
            &HashMap::new(),
            LorebookBudget::default(),
        );
        assert!(miss.is_empty(), "negated lookarounds must not trigger: {miss:?}");
    }

    #[test]
    fn compose_scan_window_honors_exact_scan_depth_without_off_by_one() {
        let turns = vec![
            "turn1_alpha".to_string(),
            "turn2_beta".to_string(),
        ];
        // With non-empty current message, scan_depth=1 scans ONLY current (1 message total).
        let (w1, _) = compose_scan_window(&turns, "current_gamma", Some(1));
        assert_eq!(w1, "current_gamma");

        // scan_depth=2 scans last history turn + current (2 messages total).
        let (w2, _) = compose_scan_window(&turns, "current_gamma", Some(2));
        assert_eq!(w2, "turn2_beta\ncurrent_gamma");

        // With empty current message, scan_depth=1 scans the latest history turn.
        let (w_empty, _) = compose_scan_window(&turns, "   ", Some(1));
        assert_eq!(w_empty, "turn2_beta");

        // End-to-end matcher check: scan_depth=1 ignores turn2_beta when current_user_text is non-empty.
        let mut depth1_prev = entry("depth1_prev", &["turn2_beta"], "Should not match at depth 1.", 10);
        depth1_prev.scan_depth = Some(1);
        let mut depth1_cur = entry("depth1_cur", &["current_gamma"], "Matches current at depth 1.", 10);
        depth1_cur.scan_depth = Some(1);
        let matched = match_lorebook_entries_with_turns(
            &[depth1_prev, depth1_cur],
            &turns,
            "current_gamma",
            &HashMap::new(),
            LorebookBudget::default(),
        );
        let ids: Vec<&str> = matched.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, vec!["depth1_cur"]);
    }

    #[test]
    fn inclusion_group_losers_do_not_leak_recursive_children() {
        // Pass 0 group: `grp_win` (weight 100) beats `grp_lose` (weight 0).
        // `grp_lose` mentions `loser_child_tok`, which MUST NOT trigger `loser_child`.
        let mut grp_win = entry("grp_win", &["trigger"], "leads to winner_child_tok", 20);
        grp_win.group = "route".into();
        grp_win.group_weight = 100;

        let mut grp_lose = entry("grp_lose", &["trigger"], "leads to loser_child_tok", 20);
        grp_lose.group = "route".into();
        grp_lose.group_weight = 0;

        let winner_child = entry("winner_child", &["winner_child_tok"], "Winner branch child.", 15);
        let loser_child = entry("loser_child", &["loser_child_tok"], "Contradictory loser child!", 15);

        // Also verify recursive-step group exclusion: step 1 triggers both `rec_g_win` and `rec_g_lose`
        // in group `subroute`; `rec_g_lose`'s step-2 child `rec_loser_grandchild` must not leak.
        let mut rec_g_win = entry("rec_g_win", &["winner_child_tok"], "reaches sub_win_tok", 10);
        rec_g_win.group = "subroute".into();
        rec_g_win.group_weight = 100;

        let mut rec_g_lose = entry("rec_g_lose", &["winner_child_tok"], "reaches sub_lose_tok", 10);
        rec_g_lose.group = "subroute".into();
        rec_g_lose.group_weight = 0;

        let sub_win_grandchild = entry("sub_win_grandchild", &["sub_win_tok"], "Grandchild winner.", 5);
        let sub_lose_grandchild = entry("sub_lose_grandchild", &["sub_lose_tok"], "Grandchild loser!", 5);

        let matched = match_lorebook_entries_with_options(
            &[
                grp_win,
                grp_lose,
                winner_child,
                loser_child,
                rec_g_win,
                rec_g_lose,
                sub_win_grandchild,
                sub_lose_grandchild,
            ],
            &[],
            "trigger",
            &HashMap::new(),
            LorebookBudget {
                max_entries: 10,
                max_chars: 4000,
                semantic_threshold: 0.8,
                recursive_depth: 2,
            },
            LorebookMatchOptions {
                roll_seed: 7,
                ..Default::default()
            },
            None,
        );
        let ids: Vec<&str> = matched.iter().map(|m| m.id.as_str()).collect();
        assert!(ids.contains(&"grp_win"), "winner should be present: {ids:?}");
        assert!(ids.contains(&"winner_child"), "winner's child should be present: {ids:?}");
        assert!(ids.contains(&"rec_g_win"), "recursive group winner should be present: {ids:?}");
        assert!(
            ids.contains(&"sub_win_grandchild"),
            "recursive winner's grandchild should be present: {ids:?}"
        );
        assert!(!ids.contains(&"grp_lose"), "group loser must be dropped: {ids:?}");
        assert!(!ids.contains(&"loser_child"), "group loser's recursive child must NOT leak: {ids:?}");
        assert!(!ids.contains(&"rec_g_lose"), "recursive group loser must be dropped: {ids:?}");
        assert!(
            !ids.contains(&"sub_lose_grandchild"),
            "recursive group loser's grandchild must NOT leak: {ids:?}"
        );
    }
}
