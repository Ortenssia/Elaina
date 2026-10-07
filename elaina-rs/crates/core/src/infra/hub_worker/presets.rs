//! The built-in worker presets (Workbench 0.6, decision D3): plugin manifest
//! files embedded in the binary, each a `PluginManifest` with a worker
//! section. Their pins change only with a recorded preset check.
use crate::interface::hub_worker::WorkerPluginManifest;
use std::sync::LazyLock;

pub(crate) const FILES: [(&str, &str); 4] = [
    ("pi", include_str!("presets/pi.json")),
    ("claude-code", include_str!("presets/claude-code.json")),
    ("codex", include_str!("presets/codex.json")),
    ("gemini-cli", include_str!("presets/gemini-cli.json")),
];

static PRESETS: LazyLock<Vec<WorkerPluginManifest>> = LazyLock::new(|| {
    FILES
        .iter()
        .map(|(_, file)| serde_json::from_str(file).expect("preset manifests are checked by tests"))
        .collect()
});

/// Every preset, in the order the UI lists them.
pub fn worker_presets() -> &'static [WorkerPluginManifest] {
    &PRESETS
}

pub fn worker_preset(id: &str) -> Option<&'static WorkerPluginManifest> {
    PRESETS.iter().find(|preset| preset.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::interface::hub_worker::{WorkerLoginKind, WorkerProtocolKind};

    #[test]
    fn every_preset_is_a_valid_pinned_manifest() {
        for (id, file) in FILES {
            let preset: WorkerPluginManifest = serde_json::from_str(file).unwrap();
            assert_eq!(preset.id, id);
            preset.validate(false).unwrap();
            let pin = preset.worker.install.as_ref().unwrap();
            let detect = preset.worker.detect.as_ref().unwrap();
            assert_eq!(detect.package.as_deref(), Some(pin.package.as_str()));
            assert!(
                semver::VersionReq::parse(&detect.tested)
                    .unwrap()
                    .matches(&semver::Version::parse(&pin.version).unwrap()),
                "{id}: the pin is a tested version"
            );
        }
        assert_eq!(worker_presets().len(), 4);
        let pi = worker_preset("pi").unwrap();
        assert_eq!(pi.worker.protocol, WorkerProtocolKind::PiRpc);
        assert_eq!(pi.worker.login.preferred, WorkerLoginKind::Provider);
        assert!(worker_preset("codex")
            .unwrap()
            .worker
            .login
            .provider
            .is_none());
        assert!(worker_preset("gemini-cli")
            .unwrap()
            .worker
            .login
            .provider
            .is_none());
        assert!(worker_preset("deepseek-harness").is_none(), "retired in D3");
    }
}
