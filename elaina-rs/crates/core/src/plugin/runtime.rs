use std::path::Path;

use super::manifest::PluginManifest;
use crate::interface::ObjectRegistry;
use crate::Result;

const IMPL_EXTENSIONS: &[&str] = &["exe", "cmd", "bat", "ps1", "sh"];

#[derive(Debug, Clone)]
pub struct DiscoveredPlugin {
    pub manifest: PluginManifest,
    pub impl_path: Option<std::path::PathBuf>,
}

impl DiscoveredPlugin {
    pub fn register_descriptors(&self, registry: &ObjectRegistry) -> Result<()> {
        self.manifest
            .register_descriptors_with_runtime(registry, self.impl_path.clone())
    }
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
    use crate::infra::database::sqlite_memory::SQLiteMemoryRepository;
    use crate::infra::loader::config::RuntimeConfig;
    use crate::infra::vfs::VfsMount;
    use crate::interface::command::{AppCommand, CommandKind, CommandResult};
    use crate::runtime::AppRuntime;
    use std::io::Write;
    use std::sync::Arc;

    fn test_dir() -> std::path::PathBuf {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test_plugin_runtime");
        std::fs::create_dir_all(&dir).ok();
        dir
    }

    fn sidecar_name() -> &'static str {
        if cfg!(target_os = "windows") {
            "sidecar.cmd"
        } else {
            "sidecar.sh"
        }
    }

    fn write_sidecar(path: &std::path::Path, payload: &str) {
        if cfg!(target_os = "windows") {
            std::fs::write(path, format!("@echo off\r\necho {payload}\r\n")).unwrap();
        } else {
            std::fs::write(
                path,
                format!("#!/bin/sh\ncat >/dev/null\nprintf '%s\\n' '{payload}'\n"),
            )
            .unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let mut permissions = std::fs::metadata(path).unwrap().permissions();
                permissions.set_mode(0o755);
                std::fs::set_permissions(path, permissions).unwrap();
            }
        }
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
        let fallback_name = if cfg!(target_os = "windows") {
            "test.cmd"
        } else {
            "test.sh"
        };
        let mut impl_file = std::fs::File::create(dir.join(fallback_name)).unwrap();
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
        assert!(path.unwrap().ends_with(fallback_name));
    }

    #[tokio::test]
    async fn discovered_sidecar_plugin_can_be_invoked_and_audited() {
        let root = test_dir().join(format!("sidecar_smoke_{}", std::process::id()));
        let plugin_dir = root.join("echo");
        std::fs::create_dir_all(&plugin_dir).unwrap();
        let sidecar = plugin_dir.join(sidecar_name());
        write_sidecar(
            &sidecar,
            r#"{"ok":true,"payload":{"sidecar":true,"message":"plugin-runtime-smoke"},"artifacts":[]}"#,
        );
        std::fs::write(
            plugin_dir.join("manifest.yaml"),
            format!(
                r#"id: echo
name: Echo Runtime Plugin
version: 0.1.0
source_id: plugin.echo
runtime_impl: {}
permissions:
  - capability: capability.camera_capture
    reason: Plugin runtime smoke exercises the grant and audit path.
capabilities:
  - id: capability.camera_capture
    kind: camera_capture
    name: Echo Camera Capability
    input_schema:
      type: object
    output_schema:
      type: object
"#,
                sidecar_name()
            ),
        )
        .unwrap();

        let (event_bus, _rx) = crate::interface::bus::EventBus::new(16);
        let repo = Arc::new(SQLiteMemoryRepository::new_in_memory().unwrap());
        let runtime = AppRuntime::new_with_root(
            RuntimeConfig::default(),
            repo,
            event_bus,
            Arc::new(VfsMount::new()),
            &root,
        );
        let discovered = scan_plugins(&root).unwrap();
        assert_eq!(discovered.len(), 1);
        discovered[0]
            .register_descriptors(&runtime.registry)
            .unwrap();
        runtime
            .repo
            .upsert_security_grant(
                "plugin.echo",
                "capability.camera_capture",
                Some(&CommandKind::CameraCapture),
                "Allow plugin runtime smoke camera capability",
                &serde_json::json!({ "payload_equals": { "user_confirmed": true } }),
                None,
                "ui.frontend",
            )
            .unwrap();

        let result = runtime
            .dispatch(
                AppCommand::new(
                    "cmd_plugin_runtime_smoke",
                    "ui.frontend",
                    "runtime.elaina",
                    CommandKind::PluginInvoke,
                )
                .with_payload(serde_json::json!({
                    "source": "plugin.echo",
                    "target": "capability.camera_capture",
                    "kind": "camera_capture",
                    "payload": {"user_confirmed": true}
                })),
            )
            .await
            .unwrap();
        assert!(result.ok);
        let nested: CommandResult = serde_json::from_value(result.payload).unwrap();
        assert!(nested.ok);
        assert_eq!(nested.payload["sidecar"], true);
        assert_eq!(nested.payload["message"], "plugin-runtime-smoke");

        let audit = runtime.repo.get_security_audit_log(10).unwrap();
        assert!(audit.iter().any(|entry| {
            entry["source"] == "plugin.echo"
                && entry["target"] == "capability.camera_capture"
                && entry["allowed"] == 1
        }));
    }
}
