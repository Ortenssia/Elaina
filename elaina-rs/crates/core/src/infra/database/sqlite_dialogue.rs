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

        let conn = self.conn.lock().unwrap();

        let mut stmt = conn.prepare(
            "SELECT id, sender, zh_text, ja_text, timestamp, mood_state
             FROM dialogue_history WHERE session_id = ?1",
        )?;
        let all_turns: Vec<(i64, DialogueTurn)> = stmt
            .query_map(params![session_id], |row| {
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

        let documents: Vec<(i64, String)> = all_turns
            .iter()
            .map(|(id, t)| (*id, format!("{} {}", t.zh_text, t.ja_text)))
            .collect();

        let tfidf_matches = tfidf_search(&clean, &documents);

        let mut kw_ids = Vec::new();
        if let Ok(mut s) = conn.prepare(
            "SELECT t.id FROM dialogue_history t
             JOIN dialogue_history_fts f ON t.id = f.rowid
             WHERE t.session_id = ?1 AND dialogue_history_fts MATCH ?2
             ORDER BY rank LIMIT ?3",
        ) {
            if let Ok(rows) = s.query_map(params![session_id, clean, limit as i64 * 2], |r| {
                r.get::<_, i64>(0)
            }) {
                kw_ids = rows.filter_map(|r| r.ok()).collect();
            }
        }

        if kw_ids.is_empty() {
            let like = format!("%{}%", clean);
            let mut s = conn
                .prepare(
                    "SELECT id FROM dialogue_history WHERE session_id = ?1
                     AND (zh_text LIKE ?2 OR ja_text LIKE ?3)
                     ORDER BY id DESC LIMIT ?4",
                )
                .ok();
            if let Some(ref mut stmt) = s {
                kw_ids = stmt
                    .query_map(params![session_id, like, like, limit as i64 * 2], |r| {
                        r.get::<_, i64>(0)
                    })
                    .ok()
                    .map(|rows| rows.filter_map(|r| r.ok()).collect())
                    .unwrap_or_default();
            }
        }

        let turns_by_id: HashMap<i64, &DialogueTurn> =
            all_turns.iter().map(|(id, t)| (*id, t)).collect();

        let mut seen = std::collections::HashSet::new();
        let mut combined = Vec::new();

        for (id, _) in tfidf_matches {
            if seen.insert(id) {
                if let Some(t) = turns_by_id.get(&id) {
                    combined.push((*t).clone());
                }
            }
        }
        for id in kw_ids {
            if seen.insert(id) {
                if let Some(t) = turns_by_id.get(&id) {
                    combined.push((*t).clone());
                }
            }
        }

        combined.truncate(limit);
        Ok(combined)
    }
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
