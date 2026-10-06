//! The branch structure of a topic. The active path starts at the topic's
//! selected root exchange and follows each exchange's selected response and
//! each response's selected continuation. Every write that makes a node
//! current selects the path to it.

use super::{
    bump_revision, ensure_exchange, ensure_revision, insert_response, load_topic, lock_topic,
    missing, response_status, PostgresWorkbenchRepository,
};
use crate::domain::stardust::workbench::{ChatResponse, ChatTopic, MAX_EXCHANGE_RESPONSES};
use crate::infra::database::postgres::{PgExecutor, PgTransaction};
use crate::{AppError, Result};

// One statement: the ancestry of $2 is walked once, each ancestor response
// continues into the next step and is selected in its exchange, and the
// first exchange becomes the topic's root. Responses and exchanges are
// disjoint rows, so no row is updated twice.
const ACTIVATE_PATH: &str = "
WITH RECURSIVE chain(exchange_id, response_id) AS (
    SELECT id, parent_id FROM workbench_messages
     WHERE id = $2 AND topic_id = $1 AND role = 'user'
    UNION
    SELECT e.id, e.parent_id FROM chain c
      JOIN workbench_messages r ON r.id = c.response_id
      JOIN workbench_messages e ON e.id = r.parent_id
),
continued AS (
    UPDATE workbench_messages r SET selected_child_id = c.exchange_id
      FROM chain c WHERE r.id = c.response_id
    RETURNING r.id, r.parent_id
),
selected AS (
    UPDATE workbench_messages e SET selected_child_id = x.id
      FROM continued x WHERE e.id = x.parent_id
    RETURNING e.id
)
UPDATE workbench_topics
   SET selected_root_id = (SELECT exchange_id FROM chain WHERE response_id IS NULL)
 WHERE id = $1";

/// Makes `exchange_id` and its ancestry the active path. The exchange's own
/// selected response is left as it is.
pub(super) fn activate_path(
    tx: &mut PgTransaction<'_>,
    topic_id: &str,
    exchange_id: &str,
) -> Result<()> {
    ensure_exchange(tx, topic_id, exchange_id)?;
    tx.execute(ACTIVATE_PATH, &[&topic_id, &exchange_id])?;
    Ok(())
}

/// Gives each response with continuations, and a topic with exchanges, a
/// selected child where none is recorded: the newest one.
pub(super) fn fill_selected_branches(tx: &mut PgTransaction<'_>, topic_id: &str) -> Result<()> {
    tx.execute(
        "UPDATE workbench_messages r SET selected_child_id = (
             SELECT c.id FROM workbench_messages c
              WHERE c.parent_id = r.id AND c.role = 'user'
              ORDER BY c.position DESC, c.id DESC LIMIT 1)
         WHERE r.topic_id = $1 AND r.role = 'assistant' AND r.selected_child_id IS NULL
           AND EXISTS (SELECT 1 FROM workbench_messages c WHERE c.parent_id = r.id AND c.role = 'user')",
        &[&topic_id],
    )?;
    tx.execute(
        "UPDATE workbench_topics t SET selected_root_id = (
             SELECT m.id FROM workbench_messages m
              WHERE m.topic_id = t.id AND m.role = 'user' AND m.parent_id IS NULL
              ORDER BY m.position DESC, m.id DESC LIMIT 1)
         WHERE t.id = $1 AND t.selected_root_id IS NULL",
        &[&topic_id],
    )?;
    Ok(())
}

/// Records a stored continuation choice, which must continue that response.
pub(super) fn select_continuation(
    tx: &mut PgTransaction<'_>,
    topic_id: &str,
    response_id: &str,
    exchange_id: &str,
) -> Result<()> {
    let updated = tx.execute(
        "UPDATE workbench_messages SET selected_child_id=$3
         WHERE id=$2 AND topic_id=$1 AND role='assistant'
           AND EXISTS (SELECT 1 FROM workbench_messages
                       WHERE id=$3 AND parent_id=$2 AND role='user')",
        &[&topic_id, &response_id, &exchange_id],
    )?;
    if updated == 0 {
        return Err(AppError::Parse(format!(
            "Selected continuation '{exchange_id}' does not continue response '{response_id}'"
        )));
    }
    Ok(())
}

/// Records a stored root choice, which must be a root exchange of the topic.
pub(super) fn select_root(tx: &mut PgTransaction<'_>, topic_id: &str, exchange_id: &str) -> Result<()> {
    let updated = tx.execute(
        "UPDATE workbench_topics SET selected_root_id=$2
         WHERE id=$1 AND EXISTS (SELECT 1 FROM workbench_messages
                                 WHERE id=$2 AND topic_id=$1 AND role='user' AND parent_id IS NULL)",
        &[&topic_id, &exchange_id],
    )?;
    if updated == 0 {
        return Err(AppError::Parse(format!(
            "Selected root '{exchange_id}' is not a first exchange of topic '{topic_id}'"
        )));
    }
    Ok(())
}

impl PostgresWorkbenchRepository {
    /// Adds a response to an exchange if the topic is still at
    /// `expected_revision`, selects it and makes the exchange current.
    pub fn append_response(
        &self,
        topic_id: &str,
        expected_revision: u64,
        exchange_id: &str,
        response: &ChatResponse,
    ) -> Result<ChatTopic> {
        let mut connection = self.database.connection()?;
        let mut tx = connection.transaction()?;
        let (_, revision) = lock_topic(&mut tx, topic_id)?;
        ensure_revision(topic_id, expected_revision, revision)?;
        ensure_exchange(&mut tx, topic_id, exchange_id)?;
        let row = tx
            .query_opt(
                "SELECT count(*), coalesce(max(position)+1,0) FROM workbench_messages
                 WHERE parent_id=$1 AND role='assistant'",
                &[&exchange_id],
            )?
            .ok_or_else(|| missing("exchange", exchange_id))?;
        let (count, position): (i64, i32) = (row.get(0), row.get(1));
        if usize::try_from(count).unwrap_or(usize::MAX) >= MAX_EXCHANGE_RESPONSES {
            return Err(AppError::Parse(format!(
                "An exchange holds at most {MAX_EXCHANGE_RESPONSES} answers; delete one first"
            )));
        }
        let created_at = chrono::Utc::now().to_rfc3339();
        insert_response(&mut tx, topic_id, exchange_id, position, response, &created_at)?;
        tx.execute(
            "UPDATE workbench_messages SET selected_child_id=$1 WHERE id=$2",
            &[&response.id, &exchange_id],
        )?;
        activate_path(&mut tx, topic_id, exchange_id)?;
        bump_revision(&mut tx, topic_id)?;
        let topic = load_topic(&mut tx, topic_id)?;
        tx.commit()?;
        Ok(topic)
    }

    /// Selects a response of any status in its exchange and makes the
    /// exchange current. Continuing from it still requires a completed one.
    pub fn select_response(
        &self,
        topic_id: &str,
        exchange_id: &str,
        response_id: &str,
    ) -> Result<ChatTopic> {
        let mut connection = self.database.connection()?;
        let mut tx = connection.transaction()?;
        lock_topic(&mut tx, topic_id)?;
        response_status(&mut tx, topic_id, exchange_id, response_id)?;
        tx.execute(
            "UPDATE workbench_messages SET selected_child_id=$1 WHERE id=$2",
            &[&response_id, &exchange_id],
        )?;
        activate_path(&mut tx, topic_id, exchange_id)?;
        bump_revision(&mut tx, topic_id)?;
        let topic = load_topic(&mut tx, topic_id)?;
        tx.commit()?;
        Ok(topic)
    }

    /// Makes an exchange and its ancestry the active path.
    pub fn select_branch(&self, topic_id: &str, exchange_id: &str) -> Result<ChatTopic> {
        let mut connection = self.database.connection()?;
        let mut tx = connection.transaction()?;
        lock_topic(&mut tx, topic_id)?;
        activate_path(&mut tx, topic_id, exchange_id)?;
        bump_revision(&mut tx, topic_id)?;
        let topic = load_topic(&mut tx, topic_id)?;
        tx.commit()?;
        Ok(topic)
    }

    /// Deletes an exchange or a response with everything that continues it.
    /// A subtree with an active answer is refused; a deleted selection passes
    /// to the newest remaining sibling.
    pub fn delete_message(&self, topic_id: &str, message_id: &str) -> Result<ChatTopic> {
        let mut connection = self.database.connection()?;
        let mut tx = connection.transaction()?;
        lock_topic(&mut tx, topic_id)?;
        let ids: Vec<String> = tx
            .query(
                "WITH RECURSIVE subtree(id) AS (
                     SELECT id FROM workbench_messages WHERE id=$1 AND topic_id=$2
                     UNION
                     SELECT m.id FROM workbench_messages m JOIN subtree s ON m.parent_id = s.id
                 )
                 SELECT id FROM subtree",
                &[&message_id, &topic_id],
            )?
            .iter()
            .map(|row| row.get(0))
            .collect();
        if ids.is_empty() {
            return Err(missing("message", message_id));
        }
        let active = tx.query_opt(
            "SELECT 1 FROM workbench_messages
             WHERE id = ANY($1) AND status IN ('queued','running','pending_approval') LIMIT 1",
            &[&ids],
        )?;
        if active.is_some() {
            return Err(AppError::Other(
                "Stop the answers in this branch before deleting it".into(),
            ));
        }
        // Pointers into the subtree from outside it are cleared first, then
        // given to the newest remaining sibling.
        let orphaned: Vec<(String, String)> = tx
            .query(
                "UPDATE workbench_messages SET selected_child_id=NULL
                 WHERE topic_id=$1 AND selected_child_id = ANY($2) AND NOT (id = ANY($2))
                 RETURNING id, role",
                &[&topic_id, &ids],
            )?
            .iter()
            .map(|row| (row.get(0), row.get(1)))
            .collect();
        tx.execute(
            "UPDATE workbench_topics SET selected_root_id=NULL
             WHERE id=$1 AND selected_root_id = ANY($2)",
            &[&topic_id, &ids],
        )?;
        tx.execute("DELETE FROM workbench_messages WHERE id = ANY($1)", &[&ids])?;
        let exchanges: Vec<&String> = orphaned
            .iter()
            .filter(|(_, role)| role == "user")
            .map(|(id, _)| id)
            .collect();
        tx.execute(
            "UPDATE workbench_messages e SET selected_child_id = (
                 SELECT r.id FROM workbench_messages r
                  WHERE r.parent_id = e.id AND r.role = 'assistant'
                  ORDER BY r.position DESC, r.id DESC LIMIT 1)
             WHERE e.id = ANY($1)",
            &[&exchanges],
        )?;
        fill_selected_branches(&mut tx, topic_id)?;
        bump_revision(&mut tx, topic_id)?;
        let topic = load_topic(&mut tx, topic_id)?;
        tx.commit()?;
        Ok(topic)
    }
}

#[cfg(test)]
mod tests {
    use super::super::fixtures::*;
    use super::super::TOPIC_REVISION_CONFLICT;
    use super::*;
    use crate::domain::stardust::workbench::{ChatExchange, ChatResponseStatus};

    const DONE: ChatResponseStatus = ChatResponseStatus::Completed;

    fn path(topic: &ChatTopic) -> Vec<&str> {
        topic.active_path().iter().map(|exchange| exchange.id.as_str()).collect()
    }

    fn selected(exchange: &ChatExchange, response: &str) -> ChatExchange {
        ChatExchange {
            selected_response_id: Some(response.into()),
            ..exchange.clone()
        }
    }

    /// e1 (r1, r1b) → r1 continues into e2 and the newer e3 (r3);
    /// e4 is a newer first exchange.
    fn branched(repo: &PostgresWorkbenchRepository) -> ChatTopic {
        let e1 = exchange("e1", None, vec![response("r1", DONE, "a"), response("r1b", DONE, "b")]);
        let e2 = exchange("e2", Some("r1"), vec![response("r2", DONE, "c")]);
        let e3 = exchange("e3", Some("r1"), vec![response("r3", DONE, "d")]);
        let e4 = exchange("e4", None, vec![]);
        let item = topic("t", vec![selected(&e1, "r1"), e2, selected(&e3, "r3"), e4]);
        repo.insert_topic(&item).unwrap();
        repo.get_topic("t").unwrap()
    }

    #[test]
    fn insert_defaults_and_activation_keep_one_remembered_path() {
        let repo = seeded();
        let stored = branched(&repo);
        assert_eq!(stored.selected_root_id.as_deref(), Some("e4"));
        assert_eq!(stored.exchanges[0].responses[0].selected_exchange_id.as_deref(), Some("e3"));
        assert_eq!(path(&stored), ["e4"]);

        let switched = repo.select_branch("t", "e2").unwrap();
        assert_eq!(path(&switched), ["e1", "e2"]);
        assert_eq!(switched.revision, stored.revision + 1);
        let other = repo.select_response("t", "e1", "r1b").unwrap();
        assert_eq!(path(&other), ["e1"]);
        // Each response remembers its continuation while another is shown.
        let back = repo.select_response("t", "e1", "r1").unwrap();
        assert_eq!(path(&back), ["e1", "e2"]);
        assert!(matches!(repo.select_branch("t", "r1"), Err(AppError::NotFound(_))));

        let mut wrong = topic("u", vec![exchange("x", None, vec![response("xr", DONE, "")])]);
        wrong.exchanges[0].responses[0].selected_exchange_id = Some("x".into());
        assert!(matches!(repo.insert_topic(&wrong), Err(AppError::Parse(_))));
        wrong.exchanges[0].responses[0].selected_exchange_id = None;
        wrong.selected_root_id = Some("xr".into());
        assert!(matches!(repo.insert_topic(&wrong), Err(AppError::Parse(_))));
        assert!(matches!(repo.get_topic("u"), Err(AppError::NotFound(_))));
    }

    #[test]
    fn appended_exchanges_and_answers_become_current() {
        let repo = seeded();
        let stored = branched(&repo);
        let continued = repo
            .append_exchange("t", stored.revision, &exchange("e5", Some("r2"), vec![]))
            .unwrap();
        // Continuing r2 selects it in e2 and makes the new exchange current.
        assert_eq!(path(&continued), ["e1", "e2", "e5"]);
        assert_eq!(continued.exchanges[1].selected_response_id.as_deref(), Some("r2"));

        let current = repo.get_topic("t").unwrap();
        let stale = repo.append_response("t", current.revision - 1, "e3", &response("n", ChatResponseStatus::Queued, ""));
        assert!(matches!(stale, Err(AppError::Conflict { ref code, .. }) if code == TOPIC_REVISION_CONFLICT));
        let regenerated = repo
            .append_response("t", current.revision, "e3", &response("r3n", ChatResponseStatus::Queued, ""))
            .unwrap();
        let e3 = regenerated.exchanges.iter().find(|e| e.id == "e3").unwrap();
        assert_eq!(e3.responses.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(), ["r3", "r3n"]);
        assert_eq!(e3.selected_response_id.as_deref(), Some("r3n"));
        assert_eq!(path(&regenerated), ["e1", "e3"]);

        let mut revision = regenerated.revision;
        for index in 2..MAX_EXCHANGE_RESPONSES {
            revision = repo
                .append_response("t", revision, "e3", &response(&format!("extra{index}"), DONE, ""))
                .unwrap()
                .revision;
        }
        assert!(matches!(
            repo.append_response("t", revision, "e3", &response("over", DONE, "")),
            Err(AppError::Parse(_))
        ));
    }

    #[test]
    fn deletion_removes_subtrees_and_hands_selection_to_the_newest_sibling() {
        let repo = seeded();
        branched(&repo);
        repo.append_exchange("t", repo.get_topic("t").unwrap().revision, &exchange("e5", Some("r3"), vec![]))
            .unwrap();
        let before = repo.select_branch("t", "e5").unwrap();
        assert_eq!(path(&before), ["e1", "e3", "e5"]);

        let pruned = repo.delete_message("t", "e3").unwrap();
        assert!(pruned.exchanges.iter().all(|e| e.id != "e3" && e.id != "e5"));
        assert_eq!(path(&pruned), ["e1", "e2"]);
        assert_eq!(pruned.revision, before.revision + 1);

        repo.select_response("t", "e1", "r1b").unwrap();
        let answer = repo.delete_message("t", "r1b").unwrap();
        assert_eq!(answer.exchanges[0].selected_response_id.as_deref(), Some("r1"));
        assert_eq!(path(&answer), ["e1", "e2"]);

        let roots = repo.delete_message("t", "e1").unwrap();
        assert_eq!(roots.exchanges.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(), ["e4"]);
        assert_eq!(path(&roots), ["e4"]);
        let empty = repo.delete_message("t", "e4").unwrap();
        assert!(empty.exchanges.is_empty() && empty.selected_root_id.is_none());
        assert!(matches!(repo.delete_message("t", "e4"), Err(AppError::NotFound(_))));

        repo.insert_topic(&topic(
            "busy",
            vec![exchange("b", None, vec![response("br", ChatResponseStatus::Running, "")])],
        ))
        .unwrap();
        let busy = repo.get_topic("busy").unwrap();
        assert!(matches!(repo.delete_message("busy", "b"), Err(AppError::Other(_))));
        assert_eq!(repo.get_topic("busy").unwrap().revision, busy.revision);
    }

    #[test]
    fn migration_backfills_the_newest_branches() {
        let repo = seeded();
        branched(&repo);
        repo.execute_for_tests(
            "UPDATE workbench_messages SET selected_child_id=NULL WHERE role='assistant';
             UPDATE workbench_topics SET selected_root_id=NULL;",
        )
        .unwrap();
        let migration = include_str!("../../../../../migrations/postgres/0010_workbench_message_tree.sql");
        repo.execute_for_tests(&migration[migration.find("UPDATE workbench_messages r").unwrap()..])
            .unwrap();
        let stored = repo.get_topic("t").unwrap();
        assert_eq!(stored.selected_root_id.as_deref(), Some("e4"));
        assert_eq!(stored.exchanges[0].responses[0].selected_exchange_id.as_deref(), Some("e3"));
        assert!(stored.exchanges[0].responses[1].selected_exchange_id.is_none());
    }
}
