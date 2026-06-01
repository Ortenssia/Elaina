use async_trait::async_trait;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

use crate::{AppError, Result};

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct VfsPath(String);

impl VfsPath {
    pub fn new(path: impl Into<String>) -> Self {
        let mut s = path.into();
        if !s.starts_with('/') {
            s.insert(0, '/');
        }
        while s.len() > 1 && s.ends_with('/') {
            s.pop();
        }
        Self(s)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn join(&self, path: &str) -> Self {
        let mut s = self.0.clone();
        if !s.ends_with('/') {
            s.push('/');
        }
        let p = path.trim_start_matches('/');
        s.push_str(p);
        Self::new(s)
    }
}

#[async_trait]
pub trait VfsNode: Send + Sync {
    /// Read the entire content of a file
    async fn read(&self, path: &VfsPath) -> Result<Vec<u8>>;

    /// Read the content of a file as UTF-8 string
    async fn read_to_string(&self, path: &VfsPath) -> Result<String> {
        let bytes = self.read(path).await?;
        String::from_utf8(bytes).map_err(|e| AppError::Parse(format!("Invalid UTF-8: {}", e)))
    }

    /// Check if path exists
    async fn exists(&self, path: &VfsPath) -> Result<bool>;

    /// Resolve a VFS path to a physical local OS path if possible.
    /// This is useful as a fallback for external tools (like python engines) that need real paths.
    fn resolve_local_path(&self, path: &VfsPath) -> Result<Option<PathBuf>>;

    /// Write data to a file
    async fn write(&self, path: &VfsPath, data: &[u8]) -> Result<()>;
}

pub struct LocalFsBackend {
    root_dir: PathBuf,
}

impl LocalFsBackend {
    pub fn new(root_dir: impl AsRef<Path>) -> Self {
        Self {
            root_dir: root_dir.as_ref().to_path_buf(),
        }
    }

    fn to_local_path(&self, vfs_path: &VfsPath) -> PathBuf {
        let relative = vfs_path.as_str().trim_start_matches('/');
        self.root_dir.join(relative)
    }
}

#[async_trait]
impl VfsNode for LocalFsBackend {
    async fn read(&self, path: &VfsPath) -> Result<Vec<u8>> {
        let local_path = self.to_local_path(path);
        tokio::fs::read(&local_path)
            .await
            .map_err(|e| AppError::Io(e))
    }

    async fn exists(&self, path: &VfsPath) -> Result<bool> {
        let local_path = self.to_local_path(path);
        Ok(local_path.exists())
    }

    fn resolve_local_path(&self, path: &VfsPath) -> Result<Option<PathBuf>> {
        Ok(Some(self.to_local_path(path)))
    }

    async fn write(&self, path: &VfsPath, data: &[u8]) -> Result<()> {
        let local_path = self.to_local_path(path);
        if let Some(parent) = local_path.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }
        tokio::fs::write(&local_path, data)
            .await
            .map_err(|e| AppError::Io(e))
    }
}

#[derive(Default)]
pub struct VfsMount {
    mounts: RwLock<HashMap<String, Arc<dyn VfsNode>>>,
}

impl VfsMount {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn mount(&self, prefix: impl Into<String>, node: Arc<dyn VfsNode>) {
        let mut p = prefix.into();
        if !p.starts_with('/') {
            p.insert(0, '/');
        }
        if p.len() > 1 && p.ends_with('/') {
            p.pop();
        }
        self.mounts.write().unwrap().insert(p, node);
    }

    fn find_mount(&self, path: &VfsPath) -> Result<(Arc<dyn VfsNode>, VfsPath)> {
        let mounts = self.mounts.read().unwrap();
        let path_str = path.as_str();

        let mut longest_match = "";
        let mut matched_node = None;

        for (prefix, node) in mounts.iter() {
            if path_str.starts_with(prefix) {
                // Exact match or directory match
                if path_str.len() == prefix.len() || path_str[prefix.len()..].starts_with('/') {
                    if prefix.len() > longest_match.len() {
                        longest_match = prefix;
                        matched_node = Some(node.clone());
                    }
                }
            }
        }

        if let Some(node) = matched_node {
            let relative_str = &path_str[longest_match.len()..];
            let relative = if relative_str.is_empty() {
                VfsPath::new("/")
            } else {
                VfsPath::new(relative_str)
            };
            Ok((node, relative))
        } else {
            Err(AppError::NotFound(format!(
                "No mount point found for {}",
                path.as_str()
            )))
        }
    }
}

#[async_trait]
impl VfsNode for VfsMount {
    async fn read(&self, path: &VfsPath) -> Result<Vec<u8>> {
        let (node, rel_path) = self.find_mount(path)?;
        node.read(&rel_path).await
    }

    async fn exists(&self, path: &VfsPath) -> Result<bool> {
        let (node, rel_path) = self.find_mount(path)?;
        node.exists(&rel_path).await
    }

    fn resolve_local_path(&self, path: &VfsPath) -> Result<Option<PathBuf>> {
        let (node, rel_path) = self.find_mount(path)?;
        node.resolve_local_path(&rel_path)
    }

    async fn write(&self, path: &VfsPath, data: &[u8]) -> Result<()> {
        let (node, rel_path) = self.find_mount(path)?;
        node.write(&rel_path, data).await
    }
}
