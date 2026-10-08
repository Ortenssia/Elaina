//! Dedicated-directory discovery and conservative pruning. Only exact generated
//! names with current, bounded metadata qualify. Payload hashes are checked
//! before deletion, so corrupt archives remain available for manual recovery.
use super::{archive_name, backup_directory, report, BackupReport, ARCHIVE_PREFIX};
use crate::infra::blob_store::content_hash;
use crate::infra::database::postgres_workbench::backup::{
    inspect_backup_metadata, verify_backup_contents,
};
use crate::{AppError, Result};
use chrono::{DateTime, Utc};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

const MAX_DIRECTORY_ENTRIES: usize = 10_000;

struct OwnedArchive {
    path: PathBuf,
    at: DateTime<Utc>,
    report: BackupReport,
    modified: SystemTime,
    manifest_hash: String,
}

fn legacy_name(at: DateTime<Utc>) -> String {
    format!("{ARCHIVE_PREFIX}{}.zip", at.format("%Y%m%dT%H%M%SZ"))
}

fn inspect(path: &Path, now: DateTime<Utc>, migrations: &[String]) -> Result<OwnedArchive> {
    let metadata = std::fs::symlink_metadata(path)?;
    if !metadata.is_file() || metadata.file_type().is_symlink() {
        return Err(AppError::Config("非普通归档文件".into()));
    }
    let manifest = inspect_backup_metadata(path, env!("CARGO_PKG_VERSION"))?;
    if manifest.migrations != migrations {
        return Err(AppError::Config(
            "归档迁移版本与当前数据库不同，已保留".into(),
        ));
    }
    let at = DateTime::parse_from_rfc3339(&manifest.created_at)
        .map_err(|error| AppError::Config(error.to_string()))?
        .with_timezone(&Utc);
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("");
    if at > now || name != archive_name(at) && name != legacy_name(at) {
        return Err(AppError::Config(
            "归档名称与创建时间不符，或创建时间在未来".into(),
        ));
    }
    Ok(OwnedArchive {
        path: path.to_owned(),
        at,
        report: report(path, &manifest)?,
        modified: metadata.modified()?,
        manifest_hash: content_hash(&serde_json::to_vec(&manifest)?),
    })
}

fn scan(
    directory: &str,
    now: DateTime<Utc>,
    migrations: &[String],
) -> Result<(Vec<OwnedArchive>, usize)> {
    let directory = backup_directory(directory)?;
    let mut owned = Vec::new();
    let mut skipped = 0;
    for (index, entry) in std::fs::read_dir(directory)?.enumerate() {
        if index >= MAX_DIRECTORY_ENTRIES {
            return Err(AppError::Config(
                "备份目录超过 10000 个条目，请使用专属备份目录".into(),
            ));
        }
        let entry = entry?;
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        if !name.starts_with(ARCHIVE_PREFIX) || !name.ends_with(".zip") {
            continue;
        }
        match inspect(&entry.path(), now, migrations) {
            Ok(archive) => owned.push(archive),
            Err(_) => skipped += 1,
        }
    }
    owned.sort_by(|left, right| {
        right
            .at
            .cmp(&left.at)
            .then_with(|| right.path.cmp(&left.path))
    });
    Ok((owned, skipped))
}

pub(super) fn latest(
    directory: &str,
    now: DateTime<Utc>,
    migrations: &[String],
) -> Result<Option<BackupReport>> {
    Ok(scan(directory, now, migrations)?
        .0
        .into_iter()
        .next()
        .map(|archive| archive.report))
}

pub(super) fn prune(
    directory: &str,
    keep: u16,
    now: DateTime<Utc>,
    protected: &str,
    migrations: &[String],
) -> Result<Option<String>> {
    let (archives, mut skipped) = scan(directory, now, migrations)?;
    let protected = Path::new(protected);
    let mut retained = 1u16; // The just-published backup is always retained.
    for archive in archives {
        if archive.path == protected {
            continue;
        }
        if retained < keep {
            retained += 1;
            continue;
        }
        let removed = (|| -> Result<()> {
            let verified = verify_backup_contents(&archive.path, env!("CARGO_PKG_VERSION"))?;
            let current = std::fs::symlink_metadata(&archive.path)?;
            if !current.is_file()
                || current.file_type().is_symlink()
                || current.len() != archive.report.archive_bytes
                || current.modified()? != archive.modified
                || content_hash(&serde_json::to_vec(&verified)?) != archive.manifest_hash
            {
                return Err(AppError::Config("归档在检查后发生变化，已保留".into()));
            }
            std::fs::remove_file(&archive.path)?;
            Ok(())
        })();
        if removed.is_err() {
            skipped += 1;
        }
    }
    Ok((skipped > 0).then(|| {
        format!("备份成功；已保留 {skipped} 个无法验证、已变化或无法删除的归档，请手动检查")
    }))
}
