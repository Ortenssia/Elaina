use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock, Weak};

use futures::future::BoxFuture;
use futures::StreamExt;
use tracing::Instrument;

use super::intent_policy::{
    detect_language_override, direct_routes_allowed, parse_volume_intent, parse_wardrobe_intent,
    VolumeIntent, WardrobeCatalogEntry, WardrobeIntent,
};
use crate::domain::expression_resolver::ExpressionResolver;
use crate::domain::life::presentation::CompanionStateSnapshot;
use crate::infra::database::models::LoreEntry;
use crate::infra::loader::config::{load_runtime_config, RuntimeConfig};
use crate::infra::loader::paths::get_config_dir;
use crate::infra::providers::client_factory::build_clients;
use crate::interface::bus::EventBus;
use crate::interface::character::CharacterObject;
use crate::interface::event_types::{
    AppEvent, CompanionBeatEvent, DialogueEvent as BusDialogueEvent,
};
use crate::interface::registry::ObjectRegistry;
use crate::interface::{
    AgentProfile, AgentProfileStore, AgentRuntimePort, AppObject, ObjectMetadata, ObjectType,
    SemanticEvent, SpeechStreamSink,
};
use crate::service::dialogue::companion_stream::{
    CompanionBeat, CompanionBeatStreamParser, CompanionStreamOutput,
};
use crate::service::dialogue::prompt_builder::{
    build_dialogue_prompt_with_life_state, context_source_trace,
};
use crate::service::dialogue::stream_runner::stream_agent_chat_with_route;
use crate::service::memory::MemoryService;
use crate::service::speech::owned_stream::validated_stream_speech;
use crate::Result;

const VOICE_TEXT_REWRITE_TIMEOUT_SECS: u64 = 20;

pub struct LumosDialogueService {
    metadata: ObjectMetadata,
    config: Arc<RwLock<RuntimeConfig>>,
    system_prompt: String,
    memory_service: Arc<MemoryService>,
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
    speech_stream_sink: std::sync::RwLock<Option<Weak<dyn SpeechStreamSink>>>,
    speech_streaming_enabled: AtomicBool,
    discovery_memory:
        std::sync::RwLock<Option<Arc<crate::infra::database::agent_memory::AgentMemoryStore>>>,
    offline_travel_bridge: Arc<RwLock<Option<crate::domain::life::state::OfflineTravelBridge>>>,
}

impl LumosDialogueService {
    fn record_companion_turn(&self, turn_id: &str, text: &str) {
        if let Some(runtime) = self.runtime.as_ref().and_then(Weak::upgrade) {
            if let Err(error) = runtime.record_companion_turn(turn_id, text) {
                tracing::warn!("Failed to record Companion user turn: {error}");
            }
        }
    }

    fn current_companion_state(&self) -> Option<CompanionStateSnapshot> {
        let runtime = self.runtime.as_ref()?.upgrade()?;
        match runtime.companion_state() {
            Ok(value) if value.is_null() => None,
            Ok(value) => match serde_json::from_value(value) {
                Ok(state) => Some(state),
                Err(error) => {
                    tracing::warn!("Invalid Companion state projection: {error}");
                    None
                }
            },
            Err(error) => {
                tracing::warn!("Companion state unavailable: {error}");
                None
            }
        }
    }

    pub fn new(
        config: RuntimeConfig,
        system_prompt: String,
        memory_service: Arc<MemoryService>,
    ) -> Self {
        Self::new_shared(Arc::new(RwLock::new(config)), system_prompt, memory_service)
    }

    pub fn new_shared(
        config: Arc<RwLock<RuntimeConfig>>,
        system_prompt: String,
        memory_service: Arc<MemoryService>,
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
            registry: None,
            agent_profile_store: None,
            runtime: None,
            speech_stream_sink: std::sync::RwLock::new(None),
            speech_streaming_enabled: AtomicBool::new(true),
            discovery_memory: std::sync::RwLock::new(None),
            offline_travel_bridge: Arc::new(RwLock::new(None)),
        }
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

    /// Reset the cancellation flag before starting a new streaming operation.

    /// Check whether cancellation has been requested.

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
    fn effective_persona_prompt(&self) -> String {
        let prompt = if let Some(weak_runtime) = self.runtime.as_ref() {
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

        prompt
    }

    /// Lumos alone may receive autonomous real-world discovery guidance.
    fn effective_system_prompt(&self) -> String {
        let mut prompt = self.effective_persona_prompt();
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

    pub async fn chat_custom(
        &self,
        provider: &str,
        model: &str,
        prompt: &str,
        messages: &[serde_json::Value],
        schema: Option<&serde_json::Value>,
        conversation: Option<&str>,
        participant: Option<&str>,
    ) -> Result<String> {
        if conversation.is_some() || participant.is_some() {
            return Err(crate::AppError::Unsupported(
                "Room requests belong to Stardust".into(),
            ));
        }
        let config = self.current_config();
        let mut route = config.reason_primary.clone();
        if !provider.is_empty() {
            route.provider = provider.into();
        }
        if !model.is_empty() {
            route.model = model.into();
        }
        crate::service::model_execution::custom_chat(
            &build_clients(&config),
            &route,
            prompt,
            messages,
            schema,
        )
        .await
    }

    // ── Non-streaming validated beat reply ─────────────────────

    pub async fn reply(
        &self,
        user_prompt: &str,
        vision_context: &str,
        audio_context: &str,
    ) -> Result<crate::service::dialogue::reply_pipeline::ParsedReply> {
        let config = self.current_config();
        let clients = build_clients(&config);
        let system_prompt = self.effective_system_prompt();
        self.record_companion_turn(&crate::interface::new_protocol_id("turn"), user_prompt);
        let mem_ctx = self.memory_service.get_memory_context(user_prompt).await?;
        let life_state = self.current_companion_state();
        let prompt = build_dialogue_prompt_with_life_state(
            &config,
            &system_prompt,
            &mem_ctx,
            user_prompt,
            vision_context,
            audio_context,
            life_state.as_ref(),
        );
        let prompt = match self
            .runtime
            .as_ref()
            .and_then(|weak| weak.upgrade())
            .map(|runtime| runtime.handbook_context(user_prompt))
            .transpose()
        {
            Ok(Some(reference)) => prompt.with_handbook_reference(&reference),
            Ok(None) => prompt,
            Err(error) => {
                tracing::warn!("Lumos handbook reference unavailable: {error}");
                prompt
            }
        };
        let prompt = match self
            .runtime
            .as_ref()
            .and_then(|weak| weak.upgrade())
            .map(|runtime| runtime.shared_context_snapshot())
            .transpose()
        {
            Ok(Some(shared)) => prompt.with_shared_context(&shared),
            Ok(None) => prompt,
            Err(error) => {
                tracing::warn!("Ambient shared context unavailable: {error}");
                prompt
            }
        };

        let client = clients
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
        )
        .with_life_state(prompt.life_state.clone())
        .with_emotion_style(config.companion.effective_emotion_decoration_style());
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
        self.memory_service
            .consolidate_async(
                user_prompt.to_string(),
                reply.ja_text.clone(),
                reply.zh_text.clone(),
            )
            .await?;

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
        self.reply_stream_owned(
            user_prompt,
            vision_context,
            audio_context,
            session_id,
            origin,
            event_bus,
            turn_context,
            Arc::new(AtomicBool::new(false)),
        )
        .await
    }

    async fn finish_direct_reply(
        &self,
        user_prompt: &str,
        zh: String,
        ja: String,
        config: &RuntimeConfig,
        clients: &std::collections::HashMap<
            String,
            crate::infra::providers::openai_compat_client::OpenAiCompatClient,
        >,
        origin: crate::interface::reply::TurnOrigin,
        event_bus: &EventBus,
        cancel_flag: Arc<AtomicBool>,
        tool_executed: bool,
    ) -> Result<()> {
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
            .consolidate_async(user_prompt.to_string(), ja.clone(), zh.clone())
            .await?;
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
            tool_executed,
        };
        let pipeline = crate::service::dialogue::reply_pipeline::ReplyPipeline::with_config(config);
        let _ = pipeline.process(&mut reply);
        let defer_voice = validate_and_rewrite_voice_text(
            config,
            clients,
            event_bus,
            &mut reply,
            cancel_flag.clone(),
        );
        emit_semantic_events(event_bus, &mut reply, &[], None, 0.0, defer_voice);
        Ok(())
    }

    pub async fn reply_stream_owned(
        &self,
        user_prompt: &str,
        vision_context: &str,
        audio_context: &str,
        session_id: &str,
        origin: crate::interface::reply::TurnOrigin,
        event_bus: EventBus,
        turn_context: crate::service::dialogue::turn_policy::DialogueTurnContext,
        cancel_flag: Arc<AtomicBool>,
    ) -> Result<()> {
        let turn_started = std::time::Instant::now();
        let mut config = self.current_config();
        let clients = build_clients(&config);

        let turn_id = event_bus
            .correlation_id()
            .unwrap_or_else(|| crate::interface::new_protocol_id("turn"));
        if matches!(
            origin,
            crate::interface::reply::TurnOrigin::Direct
                | crate::interface::reply::TurnOrigin::Vision
        ) && turn_context.origin
            == crate::service::dialogue::turn_policy::DialogueTurnOrigin::Direct
        {
            self.record_companion_turn(&turn_id, user_prompt);
        }

        let allow_direct_routes = direct_routes_allowed(&turn_context);
        // ── Per-turn language override (D-2) ──
        // Detect commands like "说中文", "speak English", etc. and
        // temporarily override tts_speech_language for this turn only.
        // The next turn reloads config from disk, automatically reverting.
        let language_override = if !allow_direct_routes {
            None
        } else {
            detect_language_override(user_prompt)
        };
        if let Some(override_lang) = language_override {
            if config.companion.tts_speech_language != override_lang {
                tracing::info!(
                    language = override_lang,
                    previous = %config.companion.tts_speech_language,
                    "Explicit per-turn language override"
                );
                config.companion.tts_speech_language = override_lang.to_string();
            }
        }

        // Check for fast reply
        if allow_direct_routes
            && super::fast_reply::FastReplyManager::is_candidate(user_prompt)
            && self
                .runtime
                .as_ref()
                .and_then(Weak::upgrade)
                .is_some_and(|runtime| runtime.active_character_id() == "Elaina")
            && matches!(config.companion.tts_speech_language.as_str(), "zh" | "ja")
            && !self.memory_service.has_recent_dialogue(session_id).await?
        {
            let fast_mgr = crate::service::dialogue::fast_reply::FastReplyManager::load_from_root(
                &crate::infra::loader::paths::get_project_root(),
            );
            if let Some((zh, ja, _audio)) = fast_mgr.get_fast_reply(user_prompt) {
                return self
                    .finish_direct_reply(
                        user_prompt,
                        zh,
                        ja,
                        &config,
                        &clients,
                        origin,
                        &event_bus,
                        cancel_flag,
                        false,
                    )
                    .await;
            }
        }

        // Check for deterministic wardrobe intent.
        let wardrobe_intent = if !allow_direct_routes {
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
            };

            let parsed_args = serde_json::json!({ "skin_name": skin_name_arg });
            if cancel_flag.load(Ordering::Relaxed) {
                return Err(cancelled_tool_turn());
            }
            let execution_result = dispatch_dialogue_tool_call(
                registry,
                runtime,
                profile,
                "change_avatar_skin".to_string(),
                parsed_args,
                event_bus.correlation_id(),
            )
            .await?;
            tracing::info!(turn_id = ?event_bus.correlation_id(), route = "exact_control",
                capability = "change_avatar_skin", status = ?crate::service::agent::tool_outcome::ToolStatus::from_content("change_avatar_skin", &execution_result), "Dialogue route outcome");

            let (zh, ja) = if let Ok(parsed_res) =
                serde_json::from_str::<serde_json::Value>(&execution_result)
            {
                if parsed_res["success"].as_bool() == Some(true) {
                    let skin_name = parsed_res["skin_name"].as_str().unwrap_or("新衣服");
                    (
                        format!("好啦，我已经换上{}啦！你看，这套怎么样？", skin_name),
                        format!(
                            "はーい、{}に着替えましたよ！どうですか、似合っていますか？",
                            skin_name
                        ),
                    )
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

            return self
                .finish_direct_reply(
                    user_prompt,
                    zh,
                    ja,
                    &config,
                    &clients,
                    origin,
                    &event_bus,
                    cancel_flag,
                    true,
                )
                .await;
        }

        // Check for deterministic system volume intent
        let volume_intent = if !allow_direct_routes {
            None
        } else {
            parse_volume_intent(user_prompt)
        };
        if let Some(intent) = volume_intent {
            let target_vol = match intent {
                VolumeIntent::Set(val) => val,
                VolumeIntent::Adjust(delta) => {
                    (crate::service::agent::tools::get_system_volume().ok_or_else(|| {
                        crate::AppError::Unsupported("Cannot read current system volume".into())
                    })? + delta)
                        .clamp(0, 100)
                }
                VolumeIntent::Mute => 0,
                VolumeIntent::Unmute => {
                    let current_vol = crate::service::agent::tools::get_system_volume()
                        .ok_or_else(|| {
                            crate::AppError::Unsupported("Cannot read current system volume".into())
                        })?;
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
            if cancel_flag.load(Ordering::Relaxed) {
                return Err(cancelled_tool_turn());
            }
            let execution_result = dispatch_dialogue_tool_call(
                registry,
                runtime,
                Some(profile),
                "set_system_volume".to_string(),
                parsed_args,
                event_bus.correlation_id(),
            )
            .await?;
            tracing::info!(turn_id = ?event_bus.correlation_id(), route = "exact_control",
                capability = "set_system_volume", status = ?crate::service::agent::tool_outcome::ToolStatus::from_content("set_system_volume", &execution_result), "Dialogue route outcome");

            tracing::info!(
                "Deterministic volume routing executed: target_vol={}, result={}",
                target_vol,
                execution_result
            );

            let (zh, ja) = if !crate::service::dialogue::chat_runner::tool_result_succeeded(
                "set_system_volume",
                &execution_result,
            ) {
                (
                    "系统音量未能调整成功，请检查系统音量控制是否可用。".into(),
                    "システム音量を変更できませんでした。音量制御を確認してください。".into(),
                )
            } else {
                match intent {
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
                }
            };

            return self
                .finish_direct_reply(
                    user_prompt,
                    zh,
                    ja,
                    &config,
                    &clients,
                    origin,
                    &event_bus,
                    cancel_flag,
                    true,
                )
                .await;
        }

        // Resolve active profile's model_route.
        // Tool eligibility is governed solely by AgentProfile admission;
        // no keyword list gates access to governed capabilities.
        let active_model_route: Option<String> = self
            .agent_profile_store
            .as_ref()
            .and_then(|store| store.active().ok().flatten())
            .map(|p| p.model_route);

        // ── Governed tool-capable dialogue path ────────────────────
        // Companion turns receive the active AgentProfile's governed tools;
        // the Stardust conversation is hard no-tools. No keyword list widens
        // access. A bounded planning pass may run before the final validated
        // beat stream when the selected route does not support streamed tools.
        {
            let system_prompt = self.effective_system_prompt();
            let memory_started = std::time::Instant::now();
            let mut mem_ctx = self.memory_service.get_memory_context(user_prompt).await?;
            mem_ctx.offline_travel_bridge = self
                .offline_travel_bridge
                .read()
                .ok()
                .and_then(|item| item.clone())
                .filter(|bridge| {
                    let age = chrono::Utc::now().signed_duration_since(bridge.resumed_at);
                    age >= chrono::Duration::zero() && age <= chrono::Duration::hours(12)
                });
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
                "Dialogue phase completed"
            );
            let life_state = self.current_companion_state();
            let prompt = build_dialogue_prompt_with_life_state(
                &config,
                &system_prompt,
                &mem_ctx,
                user_prompt,
                vision_context,
                audio_context,
                life_state.as_ref(),
            );
            let prompt = match self
                .runtime
                .as_ref()
                .and_then(|weak| weak.upgrade())
                .map(|runtime| runtime.handbook_context(user_prompt))
                .transpose()
            {
                Ok(Some(reference)) => prompt.with_handbook_reference(&reference),
                Ok(None) => prompt,
                Err(error) => {
                    tracing::warn!("Lumos handbook reference unavailable: {error}");
                    prompt
                }
            };
            let prompt = match self
                .runtime
                .as_ref()
                .and_then(|weak| weak.upgrade())
                .map(|runtime| runtime.shared_context_snapshot())
                .transpose()
            {
                Ok(Some(shared)) => prompt.with_shared_context(&shared),
                Ok(None) => prompt,
                Err(error) => {
                    tracing::warn!("Ambient shared context unavailable: {error}");
                    prompt
                }
            };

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
                            "capability.generate_image".into(),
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
                        if !config.image_primary.is_enabled() {
                            tools.retain(|tool| tool["function"]["name"] != "generate_image");
                        }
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

            let effective_tool_policy = turn_context.tool_policy.clone();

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
            let tool_cancel_flag = cancel_flag.clone();
            let dispatch = move |name: &str, args: &str| -> BoxFuture<'static, Result<String>> {
                let cancelled = tool_cancel_flag.clone();
                let reg = registry_ref.clone();
                let rt = runtime_ref.clone();
                let profile = captured_profile.clone();
                let correlation_id = tool_correlation_id.clone();
                let n = name.to_string();
                let a = args.to_string();
                Box::pin(async move {
                    if cancelled.load(Ordering::SeqCst) {
                        return Err(cancelled_tool_turn());
                    }
                    let parsed_args: serde_json::Value = serde_json::from_str(&a)?;

                    dispatch_dialogue_tool_call(
                        reg,
                        rt,
                        profile,
                        n,
                        parsed_args,
                        Some(correlation_id),
                    )
                    .await
                }) as BoxFuture<'static, Result<String>>
            };

            let companion_reply_plan = prompt.companion_reply_plan.as_ref().ok_or_else(|| {
                crate::AppError::Parse("Companion prompt is missing its semantic reply plan".into())
            })?;
            let mut parser = CompanionBeatStreamParser::new(
                companion_reply_plan.max_beats(),
                &config.companion.tts_speech_language,
            )
            .with_life_state(prompt.life_state.clone())
            .with_emotion_style(config.companion.effective_emotion_decoration_style());
            let mut stream_emitter = DialogueTurnStreamEmitter::new(
                event_bus.clone(),
                self.speech_stream_sink(),
                session_id.to_string(),
                turn_id.clone(),
                config.companion.tts_speech_language.clone(),
                config.companion.dialogue.speech_lookahead,
                turn_started,
            )
            .with_life_state(prompt.life_state.clone());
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
                    if let Some(early) = parser.poll_early_speech() {
                        stream_emitter.publish_early_speech(&early)?;
                    }
                    stream_emitter.publish(&items)?;
                    Ok(())
                };
                let streaming_result =
                    crate::service::dialogue::chat_runner::run_agent_streaming_loop(
                        &config,
                        &clients,
                        &prompt.system_prompt,
                        &mut messages,
                        tool_schemas,
                        &dispatch,
                        active_model_route.as_deref(),
                        turn_budget,
                        required_first_tool,
                        &single_use_tools,
                        &mut on_content,
                        &|| cancel_flag.load(Ordering::Relaxed),
                    )
                    .instrument(tracing::info_span!("dialogue_model_stream", turn_id = %turn_id))
                    .await;
                drop(on_content);
                match streaming_result {
                    Ok(result) => result,
                    Err(_error) if cancel_flag.load(Ordering::Relaxed) => {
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
                    &clients,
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

                if cancel_flag.load(Ordering::Relaxed) {
                    return Err(cancelled_tool_turn());
                }
                let final_request_started = std::time::Instant::now();
                let mut stream = stream_agent_chat_with_route(
                    &config,
                    &clients,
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
                    if cancel_flag.load(Ordering::Relaxed) {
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
                            if let Some(early) = parser.poll_early_speech() {
                                stream_emitter.publish_early_speech(&early)?;
                            }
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

            let mut output = parser.finish()?;
            if let Some(plan) = prompt.companion_reply_plan.as_ref() {
                let actual_zh_chars = output.spoken_zh().chars().count();
                tracing::info!(
                    turn_id = %turn_id,
                    companion_pacing = plan.pacing.label(),
                    max_beats = plan.max_beats(),
                    actual_zh_chars,
                    "Companion reply pacing completed"
                );
            }
            stream_emitter
                .repair_deferred_speech(&config, &clients, &mut output, &cancel_flag)
                .await?;
            stream_emitter.commit()?;
            event_bus.emit(AppEvent::Dialogue(BusDialogueEvent::StreamFinished));

            let reply_origin = resolve_turn_origin(origin.clone(), tool_executed);
            let mut final_reply = companion_output_to_reply(
                &output,
                &config.companion.tts_speech_language,
                &prompt.mood,
                reply_origin.clone(),
                tool_executed,
            );
            let pipeline =
                crate::service::dialogue::reply_pipeline::ReplyPipeline::with_config(&config);
            let _ = pipeline.process(&mut final_reply);
            let defer_voice = stream_emitter.voice_started()
                || stream_emitter.repair_attempted()
                || validate_and_rewrite_voice_text(
                    &config,
                    &clients,
                    &event_bus,
                    &mut final_reply,
                    cancel_flag.clone(),
                );
            emit_semantic_events(
                &event_bus,
                &mut final_reply,
                &mem_ctx.lore_entries,
                None,
                0.0,
                defer_voice,
            );

            if matches!(
                turn_context.origin,
                crate::service::dialogue::turn_policy::DialogueTurnOrigin::IdleReflection
                    | crate::service::dialogue::turn_policy::DialogueTurnOrigin::IdleGreeting
                    | crate::service::dialogue::turn_policy::DialogueTurnOrigin::LifeIntent
            ) {
                self.memory_service
                    .record_proactive_reply_async(&final_reply.ja_text, &final_reply.zh_text)
                    .await?;
            } else {
                self.memory_service
                    .consolidate_async(
                        user_prompt.to_string(),
                        final_reply.ja_text.clone(),
                        final_reply.zh_text.clone(),
                    )
                    .await?;
            }

            return Ok(());
        }

        // The governed tool-capable path is the only dialogue route.
        // There is no separate keyword-gated streaming branch.
    }
}

impl AppObject for LumosDialogueService {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }
}

struct DialogueTurnStreamEmitter {
    speech: crate::service::speech::owned_stream::OwnedSpeechStream,
    event_bus: EventBus,
    session_id: String,
    turn_id: String,
    voice_language: String,
    life_state: Option<CompanionStateSnapshot>,
    early_dispatched_sequences: std::collections::HashSet<u64>,
}
impl DialogueTurnStreamEmitter {
    fn new(
        event_bus: EventBus,
        sink: Option<Arc<dyn SpeechStreamSink>>,
        session_id: String,
        turn_id: String,
        voice_language: String,
        lookahead: usize,
        started: std::time::Instant,
    ) -> Self {
        Self {
            speech: crate::service::speech::owned_stream::OwnedSpeechStream::new(
                event_bus.clone(),
                sink,
                session_id.clone(),
                turn_id.clone(),
                "companion".into(),
                voice_language.clone(),
                lookahead,
                started,
            ),
            event_bus,
            session_id,
            turn_id,
            voice_language,
            life_state: None,
            early_dispatched_sequences: std::collections::HashSet::new(),
        }
    }
    fn with_life_state(mut self, state: Option<CompanionStateSnapshot>) -> Self {
        self.life_state = state;
        self
    }
    fn publish_early_speech(
        &mut self,
        early: &crate::service::dialogue::companion_stream::EarlySpeechBeat,
    ) -> Result<()> {
        if early.speech_language != self.voice_language {
            return Ok(());
        }
        if self.speech.append_early_speech(
            &early.speech,
            &early.emotion,
            early.assist_text.as_deref(),
            early.prosody_anchor.as_deref(),
            early.style_weight,
        )? {
            self.early_dispatched_sequences.insert(early.sequence);
        }
        Ok(())
    }
    fn publish(&mut self, beats: &[CompanionBeat]) -> Result<()> {
        for beat in beats {
            let prepared =
                validated_stream_speech(&beat.speech, &beat.speech_language, &self.voice_language);
            let already_dispatched = self.early_dispatched_sequences.contains(&beat.sequence);
            self.event_bus
                .emit(AppEvent::Dialogue(BusDialogueEvent::CompanionBeat {
                    beat: CompanionBeatEvent {
                        session_id: self.session_id.clone(),
                        turn_id: self.turn_id.clone(),
                        schema_id: beat.schema_id.clone(),
                        sequence: beat.sequence,
                        spoken_zh: beat.spoken_zh.clone(),
                        speech: prepared.clone().unwrap_or_default(),
                        speech_language: self.voice_language.clone(),
                        emotion: beat.emotion.clone(),
                        motion: beat.motion.clone(),
                        pause_after_ms: beat.pause_after_ms,
                        assist_text: beat.assist_text.clone(),
                        prosody_anchor: beat.prosody_anchor.clone(),
                        style_weight: beat.style_weight,
                        camera: beat.camera.clone(),
                        final_beat: beat.final_beat,
                        life_state: self
                            .life_state
                            .as_ref()
                            .map(|state| serde_json::json!(state)),
                    },
                }));
            self.speech.publish_performance_with_prosody(
                &beat.emotion,
                &beat.motion,
                beat.sequence,
                &beat.spoken_zh,
                prepared,
                beat.pause_after_ms,
                beat.assist_text.as_deref(),
                beat.prosody_anchor.as_deref(),
                beat.style_weight,
                already_dispatched,
            )?;
        }
        Ok(())
    }
    async fn repair_deferred_speech(
        &mut self,
        config: &RuntimeConfig,
        clients: &std::collections::HashMap<
            String,
            crate::infra::providers::openai_compat_client::OpenAiCompatClient,
        >,
        output: &mut CompanionStreamOutput,
        cancel: &AtomicBool,
    ) -> Result<()> {
        let repaired = self
            .speech
            .repair_deferred_speech(&config.reason_primary, clients, cancel)
            .await?;
        for (sequence, speech) in repaired {
            if let Some(beat) = output.beats.iter_mut().find(|b| b.sequence == sequence) {
                beat.speech = speech;
                beat.speech_language = self.voice_language.clone();
            }
        }
        Ok(())
    }
    fn commit(&mut self) -> Result<()> {
        self.speech.commit()
    }
    fn cancel(&mut self) {
        self.speech.cancel()
    }
    fn voice_started(&self) -> bool {
        self.speech.voice_started()
    }
    fn repair_attempted(&self) -> bool {
        self.speech.repair_attempted()
    }
}

fn companion_output_to_reply(
    output: &CompanionStreamOutput,
    voice_language: &str,
    fallback_mood: &str,
    origin: crate::interface::reply::TurnOrigin,
    tool_executed: bool,
) -> crate::service::dialogue::reply_pipeline::ParsedReply {
    let display_zh = output.spoken_zh();
    let display_speech = output
        .beats
        .iter()
        .map(|beat| beat.speech.trim())
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    let (display_ja, display_en) = match voice_language {
        "ja" => (display_speech, String::new()),
        "en" => (String::new(), display_speech),
        _ => (String::new(), String::new()),
    };
    let mood = output
        .beats
        .last()
        .map(|beat| beat.emotion.clone())
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| {
            if fallback_mood.trim().is_empty() {
                "Normal".into()
            } else {
                fallback_mood.to_string()
            }
        });
    let mut action_labels = Vec::new();
    for motion in output
        .beats
        .iter()
        .map(|beat| beat.motion.trim())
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
        voice_text: output.speech_text(),
        voice_language: voice_language.to_string(),
        mood,
        action_text: action_labels
            .first()
            .cloned()
            .unwrap_or_else(|| "none".into()),
        action_labels,
        raw: output.raw.clone(),
        metadata: std::collections::HashMap::from([(
            "companion_beat_count".into(),
            serde_json::json!(output.beats.len()),
        )]),
        ja_text: display_ja,
        zh_text: display_zh,
        origin,
        tool_executed,
    }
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
        return Err(crate::AppError::Other(
            "Error executing tool: no active agent profile; refusing unaudited tool execution"
                .into(),
        ));
    };
    let Some(weak_runtime) = runtime else {
        return Err(crate::AppError::Other(
            "Error executing tool: AppRuntime is not attached; refusing unaudited tool execution"
                .into(),
        ));
    };
    let Some(runtime) = weak_runtime.upgrade() else {
        return Err(crate::AppError::Other(
            "Error executing tool: AppRuntime is unavailable; refusing unaudited tool execution"
                .into(),
        ));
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
    cancel_flag: Arc<AtomicBool>,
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
                if cancel_flag.load(Ordering::SeqCst) {
                    return;
                }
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

                if cancel_flag.load(Ordering::SeqCst) {
                    return;
                }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infra::database::{postgres_memory::PostgresMemoryRepository, MemoryRepo};

    #[tokio::test]
    async fn direct_reply_preserves_event_order_fields_and_raw_exchange() {
        use crate::interface::reply::TurnOrigin;

        for (language, tool_executed, origin) in [
            ("ja", false, TurnOrigin::Direct),
            ("zh", true, TurnOrigin::Vision),
            ("ja", true, TurnOrigin::Direct),
        ] {
            let repo = Arc::new(PostgresMemoryRepository::new_for_tests().unwrap());
            let mut config = RuntimeConfig::default();
            config.providers.clear();
            config.companion.session_id = "direct-reply-fixture".into();
            config.companion.tts_speech_language = language.into();
            let memory = Arc::new(MemoryService::new(repo.clone(), config.clone()));
            let service = LumosDialogueService::new(config.clone(), String::new(), memory);
            let (bus, mut rx) = EventBus::new(32);
            let bus = bus.with_context(
                "engine.dialogue",
                Some("ui.frontend".into()),
                Some("turn-direct".into()),
                Some("cmd-direct".into()),
            );
            service
                .finish_direct_reply(
                    "测试输入",
                    " 你好。 ".into(),
                    "こんにちは。".into(),
                    &config,
                    &std::collections::HashMap::new(),
                    origin.clone(),
                    &bus,
                    Arc::new(AtomicBool::new(false)),
                    tool_executed,
                )
                .await
                .unwrap();

            let mut events = Vec::new();
            let mut mirrored = 0;
            while let Ok(event) = rx.try_recv() {
                if let AppEvent::Object(_) = event {
                    mirrored += 1;
                } else {
                    events.push(serde_json::to_value(event).unwrap());
                }
            }
            let voice = if language == "zh" {
                "你好。"
            } else {
                "こんにちは。"
            };
            assert_eq!(mirrored, 4);
            assert_eq!(
                events,
                vec![
                    serde_json::json!({"Dialogue": {"ActionChanged": {"action": "none"}}}),
                    serde_json::json!({"Dialogue": {"ZhToken": {"text": " 你好。 "}}}),
                    serde_json::json!({"Dialogue": {"JaSentence": {"text": "こんにちは。"}}}),
                    serde_json::json!({"Dialogue": "StreamFinished"}),
                    serde_json::json!({"Semantic": {"event_type": "message_raw_received", "payload": {
                        "raw": "ZH:  你好。 \nJA: こんにちは。", "correlation_id": "turn-direct"
                    }}}),
                    serde_json::json!({"Semantic": {"event_type": "reply_parsed", "payload": {
                        "correlation_id": "turn-direct", "reply": {
                            "display_zh": "你好。", "display_ja": "こんにちは。", "display_en": "",
                            "voice_text": voice, "voice_language": language, "mood": "Normal",
                            "action_labels": [], "raw": "ZH:  你好。 \nJA: こんにちは。", "metadata": {},
                            "ja_text": "こんにちは。", "zh_text": "你好。", "action_text": "none",
                            "origin": origin, "tool_executed": tool_executed
                        }
                    }}}),
                    serde_json::json!({"Semantic": {"event_type": "voice_text_ready", "payload": {
                        "text": voice, "mood": "Normal", "language": language,
                        "turn_id": "turn-direct", "correlation_id": "turn-direct"
                    }}}),
                    serde_json::json!({"Semantic": {"event_type": "expression_changed", "payload": {
                        "expression": "Normal", "mood": "Normal", "action": "none",
                        "correlation_id": "turn-direct"
                    }}}),
                ]
            );
            let turns = repo
                .get_recent_dialogue_turns(4, &config.companion.session_id)
                .unwrap();
            assert_eq!(turns.len(), 2);
            assert_eq!(
                (&*turns[0].sender, &*turns[0].zh_text, &*turns[0].ja_text),
                ("user", "测试输入", "")
            );
            assert_eq!(
                (&*turns[1].sender, &*turns[1].zh_text, &*turns[1].ja_text),
                ("elaina", " 你好。 ", "こんにちは。")
            );
            assert!(repo
                .get_recent_dialogue_turns(4, "other-session")
                .unwrap()
                .is_empty());
        }
    }

    #[tokio::test]
    async fn direct_reply_persistence_failure_stops_before_semantic_events() {
        let repo = Arc::new(PostgresMemoryRepository::new_for_tests().unwrap());
        // This constraint exists only in the repository's disposable test schema.
        repo.database().connection().unwrap().batch_execute(
            "ALTER TABLE dialogue_history ADD CONSTRAINT direct_reply_fail CHECK (sender <> 'elaina')",
        ).unwrap();
        let mut config = RuntimeConfig::default();
        config.providers.clear();
        let memory = Arc::new(MemoryService::new(repo.clone(), config.clone()));
        let service = LumosDialogueService::new(config.clone(), String::new(), memory);
        let (bus, mut rx) = EventBus::new(32);
        service
            .finish_direct_reply(
                "不能丢失错误",
                "你好。".into(),
                "こんにちは。".into(),
                &config,
                &std::collections::HashMap::new(),
                crate::interface::reply::TurnOrigin::Direct,
                &bus,
                Arc::new(AtomicBool::new(false)),
                true,
            )
            .await
            .expect_err("raw exchange persistence failure must propagate");
        let mut events = Vec::new();
        while let Ok(event) = rx.try_recv() {
            if !matches!(event, AppEvent::Object(_)) {
                events.push(serde_json::to_value(event).unwrap());
            }
        }
        assert_eq!(
            events,
            vec![
                serde_json::json!({"Dialogue": {"ActionChanged": {"action": "none"}}}),
                serde_json::json!({"Dialogue": {"ZhToken": {"text": "你好。"}}}),
                serde_json::json!({"Dialogue": {"JaSentence": {"text": "こんにちは。"}}}),
                serde_json::json!({"Dialogue": "StreamFinished"}),
            ]
        );
        assert!(repo
            .get_recent_dialogue_turns(4, &config.companion.session_id)
            .unwrap()
            .is_empty());
        let queued: i64 = repo
            .database()
            .connection()
            .unwrap()
            .query_one("SELECT COUNT(*) FROM memory_consolidation_jobs", &[])
            .unwrap()
            .get(0);
        assert_eq!(queued, 0, "failed exchange must not enqueue derived memory");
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
    fn contextual_wardrobe_requests_reach_the_model() {
        let catalog = sample_wardrobe_catalog();
        for prompt in [
            "再换另外一套",
            "换一套不同的衣服",
            "穿别的衣服",
            "换回刚才那套",
        ] {
            assert_eq!(parse_wardrobe_intent(prompt, &catalog), None);
        }
        assert_eq!(
            parse_wardrobe_intent("换上学院制服", &catalog),
            Some(WardrobeIntent::ChangeTo("学院私服".into()))
        );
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
    fn companion_beat_event_has_only_lumos_fields() {
        let (event_bus, mut rx) = EventBus::new(8);
        let mut emitter = DialogueTurnStreamEmitter::new(
            event_bus,
            None,
            "default".into(),
            "turn-companion".into(),
            "ja".into(),
            2,
            std::time::Instant::now(),
        );
        emitter
            .publish(&[CompanionBeat {
                schema_id: crate::service::dialogue::companion::COMPANION_BEAT_SCHEMA_ID.into(),
                sequence: 1,
                spoken_zh: "欢迎回来。".into(),
                speech: "お帰りなさい。".into(),
                speech_language: "ja".into(),
                emotion: "Happy".into(),
                motion: "smile_proud".into(),
                pause_after_ms: 120,
                assist_text: None,
                prosody_anchor: None,
                style_weight: None,
                camera: None,
                final_beat: true,
            }])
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

    #[test]
    fn companion_final_pipeline_keeps_paragraphs_and_plain_speech() {
        for (language, speech) in [("ja", ["最初です。", "次です。"]), ("en", ["First paragraph.", "Next paragraph."]), ("zh", ["第一段。", "下一段。"])] {
            let mut parser = CompanionBeatStreamParser::new(2, language).with_emotion_style("natural");
            for (index, display) in ["第一段 😊\n\n补充一句。", "第二段 (≧▽≦)"].into_iter().enumerate() {
                let raw = serde_json::json!({"type":"companion_beat","schemaId":crate::service::dialogue::companion::COMPANION_BEAT_SCHEMA_ID,"sequence":index + 1,"spokenZh":display,"speech":speech[index],"speechLanguage":language,"emotion":"Happy","motion":"none","pauseAfterMs":0,"finalBeat":index == 1}).to_string();
                parser.push(&(raw + "\n")).unwrap();
            }
            let output = parser.finish().unwrap();
            let mut reply = companion_output_to_reply(&output, language, "Happy", crate::interface::reply::TurnOrigin::Direct, false);
            crate::service::dialogue::reply_pipeline::ReplyPipeline::with_style("natural").process(&mut reply).unwrap();
            assert_eq!(reply.display_zh, "第一段 😊\n\n补充一句。\n第二段 (≧▽≦)");
            assert_eq!(reply.zh_text, reply.display_zh);
            assert_eq!(reply.voice_text, speech.join(" "));
            if language == "ja" { assert_eq!(reply.display_ja, speech.join("\n")); assert_eq!(reply.ja_text, reply.display_ja); }
            if language == "en" { assert_eq!(reply.display_en, speech.join("\n")); }

            let mut output = output;
            output.beats[0].motion = " small_nod ".into();
            output.beats[1].motion = "small_nod".into();
            output.beats[1].emotion = " ".into();
            for (fallback, expected) in [("Proud", "Proud"), (" ", "Normal")] {
                let reply = companion_output_to_reply(
                    &output,
                    language,
                    fallback,
                    crate::interface::reply::TurnOrigin::Vision,
                    true,
                );
                assert_eq!(reply.mood, expected);
                assert_eq!(reply.action_labels, ["small_nod"]);
                assert_eq!(reply.action_text, "small_nod");
                assert_eq!(reply.metadata["companion_beat_count"], 2);
                assert_eq!(reply.raw, output.raw);
                assert_eq!(reply.origin, crate::interface::reply::TurnOrigin::Vision);
                assert!(reply.tool_executed);
            }
        }
    }

    #[test]
    fn companion_decoration_reaches_live_events_without_entering_speech() {
        for style in ["natural", "lively", "restrained"] {
            let display = if style == "natural" { "欢迎回来 😊 (≧▽≦)" } else { "欢迎回来。" };
            let raw = serde_json::json!({
                "type":"companion_beat", "schemaId": crate::service::dialogue::companion::COMPANION_BEAT_SCHEMA_ID,
                "sequence":1,"spokenZh":display,"speech":"お帰りなさい。","speechLanguage":"ja",
                "emotion":"Happy","motion":"none","pauseAfterMs":0,"finalBeat":true,
            }).to_string();
            let mut parser = CompanionBeatStreamParser::new(2, "ja").with_emotion_style(style);
            let beats = parser.push(&raw).unwrap();
            let (event_bus, mut rx) = EventBus::new(8);
            let mut emitter = DialogueTurnStreamEmitter::new(event_bus, None, "default".into(), "turn-decoration".into(), "ja".into(), 2, std::time::Instant::now());
            emitter.publish(&beats).unwrap();
            let AppEvent::Dialogue(BusDialogueEvent::CompanionBeat { beat }) = rx.try_recv().unwrap() else { panic!("expected live beat") };
            let output = parser.finish().unwrap();
            let mut reply = companion_output_to_reply(&output, "ja", "Happy", crate::interface::reply::TurnOrigin::Direct, false);
            crate::service::dialogue::reply_pipeline::ReplyPipeline::with_style(style).process(&mut reply).unwrap();
            assert_eq!(beat.spoken_zh, reply.display_zh);
            assert_eq!(beat.speech, "お帰りなさい。");
            assert_eq!(reply.voice_text, "お帰りなさい。");
            assert_eq!(crate::service::dialogue::reply_pipeline::emotion_decoration::has_decorations(&beat.spoken_zh), style != "restrained");
        }
    }

    #[test]
    fn companion_stream_emits_the_same_frozen_state_that_limits_actions() {
        let mut state = crate::domain::life::state::LifeState::default();
        state.energy.level = 0.0;
        state.emotion.valence = 0.8;
        state.emotion.arousal = 0.8;
        let view = CompanionStateSnapshot::from_state(&state);
        let mut parser =
            CompanionBeatStreamParser::new(6, "zh").with_life_state(Some(view.clone()));
        let beats = parser
            .push(
                &serde_json::json!({
                    "type":"companion_beat","schemaId":"elaina.companion-beat.v1",
                    "sequence":1,"spokenZh":"见到你很开心，让我歇一会儿。",
                    "speech":"见到你很开心，让我歇一会儿。","speechLanguage":"zh",
                    "emotion":"Happy","motion":"jump","pauseAfterMs":100,"finalBeat":true,
                })
                .to_string(),
            )
            .unwrap();
        state.energy.level = 1.0;
        let (event_bus, mut rx) = EventBus::new(8);
        let mut emitter = DialogueTurnStreamEmitter::new(
            event_bus,
            None,
            "default".into(),
            "turn-tired".into(),
            "zh".into(),
            2,
            std::time::Instant::now(),
        )
        .with_life_state(Some(view.clone()));
        emitter
            .publish(&beats)
            .unwrap();
        let AppEvent::Dialogue(BusDialogueEvent::CompanionBeat { beat }) = rx.try_recv().unwrap()
        else {
            panic!("expected Companion event");
        };
        assert_eq!(beat.emotion, "Happy");
        assert_eq!(beat.motion, "none");
        assert_eq!(beat.life_state.unwrap(), serde_json::json!(view));
        assert_eq!(parser.finish().unwrap().beats[0].motion, "none");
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
        .await
        .unwrap_err()
        .to_string();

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
        .await
        .unwrap_err()
        .to_string();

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
        .await
        .unwrap_err()
        .to_string();

        assert!(result.contains("AppRuntime is unavailable"));
        assert!(result.contains("refusing unaudited tool execution"));
    }

    #[test]
    fn test_parse_volume_intent() {
        assert_eq!(
            parse_volume_intent("把系统音量调到 20%"),
            Some(VolumeIntent::Set(20))
        );
        assert_eq!(parse_volume_intent("系统静音"), Some(VolumeIntent::Mute));
        for input in ["不要静音", "没声音", "你好啊", "声音小一点"] {
            assert_eq!(parse_volume_intent(input), None);
        }
    }

    // ── Language override detection tests (Step 10) ──

    #[test]
    fn detect_language_override_negation_does_not_block_unrelated() {
        // Negation of one language should not block another
        // "不要说中文，日本語で" → should still match Japanese
        assert_eq!(detect_language_override("不要说中文，日本語で"), Some("ja"));
    }
}

fn cancelled_tool_turn() -> crate::AppError {
    crate::AppError::Conflict {
        code: "DIALOGUE_CANCELLED".into(),
        message: "Dialogue cancelled before tool dispatch".into(),
        details: serde_json::Value::Null,
    }
}
