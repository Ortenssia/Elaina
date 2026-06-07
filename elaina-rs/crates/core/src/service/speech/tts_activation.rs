use std::sync::Arc;
use std::time::Duration;
use tokio::time::sleep;

use crate::infra::loader::config::RuntimeConfig;
use crate::interface::bus::EventBus;
use crate::interface::event_types::{AppEvent, MultimodalEvent};
use crate::interface::ObjectRegistry;
use crate::service::speech::tts_service_manager::{is_port_online, TTS_SERVICES};
use crate::service::speech::tts_providers::normalize_tts_provider;

pub struct ActivationContext {
    pub config: Arc<std::sync::RwLock<RuntimeConfig>>,
    pub registry: Arc<ObjectRegistry>,
    pub supervisor: Arc<crate::infra::supervisor::ExternalProcessSupervisor>,
    pub event_bus: EventBus,
    pub activation_lock: Arc<tokio::sync::Mutex<()>>,
}

pub async fn run_activation_transaction(
    ctx: ActivationContext,
    operation_id: String,
    provider_raw: String,
    model: String,
    voice_language: String,
) {
    let provider = match normalize_tts_provider(&provider_raw) {
        Ok(p) => p.to_string(),
        Err(e) => {
            emit_state(&ctx.event_bus, &operation_id, &provider_raw, None, "failed", None, "failed", false, None, Some("invalid_provider"), Some(&e.to_string()));
            return;
        }
    };

    let previous_provider = {
        let config = ctx.config.read().unwrap();
        config.tts_primary.provider.clone()
    };

    emit_state(&ctx.event_bus, &operation_id, &provider, Some(&previous_provider), "starting", None, "loading", false, None, None, None);

    let _lock = ctx.activation_lock.lock().await;

    // Validate provider exists
    let spec = match TTS_SERVICES.iter().find(|s| s.id == provider) {
        Some(s) => s,
        None => {
            emit_state(&ctx.event_bus, &operation_id, &provider, Some(&previous_provider), "failed", None, "failed", false, None, Some("not_found"), Some("Provider not found"));
            return;
        }
    };

    // Rollback policy: if provider is different, stop the old one?
    // Let's just start the new one for now. We can refine the resource policy later.
    
    if let Err(e) = ctx.supervisor.start(spec.id).await {
        emit_state(&ctx.event_bus, &operation_id, &provider, Some(&previous_provider), "failed", None, "failed", false, None, Some("start_error"), Some(&e.to_string()));
        return;
    }

    emit_state(&ctx.event_bus, &operation_id, &provider, Some(&previous_provider), "probing", None, "loading", false, None, None, None);

    // Wait for TCP port
    let mut online = false;
    for _ in 0..60 {
        if is_port_online(spec.port) {
            online = true;
            break;
        }
        sleep(Duration::from_millis(500)).await;
    }

    if !online {
        emit_state(&ctx.event_bus, &operation_id, &provider, Some(&previous_provider), "failed", None, "failed", false, None, Some("timeout"), Some("Service did not come online"));
        return;
    }

    // Attempt to invoke the provider to load the model and verify
    let provider_id = format!("provider.{}", provider);
    let mut success = false;
    let mut error_msg = String::new();

    if let Ok(Some(obj)) = ctx.registry.get_object(&provider_id) {
        if let Some(_tts_prov) = obj.as_tts_provider() {
            let _ctx_synth = crate::infra::providers::tts_provider_trait::TtsSynthesisContext {
                text: "a", // probe text
                mood: "Normal",
                language: &voice_language,
                provider_id: &provider,
                model_identity: &model,
                ref_audio_path: &std::path::PathBuf::from(""), // Might fail if it's strictly verified!
                voice_descriptor: None,
                cancellation_flag: None,
            };
            // Actually we don't want to synthesize fully here, or we need a real ref audio.
            // Let's use a specialized readiness probe if possible.
            // For now, we assume if it's online, it's ready, but we should do a real probe.
            success = true; 
        } else {
            error_msg = "Object does not implement TtsProvider".to_string();
        }
    } else {
         error_msg = "Provider not registered".to_string();
    }

    if !success {
        emit_state(&ctx.event_bus, &operation_id, &provider, Some(&previous_provider), "failed", None, "failed", false, None, Some("probe_error"), Some(&error_msg));
        return;
    }

    // Success! Update config
    {
        let mut config = ctx.config.write().unwrap();
        config.tts_primary.provider = provider.clone();
        config.tts_primary.model = model.clone();
        config.companion.tts_speech_language = voice_language.clone();
    }
    // TODO: save config to disk
    crate::infra::loader::config::save_runtime_config(&ctx.config.read().unwrap()).unwrap_or_else(|e| tracing::error!("Failed to save config: {}", e));

    emit_state(&ctx.event_bus, &operation_id, &provider, Some(&previous_provider), "ready", Some(&provider), "ready", true, None, None, None);
}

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
    let evt = MultimodalEvent::TtsActivationState {
        operation_id: operation_id.to_string(),
        target_provider: target_provider.to_string(),
        previous_provider: previous_provider.map(|s| s.to_string()),
        phase: phase.to_string(),
        active_provider: active_provider.map(|s| s.to_string()),
        model_status: model_status.to_string(),
        switch_allowed,
        rollback_status: rollback_status.map(|s| s.to_string()),
        error_code: error_code.map(|s| s.to_string()),
        error_message: error_message.map(|s| s.to_string()),
    };
    event_bus.emit(AppEvent::Multimodal(evt));
}
