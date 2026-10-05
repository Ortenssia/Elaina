//! Content-addressed blob storage. Bytes live in `<root>/<sha256>.blob`, are
//! written through a temporary file and rename, and are verified against their
//! hash on every read. Callers keep metadata elsewhere; a blob that no record
//! references is collected explicitly, never on read.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::{AppError, Result};

pub struct BlobStore {
    root: PathBuf,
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
        Ok(Self { root })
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

    fn path(&self, hash: &str) -> Result<PathBuf> {
        if !valid_hash(hash) {
            return Err(AppError::Parse("Invalid blob content hash".into()));
        }
        Ok(self.root.join(format!("{hash}.blob")))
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

#[cfg(test)]
mod tests {
    use super::*;

    struct Dir(PathBuf);
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn store() -> (Dir, BlobStore) {
        let dir = Dir(std::env::temp_dir().join(crate::interface::new_protocol_id("blob-store")));
        let store = BlobStore::open(&dir.0).unwrap();
        (dir, store)
    }

    #[test]
    fn put_is_idempotent_and_get_verifies_content() {
        let (dir, store) = store();
        let hash = store.put(b"original bytes").unwrap();
        assert_eq!(hash, content_hash(b"original bytes"));
        assert_eq!(store.put(b"original bytes").unwrap(), hash);
        assert_eq!(store.get(&hash, 1024).unwrap(), b"original bytes");
        assert_eq!(std::fs::read_dir(&dir.0).unwrap().count(), 1);
        assert!(store.get(&hash, 4).is_err(), "read bound ignored");
        std::fs::write(dir.0.join(format!("{hash}.blob")), b"tampered bytes").unwrap();
        assert!(store.get(&hash, 1024).is_err());
        assert!(store.put(b"original bytes").is_err(), "corrupt blob accepted");
    }

    #[test]
    fn invalid_or_missing_hashes_are_rejected() {
        let (_dir, store) = store();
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
}
