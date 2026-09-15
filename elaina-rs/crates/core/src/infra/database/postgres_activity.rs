//! PostgreSQL Activity event store.

use std::sync::Arc;

use crate::infra::database::postgres::{PgExecutor, PostgresDatabase};
use crate::interface::activity_store::*;
use crate::Result;

pub struct PostgresActivityRepository {
    database: Arc<PostgresDatabase>,
}

impl PostgresActivityRepository {
    pub fn new(database: Arc<PostgresDatabase>) -> Self {
        Self { database }
    }

    #[cfg(test)]
    pub fn new_for_tests() -> Result<Self> {
        Ok(Self::new(Arc::new(PostgresDatabase::isolated_from_env()?)))
    }
}

impl ActivityStore for PostgresActivityRepository {
    fn create_instance(&self, value: &ActivityInstanceRecord) -> Result<()> {
        let state = json(&value.state_payload_json)?;
        self.database.connection()?.execute(
            "INSERT INTO activity_instances
             (id,lifecycle_state,cartridge_id,ruleset_version,state_schema_version,
              state_payload_json,state_content_hash,main_branch_id,created_at,updated_at)
             VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)",
            &[
                &value.id,
                &value.lifecycle_state,
                &value.cartridge_id,
                &value.ruleset_version,
                &value.state_schema_version,
                &state,
                &value.state_content_hash,
                &value.main_branch_id,
                &value.created_at,
                &value.updated_at,
            ],
        )?;
        Ok(())
    }

    fn get_instance(&self, id: &str) -> Result<Option<ActivityInstanceRecord>> {
        let mut conn = self.database.connection()?;
        Ok(conn
            .query_opt(
                "SELECT id,lifecycle_state,cartridge_id,ruleset_version,state_schema_version,
                    state_payload_json,state_content_hash,main_branch_id,created_at,updated_at
             FROM activity_instances WHERE id=$1",
                &[&id],
            )?
            .map(instance_from_row))
    }

    fn update_instance_lifecycle(&self, id: &str, state: &str) -> Result<()> {
        self.database.connection()?.execute(
            "UPDATE activity_instances SET lifecycle_state=$1,updated_at=$2 WHERE id=$3",
            &[&state, &chrono::Utc::now().to_rfc3339(), &id],
        )?;
        Ok(())
    }

    fn update_instance_state(
        &self,
        id: &str,
        state_payload_json: &str,
        content_hash: &str,
    ) -> Result<()> {
        let state = json(state_payload_json)?;
        self.database.connection()?.execute("UPDATE activity_instances SET state_payload_json=$1,state_content_hash=$2,updated_at=$3 WHERE id=$4", &[&state,&content_hash,&chrono::Utc::now().to_rfc3339(),&id])?;
        Ok(())
    }

    fn create_branch(&self, value: &BranchRecord) -> Result<()> {
        insert_branch(&mut self.database.connection()?, value)
    }
    fn get_branch(&self, id: &str) -> Result<Option<BranchRecord>> {
        let mut c = self.database.connection()?;
        Ok(c.query_opt(&branch_select("WHERE id=$1"), &[&id])?
            .map(branch_from_row))
    }
    fn get_instance_branches(&self, id: &str) -> Result<Vec<BranchRecord>> {
        let mut c = self.database.connection()?;
        Ok(c.query(
            &branch_select("WHERE instance_id=$1 ORDER BY created_at_logical_time"),
            &[&id],
        )?
        .into_iter()
        .map(branch_from_row)
        .collect())
    }
    fn get_main_branch(&self, id: &str) -> Result<Option<BranchRecord>> {
        let mut c = self.database.connection()?;
        Ok(c.query_opt(&branch_select("WHERE instance_id=$1 AND parent_branch_id IS NULL ORDER BY created_at_logical_time LIMIT 1"),&[&id])?.map(branch_from_row))
    }
    fn delete_branch(&self, id: &str) -> Result<()> {
        self.database
            .connection()?
            .execute("DELETE FROM activity_branches WHERE id=$1", &[&id])?;
        Ok(())
    }

    fn append_event(&self, value: &EventRecord) -> Result<()> {
        insert_event(&mut self.database.connection()?, value)
    }
    fn get_event(&self, id: &str) -> Result<Option<EventRecord>> {
        let mut c = self.database.connection()?;
        Ok(c.query_opt(&event_select("WHERE id=$1"), &[&id])?
            .map(event_from_row))
    }
    fn get_branch_events(&self, id: &str, from: i64, limit: i64) -> Result<Vec<EventRecord>> {
        let mut c = self.database.connection()?;
        Ok(c.query(
            &event_select("WHERE branch_id=$1 AND sequence >= $2 ORDER BY sequence LIMIT $3"),
            &[&id, &from, &limit],
        )?
        .into_iter()
        .map(event_from_row)
        .collect())
    }
    fn get_event_by_action_id(&self, instance: &str, action: &str) -> Result<Option<EventRecord>> {
        let mut c = self.database.connection()?;
        Ok(c.query_opt(
            &event_select("WHERE instance_id=$1 AND action_id=$2 LIMIT 1"),
            &[&instance, &action],
        )?
        .map(event_from_row))
    }
    fn get_branch_event_count(&self, id: &str) -> Result<i64> {
        Ok(self
            .database
            .connection()?
            .query_one(
                "SELECT count(*)::bigint FROM activity_events WHERE branch_id=$1",
                &[&id],
            )?
            .get(0))
    }
    fn get_last_event(&self, id: &str) -> Result<Option<EventRecord>> {
        let mut c = self.database.connection()?;
        Ok(c.query_opt(
            &event_select("WHERE branch_id=$1 ORDER BY sequence DESC LIMIT 1"),
            &[&id],
        )?
        .map(event_from_row))
    }

    fn create_checkpoint(&self, value: &CheckpointRecord) -> Result<()> {
        insert_checkpoint(&mut self.database.connection()?, value)
    }
    fn get_latest_checkpoint(&self, id: &str) -> Result<Option<CheckpointRecord>> {
        let mut c = self.database.connection()?;
        Ok(c.query_opt(
            &checkpoint_select("WHERE branch_id=$1 ORDER BY sequence DESC LIMIT 1"),
            &[&id],
        )?
        .map(checkpoint_from_row))
    }

    fn create_play_session(&self, value: &PlaySessionRecord) -> Result<()> {
        self.database.connection()?.execute("INSERT INTO activity_play_sessions(id,instance_id,participant_id,started_at,ended_at) VALUES($1,$2,$3,$4,$5)",&[&value.id,&value.instance_id,&value.participant_id,&value.started_at,&value.ended_at])?;
        Ok(())
    }
    fn end_play_session(&self, id: &str, ended: &str) -> Result<()> {
        self.database.connection()?.execute(
            "UPDATE activity_play_sessions SET ended_at=$1 WHERE id=$2",
            &[&ended, &id],
        )?;
        Ok(())
    }

    fn create_effect_record(&self, value: &EffectRecord) -> Result<()> {
        insert_effect(&mut self.database.connection()?, value)
    }
    fn update_effect_status(
        &self,
        id: &str,
        status: &str,
        result: Option<&str>,
        error: Option<&str>,
    ) -> Result<()> {
        let result = result.map(json).transpose()?;
        self.database.connection()?.execute("UPDATE activity_effect_records SET status=$1,result_json=$2,error_text=$3,updated_at=$4 WHERE id=$5",&[&status,&result,&error,&chrono::Utc::now().to_rfc3339(),&id])?;
        Ok(())
    }
    fn get_pending_effects(&self, id: &str) -> Result<Vec<EffectRecord>> {
        let mut c = self.database.connection()?;
        Ok(c.query(
            &effect_select("WHERE instance_id=$1 AND status='pending' ORDER BY created_at"),
            &[&id],
        )?
        .into_iter()
        .map(effect_from_row)
        .collect())
    }

    fn append_audit_entry(&self, value: &AuditRecord) -> Result<()> {
        insert_audit(&mut self.database.connection()?, value)
    }
    fn get_audit_entries(&self, id: &str) -> Result<Vec<AuditRecord>> {
        let mut c = self.database.connection()?;
        Ok(c.query(
            &audit_select("WHERE instance_id=$1 ORDER BY created_at"),
            &[&id],
        )?
        .into_iter()
        .map(audit_from_row)
        .collect())
    }

    fn transactional_append_event(
        &self,
        event: &EventRecord,
        branch: &BranchUpdate,
        effects: &[EffectRecord],
        state: &str,
    ) -> Result<()> {
        let mut c = self.database.connection()?;
        let mut tx = c.transaction()?;
        insert_event(&mut tx, event)?;
        update_branch(&mut tx, branch, false)?;
        let state = json(state)?;
        tx.execute("UPDATE activity_instances SET state_payload_json=$1,state_content_hash=$2,updated_at=$3 WHERE id=$4",&[&state,&branch.state_hash,&event.committed_at,&event.instance_id])?;
        for effect in effects {
            insert_effect(&mut tx, effect)?;
        }
        tx.commit()?;
        Ok(())
    }

    fn transactional_god_mutation(
        &self,
        event: &EventRecord,
        branch: &BranchUpdate,
        audit: &AuditRecord,
        state: &str,
    ) -> Result<()> {
        let mut c = self.database.connection()?;
        let mut tx = c.transaction()?;
        insert_event(&mut tx, event)?;
        update_branch(&mut tx, branch, true)?;
        let state = json(state)?;
        tx.execute("UPDATE activity_instances SET state_payload_json=$1,state_content_hash=$2,updated_at=$3 WHERE id=$4",&[&state,&branch.state_hash,&event.committed_at,&event.instance_id])?;
        insert_audit(&mut tx, audit)?;
        tx.commit()?;
        Ok(())
    }

    fn verify_event_chain(&self, id: &str, from: i64) -> Result<Vec<String>> {
        let mut c = self.database.connection()?;
        let mut previous: Option<String> = if from > 0 {
            c.query_opt("SELECT canonical_payload_hash FROM activity_events WHERE branch_id=$1 AND sequence<$2 ORDER BY sequence DESC LIMIT 1",&[&id,&from])?.map(|r|r.get(0))
        } else {
            None
        };
        let rows=c.query("SELECT id,sequence,previous_event_hash,canonical_payload_hash FROM activity_events WHERE branch_id=$1 AND sequence >= $2 ORDER BY sequence",&[&id,&from])?;
        let mut faults = Vec::new();
        for row in rows {
            let event_id: String = row.get(0);
            let sequence: i64 = row.get(1);
            let actual: Option<String> = row.get(2);
            let current: String = row.get(3);
            match (&previous, &actual) {
                (Some(expected), Some(value)) if expected != value => faults.push(format!(
                    "seq {sequence} ({event_id}): expected prev_hash {expected}, got {value}"
                )),
                (Some(expected), None) => faults.push(format!(
                    "seq {sequence} ({event_id}): expected prev_hash {expected}, got None"
                )),
                (None, Some(_)) => faults.push(format!(
                    "seq {sequence} ({event_id}): first event has unexpected prev_hash"
                )),
                _ => {}
            }
            previous = Some(current);
        }
        Ok(faults)
    }

    fn verify_checkpoint_integrity(&self, id: &str) -> Result<Vec<String>> {
        let mut c = self.database.connection()?;
        let rows=c.query("SELECT id,sequence,state_hash,event_hash FROM activity_checkpoints WHERE branch_id=$1 ORDER BY sequence",&[&id])?;
        let mut faults = Vec::new();
        for row in rows {
            let checkpoint: String = row.get(0);
            let sequence: i64 = row.get(1);
            let state: String = row.get(2);
            let event: String = row.get(3);
            let state_ok: i64 = c.query_one("SELECT count(*)::bigint FROM activity_events WHERE branch_id=$1 AND sequence=$2 AND resulting_state_hash=$3",&[&id,&sequence,&state])?.get(0);
            if state_ok == 0 {
                faults.push(format!("checkpoint {checkpoint} (seq {sequence}): no event with matching state_hash {state}"));
            }
            if sequence >= 0 {
                let event_ok:i64=c.query_one("SELECT count(*)::bigint FROM activity_events WHERE branch_id=$1 AND sequence=$2 AND canonical_payload_hash=$3",&[&id,&sequence,&event])?.get(0);
                if event_ok == 0 {
                    faults.push(format!("checkpoint {checkpoint} (seq {sequence}): event_hash {event} does not match any event id"));
                }
            }
        }
        Ok(faults)
    }
}

fn json(value: &str) -> Result<serde_json::Value> {
    Ok(serde_json::from_str(value)?)
}
fn json_string(value: serde_json::Value) -> String {
    serde_json::to_string(&value).unwrap_or_else(|_| "{}".into())
}
fn insert_branch<C: PgExecutor>(c: &mut C, v: &BranchRecord) -> Result<()> {
    c.execute("INSERT INTO activity_branches(id,instance_id,parent_branch_id,fork_sequence,is_god_modified,event_count,last_event_hash,last_state_hash,created_at_logical_time,created_at) VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)",&[&v.id,&v.instance_id,&v.parent_branch_id,&v.fork_sequence,&v.is_god_modified,&v.event_count,&v.last_event_hash,&v.last_state_hash,&v.created_at_logical_time,&v.created_at])?;
    Ok(())
}
fn insert_event<C: PgExecutor>(c: &mut C, v: &EventRecord) -> Result<()> {
    let j = json(&v.event_json)?;
    c.execute("INSERT INTO activity_events(id,instance_id,branch_id,sequence,previous_event_hash,resulting_state_hash,canonical_payload_hash,action_id,actor,visibility,logical_time,event_json,committed_at) VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13)",&[&v.id,&v.instance_id,&v.branch_id,&v.sequence,&v.previous_event_hash,&v.resulting_state_hash,&v.canonical_payload_hash,&v.action_id,&v.actor,&v.visibility,&v.logical_time,&j,&v.committed_at])?;
    Ok(())
}
fn insert_checkpoint<C: PgExecutor>(c: &mut C, v: &CheckpointRecord) -> Result<()> {
    let j = json(&v.state_snapshot_json)?;
    c.execute("INSERT INTO activity_checkpoints(id,instance_id,branch_id,sequence,state_hash,event_hash,logical_time,state_snapshot_json,created_at) VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9)",&[&v.id,&v.instance_id,&v.branch_id,&v.sequence,&v.state_hash,&v.event_hash,&v.logical_time,&j,&v.created_at])?;
    Ok(())
}
fn insert_effect<C: PgExecutor>(c: &mut C, v: &EffectRecord) -> Result<()> {
    let payload = json(&v.payload_json)?;
    let result = v.result_json.as_deref().map(json).transpose()?;
    c.execute("INSERT INTO activity_effect_records(id,instance_id,event_id,capability,payload_json,status,result_json,error_text,correlation_id,created_at,updated_at) VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11)",&[&v.id,&v.instance_id,&v.event_id,&v.capability,&payload,&v.status,&result,&v.error_text,&v.correlation_id,&v.created_at,&v.updated_at])?;
    Ok(())
}
fn insert_audit<C: PgExecutor>(c: &mut C, v: &AuditRecord) -> Result<()> {
    let j = json(&v.audit_json)?;
    c.execute("INSERT INTO activity_audit(id,instance_id,branch_id,event_id,kind,description,audit_json,created_at) VALUES($1,$2,$3,$4,$5,$6,$7,$8)",&[&v.id,&v.instance_id,&v.branch_id,&v.event_id,&v.kind,&v.description,&j,&v.created_at])?;
    Ok(())
}
fn update_branch<C: PgExecutor>(c: &mut C, v: &BranchUpdate, god: bool) -> Result<()> {
    c.execute("UPDATE activity_branches SET event_count=$1,last_event_hash=$2,last_state_hash=$3,is_god_modified=is_god_modified OR $4 WHERE id=$5",&[&v.event_count,&v.event_hash,&v.state_hash,&god,&v.branch_id])?;
    Ok(())
}
fn branch_select(s: &str) -> String {
    format!("SELECT id,instance_id,parent_branch_id,fork_sequence,is_god_modified,event_count,last_event_hash,last_state_hash,created_at_logical_time,created_at FROM activity_branches {s}")
}
fn event_select(s: &str) -> String {
    format!("SELECT id,instance_id,branch_id,sequence,previous_event_hash,resulting_state_hash,canonical_payload_hash,action_id,actor,visibility,logical_time,event_json,committed_at FROM activity_events {s}")
}
fn checkpoint_select(s: &str) -> String {
    format!("SELECT id,instance_id,branch_id,sequence,state_hash,event_hash,logical_time,state_snapshot_json,created_at FROM activity_checkpoints {s}")
}
fn effect_select(s: &str) -> String {
    format!("SELECT id,instance_id,event_id,capability,payload_json,status,result_json,error_text,correlation_id,created_at,updated_at FROM activity_effect_records {s}")
}
fn audit_select(s: &str) -> String {
    format!("SELECT id,instance_id,branch_id,event_id,kind,description,audit_json,created_at FROM activity_audit {s}")
}
fn instance_from_row(r: tokio_postgres::Row) -> ActivityInstanceRecord {
    ActivityInstanceRecord {
        id: r.get(0),
        lifecycle_state: r.get(1),
        cartridge_id: r.get(2),
        ruleset_version: r.get(3),
        state_schema_version: r.get(4),
        state_payload_json: json_string(r.get(5)),
        state_content_hash: r.get(6),
        main_branch_id: r.get(7),
        created_at: r.get(8),
        updated_at: r.get(9),
    }
}
fn branch_from_row(r: tokio_postgres::Row) -> BranchRecord {
    BranchRecord {
        id: r.get(0),
        instance_id: r.get(1),
        parent_branch_id: r.get(2),
        fork_sequence: r.get(3),
        is_god_modified: r.get(4),
        event_count: r.get(5),
        last_event_hash: r.get(6),
        last_state_hash: r.get(7),
        created_at_logical_time: r.get(8),
        created_at: r.get(9),
    }
}
fn event_from_row(r: tokio_postgres::Row) -> EventRecord {
    EventRecord {
        id: r.get(0),
        instance_id: r.get(1),
        branch_id: r.get(2),
        sequence: r.get(3),
        previous_event_hash: r.get(4),
        resulting_state_hash: r.get(5),
        canonical_payload_hash: r.get(6),
        action_id: r.get(7),
        actor: r.get(8),
        visibility: r.get(9),
        logical_time: r.get(10),
        event_json: json_string(r.get(11)),
        committed_at: r.get(12),
    }
}
fn checkpoint_from_row(r: tokio_postgres::Row) -> CheckpointRecord {
    CheckpointRecord {
        id: r.get(0),
        instance_id: r.get(1),
        branch_id: r.get(2),
        sequence: r.get(3),
        state_hash: r.get(4),
        event_hash: r.get(5),
        logical_time: r.get(6),
        state_snapshot_json: json_string(r.get(7)),
        created_at: r.get(8),
    }
}
fn effect_from_row(r: tokio_postgres::Row) -> EffectRecord {
    EffectRecord {
        id: r.get(0),
        instance_id: r.get(1),
        event_id: r.get(2),
        capability: r.get(3),
        payload_json: json_string(r.get(4)),
        status: r.get(5),
        result_json: r.get::<_, Option<serde_json::Value>>(6).map(json_string),
        error_text: r.get(7),
        correlation_id: r.get(8),
        created_at: r.get(9),
        updated_at: r.get(10),
    }
}
fn audit_from_row(r: tokio_postgres::Row) -> AuditRecord {
    AuditRecord {
        id: r.get(0),
        instance_id: r.get(1),
        branch_id: r.get(2),
        event_id: r.get(3),
        kind: r.get(4),
        description: r.get(5),
        audit_json: json_string(r.get(6)),
        created_at: r.get(7),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn instance() -> ActivityInstanceRecord {
        ActivityInstanceRecord {
            id: "instance_1".into(),
            lifecycle_state: "active".into(),
            cartridge_id: "cartridge.test".into(),
            ruleset_version: "1".into(),
            state_schema_version: "1".into(),
            state_payload_json: r#"{"turn":0}"#.into(),
            state_content_hash: "state_0".into(),
            main_branch_id: "branch_main".into(),
            created_at: "2026-08-09T12:00:00.000Z".into(),
            updated_at: "2026-08-09T12:00:00.000Z".into(),
        }
    }

    fn branch() -> BranchRecord {
        BranchRecord {
            id: "branch_main".into(),
            instance_id: "instance_1".into(),
            parent_branch_id: None,
            fork_sequence: None,
            is_god_modified: false,
            event_count: 0,
            last_event_hash: None,
            last_state_hash: None,
            created_at_logical_time: 0,
            created_at: "2026-08-09T12:00:00.000Z".into(),
        }
    }

    fn event(id: &str, sequence: i64, previous: Option<&str>, payload_hash: &str) -> EventRecord {
        EventRecord {
            id: id.into(),
            instance_id: "instance_1".into(),
            branch_id: "branch_main".into(),
            sequence,
            previous_event_hash: previous.map(str::to_string),
            resulting_state_hash: format!("state_{sequence}"),
            canonical_payload_hash: payload_hash.into(),
            action_id: format!("action_{sequence}"),
            actor: "user".into(),
            visibility: "public".into(),
            logical_time: sequence,
            event_json: format!(r#"{{"sequence":{sequence}}}"#),
            committed_at: "2026-08-09T12:00:01.000Z".into(),
        }
    }

    #[test]
    fn transactional_event_round_trip_preserves_chain_state_and_effect() {
        let store = PostgresActivityRepository::new_for_tests().unwrap();
        store.create_instance(&instance()).unwrap();
        store.create_branch(&branch()).unwrap();
        let event = event("event_1", 0, None, "payload_1");
        let effect = EffectRecord {
            id: "effect_1".into(),
            instance_id: "instance_1".into(),
            event_id: "event_1".into(),
            capability: "capability.test".into(),
            payload_json: r#"{"value":1}"#.into(),
            status: "pending".into(),
            result_json: None,
            error_text: None,
            correlation_id: Some("turn_1".into()),
            created_at: "2026-08-09T12:00:01.000Z".into(),
            updated_at: "2026-08-09T12:00:01.000Z".into(),
        };
        store
            .transactional_append_event(
                &event,
                &BranchUpdate {
                    branch_id: "branch_main".into(),
                    event_hash: "payload_1".into(),
                    state_hash: "state_0".into(),
                    event_count: 1,
                },
                &[effect],
                r#"{"turn":1}"#,
            )
            .unwrap();

        assert_eq!(store.get_branch_event_count("branch_main").unwrap(), 1);
        assert_eq!(store.get_pending_effects("instance_1").unwrap().len(), 1);
        assert_eq!(
            store
                .get_instance("instance_1")
                .unwrap()
                .unwrap()
                .state_payload_json,
            r#"{"turn":1}"#
        );
        assert!(store
            .verify_event_chain("branch_main", 0)
            .unwrap()
            .is_empty());

        store
            .create_checkpoint(&CheckpointRecord {
                id: "checkpoint_1".into(),
                instance_id: "instance_1".into(),
                branch_id: "branch_main".into(),
                sequence: 0,
                state_hash: "state_0".into(),
                event_hash: "payload_1".into(),
                logical_time: 0,
                state_snapshot_json: r#"{"turn":1}"#.into(),
                created_at: "2026-08-09T12:00:02.000Z".into(),
            })
            .unwrap();
        assert!(store
            .verify_checkpoint_integrity("branch_main")
            .unwrap()
            .is_empty());
    }

    #[test]
    fn god_mutation_is_atomic_and_marks_branch() {
        let store = PostgresActivityRepository::new_for_tests().unwrap();
        store.create_instance(&instance()).unwrap();
        store.create_branch(&branch()).unwrap();
        let event = event("event_god", 0, None, "payload_god");
        let audit = AuditRecord {
            id: "audit_1".into(),
            instance_id: "instance_1".into(),
            branch_id: "branch_main".into(),
            event_id: Some("event_god".into()),
            kind: "god_mutation".into(),
            description: "test".into(),
            audit_json: r#"{"approved":true}"#.into(),
            created_at: "2026-08-09T12:00:02.000Z".into(),
        };
        store
            .transactional_god_mutation(
                &event,
                &BranchUpdate {
                    branch_id: "branch_main".into(),
                    event_hash: "payload_god".into(),
                    state_hash: "state_0".into(),
                    event_count: 1,
                },
                &audit,
                r#"{"turn":1}"#,
            )
            .unwrap();

        assert!(
            store
                .get_branch("branch_main")
                .unwrap()
                .unwrap()
                .is_god_modified
        );
        assert_eq!(store.get_audit_entries("instance_1").unwrap().len(), 1);
    }
}
