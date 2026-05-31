use std::path::Path;

use super::manifest::PluginManifest;
use crate::Result;

const IMPL_EXTENSIONS: &[&str] = &["wasm", "dll", "so", "dylib"];

#[derive(Debug, Clone)]
pub struct DiscoveredPlugin {
    pub manifest: PluginManifest,
    pub impl_path: Option<std::path::PathBuf>,
}

pub fn discover_plugin_impls(
    plugin_dir: &Path,
    manifest: &PluginManifest,
) -> Option<std::path::PathBuf> {
    if let Some(runtime_impl) = &manifest.runtime_impl {
        let path = plugin_dir.join(runtime_impl);
        if path.exists() {
            return Some(path);
        }
    }

    for ext in IMPL_EXTENSIONS {
        let cand = plugin_dir.join(format!("plugin.{}", ext));
        if cand.exists() {
            return Some(cand);
        }
        let cand = plugin_dir.join(format!("{}.{}", manifest.id, ext));
        if cand.exists() {
            return Some(cand);
        }
    }

    None
}

pub fn scan_plugins<P: AsRef<Path>>(plugins_dir: P) -> Result<Vec<DiscoveredPlugin>> {
    let dir = plugins_dir.as_ref();
    let mut discovered = Vec::new();

    if !dir.exists() || !dir.is_dir() {
        return Ok(discovered);
    }

    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(_) => return Ok(discovered),
    };

    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        if path
            .file_name()
            .map(|name| name.to_string_lossy().starts_with('_'))
            .unwrap_or(false)
        {
            continue;
        }

        let manifest_candidates = [
            "manifest.yaml",
            "manifest.json",
            "plugin.yaml",
            "plugin.toml",
        ];
        for candidate in &manifest_candidates {
            let manifest_path = path.join(candidate);
            if manifest_path.exists() {
                match PluginManifest::load_from_file(&manifest_path) {
                    Ok(manifest) => {
                        let impl_path = discover_plugin_impls(&path, &manifest);
                        discovered.push(DiscoveredPlugin {
                            manifest,
                            impl_path,
                        });
                    }
                    Err(e) => {
                        tracing::warn!(
                            "Failed to load plugin manifest {}: {}",
                            manifest_path.display(),
                            e
                        );
                    }
                }
                break;
            }
        }
    }

    Ok(discovered)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn test_dir() -> std::path::PathBuf {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test_plugin_runtime");
        std::fs::create_dir_all(&dir).ok();
        dir
    }

    #[test]
    fn test_discover_plugin_impls_from_specified_path() {
        let dir = test_dir();
        let mut impl_file = std::fs::File::create(dir.join("my_plugin.dll")).unwrap();
        writeln!(impl_file, "mock").unwrap();

        let manifest = PluginManifest {
            id: "test".into(),
            name: "Test".into(),
            version: "0.1".into(),
            trusted: false,
            source_id: None,
            permissions: Vec::new(),
            runtime_impl: Some("my_plugin.dll".into()),
            objects: Vec::new(),
            capabilities: Vec::new(),
            providers: Vec::new(),
        };

        let path = discover_plugin_impls(&dir, &manifest);
        assert!(path.is_some());
        assert!(path.unwrap().ends_with("my_plugin.dll"));
    }

    #[test]
    fn test_discover_plugin_impls_falls_back_to_named_file() {
        let dir = test_dir();
        let mut impl_file = std::fs::File::create(dir.join("test.wasm")).unwrap();
        writeln!(impl_file, "mock").unwrap();

        let manifest = PluginManifest {
            id: "test".into(),
            name: "Test".into(),
            version: "0.1".into(),
            trusted: false,
            source_id: None,
            permissions: Vec::new(),
            runtime_impl: None,
            objects: Vec::new(),
            capabilities: Vec::new(),
            providers: Vec::new(),
        };

        let path = discover_plugin_impls(&dir, &manifest);
        assert!(path.is_some());
        assert!(path.unwrap().ends_with("test.wasm"));
    }
}
