//! Managed, exact-version npm installations of worker packages. Readiness
//! is established by a protocol handshake after this module validates the
//! installed dependency tree.
use super::paths::external_path;
use crate::interface::hub_worker::NpmPin;
use anyhow::{anyhow, bail, Context, Result};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};
use tokio::{io::AsyncReadExt, process::Command};

pub const COMMAND_OUTPUT_LIMIT: u64 = 4 * 1024 * 1024;

#[derive(Clone, Debug)]
pub struct Toolchain {
    pub node: PathBuf,
    pub npm_cli: PathBuf,
}
#[derive(Clone, Debug)]
pub struct InstalledPackage {
    pub directory: PathBuf,
    pub entry: PathBuf,
    pub toolchain: Toolchain,
    pub version: String,
}

fn path_command(name: &str) -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?).find_map(|directory| {
        #[cfg(windows)]
        let names = [
            format!("{name}.exe"),
            format!("{name}.cmd"),
            name.to_owned(),
        ];
        #[cfg(not(windows))]
        let names = [name.to_owned()];
        names
            .iter()
            .map(|n| directory.join(n))
            .find(|p| p.is_file())
    })
}
impl Toolchain {
    pub fn discover(node: Option<&str>, npm: Option<&str>) -> Result<Self> {
        let node = node
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .or_else(|| path_command("node"))
            .ok_or_else(|| {
                anyhow!("Node >=22.19 is required; configure its executable or add it to PATH")
            })?
            .canonicalize()?;
        let npm = npm
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .or_else(|| path_command("npm"))
            .ok_or_else(|| {
                anyhow!("npm is required; configure its executable or add it to PATH")
            })?;
        let npm_cli = if npm.extension().is_some_and(|e| e == "js") {
            npm
        } else if let Ok(real) = npm.canonicalize() {
            if real.extension().is_some_and(|e| e == "js") {
                real
            } else {
                npm.parent()
                    .unwrap_or(Path::new("."))
                    .join("node_modules/npm/bin/npm-cli.js")
            }
        } else {
            npm.parent()
                .unwrap_or(Path::new("."))
                .join("node_modules/npm/bin/npm-cli.js")
        };
        if !node.is_file() || !npm_cli.is_file() {
            bail!("Node/npm executable configuration is incomplete (npm-cli.js is required)");
        }
        Ok(Self {
            node,
            npm_cli: npm_cli.canonicalize()?,
        })
    }
    /// The Node version, checked against `requirements` (any one may match).
    pub async fn accepts(&self, requirements: &[String]) -> Result<String> {
        let directory = std::env::temp_dir();
        let out = bounded_command(
            Command::new(external_path(&self.node))
                .arg("--version")
                .current_dir(external_path(&directory))
                .env_clear()
                .envs(essential_env(&directory)),
            Duration::from_secs(10),
        )
        .await?;
        let version = out.trim().trim_start_matches('v');
        let parsed = semver::Version::parse(version)
            .with_context(|| format!("Node reported an unreadable version {version}"))?;
        let accepted = requirements.iter().any(|requirement| {
            semver::VersionReq::parse(requirement).is_ok_and(|req| req.matches(&parsed))
        });
        if !accepted {
            bail!(
                "This worker needs Node {}; found {version}",
                requirements.join(" or ")
            );
        }
        Ok(version.to_owned())
    }
}

pub fn essential_env(home: &Path) -> BTreeMap<String, String> {
    let mut env = BTreeMap::new();
    for name in [
        "PATH",
        "SystemRoot",
        "SYSTEMROOT",
        "WINDIR",
        "COMSPEC",
        "PATHEXT",
        "TEMP",
        "TMP",
        "TMPDIR",
        "LANG",
        "LC_ALL",
    ] {
        if let Ok(value) = std::env::var(name) {
            env.insert(name.to_owned(), value);
        }
    }
    env.insert("HOME".into(), external_path(home).to_string_lossy().into());
    env.insert(
        "USERPROFILE".into(),
        external_path(home).to_string_lossy().into(),
    );
    env
}
/// Runs `command` to completion within `timeout` and returns its stdout,
/// which must be UTF-8.
pub async fn bounded_command(command: &mut Command, timeout: Duration) -> Result<String> {
    String::from_utf8(bounded_output(command, timeout).await?).context("Command stdout is not UTF-8")
}
/// Runs `command` to completion within `timeout` and returns its stdout bytes;
/// output beyond the managed bound fails the command.
pub async fn bounded_output(command: &mut Command, timeout: Duration) -> Result<Vec<u8>> {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(0x08000000);
    #[cfg(unix)]
    command.process_group(0);
    let mut child = command.spawn()?;
    let _tree = super::process::ProcessTree::attach(&mut child)?;
    let mut stdout = child.stdout.take().unwrap().take(COMMAND_OUTPUT_LIMIT + 1);
    let mut stderr = child.stderr.take().unwrap().take(COMMAND_OUTPUT_LIMIT + 1);
    let operation = async {
        let mut out = Vec::new();
        let mut err = Vec::new();
        let (_, _, status) = tokio::try_join!(
            stdout.read_to_end(&mut out),
            stderr.read_to_end(&mut err),
            child.wait()
        )?;
        if out.len() as u64 > COMMAND_OUTPUT_LIMIT || err.len() as u64 > COMMAND_OUTPUT_LIMIT {
            bail!("Command output exceeded the managed bound");
        }
        if !status.success() {
            bail!(
                "Command failed ({status}): {}",
                String::from_utf8_lossy(&err)
                    .chars()
                    .take(2000)
                    .collect::<String>()
            );
        }
        Ok(out)
    };
    tokio::time::timeout(timeout, operation)
        .await
        .map_err(|_| anyhow!("Managed command timed out"))?
}

/// The installation of `pin` in `directory`, checked against the pin.
pub fn load_package(
    directory: &Path,
    pin: &NpmPin,
    toolchain: Toolchain,
) -> Result<InstalledPackage> {
    validate_package(directory, pin)?;
    Ok(InstalledPackage {
        entry: directory
            .join("node_modules")
            .join(&pin.package)
            .join(&pin.entry),
        directory: directory.to_path_buf(),
        toolchain,
        version: pin.version.clone(),
    })
}
fn validate_package(directory: &Path, pin: &NpmPin) -> Result<()> {
    let manifest_path = directory
        .join("node_modules")
        .join(&pin.package)
        .join("package.json");
    let metadata = std::fs::metadata(&manifest_path)?;
    if metadata.len() > 1024 * 1024 {
        bail!("Installed package manifest is oversized");
    }
    let manifest: Value = serde_json::from_slice(&std::fs::read(manifest_path)?)?;
    if manifest["name"] != pin.package.as_str() || manifest["version"] != pin.version.as_str() {
        bail!("Installed package does not match the pinned release");
    }
    let lock_path = directory.join("package-lock.json");
    if std::fs::metadata(&lock_path)?.len() > 16 * 1024 * 1024 {
        bail!("Installed package lock is oversized");
    }
    let lock: Value = serde_json::from_slice(&std::fs::read(lock_path)?)?;
    let key = format!("node_modules/{}", pin.package);
    if lock["packages"][&key]["version"] != pin.version.as_str()
        || lock["packages"][&key]["integrity"] != pin.integrity.as_str()
    {
        bail!("Pinned package integrity does not match the official release");
    }
    let path = directory
        .join("node_modules")
        .join(&pin.package)
        .join(&pin.entry);
    if !path.is_file() || !path.canonicalize()?.starts_with(directory.canonicalize()?) {
        bail!("Installed worker entry is missing or escapes its managed installation");
    }
    Ok(())
}
/// Installs `pin` into `parent/<version>` through a staged directory that is
/// renamed into place only after the dependency tree checks out.
pub async fn install_package(
    parent: &Path,
    pin: &NpmPin,
    toolchain: Toolchain,
) -> Result<InstalledPackage> {
    toolchain.accepts(&pin.node).await?;
    let destination = parent.join(&pin.version);
    if let Ok(installed) = load_package(&destination, pin, toolchain.clone()) {
        return Ok(installed);
    }
    std::fs::create_dir_all(parent)?;
    if destination.exists() {
        bail!("An invalid installation already exists; preserve it and explicitly repair the managed installation");
    }
    let stage = parent.join(crate::interface::new_protocol_id("install_stage"));
    std::fs::create_dir(&stage)?;
    let stage = stage.canonicalize()?;
    std::fs::write(
        stage.join("user.npmrc"),
        "registry=https://registry.npmjs.org/\nignore-scripts=true\naudit=false\nfund=false\n",
    )?;
    std::fs::write(stage.join("global.npmrc"), "")?;
    let mut command = Command::new(external_path(&toolchain.node));
    command
        .arg(external_path(&toolchain.npm_cli))
        .args([
            "install",
            "--save-exact",
            "--ignore-scripts",
            "--no-audit",
            "--no-fund",
            "--include=optional",
            "--bin-links=false",
        ])
        .arg(format!("{}@{}", pin.package, pin.version))
        .arg("--prefix")
        .arg(external_path(&stage))
        .current_dir(external_path(&stage))
        .env_clear()
        .envs(essential_env(&stage))
        .env(
            "NPM_CONFIG_USERCONFIG",
            external_path(&stage.join("user.npmrc")),
        )
        .env(
            "NPM_CONFIG_GLOBALCONFIG",
            external_path(&stage.join("global.npmrc")),
        )
        .env("NPM_CONFIG_CACHE", external_path(&parent.join("npm-cache")));
    bounded_command(&mut command, Duration::from_secs(1200)).await?;
    validate_package(&stage, pin)?;
    let mut check = Command::new(external_path(&toolchain.node));
    check
        .arg(external_path(&toolchain.npm_cli))
        .args(["ls", "--all", "--json"])
        .arg("--prefix")
        .arg(external_path(&stage))
        .current_dir(external_path(&stage))
        .env_clear()
        .envs(essential_env(&stage))
        .env(
            "NPM_CONFIG_USERCONFIG",
            external_path(&stage.join("user.npmrc")),
        )
        .env(
            "NPM_CONFIG_GLOBALCONFIG",
            external_path(&stage.join("global.npmrc")),
        );
    bounded_command(&mut check, Duration::from_secs(60))
        .await
        .context("Installed dependency closure is incomplete")?;
    // No ready status is published until the caller completes a handshake.
    std::fs::rename(&stage, &destination)?;
    load_package(&destination, pin, toolchain)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_managed_installation_matches_its_pin_exactly() {
        let root = std::env::temp_dir().join(crate::interface::new_protocol_id("pinned_install"));
        let pin = NpmPin {
            package: "@scope/agent".into(),
            version: "1.2.3".into(),
            integrity: format!("sha512-{}==", "B".repeat(86)),
            entry: "dist/index.js".into(),
            node: vec![">=20.0.0".into()],
        };
        let package = root.join("node_modules/@scope/agent");
        std::fs::create_dir_all(package.join("dist")).unwrap();
        std::fs::write(package.join("dist/index.js"), "").unwrap();
        std::fs::write(
            package.join("package.json"),
            r#"{"name":"@scope/agent","version":"1.2.3"}"#,
        )
        .unwrap();
        let lock = |integrity: &str| {
            serde_json::json!({"packages": {"node_modules/@scope/agent": {"version": "1.2.3", "integrity": integrity}}})
                .to_string()
        };
        std::fs::write(root.join("package-lock.json"), lock(&pin.integrity)).unwrap();
        let toolchain = Toolchain {
            node: root.join("node"),
            npm_cli: root.join("npm-cli.js"),
        };
        let installed = load_package(&root, &pin, toolchain.clone()).unwrap();
        assert!(installed
            .entry
            .ends_with("node_modules/@scope/agent/dist/index.js"));
        std::fs::write(root.join("package-lock.json"), lock("sha512-other")).unwrap();
        assert!(load_package(&root, &pin, toolchain.clone()).is_err());
        let mut newer = pin.clone();
        newer.version = "1.2.4".into();
        assert!(load_package(&root, &newer, toolchain).is_err());
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn secret_environment_is_not_forwarded() {
        let e = essential_env(Path::new("managed"));
        assert!(!e.contains_key("OPENAI_API_KEY"));
        assert!(!e.contains_key("DEEPSEEK_API_KEY"));
        assert_eq!(e["HOME"], "managed");
    }
}
