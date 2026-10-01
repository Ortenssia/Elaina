//! Bounded immutable blobs and atomic copy-on-write Stardust resource catalog.
use crate::domain::stardust::resources::*;
use crate::{AppError, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashSet};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub(crate) const MAX_RESOURCES: usize = 256;
pub(crate) const MAX_RESOURCE_REVISIONS: usize = 32;
pub(crate) const MAX_KNOWLEDGE_BASES: usize = 64;
pub(crate) const MAX_KNOWLEDGE_REVISIONS: usize = 64;
pub(crate) const MAX_MEMBERS: usize = 128;
const MAX_TOTAL_REVISIONS: usize = 4096;
const MAX_CATALOG_BYTES: usize = 64 * 1024 * 1024;
const MAX_BLOB_QUOTA: u64 = 256 * 1024 * 1024;
const MAX_BLOB_FILES: usize = MAX_TOTAL_REVISIONS * 2;
pub(crate) const MAX_EXTRACTION_BYTES: usize = MAX_TEXT_BYTES * 12 + 65536;

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ResourceCatalog {
    schema_id: String,
    version: u32,
    pub resources: BTreeMap<String, ResourceRecord>,
    pub knowledge_bases: BTreeMap<String, KnowledgeRecord>,
}
impl Default for ResourceCatalog {
    fn default() -> Self {
        Self {
            schema_id: "elaina.stardust.resources.v1".into(),
            version: 1,
            resources: BTreeMap::new(),
            knowledge_bases: BTreeMap::new(),
        }
    }
}
pub struct JsonStardustResourceStore {
    root: PathBuf,
    catalog: Mutex<ResourceCatalog>,
}
impl JsonStardustResourceStore {
    /// `root` is the injected resources directory, not the project root.
    pub fn open(root: impl AsRef<Path>) -> Result<Self> {
        let root = root.as_ref().to_path_buf();
        std::fs::create_dir_all(root.join("blobs"))?;
        let path = root.join("catalog.json");
        let catalog = match std::fs::symlink_metadata(&path) {
            Ok(_) => serde_json::from_slice(&read_bounded(&path, MAX_CATALOG_BYTES)?)?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                ResourceCatalog::default()
            }
            Err(error) => return Err(error.into()),
        };
        validate_catalog(&catalog)?;
        let store = Self {
            root,
            catalog: Mutex::new(catalog),
        };
        store.blob_usage()?;
        Ok(store)
    }
    pub(crate) fn snapshot(&self) -> Result<ResourceCatalog> {
        Ok(self.catalog.lock().map_err(poisoned)?.clone())
    }
    pub(crate) fn transact<T>(
        &self,
        blobs: &[(String, Vec<u8>)],
        update: impl FnOnce(&mut ResourceCatalog) -> Result<T>,
    ) -> Result<T> {
        let mut guard = self.catalog.lock().map_err(poisoned)?;
        let mut next = guard.clone();
        let output = update(&mut next)?;
        validate_catalog(&next)?;
        let bytes = serde_json::to_vec(&next)?;
        if bytes.len() > MAX_CATALOG_BYTES {
            return Err(bounds("Resource catalog exceeds 64 MiB"));
        }
        let (mut usage, mut files) = self.blob_usage()?;
        let mut unique = BTreeMap::new();
        for (hash, bytes) in blobs {
            if !valid_hash(hash)
                || content_hash(bytes) != *hash
                || bytes.len() > MAX_EXTRACTION_BYTES
            {
                return Err(bounds("Invalid or oversized immutable resource blob"));
            }
            if let Some(previous) = unique.insert(hash.clone(), bytes) {
                if previous != bytes {
                    return Err(bounds("Ambiguous resource blob hash"));
                }
            }
        }
        let mut missing = Vec::new();
        for (hash, bytes) in unique {
            let path = self.blob_path(&hash)?;
            if path.exists() {
                if self.read_blob(&hash, MAX_EXTRACTION_BYTES)? != *bytes {
                    return Err(bounds("Existing immutable resource blob is corrupt"));
                }
            } else {
                usage = usage
                    .checked_add(bytes.len() as u64)
                    .ok_or_else(|| bounds("Blob quota overflow"))?;
                files += 1;
                missing.push((path, bytes));
            }
        }
        if usage > MAX_BLOB_QUOTA || files > MAX_BLOB_FILES {
            return Err(bounds("Resource blob quota exceeds 256 MiB or the blob count limit; existing data was retained"));
        }
        let mut created = Vec::new();
        let persist = (|| -> Result<()> {
            for (path, data) in missing {
                atomic_write(&path, data, false)?;
                created.push(path);
            }
            atomic_write(&self.root.join("catalog.json"), &bytes, true)?;
            Ok(())
        })();
        if let Err(error) = persist {
            for path in created {
                let _ = std::fs::remove_file(path);
            }
            return Err(error);
        }
        *guard = next;
        Ok(output)
    }
    pub(crate) fn read_blob(&self, hash: &str, limit: usize) -> Result<Vec<u8>> {
        let bytes = read_bounded(&self.blob_path(hash)?, limit)?;
        if content_hash(&bytes) != hash {
            return Err(bounds("Immutable resource blob hash mismatch"));
        }
        Ok(bytes)
    }
    fn blob_path(&self, hash: &str) -> Result<PathBuf> {
        if !valid_hash(hash) {
            return Err(bounds("Invalid resource content hash"));
        }
        Ok(self.root.join("blobs").join(format!("{hash}.blob")))
    }
    fn blob_usage(&self) -> Result<(u64, usize)> {
        let mut bytes = 0u64;
        let mut files = 0usize;
        for entry in std::fs::read_dir(self.root.join("blobs"))? {
            let entry = entry?;
            let metadata = std::fs::symlink_metadata(entry.path())?;
            if !metadata.is_file() || metadata.file_type().is_symlink() {
                return Err(bounds("Resource blob directory contains an invalid entry"));
            }
            files += 1;
            bytes = bytes
                .checked_add(metadata.len())
                .ok_or_else(|| bounds("Blob quota overflow"))?;
            if bytes > MAX_BLOB_QUOTA || files > MAX_BLOB_FILES {
                return Err(bounds("Existing resource blob quota exceeds its bounds"));
            }
        }
        Ok((bytes, files))
    }
}
pub(crate) fn content_hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn valid_hash(hash: &str) -> bool {
    hash.len() == 64
        && hash
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}
fn read_bounded(path: &Path, limit: usize) -> Result<Vec<u8>> {
    let metadata = std::fs::symlink_metadata(path)?;
    if !metadata.is_file() || metadata.file_type().is_symlink() || metadata.len() > limit as u64 {
        return Err(bounds("Resource file is invalid or exceeds its read bound"));
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take((limit + 1) as u64)
        .read_to_end(&mut bytes)?;
    if bytes.len() > limit {
        return Err(bounds("Resource file grew beyond its read bound"));
    }
    Ok(bytes)
}
fn validate_catalog(catalog: &ResourceCatalog) -> Result<()> {
    if catalog.schema_id != "elaina.stardust.resources.v1"
        || catalog.version != 1
        || catalog.resources.len() > MAX_RESOURCES
        || catalog.knowledge_bases.len() > MAX_KNOWLEDGE_BASES
    {
        return Err(bounds("Unsupported or oversized resource catalog"));
    }
    let mut total = 0usize;
    for (id, resource) in &catalog.resources {
        if id != &resource.id
            || id.is_empty()
            || id.len() > 128
            || !valid_name(&resource.display_name)
            || resource.revisions.is_empty()
            || resource.revisions.len() > MAX_RESOURCE_REVISIONS
            || resource.current_revision != resource.revisions.len() as u64
        {
            return Err(bounds(
                "Invalid resource identity, name or revision history",
            ));
        }
        total += resource.revisions.len();
        for (index, revision) in resource.revisions.iter().enumerate() {
            if revision.resource_id != *id
                || revision.revision != index as u64 + 1
                || !valid_name(&revision.display_name)
                || !valid_hash(&revision.content_hash)
                || revision.text_hash.as_ref().is_some_and(|h| !valid_hash(h))
                || revision.text_chars > MAX_TEXT_BYTES
                || revision.page_count > 200
                || revision.byte_len
                    > match resource.kind {
                        ResourceKind::Image => MAX_IMAGE_BYTES,
                        ResourceKind::Note => MAX_TEXT_BYTES,
                        ResourceKind::Document => MAX_DOCUMENT_BYTES,
                    }
                || revision.mime_type.len() > 128
                || revision.mime_type.is_empty()
            {
                return Err(bounds("Invalid immutable resource revision"));
            }
            if (resource.kind == ResourceKind::Image) != revision.image.is_some()
                || (resource.kind != ResourceKind::Image) != revision.text_hash.is_some()
            {
                return Err(bounds("Resource revision kind/content mismatch"));
            }
            let valid_mime = match resource.kind {
                ResourceKind::Image => {
                    matches!(
                        revision.mime_type.as_str(),
                        "image/png" | "image/jpeg" | "image/webp"
                    ) && revision.text_chars == 0
                        && revision.page_count == 0
                        && revision
                            .image
                            .as_ref()
                            .is_some_and(|image| image.width > 0 && image.height > 0)
                }
                ResourceKind::Note => {
                    revision.mime_type == "text/markdown"
                        && revision.text_chars > 0
                        && revision.page_count == 1
                }
                ResourceKind::Document => matches!(
                    revision.mime_type.as_str(),
                    "text/plain"
                        | "text/markdown"
                        | "application/pdf"
                        | "application/vnd.openxmlformats-officedocument.wordprocessingml.document"
                ) && revision.text_chars > 0
                    && revision.page_count > 0,
            };
            if !valid_mime {
                return Err(bounds("Resource MIME or text/image metadata is invalid"));
            }
        }
    }
    for (id, knowledge) in &catalog.knowledge_bases {
        if id != &knowledge.id
            || id.is_empty()
            || id.len() > 128
            || !valid_name(&knowledge.name)
            || knowledge.revisions.is_empty()
            || knowledge.revisions.len() > MAX_KNOWLEDGE_REVISIONS
            || knowledge.revision != knowledge.revisions.len() as u64
        {
            return Err(bounds("Invalid knowledge identity or revision history"));
        }
        total += knowledge.revisions.len();
        for (index, revision) in knowledge.revisions.iter().enumerate() {
            if revision.revision != index as u64 + 1 || revision.members.len() > MAX_MEMBERS {
                return Err(bounds("Invalid knowledge membership revision"));
            }
            let mut seen = HashSet::new();
            for member in &revision.members {
                let resource = catalog
                    .resources
                    .get(&member.id)
                    .ok_or_else(|| bounds("Knowledge member resource is missing"))?;
                if resource.kind == ResourceKind::Image
                    || member.revision == 0
                    || member.revision > resource.current_revision
                    || !seen.insert(member.id.as_str())
                {
                    return Err(bounds("Invalid or duplicate knowledge member"));
                }
                if !knowledge.deleted && index + 1 == knowledge.revisions.len() && resource.deleted
                {
                    return Err(bounds(
                        "Current knowledge membership contains a deleted source",
                    ));
                }
            }
        }
    }
    if total > MAX_TOTAL_REVISIONS {
        return Err(bounds("Resource revision quota exceeded"));
    }
    Ok(())
}
pub(crate) fn valid_name(name: &str) -> bool {
    !name.trim().is_empty() && name.chars().count() <= 200 && !name.chars().any(char::is_control)
}
fn bounds(message: &str) -> AppError {
    AppError::Config(message.into())
}
fn poisoned<T>(_: std::sync::PoisonError<T>) -> AppError {
    AppError::Other("Resource catalog lock poisoned".into())
}
fn atomic_write(path: &Path, bytes: &[u8], replace: bool) -> Result<()> {
    let temp = path.with_extension(format!(
        "{}.tmp",
        crate::interface::new_protocol_id("resource-save")
    ));
    let result = (|| -> std::io::Result<()> {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        if !replace && path.exists() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::AlreadyExists,
                "Immutable blob already exists",
            ));
        }
        replace_file(&temp, path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    result.map_err(AppError::from)
}
#[cfg(not(target_os = "windows"))]
fn replace_file(temp: &Path, target: &Path) -> std::io::Result<()> {
    std::fs::rename(temp, target)
}
#[cfg(target_os = "windows")]
fn replace_file(temp: &Path, target: &Path) -> std::io::Result<()> {
    if !target.exists() {
        return std::fs::rename(temp, target);
    }
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    extern "system" {
        fn ReplaceFileW(
            target: *const u16,
            temp: *const u16,
            backup: *const u16,
            flags: u32,
            exclude: *mut c_void,
            reserved: *mut c_void,
        ) -> i32;
    }
    let target: Vec<_> = target
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let temp: Vec<_> = temp
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    if unsafe {
        ReplaceFileW(
            target.as_ptr(),
            temp.as_ptr(),
            std::ptr::null(),
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    } == 0
    {
        Err(std::io::Error::last_os_error())
    } else {
        Ok(())
    }
}
