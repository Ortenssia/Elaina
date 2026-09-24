use std::io::Write;
use std::path::{Path, PathBuf};

use crate::Result;

struct TemporaryFile(PathBuf);

impl Drop for TemporaryFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Publish a fully written file on the same filesystem. A failed write or rename
/// leaves the previous settings intact; the temporary file is removed on error.
pub(super) fn replace(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let temp = TemporaryFile(path.with_extension(format!(
        "{}.tmp",
        crate::interface::new_protocol_id("settings")
    )));
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp.0)?;
    if let Ok(metadata) = std::fs::metadata(path) {
        file.set_permissions(metadata.permissions())?;
    }
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    std::fs::rename(&temp.0, path)?;
    Ok(())
}
