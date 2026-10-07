//! The coding worker port: one external coding agent process speaking Pi RPC
//! or ACP, seen as a session that takes prompts and reports normalized
//! events. Launch data carries credentials only as values to redact; it is
//! never wire data. Worker plugin manifests (the `worker` section of a
//! `PluginManifest`) are defined here so the hub can read them.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::Arc;

use futures::future::BoxFuture;
use serde::{Deserialize, Serialize};

use crate::Result;

/// Calls one turn may announce before the worker is stopped.
pub const MAX_WORKER_CALLS_PER_TURN: usize = 4096;
/// Permission requests one turn may leave open at once.
pub const MAX_WORKER_PENDING_PERMISSIONS: usize = 64;
/// Assistant message text retained while a Pi message streams.
pub const MAX_WORKER_MESSAGE_BYTES: usize = 4 * 1024 * 1024;
/// Cancelled turn ids a session remembers to fence late callbacks.
pub const MAX_WORKER_CANCELLED_TURNS: usize = 256;

/// The provider and model a Pi process must report active.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PiModel {
    pub provider: String,
    pub id: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WorkerProtocol {
    PiRpc {
        model: Option<PiModel>,
        /// When set, Pi's session file must lie inside this directory.
        session_root: Option<PathBuf>,
    },
    Acp {
        /// An advertised value of the session's model option to select;
        /// `None` keeps the agent's own default.
        model_value: Option<String>,
    },
}

/// A fully prepared process: the environment is exactly `env`.
#[derive(Clone, Debug)]
pub struct WorkerCommand {
    pub program: OsString,
    pub args: Vec<OsString>,
    pub cwd: PathBuf,
    pub env: BTreeMap<String, String>,
}

#[derive(Clone, Debug)]
pub struct WorkerLaunch {
    pub protocol: WorkerProtocol,
    pub command: WorkerCommand,
    /// Values that must never reach an event, such as a provider key.
    pub secrets: Vec<String>,
    /// The directory the agent works in.
    pub workspace: PathBuf,
    /// A native session to resume instead of starting a new one.
    pub resume: Option<String>,
    /// A Pi thinking level or ACP reasoning value.
    pub reasoning: Option<String>,
    pub turn_timeout_seconds: u64,
}

/// A worker's JSON-RPC request id, which its answer must echo.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(untagged)]
pub enum WorkerRequestId {
    String(String),
    Integer(i64),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkerOption {
    pub id: String,
    pub name: String,
    /// The protocol's hint, such as `allow_once` or `reject_always`.
    pub kind: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkerConfigChoice {
    pub value: String,
    pub name: String,
    pub group: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkerConfigOption {
    pub id: String,
    pub name: String,
    pub category: Option<String>,
    pub current_value: String,
    pub options: Vec<WorkerConfigChoice>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkerToolOutcome {
    Succeeded,
    Failed,
    /// A permission gate refused the call before it ran.
    NotExecuted,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum WorkerEvent {
    Text {
        delta: String,
    },
    /// A call the worker announced with its input. It may still be waiting
    /// for permission; a call starts at most once.
    ToolStart {
        call_id: String,
        tool: String,
        input: String,
    },
    ToolEnd {
        call_id: String,
        outcome: WorkerToolOutcome,
        output: String,
    },
    PermissionRequest {
        request_id: WorkerRequestId,
        call_id: String,
        description: String,
        options: Vec<WorkerOption>,
    },
    Config {
        options: Vec<WorkerConfigOption>,
    },
    /// The process ended without being closed.
    Exit {
        code: Option<i32>,
        message: String,
    },
}

#[derive(Clone, Debug)]
pub struct WorkerUpdate {
    /// The turn the event belongs to; `None` between turns.
    pub turn_id: Option<String>,
    pub event: WorkerEvent,
}

/// Receives every event in order. An error stops the worker process.
pub type WorkerObserver = Arc<dyn Fn(WorkerUpdate) -> BoxFuture<'static, Result<()>> + Send + Sync>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkerTurnOutcome {
    Completed,
    Failed,
    Cancelled,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkerTurnResult {
    pub outcome: WorkerTurnOutcome,
    pub stop_reason: Option<String>,
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkerIdentity {
    pub native_session_id: String,
    /// Unique per launched process; answers bind to it.
    pub process_generation: String,
    pub config_options: Vec<WorkerConfigOption>,
}

pub trait WorkerSession: Send + Sync {
    fn identity(&self) -> WorkerIdentity;
    /// Runs one turn until the worker settles it.
    fn prompt<'a>(
        &'a self,
        turn_id: &'a str,
        text: &'a str,
    ) -> BoxFuture<'a, Result<WorkerTurnResult>>;
    /// Fences the turn at once; a turn not yet sent is never sent.
    fn cancel_turn<'a>(&'a self, turn_id: &'a str) -> BoxFuture<'a, Result<()>>;
    /// Answers an open permission request with one of its options.
    fn answer_permission<'a>(
        &'a self,
        request_id: &'a WorkerRequestId,
        option_id: &'a str,
    ) -> BoxFuture<'a, Result<()>>;
    fn close<'a>(&'a self) -> BoxFuture<'a, Result<()>>;
}

pub trait WorkerPort: Send + Sync {
    /// Starts the process and completes the protocol handshake.
    fn open<'a>(
        &'a self,
        launch: WorkerLaunch,
        observer: WorkerObserver,
    ) -> BoxFuture<'a, Result<Arc<dyn WorkerSession>>>;
}

/// Workbench provider APIs a provider login may carry.
pub const WORKER_PROVIDER_APIS: [&str; 4] =
    ["openai_chat", "openai_responses", "anthropic", "gemini"];
/// Settings a manifest may offer; the hub knows what each one does.
pub const WORKER_SETTINGS: [&str; 2] = ["model", "reasoning"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkerProtocolKind {
    PiRpc,
    Acp,
}

/// A managed npm installation pinned by version and integrity.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NpmPin {
    pub package: String,
    pub version: String,
    pub integrity: String,
    /// The program file, relative to the package root.
    pub entry: String,
    /// Node versions the package runs on; any one may match.
    pub node: Vec<String>,
}

/// A command found on `PATH`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WorkerDetect {
    pub command: String,
    /// The npm package behind the command, whose `package.json` names the
    /// installed version.
    #[serde(default)]
    pub package: Option<String>,
    /// Arguments that print the version when no package says it.
    #[serde(default)]
    pub version_args: Vec<String>,
    /// The versions this manifest was tested with; others are `degraded`.
    pub tested: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkerLoginKind {
    /// The agent's own login and configuration.
    Own,
    /// A Workbench provider, in an owned home.
    Provider,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum ProviderLogin {
    /// Pi's models file names the provider.
    PiModels { apis: Vec<String> },
    /// Environment variables carry the provider.
    Environment {
        apis: Vec<String>,
        key_variable: String,
        #[serde(default)]
        base_url_variable: Option<String>,
        #[serde(default)]
        model_variable: Option<String>,
    },
}

impl ProviderLogin {
    pub fn apis(&self) -> &[String] {
        match self {
            Self::PiModels { apis } | Self::Environment { apis, .. } => apis,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WorkerLoginModes {
    pub preferred: WorkerLoginKind,
    pub own: bool,
    #[serde(default)]
    pub provider: Option<ProviderLogin>,
}

impl WorkerLoginModes {
    pub fn allows(&self, kind: WorkerLoginKind) -> bool {
        match kind {
            WorkerLoginKind::Own => self.own,
            WorkerLoginKind::Provider => self.provider.is_some(),
        }
    }
}

/// A setting the UI renders: `model` or `reasoning`, free text when it
/// lists no choices.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WorkerSetting {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub choices: Vec<String>,
}

/// The worker section of a plugin manifest.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WorkerManifest {
    pub protocol: WorkerProtocolKind,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub install: Option<NpmPin>,
    #[serde(default)]
    pub detect: Option<WorkerDetect>,
    /// An absolute program path; custom plugins only.
    #[serde(default)]
    pub executable: Option<String>,
    pub login: WorkerLoginModes,
    #[serde(default)]
    pub settings: Vec<WorkerSetting>,
}

/// The parts of a plugin manifest file the hub reads.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkerPluginManifest {
    pub id: String,
    pub name: String,
    pub version: String,
    pub worker: WorkerManifest,
}

fn manifest_error(message: impl Into<String>) -> crate::AppError {
    crate::AppError::Config(message.into())
}

fn single_line(text: &str, max: usize) -> bool {
    !text.trim().is_empty() && text.len() <= max && !text.chars().any(char::is_control)
}

/// One to 32 lowercase letters, digits, `_` or `-`, starting with a letter or digit.
pub fn valid_worker_plugin_id(id: &str) -> bool {
    let mut bytes = id.bytes();
    id.len() <= 32
        && bytes
            .next()
            .is_some_and(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        && bytes.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-'))
}

/// An ordinary uppercase environment variable the worker may receive.
pub fn valid_worker_variable(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && !name.as_bytes()[0].is_ascii_digit()
        && name
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
        && ![
            "PATH",
            "HOME",
            "USERPROFILE",
            "SYSTEMROOT",
            "COMSPEC",
            "APPDATA",
            "LOCALAPPDATA",
            "HTTP_PROXY",
            "HTTPS_PROXY",
            "ALL_PROXY",
            "NO_PROXY",
        ]
        .contains(&name)
        && !["PI_", "DSH_", "NODE_", "NPM_", "XDG_", "GIT_"]
            .iter()
            .any(|prefix| name.starts_with(prefix))
}

fn valid_npm_package(name: &str) -> bool {
    let plain = |part: &str| {
        !part.is_empty()
            && part.len() <= 214
            && !part.starts_with('.')
            && part.bytes().all(|b| {
                b.is_ascii_lowercase()
                    || b.is_ascii_digit()
                    || matches!(b, b'-' | b'.' | b'_' | b'~')
            })
    };
    match name.strip_prefix('@').map(|rest| rest.split_once('/')) {
        Some(Some((scope, package))) => plain(scope) && plain(package),
        Some(None) => false,
        None => plain(name),
    }
}

fn valid_relative_file(path: &str) -> bool {
    single_line(path, 256)
        && !path.starts_with('/')
        && !path.contains('\\')
        && !path.contains(':')
        && path
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..")
}

const CREDENTIAL_FLAGS: [&str; 4] = ["--api-key", "--token", "--password", "--secret"];

impl WorkerManifest {
    /// Checks the manifest. Custom plugins run an absolute executable; presets
    /// install a pinned package or find a command on `PATH`.
    pub fn validate(&self, custom: bool) -> crate::Result<()> {
        if custom {
            if self.executable.is_none() || self.install.is_some() || self.detect.is_some() {
                return Err(manifest_error(
                    "A custom worker runs one absolute executable",
                ));
            }
            if self.protocol != WorkerProtocolKind::Acp {
                return Err(manifest_error("A custom worker speaks ACP"));
            }
        } else if self.executable.is_some() || (self.install.is_none() && self.detect.is_none()) {
            return Err(manifest_error(
                "A preset worker installs a pinned package or finds a command",
            ));
        }
        if let Some(executable) = &self.executable {
            let path = std::path::Path::new(executable);
            let stem = path
                .file_stem()
                .and_then(|stem| stem.to_str())
                .unwrap_or_default()
                .to_ascii_lowercase();
            if !single_line(executable, 4096) || !path.is_absolute() {
                return Err(manifest_error(
                    "The worker executable must be an absolute path",
                ));
            }
            if matches!(
                stem.as_str(),
                "sh" | "bash" | "zsh" | "cmd" | "powershell" | "pwsh"
            ) {
                return Err(manifest_error(
                    "The worker must run a program directly, not a shell",
                ));
            }
        }
        if self.args.len() > 32
            || self.args.iter().any(|arg| {
                arg.len() > 512
                    || arg.chars().any(char::is_control)
                    || CREDENTIAL_FLAGS
                        .iter()
                        .any(|flag| arg == flag || arg.starts_with(&format!("{flag}=")))
            })
        {
            return Err(manifest_error(
                "Worker arguments are at most 32 single lines without credentials",
            ));
        }
        if let Some(pin) = &self.install {
            if !valid_npm_package(&pin.package)
                || semver::Version::parse(&pin.version).is_err()
                || !pin.integrity.starts_with("sha512-")
                || pin.integrity.len() != 95
                || !valid_relative_file(&pin.entry)
                || pin.node.is_empty()
                || pin.node.len() > 4
                || pin
                    .node
                    .iter()
                    .any(|req| semver::VersionReq::parse(req).is_err())
            {
                return Err(manifest_error(
                    "A worker install pins a package, an exact version, its sha512 integrity, an entry file and Node versions",
                ));
            }
        }
        if let Some(detect) = &self.detect {
            if !detect
                .command
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
                || detect.command.is_empty()
                || detect.command.len() > 64
                || detect
                    .package
                    .as_deref()
                    .is_some_and(|p| !valid_npm_package(p))
                || detect.version_args.len() > 4
                || detect.version_args.iter().any(|arg| !single_line(arg, 64))
                || semver::VersionReq::parse(&detect.tested).is_err()
            {
                return Err(manifest_error(
                    "Worker detection names a plain command and its tested versions",
                ));
            }
        }
        let login = &self.login;
        if !login.allows(login.preferred) {
            return Err(manifest_error(
                "The preferred login must be one the worker allows",
            ));
        }
        if let Some(provider) = &login.provider {
            let matches_protocol = matches!(
                (self.protocol, provider),
                (WorkerProtocolKind::PiRpc, ProviderLogin::PiModels { .. })
                    | (WorkerProtocolKind::Acp, ProviderLogin::Environment { .. })
            );
            let apis = provider.apis();
            if !matches_protocol
                || apis.is_empty()
                || apis
                    .iter()
                    .any(|api| !WORKER_PROVIDER_APIS.contains(&api.as_str()))
            {
                return Err(manifest_error(
                    "A provider login fits the protocol and names Workbench provider APIs",
                ));
            }
            if let ProviderLogin::Environment {
                key_variable,
                base_url_variable,
                model_variable,
                ..
            } = provider
            {
                let names = [
                    Some(key_variable),
                    base_url_variable.as_ref(),
                    model_variable.as_ref(),
                ];
                let mut seen = std::collections::HashSet::new();
                if names
                    .into_iter()
                    .flatten()
                    .any(|name| !valid_worker_variable(name) || !seen.insert(name))
                {
                    return Err(manifest_error(
                        "Provider variables are distinct ordinary uppercase names",
                    ));
                }
            }
        }
        let mut ids = std::collections::HashSet::new();
        for setting in &self.settings {
            if !WORKER_SETTINGS.contains(&setting.id.as_str())
                || !ids.insert(setting.id.as_str())
                || !single_line(&setting.name, 120)
                || setting.choices.len() > 64
                || setting
                    .choices
                    .iter()
                    .any(|choice| !single_line(choice, 128))
            {
                return Err(manifest_error(
                    "Worker settings are `model` or `reasoning`, each once, with short choices",
                ));
            }
        }
        Ok(())
    }
}

impl WorkerPluginManifest {
    pub fn validate(&self, custom: bool) -> crate::Result<()> {
        if !valid_worker_plugin_id(&self.id) {
            return Err(manifest_error(
                "A worker plugin id has 1-32 lowercase letters, digits, `_` or `-`",
            ));
        }
        if !single_line(&self.name, 240) || self.name.chars().count() > 80 {
            return Err(manifest_error("A worker plugin name has 1-80 characters"));
        }
        self.worker.validate(custom)
    }
}

#[cfg(test)]
mod manifest_tests {
    use super::*;

    fn preset() -> WorkerManifest {
        WorkerManifest {
            protocol: WorkerProtocolKind::Acp,
            args: vec!["--acp".into()],
            install: Some(NpmPin {
                package: "@google/gemini-cli".into(),
                version: "0.62.0".into(),
                integrity: format!("sha512-{}==", "A".repeat(86)),
                entry: "bundle/gemini.js".into(),
                node: vec![">=20.0.0".into()],
            }),
            detect: Some(WorkerDetect {
                command: "gemini".into(),
                package: Some("@google/gemini-cli".into()),
                version_args: vec!["--version".into()],
                tested: "=0.62.0".into(),
            }),
            executable: None,
            login: WorkerLoginModes {
                preferred: WorkerLoginKind::Own,
                own: true,
                provider: None,
            },
            settings: vec![WorkerSetting {
                id: "model".into(),
                name: "Model".into(),
                choices: vec![],
            }],
        }
    }

    #[test]
    fn preset_manifests_pin_or_detect_and_stay_bounded() {
        preset().validate(false).unwrap();
        assert!(preset().validate(true).is_err(), "a preset is not custom");
        let mut broken = preset();
        broken.install.as_mut().unwrap().entry = "../escape.js".into();
        assert!(broken.validate(false).is_err());
        let mut broken = preset();
        broken.install.as_mut().unwrap().version = "latest".into();
        assert!(broken.validate(false).is_err());
        let mut broken = preset();
        broken.args.push("--api-key=sk".into());
        assert!(broken.validate(false).is_err());
        let mut broken = preset();
        broken.detect.as_mut().unwrap().command = "../gemini".into();
        assert!(broken.validate(false).is_err());
        let mut broken = preset();
        broken.settings.push(WorkerSetting {
            id: "temperature".into(),
            name: "T".into(),
            choices: vec![],
        });
        assert!(broken.validate(false).is_err());
        let mut broken = preset();
        broken.login.preferred = WorkerLoginKind::Provider;
        assert!(
            broken.validate(false).is_err(),
            "no provider login declared"
        );
    }

    #[test]
    fn provider_logins_fit_their_protocol() {
        let mut manifest = preset();
        manifest.login.provider = Some(ProviderLogin::Environment {
            apis: vec!["anthropic".into()],
            key_variable: "ANTHROPIC_API_KEY".into(),
            base_url_variable: Some("ANTHROPIC_BASE_URL".into()),
            model_variable: Some("ANTHROPIC_MODEL".into()),
        });
        manifest.validate(false).unwrap();
        manifest.login.provider = Some(ProviderLogin::PiModels {
            apis: vec!["anthropic".into()],
        });
        assert!(
            manifest.validate(false).is_err(),
            "Pi's models file is for Pi"
        );
        for (key, api) in [("PATH", "anthropic"), ("ANTHROPIC_API_KEY", "bedrock")] {
            manifest.login.provider = Some(ProviderLogin::Environment {
                apis: vec![api.into()],
                key_variable: key.into(),
                base_url_variable: None,
                model_variable: None,
            });
            assert!(manifest.validate(false).is_err(), "{key} {api}");
        }
    }

    #[test]
    fn custom_manifests_run_one_executable_over_acp() {
        let executable = std::env::current_exe()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        let custom = WorkerManifest {
            install: None,
            detect: None,
            executable: Some(executable),
            ..preset()
        };
        custom.validate(true).unwrap();
        let shell = WorkerManifest {
            executable: Some(if cfg!(windows) {
                r"C:\Windows\System32\cmd.exe".into()
            } else {
                "/bin/sh".into()
            }),
            ..custom.clone()
        };
        assert!(shell.validate(true).is_err());
        let relative = WorkerManifest {
            executable: Some("agent".into()),
            ..custom.clone()
        };
        assert!(relative.validate(true).is_err());
        let pi = WorkerManifest {
            protocol: WorkerProtocolKind::PiRpc,
            ..custom
        };
        assert!(pi.validate(true).is_err());
        assert!(valid_worker_plugin_id("claude-code"));
        assert!(!valid_worker_plugin_id("Claude"));
    }
}
