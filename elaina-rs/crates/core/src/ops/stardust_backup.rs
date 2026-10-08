//! Hidden acceptance of Workbench backups, after the other Workbench smokes
//! have filled the disposable Workbench: an archive made through the command
//! path matches its manifest, the database and the blob store, and a missing
//! directory is refused.
use super::stardust_workbench::write;
use crate::infra::database::postgres_workbench::backup::{BackupManifest, BACKUP_TABLES};
use crate::interface::command::{AppCommand, CommandKind};
use crate::runtime::AppRuntime;
use crate::{AppError, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::Read;
use std::path::Path;
use std::sync::Arc;

mod schedule;

/// Tables no background work writes to once the other smokes are done.
const STABLE_TABLES: [&str; 6] = [
    "workbench_assistants",
    "workbench_topics",
    "workbench_messages",
    "workbench_resources",
    "workbench_knowledge_bases",
    "workbench_blobs",
];

fn require(value: bool, message: &str) -> Result<()> {
    if value {
        Ok(())
    } else {
        Err(AppError::Other(format!("Backup fixture: {message}")))
    }
}

fn entry(archive: &mut zip::ZipArchive<std::fs::File>, name: &str) -> Result<Vec<u8>> {
    let mut bytes = vec![];
    archive
        .by_name(name)
        .map_err(|error| AppError::Other(format!("Backup fixture: {name}: {error}")))?
        .read_to_end(&mut bytes)?;
    Ok(bytes)
}

fn sha256(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

pub async fn run(runtime: &AppRuntime, root: &Path) -> Result<Value> {
    // ops/reliability::FixtureRoot creates this exact temporary-root family.
    require(
        root.parent() == Some(std::env::temp_dir().as_path())
            && root
                .file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with("elaina-reliability")),
        "root is not an owned disposable reliability fixture",
    )?;
    // A refusal is an error result or a failed command, depending on the
    // dispatch path.
    let missing = runtime
        .dispatch(
            AppCommand::new(
                crate::interface::new_protocol_id("backup-smoke"),
                "ui.frontend",
                "runtime.elaina",
                CommandKind::SettingsWrite,
            )
            .with_payload(json!({"action":"stardust_backup_create",
                "directory":root.join("missing-backups").to_string_lossy()})),
        )
        .await;
    require(
        missing.map_or(true, |result| !result.ok),
        "a missing directory was accepted",
    )?;

    // The other smokes clean up after themselves; this file guarantees a
    // table row and a blob to archive.
    let original = b"backup smoke material\n";
    write(
        runtime,
        json!({"action":"stardust_resource_import","display_name":"backup-smoke.txt",
            "mime_type":"text/plain","file_base64":STANDARD.encode(original)}),
    )
    .await?;
    let directory = root.join("Backups");
    std::fs::create_dir_all(&directory)?;
    let report = write(
        runtime,
        json!({"action":"stardust_backup_create","directory":directory.to_string_lossy()}),
    )
    .await?;
    let path = Path::new(report["path"].as_str().unwrap_or_default()).to_path_buf();
    require(
        path.parent() == Some(directory.as_path()),
        "the archive left its directory",
    )?;
    require(
        std::fs::read_dir(&directory)?.count() == 1,
        "a partial file remained beside the archive",
    )?;

    let counts: HashMap<String, u64> = runtime
        .stardust
        .workbench_store()?
        .backup_row_counts()?
        .into_iter()
        .collect();
    let mut archive = zip::ZipArchive::new(std::fs::File::open(&path)?)
        .map_err(|error| AppError::Other(format!("Backup fixture: {error}")))?;
    let manifest: BackupManifest = serde_json::from_slice(&entry(&mut archive, "manifest.json")?)?;
    require(
        manifest.tables.len() == BACKUP_TABLES.len()
            && report["rows"] == manifest.tables.iter().map(|table| table.rows).sum::<u64>()
            && report["blobs"] == manifest.blobs.len(),
        "the report disagrees with the manifest",
    )?;
    for table in &manifest.tables {
        let bytes = entry(&mut archive, &format!("tables/{}.jsonl", table.name))?;
        let lines = bytes.iter().filter(|byte| **byte == b'\n').count() as u64;
        require(
            sha256(&bytes) == table.sha256 && lines == table.rows,
            &format!("{} does not match its manifest", table.name),
        )?;
        if STABLE_TABLES.contains(&table.name.as_str()) {
            require(
                counts.get(&table.name) == Some(&table.rows),
                &format!("{} does not match the database", table.name),
            )?;
        }
    }
    for blob in &manifest.blobs {
        let bytes = entry(&mut archive, &format!("blobs/{}", blob.hash))?;
        require(
            sha256(&bytes) == blob.hash && bytes.len() as u64 == blob.byte_len,
            &format!("blob {} does not match its hash", blob.hash),
        )?;
    }
    require(
        counts["workbench_resources"] > 0
            && manifest
                .blobs
                .iter()
                .any(|blob| blob.hash == sha256(original)),
        "the imported file is missing from the archive",
    )?;
    require(
        archive
            .by_name("tables/workbench_chunk_embeddings.jsonl")
            .is_err(),
        "derived vectors were archived",
    )?;
    for confirmed in [false, true] {
        let refused = runtime
            .dispatch(
                AppCommand::new(
                    crate::interface::new_protocol_id("restore-smoke"),
                    "ui.frontend",
                    "runtime.elaina",
                    CommandKind::SettingsWrite,
                )
                .with_payload(json!({"action":"stardust_backup_restore",
                    "archive_path":path.to_string_lossy(),"confirmed":confirmed})),
            )
            .await;
        require(
            refused.map_or(true, |result| !result.ok),
            "restore accepted an unconfirmed request or a populated Workbench",
        )?;
    }
    let restored = restore_round_trip(&path, root, &manifest)?;
    let scheduling = schedule::run(runtime, root).await?;
    Ok(json!({"command_path":true,"missing_directory_refused":true,
        "manifest_matches_entries":true,"stable_counts_match_database":true,
        "blob_hashes_verified":true,"derived_vectors_skipped":true,
        "tables":manifest.tables.len(),"rows":report["rows"],"blobs":manifest.blobs.len(),
        "restore":restored,"schedule":scheduling}))
}

/// The application service restores into a separate disposable schema and
/// blob root. Export it again to compare every row and file, including branch
/// references; storage order is deliberately irrelevant.
fn restore_round_trip(path: &Path, root: &Path, manifest: &BackupManifest) -> Result<Value> {
    use crate::infra::database::postgres::PostgresDatabase;
    use crate::infra::database::postgres_workbench::PostgresWorkbenchRepository;
    use crate::service::stardust::backup::restore_backup;
    let database = Arc::new(PostgresDatabase::isolated_from_env()?);
    let restored_root = root.join("RestoredWorkbench");
    let repository = PostgresWorkbenchRepository::open(database.clone(), &restored_root)?;
    let restored = restore_backup(&repository, &path.to_string_lossy())?;
    require(
        restored.rows == manifest.tables.iter().map(|table| table.rows).sum::<u64>(),
        "restore report has a different row count",
    )?;
    let round_trip = restored_root.join("round-trip.zip");
    let rewritten = repository.write_backup(&round_trip, env!("CARGO_PKG_VERSION"))?;
    require(
        rewritten.blobs == manifest.blobs,
        "restored blob registry changed",
    )?;
    let mut original = zip::ZipArchive::new(std::fs::File::open(path)?)
        .map_err(|error| AppError::Other(error.to_string()))?;
    let mut actual = zip::ZipArchive::new(std::fs::File::open(&round_trip)?)
        .map_err(|error| AppError::Other(error.to_string()))?;
    for table in &manifest.tables {
        let name = format!("tables/{}.jsonl", table.name);
        require(
            canonical_rows(&entry(&mut original, &name)?)?
                == canonical_rows(&entry(&mut actual, &name)?)?,
            &format!("restored rows differ in {}", table.name),
        )?;
    }
    for blob in &manifest.blobs {
        let name = format!("blobs/{}", blob.hash);
        require(
            entry(&mut original, &name)? == entry(&mut actual, &name)?,
            "restored blob bytes differ",
        )?;
    }
    let vector_count: i64 = database
        .connection()?
        .query_one("SELECT count(*) FROM workbench_chunk_embeddings", &[])?
        .get(0);
    require(vector_count == 0, "restore imported derived vectors")?;
    require(
        restore_backup(&repository, &path.to_string_lossy()).is_err(),
        "a second restore overwrote the populated target",
    )?;
    Ok(
        json!({"isolated_schema":true,"all_rows_match":true,"all_blobs_match":true,
        "nonempty_refused":true,"confirmation_required":true,"derived_vectors_empty":true}),
    )
}

fn canonical_rows(bytes: &[u8]) -> Result<Vec<String>> {
    let text = std::str::from_utf8(bytes).map_err(|error| AppError::Parse(error.to_string()))?;
    let mut rows = text
        .lines()
        .map(|line| {
            let row: Value = serde_json::from_str(line)?;
            Ok(serde_json::to_string(&row)?)
        })
        .collect::<Result<Vec<_>>>()?;
    rows.sort();
    Ok(rows)
}
