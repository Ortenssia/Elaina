//! Workbench backup archives (Workbench roadmap 0.8, D6): every Workbench
//! table except derived vectors, as `row_to_json` lines, and the registered
//! blob files, in one zip with a manifest. The backup plan lists the tables
//! in restore order with the rule each needs; a test checks it against the
//! catalog, so a migration that adds a table or foreign key must extend it.

use super::PostgresWorkbenchRepository;
use crate::{AppError, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::{BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

pub const BACKUP_FORMAT: &str = "elaina-workbench-backup";
pub const BACKUP_VERSION: u32 = 1;
/// Export and restore share these bounds: a successful backup must be restorable.
pub(super) const MAX_MANIFEST_BYTES: u64 = 8 * 1024 * 1024;
pub(super) const MAX_ROW_BYTES: u64 = 32 * 1024 * 1024;
pub(super) const MAX_TABLE_BYTES: u64 = 1024 * 1024 * 1024;
pub(super) const MAX_BLOB_BYTES: u64 = 8 * 1024 * 1024 * 1024;
pub(super) const MAX_ARCHIVE_BYTES: u64 = 32 * 1024 * 1024 * 1024;
pub(super) const MAX_BLOBS: usize = 50_000;
pub(super) const MAX_ENTRIES: usize = MAX_BLOBS + BACKUP_TABLES.len() + 1;
pub(super) const MAX_TABLE_ROWS: u64 = 1_000_000;
/// At most 64 MiB of JSON crosses from PostgreSQL per cursor page. Oversized
/// individual rows are rejected by SQL before transmission to the client.
const PAGE_ROWS: i64 = 2;

/// One table of the backup plan.
#[derive(Debug, Clone, Copy)]
pub struct BackupTable {
    pub name: &'static str,
    /// A column naming another row of this table: rows are restored
    /// parents first.
    pub parents_first: Option<&'static str>,
    /// Columns written after the rows of every table exist.
    pub fill_after: &'static [&'static str],
}

const fn table(name: &'static str) -> BackupTable {
    BackupTable {
        name,
        parents_first: None,
        fill_after: &[],
    }
}

/// Every Workbench table in restore order: a table comes after the tables
/// its foreign keys name, except for the columns its rule handles.
pub const BACKUP_TABLES: [BackupTable; 20] = [
    table("workbench_blobs"),
    table("workbench_assistants"),
    table("workbench_assistant_catalog"),
    BackupTable {
        name: "workbench_topics",
        parents_first: None,
        fill_after: &["selected_root_id"],
    },
    BackupTable {
        name: "workbench_messages",
        parents_first: Some("parent_id"),
        fill_after: &["selected_child_id"],
    },
    table("workbench_resources"),
    table("workbench_resource_revisions"),
    table("workbench_resource_chunks"),
    table("workbench_knowledge_bases"),
    table("workbench_knowledge_revisions"),
    table("workbench_knowledge_members"),
    table("workbench_drawing_presets"),
    table("workbench_drawing_preset_catalog"),
    table("workbench_drawing_jobs"),
    table("workbench_mcp_servers"),
    table("workbench_hub_tasks"),
    BackupTable {
        name: "workbench_hub_runs",
        parents_first: Some("resume_of"),
        fill_after: &[],
    },
    table("workbench_hub_run_events"),
    table("workbench_hub_inbox"),
    table("workbench_hub_worker_plugins"),
];

/// Derived tables an archive leaves out; the app rebuilds them.
pub const SKIPPED_TABLES: [&str; 1] = ["workbench_chunk_embeddings"];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct TableManifest {
    pub name: String,
    pub rows: u64,
    /// SHA-256 of the table's `.jsonl` entry.
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct BlobManifest {
    pub hash: String,
    pub byte_len: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct BackupManifest {
    pub format: String,
    pub version: u32,
    pub app_version: String,
    pub created_at: String,
    /// The schema the rows belong to: applied migration ids in order.
    pub migrations: Vec<String>,
    pub tables: Vec<TableManifest>,
    pub blobs: Vec<BlobManifest>,
    pub skipped: Vec<String>,
}

fn archive_error(error: impl std::fmt::Display) -> AppError {
    AppError::Other(format!("备份文件写入失败：{error}"))
}

/// The archive file being written, beside its final name.
fn partial_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".partial");
    PathBuf::from(name)
}

impl PostgresWorkbenchRepository {
    /// Writes an archive of the Workbench at `path`, which must not exist,
    /// from one consistent snapshot. Nothing is left at `path` on failure.
    pub fn write_backup(&self, path: &Path, app_version: &str) -> Result<BackupManifest> {
        self.write_backup_at(path, app_version, chrono::Utc::now())
    }

    /// The service uses the same creation time for the generated filename and
    /// manifest, even if exporting the archive crosses a clock boundary.
    pub fn write_backup_at(
        &self,
        path: &Path,
        app_version: &str,
        created_at: chrono::DateTime<chrono::Utc>,
    ) -> Result<BackupManifest> {
        if path.exists() {
            return Err(AppError::Config(format!(
                "备份文件已存在：{}",
                path.display()
            )));
        }
        let partial = partial_path(path);
        // A failed create_new means another attempt owns this path. Never
        // remove its in-progress archive while handling our own failure.
        let file = std::fs::File::create_new(&partial)?;
        let written = self.write_archive(file, app_version, created_at);
        match written {
            Ok(manifest) => {
                let published = if path.exists() {
                    Err(std::io::Error::new(
                        std::io::ErrorKind::AlreadyExists,
                        "The backup destination was created while writing",
                    ))
                } else {
                    std::fs::rename(&partial, path)
                };
                if let Err(error) = published {
                    let _ = std::fs::remove_file(&partial);
                    return Err(error.into());
                }
                Ok(manifest)
            }
            Err(error) => {
                let _ = std::fs::remove_file(&partial);
                Err(error)
            }
        }
    }

    fn write_archive(
        &self,
        file: std::fs::File,
        app_version: &str,
        created_at: chrono::DateTime<chrono::Utc>,
    ) -> Result<BackupManifest> {
        let mut connection = self.database.connection()?;
        let mut tx = connection.transaction()?;
        tx.batch_execute("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ")?;
        // Held to the end: a release, which deletes the row, waits, so no
        // blob file disappears while it is copied; new references still
        // register.
        let blob_rows = tx.query(
            &format!(
                "SELECT hash, byte_len FROM workbench_blobs ORDER BY hash LIMIT {} FOR KEY SHARE",
                MAX_BLOBS + 1
            ),
            &[],
        )?;
        if blob_rows.len() > MAX_BLOBS {
            return Err(archive_error("blob 数量超过 50000，备份已取消"));
        }
        let migrations: Vec<String> = tx
            .query("SELECT id FROM schema_migrations ORDER BY id", &[])?
            .iter()
            .map(|row| row.get(0))
            .collect();
        let mut zip = ZipWriter::new(BufWriter::new(file));
        let deflated = SimpleFileOptions::default()
            .compression_method(CompressionMethod::Deflated)
            .large_file(true);
        let stored = SimpleFileOptions::default()
            .compression_method(CompressionMethod::Stored)
            .large_file(true);
        let mut tables = Vec::with_capacity(BACKUP_TABLES.len());
        let mut total_bytes = 0u64;
        for table in BACKUP_TABLES {
            zip.start_file(format!("tables/{}.jsonl", table.name), deflated)
                .map_err(archive_error)?;
            tx.batch_execute(&format!(
                "DECLARE backup_rows NO SCROLL CURSOR FOR SELECT CASE
                 WHEN octet_length(row_to_json(t)::text) < {MAX_ROW_BYTES}
                 THEN row_to_json(t)::text ELSE NULL END FROM {} t",
                table.name
            ))?;
            let mut hasher = Sha256::new();
            let mut rows = 0u64;
            let mut table_bytes = 0u64;
            loop {
                let page = tx.query(&format!("FETCH {PAGE_ROWS} FROM backup_rows"), &[])?;
                if page.is_empty() {
                    break;
                }
                for row in page {
                    let mut line: String = row.get::<_, Option<String>>(0).ok_or_else(|| {
                        archive_error(format!("{} 单行超过 32 MiB，备份已取消", table.name))
                    })?;
                    line.push('\n');
                    table_bytes += line.len() as u64;
                    total_bytes += line.len() as u64;
                    if rows >= MAX_TABLE_ROWS
                        || table_bytes > MAX_TABLE_BYTES
                        || total_bytes > MAX_ARCHIVE_BYTES
                    {
                        return Err(archive_error(
                            "表超过 100 万行 / 1 GiB，或解压总量超过 32 GiB，备份已取消",
                        ));
                    }
                    zip.write_all(line.as_bytes())?;
                    hasher.update(line.as_bytes());
                    rows += 1;
                }
            }
            tx.batch_execute("CLOSE backup_rows")?;
            tables.push(TableManifest {
                name: table.name.into(),
                rows,
                sha256: format!("{:x}", hasher.finalize()),
            });
        }
        let mut blobs = Vec::with_capacity(blob_rows.len());
        let mut buffer = vec![0u8; 64 * 1024];
        for row in blob_rows {
            let hash: String = row.get(0);
            let byte_len = u64::try_from(row.get::<_, i64>(1))
                .map_err(|_| AppError::Database("Negative blob length".into()))?;
            total_bytes = total_bytes
                .checked_add(byte_len)
                .ok_or_else(|| archive_error("归档大小溢出"))?;
            if byte_len > MAX_BLOB_BYTES || total_bytes > MAX_ARCHIVE_BYTES {
                return Err(archive_error(
                    "blob 超过 8 GiB，或解压总量超过 32 GiB，备份已取消",
                ));
            }
            zip.start_file(format!("blobs/{hash}"), stored)
                .map_err(archive_error)?;
            let mut file = self.blobs.open_file(&hash)?;
            let mut hasher = Sha256::new();
            let mut copied = 0u64;
            loop {
                let read = file.read(&mut buffer)?;
                if read == 0 {
                    break;
                }
                copied += read as u64;
                if copied > byte_len {
                    return Err(archive_error(format!(
                        "资料文件 {hash} 超过登记大小，备份已取消"
                    )));
                }
                hasher.update(&buffer[..read]);
                zip.write_all(&buffer[..read])?;
            }
            if copied != byte_len || format!("{:x}", hasher.finalize()) != hash {
                return Err(AppError::Other(format!(
                    "资料文件 {hash} 与登记不符，备份已取消"
                )));
            }
            blobs.push(BlobManifest { hash, byte_len });
        }
        let manifest = BackupManifest {
            format: BACKUP_FORMAT.into(),
            version: BACKUP_VERSION,
            app_version: app_version.into(),
            created_at: created_at.to_rfc3339(),
            migrations,
            tables,
            blobs,
            skipped: SKIPPED_TABLES.iter().map(|name| (*name).into()).collect(),
        };
        let manifest_bytes = serde_json::to_vec_pretty(&manifest)?;
        if manifest_bytes.len() as u64 > MAX_MANIFEST_BYTES
            || total_bytes + manifest_bytes.len() as u64 > MAX_ARCHIVE_BYTES
        {
            return Err(archive_error(
                "manifest 超过 8 MiB，或解压总量超过 32 GiB，备份已取消",
            ));
        }
        zip.start_file("manifest.json", deflated)
            .map_err(archive_error)?;
        zip.write_all(&manifest_bytes)?;
        let file = zip
            .finish()
            .map_err(archive_error)?
            .into_inner()
            .map_err(|error| archive_error(error.error()))?;
        file.sync_all()?;
        tx.commit()?;
        Ok(manifest)
    }

    /// Rows of every table in the backup plan, in plan order.
    pub fn backup_row_counts(&self) -> Result<Vec<(String, u64)>> {
        let mut connection = self.database.connection()?;
        BACKUP_TABLES
            .iter()
            .map(|table| {
                let row =
                    connection.query_one(&format!("SELECT count(*) FROM {}", table.name), &[])?;
                Ok((
                    table.name.to_owned(),
                    u64::try_from(row.get::<_, i64>(0))
                        .map_err(|_| AppError::Database("Negative row count".into()))?,
                ))
            })
            .collect()
    }

    /// The live schema identity used when discovering compatible backups.
    pub fn backup_migration_ids(&self) -> Result<Vec<String>> {
        Ok(self
            .database
            .connection()?
            .query("SELECT id FROM schema_migrations ORDER BY id", &[])?
            .iter()
            .map(|row| row.get(0))
            .collect())
    }
}

/// Reads bounded, current-format metadata without importing any database rows.
/// This is an ownership/compatibility check, not a verification of blob bytes.
pub fn inspect_backup_metadata(path: &Path, app_version: &str) -> Result<BackupManifest> {
    inspect_archive(path, app_version).map(|(_, manifest)| manifest)
}

fn inspect_archive(
    path: &Path,
    app_version: &str,
) -> Result<(zip::ZipArchive<std::fs::File>, BackupManifest)> {
    let metadata = std::fs::symlink_metadata(path)?;
    if !metadata.is_file() || metadata.file_type().is_symlink() {
        return Err(AppError::Config("备份必须是普通文件，不能是链接".into()));
    }
    let mut file = std::fs::File::open(path)?;
    super::restore::directory::validate(&mut file)?;
    let mut archive = zip::ZipArchive::new(file).map_err(archive_error)?;
    let manifest = super::restore::read_manifest(&mut archive, app_version)?;
    super::restore::validate_entries(&mut archive, &manifest)?;
    Ok((archive, manifest))
}

/// Verifies every payload hash and size with bounded memory before retention
/// may remove an archive. No database is touched and no archive is extracted.
pub fn verify_backup_contents(path: &Path, app_version: &str) -> Result<BackupManifest> {
    let (mut archive, manifest) = inspect_archive(path, app_version)?;
    let mut buffer = [0u8; 64 * 1024];
    for (name, expected_hash, expected_rows) in manifest
        .tables
        .iter()
        .map(|table| {
            (
                format!("tables/{}.jsonl", table.name),
                table.sha256.as_str(),
                Some(table.rows),
            )
        })
        .chain(
            manifest
                .blobs
                .iter()
                .map(|blob| (format!("blobs/{}", blob.hash), blob.hash.as_str(), None)),
        )
    {
        let mut entry = archive.by_name(&name).map_err(archive_error)?;
        let expected_size = entry.size();
        let mut hasher = Sha256::new();
        let (mut copied, mut rows, mut row_bytes) = (0u64, 0u64, 0u64);
        loop {
            let read = entry.read(&mut buffer)?;
            if read == 0 {
                break;
            }
            copied += read as u64;
            if copied > expected_size {
                return Err(archive_error("归档条目超过登记大小"));
            }
            hasher.update(&buffer[..read]);
            if let Some(expected_rows) = expected_rows {
                for byte in &buffer[..read] {
                    row_bytes += 1;
                    if row_bytes > MAX_ROW_BYTES {
                        return Err(archive_error("归档行超过大小限制"));
                    }
                    if *byte == b'\n' {
                        rows += 1;
                        row_bytes = 0;
                    }
                }
                if rows > expected_rows {
                    return Err(archive_error("归档行数与 manifest 不符"));
                }
            }
        }
        if copied != expected_size
            || row_bytes != 0
            || expected_rows.is_some_and(|expected| rows != expected)
            || format!("{:x}", hasher.finalize()) != expected_hash
        {
            return Err(archive_error(format!("归档条目 {name} 的内容校验失败")));
        }
    }
    Ok(manifest)
}
