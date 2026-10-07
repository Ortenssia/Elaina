//! Coding Hub worker plugin state: what the user chose, the managed
//! installation and the last probe. Custom rows also hold their manifest;
//! callers check choices against the plugin's manifest before saving.

use super::{from_json, to_i64, to_json, to_u64, PostgresWorkbenchRepository};
use crate::domain::stardust::hub::{
    HubCustomWorker, HubWorkerChoice, HubWorkerInstallation, HubWorkerPlugin, HubWorkerProbe,
};
use crate::infra::database::postgres::{PgExecutor, PgTransaction};
use crate::interface::hub_worker::{valid_worker_plugin_id, WorkerLoginKind};
use crate::{AppError, Result};
use serde_json::Value;
use tokio_postgres::Row;

const COLUMNS: &str = "id,revision,name,manifest,enabled,login,route,settings,installation,probe,\
    created_at,updated_at";

fn now() -> String {
    chrono::Utc::now().to_rfc3339()
}

fn missing(id: &str) -> AppError {
    AppError::NotFound(format!("编码插件「{id}」尚未设置"))
}

fn conflict(code: &str, message: &str) -> AppError {
    AppError::Conflict {
        code: code.into(),
        message: message.into(),
        details: Value::Null,
    }
}

fn stale() -> AppError {
    conflict(
        "WORKBENCH_HUB_WORKER_STALE",
        "编码插件已被修改，请刷新后再试",
    )
}

fn login_text(login: WorkerLoginKind) -> &'static str {
    match login {
        WorkerLoginKind::Own => "own",
        WorkerLoginKind::Provider => "provider",
    }
}

fn plugin_from_row(row: &Row) -> Result<HubWorkerPlugin> {
    let name: Option<String> = row.get(2);
    let manifest: Option<Value> = row.get(3);
    let login: String = row.get(5);
    let custom = match (name, manifest) {
        (Some(name), Some(manifest)) => Some(HubCustomWorker {
            name,
            manifest: from_json(manifest)?,
        }),
        _ => None,
    };
    Ok(HubWorkerPlugin {
        id: row.get(0),
        revision: to_u64(row.get(1))?,
        custom,
        choice: HubWorkerChoice {
            enabled: row.get(4),
            login: match login.as_str() {
                "own" => WorkerLoginKind::Own,
                "provider" => WorkerLoginKind::Provider,
                other => return Err(AppError::Database(format!("Unknown worker login {other}"))),
            },
            route: row.get::<_, Option<Value>>(6).map(from_json).transpose()?,
            settings: from_json(row.get(7))?,
        },
        installation: row.get::<_, Option<Value>>(8).map(from_json).transpose()?,
        probe: row.get::<_, Option<Value>>(9).map(from_json).transpose()?,
        created_at: row.get(10),
        updated_at: row.get(11),
    })
}

fn lock(tx: &mut PgTransaction<'_>, id: &str) -> Result<Option<HubWorkerPlugin>> {
    tx.query_opt(
        &format!("SELECT {COLUMNS} FROM workbench_hub_worker_plugins WHERE id=$1 FOR UPDATE"),
        &[&id],
    )?
    .as_ref()
    .map(plugin_from_row)
    .transpose()
}

impl PostgresWorkbenchRepository {
    /// Every plugin the user has set up, by id.
    pub fn hub_worker_plugins(&self) -> Result<Vec<HubWorkerPlugin>> {
        let mut connection = self.database.connection()?;
        connection
            .query(
                &format!("SELECT {COLUMNS} FROM workbench_hub_worker_plugins ORDER BY id"),
                &[],
            )?
            .iter()
            .map(plugin_from_row)
            .collect()
    }

    pub fn hub_worker_plugin(&self, id: &str) -> Result<Option<HubWorkerPlugin>> {
        let mut connection = self.database.connection()?;
        connection
            .query_opt(
                &format!("SELECT {COLUMNS} FROM workbench_hub_worker_plugins WHERE id=$1"),
                &[&id],
            )?
            .as_ref()
            .map(plugin_from_row)
            .transpose()
    }

    /// Saves a plugin's choice; a custom plugin also saves its definition.
    /// `expected_revision` is `None` exactly when the plugin has no row yet.
    pub fn save_hub_worker_plugin(
        &self,
        id: &str,
        expected_revision: Option<u64>,
        custom: Option<&HubCustomWorker>,
        choice: &HubWorkerChoice,
    ) -> Result<HubWorkerPlugin> {
        if !valid_worker_plugin_id(id) {
            return Err(AppError::Config("无效的编码插件标识".into()));
        }
        if let Some(custom) = custom {
            custom.manifest.validate(true)?;
            choice.validate(&custom.manifest)?;
        }
        let mut connection = self.database.connection()?;
        let mut tx = connection.transaction()?;
        let existing = lock(&mut tx, id)?;
        let stamp = now();
        let params_route = choice.route.as_ref().map(to_json).transpose()?;
        let params_custom = custom
            .map(|custom| to_json(&custom.manifest).map(|manifest| (custom.name.clone(), manifest)))
            .transpose()?;
        let (name, manifest) = match params_custom {
            Some((name, manifest)) => (Some(name), Some(manifest)),
            None => (None, None),
        };
        let row = match (existing, expected_revision) {
            (None, None) => tx.query_opt(
                &format!(
                    "INSERT INTO workbench_hub_worker_plugins({COLUMNS})
                     VALUES($1,1,$2,$3,$4,$5,$6,$7,NULL,NULL,$8,$8) RETURNING {COLUMNS}"
                ),
                &[
                    &id,
                    &name,
                    &manifest,
                    &choice.enabled,
                    &login_text(choice.login),
                    &params_route,
                    &to_json(&choice.settings)?,
                    &stamp,
                ],
            )?,
            (Some(existing), Some(revision)) if existing.revision == revision => {
                if existing.custom.is_some() != custom.is_some() {
                    return Err(conflict(
                        "WORKBENCH_HUB_WORKER_KIND",
                        "预设插件与自定义插件不能互相转换",
                    ));
                }
                tx.query_opt(
                    &format!(
                        "UPDATE workbench_hub_worker_plugins
                         SET name=$2,manifest=$3,enabled=$4,login=$5,route=$6,settings=$7,
                             revision=revision+1,updated_at=$8
                         WHERE id=$1 RETURNING {COLUMNS}"
                    ),
                    &[
                        &id,
                        &name,
                        &manifest,
                        &choice.enabled,
                        &login_text(choice.login),
                        &params_route,
                        &to_json(&choice.settings)?,
                        &stamp,
                    ],
                )?
            }
            (None, Some(_)) => return Err(missing(id)),
            _ => return Err(stale()),
        };
        let plugin = plugin_from_row(&row.ok_or_else(|| missing(id))?)?;
        tx.commit()?;
        Ok(plugin)
    }

    /// Forgets a plugin's state; a custom plugin is removed entirely.
    pub fn delete_hub_worker_plugin(&self, id: &str, expected_revision: u64) -> Result<()> {
        let mut connection = self.database.connection()?;
        let deleted = connection.execute(
            "DELETE FROM workbench_hub_worker_plugins WHERE id=$1 AND revision=$2",
            &[&id, &to_i64(expected_revision)?],
        )?;
        if deleted == 0 {
            return match self.hub_worker_plugin(id)? {
                Some(_) => Err(stale()),
                None => Err(missing(id)),
            };
        }
        Ok(())
    }

    /// Records the managed installation, or its removal.
    pub fn record_hub_worker_installation(
        &self,
        id: &str,
        installation: Option<&HubWorkerInstallation>,
    ) -> Result<HubWorkerPlugin> {
        self.record(id, "installation", installation.map(to_json).transpose()?)
    }

    pub fn record_hub_worker_probe(
        &self,
        id: &str,
        probe: &HubWorkerProbe,
    ) -> Result<HubWorkerPlugin> {
        self.record(id, "probe", Some(to_json(probe)?))
    }

    fn record(&self, id: &str, column: &str, value: Option<Value>) -> Result<HubWorkerPlugin> {
        let mut connection = self.database.connection()?;
        let row = connection
            .query_opt(
                &format!(
                    "UPDATE workbench_hub_worker_plugins
                     SET {column}=$2,revision=revision+1,updated_at=$3
                     WHERE id=$1 RETURNING {COLUMNS}"
                ),
                &[&id, &value, &now()],
            )?
            .ok_or_else(|| missing(id))?;
        plugin_from_row(&row)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::stardust::hub::{HubProviderRoute, HubWorkerHealth, HubWorkerSource};
    use crate::interface::hub_worker::{WorkerLoginModes, WorkerManifest, WorkerProtocolKind};
    use std::collections::BTreeMap;

    fn choice() -> HubWorkerChoice {
        HubWorkerChoice {
            enabled: true,
            login: WorkerLoginKind::Own,
            route: None,
            settings: BTreeMap::new(),
        }
    }

    fn custom() -> HubCustomWorker {
        HubCustomWorker {
            name: "My agent".into(),
            manifest: WorkerManifest {
                protocol: WorkerProtocolKind::Acp,
                args: vec!["--acp".into()],
                install: None,
                detect: None,
                executable: Some(std::env::current_exe().unwrap().to_string_lossy().into()),
                login: WorkerLoginModes {
                    preferred: WorkerLoginKind::Own,
                    own: true,
                    provider: None,
                },
                settings: vec![],
            },
        }
    }

    #[test]
    fn plugin_state_round_trips_with_revision_checks() {
        let repo = PostgresWorkbenchRepository::new_for_tests().unwrap();
        assert!(repo.hub_worker_plugin("claude-code").unwrap().is_none());
        let saved = repo
            .save_hub_worker_plugin("claude-code", None, None, &choice())
            .unwrap();
        assert_eq!((saved.revision, saved.custom.is_none()), (1, true));
        assert!(matches!(
            repo.save_hub_worker_plugin("claude-code", None, None, &choice()),
            Err(AppError::Conflict { code, .. }) if code == "WORKBENCH_HUB_WORKER_STALE"
        ));
        let mut provider = choice();
        provider.login = WorkerLoginKind::Provider;
        provider.route = Some(HubProviderRoute {
            provider: "deepseek".into(),
            model: "deepseek-chat".into(),
        });
        provider.settings.insert("reasoning".into(), "high".into());
        let updated = repo
            .save_hub_worker_plugin("claude-code", Some(1), None, &provider)
            .unwrap();
        assert_eq!(updated.choice, provider);
        assert_eq!(updated.revision, 2);
        assert!(matches!(
            repo.save_hub_worker_plugin("missing", Some(1), None, &choice()),
            Err(AppError::NotFound(_))
        ));
        assert!(repo
            .save_hub_worker_plugin("Bad Id", None, None, &choice())
            .is_err());

        let installed = repo
            .record_hub_worker_installation(
                "claude-code",
                Some(&HubWorkerInstallation {
                    version: "0.86.0".into(),
                    directory: "/plugins/claude-code/0.86.0".into(),
                    installed_at: "now".into(),
                }),
            )
            .unwrap();
        assert_eq!(installed.installation.unwrap().version, "0.86.0");
        let probed = repo
            .record_hub_worker_probe(
                "claude-code",
                &HubWorkerProbe {
                    health: HubWorkerHealth::Degraded,
                    source: Some(HubWorkerSource::System),
                    version: Some("2.2.0".into()),
                    detail: Some("untested version".into()),
                    resume: None,
                    checked_at: "now".into(),
                },
            )
            .unwrap();
        assert_eq!(probed.revision, 4);
        assert_eq!(probed.probe.unwrap().health, HubWorkerHealth::Degraded);
        assert!(probed.installation.is_some(), "records keep each other");
        let removed = repo
            .record_hub_worker_installation("claude-code", None)
            .unwrap();
        assert!(removed.installation.is_none());
        assert!(repo
            .record_hub_worker_probe("missing", &probed_probe())
            .is_err());

        let made = repo
            .save_hub_worker_plugin("mine", None, Some(&custom()), &choice())
            .unwrap();
        assert_eq!(made.custom.as_ref().unwrap().name, "My agent");
        assert!(matches!(
            repo.save_hub_worker_plugin("mine", Some(1), None, &choice()),
            Err(AppError::Conflict { code, .. }) if code == "WORKBENCH_HUB_WORKER_KIND"
        ));
        let mut shell = custom();
        shell.manifest.executable = Some("relative-agent".into());
        assert!(repo
            .save_hub_worker_plugin("other", None, Some(&shell), &choice())
            .is_err());
        assert_eq!(
            repo.hub_worker_plugins()
                .unwrap()
                .iter()
                .map(|plugin| plugin.id.as_str())
                .collect::<Vec<_>>(),
            ["claude-code", "mine"]
        );
        assert!(matches!(
            repo.delete_hub_worker_plugin("mine", 9),
            Err(AppError::Conflict { .. })
        ));
        repo.delete_hub_worker_plugin("mine", 1).unwrap();
        assert!(matches!(
            repo.delete_hub_worker_plugin("mine", 1),
            Err(AppError::NotFound(_))
        ));
    }

    fn probed_probe() -> HubWorkerProbe {
        HubWorkerProbe {
            health: HubWorkerHealth::Unsupported,
            source: None,
            version: None,
            detail: None,
            resume: None,
            checked_at: "now".into(),
        }
    }
}
