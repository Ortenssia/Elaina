//! Atomic Stardust workbench persistence; cache publishes only after disk success.
use crate::domain::stardust::workbench::{ChatResponseStatus, ChatThread, ChatThreadSummary};
use crate::{AppError, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const MAX_STORE_BYTES: usize = 64 * 1024 * 1024;
const MAX_THREADS: usize = 128;
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Catalog {
    schema_id: String,
    version: u32,
    threads: BTreeMap<String, ChatThread>,
}
impl Default for Catalog {
    fn default() -> Self {
        Self {
            schema_id: "elaina.stardust.workbench.v1".into(),
            version: 1,
            threads: BTreeMap::new(),
        }
    }
}
pub struct JsonWorkbenchStore {
    path: PathBuf,
    catalog: Mutex<Catalog>,
}
impl JsonWorkbenchStore {
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref().to_path_buf();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut catalog: Catalog = if path.exists() {
            let mut bytes = Vec::new();
            std::fs::File::open(&path)?
                .take((MAX_STORE_BYTES + 1) as u64)
                .read_to_end(&mut bytes)?;
            if bytes.len() > MAX_STORE_BYTES {
                return Err(AppError::Config("Workbench store exceeds 64 MiB".into()));
            }
            serde_json::from_slice(&bytes)?
        } else {
            Catalog::default()
        };
        if catalog.schema_id != "elaina.stardust.workbench.v1"
            || catalog.version != 1
            || catalog.threads.len() > MAX_THREADS
        {
            return Err(AppError::Config(
                "Unsupported or oversized workbench catalog".into(),
            ));
        }
        let mut recovered = false;
        for (id, thread) in &mut catalog.threads {
            crate::infra::loader::config::validate_workspace_id(&thread.workspace_id)?;
            if id != &thread.id {
                return Err(AppError::Config(
                    "Workbench thread identity mismatch".into(),
                ));
            }
            let mut changed = false;
            for response in thread
                .exchanges
                .iter_mut()
                .flat_map(|exchange| &mut exchange.responses)
            {
                if response.status.is_active() {
                    response.status = ChatResponseStatus::Interrupted;
                    response.error =
                        Some("The application stopped before this response completed.".into());
                    response.seq += 1;
                    changed = true;
                }
            }
            if changed {
                thread.revision += 1;
                thread.updated_at = chrono::Utc::now().to_rfc3339();
                recovered = true;
            }
        }
        let store = Self {
            path,
            catalog: Mutex::new(catalog),
        };
        if recovered {
            let catalog = store.catalog.lock().map_err(poisoned)?;
            store.flush(&catalog)?;
        }
        Ok(store)
    }
    pub fn get(&self, id: &str) -> Result<ChatThread> {
        self.catalog
            .lock()
            .map_err(poisoned)?
            .threads
            .get(id)
            .cloned()
            .ok_or_else(|| not_found(id))
    }
    pub fn list(&self) -> Result<Vec<ChatThreadSummary>> {
        let catalog = self.catalog.lock().map_err(poisoned)?;
        let mut summaries: Vec<_> = catalog
            .threads
            .values()
            .map(ChatThreadSummary::from)
            .collect();
        summaries.sort_by(|a, b| b.updated_at.cmp(&a.updated_at).then(a.id.cmp(&b.id)));
        Ok(summaries)
    }
    pub fn create(&self, thread: ChatThread) -> Result<ChatThread> {
        crate::infra::loader::config::validate_workspace_id(&thread.workspace_id)?;
        self.transact(|catalog| {
            if catalog.threads.len() >= MAX_THREADS {
                return Err(AppError::Config(
                    "Workbench has reached its 128-thread limit".into(),
                ));
            }
            if catalog.threads.contains_key(&thread.id) {
                return Err(AppError::Parse("Duplicate workbench thread ID".into()));
            }
            catalog.threads.insert(thread.id.clone(), thread.clone());
            Ok(thread)
        })
    }
    pub fn delete(&self, id: &str) -> Result<bool> {
        self.transact(|catalog| Ok(catalog.threads.remove(id).is_some()))
    }
    pub fn update_thread<F>(&self, id: &str, update: F) -> Result<ChatThread>
    where
        F: FnOnce(&mut ChatThread) -> Result<()>,
    {
        self.transact(|catalog| {
            let thread = catalog.threads.get_mut(id).ok_or_else(|| not_found(id))?;
            let workspace_id = thread.workspace_id.clone();
            update(thread)?;
            if thread.workspace_id != workspace_id {
                return Err(AppError::Config("聊天历史的工作区归属不可修改".into()));
            }
            thread.revision = thread
                .revision
                .checked_add(1)
                .ok_or_else(|| AppError::Config("Workbench revision exhausted".into()))?;
            thread.updated_at = chrono::Utc::now().to_rfc3339();
            Ok(thread.clone())
        })
    }
    fn transact<T>(&self, update: impl FnOnce(&mut Catalog) -> Result<T>) -> Result<T> {
        let mut guard = self.catalog.lock().map_err(poisoned)?;
        let mut next = guard.clone();
        let result = update(&mut next)?;
        self.flush(&next)?;
        *guard = next;
        Ok(result)
    }
    fn flush(&self, catalog: &Catalog) -> Result<()> {
        let bytes = serde_json::to_vec(catalog)?;
        if bytes.len() > MAX_STORE_BYTES {
            return Err(AppError::Config(
                "Workbench store exceeds 64 MiB; existing data was retained".into(),
            ));
        }
        let temp = self
            .path
            .with_extension(format!("{}.tmp", crate::interface::new_protocol_id("save")));
        let write = (|| -> std::io::Result<()> {
            let mut file = std::fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(&temp)?;
            file.write_all(&bytes)?;
            file.sync_all()?;
            drop(file);
            replace_file(&temp, &self.path)
        })();
        if write.is_err() {
            let _ = std::fs::remove_file(&temp);
        }
        write.map_err(AppError::from)
    }
}
fn poisoned<T>(_: std::sync::PoisonError<T>) -> AppError {
    AppError::Other("Workbench store lock poisoned".into())
}
fn not_found(id: &str) -> AppError {
    AppError::NotFound(format!("Chat thread '{id}' not found"))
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
