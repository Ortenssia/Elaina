//! Restore untrusted archives into an empty, exclusively locked Workbench.
//! JSON rows are bounded and staged in PostgreSQL, blobs stream to verified
//! files. Pre-commit errors roll back rows and new files; an ambiguous commit
//! response preserves verified files for registry recovery on the next start.

use super::backup::{
    BackupManifest, BackupTable, TableManifest, BACKUP_FORMAT, BACKUP_TABLES, BACKUP_VERSION,
    MAX_ARCHIVE_BYTES, MAX_BLOB_BYTES, MAX_ENTRIES, MAX_MANIFEST_BYTES, MAX_ROW_BYTES,
    MAX_TABLE_BYTES, MAX_TABLE_ROWS, SKIPPED_TABLES,
};
use super::PostgresWorkbenchRepository;
use crate::infra::blob_store::valid_hash;
use crate::infra::database::postgres::{PgExecutor, PgTransaction};
use crate::{AppError, Result};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{BufRead, BufReader, Read};
use std::path::Path;
use zip::{CompressionMethod, ZipArchive};

pub(super) mod directory;

const STAGE_BATCH_BYTES: usize = 1024 * 1024;

fn invalid(message: impl std::fmt::Display) -> AppError {
    AppError::Config(format!("备份恢复已拒绝：{message}"))
}

pub(super) fn read_manifest(
    archive: &mut ZipArchive<File>,
    app_version: &str,
) -> Result<BackupManifest> {
    let entry = archive.by_name("manifest.json").map_err(invalid)?;
    let declared_size = entry.size();
    if declared_size > MAX_MANIFEST_BYTES {
        return Err(invalid("manifest 超过 8 MiB"));
    }
    let mut bytes = Vec::new();
    entry.take(MAX_MANIFEST_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_MANIFEST_BYTES {
        return Err(invalid("manifest 超过 8 MiB"));
    }
    if bytes.len() as u64 != declared_size {
        return Err(invalid("manifest 实际大小与 ZIP 记录不同"));
    }
    let manifest: BackupManifest = serde_json::from_slice(&bytes).map_err(invalid)?;
    if manifest.format != BACKUP_FORMAT || manifest.version != BACKUP_VERSION {
        return Err(invalid("不支持的归档格式或格式版本"));
    }
    if manifest.app_version != app_version {
        return Err(invalid("备份的应用版本与当前版本不同"));
    }
    chrono::DateTime::parse_from_rfc3339(&manifest.created_at).map_err(invalid)?;
    if manifest.skipped != SKIPPED_TABLES
        || manifest.tables.len() != BACKUP_TABLES.len()
        || manifest
            .tables
            .iter()
            .zip(BACKUP_TABLES)
            .any(|(stored, plan)| {
                stored.name != plan.name
                    || !valid_hash(&stored.sha256)
                    || stored.rows > MAX_TABLE_ROWS
            })
    {
        return Err(invalid("表清单与当前恢复计划不同，或超过每表 100 万行限制"));
    }
    if manifest.blobs.len() > MAX_ENTRIES - BACKUP_TABLES.len() - 1 {
        return Err(invalid("blob 数量超过 50000"));
    }
    let mut hashes = HashSet::new();
    if manifest.blobs.iter().any(|blob| {
        !valid_hash(&blob.hash) || blob.byte_len > MAX_BLOB_BYTES || !hashes.insert(&blob.hash)
    }) {
        return Err(invalid("blob 标识重复、无效，或超过 8 GiB"));
    }
    Ok(manifest)
}

pub(super) fn validate_entries(
    archive: &mut ZipArchive<File>,
    manifest: &BackupManifest,
) -> Result<()> {
    let mut expected: HashMap<String, (u64, Option<u64>)> = HashMap::new();
    expected.insert("manifest.json".into(), (MAX_MANIFEST_BYTES, None));
    for table in BACKUP_TABLES {
        expected.insert(
            format!("tables/{}.jsonl", table.name),
            (MAX_TABLE_BYTES, None),
        );
    }
    for blob in &manifest.blobs {
        expected.insert(
            format!("blobs/{}", blob.hash),
            (MAX_BLOB_BYTES, Some(blob.byte_len)),
        );
    }
    if archive.len() != expected.len() {
        return Err(invalid("归档条目数量与 manifest 不同"));
    }
    let mut total = 0u64;
    for index in 0..archive.len() {
        let entry = archive.by_index(index).map_err(invalid)?;
        let Some((maximum, exact)) = expected.remove(entry.name()) else {
            return Err(invalid("归档含重复条目或未登记的路径"));
        };
        if entry.is_dir()
            || entry.name_raw() != entry.name().as_bytes()
            || entry
                .unix_mode()
                .is_some_and(|mode| mode & 0o170000 != 0 && mode & 0o170000 != 0o100000)
            || !matches!(
                entry.compression(),
                CompressionMethod::Stored | CompressionMethod::Deflated
            )
            || entry.size() > maximum
            || exact.is_some_and(|size| size != entry.size())
        {
            return Err(invalid("归档条目类型或大小无效"));
        }
        total = total
            .checked_add(entry.size())
            .ok_or_else(|| invalid("归档大小溢出"))?;
        if total > MAX_ARCHIVE_BYTES {
            return Err(invalid("解压内容超过 32 GiB"));
        }
    }
    Ok(())
}

impl PostgresWorkbenchRepository {
    /// Accepts only this app/schema's exact archive format, and never merges
    /// existing rows. Locks include derived tables, which must also be empty.
    pub fn restore_backup(&self, path: &Path, app_version: &str) -> Result<BackupManifest> {
        let mut file = File::open(path)?;
        directory::validate(&mut file)?;
        let mut archive = ZipArchive::new(file).map_err(invalid)?;
        if archive.len() > MAX_ENTRIES {
            return Err(invalid("归档条目数量超过限制"));
        }
        let manifest = read_manifest(&mut archive, app_version)?;
        validate_entries(&mut archive, &manifest)?;
        let mut connection = self.database.connection()?;
        let mut tx = connection.transaction()?;
        tx.batch_execute("LOCK TABLE schema_migrations IN SHARE MODE")?;
        let migrations: Vec<String> = tx
            .query("SELECT id FROM schema_migrations ORDER BY id", &[])?
            .iter()
            .map(|row| row.get(0))
            .collect();
        if migrations != manifest.migrations {
            return Err(invalid("数据库迁移版本与备份不同"));
        }
        let tables: Vec<&str> = BACKUP_TABLES
            .iter()
            .map(|table| table.name)
            .chain(SKIPPED_TABLES)
            .collect();
        tx.batch_execute(&format!(
            "LOCK TABLE {} IN ACCESS EXCLUSIVE MODE",
            tables.join(",")
        ))?;
        for table in &tables {
            if tx
                .query_opt(&format!("SELECT 1 FROM {table} LIMIT 1"), &[])?
                .is_some()
            {
                return Err(invalid("Workbench 非空；请先使用空数据库恢复"));
            }
        }
        tx.batch_execute("CREATE TEMP TABLE workbench_restore_rows (ordinal bigserial PRIMARY KEY, payload jsonb NOT NULL) ON COMMIT DROP;
            CREATE TEMP TABLE workbench_restore_deferred (table_name text NOT NULL, payload jsonb NOT NULL) ON COMMIT DROP")?;
        for (plan, table) in BACKUP_TABLES.iter().zip(&manifest.tables) {
            restore_table(&mut tx, &mut archive, plan, table)?;
        }
        for plan in BACKUP_TABLES
            .iter()
            .filter(|plan| !plan.fill_after.is_empty())
        {
            let assignments = plan
                .fill_after
                .iter()
                .map(|column| format!("{column}=r.{column}"))
                .collect::<Vec<_>>()
                .join(",");
            tx.execute(&format!("UPDATE {name} t SET {assignments}
                FROM workbench_restore_deferred s, LATERAL json_populate_record(NULL::{name}, s.payload::json) r
                WHERE s.table_name=$1 AND t.id=r.id", name=plan.name), &[&plan.name])?;
        }
        let registered = tx.query(
            "SELECT hash, byte_len FROM workbench_blobs ORDER BY hash",
            &[],
        )?;
        let mut expected: HashMap<&str, u64> = manifest
            .blobs
            .iter()
            .map(|blob| (blob.hash.as_str(), blob.byte_len))
            .collect();
        for row in registered {
            let hash: String = row.get(0);
            let size: i64 = row.get(1);
            if size < 0 || expected.remove(hash.as_str()) != Some(size as u64) {
                return Err(invalid("blob 文件与数据库登记不同"));
            }
        }
        if !expected.is_empty() {
            return Err(invalid("blob 文件缺少数据库登记"));
        }
        let mut restored = Vec::with_capacity(manifest.blobs.len());
        for blob in &manifest.blobs {
            let mut entry = archive
                .by_name(&format!("blobs/{}", blob.hash))
                .map_err(invalid)?;
            restored.push(
                self.blobs
                    .restore_file(&blob.hash, blob.byte_len, &mut entry)?,
            );
        }
        // A lost COMMIT response is ambiguous: preserve verified files so a
        // committed registry never loses its content. Startup recovery removes
        // unregistered files if the transaction actually rolled back.
        let commit = tx.commit();
        for file in restored {
            file.keep();
        }
        commit?;
        Ok(manifest)
    }
}

fn stage_batch(tx: &mut PgTransaction<'_>, batch: &mut Vec<Value>) -> Result<()> {
    if !batch.is_empty() {
        let rows = Value::Array(std::mem::take(batch));
        tx.execute("INSERT INTO workbench_restore_rows(payload) SELECT value FROM jsonb_array_elements($1::jsonb)", &[&rows])?;
    }
    Ok(())
}

fn restore_table(
    tx: &mut PgTransaction<'_>,
    archive: &mut ZipArchive<File>,
    plan: &BackupTable,
    manifest: &TableManifest,
) -> Result<()> {
    tx.batch_execute("TRUNCATE workbench_restore_rows RESTART IDENTITY")?;
    let columns: HashSet<String> = tx.query("SELECT column_name FROM information_schema.columns WHERE table_schema=current_schema() AND table_name=$1", &[&plan.name])?
        .iter().map(|row| row.get(0)).collect();
    let entry = archive
        .by_name(&format!("tables/{}.jsonl", plan.name))
        .map_err(invalid)?;
    let declared_size = entry.size();
    let mut reader = BufReader::new(entry);
    let mut hasher = Sha256::new();
    let (mut rows, mut size, mut batch_bytes) = (0u64, 0u64, 0usize);
    let mut batch = Vec::new();
    loop {
        let mut line = Vec::new();
        reader
            .by_ref()
            .take(MAX_ROW_BYTES + 1)
            .read_until(b'\n', &mut line)?;
        if line.is_empty() {
            break;
        }
        size += line.len() as u64;
        if line.len() as u64 > MAX_ROW_BYTES
            || size > MAX_TABLE_BYTES
            || size > declared_size
            || rows >= manifest.rows
            || line.last() != Some(&b'\n')
        {
            return Err(invalid(format!(
                "{} 行数、行大小或 JSONL 格式无效",
                plan.name
            )));
        }
        hasher.update(&line);
        let value: Value = serde_json::from_slice(&line).map_err(invalid)?;
        let object = value.as_object().ok_or_else(|| invalid("表记录不是对象"))?;
        if object.len() != columns.len() || object.keys().any(|key| !columns.contains(key)) {
            return Err(invalid(format!("{} 的字段与当前数据库不同", plan.name)));
        }
        batch_bytes += line.len();
        batch.push(value);
        rows += 1;
        if batch_bytes >= STAGE_BATCH_BYTES || batch.len() >= 128 {
            stage_batch(tx, &mut batch)?;
            batch_bytes = 0;
        }
    }
    stage_batch(tx, &mut batch)?;
    if size != declared_size {
        return Err(invalid(format!("{} 实际大小与 ZIP 记录不同", plan.name)));
    }
    if rows != manifest.rows || format!("{:x}", hasher.finalize()) != manifest.sha256 {
        return Err(invalid(format!("{} 的行数或 SHA-256 不符", plan.name)));
    }
    let mut blank = serde_json::Map::new();
    for column in plan.fill_after {
        blank.insert((*column).into(), Value::Null);
    }
    let blank = Value::Object(blank);
    if !plan.fill_after.is_empty() {
        tx.execute("INSERT INTO workbench_restore_deferred(table_name,payload) SELECT $1,payload FROM workbench_restore_rows", &[&plan.name])?;
    }
    let inserted = if let Some(parent) = plan.parents_first {
        // Unique IDs make a root-reachable parent graph a tree: disconnected
        // cycles and absent parents cannot enter this recursive result.
        tx.batch_execute(&format!("CREATE UNIQUE INDEX workbench_restore_ids ON workbench_restore_rows ((payload->>'id'));
            CREATE INDEX workbench_restore_parents ON workbench_restore_rows ((payload->>'{parent}'))"))?;
        let count = tx.execute(&format!("WITH RECURSIVE ordered AS (
            SELECT ordinal,payload,0 AS depth FROM workbench_restore_rows WHERE payload->>'{parent}' IS NULL
            UNION ALL SELECT s.ordinal,s.payload,p.depth+1 FROM workbench_restore_rows s JOIN ordered p ON s.payload->>'{parent}'=p.payload->>'id')
            INSERT INTO {name} SELECT r.* FROM ordered s, LATERAL json_populate_record(NULL::{name}, (s.payload || $1::jsonb)::json) r ORDER BY s.depth,s.ordinal", name=plan.name), &[&blank])?;
        tx.batch_execute("DROP INDEX workbench_restore_ids; DROP INDEX workbench_restore_parents")?;
        count
    } else {
        tx.execute(&format!("INSERT INTO {name} SELECT r.* FROM workbench_restore_rows s,
            LATERAL json_populate_record(NULL::{name}, (s.payload || $1::jsonb)::json) r ORDER BY s.ordinal", name=plan.name), &[&blank])?
    };
    if inserted != rows {
        return Err(invalid(format!("{} 存在循环或缺失父记录", plan.name)));
    }
    Ok(())
}
