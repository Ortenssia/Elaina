//! Worker plugins as the hub sees them: the presets and the user's custom
//! plugins, each with its stored choice, managed installation and last probe.
use super::{lock_error, HubService};
use crate::domain::stardust::hub::{
    HubCustomWorker, HubWorkerChoice, HubWorkerHealth, HubWorkerInstallation, HubWorkerPlugin,
    HubWorkerProbe,
};
use crate::infra::hub_worker::{
    acp_initialize,
    detect::{detect, WorkerDetection},
    installer::{install_package, Toolchain},
    launch::{prepare, LaunchLogin, LaunchRequest},
    presets::{worker_preset, worker_presets},
};
use crate::interface::hub_worker::{WorkerManifest, WorkerProtocolKind};
use crate::{AppError, Result};
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HubWorkerView {
    pub id: String,
    pub name: String,
    pub preset: bool,
    pub manifest: WorkerManifest,
    /// `None` until the user saves anything for the plugin.
    pub revision: Option<u64>,
    pub choice: HubWorkerChoice,
    pub installation: Option<HubWorkerInstallation>,
    pub probe: Option<HubWorkerProbe>,
    pub installing: bool,
}

pub(crate) fn now() -> String {
    chrono::Utc::now().to_rfc3339()
}

fn probe_from(
    detection: &WorkerDetection,
    resume: Option<bool>,
    detail: Option<String>,
) -> HubWorkerProbe {
    HubWorkerProbe {
        health: detection.health,
        source: detection.source,
        version: detection.version.clone(),
        detail: detail.or_else(|| detection.detail.clone()),
        resume,
        checked_at: now(),
    }
}

impl HubService {
    fn view(&self, id: &str, stored: Option<HubWorkerPlugin>) -> Result<HubWorkerView> {
        let installing = self.installing.lock().map_err(lock_error)?.contains(id);
        let (name, manifest, preset) = match (worker_preset(id), &stored) {
            (Some(preset), _) => (preset.name.clone(), preset.worker.clone(), true),
            (
                None,
                Some(HubWorkerPlugin {
                    custom: Some(custom),
                    ..
                }),
            ) => (custom.name.clone(), custom.manifest.clone(), false),
            _ => return Err(AppError::NotFound(format!("没有编码插件「{id}」"))),
        };
        Ok(match stored {
            Some(stored) => HubWorkerView {
                id: id.into(),
                name,
                preset,
                revision: Some(stored.revision),
                choice: stored.choice,
                installation: stored.installation,
                probe: stored.probe,
                installing,
                manifest,
            },
            None => HubWorkerView {
                id: id.into(),
                name,
                preset,
                revision: None,
                choice: HubWorkerChoice::initial(&manifest),
                installation: None,
                probe: None,
                installing,
                manifest,
            },
        })
    }

    /// The presets in their order, then the custom plugins.
    pub fn workers(&self) -> Result<Vec<HubWorkerView>> {
        let mut stored: BTreeMap<String, HubWorkerPlugin> = self
            .store
            .hub_worker_plugins()?
            .into_iter()
            .map(|plugin| (plugin.id.clone(), plugin))
            .collect();
        let mut views = vec![];
        for preset in worker_presets() {
            views.push(self.view(&preset.id, stored.remove(&preset.id))?);
        }
        for (id, plugin) in stored {
            if plugin.custom.is_some() {
                views.push(self.view(&id, Some(plugin))?);
            }
        }
        Ok(views)
    }

    pub fn worker(&self, id: &str) -> Result<HubWorkerView> {
        self.view(id, self.store.hub_worker_plugin(id)?)
    }

    /// Saves the user's choice for a plugin.
    pub fn save_worker(
        &self,
        id: &str,
        expected_revision: Option<u64>,
        choice: &HubWorkerChoice,
    ) -> Result<HubWorkerView> {
        let current = self.worker(id)?;
        choice.validate(&current.manifest)?;
        let custom = self
            .store
            .hub_worker_plugin(id)?
            .and_then(|plugin| plugin.custom);
        let saved =
            self.store
                .save_hub_worker_plugin(id, expected_revision, custom.as_ref(), choice)?;
        let view = self.view(id, Some(saved))?;
        self.emit_worker(&view);
        Ok(view)
    }

    /// Creates or saves a custom ACP plugin.
    pub fn save_custom_worker(
        &self,
        id: &str,
        expected_revision: Option<u64>,
        custom: &HubCustomWorker,
        choice: &HubWorkerChoice,
    ) -> Result<HubWorkerView> {
        if worker_preset(id).is_some() {
            return Err(AppError::Conflict {
                code: "WORKBENCH_HUB_WORKER_PRESET".into(),
                message: format!("「{id}」是预设插件的标识"),
                details: serde_json::Value::Null,
            });
        }
        let name = custom.name.trim();
        if name.is_empty() || name.chars().count() > 80 || name.chars().any(char::is_control) {
            return Err(AppError::Config("插件名称须为 1～80 个字符".into()));
        }
        let saved =
            self.store
                .save_hub_worker_plugin(id, expected_revision, Some(custom), choice)?;
        let view = self.view(id, Some(saved))?;
        self.emit_worker(&view);
        Ok(view)
    }

    /// Forgets a plugin: a custom plugin disappears, a preset returns to its
    /// initial choice. Its managed installation is removed too.
    pub fn delete_worker(&self, id: &str, expected_revision: u64) -> Result<()> {
        self.ensure_not_running(id)?;
        if let Some(plugin) = self.store.hub_worker_plugin(id)? {
            if plugin.installation.is_some() {
                self.remove_managed(id)?;
            }
        }
        self.store.delete_hub_worker_plugin(id, expected_revision)?;
        if worker_preset(id).is_some() {
            if let Ok(view) = self.worker(id) {
                self.emit_worker(&view);
            }
        }
        Ok(())
    }

    fn ensure_not_running(&self, id: &str) -> Result<()> {
        let busy = self
            .store
            .hub_runs_with_status(&crate::domain::stardust::hub::ACTIVE_RUN_STATUSES)?
            .iter()
            .any(|run| run.plugin_id == id);
        if busy {
            return Err(AppError::Conflict {
                code: "WORKBENCH_HUB_WORKER_BUSY".into(),
                message: "这个插件还有正在进行的运行".into(),
                details: serde_json::Value::Null,
            });
        }
        Ok(())
    }

    /// A stored row for the plugin, created with its initial choice.
    fn ensure_row(&self, id: &str) -> Result<HubWorkerView> {
        let view = self.worker(id)?;
        if view.revision.is_some() {
            return Ok(view);
        }
        let saved = self
            .store
            .save_hub_worker_plugin(id, None, None, &view.choice)?;
        self.view(id, Some(saved))
    }

    fn remove_managed(&self, id: &str) -> Result<()> {
        let directory = self.paths.managed.join(id);
        if directory.exists() {
            let parent = self.paths.managed.canonicalize()?;
            let canonical = directory.canonicalize()?;
            if canonical.parent() != Some(parent.as_path())
                || std::fs::symlink_metadata(&directory)?
                    .file_type()
                    .is_symlink()
            {
                return Err(AppError::PermissionDenied(
                    "The managed installation is not an exact owned directory".into(),
                ));
            }
            std::fs::remove_dir_all(&canonical)?;
        }
        Ok(())
    }

    /// Starts installing a preset's pinned package in the background; a
    /// `hub_worker` event reports the outcome.
    pub fn install_worker(&self, id: &str) -> Result<HubWorkerView> {
        let view = self.ensure_row(id)?;
        let pin = view
            .manifest
            .install
            .clone()
            .ok_or_else(|| AppError::Unsupported("这个插件没有可托管安装的固定版本".into()))?;
        if !self
            .installing
            .lock()
            .map_err(lock_error)?
            .insert(id.to_owned())
        {
            return Err(AppError::Conflict {
                code: "WORKBENCH_HUB_WORKER_INSTALLING".into(),
                message: "插件正在安装".into(),
                details: serde_json::Value::Null,
            });
        }
        let this = self.this()?;
        let id = id.to_owned();
        tokio::spawn(async move {
            let parent = this.paths.managed.join(&id);
            let outcome = async {
                let toolchain = Toolchain::discover(None, None)?;
                install_package(&parent, &pin, toolchain).await
            }
            .await;
            let recorded = match outcome {
                Ok(installed) => this.store.record_hub_worker_installation(
                    &id,
                    Some(&HubWorkerInstallation {
                        version: installed.version.clone(),
                        directory: installed.directory.to_string_lossy().into_owned(),
                        installed_at: now(),
                    }),
                ),
                Err(error) => this.store.record_hub_worker_probe(
                    &id,
                    &HubWorkerProbe {
                        health: HubWorkerHealth::Unsupported,
                        source: None,
                        version: None,
                        detail: Some(format!("安装失败：{error}")),
                        resume: None,
                        checked_at: now(),
                    },
                ),
            };
            if let Ok(mut installing) = this.installing.lock() {
                installing.remove(&id);
            }
            if let Err(error) = recorded {
                tracing::error!("Could not record the installation of {id}: {error}");
            }
            let _ = this.probe_worker(&id).await;
        });
        self.worker(&view.id)
    }

    /// Removes a preset's managed installation.
    pub async fn remove_installation(&self, id: &str) -> Result<HubWorkerView> {
        self.ensure_not_running(id)?;
        self.ensure_row(id)?;
        self.remove_managed(id)?;
        self.store.record_hub_worker_installation(id, None)?;
        self.probe_worker(id).await
    }

    /// Detects the plugin's program and, for ACP agents, completes an
    /// `initialize` handshake that says whether they can resume sessions.
    pub async fn probe_worker(&self, id: &str) -> Result<HubWorkerView> {
        let view = self.ensure_row(id)?;
        let search = std::env::var_os("PATH").unwrap_or_default();
        let detection = detect(&view.manifest, &self.paths.managed.join(id), &search).await;
        let (resume, detail) = match (&detection.program, view.manifest.protocol) {
            (Some(_), WorkerProtocolKind::PiRpc) => (Some(true), None),
            (Some(program), WorkerProtocolKind::Acp) => {
                let scratch = self
                    .paths
                    .runs
                    .join(crate::interface::new_protocol_id("probe"));
                std::fs::create_dir_all(&scratch)?;
                let settings = BTreeMap::new();
                let handshake = async {
                    let launch = prepare(LaunchRequest {
                        manifest: &view.manifest,
                        program,
                        login: LaunchLogin::Own,
                        settings: &settings,
                        workspace: &scratch,
                        directory: &scratch,
                        resume: None,
                        turn_timeout_seconds: 60,
                        native_shell: None,
                    })?;
                    acp_initialize(&launch.command)
                        .await
                        .map_err(|error| anyhow::anyhow!("{error}"))
                }
                .await;
                let _ = std::fs::remove_dir_all(&scratch);
                match handshake {
                    Ok(agent) => (Some(agent.resume || agent.load), None),
                    Err(error) => (None, Some(format!("握手失败：{error}"))),
                }
            }
            (None, _) => (None, None),
        };
        let mut probe = probe_from(&detection, resume, detail.clone());
        if detail.is_some() {
            probe.health = HubWorkerHealth::Unsupported;
        }
        let stored = self.store.record_hub_worker_probe(id, &probe)?;
        let view = self.view(id, Some(stored))?;
        self.emit_worker(&view);
        Ok(view)
    }
}
