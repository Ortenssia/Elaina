//! Managed, exact-version npm installations. Readiness is established by the
//! protocol driver after this module validates the installed dependency tree.
use crate::infra::hub_worker::paths::external_path;
use anyhow::{anyhow, bail, Context, Result};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};
use tokio::{io::AsyncReadExt, process::Command};

pub(super) const PI_PACKAGE: &str = "@earendil-works/pi-coding-agent";
pub(super) const DSH_PACKAGE: &str = "@deepseek-ai/dsh";
pub(super) const PI_VERSION: &str = "1.0.0";
pub(super) const DSH_VERSION: &str = "0.2.0-rc.2";
const PI_INTEGRITY: &str = "sha512-/FtbxoSQU/mEv1QnichJjRjqteqaIaMWxmhB4G367+MwZfX7/DI5B9YAg5lqbN7nztFskBEtUSZ+FlmMBECtMw==";
const DSH_INTEGRITY: &str = "sha512-EAJ3gPNcVt/uv8X19PMm9NkVhWgT7xXNMk0UKCVm+IQ5rpSQOcsMUa0HWlnYYVybKMsccjcRB21vVVsaXQ6IdA==";
pub(super) const COMMAND_OUTPUT_LIMIT: u64 = 4 * 1024 * 1024;

#[derive(Clone, Debug)]
pub(super) struct Toolchain {
    pub node: PathBuf,
    pub npm_cli: PathBuf,
}
#[derive(Clone, Debug)]
pub(super) struct InstalledPackage {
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
    pub async fn validate(&self) -> Result<String> {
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
        let numbers = version
            .split('.')
            .take(3)
            .map(str::parse::<u32>)
            .collect::<std::result::Result<Vec<_>, _>>()?;
        if numbers.len() != 3
            || numbers[0] < 22
            || numbers[0] == 23
            || (numbers[0] == 22 && numbers[1] < 19)
        {
            bail!("Managed harnesses require Node 22.19+ in the 22.x series, or Node >=24; found {version}");
        }
        Ok(version.to_owned())
    }
}

pub(super) fn essential_env(home: &Path) -> BTreeMap<String, String> {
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
pub(super) async fn bounded_command(command: &mut Command, timeout: Duration) -> Result<String> {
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
    let _tree = crate::infra::hub_worker::process::ProcessTree::attach(&mut child)?;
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
        Ok(String::from_utf8(out).context("Command stdout is not UTF-8")?)
    };
    tokio::time::timeout(timeout, operation)
        .await
        .map_err(|_| anyhow!("Managed command timed out"))?
}

pub(super) fn package_spec(
    kind: &str,
) -> Result<(&'static str, &'static str, &'static str, &'static str)> {
    match kind {
        "pi" => Ok((PI_PACKAGE, PI_VERSION, "dist/bundle/cli.js", PI_INTEGRITY)),
        "deepseek-harness" => Ok((DSH_PACKAGE, DSH_VERSION, "lib/bin.js", DSH_INTEGRITY)),
        _ => bail!("Unknown managed coding harness"),
    }
}
pub(super) fn load_package(
    root: &Path,
    kind: &str,
    toolchain: Toolchain,
) -> Result<InstalledPackage> {
    let (package, version, entry, integrity) = package_spec(kind)?;
    let directory = root.join("Plugins/StardustCoding").join(kind).join(version);
    validate_package(&directory, package, version, entry, integrity)?;
    Ok(InstalledPackage {
        entry: directory.join("node_modules").join(package).join(entry),
        directory,
        toolchain,
        version: version.into(),
    })
}
fn validate_package(
    directory: &Path,
    package: &str,
    version: &str,
    entry: &str,
    integrity: &str,
) -> Result<()> {
    let manifest_path = directory
        .join("node_modules")
        .join(package)
        .join("package.json");
    let metadata = std::fs::metadata(&manifest_path)?;
    if metadata.len() > 1024 * 1024 {
        bail!("Installed package manifest is oversized");
    }
    let manifest: Value = serde_json::from_slice(&std::fs::read(manifest_path)?)?;
    if manifest["name"] != package || manifest["version"] != version {
        bail!("Installed package does not match the pinned release");
    }
    let lock_path = directory.join("package-lock.json");
    if std::fs::metadata(&lock_path)?.len() > 16 * 1024 * 1024 {
        bail!("Installed package lock is oversized");
    }
    let lock: Value = serde_json::from_slice(&std::fs::read(lock_path)?)?;
    let key = format!("node_modules/{package}");
    if lock["packages"][&key]["version"] != version
        || lock["packages"][&key]["integrity"] != integrity
    {
        bail!("Pinned package integrity does not match the official release");
    }
    let path = directory.join("node_modules").join(package).join(entry);
    if !path.is_file() || !path.canonicalize()?.starts_with(directory.canonicalize()?) {
        bail!("Installed harness entry is missing or escapes its managed installation");
    }
    Ok(())
}
pub(super) async fn install_package(
    root: &Path,
    kind: &str,
    toolchain: Toolchain,
) -> Result<InstalledPackage> {
    toolchain.validate().await?;
    if let Ok(installed) = load_package(root, kind, toolchain.clone()) {
        return Ok(installed);
    }
    let (package, version, entry, integrity) = package_spec(kind)?;
    let parent = root.join("Plugins/StardustCoding").join(kind);
    std::fs::create_dir_all(&parent)?;
    let destination = parent.join(version);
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
        .arg(format!("{package}@{version}"))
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
    bounded_command(&mut command, Duration::from_secs(600)).await?;
    validate_package(&stage, package, version, entry, integrity)?;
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
    // No ready status is published until the caller completes the actual handshake.
    std::fs::rename(&stage, &destination)?;
    load_package(root, kind, toolchain)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_versions_and_unknown_kind() {
        assert_eq!(package_spec("pi").unwrap().1, "1.0.0");
        assert!(package_spec("other").is_err());
    }
    #[test]
    fn secret_environment_is_not_forwarded() {
        let e = essential_env(Path::new("managed"));
        assert!(!e.contains_key("OPENAI_API_KEY"));
        assert!(!e.contains_key("DEEPSEEK_API_KEY"));
        assert_eq!(e["HOME"], "managed");
    }
}
