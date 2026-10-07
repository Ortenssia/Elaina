use std::collections::HashMap;
use std::path::Path;

use super::manifest::PluginManifest;
use crate::interface::ObjectRegistry;
use crate::{AppError, Result};

const IMPL_EXTENSIONS: &[&str] = &["exe", "cmd", "bat", "ps1", "sh", "js", "mjs", "cjs"];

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
    resolve_plugin_impl(plugin_dir, manifest).ok().flatten()
}

fn resolve_plugin_impl(
    plugin_dir: &Path,
    manifest: &PluginManifest,
) -> Result<Option<std::path::PathBuf>> {
    if let Some(runtime_impl) = &manifest.runtime_impl {
        return confined_entrypoint(plugin_dir, Path::new(runtime_impl)).map(Some);
    }

    for ext in IMPL_EXTENSIONS {
        let cand = plugin_dir.join(format!("plugin.{}", ext));
        if cand.is_file() {
            return confined_entrypoint(plugin_dir, Path::new(&format!("plugin.{ext}"))).map(Some);
        }
        let cand = plugin_dir.join(format!("{}.{}", manifest.id, ext));
        if cand.is_file() {
            return confined_entrypoint(plugin_dir, Path::new(&format!("{}.{ext}", manifest.id)))
                .map(Some);
        }
    }

    Ok(None)
}

fn confined_entrypoint(plugin_dir: &Path, relative: &Path) -> Result<std::path::PathBuf> {
    use std::path::Component;
    if relative.as_os_str().is_empty()
        || relative.is_absolute()
        || relative
            .components()
            .any(|part| !matches!(part, Component::Normal(_) | Component::CurDir))
    {
        return Err(AppError::Config(
            "Plugin runtime_impl must be a relative path inside its installation directory".into(),
        ));
    }
    let root = plugin_dir.canonicalize()?;
    let path = root.join(relative).canonicalize().map_err(|error| {
        AppError::Config(format!(
            "Plugin runtime_impl '{}' is unavailable: {error}",
            relative.display()
        ))
    })?;
    if !path.starts_with(&root) || !path.is_file() {
        return Err(AppError::Config(
            "Plugin runtime_impl escapes its installation directory or is not a file".into(),
        ));
    }
    Ok(path)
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
                    Ok(manifest) if manifest.worker.is_some() => tracing::warn!(
                        "Plugin '{}' is a coding worker; the Coding Hub manages it, not plugin scanning",
                        manifest.id
                    ),
                    Ok(manifest) => match resolve_plugin_impl(&path, &manifest) {
                        Ok(impl_path) => discovered.push(DiscoveredPlugin {
                            manifest,
                            impl_path,
                        }),
                        Err(error) => tracing::warn!(
                            "Plugin '{}' runtime was not registered: {error}",
                            manifest.id
                        ),
                    },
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

    validate_discovered_claims(&discovered)?;
    Ok(discovered)
}

fn validate_discovered_claims(discovered: &[DiscoveredPlugin]) -> Result<()> {
    let mut claims = HashMap::new();
    for plugin in discovered {
        plugin.manifest.validate()?;
        let owner = plugin.manifest.id.as_str();
        let plugin_source = super::manifest::canonical_plugin_source(owner)?;
        claim_registry_id(&mut claims, &plugin_source, owner)?;
        for object in &plugin.manifest.objects {
            claim_registry_id(&mut claims, &object.id, owner)?;
        }
        for capability in &plugin.manifest.capabilities {
            claim_registry_id(&mut claims, &capability.id, owner)?;
        }
        for provider in &plugin.manifest.providers {
            claim_registry_id(&mut claims, &provider.id, owner)?;
        }
    }
    Ok(())
}

fn claim_registry_id(claims: &mut HashMap<String, String>, id: &str, owner: &str) -> Result<()> {
    if let Some(existing_owner) = claims.insert(id.to_string(), owner.to_string()) {
        return Err(AppError::Conflict {
            code: "plugin.duplicate_registry_claim".into(),
            message: format!(
                "Plugin registry id '{id}' is claimed by both '{existing_owner}' and '{owner}'"
            ),
            details: serde_json::json!({
                "id": id,
                "first_plugin": existing_owner,
                "second_plugin": owner,
            }),
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infra::database::postgres_activity::PostgresActivityRepository;
    use crate::infra::database::postgres_memory::PostgresMemoryRepository;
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
            worker: None,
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
  - capability: capability.plugin.echo.camera_capture
    reason: Plugin runtime smoke exercises the grant and audit path.
capabilities:
  - id: capability.plugin.echo.camera_capture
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
        let repo = Arc::new(PostgresMemoryRepository::new_for_tests().unwrap());
        let activity_store = Arc::new(PostgresActivityRepository::new(repo.database().clone()));
        let runtime = AppRuntime::new_with_root(
            RuntimeConfig::default(),
            repo,
            event_bus,
            Arc::new(VfsMount::new()),
            &root,
            activity_store,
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
                "capability.plugin.echo.camera_capture",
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
                    "target": "capability.plugin.echo.camera_capture",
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
                && entry["target"] == "capability.plugin.echo.camera_capture"
                && entry["allowed"] == true
        }));
    }

    #[test]
    fn duplicate_plugin_claims_reject_the_entire_discovered_set_in_any_order() {
        fn discovered(id: &str, capability_id: &str) -> DiscoveredPlugin {
            DiscoveredPlugin {
                manifest: PluginManifest {
                    id: id.into(),
                    name: format!("{id} Plugin"),
                    version: "0.1.0".into(),
                    trusted: false,
                    source_id: Some(format!("plugin.{id}")),
                    permissions: Vec::new(),
                    runtime_impl: None,
                    objects: Vec::new(),
                    capabilities: vec![crate::interface::CapabilityDescriptor {
                        id: capability_id.into(),
                        kind: crate::interface::CapabilityKind::Custom("refresh".into()),
                        name: "Refresh".into(),
                        input_schema: serde_json::Value::Null,
                        output_schema: serde_json::Value::Null,
                        description: String::new(),
                        extra: serde_json::Value::Null,
                    }],
                    providers: Vec::new(),
                    worker: None,
                },
                impl_path: None,
            }
        }

        let duplicate_principal = [
            discovered("weather", "capability.plugin.weather.first"),
            discovered("weather", "capability.plugin.weather.second"),
        ];
        assert!(matches!(
            validate_discovered_claims(&duplicate_principal),
            Err(AppError::Conflict { .. })
        ));
        assert!(matches!(
            validate_discovered_claims(&[
                duplicate_principal[1].clone(),
                duplicate_principal[0].clone(),
            ]),
            Err(AppError::Conflict { .. })
        ));

        let duplicate_target = [
            discovered("weather", "capability.plugin.shared.refresh"),
            discovered("calendar", "capability.plugin.shared.refresh"),
        ];
        assert!(matches!(
            validate_discovered_claims(&duplicate_target),
            Err(AppError::Conflict { .. })
        ));
        assert!(matches!(
            validate_discovered_claims(
                &[duplicate_target[1].clone(), duplicate_target[0].clone(),]
            ),
            Err(AppError::Conflict { .. })
        ));
    }
}
