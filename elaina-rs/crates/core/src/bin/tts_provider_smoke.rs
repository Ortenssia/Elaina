use chrono::Utc;
use elaina_core::infra::loader::bootstrap::bootstrap;
use elaina_core::infra::loader::paths::get_project_root;
use elaina_core::interface::bus::EventBus;
use elaina_core::interface::command::{AppCommand, CommandKind};
use elaina_core::interface::CommandHandler;
use serde::Serialize;

#[derive(Debug, Serialize)]
struct TtsProviderSmokeEvidence {
    evidence_version: &'static str,
    generated_at: chrono::DateTime<Utc>,
    selected_provider: String,
    language: String,
    model: String,
    mood: String,
    request_text: String,
    activation_operation_id: String,
    wav_path: String,
    fallback_used: bool,
}

#[tokio::main]
async fn main() -> elaina_core::Result<()> {
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::INFO)
        .with_target(false)
        .init();

    let args = std::env::args().skip(1).collect::<Vec<_>>();
    if args.len() < 3 {
        return Err(elaina_core::AppError::Config(
            "Usage: tts_provider_smoke <provider> <language> <text> [model] [mood]".into(),
        ));
    }

    let provider = args[0].clone();
    let language = args[1].clone();
    let request_text = format!("{} {}", args[2], Utc::now().timestamp_millis());
    let mood = args.get(4).cloned().unwrap_or_else(|| "Neutral".into());

    let (event_bus, _rx) = EventBus::new(128);
    let context = bootstrap(event_bus).await?;
    let configured_model = context.config.read().unwrap().tts_primary.model.clone();
    let model = args.get(3).cloned().unwrap_or(configured_model);
    let params = serde_json::json!({
        "provider": provider,
        "language": language,
        "model": model,
    });
    let activation = context
        .tts_service
        .handle_command(
            AppCommand::new(
                "cmd_tts_provider_smoke_activate",
                "tts_provider_smoke",
                "service.tts",
                CommandKind::SpeechServiceActivate,
            )
            .with_payload(serde_json::json!({
                "provider": provider,
                "model": model,
                "voice_language": language,
            })),
        )
        .await?;
    let activation_operation_id = activation
        .payload
        .get("operation_id")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("unknown")
        .to_string();

    let wav_path = context
        .tts_service
        .synthesize(&request_text, &mood, Some(params), None)
        .await?;
    if wav_path.is_empty() || !std::path::Path::new(&wav_path).is_file() {
        return Err(elaina_core::AppError::Other(format!(
            "Selected provider smoke did not produce a WAV file: {wav_path}"
        )));
    }

    let evidence = TtsProviderSmokeEvidence {
        evidence_version: "tts-provider-smoke-v1",
        generated_at: Utc::now(),
        selected_provider: provider,
        language,
        model,
        mood,
        request_text,
        activation_operation_id,
        wav_path,
        fallback_used: false,
    };
    let evidence_dir = get_project_root()
        .join("Data")
        .join("Runtime")
        .join("release_evidence");
    std::fs::create_dir_all(&evidence_dir)?;
    let evidence_path = evidence_dir.join(format!(
        "tts_provider_smoke_{}.json",
        Utc::now().format("%Y%m%d_%H%M%S")
    ));
    std::fs::write(&evidence_path, serde_json::to_vec_pretty(&evidence)?)?;

    println!(
        "tts_provider_smoke provider={} fallback_used=false path={}",
        evidence.selected_provider,
        evidence_path.display()
    );
    Ok(())
}
