//! Drawing presets and jobs. The preset catalog backs the drawing workspace
//! catalog with the assistant semantics (catalog CAS, archived removal); each
//! job is one row whose transitions bump `seq` and `revision` in one
//! transaction, and a completed job references its image in the blob registry.

use std::collections::{BTreeMap, HashMap};
use std::io::Read;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use tokio_postgres::Row;

use super::{from_json, to_i32, to_i64, to_json, to_u64, PostgresWorkbenchRepository};
use crate::infra::blob_store::content_hash;
use crate::infra::database::postgres::{PgExecutor, PgTransaction};
use crate::infra::loader::config::{
    next_catalog_revision, validate_workspace_id, DrawingWorkspace, DrawingWorkspaceCatalog,
};
use crate::interface::stardust_drawing::*;
use crate::{AppError, Result};

/// Serializes concurrent catalog imports within one schema.
const IMPORT_LOCK: i32 = 1702;
/// Largest drawing image, as accepted by the decoder.
pub const MAX_DRAWING_IMAGE_BYTES: usize = 16 * 1024 * 1024;
const LEGACY_SCHEMA: &str = "elaina.stardust.drawing.v1";
const MAX_LEGACY_BYTES: u64 = 32 * 1024 * 1024;
const JOB_COLUMNS: &str = "id,preset_id,prompt,route,options,status,seq,revision,error,\
                           artifact,created_at,updated_at";

/// A change applied to an active job.
#[derive(Debug, Clone)]
pub enum DrawingChange {
    Start,
    Cancel,
    Fail(String),
    Interrupt(String),
}

/// What one legacy import did.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct LegacyDrawingImport {
    pub imported: usize,
    pub skipped: usize,
    pub archived_owners: usize,
    pub images: usize,
    pub renamed_to: Option<PathBuf>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct LegacyCatalog {
    schema_id: String,
    version: u32,
    jobs: BTreeMap<String, DrawingJob>,
}

impl PostgresWorkbenchRepository {
    /// The stored catalog of active presets, or `None` before the import.
    pub fn drawing_catalog(&self) -> Result<Option<DrawingWorkspaceCatalog>> {
        let mut connection = self.database.connection()?;
        let mut tx = connection.transaction()?;
        tx.batch_execute("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ")?;
        let catalog = load_catalog(&mut tx, false)?;
        tx.commit()?;
        Ok(catalog)
    }

    /// Imports `catalog` when none is stored yet; returns whether it did.
    pub fn import_drawing_catalog(&self, catalog: &DrawingWorkspaceCatalog) -> Result<bool> {
        catalog.validate()?;
        let mut connection = self.database.connection()?;
        let mut tx = connection.transaction()?;
        tx.query(
            "SELECT pg_advisory_xact_lock(hashtext(current_schema()), $1)",
            &[&IMPORT_LOCK],
        )?;
        if tx
            .query_opt("SELECT 1 FROM workbench_drawing_preset_catalog", &[])?
            .is_some()
        {
            return Ok(false);
        }
        let now = chrono::Utc::now().to_rfc3339();
        for (position, preset) in catalog.workspaces.iter().enumerate() {
            upsert_preset(&mut tx, preset, to_i32(position)?, &now)?;
        }
        tx.execute(
            "INSERT INTO workbench_drawing_preset_catalog(singleton,revision,selected_id)
             VALUES(true,$1,$2)",
            &[&to_i64(catalog.revision)?, &catalog.selected_id],
        )?;
        tx.commit()?;
        Ok(true)
    }

    /// Saves a client catalog with catalog CAS and per-preset revisions.
    /// Removed presets are archived, so their jobs keep a valid owner; a
    /// re-added archived id gets a revision above its archived one.
    pub fn save_drawing_catalog(
        &self,
        incoming: DrawingWorkspaceCatalog,
        expected_revision: u64,
    ) -> Result<DrawingWorkspaceCatalog> {
        let mut connection = self.database.connection()?;
        let mut tx = connection.transaction()?;
        let current = load_catalog(&mut tx, true)?
            .ok_or_else(|| AppError::Config("绘图工作区尚未导入".into()))?;
        let mut next = current.apply_save(incoming, expected_revision)?;
        let archived: HashMap<String, u64> = tx
            .query(
                "SELECT id,revision FROM workbench_drawing_presets WHERE archived_at IS NOT NULL",
                &[],
            )?
            .iter()
            .map(|row| Ok((row.get(0), to_u64(row.get(1))?)))
            .collect::<Result<_>>()?;
        let now = chrono::Utc::now().to_rfc3339();
        for (position, preset) in next.workspaces.iter_mut().enumerate() {
            if let Some(revision) = archived.get(&preset.id) {
                preset.revision = next_catalog_revision(*revision)?;
            }
            upsert_preset(&mut tx, preset, to_i32(position)?, &now)?;
        }
        let kept: Vec<String> = next.workspaces.iter().map(|w| w.id.clone()).collect();
        tx.execute(
            "UPDATE workbench_drawing_presets SET archived_at=$2,updated_at=$2
             WHERE archived_at IS NULL AND NOT (id=ANY($1))",
            &[&kept, &now],
        )?;
        tx.execute(
            "UPDATE workbench_drawing_preset_catalog SET revision=$1,selected_id=$2",
            &[&to_i64(next.revision)?, &next.selected_id],
        )?;
        tx.commit()?;
        Ok(next)
    }

    /// Inserts a new job. Its preset must exist, archived or not.
    pub fn insert_drawing_job(&self, job: &DrawingJob) -> Result<()> {
        if job.artifact.is_some() {
            return Err(invalid("A new drawing job has no image"));
        }
        let mut connection = self.database.connection()?;
        let mut tx = connection.transaction()?;
        insert_job(&mut tx, job, None)?;
        tx.commit()
    }

    pub fn drawing_job(&self, id: &str) -> Result<Option<DrawingJob>> {
        self.database
            .connection()?
            .query_opt(
                &format!("SELECT {JOB_COLUMNS} FROM workbench_drawing_jobs WHERE id=$1"),
                &[&id],
            )?
            .map(|row| job_from_row(&row))
            .transpose()
    }

    /// Every job, most recently updated first.
    pub fn list_drawing_jobs(&self) -> Result<Vec<DrawingJob>> {
        self.database
            .connection()?
            .query(
                &format!(
                    "SELECT {JOB_COLUMNS} FROM workbench_drawing_jobs ORDER BY updated_at DESC, id"
                ),
                &[],
            )?
            .iter()
            .map(job_from_row)
            .collect()
    }

    /// Applies `change` to an active job; a terminal job is rejected.
    pub fn transition_drawing_job(&self, id: &str, change: DrawingChange) -> Result<DrawingJob> {
        let mut connection = self.database.connection()?;
        let mut tx = connection.transaction()?;
        let job = lock_active_job(&mut tx, id)?;
        let (status, error) = match change {
            DrawingChange::Start => (DrawingStatus::Running, None),
            DrawingChange::Cancel => (DrawingStatus::Cancelled, None),
            DrawingChange::Fail(error) => (DrawingStatus::Failed, Some(error)),
            DrawingChange::Interrupt(error) => (DrawingStatus::Interrupted, Some(error)),
        };
        let job = advance(&mut tx, job, status, error, None)?;
        tx.commit()?;
        Ok(job)
    }

    /// Completes an active job with its image, registering the bytes in the
    /// blob store within the same transaction.
    pub fn complete_drawing_job(
        &self,
        id: &str,
        bytes: &[u8],
        artifact: DrawingArtifact,
    ) -> Result<DrawingJob> {
        check_image(bytes, &artifact)?;
        let mut connection = self.database.connection()?;
        let mut tx = connection.transaction()?;
        let job = lock_active_job(&mut tx, id)?;
        self.retain_blob(&mut tx, bytes)?;
        let job = advance(&mut tx, job, DrawingStatus::Completed, None, Some(artifact))?;
        tx.commit()?;
        Ok(job)
    }

    /// Deletes a job; its image is removed when no other record uses it.
    /// Returns false when the job did not exist.
    pub fn delete_drawing_job(&self, id: &str) -> Result<bool> {
        let mut connection = self.database.connection()?;
        let mut tx = connection.transaction()?;
        let Some(row) = tx.query_opt(
            "DELETE FROM workbench_drawing_jobs WHERE id=$1 RETURNING artifact_hash",
            &[&id],
        )?
        else {
            return Ok(false);
        };
        let hash: Option<String> = row.get(0);
        let staged = match hash {
            Some(hash) => self.release_blob(&mut tx, &hash)?,
            None => None,
        };
        self.commit_release(tx, staged)?;
        Ok(true)
    }

    /// Interrupts every job left active by a previous run; returns how many.
    pub fn interrupt_active_drawing_jobs(&self, error: &str) -> Result<usize> {
        let mut connection = self.database.connection()?;
        let mut tx = connection.transaction()?;
        let rows = tx.query(
            &format!(
                "SELECT {JOB_COLUMNS} FROM workbench_drawing_jobs
                 WHERE status IN ('queued','running') ORDER BY id FOR UPDATE"
            ),
            &[],
        )?;
        let count = rows.len();
        for row in rows {
            let job = job_from_row(&row)?;
            advance(
                &mut tx,
                job,
                DrawingStatus::Interrupted,
                Some(error.into()),
                None,
            )?;
        }
        tx.commit()?;
        Ok(count)
    }

    /// Imports a v1 `drawing/` directory (`jobs.json` plus `artifacts/`) when
    /// it exists. Jobs keep their ids, revisions and timestamps; each image is
    /// verified and registered in the shared blob store; jobs already stored
    /// are skipped, so a re-run completes a partial import. The directory is
    /// renamed to `drawing.imported` only after every job is stored.
    pub fn import_legacy_drawing_dir(&self, directory: &Path) -> Result<LegacyDrawingImport> {
        let mut report = LegacyDrawingImport::default();
        let path = directory.join("jobs.json");
        if !path.exists() {
            return Ok(report);
        }
        if std::fs::metadata(&path)?.len() > MAX_LEGACY_BYTES {
            return Err(AppError::Config(format!(
                "{} exceeds 32 MiB and was not imported",
                path.display()
            )));
        }
        let catalog: LegacyCatalog =
            serde_json::from_slice(&std::fs::read(&path)?).map_err(|error| {
                AppError::Parse(format!("Cannot import {}: {error}", path.display()))
            })?;
        if catalog.schema_id != LEGACY_SCHEMA || catalog.version != 1 {
            return Err(AppError::Config(format!(
                "{} has an unsupported schema and was not imported",
                path.display()
            )));
        }
        let mut jobs = Vec::with_capacity(catalog.jobs.len());
        for (id, job) in catalog.jobs {
            if id != job.id {
                return Err(AppError::Config(format!(
                    "{} has a job stored under the wrong id '{id}'",
                    path.display()
                )));
            }
            validate_workspace_id(&job.workspace_id)?;
            jobs.push(job);
        }
        jobs.sort_by(|a, b| a.created_at.cmp(&b.created_at).then(a.id.cmp(&b.id)));
        for mut job in jobs {
            if self.drawing_job(&job.id)?.is_some() {
                report.skipped += 1;
                continue;
            }
            if self.ensure_import_preset(&job.workspace_id)? {
                report.archived_owners += 1;
            }
            if job.status.is_active() {
                // No worker survives the restart that precedes an import.
                job.status = DrawingStatus::Interrupted;
                job.error = Some(DRAWING_RESTART_INTERRUPTED.into());
                job.seq += 1;
                job.revision += 1;
                job.updated_at = chrono::Utc::now().to_rfc3339();
            }
            let image = match &job.artifact {
                Some(artifact) => {
                    let bytes = read_legacy_image(directory, artifact)?;
                    report.images += 1;
                    Some(bytes)
                }
                None => None,
            };
            let mut connection = self.database.connection()?;
            let mut tx = connection.transaction()?;
            if let Some(bytes) = &image {
                self.retain_blob(&mut tx, bytes)?;
            }
            insert_job(&mut tx, &job, job.artifact.as_ref())?;
            tx.commit()?;
            report.imported += 1;
        }
        let target = super::import::imported_path(directory);
        std::fs::rename(directory, &target)?;
        report.renamed_to = Some(target);
        Ok(report)
    }

    /// A job's workspace may have been removed before the import. Its owner
    /// becomes an archived preset, so the job keeps its owner id and shows
    /// under the default workspace. Returns whether an owner was created.
    fn ensure_import_preset(&self, id: &str) -> Result<bool> {
        let now = chrono::Utc::now().to_rfc3339();
        let created = self.database.connection()?.execute(
            "INSERT INTO workbench_drawing_presets
             (id,name,position,revision,default_model,options,output_directory,archived_at,
              created_at,updated_at)
             VALUES($1,$1,(SELECT coalesce(max(position)+1,0) FROM workbench_drawing_presets),
                    1,NULL,$2,NULL,$3,$3,$3)
             ON CONFLICT (id) DO NOTHING",
            &[&id, &to_json(&DrawingOptions::default())?, &now],
        )?;
        Ok(created > 0)
    }
}

fn load_catalog(
    tx: &mut PgTransaction<'_>,
    lock: bool,
) -> Result<Option<DrawingWorkspaceCatalog>> {
    let state = tx.query_opt(
        if lock {
            "SELECT revision,selected_id FROM workbench_drawing_preset_catalog FOR UPDATE"
        } else {
            "SELECT revision,selected_id FROM workbench_drawing_preset_catalog"
        },
        &[],
    )?;
    let Some(state) = state else {
        return Ok(None);
    };
    let workspaces = tx
        .query(
            "SELECT id,name,revision,default_model,options,output_directory
             FROM workbench_drawing_presets WHERE archived_at IS NULL ORDER BY position,id",
            &[],
        )?
        .into_iter()
        .map(|row| {
            let default_model: Option<serde_json::Value> = row.get(3);
            Ok(DrawingWorkspace {
                id: row.get(0),
                name: row.get(1),
                revision: to_u64(row.get(2))?,
                default_model: default_model.map(from_json).transpose()?,
                options: from_json(row.get(4))?,
                output_directory: row.get(5),
            })
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(Some(DrawingWorkspaceCatalog {
        revision: to_u64(state.get(0))?,
        selected_id: state.get(1),
        workspaces,
    }))
}

fn upsert_preset(
    tx: &mut PgTransaction<'_>,
    preset: &DrawingWorkspace,
    position: i32,
    now: &str,
) -> Result<()> {
    tx.execute(
        "INSERT INTO workbench_drawing_presets
         (id,name,position,revision,default_model,options,output_directory,archived_at,
          created_at,updated_at)
         VALUES($1,$2,$3,$4,$5,$6,$7,NULL,$8,$8)
         ON CONFLICT (id) DO UPDATE SET
           name=EXCLUDED.name,position=EXCLUDED.position,revision=EXCLUDED.revision,
           default_model=EXCLUDED.default_model,options=EXCLUDED.options,
           output_directory=EXCLUDED.output_directory,archived_at=NULL,
           updated_at=EXCLUDED.updated_at",
        &[
            &preset.id,
            &preset.name,
            &position,
            &to_i64(preset.revision)?,
            &preset.default_model.as_ref().map(to_json).transpose()?,
            &to_json(&preset.options)?,
            &preset.output_directory,
            &now,
        ],
    )?;
    Ok(())
}

fn insert_job(
    tx: &mut PgTransaction<'_>,
    job: &DrawingJob,
    artifact: Option<&DrawingArtifact>,
) -> Result<()> {
    tx.execute(
        "INSERT INTO workbench_drawing_jobs
         (id,preset_id,prompt,route,options,status,seq,revision,error,artifact,artifact_hash,
          created_at,updated_at)
         VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13)",
        &[
            &job.id,
            &job.workspace_id,
            &job.prompt,
            &to_json(&job.route)?,
            &to_json(&job.options)?,
            &status_text(job.status),
            &to_i64(job.seq)?,
            &to_i64(job.revision)?,
            &job.error,
            &artifact.map(to_json).transpose()?,
            &artifact.map(|artifact| artifact.content_hash.as_str()),
            &job.created_at,
            &job.updated_at,
        ],
    )?;
    Ok(())
}

fn lock_active_job(tx: &mut PgTransaction<'_>, id: &str) -> Result<DrawingJob> {
    let job = tx
        .query_opt(
            &format!("SELECT {JOB_COLUMNS} FROM workbench_drawing_jobs WHERE id=$1 FOR UPDATE"),
            &[&id],
        )?
        .ok_or_else(|| missing(id))
        .and_then(|row| job_from_row(&row))?;
    if !job.status.is_active() {
        return Err(invalid("Drawing job is already terminal"));
    }
    Ok(job)
}

/// Stores a new state of `job` and bumps its sequence and revision.
fn advance(
    tx: &mut PgTransaction<'_>,
    mut job: DrawingJob,
    status: DrawingStatus,
    error: Option<String>,
    artifact: Option<DrawingArtifact>,
) -> Result<DrawingJob> {
    job.status = status;
    job.error = error;
    job.artifact = artifact;
    job.seq = job
        .seq
        .checked_add(1)
        .ok_or_else(|| invalid("Drawing sequence exhausted"))?;
    job.revision = job
        .revision
        .checked_add(1)
        .ok_or_else(|| invalid("Drawing revision exhausted"))?;
    job.updated_at = chrono::Utc::now().to_rfc3339();
    tx.execute(
        "UPDATE workbench_drawing_jobs
         SET status=$2,error=$3,artifact=$4,artifact_hash=$5,seq=$6,revision=$7,updated_at=$8
         WHERE id=$1",
        &[
            &job.id,
            &status_text(job.status),
            &job.error,
            &job.artifact.as_ref().map(to_json).transpose()?,
            &job.artifact.as_ref().map(|a| a.content_hash.as_str()),
            &to_i64(job.seq)?,
            &to_i64(job.revision)?,
            &job.updated_at,
        ],
    )?;
    Ok(job)
}

fn job_from_row(row: &Row) -> Result<DrawingJob> {
    let artifact: Option<serde_json::Value> = row.get(9);
    Ok(DrawingJob {
        id: row.get(0),
        workspace_id: row.get(1),
        prompt: row.get(2),
        route: from_json(row.get(3))?,
        options: from_json(row.get(4))?,
        status: from_json(serde_json::Value::String(row.get(5)))?,
        seq: to_u64(row.get(6))?,
        revision: to_u64(row.get(7))?,
        error: row.get(8),
        artifact: artifact.map(from_json).transpose()?,
        created_at: row.get(10),
        updated_at: row.get(11),
    })
}

fn status_text(status: DrawingStatus) -> &'static str {
    match status {
        DrawingStatus::Queued => "queued",
        DrawingStatus::Running => "running",
        DrawingStatus::Completed => "completed",
        DrawingStatus::Failed => "failed",
        DrawingStatus::Cancelled => "cancelled",
        DrawingStatus::Interrupted => "interrupted",
    }
}

/// Image bytes must match their metadata, which must describe a supported
/// static image within the decoder limits.
fn check_image(bytes: &[u8], artifact: &DrawingArtifact) -> Result<()> {
    if bytes.is_empty()
        || bytes.len() > MAX_DRAWING_IMAGE_BYTES
        || bytes.len() != artifact.byte_len
        || content_hash(bytes) != artifact.content_hash
        || artifact.width == 0
        || artifact.height == 0
        || artifact.width > 8192
        || artifact.height > 8192
        || u64::from(artifact.width) * u64::from(artifact.height) > 16 * 1024 * 1024
        || !matches!(
            artifact.mime_type.as_str(),
            "image/png" | "image/jpeg" | "image/webp"
        )
    {
        return Err(invalid("Invalid drawing artifact bytes or metadata"));
    }
    Ok(())
}

fn read_legacy_image(directory: &Path, artifact: &DrawingArtifact) -> Result<Vec<u8>> {
    let path = directory
        .join("artifacts")
        .join(format!("{}.blob", artifact.content_hash));
    let metadata = std::fs::symlink_metadata(&path)?;
    if !metadata.is_file() || metadata.file_type().is_symlink() {
        return Err(invalid("Legacy drawing image is not a regular file"));
    }
    let mut bytes = Vec::new();
    std::fs::File::open(&path)?
        .take(MAX_DRAWING_IMAGE_BYTES as u64 + 1)
        .read_to_end(&mut bytes)?;
    check_image(&bytes, artifact).map_err(|_| {
        AppError::Config(format!(
            "{} does not match its job metadata and was not imported",
            path.display()
        ))
    })?;
    Ok(bytes)
}

fn missing(id: &str) -> AppError {
    AppError::NotFound(format!("Drawing job '{id}' not found"))
}

fn invalid(message: &str) -> AppError {
    AppError::Config(message.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seeded() -> PostgresWorkbenchRepository {
        let repository = PostgresWorkbenchRepository::new_for_tests().unwrap();
        assert!(repository
            .import_drawing_catalog(&DrawingWorkspaceCatalog::default())
            .unwrap());
        repository
    }

    fn job(id: &str, workspace: &str) -> DrawingJob {
        let now = "2026-10-05T00:00:00Z".to_string();
        DrawingJob {
            id: id.into(),
            workspace_id: workspace.into(),
            prompt: "fixture prompt".into(),
            route: DrawingRoute {
                provider: "fixture".into(),
                model: "image".into(),
            },
            options: DrawingOptions::default(),
            status: DrawingStatus::Queued,
            seq: 0,
            revision: 1,
            error: None,
            artifact: None,
            created_at: now.clone(),
            updated_at: now,
        }
    }

    fn image(bytes: &[u8]) -> DrawingArtifact {
        DrawingArtifact {
            mime_type: "image/png".into(),
            width: 1,
            height: 1,
            content_hash: content_hash(bytes),
            byte_len: bytes.len(),
        }
    }

    fn edited(base: &DrawingWorkspaceCatalog, id: &str) -> DrawingWorkspaceCatalog {
        let mut catalog = base.clone();
        let mut preset = catalog.workspaces[0].clone();
        preset.id = id.into();
        preset.name = format!("{id} name");
        preset.revision = 1;
        catalog.workspaces.push(preset);
        catalog
    }

    #[test]
    fn catalog_imports_once_saves_with_cas_and_archives_removed_presets() {
        let repository = seeded();
        assert!(!repository
            .import_drawing_catalog(&DrawingWorkspaceCatalog::default())
            .unwrap());
        let stored = repository.drawing_catalog().unwrap().unwrap();
        assert_eq!(
            serde_json::to_value(&stored).unwrap(),
            serde_json::to_value(DrawingWorkspaceCatalog::default()).unwrap()
        );
        let saved = repository
            .save_drawing_catalog(edited(&stored, "gallery"), 1)
            .unwrap();
        assert_eq!(saved.revision, 2);
        assert!(repository
            .save_drawing_catalog(edited(&stored, "late"), 1)
            .is_err());
        repository.insert_drawing_job(&job("owned", "gallery")).unwrap();
        let mut removed = saved.clone();
        removed.workspaces.retain(|preset| preset.id != "gallery");
        let removed = repository.save_drawing_catalog(removed, 2).unwrap();
        assert_eq!(removed.workspaces.len(), 1);
        assert_eq!(
            repository.drawing_job("owned").unwrap().unwrap().workspace_id,
            "gallery"
        );
        let mut restored = removed.clone();
        restored.workspaces.push(saved.workspaces[1].clone());
        restored.workspaces[1].revision = 1;
        let restored = repository.save_drawing_catalog(restored, 3).unwrap();
        assert_eq!(restored.workspaces[1].revision, 2);
        assert!(repository.insert_drawing_job(&job("orphan", "unknown")).is_err());
    }

    #[test]
    fn transitions_bump_once_and_terminal_jobs_stay_immutable() {
        let repository = seeded();
        repository.insert_drawing_job(&job("a", "default")).unwrap();
        let running = repository
            .transition_drawing_job("a", DrawingChange::Start)
            .unwrap();
        assert_eq!((running.status, running.seq, running.revision), (DrawingStatus::Running, 1, 2));
        let bytes = b"fake but consistent image bytes";
        assert!(repository
            .complete_drawing_job("a", b"other bytes", image(bytes))
            .is_err());
        let done = repository.complete_drawing_job("a", bytes, image(bytes)).unwrap();
        assert_eq!((done.status, done.revision), (DrawingStatus::Completed, 3));
        assert_eq!(repository.drawing_job("a").unwrap().unwrap(), done);
        assert!(repository
            .transition_drawing_job("a", DrawingChange::Cancel)
            .is_err());
        assert!(repository
            .transition_drawing_job("missing", DrawingChange::Cancel)
            .is_err());
        repository.insert_drawing_job(&job("b", "default")).unwrap();
        assert_eq!(
            repository
                .interrupt_active_drawing_jobs(DRAWING_RESTART_INTERRUPTED)
                .unwrap(),
            1
        );
        let interrupted = repository.drawing_job("b").unwrap().unwrap();
        assert_eq!(interrupted.status, DrawingStatus::Interrupted);
        assert_eq!(interrupted.error.as_deref(), Some(DRAWING_RESTART_INTERRUPTED));
        assert_eq!(repository.list_drawing_jobs().unwrap().len(), 2);
    }

    #[test]
    fn deleting_the_last_job_of_an_image_releases_it_unless_a_resource_holds_it() {
        let repository = seeded();
        let bytes = b"shared image bytes";
        for id in ["first", "second"] {
            repository.insert_drawing_job(&job(id, "default")).unwrap();
            repository.complete_drawing_job(id, bytes, image(bytes)).unwrap();
        }
        let hash = content_hash(bytes);
        assert!(repository.delete_drawing_job("first").unwrap());
        assert_eq!(repository.read_blob(&hash, 1024).unwrap(), bytes);
        assert!(repository.delete_drawing_job("second").unwrap());
        assert!(!repository.delete_drawing_job("second").unwrap());
        assert!(repository.read_blob(&hash, 1024).is_err());
        assert!(std::fs::read_dir(repository.blob_root_for_tests())
            .unwrap()
            .next()
            .is_none());
        // A resource revision holding the same bytes keeps them alive.
        repository.insert_drawing_job(&job("third", "default")).unwrap();
        repository.complete_drawing_job("third", bytes, image(bytes)).unwrap();
        let mut connection = repository.database.connection().unwrap();
        let mut tx = connection.transaction().unwrap();
        tx.batch_execute(&format!(
            "INSERT INTO workbench_resources VALUES ('held','image','held',1,false,'t','t');
             INSERT INTO workbench_resource_revisions
             (resource_id,revision,display_name,mime_type,content_hash,byte_len,text_chars,
              page_count,image,created_at,blob_hash)
             VALUES ('held',1,'held','image/png','{hash}',{},0,0,'{{\"width\":1,\"height\":1}}','t','{hash}')",
            bytes.len()
        ))
        .unwrap();
        tx.commit().unwrap();
        drop(connection);
        assert!(repository.delete_drawing_job("third").unwrap());
        assert_eq!(repository.read_blob(&hash, 1024).unwrap(), bytes);
    }

    #[test]
    fn legacy_directory_imports_jobs_and_images_once() {
        let repository = seeded();
        let root = std::env::temp_dir().join(crate::interface::new_protocol_id("drawing-import"));
        let directory = root.join("drawing");
        std::fs::create_dir_all(directory.join("artifacts")).unwrap();
        let bytes = b"legacy image bytes";
        let mut completed = job("drawing_legacy_done", "default");
        completed.status = DrawingStatus::Completed;
        completed.seq = 2;
        completed.revision = 3;
        completed.artifact = Some(image(bytes));
        let mut active = job("drawing_legacy_active", "removed-gallery");
        active.status = DrawingStatus::Running;
        active.seq = 1;
        active.revision = 2;
        std::fs::write(
            directory
                .join("artifacts")
                .join(format!("{}.blob", content_hash(bytes))),
            bytes,
        )
        .unwrap();
        let mut legacy = serde_json::json!({
            "schemaId": LEGACY_SCHEMA,
            "version": 1,
            "jobs": {
                "drawing_legacy_done": completed,
                "drawing_legacy_active": active,
            }
        });
        // v1 files written before named workspaces carry no workspaceId.
        legacy["jobs"]["drawing_legacy_done"]
            .as_object_mut()
            .unwrap()
            .remove("workspaceId");
        std::fs::write(
            directory.join("jobs.json"),
            serde_json::to_vec(&legacy).unwrap(),
        )
        .unwrap();

        let report = repository.import_legacy_drawing_dir(&directory).unwrap();
        assert_eq!(
            (report.imported, report.skipped, report.archived_owners, report.images),
            (2, 0, 1, 1)
        );
        assert_eq!(report.renamed_to, Some(root.join("drawing.imported")));
        assert!(!directory.exists());
        let done = repository.drawing_job("drawing_legacy_done").unwrap().unwrap();
        assert_eq!(done.workspace_id, "default");
        assert_eq!(done.revision, 3);
        assert_eq!(
            repository
                .read_blob(&content_hash(bytes), MAX_DRAWING_IMAGE_BYTES)
                .unwrap(),
            bytes
        );
        let interrupted = repository.drawing_job("drawing_legacy_active").unwrap().unwrap();
        assert_eq!(interrupted.status, DrawingStatus::Interrupted);
        assert_eq!((interrupted.seq, interrupted.revision), (2, 3));
        assert_eq!(
            repository.drawing_catalog().unwrap().unwrap().workspaces.len(),
            1,
            "the archived owner stays out of the active catalog"
        );
        let rerun = repository
            .import_legacy_drawing_dir(&directory)
            .unwrap();
        assert_eq!(rerun, LegacyDrawingImport::default());

        // A damaged image stops the import and leaves the directory in place.
        std::fs::create_dir_all(directory.join("artifacts")).unwrap();
        let mut damaged = job("drawing_damaged", "default");
        damaged.status = DrawingStatus::Completed;
        damaged.seq = 2;
        damaged.revision = 3;
        damaged.artifact = Some(image(b"expected bytes"));
        std::fs::write(
            directory
                .join("artifacts")
                .join(format!("{}.blob", content_hash(b"expected bytes"))),
            b"tampered bytes",
        )
        .unwrap();
        std::fs::write(
            directory.join("jobs.json"),
            serde_json::to_vec(&serde_json::json!({
                "schemaId": LEGACY_SCHEMA, "version": 1,
                "jobs": {"drawing_damaged": damaged}
            }))
            .unwrap(),
        )
        .unwrap();
        assert!(repository.import_legacy_drawing_dir(&directory).is_err());
        assert!(directory.join("jobs.json").exists());
        assert!(repository.drawing_job("drawing_damaged").unwrap().is_none());
        std::fs::remove_dir_all(root).unwrap();
    }
}
