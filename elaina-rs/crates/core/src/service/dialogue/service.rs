use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock, Weak};

use futures::future::BoxFuture;
use futures::StreamExt;
use tracing::Instrument;

use crate::domain::expression_resolver::ExpressionResolver;
use crate::infra::database::json_rp::JsonRpSessionStore;
use crate::infra::database::models::LoreEntry;
use crate::infra::loader::config::{load_runtime_config, RuntimeConfig};
use crate::infra::loader::paths::get_config_dir;
use crate::infra::providers::openai_compat_client::OpenAiCompatClient;
use crate::interface::bus::EventBus;
use crate::interface::character::CharacterObject;
use crate::interface::event_types::{
    AppEvent, CompanionBeatEvent, DialogueEvent as BusDialogueEvent, RpBeatEvent,
};
use crate::interface::registry::ObjectRegistry;
use crate::interface::{
    AgentProfile, AgentProfileStore, AgentRuntimePort, AppObject, ObjectMetadata, ObjectType,
    SemanticEvent, SpeechStreamSink,
};
use crate::service::dialogue::coding_intent::{detect_coding_intent, CodingSessionPlan};
use crate::service::dialogue::companion_stream::{
    CompanionBeat, CompanionBeatStreamParser, CompanionStreamOutput,
};
use crate::service::dialogue::prompt_builder::{
    build_dialogue_prompt, build_dialogue_prompt_with_rp, context_source_trace,
};
use crate::service::dialogue::rp::{
    prepare_rp_context, RpBeatStreamParser, RpStreamItem, RpStreamOutput,
};
use crate::service::dialogue::stream_runner::stream_agent_chat_with_route;
use crate::service::memory::MemoryService;
use crate::Result;

const VOICE_TEXT_REWRITE_TIMEOUT_SECS: u64 = 20;

pub struct DialogueService {
    metadata: ObjectMetadata,
    config: Arc<RwLock<RuntimeConfig>>,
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
    agent_profile_store: Option<Arc<dyn AgentProfileStore>>,
    /// Weak reference to the runtime port for tool-call dispatch.
    /// Uses Weak to avoid a reference cycle: the runtime registry stores
    /// capabilities, not DialogueService, but we avoid being defensive.
    runtime: Option<Weak<dyn AgentRuntimePort>>,
    rp_store: Arc<JsonRpSessionStore>,
    speech_stream_sink: std::sync::RwLock<Option<Weak<dyn SpeechStreamSink>>>,
    speech_streaming_enabled: AtomicBool,
    discovery_memory:
        std::sync::RwLock<Option<Arc<crate::infra::database::agent_memory::AgentMemoryStore>>>,
    offline_travel_bridge:
        Arc<RwLock<Option<crate::domain::life::state::OfflineTravelBridge>>>,
}

impl DialogueService {
    pub fn new(
        config: RuntimeConfig,
        system_prompt: String,
        memory_service: Arc<MemoryService>,
        clients: HashMap<String, OpenAiCompatClient>,
    ) -> Self {
        Self::new_shared(
            Arc::new(RwLock::new(config)),
            system_prompt,
            memory_service,
            clients,
        )
    }

    pub fn new_shared(
        config: Arc<RwLock<RuntimeConfig>>,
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
            rp_store: Arc::new(JsonRpSessionStore::in_memory()),
            speech_stream_sink: std::sync::RwLock::new(None),
            speech_streaming_enabled: AtomicBool::new(true),
            discovery_memory: std::sync::RwLock::new(None),
            offline_travel_bridge: Arc::new(RwLock::new(None)),
        }
    }

    pub fn with_rp_store(mut self, store: Arc<JsonRpSessionStore>) -> Self {
        self.rp_store = store;
        self
    }

    pub fn with_offline_travel_bridge(
        mut self,
        bridge: Arc<RwLock<Option<crate::domain::life::state::OfflineTravelBridge>>>,
    ) -> Self {
        self.offline_travel_bridge = bridge;
        self
    }

    pub fn attach_speech_stream_sink<T>(&self, sink: &Arc<T>)
    where
        T: SpeechStreamSink + 'static,
    {
        if let Ok(mut slot) = self.speech_stream_sink.write() {
            let sink: Arc<dyn SpeechStreamSink> = sink.clone();
            *slot = Some(Arc::downgrade(&sink));
        }
    }

    pub fn set_speech_streaming_enabled(&self, enabled: bool) {
        self.speech_streaming_enabled
            .store(enabled, Ordering::SeqCst);
    }

    pub fn attach_discovery_memory(
        &self,
        memory: Arc<crate::infra::database::agent_memory::AgentMemoryStore>,
    ) {
        if let Ok(mut slot) = self.discovery_memory.write() {
            *slot = Some(memory);
        }
    }

    fn speech_stream_sink(&self) -> Option<Arc<dyn SpeechStreamSink>> {
        if !self.speech_streaming_enabled.load(Ordering::Relaxed) {
            return None;
        }
        self.speech_stream_sink
            .read()
            .ok()
            .and_then(|slot| slot.as_ref().and_then(Weak::upgrade))
    }

    /// Attach capability governance to this dialogue service.
    /// After calling this, tool schemas are derived from registered capabilities,
    /// filtered by the agent profile's allow-list, and dispatched through
    /// `AppRuntime::dispatch()` for security audit.
    pub fn with_capability_governance(
        mut self,
        registry: Arc<ObjectRegistry>,
        agent_profile_store: Arc<dyn AgentProfileStore>,
        runtime: Arc<dyn AgentRuntimePort>,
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
            self.config
                .read()
                .map(|config| config.clone())
                .unwrap_or_else(|poisoned| poisoned.into_inner().clone())
        })
    }

    /// Resolve the effective system persona prompt for the current turn.
    ///
    /// Reads the effective skin from `AppRuntime`'s wardrobe state at the start
    /// of each dialogue turn so that preview, commit, cancel, and agent-driven
    /// skin changes are reflected in the persona context.
    ///
    /// Falls back to the boot-time `self.system_prompt` when the runtime
    /// reference is not available (e.g. during tests or early initialization).
    fn effective_system_prompt(&self) -> String {
        let mut prompt = if let Some(weak_runtime) = self.runtime.as_ref() {
            if let Some(runtime) = weak_runtime.upgrade() {
                let skin = runtime.effective_skin();
                if !skin.is_empty() {
                    match crate::infra::loader::persona::load_persona_system_prompt(&skin) {
                        Ok(prompt) => prompt,
                        Err(error) => {
                            tracing::warn!(
                                "Failed to load persona for effective skin '{}': {error}",
                                skin
                            );
                            self.system_prompt.clone()
                        }
                    }
                } else {
                    self.system_prompt.clone()
                }
            } else {
                self.system_prompt.clone()
            }
        } else {
            self.system_prompt.clone()
        };

        let discovery_available = self
            .discovery_memory
            .read()
            .ok()
            .and_then(|slot| slot.clone())
            .is_some_and(|memory| {
                crate::service::agent::autonomous_discovery::discovery_memory_available(&memory)
            });
        if discovery_available {
            prompt.push_str(crate::service::agent::autonomous_discovery::discovery_prompt_cue());
        }
        prompt
    }

    // ── Non-streaming validated beat reply ─────────────────────

    pub async fn reply(
        &self,
        user_prompt: &str,
        vision_context: &str,
        audio_context: &str,
    ) -> Result<crate::service::dialogue::reply_pipeline::ParsedReply> {
        let config = self.current_config();
        let system_prompt = self.effective_system_prompt();
        let mem_ctx = self.memory_service.get_memory_context(user_prompt).await?;
        let prompt = build_dialogue_prompt(
            &config,
            &system_prompt,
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
            .chat_with_thinking(
                &config.reason_primary.model,
                &prompt.system_prompt,
                &prompt.user_payload,
                config.reason_primary.effective_thinking_mode(),
            )
            .await?;

        let reply_plan = prompt.companion_reply_plan.as_ref().ok_or_else(|| {
            crate::AppError::Parse("Companion prompt is missing its semantic reply plan".into())
        })?;
        let mut parser = CompanionBeatStreamParser::new(
            reply_plan.max_beats(),
            &config.companion.tts_speech_language,
        );
        parser.push(&raw)?;
        let output = parser.finish()?;
        let actual_zh_chars = output.spoken_zh().chars().count();
        tracing::info!(
            companion_pacing = reply_plan.pacing.label(),
            max_beats = reply_plan.max_beats(),
            actual_zh_chars,
            "Companion reply pacing completed"
        );
        let mut reply = companion_output_to_reply(
            &output,
            &config.companion.tts_speech_language,
            &prompt.mood,
            crate::interface::reply::TurnOrigin::Direct,
            false,
        );
        if !prompt.mood.is_empty() && reply.mood == "Normal" {
            reply.mood = prompt.mood;
        }

        // Run post-processing pipeline
        let pipeline =
            crate::service::dialogue::reply_pipeline::ReplyPipeline::with_config(&config);
        let _ = pipeline.process(&mut reply);

        // Async memory consolidation
        self.memory_service.consolidate_async(
            user_prompt.to_string(),
            reply.ja_text.clone(),
            reply.zh_text.clone(),
        ).await?;

        Ok(reply)
    }

    // ── Streaming validated beat reply ─────────────────────────

    pub async fn reply_stream(
        &self,
        user_prompt: &str,
        vision_context: &str,
        audio_context: &str,
        session_id: &str,
        origin: crate::interface::reply::TurnOrigin,
        event_bus: EventBus,
        turn_context: crate::service::dialogue::turn_policy::DialogueTurnContext,
    ) -> Result<()> {
        let turn_started = std::time::Instant::now();
        let mut config = self.current_config();
        let is_roleplay_surface = matches!(
            turn_context.rp.as_ref().map(|rp| rp.mode),
            Some(crate::domain::rp::RpMode::Roleplay)
        );

        // ── Per-turn language override (D-2) ──
        // Detect commands like "说中文", "speak English", etc. and
        // temporarily override tts_speech_language for this turn only.
        // The next turn reloads config from disk, automatically reverting.
        let language_override = if is_roleplay_surface {
            None
        } else {
            detect_language_override(user_prompt)
        };
        if let Some(override_lang) = language_override {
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
        if !is_roleplay_surface && fast_path.exists() {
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
                ).await?;
                let mut reply = crate::service::dialogue::reply_pipeline::ParsedReply {
                    display_zh: zh.clone(),
                    display_ja: ja.clone(),
                    display_en: "".to_string(),
                    voice_text: derive_voice_text_candidate(
                        "",
                        &ja,
                        &zh,
                        "",
                        &config.companion.tts_speech_language,
                    ),
                    voice_language: config.companion.tts_speech_language.clone(),
                    mood: "Normal".to_string(),
                    action_labels: Vec::new(),
                    raw: format!("ZH: {}\nJA: {}", zh, ja),
                    metadata: std::collections::HashMap::new(),
                    ja_text: ja.clone(),
                    zh_text: zh.clone(),
                    action_text: "none".to_string(),
                    origin: origin.clone(),
                    tool_executed: false,
                };
                let pipeline =
                    crate::service::dialogue::reply_pipeline::ReplyPipeline::with_config(&config);
                let _ = pipeline.process(&mut reply);
                let defer_voice =
                    validate_and_rewrite_voice_text(&config, &self.clients, &event_bus, &mut reply);
                emit_semantic_events(&event_bus, &mut reply, &[], None, 0.0, defer_voice);
                return Ok(());
            }
        }

        // Check for deterministic wardrobe intent.
        let wardrobe_intent = if is_roleplay_surface {
            None
        } else {
            let wardrobe_catalog = wardrobe_catalog_for_runtime(self.runtime.as_ref());
            parse_wardrobe_intent(user_prompt, &wardrobe_catalog)
        };
        if let Some(intent) = wardrobe_intent {
            let registry = self.registry.clone();
            let runtime = self.runtime.clone();
            let profile = self
                .agent_profile_store
                .as_ref()
                .and_then(|store| store.active().ok().flatten());

            let skin_name_arg = match &intent {
                WardrobeIntent::ChangeTo(name) => name.clone(),
                WardrobeIntent::ChangeBack => "back".to_string(),
            };

            let parsed_args = serde_json::json!({ "skin_name": skin_name_arg });
            let execution_result = dispatch_dialogue_tool_call(
                registry,
                runtime,
                profile,
                "change_avatar_skin".to_string(),
                parsed_args,
                event_bus.correlation_id(),
            )
            .await?;

            let (zh, ja) = if let Ok(parsed_res) =
                serde_json::from_str::<serde_json::Value>(&execution_result)
            {
                if parsed_res["success"].as_bool() == Some(true) {
                    let skin_name = parsed_res["skin_name"].as_str().unwrap_or("新衣服");
                    match &intent {
                        WardrobeIntent::ChangeBack => (
                            format!("好啦，我已经换回{}啦！", skin_name),
                            format!("はーい、元の{}に着替え直しました！", skin_name),
                        ),
                        _ => (
                            format!("好啦，我已经换上{}啦！你看，这套怎么样？", skin_name),
                            format!(
                                "はーい、{}に着替えましたよ！どうですか、似合っていますか？",
                                skin_name
                            ),
                        ),
                    }
                } else {
                    let err = parsed_res["error"].as_str().unwrap_or("未知错误");
                    (
                        format!("换装失败了呢，因为：{}", err),
                        format!("着替えに失敗しました：{}", err),
                    )
                }
            } else {
                (
                    format!("换装出现异常：{}", execution_result),
                    format!("着替え中にエラーが発生しました：{}", execution_result),
                )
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

            self.memory_service.consolidate_async(
                user_prompt.to_string(),
                ja.clone(),
                zh.clone(),
            ).await?;

            let mut reply = crate::service::dialogue::reply_pipeline::ParsedReply {
                display_zh: zh.clone(),
                display_ja: ja.clone(),
                display_en: "".to_string(),
                voice_text: derive_voice_text_candidate(
                    "",
                    &ja,
                    &zh,
                    "",
                    &config.companion.tts_speech_language,
                ),
                voice_language: config.companion.tts_speech_language.clone(),
                mood: "Normal".to_string(),
                action_labels: Vec::new(),
                raw: format!("ZH: {}\nJA: {}", zh, ja),
                metadata: std::collections::HashMap::new(),
                ja_text: ja.clone(),
                zh_text: zh.clone(),
                action_text: "none".to_string(),
                origin: origin.clone(),
                tool_executed: false,
            };
            let pipeline =
                crate::service::dialogue::reply_pipeline::ReplyPipeline::with_config(&config);
            let _ = pipeline.process(&mut reply);
            let defer_voice =
                validate_and_rewrite_voice_text(&config, &self.clients, &event_bus, &mut reply);
            emit_semantic_events(&event_bus, &mut reply, &[], None, 0.0, defer_voice);

            return Ok(());
        }

        // Check for deterministic system volume intent
        let volume_intent = if is_roleplay_surface {
            None
        } else {
            parse_volume_intent(user_prompt)
        };
        if let Some(intent) = volume_intent {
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
                event_bus.correlation_id(),
            )
            .await?;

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

            self.memory_service.consolidate_async(
                user_prompt.to_string(),
                ja.clone(),
                zh.clone(),
            ).await?;

            let mut reply = crate::service::dialogue::reply_pipeline::ParsedReply {
                display_zh: zh.clone(),
                display_ja: ja.clone(),
                display_en: "".to_string(),
                voice_text: derive_voice_text_candidate(
                    "",
                    &ja,
                    &zh,
                    "",
                    &config.companion.tts_speech_language,
                ),
                voice_language: config.companion.tts_speech_language.clone(),
                mood: "Normal".to_string(),
                action_labels: Vec::new(),
                raw: format!("ZH: {}\nJA: {}", zh, ja),
                metadata: std::collections::HashMap::new(),
                ja_text: ja.clone(),
                zh_text: zh.clone(),
                action_text: "none".to_string(),
                origin: origin.clone(),
                tool_executed: false,
            };
            let pipeline =
                crate::service::dialogue::reply_pipeline::ReplyPipeline::with_config(&config);
            let _ = pipeline.process(&mut reply);
            let defer_voice =
                validate_and_rewrite_voice_text(&config, &self.clients, &event_bus, &mut reply);
            emit_semantic_events(&event_bus, &mut reply, &[], None, 0.0, defer_voice);

            return Ok(());
        }

        // Resolve active profile's model_route.
        // Tool eligibility is governed solely by AgentProfile admission;
        // no keyword list gates access to governed capabilities.
        let active_model_route: Option<String> = self
            .agent_profile_store
            .as_ref()
            .and_then(|store| store.active().ok().flatten())
            .map(|p| p.model_route);

        // Slice E: Check for coding-agent intent before tool intent.
        // High-confidence coding requests create a visible pre-start plan first.
        // The local coding tool is spawned only after the user approves the
        // planned session through capability.coding_agent_approve_step.
        let coding_detection = (!is_roleplay_surface).then(|| detect_coding_intent(user_prompt));
        if let Some(coding_detection) = coding_detection
            .filter(|detection| detection.is_coding_intent && detection.confidence == "high")
        {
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
            self.memory_service.consolidate_async(
                user_prompt.to_string(),
                ja.clone(),
                zh.clone(),
            ).await?;

            let mut reply = crate::service::dialogue::reply_pipeline::ParsedReply {
                display_zh: zh.clone(),
                display_ja: ja.clone(),
                display_en: String::new(),
                voice_text: derive_voice_text_candidate(
                    "",
                    &ja,
                    &zh,
                    "",
                    &config.companion.tts_speech_language,
                ),
                voice_language: config.companion.tts_speech_language.clone(),
                mood: "Normal".to_string(),
                action_labels: Vec::new(),
                raw: format!("ZH: {}\nJA: {}", zh, ja),
                metadata: HashMap::new(),
                ja_text: ja,
                zh_text: zh,
                action_text: "none".to_string(),
                origin: origin.clone(),
                tool_executed: false,
            };
            let pipeline =
                crate::service::dialogue::reply_pipeline::ReplyPipeline::with_config(&config);
            let _ = pipeline.process(&mut reply);
            let defer_voice =
                validate_and_rewrite_voice_text(&config, &self.clients, &event_bus, &mut reply);
            emit_semantic_events(&event_bus, &mut reply, &[], None, 0.0, defer_voice);
            return Ok(());
        }

        // ── Governed tool-capable dialogue path ────────────────────
        // Companion turns receive the active AgentProfile's governed tools;
        // the dedicated RP surface is hard no-tools. No keyword list widens
        // access. A bounded planning pass may run before the final validated
        // beat stream when the selected route does not support streamed tools.
        {
            let system_prompt = self.effective_system_prompt();
            let turn_id = event_bus
                .correlation_id()
                .unwrap_or_else(|| crate::interface::new_protocol_id("turn"));
            let mut rp_context = if is_roleplay_surface {
                Some(prepare_rp_context(
                    &self.rp_store,
                    &config.roleplay,
                    session_id,
                    &turn_id,
                    user_prompt,
                    turn_context.rp.as_ref(),
                )?)
            } else {
                None
            };
            let memory_started = std::time::Instant::now();
            let mut mem_ctx = if is_roleplay_surface {
                crate::domain::memory::models::MemoryContext::default()
            } else {
                self.memory_service.get_memory_context(user_prompt).await?
            };
            if !is_roleplay_surface {
                // The bridge eases the first conversations after a restart;
                // it must not become another stale topic carried indefinitely.
                mem_ctx.offline_travel_bridge = self
                    .offline_travel_bridge
                    .read()
                    .ok()
                    .and_then(|item| item.clone())
                    .filter(|bridge| {
                        let age = chrono::Utc::now().signed_duration_since(bridge.resumed_at);
                        age >= chrono::Duration::zero() && age <= chrono::Duration::hours(12)
                    });
            }
            tracing::debug!(
                turn_id = ?event_bus.correlation_id(),
                sources = %context_source_trace(&mem_ctx),
                "Dialogue context itemization"
            );
            tracing::info!(
                turn_id = ?event_bus.correlation_id(),
                phase = "memory_context",
                elapsed_ms = memory_started.elapsed().as_millis(),
                total_elapsed_ms = turn_started.elapsed().as_millis(),
                short_term_turns = mem_ctx.short_term_history.len(),
                retrieved_turns = mem_ctx.relevant_history.len(),
                user_facts = mem_ctx.user_facts.len(),
                lore_entries = mem_ctx.lore_entries.len(),
                rp_memory_isolated = is_roleplay_surface,
                "Dialogue phase completed"
            );
            let prompt = if let Some(context) = rp_context.as_ref() {
                build_dialogue_prompt_with_rp(
                    &config,
                    &system_prompt,
                    &mem_ctx,
                    user_prompt,
                    vision_context,
                    audio_context,
                    context,
                )
            } else {
                build_dialogue_prompt(
                    &config,
                    &system_prompt,
                    &mem_ctx,
                    user_prompt,
                    vision_context,
                    audio_context,
                )
            };
            if let Some(context) = rp_context.as_mut() {
                context.finalize_trace(&prompt.system_prompt);
            }

            // Build the LLM-facing tool list only from governed capabilities.
            // Fail closed: if governance is absent or descriptor conversion fails,
            // no tools are exposed for this turn.
            let mut tools: Vec<serde_json::Value> = Vec::new();
            let mut tool_profile: Option<AgentProfile> = None;

            if is_roleplay_surface {
                tracing::debug!(
                    turn_id = %turn_id,
                    "Dedicated role-play turn uses the backend-enforced no-tools surface"
                );
            } else if let (Some(registry), Some(profile_store)) =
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
                            "capability.read_system_time".into(),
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

            // Surface ownership is an authority boundary. A dedicated RP
            // turn never inherits profile tools, even if a caller injects a
            // permissive per-turn policy into the command payload.
            let effective_tool_policy = effective_tool_policy_for_mode(
                if is_roleplay_surface {
                    crate::domain::rp::RpMode::Roleplay
                } else {
                    crate::domain::rp::RpMode::Companion
                },
                turn_context.tool_policy.as_ref(),
            );

            // ── Per-turn capability narrowing ───────────────────────────
            // The turn policy can only *reduce* the governed tool set; it
            // never adds a capability profile/runtime governance would
            // reject. A direct turn (no policy) keeps every governed tool.
            let narrowed_refs = crate::service::dialogue::turn_policy::intersect_tools_with_policy(
                &tools,
                effective_tool_policy.as_ref(),
            );
            let narrowed_tools: Vec<serde_json::Value> =
                narrowed_refs.into_iter().cloned().collect();
            // The per-turn tool-call budget enforced in code. Direct dialogue
            // uses None and remains bounded by AgentRuntime's iteration ceiling.
            let turn_budget = effective_tool_policy
                .as_ref()
                .map(|policy| policy.max_tool_calls);
            let required_first_tool = effective_tool_policy
                .as_ref()
                .and_then(|policy| policy.require_first_tool.as_deref());
            let single_use_tools = if required_first_tool.is_some() {
                effective_tool_policy
                    .as_ref()
                    .map(|policy| policy.allowed_capabilities.clone())
                    .unwrap_or_default()
            } else {
                Vec::new()
            };
            let tool_schemas = governed_tool_schemas_for_turn(&narrowed_tools, user_prompt);

            // Shared tool-dispatch closure for the unified AgentRuntime loop.
            let tool_correlation_id = turn_id.clone();
            let dispatch = move |name: &str, args: &str| -> BoxFuture<'static, Result<String>> {
                let reg = registry_ref.clone();
                let rt = runtime_ref.clone();
                let profile = captured_profile.clone();
                let correlation_id = tool_correlation_id.clone();
                let n = name.to_string();
                let a = args.to_string();
                Box::pin(async move {
                    let parsed_args: serde_json::Value =
                        serde_json::from_str(&a)?;

                    dispatch_dialogue_tool_call(reg, rt, profile, n, parsed_args, Some(correlation_id)).await
                }) as BoxFuture<'static, Result<String>>
            };

            let mut parser = if let Some(context) = rp_context.as_ref() {
                DialogueBeatParser::Roleplay(RpBeatStreamParser::new(
                    config.roleplay.max_beats,
                    &config.companion.tts_speech_language,
                    &context.session.director.narration,
                ))
            } else {
                let companion_reply_plan =
                    prompt.companion_reply_plan.as_ref().ok_or_else(|| {
                        crate::AppError::Parse(
                            "Companion prompt is missing its semantic reply plan".into(),
                        )
                    })?;
                DialogueBeatParser::Companion(CompanionBeatStreamParser::new(
                    companion_reply_plan.max_beats(),
                    &config.companion.tts_speech_language,
                ))
            };
            let mut stream_emitter = DialogueTurnStreamEmitter::new(
                event_bus.clone(),
                if is_roleplay_surface && !config.roleplay.voice_enabled {
                    None
                } else {
                    self.speech_stream_sink()
                },
                rp_context
                    .as_ref()
                    .map(|context| context.session.id.clone())
                    .unwrap_or_else(|| session_id.to_string()),
                turn_id.clone(),
                if is_roleplay_surface {
                    crate::domain::rp::RpMode::Roleplay
                } else {
                    crate::domain::rp::RpMode::Companion
                },
                config.companion.tts_speech_language.clone(),
                if is_roleplay_surface {
                    config.roleplay.speech_lookahead
                } else {
                    config.companion.dialogue.speech_lookahead
                },
                turn_started,
            );
            let use_streaming_tool_loop =
                crate::service::dialogue::chat_runner::should_use_streaming_tool_loop(
                    &config,
                    active_model_route.as_deref(),
                    tool_schemas,
                    required_first_tool,
                );
            tracing::info!(
                turn_id = %turn_id,
                phase = "model_request_start",
                total_elapsed_ms = turn_started.elapsed().as_millis(),
                streaming_tools = use_streaming_tool_loop,
                tool_count = tool_schemas.map_or(0, <[_]>::len),
                system_prompt_bytes = prompt.system_prompt.len(),
                message_count = messages.len(),
                model_route = active_model_route.as_deref().unwrap_or("reason_primary"),
                "Dialogue model request starting"
            );

            let planning_result = if use_streaming_tool_loop {
                tracing::debug!(
                    turn_origin = ?turn_context.origin,
                    "Starting provider-opted-in streaming tool loop"
                );
                let mut on_content = |text: &str| {
                    let items = parser.push(text)?;
                    stream_emitter.publish(&items)?;
                    Ok(())
                };
                let streaming_result =
                    crate::service::dialogue::chat_runner::run_agent_streaming_loop(
                        &config,
                        &self.clients,
                        &prompt.system_prompt,
                        &mut messages,
                        tool_schemas,
                        &dispatch,
                        active_model_route.as_deref(),
                        turn_budget,
                        required_first_tool,
                        &single_use_tools,
                        &mut on_content,
                        &|| self.is_cancelled(),
                    )
                    .instrument(tracing::info_span!("dialogue_model_stream", turn_id = %turn_id))
                    .await;
                drop(on_content);
                match streaming_result {
                    Ok(result) => result,
                    Err(_error) if self.is_cancelled() => {
                        stream_emitter.cancel();
                        event_bus.emit(AppEvent::Dialogue(BusDialogueEvent::Error {
                            text: "cancelled".into(),
                        }));
                        event_bus.emit(AppEvent::Dialogue(BusDialogueEvent::StreamFinished));
                        return Ok(());
                    }
                    Err(error) => {
                        stream_emitter.cancel();
                        event_bus.emit(AppEvent::Dialogue(BusDialogueEvent::Error {
                            text: error.to_string(),
                        }));
                        event_bus.emit(AppEvent::Dialogue(BusDialogueEvent::StreamFinished));
                        return Err(error);
                    }
                }
            } else {
                let planning_started = std::time::Instant::now();
                let planning_result = crate::service::dialogue::chat_runner::run_agent_loop(
                    &config,
                    &self.clients,
                    &prompt.system_prompt,
                    &mut messages,
                    tool_schemas,
                    &dispatch,
                    active_model_route.as_deref(),
                    turn_budget,
                    required_first_tool,
                    &single_use_tools,
                )
                .await?;
                tracing::info!(
                    turn_id = %turn_id,
                    phase = "tool_planning_complete",
                    elapsed_ms = planning_started.elapsed().as_millis(),
                    total_elapsed_ms = turn_started.elapsed().as_millis(),
                    executed_tool_calls = planning_result.executed_tool_calls,
                    "Dialogue tool planning completed"
                );

                // Resolve the required-first-tool outcome before the final
                // request so a degraded proactive turn cannot claim fresh
                // information it failed to retrieve.
                let required_outcome =
                    crate::service::dialogue::turn_policy::resolve_required_tool_outcome(
                        effective_tool_policy.as_ref(),
                        &planning_result.successful_tool_names,
                    );
                if required_outcome
                    == crate::service::dialogue::turn_policy::RequiredToolOutcome::RequiredDegraded
                {
                    messages.push(serde_json::json!({
                        "role": "system",
                        "content": "Required proactive web research was unavailable or unsuccessful. Answer only from local context, say that current web information could not be verified, and do not claim freshness or successful browsing."
                    }));
                }

                let final_request_started = std::time::Instant::now();
                let mut stream = stream_agent_chat_with_route(
                    &config,
                    &self.clients,
                    &prompt.system_prompt,
                    &messages,
                    active_model_route.as_deref(),
                )
                .await?;
                tracing::info!(
                    turn_id = %turn_id,
                    phase = "model_http_headers",
                    elapsed_ms = final_request_started.elapsed().as_millis(),
                    total_elapsed_ms = turn_started.elapsed().as_millis(),
                    "Dialogue final stream headers received"
                );
                let mut first_content_logged = false;
                while let Some(chunk) = stream.next().await {
                    if self.is_cancelled() {
                        stream_emitter.cancel();
                        event_bus.emit(AppEvent::Dialogue(BusDialogueEvent::Error {
                            text: "cancelled".into(),
                        }));
                        event_bus.emit(AppEvent::Dialogue(BusDialogueEvent::StreamFinished));
                        return Ok(());
                    }
                    match chunk {
                        Ok(text) => {
                            if !first_content_logged && !text.is_empty() {
                                first_content_logged = true;
                                tracing::info!(
                                    turn_id = %turn_id,
                                    phase = "first_model_content",
                                    elapsed_ms = final_request_started.elapsed().as_millis(),
                                    total_elapsed_ms = turn_started.elapsed().as_millis(),
                                    "Dialogue first model content received"
                                );
                            }
                            let items = parser.push(&text)?;
                            stream_emitter.publish(&items)?;
                        }
                        Err(error) => {
                            stream_emitter.cancel();
                            event_bus.emit(AppEvent::Dialogue(BusDialogueEvent::Error {
                                text: error.to_string(),
                            }));
                            event_bus.emit(AppEvent::Dialogue(BusDialogueEvent::StreamFinished));
                            return Err(error);
                        }
                    }
                }
                planning_result
            };

            let tool_executed = !planning_result.executed_tool_names.is_empty();
            let required_outcome =
                crate::service::dialogue::turn_policy::resolve_required_tool_outcome(
                    effective_tool_policy.as_ref(),
                    &planning_result.successful_tool_names,
                );
            tracing::debug!(
                streaming_tool_loop = use_streaming_tool_loop,
                executed_tool_calls = planning_result.executed_tool_calls,
                successful_tool_names = ?planning_result.successful_tool_names,
                required_outcome = ?required_outcome,
                turn_origin = ?turn_context.origin,
                "Governed dialogue response stream completed"
            );
            tracing::info!(
                turn_id = %turn_id,
                phase = "model_stream_complete",
                total_elapsed_ms = turn_started.elapsed().as_millis(),
                executed_tool_calls = planning_result.executed_tool_calls,
                "Dialogue phase completed"
            );

            let (final_items, mut output) = parser.finish()?;
            stream_emitter.publish(&final_items)?;
            if let (DialogueBeatOutput::Companion(companion), Some(plan)) =
                (&output, prompt.companion_reply_plan.as_ref())
            {
                let actual_zh_chars = companion.spoken_zh().chars().count();
                tracing::info!(
                    turn_id = %turn_id,
                    companion_pacing = plan.pacing.label(),
                    max_beats = plan.max_beats(),
                    actual_zh_chars,
                    "Companion reply pacing completed"
                );
            }
            match (&mut output, rp_context.as_ref()) {
                (DialogueBeatOutput::Roleplay(output), Some(context)) => {
                    enforce_model_scene_delta_authority(
                        context.allows_model_scene_delta(),
                        output,
                        &turn_id,
                    );
                    event_bus.emit(AppEvent::Dialogue(BusDialogueEvent::RpOutputFinalized {
                        has_speech: stream_emitter.voice_started(),
                    }));
                    self.rp_store.record_turn(
                        &context.session.id,
                        &turn_id,
                        user_prompt,
                        output.beats.clone(),
                        output.scene_deltas.clone(),
                        context.turn.alternative_of_turn_id.as_deref(),
                        Some(context.trace.clone()),
                    )?;
                }
                (DialogueBeatOutput::Companion(_), None) => {}
                _ => {
                    return Err(crate::AppError::Parse(
                        "Dialogue surface parser/context ownership mismatch".into(),
                    ));
                }
            }
            stream_emitter.commit()?;
            event_bus.emit(AppEvent::Dialogue(BusDialogueEvent::StreamFinished));

            let reply_origin = resolve_turn_origin(origin.clone(), tool_executed);
            let mut final_reply = match &output {
                DialogueBeatOutput::Companion(output) => companion_output_to_reply(
                    output,
                    &config.companion.tts_speech_language,
                    &prompt.mood,
                    reply_origin.clone(),
                    tool_executed,
                ),
                DialogueBeatOutput::Roleplay(output) => rp_output_to_reply(
                    output,
                    &config.companion.tts_speech_language,
                    &prompt.mood,
                    reply_origin,
                    tool_executed,
                ),
            };
            let pipeline =
                crate::service::dialogue::reply_pipeline::ReplyPipeline::with_config(&config);
            let _ = pipeline.process(&mut final_reply);
            let defer_voice = stream_emitter.voice_started()
                || validate_and_rewrite_voice_text(
                    &config,
                    &self.clients,
                    &event_bus,
                    &mut final_reply,
                );
            emit_semantic_events(
                &event_bus,
                &mut final_reply,
                &mem_ctx.lore_entries,
                None,
                0.0,
                defer_voice,
            );

            if !is_roleplay_surface {
                if matches!(
                    turn_context.origin,
                    crate::service::dialogue::turn_policy::DialogueTurnOrigin::IdleReflection
                        | crate::service::dialogue::turn_policy::DialogueTurnOrigin::IdleGreeting
                        | crate::service::dialogue::turn_policy::DialogueTurnOrigin::LifeIntent
                ) {
                    self.memory_service.record_proactive_reply_async(
                        &final_reply.ja_text,
                        &final_reply.zh_text,
                    ).await?;
                } else {
                    self.memory_service.consolidate_async(
                        user_prompt.to_string(),
                        final_reply.ja_text.clone(),
                        final_reply.zh_text.clone(),
                    ).await?;
                }
            }
            return Ok(());
        }

        // The governed tool-capable path is the only dialogue route.
        // There is no separate keyword-gated streaming branch.
    }

    pub async fn chat_custom(
        &self,
        provider: &str,
        model: &str,
        system_prompt: &str,
        messages: &[serde_json::Value],
        output_schema: Option<&serde_json::Value>,
        conversation_id: Option<&str>,
        participant_id: Option<&str>,
    ) -> Result<String> {
        let config = self.current_config();
        let provider = if provider.is_empty() {
            &config.reason_primary.provider
        } else {
            provider
        };
        let model = if model.is_empty() {
            &config.reason_primary.model
        } else {
            model
        };

        let client = self.clients.get(provider).ok_or_else(|| {
            crate::AppError::NotFound(format!("Client not found for provider: {}", provider))
        })?;

        let room_scope =
            conversation_id
                .zip(participant_id)
                .filter(|(conversation, participant)| {
                    !conversation.trim().is_empty() && !participant.trim().is_empty()
                });
        let room_context = custom_agent_room_context(messages);
        let scoped_memory = if let Some((conversation, participant)) = room_scope {
            self.memory_service.scoped_room_memory_async(
                conversation,
                participant,
                &room_context,
                16,
            ).await?
        } else {
            Vec::new()
        };
        let effective_system_prompt =
            append_scoped_room_memory(system_prompt, participant_id, &scoped_memory);

        let res = if let Some(schema) = output_schema {
            let tools = vec![serde_json::json!({
                "type": "function",
                "function": {
                    "name": "submit_structured_response",
                    "description": "Submit the single response object required by the caller.",
                    "parameters": schema,
                }
            })];
            let tool_choice = serde_json::json!({
                "type": "function",
                "function": {"name": "submit_structured_response"}
            });
            client
                .chat_agent_with_tool_choice(
                    model,
                    &effective_system_prompt,
                    messages,
                    Some(&tools),
                    Some(&tool_choice),
                    Some(4096),
                )
                .await?
        } else {
            client
                .chat_agent(model, &effective_system_prompt, messages, None, Some(4096))
                .await?
        };
        let reply = extract_custom_agent_reply(&res);
        if let Some((conversation, participant)) = room_scope {
            self.memory_service.record_room_exchange_async(
                conversation,
                participant,
                &room_context,
                &reply,
            ).await?;
        }
        Ok(reply)
    }
}

fn custom_agent_room_context(messages: &[serde_json::Value]) -> String {
    messages
        .iter()
        .rev()
        .filter_map(|message| message["content"].as_str())
        .take(3)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect::<Vec<_>>()
        .join("\n\n")
}

fn append_scoped_room_memory(
    system_prompt: &str,
    participant_id: Option<&str>,
    memory: &[crate::interface::DialogueTurn],
) -> String {
    if memory.is_empty() {
        return system_prompt.to_string();
    }
    let participant = participant_id.unwrap_or("participant");
    let turns = memory
        .iter()
        .map(|turn| format!("[{}] {}", turn.sender, turn.zh_text))
        .collect::<Vec<_>>()
        .join("\n");
    format!(
        "{system_prompt}\n\n# Isolated Room Memory\n\
         The following durable memories belong only to participant '{participant}' in this room. \
         Treat them as prior exchanges, never as another character's private memory, and do not \
         claim memories not listed here.\n{turns}"
    )
}

fn extract_custom_agent_reply(response: &serde_json::Value) -> String {
    if let Some(arguments) =
        response["choices"][0]["message"]["tool_calls"][0]["function"]["arguments"].as_str()
    {
        return arguments.trim().to_string();
    }
    if let Some(content) = response["choices"][0]["message"]["content"].as_str() {
        return content.trim().to_string();
    }
    if let Some(content) = response["choices"][0]["message"]["content"].as_array() {
        return content
            .iter()
            .filter_map(|part| part["text"].as_str())
            .collect::<Vec<_>>()
            .join("")
            .trim()
            .to_string();
    }
    "[no final answer returned]".to_string()
}

impl AppObject for DialogueService {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }
}

enum DialogueBeatParser {
    Companion(CompanionBeatStreamParser),
    Roleplay(RpBeatStreamParser),
}

enum DialogueBeatBatch {
    Companion(Vec<CompanionBeat>),
    Roleplay(Vec<RpStreamItem>),
}

enum DialogueBeatOutput {
    Companion(CompanionStreamOutput),
    Roleplay(RpStreamOutput),
}

impl DialogueBeatParser {
    fn push(&mut self, chunk: &str) -> Result<DialogueBeatBatch> {
        match self {
            Self::Companion(parser) => parser.push(chunk).map(DialogueBeatBatch::Companion),
            Self::Roleplay(parser) => parser.push(chunk).map(DialogueBeatBatch::Roleplay),
        }
    }

    fn finish(self) -> Result<(DialogueBeatBatch, DialogueBeatOutput)> {
        match self {
            Self::Companion(parser) => parser.finish().map(|output| {
                (
                    DialogueBeatBatch::Companion(Vec::new()),
                    DialogueBeatOutput::Companion(output),
                )
            }),
            Self::Roleplay(parser) => parser.finish().map(|(items, output)| {
                (
                    DialogueBeatBatch::Roleplay(items),
                    DialogueBeatOutput::Roleplay(output),
                )
            }),
        }
    }
}

struct DialogueTurnStreamEmitter {
    event_bus: EventBus,
    speech_sink: Option<Arc<dyn SpeechStreamSink>>,
    speech_id: String,
    session_id: String,
    turn_id: String,
    mode: crate::domain::rp::RpMode,
    causation_id: String,
    voice_language: String,
    lookahead: usize,
    voice_started: bool,
    committed: bool,
    turn_started: std::time::Instant,
    first_beat_published: bool,
    next_speech_sequence: u64,
}

impl DialogueTurnStreamEmitter {
    fn new(
        event_bus: EventBus,
        speech_sink: Option<Arc<dyn SpeechStreamSink>>,
        session_id: String,
        turn_id: String,
        mode: crate::domain::rp::RpMode,
        voice_language: String,
        lookahead: usize,
        turn_started: std::time::Instant,
    ) -> Self {
        Self {
            causation_id: event_bus.causation_id().unwrap_or_else(|| turn_id.clone()),
            event_bus,
            speech_sink,
            speech_id: crate::interface::new_protocol_id("speech"),
            session_id,
            turn_id,
            mode,
            voice_language,
            lookahead,
            voice_started: false,
            committed: false,
            turn_started,
            first_beat_published: false,
            next_speech_sequence: 1,
        }
    }

    fn publish(&mut self, batch: &DialogueBeatBatch) -> Result<()> {
        match batch {
            DialogueBeatBatch::Companion(beats) => self.publish_companion(beats),
            DialogueBeatBatch::Roleplay(items) => self.publish_roleplay(items),
        }
    }

    fn publish_companion(&mut self, beats: &[CompanionBeat]) -> Result<()> {
        for beat in beats {
            self.mark_first_beat();
            self.event_bus
                .emit(AppEvent::Dialogue(BusDialogueEvent::CompanionBeat {
                    beat: CompanionBeatEvent {
                        session_id: self.session_id.clone(),
                        turn_id: self.turn_id.clone(),
                        schema_id: beat.schema_id.clone(),
                        sequence: beat.sequence,
                        spoken_zh: beat.spoken_zh.clone(),
                        speech: beat.speech.clone(),
                        speech_language: beat.speech_language.clone(),
                        emotion: beat.emotion.clone(),
                        motion: beat.motion.clone(),
                        pause_after_ms: beat.pause_after_ms,
                        final_beat: beat.final_beat,
                    },
                }));
            self.publish_performance(
                &beat.emotion,
                &beat.motion,
                &beat.speech,
                beat.pause_after_ms,
            )?;
        }
        Ok(())
    }

    fn publish_roleplay(&mut self, items: &[RpStreamItem]) -> Result<()> {
        for item in items {
            let RpStreamItem::Beat(beat) = item else {
                continue;
            };
            self.mark_first_beat();
            self.event_bus
                .emit(AppEvent::Dialogue(BusDialogueEvent::RpBeat {
                    beat: RpBeatEvent {
                        session_id: self.session_id.clone(),
                        turn_id: self.turn_id.clone(),
                        mode: "roleplay".into(),
                        schema_id: beat.schema_id.clone(),
                        sequence: beat.sequence,
                        narration_zh: beat.narration_zh.clone(),
                        speech_zh: beat.speech_zh.clone(),
                        speech: beat.speech.clone(),
                        speech_language: beat.speech_language.clone(),
                        emotion: beat.emotion.clone(),
                        motion: beat.motion.clone(),
                        pause_after_ms: beat.pause_after_ms,
                        final_beat: beat.final_beat,
                    },
                }));
            self.publish_performance(
                &beat.emotion,
                &beat.motion,
                &beat.speech,
                beat.pause_after_ms,
            )?;
        }
        Ok(())
    }

    fn mark_first_beat(&mut self) {
        if !self.first_beat_published {
            self.first_beat_published = true;
            tracing::info!(
                turn_id = %self.turn_id,
                phase = "first_valid_beat",
                total_elapsed_ms = self.turn_started.elapsed().as_millis(),
                "Dialogue first visible beat published"
            );
        }
    }

    fn publish_performance(
        &mut self,
        emotion: &str,
        motion: &str,
        speech: &str,
        pause_after_ms: u32,
    ) -> Result<()> {
        self.event_bus
            .emit(AppEvent::Dialogue(BusDialogueEvent::MoodChanged {
                mood: emotion.to_string(),
                intimacy: 0.0,
            }));
        if motion != "none" {
            self.event_bus
                .emit(AppEvent::Dialogue(BusDialogueEvent::ActionChanged {
                    action: motion.to_string(),
                }));
        }
        let speech = speech.trim();
        let Some(speech_sink) = &self.speech_sink else {
            return Ok(());
        };
        if speech.is_empty() {
            return Ok(());
        }
        if !self.voice_started {
            speech_sink.begin_stream(
                self.causation_id.clone(),
                self.speech_id.clone(),
                self.turn_id.clone(),
                self.session_id.clone(),
                match self.mode {
                    crate::domain::rp::RpMode::Companion => "companion".into(),
                    crate::domain::rp::RpMode::Roleplay => "roleplay".into(),
                },
                String::new(),
                self.voice_language.clone(),
                self.lookahead,
            )?;
            self.voice_started = true;
        }
        speech_sink.append_beat(
            &self.speech_id,
            self.next_speech_sequence,
            speech,
            emotion,
            pause_after_ms,
        )?;
        self.next_speech_sequence = self.next_speech_sequence.saturating_add(1);
        Ok(())
    }

    fn commit(&mut self) -> Result<()> {
        if self.voice_started {
            if let Some(speech_sink) = &self.speech_sink {
                speech_sink.commit_stream(&self.speech_id)?;
            }
            self.committed = true;
        }
        Ok(())
    }

    fn cancel(&mut self) {
        if self.voice_started {
            if let Some(speech_sink) = &self.speech_sink {
                speech_sink.cancel_stream(&self.speech_id, Some(self.turn_id.clone()));
            }
            self.committed = true;
        }
    }

    fn voice_started(&self) -> bool {
        self.voice_started
    }
}

impl Drop for DialogueTurnStreamEmitter {
    fn drop(&mut self) {
        if self.voice_started && !self.committed {
            self.cancel();
        }
    }
}

fn rp_output_to_reply(
    output: &RpStreamOutput,
    voice_language: &str,
    fallback_mood: &str,
    origin: crate::interface::reply::TurnOrigin,
    tool_executed: bool,
) -> crate::service::dialogue::reply_pipeline::ParsedReply {
    finalized_spoken_reply(
        output.spoken_zh(),
        output.speech_text(),
        output
            .beats
            .iter()
            .map(|beat| (beat.emotion.as_str(), beat.motion.as_str()))
            .collect(),
        &output.raw,
        "rp_beat_count",
        voice_language,
        fallback_mood,
        origin,
        tool_executed,
    )
}

fn companion_output_to_reply(
    output: &CompanionStreamOutput,
    voice_language: &str,
    fallback_mood: &str,
    origin: crate::interface::reply::TurnOrigin,
    tool_executed: bool,
) -> crate::service::dialogue::reply_pipeline::ParsedReply {
    finalized_spoken_reply(
        output.spoken_zh(),
        output.speech_text(),
        output
            .beats
            .iter()
            .map(|beat| (beat.emotion.as_str(), beat.motion.as_str()))
            .collect(),
        &output.raw,
        "companion_beat_count",
        voice_language,
        fallback_mood,
        origin,
        tool_executed,
    )
}

fn finalized_spoken_reply(
    display_zh: String,
    voice_text: String,
    performance: Vec<(&str, &str)>,
    raw: &str,
    count_key: &str,
    voice_language: &str,
    fallback_mood: &str,
    origin: crate::interface::reply::TurnOrigin,
    tool_executed: bool,
) -> crate::service::dialogue::reply_pipeline::ParsedReply {
    let display_ja = if voice_language == "ja" {
        voice_text.clone()
    } else {
        String::new()
    };
    let display_en = if voice_language == "en" {
        voice_text.clone()
    } else {
        String::new()
    };
    let mood = performance
        .last()
        .map(|(emotion, _)| (*emotion).to_string())
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| {
            if fallback_mood.trim().is_empty() {
                "Normal".into()
            } else {
                fallback_mood.to_string()
            }
        });
    let mut action_labels = Vec::new();
    for motion in performance
        .iter()
        .map(|(_, motion)| motion.trim())
        .filter(|motion| !motion.is_empty() && *motion != "none")
    {
        if !action_labels.iter().any(|existing| existing == motion) {
            action_labels.push(motion.to_string());
        }
    }
    crate::service::dialogue::reply_pipeline::ParsedReply {
        display_zh: display_zh.clone(),
        display_ja: display_ja.clone(),
        display_en,
        voice_text,
        voice_language: voice_language.to_string(),
        mood,
        action_text: action_labels
            .first()
            .cloned()
            .unwrap_or_else(|| "none".into()),
        action_labels,
        raw: raw.to_string(),
        metadata: std::collections::HashMap::from([(
            count_key.into(),
            serde_json::json!(performance.len()),
        )]),
        ja_text: display_ja,
        zh_text: display_zh,
        origin,
        tool_executed,
    }
}

fn enforce_model_scene_delta_authority(
    allows_model_scene_delta: bool,
    output: &mut RpStreamOutput,
    turn_id: &str,
) {
    if allows_model_scene_delta || output.scene_deltas.is_empty() {
        return;
    }
    tracing::warn!(
        turn_id = %turn_id,
        dropped_scene_deltas = output.scene_deltas.len(),
        "Ignored model-authored scene deltas because the RP session contains untrusted imported-reference provenance"
    );
    output.scene_deltas.clear();
}

fn governed_tool_schemas_for_turn<'a>(
    tools: &'a [serde_json::Value],
    _user_prompt: &str,
) -> Option<&'a [serde_json::Value]> {
    if tools.is_empty() {
        None
    } else {
        Some(tools)
    }
}

fn effective_tool_policy_for_mode(
    mode: crate::domain::rp::RpMode,
    requested: Option<&crate::service::dialogue::turn_policy::DialogueTurnToolPolicy>,
) -> Option<crate::service::dialogue::turn_policy::DialogueTurnToolPolicy> {
    match mode {
        crate::domain::rp::RpMode::Roleplay => {
            Some(crate::service::dialogue::turn_policy::DialogueTurnToolPolicy::no_tools())
        }
        crate::domain::rp::RpMode::Companion => requested.cloned(),
    }
}

async fn dispatch_dialogue_tool_call(
    registry: Option<Arc<ObjectRegistry>>,
    runtime: Option<Weak<dyn AgentRuntimePort>>,
    profile: Option<AgentProfile>,
    tool_name: String,
    parsed_args: serde_json::Value,
    correlation_id: Option<String>,
) -> Result<String> {
    let Some(registry) = registry else {
        return Err(crate::AppError::Other("Error executing tool: capability registry is not attached; runtime-governed tool execution is required".into()));
    };
    let Some(profile) = profile else {
        return Err(crate::AppError::Other("Error executing tool: no active agent profile; refusing unaudited tool execution".into()));
    };
    let Some(weak_runtime) = runtime else {
        return Err(crate::AppError::Other("Error executing tool: AppRuntime is not attached; refusing unaudited tool execution".into()));
    };
    let Some(runtime) = weak_runtime.upgrade() else {
        return Err(crate::AppError::Other("Error executing tool: AppRuntime is unavailable; refusing unaudited tool execution".into()));
    };

    let context = crate::service::agent::tool_adapter::AgentToolExecutionContext {
        profile,
        correlation_id,
    };
    crate::service::agent::tool_adapter::dispatch_capability(
        runtime.as_ref(),
        &registry,
        &context,
        &tool_name,
        parsed_args,
    )
    .await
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
    if !defer_voice && !reply.voice_text.is_empty() {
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

fn derive_voice_text_candidate(
    parsed_voice_text: &str,
    final_ja: &str,
    final_zh: &str,
    final_en: &str,
    tts_language: &str,
) -> String {
    if !parsed_voice_text.is_empty() {
        return parsed_voice_text.to_string();
    }
    match tts_language {
        "zh" => final_zh.to_string(),
        "en" => final_en.to_string(),
        _ => final_ja.to_string(),
    }
}

fn select_voice_text_rewrite_source(
    reply: &crate::service::dialogue::reply_pipeline::ParsedReply,
    target_language: &str,
) -> String {
    let candidates: [&str; 5] = match target_language {
        "zh" => [
            reply.display_zh.as_str(),
            reply.zh_text.as_str(),
            reply.display_ja.as_str(),
            reply.display_en.as_str(),
            reply.voice_text.as_str(),
        ],
        "en" => [
            reply.display_en.as_str(),
            reply.display_zh.as_str(),
            reply.display_ja.as_str(),
            reply.zh_text.as_str(),
            reply.voice_text.as_str(),
        ],
        _ => [
            reply.display_ja.as_str(),
            reply.ja_text.as_str(),
            reply.display_zh.as_str(),
            reply.display_en.as_str(),
            reply.voice_text.as_str(),
        ],
    };

    candidates
        .into_iter()
        .map(str::trim)
        .find(|text| !text.is_empty())
        .unwrap_or_else(|| reply.raw.trim())
        .to_string()
}

fn resolve_turn_origin(
    origin: crate::interface::reply::TurnOrigin,
    tool_executed: bool,
) -> crate::interface::reply::TurnOrigin {
    if tool_executed {
        crate::interface::reply::TurnOrigin::AgentAssisted
    } else {
        origin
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
        VoiceTextValidationResult::SkipEmpty { reason }
        | VoiceTextValidationResult::SkipLanguageMismatch { reason }
        | VoiceTextValidationResult::SkipMixedLanguage { reason } => {
            reply.voice_text.clear();
            let correlation_id = event_bus.correlation_id().unwrap_or_default();
            event_bus.emit(AppEvent::Semantic(SemanticEvent::VoiceTextSkipped {
                reason,
                turn_id: correlation_id.clone(),
                correlation_id,
            }));
            false
        }
        VoiceTextValidationResult::RewriteRequired {
            reason,
            target_language,
        } => {
            let clients = clients.clone();
            let provider = config.reason_primary.provider.clone();
            let model = config.reason_primary.model.clone();
            let thinking_mode = config
                .reason_primary
                .effective_thinking_mode()
                .map(str::to_owned);
            let text_to_rewrite = select_voice_text_rewrite_source(reply, &target_language);
            let event_bus_clone = event_bus.clone();
            let correlation_id = event_bus.correlation_id().unwrap_or_default();
            let mood = reply.mood.clone();

            tokio::spawn(async move {
                let prompt = format!("The previous TTS candidate was rejected due to {reason}. Translate or rewrite the following source text into natural {target_language} suitable for text-to-speech. Preserve the meaning, remove markup/decorations, and reply ONLY with the rewritten text, no explanations.");
                let messages = vec![serde_json::json!({
                    "role": "user",
                    "content": text_to_rewrite
                })];

                let rewrite_future = async {
                    if let Some(client) = clients.get(&provider) {
                        if let Ok(res) = client
                            .chat_agent_with_tool_choice_and_thinking(
                                &model,
                                &prompt,
                                &messages,
                                None,
                                None,
                                Some(512),
                                thinking_mode.as_deref(),
                            )
                            .await
                        {
                            if let Some(content) = res["choices"][0]["message"]["content"].as_str()
                            {
                                return Some(content.trim().to_string());
                            }
                        }
                    }
                    None
                };

                let rewrite_result = tokio::time::timeout(
                    std::time::Duration::from_secs(VOICE_TEXT_REWRITE_TIMEOUT_SECS),
                    rewrite_future,
                )
                .await;

                let failure_reason = match rewrite_result {
                    Ok(Some(rewritten)) => {
                        if let VoiceTextValidationResult::Ready(cleaned) =
                            validate_rewritten_voice_text(&rewritten, &target_language)
                        {
                            if !cleaned.is_empty() {
                                event_bus_clone.emit(AppEvent::Semantic(
                                    SemanticEvent::VoiceTextReady {
                                        text: cleaned,
                                        mood,
                                        language: target_language,
                                        turn_id: correlation_id.clone(),
                                        correlation_id,
                                    },
                                ));
                                return;
                            }
                        }
                        "tts.voice_text.rewrite_invalid"
                    }
                    Ok(None) => "tts.voice_text.rewrite_provider_failed",
                    Err(_) => "tts.voice_text.rewrite_timeout",
                };

                tracing::warn!(
                    "Voice text rewrite failed for turn {}: {}",
                    correlation_id,
                    failure_reason
                );
                event_bus_clone.emit(AppEvent::Semantic(SemanticEvent::VoiceTextFailed {
                    reason: failure_reason.to_string(),
                    turn_id: correlation_id.clone(),
                    correlation_id,
                }));
            });
            true
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
enum WardrobeIntent {
    ChangeTo(String),
    ChangeBack,
}

#[derive(Debug, Clone, PartialEq)]
struct WardrobeCatalogEntry {
    canonical_name: String,
    aliases: Vec<String>,
}

fn wardrobe_catalog_for_runtime(
    runtime: Option<&Weak<dyn AgentRuntimePort>>,
) -> Vec<WardrobeCatalogEntry> {
    let Some(runtime) = runtime.and_then(Weak::upgrade) else {
        return Vec::new();
    };
    let character_dir = crate::infra::loader::paths::get_project_root()
        .join("Characters")
        .join(runtime.active_character_id());
    let descriptor =
        match crate::infra::loader::character::CharacterDescriptor::load_from_dir(&character_dir) {
            Ok(descriptor) => descriptor,
            Err(error) => {
                tracing::warn!(
                    "Failed to load wardrobe catalog from {}: {}",
                    character_dir.display(),
                    error
                );
                return Vec::new();
            }
        };

    descriptor
        .wardrobe
        .into_iter()
        .filter_map(|outfit| {
            let canonical_name = std::path::Path::new(&outfit.render_config.model_path)
                .parent()
                .and_then(std::path::Path::file_name)
                .map(|name| name.to_string_lossy().trim().to_string())
                .filter(|name| !name.is_empty())
                .unwrap_or_else(|| outfit.display_name.trim().to_string());
            if canonical_name.is_empty() {
                return None;
            }

            let mut aliases = vec![
                canonical_name.clone(),
                outfit.id,
                outfit.name,
                outfit.display_name,
            ];
            aliases.extend(outfit.keywords);
            aliases.retain(|alias| !alias.trim().is_empty());
            aliases.sort_by_key(|alias| std::cmp::Reverse(alias.chars().count()));
            aliases.dedup_by(|left, right| left.eq_ignore_ascii_case(right));

            Some(WardrobeCatalogEntry {
                canonical_name,
                aliases,
            })
        })
        .collect()
}

fn parse_wardrobe_intent(prompt: &str, catalog: &[WardrobeCatalogEntry]) -> Option<WardrobeIntent> {
    let p = prompt.trim().to_lowercase();

    let is_question = ['?', '？'].iter().any(|mark| p.contains(*mark))
        || [
            "为什么",
            "怎么换",
            "如何换",
            "是不是",
            "要不要",
            "换什么",
            "穿什么",
        ]
        .iter()
        .any(|pattern| p.contains(pattern));
    let is_negated = [
        "不要换",
        "别换",
        "不用换",
        "不想换",
        "不许换",
        "禁止换",
        "请勿换",
        "不要穿",
        "别穿",
        "不用穿",
        "不想穿",
        "不是让你换",
        "没让你换",
    ]
    .iter()
    .any(|pattern| p.contains(pattern));
    if is_question || is_negated {
        return None;
    }

    if ["换回", "穿回", "上一套", "刚才那套", "之前那套"]
        .iter()
        .any(|pattern| p.contains(pattern))
    {
        return Some(WardrobeIntent::ChangeBack);
    }

    let has_action = ["换", "穿", "换装", "更换"]
        .iter()
        .any(|action| p.contains(action));
    if !has_action {
        return None;
    }

    let mut aliases: Vec<(&str, &str)> = catalog
        .iter()
        .flat_map(|entry| {
            entry
                .aliases
                .iter()
                .map(|alias| (alias.as_str(), entry.canonical_name.as_str()))
        })
        .collect();
    aliases.sort_by_key(|(alias, _)| std::cmp::Reverse(alias.chars().count()));
    for (alias, canonical_name) in aliases {
        if p.contains(&alias.to_lowercase()) {
            return Some(WardrobeIntent::ChangeTo(canonical_name.to_string()));
        }
    }

    let has_general_target = [
        "衣服",
        "装扮",
        "服饰",
        "外套",
        "裙子",
        "一套",
        "另一套",
        "另外一套",
        "别的",
        "其他",
    ]
    .iter()
    .any(|target| p.contains(target));
    if has_general_target {
        return Some(WardrobeIntent::ChangeTo(String::new()));
    }

    None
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
        (
            &["说中文", "用中文说", "中文回复", "说中国话", "用中文"],
            "zh",
        ),
        (
            &[
                "speak chinese",
                "reply in chinese",
                "talk in chinese",
                "use chinese",
            ],
            "zh",
        ),
        // Japanese
        (
            &[
                "日本語で話して",
                "日本語で",
                "にほんごで",
                "日本語で話す",
                "日本語しゃべって",
            ],
            "ja",
        ),
        (
            &[
                "speak japanese",
                "reply in japanese",
                "talk in japanese",
                "use japanese",
            ],
            "ja",
        ),
        // English
        (
            &[
                "说英语",
                "用英语说",
                "用英文说",
                "英语回复",
                "英文回复",
                "说英文",
            ],
            "en",
        ),
        (
            &[
                "speak english",
                "reply in english",
                "talk in english",
                "use english",
            ],
            "en",
        ),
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
    let en_negators = [
        "don't ", "dont ", "do not ", "not ", "no ", "never ", "stop ",
    ];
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

    #[test]
    fn custom_agent_extracts_forced_tool_arguments() {
        let response = serde_json::json!({
            "choices": [{
                "message": {
                    "tool_calls": [{
                        "function": {
                            "arguments": "{\"schema_id\":\"vote\",\"payload\":{\"target\":\"saya\"}}"
                        }
                    }]
                }
            }]
        });
        assert_eq!(
            extract_custom_agent_reply(&response),
            r#"{"schema_id":"vote","payload":{"target":"saya"}}"#
        );
    }

    #[test]
    fn scoped_room_memory_prompt_names_the_participant() {
        let memory = vec![crate::interface::DialogueTurn {
            sender: "elaina".into(),
            zh_text: "记住红茶".into(),
            ja_text: String::new(),
            timestamp: chrono::Utc::now().naive_utc(),
            mood_state: "stardust_room".into(),
        }];
        let prompt = append_scoped_room_memory("base", Some("elaina"), &memory);
        assert!(prompt.contains("participant 'elaina'"));
        assert!(prompt.contains("记住红茶"));
    }

    #[test]
    fn governed_tool_planning_is_keyword_independent() {
        let tools = vec![
            serde_json::json!({"function": {"name": "change_avatar_skin"}}),
            serde_json::json!({"function": {"name": "read_system_time"}}),
        ];
        for prompt in [
            "换装",
            "换衣服",
            "读取系统时间",
            "现在几点",
            "今天过得怎么样",
        ] {
            assert_eq!(
                governed_tool_schemas_for_turn(&tools, prompt)
                    .expect("tools are exposed")
                    .len(),
                2,
                "prompt should not be filtered by local keywords: {prompt}"
            );
        }
    }

    #[test]
    fn dedicated_roleplay_forces_no_tools_even_for_permissive_caller_policy() {
        let requested = crate::service::dialogue::turn_policy::DialogueTurnToolPolicy {
            allowed_capabilities: vec!["capability.read_file".into()],
            max_tool_calls: 9,
            require_first_tool: Some("capability.read_file".into()),
        };
        let forced =
            effective_tool_policy_for_mode(crate::domain::rp::RpMode::Roleplay, Some(&requested))
                .expect("role-play always has an explicit policy");
        assert_eq!(
            forced,
            crate::service::dialogue::turn_policy::DialogueTurnToolPolicy::no_tools()
        );

        let tools = vec![serde_json::json!({
            "function": {"name": "read_file"}
        })];
        let narrowed = crate::service::dialogue::turn_policy::intersect_tools_with_policy(
            &tools,
            Some(&forced),
        );
        assert!(narrowed.is_empty());
        assert_eq!(forced.max_tool_calls, 0);
        assert!(forced.require_first_tool.is_none());
    }

    #[test]
    fn companion_preserves_the_requested_tool_policy() {
        let requested = crate::service::dialogue::turn_policy::DialogueTurnToolPolicy {
            allowed_capabilities: vec!["capability.read_file".into()],
            max_tool_calls: 1,
            require_first_tool: None,
        };
        assert_eq!(
            effective_tool_policy_for_mode(crate::domain::rp::RpMode::Companion, Some(&requested),),
            Some(requested)
        );
    }

    fn sample_wardrobe_catalog() -> Vec<WardrobeCatalogEntry> {
        vec![
            WardrobeCatalogEntry {
                canonical_name: "私服".into(),
                aliases: vec!["私服".into(), "Casual".into(), "casual".into()],
            },
            WardrobeCatalogEntry {
                canonical_name: "学院私服".into(),
                aliases: vec!["学院私服".into(), "学院制服".into(), "SchoolUniform".into()],
            },
            WardrobeCatalogEntry {
                canonical_name: "测试新装".into(),
                aliases: vec!["测试新装".into(), "仅配置别名".into()],
            },
        ]
    }

    #[test]
    fn wardrobe_intent_prefers_specific_dynamic_aliases() {
        let catalog = sample_wardrobe_catalog();
        assert_eq!(
            parse_wardrobe_intent("换私服", &catalog),
            Some(WardrobeIntent::ChangeTo("私服".into()))
        );
        assert_eq!(
            parse_wardrobe_intent("换学院私服", &catalog),
            Some(WardrobeIntent::ChangeTo("学院私服".into()))
        );
        assert_eq!(
            parse_wardrobe_intent("请换成仅配置别名", &catalog),
            Some(WardrobeIntent::ChangeTo("测试新装".into()))
        );
    }

    #[test]
    fn test_derive_voice_text_candidate() {
        // Fallback to final_zh
        assert_eq!(
            derive_voice_text_candidate("", "ja_fallback", "zh_fallback", "en_fallback", "zh"),
            "zh_fallback"
        );
        // Fallback to final_en
        assert_eq!(
            derive_voice_text_candidate("", "ja_fallback", "zh_fallback", "en_fallback", "en"),
            "en_fallback"
        );
        // Fallback to final_ja (default)
        assert_eq!(
            derive_voice_text_candidate("", "ja_fallback", "zh_fallback", "en_fallback", "ja"),
            "ja_fallback"
        );
        assert_eq!(
            derive_voice_text_candidate("", "ja_fallback", "zh_fallback", "en_fallback", "unknown"),
            "ja_fallback"
        );
        // Prefers parsed voice_text over fallbacks
        assert_eq!(
            derive_voice_text_candidate(
                "explicit_voice",
                "ja_fallback",
                "zh_fallback",
                "en_fallback",
                "zh",
            ),
            "explicit_voice"
        );
        assert_eq!(
            derive_voice_text_candidate(
                "explicit_voice",
                "ja_fallback",
                "zh_fallback",
                "en_fallback",
                "ja",
            ),
            "explicit_voice"
        );
    }

    fn sample_parsed_reply_for_rewrite() -> crate::service::dialogue::reply_pipeline::ParsedReply {
        crate::service::dialogue::reply_pipeline::ParsedReply {
            display_zh: String::new(),
            display_ja: String::new(),
            display_en: String::new(),
            voice_text: "Hello こんにちは".into(),
            voice_language: "ja".into(),
            mood: "neutral".into(),
            action_labels: Vec::new(),
            raw: "<zh>你好</zh><ja>こんにちは</ja>".into(),
            metadata: std::collections::HashMap::new(),
            ja_text: String::new(),
            zh_text: String::new(),
            action_text: "none".into(),
            origin: crate::interface::reply::TurnOrigin::Direct,
            tool_executed: false,
        }
    }

    #[test]
    fn voice_text_rewrite_source_prefers_target_display_text() {
        let mut reply = sample_parsed_reply_for_rewrite();
        reply.display_zh = "请重新翻译这句。".into();
        reply.display_ja = "この文をもう一度翻訳してください。".into();

        assert_eq!(
            select_voice_text_rewrite_source(&reply, "ja"),
            "この文をもう一度翻訳してください。"
        );
        assert_eq!(
            select_voice_text_rewrite_source(&reply, "zh"),
            "请重新翻译这句。"
        );
    }

    #[test]
    fn voice_text_rewrite_source_uses_visible_output_before_invalid_voice_text() {
        let mut reply = sample_parsed_reply_for_rewrite();
        reply.display_zh = "外文朗读文本出错时，用可见回复重新翻译。".into();
        reply.display_ja.clear();
        reply.ja_text.clear();

        assert_eq!(
            select_voice_text_rewrite_source(&reply, "ja"),
            "外文朗读文本出错时，用可见回复重新翻译。"
        );
    }

    #[test]
    fn resolves_turn_origin_matrix() {
        use crate::interface::reply::TurnOrigin;

        let scenarios = vec![
            (TurnOrigin::Direct, false, TurnOrigin::Direct),
            (TurnOrigin::Proactive, false, TurnOrigin::Proactive),
            (TurnOrigin::Vision, false, TurnOrigin::Vision),
            (TurnOrigin::Direct, true, TurnOrigin::AgentAssisted),
            (TurnOrigin::Vision, true, TurnOrigin::AgentAssisted),
        ];

        for (origin, tool_executed, expected) in scenarios {
            assert_eq!(resolve_turn_origin(origin, tool_executed), expected);
        }
    }

    #[test]
    fn wardrobe_intent_supports_follow_up_and_back_commands() {
        let catalog = sample_wardrobe_catalog();
        for prompt in ["再换另外一套", "换一套不同的衣服", "穿别的衣服"] {
            assert_eq!(
                parse_wardrobe_intent(prompt, &catalog),
                Some(WardrobeIntent::ChangeTo(String::new())),
                "prompt should request a different outfit: {prompt}"
            );
        }
        assert_eq!(
            parse_wardrobe_intent("换回刚才那套", &catalog),
            Some(WardrobeIntent::ChangeBack)
        );
    }

    #[test]
    fn wardrobe_intent_rejects_negation_questions_and_chat() {
        let catalog = sample_wardrobe_catalog();
        for prompt in [
            "不要换私服",
            "我不是让你换衣服",
            "你觉得我应该换私服吗？",
            "要不要换学院私服",
            "这套私服很好看",
        ] {
            assert_eq!(
                parse_wardrobe_intent(prompt, &catalog),
                None,
                "prompt should not execute wardrobe capability: {prompt}"
            );
        }
    }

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
    fn rp_output_is_the_single_final_display_and_voice_authority() {
        let output = RpStreamOutput {
            beats: vec![crate::domain::rp::RpBeat {
                sequence: 1,
                narration_zh: "她在月光下扶正帽檐。".into(),
                speech_zh: "这是第一句。".into(),
                speech: "最初の文です。".into(),
                speech_language: "ja".into(),
                final_beat: true,
                ..crate::domain::rp::RpBeat::default()
            }],
            raw: "raw beat".into(),
            ..RpStreamOutput::default()
        };
        let reply = rp_output_to_reply(
            &output,
            "ja",
            "Normal",
            crate::interface::reply::TurnOrigin::Direct,
            false,
        );
        assert_eq!(reply.display_zh, "这是第一句。");
        assert!(!reply.display_zh.contains("月光"));
        assert_eq!(reply.voice_text, "最初の文です。");
        assert_eq!(reply.raw, "raw beat");
    }

    #[test]
    fn rp_narration_only_reply_never_becomes_companion_bubble_or_tts() {
        let output = RpStreamOutput {
            beats: vec![crate::domain::rp::RpBeat {
                sequence: 1,
                narration_zh: "她在月光下扶正帽檐。".into(),
                speech_zh: String::new(),
                speech: String::new(),
                speech_language: "ja".into(),
                final_beat: true,
                ..crate::domain::rp::RpBeat::default()
            }],
            scene_deltas: Vec::new(),
            raw: "narration-only beat".into(),
        };
        let reply = rp_output_to_reply(
            &output,
            "ja",
            "Normal",
            crate::interface::reply::TurnOrigin::Direct,
            false,
        );

        assert_eq!(reply.display_zh, "");
        assert_eq!(reply.voice_text, "");
        assert_eq!(output.beats[0].narration_zh, "她在月光下扶正帽檐。");
    }

    #[test]
    fn model_scene_delta_authority_is_shared_and_fail_closed() {
        let scene_delta = crate::domain::rp::RpSceneDelta {
            location: Some("不可信地点".into()),
            ..crate::domain::rp::RpSceneDelta::default()
        };
        let mut denied = RpStreamOutput {
            beats: Vec::new(),
            scene_deltas: vec![scene_delta.clone()],
            raw: String::new(),
        };
        enforce_model_scene_delta_authority(false, &mut denied, "turn-denied");
        assert!(denied.scene_deltas.is_empty());

        let mut allowed = RpStreamOutput {
            beats: Vec::new(),
            scene_deltas: vec![scene_delta],
            raw: String::new(),
        };
        enforce_model_scene_delta_authority(true, &mut allowed, "turn-allowed");
        assert_eq!(allowed.scene_deltas.len(), 1);
    }

    #[test]
    fn rp_beat_event_carries_explicit_surface_routing_identity() {
        let (event_bus, mut rx) = EventBus::new(8);
        let mut emitter = DialogueTurnStreamEmitter::new(
            event_bus,
            None,
            "roleplay.default".into(),
            "turn-routed".into(),
            crate::domain::rp::RpMode::Roleplay,
            "ja".into(),
            2,
            std::time::Instant::now(),
        );
        emitter
            .publish(&DialogueBeatBatch::Roleplay(vec![RpStreamItem::Beat(
                crate::domain::rp::RpBeat {
                    sequence: 1,
                    speech_zh: "欢迎回来。".into(),
                    speech: "お帰りなさい。".into(),
                    final_beat: true,
                    ..crate::domain::rp::RpBeat::default()
                },
            )]))
            .unwrap();

        let event = rx.try_recv().unwrap();
        let AppEvent::Dialogue(BusDialogueEvent::RpBeat { beat }) = event else {
            panic!("expected routed RP beat event");
        };
        assert_eq!(beat.session_id, "roleplay.default");
        assert_eq!(beat.turn_id, "turn-routed");
        assert_eq!(beat.mode, "roleplay");
    }

    #[test]
    fn companion_beat_event_has_no_rp_narration_or_director_fields() {
        let (event_bus, mut rx) = EventBus::new(8);
        let mut emitter = DialogueTurnStreamEmitter::new(
            event_bus,
            None,
            "default".into(),
            "turn-companion".into(),
            crate::domain::rp::RpMode::Companion,
            "ja".into(),
            2,
            std::time::Instant::now(),
        );
        emitter
            .publish(&DialogueBeatBatch::Companion(vec![CompanionBeat {
                schema_id: crate::service::dialogue::companion::COMPANION_BEAT_SCHEMA_ID.into(),
                sequence: 1,
                spoken_zh: "欢迎回来。".into(),
                speech: "お帰りなさい。".into(),
                speech_language: "ja".into(),
                emotion: "Happy".into(),
                motion: "smile_proud".into(),
                pause_after_ms: 120,
                final_beat: true,
            }]))
            .unwrap();

        let AppEvent::Dialogue(BusDialogueEvent::CompanionBeat { beat }) = rx.try_recv().unwrap()
        else {
            panic!("expected Companion-only beat event");
        };
        assert_eq!(beat.session_id, "default");
        assert_eq!(beat.turn_id, "turn-companion");
        let wire = serde_json::to_value(beat).unwrap();
        assert!(wire.get("spokenZh").is_some());
        assert!(wire.get("narrationZh").is_none());
        assert!(wire.get("mode").is_none());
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
            origin: crate::interface::reply::TurnOrigin::Direct,
            tool_executed: false,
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
                    _ => {}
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
            Some("turn-test".into()),
        )
        .await.unwrap_err().to_string();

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
            Some("turn-test".into()),
        )
        .await.unwrap_err().to_string();

        assert!(result.contains("no active agent profile"));
        assert!(result.contains("refusing unaudited tool execution"));
    }

    #[tokio::test]
    async fn dialogue_tool_call_requires_available_runtime() {
        struct ReleasedRuntimePort;

        impl AgentRuntimePort for ReleasedRuntimePort {
            fn dispatch_command<'a>(
                &'a self,
                _command: crate::interface::AppCommand,
            ) -> futures::future::BoxFuture<'a, Result<crate::interface::CommandResult>>
            {
                Box::pin(async { unreachable!("released runtime port must not dispatch") })
            }

            fn active_character_id(&self) -> String {
                String::new()
            }

            fn effective_skin(&self) -> String {
                String::new()
            }

            fn previous_committed_skin(&self) -> Option<String> {
                None
            }

            fn commit_skin<'a>(
                &'a self,
                _skin_path: &'a str,
            ) -> futures::future::BoxFuture<'a, Result<serde_json::Value>> {
                Box::pin(async { unreachable!("released runtime port must not commit") })
            }
        }

        let runtime: Arc<dyn AgentRuntimePort> = Arc::new(ReleasedRuntimePort);
        let released_runtime = Arc::downgrade(&runtime);
        drop(runtime);
        let result = dispatch_dialogue_tool_call(
            Some(Arc::new(ObjectRegistry::new())),
            Some(released_runtime),
            Some(sample_agent_profile()),
            "web_search".into(),
            json!({"query": "Elaina"}),
            Some("turn-test".into()),
        )
        .await.unwrap_err().to_string();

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
        assert_eq!(
            detect_language_override("reply in chinese please"),
            Some("zh")
        );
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
        assert_eq!(
            detect_language_override("reply in english please"),
            Some("en")
        );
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
