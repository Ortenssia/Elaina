//! PostgreSQL persistence for the Stardust Workbench. `chat` stores topics and
//! messages; `assistants` stores the chat workspace catalog; `resources`
//! stores files, notes and knowledge bases; `drawing` stores drawing presets
//! and jobs; `blobs` registers the files of the shared blob store, which this
//! repository owns; `mcp` stores MCP server definitions; `hub` stores Coding
//! Hub tasks, runs, transcripts and the inbox; `hub_workers` stores the hub's
//! worker plugin state. Every mutation runs in one transaction together with its
//! revision bump.

pub mod agent_import;
pub mod assistants;
pub mod backup;
#[cfg(test)]
mod backup_tests;
pub mod blobs;
pub mod chat;
pub mod drawing;
pub mod hub;
pub mod hub_workers;
pub mod import;
pub mod knowledge_index;
pub mod mcp;
pub mod resources;
pub mod restore;
#[cfg(test)]
mod restore_tests;

use std::path::Path;
use std::sync::Arc;

use serde::{de::DeserializeOwned, Serialize};
use serde_json::Value;

use crate::infra::blob_store::BlobStore;
use crate::infra::database::postgres::PostgresDatabase;
use crate::{AppError, Result};

pub struct PostgresWorkbenchRepository {
    database: Arc<PostgresDatabase>,
    blobs: BlobStore,
}

impl PostgresWorkbenchRepository {
    pub fn new(database: Arc<PostgresDatabase>, blobs: BlobStore) -> Self {
        Self { database, blobs }
    }

    /// The repository for a runtime root; blobs live in
    /// `Data/Runtime/Stardust/blobs/`.
    pub fn open(database: Arc<PostgresDatabase>, project_root: &Path) -> Result<Self> {
        Ok(Self::new(
            database,
            BlobStore::open(
                project_root
                    .join("Data")
                    .join("Runtime")
                    .join("Stardust")
                    .join("blobs"),
            )?,
        ))
    }

    /// An isolated schema and a temporary blob directory, both removed on drop.
    #[cfg(test)]
    pub fn new_for_tests() -> Result<Self> {
        Ok(Self::new(
            Arc::new(PostgresDatabase::isolated_from_env()?),
            BlobStore::ephemeral()?,
        ))
    }

    #[cfg(test)]
    pub fn blob_root_for_tests(&self) -> &Path {
        self.blobs.root()
    }

    /// Runs SQL against a test schema, for example to simulate unwritable
    /// storage. Only available in tests.
    #[cfg(test)]
    pub fn execute_for_tests(&self, sql: &str) -> Result<()> {
        self.database.connection()?.batch_execute(sql)
    }
}

/// A literal `LIKE` operand: the wildcards `%` and `_` and the escape `\` are escaped.
fn escape_like(term: &str) -> String {
    let mut escaped = String::with_capacity(term.len());
    for character in term.chars() {
        if matches!(character, '\\' | '%' | '_') {
            escaped.push('\\');
        }
        escaped.push(character);
    }
    escaped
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
