//! Theater turn execution engine: prompt preview, prepare, stream send, regenerate, continue, and finalize.

use super::*;

pub(super) fn resolve_session_route_for_fingerprint<'a>(
    session: &'a TheaterSession,
    config: &'a RuntimeConfig,
) -> (&'a str, &'a str) {
    let (default_provider, default_model) = resolve_theater_default_route(config);
    let provider = session
        .provider_override
        .as_deref()
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .unwrap_or(default_provider);
    let model = session
        .model_override
        .as_deref()
        .map(str::trim)
        .filter(|m| !m.is_empty())
        .unwrap_or(default_model);
    (provider, model)
}

pub(super) fn compute_prepared_turn_context_fingerprint(
    card: &CharacterCard,
    preset: &TheaterPreset,
    worldbooks: &[Worldbook],
    provider: &str,
    model: &str,
    user_text: &str,
) -> String {
    let mut wb_entries: Vec<(&str, &str)> = worldbooks
        .iter()
        .map(|wb| (wb.id.as_str(), wb.updated_at.as_str()))
        .collect();
    wb_entries.sort_unstable();
    let card_hash = hash_json_streaming(card);
    let preset_hash = hash_json_streaming(preset);
    let payload = (
        card.id.as_str(),
        card_hash,
        preset.id.as_str(),
        preset.updated_at.as_str(),
        preset_hash,
        wb_entries,
        provider.trim(),
        model.trim(),
        user_text.trim(),
    );
    format!("{:016x}", hash_json_streaming(&payload))
}

#[allow(clippy::too_many_arguments)]
pub(super) fn compute_prepared_turn_context_fingerprint_for_session(
    session: &TheaterSession,
    leaf_id: Option<&str>,
    persona_name: &str,
    card: &CharacterCard,
    preset: &TheaterPreset,
    worldbooks: &[Worldbook],
    provider: &str,
    model: &str,
    user_text: &str,
) -> String {
    let base = compute_prepared_turn_context_fingerprint(
        card, preset, worldbooks, provider, model, user_text,
    );
    let has_visibility_or_consciousness_state = session.persona_analyzer_enabled
        || session
            .universal_status_config
            .as_ref()
            .is_some_and(|cfg| cfg.enabled)
        || !session.branch_persona_dossiers.is_empty()
        || !session.branch_universal_states.is_empty();
    if !has_visibility_or_consciousness_state {
        return base;
    }
    let branch_univ_state = session
        .universal_status_config
        .as_ref()
        .filter(|cfg| cfg.enabled)
        .map(|_| session.resolve_branch_universal_state(leaf_id));
    let active_stat_data = {
        let turns = session.turns_for_node_path(leaf_id);
        resolve_branch_stat_data(&turns, card)
    };
    let scope = resolve_effective_scene_visibility_scope(
        session,
        branch_univ_state.as_ref(),
        active_stat_data.as_ref(),
        Some(persona_name),
    );
    let persona_state = if session.persona_analyzer_enabled {
        Some(session.resolve_branch_persona_state(leaf_id))
    } else {
        None
    };
    let vis_payload = (
        leaf_id.unwrap_or(""),
        persona_name.trim(),
        scope.restricted,
        scope.presence_known,
        &scope.present_actor_keys,
        &scope.present_actor_names,
        session.persona_analyzer_enabled,
        session
            .persona_analyzer_config
            .as_ref()
            .map(hash_json_streaming),
        persona_state.as_ref().map(hash_json_streaming),
        session
            .universal_status_config
            .as_ref()
            .map(hash_json_streaming),
        branch_univ_state.as_ref().map(hash_json_streaming),
        session.memory_table_enabled,
        session.compaction.history_rag_enabled,
    );
    format!("{base}:{:016x}", hash_json_streaming(&vis_payload))
}

#[allow(clippy::too_many_arguments)]
pub(super) fn compute_prepared_turn_context_fingerprint_for_session_with_world(
    session: &TheaterSession,
    leaf_id: Option<&str>,
    persona_name: &str,
    card: &CharacterCard,
    preset: &TheaterPreset,
    worldbooks: &[Worldbook],
    provider: &str,
    model: &str,
    user_text: &str,
    curated_rules: &[WorldCuratedRule],
    suppression_keys: &[String],
) -> String {
    let base = compute_prepared_turn_context_fingerprint_for_session(
        session,
        leaf_id,
        persona_name,
        card,
        preset,
        worldbooks,
        provider,
        model,
        user_text,
    );
    if !session.world_inference_enabled {
        return base;
    }
    let branch_univ_state = session
        .universal_status_config
        .as_ref()
        .filter(|cfg| cfg.enabled)
        .map(|_| session.resolve_branch_universal_state(leaf_id));
    let active_stat_data = {
        let turns = session.turns_for_node_path(leaf_id);
        resolve_branch_stat_data(&turns, card)
    };
    let clock = crate::domain::stage::extract_structured_story_clock(
        active_stat_data.as_ref(),
        branch_univ_state.as_ref().and_then(|s| {
            let t = s.scene.time_label.trim();
            (!t.is_empty()).then_some(t)
        }),
    );
    let world_payload = (
        session.world_inference_enabled,
        leaf_id.unwrap_or(""),
        hash_json_streaming(&curated_rules),
        suppression_keys,
        clock,
        session.mind_journal.as_ref().map(|j| j.revision),
        branch_univ_state.as_ref().map(hash_json_streaming),
    );
    format!("{base}:w{:016x}", hash_json_streaming(&world_payload))
}

fn adopted_world_dedup_key_from_assembled(
    assembled: &crate::service::performance::AssembledPrompt,
) -> Option<String> {
    if assembled
        .trace
        .world_inference_trace
        .as_ref()
        .is_some_and(|d| d.adopted)
    {
        assembled
            .world_inference_candidate
            .as_ref()
            .map(|c| c.dedup_key.clone())
    } else {
        None
    }
}

/// Apply ONLY the delta between `baseline` and `mutated` onto `target` so concurrent mutations
/// written to `target` between Prepare and Send (e.g. Bridge `global_vars` updates) are preserved.
pub(super) fn merge_var_delta(
    target: &mut BTreeMap<String, String>,
    baseline: &BTreeMap<String, String>,
    mutated: &BTreeMap<String, String>,
) {
    for (k, v) in mutated {
        if baseline.get(k) != Some(v) {
            target.insert(k.clone(), v.clone());
        }
    }
    for k in baseline.keys() {
        if !mutated.contains_key(k) {
            target.remove(k);
        }
    }
}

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
            card_vars,
            mut global_vars,
            inject_typography_guide,
            context_turns,
            guest_character_bios,
            card_world_rules,
        ) = {
            let mut catalog = self.lock_catalog();
            let mut session_clone = catalog
                .sessions
                .get_cloned(session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            session_clone.ensure_story_tree();
            let context_turns =
                session_clone.turns_for_node_path(session_clone.active_leaf_id.as_deref());
            let card = catalog
                .cards
                .get_cloned(&session_clone.card_id)
                .ok_or_else(|| AppError::NotFound("Theater card missing".into()))?;
            let base_preset = resolve_effective_preset(&catalog, &session_clone, &card);
            let (default_prov, default_mod) = resolve_theater_default_route(config);
            let eff_prov = session_clone
                .provider_override
                .as_deref()
                .filter(|p| !p.trim().is_empty())
                .unwrap_or(default_prov);
            let eff_mod = session_clone
                .model_override
                .as_deref()
                .filter(|m| !m.trim().is_empty())
                .unwrap_or(default_mod);
            let preset = resolve_model_profile(&catalog, eff_prov, eff_mod)
                .map(|prof| apply_model_profile_to_preset(&base_preset, &prof))
                .unwrap_or(base_preset);
            let persona = resolve_effective_persona(&catalog, Some(&session_clone));
            let active_wbs = collect_active_worldbooks(&catalog, &session_clone, Some(&card));
            let guest_bios = collect_guest_character_bios(&mut catalog, &session_clone);
            let card_vars = catalog.card_vars.get(&card.id).cloned();
            let card_world_rules = catalog
                .card_world_inference_rules
                .get(&card.id)
                .cloned()
                .unwrap_or_default();
            (
                session_clone,
                card,
                preset,
                persona,
                active_wbs,
                catalog.regex_scripts.clone(),
                card_vars,
                catalog.global_vars.clone(),
                catalog.inject_typography_guide,
                context_turns,
                guest_bios,
                card_world_rules,
            )
        };

        let mut local_vars = session.resolve_branch_variables(session.active_leaf_id.as_deref());
        let branch_memory_tables =
            session.resolve_branch_memory_tables(session.active_leaf_id.as_deref());
        let mut lorebook_state =
            session.resolve_branch_lorebook_state(session.active_leaf_id.as_deref());
        let world_suppression_keys = if session.world_inference_enabled {
            self.world_suppression_keys_for_session(&session.id)
        } else {
            Vec::new()
        };
        let local_gallery_files = if card_has_native_image_rules(&card) {
            Vec::new()
        } else {
            self.scan_card_local_gallery_filenames(&card.id, 24)
        };
        let assembled = build_turn_assembly_with_world_context(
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
            None,
            inject_typography_guide,
            &local_gallery_files,
            TurnAssemblyExtras {
                current_user_attachments: &[],
                extra_d0_injections: &[],
                guest_character_bios: &guest_character_bios,
                card_vars: card_vars.as_ref(),
                attachment_manager: Some(self.as_ref()),
            },
            session.active_leaf_id.as_deref(),
            &card_world_rules,
            &world_suppression_keys,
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
        self.prepare_turn_request_with_extras(
            session_id,
            mode,
            user_text,
            explicit_parent,
            node_id,
            guided_instruction,
            None,
            None,
            config,
            local_e5,
            repo,
        )
        .await
    }

    /// Prepare a turn's raw API request payload with optional multimodal image attachments
    /// (`data:image/...` URLs or existing relative attachment paths) and ephemeral `@D0` injections
    /// (e.g. TRPG `/roll` outcomes). When SPreset JS preprocessing is active, multimodal image
    /// blocks are stripped to plain `String` text in the returned `request.messages` while intact
    /// multimodal messages stay cached in `CachedPreparedTurn` for safe re-attachment on send.
    #[allow(clippy::too_many_arguments)]
    pub async fn prepare_turn_request_with_extras(
        self: &Arc<Self>,
        session_id: &str,
        mode: &str,
        user_text: &str,
        explicit_parent: Option<Option<&str>>,
        node_id: Option<&str>,
        guided_instruction: Option<&str>,
        attachments: Option<Vec<String>>,
        extra_d0_injections: Option<Vec<String>>,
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
            card_vars,
            mut global_vars,
            inject_typography_guide,
            effective_parent_id,
            context_turns,
            effective_user_text,
            existing_prose,
            continue_target_node,
            regen_node_attachments,
            guest_character_bios,
            card_world_rules,
        ) = {
            let mut catalog = self.lock_catalog();
            let mut session_clone = catalog
                .sessions
                .get_cloned(session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            session_clone.ensure_story_tree();
            let (parent_id, effective_text, continue_target, regen_attachments) = match mode {
                "regenerate" => {
                    let nid = node_id
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .or(session_clone.active_leaf_id.as_deref())
                        .unwrap_or("");
                    let target = session_clone
                        .story_nodes
                        .iter()
                        .find(|n| n.id == nid)
                        .cloned();
                    if let Some(node) = target {
                        let prompt = node
                            .user_input
                            .as_deref()
                            .map(str::trim)
                            .unwrap_or("")
                            .to_string();
                        (
                            node.parent_id,
                            prompt,
                            None,
                            node.user_attachments,
                        )
                    } else {
                        (
                            session_clone.active_leaf_id.clone(),
                            user_text.trim().to_string(),
                            None,
                            Vec::new(),
                        )
                    }
                }
                "continue" => {
                    let nid = node_id
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .or(session_clone.active_leaf_id.as_deref())
                        .unwrap_or("");
                    let target = session_clone
                        .story_nodes
                        .iter()
                        .find(|n| n.id == nid)
                        .cloned();
                    if let Some(node) = target {
                        let anchor = node
                            .user_input
                            .as_deref()
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(ToOwned::to_owned)
                            .unwrap_or_default();
                        let pid = node.parent_id.clone();
                        (pid, anchor, Some(node), Vec::new())
                    } else {
                        (
                            session_clone.active_leaf_id.clone(),
                            user_text.trim().to_string(),
                            None,
                            Vec::new(),
                        )
                    }
                }
                _ => {
                    let pid = match explicit_parent {
                        Some(p) => p.map(ToOwned::to_owned),
                        None => session_clone.active_leaf_id.clone(),
                    };
                    (pid, user_text.trim().to_string(), None, Vec::new())
                }
            };
            let context_turns = session_clone.turns_for_node_path(parent_id.as_deref());
            let card = catalog
                .cards
                .get_cloned(&session_clone.card_id)
                .ok_or_else(|| AppError::NotFound("Theater card missing".into()))?;
            let base_preset = resolve_effective_preset(&catalog, &session_clone, &card);
            let (default_prov, default_mod) = resolve_theater_default_route(config);
            let eff_prov = session_clone
                .provider_override
                .as_deref()
                .filter(|p| !p.trim().is_empty())
                .unwrap_or(default_prov);
            let eff_mod = session_clone
                .model_override
                .as_deref()
                .filter(|m| !m.trim().is_empty())
                .unwrap_or(default_mod);
            let preset = resolve_model_profile(&catalog, eff_prov, eff_mod)
                .map(|prof| apply_model_profile_to_preset(&base_preset, &prof))
                .unwrap_or(base_preset);
            let preset_caps = preset.effective_capabilities();
            let existing_prose = continue_target
                .as_ref()
                .map(|node| extract_continue_existing_prose(node, preset_caps.prefer_raw_history))
                .unwrap_or_default();
            let final_effective_text = if mode == "continue" && effective_text.is_empty() {
                if preset_caps.inject_stage_protocol {
                    "（请顺着当前开场剧情继续往下推进）".to_string()
                } else {
                    String::new()
                }
            } else {
                effective_text
            };
            let persona = resolve_effective_persona(&catalog, Some(&session_clone));
            let active_wbs = collect_active_worldbooks(&catalog, &session_clone, Some(&card));
            let guest_bios = collect_guest_character_bios(&mut catalog, &session_clone);
            let card_vars = catalog.card_vars.get(&card.id).cloned();
            let card_world_rules = catalog
                .card_world_inference_rules
                .get(&card.id)
                .cloned()
                .unwrap_or_default();
            (
                session_clone,
                card,
                preset,
                persona,
                active_wbs,
                catalog.regex_scripts.clone(),
                card_vars,
                catalog.global_vars.clone(),
                catalog.inject_typography_guide,
                parent_id,
                context_turns,
                final_effective_text,
                existing_prose,
                continue_target,
                regen_attachments,
                guest_bios,
                card_world_rules,
            )
        };

        let state_seed_node_id = if mode == "continue" {
            continue_target_node
                .as_ref()
                .map(|n| n.id.as_str())
                .or(effective_parent_id.as_deref())
        } else {
            effective_parent_id.as_deref()
        };
        let mut local_vars = session.resolve_branch_variables(state_seed_node_id);
        let initial_local_vars = local_vars.clone();
        let initial_global_vars = global_vars.clone();
        let branch_memory_tables = session.resolve_branch_memory_tables(state_seed_node_id);
        let mut lorebook_state = session.resolve_branch_lorebook_state(state_seed_node_id);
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
        let raw_current_attachments: Vec<String> = match attachments {
            Some(list) if !list.is_empty() => list,
            _ if mode == "regenerate" => regen_node_attachments,
            _ => Vec::new(),
        };
        let current_attachment_data_urls: Vec<String> = if mode == "continue" {
            Vec::new()
        } else {
            raw_current_attachments
                .iter()
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .take(4)
                .filter_map(|item| {
                    if item.starts_with("data:") {
                        Some(item.to_string())
                    } else {
                        self.load_attachment_data_url(item)
                    }
                })
                .collect()
        };
        let normalized_extra_d0: Vec<String> = extra_d0_injections
            .unwrap_or_default()
            .into_iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();

        let world_suppression_keys = if session.world_inference_enabled {
            self.world_suppression_keys_for_session(&session.id)
        } else {
            Vec::new()
        };
        let assemble_started = std::time::Instant::now();
        let assembled = build_turn_assembly_with_world_context(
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
            TurnAssemblyExtras {
                current_user_attachments: &current_attachment_data_urls,
                extra_d0_injections: &normalized_extra_d0,
                guest_character_bios: &guest_character_bios,
                card_vars: card_vars.as_ref(),
                attachment_manager: Some(self.as_ref()),
            },
            state_seed_node_id,
            &card_world_rules,
            &world_suppression_keys,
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
        let prompt_assemble_ms = assemble_started.elapsed().as_millis() as u64;

        // Build outgoing `request.messages` without mutating `assembled` so `CachedPreparedTurn`
        // keeps intact multimodal `image_url` blocks and never causes `continue_node_with_override`
        // to double-append `existing_prose`.
        let mut outgoing_messages = if use_continue_prefill {
            build_assistant_prefill_continue_messages(
                &assembled,
                &existing_prose,
                &preset.continue_postfix,
            )
        } else {
            assembled.messages.clone()
        };
        // CRITICAL SPreset / TavernHelper safety guard: flatten multimodal content arrays down to
        // plain `String` text before sending `request.messages` to SPreset JS OR session-level
        // `tavern_helper_scripts` (`has_session_scripts`), so scripts calling
        // `msg.content.replace(...)` NEVER crash; images are re-attached before LLM dispatch.
        let has_session_scripts = preset
            .tavern_helper_scripts
            .iter()
            .chain(card.tavern_helper_scripts.iter())
            .any(|s| s.enabled && !s.content.trim().is_empty());
        if preset.spreset_enabled || has_session_scripts {
            crate::service::performance::prompt_assembler::strip_multimodal_images_for_spreset(
                &mut outgoing_messages,
            );
        }

        let clients = build_clients(config);
        let (default_prov, default_mod) = resolve_theater_default_route(config);
        let effective_provider = session
            .provider_override
            .as_deref()
            .filter(|p| !p.trim().is_empty() && clients.contains_key(*p))
            .unwrap_or(default_prov)
            .to_string();
        let effective_model = session
            .model_override
            .as_deref()
            .filter(|m| !m.trim().is_empty())
            .unwrap_or(default_mod)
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
        });
        if let Some(mt) = preset.sampling.max_tokens {
            request["max_tokens"] = json!(mt);
        }
        if let Some(temp) = preset.sampling.temperature {
            request["temperature"] = json!(temp);
        }
        if let Some(top_p) = preset.sampling.top_p {
            request["top_p"] = json!(top_p);
        }
        if let Some(top_k) = preset.sampling.top_k.filter(|k| *k > 0) {
            request["top_k"] = json!(top_k);
        }
        if let Some(fp) = preset.sampling.frequency_penalty {
            request["frequency_penalty"] = json!(fp);
        }
        if let Some(pp) = preset.sampling.presence_penalty {
            request["presence_penalty"] = json!(pp);
        }
        if !preset.sampling.stop.is_empty() {
            request["stop"] = json!(preset.sampling.stop);
        }
        if let Some(rp) = preset
            .sampling
            .repetition_penalty
            .filter(|v| v.is_finite() && *v > 0.0)
        {
            request["repetition_penalty"] = json!(rp);
        }
        if let Some(mp) = preset
            .sampling
            .min_p
            .filter(|v| v.is_finite() && *v > 0.0 && *v <= 1.0)
        {
            request["min_p"] = json!(mp);
        }
        if let Some(ref effort) = preset.sampling.reasoning_effort {
            let trimmed = effort.trim();
            if !trimmed.is_empty()
                && !trimmed.eq_ignore_ascii_case("auto")
                && !trimmed.eq_ignore_ascii_case("default")
            {
                request["reasoning_effort"] = json!(trimmed.to_ascii_lowercase());
            }
        }

        // Build real SillyTavern-compatible chat / chatMetadata / chatCompletionSettings / variables
        // context for `prepare_turn` consumers. When the active preset has no request-side SPreset
        // hooks enabled, skip cloning backend-only `extra.catgod_oracle` blobs (up to ~8.5 MiB on
        // long sessions) and `st_lorebook_entries` while keeping lightweight `st_chat` turns,
        // non-oracle `extra`, and `__pending_user__` intact for contract callers.
        let active_stat_data =
            resolve_branch_stat_data_with_macros(&context_turns, &card, &persona.name);
        let spreset_request_active = preset.spreset_enabled
            && preset.spreset.as_ref().is_some_and(|sp| {
                (sp.final_request_processing.enabled
                    && !sp.final_request_processing.script.trim().is_empty())
                    || sp.chat_squash.enabled
                    || sp.forced_post_processing.enabled
                    || sp.tool_bindings.values().any(|t| t.enabled)
            });
        let build_st_chat_extra = |extra: &serde_json::Map<String, Value>| -> Value {
            if extra.is_empty() {
                return Value::Object(serde_json::Map::new());
            }
            if spreset_request_active || !extra.contains_key("catgod_oracle") {
                return Value::Object(extra.clone());
            }
            let mut filtered = serde_json::Map::with_capacity(extra.len().saturating_sub(1));
            for (k, v) in extra {
                if k != "catgod_oracle" {
                    filtered.insert(k.clone(), v.clone());
                }
            }
            Value::Object(filtered)
        };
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
                let turn_stat = match t.stat_data.as_ref() {
                    Some(raw_stat) => {
                        let mut expanded = raw_stat.clone();
                        expand_stat_data_macros(&mut expanded, &card.name, &persona.name);
                        expanded
                    }
                    None => json!({}),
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
                        { "stat_data": turn_stat }
                    ],
                    "extra": build_st_chat_extra(&t.extra),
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
                        "extra": build_st_chat_extra(&target_node.extra),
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
                    build_st_chat_extra(&target_node.extra)
                } else {
                    build_st_chat_extra(&target_node.stage_turn.extra)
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
                    "extra": stage_extra,
                }));
            }
        } else if !effective_user_text.is_empty() || !current_attachment_data_urls.is_empty() {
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
                    "injection_position": match p.injection_position {
                        crate::domain::stage::InjectionPosition::Relative => 0,
                        crate::domain::stage::InjectionPosition::InChat => 1,
                    },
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
        let st_lorebook_entries: Vec<Value> = if spreset_request_active {
            let mut lorebook_entries: Vec<Value> = Vec::new();
            for entry in &card.lorebook {
                lorebook_entries.push(json!({
                    "book": card.name,
                    "name": entry.name,
                    "content": entry.content,
                }));
            }
            for wb in &worldbooks {
                for entry in &wb.entries {
                    lorebook_entries.push(json!({
                        "book": wb.name,
                        "name": entry.name,
                        "content": entry.content,
                    }));
                }
            }
            lorebook_entries
        } else {
            Vec::new()
        };

        let mut effective_chat_metadata = session.resolve_branch_chat_metadata(state_seed_node_id);
        let stale_catgod_d0_ledger = if has_stale_empty_d0_catgod_ledger(&effective_chat_metadata) {
            let mut active_entries = card.lorebook.clone();
            for wb in &worldbooks {
                active_entries.extend(wb.entries.iter().cloned());
            }
            has_stale_empty_d0_catgod_ledger_for_hits(
                &effective_chat_metadata,
                &assembled.trace.lorebook_hits,
                &active_entries,
            )
        } else {
            false
        };
        if stale_catgod_d0_ledger {
            clear_catgod_oracle_ledger_from_metadata(&mut effective_chat_metadata);
            for item in &mut st_chat {
                if let Some(extra_obj) = item.get_mut("extra").and_then(Value::as_object_mut) {
                    strip_catgod_oracle_extra_from_map(extra_obj);
                }
            }
            let mut catalog = self.lock_catalog();
            if let Some((true, ())) = catalog
                .sessions
                .mutate_if_changed(&session.id, |target| {
                    let changed = invalidate_session_catgod_oracle_ledger(target);
                    (changed, ())
                })
            {
                let _ = self.save_single_session(&mut catalog, &session.id);
            }
        }

        let (fp_provider, fp_model) = resolve_session_route_for_fingerprint(&session, config);
        let context_fingerprint = compute_prepared_turn_context_fingerprint_for_session_with_world(
            &session,
            state_seed_node_id,
            &persona.name,
            &card,
            &preset,
            &worldbooks,
            fp_provider,
            fp_model,
            &effective_user_text,
            &card_world_rules,
            &world_suppression_keys,
        );
        let world_info_loaded = build_worldinfo_entries_loaded_payload(
            &card,
            &worldbooks,
            &session,
            &assembled.rendered_lorebook_hits,
        );

        let prepare_token = self.store_prepared_turn(CachedPreparedTurn {
            session_id: session.id.clone(),
            mode: gen_type.to_string(),
            parent_id: state_seed_node_id.map(ToOwned::to_owned),
            context_fingerprint,
            assembled: assembled.clone(),
            prompt_assemble_ms,
            initial_local_vars,
            local_vars: local_vars.clone(),
            initial_global_vars,
            global_vars: global_vars.clone(),
            lorebook_state,
            created_at: std::time::Instant::now(),
        });

        Ok(json!({
            "prepareToken": prepare_token,
            "promptAssembleMs": prompt_assemble_ms,
            "presetId": preset.id,
            "presetName": preset.name,
            "spresetEnabled": preset.spreset_enabled,
            "spreset": preset.spreset,
            "storage": storage,
            "request": request,
            "trace": assembled.trace,
            "worldInfoLoaded": world_info_loaded,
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
                "cardVars": card_vars.unwrap_or_default(),
                "globalVars": global_vars,
                "statData": active_stat_data.unwrap_or_else(|| json!({})),
                "lorebookEntries": st_lorebook_entries,
            },
        }))
    }

    pub fn rewind_to_turn(&self, session_id: &str, keep_turns: usize) -> Result<TheaterSession> {
        let mut catalog = self.lock_catalog();
        let updated = catalog
            .sessions
            .try_mutate(session_id, |session| -> Result<TheaterSession> {
                session.ensure_story_tree();
                if keep_turns > session.turns.len() {
                    return Err(AppError::Parse("Rewind index exceeds turn count".into()));
                }
                session.turns.truncate(keep_turns);
                let kept_leaf = session
                    .turns
                    .iter()
                    .rev()
                    .find(|t| t.role == "stage")
                    .map(|t| t.id.clone());

                // Prune all discarded `story_nodes` beyond `kept_leaf` (or ALL nodes when `kept_leaf` is
                // `None`, e.g. `keep_turns == 0`) so `ensure_story_tree()` never resurrects old nodes.
                let mut to_remove = std::collections::HashSet::new();
                if let Some(ref leaf_id) = kept_leaf {
                    for n in &session.story_nodes {
                        if n.parent_id.as_deref() == Some(leaf_id.as_str()) {
                            to_remove.insert(n.id.clone());
                        }
                    }
                    loop {
                        let mut added = false;
                        for n in &session.story_nodes {
                            if !to_remove.contains(&n.id) {
                                if let Some(ref pid) = n.parent_id {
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
                } else {
                    for n in &session.story_nodes {
                        to_remove.insert(n.id.clone());
                    }
                }

                let had_node_chat_metadata =
                    session.story_nodes.iter().any(|n| n.chat_metadata.is_some());
                if !to_remove.is_empty() {
                    session.story_nodes.retain(|n| !to_remove.contains(&n.id));
                    session.hidden_turn_ids.retain(|tid| {
                        let base = tid.strip_prefix("user_").unwrap_or(tid.as_str());
                        !to_remove.contains(base)
                    });
                    session
                        .branch_summaries
                        .retain(|k, _| !to_remove.contains(k));
                    session
                        .branch_persona_dossiers
                        .retain(|k, _| !to_remove.contains(k));
                    session
                        .branch_universal_states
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
                    session.chronicles.retain_mut(|c| {
                        if c.covered_node_ids.is_empty() {
                            return kept_leaf.is_some();
                        }
                        c.covered_node_ids.retain(|id| !to_remove.contains(id));
                        !c.covered_node_ids.is_empty()
                    });
                }

                session.active_leaf_id = kept_leaf.clone();
                if kept_leaf.is_none() {
                    session.story_summary.clear();
                    session.variables.clear();
                    session.chat_metadata.clear();
                    session.current_background_path = None;
                    session.memory_tables = if session.memory_table_enabled {
                        default_theater_memory_tables()
                    } else {
                        Vec::new()
                    };
                } else if had_node_chat_metadata {
                    // Snapshot-backed session: `rebuild_active_turns()` restores `kept_leaf`'s exact
                    // branch snapshot; if all remaining nodes predate snapshots, clear cleanly so
                    // discarded future-branch metadata never leaks back.
                    if !session.story_nodes.iter().any(|n| n.chat_metadata.is_some()) {
                        session.chat_metadata.clear();
                    }
                } else {
                    invalidate_chat_metadata_catgod_oracle(&mut session.chat_metadata);
                    if !to_remove.is_empty() {
                        if let Some(ref leaf_id) = kept_leaf {
                            if let Some(leaf_node) =
                                session.story_nodes.iter_mut().find(|n| n.id == *leaf_id)
                            {
                                strip_catgod_oracle_extra_from_map(&mut leaf_node.extra);
                                strip_catgod_oracle_extra_from_map(&mut leaf_node.stage_turn.extra);
                            }
                        }
                    }
                }
                session.rebuild_active_turns();
                session.updated_at = Utc::now().to_rfc3339();
                Ok(session.clone())
            })?
            .ok_or_else(|| {
                AppError::NotFound(format!("Theater session '{session_id}' not found"))
            })?;
        self.save_single_session(&mut catalog, session_id)?;
        drop(catalog);
        self.clear_world_suppression_keys(session_id);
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
        let (card_name_and_alts, edit_regex_scripts) = {
            let sess_snapshot = catalog.sessions.get_cloned(session_id);
            sess_snapshot
                .and_then(|s| {
                    let card = catalog.cards.get_cloned(&s.card_id)?;
                    let preset = resolve_effective_preset(&catalog, &s, &card);
                    let mut scripts = Vec::new();
                    scripts.extend(
                        catalog
                            .regex_scripts
                            .iter()
                            .filter(|r| r.enabled && r.run_on_edit)
                            .cloned(),
                    );
                    scripts.extend(
                        preset
                            .regex_scripts
                            .iter()
                            .filter(|r| r.enabled && r.run_on_edit)
                            .cloned(),
                    );
                    scripts.extend(
                        card.regex_scripts
                            .iter()
                            .filter(|r| r.enabled && r.run_on_edit)
                            .cloned(),
                    );
                    Some((
                        Some((
                            card.name.clone(),
                            card.alternate_greetings.iter().any(|g| !g.trim().is_empty()),
                        )),
                        scripts,
                    ))
                })
                .unwrap_or((None, Vec::new()))
        };
        let updated = catalog
            .sessions
            .try_mutate(session_id, |session| -> Result<TheaterSession> {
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
                node.content_revision = node.content_revision.saturating_add(1);

                if let Some(next_user) = user_input {
                    let trimmed = next_user.trim().to_string();
                    let processed = if !trimmed.is_empty() && !edit_regex_scripts.is_empty() {
                        crate::service::performance::apply_regex_scripts(
                            &trimmed,
                            &edit_regex_scripts,
                            crate::domain::stage::RegexPlacement::UserInput,
                            false,
                        )
                        .output
                    } else {
                        trimmed
                    };
                    node.user_input = if processed.trim().is_empty() {
                        None
                    } else {
                        Some(processed)
                    };
                }

                if let Some(next_display) = display_text {
                    let trimmed = next_display.trim().to_string();
                    let processed = if !trimmed.is_empty() && !edit_regex_scripts.is_empty() {
                        crate::service::performance::apply_regex_scripts(
                            &trimmed,
                            &edit_regex_scripts,
                            crate::domain::stage::RegexPlacement::AiOutput,
                            false,
                        )
                        .output
                    } else {
                        trimmed
                    };
                    if !processed.trim().is_empty() {
                        let raw_snapshot = processed.clone();
                        let cleaned_display = strip_mvu_tags_for_display_and_history(&processed);
                        let final_display = if cleaned_display.is_empty() {
                            processed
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

                // Editing any node invalidates session-global SPreset CatGod ledger state and
                // `extra.catgod_oracle` snapshots on the edited node and its descendants so
                // incremental deltas rebuild accurately against the edited text.
                invalidate_chat_metadata_catgod_oracle(&mut session.chat_metadata);
                strip_catgod_oracle_from_subtree(session, node_id);

                session.rebuild_active_turns();
                session.updated_at = Utc::now().to_rfc3339();
                Ok(session.clone())
            })?
            .ok_or_else(|| {
                AppError::NotFound(format!("Theater session '{session_id}' not found"))
            })?;
        self.save_single_session(&mut catalog, session_id)?;
        drop(catalog);
        self.clear_world_suppression_keys(session_id);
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
        let cloned = catalog
            .sessions
            .try_mutate(session_id, |target| -> Result<TheaterSession> {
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
                    .ok_or_else(|| {
                        AppError::NotFound(format!("Story node '{target_node_id}' not found"))
                    })?;

                let prev_node_stat_data = node
                    .stage_turn
                    .stat_data
                    .clone()
                    .or_else(|| node.stat_data.clone());
                let next_val = if merge {
                    let mut base = prev_node_stat_data
                        .clone()
                        .unwrap_or_else(|| Value::Object(serde_json::Map::new()));
                    deep_merge_json(&mut base, stat_data);
                    base
                } else {
                    stat_data
                };
                node.stat_data = Some(next_val.clone());
                node.stage_turn.stat_data = Some(next_val);
                node.content_revision = node.content_revision.saturating_add(1);
                let _ = super::universal_state::evaluate_offstage_agendas_on_turn_commit_with_prev_stat_data(
                    target,
                    &target_node_id,
                    prev_node_stat_data.as_ref(),
                );
                target.rebuild_active_turns();
                target.updated_at = Utc::now().to_rfc3339();
                Ok(target.clone())
            })?
            .ok_or_else(|| {
                AppError::NotFound(format!("Theater session '{session_id}' not found"))
            })?;
        drop(catalog);
        self.mark_session_dirty(session_id);
        Ok(cloned)
    }

    pub fn select_node(
        &self,
        session_id: &str,
        node_id: &str,
        follow_latest_descendant: bool,
    ) -> Result<TheaterSession> {
        let mut catalog = self.lock_catalog();
        let updated = catalog
            .sessions
            .try_mutate(session_id, |session| -> Result<TheaterSession> {
                session.ensure_story_tree();

                if !session.story_nodes.iter().any(|n| n.id == node_id) {
                    return Err(AppError::NotFound(format!("Story node '{node_id}' not found")));
                }

                let target_leaf = if follow_latest_descendant {
                    session.latest_descendant_of(node_id)
                } else {
                    node_id.to_string()
                };
                let has_node_chat_metadata =
                    session.story_nodes.iter().any(|n| n.chat_metadata.is_some());
                if !has_node_chat_metadata
                    && session.active_leaf_id.as_deref() != Some(target_leaf.as_str())
                {
                    // Legacy session without per-node snapshots: invalidate session-global `catgod_oracle`
                    // metadata so another branch's ledger never leaks into the selected branch.
                    invalidate_chat_metadata_catgod_oracle(&mut session.chat_metadata);
                }
                session.active_leaf_id = Some(target_leaf);

                session.rebuild_active_turns();
                session.updated_at = Utc::now().to_rfc3339();
                Ok(session.clone())
            })?
            .ok_or_else(|| {
                AppError::NotFound(format!("Theater session '{session_id}' not found"))
            })?;
        self.save_single_session(&mut catalog, session_id)?;
        drop(catalog);
        self.clear_world_suppression_keys(session_id);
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
        let updated = catalog
            .sessions
            .try_mutate(session_id, |session| -> Result<TheaterSession> {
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

                let mut stitched_children: Vec<String> = Vec::new();
                if mode.eq_ignore_ascii_case("single") {
                    // Stitch direct children onto `target_parent` so subsequent chapters stay intact.
                    for n in &mut session.story_nodes {
                        if n.parent_id.as_deref() == Some(node_id) {
                            n.parent_id = target_parent.clone();
                            stitched_children.push(n.id.clone());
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

                let had_node_chat_metadata =
                    session.story_nodes.iter().any(|n| n.chat_metadata.is_some());
                session.story_nodes.retain(|n| !to_remove.contains(&n.id));
                session.hidden_turn_ids.retain(|tid| {
                    let base = tid.strip_prefix("user_").unwrap_or(tid.as_str());
                    !to_remove.contains(base)
                });
                session
                    .branch_summaries
                    .retain(|k, _| !to_remove.contains(k));
                session
                    .branch_persona_dossiers
                    .retain(|k, _| !to_remove.contains(k));
                session
                    .branch_universal_states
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

                // Clean removed node IDs out of chronicle coverage records. Any chronicle (including
                // `grand` tier) that previously covered specific nodes and became empty due to deletion
                // MUST be removed so it never leaks globally to sibling branches.
                session.chronicles.retain_mut(|c| {
                    if c.covered_node_ids.is_empty() {
                        return true;
                    }
                    c.covered_node_ids.retain(|id| !to_remove.contains(id));
                    !c.covered_node_ids.is_empty()
                });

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

                for child_id in &stitched_children {
                    strip_catgod_oracle_from_subtree(session, child_id);
                }
                if had_node_chat_metadata {
                    if !session.story_nodes.iter().any(|n| n.chat_metadata.is_some()) {
                        session.chat_metadata.clear();
                    }
                } else {
                    invalidate_chat_metadata_catgod_oracle(&mut session.chat_metadata);
                }

                session.rebuild_active_turns();
                session.updated_at = Utc::now().to_rfc3339();
                Ok(session.clone())
            })?
            .ok_or_else(|| {
                AppError::NotFound(format!("Theater session '{session_id}' not found"))
            })?;
        self.save_single_session(&mut catalog, session_id)?;
        drop(catalog);
        self.clear_world_suppression_keys(session_id);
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
            session_id, node_id, None, None, config, local_e5, repo, event_bus,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn regenerate_node_with_override(
        self: &Arc<Self>,
        session_id: &str,
        node_id: &str,
        guided_instruction: Option<&str>,
        request_override: Option<TheaterPreparedRequestOverride>,
        config: &RuntimeConfig,
        local_e5: LocalE5Embedder,
        repo: &Arc<dyn MemoryRepo>,
        event_bus: &EventBus,
    ) -> Result<Value> {
        self.flush_catalog_now()?;
        let (target_node, card, root_count, persona) = {
            let mut catalog = self.lock_catalog();
            let mut session_clone = catalog
                .sessions
                .get_cloned(session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            session_clone.ensure_story_tree();
            let node = session_clone
                .story_nodes
                .iter()
                .find(|n| n.id == node_id)
                .cloned()
                .ok_or_else(|| AppError::NotFound(format!("Story node '{node_id}' not found")))?;
            let root_count = session_clone
                .story_nodes
                .iter()
                .filter(|n| n.parent_id.is_none())
                .count();
            let card_id = session_clone.card_id.clone();
            let card = catalog
                .cards
                .get_cloned(&card_id)
                .ok_or_else(|| AppError::NotFound("Theater card missing".into()))?;
            let persona = resolve_effective_persona(&catalog, Some(&session_clone));
            (node, card, root_count, persona)
        };

        // Normal dialogue page with user input (or user attachments) -> generate a new sibling draft under the same parent.
        let has_user_prompt = target_node
            .user_input
            .as_deref()
            .map(str::trim)
            .is_some_and(|s| !s.is_empty());
        if has_user_prompt || !target_node.user_attachments.is_empty() {
            let prompt = target_node
                .user_input
                .as_deref()
                .map(str::trim)
                .unwrap_or("");
            let existing_attachments = (!target_node.user_attachments.is_empty())
                .then(|| target_node.user_attachments.clone());
            return self
                .send_turn_with_override_and_mode(
                    session_id,
                    prompt,
                    Some(target_node.parent_id.as_deref()),
                    guided_instruction,
                    request_override,
                    "regenerate",
                    existing_attachments,
                    None,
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
        let init_stat_data =
            extract_init_stat_data_with_macros(&card.lorebook, &card.name, &persona.name);
        let voice_lang = card
            .voice_binding
            .as_ref()
            .map(|b| b.language.clone())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "ja".into());

        let new_turn_id = new_protocol_id("turn");
        let (stage_turn, updated_session) = {
            let mut catalog = self.lock_catalog();
            let prev_globals = catalog.global_vars.clone();
            let card_vars_snapshot = catalog.card_vars.get(&card.id).cloned();
            let mut init_local_vars = BTreeMap::new();
            let (expanded_greeting, cleaned_greeting, opening_speech) =
                expand_opening_greeting_stateful_with_card_vars(
                    raw_greeting,
                    &card,
                    &persona.name,
                    session_id,
                    init_stat_data.as_ref(),
                    &mut init_local_vars,
                    card_vars_snapshot.as_ref(),
                    &mut catalog.global_vars,
                );
            let global_vars_changed = catalog.global_vars != prev_globals;
            let stage_turn = TheaterTurn {
                id: new_turn_id.clone(),
                role: "stage".into(),
                user_input: None,
                user_attachments: Vec::new(),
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
                cg_prompt: None,
                inline_illustrations: Vec::new(),
                thinking_text: None,
                metrics: None,
                stat_data: init_stat_data.clone(),
                raw_output: Some(expanded_greeting),
                extra: serde_json::Map::new(),
                created_at: now.clone(),
            };
            let target = catalog
                .sessions
                .get_mut(session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            target.ensure_story_tree();
            let mut regen_root_extra = serde_json::Map::new();
            regen_root_extra.insert(
                "elaina_branch_origin".into(),
                serde_json::Value::String("reroll".into()),
            );
            target.story_nodes.push(TheaterStoryNode {
                id: new_turn_id.clone(),
                parent_id: None,
                user_input: None,
                user_attachments: Vec::new(),
                stage_turn: stage_turn.clone(),
                stat_data: init_stat_data,
                memory_tables: None,
                variables: Some(init_local_vars),
                lorebook_state: None,
                chat_metadata: None,
                extra: regen_root_extra,
                content_revision: 0,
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
            if global_vars_changed {
                self.save_session_and_meta(&mut catalog, session_id)?;
            } else {
                self.save_single_session(&mut catalog, session_id)?;
            }
            (stage_turn, cloned)
        };

        Ok(json!({
            "session": serialize_session_for_ipc(&updated_session)?,
            "latestTurn": stage_turn,
            "sceneStatus": null,
            "loreMatched": 0,
            "memoryWriteTarget": "theater_isolated",
        }))
    }

    pub(super) fn evict_expired_pending_finalizations(&self) {
        const PENDING_FINALIZATION_TTL_SECS: u64 = 90;
        let expired: Vec<PendingFinalizationEntry> = {
            let mut map = self
                .pending_finalizations
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            let expired_keys: Vec<String> = map
                .iter()
                .filter(|(_, entry)| entry.created_at.elapsed().as_secs() >= PENDING_FINALIZATION_TTL_SECS)
                .map(|(k, _)| k.clone())
                .collect();
            expired_keys
                .into_iter()
                .filter_map(|k| map.remove(&k))
                .collect()
        };
        for entry in &expired {
            match &entry.payload {
                PendingTurnFinalization::Send(s) => self.discard_pending_world_dedup_key(&s.turn_id),
                PendingTurnFinalization::Continue(c) => {
                    self.discard_pending_world_dedup_key(&c.turn_id)
                }
            }
        }
        // Drop evicted entries AFTER releasing `pending_finalizations` so `_flight_guard::drop`
        // can lock `in_flight_sessions` cleanly with zero lock-ordering risk.
        drop(expired);
    }

    pub(crate) fn acquire_session_flight(self: &Arc<Self>, session_id: &str) -> Result<SessionInFlightGuard> {
        self.evict_expired_pending_finalizations();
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
        let cancelled_pending: Vec<PendingFinalizationEntry> = {
            let mut map = self
                .pending_finalizations
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            let matching: Vec<String> = map
                .iter()
                .filter(|(_, entry)| entry.session_id == session_id)
                .map(|(k, _)| k.clone())
                .collect();
            matching.into_iter().filter_map(|k| map.remove(&k)).collect()
        };
        let had_pending = !cancelled_pending.is_empty();
        for entry in &cancelled_pending {
            match &entry.payload {
                PendingTurnFinalization::Send(s) => self.discard_pending_world_dedup_key(&s.turn_id),
                PendingTurnFinalization::Continue(c) => {
                    self.discard_pending_world_dedup_key(&c.turn_id)
                }
            }
        }
        drop(cancelled_pending);
        if let Some(tok) = token {
            tok.cancel();
            true
        } else {
            had_pending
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
        self.send_turn_with_extras(
            session_id,
            user_text,
            explicit_parent,
            guided_instruction,
            request_override,
            None,
            None,
            config,
            local_e5,
            repo,
            event_bus,
        )
        .await
    }

    /// Execute a Theater turn with optional multimodal image attachments (`data:image/...` URLs
    /// persisted to disk via `save_turn_attachments`) and ephemeral `@D0` injections (e.g. `/roll`).
    #[allow(clippy::too_many_arguments)]
    pub async fn send_turn_with_extras(
        self: &Arc<Self>,
        session_id: &str,
        user_text: &str,
        explicit_parent: Option<Option<&str>>,
        guided_instruction: Option<&str>,
        request_override: Option<TheaterPreparedRequestOverride>,
        attachments: Option<Vec<String>>,
        extra_d0_injections: Option<Vec<String>>,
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
            attachments,
            extra_d0_injections,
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
        attachments: Option<Vec<String>>,
        extra_d0_injections: Option<Vec<String>>,
        config: &RuntimeConfig,
        local_e5: LocalE5Embedder,
        repo: &Arc<dyn MemoryRepo>,
        event_bus: &EventBus,
    ) -> Result<Value> {
        let user_text = user_text.trim();
        let mut incoming_data_urls: Vec<String> = Vec::new();
        let mut existing_rel_paths: Vec<String> = Vec::new();
        if let Some(raw_list) = attachments {
            for item in raw_list {
                let trimmed = item.trim();
                if trimmed.is_empty() {
                    continue;
                }
                if trimmed.starts_with("data:") {
                    incoming_data_urls.push(trimmed.to_string());
                } else {
                    existing_rel_paths.push(trimmed.to_string());
                }
            }
        }
        if user_text.is_empty() && incoming_data_urls.is_empty() && existing_rel_paths.is_empty() {
            return Err(AppError::Parse("Theater input cannot be empty".into()));
        }
        let flight_guard = self.acquire_session_flight(session_id)?;
        let cancel_token = flight_guard.cancel_token();
        self.flush_catalog_now()?;

        let mut saved_attachment_rel_paths = existing_rel_paths;
        if !incoming_data_urls.is_empty() {
            let newly_saved = self.save_turn_attachments(session_id, &incoming_data_urls)?;
            saved_attachment_rel_paths.extend(newly_saved);
        }
        saved_attachment_rel_paths.truncate(4);

        let normalized_extra_d0: Vec<String> = extra_d0_injections
            .unwrap_or_default()
            .into_iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();

        let (
            session,
            card,
            preset,
            persona,
            model_profile,
            worldbooks,
            global_regex,
            card_vars,
            mut global_vars,
            inject_typography_guide,
            effective_parent_id,
            context_turns,
            guest_character_bios,
            card_world_rules,
        ) = {
            let mut catalog = self.lock_catalog();
            let mut session_clone = catalog
                .sessions
                .get_cloned(session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            session_clone.ensure_story_tree();
            let effective_parent_id: Option<String> = match explicit_parent {
                Some(p) => p.map(ToOwned::to_owned),
                None => session_clone.active_leaf_id.clone(),
            };
            let context_turns = session_clone.turns_for_node_path(effective_parent_id.as_deref());
            let card = catalog
                .cards
                .get_cloned(&session_clone.card_id)
                .ok_or_else(|| AppError::NotFound("Theater card missing".into()))?;
            let base_preset = resolve_effective_preset(&catalog, &session_clone, &card);
            let (default_prov, default_mod) = resolve_theater_default_route(config);
            let eff_prov = session_clone
                .provider_override
                .as_deref()
                .filter(|p| !p.trim().is_empty())
                .unwrap_or(default_prov);
            let eff_mod = session_clone
                .model_override
                .as_deref()
                .filter(|m| !m.trim().is_empty())
                .unwrap_or(default_mod);
            let model_profile = resolve_model_profile(&catalog, eff_prov, eff_mod);
            let preset = model_profile
                .as_ref()
                .map(|prof| apply_model_profile_to_preset(&base_preset, prof))
                .unwrap_or(base_preset);
            let persona = resolve_effective_persona(&catalog, Some(&session_clone));
            let active_wbs = collect_active_worldbooks(&catalog, &session_clone, Some(&card));
            let guest_bios = collect_guest_character_bios(&mut catalog, &session_clone);
            let card_vars = catalog.card_vars.get(&card.id).cloned();
            let card_world_rules = catalog
                .card_world_inference_rules
                .get(&card.id)
                .cloned()
                .unwrap_or_default();
            (
                session_clone,
                card,
                preset,
                persona,
                model_profile,
                active_wbs,
                catalog.regex_scripts.clone(),
                card_vars,
                catalog.global_vars.clone(),
                catalog.inject_typography_guide,
                effective_parent_id,
                context_turns,
                guest_bios,
                card_world_rules,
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
        let world_suppression_keys = if session.world_inference_enabled {
            self.world_suppression_keys_for_session(&session.id)
        } else {
            Vec::new()
        };
        let (fp_provider, fp_model) = resolve_session_route_for_fingerprint(&session, config);
        let expected_context_fingerprint =
            compute_prepared_turn_context_fingerprint_for_session_with_world(
                &session,
                effective_parent_id.as_deref(),
                &persona.name,
                &card,
                &preset,
                &worldbooks,
                fp_provider,
                fp_model,
                user_text,
                &card_world_rules,
                &world_suppression_keys,
            );
        let had_prepare_token = request_override
            .as_ref()
            .and_then(|ov| ov.prepare_token.as_deref())
            .map(str::trim)
            .is_some_and(|s| !s.is_empty());
        let cached_prepared = request_override
            .as_ref()
            .and_then(|ov| ov.prepare_token.as_deref())
            .and_then(|tok| {
                self.take_prepared_turn(
                    tok,
                    &session.id,
                    generation_type,
                    effective_parent_id.as_deref(),
                    &expected_context_fingerprint,
                )
            });
        let prepared_token_invalidated = had_prepare_token && cached_prepared.is_none();
        let branch_memory_tables =
            session.resolve_branch_memory_tables(effective_parent_id.as_deref());
        let (assembled, prompt_assemble_ms, initial_local_vars, local_vars, lorebook_state) =
            if let Some(cached) = cached_prepared {
                merge_var_delta(
                    &mut global_vars,
                    &cached.initial_global_vars,
                    &cached.global_vars,
                );
                (
                    cached.assembled,
                    Some(cached.prompt_assemble_ms),
                    cached.initial_local_vars,
                    cached.local_vars,
                    cached.lorebook_state,
                )
            } else {
                let mut lv = session.resolve_branch_variables(effective_parent_id.as_deref());
                let init_lv = lv.clone();
                let mut ls = session.resolve_branch_lorebook_state(effective_parent_id.as_deref());
                let local_gallery_files = if card_has_native_image_rules(&card) {
                    Vec::new()
                } else {
                    self.scan_card_local_gallery_filenames(&card.id, 24)
                };
                let current_attachment_data_urls: Vec<String> = saved_attachment_rel_paths
                    .iter()
                    .filter_map(|p| self.load_attachment_data_url(p))
                    .collect();
                let assemble_started = std::time::Instant::now();
                let asm = build_turn_assembly_with_world_context(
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
                    None,
                    inject_typography_guide,
                    &local_gallery_files,
                    TurnAssemblyExtras {
                        current_user_attachments: &current_attachment_data_urls,
                        extra_d0_injections: &normalized_extra_d0,
                        guest_character_bios: &guest_character_bios,
                        card_vars: card_vars.as_ref(),
                        attachment_manager: Some(self.as_ref()),
                    },
                    effective_parent_id.as_deref(),
                    &card_world_rules,
                    &world_suppression_keys,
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
                let assemble_ms = assemble_started.elapsed().as_millis() as u64;
                (asm, Some(assemble_ms), init_lv, lv, ls)
            };
        let adopted_world_dedup_key = adopted_world_dedup_key_from_assembled(&assembled);
        let lore_matched_count = assembled.trace.lorebook_hits.len();
        let mut merged_regex = Vec::new();
        merged_regex.extend(global_regex.iter().cloned());
        merged_regex.extend(preset.regex_scripts.iter().cloned());
        merged_regex.extend(card.regex_scripts.iter().cloned());

        let clients = build_clients(config);
        let (default_prov, default_mod) = resolve_theater_default_route(config);
        let effective_provider = session
            .provider_override
            .as_deref()
            .filter(|p| !p.trim().is_empty() && clients.contains_key(*p))
            .unwrap_or(default_prov)
            .to_string();
        let effective_model = session
            .model_override
            .as_deref()
            .filter(|m| !m.trim().is_empty())
            .unwrap_or(default_mod)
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
        let (
            request_messages,
            request_extras,
            defer_output_preprocess,
            pending_storage_mutations,
            script_ms,
            spreset_messages,
        ) = match request_override {
            Some(ov) => {
                let had_override_messages = !prepared_token_invalidated && ov.messages.is_some();
                let mut msgs = if had_override_messages {
                    ov.messages.unwrap_or_else(|| assembled.messages.clone())
                } else {
                    assembled.messages.clone()
                };
                // Re-attach multimodal `image_url` blocks that were stripped before SPreset JS
                // or session-script preprocessing so the LLM receives both text edits and images.
                if had_override_messages {
                    crate::service::performance::prompt_assembler::reattach_multimodal_images_after_spreset(
                        &mut msgs,
                        &assembled.messages,
                    );
                }
                if preset.spreset_enabled || had_override_messages {
                    crate::service::performance::prompt_assembler::attach_card_protocol_guard_after_spreset(
                        &mut msgs,
                        assembled.card_protocol_guard.as_deref(),
                        ov.extras.as_ref().and_then(|e| e.tools.as_deref()),
                        ov.extras.as_ref().and_then(|e| e.json_schema.as_ref()),
                    );
                }
                (
                    msgs,
                    ov.extras,
                    ov.defer_output_preprocess,
                    ov.storage_mutations,
                    ov.script_ms,
                    if prepared_token_invalidated {
                        None
                    } else {
                        ov.spreset_messages
                    },
                )
            }
            None => {
                let mut msgs = assembled.messages.clone();
                if preset.spreset_enabled {
                    crate::service::performance::prompt_assembler::attach_card_protocol_guard_after_spreset(
                        &mut msgs,
                        assembled.card_protocol_guard.as_deref(),
                        None,
                        None,
                    );
                }
                (msgs, None, false, BTreeMap::new(), None, None)
            }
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
        let mut content_delta_chunks: usize = 0;
        let mut reasoning_delta_chunks: usize = 0;
        let mut tool_call_delta_chunks: usize = 0;
        let mut streamed_tool_calls: Vec<StreamedToolCallAcc> = Vec::new();
        let mut stream_preview_state = crate::service::performance::StreamPreviewState::default();
        let mut oneshot_tool_calls: Vec<Value> = Vec::new();
        let mut first_prose_at: Option<std::time::Instant> = None;
        let mut fallback_retried = false;
        let mut used_oneshot = false;

        if !user_cancelled {
            if let Some(Ok(mut stream)) = stream_res {
                let mut last_tool_emit = std::time::Instant::now()
                    .checked_sub(std::time::Duration::from_millis(200))
                    .unwrap_or_else(std::time::Instant::now);
                let mut prose_flusher = ProseStreamFlusher::new();
                let prefill_preview = if assembled.prefill_prefix.is_empty() {
                    String::new()
                } else {
                    let mut init_preview = crate::service::performance::StreamPreviewState::default();
                    init_preview
                        .extract(
                            &assembled.prefill_prefix,
                            preset.output_mode == OutputProtocolMode::DirectNarrative,
                        )
                        .0
                };
                let mut cached_preview = prefill_preview.clone();
                let mut cached_inline_think: Option<String> = None;
                let mut last_extracted_raw_len: usize = usize::MAX;
                let flush_sleep = tokio::time::sleep(std::time::Duration::from_secs(3600));
                tokio::pin!(flush_sleep);
                loop {
                    let ev_opt = tokio::select! {
                        biased;
                        _ = cancel_token.cancelled() => {
                            user_cancelled = true;
                            break;
                        }
                        _ = &mut flush_sleep, if prose_flusher.is_dirty() => {
                            if let Some(payload) = prose_flusher.flush_now(
                                std::time::Instant::now(),
                                &session.id,
                                &turn_id,
                                &card.name,
                            ) {
                                emit_theater_event(
                                    event_bus,
                                    EventKind::OutputDelta,
                                    OperationStatus::Delta,
                                    payload,
                                );
                            }
                            continue;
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
                                reasoning_delta_chunks = reasoning_delta_chunks.saturating_add(1);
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
                            tool_call_delta_chunks = tool_call_delta_chunks.saturating_add(1);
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
                        content_delta_chunks = content_delta_chunks.saturating_add(1);
                        full_raw.push_str(&chunk);
                    }
                    if preset.output_mode == OutputProtocolMode::DirectNarrative || is_reasoning_chunk {
                        let include_preview =
                            preset.output_mode == OutputProtocolMode::DirectNarrative;
                        if !is_reasoning_chunk || last_extracted_raw_len != full_raw.len() {
                            let (preview, inline_think) =
                                stream_preview_state.extract(&full_raw, include_preview);
                            cached_preview = preview;
                            cached_inline_think = inline_think;
                            last_extracted_raw_len = full_raw.len();
                        }
                        let raw_thinking = combine_thinking_texts(
                            &reasoning_raw,
                            cached_inline_think.as_deref(),
                        );
                        let combined_thinking = apply_reasoning_regex_opt(
                            raw_thinking,
                            &merged_regex,
                            None,
                        );
                        let has_new_visible_prose = include_preview
                            && !is_reasoning_chunk
                            && !cached_preview.is_empty()
                            && cached_preview != prefill_preview;
                        match prose_flusher.on_update(
                            std::time::Instant::now(),
                            &session.id,
                            &turn_id,
                            &card.name,
                            cached_preview.clone(),
                            has_new_visible_prose,
                            combined_thinking,
                        ) {
                            ProseFlushOutcome::Emit(payload) => {
                                emit_theater_event(
                                    event_bus,
                                    EventKind::OutputDelta,
                                    OperationStatus::Delta,
                                    payload,
                                );
                            }
                            ProseFlushOutcome::Schedule(deadline) => {
                                flush_sleep
                                    .as_mut()
                                    .reset(tokio::time::Instant::from_std(deadline));
                            }
                            ProseFlushOutcome::Buffered | ProseFlushOutcome::Noop => {}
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
                                if !beat.display_text.trim().is_empty() {
                                    prose_flusher
                                        .mark_first_prose_at_if_unset(std::time::Instant::now());
                                }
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
                // Trailing EOF flush for buffered tail chunks (never emit stale updates on cancel).
                if !user_cancelled && prose_flusher.is_dirty() {
                    if let Some(payload) = prose_flusher.flush_now(
                        std::time::Instant::now(),
                        &session.id,
                        &turn_id,
                        &card.name,
                    ) {
                        emit_theater_event(
                            event_bus,
                            EventKind::OutputDelta,
                            OperationStatus::Delta,
                            payload,
                        );
                    }
                }
                first_prose_at = prose_flusher.first_prose_at();
            } else if let Some(Err(stream_err)) = stream_res {
                if !should_fallback_to_non_streaming(&stream_err) {
                    return Err(stream_err);
                }
                fallback_retried = true;
                used_oneshot = true;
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
                used_oneshot = true;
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
                "session": Value::Null,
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

        let final_tool_calls: Vec<Value> = if !oneshot_tool_calls.is_empty() {
            oneshot_tool_calls
        } else {
            streamed_tool_calls
                .iter()
                .map(StreamedToolCallAcc::to_spreset_value)
                .collect()
        };

        let finished_at = std::time::Instant::now();
        let total_ms = finished_at.duration_since(req_started).as_millis() as u64;
        let ttft_ms = first_token_at
            .map(|t| t.duration_since(req_started).as_millis() as u64)
            .unwrap_or(total_ms);
        let first_prose_ms = if let Some(t) = first_prose_at {
            Some(t.duration_since(req_started).as_millis() as u64)
        } else if used_oneshot && !user_cancelled {
            let clean = sanitize_output(&full_raw, SanitizeProfile::MainTurnStream).clean_text;
            if !clean.trim().is_empty() && clean != assembled.prefill_prefix {
                Some(total_ms)
            } else {
                None
            }
        } else {
            None
        };
        let raw_gen_ms = first_token_at
            .map(|t| finished_at.duration_since(t).as_millis() as u64)
            .unwrap_or(total_ms);
        let fallback_output_chars = full_raw.chars().count()
            + reasoning_raw.chars().count()
            + final_tool_calls
                .iter()
                .filter_map(|c| c.get("arguments").and_then(Value::as_str))
                .map(|s| s.chars().count())
                .sum::<usize>();
        let gen_ms = resolve_effective_gen_ms(
            raw_gen_ms,
            total_ms,
            content_delta_chunks,
            reasoning_delta_chunks,
            tool_call_delta_chunks,
            !final_tool_calls.is_empty(),
            latest_usage.as_ref(),
            fallback_output_chars,
        );
        let spreset_output_active = preset.spreset_enabled
            && preset
                .spreset
                .as_ref()
                .is_some_and(crate::domain::stage::TheaterSPresetConfig::is_output_hook_active);
        let preset_id_for_pending = preset.id.clone();

        let mut final_trace = assembled.trace;
        final_trace.spreset_messages = spreset_messages;
        final_trace.dispatched_messages = Some(build_dispatched_trace_messages(
            &request_messages,
            &final_trace.messages,
            None,
        ));
        final_trace.dispatched_meta = Some(build_prompt_dispatched_meta(
            &effective_provider,
            &effective_model,
            session.stream_output && !fallback_retried,
            &preset.sampling,
            request_extras.as_ref(),
            fallback_retried,
        ));

        let voice_lang_owned = voice_lang.to_string();
        let pending_state = PendingSendFinalization {
            session_id: session_id.to_string(),
            preset_id: preset.id.clone(),
            generation_type: generation_type.to_string(),
            user_text: user_text.to_string(),
            user_attachments: saved_attachment_rel_paths,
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
            initial_local_vars,
            local_vars,
            initial_global_vars,
            global_vars,
            chat_metadata_update,
            chat_extra_updates,
            pending_storage_mutations,
            next_history_window_anchor_node_id: assembled.next_history_window_anchor_node_id,
            lorebook_state,
            merged_regex,
            final_trace,
            lore_matched_count,
            prompt_chars,
            reasoning_raw: reasoning_raw.clone(),
            latest_usage,
            ttft_ms,
            first_prose_ms,
            prompt_assemble_ms,
            script_ms,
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

        if !user_cancelled {
            if let Some(dk) = adopted_world_dedup_key {
                self.set_pending_world_dedup_key(&turn_id, dk);
            }
        }

        if !user_cancelled && defer_output_preprocess && (spreset_output_active || !final_tool_calls.is_empty()) {
            let pending_token = new_protocol_id("pfin");
            let evicted = {
                let mut map = self
                    .pending_finalizations
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                let evicted_entry = if map.len() >= 8 {
                    map.iter()
                        .min_by_key(|(_, entry)| entry.created_at)
                        .map(|(k, _)| k.clone())
                        .and_then(|oldest| map.remove(&oldest))
                } else {
                    None
                };
                map.insert(
                    pending_token.clone(),
                    PendingFinalizationEntry {
                        session_id: session.id.clone(),
                        payload: PendingTurnFinalization::Send(Box::new(pending_state)),
                        _flight_guard: flight_guard,
                        created_at: std::time::Instant::now(),
                    },
                );
                evicted_entry
            };
            drop(evicted);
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
        if user_cancelled && full_raw.trim().is_empty() && reasoning_raw.trim().is_empty() {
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
                "session": Value::Null,
                "latestTurn": Value::Null,
                "sceneStatus": Value::Null,
                "loreMatched": lore_matched_count,
                "cancelled": true,
                "partialSaved": false,
                "memoryWriteTarget": "theater_isolated",
            }));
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
        let sanitized_commit = sanitize_output(&full_raw, SanitizeProfile::MainTurnCommit);
        if let Some(proxy_err) = sanitized_commit.proxy_error {
            let probe = strip_mvu_tags_for_display_and_history(&sanitized_commit.clean_text);
            if probe.trim().is_empty()
                || matches!(
                    proxy_err,
                    ProxyErrorKind::RelayEmptyCard
                        | ProxyErrorKind::HtmlErrorPage
                        | ProxyErrorKind::JsonErrorEnvelope
                )
            {
                return Err(AppError::Api(proxy_err.user_message().to_string()));
            }
        }
        if !sanitized_commit.stripped_artifacts.is_empty() {
            state.final_trace.applied_regex_names.push(format!(
                "输出净化 ({})",
                sanitized_commit.stripped_artifacts.join(", ")
            ));
        }
        let no_think_raw = sanitized_commit.clean_text;
        let inline_thinking = sanitized_commit.thinking;
        let raw_final_thinking =
            combine_thinking_texts(&state.reasoning_raw, inline_thinking.as_deref());
        let final_thinking = apply_reasoning_regex_opt(
            raw_final_thinking,
            &state.merged_regex,
            Some(&mut state.final_trace),
        );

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
        )
        .with_stage_timings(
            state.first_prose_ms,
            state.prompt_assemble_ms,
            state.script_ms,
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
        let mvu_cleaned_lower = mvu_cleaned_raw.to_ascii_lowercase();
        let (post_table_raw, next_memory_tables, table_applied_ops) =
            if state.session.memory_table_enabled
                || mvu_cleaned_lower.contains("<memorytableupdate")
                || mvu_cleaned_lower.contains("<tableedit")
            {
                let base_tables = if state.branch_memory_tables.is_empty() {
                    default_theater_memory_tables()
                } else {
                    state.branch_memory_tables.clone()
                };
                let tbl_res = extract_and_apply_memory_table_updates(&mvu_cleaned_raw, &base_tables);
                let mut total_ops = tbl_res.applied_ops;
                let mut latest_tables = tbl_res.updated_tables;
                if mvu_cleaned_lower.contains("<tableedit") {
                    let st_res = crate::service::performance::extract_and_apply_st_table_edit_updates(
                        &mvu_cleaned_raw,
                        &latest_tables,
                    );
                    total_ops += st_res.applied_ops;
                    latest_tables = st_res.updated_tables;
                }
                (
                    tbl_res.cleaned_prose,
                    if total_ops > 0 {
                        Some(latest_tables)
                    } else {
                        None
                    },
                    total_ops,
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
            if let Some((framed_user, framed_stage)) =
                build_purified_flowback_exchange(&state.user_text, &beats, &state.card.name)
            {
                let _ = repo.record_memory_exchange(
                    &framed_user,
                    "",
                    &framed_stage,
                    &format!("theater:{}", state.session.id),
                    true,
                );
            }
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
            user_attachments: Vec::new(),
            beats,
            suggested_actions: suggested_actions.clone(),
            background_path: state.next_bg_path.clone(),
            cg_path: None,
            cg_prompt: None,
            inline_illustrations: Vec::new(),
            thinking_text: final_thinking.clone(),
            metrics: Some(turn_metrics.clone()),
            stat_data: next_stat_data.clone(),
            raw_output: Some(protected_raw_output),
            extra: serde_json::Map::new(),
            created_at: now.clone(),
        };
        // Leave `memory_tables = None` when inline extraction did NOT mutate tables so this node
        // inherits cleanly from its parent chain without shadowing async Sidecar table updates.
        let node_memory_tables_snapshot = next_memory_tables.clone();
        let story_node_parent_id = state.effective_parent_id.clone();
        let mut story_node = TheaterStoryNode {
            id: state.turn_id.clone(),
            parent_id: state.effective_parent_id,
            user_input: Some(state.user_text),
            user_attachments: state.user_attachments,
            stage_turn: stage_turn.clone(),
            stat_data: next_stat_data,
            memory_tables: node_memory_tables_snapshot,
            variables: Some(state.local_vars.clone()),
            lorebook_state: (!state.lorebook_state.entries.is_empty()).then_some(state.lorebook_state),
            chat_metadata: None,
            extra: pending_user_extra,
            content_revision: 0,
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
            let catalog_ref = &mut *catalog;
            let worldbooks_ref = &catalog_ref.worldbooks;
            let target = catalog_ref
                .sessions
                .get_mut(&state.session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{}' not found", state.session_id))
                })?;
            target.ensure_story_tree();
            target.current_scene_tag = state.next_scene_tag;
            target.current_lighting = state.next_lighting;
            target.current_bgm_mood = state.next_bgm_mood;
            // Delta-merge `local_vars` against `initial_local_vars` so concurrent `variables.batch`
            // or `/setvar` writes during streaming are preserved instead of clobbered.
            let mut merged_local_vars =
                target.resolve_branch_variables(story_node_parent_id.as_deref());
            for (k, v) in &state.local_vars {
                if state.initial_local_vars.get(k) != Some(v) {
                    merged_local_vars.insert(k.clone(), v.clone());
                }
            }
            for k in state.initial_local_vars.keys() {
                if !state.local_vars.contains_key(k) {
                    merged_local_vars.remove(k);
                }
            }
            story_node.variables = Some(merged_local_vars.clone());
            target.variables = merged_local_vars;
            target.chat_metadata = match state.chat_metadata_update {
                Some(meta_patch) => meta_patch,
                None => target.resolve_branch_chat_metadata(story_node_parent_id.as_deref()),
            };
            if !state.chat_extra_updates.is_empty() {
                apply_chat_extra_updates_to_session(target, &state.chat_extra_updates);
            }
            if has_stale_empty_d0_catgod_ledger(&target.chat_metadata) {
                let active_entries = collect_active_lorebook_entries_for_session(
                    &state.card,
                    worldbooks_ref,
                    target,
                );
                if has_stale_empty_d0_catgod_ledger_for_hits(
                    &target.chat_metadata,
                    &state.final_trace.lorebook_hits,
                    &active_entries,
                ) {
                    invalidate_session_catgod_oracle_ledger(target);
                }
            }
            let effective_ancestor_chat_meta = target
                .path_node_refs(story_node_parent_id.as_deref())
                .into_iter()
                .rev()
                .find_map(|n| n.chat_metadata.as_ref());
            story_node.chat_metadata = match effective_ancestor_chat_meta {
                Some(anc_meta) if *anc_meta == target.chat_metadata => None,
                Some(_) => Some(target.chat_metadata.clone()),
                None if !target.chat_metadata.is_empty() => Some(target.chat_metadata.clone()),
                None => None,
            };
            if let Some(updated_tables) = next_memory_tables {
                target.memory_tables = updated_tables;
            }
            if !state.user_cancelled {
                target.prompt_injections.retain(|inj| !inj.ephemeral);
                let comparison_kind = if target.last_prompt_trace.is_none() {
                    "initial"
                } else if state.generation_type == "regenerate" {
                    "regenerate"
                } else if target.active_leaf_id != story_node_parent_id {
                    "branch_switch"
                } else {
                    "append"
                };
                state.final_trace.prefix_diff = Some(compute_prompt_prefix_diff(
                    target.last_prompt_trace.as_ref(),
                    &state.final_trace,
                    comparison_kind,
                ));
                target.last_prompt_trace = Some(state.final_trace.clone());
            }
            if state.generation_type == "regenerate" {
                story_node.extra.insert(
                    "elaina_branch_origin".into(),
                    serde_json::Value::String("reroll".into()),
                );
            } else {
                let parent_already_had_non_reroll_child = target.story_nodes.iter().any(|existing| {
                    existing.parent_id == story_node_parent_id
                        && existing
                            .extra
                            .get("elaina_branch_origin")
                            .and_then(|v| v.as_str())
                            != Some("reroll")
                });
                if parent_already_had_non_reroll_child {
                    story_node.extra.insert(
                        "elaina_branch_origin".into(),
                        serde_json::Value::String("fork".into()),
                    );
                }
            }
            target.story_nodes.push(story_node);
            target.active_leaf_id = Some(state.turn_id.clone());
            if state.next_history_window_anchor_node_id != target.history_window_anchor_node_id {
                target.set_branch_history_window_anchor(state.next_history_window_anchor_node_id);
            }
            if !state.user_cancelled {
                let _ = super::universal_state::evaluate_offstage_agendas_on_turn_commit(
                    target,
                    &state.turn_id,
                );
            }
            target.compact_redundant_node_chat_metadata();
            target.rebuild_active_turns();
            if target.current_background_path.is_none() {
                target.current_background_path = state.next_bg_path;
            }
            target.updated_at = now;
            let cloned = target.clone();
            if global_vars_changed {
                self.save_session_and_meta(&mut catalog, &state.session_id)?;
            } else {
                self.save_single_session(&mut catalog, &state.session_id)?;
            }
            cloned
        };

        // Flush deferred SPreset `storage_mutations` ONLY after the LLM turn commits cleanly
        // (never on HTTP errors, timeouts, or user cancellation).
        if !state.user_cancelled && !state.pending_storage_mutations.is_empty() {
            let _ = self
                .apply_preset_storage_mutations(&state.preset_id, &state.pending_storage_mutations);
        }
        let staged_world_dedup_key = self.take_pending_world_dedup_key(&state.turn_id);
        if !state.user_cancelled && updated_session.world_inference_enabled {
            if let Some(dk) = staged_world_dedup_key {
                self.record_world_suppression_key(&state.session_id, dk);
            }
        }

        if !state.user_cancelled {
            self.spawn_post_turn_memory_maintenance(&updated_session, &state.turn_id, config, event_bus);
            self.spawn_post_turn_persona_analyzer(&updated_session, &state.turn_id, config, event_bus);
            self.spawn_post_turn_universal_status_refresh(&updated_session, &state.turn_id, config, event_bus);
            self.spawn_post_turn_auto_cg(&updated_session, &state.turn_id, config, event_bus);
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
            "session": serialize_session_for_ipc(&updated_session)?,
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
            session_id, node_id, None, None, config, local_e5, repo, event_bus,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn continue_node_with_override(
        self: &Arc<Self>,
        session_id: &str,
        node_id: &str,
        guided_instruction: Option<&str>,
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
            card_vars,
            mut global_vars,
            inject_typography_guide,
            context_turns,
            guest_character_bios,
            card_world_rules,
        ) = {
            let mut catalog = self.lock_catalog();
            let mut session_clone = catalog
                .sessions
                .get_cloned(session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            session_clone.ensure_story_tree();
            let resolved_node_id = if node_id.trim().is_empty() {
                session_clone.active_leaf_id.clone().ok_or_else(|| {
                    AppError::Parse("当前剧场还没有可续写的书页。".into())
                })?
            } else {
                node_id.trim().to_string()
            };
            let target_node = session_clone
                .story_nodes
                .iter()
                .find(|n| n.id == resolved_node_id)
                .cloned()
                .ok_or_else(|| {
                    AppError::NotFound(format!("Story node '{resolved_node_id}' not found"))
                })?;
            let context_turns = session_clone.turns_for_node_path(target_node.parent_id.as_deref());
            let card = catalog
                .cards
                .get_cloned(&session_clone.card_id)
                .ok_or_else(|| AppError::NotFound("Theater card missing".into()))?;
            let base_preset = resolve_effective_preset(&catalog, &session_clone, &card);
            let (default_prov, default_mod) = resolve_theater_default_route(config);
            let eff_prov = session_clone
                .provider_override
                .as_deref()
                .filter(|p| !p.trim().is_empty())
                .unwrap_or(default_prov);
            let eff_mod = session_clone
                .model_override
                .as_deref()
                .filter(|m| !m.trim().is_empty())
                .unwrap_or(default_mod);
            let model_profile = resolve_model_profile(&catalog, eff_prov, eff_mod);
            let preset = model_profile
                .as_ref()
                .map(|prof| apply_model_profile_to_preset(&base_preset, prof))
                .unwrap_or(base_preset);
            let persona = resolve_effective_persona(&catalog, Some(&session_clone));
            let active_wbs = collect_active_worldbooks(&catalog, &session_clone, Some(&card));
            let guest_bios = collect_guest_character_bios(&mut catalog, &session_clone);
            let card_vars = catalog.card_vars.get(&card.id).cloned();
            let card_world_rules = catalog
                .card_world_inference_rules
                .get(&card.id)
                .cloned()
                .unwrap_or_default();
            (
                session_clone,
                target_node,
                card,
                preset,
                persona,
                model_profile,
                active_wbs,
                catalog.regex_scripts.clone(),
                card_vars,
                catalog.global_vars.clone(),
                catalog.inject_typography_guide,
                context_turns,
                guest_bios,
                card_world_rules,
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
        let preset_caps = preset.effective_capabilities();
        let existing_prose =
            extract_continue_existing_prose(&target_node, preset_caps.prefer_raw_history);
        let existing_display_prose = extract_continue_existing_prose(&target_node, false);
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
            .unwrap_or(if preset_caps.inject_stage_protocol {
                "（请顺着当前开场剧情继续往下推进）"
            } else {
                ""
            });

        let use_assistant_prefill =
            preset.prefill_mode == PrefillMode::AssistantMessage && !existing_prose.is_empty();
        let use_continue_in_history = !use_assistant_prefill && !existing_prose.is_empty();
        let full_continue_turns = session.turns_for_node_path(Some(target_node.id.as_str()));
        let continue_nudge = build_continue_fallback_user_instruction(&preset, &existing_prose);

        let world_suppression_keys = if session.world_inference_enabled {
            self.world_suppression_keys_for_session(&session.id)
        } else {
            Vec::new()
        };
        let (fp_provider, fp_model) = resolve_session_route_for_fingerprint(&session, config);
        let expected_context_fingerprint =
            compute_prepared_turn_context_fingerprint_for_session_with_world(
                &session,
                Some(target_node.id.as_str()),
                &persona.name,
                &card,
                &preset,
                &worldbooks,
                fp_provider,
                fp_model,
                anchor_user_text,
                &card_world_rules,
                &world_suppression_keys,
            );
        let had_prepare_token = request_override
            .as_ref()
            .and_then(|ov| ov.prepare_token.as_deref())
            .map(str::trim)
            .is_some_and(|s| !s.is_empty());
        let cached_prepared = request_override
            .as_ref()
            .and_then(|ov| ov.prepare_token.as_deref())
            .and_then(|tok| {
                self.take_prepared_turn(
                    tok,
                    &session.id,
                    "continue",
                    Some(target_node.id.as_str()),
                    &expected_context_fingerprint,
                )
            });
        let prepared_token_invalidated = had_prepare_token && cached_prepared.is_none();
        let branch_memory_tables =
            session.resolve_branch_memory_tables(Some(target_node.id.as_str()));
        let (
            assembled,
            mut prompt_assemble_ms,
            initial_local_vars_continue,
            local_vars,
            lorebook_state,
        ) = if let Some(cached) = cached_prepared {
            merge_var_delta(
                &mut global_vars,
                &cached.initial_global_vars,
                &cached.global_vars,
            );
            (
                cached.assembled,
                Some(cached.prompt_assemble_ms),
                cached.initial_local_vars,
                cached.local_vars,
                cached.lorebook_state,
            )
        } else {
            let mut lv = session.resolve_branch_variables(Some(target_node.id.as_str()));
            let init_lv = lv.clone();
            let mut ls = session.resolve_branch_lorebook_state(Some(target_node.id.as_str()));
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
            let assemble_started = std::time::Instant::now();
            let asm = build_turn_assembly_with_world_context(
                &session,
                &card,
                &preset,
                &persona,
                &worldbooks,
                &global_regex,
                assembly_turns,
                &branch_memory_tables,
                assembly_user,
                guided_instruction,
                "continue",
                continue_seed,
                inject_typography_guide,
                &local_gallery_files,
                TurnAssemblyExtras {
                    current_user_attachments: &[],
                    extra_d0_injections: &[],
                    guest_character_bios: &guest_character_bios,
                    card_vars: card_vars.as_ref(),
                    attachment_manager: Some(self.as_ref()),
                },
                Some(target_node.id.as_str()),
                &card_world_rules,
                &world_suppression_keys,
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
            let assemble_ms = assemble_started.elapsed().as_millis() as u64;
            (asm, Some(assemble_ms), init_lv, lv, ls)
        };
        let mut adopted_world_dedup_key = adopted_world_dedup_key_from_assembled(&assembled);

        let primary_messages_owned: Vec<Value> = if use_assistant_prefill {
            build_assistant_prefill_continue_messages(
                &assembled,
                &existing_prose,
                &preset.continue_postfix,
            )
        } else {
            assembled.messages.clone()
        };

        let mut merged_regex = Vec::new();
        merged_regex.extend(global_regex.iter().cloned());
        merged_regex.extend(preset.regex_scripts.iter().cloned());
        merged_regex.extend(card.regex_scripts.iter().cloned());

        let clients = build_clients(config);
        let (default_prov, default_mod) = resolve_theater_default_route(config);
        let effective_provider = session
            .provider_override
            .as_deref()
            .filter(|p| !p.trim().is_empty() && clients.contains_key(*p))
            .unwrap_or(default_prov)
            .to_string();
        let effective_model = session
            .model_override
            .as_deref()
            .filter(|m| !m.trim().is_empty())
            .unwrap_or(default_mod)
            .to_string();
        let client = clients
            .get(&effective_provider)
            .ok_or_else(|| AppError::Config("请先在设置中配置主推理模型后再续写。".into()))?
            .clone()
            .with_pre_budgeted_messages(true);

        let mut active_trace = assembled.trace;
        let mut prompt_chars = active_trace.total_chars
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

        let inherited_thinking =
            resolve_inherited_thinking_mode(config, &effective_provider, &effective_model);
        let (
            mut override_messages,
            request_extras,
            defer_output_preprocess,
            pending_storage_mutations_continue,
            script_ms,
            spreset_messages,
        ) = match request_override {
            Some(ov) => (
                if prepared_token_invalidated {
                    None
                } else {
                    ov.messages
                },
                ov.extras,
                ov.defer_output_preprocess,
                ov.storage_mutations,
                ov.script_ms,
                if prepared_token_invalidated {
                    None
                } else {
                    ov.spreset_messages
                },
            ),
            None => (None, None, false, BTreeMap::new(), None, None),
        };
        if let Some(ref mut msgs) = override_messages {
            crate::service::performance::prompt_assembler::reattach_multimodal_images_after_spreset(
                msgs,
                primary_messages,
            );
            if !use_assistant_prefill {
                crate::service::performance::prompt_assembler::attach_card_protocol_guard_after_spreset(
                    msgs,
                    assembled.card_protocol_guard.as_deref(),
                    request_extras.as_ref().and_then(|e| e.tools.as_deref()),
                    request_extras.as_ref().and_then(|e| e.json_schema.as_ref()),
                );
            }
        }
        let effective_primary_messages: &[Value] = override_messages
            .as_deref()
            .unwrap_or(primary_messages);
        let mut dispatched_raw_messages: Vec<Value> = effective_primary_messages.to_vec();
        if override_messages.is_none() && preset.spreset_enabled && !use_assistant_prefill {
            crate::service::performance::prompt_assembler::attach_card_protocol_guard_after_spreset(
                &mut dispatched_raw_messages,
                assembled.card_protocol_guard.as_deref(),
                request_extras.as_ref().and_then(|e| e.tools.as_deref()),
                request_extras.as_ref().and_then(|e| e.json_schema.as_ref()),
            );
        }
        let mut fallback_retried = false;
        let used_oneshot = !session.stream_output;
        let mut continue_abort_err: Option<AppError> = None;
        let mut user_cancelled = cancel_token.is_cancelled();
        let mut content_delta_chunks: usize = 0;
        let mut reasoning_delta_chunks: usize = 0;
        let mut tool_call_delta_chunks: usize = 0;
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
                        "Assistant prefill continue rejected by endpoint ({err}); lazily building user continue anchor fallback"
                    );
                    let mut fb_lv =
                        session.resolve_branch_variables(Some(target_node.id.as_str()));
                    let mut fb_gv = initial_global_vars_continue.clone();
                    let mut fb_ls =
                        session.resolve_branch_lorebook_state(Some(target_node.id.as_str()));
                    let fb_gallery = if card_has_native_image_rules(&card) {
                        Vec::new()
                    } else {
                        self.scan_card_local_gallery_filenames(&card.id, 24)
                    };
                    let fb_started = std::time::Instant::now();
                    let fallback_assembled = build_turn_assembly_with_world_context(
                        &session,
                        &card,
                        &preset,
                        &persona,
                        &worldbooks,
                        &global_regex,
                        &full_continue_turns,
                        &branch_memory_tables,
                        &continue_nudge,
                        guided_instruction,
                        "continue",
                        None,
                        inject_typography_guide,
                        &fb_gallery,
                        TurnAssemblyExtras {
                            current_user_attachments: &[],
                            extra_d0_injections: &[],
                            guest_character_bios: &guest_character_bios,
                            card_vars: card_vars.as_ref(),
                            attachment_manager: Some(self.as_ref()),
                        },
                        Some(target_node.id.as_str()),
                        &card_world_rules,
                        &world_suppression_keys,
                        config,
                        local_e5,
                        &self.lorebook_embedding_cache,
                        &self.history_embedding_cache,
                        repo,
                        &mut fb_lv,
                        &mut fb_gv,
                        &mut fb_ls,
                    )
                    .await;
                    adopted_world_dedup_key =
                        adopted_world_dedup_key_from_assembled(&fallback_assembled);
                    prompt_assemble_ms = Some(
                        prompt_assemble_ms
                            .unwrap_or(0)
                            .saturating_add(fb_started.elapsed().as_millis() as u64),
                    );
                    let fallback_messages = fallback_assembled.messages;
                    active_trace = fallback_assembled.trace;
                    prompt_chars = active_trace.total_chars;
                    dispatched_raw_messages = fallback_messages.clone();
                    fallback_retried = true;
                    stream_res_opt = tokio::select! {
                        biased;
                        _ = cancel_token.cancelled() => {
                            user_cancelled = true;
                            None
                        }
                        res = client.chat_raw_messages_event_stream_with_extras(
                            &effective_model,
                            &fallback_messages,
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
                    let mut fb_lv =
                        session.resolve_branch_variables(Some(target_node.id.as_str()));
                    let mut fb_gv = initial_global_vars_continue.clone();
                    let mut fb_ls =
                        session.resolve_branch_lorebook_state(Some(target_node.id.as_str()));
                    let fb_gallery = if card_has_native_image_rules(&card) {
                        Vec::new()
                    } else {
                        self.scan_card_local_gallery_filenames(&card.id, 24)
                    };
                    let fb_started = std::time::Instant::now();
                    let fallback_assembled = build_turn_assembly_with_world_context(
                        &session,
                        &card,
                        &preset,
                        &persona,
                        &worldbooks,
                        &global_regex,
                        &full_continue_turns,
                        &branch_memory_tables,
                        &continue_nudge,
                        guided_instruction,
                        "continue",
                        None,
                        inject_typography_guide,
                        &fb_gallery,
                        TurnAssemblyExtras {
                            current_user_attachments: &[],
                            extra_d0_injections: &[],
                            guest_character_bios: &guest_character_bios,
                            card_vars: card_vars.as_ref(),
                            attachment_manager: Some(self.as_ref()),
                        },
                        Some(target_node.id.as_str()),
                        &card_world_rules,
                        &world_suppression_keys,
                        config,
                        local_e5,
                        &self.lorebook_embedding_cache,
                        &self.history_embedding_cache,
                        repo,
                        &mut fb_lv,
                        &mut fb_gv,
                        &mut fb_ls,
                    )
                    .await;
                    adopted_world_dedup_key =
                        adopted_world_dedup_key_from_assembled(&fallback_assembled);
                    prompt_assemble_ms = Some(
                        prompt_assemble_ms
                            .unwrap_or(0)
                            .saturating_add(fb_started.elapsed().as_millis() as u64),
                    );
                    let fallback_messages = fallback_assembled.messages;
                    active_trace = fallback_assembled.trace;
                    prompt_chars = active_trace.total_chars;
                    dispatched_raw_messages = fallback_messages.clone();
                    fallback_retried = true;
                    once_res_opt = tokio::select! {
                        biased;
                        _ = cancel_token.cancelled() => {
                            user_cancelled = true;
                            None
                        }
                        res = client.chat_raw_messages_once_with_extras(
                            &effective_model,
                            &fallback_messages,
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

        let mut last_tool_emit = std::time::Instant::now()
            .checked_sub(std::time::Duration::from_millis(200))
            .unwrap_or_else(std::time::Instant::now);
        let mut prose_flusher = ProseStreamFlusher::new();
        let mut continue_preview_state = crate::service::performance::StreamPreviewState::default();
        let mut cached_delta_preview = String::new();
        let mut cached_inline_think: Option<String> = None;
        let mut last_extracted_raw_len: usize = usize::MAX;
        let mut first_prose_at: Option<std::time::Instant> = None;

        if !user_cancelled {
            if let Some(mut stream) = continue_stream {
                let flush_sleep = tokio::time::sleep(std::time::Duration::from_secs(3600));
                tokio::pin!(flush_sleep);
                loop {
                    let ev_opt = tokio::select! {
                        biased;
                        _ = cancel_token.cancelled() => {
                            user_cancelled = true;
                            break;
                        }
                        _ = &mut flush_sleep, if prose_flusher.is_dirty() => {
                            if let Some(payload) = prose_flusher.flush_now(
                                std::time::Instant::now(),
                                &session.id,
                                &turn_id,
                                &card.name,
                            ) {
                                emit_theater_event(
                                    event_bus,
                                    EventKind::OutputDelta,
                                    OperationStatus::Delta,
                                    payload,
                                );
                            }
                            continue;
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
                                reasoning_delta_chunks = reasoning_delta_chunks.saturating_add(1);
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
                            tool_call_delta_chunks = tool_call_delta_chunks.saturating_add(1);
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
                        content_delta_chunks = content_delta_chunks.saturating_add(1);
                        new_raw.push_str(&chunk);
                    }
                    if !is_reasoning_chunk || last_extracted_raw_len != new_raw.len() {
                        let (delta_preview, inline_think) =
                            continue_preview_state.extract(&new_raw, true);
                        cached_delta_preview = delta_preview;
                        cached_inline_think = inline_think;
                        last_extracted_raw_len = new_raw.len();
                    }
                    let new_thinking = combine_thinking_texts(
                        &reasoning_raw,
                        cached_inline_think.as_deref(),
                    );
                    let raw_combined_thinking = combine_thinking_texts(
                        existing_thinking.as_deref().unwrap_or(""),
                        new_thinking.as_deref(),
                    );
                    let combined_thinking = apply_reasoning_regex_opt(
                        raw_combined_thinking,
                        &merged_regex,
                        None,
                    );
                    let merged_preview =
                        merge_continued_prose(&existing_display_prose, &cached_delta_preview);
                    // Only NEW sanitized visible delta triggers first-prose bypass — never
                    // pre-existing continued prose, thinking chunks, empty tags, or tool args.
                    let has_new_visible_prose =
                        !is_reasoning_chunk && !cached_delta_preview.is_empty();
                    match prose_flusher.on_update(
                        std::time::Instant::now(),
                        &session.id,
                        &turn_id,
                        &card.name,
                        merged_preview,
                        has_new_visible_prose,
                        combined_thinking,
                    ) {
                        ProseFlushOutcome::Emit(payload) => {
                            emit_theater_event(
                                event_bus,
                                EventKind::OutputDelta,
                                OperationStatus::Delta,
                                payload,
                            );
                        }
                        ProseFlushOutcome::Schedule(deadline) => {
                            flush_sleep
                                .as_mut()
                                .reset(tokio::time::Instant::from_std(deadline));
                        }
                        ProseFlushOutcome::Buffered | ProseFlushOutcome::Noop => {}
                    }
                }
                if !user_cancelled && prose_flusher.is_dirty() {
                    if let Some(payload) = prose_flusher.flush_now(
                        std::time::Instant::now(),
                        &session.id,
                        &turn_id,
                        &card.name,
                    ) {
                        emit_theater_event(
                            event_bus,
                            EventKind::OutputDelta,
                            OperationStatus::Delta,
                            payload,
                        );
                    }
                }
                first_prose_at = prose_flusher.first_prose_at();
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
                "session": Value::Null,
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
        let first_prose_ms = if let Some(t) = first_prose_at {
            Some(t.duration_since(req_started).as_millis() as u64)
        } else if used_oneshot && !user_cancelled {
            let clean = sanitize_output(&new_raw, SanitizeProfile::MainTurnStream).clean_text;
            if !clean.trim().is_empty() {
                Some(total_ms)
            } else {
                None
            }
        } else {
            None
        };
        let raw_gen_ms = first_token_at
            .map(|t| finished_at.duration_since(t).as_millis() as u64)
            .unwrap_or(total_ms);
        let fallback_output_chars = new_raw.chars().count()
            + reasoning_raw.chars().count()
            + final_tool_calls
                .iter()
                .filter_map(|c| c.get("arguments").and_then(Value::as_str))
                .map(|s| s.chars().count())
                .sum::<usize>();
        let gen_ms = resolve_effective_gen_ms(
            raw_gen_ms,
            total_ms,
            content_delta_chunks,
            reasoning_delta_chunks,
            tool_call_delta_chunks,
            !final_tool_calls.is_empty(),
            latest_usage.as_ref(),
            fallback_output_chars,
        );

        let spreset_output_active = preset.spreset_enabled
            && preset
                .spreset
                .as_ref()
                .is_some_and(crate::domain::stage::TheaterSPresetConfig::is_output_hook_active);
        let preset_id_for_pending = preset.id.clone();

        let extra_tail_source =
            (use_assistant_prefill && !fallback_retried && override_messages.is_none())
                .then_some("assistant_prefill");
        active_trace.spreset_messages = spreset_messages;
        active_trace.dispatched_messages = Some(build_dispatched_trace_messages(
            &dispatched_raw_messages,
            &active_trace.messages,
            extra_tail_source,
        ));
        active_trace.dispatched_meta = Some(build_prompt_dispatched_meta(
            &effective_provider,
            &effective_model,
            session.stream_output,
            &preset.sampling,
            request_extras.as_ref(),
            fallback_retried,
        ));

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
            initial_local_vars: initial_local_vars_continue,
            local_vars,
            initial_global_vars: initial_global_vars_continue,
            global_vars,
            chat_metadata_update: chat_metadata_update_continue,
            chat_extra_updates: chat_extra_updates_continue,
            pending_storage_mutations: pending_storage_mutations_continue,
            next_history_window_anchor_node_id: assembled.next_history_window_anchor_node_id,
            lorebook_state,
            merged_regex,
            final_trace: active_trace,
            prompt_chars,
            reasoning_raw: reasoning_raw.clone(),
            latest_usage,
            ttft_ms,
            first_prose_ms,
            prompt_assemble_ms,
            script_ms,
            total_ms,
            gen_ms,
            continue_warning,
            user_cancelled,
            fallback_tool_calls: final_tool_calls.clone(),
            raw_fallback_text: new_raw.clone(),
        };

        if !user_cancelled {
            if let Some(dk) = adopted_world_dedup_key {
                self.set_pending_world_dedup_key(&turn_id, dk);
            }
        }

        if !user_cancelled && defer_output_preprocess && (spreset_output_active || !final_tool_calls.is_empty()) {
            let pending_token = new_protocol_id("pfin");
            let evicted = {
                let mut map = self
                    .pending_finalizations
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                let evicted_entry = if map.len() >= 8 {
                    map.iter()
                        .min_by_key(|(_, entry)| entry.created_at)
                        .map(|(k, _)| k.clone())
                        .and_then(|oldest| map.remove(&oldest))
                } else {
                    None
                };
                map.insert(
                    pending_token.clone(),
                    PendingFinalizationEntry {
                        session_id: session.id.clone(),
                        payload: PendingTurnFinalization::Continue(Box::new(pending_state)),
                        _flight_guard: flight_guard,
                        created_at: std::time::Instant::now(),
                    },
                );
                evicted_entry
            };
            drop(evicted);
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
        if user_cancelled && new_raw.trim().is_empty() && reasoning_raw.trim().is_empty() {
            emit_theater_event(
                event_bus,
                EventKind::OutputFinished,
                OperationStatus::Cancelled,
                json!({
                    "domain": "theater",
                    "event": "turn_cancelled",
                    "sessionId": &pending_state.session.id,
                    "turnId": &pending_state.turn_id,
                    "continued": true,
                    "partialSaved": false,
                }),
            );
            return Ok(json!({
                "session": Value::Null,
                "latestTurn": pending_state.target_node.stage_turn,
                "continued": true,
                "cancelled": true,
                "partialSaved": false,
            }));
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
        let sanitized_continue = sanitize_output(&new_raw, SanitizeProfile::MainTurnCommit);
        if let Some(proxy_err) = sanitized_continue.proxy_error {
            return Err(AppError::Api(proxy_err.user_message().to_string()));
        }
        if !sanitized_continue.stripped_artifacts.is_empty() {
            state.final_trace.applied_regex_names.push(format!(
                "输出净化 ({})",
                sanitized_continue.stripped_artifacts.join(", ")
            ));
        }
        let cleaned_new_raw = sanitized_continue.clean_text;
        let inline_new_thinking = sanitized_continue.thinking;
        let new_thinking = combine_thinking_texts(&state.reasoning_raw, inline_new_thinking.as_deref());
        let raw_final_thinking = combine_thinking_texts(
            state.existing_thinking.as_deref().unwrap_or(""),
            new_thinking.as_deref(),
        );
        let final_thinking = apply_reasoning_regex_opt(
            raw_final_thinking,
            &state.merged_regex,
            Some(&mut state.final_trace),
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
        )
        .with_stage_timings(
            state.first_prose_ms,
            state.prompt_assemble_ms,
            state.script_ms,
        );
        let merged_metrics = merge_turn_metrics(state.target_node.stage_turn.metrics.as_ref(), delta_metrics);

        let existing_raw = state
            .target_node
            .stage_turn
            .raw_output
            .as_deref()
            .unwrap_or(&state.existing_prose);
        let base_stat_data = state
            .target_node
            .stage_turn
            .stat_data
            .clone()
            .or_else(|| state.target_node.stat_data.clone())
            .or_else(|| resolve_branch_stat_data(&state.context_turns, &state.card));
        let (cleaned_new_mvu, next_stat_data, mvu_applied_ops) =
            apply_continue_mvu_update_if_present(
                existing_raw,
                &cleaned_new_raw,
                base_stat_data.as_ref(),
            );
        let cleaned_new_mvu_lower = cleaned_new_mvu.to_ascii_lowercase();
        let (cleaned_new_tbl, next_memory_tables, table_applied_ops) =
            if state.session.memory_table_enabled
                || cleaned_new_mvu_lower.contains("<memorytableupdate")
                || cleaned_new_mvu_lower.contains("<tableedit")
            {
                let base_tables = if state.branch_memory_tables.is_empty() {
                    default_theater_memory_tables()
                } else {
                    state.branch_memory_tables.clone()
                };
                let tbl_res = extract_and_apply_memory_table_updates(&cleaned_new_mvu, &base_tables);
                let mut total_ops = tbl_res.applied_ops;
                let mut latest_tables = tbl_res.updated_tables;
                if cleaned_new_mvu_lower.contains("<tableedit") {
                    let st_res = crate::service::performance::extract_and_apply_st_table_edit_updates(
                        &cleaned_new_mvu,
                        &latest_tables,
                    );
                    total_ops += st_res.applied_ops;
                    latest_tables = st_res.updated_tables;
                }
                (
                    tbl_res.cleaned_prose,
                    if total_ops > 0 {
                        Some(latest_tables)
                    } else {
                        None
                    },
                    total_ops,
                )
            } else {
                (strip_memory_table_tags(&cleaned_new_mvu), None, 0)
            };
        let merged_full_raw = merge_continued_structured_raw(existing_raw, &cleaned_new_raw);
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
        // Parse only the newly continued chunk (`cleaned_new_tbl`) into clean plain prose, then
        // merge with the node's existing clean display prose so `beats[].display_text` stays
        // canonical plain prose while `raw_output` preserves full raw structured markup.
        let existing_display_prose = extract_continue_existing_prose(&state.target_node, false);
        let (parsed_beats, parsed_sparks) = if cleaned_new_tbl.trim().is_empty() {
            (state.target_node.stage_turn.beats.clone(), Vec::new())
        } else {
            let (mut delta_beats, delta_sparks, rx_names, rx_warnings) =
                parse_direct_narrative_output(
                    &cleaned_new_tbl,
                    &state.card.name,
                    &state.voice_lang,
                    &state.merged_regex,
                );
            state.final_trace.applied_regex_names.extend(rx_names);
            state.final_trace.applied_regex_names.sort();
            state.final_trace.applied_regex_names.dedup();
            state.final_trace.warnings.extend(rx_warnings);
            if let Some(first_delta) = delta_beats.first_mut() {
                let merged_display = merge_continued_structured_raw(
                    &existing_display_prose,
                    &first_delta.display_text,
                );
                first_delta.display_text = merged_display;
                first_delta.speech_text = clean_opening_speech_text(&first_delta.display_text);
            }
            (delta_beats, delta_sparks)
        };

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
            user_attachments: state.target_node.stage_turn.user_attachments.clone(),
            beats: parsed_beats,
            suggested_actions: suggested_actions.clone(),
            background_path: state.target_node.stage_turn.background_path.clone(),
            cg_path: state.target_node.stage_turn.cg_path.clone(),
            cg_prompt: state.target_node.stage_turn.cg_prompt.clone(),
            inline_illustrations: state.target_node.stage_turn.inline_illustrations.clone(),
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
            let catalog_ref = &mut *catalog;
            let worldbooks_ref = &catalog_ref.worldbooks;
            let target = catalog_ref
                .sessions
                .get_mut(&state.session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{}' not found", state.session_id))
                })?;
            target.ensure_story_tree();
            let mut merged_local_vars =
                target.resolve_branch_variables(Some(state.turn_id.as_str()));
            for (k, v) in &state.local_vars {
                if state.initial_local_vars.get(k) != Some(v) {
                    merged_local_vars.insert(k.clone(), v.clone());
                }
            }
            for k in state.initial_local_vars.keys() {
                if !state.local_vars.contains_key(k) {
                    merged_local_vars.remove(k);
                }
            }
            let continue_parent_id = target
                .story_nodes
                .iter()
                .find(|n| n.id == state.turn_id)
                .and_then(|n| n.parent_id.clone());
            target.chat_metadata = match state.chat_metadata_update {
                Some(meta_patch) => meta_patch,
                None => target.resolve_branch_chat_metadata(Some(state.turn_id.as_str())),
            };
            if !state.chat_extra_updates.is_empty() {
                // During `continue`, no new user turn was added; avoid overwriting prior user
                // nodes' `extra.catgod_oracle` / `activeD0Chunks` snapshots.
                apply_continue_chat_extra_updates_preserving_oracle(
                    target,
                    &state.chat_extra_updates,
                );
            }
            if has_stale_empty_d0_catgod_ledger(&target.chat_metadata) {
                let active_entries = collect_active_lorebook_entries_for_session(
                    &state.card,
                    worldbooks_ref,
                    target,
                );
                if has_stale_empty_d0_catgod_ledger_for_hits(
                    &target.chat_metadata,
                    &state.final_trace.lorebook_hits,
                    &active_entries,
                ) {
                    invalidate_session_catgod_oracle_ledger(target);
                }
            }
            let effective_parent_chat_meta = target
                .path_node_refs(continue_parent_id.as_deref())
                .into_iter()
                .rev()
                .find_map(|n| n.chat_metadata.as_ref());
            let next_node_chat_meta = match effective_parent_chat_meta {
                Some(anc_meta) if *anc_meta == target.chat_metadata => None,
                Some(_) => Some(target.chat_metadata.clone()),
                None if !target.chat_metadata.is_empty() => Some(target.chat_metadata.clone()),
                None => None,
            };
            let mut prev_node_stat_data: Option<Value> = None;
            if let Some(node) = target.story_nodes.iter_mut().find(|n| n.id == state.turn_id) {
                prev_node_stat_data = node
                    .stage_turn
                    .stat_data
                    .clone()
                    .or_else(|| node.stat_data.clone());
                node.stage_turn = updated_turn.clone();
                node.stat_data = next_stat_data;
                if let Some(ref updated) = next_memory_tables {
                    node.memory_tables = Some(updated.clone());
                }
                node.variables = Some(merged_local_vars.clone());
                node.lorebook_state = (!state.lorebook_state.entries.is_empty()).then_some(state.lorebook_state);
                node.chat_metadata = next_node_chat_meta;
                node.content_revision = node.content_revision.saturating_add(1);
            }
            target.variables = merged_local_vars;
            if let Some(updated_tables) = next_memory_tables {
                target.memory_tables = updated_tables;
            }
            if state.next_history_window_anchor_node_id != target.history_window_anchor_node_id {
                target.set_branch_history_window_anchor(state.next_history_window_anchor_node_id);
            }
            if !state.user_cancelled {
                let comparison_kind = if target.last_prompt_trace.is_none() {
                    "initial"
                } else {
                    "continue"
                };
                state.final_trace.prefix_diff = Some(compute_prompt_prefix_diff(
                    target.last_prompt_trace.as_ref(),
                    &state.final_trace,
                    comparison_kind,
                ));
                target.last_prompt_trace = Some(state.final_trace.clone());
                let _ = super::universal_state::evaluate_offstage_agendas_on_turn_commit_with_prev_stat_data(
                    target,
                    &state.turn_id,
                    prev_node_stat_data.as_ref(),
                );
            }
            target.compact_redundant_node_chat_metadata();
            target.rebuild_active_turns();
            target.updated_at = now;
            let cloned = target.clone();
            if global_vars_changed {
                self.save_session_and_meta(&mut catalog, &state.session_id)?;
            } else {
                self.save_single_session(&mut catalog, &state.session_id)?;
            }
            cloned
        };

        // Flush deferred SPreset `storage_mutations` ONLY after the continued turn commits cleanly.
        if !state.user_cancelled && !state.pending_storage_mutations.is_empty() {
            let _ = self
                .apply_preset_storage_mutations(&state.preset_id, &state.pending_storage_mutations);
        }
        let staged_world_dedup_key = self.take_pending_world_dedup_key(&state.turn_id);
        if !state.user_cancelled && updated_session.world_inference_enabled {
            if let Some(dk) = staged_world_dedup_key {
                self.record_world_suppression_key(&state.session_id, dk);
            }
        }

        if !state.user_cancelled {
            self.spawn_post_turn_memory_maintenance(&updated_session, &state.turn_id, config, event_bus);
            self.spawn_post_turn_persona_analyzer(&updated_session, &state.turn_id, config, event_bus);
            self.spawn_post_turn_universal_status_refresh(&updated_session, &state.turn_id, config, event_bus);
            self.spawn_post_turn_auto_cg(&updated_session, &state.turn_id, config, event_bus);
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
            "session": serialize_session_for_ipc(&updated_session)?,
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
        self.finalize_pending_turn_with_script_ms(
            pending_token,
            processed_text,
            storage_mutations,
            None,
            config,
            repo,
            event_bus,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn finalize_pending_turn_with_script_ms(
        self: &Arc<Self>,
        pending_token: &str,
        processed_text: String,
        storage_mutations: &BTreeMap<String, Option<String>>,
        extra_script_ms: Option<u64>,
        config: &RuntimeConfig,
        repo: &Arc<dyn MemoryRepo>,
        event_bus: &EventBus,
    ) -> Result<Value> {
        self.evict_expired_pending_finalizations();
        let entry = self
            .pending_finalizations
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(pending_token)
            .ok_or_else(|| {
                AppError::NotFound(format!(
                    "Pending theater turn finalization '{pending_token}' not found or already finalized"
                ))
            })?;
        // Keep `entry._flight_guard` alive until commit completes so no concurrent turn/slash
        // command can race against finalization.
        let _flight_guard = entry._flight_guard;
        match entry.payload {
            PendingTurnFinalization::Send(mut state) => {
                // Merge `formatOutput` storage mutations on top of deferred `prepareRequest`
                // mutations so both flush atomically in chronological order upon commit.
                for (k, v) in storage_mutations {
                    state.pending_storage_mutations.insert(k.clone(), v.clone());
                }
                if let Some(extra_ms) = extra_script_ms {
                    state.script_ms = Some(state.script_ms.unwrap_or(0).saturating_add(extra_ms));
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
            PendingTurnFinalization::Continue(mut state) => {
                for (k, v) in storage_mutations {
                    state.pending_storage_mutations.insert(k.clone(), v.clone());
                }
                if let Some(extra_ms) = extra_script_ms {
                    state.script_ms = Some(state.script_ms.unwrap_or(0).saturating_add(extra_ms));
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

fn build_worldinfo_entries_loaded_payload(
    card: &CharacterCard,
    worldbooks: &[Worldbook],
    session: &TheaterSession,
    rendered_hits: &[crate::service::performance::prompt_assembler::RenderedLorebookHit],
) -> Value {
    let mut global_lore: Vec<Value> = Vec::new();
    let mut character_lore: Vec<Value> = Vec::new();
    let mut chat_lore: Vec<Value> = Vec::new();
    let persona_lore: Vec<Value> = Vec::new();

    let embedded_book_label = format!("{} · 内嵌世界书", card.name);

    let parse_uid = |id: &str, fallback_idx: usize| -> Value {
        if let Ok(num) = id.parse::<u64>() {
            return json!(num);
        }
        if let Some(rest) = id.strip_prefix("lore_") {
            if let Ok(num) = rest.parse::<u64>() {
                return json!(num);
            }
        }
        json!(fallback_idx)
    };

    let serialize_entry = |idx: usize,
                           book_name: &str,
                           entry: Option<&LorebookEntry>,
                           hit: &crate::service::performance::prompt_assembler::RenderedLorebookHit|
     -> Value {
        let uid = parse_uid(&hit.entry_id, idx);
        let keys = entry.map(|e| e.keys.clone()).unwrap_or_default();
        let secondary_keys = entry
            .map(|e| e.secondary_keys.clone())
            .unwrap_or_default();
        let constant = entry.is_some_and(|e| e.constant);
        let selective = entry.is_none_or(|e| e.selective);
        let order = entry.map(|e| e.order).unwrap_or(100);
        let role = entry.map(|e| e.role).unwrap_or(PromptRole::System);
        let position = match hit.position {
            crate::domain::stage::LorebookPosition::BeforeChar => 0,
            crate::domain::stage::LorebookPosition::AfterChar => 1,
            crate::domain::stage::LorebookPosition::ANTop => 2,
            crate::domain::stage::LorebookPosition::ANBottom => 3,
            crate::domain::stage::LorebookPosition::AtDepth => 4,
            crate::domain::stage::LorebookPosition::EMTop => 5,
            crate::domain::stage::LorebookPosition::EMBottom => 6,
            crate::domain::stage::LorebookPosition::Outlet => 7,
        };
        let role_num = match role {
            PromptRole::System => 0,
            PromptRole::User => 1,
            PromptRole::Assistant => 2,
        };
        json!({
            "uid": uid,
            "id": hit.entry_id,
            "world": book_name,
            "book": book_name,
            "comment": hit.entry_name,
            "name": hit.entry_name,
            "key": keys,
            "keys": keys,
            "keysecondary": secondary_keys,
            "content": hit.rendered_content,
            "constant": constant,
            "selective": selective,
            "order": order,
            "position": position,
            "depth": hit.depth,
            "role": role_num,
            "disable": false,
            "enabled": true,
        })
    };

    for (idx, hit) in rendered_hits.iter().enumerate() {
        // Skip internal Elaina synthetic injections (local gallery, persona dossier, universal state)
        // so card scripts only see real worldbook entries matching SillyTavern semantics.
        if hit.entry_id.starts_with("__elaina_") {
            continue;
        }
        if hit.worldbook_name == embedded_book_label || hit.worldbook_name == card.name {
            let entry = card
                .lorebook
                .iter()
                .find(|e| e.id == hit.entry_id)
                .or_else(|| card.lorebook.iter().find(|e| e.name == hit.entry_name));
            character_lore.push(serialize_entry(idx, &card.name, entry, hit));
            continue;
        }
        if let Some(wb) = worldbooks
            .iter()
            .find(|wb| wb.name == hit.worldbook_name || wb.id == hit.worldbook_name)
        {
            let entry = wb
                .entries
                .iter()
                .find(|e| e.id == hit.entry_id)
                .or_else(|| wb.entries.iter().find(|e| e.name == hit.entry_name));
            let serialized = serialize_entry(idx, &wb.name, entry, hit);
            if session.worldbook_ids.iter().any(|id| id == &wb.id) {
                chat_lore.push(serialized);
            } else if worldbook_matches_card_links(wb, card) {
                character_lore.push(serialized);
            } else if wb.enabled_globally {
                global_lore.push(serialized);
            } else {
                character_lore.push(serialized);
            }
        }
    }

    json!({
        "globalLore": global_lore,
        "characterLore": character_lore,
        "chatLore": chat_lore,
        "personaLore": persona_lore,
    })
}

fn collect_active_lorebook_entries_for_session(
    card: &CharacterCard,
    worldbooks: &[Worldbook],
    session: &TheaterSession,
) -> Vec<LorebookEntry> {
    let mut out = card.lorebook.clone();
    for wb in worldbooks {
        if wb.enabled_globally
            || session.worldbook_ids.iter().any(|id| id == &wb.id)
            || worldbook_matches_card_links(wb, card)
        {
            out.extend(wb.entries.iter().cloned());
        }
    }
    out
}

/// Remove stale `catgod_oracle` / ledger entries from session-global `chat_metadata`
/// on branch switch, rewind, delete, or edit.
fn invalidate_chat_metadata_catgod_oracle(chat_metadata: &mut serde_json::Map<String, Value>) {
    clear_catgod_oracle_ledger_from_metadata(chat_metadata);
    chat_metadata.remove("catgod_oracle");
}

/// Strip `catgod_oracle` / `activeD0Chunks` snapshots from `root_node_id` and all of its
/// descendant nodes in `session.story_nodes`.
fn strip_catgod_oracle_from_subtree(session: &mut TheaterSession, root_node_id: &str) {
    // If `root_node_id` has an elided (`None`) `chat_metadata` that inherits `catgod_oracle`
    // from an unedited strict ancestor, materialize a stripped copy onto `root_node_id` so
    // this edited subtree cannot inherit stale oracle state while unedited sibling branches
    // preserve their valid ancestor oracle state.
    let inherited_root_meta_needing_override: Option<serde_json::Map<String, Value>> = {
        let root_node = session.story_nodes.iter().find(|n| n.id == root_node_id);
        match root_node {
            Some(node) if node.chat_metadata.is_none() => session
                .path_node_refs(node.parent_id.as_deref())
                .into_iter()
                .rev()
                .find_map(|anc| anc.chat_metadata.as_ref())
                .filter(|anc_meta| anc_meta.contains_key("catgod_oracle"))
                .cloned(),
            _ => None,
        }
    };
    let mut affected = std::collections::HashSet::new();
    affected.insert(root_node_id.to_string());
    loop {
        let mut added = false;
        for n in &session.story_nodes {
            if !affected.contains(&n.id) {
                if let Some(ref pid) = n.parent_id {
                    if affected.contains(pid) {
                        affected.insert(n.id.clone());
                        added = true;
                    }
                }
            }
        }
        if !added {
            break;
        }
    }
    for n in &mut session.story_nodes {
        if affected.contains(&n.id) {
            strip_catgod_oracle_extra_from_map(&mut n.extra);
            strip_catgod_oracle_extra_from_map(&mut n.stage_turn.extra);
            if n.id == root_node_id {
                if let Some(mut stripped) = inherited_root_meta_needing_override.clone() {
                    invalidate_chat_metadata_catgod_oracle(&mut stripped);
                    n.chat_metadata = Some(stripped);
                }
            }
            if let Some(ref mut meta) = n.chat_metadata {
                invalidate_chat_metadata_catgod_oracle(meta);
            }
        }
    }
}

/// Apply `chat_extra_updates` during `continue` without overwriting prior user nodes'
/// `extra.catgod_oracle` / `activeD0Chunks` snapshots (Meowssiah FRP resolves `lastUserChatIdx`
/// to the previous user turn during continue).
fn apply_continue_chat_extra_updates_preserving_oracle(
    target: &mut TheaterSession,
    updates: &BTreeMap<String, serde_json::Map<String, Value>>,
) {
    let mut filtered = BTreeMap::new();
    for (turn_key, incoming) in updates {
        if turn_key == "__pending_user__" {
            continue;
        }
        if let Some(node_id) = turn_key.strip_prefix("user_") {
            if let Some(existing_node) = target.story_nodes.iter().find(|n| n.id == node_id) {
                let mut merged = incoming.clone();
                // Restore or strip oracle keys so continue never mutates prior user turn's ledger.
                for protected_key in ["catgod_oracle", "activeD0Chunks"] {
                    if let Some(prev_val) = existing_node.extra.get(protected_key) {
                        merged.insert(protected_key.to_string(), prev_val.clone());
                    } else {
                        merged.remove(protected_key);
                    }
                }
                filtered.insert(turn_key.clone(), merged);
            }
        } else {
            filtered.insert(turn_key.clone(), incoming.clone());
        }
    }
    if !filtered.is_empty() {
        apply_chat_extra_updates_to_session(target, &filtered);
    }
}

/// Find the byte span `(open_start, inner_start, inner_end, close_end)` of the first
/// `<tag>...</tag>` (case-insensitive) in `text`.
fn find_xml_tag_block(text: &str, tag: &str) -> Option<(usize, usize, usize, usize)> {
    let lower = text.to_ascii_lowercase();
    let open_needle = format!("<{tag}>");
    let close_needle = format!("</{tag}>");
    let open_start = lower.find(&open_needle)?;
    let inner_start = open_start + open_needle.len();
    let close_rel = lower[inner_start..].find(&close_needle)?;
    let inner_end = inner_start + close_rel;
    let close_end = inner_end + close_needle.len();
    Some((open_start, inner_start, inner_end, close_end))
}

/// Replace or append a trailing `<tag>...</tag>` block inside `trailing`.
fn replace_or_append_xml_block(trailing: &str, tag: &str, new_block: &str) -> String {
    if let Some((open_start, _, _, close_end)) = find_xml_tag_block(trailing, tag) {
        let mut out = String::with_capacity(trailing.len() + new_block.len());
        out.push_str(&trailing[..open_start]);
        out.push_str(new_block);
        out.push_str(&trailing[close_end..]);
        out
    } else if trailing.trim().is_empty() {
        format!("\n{new_block}")
    } else {
        format!("{}\n{new_block}", trailing.trim_end())
    }
}

/// Evaluate MVU updates during a `continue` turn. When `existing_raw` contains an unclosed
/// `<UpdateVariable>` / `<UpdateVariablevariable>` / `<JSONPatch>` opening tag (e.g. truncated by
/// max_tokens on the prior turn), splice that unclosed tail with `cleaned_new_raw` BEFORE running
/// `apply_mvu_update_if_present` so split patches execute cleanly and no raw JSON/closing tags
/// leak into displayed beats.
pub(super) fn apply_continue_mvu_update_if_present(
    existing_raw: &str,
    cleaned_new_raw: &str,
    base_stat_data: Option<&Value>,
) -> (String, Option<Value>, usize) {
    if let Some(unclosed_start) =
        crate::service::performance::mvu_engine::find_unclosed_mvu_open_start(existing_raw)
    {
        let unclosed_tail = &existing_raw[unclosed_start..];
        let trimmed_base = unclosed_tail.trim_end();
        let trimmed_add = cleaned_new_raw.trim_start_matches(['\r', '\n']);
        let dedup_merged = merge_continued_prose(unclosed_tail, cleaned_new_raw);
        let combined = if dedup_merged.len() < trimmed_base.len() + trimmed_add.len() {
            dedup_merged
        } else {
            format!("{unclosed_tail}{cleaned_new_raw}")
        };
        apply_mvu_update_if_present(&combined, base_stat_data)
    } else {
        apply_mvu_update_if_present(cleaned_new_raw, base_stat_data)
    }
}

/// Merge a continued chunk into an existing `raw_output`, handling structured SPreset
/// `<game>...</game>` + trailing `<options>`/`<summary>`/`<comment>` blocks cleanly
/// without concatenating duplicate `<game>` blocks.
pub(super) fn merge_continued_structured_raw(existing_raw: &str, new_raw: &str) -> String {
    let existing_lower = existing_raw.to_ascii_lowercase();
    let Some(last_close_game_start) = existing_lower.rfind("</game>") else {
        return merge_continued_prose(existing_raw, new_raw);
    };
    let before_close_game = &existing_raw[..last_close_game_start];
    let after_close_game = &existing_raw[last_close_game_start + "</game>".len()..];

    let (new_game_inner, new_trailing_source): (String, String) =
        if let Some((_, inner_start, inner_end, close_end)) = find_xml_tag_block(new_raw, "game") {
            let inner = new_raw[inner_start..inner_end].trim().to_string();
            let trailing = new_raw[close_end..].to_string();
            (inner, trailing)
        } else {
            // Plain continuation chunk that may still append trailing `<options>`/`<summary>`/`<comment>`.
            let mut prose = new_raw.to_string();
            let mut extracted_trailing = String::new();
            for aux_tag in ["options", "summary", "comment"] {
                if let Some((os, _, _, ce)) = find_xml_tag_block(&prose, aux_tag) {
                    if !extracted_trailing.is_empty() {
                        extracted_trailing.push('\n');
                    }
                    extracted_trailing.push_str(&prose[os..ce]);
                    let mut next_prose = String::with_capacity(prose.len());
                    next_prose.push_str(&prose[..os]);
                    next_prose.push_str(&prose[ce..]);
                    prose = next_prose;
                }
            }
            (prose.trim().to_string(), extracted_trailing)
        };

    let merged_game_body = if new_game_inner.is_empty() {
        before_close_game.trim_end().to_string()
    } else {
        let base_trimmed = before_close_game.trim_end();
        let combined = merge_continued_prose(base_trimmed, &new_game_inner);
        // When `merge_continued_prose` found no overlap and concatenated directly onto a complete
        // sentence inside `<game>`, separate paragraphs cleanly with a blank line if the new
        // chunk arrived as a full `<game>` block.
        if find_xml_tag_block(new_raw, "game").is_some()
            && combined.len() == base_trimmed.len() + new_game_inner.len()
            && !base_trimmed.is_empty()
            && matches!(
                base_trimmed.chars().last(),
                Some('。' | '！' | '？' | '”' | '」' | '』' | '.' | '!' | '?' | '"')
            )
        {
            format!("{base_trimmed}\n\n{new_game_inner}")
        } else {
            combined
        }
    };

    let mut merged_trailing = after_close_game.to_string();
    let mut leftover_new_trailing = new_trailing_source;
    for aux_tag in ["options", "summary", "comment"] {
        if let Some((os, _, _, ce)) = find_xml_tag_block(&leftover_new_trailing, aux_tag) {
            let block = leftover_new_trailing[os..ce].to_string();
            merged_trailing = replace_or_append_xml_block(&merged_trailing, aux_tag, &block);
            let mut next_leftover = String::with_capacity(leftover_new_trailing.len());
            next_leftover.push_str(&leftover_new_trailing[..os]);
            next_leftover.push_str(&leftover_new_trailing[ce..]);
            leftover_new_trailing = next_leftover;
        }
    }
    let extra_tail = leftover_new_trailing.trim();
    if !extra_tail.is_empty() {
        if merged_trailing.trim().is_empty() {
            merged_trailing = format!("\n{extra_tail}");
        } else {
            merged_trailing = format!("{}\n{extra_tail}", merged_trailing.trim_end());
        }
    }

    format!("{merged_game_body}\n</game>{merged_trailing}")
}

/// Compute effective generation duration (`gen_ms`) for TPS telemetry.
/// Gemini / Vertex AI / AI Studio relays buffer entire `functionCall` payloads server-side and
/// emit them in a single SSE frame ~170-330 ms before EOF, which would otherwise make `tps`
/// explode to 10,000+ tok/s. Falls back to `total_ms.max(1)` for single-frame tool calls or
/// buffered bursts (`raw_gen_ms < 400 && completion_tokens > 200 && total_ms > 2000`).
pub(super) fn resolve_effective_gen_ms(
    raw_gen_ms: u64,
    total_ms: u64,
    content_delta_chunks: usize,
    reasoning_delta_chunks: usize,
    tool_call_delta_chunks: usize,
    has_tool_calls: bool,
    latest_usage: Option<&Value>,
    fallback_output_chars: usize,
) -> u64 {
    if raw_gen_ms < 50 {
        return total_ms.max(1);
    }
    let total_streamed_chunks = content_delta_chunks
        .saturating_add(reasoning_delta_chunks)
        .saturating_add(tool_call_delta_chunks);
    if has_tool_calls && total_streamed_chunks <= 1 {
        return total_ms.max(1);
    }
    let completion_tokens = latest_usage
        .and_then(|u| {
            let raw_c = u
                .get("completion_tokens")
                .or_else(|| u.get("output_tokens"))
                .or_else(|| u.get("candidatesTokenCount"))
                .and_then(Value::as_u64);
            let thoughts = u
                .get("thoughtsTokenCount")
                .and_then(Value::as_u64)
                .unwrap_or(0);
            raw_c.map(|c| c.saturating_add(thoughts))
        })
        .unwrap_or_else(|| ((fallback_output_chars as f64) / 2.1).ceil() as u64);
    if raw_gen_ms < 400 && completion_tokens > 200 && total_ms > 2000 {
        return total_ms.max(1);
    }
    raw_gen_ms
}

/// Build an incremental `prose_delta` payload when both prose and thinking are pure
/// append-only extensions of the previous emitted snapshot, falling back to a full
/// replace (`"incremental": false`) on initial emit or `<think>` boundary rewrites.
pub(super) fn build_prose_delta_payload(
    session_id: &str,
    turn_id: &str,
    speaker_id: &str,
    is_first_emit: bool,
    prev_prose: &str,
    next_prose: &str,
    prev_thinking: Option<&str>,
    next_thinking: Option<&str>,
) -> Value {
    if !is_first_emit {
        let prev_t = prev_thinking.unwrap_or("");
        let next_t = next_thinking.unwrap_or("");
        let thinking_compatible = prev_thinking.is_none() || next_thinking.is_some();
        if thinking_compatible {
            if let (Some(delta_prose), Some(delta_think)) = (
                next_prose.strip_prefix(prev_prose),
                next_t.strip_prefix(prev_t),
            ) {
                return json!({
                    "domain": "theater",
                    "event": "prose_delta",
                    "sessionId": session_id,
                    "turnId": turn_id,
                    "speakerId": speaker_id,
                    "incremental": true,
                    "deltaText": delta_prose,
                    "thinkingDelta": delta_think,
                });
            }
        }
    }
    json!({
        "domain": "theater",
        "event": "prose_delta",
        "sessionId": session_id,
        "turnId": turn_id,
        "speakerId": speaker_id,
        "incremental": false,
        "displayText": next_prose,
        "thinkingText": next_thinking,
    })
}

/// Apply SillyTavern `RegexPlacement::Reasoning` scripts (placement = 6) to thinking/CoT text.
pub(super) fn apply_reasoning_regex_opt(
    thinking: Option<String>,
    scripts: &[RegexScript],
    trace: Option<&mut PromptAssemblyTrace>,
) -> Option<String> {
    let text = thinking?;
    if text.is_empty() {
        return Some(text);
    }
    let has_reasoning_scripts = scripts.iter().any(|s| {
        s.enabled
            && !s.find_regex.trim().is_empty()
            && s.placement.contains(&crate::domain::stage::RegexPlacement::Reasoning)
    });
    if !has_reasoning_scripts {
        return Some(text);
    }
    let rx = crate::service::performance::apply_regex_scripts(
        &text,
        scripts,
        crate::domain::stage::RegexPlacement::Reasoning,
        false,
    );
    if let Some(t) = trace {
        t.applied_regex_names.extend(rx.applied_names);
        t.applied_regex_names.sort();
        t.applied_regex_names.dedup();
        t.warnings.extend(rx.warnings);
    }
    if rx.output.trim().is_empty() {
        None
    } else {
        Some(rx.output)
    }
}

/// Deterministically strip status panels, HTML/CSS/JS widgets, protocol XML tags, and fenced
/// code/card blocks before flowing a Theater exchange back into companion main memory.
pub(super) fn purify_flowback_text(raw: &str, max_chars: usize) -> String {
    static WIDGET_BLOCK_PATTERNS: std::sync::OnceLock<Vec<regex::Regex>> =
        std::sync::OnceLock::new();
    static FENCED_CODE_RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    static ANY_TAG_RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    static MULTI_WS_RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();

    // 1. Strip status panels & box-drawing stat cards first.
    let mut cleaned = strip_status_blocks_for_prompt(raw);

    // 2. Strip HTML/CSS/SVG/iframe/table/details widgets & RP protocol blocks with their bodies.
    let block_patterns = WIDGET_BLOCK_PATTERNS.get_or_init(|| {
        [
            r"(?is)<style(?:\s[^>]*)?>[\s\S]*?</style>",
            r"(?is)<script(?:\s[^>]*)?>[\s\S]*?</script>",
            r"(?is)<svg(?:\s[^>]*)?>[\s\S]*?</svg>",
            r"(?is)<iframe(?:\s[^>]*)?>[\s\S]*?</iframe>",
            r"(?is)<details(?:\s[^>]*)?>[\s\S]*?</details>",
            r"(?is)<table(?:\s[^>]*)?>[\s\S]*?</table>",
            r"(?is)<(?:options|choices|sparks|ta_choices|tw_choices|status_bar|status_panel|updatevariable|memorytableupdate|think|think_nya|inner_cot|plot_cot|cot|summary_nya|after_nya|recap)(?:\s[^>]*)?>[\s\S]*?</(?:options|choices|sparks|ta_choices|tw_choices|status_bar|status_panel|updatevariable|memorytableupdate|think|think_nya|inner_cot|plot_cot|cot|summary_nya|after_nya|recap)>",
        ]
        .iter()
        .filter_map(|p| regex::Regex::new(p).ok())
        .collect()
    });
    for re in block_patterns {
        cleaned = re.replace_all(&cleaned, "").into_owned();
    }

    // 3. Strip fenced code/HTML/JSON blocks (card widgets often ship inside ```html / ``` blocks).
    let fenced_re = FENCED_CODE_RE.get_or_init(|| {
        regex::Regex::new(r"(?is)```[^\r\n`]*\r?\n[\s\S]*?(?:```|$)")
            .expect("valid flowback fenced regex")
    });
    cleaned = fenced_re.replace_all(&cleaned, "").into_owned();

    // 4. Strip remaining HTML/XML tags (`<div ...>`, `<stage .../>`, `<StatusPlaceHolderImpl/>`, etc.).
    let tag_re =
        ANY_TAG_RE.get_or_init(|| regex::Regex::new(r"(?s)<[^>]+>").expect("valid tag strip regex"));
    cleaned = tag_re.replace_all(&cleaned, "").into_owned();

    // 5. Decode common HTML entities and collapse whitespace.
    cleaned = cleaned
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'");
    let ws_re = MULTI_WS_RE
        .get_or_init(|| regex::Regex::new(r"[ \t\r\n]+").expect("valid ws collapse regex"));
    let collapsed = ws_re.replace_all(&cleaned, " ").trim().to_string();
    if collapsed.is_empty() {
        return String::new();
    }

    // 6. Clean UTF-8 char-bounded truncation (prefer sentence boundary when near the cap).
    let char_count = collapsed.chars().count();
    if char_count <= max_chars {
        return collapsed;
    }
    let truncated: String = collapsed.chars().take(max_chars).collect();
    let min_keep = max_chars / 2;
    if let Some((byte_idx, ch)) = truncated
        .char_indices()
        .rev()
        .find(|(_, c)| matches!(c, '。' | '！' | '？' | '.' | '!' | '?'))
    {
        let end = byte_idx + ch.len_utf8();
        if truncated[..end].chars().count() >= min_keep {
            return truncated[..end].trim().to_string();
        }
    }
    format!("{}…", truncated.trim_end())
}

/// Build a purified, RP-framed `(user_text, stage_summary)` exchange for companion main-memory
/// flowback so fictional HTML widgets, status tables, and raw card tags never pollute main memory
/// or handbook entries. Returns `None` if no narrative content remains after purification.
pub(super) fn build_purified_flowback_exchange(
    user_text: &str,
    beats: &[StageBeat],
    card_name: &str,
) -> Option<(String, String)> {
    let clean_stage = beats
        .iter()
        .filter_map(|b| {
            let body = purify_flowback_text(&b.display_text, 280);
            if body.is_empty() {
                None
            } else {
                Some(format!("{}: {body}", b.speaker_id.trim()))
            }
        })
        .collect::<Vec<_>>()
        .join(" ");
    let clean_stage = purify_flowback_text(&clean_stage, 420);
    if clean_stage.is_empty() {
        return None;
    }
    let clean_user = purify_flowback_text(user_text, 240);
    let card_label = card_name.trim();
    let framed_user = if clean_user.is_empty() {
        format!("[剧场共同经历·虚构演绎 · {card_label}]")
    } else {
        format!("[剧场共同经历·虚构演绎 · {card_label}] {clean_user}")
    };
    let framed_stage = format!(
        "[剧场共同经历·虚构演绎 · {card_label}（仅作剧场回忆参考，非现实事实）] {clean_stage}"
    );
    Some((framed_user, framed_stage))
}

#[cfg(test)]
mod turn_engine_wave_tests {
    use super::*;

    #[test]
    fn incremental_prose_delta_sends_deltas_and_falls_back_on_reset() {
        let first = build_prose_delta_payload(
            "s1",
            "t1",
            "Elaina",
            true,
            "",
            "第一段",
            None,
            Some("思考1"),
        );
        assert_eq!(first["incremental"], json!(false));
        assert_eq!(first["displayText"], json!("第一段"));
        assert_eq!(first["thinkingText"], json!("思考1"));

        let second = build_prose_delta_payload(
            "s1",
            "t1",
            "Elaina",
            false,
            "第一段",
            "第一段第二段",
            Some("思考1"),
            Some("思考1思考2"),
        );
        assert_eq!(second["incremental"], json!(true));
        assert_eq!(second["deltaText"], json!("第二段"));
        assert_eq!(second["thinkingDelta"], json!("思考2"));
        assert!(second.get("displayText").is_none());

        let reset = build_prose_delta_payload(
            "s1",
            "t1",
            "Elaina",
            false,
            "第一段第二段",
            "重写后的正文",
            Some("思考1思考2"),
            Some("思考1思考2"),
        );
        assert_eq!(reset["incremental"], json!(false));
        assert_eq!(reset["displayText"], json!("重写后的正文"));
    }

    #[test]
    fn reasoning_regex_transforms_thinking_text() {
        let script = RegexScript {
            id: "rx_reason".into(),
            name: "Clean Reasoning".into(),
            enabled: true,
            find_regex: "/SECRET/g".into(),
            replace_string: "[REDACTED]".into(),
            placement: vec![crate::domain::stage::RegexPlacement::Reasoning],
            markdown_only: false,
            prompt_only: false,
            run_on_edit: false,
            min_depth: None,
            max_depth: None,
            trim_strings: Vec::new(),
            substitute_regex: 0,
        };
        let out = apply_reasoning_regex_opt(
            Some("step 1: SECRET token".into()),
            &[script],
            None,
        );
        assert_eq!(out.as_deref(), Some("step 1: [REDACTED] token"));
    }

    #[test]
    fn delete_node_removes_emptied_grand_chronicle_and_prunes_persona_dossier_and_rewind_rebuilds() {
        let root = std::env::temp_dir().join(format!(
            "elaina_turn_wave_test_{}",
            new_protocol_id("t")
        ));
        let mgr = TheaterManager::new(&root);
        let mut card: CharacterCard = serde_json::from_value(json!({
            "id": "card_wave",
            "name": "Wave卡",
            "description": "d",
            "firstMes": "开篇"
        }))
        .unwrap();
        card = mgr.save_authored_card(card, None).unwrap();
        let sess = mgr.create_session(&card.id, None, None).unwrap();
        let root_node_id = sess.active_leaf_id.clone().unwrap();

        {
            let mut cat = mgr.lock_catalog();
            let s = cat.sessions.get_mut(&sess.id).unwrap();
            let mut root_vars = BTreeMap::new();
            root_vars.insert("mood".into(), "calm".into());
            s.story_nodes[0].variables = Some(root_vars);

            let mut branch_turn = s.story_nodes[0].stage_turn.clone();
            branch_turn.id = "node_branch".into();
            let mut branch_vars = BTreeMap::new();
            branch_vars.insert("mood".into(), "angry".into());
            s.story_nodes.push(TheaterStoryNode {
                id: "node_branch".into(),
                parent_id: Some(root_node_id.clone()),
                user_input: Some("分支输入".into()),
                user_attachments: Vec::new(),
                stage_turn: branch_turn,
                stat_data: None,
                memory_tables: None,
                variables: Some(branch_vars),
                lorebook_state: None,
                chat_metadata: None,
                extra: serde_json::Map::new(),
                content_revision: 0,
                created_at: Utc::now().to_rfc3339(),
            });
            s.active_leaf_id = Some("node_branch".into());
            s.chronicles.push(TheaterChronicleEntry {
                id: "grand_branch".into(),
                tier: "grand".into(),
                title: "分支大总结".into(),
                content: "仅属被删分支".into(),
                start_chapter: 2,
                end_chapter: 2,
                covered_node_ids: vec!["node_branch".into()],
                hide_covered_turns: true,
                enabled: true,
                created_at: Utc::now().to_rfc3339(),
            });
            s.chronicles.push(TheaterChronicleEntry {
                id: "grand_global".into(),
                tier: "grand".into(),
                title: "手工全局大总结".into(),
                content: "本来就是全局".into(),
                start_chapter: 0,
                end_chapter: 0,
                covered_node_ids: Vec::new(),
                hide_covered_turns: false,
                enabled: true,
                created_at: Utc::now().to_rfc3339(),
            });
            s.branch_persona_dossiers
                .insert("node_branch".into(), TheaterBranchPersonaState::default());
            s.rebuild_active_turns();
            mgr.save_single_session(&mut cat, &sess.id).unwrap();
        }

        // 1. Rewind to root (keep 1 turn = root stage turn) must prune discarded `node_branch`,
        //    rollback variables, drop emptied `grand_branch` (keeping `grand_global`), and prune
        //    `branch_persona_dossiers["node_branch"]`.
        let rewound = mgr.rewind_to_turn(&sess.id, 1).unwrap();
        assert_eq!(rewound.active_leaf_id.as_deref(), Some(root_node_id.as_str()));
        assert_eq!(rewound.variables.get("mood").map(String::as_str), Some("calm"));
        assert!(!rewound.story_nodes.iter().any(|n| n.id == "node_branch"));
        assert!(!rewound.chronicles.iter().any(|c| c.id == "grand_branch"));
        assert!(rewound.chronicles.iter().any(|c| c.id == "grand_global"));
        assert!(!rewound.branch_persona_dossiers.contains_key("node_branch"));

        // 2. Add a fresh branch node and verify `delete_node_with_mode` also removes emptied
        //    `grand_branch_2` while keeping `grand_global` and prunes `branch_persona_dossiers`.
        {
            let mut cat = mgr.lock_catalog();
            let s = cat.sessions.get_mut(&sess.id).unwrap();
            let mut branch_turn = s.story_nodes[0].stage_turn.clone();
            branch_turn.id = "node_branch_2".into();
            s.story_nodes.push(TheaterStoryNode {
                id: "node_branch_2".into(),
                parent_id: Some(root_node_id.clone()),
                user_input: Some("新分支输入".into()),
                user_attachments: Vec::new(),
                stage_turn: branch_turn,
                stat_data: None,
                memory_tables: None,
                variables: None,
                lorebook_state: None,
                chat_metadata: None,
                extra: serde_json::Map::new(),
                content_revision: 0,
                created_at: Utc::now().to_rfc3339(),
            });
            s.active_leaf_id = Some("node_branch_2".into());
            s.chronicles.push(TheaterChronicleEntry {
                id: "grand_branch_2".into(),
                tier: "grand".into(),
                title: "新分支大总结".into(),
                content: "仅属被删分支2".into(),
                start_chapter: 2,
                end_chapter: 2,
                covered_node_ids: vec!["node_branch_2".into()],
                hide_covered_turns: true,
                enabled: true,
                created_at: Utc::now().to_rfc3339(),
            });
            s.branch_persona_dossiers
                .insert("node_branch_2".into(), TheaterBranchPersonaState::default());
            s.rebuild_active_turns();
            mgr.save_single_session(&mut cat, &sess.id).unwrap();
        }
        let after_del = mgr
            .delete_node_with_mode(&sess.id, "node_branch_2", "prune")
            .unwrap();
        assert!(!after_del.chronicles.iter().any(|c| c.id == "grand_branch_2"));
        assert!(after_del.chronicles.iter().any(|c| c.id == "grand_global"));
        assert!(!after_del.branch_persona_dossiers.contains_key("node_branch_2"));

        // 3. Rewinding with `keep_turns == 0` must prune ALL `story_nodes` so subsequent
        //    `ensure_story_tree()` NEVER resurrects old nodes.
        let mut wiped = mgr.rewind_to_turn(&sess.id, 0).unwrap();
        assert!(wiped.story_nodes.is_empty());
        assert!(wiped.turns.is_empty());
        assert_eq!(wiped.active_leaf_id, None);
        assert!(wiped.chronicles.is_empty());
        wiped.ensure_story_tree();
        assert!(wiped.story_nodes.is_empty());
        assert_eq!(wiped.active_leaf_id, None);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn flowback_purifier_strips_html_css_status_and_wraps_rp_context() {
        let dirty_beat = StageBeat {
            schema_id: STAGE_BEAT_SCHEMA_ID.into(),
            sequence: 1,
            surface: StageSurface::Theater,
            speaker_id: "伊蕾娜".into(),
            display_text: "<style>.card{color:red;}</style><div class=\"panel\"><b>HP: 999</b></div>\n雨滴敲打着旅店木窗，她合上手中的旅行日记。\n[STATUS]\n好感: 99\n金币: 5000\n[/STATUS]\n<options><opt>A</opt></options><StatusPlaceHolderImpl/>".into(),
            speech_text: String::new(),
            speech_language: "zh".into(),
            emotion: "calm".into(),
            motion: "none".into(),
            posture: None,
            pause_after_ms: 0,
            presence_level: PresenceLevel::L3Dialogue,
            camera: None,
            scene_directive: None,
            final_beat: true,
        };
        let (framed_user, framed_stage) = build_purified_flowback_exchange(
            "推门坐到壁炉边。<script>alert(1)</script>",
            &[dirty_beat],
            "魔女旅途",
        )
        .expect("non-empty purified flowback");
        assert!(framed_user.starts_with("[剧场共同经历·虚构演绎"));
        assert!(framed_user.contains("推门坐到壁炉边"));
        assert!(!framed_user.contains("<script>"));
        assert!(framed_stage.starts_with("[剧场共同经历·虚构演绎"));
        assert!(framed_stage.contains("雨滴敲打着旅店木窗"));
        assert!(!framed_stage.contains("color:red"));
        assert!(!framed_stage.contains("好感: 99"));
        assert!(!framed_stage.contains("<options>"));
        assert!(!framed_stage.contains("StatusPlaceHolderImpl"));

        // Pure widget/status output produces None (nothing written to companion memory).
        let widget_only = StageBeat {
            schema_id: STAGE_BEAT_SCHEMA_ID.into(),
            sequence: 1,
            surface: StageSurface::Theater,
            speaker_id: "系统".into(),
            display_text: "<style>.x{}</style>[STATUS]\nHP: 100\n[/STATUS]<StatusPlaceHolderImpl/>".into(),
            speech_text: String::new(),
            speech_language: "zh".into(),
            emotion: "calm".into(),
            motion: "none".into(),
            posture: None,
            pause_after_ms: 0,
            presence_level: PresenceLevel::L3Dialogue,
            camera: None,
            scene_directive: None,
            final_beat: true,
        };
        assert!(build_purified_flowback_exchange("查看状态", &[widget_only], "测试卡").is_none());
    }

    #[test]
    fn branch_switch_resets_vars_and_tables_when_target_branch_has_none_and_delete_prunes_hidden_turns() {
        let root = std::env::temp_dir().join(format!(
            "elaina_branch_pure_test_{}",
            new_protocol_id("t")
        ));
        let mgr = TheaterManager::new(&root);
        let mut card: CharacterCard = serde_json::from_value(json!({
            "id": "card_branch_pure",
            "name": "纯分支卡",
            "description": "d",
            "firstMes": "主开场"
        }))
        .unwrap();
        card = mgr.save_authored_card(card, None).unwrap();
        let sess = mgr.create_session(&card.id, None, None).unwrap();
        let root_node_id = sess.active_leaf_id.clone().unwrap();

        {
            let mut cat = mgr.lock_catalog();
            let s = cat.sessions.get_mut(&sess.id).unwrap();
            // Simulate legacy/uninitialized root (variables: None, memory_tables: None) +
            // alternate root with None + mutated child branch on root 0.
            s.story_nodes[0].variables = None;
            s.story_nodes[0].memory_tables = None;

            let mut child_turn = s.story_nodes[0].stage_turn.clone();
            child_turn.id = "node_branch_a".into();
            let mut vars_a = BTreeMap::new();
            vars_a.insert("secret_flag".into(), "leaked".into());
            let mut tables_a = default_theater_memory_tables();
            tables_a[0].rows.push(vec!["分支A事件".into()]);
            s.story_nodes.push(TheaterStoryNode {
                id: "node_branch_a".into(),
                parent_id: Some(root_node_id.clone()),
                user_input: Some("进入分支A".into()),
                user_attachments: Vec::new(),
                stage_turn: child_turn,
                stat_data: None,
                memory_tables: Some(tables_a),
                variables: Some(vars_a),
                lorebook_state: None,
                chat_metadata: None,
                extra: serde_json::Map::new(),
                content_revision: 0,
                created_at: Utc::now().to_rfc3339(),
            });
            s.hidden_turn_ids.push("node_branch_a".into());
            s.hidden_turn_ids.push("user_node_branch_a".into());
            s.active_leaf_id = Some("node_branch_a".into());
            s.memory_table_enabled = true;
            s.rebuild_active_turns();
            assert_eq!(s.variables.get("secret_flag").map(String::as_str), Some("leaked"));
            assert!(!s.memory_tables[0].rows.is_empty());
            mgr.save_single_session(&mut cat, &sess.id).unwrap();
        }

        // Switching back to root (whose ancestor path has variables=None & memory_tables=None)
        // MUST reset `variables` to empty and `memory_tables` to fresh defaults (zero leak!).
        let on_root = mgr.select_node(&sess.id, &root_node_id, false).unwrap();
        assert!(
            on_root.variables.is_empty(),
            "root branch must not inherit abandoned branch variables: {:?}",
            on_root.variables
        );
        assert!(
            on_root.memory_tables.iter().all(|t| t.rows.is_empty()),
            "root branch must not inherit abandoned branch memory_tables"
        );
        assert!(on_root.resolve_branch_variables(Some(&root_node_id)).is_empty());

        // Deleting `node_branch_a` MUST prune both `node_branch_a` and `user_node_branch_a` from `hidden_turn_ids`.
        let after_del = mgr
            .delete_node_with_mode(&sess.id, "node_branch_a", "prune")
            .unwrap();
        assert!(
            after_del.hidden_turn_ids.is_empty(),
            "deleted node turn IDs must be pruned from hidden_turn_ids: {:?}",
            after_del.hidden_turn_ids
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn recent_history_attachment_window_limits_to_latest_two_turns_and_guest_bios_skip_primary() {
        let now = Utc::now().to_rfc3339();
        let make_user_and_stage = |idx: usize, rel: &str| -> [TheaterTurn; 2] {
            [
                TheaterTurn {
                    id: format!("user_n{idx}"),
                    role: "user".into(),
                    user_input: Some(format!("第{idx}轮")),
                    user_attachments: vec![rel.to_string()],
                    beats: Vec::new(),
                    suggested_actions: Vec::new(),
                    background_path: None,
                    cg_path: None,
                    cg_prompt: None,
                    inline_illustrations: Vec::new(),
                    thinking_text: None,
                    metrics: None,
                    stat_data: None,
                    raw_output: None,
                    extra: serde_json::Map::new(),
                    created_at: now.clone(),
                },
                TheaterTurn {
                    id: format!("n{idx}"),
                    role: "stage".into(),
                    user_input: None,
                    user_attachments: Vec::new(),
                    beats: vec![StageBeat {
                        schema_id: STAGE_BEAT_SCHEMA_ID.into(),
                        sequence: 1,
                        surface: StageSurface::Theater,
                        speaker_id: "Elaina".into(),
                        display_text: format!("回应{idx}"),
                        speech_text: String::new(),
                        speech_language: "zh".into(),
                        emotion: "calm".into(),
                        motion: "none".into(),
                        posture: None,
                        pause_after_ms: 0,
                        presence_level: PresenceLevel::L3Dialogue,
                        camera: None,
                        scene_directive: None,
                        final_beat: true,
                    }],
                    suggested_actions: Vec::new(),
                    background_path: None,
                    cg_path: None,
                    cg_prompt: None,
                    inline_illustrations: Vec::new(),
                    thinking_text: None,
                    metrics: None,
                    stat_data: None,
                    raw_output: None,
                    extra: serde_json::Map::new(),
                    created_at: now.clone(),
                },
            ]
        };
        let mut turns = Vec::new();
        turns.extend(make_user_and_stage(0, "Attachments/s/old0.png"));
        turns.extend(make_user_and_stage(1, "Attachments/s/recent1.png"));
        turns.extend(make_user_and_stage(2, "Attachments/s/recent2.png"));

        let mut loaded_paths = Vec::new();
        let pairs = turns_to_history_pairs_with_attachments(&turns, false, |p| {
            loaded_paths.push(p.to_string());
            Some(format!("data:image/png;base64,MOCK_{p}"))
        });
        assert_eq!(pairs.len(), 3);
        assert!(
            pairs[0].attachments.is_empty(),
            "older turn beyond latest 2 must NOT load disk attachments"
        );
        assert_eq!(
            pairs[1].attachments,
            vec!["data:image/png;base64,MOCK_Attachments/s/recent1.png"]
        );
        assert_eq!(
            pairs[2].attachments,
            vec!["data:image/png;base64,MOCK_Attachments/s/recent2.png"]
        );
        assert_eq!(
            loaded_paths,
            vec!["Attachments/s/recent1.png", "Attachments/s/recent2.png"]
        );

        // Verify `collect_guest_character_bios` skips primary card, deduplicates, and caps at 3.
        let root = std::env::temp_dir().join(format!(
            "elaina_guest_bios_test_{}",
            new_protocol_id("t")
        ));
        let mgr = TheaterManager::new(&root);
        let mk_card = |id: &str, name: &str, desc: &str| -> CharacterCard {
            serde_json::from_value(json!({
                "id": id,
                "name": name,
                "description": desc,
                "personality": format!("{name}性格"),
                "firstMes": "你好"
            }))
            .unwrap()
        };
        let primary = mgr.save_authored_card(mk_card("c_main", "主卡角色", "主卡设定"), None).unwrap();
        let g1 = mgr.save_authored_card(mk_card("c_g1", "客串一", "一号设定"), None).unwrap();
        let g2 = mgr.save_authored_card(mk_card("c_g2", "客串二", "二号设定"), None).unwrap();
        let g3 = mgr.save_authored_card(mk_card("c_g3", "客串三", "三号设定"), None).unwrap();
        let g4 = mgr.save_authored_card(mk_card("c_g4", "客串四", "四号设定"), None).unwrap();
        let mut sess = mgr.create_session(&primary.id, None, None).unwrap();
        sess.guest_card_ids = vec![
            primary.id.clone(),
            g1.id.clone(),
            g1.id.clone(),
            g2.id.clone(),
            g3.id.clone(),
            g4.id.clone(),
        ];
        let bios = {
            let mut cat = mgr.lock_catalog();
            collect_guest_character_bios(&mut cat, &sess)
        };
        assert_eq!(bios.len(), 3);
        assert_eq!(bios[0].0, "客串一");
        assert!(bios[0].1.contains("一号设定") && bios[0].1.contains("客串一性格"));
        assert_eq!(bios[1].0, "客串二");
        assert_eq!(bios[2].0, "客串三");

        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn prepare_turn_request_with_extras_strips_images_for_spreset_while_caching_multimodal() {
        let root = std::env::temp_dir().join(format!(
            "elaina_spreset_mm_prep_{}",
            new_protocol_id("t")
        ));
        let mgr = Arc::new(TheaterManager::new(&root));
        let sess = mgr
            .create_session(BUILTIN_ELAINA_CARD_ID, Some("SPresetMM"), None)
            .unwrap();
        {
            let mut cat = mgr.lock_catalog();
            if let Some(p) = cat.presets.first_mut() {
                p.spreset_enabled = true;
            }
            let first_preset_id = cat.presets.first().map(|p| p.id.clone());
            if let Some(s) = cat.sessions.get_mut(&sess.id) {
                s.preset_id = first_preset_id;
            }
            mgr.save_catalog(&mut cat).unwrap();
        }

        let config = RuntimeConfig::default();
        let embedder = LocalE5Embedder::new();
        let repo: Arc<dyn MemoryRepo> = Arc::new(
            crate::infra::database::sqlite_memory::SqliteMemoryRepository::open_in_memory()
                .unwrap(),
        );
        let tiny_png = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=".to_string();
        let roll_hint = "[掷骰检定 @D0] 1d20 → [19] = 19".to_string();

        let prepared = mgr
            .prepare_turn_request_with_extras(
                &sess.id,
                "normal",
                "看看这张地图",
                None,
                None,
                None,
                Some(vec![tiny_png.clone()]),
                Some(vec![roll_hint]),
                &config,
                embedder,
                &repo,
            )
            .await
            .unwrap();

        // 1. Returned `request.messages` for SPreset JS MUST have plain String content (no array!).
        let req_msgs = prepared["request"]["messages"].as_array().unwrap();
        for msg in req_msgs {
            assert!(
                msg["content"].is_string(),
                "SPreset-active prepare_turn_request must strip multimodal arrays to String: {msg}"
            );
        }
        assert!(req_msgs
            .iter()
            .any(|m| m["content"].as_str().unwrap_or("").contains("1d20 → [19] = 19")));

        // 2. CachedPreparedTurn MUST retain the intact multimodal image_url block for re-attach!
        let token = prepared["prepareToken"].as_str().unwrap();
        let expected_fp = {
            let mut cat = mgr.lock_catalog();
            let s = cat.sessions.get_cloned(&sess.id).unwrap();
            let card = cat.cards.get_cloned(&s.card_id).unwrap();
            let preset = resolve_effective_preset(&cat, &s, &card);
            let wbs = collect_active_worldbooks(&cat, &s, Some(&card));
            let (prov, model) = resolve_session_route_for_fingerprint(&s, &config);
            compute_prepared_turn_context_fingerprint(&card, &preset, &wbs, prov, model, "看看这张地图")
        };
        let cached = mgr
            .take_prepared_turn(token, &sess.id, "normal", sess.active_leaf_id.as_deref(), &expected_fp)
            .expect("cached prepared turn present");
        let mut simulated_spreset_out = req_msgs.clone();
        let reattached =
            crate::service::performance::prompt_assembler::reattach_multimodal_images_after_spreset(
                &mut simulated_spreset_out,
                &cached.assembled.messages,
            );
        assert_eq!(reattached, 1);
        let has_img = simulated_spreset_out.iter().any(|m| {
            m["content"].as_array().is_some_and(|parts| {
                parts
                    .iter()
                    .any(|p| p.pointer("/image_url/url").and_then(Value::as_str) == Some(tiny_png.as_str()))
            })
        });
        assert!(has_img, "re-attached messages must carry original data:image/png URL");

        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn prepare_turn_strips_images_for_non_spreset_session_scripts_and_emits_full_sampling_and_numeric_injection_position() {
        let root = std::env::temp_dir().join(format!(
            "elaina_session_scripts_prep_{}",
            new_protocol_id("t")
        ));
        let mgr = Arc::new(TheaterManager::new(&root));
        let sess = mgr
            .create_session(BUILTIN_ELAINA_CARD_ID, Some("SessionScripts"), None)
            .unwrap();
        {
            let mut cat = mgr.lock_catalog();
            if let Some(p) = cat.presets.first_mut() {
                p.spreset_enabled = false;
                p.tavern_helper_scripts.push(crate::domain::stage::TavernHelperScript {
                    id: "th_post".into(),
                    name: "消息后处理".into(),
                    content: "console.log('ready');".into(),
                    info: String::new(),
                    enabled: true,
                    buttons: Vec::new(),
                    data_json: None,
                });
                p.sampling.max_tokens = Some(4096);
                p.sampling.temperature = Some(0.85);
                p.sampling.top_p = Some(0.92);
                p.sampling.top_k = Some(40);
                p.sampling.frequency_penalty = Some(0.15);
                p.sampling.presence_penalty = Some(0.25);
                p.sampling.repetition_penalty = Some(1.07);
                p.sampling.min_p = Some(0.05);
                p.sampling.stop = vec!["</game>".into()];
                p.sampling.reasoning_effort = Some("HIGH".into());
                p.prompts.push(crate::domain::stage::PromptBlock {
                    id: "blk_in_chat".into(),
                    identifier: "custom_in_chat".into(),
                    name: "InChatTest".into(),
                    role: PromptRole::System,
                    content: "hello".into(),
                    enabled: true,
                    marker: false,
                    injection_position: crate::domain::stage::InjectionPosition::InChat,
                    injection_depth: 2,
                    injection_order: 100,
                    forbid_overrides: false,
                });
            }
            let first_preset_id = cat.presets.first().map(|p| p.id.clone());
            if let Some(s) = cat.sessions.get_mut(&sess.id) {
                s.preset_id = first_preset_id;
            }
            mgr.save_catalog(&mut cat).unwrap();
        }

        let config = RuntimeConfig::default();
        let embedder = LocalE5Embedder::new();
        let repo: Arc<dyn MemoryRepo> = Arc::new(
            crate::infra::database::sqlite_memory::SqliteMemoryRepository::open_in_memory()
                .unwrap(),
        );
        let tiny_png = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=".to_string();

        let prepared = mgr
            .prepare_turn_request_with_extras(
                &sess.id,
                "normal",
                "看看这张图",
                None,
                None,
                None,
                Some(vec![tiny_png]),
                None,
                &config,
                embedder,
                &repo,
            )
            .await
            .unwrap();

        // 1. Non-SPreset preset with enabled tavern_helper_scripts MUST strip multimodal arrays.
        for msg in prepared["request"]["messages"].as_array().unwrap() {
            assert!(
                msg["content"].is_string(),
                "hasSessionScripts must strip multimodal arrays to plain String: {msg}"
            );
        }

        // 2. Full sampling fields must be present in `request`.
        let req = &prepared["request"];
        assert_eq!(req["max_tokens"], json!(4096));
        assert!((req["temperature"].as_f64().unwrap() - 0.85).abs() < 1e-4);
        assert!((req["top_p"].as_f64().unwrap() - 0.92).abs() < 1e-4);
        assert_eq!(req["top_k"], json!(40));
        assert!((req["frequency_penalty"].as_f64().unwrap() - 0.15).abs() < 1e-4);
        assert!((req["presence_penalty"].as_f64().unwrap() - 0.25).abs() < 1e-4);
        assert!((req["repetition_penalty"].as_f64().unwrap() - 1.07).abs() < 1e-6);
        assert!((req["min_p"].as_f64().unwrap() - 0.05).abs() < 1e-6);
        assert_eq!(req["stop"], json!(["</game>"]));
        assert_eq!(req["reasoning_effort"], json!("high"));

        // 3. `st_prompts` must serialize `injection_position` as ST numeric 0 / 1.
        let st_prompts = prepared["context"]["chatCompletionSettings"]["prompts"]
            .as_array()
            .unwrap();
        let in_chat_block = st_prompts
            .iter()
            .find(|p| p["identifier"] == "custom_in_chat")
            .expect("custom_in_chat block present");
        assert_eq!(in_chat_block["injection_position"], json!(1));
        assert!(
            st_prompts
                .iter()
                .all(|p| p["injection_position"] == json!(0) || p["injection_position"] == json!(1)),
            "all st_prompts must use numeric 0/1 injection_position"
        );
        // 4. Non-SPreset `prepare_turn` skips cloning `lorebookEntries` and omits `catgod_oracle`
        //    from `st_chat[*].extra` while preserving `st_chat` turns.
        assert!(
            prepared["context"]["lorebookEntries"]
                .as_array()
                .unwrap()
                .is_empty(),
            "non-SPreset prepare_turn must skip cloning st_lorebook_entries"
        );
        assert!(
            prepared["context"]["chat"]
                .as_array()
                .unwrap()
                .iter()
                .all(|m| m["extra"].get("catgod_oracle").is_none()),
            "non-SPreset prepare_turn must omit backend-only catgod_oracle from st_chat extra"
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn chat_metadata_and_node_oracle_extra_invalidate_on_branch_switch_edit_delete_and_rewind() {
        let root = std::env::temp_dir().join(format!(
            "elaina_catgod_branch_iso_{}",
            new_protocol_id("t")
        ));
        let mgr = TheaterManager::new(&root);
        let sess = mgr
            .create_session(BUILTIN_ELAINA_CARD_ID, Some("BranchIso"), None)
            .unwrap();
        let root_node_id = sess.active_leaf_id.clone().unwrap();
        let now = Utc::now().to_rfc3339();
        let mk_node = |id: &str, parent: &str, text: &str| TheaterStoryNode {
            id: id.into(),
            parent_id: Some(parent.into()),
            user_input: Some(format!("user_{id}")),
            user_attachments: Vec::new(),
            stage_turn: TheaterTurn {
                id: id.into(),
                role: "stage".into(),
                user_input: None,
                user_attachments: Vec::new(),
                beats: vec![StageBeat {
                    schema_id: STAGE_BEAT_SCHEMA_ID.into(),
                    sequence: 1,
                    surface: StageSurface::Theater,
                    speaker_id: "Elaina".into(),
                    display_text: text.into(),
                    speech_text: String::new(),
                    speech_language: "zh".into(),
                    emotion: "calm".into(),
                    motion: "none".into(),
                    posture: None,
                    pause_after_ms: 0,
                    presence_level: PresenceLevel::L3Dialogue,
                    camera: None,
                    scene_directive: None,
                    final_beat: true,
                }],
                suggested_actions: Vec::new(),
                background_path: None,
                cg_path: None,
                cg_prompt: None,
                inline_illustrations: Vec::new(),
                thinking_text: None,
                metrics: None,
                stat_data: None,
                raw_output: Some(text.into()),
                extra: serde_json::Map::from_iter([("catgod_oracle".into(), json!({"floor": id}))]),
                created_at: now.clone(),
            },
            stat_data: None,
            memory_tables: None,
            variables: None,
            lorebook_state: None,
            chat_metadata: None,
            extra: serde_json::Map::from_iter([("catgod_oracle".into(), json!({"userFloor": id}))]),
            content_revision: 0,
            created_at: now.clone(),
        };

        {
            let mut cat = mgr.lock_catalog();
            let s = cat.sessions.get_mut(&sess.id).unwrap();
            s.story_nodes.push(mk_node("n_a1", &root_node_id, "Branch A1"));
            s.story_nodes.push(mk_node("n_a2", "n_a1", "Branch A2"));
            s.story_nodes.push(mk_node("n_b1", &root_node_id, "Branch B1"));
            s.active_leaf_id = Some("n_a2".into());
            s.chat_metadata
                .insert("catgod_oracle".into(), json!({"ledger": {"schema": 4}}));
            s.chat_metadata.insert("custom_flag".into(), json!(true));
            s.rebuild_active_turns();
            mgr.save_single_session(&mut cat, &sess.id).unwrap();
        }

        // 1. select_node switching branch clears `chat_metadata.catgod_oracle` while keeping other keys
        let after_select = mgr.select_node(&sess.id, "n_b1", false).unwrap();
        assert!(after_select.chat_metadata.get("catgod_oracle").is_none());
        assert_eq!(after_select.chat_metadata.get("custom_flag"), Some(&json!(true)));

        // 2. edit_node clears `chat_metadata.catgod_oracle` AND clears `extra.catgod_oracle` on edited node & descendants
        {
            let mut cat = mgr.lock_catalog();
            let s = cat.sessions.get_mut(&sess.id).unwrap();
            s.chat_metadata
                .insert("catgod_oracle".into(), json!({"ledger": {"schema": 4}}));
            mgr.save_single_session(&mut cat, &sess.id).unwrap();
        }
        let after_edit = mgr
            .edit_node(&sess.id, "n_a1", None, Some("Edited A1".into()), None)
            .unwrap();
        assert!(after_edit.chat_metadata.get("catgod_oracle").is_none());
        let a1 = after_edit.story_nodes.iter().find(|n| n.id == "n_a1").unwrap();
        let a2 = after_edit.story_nodes.iter().find(|n| n.id == "n_a2").unwrap();
        assert!(a1.extra.get("catgod_oracle").is_none());
        assert!(a1.stage_turn.extra.get("catgod_oracle").is_none());
        assert!(a2.extra.get("catgod_oracle").is_none());

        // 3. delete_node_with_mode clears `chat_metadata.catgod_oracle`
        {
            let mut cat = mgr.lock_catalog();
            let s = cat.sessions.get_mut(&sess.id).unwrap();
            s.chat_metadata
                .insert("catgod_oracle".into(), json!({"ledger": {"schema": 4}}));
            mgr.save_single_session(&mut cat, &sess.id).unwrap();
        }
        let after_del = mgr.delete_node_with_mode(&sess.id, "n_b1", "prune").unwrap();
        assert!(after_del.chat_metadata.get("catgod_oracle").is_none());

        // 4. rewind_to_turn(0) clears entire `chat_metadata`
        {
            let mut cat = mgr.lock_catalog();
            let s = cat.sessions.get_mut(&sess.id).unwrap();
            s.chat_metadata
                .insert("catgod_oracle".into(), json!({"ledger": {"schema": 4}}));
            s.chat_metadata.insert("custom_flag".into(), json!(true));
            mgr.save_single_session(&mut cat, &sess.id).unwrap();
        }
        let after_rewind_0 = mgr.rewind_to_turn(&sess.id, 0).unwrap();
        assert!(after_rewind_0.chat_metadata.is_empty());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn edit_compacted_descendant_strips_inherited_catgod_oracle_without_affecting_sibling() {
        let root = std::env::temp_dir().join(format!(
            "elaina_catgod_compacted_edit_{}",
            new_protocol_id("t")
        ));
        let mgr = TheaterManager::new(&root);
        let sess = mgr.create_session(BUILTIN_ELAINA_CARD_ID, None, None).unwrap();
        let root_node_id = sess.active_leaf_id.clone().unwrap();
        let now = Utc::now().to_rfc3339();
        let mut shared_meta = serde_json::Map::new();
        shared_meta.insert("catgod_oracle".into(), json!({ "ledger": { "schema": 4 } }));
        shared_meta.insert("custom_flag".into(), json!("keep"));

        let mk_node = |id: &str, parent_id: &str, meta: Option<serde_json::Map<String, Value>>| {
            TheaterStoryNode {
                id: id.into(),
                parent_id: Some(parent_id.into()),
                user_input: Some(format!("input {id}")),
                user_attachments: Vec::new(),
                stage_turn: TheaterTurn {
                    id: id.into(),
                    role: "stage".into(),
                    user_input: None,
                    user_attachments: Vec::new(),
                    beats: Vec::new(),
                    suggested_actions: Vec::new(),
                    background_path: None,
                    cg_path: None,
                    cg_prompt: None,
                    inline_illustrations: Vec::new(),
                    thinking_text: None,
                    metrics: None,
                    stat_data: None,
                    raw_output: Some(format!("reply {id}")),
                    extra: serde_json::Map::new(),
                    created_at: now.clone(),
                },
                stat_data: None,
                memory_tables: None,
                variables: None,
                lorebook_state: None,
                chat_metadata: meta,
                extra: serde_json::Map::new(),
                content_revision: 0,
                created_at: now.clone(),
            }
        };

        {
            let mut cat = mgr.lock_catalog();
            let s = cat.sessions.get_mut(&sess.id).unwrap();
            s.story_nodes
                .push(mk_node("n_base", &root_node_id, Some(shared_meta.clone())));
            s.story_nodes
                .push(mk_node("n_a1", "n_base", Some(shared_meta.clone())));
            s.story_nodes
                .push(mk_node("n_b1", "n_base", Some(shared_meta.clone())));
            s.active_leaf_id = Some("n_a1".into());
            let cleared = s.compact_redundant_node_chat_metadata();
            assert_eq!(cleared, 2, "n_a1 and n_b1 should be compacted to None");
            s.rebuild_active_turns();
            mgr.save_single_session(&mut cat, &sess.id).unwrap();
        }

        // Editing compacted child n_a1 must materialize a catgod-stripped override on n_a1
        // while keeping `custom_flag` and keeping sibling `n_b1` untouched.
        let after_edit = mgr
            .edit_node(&sess.id, "n_a1", None, Some("Edited A1".into()), None)
            .unwrap();
        let resolved_a1 = after_edit.resolve_branch_chat_metadata(Some("n_a1"));
        assert!(resolved_a1.get("catgod_oracle").is_none());
        assert_eq!(resolved_a1.get("custom_flag"), Some(&json!("keep")));

        let resolved_b1 = after_edit.resolve_branch_chat_metadata(Some("n_b1"));
        assert!(resolved_b1.get("catgod_oracle").is_some());
        assert_eq!(resolved_b1.get("custom_flag"), Some(&json!("keep")));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn merge_continued_structured_raw_merges_inside_game_block_and_replaces_trailing_tags() {
        let existing = "<game>\n第一段剧情结束。\n</game>\n<options>\n1. 旧选项\n</options>\n<summary>\n旧小结\n</summary>\n<comment>\n旧吐槽\n</comment>";
        let continued = "<game>\n第二段续写展开。\n</game>\n<options>\n1. 新选项A\n2. 新选项B\n</options>\n<summary>\n新小结\n</summary>";
        let merged = merge_continued_structured_raw(existing, continued);
        assert_eq!(merged.matches("<game>").count(), 1, "must not duplicate <game>: {merged}");
        assert_eq!(merged.matches("</game>").count(), 1, "must not duplicate </game>: {merged}");
        assert!(merged.contains("第一段剧情结束。\n\n第二段续写展开。\n</game>"));
        assert!(merged.contains("1. 新选项A"));
        assert!(!merged.contains("旧选项"));
        assert!(merged.contains("新小结"));
        assert!(!merged.contains("旧小结"));
        assert!(merged.contains("旧吐槽"), "untouched trailing <comment> must be preserved");
    }

    #[test]
    fn resolve_effective_gen_ms_guards_single_frame_tool_call_tps_explosion() {
        // 1. Vertex AI buffered single-frame functionCall: 220ms raw_gen_ms, 3500 tokens, 32s total
        let usage = json!({ "candidatesTokenCount": 3500 });
        assert_eq!(
            resolve_effective_gen_ms(220, 32_000, 0, 0, 1, true, Some(&usage), 7000),
            32_000
        );
        // 2. Buffered burst arriving in 2 chunks over 280ms for 1500 tokens after 25s wait
        let usage2 = json!({ "completion_tokens": 1500 });
        assert_eq!(
            resolve_effective_gen_ms(280, 25_000, 0, 0, 2, true, Some(&usage2), 3000),
            25_000
        );
        // 3. Normal incremental streaming (e.g. deepseek-flash: 14.8s gen over 120 chunks)
        let usage3 = json!({ "completion_tokens": 1200 });
        assert_eq!(
            resolve_effective_gen_ms(14_800, 15_400, 0, 0, 120, true, Some(&usage3), 2400),
            14_800
        );
    }

    #[tokio::test]
    async fn prepare_turn_emits_worldinfo_loaded_copies_without_mutating_raw_card_lorebook() {
        let root = std::env::temp_dir().join(format!(
            "elaina_worldinfo_loaded_prep_{}",
            new_protocol_id("t")
        ));
        let mgr = Arc::new(TheaterManager::new(&root));
        let plot_entry_raw = "<plot_meta>\n{\"id\":\"玲奈_档案室隔门的审批\",\"priority\":10}\n</plot_meta>\n<Plot_Event>\n# 玲奈 Stage1\n- 简介：{{user}}在学生会外间核对预算。\n</Plot_Event>";
        let sess = mgr
            .create_session(BUILTIN_ELAINA_CARD_ID, Some("WorldInfoLoaded"), None)
            .unwrap();
        {
            let mut cat = mgr.lock_catalog();
            if let Some(card) = cat.cards.get_mut(BUILTIN_ELAINA_CARD_ID) {
                card.lorebook.push(LorebookEntry {
                    id: "lore_27".into(),
                    name: "【剧情事件】玲奈_档案室隔门的审批".into(),
                    keys: vec!["玲奈_档案室隔门的审批".into()],
                    secondary_keys: Vec::new(),
                    content: plot_entry_raw.into(),
                    priority: 100,
                    order: 100,
                    position: crate::domain::stage::LorebookPosition::AfterChar,
                    depth: 4,
                    role: PromptRole::System,
                    enabled: true,
                    constant: false,
                    selective: true,
                    use_regex: false,
                    recursive: false,
                    prevent_recursion: false,
                    case_sensitive: false,
                    match_whole_words: false,
                    scan_depth: None,
                    selective_logic: crate::domain::stage::LorebookSelectiveLogic::AndAny,
                    exclude_recursion: false,
                    sticky: None,
                    cooldown: None,
                    delay: None,
                    use_probability: false,
                    probability: 100,
                    group: String::new(),
                    group_weight: 100,
                    outlet_name: None,
                    delay_until_recursion: None,
                    extensions: None,
                });
            }
            mgr.save_catalog(&mut cat).unwrap();
        }

        let config = RuntimeConfig::default();
        let embedder = LocalE5Embedder::new();
        let repo: Arc<dyn MemoryRepo> = Arc::new(
            crate::infra::database::sqlite_memory::SqliteMemoryRepository::open_in_memory()
                .unwrap(),
        );

        let prepared = mgr
            .prepare_turn_request_with_extras(
                &sess.id,
                "normal",
                "触发 玲奈_档案室隔门的审批",
                None,
                None,
                None,
                None,
                None,
                &config,
                embedder,
                &repo,
            )
            .await
            .unwrap();

        let char_lore = prepared["worldInfoLoaded"]["characterLore"]
            .as_array()
            .expect("worldInfoLoaded.characterLore must be an array");
        let matched = char_lore
            .iter()
            .find(|e| e["id"].as_str() == Some("lore_27"))
            .expect("activated <plot_meta> entry must appear in worldInfoLoaded.characterLore");
        let rendered_content = matched["content"].as_str().unwrap_or("");
        assert!(
            rendered_content.contains("<plot_meta>"),
            "Rust prepare_turn must NOT globally strip <plot_meta>; listener must own stripping"
        );
        assert!(
            !rendered_content.contains("{{user}}"),
            "rendered_content must reflect CBS-expanded text present in assembled messages"
        );

        // Verify the exact rendered_content string is present verbatim in request.messages
        let all_msg_text: String = prepared["request"]["messages"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|m| m["content"].as_str())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            all_msg_text.contains(rendered_content),
            "assembled request.messages must contain rendered_content verbatim for exact per-turn splicing"
        );

        // Persisted raw card lorebook entry must remain completely untouched
        let persisted_content = {
            let mut cat = mgr.lock_catalog();
            cat.cards
                .get_cloned(BUILTIN_ELAINA_CARD_ID)
                .unwrap()
                .lorebook
                .into_iter()
                .find(|e| e.id == "lore_27")
                .unwrap()
                .content
        };
        assert_eq!(persisted_content, plot_entry_raw);

        let _ = std::fs::remove_dir_all(&root);
    }
}
