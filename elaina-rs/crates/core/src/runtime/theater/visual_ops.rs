//! Theater visual generation: async backdrops, Event CGs, ComfyUI & Colab workflows,
//! inline illustrations, and character visual DNA extraction.

use super::*;

pub(crate) fn map_size_for_non_comfy_provider(raw_sz: &str) -> String {
    let trimmed = raw_sz.trim();
    if trimmed.eq_ignore_ascii_case("auto")
        || matches!(
            trimmed,
            "1024x1024" | "1024x1536" | "1536x1024" | "1024x1792" | "1792x1024"
        )
    {
        return trimmed.to_ascii_lowercase();
    }
    let sep = if trimmed.contains('x') {
        'x'
    } else if trimmed.contains('X') {
        'X'
    } else if trimmed.contains('*') {
        '*'
    } else {
        return "1024x1024".to_string();
    };
    let Some((w_str, h_str)) = trimmed.split_once(sep) else {
        return "1024x1024".to_string();
    };
    let (Ok(w), Ok(h)) = (w_str.trim().parse::<u32>(), h_str.trim().parse::<u32>()) else {
        return "1024x1024".to_string();
    };
    if w == 0 || h == 0 {
        return "1024x1024".to_string();
    }
    let target_ratio = (w as f64) / (h as f64);
    const CANDIDATES: [(&str, f64); 5] = [
        ("1024x1024", 1.0),
        ("1024x1536", 1024.0 / 1536.0),
        ("1536x1024", 1536.0 / 1024.0),
        ("1024x1792", 1024.0 / 1792.0),
        ("1792x1024", 1792.0 / 1024.0),
    ];
    let mut best = CANDIDATES[0].0;
    let mut best_dist = f64::INFINITY;
    for (label, cand_ratio) in CANDIDATES {
        let dist = (target_ratio.ln() - cand_ratio.ln()).abs();
        if dist < best_dist {
            best_dist = dist;
            best = label;
        }
    }
    best.to_string()
}

impl TheaterManager {
    /// Resolve the LLM client & model used for CG prompt distillation, `st-chatu8` multi-image
    /// planning, and 1-click Visual DNA extraction.
    /// Precedence:
    /// 1. Explicit `drawing.distill_provider` + `drawing.distill_model`
    /// 2. Session `compaction.summary_provider` + `compaction.summary_model` (cheap sidecar model)
    /// 3. Session `provider_override` + `model_override`
    /// 4. Global `config.reason_primary`
    pub(super) fn resolve_distill_client_and_model(
        session: &TheaterSession,
        config: &RuntimeConfig,
    ) -> Result<(crate::infra::providers::openai_compat_client::OpenAiCompatClient, String)> {
        let clients = build_clients(config);
        let distill_provider = session
            .drawing
            .distill_provider
            .as_deref()
            .map(str::trim)
            .filter(|p| !p.is_empty() && clients.contains_key(*p));
        let distill_model = session
            .drawing
            .distill_model
            .as_deref()
            .map(str::trim)
            .filter(|m| !m.is_empty());
        if let (Some(p), Some(m)) = (distill_provider, distill_model) {
            if let Some(client) = clients.get(p).cloned() {
                return Ok((client, m.to_string()));
            }
        }
        Self::resolve_summary_client_and_model(session, config)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn dispatch_async_backdrop(
        self: &Arc<Self>,
        session_id: &str,
        turn_id: &str,
        config: &RuntimeConfig,
        event_bus: &EventBus,
        spec: &crate::service::performance::SceneTransitionSpec,
        forbidden_names: &[&str],
        next_scene_tag: &mut Option<String>,
        next_lighting: &mut Option<String>,
        next_bgm_mood: &mut Option<String>,
        next_bg_path: &mut Option<String>,
        scene_status: &mut Option<String>,
    ) {
        *next_scene_tag = Some(spec.scene_tag.clone());
        if spec.lighting.is_some() {
            *next_lighting = spec.lighting.clone();
        }
        if spec.bgm_mood.is_some() {
            *next_bgm_mood = spec.bgm_mood.clone();
        }

        // Track B: 0 ms instant lighting/weather atmosphere update.
        emit_theater_event(
            event_bus,
            EventKind::StateChanged,
            OperationStatus::Delta,
            json!({
                "domain": "theater",
                "event": "atmosphere_changed",
                "sessionId": session_id,
                "turnId": turn_id,
                "sceneTag": &spec.scene_tag,
                "lighting": &*next_lighting,
                "bgmMood": &*next_bgm_mood,
                "weather": &spec.weather,
            }),
        );

        if !spec.tag_changed && next_bg_path.is_some() {
            return;
        }

        let key = SceneCacheKey::new(
            SceneVisualKind::Background,
            &spec.scene_tag,
            next_lighting.as_deref(),
            Some("anime_vn"),
        );

        // Fast synchronous disk cache check first.
        if let Some(cached) = self.scene_visuals.lookup_cached(&key) {
            let path_str = cached.to_string_lossy().to_string();
            *next_bg_path = Some(path_str.clone());
            *scene_status = Some("CacheHit".into());
            emit_theater_event(
                event_bus,
                EventKind::StateChanged,
                OperationStatus::Delta,
                json!({
                    "domain": "theater",
                    "event": "backdrop_ready",
                    "sessionId": session_id,
                    "turnId": turn_id,
                    "sceneTag": &spec.scene_tag,
                    "lighting": &*next_lighting,
                    "backgroundPath": path_str,
                    "status": "cache_hit",
                }),
            );
            return;
        }

        let (drawing_cfg, is_elaina_card) = {
            let mut catalog = self.lock_catalog();
            catalog
                .sessions
                .get(session_id)
                .map(|s| (s.drawing.clone(), s.card_id == BUILTIN_ELAINA_CARD_ID))
                .unwrap_or_else(|| (TheaterDrawingConfig::default(), false))
        };

        if !drawing_cfg.auto_backdrop {
            *scene_status = Some("AutoBackdropDisabled".into());
            return;
        }

        let effective_bg_model = drawing_cfg
            .model
            .clone()
            .filter(|m| !m.trim().is_empty())
            .or_else(|| {
                drawing_cfg
                    .comfy_workflow_id
                    .clone()
                    .filter(|w| !w.trim().is_empty())
            })
            .or_else(|| {
                (drawing_cfg.provider.as_deref() == Some(MANAGED_COLAB_PROVIDER_ID))
                    .then(|| MANAGED_COLAB_WORKFLOW_ID.to_string())
            });
        let route_override = match (drawing_cfg.provider.clone(), effective_bg_model) {
            (Some(p), Some(m)) if !p.trim().is_empty() && !m.trim().is_empty() => {
                Some(DrawingRoute {
                    provider: p,
                    model: m,
                })
            }
            _ => None,
        };

        if route_override.is_none() && !config.image_primary.is_enabled() {
            *scene_status = Some("DegradedUnconfigured".into());
            return;
        }

        // Track C: opt-in non-blocking background empty-stage illustration task.
        *scene_status = Some("GeneratingAsync".into());
        let bg_prompt = compile_empty_stage_backdrop_prompt(
            &spec.scene_tag,
            next_lighting.as_deref(),
            Some(&spec.prompt_hint),
            forbidden_names,
        );
        let mgr = Arc::clone(self);
        let effective_bg_provider = route_override
            .as_ref()
            .map(|r| r.provider.as_str())
            .or_else(|| {
                config
                    .image_primary
                    .is_enabled()
                    .then_some(config.image_primary.provider.as_str())
            });
        let cfg = self.runtime_config_with_managed_colab(config, effective_bg_provider);
        let bus = event_bus.clone();
        let sid = session_id.to_string();
        let tid = turn_id.to_string();
        let stag = spec.scene_tag.clone();
        let lighting_copy = next_lighting.clone();
        let bg_workflow_json = match self.resolve_comfy_workflow_json(
            config,
            effective_bg_provider,
            None,
            drawing_cfg.comfy_workflow_id.as_deref(),
            route_override.as_ref().map(|r| r.model.as_str()),
        ) {
            Ok(v) => v,
            Err(_) => return,
        };
        let opts = DrawingOptions {
            size: drawing_cfg.size.clone().or_else(|| Some("1536x1024".into())),
            quality: drawing_cfg.quality.clone(),
            negative_prompt: (!drawing_cfg.negative_prompt.trim().is_empty())
                .then(|| drawing_cfg.negative_prompt.trim().to_string()),
            comfy_workflow_json: bg_workflow_json,
            seed: None,
        };
        let gen_params = SceneGenerationParams {
            route_override,
            use_elaina_settei: is_elaina_card,
            force_regenerate: false,
            extra_references: Vec::new(),
        };

        tokio::spawn(async move {
            match mgr
                .scene_visuals
                .resolve_or_generate_with_params(&cfg, &key, &bg_prompt, &opts, &gen_params)
                .await
            {
                Ok(res) => {
                    let Some(path) = res.image_path else {
                        return;
                    };
                    let path_str = path.to_string_lossy().to_string();
                    {
                        let mut catalog = mgr.lock_catalog();
                        if let Some(target) = catalog.sessions.get_mut(&sid) {
                            target.ensure_story_tree();
                            target.current_background_path = Some(path_str.clone());
                            if let Some(node) = target.story_nodes.iter_mut().find(|n| n.id == tid) {
                                node.stage_turn.background_path = Some(path_str.clone());
                            }
                            if let Some(turn) = target.turns.iter_mut().find(|t| t.id == tid) {
                                turn.background_path = Some(path_str.clone());
                            }
                            let user_tid = format!("user_{tid}");
                            if let Some(user_turn) = target.turns.iter_mut().find(|t| t.id == user_tid) {
                                user_turn.background_path = Some(path_str.clone());
                            }
                            target.updated_at = Utc::now().to_rfc3339();
                        }
                        let _ = mgr.save_single_session(&mut catalog, &sid);
                    }
                    emit_theater_event(
                        &bus,
                        EventKind::StateChanged,
                        OperationStatus::Delta,
                        json!({
                            "domain": "theater",
                            "event": "backdrop_ready",
                            "sessionId": sid,
                            "turnId": tid,
                            "sceneTag": stag,
                            "lighting": lighting_copy,
                            "backgroundPath": path_str,
                            "status": if res.status == SceneVisualStatus::CacheHit { "cache_hit" } else { "generated" },
                        }),
                    );
                }
                Err(err) => {
                    tracing::warn!("Theater async background generation skipped: {err}");
                }
            }
        });
    }

    pub(super) fn runtime_config_with_managed_colab(
        &self,
        config: &RuntimeConfig,
        provider_name: Option<&str>,
    ) -> RuntimeConfig {
        let mut effective = config.clone();
        if provider_name == Some(MANAGED_COLAB_PROVIDER_ID) {
            self.colab_comfy.touch_activity();
            effective.providers.insert(
                MANAGED_COLAB_PROVIDER_ID.to_string(),
                crate::infra::loader::config::ProviderConfig {
                    model_parameters: Default::default(),
                    enabled_models: Vec::new(),
                    api_type: ProviderApiType::ComfyUi,
                    base_url: self.colab_comfy.local_base_url(),
                    api_key: String::new(),
                    api_keys: Vec::new(),
                    api_key_strategy: Default::default(),
                    auto_prune_exhausted_keys: false,
                    timeout_seconds: 240,
                    max_tokens: 1024,
                    temperature: 0.0,
                },
            );
        }
        effective
    }

    pub(super) fn resolve_comfy_workflow_json(
        &self,
        config: &RuntimeConfig,
        provider_name: Option<&str>,
        explicit_workflow_id: Option<&str>,
        session_workflow_id: Option<&str>,
        model_fallback: Option<&str>,
    ) -> Result<Option<String>> {
        let Some(prov) = provider_name.map(str::trim).filter(|s| !s.is_empty()) else {
            return Ok(None);
        };
        let is_managed_colab = prov == MANAGED_COLAB_PROVIDER_ID;
        let is_comfy = is_managed_colab
            || config
                .providers
                .get(prov)
                .is_some_and(|cfg| cfg.api_type == ProviderApiType::ComfyUi);
        if !is_comfy {
            return Ok(None);
        }
        let wf_id = explicit_workflow_id
            .or(session_workflow_id)
            .or(model_fallback)
            .or_else(|| is_managed_colab.then_some(MANAGED_COLAB_WORKFLOW_ID))
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                AppError::Config(
                    "已选择 ComfyUI 供应商，请先在「本幕插画工坊」导入并选择一份工作流 JSON 模板。".into(),
                )
            })?;
        match comfyui_image::load_comfy_workflow(&self.project_root, wf_id) {
            Ok(record) => Ok(Some(record.workflow_json)),
            Err(_) if is_managed_colab && wf_id == MANAGED_COLAB_WORKFLOW_ID => {
                let variant = self.colab_comfy.get_config().anima_variant;
                Ok(Some(comfyui_image::starter_anima_workflow_json(Some(
                    &variant,
                ))))
            }
            Err(err) => Err(err),
        }
    }

    pub fn list_comfy_workflows(&self) -> Result<Value> {
        let list = comfyui_image::list_comfy_workflows(&self.project_root)?;
        Ok(json!({ "workflows": list }))
    }

    pub fn import_comfy_workflow(
        &self,
        name: &str,
        description: Option<&str>,
        raw_json: Option<&str>,
        starter_template: Option<&str>,
        explicit_id: Option<&str>,
        auto_map: bool,
    ) -> Result<Value> {
        let starter_owned;
        let payload = if starter_template == Some("anima3") {
            starter_owned = comfyui_image::starter_anima3_workflow_json();
            starter_owned.as_str()
        } else {
            raw_json
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| AppError::Config("请提供 ComfyUI API 格式工作流 JSON。".into()))?
        };
        let (record, summary) = comfyui_image::import_comfy_workflow(
            &self.project_root,
            name,
            description,
            payload,
            explicit_id,
            auto_map,
        )?;
        let node_count = serde_json::from_str::<Value>(&record.workflow_json)
            .ok()
            .and_then(|v| v.as_object().map(|m| m.len()))
            .unwrap_or(0);
        Ok(json!({
            "workflow": {
                "id": record.id,
                "name": record.name,
                "description": record.description,
                "updatedAt": record.updated_at,
                "placeholders": record.placeholders,
                "nodeCount": node_count,
            },
            "autoMapSummary": summary,
        }))
    }

    pub fn delete_comfy_workflow(&self, workflow_id: &str) -> Result<bool> {
        comfyui_image::delete_comfy_workflow(&self.project_root, workflow_id)
    }

    pub async fn probe_comfyui(
        &self,
        config: &RuntimeConfig,
        provider_name: Option<&str>,
        explicit_base_url: Option<&str>,
    ) -> Result<Value> {
        let (base_url, api_key) = if let Some(url) = explicit_base_url
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            (url.to_string(), String::new())
        } else if let Some(prov) = provider_name.map(str::trim).filter(|s| !s.is_empty()) {
            if prov == MANAGED_COLAB_PROVIDER_ID {
                self.colab_comfy.touch_activity();
                (self.colab_comfy.local_base_url(), String::new())
            } else {
                let cfg = config
                    .providers
                    .get(prov)
                    .ok_or_else(|| AppError::NotFound(format!("未找到供应商「{prov}」")))?;
                (cfg.base_url.clone(), cfg.primary_api_key().to_string())
            }
        } else {
            return Err(AppError::Config("请指定要测试的 ComfyUI 供应商或地址。".into()));
        };
        let res = comfyui_image::probe_comfyui_server(&base_url, &api_key).await;
        serde_json::to_value(res).map_err(AppError::from)
    }

    pub(super) fn spawn_post_turn_auto_cg(
        self: &Arc<Self>,
        updated_session: &TheaterSession,
        turn_id: &str,
        config: &RuntimeConfig,
        event_bus: &EventBus,
    ) {
        if !updated_session.drawing.auto_cg {
            return;
        }
        let has_route = updated_session
            .drawing
            .provider
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .is_some_and(|p| {
                if p == MANAGED_COLAB_PROVIDER_ID {
                    return true;
                }
                let is_comfy = config
                    .providers
                    .get(p)
                    .is_some_and(|c| c.api_type == ProviderApiType::ComfyUi);
                if is_comfy {
                    updated_session
                        .drawing
                        .comfy_workflow_id
                        .as_deref()
                        .or(updated_session.drawing.model.as_deref())
                        .is_some_and(|s| !s.trim().is_empty())
                } else {
                    updated_session
                        .drawing
                        .model
                        .as_deref()
                        .is_some_and(|s| !s.trim().is_empty())
                }
            })
            || config.image_primary.is_enabled();
        if !has_route {
            return;
        }

        let mgr = Arc::clone(self);
        let sid = updated_session.id.clone();
        let tid = turn_id.to_string();
        let cfg = config.clone();
        let bus = event_bus.clone();
        let has_chatu8 = updated_session
            .drawing
            .chatu8_preset_id
            .as_deref()
            .map(str::trim)
            .is_some_and(|s| !s.is_empty());

        tokio::spawn(async move {
            {
                let mut active = mgr
                    .generating_cg_sessions
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                if !active.insert(sid.clone()) {
                    return;
                }
            }
            struct AutoCgGuard {
                mgr: Arc<TheaterManager>,
                sid: String,
            }
            impl Drop for AutoCgGuard {
                fn drop(&mut self) {
                    let mut active = self
                        .mgr
                        .generating_cg_sessions
                        .lock()
                        .unwrap_or_else(|e| e.into_inner());
                    active.remove(&self.sid);
                }
            }
            let _guard = AutoCgGuard {
                mgr: Arc::clone(&mgr),
                sid: sid.clone(),
            };

            if has_chatu8 {
                match mgr
                    .plan_inline_illustrations_for_turn(&sid, &tid, &cfg, None, None, None)
                    .await
                {
                    Ok(_) => {
                        emit_theater_event(
                            &bus,
                            EventKind::StateChanged,
                            OperationStatus::Delta,
                            json!({
                                "domain": "theater",
                                "event": "inline_cg_updated",
                                "sessionId": sid,
                                "turnId": tid,
                                "phase": "planned",
                            }),
                        );
                        if let Err(err) = mgr
                            .render_all_inline_illustrations(&sid, &tid, &cfg, &bus)
                            .await
                        {
                            tracing::warn!("Theater auto inline-CG render error: {err}");
                        }
                    }
                    Err(err) => {
                        tracing::warn!("Theater auto inline-CG planning failed: {err}");
                        emit_theater_event(
                            &bus,
                            EventKind::StateChanged,
                            OperationStatus::Delta,
                            json!({
                                "domain": "theater",
                                "event": "cg_error",
                                "sessionId": sid,
                                "turnId": tid,
                                "error": err.to_string(),
                            }),
                        );
                    }
                }
                return;
            }

            match mgr
                .generate_cg_for_turn(&sid, &tid, &cfg, TheaterGenerateCgOptions::default())
                .await
            {
                Ok(val) => {
                    if let Some(img_path) = val.get("imagePath").and_then(Value::as_str) {
                        emit_theater_event(
                            &bus,
                            EventKind::StateChanged,
                            OperationStatus::Delta,
                            json!({
                                "domain": "theater",
                                "event": "cg_ready",
                                "sessionId": sid,
                                "turnId": tid,
                                "imagePath": img_path,
                                "status": val.get("status").and_then(Value::as_str).unwrap_or("generated"),
                            }),
                        );
                    }
                }
                Err(err) => {
                    tracing::warn!("Theater auto-CG generation failed: {err}");
                    emit_theater_event(
                        &bus,
                        EventKind::StateChanged,
                        OperationStatus::Delta,
                        json!({
                            "domain": "theater",
                            "event": "cg_error",
                            "sessionId": sid,
                            "turnId": tid,
                            "error": err.to_string(),
                        }),
                    );
                }
            }
        });
    }

    pub(super) async fn resolve_visual_prompt_for_turn(
        &self,
        session: &TheaterSession,
        card: &CharacterCard,
        turn: &TheaterTurn,
        config: &RuntimeConfig,
        allow_llm_distill: bool,
    ) -> (String, bool) {
        let (prompt, used_llm, _) = self
            .resolve_visual_prompt_for_turn_with_overrides(
                session,
                card,
                turn,
                config,
                allow_llm_distill,
                None,
                None,
                None,
            )
            .await;
        (prompt, used_llm)
    }

    pub(super) async fn resolve_visual_prompt_for_turn_with_overrides(
        &self,
        session: &TheaterSession,
        card: &CharacterCard,
        turn: &TheaterTurn,
        config: &RuntimeConfig,
        allow_llm_distill: bool,
        prompt_template_override: Option<&str>,
        style_prefix_override: Option<&str>,
        custom_distill_override: Option<&str>,
    ) -> (String, bool, Option<String>) {
        let effective_style_prefix = style_prefix_override
            .unwrap_or(session.drawing.style_prefix.as_str())
            .trim();
        let mut deterministic = build_deterministic_cg_prompt(
            card,
            turn,
            session.current_scene_tag.as_deref(),
            session.current_lighting.as_deref(),
            effective_style_prefix,
        );
        if session.drawing.use_visual_continuity {
            if let Some(primary_dna) = session
                .drawing
                .visual_dna_map
                .get(card.name.trim())
                .map(String::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                if !deterministic
                    .to_ascii_lowercase()
                    .contains(&primary_dna.to_ascii_lowercase())
                {
                    deterministic = format!("{primary_dna}, {deterministic}");
                }
            }
        }
        if !allow_llm_distill {
            return (deterministic, false, None);
        }

        let cleaned_prose = extract_clean_turn_prose_for_cg(turn);
        if cleaned_prose.is_empty() {
            return (deterministic, false, None);
        }

        let Ok((client, llm_model)) = Self::resolve_distill_client_and_model(session, config) else {
            return (deterministic, false, None);
        };

        let (worldbooks, preset_framing) = {
            let catalog = self.lock_catalog();
            let worldbooks = if session.drawing.use_visual_continuity {
                collect_active_worldbooks(&catalog, session, Some(card))
            } else {
                Vec::new()
            };
            let persona = resolve_effective_persona(&catalog, Some(session));
            let framing = resolve_sidecar_preset_framing(&catalog, session, card, &persona);
            (worldbooks, framing)
        };

        let template = prompt_template_override
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(session.drawing.prompt_template.trim());
        let custom_instruction = custom_distill_override
            .unwrap_or(session.drawing.custom_distill_prompt.as_str())
            .trim();
        let style_note = if effective_style_prefix.is_empty() {
            match template {
                "anima3_hybrid" => String::new(),
                "danbooru_tags" => "masterpiece, best quality, anime illustration".to_string(),
                "moss_nl" => "best quality, highres, detailed anime illustration".to_string(),
                _ => "Japanese anime light novel illustration, painterly cinematic lighting, expressive character art, clean composition".to_string(),
            }
        } else {
            effective_style_prefix.to_string()
        };
        let continuity_pack = if session.drawing.use_visual_continuity {
            build_visual_continuity_context(session, card, &worldbooks, turn, &cleaned_prose)
        } else {
            let char_desc: String = card.description.trim().chars().take(600).collect();
            format!("Character: {}\nAppearance & Bio: {char_desc}", card.name)
        };
        let prose_excerpt: String = cleaned_prose.chars().take(1800).collect();
        let scene = session.current_scene_tag.as_deref().unwrap_or("unspecified");
        let lighting = session.current_lighting.as_deref().unwrap_or("cinematic");

        let (system_prompt, user_msg) = match template {
            "anima3_hybrid" => (
                "You are an expert anime image-prompt engineer following the Anima3 V89 single-line protocol. Output ONLY one lowercase English prompt line with no preamble, no markdown fences, and no negative prompt terms.",
                format!(
                    "{continuity_pack}\nScene Tag: {scene}\nOptional Style Prefix: {style_note}\n\nStory Passage:\n{prose_excerpt}\n\nWrite ONE Anima3 V89-compliant single-line lowercase English prompt (comma+space separated, spaces not underscores in multi-word tags):\n- Strict slot order: sfw/nsfw -> count/gender (e.g. 1girl, solo or 1girl, 1boy) -> camera/shot/angle/focal -> LEADING natural-language sentence (subjects, spatial relation & composition ONLY, ending with a period, NO environment in NL) -> character group(s) (immutable appearance DNA + CURRENT story clothing/state, pose, expression) -> environment/weather/mood tags AT THE VERY END.\n- FORBIDDEN: quality tags (masterpiece, best quality, score_*), artist names, weight syntax `(tag:1.2)`, underscores in Danbooru tags, and lighting/color-grade/optical tags (no sidelighting, natural lighting, bokeh, dramatic shadows; keep weather like rain/snow/fog/steam only).\n- Strictly visual positive prompt only—no speech bubbles, no UI, no watermarks. Output ONLY the single prompt line.",
                ),
            ),
            "moss_nl" => (
                "You are an expert visual-novel prompt engineer following the Moss V22 natural-language protocol. Output ONLY one lowercase English prompt line with no preamble, no markdown fences, and no negative prompt terms.",
                format!(
                    "{continuity_pack}\nScene Tag: {scene}\nLighting: {lighting}\nDesired Style: {style_note}\n\nStory Passage:\n{prose_excerpt}\n\nWrite ONE Moss V22-compliant single-line lowercase English prompt:\n- Slot order: optional quality -> subject count (1girl / 1boy / etc.) -> character name(s) -> camera/shot/angle tag -> cohesive natural-language description covering immutable appearance DNA, CURRENT story clothing/state, concrete pose & body-part interactions, vivid facial expression & gaze, and setting/lighting/atmosphere.\n- Use spaces instead of underscores for multi-word tags. Lighting and atmospheric tags ARE allowed.\n- Strictly visual positive prompt only—no speech bubbles, no UI, no meta-commentary, no watermarks. Output ONLY the single prompt line.",
                ),
            ),
            "danbooru_tags" => (
                "You are an expert anime Danbooru tag prompt engineer for Illustrious/NoobAI/SDXL models. Output ONLY comma-separated English Danbooru tags with no preamble, no prose paragraphs, no markdown fences, and no negative tags.",
                format!(
                    "{continuity_pack}\nScene Tag: {scene}\nLighting: {lighting}\nDesired Style: {style_note}\n\nStory Passage:\n{prose_excerpt}\n\nConvert the most iconic visual moment of this passage into 25-45 comma-separated English Danbooru tags covering: quality tags, subject count (e.g. 1girl / 1boy), immutable hair/eye color & traits from Visual DNA, CURRENT story outfit/state details, pose, facial expression, camera angle/framing, background setting, lighting, and atmosphere. Strictly visual positive tags only—no speech bubbles, no text/UI, no negative tags. Output ONLY the comma-separated tag list.",
                ),
            ),
            "custom" if !custom_instruction.is_empty() => (
                "You are an expert visual-novel art director converting story passages into image-generation prompts. Follow the user's custom formatting instructions strictly and output ONLY the final prompt text with no preamble or markdown fences.",
                format!(
                    "{continuity_pack}\nScene Tag: {scene}\nLighting: {lighting}\nDesired Style: {style_note}\n\nStory Passage:\n{prose_excerpt}\n\nCustom Prompt Formatting Instructions:\n{custom_instruction}\n\nOutput ONLY the final visual prompt text.",
                ),
            ),
            _ => (
                "You are an expert visual-novel art director who converts narrative passages into crisp, vivid, self-contained image-generation prompts. Output only the raw visual prompt with no preamble or markdown fences.",
                format!(
                    "{continuity_pack}\nScene Tag: {scene}\nLighting: {lighting}\nDesired Style: {style_note}\n\nStory Passage:\n{prose_excerpt}\n\nWrite ONE rich, concrete English image-generation prompt (90-180 words) depicting the single most iconic visual moment of this passage. Describe: immutable subject appearance (hair/eyes/build), CURRENT clothing & physical state from the story, posture, facial expression, camera framing, environment details, color palette, and lighting. Keep it strictly visual—no speech bubbles, no UI, no captions, no meta-commentary, no watermarks. Output ONLY the prompt text.",
                ),
            ),
        };
        let mut messages = vec![
            json!({
                "role": "system",
                "content": system_prompt
            }),
            json!({
                "role": "user",
                "content": user_msg
            }),
        ];
        apply_sidecar_preset_framing(&mut messages, &preset_framing);
        let sampling = crate::domain::stage::SamplingParams {
            max_tokens: Some(2048),
            temperature: Some(0.42),
            ..Default::default()
        };
        let thinking = sidecar_thinking_mode_for(client.api_type(), &llm_model);
        match client
            .chat_raw_messages_once(&llm_model, &messages, Some(&sampling), thinking)
            .await
        {
            Ok(reply) => sanitize_distilled_cg_prompt_reply(
                &reply.content,
                effective_style_prefix,
                &deterministic,
                &llm_model,
            ),
            Err(err) => (
                deterministic,
                false,
                Some(format!(
                    "提炼模型「{llm_model}」调用失败（{err}），已自动回退为本地规则提示词。"
                )),
            ),
        }
    }

    pub async fn draft_cg_prompt_for_turn(
        &self,
        session_id: &str,
        turn_id: &str,
        config: &RuntimeConfig,
    ) -> Result<Value> {
        self.draft_cg_prompt_for_turn_with_overrides(
            session_id, turn_id, config, None, None, None,
        )
        .await
    }

    pub async fn draft_cg_prompt_for_turn_with_overrides(
        &self,
        session_id: &str,
        turn_id: &str,
        config: &RuntimeConfig,
        prompt_template_override: Option<&str>,
        style_prefix_override: Option<&str>,
        custom_distill_override: Option<&str>,
    ) -> Result<Value> {
        let (session, card, turn) = {
            let mut catalog = self.lock_catalog();
            let session = catalog
                .sessions
                .get_cloned(session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            let card = catalog
                .cards
                .get_cloned(&session.card_id)
                .ok_or_else(|| AppError::NotFound("Theater card missing".into()))?;
            let turn = session
                .turns
                .iter()
                .find(|t| t.id == turn_id)
                .or_else(|| {
                    session
                        .story_nodes
                        .iter()
                        .find(|n| n.id == turn_id || n.stage_turn.id == turn_id)
                        .map(|n| &n.stage_turn)
                })
                .cloned()
                .ok_or_else(|| AppError::NotFound("Theater turn not found".into()))?;
            (session, card, turn)
        };

        let (prompt, used_llm, warning) = self
            .resolve_visual_prompt_for_turn_with_overrides(
                &session,
                &card,
                &turn,
                config,
                session.drawing.distill_prompt_with_llm,
                prompt_template_override,
                style_prefix_override,
                custom_distill_override,
            )
            .await;

        let effective_provider = session
            .drawing
            .provider
            .clone()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| {
                config
                    .image_primary
                    .is_enabled()
                    .then(|| config.image_primary.provider.clone())
            });
        let effective_model = session
            .drawing
            .model
            .clone()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| {
                config
                    .image_primary
                    .is_enabled()
                    .then(|| config.image_primary.model.clone())
            });
        let effective_api_type = effective_provider
            .as_deref()
            .and_then(|p| config.providers.get(p))
            .map(|cfg| cfg.api_type.as_str().to_string());
        let is_elaina = card.id == BUILTIN_ELAINA_CARD_ID;
        let has_card_ref = is_elaina
            || card.avatar_path.as_deref().is_some_and(|p| Path::new(p).is_file())
            || card
                .expression_sprites
                .values()
                .any(|p| Path::new(p).is_file());

        Ok(json!({
            "prompt": prompt,
            "usedLlm": used_llm,
            "warning": warning,
            "effectiveProvider": effective_provider,
            "effectiveModel": effective_model,
            "effectiveApiType": effective_api_type,
            "hasCardReference": has_card_ref,
            "isElainaCard": is_elaina,
        }))
    }

    pub async fn generate_cg_for_turn(
        &self,
        session_id: &str,
        turn_id: &str,
        config: &RuntimeConfig,
        opts: TheaterGenerateCgOptions,
    ) -> Result<Value> {
        let (session, card, turn) = {
            let mut catalog = self.lock_catalog();
            let session = catalog
                .sessions
                .get_cloned(session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            let card = catalog
                .cards
                .get_cloned(&session.card_id)
                .ok_or_else(|| AppError::NotFound("Theater card missing".into()))?;
            let turn = session
                .turns
                .iter()
                .find(|t| t.id == turn_id)
                .or_else(|| {
                    session
                        .story_nodes
                        .iter()
                        .find(|n| n.id == turn_id || n.stage_turn.id == turn_id)
                        .map(|n| &n.stage_turn)
                })
                .cloned()
                .ok_or_else(|| AppError::NotFound("Theater turn not found".into()))?;
            (session, card, turn)
        };

        let prompt = match opts.prompt.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(custom) => custom.to_string(),
            None => {
                let (drafted, _) = self
                    .resolve_visual_prompt_for_turn(
                        &session,
                        &card,
                        &turn,
                        config,
                        session.drawing.distill_prompt_with_llm,
                    )
                    .await;
                drafted
            }
        };

        let explicit_provider = opts
            .provider
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or_else(|| session.drawing.provider.as_deref().filter(|s| !s.trim().is_empty()));
        let explicit_workflow_id = opts
            .comfy_workflow_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or_else(|| {
                session
                    .drawing
                    .comfy_workflow_id
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
            });
        let explicit_model = opts
            .model
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or_else(|| session.drawing.model.as_deref().filter(|s| !s.trim().is_empty()))
            .or(explicit_workflow_id);
        let route_override = match (explicit_provider, explicit_model) {
            (Some(p), Some(m)) => Some(DrawingRoute {
                provider: p.to_string(),
                model: m.to_string(),
            }),
            _ => None,
        };
        let effective_provider = route_override
            .as_ref()
            .map(|r| r.provider.as_str())
            .or_else(|| {
                config
                    .image_primary
                    .is_enabled()
                    .then_some(config.image_primary.provider.as_str())
            });
        let comfy_workflow_json = self.resolve_comfy_workflow_json(
            config,
            effective_provider,
            opts.comfy_workflow_id.as_deref(),
            session.drawing.comfy_workflow_id.as_deref(),
            explicit_model.or_else(|| {
                config
                    .image_primary
                    .is_enabled()
                    .then_some(config.image_primary.model.as_str())
            }),
        )?;
        let effective_negative_prompt = opts
            .negative_prompt
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or_else(|| {
                let saved = session.drawing.negative_prompt.trim();
                (!saved.is_empty()).then_some(saved)
            })
            .map(ToOwned::to_owned);

        let is_comfy = effective_provider == Some(MANAGED_COLAB_PROVIDER_ID)
            || effective_provider
                .and_then(|p| config.providers.get(p))
                .is_some_and(|c| c.api_type == ProviderApiType::ComfyUi);
        let desired_cg_size = opts
            .size
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or(session.drawing.size.as_deref())
            .map(|raw_sz| {
                if is_comfy {
                    raw_sz.to_string()
                } else {
                    map_size_for_non_comfy_provider(raw_sz)
                }
            })
            .or_else(|| Some("1536x1024".into()));

        let drawing_options = DrawingOptions {
            size: desired_cg_size,
            quality: opts
                .quality
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
                .or_else(|| session.drawing.quality.clone()),
            negative_prompt: effective_negative_prompt,
            comfy_workflow_json,
            seed: None,
        };

        let is_elaina_card = card.id == BUILTIN_ELAINA_CARD_ID;
        let use_card_ref = opts
            .use_card_reference
            .unwrap_or(session.drawing.use_card_reference);
        let use_elaina_settei = is_elaina_card && use_card_ref && !is_comfy;
        let extra_references = if !use_elaina_settei && use_card_ref {
            let emotion = turn.beats.last().map(|b| b.emotion.as_str());
            load_card_reference_image(&card, emotion).into_iter().collect()
        } else {
            Vec::new()
        };

        let cg_tag = format!(
            "cg_{}_{}",
            turn.id,
            session.current_scene_tag.as_deref().unwrap_or("moment")
        );
        let key = SceneCacheKey::new(
            SceneVisualKind::EventCg,
            &cg_tag,
            session.current_lighting.as_deref(),
            Some("anime_cg"),
        );

        let gen_params = SceneGenerationParams {
            route_override: route_override.clone(),
            use_elaina_settei,
            force_regenerate: opts.force || opts.prompt.is_some(),
            extra_references,
        };

        let effective_config =
            self.runtime_config_with_managed_colab(config, effective_provider);
        let resolution = self
            .scene_visuals
            .resolve_or_generate_with_params(
                &effective_config,
                &key,
                &prompt,
                &drawing_options,
                &gen_params,
            )
            .await?;

        if let Some(path) = &resolution.image_path {
            let path_str = path.to_string_lossy().to_string();
            let mut catalog = self.lock_catalog();
            if let Some(session) = catalog.sessions.get_mut(session_id) {
                if let Some(t) = session.turns.iter_mut().find(|t| t.id == turn_id) {
                    t.cg_path = Some(path_str.clone());
                    t.cg_prompt = Some(prompt.clone());
                }
                for node in &mut session.story_nodes {
                    if node.stage_turn.id == turn_id || node.id == turn_id {
                        node.stage_turn.cg_path = Some(path_str.clone());
                        node.stage_turn.cg_prompt = Some(prompt.clone());
                    }
                }
                session.updated_at = Utc::now().to_rfc3339();
            }
            self.save_single_session(&mut catalog, session_id)?;
        }

        let used_provider = route_override
            .as_ref()
            .map(|r| r.provider.as_str())
            .or_else(|| config.image_primary.is_enabled().then_some(config.image_primary.provider.as_str()));
        let used_model = route_override
            .as_ref()
            .map(|r| r.model.as_str())
            .or_else(|| config.image_primary.is_enabled().then_some(config.image_primary.model.as_str()));

        Ok(json!({
            "status": match resolution.status {
                SceneVisualStatus::CacheHit => "cache_hit",
                SceneVisualStatus::Generated => "generated",
                SceneVisualStatus::DegradedUnconfigured => "unconfigured",
            },
            "imagePath": resolution.image_path.map(|p| p.to_string_lossy().to_string()),
            "prompt": prompt,
            "provider": used_provider,
            "model": used_model,
            "detail": resolution.detail,
        }))
    }

    pub fn list_chatu8_presets(&self) -> Result<Value> {
        let presets = chatu8_preset::list_chatu8_presets(&self.project_root)?;
        Ok(json!({ "presets": presets }))
    }

    pub fn import_chatu8_preset(
        &self,
        raw_json: &str,
        name_override: Option<&str>,
        explicit_id: Option<&str>,
    ) -> Result<Value> {
        let summary = chatu8_preset::import_chatu8_preset(
            &self.project_root,
            raw_json,
            name_override,
            explicit_id,
        )?;
        Ok(json!({ "preset": summary }))
    }

    pub fn delete_chatu8_preset(&self, preset_id: &str) -> Result<bool> {
        chatu8_preset::delete_chatu8_preset(&self.project_root, preset_id)
    }

    /// Run an imported `st-chatu8` multi-image prompt preset against a turn's prose,
    /// parse `<images><image><regex>/<title_styled>/<size>/<prompts>` blocks, and persist
    /// them as `inline_illustrations` (`status: "planned"`) on the turn.
    pub async fn plan_inline_illustrations_for_turn(
        &self,
        session_id: &str,
        turn_id: &str,
        config: &RuntimeConfig,
        preset_id_override: Option<&str>,
        image_count_override: Option<u32>,
        user_requirement: Option<&str>,
    ) -> Result<Value> {
        let (session, card, worldbooks, turn, preset_framing) = {
            let mut catalog = self.lock_catalog();
            let session = catalog
                .sessions
                .get_cloned(session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            let card = catalog
                .cards
                .get_cloned(&session.card_id)
                .ok_or_else(|| AppError::NotFound("Theater card missing".into()))?;
            let worldbooks = collect_active_worldbooks(&catalog, &session, Some(&card));
            let persona = resolve_effective_persona(&catalog, Some(&session));
            let preset_framing =
                resolve_sidecar_preset_framing(&catalog, &session, &card, &persona);
            let turn = session
                .turns
                .iter()
                .find(|t| t.id == turn_id)
                .or_else(|| {
                    session
                        .story_nodes
                        .iter()
                        .find(|n| n.id == turn_id || n.stage_turn.id == turn_id)
                        .map(|n| &n.stage_turn)
                })
                .cloned()
                .ok_or_else(|| AppError::NotFound("Theater turn not found".into()))?;
            (session, card, worldbooks, turn, preset_framing)
        };

        let preset_id = preset_id_override
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or_else(|| {
                session
                    .drawing
                    .chatu8_preset_id
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
            })
            .ok_or_else(|| {
                AppError::Config("未选择 st-chatu8 多图预设，请先在插画工坊导入并选择预设。".into())
            })?;
        let preset = chatu8_preset::load_chatu8_preset(&self.project_root, preset_id)?;

        let prose = extract_clean_turn_prose_for_cg(&turn);
        if prose.trim().is_empty() {
            return Err(AppError::Parse("当前页面没有可供分镜规划的正文内容。".into()));
        }

        let visual_ctx = if session.drawing.use_visual_continuity {
            Some(build_visual_continuity_context(
                &session,
                &card,
                &worldbooks,
                &turn,
                &prose,
            ))
        } else {
            None
        };

        let count_opt = image_count_override.or(session.drawing.chatu8_image_count);
        let mut compiled = chatu8_preset::compile_chatu8_messages_with_context(
            &preset,
            &prose,
            user_requirement.unwrap_or(""),
            count_opt,
            visual_ctx.as_deref(),
            Some(&session.drawing.visual_dna_map),
        );
        apply_sidecar_preset_framing(&mut compiled.messages, &preset_framing);

        let (client, llm_model) = Self::resolve_distill_client_and_model(&session, config)?;

        let sampling = crate::domain::stage::SamplingParams {
            max_tokens: Some(4096),
            temperature: Some(0.55),
            ..Default::default()
        };
        let thinking = sidecar_thinking_mode_for(client.api_type(), &llm_model);
        let reply = client
            .chat_raw_messages_once(&llm_model, &compiled.messages, Some(&sampling), thinking)
            .await?;
        if let Some(err_kind) =
            detect_proxy_error(&reply.content, SanitizeProfile::SidecarStructured)
        {
            return Err(AppError::Other(format!(
                "多图分镜规划模型「{llm_model}」返回异常：{}",
                err_kind.sidecar_message_for("多图分镜规划")
            )));
        }

        let planned = chatu8_preset::parse_chatu8_images_output_with_dna(
            &reply.content,
            Some(&compiled.payload_tag),
            Some(&session.drawing.visual_dna_map),
        );
        if planned.is_empty() {
            return Err(AppError::Parse(
                "LLM 未输出可解析的 <image><prompts>...</prompts></image> 块，请检查所选对话模型或重试。".into(),
            ));
        }

        let illustrations: Vec<TheaterInlineIllustration> = planned
            .into_iter()
            .enumerate()
            .map(|(idx, item)| TheaterInlineIllustration {
                id: format!("icg_{}_{}", Utc::now().timestamp_millis(), idx + 1),
                anchor_text: item.anchor_text,
                title: item.title,
                prompt: item.prompt,
                size: item.size,
                layout_json: item.layout_json,
                image_path: None,
                status: "planned".into(),
                error: None,
            })
            .collect();

        let updated_session = {
            let mut catalog = self.lock_catalog();
            let target = catalog
                .sessions
                .get_mut(session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            if let Some(t) = target.turns.iter_mut().find(|t| t.id == turn_id) {
                t.inline_illustrations = illustrations.clone();
            }
            for node in &mut target.story_nodes {
                if node.stage_turn.id == turn_id || node.id == turn_id {
                    node.stage_turn.inline_illustrations = illustrations.clone();
                }
            }
            target.updated_at = Utc::now().to_rfc3339();
            let cloned = target.clone();
            self.save_single_session(&mut catalog, session_id)?;
            cloned
        };

        Ok(json!({
            "session": serialize_session_for_ipc(&updated_session)?,
            "illustrations": illustrations,
            "activeEntries": compiled.active_entry_count,
            "triggeredEntries": compiled.triggered_entry_count,
        }))
    }

    /// Render one planned inline illustration via the active drawing backend (ComfyUI / OpenAI / Gemini / Vertex).
    pub async fn render_inline_illustration(
        &self,
        session_id: &str,
        turn_id: &str,
        illustration_id: &str,
        config: &RuntimeConfig,
        opts: TheaterGenerateCgOptions,
        event_bus: Option<&EventBus>,
    ) -> Result<Value> {
        let (session, card, turn, target_item) = {
            let mut catalog = self.lock_catalog();
            let session = catalog
                .sessions
                .get_cloned(session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            let card = catalog
                .cards
                .get_cloned(&session.card_id)
                .ok_or_else(|| AppError::NotFound("Theater card missing".into()))?;
            let turn = session
                .turns
                .iter()
                .find(|t| t.id == turn_id)
                .or_else(|| {
                    session
                        .story_nodes
                        .iter()
                        .find(|n| n.id == turn_id || n.stage_turn.id == turn_id)
                        .map(|n| &n.stage_turn)
                })
                .cloned()
                .ok_or_else(|| AppError::NotFound("Theater turn not found".into()))?;
            let item = turn
                .inline_illustrations
                .iter()
                .find(|i| i.id == illustration_id)
                .cloned()
                .ok_or_else(|| AppError::NotFound("未找到目标内嵌插图条目".into()))?;
            (session, card, turn, item)
        };

        let prompt = opts
            .prompt
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(target_item.prompt.as_str())
            .to_string();

        let explicit_provider = opts
            .provider
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or_else(|| session.drawing.provider.as_deref().filter(|s| !s.trim().is_empty()));
        let explicit_workflow_id = opts
            .comfy_workflow_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or_else(|| {
                session
                    .drawing
                    .comfy_workflow_id
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
            });
        let explicit_model = opts
            .model
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or_else(|| session.drawing.model.as_deref().filter(|s| !s.trim().is_empty()))
            .or(explicit_workflow_id);
        let route_override = match (explicit_provider, explicit_model) {
            (Some(p), Some(m)) => Some(DrawingRoute {
                provider: p.to_string(),
                model: m.to_string(),
            }),
            _ => None,
        };
        let effective_provider = route_override
            .as_ref()
            .map(|r| r.provider.as_str())
            .or_else(|| {
                config
                    .image_primary
                    .is_enabled()
                    .then_some(config.image_primary.provider.as_str())
            });
        let is_comfy = effective_provider == Some(MANAGED_COLAB_PROVIDER_ID)
            || effective_provider
                .and_then(|p| config.providers.get(p))
                .is_some_and(|c| c.api_type == ProviderApiType::ComfyUi);
        let comfy_workflow_json = self.resolve_comfy_workflow_json(
            config,
            effective_provider,
            opts.comfy_workflow_id.as_deref(),
            session.drawing.comfy_workflow_id.as_deref(),
            explicit_model.or_else(|| {
                config
                    .image_primary
                    .is_enabled()
                    .then_some(config.image_primary.model.as_str())
            }),
        )?;

        let desired_size = opts
            .size
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or(target_item.size.as_deref())
            .or(session.drawing.size.as_deref())
            .map(|raw_sz| {
                if is_comfy {
                    raw_sz.to_string()
                } else {
                    map_size_for_non_comfy_provider(raw_sz)
                }
            });

        let effective_negative_prompt = opts
            .negative_prompt
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or_else(|| {
                let saved = session.drawing.negative_prompt.trim();
                (!saved.is_empty()).then_some(saved)
            })
            .map(ToOwned::to_owned);

        let drawing_options = DrawingOptions {
            size: desired_size,
            quality: opts
                .quality
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
                .or_else(|| session.drawing.quality.clone()),
            negative_prompt: effective_negative_prompt,
            comfy_workflow_json,
            seed: None,
        };

        let is_elaina_card = card.id == BUILTIN_ELAINA_CARD_ID;
        let use_card_ref = opts
            .use_card_reference
            .unwrap_or(session.drawing.use_card_reference);
        let use_elaina_settei = is_elaina_card && use_card_ref && !is_comfy;
        let extra_references = if !use_elaina_settei && use_card_ref {
            let emotion = turn.beats.last().map(|b| b.emotion.as_str());
            load_card_reference_image(&card, emotion).into_iter().collect()
        } else {
            Vec::new()
        };

        let cg_tag = format!("icg_{}_{}", turn.id, illustration_id);
        let key = SceneCacheKey::new(
            SceneVisualKind::EventCg,
            &cg_tag,
            session.current_lighting.as_deref(),
            Some("inline_cg"),
        );
        let effective_config =
            self.runtime_config_with_managed_colab(config, effective_provider);
        let gen_params = SceneGenerationParams {
            route_override,
            use_elaina_settei,
            force_regenerate: opts.force || target_item.image_path.is_some(),
            extra_references,
        };

        let gen_res = self
            .scene_visuals
            .resolve_or_generate_with_params(
                &effective_config,
                &key,
                &prompt,
                &drawing_options,
                &gen_params,
            )
            .await;

        let (next_status, next_path, next_err) = match gen_res {
            Ok(res) if res.image_path.is_some() => (
                "ready".to_string(),
                res.image_path.map(|p| p.to_string_lossy().to_string()),
                None,
            ),
            Ok(res) => (
                "error".to_string(),
                None,
                Some(
                    res.detail
                        .unwrap_or_else(|| "未配置绘图模型或工作流".into()),
                ),
            ),
            Err(err) => ("error".to_string(), None, Some(err.to_string())),
        };

        let mut updated_item = target_item.clone();
        updated_item.prompt = prompt;
        updated_item.status = next_status.clone();
        if next_path.is_some() {
            updated_item.image_path = next_path.clone();
        }
        updated_item.error = next_err.clone();

        let updated_session = {
            let mut catalog = self.lock_catalog();
            let target = catalog
                .sessions
                .get_mut(session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            if let Some(t) = target.turns.iter_mut().find(|t| t.id == turn_id) {
                if let Some(slot) = t
                    .inline_illustrations
                    .iter_mut()
                    .find(|i| i.id == illustration_id)
                {
                    *slot = updated_item.clone();
                }
            }
            for node in &mut target.story_nodes {
                if node.stage_turn.id == turn_id || node.id == turn_id {
                    if let Some(slot) = node
                        .stage_turn
                        .inline_illustrations
                        .iter_mut()
                        .find(|i| i.id == illustration_id)
                    {
                        *slot = updated_item.clone();
                    }
                }
            }
            target.updated_at = Utc::now().to_rfc3339();
            let cloned = target.clone();
            self.save_single_session(&mut catalog, session_id)?;
            cloned
        };

        if let Some(bus) = event_bus {
            emit_theater_event(
                bus,
                EventKind::StateChanged,
                OperationStatus::Delta,
                json!({
                    "domain": "theater",
                    "event": "inline_cg_updated",
                    "sessionId": session_id,
                    "turnId": turn_id,
                    "illustrationId": illustration_id,
                    "status": next_status,
                }),
            );
        }

        if let Some(err_msg) = next_err {
            return Err(AppError::Api(err_msg));
        }

        Ok(json!({
            "session": serialize_session_for_ipc(&updated_session)?,
            "illustration": updated_item,
        }))
    }

    pub async fn render_all_inline_illustrations(
        &self,
        session_id: &str,
        turn_id: &str,
        config: &RuntimeConfig,
        event_bus: &EventBus,
    ) -> Result<Value> {
        let pending_ids: Vec<String> = {
            let mut catalog = self.lock_catalog();
            let session = catalog
                .sessions
                .get(session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            let turn = session
                .turns
                .iter()
                .find(|t| t.id == turn_id)
                .or_else(|| {
                    session
                        .story_nodes
                        .iter()
                        .find(|n| n.id == turn_id || n.stage_turn.id == turn_id)
                        .map(|n| &n.stage_turn)
                })
                .ok_or_else(|| AppError::NotFound("Theater turn not found".into()))?;
            turn.inline_illustrations
                .iter()
                .filter(|i| i.status != "ready" || i.image_path.is_none())
                .map(|i| i.id.clone())
                .collect()
        };

        let mut rendered = 0usize;
        let mut failed = 0usize;
        for id in pending_ids {
            match self
                .render_inline_illustration(
                    session_id,
                    turn_id,
                    &id,
                    config,
                    TheaterGenerateCgOptions::default(),
                    Some(event_bus),
                )
                .await
            {
                Ok(_) => rendered += 1,
                Err(_) => failed += 1,
            }
        }
        let session = self.get_session(session_id)?;
        Ok(json!({
            "session": serialize_session_for_ipc(&session)?,
            "rendered": rendered,
            "failed": failed,
        }))
    }

    pub fn delete_inline_illustration(
        &self,
        session_id: &str,
        turn_id: &str,
        illustration_id: &str,
    ) -> Result<TheaterSession> {
        let mut catalog = self.lock_catalog();
        let target = catalog
            .sessions
            .get_mut(session_id)
            .ok_or_else(|| {
                AppError::NotFound(format!("Theater session '{session_id}' not found"))
            })?;
        if let Some(t) = target.turns.iter_mut().find(|t| t.id == turn_id) {
            t.inline_illustrations.retain(|i| i.id != illustration_id);
        }
        for node in &mut target.story_nodes {
            if node.stage_turn.id == turn_id || node.id == turn_id {
                node.stage_turn
                    .inline_illustrations
                    .retain(|i| i.id != illustration_id);
            }
        }
        target.updated_at = Utc::now().to_rfc3339();
        let cloned = target.clone();
        self.save_single_session(&mut catalog, session_id)?;
        Ok(cloned)
    }

    /// 1-click AI extraction of immutable character appearance anchors (Visual DNA) from the
    /// character card, embedded/linked worldbooks, and recent story turns. Merges extracted
    /// entries into `session.drawing.visual_dna_map` and persists via `save_single_session`.
    pub async fn extract_visual_dna_for_session(
        &self,
        session_id: &str,
        config: &RuntimeConfig,
    ) -> Result<Value> {
        let (session, card, worldbooks, recent_prose, preset_framing) = {
            let mut catalog = self.lock_catalog();
            let session = catalog
                .sessions
                .get_cloned(session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            let card = catalog
                .cards
                .get_cloned(&session.card_id)
                .ok_or_else(|| AppError::NotFound("Theater card missing".into()))?;
            let worldbooks = collect_active_worldbooks(&catalog, &session, Some(&card));
            let persona = resolve_effective_persona(&catalog, Some(&session));
            let preset_framing =
                resolve_sidecar_preset_framing(&catalog, &session, &card, &persona);
            let path = session.path_to_node(session.active_leaf_id.as_deref());
            let recent: String = path
                .iter()
                .rev()
                .take(4)
                .rev()
                .map(|n| extract_clean_turn_prose_for_cg(&n.stage_turn))
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join("\n---\n");
            (session, card, worldbooks, recent, preset_framing)
        };

        let (client, llm_model) = Self::resolve_distill_client_and_model(&session, config)?;

        let mut corpus_sections = Vec::new();
        corpus_sections.push(format!("Primary Card Name: {}", card.name));
        if !card.description.trim().is_empty() {
            let desc: String = card.description.trim().chars().take(4000).collect();
            corpus_sections.push(format!("### Card Description\n{desc}"));
        }
        if !card.personality.trim().is_empty() {
            let pers: String = card.personality.trim().chars().take(1000).collect();
            corpus_sections.push(format!("### Personality / Traits\n{pers}"));
        }
        if !card.scenario.trim().is_empty() {
            let scen: String = card.scenario.trim().chars().take(1000).collect();
            corpus_sections.push(format!("### Scenario\n{scen}"));
        }

        // Gather appearance-related lorebook entries from both embedded card lorebook and active worldbooks.
        let mut lore_snippets = Vec::new();
        let mut lore_chars = 0usize;
        let all_entries = card
            .lorebook
            .iter()
            .chain(worldbooks.iter().flat_map(|wb| wb.entries.iter()));
        for entry in all_entries {
            if !entry.enabled || entry.content.trim().is_empty() {
                continue;
            }
            if !looks_like_appearance_entry(&entry.name, &entry.keys, &entry.content) {
                continue;
            }
            let snippet: String = entry.content.trim().chars().take(600).collect();
            let line = format!("- [{}]: {snippet}", entry.name.trim());
            let len = line.chars().count();
            if lore_chars + len > 3200 {
                break;
            }
            lore_chars += len;
            lore_snippets.push(line);
        }
        if !lore_snippets.is_empty() {
            corpus_sections.push(format!(
                "### Character / Appearance Worldbook Entries\n{}",
                lore_snippets.join("\n")
            ));
        }
        if !recent_prose.trim().is_empty() {
            let excerpt: String = recent_prose.trim().chars().take(1600).collect();
            corpus_sections.push(format!("### Recent Story Excerpts\n{excerpt}"));
        }

        let system_prompt = "You extract immutable visual appearance anchors (Visual DNA) for anime/visual-novel image generation. Output ONLY a valid JSON object mapping each named character (using their exact canonical name as key, e.g. Chinese or English name from the source) to a concise lowercase English comma-separated visual tag string (10-28 words). STRICTLY include ONLY permanent physical traits: gender/age impression, hair color & hairstyle, eye color & gaze shape, skin tone, body build/height, and permanent distinguishing features (ears, horns, scars, moles, glasses if iconic). STRICTLY EXCLUDE transient clothing/outfits, poses, expressions, actions, and backgrounds so story-driven outfit changes are never overridden. Return raw JSON only with no markdown fences or commentary.";
        let user_prompt = format!(
            "Extract immutable Visual DNA for all named main/recurring characters in this story (up to 10 characters):\n\n{}",
            corpus_sections.join("\n\n")
        );

        let mut messages = vec![
            json!({ "role": "system", "content": system_prompt }),
            json!({ "role": "user", "content": user_prompt }),
        ];
        apply_sidecar_preset_framing(&mut messages, &preset_framing);
        let sampling = crate::domain::stage::SamplingParams {
            max_tokens: Some(2048),
            temperature: Some(0.2),
            ..Default::default()
        };
        let thinking = sidecar_thinking_mode_for(client.api_type(), &llm_model);
        let reply = client
            .chat_raw_messages_once(&llm_model, &messages, Some(&sampling), thinking)
            .await?;
        if let Some(err_kind) =
            detect_proxy_error(&reply.content, SanitizeProfile::SidecarStructured)
        {
            return Err(AppError::Other(format!(
                "外观 DNA 提取模型「{llm_model}」返回异常：{}",
                err_kind.sidecar_message_for("外观 DNA 提取")
            )));
        }

        let extracted = parse_visual_dna_json_reply(&reply.content);
        if extracted.is_empty() {
            return Err(AppError::Parse(
                "未能从模型返回中解析出角色外观 DNA JSON，请检查所选提炼模型或稍后重试。".into(),
            ));
        }

        let extracted_count = extracted.len();
        let (merged_map, updated_session) = {
            let mut catalog = self.lock_catalog();
            let target = catalog
                .sessions
                .get_mut(session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            for (name, dna) in extracted {
                target.drawing.visual_dna_map.insert(name, dna);
            }
            if target.drawing.visual_dna_map.len() > 32 {
                target.drawing.visual_dna_map = target
                    .drawing
                    .visual_dna_map
                    .clone()
                    .into_iter()
                    .take(32)
                    .collect();
            }
            target.updated_at = Utc::now().to_rfc3339();
            let merged = target.drawing.visual_dna_map.clone();
            let cloned = target.clone();
            self.save_single_session(&mut catalog, session_id)?;
            (merged, cloned)
        };

        Ok(json!({
            "visualDnaMap": merged_map,
            "extractedCount": extracted_count,
            "model": llm_model,
            "session": serialize_session_for_ipc(&updated_session)?,
        }))
    }
}

fn looks_like_appearance_entry(name: &str, keys: &[String], content: &str) -> bool {
    const APPEARANCE_HINTS: &[&str] = &[
        "外貌", "外观", "发色", "发型", "瞳色", "眼瞳", "身材", "身高", "长相", "特征",
        "体态", "容貌", "气质", "角色", "人物", "立绘", "衣着", "服饰", "hair", "eyes",
        "appearance", "build", "physique", "visual", "portrait", "character",
    ];
    let combined = format!(
        "{} {} {}",
        name.to_lowercase(),
        keys.join(" ").to_lowercase(),
        content.chars().take(400).collect::<String>().to_lowercase()
    );
    APPEARANCE_HINTS.iter().any(|h| combined.contains(h))
}

fn is_visual_state_key(path: &str) -> bool {
    const STATE_HINTS: &[&str] = &[
        "衣", "服", "装", "穿", "饰", "鞋", "袜", "裙", "帽", "位", "地", "场景",
        "时间", "天气", "状态", "心情", "情绪", "表情", "姿态", "姿势", "伤", "湿",
        "外貌", "发型", "胎记", "血", "脏", "汗", "outfit", "cloth", "dress", "wear",
        "attire", "costume", "loc", "place", "scene", "room", "time", "weather",
        "state", "status", "mood", "emotion", "pose", "condition", "appearance", "hair",
    ];
    let lower = path.to_lowercase();
    STATE_HINTS.iter().any(|h| lower.contains(h))
}

fn flatten_stat_data_for_visual(stat: &Value, max_chars: usize) -> String {
    fn walk(prefix: &str, val: &Value, priority: &mut Vec<String>, normal: &mut Vec<String>) {
        match val {
            Value::Null => {}
            Value::Bool(b) => {
                if !prefix.is_empty() {
                    let line = format!("{prefix}: {b}");
                    if is_visual_state_key(prefix) {
                        priority.push(line);
                    } else {
                        normal.push(line);
                    }
                }
            }
            Value::Number(n) => {
                if !prefix.is_empty() {
                    let line = format!("{prefix}: {n}");
                    if is_visual_state_key(prefix) {
                        priority.push(line);
                    } else {
                        normal.push(line);
                    }
                }
            }
            Value::String(s) => {
                let t = s.trim();
                if t.is_empty() || prefix.is_empty() {
                    return;
                }
                let capped: String = t.chars().take(120).collect();
                let line = format!("{prefix}: {capped}");
                if is_visual_state_key(prefix) {
                    priority.push(line);
                } else {
                    normal.push(line);
                }
            }
            Value::Array(arr) => {
                if arr.is_empty() || prefix.is_empty() {
                    return;
                }
                let scalars: Vec<String> = arr
                    .iter()
                    .take(8)
                    .filter_map(|item| match item {
                        Value::String(s) if !s.trim().is_empty() => Some(s.trim().to_string()),
                        Value::Number(n) => Some(n.to_string()),
                        Value::Bool(b) => Some(b.to_string()),
                        _ => None,
                    })
                    .collect();
                if !scalars.is_empty() {
                    let line = format!("{prefix}: [{}]", scalars.join(", "));
                    if is_visual_state_key(prefix) {
                        priority.push(line);
                    } else {
                        normal.push(line);
                    }
                }
            }
            Value::Object(map) => {
                for (k, v) in map {
                    if k.starts_with('$') || k.starts_with('_') {
                        continue;
                    }
                    let next = if prefix.is_empty() {
                        k.clone()
                    } else {
                        format!("{prefix}.{k}")
                    };
                    walk(&next, v, priority, normal);
                }
            }
        }
    }

    let mut priority = Vec::new();
    let mut normal = Vec::new();
    walk("", stat, &mut priority, &mut normal);

    let mut out = String::new();
    for line in priority.into_iter().chain(normal.into_iter()) {
        let len = line.chars().count() + 1;
        if !out.is_empty() && out.chars().count() + len > max_chars {
            break;
        }
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(&line);
    }
    out
}

fn format_memory_tables_for_visual(tables: &[TheaterMemoryTable], max_chars: usize) -> String {
    let mut out = String::new();
    for table in tables {
        if table.rows.is_empty() {
            continue;
        }
        let header = table.columns.join(" | ");
        let mut block = format!("[{}]", table.name.trim());
        if !header.trim().is_empty() {
            block.push_str(&format!(" ({header})"));
        }
        let mut added_row = false;
        for row in table.rows.iter().take(8) {
            let joined = row
                .iter()
                .map(|c| c.trim())
                .filter(|c| !c.is_empty())
                .collect::<Vec<_>>()
                .join(" | ");
            if joined.is_empty() {
                continue;
            }
            let capped_row: String = joined.chars().take(160).collect();
            let candidate_len = out.chars().count() + block.chars().count() + capped_row.chars().count() + 4;
            if candidate_len > max_chars {
                break;
            }
            block.push_str("\n- ");
            block.push_str(&capped_row);
            added_row = true;
        }
        if added_row {
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(&block);
        }
        if out.chars().count() >= max_chars {
            break;
        }
    }
    out
}

fn find_previous_turn_visual_prompt(session: &TheaterSession, turn_id: &str) -> Option<String> {
    let path = session.path_to_node(Some(turn_id));
    if path.len() >= 2 {
        for prev in path[..path.len() - 1].iter().rev().take(3) {
            if let Some(p) = prev
                .stage_turn
                .cg_prompt
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                return Some(p.chars().take(480).collect());
            }
            if let Some(ill_p) = prev
                .stage_turn
                .inline_illustrations
                .iter()
                .rev()
                .find_map(|i| {
                    let t = i.prompt.trim();
                    (!t.is_empty()).then_some(t)
                })
            {
                return Some(ill_p.chars().take(480).collect());
            }
        }
    }
    if let Some(pos) = session.turns.iter().position(|t| t.id == turn_id) {
        for prev in session.turns[..pos].iter().rev() {
            if prev.role != "stage" {
                continue;
            }
            if let Some(p) = prev
                .cg_prompt
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                return Some(p.chars().take(480).collect());
            }
            if let Some(ill_p) = prev.inline_illustrations.iter().rev().find_map(|i| {
                let t = i.prompt.trim();
                (!t.is_empty()).then_some(t)
            }) {
                return Some(ill_p.chars().take(480).collect());
            }
        }
    }
    None
}

fn resolve_turn_stat_data(session: &TheaterSession, turn: &TheaterTurn) -> Option<Value> {
    if let Some(stat) = turn.stat_data.as_ref().filter(|v| !v.is_null()) {
        return Some(stat.clone());
    }
    let path = session.path_to_node(Some(&turn.id));
    for node in path.iter().rev() {
        if let Some(stat) = node
            .stage_turn
            .stat_data
            .as_ref()
            .or(node.stat_data.as_ref())
            .filter(|v| !v.is_null())
        {
            return Some(stat.clone());
        }
    }
    None
}

/// Build the unified Visual Continuity Context Pack shared by both Single-CG prompt distillation
/// and `st-chatu8` multi-image planning:
/// 1. Static Character Visual DNA (persisted anchors + full card bio + prose-matched worldbook appearance entries)
/// 2. Dynamic Story State (current turn MVU `statData` + active-branch Memory Tables + previous turn visual prompt)
/// 3. Explicit Priority Rules (immutable traits follow Visual DNA; clothing/damage/pose/setting strictly follow current story & state)
pub(crate) fn build_visual_continuity_context(
    session: &TheaterSession,
    card: &CharacterCard,
    worldbooks: &[Worldbook],
    turn: &TheaterTurn,
    prose: &str,
) -> String {
    let mut sections: Vec<String> = Vec::new();
    let prose_lower = prose.to_lowercase();

    // Layer 1A: Immutable Character Visual DNA Map
    let dna_map = &session.drawing.visual_dna_map;
    let mut matched_dna_lines: Vec<String> = Vec::new();
    let mut has_primary_dna = false;
    let include_all_dna = dna_map.len() <= 8;
    for (name, dna) in dna_map {
        let name_t = name.trim();
        let dna_t = dna.trim();
        if name_t.is_empty() || dna_t.is_empty() {
            continue;
        }
        let is_primary = name_t.eq_ignore_ascii_case(card.name.trim())
            || card.name.to_lowercase().contains(&name_t.to_lowercase());
        if is_primary {
            has_primary_dna = true;
        }
        if include_all_dna || is_primary || prose_lower.contains(&name_t.to_lowercase()) {
            matched_dna_lines.push(format!("- {name_t}: {dna_t}"));
        }
    }
    if !matched_dna_lines.is_empty() {
        sections.push(format!(
            "### Immutable Character Visual DNA (MUST preserve hair/eyes/build/permanent traits)\n{}",
            matched_dna_lines.join("\n")
        ));
    }

    // Layer 1B: Full Card Appearance & Bio (when Visual DNA is not yet extracted for the primary character)
    let mut bio_parts = Vec::new();
    let desc_cap = if has_primary_dna { 480 } else { 1600 };
    if !card.description.trim().is_empty() {
        let desc: String = card.description.trim().chars().take(desc_cap).collect();
        bio_parts.push(desc);
    }
    if !has_primary_dna && card.description.chars().count() < 800 && !card.personality.trim().is_empty()
    {
        let pers: String = card.personality.trim().chars().take(400).collect();
        bio_parts.push(format!("Traits: {pers}"));
    }
    if !bio_parts.is_empty() {
        sections.push(format!(
            "### Character Reference ({})\n{}",
            card.name.trim(),
            bio_parts.join("\n")
        ));
    } else {
        sections.push(format!("### Primary Character\n{}", card.name.trim()));
    }

    // Layer 1C: Prose-matched Worldbook & Embedded Lorebook Appearance Snippets
    let mut scored_lore: Vec<(u8, String)> = Vec::new();
    let mut seen_names = std::collections::HashSet::new();
    for entry in card
        .lorebook
        .iter()
        .chain(worldbooks.iter().flat_map(|wb| wb.entries.iter()))
    {
        if !entry.enabled || entry.content.trim().is_empty() {
            continue;
        }
        let name_key = entry.name.trim().to_lowercase();
        let matched = (!name_key.is_empty() && prose_lower.contains(&name_key))
            || entry.keys.iter().any(|k| {
                let kt = k.trim().to_lowercase();
                !kt.is_empty() && prose_lower.contains(&kt)
            });
        if !matched {
            continue;
        }
        if !name_key.is_empty() && !seen_names.insert(name_key) {
            continue;
        }
        let is_appearance = looks_like_appearance_entry(&entry.name, &entry.keys, &entry.content);
        let priority = if is_appearance { 0 } else { 1 };
        let snippet: String = entry.content.trim().chars().take(360).collect();
        scored_lore.push((priority, format!("- [{}]: {snippet}", entry.name.trim())));
    }
    scored_lore.sort_by_key(|(p, _)| *p);
    let mut lore_out = String::new();
    for (_, line) in scored_lore.into_iter().take(4) {
        if !lore_out.is_empty() && lore_out.chars().count() + line.chars().count() + 1 > 1200 {
            break;
        }
        if !lore_out.is_empty() {
            lore_out.push('\n');
        }
        lore_out.push_str(&line);
    }
    if !lore_out.is_empty() {
        sections.push(format!(
            "### Active Worldbook Character & Setting Notes\n{lore_out}"
        ));
    }

    // Layer 2A: Dynamic MVU statData (clothing/location/state/time/mood)
    if let Some(stat) = resolve_turn_stat_data(session, turn) {
        let formatted_stat = flatten_stat_data_for_visual(&stat, 900);
        if !formatted_stat.is_empty() {
            sections.push(format!(
                "### Current Turn Live State (MVU statData — OVERRIDES default outfit/location/condition)\n{formatted_stat}"
            ));
        }
    }

    // Layer 2B: Active-branch Memory Tables
    let branch_tables = session.resolve_branch_memory_tables(Some(&turn.id));
    if !branch_tables.is_empty() {
        let formatted_tables = format_memory_tables_for_visual(&branch_tables, 900);
        if !formatted_tables.is_empty() {
            sections.push(format!(
                "### Active Story Memory Tables (Current Characters / Outfits / Locations)\n{formatted_tables}"
            ));
        }
    }

    // Layer 2C: Previous Turn Visual Prompt (continuity reference for ongoing outfit/weather/setting)
    if let Some(prev_prompt) = find_previous_turn_visual_prompt(session, &turn.id) {
        sections.push(format!(
            "### Previous Turn Visual Reference (keep ongoing outfit/damage/weather/setting continuity unless current passage changes them; choose a fresh camera angle/pose)\n{prev_prompt}"
        ));
    }

    // Layer 3: Explicit Visual Consistency & Dynamic Override Directive
    sections.push(
        "### Visual Continuity Priority Rules\n\
         1. IMMUTABLE TRAITS (hair color/style, eye color, build, permanent marks): strictly follow Immutable Character Visual DNA & Character Reference.\n\
         2. DYNAMIC STATE (clothing, undress/wetness/damage, accessories, pose, expression, location, weather, time of day): strictly follow the Current Story Passage + Current Turn Live State (MVU statData) + Memory Tables. NEVER revert a character back to their default card outfit if the story or state changed it.\n\
         3. CONTINUITY: carry forward ongoing outfit/condition/setting details from Previous Turn Visual Reference whenever the current passage does not explicitly change them, while composing a new shot for the current moment."
            .to_string(),
    );

    sections.join("\n\n")
}

pub(crate) fn sanitize_distilled_cg_prompt_reply(
    raw_content: &str,
    effective_style_prefix: &str,
    deterministic_fallback: &str,
    model_name: &str,
) -> (String, bool, Option<String>) {
    let sanitized = sanitize_output(raw_content, SanitizeProfile::SidecarPlainText);
    if sanitized.proxy_error.is_some() {
        return (
            deterministic_fallback.to_string(),
            false,
            Some(format!(
                "提炼模型「{model_name}」返回了空响应/中转站提示页（常见于思考模型额度耗尽或安全策略拦截），已自动拦截并回退为本地规则提示词。可在上方「角色外观 DNA 与画面提炼模型」切换不易空回的副模型。"
            )),
        );
    }
    let stripped = sanitized.clean_text;
    let trimmed = stripped
        .trim()
        .trim_matches('`')
        .trim_matches('"')
        .trim();
    if trimmed.chars().count() >= 24 {
        let final_prompt = if !effective_style_prefix.is_empty()
            && !trimmed
                .to_ascii_lowercase()
                .contains(&effective_style_prefix.to_ascii_lowercase())
        {
            format!("{effective_style_prefix}, {trimmed}")
        } else {
            trimmed.to_string()
        };
        (final_prompt, true, None)
    } else {
        (
            deterministic_fallback.to_string(),
            false,
            Some(format!(
                "提炼模型「{model_name}」未返回有效画面描述，已自动回退为本地规则提示词。"
            )),
        )
    }
}

pub(crate) fn parse_visual_dna_json_reply(raw: &str) -> BTreeMap<String, String> {
    let sanitized = sanitize_output(raw, SanitizeProfile::SidecarStructured);
    if sanitized.proxy_error.is_some() {
        return BTreeMap::new();
    }
    let trimmed = sanitized.clean_text.trim();
    let stripped_fence = trimmed
        .strip_prefix("```json")
        .or_else(|| trimmed.strip_prefix("```JSON"))
        .or_else(|| trimmed.strip_prefix("```"))
        .map(str::trim)
        .and_then(|s| s.strip_suffix("```"))
        .map(str::trim)
        .unwrap_or(trimmed);

    let json_slice = match (stripped_fence.find('{'), stripped_fence.rfind('}')) {
        (Some(start), Some(end)) if end > start => &stripped_fence[start..=end],
        _ => stripped_fence,
    };

    let Ok(Value::Object(map)) = serde_json::from_str::<Value>(json_slice) else {
        return BTreeMap::new();
    };
    let mut out = BTreeMap::new();
    for (k, v) in map {
        let name: String = k.trim().chars().take(64).collect();
        let val_str = match v {
            Value::String(s) => s,
            Value::Array(arr) => arr
                .iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(", "),
            _ => continue,
        };
        let dna: String = val_str.trim().chars().take(500).collect();
        if !name.is_empty() && !dna.is_empty() {
            out.insert(name, dna);
        }
        if out.len() >= 32 {
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_arbitrary_aspect_ratios_to_valid_non_comfy_sizes() {
        assert_eq!(map_size_for_non_comfy_provider("832x1216"), "1024x1536");
        assert_eq!(map_size_for_non_comfy_provider("1024x1280"), "1024x1536");
        assert_eq!(map_size_for_non_comfy_provider("1216x832"), "1536x1024");
        assert_eq!(map_size_for_non_comfy_provider("1344x768"), "1792x1024");
        assert_eq!(map_size_for_non_comfy_provider("768x1344"), "1024x1792");
        assert_eq!(map_size_for_non_comfy_provider("1024x1024"), "1024x1024");
        assert_eq!(map_size_for_non_comfy_provider("auto"), "auto");
        assert_eq!(map_size_for_non_comfy_provider("invalid"), "1024x1024");
    }

    #[test]
    fn visual_continuity_context_merges_dna_worldbook_stat_tables_and_prev_prompt() {
        let root = std::env::temp_dir().join(format!(
            "elaina_visual_continuity_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let mgr = TheaterManager::new(&root);
        let mut sess = mgr.create_session(BUILTIN_ELAINA_CARD_ID, None, None).unwrap();
        sess.ensure_story_tree();
        sess.drawing.visual_dna_map.insert(
            "伊蕾娜".into(),
            "long ashen silver hair, violet eyes, slender witch".into(),
        );
        sess.drawing.visual_dna_map.insert(
            "芙兰".into(),
            "short dark purple hair, golden eyes, mature woman".into(),
        );

        // Previous node has a saved cg_prompt for outfit/weather continuity.
        sess.story_nodes[0].stage_turn.cg_prompt =
            Some("1girl, wet black travel cloak, heavy rain in cobbled alley".into());
        let root_id = sess.story_nodes[0].id.clone();

        // Current node has updated MVU statData & Memory Table outfit/location.
        let mut tables = default_theater_memory_tables();
        tables[0].rows.push(vec![
            "伊蕾娜".into(),
            "淋湿的白色衬衫与披肩".into(),
            "老城旅馆阁楼".into(),
        ]);
        let mut cur_node = sess.story_nodes[0].clone();
        cur_node.id = "node_cur".into();
        cur_node.parent_id = Some(root_id);
        cur_node.stage_turn.id = "node_cur".into();
        cur_node.stage_turn.cg_prompt = None;
        cur_node.stage_turn.stat_data = Some(json!({
            "角色": {
                "当前服装": "换上了干燥的米色针织毛衣",
                "位置": "壁炉旁的木椅",
                "天气": "窗外暴雨倾盆"
            }
        }));
        cur_node.stat_data = cur_node.stage_turn.stat_data.clone();
        cur_node.memory_tables = Some(tables);
        sess.story_nodes.push(cur_node.clone());
        sess.active_leaf_id = Some("node_cur".into());

        let card = CharacterCard {
            id: BUILTIN_ELAINA_CARD_ID.into(),
            name: "伊蕾娜".into(),
            character_version: String::new(),
            source_update_url: None,
            description: "灰之魔女伊蕾娜，平日戴着黑色三角帽。".into(),
            personality: "自信从容".into(),
            scenario: String::new(),
            first_mes: String::new(),
            mes_example: String::new(),
            system_prompt: String::new(),
            creator_notes: String::new(),
            post_history_instructions: String::new(),
            alternate_greetings: Vec::new(),
            tags: Vec::new(),
            visual_kind: crate::domain::stage::CharacterVisualKind::LayeredRig,
            avatar_path: None,
            expression_sprites: BTreeMap::new(),
            voice_binding: None,
            memory_scope: MemoryScope::Isolated,
            lorebook: Vec::new(),
            linked_worldbooks: Vec::new(),
            regex_scripts: Vec::new(),
            tavern_helper_scripts: Vec::new(),
            ruby_analyzer_config: None,
            ..Default::default()
        };
        let lore_entry: LorebookEntry = serde_json::from_value(json!({
            "id": "e1",
            "name": "沙耶外貌",
            "keys": ["沙耶"],
            "content": "沙耶留着齐肩黑发，戴着星辰胸针。",
            "enabled": true
        }))
        .unwrap();
        let wb = Worldbook {
            id: "wb_test".into(),
            name: "人物外貌".into(),
            description: String::new(),
            scope_tag: String::new(),
            tags: Vec::new(),
            enabled_globally: true,
            use_semantic: false,
            scan_depth: 4,
            max_entries: 6,
            max_chars: 4000,
            entries: vec![lore_entry],
            updated_at: Utc::now().to_rfc3339(),
        };

        let ctx = build_visual_continuity_context(
            &sess,
            &card,
            &[wb],
            &cur_node.stage_turn,
            "伊蕾娜与沙耶坐在壁炉边烘烤毛衣。",
        );
        assert!(ctx.contains("long ashen silver hair, violet eyes"));
        assert!(ctx.contains("沙耶留着齐肩黑发"));
        assert!(ctx.contains("换上了干燥的米色针织毛衣"));
        assert!(ctx.contains("老城旅馆阁楼"));
        assert!(ctx.contains("wet black travel cloak, heavy rain"));
        assert!(ctx.contains("NEVER revert a character back to their default card outfit"));

        let parsed = parse_visual_dna_json_reply(
            "<think>reasoning</think>\n```json\n{\"伊蕾娜\": \"long silver hair, violet eyes\", \"沙耶\": [\"short black hair\", \"dark eyes\"]}\n```",
        );
        assert_eq!(
            parsed.get("伊蕾娜").map(String::as_str),
            Some("long silver hair, violet eyes")
        );
        assert_eq!(
            parsed.get("沙耶").map(String::as_str),
            Some("short black hair, dark eyes")
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn resolve_distill_client_prefers_drawing_distill_then_summary_then_primary() {
        let mut cfg = RuntimeConfig::default();
        for (name, url, key) in [
            ("p_primary", "https://primary.example/v1", "k1"),
            ("p_sidecar", "https://sidecar.example/v1", "k2"),
            ("p_distill", "https://distill.example/v1", "k3"),
        ] {
            let pcfg: crate::infra::loader::config::ProviderConfig = serde_json::from_value(json!({
                "base_url": url,
                "api_key": key
            }))
            .unwrap();
            cfg.providers.insert(name.into(), pcfg);
        }
        cfg.reason_primary.provider = "p_primary".into();
        cfg.reason_primary.model = "primary-model".into();

        let root = std::env::temp_dir().join(format!(
            "elaina_distill_route_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let mgr = TheaterManager::new(&root);
        let mut sess = mgr.create_session(BUILTIN_ELAINA_CARD_ID, None, None).unwrap();

        // 1. Default falls back to primary
        let (_, m1) = TheaterManager::resolve_distill_client_and_model(&sess, &cfg).unwrap();
        assert_eq!(m1, "primary-model");

        // 2. When summary sidecar is configured, distillation automatically uses it
        sess.compaction.summary_provider = Some("p_sidecar".into());
        sess.compaction.summary_model = Some("sidecar-flash".into());
        let (_, m2) = TheaterManager::resolve_distill_client_and_model(&sess, &cfg).unwrap();
        assert_eq!(m2, "sidecar-flash");

        // 3. Explicit drawing.distill_* overrides summary sidecar
        sess.drawing.distill_provider = Some("p_distill".into());
        sess.drawing.distill_model = Some("distill-mini".into());
        let (_, m3) = TheaterManager::resolve_distill_client_and_model(&sess, &cfg).unwrap();
        assert_eq!(m3, "distill-mini");

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn cg_prompt_sanitizer_blocks_relay_empty_html_banner_and_falls_back_cleanly() {
        let poisoned = "<!-- 响应内容为空,本条免费——小忆API交流群：1107821347 -->\n<div>\n<style>\n.xy6{position:relative;overflow:hidden;}\n</style></div>";
        let (prompt, used_llm, warning) = sanitize_distilled_cg_prompt_reply(
            poisoned,
            "",
            "anime illustration, character by the window",
            "[官Ais]gemini-4-hydrogen",
        );
        assert!(!used_llm);
        assert_eq!(prompt, "anime illustration, character by the window");
        assert!(warning
            .as_deref()
            .is_some_and(|w| w.contains("空响应/中转站提示页") && w.contains("gemini-4-hydrogen")));
    }
}
