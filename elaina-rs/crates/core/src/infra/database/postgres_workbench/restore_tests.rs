//! Restore tests use disposable schemas and directories, never runtime data.
use super::backup::{BackupManifest, BACKUP_TABLES};
use super::chat::fixtures::{exchange, response, seeded, topic};
use super::resources::tests::{knowledge, note, reference};
use super::PostgresWorkbenchRepository;
use crate::domain::stardust::resources::ResourceKind;
use crate::domain::stardust::workbench::ChatResponseStatus;
use crate::infra::blob_store::content_hash;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

const VERSION: &str = "9.9.9";

struct Fixture {
    repository: PostgresWorkbenchRepository,
    directory: PathBuf,
    archive: PathBuf,
    manifest: BackupManifest,
}

impl Fixture {
    fn new() -> Self {
        let repository = seeded();
        let mut tree = topic(
            "topic",
            vec![
                exchange(
                    "e1",
                    None,
                    vec![
                        response("r1", ChatResponseStatus::Completed, "first"),
                        response("r2", ChatResponseStatus::Completed, "second"),
                    ],
                ),
                exchange(
                    "e2",
                    Some("r1"),
                    vec![response("r3", ChatResponseStatus::Completed, "third")],
                ),
            ],
        );
        tree.selected_root_id = Some("e1".into());
        tree.exchanges[0].selected_response_id = Some("r1".into());
        tree.exchanges[0].responses[0].selected_exchange_id = Some("e2".into());
        repository.insert_topic(&tree).unwrap();
        for (id, text) in [("doc1", "first document"), ("doc2", "second document")] {
            let (mut record, extracted) = note(id, text);
            record.kind = ResourceKind::Document;
            record.revisions[0].content_hash = content_hash(text.as_bytes());
            repository
                .create_resource(&record, &extracted, Some(text.as_bytes()))
                .unwrap();
        }
        repository
            .create_knowledge(&knowledge("kb", vec![reference("doc1")]))
            .unwrap();
        repository.execute_for_tests("INSERT INTO workbench_hub_tasks
            (id,revision,title,goal,repository,base_ref,acceptance,created_at,updated_at)
            VALUES ('task',1,'task','goal','repo','main','[]','now','now');
            INSERT INTO workbench_hub_runs
            (id,task_id,attempt,plugin_id,resume_of,status,revision,seq,log_bytes,truncated,created_at,updated_at)
            VALUES ('run1','task',1,'pi',NULL,'settled',1,0,0,false,'now','now'),
                   ('run2','task',2,'pi','run1','settled',1,0,0,false,'now','now')").unwrap();
        let directory =
            std::env::temp_dir().join(crate::interface::new_protocol_id("restore-test"));
        std::fs::create_dir_all(&directory).unwrap();
        let archive = directory.join("backup.zip");
        let manifest = repository.write_backup(&archive, VERSION).unwrap();
        Self {
            repository,
            directory,
            archive,
            manifest,
        }
    }

    fn edit(&self, name: &str, edit: impl FnOnce(&mut Vec<(String, Vec<u8>)>)) -> PathBuf {
        let mut archive =
            zip::ZipArchive::new(std::fs::File::open(&self.archive).unwrap()).unwrap();
        let mut entries = Vec::new();
        for index in 0..archive.len() {
            let mut entry = archive.by_index(index).unwrap();
            let name = entry.name().to_owned();
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes).unwrap();
            entries.push((name, bytes));
        }
        edit(&mut entries);
        let path = self.directory.join(format!("{name}.zip"));
        let mut writer = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        for (name, bytes) in entries {
            writer
                .start_file(
                    name,
                    zip::write::SimpleFileOptions::default()
                        .compression_method(zip::CompressionMethod::Deflated),
                )
                .unwrap();
            writer.write_all(&bytes).unwrap();
        }
        writer.finish().unwrap();
        path
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.directory);
    }
}

fn manifest_edit(entries: &mut [(String, Vec<u8>)], edit: impl FnOnce(&mut BackupManifest)) {
    let (_, bytes) = entries
        .iter_mut()
        .find(|(name, _)| name == "manifest.json")
        .unwrap();
    let mut manifest: BackupManifest = serde_json::from_slice(bytes).unwrap();
    edit(&mut manifest);
    *bytes = serde_json::to_vec(&manifest).unwrap();
}

fn rows_edit(
    entries: &mut [(String, Vec<u8>)],
    table: &str,
    edit: impl FnOnce(&mut Vec<serde_json::Value>),
) {
    let (_, bytes) = entries
        .iter_mut()
        .find(|(name, _)| name == &format!("tables/{table}.jsonl"))
        .unwrap();
    let mut rows: Vec<serde_json::Value> = std::str::from_utf8(bytes)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    edit(&mut rows);
    bytes.clear();
    for row in &rows {
        serde_json::to_writer(&mut *bytes, row).unwrap();
        bytes.push(b'\n');
    }
    let hash = content_hash(bytes);
    manifest_edit(entries, |manifest| {
        let entry = manifest
            .tables
            .iter_mut()
            .find(|entry| entry.name == table)
            .unwrap();
        entry.rows = rows.len() as u64;
        entry.sha256 = hash;
    });
}

fn assert_empty(repository: &PostgresWorkbenchRepository) {
    assert!(repository
        .backup_row_counts()
        .unwrap()
        .iter()
        .all(|(_, count)| *count == 0));
}

fn reject(repository: &PostgresWorkbenchRepository, path: &Path, fragment: &str) {
    let error = repository
        .restore_backup(path, VERSION)
        .unwrap_err()
        .to_string();
    assert!(
        error.contains(fragment),
        "expected {fragment:?}, got {error}"
    );
    assert_empty(repository);
}

#[test]
fn restore_round_trip_preserves_rows_branches_resume_chains_and_original_files() {
    let fixture = Fixture::new();
    let restored = PostgresWorkbenchRepository::new_for_tests().unwrap();
    // Reverse every table's rows to prove restoration does not assume export order.
    let archive = fixture.edit("reversed", |entries| {
        for table in BACKUP_TABLES {
            rows_edit(entries, table.name, |rows| rows.reverse());
        }
    });
    let manifest = restored.restore_backup(&archive, VERSION).unwrap();
    let mut source = fixture.repository.database.connection().unwrap();
    let mut target = restored.database.connection().unwrap();
    for table in BACKUP_TABLES {
        let sql = format!(
            "SELECT row_to_json(t)::text FROM {} t ORDER BY row_to_json(t)::text",
            table.name
        );
        let source: Vec<String> = source
            .query(&sql, &[])
            .unwrap()
            .iter()
            .map(|row| row.get(0))
            .collect();
        let target: Vec<String> = target
            .query(&sql, &[])
            .unwrap()
            .iter()
            .map(|row| row.get(0))
            .collect();
        assert_eq!(source, target, "{}", table.name);
    }
    for blob in &manifest.blobs {
        assert_eq!(
            restored.read_blob(&blob.hash, 1024).unwrap(),
            fixture.repository.read_blob(&blob.hash, 1024).unwrap()
        );
    }
    let before = restored.backup_row_counts().unwrap();
    assert!(restored
        .restore_backup(&archive, VERSION)
        .unwrap_err()
        .to_string()
        .contains("非空"));
    assert_eq!(restored.backup_row_counts().unwrap(), before);
}

#[test]
fn restore_rejects_incompatible_manifests_and_unsafe_entries_before_import() {
    let fixture = Fixture::new();
    let target = PostgresWorkbenchRepository::new_for_tests().unwrap();
    for (case, fragment) in [
        ("version", "应用版本"),
        ("format", "归档格式"),
        ("schema", "迁移"),
        ("table", "表清单"),
        ("blob", "blob 标识"),
    ] {
        let archive = fixture.edit(case, |entries| {
            manifest_edit(entries, |manifest| match case {
                "version" => manifest.app_version = "99.0.0".into(),
                "format" => manifest.version += 1,
                "schema" => manifest.migrations.push("future".into()),
                "table" => manifest.tables[0].name = "foreign_table".into(),
                "blob" => manifest.blobs.push(manifest.blobs[0].clone()),
                _ => unreachable!(),
            })
        });
        reject(&target, &archive, fragment);
    }
    for (index, malicious) in [
        "../outside",
        "/absolute",
        "C:\\outside",
        "tables/",
        "unexpected",
    ]
    .iter()
    .enumerate()
    {
        let archive = fixture.edit(&format!("unsafe-{index}"), |entries| {
            entries[0].0 = (*malicious).into()
        });
        reject(&target, &archive, "路径");
    }
    assert_eq!(
        std::fs::read_dir(target.blob_root_for_tests())
            .unwrap()
            .count(),
        0
    );
}

#[test]
fn restore_rejects_bad_table_hash_counts_fields_and_missing_or_cyclic_parents() {
    let fixture = Fixture::new();
    let target = PostgresWorkbenchRepository::new_for_tests().unwrap();
    for case in ["hash", "count", "field", "missing", "cycle", "resume-cycle"] {
        let archive = fixture.edit(case, |entries| match case {
            "hash" => manifest_edit(entries, |manifest| {
                manifest.tables[0].sha256 = "0".repeat(64)
            }),
            "count" => manifest_edit(entries, |manifest| manifest.tables[0].rows += 1),
            "field" => rows_edit(entries, "workbench_assistants", |rows| {
                rows[0]["unknown"] = true.into();
            }),
            "missing" | "cycle" => rows_edit(entries, "workbench_messages", |rows| {
                let root = rows.iter_mut().find(|row| row["id"] == "e1").unwrap();
                root["parent_id"] = if case == "missing" { "absent" } else { "r3" }.into();
            }),
            "resume-cycle" => rows_edit(entries, "workbench_hub_runs", |rows| {
                rows.iter_mut().find(|row| row["id"] == "run1").unwrap()["resume_of"] =
                    "run2".into();
            }),
            _ => unreachable!(),
        });
        reject(
            &target,
            &archive,
            match case {
                "field" => "字段",
                "missing" | "cycle" | "resume-cycle" => "循环或缺失父记录",
                _ => "行数或 SHA-256",
            },
        );
    }
}

#[test]
fn restore_blob_failure_rolls_back_rows_and_only_removes_created_files() {
    let fixture = Fixture::new();
    let target = PostgresWorkbenchRepository::new_for_tests().unwrap();
    let last_hash = fixture.manifest.blobs.last().unwrap().hash.clone();
    let archive = fixture.edit("corrupt-blob", |entries| {
        let (_, bytes) = entries
            .iter_mut()
            .find(|(name, _)| name == &format!("blobs/{last_hash}"))
            .unwrap();
        bytes[0] ^= 1;
    });
    reject(&target, &archive, "registered content");
    assert_eq!(
        std::fs::read_dir(target.blob_root_for_tests())
            .unwrap()
            .count(),
        0
    );
    let first_hash = &fixture.manifest.blobs[0].hash;
    let first_bytes = fixture.repository.read_blob(first_hash, 1024).unwrap();
    target.blobs.put(&first_bytes).unwrap();
    reject(&target, &archive, "registered content");
    assert_eq!(target.read_blob(first_hash, 1024).unwrap(), first_bytes);
    assert_eq!(
        std::fs::read_dir(target.blob_root_for_tests())
            .unwrap()
            .count(),
        1
    );
    let existing_path = target
        .blob_root_for_tests()
        .join(format!("{first_hash}.blob"));
    std::fs::write(&existing_path, b"do not replace corrupt pre-existing data").unwrap();
    reject(&target, &fixture.archive, "different size");
    assert_eq!(
        std::fs::read(existing_path).unwrap(),
        b"do not replace corrupt pre-existing data"
    );
}

#[test]
fn restore_rejects_blob_registry_mismatch_and_oversized_json_rows() {
    let fixture = Fixture::new();
    let target = PostgresWorkbenchRepository::new_for_tests().unwrap();
    let archive = fixture.edit("registry-mismatch", |entries| {
        rows_edit(entries, "workbench_blobs", |rows| {
            let size = rows[0]["byte_len"].as_i64().unwrap();
            rows[0]["byte_len"] = (size + 1).into();
        })
    });
    reject(&target, &archive, "数据库登记");
    let archive = fixture.edit("large-row", |entries| {
        rows_edit(entries, "workbench_assistants", |rows| {
            rows[0]["name"] = "x".repeat(super::backup::MAX_ROW_BYTES as usize).into();
        })
    });
    reject(&target, &archive, "行大小");
}

#[test]
fn restore_rejects_duplicate_zip_entries_hidden_by_the_zip_name_index() {
    let fixture = Fixture::new();
    let target = PostgresWorkbenchRepository::new_for_tests().unwrap();
    let mut bytes = std::fs::read(&fixture.archive).unwrap();
    let original = format!("blobs/{}", fixture.manifest.blobs[0].hash).into_bytes();
    let duplicate = format!("blobs/{}", fixture.manifest.blobs[1].hash).into_bytes();
    let mut replaced = 0;
    for position in 0..bytes.len() - original.len() {
        if bytes[position..].starts_with(&original) {
            bytes[position..position + duplicate.len()].copy_from_slice(&duplicate);
            replaced += 1;
        }
    }
    assert_eq!(
        replaced, 2,
        "one local header and one central directory record"
    );
    let archive = fixture.directory.join("duplicate.zip");
    std::fs::write(&archive, bytes).unwrap();
    reject(&target, &archive, "重复条目");
}

#[test]
fn restore_commit_failure_preserves_files_until_registry_recovery() {
    let fixture = Fixture::new();
    let target = PostgresWorkbenchRepository::new_for_tests().unwrap();
    target.execute_for_tests("CREATE FUNCTION reject_restore_commit() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION 'restore commit fixture'; END $$;
        CREATE CONSTRAINT TRIGGER reject_restore_commit AFTER INSERT ON workbench_assistants DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION reject_restore_commit()").unwrap();
    assert!(target.restore_backup(&fixture.archive, VERSION).is_err());
    assert_empty(&target);
    assert_eq!(
        std::fs::read_dir(target.blob_root_for_tests())
            .unwrap()
            .count(),
        fixture.manifest.blobs.len()
    );
    target.recover_blobs().unwrap();
    assert_eq!(
        std::fs::read_dir(target.blob_root_for_tests())
            .unwrap()
            .count(),
        0
    );
}

#[test]
fn restore_rejects_forged_manifest_and_table_uncompressed_sizes() {
    let fixture = Fixture::new();
    let target = PostgresWorkbenchRepository::new_for_tests().unwrap();
    for (case, name) in [
        ("manifest-size", "manifest.json"),
        ("table-size", "tables/workbench_assistants.jsonl"),
    ] {
        let archive = fixture.edit(case, |_| {});
        let mut bytes = std::fs::read(&archive).unwrap();
        let position = (0..bytes.len().saturating_sub(46 + name.len()))
            .find(|&position| {
                bytes[position..].starts_with(b"PK\x01\x02")
                    && bytes[position + 46..].starts_with(name.as_bytes())
            })
            .unwrap();
        let declared = u32::from_le_bytes(bytes[position + 24..position + 28].try_into().unwrap());
        assert!(declared > 1 && declared < u32::MAX);
        bytes[position + 24..position + 28].copy_from_slice(&1u32.to_le_bytes());
        std::fs::write(&archive, bytes).unwrap();
        assert!(
            target.restore_backup(&archive, VERSION).is_err(),
            "accepted forged {name} size"
        );
        assert_empty(&target);
    }
}

#[test]
fn restore_round_trip_accepts_maximum_note_with_worst_case_json_escaping() {
    let fixture = Fixture::new();
    // Every control byte becomes six JSON bytes, and the revision stores both
    // extracted_text and pages[].text. A valid 2 MiB note exceeds 24 MiB JSON.
    let text = "\u{1}".repeat(crate::interface::stardust_resources::MAX_TEXT_BYTES);
    let (record, extracted) = note("max-note", &text);
    crate::domain::stardust::resources::check_note(&text).unwrap();
    crate::domain::stardust::resources::validate_extracted(&extracted, text.len()).unwrap();
    fixture
        .repository
        .create_resource(&record, &extracted, None)
        .unwrap();
    let archive_path = fixture.directory.join("max-note.zip");
    fixture
        .repository
        .write_backup(&archive_path, VERSION)
        .unwrap();
    let mut archive = zip::ZipArchive::new(std::fs::File::open(&archive_path).unwrap()).unwrap();
    assert!(
        archive
            .by_name("tables/workbench_resource_revisions.jsonl")
            .unwrap()
            .size()
            > 24 * 1024 * 1024
    );
    let restored = PostgresWorkbenchRepository::new_for_tests().unwrap();
    restored.restore_backup(&archive_path, VERSION).unwrap();
    let sql = "SELECT md5(row_to_json(t)::text) FROM workbench_resource_revisions t WHERE resource_id='max-note'";
    let original: String = fixture
        .repository
        .database
        .connection()
        .unwrap()
        .query_one(sql, &[])
        .unwrap()
        .get(0);
    let recovered: String = restored
        .database
        .connection()
        .unwrap()
        .query_one(sql, &[])
        .unwrap()
        .get(0);
    assert_eq!(original, recovered);
}

#[test]
fn restore_compatible_export_refuses_oversized_rows_and_blobs_without_publishing() {
    let fixture = Fixture::new();
    fixture
        .repository
        .execute_for_tests(&format!(
            "UPDATE workbench_blobs SET byte_len={}",
            super::backup::MAX_BLOB_BYTES + 1
        ))
        .unwrap();
    let path = fixture.directory.join("oversized-blob.zip");
    assert!(fixture
        .repository
        .write_backup(&path, VERSION)
        .unwrap_err()
        .to_string()
        .contains("blob 超过 8 GiB"));
    assert!(!path.exists());
    assert!(!fixture
        .directory
        .join("oversized-blob.zip.partial")
        .exists());
    fixture
        .repository
        .execute_for_tests(&format!(
            "UPDATE workbench_assistants SET name=repeat('x',{})",
            super::backup::MAX_ROW_BYTES
        ))
        .unwrap();
    let path = fixture.directory.join("oversized-row.zip");
    assert!(fixture
        .repository
        .write_backup(&path, VERSION)
        .unwrap_err()
        .to_string()
        .contains("单行超过 32 MiB"));
    assert!(!path.exists());
    assert!(!fixture.directory.join("oversized-row.zip.partial").exists());
}
