use super::models::DialogueTurn;
use super::sqlite_memory::{parse_dt, SQLiteMemoryRepository};
use crate::Result;
use rusqlite::params;
use std::collections::HashMap;

impl SQLiteMemoryRepository {
    pub fn impl_add_dialogue_turn(
        &self,
        sender: &str,
        zh_text: &str,
        ja_text: &str,
        mood_state: &str,
        session_id: &str,
    ) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO dialogue_history (sender, zh_text, ja_text, mood_state, session_id)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![sender, zh_text, ja_text, mood_state, session_id],
        )?;
        Ok(())
    }

    pub fn impl_get_recent_dialogue_turns(
        &self,
        limit: usize,
        session_id: &str,
    ) -> Result<Vec<DialogueTurn>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT sender, zh_text, ja_text, timestamp, mood_state
             FROM dialogue_history WHERE session_id = ?1
             ORDER BY id DESC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![session_id, limit as i64], |row| {
            let ts: String = row.get(3).unwrap_or_default();
            Ok(DialogueTurn {
                sender: row.get(0).unwrap_or_default(),
                zh_text: row.get(1).unwrap_or_default(),
                ja_text: row.get(2).unwrap_or_default(),
                timestamp: parse_dt(&ts),
                mood_state: row.get(4).unwrap_or_default(),
            })
        })?;
        let mut turns: Vec<DialogueTurn> = rows.filter_map(|r| r.ok()).collect();
        turns.reverse();
        Ok(turns)
    }

    pub fn impl_search_dialogue_history(
        &self,
        query: &str,
        limit: usize,
        session_id: &str,
    ) -> Result<Vec<DialogueTurn>> {
        let clean = query
            .replace('"', "")
            .replace('\'', "")
            .replace('*', "")
            .to_lowercase()
            .replace("and", "")
            .replace("or", "")
            .trim()
            .to_string();
        if clean.is_empty() {
            return Ok(vec![]);
        }

        self.impl_search_dialogue_history_with_ranker(&clean, limit, session_id, tfidf_search)
    }

    fn impl_search_dialogue_history_with_ranker<F>(
        &self,
        clean: &str,
        limit: usize,
        session_id: &str,
        ranker: F,
    ) -> Result<Vec<DialogueTurn>>
    where
        F: FnOnce(&str, &[(i64, String)]) -> Vec<(i64, f64)>,
    {
        if limit == 0 {
            return Ok(Vec::new());
        }
        let (all_turns, kw_ids) = {
            let conn = self.conn.lock().unwrap();
            let candidate_limit = dialogue_rank_candidate_limit(limit);
            let mut stmt = conn.prepare(
                "SELECT id, sender, zh_text, ja_text, timestamp, mood_state
                 FROM dialogue_history WHERE session_id = ?1
                 ORDER BY id DESC LIMIT ?2",
            )?;
            let mut all_turns: Vec<(i64, DialogueTurn)> = stmt
                .query_map(params![session_id, candidate_limit as i64], |row| {
                    let id: i64 = row.get(0)?;
                    let ts: String = row.get(4).unwrap_or_default();
                    let turn = DialogueTurn {
                        sender: row.get(1).unwrap_or_default(),
                        zh_text: row.get(2).unwrap_or_default(),
                        ja_text: row.get(3).unwrap_or_default(),
                        timestamp: parse_dt(&ts),
                        mood_state: row.get(5).unwrap_or_default(),
                    };
                    Ok((id, turn))
                })?
                .filter_map(|r| r.ok())
                .collect();

            if all_turns.is_empty() {
                return Ok(vec![]);
            }

            let mut keyword_turns = Vec::new();
            if let Ok(mut s) = conn.prepare(
                "SELECT t.id, t.sender, t.zh_text, t.ja_text, t.timestamp, t.mood_state
                 FROM dialogue_history t
                 JOIN dialogue_history_fts f ON t.id = f.rowid
                 WHERE t.session_id = ?1 AND dialogue_history_fts MATCH ?2
                 ORDER BY rank LIMIT ?3",
            ) {
                if let Ok(rows) = s.query_map(params![session_id, clean, limit as i64 * 2], |r| {
                    let id: i64 = r.get(0)?;
                    let ts: String = r.get(4).unwrap_or_default();
                    Ok((
                        id,
                        DialogueTurn {
                            sender: r.get(1).unwrap_or_default(),
                            zh_text: r.get(2).unwrap_or_default(),
                            ja_text: r.get(3).unwrap_or_default(),
                            timestamp: parse_dt(&ts),
                            mood_state: r.get(5).unwrap_or_default(),
                        },
                    ))
                }) {
                    keyword_turns = rows.filter_map(|r| r.ok()).collect();
                }
            }

            if keyword_turns.is_empty() {
                let like = format!("%{}%", clean);
                let mut s = conn
                    .prepare(
                        "SELECT id, sender, zh_text, ja_text, timestamp, mood_state
                         FROM dialogue_history WHERE session_id = ?1
                         AND (zh_text LIKE ?2 OR ja_text LIKE ?3)
                         ORDER BY id DESC LIMIT ?4",
                    )
                    .ok();
                if let Some(ref mut stmt) = s {
                    keyword_turns = stmt
                        .query_map(params![session_id, like, like, limit as i64 * 2], |r| {
                            let id: i64 = r.get(0)?;
                            let ts: String = r.get(4).unwrap_or_default();
                            Ok((
                                id,
                                DialogueTurn {
                                    sender: r.get(1).unwrap_or_default(),
                                    zh_text: r.get(2).unwrap_or_default(),
                                    ja_text: r.get(3).unwrap_or_default(),
                                    timestamp: parse_dt(&ts),
                                    mood_state: r.get(5).unwrap_or_default(),
                                },
                            ))
                        })
                        .ok()
                        .map(|rows| rows.filter_map(|r| r.ok()).collect())
                        .unwrap_or_default();
                }
            }

            let kw_ids = keyword_turns.iter().map(|(id, _)| *id).collect::<Vec<_>>();
            let mut materialized_ids = all_turns
                .iter()
                .map(|(id, _)| *id)
                .collect::<std::collections::HashSet<_>>();
            for turn in keyword_turns {
                if materialized_ids.insert(turn.0) {
                    all_turns.push(turn);
                }
            }

            (all_turns, kw_ids)
        };

        Ok(rank_materialized_dialogue_turns(
            clean, limit, all_turns, kw_ids, ranker,
        ))
    }
}

fn dialogue_rank_candidate_limit(limit: usize) -> usize {
    limit.saturating_mul(64).clamp(128, 512)
}

fn rank_materialized_dialogue_turns<F>(
    clean: &str,
    limit: usize,
    all_turns: Vec<(i64, DialogueTurn)>,
    kw_ids: Vec<i64>,
    ranker: F,
) -> Vec<DialogueTurn>
where
    F: FnOnce(&str, &[(i64, String)]) -> Vec<(i64, f64)>,
{
    let documents: Vec<(i64, String)> = all_turns
        .iter()
        .map(|(id, turn)| (*id, format!("{} {}", turn.zh_text, turn.ja_text)))
        .collect();
    let tfidf_matches = ranker(clean, &documents);
    let turns_by_id: HashMap<i64, &DialogueTurn> =
        all_turns.iter().map(|(id, turn)| (*id, turn)).collect();

    let mut seen = std::collections::HashSet::new();
    let mut combined = Vec::new();
    for (id, _) in tfidf_matches {
        if seen.insert(id) {
            if let Some(turn) = turns_by_id.get(&id) {
                combined.push((*turn).clone());
            }
        }
    }
    for id in kw_ids {
        if seen.insert(id) {
            if let Some(turn) = turns_by_id.get(&id) {
                combined.push((*turn).clone());
            }
        }
    }

    combined.truncate(limit);
    combined
}

/// Character-level TF-IDF cosine similarity search.
fn tfidf_search(query: &str, documents: &[(i64, String)]) -> Vec<(i64, f64)> {
    let query_grams = get_ngrams(query);
    if query_grams.is_empty() {
        return vec![];
    }

    let query_tf = counter(&query_grams);
    let mut doc_vecs: Vec<HashMap<String, f64>> = Vec::new();
    let mut df: HashMap<String, usize> = HashMap::new();
    let mut all_terms: std::collections::HashSet<String> = query_tf.keys().cloned().collect();

    for (_, text) in documents {
        let grams = get_ngrams(text);
        let tf = counter(&grams);
        for term in tf.keys() {
            *df.entry(term.clone()).or_insert(0) += 1;
        }
        all_terms.extend(tf.keys().cloned());
        doc_vecs.push(tf);
    }

    let doc_n = documents.len() as f64;
    let mut idf: HashMap<String, f64> = HashMap::new();
    for term in &all_terms {
        let d = *df.get(term).unwrap_or(&0) as f64;
        idf.insert(term.clone(), ((doc_n + 1.0) / (d + 1.0)).ln() + 1.0);
    }

    let (q_vec, q_norm) = normalize_tfidf(&query_tf, &idf);
    if q_norm == 0.0 {
        return vec![];
    }

    let mut results: Vec<(i64, f64)> = documents
        .iter()
        .zip(doc_vecs.iter())
        .map(|((id, _), dv)| {
            let mut dot = 0.0;
            let mut d_norm = 0.0;
            for (term, qv) in &q_vec {
                if let Some(dv_val) = dv.get(term) {
                    let dv_idf = dv_val * idf.get(term).unwrap_or(&1.0);
                    dot += qv * dv_idf;
                }
            }
            for (term, dv_val) in dv {
                let dv_idf = dv_val * idf.get(term).unwrap_or(&1.0);
                d_norm += dv_idf * dv_idf;
            }
            d_norm = d_norm.sqrt();
            let sim = if d_norm > 0.0 {
                dot / (q_norm * d_norm)
            } else {
                0.0
            };
            (*id, sim)
        })
        .filter(|(_, s)| *s > 0.05)
        .collect();

    results.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    results
}

fn get_ngrams(text: &str) -> Vec<String> {
    let lower: Vec<char> = text.to_lowercase().chars().collect();
    let mut grams: Vec<String> = lower.iter().map(|c| c.to_string()).collect();
    for w in lower.windows(2) {
        grams.push(format!("{}{}", w[0], w[1]));
    }
    grams
}

fn counter(grams: &[String]) -> HashMap<String, f64> {
    let mut map = HashMap::new();
    for g in grams {
        *map.entry(g.clone()).or_insert(0.0) += 1.0;
    }
    map
}

fn normalize_tfidf(
    tf: &HashMap<String, f64>,
    idf: &HashMap<String, f64>,
) -> (HashMap<String, f64>, f64) {
    let mut vec = HashMap::new();
    let mut norm = 0.0;
    for (term, count) in tf {
        let w = count * idf.get(term).unwrap_or(&1.0);
        vec.insert(term.clone(), w);
        norm += w * w;
    }
    (vec, norm.sqrt())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{mpsc, Arc};
    use std::time::Duration;

    fn turn(text: &str) -> DialogueTurn {
        DialogueTurn {
            sender: "user".to_string(),
            zh_text: text.to_string(),
            ja_text: String::new(),
            timestamp: parse_dt("2026-01-01 00:00:00"),
            mood_state: "Normal".to_string(),
        }
    }

    fn legacy_rank_materialized_dialogue_turns(
        limit: usize,
        all_turns: &[(i64, DialogueTurn)],
        kw_ids: &[i64],
        tfidf_matches: &[(i64, f64)],
    ) -> Vec<DialogueTurn> {
        let turns_by_id: HashMap<i64, &DialogueTurn> =
            all_turns.iter().map(|(id, turn)| (*id, turn)).collect();
        let mut seen = std::collections::HashSet::new();
        let mut combined = Vec::new();

        for &(id, _) in tfidf_matches {
            if seen.insert(id) {
                if let Some(turn) = turns_by_id.get(&id) {
                    combined.push((*turn).clone());
                }
            }
        }
        for id in kw_ids {
            if seen.insert(*id) {
                if let Some(turn) = turns_by_id.get(id) {
                    combined.push((*turn).clone());
                }
            }
        }

        combined.truncate(limit);
        combined
    }

    #[test]
    fn materialized_ranking_preserves_legacy_result_order() {
        let all_turns = vec![
            (1, turn("魔女旅行见闻")),
            (2, turn("普通午餐记录")),
            (3, turn("魔女帽与扫帚")),
            (4, turn("天气记录")),
        ];
        let kw_ids = vec![3, 1, 4];
        let tfidf_matches = vec![(1, 0.9), (3, 0.8)];
        let expected =
            legacy_rank_materialized_dialogue_turns(4, &all_turns, &kw_ids, &tfidf_matches);
        let actual =
            rank_materialized_dialogue_turns("魔女", 4, all_turns, kw_ids, move |_, _| {
                tfidf_matches
            });

        assert_eq!(
            actual
                .iter()
                .map(|turn| turn.zh_text.as_str())
                .collect::<Vec<_>>(),
            expected
                .iter()
                .map(|turn| turn.zh_text.as_str())
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn slow_ranking_does_not_hold_the_sqlite_connection_mutex() {
        let repo = Arc::new(SQLiteMemoryRepository::new_in_memory().expect("in-memory repository"));
        repo.impl_add_dialogue_turn("user", "moonlit journey", "", "Normal", "lock-scope")
            .expect("seed dialogue turn");

        let (ranking_started_tx, ranking_started_rx) = mpsc::channel();
        let (release_ranking_tx, release_ranking_rx) = mpsc::channel();
        let search_repo = Arc::clone(&repo);
        let search = std::thread::spawn(move || {
            search_repo.impl_search_dialogue_history_with_ranker(
                "moonlit",
                4,
                "lock-scope",
                move |query, documents| {
                    ranking_started_tx.send(()).expect("signal ranking start");
                    release_ranking_rx
                        .recv_timeout(Duration::from_secs(5))
                        .expect("release slow ranking");
                    tfidf_search(query, documents)
                },
            )
        });

        let ranking_started = ranking_started_rx
            .recv_timeout(Duration::from_secs(2))
            .is_ok();
        let connection_available = if ranking_started {
            match repo.conn.try_lock() {
                Ok(guard) => {
                    drop(guard);
                    true
                }
                Err(_) => false,
            }
        } else {
            false
        };
        let database_operation_succeeded = connection_available
            && repo
                .impl_add_dialogue_turn("assistant", "concurrent write", "", "Normal", "lock-scope")
                .is_ok();

        let _ = release_ranking_tx.send(());
        let search_result = search.join().expect("join search thread");

        assert!(ranking_started, "ranking hook should be reached");
        assert!(
            connection_available,
            "connection mutex must be released before ranking starts"
        );
        assert!(
            database_operation_succeeded,
            "another database operation must complete while ranking is paused"
        );
        assert!(
            search_result.is_ok(),
            "search should complete after release"
        );
    }

    #[test]
    fn dialogue_rank_candidate_window_is_bounded() {
        assert_eq!(dialogue_rank_candidate_limit(1), 128);
        assert_eq!(dialogue_rank_candidate_limit(4), 256);
        assert_eq!(dialogue_rank_candidate_limit(100), 512);
    }

    #[test]
    fn exact_fts_match_outside_recent_candidate_window_is_preserved() {
        let repo = SQLiteMemoryRepository::new_in_memory().expect("in-memory repository");
        repo.impl_add_dialogue_turn("user", "obsidianarchive", "", "Normal", "bounded-search")
            .unwrap();
        for index in 0..140 {
            repo.impl_add_dialogue_turn(
                "user",
                &format!("ordinary recent turn {index}"),
                "",
                "Normal",
                "bounded-search",
            )
            .unwrap();
        }
        let matches = repo
            .impl_search_dialogue_history("obsidianarchive", 1, "bounded-search")
            .unwrap();
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].zh_text, "obsidianarchive");
    }
}
