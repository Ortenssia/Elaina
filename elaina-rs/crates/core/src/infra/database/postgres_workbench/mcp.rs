//! MCP server definitions, one row per server with its transport as JSON.
//! Environment entries name variables; their values are never stored.

use super::{from_json, to_i64, to_json, to_u64, PostgresWorkbenchRepository};
use crate::domain::stardust::mcp::{
    validate_mcp_server_id, McpServer, McpServerDraft, MAX_MCP_SERVERS,
};
use crate::infra::database::postgres::PgExecutor;
use crate::{AppError, Result};
use serde_json::Value;
use tokio_postgres::Row;

const COLUMNS: &str = "id,revision,name,enabled,timeout_seconds,transport,created_at,updated_at";

fn server_from_row(row: &Row) -> Result<McpServer> {
    let timeout: i32 = row.get(4);
    Ok(McpServer {
        id: row.get(0),
        revision: to_u64(row.get(1))?,
        name: row.get(2),
        enabled: row.get(3),
        timeout_seconds: u32::try_from(timeout)
            .map_err(|_| AppError::Database("Invalid MCP timeout".into()))?,
        transport: from_json(row.get(5))?,
        created_at: row.get(6),
        updated_at: row.get(7),
    })
}

fn missing(id: &str) -> AppError {
    AppError::NotFound(format!("MCP 服务器「{id}」不存在"))
}

fn stale(id: &str) -> AppError {
    AppError::Conflict {
        code: "WORKBENCH_MCP_STALE".into(),
        message: format!("MCP 服务器「{id}」已被修改，请重新读取后再保存"),
        details: Value::Null,
    }
}

impl PostgresWorkbenchRepository {
    /// Every server, oldest first.
    pub fn mcp_servers(&self) -> Result<Vec<McpServer>> {
        let mut connection = self.database.connection()?;
        connection
            .query(
                &format!("SELECT {COLUMNS} FROM workbench_mcp_servers ORDER BY created_at,id"),
                &[],
            )?
            .iter()
            .map(server_from_row)
            .collect()
    }

    pub fn mcp_server(&self, id: &str) -> Result<McpServer> {
        let mut connection = self.database.connection()?;
        let row = connection
            .query_opt(
                &format!("SELECT {COLUMNS} FROM workbench_mcp_servers WHERE id=$1"),
                &[&id],
            )?
            .ok_or_else(|| missing(id))?;
        server_from_row(&row)
    }

    pub fn create_mcp_server(&self, id: &str, draft: &McpServerDraft) -> Result<McpServer> {
        validate_mcp_server_id(id)?;
        draft.validate()?;
        let mut connection = self.database.connection()?;
        let mut tx = connection.transaction()?;
        tx.batch_execute("LOCK TABLE workbench_mcp_servers IN SHARE ROW EXCLUSIVE MODE")?;
        let count: i64 = tx
            .query_opt("SELECT count(*) FROM workbench_mcp_servers", &[])?
            .map(|row| row.get(0))
            .unwrap_or(0);
        if count >= MAX_MCP_SERVERS as i64 {
            return Err(AppError::Config(format!(
                "最多定义 {MAX_MCP_SERVERS} 个 MCP 服务器"
            )));
        }
        let now = chrono::Utc::now().to_rfc3339();
        let row = tx
            .query_opt(
                &format!(
                    "INSERT INTO workbench_mcp_servers({COLUMNS}) VALUES($1,1,$2,$3,$4,$5,$6,$6)
                     ON CONFLICT(id) DO NOTHING RETURNING {COLUMNS}"
                ),
                &[
                    &id,
                    &draft.name,
                    &draft.enabled,
                    &(draft.timeout_seconds as i32),
                    &to_json(&draft.transport)?,
                    &now,
                ],
            )?
            .ok_or_else(|| AppError::Conflict {
                code: "WORKBENCH_MCP_EXISTS".into(),
                message: format!("MCP 服务器标识「{id}」已被使用"),
                details: Value::Null,
            })?;
        let server = server_from_row(&row)?;
        tx.commit()?;
        Ok(server)
    }

    /// Replaces a server's definition when `expected_revision` is current.
    pub fn save_mcp_server(
        &self,
        id: &str,
        expected_revision: u64,
        draft: &McpServerDraft,
    ) -> Result<McpServer> {
        draft.validate()?;
        let mut connection = self.database.connection()?;
        let row = connection.query_opt(
            &format!(
                "UPDATE workbench_mcp_servers
                 SET name=$3,enabled=$4,timeout_seconds=$5,transport=$6,revision=revision+1,updated_at=$7
                 WHERE id=$1 AND revision=$2 RETURNING {COLUMNS}"
            ),
            &[
                &id,
                &to_i64(expected_revision)?,
                &draft.name,
                &draft.enabled,
                &(draft.timeout_seconds as i32),
                &to_json(&draft.transport)?,
                &chrono::Utc::now().to_rfc3339(),
            ],
        )?;
        match row {
            Some(row) => server_from_row(&row),
            None => {
                self.mcp_server(id)?;
                Err(stale(id))
            }
        }
    }

    pub fn delete_mcp_server(&self, id: &str, expected_revision: u64) -> Result<()> {
        let mut connection = self.database.connection()?;
        let deleted = connection.execute(
            "DELETE FROM workbench_mcp_servers WHERE id=$1 AND revision=$2",
            &[&id, &to_i64(expected_revision)?],
        )?;
        if deleted == 0 {
            self.mcp_server(id)?;
            return Err(stale(id));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::stardust::mcp::{McpEnvRef, McpTransport};

    fn draft(name: &str) -> McpServerDraft {
        McpServerDraft {
            name: name.into(),
            enabled: true,
            timeout_seconds: 30,
            transport: McpTransport::Stdio {
                command: "node".into(),
                args: vec!["server.js".into()],
                cwd: None,
                env: vec![McpEnvRef {
                    name: "TOKEN".into(),
                    from: "ELAINA_TOKEN".into(),
                }],
            },
        }
    }

    #[test]
    fn servers_round_trip_with_revision_checks() {
        let repo = PostgresWorkbenchRepository::new_for_tests().unwrap();
        let created = repo.create_mcp_server("files", &draft("Files")).unwrap();
        assert_eq!((created.revision, created.name.as_str()), (1, "Files"));
        assert!(matches!(
            repo.create_mcp_server("files", &draft("Again")),
            Err(AppError::Conflict { code, .. }) if code == "WORKBENCH_MCP_EXISTS"
        ));
        assert!(repo.create_mcp_server("Bad Id", &draft("x")).is_err());
        let mut edited = draft("Files 2");
        edited.enabled = false;
        let saved = repo.save_mcp_server("files", 1, &edited).unwrap();
        assert_eq!((saved.revision, saved.enabled), (2, false));
        assert_eq!(saved.draft(), edited);
        assert!(matches!(
            repo.save_mcp_server("files", 1, &edited),
            Err(AppError::Conflict { code, .. }) if code == "WORKBENCH_MCP_STALE"
        ));
        assert!(matches!(
            repo.save_mcp_server("none", 1, &edited),
            Err(AppError::NotFound(_))
        ));
        repo.create_mcp_server("remote", &draft("Remote")).unwrap();
        assert_eq!(
            repo.mcp_servers().unwrap().iter().map(|s| s.id.as_str()).collect::<Vec<_>>(),
            ["files", "remote"]
        );
        assert!(repo.delete_mcp_server("files", 1).is_err());
        repo.delete_mcp_server("files", 2).unwrap();
        assert!(matches!(repo.mcp_server("files"), Err(AppError::NotFound(_))));
        let stored: String = repo
            .database
            .connection()
            .unwrap()
            .query_one("SELECT transport::text FROM workbench_mcp_servers WHERE id='remote'", &[])
            .unwrap()
            .get(0);
        assert!(stored.contains("ELAINA_TOKEN"), "the reference is stored");
    }
}
