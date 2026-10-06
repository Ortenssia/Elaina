//! The tool calls an answer made: rows under the answer, in call order. A
//! tool row's content is its result and its error column its failure.

use super::{bump_revision, lock_topic, missing, reject_nul, MESSAGE_COLUMNS};
use crate::domain::stardust::workbench::{ChatToolCall, ChatToolStatus};
use crate::infra::database::postgres::{PgExecutor, PgTransaction};
use crate::infra::database::postgres_workbench::{to_i64, to_u64, PostgresWorkbenchRepository};
use crate::interface::new_protocol_id;
use crate::{AppError, Result};
use serde_json::{json, Value};
use tokio_postgres::Row;

/// The largest tool result kept with a call, in bytes; longer ones are cut.
pub const MAX_TOOL_RESULT_BYTES: usize = 64 * 1024;
const MAX_TOOL_ARGUMENT_BYTES: usize = 64 * 1024;
const TRUNCATED: &str = "\n…（结果过长，已截断）";

pub(super) fn tool_status_text(status: ChatToolStatus) -> &'static str {
    match status {
        ChatToolStatus::Running => "running",
        ChatToolStatus::PendingApproval => "pending_approval",
        ChatToolStatus::Completed => "completed",
        ChatToolStatus::Failed => "failed",
        ChatToolStatus::Denied => "denied",
        ChatToolStatus::Cancelled => "cancelled",
        ChatToolStatus::Interrupted => "interrupted",
    }
}

fn parse_tool_status(value: &str) -> Result<ChatToolStatus> {
    Ok(match value {
        "running" => ChatToolStatus::Running,
        "pending_approval" => ChatToolStatus::PendingApproval,
        "completed" => ChatToolStatus::Completed,
        "failed" => ChatToolStatus::Failed,
        "denied" => ChatToolStatus::Denied,
        "cancelled" => ChatToolStatus::Cancelled,
        "interrupted" => ChatToolStatus::Interrupted,
        other => {
            return Err(AppError::Database(format!(
                "Unknown workbench tool status '{other}'"
            )))
        }
    })
}

/// A tool row read with `MESSAGE_COLUMNS`.
pub(super) fn tool_from_row(row: &Row) -> Result<ChatToolCall> {
    let tool: Value = row.get(14);
    let field = |name: &str| {
        tool.get(name)
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or_else(|| AppError::Database(format!("Tool row lacks '{name}'")))
    };
    Ok(ChatToolCall {
        id: row.get(0),
        call_id: field("callId")?,
        name: field("name")?,
        arguments: field("arguments")?,
        status: parse_tool_status(row.get(6))?,
        result: row.get(4),
        error: row.get(7),
        seq: to_u64(row.get(8))?,
        created_at: row.get(12),
    })
}

pub(super) fn insert_tool_row(
    tx: &mut PgTransaction<'_>,
    topic_id: &str,
    response_id: &str,
    position: i32,
    call: &ChatToolCall,
) -> Result<()> {
    reject_nul(&call.result)?;
    reject_nul(&call.arguments)?;
    tx.execute(
        "INSERT INTO workbench_messages
         (id,topic_id,role,parent_id,position,content,status,error,seq,created_at,tool)
         VALUES($1,$2,'tool',$3,$4,$5,$6,$7,$8,$9,$10)",
        &[
            &call.id,
            &topic_id,
            &response_id,
            &position,
            &call.result,
            &tool_status_text(call.status),
            &call.error,
            &to_i64(call.seq)?,
            &call.created_at,
            &json!({"callId": call.call_id, "name": call.name, "arguments": call.arguments}),
        ],
    )?;
    Ok(())
}

/// A tool call after a write, with the topic revision the write produced.
#[derive(Debug, Clone)]
pub struct ToolTransition {
    pub revision: u64,
    pub call: ChatToolCall,
}

/// Keeps at most `MAX_TOOL_RESULT_BYTES` of a result, cut at a character.
fn bounded(result: &str) -> String {
    if result.len() <= MAX_TOOL_RESULT_BYTES {
        return result.to_string();
    }
    let mut end = MAX_TOOL_RESULT_BYTES - TRUNCATED.len();
    while !result.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}{TRUNCATED}", &result[..end])
}

impl PostgresWorkbenchRepository {
    /// One call of the answer `response_id`.
    pub fn tool_call(
        &self,
        topic_id: &str,
        response_id: &str,
        tool_id: &str,
    ) -> Result<ChatToolCall> {
        let mut connection = self.database.connection()?;
        let row = connection
            .query_opt(
                &format!(
                    "SELECT {MESSAGE_COLUMNS} FROM workbench_messages
                     WHERE id=$1 AND topic_id=$2 AND parent_id=$3 AND role='tool'"
                ),
                &[&tool_id, &topic_id, &response_id],
            )?
            .ok_or_else(|| missing("tool call", tool_id))?;
        tool_from_row(&row)
    }

    /// Records a call that the running answer `response_id` started.
    pub fn start_tool_call(
        &self,
        topic_id: &str,
        response_id: &str,
        call_id: &str,
        name: &str,
        arguments: &str,
    ) -> Result<ToolTransition> {
        if call_id.is_empty() || call_id.len() > 256 || name.is_empty() || name.len() > 256 {
            return Err(AppError::Parse("A tool call needs a call id and a name of at most 256 bytes".into()));
        }
        if arguments.len() > MAX_TOOL_ARGUMENT_BYTES {
            return Err(AppError::Parse("Tool arguments exceed 64 KiB".into()));
        }
        let mut connection = self.database.connection()?;
        let mut tx = connection.transaction()?;
        lock_topic(&mut tx, topic_id)?;
        let status: String = tx
            .query_opt(
                "SELECT status FROM workbench_messages WHERE id=$1 AND topic_id=$2 AND role='assistant'",
                &[&response_id, &topic_id],
            )?
            .ok_or_else(|| missing("response", response_id))?
            .get(0);
        if status != "running" && status != "queued" {
            return Err(AppError::Other("The answer is no longer running".into()));
        }
        let position: i32 = tx
            .query_opt(
                "SELECT coalesce(max(position)+1,0) FROM workbench_messages
                 WHERE parent_id=$1 AND role='tool'",
                &[&response_id],
            )?
            .map(|row| row.get(0))
            .unwrap_or(0);
        let call = ChatToolCall {
            id: new_protocol_id("tool"),
            call_id: call_id.into(),
            name: name.into(),
            arguments: arguments.into(),
            status: ChatToolStatus::Running,
            result: String::new(),
            error: None,
            seq: 0,
            created_at: chrono::Utc::now().to_rfc3339(),
        };
        insert_tool_row(&mut tx, topic_id, response_id, position, &call)?;
        let revision = bump_revision(&mut tx, topic_id)?;
        tx.commit()?;
        Ok(ToolTransition { revision, call })
    }

    /// Moves a call between running and waiting for the user's approval.
    pub fn set_tool_waiting(
        &self,
        topic_id: &str,
        tool_id: &str,
        waiting: bool,
    ) -> Result<ToolTransition> {
        let (from, to) = if waiting {
            ("running", "pending_approval")
        } else {
            ("pending_approval", "running")
        };
        let mut connection = self.database.connection()?;
        let mut tx = connection.transaction()?;
        lock_topic(&mut tx, topic_id)?;
        let row = tx
            .query_opt(
                &format!(
                    "UPDATE workbench_messages SET status=$3,seq=seq+1
                     WHERE id=$1 AND topic_id=$2 AND role='tool' AND status=$4
                     RETURNING {MESSAGE_COLUMNS}"
                ),
                &[&tool_id, &topic_id, &to, &from],
            )?
            .ok_or_else(|| AppError::Other("The tool call is no longer active".into()))?;
        let call = tool_from_row(&row)?;
        let revision = bump_revision(&mut tx, topic_id)?;
        tx.commit()?;
        Ok(ToolTransition { revision, call })
    }

    /// Settles a running or pending call with a terminal status and its result.
    pub fn finish_tool_call(
        &self,
        topic_id: &str,
        tool_id: &str,
        status: ChatToolStatus,
        result: &str,
        error: Option<&str>,
    ) -> Result<ToolTransition> {
        if status.is_active() {
            return Err(AppError::Parse("A finished tool call needs a terminal status".into()));
        }
        reject_nul(result)?;
        let mut connection = self.database.connection()?;
        let mut tx = connection.transaction()?;
        lock_topic(&mut tx, topic_id)?;
        let row = tx.query_opt(
            &format!(
                "UPDATE workbench_messages SET status=$3,content=$4,error=$5,seq=seq+1
                 WHERE id=$1 AND topic_id=$2 AND role='tool'
                   AND status IN ('running','pending_approval')
                 RETURNING {MESSAGE_COLUMNS}"
            ),
            &[&tool_id, &topic_id, &tool_status_text(status), &bounded(result), &error],
        )?;
        let Some(row) = row else {
            let exists = tx.query_opt(
                "SELECT 1 FROM workbench_messages WHERE id=$1 AND topic_id=$2 AND role='tool'",
                &[&tool_id, &topic_id],
            )?;
            return Err(match exists {
                Some(_) => AppError::Other("The tool call is no longer active".into()),
                None => missing("tool call", tool_id),
            });
        };
        let call = tool_from_row(&row)?;
        let revision = bump_revision(&mut tx, topic_id)?;
        tx.commit()?;
        Ok(ToolTransition { revision, call })
    }
}

#[cfg(test)]
mod tests {
    use super::super::fixtures::*;
    use super::super::ResponseChange;
    use super::*;
    use crate::domain::stardust::workbench::{ChatResponseStatus, ChatToolCall};

    fn running(repo: &PostgresWorkbenchRepository) {
        repo.insert_topic(&topic(
            "t",
            vec![exchange("e", None, vec![response("r", ChatResponseStatus::Running, "")])],
        ))
        .unwrap();
    }

    #[test]
    fn calls_are_stored_in_order_and_settle_once() {
        let repo = seeded();
        running(&repo);
        let first = repo.start_tool_call("t", "r", "call-1", "capability.stardust_time", "{}").unwrap();
        let second = repo
            .start_tool_call("t", "r", "call-2", "capability.stardust_web_search", r#"{"query":"x"}"#)
            .unwrap();
        assert!(second.revision > first.revision);
        let (first, second) = (first.call, second.call);
        assert_eq!(repo.tool_call("t", "r", &second.id).unwrap(), second);
        assert!(matches!(repo.tool_call("t", "other", &second.id), Err(AppError::NotFound(_))));
        let done = repo
            .finish_tool_call("t", &first.id, ChatToolStatus::Completed, "12:00", None)
            .unwrap();
        assert_eq!(done.revision, repo.get_topic("t").unwrap().revision);
        let done = done.call;
        assert_eq!((done.status, done.result.as_str(), done.seq), (ChatToolStatus::Completed, "12:00", 1));
        let stored = repo.get_topic("t").unwrap();
        let calls = &stored.exchanges[0].responses[0].tool_calls;
        assert_eq!(calls.iter().map(|call| call.call_id.as_str()).collect::<Vec<_>>(), ["call-1", "call-2"]);
        assert_eq!(calls[1], second);
        assert_eq!(repo.list_topics().unwrap()[0].active_responses, 1, "tool rows counted as answers");

        assert!(matches!(
            repo.finish_tool_call("t", &first.id, ChatToolStatus::Failed, "", None),
            Err(AppError::Other(_))
        ));
        assert!(matches!(
            repo.finish_tool_call("t", &second.id, ChatToolStatus::Running, "", None),
            Err(AppError::Parse(_))
        ));
        assert!(matches!(repo.start_tool_call("t", "e", "c", "n", "{}"), Err(AppError::NotFound(_))));
        let long = "字".repeat(MAX_TOOL_RESULT_BYTES);
        let cut = repo.finish_tool_call("t", &second.id, ChatToolStatus::Completed, &long, None).unwrap().call;
        assert!(cut.result.len() <= MAX_TOOL_RESULT_BYTES && cut.result.ends_with("已截断）"));
    }

    #[test]
    fn a_call_waits_for_approval_and_resumes_once() {
        let repo = seeded();
        running(&repo);
        let call = repo.start_tool_call("t", "r", "c", "capability.plugin.x", "{}").unwrap().call;
        let waiting = repo.set_tool_waiting("t", &call.id, true).unwrap();
        assert_eq!((waiting.call.status, waiting.call.seq), (ChatToolStatus::PendingApproval, 1));
        assert!(matches!(repo.set_tool_waiting("t", &call.id, true), Err(AppError::Other(_))));
        let resumed = repo.set_tool_waiting("t", &call.id, false).unwrap();
        assert_eq!((resumed.call.status, resumed.call.seq), (ChatToolStatus::Running, 2));
        assert!(resumed.revision > waiting.revision);
        repo.set_tool_waiting("t", &call.id, true).unwrap();
        let denied = repo
            .finish_tool_call("t", &call.id, ChatToolStatus::Denied, "", Some("no"))
            .unwrap();
        assert_eq!(denied.call.status, ChatToolStatus::Denied);
        assert!(repo.set_tool_waiting("t", &call.id, false).is_err());
    }

    #[test]
    fn settling_or_stopping_an_answer_settles_its_open_calls() {
        let repo = seeded();
        running(&repo);
        let call = repo.start_tool_call("t", "r", "c", "capability.stardust_time", "{}").unwrap().call;
        repo.cancel_responses("t", "e", Some("r")).unwrap();
        let stopped = repo.get_topic("t").unwrap();
        assert_eq!(stopped.exchanges[0].responses[0].tool_calls[0].status, ChatToolStatus::Cancelled);
        assert!(matches!(repo.start_tool_call("t", "r", "c2", "n", "{}"), Err(AppError::Other(_))));
        assert!(repo.finish_tool_call("t", &call.id, ChatToolStatus::Completed, "", None).is_err());

        repo.insert_topic(&topic(
            "u",
            vec![exchange("f", None, vec![response("s", ChatResponseStatus::Running, "")])],
        ))
        .unwrap();
        repo.start_tool_call("u", "s", "c", "capability.stardust_time", "{}").unwrap();
        repo.transition_response(
            "u",
            "f",
            "s",
            &ResponseChange::Finish { status: ChatResponseStatus::Failed, error: Some("x".into()), usage: None },
        )
        .unwrap();
        let finished = repo.get_topic("u").unwrap();
        assert_eq!(finished.exchanges[0].responses[0].tool_calls[0].status, ChatToolStatus::Interrupted);

        repo.insert_topic(&topic(
            "v",
            vec![exchange("g", None, vec![response("w", ChatResponseStatus::Running, "")])],
        ))
        .unwrap();
        let pending = repo.start_tool_call("v", "w", "c", "capability.mcp", "{}").unwrap().call;
        repo.execute_for_tests(&format!(
            "UPDATE workbench_messages SET status='pending_approval' WHERE id='{}'",
            pending.id
        ))
        .unwrap();
        repo.recover_active_responses("restarted").unwrap();
        let recovered = repo.get_topic("v").unwrap();
        assert_eq!(recovered.exchanges[0].responses[0].tool_calls[0].status, ChatToolStatus::Interrupted);
    }

    #[test]
    fn tool_rows_round_trip_and_stay_out_of_search_branches_and_shape() {
        let repo = seeded();
        let mut answer = response("r", ChatResponseStatus::Completed, "answer");
        answer.tool_calls = vec![ChatToolCall {
            id: "tool-1".into(),
            call_id: "c".into(),
            name: "capability.stardust_read_webpage".into(),
            arguments: r#"{"url":"https://example.com"}"#.into(),
            status: ChatToolStatus::Completed,
            result: "UNIQUE_TOOL_RESULT".into(),
            error: None,
            seq: 2,
            created_at: T0.into(),
        }];
        let mut item = topic("t", vec![exchange("e", None, vec![answer])]);
        item.selected_root_id = Some("e".into());
        repo.insert_topic(&item).unwrap();
        let stored = repo.get_topic("t").unwrap();
        same(&stored, &item);
        assert!(stored.exchanges[0].responses[0].selected_exchange_id.is_none());
        assert!(repo.search_messages(&["UNIQUE_TOOL_RESULT".into()], 10).unwrap().is_empty());
        assert!(repo
            .execute_for_tests(
                "INSERT INTO workbench_messages (id,topic_id,role,parent_id,position,content,route,status,seq,created_at,tool)
                 VALUES ('bad','t','tool','r',9,'', '{}'::jsonb,'completed',0,'now','{}'::jsonb)"
            )
            .is_err(), "a tool row with a route passed the shape rule");
        let removed = repo.delete_message("t", "r").unwrap();
        assert!(removed.exchanges[0].responses.is_empty());
        let left: i64 = repo
            .database
            .connection()
            .unwrap()
            .query_one("SELECT count(*) FROM workbench_messages WHERE role='tool'", &[])
            .unwrap()
            .get(0);
        assert_eq!(left, 0);
    }
}
