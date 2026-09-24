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

    #[test]
    fn old_named_topics_survive_natural_questions_beyond_recent_window() {
        let repo = PostgresMemoryRepository::new_for_tests().unwrap();
        repo.record_memory_exchange(
            "amberobservatory 是观星地点，京都可以买苏打水",
            "",
            "我记得这个地点和饮料",
            "target",
            false,
        )
        .unwrap();
        repo.record_memory_exchange(
            "amberobservatory 苏打水 other_session_secret",
            "",
            "private",
            "other",
            false,
        )
        .unwrap();
        repo.database().connection().unwrap().execute("INSERT INTO dialogue_history(session_id,sender,zh_text) SELECT 'target','user','unrelated record ' || n FROM generate_series(1,1000) n", &[]).unwrap();
        for query in [
            "还记得 amberobservatory 吗？",
            "以前提到的苏打水呢？",
            "还记得京都吗？",
        ] {
            let result = repo.search_dialogue_history(query, 2, "target").unwrap();
            assert!(
                result
                    .iter()
                    .any(|turn| turn.zh_text.contains("amberobservatory")),
                "{query}"
            );
            assert!(result
                .iter()
                .any(|turn| turn.zh_text == "我记得这个地点和饮料"));
            assert!(!result
                .iter()
                .any(|turn| turn.zh_text.contains("other_session_secret")));
        }
    }

    #[test]
    fn probes_are_bounded_and_sql_wildcards_stay_literal() {
        let values = patterns("remember 100%_abc");
        assert!(values.contains(&"%remember 100\\%\\_abc%".to_string()));
        assert_eq!(patterns("京都"), vec!["%京都%"]);
        assert!(patterns(&"abcdefghijklmnopqrstuvwxyz ".repeat(1000)).len() <= 16);
        assert!(patterns("以前提到的苏打水呢").contains(&"%苏打水%".to_string()));
    }
}
