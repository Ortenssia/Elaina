//! Content-addressed blob storage. Bytes live in `<root>/<sha256>.blob`, are
//! written through a temporary file and rename, and are verified against their
//! hash on every read. Which blobs are live is decided by the caller's registry
//! (`postgres_workbench/blobs.rs`); this module only moves files.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::{AppError, Result};

pub struct BlobStore {
    root: PathBuf,
    ephemeral: bool,
}

/// A blob file moved aside by a release. `finish` deletes it once the registry
/// change has committed; `restore` puts it back when that change failed.
pub struct StagedRemoval {
    blob: PathBuf,
    staged: PathBuf,
}

/// A file created during restore, removed on failure until the database commits.
/// Pre-existing, verified files never acquire a removal guard.
pub struct RestoredBlob {
    created: Option<PathBuf>,
}

impl RestoredBlob {
    pub fn keep(mut self) {
        self.created = None;
    }
}

impl Drop for RestoredBlob {
    fn drop(&mut self) {
        if let Some(path) = &self.created {
            if let Err(error) = std::fs::remove_file(path) {
                tracing::warn!(
                    "Cannot clean up failed blob restore {}: {error}",
                    path.display()
                );
            }
        }
    }
}

impl StagedRemoval {
    pub fn finish(self) -> Result<()> {
        Ok(std::fs::remove_file(&self.staged)?)
    }

    pub fn restore(self) -> Result<()> {
        Ok(std::fs::rename(&self.staged, &self.blob)?)
    }
}

/// A file in the store directory, as recovery sees it. Names that do not
/// follow the store's patterns are not listed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BlobEntry {
    Blob {
        hash: String,
        len: u64,
    },
    /// Moved aside by a release that may not have committed.
    Staged {
        hash: String,
        path: PathBuf,
    },
    /// Temporary file of an interrupted write.
    Abandoned {
        path: PathBuf,
    },
}

impl BlobStore {
    pub fn open(root: impl AsRef<Path>) -> Result<Self> {
        let root = root.as_ref().to_path_buf();
        std::fs::create_dir_all(&root)?;
        let metadata = std::fs::symlink_metadata(&root)?;
        if !metadata.is_dir() || metadata.file_type().is_symlink() {
            return Err(AppError::Config(format!(
                "Blob store {} is not a plain directory",
                root.display()
            )));
        }
        Ok(Self {
            root,
            ephemeral: false,
        })
    }

    /// A store in a fresh temporary directory that is removed on drop.
    #[cfg(test)]
    pub fn ephemeral() -> Result<Self> {
        let mut store =
            Self::open(std::env::temp_dir().join(crate::interface::new_protocol_id("blob-store")))?;
        store.ephemeral = true;
        Ok(store)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Stores `bytes` and returns their hash. Existing content with the same
    /// hash is verified instead of rewritten.
    pub fn put(&self, bytes: &[u8]) -> Result<String> {
        let hash = content_hash(bytes);
        let path = self.path(&hash)?;
        if path.exists() {
            if self.get(&hash, bytes.len())? != bytes {
                return Err(AppError::Config(format!("Stored blob {hash} is corrupt")));
            }
            return Ok(hash);
        }
        let temp = self.root.join(format!(
            "{hash}.{}.tmp",
            crate::interface::new_protocol_id("blob")
        ));
        let written = (|| -> std::io::Result<()> {
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&temp)?;
            file.write_all(bytes)?;
            file.sync_all()?;
            drop(file);
            // Identical content may already have landed concurrently; replacing
            // it with the same bytes is harmless.
            std::fs::rename(&temp, &path)
        })();
        if written.is_err() {
            let _ = std::fs::remove_file(&temp);
        }
        written?;
        Ok(hash)
    }

    /// Reads a blob of at most `limit` bytes and verifies its hash.
    pub fn get(&self, hash: &str, limit: usize) -> Result<Vec<u8>> {
        let path = self.path(hash)?;
        let metadata = std::fs::symlink_metadata(&path)?;
        if !metadata.is_file() || metadata.file_type().is_symlink() || metadata.len() > limit as u64
        {
            return Err(AppError::Config(format!(
                "Blob {hash} is missing, not a file or larger than {limit} bytes"
            )));
        }
        let mut bytes = Vec::new();
        std::fs::File::open(&path)?
            .take(limit as u64 + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() > limit || content_hash(&bytes) != hash {
            return Err(AppError::Config(format!(
                "Blob {hash} does not match its hash"
            )));
        }
        Ok(bytes)
    }

    /// Opens a blob file for streaming. Unlike `get` it does not verify the
    /// content; the reader hashes what it reads.
    pub fn open_file(&self, hash: &str) -> Result<std::fs::File> {
        let path = self.path(hash)?;
        let metadata = std::fs::symlink_metadata(&path)?;
        if !metadata.is_file() || metadata.file_type().is_symlink() {
            return Err(AppError::Config(format!(
                "Blob {hash} is missing or not a file"
            )));
        }
        Ok(std::fs::File::open(&path)?)
    }

    /// Streams and verifies an archive blob, then installs it without replacing
    /// any existing file. The caller must hold the blob registry's write lock.
    /// Publication uses create_new on all platforms; the exclusive registry
    /// lock prevents readers from referring to the file until commit.
    pub fn restore_file(
        &self,
        hash: &str,
        byte_len: u64,
        reader: &mut impl Read,
    ) -> Result<RestoredBlob> {
        let path = self.path(hash)?;
        let temp = self.root.join(format!(
            "{hash}.{}.tmp",
            crate::interface::new_protocol_id("blob")
        ));
        let mut temp_guard = RestoredBlob { created: None };
        let mut file = std::fs::File::create_new(&temp)?;
        temp_guard.created = Some(temp.clone());
        let mut hasher = Sha256::new();
        let mut copied = 0u64;
        let mut buffer = [0u8; 64 * 1024];
        loop {
            let read = reader.read(&mut buffer)?;
            if read == 0 {
                break;
            }
            copied = copied
                .checked_add(read as u64)
                .ok_or_else(|| AppError::Config("Blob size overflow".into()))?;
            if copied > byte_len {
                return Err(AppError::Config(format!(
                    "Blob {hash} exceeds its registered size"
                )));
            }
            hasher.update(&buffer[..read]);
            file.write_all(&buffer[..read])?;
        }
        if copied != byte_len || format!("{:x}", hasher.finalize()) != hash {
            return Err(AppError::Config(format!(
                "Blob {hash} does not match its registered content"
            )));
        }
        file.sync_all()?;
        drop(file);
        let mut restored = RestoredBlob { created: None };
        match std::fs::File::create_new(&path) {
            Ok(mut destination) => {
                restored.created = Some(path);
                let mut source = std::fs::File::open(&temp)?;
                std::io::copy(&mut source, &mut destination)?;
                destination.sync_all()?;
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                let mut existing = self.open_file(hash)?;
                if existing.metadata()?.len() != byte_len {
                    return Err(AppError::Config(format!(
                        "Stored blob {hash} has a different size"
                    )));
                }
                let mut hasher = Sha256::new();
                let mut read_bytes = 0u64;
                loop {
                    let read = existing.read(&mut buffer)?;
                    if read == 0 {
                        break;
                    }
                    read_bytes += read as u64;
                    if read_bytes > byte_len {
                        return Err(AppError::Config(format!(
                            "Stored blob {hash} changed during restore"
                        )));
                    }
                    hasher.update(&buffer[..read]);
                }
                if read_bytes != byte_len || format!("{:x}", hasher.finalize()) != hash {
                    return Err(AppError::Config(format!("Stored blob {hash} is corrupt")));
                }
            }
            Err(error) => return Err(error.into()),
        }
        drop(temp_guard);
        Ok(restored)
    }

    /// Moves a blob aside; `None` when it does not exist.
    pub fn stage_removal(&self, hash: &str) -> Result<Option<StagedRemoval>> {
        let blob = self.path(hash)?;
        let staged = self.root.join(format!(
            "{hash}.{}.staged",
            crate::interface::new_protocol_id("release")
        ));
        match std::fs::rename(&blob, &staged) {
            Ok(()) => Ok(Some(StagedRemoval { blob, staged })),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    /// Deletes a blob if it exists.
    pub fn remove(&self, hash: &str) -> Result<()> {
        remove_if_present(&self.path(hash)?)
    }

    /// Settles a staged file found by `entries`: put back when its blob is
    /// still registered (and missing), deleted otherwise.
    pub fn settle_staged(&self, hash: &str, staged: &Path, registered: bool) -> Result<()> {
        let blob = self.path(hash)?;
        if registered && !blob.exists() {
            Ok(std::fs::rename(staged, blob)?)
        } else {
            remove_if_present(staged)
        }
    }

    /// Deletes a staged or abandoned file found by `entries`.
    pub fn discard(&self, path: &Path) -> Result<()> {
        if path.parent() != Some(self.root.as_path()) {
            return Err(AppError::Config("Path is outside the blob store".into()));
        }
        remove_if_present(path)
    }

    /// Blob, staged and abandoned files. Fails on a store-named entry that is
    /// not a regular file.
    pub fn entries(&self) -> Result<Vec<BlobEntry>> {
        let mut entries = Vec::new();
        for entry in std::fs::read_dir(&self.root)? {
            let entry = entry?;
            let name = entry.file_name();
            let Some((hash, rest)) = name.to_str().and_then(|name| name.split_once('.')) else {
                continue;
            };
            if !valid_hash(hash) {
                continue;
            }
            let kind = if rest == "blob" {
                0
            } else if owned_id(rest, "blob_", ".tmp") {
                1
            } else if owned_id(rest, "release_", ".staged") {
                2
            } else {
                continue;
            };
            let metadata = std::fs::symlink_metadata(entry.path())?;
            if !metadata.is_file() || metadata.file_type().is_symlink() {
                return Err(AppError::Config(format!(
                    "Blob store entry {} is not a regular file",
                    entry.path().display()
                )));
            }
            entries.push(match kind {
                0 => BlobEntry::Blob {
                    hash: hash.into(),
                    len: metadata.len(),
                },
                1 => BlobEntry::Abandoned { path: entry.path() },
                _ => BlobEntry::Staged {
                    hash: hash.into(),
                    path: entry.path(),
                },
            });
        }
        Ok(entries)
    }

    fn path(&self, hash: &str) -> Result<PathBuf> {
        if !valid_hash(hash) {
            return Err(AppError::Parse("Invalid blob content hash".into()));
        }
        Ok(self.root.join(format!("{hash}.blob")))
    }
}

impl Drop for BlobStore {
    fn drop(&mut self) {
        if self.ephemeral {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }
}

/// Lowercase hexadecimal SHA-256.
pub fn content_hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

pub fn valid_hash(hash: &str) -> bool {
    hash.len() == 64
        && hash
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

/// Matches `<prefix><millis>_<sequence><suffix>`, the protocol-id shape the
/// store itself writes.
fn owned_id(name: &str, prefix: &str, suffix: &str) -> bool {
    let Some(id) = name
        .strip_prefix(prefix)
        .and_then(|rest| rest.strip_suffix(suffix))
    else {
        return false;
    };
    id.split_once('_').is_some_and(|(millis, sequence)| {
        !millis.is_empty()
            && !sequence.is_empty()
            && millis.bytes().all(|b| b.is_ascii_digit())
            && sequence.bytes().all(|b| b.is_ascii_digit())
    })
}

fn remove_if_present(path: &Path) -> Result<()> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn put_is_idempotent_and_get_verifies_content() {
        let store = BlobStore::ephemeral().unwrap();
        let hash = store.put(b"original bytes").unwrap();
        assert_eq!(hash, content_hash(b"original bytes"));
        assert_eq!(store.put(b"original bytes").unwrap(), hash);
        assert_eq!(store.get(&hash, 1024).unwrap(), b"original bytes");
        assert_eq!(std::fs::read_dir(store.root()).unwrap().count(), 1);
        assert!(store.get(&hash, 4).is_err(), "read bound ignored");
        std::fs::write(store.root().join(format!("{hash}.blob")), b"tampered bytes").unwrap();
        assert!(store.get(&hash, 1024).is_err());
        assert!(
            store.put(b"original bytes").is_err(),
            "corrupt blob accepted"
        );
    }

    #[test]
    fn invalid_or_missing_hashes_are_rejected() {
        let store = BlobStore::ephemeral().unwrap();
        assert!(store.get("../escape", 1024).is_err());
        assert!(store.get(&"A".repeat(64), 1024).is_err());
        assert!(store.get(&content_hash(b"never stored"), 1024).is_err());
    }

    #[test]
    fn a_file_in_place_of_the_root_is_rejected() {
        let path = std::env::temp_dir().join(crate::interface::new_protocol_id("blob-file"));
        std::fs::write(&path, b"not a directory").unwrap();
        assert!(BlobStore::open(&path).is_err());
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn staging_restores_or_finishes_and_entries_list_only_store_files() {
        let store = BlobStore::ephemeral().unwrap();
        let kept = store.put(b"kept").unwrap();
        let staged = store.stage_removal(&kept).unwrap().unwrap();
        assert!(store.get(&kept, 64).is_err());
        staged.restore().unwrap();
        assert_eq!(store.get(&kept, 64).unwrap(), b"kept");
        let gone = store.put(b"gone").unwrap();
        store
            .stage_removal(&gone)
            .unwrap()
            .unwrap()
            .finish()
            .unwrap();
        assert!(store.stage_removal(&gone).unwrap().is_none());
        let abandoned = store.root().join(format!("{gone}.blob_1_2.tmp"));
        std::fs::write(&abandoned, b"partial").unwrap();
        let pending = store.root().join(format!("{gone}.release_3_4.staged"));
        std::fs::write(&pending, b"gone").unwrap();
        std::fs::write(store.root().join("notes.txt"), b"unrelated").unwrap();
        std::fs::write(store.root().join(format!("{gone}.blob_x.tmp")), b"foreign").unwrap();
        let mut entries = store.entries().unwrap();
        entries.sort_by_key(|entry| format!("{entry:?}"));
        assert_eq!(entries.len(), 3);
        assert!(entries.contains(&BlobEntry::Blob {
            hash: kept.clone(),
            len: 4
        }));
        assert!(entries.contains(&BlobEntry::Abandoned { path: abandoned }));
        assert!(entries.contains(&BlobEntry::Staged {
            hash: gone.clone(),
            path: pending.clone()
        }));
        store.settle_staged(&gone, &pending, true).unwrap();
        assert_eq!(store.get(&gone, 64).unwrap(), b"gone");
        assert!(store.discard(Path::new("elsewhere.tmp")).is_err());
    }
}
