//! Where a worker plugin's program comes from and whether its version was
//! tested: the managed installation of its pin, a command on `PATH`, or a
//! custom plugin's executable.
use super::installer::{bounded_command, essential_env, load_package, InstalledPackage, Toolchain};
use crate::domain::stardust::hub::{HubWorkerHealth, HubWorkerSource};
use crate::interface::hub_worker::WorkerManifest;
use serde_json::Value;
use std::{
    ffi::OsStr,
    path::{Path, PathBuf},
    time::Duration,
};
use tokio::process::Command;

/// A resolved worker program.
#[derive(Clone, Debug)]
pub enum WorkerProgram {
    /// The managed Node runs the pinned package's entry.
    Managed(InstalledPackage),
    /// A command on `PATH` or a custom executable runs directly.
    Direct(PathBuf),
}

#[derive(Clone, Debug)]
pub struct WorkerDetection {
    pub program: Option<WorkerProgram>,
    pub source: Option<HubWorkerSource>,
    pub version: Option<String>,
    pub health: HubWorkerHealth,
    pub detail: Option<String>,
}

impl WorkerDetection {
    fn unsupported(detail: String) -> Self {
        Self {
            program: None,
            source: None,
            version: None,
            health: HubWorkerHealth::Unsupported,
            detail: Some(detail),
        }
    }
}

/// The version named by the `package.json` of the npm package behind a
/// command: a Windows global shim's `node_modules`, a Unix prefix's
/// `lib/node_modules`, or the package a symlinked command resolves into.
fn npm_version(command: &Path, package: &str) -> Option<String> {
    let mut candidates = vec![];
    if let Some(directory) = command.parent() {
        candidates.push(
            directory
                .join("node_modules")
                .join(package)
                .join("package.json"),
        );
        candidates.push(
            directory
                .join("../lib/node_modules")
                .join(package)
                .join("package.json"),
        );
    }
    if let Ok(real) = command.canonicalize() {
        candidates.extend(
            real.ancestors()
                .skip(1)
                .take(6)
                .map(|dir| dir.join("package.json")),
        );
    }
    candidates.into_iter().find_map(|file| {
        let bytes = std::fs::read(file)
            .ok()
            .filter(|bytes| bytes.len() <= 1024 * 1024)?;
        let manifest: Value = serde_json::from_slice(&bytes).ok()?;
        (manifest["name"] == package)
            .then(|| manifest["version"].as_str().map(str::to_owned))
            .flatten()
    })
}

/// The first token of `output` that reads as a semantic version.
pub fn version_in(output: &str) -> Option<String> {
    output.split_whitespace().find_map(|token| {
        let token = token
            .trim_start_matches('v')
            .trim_end_matches(|c: char| !c.is_ascii_alphanumeric());
        semver::Version::parse(token).ok().map(|_| token.to_owned())
    })
}

async fn version_from_args(command: &Path, args: &[String]) -> Option<String> {
    if args.is_empty() {
        return None;
    }
    let directory = std::env::temp_dir();
    let mut native = Command::new(command);
    native
        .args(args)
        .current_dir(&directory)
        .env_clear()
        .envs(essential_env(&directory));
    let output = bounded_command(&mut native, Duration::from_secs(10))
        .await
        .ok()?;
    version_in(&output)
}

/// Resolves the program of a plugin. `managed` is its installation
/// directory (`Plugins/HubWorkers/<id>`); `search` is the `PATH` to search.
pub async fn detect(manifest: &WorkerManifest, managed: &Path, search: &OsStr) -> WorkerDetection {
    if let Some(executable) = &manifest.executable {
        let path = PathBuf::from(executable);
        return if path.is_file() {
            WorkerDetection {
                program: Some(WorkerProgram::Direct(path)),
                source: Some(HubWorkerSource::Executable),
                version: None,
                health: HubWorkerHealth::Degraded,
                detail: Some("自定义插件未经测试".into()),
            }
        } else {
            WorkerDetection::unsupported(format!("找不到可执行文件 {executable}"))
        };
    }
    if let Some(pin) = &manifest.install {
        let directory = managed.join(&pin.version);
        if directory.exists() {
            let toolchain = match Toolchain::discover(None, None) {
                Ok(toolchain) => toolchain,
                Err(error) => {
                    return WorkerDetection::unsupported(format!(
                        "托管安装需要 Node 与 npm：{error}"
                    ))
                }
            };
            return match load_package(&directory, pin, toolchain) {
                Ok(installed) => match installed.toolchain.accepts(&pin.node).await {
                    Ok(_) => WorkerDetection {
                        version: Some(installed.version.clone()),
                        program: Some(WorkerProgram::Managed(installed)),
                        source: Some(HubWorkerSource::Managed),
                        health: HubWorkerHealth::Supported,
                        detail: None,
                    },
                    Err(error) => WorkerDetection::unsupported(error.to_string()),
                },
                Err(error) => {
                    WorkerDetection::unsupported(format!("托管安装已损坏，请重新安装：{error}"))
                }
            };
        }
    }
    let found = manifest.detect.as_ref().and_then(|detect| {
        crate::infra::tool_discovery::find_command_in(&detect.command, search)
            .map(|path| (detect, path))
    });
    let Some((detect, path)) = found else {
        return WorkerDetection::unsupported(match &manifest.install {
            Some(pin) => format!("尚未安装；可安装固定版本 {}", pin.version),
            None => "尚未安装".into(),
        });
    };
    let mut version = detect
        .package
        .as_deref()
        .and_then(|package| npm_version(&path, package));
    if version.is_none() {
        version = version_from_args(&path, &detect.version_args).await;
    }
    let tested = semver::VersionReq::parse(&detect.tested).ok();
    let (health, detail) = match (&version, &tested) {
        (Some(found), Some(tested))
            if semver::Version::parse(found).is_ok_and(|v| tested.matches(&v)) =>
        {
            (HubWorkerHealth::Supported, None)
        }
        (Some(found), _) => (
            HubWorkerHealth::Degraded,
            Some(format!(
                "版本 {found} 未经测试（已测试：{}）",
                detect.tested
            )),
        ),
        (None, _) => (HubWorkerHealth::Degraded, Some("无法确定版本".into())),
    };
    WorkerDetection {
        program: Some(WorkerProgram::Direct(path)),
        source: Some(HubWorkerSource::System),
        version,
        health,
        detail,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::interface::hub_worker::{
        NpmPin, WorkerDetect, WorkerLoginKind, WorkerLoginModes, WorkerProtocolKind,
    };

    fn manifest() -> WorkerManifest {
        WorkerManifest {
            protocol: WorkerProtocolKind::Acp,
            args: vec![],
            install: Some(NpmPin {
                package: "@scope/fake-agent".into(),
                version: "1.2.3".into(),
                integrity: format!("sha512-{}==", "C".repeat(86)),
                entry: "dist/index.js".into(),
                node: vec![">=20.0.0".into()],
            }),
            detect: Some(WorkerDetect {
                command: "fake-agent".into(),
                package: Some("@scope/fake-agent".into()),
                version_args: vec![],
                tested: "=1.2.3".into(),
            }),
            executable: None,
            login: WorkerLoginModes {
                preferred: WorkerLoginKind::Own,
                own: true,
                provider: None,
            },
            settings: vec![],
        }
    }

    /// A fake npm global prefix: the command and its package.
    fn prefix(version: &str) -> PathBuf {
        let root = std::env::temp_dir().join(crate::interface::new_protocol_id("fake-npm-prefix"));
        let package = root.join("node_modules/@scope/fake-agent");
        std::fs::create_dir_all(&package).unwrap();
        std::fs::write(
            package.join("package.json"),
            format!(r#"{{"name":"@scope/fake-agent","version":"{version}"}}"#),
        )
        .unwrap();
        let command = if cfg!(windows) {
            "fake-agent.cmd"
        } else {
            "fake-agent"
        };
        std::fs::write(root.join(command), "#!/bin/sh\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(root.join(command), std::fs::Permissions::from_mode(0o755))
                .unwrap();
        }
        root
    }

    #[tokio::test]
    async fn path_commands_report_whether_their_version_was_tested() {
        let nowhere = std::env::temp_dir().join(crate::interface::new_protocol_id("no-managed"));
        let tested = prefix("1.2.3");
        let found = detect(&manifest(), &nowhere, tested.as_os_str()).await;
        assert_eq!(found.health, HubWorkerHealth::Supported);
        assert_eq!(found.source, Some(HubWorkerSource::System));
        assert_eq!(found.version.as_deref(), Some("1.2.3"));
        assert!(matches!(found.program, Some(WorkerProgram::Direct(_))));

        let newer = prefix("1.3.0");
        let found = detect(&manifest(), &nowhere, newer.as_os_str()).await;
        assert_eq!(found.health, HubWorkerHealth::Degraded);
        assert!(found.detail.unwrap().contains("1.3.0"));

        let empty = std::env::temp_dir().join(crate::interface::new_protocol_id("empty-path"));
        std::fs::create_dir_all(&empty).unwrap();
        let missing = detect(&manifest(), &nowhere, empty.as_os_str()).await;
        assert_eq!(missing.health, HubWorkerHealth::Unsupported);
        assert!(missing.detail.unwrap().contains("1.2.3"), "offers the pin");
        for dir in [tested, newer, empty] {
            std::fs::remove_dir_all(dir).unwrap();
        }
    }

    #[tokio::test]
    async fn a_damaged_managed_installation_is_never_bypassed() {
        let managed = std::env::temp_dir().join(crate::interface::new_protocol_id("managed"));
        std::fs::create_dir_all(managed.join("1.2.3")).unwrap();
        let tested = prefix("1.2.3");
        let found = detect(&manifest(), &managed, tested.as_os_str()).await;
        assert_eq!(found.health, HubWorkerHealth::Unsupported);
        assert!(found.program.is_none());
        std::fs::remove_dir_all(managed).unwrap();
        std::fs::remove_dir_all(tested).unwrap();
    }

    #[tokio::test]
    async fn custom_executables_run_untested() {
        let custom = WorkerManifest {
            install: None,
            detect: None,
            executable: Some(std::env::current_exe().unwrap().to_string_lossy().into()),
            ..manifest()
        };
        let found = detect(&custom, Path::new("unused"), OsStr::new("")).await;
        assert_eq!(
            (found.health, found.source),
            (HubWorkerHealth::Degraded, Some(HubWorkerSource::Executable))
        );
        let gone = WorkerManifest {
            executable: Some(
                std::env::temp_dir()
                    .join("no-such-agent.exe")
                    .to_string_lossy()
                    .into(),
            ),
            ..custom
        };
        assert_eq!(
            detect(&gone, Path::new("unused"), OsStr::new(""))
                .await
                .health,
            HubWorkerHealth::Unsupported
        );
    }

    #[test]
    fn versions_are_read_from_command_output() {
        assert_eq!(version_in("codex-acp 2.1.1").as_deref(), Some("2.1.1"));
        assert_eq!(version_in("v0.62.0\n").as_deref(), Some("0.62.0"));
        assert_eq!(
            version_in("pi version 1.0.0-rc.1,").as_deref(),
            Some("1.0.0-rc.1")
        );
        assert_eq!(version_in("unknown"), None);
    }
}
