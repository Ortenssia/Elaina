//! Chat and translation topics: one `workbench_messages` row per user input or
//! model response, so a streamed delta updates a single row instead of
//! rewriting every topic. The repository keeps the service-facing
//! `ChatTopic` shape and bumps the topic revision in the same transaction as
//! every mutation.

use std::collections::HashMap;

use serde_json::{json, Value};
use tokio_postgres::Row;

use super::{from_json, to_i32, to_i64, to_json, to_u64, to_usize, PostgresWorkbenchRepository};
use crate::domain::stardust::workbench::{
    ChatExchange, ChatPurpose, ChatResponse, ChatResponseStatus, ChatTokenUsage, ChatToolCall,
    ChatTopic, ChatTopicSummary,
};
use crate::infra::database::postgres::{PgExecutor, PgTransaction};
use crate::{AppError, Result};

#[cfg(test)]
pub(super) mod fixtures;
mod search;
mod tools;
mod tree;

pub use tools::{ToolTransition, MAX_TOOL_RESULT_BYTES};

/// Conflict code when an exchange is appended against a stale topic revision.
pub const TOPIC_REVISION_CONFLICT: &str = "WORKBENCH_TOPIC_REVISION_CONFLICT";
pub const PINNED_SET_CONFLICT: &str = "WORKBENCH_PINNED_SET_CONFLICT";
/// Error text when a transition targets a response that is no longer active.
pub const RESPONSE_INACTIVE: &str = "WORKBENCH_RESPONSE_INACTIVE";

const MESSAGE_COLUMNS: &str = "id,role,parent_id,position,content,route,status,error,seq,\
                               context,languages,selected_child_id,created_at,usage,tool,\
                               tool_choice";
const RESPONSE_COLUMNS: &str = "id,route,status,content,error,seq,selected_child_id,usage";

/// One change applied to an active response.
#[derive(Debug, Clone)]
pub enum ResponseChange {
    Start,
    AppendText(String),
    Finish {
        status: ChatResponseStatus,
        error: Option<String>,
        usage: Option<ChatTokenUsage>,
    },
}

/// A response after a transition, with the topic fields an event needs.
#[derive(Debug, Clone)]
pub struct ResponseTransition {
    pub topic_id: String,
    pub purpose: ChatPurpose,
    pub revision: u64,
    pub response: ChatResponse,
}

impl PostgresWorkbenchRepository {
    /// Inserts a topic with all of its exchanges. Topic creation and the
    /// one-shot JSON importer share this path.
    pub fn insert_topic(&self, topic: &ChatTopic) -> Result<()> {
        let mut connection = self.database.connection()?;
        let mut tx = connection.transaction()?;
        reject_nul(&topic.draft)?;
        let pinned = topic
            .pinned_position
            .map(|position| to_i32(position as usize))
            .transpose()?;
        tx.execute(
            "INSERT INTO workbench_topics
             (id,assistant_id,purpose,title,settings,revision,created_at,updated_at,
              pinned_position,opened_at,draft)
             VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11)",
            &[
                &topic.id,
                &topic.assistant_id,
                &purpose_text(topic.purpose),
                &topic.title,
                &to_json(&topic.settings)?,
                &to_i64(topic.revision)?,
                &topic.created_at,
                &topic.updated_at,
                &pinned,
                &topic.opened_at,
                &topic.draft,
            ],
        )?;
        for (position, exchange) in topic.exchanges.iter().enumerate() {
            insert_exchange(&mut tx, &topic.id, to_i32(position)?, exchange)?;
        }
        // Continuations exist only once every exchange is stored.
        for exchange in &topic.exchanges {
            for response in &exchange.responses {
                if let Some(child) = &response.selected_exchange_id {
                    tree::select_continuation(&mut tx, &topic.id, &response.id, child)?;
                }
            }
        }
        if let Some(root) = &topic.selected_root_id {
            tree::select_root(&mut tx, &topic.id, root)?;
        }
        tree::fill_selected_branches(&mut tx, &topic.id)?;
        tx.commit()
    }

    pub fn get_topic(&self, id: &str) -> Result<ChatTopic> {
        let mut connection = self.database.connection()?;
        let mut tx = connection.transaction()?;
        // The topic row and its messages come from one snapshot.
        tx.batch_execute("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ")?;
        let topic = load_topic(&mut tx, id)?;
        tx.commit()?;
        Ok(topic)
    }

    /// Topic summaries: pinned topics in their order, then the most recently updated.
    pub fn list_topics(&self) -> Result<Vec<ChatTopicSummary>> {
        self.database
            .connection()?
            .query(
                "SELECT t.id,t.assistant_id,t.purpose,t.title,t.revision,t.created_at,t.updated_at,
                        count(m.id) FILTER (WHERE m.role='user'),
                        count(m.id) FILTER (WHERE m.role='assistant' AND m.status IN ('queued','running')),
                        t.pinned_position,t.opened_at
                 FROM workbench_topics t LEFT JOIN workbench_messages m ON m.topic_id=t.id
                 GROUP BY t.id
                 ORDER BY (t.pinned_position IS NULL), t.pinned_position, t.updated_at DESC, t.id",
                &[],
            )?
            .iter()
            .map(|row| {
                Ok(ChatTopicSummary {
                    id: row.get(0),
                    assistant_id: row.get(1),
                    purpose: parse_purpose(row.get(2))?,
                    title: row.get(3),
                    revision: to_u64(row.get(4))?,
                    created_at: row.get(5),
                    updated_at: row.get(6),
                    pinned_position: to_position(row.get(9))?,
                    opened_at: row.get(10),
                    exchange_count: to_usize(row.get(7))?,
                    active_responses: to_usize(row.get(8))?,
                })
            })
            .collect()
    }

    /// Pins a topic after the other pinned topics of its assistant and
    /// purpose, or unpins it and closes the gap. The revision is unchanged.
    pub fn set_topic_pinned(&self, id: &str, pinned: bool) -> Result<()> {
        let mut connection = self.database.connection()?;
        let mut tx = connection.transaction()?;
        let row = tx
            .query_opt(
                "SELECT assistant_id,purpose FROM workbench_topics WHERE id=$1",
                &[&id],
            )?
            .ok_or_else(|| missing("topic", id))?;
        let (assistant_id, purpose): (String, String) = (row.get(0), row.get(1));
        lock_topic_group(&mut tx, &assistant_id, &purpose)?;
        let current: Option<i32> = tx
            .query_opt("SELECT pinned_position FROM workbench_topics WHERE id=$1", &[&id])?
            .ok_or_else(|| missing("topic", id))?
            .get(0);
        match (pinned, current) {
            (true, None) => {
                let next: i32 = tx
                    .query_opt(
                        "SELECT coalesce(max(pinned_position)+1,0) FROM workbench_topics
                         WHERE assistant_id=$1 AND purpose=$2",
                        &[&assistant_id, &purpose],
                    )?
                    .map(|row| row.get(0))
                    .unwrap_or(0);
                tx.execute(
                    "UPDATE workbench_topics SET pinned_position=$2 WHERE id=$1",
                    &[&id, &next],
                )?;
            }
            (false, Some(position)) => {
                tx.execute(
                    "UPDATE workbench_topics SET pinned_position=NULL WHERE id=$1",
                    &[&id],
                )?;
                tx.execute(
                    "UPDATE workbench_topics SET pinned_position=pinned_position-1
                     WHERE assistant_id=$1 AND purpose=$2 AND pinned_position>$3",
                    &[&assistant_id, &purpose, &position],
                )?;
            }
            _ => {}
        }
        tx.commit()
    }

    /// Rewrites the pin order. `ids` must be exactly the pinned topics of the
    /// assistant and purpose; otherwise nothing changes.
    pub fn reorder_pinned_topics(
        &self,
        assistant_id: &str,
        purpose: ChatPurpose,
        ids: &[String],
    ) -> Result<()> {
        let mut connection = self.database.connection()?;
        let mut tx = connection.transaction()?;
        let purpose = purpose_text(purpose);
        lock_topic_group(&mut tx, assistant_id, purpose)?;
        let mut pinned: Vec<String> = tx
            .query(
                "SELECT id FROM workbench_topics
                 WHERE assistant_id=$1 AND purpose=$2 AND pinned_position IS NOT NULL",
                &[&assistant_id, &purpose],
            )?
            .iter()
            .map(|row| row.get(0))
            .collect();
        let mut requested = ids.to_vec();
        pinned.sort();
        requested.sort();
        requested.dedup();
        if requested.len() != ids.len() || requested != pinned {
            return Err(AppError::Conflict {
                code: PINNED_SET_CONFLICT.into(),
                message: "Pinned topics changed; refresh and reorder again".into(),
                details: json!({ "assistant_id": assistant_id, "purpose": purpose }),
            });
        }
        for (position, id) in ids.iter().enumerate() {
            tx.execute(
                "UPDATE workbench_topics SET pinned_position=$2 WHERE id=$1",
                &[id, &to_i32(position)?],
            )?;
        }
        tx.commit()
    }

    /// Records when a topic was last opened. The revision is unchanged.
    pub fn mark_topic_opened(&self, id: &str, at: &str) -> Result<()> {
        let updated = self
            .database
            .connection()?
            .execute("UPDATE workbench_topics SET opened_at=$2 WHERE id=$1", &[&id, &at])?;
        if updated == 0 {
            return Err(missing("topic", id));
        }
        Ok(())
    }

    /// Stores the unsent composer text. The revision is unchanged.
    pub fn save_topic_draft(&self, id: &str, draft: &str) -> Result<()> {
        let updated = self
            .database
            .connection()?
            .execute("UPDATE workbench_topics SET draft=$2 WHERE id=$1", &[&id, &draft])?;
        if updated == 0 {
            return Err(missing("topic", id));
        }
        Ok(())
    }

    pub fn rename_topic(&self, id: &str, title: &str) -> Result<ChatTopic> {
        let mut connection = self.database.connection()?;
        let mut tx = connection.transaction()?;
        lock_topic(&mut tx, id)?;
        tx.execute(
            "UPDATE workbench_topics SET title=$2 WHERE id=$1",
            &[&id, &title],
        )?;
        bump_revision(&mut tx, id)?;
        let topic = load_topic(&mut tx, id)?;
        tx.commit()?;
        Ok(topic)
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
    ) -> Result<ChatTopic> {
        let mut connection = self.database.connection()?;
        let mut tx = connection.transaction()?;
        let (_, revision) = lock_topic(&mut tx, topic_id)?;
        ensure_revision(topic_id, expected_revision, revision)?;
        let position: i32 = tx
            .query_opt(
                "SELECT coalesce(max(position)+1,0) FROM workbench_messages
                 WHERE topic_id=$1 AND role='user'",
                &[&topic_id],
            )?
            .map(|row| row.get(0))
            .unwrap_or(0);
        insert_exchange(&mut tx, topic_id, position, exchange)?;
        tree::activate_path(&mut tx, topic_id, &exchange.id)?;
        tx.execute("UPDATE workbench_topics SET draft='' WHERE id=$1", &[&topic_id])?;
        bump_revision(&mut tx, topic_id)?;
        let topic = load_topic(&mut tx, topic_id)?;
        tx.commit()?;
        Ok(topic)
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
            ResponseChange::Finish {
                status,
                error,
                usage,
            } => tx.query_opt(
                &format!(
                    "UPDATE workbench_messages SET status=$2,error=$3,usage=$4,seq=seq+1
                     WHERE id=$1 RETURNING {RESPONSE_COLUMNS}"
                ),
                &[
                    &response_id,
                    &status_text(*status),
                    error,
                    &usage.as_ref().map(to_json).transpose()?,
                ],
            )?,
        }
        .ok_or_else(|| missing("response", response_id))?;
        let response = response_from_row(&row)?;
        if !response.status.is_active() {
            settle_open_tool_calls(&mut tx, &[response_id.to_string()], "interrupted", "The answer finished before this call did")?;
        }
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
            topic_id: topic_id.into(),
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
    ) -> Result<(ChatTopic, Vec<String>)> {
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
        let ids: Vec<String> = cancelled.iter().map(|(_, id)| id.clone()).collect();
        settle_open_tool_calls(&mut tx, &ids, "cancelled", "The answer was stopped")?;
        bump_revision(&mut tx, topic_id)?;
        let topic = load_topic(&mut tx, topic_id)?;
        tx.commit()?;
        Ok((topic, cancelled.into_iter().map(|(_, id)| id).collect()))
    }

    /// Interrupts the listed responses of one topic that are still active.
    pub fn interrupt_responses(
        &self,
        topic_id: &str,
        response_ids: &[String],
        reason: &str,
    ) -> Result<ChatTopic> {
        let mut connection = self.database.connection()?;
        let mut tx = connection.transaction()?;
        lock_topic(&mut tx, topic_id)?;
        tx.execute(
            "UPDATE workbench_messages SET status='interrupted',error=$3,seq=seq+1
             WHERE topic_id=$1 AND role='assistant' AND id=ANY($2)
               AND status IN ('queued','running')",
            &[&topic_id, &response_ids, &reason],
        )?;
        settle_open_tool_calls(&mut tx, response_ids, "interrupted", reason)?;
        bump_revision(&mut tx, topic_id)?;
        let topic = load_topic(&mut tx, topic_id)?;
        tx.commit()?;
        Ok(topic)
    }

    /// Startup recovery: no worker survives a restart, so every active
    /// response becomes interrupted. Returns the number of responses changed.
    pub fn recover_active_responses(&self, reason: &str) -> Result<usize> {
        let mut connection = self.database.connection()?;
        let mut tx = connection.transaction()?;
        let rows = tx.query(
            "UPDATE workbench_messages SET status='interrupted',error=$1,seq=seq+1
             WHERE status IN ('queued','running','pending_approval') RETURNING topic_id",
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
    let tool_choice = exchange.tools.as_ref().map(to_json).transpose()?;
    tx.execute(
        "INSERT INTO workbench_messages
         (id,topic_id,role,parent_id,position,content,context,languages,created_at,tool_choice)
         VALUES($1,$2,'user',$3,$4,$5,$6,$7,$8,$9)",
        &[
            &exchange.id,
            &topic_id,
            &exchange.parent_response_id,
            &position,
            &exchange.input,
            &to_json(&exchange.context_snapshot)?,
            &languages,
            &exchange.created_at,
            &tool_choice,
        ],
    )?;
    for (index, response) in exchange.responses.iter().enumerate() {
        insert_response(
            tx,
            topic_id,
            &exchange.id,
            to_i32(index)?,
            response,
            &exchange.created_at,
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

/// Settles the running or pending tool calls of the given answers.
fn settle_open_tool_calls(
    tx: &mut PgTransaction<'_>,
    response_ids: &[String],
    status: &str,
    reason: &str,
) -> Result<()> {
    tx.execute(
        "UPDATE workbench_messages SET status=$2,error=coalesce(error,$3),seq=seq+1
         WHERE role='tool' AND parent_id = ANY($1) AND status IN ('running','pending_approval')",
        &[&response_ids, &status, &reason],
    )?;
    Ok(())
}

fn insert_response(
    tx: &mut PgTransaction<'_>,
    topic_id: &str,
    exchange_id: &str,
    position: i32,
    response: &ChatResponse,
    created_at: &str,
) -> Result<()> {
    reject_nul(&response.text)?;
    tx.execute(
        "INSERT INTO workbench_messages
         (id,topic_id,role,parent_id,position,content,route,status,error,seq,created_at,usage)
         VALUES($1,$2,'assistant',$3,$4,$5,$6,$7,$8,$9,$10,$11)",
        &[
            &response.id,
            &topic_id,
            &exchange_id,
            &position,
            &response.text,
            &to_json(&response.route)?,
            &status_text(response.status),
            &response.error,
            &to_i64(response.seq)?,
            &created_at,
            &response.usage.as_ref().map(to_json).transpose()?,
        ],
    )?;
    for (index, call) in response.tool_calls.iter().enumerate() {
        tools::insert_tool_row(tx, topic_id, &response.id, to_i32(index)?, call)?;
    }
    Ok(())
}

/// Rejects a write prepared against an older topic revision.
fn ensure_revision(topic_id: &str, expected_revision: u64, revision: u64) -> Result<()> {
    if revision == expected_revision {
        return Ok(());
    }
    Err(AppError::Conflict {
        code: TOPIC_REVISION_CONFLICT.into(),
        message: "Chat changed while preparing the request; refresh and try again".into(),
        details: json!({
            "topic_id": topic_id,
            "expected_revision": expected_revision,
            "revision": revision,
        }),
    })
}

fn load_topic(tx: &mut PgTransaction<'_>, id: &str) -> Result<ChatTopic> {
    let topic = tx
        .query_opt(
            "SELECT id,assistant_id,purpose,title,settings,revision,created_at,updated_at,
                    pinned_position,opened_at,draft,selected_root_id
             FROM workbench_topics WHERE id=$1",
            &[&id],
        )?
        .ok_or_else(|| missing("topic", id))?;
    let rows = tx.query(
        &format!(
            "SELECT {MESSAGE_COLUMNS} FROM workbench_messages
             WHERE topic_id=$1 ORDER BY position,id"
        ),
        &[&id],
    )?;
    let mut exchanges: Vec<ChatExchange> = Vec::new();
    let mut responses: HashMap<String, Vec<ChatResponse>> = HashMap::new();
    let mut tool_calls: HashMap<String, Vec<ChatToolCall>> = HashMap::new();
    // Rows arrive ordered by position, so each list is already in order.
    for row in &rows {
        match row.get::<_, &str>(1) {
            "user" => exchanges.push(ChatExchange {
                id: row.get(0),
                input: row.get(4),
                parent_response_id: row.get(2),
                context_snapshot: from_json(row.get(9))?,
                languages: row.get::<_, Option<Value>>(10).map(from_json).transpose()?,
                tools: row.get::<_, Option<Value>>(15).map(from_json).transpose()?,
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
                    selected_exchange_id: row.get(11),
                    usage: row.get::<_, Option<Value>>(13).map(from_json).transpose()?,
                    tool_calls: Vec::new(),
                })
            }
            "tool" => {
                let parent: String = row.get(2);
                tool_calls.entry(parent).or_default().push(tools::tool_from_row(row)?);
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
        for response in &mut exchange.responses {
            response.tool_calls = tool_calls.remove(&response.id).unwrap_or_default();
        }
    }
    if !responses.is_empty() || !tool_calls.is_empty() {
        return Err(AppError::Database(format!(
            "Topic '{id}' has answers or tool calls whose parent is missing"
        )));
    }
    Ok(ChatTopic {
        id: topic.get(0),
        assistant_id: topic.get(1),
        purpose: parse_purpose(topic.get(2))?,
        title: topic.get(3),
        settings: from_json(topic.get(4))?,
        revision: to_u64(topic.get(5))?,
        created_at: topic.get(6),
        updated_at: topic.get(7),
        pinned_position: to_position(topic.get(8))?,
        opened_at: topic.get(9),
        draft: topic.get(10),
        selected_root_id: topic.get(11),
        exchanges,
    })
}

fn to_position(value: Option<i32>) -> Result<Option<u32>> {
    value
        .map(|position| {
            u32::try_from(position)
                .map_err(|_| AppError::Database(format!("Invalid pinned position {position}")))
        })
        .transpose()
}

/// Locks every topic of one assistant and purpose, so pin positions are
/// assigned and rewritten one writer at a time.
fn lock_topic_group(tx: &mut PgTransaction<'_>, assistant_id: &str, purpose: &str) -> Result<()> {
    tx.query(
        "SELECT id FROM workbench_topics WHERE assistant_id=$1 AND purpose=$2 FOR UPDATE",
        &[&assistant_id, &purpose],
    )?;
    Ok(())
}

fn lock_topic(tx: &mut PgTransaction<'_>, id: &str) -> Result<(ChatPurpose, u64)> {
    let row = tx
        .query_opt(
            "SELECT purpose,revision FROM workbench_topics WHERE id=$1 FOR UPDATE",
            &[&id],
        )?
        .ok_or_else(|| missing("topic", id))?;
    Ok((parse_purpose(row.get(0))?, to_u64(row.get(1))?))
}

fn bump_revision(tx: &mut PgTransaction<'_>, id: &str) -> Result<u64> {
    let row = tx
        .query_opt(
            "UPDATE workbench_topics SET revision=revision+1,updated_at=$2
             WHERE id=$1 RETURNING revision",
            &[&id, &chrono::Utc::now().to_rfc3339()],
        )?
        .ok_or_else(|| missing("topic", id))?;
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
        selected_exchange_id: row.get(6),
        usage: row.get::<_, Option<Value>>(7).map(from_json).transpose()?,
        tool_calls: Vec::new(),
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

#[cfg(test)]
mod tests {
    use super::fixtures::*;
    use super::*;
    use crate::domain::stardust::workbench::{ChatModelRoute, TranslationLanguages};

    #[test]
    fn whole_topics_round_trip_including_json_fields() {
        let repo = seeded();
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
        first.responses[0].selected_exchange_id = Some("ex2".into());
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
        let mut original = topic("t1", vec![first, second]);
        original.selected_root_id = Some("ex1".into());
        original.pinned_position = Some(0);
        original.opened_at = Some(T0.into());
        original.draft = "unsent".into();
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
        let repo = seeded();
        let mut older = topic(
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
        repo.insert_topic(&topic("newer", vec![])).unwrap();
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
        let repo = seeded();
        repo.insert_topic(&topic("t", vec![])).unwrap();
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
        let repo = seeded();
        repo.insert_topic(&topic(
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
                    usage: Some(ChatTokenUsage {
                        input_tokens: 7,
                        output_tokens: 3,
                        total_tokens: 10,
                    }),
                },
            )
            .unwrap();
        assert_eq!(done.response.text, "Hello");
        assert_eq!(done.response.usage.map(|usage| usage.total_tokens), Some(10));
        assert_eq!((done.response.seq, done.revision), (4, 5));
        assert_eq!(done.purpose, ChatPurpose::Chat);
        let saved = repo.get_topic("t").unwrap();
        assert_eq!(
            saved.exchanges[0].selected_response_id.as_deref(),
            Some("r")
        );
        assert_eq!(saved.exchanges[0].responses[0].usage, done.response.usage);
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
                    error: None,
                    usage: None,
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
        let repo = seeded();
        repo.insert_topic(&topic(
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
            repo.select_response("t", "e", "zz"),
            Err(AppError::NotFound(_))
        ));
        let selected = repo.select_response("t", "e", "c").unwrap();
        assert_eq!(
            selected.exchanges[0].selected_response_id.as_deref(),
            Some("c")
        );

        repo.insert_topic(&topic(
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
        let repo = seeded();
        let mut original = topic(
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

    fn order(repo: &PostgresWorkbenchRepository) -> Vec<(String, Option<u32>)> {
        repo.list_topics()
            .unwrap()
            .into_iter()
            .map(|summary| (summary.id, summary.pinned_position))
            .collect()
    }

    #[test]
    fn pinned_topics_lead_in_their_order_without_revision_changes() {
        let repo = seeded();
        for (id, at) in [("a", "2026-10-01"), ("b", "2026-10-02"), ("c", "2026-10-03")] {
            let mut item = topic(id, vec![]);
            item.updated_at = format!("{at}T00:00:00+00:00");
            repo.insert_topic(&item).unwrap();
        }
        let ids = |rows: Vec<(String, Option<u32>)>| rows.into_iter().map(|row| row.0).collect::<Vec<_>>();
        assert_eq!(ids(order(&repo)), ["c", "b", "a"]);
        repo.set_topic_pinned("a", true).unwrap();
        repo.set_topic_pinned("b", true).unwrap();
        repo.set_topic_pinned("b", true).unwrap();
        assert_eq!(
            order(&repo),
            [("a".into(), Some(0)), ("b".into(), Some(1)), ("c".into(), None)]
        );
        assert!(repo.list_topics().unwrap().iter().all(|summary| summary.revision == 1));

        let conflict = repo
            .reorder_pinned_topics("default", ChatPurpose::Chat, &["b".into(), "c".into()])
            .unwrap_err();
        assert!(matches!(conflict, AppError::Conflict { ref code, .. } if code == PINNED_SET_CONFLICT));
        assert!(repo
            .reorder_pinned_topics("default", ChatPurpose::Chat, &["b".into(), "b".into()])
            .is_err());
        assert_eq!(ids(order(&repo)), ["a", "b", "c"]);
        repo.reorder_pinned_topics("default", ChatPurpose::Chat, &["b".into(), "a".into()])
            .unwrap();
        assert_eq!(ids(order(&repo)), ["b", "a", "c"]);

        repo.set_topic_pinned("b", false).unwrap();
        assert_eq!(
            order(&repo),
            [("a".into(), Some(0)), ("c".into(), None), ("b".into(), None)]
        );
        assert!(repo.set_topic_pinned("missing", true).is_err());
    }

    #[test]
    fn opening_and_drafts_keep_the_revision_and_sending_clears_the_draft() {
        let repo = seeded();
        repo.insert_topic(&topic("t", vec![])).unwrap();
        repo.mark_topic_opened("t", "2026-10-06T00:00:00+00:00").unwrap();
        repo.save_topic_draft("t", "  unsent\nline  ").unwrap();
        let stored = repo.get_topic("t").unwrap();
        assert_eq!(stored.revision, 1);
        assert_eq!(stored.opened_at.as_deref(), Some("2026-10-06T00:00:00+00:00"));
        assert_eq!(stored.draft, "  unsent\nline  ");
        assert_eq!(repo.list_topics().unwrap()[0].opened_at, stored.opened_at);
        assert!(repo.save_topic_draft("missing", "x").is_err());
        assert!(repo.mark_topic_opened("missing", "x").is_err());

        let sent = repo
            .append_exchange("t", 1, &exchange("e1", None, vec![response("r", ChatResponseStatus::Queued, "")]))
            .unwrap();
        assert_eq!(sent.draft, "");
        assert_eq!(sent.revision, 2);
    }

    #[test]
    fn migration_renames_only_the_untouched_default_assistant() {
        let migration = include_str!("../../../../migrations/postgres/0009_workbench_topic_state.sql");
        let rename = &migration[migration.find("WITH renamed").unwrap()..];
        let read = |repo: &PostgresWorkbenchRepository| {
            let mut connection = repo.database.connection().unwrap();
            let row = connection
                .query_opt(
                    "SELECT a.name,a.revision,c.revision FROM workbench_assistants a, workbench_assistant_catalog c
                     WHERE a.id='default'",
                    &[],
                )
                .unwrap()
                .unwrap();
            (row.get::<_, String>(0), row.get::<_, i64>(1), row.get::<_, i64>(2))
        };
        let repo = seeded();
        repo.execute_for_tests("UPDATE workbench_assistants SET name='默认聊天工作区' WHERE id='default'")
            .unwrap();
        let (_, assistant, catalog) = read(&repo);
        repo.execute_for_tests(rename).unwrap();
        assert_eq!(read(&repo), ("默认助手".into(), assistant + 1, catalog + 1));
        repo.execute_for_tests("UPDATE workbench_assistants SET name='我的助手' WHERE id='default'")
            .unwrap();
        let before = read(&repo);
        repo.execute_for_tests(rename).unwrap();
        assert_eq!(read(&repo), before);
    }
}
