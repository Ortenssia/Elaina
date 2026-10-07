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

use futures::future::{AbortHandle, Abortable};

mod deadline;
use deadline::{bounded_wait, operation_timeout};
use tokio_postgres::types::ToSql;
use tokio_postgres::{Client, Config, NoTls, Row};

use crate::{AppError, Result};

const CONNECTION_TIMEOUT: Duration = Duration::from_secs(5);
const PRODUCTION_POOL_SIZE: usize = 2;
const TEST_POOL_SIZE: usize = 4;

struct PgPoolInner {
    // An empty slot reserves capacity for a replacement after a broken connection.
    available: Mutex<Vec<Option<PgClient>>>,
    operation_timeout: Duration,
    config: Config,
    ready: Condvar,
    closing: AtomicBool,
}

#[derive(Clone)]
struct PgPool {
    inner: Arc<PgPoolInner>,
}

impl PgPool {
    /// A pool that opens every connection now, so a broken setup fails at startup.
    fn new(config: &Config, size: usize) -> Result<Self> {
        let mut clients = Vec::with_capacity(size);
        for _ in 0..size {
            clients.push(Some(start_client_driver(config.clone())?));
        }
        Self::with_slots(config, clients)
    }

    /// A pool whose connections open on first use, at most `size` of them.
    /// Tests use it, so each holds only the connections it needs.
    fn lazy(config: &Config, size: usize) -> Result<Self> {
        Self::with_slots(config, (0..size).map(|_| None).collect())
    }

    fn with_slots(config: &Config, slots: Vec<Option<PgClient>>) -> Result<Self> {
        Ok(Self {
            inner: Arc::new(PgPoolInner {
                available: Mutex::new(slots),
                operation_timeout: operation_timeout()?,
                config: config.clone(),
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
            if self.inner.closing.load(Ordering::Acquire) {
                return Err(AppError::Database("PostgreSQL pool is closed".into()));
            }
            if let Some(slot) = available.pop() {
                // Network work must never hold the pool mutex. Reserve the slot
                // even when reconnecting fails, so future checkouts can recover.
                drop(available);
                let client = match slot.filter(|client| !client.is_closed()) {
                    Some(client) => Ok(client),
                    None => start_client_driver(self.inner.config.clone()),
                };
                let client = match client {
                    Ok(client) => client,
                    Err(error) => {
                        if let Ok(mut available) = self.inner.available.lock() {
                            if !self.inner.closing.load(Ordering::Acquire) {
                                available.push(None);
                                self.inner.ready.notify_one();
                            }
                        }
                        return Err(error);
                    }
                };
                if self.inner.closing.load(Ordering::Acquire) {
                    return Err(AppError::Database("PostgreSQL pool is closed".into()));
                }
                return Ok(PgConnection {
                    client: Some(client),
                    reusable: AtomicBool::new(true),
                    pool: self.inner.clone(),
                });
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

struct PgClient {
    inner: Client,
    abort: AbortHandle,
}

impl PgClient {
    fn is_closed(&self) -> bool {
        self.inner.is_closed()
    }
}

impl Drop for PgClient {
    fn drop(&mut self) {
        self.abort.abort();
    }
}

fn start_client_driver(mut config: Config) -> Result<PgClient> {
    // User options remain last so deployments can deliberately tune these limits.
    let options = format!(
        "-c statement_timeout=30000 -c lock_timeout=5000 {}",
        config.get_options().unwrap_or("")
    );
    config.options(options);
    config.connect_timeout(CONNECTION_TIMEOUT);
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
            match runtime.block_on(async {
                tokio::time::timeout(CONNECTION_TIMEOUT, config.connect(NoTls)).await
            }) {
                Ok(Ok((client, connection))) => {
                    let (abort, registration) = AbortHandle::new_pair();
                    if sender
                        .send(Ok(PgClient {
                            inner: client,
                            abort,
                        }))
                        .is_ok()
                    {
                        let _ = runtime.block_on(Abortable::new(connection, registration));
                    }
                }
                Ok(Err(error)) => {
                    let _ = sender.send(Err(AppError::from(error)));
                }
                Err(_) => {
                    let _ = sender.send(Err(AppError::Database(
                        "PostgreSQL connection handshake timed out".into(),
                    )));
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

fn track_result<T>(
    reusable: &AtomicBool,
    result: std::result::Result<T, tokio_postgres::Error>,
) -> Result<T> {
    if let Err(error) = &result {
        // A backend termination can arrive before Client::is_closed() observes
        // driver shutdown. Never return that client to the pool in this window.
        let connection_failed = error.is_closed()
            || error.as_db_error().map_or(true, |error| {
                let code = error.code().code();
                code.starts_with("08") || matches!(code, "57P01" | "57P02" | "57P03")
            });
        if connection_failed {
            reusable.store(false, Ordering::Release);
        }
    }
    result.map_err(AppError::from)
}

pub trait PgExecutor {
    fn execute(&mut self, query: &str, params: &[&(dyn ToSql + Sync)]) -> Result<u64>;
}

pub struct PgConnection {
    client: Option<PgClient>,
    reusable: AtomicBool,
    pool: Arc<PgPoolInner>,
}

impl PgConnection {
    fn client(&self) -> &Client {
        &self
            .client
            .as_ref()
            .expect("PostgreSQL client checked out")
            .inner
    }

    fn wait<T>(
        &self,
        future: impl std::future::Future<Output = std::result::Result<T, tokio_postgres::Error>>,
    ) -> Result<T> {
        bounded_wait(
            self.pool.operation_timeout,
            &self.reusable,
            &self
                .client
                .as_ref()
                .expect("PostgreSQL client checked out")
                .abort,
            future,
        )
    }

    pub fn batch_execute(&mut self, query: &str) -> Result<()> {
        self.wait(self.client().batch_execute(query))
    }

    pub fn query(&mut self, query: &str, params: &[&(dyn ToSql + Sync)]) -> Result<Vec<Row>> {
        self.wait(self.client().query(query, params))
    }

    pub fn query_one(&mut self, query: &str, params: &[&(dyn ToSql + Sync)]) -> Result<Row> {
        self.wait(self.client().query_one(query, params))
    }

    pub fn query_opt(
        &mut self,
        query: &str,
        params: &[&(dyn ToSql + Sync)],
    ) -> Result<Option<Row>> {
        self.wait(self.client().query_opt(query, params))
    }

    pub fn transaction(&mut self) -> Result<PgTransaction<'_>> {
        let client = self.client.as_mut().expect("PostgreSQL client checked out");
        let inner = bounded_wait(
            self.pool.operation_timeout,
            &self.reusable,
            &client.abort,
            client.inner.transaction(),
        )?;
        Ok(PgTransaction {
            inner: Some(inner),
            reusable: &self.reusable,
            abort: &client.abort,
            timeout: self.pool.operation_timeout,
        })
    }
}

impl PgExecutor for PgConnection {
    fn execute(&mut self, query: &str, params: &[&(dyn ToSql + Sync)]) -> Result<u64> {
        self.wait(self.client().execute(query, params))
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
            if !self.pool.closing.load(Ordering::Acquire) {
                available.push(
                    (self.reusable.load(Ordering::Acquire) && !client.is_closed())
                        .then_some(client),
                );
                self.pool.ready.notify_one();
            }
        }
    }
}

pub struct PgTransaction<'a> {
    inner: Option<tokio_postgres::Transaction<'a>>,
    reusable: &'a AtomicBool,
    abort: &'a AbortHandle,
    timeout: Duration,
}

impl PgTransaction<'_> {
    fn transaction(&self) -> &tokio_postgres::Transaction<'_> {
        self.inner.as_ref().expect("PostgreSQL transaction active")
    }

    fn wait<T>(
        &self,
        future: impl std::future::Future<Output = std::result::Result<T, tokio_postgres::Error>>,
    ) -> Result<T> {
        bounded_wait(self.timeout, self.reusable, self.abort, future)
    }

    pub fn batch_execute(&mut self, query: &str) -> Result<()> {
        self.wait(self.transaction().batch_execute(query))
    }

    pub fn query(&mut self, query: &str, params: &[&(dyn ToSql + Sync)]) -> Result<Vec<Row>> {
        self.wait(self.transaction().query(query, params))
    }

    pub fn query_opt(
        &mut self,
        query: &str,
        params: &[&(dyn ToSql + Sync)],
    ) -> Result<Option<Row>> {
        self.wait(self.transaction().query_opt(query, params))
    }

    pub fn commit(mut self) -> Result<()> {
        let transaction = self.inner.take().expect("PostgreSQL transaction active");
        self.wait(transaction.commit())
    }
}

impl PgExecutor for PgTransaction<'_> {
    fn execute(&mut self, query: &str, params: &[&(dyn ToSql + Sync)]) -> Result<u64> {
        self.wait(self.transaction().execute(query, params))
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
        // A test database opens connections as it uses them: parallel test
        // threads would otherwise exhaust the server's connection slots.
        let pool = if schema.is_some() {
            PgPool::lazy(config, pool_size)?
        } else {
            PgPool::new(config, pool_size)?
        };
        let database = Self {
            pool,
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
        let jobs = conn.query_one("SELECT count(*) FILTER (WHERE NOT failed AND disposition=''), count(*) FILTER (WHERE failed AND disposition=''), count(*) FILTER (WHERE disposition='skipped') FROM memory_consolidation_jobs", &[])?;
        Ok(serde_json::json!({
            "memory_consolidation": {"pending": jobs.get::<_, i64>(0), "failed": jobs.get::<_, i64>(1), "skipped": jobs.get::<_, i64>(2)},
            "database": row.get::<_, String>(0),
            "user": row.get::<_, String>(1),
            "server_version": row.get::<_, String>(2),
            "migration_count": row.get::<_, i64>(3),
        }))
    }

    pub(super) fn migrate(&self) -> Result<()> {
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

        let mut transaction = conn.transaction()?;
        transaction.query(
            "SELECT pg_advisory_xact_lock(hashtext(current_schema()), 1700)",
            &[],
        )?;
        let migrations = [
            (
                "0001_postgresql_authority",
                include_str!("../../../migrations/postgres/0001_postgresql_authority.sql"),
            ),
            (
                "0002_memory_consolidation",
                include_str!("../../../migrations/postgres/0002_memory_consolidation.sql"),
            ),
            (
                "0003_memory_job_disposition",
                include_str!("../../../migrations/postgres/0003_memory_job_disposition.sql"),
            ),
            (
                "0004_workbench_chat",
                include_str!("../../../migrations/postgres/0004_workbench_chat.sql"),
            ),
            (
                "0005_workbench_assistants",
                include_str!("../../../migrations/postgres/0005_workbench_assistants.sql"),
            ),
            (
                "0006_workbench_resources",
                include_str!("../../../migrations/postgres/0006_workbench_resources.sql"),
            ),
            (
                "0007_workbench_blobs",
                include_str!("../../../migrations/postgres/0007_workbench_blobs.sql"),
            ),
            (
                "0008_workbench_drawing",
                include_str!("../../../migrations/postgres/0008_workbench_drawing.sql"),
            ),
            (
                "0009_workbench_topic_state",
                include_str!("../../../migrations/postgres/0009_workbench_topic_state.sql"),
            ),
            (
                "0010_workbench_message_tree",
                include_str!("../../../migrations/postgres/0010_workbench_message_tree.sql"),
            ),
            (
                "0011_workbench_message_search",
                include_str!("../../../migrations/postgres/0011_workbench_message_search.sql"),
            ),
            (
                "0012_workbench_message_usage",
                include_str!("../../../migrations/postgres/0012_workbench_message_usage.sql"),
            ),
            (
                "0013_workbench_tool_rows",
                include_str!("../../../migrations/postgres/0013_workbench_tool_rows.sql"),
            ),
            (
                "0014_workbench_mcp_servers",
                include_str!("../../../migrations/postgres/0014_workbench_mcp_servers.sql"),
            ),
            (
                "0015_workbench_tool_choice",
                include_str!("../../../migrations/postgres/0015_workbench_tool_choice.sql"),
            ),
            (
                "0016_workbench_hub",
                include_str!("../../../migrations/postgres/0016_workbench_hub.sql"),
            ),
            (
                "0017_workbench_hub_worker_plugins",
                include_str!("../../../migrations/postgres/0017_workbench_hub_worker_plugins.sql"),
            ),
            (
                "0018_workbench_chunk_embeddings",
                include_str!("../../../migrations/postgres/0018_workbench_chunk_embeddings.sql"),
            ),
            (
                "0019_workbench_chunk_embedding_bytes",
                include_str!("../../../migrations/postgres/0019_workbench_chunk_embedding_bytes.sql"),
            ),
        ];
        for (id, sql) in migrations {
            if transaction
                .query_opt("SELECT 1 FROM schema_migrations WHERE id=$1", &[&id])?
                .is_none()
            {
                transaction.batch_execute(sql)?;
                transaction.execute("INSERT INTO schema_migrations (id) VALUES ($1)", &[&id])?;
            }
        }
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
    fn terminated_connections_are_replaced_without_losing_pool_capacity() {
        let config = parse_config(&std::env::var("ELAINA_DATABASE_URL").unwrap()).unwrap();
        let mut pool = PgPool::new(&config, 1).unwrap();
        let admin = PgPool::new(&config, 1).unwrap();
        for _ in 0..3 {
            let mut connection = pool.get().unwrap();
            let pid: i32 = connection
                .query_one("SELECT pg_backend_pid()", &[])
                .unwrap()
                .get(0);
            admin
                .get()
                .unwrap()
                .query_one("SELECT pg_terminate_backend($1)", &[&pid])
                .unwrap();
            assert!(connection.query_one("SELECT 1", &[]).is_err());
            drop(connection);
            assert_eq!(pool.inner.available.lock().unwrap().len(), 1);
            pool.get().unwrap().query_one("SELECT 1", &[]).unwrap();
        }
        // A failed replacement must leave a slot that a later checkout can use.
        {
            let inner = Arc::get_mut(&mut pool.inner).unwrap();
            *inner.available.get_mut().unwrap() = vec![None];
            inner.config.port(1);
        }
        assert!(pool.get().is_err());
        assert_eq!(pool.inner.available.lock().unwrap().len(), 1);
        Arc::get_mut(&mut pool.inner).unwrap().config = config;
        pool.get().unwrap().query_one("SELECT 1", &[]).unwrap();
        pool.close();
        assert!(pool.get().is_err());
        admin.close();
    }

    #[test]
    fn lazy_pools_connect_on_first_use_and_reuse_up_to_their_size() {
        let config = parse_config(&std::env::var("ELAINA_DATABASE_URL").unwrap()).unwrap();
        let pool = PgPool::lazy(&config, 2).unwrap();
        let open = || pool.inner.available.lock().unwrap().iter().filter(|slot| slot.is_some()).count();
        assert_eq!(open(), 0, "a lazy pool connected before its first use");
        let pid = |connection: &mut PgConnection| -> i32 {
            connection.query_one("SELECT pg_backend_pid()", &[]).unwrap().get(0)
        };
        let first = pid(&mut pool.get().unwrap());
        assert_eq!(open(), 1);
        assert_eq!(pid(&mut pool.get().unwrap()), first, "a returned connection was not reused");
        let (mut one, mut two) = (pool.get().unwrap(), pool.get().unwrap());
        assert_ne!(pid(&mut one), pid(&mut two));
        drop((one, two));
        assert_eq!(open(), 2);
        pool.close();
    }

}
