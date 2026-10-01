//! Dedicated diagnostic-process acceptance for real Stardust prompt requests.
//! The caller owns an isolated ELAINA_ROOT; no live settings or paid model is used.
use crate::domain::stardust::conversation::ConversationTurnContext;
use crate::infra::database::json_conversation::JsonConversationStore;
use crate::infra::loader::config::{
    load_runtime_config, save_runtime_config, ModelRoute, ProviderConfig, RuntimeConfig,
    StardustPromptPreset,
};
use crate::interface::bus::EventBus;
use crate::service::dialogue::turn_policy::DialogueTurnContext;
use crate::service::stardust::conversation::{ConversationService, ConversationSettings};
use crate::{AppError, Result};
use serde_json::{json, Value};
use std::sync::{atomic::AtomicBool, Arc, RwLock};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

fn require(condition: bool, message: &str) -> Result<()> {
    if condition {
        Ok(())
    } else {
        Err(AppError::Other(format!(
            "Stardust prompt fixture: {message}"
        )))
    }
}

pub async fn run(root: &std::path::Path) -> Result<Value> {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?;
    let (captured, mut requests) = tokio::sync::mpsc::unbounded_channel();
    let server = tokio::spawn(async move {
        for _ in 0..5 {
            let (mut socket, _) = listener.accept().await?;
            let mut bytes = Vec::new();
            let mut buffer = [0; 8192];
            let request = loop {
                let count = socket.read(&mut buffer).await?;
                require(count > 0, "provider request closed before body")?;
                bytes.extend_from_slice(&buffer[..count]);
                let Some(split) = bytes.windows(4).position(|v| v == b"\r\n\r\n") else {
                    continue;
                };
                let headers = String::from_utf8_lossy(&bytes[..split]).to_lowercase();
                let length = headers
                    .lines()
                    .find_map(|line| line.strip_prefix("content-length: "))
                    .ok_or_else(|| AppError::Other("Fixture request length missing".into()))?
                    .trim()
                    .parse::<usize>()
                    .map_err(|error| AppError::Other(error.to_string()))?;
                if bytes.len() >= split + 4 + length {
                    break serde_json::from_slice::<Value>(&bytes[split + 4..split + 4 + length])?;
                }
            };
            let beat = json!({"type":"beat","schemaId":"elaina.stardust.conversation-beat.v1","sequence":1,
                "narrationZh":"","speechZh":"继续旅行吧。","speech":"继续旅行吧。","speechLanguage":"zh",
                "emotion":"Normal","motion":"none","pauseAfterMs":0,"finalBeat":true});
            let event = json!({"choices":[{"delta":{"content":beat.to_string()}}]});
            let body = format!("data: {event}\n\ndata: [DONE]\n\n");
            socket.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).as_bytes()).await?;
            captured
                .send(request)
                .map_err(|error| AppError::Other(error.to_string()))?;
        }
        Ok::<(), AppError>(())
    });
    let mut config = RuntimeConfig::default();
    config.providers.clear();
    config.providers.insert(
        "prompt-fixture".into(),
        ProviderConfig {
            base_url: format!("http://{address}/v1"),
            api_key: "local-only".into(),
            timeout_seconds: 5,
            max_tokens: 1024,
            temperature: 0.0,
            api_type: Default::default(),
            model_parameters: Default::default(),
        },
    );
    config.reason_primary.model = "LUMOS_MODEL_UNCHANGED".into();
    config.stardust.model_primary = ModelRoute {
        provider: "prompt-fixture".into(),
        model: "stardust-prompt-model".into(),
        ..Default::default()
    };
    config.stardust.model_backup = None;
    config.stardust.voice_enabled = false;
    config.stardust.persona = "STARDUST_PERSONA".into();
    config.companion.tts_speech_language = "zh".into();
    config.stardust.prompt_presets.enabled = true;
    config.stardust.prompt_presets.prefer_character_prompts = true;
    config.stardust.prompt_presets.selected_preset_id = "creative".into();
    config
        .stardust
        .prompt_presets
        .presets
        .push(StardustPromptPreset {
            id: "creative".into(),
            name: "创作预设".into(),
            main_prompt: "PRESET_MAIN {{char}}".into(),
            post_history_instructions: "PRESET_POST {{user}}".into(),
        });
    save_runtime_config(&config)?;
    let restored_config = load_runtime_config(&root.join("Config"))?;
    require(
        restored_config.stardust.prompt_presets == config.stardust.prompt_presets,
        "settings restart lost preset content",
    )?;
    require(
        restored_config.reason_primary.model == "LUMOS_MODEL_UNCHANGED",
        "prompt save changed Lumos",
    )?;
    let settings = Arc::new(RwLock::new(ConversationSettings::from_runtime(
        &restored_config,
    )));
    let current = settings.clone();
    let store_path = root.join("prompt-conversations.json");
    let store = Arc::new(JsonConversationStore::open(&store_path)?);
    let service = ConversationService::new(
        Arc::new(move || current.read().unwrap().clone()),
        "LUMOS_PERSONA_EXCLUDED".into(),
        store.clone(),
    );
    let mut card_id = String::new();
    let mut assembly_hashes = Vec::new();
    for step in 0..5 {
        match step {
            1 => {
                let session = store.import_character_card("prompt-chapter", &json!({"spec":"chara_card_v2","spec_version":"2.0","data":{
                    "name":"旅人","description":"A fictional traveller.","system_prompt":"CARD_MAIN {{char}} {{original}}",
                    "post_history_instructions":"CARD_POST {{original}}","extensions":{"script":"SCRIPT_MUST_STAY_INERT"}}}))?;
                card_id = session.imported_cards[0].id.clone();
                store.review_character_card("prompt-chapter", &card_id, true)?;
            }
            2 => {
                let card = store.get_or_create("prompt-chapter")?.imported_cards[0].clone();
                require(
                    store
                        .review_character_card_prompts_checked(
                            "prompt-chapter",
                            &card_id,
                            true,
                            Some(true),
                            Some(("STALE_PREVIEW_MAIN", "STALE_PREVIEW_POST")),
                        )
                        .is_err(),
                    "stale preview was accepted",
                )?;
                require(
                    !store.get_or_create("prompt-chapter")?.imported_cards[0]
                        .prompt_instructions_reviewed,
                    "stale preview changed approval",
                )?;
                store.review_character_card_prompts_checked(
                    "prompt-chapter",
                    &card_id,
                    true,
                    Some(true),
                    Some((&card.system_prompt, &card.post_history_instructions)),
                )?;
            }
            3 => {
                config.stardust.prompt_presets.enabled = false;
            }
            4 => {
                config.stardust.prompt_presets.enabled = true;
                store.review_character_card_prompts(
                    "prompt-chapter",
                    &card_id,
                    true,
                    Some(false),
                )?;
            }
            _ => {}
        }
        save_runtime_config(&config)?;
        let restored = load_runtime_config(&root.join("Config"))?;
        *settings.write().unwrap() = ConversationSettings::from_runtime(&restored);
        let turn = format!("prompt-turn-{step}");
        let input = format!("CURRENT_INPUT_{step}");
        let bus = EventBus::new(32).0.with_dialogue_context(
            "engine.stardust.conversation",
            Some("ui.frontend".into()),
            Some(turn.clone()),
            Some(format!("prompt-command-{step}")),
            "prompt-chapter",
            "stardust",
        );
        service
            .reply_stream_owned(
                &input,
                "",
                "",
                "prompt-chapter",
                crate::interface::reply::TurnOrigin::Direct,
                bus,
                DialogueTurnContext {
                    conversation: Some(ConversationTurnContext {
                        session_id: "prompt-chapter".into(),
                        ..Default::default()
                    }),
                    ..DialogueTurnContext::direct()
                },
                Arc::new(AtomicBool::new(false)),
            )
            .await?;
        let request = tokio::time::timeout(std::time::Duration::from_secs(5), requests.recv())
            .await
            .map_err(|_| AppError::Other("Prompt fixture request capture timeout".into()))?
            .ok_or_else(|| AppError::Other("Prompt fixture request channel closed".into()))?;
        let messages = request["messages"]
            .as_array()
            .ok_or_else(|| AppError::Other("Provider messages missing".into()))?;
        let system = messages
            .first()
            .and_then(|message| message["content"].as_str())
            .unwrap_or("");
        let whole = request.to_string();
        require(
            request["model"] == "stardust-prompt-model" && request.get("tools").is_none(),
            "model/permission ownership changed",
        )?;
        require(
            !whole.contains("LUMOS_PERSONA_EXCLUDED") && !whole.contains("SCRIPT_MUST_STAY_INERT"),
            "foreign persona/script escaped isolation",
        )?;
        require(
            system.contains("newline-delimited JSON") && system.contains("不提供任何工具能力"),
            "fixed protocol missing",
        )?;
        require(
            messages.iter().any(|message| message["content"] == input),
            "current input lost",
        )?;
        if step == 3 {
            require(
                !whole.contains("PRESET_MAIN")
                    && !whole.contains("PRESET_POST")
                    && !whole.contains("CARD_MAIN")
                    && !whole.contains("CARD_POST"),
                "disabled prompts were sent",
            )?;
            require(
                messages
                    .last()
                    .is_some_and(|message| message["content"] == input),
                "disabled prompt left trailing instruction",
            )?;
        } else {
            let main_position = system.find("## Stardust 自定义主提示词");
            let reference_position = system.find("<<<BEGIN_ELAINA_STARDUST_REFERENCE>>>");
            require(
                matches!((main_position, reference_position), (Some(main), Some(reference)) if main < reference),
                "main prompt did not precede reference",
            )?;
            let post = messages
                .last()
                .and_then(|message| message["content"].as_str())
                .unwrap_or("");
            require(
                messages
                    .last()
                    .is_some_and(|message| message["role"] == "user")
                    && post.contains("PRESET_POST 用户"),
                "post-history instructions not last",
            )?;
            require(
                post.contains("NDJSON") && post.contains("工具"),
                "post-history output reminder missing",
            )?;
            if step == 2 {
                require(
                    system.contains("CARD_MAIN 旅人 PRESET_MAIN 旅人")
                        && post.contains("CARD_POST PRESET_POST 用户"),
                    "approved card macros/override not applied",
                )?;
            } else {
                require(
                    system.contains("PRESET_MAIN")
                        && !whole.contains("CARD_MAIN")
                        && !whole.contains("CARD_POST"),
                    "unapproved/revoked card prompts were sent",
                )?;
            }
        }
        let session = store.get_or_create("prompt-chapter")?;
        let trace = session
            .last_prompt_trace
            .ok_or_else(|| AppError::Other("Prompt assembly trace missing".into()))?;
        require(
            trace.total_token_estimate > 0 && !assembly_hashes.contains(&trace.assembly_hash),
            "request trace missing or reused",
        )?;
        assembly_hashes.push(trace.assembly_hash);
    }
    server
        .await
        .map_err(|error| AppError::Other(error.to_string()))??;
    let expected = serde_json::to_value(store.get_or_create("prompt-chapter")?)?;
    drop(service);
    drop(store);
    let reopened = JsonConversationStore::open(&store_path)?.get_or_create("prompt-chapter")?;
    require(
        serde_json::to_value(&reopened)? == expected,
        "restart changed prompt approvals/history",
    )?;
    Ok(
        json!({"actual_provider_requests":5,"preset_save_reopen":true,"main_before_reference":true,"post_history_after_current_input":true,
        "card_prompt_separate_approval":true,"stale_preview_rejected_atomically":true,"card_original_macro":true,"master_disable":true,"card_prompt_revocation":true,
        "extensions_inert":true,"immutable_output_and_no_tools":true,"lumos_isolated":true,"trace_includes_messages":true,"conversation_restart_equivalent":true}),
    )
}
