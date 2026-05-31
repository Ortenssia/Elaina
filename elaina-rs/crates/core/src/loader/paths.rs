use std::path::PathBuf;

/// Walk upward from cwd to find project root (directory containing both Config/ and Characters/).
pub fn get_project_root() -> PathBuf {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    for ancestor in cwd.ancestors() {
        if ancestor.join("Config").is_dir() && ancestor.join("Characters").is_dir() {
            return ancestor.to_path_buf();
        }
        if ancestor.join("elaina-py").is_dir() && ancestor.join("Config").is_dir() {
            return ancestor.to_path_buf();
        }
    }
    // Fallback: use the environment variable or the hardcoded path
    if let Ok(dir) = std::env::var("ELAINA_ROOT") {
        return PathBuf::from(dir);
    }
    PathBuf::from("F:/Elaina")
}

pub fn get_config_dir() -> PathBuf {
    get_project_root().join("Config")
}

pub fn get_characters_dir() -> PathBuf {
    get_project_root().join("Characters")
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
