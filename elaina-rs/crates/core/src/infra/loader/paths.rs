use std::path::{Path, PathBuf};

/// Walk upward from cwd to find project root.
///
/// A generated `Characters/Elaina/World` directory alone must not make a crate
/// subdirectory look like the project root, so the canonical Persona entry is
/// part of the root marker.
pub fn get_project_root() -> PathBuf {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let override_root = std::env::var_os("ELAINA_ROOT")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from);
    resolve_project_root(&cwd, override_root)
}

fn resolve_project_root(cwd: &Path, override_root: Option<PathBuf>) -> PathBuf {
    if let Some(root) = override_root.filter(|root| !root.as_os_str().is_empty()) {
        return root;
    }
    for ancestor in cwd.ancestors() {
        if ancestor.join("Config").is_dir()
            && ancestor
                .join("Characters")
                .join("Elaina")
                .join(crate::infra::loader::character::CHARACTER_ENTRY_RELATIVE_PATH)
                .is_file()
        {
            return ancestor.to_path_buf();
        }
    }
    cwd.to_path_buf()
}

pub fn get_config_dir() -> PathBuf {
    get_project_root().join("Config")
}

pub fn get_characters_dir() -> PathBuf {
    get_project_root().join("Characters")
}

/// Artifact store for files Elaina creates through actions, not Memora memory.
pub fn get_elaina_world_dir() -> PathBuf {
    get_characters_dir().join("Elaina").join("World")
}

/// Full-bootstrap smoke tools can touch live scheduler, database, or LifeState
/// files. Require an explicit opt-in so ordinary smoke runs remain non-live.
pub fn require_live_state_smoke_opt_in(smoke_name: &str) -> crate::Result<()> {
    let allowed = std::env::var("ELAINA_ALLOW_LIVE_STATE_SMOKE")
        .map(|value| value == "1")
        .unwrap_or(false);
    if allowed {
        return Ok(());
    }
    Err(crate::AppError::Other(format!(
        "{smoke_name} uses the live project root; set ELAINA_ALLOW_LIVE_STATE_SMOKE=1 to run it deliberately"
    )))
}

pub fn list_available_skins() -> Vec<(String, String)> {
    let clothing = get_characters_dir().join("Elaina").join("Clothing");
    let mut skins = Vec::new();
    if clothing.exists() {
        if let Ok(entries) = std::fs::read_dir(&clothing) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    if let Ok(psd_files) = std::fs::read_dir(&path) {
                        for psd in psd_files.flatten() {
                            let name = psd.file_name().to_string_lossy().to_string();
                            if name.ends_with(".psd") {
                                let dir_name = path
                                    .file_name()
                                    .map(|n| n.to_string_lossy().to_string())
                                    .unwrap_or_default();
                                skins.push((
                                    dir_name.clone(),
                                    format!("Clothing/{}/{}", dir_name, name),
                                ));
                                break;
                            }
                        }
                    }
                }
            }
        }
    }
    skins
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    static TEMP_COUNTER: AtomicUsize = AtomicUsize::new(0);

    struct ProjectFixture {
        root: PathBuf,
    }

    impl ProjectFixture {
        fn new() -> Self {
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let unique = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
            let root = std::env::temp_dir().join(format!("elaina_root_test_{nanos}_{unique}"));
            std::fs::create_dir_all(root.join("Config")).unwrap();
            let character_dir = root.join("Characters").join("Elaina");
            let entry =
                character_dir.join(crate::infra::loader::character::CHARACTER_ENTRY_RELATIVE_PATH);
            std::fs::create_dir_all(entry.parent().unwrap()).unwrap();
            std::fs::write(entry, "version: 3\n").unwrap();
            Self { root }
        }
    }

    impl Drop for ProjectFixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    #[test]
    fn explicit_root_override_wins_over_detected_checkout() {
        let detected = ProjectFixture::new();
        let override_root = std::env::temp_dir().join("isolated_elaina_root");
        let cwd = detected.root.join("crates").join("core");

        assert_eq!(
            resolve_project_root(&cwd, Some(override_root.clone())),
            override_root
        );
    }

    #[test]
    fn empty_override_falls_back_to_ancestor_detection() {
        let detected = ProjectFixture::new();
        let cwd = detected.root.join("nested").join("working");

        assert_eq!(
            resolve_project_root(&cwd, Some(PathBuf::new())),
            detected.root
        );
    }

    #[test]
    fn ancestor_markers_define_root_without_override() {
        let detected = ProjectFixture::new();
        let cwd = detected.root.join("nested").join("working");

        assert_eq!(resolve_project_root(&cwd, None), detected.root);
    }
}
