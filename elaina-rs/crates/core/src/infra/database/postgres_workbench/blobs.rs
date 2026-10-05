//! The shared blob registry. Each live file in the blob store has one
//! `workbench_blobs` row, and rows that use a blob reference that row by
//! foreign key. A writer registers the blob inside the transaction that adds
//! its reference and writes the file while holding the row, so a concurrent
//! release or recovery either finishes first (the writer then re-creates the
//! file) or waits until the writer's transaction ends.

use std::collections::HashSet;

use super::{to_i64, PostgresWorkbenchRepository};
use crate::infra::blob_store::{content_hash, BlobEntry, StagedRemoval};
use crate::infra::database::postgres::{PgExecutor, PgTransaction};
use crate::Result;

/// What attach-time recovery found and changed.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct BlobRecovery {
    /// Staged releases put back because their blob is still registered.
    pub restored: usize,
    /// Interrupted writes, finished releases and unregistered blob files.
    pub removed: usize,
    /// Registered blobs without a file; reads of them fail.
    pub missing: Vec<String>,
}

impl PostgresWorkbenchRepository {
    /// Reads a blob and verifies its hash.
    pub fn read_blob(&self, hash: &str, limit: usize) -> Result<Vec<u8>> {
        self.blobs.get(hash, limit)
    }

    /// Registers `bytes` for a reference `tx` is about to insert and returns
    /// their hash. The registry row stays locked until `tx` ends.
    pub(super) fn retain_blob(&self, tx: &mut PgTransaction<'_>, bytes: &[u8]) -> Result<String> {
        let hash = content_hash(bytes);
        // DO UPDATE (unlike DO NOTHING) locks an existing row, waiting for a
        // release that holds it; a row deleted meanwhile is inserted afresh.
        tx.execute(
            "INSERT INTO workbench_blobs (hash,byte_len,created_at) VALUES($1,$2,$3)
             ON CONFLICT (hash) DO UPDATE SET byte_len=EXCLUDED.byte_len",
            &[
                &hash,
                &to_i64(bytes.len() as u64)?,
                &chrono::Utc::now().to_rfc3339(),
            ],
        )?;
        self.blobs.put(bytes)?;
        Ok(hash)
    }

    /// Unregisters `hash` when nothing references it any more and stages its
    /// file. Call it in the transaction that removed a reference, then pass the
    /// result to `commit_release`. A writer of the same hash waits for the row.
    pub(super) fn release_blob(
        &self,
        tx: &mut PgTransaction<'_>,
        hash: &str,
    ) -> Result<Option<StagedRemoval>> {
        if tx
            .query_opt(
                "SELECT 1 FROM workbench_blobs WHERE hash=$1 FOR UPDATE",
                &[&hash],
            )?
            .is_none()
        {
            return Ok(None);
        }
        // Every table referencing workbench_blobs is listed here; the foreign
        // keys reject the delete if one is missed.
        let referenced = tx
            .query_opt(
                "SELECT 1 FROM workbench_resource_revisions WHERE blob_hash=$1
                 UNION ALL
                 SELECT 1 FROM workbench_drawing_jobs WHERE artifact_hash=$1
                 LIMIT 1",
                &[&hash],
            )?
            .is_some();
        if referenced {
            return Ok(None);
        }
        tx.execute("DELETE FROM workbench_blobs WHERE hash=$1", &[&hash])?;
        self.blobs.stage_removal(hash)
    }

    /// Commits `tx`, then deletes the staged file, or puts it back when the
    /// commit fails. A file left staged is settled by `recover_blobs`.
    pub(super) fn commit_release(
        &self,
        tx: PgTransaction<'_>,
        staged: Option<StagedRemoval>,
    ) -> Result<()> {
        match tx.commit() {
            Ok(()) => {
                if let Some(Err(error)) = staged.map(StagedRemoval::finish) {
                    tracing::warn!("A released blob stays staged until the next start: {error}");
                }
                Ok(())
            }
            Err(error) => {
                if let Some(staged) = staged {
                    staged.restore()?;
                }
                Err(error)
            }
        }
    }

    /// Settles the blob directory after a restart: interrupted writes are
    /// deleted, staged releases are put back or finished by registry state, and
    /// blob files without a registry row are deleted.
    pub fn recover_blobs(&self) -> Result<BlobRecovery> {
        let mut registered: HashSet<String> = self
            .database
            .connection()?
            .query("SELECT hash FROM workbench_blobs", &[])?
            .iter()
            .map(|row| row.get(0))
            .collect();
        let mut report = BlobRecovery::default();
        let mut present = HashSet::new();
        for entry in self.blobs.entries()? {
            match entry {
                BlobEntry::Abandoned { path } => {
                    self.blobs.discard(&path)?;
                    report.removed += 1;
                }
                BlobEntry::Staged { hash, path } => {
                    let kept = self.with_slot(&hash, |registered| {
                        self.blobs.settle_staged(&hash, &path, registered)?;
                        Ok(registered)
                    })?;
                    if kept {
                        report.restored += 1;
                        present.insert(hash);
                    } else {
                        report.removed += 1;
                    }
                }
                BlobEntry::Blob { hash, .. } if registered.contains(&hash) => {
                    present.insert(hash);
                }
                BlobEntry::Blob { hash, .. } => {
                    let kept = self.with_slot(&hash, |registered| {
                        if !registered {
                            self.blobs.remove(&hash)?;
                        }
                        Ok(registered)
                    })?;
                    if kept {
                        registered.insert(hash.clone());
                        present.insert(hash);
                    } else {
                        report.removed += 1;
                    }
                }
            }
        }
        report.missing = registered
            .into_iter()
            .filter(|hash| !present.contains(hash))
            .collect();
        report.missing.sort();
        Ok(report)
    }

    /// Holds the registry slot of `hash` while `settle` runs with whether the
    /// blob is registered, then releases it without changing the registry. A
    /// writer of the same hash waits meanwhile.
    fn with_slot<T>(&self, hash: &str, settle: impl FnOnce(bool) -> Result<T>) -> Result<T> {
        let mut connection = self.database.connection()?;
        let mut tx = connection.transaction()?;
        // Locks the row whether or not it existed; xmax = 0 marks the row this
        // statement inserted. The transaction is rolled back, so the inserted
        // placeholder never becomes visible.
        let inserted: bool = tx.query(
            "INSERT INTO workbench_blobs (hash,byte_len,created_at) VALUES($1,1,'')
             ON CONFLICT (hash) DO UPDATE SET byte_len=workbench_blobs.byte_len
             RETURNING xmax = 0",
            &[&hash],
        )?[0]
            .get(0);
        let output = settle(!inserted)?;
        drop(tx);
        Ok(output)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn registered(repository: &PostgresWorkbenchRepository, hash: &str) -> bool {
        repository
            .database
            .connection()
            .unwrap()
            .query_opt("SELECT 1 FROM workbench_blobs WHERE hash=$1", &[&hash])
            .unwrap()
            .is_some()
    }

    fn file(repository: &PostgresWorkbenchRepository, name: String) -> std::path::PathBuf {
        repository.blobs.root().join(name)
    }

    #[test]
    fn recovery_keeps_registered_blobs_and_settles_everything_else() {
        let repository = PostgresWorkbenchRepository::new_for_tests().unwrap();
        let mut connection = repository.database.connection().unwrap();
        let mut tx = connection.transaction().unwrap();
        let kept = repository.retain_blob(&mut tx, b"registered").unwrap();
        let staged_kept = repository.retain_blob(&mut tx, b"staged but registered").unwrap();
        let lost = repository.retain_blob(&mut tx, b"registered without file").unwrap();
        tx.commit().unwrap();
        drop(connection);
        let orphan = repository.blobs.put(b"never registered").unwrap();
        let staged_gone = content_hash(b"staged release");
        std::fs::rename(
            file(&repository, format!("{staged_kept}.blob")),
            file(&repository, format!("{staged_kept}.release_1_1.staged")),
        )
        .unwrap();
        std::fs::write(
            file(&repository, format!("{staged_gone}.release_1_2.staged")),
            b"staged release",
        )
        .unwrap();
        std::fs::write(file(&repository, format!("{orphan}.blob_1_3.tmp")), b"part").unwrap();
        std::fs::remove_file(file(&repository, format!("{lost}.blob"))).unwrap();
        std::fs::write(file(&repository, "unrelated.txt".into()), b"kept").unwrap();

        let report = repository.recover_blobs().unwrap();
        assert_eq!(report.restored, 1);
        assert_eq!(report.removed, 3);
        assert_eq!(report.missing, vec![lost.clone()]);
        assert_eq!(repository.read_blob(&kept, 64).unwrap(), b"registered");
        assert_eq!(
            repository.read_blob(&staged_kept, 64).unwrap(),
            b"staged but registered"
        );
        assert!(repository.read_blob(&orphan, 64).is_err());
        assert!(!registered(&repository, &orphan), "recovery left its slot");
        let mut names: Vec<_> = std::fs::read_dir(repository.blobs.root())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        let mut expected = vec![
            format!("{kept}.blob"),
            format!("{staged_kept}.blob"),
            "unrelated.txt".to_string(),
        ];
        expected.sort();
        assert_eq!(names, expected);
        assert_eq!(repository.recover_blobs().unwrap().removed, 0);
    }

    #[test]
    fn recovery_waits_for_a_writer_and_keeps_what_it_commits() {
        let repository =
            std::sync::Arc::new(PostgresWorkbenchRepository::new_for_tests().unwrap());
        for commit in [true, false] {
            let bytes = format!("written while recovering, commit={commit}");
            let mut connection = repository.database.connection().unwrap();
            let mut tx = connection.transaction().unwrap();
            let hash = repository.retain_blob(&mut tx, bytes.as_bytes()).unwrap();
            let recovering = {
                let repository = repository.clone();
                std::thread::spawn(move || repository.recover_blobs().unwrap())
            };
            std::thread::sleep(std::time::Duration::from_millis(300));
            assert!(!recovering.is_finished(), "recovery did not wait for the writer");
            if commit {
                tx.commit().unwrap();
            } else {
                drop(tx);
            }
            drop(connection);
            let report = recovering.join().unwrap();
            assert_eq!(report.removed, usize::from(!commit));
            assert_eq!(registered(&repository, &hash), commit);
            assert_eq!(repository.read_blob(&hash, 1024).is_ok(), commit);
        }
    }
}
