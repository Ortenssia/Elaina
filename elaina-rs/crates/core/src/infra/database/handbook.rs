//! Atomic, lazy-loaded handbook storage. A failed save never publishes memory state.
use crate::domain::handbook::{DrawingStatus, Handbook};
use crate::{AppError, Result};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    io::Write,
    path::{Path, PathBuf},
    sync::Mutex,
};

pub struct HandbookStore {
    root: PathBuf,
    documents: Mutex<HashMap<String, Handbook>>,
}

impl HandbookStore {
    pub fn new(project_root: &Path) -> Self {
        Self {
            root: project_root
                .join("Data")
                .join("Runtime")
                .join("lumos_handbook"),
            documents: Mutex::new(HashMap::new()),
        }
    }

    fn path(&self, character: &str) -> PathBuf {
        self.root
            .join(format!("{:x}.json", Sha256::digest(character.as_bytes())))
    }

    fn load(&self, character: &str) -> Result<Handbook> {
        if character.is_empty() || character.len() > 128 {
            return Err(AppError::Parse("Invalid handbook character scope".into()));
        }
        let path = self.path(character);
        let mut doc: Handbook = match std::fs::metadata(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Handbook::new(character))
            }
            Err(e) => return Err(e.into()),
            Ok(meta) if meta.len() > 8 * 1024 * 1024 => {
                return Err(AppError::Config(
                    "Handbook exceeds 8 MiB; original preserved".into(),
                ))
            }
            Ok(_) => serde_json::from_slice(&std::fs::read(&path)?)?,
        };
        if doc.version != 1 || doc.character_id != character {
            return Err(AppError::Config(
                "Handbook version or character mismatch; original preserved".into(),
            ));
        }
        let mut changed = false;
        for job in &mut doc.drawings {
            if job.status == DrawingStatus::Running {
                job.status = DrawingStatus::Interrupted;
                job.error = Some(
                    "上次生成被中断，结果可能已在服务端产生。不会自动重试，请先检查画作记录。"
                        .into(),
                );
                job.updated_at = chrono::Utc::now().to_rfc3339();
                changed = true;
            }
        }
        if changed {
            doc.revision += 1;
            self.persist(&doc)?;
        }
        Ok(doc)
    }

    pub fn read(&self, character: &str) -> Result<Handbook> {
        self.with(character, |doc| Ok(doc.clone()))
    }

    /// Runs `view` against the cached document without cloning it.
    ///
    /// The document carries its full edit history, which grows with every
    /// change; per-turn and polling readers should borrow here and copy only
    /// what they return instead of deep-cloning through [`Self::read`].
    pub fn with<T>(
        &self,
        character: &str,
        view: impl FnOnce(&Handbook) -> Result<T>,
    ) -> Result<T> {
        let mut docs = self
            .documents
            .lock()
            .map_err(|_| AppError::Other("Handbook lock unavailable".into()))?;
        if !docs.contains_key(character) {
            docs.insert(character.into(), self.load(character)?);
        }
        view(&docs[character])
    }

    pub fn update<T>(
        &self,
        character: &str,
        edit: impl FnOnce(&mut Handbook) -> Result<T>,
    ) -> Result<T> {
        let mut docs = self
            .documents
            .lock()
            .map_err(|_| AppError::Other("Handbook lock unavailable".into()))?;
        if !docs.contains_key(character) {
            docs.insert(character.into(), self.load(character)?);
        }
        let mut next = docs[character].clone();
        let result = edit(&mut next)?;
        if serde_json::to_vec(&next)? == serde_json::to_vec(&docs[character])? {
            return Ok(result);
        }
        next.revision += 1;
        self.persist(&next)?;
        docs.insert(character.into(), next);
        Ok(result)
    }

    fn persist(&self, doc: &Handbook) -> Result<()> {
        let bytes = serde_json::to_vec_pretty(doc)?;
        if bytes.len() > 8 * 1024 * 1024 {
            return Err(AppError::Other(
                "手记超过 8 MiB 容量，原记录已保留。".into(),
            ));
        }
        std::fs::create_dir_all(&self.root)?;
        let path = self.path(&doc.character_id);
        let temp = path.with_extension(format!(
            "{}.tmp",
            crate::interface::new_protocol_id("handbook")
        ));
        let result = (|| -> Result<()> {
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&temp)?;
            file.write_all(&bytes)?;
            file.sync_all()?;
            drop(file);
            std::fs::rename(&temp, &path)?;
            Ok(())
        })();
        if result.is_err() {
            let _ = std::fs::remove_file(&temp);
        }
        result
    }
}

#[cfg(test)]
mod tests;
