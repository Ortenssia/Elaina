//! PostgreSQL persistence for Stardust Workbench chat and translation topics.
//!
//! Each user input and each model response is one `workbench_messages` row, so
//! a streamed delta updates a single row instead of rewriting every thread.
//! The repository keeps the service-facing `ChatThread` shape and bumps the
//! topic revision in the same transaction as every mutation.

use std::collections::HashMap;
use std::sync::Arc;

use serde::{de::DeserializeOwned, Serialize};
use serde_json::{json, Value};
use tokio_postgres::Row;

use crate::domain::stardust::workbench::{
    ChatExchange, ChatPurpose, ChatResponse, ChatResponseStatus, ChatThread, ChatThreadSummary,
};
use crate::infra::database::postgres::{PgExecutor, PgTransaction, PostgresDatabase};
use crate::{AppError, Result};

/// Conflict code when an exchange is appended against a stale topic revision.
pub const TOPIC_REVISION_CONFLICT: &str = "WORKBENCH_TOPIC_REVISION_CONFLICT";
/// Error text when a transition targets a response that is no longer active.
pub const RESPONSE_INACTIVE: &str = "WORKBENCH_RESPONSE_INACTIVE";

const MESSAGE_COLUMNS: &str = "id,role,parent_id,position,content,route,status,error,seq,\
                               context,languages,selected_child_id,created_at";
const RESPONSE_COLUMNS: &str = "id,route,status,content,error,seq";

/// One change applied to an active response.
#[derive(Debug, Clone)]
pub enum ResponseChange {
    Start,
    AppendText(String),
    Finish {
        status: ChatResponseStatus,
        error: Option<String>,
    },
}

/// A response after a transition, with the topic fields an event needs.
#[derive(Debug, Clone)]
pub struct ResponseTransition {
    pub thread_id: String,
    pub purpose: ChatPurpose,
    pub revision: u64,
    pub response: ChatResponse,
}

pub struct PostgresWorkbenchRepository {
    database: Arc<PostgresDatabase>,
}

impl PostgresWorkbenchRepository {
    pub fn new(database: Arc<PostgresDatabase>) -> Self {
        Self { database }
    }

    #[cfg(test)]
    pub fn new_for_tests() -> Result<Self> {
        Ok(Self::new(Arc::new(PostgresDatabase::isolated_from_env()?)))
    }

    /// Inserts a topic with all of its exchanges. Topic creation and the
    /// one-shot JSON importer share this path.
    pub fn insert_topic(&self, thread: &ChatThread) -> Result<()> {
        let mut connection = self.database.connection()?;
        let mut tx = connection.transaction()?;
        tx.execute(
            "INSERT INTO workbench_topics
             (id,assistant_id,purpose,title,settings,revision,created_at,updated_at)
             VALUES($1,$2,$3,$4,$5,$6,$7,$8)",
            &[
                &thread.id,
                &thread.workspace_id,
                &purpose_text(thread.purpose),
                &thread.title,
                &to_json(&thread.settings)?,
                &to_i64(thread.revision)?,
                &thread.created_at,
                &thread.updated_at,
            ],
        )?;
        for (position, exchange) in thread.exchanges.iter().enumerate() {
            insert_exchange(&mut tx, &thread.id, to_i32(position)?, exchange)?;
        }
        tx.commit()
    }

    pub fn get_topic(&self, id: &str) -> Result<ChatThread> {
        let mut connection = self.database.connection()?;
        let mut tx = connection.transaction()?;
        // The topic row and its messages come from one snapshot.
        tx.batch_execute("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ")?;
        let thread = load_topic(&mut tx, id)?;
        tx.commit()?;
        Ok(thread)
    }

    /// Topic summaries, most recently updated first.
    pub fn list_topics(&self) -> Result<Vec<ChatThreadSummary>> {
        self.database
            .connection()?
            .query(
                "SELECT t.id,t.assistant_id,t.purpose,t.title,t.revision,t.created_at,t.updated_at,
                        count(m.id) FILTER (WHERE m.role='user'),
                        count(m.id) FILTER (WHERE m.status IN ('queued','running'))
                 FROM workbench_topics t LEFT JOIN workbench_messages m ON m.topic_id=t.id
                 GROUP BY t.id
                 ORDER BY t.updated_at DESC, t.id",
                &[],
            )?
            .iter()
            .map(|row| {
                Ok(ChatThreadSummary {
                    id: row.get(0),
                    workspace_id: row.get(1),
                    purpose: parse_purpose(row.get(2))?,
                    title: row.get(3),
                    revision: to_u64(row.get(4))?,
                    created_at: row.get(5),
                    updated_at: row.get(6),
                    exchange_count: to_usize(row.get(7))?,
                    active_responses: to_usize(row.get(8))?,
                })
            })
            .collect()
    }

    pub fn rename_topic(&self, id: &str, title: &str) -> Result<ChatThread> {
        let mut connection = self.database.connection()?;
        let mut tx = connection.transaction()?;
        lock_topic(&mut tx, id)?;
        tx.execute(
            "UPDATE workbench_topics SET title=$2 WHERE id=$1",
            &[&id, &title],
        )?;
        bump_revision(&mut tx, id)?;
        let thread = load_topic(&mut tx, id)?;
        tx.commit()?;
        Ok(thread)
    }

    /// Deletes a topic and its messages. Returns false when it did not exist.
    pub fn delete_topic(&self, id: &str) -> Result<bool> {
        Ok(self
            .database
            .connection()?
            .execute("DELETE FROM workbench_topics WHERE id=$1", &[&id])?
            > 0)
    }

    /// Appends an exchange if the topic is still at `expected_revision`.
    pub fn append_exchange(
        &self,
        topic_id: &str,
        expected_revision: u64,
        exchange: &ChatExchange,
    ) -> Result<ChatThread> {
        let mut connection = self.database.connection()?;
        let mut tx = connection.transaction()?;
        let (_, revision) = lock_topic(&mut tx, topic_id)?;
        if revision != expected_revision {
            return Err(AppError::Conflict {
                code: TOPIC_REVISION_CONFLICT.into(),
                message: "Chat changed while preparing resources; refresh and send again".into(),
                details: json!({
                    "topic_id": topic_id,
                    "expected_revision": expected_revision,
                    "revision": revision,
                }),
            });
        }
        let position: i32 = tx
            .query_opt(
                "SELECT coalesce(max(position)+1,0) FROM workbench_messages
                 WHERE topic_id=$1 AND role='user'",
                &[&topic_id],
            )?
            .map(|row| row.get(0))
            .unwrap_or(0);
        insert_exchange(&mut tx, topic_id, position, exchange)?;
        bump_revision(&mut tx, topic_id)?;
        let thread = load_topic(&mut tx, topic_id)?;
        tx.commit()?;
        Ok(thread)
    }

    /// Applies one change to an active response and returns only that
    /// response, so streaming does not reload the whole topic.
    pub fn transition_response(
        &self,
        topic_id: &str,
        exchange_id: &str,
        response_id: &str,
        change: &ResponseChange,
    ) -> Result<ResponseTransition> {
        if let ResponseChange::Finish { status, .. } = change {
            if status.is_active() {
                return Err(AppError::Parse(
                    "A finished response needs a terminal status".into(),
                ));
            }
        }
        if let ResponseChange::AppendText(delta) = change {
            reject_nul(delta)?;
        }
        let mut connection = self.database.connection()?;
        let mut tx = connection.transaction()?;
        let (purpose, _) = lock_topic(&mut tx, topic_id)?;
        let status = response_status(&mut tx, topic_id, exchange_id, response_id)?;
        if !status.is_active() {
            return Err(AppError::Other(RESPONSE_INACTIVE.into()));
        }
        let row = match change {
            ResponseChange::Start => tx.query_opt(
                &format!(
                    "UPDATE workbench_messages SET status='running',seq=seq+1
                     WHERE id=$1 RETURNING {RESPONSE_COLUMNS}"
                ),
                &[&response_id],
            )?,
            ResponseChange::AppendText(delta) => tx.query_opt(
                &format!(
                    "UPDATE workbench_messages SET content=content||$2,seq=seq+1
                     WHERE id=$1 RETURNING {RESPONSE_COLUMNS}"
                ),
                &[&response_id, delta],
            )?,
            ResponseChange::Finish { status, error } => tx.query_opt(
                &format!(
                    "UPDATE workbench_messages SET status=$2,error=$3,seq=seq+1
                     WHERE id=$1 RETURNING {RESPONSE_COLUMNS}"
                ),
                &[&response_id, &status_text(*status), error],
            )?,
        }
        .ok_or_else(|| missing("response", response_id))?;
        let response = response_from_row(&row)?;
        if response.status == ChatResponseStatus::Completed {
            // A lone completed response is the natural continuation point.
            tx.execute(
                "UPDATE workbench_messages SET selected_child_id=$1
                 WHERE id=$2 AND (SELECT count(*) FROM workbench_messages
                                  WHERE parent_id=$2 AND role='assistant')=1",
                &[&response_id, &exchange_id],
            )?;
        }
        let revision = bump_revision(&mut tx, topic_id)?;
        tx.commit()?;
        Ok(ResponseTransition {
            thread_id: topic_id.into(),
            purpose,
            revision,
            response,
        })
    }

    /// Cancels one active response, or every active response of the exchange
    /// when `response_id` is `None`. Returns the topic and the cancelled IDs
    /// in response order.
    pub fn cancel_responses(
        &self,
        topic_id: &str,
        exchange_id: &str,
        response_id: Option<&str>,
    ) -> Result<(ChatThread, Vec<String>)> {
        let mut connection = self.database.connection()?;
        let mut tx = connection.transaction()?;
        lock_topic(&mut tx, topic_id)?;
        ensure_exchange(&mut tx, topic_id, exchange_id)?;
        if let Some(id) = response_id {
            response_status(&mut tx, topic_id, exchange_id, id)?;
        }
        let mut cancelled: Vec<(i32, String)> = tx
            .query(
                "UPDATE workbench_messages SET status='cancelled',error=NULL,seq=seq+1
                 WHERE topic_id=$1 AND parent_id=$2 AND role='assistant'
                   AND status IN ('queued','running') AND ($3::text IS NULL OR id=$3)
                 RETURNING position,id",
                &[&topic_id, &exchange_id, &response_id],
            )?
            .iter()
            .map(|row| (row.get(0), row.get(1)))
            .collect();
        cancelled.sort();
        bump_revision(&mut tx, topic_id)?;
        let thread = load_topic(&mut tx, topic_id)?;
        tx.commit()?;
        Ok((thread, cancelled.into_iter().map(|(_, id)| id).collect()))
    }

    /// Marks a completed response as the continuation point of its exchange.
    pub fn select_response(
        &self,
        topic_id: &str,
        exchange_id: &str,
        response_id: &str,
    ) -> Result<ChatThread> {
        let mut connection = self.database.connection()?;
        let mut tx = connection.transaction()?;
        lock_topic(&mut tx, topic_id)?;
        if response_status(&mut tx, topic_id, exchange_id, response_id)?
            != ChatResponseStatus::Completed
        {
            return Err(AppError::Parse(
                "Only a completed response can be selected for continuation".into(),
            ));
        }
        tx.execute(
            "UPDATE workbench_messages SET selected_child_id=$1 WHERE id=$2",
            &[&response_id, &exchange_id],
        )?;
        bump_revision(&mut tx, topic_id)?;
        let thread = load_topic(&mut tx, topic_id)?;
        tx.commit()?;
        Ok(thread)
    }

    /// Interrupts the listed responses of one topic that are still active.
    pub fn interrupt_responses(
        &self,
        topic_id: &str,
        response_ids: &[String],
        reason: &str,
    ) -> Result<ChatThread> {
        let mut connection = self.database.connection()?;
        let mut tx = connection.transaction()?;
        lock_topic(&mut tx, topic_id)?;
        tx.execute(
            "UPDATE workbench_messages SET status='interrupted',error=$3,seq=seq+1
             WHERE topic_id=$1 AND role='assistant' AND id=ANY($2)
               AND status IN ('queued','running')",
            &[&topic_id, &response_ids, &reason],
        )?;
        bump_revision(&mut tx, topic_id)?;
        let thread = load_topic(&mut tx, topic_id)?;
        tx.commit()?;
        Ok(thread)
    }

    /// Startup recovery: no worker survives a restart, so every active
    /// response becomes interrupted. Returns the number of responses changed.
    pub fn recover_active_responses(&self, reason: &str) -> Result<usize> {
        let mut connection = self.database.connection()?;
        let mut tx = connection.transaction()?;
        let rows = tx.query(
            "UPDATE workbench_messages SET status='interrupted',error=$1,seq=seq+1
             WHERE status IN ('queued','running') RETURNING topic_id",
            &[&reason],
        )?;
        let mut topics: Vec<String> = rows.iter().map(|row| row.get(0)).collect();
        topics.sort();
        topics.dedup();
        for topic in &topics {
            bump_revision(&mut tx, topic)?;
        }
        tx.commit()?;
        Ok(rows.len())
    }
}

fn insert_exchange(
    tx: &mut PgTransaction<'_>,
    topic_id: &str,
    position: i32,
    exchange: &ChatExchange,
) -> Result<()> {
    reject_nul(&exchange.input)?;
    if let Some(parent) = &exchange.parent_response_id {
        let found = tx.query_opt(
            "SELECT 1 FROM workbench_messages WHERE id=$1 AND topic_id=$2 AND role='assistant'",
            &[parent, &topic_id],
        )?;
        if found.is_none() {
            return Err(AppError::Parse(format!(
                "Exchange '{}' continues '{parent}', which is not a response in this topic",
                exchange.id
            )));
        }
    }
    let languages = exchange.languages.as_ref().map(to_json).transpose()?;
    tx.execute(
        "INSERT INTO workbench_messages
         (id,topic_id,role,parent_id,position,content,context,languages,created_at)
         VALUES($1,$2,'user',$3,$4,$5,$6,$7,$8)",
        &[
            &exchange.id,
            &topic_id,
            &exchange.parent_response_id,
            &position,
            &exchange.input,
            &to_json(&exchange.context_snapshot)?,
            &languages,
            &exchange.created_at,
        ],
    )?;
    for (index, response) in exchange.responses.iter().enumerate() {
        reject_nul(&response.text)?;
        tx.execute(
            "INSERT INTO workbench_messages
             (id,topic_id,role,parent_id,position,content,route,status,error,seq,created_at)
             VALUES($1,$2,'assistant',$3,$4,$5,$6,$7,$8,$9,$10)",
            &[
                &response.id,
                &topic_id,
                &exchange.id,
                &to_i32(index)?,
                &response.text,
                &to_json(&response.route)?,
                &status_text(response.status),
                &response.error,
                &to_i64(response.seq)?,
                &exchange.created_at,
            ],
        )?;
    }
    if let Some(selected) = &exchange.selected_response_id {
        let updated = tx.execute(
            "UPDATE workbench_messages SET selected_child_id=$1
             WHERE id=$2 AND EXISTS (SELECT 1 FROM workbench_messages
                                     WHERE id=$1 AND parent_id=$2 AND role='assistant')",
            &[selected, &exchange.id],
        )?;
        if updated == 0 {
            return Err(AppError::Parse(format!(
                "Selected response '{selected}' is not a response of exchange '{}'",
                exchange.id
            )));
        }
    }
    Ok(())
}

fn load_topic(tx: &mut PgTransaction<'_>, id: &str) -> Result<ChatThread> {
    let topic = tx
        .query_opt(
            "SELECT id,assistant_id,purpose,title,settings,revision,created_at,updated_at
             FROM workbench_topics WHERE id=$1",
            &[&id],
        )?
        .ok_or_else(|| missing("thread", id))?;
    let rows = tx.query(
        &format!(
            "SELECT {MESSAGE_COLUMNS} FROM workbench_messages
             WHERE topic_id=$1 ORDER BY position,id"
        ),
        &[&id],
    )?;
    let mut exchanges: Vec<ChatExchange> = Vec::new();
    let mut responses: HashMap<String, Vec<ChatResponse>> = HashMap::new();
    // Rows arrive ordered by position, so each list is already in order.
    for row in &rows {
        match row.get::<_, &str>(1) {
            "user" => exchanges.push(ChatExchange {
                id: row.get(0),
                input: row.get(4),
                parent_response_id: row.get(2),
                context_snapshot: from_json(row.get(9))?,
                languages: row.get::<_, Option<Value>>(10).map(from_json).transpose()?,
                responses: Vec::new(),
                selected_response_id: row.get(11),
                created_at: row.get(12),
            }),
            "assistant" => {
                let parent: String = row.get(2);
                responses.entry(parent).or_default().push(ChatResponse {
                    id: row.get(0),
                    route: from_json(row.get(5))?,
                    status: parse_status(row.get(6))?,
                    text: row.get(4),
                    error: row.get(7),
                    seq: to_u64(row.get(8))?,
                })
            }
            other => {
                return Err(AppError::Database(format!(
                    "Unknown workbench message role '{other}'"
                )))
            }
        }
    }
    for exchange in &mut exchanges {
        exchange.responses = responses.remove(&exchange.id).unwrap_or_default();
    }
    if !responses.is_empty() {
        return Err(AppError::Database(format!(
            "Topic '{id}' has responses whose parent is not one of its exchanges"
        )));
    }
    Ok(ChatThread {
        id: topic.get(0),
        workspace_id: topic.get(1),
        purpose: parse_purpose(topic.get(2))?,
        title: topic.get(3),
        settings: from_json(topic.get(4))?,
        revision: to_u64(topic.get(5))?,
        created_at: topic.get(6),
        updated_at: topic.get(7),
        exchanges,
    })
}

fn lock_topic(tx: &mut PgTransaction<'_>, id: &str) -> Result<(ChatPurpose, u64)> {
    let row = tx
        .query_opt(
            "SELECT purpose,revision FROM workbench_topics WHERE id=$1 FOR UPDATE",
            &[&id],
        )?
        .ok_or_else(|| missing("thread", id))?;
    Ok((parse_purpose(row.get(0))?, to_u64(row.get(1))?))
}

fn bump_revision(tx: &mut PgTransaction<'_>, id: &str) -> Result<u64> {
    let row = tx
        .query_opt(
            "UPDATE workbench_topics SET revision=revision+1,updated_at=$2
             WHERE id=$1 RETURNING revision",
            &[&id, &chrono::Utc::now().to_rfc3339()],
        )?
        .ok_or_else(|| missing("thread", id))?;
    to_u64(row.get(0))
}

fn ensure_exchange(tx: &mut PgTransaction<'_>, topic_id: &str, exchange_id: &str) -> Result<()> {
    tx.query_opt(
        "SELECT 1 FROM workbench_messages WHERE id=$1 AND topic_id=$2 AND role='user'",
        &[&exchange_id, &topic_id],
    )?
    .map(|_| ())
    .ok_or_else(|| missing("exchange", exchange_id))
}

fn response_status(
    tx: &mut PgTransaction<'_>,
    topic_id: &str,
    exchange_id: &str,
    response_id: &str,
) -> Result<ChatResponseStatus> {
    let row = tx.query_opt(
        "SELECT status FROM workbench_messages
         WHERE id=$1 AND parent_id=$2 AND topic_id=$3 AND role='assistant'",
        &[&response_id, &exchange_id, &topic_id],
    )?;
    match row {
        Some(row) => parse_status(row.get(0)),
        None => {
            ensure_exchange(tx, topic_id, exchange_id)?;
            Err(missing("response", response_id))
        }
    }
}

fn response_from_row(row: &Row) -> Result<ChatResponse> {
    Ok(ChatResponse {
        id: row.get(0),
        route: from_json(row.get(1))?,
        status: parse_status(row.get(2))?,
        text: row.get(3),
        error: row.get(4),
        seq: to_u64(row.get(5))?,
    })
}

fn missing(kind: &str, id: &str) -> AppError {
    AppError::NotFound(format!("Chat {kind} '{id}' not found"))
}

fn reject_nul(text: &str) -> Result<()> {
    if text.contains('\0') {
        return Err(AppError::Parse(
            "Chat text cannot contain NUL characters".into(),
        ));
    }
    Ok(())
}

fn purpose_text(purpose: ChatPurpose) -> &'static str {
    match purpose {
        ChatPurpose::Chat => "chat",
        ChatPurpose::Translation => "translation",
    }
}

fn parse_purpose(value: &str) -> Result<ChatPurpose> {
    match value {
        "chat" => Ok(ChatPurpose::Chat),
        "translation" => Ok(ChatPurpose::Translation),
        other => Err(AppError::Database(format!(
            "Unknown workbench topic purpose '{other}'"
        ))),
    }
}

fn status_text(status: ChatResponseStatus) -> &'static str {
    match status {
        ChatResponseStatus::Queued => "queued",
        ChatResponseStatus::Running => "running",
        ChatResponseStatus::Completed => "completed",
        ChatResponseStatus::Failed => "failed",
        ChatResponseStatus::Cancelled => "cancelled",
        ChatResponseStatus::Interrupted => "interrupted",
    }
}

fn parse_status(value: &str) -> Result<ChatResponseStatus> {
    Ok(match value {
        "queued" => ChatResponseStatus::Queued,
        "running" => ChatResponseStatus::Running,
        "completed" => ChatResponseStatus::Completed,
        "failed" => ChatResponseStatus::Failed,
        "cancelled" => ChatResponseStatus::Cancelled,
        "interrupted" => ChatResponseStatus::Interrupted,
        other => {
            return Err(AppError::Database(format!(
                "Unknown workbench response status '{other}'"
            )))
        }
    })
}

fn to_json<T: Serialize>(value: &T) -> Result<Value> {
    Ok(serde_json::to_value(value)?)
}

fn from_json<T: DeserializeOwned>(value: Value) -> Result<T> {
    Ok(serde_json::from_value(value)?)
}

fn to_i64(value: u64) -> Result<i64> {
    i64::try_from(value).map_err(|_| AppError::Database("Value exceeds BIGINT range".into()))
}

fn to_u64(value: i64) -> Result<u64> {
    u64::try_from(value).map_err(|_| AppError::Database("Negative stored counter".into()))
}

fn to_i32(value: usize) -> Result<i32> {
    i32::try_from(value).map_err(|_| AppError::Database("Position exceeds INTEGER range".into()))
}

fn to_usize(value: i64) -> Result<usize> {
    usize::try_from(value).map_err(|_| AppError::Database("Negative stored count".into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::stardust::workbench::{
        ChatModelRoute, ChatThreadSettings, ResourceContextSnapshot, TranslationLanguages,
    };

    const T0: &str = "2026-10-05T00:00:00+00:00";

    fn route(model: &str) -> ChatModelRoute {
        ChatModelRoute {
            provider: "fixture".into(),
            model: model.into(),
            thinking_mode: None,
        }
    }

    fn response(id: &str, status: ChatResponseStatus, text: &str) -> ChatResponse {
        ChatResponse {
            id: id.into(),
            route: route(id),
            status,
            text: text.into(),
            error: None,
            seq: 0,
        }
    }

    fn exchange(id: &str, parent: Option<&str>, responses: Vec<ChatResponse>) -> ChatExchange {
        ChatExchange {
            id: id.into(),
            input: format!("input of {id}"),
            parent_response_id: parent.map(Into::into),
            context_snapshot: ResourceContextSnapshot::default(),
            languages: None,
            responses,
            selected_response_id: None,
            created_at: T0.into(),
        }
    }

    fn thread(id: &str, exchanges: Vec<ChatExchange>) -> ChatThread {
        ChatThread {
            id: id.into(),
            workspace_id: "default".into(),
            purpose: ChatPurpose::Chat,
            title: format!("Topic {id}"),
            settings: ChatThreadSettings::default(),
            revision: 1,
            created_at: T0.into(),
            updated_at: T0.into(),
            exchanges,
        }
    }

    fn same(left: &ChatThread, right: &ChatThread) {
        assert_eq!(
            serde_json::to_value(left).unwrap(),
            serde_json::to_value(right).unwrap()
        );
    }

    #[test]
    fn whole_threads_round_trip_including_json_fields() {
        let repo = PostgresWorkbenchRepository::new_for_tests().unwrap();
        let mut first = exchange(
            "ex1",
            None,
            vec![
                response("r1", ChatResponseStatus::Completed, "answer one"),
                ChatResponse {
                    error: Some("provider failed".into()),
                    seq: 4,
                    ..response("r2", ChatResponseStatus::Failed, "partial")
                },
            ],
        );
        first.selected_response_id = Some("r1".into());
        first.context_snapshot.retrieval_mode = Some("keyword".into());
        let mut second = exchange(
            "ex2",
            Some("r1"),
            vec![response("r3", ChatResponseStatus::Interrupted, "")],
        );
        second.languages = Some(TranslationLanguages {
            source_language: "auto".into(),
            target_language: "ja".into(),
        });
        let mut original = thread("t1", vec![first, second]);
        original.purpose = ChatPurpose::Translation;
        original.settings.system_prompt = "Be brief.".into();
        original.settings.models = vec![ChatModelRoute {
            thinking_mode: Some("enabled".into()),
            ..route("m")
        }];
        repo.insert_topic(&original).unwrap();
        same(&repo.get_topic("t1").unwrap(), &original);
        assert!(matches!(
            repo.get_topic("absent"),
            Err(AppError::NotFound(_))
        ));
    }

    #[test]
    fn summaries_count_exchanges_and_active_responses_newest_first() {
        let repo = PostgresWorkbenchRepository::new_for_tests().unwrap();
        let mut older = thread(
            "older",
            vec![exchange(
                "e1",
                None,
                vec![
                    response("a", ChatResponseStatus::Queued, ""),
                    response("b", ChatResponseStatus::Running, "x"),
                ],
            )],
        );
        older.updated_at = "2026-10-01T00:00:00+00:00".into();
        repo.insert_topic(&older).unwrap();
        repo.insert_topic(&thread("newer", vec![])).unwrap();
        let summaries = repo.list_topics().unwrap();
        assert_eq!(
            summaries.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(),
            ["newer", "older"]
        );
        assert_eq!(summaries[1].exchange_count, 1);
        assert_eq!(summaries[1].active_responses, 2);
        assert_eq!(summaries[0].exchange_count, 0);
    }

    #[test]
    fn appending_requires_the_current_revision_and_orders_exchanges() {
        let repo = PostgresWorkbenchRepository::new_for_tests().unwrap();
        repo.insert_topic(&thread("t", vec![])).unwrap();
        let first = exchange(
            "e1",
            None,
            vec![response("r1", ChatResponseStatus::Completed, "a")],
        );
        let stale = repo.append_exchange("t", 7, &first);
        assert!(
            matches!(stale, Err(AppError::Conflict { ref code, .. }) if code == TOPIC_REVISION_CONFLICT)
        );
        let after = repo.append_exchange("t", 1, &first).unwrap();
        assert_eq!(after.revision, 2);
        let after = repo
            .append_exchange(
                "t",
                2,
                &exchange(
                    "e2",
                    Some("r1"),
                    vec![response("r2", ChatResponseStatus::Queued, "")],
                ),
            )
            .unwrap();
        assert_eq!(after.revision, 3);
        assert_eq!(
            after
                .exchanges
                .iter()
                .map(|e| e.id.as_str())
                .collect::<Vec<_>>(),
            ["e1", "e2"]
        );
        let bad_parent = exchange("e3", Some("e1"), vec![]);
        assert!(matches!(
            repo.append_exchange("t", 3, &bad_parent),
            Err(AppError::Parse(_))
        ));
    }

    #[test]
    fn transitions_stream_finish_and_reject_inactive_or_missing_responses() {
        let repo = PostgresWorkbenchRepository::new_for_tests().unwrap();
        repo.insert_topic(&thread(
            "t",
            vec![exchange(
                "e",
                None,
                vec![response("r", ChatResponseStatus::Queued, "")],
            )],
        ))
        .unwrap();
        let started = repo
            .transition_response("t", "e", "r", &ResponseChange::Start)
            .unwrap();
        assert_eq!(started.response.status, ChatResponseStatus::Running);
        assert_eq!((started.response.seq, started.revision), (1, 2));
        for part in ["Hel", "lo"] {
            repo.transition_response("t", "e", "r", &ResponseChange::AppendText(part.into()))
                .unwrap();
        }
        let done = repo
            .transition_response(
                "t",
                "e",
                "r",
                &ResponseChange::Finish {
                    status: ChatResponseStatus::Completed,
                    error: None,
                },
            )
            .unwrap();
        assert_eq!(done.response.text, "Hello");
        assert_eq!((done.response.seq, done.revision), (4, 5));
        assert_eq!(done.purpose, ChatPurpose::Chat);
        let saved = repo.get_topic("t").unwrap();
        assert_eq!(
            saved.exchanges[0].selected_response_id.as_deref(),
            Some("r")
        );
        assert!(matches!(
            repo.transition_response("t", "e", "r", &ResponseChange::Start),
            Err(AppError::Other(ref text)) if text == RESPONSE_INACTIVE
        ));
        assert!(matches!(
            repo.transition_response("t", "e", "nope", &ResponseChange::Start),
            Err(AppError::NotFound(ref text)) if text.contains("response")
        ));
        assert!(matches!(
            repo.transition_response("t", "nope", "r", &ResponseChange::Start),
            Err(AppError::NotFound(ref text)) if text.contains("exchange")
        ));
        assert!(matches!(
            repo.transition_response(
                "t",
                "e",
                "r",
                &ResponseChange::Finish {
                    status: ChatResponseStatus::Running,
                    error: None
                }
            ),
            Err(AppError::Parse(_))
        ));
        assert!(matches!(
            repo.transition_response("t", "e", "r", &ResponseChange::AppendText("\0".into())),
            Err(AppError::Parse(_))
        ));
    }

    #[test]
    fn cancelling_selecting_and_interrupting_follow_response_state() {
        let repo = PostgresWorkbenchRepository::new_for_tests().unwrap();
        repo.insert_topic(&thread(
            "t",
            vec![exchange(
                "e",
                None,
                vec![
                    response("a", ChatResponseStatus::Queued, ""),
                    response("b", ChatResponseStatus::Running, ""),
                    response("c", ChatResponseStatus::Completed, "done"),
                ],
            )],
        ))
        .unwrap();
        let (_, one) = repo.cancel_responses("t", "e", Some("a")).unwrap();
        assert_eq!(one, ["a"]);
        let (after_cancel, rest) = repo.cancel_responses("t", "e", None).unwrap();
        assert_eq!(rest, ["b"]);
        assert_eq!(
            after_cancel.exchanges[0].responses[1].status,
            ChatResponseStatus::Cancelled
        );
        assert!(matches!(
            repo.cancel_responses("t", "e", Some("zz")),
            Err(AppError::NotFound(_))
        ));
        assert!(matches!(
            repo.select_response("t", "e", "a"),
            Err(AppError::Parse(_))
        ));
        let selected = repo.select_response("t", "e", "c").unwrap();
        assert_eq!(
            selected.exchanges[0].selected_response_id.as_deref(),
            Some("c")
        );

        repo.insert_topic(&thread(
            "u",
            vec![exchange(
                "f",
                None,
                vec![
                    response("x", ChatResponseStatus::Running, "partial"),
                    response("y", ChatResponseStatus::Queued, ""),
                ],
            )],
        ))
        .unwrap();
        let interrupted = repo
            .interrupt_responses("u", &["x".to_string()], "worker gone")
            .unwrap();
        let x = &interrupted.exchanges[0].responses[0];
        assert_eq!(x.status, ChatResponseStatus::Interrupted);
        assert_eq!(
            (x.text.as_str(), x.error.as_deref()),
            ("partial", Some("worker gone"))
        );
        assert_eq!(repo.recover_active_responses("restarted").unwrap(), 1);
        let recovered = repo.get_topic("u").unwrap();
        assert_eq!(
            recovered.exchanges[0].responses[1].status,
            ChatResponseStatus::Interrupted
        );
        assert_eq!(recovered.revision, 3);
        assert_eq!(repo.recover_active_responses("again").unwrap(), 0);
    }

    #[test]
    fn rename_delete_and_insert_integrity() {
        let repo = PostgresWorkbenchRepository::new_for_tests().unwrap();
        let mut original = thread(
            "t",
            vec![exchange(
                "e",
                None,
                vec![response("r", ChatResponseStatus::Completed, "a")],
            )],
        );
        repo.insert_topic(&original).unwrap();
        let renamed = repo.rename_topic("t", "New title").unwrap();
        assert_eq!((renamed.title.as_str(), renamed.revision), ("New title", 2));
        assert!(repo.delete_topic("t").unwrap());
        assert!(!repo.delete_topic("t").unwrap());
        let remaining: i64 = repo
            .database
            .connection()
            .unwrap()
            .query_one("SELECT count(*) FROM workbench_messages", &[])
            .unwrap()
            .get(0);
        assert_eq!(remaining, 0);

        original.exchanges[0].selected_response_id = Some("missing".into());
        assert!(matches!(
            repo.insert_topic(&original),
            Err(AppError::Parse(_))
        ));
        assert!(matches!(repo.get_topic("t"), Err(AppError::NotFound(_))));
        original.exchanges[0].selected_response_id = None;
        original.exchanges[0].input = "nul\0".into();
        assert!(matches!(
            repo.insert_topic(&original),
            Err(AppError::Parse(_))
        ));
    }
}
