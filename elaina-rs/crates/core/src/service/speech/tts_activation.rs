use std::sync::Arc;
use std::time::Duration;

use serde::Serialize;
use tokio::time::sleep;

use crate::infra::audio::wav::{looks_like_audio, parse_wav_layout};
use crate::infra::loader::config::{
    load_runtime_config, runtime_config_write_lock, save_runtime_config, RuntimeConfig,
};
use crate::infra::loader::paths::get_config_dir;
use crate::infra::providers::local_tts::service::{is_port_online, TtsServiceSpec, TTS_SERVICES};
use crate::infra::providers::local_tts::{
    assets::resolve_ref_audio, identity::normalize_tts_provider,
};
use crate::interface::bus::EventBus;
use crate::interface::event_types::{AppEvent, MultimodalEvent};
use crate::interface::ObjectRegistry;
use crate::Result;

pub struct ActivationContext {
    pub config: Arc<std::sync::RwLock<RuntimeConfig>>,
    pub registry: Arc<ObjectRegistry>,
    pub supervisor: Arc<crate::infra::supervisor::ExternalProcessSupervisor>,
    pub event_bus: EventBus,
    pub activation_lock: Arc<tokio::sync::Mutex<()>>,
    pub(super) usage: Arc<super::tts_usage::TtsRuntimeUsage>,
}

#[derive(Debug, Serialize)]
pub struct ActivationResult {
    pub operation_id: String,
    pub provider: String,
    pub model: String,
    pub voice_language: String,
}

#[derive(Clone)]
struct PreviousRoute {
    provider: String,
    model: String,
    voice_language: String,
}

fn apply_tts_activation_to_latest_config(
    mut config: RuntimeConfig,
    provider: &str,
    model: &str,
    voice_language: &str,
) -> RuntimeConfig {
    config.tts_primary.provider = provider.to_string();
    config.tts_primary.model = model.to_string();
    config.companion.tts_speech_language = voice_language.to_string();
    config
        .companion
        .tts_provider_language_preferences
        .insert(provider.to_string(), voice_language.to_string());
    config.resolve();
    config
}

pub async fn run_activation_transaction(
    ctx: ActivationContext,
    operation_id: String,
    provider_raw: String,
    model: String,
    voice_language: String,
) -> Result<ActivationResult> {
    let provider = normalize_tts_provider(&provider_raw)
        .map(str::to_string)
        .map_err(|error| {
            emit_state(
                &ctx.event_bus,
                &operation_id,
                &provider_raw,
                None,
                "failed",
                None,
                "failed",
                false,
                None,
                Some("invalid_provider"),
                Some(&error.to_string()),
            );
            error
        })?;

    // Exclude live inference before taking the startup/activation mutex. The
    // reverse order would deadlock a cold synthesis waiting on that mutex.
    let _session = ctx.usage.gate.clone().write_owned().await;
    let _providers = ctx.usage.acquire_all().await;
    let previous = {
        let config = ctx.config.read().unwrap();
        PreviousRoute {
            provider: normalize_tts_provider(&config.tts_primary.provider)
                .unwrap_or("style-bert-vits2-jpextra")
                .to_string(),
            model: config.tts_primary.model.clone(),
            voice_language: if config.companion.tts_speech_language.is_empty() {
                "ja".to_string()
            } else {
                config.companion.tts_speech_language.clone()
            },
        }
    };

    emit_state(
        &ctx.event_bus,
        &operation_id,
        &provider,
        Some(&previous.provider),
        "validating",
        Some(&previous.provider),
        "validating",
        false,
        None,
        None,
        None,
    );

    let _activation_guard = ctx.activation_lock.lock().await;
    let target_spec = match service_spec(&provider) {
        Ok(spec) => spec,
        Err(error) => {
            emit_state(
                &ctx.event_bus,
                &operation_id,
                &provider,
                Some(&previous.provider),
                "failed",
                Some(&previous.provider),
                "failed",
                false,
                None,
                Some("provider_not_found"),
                Some(&error.to_string()),
            );
            return Err(error);
        }
    };
    if let Err(error) = validate_route(&ctx, &provider, &model, &voice_language).await {
        emit_state(
            &ctx.event_bus,
            &operation_id,
            &provider,
            Some(&previous.provider),
            "failed",
            Some(&previous.provider),
            "failed",
            false,
            None,
            Some("invalid_route"),
            Some(&error.to_string()),
        );
        return Err(error);
    }

    let target_was_online = is_port_online(target_spec.port);
    let previous_spec = TTS_SERVICES
        .iter()
        .find(|spec| spec.id == previous.provider);
    let previous_was_online = previous_spec.is_some_and(|spec| is_port_online(spec.port));
    let mut target_started = false;

    let activation_result = async {
        if provider != previous.provider && previous_was_online {
            emit_state(
                &ctx.event_bus,
                &operation_id,
                &provider,
                Some(&previous.provider),
                "stopping_previous",
                Some(&previous.provider),
                "unloaded",
                false,
                None,
                None,
                None,
            );
            let spec = service_spec(&previous.provider)?;
            stop_previous_service_for_switch(
                &ctx.supervisor,
                spec.id,
                spec.port,
                Duration::from_secs(20),
            )
            .await?;
            tracing::info!(
                previous_provider = %previous.provider,
                previous_port = spec.port,
                "Previous TTS engine stopped and port closed"
            );
        }

        emit_state(
            &ctx.event_bus,
            &operation_id,
            &provider,
            Some(&previous.provider),
            "starting",
            Some(&previous.provider),
            "loading",
            false,
            None,
            None,
            None,
        );

        if !target_was_online {
            tracing::info!(target_provider = %provider, "Starting target TTS engine");
            ctx.supervisor.start(target_spec.id).await?;
            target_started = true;
            wait_for_service_ready(&ctx.supervisor, target_spec).await?;
        } else {
            wait_for_port_state(target_spec.port, true, Duration::from_secs(5)).await?;
        }

        emit_state(
            &ctx.event_bus,
            &operation_id,
            &provider,
            Some(&previous.provider),
            "loading_model",
            Some(&previous.provider),
            "loading",
            false,
            None,
            None,
            None,
        );
        emit_state(
            &ctx.event_bus,
            &operation_id,
            &provider,
            Some(&previous.provider),
            "probing",
            Some(&previous.provider),
            "loading",
            false,
            None,
            None,
            None,
        );
        probe_route(&ctx, &provider, &model, &voice_language).await?;

        {
            let _config_write = runtime_config_write_lock().lock().await;
            let config = apply_tts_activation_to_latest_config(
                load_runtime_config(&get_config_dir())?,
                &provider,
                &model,
                &voice_language,
            );
            save_runtime_config(&config)?;
            *ctx.config.write().unwrap() = config;
        }

        Ok::<(), crate::AppError>(())
    }
    .await;

    if let Err(error) = activation_result {
        tracing::error!(
            previous_provider = %previous.provider,
            target_provider = %provider,
            error = %error,
            "TTS engine activation failed before rollback"
        );
        let rollback_status = rollback(
            &ctx,
            &operation_id,
            &previous,
            previous_spec,
            previous_was_online,
            &provider,
            target_spec,
            target_started,
        )
        .await;
        let message = error.to_string();
        emit_state(
            &ctx.event_bus,
            &operation_id,
            &provider,
            Some(&previous.provider),
            "failed",
            Some(&previous.provider),
            "failed",
            false,
            Some(&rollback_status),
            Some("activation_failed"),
            Some(&message),
        );
        return Err(crate::AppError::Other(message));
    }

    emit_state(
        &ctx.event_bus,
        &operation_id,
        &provider,
        Some(&previous.provider),
        "ready",
        Some(&provider),
        "ready",
        true,
        None,
        None,
        None,
    );

    Ok(ActivationResult {
        operation_id,
        provider,
        model,
        voice_language,
    })
}

fn service_spec(provider: &str) -> Result<&'static TtsServiceSpec> {
    TTS_SERVICES
        .iter()
        .find(|spec| spec.id == provider)
        .ok_or_else(|| crate::AppError::NotFound(format!("TTS provider '{provider}'")))
}

async fn validate_route(
    ctx: &ActivationContext,
    provider: &str,
    model: &str,
    voice_language: &str,
) -> Result<()> {
    if model.trim().is_empty() || (provider.starts_with("gpt-sovits-v5") && !model.contains('|')) {
        return Err(crate::AppError::Config(format!(
            "Provider '{provider}' requires an explicit installed model selection"
        )));
    }

    if provider == "style-bert-vits2-jpextra" {
        crate::infra::providers::local_tts::style_bert_catalog::inventory(
            &crate::infra::loader::paths::get_project_root(),
        ).and_then(|catalog| catalog.validate_model(model)).map_err(crate::AppError::Config)?;
    }

    let provider_id = format!("provider.{provider}");
    let object = ctx
        .registry
        .get_object(&provider_id)?
        .ok_or_else(|| crate::AppError::NotFound(provider_id.clone()))?;
    let tts_provider = object.as_tts_provider().ok_or_else(|| {
        crate::AppError::Config(format!("{provider_id} does not implement TtsProvider"))
    })?;
    if !tts_provider
        .supported_languages()
        .iter()
        .any(|language| language == voice_language)
    {
        return Err(crate::AppError::Config(format!(
            "Provider '{provider}' does not support voice language '{voice_language}'"
        )));
    }
    Ok(())
}

async fn probe_route(
    ctx: &ActivationContext,
    provider: &str,
    model: &str,
    voice_language: &str,
) -> Result<()> {
    let provider_id = format!("provider.{provider}");
    let object = ctx
        .registry
        .get_object(&provider_id)?
        .ok_or_else(|| crate::AppError::NotFound(provider_id.clone()))?;
    let tts_provider = object.as_tts_provider().ok_or_else(|| {
        crate::AppError::Config(format!("{provider_id} does not implement TtsProvider"))
    })?;
    let ref_audio = resolve_ref_audio("Normal");
    if !ref_audio.exists() {
        return Err(crate::AppError::NotFound(format!(
            "Reference audio {}",
            ref_audio.display()
        )));
    }
    let text = match voice_language {
        "zh" => "这是语音引擎启动验证。",
        "en" => "Voice engine activation check.",
        _ => "これは音声エンジンの起動確認です。",
    };
    let synthesis = crate::interface::TtsSynthesisContext {
        text,
        mood: "Normal",
        language: voice_language,
        provider_id: provider,
        model_identity: model,
        ref_audio_path: &ref_audio,
        voice_descriptor: None,
        cancellation_flag: None,
        speed: None,
        style_weight: None,
        style_bert_tuning: None,
        assist_text: None,
        prosody_anchor: None,
    };
    let bytes = tts_provider.synthesize(synthesis).await?;
    if !looks_like_audio(&bytes, "wav") {
        return Err(crate::AppError::Api(format!(
            "Provider '{provider}' activation probe returned a non-audio payload"
        )));
    }
    parse_wav_layout(&bytes).map_err(|error| {
        crate::AppError::Api(format!(
            "Provider '{provider}' activation probe returned invalid WAV: {error}"
        ))
    })?;
    Ok(())
}

async fn rollback(
    ctx: &ActivationContext,
    operation_id: &str,
    previous: &PreviousRoute,
    previous_spec: Option<&TtsServiceSpec>,
    previous_was_online: bool,
    target_provider: &str,
    target_spec: &TtsServiceSpec,
    target_started: bool,
) -> String {
    emit_state(
        &ctx.event_bus,
        operation_id,
        target_provider,
        Some(&previous.provider),
        "rolling_back",
        Some(&previous.provider),
        "loading",
        false,
        Some("running"),
        None,
        None,
    );

    if target_started && target_provider != previous.provider {
        let stop_result = ctx.supervisor.stop(target_spec.id).await;
        let offline_result =
            wait_for_port_state(target_spec.port, false, Duration::from_secs(20)).await;
        if let Err(error) = offline_result {
            tracing::error!(
                target_provider,
                target_port = target_spec.port,
                stop_error = ?stop_result.err(),
                offline_error = %error,
                "Failed to stop target TTS engine before restoring previous engine"
            );
            return "failed_stop_target_before_restore".to_string();
        }
        if let Err(error) = stop_result {
            tracing::warn!(target_provider, error = %error, "Target TTS engine stopped despite supervisor stop error");
        }
    }

    if previous_was_online {
        let Some(spec) = previous_spec else {
            return "failed_previous_service_missing".to_string();
        };
        if !is_port_online(spec.port)
            && (ctx.supervisor.start(spec.id).await.is_err()
                || wait_for_service_ready(&ctx.supervisor, spec).await.is_err())
        {
            return "failed_restart_previous".to_string();
        }
    }

    if target_provider == previous.provider
        && (!previous.model.is_empty() && previous.model != "default")
        && probe_route(
            ctx,
            &previous.provider,
            &previous.model,
            &previous.voice_language,
        )
        .await
        .is_err()
    {
        return "failed_restore_previous_model".to_string();
    }

    "restored_previous".to_string()
}

async fn stop_previous_service_for_switch(
    supervisor: &crate::infra::supervisor::ExternalProcessSupervisor,
    provider: &str,
    port: u16,
    timeout: Duration,
) -> Result<()> {
    let status = supervisor.status(provider)?;
    if status.pid.is_none() && is_port_online(port) {
        let recovery = service_spec(provider)
            .and_then(crate::infra::providers::local_tts::orphan_process::stop_verified_orphan);
        if let Err(error) = recovery {
            return Err(crate::AppError::Other(format!(
                "Previous TTS engine '{provider}' is listening on port {port} but is not managed by this application; verified orphan recovery failed: {error}"
            )));
        }
        tracing::info!(
            provider,
            port,
            "Recovered orphaned project TTS listener before switching engines"
        );
    } else {
        supervisor.stop(provider).await?;
    }
    wait_for_port_state(port, false, timeout).await.map_err(|_| {
        crate::AppError::Other(format!(
            "Previous TTS engine '{provider}' is still listening on port {port} after stop; the new engine was not started"
        ))
    })
}

async fn wait_for_port_state(port: u16, expected_online: bool, timeout: Duration) -> Result<()> {
    let deadline = tokio::time::Instant::now() + timeout;
    while tokio::time::Instant::now() < deadline {
        if is_port_online(port) == expected_online {
            return Ok(());
        }
        sleep(Duration::from_millis(500)).await;
    }
    Err(crate::AppError::Other(format!(
        "TTS service port {port} did not become {} before timeout",
        if expected_online { "online" } else { "offline" }
    )))
}

async fn wait_for_service_ready(
    supervisor: &crate::infra::supervisor::ExternalProcessSupervisor,
    spec: &TtsServiceSpec,
) -> Result<()> {
    // GPT-SoVITS loads several large weights before binding its HTTP port.
    // A short fixed port deadline rejects an otherwise healthy cold start.
    let startup_timeout = if spec.id.starts_with("gpt-sovits-v5") {
        Duration::from_secs(180)
    } else {
        Duration::from_secs(180)
    };
    let deadline = tokio::time::Instant::now() + startup_timeout;
    while tokio::time::Instant::now() < deadline {
        if is_port_online(spec.port) {
            return Ok(());
        }
        let status = supervisor.status(spec.id)?;
        if status.pid.is_none() {
            return Err(crate::AppError::Other(format!(
                "TTS engine '{}' exited before port {} became ready: {}",
                spec.id,
                spec.port,
                status.last_error.as_deref().unwrap_or("process stopped")
            )));
        }
        sleep(Duration::from_millis(500)).await;
    }
    Err(crate::AppError::Other(format!(
        "TTS engine '{}' did not open port {} within {} seconds",
        spec.id,
        spec.port,
        startup_timeout.as_secs()
    )))
}

#[allow(clippy::too_many_arguments)]
fn emit_state(
    event_bus: &EventBus,
    operation_id: &str,
    target_provider: &str,
    previous_provider: Option<&str>,
    phase: &str,
    active_provider: Option<&str>,
    model_status: &str,
    switch_allowed: bool,
    rollback_status: Option<&str>,
    error_code: Option<&str>,
    error_message: Option<&str>,
) {
    event_bus.emit(AppEvent::Multimodal(MultimodalEvent::TtsActivationState {
        operation_id: operation_id.to_string(),
        target_provider: target_provider.to_string(),
        previous_provider: previous_provider.map(str::to_string),
        phase: phase.to_string(),
        active_provider: active_provider.map(str::to_string),
        model_status: model_status.to_string(),
        switch_allowed,
        rollback_status: rollback_status.map(str::to_string),
        error_code: error_code.map(str::to_string),
        error_message: error_message.map(str::to_string),
    }));
}

#[cfg(test)]
mod tests {
    use super::{
        apply_tts_activation_to_latest_config, stop_previous_service_for_switch,
        wait_for_port_state,
    };
    use crate::infra::loader::config::RuntimeConfig;
    use crate::infra::supervisor::{
        ExternalProcessSupervisor, ExternalServiceManifest, RestartPolicy,
    };
    use crate::interface::bus::EventBus;
    use std::collections::HashMap;
    use std::net::TcpListener;
    use std::path::PathBuf;
    use std::time::Duration;

    #[test]
    fn tts_activation_changes_only_latest_voice_fields() {
        let mut latest = RuntimeConfig::default();
        latest.companion.proactive_companion = false;

        let updated = apply_tts_activation_to_latest_config(
            latest,
            "style-bert-vits2-jpextra",
            "Elaina",
            "ja",
        );

        assert!(!updated.companion.proactive_companion);
        assert_eq!(updated.tts_primary.provider, "style-bert-vits2-jpextra");
        assert_eq!(updated.tts_primary.model, "Elaina");
        assert_eq!(updated.companion.tts_speech_language, "ja");
    }

    #[tokio::test]
    async fn unmanaged_previous_listener_blocks_engine_switch() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let (event_bus, _events) = EventBus::new(8);
        let supervisor = ExternalProcessSupervisor::new(event_bus);
        supervisor
            .register(ExternalServiceManifest {
                id: "previous-engine".into(),
                kind: "tts".into(),
                label: "Previous engine".into(),
                command: "unused".into(),
                args: Vec::new(),
                cwd: PathBuf::from("."),
                env: HashMap::new(),
                health_check_url: None,
                expected_port: Some(port),
                restart: RestartPolicy::Never,
                log_path: None,
            })
            .unwrap();

        let error = stop_previous_service_for_switch(
            &supervisor,
            "previous-engine",
            port,
            Duration::from_millis(50),
        )
        .await
        .unwrap_err();
        assert!(error
            .to_string()
            .contains("not managed by this application"));
        assert!(listener.local_addr().is_ok());
        assert!(supervisor.status("previous-engine").unwrap().pid.is_none());
    }

    #[tokio::test]
    async fn previous_port_must_close_before_switch() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let error = wait_for_port_state(port, false, Duration::from_millis(25))
            .await
            .unwrap_err();
        assert!(error.to_string().contains("did not become offline"));

        drop(listener);
        wait_for_port_state(port, false, Duration::from_secs(1))
            .await
            .unwrap();
    }
}
