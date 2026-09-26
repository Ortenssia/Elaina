//! Immutable lore and prepared matching rules, published without holding a DB lock.
use crate::{interface::LoreEntry, Result};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

pub struct LoreSnapshot {
    pub(super) entries: Vec<LoreEntry>,
    pub(super) matchers: Vec<LoreMatcher>,
}

impl LoreSnapshot {
    pub fn new(entries: Vec<LoreEntry>) -> Self {
        let matchers = entries.iter().map(LoreMatcher::new).collect();
        Self { entries, matchers }
    }
}

pub(super) struct LoreMatcher {
    keys: Vec<String>,
    folded_keys: Vec<String>,
    secondary: Vec<String>,
    regexes: Vec<regex::Regex>,
    mode: String,
    case_sensitive: bool,
}

impl LoreMatcher {
    fn new(entry: &LoreEntry) -> Self {
        let split = |text: &str| {
            text.split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .collect::<Vec<_>>()
        };
        let keys = split(&entry.key);
        let folded_keys = keys.iter().map(|key| key.to_lowercase()).collect();
        let secondary = split(&entry.secondary_keys)
            .into_iter()
            .map(|key| {
                if entry.case_sensitive {
                    key
                } else {
                    key.to_lowercase()
                }
            })
            .collect();
        let flags = if entry.case_sensitive { "" } else { "(?i)" };
        let regexes = match entry.match_mode.as_str() {
            "word" | "regex" => keys
                .iter()
                .filter_map(|key| {
                    let pattern = if entry.match_mode == "word" {
                        format!(r"{flags}\b{}\b", regex::escape(key))
                    } else {
                        format!("{flags}{key}")
                    };
                    regex::Regex::new(&pattern).ok()
                })
                .collect(),
            _ => Vec::new(),
        };
        Self {
            keys,
            folded_keys,
            secondary,
            regexes,
            mode: entry.match_mode.clone(),
            case_sensitive: entry.case_sensitive,
        }
    }

    pub(super) fn matches(&self, text: &str, folded: &str) -> bool {
        let (search, keys) = if self.case_sensitive {
            (text, &self.keys)
        } else {
            (folded, &self.folded_keys)
        };
        let primary = match self.mode.as_str() {
            "word" | "regex" => self.regexes.iter().any(|regex| regex.is_match(text)),
            "exact" => keys.iter().any(|key| search == key),
            _ => keys.iter().any(|key| search.contains(key)),
        };
        primary && self.secondary.iter().all(|key| search.contains(key))
    }

    pub(super) fn matches_keywords(&self, keywords: &[String]) -> bool {
        keywords
            .iter()
            .filter(|word| !word.trim().is_empty())
            .any(|word| {
                let folded;
                let (word, keys) = if self.case_sensitive {
                    (word.as_str(), &self.keys)
                } else {
                    folded = word.to_lowercase();
                    (folded.as_str(), &self.folded_keys)
                };
                keys.iter()
                    .any(|key| word.contains(key) || key.contains(word))
            })
    }
}

#[derive(Default)]
struct State {
    generation: u64,
    value: Option<(Instant, Arc<LoreSnapshot>)>,
}

#[derive(Default)]
pub(super) struct LoreCache {
    state: RwLock<State>,
    refresh: Mutex<()>,
}

impl LoreCache {
    fn fresh(&self, ttl: Duration) -> Option<Arc<LoreSnapshot>> {
        self.state
            .read()
            .unwrap_or_else(|p| p.into_inner())
            .value
            .as_ref()
            .filter(|(at, _)| at.elapsed() < ttl)
            .map(|(_, snapshot)| snapshot.clone())
    }

    pub(super) fn get_or_load(
        &self,
        ttl: Duration,
        load: impl FnOnce() -> Result<Vec<LoreEntry>>,
    ) -> Result<Arc<LoreSnapshot>> {
        if let Some(snapshot) = self.fresh(ttl) {
            return Ok(snapshot);
        }
        let _refresh = self.refresh.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(snapshot) = self.fresh(ttl) {
            return Ok(snapshot);
        }
        let generation = self
            .state
            .read()
            .unwrap_or_else(|p| p.into_inner())
            .generation;
        let snapshot = Arc::new(LoreSnapshot::new(load()?));
        let mut state = self.state.write().unwrap_or_else(|p| p.into_inner());
        // A release during I/O must not republish the released generation.
        if state.generation == generation {
            state.value = Some((Instant::now(), snapshot.clone()));
        }
        Ok(snapshot)
    }

    pub(super) fn release(&self) -> bool {
        let mut state = self.state.write().unwrap_or_else(|p| p.into_inner());
        state.generation = state.generation.wrapping_add(1);
        state.value.take().is_some()
    }
}

#[cfg(test)]
mod tests;
