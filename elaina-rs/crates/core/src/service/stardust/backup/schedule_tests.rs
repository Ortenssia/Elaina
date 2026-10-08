//! Real archives and disposable PostgreSQL schemas, with deterministic due
//! times. The concurrent case blocks an actual export inside PostgreSQL.
use super::*;
use crate::infra::blob_store::BlobStore;
use crate::infra::database::postgres::PostgresDatabase;
use crate::infra::database::postgres_workbench::backup::{
    inspect_backup_metadata, verify_backup_contents,
};
use crate::infra::loader::config::{BackupSchedule, StardustBackupSettings};
use chrono::{DateTime, Duration, TimeZone, Utc};
use std::io::{Read, Write};
use std::sync::{Arc, Mutex};

struct Fixture {
    directory: PathBuf,
    database: Arc<PostgresDatabase>,
    repository: Arc<PostgresWorkbenchRepository>,
    settings: Arc<Mutex<StardustBackupSettings>>,
    service: Arc<BackupService>,
}

impl Fixture {
    fn new(schedule: BackupSchedule, keep: u16) -> Self {
        let directory =
            std::env::temp_dir().join(crate::interface::new_protocol_id("backup-schedule"));
        std::fs::create_dir_all(&directory).unwrap();
        let database = Arc::new(PostgresDatabase::isolated_from_env().unwrap());
        let repository = Arc::new(PostgresWorkbenchRepository::new(
            database.clone(),
            BlobStore::ephemeral().unwrap(),
        ));
        let settings = Arc::new(Mutex::new(StardustBackupSettings {
            schedule,
            directory: directory.to_string_lossy().into_owned(),
            keep,
        }));
        let read = settings.clone();
        let service = BackupService::new(
            repository.clone(),
            Arc::new(move || read.lock().unwrap().clone()),
        );
        Self {
            directory,
            database,
            repository,
            settings,
            service,
        }
    }

    fn archive(&self, at: DateTime<Utc>) -> BackupReport {
        create_backup_at(&self.repository, &self.directory.to_string_lossy(), at).unwrap()
    }

    fn restart(&self) -> Arc<BackupService> {
        let read = self.settings.clone();
        BackupService::new(
            self.repository.clone(),
            Arc::new(move || read.lock().unwrap().clone()),
        )
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.directory);
    }
}

fn at() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 10, 1, 10, 0, 0).unwrap()
}

fn rewrite(path: &Path, edit: impl FnOnce(&mut Vec<(String, Vec<u8>)>)) {
    let mut archive = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
    let mut entries = Vec::new();
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).unwrap();
        let name = entry.name().to_owned();
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes).unwrap();
        entries.push((name, bytes));
    }
    drop(archive);
    edit(&mut entries);
    let mut zip = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
    for (name, bytes) in entries {
        zip.start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(&bytes).unwrap();
    }
    zip.finish().unwrap();
}

#[test]
fn backup_schedule_export_names_and_manifest_share_one_timestamp_without_overwrite() {
    let fixture = Fixture::new(BackupSchedule::Off, 7);
    let timestamp = at() + Duration::nanoseconds(123_456_789);
    let report = fixture.archive(timestamp);
    let manifest =
        inspect_backup_metadata(Path::new(&report.path), env!("CARGO_PKG_VERSION")).unwrap();
    assert_eq!(
        DateTime::parse_from_rfc3339(&manifest.created_at).unwrap(),
        timestamp
    );
    assert!(report.path.ends_with("20261001T100000.123456789Z.zip"));
    let before = std::fs::read(&report.path).unwrap();
    assert!(create_backup_at(
        &fixture.repository,
        &fixture.directory.to_string_lossy(),
        timestamp
    )
    .is_err());
    assert_eq!(std::fs::read(&report.path).unwrap(), before);
    assert_eq!(std::fs::read_dir(&fixture.directory).unwrap().count(), 1);
}

#[test]
fn backup_schedule_due_boundaries_and_restart_come_from_published_archives() {
    let fixture = Fixture::new(BackupSchedule::Daily, 100);
    let first = fixture.service.check_due_at(at()).unwrap().unwrap();
    assert!(fixture
        .service
        .check_due_at(at() + Duration::days(1) - Duration::seconds(1))
        .unwrap()
        .is_none());
    let restarted = fixture.restart();
    assert!(restarted
        .check_due_at(at() + Duration::hours(1))
        .unwrap()
        .is_none());
    assert_eq!(restarted.status().last_success, Some(first));
    let second = restarted
        .check_due_at(at() + Duration::days(1))
        .unwrap()
        .unwrap();
    fixture.settings.lock().unwrap().schedule = BackupSchedule::Weekly;
    assert_eq!(
        restarted.status().next_due,
        Some((at() + Duration::days(8)).to_rfc3339())
    );
    assert!(restarted
        .check_due_at(at() + Duration::days(8) - Duration::seconds(1))
        .unwrap()
        .is_none());
    assert_eq!(restarted.status().last_success, Some(second));
    assert!(restarted
        .check_due_at(at() + Duration::days(8))
        .unwrap()
        .is_some());
    fixture.settings.lock().unwrap().schedule = BackupSchedule::Off;
    assert!(restarted
        .check_due_at(at() + Duration::days(30))
        .unwrap()
        .is_none());
    assert!(restarted.status().next_due.is_none());
    assert_eq!(std::fs::read_dir(&fixture.directory).unwrap().count(), 3);
}

#[test]
fn backup_schedule_failure_does_not_advance_success_or_prune_previous_archive() {
    let fixture = Fixture::new(BackupSchedule::Daily, 1);
    let first = fixture.service.check_due_at(at()).unwrap().unwrap();
    fixture
        .repository
        .execute_for_tests(
            "INSERT INTO workbench_blobs(hash,byte_len,created_at) VALUES(repeat('0',64),1,'now')",
        )
        .unwrap();
    assert!(fixture
        .service
        .check_due_at(at() + Duration::days(1))
        .is_err());
    let failed = fixture.service.status();
    assert_eq!(failed.last_success, Some(first.clone()));
    assert_eq!(
        failed.last_attempt,
        Some((at() + Duration::days(1)).to_rfc3339())
    );
    assert!(failed.error.is_some());
    assert!(!failed.running);
    assert_eq!(std::fs::read_dir(&fixture.directory).unwrap().count(), 1);
    fixture
        .repository
        .execute_for_tests("DELETE FROM workbench_blobs")
        .unwrap();
    let second = fixture
        .service
        .check_due_at(at() + Duration::days(1))
        .unwrap()
        .unwrap();
    assert!(Path::new(&second.path).is_file());
    assert!(!Path::new(&first.path).exists());
    assert!(fixture.service.status().error.is_none());
}

#[test]
fn backup_schedule_retention_preserves_corrupt_unknown_partial_and_misnamed_files() {
    let fixture = Fixture::new(BackupSchedule::Daily, 1);
    let oldest = fixture.archive(at());
    let legacy = fixture.archive(at() + Duration::seconds(1));
    let legacy_path = fixture.directory.join(format!(
        "{ARCHIVE_PREFIX}{}.zip",
        (at() + Duration::seconds(1)).format("%Y%m%dT%H%M%SZ")
    ));
    std::fs::rename(&legacy.path, &legacy_path).unwrap();
    let corrupt = fixture.archive(at() + Duration::seconds(2));
    rewrite(Path::new(&corrupt.path), |entries| {
        entries
            .iter_mut()
            .find(|(name, _)| name == "tables/workbench_assistants.jsonl")
            .unwrap()
            .1 = b"corrupt\n".to_vec();
    });
    assert!(inspect_backup_metadata(Path::new(&corrupt.path), env!("CARGO_PKG_VERSION")).is_ok());
    assert!(verify_backup_contents(Path::new(&corrupt.path), env!("CARGO_PKG_VERSION")).is_err());
    let misnamed = fixture.archive(at() - Duration::days(1));
    let misnamed_path = fixture
        .directory
        .join(archive_name(at() - Duration::days(2)));
    std::fs::rename(&misnamed.path, &misnamed_path).unwrap();
    let unknown = fixture.directory.join("my-archive.zip");
    let partial = fixture
        .directory
        .join(format!("{}.partial", archive_name(at())));
    std::fs::write(&unknown, b"unrelated").unwrap();
    std::fs::write(&partial, b"in progress").unwrap();
    let report = fixture
        .service
        .check_due_at(at() + Duration::days(2))
        .unwrap()
        .unwrap();
    assert!(Path::new(&report.path).is_file());
    assert!(!Path::new(&oldest.path).exists());
    assert!(!legacy_path.exists());
    for path in [Path::new(&corrupt.path), &misnamed_path, &unknown, &partial] {
        assert!(path.exists(), "removed {}", path.display());
    }
    assert!(fixture.service.status().retention_warning.is_some());
    assert!(fixture.service.status().error.is_none());
}

#[test]
fn backup_schedule_preserves_incompatible_migrations_without_deferring_a_due_backup() {
    let fixture = Fixture::new(BackupSchedule::Daily, 1);
    let incompatible = fixture.archive(at());
    rewrite(Path::new(&incompatible.path), |entries| {
        let manifest = &mut entries
            .iter_mut()
            .find(|(name, _)| name == "manifest.json")
            .unwrap()
            .1;
        let mut value: BackupManifest = serde_json::from_slice(manifest).unwrap();
        value.migrations.push("future_migration".into());
        *manifest = serde_json::to_vec(&value).unwrap();
    });
    let report = fixture
        .service
        .check_due_at(at() + Duration::hours(1))
        .unwrap()
        .unwrap();
    assert!(Path::new(&incompatible.path).exists());
    assert!(Path::new(&report.path).exists());
    assert_eq!(fixture.service.status().last_success, Some(report));
    assert!(fixture.service.status().retention_warning.is_some());
}

#[test]
fn backup_schedule_manual_backup_never_prunes_or_advances_another_directory() {
    let fixture = Fixture::new(BackupSchedule::Daily, 1);
    let first = fixture.service.check_due_at(at()).unwrap().unwrap();
    let elsewhere = fixture.directory.join("manual");
    std::fs::create_dir_all(&elsewhere).unwrap();
    let manual = fixture
        .service
        .create_now(&elsewhere.to_string_lossy())
        .unwrap();
    assert_eq!(fixture.service.status().last_success, Some(manual.clone()));
    assert_eq!(
        fixture.service.status().next_due,
        Some((at() + Duration::days(1)).to_rfc3339())
    );
    assert!(Path::new(&first.path).exists());
    assert!(fixture
        .service
        .check_due_at(at() + Duration::hours(1))
        .unwrap()
        .is_none());
    assert_eq!(fixture.service.status().last_success, Some(manual.clone()));
    {
        let mut settings = fixture.settings.lock().unwrap();
        settings.schedule = BackupSchedule::Off;
        settings.directory.clear();
    }
    assert!(fixture.service.check_due_at(Utc::now()).unwrap().is_none());
    assert_eq!(fixture.service.status().last_success, Some(manual));
    assert!(fixture.service.status().next_due.is_none());
}

#[test]
fn backup_schedule_manual_and_scheduled_operations_do_not_overlap() {
    let fixture = Fixture::new(BackupSchedule::Daily, 7);
    let mut connection = fixture.database.connection().unwrap();
    let mut tx = connection.transaction().unwrap();
    tx.batch_execute("LOCK TABLE workbench_assistants IN ACCESS EXCLUSIVE MODE")
        .unwrap();
    let worker = fixture.service.clone();
    let directory = fixture.directory.to_string_lossy().into_owned();
    let thread = std::thread::spawn(move || worker.create_now(&directory));
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    while !fixture.service.status().running && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(fixture.service.status().running);
    assert!(
        matches!(fixture.service.create_now(&fixture.directory.to_string_lossy()), Err(AppError::Conflict { code, .. }) if code == "WORKBENCH_BACKUP_BUSY")
    );
    assert!(fixture.service.check_due_at(Utc::now()).unwrap().is_none());
    drop(tx);
    let report = thread.join().unwrap().unwrap();
    assert_eq!(fixture.service.status().last_success, Some(report));
    assert!(!fixture.service.status().running);
    assert_eq!(std::fs::read_dir(&fixture.directory).unwrap().count(), 1);
}

#[tokio::test]
async fn backup_schedule_start_checks_immediately_and_wake_observes_directory_changes() {
    let fixture = Fixture::new(BackupSchedule::Daily, 1);
    fixture.service.start();
    fixture.service.start();
    tokio::time::timeout(std::time::Duration::from_secs(10), async {
        while fixture.service.status().last_success.is_none() || fixture.service.status().running {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    let second_directory = fixture.directory.join("changed");
    std::fs::create_dir_all(&second_directory).unwrap();
    fixture.settings.lock().unwrap().directory = second_directory.to_string_lossy().into_owned();
    fixture.service.wake();
    tokio::time::timeout(std::time::Duration::from_secs(10), async {
        loop {
            let status = fixture.service.status();
            if !status.running
                && status.last_success.is_some_and(|report| {
                    Path::new(&report.path).parent() == Some(second_directory.as_path())
                })
            {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(std::fs::read_dir(&second_directory).unwrap().count(), 1);
    let weak = Arc::downgrade(&fixture.service);
    drop(fixture);
    tokio::time::timeout(std::time::Duration::from_secs(2), async {
        while weak.upgrade().is_some() {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
}

#[cfg(windows)]
#[test]
fn backup_schedule_prune_failure_keeps_the_new_success_and_reports_a_warning() {
    use std::os::windows::fs::OpenOptionsExt;
    let fixture = Fixture::new(BackupSchedule::Daily, 1);
    let old = fixture.archive(at());
    // Permit reads, but deny deletion of this fixture's archive while held.
    let held = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(&old.path)
        .unwrap();
    let report = fixture
        .service
        .check_due_at(at() + Duration::days(1))
        .unwrap()
        .unwrap();
    assert!(Path::new(&old.path).exists());
    assert!(Path::new(&report.path).exists());
    assert_eq!(fixture.service.status().last_success, Some(report));
    assert!(fixture.service.status().retention_warning.is_some());
    assert!(fixture.service.status().error.is_none());
    drop(held);
}

#[cfg(unix)]
#[test]
fn backup_schedule_symlink_archives_are_never_discovered_or_pruned() {
    let fixture = Fixture::new(BackupSchedule::Daily, 1);
    let original = fixture.archive(at());
    let linked = fixture
        .directory
        .join(archive_name(at() + Duration::seconds(1)));
    std::os::unix::fs::symlink(&original.path, &linked).unwrap();
    fixture
        .service
        .check_due_at(at() + Duration::days(1))
        .unwrap()
        .unwrap();
    assert!(std::fs::symlink_metadata(&linked)
        .unwrap()
        .file_type()
        .is_symlink());
}
