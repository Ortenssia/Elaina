//! Turns a worker plugin — its manifest, resolved program, login and
//! settings — into a `WorkerLaunch`. Own login passes the user's home and
//! configuration directories and no credential variables; provider login
//! runs in an owned home with the selected Workbench provider.
use super::{detect::WorkerProgram, paths::external_path, pi_rpc, platform::selected_runtime_path};
use crate::infra::loader::config::{ProviderApiType, ProviderConfig};
use crate::interface::hub_worker::*;
use anyhow::{anyhow, bail, Result};
use std::{
    collections::BTreeMap,
    ffi::OsString,
    path::{Path, PathBuf},
};

/// Variables every worker gets from the process environment.
const BASE_VARIABLES: [&str; 14] = [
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
    "TZ",
    "TERM",
    "COLORTERM",
];
/// Where an agent with its own login finds its configuration.
const HOME_VARIABLES: [&str; 10] = [
    "HOME",
    "USERPROFILE",
    "HOMEDRIVE",
    "HOMEPATH",
    "APPDATA",
    "LOCALAPPDATA",
    "XDG_CONFIG_HOME",
    "XDG_DATA_HOME",
    "XDG_CACHE_HOME",
    "XDG_STATE_HOME",
];

pub enum LaunchLogin<'a> {
    Own,
    Provider {
        provider: &'a ProviderConfig,
        model: &'a str,
    },
}

pub struct LaunchRequest<'a> {
    pub manifest: &'a WorkerManifest,
    pub program: &'a WorkerProgram,
    pub login: LaunchLogin<'a>,
    /// Values of the manifest's settings.
    pub settings: &'a BTreeMap<String, String>,
    pub workspace: &'a Path,
    /// An owned directory for this session (its `home/` and the Pi
    /// permission extension).
    pub directory: &'a Path,
    pub resume: Option<String>,
    pub turn_timeout_seconds: u64,
    /// Pi on Windows with a provider login needs Git Bash as its shell.
    pub native_shell: Option<&'a Path>,
}

fn variables(names: &[&str]) -> BTreeMap<String, String> {
    names
        .iter()
        .filter_map(|name| {
            std::env::var(name)
                .ok()
                .map(|value| ((*name).to_owned(), value))
        })
        .collect()
}

fn api_name(api: ProviderApiType) -> &'static str {
    match api {
        ProviderApiType::OpenaiChat => "openai_chat",
        ProviderApiType::OpenaiResponses => "openai_responses",
        ProviderApiType::Anthropic => "anthropic",
        ProviderApiType::Gemini => "gemini",
        ProviderApiType::Ollama => "ollama",
        ProviderApiType::AzureOpenai => "azure_openai",
    }
}

/// Checks a provider for a worker and returns its request timeout.
pub fn check_provider(provider: &ProviderConfig, model: &str, apis: &[String]) -> Result<u64> {
    if model.is_empty()
        || model.trim() != model
        || model.len() > 512
        || model.chars().any(char::is_control)
    {
        bail!("A provider login needs a bounded model id");
    }
    let api = api_name(provider.api_type);
    if !apis.iter().any(|allowed| allowed == api) {
        bail!("This worker cannot use a {api} provider");
    }
    let url = reqwest::Url::parse(&provider.base_url)?;
    if !matches!(url.scheme(), "http" | "https")
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        bail!("The provider URL must be HTTP(S) without credentials, query or fragment");
    }
    let timeout = u64::from(
        provider
            .model_parameters
            .get(model)
            .and_then(|parameters| parameters.timeout_seconds)
            .unwrap_or(provider.timeout_seconds),
    );
    if !(1..=900).contains(&timeout) {
        bail!("The provider timeout must be 1-900 seconds");
    }
    Ok(timeout)
}

pub fn prepare(request: LaunchRequest<'_>) -> Result<WorkerLaunch> {
    let manifest = request.manifest;
    let mut env = variables(&BASE_VARIABLES);
    let (program, mut args): (OsString, Vec<OsString>) = match request.program {
        WorkerProgram::Managed(installed) => {
            let path = selected_runtime_path(
                &installed.toolchain.node,
                env.get("PATH").map_or("", String::as_str),
            )?;
            env.insert("PATH".into(), path);
            (
                external_path(&installed.toolchain.node).into(),
                vec![external_path(&installed.entry).into()],
            )
        }
        WorkerProgram::Direct(path) => (path.clone().into_os_string(), vec![]),
    };
    args.extend(manifest.args.iter().map(OsString::from));
    let setting = |id: &str| request.settings.get(id).cloned();
    let mut secrets = vec![];
    let mut turn_timeout = request.turn_timeout_seconds;
    let mut acp_model = setting("model");
    let mut pi_model = None;
    let mut session_root: Option<PathBuf> = None;
    match &request.login {
        LaunchLogin::Own => env.extend(variables(&HOME_VARIABLES)),
        LaunchLogin::Provider { provider, model } => {
            let declared = manifest
                .login
                .provider
                .as_ref()
                .ok_or_else(|| anyhow!("This worker has no provider login"))?;
            let timeout = check_provider(provider, model, declared.apis())?;
            turn_timeout = turn_timeout.min(timeout);
            let home = request.directory.join("home");
            std::fs::create_dir_all(&home)?;
            if home.join(".env").exists() {
                bail!("An owned worker home must not contain a .env file");
            }
            let owned = external_path(&home).to_string_lossy().into_owned();
            for name in ["HOME", "USERPROFILE"] {
                env.insert(name.into(), owned.clone());
            }
            env.insert(
                "APPDATA".into(),
                external_path(&home.join("AppData/Roaming"))
                    .to_string_lossy()
                    .into(),
            );
            env.insert(
                "LOCALAPPDATA".into(),
                external_path(&home.join("AppData/Local"))
                    .to_string_lossy()
                    .into(),
            );
            if !provider.api_key.is_empty() {
                secrets.push(provider.api_key.clone());
            }
            match declared {
                ProviderLogin::PiModels { .. } => {
                    pi_rpc::write_provider_home(
                        &home,
                        provider,
                        model,
                        timeout,
                        request.native_shell,
                    )?;
                    env.extend(pi_rpc::provider_environment(&home, &provider.api_key));
                    args.extend(pi_rpc::provider_args(&home, model));
                    pi_model = Some(PiModel {
                        provider: pi_rpc::PROVIDER_ID.into(),
                        id: (*model).to_owned(),
                    });
                    session_root = Some(home.clone());
                }
                ProviderLogin::Environment {
                    key_variable,
                    base_url_variable,
                    model_variable,
                    ..
                } => {
                    env.insert(key_variable.clone(), provider.api_key.clone());
                    if let Some(variable) = base_url_variable {
                        env.insert(variable.clone(), provider.base_url.clone());
                    }
                    match model_variable {
                        Some(variable) => {
                            env.insert(variable.clone(), (*model).to_owned());
                            acp_model = None;
                        }
                        None => acp_model = Some((*model).to_owned()),
                    }
                }
            }
        }
    }
    let protocol = match manifest.protocol {
        WorkerProtocolKind::PiRpc => {
            args.extend(pi_rpc::launch_args(
                request.directory,
                request.resume.as_deref(),
            )?);
            WorkerProtocol::PiRpc {
                model: pi_model,
                session_root,
            }
        }
        WorkerProtocolKind::Acp => WorkerProtocol::Acp {
            model_value: acp_model,
        },
    };
    Ok(WorkerLaunch {
        protocol,
        command: WorkerCommand {
            program,
            args,
            cwd: request.workspace.to_path_buf(),
            env,
        },
        secrets,
        workspace: request.workspace.to_path_buf(),
        resume: request.resume,
        reasoning: setting("reasoning"),
        turn_timeout_seconds: turn_timeout,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infra::hub_worker::presets::worker_preset;

    struct Scratch(PathBuf);
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    fn scratch() -> Scratch {
        let dir = std::env::temp_dir().join(crate::interface::new_protocol_id("worker-launch"));
        std::fs::create_dir_all(&dir).unwrap();
        Scratch(dir)
    }

    fn provider(api: ProviderApiType) -> ProviderConfig {
        ProviderConfig {
            model_parameters: Default::default(),
            api_type: api,
            base_url: "https://api.example.test/v1".into(),
            api_key: "sk-launch-test-secret".into(),
            timeout_seconds: 120,
            max_tokens: 4096,
            temperature: 0.0,
        }
    }

    fn request<'a>(
        id: &str,
        program: &'a WorkerProgram,
        login: LaunchLogin<'a>,
        settings: &'a BTreeMap<String, String>,
        dir: &'a Path,
    ) -> LaunchRequest<'a> {
        LaunchRequest {
            manifest: &worker_preset(id).unwrap().worker,
            program,
            login,
            settings,
            workspace: dir,
            directory: dir,
            resume: None,
            turn_timeout_seconds: 900,
            native_shell: None,
        }
    }

    #[test]
    fn own_login_passes_the_users_home_and_no_credentials() {
        let dir = scratch();
        let program = WorkerProgram::Direct(PathBuf::from("claude-agent-acp"));
        let settings = BTreeMap::from([("model".to_owned(), "opus".to_owned())]);
        let launch = prepare(request(
            "claude-code",
            &program,
            LaunchLogin::Own,
            &settings,
            &dir.0,
        ))
        .unwrap();
        let env = &launch.command.env;
        for name in ["HOME", "USERPROFILE"] {
            if let Ok(value) = std::env::var(name) {
                assert_eq!(env.get(name), Some(&value));
            }
        }
        for name in [
            "ANTHROPIC_API_KEY",
            "OPENAI_API_KEY",
            "DEEPSEEK_API_KEY",
            "ELAINA_DATABASE_URL",
        ] {
            assert!(!env.contains_key(name), "{name} leaked");
        }
        assert!(launch.secrets.is_empty());
        assert_eq!(
            launch.protocol,
            WorkerProtocol::Acp {
                model_value: Some("opus".into())
            }
        );
        assert_eq!(launch.command.cwd, dir.0);
    }

    #[test]
    fn an_environment_provider_login_fills_the_declared_variables_in_an_owned_home() {
        let dir = scratch();
        let program = WorkerProgram::Direct(PathBuf::from("claude-agent-acp"));
        let settings = BTreeMap::new();
        let anthropic = provider(ProviderApiType::Anthropic);
        let login = LaunchLogin::Provider {
            provider: &anthropic,
            model: "deepseek-chat",
        };
        let launch = prepare(request("claude-code", &program, login, &settings, &dir.0)).unwrap();
        let env = &launch.command.env;
        assert_eq!(env["ANTHROPIC_API_KEY"], "sk-launch-test-secret");
        assert_eq!(env["ANTHROPIC_BASE_URL"], "https://api.example.test/v1");
        assert_eq!(env["ANTHROPIC_MODEL"], "deepseek-chat");
        assert!(env["HOME"].ends_with("home"));
        assert_eq!(launch.secrets, ["sk-launch-test-secret"]);
        assert_eq!(launch.protocol, WorkerProtocol::Acp { model_value: None });
        assert_eq!(launch.turn_timeout_seconds, 120);

        let chat = provider(ProviderApiType::OpenaiChat);
        let wrong = LaunchLogin::Provider {
            provider: &chat,
            model: "gpt",
        };
        assert!(prepare(request("claude-code", &program, wrong, &settings, &dir.0)).is_err());
        let own_only = LaunchLogin::Provider {
            provider: &anthropic,
            model: "x",
        };
        assert!(prepare(request("codex", &program, own_only, &settings, &dir.0)).is_err());
    }

    #[test]
    fn pi_gets_its_permission_extension_and_an_owned_models_file() {
        let dir = scratch();
        let program = WorkerProgram::Direct(PathBuf::from("pi"));
        let settings = BTreeMap::from([("reasoning".to_owned(), "high".to_owned())]);
        let chat = provider(ProviderApiType::OpenaiChat);
        let login = LaunchLogin::Provider {
            provider: &chat,
            model: "deepseek-chat",
        };
        let mut pi = request("pi", &program, login, &settings, &dir.0);
        pi.native_shell = Some(Path::new("C:/Git/bin/bash.exe"));
        let launch = prepare(pi).unwrap();
        let args: Vec<String> = launch
            .command
            .args
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert!(args.starts_with(&["--mode".into(), "rpc".into()]));
        assert!(args.windows(2).any(|w| w == ["--model", "deepseek-chat"]));
        assert!(args
            .iter()
            .any(|arg| arg.ends_with("stardust-permissions.ts")));
        assert!(
            std::fs::read_to_string(dir.0.join("stardust-permissions.ts"))
                .unwrap()
                .contains("ctx.ui.confirm")
        );
        let models = std::fs::read_to_string(dir.0.join("home/models.json")).unwrap();
        assert!(models.contains("$STARDUST_HARNESS_API_KEY") && !models.contains("sk-launch"));
        assert_eq!(
            launch.command.env["STARDUST_HARNESS_API_KEY"],
            "sk-launch-test-secret"
        );
        assert_eq!(launch.reasoning.as_deref(), Some("high"));
        assert!(matches!(
            &launch.protocol,
            WorkerProtocol::PiRpc { model: Some(model), session_root: Some(_) } if model.id == "deepseek-chat"
        ));

        let own = prepare(request("pi", &program, LaunchLogin::Own, &settings, &dir.0)).unwrap();
        assert!(!own.command.args.iter().any(|arg| arg == "--provider"));
        assert_eq!(
            own.protocol,
            WorkerProtocol::PiRpc {
                model: None,
                session_root: None
            }
        );
    }
}
