//! Managed Colab L4+ GPU grabber & zero-third-party-tunnel ComfyUI runtime controller.
//!
//! Uses user-installed official `colab` / `colab2` CLIs discovered on `PATH` together with
//! OpenSSH `ProxyCommand="<cli> ssh --proxy-mode -s <session>"` local port forwarding
//! (`127.0.0.1:<local_port> -> remote 127.0.0.1:8188`) so ComfyUI runs securely with no
//! public internet exposure and zero ngrok/cloudflared dependency.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use base64::Engine as _;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::infra::providers::comfyui_image::{
    import_comfy_workflow, probe_comfyui_server, starter_anima_workflow_json, ComfyProbeResult,
};
use crate::interface::bus::EventBus;
use crate::interface::{EventKind, OperationStatus};
use crate::{AppError, Result};

use super::helpers::emit_theater_event;

pub const MANAGED_COLAB_PROVIDER_ID: &str = "__colab_comfy__";
pub const MANAGED_COLAB_WORKFLOW_ID: &str = "colab_anima_managed";

const COLAB_CONFIG_FILE: &str = "colab_comfy_config.json";
const COLAB_HF_SECRET_FILE: &str = ".colab_hf_secret";
const MAX_LOG_LINES: usize = 80;
const MAX_ATTEMPTS_HISTORY: usize = 40;

/// Enforce strict identifier whitelist `^[a-zA-Z0-9._-]{1,64}$` (and disallow `..` traversal)
/// for `session_name` and `anima_variant` before passing into SSH ProxyCommand or remote bash.
pub fn validate_colab_identifier(field: &str, value: &str) -> Result<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.len() > 64 {
        return Err(AppError::Config(format!(
            "{field} 长度须为 1–64 个字符，仅允许字母、数字、点、下划线和短横线"
        )));
    }
    if trimmed.contains("..")
        || !trimmed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
    {
        return Err(AppError::Config(format!(
            "{field} 包含非法字符（仅允许 [a-zA-Z0-9._-]，禁止特殊符号或 '..'）：{trimmed}"
        )));
    }
    Ok(trimmed.to_string())
}

/// Validate a Colab CLI executable name or absolute path against shell metacharacter injection.
pub fn validate_colab_command(command: &str) -> Result<String> {
    let trimmed = command.trim();
    if trimmed.is_empty() || trimmed.len() > 260 {
        return Err(AppError::Config(
            "Colab CLI 命令不能为空且长度不能超过 260 字符".into(),
        ));
    }
    const FORBIDDEN_CHARS: &[char] = &[
        '&', '|', '^', '%', '"', '\'', ';', '<', '>', '`', '$', '(', ')', '!', '*', '?', '\n',
        '\r', '\0',
    ];
    if trimmed
        .chars()
        .any(|c| c.is_control() || FORBIDDEN_CHARS.contains(&c))
    {
        return Err(AppError::Config(format!(
            "Colab CLI 命令包含不安全的 Shell 元字符：{trimmed}"
        )));
    }
    let has_path_sep = trimmed.contains('/') || trimmed.contains('\\');
    if !has_path_sep {
        if !trimmed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
        {
            return Err(AppError::Config(format!(
                "Colab CLI 命令名仅允许字母、数字及 ._-（请勿附加参数）：{trimmed}"
            )));
        }
    } else if trimmed.contains(" -") {
        return Err(AppError::Config(format!(
            "Colab CLI 路径中不允许附带命令行参数：{trimmed}"
        )));
    }
    Ok(trimmed.to_string())
}

fn validate_hf_token_format(token: &str) -> Result<String> {
    let trimmed = token.trim();
    if trimmed.chars().any(|c| c.is_control()) {
        return Err(AppError::Config(
            "HF Token 不能包含换行符或控制字符".into(),
        ));
    }
    Ok(trimmed.to_string())
}

fn scrub_secret_from_text(text: &str, secret: &str) -> String {
    let trimmed = secret.trim();
    if trimmed.is_empty() {
        return text.to_string();
    }
    let mut out = text.replace(trimmed, "***");
    let b64 = base64::engine::general_purpose::STANDARD.encode(trimmed.as_bytes());
    if !b64.is_empty() {
        out = out.replace(&b64, "***");
    }
    let b64_no_pad = base64::engine::general_purpose::STANDARD_NO_PAD.encode(trimmed.as_bytes());
    if !b64_no_pad.is_empty() {
        out = out.replace(&b64_no_pad, "***");
    }
    out
}

fn truncate_utf8_tail(total: &mut String, max_bytes: usize) {
    if total.len() > max_bytes {
        let mut start = total.len().saturating_sub(max_bytes);
        while start < total.len() && !total.is_char_boundary(start) {
            start += 1;
        }
        total.drain(..start);
    }
}

fn terminate_windows_process_tree(pid: u32) {
    #[cfg(windows)]
    {
        let mut tk = std::process::Command::new("taskkill");
        tk.args(["/PID", &pid.to_string(), "/T", "/F"]);
        configure_hidden_std_command(&mut tk);
        let _ = tk.status();
    }
    #[cfg(not(windows))]
    {
        let _ = pid;
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ColabAccountConfig {
    pub name: String,
    pub command: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

fn default_true() -> bool {
    true
}
fn default_session_name() -> String {
    "elaina-comfy".into()
}
fn default_local_port() -> u16 {
    18188
}
fn default_gpu_priority() -> Vec<String> {
    vec!["L4".into(), "G4".into(), "A100".into(), "H100".into()]
}
fn default_per_attempt_timeout_secs() -> u32 {
    45
}
fn default_max_rounds() -> u32 {
    2
}
fn default_retry_interval_secs() -> u32 {
    10
}
fn default_anima_variant() -> String {
    "anima-aesthetic-v1.1.safetensors".into()
}
fn default_idle_auto_stop_minutes() -> u32 {
    30
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ColabComfyConfig {
    #[serde(default)]
    pub accounts: Vec<ColabAccountConfig>,
    #[serde(default = "default_gpu_priority")]
    pub gpu_priority: Vec<String>,
    #[serde(default = "default_session_name")]
    pub session_name: String,
    #[serde(default = "default_local_port")]
    pub local_port: u16,
    #[serde(default = "default_per_attempt_timeout_secs")]
    pub per_attempt_timeout_secs: u32,
    #[serde(default = "default_max_rounds")]
    pub max_rounds: u32,
    #[serde(default = "default_retry_interval_secs")]
    pub retry_interval_secs: u32,
    #[serde(default)]
    pub auto_grab_continuously: bool,
    #[serde(default = "default_anima_variant")]
    pub anima_variant: String,
    #[serde(default)]
    pub drive_cache_dir: String,
    #[serde(default)]
    pub hf_token: String,
    #[serde(default = "default_idle_auto_stop_minutes")]
    pub idle_auto_stop_minutes: u32,
    #[serde(default = "default_true")]
    pub stop_vm_on_app_exit: bool,
    #[serde(default)]
    pub custom_bootstrap_script: String,
}

impl Default for ColabComfyConfig {
    fn default() -> Self {
        Self {
            accounts: discover_default_colab_accounts(),
            gpu_priority: default_gpu_priority(),
            session_name: default_session_name(),
            local_port: default_local_port(),
            per_attempt_timeout_secs: default_per_attempt_timeout_secs(),
            max_rounds: default_max_rounds(),
            retry_interval_secs: default_retry_interval_secs(),
            auto_grab_continuously: false,
            anima_variant: default_anima_variant(),
            drive_cache_dir: String::new(),
            hf_token: String::new(),
            idle_auto_stop_minutes: default_idle_auto_stop_minutes(),
            stop_vm_on_app_exit: true,
            custom_bootstrap_script: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ColabGrabAttempt {
    pub round: u32,
    pub account: String,
    pub gpu: String,
    pub started_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finished_at: Option<String>,
    /// `"trying" | "allocated" | "failed" | "timeout" | "cancelled"`
    pub outcome: String,
    #[serde(default)]
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ColabRemoteSessionInfo {
    pub name: String,
    pub raw_line: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gpu: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ColabAccountUsage {
    pub account: String,
    pub command: String,
    pub available: bool,
    #[serde(default)]
    pub usage_summary: String,
    #[serde(default)]
    pub active_sessions: Vec<ColabRemoteSessionInfo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ColabComfyStatusSnapshot {
    /// `"idle" | "grabbing" | "bootstrapping" | "tunneling" | "ready" | "stopping" | "error"`
    pub phase: String,
    pub local_url: String,
    pub ssh_available: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_account: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_command: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_session: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_gpu: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_activity_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub idle_remaining_secs: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comfy_probe: Option<ComfyProbeResult>,
    #[serde(default)]
    pub attempts: Vec<ColabGrabAttempt>,
    #[serde(default)]
    pub logs: Vec<String>,
    #[serde(default)]
    pub account_usages: Vec<ColabAccountUsage>,
    #[serde(default)]
    pub has_hf_token: bool,
}

struct ColabRuntimeInner {
    config: ColabComfyConfig,
    hf_token: String,
    phase: String,
    active_account: Option<String>,
    active_command: Option<String>,
    active_session: Option<String>,
    active_gpu: Option<String>,
    started_at: Option<String>,
    last_activity_at: Option<String>,
    last_activity_instant: Option<Instant>,
    last_error: Option<String>,
    comfy_probe: Option<ComfyProbeResult>,
    attempts: Vec<ColabGrabAttempt>,
    logs: Vec<String>,
    account_usages: Vec<ColabAccountUsage>,
    tunnel_child: Option<std::process::Child>,
    tunnel_stderr_tail: Arc<Mutex<String>>,
    session_generation: u64,
}

pub struct ColabComfyManager {
    project_root: PathBuf,
    config_path: PathBuf,
    secret_path: PathBuf,
    inner: Mutex<ColabRuntimeInner>,
    cancel_flag: Arc<AtomicBool>,
    task_running: Arc<AtomicBool>,
}

/// Resolve an executable command name against `PATH` (handling `.exe`/`.cmd`/`.bat` on Windows).
pub fn resolve_cli_on_path(cmd: &str) -> Option<PathBuf> {
    let trimmed = cmd.trim();
    if trimmed.is_empty() {
        return None;
    }
    let direct = PathBuf::from(trimmed);
    if direct.components().count() > 1 && direct.is_file() {
        return Some(direct);
    }
    let path_var = std::env::var_os("PATH")?;
    #[cfg(windows)]
    let exts: Vec<String> = {
        let has_ext = direct.extension().is_some();
        if has_ext {
            vec![String::new()]
        } else {
            vec![".exe".into(), ".cmd".into(), ".bat".into(), String::new()]
        }
    };
    #[cfg(not(windows))]
    let exts: Vec<String> = vec![String::new()];

    for dir in std::env::split_paths(&path_var) {
        for ext in &exts {
            let candidate = dir.join(format!("{trimmed}{ext}"));
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

pub fn discover_default_colab_accounts() -> Vec<ColabAccountConfig> {
    let mut accounts = Vec::new();
    for (name, cmd) in [("主账号 (colab)", "colab"), ("备用账号 (colab2)", "colab2")] {
        if resolve_cli_on_path(cmd).is_some() {
            accounts.push(ColabAccountConfig {
                name: name.into(),
                command: cmd.into(),
                enabled: true,
            });
        }
    }
    if accounts.is_empty() {
        accounts.push(ColabAccountConfig {
            name: "主账号 (colab)".into(),
            command: "colab".into(),
            enabled: true,
        });
    }
    accounts
}

fn configure_hidden_tokio_command(cmd: &mut tokio::process::Command) {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
}

fn configure_hidden_std_command(cmd: &mut std::process::Command) {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
}

fn build_cli_tokio_command(command_name: &str, args: &[String]) -> Result<tokio::process::Command> {
    let resolved = resolve_cli_on_path(command_name).ok_or_else(|| {
        AppError::Config(format!(
            "未在 PATH 中找到命令「{command_name}」，请确认已安装 Colab CLI"
        ))
    })?;
    #[cfg(windows)]
    let mut cmd = {
        let is_batch = resolved
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("cmd") || e.eq_ignore_ascii_case("bat"));
        if is_batch {
            let mut c = tokio::process::Command::new("cmd");
            c.arg("/C").arg(&resolved);
            c.args(args);
            c
        } else {
            let mut c = tokio::process::Command::new(&resolved);
            c.args(args);
            c
        }
    };
    #[cfg(not(windows))]
    let mut cmd = {
        let mut c = tokio::process::Command::new(&resolved);
        c.args(args);
        c
    };
    configure_hidden_tokio_command(&mut cmd);
    Ok(cmd)
}

async fn run_cli_with_timeout(
    command_name: &str,
    args: &[String],
    timeout_secs: u64,
    cancel_flag: Option<&Arc<AtomicBool>>,
) -> Result<(bool, String)> {
    run_cli_with_timeout_and_stdin(command_name, args, None, timeout_secs, cancel_flag).await
}

async fn run_cli_with_timeout_and_stdin(
    command_name: &str,
    args: &[String],
    stdin_bytes: Option<Vec<u8>>,
    timeout_secs: u64,
    cancel_flag: Option<&Arc<AtomicBool>>,
) -> Result<(bool, String)> {
    let mut cmd = build_cli_tokio_command(command_name, args)?;
    if stdin_bytes.is_some() {
        cmd.stdin(Stdio::piped());
    }
    cmd.kill_on_drop(true);
    let mut child = cmd
        .spawn()
        .map_err(|e| AppError::Other(format!("启动 {command_name} 失败：{e}")))?;

    let in_task = stdin_bytes.map(|payload| {
        let mut stdin_pipe = child.stdin.take();
        tokio::spawn(async move {
            use tokio::io::AsyncWriteExt;
            if let Some(ref mut s) = stdin_pipe {
                let _ = s.write_all(&payload).await;
                let _ = s.shutdown().await;
            }
        })
    });

    let mut stdout_pipe = child.stdout.take();
    let mut stderr_pipe = child.stderr.take();
    let out_task = tokio::spawn(async move {
        use tokio::io::AsyncReadExt;
        let mut buf = Vec::new();
        if let Some(ref mut s) = stdout_pipe {
            let _ = s.read_to_end(&mut buf).await;
        }
        String::from_utf8_lossy(&buf).to_string()
    });
    let err_task = tokio::spawn(async move {
        use tokio::io::AsyncReadExt;
        let mut buf = Vec::new();
        if let Some(ref mut s) = stderr_pipe {
            let _ = s.read_to_end(&mut buf).await;
        }
        String::from_utf8_lossy(&buf).to_string()
    });

    let deadline = Instant::now() + Duration::from_secs(timeout_secs.max(5));
    let exit_status = loop {
        if cancel_flag.is_some_and(|f| f.load(Ordering::SeqCst)) {
            if let Some(pid) = child.id() {
                let _ = tokio::task::spawn_blocking(move || terminate_windows_process_tree(pid))
                    .await;
            }
            let _ = child.kill().await;
            let _ = child.wait().await;
            if let Some(t) = in_task {
                t.abort();
            }
            out_task.abort();
            err_task.abort();
            return Err(AppError::Other("cancelled".into()));
        }
        if let Some(status) = child
            .try_wait()
            .map_err(|e| AppError::Other(format!("等待 {command_name} 进程失败：{e}")))?
        {
            break status;
        }
        if Instant::now() >= deadline {
            if let Some(pid) = child.id() {
                let _ = tokio::task::spawn_blocking(move || terminate_windows_process_tree(pid))
                    .await;
            }
            let _ = child.kill().await;
            let _ = child.wait().await;
            if let Some(t) = in_task {
                t.abort();
            }
            out_task.abort();
            err_task.abort();
            return Err(AppError::Other("timeout".into()));
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    };

    if let Some(t) = in_task {
        let _ = t.await;
    }
    let stdout_str = out_task.await.unwrap_or_default();
    let stderr_str = err_task.await.unwrap_or_default();
    let combined = format!("{}\n{}", stdout_str.trim(), stderr_str.trim())
        .trim()
        .to_string();
    Ok((exit_status.success(), combined))
}

/// Sanitize ANSI escape sequences from CLI terminal output.
pub fn strip_ansi_codes(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            if chars.peek() == Some(&'[') {
                chars.next();
                for ch in chars.by_ref() {
                    if ch.is_ascii_alphabetic() {
                        break;
                    }
                }
                continue;
            }
        }
        out.push(c);
    }
    out
}

/// Parse lines from `colab sessions` into structured remote sessions.
pub fn parse_colab_sessions_output(raw: &str) -> Vec<ColabRemoteSessionInfo> {
    let clean = strip_ansi_codes(raw);
    let mut out = Vec::new();
    for line in clean.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty()
            || trimmed.starts_with('┌')
            || trimmed.starts_with('├')
            || trimmed.starts_with('└')
            || trimmed.starts_with("No active")
            || trimmed.starts_with("Session")
            || trimmed.starts_with("NAME")
            || trimmed.starts_with("---")
        {
            continue;
        }
        let cleaned_row = trimmed.trim_matches('│').trim();
        let cols: Vec<&str> = cleaned_row
            .split(|c| c == '│' || c == '\t')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
        let first_tok = cols
            .first()
            .and_then(|c| c.split_whitespace().next())
            .unwrap_or("")
            .trim();
        if first_tok.is_empty()
            || first_tok.eq_ignore_ascii_case("name")
            || first_tok.eq_ignore_ascii_case("session")
        {
            continue;
        }
        let upper = cleaned_row.to_ascii_uppercase();
        let gpu = ["H100", "A100", "G4", "L4", "T4", "V5E1", "V6E1"]
            .into_iter()
            .find(|tier| upper.contains(tier))
            .map(ToOwned::to_owned);
        out.push(ColabRemoteSessionInfo {
            name: first_tok.to_string(),
            raw_line: cleaned_row.chars().take(140).collect(),
            gpu,
        });
    }
    out
}

/// Build the idempotent shell script executed inside the Colab VM to install/start ComfyUI
/// and ensure the 3 official `circlestone-labs/Anima` weights are present.
/// Passes any Hugging Face token through `curl -K -` stdin via the bash `printf` builtin so
/// credentials never appear in `ps` process arguments or error echoes.
#[cfg_attr(not(test), allow(dead_code))]
pub fn build_colab_comfy_bootstrap_script(config: &ColabComfyConfig) -> String {
    build_colab_comfy_bootstrap_script_with_token(config, &config.hf_token)
}

pub fn build_colab_comfy_bootstrap_script_with_token(
    config: &ColabComfyConfig,
    hf_token: &str,
) -> String {
    if !config.custom_bootstrap_script.trim().is_empty() {
        return config.custom_bootstrap_script.trim().to_string();
    }
    let variant = validate_colab_identifier("anima_variant", &config.anima_variant)
        .unwrap_or_else(|_| default_anima_variant());
    let drive_dir = config.drive_cache_dir.trim();
    let trimmed_tok = hf_token.trim();
    let curl_cmd = if trimmed_tok.is_empty() {
        r#"curl -fL --retry 3 -C - -o "$target.part" "https://huggingface.co/circlestone-labs/Anima/resolve/main/$rel""#
            .to_string()
    } else {
        // Escape for curl config double-quoted string (`\` and `"`), then POSIX single-quote for
        // the bash `printf` builtin so the token is piped to `curl -K -` stdin and never appears in argv.
        let curl_escaped = trimmed_tok.replace('\\', "\\\\").replace('"', "\\\"");
        let sh_quoted = curl_escaped.replace('\'', "'\"'\"'");
        format!(
            "printf 'header = \"Authorization: Bearer %s\"\\n' '{sh_quoted}' | curl -fL --retry 3 -C - -K - -o \"$target.part\" \"https://huggingface.co/circlestone-labs/Anima/resolve/main/$rel\""
        )
    };

    let drive_block = if drive_dir.is_empty() {
        "MODEL_ROOT=/content/ComfyUI/models".to_string()
    } else {
        let safe_dir = drive_dir.replace('\'', "'\"'\"'");
        format!(
            "if [ -d '{safe_dir}' ] || mkdir -p '{safe_dir}' 2>/dev/null; then MODEL_ROOT='{safe_dir}'; else MODEL_ROOT=/content/ComfyUI/models; fi"
        )
    };

    format!(
        r#"set -e
if [ ! -d /content/ComfyUI ]; then
  git clone --depth 1 https://github.com/comfyanonymous/ComfyUI.git /content/ComfyUI
fi
python3 -c "import comfy" 2>/dev/null || pip install -q --no-input -r /content/ComfyUI/requirements.txt
{drive_block}
mkdir -p "$MODEL_ROOT/diffusion_models" "$MODEL_ROOT/text_encoders" "$MODEL_ROOT/vae"
mkdir -p /content/ComfyUI/models/diffusion_models /content/ComfyUI/models/text_encoders /content/ComfyUI/models/vae
dl() {{
  local rel="$1"
  local sub="$2"
  local fname="$(basename "$rel")"
  local target="$MODEL_ROOT/$sub/$fname"
  local link="/content/ComfyUI/models/$sub/$fname"
  if [ ! -s "$target" ]; then
    {curl_cmd}
    mv "$target.part" "$target"
  fi
  if [ "$target" != "$link" ]; then
    ln -sf "$target" "$link"
  fi
}}
dl "split_files/diffusion_models/{variant}" "diffusion_models"
dl "split_files/text_encoders/qwen_3_06b_base.safetensors" "text_encoders"
dl "split_files/vae/qwen_image_vae.safetensors" "vae"
if ! curl -sf http://127.0.0.1:8188/system_stats >/dev/null 2>&1; then
  cd /content/ComfyUI
  nohup python3 main.py --listen 127.0.0.1 --port 8188 --disable-auto-launch > /tmp/elaina_comfy.log 2>&1 < /dev/null &
fi
echo ELAINA_COLAB_BOOTSTRAP_OK
"#
    )
}

/// Wrap a multi-line POSIX bash script into a single zero-space, zero-shell-metacharacter
/// `python3 -c` argument (`exec(__import__('base64').b64decode('<B64>'))`) so Windows
/// `cmd.exe /C colab2.cmd ssh -- ...` and remote POSIX shells never corrupt newlines, `|`,
/// `&`, `>`, `<`, `%`, or quotes.
#[cfg(test)]
pub fn build_colab_remote_bootstrap_exec_arg(bash_script: &str) -> String {
    let script_b64 = base64::engine::general_purpose::STANDARD.encode(bash_script.as_bytes());
    let py_wrapper = format!(
        "import base64,subprocess;subprocess.run(['bash','-e'],input=base64.b64decode('{script_b64}'),check=True)"
    );
    let wrapper_b64 = base64::engine::general_purpose::STANDARD.encode(py_wrapper.as_bytes());
    format!("exec(__import__('base64').b64decode('{wrapper_b64}'))")
}

/// Build the OpenSSH `ProxyCommand` string for a resolved Colab CLI executable.
/// On Windows, `.cmd`/`.bat` batch wrappers (such as `colab2.cmd`) must be invoked via
/// `cmd.exe /c` because OpenSSH's `CreateProcess` cannot execute batch files directly.
pub fn build_ssh_proxy_command(cli_bin: &Path, session_name: &str) -> String {
    #[cfg(windows)]
    {
        let native = cli_bin.to_string_lossy();
        let is_batch = cli_bin
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("cmd") || e.eq_ignore_ascii_case("bat"));
        if is_batch {
            format!("cmd.exe /c \"{native}\" ssh --proxy-mode --force -s {session_name}")
        } else {
            format!("\"{native}\" ssh --proxy-mode --force -s {session_name}")
        }
    }
    #[cfg(not(windows))]
    {
        let path_str = cli_bin.to_string_lossy();
        format!("\"{path_str}\" ssh --proxy-mode --force -s {session_name}")
    }
}

/// Build the ordered `(round, account, gpu)` grab plan from user configuration.
pub fn build_grab_schedule(config: &ColabComfyConfig) -> Vec<(u32, ColabAccountConfig, String)> {
    let enabled_accounts: Vec<ColabAccountConfig> = config
        .accounts
        .iter()
        .filter(|a| a.enabled && !a.command.trim().is_empty())
        .cloned()
        .collect();
    let gpus: Vec<String> = config
        .gpu_priority
        .iter()
        .map(|g| g.trim().to_ascii_uppercase())
        .filter(|g| !g.is_empty())
        .collect();
    let rounds = config.max_rounds.clamp(1, 20);
    let mut plan = Vec::new();
    for round in 1..=rounds {
        // Outer loop over GPU priority so we try L4 across ALL accounts before stepping up to G4/A100/H100!
        for gpu in &gpus {
            for acc in &enabled_accounts {
                plan.push((round, acc.clone(), gpu.clone()));
            }
        }
    }
    plan
}

impl ColabComfyManager {
    pub fn new(project_root: &Path) -> Self {
        let theater_dir = project_root.join("Data").join("Theater");
        let config_path = theater_dir.join(COLAB_CONFIG_FILE);
        let secret_path = theater_dir.join(COLAB_HF_SECRET_FILE);
        let (mut config, legacy_token) = Self::load_config(&config_path);
        let mut hf_token = Self::load_secret_from_disk(&secret_path);
        if !legacy_token.is_empty() {
            // Migrate legacy plaintext hf_token out of colab_comfy_config.json into .colab_hf_secret
            if hf_token.is_empty() {
                hf_token = legacy_token;
                let _ = Self::write_secret_to_disk(&secret_path, &hf_token);
            }
            config.hf_token.clear();
            let _ = Self::write_config_to_disk_path(&config_path, &config);
        }
        config.hf_token.clear();
        Self {
            project_root: project_root.to_path_buf(),
            config_path,
            secret_path,
            inner: Mutex::new(ColabRuntimeInner {
                config,
                hf_token,
                phase: "idle".into(),
                active_account: None,
                active_command: None,
                active_session: None,
                active_gpu: None,
                started_at: None,
                last_activity_at: None,
                last_activity_instant: None,
                last_error: None,
                comfy_probe: None,
                attempts: Vec::new(),
                logs: Vec::new(),
                account_usages: Vec::new(),
                tunnel_child: None,
                tunnel_stderr_tail: Arc::new(Mutex::new(String::new())),
                session_generation: 0,
            }),
            cancel_flag: Arc::new(AtomicBool::new(false)),
            task_running: Arc::new(AtomicBool::new(false)),
        }
    }

    fn load_config(path: &Path) -> (ColabComfyConfig, String) {
        if let Ok(raw) = std::fs::read_to_string(path) {
            if let Ok(mut cfg) = serde_json::from_str::<ColabComfyConfig>(&raw) {
                if cfg.accounts.is_empty() {
                    cfg.accounts = discover_default_colab_accounts();
                }
                if cfg.gpu_priority.is_empty() {
                    cfg.gpu_priority = default_gpu_priority();
                }
                if cfg.local_port < 1024 {
                    cfg.local_port = default_local_port();
                }
                let legacy = cfg.hf_token.trim().to_string();
                cfg.hf_token.clear();
                return (cfg, legacy);
            }
        }
        (ColabComfyConfig::default(), String::new())
    }

    fn load_secret_from_disk(secret_path: &Path) -> String {
        std::fs::read_to_string(secret_path)
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty() && !s.chars().any(char::is_control))
            .unwrap_or_default()
    }

    fn write_secret_to_disk(secret_path: &Path, token: &str) -> Result<()> {
        if token.trim().is_empty() {
            if secret_path.exists() {
                let _ = std::fs::remove_file(secret_path);
            }
            return Ok(());
        }
        if let Some(parent) = secret_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let tmp = secret_path.with_extension("tmp");
        std::fs::write(&tmp, token.trim())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
        }
        std::fs::rename(&tmp, secret_path)?;
        Ok(())
    }

    fn write_config_to_disk_path(config_path: &Path, cfg: &ColabComfyConfig) -> Result<()> {
        if let Some(parent) = config_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut sanitized = cfg.clone();
        sanitized.hf_token.clear();
        let tmp = config_path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_string_pretty(&sanitized)?)?;
        std::fs::rename(&tmp, config_path)?;
        Ok(())
    }

    fn save_config_to_disk(&self, cfg: &ColabComfyConfig) -> Result<()> {
        Self::write_config_to_disk_path(&self.config_path, cfg)
    }

    pub fn get_config(&self) -> ColabComfyConfig {
        let mut cfg = self
            .inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .config
            .clone();
        cfg.hf_token.clear();
        cfg
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn save_config(&self, next: ColabComfyConfig) -> Result<ColabComfyConfig> {
        self.save_config_with_options(next, false)
    }

    pub fn save_config_with_options(
        &self,
        mut next: ColabComfyConfig,
        clear_hf_token: bool,
    ) -> Result<ColabComfyConfig> {
        if next.session_name.trim().is_empty() {
            next.session_name = default_session_name();
        } else {
            next.session_name = validate_colab_identifier("session_name", &next.session_name)?;
        }
        if next.anima_variant.trim().is_empty() {
            next.anima_variant = default_anima_variant();
        } else {
            next.anima_variant = validate_colab_identifier("anima_variant", &next.anima_variant)?;
        }
        if next.drive_cache_dir.chars().any(char::is_control) {
            return Err(AppError::Config(
                "Drive 缓存目录路径不能包含控制字符或换行符".into(),
            ));
        }
        if next.local_port < 1024 {
            next.local_port = default_local_port();
        }
        next.per_attempt_timeout_secs = next.per_attempt_timeout_secs.clamp(15, 300);
        next.max_rounds = next.max_rounds.clamp(1, 20);
        next.retry_interval_secs = next.retry_interval_secs.clamp(3, 120);
        next.idle_auto_stop_minutes = next.idle_auto_stop_minutes.min(480);
        if next.gpu_priority.is_empty() {
            next.gpu_priority = default_gpu_priority();
        }
        if next.accounts.is_empty() {
            next.accounts = discover_default_colab_accounts();
        }
        for acc in &mut next.accounts {
            acc.command = validate_colab_command(&acc.command)?;
        }

        let incoming_token = validate_hf_token_format(&next.hf_token)?;
        next.hf_token.clear();

        if clear_hf_token {
            Self::write_secret_to_disk(&self.secret_path, "")?;
        } else if !incoming_token.is_empty() {
            Self::write_secret_to_disk(&self.secret_path, &incoming_token)?;
        }

        self.save_config_to_disk(&next)?;
        {
            let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if clear_hf_token {
                guard.hf_token.clear();
            } else if !incoming_token.is_empty() {
                guard.hf_token = incoming_token;
            }
            guard.config = next.clone();
        }
        Ok(next)
    }

    pub fn local_base_url(&self) -> String {
        let port = self
            .inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .config
            .local_port;
        format!("http://127.0.0.1:{port}")
    }

    pub fn touch_activity(&self) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.last_activity_at = Some(Utc::now().to_rfc3339());
        guard.last_activity_instant = Some(Instant::now());
    }

    pub fn snapshot(&self) -> ColabComfyStatusSnapshot {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let idle_remaining_secs = if guard.phase == "ready" && guard.config.idle_auto_stop_minutes > 0 {
            guard.last_activity_instant.map(|last| {
                let cap = u64::from(guard.config.idle_auto_stop_minutes) * 60;
                cap.saturating_sub(last.elapsed().as_secs())
            })
        } else {
            None
        };
        ColabComfyStatusSnapshot {
            phase: guard.phase.clone(),
            local_url: format!("http://127.0.0.1:{}", guard.config.local_port),
            ssh_available: resolve_cli_on_path("ssh").is_some(),
            active_account: guard.active_account.clone(),
            active_command: guard.active_command.clone(),
            active_session: guard.active_session.clone(),
            active_gpu: guard.active_gpu.clone(),
            started_at: guard.started_at.clone(),
            last_activity_at: guard.last_activity_at.clone(),
            idle_remaining_secs,
            last_error: guard.last_error.clone(),
            comfy_probe: guard.comfy_probe.clone(),
            attempts: guard.attempts.clone(),
            logs: guard.logs.clone(),
            account_usages: guard.account_usages.clone(),
            has_hf_token: !guard.hf_token.trim().is_empty(),
        }
    }

    fn push_log(&self, line: impl Into<String>) {
        let msg = format!("[{}] {}", Utc::now().format("%H:%M:%S"), line.into());
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.logs.push(msg);
        if guard.logs.len() > MAX_LOG_LINES {
            let excess = guard.logs.len() - MAX_LOG_LINES;
            guard.logs.drain(0..excess);
        }
    }

    fn emit_status(&self, event_bus: &EventBus) {
        let snap = self.snapshot();
        emit_theater_event(
            event_bus,
            EventKind::StateChanged,
            OperationStatus::Delta,
            json!({
                "domain": "theater",
                "event": "colab_comfy_status",
                "status": snap,
            }),
        );
    }

    pub async fn refresh_accounts(&self) -> Vec<ColabAccountUsage> {
        let accounts = self.get_config().accounts;
        let mut usages = Vec::with_capacity(accounts.len());
        for acc in accounts {
            if let Err(err) = validate_colab_command(&acc.command) {
                usages.push(ColabAccountUsage {
                    account: acc.name,
                    command: acc.command,
                    available: false,
                    usage_summary: String::new(),
                    active_sessions: Vec::new(),
                    error: Some(err.to_string()),
                });
                continue;
            }
            let available = resolve_cli_on_path(&acc.command).is_some();
            if !available {
                usages.push(ColabAccountUsage {
                    account: acc.name,
                    command: acc.command,
                    available: false,
                    usage_summary: String::new(),
                    active_sessions: Vec::new(),
                    error: Some("未在 PATH 中找到该命令".into()),
                });
                continue;
            }
            let usage_res =
                run_cli_with_timeout(&acc.command, &["usage".into()], 12, None).await;
            let sess_res =
                run_cli_with_timeout(&acc.command, &["sessions".into()], 12, None).await;
            let (usage_summary, usage_err) = match usage_res {
                Ok((true, text)) => {
                    let compact = strip_ansi_codes(&text)
                        .lines()
                        .map(str::trim)
                        .filter(|l| !l.is_empty())
                        .take(3)
                        .collect::<Vec<_>>()
                        .join(" · ");
                    (compact, None)
                }
                Ok((false, text)) => (String::new(), Some(strip_ansi_codes(&text).chars().take(160).collect())),
                Err(e) => (String::new(), Some(e.to_string())),
            };
            let (active_sessions, sess_err) = match sess_res {
                Ok((true, text)) => (parse_colab_sessions_output(&text), None),
                Ok((false, text)) => (Vec::new(), Some(strip_ansi_codes(&text).chars().take(160).collect())),
                Err(e) => (Vec::new(), Some(e.to_string())),
            };
            usages.push(ColabAccountUsage {
                account: acc.name,
                command: acc.command,
                available: true,
                usage_summary,
                active_sessions,
                error: usage_err.or(sess_err),
            });
        }
        {
            let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            guard.account_usages = usages.clone();
        }
        usages
    }

    pub fn cancel_grab(&self, event_bus: &EventBus) {
        self.cancel_flag.store(true, Ordering::SeqCst);
        self.push_log("收到取消抢卡请求，正在中止当前尝试…");
        self.emit_status(event_bus);
    }

    fn kill_tunnel_locked(guard: &mut ColabRuntimeInner) {
        if let Some(mut child) = guard.tunnel_child.take() {
            terminate_windows_process_tree(child.id());
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    async fn cleanup_cancelled_session(
        &self,
        command: &str,
        session_name: &str,
        reason: &str,
        event_bus: &EventBus,
    ) {
        {
            let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            guard.session_generation = guard.session_generation.wrapping_add(1);
            guard.phase = "stopping".into();
            Self::kill_tunnel_locked(&mut guard);
        }
        self.push_log(format!(
            "已取消启动，正在停止已分配的远端 Colab 会话 {session_name} ({command}) 以避免孤儿计费…"
        ));
        self.emit_status(event_bus);

        match run_cli_with_timeout(
            command,
            &["stop".into(), "-s".into(), session_name.to_string()],
            25,
            None,
        )
        .await
        {
            Ok((true, _)) => {
                self.push_log(format!("✓ 已停止被取消的远端 Colab 会话：{session_name}"));
            }
            Ok((false, out)) => {
                let detail: String = strip_ansi_codes(&out)
                    .lines()
                    .rev()
                    .find(|l| !l.trim().is_empty())
                    .unwrap_or("colab stop 返回非零退出码")
                    .trim()
                    .chars()
                    .take(180)
                    .collect();
                tracing::warn!(
                    command = %command,
                    session = %session_name,
                    "Failed to stop cancelled Colab session: {detail}"
                );
                self.push_log(format!(
                    "⚠ 取消后自动停机失败（请手动检查远端会话 {session_name}）：{detail}"
                ));
            }
            Err(err) => {
                tracing::warn!(
                    command = %command,
                    session = %session_name,
                    "Error stopping cancelled Colab session: {err}"
                );
                self.push_log(format!(
                    "⚠ 取消后自动停机异常（请手动检查远端会话 {session_name}）：{err}"
                ));
            }
        }

        {
            let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            Self::kill_tunnel_locked(&mut guard);
            guard.session_generation = guard.session_generation.wrapping_add(1);
            guard.phase = "idle".into();
            guard.active_account = None;
            guard.active_command = None;
            guard.active_session = None;
            guard.active_gpu = None;
            guard.started_at = None;
            guard.last_activity_at = None;
            guard.last_activity_instant = None;
            guard.comfy_probe = None;
            guard.last_error = Some(reason.to_string());
        }
        self.emit_status(event_bus);
    }

    fn spawn_ssh_tunnel(&self, command_name: &str, session_name: &str, local_port: u16) -> Result<()> {
        let safe_cmd = validate_colab_command(command_name)?;
        let safe_sess = validate_colab_identifier("session_name", session_name)?;
        let ssh_bin = resolve_cli_on_path("ssh").ok_or_else(|| {
            AppError::Config("未找到 OpenSSH (ssh)，无法建立 Colab 本地端口转发隧道".into())
        })?;
        let cli_bin = resolve_cli_on_path(&safe_cmd).ok_or_else(|| {
            AppError::Config(format!("未在 PATH 中找到 {safe_cmd}"))
        })?;
        let proxy_cmd = build_ssh_proxy_command(&cli_bin, &safe_sess);

        #[cfg(windows)]
        let known_hosts_null = "NUL";
        #[cfg(not(windows))]
        let known_hosts_null = "/dev/null";

        let mut cmd = std::process::Command::new(&ssh_bin);
        cmd.args([
            "-N",
            "-o",
            "BatchMode=yes",
            "-o",
            "StrictHostKeyChecking=no",
            "-o",
            &format!("UserKnownHostsFile={known_hosts_null}"),
            "-o",
            "ExitOnForwardFailure=yes",
            "-o",
            "ServerAliveInterval=30",
            "-o",
            "ServerAliveCountMax=3",
            "-o",
            &format!("ProxyCommand={proxy_cmd}"),
            "-L",
            &format!("127.0.0.1:{local_port}:127.0.0.1:8188"),
            "root@colab",
        ]);
        configure_hidden_std_command(&mut cmd);
        cmd.stderr(Stdio::piped());

        let mut child = cmd
            .spawn()
            .map_err(|e| AppError::Other(format!("启动 SSH 隧道失败：{e}")))?;
        let stderr_buf = Arc::new(Mutex::new(String::new()));
        if let Some(mut stderr_pipe) = child.stderr.take() {
            let sink = Arc::clone(&stderr_buf);
            std::thread::spawn(move || {
                use std::io::Read;
                let mut raw = [0u8; 4096];
                let mut total = String::new();
                while let Ok(n) = stderr_pipe.read(&mut raw) {
                    if n == 0 {
                        break;
                    }
                    total.push_str(&String::from_utf8_lossy(&raw[..n]));
                    truncate_utf8_tail(&mut total, 2048);
                    if let Ok(mut g) = sink.lock() {
                        *g = total.clone();
                    }
                }
            });
        }
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        Self::kill_tunnel_locked(&mut guard);
        guard.tunnel_child = Some(child);
        guard.tunnel_stderr_tail = stderr_buf;
        Ok(())
    }

    fn ensure_managed_workflow(&self, variant: &str) {
        let wf_json = starter_anima_workflow_json(Some(variant));
        let _ = import_comfy_workflow(
            &self.project_root,
            &format!("Colab 托管 · {variant}"),
            Some("由 Colab 托管面板自动同步的 Anima 工作流（匹配当前所选权重）"),
            &wf_json,
            Some(MANAGED_COLAB_WORKFLOW_ID),
            true,
        );
    }

    /// Start background GPU grabbing across configured accounts & GPU priority tiers,
    /// then bootstrap ComfyUI + Anima and open the local OpenSSH port-forward tunnel.
    pub fn start_grab(self: &Arc<Self>, event_bus: EventBus) -> Result<ColabComfyStatusSnapshot> {
        if self
            .task_running
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return Err(AppError::Other("已有 Colab 抢卡或启动任务正在进行中".into()));
        }
        self.cancel_flag.store(false, Ordering::SeqCst);

        let mut cfg = self.get_config();
        cfg.session_name = match validate_colab_identifier("session_name", &cfg.session_name) {
            Ok(v) => v,
            Err(e) => {
                self.task_running.store(false, Ordering::SeqCst);
                return Err(e);
            }
        };
        cfg.anima_variant = match validate_colab_identifier("anima_variant", &cfg.anima_variant) {
            Ok(v) => v,
            Err(e) => {
                self.task_running.store(false, Ordering::SeqCst);
                return Err(e);
            }
        };
        for acc in &cfg.accounts {
            if acc.enabled {
                if let Err(e) = validate_colab_command(&acc.command) {
                    self.task_running.store(false, Ordering::SeqCst);
                    return Err(e);
                }
            }
        }
        let schedule = build_grab_schedule(&cfg);
        if schedule.is_empty() {
            self.task_running.store(false, Ordering::SeqCst);
            return Err(AppError::Config(
                "没有启用的 Colab 账号或 GPU 档位，请至少启用一个账号与一个 GPU 类型（如 L4）。".into(),
            ));
        }

        {
            let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            guard.session_generation = guard.session_generation.wrapping_add(1);
            Self::kill_tunnel_locked(&mut guard);
            guard.phase = "grabbing".into();
            guard.last_error = None;
            guard.comfy_probe = None;
            guard.attempts.clear();
            guard.logs.clear();
        }
        self.push_log(format!(
            "开始按优先级抢卡：{}（每轮 {} 次尝试）",
            cfg.gpu_priority.join(" → "),
            schedule.len() / cfg.max_rounds.max(1) as usize
        ));
        self.emit_status(&event_bus);

        let mgr = Arc::clone(self);
        tokio::spawn(async move {
            struct RunGuard(Arc<AtomicBool>);
            impl Drop for RunGuard {
                fn drop(&mut self) {
                    self.0.store(false, Ordering::SeqCst);
                }
            }
            let _run_guard = RunGuard(Arc::clone(&mgr.task_running));

            let mut won: Option<(ColabAccountConfig, String)> = None;
            let mut cycle = 0u32;

            'outer: loop {
                cycle += 1;
                for (round, acc, gpu) in &schedule {
                    if mgr.cancel_flag.load(Ordering::SeqCst) {
                        break 'outer;
                    }
                    let display_round = if cfg.auto_grab_continuously {
                        (cycle - 1) * cfg.max_rounds + *round
                    } else {
                        *round
                    };
                    let attempt_idx = {
                        let mut guard = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
                        guard.attempts.push(ColabGrabAttempt {
                            round: display_round,
                            account: acc.name.clone(),
                            gpu: gpu.clone(),
                            started_at: Utc::now().to_rfc3339(),
                            finished_at: None,
                            outcome: "trying".into(),
                            detail: format!("正在用 {} 申请 {}…", acc.command, gpu),
                        });
                        if guard.attempts.len() > MAX_ATTEMPTS_HISTORY {
                            guard.attempts.remove(0);
                        }
                        guard.attempts.len() - 1
                    };
                    mgr.push_log(format!(
                        "第 {display_round} 轮：尝试 {} ({}) 申请 GPU {gpu}…",
                        acc.name, acc.command
                    ));
                    mgr.emit_status(&event_bus);

                    let args = vec![
                        "new".into(),
                        "-s".into(),
                        cfg.session_name.clone(),
                        "--gpu".into(),
                        gpu.clone(),
                    ];
                    let res = run_cli_with_timeout(
                        &acc.command,
                        &args,
                        u64::from(cfg.per_attempt_timeout_secs),
                        Some(&mgr.cancel_flag),
                    )
                    .await;

                    match res {
                        Ok((true, output)) => {
                            let clean = strip_ansi_codes(&output);
                            {
                                let mut guard = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
                                if let Some(a) = guard.attempts.get_mut(attempt_idx) {
                                    a.finished_at = Some(Utc::now().to_rfc3339());
                                    a.outcome = "allocated".into();
                                    a.detail = clean.lines().last().unwrap_or("分配成功").chars().take(120).collect();
                                }
                            }
                            mgr.push_log(format!("✓ 抢卡成功：{} 获得 {gpu}（会话 {}）", acc.name, cfg.session_name));
                            won = Some((acc.clone(), gpu.clone()));
                            break 'outer;
                        }
                        Ok((false, output)) => {
                            let clean = strip_ansi_codes(&output);
                            let summary: String = clean
                                .lines()
                                .rev()
                                .find(|l| !l.trim().is_empty())
                                .unwrap_or("分配未成功")
                                .trim()
                                .chars()
                                .take(140)
                                .collect();
                            {
                                let mut guard = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
                                if let Some(a) = guard.attempts.get_mut(attempt_idx) {
                                    a.finished_at = Some(Utc::now().to_rfc3339());
                                    a.outcome = "failed".into();
                                    a.detail = summary.clone();
                                }
                            }
                            mgr.push_log(format!("× {} 申请 {gpu} 失败：{summary}", acc.name));
                            mgr.emit_status(&event_bus);
                        }
                        Err(err) if err.to_string() == "cancelled" => {
                            let mut guard = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
                            if let Some(a) = guard.attempts.get_mut(attempt_idx) {
                                a.finished_at = Some(Utc::now().to_rfc3339());
                                a.outcome = "cancelled".into();
                                a.detail = "已取消".into();
                            }
                            break 'outer;
                        }
                        Err(err) => {
                            let is_to = err.to_string() == "timeout";
                            let msg = if is_to {
                                format!("排队超过 {} 秒超时，切换下一档", cfg.per_attempt_timeout_secs)
                            } else {
                                err.to_string()
                            };
                            {
                                let mut guard = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
                                if let Some(a) = guard.attempts.get_mut(attempt_idx) {
                                    a.finished_at = Some(Utc::now().to_rfc3339());
                                    a.outcome = if is_to { "timeout" } else { "failed" }.into();
                                    a.detail = msg.clone();
                                }
                            }
                            mgr.push_log(format!("× {} 申请 {gpu}：{msg}", acc.name));
                            mgr.emit_status(&event_bus);
                        }
                    }
                }

                if !cfg.auto_grab_continuously || mgr.cancel_flag.load(Ordering::SeqCst) {
                    break;
                }
                mgr.push_log(format!(
                    "本轮未抢到卡，{} 秒后继续下一轮…",
                    cfg.retry_interval_secs
                ));
                mgr.emit_status(&event_bus);
                for _ in 0..(cfg.retry_interval_secs * 4) {
                    if mgr.cancel_flag.load(Ordering::SeqCst) {
                        break 'outer;
                    }
                    tokio::time::sleep(Duration::from_millis(250)).await;
                }
            }

            if mgr.cancel_flag.load(Ordering::SeqCst) {
                if let Some((acc, _)) = won {
                    mgr.cleanup_cancelled_session(
                        &acc.command,
                        &cfg.session_name,
                        "已手动取消抢卡（已尝试释放刚分配的远端会话）",
                        &event_bus,
                    )
                    .await;
                } else {
                    {
                        let mut guard = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
                        guard.phase = "idle".into();
                        guard.last_error = Some("已手动取消抢卡".into());
                    }
                    mgr.emit_status(&event_bus);
                }
                return;
            }

            let Some((acc, gpu)) = won else {
                {
                    let mut guard = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
                    guard.phase = "error".into();
                    guard.last_error = Some(
                        "所有已启用账号与 GPU 档位均暂未分配成功，请稍后重试或检查 Colab 配额。".into(),
                    );
                }
                mgr.emit_status(&event_bus);
                return;
            };

            mgr.bootstrap_and_connect(acc, cfg.session_name.clone(), Some(gpu), cfg, event_bus)
                .await;
        });

        Ok(self.snapshot())
    }

    /// Attach to an already-running Colab session, ensure ComfyUI + Anima are running,
    /// and open the encrypted local OpenSSH port-forward tunnel.
    pub fn attach_session(
        self: &Arc<Self>,
        command: String,
        account_name: String,
        session_name: String,
        gpu_hint: Option<String>,
        event_bus: EventBus,
    ) -> Result<ColabComfyStatusSnapshot> {
        let safe_command = validate_colab_command(&command)?;
        let safe_session = validate_colab_identifier("session_name", &session_name)?;
        let mut cfg = self.get_config();
        cfg.anima_variant = validate_colab_identifier("anima_variant", &cfg.anima_variant)?;
        if self
            .task_running
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return Err(AppError::Other("已有 Colab 任务正在执行中".into()));
        }
        self.cancel_flag.store(false, Ordering::SeqCst);
        let mgr = Arc::clone(self);
        tokio::spawn(async move {
            struct RunGuard(Arc<AtomicBool>);
            impl Drop for RunGuard {
                fn drop(&mut self) {
                    self.0.store(false, Ordering::SeqCst);
                }
            }
            let _run_guard = RunGuard(Arc::clone(&mgr.task_running));
            let acc = ColabAccountConfig {
                name: account_name,
                command: safe_command,
                enabled: true,
            };
            mgr.bootstrap_and_connect(acc, safe_session, gpu_hint, cfg, event_bus)
                .await;
        });
        Ok(self.snapshot())
    }

    async fn bootstrap_and_connect(
        self: &Arc<Self>,
        acc: ColabAccountConfig,
        session_name: String,
        gpu: Option<String>,
        cfg: ColabComfyConfig,
        event_bus: EventBus,
    ) {
        {
            let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            guard.phase = "bootstrapping".into();
            guard.active_account = Some(acc.name.clone());
            guard.active_command = Some(acc.command.clone());
            guard.active_session = Some(session_name.clone());
            guard.active_gpu = gpu.clone();
            guard.started_at = Some(Utc::now().to_rfc3339());
            guard.last_activity_at = Some(Utc::now().to_rfc3339());
            guard.last_activity_instant = Some(Instant::now());
            guard.last_error = None;
        }
        self.emit_status(&event_bus);

        // Optional Google Drive mount if user specified a Drive cache directory.
        if !cfg.drive_cache_dir.trim().is_empty() {
            self.push_log("正在挂载 Google Drive 缓存目录…");
            self.emit_status(&event_bus);
            match run_cli_with_timeout(
                &acc.command,
                &["drivemount".into(), "-s".into(), session_name.clone()],
                45,
                Some(&self.cancel_flag),
            )
            .await
            {
                Ok((true, _)) => {
                    self.push_log("✓ Google Drive 缓存目录挂载完成");
                    self.emit_status(&event_bus);
                }
                Ok((false, out)) => {
                    let clean: String = strip_ansi_codes(&out)
                        .lines()
                        .rev()
                        .find(|l| !l.trim().is_empty())
                        .unwrap_or("drivemount 返回非零退出码")
                        .trim()
                        .chars()
                        .take(180)
                        .collect();
                    tracing::warn!(
                        session = %session_name,
                        "Colab drivemount returned non-zero status: {clean}"
                    );
                    self.push_log(format!(
                        "⚠ Google Drive 挂载失败（将回退使用 VM 本地目录）：{clean}"
                    ));
                    self.emit_status(&event_bus);
                }
                Err(err) => {
                    if err.to_string() == "cancelled" || self.cancel_flag.load(Ordering::SeqCst) {
                        self.cleanup_cancelled_session(
                            &acc.command,
                            &session_name,
                            "已手动取消 Colab 启动",
                            &event_bus,
                        )
                        .await;
                        return;
                    }
                    tracing::warn!(
                        session = %session_name,
                        "Colab drivemount failed: {err}"
                    );
                    self.push_log(format!(
                        "⚠ Google Drive 挂载异常（将回退使用 VM 本地目录）：{err}"
                    ));
                    self.emit_status(&event_bus);
                }
            }
        }

        if self.cancel_flag.load(Ordering::SeqCst) {
            self.cleanup_cancelled_session(
                &acc.command,
                &session_name,
                "已手动取消 Colab 启动",
                &event_bus,
            )
            .await;
            return;
        }

        // Bootstrap ComfyUI + Anima weights inside the Colab VM.
        // Pipe the bash script via SSH stdin (`bash -s`) so `hf_token` never appears in process argv.
        self.push_log(format!(
            "正在云端 VM 内拉取/检查 ComfyUI 与 {}（首次约 1–2 分钟）…",
            cfg.anima_variant
        ));
        self.emit_status(&event_bus);
        let hf_token = self
            .inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .hf_token
            .clone();
        let script = build_colab_comfy_bootstrap_script_with_token(&cfg, &hf_token)
            .replace("\r\n", "\n");
        let ssh_args = vec![
            "ssh".into(),
            "--force".into(),
            "-s".into(),
            session_name.clone(),
            "--".into(),
            "bash".into(),
            "-s".into(),
        ];
        match run_cli_with_timeout_and_stdin(
            &acc.command,
            &ssh_args,
            Some(script.into_bytes()),
            420,
            Some(&self.cancel_flag),
        )
        .await
        {
            Ok((true, _)) => {
                self.push_log("✓ 云端 ComfyUI 与 Anima 权重已就绪，正在建立 SSH 加密端口转发…");
            }
            Ok((false, out)) => {
                let scrubbed = scrub_secret_from_text(&strip_ansi_codes(&out), &hf_token);
                let clean: String = scrubbed
                    .lines()
                    .rev()
                    .take(4)
                    .collect::<Vec<_>>()
                    .into_iter()
                    .rev()
                    .collect::<Vec<_>>()
                    .join(" | ")
                    .chars()
                    .take(260)
                    .collect();
                {
                    let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                    guard.phase = "error".into();
                    guard.last_error = Some(format!("云端引导 ComfyUI 失败：{clean}"));
                }
                self.push_log(format!("× 引导失败：{clean}"));
                self.emit_status(&event_bus);
                return;
            }
            Err(err) => {
                let err_msg = scrub_secret_from_text(&err.to_string(), &hf_token);
                if err_msg == "cancelled" || self.cancel_flag.load(Ordering::SeqCst) {
                    self.cleanup_cancelled_session(
                        &acc.command,
                        &session_name,
                        "云端引导已取消，已尝试停止远端 Colab 会话",
                        &event_bus,
                    )
                    .await;
                    return;
                }
                let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                guard.phase = "error".into();
                guard.last_error = Some(format!("云端引导中断：{err_msg}"));
                drop(guard);
                self.emit_status(&event_bus);
                return;
            }
        }

        {
            let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            guard.phase = "tunneling".into();
        }
        self.emit_status(&event_bus);

        if let Err(err) = self.spawn_ssh_tunnel(&acc.command, &session_name, cfg.local_port) {
            let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            guard.phase = "error".into();
            guard.last_error = Some(err.to_string());
            drop(guard);
            self.push_log(format!("× SSH 隧道启动失败：{err}"));
            self.emit_status(&event_bus);
            return;
        }

        let local_url = format!("http://127.0.0.1:{}", cfg.local_port);
        let probe_deadline = Instant::now() + Duration::from_secs(90);
        let mut ready_probe: Option<ComfyProbeResult> = None;
        let mut tunnel_died_reason: Option<String> = None;
        while Instant::now() < probe_deadline {
            if self.cancel_flag.load(Ordering::SeqCst) {
                break;
            }
            // Fail fast if OpenSSH exited immediately (e.g. port in use, bad SSH key, HTTP 429).
            {
                let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(child) = guard.tunnel_child.as_mut() {
                    if let Ok(Some(exit_status)) = child.try_wait() {
                        let stderr_msg = guard
                            .tunnel_stderr_tail
                            .lock()
                            .map(|s| strip_ansi_codes(&s).trim().to_string())
                            .unwrap_or_default();
                        let compact: String = stderr_msg
                            .lines()
                            .rev()
                            .take(3)
                            .collect::<Vec<_>>()
                            .into_iter()
                            .rev()
                            .collect::<Vec<_>>()
                            .join(" | ")
                            .chars()
                            .take(240)
                            .collect();
                        tunnel_died_reason = Some(if compact.is_empty() {
                            format!("SSH 隧道进程意外退出（{exit_status}）")
                        } else {
                            format!("SSH 隧道进程意外退出（{exit_status}）：{compact}")
                        });
                        guard.tunnel_child = None;
                        break;
                    }
                }
            }
            let p = probe_comfyui_server(&local_url, "").await;
            if p.ok {
                ready_probe = Some(p);
                break;
            }
            tokio::time::sleep(Duration::from_secs(2)).await;
        }

        if let Some(probe) = ready_probe {
            self.ensure_managed_workflow(&cfg.anima_variant);
            let dev = probe.device_name.clone().unwrap_or_else(|| "Colab GPU".into());
            let generation = {
                let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                guard.session_generation = guard.session_generation.wrapping_add(1);
                guard.phase = "ready".into();
                guard.comfy_probe = Some(probe);
                guard.last_activity_at = Some(Utc::now().to_rfc3339());
                guard.last_activity_instant = Some(Instant::now());
                guard.session_generation
            };
            self.push_log(format!(
                "✓ 隧道已连通 {local_url}（{dev}），已自动生成匹配工作流「{MANAGED_COLAB_WORKFLOW_ID}」"
            ));
            self.emit_status(&event_bus);
            self.spawn_idle_watchdog(generation, event_bus);
        } else if self.cancel_flag.load(Ordering::SeqCst) {
            self.cleanup_cancelled_session(
                &acc.command,
                &session_name,
                "SSH 隧道连接已取消，已尝试停止远端 Colab 会话",
                &event_bus,
            )
            .await;
        } else {
            let err_msg = tunnel_died_reason.unwrap_or_else(|| {
                "SSH 隧道已拉起，但 90 秒内未检测到云端 ComfyUI 8188 端口响应，请查看 Colab 会话日志或重试。".into()
            });
            {
                let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                Self::kill_tunnel_locked(&mut guard);
                guard.phase = "error".into();
                guard.last_error = Some(err_msg.clone());
            }
            self.push_log(format!("× {err_msg}"));
            self.emit_status(&event_bus);
        }
    }

    fn spawn_idle_watchdog(self: &Arc<Self>, generation: u64, event_bus: EventBus) {
        let mgr = Arc::clone(self);
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(20)).await;
                let (still_active, tunnel_dead_info, reconnect_ctx, should_stop) = {
                    let mut guard = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
                    if guard.phase != "ready" || guard.session_generation != generation {
                        (false, None, None, false)
                    } else {
                        let dead_info = match guard.tunnel_child.as_mut() {
                            None => Some("SSH 隧道进程句柄丢失".to_string()),
                            Some(child) => match child.try_wait() {
                                Ok(Some(exit_status)) => {
                                    let stderr_msg = guard
                                        .tunnel_stderr_tail
                                        .lock()
                                        .map(|s| strip_ansi_codes(&s).trim().to_string())
                                        .unwrap_or_default();
                                    let compact: String = stderr_msg
                                        .lines()
                                        .rev()
                                        .take(2)
                                        .collect::<Vec<_>>()
                                        .into_iter()
                                        .rev()
                                        .collect::<Vec<_>>()
                                        .join(" | ")
                                        .chars()
                                        .take(180)
                                        .collect();
                                    guard.tunnel_child = None;
                                    Some(if compact.is_empty() {
                                        format!("SSH 隧道进程已退出（{exit_status}）")
                                    } else {
                                        format!("SSH 隧道进程已退出（{exit_status}）：{compact}")
                                    })
                                }
                                Ok(None) => None,
                                Err(err) => {
                                    guard.tunnel_child = None;
                                    Some(format!("检测 SSH 隧道状态失败：{err}"))
                                }
                            },
                        };

                        let reconnect = if dead_info.is_some() {
                            match (guard.active_command.clone(), guard.active_session.clone()) {
                                (Some(cmd), Some(sess)) => Some((cmd, sess, guard.config.local_port)),
                                _ => None,
                            }
                        } else {
                            None
                        };

                        let expired = dead_info.is_none()
                            && guard.config.idle_auto_stop_minutes > 0
                            && guard.last_activity_instant.is_some_and(|t| {
                                t.elapsed()
                                    >= Duration::from_secs(
                                        u64::from(guard.config.idle_auto_stop_minutes) * 60,
                                    )
                            });
                        (true, dead_info, reconnect, expired)
                    }
                };

                if !still_active {
                    break;
                }

                if let Some(dead_reason) = tunnel_dead_info {
                    tracing::warn!("Colab SSH tunnel liveness check failed: {dead_reason}");
                    mgr.push_log(format!("⚠ {dead_reason}，正在尝试自动重连一次…"));
                    mgr.emit_status(&event_bus);

                    let mut reconnected = false;
                    if let Some((cmd, sess, port)) = reconnect_ctx {
                        let same_gen = {
                            let g = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
                            g.phase == "ready" && g.session_generation == generation
                        };
                        if same_gen
                            && !mgr.cancel_flag.load(Ordering::SeqCst)
                            && mgr.spawn_ssh_tunnel(&cmd, &sess, port).is_ok()
                        {
                            let local_url = format!("http://127.0.0.1:{port}");
                            let retry_deadline = Instant::now() + Duration::from_secs(14);
                            while Instant::now() < retry_deadline {
                                if mgr.cancel_flag.load(Ordering::SeqCst) {
                                    break;
                                }
                                let (gen_ok, exited_early) = {
                                    let mut g = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
                                    if g.phase != "ready" || g.session_generation != generation {
                                        (false, true)
                                    } else {
                                        let exited = g
                                            .tunnel_child
                                            .as_mut()
                                            .and_then(|c| c.try_wait().ok().flatten())
                                            .is_some();
                                        (true, exited)
                                    }
                                };
                                if !gen_ok || exited_early {
                                    break;
                                }
                                let probe = probe_comfyui_server(&local_url, "").await;
                                if probe.ok {
                                    let mut g = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
                                    if g.phase == "ready" && g.session_generation == generation {
                                        g.comfy_probe = Some(probe);
                                        g.last_error = None;
                                        reconnected = true;
                                    }
                                    break;
                                }
                                tokio::time::sleep(Duration::from_secs(2)).await;
                            }
                        }
                    }

                    if reconnected {
                        mgr.push_log("✓ SSH 隧道已自动恢复连通");
                        mgr.emit_status(&event_bus);
                        continue;
                    }

                    let transitioned_error = {
                        let mut guard = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
                        if guard.phase == "ready" && guard.session_generation == generation {
                            Self::kill_tunnel_locked(&mut guard);
                            guard.phase = "error".into();
                            guard.comfy_probe = None;
                            guard.last_error = Some(format!(
                                "{dead_reason}（自动重连失败，请重新挂载或重启 Colab 会话）"
                            ));
                            true
                        } else {
                            false
                        }
                    };
                    if transitioned_error {
                        mgr.push_log("× SSH 隧道重连失败，状态已切离就绪");
                        mgr.emit_status(&event_bus);
                    }
                    break;
                }

                if should_stop {
                    let still_same_gen = {
                        let g = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
                        g.phase == "ready" && g.session_generation == generation
                    };
                    if still_same_gen {
                        mgr.push_log("已达闲置自动释放阈值，正在自动停机释放 Colab GPU…");
                        let _ = mgr.stop_instance(true, None, None, &event_bus).await;
                    }
                    break;
                }
            }
        });
    }

    /// Synchronously kill any active local SSH tunnel and wait (bounded by `timeout`) for
    /// `colab stop -s <session>` to complete when `stop_vm_on_app_exit` is enabled.
    /// Idempotent: clears active session fields before waiting so subsequent calls (e.g. `Drop`)
    /// are no-ops.
    pub fn stop_active_vm_synchronously_for_exit(&self, timeout: Duration) -> Option<String> {
        self.cancel_flag.store(true, Ordering::SeqCst);
        let (should_stop_vm, cmd_opt, sess_opt) = {
            let Ok(mut guard) = self.inner.lock() else {
                return None;
            };
            guard.session_generation = guard.session_generation.wrapping_add(1);
            Self::kill_tunnel_locked(&mut guard);
            let stop_vm = guard.config.stop_vm_on_app_exit;
            let cmd = guard.active_command.take();
            let sess = guard.active_session.take();
            if sess.is_some() || guard.phase != "idle" {
                guard.phase = "idle".into();
                guard.active_account = None;
                guard.active_gpu = None;
                guard.comfy_probe = None;
            }
            (stop_vm, cmd, sess)
        };

        if !should_stop_vm {
            return None;
        }
        let (Some(cmd_name), Some(sess)) = (cmd_opt, sess_opt) else {
            return None;
        };
        if validate_colab_command(&cmd_name).is_err()
            || validate_colab_identifier("session_name", &sess).is_err()
        {
            tracing::warn!(
                command = %cmd_name,
                session = %sess,
                "Skipped app-exit Colab stop due to invalid command/session identifier"
            );
            return Some("skipped_invalid".into());
        }
        let Some(resolved) = resolve_cli_on_path(&cmd_name) else {
            tracing::warn!(
                command = %cmd_name,
                session = %sess,
                "Colab CLI not found on PATH during app exit stop"
            );
            return Some("cli_not_found".into());
        };

        #[cfg(windows)]
        let mut c = {
            let is_batch = resolved
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("cmd") || e.eq_ignore_ascii_case("bat"));
            if is_batch {
                let mut cmd = std::process::Command::new("cmd");
                cmd.arg("/C").arg(&resolved);
                cmd
            } else {
                std::process::Command::new(&resolved)
            }
        };
        #[cfg(not(windows))]
        let mut c = std::process::Command::new(&resolved);
        c.args(["stop", "-s", &sess]);
        configure_hidden_std_command(&mut c);

        let mut child = match c.spawn() {
            Ok(ch) => ch,
            Err(err) => {
                tracing::warn!("Failed to spawn Colab app-exit stop command: {err}");
                return Some(format!("spawn_failed:{err}"));
            }
        };

        let bounded = timeout.clamp(Duration::from_secs(1), Duration::from_secs(8));
        let deadline = Instant::now() + bounded;
        loop {
            match child.try_wait() {
                Ok(Some(status)) => {
                    tracing::info!(
                        session = %sess,
                        exit_status = %status,
                        "Synchronously stopped Colab VM on app exit"
                    );
                    return Some(format!("exited:{status}"));
                }
                Ok(None) => {
                    if Instant::now() >= deadline {
                        terminate_windows_process_tree(child.id());
                        let _ = child.kill();
                        let _ = child.wait();
                        tracing::warn!(
                            session = %sess,
                            timeout_secs = bounded.as_secs(),
                            "Timed out waiting for Colab VM stop on app exit"
                        );
                        return Some("timeout".into());
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
                Err(err) => {
                    tracing::warn!("Error polling Colab app-exit stop process: {err}");
                    return Some(format!("wait_error:{err}"));
                }
            }
        }
    }

    pub async fn stop_instance(
        &self,
        stop_remote_vm: bool,
        explicit_command: Option<&str>,
        explicit_session: Option<&str>,
        event_bus: &EventBus,
    ) -> Result<ColabComfyStatusSnapshot> {
        if let Some(cmd) = explicit_command {
            validate_colab_command(cmd)?;
        }
        if let Some(sess) = explicit_session {
            validate_colab_identifier("session_name", sess)?;
        }
        let (is_stopping_active, cmd_to_stop, sess_to_stop) = {
            let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let targets_active = (explicit_command.is_none() && explicit_session.is_none())
                || (explicit_session.is_some()
                    && explicit_session == guard.active_session.as_deref());
            if targets_active {
                self.cancel_flag.store(true, Ordering::SeqCst);
                guard.session_generation = guard.session_generation.wrapping_add(1);
                guard.phase = "stopping".into();
                Self::kill_tunnel_locked(&mut guard);
            }
            let cmd = explicit_command
                .map(ToOwned::to_owned)
                .or_else(|| guard.active_command.clone());
            let sess = explicit_session
                .map(ToOwned::to_owned)
                .or_else(|| guard.active_session.clone());
            (targets_active, cmd, sess)
        };
        self.emit_status(event_bus);

        if stop_remote_vm {
            if let (Some(cmd), Some(sess)) = (cmd_to_stop, sess_to_stop) {
                self.push_log(format!("正在停止远端 Colab 会话 {sess} ({cmd})…"));
                let _ = run_cli_with_timeout(
                    &cmd,
                    &["stop".into(), "-s".into(), sess.clone()],
                    25,
                    None,
                )
                .await;
                self.push_log(format!("✓ 已发送停机指令：{sess}"));
            }
        }

        if is_stopping_active {
            let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            Self::kill_tunnel_locked(&mut guard);
            guard.session_generation = guard.session_generation.wrapping_add(1);
            guard.phase = "idle".into();
            guard.active_account = None;
            guard.active_command = None;
            guard.active_session = None;
            guard.active_gpu = None;
            guard.started_at = None;
            guard.last_activity_at = None;
            guard.last_activity_instant = None;
            guard.comfy_probe = None;
        }
        self.emit_status(event_bus);
        Ok(self.snapshot())
    }
}

impl Drop for ColabComfyManager {
    fn drop(&mut self) {
        // Fallback when dropped outside Tauri's ExitRequested hook (no-op if already stopped).
        let _ = self.stop_active_vm_synchronously_for_exit(Duration::from_secs(6));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grab_schedule_tries_l4_across_all_accounts_before_stepping_up() {
        let cfg = ColabComfyConfig {
            accounts: vec![
                ColabAccountConfig {
                    name: "acc1".into(),
                    command: "colab".into(),
                    enabled: true,
                },
                ColabAccountConfig {
                    name: "acc2".into(),
                    command: "colab2".into(),
                    enabled: true,
                },
                ColabAccountConfig {
                    name: "disabled".into(),
                    command: "colab3".into(),
                    enabled: false,
                },
            ],
            gpu_priority: vec!["L4".into(), "A100".into()],
            max_rounds: 1,
            ..Default::default()
        };
        let plan = build_grab_schedule(&cfg);
        assert_eq!(plan.len(), 4);
        assert_eq!(
            plan.iter()
                .map(|(r, a, g)| (*r, a.command.as_str(), g.as_str()))
                .collect::<Vec<_>>(),
            vec![
                (1, "colab", "L4"),
                (1, "colab2", "L4"),
                (1, "colab", "A100"),
                (1, "colab2", "A100"),
            ]
        );
    }

    #[test]
    fn bootstrap_script_targets_exact_circlestone_anima_files_and_optional_drive() {
        let cfg = ColabComfyConfig {
            anima_variant: "anima-preview3-base.safetensors".into(),
            drive_cache_dir: "/content/drive/MyDrive/AnimaModels".into(),
            ..Default::default()
        };
        let script = build_colab_comfy_bootstrap_script(&cfg);
        assert!(script.contains("split_files/diffusion_models/anima-preview3-base.safetensors"));
        assert!(script.contains("split_files/text_encoders/qwen_3_06b_base.safetensors"));
        assert!(script.contains("split_files/vae/qwen_image_vae.safetensors"));
        assert!(script.contains("/content/drive/MyDrive/AnimaModels"));
        assert!(script.contains("main.py --listen 127.0.0.1 --port 8188"));
    }

    #[test]
    fn parses_colab_sessions_table_and_strips_ansi() {
        let raw = "\x1b[32m┌──────────────┬────────┬─────────┐\x1b[0m\n│ Session      │ GPU    │ Status  │\n│ elaina-comfy │ L4     │ Running │\n│ other-job    │ A100   │ Running │\n└──────────────┴────────┴─────────┘";
        let sessions = parse_colab_sessions_output(raw);
        assert_eq!(sessions.len(), 2);
        assert_eq!(sessions[0].name, "elaina-comfy");
        assert_eq!(sessions[0].gpu.as_deref(), Some("L4"));
        assert_eq!(sessions[1].name, "other-job");
        assert_eq!(sessions[1].gpu.as_deref(), Some("A100"));
    }

    #[test]
    fn config_persists_and_reloads_cleanly() {
        let tmp = std::env::temp_dir().join(format!(
            "elaina_colab_cfg_test_{}",
            Utc::now().timestamp_nanos_opt().unwrap_or(1)
        ));
        let mgr = ColabComfyManager::new(&tmp);
        let mut cfg = mgr.get_config();
        cfg.gpu_priority = vec!["L4".into(), "A100".into()];
        cfg.local_port = 18288;
        cfg.idle_auto_stop_minutes = 45;
        mgr.save_config(cfg).unwrap();

        let mgr2 = ColabComfyManager::new(&tmp);
        let loaded = mgr2.get_config();
        assert_eq!(loaded.gpu_priority, vec!["L4", "A100"]);
        assert_eq!(loaded.local_port, 18288);
        assert_eq!(loaded.idle_auto_stop_minutes, 45);
        assert_eq!(mgr2.local_base_url(), "http://127.0.0.1:18288");
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn remote_bootstrap_exec_arg_contains_zero_shell_metacharacters() {
        let cfg = ColabComfyConfig::default();
        let script = build_colab_comfy_bootstrap_script(&cfg);
        let arg = build_colab_remote_bootstrap_exec_arg(&script);
        assert!(arg.starts_with("exec(__import__('base64').b64decode('"));
        for forbidden in [' ', '\n', '\r', '|', '&', '>', '<', '%', '"', '^', ';'] {
            assert!(
                !arg.contains(forbidden),
                "bootstrap exec arg must not contain {forbidden:?} for Windows cmd.exe safety"
            );
        }
    }

    #[test]
    fn ssh_proxy_command_wraps_windows_cmd_batch_wrappers() {
        let cmd_proxy = build_ssh_proxy_command(Path::new(r"C:\bin\colab2.cmd"), "elaina-comfy");
        #[cfg(windows)]
        assert!(
            cmd_proxy.starts_with("cmd.exe /c "),
            "Windows .cmd wrapper must be invoked via cmd.exe /c, got: {cmd_proxy}"
        );
        let exe_proxy = build_ssh_proxy_command(Path::new(r"C:\bin\colab.exe"), "elaina-comfy");
        assert!(
            !exe_proxy.starts_with("cmd.exe /c "),
            "native executable should not wrap in cmd.exe /c, got: {exe_proxy}"
        );
    }

    #[test]
    fn hf_token_stored_in_separate_secret_file_redacted_in_json_and_passed_via_curl_stdin() {
        let tmp = std::env::temp_dir().join(format!(
            "elaina_colab_secret_test_{}",
            Utc::now().timestamp_nanos_opt().unwrap_or(2)
        ));
        let mgr = ColabComfyManager::new(&tmp);
        assert!(!mgr.snapshot().has_hf_token);

        let mut cfg = mgr.get_config();
        cfg.hf_token = "hf_secret_abc123".into();
        let saved = mgr.save_config_with_options(cfg, false).unwrap();
        assert!(saved.hf_token.is_empty(), "returned config must redact hf_token");
        assert!(mgr.get_config().hf_token.is_empty(), "get_config must redact hf_token");
        assert!(mgr.snapshot().has_hf_token, "snapshot must report has_hf_token=true");

        let json_on_disk =
            std::fs::read_to_string(tmp.join("Data").join("Theater").join(COLAB_CONFIG_FILE))
                .unwrap();
        assert!(
            !json_on_disk.contains("hf_secret_abc123"),
            "colab_comfy_config.json must never store plaintext hf_token"
        );
        let secret_on_disk =
            std::fs::read_to_string(tmp.join("Data").join("Theater").join(COLAB_HF_SECRET_FILE))
                .unwrap();
        assert_eq!(secret_on_disk.trim(), "hf_secret_abc123");

        // Saving again with empty hf_token must preserve existing secret.
        let mut cfg2 = mgr.get_config();
        cfg2.local_port = 18388;
        mgr.save_config_with_options(cfg2, false).unwrap();
        assert!(mgr.snapshot().has_hf_token);

        // Reloading from disk must still detect secret and keep config.hf_token empty.
        let mgr2 = ColabComfyManager::new(&tmp);
        assert!(mgr2.snapshot().has_hf_token);
        assert!(mgr2.get_config().hf_token.is_empty());

        // Remote bootstrap script must pass auth via `curl -K -` stdin, never `-H 'Authorization:'`.
        let script =
            build_colab_comfy_bootstrap_script_with_token(&mgr2.get_config(), "hf_secret_abc123");
        assert!(script.contains("curl -fL --retry 3 -C - -K -"));
        assert!(script.contains("printf 'header = \"Authorization: Bearer %s\"\\n'"));
        assert!(!script.contains("-H 'Authorization:"));

        // Explicit clear_hf_token=true removes secret file & clears has_hf_token.
        mgr2.save_config_with_options(mgr2.get_config(), true).unwrap();
        assert!(!mgr2.snapshot().has_hf_token);
        assert!(!tmp.join("Data").join("Theater").join(COLAB_HF_SECRET_FILE).exists());

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn strict_whitelist_blocks_injection_in_session_variant_and_command() {
        assert!(validate_colab_identifier("session_name", "elaina-comfy_01.a").is_ok());
        assert!(validate_colab_identifier("session_name", "elaina & calc.exe").is_err());
        assert!(validate_colab_identifier("session_name", "foo|bar").is_err());
        assert!(validate_colab_identifier("session_name", "foo%PATH%").is_err());
        assert!(validate_colab_identifier("anima_variant", "../evil.safetensors").is_err());
        assert!(validate_colab_identifier("anima_variant", "anima\"; rm -rf /").is_err());

        assert!(validate_colab_command("colab").is_ok());
        assert!(validate_colab_command("colab2").is_ok());
        assert!(validate_colab_command(r"C:\Program Files\Colab\colab.exe").is_ok());
        assert!(validate_colab_command("colab & whoami").is_err());
        assert!(validate_colab_command("colab --evil").is_err());
        assert!(validate_colab_command(r"C:\bin\colab.cmd & calc").is_err());

        let tmp = std::env::temp_dir().join(format!(
            "elaina_colab_val_test_{}",
            Utc::now().timestamp_nanos_opt().unwrap_or(3)
        ));
        let mgr = Arc::new(ColabComfyManager::new(&tmp));
        let mut bad_cfg = mgr.get_config();
        bad_cfg.session_name = "bad&session".into();
        assert!(mgr.save_config(bad_cfg).is_err());

        let (bus, _rx) = EventBus::new(16);
        assert!(mgr
            .attach_session(
                "colab".into(),
                "acc".into(),
                "bad|session".into(),
                None,
                bus
            )
            .is_err());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn truncate_utf8_tail_never_panics_on_multibyte_boundaries_and_scrub_covers_base64() {
        // Build a string > 2048 bytes made purely of 3-byte CJK + 4-byte emoji chars
        // where `len - 2048` lands inside a multi-byte UTF-8 sequence.
        let mut s = "中".repeat(700); // 2100 bytes; 2100 - 2048 = 52 (52 % 3 == 1 -> mid-char!)
        assert!(!s.is_char_boundary(s.len() - 2048));
        truncate_utf8_tail(&mut s, 2048);
        assert!(s.len() <= 2048);
        assert!(s.chars().all(|c| c == '中'));

        let mut emoji = "🌟".repeat(600); // 2400 bytes
        truncate_utf8_tail(&mut emoji, 2048);
        assert!(emoji.len() <= 2048);
        assert!(emoji.chars().all(|c| c == '🌟'));

        // Secret scrubber must redact both raw and base64-encoded forms of hf_token.
        let secret = "hf_super_secret_token_999";
        let b64 = base64::engine::general_purpose::STANDARD.encode(secret.as_bytes());
        let log_line = format!("raw={secret} b64={b64}");
        let scrubbed = scrub_secret_from_text(&log_line, secret);
        assert!(!scrubbed.contains(secret), "raw secret leaked: {scrubbed}");
        assert!(!scrubbed.contains(&b64), "base64 secret leaked: {scrubbed}");
    }
}
