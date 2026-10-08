//! Backup archives against isolated schemas: the plan matches the catalog,
//! and an archive matches the database it was written from.
use super::backup::*;
use super::chat::fixtures::{exchange, response, seeded, topic};
use super::resources::tests::{knowledge, note, reference};
use super::PostgresWorkbenchRepository;
use crate::domain::stardust::workbench::ChatResponseStatus;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::io::Read;

#[test]
fn the_plan_covers_every_workbench_table_and_foreign_key() {
    let repository = PostgresWorkbenchRepository::new_for_tests().unwrap();
    let mut connection = repository.database.connection().unwrap();
    let tables: HashSet<String> = connection
        .query(
            "SELECT tablename FROM pg_tables
             WHERE schemaname = current_schema() AND tablename LIKE 'workbench\\_%'",
            &[],
        )
        .unwrap()
        .iter()
        .map(|row| row.get(0))
        .collect();
    let planned: HashSet<String> = BACKUP_TABLES
        .iter()
        .map(|table| table.name.to_owned())
        .chain(SKIPPED_TABLES.iter().map(|name| (*name).to_owned()))
        .collect();
    assert_eq!(
        tables, planned,
        "a Workbench table is missing from the backup plan"
    );
    let position: HashMap<&str, usize> = BACKUP_TABLES
        .iter()
        .enumerate()
        .map(|(index, table)| (table.name, index))
        .collect();
    let keys = connection
        .query(
            "SELECT child.relname, parent.relname, array_agg(a.attname::text ORDER BY k.ord)
             FROM pg_constraint c
             JOIN pg_class child ON child.oid = c.conrelid
             JOIN pg_class parent ON parent.oid = c.confrelid
             CROSS JOIN LATERAL unnest(c.conkey) WITH ORDINALITY AS k(attnum, ord)
             JOIN pg_attribute a ON a.attrelid = c.conrelid AND a.attnum = k.attnum
             WHERE c.contype = 'f' AND child.relnamespace = current_schema()::regnamespace
               AND child.relname LIKE 'workbench\\_%'
             GROUP BY c.oid, child.relname, parent.relname",
            &[],
        )
        .unwrap();
    assert!(!keys.is_empty());
    for row in keys {
        let (child, parent, columns): (String, String, Vec<String>) =
            (row.get(0), row.get(1), row.get(2));
        if SKIPPED_TABLES.contains(&child.as_str()) {
            continue;
        }
        assert!(
            !SKIPPED_TABLES.contains(&parent.as_str()),
            "{child} needs skipped {parent}"
        );
        let rule = BACKUP_TABLES[position[child.as_str()]];
        let handled = columns.len() == 1
            && (rule.fill_after.contains(&columns[0].as_str())
                || child == parent && rule.parents_first == Some(columns[0].as_str()));
        assert!(
            handled || child != parent && position[parent.as_str()] < position[child.as_str()],
            "{child}({columns:?}) -> {parent} is not covered by the plan"
        );
    }
}

fn read_entry(archive: &mut zip::ZipArchive<std::fs::File>, name: &str) -> Vec<u8> {
    let mut bytes = vec![];
    archive
        .by_name(name)
        .unwrap()
        .read_to_end(&mut bytes)
        .unwrap();
    bytes
}

#[test]
fn an_archive_holds_the_tables_and_blobs_it_lists() {
    let repository = seeded();
    let mut tree = topic(
        "t1",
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
    tree.exchanges[0].selected_response_id = Some("r1".into());
    tree.exchanges[0].responses[0].selected_exchange_id = Some("e2".into());
    tree.selected_root_id = Some("e1".into());
    repository.insert_topic(&tree).unwrap();
    let (record, extracted) = note("n1", "alpha line\nbeta line");
    repository
        .create_resource(&record, &extracted, None)
        .unwrap();
    repository
        .create_knowledge(&knowledge("kb1", vec![reference("n1")]))
        .unwrap();
    let blob = {
        let mut connection = repository.database.connection().unwrap();
        let mut tx = connection.transaction().unwrap();
        let hash = repository.retain_blob(&mut tx, b"original bytes").unwrap();
        tx.commit().unwrap();
        hash
    };

    let directory = std::env::temp_dir().join(crate::interface::new_protocol_id("backup_test"));
    std::fs::create_dir_all(&directory).unwrap();
    let path = directory.join("archive.zip");
    let manifest = repository.write_backup(&path, "9.9.9").unwrap();
    assert!(
        repository.write_backup(&path, "9.9.9").is_err(),
        "an existing archive is kept"
    );
    assert_eq!(
        std::fs::read_dir(&directory).unwrap().count(),
        1,
        "no partial file remains"
    );

    assert_eq!(
        (manifest.format.as_str(), manifest.version),
        (BACKUP_FORMAT, BACKUP_VERSION)
    );
    assert_eq!(manifest.app_version, "9.9.9");
    assert_eq!(manifest.skipped, ["workbench_chunk_embeddings"]);
    assert!(manifest
        .migrations
        .iter()
        .any(|id| id == "0019_workbench_chunk_embedding_bytes"));
    let counts: HashMap<String, u64> = repository
        .backup_row_counts()
        .unwrap()
        .into_iter()
        .collect();
    let mut archive = zip::ZipArchive::new(std::fs::File::open(&path).unwrap()).unwrap();
    for table in &manifest.tables {
        assert_eq!(table.rows, counts[&table.name], "{}", table.name);
        let bytes = read_entry(&mut archive, &format!("tables/{}.jsonl", table.name));
        assert_eq!(format!("{:x}", Sha256::digest(&bytes)), table.sha256);
        let lines: Vec<serde_json::Value> = String::from_utf8(bytes)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(lines.len() as u64, table.rows);
    }
    assert_eq!(counts["workbench_messages"], 5);
    assert!(counts["workbench_resource_chunks"] >= 1 && counts["workbench_knowledge_members"] == 1);
    assert_eq!(
        manifest.blobs,
        [BlobManifest {
            hash: blob.clone(),
            byte_len: 14
        }]
    );
    assert_eq!(
        read_entry(&mut archive, &format!("blobs/{blob}")),
        b"original bytes"
    );
    let stored: BackupManifest =
        serde_json::from_slice(&read_entry(&mut archive, "manifest.json")).unwrap();
    assert_eq!(stored, manifest);
    assert!(archive
        .by_name("tables/workbench_chunk_embeddings.jsonl")
        .is_err());
    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn a_busy_backup_preserves_another_writers_partial_file() {
    let repository = PostgresWorkbenchRepository::new_for_tests().unwrap();
    let directory = std::env::temp_dir().join(crate::interface::new_protocol_id("backup_busy"));
    std::fs::create_dir_all(&directory).unwrap();
    let path = directory.join("archive.zip");
    let partial = directory.join("archive.zip.partial");
    std::fs::write(&partial, b"another writer owns this file").unwrap();
    assert!(repository.write_backup(&path, "9.9.9").is_err());
    assert_eq!(
        std::fs::read(&partial).unwrap(),
        b"another writer owns this file"
    );
    assert!(!path.exists());
    let _ = std::fs::remove_dir_all(directory);
}
