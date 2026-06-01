use std::path::PathBuf;

/// Walk upward from cwd to find project root.
///
/// A generated `Characters/Elaina/World` directory alone must not make a crate
/// subdirectory look like the project root, so the character descriptor is part
/// of the root marker.
pub fn get_project_root() -> PathBuf {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    for ancestor in cwd.ancestors() {
        if ancestor.join("Config").is_dir()
            && ancestor
                .join("Characters")
                .join("Elaina")
                .join("character.yaml")
                .is_file()
        {
            return ancestor.to_path_buf();
        }
        if ancestor.join("elaina-py").is_dir() && ancestor.join("Config").is_dir() {
            return ancestor.to_path_buf();
        }
    }
    if let Ok(dir) = std::env::var("ELAINA_ROOT") {
        return PathBuf::from(dir);
    }
    cwd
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
