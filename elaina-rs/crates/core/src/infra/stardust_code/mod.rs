//! Actual managed Pi RPC/DeepSeek ACP and explicitly registered custom ACP.
#[cfg(debug_assertions)]
pub mod acceptance;
mod configuration;
mod driver;
mod installer;
mod paths;
mod process;
mod worktree;

use crate::{infra::loader::config::RuntimeConfig, interface::stardust_code::*, AppError, Result};
use futures::{future::BoxFuture, FutureExt};
use installer::{InstalledPackage, Toolchain};
use paths::external_path;
use serde_json::json;
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};
use tokio::{process::Command, sync::Mutex};

pub struct StardustCodeHarness {
    root: PathBuf,
    config: Arc<dyn Fn() -> RuntimeConfig + Send + Sync>,
    installation_lock: Mutex<()>,
}
impl StardustCodeHarness {
    pub fn new(
        root: impl AsRef<Path>,
        config: Arc<dyn Fn() -> RuntimeConfig + Send + Sync>,
    ) -> Result<Self> {
        let root = root.as_ref().canonicalize()?;
        std::fs::create_dir_all(root.join("Data/Runtime/Stardust/code"))?;
        Ok(Self {
            root,
            config,
            installation_lock: Mutex::new(()),
        })
    }
    fn installed(&self, plugin: &CodePlugin) -> Result<InstalledPackage> {
        let data = plugin
            .installation
            .as_ref()
            .ok_or_else(|| AppError::NotFound("Coding harness has no installed runtime".into()))?;
        let toolchain =
            Toolchain::discover(Some(&data.node_executable), Some(&data.npm_executable))?;
        let installed = installer::load_package(&self.root, plugin.kind.plugin_id(), toolchain)?;
        if Path::new(&data.entrypoint).canonicalize()? != installed.entry.canonicalize()?
            || Path::new(&data.installation_root).canonicalize()?
                != installed.directory.canonicalize()?
            || data.package_version != installed.version
        {
            return Err(AppError::Config(
                "Stored harness installation does not match the managed pinned entry".into(),
            ));
        }
        Ok(installed)
    }
    async fn probe_inner(&self, plugin: &CodePlugin) -> Result<CodeProbeReport> {
        if plugin.kind == CodeHarnessKind::CustomAcp {
            let custom = plugin
                .custom_launch
                .as_ref()
                .ok_or_else(|| AppError::Config("Custom ACP launch is missing".into()))?;
            configuration::validate_custom(custom)?;
            let home = self
                .root
                .join("Data/Runtime/Stardust/code/probes")
                .join(crate::interface::new_protocol_id("custom_probe"));
            std::fs::create_dir_all(&home)?;
            let mut command = Command::new(&custom.executable);
            command
                .args(&custom.args)
                .current_dir(external_path(&home))
                .env_clear()
                .envs(installer::essential_env(&home));
            let (process, mut events) = process::JsonProcess::spawn(command, vec![]).await?;
            let drain = tokio::spawn(async move {
                while let Some(frame) = events.recv().await {
                    if let process::Frame::Barrier(ack) = frame {
                        let _ = ack.send(());
                    }
                }
            });
            let initialized=process.acp("initialize",json!({"protocolVersion":1,"clientCapabilities":{"fs":{"readTextFile":false,"writeTextFile":false},"terminal":false},"clientInfo":{"name":"Stardust-probe","version":"1"}}),Duration::from_secs(45)).await;
            let closed = process.close().await;
            drain.abort();
            let result = initialized?;
            if result["protocolVersion"] != 1 {
                return Err(AppError::Unsupported(
                    "Custom ACP must support protocol version 1".into(),
                ));
            }
            closed?;
            return Ok(CodeProbeReport {
                ready: true,
                node_version: None,
                package_version: None,
                protocol: "acp".into(),
                capabilities: vec![
                    "native_advertised_configuration".into(),
                    "native_required_permissions".into(),
                ],
                permission_mode: "native_required_operations".into(),
                diagnostic: None,
            });
        }
        let installed = self.installed(plugin)?;
        let version = installed.toolchain.validate().await?;
        let directory = self
            .root
            .join("Data/Runtime/Stardust/code/probes")
            .join(crate::interface::new_protocol_id("probe_workspace"));
        std::fs::create_dir_all(&directory)?;
        let launch = CodeHarnessLaunch {
            session_id: crate::interface::new_protocol_id("code_probe"),
            plugin: plugin.clone(),
            workspace: CodePreparedWorkspace {
                source_root: directory.to_string_lossy().into(),
                worktree_path: directory.to_string_lossy().into(),
                branch: "probe".into(),
                base_ref: String::new(),
            },
            route: configuration::probe_capture().route,
            reasoning: None,
            native_session_id: None,
        };
        let observer: CodeHarnessObserver = Arc::new(|_| async { Ok(()) }.boxed());
        let connection = driver::NativeConnection::open(
            &self.root,
            launch,
            &configuration::probe_capture(),
            Some(&installed),
            observer,
        )
        .await?;
        let permission_mode = connection.identity().permission_mode;
        connection.close().await?;
        Ok(CodeProbeReport {
            ready: true,
            node_version: Some(version),
            package_version: Some(installed.version),
            protocol: if plugin.kind == CodeHarnessKind::PiRpc {
                "pi_rpc"
            } else {
                "acp"
            }
            .into(),
            capabilities: vec![
                "retained_session".into(),
                "multi_turn".into(),
                "cancellation".into(),
                "explicit_resume".into(),
            ],
            permission_mode,
            diagnostic: None,
        })
    }
}
impl CodeHarnessPort for StardustCodeHarness {
    fn discover_runtime<'a>(
        &'a self,
        selection: &'a CodeRuntimeSelection,
    ) -> BoxFuture<'a, Result<CodeRuntimeDiscovery>> {
        async move {
            let discovered = async {
                let toolchain = Toolchain::discover(
                    selection.node_executable.as_deref(),
                    selection.npm_executable.as_deref(),
                )?;
                let version = toolchain.validate().await?;
                let directory = self.root.join("Data/Runtime/Stardust/code/toolchain");
                std::fs::create_dir_all(&directory)?;
                let npm = installer::bounded_command(
                    Command::new(external_path(&toolchain.node))
                        .arg(external_path(&toolchain.npm_cli))
                        .arg("--version")
                        .current_dir(external_path(&directory))
                        .env_clear()
                        .envs(installer::essential_env(&directory)),
                    Duration::from_secs(10),
                )
                .await?;
                Ok::<_, anyhow::Error>((toolchain, version, npm.trim().to_owned()))
            }
            .await;
            Ok(match discovered {
                Ok((t, node, npm)) => CodeRuntimeDiscovery {
                    ready: true,
                    node_executable: Some(t.node.to_string_lossy().into()),
                    npm_executable: Some(t.npm_cli.to_string_lossy().into()),
                    node_version: Some(node),
                    npm_version: Some(npm),
                    diagnostic: None,
                },
                Err(e) => CodeRuntimeDiscovery {
                    ready: false,
                    node_executable: selection.node_executable.clone(),
                    npm_executable: selection.npm_executable.clone(),
                    node_version: None,
                    npm_version: None,
                    diagnostic: Some(e.to_string()),
                },
            })
        }
        .boxed()
    }
    fn install<'a>(
        &'a self,
        request: &'a CodeInstallRequest,
    ) -> BoxFuture<'a, Result<CodeInstalledRuntime>> {
        async move {
            if request.kind == CodeHarnessKind::CustomAcp {
                return Err(AppError::Unsupported(
                    "Custom ACP is registered from an existing executable".into(),
                ));
            }
            let _lock = self.installation_lock.lock().await;
            let toolchain = Toolchain::discover(
                request.runtime.node_executable.as_deref(),
                request.runtime.npm_executable.as_deref(),
            )?;
            let installed =
                installer::install_package(&self.root, request.kind.plugin_id(), toolchain).await?;
            Ok(CodeInstalledRuntime {
                node_executable: installed.toolchain.node.to_string_lossy().into(),
                npm_executable: installed.toolchain.npm_cli.to_string_lossy().into(),
                entrypoint: installed.entry.to_string_lossy().into(),
                installation_root: installed.directory.to_string_lossy().into(),
                package_version: installed.version,
            })
        }
        .boxed()
    }
    fn probe<'a>(&'a self, plugin: &'a CodePlugin) -> BoxFuture<'a, Result<CodeProbeReport>> {
        async move { self.probe_inner(plugin).await }.boxed()
    }
    fn remove<'a>(&'a self, plugin: &'a CodePlugin) -> BoxFuture<'a, Result<()>> {
        async move {
            if plugin.kind == CodeHarnessKind::CustomAcp {
                return Ok(());
            }
            let _lock = self.installation_lock.lock().await;
            let path = self
                .root
                .join("Plugins/StardustCoding")
                .join(plugin.kind.plugin_id())
                .join(plugin.kind.version());
            if path.exists() {
                let parent = path.parent().unwrap().canonicalize()?;
                let canonical = path.canonicalize()?;
                if canonical.parent() != Some(parent.as_path())
                    || std::fs::symlink_metadata(&path)?.file_type().is_symlink()
                {
                    return Err(AppError::PermissionDenied(
                        "Managed installation path is not an exact owned directory".into(),
                    ));
                }
                std::fs::remove_dir_all(path)?;
            }
            Ok(())
        }
        .boxed()
    }
    fn prepare_workspace<'a>(
        &'a self,
        workspace_id: &'a str,
        request: &'a CodeWorkspacePrepareRequest,
    ) -> BoxFuture<'a, Result<CodePreparedWorkspace>> {
        async move {
            let prepared = worktree::prepare(
                &self.root,
                &request.source_root,
                workspace_id,
                request.base_ref.as_deref(),
            )
            .await?;
            Ok(CodePreparedWorkspace {
                source_root: prepared.source_root.to_string_lossy().into(),
                worktree_path: prepared.workspace_root.to_string_lossy().into(),
                branch: prepared.branch,
                base_ref: prepared.base_commit,
            })
        }
        .boxed()
    }
    fn capture_connection(
        &self,
        route: &CodeModelRoute,
    ) -> Result<Arc<dyn CodeCapturedConnection>> {
        Ok(Arc::new(configuration::capture((self.config)(), route)?))
    }
    fn open_session<'a>(
        &'a self,
        launch: CodeHarnessLaunch,
        captured: Arc<dyn CodeCapturedConnection>,
        observer: CodeHarnessObserver,
    ) -> BoxFuture<'a, Result<Arc<dyn CodeHarnessConnection>>> {
        async move {
            let captured = captured
                .as_any()
                .downcast_ref::<configuration::Captured>()
                .ok_or_else(|| {
                    AppError::Config(
                        "Coding connection snapshot came from a different infrastructure port"
                            .into(),
                    )
                })?;
            if captured.route != launch.route {
                return Err(AppError::Config(
                    "Coding route differs from its admitted connection snapshot".into(),
                ));
            }
            worktree::verify(&self.root, &launch.workspace).await?;
            let installed = if launch.plugin.kind == CodeHarnessKind::CustomAcp {
                None
            } else {
                let package = self.installed(&launch.plugin)?;
                package.toolchain.validate().await?;
                Some(package)
            };
            let connection = driver::NativeConnection::open(
                &self.root,
                launch,
                captured,
                installed.as_ref(),
                observer,
            )
            .await?;
            Ok(connection as Arc<dyn CodeHarnessConnection>)
        }
        .boxed()
    }
}

#[cfg(test)]
mod tests;
