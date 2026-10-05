//! PostgreSQL persistence for the Stardust Workbench. `chat` stores topics and
//! messages; `assistants` stores the chat workspace catalog; `resources`
//! stores files, notes and knowledge bases. Every mutation runs in one
//! transaction together with its revision bump.

pub mod assistants;
pub mod chat;
pub mod import;
pub mod resources;

use std::sync::Arc;

use serde::{de::DeserializeOwned, Serialize};
use serde_json::Value;

use crate::infra::database::postgres::PostgresDatabase;
use crate::{AppError, Result};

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

    /// Runs SQL against a test schema, for example to simulate unwritable
    /// storage. Only available in tests.
    #[cfg(test)]
    pub fn execute_for_tests(&self, sql: &str) -> Result<()> {
        self.database.connection()?.batch_execute(sql)
    }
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
