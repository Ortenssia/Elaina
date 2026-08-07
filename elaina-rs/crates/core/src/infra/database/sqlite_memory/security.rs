use rusqlite::params;

use crate::infra::database::models::*;
use crate::infra::database::SecurityLedger;
use crate::interface::command::CommandKind;
use crate::Result;

impl SecurityLedger for super::SQLiteMemoryRepository {
    fn append_security_audit(
        &self,
        decision: &crate::interface::security::SecurityDecision,
        correlation_id: Option<&str>,
        causation_id: Option<&str>,
    ) -> Result<()> {
        let conn = self.lock_conn();
        let kind = serde_json::to_string(&decision.kind)?;
        let allowed_sources = serde_json::to_string(&decision.allowed_sources)?;
        conn.execute(
            "INSERT INTO security_audit_log (
                command_id, correlation_id, causation_id, source, target, kind,
                protected, allowed, reason, allowed_sources
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                &decision.command_id,
                correlation_id.unwrap_or(""),
                causation_id.unwrap_or(""),
                &decision.source,
                &decision.target,
                kind,
                if decision.protected { 1 } else { 0 },
                if decision.allowed { 1 } else { 0 },
                &decision.reason,
                allowed_sources,
            ],
        )?;
        Ok(())
    }

    fn get_security_audit_log(&self, limit: usize) -> Result<Vec<serde_json::Value>> {
        let conn = self.lock_conn();
        Ok(query_as_json(
            &conn,
            "SELECT id, timestamp, command_id, correlation_id, causation_id,
                    source, target, kind, protected, allowed, reason, allowed_sources
             FROM security_audit_log ORDER BY id DESC LIMIT ?1",
            params![limit as i64],
        )?)
    }

    fn get_security_grants(&self) -> Result<Vec<SecurityGrant>> {
        let conn = self.lock_conn();
        let mut stmt = conn.prepare(
            "SELECT id, source, target, kind, allowed, reason, scope_json, expires_at,
                    granted_by, created_at, updated_at
             FROM security_grants ORDER BY updated_at DESC, id DESC",
        )?;
        let rows = stmt.query_map([], row_to_security_grant)?;
        Ok(rows.filter_map(|row| row.ok()).collect())
    }

    fn get_security_grant(
        &self,
        source: &str,
        target: &str,
        kind: &CommandKind,
    ) -> Result<Option<SecurityGrant>> {
        Ok(self
            .get_security_grant_candidates(source, target, kind)?
            .into_iter()
            .next())
    }

    fn get_security_grant_candidates(
        &self,
        source: &str,
        target: &str,
        kind: &CommandKind,
    ) -> Result<Vec<SecurityGrant>> {
        let conn = self.lock_conn();
        let kind_json = command_kind_key(kind)?;
        let mut stmt = conn.prepare(
            "SELECT id, source, target, kind, allowed, reason, scope_json, expires_at,
                    granted_by, created_at, updated_at
             FROM security_grants
             WHERE source = ?1
               AND target = ?2
               AND allowed = 1
               AND (kind = '' OR kind = ?3)
               AND (expires_at IS NULL OR expires_at = '' OR datetime(expires_at) > datetime('now'))
             ORDER BY CASE WHEN kind = ?3 THEN 0 ELSE 1 END, updated_at DESC
             LIMIT 8",
        )?;
        let rows = stmt.query_map(params![source, target, kind_json], row_to_security_grant)?;
        Ok(rows.filter_map(|row| row.ok()).collect())
    }

    fn upsert_security_grant(
        &self,
        source: &str,
        target: &str,
        kind: Option<&CommandKind>,
        reason: &str,
        scope_json: &serde_json::Value,
        expires_at: Option<&str>,
        granted_by: &str,
    ) -> Result<SecurityGrant> {
        let conn = self.lock_conn();
        let kind_key = match kind {
            Some(kind) => command_kind_key(kind)?,
            None => String::new(),
        };
        let scope_json = serde_json::to_string(scope_json)?;
        let expires_at = expires_at.unwrap_or("");
        conn.execute(
            "INSERT INTO security_grants
             (source, target, kind, allowed, reason, scope_json, expires_at, granted_by, created_at, updated_at)
             VALUES (?1, ?2, ?3, 1, ?4, ?5, ?6, ?7, datetime('now'), datetime('now'))
             ON CONFLICT(source, target, kind) DO UPDATE SET
                allowed = 1,
                reason = excluded.reason,
                scope_json = excluded.scope_json,
                expires_at = excluded.expires_at,
                granted_by = excluded.granted_by,
                updated_at = datetime('now')",
            params![
                source, target, kind_key, reason, scope_json, expires_at, granted_by
            ],
        )?;
        get_security_grant_exact(&conn, source, target, &kind_key)
    }

    fn revoke_security_grant(
        &self,
        source: &str,
        target: &str,
        kind: Option<&CommandKind>,
    ) -> Result<()> {
        let conn = self.lock_conn();
        let kind_key = match kind {
            Some(kind) => command_kind_key(kind)?,
            None => String::new(),
        };
        conn.execute(
            "UPDATE security_grants
             SET allowed = 0, updated_at = datetime('now')
             WHERE source = ?1 AND target = ?2 AND kind = ?3",
            params![source, target, kind_key],
        )?;
        Ok(())
    }
}

fn command_kind_key(kind: &CommandKind) -> Result<String> {
    kind.validate_unambiguous()?;
    serde_json::to_string(kind).map_err(Into::into)
}

fn row_to_security_grant(row: &rusqlite::Row<'_>) -> rusqlite::Result<SecurityGrant> {
    let scope_text: String = row.get(6)?;
    let scope_json = serde_json::from_str(&scope_text).unwrap_or_else(|_| serde_json::json!({}));
    let expires_at: String = row.get(7)?;
    Ok(SecurityGrant {
        id: row.get(0)?,
        source: row.get(1)?,
        target: row.get(2)?,
        kind: row.get(3)?,
        allowed: row.get::<_, i64>(4)? != 0,
        reason: row.get(5)?,
        scope_json,
        expires_at: if expires_at.is_empty() {
            None
        } else {
            Some(expires_at)
        },
        granted_by: row.get(8)?,
        created_at: row.get(9)?,
        updated_at: row.get(10)?,
    })
}

fn get_security_grant_exact(
    conn: &rusqlite::Connection,
    source: &str,
    target: &str,
    kind: &str,
) -> Result<SecurityGrant> {
    let mut stmt = conn.prepare(
        "SELECT id, source, target, kind, allowed, reason, scope_json, expires_at,
                granted_by, created_at, updated_at
         FROM security_grants
         WHERE source = ?1 AND target = ?2 AND kind = ?3
         LIMIT 1",
    )?;
    let grant = stmt.query_row(params![source, target, kind], row_to_security_grant)?;
    Ok(grant)
}

pub(super) fn query_as_json(
    conn: &rusqlite::Connection,
    sql: &str,
    params: &[&dyn rusqlite::types::ToSql],
) -> rusqlite::Result<Vec<serde_json::Value>> {
    let mut stmt = conn.prepare(sql)?;
    let column_names: Vec<String> = stmt.column_names().iter().map(|c| c.to_string()).collect();
    let count = column_names.len();
    let rows = stmt.query_map(params, move |row| {
        let mut map = serde_json::Map::new();
        for i in 0..count {
            let val: serde_json::Value = match row.get_ref(i) {
                Ok(rusqlite::types::ValueRef::Null) => serde_json::Value::Null,
                Ok(rusqlite::types::ValueRef::Integer(v)) => serde_json::json!(v),
                Ok(rusqlite::types::ValueRef::Real(v)) => serde_json::json!(v),
                Ok(rusqlite::types::ValueRef::Text(v)) => {
                    serde_json::Value::String(String::from_utf8_lossy(v).to_string())
                }
                _ => serde_json::Value::Null,
            };
            map.insert(column_names[i].clone(), val);
        }
        Ok(serde_json::Value::Object(map))
    })?;
    Ok(rows.filter_map(|r| r.ok()).collect())
}
