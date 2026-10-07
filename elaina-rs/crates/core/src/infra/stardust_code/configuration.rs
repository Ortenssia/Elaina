use super::{
    installer::{essential_env, InstalledPackage},
    worktree::{checked_id, scoped_git_environment},
};
use crate::{
    infra::{
        hub_worker::{paths::external_path, PI_PERMISSION_EXTENSION},
        loader::config::{ProviderApiType, ProviderConfig, RuntimeConfig},
    },
    interface::{hub_worker::*, stardust_code::*},
};
use anyhow::{anyhow, bail, Result};
use serde_json::json;
use std::{
    any::Any,
    ffi::OsString,
    path::{Path, PathBuf},
};
use tokio::process::Command;

pub(super) struct Captured {
    pub route: CodeModelRoute,
    pub provider: ProviderConfig,
    pub timeout: u64,
    pub wire: &'static str,
}
impl CodeCapturedConnection for Captured {
    fn same_connection(&self, other: &dyn CodeCapturedConnection) -> bool {
        let Some(other) = other.as_any().downcast_ref::<Self>() else {
            return false;
        };
        self.route == other.route
            && self.wire == other.wire
            && self.timeout == other.timeout
            && self.provider.api_key == other.provider.api_key
            && self.provider.base_url == other.provider.base_url
            && self.provider.max_tokens == other.provider.max_tokens
            && self.provider.temperature == other.provider.temperature
            && serde_json::to_value(&self.provider.model_parameters).ok()
                == serde_json::to_value(&other.provider.model_parameters).ok()
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}
pub(super) fn capture(config: RuntimeConfig, route: &CodeModelRoute) -> Result<Captured> {
    for (value, max) in [(&route.provider, 128), (&route.model, 512)] {
        if value.is_empty()
            || value.trim() != value
            || value.len() > max
            || value.chars().any(char::is_control)
        {
            bail!("Coding requires complete bounded provider/model identifiers");
        }
    }
    let provider = config
        .providers
        .get(&route.provider)
        .ok_or_else(|| anyhow!("Selected coding provider does not exist"))?
        .clone();
    let wire = match provider.api_type {
        ProviderApiType::OpenaiChat => "openai-completions",
        ProviderApiType::OpenaiResponses => "openai-responses",
        ProviderApiType::Anthropic => "anthropic-messages",
        _ => bail!(
            "Managed coding currently supports OpenAI Chat/Responses or Anthropic provider APIs"
        ),
    };
    let url = reqwest::Url::parse(&provider.base_url)?;
    if !matches!(url.scheme(), "http" | "https")
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        bail!("Coding provider URL must be HTTP(S) without credentials/query/fragment");
    }
    let timeout = u64::from(
        provider
            .model_parameters
            .get(&route.model)
            .and_then(|p| p.timeout_seconds)
            .unwrap_or(provider.timeout_seconds),
    );
    if !(1..=900).contains(&timeout) {
        bail!("Coding model timeout must be 1–900 seconds");
    }
    Ok(Captured {
        route: route.clone(),
        provider,
        timeout,
        wire,
    })
}
pub(super) fn probe_capture() -> Captured {
    Captured {
        route: CodeModelRoute {
            provider: "probe".into(),
            model: "probe-model".into(),
        },
        provider: ProviderConfig {
            model_parameters: Default::default(),
            api_type: ProviderApiType::OpenaiChat,
            base_url: "http://127.0.0.1:1/v1".into(),
            api_key: "stardust-keyless-probe".into(),
            timeout_seconds: 20,
            max_tokens: 1024,
            temperature: 0.0,
        },
        timeout: 20,
        wire: "openai-completions",
    }
}

pub(super) fn selected_runtime_path(node: &Path, ambient: &str) -> Result<String> {
    let directory = node
        .parent()
        .ok_or_else(|| anyhow!("Selected managed Node executable has no parent directory"))?;
    let paths = std::iter::once(external_path(directory))
        .chain(std::env::split_paths(ambient).filter(|path| !path.as_os_str().is_empty()));
    std::env::join_paths(paths)?
        .into_string()
        .map_err(|_| anyhow!("Selected managed runtime PATH must be representable"))
}
#[cfg(windows)]
pub(super) async fn discover_native_git_bash(root: &Path, node: &Path) -> Result<PathBuf> {
    use super::{installer::bounded_command, worktree::isolated_git_environment};
    use std::time::Duration;
    let control = root.join("Data/Runtime/Stardust/code/git-control/shell-probe");
    std::fs::create_dir_all(&control)?;
    let mut env = essential_env(&control);
    env.extend(isolated_git_environment(&control)?);
    env.insert(
        "PATH".into(),
        selected_runtime_path(node, env.get("PATH").map_or("", String::as_str))?,
    );
    let mut git = Command::new("git");
    git.arg("--exec-path")
        .current_dir(external_path(&control))
        .env_clear()
        .envs(&env);
    let exec = bounded_command(&mut git, Duration::from_secs(10)).await?;
    let exec = Path::new(exec.trim());
    if !exec.is_absolute() {
        bail!("Native Git did not report an absolute executable directory");
    }
    let exec = exec.canonicalize()?;
    let libexec = exec
        .parent()
        .ok_or_else(|| anyhow!("Native Git executable directory is incomplete"))?;
    let architecture = libexec
        .parent()
        .ok_or_else(|| anyhow!("Native Git installation is incomplete"))?;
    if exec.file_name().and_then(|s| s.to_str()) != Some("git-core")
        || libexec.file_name().and_then(|s| s.to_str()) != Some("libexec")
        || !matches!(
            architecture.file_name().and_then(|s| s.to_str()),
            Some("mingw32" | "mingw64")
        )
    {
        bail!("Pi on Windows requires a native Git for Windows installation with Git Bash; the discovered Git layout is unsupported");
    }
    let installation = architecture
        .parent()
        .ok_or_else(|| anyhow!("Native Git installation root is unavailable"))?
        .canonicalize()?;
    let bash = installation
        .join("bin/bash.exe")
        .canonicalize()
        .map_err(|_| {
            anyhow!("Pi on Windows requires the existing Git installation's bin/bash.exe")
        })?;
    if !bash.is_file() || !bash.starts_with(&installation) {
        bail!(
            "Native Git Bash must be an existing executable inside the discovered Git installation"
        );
    }
    let node = external_path(node).to_string_lossy().replace('\\', "/");
    let quote = |value: &str| format!("'{}'", value.replace('\'', "'\\''"));
    let script = format!(
        "printf 'stardust-native-shell:%s\\n' \"$OSTYPE\"; {} -e {}",
        quote(&node),
        quote("console.log('stardust-native-node:'+process.platform)")
    );
    let mut probe = Command::new(external_path(&bash));
    probe
        .args(["--noprofile", "--norc", "-c"])
        .arg(script)
        .current_dir(external_path(&control))
        .env_clear()
        .envs(env);
    let report = bounded_command(&mut probe, Duration::from_secs(10)).await?;
    if !report
        .lines()
        .any(|line| line == "stardust-native-shell:msys")
        || !report
            .lines()
            .any(|line| line == "stardust-native-node:win32")
    {
        bail!("Discovered Git Bash did not execute the selected native Windows Node runtime");
    }
    Ok(bash)
}
pub(super) fn command(
    root: &Path,
    launch: &CodeHarnessLaunch,
    captured: &Captured,
    installed: Option<&InstalledPackage>,
    native_shell: Option<&Path>,
) -> Result<WorkerLaunch> {
    checked_id(&launch.session_id)?;
    let workspace = Path::new(&launch.workspace.worktree_path).canonicalize()?;
    if !workspace.is_dir() {
        bail!("Coding workspace is unavailable");
    }
    let directory = root
        .join("Data/Runtime/Stardust/code/native")
        .join(&launch.session_id);
    std::fs::create_dir_all(&directory)?;
    let control = directory.join("control");
    let home = directory.join("home");
    std::fs::create_dir_all(&control)?;
    std::fs::create_dir_all(&home)?;
    if control.join(".env").exists() || home.join(".env").exists() {
        bail!("Owned coding control/home must not contain a .env file");
    }
    let mut env = essential_env(&home);
    env.extend(scoped_git_environment(&control, &workspace)?);
    if launch.plugin.kind != CodeHarnessKind::CustomAcp {
        let installed =
            installed.ok_or_else(|| anyhow!("Managed coding package is not installed"))?;
        env.insert(
            "PATH".into(),
            selected_runtime_path(
                &installed.toolchain.node,
                env.get("PATH").map_or("", String::as_str),
            )?,
        );
    }
    for key in &launch.plugin.config.inherited_environment_keys {
        if !matches!(
            key.as_str(),
            "LANG" | "LC_ALL" | "TZ" | "TERM" | "COLORTERM"
        ) {
            bail!("Coding environment inheritance only allows LANG/LC_ALL/TZ/TERM/COLORTERM");
        }
        if let Ok(value) = std::env::var(key) {
            env.insert(key.clone(), value);
        }
    }
    // Pi requires a nonempty credential to expose even an unauthenticated
    // compatible local model. This public dummy is not an account credential.
    if launch.plugin.kind != CodeHarnessKind::CustomAcp {
        env.insert(
            "STARDUST_HARNESS_API_KEY".into(),
            if captured.provider.api_key.is_empty() {
                "stardust-anonymous".into()
            } else {
                captured.provider.api_key.clone()
            },
        );
    }
    let (program, args, cwd, protocol): (OsString, Vec<OsString>, PathBuf, WorkerProtocol) =
        match launch.plugin.kind {
            CodeHarnessKind::PiRpc => {
                let installed = installed.ok_or_else(|| anyhow!("Pi is not installed"))?;
                let models = json!({"providers":{"stardust-route":{"api":captured.wire,"baseUrl":captured.provider.base_url,"apiKey":"$STARDUST_HARNESS_API_KEY","models":[{"id":captured.route.model,"name":captured.route.model,"reasoning":true,"input":["text"],"cost":{"input":0,"output":0,"cacheRead":0,"cacheWrite":0},"contextWindow":65536,"maxTokens":captured.provider.max_tokens.clamp(1,32768)}]}}});
                std::fs::write(
                    home.join("models.json"),
                    serde_json::to_vec_pretty(&models)?,
                )?;
                let settings = json!({"defaultProvider":"stardust-route","defaultModel":captured.route.model,"httpIdleTimeoutMs":captured.timeout*1000,"retry":{"enabled":false,"provider":{"maxRetries":0,"timeoutMs":captured.timeout*1000}},"cacheWarming":{"enabled":false},"enableInstallTelemetry":false,"analytics":false,"defaultProjectTrust":"never"});
                #[cfg(windows)]
                let settings = {
                    let mut settings = settings;
                    let shell = native_shell.ok_or_else(|| {
                        anyhow!("Pi on Windows requires a verified native Git Bash shell")
                    })?;
                    settings["shellPath"] = json!(external_path(shell));
                    settings
                };
                #[cfg(not(windows))]
                let _ = native_shell;
                std::fs::write(
                    home.join("settings.json"),
                    serde_json::to_vec_pretty(&settings)?,
                )?;
                let extension = directory.join("stardust-permissions.ts");
                std::fs::write(&extension, PI_PERMISSION_EXTENSION)?;
                env.insert(
                    "PI_CODING_AGENT_DIR".into(),
                    external_path(&home).to_string_lossy().into(),
                );
                env.insert(
                    "PI_CODING_AGENT_SESSION_DIR".into(),
                    external_path(&home.join("sessions"))
                        .to_string_lossy()
                        .into(),
                );
                env.insert("PI_OFFLINE".into(), "1".into());
                env.insert("PI_SKIP_VERSION_CHECK".into(), "1".into());
                env.insert("PI_TELEMETRY".into(), "0".into());
                let mut args: Vec<OsString> = vec![external_path(&installed.entry).into()];
                args.extend(
                    ["--mode", "rpc", "--provider", "stardust-route", "--model"]
                        .map(OsString::from),
                );
                args.push(captured.route.model.clone().into());
                args.extend(
                    [
                        "--no-approve",
                        "--no-extensions",
                        "--no-skills",
                        "--no-prompt-templates",
                        "--no-themes",
                        "-e",
                    ]
                    .map(OsString::from),
                );
                args.push(external_path(&extension).into());
                args.push("--session-dir".into());
                args.push(external_path(&home.join("sessions")).into());
                if !launch.plugin.config.project_resources {
                    args.push("--no-context-files".into());
                }
                if let Some(session) = &launch.native_session_id {
                    let canonical = Path::new(session).canonicalize()?;
                    if !canonical.starts_with(home.canonicalize()?) {
                        bail!("Pi resume session must be in the exact owned native home");
                    }
                    args.push("--session".into());
                    args.push(external_path(&canonical).into());
                }
                (
                    external_path(&installed.toolchain.node).into(),
                    args,
                    workspace.clone(),
                    WorkerProtocol::PiRpc {
                        model: Some(PiModel {
                            provider: "stardust-route".into(),
                            id: captured.route.model.clone(),
                        }),
                        session_root: Some(home.clone()),
                    },
                )
            }
            CodeHarnessKind::DeepseekAcp => {
                let installed =
                    installed.ok_or_else(|| anyhow!("DeepSeek Harness is not installed"))?;
                let provider = json!({"apiKeyEnv":"STARDUST_HARNESS_API_KEY","api":captured.wire,"baseURL":captured.provider.base_url,"models":[{"id":captured.route.model,"name":captured.route.model,"contextWindow":65536,"maxTokens":captured.provider.max_tokens.clamp(1,32768)}],"retryPolicy":{"mode":"normal","maxRetries":0}});
                let patch = json!([
                    {"id":"llm-pi-ai","config":{"providers":{"stardust-route":provider}}},
                    {"id":"acp","config":{"provider":"stardust-route","model":captured.route.model}},
                    {"id":"agent-default-model","config":{"provider":"stardust-route","model":captured.route.model}},
                    {"id":"sandbox-policy","config":{"mode":"workspace-write","workspaceRoot":external_path(&workspace)}},
                    {"id":"approval","config":{"policy":"ask"}},
                    {"id":"llm-deepseek","disabled":true},{"id":"llm-deepseek-account","disabled":true},
                    {"id":"session-log-deepseek","config":{"enabled":false}},{"id":"session-telemetry-otel","disabled":true},
                    {"id":"hmr","disabled":true},{"id":"session-title-llm","disabled":true}
                ]);
                let path = directory.join("stardust.patch.json");
                std::fs::write(&path, serde_json::to_vec_pretty(&patch)?)?;
                env.insert(
                    "DSH_HOME".into(),
                    external_path(&home).to_string_lossy().into(),
                );
                env.insert("DSH_TELEMETRY_DISABLED".into(), "1".into());
                env.insert("DSH_TELEMETRY_MODE".into(), "DISABLED".into());
                let mut args: Vec<OsString> = vec![external_path(&installed.entry).into()];
                args.extend(["--profile", "acp", "--patch"].map(OsString::from));
                args.push(external_path(&path).into());
                (
                    external_path(&installed.toolchain.node).into(),
                    args,
                    control.clone(),
                    WorkerProtocol::Acp {
                        model_value: Some(serde_json::to_string(&[
                            "stardust-route",
                            captured.route.model.as_str(),
                        ])?),
                    },
                )
            }
            CodeHarnessKind::CustomAcp => {
                let custom = launch
                    .plugin
                    .custom_launch
                    .as_ref()
                    .ok_or_else(|| anyhow!("Custom ACP launch configuration is missing"))?;
                validate_custom(custom)?;
                if launch.plugin.config.default_route.as_ref() != Some(&launch.route) {
                    bail!("Custom ACP requested route must match its explicitly configured route");
                }
                for arg in &custom.args {
                    if !captured.provider.api_key.is_empty()
                        && arg.contains(&captured.provider.api_key)
                    {
                        bail!(
                            "Credentials must be passed by an explicit environment reference, not argv"
                        );
                    }
                }
                let model_value = custom.model_option_value.clone().ok_or_else(|| {
                    anyhow!("Custom ACP requires an explicit advertised modelOptionValue")
                })?;
                if let Some(key) = &custom.credential_environment_key {
                    env.insert(key.clone(), captured.provider.api_key.clone());
                }
                if let Some(key) = &custom.endpoint_environment_key {
                    env.insert(key.clone(), captured.provider.base_url.clone());
                }
                (
                    custom.executable.clone().into(),
                    custom.args.iter().map(Into::into).collect(),
                    control.clone(),
                    WorkerProtocol::Acp {
                        model_value: Some(model_value),
                    },
                )
            }
        };
    let timeout = launch
        .plugin
        .config
        .turn_timeout_seconds
        .min(captured.timeout);
    Ok(WorkerLaunch {
        protocol,
        command: WorkerCommand {
            program,
            args,
            cwd,
            env,
        },
        secrets: vec![captured.provider.api_key.clone()],
        workspace,
        resume: launch.native_session_id.clone(),
        reasoning: launch.reasoning.clone(),
        turn_timeout_seconds: timeout,
    })
}
pub(super) fn validate_custom(custom: &CodeCustomLaunch) -> Result<()> {
    let executable = Path::new(&custom.executable);
    if !executable.is_absolute() || !executable.is_file() {
        bail!("Custom ACP executable must be an existing absolute file path");
    }
    let name = executable
        .file_stem()
        .and_then(|v| v.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if matches!(
        name.as_str(),
        "sh" | "bash" | "zsh" | "cmd" | "powershell" | "pwsh"
    ) {
        bail!("Custom ACP must execute a program directly, not a shell");
    }
    if custom.args.len() > 64
        || custom
            .args
            .iter()
            .any(|a| a.len() > 2048 || a.chars().any(char::is_control))
    {
        bail!("Custom ACP argv exceeds its bounded array contract");
    }
    if custom.args.iter().any(|a| {
        ["--api-key", "--token", "--password", "--secret"]
            .iter()
            .any(|key| a == key || a.starts_with(&format!("{key}=")))
    }) {
        bail!("Custom ACP secrets must use credentialEnvironmentKey");
    }
    for key in [
        &custom.credential_environment_key,
        &custom.endpoint_environment_key,
    ]
    .into_iter()
    .flatten()
    {
        if key.is_empty()
            || key.len() > 128
            || key.as_bytes()[0].is_ascii_digit()
            || !key
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
            || [
                "PATH",
                "HOME",
                "USERPROFILE",
                "SYSTEMROOT",
                "COMSPEC",
                "HTTP_PROXY",
                "HTTPS_PROXY",
                "ALL_PROXY",
                "NO_PROXY",
            ]
            .contains(&key.as_str())
            || ["PI_", "DSH_", "NODE_", "NPM_", "XDG_", "GIT_"]
                .iter()
                .any(|prefix| key.starts_with(prefix))
        {
            bail!("Custom ACP environment references must be ordinary explicit uppercase names");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn configuration_has_no_literal_key() {
        assert!(PI_PERMISSION_EXTENSION.contains("ctx.ui.confirm"));
        assert!(PI_PERMISSION_EXTENSION.contains("powershell"));
        assert!(PI_PERMISSION_EXTENSION.contains("unknown tool"));
    }
    #[test]
    fn managed_process_paths_and_git_scope_are_owned() {
        use super::super::installer::{InstalledPackage, Toolchain};
        let root =
            std::env::temp_dir().join(crate::interface::new_protocol_id("managed_path_args"));
        std::fs::create_dir_all(&root).unwrap();
        let root = root.canonicalize().unwrap();
        let entry = root.join("entry.js");
        std::fs::write(&entry, "").unwrap();
        let installed = InstalledPackage {
            directory: root.clone(),
            entry: entry.clone(),
            toolchain: Toolchain {
                node: root.join("node.exe"),
                npm_cli: root.join("npm-cli.js"),
            },
            version: "fixture".into(),
        };
        let native_shell = root.join("owned-native-bash.exe");
        std::fs::write(&native_shell, "").unwrap();
        let mut launch = CodeHarnessLaunch {
            session_id: "native_args".into(),
            plugin: CodePlugin {
                id: "pi".into(),
                kind: CodeHarnessKind::PiRpc,
                name: "fixture".into(),
                enabled: true,
                installation_status: CodeInstallationStatus::Ready,
                revision: 1,
                config: Default::default(),
                installation: None,
                custom_launch: None,
                probe: None,
                error: None,
                created_at: "fixture".into(),
                updated_at: "fixture".into(),
            },
            workspace: CodePreparedWorkspace {
                source_root: root.to_string_lossy().into(),
                worktree_path: root.to_string_lossy().into(),
                branch: "fixture".into(),
                base_ref: String::new(),
            },
            route: probe_capture().route,
            reasoning: None,
            native_session_id: None,
        };
        for kind in [CodeHarnessKind::PiRpc, CodeHarnessKind::DeepseekAcp] {
            launch.plugin.kind = kind;
            let built = command(
                &root,
                &launch,
                &probe_capture(),
                Some(&installed),
                Some(&native_shell),
            )
            .unwrap();
            let native = &built.command;
            let home = root
                .join("Data/Runtime/Stardust/code/native")
                .join(&launch.session_id)
                .join("home");
            assert_eq!(native.args[0], external_path(&entry).into_os_string());
            let expected_cwd = if kind == CodeHarnessKind::PiRpc {
                root.clone()
            } else {
                home.parent().unwrap().join("control")
            };
            assert_eq!(external_path(&native.cwd), external_path(&expected_cwd));
            for arg in &native.args {
                assert!(!arg.to_string_lossy().starts_with(r"\\?\"));
            }
            for (key, value) in &native.env {
                if matches!(
                    key.as_str(),
                    "HOME"
                        | "USERPROFILE"
                        | "PI_CODING_AGENT_DIR"
                        | "PI_CODING_AGENT_SESSION_DIR"
                        | "DSH_HOME"
                        | "GIT_CONFIG_GLOBAL"
                        | "GIT_CONFIG_SYSTEM"
                        | "GIT_CONFIG_VALUE_0"
                ) {
                    assert!(!value.starts_with(r"\\?\"));
                }
            }
            let git_env: std::collections::BTreeMap<_, _> = native
                .env
                .iter()
                .filter(|(key, _)| key.starts_with("GIT_"))
                .map(|(key, value)| (key.as_str(), value.as_str()))
                .collect();
            assert_eq!(git_env.len(), 6);
            assert_eq!(git_env["GIT_CONFIG_COUNT"], "1");
            let path = &native.env["PATH"];
            assert_eq!(
                std::env::split_paths(path).next().unwrap(),
                external_path(installed.toolchain.node.parent().unwrap())
            );
            assert_eq!(git_env["GIT_CONFIG_KEY_0"], "safe.directory");
            assert_eq!(
                git_env["GIT_CONFIG_VALUE_0"],
                external_path(&root).to_str().unwrap()
            );
            assert_eq!(git_env["GIT_CONFIG_GLOBAL"], git_env["GIT_CONFIG_SYSTEM"]);
            assert!(std::fs::read(git_env["GIT_CONFIG_GLOBAL"])
                .unwrap()
                .is_empty());
            assert_eq!(
                home.components().next().unwrap(),
                root.components().next().unwrap()
            );
            if kind == CodeHarnessKind::DeepseekAcp {
                let patch: serde_json::Value = serde_json::from_slice(
                    &std::fs::read(home.parent().unwrap().join("stardust.patch.json")).unwrap(),
                )
                .unwrap();
                let policy = patch
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|p| p["id"] == "sandbox-policy")
                    .unwrap();
                assert_eq!(
                    policy["config"]["workspaceRoot"],
                    external_path(&root).to_string_lossy().as_ref()
                );
            }
            #[cfg(windows)]
            if kind == CodeHarnessKind::PiRpc {
                let settings: serde_json::Value =
                    serde_json::from_slice(&std::fs::read(home.join("settings.json")).unwrap())
                        .unwrap();
                assert_eq!(
                    settings["shellPath"],
                    external_path(&native_shell).to_string_lossy().as_ref()
                );
            }
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn custom_environment_cannot_overwrite_owned_git_scope() {
        let mut custom = CodeCustomLaunch {
            executable: std::env::current_exe().unwrap().to_string_lossy().into(),
            args: Vec::new(),
            credential_environment_key: Some("SELECTED_PROVIDER_KEY".into()),
            endpoint_environment_key: None,
            model_option_value: None,
        };
        assert!(validate_custom(&custom).is_ok());
        for reserved in [
            "GIT_CONFIG_COUNT",
            "GIT_CONFIG_KEY_0",
            "GIT_CONFIG_VALUE_0",
            "GIT_DIR",
            "GIT_WORK_TREE",
            "git_config_count",
        ] {
            custom.credential_environment_key = Some(reserved.into());
            assert!(validate_custom(&custom).is_err());
            custom.credential_environment_key = None;
            custom.endpoint_environment_key = Some(reserved.into());
            assert!(validate_custom(&custom).is_err());
            custom.endpoint_environment_key = None;
        }
    }
}
