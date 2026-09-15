//! Agent cross-session key-value memory store (V7 Agent Runtime).
//!
//! A small PostgreSQL namespace — separate from the character `MemoryRepo`
//! — backing `capability.agent_memory`. Entries are scoped per agent profile
//! and namespace so different agents (and different topical groups) never
//! collide. Values are opaque UTF-8 strings; the agent owns their meaning.
//!
//! It deliberately does not join the `MemoryRepo` trait: agent working memory
//! and Elaina's character memory are distinct concerns with no shared state.

use std::sync::Arc;

use super::postgres::{PgExecutor, PostgresDatabase};
use crate::Result;

/// A stored memory entry as returned by search / list operations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentMemoryEntry {
    pub key: String,
    pub value: String,
    pub updated_at: String,
}

/// PostgreSQL-backed agent key-value memory.
pub struct AgentMemoryStore {
    database: Arc<PostgresDatabase>,
}

impl AgentMemoryStore {
    pub fn new(database: Arc<PostgresDatabase>) -> Self {
        Self { database }
    }

    #[cfg(test)]
    pub fn new_for_tests() -> Result<Self> {
        Ok(Self::new(Arc::new(PostgresDatabase::isolated_from_env()?)))
    }

    /// Insert or update a value, bumping `access_count`/`updated_at` on update.
    pub fn set(&self, profile_id: &str, namespace: &str, key: &str, value: &str) -> Result<()> {
        let mut conn = self.database.connection()?;
        conn.execute(
            "INSERT INTO agent_memory (profile_id, namespace, key, value, updated_at)
             VALUES ($1, $2, $3, $4, elaina_utc_now())
             ON CONFLICT(profile_id, namespace, key)
             DO UPDATE SET value = excluded.value,
                           updated_at = elaina_utc_now(),
                           access_count = agent_memory.access_count + 1",
            &[&profile_id, &namespace, &key, &value],
        )?;
        Ok(())
    }

    /// Fetch a value, incrementing its `access_count`. Returns `None` when the
    /// key is absent.
    pub fn get(&self, profile_id: &str, namespace: &str, key: &str) -> Result<Option<String>> {
        let mut conn = self.database.connection()?;
        conn.execute(
            "UPDATE agent_memory SET access_count = access_count + 1
             WHERE profile_id = $1 AND namespace = $2 AND key = $3",
            &[&profile_id, &namespace, &key],
        )?;
        let value = conn.query_opt(
            "SELECT value FROM agent_memory
                 WHERE profile_id = $1 AND namespace = $2 AND key = $3",
            &[&profile_id, &namespace, &key],
        )?;
        Ok(value.map(|row| row.get::<_, String>(0)))
    }

    /// Delete a key. Returns `true` when a row was removed.
    pub fn delete(&self, profile_id: &str, namespace: &str, key: &str) -> Result<bool> {
        let mut conn = self.database.connection()?;
        let affected = conn.execute(
            "DELETE FROM agent_memory
             WHERE profile_id = $1 AND namespace = $2 AND key = $3",
            &[&profile_id, &namespace, &key],
        )?;
        Ok(affected > 0)
    }

    /// Substring search over keys and values within a namespace, newest first.
    pub fn search(
        &self,
        profile_id: &str,
        namespace: &str,
        query: &str,
        limit: usize,
    ) -> Result<Vec<AgentMemoryEntry>> {
        let mut conn = self.database.connection()?;
        let like = format!("%{query}%");
        let rows = conn.query(
            "SELECT key, value, updated_at FROM agent_memory
             WHERE profile_id = $1 AND namespace = $2 AND (key ILIKE $3 OR value ILIKE $3)
             ORDER BY updated_at DESC LIMIT $4",
            &[&profile_id, &namespace, &like, &(limit as i64)],
        )?;
        Ok(rows
            .into_iter()
            .map(|row| AgentMemoryEntry {
                key: row.get(0),
                value: row.get(1),
                updated_at: row.get(2),
            })
            .collect())
    }

    /// List entries in a namespace, newest first.
    pub fn list_keys(
        &self,
        profile_id: &str,
        namespace: &str,
        limit: usize,
    ) -> Result<Vec<AgentMemoryEntry>> {
        let mut conn = self.database.connection()?;
        let rows = conn.query(
            "SELECT key, value, updated_at FROM agent_memory
             WHERE profile_id = $1 AND namespace = $2
             ORDER BY updated_at DESC LIMIT $3",
            &[&profile_id, &namespace, &(limit as i64)],
        )?;
        Ok(rows
            .into_iter()
            .map(|row| AgentMemoryEntry {
                key: row.get(0),
                value: row.get(1),
                updated_at: row.get(2),
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const P: &str = "agent.elaina.default";
    const NS: &str = "default";

    #[test]
    fn set_then_get_roundtrips() {
        let store = AgentMemoryStore::new_for_tests().unwrap();
        store.set(P, NS, "city", "Kyoto").unwrap();
        assert_eq!(store.get(P, NS, "city").unwrap(), Some("Kyoto".to_string()));
    }

    #[test]
    fn get_missing_returns_none() {
        let store = AgentMemoryStore::new_for_tests().unwrap();
        assert_eq!(store.get(P, NS, "absent").unwrap(), None);
    }

    #[test]
    fn set_overwrites_existing_key() {
        let store = AgentMemoryStore::new_for_tests().unwrap();
        store.set(P, NS, "mood", "calm").unwrap();
        store.set(P, NS, "mood", "curious").unwrap();
        assert_eq!(
            store.get(P, NS, "mood").unwrap(),
            Some("curious".to_string())
        );
        // Overwrite must not create a duplicate row.
        assert_eq!(store.list_keys(P, NS, 10).unwrap().len(), 1);
    }

    #[test]
    fn delete_removes_key() {
        let store = AgentMemoryStore::new_for_tests().unwrap();
        store.set(P, NS, "temp", "x").unwrap();
        assert!(store.delete(P, NS, "temp").unwrap());
        assert!(!store.delete(P, NS, "temp").unwrap());
        assert_eq!(store.get(P, NS, "temp").unwrap(), None);
    }

    #[test]
    fn search_matches_key_or_value() {
        let store = AgentMemoryStore::new_for_tests().unwrap();
        store.set(P, NS, "fav_food", "ramen").unwrap();
        store.set(P, NS, "fav_drink", "tea").unwrap();
        let by_key = store.search(P, NS, "fav_", 10).unwrap();
        assert_eq!(by_key.len(), 2);
        let by_value = store.search(P, NS, "ramen", 10).unwrap();
        assert_eq!(by_value.len(), 1);
        assert_eq!(by_value[0].key, "fav_food");
    }

    #[test]
    fn namespaces_and_profiles_are_isolated() {
        let store = AgentMemoryStore::new_for_tests().unwrap();
        store.set(P, "a", "k", "1").unwrap();
        store.set(P, "b", "k", "2").unwrap();
        store.set("other", "a", "k", "3").unwrap();
        assert_eq!(store.get(P, "a", "k").unwrap(), Some("1".to_string()));
        assert_eq!(store.get(P, "b", "k").unwrap(), Some("2".to_string()));
        assert_eq!(store.get("other", "a", "k").unwrap(), Some("3".to_string()));
        assert_eq!(store.list_keys(P, "a", 10).unwrap().len(), 1);
    }

    #[test]
    fn list_keys_respects_limit() {
        let store = AgentMemoryStore::new_for_tests().unwrap();
        for i in 0..5 {
            store.set(P, NS, &format!("k{i}"), "v").unwrap();
        }
        assert_eq!(store.list_keys(P, NS, 3).unwrap().len(), 3);
    }
}
