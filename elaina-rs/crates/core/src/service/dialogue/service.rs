use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Weak};

use futures::future::BoxFuture;
use futures::StreamExt;

use crate::engine::expression_resolver::ExpressionResolver;
use crate::infra::database::models::LoreEntry;
use crate::infra::loader::config::{load_runtime_config, RuntimeConfig};
use crate::infra::loader::paths::get_config_dir;
use crate::infra::providers::openai_compat_client::OpenAiCompatClient;
use crate::interface::bus::EventBus;
use crate::interface::character::CharacterObject;
use crate::interface::event_types::{AppEvent, DialogueEvent as BusDialogueEvent};
use crate::interface::registry::ObjectRegistry;
use crate::interface::{AppObject, ObjectMetadata, ObjectType, SemanticEvent};
use crate::runtime::agent_profile::{AgentProfile, AgentProfileStore, JsonAgentProfileStore};
use crate::runtime::AppRuntime;
use crate::service::dialogue::bilingual_parser::{BilingualReply, BilingualStreamParser};
use crate::service::dialogue::coding_intent::{detect_coding_intent, CodingSessionPlan};
use crate::service::dialogue::prompt_builder::build_dialogue_prompt;
use crate::service::dialogue::stream_runner::stream_agent_chat_with_route;
use crate::service::memory::MemoryService;
use crate::Result;

pub struct DialogueService {
    metadata: ObjectMetadata,
    config: RuntimeConfig,
    system_prompt: String,
    memory_service: Arc<MemoryService>,
    clients: HashMap<String, OpenAiCompatClient>,
    /// Cancellation flag for in-progress streaming dialogue.
    /// Set to `true` when the user interrupts; checked at yield points
    /// in streaming loops to terminate the operation early.
    cancel_flag: Arc<AtomicBool>,
    /// Optional capability registry for the tool adapter.
    /// When set with an agent profile store and runtime, tool schemas are
    /// derived from registered capabilities and every tool call is dispatched
    /// through AppRuntime for admission and audit.
    registry: Option<Arc<ObjectRegistry>>,
    /// Optional agent profile store for capability governance.
    agent_profile_store: Option<Arc<JsonAgentProfileStore>>,
    /// Weak reference to AppRuntime for tool-call dispatch.
    /// Uses Weak to avoid a reference cycle: AppRuntime.registry stores
    /// capabilities, not DialogueService, but we avoid being defensive.
    runtime: Option<Weak<AppRuntime>>,
}

impl DialogueService {
    pub fn new(
        config: RuntimeConfig,
        system_prompt: String,
        memory_service: Arc<MemoryService>,
        clients: HashMap<String, OpenAiCompatClient>,
    ) -> Self {
        Self {
            metadata: ObjectMetadata::new(
                "service.dialogue",
                ObjectType::Service,
                "Dialogue Service",
            ),
            config,
            system_prompt,
            memory_service,
            clients,
            cancel_flag: Arc::new(AtomicBool::new(false)),
            registry: None,
            agent_profile_store: None,
            runtime: None,
        }
    }

    /// Attach capability governance to this dialogue service.
    /// After calling this, tool schemas are derived from registered capabilities,
    /// filtered by the agent profile's allow-list, and dispatched through
    /// `AppRuntime::dispatch()` for security audit.
    pub fn with_capability_governance(
        mut self,
        registry: Arc<ObjectRegistry>,
        agent_profile_store: Arc<JsonAgentProfileStore>,
        runtime: Arc<AppRuntime>,
    ) -> Self {
        self.registry = Some(registry);
        self.agent_profile_store = Some(agent_profile_store);
        self.runtime = Some(Arc::downgrade(&runtime));
        self
    }

    /// Signal the current streaming operation to stop as soon as possible.
    /// Safe to call from any thread; the flag is checked at the next yield point.
    pub fn cancel_current_stream(&self) {
        self.cancel_flag.store(true, Ordering::SeqCst);
    }

    /// Reset the cancellation flag before starting a new streaming operation.
    fn reset_cancel_flag(&self) {
        self.cancel_flag.store(false, Ordering::SeqCst);
    }

    /// Check whether cancellation has been requested.
    fn is_cancelled(&self) -> bool {
        self.cancel_flag.load(Ordering::Relaxed)
    }

    fn current_config(&self) -> RuntimeConfig {
        load_runtime_config(&get_config_dir()).unwrap_or_else(|error| {
            tracing::warn!(
                "DialogueService failed to reload runtime config for dialogue turn: {error}"
            );
            self.config.clone()
        })
    }

    // ── Non-streaming bilingual reply ──────────────────────────

    pub async fn reply_bilingual(
        &self,
        user_prompt: &str,
        vision_context: &str,
        audio_context: &str,
    ) -> Result<BilingualReply> {
        let config = self.current_config();
        let mem_ctx = self.memory_service.get_memory_context(user_prompt).await?;
        let prompt = build_dialogue_prompt(
            &config,
            &self.system_prompt,
            &mem_ctx,
            user_prompt,
            vision_context,
            audio_context,
        );

        let client = self
            .clients
            .get(&config.reason_primary.provider)
            .ok_or_else(|| crate::AppError::NotFound("Primary client not found".into()))?;

        let raw = client
            .chat(
                &config.reason_primary.model,
                &prompt.system_prompt,
                &prompt.user_payload,
            )
            .await?;

        let mut reply = crate::service::dialogue::bilingual_parser::parse_bilingual(
            &raw,
            &config.companion.tts_speech_language,
        );
        if !prompt.mood.is_empty() && reply.mood == "Normal" {
            reply.mood = prompt.mood;
        }

        // Run post-processing pipeline
        let pipeline = crate::service::dialogue::reply_pipeline::ReplyPipeline::new();
        let _ = pipeline.process(&mut reply);

        // Async memory consolidation
        self.memory_service.consolidate_async(
            user_prompt.to_string(),
            reply.ja_text.clone(),
            reply.zh_text.clone(),
        );

        Ok(reply)
    }

    // ── Streaming bilingual reply ──────────────────────────────

    pub async fn reply_bilingual_stream(
        &self,
        user_prompt: &str,
        vision_context: &str,
        audio_context: &str,
        event_bus: EventBus,
    ) -> Result<()> {
        let mut config = self.current_config();

        // ── Per-turn language override (D-2) ──
        // Detect commands like "说中文", "speak English", etc. and
        // temporarily override tts_speech_language for this turn only.
        // The next turn reloads config from disk, automatically reverting.
        if let Some(override_lang) = detect_language_override(user_prompt) {
            if config.companion.tts_speech_language != override_lang {
                tracing::info!(
                    "Language override detected in user prompt: '{}' → tts_speech_language={} (was {})",
                    user_prompt,
                    override_lang,
                    config.companion.tts_speech_language
                );
                config.companion.tts_speech_language = override_lang.to_string();
            }
        }

        // Reset cancellation flag for this new operation
        self.reset_cancel_flag();

        // Check for fast reply
        let fast_path =
            crate::infra::loader::paths::get_project_root().join("Config/fast_replies.yaml");
        if fast_path.exists() {
            let fast_mgr = crate::service::dialogue::fast_reply::FastReplyManager::load(&fast_path);
            if let Some((zh, ja, _audio)) = fast_mgr.get_fast_reply(user_prompt) {
                event_bus.emit(AppEvent::Dialogue(BusDialogueEvent::ActionChanged {
                    action: "none".to_string(),
                }));
                event_bus.emit(AppEvent::Dialogue(BusDialogueEvent::ZhToken {
                    text: zh.clone(),
                }));
                event_bus.emit(AppEvent::Dialogue(BusDialogueEvent::JaSentence {
                    text: ja.clone(),
                }));
                event_bus.emit(AppEvent::Dialogue(BusDialogueEvent::StreamFinished));
                self.memory_service.consolidate_async(
                    user_prompt.to_string(),
                    ja.clone(),
                    zh.clone(),
                );
                let mut reply = crate::service::dialogue::reply_pipeline::ParsedReply {
                    display_zh: zh.clone(),
                    display_ja: ja.clone(),
                    display_en: "".to_string(),
                    voice_text: match config.companion.tts_speech_language.as_str() {
                        "zh" => zh.clone(),
                        _ => ja.clone(),
                    },
                    voice_language: config.companion.tts_speech_language.clone(),
                    mood: "Normal".to_string(),
                    action_labels: Vec::new(),
                    raw: format!("ZH: {}\nJA: {}", zh, ja),
                    metadata: std::collections::HashMap::new(),
                    ja_text: ja.clone(),
                    zh_text: zh.clone(),
                    action_text: "none".to_string(),
                };
                let pipeline = crate::service::dialogue::reply_pipeline::ReplyPipeline::new();
                let _ = pipeline.process(&mut reply);
                let defer_voice =
                    validate_and_rewrite_voice_text(&config, &self.clients, &event_bus, &mut reply);
                emit_semantic_events(&event_bus, &mut reply, &[], None, 0.0, defer_voice);
                return Ok(());
            }
        }

        // Check for deterministic system volume intent
        if let Some(intent) = parse_volume_intent(user_prompt) {
            let current_vol = crate::service::agent::tools::get_system_volume().unwrap_or(30);
            let target_vol = match intent {
                VolumeIntent::Set(val) => val,
                VolumeIntent::Adjust(delta) => (current_vol + delta).clamp(0, 100),
                VolumeIntent::Mute => 0,
                VolumeIntent::Unmute => {
                    if current_vol == 0 {
                        20
                    } else {
                        current_vol
                    }
                }
            };

            let registry = self.registry.clone();
            let runtime = self.runtime.clone();
            let profile = self
                .agent_profile_store
                .as_ref()
                .and_then(|store| store.active().ok().flatten())
                .unwrap_or_else(|| AgentProfile {
                    id: "agent.elaina.default".into(),
                    label: "默认 Elaina Agent".into(),
                    principal: "agent.elaina.default".into(),
                    model_route: "reason_primary".into(),
                    allowed_capabilities: vec![
                        "capability.world_book_search".into(),
                        "capability.speech_synthesis".into(),
                    ],
                    default_enabled: true,
                    created_at: String::new(),
                    updated_at: String::new(),
                });

            let parsed_args = serde_json::json!({ "volume_percent": target_vol });
            let execution_result = dispatch_dialogue_tool_call(
                registry,
                runtime,
                Some(profile),
                "set_system_volume".to_string(),
                parsed_args,
            )
            .await;

            tracing::info!(
                "Deterministic volume routing executed: target_vol={}, result={}",
                target_vol,
                execution_result
            );

            let (zh, ja) = match intent {
                VolumeIntent::Mute => (
                    "我已经将电脑静音了。".to_string(),
                    "システム音量をミュートにしました。".to_string(),
                ),
                VolumeIntent::Unmute => (
                    format!("恢复音量啦！我已经恢复了系统音量至 {}%。", target_vol),
                    format!(
                        "音量を元に戻しました！システム音量を {}% に復元しました。",
                        target_vol
                    ),
                ),
                _ => (
                    format!("好哦，我已经把系统音量调整到了 {}%。", target_vol),
                    format!("はーい、システム音量を {}% に調整しました。", target_vol),
                ),
            };

            event_bus.emit(AppEvent::Dialogue(BusDialogueEvent::ActionChanged {
                action: "none".to_string(),
            }));
            event_bus.emit(AppEvent::Dialogue(BusDialogueEvent::ZhToken {
                text: zh.clone(),
            }));
            event_bus.emit(AppEvent::Dialogue(BusDialogueEvent::JaSentence {
                text: ja.clone(),
            }));
            event_bus.emit(AppEvent::Dialogue(BusDialogueEvent::StreamFinished));

            self.memory_service
                .consolidate_async(user_prompt.to_string(), ja.clone(), zh.clone());

            let mut reply = crate::service::dialogue::reply_pipeline::ParsedReply {
                display_zh: zh.clone(),
                display_ja: ja.clone(),
                display_en: "".to_string(),
                voice_text: match config.companion.tts_speech_language.as_str() {
                    "zh" => zh.clone(),
                    _ => ja.clone(),
                },
                voice_language: config.companion.tts_speech_language.clone(),
                mood: "Normal".to_string(),
                action_labels: Vec::new(),
                raw: format!("ZH: {}\nJA: {}", zh, ja),
                metadata: std::collections::HashMap::new(),
                ja_text: ja.clone(),
                zh_text: zh.clone(),
                action_text: "none".to_string(),
            };
            let pipeline = crate::service::dialogue::reply_pipeline::ReplyPipeline::new();
            let _ = pipeline.process(&mut reply);
            let defer_voice =
                validate_and_rewrite_voice_text(&config, &self.clients, &event_bus, &mut reply);
            emit_semantic_events(&event_bus, &mut reply, &[], None, 0.0, defer_voice);

            return Ok(());
        }

        // Keywords indicating the user might want to run agent tools
        let tool_keywords = vec![
            "音量",
            "声音",
            "静音",
            "调大",
            "调小",
            "吵",
            "换衣服",
            "换皮肤",
            "换立绘",
            "换装扮",
            "换常服",
            "换外套",
            "皮肤",
            "立绘",
            "装扮",
            "常服",
            "常装",
            "服饰",
            "外套",
            "任务",
            "待办",
            "todo",
            "TODO",
            "清单",
            "写作业",
            "跑步",
            "搜索",
            "上网",
            "联网",
            "查一下",
            "查找",
            "网络",
            "网页",
            "网站",
            "新闻",
            "最新",
            "当前",
            "今天",
            "现在",
            "资料",
            "来源",
            "链接",
            "价格",
            "天气",
        ];

        // Resolve active profile's model_route for both tool-call and normal
        // streaming paths (Step 7 follow-up: stream_runner model_route support).
        let active_model_route: Option<String> = self
            .agent_profile_store
            .as_ref()
            .and_then(|store| store.active().ok().flatten())
            .map(|p| p.model_route);

        // Slice E: Check for coding-agent intent before tool intent.
        // High-confidence coding requests create a visible pre-start plan first.
        // The local coding tool is spawned only after the user approves the
        // planned session through capability.coding_agent_approve_step.
        let coding_detection = detect_coding_intent(user_prompt);
        if coding_detection.is_coding_intent && coding_detection.confidence == "high" {
            let workspace_root = crate::infra::loader::paths::get_project_root()
                .to_string_lossy()
                .to_string();
            let plan = CodingSessionPlan::from_detection(&coding_detection, &workspace_root);
            let preferred = &plan.adapter;
            let goal = &plan.goal;
            let session_id = format!("cp_{}", chrono::Utc::now().format("%Y%m%d_%H%M%S"));
            let correlation_id = event_bus.correlation_id();
            let card_json = plan
                .card
                .as_ref()
                .map(|c| serde_json::to_value(c).unwrap_or_default());
            let approval = crate::service::coding_agent::store::create_planned_start_session(
                &session_id,
                preferred,
                goal,
                &workspace_root,
                correlation_id.as_deref(),
                user_prompt,
                card_json,
            )?;

            let plan_payload = serde_json::json!({
                "schema_id": "elaina.coding_agent.pre_start_plan",
                "schema_version": "0.1",
                "event": "coding_agent_plan_pending",
                "session_id": session_id,
                "plan": plan,
                "pending_approval": approval,
            });
            event_bus.emit_object(
                crate::interface::ObjectEvent::new(
                    crate::interface::new_protocol_id("evt_ca_plan"),
                    "engine.dialogue",
                    crate::interface::EventKind::StateChanged,
                )
                .with_target("ui.frontend")
                .with_status(crate::interface::OperationStatus::Accepted)
                .with_payload(plan_payload),
            );

            let zh = format!(
                "我已经准备好让 {} 处理这个任务：「{}」。我还没有启动它；请在 OS 控制台确认计划后再开始。",
                preferred, goal
            );
            let ja = format!(
                "{} で「{}」を実行する計画を用意しました。まだ開始していません。OS Console で承認してください。",
                preferred, goal
            );
            event_bus.emit(AppEvent::Dialogue(BusDialogueEvent::ZhToken {
                text: zh.clone(),
            }));
            event_bus.emit(AppEvent::Dialogue(BusDialogueEvent::JaSentence {
                text: ja.clone(),
            }));
            event_bus.emit(AppEvent::Dialogue(BusDialogueEvent::StreamFinished));
            self.memory_service
                .consolidate_async(user_prompt.to_string(), zh, ja);
            return Ok(());
        }

        let prompt_lower = user_prompt.to_lowercase();
        let has_tool_intent = tool_keywords.iter().any(|kw| prompt_lower.contains(kw));

        if has_tool_intent {
            let mut final_audio_context = audio_context.to_string();

            // Check for web search intent
            let search_keywords = vec![
                "搜索",
                "上网",
                "联网",
                "查一下",
                "查找",
                "网络",
                "网页",
                "网站",
                "新闻",
                "最新",
                "当前",
                "今天",
                "现在",
                "资料",
                "来源",
                "链接",
                "价格",
                "天气",
                "search",
                "web",
                "internet",
                "latest",
                "news",
            ];
            let has_search_intent = search_keywords.iter().any(|kw| prompt_lower.contains(kw));
            if has_search_intent {
                let search_result = crate::service::agent::tools::web_search(user_prompt).await;
                if !search_result.starts_with("Error") && !search_result.is_empty() {
                    final_audio_context = format!(
                        "{}\n\n[网络搜索结果]\n{}",
                        final_audio_context, search_result
                    )
                    .trim()
                    .to_string();
                }
            }

            let mem_ctx = self.memory_service.get_memory_context(user_prompt).await?;
            let prompt = build_dialogue_prompt(
                &config,
                &self.system_prompt,
                &mem_ctx,
                user_prompt,
                vision_context,
                &final_audio_context,
            );

            // Build the LLM-facing tool list only from governed capabilities.
            // Fail closed: if governance is absent or descriptor conversion fails,
            // no tools are exposed for this turn.
            let mut tools: Vec<serde_json::Value> = Vec::new();
            let mut tool_profile: Option<AgentProfile> = None;

            if let (Some(registry), Some(profile_store)) =
                (&self.registry, &self.agent_profile_store)
            {
                let profile = profile_store
                    .active()
                    .unwrap_or_default()
                    .unwrap_or_else(|| AgentProfile {
                        id: "agent.elaina.default".into(),
                        label: "默认 Elaina Agent".into(),
                        principal: "agent.elaina.default".into(),
                        model_route: "reason_primary".into(),
                        allowed_capabilities: vec![
                            "capability.world_book_search".into(),
                            "capability.write_world_artifact".into(),
                            "capability.list_world_artifacts".into(),
                            "capability.read_world_artifact".into(),
                            "capability.search_world_artifacts".into(),
                            "capability.manage_todos".into(),
                            "capability.web_search".into(),
                            "capability.read_web_page".into(),
                            "capability.extract_web_links".into(),
                            "capability.clip_web_page_to_world".into(),
                            "capability.open_elaina_browser".into(),
                            "capability.close_elaina_browser".into(),
                            "capability.clear_browser_page_cache".into(),
                            "capability.read_file".into(),
                            "capability.set_system_volume".into(),
                            "capability.change_avatar_skin".into(),
                            "capability.speech_synthesis".into(),
                        ],
                        default_enabled: true,
                        created_at: String::new(),
                        updated_at: String::new(),
                    });
                match crate::service::agent::tool_adapter::build_agent_tools(registry, &profile) {
                    Ok(t) => {
                        tools = t;
                        tool_profile = Some(profile);
                    }
                    Err(e) => {
                        tracing::warn!(
                            "Failed to build agent tools from registry (governance fail-closed): {e}"
                        );
                        // tools stays empty — fail closed
                    }
                }
            } else {
                tracing::debug!(
                    "Dialogue capability governance is not attached; no tools exposed for this turn"
                );
            }

            let mut messages = prompt.messages.clone();

            let registry_ref = self.registry.clone();
            let runtime_ref = self.runtime.clone();
            // Capture the active profile for execution-time validation. If this
            // is missing, execution fails instead of bypassing runtime policy.
            let captured_profile = tool_profile.clone();
            let tool_schemas = if tools.is_empty() {
                None
            } else {
                Some(tools.as_slice())
            };

            let response_msg =
                crate::service::dialogue::chat_runner::run_agent_chat_with_tools_and_route(
                    &config,
                    &self.clients,
                    &prompt.system_prompt,
                    &mut messages,
                    tool_schemas,
                    &move |name, args| {
                        let reg = registry_ref.clone();
                        let rt = runtime_ref.clone();
                        let profile = captured_profile.clone();
                        let n = name.to_string();
                        let a = args.to_string();
                        Box::pin(async move {
                            let parsed_args: serde_json::Value =
                                serde_json::from_str(&a).unwrap_or(serde_json::Value::Null);

                            dispatch_dialogue_tool_call(reg, rt, profile, n, parsed_args).await
                        }) as BoxFuture<'static, String>
                    },
                    active_model_route.as_deref(),
                )
                .await?;

            let content = response_msg["content"].as_str().unwrap_or("");
            let mut reply = crate::service::dialogue::bilingual_parser::parse_bilingual(
                content,
                &config.companion.tts_speech_language,
            );
            if !prompt.mood.is_empty() && reply.mood == "Normal" {
                reply.mood = prompt.mood;
            }
            let pipeline = crate::service::dialogue::reply_pipeline::ReplyPipeline::new();
            let _ = pipeline.process(&mut reply);

            let defer_voice =
                validate_and_rewrite_voice_text(&config, &self.clients, &event_bus, &mut reply);

            event_bus.emit(AppEvent::Dialogue(BusDialogueEvent::MoodChanged {
                mood: reply.mood.clone(),
                intimacy: 0.0,
            }));
            if reply.action_text != "none" {
                event_bus.emit(AppEvent::Dialogue(BusDialogueEvent::ActionChanged {
                    action: reply.action_text.clone(),
                }));
            }

            let zh_chars: Vec<char> = reply.zh_text.chars().collect();
            for chunk in zh_chars.chunks(2) {
                if self.is_cancelled() {
                    event_bus.emit(AppEvent::Dialogue(BusDialogueEvent::Error {
                        text: "cancelled".into(),
                    }));
                    event_bus.emit(AppEvent::Dialogue(BusDialogueEvent::StreamFinished));
                    return Ok(());
                }
                let chunk_str: String = chunk.iter().collect();
                event_bus.emit(AppEvent::Dialogue(BusDialogueEvent::ZhToken {
                    text: chunk_str,
                }));
                tokio::time::sleep(std::time::Duration::from_millis(60)).await;
            }
            event_bus.emit(AppEvent::Dialogue(BusDialogueEvent::JaSentence {
                text: reply.ja_text.clone(),
            }));
            event_bus.emit(AppEvent::Dialogue(BusDialogueEvent::StreamFinished));
            emit_semantic_events(
                &event_bus,
                &mut reply,
                &mem_ctx.lore_entries,
                None,
                0.0,
                defer_voice,
            );

            self.memory_service.consolidate_async(
                user_prompt.to_string(),
                reply.ja_text,
                reply.zh_text,
            );
            return Ok(());
        }

        let mem_ctx = self.memory_service.get_memory_context(user_prompt).await?;
        let prompt = build_dialogue_prompt(
            &config,
            &self.system_prompt,
            &mem_ctx,
            user_prompt,
            vision_context,
            audio_context,
        );

        let mut stream = stream_agent_chat_with_route(
            &config,
            &self.clients,
            &prompt.system_prompt,
            &prompt.messages,
            active_model_route.as_deref(),
        )
        .await?;

        let mut parser = BilingualStreamParser::new();
        let mut ja_accum = String::new();
        let mut zh_accum = String::new();

        while let Some(chunk) = stream.next().await {
            if self.is_cancelled() {
                break;
            }
            match chunk {
                Ok(text) => {
                    let events = parser.add_chunk(&text);
                    for (etype, etext) in events {
                        match etype.as_str() {
                            "mood" => {
                                event_bus.emit(AppEvent::Dialogue(BusDialogueEvent::MoodChanged {
                                    mood: etext.clone(),
                                    intimacy: 0.0,
                                }));
                            }
                            "action" => {
                                event_bus.emit(AppEvent::Dialogue(
                                    BusDialogueEvent::ActionChanged {
                                        action: etext.clone(),
                                    },
                                ));
                            }
                            "zh_token" => {
                                zh_accum.push_str(&etext);
                                event_bus.emit(AppEvent::Dialogue(BusDialogueEvent::ZhToken {
                                    text: etext,
                                }));
                            }
                            "ja_sentence" => {
                                ja_accum.push_str(&etext);
                                event_bus.emit(AppEvent::Dialogue(BusDialogueEvent::JaSentence {
                                    text: etext,
                                }));
                            }
                            _ => {}
                        }
                    }
                }
                Err(_) => break,
            }
        }

        // Finalize: reapply scene-pipeline parse_bilingual on the raw buffer
        // to catch empty-/punctuation-only JA that the streaming parser may have
        // accepted from partial Region data.
        let final_events = parser.finalize();
        for (etype, etext) in final_events {
            match etype.as_str() {
                "action" => {
                    event_bus.emit(AppEvent::Dialogue(BusDialogueEvent::ActionChanged {
                        action: etext,
                    }));
                }
                "zh_token" => {
                    zh_accum.push_str(&etext);
                    event_bus.emit(AppEvent::Dialogue(BusDialogueEvent::ZhToken {
                        text: etext,
                    }));
                }
                _ => {}
            }
        }

        let parsed = crate::service::dialogue::bilingual_parser::parse_bilingual(
            &parser.buffer(),
            &config.companion.tts_speech_language,
        );
        let had_streaming_ja = !ja_accum.trim().is_empty();
        let had_streaming_zh = !zh_accum.trim().is_empty();
        let final_ja = select_final_stream_voice_text(&ja_accum, &parsed.ja_text);
        let final_zh = select_more_complete_final_text(&zh_accum, &parsed.zh_text);

        if final_ja != ja_accum.trim() {
            tracing::info!(
                "Final dialogue parse completed JA voice text: streaming_chars={}, final_chars={}",
                compact_text_len(&ja_accum),
                compact_text_len(&final_ja)
            );
        }
        if !had_streaming_ja && !final_ja.is_empty() {
            event_bus.emit(AppEvent::Dialogue(BusDialogueEvent::JaSentence {
                text: final_ja.clone(),
            }));
        }
        if !had_streaming_zh && !final_zh.is_empty() {
            event_bus.emit(AppEvent::Dialogue(BusDialogueEvent::ZhToken {
                text: final_zh.clone(),
            }));
        }
        ja_accum = final_ja;
        zh_accum = final_zh;

        event_bus.emit(AppEvent::Dialogue(BusDialogueEvent::StreamFinished));

        let mut final_reply = crate::service::dialogue::reply_pipeline::ParsedReply {
            display_zh: zh_accum.clone(),
            display_ja: ja_accum.clone(),
            display_en: parsed.display_en.clone(),
            voice_text: match config.companion.tts_speech_language.as_str() {
                "zh" => zh_accum.clone(),
                "en" => parsed.display_en.clone(),
                _ => ja_accum.clone(),
            },
            voice_language: config.companion.tts_speech_language.clone(),
            mood: parsed.mood,
            action_labels: parsed.action_labels,
            raw: parser.buffer().clone(),
            metadata: std::collections::HashMap::new(),
            ja_text: ja_accum.clone(),
            zh_text: zh_accum.clone(),
            action_text: parsed.action_text,
        };

        tracing::info!(
            "Voice text before pipeline: lang={}, len={}, preview={:?}",
            final_reply.voice_language,
            final_reply.voice_text.chars().count(),
            final_reply.voice_text.chars().take(40).collect::<String>()
        );

        let pipeline = crate::service::dialogue::reply_pipeline::ReplyPipeline::new();
        let _ = pipeline.process(&mut final_reply);

        tracing::info!(
            "Voice text after pipeline: lang={}, len={}, preview={:?}",
            final_reply.voice_language,
            final_reply.voice_text.chars().count(),
            final_reply.voice_text.chars().take(40).collect::<String>()
        );

        let defer_voice =
            validate_and_rewrite_voice_text(&config, &self.clients, &event_bus, &mut final_reply);

        tracing::info!(
            "Voice text after validate: lang={}, len={}, defer={}, preview={:?}",
            final_reply.voice_language,
            final_reply.voice_text.chars().count(),
            defer_voice,
            final_reply.voice_text.chars().take(40).collect::<String>()
        );

        emit_semantic_events(
            &event_bus,
            &mut final_reply,
            &mem_ctx.lore_entries,
            None,
            0.0,
            defer_voice,
        );

        self.memory_service
            .consolidate_async(user_prompt.to_string(), ja_accum, zh_accum);
        Ok(())
    }

    pub async fn chat_custom(
        &self,
        provider: &str,
        model: &str,
        system_prompt: &str,
        messages: &[serde_json::Value],
    ) -> Result<String> {
        let provider = if provider.is_empty() {
            &self.config.reason_primary.provider
        } else {
            provider
        };
        let model = if model.is_empty() {
            &self.config.reason_primary.model
        } else {
            model
        };

        let client = self.clients.get(provider).ok_or_else(|| {
            crate::AppError::NotFound(format!("Client not found for provider: {}", provider))
        })?;

        let res = client
            .chat_agent(model, system_prompt, messages, None, Some(4096))
            .await?;
        if let Some(content) = res["choices"][0]["message"]["content"].as_str() {
            Ok(content.trim().to_string())
        } else if let Some(content) = res["choices"][0]["message"]["content"].as_array() {
            let full_text = content
                .iter()
                .filter_map(|part| part["text"].as_str())
                .collect::<Vec<_>>()
                .join("");
            Ok(full_text.trim().to_string())
        } else {
            Ok("[no final answer returned]".to_string())
        }
    }
}

impl AppObject for DialogueService {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }
}

fn select_final_stream_voice_text(streaming_ja: &str, parsed_ja: &str) -> String {
    let streaming = streaming_ja.trim();
    let parsed = parsed_ja.trim();
    if parsed.is_empty() || !crate::service::speech::tts::is_speakable_text(parsed) {
        return streaming.to_string();
    }
    if streaming.is_empty() || !crate::service::speech::tts::is_speakable_text(streaming) {
        return parsed.to_string();
    }
    if compact_text_len(parsed) >= compact_text_len(streaming) {
        parsed.to_string()
    } else {
        streaming.to_string()
    }
}

fn select_more_complete_final_text(streaming_text: &str, parsed_text: &str) -> String {
    let streaming = streaming_text.trim();
    let parsed = parsed_text.trim();
    if parsed.is_empty() {
        return streaming.to_string();
    }
    if streaming.is_empty() || compact_text_len(parsed) >= compact_text_len(streaming) {
        parsed.to_string()
    } else {
        streaming.to_string()
    }
}

fn compact_text_len(text: &str) -> usize {
    text.chars().filter(|ch| !ch.is_whitespace()).count()
}

async fn dispatch_dialogue_tool_call(
    registry: Option<Arc<ObjectRegistry>>,
    runtime: Option<Weak<AppRuntime>>,
    profile: Option<AgentProfile>,
    tool_name: String,
    parsed_args: serde_json::Value,
) -> String {
    let Some(registry) = registry else {
        return "Error executing tool: capability registry is not attached; runtime-governed tool execution is required".to_string();
    };
    let Some(profile) = profile else {
        return "Error executing tool: no active agent profile; refusing unaudited tool execution"
            .to_string();
    };
    let Some(weak_runtime) = runtime else {
        return "Error executing tool: AppRuntime is not attached; refusing unaudited tool execution"
            .to_string();
    };
    let Some(runtime) = weak_runtime.upgrade() else {
        return "Error executing tool: AppRuntime is unavailable; refusing unaudited tool execution"
            .to_string();
    };

    let context = crate::service::agent::tool_adapter::AgentToolExecutionContext {
        profile,
        correlation_id: None,
    };
    match crate::service::agent::tool_adapter::dispatch_capability_via_runtime(
        &runtime,
        &registry,
        &context,
        &tool_name,
        parsed_args,
    )
    .await
    {
        Ok(result) => result,
        Err(error) => format!("Error executing tool: {error}"),
    }
}

fn emit_semantic_events(
    event_bus: &EventBus,
    reply: &mut crate::service::dialogue::reply_pipeline::ParsedReply,
    lore_entries: &[LoreEntry],
    character: Option<&dyn CharacterObject>,
    intimacy: f64,
    defer_voice: bool,
) {
    let correlation_id = event_bus.correlation_id().unwrap_or_default();
    let action_str = reply
        .action_labels
        .first()
        .map(|s| s.as_str())
        .unwrap_or("none");

    let resolved =
        character.map(|char| ExpressionResolver::resolve(char, &reply.mood, action_str, intimacy));

    event_bus.emit(AppEvent::Semantic(SemanticEvent::MessageRawReceived {
        raw: reply.raw.clone(),
        correlation_id: correlation_id.clone(),
    }));
    emit_world_info_injected(event_bus, lore_entries);
    event_bus.emit(AppEvent::Semantic(SemanticEvent::ReplyParsed {
        reply: reply.clone(),
        correlation_id: correlation_id.clone(),
    }));
    if !defer_voice {
        event_bus.emit(AppEvent::Semantic(SemanticEvent::VoiceTextReady {
            text: reply.voice_text.clone(),
            mood: reply.mood.clone(),
            language: reply.voice_language.clone(),
            turn_id: correlation_id.clone(),
            correlation_id: correlation_id.clone(),
        }));
    }
    let actions = if !reply.action_labels.is_empty() {
        reply.action_labels.clone()
    } else if reply.action_text != "none" && !reply.action_text.is_empty() {
        vec![reply.action_text.clone()]
    } else {
        Vec::new()
    };
    if !actions.is_empty() {
        event_bus.emit(AppEvent::Semantic(SemanticEvent::ActionExtracted {
            actions: actions.clone(),
            correlation_id: correlation_id.clone(),
        }));
    }
    let expression = resolved
        .as_ref()
        .map(|r| r.expression_id.as_str())
        .unwrap_or(&reply.mood);
    let motion_group = resolved
        .as_ref()
        .map(|r| r.motion_group.as_str())
        .unwrap_or(action_str);
    let _bubble_tone = resolved
        .as_ref()
        .map(|r| r.bubble_tone.as_str())
        .unwrap_or("neutral");
    event_bus.emit(AppEvent::Semantic(SemanticEvent::ExpressionChanged {
        expression: expression.to_string(),
        mood: reply.mood.clone(),
        action: motion_group.to_string(),
        correlation_id,
    }));
    if let Some(resolved_val) = &resolved {
        if let Some(voice_group) = &resolved_val.voice_group {
            reply
                .metadata
                .insert("voice_group".to_string(), serde_json::json!(voice_group));
        }
        reply.metadata.insert(
            "expression_id".to_string(),
            serde_json::json!(resolved_val.expression_id),
        );
        reply.metadata.insert(
            "motion_group".to_string(),
            serde_json::json!(resolved_val.motion_group),
        );
        reply.metadata.insert(
            "bubble_tone".to_string(),
            serde_json::json!(resolved_val.bubble_tone),
        );
    }
}

fn emit_world_info_injected(event_bus: &EventBus, lore_entries: &[LoreEntry]) {
    if lore_entries.is_empty() {
        return;
    }
    event_bus.emit(AppEvent::Semantic(SemanticEvent::WorldInfoInjected {
        entries: lore_entries.to_vec(),
        correlation_id: event_bus.correlation_id().unwrap_or_default(),
    }));
}

/// Validate and optionally rewrite voice_text before TTS synthesis.
///
/// This is the **second** validation gate, distinct from the Reply Pipeline's
/// `ValidateJapanese` stage:
///
/// - **Reply Pipeline `ValidateJapanese`**: Fast, synchronous filter that
///   clears voice_text when no kana is present in "ja" mode. It does NOT
///   detect mixed-language text or trigger rewrites.
///
/// - **This function (`validate_and_rewrite_voice_text`)**: Calls
///   `validate_voice_text()` which performs script-profile analysis to
///   detect mixed-language strings (e.g., "Hello こんにちは"). When
///   `VoiceTextValidationResult::RewriteRequired` is returned, it spawns
///   an async LLM rewrite task to translate the text into pure target
///   language.
///
/// **Both** layers are essential:
/// - Without ValidateJapanese: pure-Chinese text would reach TTS with
///   voice_language="ja", causing GPT-SoVITS to produce garbage.
/// - Without this function: mixed-language text would bypass the LLM
///   rewrite and reach TTS, causing pronunciation errors.
///
/// DO NOT REMOVE either validation layer.
fn validate_and_rewrite_voice_text(
    config: &crate::infra::loader::config::RuntimeConfig,
    clients: &std::collections::HashMap<
        String,
        crate::infra::providers::openai_compat_client::OpenAiCompatClient,
    >,
    event_bus: &EventBus,
    reply: &mut crate::service::dialogue::reply_pipeline::ParsedReply,
) -> bool {
    use crate::service::speech::tts_preflight::{
        validate_rewritten_voice_text, validate_voice_text, VoiceTextValidationResult,
    };

    let validation = validate_voice_text(&reply.voice_text, &reply.voice_language);
    match validation {
        VoiceTextValidationResult::Ready(cleaned) => {
            reply.voice_text = cleaned;
            false
        }
        VoiceTextValidationResult::SkipEmpty { .. }
        | VoiceTextValidationResult::SkipLanguageMismatch { .. }
        | VoiceTextValidationResult::SkipMixedLanguage { .. } => {
            reply.voice_text.clear();
            false
        }
        VoiceTextValidationResult::RewriteRequired {
            reason,
            target_language,
        } => {
            let clients = clients.clone();
            let provider = config.reason_primary.provider.clone();
            let model = config.reason_primary.model.clone();
            let text_to_rewrite = reply.voice_text.clone();
            let event_bus_clone = event_bus.clone();
            let correlation_id = event_bus.correlation_id().unwrap_or_default();
            let mood = reply.mood.clone();

            tokio::spawn(async move {
                let prompt = format!("The previous TTS candidate was rejected due to {reason}. Please rewrite the following text into natural {target_language} suitable for text-to-speech. Reply ONLY with the rewritten text, no explanations.");
                let messages = vec![serde_json::json!({
                    "role": "user",
                    "content": text_to_rewrite
                })];

                let mut final_text = String::new();
                if let Some(client) = clients.get(&provider) {
                    if let Ok(res) = client
                        .chat_agent(&model, &prompt, &messages, None, Some(512))
                        .await
                    {
                        if let Some(content) = res["choices"][0]["message"]["content"].as_str() {
                            let rw = content.trim();
                            if let VoiceTextValidationResult::Ready(cleaned) =
                                validate_rewritten_voice_text(rw, &target_language)
                            {
                                final_text = cleaned;
                            }
                        }
                    }
                }
                event_bus_clone.emit(AppEvent::Semantic(SemanticEvent::VoiceTextReady {
                    text: final_text,
                    mood,
                    language: target_language,
                    turn_id: correlation_id.clone(),
                    correlation_id,
                }));
            });
            true
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
enum VolumeIntent {
    Set(i32),
    Adjust(i32),
    Mute,
    Unmute,
}

fn parse_volume_intent(prompt: &str) -> Option<VolumeIntent> {
    let prompt_trimmed = prompt.trim();
    if prompt_trimmed.is_empty() {
        return None;
    }

    // 1. Check for mute / unmute
    let mute_patterns = ["静音", "闭嘴", "没声音", "mute"];
    if mute_patterns
        .iter()
        .any(|&pat| prompt_trimmed.contains(pat))
    {
        if !prompt_trimmed.contains("取消")
            && !prompt_trimmed.contains("恢复")
            && !prompt_trimmed.contains("开")
            && !prompt_trimmed.contains("unmute")
        {
            return Some(VolumeIntent::Mute);
        }
    }

    let unmute_patterns = [
        "取消静音",
        "恢复声音",
        "打开声音",
        "恢复音量",
        "开声音",
        "unmute",
    ];
    if unmute_patterns
        .iter()
        .any(|&pat| prompt_trimmed.contains(pat))
    {
        return Some(VolumeIntent::Unmute);
    }

    // 2. Check for explicit percentage set
    use std::sync::OnceLock;
    static RE_SET_PCT: OnceLock<regex::Regex> = OnceLock::new();
    let re_set_pct = RE_SET_PCT.get_or_init(|| {
        regex::Regex::new(
            r"(?i)(?:音量|声音|volume)\s*(?:调到|设为|设置?为|到|至|is|to|=)?\s*(\d+)\s*%?",
        )
        .unwrap()
    });
    static RE_SET_PCT_ALT: OnceLock<regex::Regex> = OnceLock::new();
    let re_set_pct_alt = RE_SET_PCT_ALT
        .get_or_init(|| regex::Regex::new(r"(?i)(\d+)\s*%\s*(?:的)?(?:音量|声音|volume)").unwrap());

    if let Some(caps) = re_set_pct.captures(prompt_trimmed) {
        if let Some(m) = caps.get(1) {
            if let Ok(val) = m.as_str().parse::<i32>() {
                return Some(VolumeIntent::Set(val.clamp(0, 100)));
            }
        }
    }

    if let Some(caps) = re_set_pct_alt.captures(prompt_trimmed) {
        if let Some(m) = caps.get(1) {
            if let Ok(val) = m.as_str().parse::<i32>() {
                return Some(VolumeIntent::Set(val.clamp(0, 100)));
            }
        }
    }

    // 3. Check for relative adjustment
    let up_patterns = [
        "调大音量",
        "音量调大",
        "声音调大",
        "大声点",
        "大声一点",
        "声音大点",
        "声音大一点",
        "调大声音",
        "volume up",
        "louder",
        "increase volume",
    ];
    if up_patterns.iter().any(|&pat| prompt_trimmed.contains(pat)) {
        return Some(VolumeIntent::Adjust(10));
    }

    let down_patterns = [
        "调小音量",
        "音量调小",
        "声音调小",
        "小声点",
        "小声一点",
        "声音小点",
        "声音小一点",
        "调小声音",
        "volume down",
        "quieter",
        "decrease volume",
        "lower volume",
    ];
    if down_patterns
        .iter()
        .any(|&pat| prompt_trimmed.contains(pat))
    {
        return Some(VolumeIntent::Adjust(-10));
    }

    None
}

/// Detect a per-turn TTS language override from the user's message.
///
/// Returns `Some("zh")`, `Some("ja")`, or `Some("en")` if a clear command
/// is detected in the user's prompt, `None` otherwise.
/// This enables the user to say "说中文" or "speak english" to switch TTS
/// output language for the current turn without changing the persistent setting.
fn detect_language_override(user_prompt: &str) -> Option<&'static str> {
    let lower = user_prompt.to_lowercase();
    let patterns: &[(&[&str], &str)] = &[
        // Chinese
        (&["说中文", "用中文说", "中文回复", "说中国话", "用中文"], "zh"),
        (&["speak chinese", "reply in chinese", "talk in chinese", "use chinese"], "zh"),
        // Japanese
        (&["日本語で話して", "日本語で", "にほんごで", "日本語で話す", "日本語しゃべって"], "ja"),
        (&["speak japanese", "reply in japanese", "talk in japanese", "use japanese"], "ja"),
        // English
        (&["说英语", "用英语说", "用英文说", "英语回复", "英文回复", "说英文"], "en"),
        (&["speak english", "reply in english", "talk in english", "use english"], "en"),
    ];
    for (keywords, lang) in patterns {
        for keyword in *keywords {
            if let Some(pos) = lower.find(keyword) {
                if !has_negation_before(&lower, pos) {
                    return Some(lang);
                }
            }
        }
    }
    None
}

/// Check whether the text before `keyword_pos` contains a negation word
/// that would invert the meaning (e.g. "不要" before "说中文").
fn has_negation_before(haystack: &str, keyword_pos: usize) -> bool {
    let prefix = &haystack[..keyword_pos];
    // Chinese negation words — check against trimmed prefix (no word boundary needed)
    let cn_negators = ["不要", "别", "不用", "别用", "勿", "禁止", "停止", "请勿"];
    let trimmed = prefix.trim_end();
    for n in &cn_negators {
        if trimmed.ends_with(n) {
            return true;
        }
    }
    // English negation words — check against raw prefix (includes trailing space
    // as natural word boundary, avoiding "notify" matching "not ")
    let en_negators = ["don't ", "dont ", "do not ", "not ", "no ", "never ", "stop "];
    for n in &en_negators {
        if prefix.ends_with(n) {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infra::database::models::LoreEntry;
    use serde_json::json;

    fn sample_agent_profile() -> AgentProfile {
        AgentProfile {
            id: "agent.test".into(),
            label: "Test Agent".into(),
            principal: "agent.test".into(),
            model_route: "reason_primary".into(),
            allowed_capabilities: vec!["capability.web_search".into()],
            default_enabled: true,
            created_at: String::new(),
            updated_at: String::new(),
        }
    }

    fn sample_lore_entry() -> LoreEntry {
        LoreEntry {
            key: "elaina_hat".into(),
            value: "Elaina's hat is iconic.".into(),
            is_active: true,
            source: "test".into(),
            secondary_keys: "hat,witch".into(),
            priority: 10,
            insertion_position: "before_user".into(),
            scan_depth: 2,
            scope: "global".into(),
            match_mode: "substring".into(),
            case_sensitive: false,
        }
    }

    #[test]
    fn final_stream_voice_text_prefers_complete_final_parse() {
        let parsed = crate::service::dialogue::bilingual_parser::parse_bilingual(
            "【MOOD】\nNormal\n【ZH】\n这是第一句。这是第二句。\n【JA】\n最初の文です。続きの文もあります",
            "ja",
        );

        let selected = select_final_stream_voice_text("最初の文です。", &parsed.ja_text);

        assert_eq!(selected, "最初の文です。続きの文もあります");
    }

    #[test]
    fn final_stream_voice_text_keeps_longer_streaming_text() {
        let selected =
            select_final_stream_voice_text("最初の文です。続きもあります。", "最初の文です。");

        assert_eq!(selected, "最初の文です。続きもあります。");
    }

    #[tokio::test]
    async fn semantic_events_include_world_info_voice_action_and_correlation() {
        let (event_bus, mut rx) = EventBus::new(16);
        let event_bus = event_bus.with_context(
            "engine.dialogue",
            Some("ui.frontend".into()),
            Some("turn_semantic".into()),
            Some("cmd_semantic".into()),
        );
        let mut reply = crate::service::dialogue::reply_pipeline::ParsedReply {
            display_zh: "当然。".into(),
            display_ja: "もちろんです。".into(),
            display_en: "".into(),
            voice_text: "もちろんです。".into(),
            voice_language: "ja".into(),
            mood: "Proud".into(),
            action_labels: vec!["raise_chin".into()],
            raw: "raw model output".into(),
            metadata: std::collections::HashMap::new(),
            ja_text: "もちろんです。".into(),
            zh_text: "当然。".into(),
            action_text: "raise_chin".into(),
        };

        emit_semantic_events(
            &event_bus,
            &mut reply,
            &[sample_lore_entry()],
            None,
            0.0,
            false,
        );

        let mut seen = Vec::new();
        for _ in 0..6 {
            if let AppEvent::Semantic(event) = rx.recv().await.unwrap() {
                match event {
                    SemanticEvent::MessageRawReceived { correlation_id, .. } => {
                        assert_eq!(correlation_id, "turn_semantic");
                        seen.push("raw");
                    }
                    SemanticEvent::WorldInfoInjected {
                        entries,
                        correlation_id,
                    } => {
                        assert_eq!(correlation_id, "turn_semantic");
                        assert_eq!(entries[0].key, "elaina_hat");
                        seen.push("world");
                    }
                    SemanticEvent::ReplyParsed { correlation_id, .. } => {
                        assert_eq!(correlation_id, "turn_semantic");
                        seen.push("parsed");
                    }
                    SemanticEvent::VoiceTextReady {
                        text,
                        correlation_id,
                        ..
                    } => {
                        assert_eq!(correlation_id, "turn_semantic");
                        assert_eq!(text, "もちろんです。");
                        seen.push("voice");
                    }
                    SemanticEvent::ActionExtracted {
                        actions,
                        correlation_id,
                    } => {
                        assert_eq!(correlation_id, "turn_semantic");
                        assert_eq!(actions, vec!["raise_chin"]);
                        seen.push("action");
                    }
                    SemanticEvent::ExpressionChanged { correlation_id, .. } => {
                        assert_eq!(correlation_id, "turn_semantic");
                        seen.push("expression");
                    }
                }
            }
        }

        assert_eq!(
            seen,
            vec!["raw", "world", "parsed", "voice", "action", "expression"]
        );
    }

    #[tokio::test]
    async fn dialogue_tool_call_requires_capability_registry() {
        let result = dispatch_dialogue_tool_call(
            None,
            None,
            Some(sample_agent_profile()),
            "web_search".into(),
            json!({"query": "Elaina"}),
        )
        .await;

        assert!(result.contains("capability registry is not attached"));
        assert!(result.contains("runtime-governed tool execution is required"));
    }

    #[tokio::test]
    async fn dialogue_tool_call_requires_active_profile() {
        let result = dispatch_dialogue_tool_call(
            Some(Arc::new(ObjectRegistry::new())),
            None,
            None,
            "web_search".into(),
            json!({"query": "Elaina"}),
        )
        .await;

        assert!(result.contains("no active agent profile"));
        assert!(result.contains("refusing unaudited tool execution"));
    }

    #[tokio::test]
    async fn dialogue_tool_call_requires_available_runtime() {
        let result = dispatch_dialogue_tool_call(
            Some(Arc::new(ObjectRegistry::new())),
            Some(Weak::<AppRuntime>::new()),
            Some(sample_agent_profile()),
            "web_search".into(),
            json!({"query": "Elaina"}),
        )
        .await;

        assert!(result.contains("AppRuntime is unavailable"));
        assert!(result.contains("refusing unaudited tool execution"));
    }

    #[test]
    fn test_parse_volume_intent() {
        assert_eq!(
            parse_volume_intent("把音量调到 20%"),
            Some(VolumeIntent::Set(20))
        );
        assert_eq!(
            parse_volume_intent("音量设为 80"),
            Some(VolumeIntent::Set(80))
        );
        assert_eq!(parse_volume_intent("声音 50%"), Some(VolumeIntent::Set(50)));
        assert_eq!(
            parse_volume_intent("25% 的音量"),
            Some(VolumeIntent::Set(25))
        );
        assert_eq!(parse_volume_intent("静音"), Some(VolumeIntent::Mute));
        assert_eq!(parse_volume_intent("取消静音"), Some(VolumeIntent::Unmute));
        assert_eq!(
            parse_volume_intent("调大音量"),
            Some(VolumeIntent::Adjust(10))
        );
        assert_eq!(
            parse_volume_intent("声音小一点"),
            Some(VolumeIntent::Adjust(-10))
        );
        assert_eq!(parse_volume_intent("你好啊"), None);
    }

    // ── Language override detection tests (Step 10) ──

    #[test]
    fn detect_language_override_patterns_chinese() {
        assert_eq!(detect_language_override("说中文"), Some("zh"));
        assert_eq!(detect_language_override("用中文说"), Some("zh"));
        assert_eq!(detect_language_override("中文回复"), Some("zh"));
        assert_eq!(detect_language_override("speak chinese"), Some("zh"));
        assert_eq!(detect_language_override("reply in chinese please"), Some("zh"));
    }

    #[test]
    fn detect_language_override_patterns_japanese() {
        assert_eq!(detect_language_override("日本語で話して"), Some("ja"));
        assert_eq!(detect_language_override("日本語で"), Some("ja"));
        assert_eq!(detect_language_override("speak japanese"), Some("ja"));
        assert_eq!(detect_language_override("use japanese please"), Some("ja"));
    }

    #[test]
    fn detect_language_override_patterns_english() {
        assert_eq!(detect_language_override("说英语"), Some("en"));
        assert_eq!(detect_language_override("用英文说"), Some("en"));
        assert_eq!(detect_language_override("speak english"), Some("en"));
        assert_eq!(detect_language_override("reply in english please"), Some("en"));
    }

    #[test]
    fn detect_language_override_no_match() {
        assert_eq!(detect_language_override("你好啊"), None);
        assert_eq!(detect_language_override("今天天气怎么样"), None);
        assert_eq!(detect_language_override("hello how are you"), None);
        assert_eq!(detect_language_override(""), None);
    }

    #[test]
    fn detect_language_override_negation_chinese() {
        // "不要说中文" should NOT trigger Chinese override
        assert_eq!(detect_language_override("不要说中文"), None);
        assert_eq!(detect_language_override("别用中文"), None);
        assert_eq!(detect_language_override("不要用中文说"), None);
        assert_eq!(detect_language_override("禁止说英语"), None);
    }

    #[test]
    fn detect_language_override_negation_english() {
        // "don't speak english" should NOT trigger English override
        assert_eq!(detect_language_override("don't speak english"), None);
        assert_eq!(detect_language_override("do not speak english"), None);
        assert_eq!(detect_language_override("never use english"), None);
    }

    #[test]
    fn detect_language_override_negation_does_not_block_unrelated() {
        // Negation of one language should not block another
        // "不要说中文，日本語で" → should still match Japanese
        assert_eq!(detect_language_override("不要说中文，日本語で"), Some("ja"));
    }
}
