//! Settings adapter for engine-owned voice runtime mode policies.
use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::process::Command;

use super::service::{
    get_python_executable, gpt_sovits_command, service_spec, style_bert_onnx_command,
};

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
    pub service: String,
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
    fn unavailable(service: &str, reason: String) -> Self {
        Self {
            service: service.into(),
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
    service: &str,
    mode: Option<VoiceRuntimeMode>,
) -> crate::Result<VoiceRuntimeModeStatus> {
    let spec = service_spec(service)?;
    let engine = root.join(spec.working_dir_rel);
    let (selected, script, override_key, health_runtime) = if spec.id == STYLE_BERT_SERVICE {
        let runtime = std::env::var("ELAINA_STYLE_BERT_RUNTIME").unwrap_or_else(|_| "auto".into());
        (
            style_bert_onnx_command(root, &engine, &runtime)
                .map_err(crate::AppError::Config)?
                .map(|(python, _)| python),
            root.join("elaina-rs/scripts/tts_onnx/set_runtime_mode.py"),
            "ELAINA_ONNX_MODE",
            "onnx-cuda",
        )
    } else {
        let python = get_python_executable(&spec.env_type, &engine, root);
        let runtime = std::env::var("ELAINA_GPT_SOVITS_RUNTIME").unwrap_or_else(|_| "auto".into());
        let args = gpt_sovits_command(root, &engine, &runtime, vec!["api_v2.py".into()])
            .map_err(crate::AppError::Config)?;
        let ready = args.first().is_some_and(|arg| arg == "-B")
            && python.is_file()
            && engine.join("api_v2.py").is_file();
        (
            ready.then_some(python),
            root.join("elaina-rs/scripts/tts_gpt_sovits/set_runtime_mode.py"),
            "ELAINA_GPT_SOVITS_MODE",
            "gpt-sovits-cuda",
        )
    };
    let Some(python) = selected.filter(|_| script.is_file()) else {
        let reason = "当前语音引擎尚未启用经过验证的本地加速运行环境。".to_string();
        if mode.is_some() {
            return Err(crate::AppError::Config(reason));
        }
        return Ok(VoiceRuntimeModeStatus::unavailable(spec.id, reason));
    };
    if mode.is_some() && std::env::var_os(override_key).is_some() {
        return Err(crate::AppError::Config(
            "运行模式由启动环境固定，请先移除环境覆盖再修改设置。".into(),
        ));
    }
    let policy = run_selector(&python, &script, &engine, mode).await?;
    let mut status = VoiceRuntimeModeStatus {
        service: spec.id.into(),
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
            if health["runtime"] == health_runtime {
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
    #[ignore = "requires a disposable ELAINA_GPT_MODE_FIXTURE_ROOT with validated engine assets"]
    async fn gpt_runtime_mode_round_trips_through_the_real_selector() {
        let root =
            std::path::PathBuf::from(std::env::var_os("ELAINA_GPT_MODE_FIXTURE_ROOT").unwrap());
        assert!(root.join("gpt-mode-fixture").is_file());
        let service = "gpt-sovits-v2proplus";
        let read = settings(&root, service, None).await.unwrap();
        assert!(read.available);
        assert_eq!(read.service, service);
        assert!(read.policy.unwrap().performance_available);
        for mode in [VoiceRuntimeMode::Performance, VoiceRuntimeMode::Balanced] {
            let saved = settings(&root, service, Some(mode))
                .await
                .unwrap()
                .policy
                .unwrap();
            assert_eq!(saved.saved_mode, mode);
            assert_eq!(saved.effective_mode, mode);
            assert_eq!(
                settings(&root, service, None)
                    .await
                    .unwrap()
                    .policy
                    .unwrap()
                    .saved_mode,
                mode
            );
        }
    }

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
        let status = settings(&root, STYLE_BERT_SERVICE, None).await.unwrap();
        assert!(!status.available);
        assert!(status.policy.is_none());
        assert!(!status.restart_available);
        assert!(
            settings(&root, STYLE_BERT_SERVICE, Some(VoiceRuntimeMode::Balanced))
                .await
                .is_err()
        );
        let gpt = settings(&root, "gpt-sovits-v2proplus", None).await.unwrap();
        assert_eq!(gpt.service, "gpt-sovits-v2proplus");
        assert!(!gpt.available);
        assert!(settings(&root, "unknown", None).await.is_err());
        assert!(
            !root.exists(),
            "An unavailable read/save must not create engine files"
        );
    }
}
