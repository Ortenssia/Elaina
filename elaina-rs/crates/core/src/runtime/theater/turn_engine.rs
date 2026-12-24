//! Theater turn execution engine: prompt preview, prepare, stream send, regenerate, continue, and finalize.

use super::*;

impl TheaterManager {
    pub async fn preview_prompt(
        self: &Arc<Self>,
        session_id: &str,
        sample_user_text: &str,
        config: &RuntimeConfig,
        local_e5: LocalE5Embedder,
        repo: &Arc<dyn MemoryRepo>,
    ) -> Result<PromptAssemblyTrace> {
        let (
            session,
            card,
            preset,
            persona,
            worldbooks,
            global_regex,
            mut global_vars,
            inject_typography_guide,
            context_turns,
        ) = {
            let mut catalog = self.lock_catalog();
            let session = catalog
                .sessions
                .iter_mut()
                .find(|s| s.id == session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            session.ensure_story_tree();
            let context_turns = session.turns_for_node_path(session.active_leaf_id.as_deref());
            let session_clone = session.clone();
            let card = catalog
                .cards
                .iter()
                .find(|c| c.id == session_clone.card_id)
                .cloned()
                .ok_or_else(|| AppError::NotFound("Theater card missing".into()))?;
            let base_preset = resolve_effective_preset(&catalog, &session_clone, &card);
            let eff_prov = session_clone
                .provider_override
                .as_deref()
                .filter(|p| !p.trim().is_empty())
                .unwrap_or(config.reason_primary.provider.as_str());
            let eff_mod = session_clone
                .model_override
                .as_deref()
                .filter(|m| !m.trim().is_empty())
                .unwrap_or(config.reason_primary.model.as_str());
            let preset = resolve_model_profile(&catalog, eff_prov, eff_mod)
                .map(|prof| apply_model_profile_to_preset(&base_preset, &prof))
                .unwrap_or(base_preset);
            let persona = resolve_effective_persona(&catalog, Some(&session_clone));
            let active_wbs = collect_active_worldbooks(&catalog, &session_clone, Some(&card));
            (
                session_clone,
                card,
                preset,
                persona,
                active_wbs,
                catalog.regex_scripts.clone(),
                catalog.global_vars.clone(),
                catalog.inject_typography_guide,
                context_turns,
            )
        };

        let mut local_vars = session.resolve_branch_variables(session.active_leaf_id.as_deref());
        let branch_memory_tables =
            session.resolve_branch_memory_tables(session.active_leaf_id.as_deref());
        let mut lorebook_state =
            session.resolve_branch_lorebook_state(session.active_leaf_id.as_deref());
        let local_gallery_files = if card_has_native_image_rules(&card) {
            Vec::new()
        } else {
            self.scan_card_local_gallery_filenames(&card.id, 24)
        };
        let assembled = build_turn_assembly(
            &session,
            &card,
            &preset,
            &persona,
            &worldbooks,
            &global_regex,
            &context_turns,
            &branch_memory_tables,
            sample_user_text,
            None,
            "normal",
            inject_typography_guide,
            &local_gallery_files,
            config,
            local_e5,
            &self.lorebook_embedding_cache,
            &self.history_embedding_cache,
            repo,
            &mut local_vars,
            &mut global_vars,
            &mut lorebook_state,
        )
        .await;
        Ok(assembled.trace)
    }

    /// Prepare a turn's raw API request payload (`messages[]` + model metadata + preset SPreset
    /// config + isolated `presetStorage`) before network dispatch, used by both sandboxed
    /// `FinalRequestProcessing` execution and Codex dual-view prompt preview.
    #[allow(clippy::too_many_arguments)]
    pub async fn prepare_turn_request(
        self: &Arc<Self>,
        session_id: &str,
        mode: &str,
        user_text: &str,
        explicit_parent: Option<Option<&str>>,
        node_id: Option<&str>,
        guided_instruction: Option<&str>,
        config: &RuntimeConfig,
        local_e5: LocalE5Embedder,
        repo: &Arc<dyn MemoryRepo>,
    ) -> Result<Value> {
        let (
            session,
            card,
            preset,
            persona,
            worldbooks,
            global_regex,
            mut global_vars,
            inject_typography_guide,
            effective_parent_id,
            context_turns,
            effective_user_text,
            existing_prose,
            continue_target_node,
        ) = {
            let mut catalog = self.lock_catalog();
            let session = catalog
                .sessions
                .iter_mut()
                .find(|s| s.id == session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            session.ensure_story_tree();
            let (parent_id, effective_text, existing_prose, continue_target) = match mode {
                "regenerate" => {
                    let nid = node_id
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .or(session.active_leaf_id.as_deref())
                        .unwrap_or("");
                    let target = session.story_nodes.iter().find(|n| n.id == nid).cloned();
                    if let Some(node) = target {
                        let prompt = node
                            .user_input
                            .as_deref()
                            .map(str::trim)
                            .unwrap_or("")
                            .to_string();
                        (node.parent_id, prompt, String::new(), None)
                    } else {
                        (
                            session.active_leaf_id.clone(),
                            user_text.trim().to_string(),
                            String::new(),
                            None,
                        )
                    }
                }
                "continue" => {
                    let nid = node_id
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .or(session.active_leaf_id.as_deref())
                        .unwrap_or("");
                    let target = session.story_nodes.iter().find(|n| n.id == nid).cloned();
                    if let Some(node) = target {
                        let prose = node
                            .stage_turn
                            .beats
                            .iter()
                            .map(|b| b.display_text.trim_end())
                            .filter(|s| !s.is_empty())
                            .collect::<Vec<_>>()
                            .join("\n\n");
                        let anchor = node
                            .user_input
                            .as_deref()
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(ToOwned::to_owned)
                            .unwrap_or_default();
                        let pid = node.parent_id.clone();
                        (pid, anchor, prose, Some(node))
                    } else {
                        (
                            session.active_leaf_id.clone(),
                            user_text.trim().to_string(),
                            String::new(),
                            None,
                        )
                    }
                }
                _ => {
                    let pid = match explicit_parent {
                        Some(p) => p.map(ToOwned::to_owned),
                        None => session.active_leaf_id.clone(),
                    };
                    (pid, user_text.trim().to_string(), String::new(), None)
                }
            };
            let context_turns = session.turns_for_node_path(parent_id.as_deref());
            let session_clone = session.clone();
            let card = catalog
                .cards
                .iter()
                .find(|c| c.id == session_clone.card_id)
                .cloned()
                .ok_or_else(|| AppError::NotFound("Theater card missing".into()))?;
            let base_preset = resolve_effective_preset(&catalog, &session_clone, &card);
            let eff_prov = session_clone
                .provider_override
                .as_deref()
                .filter(|p| !p.trim().is_empty())
                .unwrap_or(config.reason_primary.provider.as_str());
            let eff_mod = session_clone
                .model_override
                .as_deref()
                .filter(|m| !m.trim().is_empty())
                .unwrap_or(config.reason_primary.model.as_str());
            let preset = resolve_model_profile(&catalog, eff_prov, eff_mod)
                .map(|prof| apply_model_profile_to_preset(&base_preset, &prof))
                .unwrap_or(base_preset);
            let final_effective_text = if mode == "continue" && effective_text.is_empty() {
                if preset.builtin {
                    "（请顺着当前开场剧情继续往下推进）".to_string()
                } else {
                    String::new()
                }
            } else {
                effective_text
            };
            let persona = resolve_effective_persona(&catalog, Some(&session_clone));
            let active_wbs = collect_active_worldbooks(&catalog, &session_clone, Some(&card));
            (
                session_clone,
                card,
                preset,
                persona,
                active_wbs,
                catalog.regex_scripts.clone(),
                catalog.global_vars.clone(),
                catalog.inject_typography_guide,
                parent_id,
                context_turns,
                final_effective_text,
                existing_prose,
                continue_target,
            )
        };

        let mut local_vars = session.resolve_branch_variables(effective_parent_id.as_deref());
        let branch_memory_tables =
            session.resolve_branch_memory_tables(effective_parent_id.as_deref());
        let mut lorebook_state =
            session.resolve_branch_lorebook_state(effective_parent_id.as_deref());
        let gen_type = match mode {
            "continue" => "continue",
            "regenerate" => "regenerate",
            _ => "normal",
        };
        let use_continue_prefill = mode == "continue"
            && preset.prefill_mode == PrefillMode::AssistantMessage
            && !existing_prose.is_empty();
        let use_continue_in_history = mode == "continue"
            && !use_continue_prefill
            && !existing_prose.is_empty()
            && continue_target_node.is_some();

        let continue_full_turns = if use_continue_in_history {
            continue_target_node
                .as_ref()
                .map(|n| session.turns_for_node_path(Some(n.id.as_str())))
                .unwrap_or_else(|| context_turns.clone())
        } else {
            Vec::new()
        };
        let assembly_context_turns: &[TheaterTurn] = if use_continue_in_history {
            &continue_full_turns
        } else {
            &context_turns
        };
        let continue_nudge_owned = if use_continue_in_history {
            build_continue_fallback_user_instruction(&preset, &existing_prose)
        } else {
            String::new()
        };
        let assembly_user_text: &str = if use_continue_in_history {
            &continue_nudge_owned
        } else {
            &effective_user_text
        };
        let continue_seed = (mode == "continue" && use_continue_prefill)
            .then_some(existing_prose.as_str());
        let local_gallery_files = if card_has_native_image_rules(&card) {
            Vec::new()
        } else {
            self.scan_card_local_gallery_filenames(&card.id, 24)
        };

        let assembled = build_turn_assembly_with_continue_seed(
            &session,
            &card,
            &preset,
            &persona,
            &worldbooks,
            &global_regex,
            assembly_context_turns,
            &branch_memory_tables,
            assembly_user_text,
            guided_instruction,
            gen_type,
            continue_seed,
            inject_typography_guide,
            &local_gallery_files,
            config,
            local_e5,
            &self.lorebook_embedding_cache,
            &self.history_embedding_cache,
            repo,
            &mut local_vars,
            &mut global_vars,
            &mut lorebook_state,
        )
        .await;

        // Build outgoing `request.messages` without mutating `assembled` so `CachedPreparedTurn`
        // never causes `continue_node_with_override` to double-append `existing_prose`.
        let outgoing_messages = if use_continue_prefill {
            build_assistant_prefill_continue_messages(&assembled, &existing_prose)
        } else {
            assembled.messages.clone()
        };

        let clients = build_clients(config);
        let effective_provider = session
            .provider_override
            .as_deref()
            .filter(|p| !p.trim().is_empty() && clients.contains_key(*p))
            .unwrap_or(config.reason_primary.provider.as_str())
            .to_string();
        let effective_model = session
            .model_override
            .as_deref()
            .filter(|m| !m.trim().is_empty())
            .unwrap_or(config.reason_primary.model.as_str())
            .to_string();
        let completion_source = clients
            .get(&effective_provider)
            .map(|c| api_type_to_st_completion_source(c.api_type()))
            .unwrap_or("openai");

        let storage = self.get_preset_storage(&preset.id).unwrap_or_default();
        let mut request = json!({
            "model": effective_model,
            "custom_model": effective_model,
            "chat_completion_source": completion_source,
            "messages": outgoing_messages,
            "stream": session.stream_output,
            "max_tokens": preset.sampling.max_tokens,
            "temperature": preset.sampling.temperature,
        });
        if let Some(rp) = preset.sampling.repetition_penalty {
            request["repetition_penalty"] = json!(rp);
        }
        if let Some(mp) = preset.sampling.min_p {
            request["min_p"] = json!(mp);
        }

        // Build real SillyTavern-compatible chat / chatMetadata / chatCompletionSettings / variables
        // context so SPreset scripts (e.g. Meowssiah CatGod Oracle) see live conversation history,
        // the pending current user turn, persisted per-message `extra`, KV-cache ledgers, prompt
        // switches, and MVU variables instead of empty stubs.
        let active_stat_data = resolve_branch_stat_data(&context_turns, &card);
        let mut st_chat: Vec<Value> = context_turns
            .iter()
            .enumerate()
            .map(|(floor_idx, t)| {
                let is_user = t.role == "user";
                let mes = if is_user {
                    t.user_input.clone().unwrap_or_default()
                } else {
                    t.raw_output.clone().unwrap_or_else(|| {
                        t.beats
                            .iter()
                            .map(|b| b.display_text.as_str())
                            .collect::<Vec<_>>()
                            .join("\n\n")
                    })
                };
                json!({
                    "message_id": floor_idx,
                    "turn_id": t.id,
                    "name": if is_user { &persona.name } else { &card.name },
                    "is_user": is_user,
                    "is_system": false,
                    "mes": mes,
                    "message": mes,
                    "send_date": t.created_at,
                    "variables": [
                        { "stat_data": t.stat_data.clone().unwrap_or_else(|| json!({})) }
                    ],
                    "extra": Value::Object(t.extra.clone()),
                })
            })
            .collect();
        if mode == "continue" {
            if let Some(ref target_node) = continue_target_node {
                if let Some(ref prompt) = target_node.user_input {
                    let floor_idx = st_chat.len();
                    st_chat.push(json!({
                        "message_id": floor_idx,
                        "turn_id": format!("user_{}", target_node.id),
                        "name": &persona.name,
                        "is_user": true,
                        "is_system": false,
                        "mes": prompt,
                        "message": prompt,
                        "send_date": target_node.created_at,
                        "variables": [
                            { "stat_data": active_stat_data.clone().unwrap_or_else(|| json!({})) }
                        ],
                        "extra": Value::Object(target_node.extra.clone()),
                    }));
                }
                let stage_mes = target_node
                    .stage_turn
                    .raw_output
                    .clone()
                    .unwrap_or_else(|| existing_prose.clone());
                let floor_idx = st_chat.len();
                let stage_extra = if target_node.stage_turn.extra.is_empty()
                    && target_node.user_input.is_none()
                    && !target_node.extra.is_empty()
                {
                    target_node.extra.clone()
                } else {
                    target_node.stage_turn.extra.clone()
                };
                st_chat.push(json!({
                    "message_id": floor_idx,
                    "turn_id": target_node.id,
                    "name": &card.name,
                    "is_user": false,
                    "is_system": false,
                    "mes": stage_mes,
                    "message": stage_mes,
                    "send_date": target_node.stage_turn.created_at,
                    "variables": [
                        { "stat_data": target_node.stage_turn.stat_data.clone().unwrap_or_else(|| json!({})) }
                    ],
                    "extra": Value::Object(stage_extra),
                }));
            }
        } else if !effective_user_text.is_empty() {
            // Append the pending current user input so SPreset scripts (e.g. Meowssiah's
            // `lastUserChatIdx`) resolve to this turn's user message.
            let floor_idx = st_chat.len();
            st_chat.push(json!({
                "message_id": floor_idx,
                "turn_id": "__pending_user__",
                "name": &persona.name,
                "is_user": true,
                "is_system": false,
                "mes": &effective_user_text,
                "message": &effective_user_text,
                "send_date": Utc::now().to_rfc3339(),
                "variables": [
                    { "stat_data": active_stat_data.clone().unwrap_or_else(|| json!({})) }
                ],
                "extra": {},
            }));
        }
        let st_prompts: Vec<Value> = preset
            .prompts
            .iter()
            .map(|p| {
                json!({
                    "identifier": p.identifier,
                    "name": p.name,
                    "role": p.role,
                    "content": p.content,
                    "enabled": p.enabled,
                    "marker": p.marker,
                    "system_prompt": p.role == PromptRole::System,
                    "injection_position": p.injection_position,
                    "injection_depth": p.injection_depth,
                    "injection_order": p.injection_order,
                })
            })
            .collect();
        let st_prompt_order: Vec<Value> = preset
            .prompts
            .iter()
            .map(|p| {
                json!({
                    "identifier": p.identifier,
                    "enabled": p.enabled,
                })
            })
            .collect();

        let mut st_lorebook_entries: Vec<Value> = Vec::new();
        for entry in &card.lorebook {
            st_lorebook_entries.push(json!({
                "book": card.name,
                "name": entry.name,
                "content": entry.content,
            }));
        }
        for wb in &worldbooks {
            for entry in &wb.entries {
                st_lorebook_entries.push(json!({
                    "book": wb.name,
                    "name": entry.name,
                    "content": entry.content,
                }));
            }
        }

        let has_active_d0_lorebook = assembled.trace.lorebook_hits.iter().any(|h| {
            h.position == crate::domain::stage::LorebookPosition::AtDepth && h.depth == 0
        });
        let stale_catgod_d0_ledger =
            has_active_d0_lorebook && has_stale_empty_d0_catgod_ledger(&session.chat_metadata);
        let mut effective_chat_metadata = session.chat_metadata.clone();
        if stale_catgod_d0_ledger {
            clear_catgod_oracle_ledger_from_metadata(&mut effective_chat_metadata);
            for item in &mut st_chat {
                if let Some(extra_obj) = item.get_mut("extra").and_then(Value::as_object_mut) {
                    strip_catgod_oracle_extra_from_map(extra_obj);
                }
            }
            let mut catalog = self.lock_catalog();
            if let Some(target) = catalog.sessions.iter_mut().find(|s| s.id == session.id) {
                if invalidate_session_catgod_oracle_ledger(target) {
                    let _ = self.save_single_session(&catalog, &session.id);
                }
            }
        }

        let prepare_token = self.store_prepared_turn(CachedPreparedTurn {
            session_id: session.id.clone(),
            mode: gen_type.to_string(),
            assembled: assembled.clone(),
            local_vars: local_vars.clone(),
            global_vars: global_vars.clone(),
            lorebook_state,
            created_at: std::time::Instant::now(),
        });

        Ok(json!({
            "prepareToken": prepare_token,
            "presetId": preset.id,
            "presetName": preset.name,
            "spresetEnabled": preset.spreset_enabled,
            "spreset": preset.spreset,
            "storage": storage,
            "request": request,
            "trace": assembled.trace,
            "context": {
                "chatId": session.id,
                "charName": card.name,
                "userName": persona.name,
                "chat": st_chat,
                "chatMetadata": Value::Object(effective_chat_metadata),
                "chatCompletionSettings": {
                    "prompts": st_prompts,
                    "prompt_order": [{ "character_id": 100001, "order": st_prompt_order }],
                },
                "variables": local_vars,
                "globalVars": global_vars,
                "statData": active_stat_data.unwrap_or_else(|| json!({})),
                "lorebookEntries": st_lorebook_entries,
            },
        }))
    }

    pub fn rewind_to_turn(&self, session_id: &str, keep_turns: usize) -> Result<TheaterSession> {
        let mut catalog = self.lock_catalog();
        let session = catalog
            .sessions
            .iter_mut()
            .find(|s| s.id == session_id)
            .ok_or_else(|| AppError::NotFound(format!("Theater session '{session_id}' not found")))?;
        session.ensure_story_tree();
        if keep_turns > session.turns.len() {
            return Err(AppError::Parse("Rewind index exceeds turn count".into()));
        }
        session.turns.truncate(keep_turns);
        session.active_leaf_id = session
            .turns
            .iter()
            .rev()
            .find(|t| t.role == "stage")
            .map(|t| t.id.clone());
        session.current_background_path = session
            .turns
            .iter()
            .rev()
            .find_map(|t| t.background_path.clone());
        session.updated_at = Utc::now().to_rfc3339();
        let updated = session.clone();
        self.save_catalog(&catalog)?;
        Ok(updated)
    }

    pub fn edit_node(
        &self,
        session_id: &str,
        node_id: &str,
        user_input: Option<String>,
        display_text: Option<String>,
        greeting_index: Option<usize>,
    ) -> Result<TheaterSession> {
        let mut catalog = self.lock_catalog();
        let card_name_and_alts = catalog
            .sessions
            .iter()
            .find(|s| s.id == session_id)
            .and_then(|s| catalog.cards.iter().find(|c| c.id == s.card_id))
            .map(|c| {
                (
                    c.name.clone(),
                    c.alternate_greetings.iter().any(|g| !g.trim().is_empty()),
                )
            });
        let session = catalog
            .sessions
            .iter_mut()
            .find(|s| s.id == session_id)
            .ok_or_else(|| AppError::NotFound(format!("Theater session '{session_id}' not found")))?;
        session.ensure_story_tree();

        let mut edited_root = false;
        let node = session
            .story_nodes
            .iter_mut()
            .find(|n| n.id == node_id)
            .ok_or_else(|| AppError::NotFound(format!("Story node '{node_id}' not found")))?;
        if node.parent_id.is_none() {
            edited_root = true;
        }

        if let Some(next_user) = user_input {
            let trimmed = next_user.trim().to_string();
            node.user_input = if trimmed.is_empty() { None } else { Some(trimmed) };
        }

        if let Some(next_display) = display_text {
            let trimmed = next_display.trim().to_string();
            if !trimmed.is_empty() {
                let raw_snapshot = trimmed.clone();
                let cleaned_display = strip_mvu_tags_for_display_and_history(&trimmed);
                let final_display = if cleaned_display.is_empty() {
                    trimmed
                } else {
                    cleaned_display
                };
                let next_speech = clean_opening_speech_text(&final_display);
                node.stage_turn.raw_output = Some(raw_snapshot);
                if let Some(first) = node.stage_turn.beats.first_mut() {
                    first.display_text = final_display;
                    first.speech_text = next_speech;
                    first.final_beat = true;
                    node.stage_turn.beats.truncate(1);
                } else {
                    node.stage_turn.beats.push(StageBeat {
                        schema_id: STAGE_BEAT_SCHEMA_ID.into(),
                        sequence: 1,
                        surface: StageSurface::Theater,
                        speaker_id: "旁白".into(),
                        display_text: final_display,
                        speech_text: next_speech,
                        speech_language: "ja".into(),
                        emotion: "calm".into(),
                        motion: "none".into(),
                        posture: None,
                        pause_after_ms: 250,
                        presence_level: PresenceLevel::L3Dialogue,
                        camera: Some(crate::domain::stage::CameraCue::FocusSpeaker),
                        scene_directive: None,
                        final_beat: true,
                    });
                }
            }
        }

        if edited_root {
            if let Some(g_idx) = greeting_index {
                session.greeting_index = Some(g_idx);
                if let Some((ref cname, has_alts)) = card_name_and_alts {
                    if has_alts && is_auto_session_title(&session.title, cname) {
                        session.title = format!("{cname} · 开场白 {}", g_idx + 1);
                    }
                }
            }
        }

        session.rebuild_active_turns();
        session.updated_at = Utc::now().to_rfc3339();
        let updated = session.clone();
        self.save_catalog(&catalog)?;
        Ok(updated)
    }

    pub fn update_node_stat_data(
        &self,
        session_id: &str,
        node_id: Option<&str>,
        stat_data: Value,
        merge: bool,
    ) -> Result<TheaterSession> {
        let mut catalog = self.lock_catalog();
        let target = catalog
            .sessions
            .iter_mut()
            .find(|s| s.id == session_id)
            .ok_or_else(|| AppError::NotFound(format!("Theater session '{session_id}' not found")))?;
        target.ensure_story_tree();
        let target_node_id = node_id
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
            .or_else(|| target.active_leaf_id.clone())
            .ok_or_else(|| AppError::NotFound("当前剧场没有可更新状态变量的节点".into()))?;
        let node = target
            .story_nodes
            .iter_mut()
            .find(|n| n.id == target_node_id)
            .ok_or_else(|| AppError::NotFound(format!("Story node '{target_node_id}' not found")))?;

        let next_val = if merge {
            let mut base = node
                .stage_turn
                .stat_data
                .clone()
                .or_else(|| node.stat_data.clone())
                .unwrap_or_else(|| Value::Object(serde_json::Map::new()));
            deep_merge_json(&mut base, stat_data);
            base
        } else {
            stat_data
        };
        node.stat_data = Some(next_val.clone());
        node.stage_turn.stat_data = Some(next_val);
        target.rebuild_active_turns();
        target.updated_at = Utc::now().to_rfc3339();
        let cloned = target.clone();
        drop(catalog);
        self.mark_catalog_dirty();
        Ok(cloned)
    }

    pub fn select_node(
        &self,
        session_id: &str,
        node_id: &str,
        follow_latest_descendant: bool,
    ) -> Result<TheaterSession> {
        let mut catalog = self.lock_catalog();
        let session = catalog
            .sessions
            .iter_mut()
            .find(|s| s.id == session_id)
            .ok_or_else(|| AppError::NotFound(format!("Theater session '{session_id}' not found")))?;
        session.ensure_story_tree();

        if !session.story_nodes.iter().any(|n| n.id == node_id) {
            return Err(AppError::NotFound(format!("Story node '{node_id}' not found")));
        }

        let target_leaf = if follow_latest_descendant {
            session.latest_descendant_of(node_id)
        } else {
            node_id.to_string()
        };
        session.active_leaf_id = Some(target_leaf);

        session.rebuild_active_turns();
        session.updated_at = Utc::now().to_rfc3339();
        let updated = session.clone();
        self.save_catalog(&catalog)?;
        Ok(updated)
    }

    pub fn delete_node(&self, session_id: &str, node_id: &str) -> Result<TheaterSession> {
        self.delete_node_with_mode(session_id, node_id, "prune")
    }

    pub fn delete_node_with_mode(
        &self,
        session_id: &str,
        node_id: &str,
        mode: &str,
    ) -> Result<TheaterSession> {
        let mut catalog = self.lock_catalog();
        let session = catalog
            .sessions
            .iter_mut()
            .find(|s| s.id == session_id)
            .ok_or_else(|| AppError::NotFound(format!("Theater session '{session_id}' not found")))?;
        session.ensure_story_tree();

        if session.story_nodes.len() <= 1 {
            return Err(AppError::Config(
                "至少保留一页开篇章节，无法删除整篇唯一节点".into(),
            ));
        }

        let target_parent = session
            .story_nodes
            .iter()
            .find(|n| n.id == node_id)
            .map(|n| n.parent_id.clone())
            .ok_or_else(|| AppError::NotFound(format!("Story node '{node_id}' not found")))?;

        let mut to_remove = std::collections::HashSet::new();
        to_remove.insert(node_id.to_string());

        if mode.eq_ignore_ascii_case("single") {
            // Stitch direct children onto `target_parent` so subsequent chapters stay intact.
            for n in &mut session.story_nodes {
                if n.parent_id.as_deref() == Some(node_id) {
                    n.parent_id = target_parent.clone();
                }
            }
        } else {
            // Collect target node and all descendants recursively ("prune").
            loop {
                let mut added = false;
                for n in &session.story_nodes {
                    if !to_remove.contains(&n.id) {
                        if let Some(pid) = &n.parent_id {
                            if to_remove.contains(pid) {
                                to_remove.insert(n.id.clone());
                                added = true;
                            }
                        }
                    }
                }
                if !added {
                    break;
                }
            }
            if to_remove.len() >= session.story_nodes.len() {
                return Err(AppError::Config(
                    "无法剪除整篇所有章节，请保留至少一页开篇节点".into(),
                ));
            }
        }

        session.story_nodes.retain(|n| !to_remove.contains(&n.id));
        session
            .branch_summaries
            .retain(|k, _| !to_remove.contains(k));
        session
            .branch_history_window_anchors
            .retain(|k, v| !to_remove.contains(k) && !to_remove.contains(v));
        if session
            .history_window_anchor_node_id
            .as_ref()
            .is_some_and(|id| to_remove.contains(id))
        {
            session.history_window_anchor_node_id = None;
        }

        // Clean removed node IDs out of chronicle coverage records so archived ranges stay accurate.
        for c in &mut session.chronicles {
            if !c.covered_node_ids.is_empty() {
                c.covered_node_ids.retain(|id| !to_remove.contains(id));
            }
        }
        session
            .chronicles
            .retain(|c| !c.covered_node_ids.is_empty() || c.tier == "grand");

        // Ensure active_leaf_id stays valid.
        let need_rehome = session
            .active_leaf_id
            .as_ref()
            .map(|id| to_remove.contains(id))
            .unwrap_or(true);
        if need_rehome {
            let sibling_leaf = session
                .story_nodes
                .iter()
                .rev()
                .find(|n| n.parent_id == target_parent)
                .map(|n| session.latest_descendant_of(&n.id));
            session.active_leaf_id = sibling_leaf
                .or(target_parent)
                .or_else(|| session.story_nodes.last().map(|n| n.id.clone()));
        }

        session.rebuild_active_turns();
        session.updated_at = Utc::now().to_rfc3339();
        let updated = session.clone();
        self.save_catalog(&catalog)?;
        Ok(updated)
    }

    #[allow(dead_code)]
    pub async fn send_turn(
        self: &Arc<Self>,
        session_id: &str,
        user_text: &str,
        config: &RuntimeConfig,
        local_e5: LocalE5Embedder,
        repo: &Arc<dyn MemoryRepo>,
        event_bus: &EventBus,
    ) -> Result<Value> {
        self.send_turn_with_parent(
            session_id,
            user_text,
            None,
            None,
            config,
            local_e5,
            repo,
            event_bus,
        )
        .await
    }

    pub async fn regenerate_node(
        self: &Arc<Self>,
        session_id: &str,
        node_id: &str,
        config: &RuntimeConfig,
        local_e5: LocalE5Embedder,
        repo: &Arc<dyn MemoryRepo>,
        event_bus: &EventBus,
    ) -> Result<Value> {
        self.regenerate_node_with_override(
            session_id, node_id, None, config, local_e5, repo, event_bus,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn regenerate_node_with_override(
        self: &Arc<Self>,
        session_id: &str,
        node_id: &str,
        request_override: Option<TheaterPreparedRequestOverride>,
        config: &RuntimeConfig,
        local_e5: LocalE5Embedder,
        repo: &Arc<dyn MemoryRepo>,
        event_bus: &EventBus,
    ) -> Result<Value> {
        self.flush_catalog_now()?;
        let (target_node, card, root_count, persona) = {
            let mut catalog = self.lock_catalog();
            let session = catalog
                .sessions
                .iter_mut()
                .find(|s| s.id == session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            session.ensure_story_tree();
            let node = session
                .story_nodes
                .iter()
                .find(|n| n.id == node_id)
                .cloned()
                .ok_or_else(|| AppError::NotFound(format!("Story node '{node_id}' not found")))?;
            let root_count = session
                .story_nodes
                .iter()
                .filter(|n| n.parent_id.is_none())
                .count();
            let session_clone = session.clone();
            let card_id = session_clone.card_id.clone();
            let card = catalog
                .cards
                .iter()
                .find(|c| c.id == card_id)
                .cloned()
                .ok_or_else(|| AppError::NotFound("Theater card missing".into()))?;
            let persona = resolve_effective_persona(&catalog, Some(&session_clone));
            (node, card, root_count, persona)
        };

        // Normal dialogue page with user input -> generate a new sibling draft under the same parent.
        if let Some(prompt) = target_node
            .user_input
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return self
                .send_turn_with_override_and_mode(
                    session_id,
                    prompt,
                    Some(target_node.parent_id.as_deref()),
                    None,
                    request_override,
                    "regenerate",
                    config,
                    local_e5,
                    repo,
                    event_bus,
                )
                .await;
        }

        // Opening root greeting -> spawn next alternate greeting as sibling root branch if available.
        let mut all_greetings = Vec::new();
        if !card.first_mes.trim().is_empty() {
            all_greetings.push(card.first_mes.clone());
        }
        for alt in &card.alternate_greetings {
            if !alt.trim().is_empty() {
                all_greetings.push(alt.clone());
            }
        }
        if all_greetings.len() <= 1 {
            return Err(AppError::Parse(
                "当前角色卡只有一条开场白；可直接点「润色」修改，或发送第一句对话后再重演。".into(),
            ));
        }

        let next_idx = root_count % all_greetings.len();
        let raw_greeting = &all_greetings[next_idx];
        let now = Utc::now().to_rfc3339();
        let cbs_ctx = CbsContext {
            char_name: &card.name,
            user_name: &persona.name,
            session_id,
            turn_index: 0,
        };
        let init_stat_data = extract_init_stat_data(&card.lorebook);
        let expanded_greeting = expand_cbs_macros(raw_greeting, &cbs_ctx);
        let cleaned_greeting = strip_mvu_tags_for_display_and_history(&expanded_greeting);
        let opening_speech = clean_opening_speech_text(&cleaned_greeting);
        let voice_lang = card
            .voice_binding
            .as_ref()
            .map(|b| b.language.clone())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "ja".into());

        let new_turn_id = new_protocol_id("turn");
        let stage_turn = TheaterTurn {
            id: new_turn_id.clone(),
            role: "stage".into(),
            user_input: None,
            beats: vec![StageBeat {
                schema_id: STAGE_BEAT_SCHEMA_ID.into(),
                sequence: 1,
                surface: StageSurface::Theater,
                speaker_id: card.name.clone(),
                display_text: cleaned_greeting,
                speech_text: opening_speech,
                speech_language: voice_lang,
                emotion: "gentle".into(),
                motion: "none".into(),
                posture: None,
                pause_after_ms: 300,
                presence_level: PresenceLevel::L3Dialogue,
                camera: Some(crate::domain::stage::CameraCue::FocusSpeaker),
                scene_directive: None,
                final_beat: true,
            }],
            suggested_actions: vec![
                "顺着她的话聊下去".into(),
                "环顾四周观察眼前的场景".into(),
                "提出一个意想不到的提议".into(),
            ],
            background_path: None,
            cg_path: None,
            thinking_text: None,
            metrics: None,
            stat_data: init_stat_data.clone(),
            raw_output: Some(expanded_greeting),
            extra: serde_json::Map::new(),
            created_at: now.clone(),
        };

        let updated_session = {
            let mut catalog = self.lock_catalog();
            let target = catalog
                .sessions
                .iter_mut()
                .find(|s| s.id == session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            target.ensure_story_tree();
            target.story_nodes.push(TheaterStoryNode {
                id: new_turn_id.clone(),
                parent_id: None,
                user_input: None,
                stage_turn: stage_turn.clone(),
                stat_data: init_stat_data,
                memory_tables: None,
                variables: None,
                lorebook_state: None,
                extra: serde_json::Map::new(),
                created_at: now.clone(),
            });
            target.active_leaf_id = Some(new_turn_id);
            target.greeting_index = Some(next_idx);
            if is_auto_session_title(&target.title, &card.name) {
                target.title = format!("{} · 开场白 {}", card.name, next_idx + 1);
            }
            target.rebuild_active_turns();
            target.updated_at = now;
            let cloned = target.clone();
            self.save_single_session(&catalog, session_id)?;
            cloned
        };

        Ok(json!({
            "session": updated_session,
            "latestTurn": stage_turn,
            "sceneStatus": null,
            "loreMatched": 0,
            "memoryWriteTarget": "theater_isolated",
        }))
    }

    pub(crate) fn acquire_session_flight(self: &Arc<Self>, session_id: &str) -> Result<SessionInFlightGuard> {
        let mut guard = self
            .in_flight_sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if guard.contains_key(session_id) {
            return Err(AppError::Other(
                "当前篇章已有正在进行的生成任务，请等待本轮落墨完成或先点击停笔。".into(),
            ));
        }
        let cancel_token = TheaterCancelToken::new();
        guard.insert(session_id.to_string(), cancel_token.clone());
        Ok(SessionInFlightGuard {
            manager: Arc::clone(self),
            session_id: session_id.to_string(),
            cancel_token,
        })
    }

    pub fn cancel_turn(&self, session_id: &str) -> bool {
        let token = self
            .in_flight_sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(session_id)
            .cloned();
        if let Some(tok) = token {
            tok.cancel();
            true
        } else {
            false
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn send_turn_with_parent(
        self: &Arc<Self>,
        session_id: &str,
        user_text: &str,
        explicit_parent: Option<Option<&str>>,
        guided_instruction: Option<&str>,
        config: &RuntimeConfig,
        local_e5: LocalE5Embedder,
        repo: &Arc<dyn MemoryRepo>,
        event_bus: &EventBus,
    ) -> Result<Value> {
        self.send_turn_with_override(
            session_id,
            user_text,
            explicit_parent,
            guided_instruction,
            None,
            config,
            local_e5,
            repo,
            event_bus,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn send_turn_with_override(
        self: &Arc<Self>,
        session_id: &str,
        user_text: &str,
        explicit_parent: Option<Option<&str>>,
        guided_instruction: Option<&str>,
        request_override: Option<TheaterPreparedRequestOverride>,
        config: &RuntimeConfig,
        local_e5: LocalE5Embedder,
        repo: &Arc<dyn MemoryRepo>,
        event_bus: &EventBus,
    ) -> Result<Value> {
        self.send_turn_with_override_and_mode(
            session_id,
            user_text,
            explicit_parent,
            guided_instruction,
            request_override,
            "normal",
            config,
            local_e5,
            repo,
            event_bus,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    async fn send_turn_with_override_and_mode(
        self: &Arc<Self>,
        session_id: &str,
        user_text: &str,
        explicit_parent: Option<Option<&str>>,
        guided_instruction: Option<&str>,
        request_override: Option<TheaterPreparedRequestOverride>,
        generation_type: &str,
        config: &RuntimeConfig,
        local_e5: LocalE5Embedder,
        repo: &Arc<dyn MemoryRepo>,
        event_bus: &EventBus,
    ) -> Result<Value> {
        let user_text = user_text.trim();
        if user_text.is_empty() {
            return Err(AppError::Parse("Theater input cannot be empty".into()));
        }
        let flight_guard = self.acquire_session_flight(session_id)?;
        let cancel_token = flight_guard.cancel_token();
        self.flush_catalog_now()?;

        let (
            session,
            card,
            preset,
            persona,
            model_profile,
            worldbooks,
            global_regex,
            mut global_vars,
            inject_typography_guide,
            effective_parent_id,
            context_turns,
        ) = {
            let mut catalog = self.lock_catalog();
            let session = catalog
                .sessions
                .iter_mut()
                .find(|s| s.id == session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            session.ensure_story_tree();
            let effective_parent_id: Option<String> = match explicit_parent {
                Some(p) => p.map(ToOwned::to_owned),
                None => session.active_leaf_id.clone(),
            };
            let context_turns = session.turns_for_node_path(effective_parent_id.as_deref());
            let session_clone = session.clone();
            let card = catalog
                .cards
                .iter()
                .find(|c| c.id == session_clone.card_id)
                .cloned()
                .ok_or_else(|| AppError::NotFound("Theater card missing".into()))?;
            let base_preset = resolve_effective_preset(&catalog, &session_clone, &card);
            let eff_prov = session_clone
                .provider_override
                .as_deref()
                .filter(|p| !p.trim().is_empty())
                .unwrap_or(config.reason_primary.provider.as_str());
            let eff_mod = session_clone
                .model_override
                .as_deref()
                .filter(|m| !m.trim().is_empty())
                .unwrap_or(config.reason_primary.model.as_str());
            let model_profile = resolve_model_profile(&catalog, eff_prov, eff_mod);
            let preset = model_profile
                .as_ref()
                .map(|prof| apply_model_profile_to_preset(&base_preset, prof))
                .unwrap_or(base_preset);
            let persona = resolve_effective_persona(&catalog, Some(&session_clone));
            let active_wbs = collect_active_worldbooks(&catalog, &session_clone, Some(&card));
            (
                session_clone,
                card,
                preset,
                persona,
                model_profile,
                active_wbs,
                catalog.regex_scripts.clone(),
                catalog.global_vars.clone(),
                catalog.inject_typography_guide,
                effective_parent_id,
                context_turns,
            )
        };

        let initial_global_vars = global_vars.clone();
        let chat_metadata_update = request_override
            .as_ref()
            .and_then(|ov| ov.chat_metadata_update.clone());
        let chat_extra_updates = request_override
            .as_ref()
            .map(|ov| ov.chat_extra_updates.clone())
            .unwrap_or_default();
        let turn_id = new_protocol_id("turn");

        emit_theater_event(
            event_bus,
            EventKind::OutputStarted,
            OperationStatus::Started,
            json!({
                "domain": "theater",
                "event": "turn_started",
                "sessionId": &session.id,
                "turnId": &turn_id,
                "outputMode": &preset.output_mode,
            }),
        );

        let voice_lang = card
            .voice_binding
            .as_ref()
            .map(|b| b.language.as_str())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(config.companion.tts_speech_language.as_str());

        // 1-3. Reuse cached `prepare_turn_request` assembly when valid `prepare_token` is supplied
        // (eliminating double E5 retrieval, Boa EJS VM execution, and duplicate `incvar` side effects).
        let cached_prepared = request_override
            .as_ref()
            .and_then(|ov| ov.prepare_token.as_deref())
            .and_then(|tok| self.take_prepared_turn(tok, &session.id, generation_type));
        let branch_memory_tables =
            session.resolve_branch_memory_tables(effective_parent_id.as_deref());
        let (assembled, local_vars, lorebook_state) = if let Some(cached) = cached_prepared {
            global_vars = cached.global_vars;
            (cached.assembled, cached.local_vars, cached.lorebook_state)
        } else {
            let mut lv = session.resolve_branch_variables(effective_parent_id.as_deref());
            let mut ls = session.resolve_branch_lorebook_state(effective_parent_id.as_deref());
            let local_gallery_files = if card_has_native_image_rules(&card) {
                Vec::new()
            } else {
                self.scan_card_local_gallery_filenames(&card.id, 24)
            };
            let asm = build_turn_assembly(
                &session,
                &card,
                &preset,
                &persona,
                &worldbooks,
                &global_regex,
                &context_turns,
                &branch_memory_tables,
                user_text,
                guided_instruction,
                generation_type,
                inject_typography_guide,
                &local_gallery_files,
                config,
                local_e5,
                &self.lorebook_embedding_cache,
                &self.history_embedding_cache,
                repo,
                &mut lv,
                &mut global_vars,
                &mut ls,
            )
            .await;
            (asm, lv, ls)
        };
        let lore_matched_count = assembled.trace.lorebook_hits.len();
        let mut merged_regex = Vec::new();
        merged_regex.extend(global_regex.iter().cloned());
        merged_regex.extend(preset.regex_scripts.iter().cloned());
        merged_regex.extend(card.regex_scripts.iter().cloned());

        let clients = build_clients(config);
        let effective_provider = session
            .provider_override
            .as_deref()
            .filter(|p| !p.trim().is_empty() && clients.contains_key(*p))
            .unwrap_or(config.reason_primary.provider.as_str())
            .to_string();
        let effective_model = session
            .model_override
            .as_deref()
            .filter(|m| !m.trim().is_empty())
            .unwrap_or(config.reason_primary.model.as_str())
            .to_string();
        let client = clients
            .get(&effective_provider)
            .ok_or_else(|| AppError::Config("请先在设置中配置主推理模型后再启动剧场对话。".into()))?
            .clone()
            .with_pre_budgeted_messages(true);

        // 4. Stream via true multi-turn `messages[]` with preset sampling overrides + real Usage/TTFT/TPS telemetry.
        let mut next_scene_tag = session.current_scene_tag.clone();
        let mut next_lighting = session.current_lighting.clone();
        let mut next_bgm_mood = session.current_bgm_mood.clone();
        let mut next_bg_path = session.current_background_path.clone();
        let mut scene_status: Option<String> = None;
        let mut scene_task_triggered = false;

        let mut parser = StageBeatStreamParser::new(StageSurface::Theater, &card.name, 8, voice_lang);
        let mut sparks: Vec<String> = Vec::new();
        let mut emitted_beats: Vec<StageBeat> = Vec::new();
        let mut pending = String::new();
        let mut full_raw = assembled.prefill_prefix.clone();
        let mut reasoning_raw = String::new();
        let prompt_chars = assembled.trace.total_chars;

        let req_started = std::time::Instant::now();
        let mut first_token_at: Option<std::time::Instant> = None;
        let mut latest_usage: Option<Value> = None;

        let inherited_thinking =
            resolve_inherited_thinking_mode(config, &effective_provider, &effective_model);
        let (request_messages, request_extras, defer_output_preprocess) = match request_override {
            Some(ov) => {
                if !ov.storage_mutations.is_empty() {
                    let _ = self.apply_preset_storage_mutations(&preset.id, &ov.storage_mutations);
                }
                (
                    ov.messages.unwrap_or_else(|| assembled.messages.clone()),
                    ov.extras,
                    ov.defer_output_preprocess,
                )
            }
            None => (assembled.messages.clone(), None, false),
        };
        let mut user_cancelled = cancel_token.is_cancelled();
        let stream_res = if user_cancelled {
            None
        } else if session.stream_output {
            tokio::select! {
                biased;
                _ = cancel_token.cancelled() => {
                    user_cancelled = true;
                    None
                }
                res = client.chat_raw_messages_event_stream_with_extras(
                    &effective_model,
                    &request_messages,
                    Some(&preset.sampling),
                    inherited_thinking,
                    request_extras.as_ref(),
                ) => Some(res),
            }
        } else {
            None
        };

        let forbidden_owned = forbidden_name_tokens(&card.name);
        let forbidden_refs: Vec<&str> = forbidden_owned.iter().map(String::as_str).collect();

        let mut stream_abort_err: Option<AppError> = None;
        let mut received_visible_delta = false;
        let mut streamed_tool_calls: Vec<StreamedToolCallAcc> = Vec::new();
        let mut stream_preview_state = crate::service::performance::StreamPreviewState::default();
        let mut oneshot_tool_calls: Vec<Value> = Vec::new();

        if !user_cancelled {
            if let Some(Ok(mut stream)) = stream_res {
                let mut last_prose_emit = std::time::Instant::now()
                    .checked_sub(std::time::Duration::from_millis(200))
                    .unwrap_or_else(std::time::Instant::now);
                let mut last_tool_emit = last_prose_emit;
                let mut last_emitted_preview = String::new();
                let mut last_emitted_thinking: Option<String> = None;
                loop {
                    let ev_opt = tokio::select! {
                        biased;
                        _ = cancel_token.cancelled() => {
                            user_cancelled = true;
                            break;
                        }
                        next_ev = stream.next() => next_ev,
                    };
                    let Some(ev_res) = ev_opt else {
                        break;
                    };
                    let mut is_reasoning_chunk = false;
                    let chunk = match ev_res {
                        Ok(ChatStreamEvent::ContentDelta { text, .. }) => text,
                        Ok(ChatStreamEvent::ReasoningDelta { text, .. }) => {
                            if !text.is_empty() {
                                if first_token_at.is_none() {
                                    first_token_at = Some(std::time::Instant::now());
                                }
                                reasoning_raw.push_str(&text);
                                is_reasoning_chunk = true;
                            }
                            String::new()
                        }
                        Ok(ChatStreamEvent::ToolCallDelta {
                            tool_index,
                            id,
                            name,
                            arguments,
                            ..
                        }) => {
                            if first_token_at.is_none() {
                                first_token_at = Some(std::time::Instant::now());
                            }
                            received_visible_delta = true;
                            push_tool_call_delta(
                                &mut streamed_tool_calls,
                                tool_index,
                                id,
                                name,
                                arguments,
                            );
                            if last_tool_emit.elapsed() >= std::time::Duration::from_millis(32) {
                                last_tool_emit = std::time::Instant::now();
                                let calls_json: Vec<Value> = streamed_tool_calls
                                    .iter()
                                    .map(StreamedToolCallAcc::to_spreset_value)
                                    .collect();
                                emit_theater_event(
                                    event_bus,
                                    EventKind::OutputDelta,
                                    OperationStatus::Delta,
                                    json!({
                                        "domain": "theater",
                                        "event": "tool_call_delta",
                                        "sessionId": &session.id,
                                        "turnId": &turn_id,
                                        "speakerId": &card.name,
                                        "calls": calls_json,
                                        "rawText": &full_raw,
                                        "thinkingText": if reasoning_raw.is_empty() { Value::Null } else { json!(&reasoning_raw) },
                                    }),
                                );
                            }
                            continue;
                        }
                        Ok(ChatStreamEvent::Usage(u)) => {
                            latest_usage = Some(u);
                            continue;
                        }
                        Ok(_) => continue,
                        Err(err) => {
                            tracing::warn!("Theater stream chunk error: {err}");
                            stream_abort_err = Some(err);
                            break;
                        }
                    };
                    if !chunk.is_empty() && first_token_at.is_none() {
                        first_token_at = Some(std::time::Instant::now());
                    }
                    if !chunk.is_empty() {
                        received_visible_delta = true;
                        full_raw.push_str(&chunk);
                    }
                    if preset.output_mode == OutputProtocolMode::DirectNarrative || is_reasoning_chunk {
                        if last_prose_emit.elapsed() >= std::time::Duration::from_millis(32) {
                            last_prose_emit = std::time::Instant::now();
                            let include_preview =
                                preset.output_mode == OutputProtocolMode::DirectNarrative;
                            let (preview, inline_think) =
                                stream_preview_state.extract(&full_raw, include_preview);
                            let combined_thinking =
                                combine_thinking_texts(&reasoning_raw, inline_think.as_deref());
                            if preview != last_emitted_preview
                                || combined_thinking != last_emitted_thinking
                            {
                                last_emitted_preview = preview.clone();
                                last_emitted_thinking = combined_thinking.clone();
                                emit_theater_event(
                                    event_bus,
                                    EventKind::OutputDelta,
                                    OperationStatus::Delta,
                                    json!({
                                        "domain": "theater",
                                        "event": "prose_delta",
                                        "sessionId": &session.id,
                                        "turnId": &turn_id,
                                        "speakerId": &card.name,
                                        "displayText": preview,
                                        "thinkingText": combined_thinking,
                                    }),
                                );
                            }
                        }
                        if preset.output_mode == OutputProtocolMode::DirectNarrative || is_reasoning_chunk {
                            continue;
                        }
                    }

                    pending.push_str(&chunk);
                    while let Some(item) = take_next_ndjson_object(&mut pending) {
                        if let Ok(val) = serde_json::from_str::<Value>(&item) {
                            if val.get("type").and_then(Value::as_str) == Some("sparks") {
                                extract_sparks_from_value(&val, &mut sparks);
                                continue;
                            }
                        }
                        if let Ok(new_beats) = parser.push(&item) {
                            for beat in new_beats {
                                emit_theater_event(
                                    event_bus,
                                    EventKind::OutputDelta,
                                    OperationStatus::Delta,
                                    json!({
                                        "domain": "theater",
                                        "event": "stage_beat",
                                        "sessionId": &session.id,
                                        "turnId": &turn_id,
                                        "beat": &beat,
                                    }),
                                );
                                if !scene_task_triggered {
                                    if let Some(spec) = resolve_scene_transition(
                                        user_text,
                                        &beat,
                                        next_scene_tag.as_deref(),
                                        next_lighting.as_deref(),
                                        next_bgm_mood.as_deref(),
                                        next_bg_path.is_some(),
                                    ) {
                                        scene_task_triggered = true;
                                        self.dispatch_async_backdrop(
                                            &session.id,
                                            &turn_id,
                                            config,
                                            event_bus,
                                            &spec,
                                            &forbidden_refs,
                                            &mut next_scene_tag,
                                            &mut next_lighting,
                                            &mut next_bgm_mood,
                                            &mut next_bg_path,
                                            &mut scene_status,
                                        );
                                    }
                                }
                                emitted_beats.push(beat);
                            }
                        }
                    }
                }
            } else if let Some(Err(stream_err)) = stream_res {
                if !should_fallback_to_non_streaming(&stream_err) {
                    return Err(stream_err);
                }
                tracing::warn!("Streaming theater call fell back to non-streaming: {stream_err}");
                let reply_opt = tokio::select! {
                    biased;
                    _ = cancel_token.cancelled() => {
                        user_cancelled = true;
                        None
                    }
                    res = client.chat_raw_messages_once_with_extras(
                        &effective_model,
                        &request_messages,
                        Some(&preset.sampling),
                        inherited_thinking,
                        request_extras.as_ref(),
                    ) => Some(res?),
                };
                if let Some(reply) = reply_opt {
                    first_token_at = Some(std::time::Instant::now());
                    if let Some(r) = reply.reasoning {
                        reasoning_raw.push_str(&r);
                    }
                    if let Some(u) = reply.usage {
                        latest_usage = Some(u);
                    }
                    if !reply.tool_calls.is_empty() {
                        received_visible_delta = true;
                        oneshot_tool_calls = normalize_tool_call_values(&reply.tool_calls);
                    }
                    if !reply.content.is_empty() {
                        received_visible_delta = true;
                        full_raw.push_str(&reply.content);
                    }
                }
            } else {
                // Explicit one-shot (non-streaming) mode configured on session.
                let reply_opt = tokio::select! {
                    biased;
                    _ = cancel_token.cancelled() => {
                        user_cancelled = true;
                        None
                    }
                    res = client.chat_raw_messages_once_with_extras(
                        &effective_model,
                        &request_messages,
                        Some(&preset.sampling),
                        inherited_thinking,
                        request_extras.as_ref(),
                    ) => Some(res?),
                };
                if let Some(reply) = reply_opt {
                    first_token_at = Some(std::time::Instant::now());
                    if let Some(r) = reply.reasoning {
                        reasoning_raw.push_str(&r);
                    }
                    if let Some(u) = reply.usage {
                        latest_usage = Some(u);
                    }
                    if !reply.tool_calls.is_empty() {
                        received_visible_delta = true;
                        oneshot_tool_calls = normalize_tool_call_values(&reply.tool_calls);
                    }
                    if !reply.content.is_empty() {
                        received_visible_delta = true;
                        full_raw.push_str(&reply.content);
                    }
                }
            }
        }

        if user_cancelled && !received_visible_delta {
            emit_theater_event(
                event_bus,
                EventKind::OutputFinished,
                OperationStatus::Cancelled,
                json!({
                    "domain": "theater",
                    "event": "turn_cancelled",
                    "sessionId": &session.id,
                    "turnId": &turn_id,
                    "partialSaved": false,
                }),
            );
            return Ok(json!({
                "session": session,
                "latestTurn": Value::Null,
                "sceneStatus": Value::Null,
                "loreMatched": lore_matched_count,
                "cancelled": true,
                "partialSaved": false,
                "memoryWriteTarget": "theater_isolated",
            }));
        }

        let stream_warning: Option<String> = match stream_abort_err {
            Some(err) if !received_visible_delta => return Err(err),
            Some(err) => Some(err.to_string()),
            None => None,
        };

        let finished_at = std::time::Instant::now();
        let total_ms = finished_at.duration_since(req_started).as_millis() as u64;
        let ttft_ms = first_token_at
            .map(|t| t.duration_since(req_started).as_millis() as u64)
            .unwrap_or(total_ms);
        let raw_gen_ms = first_token_at
            .map(|t| finished_at.duration_since(t).as_millis() as u64)
            .unwrap_or(total_ms);
        let gen_ms = if raw_gen_ms < 50 {
            total_ms.max(1)
        } else {
            raw_gen_ms
        };

        let final_tool_calls: Vec<Value> = if !oneshot_tool_calls.is_empty() {
            oneshot_tool_calls
        } else {
            streamed_tool_calls
                .iter()
                .map(StreamedToolCallAcc::to_spreset_value)
                .collect()
        };
        let spreset_output_active = preset.spreset_enabled
            && preset
                .spreset
                .as_ref()
                .is_some_and(crate::domain::stage::TheaterSPresetConfig::is_output_hook_active);
        let preset_id_for_pending = preset.id.clone();

        let voice_lang_owned = voice_lang.to_string();
        let pending_state = PendingSendFinalization {
            session_id: session_id.to_string(),
            preset_id: preset.id.clone(),
            user_text: user_text.to_string(),
            turn_id: turn_id.clone(),
            session: session.clone(),
            card,
            preset,
            model_profile,
            effective_parent_id,
            effective_provider,
            effective_model,
            voice_lang: voice_lang_owned,
            context_turns,
            branch_memory_tables,
            local_vars,
            initial_global_vars,
            global_vars,
            chat_metadata_update,
            chat_extra_updates,
            next_history_window_anchor_node_id: assembled.next_history_window_anchor_node_id,
            lorebook_state,
            merged_regex,
            final_trace: assembled.trace,
            lore_matched_count,
            prompt_chars,
            reasoning_raw: reasoning_raw.clone(),
            latest_usage,
            ttft_ms,
            total_ms,
            gen_ms,
            stream_warning,
            user_cancelled,
            emitted_beats,
            sparks,
            next_scene_tag,
            next_lighting,
            next_bgm_mood,
            next_bg_path,
            scene_status,
            scene_task_triggered,
            forbidden_owned,
            fallback_tool_calls: final_tool_calls.clone(),
            raw_fallback_text: full_raw.clone(),
        };

        if defer_output_preprocess && (spreset_output_active || !final_tool_calls.is_empty()) {
            let pending_token = new_protocol_id("pfin");
            {
                let mut map = self
                    .pending_finalizations
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                if map.len() >= 8 {
                    if let Some(oldest) = map.keys().next().cloned() {
                        map.remove(&oldest);
                    }
                }
                map.insert(
                    pending_token.clone(),
                    PendingTurnFinalization::Send(Box::new(pending_state)),
                );
            }
            return Ok(json!({
                "needsOutputPreprocess": true,
                "pendingToken": pending_token,
                "presetId": preset_id_for_pending,
                "sessionId": session.id,
                "turnId": turn_id,
                "rawText": full_raw,
                "reasoningRaw": reasoning_raw,
                "toolCalls": final_tool_calls,
                "cancelled": user_cancelled,
                "continued": false,
            }));
        }

        if full_raw.trim().is_empty() && !final_tool_calls.is_empty() {
            full_raw = fallback_extract_tool_call_text(&final_tool_calls);
        }
        self.commit_send_turn_output(pending_state, full_raw, config, repo, event_bus)
    }

    pub(super) fn commit_send_turn_output(
        self: &Arc<Self>,
        mut state: PendingSendFinalization,
        full_raw: String,
        config: &RuntimeConfig,
        repo: &Arc<dyn MemoryRepo>,
        event_bus: &EventBus,
    ) -> Result<Value> {
        let full_raw = recover_escaped_body_from_thinking_wrapper(&full_raw).unwrap_or(full_raw);
        let (no_think_raw, inline_thinking) = extract_thinking_blocks(&full_raw);
        let final_thinking = combine_thinking_texts(&state.reasoning_raw, inline_thinking.as_deref());

        let turn_metrics = build_theater_turn_metrics(
            state.latest_usage.as_ref(),
            state.prompt_chars,
            full_raw.chars().count() + state.reasoning_raw.chars().count(),
            &state.effective_provider,
            &state.effective_model,
            state.ttft_ms,
            state.total_ms,
            state.gen_ms,
            state.model_profile.as_ref(),
        );

        let base_stat_data = resolve_branch_stat_data(&state.context_turns, &state.card);
        // Strip `<think>` / `<think_nya>` blocks BEFORE MVU & memory-table extraction so draft
        // tags quoted inside CoT never mutate live game state.
        let (mvu_cleaned_raw, next_stat_data, mvu_applied_ops) =
            apply_mvu_update_if_present(&no_think_raw, base_stat_data.as_ref());
        if mvu_applied_ops > 0 {
            state
                .final_trace
                .applied_regex_names
                .push(format!("MVU 变量更新 ({mvu_applied_ops} 项)"));
        }
        let (post_table_raw, next_memory_tables, table_applied_ops) =
            if state.session.memory_table_enabled
                || mvu_cleaned_raw.to_ascii_lowercase().contains("<memorytableupdate")
            {
                let base_tables = if state.branch_memory_tables.is_empty() {
                    default_theater_memory_tables()
                } else {
                    state.branch_memory_tables.clone()
                };
                let tbl_res = extract_and_apply_memory_table_updates(&mvu_cleaned_raw, &base_tables);
                (
                    tbl_res.cleaned_prose,
                    if tbl_res.applied_ops > 0 {
                        Some(tbl_res.updated_tables)
                    } else {
                        None
                    },
                    tbl_res.applied_ops,
                )
            } else {
                (strip_memory_table_tags(&mvu_cleaned_raw), None, 0)
            };
        if table_applied_ops > 0 {
            state
                .final_trace
                .applied_regex_names
                .push(format!("记忆表册更新 ({table_applied_ops} 项)"));
        }

        let forbidden_refs: Vec<&str> = state.forbidden_owned.iter().map(String::as_str).collect();
        let (beats, suggested_actions) =
            if state.preset.output_mode == OutputProtocolMode::DirectNarrative {
                let (parsed_beats, parsed_sparks, rx_names, rx_warnings) =
                    parse_direct_narrative_output(
                        &post_table_raw,
                        &state.card.name,
                        &state.voice_lang,
                        &state.merged_regex,
                    );
                state.final_trace.applied_regex_names.extend(rx_names);
                state.final_trace.applied_regex_names.sort();
                state.final_trace.applied_regex_names.dedup();
                state.final_trace.warnings.extend(rx_warnings);
                for beat in &parsed_beats {
                    emit_theater_event(
                        event_bus,
                        EventKind::OutputDelta,
                        OperationStatus::Delta,
                        json!({
                            "domain": "theater",
                            "event": "stage_beat",
                            "sessionId": &state.session.id,
                            "turnId": &state.turn_id,
                            "beat": beat,
                        }),
                    );
                    if !state.scene_task_triggered && !state.user_cancelled {
                        if let Some(spec) = resolve_scene_transition(
                            &state.user_text,
                            beat,
                            state.next_scene_tag.as_deref(),
                            state.next_lighting.as_deref(),
                            state.next_bgm_mood.as_deref(),
                            state.next_bg_path.is_some(),
                        ) {
                            state.scene_task_triggered = true;
                            self.dispatch_async_backdrop(
                                &state.session.id,
                                &state.turn_id,
                                config,
                                event_bus,
                                &spec,
                                &forbidden_refs,
                                &mut state.next_scene_tag,
                                &mut state.next_lighting,
                                &mut state.next_bgm_mood,
                                &mut state.next_bg_path,
                                &mut state.scene_status,
                            );
                        }
                    }
                }
                (parsed_beats, default_sparks(parsed_sparks))
            } else if !state.emitted_beats.is_empty() {
                (state.emitted_beats, default_sparks(state.sparks))
            } else {
                let (fallback_beats, fallback_sparks) =
                    parse_theater_output(&full_raw, &state.card.name, &state.voice_lang);
                for beat in &fallback_beats {
                    emit_theater_event(
                        event_bus,
                        EventKind::OutputDelta,
                        OperationStatus::Delta,
                        json!({
                            "domain": "theater",
                            "event": "stage_beat",
                            "sessionId": &state.session.id,
                            "turnId": &state.turn_id,
                            "beat": beat,
                        }),
                    );
                    if !state.scene_task_triggered && !state.user_cancelled {
                        if let Some(spec) = resolve_scene_transition(
                            &state.user_text,
                            beat,
                            state.next_scene_tag.as_deref(),
                            state.next_lighting.as_deref(),
                            state.next_bgm_mood.as_deref(),
                            state.next_bg_path.is_some(),
                        ) {
                            state.scene_task_triggered = true;
                            self.dispatch_async_backdrop(
                                &state.session.id,
                                &state.turn_id,
                                config,
                                event_bus,
                                &spec,
                                &forbidden_refs,
                                &mut state.next_scene_tag,
                                &mut state.next_lighting,
                                &mut state.next_bgm_mood,
                                &mut state.next_bg_path,
                                &mut state.scene_status,
                            );
                        }
                    }
                }
                (fallback_beats, fallback_sparks)
            };

        let write_target = resolve_memory_write_target(
            StageSurface::Theater,
            state.session.memory_scope,
            &state.session.id,
            state.session.flowback_opt_in,
        );
        if write_target == MemoryWriteTarget::CompanionMainMemory {
            let stage_summary = beats
                .iter()
                .map(|b| format!("{}: {}", b.speaker_id, b.display_text))
                .collect::<Vec<_>>()
                .join("\n");
            let _ = repo.record_memory_exchange(
                &state.user_text,
                "",
                &stage_summary,
                &format!("theater:{}", state.session.id),
                true,
            );
        }

        let now = Utc::now().to_rfc3339();
        let pending_user_extra = state
            .chat_extra_updates
            .remove("__pending_user__")
            .unwrap_or_default();
        let protected_raw_output = if state.session.persona_analyzer_enabled {
            state
                .session
                .persona_analyzer_config
                .as_ref()
                .filter(|cfg| !cfg.format_protection.is_empty())
                .map(|cfg| apply_format_protection(&full_raw, &cfg.format_protection))
                .unwrap_or_else(|| full_raw.clone())
        } else {
            full_raw.clone()
        };
        let stage_turn = TheaterTurn {
            id: state.turn_id.clone(),
            role: "stage".into(),
            user_input: None,
            beats,
            suggested_actions: suggested_actions.clone(),
            background_path: state.next_bg_path.clone(),
            cg_path: None,
            thinking_text: final_thinking.clone(),
            metrics: Some(turn_metrics.clone()),
            stat_data: next_stat_data.clone(),
            raw_output: Some(protected_raw_output),
            extra: serde_json::Map::new(),
            created_at: now.clone(),
        };
        let node_memory_tables_snapshot = next_memory_tables
            .clone()
            .or_else(|| (!state.branch_memory_tables.is_empty()).then(|| state.branch_memory_tables.clone()));
        let story_node = TheaterStoryNode {
            id: state.turn_id.clone(),
            parent_id: state.effective_parent_id,
            user_input: Some(state.user_text),
            stage_turn: stage_turn.clone(),
            stat_data: next_stat_data,
            memory_tables: node_memory_tables_snapshot,
            variables: Some(state.local_vars.clone()),
            lorebook_state: (!state.lorebook_state.entries.is_empty()).then_some(state.lorebook_state),
            extra: pending_user_extra,
            created_at: now.clone(),
        };

        let updated_session = {
            let mut catalog = self.lock_catalog();
            // Apply only delta-modified global_vars so concurrent bridge writes during streaming
            // are preserved, and persist catalog_meta.json when global_vars actually changed.
            let mut global_vars_changed = false;
            for (k, v) in &state.global_vars {
                if state.initial_global_vars.get(k) != Some(v) {
                    catalog.global_vars.insert(k.clone(), v.clone());
                    global_vars_changed = true;
                }
            }
            for k in state.initial_global_vars.keys() {
                if !state.global_vars.contains_key(k) {
                    catalog.global_vars.remove(k);
                    global_vars_changed = true;
                }
            }
            let target = catalog
                .sessions
                .iter_mut()
                .find(|s| s.id == state.session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{}' not found", state.session_id))
                })?;
            target.ensure_story_tree();
            target.current_scene_tag = state.next_scene_tag;
            target.current_lighting = state.next_lighting;
            target.current_bgm_mood = state.next_bgm_mood;
            target.variables = state.local_vars;
            if let Some(meta_patch) = state.chat_metadata_update {
                target.chat_metadata = meta_patch;
            }
            if !state.chat_extra_updates.is_empty() {
                apply_chat_extra_updates_to_session(target, &state.chat_extra_updates);
            }
            let has_active_d0_lorebook = state.final_trace.lorebook_hits.iter().any(|h| {
                h.position == crate::domain::stage::LorebookPosition::AtDepth && h.depth == 0
            });
            if has_active_d0_lorebook && has_stale_empty_d0_catgod_ledger(&target.chat_metadata) {
                invalidate_session_catgod_oracle_ledger(target);
            }
            if let Some(updated_tables) = next_memory_tables {
                target.memory_tables = updated_tables;
            }
            target.last_prompt_trace = Some(state.final_trace.clone());
            target.story_nodes.push(story_node);
            target.active_leaf_id = Some(state.turn_id.clone());
            if state.next_history_window_anchor_node_id != target.history_window_anchor_node_id {
                target.set_branch_history_window_anchor(state.next_history_window_anchor_node_id);
            }
            target.rebuild_active_turns();
            if target.current_background_path.is_none() {
                target.current_background_path = state.next_bg_path;
            }
            target.updated_at = now;
            let cloned = target.clone();
            if global_vars_changed {
                self.save_catalog(&catalog)?;
            } else {
                self.save_single_session(&catalog, &state.session_id)?;
            }
            cloned
        };

        if !state.user_cancelled {
            self.spawn_post_turn_memory_maintenance(&updated_session, &state.turn_id, config, event_bus);
            self.spawn_post_turn_persona_analyzer(&updated_session, &state.turn_id, config, event_bus);
        }

        emit_theater_event(
            event_bus,
            EventKind::OutputFinished,
            if state.user_cancelled {
                OperationStatus::Cancelled
            } else {
                OperationStatus::Finished
            },
            json!({
                "domain": "theater",
                "event": "turn_finished",
                "sessionId": &state.session.id,
                "turnId": &state.turn_id,
                "suggestedActions": suggested_actions,
                "loreMatched": state.lore_matched_count,
                "metrics": &turn_metrics,
                "cancelled": state.user_cancelled,
                "partialSaved": state.user_cancelled,
            }),
        );

        Ok(json!({
            "session": updated_session,
            "latestTurn": stage_turn,
            "sceneStatus": state.scene_status,
            "loreMatched": state.lore_matched_count,
            "promptTrace": state.final_trace,
            "metrics": turn_metrics,
            "streamWarning": state.stream_warning,
            "cancelled": state.user_cancelled,
            "partialSaved": state.user_cancelled,
            "memoryWriteTarget": match write_target {
                MemoryWriteTarget::CompanionMainMemory => "companion_shared",
                MemoryWriteTarget::TheaterSessionOnly { .. } => "theater_isolated",
            },
        }))
    }

    /// Continue generating in-place for an existing story node (e.g. when prose was truncated
    /// by `max_tokens` or the user wants a longer scene without adding a fake user turn).
    #[allow(clippy::too_many_arguments)]
    pub async fn continue_node(
        self: &Arc<Self>,
        session_id: &str,
        node_id: &str,
        config: &RuntimeConfig,
        local_e5: LocalE5Embedder,
        repo: &Arc<dyn MemoryRepo>,
        event_bus: &EventBus,
    ) -> Result<Value> {
        self.continue_node_with_override(
            session_id, node_id, None, config, local_e5, repo, event_bus,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn continue_node_with_override(
        self: &Arc<Self>,
        session_id: &str,
        node_id: &str,
        request_override: Option<TheaterPreparedRequestOverride>,
        config: &RuntimeConfig,
        local_e5: LocalE5Embedder,
        repo: &Arc<dyn MemoryRepo>,
        event_bus: &EventBus,
    ) -> Result<Value> {
        let flight_guard = self.acquire_session_flight(session_id)?;
        let cancel_token = flight_guard.cancel_token();
        self.flush_catalog_now()?;
        let (
            session,
            target_node,
            card,
            preset,
            persona,
            model_profile,
            worldbooks,
            global_regex,
            mut global_vars,
            inject_typography_guide,
            context_turns,
        ) = {
            let mut catalog = self.lock_catalog();
            let session = catalog
                .sessions
                .iter_mut()
                .find(|s| s.id == session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            session.ensure_story_tree();
            let resolved_node_id = if node_id.trim().is_empty() {
                session.active_leaf_id.clone().ok_or_else(|| {
                    AppError::Parse("当前剧场还没有可续写的书页。".into())
                })?
            } else {
                node_id.trim().to_string()
            };
            let target_node = session
                .story_nodes
                .iter()
                .find(|n| n.id == resolved_node_id)
                .cloned()
                .ok_or_else(|| {
                    AppError::NotFound(format!("Story node '{resolved_node_id}' not found"))
                })?;
            let context_turns = session.turns_for_node_path(target_node.parent_id.as_deref());
            let session_clone = session.clone();
            let card = catalog
                .cards
                .iter()
                .find(|c| c.id == session_clone.card_id)
                .cloned()
                .ok_or_else(|| AppError::NotFound("Theater card missing".into()))?;
            let base_preset = resolve_effective_preset(&catalog, &session_clone, &card);
            let eff_prov = session_clone
                .provider_override
                .as_deref()
                .filter(|p| !p.trim().is_empty())
                .unwrap_or(config.reason_primary.provider.as_str());
            let eff_mod = session_clone
                .model_override
                .as_deref()
                .filter(|m| !m.trim().is_empty())
                .unwrap_or(config.reason_primary.model.as_str());
            let model_profile = resolve_model_profile(&catalog, eff_prov, eff_mod);
            let preset = model_profile
                .as_ref()
                .map(|prof| apply_model_profile_to_preset(&base_preset, prof))
                .unwrap_or(base_preset);
            let persona = resolve_effective_persona(&catalog, Some(&session_clone));
            let active_wbs = collect_active_worldbooks(&catalog, &session_clone, Some(&card));
            (
                session_clone,
                target_node,
                card,
                preset,
                persona,
                model_profile,
                active_wbs,
                catalog.regex_scripts.clone(),
                catalog.global_vars.clone(),
                catalog.inject_typography_guide,
                context_turns,
            )
        };

        let initial_global_vars_continue = global_vars.clone();
        let chat_metadata_update_continue = request_override
            .as_ref()
            .and_then(|ov| ov.chat_metadata_update.clone());
        let chat_extra_updates_continue = request_override
            .as_ref()
            .map(|ov| ov.chat_extra_updates.clone())
            .unwrap_or_default();
        let existing_prose = target_node
            .stage_turn
            .beats
            .iter()
            .map(|b| b.display_text.trim_end())
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("\n\n");
        let existing_thinking = target_node.stage_turn.thinking_text.clone();
        let turn_id = target_node.id.clone();

        emit_theater_event(
            event_bus,
            EventKind::OutputStarted,
            OperationStatus::Started,
            json!({
                "domain": "theater",
                "event": "turn_started",
                "sessionId": &session.id,
                "turnId": &turn_id,
                "outputMode": &preset.output_mode,
                "continued": true,
            }),
        );

        let voice_lang = card
            .voice_binding
            .as_ref()
            .map(|b| b.language.as_str())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(config.companion.tts_speech_language.as_str());

        let anchor_user_text = target_node
            .user_input
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(if preset.builtin {
                "（请顺着当前开场剧情继续往下推进）"
            } else {
                ""
            });

        let use_assistant_prefill =
            preset.prefill_mode == PrefillMode::AssistantMessage && !existing_prose.is_empty();
        let use_continue_in_history = !use_assistant_prefill && !existing_prose.is_empty();
        let full_continue_turns = session.turns_for_node_path(Some(target_node.id.as_str()));
        let continue_nudge = build_continue_fallback_user_instruction(&preset, &existing_prose);

        let cached_prepared = request_override
            .as_ref()
            .and_then(|ov| ov.prepare_token.as_deref())
            .and_then(|tok| self.take_prepared_turn(tok, &session.id, "continue"));
        let branch_memory_tables =
            session.resolve_branch_memory_tables(Some(target_node.id.as_str()));
        let (assembled, local_vars, lorebook_state) =
            if let Some(cached) = cached_prepared {
                global_vars = cached.global_vars;
                (cached.assembled, cached.local_vars, cached.lorebook_state)
            } else {
                let mut lv = session.resolve_branch_variables(target_node.parent_id.as_deref());
                let mut ls = session.resolve_branch_lorebook_state(target_node.parent_id.as_deref());
                let assembly_turns: &[TheaterTurn] = if use_continue_in_history {
                    &full_continue_turns
                } else {
                    &context_turns
                };
                let assembly_user: &str = if use_continue_in_history {
                    &continue_nudge
                } else {
                    anchor_user_text
                };
                let continue_seed = use_assistant_prefill.then_some(existing_prose.as_str());
                let local_gallery_files = if card_has_native_image_rules(&card) {
                    Vec::new()
                } else {
                    self.scan_card_local_gallery_filenames(&card.id, 24)
                };
                let asm = build_turn_assembly_with_continue_seed(
                    &session,
                    &card,
                    &preset,
                    &persona,
                    &worldbooks,
                    &global_regex,
                    assembly_turns,
                    &branch_memory_tables,
                    assembly_user,
                    None,
                    "continue",
                    continue_seed,
                    inject_typography_guide,
                    &local_gallery_files,
                    config,
                    local_e5.clone(),
                    &self.lorebook_embedding_cache,
                    &self.history_embedding_cache,
                    repo,
                    &mut lv,
                    &mut global_vars,
                    &mut ls,
                )
                .await;
                (asm, lv, ls)
            };

        let primary_messages_owned: Vec<Value> = if use_assistant_prefill {
            build_assistant_prefill_continue_messages(&assembled, &existing_prose)
        } else {
            assembled.messages.clone()
        };

        // Fallback messages used ONLY if an endpoint rejects trailing assistant prefill:
        // insert `existing_prose` + continuation nudge inside `chatHistory` (before
        // `post_history_rel` & `apply_role_merge`) when retrying without prefill.
        let fallback_messages_owned: Vec<Value> = if use_assistant_prefill {
            let mut fb_lv = session.resolve_branch_variables(target_node.parent_id.as_deref());
            let mut fb_gv = initial_global_vars_continue.clone();
            let mut fb_ls = session.resolve_branch_lorebook_state(target_node.parent_id.as_deref());
            let local_gallery_files = if card_has_native_image_rules(&card) {
                Vec::new()
            } else {
                self.scan_card_local_gallery_filenames(&card.id, 24)
            };
            build_turn_assembly(
                &session,
                &card,
                &preset,
                &persona,
                &worldbooks,
                &global_regex,
                &full_continue_turns,
                &branch_memory_tables,
                &continue_nudge,
                None,
                "continue",
                inject_typography_guide,
                &local_gallery_files,
                config,
                local_e5,
                &self.lorebook_embedding_cache,
                &self.history_embedding_cache,
                repo,
                &mut fb_lv,
                &mut fb_gv,
                &mut fb_ls,
            )
            .await
            .messages
        } else {
            primary_messages_owned.clone()
        };

        let mut merged_regex = Vec::new();
        merged_regex.extend(global_regex.iter().cloned());
        merged_regex.extend(preset.regex_scripts.iter().cloned());
        merged_regex.extend(card.regex_scripts.iter().cloned());

        let clients = build_clients(config);
        let effective_provider = session
            .provider_override
            .as_deref()
            .filter(|p| !p.trim().is_empty() && clients.contains_key(*p))
            .unwrap_or(config.reason_primary.provider.as_str())
            .to_string();
        let effective_model = session
            .model_override
            .as_deref()
            .filter(|m| !m.trim().is_empty())
            .unwrap_or(config.reason_primary.model.as_str())
            .to_string();
        let client = clients
            .get(&effective_provider)
            .ok_or_else(|| AppError::Config("请先在设置中配置主推理模型后再续写。".into()))?
            .clone()
            .with_pre_budgeted_messages(true);

        let prompt_chars = assembled.trace.total_chars
            + if use_assistant_prefill {
                existing_prose.chars().count()
            } else {
                0
            };
        let req_started = std::time::Instant::now();
        let mut first_token_at: Option<std::time::Instant> = None;
        let mut latest_usage: Option<Value> = None;
        let mut new_raw = String::new();
        let mut reasoning_raw = String::new();

        let primary_messages: &[Value] = &primary_messages_owned;
        let fallback_messages: &[Value] = &fallback_messages_owned;

        let inherited_thinking =
            resolve_inherited_thinking_mode(config, &effective_provider, &effective_model);
        let (override_messages, request_extras, defer_output_preprocess) = match request_override {
            Some(ov) => {
                if !ov.storage_mutations.is_empty() {
                    let _ = self.apply_preset_storage_mutations(&preset.id, &ov.storage_mutations);
                }
                (ov.messages, ov.extras, ov.defer_output_preprocess)
            }
            None => (None, None, false),
        };
        let effective_primary_messages: &[Value] = override_messages
            .as_deref()
            .unwrap_or(primary_messages);
        let mut continue_abort_err: Option<AppError> = None;
        let mut user_cancelled = cancel_token.is_cancelled();
        let mut streamed_tool_calls: Vec<StreamedToolCallAcc> = Vec::new();
        let mut oneshot_tool_calls: Vec<Value> = Vec::new();

        let continue_stream = if user_cancelled {
            None
        } else if session.stream_output {
            let mut stream_res_opt = tokio::select! {
                biased;
                _ = cancel_token.cancelled() => {
                    user_cancelled = true;
                    None
                }
                res = client.chat_raw_messages_event_stream_with_extras(
                    &effective_model,
                    effective_primary_messages,
                    Some(&preset.sampling),
                    inherited_thinking,
                    request_extras.as_ref(),
                ) => Some(res),
            };

            if let Some(Err(ref err)) = stream_res_opt {
                if override_messages.is_none()
                    && use_assistant_prefill
                    && should_retry_continue_without_prefill(err)
                {
                    tracing::debug!(
                        "Assistant prefill continue rejected by endpoint ({err}); falling back to user continue anchor"
                    );
                    stream_res_opt = tokio::select! {
                        biased;
                        _ = cancel_token.cancelled() => {
                            user_cancelled = true;
                            None
                        }
                        res = client.chat_raw_messages_event_stream_with_extras(
                            &effective_model,
                            fallback_messages,
                            Some(&preset.sampling),
                            inherited_thinking,
                            request_extras.as_ref(),
                        ) => Some(res),
                    };
                }
            }
            match stream_res_opt {
                Some(res) => Some(res?),
                None => None,
            }
        } else {
            let mut once_res_opt = tokio::select! {
                biased;
                _ = cancel_token.cancelled() => {
                    user_cancelled = true;
                    None
                }
                res = client.chat_raw_messages_once_with_extras(
                    &effective_model,
                    effective_primary_messages,
                    Some(&preset.sampling),
                    inherited_thinking,
                    request_extras.as_ref(),
                ) => Some(res),
            };
            if let Some(Err(ref err)) = once_res_opt {
                if override_messages.is_none()
                    && use_assistant_prefill
                    && should_retry_continue_without_prefill(err)
                {
                    once_res_opt = tokio::select! {
                        biased;
                        _ = cancel_token.cancelled() => {
                            user_cancelled = true;
                            None
                        }
                        res = client.chat_raw_messages_once_with_extras(
                            &effective_model,
                            fallback_messages,
                            Some(&preset.sampling),
                            inherited_thinking,
                            request_extras.as_ref(),
                        ) => Some(res),
                    };
                }
            }
            if let Some(once_res) = once_res_opt {
                let reply = once_res?;
                first_token_at = Some(std::time::Instant::now());
                if let Some(r) = reply.reasoning {
                    reasoning_raw.push_str(&r);
                }
                if let Some(u) = reply.usage {
                    latest_usage = Some(u);
                }
                if !reply.tool_calls.is_empty() {
                    oneshot_tool_calls = normalize_tool_call_values(&reply.tool_calls);
                }
                new_raw.push_str(&reply.content);
            }
            None
        };

        let mut last_prose_emit = std::time::Instant::now()
            .checked_sub(std::time::Duration::from_millis(200))
            .unwrap_or_else(std::time::Instant::now);
        let mut last_tool_emit = last_prose_emit;
        let mut last_emitted_preview = String::new();
        let mut last_emitted_thinking: Option<String> = None;
        let mut continue_preview_state = crate::service::performance::StreamPreviewState::default();

        if !user_cancelled {
            if let Some(mut stream) = continue_stream {
                loop {
                    let ev_opt = tokio::select! {
                        biased;
                        _ = cancel_token.cancelled() => {
                            user_cancelled = true;
                            break;
                        }
                        next_ev = stream.next() => next_ev,
                    };
                    let Some(ev_res) = ev_opt else {
                        break;
                    };
                    let mut is_reasoning_chunk = false;
                    let chunk = match ev_res {
                        Ok(ChatStreamEvent::ContentDelta { text, .. }) => text,
                        Ok(ChatStreamEvent::ReasoningDelta { text, .. }) => {
                            if !text.is_empty() {
                                if first_token_at.is_none() {
                                    first_token_at = Some(std::time::Instant::now());
                                }
                                reasoning_raw.push_str(&text);
                                is_reasoning_chunk = true;
                            }
                            String::new()
                        }
                        Ok(ChatStreamEvent::ToolCallDelta {
                            tool_index,
                            id,
                            name,
                            arguments,
                            ..
                        }) => {
                            if first_token_at.is_none() {
                                first_token_at = Some(std::time::Instant::now());
                            }
                            push_tool_call_delta(
                                &mut streamed_tool_calls,
                                tool_index,
                                id,
                                name,
                                arguments,
                            );
                            if last_tool_emit.elapsed() >= std::time::Duration::from_millis(32) {
                                last_tool_emit = std::time::Instant::now();
                                let calls_json: Vec<Value> = streamed_tool_calls
                                    .iter()
                                    .map(StreamedToolCallAcc::to_spreset_value)
                                    .collect();
                                emit_theater_event(
                                    event_bus,
                                    EventKind::OutputDelta,
                                    OperationStatus::Delta,
                                    json!({
                                        "domain": "theater",
                                        "event": "tool_call_delta",
                                        "sessionId": &session.id,
                                        "turnId": &turn_id,
                                        "speakerId": &card.name,
                                        "calls": calls_json,
                                        "rawText": &new_raw,
                                        "existingProse": &existing_prose,
                                        "continued": true,
                                        "thinkingText": if reasoning_raw.is_empty() { Value::Null } else { json!(&reasoning_raw) },
                                    }),
                                );
                            }
                            continue;
                        }
                        Ok(ChatStreamEvent::Usage(u)) => {
                            latest_usage = Some(u);
                            continue;
                        }
                        Ok(_) => continue,
                        Err(err) => {
                            tracing::warn!("Theater continue stream chunk error: {err}");
                            continue_abort_err = Some(err);
                            break;
                        }
                    };
                    if !chunk.is_empty() && first_token_at.is_none() {
                        first_token_at = Some(std::time::Instant::now());
                    }
                    if !chunk.is_empty() {
                        new_raw.push_str(&chunk);
                    }
                    let _ = is_reasoning_chunk;
                    if last_prose_emit.elapsed() >= std::time::Duration::from_millis(32) {
                        last_prose_emit = std::time::Instant::now();
                        let (delta_preview, inline_think) =
                            continue_preview_state.extract(&new_raw, true);
                        let new_thinking = combine_thinking_texts(&reasoning_raw, inline_think.as_deref());
                        let combined_thinking = combine_thinking_texts(
                            existing_thinking.as_deref().unwrap_or(""),
                            new_thinking.as_deref(),
                        );
                        let merged_preview = merge_continued_prose(&existing_prose, &delta_preview);
                        if merged_preview != last_emitted_preview
                            || combined_thinking != last_emitted_thinking
                        {
                            last_emitted_preview = merged_preview.clone();
                            last_emitted_thinking = combined_thinking.clone();
                            emit_theater_event(
                                event_bus,
                                EventKind::OutputDelta,
                                OperationStatus::Delta,
                                json!({
                                    "domain": "theater",
                                    "event": "prose_delta",
                                    "sessionId": &session.id,
                                    "turnId": &turn_id,
                                    "speakerId": &card.name,
                                    "displayText": merged_preview,
                                    "thinkingText": combined_thinking,
                                }),
                            );
                        }
                    }
                }
            }
        }

        let final_tool_calls: Vec<Value> = if !oneshot_tool_calls.is_empty() {
            oneshot_tool_calls
        } else {
            streamed_tool_calls
                .iter()
                .map(StreamedToolCallAcc::to_spreset_value)
                .collect()
        };

        if user_cancelled && new_raw.trim().is_empty() && final_tool_calls.is_empty() {
            emit_theater_event(
                event_bus,
                EventKind::OutputFinished,
                OperationStatus::Cancelled,
                json!({
                    "domain": "theater",
                    "event": "turn_cancelled",
                    "sessionId": &session.id,
                    "turnId": &turn_id,
                    "continued": true,
                    "partialSaved": false,
                }),
            );
            return Ok(json!({
                "session": session,
                "latestTurn": target_node.stage_turn,
                "continued": true,
                "cancelled": true,
                "partialSaved": false,
            }));
        }

        let continue_warning: Option<String> = match continue_abort_err {
            Some(err) if new_raw.trim().is_empty() && final_tool_calls.is_empty() => return Err(err),
            Some(err) => Some(err.to_string()),
            None => None,
        };

        let finished_at = std::time::Instant::now();
        let total_ms = finished_at.duration_since(req_started).as_millis() as u64;
        let ttft_ms = first_token_at
            .map(|t| t.duration_since(req_started).as_millis() as u64)
            .unwrap_or(total_ms);
        let raw_gen_ms = first_token_at
            .map(|t| finished_at.duration_since(t).as_millis() as u64)
            .unwrap_or(total_ms);
        let gen_ms = if raw_gen_ms < 50 {
            total_ms.max(1)
        } else {
            raw_gen_ms
        };

        let spreset_output_active = preset.spreset_enabled
            && preset
                .spreset
                .as_ref()
                .is_some_and(crate::domain::stage::TheaterSPresetConfig::is_output_hook_active);
        let preset_id_for_pending = preset.id.clone();

        let voice_lang_owned = voice_lang.to_string();
        let pending_state = PendingContinueFinalization {
            session_id: session_id.to_string(),
            preset_id: preset.id.clone(),
            turn_id: turn_id.clone(),
            session: session.clone(),
            target_node,
            card,
            model_profile,
            effective_provider,
            effective_model,
            voice_lang: voice_lang_owned,
            existing_prose: existing_prose.clone(),
            existing_thinking,
            context_turns,
            branch_memory_tables,
            local_vars,
            initial_global_vars: initial_global_vars_continue,
            global_vars,
            chat_metadata_update: chat_metadata_update_continue,
            chat_extra_updates: chat_extra_updates_continue,
            next_history_window_anchor_node_id: assembled.next_history_window_anchor_node_id,
            lorebook_state,
            merged_regex,
            final_trace: assembled.trace,
            prompt_chars,
            reasoning_raw: reasoning_raw.clone(),
            latest_usage,
            ttft_ms,
            total_ms,
            gen_ms,
            continue_warning,
            user_cancelled,
            fallback_tool_calls: final_tool_calls.clone(),
            raw_fallback_text: new_raw.clone(),
        };

        if defer_output_preprocess && (spreset_output_active || !final_tool_calls.is_empty()) {
            let pending_token = new_protocol_id("pfin");
            {
                let mut map = self
                    .pending_finalizations
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                if map.len() >= 8 {
                    if let Some(oldest) = map.keys().next().cloned() {
                        map.remove(&oldest);
                    }
                }
                map.insert(
                    pending_token.clone(),
                    PendingTurnFinalization::Continue(Box::new(pending_state)),
                );
            }
            return Ok(json!({
                "needsOutputPreprocess": true,
                "pendingToken": pending_token,
                "presetId": preset_id_for_pending,
                "sessionId": session.id,
                "turnId": turn_id,
                "rawText": new_raw,
                "existingProse": existing_prose,
                "reasoningRaw": reasoning_raw,
                "toolCalls": final_tool_calls,
                "cancelled": user_cancelled,
                "continued": true,
            }));
        }

        if new_raw.trim().is_empty() && !final_tool_calls.is_empty() {
            new_raw = fallback_extract_tool_call_text(&final_tool_calls);
        }
        self.commit_continue_node_output(pending_state, new_raw, config, event_bus)
    }

    pub(super) fn commit_continue_node_output(
        self: &Arc<Self>,
        mut state: PendingContinueFinalization,
        new_raw: String,
        config: &RuntimeConfig,
        event_bus: &EventBus,
    ) -> Result<Value> {
        let new_raw = recover_escaped_body_from_thinking_wrapper(&new_raw).unwrap_or(new_raw);
        let (cleaned_new_raw, inline_new_thinking) = extract_thinking_blocks(&new_raw);
        let new_thinking = combine_thinking_texts(&state.reasoning_raw, inline_new_thinking.as_deref());
        let final_thinking = combine_thinking_texts(
            state.existing_thinking.as_deref().unwrap_or(""),
            new_thinking.as_deref(),
        );

        let delta_metrics = build_theater_turn_metrics(
            state.latest_usage.as_ref(),
            state.prompt_chars,
            new_raw.chars().count() + state.reasoning_raw.chars().count(),
            &state.effective_provider,
            &state.effective_model,
            state.ttft_ms,
            state.total_ms,
            state.gen_ms,
            state.model_profile.as_ref(),
        );
        let merged_metrics = merge_turn_metrics(state.target_node.stage_turn.metrics.as_ref(), delta_metrics);

        let base_stat_data = state
            .target_node
            .stage_turn
            .stat_data
            .clone()
            .or_else(|| state.target_node.stat_data.clone())
            .or_else(|| resolve_branch_stat_data(&state.context_turns, &state.card));
        let (cleaned_new_mvu, next_stat_data, mvu_applied_ops) =
            apply_mvu_update_if_present(&cleaned_new_raw, base_stat_data.as_ref());
        let (cleaned_new_tbl, next_memory_tables, table_applied_ops) =
            if state.session.memory_table_enabled
                || cleaned_new_mvu.to_ascii_lowercase().contains("<memorytableupdate")
            {
                let base_tables = if state.branch_memory_tables.is_empty() {
                    default_theater_memory_tables()
                } else {
                    state.branch_memory_tables.clone()
                };
                let tbl_res = extract_and_apply_memory_table_updates(&cleaned_new_mvu, &base_tables);
                (
                    tbl_res.cleaned_prose,
                    if tbl_res.applied_ops > 0 {
                        Some(tbl_res.updated_tables)
                    } else {
                        None
                    },
                    tbl_res.applied_ops,
                )
            } else {
                (strip_memory_table_tags(&cleaned_new_mvu), None, 0)
            };
        let existing_raw = state
            .target_node
            .stage_turn
            .raw_output
            .as_deref()
            .unwrap_or(&state.existing_prose);
        let merged_full_raw = merge_continued_prose(existing_raw, &cleaned_new_raw);
        let merged_raw = merge_continued_prose(&state.existing_prose, &cleaned_new_tbl);
        if mvu_applied_ops > 0 {
            state
                .final_trace
                .applied_regex_names
                .push(format!("MVU 变量更新 ({mvu_applied_ops} 项)"));
        }
        if table_applied_ops > 0 {
            state
                .final_trace
                .applied_regex_names
                .push(format!("记忆表册更新 ({table_applied_ops} 项)"));
        }
        let (parsed_beats, parsed_sparks, rx_names, rx_warnings) =
            parse_direct_narrative_output(&merged_raw, &state.card.name, &state.voice_lang, &state.merged_regex);
        state.final_trace.applied_regex_names.extend(rx_names);
        state.final_trace.applied_regex_names.sort();
        state.final_trace.applied_regex_names.dedup();
        state.final_trace.warnings.extend(rx_warnings);

        let suggested_actions = if !parsed_sparks.is_empty() {
            parsed_sparks
        } else if !state.target_node.stage_turn.suggested_actions.is_empty() {
            state.target_node.stage_turn.suggested_actions.clone()
        } else {
            default_sparks(Vec::new())
        };

        let now = Utc::now().to_rfc3339();
        let protected_merged_raw = if state.session.persona_analyzer_enabled {
            state
                .session
                .persona_analyzer_config
                .as_ref()
                .filter(|cfg| !cfg.format_protection.is_empty())
                .map(|cfg| apply_format_protection(&merged_full_raw, &cfg.format_protection))
                .unwrap_or(merged_full_raw)
        } else {
            merged_full_raw
        };
        let updated_turn = TheaterTurn {
            id: state.turn_id.clone(),
            role: "stage".into(),
            user_input: None,
            beats: parsed_beats,
            suggested_actions: suggested_actions.clone(),
            background_path: state.target_node.stage_turn.background_path.clone(),
            cg_path: state.target_node.stage_turn.cg_path.clone(),
            thinking_text: final_thinking,
            metrics: Some(merged_metrics.clone()),
            stat_data: next_stat_data.clone(),
            raw_output: Some(protected_merged_raw),
            extra: state.target_node.stage_turn.extra.clone(),
            created_at: state.target_node.stage_turn.created_at.clone(),
        };

        let updated_session = {
            let mut catalog = self.lock_catalog();
            let mut global_vars_changed = false;
            for (k, v) in &state.global_vars {
                if state.initial_global_vars.get(k) != Some(v) {
                    catalog.global_vars.insert(k.clone(), v.clone());
                    global_vars_changed = true;
                }
            }
            for k in state.initial_global_vars.keys() {
                if !state.global_vars.contains_key(k) {
                    catalog.global_vars.remove(k);
                    global_vars_changed = true;
                }
            }
            let target = catalog
                .sessions
                .iter_mut()
                .find(|s| s.id == state.session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{}' not found", state.session_id))
                })?;
            target.ensure_story_tree();
            if let Some(node) = target.story_nodes.iter_mut().find(|n| n.id == state.turn_id) {
                node.stage_turn = updated_turn.clone();
                node.stat_data = next_stat_data;
                node.memory_tables = next_memory_tables
                    .clone()
                    .or_else(|| (!state.branch_memory_tables.is_empty()).then(|| state.branch_memory_tables.clone()));
                node.variables = Some(state.local_vars.clone());
                node.lorebook_state = (!state.lorebook_state.entries.is_empty()).then_some(state.lorebook_state);
            }
            target.variables = state.local_vars;
            if let Some(meta_patch) = state.chat_metadata_update {
                target.chat_metadata = meta_patch;
            }
            if !state.chat_extra_updates.is_empty() {
                apply_chat_extra_updates_to_session(target, &state.chat_extra_updates);
            }
            let has_active_d0_lorebook = state.final_trace.lorebook_hits.iter().any(|h| {
                h.position == crate::domain::stage::LorebookPosition::AtDepth && h.depth == 0
            });
            if has_active_d0_lorebook && has_stale_empty_d0_catgod_ledger(&target.chat_metadata) {
                invalidate_session_catgod_oracle_ledger(target);
            }
            if let Some(updated_tables) = next_memory_tables {
                target.memory_tables = updated_tables;
            }
            if state.next_history_window_anchor_node_id != target.history_window_anchor_node_id {
                target.set_branch_history_window_anchor(state.next_history_window_anchor_node_id);
            }
            target.rebuild_active_turns();
            target.updated_at = now;
            let cloned = target.clone();
            if global_vars_changed {
                self.save_catalog(&catalog)?;
            } else {
                self.save_single_session(&catalog, &state.session_id)?;
            }
            cloned
        };

        if !state.user_cancelled {
            self.spawn_post_turn_memory_maintenance(&updated_session, &state.turn_id, config, event_bus);
            self.spawn_post_turn_persona_analyzer(&updated_session, &state.turn_id, config, event_bus);
        }

        emit_theater_event(
            event_bus,
            EventKind::OutputFinished,
            if state.user_cancelled {
                OperationStatus::Cancelled
            } else {
                OperationStatus::Finished
            },
            json!({
                "domain": "theater",
                "event": "turn_finished",
                "sessionId": &state.session.id,
                "turnId": &state.turn_id,
                "suggestedActions": suggested_actions,
                "metrics": &merged_metrics,
                "continued": true,
                "cancelled": state.user_cancelled,
                "partialSaved": state.user_cancelled,
            }),
        );

        Ok(json!({
            "session": updated_session,
            "latestTurn": updated_turn,
            "promptTrace": state.final_trace,
            "metrics": merged_metrics,
            "streamWarning": state.continue_warning,
            "continued": true,
            "cancelled": state.user_cancelled,
            "partialSaved": state.user_cancelled,
        }))
    }

    /// Commit a deferred turn after the frontend isolated `elaina-sandbox` SPreset runtime
    /// finishes executing `toolCallFormatter` + `OutputPreprocessing.script`.
    pub fn finalize_pending_turn(
        self: &Arc<Self>,
        pending_token: &str,
        processed_text: String,
        storage_mutations: &BTreeMap<String, Option<String>>,
        config: &RuntimeConfig,
        repo: &Arc<dyn MemoryRepo>,
        event_bus: &EventBus,
    ) -> Result<Value> {
        let pending = self
            .pending_finalizations
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(pending_token)
            .ok_or_else(|| {
                AppError::NotFound(format!(
                    "Pending theater turn finalization '{pending_token}' not found or already finalized"
                ))
            })?;
        match pending {
            PendingTurnFinalization::Send(state) => {
                if !storage_mutations.is_empty() {
                    let _ = self.apply_preset_storage_mutations(&state.preset_id, storage_mutations);
                }
                let final_text = if processed_text.trim().is_empty() {
                    if !state.fallback_tool_calls.is_empty() {
                        fallback_extract_tool_call_text(&state.fallback_tool_calls)
                    } else if !state.raw_fallback_text.trim().is_empty() {
                        state.raw_fallback_text.clone()
                    } else {
                        processed_text
                    }
                } else {
                    processed_text
                };
                self.commit_send_turn_output(*state, final_text, config, repo, event_bus)
            }
            PendingTurnFinalization::Continue(state) => {
                if !storage_mutations.is_empty() {
                    let _ = self.apply_preset_storage_mutations(&state.preset_id, storage_mutations);
                }
                let final_text = if processed_text.trim().is_empty() {
                    if !state.fallback_tool_calls.is_empty() {
                        fallback_extract_tool_call_text(&state.fallback_tool_calls)
                    } else if !state.raw_fallback_text.trim().is_empty() {
                        state.raw_fallback_text.clone()
                    } else {
                        processed_text
                    }
                } else {
                    processed_text
                };
                self.commit_continue_node_output(*state, final_text, config, event_bus)
            }
        }
    }

}
