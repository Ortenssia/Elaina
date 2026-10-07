//! The Code workspace's two managed harness pins, installed through the
//! worker installer (`infra::hub_worker::installer`) until the workspace is
//! deleted in Workbench 0.6 step 5.
pub(super) use crate::infra::hub_worker::installer::{
    bounded_command, essential_env, InstalledPackage, Toolchain,
};
use crate::interface::hub_worker::NpmPin;
use anyhow::{bail, Result};
use std::path::Path;

/// Node versions both harnesses run on.
const NODE: [&str; 2] = ["^22.19.0", ">=24.0.0"];

pub(super) fn pin(kind: &str) -> Result<NpmPin> {
    let (package, version, entry, integrity) = match kind {
        "pi" => (
            "@earendil-works/pi-coding-agent",
            "1.0.0",
            "dist/bundle/cli.js",
            "sha512-/FtbxoSQU/mEv1QnichJjRjqteqaIaMWxmhB4G367+MwZfX7/DI5B9YAg5lqbN7nztFskBEtUSZ+FlmMBECtMw==",
        ),
        "deepseek-harness" => (
            "@deepseek-ai/dsh",
            "0.2.0-rc.2",
            "lib/bin.js",
            "sha512-EAJ3gPNcVt/uv8X19PMm9NkVhWgT7xXNMk0UKCVm+IQ5rpSQOcsMUa0HWlnYYVybKMsccjcRB21vVVsaXQ6IdA==",
        ),
        _ => bail!("Unknown managed coding harness"),
    };
    Ok(NpmPin {
        package: package.into(),
        version: version.into(),
        integrity: integrity.into(),
        entry: entry.into(),
        node: NODE.iter().map(|req| (*req).into()).collect(),
    })
}

/// The Node version, when it suits the managed harnesses.
pub(super) async fn validate(toolchain: &Toolchain) -> Result<String> {
    toolchain
        .accepts(&NODE.iter().map(|req| (*req).into()).collect::<Vec<_>>())
        .await
}

fn parent(root: &Path, kind: &str) -> std::path::PathBuf {
    root.join("Plugins/StardustCoding").join(kind)
}

pub(super) fn load_package(
    root: &Path,
    kind: &str,
    toolchain: Toolchain,
) -> Result<InstalledPackage> {
    let pin = pin(kind)?;
    crate::infra::hub_worker::installer::load_package(
        &parent(root, kind).join(&pin.version),
        &pin,
        toolchain,
    )
}

pub(super) async fn install_package(
    root: &Path,
    kind: &str,
    toolchain: Toolchain,
) -> Result<InstalledPackage> {
    crate::infra::hub_worker::installer::install_package(
        &parent(root, kind),
        &pin(kind)?,
        toolchain,
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_versions_and_unknown_kind() {
        assert_eq!(pin("pi").unwrap().version, "1.0.0");
        assert!(pin("other").is_err());
    }
}
