use rusqlite::params;

use crate::infra::database::TaskLedger;
use crate::domain::task::{ActionPlan, TaskRecord};
use crate::Result;

impl TaskLedger for super::SQLiteMemoryRepository {
    fn upsert_task_record(&self, task: &TaskRecord) -> Result<()> {
        let conn = self.lock_conn();
        let payload = serde_json::to_string(task)?;
        let status = serde_json::to_value(&task.status)?
            .as_str()
            .unwrap_or("pending")
            .to_string();
        conn.execute(
            "INSERT INTO task_records (id, status, priority, payload_json, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(id) DO UPDATE SET
                status = excluded.status,
                priority = excluded.priority,
                payload_json = excluded.payload_json,
                updated_at = excluded.updated_at",
            params![
                task.id,
                status,
                task.priority,
                payload,
                task.created_at.to_rfc3339(),
                task.updated_at.to_rfc3339()
            ],
        )?;
        Ok(())
    }

    fn list_task_records(&self) -> Result<Vec<TaskRecord>> {
        let conn = self.lock_conn();
        let mut stmt = conn.prepare(
            "SELECT payload_json FROM task_records ORDER BY priority DESC, created_at ASC",
        )?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
        Ok(rows
            .filter_map(|row| row.ok())
            .filter_map(|payload| serde_json::from_str::<TaskRecord>(&payload).ok())
            .collect())
    }

    fn get_task_record(&self, id: &str) -> Result<Option<TaskRecord>> {
        let conn = self.lock_conn();
        let mut stmt = conn.prepare("SELECT payload_json FROM task_records WHERE id = ?1")?;
        let res = stmt.query_row(params![id], |row| row.get::<_, String>(0));
        match res {
            Ok(payload) => Ok(serde_json::from_str::<TaskRecord>(&payload).ok()),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    fn upsert_action_plan(&self, plan: &ActionPlan) -> Result<()> {
        let conn = self.lock_conn();
        let payload = serde_json::to_string(plan)?;
        let status = serde_json::to_value(&plan.status)?
            .as_str()
            .unwrap_or("planned")
            .to_string();
        conn.execute(
            "INSERT INTO action_plans (id, task_id, status, payload_json, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(id) DO UPDATE SET
                task_id = excluded.task_id,
                status = excluded.status,
                payload_json = excluded.payload_json,
                updated_at = excluded.updated_at",
            params![
                plan.id,
                plan.task_id,
                status,
                payload,
                plan.created_at.to_rfc3339(),
                plan.updated_at.to_rfc3339()
            ],
        )?;
        Ok(())
    }

    fn list_action_plans(&self) -> Result<Vec<ActionPlan>> {
        let conn = self.lock_conn();
        let mut stmt =
            conn.prepare("SELECT payload_json FROM action_plans ORDER BY created_at ASC")?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
        Ok(rows
            .filter_map(|row| row.ok())
            .filter_map(|payload| serde_json::from_str::<ActionPlan>(&payload).ok())
            .collect())
    }

    fn get_action_plan(&self, id: &str) -> Result<Option<ActionPlan>> {
        let conn = self.lock_conn();
        let mut stmt = conn.prepare("SELECT payload_json FROM action_plans WHERE id = ?1")?;
        let res = stmt.query_row(params![id], |row| row.get::<_, String>(0));
        match res {
            Ok(payload) => Ok(serde_json::from_str::<ActionPlan>(&payload).ok()),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

}
