//! Native PostgreSQL connection owner and schema migrations.
//!
//! Socket drivers run on dedicated Tokio runtimes. Repository traits remain
//! synchronous, but waiting for a response no longer creates a nested runtime
//! when a repository is called from application async code. A bounded client
//! pool keeps unrelated repository calls separate.

use std::str::FromStr;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use futures::executor::block_on;
use tokio_postgres::types::ToSql;
use tokio_postgres::{Client, Config, NoTls, Row};

use crate::{AppError, Result};

const CONNECTION_TIMEOUT: Duration = Duration::from_secs(5);
const PRODUCTION_POOL_SIZE: usize = 2;
const TEST_POOL_SIZE: usize = 4;

struct PgPoolInner {
    available: Mutex<Vec<Client>>,
    ready: Condvar,
    closing: AtomicBool,
}

#[derive(Clone)]
struct PgPool {
    inner: Arc<PgPoolInner>,
}

impl PgPool {
    fn new(config: &Config, size: usize) -> Result<Self> {
        let mut clients = Vec::with_capacity(size);
        for _ in 0..size {
            clients.push(start_client_driver(config.clone())?);
        }
        Ok(Self {
            inner: Arc::new(PgPoolInner {
                available: Mutex::new(clients),
                ready: Condvar::new(),
                closing: AtomicBool::new(false),
            }),
        })
    }

    fn get(&self) -> Result<PgConnection> {
        let deadline = Instant::now() + CONNECTION_TIMEOUT;
        let mut available = self
            .inner
            .available
            .lock()
            .map_err(|_| AppError::Database("PostgreSQL pool lock poisoned".into()))?;
        loop {
            if let Some(client) = available.pop() {
                return Ok(PgConnection {
                    client: Some(client),
                    pool: self.inner.clone(),
                });
            }
            if self.inner.closing.load(Ordering::Acquire) {
                return Err(AppError::Database("PostgreSQL pool is closed".into()));
            }
            let now = Instant::now();
            if now >= deadline {
                return Err(AppError::Database(
                    "PostgreSQL pool timed out waiting for a connection".into(),
                ));
            }
            let (guard, timeout) = self
                .inner
                .ready
                .wait_timeout(available, deadline - now)
                .map_err(|_| AppError::Database("PostgreSQL pool lock poisoned".into()))?;
            available = guard;
            if timeout.timed_out() && available.is_empty() {
                return Err(AppError::Database(
                    "PostgreSQL pool timed out waiting for a connection".into(),
                ));
            }
        }
    }

    fn close(&self) {
        self.inner.closing.store(true, Ordering::Release);
        if let Ok(mut available) = self.inner.available.lock() {
            available.clear();
        }
        self.inner.ready.notify_all();
    }
}

fn start_client_driver(config: Config) -> Result<Client> {
    let (sender, receiver) = std::sync::mpsc::sync_channel(1);
    std::thread::Builder::new()
        .name("elaina-postgres-driver".into())
        .spawn(move || {
            let runtime = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(runtime) => runtime,
                Err(error) => {
                    let _ = sender.send(Err(AppError::Database(format!(
                        "failed to create PostgreSQL driver runtime: {error}"
                    ))));
                    return;
                }
            };
            match runtime.block_on(config.connect(NoTls)) {
                Ok((client, connection)) => {
                    if sender.send(Ok(client)).is_ok() {
                        let _ = runtime.block_on(connection);
                    }
                }
                Err(error) => {
                    let _ = sender.send(Err(AppError::from(error)));
                }
            }
        })
        .map_err(|error| {
            AppError::Database(format!("failed to start PostgreSQL driver thread: {error}"))
        })?;
    receiver.recv_timeout(CONNECTION_TIMEOUT).map_err(|error| {
        AppError::Database(format!("PostgreSQL connection startup failed: {error}"))
    })?
}

pub trait PgExecutor {
    fn execute(&mut self, query: &str, params: &[&(dyn ToSql + Sync)]) -> Result<u64>;
}

pub struct PgConnection {
    client: Option<Client>,
    pool: Arc<PgPoolInner>,
}

impl PgConnection {
    fn client(&self) -> &Client {
        self.client.as_ref().expect("PostgreSQL client checked out")
    }

    fn client_mut(&mut self) -> &mut Client {
        self.client.as_mut().expect("PostgreSQL client checked out")
    }

    pub fn batch_execute(&mut self, query: &str) -> Result<()> {
        Ok(block_on(self.client().batch_execute(query))?)
    }

    pub fn query(&mut self, query: &str, params: &[&(dyn ToSql + Sync)]) -> Result<Vec<Row>> {
        Ok(block_on(self.client().query(query, params))?)
    }

    pub fn query_one(&mut self, query: &str, params: &[&(dyn ToSql + Sync)]) -> Result<Row> {
        Ok(block_on(self.client().query_one(query, params))?)
    }

    pub fn query_opt(
        &mut self,
        query: &str,
        params: &[&(dyn ToSql + Sync)],
    ) -> Result<Option<Row>> {
        Ok(block_on(self.client().query_opt(query, params))?)
    }

    pub fn transaction(&mut self) -> Result<PgTransaction<'_>> {
        Ok(PgTransaction {
            inner: Some(block_on(self.client_mut().transaction())?),
        })
    }
}

impl PgExecutor for PgConnection {
    fn execute(&mut self, query: &str, params: &[&(dyn ToSql + Sync)]) -> Result<u64> {
        Ok(block_on(self.client().execute(query, params))?)
    }
}

impl Drop for PgConnection {
    fn drop(&mut self) {
        let Some(client) = self.client.take() else {
            return;
        };
        if self.pool.closing.load(Ordering::Acquire) {
            drop(client);
            return;
        }
        if let Ok(mut available) = self.pool.available.lock() {
            available.push(client);
            self.pool.ready.notify_one();
        }
    }
}

pub struct PgTransaction<'a> {
    inner: Option<tokio_postgres::Transaction<'a>>,
}

impl PgTransaction<'_> {
    fn transaction(&self) -> &tokio_postgres::Transaction<'_> {
        self.inner.as_ref().expect("PostgreSQL transaction active")
    }

    pub fn batch_execute(&mut self, query: &str) -> Result<()> {
        Ok(block_on(self.transaction().batch_execute(query))?)
    }

    pub fn query(&mut self, query: &str, params: &[&(dyn ToSql + Sync)]) -> Result<Vec<Row>> {
        Ok(block_on(self.transaction().query(query, params))?)
    }

    pub fn query_opt(
        &mut self,
        query: &str,
        params: &[&(dyn ToSql + Sync)],
    ) -> Result<Option<Row>> {
        Ok(block_on(self.transaction().query_opt(query, params))?)
    }

    pub fn commit(mut self) -> Result<()> {
        let transaction = self.inner.take().expect("PostgreSQL transaction active");
        Ok(block_on(transaction.commit())?)
    }
}

impl PgExecutor for PgTransaction<'_> {
    fn execute(&mut self, query: &str, params: &[&(dyn ToSql + Sync)]) -> Result<u64> {
        Ok(block_on(self.transaction().execute(query, params))?)
    }
}

pub struct PostgresDatabase {
    pool: PgPool,
    ephemeral_schema: Option<String>,
}

impl PostgresDatabase {
    pub fn from_env() -> Result<Self> {
        let url = std::env::var("ELAINA_DATABASE_URL").map_err(|_| {
            AppError::Config(
                "ELAINA_DATABASE_URL is required; install native PostgreSQL and configure .env"
                    .to_string(),
            )
        })?;
        Self::connect(&url)
    }

    pub fn connect(url: &str) -> Result<Self> {
        let config = parse_config(url)?;
        Self::from_config(&config, PRODUCTION_POOL_SIZE, None)
    }

    /// Create an isolated, automatically removed schema. Repository tests and
    /// acceptance probes never share production rows or one another's data.
    pub fn isolated_from_env() -> Result<Self> {
        static NEXT_SCHEMA: AtomicU64 = AtomicU64::new(1);

        let url = std::env::var("ELAINA_DATABASE_URL").map_err(|_| {
            AppError::Config(
                "ELAINA_DATABASE_URL is required for PostgreSQL repository tests".to_string(),
            )
        })?;
        let mut config = parse_config(&url)?;
        let schema = format!(
            "elaina_test_{}_{}",
            std::process::id(),
            NEXT_SCHEMA.fetch_add(1, Ordering::Relaxed)
        );

        let admin_pool = PgPool::new(&config, 1)?;
        admin_pool
            .get()?
            .batch_execute(&format!("CREATE SCHEMA \"{schema}\""))?;
        admin_pool.close();

        config.options(&format!("-c search_path={schema},public"));
        match Self::from_config(&config, TEST_POOL_SIZE, Some(schema.clone())) {
            Ok(database) => Ok(database),
            Err(error) => {
                let cleanup_config = parse_config(&url)?;
                if let Ok(cleanup_pool) = PgPool::new(&cleanup_config, 1) {
                    if let Ok(mut connection) = cleanup_pool.get() {
                        let _ = connection
                            .batch_execute(&format!("DROP SCHEMA IF EXISTS \"{schema}\" CASCADE"));
                    }
                    cleanup_pool.close();
                }
                Err(error)
            }
        }
    }

    fn from_config(config: &Config, pool_size: usize, schema: Option<String>) -> Result<Self> {
        let database = Self {
            pool: PgPool::new(config, pool_size)?,
            ephemeral_schema: schema,
        };
        database.migrate()?;
        Ok(database)
    }

    pub fn connection(&self) -> Result<PgConnection> {
        self.pool.get()
    }

    pub fn health_snapshot(&self) -> Result<serde_json::Value> {
        let mut conn = self.connection()?;
        let row = conn.query_one(
            "SELECT current_database(), current_user, current_setting('server_version'), \
                    (SELECT count(*)::bigint FROM schema_migrations)",
            &[],
        )?;
        Ok(serde_json::json!({
            "database": row.get::<_, String>(0),
            "user": row.get::<_, String>(1),
            "server_version": row.get::<_, String>(2),
            "migration_count": row.get::<_, i64>(3),
        }))
    }

    fn migrate(&self) -> Result<()> {
        let mut conn = self.connection()?;
        conn.batch_execute(
            "CREATE OR REPLACE FUNCTION elaina_utc_now() RETURNS TEXT
             LANGUAGE SQL VOLATILE AS $$
               SELECT to_char(clock_timestamp() AT TIME ZONE 'UTC',
                              'YYYY-MM-DD\"T\"HH24:MI:SS.MS\"Z\"')
             $$;
             CREATE TABLE IF NOT EXISTS schema_migrations (
                id TEXT PRIMARY KEY,
                applied_at TEXT NOT NULL DEFAULT elaina_utc_now()
             )",
        )?;

        if conn
            .query_opt(
                "SELECT 1 FROM schema_migrations WHERE id = $1",
                &[&"0001_postgresql_authority"],
            )?
            .is_some()
        {
            return Ok(());
        }

        let mut transaction = conn.transaction()?;
        transaction.batch_execute(include_str!(
            "../../../migrations/postgres/0001_postgresql_authority.sql"
        ))?;
        transaction.execute(
            "INSERT INTO schema_migrations (id) VALUES ($1)",
            &[&"0001_postgresql_authority"],
        )?;
        transaction.commit()?;
        Ok(())
    }

    fn drop_ephemeral_schema(&self) {
        let Some(schema) = self.ephemeral_schema.as_deref() else {
            return;
        };
        if let Ok(mut conn) = self.connection() {
            let _ = conn.batch_execute(&format!("DROP SCHEMA IF EXISTS \"{schema}\" CASCADE"));
        }
    }
}

impl Drop for PostgresDatabase {
    fn drop(&mut self) {
        self.drop_ephemeral_schema();
        self.pool.close();
    }
}

fn parse_config(url: &str) -> Result<Config> {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return Err(AppError::Config(
            "ELAINA_DATABASE_URL must not be blank".to_string(),
        ));
    }
    Config::from_str(trimmed)
        .map_err(|error| AppError::Config(format!("invalid ELAINA_DATABASE_URL: {error}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blank_url_is_rejected_before_network_access() {
        match PostgresDatabase::connect("  ") {
            Err(AppError::Config(message)) => assert!(message.contains("must not be blank")),
            _ => panic!("blank URL must fail as configuration"),
        }
    }

    #[test]
    fn production_pool_keeps_the_idle_connection_budget_small() {
        assert_eq!(PRODUCTION_POOL_SIZE, 2);
    }

    #[tokio::test]
    async fn repository_connection_is_safe_inside_a_tokio_runtime() {
        let database = PostgresDatabase::isolated_from_env().expect("isolated database");
        assert_eq!(database.health_snapshot().unwrap()["migration_count"], 1);
    }
}
