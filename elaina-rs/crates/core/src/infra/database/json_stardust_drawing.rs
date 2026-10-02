//! Owned drawing jobs and immutable images; disk publication precedes cache publication.
use crate::interface::stardust_drawing::*;
use crate::{AppError, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::Mutex,
};
const MAX_CATALOG: usize = 32 * 1024 * 1024;
const MAX_IMAGE: usize = 16 * 1024 * 1024;
const MAX_BLOBS: u64 = 256 * 1024 * 1024;
const MAX_JOBS: usize = 256;
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Catalog {
    schema_id: String,
    version: u32,
    jobs: BTreeMap<String, DrawingJob>,
}
impl Default for Catalog {
    fn default() -> Self {
        Self {
            schema_id: "elaina.stardust.drawing.v1".into(),
            version: 1,
            jobs: BTreeMap::new(),
        }
    }
}
pub struct JsonStardustDrawingStore {
    root: PathBuf,
    catalog: Mutex<Catalog>,
}
impl JsonStardustDrawingStore {
    pub fn open(root: impl AsRef<Path>) -> Result<Self> {
        let root = root.as_ref().to_path_buf();
        std::fs::create_dir_all(root.join("artifacts"))?;
        regular_directory(&root)?;
        regular_directory(&root.join("artifacts"))?;
        let path = root.join("jobs.json");
        let mut catalog: Catalog = match std::fs::symlink_metadata(&path) {
            Ok(_) => serde_json::from_slice(&read_bounded(&path, MAX_CATALOG)?)?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Catalog::default(),
            Err(e) => return Err(e.into()),
        };
        validate(&catalog)?;
        recover_publications(&root)?;
        recover_deletions(&root, &catalog)?;
        let mut recovered = false;
        for job in catalog.jobs.values_mut().filter(|j| j.status.is_active()) {
            job.status = DrawingStatus::Interrupted;
            job.error=Some("The application stopped before this drawing completed. Retry explicitly to create a new job.".into());
            advance(job)?;
            recovered = true;
        }
        let store = Self {
            root,
            catalog: Mutex::new(catalog),
        };
        store.usage()?;
        {
            let guard = store.catalog.lock().map_err(poisoned)?;
            let mut checked = std::collections::HashSet::new();
            for artifact in guard.jobs.values().filter_map(|job| job.artifact.as_ref()) {
                if checked.insert(artifact.content_hash.clone()) {
                    let bytes =
                        read_bounded(&store.artifact_path(&artifact.content_hash)?, MAX_IMAGE)?;
                    if hash(&bytes) != artifact.content_hash || bytes.len() != artifact.byte_len {
                        return Err(invalid("Stored drawing artifact hash/size mismatch"));
                    }
                }
            }
            if recovered {
                store.flush(&guard)?;
            }
        }
        Ok(store)
    }
    pub fn list(&self) -> Result<Vec<DrawingJob>> {
        let mut jobs: Vec<_> = self
            .catalog
            .lock()
            .map_err(poisoned)?
            .jobs
            .values()
            .cloned()
            .collect();
        jobs.sort_by(|a, b| b.updated_at.cmp(&a.updated_at).then(a.id.cmp(&b.id)));
        Ok(jobs)
    }
    pub fn get(&self, id: &str) -> Result<DrawingJob> {
        self.catalog
            .lock()
            .map_err(poisoned)?
            .jobs
            .get(id)
            .cloned()
            .ok_or_else(|| missing(id))
    }
    pub fn create(&self, job: DrawingJob) -> Result<DrawingJob> {
        let mut guard = self.catalog.lock().map_err(poisoned)?;
        let mut next = guard.clone();
        if next.jobs.len() >= MAX_JOBS || next.jobs.contains_key(&job.id) {
            return Err(invalid("Drawing job limit or duplicate identity"));
        }
        next.jobs.insert(job.id.clone(), job.clone());
        self.flush(&next)?;
        *guard = next;
        Ok(job)
    }
    pub fn update(
        &self,
        id: &str,
        change: impl FnOnce(&mut DrawingJob) -> Result<()>,
    ) -> Result<DrawingJob> {
        let mut guard = self.catalog.lock().map_err(poisoned)?;
        let mut next = guard.clone();
        let job = next.jobs.get_mut(id).ok_or_else(|| missing(id))?;
        if !job.status.is_active() {
            return Err(invalid("Drawing job is already terminal"));
        }
        let previous = job.clone();
        change(job)?;
        if job.id != previous.id
            || job.workspace_id != previous.workspace_id
            || job.prompt != previous.prompt
            || job.route != previous.route
            || job.options != previous.options
            || job.created_at != previous.created_at
            || job.seq != previous.seq
            || job.revision != previous.revision
        {
            return Err(invalid("Drawing input and identity are immutable"));
        }
        advance(job)?;
        let result = job.clone();
        self.flush(&next)?;
        *guard = next;
        Ok(result)
    }
    pub fn complete(
        &self,
        id: &str,
        bytes: &[u8],
        artifact: DrawingArtifact,
    ) -> Result<DrawingJob> {
        if bytes.is_empty()
            || bytes.len() > MAX_IMAGE
            || hash(bytes) != artifact.content_hash
            || bytes.len() != artifact.byte_len
        {
            return Err(invalid("Invalid drawing artifact bytes"));
        }
        let mut guard = self.catalog.lock().map_err(poisoned)?;
        let mut next = guard.clone();
        let job = next.jobs.get_mut(id).ok_or_else(|| missing(id))?;
        if !job.status.is_active() {
            return Err(invalid("Drawing job is already terminal"));
        }
        job.status = DrawingStatus::Completed;
        job.error = None;
        job.artifact = Some(artifact.clone());
        advance(job)?;
        let result = job.clone();
        validate(&next)?;
        let (usage, count) = self.usage()?;
        let path = self.artifact_path(&artifact.content_hash)?;
        let exists = std::fs::symlink_metadata(&path).is_ok();
        if exists {
            if read_bounded(&path, MAX_IMAGE)? != bytes {
                return Err(invalid("Existing drawing artifact is corrupt"));
            }
        } else if usage
            .checked_add(bytes.len() as u64)
            .is_none_or(|n| n > MAX_BLOBS)
            || count >= MAX_JOBS
        {
            return Err(invalid(
                "Drawing artifact quota exceeds 256 MiB or 256 files",
            ));
        }
        if !exists {
            atomic_write(&path, bytes)?;
        }
        if let Err(e) = self.flush(&next) {
            if !exists {
                let _ = std::fs::remove_file(path);
            }
            return Err(e);
        }
        *guard = next;
        Ok(result)
    }
    pub fn read_image(&self, id: &str) -> Result<DrawingImage> {
        use base64::{engine::general_purpose::STANDARD, Engine};
        let guard = self.catalog.lock().map_err(poisoned)?;
        let job = guard.jobs.get(id).ok_or_else(|| missing(id))?;
        if job.status != DrawingStatus::Completed {
            return Err(invalid(
                "Drawing image is available only for a completed job",
            ));
        }
        let artifact = job
            .artifact
            .as_ref()
            .ok_or_else(|| invalid("Drawing image metadata missing"))?;
        let bytes = read_bounded(&self.artifact_path(&artifact.content_hash)?, MAX_IMAGE)?;
        if bytes.len() != artifact.byte_len || hash(&bytes) != artifact.content_hash {
            return Err(invalid("Drawing artifact hash/size mismatch"));
        }
        Ok(DrawingImage {
            job: job.clone(),
            original_base64: STANDARD.encode(bytes),
        })
    }
    pub fn delete(&self, id: &str) -> Result<bool> {
        let mut guard = self.catalog.lock().map_err(poisoned)?;
        let mut next = guard.clone();
        let Some(job) = next.jobs.remove(id) else {
            return Ok(false);
        };
        let artifact = job.artifact.filter(|artifact| {
            !next.jobs.values().any(|j| {
                j.artifact
                    .as_ref()
                    .is_some_and(|a| a.content_hash == artifact.content_hash)
            })
        });
        let staged = if let Some(artifact) = artifact {
            let path = self.artifact_path(&artifact.content_hash)?;
            let bytes = read_bounded(&path, MAX_IMAGE)?;
            if hash(&bytes) != artifact.content_hash {
                return Err(invalid("Drawing artifact is corrupt"));
            }
            let temp = self.root.join("artifacts").join(format!(
                "{}.{}.deleted",
                artifact.content_hash,
                crate::interface::new_protocol_id("drawing-delete")
            ));
            std::fs::rename(&path, &temp)?;
            Some((path, temp))
        } else {
            None
        };
        if let Err(error) = self.flush(&next) {
            if let Some((path, temp)) = &staged {
                std::fs::rename(temp, path).map_err(|restore| {
                    invalid(&format!(
                        "Drawing delete failed ({error}); artifact rollback failed ({restore})"
                    ))
                })?;
            }
            return Err(error);
        }
        if let Some((path, temp)) = staged {
            if let Err(error) = std::fs::remove_file(&temp) {
                self.flush(&guard).map_err(|restore| {
                    invalid(&format!(
                        "Drawing cleanup failed ({error}); catalog rollback failed ({restore})"
                    ))
                })?;
                std::fs::rename(&temp, &path)?;
                return Err(error.into());
            }
        }
        *guard = next;
        Ok(true)
    }
    fn artifact_path(&self, value: &str) -> Result<PathBuf> {
        if !valid_hash(value) {
            return Err(invalid("Invalid drawing artifact hash"));
        }
        Ok(self.root.join("artifacts").join(format!("{value}.blob")))
    }
    fn usage(&self) -> Result<(u64, usize)> {
        regular_directory(&self.root.join("artifacts"))?;
        let (mut bytes, mut count) = (0u64, 0usize);
        for entry in std::fs::read_dir(self.root.join("artifacts"))? {
            let entry = entry?;
            let metadata = std::fs::symlink_metadata(entry.path())?;
            let name = entry.file_name();
            let name = name
                .to_str()
                .ok_or_else(|| invalid("Invalid drawing artifact filename"))?;
            if !metadata.is_file()
                || metadata.file_type().is_symlink()
                || !name.strip_suffix(".blob").is_some_and(valid_hash)
                || metadata.len() > MAX_IMAGE as u64
            {
                return Err(invalid("Invalid drawing artifact directory entry"));
            }
            bytes = bytes
                .checked_add(metadata.len())
                .ok_or_else(|| invalid("Drawing quota overflow"))?;
            count += 1;
            if bytes > MAX_BLOBS || count > MAX_JOBS {
                return Err(invalid("Drawing artifact quota exceeds its bound"));
            }
        }
        Ok((bytes, count))
    }
    fn flush(&self, catalog: &Catalog) -> Result<()> {
        validate(catalog)?;
        let bytes = serde_json::to_vec(catalog)?;
        if bytes.len() > MAX_CATALOG {
            return Err(invalid("Drawing catalog exceeds 32 MiB"));
        }
        atomic_write(&self.root.join("jobs.json"), &bytes)
    }
}
pub(crate) fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn valid_hash(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
fn validate(catalog: &Catalog) -> Result<()> {
    if catalog.schema_id != "elaina.stardust.drawing.v1"
        || catalog.version != 1
        || catalog.jobs.len() > MAX_JOBS
    {
        return Err(invalid("Unsupported drawing catalog"));
    }
    for (id, job) in &catalog.jobs {
        crate::infra::loader::config::validate_workspace_id(&job.workspace_id)?;
        if id != &job.id
            || id.is_empty()
            || id.len() > 128
            || !id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
            || job.prompt.trim().is_empty()
            || job.prompt.chars().count() > 12000
            || job.prompt.contains('\0')
            || job.revision == 0
            || job.seq.checked_add(1) != Some(job.revision)
            || job.route.provider.trim().is_empty()
            || job.route.provider.len() > 128
            || job.route.model.trim().is_empty()
            || job.route.model.len() > 512
            || job.options.size.as_ref().is_some_and(|s| s.len() > 64)
            || job.options.quality.as_ref().is_some_and(|s| s.len() > 64)
            || job.error.as_ref().is_some_and(|s| s.len() > 8000)
            || job.created_at.len() > 64
            || job.updated_at.len() > 64
        {
            return Err(invalid("Invalid drawing job identity/options/revision"));
        }
        if (job.status == DrawingStatus::Completed) != job.artifact.is_some()
            || job.status.is_active() && job.error.is_some()
            || matches!(
                job.status,
                DrawingStatus::Completed | DrawingStatus::Cancelled
            ) && job.error.is_some()
            || matches!(
                job.status,
                DrawingStatus::Failed | DrawingStatus::Interrupted
            ) && job.error.as_ref().is_none_or(|e| e.is_empty())
        {
            return Err(invalid("Invalid drawing job state/artifact"));
        }
        if let Some(a) = &job.artifact {
            if !valid_hash(&a.content_hash)
                || a.byte_len == 0
                || a.byte_len > MAX_IMAGE
                || a.width == 0
                || a.height == 0
                || a.width > 8192
                || a.height > 8192
                || u64::from(a.width) * u64::from(a.height) > 16 * 1024 * 1024
                || !matches!(
                    a.mime_type.as_str(),
                    "image/png" | "image/jpeg" | "image/webp"
                )
            {
                return Err(invalid("Invalid drawing image metadata"));
            }
        }
    }
    Ok(())
}
fn advance(job: &mut DrawingJob) -> Result<()> {
    job.seq = job
        .seq
        .checked_add(1)
        .ok_or_else(|| invalid("Drawing sequence exhausted"))?;
    job.revision = job
        .revision
        .checked_add(1)
        .ok_or_else(|| invalid("Drawing revision exhausted"))?;
    job.updated_at = chrono::Utc::now().to_rfc3339();
    Ok(())
}
fn recover_deletions(root: &Path, catalog: &Catalog) -> Result<()> {
    for entry in std::fs::read_dir(root.join("artifacts"))? {
        let entry = entry?;
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        let Some((hash, suffix)) = name.split_once('.') else {
            continue;
        };
        if valid_hash(hash) && suffix.starts_with("drawing-delete_") && suffix.ends_with(".deleted")
        {
            let metadata = std::fs::symlink_metadata(entry.path())?;
            if !metadata.is_file() || metadata.file_type().is_symlink() {
                return Err(invalid("Invalid staged drawing artifact"));
            }
            if catalog
                .jobs
                .values()
                .any(|j| j.artifact.as_ref().is_some_and(|a| a.content_hash == hash))
            {
                let target = root.join("artifacts").join(format!("{hash}.blob"));
                if target.exists() {
                    return Err(invalid("Ambiguous drawing deletion recovery"));
                }
                let bytes = read_bounded(&entry.path(), MAX_IMAGE)?;
                if self::hash(&bytes) != hash {
                    return Err(invalid("Corrupt drawing deletion recovery"));
                }
                std::fs::rename(entry.path(), target)?;
            } else {
                std::fs::remove_file(entry.path())?;
            }
        }
    }
    Ok(())
}
/// An atomic publication is acknowledged only after rename. Its unfinished
/// temporary file can be discarded at startup without replaying generation or
/// replacing the last committed catalog/image. Match the exact protocol ID
/// shape; arbitrary `.tmp` names remain untouched.
fn recover_publications(root: &Path) -> Result<()> {
    let mut abandoned = Vec::new();
    for (directory, max, artifact) in [
        (root.to_path_buf(), MAX_CATALOG, false),
        (root.join("artifacts"), MAX_IMAGE, true),
    ] {
        regular_directory(&directory)?;
        for entry in std::fs::read_dir(directory)? {
            let entry = entry?;
            let name = entry.file_name();
            let Some(name) = name.to_str() else { continue };
            let Some((target, temporary)) = name.split_once('.') else {
                continue;
            };
            if !(if artifact {
                valid_hash(target)
            } else {
                target == "jobs"
            }) || !owned_publication_id(temporary)
            {
                continue;
            }
            let metadata = std::fs::symlink_metadata(entry.path())?;
            if !metadata.is_file()
                || metadata.file_type().is_symlink()
                || metadata.len() > max as u64
            {
                return Err(invalid("Invalid abandoned drawing publication file"));
            }
            abandoned.push(entry.path());
            if abandoned.len() > MAX_JOBS {
                return Err(invalid("Too many abandoned drawing publications"));
            }
        }
    }
    for path in abandoned {
        std::fs::remove_file(path)?;
    }
    Ok(())
}
fn owned_publication_id(name: &str) -> bool {
    let Some(id) = name
        .strip_prefix("drawing-save_")
        .and_then(|v| v.strip_suffix(".tmp"))
    else {
        return false;
    };
    let Some((millis, sequence)) = id.split_once('_') else {
        return false;
    };
    millis.parse::<i64>().is_ok_and(|n| n.to_string() == millis)
        && sequence
            .parse::<u64>()
            .is_ok_and(|n| n > 0 && n.to_string() == sequence)
}
fn regular_directory(path: &Path) -> Result<()> {
    let metadata = std::fs::symlink_metadata(path)?;
    if !metadata.is_dir() || metadata.file_type().is_symlink() {
        return Err(invalid("Drawing storage directory is invalid"));
    }
    Ok(())
}
fn read_bounded(path: &Path, max: usize) -> Result<Vec<u8>> {
    let metadata = std::fs::symlink_metadata(path)?;
    if !metadata.is_file() || metadata.file_type().is_symlink() || metadata.len() > max as u64 {
        return Err(invalid("Drawing file type/size invalid"));
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take((max + 1) as u64)
        .read_to_end(&mut bytes)?;
    if bytes.len() > max {
        return Err(invalid("Drawing file grew beyond limit"));
    }
    Ok(bytes)
}
fn missing(id: &str) -> AppError {
    AppError::NotFound(format!("Drawing job '{id}' not found"))
}
fn invalid(value: &str) -> AppError {
    AppError::Config(value.into())
}
fn poisoned<T>(_: std::sync::PoisonError<T>) -> AppError {
    AppError::Other("Drawing store lock poisoned".into())
}
fn atomic_write(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Ok(metadata) = std::fs::symlink_metadata(path) {
        if !metadata.is_file() || metadata.file_type().is_symlink() {
            return Err(invalid("Drawing target is not a regular file"));
        }
    }
    let temp = path.with_extension(format!(
        "{}.tmp",
        crate::interface::new_protocol_id("drawing-save")
    ));
    let result = (|| -> std::io::Result<()> {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        replace_file(&temp, path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(temp);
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
    use std::{ffi::c_void, os::windows::ffi::OsStrExt};
    #[link(name = "kernel32")]
    unsafe extern "system" {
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
