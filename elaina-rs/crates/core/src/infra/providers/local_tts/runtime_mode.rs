//! Settings adapter for the engine-owned ONNX mode policy.
use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::process::Command;

use super::service::{service_spec, style_bert_onnx_command};

pub const STYLE_BERT_SERVICE: &str = "style-bert-vits2-jpextra";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VoiceRuntimeMode {
    Balanced,
    Performance,
}

impl VoiceRuntimeMode {
    fn as_str(self) -> &'static str {
        match self {
            Self::Balanced => "balanced",
            Self::Performance => "performance",
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ModePolicyStatus {
    pub saved_mode: VoiceRuntimeMode,
    pub requested_mode: VoiceRuntimeMode,
    pub effective_mode: VoiceRuntimeMode,
    pub performance_available: bool,
    pub reason: Option<String>,
    pub override_mode: Option<VoiceRuntimeMode>,
}

#[derive(Debug, Serialize)]
pub struct VoiceRuntimeModeStatus {
    pub available: bool,
    pub unavailable_reason: Option<String>,
    pub policy: Option<ModePolicyStatus>,
    pub running_mode: Option<VoiceRuntimeMode>,
    pub running_reason: Option<String>,
    pub online: bool,
    pub restart_required: bool,
    pub restart_available: bool,
}

impl VoiceRuntimeModeStatus {
    fn unavailable(reason: String) -> Self {
        Self {
            available: false,
            unavailable_reason: Some(reason),
            policy: None,
            running_mode: None,
            running_reason: None,
            online: false,
            restart_required: false,
            restart_available: false,
        }
    }
}

async fn run_selector(
    python: &Path,
    script: &Path,
    engine: &Path,
    mode: Option<VoiceRuntimeMode>,
) -> crate::Result<ModePolicyStatus> {
    let mut command = Command::new(python);
    command
        .arg("-B")
        .arg(script)
        .arg("--engine-root")
        .arg(engine)
        .arg("--json");
    if let Some(mode) = mode {
        command.arg(mode.as_str());
    }
    command.kill_on_drop(true).env("PYTHONUTF8", "1");
    #[cfg(target_os = "windows")]
    command.creation_flags(0x08000000); // CREATE_NO_WINDOW
    let output = tokio::time::timeout(Duration::from_secs(20), command.output())
        .await
        .map_err(|_| crate::AppError::Other("Voice mode settings timed out".into()))??;
    if !output.status.success() {
        return Err(crate::AppError::Config(format!(
            "Voice mode settings: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    Ok(serde_json::from_slice(&output.stdout)?)
}

/// Reads and writes the same policy helper used by the standalone selector.
/// It never starts/stops a voice service and never imports CUDA or model weights.
pub async fn settings(
    root: &Path,
    mode: Option<VoiceRuntimeMode>,
) -> crate::Result<VoiceRuntimeModeStatus> {
    let spec = service_spec(STYLE_BERT_SERVICE)?;
    let engine = root.join(spec.working_dir_rel);
    let runtime = std::env::var("ELAINA_STYLE_BERT_RUNTIME").unwrap_or_else(|_| "auto".into());
    let selected =
        style_bert_onnx_command(root, &engine, &runtime).map_err(crate::AppError::Config)?;
    let script = root.join("elaina-rs/scripts/tts_onnx/set_runtime_mode.py");
    let Some((python, _)) = selected.filter(|_| script.is_file()) else {
        let reason = "当前语音引擎尚未启用经过验证的本地加速运行环境。".to_string();
        if mode.is_some() {
            return Err(crate::AppError::Config(reason));
        }
        return Ok(VoiceRuntimeModeStatus::unavailable(reason));
    };
    if mode.is_some() && std::env::var_os("ELAINA_ONNX_MODE").is_some() {
        return Err(crate::AppError::Config(
            "运行模式由启动环境固定，请先移除环境覆盖再修改设置。".into(),
        ));
    }
    let policy = run_selector(&python, &script, &engine, mode).await?;
    let mut status = VoiceRuntimeModeStatus {
        available: true,
        unavailable_reason: None,
        policy: Some(policy),
        running_mode: None,
        running_reason: None,
        online: false,
        restart_required: false,
        restart_available: false,
    };
    let response = reqwest::Client::builder()
        .timeout(Duration::from_secs(2))
        .build()?
        .get(format!("{}/health", spec.base_url()))
        .send()
        .await;
    if let Ok(response) = response {
        status.online = true;
        if let Ok(health) = response.json::<serde_json::Value>().await {
            if health["runtime"] == "onnx-cuda" {
                status.running_mode = serde_json::from_value(health["mode"].clone()).ok();
                status.running_reason = health["mode_reason"].as_str().map(str::to_string);
            }
        }
    }
    status.restart_required = status.online
        && status.running_mode != status.policy.as_ref().map(|policy| policy.effective_mode);
    Ok(status)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn voice_runtime_mode_unprepared_is_readable_but_not_writable() {
        let root = std::env::temp_dir().join(format!(
            "elaina-unprepared-mode-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let status = settings(&root, None).await.unwrap();
        assert!(!status.available);
        assert!(status.policy.is_none());
        assert!(!status.restart_available);
        assert!(settings(&root, Some(VoiceRuntimeMode::Balanced))
            .await
            .is_err());
        assert!(
            !root.exists(),
            "An unavailable read/save must not create engine files"
        );
    }
}
