//! Bounded index probes; full-query scoring still decides final recall order.
use super::escape_like_pattern;

pub(super) fn patterns(query: &str) -> Vec<String> {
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
    let mut seen = std::collections::HashSet::new();
    terms
        .into_iter()
        .filter(|term| !term.trim().is_empty() && seen.insert(term.clone()))
        .take(16)
        .map(|term| format!("%{}%", escape_like_pattern(&term)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infra::database::{
        postgres::PgExecutor, postgres_memory::PostgresMemoryRepository, MemoryRepo,
    };

}
