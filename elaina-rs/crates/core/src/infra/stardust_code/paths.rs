//! Managed paths cross an external-tool boundary in a compatible spelling.
//! Canonical paths remain the authority for ownership and symlink checks.
use anyhow::{bail, Result};
use std::path::{Component, Path, PathBuf};

pub(super) fn external_path(path: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        use std::{
            ffi::OsString,
            os::windows::ffi::{OsStrExt, OsStringExt},
            path::Prefix,
        };
        let Some(Component::Prefix(prefix)) = path.components().next() else {
            return path.to_path_buf();
        };
        let raw = path.as_os_str().encode_wide().collect::<Vec<_>>();
        match prefix.kind() {
            Prefix::VerbatimDisk(_) => return PathBuf::from(OsString::from_wide(&raw[4..])),
            Prefix::VerbatimUNC(_, _) => {
                let mut normal = vec![b'\\' as u16, b'\\' as u16];
                normal.extend_from_slice(&raw[8..]);
                return PathBuf::from(OsString::from_wide(&normal));
            }
            _ => {}
        }
    }
    path.to_path_buf()
}

/// Pi allocates its session filename before the first prompt writes a header.
/// Resolve the closest real ancestor rather than requiring that future file;
/// every existing component still undergoes canonical ownership validation.
pub(super) fn require_owned_native_path(path: &Path, home: &Path) -> Result<()> {
    if !path.is_absolute()
        || path
            .components()
            .any(|c| matches!(c, Component::ParentDir | Component::CurDir))
    {
        bail!("Native session path must be absolute without traversal")
    }
    let mut existing = path.to_path_buf();
    loop {
        match std::fs::symlink_metadata(&existing) {
            Ok(_) => break,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                if !existing.pop() {
                    bail!("Native session path has no existing ancestor")
                }
            }
            Err(error) => return Err(error.into()),
        }
    }
    if !existing.canonicalize()?.starts_with(home.canonicalize()?) {
        bail!("Native session path escapes the exact owned home")
    }
    if existing != path && !existing.is_dir() {
        bail!("Native session ancestor is not a directory")
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn owned_pending_native_file_uses_canonical_ancestor() {
        let base = std::env::temp_dir().join(crate::interface::new_protocol_id("native_path"));
        let home = base.join("home");
        std::fs::create_dir_all(&home).unwrap();
        let canonical = home.canonicalize().unwrap();
        assert!(require_owned_native_path(
            &external_path(&canonical).join("sessions/future.jsonl"),
            &canonical
        )
        .is_ok());
        assert!(require_owned_native_path(&base.join("outside.jsonl"), &canonical).is_err());
        assert!(require_owned_native_path(&home.join("../outside.jsonl"), &canonical).is_err());
        std::fs::remove_dir_all(base).unwrap();
    }
    #[cfg(windows)]
    #[test]
    fn managed_verbatim_drive_and_unc_are_external_compatible() {
        assert_eq!(
            external_path(Path::new(r"\\?\Z:\owned\会话🙂\entry.js")),
            PathBuf::from(r"Z:\owned\会话🙂\entry.js")
        );
        assert_eq!(
            external_path(Path::new(r"\\?\UNC\server\share\owned\entry.js")),
            PathBuf::from(r"\\server\share\owned\entry.js")
        );
        for path in [
            r"Z:\owned\entry.js",
            r"\\server\share\entry.js",
            r"relative\entry.js",
            r"\\?\Volume{fixture}\entry.js",
        ] {
            assert_eq!(external_path(Path::new(path)), PathBuf::from(path));
        }
    }
    #[cfg(not(windows))]
    #[test]
    fn external_paths_are_identity_off_windows() {
        let path = Path::new(r"\\?\Z:\entry.js");
        assert_eq!(external_path(path), path);
    }
}
