//! Workbench backups (Workbench roadmap 0.8): archives of the whole Workbench
//! written to a directory the user chose. The archive format belongs to the
//! repository (`postgres_workbench::backup`).
use crate::infra::database::postgres_workbench::backup::BackupManifest;
use crate::infra::database::postgres_workbench::PostgresWorkbenchRepository;
use crate::{AppError, Result};
use serde::Serialize;
use std::path::{Path, PathBuf};

mod retention;
mod scheduler;
pub use scheduler::{BackupService, BackupStatus};
#[cfg(test)]
mod schedule_tests;

/// Archives this app makes start with it.
pub const ARCHIVE_PREFIX: &str = "elaina-workbench-";

/// What a finished backup wrote.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupReport {
    pub path: String,
    pub created_at: String,
    pub app_version: String,
    pub tables: usize,
    pub rows: u64,
    pub blobs: usize,
    pub blob_bytes: u64,
    pub archive_bytes: u64,
}

/// The archive name for a creation time, e.g.
/// `elaina-workbench-20261008T120000.123456789Z.zip`.
pub fn archive_name(at: chrono::DateTime<chrono::Utc>) -> String {
    format!("{ARCHIVE_PREFIX}{}.zip", at.format("%Y%m%dT%H%M%S%.9fZ"))
}

/// A directory archives may be written to: an absolute path to an existing
/// directory.
pub fn backup_directory(directory: &str) -> Result<PathBuf> {
    let path = PathBuf::from(directory);
    if directory.is_empty() || !path.is_absolute() {
        return Err(AppError::Config("备份目录须为绝对路径".into()));
    }
    if !path.is_dir() {
        return Err(AppError::Config(format!(
            "备份目录不存在或不是目录：{}",
            path.display()
        )));
    }
    Ok(path)
}

/// Writes an archive of the Workbench into `directory`. Blocks until the
/// archive is complete; call it off the async path.
pub fn create_backup(
    repository: &PostgresWorkbenchRepository,
    directory: &str,
) -> Result<BackupReport> {
    create_backup_at(repository, directory, chrono::Utc::now())
}

fn create_backup_at(
    repository: &PostgresWorkbenchRepository,
    directory: &str,
    at: chrono::DateTime<chrono::Utc>,
) -> Result<BackupReport> {
    let path = backup_directory(directory)?.join(archive_name(at));
    // Distinct calls normally have distinct nanosecond names; a frozen or
    // low-resolution clock must still never replace an earlier archive.
    if std::fs::symlink_metadata(&path).is_ok() {
        return Err(AppError::Config(
            "同一时间戳的备份已存在，请稍后重试".into(),
        ));
    }
    let manifest = repository.write_backup_at(&path, env!("CARGO_PKG_VERSION"), at)?;
    report(&path, &manifest)
}

/// Restore only into an empty Workbench. The repository owns validation and
/// the transaction, so callers cannot opt out of the non-overwrite guarantee.
pub fn restore_backup(
    repository: &PostgresWorkbenchRepository,
    archive_path: &str,
) -> Result<BackupReport> {
    let path = Path::new(archive_path);
    if !path.is_absolute() || !path.is_file() {
        return Err(AppError::Config("请选择现有备份文件的绝对路径".into()));
    }
    let manifest = repository.restore_backup(path, env!("CARGO_PKG_VERSION"))?;
    report(path, &manifest)
}

fn report(path: &Path, manifest: &BackupManifest) -> Result<BackupReport> {
    Ok(BackupReport {
        path: path.to_string_lossy().into_owned(),
        created_at: manifest.created_at.clone(),
        app_version: manifest.app_version.clone(),
        tables: manifest.tables.len(),
        rows: manifest.tables.iter().map(|table| table.rows).sum(),
        blobs: manifest.blobs.len(),
        blob_bytes: manifest.blobs.iter().map(|blob| blob.byte_len).sum(),
        archive_bytes: std::fs::metadata(path)?.len(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn archives_are_named_by_their_utc_time() {
        let at = chrono::Utc.with_ymd_and_hms(2026, 10, 8, 9, 5, 7).unwrap();
        assert_eq!(
            archive_name(at),
            "elaina-workbench-20261008T090507.000000000Z.zip"
        );
    }

    #[test]
    fn only_an_existing_absolute_directory_is_accepted() {
        let directory = std::env::temp_dir().join(crate::interface::new_protocol_id("backup_dir"));
        std::fs::create_dir_all(&directory).unwrap();
        let file = directory.join("file.txt");
        std::fs::write(&file, b"x").unwrap();
        assert_eq!(
            backup_directory(&directory.to_string_lossy()).unwrap(),
            directory
        );
        for refused in [
            String::new(),
            "relative/dir".into(),
            file.to_string_lossy().into_owned(),
            directory.join("missing").to_string_lossy().into_owned(),
        ] {
            assert!(
                backup_directory(&refused).is_err(),
                "{refused:?} was accepted"
            );
        }
        let _ = std::fs::remove_dir_all(&directory);
    }
}
