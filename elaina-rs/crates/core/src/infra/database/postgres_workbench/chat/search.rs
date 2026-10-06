//! Substring search over every input and answer of every topic.

use super::{parse_purpose, PostgresWorkbenchRepository};
use crate::domain::stardust::workbench::{search_snippet, ChatSearchHit};
use crate::infra::database::postgres_workbench::{escape_like, to_i64};
use crate::Result;

impl PostgresWorkbenchRepository {
    /// Messages containing every term, case-insensitively, newest first and at
    /// most `limit` of them. Terms are matched literally.
    pub fn search_messages(&self, terms: &[String], limit: usize) -> Result<Vec<ChatSearchHit>> {
        let patterns: Vec<String> = terms
            .iter()
            .map(|term| format!("%{}%", escape_like(term)))
            .collect();
        self.database
            .connection()?
            .query(
                "SELECT t.id, t.title, t.purpose, t.assistant_id,
                        CASE WHEN m.role = 'user' THEN m.id ELSE m.parent_id END,
                        CASE WHEN m.role = 'assistant' THEN m.id END,
                        m.content, m.created_at
                 FROM workbench_messages m JOIN workbench_topics t ON t.id = m.topic_id
                 WHERE m.role IN ('user', 'assistant') AND m.content ILIKE ALL($1::text[])
                 ORDER BY m.created_at DESC, m.id DESC
                 LIMIT $2",
                &[&patterns, &to_i64(limit as u64)?],
            )?
            .iter()
            .map(|row| {
                Ok(ChatSearchHit {
                    topic_id: row.get(0),
                    topic_title: row.get(1),
                    purpose: parse_purpose(row.get(2))?,
                    assistant_id: row.get(3),
                    exchange_id: row.get(4),
                    response_id: row.get(5),
                    snippet: search_snippet(row.get(6), terms),
                    created_at: row.get(7),
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::super::fixtures::*;
    use crate::domain::stardust::workbench::{ChatPurpose, ChatResponseStatus};

    #[test]
    fn hits_contain_every_term_literally_newest_first() {
        let repo = seeded();
        let mut first = exchange("e1", None, vec![response("r1", ChatResponseStatus::Completed, "The Quick fox 跳过 100% of_fences")]);
        first.input = "where does the fox go".into();
        first.created_at = "2026-10-01T00:00:00+00:00".into();
        let mut second = exchange("e2", Some("r1"), vec![response("r2", ChatResponseStatus::Completed, "a slow fox")]);
        second.input = "and then?".into();
        second.created_at = "2026-10-02T00:00:00+00:00".into();
        let mut item = topic("t", vec![first, second]);
        item.title = "Foxes".into();
        item.purpose = ChatPurpose::Translation;
        repo.insert_topic(&item).unwrap();
        let search = |terms: &[&str]| {
            repo.search_messages(&terms.iter().map(|term| term.to_string()).collect::<Vec<_>>(), 50)
                .unwrap()
        };

        let foxes = search(&["FOX"]);
        assert_eq!(
            foxes.iter().map(|hit| (hit.exchange_id.as_str(), hit.response_id.as_deref())).collect::<Vec<_>>(),
            [("e2", Some("r2")), ("e1", Some("r1")), ("e1", None)]
        );
        let answer = &foxes[1];
        assert_eq!(
            (answer.topic_id.as_str(), answer.topic_title.as_str(), answer.purpose, answer.assistant_id.as_str()),
            ("t", "Foxes", ChatPurpose::Translation, "default")
        );
        assert_eq!(search(&["quick", "跳过"]).len(), 1);
        assert!(search(&["quick", "slow"]).is_empty(), "every term must match");
        assert_eq!(search(&["100%"]).len(), 1);
        assert!(search(&["0%o"]).is_empty(), "% is literal");
        assert_eq!(search(&["of_f"]).len(), 1);
        assert!(search(&["ofxf"]).is_empty() && search(&["o_f"]).is_empty(), "_ is literal");
        assert_eq!(repo.search_messages(&["fox".into()], 2).unwrap().len(), 2);
    }
}
